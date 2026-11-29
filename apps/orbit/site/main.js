import { loadEngine, Terminal, theme } from './term.js';
import { Shell } from './shell.js';

// Native throughput, MiB/s: [workload, orbit-vt, alacritty_terminal].
// From `cargo run -p orbit-vt --release --example bench`.
const NATIVE = [
  ['plain text', 528, 133],
  ['long lines (wrapping)', 634, 168],
  ['coloured output', 294, 148],
  ['unicode text', 178, 118],
  ['full-screen repaint', 373, 237],
  ['scrolling region', 460, 111],
];
// Which native rows the in-browser benchmark measures, in its own order.
const BROWSER_ROWS = [0, 2, 3, 4];

const $ = (id) => document.getElementById(id);
const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;

// ── the dithered planet behind the page ─────────────────────────────────
function drawBackdrop() {
  const canvas = $('backdrop');
  const dpr = Math.min(2, window.devicePixelRatio || 1);
  const w = innerWidth;
  const h = innerHeight;
  canvas.width = w * dpr;
  canvas.height = h * dpr;
  const ctx = canvas.getContext('2d');
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, w, h);
  // An 8×8 Bayer matrix: the same ordered dither Orbit prints behind its
  // terminal.
  const bayer = [
    0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26, 12, 44, 4, 36, 14, 46, 6, 38, 60, 28, 52, 20, 62, 30,
    54, 22, 3, 35, 11, 43, 1, 33, 9, 41, 51, 19, 59, 27, 49, 17, 57, 25, 15, 47, 7, 39, 13, 45, 5, 37, 63, 31, 55, 23,
    61, 29, 53, 21,
  ];
  const cell = 4;
  const r = Math.min(w, h) * 0.42;
  const cx = w - r * 0.35;
  const cy = h * 0.5 + r * 0.9;
  ctx.fillStyle = theme.accent;
  for (let y = Math.max(0, cy - r * 1.9); y < h; y += cell) {
    for (let x = Math.max(0, cx - r * 2.4); x < w; x += cell) {
      const dx = (x - cx) / r;
      const dy = (y - cy) / r;
      const d2 = dx * dx + dy * dy;
      let v = 0;
      if (d2 < 1) {
        // A sphere lit from the upper left.
        const z = Math.sqrt(1 - d2);
        v = Math.max(0, -dx * 0.55 - dy * 0.6 + z * 0.58) * 0.55;
      } else {
        // A ring: an ellipse, tilted.
        const rx = dx * 0.94 + dy * 0.34;
        const ry = (-dx * 0.34 + dy * 0.94) / 0.24;
        const ring = Math.sqrt(rx * rx + ry * ry);
        if (ring > 1.55 && ring < 1.95 && !(ry < 0 && Math.abs(rx) < 0.98)) v = 0.2;
      }
      if (v * 64 > bayer[((y / cell) & 7) * 8 + ((x / cell) & 7)]) {
        ctx.globalAlpha = 0.22;
        ctx.fillRect(x, y, cell - 1, cell - 1);
      }
    }
  }
}

