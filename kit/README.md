# Univrs kit

The code and assets Orbit, Moon and Reach share. Everything here is built into each
app; nothing is shared while the apps run.

| Folder | Crate | Holds |
| --- | --- | --- |
| `core` | `univrs-core` | Themes and colours, theme import (Ghostty, iTerm2, Alacritty), fuzzy matching, and Orbit's settings, scripts and hosts. No UI. |
| `ui` | `univrs-ui` | The palette, controls, icons, text input, menus, dialogs, loaders and the dithered backdrops. |
| `assets/fonts` | | Geist, Geist Mono and Geist Serif ([SIL Open Font License](assets/fonts/OFL.txt)). |
| `assets/icons` | | Phosphor icons ([MIT](assets/icons/LICENSE-phosphor)) and the family's own marks. |

Each app passes its own themes folder to `ThemeRegistry::load_from`, so a theme
imported in one app stays in that app.

A change here reaches every app, so run the full workspace checks
(`scripts/check.sh`) before merging.
