//! Detección de frames, normalización de escala compartida y empaquetado de sprite sheets.

use crate::background::remove_solid_background;
use crate::config::{Alignment, OutlineMode, PixelarConfig, SheetLayout};
use crate::pipeline::frame_sprite;
use crate::pixelize::{
    add_pixel_outline, adjust_contrast_saturation, auto_crop, binarize_alpha,
    build_median_cut_palette, load_hex_palette, pixelize_sprite, quantize_to_palette,
    remove_orphan_pixels,
};
use image::RgbaImage;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::fs;
use std::path::{Path, PathBuf};

pub fn is_supported_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| matches!(e.to_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp"))
        .unwrap_or(false)
}

/// Ordenamiento natural para nombres como walk_1.png, walk_2.png, walk_10.png.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let mut ai = a.chars().peekable();
    let mut bi = b.chars().peekable();
    while let (Some(&ac), Some(&bc)) = (ai.peek(), bi.peek()) {
        if ac.is_ascii_digit() && bc.is_ascii_digit() {
            let mut av = 0u64;
            while let Some(&c) = ai.peek() {
                if c.is_ascii_digit() {
                    av = av.saturating_mul(10).saturating_add((c as u8 - b'0') as u64);
                    ai.next();
                } else {
                    break;
                }
            }
            let mut bv = 0u64;
            while let Some(&c) = bi.peek() {
                if c.is_ascii_digit() {
                    bv = bv.saturating_mul(10).saturating_add((c as u8 - b'0') as u64);
                    bi.next();
                } else {
                    break;
                }
            }
            match av.cmp(&bv) {
                std::cmp::Ordering::Equal => continue,
                ord => return ord,
            }
        } else {
            let al = ac.to_ascii_lowercase();
            let bl = bc.to_ascii_lowercase();
            ai.next();
            bi.next();
            match al.cmp(&bl) {
                std::cmp::Ordering::Equal => continue,
                ord => return ord,
            }
        }
    }
    a.len().cmp(&b.len())
}

pub fn load_frames_from_folder(folder: &Path) -> Result<Vec<RgbaImage>, String> {
    let entries = fs::read_dir(folder)
        .map_err(|e| format!("No se pudo leer la carpeta {}: {e}", folder.display()))?;
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|de| de.path()))
        .filter(|p| p.is_file() && is_supported_image(p))
        .collect();

    files.sort_by(|a, b| {
        let an = a.file_name().and_then(|s| s.to_str()).unwrap_or("");
        let bn = b.file_name().and_then(|s| s.to_str()).unwrap_or("");
        natural_cmp(an, bn)
    });

    if files.is_empty() {
        return Err(format!("No se encontraron imágenes en {}", folder.display()));
    }

    files
        .par_iter()
        .map(|p| {
            image::open(p)
                .map_err(|e| format!("Error abriendo {}: {e}", p.display()))
                .map(|img| img.to_rgba8())
        })
        .collect()
}

