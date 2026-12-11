# PIXELAR-R (Rust Native Edition — v0.1.0)

**AI to Unity 2D Pixel Art Studio** — Motor nativo en **Rust** con aplicación de escritorio en **Tauri 2** (100% offline) para convertir imágenes generadas por IA en **sprites, sprite sheets, paisajes y capas Parallax de Pixel Art 2D listos para Unity 6** (`PPU = 64`), en local y en milisegundos.

## Características principales (v0.1.0)

- **Motor nativo ultrarrápido en Rust (`pixelar-core`)**: determinista, en memoria y paralelizado con `rayon` (`~8.5 ms` en 512×512 y `~112 ms` en 2048×2048 en `--release`, con caché instantáneo al mover sliders).
- **Modo Sprite Individual**:
  - Remoción de fondo en 4 esquinas con *flood-fill* 4-conectado (protege colores internos), filtro de motas, *despill* multipasada y erosión de bordes.
  - *Auto-crop*, detección de grilla IA (`AutoGrid`), alfa estrictamente binario, limpieza opcional de píxeles sueltos (`1×1`), ajuste opcional de contraste/saturación, cuantización *Median-Cut* sin *dithering*, paletas `.hex` y contorno 1 px (`Black` / `DarkAuto`).
- **Modo Sprite Sheet**: extracción automática de frames desde una tira horizontal o carpeta, escala y paleta compartida, vista previa animada y exportación `*_sheet_<N>x1.png`.
- **Modo Paisaje / Fondo + Capas Parallax**:
  - Resoluciones 16:9 estándar (`320×180`, `480×270`, `640×360`, Custom hasta `1280 px`), encuadre `Cover` / `Contain` / `Stretch` y **Bayer Dithering ordenado (`2×2` / `4×4`)** con intensidad ajustable.
  - Vista previa en vivo de repetición horizontal (**Tile X**, exporta `*_tile.png`).
  - **Capas Parallax (2–4 bandas)**: horizontes y ondulación ajustables, simulador de scroll Parallax a 60 FPS y exportación en 1 clic (`bg_*_layer0.png`, `layer1.png`...).
- **Editor de píxeles + Proyectos `.pixelar`**:
  - Canvas 2D `NEAREST` a 60 FPS con zoom, grilla, lápiz, borrador, gotero, relleno, selección (`M`), **Reemplazo global de color** (`R` o desde paleta) y Undo/Redo (`Ctrl+Z` / `Ctrl+Y`).
  - **Guardar proyecto (`.pixelar`, `Ctrl+S`)** conserva sin pérdida todos los píxeles editados, frames, configuración y estado del editor; **Guardar sprite** exporta el PNG final.
- **Copiloto IA personal (BYOK)**: cada usuario configura su propia API Key local (`.pixelar_ai.json`, sin modelo compartido) con **Google Gemini**, **OpenCode Go / Free** o endpoints **OpenAI-compatible / Ollama local** para orquestar ediciones deterministas sobre el lienzo.
- **100% Offline + Instaladores Windows**: CSS de Tailwind compilado y fuentes/iconos empaquetados localmente, CSP estricta y bundles NSIS (`.exe`, ~4.85 MiB) y MSI (`.msi`, ~6.48 MiB).
- **Integración directa con Unity 6**: incluye `unity/PixelArtImporter.cs` (auto-configura `Point`, sin compresión, `PPU = 64`, pivotes, *slicing* y `WrapMode = Repeat` en `*_tile.png`) y `unity/ParallaxLayer.cs`.

## Estructura del repositorio

