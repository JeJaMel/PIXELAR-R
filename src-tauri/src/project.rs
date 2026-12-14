//! Native `.pixelar` project file format (lossless JSON + embedded PNG frames).
//!
//! Preserves the exact edited pixel buffer(s), full `PixelarConfig`, optional
//! original source image reference, and editor UI state so reopening a `.pixelar`
//! file restores everything identically without re-running pixelization.

use base64::Engine as _;
use image::{ImageFormat, RgbaImage};
use pixelar_core::config::PixelarConfig;
use pixelar_core::spritesheet::AnimationClipTag;
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use std::path::{Path, PathBuf};

pub const PROJECT_VERSION: u32 = 2;

fn default_fps() -> u32 {
    8
}
fn default_primary() -> String {
    "#100e18".to_string()
}
fn default_secondary() -> String {
    "#ffffff".to_string()
}
fn default_brush() -> u32 {
    1
}
fn default_true() -> bool {
    true
}
fn default_opacity() -> u8 {
    100
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectFramePng {
    pub width: u32,
    pub height: u32,
    pub png_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectLayerPng {
    pub name: String,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default = "default_opacity")]
    pub opacity: u8,
    pub width: u32,
    pub height: u32,
    pub png_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PixelarProjectFile {
    pub version: u32,
    pub mode: String, // "single" | "sheet" | "background"
    pub unity_filename: String,
    pub config: PixelarConfig,
    pub source_path: Option<String>,
    pub width: u32,
    pub height: u32,
    pub canvas_png_b64: Option<String>,
    #[serde(default)]
    pub layers: Vec<ProjectLayerPng>,
    #[serde(default)]
    pub active_layer_idx: usize,
    #[serde(default)]
    pub frames: Vec<ProjectFramePng>,
    #[serde(default = "default_fps")]
    pub fps: u32,
    #[serde(default)]
    pub anim_idx: usize,
    #[serde(default = "default_primary")]
    pub primary_color: String,
    #[serde(default = "default_secondary")]
    pub secondary_color: String,
    #[serde(default = "default_brush")]
    pub brush_size: u32,
    #[serde(default)]
    pub show_grid: bool,
    #[serde(default)]
    pub anim_clips: Vec<AnimationClipTag>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaveProjectFrameInput {
    pub width: u32,
    pub height: u32,
    pub rgba_b64: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaveProjectLayerInput {
    pub name: String,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default = "default_opacity")]
    pub opacity: u8,
    pub width: u32,
    pub height: u32,
    pub rgba_b64: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaveProjectRequest {
    pub output_path: String,
    pub mode: String,
    pub unity_filename: String,
    pub config: PixelarConfig,
    pub source_path: Option<String>,
    pub width: u32,
    pub height: u32,
    pub rgba_b64: Option<String>,
    #[serde(default)]
    pub layers: Vec<SaveProjectLayerInput>,
    #[serde(default)]
    pub active_layer_idx: usize,
    #[serde(default)]
    pub frames: Vec<SaveProjectFrameInput>,
    #[serde(default = "default_fps")]
    pub fps: u32,
    #[serde(default)]
    pub anim_idx: usize,
    #[serde(default = "default_primary")]
    pub primary_color: String,
    #[serde(default = "default_secondary")]
    pub secondary_color: String,
    #[serde(default = "default_brush")]
    pub brush_size: u32,
    #[serde(default)]
    pub show_grid: bool,
    #[serde(default)]
    pub anim_clips: Vec<AnimationClipTag>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SaveProjectResponse {
    pub path: String,
    pub filename: String,
    pub width: u32,
    pub height: u32,
    pub thumb_png_b64: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LoadedFrameRgba {
    pub width: u32,
    pub height: u32,
    pub rgba_b64: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LoadedLayerRgba {
    pub name: String,
    pub visible: bool,
    pub opacity: u8,
    pub width: u32,
    pub height: u32,
    pub rgba_b64: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LoadProjectResponse {
    pub path: String,
    pub filename: String,
    pub mode: String,
    pub unity_filename: String,
    pub config: PixelarConfig,
    pub source_path: Option<String>,
    pub source_filename: Option<String>,
    pub source_width: Option<u32>,
    pub source_height: Option<u32>,
    pub source_preview_png_b64: Option<String>,
    pub width: u32,
    pub height: u32,
    pub rgba_b64: Option<String>,
    pub layers: Vec<LoadedLayerRgba>,
    pub active_layer_idx: usize,
    pub frames: Vec<LoadedFrameRgba>,
    pub palette: Vec<String>,
    pub color_count: usize,
    pub thumb_png_b64: String,
    pub fps: u32,
    pub anim_idx: usize,
    pub primary_color: String,
    pub secondary_color: String,
    pub brush_size: u32,
    pub show_grid: bool,
    pub anim_clips: Vec<AnimationClipTag>,
}

fn rgba_b64_to_image(width: u32, height: u32, rgba_b64: &str) -> Result<RgbaImage, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(rgba_b64)
        .map_err(|e| format!("Base64 RGBA inválido: {e}"))?;
    RgbaImage::from_raw(width, height, bytes)
        .ok_or_else(|| "Dimensiones RGBA no coinciden al guardar proyecto.".to_string())
}

fn encode_png_b64(img: &RgbaImage) -> Result<String, String> {
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, ImageFormat::Png)
        .map_err(|e| format!("Error codificando PNG del proyecto: {e}"))?;
    Ok(base64::engine::general_purpose::STANDARD.encode(buf.into_inner()))
}

fn decode_png_b64(png_b64: &str) -> Result<RgbaImage, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(png_b64)
        .map_err(|e| format!("Base64 PNG inválido en proyecto: {e}"))?;
    let dyn_img = image::load_from_memory_with_format(&bytes, ImageFormat::Png)
        .map_err(|e| format!("PNG interno corrupto en proyecto: {e}"))?;
    Ok(dyn_img.to_rgba8())
}

fn extract_palette(img: &RgbaImage, max_colors: usize) -> (Vec<String>, usize) {
    let (colors, total) = pixelar_core::palette_swap::extract_unique_rgb_colors(img, max_colors);
    let hex_list = colors
        .into_iter()
        .map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"))
        .collect();
    (hex_list, total)
}

pub fn save_project_to_disk(req: SaveProjectRequest) -> Result<(PathBuf, SaveProjectResponse), String> {
    let mut out_path = PathBuf::from(&req.output_path);
    if out_path.extension().and_then(|s| s.to_str()) != Some("pixelar") {
        out_path.set_extension("pixelar");
    }
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("No se pudo crear la carpeta destino: {e}"))?;
        }
    }

    let mut thumb_img: Option<RgbaImage> = None;
    let canvas_png_b64 = if let Some(ref b64) = req.rgba_b64 {
        if req.width > 0 && req.height > 0 {
            let img = rgba_b64_to_image(req.width, req.height, b64)?;
            let encoded = encode_png_b64(&img)?;
            thumb_img = Some(img);
            Some(encoded)
        } else {
            None
        }
    } else {
        None
    };

    let mut layers_png = Vec::with_capacity(req.layers.len());
    for l in &req.layers {
        let img = rgba_b64_to_image(l.width, l.height, &l.rgba_b64)?;
        let png_b64 = encode_png_b64(&img)?;
        layers_png.push(ProjectLayerPng {
            name: l.name.clone(),
            visible: l.visible,
            opacity: l.opacity.min(100),
            width: l.width,
            height: l.height,
            png_b64,
        });
    }

    let mut frames_png = Vec::with_capacity(req.frames.len());
    for f in &req.frames {
        let img = rgba_b64_to_image(f.width, f.height, &f.rgba_b64)?;
        let png_b64 = encode_png_b64(&img)?;
        if thumb_img.is_none() {
            thumb_img = Some(img);
        }
        frames_png.push(ProjectFramePng {
            width: f.width,
            height: f.height,
            png_b64,
        });
    }

    let thumb_png_b64 = match thumb_img {
        Some(ref img) => encode_png_b64(img)?,
        None => {
            let empty = RgbaImage::new(req.width.max(1), req.height.max(1));
            encode_png_b64(&empty)?
        }
    };

    let project = PixelarProjectFile {
        version: PROJECT_VERSION,
        mode: req.mode,
        unity_filename: req.unity_filename,
        config: req.config,
        source_path: req.source_path,
        width: req.width,
        height: req.height,
        canvas_png_b64,
        layers: layers_png,
        active_layer_idx: req.active_layer_idx,
        frames: frames_png,
        fps: req.fps,
        anim_idx: req.anim_idx,
        primary_color: req.primary_color,
        secondary_color: req.secondary_color,
        brush_size: req.brush_size,
        show_grid: req.show_grid,
        anim_clips: req.anim_clips,
    };

    let json = serde_json::to_string_pretty(&project)
        .map_err(|e| format!("Error serializando proyecto .pixelar: {e}"))?;
    std::fs::write(&out_path, json)
        .map_err(|e| format!("Error escribiendo archivo .pixelar: {e}"))?;

    let filename = out_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("proyecto.pixelar")
        .to_string();

    let resp = SaveProjectResponse {
        path: out_path.to_string_lossy().to_string(),
        filename,
        width: req.width,
        height: req.height,
        thumb_png_b64,
    };
    Ok((out_path, resp))
}

