//! Suite de benchmarks estadísticos reproducibles para `pixelar-core` (`rust-performance`).
//!
//! Usa fixtures procedurales realistas (gradiente + ruido + halos antialiasing tipo IA, nunca
//! rectángulos planos de 2 colores), calentamiento previo, `std::hint::black_box`, mediana/IQR
//! y guardado/comparación contra baseline JSON (`target/pixelar_bench_baseline.json`).
//!
//! Uso:
//!   cargo bench -p pixelar-core --bench pipeline_bench -- --save-baseline
//!   cargo bench -p pixelar-core --bench pipeline_bench -- --compare-baseline

use image::{Rgba, RgbaImage};
use pixelar_core::{
    background::remove_solid_background,
    config::{Alignment, BackgroundFitMode, DitherMode, OutlineMode, PixelarConfig, SamplingMode, SheetLayout},
    lighting::{generate_emission_map, generate_normal_map, LightingConfig},
    palette_swap::encode_indexed_sprite,
    parallax::split_parallax_layers,
    pipeline::process_image,
    pixelize::{finish_background_image, pixelize_background, pixelize_sprite_configured, resize_background_image},
    spritesheet::{extract_frames_from_strip, process_frame_list},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn baseline_path() -> PathBuf {
    if let Ok(target_dir) = env::var("CARGO_TARGET_DIR") {
        return PathBuf::from(target_dir).join("pixelar_bench_baseline.json");
    }
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .map(|ws| ws.join("target").join("pixelar_bench_baseline.json"))
        .unwrap_or_else(|| PathBuf::from("target/pixelar_bench_baseline.json"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BenchStat {
    median_ms: f64,
    min_ms: f64,
    p95_ms: f64,
    noise_pct: f64,
    samples: usize,
}

#[inline]
fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

/// Genera un sprite sintético tipo IA (fondo sólido + ruido leve + halo antialiasing + gradientes ricos + motas).
fn make_realistic_ai_sprite(w: u32, h: u32) -> RgbaImage {
    let mut img = RgbaImage::new(w, h);
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let rx = w as f32 * 0.34;
    let ry = h as f32 * 0.40;
    let raw = img.as_mut();
    let wu = w as usize;

    for y in 0..h {
        let dy = (y as f32 - cy) / ry;
        for x in 0..w {
            let dx = (x as f32 - cx) / rx;
            let dist = (dx * dx + dy * dy).sqrt();
            let hval = hash_u32(x.wrapping_mul(73856093) ^ y.wrapping_mul(19349663));
            let jitter = ((hval & 15) as i32) - 8;
            let off = (y as usize * wu + x as usize) * 4;

            if dist > 1.03 {
                // Fondo magenta con leve compresión/ruido IA
                raw[off] = (248 + jitter.clamp(-6, 6)) as u8;
                raw[off + 1] = (12 + jitter.abs().min(8)) as u8;
                raw[off + 2] = (242 + jitter.clamp(-6, 6)) as u8;
                raw[off + 3] = 255;
            } else if dist > 0.96 {
                // Halo antialiasing mezclado con el fondo (estresa despill)
                let t = ((1.03 - dist) / 0.07).clamp(0.0, 1.0);
                raw[off] = (248.0 * (1.0 - t) + 70.0 * t) as u8;
                raw[off + 1] = (12.0 * (1.0 - t) + 150.0 * t) as u8;
                raw[off + 2] = (242.0 * (1.0 - t) + 190.0 * t) as u8;
                raw[off + 3] = 255;
            } else {
                // Cuerpo con múltiples zonas cromáticas y sombreado continuo (miles de colores)
                let gx = (x / 16) as f32;
                let gy = (y / 16) as f32;
                let r = (50.0 + 170.0 * (0.5 + 0.5 * (gx * 0.4).sin()) + jitter as f32).clamp(0.0, 255.0);
                let g = (40.0 + 180.0 * (0.5 + 0.5 * (gy * 0.35).cos()) + jitter as f32).clamp(0.0, 255.0);
                let b = (60.0 + 150.0 * (1.0 - dist) + jitter as f32).clamp(0.0, 255.0);
                raw[off] = r as u8;
                raw[off + 1] = g as u8;
                raw[off + 2] = b as u8;
                raw[off + 3] = 255;
            }
        }
    }

    // Añadir 6 motas sueltas en el fondo para ejercitar remove_stray_specks
    for i in 0..6u32 {
        let sx = 20 + i * 37;
        let sy = 20 + i * 29;
        if sx + 2 < w && sy + 2 < h {
            img.put_pixel(sx, sy, Rgba([40, 200, 100, 255]));
            img.put_pixel(sx + 1, sy, Rgba([40, 200, 100, 255]));
        }
    }
    img
}

/// Genera un paisaje rico de alta resolución (cielo, montañas, vegetación, ruido).
fn make_realistic_landscape(w: u32, h: u32) -> RgbaImage {
    let mut img = RgbaImage::new(w, h);
    let raw = img.as_mut();
    let wu = w as usize;
    for y in 0..h {
        let yf = y as f32 / h as f32;
        for x in 0..w {
            let xf = x as f32 / w as f32;
            let hval = hash_u32(x.wrapping_mul(2654435761) ^ y.wrapping_mul(40503));
            let noise = ((hval & 31) as f32) - 15.5;
            let hill = 0.42 + 0.08 * (xf * 12.0).sin() + 0.04 * (xf * 29.0).cos();
            let off = (y as usize * wu + x as usize) * 4;
            let (r, g, b) = if yf < hill {
                // Cielo cálido->azul
                (40.0 + 180.0 * yf + noise, 90.0 + 120.0 * yf + noise, 180.0 + 55.0 * (1.0 - yf) + noise)
            } else if yf < 0.72 {
                // Montañas / bosque
                (30.0 + 60.0 * xf + noise, 70.0 + 95.0 * (1.0 - yf) + noise, 55.0 + 70.0 * xf + noise)
            } else {
                // Primer plano tierra/piedra
                (85.0 + 75.0 * (xf * 17.0).sin().abs() + noise, 65.0 + 55.0 * yf + noise, 40.0 + 35.0 * xf + noise)
            };
            raw[off] = r.clamp(0.0, 255.0) as u8;
            raw[off + 1] = g.clamp(0.0, 255.0) as u8;
            raw[off + 2] = b.clamp(0.0, 255.0) as u8;
            raw[off + 3] = 255;
        }
    }
    img
}

/// Genera una tira horizontal con 8 sprites individuales de 256×256.
fn make_realistic_strip_8x256() -> RgbaImage {
    let frame = make_realistic_ai_sprite(256, 256);
    let cleaned = remove_solid_background(&frame, 35, 0, false, None, false);
    let mut strip = RgbaImage::new(256 * 8, 256);
    for i in 0..8u32 {
        for y in 0..256 {
            for x in 0..256 {
                strip.put_pixel(i * 256 + x, y, *cleaned.get_pixel(x, y));
            }
        }
    }
    strip
}

fn bench<T>(name: &str, warmup: usize, samples: usize, mut f: impl FnMut() -> T) -> (String, BenchStat) {
    for _ in 0..warmup {
        black_box(f());
    }
    let mut times = Vec::with_capacity(samples);
    for _ in 0..samples {
        let t0 = Instant::now();
        let res = f();
        black_box(res);
        times.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    times.sort_by(|a, b| a.total_cmp(b));
    let median_ms = times[times.len() / 2];
    let min_ms = times[0];
    let p95_idx = ((times.len() as f64 * 0.95).ceil() as usize).min(times.len() - 1);
    let p95_ms = times[p95_idx];
    let q1 = times[times.len() / 4];
    let q3 = times[(times.len() * 3) / 4];
    let noise_pct = if median_ms > 1e-6 {
        ((q3 - q1) / median_ms) * 100.0
    } else {
        0.0
    };
    (
        name.to_string(),
        BenchStat {
            median_ms,
            min_ms,
            p95_ms,
            noise_pct,
            samples,
        },
    )
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let save_baseline = args.iter().any(|a| a == "--save-baseline");
    let compare_baseline = args.iter().any(|a| a == "--compare-baseline") || !save_baseline;

    println!("=== PIXELAR-R Core Benchmarks (fixtures realistas, black_box) ===");
    println!("Preparando fixtures en memoria (fuera de medición)...");

    let sprite_2048 = make_realistic_ai_sprite(2048, 2048);
    let sprite_2048_clean = remove_solid_background(&sprite_2048, 35, 0, true, None, false);
    let landscape_1080p = make_realistic_landscape(1920, 1080);
    let strip_8x256 = make_realistic_strip_8x256();

    let sprite_cfg = PixelarConfig {
        target_width: 64,
        target_height: 64,
        alignment: Alignment::BottomCenter,
        bg_tolerance: 35,
        despill: true,
        sampling_mode: SamplingMode::AutoGrid,
        max_colors: Some(24),
        outline_mode: OutlineMode::DarkAuto,
        cleanup_orphans: true,
        ..PixelarConfig::default()
    };

    let bg_cfg = PixelarConfig {
        target_width: 640,
        target_height: 360,
        is_background_mode: true,
        bg_fit_mode: BackgroundFitMode::Cover,
        dither_mode: DitherMode::Bayer4x4,
        dither_strength: 40,
        max_colors: Some(32),
        seamless_x: true,
        seamless_blend: 20,
        ..PixelarConfig::default()
    };
    let landscape_640_resized = resize_background_image(&landscape_1080p, &bg_cfg);
    let landscape_640_quantized = finish_background_image(&landscape_640_resized, &bg_cfg).unwrap();

    let sheet_cfg = PixelarConfig {
        target_width: 64,
        target_height: 64,
        remove_background: false,
        sampling_mode: SamplingMode::Dominant,
        max_colors: Some(24),
        outline_mode: OutlineMode::DarkAuto,
        sheet_layout: SheetLayout::Compact2d,
        ..PixelarConfig::default()
    };

    let light_cfg = LightingConfig {
        export_normal: true,
        bevel_strength: 1.2,
        bevel_radius: 6,
        detail_strength: 0.9,
        quantize_steps: 0,
        tileable_x: true,
        export_emission: true,
        emissive_colors: vec![[220, 210, 140], [180, 230, 250]],
        emission_tolerance: 20,
        emission_intensity: 100,
    };

    let mut results: BTreeMap<String, BenchStat> = BTreeMap::new();

    for (k, v) in [
        bench("01_sprite_2048_bg_removal", 1, 7, || {
            remove_solid_background(black_box(&sprite_2048), 35, 1, true, None, false)
        }),
        bench("02_sprite_2048_pixelize_only", 1, 7, || {
            pixelize_sprite_configured(black_box(&sprite_2048_clean), (64, 64), black_box(&sprite_cfg)).unwrap()
        }),
        bench("03_sprite_2048_full_pipeline", 1, 5, || {
            process_image(black_box(&sprite_2048), black_box(&sprite_cfg)).unwrap()
        }),
        bench("04_landscape_1080p_resize_seamless", 2, 9, || {
            resize_background_image(black_box(&landscape_1080p), black_box(&bg_cfg))
        }),
        bench("05_landscape_640x360_finish_oklab_bayer", 2, 11, || {
            finish_background_image(black_box(&landscape_640_resized), black_box(&bg_cfg)).unwrap()
        }),
        bench("06_landscape_1080p_full_pipeline", 1, 7, || {
            pixelize_background(black_box(&landscape_1080p), black_box(&bg_cfg)).unwrap()
        }),
        bench("07_spritesheet_8x256_extract_and_pack2d", 1, 7, || {
            let frames = extract_frames_from_strip(black_box(&strip_8x256), 16, 2);
            process_frame_list(&frames, black_box(&sheet_cfg), false).unwrap()
        }),
        bench("08_lighting_normal_and_emission_640x360", 2, 11, || {
            let n = generate_normal_map(black_box(&landscape_640_quantized), black_box(&light_cfg));
            let e = generate_emission_map(black_box(&landscape_640_quantized), black_box(&light_cfg));
            (n, e)
        }),
        bench("09_palette_swap_encode_unquantized_640x360", 1, 5, || {
            encode_indexed_sprite(black_box(&landscape_640_resized))
        }),
        bench("10_palette_swap_encode_quantized_640x360", 2, 11, || {
            encode_indexed_sprite(black_box(&landscape_640_quantized))
        }),
        bench("11_parallax_split_4layers_640x360", 2, 15, || {
            split_parallax_layers(black_box(&landscape_640_quantized), &[0.28, 0.56, 0.80], 4)
        }),
    ] {
        results.insert(k, v);
    }

    let baseline_file = baseline_path();
    let baseline: Option<BTreeMap<String, BenchStat>> = if compare_baseline && baseline_file.is_file() {
        fs::read_to_string(&baseline_file)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
    } else {
        None
    };

    println!(
        "\n{:<44} {:>10} {:>10} {:>9} {:>12}",
        "Benchmark", "Median ms", "Min ms", "IQR %", "vs Baseline"
    );
    println!("{}", "-".repeat(90));
    for (name, stat) in &results {
        let delta_str = if let Some(ref base) = baseline {
            if let Some(prev) = base.get(name) {
                let pct = ((stat.median_ms - prev.median_ms) / prev.median_ms.max(1e-6)) * 100.0;
                format!("{:+.1}% ({:.2}ms)", pct, prev.median_ms)
            } else {
                "new".to_string()
            }
        } else {
            "-".to_string()
        };
        println!(
            "{:<44} {:>10.2} {:>10.2} {:>8.1}% {:>12}",
            name, stat.median_ms, stat.min_ms, stat.noise_pct, delta_str
        );
    }

    if save_baseline {
        if let Some(parent) = baseline_file.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let json = serde_json::to_string_pretty(&results).expect("serialize baseline");
        fs::write(&baseline_file, json).expect("write baseline");
        println!("\nBaseline guardado en {}", baseline_file.display());
    }
}
