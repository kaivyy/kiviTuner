# kiviTuner Canonical Test Infrastructure & Discovery Guide (`tests/`)

`tests/` is the central repository-level hub for cross-workspace test infrastructure, shared cross-language golden fixtures, end-to-end Playwright browser automation, and offline serial regression orchestration.

> **Manifest Constraint:** Per repository policy, `Cargo.toml`, `Cargo.lock`, `package.json`, and `package-lock.json` are immutable. Test discovery rules in Cargo (`crates/*/src`, `crates/*/tests/*.rs`, `src-tauri/tests/*.rs`) and Node (`"test": "node --test --test-concurrency=2 \"src/**/*.test.ts\""`) remain untouched so zero tests are orphaned or duplicated.

---

## Directory Structure

| Path | Role | Discoverability / Runner |
|---|---|---|
| `tests/README.md` | Authoritative workspace-wide test map & safety policy | Human & CI reference |
| `tests/e2e/` | Browser UI & real-corpus Playwright E2E harnesses (`playwright_release_audit.py`, `stage8_real_corpus_gui_e2e.py`) | `python3 tests/e2e/playwright_release_audit.py` (against built `dist/`) |
| `tests/scripts/` | Cross-workspace offline CI, read-only corpus inventory/sampling (`ecu_corpus_tools.py`), and Profile A/B/C runners (`run_corpus_profile.sh`, `run_serial_ci_suite.sh`) | `bash tests/scripts/run_corpus_profile.sh --profile A` / `B` / `C` |
| `tests/fixtures/` | Shared Phase 1D golden fixtures (`phase1d2_parity_vectors.json`, `phase1d3_parity_vectors.json`) + read-only corpus manifest/samples (`ecu_master_database/`) | Embedded via `include_str!` / `fs.readFileSync` / `--corpus-root` |
| `tests/integration/` | Cross-crate & Tauri command integration index | Canonical Rust tests remain in `src-tauri/tests/` & `crates/*/tests/` |
| `tests/regression/` | Synthetic & corpus regression index (Phase 1D / Phase 2 / CI separation) | Canonical suites in `crates/kivi-scanner/tests/` & `.github/workflows/ci-regression.yml` |
| `tests/architecture/` | Architecture parity, authority, bundle, and dependency-cycle audit index | Canonical tests in `src/__tests__/**/*.test.ts` & `src-tauri/tests/phase1c_tauri_parity_test.rs` |
| `tests/safety/` | Fail-closed Seed-Key, Auto-Tune, Ostrich 2.0, and Flash safety boundary index | Canonical tests in `crates/kivi-flashing/tests/`, `crates/kivi-protocol/`, `src-tauri/tests/` |
| *(Canonical Reports)* | Project release & security reports live under **`docs/report/`** and **`docs/security/`** (never duplicated under `tests/`) | [docs/security/seed-key-audit/SEED_KEY_COMPREHENSIVE_AUDIT.md](../docs/security/seed-key-audit/SEED_KEY_COMPREHENSIVE_AUDIT.md) |

---

## Complete Workspace Test Inventory & Discovery Architecture

| Layer / Category | Count | Canonical Location(s) | Why Kept There (Instead of Moving to `/tests/`) |
|---|---:|---|---|
| **Rust Inline Unit Tests (`#[cfg(test)]`)** | Across crates + `src-tauri` | `crates/*/src/**/*.rs`, `src-tauri/src/**/*.rs` | Rust idiom & module-private visibility; Cargo runs via `--lib` |
| **Rust Crate Integration Tests** | `223` targets | `crates/*/tests/*.rs` (`kivi-checksum` 19, `kivi-core` 13, `kivi-defs` 21, `kivi-diff` 4, `kivi-flashing` 44, `kivi-formats` 9, `kivi-j2534-bridge` 1, `kivi-physics` 7, `kivi-project` 2, `kivi-protocol` 18 incl. `obd_transport_test/`, `kivi-scanner` 84 + 3 `common/` helpers, `kivi-win-setup` 1) | Cargo package convention `<crate>/tests/*.rs`; changing requires editing immutable `Cargo.toml`; offline synthetic targets are wired into CI & `run_serial_ci_suite.sh` |
| **Tauri Backend Integration Tests** | `53` `.rs` files | `src-tauri/tests/*.rs` | Discovered under package `kivituner` (`src-tauri/Cargo.toml`) |
| **Frontend Unit & Store Contract Tests** | `107` `.test.ts` files | `src/__tests__/**/*.test.ts` (+ helpers in `src/testUtils/`) | Centralized under `src/__tests__/` while preserving immutable `package.json` (`"node --test --test-concurrency=2 \"src/**/*.test.ts\""`) & `tsconfig.json`; `dist/` verified free of test files |
| **Packaging Validation Tests** | `2` Python scripts | `packaging/linux/test_kivituner_setup.py`, `scripts/packaging/test_build_win_payload.py` | Relative installer module imports & `.github/workflows/build-desktop.yml` paths |
| **Shared Cross-Language Golden Fixtures** | `2` JSON fixtures (`Moved Safe`) | `tests/fixtures/phase1d2_parity_vectors.json`, `tests/fixtures/phase1d3_parity_vectors.json` | Safely consolidated from `crates/kivi-scanner/tests/fixtures/` without changing manifests |
| **E2E Browser Audit Harness** | `2` Playwright scripts | `tests/e2e/playwright_release_audit.py`, `tests/e2e/stage8_real_corpus_gui_e2e.py` | Standalone responsive/UI release audit + real-corpus Stage 8 E2E |
| **Research / Benchmark Examples** | `24` targets (`28` `.rs`) | `crates/kivi-scanner/examples/` (`22` single `.rs` + `wave3_3_blind_benchmark/`), `crates/kivi-flashing/examples/` (`1`) | Optional Cargo `--example` diagnostic binaries |

