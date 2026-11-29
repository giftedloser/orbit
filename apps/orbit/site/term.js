// orbit-vt in the browser: the wasm engine, and a canvas that draws what it
// says is on screen. No framework and no generated bindings: the engine
// exports a dozen C functions and this file calls them.

const CELL = 16; // bytes per cell in a frame
const HEADER = 8; // u32 fields before the cells

// Cell flags, as orbit-vt numbers them.
const F = {
  BOLD: 1 << 0, ITALIC: 1 << 1, UNDERLINE: 1 << 2, DOUBLE: 1 << 3, CURL: 1 << 4,
  DOTTED: 1 << 5, DASHED: 1 << 6, DIM: 1 << 7, INVERSE: 1 << 8, HIDDEN: 1 << 9,
  STRIKE: 1 << 10, WIDE: 1 << 11,
};
const ANY_UNDERLINE = F.UNDERLINE | F.DOUBLE | F.CURL | F.DOTTED | F.DASHED;

// The Orbit theme, as the app ships it.
export const theme = {
  bg: '#0a0b0d',
  fg: '#e6e2dc',
  accent: '#ec7a3a',
  ok: '#6fc28b',
  err: '#ee6a5f',
  muted: '#6f6b66',
  ansi: [
    '#1b1c1f', '#f0786c', '#86cf8e', '#f0c464', '#7aaed6', '#d29be0', '#7fcfc8', '#dedad3',
    '#4e4b47', '#ff9083', '#a3e3a6', '#ffd884', '#99c6ec', '#e6b6f2', '#9fe3dc', '#f7f4ef',
  ],
};

// The 256-colour palette: 16 ANSI, a 6x6x6 cube, 24 greys.
const palette = (() => {
  const p = theme.ansi.slice();
  const steps = [0, 95, 135, 175, 215, 255];
  for (let r = 0; r < 6; r++)
    for (let g = 0; g < 6; g++)
      for (let b = 0; b < 6; b++) p.push(`rgb(${steps[r]},${steps[g]},${steps[b]})`);
  for (let i = 0; i < 24; i++) {
    const v = 8 + i * 10;
    p.push(`rgb(${v},${v},${v})`);
  }
  return p;
})();

function color(value, kind, fallback) {
  if (kind === 1) return palette[value & 255];
  if (kind === 2) return `rgb(${(value >> 16) & 255},${(value >> 8) & 255},${value & 255})`;
  return fallback;
}

/** Mix a CSS rgb()/hex colour toward the background, for dim text. */
function dim(c) {
  const m = c.startsWith('#')
    ? [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16))
    : c.match(/\d+/g).map(Number);
  const bg = [10, 11, 13];
  return `rgb(${m.map((v, i) => Math.round(v * 0.6 + bg[i] * 0.4)).join(',')})`;
}

let wasmPromise;

/** Load the engine once. Resolves to its exports. */
export function loadEngine(url = 'orbit_vt.wasm') {
  wasmPromise ??= (async () => {
    const imports = { host: { now_ms: () => performance.now() } };
    const response = await fetch(url);
    const bytes = await response.arrayBuffer();
    const { instance } = await WebAssembly.instantiate(bytes, imports);
    return { exports: instance.exports, size: bytes.byteLength };
  })();
  return wasmPromise;
}

const encoder = new TextEncoder();
const decoder = new TextDecoder();

export class Terminal {
  /**
   * @param {HTMLCanvasElement} canvas
   * @param {object} engine  the wasm exports
   */
  constructor(canvas, engine, { cols = 80, lines = 24, scrollback = 5000, fontSize = 14 } = {}) {
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d');
    this.x = engine;
    this.cols = cols;
    this.lines = lines;
    this.fontSize = fontSize;
    this.ptr = engine.orbit_new(lines, cols, scrollback);
    this.bytesIn = 0;
    this.focused = false;
    this.blinkOn = true;
    this.scheduled = false;
    this.gutter = 14; // room on the left for command-block bars
    this.measure();
    this.fit();
    setInterval(() => {
      this.blinkOn = !this.blinkOn;
      this.dirty = true;
    }, 530);
  }

