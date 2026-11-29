// A small shell that lives in the page. It is the "program" on the other
// end of the terminal: everything it shows, it shows by writing bytes and
// escape sequences to the engine, the way a real program would. It also
// emits the OSC 133 marks a real shell integration does, so the engine
// tracks its commands as blocks.

const ESC = '\x1b';
const CSI = '\x1b[';
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const sgr = (...codes) => `${CSI}${codes.join(';')}m`;
const reset = sgr(0);
const bold = (s) => `${sgr(1)}${s}${sgr(22)}`;
const dim = (s) => `${sgr(2)}${s}${sgr(22)}`;
const fg = (n, s) => `${sgr(38, 5, n)}${s}${sgr(39)}`;
const rgb = (r, g, b, s) => `${sgr(38, 2, r, g, b)}${s}${sgr(39)}`;
const accent = (s) => rgb(236, 122, 58, s);
const link = (url, text) => `${ESC}]8;;${url}${ESC}\\${text}${ESC}]8;;${ESC}\\`;

const HELP = [
  ['tour', 'everything below, one after another'],
  ['colors', '16, 256 and 24-bit colour'],
  ['text', 'bold, italic, five kinds of underline, links'],
  ['unicode', 'wide characters, emoji, combining marks, box drawing'],
  ['tui', 'a full-screen program on the alternate screen'],
  ['reflow', 'narrow the terminal and watch text re-wrap'],
  ['blocks', 'commands as blocks, green or red by how they ended'],
  ['bench', 'how fast this engine parses, on your machine'],
  ['fuzz [n]', 'throw n random byte streams at the engine'],
  ['rain', 'a few thousand cells a frame, for fun'],
  ['about', 'what is running here'],
  ['clear', 'clear the screen (it scrolls into history)'],
];

export class Shell {
  /**
   * @param {import('./term.js').Terminal} term
   * @param {object} host  { engine, wasmSize, resizeTo(cols), onStats() }
   */
  constructor(term, host) {
    this.term = term;
    this.host = host;
    this.line = '';
    this.history = [];
    this.historyAt = 0;
    this.running = false;
    this.aborted = false;
    this.queue = Promise.resolve();
  }

  write(s) {
    this.term.write(s);
    this.host.onStats?.();
  }

  prompt() {
    this.write(
      `${ESC}]133;A\x07${accent('orbit')} ${dim('~')} ${accent('❯')} ${ESC}]133;B\x07`,
    );
  }

  start() {
    this.write(`${ESC}]0;orbit-sh${ESC}\\`);
    this.prompt();
  }

  /** A key from the keyboard. Returns true if it was used. */
  key(event) {
    const { key, ctrlKey, metaKey, altKey } = event;
    if (metaKey) return false;
    if (ctrlKey && key.toLowerCase() === 'c') {
      if (this.running) this.aborted = true;
      else {
        this.write('^C\r\n');
        this.line = '';
        this.prompt();
      }
      return true;
    }
    if (ctrlKey && key.toLowerCase() === 'l') {
      if (!this.running) {
        this.write(`${CSI}2J${CSI}H`);
        this.prompt();
        this.write(this.line);
      }
      return true;
    }
    if (ctrlKey || altKey) return false;
    if (this.running) return key.length === 1 || key === 'Enter';
    this.term.scrollToBottom();
    if (key === 'Enter') {
      this.submit();
    } else if (key === 'Backspace') {
      if (this.line) {
        const chars = [...this.line];
        const last = chars.pop();
        this.line = chars.join('');
        this.write(cellWidth(last) === 2 ? '\b\b  \b\b' : '\b \b');
      }
    } else if (key === 'ArrowUp' || key === 'ArrowDown') {
      const at = this.historyAt + (key === 'ArrowUp' ? -1 : 1);
      if (at >= 0 && at <= this.history.length) {
        this.historyAt = at;
        this.replaceLine(this.history[at] ?? '');
      }
    } else if (key === 'Tab') {
      const match = HELP.map(([c]) => c.split(' ')[0]).filter((c) => c.startsWith(this.line));
      if (this.line && match.length === 1) this.replaceLine(match[0]);
    } else if (key.length === 1 || [...key].length === 1) {
      this.insert(key);
    } else {
      return false;
    }
    return true;
  }

  insert(text) {
    // Keep the line on one row; this is a demo shell, not readline.
    const room = this.term.cols - 12 - [...this.line].reduce((n, c) => n + cellWidth(c), 0);
    const add = [...text.replace(/[\r\n\t]/g, ' ')].slice(0, Math.max(0, room)).join('');
    this.line += add;
    this.write(add);
  }