pub struct LoadedProjectDisk {
    pub project: PixelarProjectFile,
    pub canvas_img: Option<RgbaImage>,
    pub layer_imgs: Vec<(String, bool, u8, RgbaImage)>,
    pub frame_imgs: Vec<RgbaImage>,
}

pub fn load_project_from_disk(path: &Path) -> Result<LoadedProjectDisk, String> {
    if !path.is_file() {
        return Err(format!("El proyecto no existe en disco: {}", path.display()));
    }
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("No se pudo leer el proyecto .pixelar: {e}"))?;
    let project: PixelarProjectFile = serde_json::from_str(&raw)
        .map_err(|e| format!("Archivo .pixelar inválido o corrupto: {e}"))?;

    let canvas_img = match project.canvas_png_b64.as_deref() {
        Some(b64) => Some(decode_png_b64(b64)?),
        None => None,
    };

    let mut layer_imgs = Vec::with_capacity(project.layers.len());
    for l in &project.layers {
        layer_imgs.push((
            l.name.clone(),
            l.visible,
            l.opacity.min(100),
            decode_png_b64(&l.png_b64)?,
        ));
    }

    let mut frame_imgs = Vec::with_capacity(project.frames.len());
    for f in &project.frames {
        frame_imgs.push(decode_png_b64(&f.png_b64)?);
    }

    Ok(LoadedProjectDisk {
        project,
        canvas_img,
        layer_imgs,
        frame_imgs,
    })
}

