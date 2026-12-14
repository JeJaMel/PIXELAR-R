//! PIXELAR-R CLI (`pixelar`): pipeline headless de Pixel Art 2D + Watch Mode para Unity 6 y Godot 4.

use image::RgbaImage;
use pixelar_core::{
    background::remove_solid_background,
    batch::process_batch_parallel,
    config::{OutlineMode, PixelarConfig, SheetLayout},
    godot::{write_godot_import_file, write_godot_spriteframes_tres, GodotTextureKind},
    lighting::{
        build_secondary_map_filename, generate_emission_map, generate_normal_map,
        suggest_emissive_colors,
    },
    palette_swap::{
        build_indexed_filename, build_lut_filename, build_lut_image, encode_indexed_sprite,
        extract_unique_rgb_colors, generate_variant_palette, PaletteVariant,
    },
    pipeline::{build_unity_filename, export_png, process_image},
    presets::load_preset,
    spritesheet::{
        build_anim_meta_filename, build_sheet_anim_metadata, build_spritesheet_grid_filename,
        compute_sheet_grid, export_anim_metadata, extract_frames_from_strip, is_supported_image,
        pack_spritesheet_grid, process_folder_to_spritesheet, process_frame_list,
    },
};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

#[derive(Debug, Clone, PartialEq, Eq)]
enum CommandKind {
    Convert,
    Sheet,
    Batch,
    Watch,
}

#[derive(Debug, Clone)]
struct CliOptions {
    cmd: CommandKind,
    input: PathBuf,
    output: PathBuf,
    cfg: PixelarConfig,
    export_palette_swap: bool,
    export_godot: bool,
    godot_res_dir: Option<String>,
    watch_interval_ms: u64,
    watch_once: bool,
}

fn print_usage() {
    println!(
        "PIXELAR-R CLI (pixelar v{ver}) — Pipeline headless para Unity 6 y Godot 4\n\
\n\
USO:\n\
  pixelar convert <INPUT> <OUTPUT_FILE_OR_DIR> [OPCIONES]\n\
  pixelar sheet   <INPUT_STRIP_OR_DIR> <OUTPUT_DIR> [OPCIONES]\n\
  pixelar batch   <INPUT_DIR> <OUTPUT_DIR> [OPCIONES]\n\
  pixelar watch   <INPUT_DIR> <OUTPUT_DIR> [OPCIONES]\n\
\n\
OPCIONES:\n\
  --preset <RUTA_O_NOMBRE>        Carga un preset JSON (ej. personaje_64px o ./presets/item_16px.json)\n\
  --size <WxH>                    Resolución destino (ej. 64x64, 320x180)\n\
  --palette <RUTA_HEX>            Paleta .hex personalizada\n\
  --colors <N>                    Máx. colores Oklab (0 = sin límite)\n\
  --outline <none|black|dark_auto> Contorno 1 px (dark_auto = Hue-Shift Oklch)\n\
  --layout <horizontal|compact_2d|fixed_cols> Empaquetado de Sprite Sheet\n\
  --cols <N>                      Columnas fijas (con --layout fixed_cols)\n\
  --fps <N>                       FPS de animación (default: 8)\n\
  --no-loop                       Desactiva Loop Time en .anim.json / .tres\n\
  --background                    Modo Paisaje / Fondo (opaco + Bayer dithering)\n\
  --seamless-x                    Elimina costura horizontal (Seamless X)\n\
  --seamless-y                    Elimina costura vertical (Seamless Y)\n\
  --normal                        Genera Normal Map (*_n.png)\n\
  --emission                      Genera Emission Mask (*_e.png, auto-brillo si no hay colores)\n\
  --palette-swap                  Genera Pack LUT (*_idx.png + 7 LUTs K×1)\n\
  --godot                         Genera archivos Godot 4 (.png.import + SpriteFrames .tres)\n\
  --godot-res-dir <RES_DIR>       Prefijo res:// explícito si no se detecta project.godot\n\
  --interval-ms <MS>              Intervalo de sondeo en watch (default: 500)\n\
  --once                          En watch: ejecuta una pasada y termina\n\
  -h, --help                      Muestra esta ayuda\n\
  -V, --version                   Muestra la versión",
        ver = env!("CARGO_PKG_VERSION")
    );
}

