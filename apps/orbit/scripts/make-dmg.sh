#!/bin/sh
# Package dist/Orbit.app into dist/Orbit-<version>-macos.dmg: the app
# beside an Applications shortcut on a custom background.
#   apps/orbit/scripts/bundle-macos.sh && apps/orbit/scripts/make-dmg.sh
# Uses dmgbuild (installed into target/dmg-venv on first run), which writes
# the Finder layout itself, so it works headless and on CI.
set -eu
cd "$(dirname "$0")/../../.."
VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
APP=dist/Orbit.app
OUT=dist/Orbit-${VERSION}-macos.dmg
[ -d "$APP" ] || { echo "missing $APP — run apps/orbit/scripts/bundle-macos.sh first" >&2; exit 1; }

VENV=target/dmg-venv
if [ ! -x "$VENV/bin/dmgbuild" ]; then
  "${PYTHON:-python3}" -m venv "$VENV"
  "$VENV/bin/pip" install -q --disable-pip-version-check "dmgbuild>=1.6,<2"
fi

rm -f "$OUT"
"$VENV/bin/dmgbuild" -s apps/orbit/packaging/macos/dmg-settings.py -D app="$APP" \
  "Orbit ${VERSION}" "$OUT"
# Sign the image (ad hoc unless ORBIT_SIGN_ID names a Developer ID).
codesign --force --sign "${ORBIT_SIGN_ID:--}" "$OUT"
echo "Built $OUT ($(du -h "$OUT" | cut -f1))"
