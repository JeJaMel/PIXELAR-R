//! Remoción de fondo sólido (flood-fill 4-conectado), filtro de motas, despill y erosión.
//!
//! Hot path (2048×2048 = 4.19M px): usa un único mapa de estados `Vec<u8>`, pila `Vec<u32>`,
//! buffers reutilizables fuera de bucles y lista compacta de píxeles de borde para evitar
//! asignaciones multimillonarias y recorridos redundantes.

use image::RgbaImage;
use rayon::prelude::*;

/// Detecta el color dominante del fondo muestreando las 4 esquinas por consenso.
pub fn detect_background_color(image: &RgbaImage) -> [u8; 3] {
    let (w, h) = image.dimensions();
    if w == 0 || h == 0 {
        return [0, 0, 0];
    }

    let patch_w = (w / 10).clamp(1, 5).min(w);
    let patch_h = (h / 10).clamp(1, 5).min(h);
    let raw = image.as_raw();

    let corner_rects = [
        (0, 0, patch_w, patch_h),
        (w - patch_w, 0, w, patch_h),
        (0, h - patch_h, patch_w, h),
        (w - patch_w, h - patch_h, w, h),
    ];

    let patch_cap = (patch_w * patch_h) as usize;
    let mut rs = Vec::with_capacity(patch_cap);
    let mut gs = Vec::with_capacity(patch_cap);
    let mut bs = Vec::with_capacity(patch_cap);
    let mut corner_medians: Vec<[f32; 3]> = Vec::with_capacity(4);

    for (x0, y0, x1, y1) in corner_rects {
        rs.clear();
        gs.clear();
        bs.clear();
        for y in y0..y1 {
            for x in x0..x1 {
                let idx = ((y * w + x) * 4) as usize;
                if raw[idx + 3] > 0 {
                    rs.push(raw[idx]);
                    gs.push(raw[idx + 1]);
                    bs.push(raw[idx + 2]);
                }
            }
        }
        if !rs.is_empty() {
            rs.sort_unstable();
            gs.sort_unstable();
            bs.sort_unstable();
            let mid = rs.len() / 2;
            corner_medians.push([rs[mid] as f32, gs[mid] as f32, bs[mid] as f32]);
        }
    }

    if corner_medians.is_empty() {
        return [0, 0, 0];
    }
    if corner_medians.len() == 1 {
        let c = corner_medians[0];
        return [c[0].round() as u8, c[1].round() as u8, c[2].round() as u8];
    }

    let mut best_count = 0usize;
    let mut best_sum = [0.0f32; 3];
    for cand in &corner_medians {
        let mut count = 0usize;
        let mut sum = [0.0f32; 3];
        for other in &corner_medians {
            let dr = cand[0] - other[0];
            let dg = cand[1] - other[1];
            let db = cand[2] - other[2];
            if dr * dr + dg * dg + db * db <= 35.0 * 35.0 {
                sum[0] += other[0];
                sum[1] += other[1];
                sum[2] += other[2];
                count += 1;
            }
        }
        if count > best_count {
            best_count = count;
            best_sum = sum;
        }
    }

    let n = best_count.max(1) as f32;
    [
        (best_sum[0] / n).round().clamp(0.0, 255.0) as u8,
        (best_sum[1] / n).round().clamp(0.0, 255.0) as u8,
        (best_sum[2] / n).round().clamp(0.0, 255.0) as u8,
    ]
}