fn resolve_preset_path(spec: &str) -> PathBuf {
    let direct = PathBuf::from(spec);
    if direct.is_file() {
        return direct;
    }
    let with_json = if spec.ends_with(".json") {
        spec.to_string()
    } else {
        format!("{spec}.json")
    };
    let in_presets = Path::new("presets").join(&with_json);
    if in_presets.is_file() {
        return in_presets;
    }
    direct
}

fn parse_size(raw: &str) -> Result<(u32, u32), String> {
    let low = raw.to_ascii_lowercase();
    let (ws, hs) = low
        .split_once('x')
        .ok_or_else(|| format!("Formato --size inválido '{raw}' (usa WxH, ej. 64x64)"))?;
    let w: u32 = ws
        .parse()
        .map_err(|_| format!("Ancho inválido en --size '{raw}'"))?;
    let h: u32 = hs
        .parse()
        .map_err(|_| format!("Alto inválido en --size '{raw}'"))?;
    Ok((w.clamp(4, 1280), h.clamp(4, 1280)))
}

fn parse_args(args: &[String]) -> Result<Option<CliOptions>, String> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "help") {
        print_usage();
        return Ok(None);
    }
    if matches!(args[0].as_str(), "-V" | "--version") {
        println!("pixelar {}", env!("CARGO_PKG_VERSION"));
        return Ok(None);
    }

    let cmd = match args[0].as_str() {
        "convert" => CommandKind::Convert,
        "sheet" => CommandKind::Sheet,
        "batch" => CommandKind::Batch,
        "watch" => CommandKind::Watch,
        other => {
            return Err(format!(
                "Subcomando desconocido '{other}'. Usa: convert | sheet | batch | watch"
            ))
        }
    };

    if args.len() < 3 {
        return Err("Faltan argumentos posicionales: <INPUT> <OUTPUT>".to_string());
    }
    let input = PathBuf::from(&args[1]);
    let output = PathBuf::from(&args[2]);

    let mut cfg = PixelarConfig::default();
    let mut export_palette_swap = false;
    let mut export_godot = false;
    let mut godot_res_dir: Option<String> = None;
    let mut watch_interval_ms = 500u64;
    let mut watch_once = false;

    // Primera pasada: cargar --preset primero para que los demás flags puedan sobreescribirlo
    let mut i = 3usize;
    while i < args.len() {
        if args[i] == "--preset" {
            let val = args
                .get(i + 1)
                .ok_or_else(|| "Falta valor para --preset".to_string())?;
            let path = resolve_preset_path(val);
            cfg = load_preset(&path)?;
            i += 2;
        } else {
            i += 1;
        }
    }

    // Segunda pasada: aplicar overrides CLI
    let mut i = 3usize;
    while i < args.len() {
        let flag = args[i].as_str();
        match flag {
            "--preset" => {
                i += 2;
            }
            "--size" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| "Falta valor para --size".to_string())?;
                let (w, h) = parse_size(val)?;
                cfg.target_width = w;
                cfg.target_height = h;
                i += 2;
            }
            "--palette" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| "Falta valor para --palette".to_string())?;
                cfg.palette_path = Some(PathBuf::from(val));
                i += 2;
            }
            "--colors" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| "Falta valor para --colors".to_string())?;
                let n: usize = val
                    .parse()
                    .map_err(|_| format!("Valor inválido para --colors: {val}"))?;
                cfg.max_colors = if n == 0 { None } else { Some(n) };
                i += 2;
            }
            "--outline" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| "Falta valor para --outline".to_string())?;
                cfg.outline_mode = match val.to_ascii_lowercase().as_str() {
                    "none" => OutlineMode::None,
                    "black" => OutlineMode::Black,
                    "dark_auto" | "hue_shift" => OutlineMode::DarkAuto,
                    _ => return Err(format!("Outline inválido '{val}' (none|black|dark_auto)")),
                };
                i += 2;
            }
            "--layout" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| "Falta valor para --layout".to_string())?;
                cfg.sheet_layout = match val.to_ascii_lowercase().as_str() {
                    "horizontal" | "strip" => SheetLayout::Horizontal,
                    "compact_2d" | "2d" | "grid" => SheetLayout::Compact2d,
                    "fixed_cols" | "cols" => SheetLayout::FixedCols,
                    _ => {
                        return Err(format!(
                            "Layout inválido '{val}' (horizontal|compact_2d|fixed_cols)"
                        ))
                    }
                };
                i += 2;
            }
            "--cols" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| "Falta valor para --cols".to_string())?;
                cfg.sheet_columns = val
                    .parse::<u32>()
                    .map_err(|_| format!("Valor inválido para --cols: {val}"))?
                    .clamp(1, 64);
                i += 2;
            }
            "--fps" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| "Falta valor para --fps".to_string())?;
                cfg.anim_fps = val
                    .parse::<u32>()
                    .map_err(|_| format!("Valor inválido para --fps: {val}"))?
                    .clamp(1, 60);
                i += 2;
            }
            "--no-loop" => {
                cfg.anim_loop = false;
                i += 1;
            }
            "--background" => {
                cfg.is_background_mode = true;
                i += 1;
            }
            "--seamless-x" => {
                cfg.seamless_x = true;
                cfg.tileable_x = true;
                i += 1;
            }
            "--seamless-y" => {
                cfg.seamless_y = true;
                i += 1;
            }
            "--normal" => {
                cfg.lighting.export_normal = true;
                i += 1;
            }
            "--emission" => {
                cfg.lighting.export_emission = true;
                i += 1;
            }
            "--palette-swap" => {
                export_palette_swap = true;
                i += 1;
            }
            "--godot" => {
                export_godot = true;
                i += 1;
            }
            "--godot-res-dir" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| "Falta valor para --godot-res-dir".to_string())?;
                godot_res_dir = Some(val.clone());
                i += 2;
            }
            "--interval-ms" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| "Falta valor para --interval-ms".to_string())?;
                watch_interval_ms = val
                    .parse::<u64>()
                    .map_err(|_| format!("Valor inválido para --interval-ms: {val}"))?
                    .max(100);
                i += 2;
            }
            "--once" => {
                watch_once = true;
                i += 1;
            }
            other => return Err(format!("Opción desconocida: {other}")),
        }
    }

    Ok(Some(CliOptions {
        cmd,
        input,
        output,
        cfg,
        export_palette_swap,
        export_godot,
        godot_res_dir,
        watch_interval_ms,
        watch_once,
    }))
}

