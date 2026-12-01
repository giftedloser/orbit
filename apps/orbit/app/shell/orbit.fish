# Orbit command blocks for fish (OSC 133 marks).
status is-interactive; or exit
set -q _orbit_hooked; and exit
set -g _orbit_hooked 1
# This session's secret: Orbit ignores marks that don't carry it, so output
# can't fake a command block. Kept out of the environment of what you run.
set -g _orbit_k ""
set -q ORBIT_NONCE; and test -n "$ORBIT_NONCE"; and set -g _orbit_k ";nonce=$ORBIT_NONCE"
set -e ORBIT_NONCE
set -q ORBIT_BIN_DIR; and set -gx PATH $PATH $ORBIT_BIN_DIR
# `duit` was this command's name before the rename.
type -q duit; or alias duit orbit

function _orbit_preexec --on-event fish_preexec
    printf '\e]133;C%s\a' "$_orbit_k"
end

function _orbit_postexec --on-event fish_postexec
    set -l s $status
    printf '\e]133;D%s;%s\a' "$_orbit_k" $s
end

# Wrap the prompt once your config has defined it.
function _orbit_wrap_prompt --on-event fish_prompt
    functions -e _orbit_wrap_prompt
    # Shell Studio tools load after your config.fish, before we wrap.
    if test -r "$ORBIT_SHELL_INTEGRATION_DIR/studio.fish"
        source "$ORBIT_SHELL_INTEGRATION_DIR/studio.fish"
    end
    functions -q fish_prompt; or return
    functions -c fish_prompt _orbit_orig_prompt
    function fish_prompt
        printf '\e]133;A%s\a' "$_orbit_k"
        _orbit_orig_prompt
        printf '\e]133;B%s\a' "$_orbit_k"
    end
end