/// Extrae frames de una tira o grilla por componentes conectados 8-conectados.
pub fn extract_frames_from_strip(
    image: &RgbaImage,
    min_area: usize,
    merge_horizontal_gap: u32,
) -> Vec<RgbaImage> {
    let (w, h) = image.dimensions();
    let wu = w as usize;
    let hu = h as usize;
    let total = wu * hu;
    let raw = image.as_raw();

    let mut visited = vec![0u8; total];
    let mut boxes: Vec<(u32, u32, u32, u32)> = Vec::new();
    let mut stack: Vec<(usize, usize)> = Vec::with_capacity(4096);

    for sy in 0..hu {
        let srow = sy * wu;
        for sx in 0..wu {
            let start = srow + sx;
            if visited[start] != 0 || raw[start * 4 + 3] == 0 {
                continue;
            }
            visited[start] = 1;
            stack.push((sx, sy));

            let mut area = 0usize;
            let mut min_x = w;
            let mut min_y = h;
            let mut max_x = 0u32;
            let mut max_y = 0u32;

            while let Some((x, y)) = stack.pop() {
                area += 1;
                let xu = x as u32;
                let yu = y as u32;
                min_x = min_x.min(xu);
                min_y = min_y.min(yu);
                max_x = max_x.max(xu);
                max_y = max_y.max(yu);

                let x0 = x.saturating_sub(1);
                let x1 = (x + 1).min(wu - 1);
                let y0 = y.saturating_sub(1);
                let y1 = (y + 1).min(hu - 1);
                for ny in y0..=y1 {
                    let row_off = ny * wu;
                    for nx in x0..=x1 {
                        let nidx = row_off + nx;
                        if visited[nidx] == 0 && raw[nidx * 4 + 3] > 0 {
                            visited[nidx] = 1;
                            stack.push((nx, ny));
                        }
                    }
                }
            }

            if area >= min_area {
                boxes.push((min_x, min_y, max_x + 1, max_y + 1));
            }
        }
    }

    let merged = merge_boxes_by_rows(boxes, merge_horizontal_gap);
    merged
        .into_iter()
        .map(|(x0, y0, x1, y1)| {
            let cw = x1 - x0;
            let ch = y1 - y0;
            let mut crop = RgbaImage::new(cw, ch);
            let dst_raw = crop.as_mut();
            let row_bytes = (cw * 4) as usize;
            for y in 0..ch {
                let src_start = (((y0 + y) * w + x0) * 4) as usize;
                let dst_start = ((y * cw) * 4) as usize;
                dst_raw[dst_start..dst_start + row_bytes]
                    .copy_from_slice(&raw[src_start..src_start + row_bytes]);
            }
            crop
        })
        .collect()
}

fn merge_boxes_by_rows(
    mut boxes: Vec<(u32, u32, u32, u32)>,
    merge_gap: u32,
) -> Vec<(u32, u32, u32, u32)> {
    if boxes.is_empty() {
        return Vec::new();
    }
    boxes.sort_by_key(|b| b.1);
    let mut rows: Vec<Vec<(u32, u32, u32, u32)>> = Vec::new();
    let mut row_bounds: Vec<(u32, u32)> = Vec::new();

    for b in boxes {
        let mut placed = false;
        for (idx, rb) in row_bounds.iter_mut().enumerate() {
            if b.1 <= rb.1 && b.3 >= rb.0 {
                rows[idx].push(b);
                rb.0 = rb.0.min(b.1);
                rb.1 = rb.1.max(b.3);
                placed = true;
                break;
            }
        }
        if !placed {
            rows.push(vec![b]);
            row_bounds.push((b.1, b.3));
        }
    }

    let mut out = Vec::new();
    for mut row in rows {
        row.sort_by_key(|b| b.0);
        let mut merged_row: Vec<(u32, u32, u32, u32)> = Vec::new();
        for b in row {
            if let Some(last) = merged_row.last_mut() {
                if b.0 <= last.2.saturating_add(merge_gap) {
                    last.0 = last.0.min(b.0);
                    last.1 = last.1.min(b.1);
                    last.2 = last.2.max(b.2);
                    last.3 = last.3.max(b.3);
                    continue;
                }
            }
            merged_row.push(b);
        }
        out.extend(merged_row);
    }
    out
}

/// Etiqueta de clip de animación dentro de un Sprite Sheet para auto-generación de `.anim` en Unity.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AnimationClipTag {
    pub name: String,
    pub from: usize,
    pub to: usize,
    pub fps: u32,
    pub loop_time: bool,
}

/// Metadatos sidecar (`*.anim.json`) consumidos por `PixelArtImporter.cs` (compatible con `JsonUtility`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SheetAnimMetadata {
    pub version: u32,
    pub sheet_filename: String,
    pub frame_count: usize,
    pub cols: u32,
    pub rows: u32,
    pub frame_width: u32,
    pub frame_height: u32,
    pub pixels_per_unit: u32,
    pub pivot_x: f32,
    pub pivot_y: f32,
    pub fps: u32,
    pub loop_time: bool,
    pub clips: Vec<AnimationClipTag>,
}

