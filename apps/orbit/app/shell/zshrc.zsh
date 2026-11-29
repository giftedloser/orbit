# Orbit: load your .zshrc, then Shell Studio tools (after your config, so a
# prompt you picked in Studio wins), then hand ZDOTDIR back.
if [[ -r "$ORBIT_USER_ZDOTDIR/.zshrc" ]]; then
  ZDOTDIR="$ORBIT_USER_ZDOTDIR"
  source "$ORBIT_USER_ZDOTDIR/.zshrc"
  ZDOTDIR="$_orbit_ours"
fi
if [[ -n "$ORBIT_SHELL_INTEGRATION_DIR" && -r "$ORBIT_SHELL_INTEGRATION_DIR/studio.zsh" ]]; then
  source "$ORBIT_SHELL_INTEGRATION_DIR/studio.zsh"
fi
if [[ ! -o login ]]; then
  if [[ -n "$_orbit_had_zdotdir" ]]; then ZDOTDIR="$ORBIT_USER_ZDOTDIR"; else unset ZDOTDIR; fi
fi