pub fn build_load_response(
    norm_path: &Path,
    disk: LoadedProjectDisk,
    source_meta: Option<(String, u32, u32, String)>,
) -> Result<LoadProjectResponse, String> {
    let LoadedProjectDisk {
        project,
        canvas_img,
        layer_imgs,
        frame_imgs,
    } = disk;

    let active_for_palette = canvas_img.as_ref().or_else(|| frame_imgs.first());
    let (palette, color_count) = match active_for_palette {
        Some(img) => extract_palette(img, 64),
        None => (Vec::new(), 0),
    };
    let thumb_png_b64 = match active_for_palette {
        Some(img) => encode_png_b64(img)?,
        None => encode_png_b64(&RgbaImage::new(project.width.max(1), project.height.max(1)))?,
    };

    let rgba_b64 = canvas_img
        .as_ref()
        .map(|img| base64::engine::general_purpose::STANDARD.encode(img.as_raw()));

    let layers = layer_imgs
        .into_iter()
        .map(|(name, visible, opacity, img)| LoadedLayerRgba {
            name,
            visible,
            opacity,
            width: img.width(),
            height: img.height(),
            rgba_b64: base64::engine::general_purpose::STANDARD.encode(img.as_raw()),
        })
        .collect();

    let frames = frame_imgs
        .iter()
        .map(|img| LoadedFrameRgba {
            width: img.width(),
            height: img.height(),
            rgba_b64: base64::engine::general_purpose::STANDARD.encode(img.as_raw()),
        })
        .collect();

    let filename = norm_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("proyecto.pixelar")
        .to_string();

    let (source_filename, source_width, source_height, source_preview_png_b64) = match source_meta {
        Some((sf, sw, sh, sp)) => (Some(sf), Some(sw), Some(sh), Some(sp)),
        None => (None, None, None, None),
    };

    Ok(LoadProjectResponse {
        path: norm_path.to_string_lossy().to_string(),
        filename,
        mode: project.mode,
        unity_filename: project.unity_filename,
        config: project.config,
        source_path: project.source_path,
        source_filename,
        source_width,
        source_height,
        source_preview_png_b64,
        width: project.width,
        height: project.height,
        rgba_b64,
        layers,
        active_layer_idx: project.active_layer_idx,
        frames,
        palette,
        color_count,
        thumb_png_b64,
        fps: project.fps,
        anim_idx: project.anim_idx,
        primary_color: project.primary_color,
        secondary_color: project.secondary_color,
        brush_size: project.brush_size,
        show_grid: project.show_grid,
        anim_clips: project.anim_clips,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn roundtrip_single_project_preserves_pixels_layers_and_config() {
        let mut img = RgbaImage::from_pixel(8, 8, Rgba([0, 0, 0, 0]));
        img.put_pixel(3, 4, Rgba([255, 220, 40, 255]));
        let rgba_b64 = base64::engine::general_purpose::STANDARD.encode(img.as_raw());

        let mut fx = RgbaImage::from_pixel(8, 8, Rgba([0, 0, 0, 0]));
        fx.put_pixel(5, 2, Rgba([40, 230, 255, 255]));
        let fx_b64 = base64::engine::general_purpose::STANDARD.encode(fx.as_raw());

        let cfg = PixelarConfig {
            target_width: 8,
            target_height: 8,
            cleanup_orphans: true,
            adjust_colors: true,
            contrast: 15,
            saturation: 20,
            ..PixelarConfig::default()
        };

        let tmp = std::env::temp_dir().join("pixelar_test_roundtrip_v2.pixelar");
        let req = SaveProjectRequest {
            output_path: tmp.to_string_lossy().to_string(),
            mode: "single".to_string(),
            unity_filename: "spr_hero_8x8.png".to_string(),
            config: cfg,
            source_path: None,
            width: 8,
            height: 8,
            rgba_b64: Some(rgba_b64.clone()),
            layers: vec![
                SaveProjectLayerInput {
                    name: "Base".to_string(),
                    visible: true,
                    opacity: 100,
                    width: 8,
                    height: 8,
                    rgba_b64,
                },
                SaveProjectLayerInput {
                    name: "VFX".to_string(),
                    visible: true,
                    opacity: 80,
                    width: 8,
                    height: 8,
                    rgba_b64: fx_b64,
                },
            ],
            active_layer_idx: 1,
            frames: Vec::new(),
            fps: 8,
            anim_idx: 0,
            primary_color: "#ffdc28".to_string(),
            secondary_color: "#ffffff".to_string(),
            brush_size: 2,
            show_grid: true,
            anim_clips: Vec::new(),
        };

        let (saved_path, save_resp) = save_project_to_disk(req).expect("save ok");
        assert_eq!(save_resp.width, 8);

        let disk = load_project_from_disk(&saved_path).expect("load ok");
        assert_eq!(disk.project.version, PROJECT_VERSION);
        assert_eq!(disk.project.unity_filename, "spr_hero_8x8.png");
        assert!(disk.project.config.cleanup_orphans);
        assert!(disk.project.config.adjust_colors);
        assert_eq!(disk.project.config.contrast, 15);
        assert_eq!(disk.project.brush_size, 2);
        assert!(disk.project.show_grid);
        assert!(disk.frame_imgs.is_empty());
        assert_eq!(disk.layer_imgs.len(), 2);
        assert_eq!(disk.layer_imgs[1].0, "VFX");
        assert_eq!(disk.layer_imgs[1].2, 80);
        assert_eq!(disk.layer_imgs[1].3.get_pixel(5, 2).0, [40, 230, 255, 255]);
        assert_eq!(disk.project.active_layer_idx, 1);

        let c = disk.canvas_img.expect("canvas present");
        assert_eq!(c.get_pixel(3, 4).0, [255, 220, 40, 255]);
        assert_eq!(c.get_pixel(0, 0).0, [0, 0, 0, 0]);

        let _ = std::fs::remove_file(&saved_path);
    }
}
