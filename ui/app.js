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

function defaultLightingCfg() {
  return {
    export_normal: false,
    bevel_strength: 1.15,
    bevel_radius: 5,
    detail_strength: 0.85,
    quantize_steps: 0,
    tileable_x: false,
    export_emission: false,
    emissive_colors: [],
    emission_tolerance: 10,
    emission_intensity: 100,
  };
}

const COLOR_THEMES = {
  emerald:  { label: 'Esmeralda Rust',  scheme: 'dark',  primary: '#4EDEA3', primaryAlpha: 'rgba(78, 222, 163, 0.72)', secondary: '#FFB95F', border: '#3C4A42', error: '#FF8A80' },
  graphite: { label: 'Grafito Estudio', scheme: 'dark',  primary: '#58A6FF', primaryAlpha: 'rgba(88, 166, 255, 0.72)', secondary: '#F2B84B', border: '#3F3F48', error: '#FF7B72' },
  godot:    { label: 'Índigo Motor',    scheme: 'dark',  primary: '#47B8FF', primaryAlpha: 'rgba(71, 184, 255, 0.72)', secondary: '#FF9E64', border: '#36435C', error: '#FF808A' },
  arcade:   { label: 'Noche Arcade',    scheme: 'dark',  primary: '#D884FF', primaryAlpha: 'rgba(216, 132, 255, 0.72)', secondary: '#4CD9F0', border: '#473962', error: '#FF7694' },
  light:    { label: 'Estudio Claro',   scheme: 'light', primary: '#0D9468', primaryAlpha: 'rgba(13, 148, 104, 0.75)', secondary: '#B8620A', border: '#9AA5B8', error: '#D02C2C' },
  paper:    { label: 'Papel Cálido',    scheme: 'light', primary: '#BC4E22', primaryAlpha: 'rgba(188, 78, 34, 0.75)',  secondary: '#187766', border: '#9E9381', error: '#C62828' },
};

function activeThemeMeta() {
  return COLOR_THEMES[state.prefs?.colorTheme] || COLOR_THEMES.emerald;
}

const DEFAULT_PREFS = {
  colorTheme: 'emerald', // 'emerald' | 'graphite' | 'godot' | 'arcade' | 'light' | 'paper'
  lastDarkTheme: 'emerald',
  lastLightTheme: 'light',
  fontTheme: 'pixel', // 'pixel' | 'geist' | 'engine'
  uiScale: 'normal', // 'compact' | 'normal' | 'comfortable'
  cbTheme: 'auto', // 'auto' | 'dark' | 'neutral' | 'light'
  cbSize: 'md', // 'sm' | 'md' | 'lg'
  defaultGrid: false,
  gridAlpha: 'subtle', // 'subtle' | 'medium' | 'strong'
  defaultPixelPerfect: true,
  maxUndo: 40,
  defaultFps: 8,
};

function loadInitialPrefs() {
  let saved = {};
  try {
    saved = JSON.parse(localStorage.getItem('pixelar_prefs') || '{}') || {};
  } catch (_) {}
  const legacyFont = localStorage.getItem('pixelar_font_theme');
  return {
    ...DEFAULT_PREFS,
    ...(legacyFont ? { fontTheme: legacyFont } : {}),
    ...saved,
  };
}

const initialPrefs = loadInitialPrefs();

const state = {
  view: 'home', // 'home' | 'editor'
  prefs: initialPrefs,
  fontTheme: initialPrefs.fontTheme,
  settingsOpen: false,
  settingsTab: 'appearance',
  unityExportDir: localStorage.getItem('pixelar_unity_dir') || '',
  godotExportDir: localStorage.getItem('pixelar_godot_dir') || '',
  mode: 'single', // 'single' | 'sheet'
  hasImage: false,
  sourcePath: null,
  currentProjectPath: null,
  sheetSourceKind: null, // 'strip' | 'folder'
  sheetSourcePath: null,
  unityFilename: 'spr_sprite_64x64.png',

  // Active pixel buffer in HTML5 canvas editor (flattened composite of layers)
  imgW: 0,
  imgH: 0,
  rgba: null, // Uint8ClampedArray
  layers: [], // [{ name, visible, opacity, rgba }]
  activeLayerIdx: 0,
  undoStack: [],
  redoStack: [],

  // Sprite sheet frames
  frames: [], // [{w, h, rgba}]
  animIdx: 0,
  animTimer: null,
  animClips: [], // [{ name, from, to, fps, loop_time }] (0-based indices)
  onionSkin: false,

  // View & Editor tools
  zoom: 8,
  offsetX: 0,
  offsetY: 0,
  showGrid: !!initialPrefs.defaultGrid,
  tool: 'pan',
  brushSize: 1,
  pixelPerfect: initialPrefs.defaultPixelPerfect !== false,
  mirrorX: false,
  mirrorY: false,
  readability: {
    open: false,
    expanded: false,
    gameMode: 'platformer', // 'platformer' | 'topdown'
    scale: 'auto', // 'auto' | number (0.4 .. 5.0)
    timeScale: 1, // 1 | 0.5 | 0.25 | 1.5
    scene: 'day', // 'day' | 'forest' | 'dungeon' | 'desert' | 'snow' | 'custom'
    inspect: 'normal', // 'normal' | 'silhouette' | 'values' | 'light'
    showHud: false,
    showHitbox: false,
    showCrt: false,
    playable: false,
    patrol: false,
    customBgImg: null,
    customBgUrl: null,
    rafId: null,
    lastTs: 0,
    time: 0,
    cameraX: 0,
    cameraY: 0,
    playerX: 160,
    playerY: 142,
    vx: 0,
    vy: 0,
    facing: 1,
    grounded: true,
    crouching: false,
    coyoteTimer: 0,
    jumpsLeft: 2,
    jumpHeldPrev: false,
    dropThroughTimer: 0,
    dashTimer: 0,
    dashCooldown: 0,
    dashDirX: 1,
    dashDirY: 0,
    attackTimer: 0,
    attackDirX: 1,
    attackDirY: 0,
    hopZ: 0,
    hopVz: 0,
    patrolDir: 1,
    patrolJumpCd: 2.0,
    hitTimer: 0,
    shakeTimer: 0,
    hp: 84,
    lightX: 160,
    lightY: 74,
    lightHovering: false,
    keys: { left: false, right: false, up: false, down: false, jump: false, dash: false, attack: false, hit: false },
    particles: [],
    dmgPopups: [],
    afterimages: [],
    animAccum: 0,
    sheetFrameIdx: 0,
    metricsRef: null,
    metricsVersion: 0,
    opaqueBounds: null,
    spriteAvgLum: 0.5,
    contrastThrottle: 0,
    spriteRect: null,
    hoverSprite: false,
    hoverCorner: null,
    spriteDragMode: null, // null | 'move' | 'scale'
    toastText: '',
    toastTimer: 0,
    panelWidth: null,
    panelLeft: null,
    panelTop: null,
  },
  primaryColor: '#100e18',
  secondaryColor: '#ffffff',
  paletteTab: 'sprite',
  spritePalette: [],
  selection: null, // {x0, y0, x1, y1}
  hoverPx: null,
  aiConfigured: false,
  aiBusy: false,
  aiHistory: [],

  // URP 2D Lighting Preview & Secondary Maps
  lightingSim: {
    view: 'albedo', // 'albedo' | 'normal' | 'emission' | 'lit'
    lightColor: '#ffd28a',
    ambient: 0.25,
    lightX: null,
    lightY: null,
    normalRgba: null,
    emissionRgba: null,
    displayBuf: null,
    suggestedHex: [],
    w: 0,
    h: 0,
  },

  // Palette Swap LUT Preview (non-destructive)
  paletteSwap: {
    variant: 'base', // 'base' | 'fire' | 'ice' | 'poison' | 'shadow' | 'gold' | 'player2'
    previewRgba: null,
    w: 0,
    h: 0,
    lutHex: [],
  },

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
    seamless_x: false,
    seamless_y: false,
    seamless_blend: 20,
    sheet_layout: 'horizontal',
    sheet_columns: 4,
    export_anim_meta: true,
    anim_fps: 8,
    anim_loop: true,
    lighting: defaultLightingCfg(),
  },
};

const $ = (id) => document.getElementById(id);
const canvas = $('pixel-canvas');
const ctx = canvas.getContext('2d');
const offCanvas = document.createElement('canvas');
const offCtx = offCanvas.getContext('2d');
const onionCanvas = document.createElement('canvas');
const onionCtx = onionCanvas.getContext('2d');
let onionBuf = null;
const silCanvas = document.createElement('canvas');
const silCtx = silCanvas.getContext('2d');
let silBuf = null;

// ---------------------------------------------------------------------------
// Base64 <-> Uint8ClampedArray helpers
// ---------------------------------------------------------------------------
const ipcTextDecoder = new TextDecoder();

function decodeBinaryIpc(buf) {
  const u8 = buf instanceof Uint8Array ? buf : new Uint8Array(buf);
  const dv = new DataView(u8.buffer, u8.byteOffset, 4);
  const metaLen = dv.getUint32(0, true);
  const meta = JSON.parse(ipcTextDecoder.decode(u8.subarray(4, 4 + metaLen)));
  const payload = u8.subarray(4 + metaLen);
  return { meta, payload };
}

const ipcTextEncoder = new TextEncoder();
function encodeBinaryIpc(meta, rgbaBytes) {
  const metaBytes = ipcTextEncoder.encode(JSON.stringify(meta));
  const out = new Uint8Array(4 + metaBytes.length + rgbaBytes.length);
  new DataView(out.buffer).setUint32(0, metaBytes.length, true);
  out.set(metaBytes, 4);
  out.set(rgbaBytes, 4 + metaBytes.length);
  return out;
}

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

function getCanvasDisplayBuffer() {
  const ps = state.paletteSwap;
  const activeAlbedo = (ps.variant !== 'base' && ps.previewRgba && ps.w === state.imgW && ps.h === state.imgH)
    ? ps.previewRgba
    : state.rgba;

  const sim = state.lightingSim;
  const view = sim.view;
  if (view === 'albedo' || sim.w !== state.imgW || sim.h !== state.imgH || !sim.normalRgba) {
    return activeAlbedo;
  }

  const len = activeAlbedo.length;
  if (!sim.displayBuf || sim.displayBuf.length !== len) {
    sim.displayBuf = new Uint8ClampedArray(len);
  }
  const out = sim.displayBuf;
  const alb = activeAlbedo;
  const nrm = sim.normalRgba;
  const emi = sim.emissionRgba;

  if (view === 'normal') {
    for (let i = 0; i < len; i += 4) {
      out[i] = nrm[i];
      out[i + 1] = nrm[i + 1];
      out[i + 2] = nrm[i + 2];
      out[i + 3] = alb[i + 3] > 0 ? 255 : 70;
    }
    return out;
  }

  if (view === 'emission') {
    for (let i = 0; i < len; i += 4) {
      out[i] = emi ? emi[i] : 0;
      out[i + 1] = emi ? emi[i + 1] : 0;
      out[i + 2] = emi ? emi[i + 2] : 0;
      out[i + 3] = alb[i + 3] > 0 ? 255 : 165;
    }
    return out;
  }

  // Modo 'lit': simulación Point Light 2D URP en tiempo real (convención Unity +X derecha, +Y arriba)
  const w = state.imgW;
  const h = state.imgH;
  const lx = sim.lightX ?? (w * 0.25);
  const ly = sim.lightY ?? (h * 0.20);
  const lz = Math.max(w, h) * 0.45;
  const vzSq = lz * lz;
  const radius = Math.max(w, h) * 1.15;
  const invRadSqScaled = 1.35 / Math.max(1, radius * radius);
  const lc = hexToRgba(sim.lightColor);
  const lr = lc[0] / 255;
  const lg = lc[1] / 255;
  const lb = lc[2] / 255;
  const amb = sim.ambient;
  const INV_127_5 = 1 / 127.5;
  const hasEmi = !!emi;

  for (let y = 0; y < h; y++) {
    const rowOff = y * w;
    const vy = (y + 0.5) - ly; // +Y arriba en espacio mundo Unity
    const vySq = vy * vy;
    for (let x = 0; x < w; x++) {
      const i = (rowOff + x) * 4;
      const a = alb[i + 3];
      if (a === 0) {
        out[i] = 0;
        out[i + 1] = 0;
        out[i + 2] = 0;
        out[i + 3] = 0;
        continue;
      }

      const nx = nrm[i] * INV_127_5 - 1.0;
      const ny = nrm[i + 1] * INV_127_5 - 1.0;
      const nz = nrm[i + 2] * INV_127_5 - 1.0;

      const vx = lx - (x + 0.5);
      const xySq = vx * vx + vySq;
      const invDist = 1 / Math.sqrt(xySq + vzSq);
      const dxL = vx * invDist;
      const dyL = vy * invDist;
      const dzL = lz * invDist;

      const dotL = nx * dxL + ny * dyL + nz * dzL;
      const ndotl = dotL > 0 ? dotL : 0;
      const atten = 1.65 / (1.0 + xySq * invRadSqScaled);

      // Brillo especular sutil (Blinn-Phong con vector vista +Z; x^20 = x^16 * x^4 sin Math.pow)
      const hz = dzL + 1.0;
      const invH = 1 / Math.sqrt(dxL * dxL + dyL * dyL + hz * hz);
      const dotH = (nx * dxL + ny * dyL + nz * hz) * invH;
      let spec = 0;
      if (dotH > 0) {
        const s2 = dotH * dotH;
        const s4 = s2 * s2;
        const s8 = s4 * s4;
        spec = s8 * s8 * s4 * 42 * atten;
      }

      const diffAtten = ndotl * atten;
      const diffR = amb + lr * diffAtten;
      const diffG = amb + lg * diffAtten;
      const diffB = amb + lb * diffAtten;

      if (hasEmi) {
        out[i] = alb[i] * diffR + spec * lr + emi[i] * 1.25;
        out[i + 1] = alb[i + 1] * diffG + spec * lg + emi[i + 1] * 1.25;
        out[i + 2] = alb[i + 2] * diffB + spec * lb + emi[i + 2] * 1.25;
      } else {
        out[i] = alb[i] * diffR + spec * lr;
        out[i + 1] = alb[i + 1] * diffG + spec * lg;
        out[i + 2] = alb[i + 2] * diffB + spec * lb;
      }
      out[i + 3] = a;
    }
  }
  return out;
}

let offCanvasSyncedRgba = null;
let offCanvasSyncedW = 0;
let offCanvasSyncedH = 0;
let redrawRafId = 0;
let redrawPendingFull = false;

function scheduleRedraw(viewportOnly = false) {
  if (!viewportOnly) redrawPendingFull = true;
  if (redrawRafId) return;
  redrawRafId = requestAnimationFrame(() => {
    const full = redrawPendingFull;
    redrawRafId = 0;
    redrawPendingFull = false;
    redraw(!full);
  });
}