fn collect_unique_palette(img: &RgbaImage, limit: usize) -> Vec<[u8; 3]> {
    extract_unique_rgb_colors(img, limit).0
}

fn export_secondary_and_extras(
    main_img: &RgbaImage,
    main_path: &Path,
    frames_grid: Option<(&[RgbaImage], u32, u32)>,
    opts: &CliOptions,
) -> Result<Vec<PathBuf>, String> {
    let mut extras = Vec::new();
    let parent = main_path.parent().unwrap_or_else(|| Path::new("."));
    let base_fname = main_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("spr_sprite.png");

    if opts.export_godot {
        extras.push(write_godot_import_file(
            main_path,
            GodotTextureKind::Sprite,
            opts.godot_res_dir.as_deref(),
        )?);
    }

    let mut lcfg = opts.cfg.lighting.clone();
    lcfg.tileable_x = opts.cfg.is_background_mode && (opts.cfg.tileable_x || opts.cfg.seamless_x);
    if lcfg.export_emission && lcfg.emissive_colors.is_empty() {
        let pal = collect_unique_palette(main_img, 64);
        lcfg.emissive_colors = suggest_emissive_colors(&pal, 4);
    }

    if lcfg.export_normal {
        let nmap = if let Some((frames, cols, rows)) = frames_grid {
            let cell = frames.first().map(|f| f.dimensions()).unwrap_or((1, 1));
            let n_frames: Vec<RgbaImage> = frames
                .iter()
                .map(|f| generate_normal_map(f, &lcfg))
                .collect();
            pack_spritesheet_grid(&n_frames, cell, cols, rows, opts.cfg.alignment, 0)?
        } else {
            generate_normal_map(main_img, &lcfg)
        };
        let n_path = parent.join(build_secondary_map_filename(base_fname, "n"));
        export_png(&nmap, &n_path)?;
        if opts.export_godot {
            extras.push(write_godot_import_file(
                &n_path,
                GodotTextureKind::NormalMap,
                opts.godot_res_dir.as_deref(),
            )?);
        }
        extras.push(n_path);
    }

    if lcfg.export_emission {
        let emap = if let Some((frames, cols, rows)) = frames_grid {
            let cell = frames.first().map(|f| f.dimensions()).unwrap_or((1, 1));
            let e_frames: Vec<RgbaImage> = frames
                .iter()
                .map(|f| generate_emission_map(f, &lcfg))
                .collect();
            pack_spritesheet_grid(&e_frames, cell, cols, rows, opts.cfg.alignment, 0)?
        } else {
            generate_emission_map(main_img, &lcfg)
        };
        let e_path = parent.join(build_secondary_map_filename(base_fname, "e"));
        export_png(&emap, &e_path)?;
        if opts.export_godot {
            extras.push(write_godot_import_file(
                &e_path,
                GodotTextureKind::EmissionMask,
                opts.godot_res_dir.as_deref(),
            )?);
        }
        extras.push(e_path);
    }

    if opts.export_palette_swap {
        let enc = encode_indexed_sprite(main_img);
        let idx_path = parent.join(build_indexed_filename(base_fname));
        export_png(&enc.indexed, &idx_path)?;
        if opts.export_godot {
            extras.push(write_godot_import_file(
                &idx_path,
                GodotTextureKind::IndexedOrLut,
                opts.godot_res_dir.as_deref(),
            )?);
        }
        extras.push(idx_path);

        let base_lut_path = parent.join(build_lut_filename(base_fname, PaletteVariant::Base.suffix()));
        export_png(&build_lut_image(&enc.palette), &base_lut_path)?;
        if opts.export_godot {
            extras.push(write_godot_import_file(
                &base_lut_path,
                GodotTextureKind::IndexedOrLut,
                opts.godot_res_dir.as_deref(),
            )?);
        }
        extras.push(base_lut_path);

        for &var in PaletteVariant::all_swaps() {
            let vp = generate_variant_palette(&enc.palette, var);
            let lut_path = parent.join(build_lut_filename(base_fname, var.suffix()));
            export_png(&build_lut_image(&vp), &lut_path)?;
            if opts.export_godot {
                extras.push(write_godot_import_file(
                    &lut_path,
                    GodotTextureKind::IndexedOrLut,
                    opts.godot_res_dir.as_deref(),
                )?);
            }
            extras.push(lut_path);
        }
    }

    Ok(extras)
}

