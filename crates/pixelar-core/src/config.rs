//! Configuración base del pipeline de PIXELAR-R (compatible 1:1 con los presets JSON).

use crate::lighting::LightingConfig;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum Alignment {
    #[default]
    BottomCenter,
    Center,
}


#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum BackgroundMode {
    #[default]
    FloodFill,
    Rembg,
}


#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum SamplingMode {
    Nearest,
    BlockCenter,
    #[default]
    Dominant,
    AutoGrid,
}


#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum OutlineMode {
    #[default]
    None,
    Black,
    DarkAuto,
}


#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum DitherMode {
    #[default]
    None,
    Bayer2x2,
    Bayer4x4,
}


#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum BackgroundFitMode {
    #[default]
    Cover,
    Contain,
    Stretch,
}


#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum SheetLayout {
    #[default]
    Horizontal,
    Compact2d,
    FixedCols,
}


#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PixelarConfig {
    pub target_width: u32,
    pub target_height: u32,
    pub pixels_per_unit: u32,
    pub alignment: Alignment,
    pub padding: u32,

    pub remove_background: bool,
    pub bg_mode: BackgroundMode,
    pub bg_tolerance: u32,
    pub despill: bool,
    pub erode_edges: u32,
    pub remove_interior_holes: bool,

    pub sampling_mode: SamplingMode,
    pub alpha_threshold: u8,
    pub max_colors: Option<usize>,
    pub palette_path: Option<PathBuf>,
    pub outline_mode: OutlineMode,

    pub cleanup_orphans: bool,
    pub adjust_colors: bool,
    pub contrast: i32,
    pub saturation: i32,

    pub is_background_mode: bool,
    pub bg_fit_mode: BackgroundFitMode,
    pub dither_mode: DitherMode,
    pub dither_strength: u8,
    pub tileable_x: bool,
    pub seamless_x: bool,
    pub seamless_y: bool,
    pub seamless_blend: u8,

    pub sheet_layout: SheetLayout,
    pub sheet_columns: u32,
    pub export_anim_meta: bool,
    pub anim_fps: u32,
    pub anim_loop: bool,

    pub lighting: LightingConfig,
}

impl Default for PixelarConfig {
    fn default() -> Self {
        Self {
            target_width: 64,
            target_height: 64,
            pixels_per_unit: 64,
            alignment: Alignment::BottomCenter,
            padding: 0,
            remove_background: true,
            bg_mode: BackgroundMode::FloodFill,
            bg_tolerance: 30,
            despill: true,
            erode_edges: 0,
            remove_interior_holes: false,
            sampling_mode: SamplingMode::AutoGrid,
            alpha_threshold: 110,
            max_colors: Some(24),
            palette_path: None,
            outline_mode: OutlineMode::None,
            cleanup_orphans: false,
            adjust_colors: false,
            contrast: 0,
            saturation: 0,
            is_background_mode: false,
            bg_fit_mode: BackgroundFitMode::Cover,
            dither_mode: DitherMode::None,
            dither_strength: 35,
            tileable_x: false,
            seamless_x: false,
            seamless_y: false,
            seamless_blend: 20,
            sheet_layout: SheetLayout::Horizontal,
            sheet_columns: 4,
            export_anim_meta: true,
            anim_fps: 8,
            anim_loop: true,
            lighting: LightingConfig::default(),
        }
    }
}
