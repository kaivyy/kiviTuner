#!/usr/bin/env bash
set -euo pipefail

DRY_RUN=0
OUT_PATH=""
TARGET_DIR="${CARGO_TARGET_DIR:-target}"
FEATURES=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run) DRY_RUN=1; shift ;;
    --out) OUT_PATH="$2"; shift 2 ;;
    --target-dir) TARGET_DIR="$2"; shift 2 ;;
    --features) FEATURES="$2"; shift 2 ;;
    *) echo "Unknown arg: $1" >&2; exit 2 ;;
  esac
done

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PILOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
[[ -z "$OUT_PATH" ]] && OUT_PATH="$PILOT_DIR/dist/kiviTuner-native-windows-x64.exe"

FEAT_ARGS=()
[[ -n "$FEATURES" ]] && FEAT_ARGS=(--features "$FEATURES")

echo "Target: x86_64-pc-windows-gnu (unsigned GNU portable release build)"
echo "Pilot dir: $PILOT_DIR"
echo "Output: $OUT_PATH"
echo "Target dir: $TARGET_DIR"

if [[ "$DRY_RUN" -eq 1 ]]; then
  echo "[dry-run] requires: x86_64-w64-mingw32-gcc, x86_64-w64-mingw32-windres, x86_64-w64-mingw32-strip"
  echo "[dry-run] RUSTFLAGS: static-libgcc/winpthread + remap-path-prefix"
  echo "[dry-run] cargo +stable build --release --locked --target x86_64-pc-windows-gnu"
  exit 0
fi

command -v x86_64-w64-mingw32-gcc >/dev/null
command -v x86_64-w64-mingw32-windres >/dev/null
command -v x86_64-w64-mingw32-strip >/dev/null

# Remap build host paths out of panic/location strings without hardcoding personal accounts.
CARGO_HOME_DIR="${CARGO_HOME:-$HOME/.cargo}"
CARGO_HOME_REAL="$(readlink -f "$CARGO_HOME_DIR" 2>/dev/null || echo "$CARGO_HOME_DIR")"
RUSTUP_HOME_DIR="${RUSTUP_HOME:-$HOME/.rustup}"
RUSTUP_HOME_REAL="$(readlink -f "$RUSTUP_HOME_DIR" 2>/dev/null || echo "$RUSTUP_HOME_DIR")"
REPO_ROOT="$(cd "$PILOT_DIR/.." && pwd)"
REMAP_FLAGS=(
  "--remap-path-prefix=$CARGO_HOME_DIR=/cargo"
  "--remap-path-prefix=$RUSTUP_HOME_DIR=/rustup"
  "--remap-path-prefix=$REPO_ROOT=/src/kiviTuner"
  "--remap-path-prefix=$HOME=/build-home"
  "--remap-path-prefix=/var/tmp=/build-tmp"
)
if [[ "$CARGO_HOME_REAL" != "$CARGO_HOME_DIR" ]]; then
  REMAP_FLAGS+=("--remap-path-prefix=$CARGO_HOME_REAL=/cargo")
fi
if [[ "$RUSTUP_HOME_REAL" != "$RUSTUP_HOME_DIR" ]]; then
  REMAP_FLAGS+=("--remap-path-prefix=$RUSTUP_HOME_REAL=/rustup")
fi

mkdir -p "$(dirname "$OUT_PATH")"
env \
  CARGO_TARGET_DIR="$TARGET_DIR" \
  KIVI_REQUIRE_WIN_RES=1 \
  CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="x86_64-w64-mingw32-gcc" \
  RUSTFLAGS="-C link-arg=-static-libgcc -C link-arg=-Wl,-Bstatic -C link-arg=-lwinpthread -C link-arg=-Wl,-Bdynamic ${REMAP_FLAGS[*]}" \
  cargo +stable build --release --locked --manifest-path "$PILOT_DIR/Cargo.toml" \
    --target x86_64-pc-windows-gnu "${FEAT_ARGS[@]}"

BUILT="$TARGET_DIR/x86_64-pc-windows-gnu/release/kivituner-lutara-pilot.exe"
cp "$BUILT" "$OUT_PATH"
x86_64-w64-mingw32-strip --strip-unneeded "$OUT_PATH"
echo "Built: $OUT_PATH ($(stat -c%s "$OUT_PATH") bytes)"
