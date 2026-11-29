# Orbit command blocks for fish (OSC 133 marks).
status is-interactive; or exit
set -q _orbit_hooked; and exit
set -g _orbit_hooked 1
set -q ORBIT_BIN_DIR; and set -gx PATH $PATH $ORBIT_BIN_DIR
# `duit` was this command's name before the rename.
type -q duit; or alias duit orbit

function _orbit_preexec --on-event fish_preexec
    printf '\e]133;C\a'
end

function _orbit_postexec --on-event fish_postexec
    printf '\e]133;D;%s\a' $status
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
        printf '\e]133;A\a'
        _orbit_orig_prompt
        printf '\e]133;B\a'
    end
end