// ── the chart ───────────────────────────────────────────────────────────
function buildChart(browser = null) {
  const chart = $('chart');
  const max = Math.max(...NATIVE.map((r) => r[1]), ...(browser ?? []));
  chart.innerHTML = '';
  NATIVE.forEach(([name, ours, theirs], i) => {
    const row = document.createElement('div');
    row.className = 'row';
    const yours = browser ? browser[BROWSER_ROWS.indexOf(i)] : undefined;
    row.innerHTML =
      `<div class="label"><span>${name}</span><b>${(ours / theirs).toFixed(1)}×</b></div>` +
      `<div class="bar ours"><i data-w="${(ours / max) * 100}"></i><span>${ours}</span></div>` +
      `<div class="bar theirs"><i data-w="${(theirs / max) * 100}"></i><span>${theirs}</span></div>` +
      (yours ? `<div class="bar yours"><i data-w="${(yours / max) * 100}"></i><span>${yours.toFixed(0)}</span></div>` : '');
    chart.append(row);
  });
  const legend = document.createElement('div');
  legend.className = 'legend';
  legend.innerHTML =
    `<span><i style="background:var(--accent)"></i>orbit-vt</span>` +
    `<span><i style="background:var(--faint)"></i>alacritty_terminal</span>` +
    (browser ? `<span><i style="background:var(--ok)"></i>orbit-vt in this tab (wasm)</span>` : '') +
    `<span style="margin-left:auto">MiB/s</span>`;
  chart.append(legend);
  const grow = () => chart.querySelectorAll('i[data-w]').forEach((b) => (b.style.width = `${b.dataset.w}%`));
  if (browser || reduced) return requestAnimationFrame(grow);
  new IntersectionObserver(
    (entries, observer) => {
      if (entries.some((e) => e.isIntersecting)) {
        grow();
        observer.disconnect();
      }
    },
    { threshold: 0.3 },
  ).observe(chart);
}