  /** Setting `dirty` asks for a repaint; many requests make one frame. */
  set dirty(value) {
    if (!value || this.scheduled) return;
    this.scheduled = true;
    const paint = () => {
      if (!this.scheduled) return;
      this.scheduled = false;
      this.draw();
    };
    requestAnimationFrame(paint);
    // A tab in the background gets no animation frames. Draw anyway, a
    // little later, so the canvas is never left stale.
    setTimeout(paint, 120);
  }

  get dirty() {
    return this.scheduled;
  }

  font(bold, italic) {
    return `${italic ? 'italic ' : ''}${bold ? '700 ' : '400 '}${this.fontSize}px "Geist Mono", ui-monospace, Menlo, Consolas, monospace`;
  }

  /** Work out the size of a cell from the font. */
  measure() {
    const ctx = this.ctx;
    ctx.font = this.font(false, false);
    this.cellW = Math.max(1, Math.round(ctx.measureText('M').width * 100) / 100);
    this.cellH = Math.round(this.fontSize * 1.45);
  }

  /** Size the canvas to the grid, sharp on any display. */
  fit() {
    const dpr = window.devicePixelRatio || 1;
    const w = Math.ceil(this.gutter + this.cols * this.cellW + 8);
    const h = this.lines * this.cellH + 8;
    this.canvas.style.width = `${w}px`;
    this.canvas.style.height = `${h}px`;
    this.canvas.width = Math.round(w * dpr);
    this.canvas.height = Math.round(h * dpr);
    this.ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    this.dirty = true;
  }

  /** How many cells fit in a box of this many CSS pixels. */
  cellsFor(width, height) {
    return {
      cols: Math.max(2, Math.floor((width - this.gutter - 8) / this.cellW)),
      lines: Math.max(1, Math.floor((height - 8) / this.cellH)),
    };
  }

  resize(cols, lines) {
    if (cols === this.cols && lines === this.lines) return false;
    this.cols = cols;
    this.lines = lines;
    this.x.orbit_resize(this.ptr, lines, cols);
    this.fit();
    return true;
  }

  /** Feed the terminal what a program printed. */
  write(data) {
    const bytes = typeof data === 'string' ? encoder.encode(data) : data;
    if (!bytes.length) return;
    const at = this.x.orbit_input(this.ptr, bytes.length);
    new Uint8Array(this.x.memory.buffer, at, bytes.length).set(bytes);
    this.x.orbit_advance(this.ptr, bytes.length);
    this.bytesIn += bytes.length;
    this.dirty = true;
  }

  /** What the terminal answered to queries (cursor position and so on). */
  replies() {
    const at = this.x.orbit_replies(this.ptr);
    const len = this.x.orbit_replies_len(this.ptr);
    return len ? decoder.decode(new Uint8Array(this.x.memory.buffer, at, len).slice()) : '';
  }

  title() {
    const len = this.x.orbit_title_len(this.ptr);
    const at = this.x.orbit_title(this.ptr);
    return len ? decoder.decode(new Uint8Array(this.x.memory.buffer, at, len).slice()) : '';
  }

  text() {
    const at = this.x.orbit_text(this.ptr);
    const len = this.x.orbit_text_len(this.ptr);
    return decoder.decode(new Uint8Array(this.x.memory.buffer, at, len).slice());
  }

  scroll(delta) {
    this.x.orbit_scroll(this.ptr, delta);
    this.dirty = true;
  }

  scrollToBottom() {
    this.x.orbit_scroll(this.ptr, -2147483648);
    this.dirty = true;
  }

  stats() {
    return {
      history: this.history ?? 0,
      extras: this.x.orbit_extras(this.ptr),
      sound: this.x.orbit_validate(this.ptr) === 1,
      memory: this.x.memory.buffer.byteLength,
    };
  }