fn run_convert_single(input: &Path, output: &Path, opts: &CliOptions) -> Result<PathBuf, String> {
    let t0 = Instant::now();
    let img = image::open(input)
        .map_err(|e| format!("No se pudo abrir {}: {e}", input.display()))?
        .to_rgba8();
    let result = process_image(&img, &opts.cfg)?;

    let out_path = if output.extension().and_then(|s| s.to_str()).map(|s| s.eq_ignore_ascii_case("png")).unwrap_or(false) {
        output.to_path_buf()
    } else {
        let name = input.file_name().and_then(|s| s.to_str()).unwrap_or("sprite");
        let prefix = if opts.cfg.is_background_mode { "bg" } else { "spr" };
        output.join(build_unity_filename(name, &opts.cfg, prefix))
    };

    let saved = export_png(&result, &out_path)?;
    let extras = export_secondary_and_extras(&result, &saved, None, opts)?;
    println!(
        "✓ {} → {} ({}×{}, +{} extras, {:.1} ms)",
        input.display(),
        saved.display(),
        result.width(),
        result.height(),
        extras.len(),
        t0.elapsed().as_secs_f64() * 1000.0
    );
    Ok(saved)
}

fn run_sheet(input: &Path, output_dir: &Path, opts: &CliOptions) -> Result<PathBuf, String> {
    let t0 = Instant::now();
    let (frames, sheet) = if input.is_dir() {
        process_folder_to_spritesheet(input, &opts.cfg)?
    } else {
        let raw = image::open(input)
            .map_err(|e| format!("No se pudo abrir tira {}: {e}", input.display()))?
            .to_rgba8();
        let cleaned = if opts.cfg.remove_background {
            remove_solid_background(
                &raw,
                opts.cfg.bg_tolerance,
                opts.cfg.erode_edges,
                opts.cfg.despill,
                None,
                opts.cfg.remove_interior_holes,
            )
        } else {
            raw
        };
        let extracted = extract_frames_from_strip(&cleaned, 16, 2);
        if extracted.is_empty() {
            return Err("No se detectaron frames visibles en la tira.".to_string());
        }
        process_frame_list(&extracted, &opts.cfg, false)?
    };

    let cell = (opts.cfg.target_width, opts.cfg.target_height);
    let (cols, rows) = compute_sheet_grid(
        frames.len(),
        cell,
        opts.cfg.sheet_layout,
        opts.cfg.sheet_columns,
    );
    let src_name = input.file_name().and_then(|s| s.to_str()).unwrap_or("anim");
    let out_name = build_spritesheet_grid_filename(src_name, cols, rows, "spr");
    let out_path = output_dir.join(&out_name);
    let saved = export_png(&sheet, &out_path)?;

    let meta = build_sheet_anim_metadata(
        &out_name,
        frames.len(),
        cols,
        rows,
        cell.0,
        cell.1,
        opts.cfg.pixels_per_unit,
        opts.cfg.alignment,
        opts.cfg.anim_fps,
        opts.cfg.anim_loop,
        Vec::new(),
    );

    if opts.cfg.export_anim_meta {
        let meta_path = output_dir.join(build_anim_meta_filename(&out_name));
        export_anim_metadata(&meta, &meta_path)?;
    }

    let mut extras = export_secondary_and_extras(&sheet, &saved, Some((&frames, cols, rows)), opts)?;
    if opts.export_godot {
        extras.push(write_godot_spriteframes_tres(
            &saved,
            &meta,
            opts.godot_res_dir.as_deref(),
        )?);
    }

    println!(
        "✓ {} → {} ({} frames, {}×{}, +{} extras, {:.1} ms)",
        input.display(),
        saved.display(),
        frames.len(),
        cols,
        rows,
        extras.len(),
        t0.elapsed().as_secs_f64() * 1000.0
    );
    Ok(saved)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileStamp {
    modified: SystemTime,
    len: u64,
}

struct WatchSnapshot {
    singles: HashMap<PathBuf, FileStamp>,
    folders: HashMap<PathBuf, Vec<(PathBuf, FileStamp)>>,
}

fn scan_watch_stamps(dir: &Path) -> Result<WatchSnapshot, String> {
    let mut singles = HashMap::new();
    let mut folders = HashMap::new();

    let rd = fs::read_dir(dir).map_err(|e| format!("Error leyendo {}: {e}", dir.display()))?;
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_file() && is_supported_image(&p) {
            if let Ok(md) = entry.metadata() {
                let stamp = FileStamp {
                    modified: md.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                    len: md.len(),
                };
                singles.insert(p, stamp);
            }
        } else if p.is_dir() {
            let mut sub_stamps = Vec::new();
            if let Ok(sub_rd) = fs::read_dir(&p) {
                for sub_e in sub_rd.flatten() {
                    let sp = sub_e.path();
                    if sp.is_file() && is_supported_image(&sp) {
                        if let Ok(md) = sub_e.metadata() {
                            sub_stamps.push((
                                sp,
                                FileStamp {
                                    modified: md.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                                    len: md.len(),
                                },
                            ));
                        }
                    }
                }
            }
            if !sub_stamps.is_empty() {
                sub_stamps.sort_by(|a, b| a.0.cmp(&b.0));
                folders.insert(p, sub_stamps);
            }
        }
    }

    Ok(WatchSnapshot { singles, folders })
}