/// Elimina el fondo plano mediante flood-fill 4-conectado desde el perímetro.
pub fn remove_solid_background(
    image: &RgbaImage,
    tolerance: u32,
    erode_edges: u32,
    despill: bool,
    bg_color_override: Option<[u8; 3]>,
    remove_interior_holes: bool,
) -> RgbaImage {
    let (w, h) = image.dimensions();
    let mut out = image.clone();
    if w == 0 || h == 0 {
        return out;
    }

    let bg = bg_color_override.unwrap_or_else(|| detect_background_color(image));
    let tol_sq = (tolerance as i32) * (tolerance as i32);
    let wu = w as usize;
    let hu = h as usize;
    let total = wu * hu;

    // Hot path: un solo Vec<u8> (0 = fg, 1 = candidato bg, 2 = bg confirmado)
    let mut state = vec![0u8; total];
    {
        let raw = out.as_raw();
        let bg0 = bg[0] as i32;
        let bg1 = bg[1] as i32;
        let bg2 = bg[2] as i32;
        state
            .par_iter_mut()
            .zip(raw.par_chunks_exact(4))
            .for_each(|(st, px)| {
                if px[3] == 0 {
                    *st = 1;
                    return;
                }
                let dr = px[0] as i32 - bg0;
                let dg = px[1] as i32 - bg1;
                let db = px[2] as i32 - bg2;
                if dr * dr + dg * dg + db * db <= tol_sq {
                    *st = 1;
                }
            });
    }

    if !remove_interior_holes {
        // Flood-fill 4-conectado desde todo el perímetro con pila compacta Vec<u32>
        let mut stack: Vec<u32> = Vec::with_capacity((wu + hu) * 4);

        for x in 0..wu {
            if state[x] == 1 {
                state[x] = 2;
                stack.push(x as u32);
            }
            let bot = (hu - 1) * wu + x;
            if state[bot] == 1 {
                state[bot] = 2;
                stack.push(bot as u32);
            }
        }
        for y in 1..hu.saturating_sub(1) {
            let left = y * wu;
            if state[left] == 1 {
                state[left] = 2;
                stack.push(left as u32);
            }
            let right = y * wu + (wu - 1);
            if state[right] == 1 {
                state[right] = 2;
                stack.push(right as u32);
            }
        }

        while let Some(idx_u32) = stack.pop() {
            let idx = idx_u32 as usize;
            let x = idx % wu;
            let y = idx / wu;
            if x > 0 {
                let n = idx - 1;
                if state[n] == 1 {
                    state[n] = 2;
                    stack.push(n as u32);
                }
            }
            if x + 1 < wu {
                let n = idx + 1;
                if state[n] == 1 {
                    state[n] = 2;
                    stack.push(n as u32);
                }
            }
            if y > 0 {
                let n = idx - wu;
                if state[n] == 1 {
                    state[n] = 2;
                    stack.push(n as u32);
                }
            }
            if y + 1 < hu {
                let n = idx + wu;
                if state[n] == 1 {
                    state[n] = 2;
                    stack.push(n as u32);
                }
            }
        }
    }

    let target_state = if remove_interior_holes { 1u8 } else { 2u8 };
    out.as_mut()
        .par_chunks_exact_mut(4)
        .zip(state.par_iter())
        .for_each(|(px, &st)| {
            if st >= target_state {
                px[0] = 0;
                px[1] = 0;
                px[2] = 0;
                px[3] = 0;
            }
        });

    remove_stray_specks(&mut out);

    if despill {
        let passes = if w.min(h) >= 256 { 2 } else { 1 };
        despill_border_pixels(&mut out, bg, tolerance, passes);
    }

    if erode_edges > 0 {
        erode_alpha(&mut out, erode_edges);
    }

    out
}