/// Calcula las dimensiones óptimas de grilla `(cols, rows)` según `SheetLayout` y tamaño de celda.
pub fn compute_sheet_grid(
    frame_count: usize,
    cell_size: (u32, u32),
    layout: SheetLayout,
    fixed_cols: u32,
) -> (u32, u32) {
    let n = (frame_count.max(1)) as u32;
    match layout {
        SheetLayout::Horizontal => (n, 1),
        SheetLayout::FixedCols => {
            let cols = fixed_cols.clamp(1, n);
            let rows = n.div_ceil(cols);
            (cols, rows)
        }
        SheetLayout::Compact2d => {
            if n <= 3 {
                return (n, 1);
            }
            let cw = cell_size.0.max(1) as u64;
            let ch = cell_size.1.max(1) as u64;
            const GPU_SAFE_MAX_DIM: u64 = 2048;

            let mut best = (n, 1u32);
            let mut best_score = f64::MAX;

            for cols in 1..=n {
                let rows = n.div_ceil(cols);
                let sw = cols as u64 * cw;
                let sh = rows as u64 * ch;
                let waste_ratio = ((cols * rows) - n) as f64 / n as f64;
                let aspect = sw.max(sh) as f64 / sw.min(sh).max(1) as f64;
                let overflow_penalty = if sw > GPU_SAFE_MAX_DIM || sh > GPU_SAFE_MAX_DIM {
                    100.0
                } else {
                    0.0
                };
                let orientation_bias = if rows > cols { 0.25 } else { 0.0 };
                let score = aspect + 10.0 * waste_ratio + orientation_bias + overflow_penalty;
                if score < best_score {
                    best_score = score;
                    best = (cols, rows);
                }
            }
            best
        }
    }
}

/// Empaqueta frames en una grilla 2D exacta `cols × rows` (orden izquierda→derecha, arriba→abajo).
pub fn pack_spritesheet_grid(
    frames: &[RgbaImage],
    cell_size: (u32, u32),
    cols: u32,
    rows: u32,
    alignment: Alignment,
    padding: u32,
) -> Result<RgbaImage, String> {
    if frames.is_empty() {
        return Err("Se requiere al menos un frame para empaquetar.".to_string());
    }
    let cw = cell_size.0.max(1);
    let ch = cell_size.1.max(1);
    let c = cols.max(1);
    let r = rows.max((frames.len() as u32).div_ceil(c));
    let sheet_w = cw * c;
    let sheet_h = ch * r;
    let mut sheet = RgbaImage::new(sheet_w, sheet_h);
    let sheet_raw = sheet.as_mut();
    let cell_row_bytes = (cw * 4) as usize;
    let sheet_row_bytes = (sheet_w * 4) as usize;

    for (idx, f) in frames.iter().enumerate() {
        let col = (idx as u32) % c;
        let row = (idx as u32) / c;
        if row >= r {
            break;
        }
        let aligned: Cow<'_, RgbaImage> = if f.dimensions() == (cw, ch) {
            Cow::Borrowed(f)
        } else {
            Cow::Owned(frame_sprite(f, (cw, ch), alignment, padding))
        };
        let src_raw = aligned.as_raw();
        let x_byte_off = col as usize * cell_row_bytes;
        let y_row_base = row as usize * ch as usize;
        for y in 0..(ch as usize) {
            let src_start = y * cell_row_bytes;
            let dst_start = (y_row_base + y) * sheet_row_bytes + x_byte_off;
            sheet_raw[dst_start..dst_start + cell_row_bytes]
                .copy_from_slice(&src_raw[src_start..src_start + cell_row_bytes]);
        }
    }
    Ok(sheet)
}