  draw() {
    const { ctx, cellW, cellH, gutter } = this;
    const at = this.x.orbit_frame(this.ptr);
    const len = this.x.orbit_frame_len(this.ptr);
    // Memory can grow between frames, so the view is made fresh each time.
    const view = new DataView(this.x.memory.buffer, at, len);
    const cols = view.getUint32(0, true);
    const lines = view.getUint32(4, true);
    const cursorRow = view.getUint32(8, true);
    const cursorCol = view.getUint32(12, true);
    const cursorShape = view.getUint32(16, true);
    this.history = view.getUint32(24, true);
    this.offset = view.getUint32(28, true);
    const blocks = HEADER * 4 + lines * cols * CELL;

    const w = this.canvas.width / (window.devicePixelRatio || 1);
    const h = this.canvas.height / (window.devicePixelRatio || 1);
    ctx.clearRect(0, 0, w, h);
    ctx.textBaseline = 'alphabetic';
    const baseline = Math.round(cellH * 0.72);
    const top = 4;

    for (let row = 0; row < lines; row++) {
      const y = top + row * cellH;

      // The command block this row belongs to: a slim bar in the gutter.
      const block = view.getUint8(blocks + row);
      const status = block & 15;
      if (status) {
        ctx.fillStyle = status === 2 ? theme.ok : status === 3 ? theme.err : theme.accent;
        ctx.globalAlpha = status === 3 ? 0.9 : status === 2 ? 0.5 : 0.75;
        const first = block & 16 ? 2 : 0;
        ctx.fillRect(4, y + first, 2, cellH - first);
        ctx.globalAlpha = 1;
      }

      // Backgrounds first, merged into runs.
      let runStart = -1;
      let runColor = null;
      const flush = (end) => {
        if (runColor) {
          ctx.fillStyle = runColor;
          ctx.fillRect(gutter + runStart * cellW, y, (end - runStart) * cellW + 0.5, cellH);
        }
        runColor = null;
      };
      for (let col = 0; col < cols; col++) {
        const o = HEADER * 4 + (row * cols + col) * CELL;
        const flags = view.getUint16(o + 12, true);
        const kinds = view.getUint8(o + 14);
        let bg = color(view.getUint32(o + 8, true), (kinds >> 2) & 3, null);
        if (flags & F.INVERSE) bg = color(view.getUint32(o + 4, true), kinds & 3, theme.fg);
        if (bg !== runColor) {
          flush(col);
          runStart = col;
          runColor = bg;
        }
      }
      flush(cols);

      // Then the characters.
      let lastFont = '';
      for (let col = 0; col < cols; col++) {
        const o = HEADER * 4 + (row * cols + col) * CELL;
        const cp = view.getUint32(o, true);
        const flags = view.getUint16(o + 12, true);
        const kinds = view.getUint8(o + 14);
        const underCursor =
          row === cursorRow && col === cursorCol && cursorShape === 0 && this.focused && this.blinkOn;
        if (cp === 0 || flags & F.HIDDEN) continue;
        let fg = color(view.getUint32(o + 4, true), kinds & 3, theme.fg);
        if (flags & F.INVERSE) fg = color(view.getUint32(o + 8, true), (kinds >> 2) & 3, theme.bg);
        if (flags & F.DIM) fg = dim(fg);
        if (underCursor) fg = theme.bg;
        const x = gutter + col * cellW;
        const cellSpan = flags & F.WIDE ? 2 : 1;

        if (cp !== 32) {
          const font = this.font(flags & F.BOLD, flags & F.ITALIC);
          if (font !== lastFont) {
            ctx.font = font;
            lastFont = font;
          }
          ctx.fillStyle = fg;
          let text = String.fromCodePoint(cp);
          const combining = view.getUint8(o + 15);
          if (combining) text += String.fromCodePoint(0x300 + combining - 1);
          if (cp >= 0x2500 && cp <= 0x259f) {
            drawBox(ctx, cp, x, y, cellW, cellH, fg) || ctx.fillText(text, x, y + baseline);
          } else {
            ctx.fillText(text, x, y + baseline);
          }
        }
        if (flags & (ANY_UNDERLINE | F.STRIKE) || kinds & 16) {
          ctx.strokeStyle = fg;
          ctx.lineWidth = 1;
          ctx.setLineDash(flags & F.DOTTED || kinds & 16 ? [1, 2] : flags & F.DASHED ? [3, 2] : []);
          const line = (ly) => {
            ctx.beginPath();
            ctx.moveTo(x, Math.round(ly) + 0.5);
            ctx.lineTo(x + cellSpan * cellW, Math.round(ly) + 0.5);
            ctx.stroke();
          };
          if (flags & F.CURL) {
            ctx.beginPath();
            const uy = y + baseline + 2.5;
            for (let i = 0; i <= cellSpan * cellW; i++) {
              const py = uy + Math.sin(((x + i) / cellW) * Math.PI * 2) * 1.2;
              i ? ctx.lineTo(x + i, py) : ctx.moveTo(x + i, py);
            }
            ctx.stroke();
          } else if (flags & ANY_UNDERLINE || kinds & 16) {
            line(y + baseline + 2);
            if (flags & F.DOUBLE) line(y + baseline + 4);
          }
          if (flags & F.STRIKE) line(y + cellH * 0.5);
          ctx.setLineDash([]);
        }
      }
    }

    // The cursor: a block (the character under it shows through in the
    // background colour), a bar or an underline. Hollow when unfocused.
    if (cursorRow < lines) {
      const x = gutter + cursorCol * cellW;
      const y = top + cursorRow * cellH;
      ctx.fillStyle = theme.accent;
      ctx.strokeStyle = theme.accent;
      if (!this.focused) {
        ctx.lineWidth = 1;
        ctx.strokeRect(x + 0.5, y + 0.5, cellW - 1, cellH - 1);
      } else if (this.blinkOn) {
        if (cursorShape === 0) {
          ctx.globalCompositeOperation = 'destination-over';
          ctx.fillRect(x, y, cellW, cellH);
          ctx.globalCompositeOperation = 'source-over';
        } else if (cursorShape === 1) ctx.fillRect(x, y + cellH - 2, cellW, 2);
        else ctx.fillRect(x, y, 2, cellH);
      }
    }

    // Scrolled back: a thumb on the right edge.
    if (this.offset > 0 && this.history > 0) {
      const total = this.history + lines;
      const thumb = Math.max(18, (lines / total) * h);
      const pos = (1 - this.offset / this.history) * (h - thumb);
      ctx.fillStyle = 'rgba(236,122,58,0.55)';
      ctx.fillRect(w - 3, pos, 3, thumb);
    }
  }
}

