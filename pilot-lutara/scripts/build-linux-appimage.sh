#!/usr/bin/env bash
set -euo pipefail

DRY_RUN=0
OUT_PATH=""
RUNTIME_PATH=""
BIN_PATH=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run) DRY_RUN=1; shift ;;
    --out) OUT_PATH="$2"; shift 2 ;;
    --runtime) RUNTIME_PATH="$2"; shift 2 ;;
    --bin) BIN_PATH="$2"; shift 2 ;;
    *) echo "Unknown arg: $1" >&2; exit 2 ;;
  esac
done

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PILOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
REPO_ROOT="$(cd "$PILOT_DIR/.." && pwd)"
[[ -z "$OUT_PATH" ]] && OUT_PATH="$PILOT_DIR/dist/kiviTuner-native-linux-x64.AppImage"

echo "Target: x86_64-unknown-linux-gnu Type-2 AppImage"
echo "Output: $OUT_PATH"

if [[ "$DRY_RUN" -eq 1 ]]; then
  echo "[dry-run] requires: mksquashfs, prebuilt binary (--bin), official AppImage type2-runtime (--runtime)"
  echo "[dry-run] packages: AppRun, kivituner.desktop, kivituner.png, .DirIcon, usr/bin/kivituner, licenses"
  exit 0
fi

command -v mksquashfs >/dev/null
[[ -n "$RUNTIME_PATH" && -f "$RUNTIME_PATH" ]] || { echo "Missing --runtime <type2-runtime>" >&2; exit 1; }
[[ -n "$BIN_PATH" && -f "$BIN_PATH" ]] || { echo "Missing --bin <stripped-binary>" >&2; exit 1; }

STAGE="$(mktemp -d "${TMPDIR:-/tmp}/kivi-appdir.XXXXXX")"
trap 'rm -rf "$STAGE"' EXIT
APPDIR="$STAGE/kiviTuner.AppDir"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/icons/hicolor/256x256/apps" "$APPDIR/usr/share/applications" "$APPDIR/usr/share/licenses/kivituner"

cp "$BIN_PATH" "$APPDIR/usr/bin/kivituner"
chmod 0755 "$APPDIR/usr/bin/kivituner"
cp "$PILOT_DIR/assets/icon.png" "$APPDIR/kivituner.png"
cp "$PILOT_DIR/assets/icon.png" "$APPDIR/.DirIcon"
cp "$PILOT_DIR/assets/icon.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/kivituner.png"

cat > "$APPDIR/kivituner.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=kiviTuner Native (Offline Test Build)
GenericName=ECU Calibration Workbench
Comment=Native Rust ECU binary calibration workbench (offline test build, ECU writes blocked)
Exec=kivituner %F
Icon=kivituner
Terminal=false
Categories=Development;Engineering;Utility;
MimeType=application/x-kiviproj;application/x-tunerpro-xdf;application/x-winols-ols;application/x-ecu-a2l;
StartupNotify=true
StartupWMClass=kiviTuner
EOF
cp "$APPDIR/kivituner.desktop" "$APPDIR/usr/share/applications/kivituner.desktop"

cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/kivituner" "$@"
EOF
chmod 0755 "$APPDIR/AppRun"

for lic in LICENSE NOTICE; do
  if [[ -f "$REPO_ROOT/$lic" ]]; then
    cp "$REPO_ROOT/$lic" "$APPDIR/usr/share/licenses/kivituner/$lic"
  fi
done

SQFS="$STAGE/app.squashfs"
mksquashfs "$APPDIR" "$SQFS" -root-owned -noappend -comp zstd -Xcompression-level 15 >/dev/null
mkdir -p "$(dirname "$OUT_PATH")"
cat "$RUNTIME_PATH" "$SQFS" > "$OUT_PATH"
chmod 0755 "$OUT_PATH"
echo "Built: $OUT_PATH ($(stat -c%s "$OUT_PATH") bytes)"
