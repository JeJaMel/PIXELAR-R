//! Sistema de Palette Swap por textura indexada + LUT de 1 px (`K×1`) para Unity URP 2D y Godot 4.
//!
//! Convención exacta libre de deriva gamma/UV en GPU:
//! - **Textura indexada (`*_idx.png`)**: almacena el índice entero `0..K-1` en `R=G=B=idx` y el alfa
//!   original en `A` (debe importarse en GPU con `sRGB = false`, `FilterMode = Point`, sin compresión).
//! - **Paleta LUT (`*_lut_<variante>.png`)**: imagen `K×1` px ordenada por luminancia perceptual
//!   Oklab `L` (oscuro → claro), importada con `FilterMode = Point`, `Clamp` y `NPOT = None`.
//! - **Muestreo exacto en shader**: `idx = round(tex.r * 255.0)` y `u = (idx + 0.5) / K`.

use crate::color::{oklab_dist_sq, oklab_to_srgb, srgb_to_oklab};
use image::{Rgba, RgbaImage};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;
use std::path::Path;

/// Variantes artísticas predefinidas generadas en espacio perceptual Oklch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaletteVariant {
    Base,
    Fire,
    Ice,
    Poison,
    Shadow,
    Gold,
    Player2,
}

impl PaletteVariant {
    pub fn suffix(self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::Fire => "fire",
            Self::Ice => "ice",
            Self::Poison => "poison",
            Self::Shadow => "shadow",
            Self::Gold => "gold",
            Self::Player2 => "p2",
        }
    }

    pub fn all_swaps() -> &'static [PaletteVariant] {
        &[
            Self::Fire,
            Self::Ice,
            Self::Poison,
            Self::Shadow,
            Self::Gold,
            Self::Player2,
        ]
    }
}

/// Resultado de indexar un sprite o sprite sheet a textura indexada + paleta base ordenada por Oklab `L`.
#[derive(Debug, Clone)]
pub struct IndexedSprite {
    pub indexed: RgbaImage,
    pub palette: Vec<[u8; 3]>,
}

