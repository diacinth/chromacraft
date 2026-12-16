#!/usr/bin/env bash
# Local development: packages the cargo output into ChromaCraft.app with an ad-hoc signature.
# A bare binary (cargo run) has no bundle identity: TCC records the Screen Recording
# grant against the host terminal, so the app still appears unauthorized and shows up
# as a command-line process. For development testing run this script, then open the .app.
# Usage: tools/macos_bundle.sh [debug|release]   (default debug)
set -euo pipefail
cd "$(dirname "$0")/.."

PROFILE="${1:-debug}"
if [ "$PROFILE" = "release" ]; then
  cargo build --release
  BIN="target/release/chromacraft"
else
  cargo build
  BIN="target/debug/chromacraft"
fi

APP="target/ChromaCraft.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/chromacraft"
cp assets/macos/Info.plist "$APP/Contents/Info.plist"
cp assets/icon.icns "$APP/Contents/Resources/icon.icns"
# Sync the bundle version (same logic as release.yml packaging)
VER=$(grep -m1 '^version' Cargo.toml | sed 's/.*"\(.*\)"/\1/')
/usr/libexec/PlistBuddy -c "Set :CFBundleVersion $VER" "$APP/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $VER" "$APP/Contents/Info.plist"
# Ad-hoc signature: pins the bundle identity so the Screen Recording grant applies
# to ChromaCraft.app and survives rebuilds where possible
codesign --force --sign - "$APP"

echo "✓ $APP ready, run: open $APP"