pub fn pack_spritesheet(
    frames: &[RgbaImage],
    cell_size: (u32, u32),
    alignment: Alignment,
    padding: u32,
) -> Result<RgbaImage, String> {
    pack_spritesheet_grid(frames, cell_size, frames.len().max(1) as u32, 1, alignment, padding)
}

pub fn process_frame_list(
    frames: &[RgbaImage],
    cfg: &PixelarConfig,
    remove_bg: bool,
) -> Result<(Vec<RgbaImage>, RgbaImage), String> {
    if frames.is_empty() {
        return Err("La lista de frames está vacía.".to_string());
    }

    let max_pad = cfg.target_width.min(cfg.target_height).saturating_sub(1) / 2;
    let pad = cfg.padding.min(max_pad);
    let inner_w = cfg.target_width.saturating_sub(2 * pad).max(1);
    let inner_h = cfg.target_height.saturating_sub(2 * pad).max(1);

    let outline_margin =
        if cfg.outline_mode != OutlineMode::None && inner_w >= 4 && inner_h >= 4 {
            2
        } else {
            0
        };
    let eff_w = inner_w.saturating_sub(outline_margin).max(1);
    let eff_h = inner_h.saturating_sub(outline_margin).max(1);

    let cropped: Vec<RgbaImage> = frames
        .par_iter()
        .map(|raw| {
            if remove_bg && cfg.remove_background {
                let img = remove_solid_background(
                    raw,
                    cfg.bg_tolerance,
                    cfg.erode_edges,
                    cfg.despill,
                    None,
                    cfg.remove_interior_holes,
                );
                auto_crop(&img)
            } else {
                auto_crop(raw)
            }
        })
        .collect();

    let ref_w = cropped.iter().map(|f| f.width()).max().unwrap_or(1).max(1);
    let ref_h = cropped.iter().map(|f| f.height()).max().unwrap_or(1).max(1);
    let shared_scale = (eff_w as f64 / ref_w as f64).min(eff_h as f64 / ref_h as f64);

    let pix_frames: Vec<RgbaImage> = cropped
        .par_iter()
        .map(|f| -> Result<RgbaImage, String> {
            let fw = ((f.width() as f64 * shared_scale).round() as u32).clamp(1, eff_w);
            let fh = ((f.height() as f64 * shared_scale).round() as u32).clamp(1, eff_h);
            let mut p = pixelize_sprite(
                f,
                (fw, fh),
                cfg.alpha_threshold,
                None,
                None,
                cfg.sampling_mode,
                OutlineMode::None,
            )?;
            binarize_alpha(&mut p, cfg.alpha_threshold);
            if cfg.cleanup_orphans {
                remove_orphan_pixels(&mut p);
            }
            if cfg.adjust_colors {
                adjust_contrast_saturation(&mut p, cfg.contrast, cfg.saturation);
            }
            Ok(p)
        })
        .collect::<Result<Vec<_>, String>>()?;

    let shared_palette: Option<Vec<[u8; 3]>> = if let Some(pal_p) = cfg.palette_path.as_deref() {
        Some(load_hex_palette(pal_p)?)
    } else if let Some(max_c) = cfg.max_colors {
        let all_opaque: Vec<[u8; 3]> = pix_frames
            .iter()
            .flat_map(|f| f.as_raw().as_chunks::<4>().0.iter())
            .filter(|p| p[3] > 0)
            .map(|p| [p[0], p[1], p[2]])
            .collect();
        Some(build_median_cut_palette(&all_opaque, max_c))
    } else {
        None
    };

    let aligned: Vec<RgbaImage> = pix_frames
        .into_par_iter()
        .map(|mut p| {
            if let Some(ref pal) = shared_palette {
                quantize_to_palette(&mut p, pal);
            }
            if cfg.outline_mode != OutlineMode::None {
                p = add_pixel_outline(&p, cfg.outline_mode);
            }
            frame_sprite(
                &p,
                (cfg.target_width, cfg.target_height),
                cfg.alignment,
                pad,
            )
        })
        .collect();

    let (cols, rows) = compute_sheet_grid(
        aligned.len(),
        (cfg.target_width, cfg.target_height),
        cfg.sheet_layout,
        cfg.sheet_columns,
    );
    let sheet = pack_spritesheet_grid(
        &aligned,
        (cfg.target_width, cfg.target_height),
        cols,
        rows,
        cfg.alignment,
        pad,
    )?;
    Ok((aligned, sheet))
}

