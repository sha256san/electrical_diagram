// Kairozu Web Studio — Powered by Rust WebAssembly core (model / symbols / dsl / export)

const GRID_PIXELS = 20.0;
const ROTATIONS = ["R0", "R45", "R90", "R135", "R180", "R225", "R270", "R315"];
const ROT_DEG = { R0: 0, R45: 45, R90: 90, R135: 135, R180: 180, R225: 225, R270: 270, R315: 315 };

const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8");

class WasmEngine {
  constructor(instance) {
    this.exports = instance.exports;
    this.memory = instance.exports.memory;
  }

  static async load(url) {
    const resp = await fetch(url);
    if (!resp.ok) {
      throw new Error(`WASM の読み込みに失敗しました (${resp.status})`);
    }
    let result;
    if (WebAssembly.instantiateStreaming) {
      try {
        result = await WebAssembly.instantiateStreaming(resp.clone(), {});
      } catch {
        const bytes = await resp.arrayBuffer();
        result = await WebAssembly.instantiate(bytes, {});
      }
    } else {
      const bytes = await resp.arrayBuffer();
      result = await WebAssembly.instantiate(bytes, {});
    }
    return new WasmEngine(result.instance);
  }

  call(op, payload = {}) {
    const opBytes = encoder.encode(op);
    const reqBytes = encoder.encode(JSON.stringify(payload));
    const opPtr = this.exports.wasm_alloc(opBytes.length);
    const reqPtr = this.exports.wasm_alloc(reqBytes.length);

    new Uint8Array(this.memory.buffer, opPtr, opBytes.length).set(opBytes);
    new Uint8Array(this.memory.buffer, reqPtr, reqBytes.length).set(reqBytes);

    const packed = this.exports.wasm_call(opPtr, opBytes.length, reqPtr, reqBytes.length);
    this.exports.wasm_free(opPtr, opBytes.length);
    this.exports.wasm_free(reqPtr, reqBytes.length);

    const outPtr = Number(packed >> 32n);
    const outLen = Number(packed & 0xffffffffn);
    const outCopy = new Uint8Array(this.memory.buffer, outPtr, outLen).slice();
    this.exports.wasm_free(outPtr, outLen);

    return JSON.parse(decoder.decode(outCopy));
  }
}

// Application state
const state = {
  wasm: null,
  samples: [],
  categories: [],
  catalog: [],
  catalogByKind: new Map(),

  circuit: null,
  scene: null,
  undoStack: [],
  redoStack: [],

  viewport: {
    panX: 60,
    panY: 60,
    zoom: 1.15,
    showGrid: true,
  },

  tool: { mode: "Select", kind: null, rotation: "R0", flip: false },
  paletteFilter: null,
  wireDiagonal: false,
  shiftHeld: false,

  selectedComponents: new Set(),
  selectedWires: new Set(),
  clipboard: { components: [], wires: [] },

  activeWire: [],
  wireStartedFromSelect: false,
  wireDragStart: null,

  drag: null, // { type: 'pan' | 'move' | 'marquee', ... }
  hoverGrid: { x: 8, y: 8 },
  hoverPin: null,

  dslError: null,
  suppressEditorEvent: false,
  lastEditFromCode: false,
  showDslHelp: false,
  statusMessage: "準備完了 — 左パレットから素子を配置、または右エディタで専用コードを直接編集できます",
};

// DOM references
const dom = {
  canvasContainer: document.getElementById("canvas-container"),
  canvas: document.getElementById("schematic-canvas"),
  modeBanner: document.getElementById("mode-banner"),
  loadingOverlay: document.getElementById("loading-overlay"),

  btnNew: document.getElementById("btn-new"),
  btnOpen: document.getElementById("btn-open"),
  fileOpenInput: document.getElementById("file-open-input"),
  btnSaveKrz: document.getElementById("btn-save-krz"),
  btnSaveJson: document.getElementById("btn-save-json"),
  btnUndo: document.getElementById("btn-undo"),
  btnRedo: document.getElementById("btn-redo"),

  btnStandard: document.getElementById("btn-standard"),
  btnGrid: document.getElementById("btn-grid"),
  btnZoomOut: document.getElementById("btn-zoom-out"),
  btnFit: document.getElementById("btn-fit"),
  btnZoomIn: document.getElementById("btn-zoom-in"),
  btnExpSvg: document.getElementById("btn-exp-svg"),
  btnExpPng: document.getElementById("btn-exp-png"),

  toolSelect: document.getElementById("tool-select"),
  toolWire: document.getElementById("tool-wire"),
  toolWireDiag: document.getElementById("tool-wire-diag"),
  btnRot: document.getElementById("btn-rot"),
  btnRot45: document.getElementById("btn-rot-45"),
  btnFlip: document.getElementById("btn-flip"),
  btnDup: document.getElementById("btn-dup"),
  btnDel: document.getElementById("btn-del"),

  sampleButtons: document.getElementById("sample-buttons"),
  categoryPills: document.getElementById("category-pills"),
  paletteList: document.getElementById("palette-list"),

  rightSplitter: document.getElementById("right-splitter"),
  rightPane: document.getElementById("right-pane"),
  codeEditor: document.getElementById("code-editor"),
  syncBadge: document.getElementById("sync-badge"),
  btnFormatDsl: document.getElementById("btn-format-dsl"),
  btnDslHelp: document.getElementById("btn-dsl-help"),
  dslHelpPanel: document.getElementById("dsl-help-panel"),
  dslErrorBar: document.getElementById("dsl-error-bar"),
  inspectorBody: document.getElementById("inspector-body"),

  statusMessage: document.getElementById("status-message"),
  statusCoords: document.getElementById("status-coords"),
  statusStandard: document.getElementById("status-standard"),
  statusZoom: document.getElementById("status-zoom"),
};

const ctx2d = dom.canvas.getContext("2d");

// Helper utilities
function cloneCircuit(c) {
  return JSON.parse(JSON.stringify(c));
}

function rotStep(rot, deltaSteps) {
  const idx = ROTATIONS.indexOf(rot);
  const next = (((idx < 0 ? 0 : idx) + deltaSteps) % 8 + 8) % 8;
  return ROTATIONS[next];
}

function stdDisplayName(std) {
  return std === "Ansi" ? "旧JIS / ANSI" : "新JIS / IEC";
}

