<a href="https://loserlabs.dev/orbit"><img src="apps/orbit/assets/brand/card.webp" width="100%" alt="Orbit: a terminal, on an engine I wrote from scratch. Windows, macOS." /></a>

<p align="center">
  <img alt="Status: alpha" src="https://img.shields.io/badge/status-alpha-EC7A3A?style=flat-square&labelColor=0A0B0D">
  <a href="https://github.com/giftedloser/orbit/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/giftedloser/orbit?style=flat-square&label=release&color=EC7A3A&labelColor=0A0B0D"></a>
  <img alt="Platform: Windows | macOS" src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS-EC7A3A?style=flat-square&labelColor=0A0B0D">
  <a href="LICENSE"><img alt="License: PolyForm Shield" src="https://img.shields.io/badge/license-PolyForm%20Shield-EC7A3A?style=flat-square&labelColor=0A0B0D"></a>
  <a href="https://loserlabs.dev/orbit"><img alt="loserlabs.dev/orbit" src="https://img.shields.io/badge/site-loserlabs.dev%2Forbit-EC7A3A?style=flat-square&labelColor=0A0B0D"></a>
</p>

<p align="center">Part of Univrs, with <a href="https://github.com/giftedloser/moon">Moon</a> and <a href="https://github.com/giftedloser/reach">Reach</a>.</p>

<p align="center"><img src="apps/orbit/assets/screenshot-windows.png" alt="Orbit on Windows: two panes, a git log and a failed service check on the left, a deploy that finished in 3.4 seconds on the right"></p>

<p align="center"><img src="apps/orbit/assets/library-windows.png" alt="Orbit with its scripts library docked beside the terminal"></p>
<p align="center"><sub>Orbit on Windows, and with its library docked. Both are captures of the real app (<code>apps/orbit/scripts/demo</code>).</sub></p>

## Why Orbit

Orbit opens straight into your shell. No sidebars, no rails: just your panes, floating
as cards. Everything else (scripts, hosts, themes, settings) is one keystroke away and
gone again once you've used it. Want your scripts and hosts in view? Settings › Layout
› Library docks them beside the terminal.

**New here?** Open the command palette (⌘P / Ctrl+Shift+P) and pick **Take the Tour**:
a 50-second guided run in a tab of its own, with made-up output, so nothing of yours
is touched.

## What it does

