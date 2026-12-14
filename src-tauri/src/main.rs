#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai;
mod project;

use base64::Engine as _;
use image::{ImageFormat, RgbaImage};
use pixelar_core::{
    background::remove_solid_background,
    batch::process_batch_parallel,
    config::{Alignment, BackgroundFitMode, PixelarConfig, SamplingMode},
    godot::{write_godot_import_file, write_godot_spriteframes_tres, GodotTextureKind},
    lighting::{
        build_secondary_map_filename, generate_emission_map, generate_normal_map,
        suggest_emissive_colors, LightingConfig,
    },
    palette_swap::{
        apply_palette_lut, build_indexed_filename, build_lut_filename, build_lut_image,
        encode_indexed_sprite, extract_unique_rgb_colors, generate_variant_palette, PaletteVariant,
    },
    parallax::{
        build_parallax_layer_filename, default_layer_labels, default_parallax_speeds,
        split_parallax_layers,
    },
    pipeline::{build_unity_filename, export_png, frame_sprite},
    pixelize::{finish_background_image, pixelize_sprite_configured, resize_background_image},
    presets::{load_preset, save_preset},
    spritesheet::{
        build_anim_meta_filename, build_sheet_anim_metadata, build_spritesheet_grid_filename,
        compute_sheet_grid, export_anim_metadata, extract_frames_from_strip, pack_spritesheet_grid,
        process_folder_to_spritesheet, process_frame_list, AnimationClipTag,
    },
};
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tauri::{Manager, State};

#[derive(Clone, PartialEq, Eq)]
struct BgCacheKey {
    source_path: PathBuf,
    remove_background: bool,
    bg_tolerance: u32,
    despill: bool,
    erode_edges: u32,
    remove_interior_holes: bool,
}

#[derive(Clone, PartialEq, Eq)]
struct BgResizeCacheKey {
    source_path: PathBuf,
    target_width: u32,
    target_height: u32,
    bg_fit_mode: BackgroundFitMode,
    sampling_mode: SamplingMode,
    seamless_x: bool,
    seamless_y: bool,
    seamless_blend: u8,
}

struct AppState {
    source_path: Option<PathBuf>,
    source_image: Option<Arc<RgbaImage>>,
    bg_cache: Option<(BgCacheKey, Arc<RgbaImage>)>,
    bg_resize_cache: Option<(BgResizeCacheKey, Arc<RgbaImage>)>,
    /// Writable directory for `output/`, `.pixelar_ai.json`, and user presets.
    project_root: PathBuf,
    /// Read-only bundled resources directory (same as `project_root` in dev).
    resource_root: PathBuf,
}

fn normalize_path(p: &Path) -> PathBuf {
    let resolved = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    #[cfg(windows)]
    {
        let s = resolved.to_string_lossy();
        if let Some(stripped) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(stripped);
        }
    }
    resolved
}

fn make_thumbnail(img: &RgbaImage, max_dim: u32) -> RgbaImage {
    let (w, h) = img.dimensions();
    if w <= max_dim && h <= max_dim {
        return img.clone();
    }
    let ratio = (max_dim as f64 / w as f64).min(max_dim as f64 / h as f64);
    let tw = ((w as f64 * ratio).round() as u32).max(1);
    let th = ((h as f64 * ratio).round() as u32).max(1);
    let filter = if w <= 256 && h <= 256 {
        image::imageops::FilterType::Nearest
    } else {
        image::imageops::FilterType::Triangle
    };
    image::imageops::resize(img, tw, th, filter)
}

impl AppState {
    fn new(resource_dir: Option<PathBuf>, app_data_dir: Option<PathBuf>) -> Self {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        // En desarrollo, usar la raíz del workspace donde viven presets/ y palettes/
        let dev_root = if cwd.join("presets").is_dir() {
            Some(cwd.clone())
        } else if let Some(parent) = cwd.parent() {
            if parent.join("presets").is_dir() {
                Some(parent.to_path_buf())
            } else {
                None
            }
        } else {
            None
        };

        let (project_root, resource_root) = if let Some(dev) = dev_root {
            let norm = normalize_path(&dev);
            (norm.clone(), norm)
        } else {
            let res_root = resource_dir
                .map(|p| normalize_path(&p))
                .unwrap_or_else(|| normalize_path(&cwd));
            let data_root = app_data_dir
                .map(|p| normalize_path(&p))
                .unwrap_or_else(|| normalize_path(&cwd));
            let _ = std::fs::create_dir_all(&data_root);
            (data_root, res_root)
        };

        Self {
            source_path: None,
            source_image: None,
            bg_cache: None,
            bg_resize_cache: None,
            project_root,
            resource_root,
        }
    }
}

#[derive(Serialize)]
struct OpenImageResponse {
    path: String,
    filename: String,
    width: u32,
    height: u32,
    preview_png_b64: String,
}

#[derive(Serialize)]
struct ProcessMeta {
    width: u32,
    height: u32,
    palette: Vec<String>,
    color_count: usize,
    elapsed_ms: f64,
    unity_filename: String,
}

/// Empaqueta metadatos JSON + buffers RGBA crudos en una única respuesta binaria IPC (`tauri::ipc::Response`),
/// eliminando el +33% de sobrecarga Base64 y copias/decodificaciones en el hot path interactivo de sliders.
fn pack_binary_ipc<T: Serialize>(meta: &T, payloads: &[&[u8]]) -> Result<tauri::ipc::Response, String> {
    let meta_bytes =
        serde_json::to_vec(meta).map_err(|e| format!("Error serializando metadatos IPC: {e}"))?;
    let payload_total: usize = payloads.iter().map(|p| p.len()).sum();
    let mut out = Vec::with_capacity(4 + meta_bytes.len() + payload_total);
    out.extend_from_slice(&(meta_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&meta_bytes);
    for p in payloads {
        out.extend_from_slice(p);
    }
    Ok(tauri::ipc::Response::new(out))
}

/// Desempaqueta una petición binaria IPC (`[u32 meta_len LE][JSON][RGBA crudo]`) enviada desde JS,
/// evitando serialización Base64 en ambos sentidos en los previews en tiempo real.
fn unpack_binary_ipc<T: serde::de::DeserializeOwned>(
    request: &tauri::ipc::Request<'_>,
) -> Result<(T, Vec<u8>), String> {
    let raw = match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) => bytes.as_slice(),
        _ => return Err("Se esperaba payload binario IPC.".to_string()),
    };
    if raw.len() < 4 {
        return Err("Payload binario IPC incompleto.".to_string());
    }
    let meta_len = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
    let meta_end = 4usize
        .checked_add(meta_len)
        .ok_or_else(|| "Longitud de metadatos IPC inválida.".to_string())?;
    if raw.len() < meta_end {
        return Err("Payload binario IPC truncado.".to_string());
    }
    let meta: T = serde_json::from_slice(&raw[4..meta_end])
        .map_err(|e| format!("Metadatos IPC inválidos: {e}"))?;
    Ok((meta, raw[meta_end..].to_vec()))
}