function redraw(viewportOnly = false) {
  if (!syncCanvasResolution()) return;
  const well = $('canvas-well');
  const cw = well.clientWidth;
  const ch = well.clientHeight;
  ctx.clearRect(0, 0, cw, ch);

  if (!state.rgba || state.imgW === 0 || state.imgH === 0) return;

  const useParallax = state.mode === 'background' && state.parallax.enabled && state.parallax.layers.length > 0;
  const needsOffCanvas = !useParallax || state.readability.open;
  const dimsChanged = offCanvas.width !== state.imgW || offCanvas.height !== state.imgH;
  if (needsOffCanvas && (!viewportOnly || dimsChanged || offCanvasSyncedRgba !== state.rgba || offCanvasSyncedW !== state.imgW || offCanvasSyncedH !== state.imgH)) {
    if (dimsChanged) {
      offCanvas.width = state.imgW;
      offCanvas.height = state.imgH;
    }
    offCtx.putImageData(new ImageData(getCanvasDisplayBuffer(), state.imgW, state.imgH), 0, 0);
    offCanvasSyncedRgba = state.rgba;
    offCanvasSyncedW = state.imgW;
    offCanvasSyncedH = state.imgH;
  }

  const z = state.zoom;
  const dx = Math.round(state.offsetX);
  const dy = Math.round(state.offsetY);
  const dw = state.imgW * z;
  const dh = state.imgH * z;

  ctx.imageSmoothingEnabled = false;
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
    // Vista previa de repetición (Tile X / Seamless X / Seamless Y 3x3) para fondos y tilesets
    const repeatX = state.mode === 'background' && (state.cfg.tileable_x || state.cfg.seamless_x);
    const repeatY = state.mode === 'background' && state.cfg.seamless_y;
    if (repeatX || repeatY) {
      ctx.save();
      ctx.globalAlpha = 0.82;
      const rxList = repeatX ? [-1, 0, 1] : [0];
      const ryList = repeatY ? [-1, 0, 1] : [0];
      for (const ty of ryList) {
        for (const tx of rxList) {
          if (tx === 0 && ty === 0) continue;
          ctx.drawImage(offCanvas, dx + tx * dw, dy + ty * dh, dw, dh);
        }
      }
      ctx.restore();
    }
    // Onion Skinning (frame anterior rojo / siguiente azul) en modo Sprite Sheet
    if (state.mode === 'sheet' && state.onionSkin && state.frames.length > 1) {
      const n = state.frames.length;
      const drawTintedFrame = (frameObj, tintRgb, alphaScale) => {
        if (!frameObj || frameObj.w !== state.imgW || frameObj.h !== state.imgH) return;
        const src = frameObj.rgba;
        if (!onionBuf || onionBuf.length !== src.length) {
          onionBuf = new Uint8ClampedArray(src.length);
        }
        for (let i = 0; i < src.length; i += 4) {
          const a = src[i + 3];
          if (a === 0) {
            onionBuf[i + 3] = 0;
          } else {
            onionBuf[i] = Math.round(src[i] * 0.42 + tintRgb[0] * 0.58);
            onionBuf[i + 1] = Math.round(src[i + 1] * 0.42 + tintRgb[1] * 0.58);
            onionBuf[i + 2] = Math.round(src[i + 2] * 0.42 + tintRgb[2] * 0.58);
            onionBuf[i + 3] = Math.round(a * alphaScale);
          }
        }
        if (onionCanvas.width !== state.imgW || onionCanvas.height !== state.imgH) {
          onionCanvas.width = state.imgW;
          onionCanvas.height = state.imgH;
        }
        onionCtx.putImageData(new ImageData(onionBuf, state.imgW, state.imgH), 0, 0);
        ctx.drawImage(onionCanvas, dx, dy, dw, dh);
      };

      const prevIdx = (state.animIdx - 1 + n) % n;
      drawTintedFrame(state.frames[prevIdx], [255, 78, 108], 0.38);
      if (n >= 3) {
        const nextIdx = (state.animIdx + 1) % n;
        drawTintedFrame(state.frames[nextIdx], [68, 185, 255], 0.34);
      }
    }

    ctx.drawImage(offCanvas, dx, dy, dw, dh);
  }

  const tm = activeThemeMeta();

  if (state.mode === 'background' && (state.cfg.tileable_x || state.cfg.seamless_x || state.cfg.seamless_y)) {
    ctx.save();
    ctx.strokeStyle = tm.primaryAlpha;
    ctx.lineWidth = 1;
    ctx.setLineDash([4, 4]);
    ctx.beginPath();
    if (state.cfg.tileable_x || state.cfg.seamless_x) {
      ctx.moveTo(dx + 0.5, dy);
      ctx.lineTo(dx + 0.5, dy + dh);
      ctx.moveTo(dx + dw + 0.5, dy);
      ctx.lineTo(dx + dw + 0.5, dy + dh);
    }
    if (state.cfg.seamless_y) {
      ctx.moveTo(dx, dy + 0.5);
      ctx.lineTo(dx + dw, dy + 0.5);
      ctx.moveTo(dx, dy + dh + 0.5);
      ctx.lineTo(dx, dy + dh + 0.5);
      ctx.lineTo(dx + dw, dy + dh + 0.5);
    }
    ctx.stroke();
    ctx.restore();
  }

  // Pixel grid overlay
  if (state.showGrid && z >= 4) {
    const alphaMap = { subtle: 0.13, medium: 0.26, strong: 0.42 };
    const ga = alphaMap[state.prefs?.gridAlpha] || 0.13;
    const cbPref = state.prefs?.cbTheme || 'auto';
    const isLightCb = cbPref === 'light' || (cbPref === 'auto' && tm.scheme === 'light');
    ctx.strokeStyle = isLightCb
      ? `rgba(22, 25, 32, ${Math.min(0.65, ga + 0.07)})`
      : `rgba(227, 226, 231, ${ga})`;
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
  ctx.strokeStyle = tm.border;
  ctx.lineWidth = 1;
  ctx.strokeRect(dx + 0.5, dy + 0.5, dw, dh);

  // Active Marquee Selection
  if (state.selection) {
    const { x0, y0, x1, y1 } = state.selection;
    ctx.save();
    ctx.strokeStyle = tm.secondary;
    ctx.lineWidth = 2;
    ctx.setLineDash([5, 3]);
    ctx.strokeRect(dx + x0 * z, dy + y0 * z, (x1 - x0) * z, (y1 - y0) * z);
    ctx.restore();
  }

  // Symmetry Mirror X / Y axis guides
  if (state.mirrorX || state.mirrorY) {
    ctx.save();
    ctx.strokeStyle = tm.primaryAlpha;
    ctx.lineWidth = 1;
    ctx.setLineDash([4, 4]);
    ctx.beginPath();
    if (state.mirrorX) {
      const mx = dx + (state.imgW * z) / 2 + 0.5;
      ctx.moveTo(mx, dy);
      ctx.lineTo(mx, dy + dh);
    }
    if (state.mirrorY) {
      const my = dy + (state.imgH * z) / 2 + 0.5;
      ctx.moveTo(dx, my);
      ctx.lineTo(dx + dw, my);
    }
    ctx.stroke();
    ctx.restore();
  }

  // Hover brush cursor (with mirrored ghost cursors when symmetry is active)
  if (state.hoverPx && state.tool !== 'pan') {
    const { x, y } = state.hoverPx;
    const b = (state.tool === 'pencil' || state.tool === 'eraser') ? state.brushSize : 1;
    const half = Math.floor(b / 2);
    const pts = (state.tool === 'pencil' || state.tool === 'eraser' || state.tool === 'fill')
      ? getSymmetryPoints(x, y)
      : [[x, y]];
    pts.forEach(([px, py], idx) => {
      ctx.strokeStyle = idx === 0
        ? (state.tool === 'eraser' ? tm.error : tm.primary)
        : tm.primaryAlpha;
      ctx.lineWidth = 1.5;
      ctx.strokeRect(dx + (px - half) * z + 0.5, dy + (py - half) * z + 0.5, b * z - 1, b * z - 1);
    });
  }

  // Gizmo Point Light 2D cuando el simulador URP está activo
  if (state.lightingSim.view === 'lit') {
    const lx = dx + (state.lightingSim.lightX ?? (state.imgW * 0.25)) * z;
    const ly = dy + (state.lightingSim.lightY ?? (state.imgH * 0.20)) * z;
    ctx.save();
    ctx.strokeStyle = state.lightingSim.lightColor;
    ctx.fillStyle = state.lightingSim.lightColor;
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    ctx.arc(lx, ly, 6, 0, Math.PI * 2);
    ctx.stroke();
    ctx.beginPath();
    ctx.arc(lx, ly, 2, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
  }

  if (state.readability.open) {
    if (!viewportOnly) {
      state.readability.metricsRef = null;
      state.readability.contrastThrottle = 0;
    }
    renderReadabilityPreview();
  }
}

const readSpriteCanvas = document.createElement('canvas');
const readSpriteCtx = readSpriteCanvas.getContext('2d');
const readFlashCanvas = document.createElement('canvas');
const readFlashCtx = readFlashCanvas.getContext('2d');
let readFlashBuf = null;

const GAME_W = 320;
const GAME_H = 180;
const GAME_GROUND_Y = 142;
const GAME_PLATFORMS = [
  { x: 42, y: 106, w: 66 },
  { x: 208, y: 88, w: 68 },
];

function computeSpriteMetrics(rgba, w, h) {
  let minX = w;
  let minY = h;
  let maxX = -1;
  let maxY = -1;
  let lumSum = 0;
  let count = 0;
  for (let y = 0; y < h; y++) {
    const row = y * w * 4;
    for (let x = 0; x < w; x++) {
      const i = row + x * 4;
      if (rgba[i + 3] > 10) {
        if (x < minX) minX = x;
        if (y < minY) minY = y;
        if (x > maxX) maxX = x;
        if (y > maxY) maxY = y;
        const r = rgba[i] / 255;
        const g = rgba[i + 1] / 255;
        const b = rgba[i + 2] / 255;
        lumSum += 0.2126 * r + 0.7152 * g + 0.0722 * b;
        count++;
      }
    }
  }
  const bounds = maxX >= minX
    ? { minX, minY, maxX, maxY, w: maxX - minX + 1, h: maxY - minY + 1 }
    : null;
  return { bounds, avgLum: count > 0 ? lumSum / count : 0.5, opaqueCount: count };
}

function getEffectiveReadabilityScale() {
  const r = state.readability;
  if (r.scale !== 'auto') {
    const n = Number(r.scale);
    return Number.isFinite(n) ? Math.max(0.4, Math.min(5.0, n)) : 2;
  }
  if (!state.rgba || state.imgW === 0 || state.imgH === 0) return 2;
  const maxDim = Math.max(state.imgW, state.imgH);
  if (maxDim <= 24) return 3;
  if (maxDim <= 48) return 2;
  if (maxDim <= 96) return 1;
  return Math.max(0.5, Math.min(1, 96 / maxDim));
}

function showReadabilityToast(text, duration = 1.35) {
  const r = state.readability;
  r.toastText = text;
  r.toastTimer = duration;
  const el = $('readability-toast');
  if (el) {
    el.textContent = text;
    el.classList.remove('hidden');
  }
}

function syncWasdKeycapUi() {
  const keys = state.readability.keys;
  document.querySelectorAll('.rwasd-key').forEach((btn) => {
    const k = btn.dataset.rkey;
    const active = k in keys ? !!keys[k] : false;
    btn.classList.toggle('is-active', active);
  });
}

function spawnDustBurst(x, y, count = 5, color = '245, 242, 232') {
  const r = state.readability;
  for (let i = 0; i < count; i++) {
    r.particles.push({
      x: x + (Math.random() - 0.5) * 10,
      y: y - 1,
      vx: (Math.random() - 0.5) * 40,
      vy: -12 - Math.random() * 26,
      life: 0.26 + Math.random() * 0.22,
      maxLife: 0.48,
      size: Math.random() > 0.5 ? 2 : 1,
      color,
    });
  }
}

function triggerReadabilityDash() {
  const r = state.readability;
  if (r.dashCooldown > 0) return;
  let dx = 0;
  let dy = 0;
  if (r.keys.left) dx -= 1;
  if (r.keys.right) dx += 1;
  if (r.gameMode === 'topdown') {
    if (r.keys.up) dy -= 1;
    if (r.keys.down) dy += 1;
  }
  if (dx === 0 && dy === 0) dx = r.facing || 1;
  const len = Math.hypot(dx, dy) || 1;
  r.dashDirX = dx / len;
  r.dashDirY = dy / len;
  if (dx !== 0) r.facing = dx > 0 ? 1 : -1;
  r.dashTimer = 0.16;
  r.dashCooldown = 0.42;
  r.vx = r.dashDirX * 195;
  if (r.gameMode === 'topdown') {
    r.vy = r.dashDirY * 195;
  } else {
    r.vy = Math.min(0, r.vy * 0.25);
  }
  spawnDustBurst(r.playerX, r.playerY, 7, '140, 245, 205');
}

function triggerReadabilityAttack() {
  const r = state.readability;
  r.attackTimer = 0.22;
  let dx = r.facing || 1;
  let dy = 0;
  if (r.gameMode === 'topdown') {
    const kx = (r.keys.right ? 1 : 0) - (r.keys.left ? 1 : 0);
    const ky = (r.keys.down ? 1 : 0) - (r.keys.up ? 1 : 0);
    if (kx !== 0 || ky !== 0) {
      const len = Math.hypot(kx, ky) || 1;
      dx = kx / len;
      dy = ky / len;
    }
  }
  r.attackDirX = dx;
  r.attackDirY = dy;
  r.shakeTimer = Math.max(r.shakeTimer, 0.08);
  const sx = r.playerX + dx * 18;
  const sy = (r.gameMode === 'topdown' ? r.playerY - 12 - r.hopZ : r.playerY - 14) + dy * 14;
  spawnDustBurst(sx, sy, 6, '255, 224, 128');
}

function triggerReadabilityHit() {
  const r = state.readability;
  r.hitTimer = 0.34;
  r.shakeTimer = 0.22;
  r.vx = -r.facing * 58;
  if (r.gameMode === 'topdown') {
    r.hopVz = 88;
  } else {
    r.vy = Math.min(r.vy, -82);
    r.grounded = false;
  }
  r.hp = r.hp <= 12 ? 100 : r.hp - 12;
  const dmg = 10 + Math.floor(Math.random() * 9);
  r.dmgPopups.push({
    x: r.playerX + (Math.random() - 0.5) * 10,
    y: r.playerY - 34,
    vy: -28,
    text: `-${dmg}`,
    life: 0.85,
  });
  spawnDustBurst(r.playerX, r.playerY, 7, '255, 145, 145');
}

function drawProceduralHero(rctx, cx, footY, facing, time, moving, grounded) {
  rctx.save();
  rctx.translate(Math.round(cx), Math.round(footY));
  rctx.scale(facing, 1);
  const bob = grounded ? (moving ? Math.abs(Math.sin(time * 14)) * -2 : Math.round(Math.sin(time * 3.5) * 0.6)) : -1;
  const legSwing = moving && grounded ? Math.round(Math.sin(time * 14) * 2) : 0;

  // Cape
  rctx.fillStyle = '#c83e4d';
  const capeWave = Math.round(Math.sin(time * (moving ? 14 : 4)) * 1.5);
  rctx.fillRect(-7 - capeWave, -15 + bob, 4, 9);
  rctx.fillRect(-5, -16 + bob, 3, 7);

  // Legs
  rctx.fillStyle = '#24293d';
  rctx.fillRect(-3 + legSwing, -5, 2, 5);
  rctx.fillRect(1 - legSwing, -5, 2, 5);

  // Torso armor
  rctx.fillStyle = '#3b4d70';
  rctx.fillRect(-4, -13 + bob, 8, 8);
  rctx.fillStyle = '#7ea6e0';
  rctx.fillRect(-3, -12 + bob, 6, 3);
  rctx.fillStyle = '#ffb95f';
  rctx.fillRect(-4, -7 + bob, 8, 1);

  // Head & helmet
  rctx.fillStyle = '#e8c49e';
  rctx.fillRect(-3, -19 + bob, 6, 6);
  rctx.fillStyle = '#536d99';
  rctx.fillRect(-4, -21 + bob, 8, 3);
  rctx.fillStyle = '#141824';
  rctx.fillRect(1, -17 + bob, 1, 2);

  // Tiny sword
  rctx.fillStyle = '#dce6f5';
  rctx.fillRect(4, -14 + bob, 2, 7);
  rctx.fillStyle = '#ffb95f';
  rctx.fillRect(3, -8 + bob, 4, 1);
  rctx.restore();
}

function drawBiomeWorld(rctx, scene, time, camX) {
  const w = GAME_W;
  const h = GAME_H;
  const gY = GAME_GROUND_Y;
  const wrap = (v, period) => ((v % period) + period) % period;

  if (scene === 'custom' && state.readability.customBgImg) {
    const img = state.readability.customBgImg;
    const scale = Math.max(w / img.width, h / img.height);
    const dw = Math.round(img.width * scale);
    const dh = Math.round(img.height * scale);
    const ox = Math.round((w - dw) / 2);
    const oy = Math.round((h - dh) / 2);
    rctx.drawImage(img, ox, oy, dw, dh);
    // Subtle ground platform line so player feet feel grounded on any screenshot
    rctx.fillStyle = 'rgba(0, 0, 0, 0.25)';
    rctx.fillRect(0, gY, w, 1);
    return;
  }

  if (scene === 'day') {
    // 4-band pixel sky
    rctx.fillStyle = '#3f82cc'; rctx.fillRect(0, 0, w, 30);
    rctx.fillStyle = '#5ca6e3'; rctx.fillRect(0, 30, w, 36);
    rctx.fillStyle = '#85c4f0'; rctx.fillRect(0, 66, w, 38);
    rctx.fillStyle = '#b5e1fa'; rctx.fillRect(0, 104, w, gY - 104);
    // Pixel sun
    rctx.fillStyle = 'rgba(255, 232, 148, 0.35)';
    rctx.fillRect(256, 14, 24, 24);
    rctx.fillStyle = '#fff3b8';
    rctx.fillRect(260, 18, 16, 16);
    // Drifting pixel clouds (parallax 0.12)
    const cloudShift = Math.floor(time * 5 + camX * 0.12);
    rctx.fillStyle = '#eef8ff';
    for (let i = 0; i < 4; i++) {
      const cx = wrap(i * 92 - cloudShift, w + 48) - 24;
      const cy = 18 + (i % 2) * 16;
      rctx.fillRect(cx, cy + 4, 28, 6);
      rctx.fillRect(cx + 6, cy, 16, 5);
      rctx.fillStyle = '#cfe7f7';
      rctx.fillRect(cx + 2, cy + 9, 24, 2);
      rctx.fillStyle = '#eef8ff';
    }
    // Distant mountains (parallax 0.22)
    const mShift = Math.floor(camX * 0.22);
    for (let i = -1; i < 6; i++) {
      const mx = i * 76 - wrap(mShift, 76);
      for (let step = 0; step < 34; step += 2) {
        rctx.fillStyle = step < 9 ? '#e3f0fa' : '#6584ab';
        rctx.fillRect(mx + 38 - step, gY - 62 + step * 1.4, step * 2, 3);
      }
    }
    // Midground hills (parallax 0.45)
    const hShift = Math.floor(camX * 0.45);
    for (let i = -1; i < 7; i++) {
      const hx = i * 64 - wrap(hShift, 64);
      rctx.fillStyle = '#3d7f5b';
      rctx.fillRect(hx + 6, gY - 24, 52, 24);
      rctx.fillStyle = '#4f9c69';
      rctx.fillRect(hx + 12, gY - 28, 40, 8);
    }
    // Foreground tiled ground
    const gShift = wrap(Math.floor(camX), 16);
    rctx.fillStyle = '#7ae063'; rctx.fillRect(0, gY, w, 3);
    rctx.fillStyle = '#4fb048'; rctx.fillRect(0, gY + 3, w, 4);
    rctx.fillStyle = '#337539'; rctx.fillRect(0, gY + 7, w, 2);
    rctx.fillStyle = '#6c4b34'; rctx.fillRect(0, gY + 9, w, h - gY - 9);
    for (let tx = -gShift; tx < w; tx += 16) {
      rctx.fillStyle = '#553927';
      rctx.fillRect(tx + 2, gY + 13, 10, 6);
      rctx.fillRect(tx + 9, gY + 23, 8, 6);
      rctx.fillStyle = '#825d42';
      rctx.fillRect(tx + 3, gY + 13, 8, 1);
      // Little swaying pixel flowers
      if ((Math.floor((tx + Math.floor(camX)) / 16) & 3) === 1) {
        const sway = Math.round(Math.sin(time * 3 + tx) * 0.6);
        rctx.fillStyle = '#357a3c'; rctx.fillRect(tx + 6, gY - 4, 1, 4);
        rctx.fillStyle = '#ffe169'; rctx.fillRect(tx + 5 + sway, gY - 6, 3, 2);
      }
    }
  } else if (scene === 'forest') {
    rctx.fillStyle = '#0d1e20'; rctx.fillRect(0, 0, w, 45);
    rctx.fillStyle = '#152e2d'; rctx.fillRect(0, 45, w, 50);
    rctx.fillStyle = '#1d3e38'; rctx.fillRect(0, 95, w, gY - 95);
    // Subtle sunbeams
    rctx.fillStyle = 'rgba(130, 224, 175, 0.06)';
    for (let b = 0; b < 3; b++) {
      const bx = wrap(40 + b * 110 - Math.floor(camX * 0.15), w + 60) - 30;
      rctx.beginPath();
      rctx.moveTo(bx, 0); rctx.lineTo(bx + 26, 0);
      rctx.lineTo(bx - 18, gY); rctx.lineTo(bx - 42, gY);
      rctx.closePath(); rctx.fill();
    }
    // Far trees (parallax 0.25)
    const fShift = wrap(Math.floor(camX * 0.25), 48);
    rctx.fillStyle = '#102422';
    for (let tx = -fShift; tx < w + 48; tx += 48) {
      rctx.fillRect(tx + 10, 12, 10, gY - 12);
      rctx.fillRect(tx, 0, 30, 26);
    }
    // Midground trees (parallax 0.55)
    const mShift = wrap(Math.floor(camX * 0.55), 68);
    for (let tx = -mShift; tx < w + 68; tx += 68) {
      rctx.fillStyle = '#19352f';
      rctx.fillRect(tx + 18, 22, 16, gY - 22);
      rctx.fillStyle = '#234a3d';
      rctx.fillRect(tx + 4, 8, 44, 24);
      rctx.fillStyle = '#2f6349';
      rctx.fillRect(tx + 10, 2, 32, 14);
    }
    // Mossy ground
    const gShift = wrap(Math.floor(camX), 16);
    rctx.fillStyle = '#5da854'; rctx.fillRect(0, gY, w, 3);
    rctx.fillStyle = '#386e3c'; rctx.fillRect(0, gY + 3, w, 4);
    rctx.fillStyle = '#26201c'; rctx.fillRect(0, gY + 7, w, h - gY - 7);
    for (let tx = -gShift; tx < w; tx += 16) {
      rctx.fillStyle = '#362d27';
      rctx.fillRect(tx + 3, gY + 12, 9, 5);
      rctx.fillRect(tx + 1, gY + 22, 11, 6);
    }
    // Animated glowing fireflies
    for (let f = 0; f < 14; f++) {
      const fx = wrap(f * 29 + Math.sin(time * 0.9 + f * 1.7) * 14 - camX * 0.7, w);
      const fy = 36 + ((f * 37) % 92) + Math.cos(time * 1.6 + f) * 7;
      const glow = 0.35 + 0.65 * Math.abs(Math.sin(time * 2.5 + f * 1.3));
      rctx.fillStyle = `rgba(210, 255, 112, ${(glow * 0.35).toFixed(2)})`;
      rctx.fillRect(Math.round(fx) - 1, Math.round(fy) - 1, 4, 4);
      rctx.fillStyle = `rgba(235, 255, 165, ${glow.toFixed(2)})`;
      rctx.fillRect(Math.round(fx), Math.round(fy), 2, 2);
    }
  } else if (scene === 'dungeon') {
    rctx.fillStyle = '#0e1019'; rctx.fillRect(0, 0, w, gY);
    const bShift = wrap(Math.floor(camX * 0.6), 28);
    for (let by = 6; by < gY; by += 14) {
      const rowOff = ((by / 14) & 1) * 14;
      for (let bx = -bShift - rowOff; bx < w + 28; bx += 28) {
        rctx.fillStyle = '#181b2a';
        rctx.fillRect(bx, by, 25, 11);
        rctx.fillStyle = '#212539';
        rctx.fillRect(bx, by, 25, 2);
      }
    }
    // Hanging chains & flickering wall torches
    const tShift = wrap(Math.floor(camX * 0.6), 106);
    for (let tx = 52 - tShift; tx < w + 60; tx += 106) {
      // Chain
      rctx.fillStyle = '#333852';
      for (let cy = 0; cy < 48; cy += 5) rctx.fillRect(tx - 24, cy, 2, 3);
      // Warm torch radial glow
      const flicker = Math.sin(time * 16 + tx) * 2 + Math.cos(time * 23 + tx) * 1.5;
      const grad = rctx.createRadialGradient(tx, 68, 2, tx, 68, 42 + flicker);
      grad.addColorStop(0, 'rgba(255, 185, 80, 0.34)');
      grad.addColorStop(0.55, 'rgba(255, 110, 40, 0.12)');
      grad.addColorStop(1, 'rgba(255, 90, 30, 0)');
      rctx.fillStyle = grad;
      rctx.fillRect(tx - 48, 20, 96, 96);
      // Bracket & animated pixel flame
      rctx.fillStyle = '#4e392a'; rctx.fillRect(tx - 1, 70, 3, 10);
      rctx.fillStyle = '#62688a'; rctx.fillRect(tx - 3, 73, 7, 2);
      const fh = 5 + Math.round(Math.abs(Math.sin(time * 15 + tx)) * 3);
      rctx.fillStyle = '#ff6a2b'; rctx.fillRect(tx - 2, 70 - fh, 5, fh);
      rctx.fillStyle = '#ffcf48'; rctx.fillRect(tx - 1, 70 - fh + 2, 3, Math.max(2, fh - 2));
      rctx.fillStyle = '#fff8c9'; rctx.fillRect(tx, 68, 1, 2);
    }
    // Stone floor
    const gShift = wrap(Math.floor(camX), 20);
    rctx.fillStyle = '#4b5170'; rctx.fillRect(0, gY, w, 3);
    rctx.fillStyle = '#2d3147'; rctx.fillRect(0, gY + 3, w, h - gY - 3);
    for (let tx = -gShift; tx < w; tx += 20) {
      rctx.fillStyle = '#191c2b';
      rctx.fillRect(tx, gY + 3, 1, h - gY - 3);
      rctx.fillStyle = '#3a3f5c';
      rctx.fillRect(tx + 2, gY + 6, 15, 2);
    }
  } else if (scene === 'desert') {
    rctx.fillStyle = '#d47842'; rctx.fillRect(0, 0, w, 34);
    rctx.fillStyle = '#eb9f5b'; rctx.fillRect(0, 34, w, 38);
    rctx.fillStyle = '#f8c87e'; rctx.fillRect(0, 72, w, 40);
    rctx.fillStyle = '#fde4aa'; rctx.fillRect(0, 112, w, gY - 112);
    // Blazing pixel sun
    rctx.fillStyle = '#fff8d6'; rctx.fillRect(52, 18, 18, 18);
    // Pyramids (parallax 0.2)
    const pShift = wrap(Math.floor(camX * 0.2), 140);
    for (let i = -1; i < 4; i++) {
      const px = i * 140 - pShift + 30;
      for (let s = 0; s < 38; s += 2) {
        rctx.fillStyle = '#cc814b';
        rctx.fillRect(px + 38 - s, gY - 52 + s * 1.1, s, 3);
        rctx.fillStyle = '#ad6536';
        rctx.fillRect(px + 38, gY - 52 + s * 1.1, s, 3);
      }
    }
    // Rolling dunes (parallax 0.45)
    const dShift = wrap(Math.floor(camX * 0.45), 96);
    for (let i = -1; i < 5; i++) {
      const dx = i * 96 - dShift;
      rctx.fillStyle = '#dea45d';
      rctx.fillRect(dx + 8, gY - 18, 80, 18);
      rctx.fillStyle = '#f2be74';
      rctx.fillRect(dx + 16, gY - 22, 56, 6);
    }
    // Golden sand floor
    const gShift = wrap(Math.floor(camX), 18);
    rctx.fillStyle = '#fae09b'; rctx.fillRect(0, gY, w, 4);
    rctx.fillStyle = '#e0b065'; rctx.fillRect(0, gY + 4, w, 8);
    rctx.fillStyle = '#bf8745'; rctx.fillRect(0, gY + 12, w, h - gY - 12);
    for (let tx = -gShift; tx < w; tx += 18) {
      rctx.fillStyle = '#f5cc7d'; rctx.fillRect(tx + 3, gY + 7, 10, 2);
      rctx.fillStyle = '#a36f33'; rctx.fillRect(tx + 6, gY + 18, 8, 3);
    }
    // Wind dust specks
    rctx.fillStyle = 'rgba(255, 245, 210, 0.55)';
    for (let s = 0; s < 12; s++) {
      const sx = wrap(s * 31 - Math.floor(time * 42 + camX * 0.9), w);
      const sy = 50 + ((s * 23) % 88);
      rctx.fillRect(sx, sy, 3, 1);
    }
  } else {
    // Snow / Tundra (extreme high-brightness contrast stress test)
    rctx.fillStyle = '#7bb0e0'; rctx.fillRect(0, 0, w, 36);
    rctx.fillStyle = '#a9d1f2'; rctx.fillRect(0, 36, w, 44);
    rctx.fillStyle = '#d7ecfc'; rctx.fillRect(0, 80, w, gY - 80);
    // Glacier peaks (parallax 0.2)
    const pShift = wrap(Math.floor(camX * 0.2), 84);
    for (let i = -1; i < 6; i++) {
      const mx = i * 84 - pShift;
      for (let s = 0; s < 34; s += 2) {
        rctx.fillStyle = '#f4f9ff';
        rctx.fillRect(mx + 42 - s, gY - 56 + s * 1.3, s, 3);
        rctx.fillStyle = '#b9d4ea';
        rctx.fillRect(mx + 42, gY - 56 + s * 1.3, s, 3);
      }
    }
    // Snow ground
    const gShift = wrap(Math.floor(camX), 20);
    rctx.fillStyle = '#ffffff'; rctx.fillRect(0, gY, w, 5);
    rctx.fillStyle = '#dcebf7'; rctx.fillRect(0, gY + 5, w, 8);
    rctx.fillStyle = '#b1cde3'; rctx.fillRect(0, gY + 13, w, h - gY - 13);
    for (let tx = -gShift; tx < w; tx += 20) {
      rctx.fillStyle = '#eef6fc'; rctx.fillRect(tx + 2, gY + 7, 12, 2);
      rctx.fillStyle = '#97b7d1'; rctx.fillRect(tx + 6, gY + 18, 9, 3);
    }
    // Falling snowflakes
    rctx.fillStyle = '#ffffff';
    for (let s = 0; s < 26; s++) {
      const sx = wrap(s * 19 + Math.sin(time * 1.4 + s) * 8 - camX * 0.6, w);
      const sy = wrap(s * 17 + time * (16 + (s % 4) * 5), gY + 10);
      rctx.fillRect(Math.round(sx), Math.round(sy), s % 3 === 0 ? 2 : 1, s % 3 === 0 ? 2 : 1);
    }
  }

  // Draw climbable pixel platforms (style matches active biome)
  const platColors = {
    day:     { top: '#7ae063', body: '#6c4b34', edge: '#462f20' },
    forest:  { top: '#5da854', body: '#303b36', edge: '#1b2420' },
    dungeon: { top: '#586085', body: '#2d3147', edge: '#181a29' },
    desert:  { top: '#fae09b', body: '#c48947', edge: '#8f5d28' },
    snow:    { top: '#ffffff', body: '#aac6dc', edge: '#7c9eb8' },
  }[scene] || { top: '#7ae063', body: '#6c4b34', edge: '#462f20' };

  const pOff = wrap(Math.floor(camX), GAME_W);
  for (const plat of GAME_PLATFORMS) {
    for (const rep of [-GAME_W, 0, GAME_W]) {
      const px = plat.x - pOff + rep;
      if (px + plat.w < -4 || px > w + 4) continue;
      rctx.fillStyle = 'rgba(0, 0, 0, 0.25)';
      rctx.fillRect(px + 2, plat.y + 8, plat.w, 2);
      rctx.fillStyle = platColors.body;
      rctx.fillRect(px, plat.y + 2, plat.w, 6);
      rctx.fillStyle = platColors.top;
      rctx.fillRect(px - 1, plat.y, plat.w + 2, 3);
      rctx.fillStyle = platColors.edge;
      rctx.fillRect(px, plat.y + 7, plat.w, 1);
    }
  }
}

function drawPixelHudOverlay(rctx, r) {
  // Top-left HP / MP bar
  rctx.fillStyle = 'rgba(10, 12, 18, 0.78)';
  rctx.fillRect(6, 6, 86, 23);
  rctx.strokeStyle = 'rgba(255, 255, 255, 0.22)';
  rctx.lineWidth = 1;
  rctx.strokeRect(6.5, 6.5, 85, 22);

  // Pixel heart icon
  rctx.fillStyle = '#ff4d6d';
  rctx.fillRect(10, 10, 2, 2); rctx.fillRect(14, 10, 2, 2);
  rctx.fillRect(9, 12, 8, 2); rctx.fillRect(10, 14, 6, 2); rctx.fillRect(12, 16, 2, 1);

  // HP fill bar
  rctx.fillStyle = '#241822';
  rctx.fillRect(20, 10, 66, 6);
  const hpW = Math.max(0, Math.round((r.hp / 100) * 64));
  rctx.fillStyle = r.hp > 35 ? '#4edea3' : '#ff5a5f';
  rctx.fillRect(21, 11, hpW, 4);

  // MP fill bar
  rctx.fillStyle = '#182130';
  rctx.fillRect(20, 19, 54, 5);
  rctx.fillStyle = '#58a6ff';
  rctx.fillRect(21, 20, 38, 3);

  // Top-right mini radar map
  rctx.fillStyle = 'rgba(10, 12, 18, 0.75)';
  rctx.fillRect(GAME_W - 58, 6, 52, 22);
  rctx.strokeStyle = 'rgba(255, 255, 255, 0.22)';
  rctx.strokeRect(GAME_W - 57.5, 6.5, 51, 21);
  // Ground & platform blips
  rctx.fillStyle = 'rgba(180, 195, 210, 0.45)';
  rctx.fillRect(GAME_W - 55, 23, 46, 2);
  rctx.fillRect(GAME_W - 48, 17, 10, 1);
  rctx.fillRect(GAME_W - 24, 14, 10, 1);
  // Live player radar dot
  const rx = GAME_W - 55 + Math.round(((((r.playerX % GAME_W) + GAME_W) % GAME_W) / GAME_W) * 44);
  const ry = 8 + Math.round((r.playerY / GAME_H) * 16);
  rctx.fillStyle = '#ffb95f';
  rctx.fillRect(rx, ry, 3, 3);
}

function drawHitboxAndPivotOverlay(rctx, sx, sy, dw, dh, scale, bounds) {
  // 1. Full sprite frame (cyan dashed)
  rctx.save();
  rctx.strokeStyle = 'rgba(88, 166, 255, 0.65)';
  rctx.lineWidth = 1;
  rctx.setLineDash([2, 2]);
  rctx.strokeRect(sx + 0.5, sy + 0.5, dw - 1, dh - 1);
  rctx.setLineDash([]);

  // 2. Tight opaque AABB collider box (bright emerald)
  if (bounds) {
    const bx = Math.round(sx + bounds.minX * scale);
    const by = Math.round(sy + bounds.minY * scale);
    const bw = Math.max(2, Math.round(bounds.w * scale));
    const bh = Math.max(2, Math.round(bounds.h * scale));
    rctx.strokeStyle = '#4edea3';
    rctx.strokeRect(bx + 0.5, by + 0.5, bw - 1, bh - 1);
  }

  // 3. Unity / Godot Pivot crosshair (amber)
  const pivX = Math.round(sx + dw / 2);
  const pivY = state.cfg.alignment === 'center' ? Math.round(sy + dh / 2) : Math.round(sy + dh);
  rctx.strokeStyle = '#ffb95f';
  rctx.beginPath();
  rctx.moveTo(pivX - 5, pivY + 0.5); rctx.lineTo(pivX + 6, pivY + 0.5);
  rctx.moveTo(pivX + 0.5, pivY - 5); rctx.lineTo(pivX + 0.5, pivY + 6);
  rctx.stroke();

  // 4. 1 Unity Unit (PPU) scale ruler at bottom-left
  const ppu = Number(state.cfg.pixels_per_unit) || 64;
  const unitPx = Math.max(8, Math.round(ppu * scale));
  const rx = 8;
  const ry = GAME_H - 10;
  rctx.fillStyle = 'rgba(10, 12, 18, 0.72)';
  rctx.fillRect(rx - 2, ry - 8, Math.min(unitPx + 42, 140), 14);
  rctx.strokeStyle = '#4edea3';
  rctx.beginPath();
  rctx.moveTo(rx, ry); rctx.lineTo(rx + Math.min(unitPx, 92), ry);
  rctx.moveTo(rx + 0.5, ry - 3); rctx.lineTo(rx + 0.5, ry + 3);
  rctx.moveTo(rx + Math.min(unitPx, 92) - 0.5, ry - 3); rctx.lineTo(rx + Math.min(unitPx, 92) - 0.5, ry + 3);
  rctx.stroke();
  rctx.fillStyle = '#e3e2e7';
  rctx.font = '8px monospace';
  rctx.fillText(`1u (${ppu}px)`, rx + Math.min(unitPx, 92) + 4, ry + 3);
  rctx.restore();
}

function drawTopDownWorld(rctx, scene, time, camX, camY) {
  const w = GAME_W;
  const h = GAME_H;
  const wrap = (v, period) => ((v % period) + period) % period;

  if (scene === 'custom' && state.readability.customBgImg) {
    const img = state.readability.customBgImg;
    const scale = Math.max(w / img.width, h / img.height);
    const dw = Math.max(1, Math.round(img.width * scale));
    const dh = Math.max(1, Math.round(img.height * scale));
    const ox = -wrap(Math.floor(camX * 0.65), dw);
    const oy = -wrap(Math.floor(camY * 0.65), dh);
    for (let x = ox; x < w; x += dw) {
      for (let y = oy; y < h; y += dh) {
        rctx.drawImage(img, x, y, dw, dh);
      }
    }
    return;
  }

  const palettes = {
    day:     { base: '#4ea052', alt: '#47944b', path: '#cfa97a', pathEdge: '#a88156', propDark: '#265c36', propMid: '#377d46', propHi: '#6bc462', accent: '#ffe169' },
    forest:  { base: '#1c3b34', alt: '#17332d', path: '#3b332b', pathEdge: '#27211c', propDark: '#0e211e', propMid: '#1f4a3c', propHi: '#397355', accent: '#d2ff70' },
    dungeon: { base: '#1a1d2c', alt: '#202437', path: '#2e334a', pathEdge: '#11131f', propDark: '#0d0f18', propMid: '#383e5c', propHi: '#565e85', accent: '#ff9e3d' },
    desert:  { base: '#e5b86e', alt: '#dca95d', path: '#f5d48e', pathEdge: '#bf8c47', propDark: '#7a5228', propMid: '#4c8c4a', propHi: '#6eb863', accent: '#fff4c2' },
    snow:    { base: '#dcecf8', alt: '#d0e4f4', path: '#eef7ff', pathEdge: '#a4c2da', propDark: '#5b829e', propMid: '#3a6a66', propHi: '#56948a', accent: '#ffffff' },
  };
  const pal = palettes[scene] || palettes.day;
  const tile = 16;
  const offX = wrap(Math.floor(camX), tile);
  const offY = wrap(Math.floor(camY), tile);
  const startTX = Math.floor(camX / tile);
  const startTY = Math.floor(camY / tile);

  // Base tiled ground + crossroads cobblestone/dirt paths
  for (let ty = -1; ty <= Math.ceil(h / tile) + 1; ty++) {
    const worldTY = startTY + ty;
    const py = ty * tile - offY;
    for (let tx = -1; tx <= Math.ceil(w / tile) + 1; tx++) {
      const worldTX = startTX + tx;
      const px = tx * tile - offX;
      const hash = ((worldTX * 73856093) ^ (worldTY * 19349663)) >>> 0;
      const isHPath = wrap(worldTY, 12) === 5 || wrap(worldTY, 12) === 6;
      const isVPath = wrap(worldTX, 16) === 7 || wrap(worldTX, 16) === 8;

      if (isHPath || isVPath) {
        rctx.fillStyle = pal.path;
        rctx.fillRect(px, py, tile, tile);
        if ((hash & 3) === 0) {
          rctx.fillStyle = pal.pathEdge;
          rctx.fillRect(px + (hash % 9) + 2, py + ((hash >> 3) % 9) + 2, 4, 2);
        }
      } else {
        rctx.fillStyle = ((worldTX + worldTY) & 1) === 0 ? pal.base : pal.alt;
        rctx.fillRect(px, py, tile, tile);
        if (scene === 'dungeon') {
          rctx.fillStyle = pal.pathEdge;
          rctx.fillRect(px, py, tile, 1);
          rctx.fillRect(px, py, 1, tile);
        } else if ((hash % 7) === 0) {
          // Tiny grass tuft / pebble / ice glint
          rctx.fillStyle = pal.propHi;
          rctx.fillRect(px + 4, py + 8, 2, 3);
          rctx.fillRect(px + 7, py + 9, 2, 2);
        } else if ((hash % 19) === 2) {
          // Flowers / embers / sparkles
          const sway = Math.round(Math.sin(time * 3 + hash) * 0.6);
          rctx.fillStyle = pal.accent;
          rctx.fillRect(px + 6 + sway, py + 6, 2, 2);
        }
      }

      // Scattered top-down trees / pillars / cacti (avoiding crossroads paths)
      if (!isHPath && !isVPath && (hash % 23) === 0) {
        rctx.fillStyle = 'rgba(0, 0, 0, 0.24)';
        rctx.fillRect(px + 2, py + 11, 12, 4);
        if (scene === 'dungeon') {
          // Stone brazier with flickering torch flame
          rctx.fillStyle = pal.propDark; rctx.fillRect(px + 3, py + 3, 10, 10);
          rctx.fillStyle = pal.propMid;  rctx.fillRect(px + 4, py + 2, 8, 9);
          const fh = 3 + Math.round(Math.abs(Math.sin(time * 14 + hash)) * 2);
          rctx.fillStyle = '#ff6a2b'; rctx.fillRect(px + 6, py + 6 - fh, 4, fh);
          rctx.fillStyle = '#ffe58f'; rctx.fillRect(px + 7, py + 5 - fh + 1, 2, Math.max(1, fh - 1));
        } else if (scene === 'desert') {
          // Top-down cactus & shadow
          rctx.fillStyle = pal.propMid; rctx.fillRect(px + 6, py + 3, 4, 10);
          rctx.fillRect(px + 3, py + 6, 3, 3); rctx.fillRect(px + 10, py + 5, 3, 3);
          rctx.fillStyle = pal.propHi; rctx.fillRect(px + 7, py + 3, 2, 8);
        } else {
          // Bush / pine canopy
          rctx.fillStyle = pal.propDark; rctx.fillRect(px + 2, py + 4, 12, 9);
          rctx.fillStyle = pal.propMid;  rctx.fillRect(px + 3, py + 2, 10, 9);
          rctx.fillStyle = pal.propHi;   rctx.fillRect(px + 5, py + 3, 6, 4);
        }
      }
    }
  }

  // Ambient drifting particles for Forest / Desert / Snow
  if (scene === 'forest') {
    for (let f = 0; f < 14; f++) {
      const fx = wrap(f * 31 + Math.sin(time * 0.9 + f * 1.7) * 14 - camX * 0.85, w);
      const fy = wrap(f * 27 + Math.cos(time * 1.3 + f) * 10 - camY * 0.85, h);
      const glow = 0.35 + 0.65 * Math.abs(Math.sin(time * 2.5 + f));
      rctx.fillStyle = `rgba(215, 255, 128, ${glow.toFixed(2)})`;
      rctx.fillRect(Math.round(fx), Math.round(fy), 2, 2);
    }
  } else if (scene === 'snow') {
    rctx.fillStyle = 'rgba(255, 255, 255, 0.85)';
    for (let s = 0; s < 22; s++) {
      const sx = wrap(s * 19 + Math.sin(time * 1.2 + s) * 8 - camX * 0.7, w);
      const sy = wrap(s * 17 + time * (15 + (s % 4) * 5) - camY * 0.7, h);
      rctx.fillRect(Math.round(sx), Math.round(sy), 2, 2);
    }
  } else if (scene === 'desert') {
    rctx.fillStyle = 'rgba(255, 245, 210, 0.45)';
    for (let s = 0; s < 10; s++) {
      const sx = wrap(s * 37 - Math.floor(time * 40 + camX * 0.8), w);
      const sy = wrap(s * 23 - Math.floor(camY * 0.8), h);
      rctx.fillRect(sx, sy, 3, 1);
    }
  }
}

function drawSlashArcVfx(rctx, r) {
  if (r.attackTimer <= 0) return;
  const t = 1 - r.attackTimer / 0.22; // 0 -> 1
  const cx = Math.round(r.playerX + r.attackDirX * (10 + t * 10));
  const cy = Math.round((r.gameMode === 'topdown' ? r.playerY - 12 - r.hopZ : r.playerY - 16) + r.attackDirY * (10 + t * 10));
  const baseAng = Math.atan2(r.attackDirY, r.attackDirX);
  rctx.save();
  rctx.translate(cx, cy);
  rctx.rotate(baseAng);
  const alpha = Math.max(0, 1 - t * 0.9);
  rctx.strokeStyle = `rgba(255, 246, 196, ${alpha.toFixed(2)})`;
  rctx.lineWidth = 3;
  rctx.beginPath();
  rctx.arc(-4, 0, 14 + t * 5, -1.15 + t * 0.4, 1.15 - t * 0.15);
  rctx.stroke();
  rctx.strokeStyle = `rgba(78, 222, 163, ${(alpha * 0.85).toFixed(2)})`;
  rctx.lineWidth = 1.5;
  rctx.beginPath();
  rctx.arc(-2, 0, 17 + t * 5, -0.95 + t * 0.3, 0.95 - t * 0.1);
  rctx.stroke();
  rctx.restore();
}

function drawSpriteResizeGizmo(rctx, rect, activeCorner) {
  if (!rect) return;
  const { sx, sy, dw, dh } = rect;
  rctx.save();
  rctx.strokeStyle = 'rgba(78, 222, 163, 0.55)';
  rctx.lineWidth = 1;
  rctx.setLineDash([3, 2]);
  rctx.strokeRect(sx - 1.5, sy - 1.5, dw + 3, dh + 3);
  rctx.setLineDash([]);

  const corners = [
    { id: 'nw', x: sx - 2, y: sy - 2 },
    { id: 'ne', x: sx + dw + 2, y: sy - 2 },
    { id: 'sw', x: sx - 2, y: sy + dh + 2 },
    { id: 'se', x: sx + dw + 2, y: sy + dh + 2 },
  ];
  for (const c of corners) {
    const hot = activeCorner === c.id;
    rctx.fillStyle = hot ? '#ffb95f' : '#4edea3';
    rctx.fillRect(Math.round(c.x) - 2, Math.round(c.y) - 2, 5, 5);
    rctx.strokeStyle = '#0d1016';
    rctx.strokeRect(Math.round(c.x) - 2.5, Math.round(c.y) - 2.5, 6, 6);
  }
  rctx.restore();
}

function stepReadabilitySimulation(rawDt) {
  const r = state.readability;
  if (r.toastTimer > 0) {
    r.toastTimer = Math.max(0, r.toastTimer - rawDt);
    if (r.toastTimer === 0) $('readability-toast')?.classList.add('hidden');
  }

  const dt = rawDt * (r.timeScale || 1);
  r.time += dt;
  if (r.hitTimer > 0) r.hitTimer = Math.max(0, r.hitTimer - dt);
  if (r.shakeTimer > 0) r.shakeTimer = Math.max(0, r.shakeTimer - dt);
  if (r.dropThroughTimer > 0) r.dropThroughTimer = Math.max(0, r.dropThroughTimer - dt);
  if (r.dashTimer > 0) r.dashTimer = Math.max(0, r.dashTimer - dt);
  if (r.dashCooldown > 0) r.dashCooldown = Math.max(0, r.dashCooldown - dt);
  if (r.attackTimer > 0) r.attackTimer = Math.max(0, r.attackTimer - dt);

  // Fade dash ghost afterimages
  for (let i = r.afterimages.length - 1; i >= 0; i--) {
    r.afterimages[i].life -= dt;
    if (r.afterimages[i].life <= 0) r.afterimages.splice(i, 1);
  }
  if (r.dashTimer > 0 && r.afterimages.length < 6 && Math.random() < 0.65) {
    r.afterimages.push({
      x: r.playerX,
      y: r.playerY - r.hopZ,
      facing: r.facing,
      life: 0.18,
      maxLife: 0.18,
    });
  }

  // Advance Sprite Sheet playback inside Vista Juego independently of main canvas
  if (state.mode === 'sheet' && state.frames.length > 1) {
    const fps = parseInt($('sel-fps')?.value, 10) || state.cfg.anim_fps || 8;
    const moving = Math.hypot(r.vx, r.vy) > 6 || r.patrol || !!state.animTimer;
    if (moving || r.playable) {
      r.animAccum += dt;
      const step = 1 / Math.max(2, fps);
      if (r.animAccum >= step) {
        r.animAccum %= step;
        r.sheetFrameIdx = (r.sheetFrameIdx + 1) % state.frames.length;
      }
    } else {
      r.sheetFrameIdx = state.animIdx % state.frames.length;
    }
  }

  // Pause physics while user is manually dragging or scaling the sprite on the canvas
  if (r.spriteDragMode) {
    r.vx = 0;
    r.vy = 0;
  } else if (r.gameMode === 'topdown') {
    // ---- 8-DIRECTIONAL TOP-DOWN RPG MODE ----
    const moveSpeed = r.dashTimer > 0 ? 185 : 86;
    if (r.playable) {
      let ix = (r.keys.right ? 1 : 0) - (r.keys.left ? 1 : 0);
      let iy = (r.keys.down ? 1 : 0) - (r.keys.up ? 1 : 0);
      if (r.keys.dash && r.dashCooldown <= 0) triggerReadabilityDash();
      if (r.dashTimer <= 0) {
        if (ix !== 0 || iy !== 0) {
          const len = Math.hypot(ix, iy) || 1;
          ix /= len; iy /= len;
          r.vx += (ix * moveSpeed - r.vx) * Math.min(1, dt * 15);
          r.vy += (iy * moveSpeed - r.vy) * Math.min(1, dt * 15);
          if (Math.abs(ix) > 0.05) r.facing = ix > 0 ? 1 : -1;
        } else {
          r.vx *= Math.pow(0.0005, dt);
          r.vy *= Math.pow(0.0005, dt);
          if (Math.abs(r.vx) < 1) r.vx = 0;
          if (Math.abs(r.vy) < 1) r.vy = 0;
        }
      }
      if (r.keys.jump && !r.jumpHeldPrev && r.hopZ <= 0.1) {
        r.hopVz = 112;
        spawnDustBurst(r.playerX, r.playerY, 5);
      }
    } else if (r.patrol) {
      const ang = r.time * 0.9;
      r.vx = Math.cos(ang) * 56;
      r.vy = Math.sin(ang * 1.4) * 34;
      r.facing = r.vx >= 0 ? 1 : -1;
    } else {
      r.vx *= Math.pow(0.0005, dt);
      r.vy *= Math.pow(0.0005, dt);
      if (Math.abs(r.vx) < 0.5) r.vx = 0;
      if (Math.abs(r.vy) < 0.5) r.vy = 0;
    }
    r.jumpHeldPrev = !!r.keys.jump;

    // RPG Hop elevation
    if (r.hopZ > 0 || r.hopVz > 0) {
      r.hopZ += r.hopVz * dt;
      r.hopVz -= 360 * dt;
      if (r.hopZ <= 0) {
        r.hopZ = 0;
        r.hopVz = 0;
        spawnDustBurst(r.playerX, r.playerY, 4);
      }
    }
    r.grounded = r.hopZ <= 0.1;
    r.crouching = false;

    if (r.playable || r.patrol) {
      r.cameraX += r.vx * dt;
      r.cameraY += r.vy * dt;
      const targetX = GAME_W / 2 + Math.max(-18, Math.min(18, r.vx * 0.22));
      const targetY = GAME_H * 0.56 + Math.max(-14, Math.min(14, r.vy * 0.2));
      r.playerX += (targetX - r.playerX) * Math.min(1, dt * 5);
      r.playerY += (targetY - r.playerY) * Math.min(1, dt * 5);
    } else {
      r.playerX = Math.max(22, Math.min(GAME_W - 22, r.playerX + r.vx * dt));
      r.playerY = Math.max(36, Math.min(GAME_H - 14, r.playerY + r.vy * dt));
    }
  } else {
    // ---- 2D PLATFORMER MODE (Full WASD + Double Jump + Drop-Through + Crouch + Dash) ----
    const moveSpeed = r.dashTimer > 0 ? 195 : (r.crouching ? 34 : 80);
    const gravity = 345;
    const jumpVel = -148;
    const jumpPressed = !!(r.keys.jump || r.keys.up);
    const jumpJustPressed = jumpPressed && !r.jumpHeldPrev;
    r.jumpHeldPrev = jumpPressed;

    if (r.grounded) {
      r.coyoteTimer = 0.11;
      r.jumpsLeft = 2;
    } else {
      r.coyoteTimer = Math.max(0, r.coyoteTimer - dt);
    }

    r.crouching = false;
    if (r.playable) {
      if (r.keys.dash && r.dashCooldown <= 0) triggerReadabilityDash();
      let dir = (r.keys.right ? 1 : 0) - (r.keys.left ? 1 : 0);

      // S / Down: drop through one-way platforms, fast-fall, or crouch
      if (r.keys.down) {
        if (r.grounded && r.playerY < GAME_GROUND_Y - 1) {
          r.dropThroughTimer = 0.24;
          r.playerY += 2;
          r.grounded = false;
          r.vy = 28;
        } else if (r.grounded) {
          r.crouching = true;
        } else {
          r.vy += gravity * 0.95 * dt; // fast-fall
        }
      }

      if (r.dashTimer <= 0) {
        if (dir !== 0) {
          if (r.grounded && dir !== r.facing && Math.abs(r.vx) > 40) {
            spawnDustBurst(r.playerX, r.playerY, 3);
          }
          r.vx += (dir * moveSpeed - r.vx) * Math.min(1, dt * 15);
          r.facing = dir;
        } else {
          r.vx *= Math.pow(0.0008, dt);
          if (Math.abs(r.vx) < 1) r.vx = 0;
        }
      }

      if (jumpJustPressed) {
        if (r.coyoteTimer > 0) {
          r.vy = jumpVel;
          r.grounded = false;
          r.coyoteTimer = 0;
          r.jumpsLeft = 1;
          spawnDustBurst(r.playerX, r.playerY, 6);
        } else if (r.jumpsLeft > 0) {
          r.vy = jumpVel * 0.92;
          r.jumpsLeft -= 1;
          spawnDustBurst(r.playerX, r.playerY, 6, '170, 235, 255');
        }
      }
      // Variable jump height: releasing jump early softens apex cleanly
      if (!jumpPressed && r.vy < -55) {
        r.vy *= Math.pow(0.08, dt);
      }
    } else if (r.patrol) {
      r.vx += (r.patrolDir * 52 - r.vx) * Math.min(1, dt * 8);
      r.facing = r.patrolDir;
      r.patrolJumpCd -= dt;
      if (r.patrolJumpCd <= 0 && r.grounded) {
        r.vy = jumpVel * 0.92;
        r.grounded = false;
        r.patrolJumpCd = 1.9 + Math.random() * 1.8;
        spawnDustBurst(r.playerX, r.playerY, 5);
      }
    } else {
      r.vx *= Math.pow(0.0005, dt);
      if (Math.abs(r.vx) < 0.5) r.vx = 0;
    }

    const prevY = r.playerY;
    if (r.dashTimer <= 0) {
      r.vy += gravity * dt;
    }
    r.playerY += r.vy * dt;

    // World camera scroll vs screen-space movement
    if (r.patrol || r.playable) {
      r.cameraX += r.vx * dt;
      const targetScreenX = GAME_W / 2 + r.facing * (Math.abs(r.vx) > 8 ? 14 : 0);
      r.playerX += (targetScreenX - r.playerX) * Math.min(1, dt * 5);
    } else {
      r.playerX = Math.max(20, Math.min(GAME_W - 20, r.playerX + r.vx * dt));
    }

    // One-way platform collision check (when falling & not dropping through with S)
    let landed = false;
    if (r.vy >= 0 && r.dropThroughTimer <= 0 && state.mode !== 'background') {
      const pOff = ((Math.floor(r.cameraX) % GAME_W) + GAME_W) % GAME_W;
      for (const plat of GAME_PLATFORMS) {
        for (const rep of [-GAME_W, 0, GAME_W]) {
          const px = plat.x - pOff + rep;
          if (r.playerX >= px - 4 && r.playerX <= px + plat.w + 4 && prevY <= plat.y + 3 && r.playerY >= plat.y) {
            r.playerY = plat.y;
            if (!r.grounded && r.vy > 45) spawnDustBurst(r.playerX, r.playerY, 4);
            r.vy = 0;
            r.grounded = true;
            landed = true;
            break;
          }
        }
        if (landed) break;
      }
    }

    // Main ground collision
    if (!landed) {
      if (r.playerY >= GAME_GROUND_Y) {
        if (!r.grounded && r.vy > 45) spawnDustBurst(r.playerX, GAME_GROUND_Y, 5);
        r.playerY = GAME_GROUND_Y;
        r.vy = 0;
        r.grounded = true;
      } else {
        r.grounded = false;
      }
    }
  }

  // Dust & spark particles + floating damage numbers
  for (let i = r.particles.length - 1; i >= 0; i--) {
    const p = r.particles[i];
    p.x += p.vx * dt;
    p.y += p.vy * dt;
    p.vy += (r.gameMode === 'topdown' ? 18 : 60) * dt;
    p.life -= dt;
    if (p.life <= 0) r.particles.splice(i, 1);
  }
  for (let i = r.dmgPopups.length - 1; i >= 0; i--) {
    const d = r.dmgPopups[i];
    d.y += d.vy * dt;
    d.vy *= 0.94;
    d.life -= dt;
    if (d.life <= 0) r.dmgPopups.splice(i, 1);
  }
}

function renderReadabilityPreview() {
  const rCanvas = $('readability-canvas');
  if (!rCanvas) return;
  const r = state.readability;
  const rctx = rCanvas.getContext('2d', { willReadFrequently: true });
  const w = rCanvas.width;
  const h = rCanvas.height;
  rctx.imageSmoothingEnabled = false;

  const hasSprite = !!(state.rgba && state.imgW > 0 && state.imgH > 0);
  const shakeX = r.shakeTimer > 0 ? Math.round((Math.random() - 0.5) * 5) : 0;
  const shakeY = r.shakeTimer > 0 ? Math.round((Math.random() - 0.5) * 4) : 0;

  rctx.save();
  rctx.translate(shakeX, shakeY);

  // 1. Background / World Layer
  if (state.mode === 'background' && hasSprite) {
    // In Background mode, render the user's OWN landscape or parallax layers as the playable world!
    const usePlx = state.parallax.enabled && state.parallax.layers.length > 0;
    if (usePlx) {
      for (const layer of state.parallax.layers) {
        const shift = ((r.cameraX * layer.speed) % w + w) % w;
        const sx = Math.round(shift);
        rctx.drawImage(layer.canvas, -sx, 0, w, h);
        rctx.drawImage(layer.canvas, w - sx, 0, w, h);
      }
    } else {
      if (readSpriteCanvas.width !== state.imgW || readSpriteCanvas.height !== state.imgH) {
        readSpriteCanvas.width = state.imgW;
        readSpriteCanvas.height = state.imgH;
      }
      readSpriteCtx.putImageData(new ImageData(getCanvasDisplayBuffer(), state.imgW, state.imgH), 0, 0);
      const shift = ((r.cameraX * 0.55) % w + w) % w;
      const sx = Math.round(shift);
      rctx.drawImage(readSpriteCanvas, -sx, 0, w, h);
      rctx.drawImage(readSpriteCanvas, w - sx, 0, w, h);
    }
    // Subtle ground track & procedural test adventurer running across user's background (scalable & draggable!)
    const demoScale = getEffectiveReadabilityScale() / 2;
    const demoW = Math.round(16 * demoScale);
    const demoH = Math.round(22 * demoScale);
    r.spriteRect = {
      sx: Math.round(r.playerX - demoW / 2),
      sy: Math.round(r.playerY - r.hopZ - demoH),
      dw: demoW,
      dh: demoH,
      scale: getEffectiveReadabilityScale(),
      baseW: 16,
      baseH: 22,
      cx: r.playerX,
      cy: r.playerY - r.hopZ - demoH / 2,
    };
    rctx.fillStyle = 'rgba(0, 0, 0, 0.28)';
    rctx.beginPath();
    rctx.ellipse(Math.round(r.playerX), Math.round(r.playerY) + 1, Math.max(5, Math.round(7 * demoScale)), Math.max(2, Math.round(2.5 * demoScale)), 0, 0, Math.PI * 2);
    rctx.fill();
    rctx.save();
    rctx.translate(Math.round(r.playerX), Math.round(r.playerY - r.hopZ));
    rctx.scale(demoScale * (r.crouching ? 1.12 : 1), demoScale * (r.crouching ? 0.84 : 1));
    drawProceduralHero(rctx, 0, 0, r.facing, r.time, Math.hypot(r.vx, r.gameMode === 'topdown' ? r.vy : 0) > 6 || r.patrol, r.grounded);
    rctx.restore();
    if ((r.hoverSprite || r.hoverCorner || r.spriteDragMode) && r.inspect !== 'light') {
      drawSpriteResizeGizmo(rctx, r.spriteRect, r.hoverCorner);
    }
  } else {
    // Sprite / Sprite Sheet / Empty Canvas: Platformer OR Top-Down RPG biome!
    if (r.gameMode === 'topdown') {
      drawTopDownWorld(rctx, r.scene || 'day', r.time, r.cameraX, r.cameraY);
    } else {
      drawBiomeWorld(rctx, r.scene || 'day', r.time, r.cameraX);
    }

    if (hasSprite) {
      // Choose live RGBA source (current frame in Sheet playback or active composited canvas)
      let activeRgba = getCanvasDisplayBuffer();
      let sw = state.imgW;
      let sh = state.imgH;
      if (state.mode === 'sheet' && state.frames.length > 0) {
        const f = state.frames[r.sheetFrameIdx % state.frames.length];
        if (f && f.rgba && f.w > 0 && f.h > 0) {
          activeRgba = (r.sheetFrameIdx % state.frames.length === state.animIdx) ? getCanvasDisplayBuffer() : f.rgba;
          sw = f.w;
          sh = f.h;
        }
      }

      // Compute / refresh tight opaque bounding box & luminance metrics
      if (r.metricsRef !== activeRgba || r.contrastThrottle <= 0) {
        const m = computeSpriteMetrics(activeRgba, sw, sh);
        r.opaqueBounds = m.bounds;
        r.spriteAvgLum = m.avgLum;
        r.metricsRef = activeRgba;
      }

      const scale = getEffectiveReadabilityScale();
      const crouchX = r.crouching ? 1.12 : 1;
      const crouchY = r.crouching ? 0.84 : 1;
      const dw = Math.max(4, Math.round(sw * scale * crouchX));
      const dh = Math.max(4, Math.round(sh * scale * crouchY));
      const speedMag = Math.hypot(r.vx, r.gameMode === 'topdown' ? r.vy : 0);
      const bob = (r.grounded && speedMag < 4 && state.mode === 'single' && !r.crouching)
        ? Math.round(Math.sin(r.time * 3.2) * 0.6)
        : (r.grounded && speedMag >= 4 && state.mode === 'single' && !r.crouching)
          ? -Math.round(Math.abs(Math.sin(r.time * 13)) * 2)
          : 0;

      // Ground anchor aligned accurately to opaque feet
      const footOffsetPx = r.opaqueBounds ? (sh - 1 - r.opaqueBounds.maxY) * scale * crouchY : 0;
      const sx = Math.round(r.playerX - dw / 2);
      const sy = Math.round(r.playerY - r.hopZ - dh + footOffsetPx + bob);
      r.spriteRect = { sx, sy, dw, dh, scale, baseW: sw, baseH: sh, cx: r.playerX, cy: sy + dh / 2 };

      // Sample biome background luminance behind the sprite BEFORE drawing sprite (for live Contrast Ratio!)
      r.contrastThrottle -= 1;
      if (r.contrastThrottle <= 0) {
        r.contrastThrottle = 12;
        const bx = Math.max(0, Math.min(w - 4, sx));
        const by = Math.max(0, Math.min(h - 4, sy));
        const bw = Math.max(4, Math.min(w - bx, dw));
        const bh = Math.max(4, Math.min(h - by, dh));
        try {
          const bgImg = rctx.getImageData(bx, by, bw, bh).data;
          let bgLum = 0;
          let bgN = 0;
          for (let i = 0; i < bgImg.length; i += 16) {
            bgLum += 0.2126 * (bgImg[i] / 255) + 0.7152 * (bgImg[i + 1] / 255) + 0.0722 * (bgImg[i + 2] / 255);
            bgN++;
          }
          const avgBg = bgN > 0 ? bgLum / bgN : 0.2;
          const l1 = Math.max(r.spriteAvgLum, avgBg);
          const l2 = Math.min(r.spriteAvgLum, avgBg);
          const ratio = (l1 + 0.05) / (l2 + 0.05);
          const contrastEl = $('lbl-readability-contrast');
          if (contrastEl) {
            const rating = ratio >= 3.8 ? 'Alto' : ratio >= 2.2 ? 'Medio' : 'Bajo';
            contrastEl.textContent = `Contraste ${ratio.toFixed(1)}:1 • ${rating}`;
            contrastEl.className = ratio >= 3.8
              ? 'text-primary font-semibold shrink-0'
              : ratio >= 2.2
                ? 'text-secondary font-semibold shrink-0'
                : 'text-error font-semibold shrink-0';
          }
          const boundsEl = $('lbl-readability-bounds');
          if (boundsEl) {
            const bTxt = r.opaqueBounds ? `Caja ${r.opaqueBounds.w}×${r.opaqueBounds.h}` : `${sw}×${sh}`;
            const scTxt = Number.isInteger(scale) ? `${scale}×` : `${scale.toFixed(1)}×`;
            boundsEl.textContent = `${bTxt} • ${scTxt}`;
          }
        } catch (_) {}
      }

      // Soft contact shadow on ground/platform (shrinks as character jumps higher!)
      const airHeight = r.gameMode === 'topdown' ? r.hopZ : Math.max(0, GAME_GROUND_Y - r.playerY);
      const shadowScale = Math.max(0.35, 1 - airHeight / 95);
      const shadowW = Math.max(6, Math.round((r.opaqueBounds ? r.opaqueBounds.w * scale : dw * 0.6) * 0.42 * shadowScale));
      rctx.fillStyle = 'rgba(0, 0, 0, 0.34)';
      rctx.beginPath();
      rctx.ellipse(Math.round(r.playerX), Math.round(r.playerY) + 1, shadowW, Math.max(2, Math.round(3 * shadowScale)), 0, 0, Math.PI * 2);
      rctx.fill();

      // Prepare sprite bitmap (Normal, Silhouette, or Hit-Flash white/red)
      let drawSource = readSpriteCanvas;
      if (r.inspect === 'silhouette') {
        if (!silBuf || silBuf.length !== activeRgba.length) silBuf = new Uint8ClampedArray(activeRgba.length);
        const isDarkBg = r.scene === 'dungeon' || r.scene === 'forest';
        const col = isDarkBg ? 244 : 14;
        for (let i = 0; i < activeRgba.length; i += 4) {
          if (activeRgba[i + 3] > 0) {
            silBuf[i] = col; silBuf[i + 1] = col; silBuf[i + 2] = col; silBuf[i + 3] = 255;
          } else {
            silBuf[i + 3] = 0;
          }
        }
        if (silCanvas.width !== sw || silCanvas.height !== sh) { silCanvas.width = sw; silCanvas.height = sh; }
        silCtx.putImageData(new ImageData(silBuf, sw, sh), 0, 0);
        drawSource = silCanvas;
      } else if (r.hitTimer > 0 && Math.floor(r.hitTimer * 28) % 2 === 0) {
        if (!readFlashBuf || readFlashBuf.length !== activeRgba.length) readFlashBuf = new Uint8ClampedArray(activeRgba.length);
        for (let i = 0; i < activeRgba.length; i += 4) {
          if (activeRgba[i + 3] > 0) {
            readFlashBuf[i] = 255; readFlashBuf[i + 1] = 232; readFlashBuf[i + 2] = 228; readFlashBuf[i + 3] = 255;
          } else {
            readFlashBuf[i + 3] = 0;
          }
        }
        if (readFlashCanvas.width !== sw || readFlashCanvas.height !== sh) { readFlashCanvas.width = sw; readFlashCanvas.height = sh; }
        readFlashCtx.putImageData(new ImageData(readFlashBuf, sw, sh), 0, 0);
        drawSource = readFlashCanvas;
      } else {
        if (readSpriteCanvas.width !== sw || readSpriteCanvas.height !== sh) { readSpriteCanvas.width = sw; readSpriteCanvas.height = sh; }
        readSpriteCtx.putImageData(new ImageData(activeRgba, sw, sh), 0, 0);
        drawSource = readSpriteCanvas;
      }

      // Draw crisp ghost afterimages during Dash!
      for (const g of r.afterimages) {
        const ga = Math.max(0, (g.life / g.maxLife) * 0.36);
        rctx.save();
        rctx.globalAlpha = ga;
        const gsx = Math.round(g.x - dw / 2);
        const gsy = Math.round(g.y - dh + footOffsetPx);
        if (g.facing < 0) {
          rctx.translate(Math.round(g.x * 2), 0);
          rctx.scale(-1, 1);
        }
        rctx.drawImage(drawSource, gsx, gsy, dw, dh);
        rctx.restore();
      }

      rctx.save();
      if (r.facing < 0) {
        rctx.translate(Math.round(r.playerX * 2), 0);
        rctx.scale(-1, 1);
      }
      rctx.drawImage(drawSource, sx, sy, dw, dh);
      rctx.restore();

      // Interactive hover/drag corner resize gizmo on the sprite!
      if ((r.hoverSprite || r.hoverCorner || r.spriteDragMode) && r.inspect !== 'light') {
        drawSpriteResizeGizmo(rctx, r.spriteRect, r.hoverCorner);
      }

      // Hitbox + Pivot + Unity PPU Ruler overlay
      if (r.showHitbox) {
        drawHitboxAndPivotOverlay(rctx, sx, sy, dw, dh, scale, r.opaqueBounds);
      }
    } else {
      // Empty canvas: still show playable demo adventurer scaled dynamically!
      const demoScale = getEffectiveReadabilityScale() / 2;
      const demoW = Math.round(16 * demoScale);
      const demoH = Math.round(22 * demoScale);
      r.spriteRect = {
        sx: Math.round(r.playerX - demoW / 2),
        sy: Math.round(r.playerY - r.hopZ - demoH),
        dw: demoW,
        dh: demoH,
        scale: getEffectiveReadabilityScale(),
        baseW: 16,
        baseH: 22,
        cx: r.playerX,
        cy: r.playerY - r.hopZ - demoH / 2,
      };
      rctx.fillStyle = 'rgba(0, 0, 0, 0.30)';
      rctx.beginPath();
      rctx.ellipse(Math.round(r.playerX), Math.round(r.playerY) + 1, Math.max(5, Math.round(7 * demoScale)), Math.max(2, Math.round(2.5 * demoScale)), 0, 0, Math.PI * 2);
      rctx.fill();
      rctx.save();
      rctx.translate(Math.round(r.playerX), Math.round(r.playerY - r.hopZ));
      rctx.scale(demoScale * (r.crouching ? 1.12 : 1), demoScale * (r.crouching ? 0.84 : 1));
      drawProceduralHero(rctx, 0, 0, r.facing, r.time, Math.hypot(r.vx, r.gameMode === 'topdown' ? r.vy : 0) > 6 || r.patrol, r.grounded);
      rctx.restore();

      if ((r.hoverSprite || r.hoverCorner || r.spriteDragMode) && r.inspect !== 'light') {
        drawSpriteResizeGizmo(rctx, r.spriteRect, r.hoverCorner);
      }

      rctx.fillStyle = 'rgba(10, 12, 18, 0.72)';
      rctx.fillRect(62, 10, 196, 15);
      rctx.fillStyle = '#e3e2e7';
      rctx.font = '8px monospace';
      rctx.textAlign = 'center';
      rctx.fillText('DEMO ACTIVA • Usa WASD o abre tu sprite', w / 2, 20);
      rctx.textAlign = 'left';
      if ($('lbl-readability-bounds')) $('lbl-readability-bounds').textContent = `Demo • ${getEffectiveReadabilityScale().toFixed(1)}×`;
      if ($('lbl-readability-contrast')) {
        $('lbl-readability-contrast').textContent = 'Listo para sprite';
        $('lbl-readability-contrast').className = 'text-outline font-semibold shrink-0';
      }
    }
  }

  // 1.5 Pixel Slash Attack VFX
  drawSlashArcVfx(rctx, r);

  // 2. Dust / Spark Particles & Floating Damage Numbers
  for (const p of r.particles) {
    const a = Math.max(0, Math.min(1, p.life / p.maxLife));
    rctx.fillStyle = `rgba(${p.color || '245, 242, 232'}, ${(a * 0.82).toFixed(2)})`;
    rctx.fillRect(Math.round(p.x), Math.round(p.y), p.size, p.size);
  }
  for (const d of r.dmgPopups) {
    rctx.save();
    rctx.font = 'bold 10px monospace';
    rctx.textAlign = 'center';
    rctx.fillStyle = '#120c14';
    rctx.fillText(d.text, Math.round(d.x) + 1, Math.round(d.y) + 1);
    rctx.fillStyle = '#ff6b6b';
    rctx.fillText(d.text, Math.round(d.x), Math.round(d.y));
    rctx.restore();
  }

  // 3. Dynamic 2D Torch / Point Light Inspection Mode
  if (r.inspect === 'light') {
    const lx = r.lightHovering ? r.lightX : (GAME_W / 2 + Math.cos(r.time * 1.4) * 68);
    const ly = r.lightHovering ? r.lightY : (GAME_H * 0.42 + Math.sin(r.time * 2.0) * 24);
    const grad = rctx.createRadialGradient(lx, ly, 12, lx, ly, 125);
    grad.addColorStop(0, 'rgba(255, 232, 175, 0.06)');
    grad.addColorStop(0.45, 'rgba(18, 20, 32, 0.42)');
    grad.addColorStop(1, 'rgba(6, 8, 14, 0.88)');
    rctx.fillStyle = grad;
    rctx.fillRect(-8, -8, w + 16, h + 16);
    // Tiny warm lantern cursor marker
    rctx.fillStyle = '#ffe599';
    rctx.fillRect(Math.round(lx) - 1, Math.round(ly) - 1, 3, 3);
  }

  // 4. Perceptual Grayscale Value Check (Rec.709 Luminance across the ENTIRE game viewport!)
  if (r.inspect === 'values') {
    const frame = rctx.getImageData(0, 0, w, h);
    const d = frame.data;
    for (let i = 0; i < d.length; i += 4) {
      const y = (0.2126 * d[i] + 0.7152 * d[i + 1] + 0.0722 * d[i + 2]) | 0;
      d[i] = y; d[i + 1] = y; d[i + 2] = y;
    }
    rctx.putImageData(frame, 0, 0);
  }

  // 5. Optional In-Game HUD Overlay
  if (r.showHud) {
    drawPixelHudOverlay(rctx, r);
  }

  rctx.restore();
}

function startReadabilityLoop() {
  const r = state.readability;
  if (r.rafId) return;
  r.lastTs = performance.now();
  const tick = (ts) => {
    if (!state.readability.open || state.view !== 'editor') {
      state.readability.rafId = null;
      return;
    }
    const dt = Math.min(0.05, Math.max(0.001, (ts - state.readability.lastTs) / 1000));
    state.readability.lastTs = ts;
    stepReadabilitySimulation(dt);
    renderReadabilityPreview();
    state.readability.rafId = requestAnimationFrame(tick);
  };
  r.rafId = requestAnimationFrame(tick);
}

function clearReadabilityKeys() {
  const k = state.readability.keys;
  k.left = false;
  k.right = false;
  k.up = false;
  k.down = false;
  k.jump = false;
  k.dash = false;
  k.attack = false;
  k.hit = false;
  syncWasdKeycapUi();
}

function stopReadabilityLoop() {
  const r = state.readability;
  if (r.rafId) {
    cancelAnimationFrame(r.rafId);
    r.rafId = null;
  }
  clearReadabilityKeys();
}

// ---------------------------------------------------------------------------
// Multi-Layer Engine & Pixel Editing Operations (with Layer-Aware Undo/Redo)
// ---------------------------------------------------------------------------
function cloneLayerEntry(l) {
  return {
    name: l.name,
    visible: l.visible !== false,
    opacity: l.opacity ?? 100,
    rgba: new Uint8ClampedArray(l.rgba),
  };
}

function resetLayersFromRgba(rgba, name = 'Base') {
  if (!rgba) {
    state.layers = [];
    state.activeLayerIdx = 0;
    renderLayersList();
    return;
  }
  state.layers = [{ name, visible: true, opacity: 100, rgba: new Uint8ClampedArray(rgba) }];
  state.activeLayerIdx = 0;
  state.rgba = new Uint8ClampedArray(rgba);
  renderLayersList();
}

function getActiveLayerRgba() {
  if (state.mode === 'sheet') return state.rgba;
  if (!state.layers.length && state.rgba) {
    state.layers = [{ name: 'Base', visible: true, opacity: 100, rgba: new Uint8ClampedArray(state.rgba) }];
    state.activeLayerIdx = 0;
  }
  state.activeLayerIdx = Math.max(0, Math.min(state.layers.length - 1, state.activeLayerIdx));
  return state.layers[state.activeLayerIdx]?.rgba || state.rgba;
}

function compositeLayersToCanvas() {
  if (state.mode === 'sheet' || !state.layers.length || state.imgW === 0 || state.imgH === 0) {
    syncActiveFrameFromCanvas();
    return;
  }
  const len = state.imgW * state.imgH * 4;
  if (!state.rgba || state.rgba.length !== len) {
    state.rgba = new Uint8ClampedArray(len);
  }
  if (state.layers.length === 1 && state.layers[0].visible && state.layers[0].opacity === 100) {
    state.rgba.set(state.layers[0].rgba);
    return;
  }
  const out = state.rgba;
  out.fill(0);
  for (const layer of state.layers) {
    if (!layer.visible || layer.opacity <= 0) continue;
    const src = layer.rgba;
    const lOp = Math.min(100, Math.max(0, layer.opacity)) / 100;
    for (let i = 0; i < len; i += 4) {
      const sa = (src[i + 3] / 255) * lOp;
      if (sa <= 0) continue;
      const da = out[i + 3] / 255;
      const oa = sa + da * (1 - sa);
      if (oa <= 0) continue;
      const invOa = 1 / oa;
      out[i] = Math.round((src[i] * sa + out[i] * da * (1 - sa)) * invOa);
      out[i + 1] = Math.round((src[i + 1] * sa + out[i + 1] * da * (1 - sa)) * invOa);
      out[i + 2] = Math.round((src[i + 2] * sa + out[i + 2] * da * (1 - sa)) * invOa);
      out[i + 3] = Math.round(oa * 255);
    }
  }
}

function renderLayersList() {
  const box = $('layers-list');
  if (!box) return;
  box.innerHTML = '';
  if ($('lbl-layer-count')) $('lbl-layer-count').textContent = String(state.layers.length);
  const activeLayer = state.layers[state.activeLayerIdx];
  if (activeLayer && $('rng-layer-opacity')) {
    $('rng-layer-opacity').value = String(activeLayer.opacity ?? 100);
    $('val-layer-opacity').textContent = `${activeLayer.opacity ?? 100}%`;
  }

  // Mostrar de arriba hacia abajo (capa superior primero, Base al fondo)
  for (let i = state.layers.length - 1; i >= 0; i--) {
    const layer = state.layers[i];
    const isActive = i === state.activeLayerIdx;
    const row = document.createElement('div');
    row.className = `flex items-center justify-between gap-1 px-1.5 py-1 rounded border text-[11px] cursor-pointer ${
      isActive ? 'bg-surface-container-high border-primary text-on-surface' : 'bg-surface-container-lowest border-outline-variant text-on-surface-variant'
    }`;

    const eyeBtn = document.createElement('button');
    eyeBtn.type = 'button';
    eyeBtn.textContent = layer.visible ? '●' : '○';
    eyeBtn.title = layer.visible ? 'Ocultar capa' : 'Mostrar capa';
    eyeBtn.className = `w-4 text-center font-mono text-[10px] ${layer.visible ? 'text-primary' : 'text-outline'}`;
    eyeBtn.onclick = (ev) => {
      ev.stopPropagation();
      pushUndo();
      layer.visible = !layer.visible;
      compositeLayersToCanvas();
      renderLayersList();
      scheduleLightingRefresh(20);
      redraw();
    };

    const nameSpan = document.createElement('span');
    nameSpan.className = 'flex-1 truncate font-mono text-[11px]';
    nameSpan.textContent = layer.name;
    nameSpan.title = 'Doble clic para renombrar capa';
    nameSpan.ondblclick = (ev) => {
      ev.stopPropagation();
      const next = prompt('Nombre de la capa:', layer.name);
      if (next && next.trim()) {
        layer.name = next.trim();
        renderLayersList();
      }
    };

    const opSpan = document.createElement('span');
    opSpan.className = 'font-mono text-[10px] text-outline shrink-0';
    opSpan.textContent = `${layer.opacity}%`;

    row.onclick = () => {
      state.activeLayerIdx = i;
      renderLayersList();
    };
    row.append(eyeBtn, nameSpan, opSpan);
    box.appendChild(row);
  }
}

function captureUndoSnapshot() {
  if (state.mode === 'sheet' || !state.layers.length) {
    return { mode: 'flat', rgba: new Uint8ClampedArray(state.rgba) };
  }
  return {
    mode: 'layers',
    activeLayerIdx: state.activeLayerIdx,
    layers: state.layers.map(cloneLayerEntry),
  };
}

function restoreUndoSnapshot(snap) {
  if (!snap) return;
  if (snap.mode === 'layers') {
    state.layers = snap.layers.map(cloneLayerEntry);
    state.activeLayerIdx = Math.max(0, Math.min(state.layers.length - 1, snap.activeLayerIdx || 0));
    compositeLayersToCanvas();
    renderLayersList();
  } else if (snap.mode === 'sheet_frames') {
    state.frames = snap.frames.map((f) => ({ w: f.w, h: f.h, rgba: new Uint8ClampedArray(f.rgba) }));
    state.animIdx = Math.max(0, Math.min(state.frames.length - 1, snap.animIdx || 0));
    if (state.frames[state.animIdx]) {
      state.imgW = state.frames[state.animIdx].w;
      state.imgH = state.frames[state.animIdx].h;
      state.rgba = new Uint8ClampedArray(state.frames[state.animIdx].rgba);
    }
  } else {
    state.rgba = new Uint8ClampedArray(snap.rgba);
    syncActiveFrameFromCanvas();
  }
  refreshSpritePaletteFromCanvas();
}

function pushUndo() {
  if (!state.rgba) return;
  state.undoStack.push(captureUndoSnapshot());
  const maxUndo = Number(state.prefs?.maxUndo) || 40;
  while (state.undoStack.length > maxUndo) state.undoStack.shift();
  state.redoStack = [];
}

function undo() {
  if (!state.undoStack.length) return;
  state.redoStack.push(captureUndoSnapshot());
  restoreUndoSnapshot(state.undoStack.pop());
  scheduleLightingRefresh(20);
  redraw();
}

function redo() {
  if (!state.redoStack.length) return;
  state.undoStack.push(captureUndoSnapshot());
  restoreUndoSnapshot(state.redoStack.pop());
  scheduleLightingRefresh(20);
  redraw();
}

function getSymmetryPoints(x, y) {
  const pts = [[x, y]];
  const mx = state.imgW - 1 - x;
  const my = state.imgH - 1 - y;
  if (state.mirrorX && mx !== x) pts.push([mx, y]);
  if (state.mirrorY && my !== y) pts.push([x, my]);
  if (state.mirrorX && state.mirrorY && (mx !== x || my !== y)) {
    if (!pts.some(([px, py]) => px === mx && py === my)) {
      pts.push([mx, my]);
    }
  }
  return pts;
}

function paintBrushAtSingle(buf, cx, cy, rgba) {
  const half = Math.floor(state.brushSize / 2);
  let changed = false;
  for (let dy = -half; dy < -half + state.brushSize; dy++) {
    for (let dx = -half; dx < -half + state.brushSize; dx++) {
      const x = cx + dx, y = cy + dy;
      if (x < 0 || x >= state.imgW || y < 0 || y >= state.imgH) continue;
      const idx = (y * state.imgW + x) * 4;
      if (
        buf[idx] !== rgba[0] ||
        buf[idx + 1] !== rgba[1] ||
        buf[idx + 2] !== rgba[2] ||
        buf[idx + 3] !== rgba[3]
      ) {
        buf[idx] = rgba[0];
        buf[idx + 1] = rgba[1];
        buf[idx + 2] = rgba[2];
        buf[idx + 3] = rgba[3];
        changed = true;
      }
    }
  }
  return changed;
}

function paintBrush(cx, cy, rgba) {
  const buf = getActiveLayerRgba();
  if (!buf) return false;
  let changed = false;
  for (const [px, py] of getSymmetryPoints(cx, cy)) {
    if (paintBrushAtSingle(buf, px, py, rgba)) changed = true;
  }
  if (changed) compositeLayersToCanvas();
  return changed;
}

function bresenhamPoints(x0, y0, x1, y1) {
  const pts = [];
  let dx = Math.abs(x1 - x0), dy = Math.abs(y1 - y0);
  let sx = x0 < x1 ? 1 : -1, sy = y0 < y1 ? 1 : -1;
  let err = dx - dy, cx = x0, cy = y0;
  while (true) {
    pts.push([cx, cy]);
    if (cx === x1 && cy === y1) break;
    const e2 = 2 * err;
    if (e2 > -dy) { err -= dy; cx += sx; }
    if (e2 < dx) { err += dx; cy += sy; }
  }
  return pts;
}

let strokeTrail = [];

function applyPixelPerfectStep(x, y, col) {
  const buf = getActiveLayerRgba();
  if (!buf) return false;
  const len = strokeTrail.length;
  if (len > 0) {
    const last = strokeTrail[len - 1];
    if (last.x === x && last.y === y) return false;
  }

  // Algoritmo Pixel-Perfect (anti L-jaggies): si A->B->C forma una esquina L de 90°, restaurar B
  if (len >= 2) {
    const a = strokeTrail[len - 2];
    const b = strokeTrail[len - 1];
    const ab4 = Math.abs(a.x - b.x) + Math.abs(a.y - b.y) === 1;
    const bc4 = Math.abs(b.x - x) + Math.abs(b.y - y) === 1;
    const acDiag = Math.abs(a.x - x) === 1 && Math.abs(a.y - y) === 1;
    if (ab4 && bc4 && acDiag) {
      for (const s of b.saved) {
        buf[s.idx] = s.r;
        buf[s.idx + 1] = s.g;
        buf[s.idx + 2] = s.b;
        buf[s.idx + 3] = s.a;
      }
      strokeTrail.pop();
    }
  }

  const saved = [];
  for (const [px, py] of getSymmetryPoints(x, y)) {
    if (px < 0 || px >= state.imgW || py < 0 || py >= state.imgH) continue;
    const idx = (py * state.imgW + px) * 4;
    saved.push({ idx, r: buf[idx], g: buf[idx + 1], b: buf[idx + 2], a: buf[idx + 3] });
    buf[idx] = col[0];
    buf[idx + 1] = col[1];
    buf[idx + 2] = col[2];
    buf[idx + 3] = col[3];
  }
  strokeTrail.push({ x, y, saved });
  compositeLayersToCanvas();
  return true;
}

function paintLine(x0, y0, x1, y1, rgba) {
  const pts = bresenhamPoints(x0, y0, x1, y1);
  let changed = false;
  if (state.pixelPerfect && state.brushSize === 1) {
    for (const [cx, cy] of pts) {
      if (applyPixelPerfectStep(cx, cy, rgba)) changed = true;
    }
    return changed;
  }
  const buf = getActiveLayerRgba();
  if (!buf) return false;
  for (const [cx, cy] of pts) {
    for (const [px, py] of getSymmetryPoints(cx, cy)) {
      if (paintBrushAtSingle(buf, px, py, rgba)) changed = true;
    }
  }
  if (changed) compositeLayersToCanvas();
  return changed;
}

function floodFillSingle(buf, sx, sy, rgba) {
  const startIdx = (sy * state.imgW + sx) * 4;
  const t = [buf[startIdx], buf[startIdx + 1], buf[startIdx + 2], buf[startIdx + 3]];
  if (t[0] === rgba[0] && t[1] === rgba[1] && t[2] === rgba[2] && t[3] === rgba[3]) return false;
  const visited = new Uint8Array(state.imgW * state.imgH);
  const q = [[sx, sy]];
  visited[sy * state.imgW + sx] = 1;
  while (q.length) {
    const [x, y] = q.pop();
    const idx = (y * state.imgW + x) * 4;
    buf[idx] = rgba[0]; buf[idx + 1] = rgba[1]; buf[idx + 2] = rgba[2]; buf[idx + 3] = rgba[3];
    for (const [nx, ny] of [[x - 1, y], [x + 1, y], [x, y - 1], [x, y + 1]]) {
      if (nx >= 0 && nx < state.imgW && ny >= 0 && ny < state.imgH) {
        const p = ny * state.imgW + nx;
        if (!visited[p]) {
          const i = p * 4;
          if (buf[i] === t[0] && buf[i + 1] === t[1] && buf[i + 2] === t[2] && buf[i + 3] === t[3]) {
            visited[p] = 1;
            q.push([nx, ny]);
          }
        }
      }
    }
  }
  return true;
}

function floodFill(sx, sy, rgba) {
  const buf = getActiveLayerRgba();
  if (!buf) return false;
  const seeds = getSymmetryPoints(sx, sy);
  let pushed = false;
  let anyChanged = false;
  for (const [px, py] of seeds) {
    const idx = (py * state.imgW + px) * 4;
    if (buf[idx] === rgba[0] && buf[idx + 1] === rgba[1] && buf[idx + 2] === rgba[2] && buf[idx + 3] === rgba[3]) {
      continue;
    }
    if (!pushed) {
      pushUndo();
      pushed = true;
    }
    if (floodFillSingle(buf, px, py, rgba)) anyChanged = true;
  }
  if (!anyChanged) return false;
  compositeLayersToCanvas();
  scheduleLightingRefresh(20);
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
  scheduleRedraw(true);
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
  strokeTrail = [];
  pushUndo();
  const col = erasingStroke ? [0, 0, 0, 0] : hexToRgba(state.primaryColor);
  const changed = (state.pixelPerfect && state.brushSize === 1)
    ? applyPixelPerfectStep(pt.x, pt.y, col)
    : paintBrush(pt.x, pt.y, col);
  if (changed) {
    redraw();
  }
  lastPt = pt;
});

