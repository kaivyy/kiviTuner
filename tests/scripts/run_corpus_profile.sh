#!/usr/bin/env bash
# Reproducible Stage 10 CI & Offline Corpus Profile Runner for kiviTuner.
#
# Profiles:
#   A — Fast CI: schema + stratified fixture verification + TS + offline Seed-Key/Stage3-9 gates
#       (prints NOT_RUN_EXTERNAL_CORPUS and exits 0 when ECU_MASTER_DB is absent)
#   B — Full Offline Corpus: read-only SHA-256 verification (supports --batch-index/--batch-size)
#       + Stage 3/4/5/8/9 & Phase 2B corpus benchmarks/E2E against mounted ECU_MASTER_DB
#   C — Release Candidate: full serial CI suite (clippy, build, tests, packaging, Playwright)
#       + safety invariant verification + Stage 8 real-corpus GUI audit when DB mounted
#
# Usage:
#   bash tests/scripts/run_corpus_profile.sh --profile A
#   bash tests/scripts/run_corpus_profile.sh --profile B [--batch-index N --batch-size M] [--require-corpus]
#   bash tests/scripts/run_corpus_profile.sh --profile C
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$REPO_ROOT"

export RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
export CARGO_BUILD_JOBS=1

PROFILE=""
BATCH_INDEX=""
BATCH_SIZE=""
REQUIRE_CORPUS=0
ECU_DB="${ECU_MASTER_DB:-}"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --profile)
      PROFILE="${2:-}"
      shift 2
      ;;
    --batch-index)
      BATCH_INDEX="${2:-}"
      shift 2
      ;;
    --batch-size)
      BATCH_SIZE="${2:-}"
      shift 2
      ;;
    --require-corpus)
      REQUIRE_CORPUS=1
      shift
      ;;
    -h|--help)
      sed -n '1,18p' "$0"
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 2
      ;;
  esac
done

case "$PROFILE" in
  A|B|C) ;;
  *)
    echo "Usage: $0 --profile <A|B|C> [--batch-index N --batch-size M] [--require-corpus]" >&2
    exit 2
    ;;
esac

verify_sample_fixtures() {
  python3 - <<'PY'
import json, pathlib
for name in ("sample_fast.json", "sample_deep.json"):
    p = pathlib.Path("tests/fixtures/ecu_master_database") / name
    obj = json.loads(p.read_text(encoding="utf-8"))
    items = obj["items"]
    assert obj["count"] == len(items) and len(items) > 0, f"Invalid sample {name}"
    for it in items:
        rp = it["relative_path"]
        assert not rp.startswith("/") and "/root/" not in rp and "C:\\" not in rp, f"Abs path leak: {rp}"
print("Sample fixtures verified cleanly (sample_fast.json + sample_deep.json).")
PY
}

verify_seed_key_safety_invariants() {
  python3 - <<'PY'
import pathlib
txt = pathlib.Path("crates/kivi-flashing/src/seed_key_registry.rs").read_text(encoding="utf-8")
assert "verified_for_live_hardware: true" not in txt, "Unsafe verified_for_live_hardware: true detected!"
assert txt.count("verified_for_live_hardware: false") == 12, "Expected 12/12 verified_for_live_hardware: false entries!"
print("Seed-Key registry safety invariant OK: 12/12 verified_for_live_hardware=false, 0 live enabled.")
PY
}

run_validate_manifest() {
  local extra=()
  if [[ -n "$BATCH_INDEX" || -n "$BATCH_SIZE" ]]; then
    extra+=(--batch-index "${BATCH_INDEX:-0}" --batch-size "${BATCH_SIZE:-500}")
  else
    extra+=(--sample "${1:-50}")
  fi
  if [[ "$REQUIRE_CORPUS" -eq 1 ]]; then
    extra+=(--require-corpus)
  fi
  python3 tests/scripts/ecu_corpus_tools.py validate-manifest \
    --corpus-root "$ECU_DB" "${extra[@]}"
}

