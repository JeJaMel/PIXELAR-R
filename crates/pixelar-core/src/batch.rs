//! Procesamiento por lotes paralelo con `rayon` (aprovecha todos los núcleos del CPU).

use crate::config::PixelarConfig;
use crate::pipeline::{build_unity_filename, export_png, process_image};
use crate::spritesheet::{
    build_spritesheet_filename, is_supported_image, natural_cmp, process_folder_to_spritesheet,
};
use rayon::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct BatchItemResult {
    pub source: PathBuf,
    pub output: Option<PathBuf>,
    pub size: Option<(u32, u32)>,
    pub frame_count: usize,
    pub ok: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct BatchReport {
    pub items: Vec<BatchItemResult>,
    pub elapsed_ms: f64,
}

impl BatchReport {
    pub fn succeeded(&self) -> usize {
        self.items.iter().filter(|i| i.ok).count()
    }

    pub fn failed(&self) -> usize {
        self.items.iter().filter(|i| !i.ok).count()
    }
}

enum BatchTask {
    SingleImage(PathBuf),
    FrameFolder(PathBuf),
}

/// Procesa en paralelo todas las imágenes y subcarpetas de `input_dir` hacia `output_dir`.
pub fn process_batch_parallel(
    input_dir: &Path,
    output_dir: &Path,
    cfg: &PixelarConfig,
    process_subfolders_as_sheets: bool,
) -> Result<BatchReport, String> {
    if !input_dir.is_dir() {
        return Err(format!("Carpeta de entrada inválida: {}", input_dir.display()));
    }
    fs::create_dir_all(output_dir).map_err(|e| format!("Error creando salida: {e}"))?;

    let mut image_files: Vec<PathBuf> = Vec::new();
    let mut subdirs: Vec<PathBuf> = Vec::new();

    for entry in fs::read_dir(input_dir).map_err(|e| format!("Error leyendo entrada: {e}"))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_file() && is_supported_image(&path) {
            image_files.push(path);
        } else if process_subfolders_as_sheets && path.is_dir() {
            let has_imgs = fs::read_dir(&path)
                .ok()
                .map(|rd| rd.filter_map(|e| e.ok()).any(|e| is_supported_image(&e.path())))
                .unwrap_or(false);
            if has_imgs {
                subdirs.push(path);
            }
        }
    }

    image_files.sort_by(|a, b| {
        natural_cmp(
            a.file_name().and_then(|s| s.to_str()).unwrap_or(""),
            b.file_name().and_then(|s| s.to_str()).unwrap_or(""),
        )
    });
    subdirs.sort_by(|a, b| {
        natural_cmp(
            a.file_name().and_then(|s| s.to_str()).unwrap_or(""),
            b.file_name().and_then(|s| s.to_str()).unwrap_or(""),
        )
    });

    let mut tasks: Vec<BatchTask> = image_files.into_iter().map(BatchTask::SingleImage).collect();
    tasks.extend(subdirs.into_iter().map(BatchTask::FrameFolder));

    let t0 = Instant::now();
    let items: Vec<BatchItemResult> = tasks
        .into_par_iter()
        .map(|task| match task {
            BatchTask::SingleImage(src) => {
                let name = src.file_name().and_then(|s| s.to_str()).unwrap_or("sprite");
                let res = image::open(&src)
                    .map_err(|e| e.to_string())
                    .and_then(|img| process_image(&img.to_rgba8(), cfg))
                    .and_then(|sprite| {
                        let out_name = build_unity_filename(name, cfg, "spr");
                        let out_path = export_png(&sprite, &output_dir.join(out_name))?;
                        Ok((out_path, sprite.dimensions()))
                    });
                match res {
                    Ok((out_path, size)) => BatchItemResult {
                        source: src,
                        output: Some(out_path),
                        size: Some(size),
                        frame_count: 1,
                        ok: true,
                        error: None,
                    },
                    Err(err) => BatchItemResult {
                        source: src,
                        output: None,
                        size: None,
                        frame_count: 0,
                        ok: false,
                        error: Some(err),
                    },
                }
            }
            BatchTask::FrameFolder(dir) => {
                let name = dir.file_name().and_then(|s| s.to_str()).unwrap_or("anim");
                let res = process_folder_to_spritesheet(&dir, cfg).and_then(|(frames, sheet)| {
                    let out_name = build_spritesheet_filename(name, frames.len(), "spr");
                    let out_path = export_png(&sheet, &output_dir.join(out_name))?;
                    Ok((out_path, sheet.dimensions(), frames.len()))
                });
                match res {
                    Ok((out_path, size, fc)) => BatchItemResult {
                        source: dir,
                        output: Some(out_path),
                        size: Some(size),
                        frame_count: fc,
                        ok: true,
                        error: None,
                    },
                    Err(err) => BatchItemResult {
                        source: dir,
                        output: None,
                        size: None,
                        frame_count: 0,
                        ok: false,
                        error: Some(err),
                    },
                }
            }
        })
        .collect();

    Ok(BatchReport {
        items,
        elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgba, RgbaImage};

    #[test]
    fn process_batch_parallel_exports_single_images() {
        let base = std::env::temp_dir().join("pixelar_r_batch_test");
        let in_dir = base.join("in");
        let out_dir = base.join("out");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&in_dir).expect("create in_dir");

        let mut img = RgbaImage::from_pixel(32, 32, Rgba([255, 0, 255, 255]));
        for y in 8..24 {
            for x in 8..24 {
                img.put_pixel(x, y, Rgba([40, 180, 90, 255]));
            }
        }
        img.save_with_format(in_dir.join("slime.png"), ImageFormat::Png)
            .expect("save input");

        let cfg = PixelarConfig {
            target_width: 16,
            target_height: 16,
            max_colors: Some(8),
            ..PixelarConfig::default()
        };
        let report = process_batch_parallel(&in_dir, &out_dir, &cfg, false).expect("batch ok");
        assert_eq!(report.succeeded(), 1);
        assert_eq!(report.failed(), 0);
        assert!(out_dir.join("spr_slime_16x16.png").is_file());

        let _ = fs::remove_dir_all(&base);
    }
}