*(Total dedicated test suites/targets: `276` Rust integration targets + `107` centralized TypeScript `src/__tests__/**/*.test.ts` suites + `2` Python test scripts + `2` E2E Playwright harnesses = `387` dedicated test suites/targets).*

---

## Authoritative Test Execution Commands

Always run Cargo builds/tests serially on constrained hosts (`CARGO_BUILD_JOBS=1`, `-j 1 -- --test-threads=1`):

- **Frontend TypeScript, Node Contract Tests & Vite Build:**
  ```bash
  ./node_modules/.bin/tsc --noEmit
  npm test
  npm run build
  ```
- **Headless Chromium Playwright E2E Audit (after `npm run build`):**
  ```bash
  python3 tests/e2e/playwright_release_audit.py --dist-dir dist
  ```
- **Corpus CI Profiles (Stage 10):**
  - **Profile A (Fast CI):** `bash tests/scripts/run_corpus_profile.sh --profile A` (manifest + sample schema validation, `tsc`, `npm test`, Seed-Key offline tests, offline `firmware_ingest` + Stage 3/4/5/9 offline checks; emits `NOT_RUN_EXTERNAL_CORPUS` and exits `0` when `ECU_MASTER_DB` is absent)
  - **Profile B (Full Offline Corpus):** `bash tests/scripts/run_corpus_profile.sh --profile B [--batch-index N --batch-size M]` (runs read-only SHA-256 verification and all Stage 3/4/5/8/9 & Phase 2B corpus benchmarks/E2E against mounted `ECU_MASTER_DB`; gracefully skips with `NOT_RUN_EXTERNAL_CORPUS` when absent)
  - **Profile C (Release Candidate):** `bash tests/scripts/run_corpus_profile.sh --profile C` (full offline serial CI + packaging self-checks + Seed-Key `12/12 verified_for_live_hardware=false` invariant check + Stage 8 GUI check when corpus is mounted)
- **Full Offline Serial CI Regression Suite (Rust + TS + E2E + Packaging):**
  ```bash
  bash tests/scripts/run_serial_ci_suite.sh
  ```
- **Packaging Checks:**
  ```bash
  python3 packaging/linux/test_kivituner_setup.py -v
  python3 packaging/linux/kivituner-setup --self-check
  CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu PYTHONPATH=scripts/packaging python3 scripts/packaging/test_build_win_payload.py -v
  ```

---

## Mandatory Test Policies

1. **Zero Physical ECU / Hardware Operations:**
   - Never run live vehicle, bench ECU, J2534 DLL, OpenPort, ELM327, K-Line, CAN, CAN-FD, DoIP, or Ostrich 2.0 serial hardware commands in automated suites.
   - All hardware-adjacent tests use mock transports (`MockBenchDevice`, `VirtualUdsEcuDevice`, `MockOstrichEmulator`) or POSIX kernel PTY loopbacks. Simulator/mock passes must never be reported as physical ECU validation.
2. **Synthetic Fixtures vs. Read-Only Local ECU Corpus:**
   - Default CI workflows (`.github/workflows/ci-regression.yml`) run self-contained synthetic tests and exclude proprietary ROM corpus tests via explicit `#[ignore]` and `--skip` filters (`parses_real_audi_s4_`, `real_audi_s4_`, `real_factory_pairs_`, `the_cbr_`, `real_suzuki_32990_`, `honda_seven_rom_`, `real_corpus_`, `real_ecu_master_`, `real_corpus_k64_and_suzuki_variant_gates`).
   - Standalone local corpus suites (`phase1d1_variant_verify_test`, `phase1d3_multi_ecu_benchmark_test`, `blind_v3_ecu_master_test`, `bin_xdf_647_pairs_test`, `KIVI_PHASE2B_CORPUS=1`) require read-only `$ECU_MASTER_DB` / `$ANALIST_PRO_DIR` and must never be counted as passing when absent, nor overwrite historical scorecards (`keep KIVI_WRITE_* unset`).
3. **Adding New Tests & Avoiding Duplication:**
   - Add Rust crate integration tests under `<crate>/tests/*_test.rs` (or `src-tauri/tests/*_test.rs`) so Cargo discovers them automatically.
   - Add frontend tests under `src/__tests__/<mirror>/*.test.ts` and shared test utilities in `src/testUtils/` so immutable `package.json` continues discovering all tests automatically (`src/**/*.test.ts`) without entering `dist/`.
   - Add shared cross-language golden JSON vectors under `tests/fixtures/`, cross-feature browser Playwright specs under `tests/e2e/`, and orchestration helpers under `tests/scripts/`. Never create symlinks or copy existing test files into `tests/`.
