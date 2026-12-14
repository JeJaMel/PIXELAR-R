//! Exportador nativo para **Godot 4** (`.png.import` pixel-perfect y recursos `SpriteFrames` `.tres`).
//!
//! - Genera archivos `<imagen>.png.import` con `compress/mode=0` (Lossless), `mipmaps/generate=false`,
//!   `detect_3d/compress_to=0` y soporte automático de `compress/normal_map=1` en mapas `*_n.png`
//!   (Godot 4 comparte la convención OpenGL Y+ de `pixelar-core::lighting`).
//! - Genera recursos `<anim>.tres` (`format=3`, `SpriteFrames` con sub-recursos `AtlasTexture`)
//!   compatibles con tiras `N×1`, grillas 2D `cols×rows` y múltiples clips/tags (`idle`, `walk`, etc.).

use crate::spritesheet::SheetAnimMetadata;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

/// Tipo de textura para parametrizar el archivo `.import` de Godot 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GodotTextureKind {
    Sprite,
    NormalMap,
    EmissionMask,
    IndexedOrLut,
}

/// Resuelve la ruta `res://...` de un archivo buscando `project.godot` hacia arriba en el árbol.
/// Si se proporciona `explicit_res_dir` (ej. `"res://assets/sprites"`), se usa directamente.
pub fn resolve_godot_res_path(asset_path: &Path, explicit_res_dir: Option<&str>) -> String {
    let fname = asset_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("sprite.png");

    if let Some(dir) = explicit_res_dir {
        let trimmed = dir.trim().trim_end_matches('/');
        if trimmed.starts_with("res://") {
            return format!("{trimmed}/{fname}");
        }
        let clean = trimmed.trim_start_matches('/');
        return if clean.is_empty() {
            format!("res://{fname}")
        } else {
            format!("res://{clean}/{fname}")
        };
    }

    let mut cur = asset_path.parent();
    while let Some(dir) = cur {
        if dir.join("project.godot").is_file() {
            if let Ok(rel) = asset_path.strip_prefix(dir) {
                let rel_str = rel.to_string_lossy().replace('\\', "/");
                return format!("res://{rel_str}");
            }
            break;
        }
        cur = dir.parent();
    }

    format!("res://{fname}")
}

/// Genera el contenido de `<archivo>.png.import` para Godot 4 (CompressedTexture2D sin pérdida).
pub fn build_godot_import_content(res_source_file: &str, kind: GodotTextureKind) -> String {
    let normal_map_flag = if kind == GodotTextureKind::NormalMap {
        1
    } else {
        0
    };
    let fix_alpha_border = false;

    format!(
        "[remap]\n\n\
importer=\"texture\"\n\
type=\"CompressedTexture2D\"\n\n\
[deps]\n\n\
source_file=\"{res_source_file}\"\n\n\
[params]\n\n\
compress/mode=0\n\
compress/high_quality=false\n\
compress/lossy_quality=0.7\n\
compress/hdr_compression=1\n\
compress/normal_map={normal_map_flag}\n\
compress/channel_pack=0\n\
mipmaps/generate=false\n\
mipmaps/limit=-1\n\
roughness/mode=0\n\
roughness/src_normal=\"\"\n\
process/fix_alpha_border={fix_alpha_border}\n\
process/premult_alpha=false\n\
process/normal_map_invert_y=false\n\
process/hdr_as_srgb=false\n\
process/hdr_clamp_exposure=false\n\
process/size_limit=0\n\
detect_3d/compress_to=0\n"
    )
}

/// Escribe `<png_path>.import` junto al PNG exportado.
pub fn write_godot_import_file(
    png_path: &Path,
    kind: GodotTextureKind,
    explicit_res_dir: Option<&str>,
) -> Result<PathBuf, String> {
    let res_path = resolve_godot_res_path(png_path, explicit_res_dir);
    let content = build_godot_import_content(&res_path, kind);
    let import_path = PathBuf::from(format!("{}.import", png_path.display()));
    if let Some(parent) = import_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("Error creando carpeta Godot: {e}"))?;
        }
    }
    fs::write(&import_path, content)
        .map_err(|e| format!("Error escribiendo {}: {e}", import_path.display()))?;
    Ok(import_path)
}