  replaceLine(text) {
    const cells = [...this.line].reduce((n, c) => n + cellWidth(c), 0);
    this.write('\b'.repeat(cells) + `${CSI}K`);
    this.line = '';
    this.insert(text);
  }

  submit() {
    const command = this.line.trim();
    this.line = '';
    this.write('\r\n');
    if (command) {
      this.history.push(command);
      this.historyAt = this.history.length;
    }
    return this.run(command);
  }

  /** Type a command as a person would, then run it. */
  async type(command) {
    await this.queue;
    this.term.scrollToBottom();
    for (const ch of command) {
      this.insert(ch);
      await sleep(28 + Math.random() * 40);
    }
    await sleep(220);
    return this.submit();
  }

  run(command) {
    this.queue = this.queue.then(() => this.execute(command));
    return this.queue;
  }

  async execute(command) {
    if (!command) return this.prompt();
    this.running = true;
    this.aborted = false;
    this.write(`${ESC}]133;C\x07`);
    const [name, ...args] = command.split(/\s+/);
    let code = 0;
    try {
      const fn = COMMANDS[name];
      if (fn) code = (await fn.call(this, args)) ?? 0;
      else {
        this.write(`orbit-sh: command not found: ${name}\r\n${dim('try')} help\r\n`);
        code = 127;
      }
    } catch (e) {
      this.write(`${reset}\r\n${sgr(31)}${String(e)}${reset}\r\n`);
      code = 1;
    }
    if (this.aborted) {
      this.write(`${reset}${CSI}?25h^C\r\n`);
      code = 130;
    }
    this.running = false;
    this.write(`${ESC}]133;D;${code}\x07`);
    this.prompt();
  }

  /** Pause between steps of a demo; false if the user pressed ^C. */
  async pause(ms) {
    await sleep(ms);
    return !this.aborted;
  }
}

// A rough width, good enough to erase what was typed.
function cellWidth(ch) {
  const cp = ch.codePointAt(0);
  return (cp >= 0x1100 && cp <= 0x115f) ||
    (cp >= 0x2e80 && cp <= 0xa4cf) ||
    (cp >= 0xac00 && cp <= 0xd7a3) ||
    (cp >= 0xf900 && cp <= 0xfaff) ||
    (cp >= 0xff00 && cp <= 0xff60) ||
    (cp >= 0x1f300 && cp <= 0x1faff)
    ? 2
    : 1;
}

function bar(fraction, width, n = 208) {
  const blocks = ' ▏▎▍▌▋▊▉█';
  const cells = fraction * width;
  const full = Math.floor(cells);
  const part = blocks[Math.round((cells - full) * 8)];
  return fg(n, '█'.repeat(full) + (full < width ? part : '')) + ' '.repeat(Math.max(0, width - full - 1));
}

