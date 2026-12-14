//! Conversión perceptual de color sRGB ↔ Oklab / Oklch (Björn Ottosson) y Hue-Shifting
//! artístico para sombras y contornos Pixel Art.
//!
//! Usa una tabla precomputada de 256 entradas (`SRGB_TO_LINEAR_LUT`) para evitar `powf(2.4)`
//! en el hot path de cuantización de imágenes y sprite sheets.

use std::f32::consts::{PI, TAU};
use std::sync::LazyLock;

/// Tabla sRGB (`0..=255`) -> lineal (`0.0..=1.0`) calculada una sola vez.
static SRGB_TO_LINEAR_LUT: LazyLock<[f32; 256]> = LazyLock::new(|| {
    let mut lut = [0.0f32; 256];
    for (i, slot) in lut.iter_mut().enumerate() {
        let c = i as f32 / 255.0;
        *slot = if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        };
    }
    lut
});

#[inline]
fn linear_to_srgb_u8(c: f32) -> u8 {
    let clamped = c.clamp(0.0, 1.0);
    let s = if clamped <= 0.0031308 {
        clamped * 12.92
    } else {
        1.055 * clamped.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Raíz cúbica rápida en `f32` para valores `>= 0.0` (semilla IEEE-754 + 2 pasos Newton-Raphson).
///
/// Hot path (benchmark `05_landscape_640x360_finish_oklab_bayer`): evita 3 llamadas `libm::cbrtf`
/// por píxel y permite auto-vectorización manteniendo precisión < 1e-6 (roundtrip sRGB bit-exacto).
#[inline]
fn fast_cbrt_nonneg(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    let mut y = f32::from_bits(x.to_bits() / 3 + 0x2a51_7d47);
    y = (2.0 * y + x / (y * y)) * (1.0 / 3.0);
    (2.0 * y + x / (y * y)) * (1.0 / 3.0)
}

/// Convierte sRGB `[u8; 3]` a Oklab `[L, a, b]` (`L ∈ [0, 1]`).
#[inline]
pub fn srgb_to_oklab(rgb: [u8; 3]) -> [f32; 3] {
    let lut = &*SRGB_TO_LINEAR_LUT;
    let r = lut[rgb[0] as usize];
    let g = lut[rgb[1] as usize];
    let b = lut[rgb[2] as usize];

    let l = 0.41222146 * r + 0.53633255 * g + 0.051445995 * b;
    let m = 0.2119035 * r + 0.6806995 * g + 0.10739696 * b;
    let s = 0.08830246 * r + 0.28171885 * g + 0.6299787 * b;

    let l_ = fast_cbrt_nonneg(l);
    let m_ = fast_cbrt_nonneg(m);
    let s_ = fast_cbrt_nonneg(s);

    [
        0.21045426 * l_ + 0.7936178 * m_ - 0.004072047 * s_,
        1.9779985 * l_ - 2.4285922 * m_ + 0.4505937 * s_,
        0.025904037 * l_ + 0.78277177 * m_ - 0.80867577 * s_,
    ]
}

/// Convierte Oklab `[L, a, b]` de vuelta a sRGB `[u8; 3]` con recorte suave dentro del gamut.
#[inline]
pub fn oklab_to_srgb(lab: [f32; 3]) -> [u8; 3] {
    let l_ = lab[0] + 0.39633778 * lab[1] + 0.21580376 * lab[2];
    let m_ = lab[0] - 0.10556135 * lab[1] - 0.06385417 * lab[2];
    let s_ = lab[0] - 0.08948418 * lab[1] - 1.2914855 * lab[2];

    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;

    let r = 4.0767417 * l - 3.3077116 * m + 0.23096994 * s;
    let g = -1.268438 * l + 2.6097574 * m - 0.34131938 * s;
    let b = -0.0041960863 * l - 0.7034186 * m + 1.7076147 * s;

    [linear_to_srgb_u8(r), linear_to_srgb_u8(g), linear_to_srgb_u8(b)]
}

/// Distancia euclidiana al cuadrado en Oklab (perceptualmente uniforme).
#[inline]
pub fn oklab_dist_sq(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dl = a[0] - b[0];
    let da = a[1] - b[1];
    let db = a[2] - b[2];
    dl * dl + da * da + db * db
}

#[inline]
fn wrap_angle_rad(mut angle: f32) -> f32 {
    while angle > PI {
        angle -= TAU;
    }
    while angle < -PI {
        angle += TAU;
    }
    angle
}

/// Genera un color de contorno oscuro con **Hue Shifting** profesional en espacio Oklch.
///
/// En pixel art de estudio, las sombras no se apagan multiplicando RGB (lo que ensucia amarillos,
/// pieles y grises), sino que rotan el matiz hacia el ancla fría violeta-índigo (`295°`, cuyo
/// antípoda en `115°` asegura que amarillos/naranjas/rojos roten hacia ocre/ciruela y nunca hacia
/// verde oliva, mientras verdes/cianes rotan hacia teal/azul marino).
pub fn hue_shifted_outline_color(rgb: [u8; 3]) -> [u8; 3] {
    let [l, a, b] = srgb_to_oklab(rgb);
    let chroma = (a * a + b * b).sqrt();

    // Ancla de sombra fría violeta-índigo (295° = 5.1487 rad)
    const SHADOW_HUE_RAD: f32 = 295.0 * PI / 180.0;
    const NEUTRAL_SHADOW_HUE_RAD: f32 = 275.0 * PI / 180.0;

    // Oscurecimiento perceptual equilibrado: legible incluso para colores muy claros o muy oscuros
    let target_l = (l * 0.42).min(l - 0.14).clamp(0.14, 0.34);

    let (target_c, target_h) = if chroma < 0.025 {
        // Grises y blancos reciben un matiz azul-pizarra profundo en lugar de gris muerto
        (0.032f32, NEUTRAL_SHADOW_HUE_RAD)
    } else {
        let h = b.atan2(a);
        let dh = wrap_angle_rad(SHADOW_HUE_RAD - h);
        // Rotar ~32% hacia la sombra fría manteniendo identidad cromática del material
        let shifted_h = h + dh * 0.32;
        let shifted_c = (chroma * 0.78).clamp(0.035, 0.135);
        (shifted_c, shifted_h)
    };

    let out_a = target_c * target_h.cos();
    let out_b = target_c * target_h.sin();
    oklab_to_srgb([target_l, out_a, out_b])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oklab_roundtrip_preserves_srgb_colors() {
        let samples = [
            [0, 0, 0],
            [255, 255, 255],
            [255, 0, 0],
            [0, 255, 0],
            [0, 0, 255],
            [235, 190, 145], // tono piel
            [40, 120, 70],
            [128, 128, 128],
        ];
        for rgb in samples {
            let lab = srgb_to_oklab(rgb);
            let back = oklab_to_srgb(lab);
            for ch in 0..3 {
                assert!(
                    (rgb[ch] as i32 - back[ch] as i32).abs() <= 1,
                    "roundtrip mismatch for {rgb:?} -> {back:?}"
                );
            }
        }
    }

    #[test]
    fn hue_shifted_outline_produces_rich_cool_or_warm_shadows() {
        // Amarillo dorado -> contorno oscuro cálido (R > G > B), nunca verde oliva (G > R)
        let gold_outline = hue_shifted_outline_color([245, 210, 75]);
        assert!(
            gold_outline[0] > gold_outline[1],
            "gold outline should stay warm (R > G), got {gold_outline:?}"
        );
        assert!(gold_outline[0] < 130, "gold outline should be dark, got {gold_outline:?}");

        // Verde brillante -> contorno hacia teal/azul frío (B sube respecto a R)
        let green_outline = hue_shifted_outline_color([90, 200, 75]);
        assert!(
            green_outline[2] >= green_outline[0],
            "green outline should shift toward cool teal/blue, got {green_outline:?}"
        );

        // Blanco neutro -> contorno azul-pizarra profundo (B > R) en lugar de gris plano
        let white_outline = hue_shifted_outline_color([240, 240, 240]);
        assert!(
            white_outline[2] > white_outline[0],
            "neutral outline should have cool slate-indigo tint, got {white_outline:?}"
        );
    }
}