fn sanitize_anim_name(raw: &str) -> String {
    let mut out = String::new();
    let mut last_u = true;
    for ch in raw.trim().to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            last_u = false;
        } else if !last_u {
            out.push('_');
            last_u = true;
        }
    }
    let clean = out.trim_matches('_');
    if clean.is_empty() {
        "default".to_string()
    } else {
        clean.to_string()
    }
}

/// Construye un recurso Godot 4 `SpriteFrames` (`format=3`) con `AtlasTexture` por frame.
///
/// Soporta tanto tiras `N×1` como grillas 2D `cols×rows` y múltiples clips/tags definidos en `meta.clips`.
pub fn build_godot_spriteframes_tres(sheet_res_path: &str, meta: &SheetAnimMetadata) -> String {
    let frame_count = meta.frame_count.max(1);
    let cols = meta.cols.max(1) as usize;
    let fw = meta.frame_width.max(1);
    let fh = meta.frame_height.max(1);
    let load_steps = frame_count + 2;

    let mut out = String::with_capacity(frame_count * 180 + 512);
    let _ = writeln!(
        out,
        "[gd_resource type=\"SpriteFrames\" load_steps={load_steps} format=3]\n"
    );
    let _ = writeln!(
        out,
        "[ext_resource type=\"Texture2D\" path=\"{sheet_res_path}\" id=\"1_sheet\"]\n"
    );

    for idx in 0..frame_count {
        let col = (idx % cols) as u32;
        let row = (idx / cols) as u32;
        let rx = col * fw;
        let ry = row * fh;
        let _ = writeln!(
            out,
            "[sub_resource type=\"AtlasTexture\" id=\"AtlasTexture_{idx}\"]\n\
atlas = ExtResource(\"1_sheet\")\n\
region = Rect2({rx}, {ry}, {fw}, {fh})\n"
        );
    }

    out.push_str("[resource]\nanimations = [");

    // Construir lista de animaciones: clips con nombre si existen, o un clip "default" con todos los frames
    let anims: Vec<(String, usize, usize, u32, bool)> = if !meta.clips.is_empty() {
        meta.clips
            .iter()
            .map(|c| {
                let from = c.from.min(frame_count - 1);
                let to = c.to.clamp(from, frame_count - 1);
                let fps = if c.fps == 0 { meta.fps.max(1) } else { c.fps.clamp(1, 60) };
                (sanitize_anim_name(&c.name), from, to, fps, c.loop_time)
            })
            .collect()
    } else {
        vec![(
            "default".to_string(),
            0,
            frame_count - 1,
            meta.fps.clamp(1, 60),
            meta.loop_time,
        )]
    };

    for (ai, (name, from, to, fps, loop_time)) in anims.iter().enumerate() {
        if ai > 0 {
            out.push_str(", ");
        }
        out.push_str("{\n\"frames\": [");
        for (fi, frame_idx) in (*from..=*to).enumerate() {
            if fi > 0 {
                out.push_str(", ");
            }
            let _ = write!(
                out,
                "{{\n\"duration\": 1.0,\n\"texture\": SubResource(\"AtlasTexture_{frame_idx}\")\n}}"
            );
        }
        let _ = write!(
            out,
            "],\n\"loop\": {},\n\"name\": &\"{name}\",\n\"speed\": {:.1}\n}}",
            if *loop_time { "true" } else { "false" },
            *fps as f32
        );
    }

    out.push_str("]\n");
    out
}