#[derive(Serialize)]
struct FramePayload {
    width: u32,
    height: u32,
    rgba_b64: String,
}

#[derive(Serialize)]
struct SheetProcessResponse {
    frames: Vec<FramePayload>,
    cols: u32,
    rows: u32,
    sheet_width: u32,
    sheet_height: u32,
    sheet_rgba_b64: String,
    palette: Vec<String>,
    elapsed_ms: f64,
    unity_filename: String,
}

#[derive(Serialize)]
struct BatchSummaryResponse {
    total: usize,
    succeeded: usize,
    failed: usize,
    elapsed_ms: f64,
    lines: Vec<String>,
}

#[derive(Serialize)]
struct RecentFileEntry {
    path: String,
    filename: String,
    width: u32,
    height: u32,
    thumb_png_b64: String,
}

#[derive(Serialize)]
struct WorkspaceInfoResponse {
    project_root: String,
    output_dir: String,
    recent_outputs: Vec<RecentFileEntry>,
}

fn encode_png_b64(img: &RgbaImage) -> Result<String, String> {
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, ImageFormat::Png)
        .map_err(|e| format!("Error codificando PNG: {e}"))?;
    Ok(base64::engine::general_purpose::STANDARD.encode(buf.into_inner()))
}

fn extract_hex_palette(img: &RgbaImage, max_colors: usize) -> (Vec<String>, usize) {
    // Híbrido L1-hot (<= 64 colores) + O(N log N) fallback sin degradación cuadrática
    let (colors, total) = extract_unique_rgb_colors(img, max_colors);
    let hex_list = colors
        .into_iter()
        .map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"))
        .collect();
    (hex_list, total)
}

fn resolve_palette_path(data_root: &Path, resource_root: &Path, cfg: &mut PixelarConfig) {
    if let Some(ref p) = cfg.palette_path {
        if !p.is_absolute() {
            for base in [data_root, resource_root] {
                let candidate = base.join("palettes").join(p);
                if candidate.exists() {
                    cfg.palette_path = Some(candidate);
                    return;
                }
                let alt = base.join(p);
                if alt.exists() {
                    cfg.palette_path = Some(alt);
                    return;
                }
            }
        }
    }
}

