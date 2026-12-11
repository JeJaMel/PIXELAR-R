#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai;

use base64::Engine as _;
use image::{ImageFormat, RgbaImage};
use pixelar_core::{
    background::remove_solid_background,
    batch::process_batch_parallel,
    config::PixelarConfig,
    pipeline::{build_unity_filename, export_png, frame_sprite},
    pixelize::pixelize_sprite,
    presets::{load_preset, save_preset},
    spritesheet::{
        build_spritesheet_filename, extract_frames_from_strip, process_folder_to_spritesheet,
        process_frame_list,
    },
};
use serde::Serialize;
use std::collections::BTreeSet;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;
use tauri::State;

#[derive(Clone, PartialEq, Eq)]
struct BgCacheKey {
    source_path: PathBuf,
    remove_background: bool,
    bg_tolerance: u32,
    despill: bool,
    erode_edges: u32,
    remove_interior_holes: bool,
}

struct AppState {
    source_path: Option<PathBuf>,
    source_image: Option<RgbaImage>,
    bg_cache: Option<(BgCacheKey, RgbaImage)>,
    project_root: PathBuf,
}

impl AppState {
    fn new() -> Self {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        // Resolver raíz donde viven palettes/, presets/, output/
        let project_root = if cwd.join("presets").is_dir() {
            cwd
        } else if let Some(parent) = cwd.parent() {
            if parent.join("presets").is_dir() {
                parent.to_path_buf()
            } else {
                cwd
            }
        } else {
            cwd
        };

        Self {
            source_path: None,
            source_image: None,
            bg_cache: None,
            project_root,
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
struct ProcessResponse {
    width: u32,
    height: u32,
    rgba_b64: String,
    palette: Vec<String>,
    color_count: usize,
    elapsed_ms: f64,
    unity_filename: String,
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
    let mut unique: BTreeSet<[u8; 3]> = BTreeSet::new();
    for px in img.as_raw().chunks_exact(4) {
        if px[3] > 0 {
            unique.insert([px[0], px[1], px[2]]);
        }
    }
    let total = unique.len();
    let hex_list = unique
        .into_iter()
        .take(max_colors)
        .map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"))
        .collect();
    (hex_list, total)
}

fn resolve_palette_path(root: &Path, cfg: &mut PixelarConfig) {
    if let Some(ref p) = cfg.palette_path {
        if !p.is_absolute() {
            let candidate = root.join("palettes").join(p);
            if candidate.exists() {
                cfg.palette_path = Some(candidate);
            } else {
                let alt = root.join(p);
                if alt.exists() {
                    cfg.palette_path = Some(alt);
                }
            }
        }
    }
}

#[tauri::command]
fn open_image_file(
    path: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<OpenImageResponse, String> {
    let p = PathBuf::from(&path);
    let img = image::open(&p)
        .map_err(|e| format!("No se pudo abrir la imagen: {e}"))?
        .to_rgba8();
    let (w, h) = img.dimensions();

    // Miniatura liviana para el panel Original (máx 240 px)
    let thumb = if w > 240 || h > 240 {
        let ratio = (240.0 / w as f64).min(240.0 / h as f64);
        let tw = ((w as f64 * ratio).round() as u32).max(1);
        let th = ((h as f64 * ratio).round() as u32).max(1);
        image::imageops::resize(&img, tw, th, image::imageops::FilterType::Lanczos3)
    } else {
        img.clone()
    };
    let preview_png_b64 = encode_png_b64(&thumb)?;
    let filename = p
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("sprite.png")
        .to_string();

    let mut guard = state.lock().map_err(|_| "Estado bloqueado".to_string())?;
    guard.source_path = Some(p);
    guard.source_image = Some(img);
    guard.bg_cache = None;

    Ok(OpenImageResponse {
        path,
        filename,
        width: w,
        height: h,
        preview_png_b64,
    })
}

#[tauri::command]
fn process_current_image(
    mut cfg: PixelarConfig,
    state: State<'_, Mutex<AppState>>,
) -> Result<ProcessResponse, String> {
    let t0 = Instant::now();
    let mut guard = state.lock().map_err(|_| "Estado bloqueado".to_string())?;

    let src_path = guard
        .source_path
        .clone()
        .ok_or_else(|| "No hay imagen cargada.".to_string())?;
    let root = guard.project_root.clone();
    resolve_palette_path(&root, &mut cfg);

    let cache_key = BgCacheKey {
        source_path: src_path.clone(),
        remove_background: cfg.remove_background,
        bg_tolerance: cfg.bg_tolerance,
        despill: cfg.despill,
        erode_edges: cfg.erode_edges,
        remove_interior_holes: cfg.remove_interior_holes,
    };

    let cleaned = if let Some((ref cached_key, ref cached_img)) = guard.bg_cache {
        if *cached_key == cache_key {
            cached_img.clone()
        } else {
            let src = guard
                .source_image
                .as_ref()
                .ok_or_else(|| "No hay imagen cargada.".to_string())?;
            let fresh = if cfg.remove_background {
                remove_solid_background(
                    src,
                    cfg.bg_tolerance,
                    cfg.erode_edges,
                    cfg.despill,
                    None,
                    cfg.remove_interior_holes,
                )
            } else {
                src.clone()
            };
            guard.bg_cache = Some((cache_key, fresh.clone()));
            fresh
        }
    } else {
        let src = guard
            .source_image
            .as_ref()
            .ok_or_else(|| "No hay imagen cargada.".to_string())?;
        let fresh = if cfg.remove_background {
            remove_solid_background(
                src,
                cfg.bg_tolerance,
                cfg.erode_edges,
                cfg.despill,
                None,
                cfg.remove_interior_holes,
            )
        } else {
            src.clone()
        };
        guard.bg_cache = Some((cache_key, fresh.clone()));
        fresh
    };
    drop(guard);

    let max_pad = cfg.target_width.min(cfg.target_height).saturating_sub(1) / 2;
    let pad = cfg.padding.min(max_pad);
    let inner = (
        cfg.target_width.saturating_sub(2 * pad).max(1),
        cfg.target_height.saturating_sub(2 * pad).max(1),
    );

    let pix = pixelize_sprite(
        &cleaned,
        inner,
        cfg.alpha_threshold,
        cfg.max_colors,
        cfg.palette_path.as_deref(),
        cfg.sampling_mode,
        cfg.outline_mode,
    )?;
    let result = frame_sprite(
        &pix,
        (cfg.target_width, cfg.target_height),
        cfg.alignment,
        pad,
    );

    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let (palette, color_count) = extract_hex_palette(&result, 64);
    let rgba_b64 = base64::engine::general_purpose::STANDARD.encode(result.as_raw());
    let src_name = src_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("sprite");
    let unity_filename = build_unity_filename(src_name, &cfg, "spr");

    Ok(ProcessResponse {
        width: result.width(),
        height: result.height(),
        rgba_b64,
        palette,
        color_count,
        elapsed_ms,
        unity_filename,
    })
}

#[tauri::command]
fn process_strip_file(
    path: String,
    mut cfg: PixelarConfig,
    state: State<'_, Mutex<AppState>>,
) -> Result<SheetProcessResponse, String> {
    let t0 = Instant::now();
    let root = state
        .lock()
        .map_err(|_| "Estado bloqueado".to_string())?
        .project_root
        .clone();
    resolve_palette_path(&root, &mut cfg);

    let p = PathBuf::from(&path);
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

    let src_name = p.file_name().and_then(|s| s.to_str()).unwrap_or("anim");
    let unity_filename = build_spritesheet_filename(src_name, frames.len(), "spr");

    Ok(SheetProcessResponse {
        frames: frames
            .iter()
            .map(|f| FramePayload {
                width: f.width(),
                height: f.height(),
                rgba_b64: base64::engine::general_purpose::STANDARD.encode(f.as_raw()),
            })
            .collect(),
        sheet_width: sheet.width(),
        sheet_height: sheet.height(),
        sheet_rgba_b64: base64::engine::general_purpose::STANDARD.encode(sheet.as_raw()),
        palette,
        elapsed_ms,
        unity_filename,
    })
}

#[tauri::command]
fn process_frames_folder(
    folder: String,
    mut cfg: PixelarConfig,
    state: State<'_, Mutex<AppState>>,
) -> Result<SheetProcessResponse, String> {
    let t0 = Instant::now();
    let root = state
        .lock()
        .map_err(|_| "Estado bloqueado".to_string())?
        .project_root
        .clone();
    resolve_palette_path(&root, &mut cfg);

    let p = PathBuf::from(&folder);
    let (frames, sheet) = process_folder_to_spritesheet(&p, &cfg)?;
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let (palette, _) = extract_hex_palette(&sheet, 64);
    let src_name = p.file_name().and_then(|s| s.to_str()).unwrap_or("anim");
    let unity_filename = build_spritesheet_filename(src_name, frames.len(), "spr");

    Ok(SheetProcessResponse {
        frames: frames
            .iter()
            .map(|f| FramePayload {
                width: f.width(),
                height: f.height(),
                rgba_b64: base64::engine::general_purpose::STANDARD.encode(f.as_raw()),
            })
            .collect(),
        sheet_width: sheet.width(),
        sheet_height: sheet.height(),
        sheet_rgba_b64: base64::engine::general_purpose::STANDARD.encode(sheet.as_raw()),
        palette,
        elapsed_ms,
        unity_filename,
    })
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
    let root = state
        .lock()
        .map_err(|_| "Estado bloqueado".to_string())?
        .project_root
        .clone();
    let dir = root.join("presets");
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|d| d.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
        .filter_map(|p| p.file_stem().and_then(|s| s.to_str()).map(|s| s.to_string()))
        .collect();
    names.sort();
    Ok(names)
}

#[tauri::command]
fn load_preset_file(
    name: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<PixelarConfig, String> {
    let root = state
        .lock()
        .map_err(|_| "Estado bloqueado".to_string())?
        .project_root
        .clone();
    let p = root.join("presets").join(format!("{name}.json"));
    load_preset(&p)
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
    let root = state
        .lock()
        .map_err(|_| "Estado bloqueado".to_string())?
        .project_root
        .clone();
    let dir = root.join("palettes");
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|d| d.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("hex"))
        .filter_map(|p| p.file_name().and_then(|s| s.to_str()).map(|s| s.to_string()))
        .collect();
    names.sort();
    Ok(names)
}

#[tauri::command]
fn run_batch_job(
    input_dir: String,
    output_dir: String,
    mut cfg: PixelarConfig,
    state: State<'_, Mutex<AppState>>,
) -> Result<BatchSummaryResponse, String> {
    let root = state
        .lock()
        .map_err(|_| "Estado bloqueado".to_string())?
        .project_root
        .clone();
    resolve_palette_path(&root, &mut cfg);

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
}

#[tauri::command]
fn get_workspace_info(
    state: State<'_, Mutex<AppState>>,
) -> Result<WorkspaceInfoResponse, String> {
    let root = state
        .lock()
        .map_err(|_| "Estado bloqueado".to_string())?
        .project_root
        .clone();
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
                    let mtime = e
                        .metadata()
                        .and_then(|m| m.modified())
                        .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                    entries.push((mtime, p));
                }
            }
        }
    }
    entries.sort_by(|a, b| b.0.cmp(&a.0));

    let mut recent_outputs = Vec::new();
    for (_, p) in entries.into_iter().take(6) {
        if let Ok(dyn_img) = image::open(&p) {
            let rgba = dyn_img.to_rgba8();
            let (w, h) = rgba.dimensions();
            if let Ok(thumb_png_b64) = encode_png_b64(&rgba) {
                let filename = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("sprite.png")
                    .to_string();
                recent_outputs.push(RecentFileEntry {
                    path: p.to_string_lossy().to_string(),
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

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Mutex::new(AppState::new()))
        .invoke_handler(tauri::generate_handler![
            open_image_file,
            process_current_image,
            process_strip_file,
            process_frames_folder,
            export_rgba_png,
            export_to_default_output,
            list_presets,
            load_preset_file,
            save_preset_file,
            list_palettes,
            run_batch_job,
            get_workspace_info,
            get_ai_config,
            save_ai_config,
            ai_copilot_chat,
        ])
        .run(tauri::generate_context!())
        .expect("Error ejecutando PIXELAR-R");
}
