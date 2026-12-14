# Roadmap — PIXELAR-R (Production 2D Game Dev Edition)

Plan de evolución técnica y artística para llevar **PIXELAR-R** a nivel de herramienta de producción indie/profesional para videojuegos 2D (Unity 6 URP, Godot 4 y pipelines automatizados).

Orden de ejecución acordado: **Fase 1 (Estabilidad Unity)** → **Fase 2 (Diferenciadores Game Dev & Arte)** → **Fase 3 (Benchmarks y Optimización Rust)**.

---

## Fase 1 — Correcciones Críticas de Producción en Unity

- [x] **1.1 Preservar `spriteID` al reimportar Sprite Sheets** (`unity/PixelArtImporter.cs`)
  - Leer los `SpriteRect` previos con `dataProvider.GetSpriteRects()` y sincronizar `ISpriteNameFileIdDataProvider`.
  - Reutilizar `spriteID` por nombre exacto (y fallback posicional en caso de renombrado de archivo) para que `AnimationClip`, `SpriteRenderer` y `Prefabs` nunca pierdan referencias al sobrescribir un PNG.
  - Conservar `border` (9-slice) previo cuando exista.
- [x] **1.2 Corregir jitter sub-píxel y cortes en `ParallaxLayer.cs`** (`unity/ParallaxLayer.cs`)
  - Añadir snapping opcional a la grilla de píxeles (`pixelsPerUnit`) para compatibilidad perfecta con **Pixel Perfect Camera** (sin *shimmering*).
  - Resolver scroll infinito real sin huecos en los bordes de cámara (soporte para `SpriteDrawMode.Tiled` / replicado de tiles o desplazamiento continuo).

---

## Fase 2 — Diferenciadores Profesionales (Game Dev Senior & Pixel Art)

### 2.1 Iluminación 2D URP para Unity 6 (Factor diferencial)
- [x] **Generación automática de Normal Maps estilo Pixel Art** (`crates/pixelar-core/src/lighting.rs`)
  - Cálculo de relieve por distancia a silueta (*bevel* Chamfer 2-pass con domo hemisférico) + gradiente Sobel de luminancia, con cuantización angular opcional para mantener estética pixel art y soporte `tileable_x`.
  - Exportación automática `*_n.png` (incluyendo Sprite Sheets por frame, Parallax y Batch) y enlace como Secondary Texture (`_NormalMap`) en `PixelArtImporter.cs`.
- [x] **Generación de Emission Masks (`*_e.png`) + Simulador Point Light 2D en vivo**
  - Selección interactiva y auto-detección de colores emisivos desde la paleta activa, simulador 2D Point Light a 60 FPS en el lienzo (`Albedo` | `Normal` | `Emisión` | `Luz 2D`) y enlace automático como `_MaskTex` y `_EmissionMap` en Unity.

### 2.2 Calidad Artística Real de Pixel Art
- [x] **Cuantización en espacio perceptual Oklab** (`crates/pixelar-core/src/color.rs`, `pixelize.rs`)
  - Conversión sRGB ↔ Oklab con tabla precomputada (`SRGB_TO_LINEAR_LUT`), Median-Cut y cuantización + Bayer dithering en espacio perceptual Oklab para degradados de piel, sombras y cielos más fieles.
- [x] **Hue Shifting automático en `DarkAuto` Outline** (`hue_shifted_outline_color`)
  - Rotación de matiz en Oklch hacia ancla de sombra fría violeta-índigo (`295°`, antípoda `115°` evitando sombras verde oliva en amarillos/dorados y grises planos en neutros).
- [x] **Seamless Tile real (X / Y)** (`make_seamless_tile` + `fold_seamless_overscan`)
  - Plegado toroidal $C^1$ con rampa coseno en espacio Oklab antes de cuantización/dithering, controles `Seamless X` / `Seamless Y` / `Fusión de costura` y vista previa 3×3 en vivo.

### 2.3 Pipeline de Animación y Atlas 2D
- [x] **Empaquetado 2D en grilla `cols × rows`** (`crates/pixelar-core/src/spritesheet.rs`)
  - Modos `Tira N×1` (`horizontal`), `Grilla 2D` (`compact_2d`, minimiza celdas vacías y protege límite GPU ≤ 2048 px) y `Columnas` (`fixed_cols`), empaquetando Albedo, `_n.png` y `_e.png` en `_sheet_<cols>x<rows>.png`.
- [x] **Sidecar JSON (`*.anim.json`) + Auto-generación de `.anim` en Unity** (`PixelArtImporter.cs`)
  - Exporta metadatos (`frame_count`, `cols`, `rows`, `pixels_per_unit`, pivote, `fps`, `loop_time` y `clips`/tags opcionales), omite celdas vacías al cortar grillas 2D y crea/actualiza los `AnimationClip` (`.anim`) in-place preservando GUIDs y duración exacta `1/fps` del último frame.

