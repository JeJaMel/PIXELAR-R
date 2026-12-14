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

/// Union-Find iterativo con compresión de caminos (path halving) para runs horizontales.
#[inline]
fn uf_find(parent: &mut [u32], mut x: u32) -> u32 {
    while parent[x as usize] != x {
        let p = parent[x as usize];
        parent[x as usize] = parent[p as usize];
        x = p;
    }
    x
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
    let bg0 = bg[0] as i32;
    let bg1 = bg[1] as i32;
    let bg2 = bg[2] as i32;

    if remove_interior_holes {
        // Sin flood-fill: limpia en una sola pasada paralela sin buffers auxiliares
        out.as_mut().par_chunks_exact_mut(4).for_each(|px| {
            if px[3] == 0 {
                px[0] = 0;
                px[1] = 0;
                px[2] = 0;
                return;
            }
            let dr = px[0] as i32 - bg0;
            let dg = px[1] as i32 - bg1;
            let db = px[2] as i32 - bg2;
            if dr * dr + dg * dg + db * db <= tol_sq {
                px[0] = 0;
                px[1] = 0;
                px[2] = 0;
                px[3] = 0;
            }
        });
    } else {
        // Hot path (`01_sprite_2048_bg_removal`): Flood-fill 4-conectado por runs horizontales
        // paralelos + Union-Find. Evita el mapa `state` de 4 MB y el stack DFS de ~2.3M nodos
        // con mala localidad caché: en 2048×2048 reduce ~2.3M operaciones aleatorias a ~4K runs.
        let row_bytes = wu * 4;
        let row_runs: Vec<Vec<(u32, u32)>> = out
            .as_raw()
            .par_chunks_exact(row_bytes)
            .map(|row| {
                let mut runs = Vec::new();
                let mut in_run = false;
                let mut start = 0u32;
                for (x, px) in row.as_chunks::<4>().0.iter().enumerate() {
                    let is_cand = if px[3] == 0 {
                        true
                    } else {
                        let dr = px[0] as i32 - bg0;
                        let dg = px[1] as i32 - bg1;
                        let db = px[2] as i32 - bg2;
                        dr * dr + dg * dg + db * db <= tol_sq
                    };
                    if is_cand {
                        if !in_run {
                            start = x as u32;
                            in_run = true;
                        }
                    } else if in_run {
                        runs.push((start, x as u32));
                        in_run = false;
                    }
                }
                if in_run {
                    runs.push((start, wu as u32));
                }
                runs
            })
            .collect();

        let mut row_offsets = Vec::with_capacity(hu);
        let mut total_runs = 0u32;
        for runs in &row_runs {
            row_offsets.push(total_runs);
            total_runs += runs.len() as u32;
        }

        if total_runs > 0 {
            let n_runs = total_runs as usize;
            let mut parent: Vec<u32> = (0..total_runs).collect();
            let mut touches_border = vec![0u8; n_runs];

            for (y, runs) in row_runs.iter().enumerate() {
                let edge_y = y == 0 || y + 1 == hu;
                let base = row_offsets[y] as usize;
                for (k, &(x0, x1)) in runs.iter().enumerate() {
                    if edge_y || x0 == 0 || x1 as usize == wu {
                        touches_border[base + k] = 1;
                    }
                }
            }

            // Barrido dos-punteros entre filas adyacentes (4-conectado: [px0, px1) ∩ [cx0, cx1) ≠ ∅)
            for y in 1..hu {
                let prev = &row_runs[y - 1];
                let curr = &row_runs[y];
                if prev.is_empty() || curr.is_empty() {
                    continue;
                }
                let p_base = row_offsets[y - 1];
                let c_base = row_offsets[y];
                let (mut i, mut j) = (0usize, 0usize);
                while i < prev.len() && j < curr.len() {
                    let (px0, px1) = prev[i];
                    let (cx0, cx1) = curr[j];
                    if px0 < cx1 && cx0 < px1 {
                        let ra = uf_find(&mut parent, p_base + i as u32);
                        let rb = uf_find(&mut parent, c_base + j as u32);
                        if ra != rb {
                            parent[rb as usize] = ra;
                            touches_border[ra as usize] |= touches_border[rb as usize];
                        }
                    }
                    if px1 <= cx1 {
                        i += 1;
                    } else {
                        j += 1;
                    }
                }
            }

            let mut is_bg_run = vec![0u8; n_runs];
            for (id, flag) in is_bg_run.iter_mut().enumerate() {
                let r = uf_find(&mut parent, id as u32) as usize;
                *flag = touches_border[r];
            }

            out.as_mut()
                .par_chunks_exact_mut(row_bytes)
                .enumerate()
                .for_each(|(y, row)| {
                    let base = row_offsets[y] as usize;
                    for (k, &(x0, x1)) in row_runs[y].iter().enumerate() {
                        if is_bg_run[base + k] != 0 {
                            row[(x0 as usize) * 4..(x1 as usize) * 4].fill(0);
                        }
                    }
                });
        }
    }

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
    let row_bytes = wu * 4;

    // Hot path (`01_sprite_2048_bg_removal`): componentes 8-conectados mediante runs horizontales
    // paralelos + Union-Find. Sustituye el DFS de 16M accesos aleatorios sobre 20 MB por ~3K runs.
    let row_runs: Vec<(Vec<(u32, u32)>, usize)> = image
        .as_raw()
        .par_chunks_exact(row_bytes)
        .map(|row| {
            let mut runs = Vec::new();
            let mut fg = 0usize;
            let mut in_run = false;
            let mut start = 0u32;
            for (x, px) in row.as_chunks::<4>().0.iter().enumerate() {
                if px[3] > 0 {
                    fg += 1;
                    if !in_run {
                        start = x as u32;
                        in_run = true;
                    }
                } else if in_run {
                    runs.push((start, x as u32));
                    in_run = false;
                }
            }
            if in_run {
                runs.push((start, wu as u32));
            }
            (runs, fg)
        })
        .collect();

    let total_fg: usize = row_runs.iter().map(|(_, fg)| *fg).sum();
    if total_fg == 0 {
        return;
    }

    let speck_limit = ((total_fg as f64 * 0.00015) as usize).clamp(4, 12);

    let mut row_offsets = Vec::with_capacity(hu);
    let mut total_runs = 0u32;
    for (runs, _) in &row_runs {
        row_offsets.push(total_runs);
        total_runs += runs.len() as u32;
    }
    if total_runs == 0 {
        return;
    }

    let n_runs = total_runs as usize;
    let mut parent: Vec<u32> = (0..total_runs).collect();
    let mut comp_size = vec![0usize; n_runs];
    for (y, (runs, _)) in row_runs.iter().enumerate() {
        let base = row_offsets[y] as usize;
        for (k, &(x0, x1)) in runs.iter().enumerate() {
            comp_size[base + k] = (x1 - x0) as usize;
        }
    }

    // Barrido dos-punteros 8-conectado: intervalos [px0, px1) y [cx0, cx1) se tocan en 8-vecindad
    // si y solo si `px0 <= cx1 && cx0 <= px1` (incluye contacto diagonal en los extremos).
    for y in 1..hu {
        let prev = &row_runs[y - 1].0;
        let curr = &row_runs[y].0;
        if prev.is_empty() || curr.is_empty() {
            continue;
        }
        let p_base = row_offsets[y - 1];
        let c_base = row_offsets[y];
        let (mut i, mut j) = (0usize, 0usize);
        while i < prev.len() && j < curr.len() {
            let (px0, px1) = prev[i];
            let (cx0, cx1) = curr[j];
            if px0 <= cx1 && cx0 <= px1 {
                let ra = uf_find(&mut parent, p_base + i as u32);
                let rb = uf_find(&mut parent, c_base + j as u32);
                if ra != rb {
                    parent[rb as usize] = ra;
                    comp_size[ra as usize] += comp_size[rb as usize];
                }
            }
            if px1 <= cx1 {
                i += 1;
            } else {
                j += 1;
            }
        }
    }

    let mut largest = 0usize;
    let mut any_speck = false;
    for id in 0..n_runs {
        if parent[id] == id as u32 {
            let sz = comp_size[id];
            if sz > largest {
                largest = sz;
            }
            if sz <= speck_limit {
                any_speck = true;
            }
        }
    }

    if largest < speck_limit * 50 || !any_speck {
        return;
    }

    let mut is_speck_run = vec![0u8; n_runs];
    for (id, flag) in is_speck_run.iter_mut().enumerate() {
        let r = uf_find(&mut parent, id as u32) as usize;
        if comp_size[r] <= speck_limit {
            *flag = 1;
        }
    }

    let raw_mut = image.as_mut();
    for (y, (runs, _)) in row_runs.iter().enumerate() {
        let base = row_offsets[y] as usize;
        let row_off = y * row_bytes;
        for (k, &(x0, x1)) in runs.iter().enumerate() {
            if is_speck_run[base + k] != 0 {
                raw_mut[row_off + (x0 as usize) * 4..row_off + (x1 as usize) * 4].fill(0);
            }
        }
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

    // Hot path (`01_sprite_2048_bg_removal`):
    // - Lee directo de `image.as_raw()` y difiere escrituras en `Vec<(usize, [u8; 4])>` (~40 KB)
    //   evitando clonar un snapshot completo de 16 MB.
    // - En pasadas > 0 actualiza la frontera incrementalmente solo desde vecinos 8-conectados de
    //   píxeles recién borrados, evitando re-escanear los 4.19M píxeles.
    let mut is_border = vec![0u8; total];
    let mut border_coords: Vec<(u32, u32)> = {
        let raw = image.as_raw();
        is_border
            .par_chunks_exact_mut(wu)
            .enumerate()
            .fold(Vec::new, |mut acc, (y, row_flags)| {
                let y0 = y.saturating_sub(1);
                let y1 = (y + 1).min(hu - 1);
                let row_off = y * wu;
                for (x, flag) in row_flags.iter_mut().enumerate() {
                    let idx = row_off + x;
                    if raw[idx * 4 + 3] == 0 {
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
                            if raw[(nrow + nx) * 4 + 3] == 0 {
                                *flag = 1;
                                acc.push((x as u32, y as u32));
                                break 'outer;
                            }
                        }
                    }
                }
                acc
            })
            .reduce(Vec::new, |mut a, mut b| {
                a.append(&mut b);
                a
            })
    };

    let num_passes = passes.max(1);
    for pass_idx in 0..num_passes {
        if border_coords.is_empty() {
            break;
        }

        let updates: Vec<(usize, u32, u32, [u8; 4])> = {
            let raw = image.as_raw();
            border_coords
                .par_iter()
                .filter_map(|&(xu, yu)| {
                    let x = xu as usize;
                    let y = yu as usize;
                    let idx = y * wu + x;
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
                            if raw[nidx * 4 + 3] > 0 && is_border[nidx] == 0 {
                                let noff = nidx * 4;
                                sum[0] += raw[noff] as f32;
                                sum[1] += raw[noff + 1] as f32;
                                sum[2] += raw[noff + 2] as f32;
                                cnt += 1.0;
                            }
                        }
                    }
                    if cnt == 0.0 {
                        return None;
                    }

                    let off = idx * 4;
                    let c = [sum[0] / cnt, sum[1] / cnt, sum[2] / cnt];
                    let p = [raw[off] as f32, raw[off + 1] as f32, raw[off + 2] as f32];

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
                        Some((idx, xu, yu, [0, 0, 0, 0]))
                    } else if near_bg || (is_blend && (0.15..0.78).contains(&t)) {
                        Some((
                            idx,
                            xu,
                            yu,
                            [
                                c[0].round().clamp(0.0, 255.0) as u8,
                                c[1].round().clamp(0.0, 255.0) as u8,
                                c[2].round().clamp(0.0, 255.0) as u8,
                                raw[off + 3],
                            ],
                        ))
                    } else {
                        None
                    }
                })
                .collect()
        };

        if updates.is_empty() {
            break;
        }

        let raw_mut = image.as_mut();
        let mut newly_erased: Vec<(u32, u32)> = Vec::new();
        for &(idx, xu, yu, px) in &updates {
            let off = idx * 4;
            raw_mut[off..off + 4].copy_from_slice(&px);
            if px[3] == 0 {
                is_border[idx] = 0;
                newly_erased.push((xu, yu));
            }
        }

        if pass_idx + 1 < num_passes {
            // Mantener frontera superviviente y expandir solo alrededor de píxeles recién borrados
            let raw_now = image.as_raw();
            border_coords.retain(|&(xu, yu)| is_border[yu as usize * wu + xu as usize] != 0);
            for (xu, yu) in newly_erased {
                let x = xu as usize;
                let y = yu as usize;
                let x0 = x.saturating_sub(1);
                let x1 = (x + 1).min(wu - 1);
                let y0 = y.saturating_sub(1);
                let y1 = (y + 1).min(hu - 1);
                for ny in y0..=y1 {
                    let nrow = ny * wu;
                    for nx in x0..=x1 {
                        let nidx = nrow + nx;
                        if is_border[nidx] == 0 && raw_now[nidx * 4 + 3] > 0 {
                            is_border[nidx] = 1;
                            border_coords.push((nx as u32, ny as u32));
                        }
                    }
                }
            }
        }
    }
}