#[tauri::command]
async fn open_image_file(
    path: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<OpenImageResponse, String> {
    let raw_path = PathBuf::from(&path);
    if !raw_path.is_file() {
        return Err(format!("El archivo no existe en disco: {path}"));
    }

    let (norm_path, img, w, h, preview_png_b64, filename) =
        tauri::async_runtime::spawn_blocking(move || -> Result<_, String> {
            let norm = normalize_path(&raw_path);
            let img = image::open(&norm)
                .map_err(|e| format!("No se pudo abrir la imagen: {e}"))?
                .to_rgba8();
            let (w, h) = img.dimensions();
            // Miniatura rápida para panel Original y recientes (máx 192 px)
            let thumb = make_thumbnail(&img, 192);
            let preview_png_b64 = encode_png_b64(&thumb)?;
            let filename = norm
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("sprite.png")
                .to_string();
            Ok((norm, Arc::new(img), w, h, preview_png_b64, filename))
        })
        .await
        .map_err(|e| format!("Error interno al abrir imagen: {e}"))??;

    let norm_str = norm_path.to_string_lossy().to_string();
    let mut guard = state.lock().map_err(|_| "Estado bloqueado".to_string())?;
    guard.source_path = Some(norm_path);
    guard.source_image = Some(img);
    guard.bg_cache = None;
    guard.bg_resize_cache = None;

    Ok(OpenImageResponse {
        path: norm_str,
        filename,
        width: w,
        height: h,
        preview_png_b64,
    })
}

#[tauri::command]
async fn process_current_image(
    mut cfg: PixelarConfig,
    state: State<'_, Mutex<AppState>>,
) -> Result<tauri::ipc::Response, String> {
    let t0 = Instant::now();
    let (src_path, src_img, cached_bg, cached_bg_resize, root, res_root) = {
        let guard = state.lock().map_err(|_| "Estado bloqueado".to_string())?;
        let src_path = guard
            .source_path
            .clone()
            .ok_or_else(|| "No hay imagen cargada.".to_string())?;
        let src_img = guard
            .source_image
            .clone()
            .ok_or_else(|| "No hay imagen cargada.".to_string())?;
        let root = guard.project_root.clone();
        let res_root = guard.resource_root.clone();
        let cache_key = BgCacheKey {
            source_path: src_path.clone(),
            remove_background: cfg.remove_background,
            bg_tolerance: cfg.bg_tolerance,
            despill: cfg.despill,
            erode_edges: cfg.erode_edges,
            remove_interior_holes: cfg.remove_interior_holes,
        };
        let cached = guard
            .bg_cache
            .as_ref()
            .and_then(|(k, img)| if *k == cache_key { Some(img.clone()) } else { None });
        let resize_key = BgResizeCacheKey {
            source_path: src_path.clone(),
            target_width: cfg.target_width,
            target_height: cfg.target_height,
            bg_fit_mode: cfg.bg_fit_mode,
            sampling_mode: cfg.sampling_mode,
            seamless_x: cfg.seamless_x,
            seamless_y: cfg.seamless_y,
            seamless_blend: cfg.seamless_blend,
        };
        let cached_resize = guard
            .bg_resize_cache
            .as_ref()
            .and_then(|(k, img)| if *k == resize_key { Some(img.clone()) } else { None });
        (src_path, src_img, cached, cached_resize, root, res_root)
    };

    resolve_palette_path(&root, &res_root, &mut cfg);
    let cache_key = BgCacheKey {
        source_path: src_path.clone(),
        remove_background: cfg.remove_background,
        bg_tolerance: cfg.bg_tolerance,
        despill: cfg.despill,
        erode_edges: cfg.erode_edges,
        remove_interior_holes: cfg.remove_interior_holes,
    };
    let resize_key = BgResizeCacheKey {
        source_path: src_path.clone(),
        target_width: cfg.target_width,
        target_height: cfg.target_height,
        bg_fit_mode: cfg.bg_fit_mode,
        sampling_mode: cfg.sampling_mode,
        seamless_x: cfg.seamless_x,
        seamless_y: cfg.seamless_y,
        seamless_blend: cfg.seamless_blend,
    };

    let cfg_clone = cfg.clone();
    let (fresh_bg, fresh_bg_resize, result) =
        tauri::async_runtime::spawn_blocking(move || -> Result<_, String> {
            if cfg_clone.is_background_mode {
                let (resized, computed_resize) = match cached_bg_resize {
                    Some(img) => (img, None),
                    None => {
                        let fresh = Arc::new(resize_background_image(&src_img, &cfg_clone));
                        (fresh.clone(), Some(fresh))
                    }
                };
                let result = finish_background_image(&resized, &cfg_clone)?;
                return Ok((None, computed_resize, result));
            }

            let (cleaned, computed_bg) = match cached_bg {
                Some(img) => (img, None),
                None => {
                    let fresh = if cfg_clone.remove_background {
                        Arc::new(remove_solid_background(
                            &src_img,
                            cfg_clone.bg_tolerance,
                            cfg_clone.erode_edges,
                            cfg_clone.despill,
                            None,
                            cfg_clone.remove_interior_holes,
                        ))
                    } else {
                        src_img.clone()
                    };
                    (fresh.clone(), Some(fresh))
                }
            };

            let max_pad = cfg_clone.target_width.min(cfg_clone.target_height).saturating_sub(1) / 2;
            let pad = cfg_clone.padding.min(max_pad);
            let inner = (
                cfg_clone.target_width.saturating_sub(2 * pad).max(1),
                cfg_clone.target_height.saturating_sub(2 * pad).max(1),
            );

            let pix = pixelize_sprite_configured(&cleaned, inner, &cfg_clone)?;
            let result = frame_sprite(
                &pix,
                (cfg_clone.target_width, cfg_clone.target_height),
                cfg_clone.alignment,
                pad,
            );
            Ok((computed_bg, None, result))
        })
        .await
        .map_err(|e| format!("Error interno procesando imagen: {e}"))??;

    if fresh_bg.is_some() || fresh_bg_resize.is_some() {
        if let Ok(mut guard) = state.lock() {
            if guard.source_path.as_ref() == Some(&src_path) {
                if let Some(bg_img) = fresh_bg {
                    guard.bg_cache = Some((cache_key, bg_img));
                }
                if let Some(res_img) = fresh_bg_resize {
                    guard.bg_resize_cache = Some((resize_key, res_img));
                }
            }
        }
    }

    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let (palette, color_count) = extract_hex_palette(&result, 64);
    let src_name = src_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("sprite");
    let prefix = if cfg.is_background_mode { "bg" } else { "spr" };
    let unity_filename = build_unity_filename(src_name, &cfg, prefix);

    let meta = ProcessMeta {
        width: result.width(),
        height: result.height(),
        palette,
        color_count,
        elapsed_ms,
        unity_filename,
    };
    pack_binary_ipc(&meta, &[result.as_raw()])
}

#[tauri::command]
async fn process_strip_file(
    path: String,
    mut cfg: PixelarConfig,
    state: State<'_, Mutex<AppState>>,
) -> Result<SheetProcessResponse, String> {
    let t0 = Instant::now();
    let (root, res_root) = {
        let g = state.lock().map_err(|_| "Estado bloqueado".to_string())?;
        (g.project_root.clone(), g.resource_root.clone())
    };
    resolve_palette_path(&root, &res_root, &mut cfg);

    tauri::async_runtime::spawn_blocking(move || -> Result<SheetProcessResponse, String> {
        let p = normalize_path(Path::new(&path));
        let img = image::open(&p)
            .map_err(|e| format!("Error abriendo tira: {e}"))?
            .to_rgba8();

        let cleaned = if cfg.remove_background {
            remove_solid_background(
                &img,
                cfg.bg_tolerance,
                cfg.erode_edges,
                cfg.despill,
                None,
                cfg.remove_interior_holes,
            )
        } else {
            img
        };

        let extracted = extract_frames_from_strip(&cleaned, 16, 2);
        if extracted.is_empty() {
            return Err("No se detectaron frames visibles en la tira.".to_string());
        }
        let (frames, sheet) = process_frame_list(&extracted, &cfg, false)?;
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let (palette, _) = extract_hex_palette(&sheet, 64);
        let (cols, rows) = compute_sheet_grid(
            frames.len(),
            (cfg.target_width, cfg.target_height),
            cfg.sheet_layout,
            cfg.sheet_columns,
        );

        let src_name = p.file_name().and_then(|s| s.to_str()).unwrap_or("anim");
        let unity_filename = build_spritesheet_grid_filename(src_name, cols, rows, "spr");

        Ok(SheetProcessResponse {
            frames: frames
                .iter()
                .map(|f| FramePayload {
                    width: f.width(),
                    height: f.height(),
                    rgba_b64: base64::engine::general_purpose::STANDARD.encode(f.as_raw()),
                })
                .collect(),
            cols,
            rows,
            sheet_width: sheet.width(),
            sheet_height: sheet.height(),
            sheet_rgba_b64: base64::engine::general_purpose::STANDARD.encode(sheet.as_raw()),
            palette,
            elapsed_ms,
            unity_filename,
        })
    })
    .await
    .map_err(|e| format!("Error interno procesando tira: {e}"))?
}

#[tauri::command]
async fn process_frames_folder(
    folder: String,
    mut cfg: PixelarConfig,
    state: State<'_, Mutex<AppState>>,
) -> Result<SheetProcessResponse, String> {
    let t0 = Instant::now();
    let (root, res_root) = {
        let g = state.lock().map_err(|_| "Estado bloqueado".to_string())?;
        (g.project_root.clone(), g.resource_root.clone())
    };
    resolve_palette_path(&root, &res_root, &mut cfg);

    tauri::async_runtime::spawn_blocking(move || -> Result<SheetProcessResponse, String> {
        let p = normalize_path(Path::new(&folder));
        let (frames, sheet) = process_folder_to_spritesheet(&p, &cfg)?;
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let (palette, _) = extract_hex_palette(&sheet, 64);
        let (cols, rows) = compute_sheet_grid(
            frames.len(),
            (cfg.target_width, cfg.target_height),
            cfg.sheet_layout,
            cfg.sheet_columns,
        );
        let src_name = p.file_name().and_then(|s| s.to_str()).unwrap_or("anim");
        let unity_filename = build_spritesheet_grid_filename(src_name, cols, rows, "spr");

        Ok(SheetProcessResponse {
            frames: frames
                .iter()
                .map(|f| FramePayload {
                    width: f.width(),
                    height: f.height(),
                    rgba_b64: base64::engine::general_purpose::STANDARD.encode(f.as_raw()),
                })
                .collect(),
            cols,
            rows,
            sheet_width: sheet.width(),
            sheet_height: sheet.height(),
            sheet_rgba_b64: base64::engine::general_purpose::STANDARD.encode(sheet.as_raw()),
            palette,
            elapsed_ms,
            unity_filename,
        })
    })
    .await
    .map_err(|e| format!("Error interno procesando carpeta: {e}"))?
}

#[tauri::command]
fn export_rgba_png(
    width: u32,
    height: u32,
    rgba_b64: String,
    output_path: String,
) -> Result<String, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(rgba_b64)
        .map_err(|e| format!("Base64 inválido: {e}"))?;
    let img = RgbaImage::from_raw(width, height, bytes)
        .ok_or_else(|| "Dimensiones RGBA no coinciden.".to_string())?;
    let saved = export_png(&img, Path::new(&output_path))?;
    Ok(saved.to_string_lossy().to_string())
}

