#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/var/tmp/kivituner-lutara-target}"

EXPECT_REV="${EXPECT_LUTARA_REV:-}"
while [ "$#" -gt 0 ]; do
  case "$1" in
    --expect-lutara-rev)
      shift
      [ "$#" -gt 0 ] || { echo "--expect-lutara-rev requires a commit SHA" >&2; exit 2; }
      EXPECT_REV="$1"
      shift
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 2
      ;;
  esac
done

echo "[check-lutara-pilot] 1. Verify root Cargo.lock untouched"
git diff --quiet Cargo.lock

if [ -n "$EXPECT_REV" ]; then
  echo "[check-lutara-pilot] 1b. Verify Lutara pin matches $EXPECT_REV in pilot-lutara Cargo.toml and Cargo.lock"
  grep -q "rev = \"$EXPECT_REV\"" pilot-lutara/Cargo.toml
  grep -q "rev=$EXPECT_REV" pilot-lutara/Cargo.lock
fi

echo "[check-lutara-pilot] 2. Check pilot formatting"
cargo +stable fmt --manifest-path pilot-lutara/Cargo.toml -- --check

echo "[check-lutara-pilot] 3. Run pilot locked tests (offline-safe)"
cargo +stable test --locked --offline -j1 --manifest-path pilot-lutara/Cargo.toml

echo "[check-lutara-pilot] 4. Run domain kivi-{core,defs,checksum,telemetry} non-regression tests"
cargo +stable test --locked --offline -j1 --manifest-path Cargo.toml -p kivi-core -p kivi-defs -p kivi-checksum -p kivi-telemetry --lib

echo "[check-lutara-pilot] 5. Build/verify release pilot binary and run headless benchmark"
cargo +stable build --release --locked --offline -j1 --manifest-path pilot-lutara/Cargo.toml
"$CARGO_TARGET_DIR/release/kivituner-lutara-pilot" --headless-bench

PINNED_REV="$(sed -n 's/.*rev = "\([0-9a-f]\{7,40\}\)".*/\1/p' pilot-lutara/Cargo.toml | head -n1)"
echo "[check-lutara-pilot] PASS (lutara_rev=${PINNED_REV:-unknown}, root_cargo_lock=untouched)"
