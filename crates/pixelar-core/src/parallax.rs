//! Separación de paisajes 2D en capas Parallax (2–4 bandas de profundidad) listas para Unity 6.

use image::RgbaImage;
use std::path::Path;

/// Devuelve las velocidades parallax recomendadas (de fondo a primer plano) para `layer_count` capas.
pub fn default_parallax_speeds(layer_count: usize) -> Vec<f32> {
    match layer_count {
        2 => vec![0.20, 0.85],
        4 => vec![0.10, 0.35, 0.65, 1.00],
        _ => vec![0.15, 0.45, 0.90],
    }
}

/// Etiquetas legibles por capa según la cantidad de bandas.
pub fn default_layer_labels(layer_count: usize) -> Vec<&'static str> {
    match layer_count {
        2 => vec!["Capa 0 — Fondo / Cielo", "Capa 1 — Primer plano"],
        4 => vec![
            "Capa 0 — Cielo",
            "Capa 1 — Fondo lejano",
            "Capa 2 — Plano medio",
            "Capa 3 — Primer plano",
        ],
        _ => vec![
            "Capa 0 — Cielo",
            "Capa 1 — Plano medio",
            "Capa 2 — Primer plano",
        ],
    }
}

/// Divide un paisaje RGBA en `N` capas (2..=4) del mismo tamaño `(w, h)`.
///
/// - **Capa 0 (cielo/fondo)**: permanece 100% opaca rellenando hacia abajo para evitar huecos
///   transparentes cuando las capas frontales se desplazan en Unity.
/// - **Capas 1..N-1**: transparentes por encima de su línea de horizonte y opacas por debajo
///   (con solapamiento de 2 px bajo la siguiente capa para evitar costuras de 1 px).
pub fn split_parallax_layers(
    image: &RgbaImage,
    split_ratios: &[f32],
    wave_amplitude: u32,
) -> Vec<RgbaImage> {
    let (w, h) = image.dimensions();
    if w == 0 || h == 0 {
        return Vec::new();
    }

    let mut cuts: Vec<f32> = split_ratios
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(0.05, 0.95))
        .collect();
    cuts.sort_by(|a, b| a.total_cmp(b));
    if cuts.is_empty() {
        cuts.push(0.5);
    }
    cuts.truncate(3); // máximo 4 capas (3 cortes)

    let layer_count = cuts.len() + 1;
    let wu = w as usize;
    let hu = h as usize;
    let raw = image.as_raw();
    let amp = (wave_amplitude.min(12)) as f32;

    // Precalcular fila de corte Y por columna X para cada horizonte
    let mut cut_ys: Vec<Vec<usize>> = Vec::with_capacity(cuts.len());
    for (ci, &ratio) in cuts.iter().enumerate() {
        let base_y = (ratio * hu as f32).round();
        let phase = (ci as f32) * 1.7;
        let mut ys = Vec::with_capacity(wu);
        for x in 0..wu {
            let wave = if amp > 0.0 {
                let t = (x as f32 / wu.max(1) as f32) * std::f32::consts::TAU * 2.0 + phase;
                (t.sin() * amp).round()
            } else {
                0.0
            };
            let y = (base_y + wave).clamp(1.0, (hu.saturating_sub(1)) as f32) as usize;
            ys.push(y);
        }
        cut_ys.push(ys);
    }

    let mut layers = Vec::with_capacity(layer_count);

    // Capa 0: cielo/fondo — opaca en su banda y extendida hacia abajo sin huecos
    let mut sky = RgbaImage::new(w, h);
    {
        let dst = sky.as_mut();
        let first_cut = &cut_ys[0];
        for (x, &fc) in first_cut.iter().enumerate().take(wu) {
            let cut_y = fc.min(hu - 1);
            let sample_y = cut_y.saturating_sub(1);
            let sample_off = (sample_y * wu + x) * 4;
            let fill = [raw[sample_off], raw[sample_off + 1], raw[sample_off + 2], 255];

            for y in 0..hu {
                let off = (y * wu + x) * 4;
                if y <= (cut_y + 2).min(hu - 1) {
                    dst[off] = raw[off];
                    dst[off + 1] = raw[off + 1];
                    dst[off + 2] = raw[off + 2];
                    dst[off + 3] = 255;
                } else {
                    dst[off..off + 4].copy_from_slice(&fill);
                }
            }
        }
    }
    layers.push(sky);

    // Capas 1..layer_count-1: transparentes arriba del horizonte, opacas en su banda (+2 px overlap inferior)
    for li in 1..layer_count {
        let mut layer = RgbaImage::new(w, h);
        let dst = layer.as_mut();
        let top_cut = &cut_ys[li - 1];
        let bot_cut = cut_ys.get(li);

        for x in 0..wu {
            let y_start = top_cut[x];
            let y_end = match bot_cut {
                Some(bc) => (bc[x] + 2).min(hu),
                None => hu,
            };
            for y in y_start..y_end {
                let off = (y * wu + x) * 4;
                dst[off] = raw[off];
                dst[off + 1] = raw[off + 1];
                dst[off + 2] = raw[off + 2];
                dst[off + 3] = 255;
            }
        }
        layers.push(layer);
    }

    layers
}

/// Genera nombre de archivo por capa compatible con `PixelArtImporter.cs` (`bg_..._layer0[_tile].png`).
pub fn build_parallax_layer_filename(
    base_unity_filename: &str,
    layer_idx: usize,
    tileable_x: bool,
) -> String {
    let stem = Path::new(base_unity_filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("bg_landscape");
    let clean_stem = stem.strip_suffix("_tile").unwrap_or(stem);
    let tile_suffix = if tileable_x { "_tile" } else { "" };
    format!("{clean_stem}_layer{layer_idx}{tile_suffix}.png")
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn split_parallax_layers_produces_valid_dimensions_and_sky_opaque() {
        let mut img = RgbaImage::from_pixel(64, 36, Rgba([50, 120, 220, 255]));
        for y in 18..36 {
            for x in 0..64 {
                img.put_pixel(x, y, Rgba([30, 140, 60, 255]));
            }
        }

        let layers = split_parallax_layers(&img, &[0.35, 0.70], 2);
        assert_eq!(layers.len(), 3);
        for l in &layers {
            assert_eq!(l.dimensions(), (64, 36));
        }
        // Layer 0 (sky) is 100% opaque everywhere
        assert!(layers[0].as_raw().as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        // Layer 2 (foreground) is transparent at top row and opaque at bottom row
        assert_eq!(layers[2].get_pixel(32, 0)[3], 0);
        assert_eq!(layers[2].get_pixel(32, 35)[3], 255);
    }

    #[test]
    fn build_parallax_layer_filename_matches_unity_convention() {
        assert_eq!(
            build_parallax_layer_filename("bg_forest_320x180.png", 0, false),
            "bg_forest_320x180_layer0.png"
        );
        assert_eq!(
            build_parallax_layer_filename("bg_forest_320x180_tile.png", 2, true),
            "bg_forest_320x180_layer2_tile.png"
        );
    }
}