### 2.4 Sistema de Palette Swap (Variantes / Skins)
- [x] **Exportación de textura indexada + LUT de paleta (1 px de alto)** (`crates/pixelar-core/src/palette_swap.rs`)
  - Codificador exacto `*_idx.png` (`R=G=B=idx` lineal) + LUT `K×1` ordenada por luminancia Oklab (`*_lut_base.png` y variantes `fire`, `ice`, `poison`, `shadow`, `gold`, `p2`), vista previa en vivo en lienzo (compatible con simulador `Luz 2D`), exportación opcional de PNGs bakeados y shaders listos en `unity/PixelarPaletteSwapURP2D.shader` y `godot/pixelar_palette_swap.gdshader` con soporte automático en `PixelArtImporter.cs` (`sRGB=false`, `NPOT=None`).

### 2.5 Editor de Nivel Producción (`ui/` + `src-tauri/src/project.rs`)
- [x] **Onion Skinning** (`Cebolla` / tecla `O`): frame anterior en rojo translúcido y siguiente en azul debajo del frame activo en modo Sprite Sheet.
- [x] **Pincel Pixel-Perfect (`PP` / tecla `P`)** con limpieza automática de esquinas dobles (*L-jaggies*) y **Simetría en vivo (`Mirror X` / `Mirror Y`)** con guías de eje y doble cursor para pincel, borrador y relleno.
- [x] **Soporte de capas básicas** (añadir, reordenar, opacidad, visibilidad, renombrar, combinar hacia abajo, Undo/Redo multicapa) con persistencia sin pérdida en **`.pixelar` v2** (retrocompatible con v1).
- [x] **Vista "In-Game Readability" (`Vista Juego`)**: ventana flotante en vivo `1× / 2× / 3×` sobre 4 escenarios de juego (Día, Bosque, Noche/Mazmorra, Arena) + **Test de Silueta** pura.

### 2.6 CLI Headless & Multi-Engine
- [x] **Binario `pixelar-cli` (`pixelar`) + Watch Mode** (`crates/pixelar-cli/src/main.rs`)
  - Subcomandos `convert`, `sheet`, `batch` y `watch` (con sondeo de cambios por `(mtime, len)` y modo `--once` para CI/CD), soporte de `--preset`, `--size`, `--layout`, `--normal`, `--emission`, `--palette-swap` y `--godot` sin dependencias externas.
- [x] **Exportador para Godot 4** (`crates/pixelar-core/src/godot.rs` + botón `Godot 4` en la UI)
  - Genera archivos `.png.import` sin pérdida (`compress/mode=0`, sin mipmaps, `compress/normal_map=1` para `*_n.png`), detecta automáticamente la raíz `project.godot` para rutas `res://` y construye recursos `SpriteFrames` (`.tres`, `format=3`) con `AtlasTexture` 2D y soporte multi-clip.

---

## Fase 3 — Benchmarks y Optimización Medida (`rust-performance`)

> Regla estricta: **medir primero, optimizar después, validar contra baseline** (`cargo bench -p pixelar-core --bench pipeline_bench`).

- [x] **3.1 Suite de benchmarks estadísticos con baseline** (`crates/pixelar-core/benches/pipeline_bench.rs`)
  - 11 benchmarks con fixtures procedurales realistas (sprite 2048×2048 con ruido/antialiasing/motas, tira 8×256, paisaje 1920×1080 Seamless + Oklab + Bayer 4×4, Normal/Emission, Palette Swap y Parallax), `std::hint::black_box`, mediana/IQR y guardado/comparación JSON (`--save-baseline` / `--compare-baseline`).
- [x] **3.2 Optimización de hot paths medidos en `pixelar-core`**
  - `color.rs`: `fast_cbrt_nonneg` (semilla IEEE-754 + 2 pasos Newton-Raphson vectorizables, roundtrip sRGB bit-exacto).
  - `pixelize.rs`: `auto_crop` paralelo; `detect_pixel_grid_size_cropped` en enteros `u64`/`abs_diff` paralelo; `downscale_dominant` paralelo con scratch reutilizable por hilo (`for_each_init`) y `select_nth_unstable` ($O(n)$); `build_median_cut_palette` con corte temprano sin `BTreeSet`, buffer plano único + `select_nth_unstable_by` in-place y rangos precalculados; `quantize_to_palette` paralelo; `downscale_area_rect` zero-copy ROI para `Cover`; unificación de `pixelize_sprite` y `pixelize_sprite_configured`.
  - `background.rs` + `spritesheet.rs`: eliminación de divisiones 64-bit (`% wu`, `/ wu`) en flood-fill/DFS; detección de borde y erosión paralelas + actualización incremental de `snap` en `despill_border_pixels`; `natural_cmp` sin allocaciones `String`.
  - `palette_swap.rs`: `extract_unique_rgb_colors` híbrido L1 (`<= 64`) + `sort_unstable`/`dedup` $O(N \log N)$ (de `2788 ms` → `14.88 ms`, **-99.5%**) y codificación paralela con caché L1 de 1024 slots.
- [x] **3.3 Optimización del backend Tauri (`src-tauri/`) y `pixelar-cli`**
  - Eliminado el riesgo cuadrático en `extract_hex_palette` (`main.rs`, `project.rs`, `ai.rs`, `pixelar-cli`) reutilizando `extract_unique_rgb_colors`.
  - Migrados los hot paths interactivos de sliders (`process_current_image` y `generate_lighting_preview`) de JSON+Base64 a respuesta binaria cruda **`tauri::ipc::Response`** (`[u32 meta_len][JSON][RGBA crudo]`).
