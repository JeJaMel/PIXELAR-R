//! Pixelado real, detección de grilla IA, alfa binario, cuantización Median-Cut, paletas .hex y contorno 1px.

use crate::config::{BackgroundFitMode, DitherMode, OutlineMode, PixelarConfig, SamplingMode};
use image::{Rgba, RgbaImage};
use rayon::prelude::*;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// Recorta los bordes completamente transparentes alrededor del sprite.
pub fn auto_crop(image: &RgbaImage) -> RgbaImage {
    let (w, h) = image.dimensions();
    let raw = image.as_raw();
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;

    for y in 0..h {
        for x in 0..w {
            let off = ((y * w + x) * 4) as usize;
            if raw[off + 3] > 0 {
                found = true;
                if x < min_x {
                    min_x = x;
                }
                if y < min_y {
                    min_y = y;
                }
                if x > max_x {
                    max_x = x;
                }
                if y > max_y {
                    max_y = y;
                }
            }
        }
    }

    if !found {
        return image.clone();
    }

    let cw = max_x - min_x + 1;
    let ch = max_y - min_y + 1;
    let mut out = RgbaImage::new(cw, ch);
    for y in 0..ch {
        let src_start = (((min_y + y) * w + min_x) * 4) as usize;
        let dst_start = ((y * cw) * 4) as usize;
        let len = (cw * 4) as usize;
        out.as_mut()[dst_start..dst_start + len].copy_from_slice(&raw[src_start..src_start + len]);
    }
    out
}

/// Calcula el tamaño ajustado manteniendo relación de aspecto dentro de `max_size`.
pub fn compute_fitted_size(src: (u32, u32), max_size: (u32, u32)) -> (u32, u32) {
    let (sw, sh) = src;
    let mw = max_size.0.max(1);
    let mh = max_size.1.max(1);
    if sw == 0 || sh == 0 {
        return (1, 1);
    }
    let scale = (mw as f64 / sw as f64).min(mh as f64 / sh as f64);
    let nw = ((sw as f64 * scale).round() as u32).clamp(1, mw);
    let nh = ((sh as f64 * scale).round() as u32).clamp(1, mh);
    (nw, nh)
}

/// Detecta el tamaño del píxel virtual (periodo P >= 3) por autocorrelación de gradientes.
pub fn detect_pixel_grid_size(image: &RgbaImage) -> Option<u32> {
    let cropped = auto_crop(image);
    detect_pixel_grid_size_cropped(&cropped)
}

/// Hot path interno: asume que la imagen ya está recortada (evita un `auto_crop` duplicado).
fn detect_pixel_grid_size_cropped(cropped: &RgbaImage) -> Option<u32> {
    let (w, h) = cropped.dimensions();
    let max_period = (w.min(h) / 10).min(64) as usize;
    if max_period < 3 {
        return None;
    }

    let wu = w as usize;
    let hu = h as usize;
    let raw = cropped.as_raw();
    let row_bytes = wu * 4;

    let mut gx = vec![0.0f64; wu.saturating_sub(1)];
    for y in 0..hu {
        let row = &raw[y * row_bytes..(y + 1) * row_bytes];
        for (x, gx_slot) in gx.iter_mut().enumerate().take(wu - 1) {
            let a = x * 4;
            let b = a + 4;
            *gx_slot += (row[b] as f64 - row[a] as f64).abs()
                + (row[b + 1] as f64 - row[a + 1] as f64).abs()
                + (row[b + 2] as f64 - row[a + 2] as f64).abs();
        }
    }

    let gy: Vec<f64> = (0..hu.saturating_sub(1))
        .into_par_iter()
        .map(|y| {
            let row_a = &raw[y * row_bytes..(y + 1) * row_bytes];
            let row_b = &raw[(y + 1) * row_bytes..(y + 2) * row_bytes];
            let mut sum = 0.0f64;
            for (pa, pb) in row_a
                .as_chunks::<4>()
                .0
                .iter()
                .zip(row_b.as_chunks::<4>().0.iter())
            {
                sum += (pb[0] as f64 - pa[0] as f64).abs()
                    + (pb[1] as f64 - pa[1] as f64).abs()
                    + (pb[2] as f64 - pa[2] as f64).abs();
            }
            sum
        })
        .collect();

    fn autocorr(profile: &[f64], max_lag: usize) -> Vec<f64> {
        let mut scores = vec![0.0f64; max_lag + 1];
        if profile.is_empty() {
            return scores;
        }
        let mean = profile.iter().sum::<f64>() / profile.len() as f64;
        let centered: Vec<f64> = profile.iter().map(|v| v - mean).collect();
        let denom: f64 = centered.iter().map(|v| v * v).sum();
        if denom < 1e-6 {
            return scores;
        }
        for lag in 3..=max_lag {
            if lag >= centered.len() {
                break;
            }
            let num: f64 = centered[..centered.len() - lag]
                .iter()
                .zip(&centered[lag..])
                .map(|(a, b)| a * b)
                .sum();
            scores[lag] = num / denom;
        }
        scores
    }

    let sx = autocorr(&gx, max_period);
    let sy = autocorr(&gy, max_period);
    let combined: Vec<f64> = (0..=max_period).map(|i| 0.5 * (sx[i] + sy[i])).collect();

    let mut best_p: Option<usize> = None;
    let mut best_score = 0.0f64;
    for p in 3..max_period {
        let val = combined[p];
        if val > 0.16 && val >= combined[p - 1] && val >= combined[p + 1]
            && (best_p.is_none() || val > best_score * 1.35) {
                best_p = Some(p);
                best_score = val;
                if val >= 0.30 {
                    break;
                }
            }
    }
    best_p.map(|p| p as u32)
}

