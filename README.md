# PIXELAR-R (Rust Native Edition — v0.1.0)

**AI to Unity 2D & Godot 4 Pixel Art Studio** — Motor nativo en **Rust** con aplicación de escritorio en **Tauri 2** (100% offline) y CLI *headless* (`pixelar`) para convertir imágenes generadas por IA en **sprites, sprite sheets 2D, mapas Normal/Emission URP, variantes Palette Swap, paisajes Seamless y capas Parallax listos para producción**, en local y en milisegundos.

## Características principales (v0.1.0)

- **Motor nativo ultrarrápido en Rust (`pixelar-core`)**: determinista, en memoria, paralelizado con `rayon`, IPC binario sin Base64 y perfil `lto = "fat"` (`~16 ms` de remoción de fondo y `~27 ms` pipeline completo en 2048×2048; `~18.9 ms` en paisaje 1080p con Seamless + Oklab + Bayer 4×4).
- **Modo Sprite Individual & Calidad Artística Real**:
  - Remoción de fondo en 4 esquinas con *flood-fill* 4-conectado por runs paralelos + Union-Find, filtro de motas 8-conectado, *despill* multipasada incremental y erosión de bordes.
  - Cuantización **Median-Cut en espacio perceptual Oklab**, *Auto-crop*, `AutoGrid`, alfa binario, limpieza de píxeles huérfanos (`1×1`), ajuste de contraste/saturación, paletas `.hex` y contorno 1 px con **Hue Shifting automático en Oklch** (`DarkAuto`).
- **Iluminación 2D URP (Normal Maps + Emission Masks)**:
  - Generación automática de `*_n.png` (bisel hemisférico Chamfer + Sobel de luminancia, cuantización retro opcional y modo `tileable_x`) y `*_e.png` con auto-detección de tonos emisivos y **simulador Point Light 2D a 60 FPS** en vivo (`Albedo` | `Normal` | `Emisión` | `Luz 2D`).
- **Modo Sprite Sheet 2D + Auto-generación de `.anim`**:
  - Extracción automática desde tira horizontal o carpeta, empaquetado `Tira N×1`, **Grilla 2D (`compact_2d`)** o `Columnas fijas`, exportación de sidecar `*.anim.json` con tags de clips y generación/actualización automática de `AnimationClip` (`.anim`) en Unity preservando `spriteID` (GUIDs) y bordes 9-slice.
- **Modo Paisaje / Fondo + Seamless Tile + Capas Parallax**:
  - Resoluciones 16:9 estándar (`320×180`, `480×270`, `640×360`, Custom hasta `1280 px`), encuadre `Cover` / `Contain` / `Stretch`, **Seamless Tile X/Y real** con vista previa 3×3 en vivo y **Bayer Dithering ordenado (`2×2` / `4×4`) en Oklab**.
  - **Capas Parallax (2–4 bandas)**: horizontes y ondulación ajustables, simulador a 60 FPS, exportación en 1 clic (`bg_*_layer0.png`...) y `ParallaxLayer.cs` con snapping a grilla de píxeles y tiling infinito sin huecos.
- **Sistema de Palette Swap (Variantes / Skins)**:
  - Exportación exacta `*_idx.png` + LUT `K×1` (`base`, `fire`, `ice`, `poison`, `shadow`, `gold`, `p2`), vista previa en vivo composable con `Luz 2D` y shaders listos para **Unity URP 2D** (`unity/PixelarPaletteSwapURP2D.shader`) y **Godot 4** (`godot/pixelar_palette_swap.gdshader`).
- **Editor de Nivel Producción + Proyectos `.pixelar` v2**:
  - Canvas 2D `NEAREST` a 60 FPS con **capas múltiples** (opacidad, visibilidad, reordenar, combinar, Undo/Redo multicapa), **Onion Skinning** (`O`), pincel **Pixel-Perfect** (`P`), **Simetría Mirror X/Y** con guías y **Vista Juego** flotante (`1×/2×/3×`, 4 escenarios + Test de Silueta).
- **CLI Headless + Watch Mode + Godot 4**:
  - Binario `pixelar` (`convert`, `sheet`, `batch`, `watch`) sin dependencias externas y exportador **Godot 4** en 1 clic (`.png.import` sin pérdida + `SpriteFrames` `.tres`).
- **Copiloto IA personal (BYOK)**: API Key local (`.pixelar_ai.json`) con **Google Gemini**, **OpenCode Go / Free** o endpoints **OpenAI-compatible / Ollama local**.
- **100% Offline + Instaladores Windows con branding propio**: CSS/fuentes embebidos localmente, CSP estricta y bundles NSIS (`.exe`, ~4.61 MiB) y MSI (`.msi`, ~6.56 MiB) con icono HiDPI multi-resolución y shaders incluidos.

## Estructura del repositorio

