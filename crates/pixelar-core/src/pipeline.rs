//! Orquestador principal del pipeline: fondo, pixelado, encuadre y exportación PNG.

use crate::background::remove_solid_background;
use crate::config::{Alignment, PixelarConfig};
use crate::pixelize::{pixelize_background, pixelize_sprite_configured};
use image::{ImageFormat, RgbaImage};
use std::fs;
use std::path::{Path, PathBuf};

/// Encuadra un sprite pixelado en un lienzo exacto respetando anclaje y relleno.
pub fn frame_sprite(
    sprite: &RgbaImage,
    canvas_size: (u32, u32),
    alignment: Alignment,
    padding: u32,
) -> RgbaImage {
    let cw = canvas_size.0.max(1);
    let ch = canvas_size.1.max(1);
    let (sw, sh) = sprite.dimensions();
    let mut canvas = RgbaImage::new(cw, ch);

    let x_off = (cw as i32 - sw as i32) / 2;
    let y_off = match alignment {
        Alignment::BottomCenter => (ch as i32 - padding as i32 - sh as i32).max(0),
        Alignment::Center => (ch as i32 - sh as i32) / 2,
    };

    for y in 0..sh {
        let dy = y as i32 + y_off;
        if dy < 0 || dy >= ch as i32 {
            continue;
        }
        for x in 0..sw {
            let dx = x as i32 + x_off;
            if dx < 0 || dx >= cw as i32 {
                continue;
            }
            let px = *sprite.get_pixel(x, y);
            if px[3] > 0 {
                canvas.put_pixel(dx as u32, dy as u32, px);
            }
        }
    }
    canvas
}

/// Genera un nombre limpio amigable para Unity (`spr_<nombre>_<W>x<H>.png`).
pub fn build_unity_filename(source_name: &str, cfg: &PixelarConfig, prefix: &str) -> String {
    let stem = Path::new(source_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("sprite")
        .to_lowercase();

    let mut clean = String::new();
    let mut last_underscore = true;
    for ch in stem.chars() {
        if ch.is_ascii_alphanumeric() {
            clean.push(ch);
            last_underscore = false;
        } else if !last_underscore {
            clean.push('_');
            last_underscore = true;
        }
    }
    let clean = clean.trim_matches('_');
    let base = if clean.is_empty() { "sprite" } else { clean };

    let pref = prefix.trim().to_lowercase();
    let full_base = if !pref.is_empty() && !base.starts_with(&format!("{pref}_")) {
        format!("{pref}_{base}")
    } else {
        base.to_string()
    };

    let tile_suffix = if cfg.is_background_mode && (cfg.tileable_x || cfg.seamless_x || cfg.seamless_y) {
        "_tile"
    } else {
        ""
    };
    format!(
        "{full_base}_{}x{}{tile_suffix}.png",
        cfg.target_width, cfg.target_height
    )
}

/// Exporta un sprite RGBA como PNG sin pérdida.
pub fn export_png(image: &RgbaImage, output_path: &Path) -> Result<PathBuf, String> {
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("Error creando carpeta: {e}"))?;
        }
    }
    image
        .save_with_format(output_path, ImageFormat::Png)
        .map_err(|e| format!("Error guardando PNG: {e}"))?;
    Ok(output_path.to_path_buf())
}

/// Ejecuta el pipeline completo sobre una imagen RGBA y devuelve el sprite final.
pub fn process_image(image: &RgbaImage, cfg: &PixelarConfig) -> Result<RgbaImage, String> {
    if cfg.is_background_mode {
        return pixelize_background(image, cfg);
    }

    let cleaned = if cfg.remove_background {
        remove_solid_background(
            image,
            cfg.bg_tolerance,
            cfg.erode_edges,
            cfg.despill,
            None,
            cfg.remove_interior_holes,
        )
    } else {
        image.clone()
    };

    let max_pad = cfg.target_width.min(cfg.target_height).saturating_sub(1) / 2;
    let pad = cfg.padding.min(max_pad);
    let inner = (
        cfg.target_width.saturating_sub(2 * pad).max(1),
        cfg.target_height.saturating_sub(2 * pad).max(1),
    );

    let pix = pixelize_sprite_configured(&cleaned, inner, cfg)?;

    Ok(frame_sprite(
        &pix,
        (cfg.target_width, cfg.target_height),
        cfg.alignment,
        pad,
    ))
}

/// Carga un archivo de imagen, lo procesa y exporta el PNG listo para Unity.
pub fn process_file(
    input_path: &Path,
    output_path: &Path,
    cfg: &PixelarConfig,
) -> Result<PathBuf, String> {
    let img = image::open(input_path)
        .map_err(|e| format!("No se pudo abrir {}: {e}", input_path.display()))?
        .to_rgba8();
    let sprite = process_image(&img, cfg)?;
    export_png(&sprite, output_path)
}
