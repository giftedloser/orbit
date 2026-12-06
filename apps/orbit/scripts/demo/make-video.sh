#!/bin/bash
# Records the demo video from the real app (macOS):
#   apps/orbit/scripts/demo/make-video.sh <work-dir> [--skip-record]
# → <work-dir>/Orbit-demo.mp4 (with soundtrack) and Orbit-demo-silent.mp4.
# Needs ffmpeg, Swift (Xcode) and python3. See apps/orbit/scripts/demo/README.md.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../../../.." && pwd)"
[ $# -ge 1 ] || { echo "usage: $0 <work-dir> [--skip-record]" >&2; exit 1; }
mkdir -p "$1"
W="$(cd "$1" && pwd)"
H="$W/home"

if [ "${2:-}" != "--skip-record" ]; then
  # --- A tidy demo home: prompt, hosts and a small project to type in. -----
  . "$HERE/home.sh"

  # --- Build with the recording patch for gpui (keeps drawing while the ----
  # window is covered, e.g. by the screensaver). Cargo.lock is restored.
  GPUI_VER=$(grep -m1 '^gpui = ' "$REPO/Cargo.toml" | cut -d'"' -f2)
  if [ ! -d "$W/gpui-rec" ]; then
    SRC=$(ls -d "$HOME"/.cargo/registry/src/*/"gpui-$GPUI_VER" | head -1)
    cp -R "$SRC" "$W/gpui-rec"
    (cd "$W/gpui-rec" && patch -p1 -s < "$HERE/gpui-record.patch")
  fi
  cp "$REPO/Cargo.lock" "$W/Cargo.lock.bak"
  (cd "$REPO" && CARGO_TARGET_DIR="$W/target" cargo build --release -p orbit -p orbit-cli \
    --config "patch.crates-io.gpui.path=\"$W/gpui-rec\"") || BUILD_FAILED=1
  cp "$W/Cargo.lock.bak" "$REPO/Cargo.lock" && rm "$W/Cargo.lock.bak"
  [ -z "${BUILD_FAILED:-}" ] || exit 1

  # --- Record. ---------------------------------------------------------------
  DEMO=$(grep -v '^#' "$HERE/steps.txt" | grep -v '^$' | awk 'BEGIN{ORS="@@"}{print}')
  echo "recording (about a minute)…"
  (cd "$W" && ZDOTDIR="$H" HOME="$H" ORBIT_WINDOW_SIZE=1440x810 \
    ORBIT_RECORD="$W/demo.mov" ORBIT_DEMO="$DEMO" \
    "$W/target/release/orbit-app" 2>&1 | grep -E "^mark |record" | tee "$W/marks.txt")
  grep -q "^mark .* end$" "$W/marks.txt" || { echo "recording incomplete" >&2; exit 1; }
fi

# --- Graphics, picture, sound. ------------------------------------------------
mkdir -p "$W/gfx"
swift "$HERE/gfx.swift" "$W/gfx" "$REPO"
(cd "$W" && python3 "$HERE/compose.py")
if [ ! -x "$W/venv/bin/python" ]; then
  python3 -m venv "$W/venv"
  "$W/venv/bin/pip" install -q --disable-pip-version-check numpy scipy
fi
(cd "$W" && "$W/venv/bin/python" "$HERE/audio.py")
ffmpeg -v error -y -i "$W/Orbit-demo-silent.mp4" -i "$W/soundtrack.wav" \
  -map 0:v -map 1:a -c:v copy -af "loudnorm=I=-16:TP=-1.5:LRA=11" -ar 48000 \
  -c:a aac -b:a 192k -shortest -movflags +faststart "$W/Orbit-demo.mp4"
echo "wrote $W/Orbit-demo.mp4"
