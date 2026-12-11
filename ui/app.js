/* PIXELAR-R Frontend Controller — Conectado al motor nativo Rust vía Tauri 2 */

const invoke = (cmd, args = {}) => window.__TAURI__.core.invoke(cmd, args);
const dialog = () => window.__TAURI__.dialog;

const ZOOM_LEVELS = [1, 2, 3, 4, 5, 6, 8, 10, 12, 16, 20, 24, 32];
const BASIC_SWATCHES = [
  '#100e18', '#262b44', '#3a4466', '#5a6988', '#8b9bb4', '#ffffff',
  '#3e2731', '#733e39', '#be4a2f', '#d77643', '#ead4aa', '#e4a672',
  '#a22633', '#e43b44', '#f77622', '#feae34', '#fee761', '#ff0044',
  '#193c3e', '#265c42', '#3e8948', '#63c74d', '#124e89', '#0099db',
  '#2ce8f5', '#68386c', '#b55088', '#f6757a', '#e8b796', '#c28569',
];

const state = {
  view: 'home', // 'home' | 'editor'
  unityExportDir: localStorage.getItem('pixelar_unity_dir') || '',
  mode: 'single', // 'single' | 'sheet'
  hasImage: false,
  sourcePath: null,
  currentProjectPath: null,
  sheetSourceKind: null, // 'strip' | 'folder'
  sheetSourcePath: null,
  unityFilename: 'spr_sprite_64x64.png',

  // Active pixel buffer in HTML5 canvas editor
  imgW: 0,
  imgH: 0,
  rgba: null, // Uint8ClampedArray
  undoStack: [],
  redoStack: [],

  // Sprite sheet frames
  frames: [], // [{w, h, rgba}]
  animIdx: 0,
  animTimer: null,

  // View & Editor tools
  zoom: 8,
  offsetX: 0,
  offsetY: 0,
  showGrid: false,
  tool: 'pan',
  brushSize: 1,
  primaryColor: '#100e18',
  secondaryColor: '#ffffff',
  paletteTab: 'sprite',
  spritePalette: [],
  selection: null, // {x0, y0, x1, y1}
  hoverPx: null,
  aiConfigured: false,
  aiBusy: false,
  aiHistory: [],

  // Parallax layers (Phase 2 — Background mode)
  parallax: {
    enabled: false,
    count: 3,
    cuts: [38, 72],
    wave: 0,
    layers: [], // [{ label, speed, w, h, rgba, rgba_b64, canvas }]
    playing: false,
    cameraX: 0,
    speed: 40,
    rafId: null,
    lastTs: 0,
  },

  // Config synced with Rust PixelarConfig
  cfg: {
    target_width: 64,
    target_height: 64,
    pixels_per_unit: 64,
    alignment: 'bottom_center',
    padding: 0,
    remove_background: true,
    bg_mode: 'flood_fill',
    bg_tolerance: 30,
    despill: true,
    erode_edges: 0,
    remove_interior_holes: false,
    sampling_mode: 'auto_grid',
    alpha_threshold: 110,
    max_colors: 24,
    palette_path: null,
    outline_mode: 'none',
    cleanup_orphans: false,
    adjust_colors: false,
    contrast: 0,
    saturation: 0,
    is_background_mode: false,
    bg_fit_mode: 'cover',
    dither_mode: 'none',
    dither_strength: 35,
    tileable_x: false,
  },
};

const $ = (id) => document.getElementById(id);
const canvas = $('pixel-canvas');
const ctx = canvas.getContext('2d');
const offCanvas = document.createElement('canvas');
const offCtx = offCanvas.getContext('2d');