// Box-drawing as geometry, so lines meet exactly at any size (the same
// idea as Orbit's own renderer, reduced to the common light lines and the
// block elements).
const LIGHT = {
  0x2500: 'lr', 0x2502: 'ud', 0x250c: 'rd', 0x2510: 'ld', 0x2514: 'ru', 0x2518: 'lu',
  0x251c: 'urd', 0x2524: 'uld', 0x252c: 'lrd', 0x2534: 'lru', 0x253c: 'lrud',
  0x256d: 'rd', 0x256e: 'ld', 0x256f: 'lu', 0x2570: 'ru',
};

function drawBox(ctx, cp, x, y, w, h, fg) {
  ctx.fillStyle = fg;
  const arms = LIGHT[cp];
  if (arms) {
    const cx = Math.round(x + w / 2 - 0.5);
    const cy = Math.round(y + h / 2 - 0.5);
    if (arms.includes('l')) ctx.fillRect(x, cy, cx - x + 1, 1);
    if (arms.includes('r')) ctx.fillRect(cx, cy, x + w - cx + 0.5, 1);
    if (arms.includes('u')) ctx.fillRect(cx, y, 1, cy - y + 1);
    if (arms.includes('d')) ctx.fillRect(cx, cy, 1, y + h - cy);
    return true;
  }
  if (cp >= 0x2581 && cp <= 0x2588) {
    const eighths = cp - 0x2580;
    const bar = (h * eighths) / 8;
    ctx.fillRect(x, y + h - bar, w + 0.5, bar);
    return true;
  }
  if (cp === 0x2580) return ctx.fillRect(x, y, w + 0.5, h / 2), true;
  if (cp >= 0x2591 && cp <= 0x2593) {
    ctx.globalAlpha = [0.25, 0.5, 0.75][cp - 0x2591];
    ctx.fillRect(x, y, w + 0.5, h);
    ctx.globalAlpha = 1;
    return true;
  }
  return false;
}