fn downscale_block_center(image: &RgbaImage, new_size: (u32, u32)) -> RgbaImage {
    let (sw, sh) = image.dimensions();
    let (nw, nh) = (new_size.0.max(1), new_size.1.max(1));
    let mut out = RgbaImage::new(nw, nh);
    let raw = image.as_raw();
    let out_raw = out.as_mut();

    for oy in 0..nh {
        let sy = (((oy as f64 + 0.5) * sh as f64 / nh as f64) as u32).min(sh - 1);
        for ox in 0..nw {
            let sx = (((ox as f64 + 0.5) * sw as f64 / nw as f64) as u32).min(sw - 1);
            let s = ((sy * sw + sx) * 4) as usize;
            let d = ((oy * nw + ox) * 4) as usize;
            out_raw[d..d + 4].copy_from_slice(&raw[s..s + 4]);
        }
    }
    out
}

fn downscale_dominant(image: &RgbaImage, new_size: (u32, u32), alpha_threshold: u8) -> RgbaImage {
    let (sw, sh) = image.dimensions();
    let (nw, nh) = (new_size.0.max(1), new_size.1.max(1));
    if sw < nw || sh < nh {
        return downscale_block_center(image, new_size);
    }

    let mut out = RgbaImage::new(nw, nh);
    let raw = image.as_raw();
    let out_raw = out.as_mut();

    let mut counts = vec![0u32; 4096];
    let mut touched_bins: Vec<usize> = Vec::with_capacity(64);
    let mut win_r: Vec<u8> = Vec::new();
    let mut win_g: Vec<u8> = Vec::new();
    let mut win_b: Vec<u8> = Vec::new();

    for oy in 0..nh {
        let y0 = (oy as u64 * sh as u64 / nh as u64) as u32;
        let y1 = (((oy + 1) as u64 * sh as u64 / nh as u64) as u32).max(y0 + 1).min(sh);
        for ox in 0..nw {
            let x0 = (ox as u64 * sw as u64 / nw as u64) as u32;
            let x1 = (((ox + 1) as u64 * sw as u64 / nw as u64) as u32).max(x0 + 1).min(sw);

            let mut alpha_sum = 0u64;
            let mut block_pixels = 0u64;
            touched_bins.clear();

            for y in y0..y1 {
                for x in x0..x1 {
                    let s = ((y * sw + x) * 4) as usize;
                    let a = raw[s + 3];
                    alpha_sum += a as u64;
                    block_pixels += 1;
                    if a >= alpha_threshold {
                        let bin = (((raw[s] as usize) >> 4) << 8)
                            | (((raw[s + 1] as usize) >> 4) << 4)
                            | ((raw[s + 2] as usize) >> 4);
                        if counts[bin] == 0 {
                            touched_bins.push(bin);
                        }
                        counts[bin] += 1;
                    }
                }
            }

            if block_pixels == 0 || (alpha_sum as f64 / block_pixels as f64) < alpha_threshold as f64 {
                for &b in &touched_bins {
                    counts[b] = 0;
                }
                continue;
            }

            let mut best_bin = 0usize;
            let mut best_cnt = 0u32;
            for &b in &touched_bins {
                if counts[b] > best_cnt {
                    best_cnt = counts[b];
                    best_bin = b;
                }
                counts[b] = 0;
            }
            if best_cnt == 0 {
                continue;
            }

            win_r.clear();
            win_g.clear();
            win_b.clear();
            for y in y0..y1 {
                for x in x0..x1 {
                    let s = ((y * sw + x) * 4) as usize;
                    if raw[s + 3] >= alpha_threshold {
                        let bin = (((raw[s] as usize) >> 4) << 8)
                            | (((raw[s + 1] as usize) >> 4) << 4)
                            | ((raw[s + 2] as usize) >> 4);
                        if bin == best_bin {
                            win_r.push(raw[s]);
                            win_g.push(raw[s + 1]);
                            win_b.push(raw[s + 2]);
                        }
                    }
                }
            }

            if !win_r.is_empty() {
                win_r.sort_unstable();
                win_g.sort_unstable();
                win_b.sort_unstable();
                let mid = win_r.len() / 2;
                let d = ((oy * nw + ox) * 4) as usize;
                out_raw[d] = win_r[mid];
                out_raw[d + 1] = win_g[mid];
                out_raw[d + 2] = win_b[mid];
                out_raw[d + 3] = 255;
            }
        }
    }
    out
}