fn erode_alpha(image: &mut RgbaImage, iterations: u32) {
    let (w, h) = image.dimensions();
    let wu = w as usize;
    let hu = h as usize;
    let total = wu * hu;
    if total == 0 {
        return;
    }

    // Hot path (`01_sprite_2048_bg_removal`): solo canal alfa (4 MB vs 16 MB) y pasada paralela con rayon
    let mut alpha_snap = vec![0u8; total];
    let row_bytes = wu * 4;

    for _ in 0..iterations {
        {
            let raw = image.as_raw();
            alpha_snap
                .par_iter_mut()
                .zip(raw.par_chunks_exact(4))
                .for_each(|(a, px)| {
                    *a = px[3];
                });
        }
        image
            .as_mut()
            .par_chunks_exact_mut(row_bytes)
            .enumerate()
            .for_each(|(y, out_row)| {
                let row_off = y * wu;
                let edge_y = y == 0 || y + 1 == hu;
                for (x, px) in out_row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let idx = row_off + x;
                    if alpha_snap[idx] == 0 {
                        continue;
                    }
                    let touches_bg = edge_y
                        || x == 0
                        || x + 1 == wu
                        || alpha_snap[idx - 1] == 0
                        || alpha_snap[idx + 1] == 0
                        || alpha_snap[idx - wu] == 0
                        || alpha_snap[idx + wu] == 0;
                    if touches_bg {
                        *px = [0, 0, 0, 0];
                    }
                }
            });
    }
}