fn run_watch(opts: &CliOptions) -> Result<(), String> {
    if !opts.input.is_dir() {
        return Err(format!(
            "Carpeta de entrada inválida para watch: {}",
            opts.input.display()
        ));
    }
    fs::create_dir_all(&opts.output)
        .map_err(|e| format!("No se pudo crear carpeta de salida: {e}"))?;

    println!(
        "● PIXELAR-R Watch Mode activo: {} → {} (intervalo {} ms)",
        opts.input.display(),
        opts.output.display(),
        opts.watch_interval_ms
    );

    let mut seen_singles: HashMap<PathBuf, FileStamp> = HashMap::new();
    let mut seen_folders: HashMap<PathBuf, Vec<(PathBuf, FileStamp)>> = HashMap::new();

    loop {
        let WatchSnapshot {
            singles: cur_singles,
            folders: cur_folders,
        } = scan_watch_stamps(&opts.input)?;

        let mut single_paths: Vec<PathBuf> = cur_singles.keys().cloned().collect();
        single_paths.sort();
        for p in single_paths {
            let stamp = &cur_singles[&p];
            if seen_singles.get(&p) != Some(stamp) {
                match run_convert_single(&p, &opts.output, opts) {
                    Ok(_) => {
                        seen_singles.insert(p, stamp.clone());
                    }
                    Err(e) => {
                        eprintln!("⚠ [watch] {}: {e}", p.display());
                    }
                }
            }
        }
        seen_singles.retain(|k, _| cur_singles.contains_key(k));

        let mut folder_paths: Vec<PathBuf> = cur_folders.keys().cloned().collect();
        folder_paths.sort();
        for dir in folder_paths {
            let stamps = &cur_folders[&dir];
            if seen_folders.get(&dir) != Some(stamps) {
                match run_sheet(&dir, &opts.output, opts) {
                    Ok(_) => {
                        seen_folders.insert(dir, stamps.clone());
                    }
                    Err(e) => {
                        eprintln!("⚠ [watch] {}: {e}", dir.display());
                    }
                }
            }
        }
        seen_folders.retain(|k, _| cur_folders.contains_key(k));

        if opts.watch_once {
            break;
        }
        thread::sleep(Duration::from_millis(opts.watch_interval_ms));
    }
    Ok(())
}

