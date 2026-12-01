# Orbit command blocks for bash (OSC 133 marks). Orbit starts bash with
# PROMPT_COMMAND set to source this file once; it then replaces itself.
_orbit_boot=' . "$ORBIT_SHELL_INTEGRATION_DIR/orbit.bash"'
PROMPT_COMMAND="${PROMPT_COMMAND//"$_orbit_boot"/}"
PROMPT_COMMAND="${PROMPT_COMMAND#; }"
unset _orbit_boot

if [[ -z "$_ORBIT_HOOKED" && $- == *i* ]]; then
  _ORBIT_HOOKED=1
  # This session's secret: Orbit ignores marks that don't carry it, so
  # output can't fake a command block. Kept out of the environment of what
  # you run.
  _orbit_k="${ORBIT_NONCE:+;nonce=$ORBIT_NONCE}"
  unset ORBIT_NONCE
  [[ -n "$ORBIT_BIN_DIR" ]] && PATH="$PATH:$ORBIT_BIN_DIR"
  # `duit` was this command's name before the rename.
  type duit >/dev/null 2>&1 || alias duit=orbit
  # Shell Studio tools first, so our hooks wrap around theirs.
  [[ -r "$ORBIT_SHELL_INTEGRATION_DIR/studio.bash" ]] && . "$ORBIT_SHELL_INTEGRATION_DIR/studio.bash"
  _orbit_status() {
    local s=$?
    printf '\e]133;D%s;%s\a' "$_orbit_k" "$s"
    # On Windows (Git Bash) Orbit can't see the shell's folder; say it.
    case "$OSTYPE" in msys* | cygwin*) printf '\e]133;P%s;cwd=%s\a' "$_orbit_k" "$(pwd -W 2>/dev/null || pwd)" ;; esac
  }
  _orbit_wrap() {
    if [[ "$PS1" != *'133;A'* ]]; then
      PS1='\[\e]133;A'"$_orbit_k"'\a\]'"$PS1"'\[\e]133;B'"$_orbit_k"'\a\]'
    fi
  }
  # bash 4.4+ prints PS0 as a command starts; older bash gets blocks
  # without exit status.
  if (( BASH_VERSINFO[0] > 4 || (BASH_VERSINFO[0] == 4 && BASH_VERSINFO[1] >= 4) )); then
    PS0='\e]133;C'"$_orbit_k"'\a'"$PS0"
  fi
  PROMPT_COMMAND="_orbit_status${PROMPT_COMMAND:+; $PROMPT_COMMAND}; _orbit_wrap"
  # We're running inside the first prompt's PROMPT_COMMAND: wrap it now too.
  _orbit_wrap
fi
