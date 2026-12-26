# Phase 6B-5: Offline Domain Parity (`pilot-lutara`)

> **Update:** The subsequent Full Native Migration Closure checkpoint (`9224d24`, still on published `crates.io` `lutara = "=0.1.0-dev.7"`) closed `.hex`/`.srec`, `.xml`/`.ini`/`.csv`, full OEM checksum registry (`66` engines) with two-step confirm, savepoints/annotations, editable Map Properties/Axis editing, Preferences, Toasts, live offline `VeAutoTuneEngine`, offline update manifest validator (`updater_model.rs`), early `rom_vec` drop (`64m` `flat_cache_b=0`, RSS `97,532 KiB`), `72/72` pilot tests, `1,395/0/9` portable 9-crate tests (`fix/kivi-scanner-portable-tests` @ `50b264e`), and Phase 6B-6A simulated hardware (`hw_sim.rs`). See [MIGRATION.md](MIGRATION.md), [PARITY.md](PARITY.md), and [FORMAT_MATRIX.md](FORMAT_MATRIX.md).

Date: 2026-12-24
Branch: `migration/lutara`
Lutara dependency: published `crates.io` `lutara = "=0.1.0-dev.7"` (`default-features = false`, `features = ["desktop-cpu", "visualization"]`, zero `[patch.crates-io]`, zero Git/path overrides)
Base Step 3 promotion commit: `abcf19882fbd2ec73ca21e404b41362e12076bfe`

## Scope & Linked Crates

Phase 6B-5 links the 5 offline kiviTuner domain crates into `pilot-lutara/Cargo.toml` ONLY (leaving root `Cargo.toml`, root `Cargo.lock`, `.gitignore`, `src/`, `src-tauri/`, `crates/`, `dist/`, `package.json`, `package-lock.json`, and `main` @ `f255118` completely untouched):

- **Previously linked (4):** `kivi-core`, `kivi-defs`, `kivi-checksum`, `kivi-telemetry`
- **Newly linked offline (5):** `kivi-project`, `kivi-diff`, `kivi-scanner`, `kivi-formats`, `kivi-physics` (plus `serde` and `serde_json`, already present in the lockfile)
- **Explicitly excluded from active native graph:** `kivi-flashing`, `kivi-protocol`, `kivi-j2534-bridge`, `reqwest`, and `tokio` (verified via `cargo tree --offline`; `tokio` appears only inside the unused `wasm32` target chain `winit -> wasm-bindgen-futures -> tokio`, matching prior `Cargo.lock`).
- **Lockfile delta (`pilot-lutara/Cargo.lock`):** `245 -> 257` packages (`+12`: `kivi-diff`, `kivi-formats`, `kivi-physics`, `kivi-project`, `kivi-scanner`, `rayon`, `rayon-core`, `crossbeam-deque`, `crossbeam-epoch`, `either`, `miniz_oxide`, `adler2`). All `6` `lutara*` packages resolve strictly from `registry+https://github.com/rust-lang/crates.io-index` at `0.1.0-dev.7`.

## Domain Parity Summary

