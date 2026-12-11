//! Presets JSON reutilizables compatibles 1:1 con los archivos en `presets/`.

use crate::config::PixelarConfig;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresetFile {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub config: PixelarConfig,
}

pub fn load_preset(path: &Path) -> Result<PixelarConfig, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("No se pudo leer preset {}: {e}", path.display()))?;
    if let Ok(wrapped) = serde_json::from_str::<PresetFile>(&text) {
        return Ok(wrapped.config);
    }
    serde_json::from_str::<PixelarConfig>(&text)
        .map_err(|e| format!("JSON inválido en {}: {e}", path.display()))
}

pub fn save_preset(
    cfg: &PixelarConfig,
    path: &Path,
    name: Option<&str>,
    description: &str,
) -> Result<PathBuf, String> {
    let out = if path.extension().and_then(|e| e.to_str()) == Some("json") {
        path.to_path_buf()
    } else {
        path.with_extension("json")
    };
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("Error creando directorio: {e}"))?;
        }
    }
    let stem = out.file_stem().and_then(|s| s.to_str()).unwrap_or("preset");
    let file = PresetFile {
        name: name.unwrap_or(stem).to_string(),
        description: description.to_string(),
        config: cfg.clone(),
    };
    let json = serde_json::to_string_pretty(&file).map_err(|e| format!("Error JSON: {e}"))?;
    fs::write(&out, format!("{json}\n")).map_err(|e| format!("Error guardando preset: {e}"))?;
    Ok(out)
}
