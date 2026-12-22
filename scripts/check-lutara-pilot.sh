#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/var/tmp/kivituner-lutara-target}"

CARGO_TOOLCHAIN="${KIVI_PILOT_TOOLCHAIN:-stable}"

EXPECT_REV="${EXPECT_LUTARA_REV:-}"
EXPECT_VER="${EXPECT_LUTARA_VERSION:-}"
while [ "$#" -gt 0 ]; do
  case "$1" in
    --expect-lutara-rev)
      shift
      [ "$#" -gt 0 ] || { echo "--expect-lutara-rev requires a commit SHA" >&2; exit 2; }
      EXPECT_REV="$1"
      shift
      ;;
    --expect-lutara-version)
      shift
      [ "$#" -gt 0 ] || { echo "--expect-lutara-version requires a semver string" >&2; exit 2; }
      EXPECT_VER="$1"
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

if [ -n "$EXPECT_REV" ] && [ -n "$EXPECT_VER" ]; then
  echo "Pass only one of --expect-lutara-rev or --expect-lutara-version" >&2
  exit 2
fi

if [ -n "$EXPECT_REV" ]; then
  echo "[check-lutara-pilot] 1b. Verify Lutara Git pin matches $EXPECT_REV in pilot-lutara Cargo.toml and Cargo.lock"
  grep -q "rev = \"$EXPECT_REV\"" pilot-lutara/Cargo.toml
  grep -q "rev=$EXPECT_REV" pilot-lutara/Cargo.lock
fi

if [ -n "$EXPECT_VER" ]; then
  echo "[check-lutara-pilot] 1b. Verify all Lutara crates match crates.io version=$EXPECT_VER with zero mixed Git/version entries"
  python3 - "$EXPECT_VER" <<'PY'
import sys, tomllib
from pathlib import Path

expect = sys.argv[1]
manifest = tomllib.loads(Path("pilot-lutara/Cargo.toml").read_text(encoding="utf-8"))
dep = manifest.get("dependencies", {}).get("lutara")
if not isinstance(dep, dict) or dep.get("version") != f"={expect}" or "git" in dep or "rev" in dep:
    raise SystemExit(f"Expected pilot-lutara Cargo.toml lutara version='={expect}' from crates.io, got: {dep!r}")

lock = tomllib.loads(Path("pilot-lutara/Cargo.lock").read_text(encoding="utf-8"))
lutara_pkgs = [p for p in lock.get("package", []) if p.get("name") == "lutara" or p.get("name", "").startswith("lutara-")]
if not lutara_pkgs:
    raise SystemExit("No lutara packages found in pilot-lutara/Cargo.lock")
bad = [
    (p.get("name"), p.get("version"), p.get("source"))
    for p in lutara_pkgs
    if p.get("version") != expect or p.get("source") != "registry+https://github.com/rust-lang/crates.io-index"
]
if bad:
    raise SystemExit(f"Mismatched or non-registry Lutara packages in pilot-lutara/Cargo.lock: {bad}")
print(f"[check-lutara-pilot] verified {len(lutara_pkgs)} crates.io lutara packages at {expect}")
PY
fi

echo "[check-lutara-pilot] 2. Check pilot formatting"
cargo "+$CARGO_TOOLCHAIN" fmt --manifest-path pilot-lutara/Cargo.toml -- --check

echo "[check-lutara-pilot] 3. Run pilot locked tests (offline-safe)"
cargo "+$CARGO_TOOLCHAIN" test --locked --offline -j1 --manifest-path pilot-lutara/Cargo.toml

echo "[check-lutara-pilot] 4. Run domain kivi-{core,defs,checksum,telemetry} non-regression tests"
cargo "+$CARGO_TOOLCHAIN" test --locked --offline -j1 --manifest-path Cargo.toml -p kivi-core -p kivi-defs -p kivi-checksum -p kivi-telemetry --lib

echo "[check-lutara-pilot] 5. Build/verify release pilot binary and run headless benchmark"
cargo "+$CARGO_TOOLCHAIN" build --release --locked --offline -j1 --manifest-path pilot-lutara/Cargo.toml
"$CARGO_TARGET_DIR/release/kivituner-lutara-pilot" --headless-bench

if [ -n "$EXPECT_VER" ]; then
  echo "[check-lutara-pilot] PASS (lutara_version=$EXPECT_VER, source=crates.io, root_cargo_lock=untouched)"
else
  PINNED_REV="$(sed -n 's/.*rev = "\([0-9a-f]\{7,40\}\)".*/\1/p' pilot-lutara/Cargo.toml | head -n1)"
  echo "[check-lutara-pilot] PASS (lutara_rev=${PINNED_REV:-unknown}, root_cargo_lock=untouched)"
fi
