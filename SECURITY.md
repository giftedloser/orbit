# Security

**Please don't open a public issue for a vulnerability.** Report it privately
through GitHub: **Security → Report a vulnerability** on this repository. You'll
get a reply within a few days, and credit if you'd like it.

Where things live, for context:

- Saved host passwords are in the macOS Keychain or Windows Credential Manager,
  never in Orbit's files.
- Settings, scripts and hosts are plain TOML in `~/.config/orbit` or
  `%APPDATA%\Orbit`.
- `session.json` in the same folder keeps recent scrollback from every pane so a
  session can be restored. It can hold anything that was on screen; Settings →
  Terminal turns session restore off.
- The only network use is the optional GitHub pull-request status (through your own
  `gh` CLI), which Settings → Terminal turns off.

Only the latest version gets fixes.