// ── the terminal ────────────────────────────────────────────────────────
async function boot() {
  drawBackdrop();
  addEventListener('resize', drawBackdrop);
  addEventListener('scroll', () => document.querySelector('.top').classList.toggle('scrolled', scrollY > 8), {
    passive: true,
  });
  buildChart();

  // The fonts must be in before cells are measured.
  await Promise.all([
    document.fonts.load('14px "Geist Mono"'),
    document.fonts.load('700 14px "Geist Mono"'),
    document.fonts.load('italic 14px "Geist Mono"'),
  ]).catch(() => {});

  let engine;
  try {
    engine = await loadEngine();
  } catch (e) {
    $('loading').textContent = 'The engine failed to load. Serve this folder over http (wasm cannot load from file://).';
    console.error(e);
    return;
  }

  const body = $('body');
  const card = $('card');
  const main = document.querySelector('main');
  // The room there is for the terminal. A pane that hasn't been laid out
  // yet reports no width; fall back to the window's.
  const room = () => {
    const style = getComputedStyle(main);
    const inner = main.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
    return Math.max(280, Math.min(inner > 0 ? inner : innerWidth - 40, 1000));
  };
  const fontSize = room() < 520 ? 11 : room() < 760 ? 12.5 : 14;
  const term = new Terminal($('term'), engine.exports, { fontSize, cols: 80, lines: 24 });
  // Until the visitor resizes it by hand, the terminal follows the page.
  let sizedByHand = false;
  const autoFit = () => {
    if (sizedByHand) return false;
    const fit = term.cellsFor(room() - 14, 0);
    return term.resize(Math.min(104, fit.cols), room() < 520 ? 20 : 26);
  };
  autoFit();
  $('loading').classList.add('gone');

  const sizePill = $('size');
  const showSize = (live) => {
    sizePill.textContent = `${term.cols} × ${term.lines}`;
    sizePill.classList.toggle('resizing', !!live);
  };
  showSize();
  new ResizeObserver(() => {
    if (autoFit()) showSize();
  }).observe(main);

  const stats = () => {
    const s = term.stats();
    $('s-bytes').textContent = term.bytesIn.toLocaleString('en-US');
    $('s-history').textContent = s.history.toLocaleString('en-US');
    $('s-extras').textContent = s.extras.toLocaleString('en-US');
    $('s-memory').textContent = `${(s.memory / 1048576).toFixed(1)} MiB`;
    const sound = $('s-sound');
    sound.textContent = s.sound ? 'hold' : 'VIOLATED';
    sound.className = s.sound ? 'good' : 'bad';
    const title = term.title();
    if (title) $('title').textContent = title;
  };
  let statsQueued = false;
  const queueStats = () => {
    if (statsQueued) return;
    statsQueued = true;
    requestAnimationFrame(() => {
      statsQueued = false;
      stats();
    });
  };

  /** Animate the width to `cols`, a column or two a frame. */
  // (A demo resizing the terminal counts as "by hand": the page must not
  // snap it back halfway through.)
  const resizeTo = (cols) =>
    new Promise((resolve) => {
      sizedByHand = true;
      const step = () => {
        if (term.cols === cols) {
          showSize(false);
          return resolve();
        }
        const delta = Math.sign(cols - term.cols) * Math.min(2, Math.abs(cols - term.cols));
        term.resize(term.cols + delta, term.lines);
        showSize(true);
        queueStats();
        reduced ? step() : setTimeout(step, 16);
      };
      step();
    });

  const shell = new Shell(term, {
    engine: engine.exports,
    wasmSize: engine.size,
    resizeTo,
    onStats: queueStats,
    onBench: (results) => {
      buildChart(results);
      $('bench-note').innerHTML += ' <em>Green bars are this tab.</em>';
    },
  });
  shell.start();

  // Focus and keys.
  const setFocus = (on) => {
    term.focused = on;
    term.dirty = true;
    card.classList.toggle('focused', on);
  };
  body.addEventListener('focus', () => setFocus(true));
  body.addEventListener('blur', () => setFocus(false));
  body.addEventListener('keydown', (event) => {
    if (shell.key(event)) event.preventDefault();
  });
  body.addEventListener('paste', (event) => {
    event.preventDefault();
    if (!shell.running) shell.insert(event.clipboardData.getData('text'));
  });
  body.addEventListener(
    'wheel',
    (event) => {
      const lines = Math.round(-event.deltaY / term.cellH) || -Math.sign(event.deltaY);
      const before = term.offset ?? 0;
      const wouldMove = (lines > 0 && before < (term.history ?? 0)) || (lines < 0 && before > 0);
      if (!wouldMove) return;
      event.preventDefault();
      term.scroll(lines);
    },
    { passive: false },
  );

  // The command chips.
  $('chips').addEventListener('click', (event) => {
    const command = event.target.closest('button')?.dataset.run;
    if (!command) return;
    body.focus({ preventScroll: true });
    if (shell.running) shell.aborted = true;
    shell.replaceLine('');
    shell.type(command);
  });

  // Drag the corner: the terminal resizes and the engine re-wraps, live.
  const grip = $('grip');
  let drag = null;
  grip.addEventListener('pointerdown', (event) => {
    event.preventDefault();
    grip.setPointerCapture(event.pointerId);
    grip.classList.add('dragging');
    sizedByHand = true;
    const box = $('term').getBoundingClientRect();
    drag = { x: event.clientX, y: event.clientY, w: box.width, h: box.height };
  });
  grip.addEventListener('pointermove', (event) => {
    if (!drag) return;
    const max = Math.max(room(), main.clientWidth - 40) - 14;
    const want = term.cellsFor(
      Math.min(max, drag.w + event.clientX - drag.x),
      drag.h + event.clientY - drag.y,
    );
    if (term.resize(Math.min(200, want.cols), Math.min(60, Math.max(4, want.lines)))) {
      showSize(true);
      queueStats();
    }
  });
  const endDrag = () => {
    drag = null;
    grip.classList.remove('dragging');
    showSize(false);
  };
  grip.addEventListener('pointerup', endDrag);
  grip.addEventListener('pointercancel', endDrag);
  // The same with the keyboard.
  grip.addEventListener('keydown', (event) => {
    const move = { ArrowLeft: [-2, 0], ArrowRight: [2, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[event.key];
    if (!move) return;
    event.preventDefault();
    sizedByHand = true;
    term.resize(Math.max(20, term.cols + move[0]), Math.max(4, term.lines + move[1]));
    showSize(false);
    queueStats();
  });

  stats();
  // Say hello: the first thing a visitor sees is the engine doing something.
  await new Promise((r) => setTimeout(r, reduced ? 0 : 500));
  if (!shell.running && !shell.line) reduced ? shell.run('help') : shell.type('help');
}

boot();