/// Fuerza el canal alfa a valores estrictamente binarios (0 o 255).
pub fn binarize_alpha(image: &mut RgbaImage, threshold: u8) {
    let raw = image.as_mut();
    for px in raw.as_chunks_mut::<4>().0 {
        if px[3] >= threshold {
            px[3] = 255;
        } else {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
            px[3] = 0;
        }
    }
}

/// Elimina píxeles opacos huérfanos (1×1 aislados sin vecinos opacos en 8 direcciones).
pub fn remove_orphan_pixels(image: &mut RgbaImage) -> usize {
    let (w, h) = image.dimensions();
    if w < 2 || h < 2 {
        return 0;
    }
    let snap = image.as_raw().clone();
    let out = image.as_mut();
    let wu = w as usize;
    let hu = h as usize;
    let mut removed = 0usize;

    for y in 0..hu {
        for x in 0..wu {
            let idx = (y * wu + x) * 4;
            if snap[idx + 3] == 0 {
                continue;
            }
            let mut has_neighbor = false;
            let y0 = y.saturating_sub(1);
            let y1 = (y + 1).min(hu - 1);
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(wu - 1);
            'nb: for ny in y0..=y1 {
                for nx in x0..=x1 {
                    if nx == x && ny == y {
                        continue;
                    }
                    if snap[(ny * wu + nx) * 4 + 3] > 0 {
                        has_neighbor = true;
                        break 'nb;
                    }
                }
            }
            if !has_neighbor {
                out[idx] = 0;
                out[idx + 1] = 0;
                out[idx + 2] = 0;
                out[idx + 3] = 0;
                removed += 1;
            }
        }
    }
    removed
}

/// Ajuste opcional de contraste y saturación (rango -50..=50) antes de cuantizar.
pub fn adjust_contrast_saturation(image: &mut RgbaImage, contrast: i32, saturation: i32) {
    let c_val = contrast.clamp(-50, 50);
    let s_val = saturation.clamp(-50, 50);
    if c_val == 0 && s_val == 0 {
        return;
    }
    let c_factor = 1.0 + (c_val as f32 / 50.0) * 0.6;
    let s_factor = 1.0 + (s_val as f32 / 50.0) * 0.8;

    image.as_mut().par_chunks_exact_mut(4).for_each(|px| {
        if px[3] == 0 {
            return;
        }
        let mut r = px[0] as f32;
        let mut g = px[1] as f32;
        let mut b = px[2] as f32;

        if c_val != 0 {
            r = ((r - 128.0) * c_factor + 128.0).clamp(0.0, 255.0);
            g = ((g - 128.0) * c_factor + 128.0).clamp(0.0, 255.0);
            b = ((b - 128.0) * c_factor + 128.0).clamp(0.0, 255.0);
        }
        if s_val != 0 {
            let luma = 0.299 * r + 0.587 * g + 0.114 * b;
            r = (luma + (r - luma) * s_factor).clamp(0.0, 255.0);
            g = (luma + (g - luma) * s_factor).clamp(0.0, 255.0);
            b = (luma + (b - luma) * s_factor).clamp(0.0, 255.0);
        }

        px[0] = r.round() as u8;
        px[1] = g.round() as u8;
        px[2] = b.round() as u8;
    });
}

/// Carga una paleta `.hex` (un color RRGGBB por línea).
pub fn load_hex_palette(path: &Path) -> Result<Vec<[u8; 3]>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("Error leyendo paleta: {e}"))?;
    let mut colors = Vec::new();
    for raw_line in text.lines() {
        let mut line = raw_line.trim();
        if line.is_empty() || line.starts_with("//") || line.starts_with(';') {
            continue;
        }
        if let Some(stripped) = line.strip_prefix('#') {
            line = stripped.trim();
        }
        if line.len() != 6 {
            continue;
        }
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&line[0..2], 16),
            u8::from_str_radix(&line[2..4], 16),
            u8::from_str_radix(&line[4..6], 16),
        ) {
            colors.push([r, g, b]);
        }
    }
    if colors.is_empty() {
        return Err(format!("No se encontraron colores hex válidos en {}", path.display()));
    }
    Ok(colors)
}

/// Mapea cada píxel opaco al color más cercano de la paleta usando distancia perceptual ponderada.
pub fn quantize_to_palette(image: &mut RgbaImage, palette: &[[u8; 3]]) {
    if palette.is_empty() {
        return;
    }
    for px in image.as_mut().as_chunks_mut::<4>().0 {
        if px[3] == 0 {
            continue;
        }
        let r = px[0] as i32;
        let g = px[1] as i32;
        let b = px[2] as i32;
        let mut best_dist = i64::MAX;
        let mut best_col = palette[0];
        for &c in palette {
            let dr = (r - c[0] as i32) as i64;
            let dg = (g - c[1] as i32) as i64;
            let db = (b - c[2] as i32) as i64;
            let d = 2 * dr * dr + 4 * dg * dg + 3 * db * db;
            if d < best_dist {
                best_dist = d;
                best_col = c;
            }
        }
        px[0] = best_col[0];
        px[1] = best_col[1];
        px[2] = best_col[2];
    }
}

