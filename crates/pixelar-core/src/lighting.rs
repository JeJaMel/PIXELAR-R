//! Generación determinista de Normal Maps (espacio tangente OpenGL / Unity Y+) y
//! Emission Masks (`_n.png` / `_e.png`) para iluminación 2D en Unity 6 URP.
//!
//! Diseño orientado a Pixel Art profesional:
//! - **Volumen de silueta (Bevel)**: transformada de distancia Chamfer en 2 pasadas ($O(W \cdot H)$,
//!   un único buffer `Vec<f32>`) con perfil hemisférico suave desde el borde transparente.
//! - **Relieve interno (Detail)**: gradiente Sobel 3×3 sobre luminancia perceptual, aislando bordes
//!   transparentes para no interferir con el bisel de silueta.
//! - **Cuantización angular opcional**: discretiza las normales para conservar estética retro sin
//!   aspecto plástico.
//! - **Fondo neutro `[128, 128, 255, 255]`**: estándar de la industria en zonas transparentes para
//!   evitar artefactos de compresión/swizzling DXT5nm/BC5 en el importador `NormalMap` de Unity.

use image::RgbaImage;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Configuración de generación de mapas secundarios para iluminación 2D URP.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LightingConfig {
    /// Exportar automáticamente `*_n.png` junto al sprite o sprite sheet.
    pub export_normal: bool,
    /// Intensidad del volumen 3D desde la silueta (`0.0..=3.0`).
    pub bevel_strength: f32,
    /// Radio en píxeles del bisel interior desde el contorno (`1..=24`).
    pub bevel_radius: u32,
    /// Intensidad del relieve interno por diferencias de luminancia (`0.0..=3.0`).
    pub detail_strength: f32,
    /// Pasos de cuantización por componente (`0` = continuo suave, `3..=12` = bandas pixel-art).
    pub quantize_steps: u8,
    /// Envolver horizontalmente gradientes X (para fondos `*_tile.png` sin costura de iluminación).
    pub tileable_x: bool,

    /// Exportar automáticamente `*_e.png` junto al sprite o sprite sheet.
    pub export_emission: bool,
    /// Lista de colores RGB seleccionados como emisivos.
    pub emissive_colors: Vec<[u8; 3]>,
    /// Tolerancia euclidiana RGB para capturar tonos cercanos (`0..=80`).
    pub emission_tolerance: u32,
    /// Intensidad multiplicadora de la máscara emisiva (`0..=100` %).
    pub emission_intensity: u8,
}

impl Default for LightingConfig {
    fn default() -> Self {
        Self {
            export_normal: false,
            bevel_strength: 1.15,
            bevel_radius: 5,
            detail_strength: 0.85,
            quantize_steps: 0,
            tileable_x: false,
            export_emission: false,
            emissive_colors: Vec::new(),
            emission_tolerance: 10,
            emission_intensity: 100,
        }
    }
}

enum BevelField {
    None,
    /// Imagen 100% opaca (ej. paisaje): altura constante `1.0` dentro del lienzo y `0.0` fuera,
    /// evitando alocar ni leer un buffer de `W*H` floats.
    UniformOne,
    Map(Vec<f32>),
}