```text
PIXELAR-R/
├── .github/workflows/ci.yml    # CI en GitHub Actions (clippy -D warnings + cargo test --release)
├── Cargo.toml                  # Workspace Rust (pixelar-core + src-tauri, LTO thin en release)
├── crates/
│   └── pixelar-core/           # Motor puro en Rust (sin UI)
│       └── src/
│           ├── background.rs   # Detección de fondo, flood-fill, filtro de motas, despill, erosión
│           ├── pixelize.rs     # Auto-crop, AutoGrid, Bayer dithering, paisajes, paletas y contorno
│           ├── parallax.rs     # División de paisajes en 2–4 capas Parallax para Unity 6
│           ├── pipeline.rs     # Encuadre, nombres Unity (spr_ / bg_ / _tile) y exportación PNG
│           ├── spritesheet.rs  # Extracción de frames, escala/paleta compartida y strip paralelo
│           ├── editor.rs       # Pincel, relleno, shift, wave, recolor, flip y Undo/Redo
│           ├── presets.rs      # Carga y guardado de presets JSON
│           ├── batch.rs        # Procesamiento por lotes paralelo (rayon)
│           └── config.rs       # Configuración y enums serializables (serde)
├── src-tauri/                  # Backend de escritorio Tauri 2 (binario pixelar-r)
│   ├── src/main.rs             # Comandos IPC async (spawn_blocking), cachés y rutas portables
│   ├── src/ai.rs               # Copiloto IA BYOK (Gemini / OpenCode / OpenAI-compatible)
│   ├── src/project.rs          # Formato nativo editable `.pixelar`
│   ├── tauri.conf.json         # Ventana, CSP estricta y bundle NSIS/MSI con recursos
│   └── capabilities/           # Permisos Tauri 2
├── ui/                         # Frontend 100% offline (sin paso de build)
│   ├── index.html              # Vistas de Inicio (Launchpad) y Editor Pixel Art
│   ├── app.js                  # Controlador Canvas 2D, Parallax 60 FPS y puente IPC
│   └── assets/                 # tailwind.css compilado + fonts.css + fuentes .woff2 locales
├── palettes/                   # Paletas .hex (db32, endesga32, gameboy, pico8, sweetie16)
├── presets/                    # Presets JSON (16px, 32px, 64px, 128px, paisaje_320x180)
└── unity/
    ├── PixelArtImporter.cs     # AssetPostprocessor automático para Unity 6 / 2021.2+
    └── ParallaxLayer.cs        # Componente de scroll Parallax infinito para Unity 6
```

## Requisitos previos

- **Rust** (edición 2021) y **Cargo** vía [rustup](https://rustup.rs/).
- Requisitos de **Tauri 2** en Windows (WebView2 Runtime y Build Tools MSVC).
- Para generar los instaladores `.exe` / `.msi`: Node.js (para `npx @tauri-apps/cli@2 build`).

## Uso y comandos

### Ejecutar Clippy y tests del workspace
```powershell
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --release
```

### Ejecutar la aplicación en desarrollo
```powershell
cargo run -p pixelar-r
```

### Generar instaladores de Windows (Release v0.1.0, 100% offline)
```powershell
npx @tauri-apps/cli@2 build
```
Los instaladores se generan en:
- `target/release/bundle/nsis/PIXELAR-R_0.1.0_x64-setup.exe`
- `target/release/bundle/msi/PIXELAR-R_0.1.0_x64_en-US.msi`

## Integración con Unity 6

1. Copia `unity/PixelArtImporter.cs` dentro de `Assets/Editor/PixelArtImporter.cs` en tu proyecto Unity 2D (requiere el paquete `2D Sprite`).
2. Para fondos con capas Parallax, copia también `unity/ParallaxLayer.cs` en `Assets/Scripts/`.
3. Exporta tus PNGs desde PIXELAR-R hacia una carpeta cuyo path contenga `PixelArt` (por ejemplo, `Assets/Sprites/PixelArt/`).
4. Unity aplicará automáticamente `Filter Mode = Point`, `Compression = None`, `Mipmaps = Off`, `PPU = 64`, pivote (`BottomCenter` para personajes, `Center` para `item`/`icon`/`proj`/`bg_*`), *slicing* en `*_sheet_<N>x<M>.png` y `WrapMode = Repeat` en `*_tile.png`.

## Licencia

Este proyecto se distribuye bajo licencia **MIT**.