/// Construye una paleta de hasta `max_colors` usando Median-Cut determinista sin dithering.
pub fn build_median_cut_palette(pixels: &[[u8; 3]], max_colors: usize) -> Vec<[u8; 3]> {
    if pixels.is_empty() || max_colors == 0 {
        return Vec::new();
    }
    let unique: BTreeSet<[u8; 3]> = pixels.iter().copied().collect();
    if unique.len() <= max_colors {
        return unique.into_iter().collect();
    }

    let mut buckets: Vec<Vec<[u8; 3]>> = vec![pixels.to_vec()];
    while buckets.len() < max_colors {
        // Elegir el bucket con mayor rango de color (y al menos 2 elementos)
        let mut best_idx = None;
        let mut best_range = 0u8;
        let mut best_channel = 0usize;

        for (i, b) in buckets.iter().enumerate() {
            if b.len() < 2 {
                continue;
            }
            let (mut rmin, mut rmax) = (255u8, 0u8);
            let (mut gmin, mut gmax) = (255u8, 0u8);
            let (mut bmin, mut bmax) = (255u8, 0u8);
            for p in b {
                rmin = rmin.min(p[0]);
                rmax = rmax.max(p[0]);
                gmin = gmin.min(p[1]);
                gmax = gmax.max(p[1]);
                bmin = bmin.min(p[2]);
                bmax = bmax.max(p[2]);
            }
            let rr = rmax - rmin;
            let gr = gmax - gmin;
            let br = bmax - bmin;
            let (ch, range) = if gr >= rr && gr >= br {
                (1, gr)
            } else if rr >= br {
                (0, rr)
            } else {
                (2, br)
            };
            if range > best_range {
                best_range = range;
                best_idx = Some(i);
                best_channel = ch;
            }
        }

        let Some(idx) = best_idx else { break };
        if best_range == 0 {
            break;
        }
        let mut bucket = buckets.swap_remove(idx);
        bucket.sort_unstable_by_key(|p| (p[best_channel], p[0], p[1], p[2]));
        let mid = bucket.len() / 2;
        let right = bucket.split_off(mid);
        buckets.push(bucket);
        buckets.push(right);
    }

    buckets
        .into_iter()
        .filter(|b| !b.is_empty())
        .map(|b| {
            let n = b.len() as u64;
            let sr: u64 = b.iter().map(|p| p[0] as u64).sum();
            let sg: u64 = b.iter().map(|p| p[1] as u64).sum();
            let sb: u64 = b.iter().map(|p| p[2] as u64).sum();
            [
                ((sr + n / 2) / n) as u8,
                ((sg + n / 2) / n) as u8,
                ((sb + n / 2) / n) as u8,
            ]
        })
        .collect()
}

/// Reduce la imagen a un máximo de `max_colors` colores únicos opacos sin dithering.
pub fn quantize_colors(image: &mut RgbaImage, max_colors: usize) {
    if max_colors == 0 {
        return;
    }
    let opaque: Vec<[u8; 3]> = image
        .as_raw()
        .as_chunks::<4>().0.iter()
        .filter(|p| p[3] > 0)
        .map(|p| [p[0], p[1], p[2]])
        .collect();
    if opaque.is_empty() {
        return;
    }
    let palette = build_median_cut_palette(&opaque, max_colors);
    quantize_to_palette(image, &palette);
}

/// Añade un contorno pixel art 4-conectado de 1 px expandiendo 1 px por lado.
pub fn add_pixel_outline(image: &RgbaImage, mode: OutlineMode) -> RgbaImage {
    if mode == OutlineMode::None {
        return image.clone();
    }
    let (w, h) = image.dimensions();
    let nw = w + 2;
    let nh = h + 2;
    let mut padded = RgbaImage::new(nw, nh);

    for y in 0..h {
        for x in 0..w {
            padded.put_pixel(x + 1, y + 1, *image.get_pixel(x, y));
        }
    }

    let snap = padded.as_raw().to_vec();
    let nwu = nw as usize;
    let nhu = nh as usize;
    let out_raw = padded.as_mut();

    for y in 0..nhu {
        for x in 0..nwu {
            let idx = y * nwu + x;
            if snap[idx * 4 + 3] > 0 {
                continue;
            }
            let mut sum = [0u32; 3];
            let mut cnt = 0u32;
            let neighbors = [
                (x > 0).then(|| idx - 1),
                (x + 1 < nwu).then(|| idx + 1),
                (y > 0).then(|| idx - nwu),
                (y + 1 < nhu).then(|| idx + nwu),
            ];
            for n_opt in neighbors.into_iter().flatten() {
                if snap[n_opt * 4 + 3] > 0 {
                    sum[0] += snap[n_opt * 4] as u32;
                    sum[1] += snap[n_opt * 4 + 1] as u32;
                    sum[2] += snap[n_opt * 4 + 2] as u32;
                    cnt += 1;
                }
            }
            if cnt == 0 {
                continue;
            }

            let off = idx * 4;
            match mode {
                OutlineMode::Black => {
                    out_raw[off] = 16;
                    out_raw[off + 1] = 14;
                    out_raw[off + 2] = 24;
                    out_raw[off + 3] = 255;
                }
                OutlineMode::DarkAuto => {
                    out_raw[off] = ((sum[0] as f32 / cnt as f32) * 0.25).round().clamp(10.0, 255.0) as u8;
                    out_raw[off + 1] = ((sum[1] as f32 / cnt as f32) * 0.25).round().clamp(10.0, 255.0) as u8;
                    out_raw[off + 2] = ((sum[2] as f32 / cnt as f32) * 0.25).round().clamp(10.0, 255.0) as u8;
                    out_raw[off + 3] = 255;
                }
                OutlineMode::None => {}
            }
        }
    }
    padded
}

