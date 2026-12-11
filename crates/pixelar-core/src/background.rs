//! Remoción de fondo sólido (flood-fill 4-conectado), filtro de motas, despill y erosión.

use image::RgbaImage;
use std::collections::VecDeque;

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

    let mut corner_medians: Vec<[f32; 3]> = Vec::with_capacity(4);
    for (x0, y0, x1, y1) in corner_rects {
        let mut rs = Vec::new();
        let mut gs = Vec::new();
        let mut bs = Vec::new();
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

    let mut best_cluster: Vec<[f32; 3]> = Vec::new();
    for cand in &corner_medians {
        let cluster: Vec<[f32; 3]> = corner_medians
            .iter()
            .copied()
            .filter(|other| {
                let dr = cand[0] - other[0];
                let dg = cand[1] - other[1];
                let db = cand[2] - other[2];
                (dr * dr + dg * dg + db * db).sqrt() <= 35.0
            })
            .collect();
        if cluster.len() > best_cluster.len() {
            best_cluster = cluster;
        }
    }

    let n = best_cluster.len() as f32;
    let avg_r = best_cluster.iter().map(|c| c[0]).sum::<f32>() / n;
    let avg_g = best_cluster.iter().map(|c| c[1]).sum::<f32>() / n;
    let avg_b = best_cluster.iter().map(|c| c[2]).sum::<f32>() / n;
    [
        avg_r.round().clamp(0.0, 255.0) as u8,
        avg_g.round().clamp(0.0, 255.0) as u8,
        avg_b.round().clamp(0.0, 255.0) as u8,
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
    let total = (w * h) as usize;
    let raw = out.as_mut();

    let mut candidates = vec![false; total];
    for i in 0..total {
        let off = i * 4;
        if raw[off + 3] == 0 {
            candidates[i] = true;
            continue;
        }
        let dr = raw[off] as i32 - bg[0] as i32;
        let dg = raw[off + 1] as i32 - bg[1] as i32;
        let db = raw[off + 2] as i32 - bg[2] as i32;
        if dr * dr + dg * dg + db * db <= tol_sq {
            candidates[i] = true;
        }
    }

    let mut bg_mask = vec![false; total];
    if remove_interior_holes {
        bg_mask = candidates;
    } else {
        // BFS 4-conectado desde todo el perímetro (protege colores internos del sprite)
        let mut queue: VecDeque<usize> = VecDeque::with_capacity((w * 2 + h * 2) as usize);
        let wu = w as usize;
        let hu = h as usize;

        for x in 0..wu {
            let top = x;
            if candidates[top] && !bg_mask[top] {
                bg_mask[top] = true;
                queue.push_back(top);
            }
            let bot = (hu - 1) * wu + x;
            if candidates[bot] && !bg_mask[bot] {
                bg_mask[bot] = true;
                queue.push_back(bot);
            }
        }
        for y in 1..hu.saturating_sub(1) {
            let left = y * wu;
            if candidates[left] && !bg_mask[left] {
                bg_mask[left] = true;
                queue.push_back(left);
            }
            let right = y * wu + (wu - 1);
            if candidates[right] && !bg_mask[right] {
                bg_mask[right] = true;
                queue.push_back(right);
            }
        }

        while let Some(idx) = queue.pop_front() {
            let x = idx % wu;
            let y = idx / wu;
            if x > 0 {
                let n = idx - 1;
                if candidates[n] && !bg_mask[n] {
                    bg_mask[n] = true;
                    queue.push_back(n);
                }
            }
            if x + 1 < wu {
                let n = idx + 1;
                if candidates[n] && !bg_mask[n] {
                    bg_mask[n] = true;
                    queue.push_back(n);
                }
            }
            if y > 0 {
                let n = idx - wu;
                if candidates[n] && !bg_mask[n] {
                    bg_mask[n] = true;
                    queue.push_back(n);
                }
            }
            if y + 1 < hu {
                let n = idx + wu;
                if candidates[n] && !bg_mask[n] {
                    bg_mask[n] = true;
                    queue.push_back(n);
                }
            }
        }
    }

    for i in 0..total {
        if bg_mask[i] {
            let off = i * 4;
            raw[off] = 0;
            raw[off + 1] = 0;
            raw[off + 2] = 0;
            raw[off + 3] = 0;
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
    let total = wu * hu;
    let raw = image.as_raw();

    let mut total_fg = 0usize;
    for i in 0..total {
        if raw[i * 4 + 3] > 0 {
            total_fg += 1;
        }
    }
    if total_fg == 0 {
        return;
    }

    let mut visited = vec![false; total];
    let mut components: Vec<Vec<usize>> = Vec::new();
    let mut largest = 0usize;
    let mut queue: VecDeque<usize> = VecDeque::new();

    for start in 0..total {
        if visited[start] || raw[start * 4 + 3] == 0 {
            continue;
        }
        visited[start] = true;
        queue.push_back(start);
        let mut comp = Vec::new();

        while let Some(idx) = queue.pop_front() {
            comp.push(idx);
            let x = (idx % wu) as isize;
            let y = (idx / wu) as isize;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = x + dx;
                    let ny = y + dy;
                    if nx >= 0 && nx < wu as isize && ny >= 0 && ny < hu as isize {
                        let nidx = (ny as usize) * wu + (nx as usize);
                        if !visited[nidx] && raw[nidx * 4 + 3] > 0 {
                            visited[nidx] = true;
                            queue.push_back(nidx);
                        }
                    }
                }
            }
        }
        if comp.len() > largest {
            largest = comp.len();
        }
        components.push(comp);
    }

    let speck_limit = ((total_fg as f64 * 0.00015) as usize).clamp(4, 12);
    if largest < speck_limit * 50 {
        return;
    }

    let raw_mut = image.as_mut();
    for comp in components {
        if comp.len() <= speck_limit {
            for idx in comp {
                let off = idx * 4;
                raw_mut[off] = 0;
                raw_mut[off + 1] = 0;
                raw_mut[off + 2] = 0;
                raw_mut[off + 3] = 0;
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

    for _ in 0..passes.max(1) {
        let snap = image.as_raw().to_vec();
        let mut is_border = vec![false; total];
        let mut has_any_border = false;

        for y in 0..hu {
            for x in 0..wu {
                let idx = y * wu + x;
                if snap[idx * 4 + 3] == 0 {
                    continue;
                }
                'outer: for dy in -1isize..=1 {
                    for dx in -1isize..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let nx = x as isize + dx;
                        let ny = y as isize + dy;
                        if nx >= 0 && nx < wu as isize && ny >= 0 && ny < hu as isize {
                            let nidx = (ny as usize) * wu + (nx as usize);
                            if snap[nidx * 4 + 3] == 0 {
                                is_border[idx] = true;
                                has_any_border = true;
                                break 'outer;
                            }
                        }
                    }
                }
            }
        }

        if !has_any_border {
            break;
        }

        let raw_mut = image.as_mut();
        let mut modified = false;

        for y in 0..hu {
            for x in 0..wu {
                let idx = y * wu + x;
                if !is_border[idx] {
                    continue;
                }

                // Promedio de vecinos interiores (opacos y no fronterizos)
                let mut sum = [0.0f32; 3];
                let mut cnt = 0.0f32;
                for dy in -1isize..=1 {
                    for dx in -1isize..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let nx = x as isize + dx;
                        let ny = y as isize + dy;
                        if nx >= 0 && nx < wu as isize && ny >= 0 && ny < hu as isize {
                            let nidx = (ny as usize) * wu + (nx as usize);
                            if snap[nidx * 4 + 3] > 0 && !is_border[nidx] {
                                sum[0] += snap[nidx * 4] as f32;
                                sum[1] += snap[nidx * 4 + 1] as f32;
                                sum[2] += snap[nidx * 4 + 2] as f32;
                                cnt += 1.0;
                            }
                        }
                    }
                }
                if cnt == 0.0 {
                    continue;
                }

                let c = [sum[0] / cnt, sum[1] / cnt, sum[2] / cnt];
                let p = [
                    snap[idx * 4] as f32,
                    snap[idx * 4 + 1] as f32,
                    snap[idx * 4 + 2] as f32,
                ];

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
                let off = idx * 4;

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

    for _ in 0..iterations {
        let snap = image.as_raw().to_vec();
        let raw_mut = image.as_mut();
        for y in 0..hu {
            for x in 0..wu {
                let idx = y * wu + x;
                if snap[idx * 4 + 3] == 0 {
                    continue;
                }
                let touches_bg = x == 0
                    || y == 0
                    || x + 1 == wu
                    || y + 1 == hu
                    || snap[(idx - 1) * 4 + 3] == 0
                    || snap[(idx + 1) * 4 + 3] == 0
                    || snap[(idx - wu) * 4 + 3] == 0
                    || snap[(idx + wu) * 4 + 3] == 0;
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