#[tauri::command]
fn export_to_default_output(
    width: u32,
    height: u32,
    rgba_b64: String,
    filename: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<String, String> {
    let root = state
        .lock()
        .map_err(|_| "Estado bloqueado".to_string())?
        .project_root
        .clone();
    let out_path = root.join("output").join(filename);
    export_rgba_png(width, height, rgba_b64, out_path.to_string_lossy().to_string())
}

#[tauri::command]
fn list_presets(state: State<'_, Mutex<AppState>>) -> Result<Vec<String>, String> {
    let (root, res_root) = {
        let g = state.lock().map_err(|_| "Estado bloqueado".to_string())?;
        (g.project_root.clone(), g.resource_root.clone())
    };
    let mut names: Vec<String> = Vec::new();
    for base in [&root, &res_root] {
        let dir = base.join("presets");
        if let Ok(rd) = std::fs::read_dir(dir) {
            for p in rd.filter_map(|e| e.ok().map(|d| d.path())) {
                if p.extension().and_then(|s| s.to_str()) == Some("json") {
                    if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                        let s = stem.to_string();
                        if !names.contains(&s) {
                            names.push(s);
                        }
                    }
                }
            }
        }
    }
    names.sort();
    Ok(names)
}

#[tauri::command]
fn load_preset_file(
    name: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<PixelarConfig, String> {
    let (root, res_root) = {
        let g = state.lock().map_err(|_| "Estado bloqueado".to_string())?;
        (g.project_root.clone(), g.resource_root.clone())
    };
    let user_p = root.join("presets").join(format!("{name}.json"));
    if user_p.is_file() {
        return load_preset(&user_p);
    }
    let res_p = res_root.join("presets").join(format!("{name}.json"));
    load_preset(&res_p)
}

#[tauri::command]
fn save_preset_file(
    name: String,
    cfg: PixelarConfig,
    state: State<'_, Mutex<AppState>>,
) -> Result<String, String> {
    let root = state
        .lock()
        .map_err(|_| "Estado bloqueado".to_string())?
        .project_root
        .clone();
    let p = root.join("presets").join(format!("{name}.json"));
    let saved = save_preset(&cfg, &p, Some(&name), "Guardado desde PIXELAR-R")?;
    Ok(saved.to_string_lossy().to_string())
}

#[tauri::command]
fn list_palettes(state: State<'_, Mutex<AppState>>) -> Result<Vec<String>, String> {
    let (root, res_root) = {
        let g = state.lock().map_err(|_| "Estado bloqueado".to_string())?;
        (g.project_root.clone(), g.resource_root.clone())
    };
    let mut names: Vec<String> = Vec::new();
    for base in [&root, &res_root] {
        let dir = base.join("palettes");
        if let Ok(rd) = std::fs::read_dir(dir) {
            for p in rd.filter_map(|e| e.ok().map(|d| d.path())) {
                if p.extension().and_then(|s| s.to_str()) == Some("hex") {
                    if let Some(fname) = p.file_name().and_then(|s| s.to_str()) {
                        let s = fname.to_string();
                        if !names.contains(&s) {
                            names.push(s);
                        }
                    }
                }
            }
        }
    }
    names.sort();
    Ok(names)
}

#[tauri::command]
async fn run_batch_job(
    input_dir: String,
    output_dir: String,
    mut cfg: PixelarConfig,
    state: State<'_, Mutex<AppState>>,
) -> Result<BatchSummaryResponse, String> {
    let (root, res_root) = {
        let g = state.lock().map_err(|_| "Estado bloqueado".to_string())?;
        (g.project_root.clone(), g.resource_root.clone())
    };
    resolve_palette_path(&root, &res_root, &mut cfg);

    tauri::async_runtime::spawn_blocking(move || -> Result<BatchSummaryResponse, String> {
        let report = process_batch_parallel(Path::new(&input_dir), Path::new(&output_dir), &cfg, true)?;
        let lines = report
            .items
            .iter()
            .map(|it| {
                let src = it
                    .source
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("?");
                if it.ok {
                    let dst = it
                        .output
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .and_then(|s| s.to_str())
                        .unwrap_or("?");
                    let (w, h) = it.size.unwrap_or((0, 0));
                    format!("✓ {src} → {dst} ({w}×{h} px)")
                } else {
                    format!("✗ {src}: {}", it.error.as_deref().unwrap_or("Error"))
                }
            })
            .collect();

        Ok(BatchSummaryResponse {
            total: report.items.len(),
            succeeded: report.succeeded(),
            failed: report.failed(),
            elapsed_ms: report.elapsed_ms,
            lines,
        })
    })
    .await
    .map_err(|e| format!("Error interno en batch: {e}"))?
}

#[tauri::command]
async fn get_workspace_info(
    state: State<'_, Mutex<AppState>>,
) -> Result<WorkspaceInfoResponse, String> {
    let root = state
        .lock()
        .map_err(|_| "Estado bloqueado".to_string())?
        .project_root
        .clone();

    tauri::async_runtime::spawn_blocking(move || -> Result<WorkspaceInfoResponse, String> {
        let out_dir = root.join("output");

        let mut entries: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
        if out_dir.is_dir() {
            if let Ok(rd) = std::fs::read_dir(&out_dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_file()
                        && p.extension()
                            .and_then(|s| s.to_str())
                            .map(|s| s.eq_ignore_ascii_case("png"))
                            .unwrap_or(false)
                    {
                        let stem_low = p
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        if stem_low.ends_with("_n")
                            || stem_low.ends_with("_e")
                            || stem_low.ends_with("_idx")
                            || stem_low.contains("_lut_")
                        {
                            continue;
                        }
                        let mtime = e
                            .metadata()
                            .and_then(|m| m.modified())
                            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                        entries.push((mtime, p));
                    }
                }
            }
        }
        entries.sort_by_key(|a| std::cmp::Reverse(a.0));

        let mut recent_outputs = Vec::new();
        for (_, p) in entries.into_iter().take(6) {
            let norm = normalize_path(&p);
            if let Ok(dyn_img) = image::open(&norm) {
                let rgba = dyn_img.to_rgba8();
                let (w, h) = rgba.dimensions();
                // Miniatura liviana (máx 96 px) para evitar lag en el Launchpad
                let thumb = make_thumbnail(&rgba, 96);
                if let Ok(thumb_png_b64) = encode_png_b64(&thumb) {
                    let filename = norm
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("sprite.png")
                        .to_string();
                    recent_outputs.push(RecentFileEntry {
                        path: norm.to_string_lossy().to_string(),
                        filename,
                        width: w,
                        height: h,
                        thumb_png_b64,
                    });
                }
            }
        }

        Ok(WorkspaceInfoResponse {
            project_root: root.to_string_lossy().to_string(),
            output_dir: out_dir.to_string_lossy().to_string(),
            recent_outputs,
        })
    })
    .await
    .map_err(|e| format!("Error interno leyendo workspace: {e}"))?
}

