<div align="center">

<img src="src-tauri/icons/128x128.png" alt="PIXELAR-R Logo" width="96" height="96" />

# PIXELAR-R

**Native Rust + Tauri 2 studio turning AI concept art into production-ready 2D Pixel Art for Unity 6 URP and Godot 4.**

[![CI](https://github.com/JeJaMel/PIXELAR-R/actions/workflows/ci.yml/badge.svg)](https://github.com/JeJaMel/PIXELAR-R/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/JeJaMel/PIXELAR-R?color=4EDEA3&label=release)](https://github.com/JeJaMel/PIXELAR-R/releases/latest)
[![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust)](https://www.rust-lang.org/)
[![Tauri](https://img.shields.io/badge/Tauri-2.0-24C8DB?logo=tauri)](https://tauri.app/)
[![License: MIT](https://img.shields.io/badge/License-MIT-4EDEA3.svg)](LICENSE)
[![Website](https://img.shields.io/badge/Website-pixelar.jejamel.com-FFB95F)](https://pixelar.jejamel.com)

[Download & Live Demo](https://pixelar.jejamel.com) · [GitHub Releases](https://github.com/JeJaMel/PIXELAR-R/releases/latest) · [Key Features](#key-features) · [Benchmarks](#performance-benchmarks) · [CLI & Watch Mode](#headless-cli--watch-mode) · [Unity 6 & Godot 4](#unity-6--godot-4-integration)

</div>

---

## Why PIXELAR-R?

Most AI-to-pixel-art tools apply a naive downscale filter and leave game developers cleaning up blurry halos, muddy dark outlines, broken Unity references, and non-tiling backgrounds by hand.

**PIXELAR-R** is built as a real 2D game production tool:
- **100% local & offline** — zero cloud uploads, zero telemetry, zero subscriptions.
- **Deterministic low-latency Rust engine (`pixelar-core`)** — processes a full **2048×2048** AI sprite in **~27.5 ms** using parallel run-length Union-Find, perceptual **Oklab/Oklch** math, Fat LTO, and zero-Base64 binary IPC.
- **Engine-ready output** — ships with drop-in importers and shaders for **Unity 6 URP 2D** and **Godot 4**, preserving Unity `spriteID` GUIDs across reimports and generating Normal Maps, Emission Masks, `.anim` clips, Palette Swap LUTs, and Parallax layers automatically.

---

## Key Features

### Sprites & Perceptual Color (`Oklab` / `Oklch`)
- **Clean AI Background Removal**: 4-corner consensus background detection, parallel run-length 4-connected flood-fill + Union-Find (protects matching interior colors), 8-connected stray speck removal, incremental multi-pass border despill, and edge erosion.
- **Oklab Median-Cut & Bayer Dithering**: Perceptual color quantization powered by an IEEE-754 vectorizable cube-root fast path (`fast_cbrt_nonneg`) and ordered `2×2` / `4×4` Bayer dithering on Oklab luminance.
- **Automatic Hue-Shifted Outlines (`DarkAuto`)**: Rotates 1 px outline colors in **Oklch** toward a cool indigo-violet shadow anchor (`295°`), keeping golds warm (burnt umber instead of muddy olive) and neutrals rich.
- **Pixel-Clean Defaults**: Auto-crop, AI grid detection (`AutoGrid`), strict binary alpha, `1×1` orphan pixel cleanup, contrast/saturation controls, and custom `.hex` palettes (`db32`, `endesga32`, `gameboy`, `pico8`, `sweetie16`).

### Unity 6 URP 2D Lighting (`*_n.png` & `*_e.png`)
- **Pixel-Art Normal Maps**: 2-pass Chamfer hemispherical silhouette bevel + internal luminance Sobel gradient in Unity/OpenGL tangent space (`+X` right, `+Y` up) with BC5/DXT5nm-safe neutral `[128, 128, 255]` background, optional retro normal quantization, and `tileable_x` wrap support.
- **Emission Masks**: Auto-detects bright emissive palette colors or uses manual selections to export `*_e.png`.
- **Live 60 FPS 2D Point Light Simulator**: Preview `Albedo`, `Normal`, `Emission`, and real-time lit shading directly inside the canvas before exporting.

### 2D Sprite Sheets & `.anim` Auto-Generation
- **Flexible Atlas Packing**: `Horizontal` strips, `Compact2d` (`cols × rows` minimizing empty cells while staying GPU-friendly), or `FixedCols`. Per-frame Normal & Emission maps are computed prior to packing to prevent cross-cell bevel bleeding.
- **Unity `*.anim.json` Sidecar**: Exports `frame_count`, grid dimensions, PPU, pivot, FPS, loop settings, and optional multi-clip animation tags so `PixelArtImporter.cs` creates/updates `.anim` `AnimationClip` assets in-place without breaking Prefab or Animator GUIDs.

### Seamless Worlds & Parallax Layers
- **True Seamless Tile (X & Y)**: $C^1$-continuous cosine toroidal overscan folding in Oklab space before quantization, with a live `3×3` tile wrap preview.
- **2–4 Parallax Depth Bands**: Split 16:9 landscapes (`320×180`, `480×270`, `640×360`, or custom up to `1280 px`) into depth layers with a live 60 FPS scroll simulator and `ParallaxLayer.cs` (pixel grid snapping + dynamic ultrawide tiling).

### GPU Palette Swap (Skins & Enemy Variants)
- Encodes sprites into exact Oklab-luminance-sorted indexed textures (`*_idx.png`, linear `sRGB = false`) alongside `K×1` palette LUT strips (`base`, `fire`, `ice`, `poison`, `shadow`, `gold`, `p2`).
- Live non-destructive LUT preview (composable with the 2D Point Light simulator) and ready-to-use GPU shaders for **Unity URP 2D** and **Godot 4**.

### Production `.pixelar` v2 Editor & BYOK AI Copilot
- **Multi-Layer Canvas (`NEAREST`, 60 FPS)**: Add, reorder, rename, toggle visibility, adjust opacity, merge down, and layer-aware Undo/Redo persisted losslessly in `.pixelar` v2 (backward-compatible with v1).
- **Pixel Artist Ergonomics**: **Onion Skinning** (`O`), anti-L-jaggy **Pixel-Perfect stroke** (`P`), live **Mirror X / Mirror Y** symmetry with dual cursors, global color replace (`R`), and floating **In-Game Readability PiP** (`1×/2×/3×` across 4 scenes + Silhouette test).
- **BYOK AI Copilot (Optional)**: Bring your own local API key (`.pixelar_ai.json`, git-ignored) for **Google Gemini**, **OpenCode Go / Free**, or any **OpenAI-compatible / local Ollama** endpoint to orchestrate deterministic pixel edits.

---

## Performance Benchmarks

Measured via the built-in reproducible statistical benchmark suite ([`crates/pixelar-core/benches/pipeline_bench.rs`](crates/pixelar-core/benches/pipeline_bench.rs)) using realistic procedural fixtures (2048×2048 sprites with noise, antialiasing halos, and continuous gradients; 1080p landscapes), warmup runs, `std::hint::black_box`, and Fat LTO:

| Benchmark | Initial Baseline | Current Engine | Speedup |
|---|---:|---:|---:|
| `01_sprite_2048_bg_removal` | 170.95 ms | **16.19 ms** | **10.6×** (`-90.5%`) |
| `02_sprite_2048_pixelize_only` | 90.51 ms | **12.27 ms** | **7.4×** (`-86.4%`) |
| `03_sprite_2048_full_pipeline` | 250.27 ms | **27.47 ms** | **9.1×** (`-89.0%`) |
| `04_landscape_1080p_resize_seamless` | 18.01 ms | **9.33 ms** | **1.9×** (`-48.2%`) |
| `05_landscape_640x360_finish_oklab_bayer` | 95.89 ms | **10.06 ms** | **9.5×** (`-89.5%`) |
| `06_landscape_1080p_full_pipeline` | 113.14 ms | **18.88 ms** | **6.0×** (`-83.3%`) |
| `07_spritesheet_8x256_extract_and_pack2d` | 21.44 ms | **11.70 ms** | **1.8×** (`-45.4%`) |
| `08_lighting_normal_and_emission_640x360` | 4.54 ms | **3.05 ms** | **1.5×** (`-32.9%`) |
| `09_palette_swap_encode_unquantized_640x360` | 2788.43 ms | **15.80 ms** | **176×** (`-99.4%`) |
| `10_palette_swap_encode_quantized_640x360` | 8.18 ms | **1.69 ms** | **4.8×** (`-79.3%`) |
| `11_parallax_split_4layers_640x360` | 1.75 ms | **1.27 ms** | **1.4×** (`-27.6%`) |

Run the suite locally against a saved baseline:
```powershell
cargo bench -p pixelar-core --bench pipeline_bench -- --save-baseline
cargo bench -p pixelar-core --bench pipeline_bench -- --compare-baseline
```

---

## Download & Install (Windows x64)

Download prebuilt 100% offline binaries from **[pixelar.jejamel.com](https://pixelar.jejamel.com)** or **[GitHub Releases](https://github.com/JeJaMel/PIXELAR-R/releases/latest)**:

| Package | Description | Size |
|---|---|---:|
| **`PIXELAR-R_0.1.0_x64-setup.exe`** | Recommended Windows NSIS installer with custom branding, presets, palettes, and Unity/Godot shaders | **4.61 MB** |
| **`PIXELAR-R_0.1.0_x64_portable.zip`** | No-install portable bundle containing `pixelar-r.exe`, headless CLI `pixelar.exe`, presets, palettes, and engine scripts | **6.67 MB** |
| **`PIXELAR-R_0.1.0_x64_en-US.msi`** | Standard Windows MSI installer package | **6.56 MB** |

Verify download integrity in PowerShell:
```powershell
Get-FileHash .\PIXELAR-R_0.1.0_x64-setup.exe -Algorithm SHA256
```

> **Note on Windows SmartScreen**: PIXELAR-R is a free, open-source indie project without a paid commercial EV code-signing certificate. If Windows SmartScreen displays a prompt on a newly published build, verify the SHA-256 hash against the Release notes and click **More info → Run anyway**.

---

## Headless CLI & Watch Mode

`pixelar-cli` builds a standalone **`pixelar`** binary (~2.1 MB, zero extra external dependencies) for automated asset pipelines and CI/CD:

```powershell
# Convert a single sprite with Oklch dark_auto outline + Normal/Emission + Palette Swap LUT pack
pixelar convert ./raw/knight.png ./Assets/Sprites/PixelArt --preset personaje_64px --normal --emission --palette-swap

# Pack a folder or strip into a compact 2D Sprite Sheet + *.anim.json + Godot 4 SpriteFrames (.tres)
pixelar sheet ./raw/knight_frames ./res/sprites --size 64x64 --layout compact_2d --fps 10 --normal --godot

# Batch-convert an entire directory in parallel (rayon)
pixelar batch ./raw/backgrounds ./Assets/Sprites/PixelArt --background --size 640x360 --seamless-x

# Live Watch Mode: automatically convert new or modified images as you drop them in
pixelar watch ./concept_drops ./Assets/Sprites/PixelArt --preset personaje_64px --normal --palette-swap
```

Run `pixelar --help` for all flags (`--palette`, `--colors`, `--cols`, `--no-loop`, `--seamless-y`, `--godot-res-dir`, `--interval-ms`, `--once`).

---

## Unity 6 & Godot 4 Integration

### Unity 6 (URP 2D)
1. Copy [`unity/PixelArtImporter.cs`](unity/PixelArtImporter.cs) to `Assets/Editor/PixelArtImporter.cs` (requires Unity's `2D Sprite` package).
2. Copy [`unity/ParallaxLayer.cs`](unity/ParallaxLayer.cs) to `Assets/Scripts/` for jitter-free infinite scrolling parallax backgrounds.
3. Optional: copy [`unity/PixelarPaletteSwapURP2D.shader`](unity/PixelarPaletteSwapURP2D.shader) to `Assets/Shaders/` for GPU LUT skins.
4. Export assets into any folder whose path contains `PixelArt` (e.g. `Assets/Sprites/PixelArt/`).

`PixelArtImporter.cs` automatically configures:
- `FilterMode.Point`, `Compression = None`, `Mipmaps = Off`, `PPU = 64` (or value from `*.anim.json`).
- **GUID-safe Sprite Sheet slicing**: preserves existing `spriteID` GUIDs and 9-slice `border` values across reimports so Prefabs and `AnimationClip`s never lose references.
- **Secondary Textures**: links `*_n.png` → `_NormalMap` and `*_e.png` → `_MaskTex` / `_EmissionMap` safely without batch import races.
- **Animation Clips**: creates/updates `.anim` files in-place from `*.anim.json` with exact `1/fps` final-frame timing.
- **Indexed & LUT textures**: configures `*_idx.png` as linear (`sRGB = false`) and `*_lut_*.png` with `NPOT = None`.

### Godot 4
- Click **Godot 4** in the desktop editor (or pass `--godot` in `pixelar-cli`) to generate lossless `.png.import` files (`compress/mode=0`, mipmaps disabled, `compress/normal_map=1` for `*_n.png`) plus `SpriteFrames` `.tres` (`format=3`) with 2D `AtlasTexture` regions and auto-detected `res://` paths via `project.godot`.
- Use [`godot/pixelar_palette_swap.gdshader`](godot/pixelar_palette_swap.gdshader) for zero-overhead `CanvasItem` LUT palette swapping.

---

## Repository Structure

```text
PIXELAR-R/
├── .github/workflows/ci.yml        # GitHub Actions CI (clippy -D warnings + cargo test --release)
├── Cargo.toml                      # Workspace (pixelar-core, pixelar-cli, src-tauri; Fat LTO + strip)
├── ROADMAP.md                      # Completed 3-phase engineering & optimization roadmap
├── crates/
│   ├── pixelar-core/               # Pure Rust engine (zero UI dependencies) + statistical benchmarks
│   │   ├── benches/
│   │   │   └── pipeline_bench.rs   # 11 reproducible benchmarks with JSON baseline comparison
│   │   └── src/
│   │       ├── background.rs       # Parallel run-length Union-Find flood-fill/specks, incremental despill
│   │       ├── color.rs            # sRGB <-> Oklab (fast_cbrt_nonneg) & Oklch Hue Shifting
│   │       ├── pixelize.rs         # Auto-crop, AutoGrid, Seamless Tile, Bayer Oklab, Median-Cut, outline
│   │       ├── lighting.rs         # Chamfer dome + Sobel tangent Normal Maps & Emission Masks
│   │       ├── palette_swap.rs     # Indexed sprite encoder, Kx1 LUT builder & chromatic variants
│   │       ├── parallax.rs         # Row-major 2–4 band depth splitting
│   │       ├── godot.rs            # Godot 4 .png.import & SpriteFrames .tres exporter
│   │       ├── spritesheet.rs      # Frame extraction, 2D compact atlas packing & *.anim.json
│   │       ├── pipeline.rs         # Framing, Unity naming conventions & lossless PNG export
│   │       ├── editor.rs           # Pixel drawing, flood-fill, recolor, transforms & Undo/Redo
│   │       ├── batch.rs            # Parallel batch processor (rayon)
│   │       ├── presets.rs          # JSON preset loader/saver
│   │       └── config.rs           # Serializable configuration & enums
│   └── pixelar-cli/                # Standalone headless CLI & Watch Mode (`pixelar`)
├── src-tauri/                      # Tauri 2 desktop backend (`pixelar-r`)
│   ├── src/main.rs                 # Async IPC commands + bidirectional raw binary IPC channel
│   ├── src/project.rs              # Lossless multi-layer `.pixelar` v2 project format
│   ├── src/ai.rs                   # BYOK AI Copilot (Gemini / OpenCode / OpenAI-compatible / Ollama)
│   ├── icons/                      # HiDPI app icons (16..512) & NSIS/WiX installer branding
│   └── tauri.conf.json             # Strict offline CSP, window config & NSIS/MSI bundler setup
├── ui/                             # Zero-build offline frontend (HTML5 Canvas 60 FPS + precompiled Tailwind)
├── presets/                        # Built-in JSON presets (16px, 32px, 64px, 128px, 320x180)
├── palettes/                       # Classic pixel-art .hex palettes (DB32, Endesga32, GameBoy, PICO-8, Sweetie16)
├── unity/                          # PixelArtImporter.cs, ParallaxLayer.cs, PixelarPaletteSwapURP2D.shader
└── godot/                          # pixelar_palette_swap.gdshader
```

---

## Building from Source

### Prerequisites
- **Rust** (stable, edition 2021) via [rustup](https://rustup.rs/)
- Windows **MSVC Build Tools** and **WebView2 Runtime** (for the Tauri 2 desktop app)
- **Node.js** (only needed if bundling Windows installers via `@tauri-apps/cli@2`)

### Commands
```powershell
# Lint (zero warnings enforced) & run all release unit tests
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --release

# Run the desktop studio in development mode
cargo run -p pixelar-r

# Run the headless CLI
cargo run -p pixelar-cli -- --help

# Build optimized Windows NSIS (.exe) and MSI (.msi) installers
npx @tauri-apps/cli@2 build
```

---

## Privacy & License

- **Privacy**: PIXELAR-R works **100% offline** with zero analytics or telemetry. Network requests are only sent if you explicitly configure your own API key in the optional BYOK AI Copilot (stored locally in `.pixelar_ai.json`).
- **License**: Distributed under the **[MIT License](LICENSE)**.