if [[ "$PROFILE" == "A" ]]; then
  echo "=== PROFILE A: FAST CI (Offline Synthetic + Optional Corpus Spot-Check) ==="
  verify_sample_fixtures
  run_validate_manifest 50
  verify_seed_key_safety_invariants
  ./node_modules/.bin/tsc --noEmit
  npm test
  cargo test -j 1 -p kivi-flashing --test seed_key_ext_test --test sa2_seed_key_test --test honda_nissan_test -- --test-threads=1
  cargo test -j 1 -p kivituner \
    --test firmware_ingest_test \
    --test stage3_corpus_rom_stress_test \
    --test stage4_xdf_corpus_validation_test \
    --test stage5_blind_v3_corpus_benchmark_test \
    --test stage9_real_corpus_performance_test \
    --test ecu_tools_seed_key_test \
    -- --test-threads=1
  echo "=== PROFILE A COMPLETE ==="
elif [[ "$PROFILE" == "B" ]]; then
  echo "=== PROFILE B: FULL OFFLINE CORPUS (Read-Only \$ECU_MASTER_DB) ==="
  verify_sample_fixtures
  if [[ -n "$ECU_DB" && ! -d "$ECU_DB" ]]; then
    echo "BLOCKED_ENVIRONMENT: ECU_MASTER_DB is set to '$ECU_DB' which does not exist or is not a directory." >&2
    exit 2
  fi
  if [[ -z "$ECU_DB" || ! -d "$ECU_DB" ]]; then
    echo "NOT_RUN_EXTERNAL_CORPUS: External corpus directory missing at '${ECU_DB:-<unset>}' — Profile B external benchmarks skipped."
    if [[ "$REQUIRE_CORPUS" -eq 1 ]]; then
      exit 2
    fi
    exit 0
  fi
  run_validate_manifest 200
  cargo test -j 1 -p kivituner --test stage3_corpus_rom_stress_test -- --ignored --nocapture --test-threads=1
  cargo test -j 1 -p kivituner --test stage4_xdf_corpus_validation_test -- --ignored --nocapture --test-threads=1
  KIVI_PHASE2B_CORPUS=1 cargo test -j 1 -p kivi-scanner --test phase2b_identity_closure_benchmark_test -- --nocapture --test-threads=1
  cargo test -j 1 -p kivi-scanner --test blind_v3_ecu_master_test -- --nocapture --test-threads=1
  cargo test --release -j 1 -p kivituner --test stage5_blind_v3_corpus_benchmark_test -- --ignored --nocapture --test-threads=1
  cargo test --release -j 1 -p kivituner --test stage8_real_corpus_workflow_e2e_test -- --ignored --nocapture --test-threads=1
  npm run build
  ECU_MASTER_DB="$ECU_DB" python3 tests/e2e/stage8_real_corpus_gui_e2e.py --dist-dir dist
  cargo test --release -j 1 -p kivituner --test stage9_real_corpus_performance_test -- --include-ignored --nocapture --test-threads=1
  echo "=== PROFILE B COMPLETE ==="
elif [[ "$PROFILE" == "C" ]]; then
  echo "=== PROFILE C: RELEASE CANDIDATE GATE ==="
  verify_sample_fixtures
  verify_seed_key_safety_invariants
  ECU_MASTER_DB="$ECU_DB" bash tests/scripts/run_serial_ci_suite.sh
  if [[ -n "$ECU_DB" && ! -d "$ECU_DB" ]]; then
    echo "BLOCKED_ENVIRONMENT: ECU_MASTER_DB is set to '$ECU_DB' which does not exist or is not a directory." >&2
    exit 2
  fi
  if [[ -d "$ECU_DB" ]]; then
    if [[ -d "$ECU_DB/.git" ]]; then
      CORPUS_DIRTY="$(git -C "$ECU_DB" status -uno --short || true)"
      if [[ -n "$CORPUS_DIRTY" ]]; then
        echo "ERROR: External corpus directory $ECU_DB has modified tracked files!" >&2
        echo "$CORPUS_DIRTY" >&2
        exit 1
      fi
    fi
    ECU_MASTER_DB="$ECU_DB" python3 tests/e2e/stage8_real_corpus_gui_e2e.py --dist-dir dist
  else
    echo "NOT_RUN_EXTERNAL_CORPUS: Skipping Stage 8 real-corpus GUI check (DB not mounted at $ECU_DB)."
  fi
  echo "=== PROFILE C COMPLETE ==="
fi
