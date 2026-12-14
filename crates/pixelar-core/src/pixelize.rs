//! Pixelado real, detección de grilla IA, alfa binario, cuantización Median-Cut, paletas .hex y contorno 1px.

use crate::color::{hue_shifted_outline_color, oklab_dist_sq, oklab_to_srgb, srgb_to_oklab};
use crate::config::{BackgroundFitMode, DitherMode, OutlineMode, PixelarConfig, SamplingMode};
use image::{Rgba, RgbaImage};
use rayon::prelude::*;
use std::fs;
use std::path::Path;

/// Recorta los bordes completamente transparentes alrededor del sprite.
/// Hot path (`02_sprite_2048_pixelize_only`): búsqueda paralela del bounding box por filas sin bounds checks.
pub fn auto_crop(image: &RgbaImage) -> RgbaImage {
    let (w, h) = image.dimensions();
    if w == 0 || h == 0 {
        return image.clone();
    }
    let raw = image.as_raw();
    let wu = w as usize;
    let row_bytes = wu * 4;

    let (min_x, min_y, max_x, max_y, found) = raw
        .par_chunks_exact(row_bytes)
        .enumerate()
        .fold(
            || (w, h, 0u32, 0u32, false),
            |mut acc, (y, row)| {
                let mut row_min = w;
                let mut row_max = 0u32;
                let mut row_found = false;
                for (x, px) in row.as_chunks::<4>().0.iter().enumerate() {
                    if px[3] > 0 {
                        let xu = x as u32;
                        if !row_found {
                            row_min = xu;
                            row_found = true;
                        }
                        row_max = xu;
                    }
                }
                if row_found {
                    let yu = y as u32;
                    acc.0 = acc.0.min(row_min);
                    acc.1 = acc.1.min(yu);
                    acc.2 = acc.2.max(row_max);
                    acc.3 = acc.3.max(yu);
                    acc.4 = true;
                }
                acc
            },
        )
        .reduce(
            || (w, h, 0u32, 0u32, false),
            |a, b| match (a.4, b.4) {
                (false, false) => a,
                (true, false) => a,
                (false, true) => b,
                (true, true) => (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3), true),
            },
        );

    if !found {
        return image.clone();
    }

    let cw = max_x - min_x + 1;
    let ch = max_y - min_y + 1;
    if cw == w && ch == h {
        return image.clone();
    }
    let mut out = RgbaImage::new(cw, ch);
    let len = (cw * 4) as usize;
    let min_x_bytes = (min_x * 4) as usize;
    let min_y_u = min_y as usize;
    out.as_mut()
        .par_chunks_exact_mut(len)
        .enumerate()
        .for_each(|(y, dst_row)| {
            let src_start = (min_y_u + y) * row_bytes + min_x_bytes;
            dst_row.copy_from_slice(&raw[src_start..src_start + len]);
        });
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

    // Hot path (`02_sprite_2048_pixelize_only`): acumular gradientes en enteros u32 con rayon
    // en lugar de castear 6 u8->f64 por píxel en un solo hilo.
    let gx_len = wu.saturating_sub(1);
    let gx_u64: Vec<u64> = raw
        .par_chunks_exact(row_bytes)
        .fold(
            || vec![0u64; gx_len],
            |mut acc, row| {
                let px_row = row.as_chunks::<4>().0;
                for (slot, pair) in acc.iter_mut().zip(px_row.windows(2)) {
                    let a = pair[0];
                    let b = pair[1];
                    *slot += (b[0].abs_diff(a[0]) as u64)
                        + (b[1].abs_diff(a[1]) as u64)
                        + (b[2].abs_diff(a[2]) as u64);
                }
                acc
            },
        )
        .reduce(
            || vec![0u64; gx_len],
            |mut a, b| {
                for (x, y) in a.iter_mut().zip(b) {
                    *x += y;
                }
                a
            },
        );
    let gx: Vec<f64> = gx_u64.into_iter().map(|v| v as f64).collect();

    let gy: Vec<f64> = (0..hu.saturating_sub(1))
        .into_par_iter()
        .map(|y| {
            let row_a = &raw[y * row_bytes..(y + 1) * row_bytes];
            let row_b = &raw[(y + 1) * row_bytes..(y + 2) * row_bytes];
            let mut sum = 0u64;
            for (pa, pb) in row_a
                .as_chunks::<4>()
                .0
                .iter()
                .zip(row_b.as_chunks::<4>().0.iter())
            {
                sum += (pb[0].abs_diff(pa[0]) as u64)
                    + (pb[1].abs_diff(pa[1]) as u64)
                    + (pb[2].abs_diff(pa[2]) as u64);
            }
            sum as f64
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

/// Hot path (`02_sprite_2048_pixelize_only`): downscale por color dominante paralelizado con rayon,
/// buffers scratch reutilizados por hilo (`for_each_init`) y mediana $O(n)$ con `select_nth_unstable`.
fn downscale_dominant(image: &RgbaImage, new_size: (u32, u32), alpha_threshold: u8) -> RgbaImage {
    let (sw, sh) = image.dimensions();
    let (nw, nh) = (new_size.0.max(1), new_size.1.max(1));
    if sw < nw || sh < nh {
        return downscale_block_center(image, new_size);
    }

    struct DominantScratch {
        counts: Vec<u32>,
        touched_bins: Vec<usize>,
        win_r: Vec<u8>,
        win_g: Vec<u8>,
        win_b: Vec<u8>,
    }

    let mut out = RgbaImage::new(nw, nh);
    let raw = image.as_raw();
    let sw_u = sw as usize;
    let nw_u = nw as usize;
    let src_row_bytes = sw_u * 4;
    let dst_row_bytes = nw_u * 4;

    out.as_mut()
        .par_chunks_exact_mut(dst_row_bytes)
        .enumerate()
        .for_each_init(
            || DominantScratch {
                counts: vec![0u32; 4096],
                touched_bins: Vec::with_capacity(64),
                win_r: Vec::with_capacity(128),
                win_g: Vec::with_capacity(128),
                win_b: Vec::with_capacity(128),
            },
            |sc, (oy, out_row)| {
                let y0 = ((oy as u64 * sh as u64) / nh as u64) as usize;
                let y1 = ((((oy + 1) as u64 * sh as u64) / nh as u64) as usize)
                    .max(y0 + 1)
                    .min(sh as usize);

                for ox in 0..nw_u {
                    let x0 = ((ox as u64 * sw as u64) / nw as u64) as usize;
                    let x1 = ((((ox + 1) as u64 * sw as u64) / nw as u64) as usize)
                        .max(x0 + 1)
                        .min(sw_u);

                    let mut alpha_sum = 0u64;
                    let block_pixels = ((y1 - y0) * (x1 - x0)) as u64;
                    sc.touched_bins.clear();

                    for y in y0..y1 {
                        let row_slice = &raw[y * src_row_bytes + x0 * 4..y * src_row_bytes + x1 * 4];
                        for px in row_slice.as_chunks::<4>().0 {
                            let a = px[3];
                            alpha_sum += a as u64;
                            if a >= alpha_threshold {
                                let bin = (((px[0] as usize) >> 4) << 8)
                                    | (((px[1] as usize) >> 4) << 4)
                                    | ((px[2] as usize) >> 4);
                                if sc.counts[bin] == 0 {
                                    sc.touched_bins.push(bin);
                                }
                                sc.counts[bin] += 1;
                            }
                        }
                    }

                    if block_pixels == 0 || alpha_sum < (alpha_threshold as u64) * block_pixels {
                        for &b in &sc.touched_bins {
                            sc.counts[b] = 0;
                        }
                        continue;
                    }

                    let mut best_bin = 0usize;
                    let mut best_cnt = 0u32;
                    for &b in &sc.touched_bins {
                        if sc.counts[b] > best_cnt {
                            best_cnt = sc.counts[b];
                            best_bin = b;
                        }
                        sc.counts[b] = 0;
                    }
                    if best_cnt == 0 {
                        continue;
                    }

                    sc.win_r.clear();
                    sc.win_g.clear();
                    sc.win_b.clear();
                    for y in y0..y1 {
                        let row_slice = &raw[y * src_row_bytes + x0 * 4..y * src_row_bytes + x1 * 4];
                        for px in row_slice.as_chunks::<4>().0 {
                            if px[3] >= alpha_threshold {
                                let bin = (((px[0] as usize) >> 4) << 8)
                                    | (((px[1] as usize) >> 4) << 4)
                                    | ((px[2] as usize) >> 4);
                                if bin == best_bin {
                                    sc.win_r.push(px[0]);
                                    sc.win_g.push(px[1]);
                                    sc.win_b.push(px[2]);
                                }
                            }
                        }
                    }

                    if !sc.win_r.is_empty() {
                        let mid = sc.win_r.len() / 2;
                        let (_, r_med, _) = sc.win_r.select_nth_unstable(mid);
                        let (_, g_med, _) = sc.win_g.select_nth_unstable(mid);
                        let (_, b_med, _) = sc.win_b.select_nth_unstable(mid);
                        let d = ox * 4;
                        out_row[d] = *r_med;
                        out_row[d + 1] = *g_med;
                        out_row[d + 2] = *b_med;
                        out_row[d + 3] = 255;
                    }
                }
            },
        );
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

/// Mapea cada píxel opaco al color más cercano de la paleta usando distancia perceptual Oklab.
/// Hot path (`05` / `07`): paralelizado con `rayon` sobre chunks de 4 bytes.
pub fn quantize_to_palette(image: &mut RgbaImage, palette: &[[u8; 3]]) {
    if palette.is_empty() {
        return;
    }
    let pal_oklab: Vec<[f32; 3]> = palette.iter().copied().map(srgb_to_oklab).collect();
    let raw = image.as_mut();
    if raw.len() >= 16_384 {
        raw.par_chunks_exact_mut(4).for_each(|px| {
            if px[3] == 0 {
                return;
            }
            let lab = srgb_to_oklab([px[0], px[1], px[2]]);
            let best_col = nearest_palette_color_oklab(lab, &pal_oklab, palette);
            px[0] = best_col[0];
            px[1] = best_col[1];
            px[2] = best_col[2];
        });
    } else {
        for px in raw.as_chunks_mut::<4>().0 {
            if px[3] == 0 {
                continue;
            }
            let lab = srgb_to_oklab([px[0], px[1], px[2]]);
            let best_col = nearest_palette_color_oklab(lab, &pal_oklab, palette);
            px[0] = best_col[0];
            px[1] = best_col[1];
            px[2] = best_col[2];
        }
    }
}

/// Construye una paleta de hasta `max_colors` usando Median-Cut determinista en espacio perceptual Oklab.
///
/// Hot path (benchmark `05_landscape_640x360_finish_oklab_bayer`):
/// - Corte temprano sin `BTreeSet` cuando hay más de `max_colors` colores únicos.
/// - Conversión Oklab paralela en un único `Vec<[f32; 3]>` plano (cero `split_off` ni allocs por corte).
/// - Particionado lineal $O(n)$ in-place con `select_nth_unstable_by` y rangos precalculados por bucket.
pub fn build_median_cut_palette(pixels: &[[u8; 3]], max_colors: usize) -> Vec<[u8; 3]> {
    if pixels.is_empty() || max_colors == 0 {
        return Vec::new();
    }

    // Corte temprano: evita insertar cientos de miles de píxeles en un BTreeSet
    if max_colors <= 64 {
        let mut unique: Vec<[u8; 3]> = Vec::with_capacity(max_colors + 1);
        let mut exceeded = false;
        for &p in pixels {
            if !unique.contains(&p) {
                if unique.len() >= max_colors {
                    exceeded = true;
                    break;
                }
                unique.push(p);
            }
        }
        if !exceeded {
            unique.sort_unstable();
            return unique;
        }
    }

    let mut data: Vec<[f32; 3]> = if pixels.len() >= 4096 {
        pixels.par_iter().map(|&p| srgb_to_oklab(p)).collect()
    } else {
        pixels.iter().map(|&p| srgb_to_oklab(p)).collect()
    };

    #[derive(Clone, Copy)]
    struct BucketMeta {
        start: usize,
        end: usize,
        range: f32,
        channel: usize,
    }

    fn compute_bucket_meta(slice: &[[f32; 3]], start: usize, end: usize) -> BucketMeta {
        if end.saturating_sub(start) < 2 {
            return BucketMeta {
                start,
                end,
                range: 0.0,
                channel: 0,
            };
        }
        let (mut lmin, mut lmax) = (f32::MAX, f32::MIN);
        let (mut amin, mut amax) = (f32::MAX, f32::MIN);
        let (mut bmin, mut bmax) = (f32::MAX, f32::MIN);
        for p in &slice[start..end] {
            lmin = lmin.min(p[0]);
            lmax = lmax.max(p[0]);
            amin = amin.min(p[1]);
            amax = amax.max(p[1]);
            bmin = bmin.min(p[2]);
            bmax = bmax.max(p[2]);
        }
        let lr = lmax - lmin;
        let ar = amax - amin;
        let br = bmax - bmin;
        let (channel, range) = if lr >= ar && lr >= br {
            (0, lr)
        } else if ar >= br {
            (1, ar)
        } else {
            (2, br)
        };
        BucketMeta {
            start,
            end,
            range,
            channel,
        }
    }

    let mut buckets: Vec<BucketMeta> = Vec::with_capacity(max_colors);
    buckets.push(compute_bucket_meta(&data, 0, data.len()));

    while buckets.len() < max_colors {
        let mut best_idx = None;
        let mut best_range = 1e-6f32;
        for (i, b) in buckets.iter().enumerate() {
            if b.range > best_range {
                best_range = b.range;
                best_idx = Some(i);
            }
        }
        let Some(idx) = best_idx else { break };
        let b = buckets.swap_remove(idx);
        let ch = b.channel;
        let slice = &mut data[b.start..b.end];
        let mid_rel = slice.len() / 2;
        slice.select_nth_unstable_by(mid_rel, |x, y| x[ch].total_cmp(&y[ch]));
        let split_at = b.start + mid_rel;
        buckets.push(compute_bucket_meta(&data, b.start, split_at));
        buckets.push(compute_bucket_meta(&data, split_at, b.end));
    }

    let mut out: Vec<[u8; 3]> = Vec::with_capacity(buckets.len());
    for b in buckets {
        let len = b.end.saturating_sub(b.start);
        if len == 0 {
            continue;
        }
        let inv_n = 1.0 / len as f32;
        let mut sl = 0.0f32;
        let mut sa = 0.0f32;
        let mut sb = 0.0f32;
        for p in &data[b.start..b.end] {
            sl += p[0];
            sa += p[1];
            sb += p[2];
        }
        let rgb = oklab_to_srgb([sl * inv_n, sa * inv_n, sb * inv_n]);
        if !out.contains(&rgb) {
            out.push(rgb);
        }
    }
    out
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
                    let avg = [
                        (sum[0] as f32 / cnt as f32).round().clamp(0.0, 255.0) as u8,
                        (sum[1] as f32 / cnt as f32).round().clamp(0.0, 255.0) as u8,
                        (sum[2] as f32 / cnt as f32).round().clamp(0.0, 255.0) as u8,
                    ];
                    let shifted = hue_shifted_outline_color(avg);
                    out_raw[off] = shifted[0];
                    out_raw[off + 1] = shifted[1];
                    out_raw[off + 2] = shifted[2];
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
    let cfg = PixelarConfig {
        alpha_threshold,
        max_colors,
        palette_path: palette_path.map(Path::to_path_buf),
        sampling_mode,
        outline_mode,
        cleanup_orphans: false,
        adjust_colors: false,
        ..PixelarConfig::default()
    };
    pixelize_sprite_configured(image, target_size, &cfg)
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

/// Downscale rápido por promedio de área (Box filter) sobre una subregión `(rx, ry, rw, rh)`
/// paralelizado con `rayon`, evitando copiar la imagen completa al aplicar `Cover` (benchmark `04`).
fn downscale_area_rect(
    image: &RgbaImage,
    src_rect: (u32, u32, u32, u32),
    new_size: (u32, u32),
) -> RgbaImage {
    let (full_w, _) = image.dimensions();
    let (rx, ry, sw, sh) = src_rect;
    let (nw, nh) = (new_size.0.max(1), new_size.1.max(1));
    if sw == 0 || sh == 0 {
        return RgbaImage::new(nw, nh);
    }
    if sw < nw || sh < nh {
        let sub = image::imageops::crop_imm(image, rx, ry, sw, sh).to_image();
        return downscale_block_center(&sub, (nw, nh));
    }
    let raw = image.as_raw();
    let mut out = RgbaImage::new(nw, nh);
    let full_row_bytes = (full_w as usize) * 4;
    let rx_u = rx as usize;
    let ry_u = ry as usize;
    let sw_u = sw as usize;
    let nw_u = nw as usize;
    let row_bytes = nw_u * 4;

    out.as_mut()
        .par_chunks_exact_mut(row_bytes)
        .enumerate()
        .for_each(|(oy, row)| {
            let y0 = ry_u + ((oy as u64 * sh as u64) / nh as u64) as usize;
            let y1 = ry_u
                + ((((oy + 1) as u64 * sh as u64) / nh as u64) as usize)
                    .max((oy as u64 * sh as u64 / nh as u64) as usize + 1)
                    .min(sh as usize);
            for ox in 0..nw_u {
                let x0 = rx_u + ((ox as u64 * sw as u64) / nw as u64) as usize;
                let x1 = rx_u
                    + ((((ox + 1) as u64 * sw as u64) / nw as u64) as usize)
                        .max((ox as u64 * sw as u64 / nw as u64) as usize + 1)
                        .min(sw_u);
                let mut sr = 0u64;
                let mut sg = 0u64;
                let mut sb = 0u64;
                let cnt = ((y1 - y0) * (x1 - x0)) as u64;
                for y in y0..y1 {
                    let slice = &raw[y * full_row_bytes + x0 * 4..y * full_row_bytes + x1 * 4];
                    for px in slice.as_chunks::<4>().0 {
                        sr += px[0] as u64;
                        sg += px[1] as u64;
                        sb += px[2] as u64;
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

fn downscale_area(image: &RgbaImage, new_size: (u32, u32)) -> RgbaImage {
    let (sw, sh) = image.dimensions();
    downscale_area_rect(image, (0, 0, sw, sh), new_size)
}

#[inline]
fn nearest_palette_color_oklab(lab: [f32; 3], pal_oklab: &[[f32; 3]], palette: &[[u8; 3]]) -> [u8; 3] {
    let mut best_idx = 0usize;
    let mut best_dist = f32::MAX;
    for (i, &c_lab) in pal_oklab.iter().enumerate() {
        let dist = oklab_dist_sq(lab, c_lab);
        if dist < best_dist {
            best_dist = dist;
            best_idx = i;
        }
    }
    palette[best_idx]
}

/// Mapea cada píxel opaco al color más cercano de la paleta en espacio perceptual Oklab
/// aplicando dithering Bayer ordenado opcional (paralelizado con rayon).
pub fn quantize_to_palette_dithered(
    image: &mut RgbaImage,
    palette: &[[u8; 3]],
    dither_mode: DitherMode,
    dither_strength: u8,
) {
    if palette.is_empty() {
        return;
    }
    let pal_oklab: Vec<[f32; 3]> = palette.iter().copied().map(srgb_to_oklab).collect();

    if dither_mode == DitherMode::None || dither_strength == 0 {
        image.as_mut().par_chunks_exact_mut(4).for_each(|px| {
            if px[3] == 0 {
                return;
            }
            let lab = srgb_to_oklab([px[0], px[1], px[2]]);
            let best = nearest_palette_color_oklab(lab, &pal_oklab, palette);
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

    let spread_l = (dither_strength.min(100) as f32 / 100.0) * 0.30;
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
                let mut lab = srgb_to_oklab([px[0], px[1], px[2]]);
                lab[0] = (lab[0] + bayer * spread_l).clamp(0.0, 1.0);
                let best = nearest_palette_color_oklab(lab, &pal_oklab, palette);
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

fn compute_cover_crop_rect(sw: u32, sh: u32, target_w: u32, target_h: u32) -> (u32, u32, u32, u32) {
    if sw == 0 || sh == 0 || target_w == 0 || target_h == 0 {
        return (0, 0, sw, sh);
    }
    let src_aspect = sw as f64 / sh as f64;
    let dst_aspect = target_w as f64 / target_h as f64;

    if src_aspect > dst_aspect {
        let cw = ((sh as f64 * dst_aspect).round() as u32).clamp(1, sw);
        let x0 = (sw - cw) / 2;
        (x0, 0, cw, sh)
    } else {
        let ch = ((sw as f64 / dst_aspect).round() as u32).clamp(1, sh);
        let y0 = (sh - ch) / 2;
        (0, y0, sw, ch)
    }
}

fn crop_center_for_aspect(image: &RgbaImage, target_w: u32, target_h: u32) -> RgbaImage {
    let (sw, sh) = image.dimensions();
    let (x0, y0, cw, ch) = compute_cover_crop_rect(sw, sh, target_w, target_h);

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

fn compute_seamless_overlap(dim: u32, blend_pct: u8) -> u32 {
    if dim < 4 {
        return 0;
    }
    let pct = blend_pct.clamp(5, 45) as u32;
    ((dim * pct) / 100).clamp(2, (dim / 2).max(2))
}

#[inline]
fn blend_oklab_srgb(a: [u8; 3], b: [u8; 3], weight_a: f32) -> [u8; 3] {
    let la = srgb_to_oklab(a);
    let lb = srgb_to_oklab(b);
    let wb = 1.0 - weight_a;
    oklab_to_srgb([
        la[0] * weight_a + lb[0] * wb,
        la[1] * weight_a + lb[1] * wb,
        la[2] * weight_a + lb[2] * wb,
    ])
}

/// Pliega un buffer con sobreescaneo `(target_w + bx, target_h + by)` a `(target_w, target_h)`
/// mediante cross-fade toroidal $C^1$ en espacio perceptual Oklab (sin efecto espejo ni cortes).
fn fold_seamless_overscan(src: &RgbaImage, target_w: u32, target_h: u32) -> RgbaImage {
    let (ow, oh) = src.dimensions();
    let tw = target_w.min(ow).max(1);
    let th = target_h.min(oh).max(1);
    let bx = ow.saturating_sub(tw);
    let by = oh.saturating_sub(th);

    // Pasada 1: plegado horizontal (X)
    let after_x = if bx > 0 {
        let mut dst = RgbaImage::new(tw, oh);
        let sraw = src.as_raw();
        let draw = dst.as_mut();
        let ow_u = ow as usize;
        let tw_u = tw as usize;
        let bx_u = bx as usize;

        let weights: Vec<f32> = (0..bx_u)
            .map(|x| {
                let t = (x as f32 + 0.5) / bx_u as f32;
                0.5 - 0.5 * (t * std::f32::consts::PI).cos()
            })
            .collect();

        draw.par_chunks_exact_mut(tw_u * 4)
            .enumerate()
            .for_each(|(y, out_row)| {
                let srow = &sraw[y * ow_u * 4..(y + 1) * ow_u * 4];
                for (x, &wa) in weights.iter().enumerate() {
                    let lo = x * 4;
                    let ro = (tw_u + x) * 4;
                    let rgb = blend_oklab_srgb(
                        [srow[lo], srow[lo + 1], srow[lo + 2]],
                        [srow[ro], srow[ro + 1], srow[ro + 2]],
                        wa,
                    );
                    out_row[lo] = rgb[0];
                    out_row[lo + 1] = rgb[1];
                    out_row[lo + 2] = rgb[2];
                    out_row[lo + 3] = 255;
                }
                if tw_u > bx_u {
                    let copy_start = bx_u * 4;
                    let copy_end = tw_u * 4;
                    out_row[copy_start..copy_end].copy_from_slice(&srow[copy_start..copy_end]);
                }
            });
        dst
    } else {
        src.clone()
    };

    // Pasada 2: plegado vertical (Y)
    if by == 0 {
        return after_x;
    }

    let mut dst = RgbaImage::new(tw, th);
    let sraw = after_x.as_raw();
    let draw = dst.as_mut();
    let tw_u = tw as usize;
    let th_u = th as usize;
    let by_u = by as usize;
    let row_bytes = tw_u * 4;

    let weights_y: Vec<f32> = (0..by_u)
        .map(|y| {
            let t = (y as f32 + 0.5) / by_u as f32;
            0.5 - 0.5 * (t * std::f32::consts::PI).cos()
        })
        .collect();

    draw.par_chunks_exact_mut(row_bytes)
        .enumerate()
        .for_each(|(y, out_row)| {
            if y < by_u {
                let wa = weights_y[y];
                let top_row = &sraw[y * row_bytes..(y + 1) * row_bytes];
                let bot_row = &sraw[(th_u + y) * row_bytes..(th_u + y + 1) * row_bytes];
                for x in 0..tw_u {
                    let off = x * 4;
                    let rgb = blend_oklab_srgb(
                        [top_row[off], top_row[off + 1], top_row[off + 2]],
                        [bot_row[off], bot_row[off + 1], bot_row[off + 2]],
                        wa,
                    );
                    out_row[off] = rgb[0];
                    out_row[off + 1] = rgb[1];
                    out_row[off + 2] = rgb[2];
                    out_row[off + 3] = 255;
                }
            } else {
                out_row.copy_from_slice(&sraw[y * row_bytes..(y + 1) * row_bytes]);
            }
        });

    dst
}

/// Convierte una imagen opaca en un tile repetible real en X y/o Y preservando dimensiones exactas.
pub fn make_seamless_tile(
    image: &RgbaImage,
    seamless_x: bool,
    seamless_y: bool,
    blend_pct: u8,
) -> RgbaImage {
    let (w, h) = image.dimensions();
    if (!seamless_x && !seamless_y) || w < 4 || h < 4 {
        return image.clone();
    }
    let bx = if seamless_x {
        compute_seamless_overlap(w, blend_pct)
    } else {
        0
    };
    let by = if seamless_y {
        compute_seamless_overlap(h, blend_pct)
    } else {
        0
    };
    let overscan = image::imageops::resize(
        image,
        w + bx,
        h + by,
        image::imageops::FilterType::Triangle,
    );
    fold_seamless_overscan(&overscan, w, h)
}

/// Etapa 1 de Paisaje/Fondo (cacheable): encuadre + escalado opaco + Seamless Tile opcional a resolución destino.
pub fn resize_background_image(image: &RgbaImage, cfg: &PixelarConfig) -> RgbaImage {
    let tw = cfg.target_width.max(1);
    let th = cfg.target_height.max(1);
    let bx = if cfg.seamless_x {
        compute_seamless_overlap(tw, cfg.seamless_blend)
    } else {
        0
    };
    let by = if cfg.seamless_y {
        compute_seamless_overlap(th, cfg.seamless_blend)
    } else {
        0
    };
    let ow = tw + bx;
    let oh = th + by;

    let mut out = match cfg.bg_fit_mode {
        BackgroundFitMode::Cover => match cfg.sampling_mode {
            SamplingMode::Dominant => {
                // Zero-copy ROI: evita clonar un buffer intermedio 1080p (~8 MiB) antes de downscale_area
                let rect = compute_cover_crop_rect(image.width(), image.height(), ow, oh);
                downscale_area_rect(image, rect, (ow, oh))
            }
            SamplingMode::Nearest | SamplingMode::BlockCenter => {
                let cropped = crop_center_for_aspect(image, ow, oh);
                downscale_block_center(&cropped, (ow, oh))
            }
            SamplingMode::AutoGrid => {
                let cropped = crop_center_for_aspect(image, ow, oh);
                if let Some(period) = detect_pixel_grid_size(&cropped) {
                    let nw = ((cropped.width() as f64 / period as f64).round() as u32).max(1);
                    let nh = ((cropped.height() as f64 / period as f64).round() as u32).max(1);
                    let snapped = downscale_dominant(&cropped, (nw, nh), 1);
                    downscale_area(&snapped, (ow, oh))
                } else {
                    downscale_area(&cropped, (ow, oh))
                }
            }
        },
        BackgroundFitMode::Stretch => {
            if cfg.sampling_mode == SamplingMode::Nearest {
                downscale_block_center(image, (ow, oh))
            } else {
                downscale_area(image, (ow, oh))
            }
        }
        BackgroundFitMode::Contain => {
            let fitted = compute_fitted_size(image.dimensions(), (ow, oh));
            let scaled = if cfg.sampling_mode == SamplingMode::Nearest {
                downscale_block_center(image, fitted)
            } else {
                downscale_area(image, fitted)
            };
            let fill = *image.get_pixel(0, 0);
            let bg_px = Rgba([fill[0], fill[1], fill[2], 255]);
            let mut canvas = RgbaImage::from_pixel(ow, oh, bg_px);
            let ox = (ow.saturating_sub(fitted.0)) / 2;
            let oy = (oh.saturating_sub(fitted.1)) / 2;
            let sraw = scaled.as_raw();
            let craw = canvas.as_mut();
            let row_bytes = (fitted.0 * 4) as usize;
            for y in 0..fitted.1 {
                let src_start = ((y * fitted.0) * 4) as usize;
                let dst_start = (((oy + y) * ow + ox) * 4) as usize;
                craw[dst_start..dst_start + row_bytes]
                    .copy_from_slice(&sraw[src_start..src_start + row_bytes]);
            }
            canvas
        }
    };

    if bx > 0 || by > 0 {
        out = fold_seamless_overscan(&out, tw, th);
    }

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

    #[test]
    fn seamless_tile_eliminates_horizontal_and_vertical_edge_seams() {
        // Gradiente fuerte izquierda->derecha y arriba->abajo (costura enorme original: ~220 por canal)
        let mut src = RgbaImage::new(64, 64);
        for y in 0..64 {
            for x in 0..64 {
                let r = (20 + x * 3) as u8;
                let g = (20 + y * 3) as u8;
                let b = 120u8;
                src.put_pixel(x, y, Rgba([r, g, b, 255]));
            }
        }

        let tiled = make_seamless_tile(&src, true, true, 25);
        assert_eq!(tiled.dimensions(), (64, 64));

        // Verificar continuidad real entre borde izquierdo (x=0) y derecho (x=63)
        let mut max_dx = 0i32;
        for y in 0..64 {
            let l = tiled.get_pixel(0, y).0;
            let r = tiled.get_pixel(63, y).0;
            for c in 0..3 {
                max_dx = max_dx.max((l[c] as i32 - r[c] as i32).abs());
            }
        }
        // Verificar continuidad real entre borde superior (y=0) e inferior (y=63)
        let mut max_dy = 0i32;
        for x in 0..64 {
            let t = tiled.get_pixel(x, 0).0;
            let b = tiled.get_pixel(x, 63).0;
            for c in 0..3 {
                max_dy = max_dy.max((t[c] as i32 - b[c] as i32).abs());
            }
        }
        assert!(max_dx <= 16, "horizontal seam should be nearly invisible, max_dx={max_dx}");
        assert!(max_dy <= 16, "vertical seam should be nearly invisible, max_dy={max_dy}");
    }

    #[test]
    fn dark_auto_outline_applies_hue_shift_instead_of_flat_scaling() {
        let mut img = RgbaImage::from_pixel(4, 4, Rgba([0, 0, 0, 0]));
        img.put_pixel(1, 1, Rgba([240, 240, 240, 255]));
        let outlined = add_pixel_outline(&img, OutlineMode::DarkAuto);
        // Píxel vecino del contorno alrededor de (1,1) -> en imagen padded está en (2,2), vecino arriba en (2,1)
        let ol = outlined.get_pixel(2, 1).0;
        assert_eq!(ol[3], 255);
        assert!(
            ol[2] > ol[0],
            "neutral white sprite should get cool indigo-slate hue-shifted outline (B > R), got {ol:?}"
        );
    }
}