pub fn process_folder_to_spritesheet(
    folder: &Path,
    cfg: &PixelarConfig,
) -> Result<(Vec<RgbaImage>, RgbaImage), String> {
    let raw = load_frames_from_folder(folder)?;
    process_frame_list(&raw, cfg, true)
}

pub fn build_spritesheet_grid_filename(
    source_name: &str,
    cols: u32,
    rows: u32,
    prefix: &str,
) -> String {
    let stem = Path::new(source_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("anim")
        .to_lowercase();

    let mut clean = String::new();
    let mut last_u = true;
    for ch in stem.chars() {
        if ch.is_ascii_alphanumeric() {
            clean.push(ch);
            last_u = false;
        } else if !last_u {
            clean.push('_');
            last_u = true;
        }
    }
    let clean = clean.trim_matches('_');
    let base = if clean.is_empty() { "anim" } else { clean };
    let pref = prefix.trim().to_lowercase();
    let full = if !pref.is_empty() && !base.starts_with(&format!("{pref}_")) {
        format!("{pref}_{base}")
    } else {
        base.to_string()
    };
    format!("{full}_sheet_{}x{}.png", cols.max(1), rows.max(1))
}

pub fn build_spritesheet_filename(source_name: &str, frame_count: usize, prefix: &str) -> String {
    build_spritesheet_grid_filename(source_name, frame_count.max(1) as u32, 1, prefix)
}

/// Genera el nombre del sidecar JSON (`<sheet_stem>.anim.json`) junto al PNG del Sprite Sheet.
pub fn build_anim_meta_filename(sheet_filename: &str) -> String {
    let stem = Path::new(sheet_filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("spr_anim_sheet_1x1");
    format!("{stem}.anim.json")
}

/// Construye `SheetAnimMetadata` normalizando pivote, rangos de clips y FPS.
#[allow(clippy::too_many_arguments)]
pub fn build_sheet_anim_metadata(
    sheet_filename: &str,
    frame_count: usize,
    cols: u32,
    rows: u32,
    frame_width: u32,
    frame_height: u32,
    pixels_per_unit: u32,
    alignment: Alignment,
    fps: u32,
    loop_time: bool,
    clips: Vec<AnimationClipTag>,
) -> SheetAnimMetadata {
    let (pivot_x, pivot_y) = match alignment {
        Alignment::BottomCenter => (0.5, 0.0),
        Alignment::Center => (0.5, 0.5),
    };
    let max_idx = frame_count.saturating_sub(1);
    let safe_fps = fps.clamp(1, 60);
    let sanitized_clips = clips
        .into_iter()
        .filter(|c| !c.name.trim().is_empty() && frame_count > 0)
        .map(|c| {
            let from = c.from.min(max_idx);
            let to = c.to.clamp(from, max_idx);
            AnimationClipTag {
                name: c.name.trim().to_string(),
                from,
                to,
                fps: if c.fps == 0 { safe_fps } else { c.fps.clamp(1, 60) },
                loop_time: c.loop_time,
            }
        })
        .collect();

    SheetAnimMetadata {
        version: 1,
        sheet_filename: sheet_filename.to_string(),
        frame_count,
        cols: cols.max(1),
        rows: rows.max(1),
        frame_width: frame_width.max(1),
        frame_height: frame_height.max(1),
        pixels_per_unit: pixels_per_unit.max(1),
        pivot_x,
        pivot_y,
        fps: safe_fps,
        loop_time,
        clips: sanitized_clips,
    }
}

/// Escribe el archivo sidecar `*.anim.json` en disco.
pub fn export_anim_metadata(meta: &SheetAnimMetadata, output_path: &Path) -> Result<PathBuf, String> {
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("Error creando carpeta: {e}"))?;
        }
    }
    let json = serde_json::to_string_pretty(meta)
        .map_err(|e| format!("Error serializando sidecar .anim.json: {e}"))?;
    fs::write(output_path, json).map_err(|e| format!("Error guardando sidecar .anim.json: {e}"))?;
    Ok(output_path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn natural_cmp_orders_numeric_suffixes_correctly() {
        let mut names = vec!["walk_10.png", "walk_2.png", "walk_1.png"];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(names, vec!["walk_1.png", "walk_2.png", "walk_10.png"]);
    }

    #[test]
    fn extract_and_pack_two_frames_from_strip() {
        let mut strip = RgbaImage::from_pixel(64, 32, Rgba([0, 0, 0, 0]));
        // Frame 1 (left)
        for y in 6..26 {
            for x in 6..22 {
                strip.put_pixel(x, y, Rgba([220, 60, 60, 255]));
            }
        }
        // Frame 2 (right)
        for y in 6..26 {
            for x in 40..56 {
                strip.put_pixel(x, y, Rgba([60, 120, 220, 255]));
            }
        }

        let extracted = extract_frames_from_strip(&strip, 16, 2);
        assert_eq!(extracted.len(), 2);

        let cfg = PixelarConfig {
            target_width: 16,
            target_height: 16,
            remove_background: false,
            max_colors: Some(8),
            ..PixelarConfig::default()
        };
        let (frames, sheet) = process_frame_list(&extracted, &cfg, false).expect("sheet ok");
        assert_eq!(frames.len(), 2);
        assert_eq!(sheet.dimensions(), (32, 16));
        assert_eq!(
            build_spritesheet_filename("hero_walk.png", frames.len(), "spr"),
            "spr_hero_walk_sheet_2x1.png"
        );
    }

    #[test]
    fn compact_2d_grid_layout_packs_efficiently() {
        assert_eq!(compute_sheet_grid(4, (64, 64), SheetLayout::Compact2d, 4), (2, 2));
        assert_eq!(compute_sheet_grid(8, (64, 64), SheetLayout::Compact2d, 4), (4, 2));
        assert_eq!(compute_sheet_grid(12, (64, 64), SheetLayout::Compact2d, 4), (4, 3));
        assert_eq!(compute_sheet_grid(16, (64, 64), SheetLayout::Compact2d, 4), (4, 4));
        assert_eq!(compute_sheet_grid(7, (64, 64), SheetLayout::FixedCols, 3), (3, 3));

        let frames: Vec<RgbaImage> = (0..5)
            .map(|i| RgbaImage::from_pixel(8, 8, Rgba([40 * i as u8, 120, 200, 255])))
            .collect();
        let sheet = pack_spritesheet_grid(&frames, (8, 8), 3, 2, Alignment::BottomCenter, 0)
            .expect("2d sheet ok");
        assert_eq!(sheet.dimensions(), (24, 16));
        // Frame 3 está en col=0, row=1 -> (0, 8)
        assert_eq!(sheet.get_pixel(0, 8).0, [120, 120, 200, 255]);
        // Celda 5 (col=2, row=1 -> 16, 8) permanece transparente
        assert_eq!(sheet.get_pixel(16, 8).0[3], 0);
        assert_eq!(
            build_spritesheet_grid_filename("hero.png", 3, 2, "spr"),
            "spr_hero_sheet_3x2.png"
        );
        assert_eq!(
            build_anim_meta_filename("spr_hero_sheet_3x2.png"),
            "spr_hero_sheet_3x2.anim.json"
        );
    }
}