const COMMANDS = {
  async help() {
    this.write(`${bold('orbit-sh')} ${dim('· a shell that lives in this page, talking to orbit-vt')}\r\n\r\n`);
    for (const [name, what] of HELP) this.write(`  ${accent(name.padEnd(10))} ${what}\r\n`);
    this.write(`\r\n${dim('Drag the corner of the terminal to resize it. Scroll for history. ^C stops a demo.')}\r\n`);
  },

  async about() {
    const { engine, wasmSize } = this.host;
    const s = this.term.stats();
    this.write(
      [
        `${accent('orbit-vt')}  the terminal engine behind Orbit, compiled to WebAssembly`,
        '',
        `  module      ${bold((wasmSize / 1024).toFixed(0) + ' KiB')} of wasm, no JavaScript bindings generator`,
        `  cell        ${bold('16 bytes')}, Copy, no pointers`,
        `  this grid   ${bold(`${this.term.cols} × ${this.term.lines}`)}, ${s.history} rows of history`,
        `  memory      ${(s.memory / 1048576).toFixed(1)} MiB of wasm memory in use`,
        `  invariants  ${s.sound ? sgr(32) + 'all hold' : sgr(31) + 'VIOLATED'}${reset}`,
        '',
        `  ${dim('Everything on this screen was drawn by writing bytes to the same engine')}`,
        `  ${dim('the native app uses. Source:')} ${link('https://github.com/giftedloser/univrs', 'github.com/giftedloser/univrs')}`,
        '',
      ].join('\r\n'),
    );
    void engine;
  },

  async clear() {
    this.write(`${CSI}2J${CSI}H`);
  },

  async colors() {
    this.write(`${dim('16 ANSI colours')}\r\n  `);
    for (let i = 0; i < 16; i++) {
      this.write(`${sgr(48, 5, i)}   ${reset}`);
      if (i === 7) this.write('\r\n  ');
    }
    this.write(`\r\n\r\n${dim('the 6×6×6 cube and the grey ramp')}\r\n`);
    for (let g = 0; g < 6; g++) {
      this.write('  ');
      for (let r = 0; r < 6; r++) {
        for (let b = 0; b < 6; b++) this.write(`${sgr(48, 5, 16 + r * 36 + g * 6 + b)} ${reset}`);
        this.write(' ');
      }
      this.write('\r\n');
      if (!(await this.pause(30))) return;
    }
    this.write('  ');
    for (let i = 232; i < 256; i++) this.write(`${sgr(48, 5, i)}  ${reset}`);
    const width = Math.min(72, this.term.cols - 4);
    this.write(`\r\n\r\n${dim('24-bit colour, two pixels per cell with ▀')}\r\n`);
    for (let row = 0; row < 4; row++) {
      let line = '  ';
      for (let x = 0; x < width; x++) {
        const hue = (x / width) * 360;
        const [r1, g1, b1] = hsl(hue, 0.85, 0.62 - row * 0.1);
        const [r2, g2, b2] = hsl(hue, 0.85, 0.57 - row * 0.1);
        line += `${sgr(38, 2, r1, g1, b1)}${sgr(48, 2, r2, g2, b2)}▀`;
      }
      this.write(line + reset + '\r\n');
      if (!(await this.pause(40))) return;
    }
  },

  async text() {
    const rows = [
      [`${sgr(1)}bold${reset}`, `${sgr(3)}italic${reset}`, `${sgr(1, 3)}both${reset}`, `${sgr(2)}dim${reset}`, `${sgr(7)} inverse ${reset}`, `${sgr(9)}struck${reset}`],
      [`${sgr(4)}underline${reset}`, `${CSI}4:2mdouble${reset}`, `${CSI}4:3mcurly${reset}`, `${CSI}4:4mdotted${reset}`, `${CSI}4:5mdashed${reset}`],
      [`${CSI}4:3m${sgr(58, 5, 203)}a red squiggle under white text${reset}`],
      [`a link: ${link('https://github.com/giftedloser/univrs', 'OSC 8 hyperlinks')} ${dim('(one stored entry, however many cells)')}`],
    ];
    for (const row of rows) {
      this.write('  ' + row.join('   ') + '\r\n\r\n');
      if (!(await this.pause(120))) return;
    }
  },

  async unicode() {
    const lines = [
      `  ${dim('wide')}       日本語のテキスト  한국어  中文字符  ｆｕｌｌｗｉｄｔｈ`,
      `  ${dim('emoji')}      🚀 🪐 🛰️  ✨ 🌍 🔭`,
      `  ${dim('combining')}  é ä ñ ô ů  ${dim('(one cell each, marks stacked on it)')}`,
      `  ${dim('mixed')}      ${fg(110, 'café')} → ${fg(150, '東京')} → ${fg(216, 'Ελλάδα')} → ${fg(176, 'Москва')}`,
      '',
      `  ${fg(244, '╭──────────┬──────────╮')}`,
      `  ${fg(244, '│')} ${accent('box')}      ${fg(244, '│')} drawing  ${fg(244, '│')}  ${dim('lines are drawn as geometry,')}`,
      `  ${fg(244, '├──────────┼──────────┤')}  ${dim('so they meet at any size')}`,
      `  ${fg(244, '│')} ▁▂▃▄▅▆▇█ ${fg(244, '│')} ░▒▓█▓▒░  ${fg(244, '│')}`,
      `  ${fg(244, '╰──────────┴──────────╯')}`,
      '',
    ];
    for (const l of lines) {
      this.write(l + '\r\n');
      if (!(await this.pause(60))) return;
    }
  },

  async blocks() {
    this.write(
      [
        `  The shell marks where each prompt and command begins and ends`,
        `  ${dim('(OSC 133)')}. The engine keeps those marks ${bold('in the cells')}, so they scroll,`,
        `  re-wrap and get erased along with the text they belong to.`,
        '',
        `  Look left: ${sgr(32)}green${reset} for a command that succeeded, ${sgr(31)}red${reset} for one that`,
        `  failed. Try ${accent('true')}, ${accent('false')} or a command that doesn't exist.`,
        '',
      ].join('\r\n'),
    );
  },

  async true() {
    return 0;
  },

  async false() {
    return 1;
  },

  async reflow() {
    const paragraph =
      'A terminal is a grid, but what programs print into it are lines. When the window narrows, a good terminal re-wraps ' +
      'those lines instead of cutting them off, and when it widens again they flow back. orbit-vt keeps track of which rows ' +
      'are continuations of the row above, gathers each logical line, and lays it out again at the new width: 世界 never ' +
      'splits a wide character across the edge, and the cursor stays on the text it was on.';
    this.write(`${fg(250, paragraph)}\r\n\r\n`);
    this.write(`${dim('  narrowing…')}\r\n`);
    const cols = this.term.cols;
    for (const target of [Math.max(34, cols - 30), Math.max(24, cols - 50), cols]) {
      if (!(await this.pause(650))) break;
      await this.host.resizeTo(target);
    }
    await this.host.resizeTo(cols);
    this.write(`${dim('  …and back. Not one character lost. Drag the corner to try it yourself.')}\r\n`);
  },

  async tui() {
    const t = this.term;
    const W = t.cols;
    const H = t.lines;
    const names = ['parser', 'grid', 'reflow', 'search', 'pty', 'render', 'fuzz', 'bench'];
    const load = names.map(() => Math.random());
    this.write(`${CSI}?1049h${CSI}?25l`);
    const started = performance.now();
    let frame = 0;
    while (performance.now() - started < 5200 && !this.aborted) {
      let out = `${CSI}?2026h${CSI}H`;
      const title = ' orbit-top ';
      out += `${sgr(48, 5, 236)}${sgr(38, 5, 215)}${bold(title)}${sgr(38, 5, 245)}`;
      out += ` alternate screen · ${W}×${H} · frame ${String(frame).padStart(3)} `.padEnd(W - title.length);
      out += reset;
      const barW = Math.max(10, Math.min(46, W - 30));
      names.forEach((name, i) => {
        load[i] = Math.min(1, Math.max(0.02, load[i] + (Math.random() - 0.5) * 0.18));
        const pct = load[i];
        const colour = pct > 0.8 ? 203 : pct > 0.55 ? 215 : 114;
        out += `${CSI}${3 + i};3H${fg(245, name.padEnd(7))} ${fg(244, '[')}${bar(pct, barW, colour)}${fg(244, ']')} ${String(Math.round(pct * 100)).padStart(3)}%${CSI}K`;
      });
      // A sine wave drawn with block characters, scrolling.
      const rows = Math.max(3, Math.min(8, H - names.length - 7));
      const top = 4 + names.length;
      const plotW = Math.min(W - 6, 90);
      for (let r = 0; r < rows; r++) {
        let line = '';
        for (let x = 0; x < plotW; x++) {
          const v = (Math.sin(x * 0.17 + frame * 0.22) * 0.5 + 0.5) * rows * 8;
          const here = v - (rows - 1 - r) * 8;
          const ch = here >= 8 ? '█' : here > 0 ? ' ▁▂▃▄▅▆▇'[Math.floor(here)] : ' ';
          line += ch;
        }
        out += `${CSI}${top + r};4H${rgb(236, 122 + r * 10, 58 + r * 14, line)}`;
      }
      out += `${CSI}${H};1H${sgr(48, 5, 236)}${sgr(38, 5, 245)}`;
      out += ` every frame: cursor addressing, colours, and a synchronized update (mode 2026) `.slice(0, W).padEnd(W);
      out += `${reset}${CSI}?2026l`;
      this.write(out);
      frame++;
      await sleep(50);
    }
    this.write(`${CSI}?25h${CSI}?1049l`);
    if (!this.aborted)
      this.write(`${dim(`  ${frame} frames on the alternate screen; the shell's screen came back untouched.`)}\r\n`);
  },

  async rain() {
    const t = this.term;
    const W = t.cols;
    const H = t.lines;
    const drops = Array.from({ length: W }, () => Math.random() * -H);
    const glyphs = 'ｱｲｳｴｵｶｷｸｹｺ0123456789:.=*+-<>¦';
    this.write(`${CSI}?1049h${CSI}?25l${CSI}2J`);
    const started = performance.now();
    while (performance.now() - started < 5000 && !this.aborted) {
      let out = `${CSI}?2026h`;
      for (let x = 0; x < W; x += 2) {
        const y = Math.floor(drops[x]);
        for (let k = 0; k < 14; k++) {
          const row = y - k;
          if (row < 1 || row > H) continue;
          const ch = glyphs[(Math.random() * glyphs.length) | 0];
          const v = k === 0 ? [255, 236, 214] : [236 - k * 14, Math.max(30, 122 - k * 7), Math.max(10, 58 - k * 3)];
          out += `${CSI}${row};${x + 1}H${sgr(38, 2, ...v)}${ch}`;
        }
        if (y - 14 >= 1 && y - 14 <= H) out += `${CSI}${y - 14};${x + 1}H  `;
        drops[x] += 0.5 + Math.random() * 0.7;
        if (drops[x] - 14 > H) drops[x] = Math.random() * -20;
      }
      this.write(out + `${reset}${CSI}?2026l`);
      await sleep(33);
    }
    this.write(`${CSI}?25h${CSI}?1049l`);
  },

  async bench() {
    const { engine } = this.host;
    const workloads = ['plain text', 'coloured output', 'unicode text', 'full-screen repaint'];
    this.write(`  ${dim('parsing generated output through a 50×160 terminal, in this tab')}\r\n\r\n`);
    const results = [];
    for (let i = 0; i < workloads.length; i++) {
      this.write(`  ${workloads[i].padEnd(20)} ${dim('…')}`);
      await sleep(30);
      let best = 0;
      for (let run = 0; run < 3 && !this.aborted; run++) {
        const t0 = performance.now();
        const bytes = engine.orbit_bench(i, 24);
        const mibs = bytes / 1048576 / ((performance.now() - t0) / 1000);
        best = Math.max(best, mibs);
        await sleep(0);
      }
      if (this.aborted) return;
      results.push(best);
      const max = Math.max(...results, 400);
      this.write(`\b${bar(best / max, 28)} ${bold(best.toFixed(0).padStart(4))} MiB/s\r\n`);
    }
    this.write(`\r\n  ${dim('WebAssembly, one thread. The native build is faster still; see the chart below.')}\r\n`);
    this.host.onBench?.(results);
  },

  async fuzz(args) {
    const { engine } = this.host;
    const total = Math.min(200000, Math.max(100, parseInt(args[0], 10) || 5000));
    const step = 250;
    let passed = 0;
    let bytes = 0;
    const seed = (Math.random() * 0x7fffffff) | 0;
    this.write(`  ${dim(`${total} generated streams (text, every escape sequence, garbage, resizes),`)}\r\n`);
    this.write(`  ${dim('each checked against the invariants the test suite uses. seed')} ${seed}\r\n\r\n`);
    const t0 = performance.now();
    for (let done = 0; done < total && !this.aborted; done += step) {
      const n = Math.min(step, total - done);
      passed += engine.orbit_fuzz(seed + done, n);
      bytes += engine.orbit_fuzz_bytes(seed + done, n);
      const fraction = (done + n) / total;
      this.write(`\r  ${bar(fraction, 30)} ${String(done + n).padStart(6)} / ${total}${CSI}K`);
      await sleep(0);
    }
    if (this.aborted) return;
    const secs = (performance.now() - t0) / 1000;
    const ok = passed === total;
    this.write(
      `\r\n\r\n  ${ok ? sgr(32) + '✓' : sgr(31) + '✗'} ${bold(`${passed} of ${total}`)} passed${reset}` +
        `  ${dim(`· ${(bytes / 1024).toFixed(0)} KiB of input · ${(total / secs).toFixed(0)} cases/s`)}\r\n`,
    );
    return ok ? 0 : 1;
  },

  async tour() {
    for (const step of ['colors', 'text', 'unicode', 'tui', 'reflow', 'blocks']) {
      this.write(`\r\n${accent('──')} ${bold(step)} ${accent('─'.repeat(Math.max(4, Math.min(40, this.term.cols - step.length - 8))))}\r\n\r\n`);
      await COMMANDS[step].call(this, []);
      if (!(await this.pause(700))) return;
    }
    this.write(`\r\n${dim('That was the tour. Also here:')} ${accent('bench')}${dim(',')} ${accent('fuzz')}${dim(',')} ${accent('rain')}${dim(',')} ${accent('about')}\r\n`);
  },
};

function hsl(h, s, l) {
  const k = (n) => (n + h / 30) % 12;
  const a = s * Math.min(l, 1 - l);
  const f = (n) => Math.round(255 * (l - a * Math.max(-1, Math.min(k(n) - 3, 9 - k(n), 1))));
  return [f(0), f(8), f(4)];
}
