# Changelog

## 0.5.0 (2026-12-31)

### New

- New dithered backgrounds for every theme, each with a picture of its own. The earlier ones are still in Settings.
- New icons, drawn from the new backgrounds and clear at every size.
- One background spans the whole window, behind every pane, and Orbit's own can move: ice in the rings catches the sun. Motion is a setting, and only the window in front animates.
- Follow Windows switches between the light and dark themes you choose.
- A typeface setting for headings, and an accent picker with matched swatches.

### Better

- Dragging a selection past the top or bottom keeps scrolling, and the selected command block is highlighted.
- Settings, menus, tabs and frame spacing are the same across the family of apps.
- Text fields select, cut and scroll like the rest of Windows.
- Labels stay readable on any accent you pick.
- Large lists filter faster.

### macOS

This release is for Windows only. On a Mac, use [Orbit 0.4.0](https://github.com/giftedloser/orbit/releases/tag/v0.4.0).

## 0.4.2 (2026-12-11)

- An icon that's on takes the theme's accent, with no shaded box behind it.
- A menu button (☰) at the right end of the title bar holds everything Orbit does, with shortcuts beside it. Ctrl+Shift+M opens it from the keyboard (⌘⇧M on a Mac); F10 and Alt still go to the programs you run.
- Right-click the title bar or any of its buttons to choose which ones show. The menu and Settings buttons are never both hidden.

## 0.4.1 (2026-12-10)

### Changed

- Keys match the rest of Univrs. On Windows, Ctrl+Shift+W closes the tab, as Ctrl+W does in Moon, and Ctrl+Alt+W closes a pane. Rename tab moves to Ctrl+Alt+Shift+R, since Reach takes Ctrl+Alt+R from any app. A key you set yourself stays as you set it.
- Security: updated serde_json for RUSTSEC-2026-0650.

## 0.4.0 (2026-11-30)

### Security

Orbit was audited and hardened. A terminal shows output from anything you run, so Orbit now treats that output as untrusted.

- Shell marks (OSC 133) count only when signed with a random per-session key, so program output can't fake a command for Run again or Copy command.
- In bracketed paste mode, pasted text has ESC and the C1 CSI character removed before it reaches the shell, so a paste can't end the paste early and run commands.
- `file://` links reveal the file in Explorer or Finder instead of opening it, and every link (OSC 8 included) shows its real target on hover.
- Hosts and users that start with `-` are refused, and `--` goes before ssh and mosh destinations, so a link can't pass flags to ssh, mosh or telnet.
- A saved password is typed only at the prompt naming that connection's exact `user@host` (OpenSSH's keyboard-interactive prompt included), only once, and never after the first shell prompt.
- Orbit shows a notice when a program writes to the clipboard through OSC 52. Programs still can't read it.
- On macOS, `session.json`, `hosts.toml` and the shell integration files are readable only by you, and an existing `session.json` is tightened as soon as Orbit reads it.
- Dependencies updated, clearing the `url` advisory (RUSTSEC-2026-0592). Dependencies are now audited weekly.

### License

- Orbit is now under the [PolyForm Shield License 1.0.0](LICENSE), replacing all rights reserved.
- The installer and Orbit.app include `LICENSE.txt` and `THIRD-PARTY-NOTICES.txt`, which lists every open source component Orbit ships with and its license, plus the Geist (OFL) and Phosphor (MIT) licenses.
- The installer's publisher is Marshall Jarvis (giftedloser).