#[tauri::command]
fn get_ai_config(state: State<'_, Mutex<AppState>>) -> Result<ai::AiConfigStatus, String> {
    let root = state
        .lock()
        .map_err(|_| "Estado bloqueado".to_string())?
        .project_root
        .clone();
    let cfg = ai::load_ai_config(&root);
    Ok(ai::to_status(&cfg))
}

#[tauri::command]
fn save_ai_config(
    input: ai::SaveAiConfigInput,
    state: State<'_, Mutex<AppState>>,
) -> Result<ai::AiConfigStatus, String> {
    let root = state
        .lock()
        .map_err(|_| "Estado bloqueado".to_string())?
        .project_root
        .clone();
    ai::save_ai_config(&root, input)
}

#[tauri::command]
async fn ai_copilot_chat(
    request: ai::AiChatRequest,
    state: State<'_, Mutex<AppState>>,
) -> Result<ai::AiChatResponse, String> {
    let root = state
        .lock()
        .map_err(|_| "Estado bloqueado".to_string())?
        .project_root
        .clone();
    ai::run_copilot_chat(&root, request).await
}

#[tauri::command]
async fn save_project_file(
    request: project::SaveProjectRequest,
) -> Result<project::SaveProjectResponse, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<project::SaveProjectResponse, String> {
        let (saved_path, mut resp) = project::save_project_to_disk(request)?;
        let norm = normalize_path(&saved_path);
        resp.path = norm.to_string_lossy().to_string();
        Ok(resp)
    })
    .await
    .map_err(|e| format!("Error interno guardando proyecto: {e}"))?
}

type LoadedProjectPayload = (project::LoadProjectResponse, Option<(PathBuf, Arc<RgbaImage>)>);

