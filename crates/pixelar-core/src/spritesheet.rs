//! Detección de frames, normalización de escala compartida y empaquetado de sprite sheets.

use crate::background::remove_solid_background;
use crate::config::{Alignment, OutlineMode, PixelarConfig};
use crate::pipeline::frame_sprite;
use crate::pixelize::{
    add_pixel_outline, adjust_contrast_saturation, auto_crop, binarize_alpha,
    build_median_cut_palette, load_hex_palette, pixelize_sprite, quantize_to_palette,
    remove_orphan_pixels,
};
use image::RgbaImage;
use rayon::prelude::*;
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
            let mut an = String::new();
            while let Some(&c) = ai.peek() {
                if c.is_ascii_digit() {
                    an.push(c);
                    ai.next();
                } else {
                    break;
                }
            }
            let mut bn = String::new();
            while let Some(&c) = bi.peek() {
                if c.is_ascii_digit() {
                    bn.push(c);
                    bi.next();
                } else {
                    break;
                }
            }
            let av: u64 = an.parse().unwrap_or(0);
            let bv: u64 = bn.parse().unwrap_or(0);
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
    let mut stack: Vec<u32> = Vec::with_capacity(4096);

    for start in 0..total {
        if visited[start] != 0 || raw[start * 4 + 3] == 0 {
            continue;
        }
        visited[start] = 1;
        stack.push(start as u32);

        let mut area = 0usize;
        let mut min_x = w;
        let mut min_y = h;
        let mut max_x = 0u32;
        let mut max_y = 0u32;

        while let Some(idx_u32) = stack.pop() {
            let idx = idx_u32 as usize;
            area += 1;
            let x = idx % wu;
            let y = idx / wu;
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
                        stack.push(nidx as u32);
                    }
                }
            }
        }

        if area >= min_area {
            boxes.push((min_x, min_y, max_x + 1, max_y + 1));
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

pub fn pack_spritesheet(
    frames: &[RgbaImage],
    cell_size: (u32, u32),
    alignment: Alignment,
    padding: u32,
) -> Result<RgbaImage, String> {
    if frames.is_empty() {
        return Err("Se requiere al menos un frame para empaquetar.".to_string());
    }
    let cw = cell_size.0.max(1);
    let ch = cell_size.1.max(1);
    let sheet_w = cw * frames.len() as u32;
    let mut sheet = RgbaImage::new(sheet_w, ch);
    let sheet_raw = sheet.as_mut();
    let cell_row_bytes = (cw * 4) as usize;
    let sheet_row_bytes = (sheet_w * 4) as usize;

    for (idx, f) in frames.iter().enumerate() {
        let aligned: Cow<'_, RgbaImage> = if f.dimensions() == (cw, ch) {
            Cow::Borrowed(f)
        } else {
            Cow::Owned(frame_sprite(f, (cw, ch), alignment, padding))
        };
        let src_raw = aligned.as_raw();
        let x_byte_off = idx * cell_row_bytes;
        for y in 0..(ch as usize) {
            let src_start = y * cell_row_bytes;
            let dst_start = y * sheet_row_bytes + x_byte_off;
            sheet_raw[dst_start..dst_start + cell_row_bytes]
                .copy_from_slice(&src_raw[src_start..src_start + cell_row_bytes]);
        }
    }
    Ok(sheet)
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

    let sheet = pack_spritesheet(
        &aligned,
        (cfg.target_width, cfg.target_height),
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

pub fn build_spritesheet_filename(source_name: &str, frame_count: usize, prefix: &str) -> String {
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
    format!("{full}_sheet_{}x1.png", frame_count.max(1))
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
}