/// Genera el nombre del recurso `.tres` a partir del nombre del Sprite Sheet (`spr_hero_sheet_4x2.png` -> `spr_hero.tres`).
pub fn build_godot_tres_filename(sheet_filename: &str) -> String {
    let stem = Path::new(sheet_filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("spr_anim");
    let clean_stem = if let Some(pos) = stem.rfind("_sheet_") {
        let suffix = &stem[pos + 7..];
        let is_grid = suffix
            .split_once('x')
            .map(|(a, b)| !a.is_empty() && !b.is_empty() && a.chars().all(|c| c.is_ascii_digit()) && b.chars().all(|c| c.is_ascii_digit()))
            .unwrap_or(false);
        if is_grid && pos > 0 {
            &stem[..pos]
        } else {
            stem
        }
    } else {
        stem
    };
    format!("{clean_stem}.tres")
}

/// Escribe el recurso `SpriteFrames` `.tres` junto al PNG del Sprite Sheet.
pub fn write_godot_spriteframes_tres(
    sheet_png_path: &Path,
    meta: &SheetAnimMetadata,
    explicit_res_dir: Option<&str>,
) -> Result<PathBuf, String> {
    let res_path = resolve_godot_res_path(sheet_png_path, explicit_res_dir);
    let content = build_godot_spriteframes_tres(&res_path, meta);
    let fname = sheet_png_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("spr_anim.png");
    let tres_name = build_godot_tres_filename(fname);
    let tres_path = sheet_png_path
        .parent()
        .map(|p| p.join(&tres_name))
        .unwrap_or_else(|| PathBuf::from(&tres_name));
    if let Some(parent) = tres_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("Error creando carpeta Godot: {e}"))?;
        }
    }
    fs::write(&tres_path, content)
        .map_err(|e| format!("Error escribiendo {}: {e}", tres_path.display()))?;
    Ok(tres_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Alignment;
    use crate::spritesheet::{build_sheet_anim_metadata, AnimationClipTag};

    #[test]
    fn godot_import_configures_lossless_and_normal_map_flags() {
        let sprite_imp = build_godot_import_content("res://sprites/hero.png", GodotTextureKind::Sprite);
        assert!(sprite_imp.contains("compress/mode=0"));
        assert!(sprite_imp.contains("mipmaps/generate=false"));
        assert!(sprite_imp.contains("compress/normal_map=0"));

        let normal_imp = build_godot_import_content("res://sprites/hero_n.png", GodotTextureKind::NormalMap);
        assert!(normal_imp.contains("compress/normal_map=1"));
        assert!(normal_imp.contains("process/normal_map_invert_y=false"));
    }

    #[test]
    fn godot_spriteframes_tres_generates_2d_grid_regions_and_named_clips() {
        let meta = build_sheet_anim_metadata(
            "spr_knight_sheet_3x2.png",
            5,
            3,
            2,
            32,
            32,
            64,
            Alignment::BottomCenter,
            10,
            true,
            vec![
                AnimationClipTag {
                    name: "idle".to_string(),
                    from: 0,
                    to: 2,
                    fps: 8,
                    loop_time: true,
                },
                AnimationClipTag {
                    name: "attack".to_string(),
                    from: 3,
                    to: 4,
                    fps: 12,
                    loop_time: false,
                },
            ],
        );

        let tres = build_godot_spriteframes_tres("res://art/spr_knight_sheet_3x2.png", &meta);
        assert!(tres.contains("load_steps=7 format=3"));
        // Frame 3 -> col 0, row 1 -> Rect2(0, 32, 32, 32)
        assert!(tres.contains("region = Rect2(0, 32, 32, 32)"));
        // Frame 4 -> col 1, row 1 -> Rect2(32, 32, 32, 32)
        assert!(tres.contains("region = Rect2(32, 32, 32, 32)"));
        assert!(tres.contains("\"name\": &\"idle\""));
        assert!(tres.contains("\"name\": &\"attack\""));
        assert!(tres.contains("\"loop\": false"));
        assert_eq!(build_godot_tres_filename("spr_knight_sheet_3x2.png"), "spr_knight.tres");
    }

    #[test]
    fn resolve_godot_res_path_detects_project_godot_root() {
        let root = std::env::temp_dir().join("pixelar_godot_proj_test");
        let sprites_dir = root.join("assets").join("sprites");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&sprites_dir).expect("mkdir");
        fs::write(root.join("project.godot"), "[application]\n").expect("project.godot");
        let png = sprites_dir.join("spr_slime_32x32.png");

        let res = resolve_godot_res_path(&png, None);
        assert_eq!(res, "res://assets/sprites/spr_slime_32x32.png");

        let _ = fs::remove_dir_all(&root);
    }
}