/// Convierte una imagen a pixel art limpio ajustado dentro de `target_size`.
pub fn pixelize_sprite(
    image: &RgbaImage,
    target_size: (u32, u32),
    alpha_threshold: u8,
    max_colors: Option<usize>,
    palette_path: Option<&Path>,
    sampling_mode: SamplingMode,
    outline_mode: OutlineMode,
) -> Result<RgbaImage, String> {
    let has_opaque = image.as_raw().as_chunks::<4>().0.iter().any(|p| p[3] > 0);
    if !has_opaque {
        return Ok(RgbaImage::from_pixel(
            target_size.0.max(1),
            target_size.1.max(1),
            Rgba([0, 0, 0, 0]),
        ));
    }

    let cropped = auto_crop(image);
    let effective_target =
        if outline_mode != OutlineMode::None && target_size.0 >= 4 && target_size.1 >= 4 {
            (target_size.0 - 2, target_size.1 - 2)
        } else {
            target_size
        };

    let fitted = compute_fitted_size(cropped.dimensions(), effective_target);
    let mut resized = match sampling_mode {
        SamplingMode::AutoGrid => {
            if let Some(period) = detect_pixel_grid_size_cropped(&cropped) {
                let nw = ((cropped.width() as f64 / period as f64).round() as u32).max(1);
                let nh = ((cropped.height() as f64 / period as f64).round() as u32).max(1);
                let snapped = downscale_dominant(&cropped, (nw, nh), alpha_threshold);
                if nw <= effective_target.0 && nh <= effective_target.1 {
                    snapped
                } else {
                    let final_fit = compute_fitted_size((nw, nh), effective_target);
                    downscale_dominant(&snapped, final_fit, alpha_threshold)
                }
            } else {
                downscale_dominant(&cropped, fitted, alpha_threshold)
            }
        }
        SamplingMode::Nearest => image::imageops::resize(
            &cropped,
            fitted.0,
            fitted.1,
            image::imageops::FilterType::Nearest,
        ),
        SamplingMode::BlockCenter => downscale_block_center(&cropped, fitted),
        SamplingMode::Dominant => downscale_dominant(&cropped, fitted, alpha_threshold),
    };

    binarize_alpha(&mut resized, alpha_threshold);

    if let Some(pal_p) = palette_path {
        let pal = load_hex_palette(pal_p)?;
        quantize_to_palette(&mut resized, &pal);
    } else if let Some(n) = max_colors {
        quantize_colors(&mut resized, n);
    }

    if outline_mode != OutlineMode::None {
        resized = add_pixel_outline(&resized, outline_mode);
    }

    Ok(resized)
}

/// Variante de `pixelize_sprite` con limpieza de píxeles huérfanos y ajuste opcional de color.
pub fn pixelize_sprite_configured(
    image: &RgbaImage,
    target_size: (u32, u32),
    cfg: &crate::config::PixelarConfig,
) -> Result<RgbaImage, String> {
    let has_opaque = image.as_raw().as_chunks::<4>().0.iter().any(|p| p[3] > 0);
    if !has_opaque {
        return Ok(RgbaImage::from_pixel(
            target_size.0.max(1),
            target_size.1.max(1),
            Rgba([0, 0, 0, 0]),
        ));
    }

    let cropped = auto_crop(image);
    let effective_target =
        if cfg.outline_mode != OutlineMode::None && target_size.0 >= 4 && target_size.1 >= 4 {
            (target_size.0 - 2, target_size.1 - 2)
        } else {
            target_size
        };

    let fitted = compute_fitted_size(cropped.dimensions(), effective_target);
    let mut resized = match cfg.sampling_mode {
        SamplingMode::AutoGrid => {
            if let Some(period) = detect_pixel_grid_size_cropped(&cropped) {
                let nw = ((cropped.width() as f64 / period as f64).round() as u32).max(1);
                let nh = ((cropped.height() as f64 / period as f64).round() as u32).max(1);
                let snapped = downscale_dominant(&cropped, (nw, nh), cfg.alpha_threshold);
                if nw <= effective_target.0 && nh <= effective_target.1 {
                    snapped
                } else {
                    let final_fit = compute_fitted_size((nw, nh), effective_target);
                    downscale_dominant(&snapped, final_fit, cfg.alpha_threshold)
                }
            } else {
                downscale_dominant(&cropped, fitted, cfg.alpha_threshold)
            }
        }
        SamplingMode::Nearest => image::imageops::resize(
            &cropped,
            fitted.0,
            fitted.1,
            image::imageops::FilterType::Nearest,
        ),
        SamplingMode::BlockCenter => downscale_block_center(&cropped, fitted),
        SamplingMode::Dominant => downscale_dominant(&cropped, fitted, cfg.alpha_threshold),
    };

    binarize_alpha(&mut resized, cfg.alpha_threshold);

    if cfg.cleanup_orphans {
        remove_orphan_pixels(&mut resized);
    }

    if cfg.adjust_colors {
        adjust_contrast_saturation(&mut resized, cfg.contrast, cfg.saturation);
    }

    if let Some(pal_p) = cfg.palette_path.as_deref() {
        let pal = load_hex_palette(pal_p)?;
        quantize_to_palette(&mut resized, &pal);
    } else if let Some(n) = cfg.max_colors {
        quantize_colors(&mut resized, n);
    }

    if cfg.outline_mode != OutlineMode::None {
        resized = add_pixel_outline(&resized, cfg.outline_mode);
    }

    Ok(resized)
}

