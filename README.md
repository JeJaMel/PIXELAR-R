# PIXELAR-R (Rust Native Edition)

**AI to Unity 2D Pixel Art Studio** — Motor nativo en **Rust** con aplicación de escritorio en **Tauri 2** para convertir imágenes generadas por IA en **Pixel Art 2D limpio y listo para Unity 6** (`PPU = 64`), 100% en local y en milisegundos.

## Características principales

- **Motor nativo en Rust (`pixelar-core`)**: determinista, en memoria y paralelizado con `rayon`, sin dependencias de UI.
- **Remoción de fondo avanzada**: detección automática en las 4 esquinas, *flood-fill* 4-conectado (protege colores internos), filtro conservador de motas, *despill* multipasada y erosión de bordes.
- **Pixelización precisa para IA**: *auto-crop*, detección automática de grilla IA (`AutoGrid`), muestreo `Dominant` / `BlockCenter` / `Nearest`, canal alfa estrictamente binario, cuantización *Median-Cut* sin *dithering*, paletas `.hex` personalizadas y contorno 1px (`Black` / `DarkAuto`).
- **Editor de píxeles integrado (Tauri 2 + Canvas 2D)**: vista de inicio (*Launchpad*) y editor en tiempo real con renderizado `NEAREST` estricto, zoom, rejilla, herramientas de dibujo/borrado/relleno, paletas y deshacer/rehacer.
- **Modo Sprite Sheet**: extracción automática de frames desde una tira horizontal o una carpeta de imágenes, normalización de escala y paleta compartida, vista previa animada y exportación compatible con Unity (`*_sheet_<N>x1.png`).
- **Procesamiento por lotes (Batch)**: convierte carpetas completas en paralelo con `rayon`.
- **Auto-importador para Unity 6**: incluye `unity/PixelArtImporter.cs` para configurar automáticamente `Point`, sin compresión, sin mipmaps, `PPU = 64`, pivotes y *slicing* de sprite sheets.

## Estructura del repositorio

```text
PIXELAR-R/
├── Cargo.toml                  # Workspace Rust (pixelar-core + src-tauri)
├── crates/
│   └── pixelar-core/           # Motor puro en Rust (sin UI)
│       └── src/
│           ├── background.rs   # Detección de fondo, flood-fill, despill, erosión
│           ├── pixelize.rs     # Auto-crop, AutoGrid, cuantización, paletas y contorno
│           ├── pipeline.rs     # Encuadre (BottomCenter/Center), nombres Unity y PNG
│           ├── spritesheet.rs  # Extracción de frames, escala/paleta compartida y strip
│           ├── editor.rs       # Estado editable, pincel, Bresenham, relleno y Undo/Redo
│           ├── presets.rs      # Carga y guardado de presets JSON
│           ├── batch.rs        # Procesamiento por lotes paralelo (rayon)
│           └── config.rs       # Configuración y enums serializables (serde)
├── src-tauri/                  # Backend de escritorio Tauri 2 (binario pixelar-r)
│   ├── src/main.rs             # Comandos IPC, caché de fondo y gestión de workspace
│   ├── tauri.conf.json         # Configuración de ventana y app Tauri 2
│   └── capabilities/           # Permisos Tauri 2 (diálogos nativos, ventana)
├── ui/                         # Frontend ligero sin bundler (HTML + Tailwind CDN + JS)
│   ├── index.html              # Vistas de Inicio (Launchpad) y Editor Pixel Art
│   └── app.js                  # Controlador Canvas 2D y llamadas IPC a Rust
├── palettes/                   # Paletas .hex incluidas (ej. endesga32.hex)
├── presets/                    # Presets JSON listos para Unity (16px, 32px, 64px, 128px)
└── unity/
    └── PixelArtImporter.cs     # AssetPostprocessor automático para Unity 6 / 2021.2+
```

## Requisitos previos

- **Rust** (edición 2021) y **Cargo** instalados vía [rustup](https://rustup.rs/).
- Requisitos del sistema para **Tauri 2** (en Windows: WebView2 Runtime y herramientas de compilación MSVC).
- No requiere Node.js ni paso de build para el frontend (`ui/` se sirve directamente).

## Uso y comandos

### Ejecutar tests del motor (incluye benchmarks)
```powershell
cargo test --release
```

### Ejecutar la aplicación de escritorio
```powershell
cargo run -p pixelar-r
```

Para máximo rendimiento de procesamiento en imágenes grandes (2048×2048+):
```powershell
cargo run -p pixelar-r --release
```

### Generar instaladores de Windows (Release `.exe` / `.msi`, 100% offline)
```powershell
npx @tauri-apps/cli@2 build
```
Los instaladores quedan en `target/release/bundle/nsis/` (`.exe`) y `target/release/bundle/msi/` (`.msi`).

## Integración con Unity 6

1. Copia `unity/PixelArtImporter.cs` dentro de `Assets/Editor/PixelArtImporter.cs` en tu proyecto Unity 2D.
2. Asegúrate de tener instalado el paquete `2D Sprite` (`com.unity.2d.sprite`).
3. Exporta tus PNGs desde PIXELAR-R hacia una carpeta cuyo path contenga `PixelArt` (por ejemplo, `Assets/Sprites/PixelArt/`).
4. Unity aplicará automáticamente `Filter Mode = Point`, `Compression = None`, `Mipmaps = Off`, `PPU = 64`, pivote (`BottomCenter` para personajes o `Center` para `item`/`icon`/`proj`) y *slicing* automático para archivos `*_sheet_<N>x<M>.png`.

## Licencia

Este proyecto se distribuye bajo licencia **MIT**.