function sanitizeFilename(title) {
  const cleaned = (title || "circuit").replace(/[\\/:*?"<>|]/g, "_").trim();
  return cleaned || "circuit";
}

function vpScale() {
  return GRID_PIXELS * state.viewport.zoom;
}

function gridToCanvasPx(gx, gy) {
  const s = vpScale();
  return [state.viewport.panX + gx * s, state.viewport.panY + gy * s];
}

function canvasPxToGridF32(lx, ly) {
  const s = Math.max(vpScale(), 1.0);
  return [(lx - state.viewport.panX) / s, (ly - state.viewport.panY) / s];
}

function canvasPxToSnappedGrid(lx, ly) {
  const [gx, gy] = canvasPxToGridF32(lx, ly);
  return { x: Math.round(gx), y: Math.round(gy) };
}

function zoomAround(factor, lx, ly) {
  const [gx, gy] = canvasPxToGridF32(lx, ly);
  state.viewport.zoom = Math.max(0.35, Math.min(3.5, state.viewport.zoom * factor));
  const ns = vpScale();
  state.viewport.panX = lx - gx * ns;
  state.viewport.panY = ly - gy * ns;
}

function fitCircuitToCanvas() {
  const rect = dom.canvasContainer.getBoundingClientRect();
  const vw = Math.max(rect.width || 720, 240);
  const vh = Math.max(rect.height || 520, 180);
  if (!state.scene || !state.scene.bounds) {
    state.viewport.panX = vw * 0.25;
    state.viewport.panY = vh * 0.25;
    state.viewport.zoom = 1.15;
    return;
  }
  const [x0, y0, x1, y1] = state.scene.bounds;
  const gw = Math.max(x1 - x0 + 4.0, 8.0);
  const gh = Math.max(y1 - y0 + 4.0, 6.0);
  const zx = vw / (gw * GRID_PIXELS);
  const zy = vh / (gh * GRID_PIXELS);
  state.viewport.zoom = Math.max(0.45, Math.min(1.85, Math.min(zx, zy)));
  const s = vpScale();
  const cx = (x0 + x1) * 0.5;
  const cy = (y0 + y1) * 0.5;
  state.viewport.panX = vw * 0.5 - cx * s;
  state.viewport.panY = vh * 0.5 - cy * s;
}

function setStatus(msg) {
  state.statusMessage = msg;
  dom.statusMessage.textContent = msg;
}

// History management
function recordUndo() {
  const snap = cloneCircuit(state.circuit);
  const prev = state.undoStack[state.undoStack.length - 1];
  if (prev && JSON.stringify(prev) === JSON.stringify(snap)) return;
  state.undoStack.push(snap);
  if (state.undoStack.length > 120) state.undoStack.shift();
  state.redoStack.length = 0;
  state.lastEditFromCode = false;
}

function performUndo() {
  if (state.undoStack.length === 0) return;
  state.redoStack.push(cloneCircuit(state.circuit));
  state.circuit = state.undoStack.pop();
  state.lastEditFromCode = false;
  pruneSelection();
  refreshSceneAndSyncEditor();
  setStatus("元に戻しました (Undo)");
  renderAll();
}

function performRedo() {
  if (state.redoStack.length === 0) return;
  state.undoStack.push(cloneCircuit(state.circuit));
  state.circuit = state.redoStack.pop();
  state.lastEditFromCode = false;
  pruneSelection();
  refreshSceneAndSyncEditor();
  setStatus("やり直しました (Redo)");
  renderAll();
}

function pruneSelection() {
  const validC = new Set(state.circuit.components.map((c) => c.id));
  for (const id of [...state.selectedComponents]) {
    if (!validC.has(id)) state.selectedComponents.delete(id);
  }
  const validW = new Set(state.circuit.wires.map((w) => w.id));
  for (const id of [...state.selectedWires]) {
    if (!validW.has(id)) state.selectedWires.delete(id);
  }
}

function singleSelectedCompId() {
  if (state.selectedComponents.size === 1 && state.selectedWires.size === 0) {
    return [...state.selectedComponents][0];
  }
  return null;
}

function allocWireId() {
  const maxId = state.circuit.wires.reduce((acc, w) => Math.max(acc, w.id), 0);
  const id = Math.max(state.circuit.next_wire_id || 1, maxId + 1);
  state.circuit.next_wire_id = id + 1;
  return id;
}

function addWirePoints(points) {
  const res = state.wasm.call("simplify_wire", { points });
  const cleaned = res.points || [];
  if (cleaned.length < 2) return null;
  const id = allocWireId();
  state.circuit.wires.push({ id, points: cleaned });
  return id;
}

// WASM sync
function refreshScene() {
  state.scene = state.wasm.call("render_scene", { circuit: state.circuit });
}

function syncCircuitToEditor() {
  const res = state.wasm.call("circuit_to_dsl", { circuit: state.circuit });
  state.dslError = null;
  state.suppressEditorEvent = true;
  if (dom.codeEditor.value !== res.dsl) {
    dom.codeEditor.value = res.dsl;
  }
  state.suppressEditorEvent = false;
}

function refreshSceneAndSyncEditor() {
  refreshScene();
  syncCircuitToEditor();
}

// Hit testing
function hitTestPin(gx, gy, radius = 0.4) {
  if (!state.scene) return null;
  const r2 = radius * radius;
  let best = null;
  for (const comp of state.scene.components) {
    for (const p of comp.pins) {
      const dx = gx - p.x;
      const dy = gy - p.y;
      const d2 = dx * dx + dy * dy;
      if (d2 <= r2 && (!best || d2 < best.d2)) {
        best = { d2, pt: { x: p.x, y: p.y } };
      }
    }
  }
  return best ? best.pt : null;
}

function hitTestComponent(gx, gy) {
  if (!state.scene) return null;
  const pad = 0.28;
  for (let i = state.scene.components.length - 1; i >= 0; i--) {
    const c = state.scene.components[i];
    const [x0, y0, x1, y1] = c.bounds;
    if (gx >= x0 - pad && gx <= x1 + pad && gy >= y0 - pad && gy <= y1 + pad) {
      return c.id;
    }
  }
  return null;
}

function pointToSegmentDist(px, py, ax, ay, bx, by) {
  const vx = bx - ax;
  const vy = by - ay;
  const len2 = vx * vx + vy * vy;
  if (len2 <= 1e-6) return Math.hypot(px - ax, py - ay);
  const t = Math.max(0, Math.min(1, ((px - ax) * vx + (py - ay) * vy) / len2));
  return Math.hypot(px - (ax + t * vx), py - (ay + t * vy));
}

function hitTestWire(gx, gy, threshold = 0.34) {
  let best = null;
  for (let i = state.circuit.wires.length - 1; i >= 0; i--) {
    const w = state.circuit.wires[i];
    for (let j = 0; j < w.points.length - 1; j++) {
      const a = w.points[j];
      const b = w.points[j + 1];
      const d = pointToSegmentDist(gx, gy, a.x, a.y, b.x, b.y);
      if (d <= threshold && (!best || d < best.d)) {
        best = { d, id: w.id };
      }
    }
  }
  return best ? best.id : null;
}

// Canvas drawing
function resizeCanvasIfNeeded() {
  const rect = dom.canvasContainer.getBoundingClientRect();
  const dpr = window.devicePixelRatio || 1;
  const w = Math.max(1, Math.floor(rect.width * dpr));
  const h = Math.max(1, Math.floor(rect.height * dpr));
  if (dom.canvas.width !== w || dom.canvas.height !== h) {
    dom.canvas.width = w;
    dom.canvas.height = h;
  }
  return { width: rect.width, height: rect.height, dpr };
}

function drawPrimitives(ctx, prims, scale, baseStroke, ink, inkSub, paper) {
  for (const prim of prims) {
    if (prim.Path) {
      const { commands, fill, stroke_scale } = prim.Path;
      ctx.beginPath();
      for (const cmd of commands) {
        if (cmd === "Close") {
          ctx.closePath();
        } else if (cmd.MoveTo) {
          const [x, y] = gridToCanvasPx(cmd.MoveTo[0], cmd.MoveTo[1]);
          ctx.moveTo(x, y);
        } else if (cmd.LineTo) {
          const [x, y] = gridToCanvasPx(cmd.LineTo[0], cmd.LineTo[1]);
          ctx.lineTo(x, y);
        } else if (cmd.CubicTo) {
          const [p1, p2, p3] = cmd.CubicTo;
          const [x1, y1] = gridToCanvasPx(p1[0], p1[1]);
          const [x2, y2] = gridToCanvasPx(p2[0], p2[1]);
          const [x3, y3] = gridToCanvasPx(p3[0], p3[1]);
          ctx.bezierCurveTo(x1, y1, x2, y2, x3, y3);
        }
      }
      if (fill === "Background") {
        ctx.fillStyle = paper;
        ctx.fill();
      } else if (fill === "Solid") {
        ctx.fillStyle = ink;
        ctx.fill();
      }
      ctx.strokeStyle = ink;
      ctx.lineWidth = Math.max(1.0, baseStroke * stroke_scale);
      ctx.lineCap = "round";
      ctx.lineJoin = "round";
      ctx.stroke();
    } else if (prim.Circle) {
      const { center, radius, fill, stroke_scale } = prim.Circle;
      const [cx, cy] = gridToCanvasPx(center[0], center[1]);
      const r = radius * scale;
      if (r < 0.4) continue;
      ctx.beginPath();
      ctx.arc(cx, cy, r, 0, Math.PI * 2);
      if (fill === "Background") {
        ctx.fillStyle = paper;
        ctx.fill();
      } else if (fill === "Solid") {
        ctx.fillStyle = ink;
        ctx.fill();
      }
      ctx.strokeStyle = ink;
      ctx.lineWidth = Math.max(1.0, baseStroke * stroke_scale);
      ctx.stroke();
    } else if (prim.Text) {
      const { pos, text, size_scale, anchor, bold, is_secondary } = prim.Text;
      const [tx, ty] = gridToCanvasPx(pos[0], pos[1]);
      const fontPx = Math.max(8.5, Math.min(42.0, scale * size_scale));
      ctx.font = `${bold ? "600" : "400"} ${fontPx.toFixed(1)}px "Segoe UI", "Yu Gothic UI", "Meiryo", "Hiragino Sans", sans-serif`;
      ctx.fillStyle = is_secondary ? inkSub : ink;
      ctx.textBaseline = "middle";
      ctx.textAlign = anchor === "Left" ? "left" : anchor === "Right" ? "right" : "center";
      const lines = text.split("\n");
      const lineH = fontPx * 1.25;
      const startY = ty - ((lines.length - 1) * lineH) * 0.5;
      lines.forEach((line, idx) => {
        if (line) ctx.fillText(line, tx, startY + idx * lineH);
      });
    }
  }
}

function drawCanvas() {
  if (!state.circuit || !state.scene) return;
  const { width, height, dpr } = resizeCanvasIfNeeded();
  const ctx = ctx2d;

  ctx.save();
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

  const paper = "#ffffff";
  const ink = "#111827";
  const inkSub = "#374151";
  const selCol = "#2563eb";
  const scale = vpScale();
  const baseStroke = Math.max(1.15, Math.min(4.5, 1.95 * state.viewport.zoom));

  // Paper background
  ctx.fillStyle = paper;
  ctx.fillRect(0, 0, width, height);

  // 1. Grid lines
  if (state.viewport.showGrid && scale >= 7.0) {
    const [gx0, gy0] = canvasPxToGridF32(0, 0);
    const [gx1, gy1] = canvasPxToGridF32(width, height);
    const ix0 = Math.floor(gx0);
    const ix1 = Math.ceil(gx1);
    const iy0 = Math.floor(gy0);
    const iy1 = Math.ceil(gy1);

    for (let gx = ix0; gx <= ix1; gx++) {
      const isMajor = ((gx % 5) + 5) % 5 === 0;
      if (!isMajor && scale < 11.0) continue;
      const x = Math.round(state.viewport.panX + gx * scale) + 0.5;
      ctx.strokeStyle = isMajor ? "#e2e8f0" : "#f1f5f9";
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(x, 0);
      ctx.lineTo(x, height);
      ctx.stroke();
    }
    for (let gy = iy0; gy <= iy1; gy++) {
      const isMajor = ((gy % 5) + 5) % 5 === 0;
      if (!isMajor && scale < 11.0) continue;
      const y = Math.round(state.viewport.panY + gy * scale) + 0.5;
      ctx.strokeStyle = isMajor ? "#e2e8f0" : "#f1f5f9";
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(0, y);
      ctx.lineTo(width, y);
      ctx.stroke();
    }
  }

  // 2. Wires
  for (const w of state.circuit.wires) {
    if (w.points.length < 2) continue;
    const isSel = state.selectedWires.has(w.id);
    ctx.beginPath();
    const [sx, sy] = gridToCanvasPx(w.points[0].x, w.points[0].y);
    ctx.moveTo(sx, sy);
    for (let i = 1; i < w.points.length; i++) {
      const [px, py] = gridToCanvasPx(w.points[i].x, w.points[i].y);
      ctx.lineTo(px, py);
    }
    ctx.strokeStyle = isSel ? selCol : ink;
    ctx.lineWidth = isSel ? baseStroke * 1.45 : baseStroke;
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    ctx.stroke();

    if (isSel) {
      for (const pt of w.points) {
        const [vx, vy] = gridToCanvasPx(pt.x, pt.y);
        ctx.beginPath();
        ctx.arc(vx, vy, 3.8, 0, Math.PI * 2);
        ctx.fillStyle = paper;
        ctx.fill();
        ctx.strokeStyle = selCol;
        ctx.lineWidth = 1.6;
        ctx.stroke();
      }
    }
  }

  // 3. Components & Selection Frames & Pin Targets
  for (const compScene of state.scene.components) {
    const isSel = state.selectedComponents.has(compScene.id);
    if (isSel) {
      const [bx0, by0, bx1, by1] = compScene.bounds;
      const [p0x, p0y] = gridToCanvasPx(bx0 - 0.25, by0 - 0.25);
      const [p1x, p1y] = gridToCanvasPx(bx1 + 0.25, by1 + 0.25);
      const rx = Math.min(p0x, p1x);
      const ry = Math.min(p0y, p1y);
      const rw = Math.abs(p1x - p0x);
      const rh = Math.abs(p1y - p0y);
      ctx.fillStyle = "rgba(59, 130, 246, 0.12)";
      ctx.strokeStyle = selCol;
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      ctx.roundRect(rx, ry, rw, rh, 4);
      ctx.fill();
      ctx.stroke();
    }

    drawPrimitives(
      ctx,
      compScene.primitives,
      scale,
      baseStroke,
      isSel ? selCol : ink,
      inkSub,
      paper,
    );

    // Pin target rings
    for (const p of compScene.pins) {
      const [px, py] = gridToCanvasPx(p.x, p.y);
      const isHovered = state.hoverPin && state.hoverPin.x === p.x && state.hoverPin.y === p.y;
      const r = isHovered
        ? Math.max(4.0, Math.min(7.5, 0.24 * scale))
        : Math.max(2.0, Math.min(3.5, 0.11 * scale));
      ctx.beginPath();
      ctx.arc(px, py, r, 0, Math.PI * 2);
      if (isHovered) {
        ctx.fillStyle = "rgba(56, 189, 248, 0.28)";
        ctx.fill();
      }
      ctx.strokeStyle = isHovered ? "#0284c7" : "rgba(2, 132, 199, 0.55)";
      ctx.lineWidth = isHovered ? 1.8 : 1.1;
      ctx.stroke();
    }
  }

  // 4. Automatic Electrical Junction Dots
  const jr = Math.max(2.8, Math.min(6.5, 0.18 * scale));
  ctx.fillStyle = ink;
  for (const j of state.scene.junctions) {
    const [jx, jy] = gridToCanvasPx(j.x, j.y);
    ctx.beginPath();
    ctx.arc(jx, jy, jr, 0, Math.PI * 2);
    ctx.fill();
  }

  // 5. Active Wire-Drawing Preview
  const effDiag = state.wireDiagonal ^ state.shiftHeld;
  if (state.activeWire.length > 0) {
    const wireCol = effDiag ? "#0d9488" : "#0284c7";
    const last = state.activeWire[state.activeWire.length - 1];
    const target = state.hoverPin || state.hoverGrid;
    const preview = [...state.activeWire];
    if (target.x !== last.x || target.y !== last.y) {
      if (!effDiag && target.x !== last.x && target.y !== last.y) {
        const dx = Math.abs(target.x - last.x);
        const dy = Math.abs(target.y - last.y);
        preview.push(dx >= dy ? { x: target.x, y: last.y } : { x: last.x, y: target.y });
      }
      preview.push(target);
    }
    if (preview.length >= 2) {
      ctx.beginPath();
      const [sx, sy] = gridToCanvasPx(preview[0].x, preview[0].y);
      ctx.moveTo(sx, sy);
      for (let i = 1; i < preview.length; i++) {
        const [px, py] = gridToCanvasPx(preview[i].x, preview[i].y);
        ctx.lineTo(px, py);
      }
      ctx.strokeStyle = wireCol;
      ctx.lineWidth = baseStroke * 1.25;
      ctx.lineCap = "round";
      ctx.lineJoin = "round";
      ctx.stroke();
    }
    ctx.fillStyle = wireCol;
    for (const pt of state.activeWire) {
      const [vx, vy] = gridToCanvasPx(pt.x, pt.y);
      ctx.beginPath();
      ctx.arc(vx, vy, 3.6, 0, Math.PI * 2);
      ctx.fill();
    }
  }

  // 6. Placement Ghost Preview
  if (state.tool.mode === "Place" && state.tool.kind) {
    const ghostRes = state.wasm.call("render_ghost", {
      kind: state.tool.kind,
      rotation: state.tool.rotation,
      flip: state.tool.flip,
      pos: state.hoverGrid,
      standard: state.circuit.standard,
      id: state.tool.kind,
    });
    if (ghostRes.primitives) {
      drawPrimitives(
        ctx,
        ghostRes.primitives,
        scale,
        baseStroke,
        "rgba(37, 99, 235, 0.72)",
        "rgba(37, 99, 235, 0.72)",
        "rgba(255, 255, 255, 0.82)",
      );
      ctx.fillStyle = "rgba(37, 99, 235, 0.78)";
      for (const p of ghostRes.pins || []) {
        const [px, py] = gridToCanvasPx(p.x, p.y);
        ctx.beginPath();
        ctx.arc(px, py, 3.4, 0, Math.PI * 2);
        ctx.fill();
      }
    }
  }

  // 7. Marquee Box
  if (state.drag && state.drag.type === "marquee") {
    const [p0x, p0y] = gridToCanvasPx(
      Math.min(state.drag.start.x, state.drag.cur.x),
      Math.min(state.drag.start.y, state.drag.cur.y),
    );
    const [p1x, p1y] = gridToCanvasPx(
      Math.max(state.drag.start.x, state.drag.cur.x),
      Math.max(state.drag.start.y, state.drag.cur.y),
    );
    ctx.fillStyle = "rgba(59, 130, 246, 0.14)";
    ctx.strokeStyle = selCol;
    ctx.lineWidth = 1.2;
    ctx.fillRect(p0x, p0y, Math.max(1, p1x - p0x), Math.max(1, p1y - p0y));
    ctx.strokeRect(p0x, p0y, Math.max(1, p1x - p0x), Math.max(1, p1y - p0y));
  }

  // 8. Cursor crosshair in Place / Wire mode
  if (state.tool.mode === "Place" || state.tool.mode === "Wire") {
    const snap = state.hoverPin || state.hoverGrid;
    const [cx, cy] = gridToCanvasPx(snap.x, snap.y);
    ctx.beginPath();
    ctx.arc(cx, cy, 4.2, 0, Math.PI * 2);
    ctx.strokeStyle = effDiag && state.tool.mode === "Wire" ? "rgba(13, 148, 136, 0.75)" : "rgba(37, 99, 235, 0.65)";
    ctx.lineWidth = 1.4;
    ctx.stroke();
  }

  ctx.restore();
}

// UI rendering
function updateToolbarAndStatus() {
  const hasSel = state.selectedComponents.size > 0 || state.selectedWires.size > 0;
  const canTransform = state.selectedComponents.size > 0 || state.tool.mode === "Place";
  const isSelect = state.tool.mode === "Select";
  const isWireOrtho = state.tool.mode === "Wire" && !state.wireDiagonal;
  const isWireDiag = state.tool.mode === "Wire" && state.wireDiagonal;

  dom.btnUndo.disabled = state.undoStack.length === 0;
  dom.btnRedo.disabled = state.redoStack.length === 0;

  dom.toolSelect.className = `btn btn-xs ${isSelect ? "btn-primary" : "btn-outline"}`;
  dom.toolWire.className = `btn btn-xs ${isWireOrtho ? "btn-primary" : "btn-outline"}`;
  dom.toolWireDiag.className = `btn btn-xs ${isWireDiag ? "btn-teal" : "btn-outline"}`;

  dom.btnRot.disabled = !canTransform;
  dom.btnRot45.disabled = !canTransform;
  dom.btnFlip.disabled = !canTransform;
  dom.btnDup.disabled = !hasSel;
  dom.btnDel.disabled = !hasSel;

  const stdText = stdDisplayName(state.circuit.standard);
  dom.btnStandard.textContent = `規格: ${stdText}`;
  dom.btnGrid.textContent = state.viewport.showGrid ? "グリッド: ON" : "グリッド: OFF";
  const zoomStr = `${Math.round(state.viewport.zoom * 100)}%`;
  dom.btnFit.textContent = zoomStr;

  // Mode banner
  const effDiag = Boolean(state.wireDiagonal ^ state.shiftHeld);
  if (state.tool.mode === "Wire") {
    dom.modeBanner.classList.remove("hidden");
    dom.modeBanner.textContent = effDiag
      ? "配線モード【斜め直線】: ドラッグまたはクリックで斜め配線 / D・Shift: 直交切替 / ダブルクリック・右クリック: 確定 / Esc: キャンセル"
      : "配線モード【直交】: ドラッグまたはクリックで配線 / D・Shift: 斜め配線切替 / ダブルクリック・右クリック: 確定 / Esc: キャンセル";
  } else if (state.tool.mode === "Place" && state.tool.kind) {
    const meta = state.catalogByKind.get(state.tool.kind);
    dom.modeBanner.classList.remove("hidden");
    dom.modeBanner.textContent = `配置中: ${meta ? meta.display_name : state.tool.kind} (角度 ${ROT_DEG[state.tool.rotation]}°${state.tool.flip ? ", 反転" : ""}) — 左クリックで配置 / R:90°回転 / E:45°斜め回転 / F:反転 / 右クリック・Esc:終了`;
  } else {
    dom.modeBanner.classList.add("hidden");
  }

  // Sync badge & error bar
  if (state.dslError) {
    dom.syncBadge.className = "sync-badge sync-err";
    dom.syncBadge.textContent = "⚠ 構文エラー";
    dom.dslErrorBar.classList.remove("hidden");
    dom.dslErrorBar.textContent = `⚠ ${state.dslError}`;
  } else {
    dom.syncBadge.className = "sync-badge sync-ok";
    dom.syncBadge.textContent = "● 双方向同期中";
    dom.dslErrorBar.classList.add("hidden");
  }

  // Status bar
  dom.statusMessage.textContent = state.statusMessage;
  dom.statusStandard.textContent = `規格: ${stdText}`;
  dom.statusZoom.textContent = `ズーム: ${zoomStr}`;
  updateStatusCoords();
}

function updateStatusCoords() {
  const target = state.hoverPin || state.hoverGrid;
  if (state.activeWire.length > 0) {
    const last = state.activeWire[state.activeWire.length - 1];
    const effDiag = Boolean(state.wireDiagonal ^ state.shiftHeld);
    const dx = target.x - last.x;
    const dy = target.y - last.y;
    if (effDiag && (dx !== 0 || dy !== 0)) {
      const deg = ((Math.atan2(dy, dx) * 180) / Math.PI + 360) % 360;
      dom.statusCoords.textContent = `斜め配線: (${last.x},${last.y}) -- (${target.x},${target.y}) [${deg.toFixed(1)}°]`;
    } else {
      dom.statusCoords.textContent = `配線中: (${last.x},${last.y}) -> (${target.x},${target.y})`;
    }
  } else if (state.hoverPin) {
    dom.statusCoords.textContent = `● ピン吸着 (${state.hoverPin.x}, ${state.hoverPin.y})`;
  } else {
    dom.statusCoords.textContent = `グリッド (${state.hoverGrid.x}, ${state.hoverGrid.y})`;
  }
}

function renderPalette() {
  const pills = [
    { id: null, label: "すべて" },
    { id: "Passive", label: "受動" },
    { id: "Sources", label: "電源" },
    { id: "Semiconductors", label: "半導体" },
    { id: "Logic", label: "論理" },
    { id: "Sequence", label: "シーケンス" },
    { id: "SwitchesMeters", label: "計器・他" },
  ];
  dom.categoryPills.innerHTML = "";
  for (const p of pills) {
    const btn = document.createElement("button");
    btn.className = `btn btn-xs ${state.paletteFilter === p.id ? "btn-primary" : "btn-ghost"}`;
    btn.textContent = p.label;
    btn.addEventListener("click", () => {
      state.paletteFilter = p.id;
      renderPalette();
    });
    dom.categoryPills.appendChild(btn);
  }

  dom.paletteList.innerHTML = "";
  for (const cat of state.categories) {
    if (state.paletteFilter && state.paletteFilter !== cat.id) continue;
    const heading = document.createElement("div");
    heading.className = "palette-cat-heading";
    heading.textContent = cat.name;
    dom.paletteList.appendChild(heading);

    for (const item of state.catalog) {
      if (item.category !== cat.id) continue;
      const isActive = state.tool.mode === "Place" && state.tool.kind === item.kind;
      const row = document.createElement("div");
      row.className = `palette-item${isActive ? " active" : ""}`;
      row.innerHTML = `
        <div class="palette-item-left">
          <span class="palette-badge"></span>
          <span class="palette-name"></span>
        </div>
        <span class="palette-kw"></span>
      `;
      row.querySelector(".palette-badge").textContent = item.short_badge;
      row.querySelector(".palette-name").textContent = item.display_name;
      row.querySelector(".palette-kw").textContent = item.dsl_keyword;
      row.addEventListener("click", () => {
        state.activeWire = [];
        state.wireDragStart = null;
        if (state.tool.mode === "Place" && state.tool.kind === item.kind) {
          state.tool = { mode: "Select", kind: null, rotation: "R0", flip: false };
        } else {
          state.tool = { mode: "Place", kind: item.kind, rotation: "R0", flip: false };
          setStatus(`配置モード: ${item.display_name} — キャンバスをクリックして配置 (R:90° / E:45° / F:反転 / Esc:終了)`);
        }
        dom.canvasContainer.focus();
        renderAll();
      });
      dom.paletteList.appendChild(row);
    }
  }
}

function renderInspector() {
  const body = dom.inspectorBody;
  const activeEl = document.activeElement;
  const activeId = activeEl && body.contains(activeEl) ? activeEl.id : null;
  const selStart = activeEl && typeof activeEl.selectionStart === "number" ? activeEl.selectionStart : null;
  const selEnd = activeEl && typeof activeEl.selectionEnd === "number" ? activeEl.selectionEnd : null;

  body.innerHTML = "";
  const singleId = singleSelectedCompId();
  const singleComp = singleId
    ? state.circuit.components.find((c) => c.id === singleId)
    : null;

  if (singleComp) {
    const meta = state.catalogByKind.get(singleComp.kind);
    const compScene = state.scene.components.find((c) => c.id === singleComp.id);

    const header = document.createElement("div");
    header.className = "insp-row";
    const title = document.createElement("div");
    title.className = "pane-title";
    title.textContent = `${meta ? meta.display_name : singleComp.kind} — (${singleComp.pos.x}, ${singleComp.pos.y}) / ${ROT_DEG[singleComp.rotation]}°`;
    const lblToggle = document.createElement("button");
    lblToggle.className = "btn btn-xs btn-outline";
    lblToggle.textContent = singleComp.show_label ? "ラベル表示: ON" : "ラベル表示: OFF";
    lblToggle.addEventListener("click", () => {
      recordUndo();
      singleComp.show_label = !singleComp.show_label;
      refreshSceneAndSyncEditor();
      renderAll();
    });
    header.append(title, lblToggle);
    body.appendChild(header);

    const grid2 = document.createElement("div");
    grid2.className = "insp-grid-2";

    const idField = document.createElement("div");
    idField.className = "field";
    idField.innerHTML = `<label for="insp-comp-id">素子ID (Enter確定)</label><input id="insp-comp-id" type="text" />`;
    const idInput = idField.querySelector("input");
    idInput.value = singleComp.id;
    const commitRename = () => {
      const cand = idInput.value.trim().replace(/\s+/g, "");
      if (!cand || cand === singleComp.id) {
        idInput.value = singleComp.id;
        return;
      }
      if (state.circuit.components.some((c) => c.id === cand)) {
        setStatus(`⚠ 素子ID \`${cand}\` は既に使用されています`);
        idInput.value = singleComp.id;
        updateToolbarAndStatus();
        return;
      }
      recordUndo();
      const oldId = singleComp.id;
      if (singleComp.label === oldId) singleComp.label = cand;
      singleComp.id = cand;
      state.selectedComponents.delete(oldId);
      state.selectedComponents.add(cand);
      refreshSceneAndSyncEditor();
      setStatus(`素子IDを \`${oldId}\` → \`${cand}\` に変更しました`);
      renderAll();
    };
    idInput.addEventListener("keydown", (e) => {
      if (e.key === "Enter") {
        e.preventDefault();
        commitRename();
      }
    });
    idInput.addEventListener("blur", commitRename);

    const valField = document.createElement("div");
    valField.className = "field";
    valField.innerHTML = `<label for="insp-comp-val">定数・値 / テキスト</label><input id="insp-comp-val" type="text" />`;
    const valInput = valField.querySelector("input");
    valInput.value = singleComp.value;
    valInput.addEventListener("input", () => {
      singleComp.value = valInput.value;
      refreshSceneAndSyncEditor();
      drawCanvas();
      updateToolbarAndStatus();
    });

    grid2.append(idField, valField);
    body.appendChild(grid2);

    const lblField = document.createElement("div");
    lblField.className = "field";
    lblField.innerHTML = `<label for="insp-comp-lbl">表示ラベル名</label><input id="insp-comp-lbl" type="text" />`;
    const lblInput = lblField.querySelector("input");
    lblInput.value = singleComp.label;
    lblInput.addEventListener("input", () => {
      singleComp.label = lblInput.value;
      refreshSceneAndSyncEditor();
      drawCanvas();
      updateToolbarAndStatus();
    });
    body.appendChild(lblField);

    if (compScene && compScene.pins.length > 0) {
      const pinsDiv = document.createElement("div");
      pinsDiv.className = "insp-pins";
      pinsDiv.textContent =
        "ピン参照名: " +
        compScene.pins.map((p) => `${singleComp.id}.${p.name}=(${p.x},${p.y})`).join("  ");
      body.appendChild(pinsDiv);
    }

    const actions = document.createElement("div");
    actions.className = "insp-actions";
    actions.append(
      makeActionBtn("90°回転 (R)", "btn btn-xs btn-outline", () => rotateSelectionOrTool(2)),
      makeActionBtn("45°回転 (E)", "btn btn-xs btn-outline", () => rotateSelectionOrTool(1)),
      makeActionBtn("反転 (F)", "btn btn-xs btn-outline", () => flipSelectionOrTool()),
      makeActionBtn("素子を削除 (Del)", "btn btn-xs btn-danger-outline", () => deleteSelection()),
    );
    body.appendChild(actions);
  } else if (state.selectedComponents.size > 0 || state.selectedWires.size > 0) {
    const hasC = state.selectedComponents.size > 0;
    const hasW = state.selectedWires.size > 0;
    const title = document.createElement("div");
    title.className = "pane-title";
    title.textContent = !hasC
      ? `配線を選択中: ${state.selectedWires.size}本`
      : `複数選択中: 素子 ${state.selectedComponents.size}個 / 配線 ${state.selectedWires.size}本`;
    body.appendChild(title);

    const actions = document.createElement("div");
    actions.className = "insp-actions";
    if (hasC) {
      actions.append(
        makeActionBtn("一括90° (R)", "btn btn-xs btn-outline", () => rotateSelectionOrTool(2)),
        makeActionBtn("一括45° (E)", "btn btn-xs btn-outline", () => rotateSelectionOrTool(1)),
      );
    }
    if (hasW) {
      actions.append(
        makeActionBtn("斜め直線にする", "btn btn-xs btn-outline", () => convertSelectedWires(true)),
        makeActionBtn("直交にする", "btn btn-xs btn-outline", () => convertSelectedWires(false)),
      );
    }
    actions.append(
      makeActionBtn("複製 (Ctrl+D)", "btn btn-xs btn-outline", () => {
        copySelection();
        pasteClipboard();
      }),
      makeActionBtn("削除 (Del)", "btn btn-xs btn-danger-outline", () => deleteSelection()),
    );
    body.appendChild(actions);
  } else {
    const titleField = document.createElement("div");
    titleField.className = "field";
    titleField.innerHTML = `<label for="insp-circuit-title">回路図タイトル</label><input id="insp-circuit-title" type="text" />`;
    const tInput = titleField.querySelector("input");
    tInput.value = state.circuit.title;
    tInput.addEventListener("input", () => {
      state.circuit.title = tInput.value;
      syncCircuitToEditor();
      updateToolbarAndStatus();
    });
    body.appendChild(titleField);

    const stats = document.createElement("div");
    stats.className = "insp-stats";
    stats.innerHTML = `
      <span>素子: ${state.circuit.components.length}個</span>
      <span>配線: ${state.circuit.wires.length}本</span>
      <span>自動接続点: ${state.scene ? state.scene.junctions.length : 0}箇所</span>
    `;
    body.appendChild(stats);

    const hint = document.createElement("div");
    hint.className = "insp-hint";
    hint.innerHTML = `
      <div>操作ヒント: ピンを直接ドラッグまたはクリックすると素早く配線を開始できます。</div>
      <div>ショートカット: [W]直交配線 [D/Shift]斜め配線 [V]選択 [R]90°回転 [E]45°回転 [F]反転 [J]新旧JIS切替</div>
    `;
    body.appendChild(hint);
  }

  if (activeId) {
    const restored = document.getElementById(activeId);
    if (restored) {
      restored.focus();
      if (selStart !== null && selEnd !== null && restored.setSelectionRange) {
        restored.setSelectionRange(selStart, selEnd);
      }
    }
  }
}

function makeActionBtn(label, cls, onClick) {
  const b = document.createElement("button");
  b.className = cls;
  b.textContent = label;
  b.addEventListener("click", onClick);
  return b;
}

function renderAll() {
  drawCanvas();
  updateToolbarAndStatus();
  renderPalette();
  renderInspector();
}

// Editing actions
function rotateSelectionOrTool(steps45) {
  if (state.tool.mode === "Place" && state.tool.kind) {
    state.tool.rotation = rotStep(state.tool.rotation, steps45);
    setStatus(`配置角度を ${ROT_DEG[state.tool.rotation]}° に変更しました`);
    renderAll();
    return;
  }
  if (state.selectedComponents.size === 0) return;
  recordUndo();
  for (const c of state.circuit.components) {
    if (state.selectedComponents.has(c.id)) {
      c.rotation = rotStep(c.rotation, steps45);
    }
  }
  refreshSceneAndSyncEditor();
  renderAll();
}

function flipSelectionOrTool() {
  if (state.tool.mode === "Place" && state.tool.kind) {
    state.tool.flip = !state.tool.flip;
    setStatus(`配置反転: ${state.tool.flip ? "ON" : "OFF"}`);
    renderAll();
    return;
  }
  if (state.selectedComponents.size === 0) return;
  recordUndo();
  for (const c of state.circuit.components) {
    if (state.selectedComponents.has(c.id)) {
      c.flip = !c.flip;
    }
  }
  refreshSceneAndSyncEditor();
  renderAll();
}

function deleteSelection() {
  if (state.selectedComponents.size === 0 && state.selectedWires.size === 0) return;
  recordUndo();
  const cCnt = state.selectedComponents.size;
  const wCnt = state.selectedWires.size;
  state.circuit.components = state.circuit.components.filter((c) => !state.selectedComponents.has(c.id));
  state.circuit.wires = state.circuit.wires.filter((w) => !state.selectedWires.has(w.id));
  state.selectedComponents.clear();
  state.selectedWires.clear();
  refreshSceneAndSyncEditor();
  setStatus(`削除しました (素子 ${cCnt}個, 配線 ${wCnt}本)`);
  renderAll();
}

function copySelection() {
  const comps = state.circuit.components
    .filter((c) => state.selectedComponents.has(c.id))
    .map((c) => JSON.parse(JSON.stringify(c)));
  const wires = state.circuit.wires
    .filter((w) => state.selectedWires.has(w.id))
    .map((w) => JSON.parse(JSON.stringify(w)));
  if (comps.length === 0 && wires.length === 0) return;
  state.clipboard = { components: comps, wires };
  setStatus(`コピーしました (素子 ${comps.length}個, 配線 ${wires.length}本)`);
  updateToolbarAndStatus();
}

function pasteClipboard() {
  if (state.clipboard.components.length === 0 && state.clipboard.wires.length === 0) return;
  recordUndo();
  state.selectedComponents.clear();
  state.selectedWires.clear();

  const dx = 2;
  const dy = 2;
  const nextComps = [];
  for (const raw of state.clipboard.components) {
    const c = JSON.parse(JSON.stringify(raw));
    const created = state.wasm.call("new_component", {
      circuit: state.circuit,
      kind: c.kind,
      pos: { x: c.pos.x + dx, y: c.pos.y + dy },
      rotation: c.rotation,
      flip: c.flip,
    });
    const newId = created.component.id;
    const oldId = c.id;
    c.id = newId;
    if (c.label === oldId) c.label = newId;
    c.pos = { x: c.pos.x + dx, y: c.pos.y + dy };
    state.circuit.components.push(c);
    state.selectedComponents.add(newId);
    nextComps.push(JSON.parse(JSON.stringify(c)));
  }

  const nextWires = [];
  for (const w of state.clipboard.wires) {
    const shifted = w.points.map((p) => ({ x: p.x + dx, y: p.y + dy }));
    const wid = addWirePoints(shifted);
    if (wid !== null) {
      state.selectedWires.add(wid);
      nextWires.push({ id: wid, points: shifted });
    }
  }
  state.clipboard = { components: nextComps, wires: nextWires };
  refreshSceneAndSyncEditor();
  setStatus("貼り付けました");
  renderAll();
}

function nudgeSelection(dx, dy) {
  if (state.selectedComponents.size === 0 && state.selectedWires.size === 0) return;
  recordUndo();
  for (const c of state.circuit.components) {
    if (state.selectedComponents.has(c.id)) {
      c.pos = { x: c.pos.x + dx, y: c.pos.y + dy };
    }
  }
  for (const w of state.circuit.wires) {
    if (state.selectedWires.has(w.id)) {
      w.points = w.points.map((p) => ({ x: p.x + dx, y: p.y + dy }));
    }
  }
  refreshSceneAndSyncEditor();
  renderAll();
}

function convertSelectedWires(makeDiagonal) {
  if (state.selectedWires.size === 0) return;
  let changed = false;
  const next = cloneCircuit(state.circuit);
  for (const w of next.wires) {
    if (!state.selectedWires.has(w.id) || w.points.length < 2) continue;
    const start = w.points[0];
    const end = w.points[w.points.length - 1];
    if (start.x === end.x && start.y === end.y) continue;
    let newPts = null;
    if (makeDiagonal) {
      newPts = [start, end];
    } else if (start.x !== end.x && start.y !== end.y) {
      const corner =
        Math.abs(end.x - start.x) >= Math.abs(end.y - start.y)
          ? { x: end.x, y: start.y }
          : { x: start.x, y: end.y };
      newPts = [start, corner, end];
    }
    if (newPts && JSON.stringify(newPts) !== JSON.stringify(w.points)) {
      w.points = newPts;
      changed = true;
    }
  }
  if (changed) {
    recordUndo();
    state.circuit = next;
    refreshSceneAndSyncEditor();
    setStatus(makeDiagonal ? "選択中の配線を斜め直線に変換しました" : "選択中の配線を直交配線に変換しました");
    renderAll();
  }
}

function toggleStandard() {
  recordUndo();
  state.circuit.standard = state.circuit.standard === "Jis" ? "Ansi" : "Jis";
  refreshSceneAndSyncEditor();
  setStatus(`記号規格を ${stdDisplayName(state.circuit.standard)} に切り替えました`);
  renderAll();
}

function commitActiveWire() {
  state.wireDragStart = null;
  const pts = state.activeWire;
  state.activeWire = [];
  if (pts.length >= 2) {
    recordUndo();
    const wid = addWirePoints(pts);
    if (wid !== null) {
      state.selectedComponents.clear();
      state.selectedWires.clear();
      state.selectedWires.add(wid);
      refreshSceneAndSyncEditor();
      setStatus("配線を追加しました");
    }
  }
  if (state.wireStartedFromSelect) {
    state.wireStartedFromSelect = false;
    state.tool = { mode: "Select", kind: null, rotation: "R0", flip: false };
  }
  renderAll();
}

function loadSample(idx) {
  const sample = state.samples[idx];
  if (!sample) return;
  const res = state.wasm.call("parse_dsl", { source: sample.dsl });
  if (!res.ok) return;
  if (state.circuit) recordUndo();
  state.circuit = res.circuit;
  state.selectedComponents.clear();
  state.selectedWires.clear();
  state.activeWire = [];
  state.wireDragStart = null;
  state.tool = { mode: "Select", kind: null, rotation: "R0", flip: false };
  refreshScene();
  fitCircuitToCanvas();
  syncCircuitToEditor();
  setStatus(`サンプル「${sample.name}」を読み込みました`);
  dom.canvasContainer.focus();
  renderAll();
}

function newCircuit() {
  recordUndo();
  state.circuit = {
    title: "新規回路図",
    standard: "Jis",
    components: [],
    wires: [],
    next_wire_id: 1,
  };
  state.selectedComponents.clear();
  state.selectedWires.clear();
  state.activeWire = [];
  state.wireDragStart = null;
  state.tool = { mode: "Select", kind: null, rotation: "R0", flip: false };
  state.viewport = { panX: 60, panY: 60, zoom: 1.15, showGrid: true };
  refreshSceneAndSyncEditor();
  setStatus("新規回路図を作成しました");
  dom.canvasContainer.focus();
  renderAll();
}

// File download / export
function triggerDownload(blob, filename) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function downloadKrz() {
  const res = state.wasm.call("circuit_to_dsl", { circuit: state.circuit });
  const name = `${sanitizeFilename(state.circuit.title)}.krz`;
  triggerDownload(new Blob([res.dsl], { type: "text/plain;charset=utf-8" }), name);
  setStatus(`✓ 専用コードを保存しました: ${name}`);
  updateToolbarAndStatus();
}

function downloadJson() {
  const json = JSON.stringify(state.circuit, null, 2);
  const name = `${sanitizeFilename(state.circuit.title)}.json`;
  triggerDownload(new Blob([json], { type: "application/json;charset=utf-8" }), name);
  setStatus(`✓ JSONを保存しました: ${name}`);
  updateToolbarAndStatus();
}

function exportSvg() {
  const res = state.wasm.call("export_svg", { circuit: state.circuit, transparent_bg: false });
  const name = `${sanitizeFilename(state.circuit.title)}.svg`;
  triggerDownload(new Blob([res.svg], { type: "image/svg+xml;charset=utf-8" }), name);
  setStatus(`✓ SVGを出力しました: ${name}`);
  updateToolbarAndStatus();
}

async function exportPng() {
  try {
    const res = state.wasm.call("export_svg", { circuit: state.circuit, transparent_bg: false });
    const svgBlob = new Blob([res.svg], { type: "image/svg+xml;charset=utf-8" });
    const url = URL.createObjectURL(svgBlob);
    const img = new Image();
    await new Promise((resolve, reject) => {
      img.onload = resolve;
      img.onerror = () => reject(new Error("SVGの画像変換に失敗しました"));
      img.src = url;
    });
    const scale = 3;
    const off = document.createElement("canvas");
    off.width = Math.max(1, Math.ceil(img.naturalWidth * scale));
    off.height = Math.max(1, Math.ceil(img.naturalHeight * scale));
    const octx = off.getContext("2d");
    octx.fillStyle = "#ffffff";
    octx.fillRect(0, 0, off.width, off.height);
    octx.scale(scale, scale);
    octx.drawImage(img, 0, 0);
    URL.revokeObjectURL(url);

    const pngBlob = await new Promise((resolve) => off.toBlob(resolve, "image/png"));
    const name = `${sanitizeFilename(state.circuit.title)}.png`;
    triggerDownload(pngBlob, name);
    setStatus(`✓ 高解像度PNG (3x) を出力しました: ${name}`);
  } catch (err) {
    setStatus(`⚠ PNG出力エラー: ${err.message}`);
  }
  updateToolbarAndStatus();
}

// Canvas mouse / pointer events
function getCanvasLocal(e) {
  const rect = dom.canvas.getBoundingClientRect();
  return [e.clientX - rect.left, e.clientY - rect.top];
}

function setupCanvasEvents() {
  dom.canvas.addEventListener("contextmenu", (e) => e.preventDefault());

  dom.canvas.addEventListener("mousedown", (e) => {
    dom.canvasContainer.focus();
    const [lx, ly] = getCanvasLocal(e);
    const [gx, gy] = canvasPxToGridF32(lx, ly);
    const snapped = canvasPxToSnappedGrid(lx, ly);
    const pinHit = hitTestPin(gx, gy, 0.4);
    state.hoverGrid = snapped;
    state.hoverPin = pinHit;
    state.shiftHeld = e.shiftKey;

    if (e.button === 1) {
      e.preventDefault();
      state.drag = { type: "pan", startPx: [lx, ly], origPan: [state.viewport.panX, state.viewport.panY] };
      return;
    }

    if (e.button === 2) {
      if (state.activeWire.length > 0) {
        commitActiveWire();
      } else if (state.tool.mode !== "Select") {
        state.tool = { mode: "Select", kind: null, rotation: "R0", flip: false };
        setStatus("選択ツールに戻りました");
        renderAll();
      } else {
        state.drag = { type: "pan", startPx: [lx, ly], origPan: [state.viewport.panX, state.viewport.panY] };
      }
      return;
    }

    if (e.button !== 0) return;

    if (state.tool.mode === "Place" && state.tool.kind) {
      recordUndo();
      const created = state.wasm.call("new_component", {
        circuit: state.circuit,
        kind: state.tool.kind,
        pos: snapped,
        rotation: state.tool.rotation,
        flip: state.tool.flip,
      });
      const comp = created.component;
      state.circuit.components.push(comp);
      state.selectedComponents.clear();
      state.selectedWires.clear();
      state.selectedComponents.add(comp.id);
      refreshSceneAndSyncEditor();
      const meta = state.catalogByKind.get(comp.kind);
      setStatus(`${meta ? meta.display_name : comp.kind} \`${comp.id}\` を (${snapped.x}, ${snapped.y}) に配置しました (右クリック/Escで終了)`);
      renderAll();
      return;
    }

    if (state.tool.mode === "Wire") {
      const target = pinHit || snapped;
      const useDiag = Boolean(state.wireDiagonal ^ e.shiftKey);
      if (state.activeWire.length > 0) {
        const last = state.activeWire[state.activeWire.length - 1];
        const same = target.x === last.x && target.y === last.y;
        if (same || e.detail >= 2) {
          if (!same) {
            if (!useDiag && target.x !== last.x && target.y !== last.y) {
              state.activeWire.push(
                Math.abs(target.x - last.x) >= Math.abs(target.y - last.y)
                  ? { x: target.x, y: last.y }
                  : { x: last.x, y: target.y },
              );
            }
            state.activeWire.push(target);
          }
          commitActiveWire();
        } else {
          if (!useDiag && target.x !== last.x && target.y !== last.y) {
            state.activeWire.push(
              Math.abs(target.x - last.x) >= Math.abs(target.y - last.y)
                ? { x: target.x, y: last.y }
                : { x: last.x, y: target.y },
            );
          }
          state.activeWire.push(target);
          if (pinHit) {
            commitActiveWire();
          } else {
            drawCanvas();
            updateToolbarAndStatus();
          }
        }
      } else {
        state.activeWire = [target];
        state.wireDragStart = target;
        setStatus(
          useDiag
            ? "斜め配線中: ドラッグして離すか終点をクリック (D/Shiftで直交切替 / ダブルクリック・右クリックで確定)"
            : "配線中: ドラッグして離すか次の角・ピンをクリック (D/Shiftで斜め配線 / ダブルクリック・右クリックで確定)",
        );
        drawCanvas();
        updateToolbarAndStatus();
      }
      return;
    }

    // Select mode
    if (pinHit && !e.shiftKey) {
      state.tool = { mode: "Wire", kind: null, rotation: "R0", flip: false };
      state.wireStartedFromSelect = true;
      state.activeWire = [pinHit];
      state.wireDragStart = pinHit;
      setStatus("ピンから配線開始: ドラッグまたはクリックで接続 (D/Shiftで斜め配線 / Escでキャンセル)");
      renderAll();
      return;
    }

    const cid = hitTestComponent(gx, gy);
    if (cid) {
      if (e.shiftKey) {
        if (state.selectedComponents.has(cid)) state.selectedComponents.delete(cid);
        else state.selectedComponents.add(cid);
      } else if (!state.selectedComponents.has(cid)) {
        state.selectedComponents.clear();
        state.selectedWires.clear();
        state.selectedComponents.add(cid);
      }
      state.drag = {
        type: "move",
        startGrid: snapped,
        origCircuit: cloneCircuit(state.circuit),
        moved: false,
      };
      renderAll();
      return;
    }

    const wid = hitTestWire(gx, gy, 0.34);
    if (wid !== null) {
      if (e.shiftKey) {
        if (state.selectedWires.has(wid)) state.selectedWires.delete(wid);
        else state.selectedWires.add(wid);
      } else if (!state.selectedWires.has(wid)) {
        state.selectedComponents.clear();
        state.selectedWires.clear();
        state.selectedWires.add(wid);
      }
      state.drag = {
        type: "move",
        startGrid: snapped,
        origCircuit: cloneCircuit(state.circuit),
        moved: false,
      };
      renderAll();
      return;
    }

    if (!e.shiftKey) {
      state.selectedComponents.clear();
      state.selectedWires.clear();
    }
    state.drag = {
      type: "marquee",
      start: { x: gx, y: gy },
      cur: { x: gx, y: gy },
      additive: e.shiftKey,
    };
    renderAll();
  });

  window.addEventListener("mousemove", (e) => {
    const [lx, ly] = getCanvasLocal(e);
    const [gx, gy] = canvasPxToGridF32(lx, ly);
    const snapped = canvasPxToSnappedGrid(lx, ly);
    state.hoverGrid = snapped;
    state.hoverPin = hitTestPin(gx, gy, 0.4);
    state.shiftHeld = e.shiftKey;

    if (state.drag) {
      if (state.drag.type === "pan") {
        state.viewport.panX = state.drag.origPan[0] + (lx - state.drag.startPx[0]);
        state.viewport.panY = state.drag.origPan[1] + (ly - state.drag.startPx[1]);
        drawCanvas();
        return;
      }
      if (state.drag.type === "move") {
        const dx = snapped.x - state.drag.startGrid.x;
        const dy = snapped.y - state.drag.startGrid.y;
        if (dx !== 0 || dy !== 0 || state.drag.moved) {
          if (!state.drag.moved) {
            state.undoStack.push(cloneCircuit(state.drag.origCircuit));
            state.redoStack.length = 0;
            state.lastEditFromCode = false;
            state.drag.moved = true;
          }
          const origC = new Map(state.drag.origCircuit.components.map((c) => [c.id, c.pos]));
          for (const c of state.circuit.components) {
            if (state.selectedComponents.has(c.id) && origC.has(c.id)) {
              const p = origC.get(c.id);
              c.pos = { x: p.x + dx, y: p.y + dy };
            }
          }
          const origW = new Map(state.drag.origCircuit.wires.map((w) => [w.id, w.points]));
          for (const w of state.circuit.wires) {
            if (state.selectedWires.has(w.id) && origW.has(w.id)) {
              w.points = origW.get(w.id).map((p) => ({ x: p.x + dx, y: p.y + dy }));
            }
          }
          refreshSceneAndSyncEditor();
          drawCanvas();
          updateToolbarAndStatus();
        }
        return;
      }
      if (state.drag.type === "marquee") {
        state.drag.cur = { x: gx, y: gy };
        const minX = Math.min(state.drag.start.x, gx);
        const maxX = Math.max(state.drag.start.x, gx);
        const minY = Math.min(state.drag.start.y, gy);
        const maxY = Math.max(state.drag.start.y, gy);
        if (!state.drag.additive) {
          state.selectedComponents.clear();
          state.selectedWires.clear();
        }
        for (const c of state.scene.components) {
          const [cx0, cy0, cx1, cy1] = c.bounds;
          if (cx1 >= minX && cx0 <= maxX && cy1 >= minY && cy0 <= maxY) {
            state.selectedComponents.add(c.id);
          }
        }
        for (const w of state.circuit.wires) {
          if (w.points.every((p) => p.x >= minX && p.x <= maxX && p.y >= minY && p.y <= maxY)) {
            state.selectedWires.add(w.id);
          }
        }
        drawCanvas();
        return;
      }
    }

    if (e.target === dom.canvas) {
      drawCanvas();
      updateStatusCoords();
    }
  });

  window.addEventListener("mouseup", (e) => {
    if (e.button === 0 && state.wireDragStart && state.tool.mode === "Wire" && state.activeWire.length === 1) {
      const start = state.wireDragStart;
      state.wireDragStart = null;
      const [lx, ly] = getCanvasLocal(e);
      const [gx, gy] = canvasPxToGridF32(lx, ly);
      const snapped = canvasPxToSnappedGrid(lx, ly);
      const target = hitTestPin(gx, gy, 0.4) || snapped;
      if (target.x !== start.x || target.y !== start.y) {
        const useDiag = Boolean(state.wireDiagonal ^ e.shiftKey);
        if (!useDiag && target.x !== start.x && target.y !== start.y) {
          state.activeWire.push(
            Math.abs(target.x - start.x) >= Math.abs(target.y - start.y)
              ? { x: target.x, y: start.y }
              : { x: start.x, y: target.y },
          );
        }
        state.activeWire.push(target);
        commitActiveWire();
        return;
      }
    }
    if (state.drag) {
      state.drag = null;
      renderAll();
    }
  });

  dom.canvas.addEventListener(
    "wheel",
    (e) => {
      e.preventDefault();
      const [lx, ly] = getCanvasLocal(e);
      const factor = e.deltaY < 0 ? 1.12 : 1 / 1.12;
      zoomAround(factor, lx, ly);
      drawCanvas();
      updateToolbarAndStatus();
    },
    { passive: false },
  );
}

// Keyboard shortcuts (isolated to canvas focus)
function setupKeyboardEvents() {
  window.addEventListener("keydown", (e) => {
    const tag = document.activeElement ? document.activeElement.tagName : "";
    if (tag === "TEXTAREA" || tag === "INPUT") return;

    const key = e.key.toLowerCase();
    const ctrl = e.ctrlKey || e.metaKey;

    if (e.key === "Shift") {
      state.shiftHeld = true;
      if (state.activeWire.length > 0) {
        drawCanvas();
        updateToolbarAndStatus();
      }
      return;
    }

    if (ctrl) {
      if (key === "z") {
        e.preventDefault();
        if (e.shiftKey) performRedo();
        else performUndo();
      } else if (key === "y") {
        e.preventDefault();
        performRedo();
      } else if (key === "c") {
        e.preventDefault();
        copySelection();
      } else if (key === "v") {
        e.preventDefault();
        pasteClipboard();
      } else if (key === "d") {
        e.preventDefault();
        copySelection();
        pasteClipboard();
      } else if (key === "a") {
        e.preventDefault();
        state.selectedComponents = new Set(state.circuit.components.map((c) => c.id));
        state.selectedWires = new Set(state.circuit.wires.map((w) => w.id));
        renderAll();
      } else if (key === "s") {
        e.preventDefault();
        downloadKrz();
      } else if (key === "o") {
        e.preventDefault();
        dom.fileOpenInput.click();
      } else if (key === "e") {
        e.preventDefault();
        exportSvg();
      }
      return;
    }

    switch (key) {
      case "escape":
        if (state.activeWire.length > 0) {
          state.activeWire = [];
          state.wireDragStart = null;
          if (state.wireStartedFromSelect) {
            state.wireStartedFromSelect = false;
            state.tool = { mode: "Select", kind: null, rotation: "R0", flip: false };
          }
          setStatus("配線をキャンセルしました");
        } else if (state.tool.mode !== "Select") {
          state.tool = { mode: "Select", kind: null, rotation: "R0", flip: false };
          setStatus("選択ツールに切り替えました");
        } else {
          state.selectedComponents.clear();
          state.selectedWires.clear();
        }
        renderAll();
        break;
      case "enter":
        if (state.activeWire.length > 0) {
          e.preventDefault();
          commitActiveWire();
        }
        break;
      case "delete":
      case "backspace":
        e.preventDefault();
        deleteSelection();
        break;
      case "r":
        rotateSelectionOrTool(e.shiftKey ? -2 : 2);
        break;
      case "e":
        rotateSelectionOrTool(e.shiftKey ? -1 : 1);
        break;
      case "f":
      case "m":
        flipSelectionOrTool();
        break;
      case "d":
        if (state.tool.mode === "Wire") {
          state.wireDiagonal = !state.wireDiagonal;
        } else {
          state.activeWire = [];
          state.wireDragStart = null;
          state.wireStartedFromSelect = false;
          state.tool = { mode: "Wire", kind: null, rotation: "R0", flip: false };
          state.wireDiagonal = true;
        }
        setStatus(
          state.wireDiagonal
            ? "斜め配線ツール (D): ドラッグまたはクリックで斜めに導線を引けます"
            : "直交配線ツール (W): 水平・垂直の自動折り曲げ配線",
        );
        renderAll();
        break;
      case "w":
        state.activeWire = [];
        state.wireDragStart = null;
        state.wireStartedFromSelect = false;
        state.tool = { mode: "Wire", kind: null, rotation: "R0", flip: false };
        state.wireDiagonal = false;
        setStatus("直交配線ツール (W): ドラッグまたはクリックで配線 (Shiftで一時的に斜め線)");
        renderAll();
        break;
      case "v":
        state.activeWire = [];
        state.wireDragStart = null;
        state.wireStartedFromSelect = false;
        state.tool = { mode: "Select", kind: null, rotation: "R0", flip: false };
        setStatus("選択ツール (V)");
        renderAll();
        break;
      case "g":
        state.viewport.showGrid = !state.viewport.showGrid;
        renderAll();
        break;
      case "j":
        toggleStandard();
        break;
      case "arrowup":
        e.preventDefault();
        nudgeSelection(0, -1);
        break;
      case "arrowdown":
        e.preventDefault();
        nudgeSelection(0, 1);
        break;
      case "arrowleft":
        e.preventDefault();
        nudgeSelection(-1, 0);
        break;
      case "arrowright":
        e.preventDefault();
        nudgeSelection(1, 0);
        break;
    }
  });

  window.addEventListener("keyup", (e) => {
    if (e.key === "Shift") {
      state.shiftHeld = false;
      if (state.activeWire.length > 0) {
        drawCanvas();
        updateToolbarAndStatus();
      }
    }
  });
}

// Toolbar, Editor, File Input, Splitter bindings
function setupControls() {
  dom.btnNew.addEventListener("click", newCircuit);
  dom.btnOpen.addEventListener("click", () => dom.fileOpenInput.click());
  dom.fileOpenInput.addEventListener("change", async () => {
    const file = dom.fileOpenInput.files && dom.fileOpenInput.files[0];
    dom.fileOpenInput.value = "";
    if (!file) return;
    try {
      const content = await file.text();
      const isJson = file.name.toLowerCase().endsWith(".json") || content.trimStart().startsWith("{");
      const res = isJson
        ? state.wasm.call("circuit_from_json", { json: content })
        : state.wasm.call("parse_dsl", { source: content });
      if (res.ok) {
        recordUndo();
        state.circuit = res.circuit;
        state.selectedComponents.clear();
        state.selectedWires.clear();
        state.activeWire = [];
        state.wireDragStart = null;
        refreshScene();
        fitCircuitToCanvas();
        syncCircuitToEditor();
        setStatus(`✓ 読み込みました: ${file.name}`);
        renderAll();
      } else {
        setStatus(`⚠ 読込エラー: ${res.error.display || res.error}`);
        updateToolbarAndStatus();
      }
    } catch (err) {
      setStatus(`⚠ ファイルを開けませんでした: ${err.message}`);
      updateToolbarAndStatus();
    }
  });

  dom.btnSaveKrz.addEventListener("click", downloadKrz);
  dom.btnSaveJson.addEventListener("click", downloadJson);
  dom.btnUndo.addEventListener("click", performUndo);
  dom.btnRedo.addEventListener("click", performRedo);

  dom.btnStandard.addEventListener("click", toggleStandard);
  dom.btnGrid.addEventListener("click", () => {
    state.viewport.showGrid = !state.viewport.showGrid;
    renderAll();
  });
  dom.btnZoomOut.addEventListener("click", () => {
    const r = dom.canvasContainer.getBoundingClientRect();
    zoomAround(1 / 1.18, r.width * 0.5, r.height * 0.5);
    drawCanvas();
    updateToolbarAndStatus();
  });
  dom.btnFit.addEventListener("click", () => {
    fitCircuitToCanvas();
    drawCanvas();
    updateToolbarAndStatus();
  });
  dom.btnZoomIn.addEventListener("click", () => {
    const r = dom.canvasContainer.getBoundingClientRect();
    zoomAround(1.18, r.width * 0.5, r.height * 0.5);
    drawCanvas();
    updateToolbarAndStatus();
  });
  dom.btnExpSvg.addEventListener("click", exportSvg);
  dom.btnExpPng.addEventListener("click", exportPng);

  dom.toolSelect.addEventListener("click", () => {
    state.activeWire = [];
    state.wireDragStart = null;
    state.tool = { mode: "Select", kind: null, rotation: "R0", flip: false };
    dom.canvasContainer.focus();
    renderAll();
  });
  dom.toolWire.addEventListener("click", () => {
    state.activeWire = [];
    state.wireDragStart = null;
    state.wireStartedFromSelect = false;
    state.wireDiagonal = false;
    state.tool = { mode: "Wire", kind: null, rotation: "R0", flip: false };
    setStatus("直交配線ツール (W): ドラッグまたはクリックで配線 (Shiftで一時的に斜め線)");
    dom.canvasContainer.focus();
    renderAll();
  });
  dom.toolWireDiag.addEventListener("click", () => {
    state.activeWire = [];
    state.wireDragStart = null;
    state.wireStartedFromSelect = false;
    state.wireDiagonal = true;
    state.tool = { mode: "Wire", kind: null, rotation: "R0", flip: false };
    setStatus("斜め配線ツール (D): ドラッグまたはクリックで斜めに導線を引けます (右クリック/ダブルクリックで確定)");
    dom.canvasContainer.focus();
    renderAll();
  });

  dom.btnRot.addEventListener("click", () => rotateSelectionOrTool(2));
  dom.btnRot45.addEventListener("click", () => rotateSelectionOrTool(1));
  dom.btnFlip.addEventListener("click", flipSelectionOrTool);
  dom.btnDup.addEventListener("click", () => {
    copySelection();
    pasteClipboard();
  });
  dom.btnDel.addEventListener("click", deleteSelection);

  // Live .krz DSL editor
  dom.codeEditor.addEventListener("input", () => {
    if (state.suppressEditorEvent) return;
    const res = state.wasm.call("parse_dsl", { source: dom.codeEditor.value });
    if (res.ok) {
      state.dslError = null;
      if (JSON.stringify(res.circuit) !== JSON.stringify(state.circuit)) {
        if (!state.lastEditFromCode) {
          state.undoStack.push(cloneCircuit(state.circuit));
          state.redoStack.length = 0;
          state.lastEditFromCode = true;
        }
        state.circuit = res.circuit;
        pruneSelection();
        refreshScene();
        setStatus("専用コードの変更を回路図へ反映しました");
      }
      drawCanvas();
      updateToolbarAndStatus();
      renderInspector();
    } else {
      state.dslError = res.error.display || "構文エラー";
      updateToolbarAndStatus();
    }
  });

  dom.btnFormatDsl.addEventListener("click", () => {
    syncCircuitToEditor();
    setStatus("専用コードを整形しました");
    updateToolbarAndStatus();
  });

  dom.btnDslHelp.addEventListener("click", () => {
    state.showDslHelp = !state.showDslHelp;
    dom.dslHelpPanel.classList.toggle("hidden", !state.showDslHelp);
    dom.btnDslHelp.textContent = state.showDslHelp ? "ヘルプを閉じる" : "? 文法ヘルプ";
  });

  // Draggable right pane splitter
  let splitDragging = false;
  dom.rightSplitter.addEventListener("mousedown", (e) => {
    e.preventDefault();
    splitDragging = true;
    dom.rightSplitter.classList.add("dragging");
  });
  window.addEventListener("mousemove", (e) => {
    if (!splitDragging) return;
    const w = Math.max(280, Math.min(720, window.innerWidth - e.clientX));
    dom.rightPane.style.width = `${w}px`;
    drawCanvas();
  });
  window.addEventListener("mouseup", () => {
    if (!splitDragging) return;
    splitDragging = false;
    dom.rightSplitter.classList.remove("dragging");
    drawCanvas();
  });

  window.addEventListener("resize", () => drawCanvas());
}

// Bootstrap
async function main() {
  try {
    state.wasm = await WasmEngine.load("./kairozu_web.wasm");
    const initData = state.wasm.call("init");
    state.samples = initData.samples;
    state.categories = initData.categories;
    state.catalog = initData.components;
    for (const item of state.catalog) {
      state.catalogByKind.set(item.kind, item);
    }

    // Build sample circuit quick buttons
    dom.sampleButtons.innerHTML = "";
    state.samples.forEach((s, idx) => {
      const btn = document.createElement("button");
      btn.className = "btn btn-xs btn-outline";
      btn.textContent = s.name;
      btn.title = s.description;
      btn.addEventListener("click", () => loadSample(idx));
      dom.sampleButtons.appendChild(btn);
    });

    setupCanvasEvents();
    setupKeyboardEvents();
    setupControls();

    // Load initial Wheatstone Bridge or RC Filter (default to RC Filter, or ?sample=<idx>)
    const params = new URLSearchParams(window.location.search);
    const initialIdx = Number.isInteger(Number(params.get("sample"))) && params.has("sample")
      ? Math.max(0, Math.min(state.samples.length - 1, Number(params.get("sample"))))
      : 3; // Showcase diamond Wheatstone Bridge on first open!
    loadSample(initialIdx);
    dom.loadingOverlay.classList.add("hidden");
  } catch (err) {
    dom.loadingOverlay.innerHTML = `<div class="loading-card">⚠ 読み込みエラー: ${err.message}</div>`;
    console.error(err);
  }
}

main();
