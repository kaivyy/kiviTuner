#!/usr/bin/env bash
set -euo pipefail

DRY_RUN=0
ARCH="arm64"
OUT_PATH=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run) DRY_RUN=1; shift ;;
    --arch) ARCH="$2"; shift 2 ;;
    --out) OUT_PATH="$2"; shift 2 ;;
    *) echo "Unknown arg: $1" >&2; exit 2 ;;
  esac
done

case "$ARCH" in
  arm64) RUST_TARGET="aarch64-apple-darwin" ;;
  x64) RUST_TARGET="x86_64-apple-darwin" ;;
  *) echo "Unsupported --arch '$ARCH' (use arm64 or x64)" >&2; exit 2 ;;
esac

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PILOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
[[ -z "$OUT_PATH" ]] && OUT_PATH="$PILOT_DIR/dist/kiviTuner-native-macos-${ARCH}.dmg"

echo "Target: $RUST_TARGET -> $OUT_PATH"
echo "Prerequisite: Lutara macOS desktop-cpu candidate (winit 0.31.0-beta.5 / dispatch2 0.3.1)"
echo "Note: ad-hoc unsigned test bundle until Apple Developer ID signing and notarization are configured."

if [[ "$DRY_RUN" -eq 1 ]]; then
  echo "[dry-run] requires macOS host with Xcode Command Line Tools, rustup target $RUST_TARGET, hdiutil, codesign"
  echo "[dry-run] steps:"
  echo "  1. cargo +stable build --release --locked --target $RUST_TARGET"
  echo "  2. assemble kiviTuner Native.app/Contents/{MacOS/kivituner,Resources/icon.icns,Info.plist}"
  echo "  3. codesign --force --deep --sign - kiviTuner Native.app (ad-hoc local test)"
  echo "  4. hdiutil create -volname 'kiviTuner Native' -srcfolder <stage> -ov -format UDZO $OUT_PATH"
  exit 0
fi

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "ERROR: macOS .dmg packaging requires a real macOS host with Xcode CLI tools and hdiutil." >&2
  exit 1
fi
command -v hdiutil >/dev/null
command -v codesign >/dev/null

TARGET_DIR="${CARGO_TARGET_DIR:-target}"
CARGO_TARGET_DIR="$TARGET_DIR" cargo +stable build --release --locked \
  --manifest-path "$PILOT_DIR/Cargo.toml" --target "$RUST_TARGET"

STAGE="$(mktemp -d "${TMPDIR:-/tmp}/kivi-dmg.XXXXXX")"
trap 'rm -rf "$STAGE"' EXIT
APP="$STAGE/kiviTuner Native.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$TARGET_DIR/$RUST_TARGET/release/kivituner-lutara-pilot" "$APP/Contents/MacOS/kivituner"
chmod 0755 "$APP/Contents/MacOS/kivituner"
cp "$PILOT_DIR/assets/icon.icns" "$APP/Contents/Resources/icon.icns"

cat > "$APP/Contents/Info.plist" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>kiviTuner Native</string>
  <key>CFBundleDisplayName</key><string>kiviTuner Native</string>
  <key>CFBundleIdentifier</key><string>com.kivituner.native.test</string>
  <key>CFBundleVersion</key><string>0.1.16</string>
  <key>CFBundleShortVersionString</key><string>0.1.16</string>
  <key>CFBundleExecutable</key><string>kivituner</string>
  <key>CFBundleIconFile</key><string>icon.icns</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
</dict>
</plist>
EOF

ln -s /Applications "$STAGE/Applications"
codesign --force --deep --sign - "$APP"
mkdir -p "$(dirname "$OUT_PATH")"
hdiutil create -volname "kiviTuner Native" -srcfolder "$STAGE" -ov -format UDZO "$OUT_PATH"
echo "Built: $OUT_PATH"