#[inline]
fn pack_rgb(r: u8, g: u8, b: u8) -> u32 {
    ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

#[inline]
fn unpack_rgb(k: u32) -> [u8; 3] {
    [((k >> 16) & 0xFF) as u8, ((k >> 8) & 0xFF) as u8, (k & 0xFF) as u8]
}

/// Extrae colores únicos opacos sin degradación cuadrática $O(N \cdot U)$:
/// - Fast path en caché L1 (`Vec<u32>`) hasta 64 colores únicos (99% de sprites/paisajes cuantizados).
/// - Si supera 64 colores, recolecta claves empaquetadas + `sort_unstable` + `dedup` en $O(N \log N)$.
///
/// Devuelve `(primeros max_return ordenados, total_unicos)`.
pub fn extract_unique_rgb_colors(image: &RgbaImage, max_return: usize) -> (Vec<[u8; 3]>, usize) {
    let pixels = image.as_raw().as_chunks::<4>().0;
    let mut small: Vec<u32> = Vec::with_capacity(65);
    let mut overflow_idx: Option<usize> = None;

    for (i, px) in pixels.iter().enumerate() {
        if px[3] > 0 {
            let k = pack_rgb(px[0], px[1], px[2]);
            if !small.contains(&k) {
                if small.len() >= 64 {
                    overflow_idx = Some(i);
                    break;
                }
                small.push(k);
            }
        }
    }

    let all_keys = if let Some(start_i) = overflow_idx {
        // Hot path (benchmark `09_palette_swap_encode_unquantized_640x360`): evita O(N * U)
        let mut keys = Vec::with_capacity(pixels.len() - start_i + small.len());
        keys.extend_from_slice(&small);
        for px in &pixels[start_i..] {
            if px[3] > 0 {
                keys.push(pack_rgb(px[0], px[1], px[2]));
            }
        }
        keys.sort_unstable();
        keys.dedup();
        keys
    } else {
        small.sort_unstable();
        small
    };

    let total = all_keys.len();
    let take_n = if max_return == 0 { total } else { total.min(max_return) };
    let colors = all_keys.into_iter().take(take_n).map(unpack_rgb).collect();
    (colors, total)
}

/// Extrae hasta 256 colores únicos opacos ordenados por luminancia perceptual Oklab (`L`)
/// y codifica cada píxel opaco como `[idx, idx, idx, alpha]`.
///
/// Si la imagen contiene más de 256 colores únicos, mapea al color más cercano en Oklab dentro
/// de los 256 representantes para garantizar que el índice siempre cabe en `u8`.
pub fn encode_indexed_sprite(image: &RgbaImage) -> IndexedSprite {
    let (w, h) = image.dimensions();
    let (unique, _) = extract_unique_rgb_colors(image, 0);

    if unique.is_empty() {
        return IndexedSprite {
            indexed: RgbaImage::new(w, h),
            palette: vec![[0, 0, 0]],
        };
    }

    // Si excede 256 colores, cuantizar a 256 en Oklab para no desbordar índice u8
    let mut palette = if unique.len() > 256 {
        crate::pixelize::build_median_cut_palette(&unique, 256)
    } else {
        unique
    };

    // Ordenar LUT por luminancia perceptual Oklab (oscuro -> claro) para inspección artística limpia
    palette.sort_by(|&a, &b| {
        let la = srgb_to_oklab(a);
        let lb = srgb_to_oklab(b);
        la[0]
            .total_cmp(&lb[0])
            .then_with(|| la[1].total_cmp(&lb[1]))
            .then_with(|| la[2].total_cmp(&lb[2]))
            .then_with(|| a.cmp(&b))
    });

    let pal_oklab: Vec<[f32; 3]> = palette.iter().copied().map(srgb_to_oklab).collect();
    let mut pal_lookup: Vec<(u32, u8)> = palette
        .iter()
        .enumerate()
        .map(|(i, c)| (pack_rgb(c[0], c[1], c[2]), i as u8))
        .collect();
    pal_lookup.sort_unstable_by_key(|&(k, _)| k);

    let mut indexed = RgbaImage::new(w, h);
    let src_raw = image.as_raw();

    // Hot path (benchmarks `09` y `10`): caché L1 directa por hilo (1024 slots, 8 KiB) + rayon
    const CACHE_SIZE: usize = 1024;
    const EMPTY_KEY: u32 = u32::MAX;

    indexed
        .as_mut()
        .par_chunks_exact_mut(4096)
        .zip(src_raw.par_chunks_exact(4096))
        .for_each_init(
            || [(EMPTY_KEY, 0u8); CACHE_SIZE],
            |cache, (dst_chunk, src_chunk)| {
                for (dst, src) in dst_chunk
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(src_chunk.as_chunks::<4>().0.iter())
                {
                    if src[3] == 0 {
                        *dst = [0, 0, 0, 0];
                        continue;
                    }
                    let key = pack_rgb(src[0], src[1], src[2]);
                    let slot = (key.wrapping_mul(0x9E37_79B1) >> 22) as usize;
                    let idx = if cache[slot].0 == key {
                        cache[slot].1
                    } else {
                        let resolved = match pal_lookup.binary_search_by_key(&key, |&(k, _)| k) {
                            Ok(pos) => pal_lookup[pos].1,
                            Err(_) => {
                                let lab = srgb_to_oklab([src[0], src[1], src[2]]);
                                let mut best_i = 0usize;
                                let mut best_d = f32::MAX;
                                for (i, &clab) in pal_oklab.iter().enumerate() {
                                    let d = oklab_dist_sq(lab, clab);
                                    if d < best_d {
                                        best_d = d;
                                        best_i = i;
                                    }
                                }
                                best_i as u8
                            }
                        };
                        cache[slot] = (key, resolved);
                        resolved
                    };
                    *dst = [idx, idx, idx, src[3]];
                }
            },
        );

    // Resto no múltiplo de 4096 bytes
    let tail_start = (src_raw.len() / 4096) * 4096;
    if tail_start < src_raw.len() {
        let mut cache = [(EMPTY_KEY, 0u8); CACHE_SIZE];
        for (dst, src) in indexed.as_mut()[tail_start..]
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(src_raw[tail_start..].as_chunks::<4>().0.iter())
        {
            if src[3] == 0 {
                *dst = [0, 0, 0, 0];
                continue;
            }
            let key = pack_rgb(src[0], src[1], src[2]);
            let slot = (key.wrapping_mul(0x9E37_79B1) >> 22) as usize;
            let idx = if cache[slot].0 == key {
                cache[slot].1
            } else {
                let resolved = match pal_lookup.binary_search_by_key(&key, |&(k, _)| k) {
                    Ok(pos) => pal_lookup[pos].1,
                    Err(_) => {
                        let lab = srgb_to_oklab([src[0], src[1], src[2]]);
                        let mut best_i = 0usize;
                        let mut best_d = f32::MAX;
                        for (i, &clab) in pal_oklab.iter().enumerate() {
                            let d = oklab_dist_sq(lab, clab);
                            if d < best_d {
                                best_d = d;
                                best_i = i;
                            }
                        }
                        best_i as u8
                    }
                };
                cache[slot] = (key, resolved);
                resolved
            };
            *dst = [idx, idx, idx, src[3]];
        }
    }

    IndexedSprite { indexed, palette }
}

/// Construye la textura LUT `K×1` px a partir de una lista de colores RGB.
pub fn build_lut_image(palette: &[[u8; 3]]) -> RgbaImage {
    let k = palette.len().clamp(1, 256) as u32;
    let mut lut = RgbaImage::new(k, 1);
    for (x, rgb) in palette.iter().take(256).enumerate() {
        lut.put_pixel(x as u32, 0, Rgba([rgb[0], rgb[1], rgb[2], 255]));
    }
    lut
}

/// Aplica una paleta LUT sobre una imagen indexada (idéntico al muestreo del shader en GPU).
pub fn apply_palette_lut(indexed: &RgbaImage, palette: &[[u8; 3]]) -> RgbaImage {
    let (w, h) = indexed.dimensions();
    let mut out = RgbaImage::new(w, h);
    if palette.is_empty() {
        return out;
    }
    let last = palette.len() - 1;
    for (dst, src) in out
        .as_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(indexed.as_raw().as_chunks::<4>().0.iter())
    {
        if src[3] == 0 {
            *dst = [0, 0, 0, 0];
            continue;
        }
        let idx = (src[0] as usize).min(last);
        let c = palette[idx];
        *dst = [c[0], c[1], c[2], src[3]];
    }
    out
}

/// Transforma una paleta base en una variante temática coherente en Oklch,
/// preservando el contraste de silueta y contornos oscuros.
pub fn generate_variant_palette(base: &[[u8; 3]], variant: PaletteVariant) -> Vec<[u8; 3]> {
    if variant == PaletteVariant::Base {
        return base.to_vec();
    }

    const DEG: f32 = PI / 180.0;

    base.iter()
        .copied()
        .map(|rgb| {
            let [l, a, b] = srgb_to_oklab(rgb);
            let c = (a * a + b * b).sqrt();
            let h = b.atan2(a);

            // Proteger negros de contorno puro (L muy bajo y croma mínimo) con un tinte sutil
            let is_deep_outline = l < 0.19 && c < 0.04;

            let (nl, nc, nh) = match variant {
                PaletteVariant::Base => (l, c, h),
                PaletteVariant::Fire => {
                    // Sombras borgoña (18°) -> medios naranja fuego (48°) -> luces oro (82°)
                    let target_h = (18.0 + l * 64.0) * DEG;
                    let nl = (l * 1.03).clamp(0.0, 1.0);
                    let nc = if is_deep_outline {
                        0.025
                    } else {
                        (c * 1.15 + 0.045 * (1.0 - (l - 0.55).abs() * 1.4).max(0.0)).clamp(0.02, 0.22)
                    };
                    (nl, nc, target_h)
                }
                PaletteVariant::Ice => {
                    // Sombras índigo (268°) -> medios azul glacial (232°) -> luces cian escarcha (202°)
                    let target_h = (268.0 - l * 66.0) * DEG;
                    let nl = (l * 1.04 + 0.02).clamp(0.0, 1.0);
                    let nc = if is_deep_outline {
                        0.028
                    } else {
                        (c * 1.05 + 0.038 * (1.0 - (l - 0.6).abs() * 1.3).max(0.0)).clamp(0.018, 0.19)
                    };
                    (nl, nc, target_h)
                }
                PaletteVariant::Poison => {
                    // Sombras púrpura oscuro (305°) -> medios/altos verde ácido (136°)
                    let target_h = if l < 0.36 {
                        (305.0 - l * 45.0) * DEG
                    } else {
                        (148.0 - (l - 0.36) * 24.0) * DEG
                    };
                    let nc = if is_deep_outline {
                        0.03
                    } else {
                        (c * 1.18 + 0.04).clamp(0.025, 0.21)
                    };
                    (l, nc, target_h)
                }
                PaletteVariant::Shadow => {
                    // Obsidiana / maldito: oscurece medios, vira a violeta profundo (292° -> 318°)
                    let nl = if is_deep_outline {
                        l
                    } else {
                        (l * 0.78 + 0.03).clamp(0.08, 0.92)
                    };
                    let target_h = (288.0 + l * 34.0) * DEG;
                    let nc = if is_deep_outline {
                        0.022
                    } else {
                        (c * 0.85 + 0.032).clamp(0.02, 0.17)
                    };
                    (nl, nc, target_h)
                }
                PaletteVariant::Gold => {
                    // Versión Élite / Shiny: bronce oscuro (52°) -> oro brillante (88°)
                    let target_h = (52.0 + l * 38.0) * DEG;
                    let nl = (l * 1.06).clamp(0.0, 1.0);
                    let nc = if is_deep_outline {
                        0.022
                    } else {
                        (0.035 + 0.135 * (1.0 - (l - 0.62).abs() * 1.5).max(0.0)).clamp(0.02, 0.17)
                    };
                    (nl, nc, target_h)
                }
                PaletteVariant::Player2 => {
                    // Rotación de matiz +150° preservando exactamente luminancia y croma (clásico P2)
                    let nh = h + 150.0 * DEG;
                    let nc = if is_deep_outline { c } else { c.clamp(0.0, 0.22) };
                    (l, nc, nh)
                }
            };

            oklab_to_srgb([nl, nc * nh.cos(), nc * nh.sin()])
        })
        .collect()
}

/// Construye nombre de archivo para textura indexada (`<stem>_idx.png`) o LUT (`<stem>_lut_<var>.png`).
pub fn build_indexed_filename(base_filename: &str) -> String {
    let stem = Path::new(base_filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("spr_sprite");
    format!("{stem}_idx.png")
}

pub fn build_lut_filename(base_filename: &str, variant_suffix: &str) -> String {
    let stem = Path::new(base_filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("spr_sprite");
    let clean = variant_suffix.trim().trim_start_matches('_');
    format!("{stem}_lut_{clean}.png")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexed_roundtrip_is_bit_exact_with_base_lut() {
        let mut img = RgbaImage::from_pixel(4, 4, Rgba([0, 0, 0, 0]));
        img.put_pixel(0, 0, Rgba([16, 14, 24, 255]));
        img.put_pixel(1, 0, Rgba([60, 140, 220, 255]));
        img.put_pixel(2, 1, Rgba([240, 210, 80, 255]));
        img.put_pixel(3, 3, Rgba([60, 140, 220, 255]));

        let enc = encode_indexed_sprite(&img);
        assert_eq!(enc.palette.len(), 3);
        // Paleta ordenada de oscuro a claro
        assert_eq!(enc.palette[0], [16, 14, 24]);
        assert_eq!(enc.palette[2], [240, 210, 80]);

        let lut_img = build_lut_image(&enc.palette);
        assert_eq!(lut_img.dimensions(), (3, 1));

        let restored = apply_palette_lut(&enc.indexed, &enc.palette);
        assert_eq!(restored.as_raw(), img.as_raw());
    }

    #[test]
    fn variant_palettes_recolor_distinctly_while_preserving_length() {
        let base = vec![[18, 16, 26], [55, 130, 75], [140, 210, 110], [235, 245, 220]];
        let fire = generate_variant_palette(&base, PaletteVariant::Fire);
        let ice = generate_variant_palette(&base, PaletteVariant::Ice);
        assert_eq!(fire.len(), base.len());
        assert_eq!(ice.len(), base.len());
        // En tonos medios: fuego tiene R > B, hielo tiene B > R
        assert!(fire[2][0] > fire[2][2], "fire midtone should be warm: {:?}", fire[2]);
        assert!(ice[2][2] > ice[2][0], "ice midtone should be cool: {:?}", ice[2]);
        assert_eq!(build_indexed_filename("spr_slime_64x64.png"), "spr_slime_64x64_idx.png");
        assert_eq!(
            build_lut_filename("spr_slime_64x64.png", PaletteVariant::Fire.suffix()),
            "spr_slime_64x64_lut_fire.png"
        );
    }
}
