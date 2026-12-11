# Contexto Técnico — PIXELAR-R

Documento de referencia para colaboradores y agentes de IA que trabajen en este repositorio.

## 1. Visión general

**PIXELAR-R** es la reescritura nativa en **Rust** del motor de Pixelar, acoplada a una aplicación de escritorio en **Tauri 2**. Su objetivo es transformar imágenes generadas por IA (PNG/JPG/WebP/BMP) en sprites y sprite sheets de Pixel Art 2D deterministas y listos para importar directamente en **Unity 6** (`PPU = 64`).

Principios de diseño:
- **100% local y determinista**: todo el procesamiento ocurre en memoria con `pixelar-core` (sin servicios cloud obligatorios).
- **Separación estricta Core / UI**: `crates/pixelar-core` no tiene dependencias de Tauri ni de interfaz; puede probarse y reutilizarse de forma independiente.
- **Frontend sin bundler**: `ui/` usa HTML5 + JavaScript vanilla + Tailwind CSS (CDN), cargado directamente por Tauri (`frontendDist: "../ui"`).

## 2. Arquitectura del Workspace

Definido en `Cargo.toml` (Rust edition 2021, resolver 2, licencia MIT):

1. **`crates/pixelar-core`** (librería):
   - Dependencias: `image` (`png`, `jpeg`, `webp`, `bmp`), `rayon`, `serde`, `serde_json`.
   - `config.rs`: `PixelarConfig` y enums (`Alignment`, `BgMode`, `SamplingMode`, `OutlineMode`) serializables en `snake_case` compatibles con presets JSON de Pixelar.
   - `background.rs`: detección de color de fondo en 4 esquinas, `remove_solid_background` con *flood-fill* 4-conectado (evita perforar colores internos iguales al fondo salvo `remove_interior_holes`), limpieza de motas, *despill* multipasada y erosión de bordes.
   - `pixelize.rs`: *auto-crop*, detección automática de grilla IA (`AutoGrid`), downscale (`Dominant`, `BlockCenter`, `Nearest`), binarización estricta del canal alfa (`0` o `255`), cuantización *Median-Cut* sin *dithering*, carga de paletas `.hex` y generación de contorno 1px (`None`, `Black`, `DarkAuto`).
   - `pipeline.rs`: `process_image`, `frame_sprite` (`BottomCenter` / `Center` + `padding`), `build_unity_filename` (`spr_<nombre>_<W>x<H>.png`) y `export_png` sin pérdida.
   - `spritesheet.rs`: `extract_frames_from_strip` (componentes conectados), `process_frame_list`, `process_folder_to_spritesheet` (escala y paleta coherente entre frames, empaquetado horizontal) y `build_spritesheet_filename` (`*_sheet_<N>x1.png`).
   - `editor.rs`: modelo de edición de píxeles (pincel 1–3 px, línea Bresenham, relleno, `shift_region`, `wave_region`, `recolor`, `flip_horizontal`, Undo/Redo).
   - `presets.rs`: lectura/escritura de archivos JSON en `presets/` con metadatos (`name`, `description`, `config`).
   - `batch.rs`: `process_batch_parallel` sobre directorios completos usando `rayon`.

