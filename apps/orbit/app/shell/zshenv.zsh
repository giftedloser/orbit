# Orbit shell integration (zsh). Orbit points ZDOTDIR here and keeps it
# here through startup, so Orbit's .zshrc runs after yours. Each stage
# loads your own file at top level with ZDOTDIR set back to your directory,
# so your startup files behave exactly as usual.
typeset -g ORBIT_USER_ZDOTDIR="${ORBIT_ZDOTDIR:-$HOME}"
typeset -g _orbit_had_zdotdir="${ORBIT_ZDOTDIR+1}"
unset ORBIT_ZDOTDIR
typeset -g _orbit_ours="$ZDOTDIR"
if [[ -r "$ORBIT_USER_ZDOTDIR/.zshenv" ]]; then
  ZDOTDIR="$ORBIT_USER_ZDOTDIR"
  source "$ORBIT_USER_ZDOTDIR/.zshenv"
  # Your .zshenv may move ZDOTDIR; follow it for the remaining files.
  [[ "$ZDOTDIR" != "$ORBIT_USER_ZDOTDIR" ]] && { ORBIT_USER_ZDOTDIR="$ZDOTDIR"; _orbit_had_zdotdir=1; }
fi
ZDOTDIR="$_orbit_ours"
if [[ -o interactive && -n "$ORBIT_SHELL_INTEGRATION_DIR" ]]; then
  source "$ORBIT_SHELL_INTEGRATION_DIR/orbit.zsh"
fi
