# Orbit command blocks for zsh (OSC 133 marks).
[[ -n "$_ORBIT_HOOKED" ]] && return
typeset -g _ORBIT_HOOKED=1
[[ -n "$ORBIT_BIN_DIR" ]] && path+=("$ORBIT_BIN_DIR")
# `duit` was this command's name before the rename.
(( $+aliases[duit] || $+functions[duit] )) || alias duit=orbit

# This session's secret: Orbit ignores marks that don't carry it, so output
# can't fake a command block. Kept out of the environment of what you run.
typeset -g _orbit_k="${ORBIT_NONCE:+;nonce=$ORBIT_NONCE}"
unset ORBIT_NONCE

# First precmd hook: report how the command ended (needs the untouched $?).
_orbit_precmd_first() {
  local s=$?
  printf '\e]133;D%s;%s\a' "$_orbit_k" "$s"
}

# Last precmd hook: wrap the prompt. Themes often rebuild PS1 in their own
# precmd, so this re-checks every time and keeps itself last.
_orbit_precmd_last() {
  if [[ "$PS1" != *$'\e]133;A'* ]]; then
    PS1=$'%{\e]133;A'"$_orbit_k"$'\a%}'"$PS1"$'%{\e]133;B'"$_orbit_k"$'\a%}'
  fi
  precmd_functions=(_orbit_precmd_first ${precmd_functions:#_orbit_precmd_(first|last)} _orbit_precmd_last)
}

_orbit_preexec() {
  printf '\e]133;C%s\a' "$_orbit_k"
}

autoload -Uz add-zsh-hook
add-zsh-hook precmd _orbit_precmd_last
add-zsh-hook preexec _orbit_preexec
precmd_functions=(_orbit_precmd_first ${precmd_functions:#_orbit_precmd_first})
