#!/bin/sh
# Build Orbit.app (release, ad-hoc signed) into ./dist.
#   apps/orbit/scripts/bundle-macos.sh            → dist/Orbit.app
#   apps/orbit/scripts/bundle-macos.sh --install  → also copies to /Applications
set -eu
cd "$(dirname "$0")/../../.."
VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)

cargo build --release -p orbit -p orbit-cli

APP=dist/Orbit.app
rm -rf "$APP"
# The app and the `orbit` command differ only in case, so the command gets
# a folder of its own (the shells add it to PATH).
mkdir -p "$APP/Contents/MacOS/bin" "$APP/Contents/Resources"
cp target/release/orbit-app "$APP/Contents/MacOS/Orbit"
cp target/release/orbit "$APP/Contents/MacOS/bin/orbit"
cp apps/orbit/assets/icon/Orbit.icns "$APP/Contents/Resources/Orbit.icns"

# The license and third-party notices (needs cargo-about; see about.toml):
# the shipped Rust dependencies, then the font and icon licenses.
command -v cargo-about >/dev/null || { echo "cargo-about not found; install it with: cargo install --locked --features cli cargo-about@0.9.3" >&2; exit 1; }
cp LICENSE "$APP/Contents/Resources/LICENSE.txt"
NOTICES="$APP/Contents/Resources/THIRD-PARTY-NOTICES.txt"
cargo about generate --locked --fail -m apps/orbit/app/Cargo.toml \
  --target "$(rustc -vV | sed -n 's/^host: //p')" -o "$NOTICES" about.hbs
RULE='================================================================================'
{
  printf '\n%s\nGeist, Geist Mono and Geist Serif fonts (SIL Open Font License 1.1)\n\n' "$RULE"
  cat kit/assets/fonts/OFL.txt
  printf '\n%s\nPhosphor Icons (MIT)\n\n' "$RULE"
  cat kit/assets/icons/LICENSE-phosphor
} >> "$NOTICES"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Orbit</string>
  <key>CFBundleDisplayName</key><string>Orbit</string>
  <key>CFBundleIdentifier</key><string>dev.loserlabs.Orbit</string>
  <key>CFBundleExecutable</key><string>Orbit</string>
  <key>CFBundleIconFile</key><string>Orbit</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
  <key>CFBundleURLTypes</key>
  <array>
    <dict>
      <key>CFBundleURLName</key><string>Remote shell</string>
      <key>CFBundleURLSchemes</key><array><string>ssh</string><string>telnet</string></array>
    </dict>
  </array>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key><string>Folder</string>
      <key>CFBundleTypeRole</key><string>Shell</string>
      <key>LSItemContentTypes</key><array><string>public.folder</string></array>
    </dict>
    <dict>
      <key>CFBundleTypeName</key><string>Shell script</string>
      <key>CFBundleTypeRole</key><string>Shell</string>
      <key>LSItemContentTypes</key><array><string>public.shell-script</string><string>com.apple.terminal.shell-script</string><string>public.unix-executable</string></array>
      <key>LSHandlerRank</key><string>Alternate</string>
    </dict>
  </array>
</dict>
</plist>
PLIST

codesign --force --deep --sign - "$APP" >/dev/null 2>&1 || true
echo "Built $APP ($(du -sh "$APP" | cut -f1))"

if [ "${1:-}" = "--install" ]; then
  rm -rf /Applications/Orbit.app
  cp -R "$APP" /Applications/
  /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f /Applications/Orbit.app
  echo "Installed to /Applications/Orbit.app"
fi