- **Fast.** Native Rust on the GPU. Opens in a blink and stays quiet when idle.
- **Its own engine.** The terminal core is Orbit's, written from scratch and
  [checked against alacritty](#its-own-engine) with millions of generated inputs.
- **Every command is a block.** Green or red by how it ended, with its duration. Jump
  between commands, fold long output, copy just the output.
- **Beautiful by default.** Twenty-plus themes, each with its own dithered picture
  behind the text. Import any Ghostty, iTerm2 or Alacritty theme.
- **Splits that tile.** One key splits right, then down, then right: a grid.
- **Your tools, saved.** A scripts library with parameters, and hosts for SSH, Mosh,
  Telnet and serial, with passwords in the system keychain.
- **Private.** No account, no telemetry, no AI. The only network use is optional
  GitHub pull-request status.

### In detail

- **Fast.** Native Rust on [GPUI](https://www.gpui.rs) (Metal on macOS, DirectX on
  Windows) with Orbit's own [`orbit-vt`](apps/orbit/vt) engine for VT parsing.
  Output throughput is limited by the OS PTY, not the app.
- **Real terminal fidelity.** 24-bit color, bold/italic/dim, curly/dotted/double
  underlines, strikethrough, wide CJK, color emoji, mouse reporting (SGR), bracketed
  paste, alternate screen, OSC 52 clipboard, OSC color queries, synchronized updates,
  and the kitty keyboard protocol (so Neovim, Helix and fish can tell Ctrl+I from Tab
  and Esc from the start of a sequence).
- **Pixel-perfect TUIs.** Box-drawing, block, quadrant and Powerline glyphs are drawn
  as geometry, so borders in htop, lazygit, tmux and prompt themes connect at any
  font size and line height.
- **Clean by default.** Panes float as rounded cards; the focused one gets a soft
  accent glow. Prefer flush panes with hairline dividers? Set pane spacing to 0.
- **A picture behind every theme.** Thirteen scenes (an orbit, Saturn, embers, ice
  peaks, contour lines, a night sky, ripples, ink wash, radio rings, a horizon, dusk,
  aurora and smoke), each painted in its theme's colours as dither behind the text.
  Change theme and the picture follows. Pick any scene, set its strength, or turn it
  off in Settings → Themes.
- **Command blocks.** Orbit knows where every command starts and ends. A slim
  bar beside each one turns green or red with its exit status; failures and slow
  commands get an `exit 1 · 4.2s` tag. ⌘↑/⌘↓ jump between commands and ⌘⇧C copies
  a command's output (just the output); ⌘⇧↑/⌘⇧↓ jump between failed ones. While you
  read a long output, its command stays pinned at the top of the pane with its status,
  copy and run-again buttons; click it to jump back. Right-click a command to copy it,
  its output, or both as Markdown, or to run it again. Background tabs show a
  green/red dot when a command finishes, and a toast when a long one does. Works automatically with
  zsh, bash, fish and PowerShell; your dotfiles aren't touched.
- **Collapse any output.** Fold a 2,000-line build down to its command and a
  `▸ 2,041 lines · exit 1` chip with ⌘⇧L, the sticky header, or a right-click; click
  the chip to open it. ⌘⌥L folds every command at once, turning a session into a tidy
  list of what you ran and how it went. Nothing is lost: copy and search still see it.
- **Share a command as an image.** ⌘⌥C (or a right-click) copies a command and its
  output as a polished card in your theme's colours, ready to paste into a chat or a
  bug report. Made on your machine; nothing is uploaded.
- **Finished while you were away.** When a command that ran 10 seconds or more ends
  and you're in another app, you get a system notification: `cargo build failed`,
  `exit 101 after 1m 12s · orbit`. Turn it off in Settings → Terminal.
- **Picks up where you left off.** Windows, tabs, splits, folders and the last
  2,000 lines of every pane (with colours) come back on launch.
- **Drop-down terminal.** Press ⌃` anywhere, in any app, and a terminal slides down
  from the top of the screen; press it again to put it away and land back where you
  were. Its shells keep running while hidden. Change the key or height in
  `settings.toml` (`[dropdown]`).
- **Shell Studio** (Settings → Studio). Starship or Oh My Posh prompts, fzf, zoxide,
  Atuin, zsh autosuggestions and syntax highlighting, eza, bat, ripgrep, fd, btop,
  lazygit. Each shows whether it's installed, installs with one click in a visible
  tab (Homebrew / winget), and switches on for Orbit's shells with the exact line
  it adds shown. Your dotfiles are never edited: Orbit loads your own startup files
  first, then a generated file it owns.
- **herdr panel.** If you run [herdr](https://herdr.dev) for coding agents, the "h" in
  the title bar glows while its server runs. Click it for a panel with Open / Start /
  Stop / Update / Reload, live agent states (working · blocked · done · idle) and
  sessions; click an agent or session to attach in a tab. Hide the button in
  Settings → Appearance.
- **Saved host passwords** live in the macOS Keychain (Windows Credential Manager),
  never in Orbit's files, and are typed for you at the password prompt (and the
  username at `login:` for Telnet/serial). If a saved password is refused, Orbit
  stops and tells you instead of retrying.
- **Smooth scrolling and cursor.** Trackpad scrolling moves the grid by the pixel, and
  the cursor eases into each new cell as you type. Scrolled back while output keeps
  coming? A "New output" pill takes you down. The scrollbar marks failed commands and
  search matches.
- **Dialogs that show their work.** Running a script previews exactly what will be
  sent, with your values highlighted and anything missing marked. Multi-line paste
  flags risky lines (`rm -rf`, `sudo`, `curl | sh`, `reload`, …). The host editor
  shows the exact command it will run.
- **Right-click menus that know what you clicked.** On a command, the menu names it
  and how it went, then offers its output, the command, both as Markdown, or Run
  Again. On a file path: Open, Reveal in Finder, Copy Full Path; on an address or a
  commit hash: Copy (and Show Commit). Plus Find for a selection, links, splits, and
  menus for tabs (copy path, reveal, close to the right) and scripts and hosts. Type
  a letter to jump; ⌃-click works too.
- **Tabs and splits.** Tabs along the top, or in a column on the left or right. Split right/down,
  drag dividers (double-click to equalize), zoom a pane, move focus by direction. Split
  panes get a slim numbered header (state dot, folder or host, quick actions). New tabs
  open in the current folder.
- **Tab titles that say what's there.** An idle shell shows its folder and git branch;
  a running command shows itself, condensed (`RUST_LOG=debug cargo run --release` →
  `cargo run`, `ssh -p 2222 deploy@edge-1` → `ssh edge-1`), with a small dot-matrix
  loader while it prints. Same-named folders tell themselves apart (`api/src`,
  `web/src`). Hover a tab for the full command, how long it has run, the path and branch.
- **Smart output highlighting.** Plain output is coloured by meaning: up/established,
  down/failed, admin-down/warnings, IP and MAC addresses, durations and percentages,
  dimmed timestamps. Never overrides a program's own colours or full-screen apps.
- **Broadcast input.** Type into every pane of a tab at once; the banner names each
  target pane and every pane is outlined.
- **Scripts library.** Save commands with parameters (`{{host}}`, `{{count:5}}`,
  secret `{{!token}}`), organize in folders, run from the library, floating or docked (⌘⇧S: type to
  filter, ↑↓, ↵) or the palette, live preview, "ask first" for destructive scripts.
  Ships with a useful starter set.
- **Hosts.** SSH, Mosh, Telnet, serial and arbitrary commands. Uses your system's own
  clients, so keys, agent, ProxyJump and `~/.ssh/config` all just work (and hosts from
  `~/.ssh/config` show up automatically). "Run after connecting" for things like
  `terminal length 0`.
- **Command palette.** One fuzzy search across commands, scripts, hosts, themes and the
  folders you've recently worked in (opens a new tab there). Type `user@host:port` to
  connect.
- **Themes.** Eleven Orbit originals (incl. *Orbit*, *Orbit Light* and *Copper*) plus community
  favourites: Catppuccin Mocha/Latte, Tokyo Night, Gruvbox, Nord, Dracula, Rosé Pine,
  Solarized, One Dark, Kanagawa, Everforest. Drop in any **Ghostty, Alacritty or
  iTerm2** color scheme (e.g. the ~400 in iTerm2-Color-Schemes) and the whole window
  restyles from its palette.
- **Customize everything.** Settings → Themes, Text, Layout (with a live miniature of
  the window: tab position, pane spacing and headers, every title-bar button), Terminal,
  Drop-down, Shell (incl. environment variables), Studio and Keys (filterable,
  rebindable). Everything saves instantly to plain TOML and reloads live when you edit
  the file. About → Copy diagnostics for bug reports.
- **Hints.** ⌘J labels every link, file path, IP/MAC address and git hash on screen
  with a letter or two. Type it to open the link or copy the rest; hold Shift to type
  it at the prompt instead. Paths are only labelled if they exist.
  Inside a GitHub repository, `#123` and commit hashes open on GitHub.
- **The Orbit cursor.** Settings → Text → Cursor → Orbit: a block with the orbit cut
  through it, blinking to the orbit alone. Over a letter it's a plain block, so the
  letter stays readable.
- **Its own code point.** `printf '\U10C0DE '` prints the mark, Saturn, from any
  program, with no font to install. It spans two cells, so follow it with a space. Put it
  in your prompt.
- **Overview.** ⌘⇧\\ shrinks the window into a live miniature of every tab, splits
  included. Arrow to one, or press its number, and it grows back.
- **Scrollback map.** Rest the pointer on a pane's right edge for a picture of its whole
  history, failed commands marked in red. Drag it to scrub. Settings → Terminal turns
  it off.
- **Program progress.** A hairline along the pane, and a bar on its tab, follow anything
  that reports OSC 9;4. `cargo build` does out of the box. Slow commands end with a
  sweep: green if they passed, red if they didn't.
- **Git and paths.** The status bar has a clickable breadcrumb (cd, reveal, copy, jump
  into subfolders) and a chip with the branch, ahead/behind and changed files. With the
  `gh` CLI signed in it also shows the branch's pull request and checks; that's the one
  thing here that uses the network, once a minute, and Settings → Terminal turns it off.
  Right-click a printed path to open it on GitHub at its line.
- **`orbit`.** The everyday system commands, restyled and available in every Orbit
  shell (`duit`, its old name, still works). `orbit ip`, `dns`, `ping`, `trace`, `ports`, and on Windows `repair` (DISM and
  sfc, with progress on the pane). They run the system's own tools and redraw the
  results, with dot-matrix graphs in your theme's colours. Piped output is plain text.
- **`orbit snap`.** `orbit snap -- cargo test` runs a command on a real
  pseudoterminal, puts its output through Orbit's engine, and saves the result as
  an SVG: a picture of the terminal with text you can still select and search, made
  without a window or a screenshot tool. `--cols`, `--out`, `--title`, `--timeout`.

  <img src="apps/orbit/assets/snap-example.svg" width="640" alt="An SVG made by orbit snap: the output of cargo test, 21 tests passing, exit 0">
- **Find in scrollback** with smart-case matching and match navigation.
- **Safety.** Multi-line paste confirmation, confirm before closing running programs.
- **Links.** ⌘-click (Ctrl-click on Windows) opens URLs, including OSC 8 hyperlinks
  from tools like `ls --hyperlink`, `gcc`, `delta` and `gh`.
- **Default-terminal friendly (macOS).** Handles `ssh://` and `telnet://` links, and
  opens folders and shell scripts from Finder.

Typography: Geist Mono for the terminal, Geist for the interface and **Geist Serif**
(Vercel, Oct 2026) for headings, all bundled.

### Getting around

| | macOS | Windows |
|---|---|---|
| Command palette (everything) | ⌘P | Ctrl+Shift+P |
| Menu (☰) | ⌘⇧M | Ctrl+Shift+M |
| New tab | ⌘T | Ctrl+Shift+T |
| Split (builds a grid) | ⌘D | Ctrl+Shift+D |
| Previous / next command | ⌘↑ / ⌘↓ | Ctrl+Shift+↑ / ↓ |
| Run the last command again | ⌘R | Ctrl+Shift+R |
| Scripts / Hosts | ⌘⇧S / ⌘⇧H | Ctrl+Shift+S / Ctrl+Shift+H |
| Themes / Settings | ⌘⇧, / ⌘, | Ctrl+Shift+, / Ctrl+, |

The main ones are [below](#every-shortcut). Settings → Keys lists every one and changes any of them.

### Every shortcut

| Action | macOS | Windows |
|---|---|---|
| Command palette | ⌘P / ⌘⇧P | Ctrl+Shift+P |
| New tab (same folder) | ⌘T | Ctrl+Shift+T |
| Split (right, then down, then right… a grid) | ⌘D | Ctrl+Shift+D |
| Split right / down | ⌘⌥D / ⌘⇧D | Ctrl+Alt+Shift+D / Ctrl+Alt+D |
| Move focus | ⌘⌥←↑→↓ | Alt+←↑→↓ |
| Resize pane | ⌘⌃←↑→↓ | Alt+Shift+←↑→↓ |
| Zoom pane | ⌘⇧↵ | Ctrl+Shift+Enter |
| Close pane / tab | ⌘W / ⌘⇧W | Ctrl+Alt+W / Ctrl+Shift+W |
| Switch tab | ⌘1…⌘9, ⌃Tab | Alt+1…9, Ctrl+Tab |
| Rename tab | ⌘⇧R | Ctrl+Alt+Shift+R |
| Scripts / Hosts library | ⌘⇧S / ⌘⇧H (Tab switches) | Ctrl+Shift+S / Ctrl+Shift+H |
| New script | ⌘⌥S | Ctrl+Alt+S |
| Connect to host | ⌘⇧O | Ctrl+Shift+O |
| Broadcast input | ⌘⇧B | Ctrl+Alt+B |
| Find | ⌘F, ⌘G / ⌘⇧G | Ctrl+Shift+F, F3 / Shift+F3 |
| Hints (pick a link, path, address, hash, `#123`) | ⌘J | Ctrl+Shift+J |
| Overview (all tabs) | ⌘⇧\\ | Ctrl+Shift+\\ |
| Drop-down terminal (global) | ⌃` | Ctrl+` |
| Previous / next command | ⌘↑ / ⌘↓ | Ctrl+Shift+↑ / ↓ |
| Run the last command again | ⌘R | Ctrl+Shift+R |
| Previous / next failed command | ⌘⇧↑ / ⌘⇧↓ | Ctrl+Alt+Shift+↑ / ↓ |
| Collapse output: one / all | ⌘⇧L / ⌘⌥L | Ctrl+Shift+L / Ctrl+Alt+L |
| Copy command output | ⌘⇧C | Ctrl+Shift+Y |
| Copy command as image | ⌘⌥C | Ctrl+Alt+C |
| Clear scrollback | ⌘K | Ctrl+Shift+K |
| Font size | ⌘= / ⌘- / ⌘0 | Ctrl+= / Ctrl+- / Ctrl+0 |
| Themes / Settings | ⌘⇧, / ⌘, | Ctrl+Shift+, / Ctrl+, |

Every shortcut can be changed in **Settings → Keys** (click, press the new keys) or in
`settings.toml`:

```toml
[keybindings]
split_right = "cmd-shift-right"
command_palette = "cmd-k, cmd-shift-p"   # several bindings
clear_scrollback = ""                     # remove a binding
```

### Configuration

Everything lives in `~/.config/orbit/` (macOS) or `%APPDATA%\Orbit\` (Windows):

| File | What |
|---|---|
| `settings.toml` | Appearance, terminal, shell, keybindings. Edits apply live. |
| `scripts.toml` | Your scripts library. |
| `hosts.toml` | Saved hosts. |
| `themes/*.toml` | Custom themes. **Palette → Export Current Theme** writes an editable copy. |
| `session.json` | Your last session (written by Orbit; turn off in Settings → Terminal). |

#### Shell integration

Orbit loads small prompt hooks (OSC 133 marks) into the shells it starts: zsh via
`ZDOTDIR`, bash via `PROMPT_COMMAND`, fish via `XDG_DATA_DIRS`, PowerShell via a
startup command. Your own startup files still run first and unchanged. The hooks
live in `apps/orbit/app/shell/`. Exit status needs bash 4.4+ (macOS's bundled bash
3.2 gets blocks without status). Turn it off in **Settings → Terminal**.

#### Script parameters

```
ping -c {{count:5}} {{host}}         # value with default, required value
export API_TOKEN={{!token}}          # masked in Orbit; your shell may save the command
docker ps --format '{{.Names}}'      # not a parameter name, passed through as-is
```

Multi-line scripts run line by line. Turn off **Run immediately** to place the text at
the prompt for review instead. When broadcast is on, a script runs in every pane.

## Themes

Each theme has its own scene, painted in its colours and printed as ordered dither
behind the text: a ringed planet for Orbit, an engraved orrery for Paper, star
trails over an observatory for Midnight, a solar flare for Ember, an icy moon's
plumes for Glacier, a pulsar for Signal and more.

<table>
  <tr>
    <td><img src="apps/orbit/assets/themes/orbit-light.jpg" alt="Orbit Light"></td>
    <td><img src="apps/orbit/assets/themes/paper.jpg" alt="Paper"></td>
  </tr>
  <tr>
    <td align="center"><sub>Orbit Light</sub></td>
    <td align="center"><sub>Paper</sub></td>
  </tr>
  <tr>
    <td><img src="apps/orbit/assets/themes/midnight.jpg" alt="Midnight"></td>
    <td><img src="apps/orbit/assets/themes/ember.jpg" alt="Ember"></td>
  </tr>
  <tr>
    <td align="center"><sub>Midnight</sub></td>
    <td align="center"><sub>Ember</sub></td>
  </tr>
  <tr>
    <td><img src="apps/orbit/assets/themes/glacier.jpg" alt="Glacier"></td>
    <td><img src="apps/orbit/assets/themes/signal.jpg" alt="Signal"></td>
  </tr>
  <tr>
    <td align="center"><sub>Glacier</sub></td>
    <td align="center"><sub>Signal</sub></td>
  </tr>
</table>

## Install

Installers are on the [Releases page](https://github.com/giftedloser/orbit/releases),
or you can build them yourself (see [Building installers](CONTRIBUTING.md#building-installers)).
What they do:

- **macOS** (Apple silicon): `Orbit-<version>-macos.dmg`. Open it and drag Orbit
  into Applications. The build isn't notarized yet, so the first launch needs
  right-click → Open (or System Settings → Privacy & Security → Open Anyway).
- **Windows** (x64): `Orbit-<version>-windows-x64-setup.exe`. Installs for your user
  without an admin prompt (or for all users, if you choose that on the first page).
  It adds a Start menu entry and **Open in Orbit** to the folder right-click menu.
  Optional extras: add `orbit` to PATH, a desktop shortcut, and handling `ssh://` and
  `telnet://` links. Updates install over the top; uninstall from Settings → Apps.
  The installer isn't code-signed yet, so SmartScreen asks once (More info → Run
  anyway).

`orbit <folder>` opens a tab in that folder (`orbit .` for the current one).

## Build from source

Requires a current stable Rust toolchain.

**macOS:** Xcode with the Metal toolchain (`xcodebuild -downloadComponent MetalToolchain`).

```sh
cargo run --release -p orbit     # run it
apps/orbit/scripts/bundle-macos.sh            # → dist/Orbit.app
apps/orbit/scripts/bundle-macos.sh --install  # also copies to /Applications
```

To make Orbit handle `ssh://` links by default on macOS, pick it as the handler
(e.g. with [`duti`](https://github.com/moretension/duti):
`duti -s dev.loserlabs.Orbit ssh`).

**Windows:** the Windows SDK, for `fxc.exe`, which GPUI uses to precompile shaders.

```powershell
cargo build --release -p orbit -p orbit-cli   # → target\release\orbit-app.exe, orbit.exe
```

PowerShell 7 is used when installed, otherwise Windows PowerShell. On Windows,
shortcuts use Ctrl+Shift (Ctrl+C copies when text is selected, Ctrl+V pastes) so plain
Ctrl keys still reach the shell.

```
apps/orbit/vt        orbit-vt, the terminal engine: parser, grid, reflow, selection, search
apps/orbit/pty       orbit-pty, starts programs on a pseudoterminal (ConPTY, openpty)
apps/orbit/app       orbit, the app: renderer, workspace, UI
apps/orbit/cli       orbit-cli, the orbit command: parses system tools, redraws their output
apps/orbit/web       orbit-web, the engine as WebAssembly
apps/orbit/site      the browser playground
apps/orbit/assets    app icon, wordmark and screenshots
apps/orbit/packaging Windows installer and macOS disk image
apps/orbit/scripts   bundling, screenshots and the demo video
kit/core             univrs-core: settings, themes, scripts, hosts, fuzzy matching (no UI)
kit/ui               univrs-ui: palette, controls, icons, menus and backdrops
kit/assets           bundled fonts and icons
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for checks, dev tools and releasing, and
[SECURITY.md](SECURITY.md) to report a vulnerability privately.

## Under the hood

### Its own engine

Orbit's terminal engine is its own, top to bottom, in three small crates with almost
no dependencies:

| | |
|---|---|
| [`orbit-vt`](apps/orbit/vt) | The engine: parser, grid, scrollback, reflow, selection, search. No dependencies at all. |
| [`orbit-pty`](apps/orbit/pty) | Starts the shell on a pseudoterminal: ConPTY on Windows, `openpty` on Unix. |
| [`orbit-web`](apps/orbit/web) | The engine as a 151 KiB WebAssembly module, for the [browser playground](apps/orbit/site). |

**Checked, not hoped.** `orbit-vt` and `alacritty_terminal` are fed the same generated
byte streams (text, every escape sequence, garbage) and must end on identical
screens, cell for cell. That surfaced
[a dozen places where the two differ](apps/orbit/vt/README.md#where-the-two-engines-differ),
and `orbit-vt` reproduces
them only in the compatibility mode the comparison runs in.
The mode Orbit ships is fuzzed separately, against invariants, with resizes mixed in.

**Faster.** On the same bytes `orbit-vt` parses 1.4 to 3.5 times as fast as the engine
it replaced, in cells a third smaller. [Numbers and how to reproduce them.](apps/orbit/vt/README.md#how-fast-it-is)

**Try it in a browser.** `apps/orbit/scripts/site.sh --serve` builds the playground: the same
engine, running in a tab, with a shell to poke at it, a live reflow demo, and the
fuzzer running on your machine.

## Security

Orbit was audited and hardened in November 2026. A terminal shows output from anything you run, so Orbit treats that output as untrusted:

1. Command blocks, Run again and Copy command only trust shell marks signed with a random per-session key. Program output can't fake a command for you to rerun.
2. In bracketed paste mode, pasted text has ESC and CSI characters removed, so a paste can't end the paste early and run commands.
3. `file://` links reveal the file in Finder or Explorer instead of opening it, and every link shows its real target on hover.
4. Hosts and users that start with `-` are refused, so a link can't pass flags to ssh, mosh or telnet.
5. Saved passwords are typed only at the exact `user@host` prompt for that connection, and autotype stops at the first shell prompt.
6. Programs can't read your clipboard, and Orbit shows a notice when one writes to it.
7. Session and host files are readable only by you on macOS.

Dependencies are audited weekly. Report a vulnerability privately through **Security → Report a vulnerability**.

## Roadmap

1. History, fuzzy search and folder jumping built into Orbit, with no outside tools
2. A prompt editor with a glyph picker
3. Shell Studio becomes Extensions: built-in features first, then a short hand-picked list of third-party tools installed through Homebrew or winget
4. Onboarding that detects your existing setup, with a "Try it out" mode that backs up your profile and a one-click rollback
5. Working with Moon and Reach when they're installed, such as sending a session log to Moon

## License

Orbit is licensed under the [PolyForm Shield License 1.0.0](LICENSE).
You can use it, change it and share it for any purpose, at home or at work,
except to offer a product that competes with Orbit or with anything else built on
it. Anyone you share it with must get the license and its Required Notice line
along with it. It comes with no warranty.

Geist, Geist Mono and Geist Serif by Vercel ([SIL Open Font License](kit/assets/fonts/OFL.txt)).
Icons from [Phosphor](https://phosphoricons.com) ([MIT](kit/assets/icons/LICENSE-phosphor)).
[`alacritty_terminal`](https://github.com/alacritty/alacritty) (Apache-2.0) is the
oracle `orbit-vt` is tested against, and the idea of a fair lock between the PTY
reader and the renderer comes from it. UI framework: [GPUI](https://www.gpui.rs) by
Zed Industries.