fn remove_stray_specks(image: &mut RgbaImage) {
    let (w, h) = image.dimensions();
    if (w as u64) * (h as u64) < 128 * 128 {
        return;
    }

    let wu = w as usize;
    let hu = h as usize;
    let total = wu * hu;
    let raw = image.as_raw();

    let total_fg: usize = raw
        .par_chunks_exact(4)
        .filter(|px| px[3] > 0)
        .count();
    if total_fg == 0 {
        return;
    }

    let speck_limit = ((total_fg as f64 * 0.00015) as usize).clamp(4, 12);

    // Hot path: solo guardamos índices de componentes <= speck_limit (máx. 12 px),
    // evitando acumular millones de índices del sprite principal en Vec<Vec<usize>>.
    let mut visited = vec![0u8; total];
    let mut stack: Vec<u32> = Vec::with_capacity(4096);
    let mut small_comp: Vec<u32> = Vec::with_capacity(speck_limit + 1);
    let mut speck_pixels: Vec<u32> = Vec::new();
    let mut largest = 0usize;

    for start in 0..total {
        if visited[start] != 0 || raw[start * 4 + 3] == 0 {
            continue;
        }
        visited[start] = 1;
        stack.push(start as u32);
        small_comp.clear();
        let mut comp_len = 0usize;

        while let Some(idx_u32) = stack.pop() {
            let idx = idx_u32 as usize;
            comp_len += 1;
            if comp_len <= speck_limit {
                small_comp.push(idx_u32);
            }
            let x = idx % wu;
            let y = idx / wu;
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

        if comp_len > largest {
            largest = comp_len;
        }
        if comp_len <= speck_limit {
            speck_pixels.extend_from_slice(&small_comp);
        }
    }

    if largest < speck_limit * 50 || speck_pixels.is_empty() {
        return;
    }

    let raw_mut = image.as_mut();
    for idx in speck_pixels {
        let off = (idx as usize) * 4;
        raw_mut[off] = 0;
        raw_mut[off + 1] = 0;
        raw_mut[off + 2] = 0;
        raw_mut[off + 3] = 0;
    }
}

fn despill_border_pixels(image: &mut RgbaImage, bg: [u8; 3], tolerance: u32, passes: u32) {
    let (w, h) = image.dimensions();
    let wu = w as usize;
    let hu = h as usize;
    let total = wu * hu;

    let bg_f = [bg[0] as f32, bg[1] as f32, bg[2] as f32];
    let near_bg_sq = (tolerance as f32 * 2.8).max(85.0).powi(2);
    let perp_limit_sq = (tolerance as f32 * 1.5).max(40.0).powi(2);
    let min_contrast_sq = (tolerance.max(15) as f32).powi(2);

    // Hot path: buffers reutilizables fuera del bucle + lista compacta de píxeles de borde
    let mut snap = vec![0u8; total * 4];
    let mut is_border = vec![0u8; total];
    let mut border_indices: Vec<u32> = Vec::with_capacity((wu + hu) * 4);

    for _ in 0..passes.max(1) {
        snap.copy_from_slice(image.as_raw());
        is_border.fill(0);
        border_indices.clear();

        for y in 0..hu {
            let y0 = y.saturating_sub(1);
            let y1 = (y + 1).min(hu - 1);
            let row_off = y * wu;
            for x in 0..wu {
                let idx = row_off + x;
                if snap[idx * 4 + 3] == 0 {
                    continue;
                }
                let x0 = x.saturating_sub(1);
                let x1 = (x + 1).min(wu - 1);
                'outer: for ny in y0..=y1 {
                    let nrow = ny * wu;
                    for nx in x0..=x1 {
                        if nx == x && ny == y {
                            continue;
                        }
                        if snap[(nrow + nx) * 4 + 3] == 0 {
                            is_border[idx] = 1;
                            border_indices.push(idx as u32);
                            break 'outer;
                        }
                    }
                }
            }
        }

        if border_indices.is_empty() {
            break;
        }

        let raw_mut = image.as_mut();
        let mut modified = false;

        for &idx_u32 in &border_indices {
            let idx = idx_u32 as usize;
            let x = idx % wu;
            let y = idx / wu;
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(wu - 1);
            let y0 = y.saturating_sub(1);
            let y1 = (y + 1).min(hu - 1);

            // Promedio de vecinos interiores (opacos y no fronterizos)
            let mut sum = [0.0f32; 3];
            let mut cnt = 0.0f32;
            for ny in y0..=y1 {
                let nrow = ny * wu;
                for nx in x0..=x1 {
                    if nx == x && ny == y {
                        continue;
                    }
                    let nidx = nrow + nx;
                    if snap[nidx * 4 + 3] > 0 && is_border[nidx] == 0 {
                        let noff = nidx * 4;
                        sum[0] += snap[noff] as f32;
                        sum[1] += snap[noff + 1] as f32;
                        sum[2] += snap[noff + 2] as f32;
                        cnt += 1.0;
                    }
                }
            }
            if cnt == 0.0 {
                continue;
            }

            let off = idx * 4;
            let c = [sum[0] / cnt, sum[1] / cnt, sum[2] / cnt];
            let p = [snap[off] as f32, snap[off + 1] as f32, snap[off + 2] as f32];

            let d_bg = [p[0] - bg_f[0], p[1] - bg_f[1], p[2] - bg_f[2]];
            let dist_bg_sq = d_bg[0] * d_bg[0] + d_bg[1] * d_bg[1] + d_bg[2] * d_bg[2];
            let near_bg = dist_bg_sq <= near_bg_sq;

            let v = [bg_f[0] - c[0], bg_f[1] - c[1], bg_f[2] - c[2]];
            let u = [p[0] - c[0], p[1] - c[1], p[2] - c[2]];
            let v_norm_sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
            let t = (u[0] * v[0] + u[1] * v[1] + u[2] * v[2]) / v_norm_sq.max(1e-6);
            let tc = t.clamp(0.0, 1.0);
            let proj = [c[0] + tc * v[0], c[1] + tc * v[1], c[2] + tc * v[2]];
            let dp = [p[0] - proj[0], p[1] - proj[1], p[2] - proj[2]];
            let perp_sq = dp[0] * dp[0] + dp[1] * dp[1] + dp[2] * dp[2];

            let is_blend = v_norm_sq > min_contrast_sq && perp_sq <= perp_limit_sq;

            if is_blend && (0.78..=1.08).contains(&t) {
                raw_mut[off] = 0;
                raw_mut[off + 1] = 0;
                raw_mut[off + 2] = 0;
                raw_mut[off + 3] = 0;
                modified = true;
            } else if near_bg || (is_blend && (0.15..0.78).contains(&t)) {
                raw_mut[off] = c[0].round().clamp(0.0, 255.0) as u8;
                raw_mut[off + 1] = c[1].round().clamp(0.0, 255.0) as u8;
                raw_mut[off + 2] = c[2].round().clamp(0.0, 255.0) as u8;
                modified = true;
            }
        }

        if !modified {
            break;
        }
    }
}