fn execute(opts: CliOptions) -> Result<(), String> {
    match opts.cmd {
        CommandKind::Convert => {
            run_convert_single(&opts.input, &opts.output, &opts)?;
            Ok(())
        }
        CommandKind::Sheet => {
            run_sheet(&opts.input, &opts.output, &opts)?;
            Ok(())
        }
        CommandKind::Batch => {
            let report = process_batch_parallel(&opts.input, &opts.output, &opts.cfg, true)?;
            for item in &report.items {
                if item.ok {
                    if let Some(ref out_p) = item.output {
                        if opts.export_godot {
                            let _ = write_godot_import_file(
                                out_p,
                                GodotTextureKind::Sprite,
                                opts.godot_res_dir.as_deref(),
                            );
                        }
                        println!("✓ {} → {}", item.source.display(), out_p.display());
                    }
                } else {
                    eprintln!(
                        "✗ {}: {}",
                        item.source.display(),
                        item.error.as_deref().unwrap_or("Error")
                    );
                }
            }
            println!(
                "Lote completado: {}/{} en {:.1} ms",
                report.succeeded(),
                report.items.len(),
                report.elapsed_ms
            );
            if report.failed() > 0 {
                Err(format!("{} elementos fallaron en el lote", report.failed()))
            } else {
                Ok(())
            }
        }
        CommandKind::Watch => run_watch(&opts),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match parse_args(&args) {
        Ok(None) => ExitCode::SUCCESS,
        Ok(Some(opts)) => match execute(opts) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("Error: {err}");
                ExitCode::FAILURE
            }
        },
        Err(err) => {
            eprintln!("Error: {err}\nUsa `pixelar --help` para ver la ayuda.");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgba};

    #[test]
    fn cli_watch_once_exports_sprite_normal_lut_and_godot_files() {
        let base = env::temp_dir().join("pixelar_cli_watch_test");
        let in_dir = base.join("raw");
        let out_dir = base.join("godot_proj").join("sprites");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&in_dir).expect("mkdir in");
        fs::create_dir_all(&out_dir).expect("mkdir out");
        fs::write(base.join("godot_proj").join("project.godot"), "[application]\n")
            .expect("project.godot");

        let mut img = RgbaImage::from_pixel(32, 32, Rgba([255, 0, 255, 255]));
        for y in 6..26 {
            for x in 6..26 {
                img.put_pixel(x, y, Rgba([60, 180, 95, 255]));
            }
        }
        img.save_with_format(in_dir.join("goblin.png"), ImageFormat::Png)
            .expect("save raw");

        let args: Vec<String> = vec![
            "watch",
            in_dir.to_str().unwrap(),
            out_dir.to_str().unwrap(),
            "--size",
            "16x16",
            "--normal",
            "--palette-swap",
            "--godot",
            "--once",
        ]
        .into_iter()
        .map(String::from)
        .collect();

        let opts = parse_args(&args).expect("parse ok").expect("some opts");
        execute(opts).expect("watch once ok");

        assert!(out_dir.join("spr_goblin_16x16.png").is_file());
        assert!(out_dir.join("spr_goblin_16x16.png.import").is_file());
        assert!(out_dir.join("spr_goblin_16x16_n.png").is_file());
        assert!(out_dir.join("spr_goblin_16x16_n.png.import").is_file());
        assert!(out_dir.join("spr_goblin_16x16_idx.png").is_file());
        assert!(out_dir.join("spr_goblin_16x16_lut_fire.png").is_file());

        let imp_text =
            fs::read_to_string(out_dir.join("spr_goblin_16x16.png.import")).expect("read import");
        assert!(imp_text.contains("source_file=\"res://sprites/spr_goblin_16x16.png\""));

        let _ = fs::remove_dir_all(&base);
    }
}
