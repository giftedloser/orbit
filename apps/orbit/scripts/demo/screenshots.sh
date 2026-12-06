#!/bin/bash
# Takes the theme screenshots from the real app (macOS), in the demo home:
#   apps/orbit/scripts/demo/screenshots.sh <work-dir>
# → apps/orbit/assets/themes/*.jpg. Needs a release
# build (cargo build --release -p orbit -p orbit-cli) and an unlocked screen:
# the window is captured as it is drawn.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../../../.." && pwd)"
[ $# -ge 1 ] || { echo "usage: $0 <work-dir>" >&2; exit 1; }
mkdir -p "$1"
W="$(cd "$1" && pwd)"
H="$W/home"
APP="${CARGO_TARGET_DIR:-$REPO/target}/release/orbit-app"
[ -x "$APP" ] || { echo "no release build at $APP" >&2; exit 1; }
mkdir -p "$REPO/apps/orbit/assets/themes"

# One shot: a theme, the demo steps (joined with @@), and where it goes.
shot() {
  local theme="$1" steps="$2" out="$3"
  . "$HERE/home.sh"
  printf '[appearance]\ntheme = "%s"\nterminal_font_size = 14.0\nui_font_size = 12.5\n' "$theme" \
    > "$H/.config/orbit/settings.toml"
  rm -f "$W/shot.png"
  (cd "$H/src/orbit" && ZDOTDIR="$H" HOME="$H" ORBIT_WINDOW_SIZE=1440x810 ORBIT_FLOAT=1 \
    ORBIT_DEMO="$steps" ORBIT_SNAPSHOT="$W/shot.png" "$APP" >/dev/null 2>&1)
  [ -s "$W/shot.png" ] || { echo "no capture for $theme" >&2; exit 1; }
  case "$out" in
    *.jpg) sips -s format jpeg -s formatOptions 88 -Z 1440 "$W/shot.png" --out "$out" >/dev/null ;;
    *) sips -Z 1440 "$W/shot.png" --out "$out" >/dev/null ;;
  esac
  echo "wrote ${out#"$REPO"/}"
}

WORK='wait:1200@@type:git log --oneline -4\n@@wait:900@@type:./scripts/check.sh\n@@wait:1600'

for t in "Orbit Light" "Paper" "Midnight" "Ember" "Glacier" "Signal"; do
  f=$(echo "$t" | tr 'A-Z ' 'a-z-')
  shot "$t" "$WORK" "$REPO/apps/orbit/assets/themes/$f.jpg"
done