| Domain | Module (`pilot-lutara/src/`) | Reused Crate API | Status |
| --- | --- | --- | --- |
| Multi-format defs & containers | `formats_import.rs`, `file_workflow.rs` | `kivi_scanner::{a2l_parse, kp_parse, damos_parse}`, `kivi_formats::{ols_project, vbf, container}` | Offline `.a2l`, `.kp` (binary & plaintext `AR`), `.dam`/`.damos`, `.ols`, and read-only `.vbf` (CRC16 verified)/`.frf`/`.sgo`/`.odx` inspection; OOB/invalid/unsupported maps locked `read_only = true`. `.hex`/`.s19`/`.srec` remain deferred. |
| Project bundles & checkpoints | `project_bundle.rs`, `app/domain_actions.rs`, `panels.rs` | `kivi_project::delta::{compute_diff, reconstruct_rom_at_commit, Commit}` | Production-compatible `.kiviproj` v1 import/export (atomic write, base64 validation, `MAX_KIVIPROJ_BYTES = 96 MiB`, `MAX_PROJECT_COMMITS = 256`), Inspector `Checkpoint` / `Save .proj` / `Load #0` / commit checkout via undoable `DocumentSession::apply_shadow_snapshot`. |
| Binary diff & Multi-ROM | `domain_diff.rs`, `modals/bindiff.rs`, `modals/multi_rom.rs` | `kivi_diff::{compare_binaries, diff_with_address_check, AddressCompatibility}` | Live `kivi-diff` classification (`Table 2D`, `Axis 1D`, `Scalar`, `Raw/Checksum`) across `Session Edits`, `Donor Fixture`, and second open `DocumentSession` (`other_docs`). Address-compatibility gate rejects conflicting or unverifiable bases. |
| Bounded offline scanner | `scanner_engine.rs`, `panels.rs` | `kivi_scanner::{configure_scanner_thread_pool, scan_rom_with_options, blind_v3::discover_blind_v3}` | Global Rayon pool capped at `2` threads (`Once`). Single reusable background `std::thread` with `AtomicBool` cancel and stale-job discard across `Blind V3`, `Heuristics`, and `16-bit Win`. `Add Map` promotes candidates directly into `session.defs` + `DefinitionIndex`. |
| Engineering Toolkit physics | `app/toolkit_math.rs` | `kivi_physics::{fuel, airflow_dynamics, axis_rescaling, ignition, torque, transients, chemistry, sensors}` | Replaces placeholder constants with direct `kivi-physics` calls (`FuelInjector`, `ManifoldFillingModel`, `CompressibleThrottleFlow`, `InjectorScaler`, `WiebeCombustionModel`, `TorqueStructureEngine`, `WallWettingModel`, `DfcoController`, `FlexFuelCalculator`, `MapSensor`, `ThrottlePositionSensor`). |
| Checksum verify & shadow repair | `checksum_engine.rs`, `panels.rs`, `modals/file_dialog.rs`, `modals/workbench.rs` | `kivi_checksum::{xdf_checksum, multi_ecu}` | Non-mutating verification for `<XDFCHECKSUM>` and multi-ECU auto-detect engines. Opt-in `Repair Shadow` mutates ONLY in-memory shadow RAM via `DocumentSession::apply_shadow_snapshot` (undoable, original ROM strictly immutable). |

## Safety & Code-Hygiene Verification

- `#![forbid(unsafe_code)]` preserved in `pilot-lutara/src/main.rs`; zero `unsafe` blocks in `pilot-lutara/src/`.
- Every `.rs` file in `pilot-lutara/src/` stays strictly under `1,000` LOC (largest: `document.rs` `985`, `actions.rs` `970`, `fixture.rs` `966`, `file_workflow.rs` `958`).
- Hardware write boundary remains unconditional: `DocumentSession::reject_hardware_write()` returns `Err(EditError::HardwareWriteForbidden)`.
- Atomic file writes reject empty paths, `..` traversal, directories, symlinks, symlinked ancestors, and overwriting the immutable source ROM (including hard-link aliases).
- `pilot-lutara/src/app/edit_actions.rs` adopts `0.1.0-dev.7` native `ui.take_shortcut()` (`Key::Undo` / `Key::Redo`) and `ui.take_gesture()` (`TouchGesture::Pinch` zoom).

## Verification Results

- `cargo +stable clippy --locked --offline -j1 --manifest-path pilot-lutara/Cargo.toml --all-targets -- -D warnings`: **0 warnings**.
- `./scripts/check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.7`: **PASS** (`lutara_version=0.1.0-dev.7, source=crates.io, root_cargo_lock=untouched`).
- Pilot unit tests: **53/53 PASS** (`47` prior + `6` new comprehensive suites in `src/domain_parity_tests.rs`).
- Core domain unit tests (inside `check-lutara-pilot.sh`): **54/54 PASS** (`kivi-core` `18`, `kivi-defs` `20`, `kivi-checksum` `12`, `kivi-telemetry` `4`).
- Newly linked upstream crate test run (`kivi-project`, `kivi-diff`, `kivi-scanner`, `kivi-formats`, `kivi-physics`, isolated temp target removed after run): exit code `0`, `0` failed, `0` ignored, `0` doc-test failures (tailed output confirmed `65/65` across the final `7` `kivi-scanner` integration targets; earlier lines were truncated by `tail -n 120`).
- Protected production files check: `git diff --quiet Cargo.toml Cargo.lock .gitignore src/ src-tauri/ crates/ dist/ package.json package-lock.json` **PASS**.

## Binary Footprint & 3-Run Release Benchmarks (Linux x86_64)