2. **`src-tauri`** (binario `pixelar-r`):
   - Dependencias: `pixelar-core`, `tauri` v2, `tauri-plugin-dialog` v2, `serde`, `serde_json`, `base64`, `image`.
   - `src/main.rs`: gestiona `Mutex<AppState>` con:
     - `source_path`, `source_image`: imagen actualmente abierta en el editor.
     - `bg_cache`: caché de la etapa de remoción de fondo indexada por `BgCacheKey` para que cambios en resolución, paleta o contorno respondan casi instantáneamente sin repetir el *flood-fill*.
     - `project_root`: detecta la raíz buscando la carpeta `presets/` en `cwd` o su directorio padre; resuelve `presets/`, `palettes/` y `output/`.
   - **Comandos IPC expuestos (`#[tauri::command]`)**:
     - `open_image_file(path)` → abre imagen, guarda en estado y devuelve miniatura PNG en Base64.
     - `process_current_image(cfg)` → ejecuta pipeline sobre la imagen abierta (aprovechando `bg_cache`) y devuelve buffer RGBA en Base64 + paleta hex + tiempo en ms + nombre Unity.
     - `process_strip_file(path, cfg)` → extrae y procesa frames desde una tira horizontal.
     - `process_frames_folder(folder, cfg)` → procesa una carpeta de frames en sprite sheet.
     - `export_rgba_png(width, height, rgba_b64, output_path)` → guarda un buffer RGBA editado como PNG.
     - `export_to_default_output(width, height, rgba_b64, filename)` → guarda directamente en `<project_root>/output/`.
     - `list_presets()`, `load_preset_file(name)`, `save_preset_file(name, cfg)`.
     - `list_palettes()`.
     - `run_batch_job(input_dir, output_dir, cfg)` → ejecuta `process_batch_parallel` y devuelve resumen.
     - `get_workspace_info()` → devuelve rutas del workspace y las 6 exportaciones PNG más recientes de `output/`.

3. **`ui/`** (frontend):
   - `index.html`: interfaz oscura (estética Stitch UI) dividida en `view-home` (Launchpad con acciones rápidas, rutas Unity/output y plantillas) y `view-editor` (lienzo pixel art, inspector de parámetros, herramientas de dibujo, paletas y timeline de sprite sheet).
   - `app.js`: usa `window.__TAURI__.core.invoke` y `window.__TAURI__.dialog` (`withGlobalTauri: true` en `tauri.conf.json`). Mantiene el buffer activo `Uint8ClampedArray` en memoria para edición a 60 FPS en HTML5 Canvas con `imageSmoothingEnabled = false`.

4. **Recursos compartidos**:
   - `presets/`: presets JSON preconfigurados (`item_16px.json`, `personaje_32px.json`, `personaje_64px.json`, `enemigo_64px.json`, `personaje_128px.json`).
   - `palettes/`: paletas en formato `.hex` (`endesga32.hex`).
   - `unity/PixelArtImporter.cs`: `AssetPostprocessor` para Unity 2021.2+ / Unity 6 que intercepta cualquier textura cuya ruta contenga `PixelArt` y aplica `Point`, sin compresión, sin mipmaps, `PPU = 64`, pivote por tipo de asset y *slicing* automático si coincide con `_sheet_<cols>x<rows>`.

## 3. Copiloto IA (Arquitectura BYOK — Bring Your Own Key)

El Copiloto IA de PIXELAR-R es **estrictamente personal por usuario (BYOK)** y **no utiliza ningún modelo compartido ni backend intermediario**:
- Cada usuario configura su propia API Key, proveedor, modelo y (opcionalmente) `base_url` personalizado desde la pestaña **Chat IA** o la pantalla de inicio.
- La configuración se persiste localmente en `<project_root>/.pixelar_ai.json` (excluido en `.gitignore`; nunca se sube al repositorio ni se embebe en el binario).
- Proveedores soportados desde el equipo del usuario:
  - **Google Gemini** (`gemini`, vía `generativelanguage.googleapis.com`).
  - **OpenCode Go / Free** (`opencode`, `opencode_free`, protocolo OpenAI-compatible).
  - **OpenAI-compatible / Local (Ollama, LM Studio, etc.)** (`custom`, configurable con `base_url` y API key opcional para endpoints locales).
- El Copiloto traduce instrucciones en lenguaje natural a **acciones deterministas en `pixelar-core::editor`** (`wave_region`, `shift_region`, `recolor`, `flip_horizontal`, `erase_region`, `paint_pixel`, `flood_fill`, `export_sprite`) aplicadas sobre la selección activa (`M`) o el lienzo completo, preservando la coherencia píxel a píxel del sprite.