fn erode_alpha(image: &mut RgbaImage, iterations: u32) {
    let (w, h) = image.dimensions();
    let wu = w as usize;
    let hu = h as usize;
    let total = wu * hu;

    // Hot path: solo guardamos el canal alfa (4 MB en lugar de 16 MB RGBA) y reutilizamos el buffer
    let mut alpha_snap = vec![0u8; total];

    for _ in 0..iterations {
        {
            let raw = image.as_raw();
            for (a, px) in alpha_snap.iter_mut().zip(raw.as_chunks::<4>().0.iter()) {
                *a = px[3];
            }
        }
        let raw_mut = image.as_mut();
        for y in 0..hu {
            let row_off = y * wu;
            for x in 0..wu {
                let idx = row_off + x;
                if alpha_snap[idx] == 0 {
                    continue;
                }
                let touches_bg = x == 0
                    || y == 0
                    || x + 1 == wu
                    || y + 1 == hu
                    || alpha_snap[idx - 1] == 0
                    || alpha_snap[idx + 1] == 0
                    || alpha_snap[idx - wu] == 0
                    || alpha_snap[idx + wu] == 0;
                if touches_bg {
                    let off = idx * 4;
                    raw_mut[off] = 0;
                    raw_mut[off + 1] = 0;
                    raw_mut[off + 2] = 0;
                    raw_mut[off + 3] = 0;
                }
            }
        }
    }
}
