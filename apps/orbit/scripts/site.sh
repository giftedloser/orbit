#!/usr/bin/env bash
# Build the browser playground in apps/orbit/site/: compile the engine to WebAssembly
# and put the module and the fonts where the page expects them.
#
#   apps/orbit/scripts/site.sh           build
#   apps/orbit/scripts/site.sh --serve   build, then serve on http://127.0.0.1:8377
#
# Needs the wasm target once: rustup target add wasm32-unknown-unknown
set -euo pipefail
cd "$(dirname "$0")/../../.."

# The module is committed, so the builder's home folder stays out of it.
# Rust on Windows wants that folder in Windows' spelling.
home="$HOME"
if command -v cygpath >/dev/null 2>&1; then home="$(cygpath -w "$HOME")"; fi
CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$home=~" \
  cargo build -p orbit-web --target wasm32-unknown-unknown --release
cp target/wasm32-unknown-unknown/release/orbit_web.wasm apps/orbit/site/orbit_vt.wasm

mkdir -p apps/orbit/site/fonts
for font in GeistMono-Regular GeistMono-Bold GeistMono-Italic Geist-Regular Geist-Medium GeistSerif-Regular; do
  cp "kit/assets/fonts/$font.ttf" apps/orbit/site/fonts/
done
cp kit/assets/fonts/OFL.txt apps/orbit/site/fonts/

size=$(wc -c < apps/orbit/site/orbit_vt.wasm)
echo "apps/orbit/site/orbit_vt.wasm: $((size / 1024)) KiB"

if [ "${1:-}" = "--serve" ]; then
  echo "http://127.0.0.1:8377"
  # wasm has to come over http; browsers refuse it from file://.
  python3 -m http.server 8377 --bind 127.0.0.1 --directory apps/orbit/site
fi