// ---------------------------------------------------------------------------
// Base64 <-> Uint8ClampedArray helpers
// ---------------------------------------------------------------------------
function b64ToBytes(b64) {
  const bin = atob(b64);
  const out = new Uint8ClampedArray(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

function bytesToB64(bytes) {
  let bin = '';
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    bin += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(bin);
}

function hexToRgba(hex) {
  const c = hex.replace('#', '');
  return [
    parseInt(c.slice(0, 2), 16),
    parseInt(c.slice(2, 4), 16),
    parseInt(c.slice(4, 6), 16),
    255,
  ];
}

function rgbToHex(r, g, b) {
  return '#' + [r, g, b].map((v) => v.toString(16).padStart(2, '0')).join('');
}

// ---------------------------------------------------------------------------
// Canvas Rendering (60 FPS, strict NEAREST / imageSmoothingEnabled = false)
// ---------------------------------------------------------------------------
function syncCanvasResolution() {
  const well = $('canvas-well');
  const cw = well.clientWidth;
  const ch = well.clientHeight;
  if (cw <= 0 || ch <= 0) return false;
  const dpr = window.devicePixelRatio || 1;
  const targetW = Math.max(1, Math.round(cw * dpr));
  const targetH = Math.max(1, Math.round(ch * dpr));
  if (canvas.width !== targetW || canvas.height !== targetH) {
    canvas.width = targetW;
    canvas.height = targetH;
    canvas.style.width = `${cw}px`;
    canvas.style.height = `${ch}px`;
  }
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  return true;
}

function resizeCanvasToWell() {
  if (!syncCanvasResolution()) return;
  redraw();
}

function fitToView() {
  if (!state.rgba) return;
  syncCanvasResolution();
  const well = $('canvas-well');
  const cw = Math.max(200, well.clientWidth);
  const ch = Math.max(200, well.clientHeight);
  const ideal = Math.max(1, Math.min(32, Math.floor(Math.min((cw - 32) / state.imgW, (ch - 32) / state.imgH))));
  state.zoom = ideal;
  state.offsetX = Math.floor((cw - state.imgW * state.zoom) / 2);
  state.offsetY = Math.floor((ch - state.imgH * state.zoom) / 2);
  $('lbl-zoom').textContent = `${state.zoom}x`;
  redraw();
}

function redraw() {
  if (!syncCanvasResolution()) return;
  const well = $('canvas-well');
  const cw = well.clientWidth;
  const ch = well.clientHeight;
  ctx.clearRect(0, 0, cw, ch);

  if (!state.rgba || state.imgW === 0 || state.imgH === 0) return;

  offCanvas.width = state.imgW;
  offCanvas.height = state.imgH;
  offCtx.putImageData(new ImageData(state.rgba, state.imgW, state.imgH), 0, 0);

  const z = state.zoom;
  const dx = Math.round(state.offsetX);
  const dy = Math.round(state.offsetY);
  const dw = state.imgW * z;
  const dh = state.imgH * z;

  ctx.imageSmoothingEnabled = false;
  const useParallax = state.mode === 'background' && state.parallax.enabled && state.parallax.layers.length > 0;
  if (useParallax) {
    ctx.save();
    ctx.beginPath();
    if (state.cfg.tileable_x) {
      ctx.rect(dx - dw, dy, dw * 3, dh);
    } else {
      ctx.rect(dx, dy, dw, dh);
    }
    ctx.clip();

    const startTile = state.cfg.tileable_x ? -1 : 0;
    const endTile = state.cfg.tileable_x ? 1 : 0;
    for (const layer of state.parallax.layers) {
      const shiftPx = ((state.parallax.cameraX * layer.speed) % state.imgW + state.imgW) % state.imgW;
      const shiftScreen = Math.round(shiftPx * z);
      for (let t = startTile - 1; t <= endTile + 1; t++) {
        ctx.drawImage(layer.canvas, dx + t * dw - shiftScreen, dy, dw, dh);
      }
    }
    ctx.restore();

    // Horizon split guide lines when paused
    if (!state.parallax.playing) {
      ctx.save();
      ctx.strokeStyle = 'rgba(255, 185, 95, 0.75)';
      ctx.lineWidth = 1;
      ctx.setLineDash([4, 4]);
      for (const pct of state.parallax.cuts) {
        const gy = dy + Math.round((pct / 100) * dh) + 0.5;
        ctx.beginPath();
        ctx.moveTo(dx, gy);
        ctx.lineTo(dx + dw, gy);
        ctx.stroke();
      }
      ctx.restore();
    }
  } else {
    // Vista previa de repetición horizontal (Tile X) para fondos / side-scrollers
    if (state.mode === 'background' && state.cfg.tileable_x) {
      ctx.save();
      ctx.globalAlpha = 0.72;
      ctx.drawImage(offCanvas, dx - dw, dy, dw, dh);
      ctx.drawImage(offCanvas, dx + dw, dy, dw, dh);
      ctx.restore();
    }
    ctx.drawImage(offCanvas, dx, dy, dw, dh);
  }

  if (state.mode === 'background' && state.cfg.tileable_x) {
    ctx.save();
    ctx.strokeStyle = 'rgba(78, 222, 163, 0.75)';
    ctx.lineWidth = 1;
    ctx.setLineDash([4, 4]);
    ctx.beginPath();
    ctx.moveTo(dx + 0.5, dy);
    ctx.lineTo(dx + 0.5, dy + dh);
    ctx.moveTo(dx + dw + 0.5, dy);
    ctx.lineTo(dx + dw + 0.5, dy + dh);
    ctx.stroke();
    ctx.restore();
  }

  // Pixel grid overlay
  if (state.showGrid && z >= 4) {
    ctx.strokeStyle = 'rgba(227, 226, 231, 0.12)';
    ctx.lineWidth = 1;
    ctx.beginPath();
    for (let x = 1; x < state.imgW; x++) {
      const gx = dx + x * z + 0.5;
      ctx.moveTo(gx, dy);
      ctx.lineTo(gx, dy + dh);
    }
    for (let y = 1; y < state.imgH; y++) {
      const gy = dy + y * z + 0.5;
      ctx.moveTo(dx, gy);
      ctx.lineTo(dx + dw, gy);
    }
    ctx.stroke();
  }

  // Sprite border
  ctx.strokeStyle = '#3C4A42';
  ctx.lineWidth = 1;
  ctx.strokeRect(dx + 0.5, dy + 0.5, dw, dh);

  // Active Marquee Selection
  if (state.selection) {
    const { x0, y0, x1, y1 } = state.selection;
    ctx.save();
    ctx.strokeStyle = '#FFB95F';
    ctx.lineWidth = 2;
    ctx.setLineDash([5, 3]);
    ctx.strokeRect(dx + x0 * z, dy + y0 * z, (x1 - x0) * z, (y1 - y0) * z);
    ctx.restore();
  }

  // Hover brush cursor
  if (state.hoverPx && state.tool !== 'pan') {
    const { x, y } = state.hoverPx;
    const b = (state.tool === 'pencil' || state.tool === 'eraser') ? state.brushSize : 1;
    const half = Math.floor(b / 2);
    ctx.strokeStyle = state.tool === 'eraser' ? '#FFB4AB' : '#4EDEA3';
    ctx.lineWidth = 1.5;
    ctx.strokeRect(dx + (x - half) * z + 0.5, dy + (y - half) * z + 0.5, b * z - 1, b * z - 1);
  }
}

// ---------------------------------------------------------------------------
// Pixel Editing Operations (with Undo/Redo)
// ---------------------------------------------------------------------------
function pushUndo() {
  if (!state.rgba) return;
  state.undoStack.push(new Uint8ClampedArray(state.rgba));
  if (state.undoStack.length > 40) state.undoStack.shift();
  state.redoStack = [];
}

function undo() {
  if (!state.undoStack.length) return;
  state.redoStack.push(new Uint8ClampedArray(state.rgba));
  state.rgba = state.undoStack.pop();
  syncActiveFrameFromCanvas();
  redraw();
}

function redo() {
  if (!state.redoStack.length) return;
  state.undoStack.push(new Uint8ClampedArray(state.rgba));
  state.rgba = state.redoStack.pop();
  syncActiveFrameFromCanvas();
  redraw();
}

function paintBrush(cx, cy, rgba) {
  const half = Math.floor(state.brushSize / 2);
  let changed = false;
  for (let dy = -half; dy < -half + state.brushSize; dy++) {
    for (let dx = -half; dx < -half + state.brushSize; dx++) {
      const x = cx + dx, y = cy + dy;
      if (x < 0 || x >= state.imgW || y < 0 || y >= state.imgH) continue;
      const idx = (y * state.imgW + x) * 4;
      if (
        state.rgba[idx] !== rgba[0] ||
        state.rgba[idx + 1] !== rgba[1] ||
        state.rgba[idx + 2] !== rgba[2] ||
        state.rgba[idx + 3] !== rgba[3]
      ) {
        state.rgba[idx] = rgba[0];
        state.rgba[idx + 1] = rgba[1];
        state.rgba[idx + 2] = rgba[2];
        state.rgba[idx + 3] = rgba[3];
        changed = true;
      }
    }
  }
  return changed;
}

function paintLine(x0, y0, x1, y1, rgba) {
  let dx = Math.abs(x1 - x0), dy = Math.abs(y1 - y0);
  let sx = x0 < x1 ? 1 : -1, sy = y0 < y1 ? 1 : -1;
  let err = dx - dy, cx = x0, cy = y0, changed = false;
  while (true) {
    if (paintBrush(cx, cy, rgba)) changed = true;
    if (cx === x1 && cy === y1) break;
    const e2 = 2 * err;
    if (e2 > -dy) { err -= dy; cx += sx; }
    if (e2 < dx) { err += dx; cy += sy; }
  }
  return changed;
}

function floodFill(sx, sy, rgba) {
  const startIdx = (sy * state.imgW + sx) * 4;
  const t = [state.rgba[startIdx], state.rgba[startIdx + 1], state.rgba[startIdx + 2], state.rgba[startIdx + 3]];
  if (t[0] === rgba[0] && t[1] === rgba[1] && t[2] === rgba[2] && t[3] === rgba[3]) return false;
  pushUndo();
  const visited = new Uint8Array(state.imgW * state.imgH);
  const q = [[sx, sy]];
  visited[sy * state.imgW + sx] = 1;
  while (q.length) {
    const [x, y] = q.pop();
    const idx = (y * state.imgW + x) * 4;
    state.rgba[idx] = rgba[0]; state.rgba[idx + 1] = rgba[1]; state.rgba[idx + 2] = rgba[2]; state.rgba[idx + 3] = rgba[3];
    for (const [nx, ny] of [[x - 1, y], [x + 1, y], [x, y - 1], [x, y + 1]]) {
      if (nx >= 0 && nx < state.imgW && ny >= 0 && ny < state.imgH) {
        const p = ny * state.imgW + nx;
        if (!visited[p]) {
          const i = p * 4;
          if (state.rgba[i] === t[0] && state.rgba[i + 1] === t[1] && state.rgba[i + 2] === t[2] && state.rgba[i + 3] === t[3]) {
            visited[p] = 1;
            q.push([nx, ny]);
          }
        }
      }
    }
  }
  syncActiveFrameFromCanvas();
  redraw();
  return true;
}

function syncActiveFrameFromCanvas() {
  if (state.mode === 'sheet' && state.frames.length) {
    state.frames[state.animIdx].rgba = new Uint8ClampedArray(state.rgba);
  }
}

// ---------------------------------------------------------------------------
// Canvas Pointer Events
// ---------------------------------------------------------------------------
function canvasToPixel(e) {
  if (!state.rgba) return null;
  const rect = canvas.getBoundingClientRect();
  const x = Math.floor((e.clientX - rect.left - state.offsetX) / state.zoom);
  const y = Math.floor((e.clientY - rect.top - state.offsetY) / state.zoom);
  if (x >= 0 && x < state.imgW && y >= 0 && y < state.imgH) return { x, y };
  return null;
}

let draggingPan = null;
let drawingStroke = false;
let erasingStroke = false;
let lastPt = null;
let selStart = null;

canvas.addEventListener('contextmenu', (e) => e.preventDefault());

canvas.addEventListener('wheel', (e) => {
  if (!state.rgba) return;
  e.preventDefault();
  const rect = canvas.getBoundingClientRect();
  const mx = e.clientX - rect.left;
  const my = e.clientY - rect.top;
  const dir = e.deltaY < 0 ? 1 : -1;
  stepZoom(dir, mx, my);
}, { passive: false });

function stepZoom(dir, ax, ay) {
  if (!state.rgba) return;
  const oldZ = state.zoom;
  const candidates = dir > 0 ? ZOOM_LEVELS.filter((z) => z > oldZ) : ZOOM_LEVELS.filter((z) => z < oldZ);
  const newZ = dir > 0 ? (candidates[0] ?? ZOOM_LEVELS[ZOOM_LEVELS.length - 1]) : (candidates[candidates.length - 1] ?? ZOOM_LEVELS[0]);
  if (newZ === oldZ) return;
  const wx = (ax - state.offsetX) / oldZ;
  const wy = (ay - state.offsetY) / oldZ;
  state.zoom = newZ;
  state.offsetX = ax - wx * newZ;
  state.offsetY = ay - wy * newZ;
  $('lbl-zoom').textContent = `${newZ}x`;
  redraw();
}

canvas.addEventListener('pointerdown', (e) => {
  if (!state.rgba) return;
  canvas.setPointerCapture(e.pointerId);
  if (e.button === 1 || (e.button === 0 && state.tool === 'pan')) {
    draggingPan = { sx: e.clientX, sy: e.clientY, ox: state.offsetX, oy: state.offsetY };
    return;
  }
  const pt = canvasToPixel(e);
  if (!pt) return;

  if (state.tool === 'select') {
    if (e.button === 2) {
      state.selection = null;
      updateSelectionLabel();
      redraw();
    } else {
      selStart = pt;
      state.selection = { x0: pt.x, y0: pt.y, x1: pt.x + 1, y1: pt.y + 1 };
      updateSelectionLabel();
      redraw();
    }
    return;
  }

  if (state.tool === 'eyedropper') {
    const idx = (pt.y * state.imgW + pt.x) * 4;
    if (state.rgba[idx + 3] > 0) {
      setPrimaryColor(rgbToHex(state.rgba[idx], state.rgba[idx + 1], state.rgba[idx + 2]));
      selectTool('pencil');
    }
    return;
  }

  if (state.tool === 'fill') {
    floodFill(pt.x, pt.y, hexToRgba(state.primaryColor));
    return;
  }

  if (state.tool === 'replace') {
    const idx = (pt.y * state.imgW + pt.x) * 4;
    if (state.rgba[idx + 3] > 0) {
      const fromHex = rgbToHex(state.rgba[idx], state.rgba[idx + 1], state.rgba[idx + 2]);
      const toHex = e.button === 2 ? state.secondaryColor : state.primaryColor;
      replaceColorInCanvas(fromHex, toHex);
    }
    return;
  }

  drawingStroke = true;
  erasingStroke = e.button === 2 || state.tool === 'eraser';
  pushUndo();
  const col = erasingStroke ? [0, 0, 0, 0] : hexToRgba(state.primaryColor);
  if (paintBrush(pt.x, pt.y, col)) {
    syncActiveFrameFromCanvas();
    redraw();
  }
  lastPt = pt;
});

canvas.addEventListener('pointermove', (e) => {
  if (draggingPan) {
    state.offsetX = draggingPan.ox + (e.clientX - draggingPan.sx);
    state.offsetY = draggingPan.oy + (e.clientY - draggingPan.sy);
    redraw();
    return;
  }
  const pt = canvasToPixel(e);
  state.hoverPx = pt;
  $('lbl-cursor-pos').textContent = pt ? `Cursor: X:${pt.x} Y:${pt.y} • Pincel ${state.brushSize}px` : 'Atajos: H M B E I G • X Color • 1/2/3 Pincel';

  if (selStart && pt) {
    state.selection = {
      x0: Math.min(selStart.x, pt.x),
      y0: Math.min(selStart.y, pt.y),
      x1: Math.max(selStart.x, pt.x) + 1,
      y1: Math.max(selStart.y, pt.y) + 1,
    };
    updateSelectionLabel();
  } else if (drawingStroke && pt) {
    const col = erasingStroke ? [0, 0, 0, 0] : hexToRgba(state.primaryColor);
    const changed = lastPt ? paintLine(lastPt.x, lastPt.y, pt.x, pt.y, col) : paintBrush(pt.x, pt.y, col);
    if (changed) syncActiveFrameFromCanvas();
    lastPt = pt;
  }
  redraw();
});

canvas.addEventListener('pointerup', () => {
  draggingPan = null;
  drawingStroke = false;
  lastPt = null;
  selStart = null;
});

// ---------------------------------------------------------------------------
// Rust Backend Integration
// ---------------------------------------------------------------------------
let renderTimer = null;
let processSeq = 0;
let isOpeningFile = false;
let isProcessing = false;
let pendingProcess = false;

function normalizePathKey(p) {
  return String(p || '').replace(/^\\\\\?\\/, '').replace(/\//g, '\\').toLowerCase();
}

function scheduleProcess(delay = 35) {
  if ((state.mode === 'single' || state.mode === 'background') && !state.hasImage) return;
  if (state.mode === 'sheet' && !state.sheetSourcePath) return;
  clearTimeout(renderTimer);
  renderTimer = setTimeout(() => {
    if (isProcessing) {
      pendingProcess = true;
      return;
    }
    runRustProcess();
  }, delay);
}

async function runRustProcess() {
  isProcessing = true;
  pendingProcess = false;
  const seq = ++processSeq;
  try {
    if (state.mode === 'single' || state.mode === 'background') {
      const res = await invoke('process_current_image', { cfg: state.cfg });
      if (seq !== processSeq) return;
      const sizeChanged = state.imgW !== res.width || state.imgH !== res.height;
      state.imgW = res.width;
      state.imgH = res.height;
      state.rgba = b64ToBytes(res.rgba_b64);
      state.undoStack = [];
      state.redoStack = [];
      state.spritePalette = res.palette;
      state.unityFilename = res.unity_filename;

      $('canvas-empty-hint').classList.add('hidden');
      $('lbl-canvas-meta').textContent = `${res.width}×${res.height} px • ${res.color_count} colores • PPU ${state.cfg.pixels_per_unit}`;
      $('lbl-rust-status').textContent = `● Motor Rust local (${res.elapsed_ms.toFixed(1)} ms)`;
      $('lbl-unity-name').textContent = `Unity: ${res.unity_filename}`;
      setExportEnabled(true);
      renderSwatches();
      if (state.mode === 'background' && state.parallax.enabled) {
        refreshParallaxLayers();
      }
      if (sizeChanged) fitToView(); else redraw();
    } else {
      const cmd = state.sheetSourceKind === 'strip' ? 'process_strip_file' : 'process_frames_folder';
      const arg = state.sheetSourceKind === 'strip' ? { path: state.sheetSourcePath, cfg: state.cfg } : { folder: state.sheetSourcePath, cfg: state.cfg };
      const res = await invoke(cmd, arg);
      if (seq !== processSeq) return;
      state.frames = res.frames.map((f) => ({ w: f.width, h: f.height, rgba: b64ToBytes(f.rgba_b64) }));
      state.animIdx = 0;
      state.spritePalette = res.palette;
      state.unityFilename = res.unity_filename;
      loadAnimFrame(0, true);
      $('canvas-empty-hint').classList.add('hidden');
      $('lbl-canvas-meta').textContent = `${state.frames.length} frames • ${res.sheet_width}×${res.sheet_height} px • PPU ${state.cfg.pixels_per_unit}`;
      $('lbl-rust-status').textContent = `● Motor Rust local (${res.elapsed_ms.toFixed(1)} ms)`;
      $('lbl-unity-name').textContent = `Unity: ${res.unity_filename}`;
      setExportEnabled(true);
      renderSwatches();
      startAnimation();
    }
  } catch (err) {
    if (seq !== processSeq) return;
    $('lbl-rust-status').textContent = `⚠ ${err}`;
  } finally {
    isProcessing = false;
    if (pendingProcess) {
      pendingProcess = false;
      runRustProcess();
    }
  }
}

function loadAnimFrame(idx, fit = false) {
  if (!state.frames.length) return;
  state.animIdx = ((idx % state.frames.length) + state.frames.length) % state.frames.length;
  const f = state.frames[state.animIdx];
  state.imgW = f.w;
  state.imgH = f.h;
  state.rgba = new Uint8ClampedArray(f.rgba);
  $('lbl-frame-counter').textContent = `Frame ${state.animIdx + 1} / ${state.frames.length}`;
  if (fit) fitToView(); else redraw();
}

function startAnimation() {
  stopAnimation();
  if (state.frames.length < 2) return;
  const fps = parseInt($('sel-fps').value, 10) || 8;
  $('btn-play-pause').textContent = '⏸ Pausar';
  state.animTimer = setInterval(() => loadAnimFrame(state.animIdx + 1, false), Math.round(1000 / fps));
}

function stopAnimation() {
  if (state.animTimer) clearInterval(state.animTimer);
  state.animTimer = null;
  $('btn-play-pause').textContent = '▶ Reproducir';
}

function buildExportRgbaPayload() {
  if (state.mode === 'single' || state.mode === 'background') {
    return { width: state.imgW, height: state.imgH, rgba_b64: bytesToB64(state.rgba) };
  }
  const fw = state.frames[0].w, fh = state.frames[0].h;
  const sw = fw * state.frames.length;
  const out = new Uint8ClampedArray(sw * fh * 4);
  state.frames.forEach((f, i) => {
    for (let y = 0; y < fh; y++) {
      const srcRow = y * fw * 4;
      const dstRow = (y * sw + i * fw) * 4;
      out.set(f.rgba.subarray(srcRow, srcRow + fw * 4), dstRow);
    }
  });
  return { width: sw, height: fh, rgba_b64: bytesToB64(out) };
}

// ---------------------------------------------------------------------------
// UI Wiring
// ---------------------------------------------------------------------------
function setExportEnabled(on) {
  $('btn-save-project').disabled = !on;
  $('btn-export-output').disabled = !on;
  $('btn-export-unity').disabled = !on;
  $('btn-save-as').disabled = !on;
}

function setPrimaryColor(hex) {
  state.primaryColor = hex.toLowerCase();
  $('primary-color-dot').style.background = state.primaryColor;
  $('primary-color-hex').textContent = state.primaryColor.toUpperCase();
  $('input-color-picker').value = state.primaryColor;
  renderSwatches();
}

function renderSwatches() {
  const grid = $('palette-grid');
  grid.innerHTML = '';
  const list = state.paletteTab === 'sprite' && state.spritePalette.length ? state.spritePalette : BASIC_SWATCHES;
  $('lbl-swatch-count').textContent = `${list.length} colores`;
  list.forEach((hex) => {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.title = hex.toUpperCase();
    const sel = hex.toLowerCase() === state.primaryColor;
    btn.className = `h-6 rounded-sm border ${sel ? 'border-primary ring-1 ring-primary' : 'border-outline-variant'}`;
    btn.style.background = hex;
    btn.onclick = () => {
      setPrimaryColor(hex);
      if (state.tool === 'pan' || state.tool === 'eyedropper') selectTool('pencil');
    };
    btn.oncontextmenu = (e) => {
      e.preventDefault();
      state.secondaryColor = hex.toLowerCase();
      $('secondary-color-dot').style.background = state.secondaryColor;
    };
    grid.appendChild(btn);
  });
}

function selectTool(tool) {
  state.tool = tool;
  if (tool !== 'pan') stopAnimation();
  document.querySelectorAll('.tool-btn').forEach((b) => {
    const active = b.dataset.tool === tool;
    b.className = `tool-btn w-11 py-1 rounded flex flex-col items-center justify-center ${active ? 'bg-primary text-on-primary' : 'text-on-surface-variant hover:bg-surface-container-high'}`;
  });
  redraw();
}

function selectBrush(size) {
  state.brushSize = size;
  document.querySelectorAll('.brush-btn').forEach((b) => {
    const active = Number(b.dataset.brush) === size;
    b.className = `brush-btn w-11 py-0.5 rounded font-mono text-[11px] ${active ? 'bg-primary text-on-primary font-bold' : 'bg-surface-container text-on-surface-variant'}`;
  });
  redraw();
}

function updateSelectionLabel() {
  $('lbl-selection-scope').textContent = state.selection
    ? `Selección: (${state.selection.x0},${state.selection.y0}) → (${state.selection.x1},${state.selection.y1})`
    : 'Selección: todo el lienzo (usa M para marcar)';
}

function refreshSpritePaletteFromCanvas() {
  if (!state.rgba) return;
  const set = new Set();
  for (let i = 0; i < state.rgba.length; i += 4) {
    if (state.rgba[i + 3] > 0) {
      set.add(rgbToHex(state.rgba[i], state.rgba[i + 1], state.rgba[i + 2]));
      if (set.size >= 64) break;
    }
  }
  state.spritePalette = Array.from(set).sort();
  renderSwatches();
}

function replaceColorInCanvas(fromHex, toHex) {
  if (!state.rgba) return 0;
  const src = hexToRgba(fromHex);
  const dst = hexToRgba(toHex);
  if (src[0] === dst[0] && src[1] === dst[1] && src[2] === dst[2]) return 0;

  let count = 0;
  for (let i = 0; i < state.rgba.length; i += 4) {
    if (
      state.rgba[i + 3] > 0 &&
      state.rgba[i] === src[0] &&
      state.rgba[i + 1] === src[1] &&
      state.rgba[i + 2] === src[2]
    ) {
      if (count === 0) pushUndo();
      state.rgba[i] = dst[0];
      state.rgba[i + 1] = dst[1];
      state.rgba[i + 2] = dst[2];
      count++;
    }
  }
  if (count > 0) {
    syncActiveFrameFromCanvas();
    refreshSpritePaletteFromCanvas();
    redraw();
    $('lbl-rust-status').textContent = `● Color reemplazado: ${fromHex.toUpperCase()} → ${toHex.toUpperCase()} (${count} px)`;
  } else {
    $('lbl-rust-status').textContent = `○ No se encontraron píxeles con el color ${fromHex.toUpperCase()}`;
  }
  return count;
}

function syncUiFromConfig() {
  $('inp-width').value = state.cfg.target_width;
  $('inp-height').value = state.cfg.target_height;
  $('chk-remove-bg').checked = state.cfg.remove_background;
  $('rng-tolerance').value = state.cfg.bg_tolerance;
  $('val-tolerance').textContent = state.cfg.bg_tolerance;
  $('chk-despill').checked = state.cfg.despill;
  $('chk-holes').checked = state.cfg.remove_interior_holes;
  $('sel-sampling').value = state.cfg.sampling_mode;
  $('rng-alpha').value = state.cfg.alpha_threshold;
  $('val-alpha').textContent = state.cfg.alpha_threshold;
  $('sel-max-colors').value = state.cfg.max_colors ?? '';
  $('rng-padding').value = state.cfg.padding;
  $('val-padding').textContent = `${state.cfg.padding} px`;
  $('chk-cleanup-orphans').checked = !!state.cfg.cleanup_orphans;
  $('chk-adjust-colors').checked = !!state.cfg.adjust_colors;
  $('color-adjust-controls').classList.toggle('hidden', !state.cfg.adjust_colors);
  $('rng-contrast').value = state.cfg.contrast || 0;
  $('val-contrast').textContent = (state.cfg.contrast > 0 ? '+' : '') + (state.cfg.contrast || 0);
  $('rng-saturation').value = state.cfg.saturation || 0;
  $('val-saturation').textContent = (state.cfg.saturation > 0 ? '+' : '') + (state.cfg.saturation || 0);
  $('chk-tile-x').checked = !!state.cfg.tileable_x;
  $('rng-dither-strength').value = state.cfg.dither_strength ?? 35;
  $('val-dither-strength').textContent = `${state.cfg.dither_strength ?? 35}%`;
  $('dither-strength-wrap').classList.toggle('hidden', (state.cfg.dither_mode || 'none') === 'none');

  document.querySelectorAll('.bg-size-btn').forEach((b) => {
    const bw = Number(b.dataset.bgW);
    const bh = Number(b.dataset.bgH);
    const isPreset = [
      [320, 180],
      [480, 270],
      [640, 360],
    ].some(([w, h]) => state.cfg.target_width === w && state.cfg.target_height === h);
    const active = b.dataset.bgW === 'custom'
      ? !isPreset
      : (bw === state.cfg.target_width && bh === state.cfg.target_height);
    b.className = `bg-size-btn py-1 rounded font-mono text-[10px] ${active ? 'bg-primary text-on-primary font-bold' : 'bg-surface-container-lowest text-on-surface-variant'}`;
  });
  document.querySelectorAll('.bg-fit-btn').forEach((b) => {
    const active = b.dataset.bgFit === (state.cfg.bg_fit_mode || 'cover');
    b.className = `bg-fit-btn py-1 rounded text-[11px] ${active ? 'bg-primary text-on-primary font-semibold' : 'bg-surface-container-lowest text-on-surface-variant'}`;
  });
  document.querySelectorAll('.dither-btn').forEach((b) => {
    const active = b.dataset.dither === (state.cfg.dither_mode || 'none');
    b.className = `dither-btn py-1 rounded text-[11px] ${active ? 'bg-primary text-on-primary font-semibold' : 'bg-surface-container-lowest text-on-surface-variant'}`;
  });

  document.querySelectorAll('.size-btn').forEach((b) => {
    const match = Number(b.dataset.size) === state.cfg.target_width && state.cfg.target_width === state.cfg.target_height;
    const isCustom = b.dataset.size === 'custom' && ![16, 32, 64, 128].includes(state.cfg.target_width);
    b.className = `size-btn py-1 rounded font-mono text-[11px] ${(match || isCustom) ? 'bg-primary text-on-primary font-bold' : 'bg-surface-container-lowest text-on-surface-variant'}`;
  });
  document.querySelectorAll('.erode-btn').forEach((b) => {
    const active = Number(b.dataset.erode) === state.cfg.erode_edges;
    b.className = `erode-btn py-0.5 rounded font-mono text-[11px] ${active ? 'bg-primary text-on-primary font-bold' : 'bg-surface-container-lowest text-on-surface-variant'}`;
  });
  document.querySelectorAll('.outline-btn').forEach((b) => {
    const active = b.dataset.outline === state.cfg.outline_mode;
    b.className = `outline-btn py-1 rounded text-[11px] ${active ? 'bg-primary text-on-primary font-semibold' : 'bg-surface-container-lowest text-on-surface-variant'}`;
  });
  document.querySelectorAll('.align-btn').forEach((b) => {
    const active = b.dataset.align === state.cfg.alignment;
    b.className = `align-btn py-1 rounded text-[11px] ${active ? 'bg-primary text-on-primary font-semibold' : 'bg-surface-container-lowest text-on-surface-variant'}`;
  });
  document.querySelectorAll('.ppu-btn').forEach((b) => {
    const active = Number(b.dataset.ppu) === state.cfg.pixels_per_unit;
    b.className = `ppu-btn py-0.5 rounded font-mono text-[11px] ${active ? 'bg-primary text-on-primary font-bold' : 'bg-surface-container-lowest text-on-surface-variant'}`;
  });
}

function applyModeUi(mode) {
  state.mode = mode;
  const isSheet = mode === 'sheet';
  const isBg = mode === 'background';
  const activeCls = 'px-2.5 py-1 rounded text-xs font-semibold bg-primary text-on-primary transition-colors';
  const idleCls = 'px-2.5 py-1 rounded text-xs font-semibold text-on-surface-variant hover:text-on-surface transition-colors';

  $('mode-single-btn').className = mode === 'single' ? activeCls : idleCls;
  $('mode-sheet-btn').className = isSheet ? activeCls : idleCls;
  $('mode-bg-btn').className = isBg ? activeCls : idleCls;

  $('btn-open-image').classList.toggle('hidden', isSheet);
  $('btn-open-strip').classList.toggle('hidden', !isSheet);
  $('btn-open-folder').classList.toggle('hidden', !isSheet);
  $('anim-bar').classList.toggle('hidden', !isSheet);

  $('sprite-size-presets').classList.toggle('hidden', isBg);
  $('bg-size-presets').classList.toggle('hidden', !isBg);
  $('sec-bg-removal').classList.toggle('hidden', isBg);
  $('sec-landscape').classList.toggle('hidden', !isBg);
  $('sec-outline-wrap').classList.toggle('hidden', isBg);
  $('sec-orphans-wrap').classList.toggle('hidden', isBg);
  $('sec-dither-wrap').classList.toggle('hidden', !isBg);
  $('sec-sprite-frame-wrap').classList.toggle('hidden', isBg);

  $('lbl-center-title').textContent = isBg
    ? 'Editor Paisaje / Fondo'
    : isSheet
      ? 'Editor Animado'
      : 'Editor Pixel Art';

  requestAnimationFrame(() => resizeCanvasToWell());
}

async function openProjectByPath(path) {
  if (isOpeningFile) return;
  isOpeningFile = true;
  showView('editor');
  $('lbl-rust-status').textContent = '● Cargando proyecto .pixelar...';

  try {
    const res = await invoke('load_project_file', { path });
    stopAnimation();
    applyModeUi(res.mode === 'sheet' ? 'sheet' : res.mode === 'background' ? 'background' : 'single');
    state.currentProjectPath = res.path;
    state.cfg = { ...state.cfg, ...res.config };
    state.unityFilename = res.unity_filename || 'spr_sprite_64x64.png';
    state.sourcePath = res.source_path || null;
    state.hasImage = !!res.source_preview_png_b64;
    state.undoStack = [];
    state.redoStack = [];
    state.selection = null;
    updateSelectionLabel();

    if (res.source_preview_png_b64) {
      $('img-original').src = `data:image/png;base64,${res.source_preview_png_b64}`;
      $('img-original').classList.remove('hidden');
      $('lbl-orig-empty').classList.add('hidden');
      $('lbl-orig-dims').textContent = `${res.source_width}×${res.source_height}`;
    } else {
      $('img-original').classList.add('hidden');
      $('lbl-orig-empty').classList.remove('hidden');
      $('lbl-orig-dims').textContent = '—';
    }

    if (state.mode === 'sheet' && res.frames && res.frames.length) {
      state.frames = res.frames.map((f) => ({ w: f.width, h: f.height, rgba: b64ToBytes(f.rgba_b64) }));
      $('sel-fps').value = String(res.fps || 8);
      loadAnimFrame(res.anim_idx || 0, true);
      $('lbl-canvas-meta').textContent = `${state.frames.length} frames • ${res.width}×${res.height} px • PPU ${state.cfg.pixels_per_unit}`;
    } else if (res.rgba_b64) {
      state.frames = [];
      state.imgW = res.width;
      state.imgH = res.height;
      state.rgba = b64ToBytes(res.rgba_b64);
      $('lbl-canvas-meta').textContent = `${res.width}×${res.height} px • ${res.color_count} colores • PPU ${state.cfg.pixels_per_unit}`;
    }

    state.spritePalette = res.palette || [];
    state.showGrid = !!res.show_grid;
    $('chk-grid').checked = state.showGrid;
    setPrimaryColor(res.primary_color || '#100e18');
    state.secondaryColor = (res.secondary_color || '#ffffff').toLowerCase();
    $('secondary-color-dot').style.background = state.secondaryColor;
    selectBrush(res.brush_size || 1);
    syncUiFromConfig();
    renderSwatches();

    $('canvas-empty-hint').classList.add('hidden');
    $('lbl-file-info').textContent = `${res.filename} (Proyecto)`;
    $('lbl-unity-name').textContent = `Unity: ${state.unityFilename}`;
    $('lbl-rust-status').textContent = `✓ Proyecto cargado: ${res.filename}`;
    setExportEnabled(true);
    recordRecentFile(res.path, res.filename, `PROYECTO • ${res.width}×${res.height} px`, `data:image/png;base64,${res.thumb_png_b64}`);
    fitToView();
  } catch (err) {
    $('lbl-rust-status').textContent = `⚠ ${err}`;
    if (String(err).includes('no existe')) {
      removeRecentFile(path);
    }
  } finally {
    isOpeningFile = false;
  }
}

async function saveProject(saveAs = false) {
  if (!state.rgba && !state.frames.length) return;
  let targetPath = !saveAs ? state.currentProjectPath : null;
  if (!targetPath) {
    const defaultName = state.unityFilename.replace(/\.png$/i, '') + '.pixelar';
    targetPath = await dialog().save({
      defaultPath: defaultName,
      filters: [{ name: 'Proyecto PIXELAR-R', extensions: ['pixelar'] }],
    });
    if (!targetPath) return;
  }

  try {
    syncActiveFrameFromCanvas();
    const req = {
      output_path: targetPath,
      mode: state.mode,
      unity_filename: state.unityFilename,
      config: state.cfg,
      source_path: state.sourcePath,
      width: state.imgW,
      height: state.imgH,
      rgba_b64: state.rgba ? bytesToB64(state.rgba) : null,
      frames: state.mode === 'sheet'
        ? state.frames.map((f) => ({ width: f.w, height: f.h, rgba_b64: bytesToB64(f.rgba) }))
        : [],
      fps: parseInt($('sel-fps').value, 10) || 8,
      anim_idx: state.animIdx || 0,
      primary_color: state.primaryColor,
      secondary_color: state.secondaryColor,
      brush_size: state.brushSize,
      show_grid: state.showGrid,
    };

    const saved = await invoke('save_project_file', { request: req });
    state.currentProjectPath = saved.path;
    $('lbl-file-info').textContent = `${saved.filename} (Proyecto)`;
    $('lbl-rust-status').textContent = `✓ Proyecto guardado: ${saved.filename}`;
    recordRecentFile(saved.path, saved.filename, `PROYECTO • ${saved.width}×${saved.height} px`, `data:image/png;base64,${saved.thumb_png_b64}`);
  } catch (err) {
    $('lbl-rust-status').textContent = `⚠ Error guardando proyecto: ${err}`;
  }
}

// Button & control listeners
async function openImageByPath(path) {
  if (String(path).toLowerCase().endsWith('.pixelar')) {
    return openProjectByPath(path);
  }
  if (isOpeningFile) return;
  isOpeningFile = true;
  if (state.mode === 'sheet') applyModeUi('single');
  state.currentProjectPath = null;
  showView('editor');
  $('lbl-rust-status').textContent = '● Cargando imagen...';

  try {
    const info = await invoke('open_image_file', { path });
    state.hasImage = true;
    state.sourcePath = info.path;
    $('lbl-file-info').textContent = `${info.filename} (${info.width}×${info.height} px)`;
    $('lbl-orig-dims').textContent = `${info.width}×${info.height}`;
    $('img-original').src = `data:image/png;base64,${info.preview_png_b64}`;
    $('img-original').classList.remove('hidden');
    $('lbl-orig-empty').classList.add('hidden');
    recordRecentFile(info.path, info.filename, `${info.width}×${info.height} px`, `data:image/png;base64,${info.preview_png_b64}`);
    scheduleProcess(5);
  } catch (err) {
    $('lbl-rust-status').textContent = `⚠ ${err}`;
    // Si el archivo reciente ya no existe, limpiarlo de localStorage
    if (String(err).includes('no existe')) {
      removeRecentFile(path);
    }
  } finally {
    isOpeningFile = false;
  }
}

async function promptOpenImage() {
  const path = await dialog().open({
    multiple: false,
    filters: [
      { name: 'Imágenes y Proyectos PIXELAR-R', extensions: ['png', 'jpg', 'jpeg', 'webp', 'bmp', 'pixelar'] },
      { name: 'Proyectos PIXELAR-R', extensions: ['pixelar'] },
      { name: 'Imágenes', extensions: ['png', 'jpg', 'jpeg', 'webp', 'bmp'] },
    ],
  });
  if (!path) return;
  await openImageByPath(path);
}

function createBlankCanvas(w = state.cfg.target_width, h = state.cfg.target_height) {
  applyModeUi('single');
  state.hasImage = false;
  state.sourcePath = null;
  state.currentProjectPath = null;
  state.imgW = w;
  state.imgH = h;
  state.rgba = new Uint8ClampedArray(w * h * 4);
  state.undoStack = [];
  state.redoStack = [];
  state.unityFilename = `spr_nuevo_${w}x${h}.png`;
  $('canvas-empty-hint').classList.add('hidden');
  $('lbl-file-info').textContent = `Lienzo vacío (${w}×${h} px)`;
  $('lbl-canvas-meta').textContent = `${w}×${h} px • 0 colores • PPU ${state.cfg.pixels_per_unit}`;
  $('lbl-unity-name').textContent = `Unity: ${state.unityFilename}`;
  $('lbl-rust-status').textContent = '● Lienzo nuevo listo para dibujar';
  setExportEnabled(true);
  showView('editor');
  selectTool('pencil');
  fitToView();
}

function showView(viewName) {
  state.view = viewName;
  if (viewName === 'home') {
    stopAnimation();
    stopParallaxPreview();
    $('view-home').classList.remove('hidden');
    $('view-editor').classList.add('hidden');
    refreshHomeInfo();
  } else {
    $('view-home').classList.add('hidden');
    $('view-editor').classList.remove('hidden');
    requestAnimationFrame(() => {
      resizeCanvasToWell();
      if (state.rgba) fitToView();
    });
  }
}

function recordRecentFile(path, filename, dims, thumbUrl) {
  let recents = [];
  try { recents = JSON.parse(localStorage.getItem('pixelar_recents') || '[]'); } catch (_) {}
  const key = normalizePathKey(path);
  recents = recents.filter((r) => normalizePathKey(r.path) !== key);
  recents.unshift({ path, filename, dims, thumbUrl });
  try {
    localStorage.setItem('pixelar_recents', JSON.stringify(recents.slice(0, 6)));
  } catch (_) {}
}

function removeRecentFile(path) {
  let recents = [];
  try { recents = JSON.parse(localStorage.getItem('pixelar_recents') || '[]'); } catch (_) {}
  const key = normalizePathKey(path);
  recents = recents.filter((r) => normalizePathKey(r.path) !== key);
  try {
    localStorage.setItem('pixelar_recents', JSON.stringify(recents));
  } catch (_) {}
}

async function refreshHomeInfo() {
  if (state.unityExportDir) {
    $('home-unity-path').textContent = state.unityExportDir;
  }
  let serverRecents = [];
  try {
    const ws = await invoke('get_workspace_info');
    $('home-output-path').textContent = ws.output_dir;
    serverRecents = ws.recent_outputs.map((r) => ({
      path: r.path,
      filename: r.filename,
      dims: `${r.width}×${r.height} px`,
      thumbUrl: `data:image/png;base64,${r.thumb_png_b64}`,
    }));
  } catch (_) {}

  let localRecents = [];
  try { localRecents = JSON.parse(localStorage.getItem('pixelar_recents') || '[]'); } catch (_) {}

  // Combinar recientes locales + exportados en output/ sin duplicar (rutas normalizadas)
  const seen = new Set();
  const merged = [];
  for (const item of [...localRecents, ...serverRecents]) {
    const key = normalizePathKey(item?.path);
    if (!key || seen.has(key)) continue;
    seen.add(key);
    merged.push(item);
  }

  $('home-recent-count').textContent = `${merged.length} archivos`;
  const listEl = $('home-recent-list');
  if (!merged.length) {
    listEl.innerHTML = '<div class="px-4 py-6 text-center text-xs text-outline">Aún no hay archivos recientes. Abre una imagen o exporta tu primer sprite.</div>';
    return;
  }

  listEl.innerHTML = '';
  merged.slice(0, 6).forEach((item) => {
    const row = document.createElement('button');
    row.type = 'button';
    row.className = 'w-full px-3.5 py-2.5 flex items-center justify-between gap-3 hover:bg-surface-container-high transition-colors text-left';
    row.innerHTML = `
      <div class="flex items-center gap-3 min-w-0">
        <img src="${item.thumbUrl}" class="w-9 h-9 rounded-sm border border-outline-variant object-contain bg-surface-container-lowest pixelated shrink-0" alt="">
        <div class="flex flex-col min-w-0">
          <span class="font-mono text-xs text-on-surface truncate">${item.filename}</span>
          <span class="font-mono text-[10px] text-outline truncate">${item.path}</span>
        </div>
      </div>
      <span class="font-mono text-[11px] text-primary shrink-0">${item.dims}</span>
    `;
    row.onclick = () => openImageByPath(item.path);
    listEl.appendChild(row);
  });
}

$('btn-go-home').onclick = () => showView('home');
$('home-btn-go-editor').onclick = () => showView('editor');
$('home-open-image').onclick = promptOpenImage;
$('home-browse-btn').onclick = promptOpenImage;
$('home-new-canvas').onclick = () => createBlankCanvas(state.cfg.target_width, state.cfg.target_height);
$('home-batch').onclick = () => $('btn-batch').click();
$('home-import-sheet').onclick = async () => {
  showView('editor');
  $('mode-sheet-btn').click();
  $('btn-open-strip').click();
};
$('home-config-ai').onclick = () => {
  showView('editor');
  $('tab-chat-ia').click();
};
$('home-pick-unity').onclick = async () => {
  const dir = await dialog().open({ directory: true, title: 'Elegir carpeta Assets/Sprites/PixelArt/ de tu proyecto Unity 6' });
  if (!dir) return;
  state.unityExportDir = dir;
  localStorage.setItem('pixelar_unity_dir', dir);
  $('home-unity-path').textContent = dir;
};

document.querySelectorAll('.home-preset-card').forEach((card) => {
  card.onclick = async () => {
    const presetName = card.dataset.homePreset;
    const sz = Number(card.dataset.homeSize) || 64;
    try {
      state.cfg = await invoke('load_preset_file', { name: presetName });
    } catch (_) {
      state.cfg.target_width = sz;
      state.cfg.target_height = sz;
    }
    syncUiFromConfig();
    if ($('sel-preset')) $('sel-preset').value = presetName;
    await promptOpenImage();
  };
});

$('btn-open-image').onclick = promptOpenImage;

$('btn-open-strip').onclick = async () => {
  const path = await dialog().open({ multiple: false, filters: [{ name: 'Imágenes', extensions: ['png', 'jpg', 'jpeg', 'webp', 'bmp'] }] });
  if (!path) return;
  state.sheetSourceKind = 'strip';
  state.sheetSourcePath = path;
  $('lbl-file-info').textContent = `Tira: ${path.split(/[\\/]/).pop()}`;
  scheduleProcess(5);
};

$('btn-open-folder').onclick = async () => {
  const folder = await dialog().open({ directory: true });
  if (!folder) return;
  state.sheetSourceKind = 'folder';
  state.sheetSourcePath = folder;
  $('lbl-file-info').textContent = `Carpeta: ${folder.split(/[\\/]/).pop()}`;
  scheduleProcess(5);
};

$('mode-single-btn').onclick = () => {
  if (state.mode === 'sheet') syncActiveFrameFromCanvas();
  stopAnimation();
  stopParallaxPreview();
  const wasBg = state.mode === 'background';
  applyModeUi('single');
  state.cfg.is_background_mode = false;
  if (wasBg) {
    state.cfg.target_width = 64;
    state.cfg.target_height = 64;
    state.cfg.dither_mode = 'none';
    state.cfg.max_colors = 24;
  }
  syncUiFromConfig();
  if (wasBg && state.hasImage) scheduleProcess(5);
  else redraw();
};

$('mode-sheet-btn').onclick = () => {
  stopParallaxPreview();
  const wasSingle = state.mode === 'single';
  applyModeUi('sheet');
  state.cfg.is_background_mode = false;
  syncUiFromConfig();
  // Puente bidireccional: si vienes de Sprite Individual con un sprite en el lienzo, conviértelo en Frame 1
  if (wasSingle && state.rgba && state.imgW > 0 && state.imgH > 0) {
    if (!state.frames.length) {
      state.frames = [{ w: state.imgW, h: state.imgH, rgba: new Uint8ClampedArray(state.rgba) }];
      state.animIdx = 0;
      updateSheetMetadata();
      loadAnimFrame(0, false);
      $('lbl-rust-status').textContent = '● Sprite actual cargado como Frame 1 / 1 (usa + Antes / + Después / Duplicar)';
    } else if (state.frames[state.animIdx] && state.frames[state.animIdx].w === state.imgW && state.frames[state.animIdx].h === state.imgH) {
      state.frames[state.animIdx].rgba = new Uint8ClampedArray(state.rgba);
      updateSheetMetadata();
      loadAnimFrame(state.animIdx, false);
    }
  }
};

$('mode-bg-btn').onclick = () => {
  stopAnimation();
  const wasNotBg = state.mode !== 'background';
  applyModeUi('background');
  state.cfg.is_background_mode = true;
  if (wasNotBg && state.cfg.target_width <= 128 && state.cfg.target_height <= 128) {
    state.cfg.target_width = 320;
    state.cfg.target_height = 180;
    state.cfg.dither_mode = 'bayer4x4';
    state.cfg.dither_strength = 35;
    state.cfg.max_colors = 32;
  }
  syncUiFromConfig();
  if (state.hasImage) scheduleProcess(5);
  else redraw();
};

document.querySelectorAll('.bg-size-btn').forEach((b) => {
  b.onclick = () => {
    if (b.dataset.bgW !== 'custom') {
      state.cfg.target_width = Number(b.dataset.bgW);
      state.cfg.target_height = Number(b.dataset.bgH);
      syncUiFromConfig();
      scheduleProcess();
    } else {
      $('inp-width').focus();
    }
  };
});

document.querySelectorAll('.bg-fit-btn').forEach((b) => {
  b.onclick = () => {
    state.cfg.bg_fit_mode = b.dataset.bgFit;
    syncUiFromConfig();
    scheduleProcess();
  };
});

document.querySelectorAll('.dither-btn').forEach((b) => {
  b.onclick = () => {
    state.cfg.dither_mode = b.dataset.dither;
    syncUiFromConfig();
    scheduleProcess();
  };
});

$('rng-dither-strength').oninput = () => {
  state.cfg.dither_strength = Number($('rng-dither-strength').value);
  $('val-dither-strength').textContent = `${state.cfg.dither_strength}%`;
  scheduleProcess();
};

function stopParallaxPreview() {
  state.parallax.playing = false;
  if (state.parallax.rafId) cancelAnimationFrame(state.parallax.rafId);
  state.parallax.rafId = null;
  state.parallax.cameraX = 0;
  if ($('btn-parallax-play')) $('btn-parallax-play').textContent = '▶ Simular scroll';
}

function startParallaxPreview() {
  if (!state.parallax.layers.length) return;
  state.parallax.playing = true;
  state.parallax.lastTs = performance.now();
  $('btn-parallax-play').textContent = '⏸ Pausar scroll';
  const tick = (now) => {
    if (!state.parallax.playing) return;
    const dt = Math.min(0.1, (now - state.parallax.lastTs) / 1000);
    state.parallax.lastTs = now;
    state.parallax.cameraX += state.parallax.speed * dt;
    redraw();
    state.parallax.rafId = requestAnimationFrame(tick);
  };
  state.parallax.rafId = requestAnimationFrame(tick);
}

let parallaxTimer = null;
function scheduleParallaxRefresh(delay = 40) {
  if (!state.parallax.enabled || state.mode !== 'background' || !state.rgba) return;
  clearTimeout(parallaxTimer);
  parallaxTimer = setTimeout(refreshParallaxLayers, delay);
}

async function refreshParallaxLayers() {
  if (!state.rgba || state.imgW === 0 || state.imgH === 0) return;
  try {
    const splitRatios = state.parallax.cuts.map((c) => c / 100);
    const res = await invoke('split_parallax_preview', {
      width: state.imgW,
      height: state.imgH,
      rgbaB64: bytesToB64(state.rgba),
      splitRatios,
      waveAmplitude: state.parallax.wave,
    });
    state.parallax.layers = res.layers.map((l) => {
      const rgba = b64ToBytes(l.rgba_b64);
      const c = document.createElement('canvas');
      c.width = l.width;
      c.height = l.height;
      c.getContext('2d').putImageData(new ImageData(rgba, l.width, l.height), 0, 0);
      return {
        label: l.label,
        speed: l.speed,
        w: l.width,
        h: l.height,
        rgba_b64: l.rgba_b64,
        canvas: c,
      };
    });
    $('lbl-rust-status').textContent = `● Parallax: ${state.parallax.layers.length} capas listas (${res.elapsed_ms.toFixed(1)} ms)`;
    redraw();
  } catch (err) {
    $('lbl-rust-status').textContent = `⚠ Parallax: ${err}`;
  }
}

function syncParallaxUi() {
  const n = state.parallax.count;
  $('chk-parallax').checked = state.parallax.enabled;
  $('parallax-controls').classList.toggle('hidden', !state.parallax.enabled);
  document.querySelectorAll('.parallax-count-btn').forEach((b) => {
    const active = Number(b.dataset.pcount) === n;
    b.className = `parallax-count-btn py-0.5 rounded font-mono text-[11px] ${active ? 'bg-primary text-on-primary font-bold' : 'bg-surface-container-lowest text-on-surface-variant'}`;
  });
  $('p-cut-wrap-0').classList.toggle('hidden', n < 2);
  $('p-cut-wrap-1').classList.toggle('hidden', n < 3);
  $('p-cut-wrap-2').classList.toggle('hidden', n < 4);
  state.parallax.cuts.forEach((v, i) => {
    const rng = $(`rng-pcut-${i}`);
    const lbl = $(`val-pcut-${i}`);
    if (rng) rng.value = v;
    if (lbl) lbl.textContent = `${v}%`;
  });
  $('rng-pwave').value = state.parallax.wave;
  $('val-pwave').textContent = `${state.parallax.wave} px`;
}

$('chk-parallax').onchange = () => {
  state.parallax.enabled = $('chk-parallax').checked;
  if (!state.parallax.enabled) {
    stopParallaxPreview();
    state.parallax.layers = [];
  }
  syncParallaxUi();
  if (state.parallax.enabled) scheduleParallaxRefresh(5);
  else redraw();
};

document.querySelectorAll('.parallax-count-btn').forEach((b) => {
  b.onclick = () => {
    const n = Number(b.dataset.pcount);
    state.parallax.count = n;
    if (n === 2) state.parallax.cuts = [55];
    else if (n === 3) state.parallax.cuts = [38, 72];
    else state.parallax.cuts = [28, 56, 80];
    syncParallaxUi();
    scheduleParallaxRefresh(10);
  };
});

[0, 1, 2].forEach((i) => {
  $(`rng-pcut-${i}`).oninput = () => {
    if (i < state.parallax.cuts.length) {
      state.parallax.cuts[i] = Number($(`rng-pcut-${i}`).value);
      $(`val-pcut-${i}`).textContent = `${state.parallax.cuts[i]}%`;
      scheduleParallaxRefresh(35);
    }
  };
});

$('rng-pwave').oninput = () => {
  state.parallax.wave = Number($('rng-pwave').value);
  $('val-pwave').textContent = `${state.parallax.wave} px`;
  scheduleParallaxRefresh(35);
};

$('btn-parallax-play').onclick = () => {
  if (state.parallax.playing) {
    stopParallaxPreview();
    redraw();
  } else {
    startParallaxPreview();
  }
};

$('rng-parallax-speed').oninput = () => {
  state.parallax.speed = Number($('rng-parallax-speed').value);
};

$('btn-export-parallax').onclick = async () => {
  if (!state.parallax.layers.length) await refreshParallaxLayers();
  if (!state.parallax.layers.length) return;
  let dir = state.unityExportDir;
  if (!dir) {
    dir = await dialog().open({ directory: true, title: 'Carpeta destino para las capas Parallax (ej. Assets/Sprites/PixelArt/)' });
    if (!dir) return;
  }
  try {
    const saved = await invoke('export_parallax_layers', {
      outputDir: dir,
      baseFilename: state.unityFilename,
      tileableX: !!state.cfg.tileable_x,
      width: state.imgW,
      height: state.imgH,
      layersRgbaB64: state.parallax.layers.map((l) => l.rgba_b64),
    });
    $('lbl-rust-status').textContent = `✓ ${saved.length} capas Parallax exportadas en ${dir}`;
  } catch (err) {
    $('lbl-rust-status').textContent = `⚠ Error exportando Parallax: ${err}`;
  }
};

$('chk-tile-x').onchange = () => {
  state.cfg.tileable_x = $('chk-tile-x').checked;
  if (state.mode === 'background') {
    if (state.cfg.tileable_x && !state.unityFilename.endsWith('_tile.png')) {
      state.unityFilename = state.unityFilename.replace(/\.png$/i, '_tile.png');
    } else if (!state.cfg.tileable_x && state.unityFilename.endsWith('_tile.png')) {
      state.unityFilename = state.unityFilename.replace(/_tile\.png$/i, '.png');
    }
    $('lbl-unity-name').textContent = `Unity: ${state.unityFilename}`;
  }
  redraw();
};

$('btn-save-project').onclick = () => saveProject(false);
$('btn-export-output').onclick = async () => {
  const payload = buildExportRgbaPayload();
  const saved = await invoke('export_to_default_output', { ...payload, filename: state.unityFilename });
  $('lbl-rust-status').textContent = `✓ Exportado: ${saved}`;
};

$('btn-export-unity').onclick = async () => {
  let dir = state.unityExportDir;
  if (!dir) {
    dir = await dialog().open({ directory: true, title: 'Carpeta Assets/Sprites/PixelArt/ de Unity 6' });
    if (!dir) return;
    state.unityExportDir = dir;
    localStorage.setItem('pixelar_unity_dir', dir);
  }
  const payload = buildExportRgbaPayload();
  const saved = await invoke('export_rgba_png', { ...payload, outputPath: `${dir}/${state.unityFilename}` });
  $('lbl-rust-status').textContent = `✓ Exportado a Unity: ${saved}`;
};

$('btn-save-as').onclick = async () => {
  const out = await dialog().save({ defaultPath: state.unityFilename, filters: [{ name: 'PNG', extensions: ['png'] }] });
  if (!out) return;
  const payload = buildExportRgbaPayload();
  const saved = await invoke('export_rgba_png', { ...payload, outputPath: out });
  $('lbl-rust-status').textContent = `✓ Guardado: ${saved}`;
};

$('btn-batch').onclick = async () => {
  const inDir = await dialog().open({ directory: true, title: '1/2 — Carpeta de entrada (Batch)' });
  if (!inDir) return;
  const outDir = await dialog().open({ directory: true, title: '2/2 — Carpeta de salida (Batch)' });
  if (!outDir) return;
  $('lbl-rust-status').textContent = '● Procesando lote en paralelo (rayon)...';
  const rep = await invoke('run_batch_job', { inputDir: inDir, outputDir: outDir, cfg: state.cfg });
  $('lbl-rust-status').textContent = `✓ Lote: ${rep.succeeded}/${rep.total} en ${rep.elapsed_ms.toFixed(0)} ms`;
  alert(`Lote completado en ${rep.elapsed_ms.toFixed(0)} ms\nExportados: ${rep.succeeded}/${rep.total}\n\n${rep.lines.join('\n')}`);
};

// Inspector controls
document.querySelectorAll('.size-btn').forEach((b) => {
  b.onclick = () => {
    const v = Number(b.dataset.size);
    if (!Number.isNaN(v)) {
      state.cfg.target_width = v;
      state.cfg.target_height = v;
      syncUiFromConfig();
      scheduleProcess();
    }
  };
});
$('inp-width').onchange = () => { state.cfg.target_width = Math.max(4, Math.min(1280, Number($('inp-width').value) || 64)); syncUiFromConfig(); scheduleProcess(); };
$('inp-height').onchange = () => { state.cfg.target_height = Math.max(4, Math.min(1280, Number($('inp-height').value) || 64)); syncUiFromConfig(); scheduleProcess(); };
$('chk-remove-bg').onchange = () => { state.cfg.remove_background = $('chk-remove-bg').checked; scheduleProcess(); };
$('rng-tolerance').oninput = () => { state.cfg.bg_tolerance = Number($('rng-tolerance').value); $('val-tolerance').textContent = state.cfg.bg_tolerance; scheduleProcess(); };
$('chk-despill').onchange = () => { state.cfg.despill = $('chk-despill').checked; scheduleProcess(); };
$('chk-holes').onchange = () => { state.cfg.remove_interior_holes = $('chk-holes').checked; scheduleProcess(); };
document.querySelectorAll('.erode-btn').forEach((b) => { b.onclick = () => { state.cfg.erode_edges = Number(b.dataset.erode); syncUiFromConfig(); scheduleProcess(); }; });
$('sel-sampling').onchange = () => { state.cfg.sampling_mode = $('sel-sampling').value; scheduleProcess(); };
$('rng-alpha').oninput = () => { state.cfg.alpha_threshold = Number($('rng-alpha').value); $('val-alpha').textContent = state.cfg.alpha_threshold; scheduleProcess(); };
$('sel-palette').onchange = () => { state.cfg.palette_path = $('sel-palette').value || null; scheduleProcess(); };
$('sel-max-colors').onchange = () => { state.cfg.max_colors = $('sel-max-colors').value ? Number($('sel-max-colors').value) : null; scheduleProcess(); };
document.querySelectorAll('.outline-btn').forEach((b) => { b.onclick = () => { state.cfg.outline_mode = b.dataset.outline; syncUiFromConfig(); scheduleProcess(); }; });
$('chk-cleanup-orphans').onchange = () => { state.cfg.cleanup_orphans = $('chk-cleanup-orphans').checked; scheduleProcess(); };
$('chk-adjust-colors').onchange = () => {
  state.cfg.adjust_colors = $('chk-adjust-colors').checked;
  $('color-adjust-controls').classList.toggle('hidden', !state.cfg.adjust_colors);
  scheduleProcess();
};
$('rng-contrast').oninput = () => {
  state.cfg.contrast = Number($('rng-contrast').value);
  $('val-contrast').textContent = (state.cfg.contrast > 0 ? '+' : '') + state.cfg.contrast;
  scheduleProcess();
};
$('rng-saturation').oninput = () => {
  state.cfg.saturation = Number($('rng-saturation').value);
  $('val-saturation').textContent = (state.cfg.saturation > 0 ? '+' : '') + state.cfg.saturation;
  scheduleProcess();
};
document.querySelectorAll('.align-btn').forEach((b) => { b.onclick = () => { state.cfg.alignment = b.dataset.align; syncUiFromConfig(); scheduleProcess(); }; });
$('rng-padding').oninput = () => { state.cfg.padding = Number($('rng-padding').value); $('val-padding').textContent = `${state.cfg.padding} px`; scheduleProcess(); };
document.querySelectorAll('.ppu-btn').forEach((b) => { b.onclick = () => { state.cfg.pixels_per_unit = Number(b.dataset.ppu); syncUiFromConfig(); }; });

// Tools & Palette & Tabs
document.querySelectorAll('.tool-btn').forEach((b) => { b.onclick = () => selectTool(b.dataset.tool); });
document.querySelectorAll('.brush-btn').forEach((b) => { b.onclick = () => selectBrush(Number(b.dataset.brush)); });
$('btn-undo').onclick = undo;
$('btn-redo').onclick = redo;
$('btn-zoom-in').onclick = () => stepZoom(1, $('canvas-well').clientWidth / 2, $('canvas-well').clientHeight / 2);
$('btn-zoom-out').onclick = () => stepZoom(-1, $('canvas-well').clientWidth / 2, $('canvas-well').clientHeight / 2);
$('btn-zoom-fit').onclick = fitToView;
$('chk-grid').onchange = () => { state.showGrid = $('chk-grid').checked; redraw(); };
$('btn-primary-swatch').onclick = () => $('input-color-picker').click();
$('input-color-picker').oninput = (e) => setPrimaryColor(e.target.value);
$('btn-replace-color-picker').onclick = () => {
  if (!state.rgba) return;
  $('input-replace-color').value = state.primaryColor;
  $('input-replace-color').click();
};
$('input-replace-color').onchange = (e) => {
  const newHex = e.target.value.toLowerCase();
  const oldHex = state.primaryColor;
  const changed = replaceColorInCanvas(oldHex, newHex);
  if (changed > 0) setPrimaryColor(newHex);
};
$('btn-swap-colors').onclick = () => {
  const prev = state.primaryColor;
  setPrimaryColor(state.secondaryColor);
  state.secondaryColor = prev;
  $('secondary-color-dot').style.background = state.secondaryColor;
};
$('pal-tab-sprite').onclick = () => {
  state.paletteTab = 'sprite';
  $('pal-tab-sprite').className = 'py-1 rounded text-[11px] font-semibold bg-primary text-on-primary';
  $('pal-tab-basic').className = 'py-1 rounded text-[11px] font-semibold text-on-surface-variant hover:text-on-surface';
  renderSwatches();
};
$('pal-tab-basic').onclick = () => {
  state.paletteTab = 'basic';
  $('pal-tab-basic').className = 'py-1 rounded text-[11px] font-semibold bg-primary text-on-primary';
  $('pal-tab-sprite').className = 'py-1 rounded text-[11px] font-semibold text-on-surface-variant hover:text-on-surface';
  renderSwatches();
};
$('btn-toggle-ref').onclick = () => {
  const hidden = $('orig-preview-box').classList.toggle('hidden');
  $('btn-toggle-ref').textContent = hidden ? '▼' : '▲';
};
$('tab-inspector').onclick = () => {
  $('panel-inspector').classList.remove('hidden');
  $('panel-chat-ia').classList.add('hidden');
  $('tab-inspector').className = 'inline-flex items-center justify-center gap-1.5 py-1.5 rounded bg-primary text-on-primary text-xs font-semibold';
  $('tab-chat-ia').className = 'inline-flex items-center justify-center gap-1.5 py-1.5 rounded text-on-surface-variant hover:text-on-surface text-xs font-semibold';
};
$('tab-chat-ia').onclick = () => {
  $('panel-chat-ia').classList.remove('hidden');
  $('panel-inspector').classList.add('hidden');
  $('tab-chat-ia').className = 'inline-flex items-center justify-center gap-1.5 py-1.5 rounded bg-primary text-on-primary text-xs font-semibold';
  $('tab-inspector').className = 'inline-flex items-center justify-center gap-1.5 py-1.5 rounded text-on-surface-variant hover:text-on-surface text-xs font-semibold';
};
function updateSheetMetadata() {
  const n = state.frames.length;
  if (n === 0) {
    $('lbl-frame-counter').textContent = 'Frame 0 / 0';
    return;
  }
  const fw = state.frames[0].w;
  const fh = state.frames[0].h;
  const baseName = state.unityFilename
    .replace(/_sheet_\d+x\d+\.png$/i, '')
    .replace(/_\d+x\d+\.png$/i, '')
    .replace(/\.png$/i, '') || 'spr_anim';
  state.unityFilename = `${baseName}_sheet_${n}x1.png`;
  $('canvas-empty-hint').classList.add('hidden');
  $('lbl-canvas-meta').textContent = `${n} frames • ${fw * n}×${fh} px • PPU ${state.cfg.pixels_per_unit}`;
  $('lbl-unity-name').textContent = `Unity: ${state.unityFilename}`;
  $('lbl-frame-counter').textContent = `Frame ${state.animIdx + 1} / ${n}`;
  setExportEnabled(true);
}

function insertBlankFrame(offsetAfter) {
  stopAnimation();
  syncActiveFrameFromCanvas();
  const w = state.frames[0]?.w || state.imgW || state.cfg.target_width || 64;
  const h = state.frames[0]?.h || state.imgH || state.cfg.target_height || 64;
  const newFrame = { w, h, rgba: new Uint8ClampedArray(w * h * 4) };
  const insertAt = state.frames.length === 0
    ? 0
    : Math.max(0, Math.min(state.frames.length, state.animIdx + (offsetAfter ? 1 : 0)));
  state.frames.splice(insertAt, 0, newFrame);
  state.animIdx = insertAt;
  updateSheetMetadata();
  loadAnimFrame(insertAt, state.frames.length === 1);
  $('lbl-rust-status').textContent = `● Frame vacío insertado en posición ${insertAt + 1} / ${state.frames.length}`;
}

function duplicateCurrentFrame() {
  stopAnimation();
  syncActiveFrameFromCanvas();
  if (!state.frames.length) {
    insertBlankFrame(true);
    return;
  }
  const cur = state.frames[state.animIdx];
  const copy = { w: cur.w, h: cur.h, rgba: new Uint8ClampedArray(cur.rgba) };
  const insertAt = state.animIdx + 1;
  state.frames.splice(insertAt, 0, copy);
  state.animIdx = insertAt;
  updateSheetMetadata();
  loadAnimFrame(insertAt, false);
  $('lbl-rust-status').textContent = `● Frame duplicado en posición ${insertAt + 1} / ${state.frames.length}`;
}

async function importImageAsFrame() {
  stopAnimation();
  syncActiveFrameFromCanvas();
  const path = await dialog().open({
    multiple: false,
    filters: [{ name: 'Imágenes', extensions: ['png', 'jpg', 'jpeg', 'webp', 'bmp'] }],
  });
  if (!path) return;
  try {
    const fw = state.frames[0]?.w || state.cfg.target_width || 64;
    const fh = state.frames[0]?.h || state.cfg.target_height || 64;
    $('lbl-rust-status').textContent = '● Importando imagen como frame...';
    await invoke('open_image_file', { path });
    const frameCfg = { ...state.cfg, target_width: fw, target_height: fh, is_background_mode: false };
    const res = await invoke('process_current_image', { cfg: frameCfg });
    const newFrame = { w: res.width, h: res.height, rgba: b64ToBytes(res.rgba_b64) };
    const insertAt = state.frames.length === 0 ? 0 : state.animIdx + 1;
    state.frames.splice(insertAt, 0, newFrame);
    state.animIdx = insertAt;
    updateSheetMetadata();
    loadAnimFrame(insertAt, state.frames.length === 1);
    refreshSpritePaletteFromCanvas();
    $('lbl-rust-status').textContent = `✓ Imagen agregada como Frame ${insertAt + 1} / ${state.frames.length}`;
  } catch (err) {
    $('lbl-rust-status').textContent = `⚠ Error importando frame: ${err}`;
  }
}

function moveCurrentFrame(delta) {
  stopAnimation();
  syncActiveFrameFromCanvas();
  const n = state.frames.length;
  const target = state.animIdx + delta;
  if (n < 2 || target < 0 || target >= n) return;
  const tmp = state.frames[state.animIdx];
  state.frames[state.animIdx] = state.frames[target];
  state.frames[target] = tmp;
  state.animIdx = target;
  updateSheetMetadata();
  loadAnimFrame(target, false);
  $('lbl-rust-status').textContent = `● Frame movido a posición ${target + 1} / ${n}`;
}

function deleteCurrentFrame() {
  stopAnimation();
  if (state.frames.length <= 1) {
    $('lbl-rust-status').textContent = '○ Debe quedar al menos 1 frame en el Sprite Sheet';
    return;
  }
  state.frames.splice(state.animIdx, 1);
  if (state.animIdx >= state.frames.length) state.animIdx = state.frames.length - 1;
  updateSheetMetadata();
  loadAnimFrame(state.animIdx, false);
  $('lbl-rust-status').textContent = `● Frame eliminado (${state.frames.length} restantes)`;
}

$('btn-prev-frame').onclick = () => { stopAnimation(); syncActiveFrameFromCanvas(); loadAnimFrame(state.animIdx - 1); };
$('btn-next-frame').onclick = () => { stopAnimation(); syncActiveFrameFromCanvas(); loadAnimFrame(state.animIdx + 1); };
$('btn-play-pause').onclick = () => { syncActiveFrameFromCanvas(); state.animTimer ? stopAnimation() : startAnimation(); };
$('sel-fps').onchange = () => { if (state.animTimer) startAnimation(); };
$('btn-add-frame-before').onclick = () => insertBlankFrame(false);
$('btn-add-frame-after').onclick = () => insertBlankFrame(true);
$('btn-dup-frame').onclick = duplicateCurrentFrame;
$('btn-import-frame').onclick = importImageAsFrame;
$('btn-move-frame-left').onclick = () => moveCurrentFrame(-1);
$('btn-move-frame-right').onclick = () => moveCurrentFrame(1);
$('btn-del-frame').onclick = deleteCurrentFrame;

// Presets
$('sel-preset').onchange = async () => {
  const name = $('sel-preset').value;
  if (!name) return;
  state.cfg = await invoke('load_preset_file', { name });
  if (state.cfg.is_background_mode) {
    applyModeUi('background');
  } else if (state.mode === 'background') {
    applyModeUi('single');
  }
  syncUiFromConfig();
  scheduleProcess(5);
};
$('btn-save-preset').onclick = async () => {
  const name = prompt('Nombre del preset (sin .json):', `preset_${state.cfg.target_width}px`);
  if (!name) return;
  await invoke('save_preset_file', { name, cfg: state.cfg });
  await loadPresetsAndPalettes();
  $('sel-preset').value = name;
};
$('btn-reset-cfg').onclick = () => {
  const isBg = state.mode === 'background';
  state.cfg = {
    target_width: isBg ? 320 : 64,
    target_height: isBg ? 180 : 64,
    pixels_per_unit: 64,
    alignment: isBg ? 'center' : 'bottom_center',
    padding: 0,
    remove_background: !isBg,
    bg_mode: 'flood_fill',
    bg_tolerance: 30,
    despill: !isBg,
    erode_edges: 0,
    remove_interior_holes: false,
    sampling_mode: isBg ? 'dominant' : 'auto_grid',
    alpha_threshold: 110,
    max_colors: isBg ? 32 : 24,
    palette_path: null,
    outline_mode: 'none',
    cleanup_orphans: false,
    adjust_colors: false,
    contrast: 0,
    saturation: 0,
    is_background_mode: isBg,
    bg_fit_mode: 'cover',
    dither_mode: isBg ? 'bayer4x4' : 'none',
    dither_strength: 35,
    tileable_x: false,
  };
  syncUiFromConfig();
  scheduleProcess(5);
};

// Keyboard shortcuts
window.addEventListener('keydown', (e) => {
  if (['INPUT', 'TEXTAREA', 'SELECT'].includes(document.activeElement?.tagName)) return;
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') { e.preventDefault(); saveProject(e.shiftKey); return; }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'o') { e.preventDefault(); promptOpenImage(); return; }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'n') { e.preventDefault(); createBlankCanvas(); return; }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'b') { e.preventDefault(); $('btn-batch').click(); return; }
  if (state.view !== 'editor') return;
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') { e.preventDefault(); undo(); return; }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'y') { e.preventDefault(); redo(); return; }
  const k = e.key.toLowerCase();
  if (k === 'h') selectTool('pan');
  else if (k === 'm') selectTool('select');
  else if (k === 'b') selectTool('pencil');
  else if (k === 'e') selectTool('eraser');
  else if (k === 'i') selectTool('eyedropper');
  else if (k === 'g') selectTool('fill');
  else if (k === 'r') selectTool('replace');
  else if (k === 'x') $('btn-swap-colors').click();
  else if (k === 'escape') { state.selection = null; updateSelectionLabel(); redraw(); }
  else if (['1', '2', '3'].includes(k)) selectBrush(Number(k));
});

async function loadPresetsAndPalettes() {
  try {
    const presets = await invoke('list_presets');
    $('sel-preset').innerHTML = '<option value="">Seleccionar preset...</option>' +
      presets.map((p) => `<option value="${p}">${p}</option>`).join('');
    const palettes = await invoke('list_palettes');
    $('sel-palette').innerHTML = '<option value="">Automática (N colores)</option>' +
      palettes.map((p) => `<option value="${p}">${p}</option>`).join('');
  } catch (_) {}
}

// ---------------------------------------------------------------------------
// BYOK AI Copilot (per-user local config & deterministic pixel actions)
// ---------------------------------------------------------------------------
const AI_PROVIDER_DEFAULTS = {
  gemini: { model: 'gemini-2.5-flash', showUrl: false, keyPlaceholder: 'Tu API Key de Google Gemini...' },
  opencode: { model: 'glm-5', showUrl: false, keyPlaceholder: 'Tu API Key de OpenCode Go...' },
  opencode_free: { model: 'big-pickle', showUrl: false, keyPlaceholder: 'API Key opcional...' },
  custom: { model: 'llama3.2', showUrl: true, keyPlaceholder: 'API Key (opcional para Ollama local)...' },
};

function updateAiProviderUi(overrideModel = false) {
  const prov = $('sel-ai-provider').value;
  const meta = AI_PROVIDER_DEFAULTS[prov] || AI_PROVIDER_DEFAULTS.gemini;
  $('inp-ai-base-url').classList.toggle('hidden', !meta.showUrl);
  $('inp-ai-key').placeholder = meta.keyPlaceholder;
  if (overrideModel || !$('inp-ai-model').value.trim()) {
    $('inp-ai-model').value = meta.model;
  }
}

function applyAiStatusUi(st) {
  state.aiConfigured = !!st.configured;
  $('sel-ai-provider').value = st.provider || 'gemini';
  $('inp-ai-model').value = st.model || AI_PROVIDER_DEFAULTS[$('sel-ai-provider').value]?.model || '';
  $('inp-ai-base-url').value = st.base_url || '';
  updateAiProviderUi(false);

  if (st.has_api_key) {
    $('inp-ai-key').value = '';
    $('inp-ai-key').placeholder = 'API Key guardada localmente (déjalo vacío para mantenerla)';
  }

  const lbl = $('lbl-ai-status');
  if (st.configured) {
    lbl.textContent = `● ${st.provider} • ${st.model}`;
    lbl.className = 'text-[11px] font-semibold text-primary truncate';
    $('ai-cfg-card').classList.add('hidden');
  } else {
    lbl.textContent = '○ Sin conectar (BYOK)';
    lbl.className = 'text-[11px] font-semibold text-secondary';
    $('ai-cfg-card').classList.remove('hidden');
  }
}

async function loadAiConfigStatus() {
  try {
    const st = await invoke('get_ai_config');
    applyAiStatusUi(st);
  } catch (_) {}
}

function appendChatMessage(role, text, metaText = '') {
  const box = $('chat-messages');
  const div = document.createElement('div');
  if (role === 'user') {
    div.className = 'rounded-lg bg-primary/15 border border-primary/40 p-2 text-on-surface self-end max-w-[92%] whitespace-pre-wrap';
  } else if (role === 'error') {
    div.className = 'rounded-lg bg-error-container/60 border border-error/40 p-2 text-on-error-container whitespace-pre-wrap';
  } else {
    div.className = 'rounded-lg bg-surface-container border border-outline-variant p-2.5 text-on-surface whitespace-pre-wrap';
  }
  div.textContent = text;
  if (metaText) {
    const badge = document.createElement('div');
    badge.className = 'mt-1.5 pt-1 border-t border-outline-variant/60 font-mono text-[10px] text-primary';
    badge.textContent = metaText;
    div.appendChild(badge);
  }
  box.appendChild(div);
  box.scrollTop = box.scrollHeight;
  return div;
}

async function sendAiChatMessage() {
  if (state.aiBusy) return;
  const inp = $('inp-chat');
  const msg = inp.value.trim();
  if (!msg) return;

  inp.value = '';
  appendChatMessage('user', msg);
  const thinkingEl = appendChatMessage('assistant', 'Pensando...');
  state.aiBusy = true;
  $('btn-chat-send').disabled = true;

  try {
    const req = {
      message: msg,
      width: state.imgW,
      height: state.imgH,
      rgba_b64: state.rgba ? bytesToB64(state.rgba) : null,
      selection: state.selection,
      palette: state.spritePalette,
      unity_filename: state.unityFilename,
      history: state.aiHistory.slice(-8),
    };

    const res = await invoke('ai_copilot_chat', { request: req });
    thinkingEl.remove();

    if (res.modified && res.rgba_b64) {
      pushUndo();
      state.rgba = b64ToBytes(res.rgba_b64);
      if (state.mode === 'sheet' && state.frames[state.animIdx]) {
        state.frames[state.animIdx].rgba = new Uint8ClampedArray(state.rgba);
      }
      if (res.palette) {
        state.spritePalette = res.palette;
        renderSwatches();
      }
      redraw();
    }

    const metaParts = [];
    if (res.actions_applied && res.actions_applied.length) {
      metaParts.push(`✓ ${res.actions_applied.join(' · ')}`);
    }
    if (res.exported_path) {
      metaParts.push(`Guardado: ${res.exported_path}`);
    }
    appendChatMessage('assistant', res.reply, metaParts.join('\n'));
    state.aiHistory.push({ role: 'user', content: msg });
    state.aiHistory.push({ role: 'assistant', content: res.reply });
  } catch (err) {
    thinkingEl.remove();
    appendChatMessage('error', `Error: ${err}`);
  } finally {
    state.aiBusy = false;
    $('btn-chat-send').disabled = false;
    inp.focus();
  }
}

$('btn-toggle-ai-cfg').onclick = () => $('ai-cfg-card').classList.toggle('hidden');
$('sel-ai-provider').onchange = () => updateAiProviderUi(true);
$('btn-save-ai').onclick = async () => {
  try {
    const st = await invoke('save_ai_config', {
      input: {
        provider: $('sel-ai-provider').value,
        api_key: $('inp-ai-key').value,
        model: $('inp-ai-model').value,
        base_url: $('inp-ai-base-url').value || null,
      },
    });
    applyAiStatusUi(st);
    appendChatMessage(
      'assistant',
      st.configured
        ? `Cuenta local guardada (${st.provider} / ${st.model}). Tu clave permanece solo en tu PC.`
        : 'Configuración guardada, pero falta tu API Key o URL de endpoint para conectar.'
    );
  } catch (err) {
    appendChatMessage('error', `No se pudo guardar la cuenta: ${err}`);
  }
};
$('btn-chat-send').onclick = sendAiChatMessage;
$('inp-chat').addEventListener('keydown', (e) => {
  if (e.key === 'Enter' && !e.shiftKey) {
    e.preventDefault();
    sendAiChatMessage();
  }
});

window.addEventListener('resize', resizeCanvasToWell);
if (typeof ResizeObserver !== 'undefined') {
  new ResizeObserver(() => resizeCanvasToWell()).observe($('canvas-well'));
}
window.addEventListener('DOMContentLoaded', () => {
  syncUiFromConfig();
  renderSwatches();
  loadPresetsAndPalettes();
  loadAiConfigStatus();
  showView('home');
});
