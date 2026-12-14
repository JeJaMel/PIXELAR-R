//! PIXELAR-R Core: motor nativo en Rust para conversión de IA a Pixel Art 2D (Unity 6).

pub mod background;
pub mod batch;
pub mod color;
pub mod config;
pub mod editor;
pub mod godot;
pub mod lighting;
pub mod palette_swap;
pub mod parallax;
pub mod pipeline;
pub mod pixelize;
pub mod presets;
pub mod spritesheet;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Alignment, OutlineMode, PixelarConfig, SamplingMode};
    use image::{Rgba, RgbaImage};
    use std::path::Path;
    use std::time::Instant;

    #[test]
    fn flood_fill_protects_interior_matching_background() {
        let mut img = RgbaImage::from_pixel(64, 64, Rgba([255, 255, 255, 255]));
        for y in 16..48 {
            for x in 16..48 {
                img.put_pixel(x, y, Rgba([10, 10, 10, 255]));
            }
        }
        for y in 24..40 {
            for x in 24..40 {
                img.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
        let cleaned = background::remove_solid_background(&img, 25, 0, false, None, false);
        assert_eq!(cleaned.get_pixel(0, 0)[3], 0);
        assert_eq!(cleaned.get_pixel(32, 32)[3], 255);
    }

    #[test]
    fn auto_grid_and_outline_pipeline_64x64() {
        // Simula sprite IA 512x512 con fondo magenta
        let mut img = RgbaImage::from_pixel(512, 512, Rgba([255, 0, 255, 255]));
        for y in 64..448 {
            for x in 144..368 {
                img.put_pixel(x, y, Rgba([40, 120, 70, 255]));
            }
        }
        let cfg = PixelarConfig {
            target_width: 64,
            target_height: 64,
            alignment: Alignment::BottomCenter,
            sampling_mode: SamplingMode::AutoGrid,
            outline_mode: OutlineMode::Black,
            max_colors: Some(16),
            ..PixelarConfig::default()
        };
        let t0 = Instant::now();
        let out = pipeline::process_image(&img, &cfg).expect("pipeline ok");
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        println!("PIXELAR-R 512x512 -> 64x64 en {ms:.2} ms");

        assert_eq!(out.dimensions(), (64, 64));
        assert_eq!(out.get_pixel(0, 0)[3], 0);
        assert_eq!(out.get_pixel(32, 63)[3], 255);
        // Alfa estrictamente binario
        for p in out.as_raw().as_chunks::<4>().0 {
            assert!(p[3] == 0 || p[3] == 255);
        }
    }

    #[test]
    fn loads_python_json_preset_compatibly() {
        let preset_path = Path::new("../../presets/personaje_64px.json");
        let cfg = presets::load_preset(preset_path).expect("preset cargado");
        assert_eq!(cfg.target_width, 64);
        assert_eq!(cfg.pixels_per_unit, 64);
        assert_eq!(cfg.outline_mode, OutlineMode::Black);
    }

    #[test]
    fn benchmark_2048x2048_speed() {
        let mut img = RgbaImage::from_pixel(2048, 2048, Rgba([0, 0, 0, 255]));
        for y in 400..1700 {
            for x in 500..1500 {
                img.put_pixel(x, y, Rgba([50, 140, 80, 255]));
            }
        }
        let cfg = PixelarConfig::default();
        let t0 = Instant::now();
        let out = pipeline::process_image(&img, &cfg).expect("2048 ok");
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        println!("PIXELAR-R 2048x2048 -> 64x64 en {ms:.2} ms");
        assert_eq!(out.dimensions(), (64, 64));
    }
}