/// Transformada de distancia Chamfer (3-4) en 2 pasadas hacia el píxel transparente más cercano.
///
/// Si la imagen es 100% opaca (ej. modo Paisaje/Fondo), devuelve `BevelField::UniformOne` sin
/// alocar buffer, produciendo gradiente interior nulo para no curvar artificialmente los bordes.
fn compute_silhouette_bevel_height(raw: &[u8], w: usize, h: usize, radius: u32) -> BevelField {
    let total = w * h;
    if total == 0 {
        return BevelField::None;
    }

    let has_transparency = raw.as_chunks::<4>().0.iter().any(|px| px[3] == 0);
    if !has_transparency {
        return BevelField::UniformOne;
    }

    let mut dist = vec![0.0f32; total];
    let inf = (w + h + 4) as f32;
    for y in 0..h {
        let row_off = y * w;
        for x in 0..w {
            let idx = row_off + x;
            if raw[idx * 4 + 3] > 0 {
                // Los bordes exteriores del lienzo de un sprite cuentan como frontera de silueta
                if x == 0 || y == 0 || x + 1 == w || y + 1 == h {
                    dist[idx] = 1.0;
                } else {
                    dist[idx] = inf;
                }
            }
        }
    }

    const ORTHO: f32 = 1.0;
    const DIAG: f32 = std::f32::consts::SQRT_2;

    // Pasada 1: arriba-izquierda -> abajo-derecha
    for y in 0..h {
        let row_off = y * w;
        for x in 0..w {
            let idx = row_off + x;
            let mut d = dist[idx];
            if d == 0.0 {
                continue;
            }
            if x > 0 {
                d = d.min(dist[idx - 1] + ORTHO);
            }
            if y > 0 {
                let prev_row = idx - w;
                d = d.min(dist[prev_row] + ORTHO);
                if x > 0 {
                    d = d.min(dist[prev_row - 1] + DIAG);
                }
                if x + 1 < w {
                    d = d.min(dist[prev_row + 1] + DIAG);
                }
            }
            dist[idx] = d;
        }
    }

    // Pasada 2: abajo-derecha -> arriba-izquierda
    for y in (0..h).rev() {
        let row_off = y * w;
        for x in (0..w).rev() {
            let idx = row_off + x;
            let mut d = dist[idx];
            if d == 0.0 {
                continue;
            }
            if x + 1 < w {
                d = d.min(dist[idx + 1] + ORTHO);
            }
            if y + 1 < h {
                let next_row = idx + w;
                d = d.min(dist[next_row] + ORTHO);
                if x + 1 < w {
                    d = d.min(dist[next_row + 1] + DIAG);
                }
                if x > 0 {
                    d = d.min(dist[next_row - 1] + DIAG);
                }
            }
            dist[idx] = d;
        }
    }

    // Mapear distancia a perfil de domo hemisférico suave: sqrt(1 - (1 - t)^2)
    let inv_rad = 1.0 / (radius.clamp(1, 32) as f32);
    dist.par_iter_mut().for_each(|d| {
        if *d > 0.0 {
            let t = (*d * inv_rad).clamp(0.0, 1.0);
            let one_minus = 1.0 - t;
            *d = (1.0 - one_minus * one_minus).max(0.0).sqrt();
        }
    });

    BevelField::Map(dist)
}

#[inline]
fn quantize_unit_component(v: f32, steps: u8) -> f32 {
    if steps < 2 {
        return v;
    }
    let s = steps as f32;
    (v * s).round() / s
}