canvas.addEventListener('pointermove', (e) => {
  if (draggingPan) {
    state.offsetX = draggingPan.ox + (e.clientX - draggingPan.sx);
    state.offsetY = draggingPan.oy + (e.clientY - draggingPan.sy);
    scheduleRedraw(true);
    return;
  }
  const litActive = state.lightingSim.view === 'lit';
  if (state.rgba && state.zoom > 0 && litActive) {
    const rect = canvas.getBoundingClientRect();
    state.lightingSim.lightX = (e.clientX - rect.left - state.offsetX) / state.zoom;
    state.lightingSim.lightY = (e.clientY - rect.top - state.offsetY) / state.zoom;
  }
  const pt = canvasToPixel(e);
  state.hoverPx = pt;
  $('lbl-cursor-pos').textContent = pt ? `Cursor: X:${pt.x} Y:${pt.y} • Pincel ${state.brushSize}px` : 'Atajos: H M B E I G • X Color • 1/2/3 Pincel';

  let pixelsChanged = litActive;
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
    if (changed) {
      syncActiveFrameFromCanvas();
      pixelsChanged = true;
    }
    lastPt = pt;
  }
  scheduleRedraw(!pixelsChanged);
});

canvas.addEventListener('pointerup', () => {
  if (drawingStroke) {
    scheduleLightingRefresh(25);
  }
  draggingPan = null;
  drawingStroke = false;
  strokeTrail = [];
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
      const rawBuf = await invoke('process_current_image', { cfg: state.cfg });
      if (seq !== processSeq) return;
      const { meta: res, payload } = decodeBinaryIpc(rawBuf);
      const sizeChanged = state.imgW !== res.width || state.imgH !== res.height;
      state.imgW = res.width;
      state.imgH = res.height;
      resetLayersFromRgba(new Uint8ClampedArray(payload), 'Base');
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
      scheduleLightingRefresh(10);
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
      updateSheetMetadata();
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
  scheduleLightingRefresh(15);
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

function computeSheetGridJs(frameCount, fw, fh) {
  const n = Math.max(1, frameCount);
  const layout = state.cfg.sheet_layout || 'horizontal';
  if (layout === 'horizontal') return { cols: n, rows: 1 };
  if (layout === 'fixed_cols') {
    const cols = Math.max(1, Math.min(n, Number(state.cfg.sheet_columns) || 4));
    return { cols, rows: Math.ceil(n / cols) };
  }
  if (n <= 3) return { cols: n, rows: 1 };
  const cw = Math.max(1, fw);
  const ch = Math.max(1, fh);
  let best = { cols: n, rows: 1 };
  let bestScore = Infinity;
  for (let cols = 1; cols <= n; cols++) {
    const rows = Math.ceil(n / cols);
    const sw = cols * cw;
    const sh = rows * ch;
    const wasteRatio = (cols * rows - n) / n;
    const aspect = Math.max(sw, sh) / Math.max(1, Math.min(sw, sh));
    const overflow = (sw > 2048 || sh > 2048) ? 100 : 0;
    const orient = rows > cols ? 0.25 : 0;
    const score = aspect + 10 * wasteRatio + orient + overflow;
    if (score < bestScore) {
      bestScore = score;
      best = { cols, rows };
    }
  }
  return best;
}

function buildExportRgbaPayload() {
  if (state.mode === 'single' || state.mode === 'background') {
    return { width: state.imgW, height: state.imgH, cols: 1, rows: 1, rgba_b64: bytesToB64(state.rgba) };
  }
  const fw = state.frames[0].w, fh = state.frames[0].h;
  const { cols, rows } = computeSheetGridJs(state.frames.length, fw, fh);
  const sw = fw * cols;
  const sh = fh * rows;
  const out = new Uint8ClampedArray(sw * sh * 4);
  state.frames.forEach((f, i) => {
    const col = i % cols;
    const row = Math.floor(i / cols);
    const yBase = row * fh;
    const xBase = col * fw;
    for (let y = 0; y < fh; y++) {
      const srcRow = y * fw * 4;
      const dstRow = ((yBase + y) * sw + xBase) * 4;
      out.set(f.rgba.subarray(srcRow, srcRow + fw * 4), dstRow);
    }
  });
  return { width: sw, height: sh, cols, rows, rgba_b64: bytesToB64(out) };
}

// ---------------------------------------------------------------------------
// UI Wiring
// ---------------------------------------------------------------------------
function setExportEnabled(on) {
  $('btn-save-project').disabled = !on;
  $('btn-export-output').disabled = !on;
  $('btn-export-unity').disabled = !on;
  if ($('btn-export-godot')) $('btn-export-godot').disabled = !on;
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
    btn.title = `${hex.toUpperCase()} • Clic: primario | Clic der: secundario | Alt+Clic: eliminar del lienzo`;
    const sel = hex.toLowerCase() === state.primaryColor;
    btn.className = `h-6 rounded-sm border ${sel ? 'border-primary ring-1 ring-primary' : 'border-outline-variant'}`;
    btn.style.background = hex;
    btn.onclick = (e) => {
      if (e.altKey) {
        e.preventDefault();
        deleteColorFromCanvas(hex);
        return;
      }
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
  renderEmissionSwatches();
}

function ensureLightingConfig() {
  state.cfg.lighting = { ...defaultLightingCfg(), ...(state.cfg.lighting || {}) };
  if (!Array.isArray(state.cfg.lighting.emissive_colors)) {
    state.cfg.lighting.emissive_colors = [];
  }
  return state.cfg.lighting;
}

function isEmissiveHex(hex) {
  const lcfg = ensureLightingConfig();
  const [r, g, b] = hexToRgba(hex);
  return lcfg.emissive_colors.some((c) => c[0] === r && c[1] === g && c[2] === b);
}

function toggleEmissiveHex(hex) {
  const lcfg = ensureLightingConfig();
  const [r, g, b] = hexToRgba(hex);
  const idx = lcfg.emissive_colors.findIndex((c) => c[0] === r && c[1] === g && c[2] === b);
  if (idx >= 0) {
    lcfg.emissive_colors.splice(idx, 1);
  } else {
    lcfg.emissive_colors.push([r, g, b]);
  }
  renderEmissionSwatches();
  scheduleLightingRefresh(10);
}

function renderEmissionSwatches() {
  const grid = $('emission-swatch-grid');
  if (!grid) return;
  grid.innerHTML = '';
  const list = state.spritePalette.length ? state.spritePalette : BASIC_SWATCHES.slice(0, 12);
  list.forEach((hex) => {
    const btn = document.createElement('button');
    btn.type = 'button';
    const active = isEmissiveHex(hex);
    btn.title = active ? `Quitar emisión: ${hex.toUpperCase()}` : `Marcar emisivo: ${hex.toUpperCase()}`;
    btn.className = `h-5 rounded-sm border ${active ? 'border-primary ring-1 ring-primary' : 'border-outline-variant'}`;
    btn.style.background = hex;
    btn.style.opacity = active ? '1' : '0.62';
    btn.onclick = () => toggleEmissiveHex(hex);
    grid.appendChild(btn);
  });
}

let lightingTimer = null;
let lightingSeq = 0;

function needsLightingMaps() {
  const lcfg = ensureLightingConfig();
  return state.lightingSim.view !== 'albedo' || !!lcfg.export_normal || !!lcfg.export_emission;
}

function scheduleLightingRefresh(delay = 25, force = false) {
  if (!state.rgba || state.imgW === 0 || state.imgH === 0) return;
  if (state.paletteSwap.variant !== 'base') {
    schedulePaletteSwapRefresh(delay);
  }
  if (!force && !needsLightingMaps()) return;
  clearTimeout(lightingTimer);
  lightingTimer = setTimeout(() => refreshLightingPreview(), delay);
}

let pswapTimer = null;
let pswapSeq = 0;

function schedulePaletteSwapRefresh(delay = 20) {
  if (!state.rgba || state.imgW === 0 || state.imgH === 0) return;
  if (state.paletteSwap.variant === 'base') {
    state.paletteSwap.previewRgba = null;
    state.paletteSwap.lutHex = [];
    syncPaletteSwapUi();
    redraw();
    return;
  }
  clearTimeout(pswapTimer);
  pswapTimer = setTimeout(() => refreshPaletteSwapPreview(), delay);
}

async function refreshPaletteSwapPreview() {
  if (!state.rgba || state.imgW === 0 || state.imgH === 0) return null;
  if (state.paletteSwap.variant === 'base') {
    state.paletteSwap.previewRgba = null;
    state.paletteSwap.lutHex = [];
    syncPaletteSwapUi();
    redraw();
    return null;
  }
  const seq = ++pswapSeq;
  try {
    const body = encodeBinaryIpc(
      { width: state.imgW, height: state.imgH, variant: state.paletteSwap.variant },
      state.rgba,
    );
    const rawBuf = await invoke('preview_palette_swap', body);
    if (seq !== pswapSeq) return null;
    const { meta: res, payload } = decodeBinaryIpc(rawBuf);
    state.paletteSwap.w = res.width;
    state.paletteSwap.h = res.height;
    state.paletteSwap.previewRgba = new Uint8ClampedArray(payload);
    state.paletteSwap.lutHex = res.variant_palette || [];
    syncPaletteSwapUi();
    redraw();
    return res;
  } catch (err) {
    $('lbl-rust-status').textContent = `⚠ Palette Swap: ${err}`;
    return null;
  }
}

function syncPaletteSwapUi() {
  const activeVar = state.paletteSwap.variant || 'base';
  document.querySelectorAll('.pswap-btn').forEach((b) => {
    const active = b.dataset.pswap === activeVar;
    b.className = `pswap-btn py-1 rounded text-[10px] ${active ? 'bg-primary text-on-primary font-semibold' : 'bg-surface-container-lowest text-on-surface-variant'}`;
  });
  const strip = $('lut-strip-preview');
  if (strip) {
    const colors = state.paletteSwap.lutHex;
    strip.classList.toggle('hidden', !colors.length || activeVar === 'base');
    strip.innerHTML = '';
    colors.forEach((hex) => {
      const cell = document.createElement('div');
      cell.style.background = hex;
      cell.style.flex = '1';
      cell.title = hex.toUpperCase();
      strip.appendChild(cell);
    });
  }
}

async function refreshLightingPreview() {
  if (!state.rgba || state.imgW === 0 || state.imgH === 0) return null;
  const seq = ++lightingSeq;
  try {
    const lcfg = {
      ...ensureLightingConfig(),
      tileable_x: state.mode === 'background' && (!!state.cfg.tileable_x || !!state.cfg.seamless_x),
    };
    const body = encodeBinaryIpc(
      { width: state.imgW, height: state.imgH, lighting: lcfg },
      state.rgba,
    );
    const rawBuf = await invoke('generate_lighting_preview', body);
    if (seq !== lightingSeq) return null;
    const { meta: res, payload } = decodeBinaryIpc(rawBuf);
    const frameBytes = res.width * res.height * 4;
    state.lightingSim.w = res.width;
    state.lightingSim.h = res.height;
    state.lightingSim.normalRgba = new Uint8ClampedArray(payload.subarray(0, frameBytes));
    state.lightingSim.emissionRgba = new Uint8ClampedArray(payload.subarray(frameBytes, frameBytes * 2));
    state.lightingSim.suggestedHex = res.suggested_emissive || [];
    if (state.lightingSim.view !== 'albedo') {
      redraw();
    }
    return res;
  } catch (err) {
    $('lbl-rust-status').textContent = `⚠ URP 2D: ${err}`;
    return null;
  }
}

function syncLightingUi() {
  const lcfg = ensureLightingConfig();
  const view = state.lightingSim.view;
  document.querySelectorAll('.lview-btn').forEach((b) => {
    const active = b.dataset.lview === view;
    b.className = `lview-btn py-1 rounded text-[11px] ${active ? 'bg-primary text-on-primary font-semibold' : 'bg-surface-container-lowest text-on-surface-variant'}`;
  });
  $('lit-sim-controls').classList.toggle('hidden', view !== 'lit');
  $('inp-light-color').value = state.lightingSim.lightColor;
  const ambPct = Math.round(state.lightingSim.ambient * 100);
  $('rng-light-ambient').value = ambPct;
  $('val-light-ambient').textContent = `${ambPct}%`;

  $('chk-export-normal').checked = !!lcfg.export_normal;
  $('normal-map-controls').classList.toggle('hidden', !lcfg.export_normal && view !== 'normal' && view !== 'lit');
  const bevelPct = Math.round((lcfg.bevel_strength ?? 1.15) * 100);
  $('rng-n-bevel').value = bevelPct;
  $('val-n-bevel').textContent = `${bevelPct}%`;
  $('rng-n-radius').value = lcfg.bevel_radius ?? 5;
  $('val-n-radius').textContent = `${lcfg.bevel_radius ?? 5} px`;
  const detailPct = Math.round((lcfg.detail_strength ?? 0.85) * 100);
  $('rng-n-detail').value = detailPct;
  $('val-n-detail').textContent = `${detailPct}%`;
  document.querySelectorAll('.nquant-btn').forEach((b) => {
    const active = Number(b.dataset.nquant) === (lcfg.quantize_steps || 0);
    b.className = `nquant-btn py-0.5 rounded font-mono text-[10px] ${active ? 'bg-primary text-on-primary font-bold' : 'bg-surface-container-lowest text-on-surface-variant'}`;
  });

  $('chk-export-emission').checked = !!lcfg.export_emission;
  $('emission-map-controls').classList.toggle('hidden', !lcfg.export_emission && view !== 'emission' && view !== 'lit');
  $('rng-e-intensity').value = lcfg.emission_intensity ?? 100;
  $('val-e-intensity').textContent = `${lcfg.emission_intensity ?? 100}%`;
  renderEmissionSwatches();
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
  if (state.mode === 'sheet' && state.frames.length > 0) {
    for (const frame of state.frames) {
      const buf = frame.rgba;
      for (let i = 0; i < buf.length; i += 4) {
        if (buf[i + 3] > 0) {
          set.add(rgbToHex(buf[i], buf[i + 1], buf[i + 2]));
          if (set.size >= 64) break;
        }
      }
      if (set.size >= 64) break;
    }
  } else {
    for (let i = 0; i < state.rgba.length; i += 4) {
      if (state.rgba[i + 3] > 0) {
        set.add(rgbToHex(state.rgba[i], state.rgba[i + 1], state.rgba[i + 2]));
        if (set.size >= 64) break;
      }
    }
    if (state.imgW > 0 && state.imgH > 0 && $('lbl-canvas-meta')) {
      $('lbl-canvas-meta').textContent = `${state.imgW}×${state.imgH} px • ${set.size} colores • PPU ${state.cfg.pixels_per_unit}`;
    }
  }
  state.spritePalette = Array.from(set).sort();
  renderSwatches();
}

function deleteColorFromCanvas(targetHex) {
  if (!state.rgba || state.imgW === 0 || state.imgH === 0) {
    $('lbl-rust-status').textContent = '○ Abre o crea un lienzo primero para eliminar colores';
    return 0;
  }
  const normHex = targetHex.toLowerCase();
  const [sr, sg, sb] = hexToRgba(normHex);
  let count = 0;

  if (state.mode === 'sheet' && state.frames.length > 0) {
    syncActiveFrameFromCanvas();
    let pushed = false;
    const maxUndo = Number(state.prefs?.maxUndo) || 40;
    for (const frame of state.frames) {
      const buf = frame.rgba;
      for (let i = 0; i < buf.length; i += 4) {
        if (buf[i + 3] > 0 && buf[i] === sr && buf[i + 1] === sg && buf[i + 2] === sb) {
          if (!pushed) {
            state.undoStack.push({
              mode: 'sheet_frames',
              animIdx: state.animIdx,
              frames: state.frames.map((f) => ({ w: f.w, h: f.h, rgba: new Uint8ClampedArray(f.rgba) })),
            });
            while (state.undoStack.length > maxUndo) state.undoStack.shift();
            state.redoStack = [];
            pushed = true;
          }
          buf[i] = 0;
          buf[i + 1] = 0;
          buf[i + 2] = 0;
          buf[i + 3] = 0;
          count++;
        }
      }
    }
    if (count > 0 && state.frames[state.animIdx]) {
      state.rgba = new Uint8ClampedArray(state.frames[state.animIdx].rgba);
    }
  } else {
    getActiveLayerRgba();
    let pushed = false;
    for (const layer of state.layers) {
      const buf = layer.rgba;
      for (let i = 0; i < buf.length; i += 4) {
        if (buf[i + 3] > 0 && buf[i] === sr && buf[i + 1] === sg && buf[i + 2] === sb) {
          if (!pushed) {
            pushUndo();
            pushed = true;
          }
          buf[i] = 0;
          buf[i + 1] = 0;
          buf[i + 2] = 0;
          buf[i + 3] = 0;
          count++;
        }
      }
    }
    compositeLayersToCanvas();
    // Si quedara algún píxel compuesto idéntico al color objetivo por mezcla de capas, limpiarlo también
    for (let i = 0; i < state.rgba.length; i += 4) {
      if (state.rgba[i + 3] > 0 && state.rgba[i] === sr && state.rgba[i + 1] === sg && state.rgba[i + 2] === sb) {
        if (!pushed) {
          pushUndo();
          pushed = true;
        }
        for (const layer of state.layers) {
          layer.rgba[i] = 0;
          layer.rgba[i + 1] = 0;
          layer.rgba[i + 2] = 0;
          layer.rgba[i + 3] = 0;
        }
        count++;
      }
    }
    if (pushed) compositeLayersToCanvas();
  }

  if (count > 0) {
    const lcfg = ensureLightingConfig();
    lcfg.emissive_colors = lcfg.emissive_colors.filter((c) => !(c[0] === sr && c[1] === sg && c[2] === sb));
    refreshSpritePaletteFromCanvas();
    if (state.paletteTab === 'sprite' && state.spritePalette.length > 0 && !state.spritePalette.includes(state.primaryColor)) {
      setPrimaryColor(state.spritePalette[0]);
    }
    if (state.mode === 'background' && state.parallax.enabled) {
      refreshParallaxLayers();
    }
    scheduleLightingRefresh(20);
    redraw();
    $('lbl-rust-status').textContent = `● Color eliminado: ${normHex.toUpperCase()} (${count} px borrados • Ctrl+Z para deshacer)`;
  } else {
    $('lbl-rust-status').textContent = `○ No hay píxeles con el color ${normHex.toUpperCase()} en el lienzo`;
  }
  return count;
}

function replaceColorInCanvas(fromHex, toHex) {
  const buf = getActiveLayerRgba();
  if (!buf) return 0;
  const src = hexToRgba(fromHex);
  const dst = hexToRgba(toHex);
  if (src[0] === dst[0] && src[1] === dst[1] && src[2] === dst[2]) return 0;

  let count = 0;
  for (let i = 0; i < buf.length; i += 4) {
    if (
      buf[i + 3] > 0 &&
      buf[i] === src[0] &&
      buf[i + 1] === src[1] &&
      buf[i + 2] === src[2]
    ) {
      if (count === 0) pushUndo();
      buf[i] = dst[0];
      buf[i + 1] = dst[1];
      buf[i + 2] = dst[2];
      count++;
    }
  }
  if (count > 0) {
    compositeLayersToCanvas();
    refreshSpritePaletteFromCanvas();
    scheduleLightingRefresh(20);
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
  $('chk-seamless-x').checked = !!state.cfg.seamless_x;
  $('chk-seamless-y').checked = !!state.cfg.seamless_y;
  const sBlend = state.cfg.seamless_blend ?? 20;
  $('rng-seamless-blend').value = sBlend;
  $('val-seamless-blend').textContent = `${sBlend}%`;
  $('seamless-blend-wrap').classList.toggle('hidden', !state.cfg.seamless_x && !state.cfg.seamless_y);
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
  syncSheetPackUi();
  syncLightingUi();
}

function renderAnimClipsList() {
  const list = $('anim-clips-list');
  if (!list) return;
  list.innerHTML = '';
  const maxFrame = Math.max(1, state.frames.length);
  if (!state.animClips.length) {
    const empty = document.createElement('div');
    empty.className = 'text-[10px] text-outline leading-snug';
    empty.textContent = 'Sin tags: se genera 1 clip completo (1–' + maxFrame + ') con el FPS de la barra.';
    list.appendChild(empty);
    return;
  }

  state.animClips.forEach((clip, idx) => {
    const row = document.createElement('div');
    row.className = 'grid grid-cols-[1fr_36px_36px_38px_18px_20px] items-center gap-1';

    const inpName = document.createElement('input');
    inpName.type = 'text';
    inpName.value = clip.name;
    inpName.placeholder = 'idle';
    inpName.className = 'min-w-0 rounded bg-surface-container-lowest border border-outline-variant px-1.5 py-0.5 font-mono text-[10px] text-on-surface';
    inpName.onchange = () => { clip.name = inpName.value.trim() || `clip_${idx + 1}`; };

    const inpFrom = document.createElement('input');
    inpFrom.type = 'number';
    inpFrom.min = '1';
    inpFrom.max = String(maxFrame);
    inpFrom.title = 'Frame inicial (1..N)';
    inpFrom.value = String((clip.from ?? 0) + 1);
    inpFrom.className = 'w-full rounded bg-surface-container-lowest border border-outline-variant px-1 py-0.5 font-mono text-[10px] text-on-surface';
    inpFrom.onchange = () => {
      const v = Math.max(1, Math.min(maxFrame, Number(inpFrom.value) || 1));
      clip.from = v - 1;
      if (clip.to < clip.from) clip.to = clip.from;
      renderAnimClipsList();
    };

    const inpTo = document.createElement('input');
    inpTo.type = 'number';
    inpTo.min = '1';
    inpTo.max = String(maxFrame);
    inpTo.title = 'Frame final (1..N)';
    inpTo.value = String((clip.to ?? (maxFrame - 1)) + 1);
    inpTo.className = 'w-full rounded bg-surface-container-lowest border border-outline-variant px-1 py-0.5 font-mono text-[10px] text-on-surface';
    inpTo.onchange = () => {
      const v = Math.max((clip.from ?? 0) + 1, Math.min(maxFrame, Number(inpTo.value) || maxFrame));
      clip.to = v - 1;
      renderAnimClipsList();
    };

    const inpFps = document.createElement('input');
    inpFps.type = 'number';
    inpFps.min = '1';
    inpFps.max = '60';
    inpFps.title = 'FPS del clip';
    inpFps.value = String(clip.fps || state.cfg.anim_fps || 8);
    inpFps.className = 'w-full rounded bg-surface-container-lowest border border-outline-variant px-1 py-0.5 font-mono text-[10px] text-on-surface';
    inpFps.onchange = () => { clip.fps = Math.max(1, Math.min(60, Number(inpFps.value) || 8)); };

    const chkLoop = document.createElement('input');
    chkLoop.type = 'checkbox';
    chkLoop.checked = clip.loop_time !== false;
    chkLoop.title = 'Bucle (Loop)';
    chkLoop.className = 'rounded bg-surface-container-lowest border border-outline-variant text-primary focus:ring-primary';
    chkLoop.onchange = () => { clip.loop_time = chkLoop.checked; };

    const btnDel = document.createElement('button');
    btnDel.type = 'button';
    btnDel.textContent = '✕';
    btnDel.title = 'Quitar clip';
    btnDel.className = 'text-[10px] text-on-surface-variant hover:text-error';
    btnDel.onclick = () => {
      state.animClips.splice(idx, 1);
      renderAnimClipsList();
    };

    row.append(inpName, inpFrom, inpTo, inpFps, chkLoop, btnDel);
    list.appendChild(row);
  });
}

function syncSheetPackUi() {
  const layout = state.cfg.sheet_layout || 'horizontal';
  document.querySelectorAll('.sheet-layout-btn').forEach((b) => {
    const active = b.dataset.slayout === layout;
    b.className = `sheet-layout-btn py-1 rounded text-[11px] ${active ? 'bg-primary text-on-primary font-semibold' : 'bg-surface-container-lowest text-on-surface-variant'}`;
  });
  $('sheet-cols-wrap').classList.toggle('hidden', layout !== 'fixed_cols');
  $('inp-sheet-cols').value = state.cfg.sheet_columns || 4;
  $('chk-export-anim-meta').checked = state.cfg.export_anim_meta !== false;
  $('anim-meta-controls').classList.toggle('hidden', state.cfg.export_anim_meta === false);
  $('chk-anim-loop').checked = state.cfg.anim_loop !== false;
  renderAnimClipsList();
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
  $('sec-sheet-pack').classList.toggle('hidden', !isSheet);
  if ($('sec-layers')) $('sec-layers').classList.toggle('hidden', isSheet);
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
      state.animClips = Array.isArray(res.anim_clips) ? res.anim_clips : [];
      $('sel-fps').value = String(res.fps || 8);
      state.cfg.anim_fps = res.fps || 8;
      loadAnimFrame(res.anim_idx || 0, true);
      updateSheetMetadata();
    } else if (res.layers && res.layers.length) {
      state.frames = [];
      state.animClips = [];
      state.imgW = res.width;
      state.imgH = res.height;
      state.layers = res.layers.map((l) => ({
        name: l.name || 'Capa',
        visible: l.visible !== false,
        opacity: l.opacity ?? 100,
        rgba: b64ToBytes(l.rgba_b64),
      }));
      state.activeLayerIdx = Math.max(0, Math.min(state.layers.length - 1, res.active_layer_idx || 0));
      compositeLayersToCanvas();
      renderLayersList();
      $('lbl-canvas-meta').textContent = `${res.width}×${res.height} px • ${res.color_count} colores • PPU ${state.cfg.pixels_per_unit}`;
    } else if (res.rgba_b64) {
      state.frames = [];
      state.animClips = [];
      state.imgW = res.width;
      state.imgH = res.height;
      resetLayersFromRgba(b64ToBytes(res.rgba_b64), 'Base');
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
    scheduleLightingRefresh(15);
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
      layers: state.mode !== 'sheet'
        ? state.layers.map((l) => ({
            name: l.name,
            visible: l.visible !== false,
            opacity: l.opacity ?? 100,
            width: state.imgW,
            height: state.imgH,
            rgba_b64: bytesToB64(l.rgba),
          }))
        : [],
      active_layer_idx: state.activeLayerIdx || 0,
      frames: state.mode === 'sheet'
        ? state.frames.map((f) => ({ width: f.w, height: f.h, rgba_b64: bytesToB64(f.rgba) }))
        : [],
      fps: parseInt($('sel-fps').value, 10) || 8,
      anim_idx: state.animIdx || 0,
      primary_color: state.primaryColor,
      secondary_color: state.secondaryColor,
      brush_size: state.brushSize,
      show_grid: state.showGrid,
      anim_clips: state.mode === 'sheet' ? state.animClips : [],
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
  resetLayersFromRgba(new Uint8ClampedArray(w * h * 4), 'Base');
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
    stopReadabilityLoop();
    $('view-home').classList.remove('hidden');
    $('view-editor').classList.add('hidden');
    refreshHomeInfo();
  } else {
    $('view-home').classList.add('hidden');
    $('view-editor').classList.remove('hidden');
    if (state.readability.open) startReadabilityLoop();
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
  } else {
    $('home-unity-path').textContent = 'Clic para elegir Assets/Sprites/PixelArt...';
  }
  let serverRecents = [];
  try {
    const ws = await invoke('get_workspace_info');
    $('home-output-path').textContent = ws.output_dir;
    if ($('pref-output-path')) $('pref-output-path').textContent = ws.output_dir;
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
  openSettingsModal('ai');
};
$('home-pick-unity').onclick = async () => {
  const dir = await dialog().open({ directory: true, title: 'Elegir carpeta Assets/Sprites/PixelArt/ de tu proyecto Unity 6' });
  if (!dir) return;
  state.unityExportDir = dir;
  localStorage.setItem('pixelar_unity_dir', dir);
  $('home-unity-path').textContent = dir;
  syncSettingsModalUi();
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
    const body = encodeBinaryIpc(
      {
        width: state.imgW,
        height: state.imgH,
        split_ratios: splitRatios,
        wave_amplitude: state.parallax.wave,
      },
      state.rgba,
    );
    const rawBuf = await invoke('split_parallax_preview', body);
    const { meta: res, payload } = decodeBinaryIpc(rawBuf);
    let offset = 0;
    state.parallax.layers = res.layers.map((l) => {
      const byteLen = l.width * l.height * 4;
      const rgba = new Uint8ClampedArray(payload.subarray(offset, offset + byteLen));
      offset += byteLen;
      const c = document.createElement('canvas');
      c.width = l.width;
      c.height = l.height;
      c.getContext('2d').putImageData(new ImageData(rgba, l.width, l.height), 0, 0);
      return {
        label: l.label,
        speed: l.speed,
        w: l.width,
        h: l.height,
        rgba,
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
      tileableX: !!(state.cfg.tileable_x || state.cfg.seamless_x),
      width: state.imgW,
      height: state.imgH,
      layersRgbaB64: state.parallax.layers.map((l) => bytesToB64(l.rgba)),
      lighting: ensureLightingConfig(),
    });
    $('lbl-rust-status').textContent = `✓ ${saved.length} archivos Parallax exportados en ${dir}`;
  } catch (err) {
    $('lbl-rust-status').textContent = `⚠ Error exportando Parallax: ${err}`;
  }
};

function syncTileUnityFilename() {
  if (state.mode !== 'background') return;
  const shouldTile = !!(state.cfg.tileable_x || state.cfg.seamless_x || state.cfg.seamless_y);
  if (shouldTile && !state.unityFilename.endsWith('_tile.png')) {
    state.unityFilename = state.unityFilename.replace(/\.png$/i, '_tile.png');
  } else if (!shouldTile && state.unityFilename.endsWith('_tile.png')) {
    state.unityFilename = state.unityFilename.replace(/_tile\.png$/i, '.png');
  }
  $('lbl-unity-name').textContent = `Unity: ${state.unityFilename}`;
}

$('chk-tile-x').onchange = () => {
  state.cfg.tileable_x = $('chk-tile-x').checked;
  syncTileUnityFilename();
  redraw();
};

$('chk-seamless-x').onchange = () => {
  state.cfg.seamless_x = $('chk-seamless-x').checked;
  if (state.cfg.seamless_x) {
    state.cfg.tileable_x = true;
  }
  syncUiFromConfig();
  syncTileUnityFilename();
  scheduleProcess(25);
};

$('chk-seamless-y').onchange = () => {
  state.cfg.seamless_y = $('chk-seamless-y').checked;
  syncUiFromConfig();
  syncTileUnityFilename();
  scheduleProcess(25);
};

$('rng-seamless-blend').oninput = () => {
  state.cfg.seamless_blend = Number($('rng-seamless-blend').value);
  $('val-seamless-blend').textContent = `${state.cfg.seamless_blend}%`;
  scheduleProcess(35);
};

function buildUrpExportRequest({ outputPath = null, defaultFilename = null, exportGodot = false }) {
  syncActiveFrameFromCanvas();
  const payload = buildExportRgbaPayload();
  const lcfg = {
    ...ensureLightingConfig(),
    tileable_x: state.mode === 'background' && (!!state.cfg.tileable_x || !!state.cfg.seamless_x),
  };
  const isSheet = state.mode === 'sheet' && state.frames.length > 0;
  const fps = parseInt($('sel-fps').value, 10) || state.cfg.anim_fps || 8;
  return {
    output_path: outputPath,
    default_filename: defaultFilename,
    width: payload.width,
    height: payload.height,
    rgba_b64: payload.rgba_b64,
    frame_width: isSheet ? state.frames[0].w : null,
    frame_height: isSheet ? state.frames[0].h : null,
    frames_rgba_b64: isSheet ? state.frames.map((f) => bytesToB64(f.rgba)) : null,
    sheet_cols: isSheet ? payload.cols : null,
    sheet_rows: isSheet ? payload.rows : null,
    export_anim_meta: isSheet && state.cfg.export_anim_meta !== false,
    anim_fps: fps,
    anim_loop: state.cfg.anim_loop !== false,
    anim_clips: isSheet ? state.animClips : [],
    pixels_per_unit: state.cfg.pixels_per_unit || 64,
    alignment: state.cfg.alignment || 'bottom_center',
    export_godot: exportGodot,
    lighting: lcfg,
  };
}

function formatUrpExportSummary(prefix, res) {
  const extras = [];
  if (res.normal_path) extras.push('_n.png');
  if (res.emission_path) extras.push('_e.png');
  if (res.anim_meta_path) extras.push('.anim.json');
  if (res.godot_paths && res.godot_paths.length) extras.push(`${res.godot_paths.length} Godot`);
  const suffix = extras.length ? ` (+ ${extras.join(', ')})` : '';
  return `✓ ${prefix}: ${res.main_path}${suffix}`;
}

$('btn-save-project').onclick = () => saveProject(false);
$('btn-export-output').onclick = async () => {
  try {
    const request = buildUrpExportRequest({ defaultFilename: state.unityFilename });
    const res = await invoke('export_urp_bundle', { request });
    $('lbl-rust-status').textContent = formatUrpExportSummary('Exportado', res);
  } catch (err) {
    $('lbl-rust-status').textContent = `⚠ Error exportando: ${err}`;
  }
};

$('btn-export-unity').onclick = async () => {
  let dir = state.unityExportDir;
  if (!dir) {
    dir = await dialog().open({ directory: true, title: 'Carpeta Assets/Sprites/PixelArt/ de Unity 6' });
    if (!dir) return;
    state.unityExportDir = dir;
    localStorage.setItem('pixelar_unity_dir', dir);
  }
  try {
    const request = buildUrpExportRequest({ outputPath: `${dir}/${state.unityFilename}` });
    const res = await invoke('export_urp_bundle', { request });
    $('lbl-rust-status').textContent = formatUrpExportSummary('Exportado a Unity', res);
  } catch (err) {
    $('lbl-rust-status').textContent = `⚠ Error exportando a Unity: ${err}`;
  }
};

$('btn-export-godot').onclick = async () => {
  let dir = state.godotExportDir;
  if (!dir) {
    dir = await dialog().open({ directory: true, title: 'Carpeta destino en tu proyecto Godot 4 (ej. res://assets/sprites/)' });
    if (!dir) return;
    state.godotExportDir = dir;
    localStorage.setItem('pixelar_godot_dir', dir);
  }
  try {
    const request = buildUrpExportRequest({ outputPath: `${dir}/${state.unityFilename}`, exportGodot: true });
    const res = await invoke('export_urp_bundle', { request });
    $('lbl-rust-status').textContent = formatUrpExportSummary('Exportado a Godot 4', res);
  } catch (err) {
    $('lbl-rust-status').textContent = `⚠ Error exportando a Godot 4: ${err}`;
  }
};

$('btn-save-as').onclick = async () => {
  const out = await dialog().save({ defaultPath: state.unityFilename, filters: [{ name: 'PNG', extensions: ['png'] }] });
  if (!out) return;
  try {
    const request = buildUrpExportRequest({ outputPath: out });
    const res = await invoke('export_urp_bundle', { request });
    $('lbl-rust-status').textContent = formatUrpExportSummary('Guardado', res);
  } catch (err) {
    $('lbl-rust-status').textContent = `⚠ Error guardando: ${err}`;
  }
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

// URP 2D Lighting Inspector controls
document.querySelectorAll('.lview-btn').forEach((b) => {
  b.onclick = async () => {
    state.lightingSim.view = b.dataset.lview;
    syncLightingUi();
    if (state.lightingSim.view !== 'albedo') {
      await refreshLightingPreview();
    }
    redraw();
  };
});
$('inp-light-color').oninput = (e) => {
  state.lightingSim.lightColor = e.target.value;
  redraw();
};
$('rng-light-ambient').oninput = () => {
  const pct = Number($('rng-light-ambient').value);
  state.lightingSim.ambient = pct / 100;
  $('val-light-ambient').textContent = `${pct}%`;
  redraw();
};
$('chk-export-normal').onchange = () => {
  ensureLightingConfig().export_normal = $('chk-export-normal').checked;
  syncLightingUi();
  scheduleLightingRefresh(10);
};
$('rng-n-bevel').oninput = () => {
  const pct = Number($('rng-n-bevel').value);
  ensureLightingConfig().bevel_strength = pct / 100;
  $('val-n-bevel').textContent = `${pct}%`;
  scheduleLightingRefresh(20);
};
$('rng-n-radius').oninput = () => {
  const px = Number($('rng-n-radius').value);
  ensureLightingConfig().bevel_radius = px;
  $('val-n-radius').textContent = `${px} px`;
  scheduleLightingRefresh(20);
};
$('rng-n-detail').oninput = () => {
  const pct = Number($('rng-n-detail').value);
  ensureLightingConfig().detail_strength = pct / 100;
  $('val-n-detail').textContent = `${pct}%`;
  scheduleLightingRefresh(20);
};
document.querySelectorAll('.nquant-btn').forEach((b) => {
  b.onclick = () => {
    ensureLightingConfig().quantize_steps = Number(b.dataset.nquant);
    syncLightingUi();
    scheduleLightingRefresh(15);
  };
});
$('chk-export-emission').onchange = () => {
  ensureLightingConfig().export_emission = $('chk-export-emission').checked;
  syncLightingUi();
  scheduleLightingRefresh(10);
};
$('rng-e-intensity').oninput = () => {
  const pct = Number($('rng-e-intensity').value);
  ensureLightingConfig().emission_intensity = pct;
  $('val-e-intensity').textContent = `${pct}%`;
  scheduleLightingRefresh(20);
};
$('btn-emission-auto').onclick = async () => {
  if (!state.rgba) return;
  const res = await refreshLightingPreview();
  const suggested = res?.suggested_emissive || state.lightingSim.suggestedHex || [];
  const lcfg = ensureLightingConfig();
  if (!suggested.length) {
    $('lbl-rust-status').textContent = '○ No se detectaron tonos de alto brillo; haz clic en los colores de la grilla para elegirlos';
    return;
  }
  lcfg.emissive_colors = suggested.map((hex) => hexToRgba(hex).slice(0, 3));
  lcfg.export_emission = true;
  syncLightingUi();
  await refreshLightingPreview();
  $('lbl-rust-status').textContent = `● Emisión auto: ${suggested.length} colores brillantes seleccionados`;
};
$('btn-emission-clear').onclick = () => {
  ensureLightingConfig().emissive_colors = [];
  syncLightingUi();
  scheduleLightingRefresh(10);
};

// Palette Swap (LUT) controls
document.querySelectorAll('.pswap-btn').forEach((b) => {
  b.onclick = () => {
    state.paletteSwap.variant = b.dataset.pswap;
    syncPaletteSwapUi();
    schedulePaletteSwapRefresh(5);
  };
});

$('btn-pswap-apply').onclick = async () => {
  if (!state.rgba || state.paletteSwap.variant === 'base') return;
  if (!state.paletteSwap.previewRgba || state.paletteSwap.w !== state.imgW || state.paletteSwap.h !== state.imgH) {
    await refreshPaletteSwapPreview();
  }
  if (!state.paletteSwap.previewRgba) return;
  pushUndo();
  const targetBuf = getActiveLayerRgba();
  targetBuf.set(state.paletteSwap.previewRgba);
  compositeLayersToCanvas();
  const appliedName = state.paletteSwap.variant;
  state.paletteSwap.variant = 'base';
  state.paletteSwap.previewRgba = null;
  state.paletteSwap.lutHex = [];
  refreshSpritePaletteFromCanvas();
  syncPaletteSwapUi();
  scheduleLightingRefresh(15);
  redraw();
  $('lbl-rust-status').textContent = `● Variante '${appliedName}' aplicada al lienzo (Ctrl+Z para deshacer)`;
};

$('btn-export-pswap').onclick = async () => {
  if (!state.rgba && !state.frames.length) return;
  let dir = state.unityExportDir;
  if (!dir) {
    dir = await dialog().open({ directory: true, title: 'Carpeta destino para Pack Palette Swap (ej. Assets/Sprites/PixelArt/)' });
    if (!dir) return;
  }
  try {
    syncActiveFrameFromCanvas();
    const payload = buildExportRgbaPayload();
    const alsoBaked = !!$('chk-pswap-baked').checked;
    const res = await invoke('export_palette_swap_pack', {
      outputDir: dir,
      baseFilename: state.unityFilename,
      width: payload.width,
      height: payload.height,
      rgbaB64: payload.rgba_b64,
      variants: ['fire', 'ice', 'poison', 'shadow', 'gold', 'player2'],
      alsoExportBaked: alsoBaked,
    });
    const bakedNote = res.baked_paths.length ? ` + ${res.baked_paths.length} PNGs bakeados` : '';
    $('lbl-rust-status').textContent = `✓ Pack LUT (${res.color_count} colores): _idx.png + ${res.lut_paths.length} LUTs${bakedNote}`;
  } catch (err) {
    $('lbl-rust-status').textContent = `⚠ Error exportando Pack LUT: ${err}`;
  }
};

// Tools & Palette & Tabs
document.querySelectorAll('.tool-btn').forEach((b) => { b.onclick = () => selectTool(b.dataset.tool); });
document.querySelectorAll('.brush-btn').forEach((b) => { b.onclick = () => selectBrush(Number(b.dataset.brush)); });
$('btn-undo').onclick = undo;
$('btn-redo').onclick = redo;
$('btn-zoom-in').onclick = () => stepZoom(1, $('canvas-well').clientWidth / 2, $('canvas-well').clientHeight / 2);
$('btn-zoom-out').onclick = () => stepZoom(-1, $('canvas-well').clientWidth / 2, $('canvas-well').clientHeight / 2);
$('btn-zoom-fit').onclick = fitToView;
$('chk-grid').onchange = () => { state.showGrid = $('chk-grid').checked; redraw(); };

// Pixel-Perfect, Mirror X/Y, Onion Skin, Layers & In-Game Readability Controls
function syncStrokeModifiersUi() {
  const activeBtn = 'w-11 py-0.5 rounded bg-primary text-on-primary font-mono text-[10px] font-bold';
  const idleBtn = 'w-11 py-0.5 rounded bg-surface-container text-on-surface-variant font-mono text-[10px]';
  if ($('btn-pixel-perfect')) $('btn-pixel-perfect').className = state.pixelPerfect ? activeBtn : idleBtn;
  if ($('btn-mirror-x')) $('btn-mirror-x').className = state.mirrorX ? activeBtn : idleBtn;
  if ($('btn-mirror-y')) $('btn-mirror-y').className = state.mirrorY ? activeBtn : idleBtn;
}

$('btn-pixel-perfect').onclick = () => {
  state.pixelPerfect = !state.pixelPerfect;
  syncStrokeModifiersUi();
  $('lbl-rust-status').textContent = state.pixelPerfect
    ? '● Pincel Pixel-Perfect activado (limpia esquinas dobles L-jaggies)'
    : '○ Pincel Pixel-Perfect desactivado';
};
$('btn-mirror-x').onclick = () => {
  state.mirrorX = !state.mirrorX;
  syncStrokeModifiersUi();
  redraw();
};
$('btn-mirror-y').onclick = () => {
  state.mirrorY = !state.mirrorY;
  syncStrokeModifiersUi();
  redraw();
};
$('chk-onion-skin').onchange = () => {
  state.onionSkin = $('chk-onion-skin').checked;
  redraw();
};

// Layer actions
$('btn-layer-add').onclick = () => {
  if (!state.rgba || state.imgW === 0 || state.imgH === 0) return;
  pushUndo();
  const idx = state.activeLayerIdx + 1;
  const newLayer = {
    name: `Capa ${state.layers.length + 1}`,
    visible: true,
    opacity: 100,
    rgba: new Uint8ClampedArray(state.imgW * state.imgH * 4),
  };
  state.layers.splice(idx, 0, newLayer);
  state.activeLayerIdx = idx;
  compositeLayersToCanvas();
  renderLayersList();
  redraw();
  $('lbl-rust-status').textContent = `● Nueva capa '${newLayer.name}' añadida`;
};

$('btn-layer-del').onclick = () => {
  if (state.layers.length <= 1) {
    $('lbl-rust-status').textContent = '○ Debe quedar al menos 1 capa';
    return;
  }
  pushUndo();
  const removed = state.layers.splice(state.activeLayerIdx, 1)[0];
  state.activeLayerIdx = Math.max(0, Math.min(state.layers.length - 1, state.activeLayerIdx));
  compositeLayersToCanvas();
  renderLayersList();
  scheduleLightingRefresh(20);
  redraw();
  $('lbl-rust-status').textContent = `● Capa '${removed.name}' eliminada`;
};

$('btn-layer-up').onclick = () => {
  const i = state.activeLayerIdx;
  if (i >= state.layers.length - 1) return;
  pushUndo();
  const tmp = state.layers[i];
  state.layers[i] = state.layers[i + 1];
  state.layers[i + 1] = tmp;
  state.activeLayerIdx = i + 1;
  compositeLayersToCanvas();
  renderLayersList();
  scheduleLightingRefresh(20);
  redraw();
};

$('btn-layer-down').onclick = () => {
  const i = state.activeLayerIdx;
  if (i <= 0) return;
  pushUndo();
  const tmp = state.layers[i];
  state.layers[i] = state.layers[i - 1];
  state.layers[i - 1] = tmp;
  state.activeLayerIdx = i - 1;
  compositeLayersToCanvas();
  renderLayersList();
  scheduleLightingRefresh(20);
  redraw();
};

$('btn-layer-merge').onclick = () => {
  const i = state.activeLayerIdx;
  if (i <= 0 || state.layers.length < 2) {
    $('lbl-rust-status').textContent = '○ Selecciona una capa superior para combinar hacia abajo';
    return;
  }
  pushUndo();
  const top = state.layers[i];
  const bot = state.layers[i - 1];
  if (top.visible && top.opacity > 0) {
    const lOp = Math.min(100, Math.max(0, top.opacity)) / 100;
    const len = bot.rgba.length;
    for (let p = 0; p < len; p += 4) {
      const sa = (top.rgba[p + 3] / 255) * lOp;
      if (sa <= 0) continue;
      const da = bot.rgba[p + 3] / 255;
      const oa = sa + da * (1 - sa);
      if (oa <= 0) continue;
      const invOa = 1 / oa;
      bot.rgba[p] = Math.round((top.rgba[p] * sa + bot.rgba[p] * da * (1 - sa)) * invOa);
      bot.rgba[p + 1] = Math.round((top.rgba[p + 1] * sa + bot.rgba[p + 1] * da * (1 - sa)) * invOa);
      bot.rgba[p + 2] = Math.round((top.rgba[p + 2] * sa + bot.rgba[p + 2] * da * (1 - sa)) * invOa);
      bot.rgba[p + 3] = Math.round(oa * 255);
    }
  }
  state.layers.splice(i, 1);
  state.activeLayerIdx = i - 1;
  compositeLayersToCanvas();
  renderLayersList();
  scheduleLightingRefresh(20);
  redraw();
  $('lbl-rust-status').textContent = `● Capa combinada sobre '${bot.name}'`;
};

$('rng-layer-opacity').oninput = () => {
  const active = state.layers[state.activeLayerIdx];
  if (!active) return;
  active.opacity = Number($('rng-layer-opacity').value);
  $('val-layer-opacity').textContent = `${active.opacity}%`;
  compositeLayersToCanvas();
  renderLayersList();
  scheduleLightingRefresh(25);
  redraw();
};

// Interactive 2D Game Testbench & Readability Studio controls
function applyReadabilityPanelBounds() {
  const r = state.readability;
  const pip = $('readability-pip');
  if (!pip || !r.open || r.expanded) return;

  const vw = window.innerWidth;
  const vh = window.innerHeight;
  const defaultW = Math.min(440, Math.max(290, vw - 28));
  const w = Math.max(290, Math.min(vw - 16, r.panelWidth || defaultW));
  pip.style.width = `${Math.round(w)}px`;
  pip.classList.toggle('is-compact', w < 370);

  // Measure rendered height after width is applied so we can clamp cleanly
  const h = pip.offsetHeight || 340;
  let left = r.panelLeft;
  let top = r.panelTop;
  if (left === null || top === null) {
    const well = $('canvas-well');
    if (well) {
      const wr = well.getBoundingClientRect();
      left = wr.right - w - 12;
      top = wr.bottom - h - 12;
    } else {
      left = vw - w - 16;
      top = vh - h - 16;
    }
  }
  left = Math.max(8, Math.min(vw - w - 8, left));
  top = Math.max(8, Math.min(vh - h - 8, top));
  r.panelWidth = w;
  r.panelLeft = left;
  r.panelTop = top;
  pip.style.left = `${Math.round(left)}px`;
  pip.style.top = `${Math.round(top)}px`;
  pip.style.right = 'auto';
  pip.style.bottom = 'auto';
}

function setReadabilityScaleValue(nextScale, toast = false) {
  const r = state.readability;
  if (nextScale === 'auto') {
    r.scale = 'auto';
    if (toast) showReadabilityToast('Escala Auto');
  } else {
    const clamped = Math.max(0.4, Math.min(5.0, Math.round(Number(nextScale) * 20) / 20));
    r.scale = Number(clamped.toFixed(2));
    if (toast) showReadabilityToast(`Escala ${r.scale.toFixed(r.scale % 1 === 0 ? 0 : 1)}×`);
  }
  r.contrastThrottle = 0;
  syncReadabilityUi();
  renderReadabilityPreview();
}

function syncReadabilityUi() {
  const r = state.readability;
  const pip = $('readability-pip');
  const backdrop = $('readability-backdrop');
  if (!pip) return;

  pip.classList.toggle('hidden', !r.open);
  pip.classList.toggle('is-expanded', !!(r.open && r.expanded));
  backdrop?.classList.toggle('hidden', !(r.open && r.expanded));

  if (r.open && !r.expanded) {
    requestAnimationFrame(() => applyReadabilityPanelBounds());
  } else if (r.expanded) {
    pip.classList.remove('is-compact');
  }

  $('btn-toggle-readability').className = r.open
    ? 'inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded bg-primary text-on-primary text-[11px] font-semibold transition-colors'
    : 'inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded bg-surface-container-high border border-outline-variant text-[11px] font-semibold text-on-surface-variant hover:border-primary hover:text-on-surface transition-colors';

  if ($('btn-readability-play')) {
    $('btn-readability-play').textContent = r.playable ? '■ Jugando' : '▶ Jugar';
    $('btn-readability-play').className = r.playable
      ? 'px-2 py-0.5 rounded bg-primary text-on-primary text-[10px] font-bold transition-colors'
      : 'px-2 py-0.5 rounded bg-surface-container-high border border-outline-variant text-[10px] font-semibold text-on-surface hover:border-primary transition-colors';
  }
  if ($('btn-readability-patrol')) {
    $('btn-readability-patrol').className = r.patrol
      ? 'px-1.5 py-0.5 rounded bg-primary text-on-primary text-[10px] font-semibold transition-colors'
      : 'px-1.5 py-0.5 rounded bg-surface-container-lowest border border-outline-variant text-[10px] font-semibold text-on-surface-variant hover:text-on-surface transition-colors';
  }
  if ($('btn-readability-expand')) {
    $('btn-readability-expand').textContent = r.expanded ? '⤡' : '⤢';
    $('btn-readability-expand').title = r.expanded ? 'Volver a ventana flotante (Esc)' : 'Expandir a Teatro Jugable';
  }
  if ($('lbl-readability-mode')) {
    const modeTag = r.gameMode === 'topdown' ? 'RPG 8-DIR' : 'PLAT';
    $('lbl-readability-mode').textContent = r.playable
      ? `${modeTag} • WASD ACTIVO`
      : r.patrol
        ? `${modeTag} • PATRULLA`
        : state.mode === 'background'
          ? 'MUNDO 16:9 • 60 FPS'
          : `${modeTag} • WASD listo`;
  }
  $('readability-wasd-hud')?.classList.toggle('hidden', !r.playable);
  $('readability-crt-overlay')?.classList.toggle('hidden', !r.showCrt);

  document.querySelectorAll('.rgmode-btn').forEach((b) => {
    const active = b.dataset.rgmode === r.gameMode;
    b.className = `rgmode-btn px-1.5 py-0.5 rounded text-[10px] font-semibold transition-colors ${active ? 'bg-primary text-on-primary' : 'text-on-surface-variant hover:text-on-surface'}`;
  });

  const effScale = getEffectiveReadabilityScale();
  const rngScale = $('rng-readability-scale');
  if (rngScale) rngScale.value = String(Math.round(effScale * 100));
  if ($('lbl-readability-scale')) {
    $('lbl-readability-scale').textContent = r.scale === 'auto'
      ? `Auto`
      : `${effScale.toFixed(effScale % 1 === 0 ? 0 : 1)}×`;
  }

  document.querySelectorAll('.rscale-btn').forEach((b) => {
    const val = b.dataset.rscale === 'auto' ? 'auto' : Number(b.dataset.rscale);
    const active = val === 'auto' ? r.scale === 'auto' : (r.scale !== 'auto' && Math.abs(Number(r.scale) - val) < 0.05);
    const pad = val === 'auto' ? 'px-1.5' : 'px-1';
    b.className = `rscale-btn ${pad} py-0.5 rounded font-mono text-[10px] transition-colors ${active ? 'bg-primary text-on-primary font-bold' : 'text-on-surface-variant hover:text-on-surface'}`;
  });
  document.querySelectorAll('.rscene-btn').forEach((b) => {
    const active = b.dataset.rscene === r.scene;
    b.className = `rscene-btn py-1 rounded text-[10px] font-semibold transition-colors ${active ? 'bg-primary text-on-primary' : 'bg-surface-container-lowest text-on-surface-variant hover:text-on-surface'}`;
  });
  document.querySelectorAll('.rinspect-btn').forEach((b) => {
    const active = b.dataset.rinspect === r.inspect;
    b.className = `rinspect-btn px-1.5 py-0.5 rounded text-[10px] font-semibold transition-colors ${active ? 'bg-primary text-on-primary' : 'text-on-surface-variant hover:text-on-surface'}`;
  });

  const overlayActive = 'px-1.5 py-0.5 rounded bg-primary text-on-primary text-[10px] font-mono font-bold transition-colors';
  const overlayIdle = 'px-1.5 py-0.5 rounded bg-surface-container-lowest border border-outline-variant text-[10px] font-mono text-on-surface-variant hover:text-on-surface transition-colors';
  if ($('btn-readability-hud')) $('btn-readability-hud').className = r.showHud ? overlayActive : overlayIdle;
  if ($('btn-readability-hitbox')) $('btn-readability-hitbox').className = r.showHitbox ? overlayActive : overlayIdle;
  if ($('btn-readability-crt')) $('btn-readability-crt').className = r.showCrt ? overlayActive : overlayIdle;
  if ($('btn-readability-speed')) {
    $('btn-readability-speed').textContent = `⏱ ${r.timeScale}×`;
    $('btn-readability-speed').className = r.timeScale !== 1 ? overlayActive : overlayIdle;
  }
  syncWasdKeycapUi();
}

function setReadabilityOpen(open) {
  const r = state.readability;
  r.open = !!open;
  if (!r.open) {
    r.playable = false;
    r.expanded = false;
    stopReadabilityLoop();
  } else {
    r.contrastThrottle = 0;
    startReadabilityLoop();
  }
  syncReadabilityUi();
  if (r.open) renderReadabilityPreview();
}

function exportReadabilitySnapshot() {
  const rCanvas = $('readability-canvas');
  if (!rCanvas) return;
  const out = document.createElement('canvas');
  out.width = GAME_W * 3;
  out.height = GAME_H * 3;
  const octx = out.getContext('2d');
  octx.imageSmoothingEnabled = false;
  octx.drawImage(rCanvas, 0, 0, out.width, out.height);
  const a = document.createElement('a');
  a.download = `pixelar_vista_juego_${Date.now()}.png`;
  a.href = out.toDataURL('image/png');
  document.body.appendChild(a);
  a.click();
  a.remove();
  showReadabilityToast('Captura 960×540 guardada', 1.6);
}

$('btn-toggle-readability').onclick = () => setReadabilityOpen(!state.readability.open);
$('btn-close-readability').onclick = () => setReadabilityOpen(false);
$('readability-backdrop')?.addEventListener('click', () => {
  state.readability.expanded = false;
  syncReadabilityUi();
});
$('btn-readability-expand')?.addEventListener('click', () => {
  state.readability.expanded = !state.readability.expanded;
  syncReadabilityUi();
});
$('btn-readability-play')?.addEventListener('click', () => {
  const r = state.readability;
  r.playable = !r.playable;
  if (r.playable) {
    r.patrol = false;
    clearReadabilityKeys();
    showReadabilityToast(r.gameMode === 'topdown' ? 'WASD 8-Dir activado' : 'WASD + Espacio activado', 1.3);
  }
  syncReadabilityUi();
});
$('btn-readability-patrol')?.addEventListener('click', () => {
  const r = state.readability;
  r.patrol = !r.patrol;
  if (r.patrol) r.playable = false;
  syncReadabilityUi();
});
$('btn-readability-attack')?.addEventListener('click', () => {
  triggerReadabilityAttack();
});
$('btn-readability-hit')?.addEventListener('click', () => {
  triggerReadabilityHit();
});
$('btn-readability-snap')?.addEventListener('click', () => {
  exportReadabilitySnapshot();
});
$('btn-readability-hud')?.addEventListener('click', () => {
  state.readability.showHud = !state.readability.showHud;
  syncReadabilityUi();
});
$('btn-readability-hitbox')?.addEventListener('click', () => {
  state.readability.showHitbox = !state.readability.showHitbox;
  syncReadabilityUi();
});
$('btn-readability-crt')?.addEventListener('click', () => {
  state.readability.showCrt = !state.readability.showCrt;
  syncReadabilityUi();
});
$('btn-readability-speed')?.addEventListener('click', () => {
  const steps = [1, 0.5, 0.25, 1.5];
  const idx = steps.indexOf(state.readability.timeScale);
  state.readability.timeScale = steps[(idx + 1) % steps.length];
  showReadabilityToast(`Velocidad ${state.readability.timeScale}×`, 1.1);
  syncReadabilityUi();
});

document.querySelectorAll('.rgmode-btn').forEach((b) => {
  b.onclick = () => {
    const mode = b.dataset.rgmode || 'platformer';
    const r = state.readability;
    r.gameMode = mode;
    r.vx = 0;
    r.vy = 0;
    r.hopZ = 0;
    r.hopVz = 0;
    r.crouching = false;
    if (mode === 'topdown') {
      r.playerX = GAME_W / 2;
      r.playerY = GAME_H * 0.56;
      r.grounded = true;
      showReadabilityToast('Modo RPG Top-Down (WASD 8-Dir)', 1.4);
    } else {
      r.playerX = GAME_W / 2;
      r.playerY = GAME_GROUND_Y;
      r.grounded = true;
      showReadabilityToast('Modo Plataforma 2D (WASD + Doble Salto)', 1.4);
    }
    r.contrastThrottle = 0;
    syncReadabilityUi();
    renderReadabilityPreview();
  };
});

document.querySelectorAll('.rscale-btn').forEach((b) => {
  b.onclick = () => {
    const val = b.dataset.rscale === 'auto' ? 'auto' : (Number(b.dataset.rscale) || 2);
    setReadabilityScaleValue(val, true);
  };
});
$('rng-readability-scale')?.addEventListener('input', (e) => {
  setReadabilityScaleValue(Number(e.target.value) / 100, true);
});

document.querySelectorAll('.rinspect-btn').forEach((b) => {
  b.onclick = () => {
    state.readability.inspect = b.dataset.rinspect || 'normal';
    state.readability.contrastThrottle = 0;
    syncReadabilityUi();
    renderReadabilityPreview();
  };
});
document.querySelectorAll('.rscene-btn').forEach((b) => {
  b.onclick = () => {
    const sc = b.dataset.rscene;
    if (sc === 'custom') {
      if (state.readability.customBgImg && state.readability.scene !== 'custom') {
        state.readability.scene = 'custom';
        state.readability.contrastThrottle = 0;
        syncReadabilityUi();
        renderReadabilityPreview();
      } else {
        $('input-readability-bg')?.click();
      }
      return;
    }
    state.readability.scene = sc;
    state.readability.contrastThrottle = 0;
    syncReadabilityUi();
    renderReadabilityPreview();
  };
});
$('input-readability-bg')?.addEventListener('change', (e) => {
  const file = e.target.files?.[0];
  if (!file) return;
  if (state.readability.customBgUrl) {
    URL.revokeObjectURL(state.readability.customBgUrl);
  }
  const url = URL.createObjectURL(file);
  const img = new Image();
  img.onload = () => {
    state.readability.customBgUrl = url;
    state.readability.customBgImg = img;
    state.readability.scene = 'custom';
    state.readability.contrastThrottle = 0;
    syncReadabilityUi();
    renderReadabilityPreview();
  };
  img.src = url;
  e.target.value = '';
});

// Interactive On-Canvas Keyboard Keycaps (clickable + mouse-holdable + live key sync!)
document.querySelectorAll('.rwasd-key').forEach((btn) => {
  const keyName = btn.dataset.rkey;
  const setDown = (down) => {
    const r = state.readability;
    if (keyName === 'esc') {
      if (down) {
        r.playable = false;
        clearReadabilityKeys();
        syncReadabilityUi();
      }
      return;
    }
    if (down && !r.playable) {
      r.playable = true;
      r.patrol = false;
      syncReadabilityUi();
    }
    if (keyName in r.keys) {
      r.keys[keyName] = down;
      if (down && keyName === 'dash') triggerReadabilityDash();
      if (down && keyName === 'attack') triggerReadabilityAttack();
      if (down && keyName === 'hit') triggerReadabilityHit();
      syncWasdKeycapUi();
    }
  };
  btn.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    e.stopPropagation();
    btn.setPointerCapture(e.pointerId);
    setDown(true);
  });
  btn.addEventListener('pointerup', () => setDown(false));
  btn.addEventListener('pointercancel', () => setDown(false));
  btn.addEventListener('lostpointercapture', () => setDown(false));
});

// Direct Canvas Interaction: Drag Sprite Corners to Scale, Drag Sprite to Move, Wheel to Zoom, Click to Hop/Attack!
function hitTestReadabilitySprite(gx, gy) {
  const rect = state.readability.spriteRect;
  if (!rect) return { corner: null, inside: false };
  const corners = [
    { id: 'nw', x: rect.sx - 2, y: rect.sy - 2 },
    { id: 'ne', x: rect.sx + rect.dw + 2, y: rect.sy - 2 },
    { id: 'sw', x: rect.sx - 2, y: rect.sy + rect.dh + 2 },
    { id: 'se', x: rect.sx + rect.dw + 2, y: rect.sy + rect.dh + 2 },
  ];
  for (const c of corners) {
    if (Math.hypot(gx - c.x, gy - c.y) <= 8) {
      return { corner: c.id, inside: true };
    }
  }
  const inside = gx >= rect.sx - 3 && gx <= rect.sx + rect.dw + 3 && gy >= rect.sy - 3 && gy <= rect.sy + rect.dh + 3;
  return { corner: null, inside };
}

const rCanvasEl = $('readability-canvas');
if (rCanvasEl) {
  let dragStartScale = 2;
  let dragStartDist = 1;
  let dragAnchorX = 160;
  let dragAnchorY = 120;
  let dragOffX = 0;
  let dragOffY = 0;
  let lastGx = 0;
  let lastGy = 0;
  let lastMoveTs = 0;
  let movedEnough = false;

  const toGameCoords = (e) => {
    const rect = rCanvasEl.getBoundingClientRect();
    return {
      gx: ((e.clientX - rect.left) / rect.width) * GAME_W,
      gy: ((e.clientY - rect.top) / rect.height) * GAME_H,
    };
  };

  rCanvasEl.addEventListener('wheel', (e) => {
    e.preventDefault();
    const step = e.shiftKey ? 0.1 : 0.25;
    const cur = getEffectiveReadabilityScale();
    const next = cur + (e.deltaY < 0 ? step : -step);
    setReadabilityScaleValue(next, true);
  }, { passive: false });

  rCanvasEl.addEventListener('dblclick', (e) => {
    const { gx, gy } = toGameCoords(e);
    const hit = hitTestReadabilitySprite(gx, gy);
    if (hit.inside || hit.corner) {
      setReadabilityScaleValue('auto', true);
    }
  });

  rCanvasEl.addEventListener('pointermove', (e) => {
    const { gx, gy } = toGameCoords(e);
    const r = state.readability;
    r.lightX = gx;
    r.lightY = gy;
    r.lightHovering = true;

    if (r.spriteDragMode === 'scale') {
      const dist = Math.max(6, Math.hypot(gx - dragAnchorX, gy - dragAnchorY));
      const ratio = dist / Math.max(6, dragStartDist);
      setReadabilityScaleValue(dragStartScale * ratio, true);
      movedEnough = true;
      return;
    }
    if (r.spriteDragMode === 'move') {
      const now = performance.now();
      const dt = Math.max(0.012, (now - lastMoveTs) / 1000);
      const nx = Math.max(14, Math.min(GAME_W - 14, gx + dragOffX));
      const ny = Math.max(20, Math.min(r.gameMode === 'topdown' ? GAME_H - 8 : GAME_GROUND_Y, gy + dragOffY));
      r.vx = Math.max(-220, Math.min(220, (nx - r.playerX) / dt));
      r.vy = Math.max(-220, Math.min(220, (ny - r.playerY) / dt));
      r.playerX = nx;
      r.playerY = ny;
      r.hopZ = 0;
      r.grounded = r.gameMode === 'topdown' || ny >= GAME_GROUND_Y;
      lastGx = gx;
      lastGy = gy;
      lastMoveTs = now;
      movedEnough = true;
      return;
    }

    if (r.inspect === 'light') {
      r.hoverSprite = false;
      r.hoverCorner = null;
      rCanvasEl.style.cursor = 'crosshair';
      return;
    }

    const hit = hitTestReadabilitySprite(gx, gy);
    r.hoverSprite = hit.inside;
    r.hoverCorner = hit.corner;
    if (hit.corner === 'nw' || hit.corner === 'se') rCanvasEl.style.cursor = 'nwse-resize';
    else if (hit.corner === 'ne' || hit.corner === 'sw') rCanvasEl.style.cursor = 'nesw-resize';
    else if (hit.inside) rCanvasEl.style.cursor = 'grab';
    else rCanvasEl.style.cursor = 'pointer';
  });

  rCanvasEl.addEventListener('pointerleave', () => {
    const r = state.readability;
    r.lightHovering = false;
    if (!r.spriteDragMode) {
      r.hoverSprite = false;
      r.hoverCorner = null;
    }
  });

  rCanvasEl.addEventListener('pointerdown', (e) => {
    if (e.button !== 0) return;
    const { gx, gy } = toGameCoords(e);
    const r = state.readability;
    movedEnough = false;

    if (r.inspect === 'light') {
      r.lightX = gx;
      r.lightY = gy;
      return;
    }

    const hit = hitTestReadabilitySprite(gx, gy);
    if (hit.corner && r.spriteRect) {
      r.spriteDragMode = 'scale';
      r.hoverCorner = hit.corner;
      dragStartScale = getEffectiveReadabilityScale();
      dragAnchorX = r.spriteRect.cx;
      dragAnchorY = r.spriteRect.cy;
      dragStartDist = Math.max(8, Math.hypot(gx - dragAnchorX, gy - dragAnchorY));
      rCanvasEl.setPointerCapture(e.pointerId);
      return;
    }
    if (hit.inside) {
      r.spriteDragMode = 'move';
      r.patrol = false;
      dragOffX = r.playerX - gx;
      dragOffY = r.playerY - gy;
      lastGx = gx;
      lastGy = gy;
      lastMoveTs = performance.now();
      rCanvasEl.style.cursor = 'grabbing';
      rCanvasEl.setPointerCapture(e.pointerId);
      return;
    }

    // Quick interactive click on stage: face clicked direction & hop!
    r.facing = gx >= r.playerX ? 1 : -1;
    if (r.gameMode === 'topdown') {
      r.hopVz = 105;
      spawnDustBurst(r.playerX, r.playerY, 5);
    } else if (r.grounded) {
      r.vy = -132;
      r.vx = r.facing * 44;
      r.grounded = false;
      spawnDustBurst(r.playerX, r.playerY, 5);
    }
  });

  const endSpriteDrag = () => {
    const r = state.readability;
    if (!r.spriteDragMode) return;
    const wasMove = r.spriteDragMode === 'move';
    r.spriteDragMode = null;
    rCanvasEl.style.cursor = r.hoverSprite ? 'grab' : 'pointer';
    if (wasMove && !movedEnough) {
      triggerReadabilityAttack();
    }
  };
  rCanvasEl.addEventListener('pointerup', endSpriteDrag);
  rCanvasEl.addEventListener('pointercancel', endSpriteDrag);
}

// Drag-to-reposition floating PiP + Double-click to expand Theater mode
const rHandleEl = $('readability-drag-handle');
if (rHandleEl) {
  let dragPip = false;
  let dragDx = 0;
  let dragDy = 0;
  rHandleEl.addEventListener('dblclick', (e) => {
    if (e.target.closest('button')) return;
    state.readability.expanded = !state.readability.expanded;
    syncReadabilityUi();
  });
  rHandleEl.addEventListener('pointerdown', (e) => {
    if (e.target.closest('button')) return;
    const pip = $('readability-pip');
    if (!pip) return;
    const r = state.readability;
    if (r.expanded) {
      // Smoothly undock from Theater mode when user drags the header!
      const pRect = pip.getBoundingClientRect();
      r.expanded = false;
      r.panelWidth = pRect.width;
      r.panelLeft = pRect.left;
      r.panelTop = pRect.top;
      pip.classList.remove('is-expanded');
      $('readability-backdrop')?.classList.add('hidden');
      pip.style.width = `${Math.round(pRect.width)}px`;
      pip.style.left = `${Math.round(pRect.left)}px`;
      pip.style.top = `${Math.round(pRect.top)}px`;
      syncReadabilityUi();
    }
    const pRect = pip.getBoundingClientRect();
    dragPip = true;
    dragDx = e.clientX - pRect.left;
    dragDy = e.clientY - pRect.top;
    rHandleEl.setPointerCapture(e.pointerId);
  });
  rHandleEl.addEventListener('pointermove', (e) => {
    if (!dragPip) return;
    const pip = $('readability-pip');
    if (!pip) return;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const maxL = Math.max(8, vw - pip.offsetWidth - 8);
    const maxT = Math.max(8, vh - pip.offsetHeight - 8);
    const nx = Math.max(8, Math.min(maxL, e.clientX - dragDx));
    const ny = Math.max(8, Math.min(maxT, e.clientY - dragDy));
    state.readability.panelLeft = nx;
    state.readability.panelTop = ny;
    pip.style.left = `${Math.round(nx)}px`;
    pip.style.top = `${Math.round(ny)}px`;
  });
  rHandleEl.addEventListener('pointerup', () => { dragPip = false; });
  rHandleEl.addEventListener('pointercancel', () => { dragPip = false; });
}

// 8-Way Free Window Resize (Drag ANY Edge or Corner to Expand or Shrink Vista Juego!)
const rPipEl = $('readability-pip');
if (rPipEl) {
  let resizeDir = null;
  let startX = 0;
  let startY = 0;
  let startW = 440;
  let startH = 340;
  let startLeft = 0;
  let startTop = 0;
  let startRight = 0;
  let startBottom = 0;
  let startViewportW = 418;
  let startViewportH = 235;
  let chromeH = 105;
  let padX = 22;

  const badgeEl = $('readability-resize-badge');
  const finishWindowResize = () => {
    if (!resizeDir) return;
    resizeDir = null;
    rPipEl.classList.remove('is-resizing');
    badgeEl?.classList.add('hidden');
  };

  rPipEl.querySelectorAll('[data-rresize]').forEach((handle) => {
    handle.addEventListener('dblclick', (e) => {
      e.stopPropagation();
      const r = state.readability;
      r.expanded = false;
      r.panelWidth = 440;
      r.panelLeft = null;
      r.panelTop = null;
      syncReadabilityUi();
      showReadabilityToast('Tamaño restaurado (440px)', 1.2);
    });

    handle.addEventListener('pointerdown', (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      e.stopPropagation();
      const r = state.readability;
      const pRect = rPipEl.getBoundingClientRect();
      const vpWrap = $('readability-viewport-wrap');
      const vRect = vpWrap ? vpWrap.getBoundingClientRect() : pRect;

      // If currently in Theater modal, seamlessly detach into free-floating at current exact rect
      if (r.expanded) {
        r.expanded = false;
        rPipEl.classList.remove('is-expanded');
        $('readability-backdrop')?.classList.add('hidden');
        rPipEl.style.width = `${Math.round(pRect.width)}px`;
        rPipEl.style.left = `${Math.round(pRect.left)}px`;
        rPipEl.style.top = `${Math.round(pRect.top)}px`;
        r.panelWidth = pRect.width;
        r.panelLeft = pRect.left;
        r.panelTop = pRect.top;
        syncReadabilityUi();
      }

      resizeDir = handle.dataset.rresize;
      startX = e.clientX;
      startY = e.clientY;
      startW = pRect.width;
      startH = pRect.height;
      startLeft = pRect.left;
      startTop = pRect.top;
      startRight = pRect.right;
      startBottom = pRect.bottom;
      startViewportW = vRect.width;
      startViewportH = vRect.height;
      chromeH = Math.max(60, startH - startViewportH);
      padX = Math.max(0, startW - startViewportW);

      rPipEl.classList.add('is-resizing');
      handle.setPointerCapture(e.pointerId);
    });

    handle.addEventListener('pointermove', (e) => {
      if (!resizeDir) return;
      const dx = e.clientX - startX;
      const dy = e.clientY - startY;
      const hasE = resizeDir.includes('e');
      const hasW = resizeDir.includes('w');
      const hasS = resizeDir.includes('s');
      const hasN = resizeDir.includes('n');

      const wFromX = hasE ? (startW + dx) : hasW ? (startW - dx) : startW;
      const wFromY = hasS
        ? ((startViewportH + dy) * (16 / 9) + padX)
        : hasN
          ? ((startViewportH - dy) * (16 / 9) + padX)
          : startW;

      let targetW = startW;
      if ((hasE || hasW) && (hasN || hasS)) {
        targetW = Math.abs(wFromX - startW) >= Math.abs(wFromY - startW) ? wFromX : wFromY;
      } else if (hasE || hasW) {
        targetW = wFromX;
      } else {
        targetW = wFromY;
      }

      const vw = window.innerWidth;
      const vh = window.innerHeight;
      const maxWByWidth = vw - 16;
      const maxWByHeight = Math.max(300, (vh - 16 - chromeH) * (16 / 9) + padX);
      const maxW = Math.min(maxWByWidth, maxWByHeight);
      const clampedW = Math.max(290, Math.min(maxW, targetW));

      rPipEl.style.width = `${Math.round(clampedW)}px`;
      rPipEl.classList.toggle('is-compact', clampedW < 370);
      const newH = rPipEl.offsetHeight;

      let newLeft = hasW ? (startRight - clampedW) : startLeft;
      let newTop = hasN ? (startBottom - newH) : startTop;
      newLeft = Math.max(8, Math.min(vw - clampedW - 8, newLeft));
      newTop = Math.max(8, Math.min(vh - newH - 8, newTop));

      rPipEl.style.left = `${Math.round(newLeft)}px`;
      rPipEl.style.top = `${Math.round(newTop)}px`;
      rPipEl.style.right = 'auto';
      rPipEl.style.bottom = 'auto';

      state.readability.panelWidth = clampedW;
      state.readability.panelLeft = newLeft;
      state.readability.panelTop = newTop;

      if (badgeEl) {
        badgeEl.textContent = `${Math.round(clampedW)} × ${Math.round(newH)} px`;
        badgeEl.classList.remove('hidden');
      }
    });

    handle.addEventListener('pointerup', finishWindowResize);
    handle.addEventListener('pointercancel', finishWindowResize);
    handle.addEventListener('lostpointercapture', finishWindowResize);
  });

  window.addEventListener('resize', () => {
    if (state.readability.open && !state.readability.expanded) {
      applyReadabilityPanelBounds();
    }
  });
}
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
$('btn-delete-color').onclick = () => {
  deleteColorFromCanvas(state.primaryColor);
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
    if ($('lbl-sheet-grid-badge')) $('lbl-sheet-grid-badge').textContent = '0×0';
    return;
  }
  const fw = state.frames[0].w;
  const fh = state.frames[0].h;
  const { cols, rows } = computeSheetGridJs(n, fw, fh);
  const baseName = state.unityFilename
    .replace(/_sheet_\d+x\d+\.png$/i, '')
    .replace(/_\d+x\d+\.png$/i, '')
    .replace(/\.png$/i, '') || 'spr_anim';
  state.unityFilename = `${baseName}_sheet_${cols}x${rows}.png`;
  $('canvas-empty-hint').classList.add('hidden');
  $('lbl-canvas-meta').textContent = `${n} frames (${cols}×${rows}) • ${fw * cols}×${fh * rows} px • PPU ${state.cfg.pixels_per_unit}`;
  $('lbl-unity-name').textContent = `Unity: ${state.unityFilename}`;
  $('lbl-frame-counter').textContent = `Frame ${state.animIdx + 1} / ${n}`;
  if ($('lbl-sheet-grid-badge')) {
    $('lbl-sheet-grid-badge').textContent = `${cols}×${rows} • ${fw * cols}×${fh * rows}`;
  }
  renderAnimClipsList();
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
    const rawBuf = await invoke('process_current_image', { cfg: frameCfg });
    const { meta: res, payload } = decodeBinaryIpc(rawBuf);
    const newFrame = { w: res.width, h: res.height, rgba: new Uint8ClampedArray(payload) };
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
$('sel-fps').onchange = () => {
  state.cfg.anim_fps = parseInt($('sel-fps').value, 10) || 8;
  if (state.animTimer) startAnimation();
};
document.querySelectorAll('.sheet-layout-btn').forEach((b) => {
  b.onclick = () => {
    state.cfg.sheet_layout = b.dataset.slayout;
    syncSheetPackUi();
    updateSheetMetadata();
  };
});
$('inp-sheet-cols').onchange = () => {
  state.cfg.sheet_columns = Math.max(1, Math.min(32, Number($('inp-sheet-cols').value) || 4));
  syncSheetPackUi();
  updateSheetMetadata();
};
$('chk-export-anim-meta').onchange = () => {
  state.cfg.export_anim_meta = $('chk-export-anim-meta').checked;
  syncSheetPackUi();
};
$('chk-anim-loop').onchange = () => {
  state.cfg.anim_loop = $('chk-anim-loop').checked;
};
$('btn-add-anim-clip').onclick = () => {
  const n = Math.max(1, state.frames.length);
  const fps = parseInt($('sel-fps').value, 10) || state.cfg.anim_fps || 8;
  const defaults = ['idle', 'walk', 'attack', 'jump', 'hit', 'death'];
  const nextName = defaults[state.animClips.length] || `clip_${state.animClips.length + 1}`;
  const prevEnd = state.animClips.length ? Math.min(n - 1, state.animClips[state.animClips.length - 1].to + 1) : 0;
  state.animClips.push({
    name: nextName,
    from: prevEnd,
    to: n - 1,
    fps,
    loop_time: state.cfg.anim_loop !== false,
  });
  renderAnimClipsList();
};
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
    seamless_x: false,
    seamless_y: false,
    seamless_blend: 20,
    sheet_layout: 'horizontal',
    sheet_columns: 4,
    export_anim_meta: true,
    anim_fps: 8,
    anim_loop: true,
    lighting: defaultLightingCfg(),
  };
  syncUiFromConfig();
  scheduleProcess(5);
};

// Keyboard shortcuts
window.addEventListener('keydown', (e) => {
  if ((e.ctrlKey || e.metaKey) && (e.key === ',' || e.key.toLowerCase() === 'k')) {
    e.preventDefault();
    toggleSettingsModal('appearance');
    return;
  }
  if (e.key === 'Escape' && state.settingsOpen) {
    e.preventDefault();
    closeSettingsModal();
    return;
  }
  if (state.settingsOpen) return;
  if (['INPUT', 'TEXTAREA', 'SELECT'].includes(document.activeElement?.tagName)) return;

  // Interactive Playtest controls inside Vista Juego (instant WASD / Arrows — zero friction!)
  if (state.view === 'editor' && state.readability.open && !(e.ctrlKey || e.metaKey || e.altKey)) {
    const r = state.readability;
    const rk = e.key.toLowerCase();
    if (e.key === 'Escape' && (r.playable || r.expanded)) {
      e.preventDefault();
      if (r.playable) {
        r.playable = false;
        clearReadabilityKeys();
      } else if (r.expanded) {
        r.expanded = false;
      }
      syncReadabilityUi();
      return;
    }

    // Pressing WASD or Arrows while Vista Juego is open immediately activates playable mode!
    const isMoveKey = rk === 'a' || rk === 'd' || rk === 'w' || rk === 's'
      || e.key === 'ArrowLeft' || e.key === 'ArrowRight' || e.key === 'ArrowUp' || e.key === 'ArrowDown';
    if (isMoveKey) {
      e.preventDefault();
      if (!r.playable) {
        r.playable = true;
        r.patrol = false;
        syncReadabilityUi();
      }
      if (rk === 'a' || e.key === 'ArrowLeft') r.keys.left = true;
      if (rk === 'd' || e.key === 'ArrowRight') r.keys.right = true;
      if (rk === 'w' || e.key === 'ArrowUp') r.keys.up = true;
      if (rk === 's' || e.key === 'ArrowDown') r.keys.down = true;
      syncWasdKeycapUi();
      return;
    }

    if (r.playable) {
      if (e.key === ' ') {
        e.preventDefault();
        r.keys.jump = true;
        syncWasdKeycapUi();
        return;
      }
      if (e.key === 'Shift') {
        e.preventDefault();
        r.keys.dash = true;
        triggerReadabilityDash();
        syncWasdKeycapUi();
        return;
      }
      if (rk === 'q') {
        e.preventDefault();
        r.keys.attack = true;
        triggerReadabilityAttack();
        syncWasdKeycapUi();
        return;
      }
      if (rk === 'f') {
        e.preventDefault();
        r.keys.hit = true;
        triggerReadabilityHit();
        syncWasdKeycapUi();
        return;
      }
      if (e.key === '+' || e.key === '=') {
        e.preventDefault();
        setReadabilityScaleValue(getEffectiveReadabilityScale() + 0.25, true);
        return;
      }
      if (e.key === '-' || e.key === '_') {
        e.preventDefault();
        setReadabilityScaleValue(getEffectiveReadabilityScale() - 0.25, true);
        return;
      }
    }
  }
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
  else if (k === 'p') $('btn-pixel-perfect').click();
  else if (k === 'o' && state.mode === 'sheet') { $('chk-onion-skin').checked = !state.onionSkin; $('chk-onion-skin').onchange(); }
  else if (k === 'x') $('btn-swap-colors').click();
  else if (k === 'escape') { state.selection = null; updateSelectionLabel(); redraw(); }
  else if (['1', '2', '3'].includes(k)) selectBrush(Number(k));
});

window.addEventListener('keyup', (e) => {
  const rk = e.key.toLowerCase();
  const k = state.readability.keys;
  let changed = false;
  if (rk === 'a' || e.key === 'ArrowLeft') { k.left = false; changed = true; }
  if (rk === 'd' || e.key === 'ArrowRight') { k.right = false; changed = true; }
  if (rk === 'w' || e.key === 'ArrowUp') { k.up = false; changed = true; }
  if (rk === 's' || e.key === 'ArrowDown') { k.down = false; changed = true; }
  if (e.key === ' ') { k.jump = false; changed = true; }
  if (e.key === 'Shift') { k.dash = false; changed = true; }
  if (rk === 'q') { k.attack = false; changed = true; }
  if (rk === 'f') { k.hit = false; changed = true; }
  if (changed) syncWasdKeycapUi();
});

window.addEventListener('blur', () => {
  clearReadabilityKeys();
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

  // Sync Settings Modal AI pane
  if ($('pref-ai-provider')) {
    $('pref-ai-provider').value = st.provider || 'gemini';
    $('pref-ai-model').value = st.model || AI_PROVIDER_DEFAULTS[$('pref-ai-provider').value]?.model || '';
    $('pref-ai-base-url').value = st.base_url || '';
    updatePrefAiProviderUi(false);
    if (st.has_api_key) {
      $('pref-ai-key').value = '';
      $('pref-ai-key').placeholder = 'API Key guardada localmente (vacío para conservarla)';
    }
    const badge = $('pref-ai-status-badge');
    if (badge) {
      badge.textContent = st.configured ? `● Conectado (${st.provider} • ${st.model})` : '○ Sin conectar (BYOK)';
      badge.className = st.configured ? 'font-mono text-[11px] text-primary' : 'font-mono text-[11px] text-secondary';
    }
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
      const edited = b64ToBytes(res.rgba_b64);
      if (state.mode === 'sheet') {
        state.rgba = edited;
        if (state.frames[state.animIdx]) {
          state.frames[state.animIdx].rgba = new Uint8ClampedArray(state.rgba);
        }
      } else {
        getActiveLayerRgba().set(edited);
        compositeLayersToCanvas();
      }
      if (res.palette) {
        state.spritePalette = res.palette;
        renderSwatches();
      }
      scheduleLightingRefresh(20);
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
const FONT_THEMES = ['pixel', 'geist', 'engine'];
const UI_SCALES = ['compact', 'normal', 'comfortable'];
const CB_THEMES = ['auto', 'dark', 'neutral', 'light'];
const CB_SIZES = ['sm', 'md', 'lg'];
const GRID_ALPHAS = ['subtle', 'medium', 'strong'];

let settingsFeedbackTimer = null;
function flashSettingsSaved(msg = '✓ Preferencia aplicada') {
  const el = $('lbl-settings-feedback');
  if (!el) return;
  el.textContent = msg;
  clearTimeout(settingsFeedbackTimer);
  settingsFeedbackTimer = setTimeout(() => {
    el.textContent = '● Guardado automático local';
  }, 1800);
}

function persistPrefs() {
  try {
    localStorage.setItem('pixelar_prefs', JSON.stringify(state.prefs));
    localStorage.setItem('pixelar_font_theme', state.prefs.fontTheme);
  } catch (_) {}
}

function setPillActive(selector, attrName, activeVal) {
  document.querySelectorAll(selector).forEach((btn) => {
    const active = btn.getAttribute(attrName) === String(activeVal);
    btn.classList.toggle('bg-primary', active);
    btn.classList.toggle('text-on-primary', active);
    btn.classList.toggle('font-semibold', active);
    btn.classList.toggle('text-on-surface-variant', !active);
    if (btn.classList.contains('cb-theme-btn')) {
      btn.classList.toggle('bg-surface-container-low', !active);
      btn.classList.toggle('border', !active);
      btn.classList.toggle('border-outline-variant', !active);
    }
    btn.setAttribute('aria-pressed', active ? 'true' : 'false');
  });
}

function applyAllPrefsToDom() {
  const p = state.prefs;
  const colorKey = COLOR_THEMES[p.colorTheme] ? p.colorTheme : 'emerald';
  const tm = COLOR_THEMES[colorKey];
  const font = FONT_THEMES.includes(p.fontTheme) ? p.fontTheme : 'pixel';
  const scale = UI_SCALES.includes(p.uiScale) ? p.uiScale : 'normal';
  const cbTheme = CB_THEMES.includes(p.cbTheme) ? p.cbTheme : 'auto';
  const cbSize = CB_SIZES.includes(p.cbSize) ? p.cbSize : 'md';

  p.colorTheme = colorKey;
  if (tm.scheme === 'dark') p.lastDarkTheme = colorKey;
  else p.lastLightTheme = colorKey;

  state.fontTheme = font;
  const root = document.documentElement;
  root.setAttribute('data-color-theme', colorKey);
  root.setAttribute('data-theme-scheme', tm.scheme);
  root.classList.toggle('dark', tm.scheme === 'dark');
  root.setAttribute('data-font-theme', font);
  root.setAttribute('data-ui-scale', scale);
  root.setAttribute('data-cb-theme', cbTheme);
  root.setAttribute('data-cb-size', cbSize);

  // Highlight active color theme card & update header scheme button
  document.querySelectorAll('.color-theme-btn').forEach((card) => {
    const active = card.dataset.setTheme === colorKey;
    card.classList.toggle('bg-surface-container', active);
    card.classList.toggle('border-primary', active);
    card.classList.toggle('bg-surface-container-low', !active);
    card.classList.toggle('border-outline-variant', !active);
    card.setAttribute('aria-pressed', active ? 'true' : 'false');
    const modeTag = card.querySelector('div > span:last-child');
    if (modeTag) {
      modeTag.classList.toggle('text-primary', active);
      modeTag.classList.toggle('text-on-surface-variant', !active);
    }
  });

  if ($('lbl-active-theme-badge')) {
    $('lbl-active-theme-badge').textContent = `${tm.scheme === 'light' ? 'Claro' : 'Oscuro'} • ${tm.label}`;
  }
  if ($('btn-settings-quick-scheme')) {
    $('btn-settings-quick-scheme').textContent = tm.scheme === 'light' ? '☾ Modo Oscuro' : '☀ Modo Claro';
  }

  // Highlight active font card in Preferences
  document.querySelectorAll('.font-theme-btn').forEach((card) => {
    const active = card.dataset.setFont === font;
    card.classList.toggle('bg-surface-container', active);
    card.classList.toggle('border-primary', active);
    card.classList.toggle('bg-surface-container-low', !active);
    card.classList.toggle('border-outline-variant', !active);
    card.setAttribute('aria-pressed', active ? 'true' : 'false');
    const badge = card.querySelector('div > span:last-child');
    if (badge) {
      badge.classList.toggle('text-primary', active);
      badge.classList.toggle('text-on-surface-variant', !active);
    }
  });

  setPillActive('.ui-scale-btn', 'data-ui-scale', scale);
  setPillActive('.cb-theme-btn', 'data-cb-theme', cbTheme);
  setPillActive('.cb-size-btn', 'data-cb-size', cbSize);
  setPillActive('.grid-alpha-btn', 'data-grid-alpha', GRID_ALPHAS.includes(p.gridAlpha) ? p.gridAlpha : 'subtle');
}

function applyColorTheme(themeKey) {
  const next = COLOR_THEMES[themeKey] ? themeKey : 'emerald';
  state.prefs.colorTheme = next;
  if (COLOR_THEMES[next].scheme === 'dark') state.prefs.lastDarkTheme = next;
  else state.prefs.lastLightTheme = next;
  persistPrefs();
  applyAllPrefsToDom();
  redraw();
  flashSettingsSaved(`✓ Tema: ${COLOR_THEMES[next].label}`);
}

function toggleLightDarkScheme() {
  const cur = activeThemeMeta();
  const target = cur.scheme === 'light'
    ? (COLOR_THEMES[state.prefs.lastDarkTheme]?.scheme === 'dark' ? state.prefs.lastDarkTheme : 'emerald')
    : (COLOR_THEMES[state.prefs.lastLightTheme]?.scheme === 'light' ? state.prefs.lastLightTheme : 'light');
  applyColorTheme(target);
}

function applyFontTheme(theme) {
  const next = FONT_THEMES.includes(theme) ? theme : 'pixel';
  state.prefs.fontTheme = next;
  persistPrefs();
  applyAllPrefsToDom();
  flashSettingsSaved('✓ Tipografía actualizada');
}

function updatePrefAiProviderUi(overrideModel = false) {
  const sel = $('pref-ai-provider');
  if (!sel) return;
  const meta = AI_PROVIDER_DEFAULTS[sel.value] || AI_PROVIDER_DEFAULTS.gemini;
  $('pref-ai-url-wrap')?.classList.toggle('hidden', !meta.showUrl);
  if ($('pref-ai-key') && !$('pref-ai-key').placeholder.includes('guardada')) {
    $('pref-ai-key').placeholder = meta.keyPlaceholder;
  }
  if (overrideModel || !$('pref-ai-model').value.trim()) {
    $('pref-ai-model').value = meta.model;
  }
}

function syncSettingsModalUi() {
  applyAllPrefsToDom();
  if ($('pref-chk-grid')) $('pref-chk-grid').checked = !!state.showGrid;
  if ($('pref-chk-pp')) $('pref-chk-pp').checked = !!state.pixelPerfect;
  if ($('pref-sel-undo')) $('pref-sel-undo').value = String(state.prefs.maxUndo || 40);
  if ($('pref-sel-fps')) $('pref-sel-fps').value = String(state.prefs.defaultFps || 8);
  if ($('pref-unity-path')) {
    $('pref-unity-path').textContent = state.unityExportDir || 'Sin configurar (pedirá carpeta al exportar)';
  }
  if ($('pref-godot-path')) {
    $('pref-godot-path').textContent = state.godotExportDir || 'Sin configurar (pedirá carpeta al exportar)';
  }
}

function switchSettingsTab(tabName) {
  const next = ['appearance', 'editor', 'export', 'ai', 'shortcuts'].includes(tabName) ? tabName : 'appearance';
  state.settingsTab = next;
  document.querySelectorAll('.settings-tab-btn').forEach((btn) => {
    const active = btn.dataset.settingsTab === next;
    btn.classList.toggle('bg-primary', active);
    btn.classList.toggle('text-on-primary', active);
    btn.classList.toggle('text-on-surface-variant', !active);
    btn.classList.toggle('hover:bg-surface-container-high', !active);
    btn.classList.toggle('hover:text-on-surface', !active);
  });
  document.querySelectorAll('.settings-pane').forEach((pane) => {
    pane.classList.toggle('hidden', pane.dataset.settingsPane !== next);
  });
}

function openSettingsModal(tabName = state.settingsTab || 'appearance') {
  syncSettingsModalUi();
  switchSettingsTab(tabName);
  state.settingsOpen = true;
  $('settings-modal')?.classList.remove('hidden');
}

function closeSettingsModal() {
  state.settingsOpen = false;
  $('settings-modal')?.classList.add('hidden');
}

function toggleSettingsModal(defaultTab = 'appearance') {
  if (state.settingsOpen) closeSettingsModal();
  else openSettingsModal(defaultTab);
}

function wireSettingsModal() {
  document.querySelectorAll('[data-open-settings]').forEach((btn) => {
    btn.addEventListener('click', () => openSettingsModal(btn.dataset.openSettings || 'appearance'));
  });
  $('btn-settings-close')?.addEventListener('click', closeSettingsModal);
  $('btn-settings-done')?.addEventListener('click', closeSettingsModal);
  $('settings-modal')?.addEventListener('click', (e) => {
    if (e.target === $('settings-modal')) closeSettingsModal();
  });

  document.querySelectorAll('.settings-tab-btn').forEach((btn) => {
    btn.addEventListener('click', () => switchSettingsTab(btn.dataset.settingsTab));
  });

  document.querySelectorAll('.color-theme-btn').forEach((btn) => {
    btn.addEventListener('click', () => applyColorTheme(btn.dataset.setTheme));
  });

  $('btn-settings-quick-scheme')?.addEventListener('click', toggleLightDarkScheme);

  document.querySelectorAll('.font-theme-btn').forEach((btn) => {
    btn.addEventListener('click', () => applyFontTheme(btn.dataset.setFont));
  });

  document.querySelectorAll('.ui-scale-btn').forEach((btn) => {
    btn.addEventListener('click', () => {
      state.prefs.uiScale = btn.dataset.uiScale;
      persistPrefs();
      applyAllPrefsToDom();
      resizeCanvasToWell();
      flashSettingsSaved('✓ Escala de interfaz aplicada');
    });
  });

  document.querySelectorAll('.cb-theme-btn').forEach((btn) => {
    btn.addEventListener('click', () => {
      state.prefs.cbTheme = btn.dataset.cbTheme;
      persistPrefs();
      applyAllPrefsToDom();
      redraw();
      flashSettingsSaved('✓ Damero de transparencia actualizado');
    });
  });

  document.querySelectorAll('.cb-size-btn').forEach((btn) => {
    btn.addEventListener('click', () => {
      state.prefs.cbSize = btn.dataset.cbSize;
      persistPrefs();
      applyAllPrefsToDom();
      flashSettingsSaved('✓ Tamaño de damero actualizado');
    });
  });

  document.querySelectorAll('.grid-alpha-btn').forEach((btn) => {
    btn.addEventListener('click', () => {
      state.prefs.gridAlpha = btn.dataset.gridAlpha;
      persistPrefs();
      applyAllPrefsToDom();
      redraw();
      flashSettingsSaved('✓ Intensidad de grilla actualizada');
    });
  });

  $('pref-chk-grid')?.addEventListener('change', (e) => {
    const on = e.target.checked;
    state.prefs.defaultGrid = on;
    state.showGrid = on;
    if ($('chk-grid')) $('chk-grid').checked = on;
    persistPrefs();
    redraw();
    flashSettingsSaved('✓ Grilla actualizada');
  });

  $('pref-chk-pp')?.addEventListener('change', (e) => {
    const on = e.target.checked;
    state.prefs.defaultPixelPerfect = on;
    state.pixelPerfect = on;
    syncStrokeModifiersUi();
    persistPrefs();
    flashSettingsSaved('✓ Pincel Pixel-Perfect actualizado');
  });

  $('pref-sel-undo')?.addEventListener('change', (e) => {
    state.prefs.maxUndo = Number(e.target.value) || 40;
    persistPrefs();
    flashSettingsSaved(`✓ Historial Undo: ${state.prefs.maxUndo} pasos`);
  });

  $('pref-sel-fps')?.addEventListener('change', (e) => {
    const fps = Number(e.target.value) || 8;
    state.prefs.defaultFps = fps;
    if ($('sel-fps')) {
      $('sel-fps').value = String(fps);
      $('sel-fps').dispatchEvent(new Event('change'));
    }
    persistPrefs();
    flashSettingsSaved(`✓ Animación base: ${fps} FPS`);
  });

  $('pref-btn-pick-unity')?.addEventListener('click', async () => {
    const dir = await dialog().open({ directory: true, title: 'Elegir carpeta Assets/Sprites/PixelArt/ de tu proyecto Unity 6' });
    if (!dir) return;
    state.unityExportDir = dir;
    localStorage.setItem('pixelar_unity_dir', dir);
    $('home-unity-path').textContent = dir;
    syncSettingsModalUi();
    flashSettingsSaved('✓ Ruta de Unity 6 guardada');
  });

  $('pref-btn-clear-unity')?.addEventListener('click', () => {
    state.unityExportDir = '';
    localStorage.removeItem('pixelar_unity_dir');
    refreshHomeInfo();
    syncSettingsModalUi();
    flashSettingsSaved('✓ Ruta de Unity limpiada');
  });

  $('pref-btn-pick-godot')?.addEventListener('click', async () => {
    const dir = await dialog().open({ directory: true, title: 'Elegir carpeta destino en tu proyecto Godot 4 (ej. res://assets/sprites/)' });
    if (!dir) return;
    state.godotExportDir = dir;
    localStorage.setItem('pixelar_godot_dir', dir);
    syncSettingsModalUi();
    flashSettingsSaved('✓ Ruta de Godot 4 guardada');
  });

  $('pref-btn-clear-godot')?.addEventListener('click', () => {
    state.godotExportDir = '';
    localStorage.removeItem('pixelar_godot_dir');
    syncSettingsModalUi();
    flashSettingsSaved('✓ Ruta de Godot limpiada');
  });

  $('pref-btn-clear-recents')?.addEventListener('click', () => {
    localStorage.removeItem('pixelar_recents');
    refreshHomeInfo();
    flashSettingsSaved('✓ Historial reciente limpiado');
  });

  $('pref-ai-provider')?.addEventListener('change', () => updatePrefAiProviderUi(true));
  $('pref-btn-save-ai')?.addEventListener('click', async () => {
    try {
      const st = await invoke('save_ai_config', {
        input: {
          provider: $('pref-ai-provider').value,
          api_key: $('pref-ai-key').value,
          model: $('pref-ai-model').value,
          base_url: $('pref-ai-base-url').value || null,
        },
      });
      applyAiStatusUi(st);
      flashSettingsSaved(st.configured ? `✓ IA conectada (${st.provider})` : '⚠ Falta API Key o URL');
    } catch (err) {
      flashSettingsSaved(`⚠ Error IA: ${err}`);
    }
  });

  $('btn-settings-reset')?.addEventListener('click', () => {
    state.prefs = { ...DEFAULT_PREFS };
    state.showGrid = DEFAULT_PREFS.defaultGrid;
    state.pixelPerfect = DEFAULT_PREFS.defaultPixelPerfect;
    if ($('chk-grid')) $('chk-grid').checked = state.showGrid;
    if ($('sel-fps')) $('sel-fps').value = String(DEFAULT_PREFS.defaultFps);
    syncStrokeModifiersUi();
    persistPrefs();
    syncSettingsModalUi();
    resizeCanvasToWell();
    redraw();
    flashSettingsSaved('✓ Ajustes restablecidos');
  });
}

applyAllPrefsToDom();

window.addEventListener('DOMContentLoaded', () => {
  if ($('chk-grid')) $('chk-grid').checked = !!state.showGrid;
  if ($('sel-fps') && state.prefs.defaultFps) $('sel-fps').value = String(state.prefs.defaultFps);
  wireSettingsModal();
  syncSettingsModalUi();
  syncUiFromConfig();
  syncStrokeModifiersUi();
  syncReadabilityUi();
  renderSwatches();
  loadPresetsAndPalettes();
  loadAiConfigStatus();
  showView('home');
});