#[tauri::command]
async fn load_project_file(
    path: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<project::LoadProjectResponse, String> {
    let raw_path = PathBuf::from(&path);
    let (resp, maybe_source) = tauri::async_runtime::spawn_blocking(
        move || -> Result<LoadedProjectPayload, String> {
            let norm = normalize_path(&raw_path);
            let disk = project::load_project_from_disk(&norm)?;

            let mut loaded_source: Option<(PathBuf, Arc<RgbaImage>)> = None;
            let mut source_meta: Option<(String, u32, u32, String)> = None;
            if let Some(ref sp) = disk.project.source_path {
                let sp_path = PathBuf::from(sp);
                if sp_path.is_file() {
                    let norm_src = normalize_path(&sp_path);
                    if let Ok(dyn_img) = image::open(&norm_src) {
                        let rgba = dyn_img.to_rgba8();
                        let (sw, sh) = rgba.dimensions();
                        let thumb = make_thumbnail(&rgba, 192);
                        if let Ok(prev_b64) = encode_png_b64(&thumb) {
                            let sname = norm_src
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("original.png")
                                .to_string();
                            source_meta = Some((sname, sw, sh, prev_b64));
                            loaded_source = Some((norm_src, Arc::new(rgba)));
                        }
                    }
                }
            }

            let resp = project::build_load_response(&norm, disk, source_meta)?;
            Ok((resp, loaded_source))
        },
    )
    .await
    .map_err(|e| format!("Error interno cargando proyecto: {e}"))??;

    if let Ok(mut guard) = state.lock() {
        if let Some((src_path, src_img)) = maybe_source {
            guard.source_path = Some(src_path);
            guard.source_image = Some(src_img);
            guard.bg_cache = None;
            guard.bg_resize_cache = None;
        } else {
            guard.source_path = None;
            guard.source_image = None;
            guard.bg_cache = None;
            guard.bg_resize_cache = None;
        }
    }

    Ok(resp)
}

#[derive(Deserialize)]
struct ParallaxSplitRequest {
    width: u32,
    height: u32,
    split_ratios: Vec<f32>,
    wave_amplitude: u32,
}

#[derive(Serialize)]
struct ParallaxLayerMeta {
    label: String,
    speed: f32,
    width: u32,
    height: u32,
}

#[derive(Serialize)]
struct ParallaxSplitMeta {
    layers: Vec<ParallaxLayerMeta>,
    elapsed_ms: f64,
}

#[tauri::command]
async fn split_parallax_preview(
    request: tauri::ipc::Request<'_>,
) -> Result<tauri::ipc::Response, String> {
    let t0 = Instant::now();
    let (req, bytes) = unpack_binary_ipc::<ParallaxSplitRequest>(&request)?;
    tauri::async_runtime::spawn_blocking(move || -> Result<tauri::ipc::Response, String> {
        let img = RgbaImage::from_raw(req.width, req.height, bytes)
            .ok_or_else(|| "Dimensiones RGBA no coinciden para Parallax.".to_string())?;

        let raw_layers = split_parallax_layers(&img, &req.split_ratios, req.wave_amplitude);
        let count = raw_layers.len();
        let labels = default_layer_labels(count);
        let speeds = default_parallax_speeds(count);

        let layers_meta: Vec<ParallaxLayerMeta> = raw_layers
            .iter()
            .enumerate()
            .map(|(i, l)| ParallaxLayerMeta {
                label: labels.get(i).copied().unwrap_or("Capa").to_string(),
                speed: speeds.get(i).copied().unwrap_or(0.5),
                width: l.width(),
                height: l.height(),
            })
            .collect();

        let payloads: Vec<&[u8]> = raw_layers.iter().map(|l| l.as_raw().as_slice()).collect();
        let meta = ParallaxSplitMeta {
            layers: layers_meta,
            elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
        };
        pack_binary_ipc(&meta, &payloads)
    })
    .await
    .map_err(|e| format!("Error interno generando capas Parallax: {e}"))?
}

#[tauri::command]
async fn export_parallax_layers(
    output_dir: String,
    base_filename: String,
    tileable_x: bool,
    width: u32,
    height: u32,
    layers_rgba_b64: Vec<String>,
    lighting: Option<LightingConfig>,
) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<Vec<String>, String> {
        let dir = PathBuf::from(&output_dir);
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("No se pudo crear carpeta destino: {e}"))?;

        let mut saved_paths = Vec::with_capacity(layers_rgba_b64.len());
        for (i, b64) in layers_rgba_b64.into_iter().enumerate() {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(b64)
                .map_err(|e| format!("Base64 inválido en capa {i}: {e}"))?;
            let img = RgbaImage::from_raw(width, height, bytes)
                .ok_or_else(|| format!("Dimensiones no coinciden en capa {i}."))?;
            let fname = build_parallax_layer_filename(&base_filename, i, tileable_x);
            let saved = export_png(&img, &dir.join(&fname))?;
            saved_paths.push(saved.to_string_lossy().to_string());

            if let Some(ref raw_lcfg) = lighting {
                let mut lcfg = raw_lcfg.clone();
                lcfg.tileable_x = tileable_x;
                if lcfg.export_normal {
                    let nmap = generate_normal_map(&img, &lcfg);
                    let n_name = build_secondary_map_filename(&fname, "n");
                    let n_saved = export_png(&nmap, &dir.join(n_name))?;
                    saved_paths.push(n_saved.to_string_lossy().to_string());
                }
                if lcfg.export_emission {
                    let emap = generate_emission_map(&img, &lcfg);
                    let e_name = build_secondary_map_filename(&fname, "e");
                    let e_saved = export_png(&emap, &dir.join(e_name))?;
                    saved_paths.push(e_saved.to_string_lossy().to_string());
                }
            }
        }
        Ok(saved_paths)
    })
    .await
    .map_err(|e| format!("Error interno exportando capas Parallax: {e}"))?
}

#[derive(Serialize)]
struct LightingPreviewMeta {
    width: u32,
    height: u32,
    suggested_emissive: Vec<String>,
    elapsed_ms: f64,
}

#[derive(Deserialize)]
struct LightingPreviewRequest {
    width: u32,
    height: u32,
    lighting: LightingConfig,
}

#[tauri::command]
async fn generate_lighting_preview(
    request: tauri::ipc::Request<'_>,
) -> Result<tauri::ipc::Response, String> {
    let t0 = Instant::now();
    let (req, bytes) = unpack_binary_ipc::<LightingPreviewRequest>(&request)?;
    tauri::async_runtime::spawn_blocking(move || -> Result<tauri::ipc::Response, String> {
        let img = RgbaImage::from_raw(req.width, req.height, bytes)
            .ok_or_else(|| "Dimensiones RGBA no coinciden para iluminación URP.".to_string())?;

        let nmap = generate_normal_map(&img, &req.lighting);
        let emap = generate_emission_map(&img, &req.lighting);
        let (unique, _) = extract_unique_rgb_colors(&img, 64);
        let suggested_emissive = suggest_emissive_colors(&unique, 4)
            .into_iter()
            .map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"))
            .collect();

        let meta = LightingPreviewMeta {
            width: req.width,
            height: req.height,
            suggested_emissive,
            elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
        };
        pack_binary_ipc(&meta, &[nmap.as_raw(), emap.as_raw()])
    })
    .await
    .map_err(|e| format!("Error interno generando mapas URP 2D: {e}"))?
}