```text
PIXELAR-R/
├── .github/workflows/ci.yml    # CI en GitHub Actions (clippy -D warnings + cargo test --release)
├── Cargo.toml                  # Workspace Rust (pixelar-core + pixelar-cli + src-tauri, LTO fat + strip)
├── ROADMAP.md                  # Plan técnico completo (Fases 1, 2 y 3 completadas)
├── crates/
│   ├── pixelar-core/           # Motor puro en Rust (sin UI) + benchmarks estadísticos
│   │   ├── benches/            # pipeline_bench.rs (11 benchmarks reproducibles con baseline JSON)
│   │   └── src/
│   │       ├── background.rs   # Runs paralelos + Union-Find (flood-fill, motas), despill incremental, erosión
│   │       ├── color.rs        # sRGB <-> Oklab (fast_cbrt_nonneg) y Hue Shifting en Oklch
│   │       ├── pixelize.rs     # Auto-crop, AutoGrid, Seamless Tile, Bayer Oklab, Median-Cut y contorno
│   │       ├── lighting.rs     # Normal Maps (Chamfer + Sobel) y Emission Masks URP 2D
│   │       ├── palette_swap.rs # Codificador indexado + LUT K×1 y variantes cromáticas
│   │       ├── parallax.rs     # División row-major de paisajes en 2–4 capas Parallax
│   │       ├── godot.rs        # Exportador Godot 4 (.png.import + SpriteFrames .tres)
│   │       ├── pipeline.rs     # Encuadre, nombres Unity (spr_ / bg_ / _tile) y exportación PNG
│   │       ├── spritesheet.rs  # Extracción, grilla 2D compacta y sidecar *.anim.json
│   │       ├── editor.rs       # Pincel, relleno, shift, wave, recolor, flip y Undo/Redo
│   │       ├── presets.rs      # Carga y guardado de presets JSON
│   │       ├── batch.rs        # Procesamiento por lotes paralelo (rayon)
│   │       └── config.rs       # Configuración y enums serializables (serde)
│   └── pixelar-cli/            # CLI headless (`pixelar`: convert, sheet, batch, watch)
├── src-tauri/                  # Backend de escritorio Tauri 2 (binario pixelar-r)
│   ├── src/main.rs             # Comandos IPC async + canal binario crudo, cachés y rutas portables
│   ├── src/ai.rs               # Copiloto IA BYOK (Gemini / OpenCode / OpenAI-compatible)
│   ├── src/project.rs          # Formato nativo editable `.pixelar` v2 (multicapa, retrocompatible v1)
│   ├── icons/                  # Iconos HiDPI (16..512) + artwork BMP de instaladores NSIS/WiX
│   ├── tauri.conf.json         # Ventana, CSP estricta y bundle NSIS/MSI con recursos y shaders
│   └── capabilities/           # Permisos Tauri 2
├── ui/                         # Frontend 100% offline (sin paso de build)
│   ├── index.html              # Vistas de Inicio (Launchpad) y Editor Pixel Art multicapa
│   ├── app.js                  # Canvas 2D 60 FPS, Luz 2D, Onion Skin, Mirror, Vista Juego e IPC binario
│   └── assets/                 # tailwind.css compilado + fonts.css + fuentes .woff2 + icon.png
├── palettes/                   # Paletas .hex (db32, endesga32, gameboy, pico8, sweetie16)
├── presets/                    # Presets JSON (16px, 32px, 64px, 128px, paisaje_320x180)
├── unity/
│   ├── PixelArtImporter.cs     # AssetPostprocessor Unity 6 (GUIDs, _NormalMap, _EmissionMap, .anim, LUT)
│   ├── ParallaxLayer.cs        # Scroll Parallax infinito con Pixel Snapping para Unity 6
│   └── PixelarPaletteSwapURP2D.shader # Shader Palette Swap URP 2D
└── godot/
    └── pixelar_palette_swap.gdshader  # Shader Palette Swap CanvasItem para Godot 4
```

## Requisitos previos

- **Rust** (edición 2021) y **Cargo** vía [rustup](https://rustup.rs/).
- Requisitos de **Tauri 2** en Windows (WebView2 Runtime y Build Tools MSVC).
- Para generar los instaladores `.exe` / `.msi`: Node.js (para `npx @tauri-apps/cli@2 build`).

## Uso y comandos

### Ejecutar Clippy, tests y benchmarks del workspace
```powershell
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --release
cargo bench -p pixelar-core --bench pipeline_bench
```

### Ejecutar la aplicación de escritorio o la CLI headless
```powershell
cargo run -p pixelar-r
cargo run -p pixelar-cli -- --help
```

### Generar instaladores de Windows (Release v0.1.0, 100% offline)
```powershell
npx @tauri-apps/cli@2 build
```
Los instaladores se generan en:
- `target/release/bundle/nsis/PIXELAR-R_0.1.0_x64-setup.exe`
- `target/release/bundle/msi/PIXELAR-R_0.1.0_x64_en-US.msi`

## Integración con Unity 6 y Godot 4

- **Unity 6**: copia `unity/PixelArtImporter.cs` en `Assets/Editor/`, `unity/ParallaxLayer.cs` en `Assets/Scripts/` y (opcional) `unity/PixelarPaletteSwapURP2D.shader` en `Assets/Shaders/`. Exporta tus PNGs a una ruta con `PixelArt` (ej. `Assets/Sprites/PixelArt/`) para configurar automáticamente `Point`, `PPU`, pivotes, `spriteID` persistente, mapas `_NormalMap`/`_EmissionMap`, clips `.anim` y texturas indexadas/LUT.
- **Godot 4**: usa el botón **Godot 4** en el editor (o `--godot` en `pixelar-cli`) para generar `.png.import` sin pérdida + `SpriteFrames` `.tres`, y utiliza `godot/pixelar_palette_swap.gdshader` para skins por LUT.

## Licencia

Este proyecto se distribuye bajo licencia **MIT**.