## 4. Convenciones y contratos importantes

- **Formato de proyecto `.pixelar` (`src-tauri/src/project.rs`)**:
  - Archivo JSON versionado (`version: 1`) con PNGs embebidos en Base64 (sin pérdida) que conserva el sprite editado exacto (o todos los frames en modo Sprite Sheet), el objeto `PixelarConfig` completo, la referencia opcional a la imagen original (`source_path`) y el estado del editor (colores, pincel, grilla, FPS).
  - Expuesto vía `save_project_file` (`Ctrl+S` / botón **Guardar proyecto**) y `load_project_file` (integrado en **Abrir...** y **Archivos Recientes** sin sobrescribir ediciones manuales).
- **Alfa binario**: las salidas del pipeline garantizan píxeles con alfa estrictamente `0` o `255` (sin semitransparencias residuales).
- **Modo Paisaje / Fondo (`pixelize_background` + Bayer dithering)**:
  - Tercer modo en la barra superior (`Sprite Individual` | `Sprite Sheet` | `Paisaje / Fondo`), 100% opaco sin recorte de fondo ni contorno.
  - Resoluciones 16:9 estándar (`320×180`, `480×270`, `640×360`, Custom hasta 1280px), encuadre `Cover` / `Contain` / `Stretch`, **Bayer Dithering ordenado (`2×2` / `4×4`)** con intensidad `0–100%`, y vista previa en vivo de repetición horizontal (**Tile X**).
  - Convención Unity: `bg_<nombre>_<W>x<H>.png` (o `*_tile.png` → `PixelArtImporter.cs` aplica pivote `Center` y `WrapMode = Repeat` automáticamente).
  - **Capas Parallax (Fase 2, `crates/pixelar-core/src/parallax.rs`)**: división en 2–4 bandas de profundidad con horizontes ajustables y ondulación opcional, vista previa de scroll Parallax a 60 FPS en Canvas, exportación por capas (`bg_<nombre>_<W>x<H>_layer0[_tile].png`...) y componente listo para Unity en `unity/ParallaxLayer.cs`.
- **Convención de nombres Unity**:
  - Sprites individuales: `spr_<nombre>_<W>x<H>.png` (pivote `Center` si el nombre contiene `item`, `icon` o `proj`; `BottomCenter` en caso contrario).
  - Sprite sheets: `spr_<nombre>_sheet_<N>x1.png` (cortados automáticamente en `N` columnas × `1` fila con pivote `BottomCenter`).
- **Archivos generados / ignorados**:
  - `src-tauri/gen/schemas/` es regenerado automáticamente por `tauri-build` y está excluido en `.gitignore`.
  - `/output/` almacena exportaciones locales del usuario y está excluido en `.gitignore`.
  - `.pixelar_ai.json` y `.env` están excluidos para evitar filtrar claves locales.
- **Configuración actual de Tauri (`src-tauri/tauri.conf.json`)**:
  - `bundle.active` está en `true` (targets `nsis` y `msi`, recursos `presets/`, `palettes/` y `unity/` empaquetados; en modo instalado usa `resource_dir` para lectura y `app_local_data_dir` para escritura).
  - `security.csp` está activo y restringido a `'self'` (`ui/assets/tailwind.css` + `ui/assets/fonts.css` + fuentes `.woff2` locales, 100% offline sin CDN).

## 5. Verificación y pruebas

- Tests unitarios y benchmarks en `crates/pixelar-core/src/lib.rs`:
  - `flood_fill_protects_interior_matching_background`
  - `auto_grid_and_outline_pipeline_64x64`
  - `loads_python_json_preset_compatibly` (requiere `presets/personaje_64px.json`)
  - `benchmark_2048x2048_speed`
- Comando principal de verificación: `cargo test --release`
- Compilación completa del workspace: `cargo check --workspace`