#[derive(Deserialize)]
struct ExportUrpRequest {
    output_path: Option<String>,
    default_filename: Option<String>,
    width: u32,
    height: u32,
    rgba_b64: String,
    frame_width: Option<u32>,
    frame_height: Option<u32>,
    frames_rgba_b64: Option<Vec<String>>,
    #[serde(default)]
    sheet_cols: Option<u32>,
    #[serde(default)]
    sheet_rows: Option<u32>,
    #[serde(default)]
    export_anim_meta: bool,
    #[serde(default)]
    anim_fps: Option<u32>,
    #[serde(default)]
    anim_loop: Option<bool>,
    #[serde(default)]
    anim_clips: Vec<AnimationClipTag>,
    #[serde(default)]
    pixels_per_unit: Option<u32>,
    #[serde(default)]
    alignment: Option<Alignment>,
    #[serde(default)]
    export_godot: bool,
    lighting: LightingConfig,
}

#[derive(Serialize)]
struct ExportUrpResponse {
    main_path: String,
    normal_path: Option<String>,
    emission_path: Option<String>,
    anim_meta_path: Option<String>,
    godot_paths: Vec<String>,
}

fn write_urp_bundle(out_path: &Path, req: ExportUrpRequest) -> Result<ExportUrpResponse, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(&req.rgba_b64)
        .map_err(|e| format!("Base64 inválido: {e}"))?;
    let main_img = RgbaImage::from_raw(req.width, req.height, bytes)
        .ok_or_else(|| "Dimensiones RGBA principales no coinciden.".to_string())?;
    let saved_main = export_png(&main_img, out_path)?;

    let parent_dir = saved_main
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let base_fname = saved_main
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("spr_sprite.png")
        .to_string();

    // Si es un Sprite Sheet con frames individuales, calcular mapas por frame antes de empaquetar
    // en la grilla 2D exacta `(cols, rows)` para evitar sangrado de normales/bisel entre celdas contiguas.
    let decoded_frames: Option<(u32, u32, Vec<RgbaImage>)> = match (
        req.frame_width,
        req.frame_height,
        req.frames_rgba_b64.as_ref(),
    ) {
        (Some(fw), Some(fh), Some(list)) if !list.is_empty() && fw > 0 && fh > 0 => {
            let mut frames = Vec::with_capacity(list.len());
            for (idx, fb64) in list.iter().enumerate() {
                let fbytes = base64::engine::general_purpose::STANDARD
                    .decode(fb64)
                    .map_err(|e| format!("Base64 inválido en frame {idx}: {e}"))?;
                let fimg = RgbaImage::from_raw(fw, fh, fbytes)
                    .ok_or_else(|| format!("Dimensiones no coinciden en frame {idx}."))?;
                frames.push(fimg);
            }
            Some((fw, fh, frames))
        }
        _ => None,
    };

    let (cols, rows) = if let Some((_, _, ref frames)) = decoded_frames {
        let c = req.sheet_cols.unwrap_or(frames.len().max(1) as u32).max(1);
        let r = req
            .sheet_rows
            .unwrap_or((frames.len() as u32).div_ceil(c))
            .max(1);
        (c, r)
    } else {
        (1, 1)
    };

    let mut normal_path = None;
    if req.lighting.export_normal {
        let nmap = if let Some((fw, fh, ref frames)) = decoded_frames {
            let n_frames: Vec<RgbaImage> = frames
                .iter()
                .map(|f| generate_normal_map(f, &req.lighting))
                .collect();
            pack_spritesheet_grid(&n_frames, (fw, fh), cols, rows, Alignment::BottomCenter, 0)?
        } else {
            generate_normal_map(&main_img, &req.lighting)
        };
        let n_name = build_secondary_map_filename(&base_fname, "n");
        let saved_n = export_png(&nmap, &parent_dir.join(n_name))?;
        normal_path = Some(saved_n.to_string_lossy().to_string());
    }

    let mut emission_path = None;
    if req.lighting.export_emission {
        let emap = if let Some((fw, fh, ref frames)) = decoded_frames {
            let e_frames: Vec<RgbaImage> = frames
                .iter()
                .map(|f| generate_emission_map(f, &req.lighting))
                .collect();
            pack_spritesheet_grid(&e_frames, (fw, fh), cols, rows, Alignment::BottomCenter, 0)?
        } else {
            generate_emission_map(&main_img, &req.lighting)
        };
        let e_name = build_secondary_map_filename(&base_fname, "e");
        let saved_e = export_png(&emap, &parent_dir.join(e_name))?;
        emission_path = Some(saved_e.to_string_lossy().to_string());
    }

    let mut anim_meta_path = None;
    let mut sheet_meta_opt = None;
    if let Some((fw, fh, ref frames)) = decoded_frames {
        let meta = build_sheet_anim_metadata(
            &base_fname,
            frames.len(),
            cols,
            rows,
            fw,
            fh,
            req.pixels_per_unit.unwrap_or(64),
            req.alignment.unwrap_or(Alignment::BottomCenter),
            req.anim_fps.unwrap_or(8),
            req.anim_loop.unwrap_or(true),
            req.anim_clips,
        );
        if req.export_anim_meta && !req.export_godot {
            let meta_name = build_anim_meta_filename(&base_fname);
            let saved_meta = export_anim_metadata(&meta, &parent_dir.join(meta_name))?;
            anim_meta_path = Some(saved_meta.to_string_lossy().to_string());
        }
        sheet_meta_opt = Some(meta);
    }

    let mut godot_paths = Vec::new();
    if req.export_godot {
        let main_imp = write_godot_import_file(&saved_main, GodotTextureKind::Sprite, None)?;
        godot_paths.push(main_imp.to_string_lossy().to_string());
        if let Some(ref np) = normal_path {
            let n_imp = write_godot_import_file(Path::new(np), GodotTextureKind::NormalMap, None)?;
            godot_paths.push(n_imp.to_string_lossy().to_string());
        }
        if let Some(ref ep) = emission_path {
            let e_imp =
                write_godot_import_file(Path::new(ep), GodotTextureKind::EmissionMask, None)?;
            godot_paths.push(e_imp.to_string_lossy().to_string());
        }
        if let Some(ref meta) = sheet_meta_opt {
            let tres = write_godot_spriteframes_tres(&saved_main, meta, None)?;
            godot_paths.push(tres.to_string_lossy().to_string());
        }
    }

    Ok(ExportUrpResponse {
        main_path: saved_main.to_string_lossy().to_string(),
        normal_path,
        emission_path,
        anim_meta_path,
        godot_paths,
    })
}

