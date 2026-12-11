//! BYOK (Bring Your Own Key) AI Copilot backend for PIXELAR-R.
//!
//! Each user provides their own API key, provider, model, and optional custom endpoint,
//! persisted locally in `<project_root>/.pixelar_ai.json` (git-ignored).
//! Requests go directly from the user's machine to their configured provider.

use base64::Engine as _;
use image::RgbaImage;
use pixelar_core::{editor::PixelEditorState, pipeline::export_png};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

fn shared_http_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    if let Some(c) = CLIENT.get() {
        return Ok(c);
    }
    let built = reqwest::Client::builder()
        .timeout(Duration::from_secs(45))
        .build()
        .map_err(|e| format!("Error creando cliente HTTP: {e}"))?;
    Ok(CLIENT.get_or_init(|| built))
}

const AI_CONFIG_FILENAME: &str = ".pixelar_ai.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiConfig {
    pub provider: String, // "gemini" | "opencode" | "opencode_free" | "custom"
    pub api_key: String,
    pub model: String,
    pub base_url: Option<String>,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            provider: "gemini".to_string(),
            api_key: String::new(),
            model: "gemini-2.5-flash".to_string(),
            base_url: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AiConfigStatus {
    pub configured: bool,
    pub provider: String,
    pub model: String,
    pub base_url: Option<String>,
    pub has_api_key: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaveAiConfigInput {
    pub provider: String,
    pub api_key: String,
    pub model: String,
    pub base_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SelectionRect {
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChatHistoryItem {
    pub role: String, // "user" | "assistant"
    pub content: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AiChatRequest {
    pub message: String,
    pub width: u32,
    pub height: u32,
    pub rgba_b64: Option<String>,
    pub selection: Option<SelectionRect>,
    pub palette: Vec<String>,
    pub unity_filename: String,
    #[serde(default)]
    pub history: Vec<ChatHistoryItem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AiChatResponse {
    pub reply: String,
    pub modified: bool,
    pub width: u32,
    pub height: u32,
    pub rgba_b64: Option<String>,
    pub palette: Option<Vec<String>>,
    pub exported_path: Option<String>,
    pub actions_applied: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct ModelPlan {
    #[serde(default)]
    reply: String,
    #[serde(default)]
    actions: Vec<Value>,
}

fn config_path(root: &Path) -> PathBuf {
    root.join(AI_CONFIG_FILENAME)
}

pub fn load_ai_config(root: &Path) -> AiConfig {
    let p = config_path(root);
    if let Ok(raw) = std::fs::read_to_string(&p) {
        if let Ok(cfg) = serde_json::from_str::<AiConfig>(&raw) {
            return cfg;
        }
    }
    AiConfig::default()
}

pub fn to_status(cfg: &AiConfig) -> AiConfigStatus {
    let has_key = !cfg.api_key.trim().is_empty();
    let has_url = cfg
        .base_url
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    let configured = match cfg.provider.as_str() {
        "opencode_free" => !cfg.model.trim().is_empty(),
        "custom" => has_url && !cfg.model.trim().is_empty(),
        _ => has_key && !cfg.model.trim().is_empty(),
    };
    AiConfigStatus {
        configured,
        provider: cfg.provider.clone(),
        model: cfg.model.clone(),
        base_url: cfg.base_url.clone(),
        has_api_key: has_key,
    }
}

pub fn save_ai_config(root: &Path, input: SaveAiConfigInput) -> Result<AiConfigStatus, String> {
    let prev = load_ai_config(root);
    let provider = input.provider.trim().to_string();
    let model = input.model.trim().to_string();
    let base_url = input
        .base_url
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    // Keep existing key if user left key blank while updating model/url for the same provider
    let api_key = if input.api_key.trim().is_empty() && prev.provider == provider {
        prev.api_key
    } else {
        input.api_key.trim().to_string()
    };

    let next = AiConfig {
        provider,
        api_key,
        model,
        base_url,
    };

    let serialized = serde_json::to_string_pretty(&next)
        .map_err(|e| format!("Error serializando configuración IA: {e}"))?;
    std::fs::write(config_path(root), serialized)
        .map_err(|e| format!("Error guardando {AI_CONFIG_FILENAME}: {e}"))?;

    Ok(to_status(&next))
}

fn parse_hex_rgb(hex: &str) -> Option<[u8; 3]> {
    let s = hex.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some([r, g, b])
}

fn extract_hex_palette(img: &RgbaImage, max_colors: usize) -> Vec<String> {
    let mut unique: Vec<[u8; 3]> = Vec::with_capacity(max_colors.min(64));
    for px in img.as_raw().as_chunks::<4>().0 {
        if px[3] > 0 {
            let rgb = [px[0], px[1], px[2]];
            if !unique.contains(&rgb) {
                unique.push(rgb);
                if unique.len() >= max_colors {
                    break;
                }
            }
        }
    }
    unique.sort_unstable();
    unique
        .into_iter()
        .map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"))
        .collect()
}

fn build_system_prompt(req: &AiChatRequest) -> String {
    let sel_desc = match &req.selection {
        Some(s) => format!("active selection box ({}, {}) to ({}, {})", s.x0, s.y0, s.x1, s.y1),
        None => "no selection (operations apply to the full canvas)".to_string(),
    };
    let pal = if req.palette.is_empty() {
        "(empty)".to_string()
    } else {
        req.palette.iter().take(24).cloned().collect::<Vec<_>>().join(", ")
    };

    format!(
        r##"You are the built-in Pixel Art Copilot for PIXELAR-R (Rust + Unity 2D Pixel Art Studio).
You do NOT regenerate or re-imagine sprites from scratch; instead, you orchestrate deterministic pixel-level operations on the active RGBA canvas.

Canvas context:
- Size: {}x{} px
- Selection: {}
- Current palette (hex): {}
- Suggested Unity filename: {}

Respond ONLY with a valid JSON object (no markdown fences, no extra prose) matching this schema:
{{
  "reply": "Brief, helpful response in the user's language",
  "actions": [ ... ]
}}

Supported actions (use an empty array [] if the user is just asking a question):
1. {{ "op": "wave_region", "amplitude": <int, e.g. 1..6>, "phase": <float radians, default 0.0> }}
2. {{ "op": "shift_region", "dx": <int>, "dy": <int> }}
3. {{ "op": "flip_horizontal" }}
4. {{ "op": "recolor", "from": "#rrggbb", "to": "#rrggbb", "tolerance": <int 0..80, default 18> }}
5. {{ "op": "erase_region" }}
6. {{ "op": "flood_fill", "x": <int>, "y": <int>, "color": "#rrggbb" }}
7. {{ "op": "paint_pixels", "pixels": [[x, y, "#rrggbb"], ...], "brush_size": <1..3, default 1> }}
8. {{ "op": "export_output", "filename": "name.png" }}

Rules:
- Keep coordinates within 0..{} and 0..{}.
- When recoloring, prefer picking "from" from the current palette list above.
- If there is no active image loaded (size 0x0), return "actions": [] and politely tell the user to open or create a canvas first."##,
        req.width, req.height, sel_desc, pal, req.unity_filename, req.width, req.height
    )
}

fn extract_json_object(raw: &str) -> Result<ModelPlan, String> {
    let trimmed = raw.trim();
    if let Ok(plan) = serde_json::from_str::<ModelPlan>(trimmed) {
        return Ok(plan);
    }

    // Strip markdown code fences if model included them
    let cleaned = trimmed
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    if let Ok(plan) = serde_json::from_str::<ModelPlan>(cleaned) {
        return Ok(plan);
    }

    // Fallback: slice first '{' to last '}'
    if let (Some(start), Some(end)) = (cleaned.find('{'), cleaned.rfind('}')) {
        if end > start {
            if let Ok(plan) = serde_json::from_str::<ModelPlan>(&cleaned[start..=end]) {
                return Ok(plan);
            }
        }
    }

    // Plain text fallback so conversational answers still show nicely
    Ok(ModelPlan {
        reply: trimmed.to_string(),
        actions: Vec::new(),
    })
}

async fn call_gemini(cfg: &AiConfig, system: &str, req: &AiChatRequest) -> Result<String, String> {
    let model = cfg.model.trim();
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
    );

    let mut contents = Vec::new();
    for item in req.history.iter().rev().take(8).rev() {
        let role = if item.role == "assistant" { "model" } else { "user" };
        contents.push(json!({
            "role": role,
            "parts": [{ "text": item.content }]
        }));
    }
    contents.push(json!({
        "role": "user",
        "parts": [{ "text": req.message }]
    }));

    let body = json!({
        "system_instruction": { "parts": [{ "text": system }] },
        "contents": contents,
        "generationConfig": {
            "temperature": 0.2,
            "responseMimeType": "application/json"
        }
    });

    let client = shared_http_client()?;

    let resp = client
        .post(&url)
        .header("Content-Type", "application/json")
        .header("x-goog-api-key", cfg.api_key.trim())
        .body(body.to_string())
        .send()
        .await
        .map_err(|e| format!("Error de red con Gemini: {e}"))?;

    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| format!("Error leyendo respuesta de Gemini: {e}"))?;

    if !status.is_success() {
        return Err(format!("Gemini HTTP {status}: {}", truncate_err(&text)));
    }

    let val: Value =
        serde_json::from_str(&text).map_err(|e| format!("JSON inválido de Gemini: {e}"))?;
    val["candidates"][0]["content"]["parts"][0]["text"]
        .as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| "Gemini no devolvió texto en la respuesta.".to_string())
}

async fn call_openai_compatible(
    cfg: &AiConfig,
    system: &str,
    req: &AiChatRequest,
) -> Result<String, String> {
    let default_url = match cfg.provider.as_str() {
        "opencode" => "https://opencode.ai/zen/go/v1/chat/completions",
        "opencode_free" => "https://opencode.ai/zen/v1/chat/completions",
        _ => "",
    };

    let url = cfg
        .base_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default_url);

    if url.is_empty() {
        return Err("Configura una URL de endpoint (base_url) para el proveedor personalizado.".to_string());
    }

    let mut messages = vec![json!({ "role": "system", "content": system })];
    for item in req.history.iter().rev().take(8).rev() {
        let role = if item.role == "assistant" { "assistant" } else { "user" };
        messages.push(json!({ "role": role, "content": item.content }));
    }
    messages.push(json!({ "role": "user", "content": req.message }));

    let body = json!({
        "model": cfg.model.trim(),
        "messages": messages,
        "temperature": 0.2
    });

    let client = shared_http_client()?;

    let mut builder = client
        .post(url)
        .header("Content-Type", "application/json")
        .body(body.to_string());

    if !cfg.api_key.trim().is_empty() {
        builder = builder.header("Authorization", format!("Bearer {}", cfg.api_key.trim()));
    }

    let resp = builder
        .send()
        .await
        .map_err(|e| format!("Error de red con proveedor IA: {e}"))?;

    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| format!("Error leyendo respuesta IA: {e}"))?;

    if !status.is_success() {
        return Err(format!("Proveedor IA HTTP {status}: {}", truncate_err(&text)));
    }

    let val: Value =
        serde_json::from_str(&text).map_err(|e| format!("JSON inválido del proveedor IA: {e}"))?;
    val["choices"][0]["message"]["content"]
        .as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| "El proveedor IA no devolvió contenido en choices[0].message.content.".to_string())
}