| Metric | Phase 6B-4 (`=0.1.0-dev.6`, 4 domain crates) | Phase 6B-5 (`=0.1.0-dev.7`, 9 domain crates) | Tauri v2 Reference (6B-4 Xvfb) |
| --- | ---: | ---: | ---: |
| `Cargo.lock` packages | `245` | **`257`** (`+12`) | `512` Cargo + `200` npm |
| Release binary (raw) | `12,763,712 B` (`12.17 MiB`) | **`17,565,704 B` (`16.75 MiB`)** | `25,633,760 B` (`24.45 MiB`) |
| Release binary (`strip --strip-all`) | `9,636,784 B` (`9.19 MiB`) | **`13,522,864 B` (`12.90 MiB`)** (`+3.71 MiB`) | `25,633,760 B` (`24.45 MiB`, **`1.90x`** larger) |
| `ldd` shared libraries | `5` | **`5`** (unchanged) | `169` |
| Headless `first_frame_us` (3-run median) | `~13.9 ms` | **`13,863 us` (`13.86 ms`)** | N/A |
| Headless `VmRSS` / `Pss` (3-run median) | `16,008` / `13,785 KiB` (6B-3) | **`16,484` / `14,467 KiB`** | `251,579 KiB` `Pss` (Xvfb `n=3`) |
| `64 KiB` edit / undo (median) | `678` / `629 us` (6B-1) | **`986` / `8 us`** | N/A |
| `16 MiB` / `64 MiB` undo (median) | `2` / `2 us` (6B-3) | **`1` / `2 us`** | N/A |
| `10k` Explorer `layout_us` / `mounted_rows` | `~3.3 ms` / `19` (6B-3) | **`3,246 us` / `19`** | N/A |
| `open_close_10x_rss_delta_kib` | `0` | **`0`** | N/A |

3-run release `--headless-bench` ranges:
- `first_frame_us`: `[13788, 13863, 13983]`
- `vm_rss_kib`: `[16452, 16484, 16548]` (`vm_hwm_kib`: `[17728, 17788, 17960]`)
- `pss_kib`: `[14450, 14467, 14496]`
- `single_edit_us`: `[983, 986, 986]`, `undo_us`: `[7, 8, 10]`, `revert_all_us`: `[1, 1, 2]`
- `64m` (`2,000` maps): `bin_load_us` `[687804, 691262, 699087]`, `edit_us` `[20, 21, 22]`, `undo_us` `[2, 2, 2]`, `deferred_hash_us` `[991420, 993406, 998807]`, `save_as_us` `[29021, 29249, 29638]`, `rss_kib` `[162208, 162216, 162344]`

## Live Xvfb `1280x800` Trace Smoke

- `cpu_presenter allocs=1 buf_bytes=4096000 rendered=true mode=Full dirty_rects=1 replayed=572/572 render_us=3277 convert_us=3397 present_us=7`
- `frame redraws=1 submissions=1 presentation_requests=1 size=1280x800 scale=1`
- `6.5 s` idle window produced **`0` extra redraws** (2 trace lines total).
- Captured frame verified: `1,024,000` pixels, `non_black_ratio = 0.999885`.

## Honest Open Gates

- **Phase 6B-6 (Hardware/ECU/Flashing):** J2534, CAN, serial, flashing, and live ECU communication remain strictly excluded and blocked until dedicated hardware safety review and authorization.
- **Deferred formats:** Intel HEX (`.hex`), Motorola S-Record (`.s19`, `.srec`), and encrypted `.frf` decryption remain deferred/disabled.
- **Physical desktop & platform qualification:** Physical composited Linux desktop, Windows Console Session `1+` (`EXP-6`), macOS Metal/`dispatch 0.2.0`, touchscreen/trackpad/stylus hardware, live OS file drops, and `CpuWindow` `(x, y)` position restoration remain open.
- **Owner visual acceptance:** Pending final review of the updated Inspector, Map Scanner, BinDiff, Multi-ROM Compare, and Save As controls.

## Pre-`0.1.0-dev.8` Scanner & Domain Audit (`a782d42`, `50b264e`)

- Added `scanner_handles_multi_endian_bounds_and_truncated_roms_safely` in `pilot-lutara/src/domain_parity_tests.rs` (verifies empty/tiny/truncated ROM safety, bounds containment, `Bits16(LittleEndian)` 8x12 table overlap detection, and big-endian curve bounds).
- Isolated 9-crate audit on unmerged `fix/kivi-scanner-portable-tests` (`50b264e`, `--lib --tests`, `--examples`, `--doc`): `202` suites, `1,395` passed, `0` failed, `9` ignored (local-corpus tests only).