/// Downscale rápido por promedio de área (Box filter) paralelizado con `rayon`, ideal para paisajes/fondos.
fn downscale_area(image: &RgbaImage, new_size: (u32, u32)) -> RgbaImage {
    let (sw, sh) = image.dimensions();
    let (nw, nh) = (new_size.0.max(1), new_size.1.max(1));
    if sw == 0 || sh == 0 {
        return RgbaImage::new(nw, nh);
    }
    if sw < nw || sh < nh {
        return downscale_block_center(image, (nw, nh));
    }
    let raw = image.as_raw();
    let mut out = RgbaImage::new(nw, nh);
    let sw_u = sw as usize;
    let nw_u = nw as usize;
    let row_bytes = nw_u * 4;

    out.as_mut()
        .par_chunks_exact_mut(row_bytes)
        .enumerate()
        .for_each(|(oy, row)| {
            let y0 = ((oy as u64 * sh as u64) / nh as u64) as usize;
            let y1 = ((((oy + 1) as u64 * sh as u64) / nh as u64) as usize)
                .max(y0 + 1)
                .min(sh as usize);
            for ox in 0..nw_u {
                let x0 = ((ox as u64 * sw as u64) / nw as u64) as usize;
                let x1 = ((((ox + 1) as u64 * sw as u64) / nw as u64) as usize)
                    .max(x0 + 1)
                    .min(sw_u);
                let mut sr = 0u64;
                let mut sg = 0u64;
                let mut sb = 0u64;
                let mut cnt = 0u64;
                for y in y0..y1 {
                    let row_off = y * sw_u * 4;
                    for x in x0..x1 {
                        let off = row_off + x * 4;
                        sr += raw[off] as u64;
                        sg += raw[off + 1] as u64;
                        sb += raw[off + 2] as u64;
                        cnt += 1;
                    }
                }
                let d = ox * 4;
                let denom = cnt.max(1);
                row[d] = ((sr + denom / 2) / denom) as u8;
                row[d + 1] = ((sg + denom / 2) / denom) as u8;
                row[d + 2] = ((sb + denom / 2) / denom) as u8;
                row[d + 3] = 255;
            }
        });
    out
}

#[inline(never)]
fn nearest_palette_color(r: f32, g: f32, b: f32, palette: &[[u8; 3]]) -> [u8; 3] {
    let mut best = palette[0];
    let mut best_dist = f32::MAX;
    for &c in palette {
        let dr = r - c[0] as f32;
        let dg = g - c[1] as f32;
        let db = b - c[2] as f32;
        let dist = dr * dr * 0.299 + dg * dg * 0.587 + db * db * 0.114;
        if dist < best_dist {
            best_dist = dist;
            best = c;
        }
    }
    best
}

