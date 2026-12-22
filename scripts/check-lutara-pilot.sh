#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/var/tmp/kivituner-lutara-target}"

echo "[check-lutara-pilot] 1. Verify root Cargo.lock untouched"
git diff --quiet Cargo.lock

echo "[check-lutara-pilot] 2. Check pilot formatting"
cargo +stable fmt --manifest-path pilot-lutara/Cargo.toml -- --check

echo "[check-lutara-pilot] 3. Run pilot locked tests (offline-safe if cache populated)"
cargo +stable test --locked --offline -j1 --manifest-path pilot-lutara/Cargo.toml

echo "[check-lutara-pilot] 4. Run domain kivi-core unit tests (non-regression)"
cargo +stable test --locked --offline -j1 --manifest-path Cargo.toml -p kivi-core --lib

echo "[check-lutara-pilot] 5. Run pilot headless benchmark"
if [ -x "$CARGO_TARGET_DIR/release/kivituner-lutara-pilot" ]; then
  "$CARGO_TARGET_DIR/release/kivituner-lutara-pilot" --headless-bench
else
  cargo +stable run --release --locked --offline -j1 --manifest-path pilot-lutara/Cargo.toml -- --headless-bench
fi

echo "[check-lutara-pilot] PASS"