#[tauri::command]
async fn export_urp_bundle(
    request: ExportUrpRequest,
    state: State<'_, Mutex<AppState>>,
) -> Result<ExportUrpResponse, String> {
    let target_path = if let Some(ref explicit) = request.output_path {
        PathBuf::from(explicit)
    } else if let Some(ref fname) = request.default_filename {
        let root = state
            .lock()
            .map_err(|_| "Estado bloqueado".to_string())?
            .project_root
            .clone();
        root.join("output").join(fname)
    } else {
        return Err("Ruta de exportación no especificada.".to_string());
    };

    tauri::async_runtime::spawn_blocking(move || write_urp_bundle(&target_path, request))
        .await
        .map_err(|e| format!("Error interno exportando bundle URP: {e}"))?
}

#[derive(Deserialize)]
struct PaletteSwapPreviewRequest {
    width: u32,
    height: u32,
    variant: PaletteVariant,
}

#[derive(Serialize)]
struct PaletteSwapPreviewMeta {
    width: u32,
    height: u32,
    base_palette: Vec<String>,
    variant_palette: Vec<String>,
    elapsed_ms: f64,
}

#[tauri::command]
async fn preview_palette_swap(
    request: tauri::ipc::Request<'_>,
) -> Result<tauri::ipc::Response, String> {
    let t0 = Instant::now();
    let (req, bytes) = unpack_binary_ipc::<PaletteSwapPreviewRequest>(&request)?;
    tauri::async_runtime::spawn_blocking(move || -> Result<tauri::ipc::Response, String> {
        let img = RgbaImage::from_raw(req.width, req.height, bytes)
            .ok_or_else(|| "Dimensiones RGBA no coinciden para Palette Swap.".to_string())?;

        let enc = encode_indexed_sprite(&img);
        let swapped_pal = generate_variant_palette(&enc.palette, req.variant);
        let preview_img = apply_palette_lut(&enc.indexed, &swapped_pal);

        let meta = PaletteSwapPreviewMeta {
            width: req.width,
            height: req.height,
            base_palette: enc
                .palette
                .iter()
                .map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"))
                .collect(),
            variant_palette: swapped_pal
                .iter()
                .map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"))
                .collect(),
            elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
        };
        pack_binary_ipc(&meta, &[preview_img.as_raw()])
    })
    .await
    .map_err(|e| format!("Error interno generando Palette Swap: {e}"))?
}

#[derive(Serialize)]
struct PaletteSwapExportResponse {
    indexed_path: String,
    lut_paths: Vec<String>,
    baked_paths: Vec<String>,
    color_count: usize,
}

#[tauri::command]
async fn export_palette_swap_pack(
    output_dir: String,
    base_filename: String,
    width: u32,
    height: u32,
    rgba_b64: String,
    variants: Vec<PaletteVariant>,
    also_export_baked: bool,
) -> Result<PaletteSwapExportResponse, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<PaletteSwapExportResponse, String> {
        let dir = PathBuf::from(&output_dir);
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("No se pudo crear carpeta destino: {e}"))?;

        let bytes = base64::engine::general_purpose::STANDARD
            .decode(rgba_b64)
            .map_err(|e| format!("Base64 RGBA inválido: {e}"))?;
        let img = RgbaImage::from_raw(width, height, bytes)
            .ok_or_else(|| "Dimensiones RGBA no coinciden al exportar LUT.".to_string())?;

        let enc = encode_indexed_sprite(&img);
        let idx_name = build_indexed_filename(&base_filename);
        let idx_saved = export_png(&enc.indexed, &dir.join(idx_name))?;

        let mut lut_paths = Vec::with_capacity(variants.len() + 1);
        let mut baked_paths = Vec::new();

        // Siempre exportar LUT base (K×1 px)
        let base_lut_img = build_lut_image(&enc.palette);
        let base_lut_name = build_lut_filename(&base_filename, PaletteVariant::Base.suffix());
        let base_lut_saved = export_png(&base_lut_img, &dir.join(base_lut_name))?;
        lut_paths.push(base_lut_saved.to_string_lossy().to_string());

        let stem = Path::new(&base_filename)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("spr_sprite");

        for var in variants {
            if var == PaletteVariant::Base {
                continue;
            }
            let var_pal = generate_variant_palette(&enc.palette, var);
            let var_lut_img = build_lut_image(&var_pal);
            let var_lut_name = build_lut_filename(&base_filename, var.suffix());
            let var_lut_saved = export_png(&var_lut_img, &dir.join(var_lut_name))?;
            lut_paths.push(var_lut_saved.to_string_lossy().to_string());

            if also_export_baked {
                let baked_img = apply_palette_lut(&enc.indexed, &var_pal);
                let baked_name = format!("{stem}_{}.png", var.suffix());
                let baked_saved = export_png(&baked_img, &dir.join(baked_name))?;
                baked_paths.push(baked_saved.to_string_lossy().to_string());
            }
        }

        Ok(PaletteSwapExportResponse {
            indexed_path: idx_saved.to_string_lossy().to_string(),
            lut_paths,
            baked_paths,
            color_count: enc.palette.len(),
        })
    })
    .await
    .map_err(|e| format!("Error interno exportando pack Palette Swap: {e}"))?
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let res_dir = app.path().resource_dir().ok();
            let data_dir = app.path().app_local_data_dir().ok();
            app.manage(Mutex::new(AppState::new(res_dir, data_dir)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            open_image_file,
            process_current_image,
            process_strip_file,
            process_frames_folder,
            export_rgba_png,
            export_to_default_output,
            export_urp_bundle,
            generate_lighting_preview,
            preview_palette_swap,
            export_palette_swap_pack,
            list_presets,
            load_preset_file,
            save_preset_file,
            list_palettes,
            run_batch_job,
            get_workspace_info,
            get_ai_config,
            save_ai_config,
            ai_copilot_chat,
            save_project_file,
            load_project_file,
            split_parallax_preview,
            export_parallax_layers,
        ])
        .run(tauri::generate_context!())
        .expect("Error ejecutando PIXELAR-R");
}