/// Mapea cada píxel opaco al color más cercano de la paleta aplicando dithering Bayer ordenado opcional (paralelizado con rayon).
pub fn quantize_to_palette_dithered(
    image: &mut RgbaImage,
    palette: &[[u8; 3]],
    dither_mode: DitherMode,
    dither_strength: u8,
) {
    if palette.is_empty() {
        return;
    }
    if dither_mode == DitherMode::None || dither_strength == 0 {
        image.as_mut().par_chunks_exact_mut(4).for_each(|px| {
            if px[3] == 0 {
                return;
            }
            let best = nearest_palette_color(px[0] as f32, px[1] as f32, px[2] as f32, palette);
            px[0] = best[0];
            px[1] = best[1];
            px[2] = best[2];
        });
        return;
    }

    const BAYER_2X2: [[f32; 2]; 2] = [
        [-0.375, 0.125],
        [0.375, -0.125],
    ];
    const BAYER_4X4: [[f32; 4]; 4] = [
        [-0.46875, 0.03125, -0.34375, 0.15625],
        [0.28125, -0.21875, 0.40625, -0.09375],
        [-0.28125, 0.21875, -0.40625, 0.09375],
        [0.46875, -0.03125, 0.34375, -0.15625],
    ];

    let spread = (dither_strength.min(100) as f32 / 100.0) * 56.0;
    let wu = image.width() as usize;
    if wu == 0 {
        return;
    }
    let row_bytes = wu * 4;

    image
        .as_mut()
        .par_chunks_exact_mut(row_bytes)
        .enumerate()
        .for_each(|(y, row)| {
            for (x, px) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                if px[3] == 0 {
                    continue;
                }
                let bayer = match dither_mode {
                    DitherMode::Bayer2x2 => BAYER_2X2[y & 1][x & 1],
                    DitherMode::Bayer4x4 => BAYER_4X4[y & 3][x & 3],
                    DitherMode::None => 0.0,
                };
                let delta = bayer * spread;
                let r = (px[0] as f32 + delta).clamp(0.0, 255.0);
                let g = (px[1] as f32 + delta).clamp(0.0, 255.0);
                let b = (px[2] as f32 + delta).clamp(0.0, 255.0);
                let best = nearest_palette_color(r, g, b, palette);
                px[0] = best[0];
                px[1] = best[1];
                px[2] = best[2];
            }
        });
}

/// Cuantiza a `max_colors` mediante Median-Cut y aplica dithering Bayer opcional.
pub fn quantize_colors_dithered(
    image: &mut RgbaImage,
    max_colors: usize,
    dither_mode: DitherMode,
    dither_strength: u8,
) {
    if max_colors == 0 {
        return;
    }
    let opaque: Vec<[u8; 3]> = image
        .as_raw()
        .as_chunks::<4>().0.iter()
        .filter(|p| p[3] > 0)
        .map(|p| [p[0], p[1], p[2]])
        .collect();
    if opaque.is_empty() {
        return;
    }
    let palette = build_median_cut_palette(&opaque, max_colors);
    quantize_to_palette_dithered(image, &palette, dither_mode, dither_strength);
}

fn crop_center_for_aspect(image: &RgbaImage, target_w: u32, target_h: u32) -> RgbaImage {
    let (sw, sh) = image.dimensions();
    if sw == 0 || sh == 0 || target_w == 0 || target_h == 0 {
        return image.clone();
    }
    let src_aspect = sw as f64 / sh as f64;
    let dst_aspect = target_w as f64 / target_h as f64;

    let (cw, ch, x0, y0) = if src_aspect > dst_aspect {
        let cw = ((sh as f64 * dst_aspect).round() as u32).clamp(1, sw);
        let x0 = (sw - cw) / 2;
        (cw, sh, x0, 0)
    } else {
        let ch = ((sw as f64 / dst_aspect).round() as u32).clamp(1, sh);
        let y0 = (sh - ch) / 2;
        (sw, ch, 0, y0)
    };

    if cw == sw && ch == sh {
        return image.clone();
    }
    let raw = image.as_raw();
    let mut out = RgbaImage::new(cw, ch);
    let out_raw = out.as_mut();
    let row_bytes = (cw * 4) as usize;
    for y in 0..ch {
        let src_start = (((y0 + y) * sw + x0) * 4) as usize;
        let dst_start = ((y * cw) * 4) as usize;
        out_raw[dst_start..dst_start + row_bytes]
            .copy_from_slice(&raw[src_start..src_start + row_bytes]);
    }
    out
}

/// Etapa 1 de Paisaje/Fondo (cacheable): encuadre + escalado opaco a resolución destino.
pub fn resize_background_image(image: &RgbaImage, cfg: &PixelarConfig) -> RgbaImage {
    let tw = cfg.target_width.max(1);
    let th = cfg.target_height.max(1);

    let mut out = match cfg.bg_fit_mode {
        BackgroundFitMode::Cover => {
            let cropped = crop_center_for_aspect(image, tw, th);
            match cfg.sampling_mode {
                SamplingMode::Nearest | SamplingMode::BlockCenter => {
                    downscale_block_center(&cropped, (tw, th))
                }
                SamplingMode::AutoGrid => {
                    if let Some(period) = detect_pixel_grid_size(&cropped) {
                        let nw = ((cropped.width() as f64 / period as f64).round() as u32).max(1);
                        let nh = ((cropped.height() as f64 / period as f64).round() as u32).max(1);
                        let snapped = downscale_dominant(&cropped, (nw, nh), 1);
                        downscale_area(&snapped, (tw, th))
                    } else {
                        downscale_area(&cropped, (tw, th))
                    }
                }
                SamplingMode::Dominant => downscale_area(&cropped, (tw, th)),
            }
        }
        BackgroundFitMode::Stretch => {
            if cfg.sampling_mode == SamplingMode::Nearest {
                downscale_block_center(image, (tw, th))
            } else {
                downscale_area(image, (tw, th))
            }
        }
        BackgroundFitMode::Contain => {
            let fitted = compute_fitted_size(image.dimensions(), (tw, th));
            let scaled = if cfg.sampling_mode == SamplingMode::Nearest {
                downscale_block_center(image, fitted)
            } else {
                downscale_area(image, fitted)
            };
            let fill = *image.get_pixel(0, 0);
            let bg_px = Rgba([fill[0], fill[1], fill[2], 255]);
            let mut canvas = RgbaImage::from_pixel(tw, th, bg_px);
            let ox = (tw.saturating_sub(fitted.0)) / 2;
            let oy = (th.saturating_sub(fitted.1)) / 2;
            let sraw = scaled.as_raw();
            let craw = canvas.as_mut();
            let row_bytes = (fitted.0 * 4) as usize;
            for y in 0..fitted.1 {
                let src_start = ((y * fitted.0) * 4) as usize;
                let dst_start = (((oy + y) * tw + ox) * 4) as usize;
                craw[dst_start..dst_start + row_bytes]
                    .copy_from_slice(&sraw[src_start..src_start + row_bytes]);
            }
            canvas
        }
    };

    for px in out.as_mut().as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    out
}