/// Genera un Normal Map RGBA en espacio tangente Unity/OpenGL (`R = +X`, `G = +Y arriba`, `B = +Z`).
pub fn generate_normal_map(image: &RgbaImage, cfg: &LightingConfig) -> RgbaImage {
    let (w, h) = image.dimensions();
    let mut out = RgbaImage::new(w, h);
    if w == 0 || h == 0 {
        return out;
    }

    let wu = w as usize;
    let hu = h as usize;
    let total = wu * hu;
    let raw = image.as_raw();

    let bevel_strength = cfg.bevel_strength.clamp(0.0, 4.0);
    let detail_strength = cfg.detail_strength.clamp(0.0, 4.0);
    let quant_steps = cfg.quantize_steps;
    let wrap_x = cfg.tileable_x && wu > 1;

    let bevel_h = if bevel_strength > 0.0 {
        compute_silhouette_bevel_height(raw, wu, hu, cfg.bevel_radius)
    } else {
        BevelField::None
    };

    // Hot path (`08_lighting_normal_and_emission_640x360`): luminancia en paralelo con centinela
    // `-1.0` para transparentes, evitando leer `raw[nidx*4+3]` 8 veces por píxel en el Sobel.
    let mut luma = vec![-1.0f32; total];
    if detail_strength > 0.0 {
        const KR: f32 = 0.299 / 255.0;
        const KG: f32 = 0.587 / 255.0;
        const KB: f32 = 0.114 / 255.0;
        luma.par_iter_mut()
            .zip(raw.par_chunks_exact(4))
            .for_each(|(dst, px)| {
                if px[3] > 0 {
                    *dst = KR * px[0] as f32 + KG * px[1] as f32 + KB * px[2] as f32;
                }
            });
    }

    let row_bytes = wu * 4;
    out.as_mut()
        .par_chunks_exact_mut(row_bytes)
        .enumerate()
        .for_each(|(y, out_row)| {
            let ym1 = y.saturating_sub(1);
            let yp1 = (y + 1).min(hu - 1);
            let top_oob = y == 0;
            let bot_oob = y + 1 == hu;

            for x in 0..wu {
                let idx = y * wu + x;
                let dst = x * 4;

                if raw[idx * 4 + 3] == 0 {
                    // Normal neutra plana [128, 128, 255, 255]
                    out_row[dst] = 128;
                    out_row[dst + 1] = 128;
                    out_row[dst + 2] = 255;
                    out_row[dst + 3] = 255;
                    continue;
                }

                let xm1 = if x > 0 {
                    x - 1
                } else if wrap_x {
                    wu - 1
                } else {
                    0
                };
                let xp1 = if x + 1 < wu {
                    x + 1
                } else if wrap_x {
                    0
                } else {
                    wu - 1
                };

                let i_tl = ym1 * wu + xm1;
                let i_tc = ym1 * wu + x;
                let i_tr = ym1 * wu + xp1;
                let i_ml = y * wu + xm1;
                let i_mr = y * wu + xp1;
                let i_bl = yp1 * wu + xm1;
                let i_bc = yp1 * wu + x;
                let i_br = yp1 * wu + xp1;

                let left_oob = x == 0 && !wrap_x;
                let right_oob = x + 1 == wu && !wrap_x;

                let mut gx = 0.0f32;
                let mut gy = 0.0f32;

                // 1) Gradiente Sobel del volumen de silueta (trata fuera del lienzo como 0.0)
                match &bevel_h {
                    BevelField::None => {}
                    BevelField::UniformOne => {
                        if left_oob || right_oob || top_oob || bot_oob {
                            let b_sample = |nx_oob: bool, ny_oob: bool| -> f32 {
                                if nx_oob || ny_oob { 0.0 } else { 1.0 }
                            };
                            let b_tl = b_sample(left_oob, top_oob);
                            let b_tc = b_sample(false, top_oob);
                            let b_tr = b_sample(right_oob, top_oob);
                            let b_ml = b_sample(left_oob, false);
                            let b_mr = b_sample(right_oob, false);
                            let b_bl = b_sample(left_oob, bot_oob);
                            let b_bc = b_sample(false, bot_oob);
                            let b_br = b_sample(right_oob, bot_oob);

                            let bgx = ((b_tr + 2.0 * b_mr + b_br) - (b_tl + 2.0 * b_ml + b_bl)) * 0.25;
                            let bgy = ((b_bl + 2.0 * b_bc + b_br) - (b_tl + 2.0 * b_tc + b_tr)) * 0.25;
                            gx += bgx * bevel_strength;
                            gy += bgy * bevel_strength;
                        }
                    }
                    BevelField::Map(map) => {
                        let b_sample = |nx_oob: bool, ny_oob: bool, nidx: usize| -> f32 {
                            if nx_oob || ny_oob { 0.0 } else { map[nidx] }
                        };
                        let b_tl = b_sample(left_oob, top_oob, i_tl);
                        let b_tc = b_sample(false, top_oob, i_tc);
                        let b_tr = b_sample(right_oob, top_oob, i_tr);
                        let b_ml = b_sample(left_oob, false, i_ml);
                        let b_mr = b_sample(right_oob, false, i_mr);
                        let b_bl = b_sample(left_oob, bot_oob, i_bl);
                        let b_bc = b_sample(false, bot_oob, i_bc);
                        let b_br = b_sample(right_oob, bot_oob, i_br);

                        let bgx = ((b_tr + 2.0 * b_mr + b_br) - (b_tl + 2.0 * b_ml + b_bl)) * 0.25;
                        let bgy = ((b_bl + 2.0 * b_bc + b_br) - (b_tl + 2.0 * b_tc + b_tr)) * 0.25;
                        gx += bgx * bevel_strength;
                        gy += bgy * bevel_strength;
                    }
                }

                // 2) Gradiente Sobel de luminancia interna (fija vecinos transparentes a center_luma)
                if detail_strength > 0.0 {
                    let center_l = luma[idx];
                    let l_sample = |nx_oob: bool, ny_oob: bool, nidx: usize| -> f32 {
                        if nx_oob || ny_oob {
                            center_l
                        } else {
                            let v = luma[nidx];
                            if v < 0.0 { center_l } else { v }
                        }
                    };
                    let l_tl = l_sample(left_oob, top_oob, i_tl);
                    let l_tc = l_sample(false, top_oob, i_tc);
                    let l_tr = l_sample(right_oob, top_oob, i_tr);
                    let l_ml = l_sample(left_oob, false, i_ml);
                    let l_mr = l_sample(right_oob, false, i_mr);
                    let l_bl = l_sample(left_oob, bot_oob, i_bl);
                    let l_bc = l_sample(false, bot_oob, i_bc);
                    let l_br = l_sample(right_oob, bot_oob, i_br);

                    let lgx = ((l_tr + 2.0 * l_mr + l_br) - (l_tl + 2.0 * l_ml + l_bl)) * 0.5;
                    let lgy = ((l_bl + 2.0 * l_bc + l_br) - (l_tl + 2.0 * l_tc + l_tr)) * 0.5;
                    gx += lgx * detail_strength;
                    gy += lgy * detail_strength;
                }

                // Convención OpenGL / Unity Y+:
                // - Si la altura sube hacia la derecha (gx > 0), la ladera mira a la izquierda (nx < 0).
                // - Si la altura sube hacia abajo en imagen (gy > 0), la ladera mira hacia arriba en mundo (+Y, ny > 0).
                let mut nx = -gx;
                let mut ny = gy;
                let mut nz = 1.0f32;
                let inv_len = 1.0 / (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6);
                nx *= inv_len;
                ny *= inv_len;
                nz *= inv_len;

                if quant_steps >= 2 {
                    nx = quantize_unit_component(nx, quant_steps);
                    ny = quantize_unit_component(ny, quant_steps);
                    let rem = (1.0 - (nx * nx + ny * ny)).max(0.05).sqrt();
                    let qlen = (nx * nx + ny * ny + rem * rem).sqrt();
                    nx /= qlen;
                    ny /= qlen;
                    nz = rem / qlen;
                }

                out_row[dst] = ((nx * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
                out_row[dst + 1] = ((ny * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
                out_row[dst + 2] = ((nz * 0.5 + 0.5) * 255.0).round().clamp(128.0, 255.0) as u8;
                out_row[dst + 3] = 255;
            }
        });

    out
}

/// Genera una Emission Mask RGBA (`*_e.png`): conserva el color escalado por `emission_intensity`
/// en los píxeles opacos que coincidan con `emissive_colors` (dentro de `emission_tolerance`),
/// y negro `[0, 0, 0, 255]` en el resto (compatible con `_EmissionMap` y `_MaskTex` en Unity URP).
pub fn generate_emission_map(image: &RgbaImage, cfg: &LightingConfig) -> RgbaImage {
    let (w, h) = image.dimensions();
    let mut out = RgbaImage::new(w, h);
    if w == 0 || h == 0 {
        return out;
    }

    let tol_sq = (cfg.emission_tolerance as i32) * (cfg.emission_tolerance as i32);
    let gain = (cfg.emission_intensity.min(100) as f32) / 100.0;
    let targets = &cfg.emissive_colors;

    out.as_mut()
        .par_chunks_exact_mut(4)
        .zip(image.as_raw().par_chunks_exact(4))
        .for_each(|(dst, src)| {
            if src[3] == 0 || targets.is_empty() || gain <= 0.0 {
                dst[0] = 0;
                dst[1] = 0;
                dst[2] = 0;
                dst[3] = 255;
                return;
            }

            let r = src[0] as i32;
            let g = src[1] as i32;
            let b = src[2] as i32;
            let matched = targets.iter().any(|c| {
                let dr = r - c[0] as i32;
                let dg = g - c[1] as i32;
                let db = b - c[2] as i32;
                dr * dr + dg * dg + db * db <= tol_sq
            });

            if matched {
                dst[0] = (src[0] as f32 * gain).round().clamp(0.0, 255.0) as u8;
                dst[1] = (src[1] as f32 * gain).round().clamp(0.0, 255.0) as u8;
                dst[2] = (src[2] as f32 * gain).round().clamp(0.0, 255.0) as u8;
                dst[3] = 255;
            } else {
                dst[0] = 0;
                dst[1] = 0;
                dst[2] = 0;
                dst[3] = 255;
            }
        });

    out
}

/// Detecta automáticamente candidatos emisivos de una paleta (colores muy luminosos o saturados cálidos/cian).
pub fn suggest_emissive_colors(palette: &[[u8; 3]], max_picks: usize) -> Vec<[u8; 3]> {
    if palette.is_empty() || max_picks == 0 {
        return Vec::new();
    }

    let mut scored: Vec<(f32, [u8; 3])> = palette
        .iter()
        .copied()
        .filter_map(|c| {
            let r = c[0] as f32 / 255.0;
            let g = c[1] as f32 / 255.0;
            let b = c[2] as f32 / 255.0;
            let max_c = r.max(g).max(b);
            let min_c = r.min(g).min(b);
            let sat = if max_c > 1e-4 {
                (max_c - min_c) / max_c
            } else {
                0.0
            };
            let luma = 0.299 * r + 0.587 * g + 0.114 * b;
            // Requiere brillo alto + saturación (fuego, neón, magia) o brillo extremo
            let score = luma * (0.65 + 0.75 * sat);
            if max_c >= 0.72 && score >= 0.56 {
                Some((score, c))
            } else {
                None
            }
        })
        .collect();

    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    scored.into_iter().take(max_picks).map(|(_, c)| c).collect()
}

/// Construye el nombre del archivo secundario (`*_n.png` o `*_e.png`) a partir del PNG base de Unity.
pub fn build_secondary_map_filename(base_filename: &str, suffix: &str) -> String {
    let stem = Path::new(base_filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("spr_sprite");
    let clean_suffix = suffix.trim_start_matches('_');
    format!("{stem}_{clean_suffix}.png")
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn normal_map_follows_unity_y_up_and_x_right_convention() {
        // Disco opaco centrado en 16x16 sobre fondo transparente
        let mut img = RgbaImage::from_pixel(16, 16, Rgba([0, 0, 0, 0]));
        for y in 3..=12i32 {
            for x in 3..=12i32 {
                let dx = x as f32 - 7.5;
                let dy = y as f32 - 7.5;
                if dx * dx + dy * dy <= 20.0 {
                    img.put_pixel(x as u32, y as u32, Rgba([180, 180, 180, 255]));
                }
            }
        }

        let cfg = LightingConfig {
            bevel_strength: 1.5,
            bevel_radius: 5,
            detail_strength: 0.0,
            quantize_steps: 0,
            ..LightingConfig::default()
        };
        let nmap = generate_normal_map(&img, &cfg);

        // Fondo transparente -> normal neutra [128, 128, 255, 255]
        assert_eq!(nmap.get_pixel(0, 0).0, [128, 128, 255, 255]);

        // Borde izquierdo (x=4, y=7) -> apunta a -X (R < 128)
        assert!(nmap.get_pixel(4, 7)[0] < 118, "left edge R should be < 118");
        // Borde derecho (x=11, y=7) -> apunta a +X (R > 128)
        assert!(nmap.get_pixel(11, 7)[0] > 138, "right edge R should be > 138");
        // Borde superior en imagen (x=7, y=4) -> apunta a +Y arriba en Unity (G > 128)
        assert!(nmap.get_pixel(7, 4)[1] > 138, "top edge G should be > 138");
        // Borde inferior en imagen (x=7, y=11) -> apunta a -Y abajo en Unity (G < 128)
        assert!(nmap.get_pixel(7, 11)[1] < 118, "bottom edge G should be < 118");
    }

    #[test]
    fn emission_map_isolates_selected_colors_only() {
        let mut img = RgbaImage::from_pixel(4, 4, Rgba([30, 40, 60, 255]));
        img.put_pixel(1, 2, Rgba([255, 220, 40, 255]));
        img.put_pixel(0, 0, Rgba([0, 0, 0, 0]));

        let cfg = LightingConfig {
            export_emission: true,
            emissive_colors: vec![[255, 220, 40]],
            emission_tolerance: 8,
            emission_intensity: 100,
            ..LightingConfig::default()
        };
        let emap = generate_emission_map(&img, &cfg);
        assert_eq!(emap.get_pixel(1, 2).0, [255, 220, 40, 255]);
        assert_eq!(emap.get_pixel(2, 2).0, [0, 0, 0, 255]);
        assert_eq!(emap.get_pixel(0, 0).0, [0, 0, 0, 255]);
    }

    #[test]
    fn secondary_filenames_preserve_unity_stems() {
        assert_eq!(
            build_secondary_map_filename("spr_hero_64x64.png", "n"),
            "spr_hero_64x64_n.png"
        );
        assert_eq!(
            build_secondary_map_filename("spr_knight_walk_sheet_4x1.png", "e"),
            "spr_knight_walk_sheet_4x1_e.png"
        );
        assert_eq!(
            build_secondary_map_filename("bg_forest_320x180_tile.png", "n"),
            "bg_forest_320x180_tile_n.png"
        );
    }
}