fn truncate_err(s: &str) -> String {
    let clean = s.trim();
    if clean.len() > 240 {
        format!("{}...", &clean[..240])
    } else {
        clean.to_string()
    }
}

pub async fn run_copilot_chat(
    root: &Path,
    req: AiChatRequest,
) -> Result<AiChatResponse, String> {
    let cfg = load_ai_config(root);
    let status = to_status(&cfg);
    if !status.configured {
        return Err(
            "Configura tu propia API Key y modelo en '⚙ Cuenta' (BYOK local) antes de usar el Copiloto."
                .to_string(),
        );
    }

    let system = build_system_prompt(&req);
    let raw_reply = match cfg.provider.as_str() {
        "gemini" => call_gemini(&cfg, &system, &req).await?,
        _ => call_openai_compatible(&cfg, &system, &req).await?,
    };

    let plan = extract_json_object(&raw_reply)?;

    let mut editor = match (&req.rgba_b64, req.width > 0 && req.height > 0) {
        (Some(b64), true) => {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(b64)
                .map_err(|e| format!("Buffer RGBA inválido: {e}"))?;
            let img = RgbaImage::from_raw(req.width, req.height, bytes)
                .ok_or_else(|| "Dimensiones RGBA no coinciden.".to_string())?;
            Some(PixelEditorState::new(img))
        }
        _ => None,
    };

    let region = req
        .selection
        .as_ref()
        .map(|s| (s.x0, s.y0, s.x1, s.y1));

    let mut modified = false;
    let mut exported_path = None;
    let mut actions_applied = Vec::new();

    for act in &plan.actions {
        let Some(op) = act.get("op").and_then(|v| v.as_str()) else {
            continue;
        };
        match op {
            "wave_region" => {
                if let Some(ed) = editor.as_mut() {
                    let amp = act.get("amplitude").and_then(|v| v.as_i64()).unwrap_or(2) as i32;
                    let phase = act.get("phase").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let moved = ed.wave_region(region, amp.clamp(-16, 16), phase);
                    if moved > 0 {
                        modified = true;
                    }
                    actions_applied.push(format!("wave_region(amp={amp}, px={moved})"));
                }
            }
            "shift_region" => {
                if let Some(ed) = editor.as_mut() {
                    let dx = act.get("dx").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                    let dy = act.get("dy").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                    let moved = ed.shift_region(region, dx, dy);
                    if moved > 0 {
                        modified = true;
                    }
                    actions_applied.push(format!("shift_region(dx={dx}, dy={dy}, px={moved})"));
                }
            }
            "flip_horizontal" => {
                if let Some(ed) = editor.as_mut() {
                    let count = ed.flip_horizontal(region);
                    if count > 0 {
                        modified = true;
                    }
                    actions_applied.push(format!("flip_horizontal(px={count})"));
                }
            }
            "recolor" => {
                if let Some(ed) = editor.as_mut() {
                    let from = act.get("from").and_then(|v| v.as_str()).and_then(parse_hex_rgb);
                    let to = act.get("to").and_then(|v| v.as_str()).and_then(parse_hex_rgb);
                    let tol = act.get("tolerance").and_then(|v| v.as_u64()).unwrap_or(18) as u32;
                    if let (Some(f), Some(t)) = (from, to) {
                        let count = ed.recolor(region, f, t, tol.min(120));
                        if count > 0 {
                            modified = true;
                        }
                        actions_applied.push(format!("recolor(px={count})"));
                    }
                }
            }
            "erase_region" => {
                if let Some(ed) = editor.as_mut() {
                    let count = ed.erase_region(region);
                    if count > 0 {
                        modified = true;
                    }
                    actions_applied.push(format!("erase_region(px={count})"));
                }
            }
            "flood_fill" => {
                if let Some(ed) = editor.as_mut() {
                    let x = act.get("x").and_then(|v| v.as_u64());
                    let y = act.get("y").and_then(|v| v.as_u64());
                    let color = act.get("color").and_then(|v| v.as_str()).and_then(parse_hex_rgb);
                    if let (Some(x), Some(y), Some([r, g, b])) = (x, y, color) {
                        if ed.flood_fill(x as u32, y as u32, [r, g, b, 255]) {
                            modified = true;
                            actions_applied.push(format!("flood_fill({x},{y})"));
                        }
                    }
                }
            }
            "paint_pixels" => {
                if let Some(ed) = editor.as_mut() {
                    let brush = act
                        .get("brush_size")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(1)
                        .clamp(1, 3) as u32;
                    if let Some(arr) = act.get("pixels").and_then(|v| v.as_array()) {
                        let mut painted = 0usize;
                        for item in arr.iter().take(512) {
                            if let Some(tuple) = item.as_array() {
                                let x = tuple.first().and_then(|v| v.as_i64());
                                let y = tuple.get(1).and_then(|v| v.as_i64());
                                let col = tuple
                                    .get(2)
                                    .and_then(|v| v.as_str())
                                    .and_then(parse_hex_rgb);
                                if let (Some(x), Some(y), Some([r, g, b])) = (x, y, col) {
                                    if ed.paint_pixel(x as i32, y as i32, [r, g, b, 255], brush) {
                                        painted += 1;
                                    }
                                }
                            }
                        }
                        if painted > 0 {
                            modified = true;
                            actions_applied.push(format!("paint_pixels({painted})"));
                        }
                    }
                }
            }
            "export_output" => {
                if let Some(ed) = editor.as_ref() {
                    let raw_name = act
                        .get("filename")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&req.unity_filename);
                    let safe_name: String = raw_name
                        .chars()
                        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
                        .collect();
                    let final_name = if safe_name.is_empty() {
                        req.unity_filename.clone()
                    } else if safe_name.ends_with(".png") {
                        safe_name
                    } else {
                        format!("{safe_name}.png")
                    };
                    let out_path = root.join("output").join(&final_name);
                    let saved = export_png(&ed.image, &out_path)?;
                    let saved_str = saved.to_string_lossy().to_string();
                    exported_path = Some(saved_str);
                    actions_applied.push(format!("export_output({final_name})"));
                }
            }
            _ => {}
        }
    }

    let (out_rgba_b64, out_palette) = if modified {
        if let Some(ed) = editor.as_ref() {
            (
                Some(base64::engine::general_purpose::STANDARD.encode(ed.image.as_raw())),
                Some(extract_hex_palette(&ed.image, 64)),
            )
        } else {
            (None, None)
        }
    } else {
        (None, None)
    };

    let reply = if plan.reply.trim().is_empty() {
        if actions_applied.is_empty() {
            "Listo.".to_string()
        } else {
            format!("Acciones aplicadas: {}", actions_applied.join(", "))
        }
    } else {
        plan.reply
    };

    Ok(AiChatResponse {
        reply,
        modified,
        width: req.width,
        height: req.height,
        rgba_b64: out_rgba_b64,
        palette: out_palette,
        exported_path,
        actions_applied,
    })
}