/// Etapa 2 de Paisaje/Fondo (ultrarrápida sobre imagen ya escalada): color + cuantización + Bayer dithering.
pub fn finish_background_image(resized: &RgbaImage, cfg: &PixelarConfig) -> Result<RgbaImage, String> {
    let mut out = resized.clone();

    if cfg.adjust_colors {
        adjust_contrast_saturation(&mut out, cfg.contrast, cfg.saturation);
    }

    if let Some(pal_p) = cfg.palette_path.as_deref() {
        let pal = load_hex_palette(pal_p)?;
        quantize_to_palette_dithered(&mut out, &pal, cfg.dither_mode, cfg.dither_strength);
    } else if let Some(n) = cfg.max_colors {
        quantize_colors_dithered(&mut out, n, cfg.dither_mode, cfg.dither_strength);
    }

    Ok(out)
}

/// Pipeline dedicado para Paisajes y Fondos 2D (sin recorte de fondo, 100% opaco, Cover/Contain/Stretch y Bayer dithering).
pub fn pixelize_background(image: &RgbaImage, cfg: &PixelarConfig) -> Result<RgbaImage, String> {
    let resized = resize_background_image(image, cfg);
    finish_background_image(&resized, cfg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remove_orphan_pixels_clears_isolated_specks_only() {
        let mut img = RgbaImage::from_pixel(5, 5, Rgba([0, 0, 0, 0]));
        // Connected pair
        img.put_pixel(1, 1, Rgba([200, 50, 50, 255]));
        img.put_pixel(2, 1, Rgba([200, 50, 50, 255]));
        // Isolated orphan speck
        img.put_pixel(4, 4, Rgba([200, 50, 50, 255]));

        assert_eq!(remove_orphan_pixels(&mut img), 1);
        assert_eq!(img.get_pixel(4, 4)[3], 0);
        assert_eq!(img.get_pixel(1, 1)[3], 255);
        assert_eq!(img.get_pixel(2, 1)[3], 255);
    }

    #[test]
    fn adjust_contrast_saturation_is_noop_when_zero() {
        let mut img = RgbaImage::from_pixel(2, 2, Rgba([100, 150, 200, 255]));
        adjust_contrast_saturation(&mut img, 0, 0);
        assert_eq!(img.get_pixel(0, 0).0, [100, 150, 200, 255]);

        adjust_contrast_saturation(&mut img, 25, 25);
        assert_ne!(img.get_pixel(0, 0).0, [100, 150, 200, 255]);
    }

    #[test]
    fn background_cover_fills_exact_16_9_opaque() {
        let src = RgbaImage::from_pixel(512, 512, Rgba([60, 120, 200, 255]));
        let cfg = PixelarConfig {
            target_width: 320,
            target_height: 180,
            is_background_mode: true,
            bg_fit_mode: BackgroundFitMode::Cover,
            dither_mode: DitherMode::Bayer4x4,
            dither_strength: 35,
            max_colors: Some(16),
            ..PixelarConfig::default()
        };
        let out = pixelize_background(&src, &cfg).expect("bg ok");
        assert_eq!(out.dimensions(), (320, 180));
        assert!(out.as_raw().as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    }

    #[test]
    fn bayer_dithering_mixes_palette_tones_on_mid_gray() {
        let mut img = RgbaImage::from_pixel(4, 4, Rgba([128, 128, 128, 255]));
        let pal = [[0, 0, 0], [255, 255, 255]];
        quantize_to_palette_dithered(&mut img, &pal, DitherMode::Bayer4x4, 80);
        let blacks = img.as_raw().as_chunks::<4>().0.iter().filter(|p| p[0] == 0).count();
        let whites = img.as_raw().as_chunks::<4>().0.iter().filter(|p| p[0] == 255).count();
        assert!(blacks > 0 && whites > 0, "expected mixed dither pattern");
    }
}
