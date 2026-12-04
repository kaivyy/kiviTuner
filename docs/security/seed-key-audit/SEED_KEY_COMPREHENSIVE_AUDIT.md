# kiviTuner — Pre-Task Commit, Repository Organization & Comprehensive Seed-Key Security Audit

**Audit Date:** `2026-12-04`  
**Target Repository:** `kiviTuner` (`branch: main`, base anchor `9553ba7`, organization HEAD `3ed1c8dc75b0f6a34435d1c91f1a6d9291b3bf31`)  
**Verdict:** **`AUDIT_COMPLETE_WITH_LIMITATIONS`**  
**Additional Audit Deliverables:**
- [algorithm-coverage-matrix.md](algorithm-coverage-matrix.md)
- [call-graph.md](call-graph.md)
- [test-coverage-matrix.md](test-coverage-matrix.md)
- [security-findings.md](security-findings.md)
- [validation-roadmap.md](validation-roadmap.md)

---

## 1. Executive Summary

Across Stages `0..8`, all pre-existing completed work (`164` non-ignored files) was audited and committed across `5` scoped commits on `main`, legacy reports (`118` files) were consolidated under `docs/report/`, shared test infrastructure was organized under `tests/` and committed separately across `2` repository-organization commits without modifying any protected manifest (`Cargo.toml`, `Cargo.lock`, `package.json`, `package-lock.json`, `ROADMAP.md`, or scanner identity files), and an exhaustive read-only audit of the Seed-Key subsystem was completed.

Key Seed-Key conclusions anchored directly in code and runtime execution:
- **`12` registered Seed-Key engines** exist in `crates/kivi-flashing/src/seed_key_registry.rs`, alongside **`4` unregistered standalone solvers** (`NissanHitachiSeedKey::compute_key2`, `UniversalSecurityAccess::solve_feistel_5round`, `UniversalSecurityAccess::solve_rotate_xor_5round`, `KawasakiKdsProtocol::calculate_kds_key`) and **`5` parallel/duplicate/partial VMs & wrappers** (`VagSa2BytecodeVm`, `GmSeedKeyBytecodeVm`, `Trionic8SecurityAccess`, `HondaKeihinShindengenUnifiedCore::shindengen_recovery_key`, `UdsFlashingSession`, plus `simos_uds_protocol` seed-request-only sequence).
- **`12 / 12` registered algorithms enforce `verified_for_live_hardware: false`**. **`0 / 12` have been physically validated on real ECUs.**
- **Only `1 / 12` algorithms (`vag_sa2`) has an independent external known-answer test vector** (`sa2_seed_key` README vector `seed = 0x1a1b1c1d -> key = 0x6a37f02e`); the remaining registered and unregistered solvers are checked only against internal/self-referential formulas, determinism invariants, synthetic ROM headers, or structural bounds.
- **`0` P0 bypasses exist** in the desktop application: all production transports (`OpenPort2`, `J2534`, `SocketCAN`, `DoIP`, `RawKLine`, `SerialElm`, `WifiElm`) report `is_mock() == false`, no IPC command constructs a `MockDevice`, `attach_custom_transport`/`attach_shared_transport` are non-command Rust methods, ELM327 adapters are unconditionally write-blocked, `allow_experimental_write` defaults to `false`, and `validate_flash_preconditions` (`src-tauri/src/flash_commands/ops.rs:235-275`) rejects both `selected_seed_key_algo == None` and `is_seed_key_verified_for_live(algo) == false` before hardware I/O.
- **`2` P1 and `8` P2 defects/gaps** were identified (notably `compute_oem_seed_key_cmd` hardcoding `extra_bytes = None`, rendering both Honda Shindengen algorithms 100% unusable from `EcuToolsTab` UI; missing crate-layer `is_seed_key_verified_for_live` guard inside `UdsHardwareKernelSession` / `HondaKLineKernelSession`; absent Seed-Key selector in `FlashPanel`; silent parameter coercion/truncation; and synthetic placeholders in `bosch_edc16` / `calculate_kds_key`). Zero production Seed-Key source files or general docs were modified in this audit.

---

## 2. Actual Repository Baseline (`Stage 0`)

Prior to any commit or migration on `main`:
- **Base Commit:** `9553ba771840e86a4dba894bc43f90b77c8e9c98` (`chore(kivituner): checkpoint phase 1d.3 post-signoff`)
- **Working Tree Inventory:** `0` staged files, `96` modified tracked files (`+15,664 / -13,519` lines), `0` deletions, `68` untracked non-ignored files (`164` non-ignored dirty paths total); `git diff --check` clean; `0` secret/credential pattern hits.
- **Ignored Artifacts Present on Disk:** `reports/` (`106` files), `docs/reports/` (`11` files), `docs/guides/test-suite-report-2026-11-26.md` (`1` report outside `docs/report/`), `docs/migration/` (`95` path-pinned files), `docs/superpowers/` (`17` design plans/specs), `research/wave-3.3/` (work-in-progress research artifacts).
- **Protected Baseline Files (`9 / 9`):** SHA-256 recorded for `ROADMAP.md`, `Cargo.toml`, `Cargo.lock`, `package.json`, `package-lock.json`, `crates/kivi-scanner/src/rom_identity.rs`, `ecu_fingerprint.rs`, `ecu_families_ext.rs`, and `mcu_arch.rs`.

---

## 3. Commit Hashes Created During This Task (`Stages 1 & 4`)

All commits preserve original pre-existing changes on `main` without `git commit --amend`, `reset --hard`, or automated pushes:

| Stage | Commit Hash | Message | Files Changed | Diff Stat |
|---|---|---|---|---|
| **Stage 1 (1/5)** | `ea8e64d` | `feat(scanner): complete Phase 2 blind V3 and ECU identity closure` | 27 | `+21840 / -307` (preserves pre-existing completed Phase 2 scanner diffs in protected scanner files) |
| **Stage 1 (2/5)** | `76a182f` | `refactor(core): modularize scanner, ROM commands, and classifier domains` | 41 | `+13396 / -12667` |
| **Stage 1 (3/5)** | `a00d43a` | `fix(security,ui): harden safety boundaries and close release integration gaps` | 48 | `+1916 / -469` (includes `seed_key_registry.rs` `12/12` `false`, `flash_commands/{ops.rs,state.rs}` gates) |
| **Stage 1 (4/5)** | `61801d6` | `test(ci): integrate Phase 2, safety boundary, and release regression tests` | 26 | `+2148 / -75` |
| **Stage 1 (5/5)** | `23936b3` | `docs(release): add Indonesian usage guides, hardware boundaries, and file inventory` | 22 | `+614 / -1` |
| **Stage 4 (1/2)** | `40f0bd9` | `docs(repo): consolidate project reports under docs/report` | 127 | `+13963 / -5` |
| **Stage 4 (2/2)** | `3ed1c8d` | `test(repo): organize shared test infrastructure` | 13 | `+493 / -6` (`100%` git rename detection on moved shared fixtures) |

- Post-Stage-1 working tree: clean (`164/164` paths accounted for).
- Post-Stage-4 working tree: clean prior to writing Stage 8 audit deliverables in `docs/security/seed-key-audit/`.

---

## 4. Report Migration Summary (`Stage 2`)

- **Total Reports Consolidated:** **`118` files** (`106` from legacy `reports/`, `11` from legacy `docs/reports/`, `1` `docs/guides/test-suite-report-2026-11-26.md`) migrated cleanly into `docs/report/{release,phase2,phase1d,archive/phase1c}/`.
- **Integrity & Collisions:** `0` collisions; **`118 / 118` SHA-256 identical** between source and migrated destination (`docs/report/report-migration-manifest.md`, local-only/gitignored).
- **Index & Reference Updates:** Created `docs/report/README.md` and `{architecture,migration,hardware}/README.md`; removed empty legacy `reports/` and `docs/reports/` directories; updated optional scorecard path references in `phase2b_closure.rs`, `phase1d4_regression_benchmark_test.rs`, `phase2_blind_v3_benchmark_test.rs`, and `phase2b_identity_closure_benchmark_test.rs`. Checked `.gitignore` via `git check-ignore`: `docs/report/` is tracked (not ignored).
- **Documented Exceptions Kept in Place:** `docs/migration/` (`95` path-pinned files referenced by active migration specs), `docs/superpowers/` (`17` design docs), and `research/wave-3.3/` were deliberately preserved without breaking path anchors.

---

## 5. Test Organization Summary (`Stage 3`)

- **Created Shared Root `tests/` Tree:**
  - `tests/README.md` and suite taxonomy docs `tests/{integration,regression,architecture,safety}/README.md`
  - `tests/fixtures/` (`phase1d2_parity_vectors.json` SHA-256 `5ed43e7a0a5106a0298d721202a1f097aa14eab801316e62ae4eb21cc5843851` & `phase1d3_parity_vectors.json` SHA-256 `62412313e628a49f8a1df259cd7ffb309a6e45d6af47a5b5137f150e658ef428`, migrated with 4 Rust/TS fixture path loaders updated and empty legacy fixture directory removed)
  - `tests/e2e/playwright_release_audit.py`
  - `tests/scripts/run_serial_ci_suite.sh`
- **Preserved Native Discovery Without Editing Protected Manifests:**
  - `crates/*/tests/` (`222` `.rs` files repo-wide) & `src-tauri/tests/` (`44` `.rs` files) untouched so `Cargo.toml` (`members = ["crates/*", "src-tauri"]`) remained unaltered.
  - `src/**/*.test.ts` (`95` files, `711` tests) untouched so `package.json` remained unaltered.
  - `packaging/linux/test_kivituner_setup.py` & `scripts/packaging/test_build_win_payload.py` preserved next to their packaging targets.

---

## 6. Seed-Key Architecture Overview

Seed-Key computation and enforcement span two layers:
1. **Domain Crypto / VM / Protocol Layer (`crates/kivi-flashing/src/`):**
   - Authoritative offline registry & dispatch: `seed_key_registry.rs` (`SeedKeyEngineInfo`, `SeedKeyResult`, `list_seed_key_algorithms`, `is_seed_key_verified_for_live`, `compute_oem_seed_key`, strict 16-bit vs 2/4-byte 32-bit hex parsers).
   - Bytecode & solver backends: `sa2_seed_key.rs` (`Sa2SeedKey`, `STEP_LIMIT = 100_000`), `gm_seed_key_tables/{mod.rs, vpw_table.rs, gmlan_table.rs, gm_other_table.rs}`, `uds.rs` (`SeedKeyAlgorithm::default()`, `SecurityLockoutWatchdog`), `specialized_flasher.rs` (`FeistelCanKernelSecurity`, duplicate `Trionic8SecurityAccess`, synthetic `KawasakiKdsProtocol::calculate_kds_key`), `honda_kline.rs` (`ShindengenSeedKeyEngine`), `oem_checksum_crypto/{asian_oem.rs, legacy_misc.rs}` (`calculate_denso_ram_kernel_seed_key`, `calculate_trionic7_access_key`, `calculate_trionic8_access_key`), `nissan_hitachi.rs` (`NissanHitachiSeedKey::compute_key2`), `bench_protocol.rs` (`UniversalSecurityAccess`), `bytecode_security_vm.rs` (parallel `VagSa2BytecodeVm` & `GmSeedKeyBytecodeVm`).
   - Protocol Kernel sessions: `hardware_kernel_session.rs::UdsHardwareKernelSession`, `specialized_kernel_sessions.rs::{HondaKLineKernelSession, RamKernelHardwareSession}`.
2. **Application IPC, Gate & UI Layer (`src-tauri/src/` & `src/`):**
   - Calculator IPC: `commands/ecu_tools.rs::{list_seed_key_algorithms_cmd, compute_oem_seed_key_cmd}` -> `src/lib/bridge/ecuToolsBridge.ts` -> `src/components/modals/workbench/EcuToolsTab.tsx`.
   - Live Session & Write Safety Gates: `flash_commands/{state.rs, attach.rs, ops.rs, drivers.rs}` & `flash_stream.rs` -> `src/lib/{flashBridge,flashDiagBridge}.ts` -> `src/components/toolkit/{FlashPanel,FlashReadWriteTab,FlashSafetyFlightCard}.tsx`.

---

## 7. Full Algorithm Registry Matrix

Summary counts across `crates/kivi-flashing/src/` (full 20-field per-algorithm breakdown in [algorithm-coverage-matrix.md](algorithm-coverage-matrix.md)):
- **`12` Registered IDs** in `seed_key_registry::list_seed_key_algorithms()`: `gm_vpw`, `gm_gmlan`, `gm_other`, `vag_sa2`, `bosch_me7`, `bosch_edc16` *(simulated placeholder)*, `subaru_denso_sh705x`, `honda_shindengen_rom`, `honda_shindengen_recovery`, `denso_ram_kernel`, `saab_trionic7`, `saab_trionic8`. All **`12/12`** carry `verified_for_live_hardware: false`.
- **`4` Unregistered Standalone Solvers:** `NissanHitachiSeedKey::compute_key2`, `UniversalSecurityAccess::solve_feistel_5round`, `UniversalSecurityAccess::solve_rotate_xor_5round`, `KawasakiKdsProtocol::calculate_kds_key` *(explicitly simulated/synthetic `'Kawa'/'saki'/'ZX25'`)*.
- **`5` Parallel/Duplicate/Partial Components:** `VagSa2BytecodeVm`, `GmSeedKeyBytecodeVm`, `Trionic8SecurityAccess` *(duplicate missing `0x01`)*, `HondaKeihinShindengenUnifiedCore::shindengen_recovery_key`, `UdsFlashingSession` + `simos_uds_protocol::build_simos_transfer_sequence` (`0x27` seed request only).

---

## 8. Production Call Graph

Detailed diagram and edge-by-edge trace documented in [call-graph.md](call-graph.md). Key verified runtime facts:
- **`EcuToolsTab.tsx`** invokes `compute_oem_seed_key_cmd`, which **hardcodes `extra_bytes = None`** and ignores `AppState.memory`, breaking `honda_shindengen_rom` and `honda_shindengen_recovery` from the GUI Calculator (`100%` error rate).
- **`FlashPanel.tsx` / `FlashReadWriteTab.tsx`** provides **zero Seed-Key UI dropdown**, emitting `{ kind: 'uds_standard' }` (omitting `seed_key_algo_id`, `seed_key_param`, and `security_level`).
- **`configure_flash_session_inner` (`attach.rs:152-235`)** sets `selected_seed_key_algo = None` unless passed an explicit `UdsStandard` algorithm ID, and rejects `!bench.device.is_mock() && !is_seed_key_verified_for_live(&algo)` upfront on `UdsStandard` (`attach.rs:171`), though `HondaShindengenKLine` (`attach.rs:190`) lacks the equivalent upfront check at configuration time.
- **`validate_flash_preconditions` (`ops.rs:235-275`)** executes before both `flash_ecu` and `flash_ecu_workspace_stream`, forcing `!is_mock()` transports through: ELM write block -> `allow_experimental_write == true` -> `selected_seed_key_algo == Some(algo) && is_seed_key_verified_for_live(algo) == true`.

---

## 9. Offline vs. Mock vs. Live Behavior

| Runtime Context | Device `is_mock()` | `compute_oem_seed_key` (Offline Calculator) | `dump_ecu` / `diag_*` (Read-Only) | `flash_ecu` / `flash_ecu_workspace_stream` (Write/Erase) |
|---|---|---|---|---|
| **Rust Offline Unit / Calculator UI** | N/A | **Allowed** for `10/12` engines (`honda_shindengen_*` works in Rust with `extra_bytes`, broken via UI IPC `extra_bytes = None`). | N/A | N/A |
| **Virtual / Mock Test Session (`MockDevice` / `VirtualUdsEcuDevice`)** | `true` | **Allowed** (`attach_custom_transport` test-only seam). | **Allowed** (skips `0x27`). | **Allowed** in Rust tests (`bosch_me7` succeeds on `VirtualUdsEcuDevice`; mismatched `bosch_edc16` returns `NRC 0x35` before erase). |
| **Desktop Production Hardware (`OpenPort2`, `J2534`, `SocketCAN`, `DoIP`, `RawKLine`)** | `false` | **Allowed** read-only offline (`EcuToolsTab` warns unverified). | **Allowed** where read/diag command does not write flash (`attach.rs` & `ops.rs:257` only gate flashing; diagnostics & read dump remain reachable on valid probes). | **BLOCKED (`100%`)**: Blocked first by `allow_experimental_write == false`, and even after user opt-in (`Bench / Expert Write Unlock`), blocked unconditionally by `ops.rs:257-266` (`selected_seed_key_algo == None` or `is_seed_key_verified_for_live == false` on `12/12` engines). |
| **ELM327 (`Serial`, `Bluetooth SPP`, `Wi-Fi TCP`)** | `false` | Offline calculator only. | **Allowed** (`Mode 01/03/04/06/07/09`, `0x10/0x22/0x2F/0x31`, Moto Lab). | **BLOCKED (`100%` Permanent)** by `ops.rs:242-249` regardless of unlock or Seed-Key state. |

**Clarification:** `verified_for_live_hardware: false` does **NOT** disable read-only ECU identification (`DID 0xF190`), diagnostic polling, or non-flash reads, nor does setting `allow_experimental_write = true` alone enable live flashing on `UdsStandard`/`HondaShindengenKLine` while `is_seed_key_verified_for_live` remains `false`. Conversely, changing a single boolean to `true` still requires passing hardware unlock (`allow_experimental_write`), voltage checks (`12.0..=15.0 V`), stock backup/written-first, ROM size match, and checksum verification (`ops.rs:251-275`).

---

## 10. `verified_for_live_hardware` Gate & Mock Isolation Analysis

- **Definition & Values:** Defined on `SeedKeyEngineInfo` (`seed_key_registry.rs:21`); statically returned by `list_seed_key_algorithms()` (`L45-144`) with **`false` hardcoded on all `12 / 12` entries**. No `Default` impl, mutator, setter, or config deserialization overrides this vector in Rust (`is_seed_key_verified_for_live` searches `list_seed_key_algorithms()` directly; unknown IDs return `false`).
- **Central Gate Enforcement Sites:**
  1. `src-tauri/src/flash_commands/attach.rs:171` (`configure_flash_session_inner` `UdsStandard` arm)
  2. `src-tauri/src/flash_commands/ops.rs:257-266` (`validate_flash_preconditions`, invoked by both `flash_ecu_inner` and `flash_stream.rs::flash_ecu_workspace_stream`)
- **Mock Isolation Audit:**
  - `MockDevice` (`crates/kivi-flashing/src/device.rs`) and `VirtualUdsEcuDevice` (`src-tauri/tests/e2e_ecu_flash_lifecycle_test.rs:309`) are the **only** `is_mock() == true` types in the workspace.
  - Every physical hardware adapter inherits/implements `is_mock() == false`.
  - No `#[tauri::command]` exposes `MockDevice`, `VirtualEcuSimulator` (isolated from `list_ecu_drivers` and tested in `telemetry_commands_test.rs`), `attach_custom_transport`, or `attach_shared_transport`.
  - **Crate-Layer Defense-in-Depth Weakness (`SK-AUD-07`):** `UdsHardwareKernelSession::start(Write)` and `HondaKLineKernelSession::start(Write)` do **not** themselves check `self.device.is_mock()` or `is_seed_key_verified_for_live()` inside `kivi-flashing` — enforcement relies strictly on `src-tauri`'s `attach.rs`/`ops.rs`.

---

## 11. Test Coverage & Quality Assessment

Full test inventory and 7-dimension quality matrix reside in [test-coverage-matrix.md](test-coverage-matrix.md):
- Historical reports noted `32` tests across `flash_safety_test` (`14`), `security_vm_test` (`16`), and `seed_key_ext_test` (`2`).
- Actual current inventory across `kivi-flashing` + `kivituner` comprises **`15` integration binaries + `--lib` (`258` tests in `kivi-flashing`) plus `5` Tauri security/flash suites (`32` tests in `kivituner`)**:
  - Dedicated Seed-Key / VM suites directly inspected: `sa2_seed_key_test` (`13`), `security_vm_test` (`16`), `seed_key_ext_test` (`2`), `honda_nissan_test` (`26`, incl. `5` Seed-Key tests), `protocol_uds_canfd_test` (`36`, incl. `6` Seed-Key/Watchdog tests), `kivi-flashing --lib` (`36`, incl. `honda_shindengen_kline_solves_challenge_key_from_rom`), `flash_commands_test` (`22`), `e2e_ecu_flash_lifecycle_test` (`3`).
- **Critical Quality Observations:**
  - **Only `1 / 12` algorithms (`vag_sa2`) has an external independent vector.** All other tests are self-referential (comparing `compute_oem_seed_key` against the underlying Rust function), structural/determinism invariants, or mock protocol simulations.
  - **`0` tests** cover `list_seed_key_algorithms_cmd`, `compute_oem_seed_key_cmd`, `ecuToolsBridge.ts`, `EcuToolsTab.tsx`, or `FlashSafetyFlightCard.tsx`.
  - **`.github/workflows/ci-regression.yml` & `tests/scripts/run_serial_ci_suite.sh`** run only `seed_key_ext_test`, `security_vm_test`, and `flash_safety_test` under `-p kivi-flashing`, omitting `sa2_seed_key_test`, `honda_nissan_test`, `protocol_uds_canfd_test`, `flash_engine_test`, and `flash_writer_test`.

---

## 12. Bytecode VM Security Assessment

| Property | `Sa2SeedKey` (`sa2_seed_key.rs` — **Canonical**) | `VagSa2BytecodeVm` (`bytecode_security_vm.rs` — **Duplicate**) | `gm_seed_key_tables` (`gm_vpw_key` / `run_can_key_program` — **Active**) | `GmSeedKeyBytecodeVm` (`bytecode_security_vm.rs` — **Unused**) |
|---|---|---|---|---|
| **Loop / Step Bounding** | Enforces `STEP_LIMIT = 100_000` (`Err(StepLimitExceeded)`), preventing infinite `FOR`/`NEXT` loops. | `max_steps = 4096` (divergent lower bound; safe from infinite hangs). | Fixed `13`-byte program arrays (`i += 2` / linear walk), bounded at `<= 13` steps. | Fixed `<= 13` byte slice loop, bounded. |
| **Empty Script Behavior** | **Fail-Closed:** `Err(Sa2Error::EmptyTape)` | **FAIL-OPEN (`SK-AUD-06`):** Returns `Ok(seed)` unchanged! | Fixed arrays; `idx >= len` returns `0` (`gm_vpw_key`/`gm_can_key`). | Fixed slice length check. |
| **Unknown Opcode Handling** | **Fail-Closed:** `Err(Sa2Error::UnknownOpcode)` | Returns `Err` on unknown opcodes. | **Permissive No-Op (`SK-AUD-04`):** `_ => {}` silently ignores invalid bytes (e.g. `#0` `0xB6` / `0x47`). | **Fail-Closed:** Returns `Err` on unknown opcodes. |
| **Truncated Operands / Panics** | **Fail-Closed:** Checked bounds (`Err(UnexpectedEnd)`); no `.unwrap()` panics on arbitrary scripts. | Bounded slice indexing. | Uses wrapping/checked indexing (`13`B arrays). | Returns `Err` on bad slices. |
| **Usage in `seed_key_registry`** | **Yes** (`"vag_sa2"`) | **No** (dead/duplicate public API) | **Yes** (`gm_vpw`, `gm_gmlan`, `gm_other`) | **No** (test cross-check only) |

---

## 13. Threat Model Matrix (`Section 8.8`)

| Threat Vector | Current Control & Verdict | Severity |
|---|---|---|
| Incorrect ECU profile selection / fallback to wrong algo | `ops.rs:257` requires `selected_seed_key_algo.is_some()` & `verified`; **however** `FlashPanel` lacks a Seed-Key picker (`SK-AUD-08`) and crate-layer `UdsHardwareKernelSession` defaults silently to `"bosch_me7"` (`SK-AUD-07`). | `P2` |
| Wrong security level | `bosch_edc16` claims Level `1/3` while ignoring `algo_param`; `saab_trionic7`/`trionic8` silently no-op invalid levels (`SK-AUD-03`, `SK-AUD-09`). | `P2` |
| Wrong seed length / Endianness mismatch | 16-bit engines enforce 2B BE (`security_vm_test.rs`); **however** `parse_u32_be_from_hex` accepts 2B zero-padded seeds for 32-bit engines (`SK-AUD-05`). | `P2` |
| Invalid seed / parameter / UI coercion | Invalid hex rejected cleanly; `algo_param > 255` silently wrapped (`as u8` / `& 0xFF`), `EcuToolsTab` coerces `"abc"` to `0` (`SK-AUD-03`), `honda_shindengen_*` UI passes `extra_bytes = None` (`SK-AUD-01`). | `P1` / `P2` |
| Malformed bytecode & unbounded VM resources | `Sa2SeedKey` bounds `STEP_LIMIT = 100_000` & rejects empty/unknown; `VagSa2BytecodeVm` fails open on empty script (`SK-AUD-06`), `gm_seed_key_tables` skips unknown opcodes (`SK-AUD-04`). | `P2` |
| Integer overflow / Panic propagation | Arithmetic uses wrapping ops; zero unchecked `.unwrap()` crashes in `compute_oem_seed_key` or VM loops. | `INFO` |
| Duplicate IDs / Stale metadata / Deserialization tampering | Static Rust match + slice in `seed_key_registry.rs`; `12` unique IDs verified, cannot be tampered via JSON/IPC (`seed_key_ext_test.rs`). | `INFO` |
| UI manipulation / IPC misuse / Mock-live confusion | `MockDevice` unreachable from IPC; ELM write-blocked; `allow_experimental_write` + `verified_for_live_hardware` block all real flashing (`0` bypasses). | `INFO` |
| Unsupported ECU variants (`Simos`, `Kawasaki KDS`, `Bosch EDC16`, `Nissan Hitachi`) | Unverified/placeholder math prevented from live flashing; `bosch_edc16` still selectable in `EcuToolsTab` calculator (`SK-AUD-09`). | `P2` / `P3` |
| ECU Bootloader Lockout on repeated retries (`NRC 0x35/0x36/0x37`) | `SecurityLockoutWatchdog` implemented/tested in `uds.rs`, but **not wired** into `UdsHardwareKernelSession` / `FlashEngineState` across retries (`SK-AUD-10`). | `P2` |
| Inconsistent documentation | `0/12` gate accurately disclosed in user guides, but `EcuToolsTab` Shindengen failure and missing `FlashPanel` picker undocumented (`DOC-01`, `DOC-02`). | `P2` |

---

## 14. Classified Findings (`P0–P3 & INFO`)

Full 10-field finding records are in [security-findings.md](security-findings.md):
- **`P0`: `0` findings** (no live Seed-Key or flashing bypass in shipped desktop app).
- **`P1`: `2` findings** — `SK-AUD-01` (`compute_oem_seed_key_cmd` hardcodes `extra_bytes = None`, breaking Honda Shindengen UI calculator); `SK-AUD-02` (`1/12` independent external KA vectors & `0/12` physical ECU validations).
- **`P2`: `8` findings** — `SK-AUD-03` (`algo_param` silent wrapping, T7/T8 `_ => {}`, `denso_ram_kernel` XOR contract, `bosch_edc16` ignoring level, UI `|| 0`), `SK-AUD-04` (GM live table `_ => {}` vs `GmSeedKeyBytecodeVm`), `SK-AUD-05` (`parse_u32_be_from_hex` 2B lenience), `SK-AUD-06` (`VagSa2BytecodeVm` `Ok(seed)` fail-open empty tape), `SK-AUD-07` (crate-layer kernel sessions & `attach.rs:190` / `RamKernelHardwareSession` defense gaps), `SK-AUD-08` (`FlashPanel`/`FlashReadWriteTab` missing Seed-Key UI picker), `SK-AUD-09` (synthetic `bosch_edc16`/`calculate_kds_key` & divergent `Trionic8SecurityAccess`), `SK-AUD-10` (unwired `SecurityLockoutWatchdog`).
- **`P3`: `4` findings** — `SK-AUD-11` (unregistered solvers & Simos seed-request-only), `SK-AUD-12` (zero Tauri IPC tests for calculator commands), `SK-AUD-13` (`ci-regression.yml` & `run_serial_ci_suite.sh` omitting `5` flashing test binaries), `SK-AUD-14` (zero TS UI/bridge tests for Seed-Key widgets).
- **`INFO`: `2` items** — Fail-closed `flash_commands` gates & Ostrich 2.0 isolation verified intact.

---

## 15. Known Limitations

1. **Zero Physical Hardware Validation (`0 / 12`):** No algorithm, transport, or ECU variant has been exercised against a physical vehicle ECU or bench harness in this environment.
2. **External Reference Deficit (`1 / 12`):** Only `vag_sa2` has an external upstream KA vector (`0x1a1b1c1d -> 0x6a37f02e`).
3. **Synthetic/Simulated Placeholders:** `bosch_edc16` and `KawasakiKdsProtocol::calculate_kds_key` are synthetic bench placeholders and must not be deployed to physical ECUs.
4. **Desktop Calculator Defect:** `honda_shindengen_rom` and `honda_shindengen_recovery` cannot compute keys through `EcuToolsTab` UI while `compute_oem_seed_key_cmd` passes `extra_bytes = None`.
5. **No Live-Flash Seed-Key Picker in `FlashPanel`:** UDS protocol configuration in GUI sends `{ kind: 'uds_standard' }` with no UI control for `seed_key_algo_id`, `seed_key_param`, or `security_level`.

---

## 16. Physical Validation Program Proposal (`Stage 6`)

Complete separated **Phase I (Software-Only)** and **Phase II (8-Stage Non-Destructive `0x27`-Only Physical Bench Program per ECU Profile)** are defined in [validation-roadmap.md](validation-roadmap.md). Crucially:
- Software validation **never** unlocks `verified_for_live_hardware`.
- Physical Seed-Key validation strictly forbids flash erase (`0x31 FF 00`), `0x34`, `0x36`, or writes.
- Validation is scoped strictly to individual ECU hardware/SW profiles + protocol + access level (`vag_sa2` per bytecode tape; `gm_*` per algorithm index & platform; `shindengen` per bike ROM signature; `denso` per kernel XOR mask; `trionic7`/`8` per method/level), stopping immediately after a single `NRC 0x35/0x36/0x37` without retry loops.

---

## 17. Documentation Gap Matrix (`Stage 7` — Proposed Plan Only)

A complete document-by-document change matrix across `README.md`, `docs/hardware/drivers-and-interfaces.md`, `docs/guides/{hardware-bench-validation,ecu-signoff-and-capabilities,maintenance-and-enhancement}.md`, `docs/OPEN_SOURCE_REFERENCE_INTEGRATION.md`, `docs/guides/how-to-use-id/{README,03,04}.md`, and `src/components/modals/howToUseData.ts`, along with the proposed `9`-file outline under `docs/seed-key/`, is documented in [validation-roadmap.md](validation-roadmap.md#2-documentation-gap-audit--proposed-docsseed-key-plan-stage-7). **No `docs/seed-key/` or user-guide files were created or modified during this audit.**

---

## 18. Recommended Implementation Roadmap

1. **Wave S1 (`P1`/`P2` Software Fix):** Wire `AppState.memory` into `compute_oem_seed_key_cmd`; enforce strict bounds & error returns on `algo_param`, T7/T8 levels, `denso_ram_kernel` `extra_hex`, `parse_u32_be_from_hex`, and GM opcodes; consolidate `VagSa2BytecodeVm` & `Trionic8SecurityAccess`; add Tauri IPC & Vitest/Node tests.
2. **Wave S2 (`P2` Defense & CI):** Enforce `is_seed_key_verified_for_live` inside `kivi-flashing` `KernelSession::start(Write)`, fix `attach.rs:190`, wire `SecurityLockoutWatchdog`, add guarded `FlashReadWriteTab` Seed-Key selector/status UI, and include all `15` `kivi-flashing` integration suites in CI.
3. **Wave S3 (`Stage 7` Execution):** Author `docs/seed-key/*` (8-state verification model) and synchronize existing guides once S1/S2 land.
4. **Wave S4 (`Stage 6` Execution):** Source permissive offline KATs, then run separate authorized 8-stage `0x27`-only bench validations per specific ECU profile.

---

## 19. Exact Commands Executed and Verification Results (`Stage 8`)

All verification executed strictly offline/mock with `CARGO_BUILD_JOBS=1` (`$RUSTUP_HOME`, `$CARGO_HOME`, `0` physical hardware operations):

### 19.1 Full Serial Offline CI & Packaging Suite (`bash tests/scripts/run_serial_ci_suite.sh`, `HEAD = 3ed1c8d`)

| Step | Exact Command | Exit Code | Test Count Summary | Exclusions / Ignored / Filtered Reasons |
|---|---|---|---|---|
| **1a (TS)** | `./node_modules/.bin/tsc --noEmit` | `0` | N/A (`0` TS errors) | None |
| **1b (Node)** | `npm test` (`node --test --test-concurrency=2 "src/**/*.test.ts"`) | `0` | `711` (`711` passed, `0` failed, `0` skipped, `2` suites, `28.02s`) | None |
| **1c (Vite)** | `npm run build` | `0` | Production bundle built (`5.93s`) | None |
| **2a** | `cargo check -j 1 --workspace --all-targets` | `0` | Workspace compiles (`0` errors) | None |
| **2b** | `cargo clippy -j 1 --workspace --lib --bins` | `0` | Workspace lib/bin lints clean (`0` errors) | Integration targets omitted per workspace clippy policy (`-p kivituner --all-targets` passes separately) |
| **2c** | `cargo build -j 1 --manifest-path src-tauri/Cargo.toml --bin kivituner` | `0` | Desktop binary compiled | None |
| **3 (Core/Flash/OBD)** | `cargo test -j 1 --workspace --lib` + core crates + `kivi-formats` subset + `kivi-flashing` (`seed_key_ext_test`, `security_vm_test`, `flash_safety_test`) + `kivi-protocol` (`obd_*`) | `0` | `58` Rust test suites: **`642` passed**, `0` failed, **`1` ignored**, `0` filtered | **`1` ignored** in `kivi_scanner --lib`: `rule_distiller::tests::verify_and_inspect_phase2_corpus_distilled_groups` (`Requires read-only local $ECU_MASTER_DB corpus`). Extra `kivi-flashing` tests executed in §19.2. |
| **4 (Scanner Synthetic)** | `cargo test -j 1 -p kivi-scanner` Phase 1D.1–1D.4 & Phase 2/2A/2B suites (explicit `--skip` on local corpus tests) | `0` | `26` suites: **`94` passed**, `0` failed, **`3` ignored**, **`13` filtered** | **`3` `#[ignore]`**: `local_corpus_a2l_vs_xdf_and_kp_v3_vs_ols_fidelity`, `local_corpus_damos_and_ols_differential_gates`, `local_corpus_confirmed_15dim_differential_gate`. **`13` `--skip` filtered**: `damos_parse_test` (`1`), `damos_wave2_parity_test` (`1`), `pair_verify_detailed_test` (`1`), `definition_compatibility_test` (`1`), `map_confirmation_test` (`1`), `mcu_verification_test` (`1`), `phase1d2_strict_rule_matching_test` (`2`), `rom_identity_test` (`5`) — external proprietary corpus tests excluded by CI offline policy. |
| **5 (Tauri Backend)** | `cargo test -j 1 -p kivituner` (`15` backend suites, skipping `real_corpus_k64_and_suzuki_variant_gates` in `phase1d1_safety_gates_test`) | `0` | `15` suites: **`97` passed**, `0` failed, `0` ignored, **`1` filtered** | **`1` `--skip` filtered**: `real_corpus_k64_and_suzuki_variant_gates` (external proprietary ROM corpus test). |
| **6a (Linux Setup)** | `python3 packaging/linux/test_kivituner_setup.py -v` & `--self-check` | `0` | `4` passed, `0` failed + CLI self-check OK | Isolated temp prefix |
| **6b (Win Payload)** | `CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu PYTHONPATH=scripts/packaging python3 scripts/packaging/test_build_win_payload.py -v` | `0` | `1` passed, `0` failed | Host cross-target stub test |
| **6c (E2E Web)** | `python3 tests/e2e/playwright_release_audit.py` | `0` | **`24 / 24` assertions true**, `0` console/page errors | Runs against Vite preview server (browser mode; Tauri IPC not mounted) |

### 19.2 Exhaustive Seed-Key, Security & Flashing Crate Suite Run (`HEAD = 3ed1c8d`)

Executed serially across **all `15` integration test binaries in `crates/kivi-flashing/tests/` + `--lib`** and **`5` `kivituner` security/flash suites** (`0` failures, `0` ignored, `0` filtered):

| Package & Target | Exact Command Summary | Passed | Failed | Ignored / Filtered |
|---|---|---:|---:|---:|
| `kivi-flashing --lib` | `cargo test -j 1 -p kivi-flashing --lib -- --test-threads=1` | 36 | 0 | 0 / 0 |
| `kivi-flashing` (`15` tests/*.rs) | `--test seed_key_ext_test` (`2`), `security_vm_test` (`16`), `sa2_seed_key_test` (`13`), `flash_safety_test` (`14`), `flash_engine_test` (`20`), `flash_writer_test` (`23`), `honda_nissan_test` (`26`), `protocol_uds_canfd_test` (`36`), `ecu_capabilities_test` (`1`), `simos_uds_protocol_test` (`1`), `flashing_core_test` (`14`), `honda_bike_probe_test` (`14`), `reference_flasher_logic_test` (`21`), `uds_dump_test` (`20`), `uds_pid_ext_test` (`1`) | **222** | 0 | 0 / 0 |
| `kivituner` security/flash (`5` suites) | `--test flash_commands_test` (`22`), `e2e_ecu_flash_lifecycle_test` (`3`), `ostrich_safety_boundary_test` (`2`), `security_hardening_test` (`3`), `wave1_safety_test` (`2`) | **32** | 0 | 0 / 0 |

---

## 20. Protected-File Hash Verification

Every protected/authorized file matches its Stage 0 SHA-256 baseline identically (`9 / 9` unchanged):

| File | SHA-256 Hash (`Stage 0` == `Stage 8 Final`) |
|---|---|
| `ROADMAP.md` | `2ce0b2020dfbfed763f578ab17bdc38f5a8e793181000a0c905930b0f0d470de` |
| `Cargo.toml` | `6975c3c773fbdc4fa259a18e6784b85096c37dea9768c90610ab2e6fc6e699da` |
| `Cargo.lock` | `55fda6d54dc38123e1436393578641fefdc531ecaadd716e99d2d1fc4548cc74` |
| `package.json` | `b1e8d487c5b7222ca9d4e54fd7d4b9f5820822e7715d19de4776535559a9f7c4` |
| `package-lock.json` | `ceda408aed0390320d1f0cc8afa2f1fc9a01cf277e53098d61fd8a788111bdcf` |
| `crates/kivi-scanner/src/rom_identity.rs` | `ccd166fa6ddf4f0f2fbffcb8bb783514d58d6d2c4a0847f47ce12d428af4dcd9` |
| `crates/kivi-scanner/src/ecu_fingerprint.rs` | `38122963d5aa3f0790b9a7bdb6700825ae17dade10556ecd6977c468e296a174` |
| `crates/kivi-scanner/src/ecu_families_ext.rs` | `af76331afaa8d499969dfc80c47280c2441316eeeb29127c1c4c9e752aa26cb0` |
| `crates/kivi-scanner/src/mcu_arch.rs` | `3dc0a7c17765a177e06c6ede06645ab0765ca0b9698957747e7501eafc68a3ab` |

---

## 21. Final Git State & Deliverable Classification (`Section 14`)

- **Existing work committed in Stage 1 (`5` commits):** `ea8e64d`, `76a182f`, `a00d43a`, `61801d6`, `23936b3`.
- **Repository organization committed in Stage 4 (`2` commits):** `40f0bd9` (`docs/report` consolidation), `3ed1c8d` (`tests/` organization & fixture renames).
- **Seed-Key audit deliverables created in Stage 8 (placed outside `docs/report/` under `docs/security/seed-key-audit/` per user instruction and left uncommitted per no-auto-commit discipline):** The `6` Markdown deliverables under `docs/security/seed-key-audit/` (`?? docs/security/` in `git status --short`).
- *(Note: `docs/report/README.md` & `docs/report/hardware/README.md` from `40f0bd9` were intentionally left unmodified per user direction to keep `docs/report/` untouched.)*
- **Tracked modified / staged files:** `0` modified tracked files, `0` staged files.
- **Ignored artifacts (`git status --short --ignored`):** Standard build/environment outputs (`dist/`, `target/`, `node_modules/`, `docs/migration/`, `docs/superpowers/`, `research/`, OS/IDE artifacts) remain ignored cleanly and unperturbed.

---

## 22. Explicit No-Physical-Hardware-Validation Statement & Acceptance Gates (`Section 13`)

> **EXPLICIT DECLARATION:** **No physical ECU, vehicle bus, J2534 cable, OpenPort 2.0 adapter, SocketCAN bus, DoIP gateway, or K-Line hardware validation was performed during this task.** All **`12 / 12`** registered Seed-Key engines remain at **`verified_for_live_hardware: false`**, and all shipped hardware targets remain **`ExperimentalUntested`**. Software and virtual-ECU passes do **not** validate physical ECU behavior.

| Gate ID | Acceptance Gate | Verdict | Evidence / Justification |
|---|---|---|---|
| `GIT-01` | Existing work fully inventoried | `PASS` | Stage 0 recorded all `96` modified + `68` untracked non-ignored files (`164` total) cleanly. |
| `GIT-02` | Existing changes reviewed before staging | `PASS` | `git diff --check`, secret scan, and protected hash verification ran before staging. |
| `GIT-03` | Existing completed work committed first | `PASS` | Committed in `5` logical commits (`ea8e64d..23936b3`) before Stage 2/5 work. |
| `GIT-04` | No destructive Git operation | `PASS` | Zero `reset --hard`, `clean`, destructive `checkout`/`restore`, `stash`, `amend`, or push executed. |
| `GIT-05` | Protected files unchanged | `PASS` | `9/9` protected SHA-256 digests unchanged from Stage 0 through Stage 8. |
| `REP-01` | All legitimate reports inventoried | `PASS` | `118` reports inventoried across `reports/`, `docs/reports/`, and `docs/guides/`. |
| `REP-02` | Reports consolidated under `docs/report/` | `PASS` | `118` reports migrated cleanly under `docs/report/`; path-pinned `docs/migration/`, `docs/superpowers/`, and `research/` documented as exceptions. |
| `REP-03` | SHA-256 migration verification | `PASS` | `118/118` hashes verified identical; `0` collisions ([report-migration-manifest.md](../../report/report-migration-manifest.md)). |
| `REP-04` | No historical report lost or overwritten | `PASS` | Zero files lost or overwritten; legacy scorecards preserved intact. |
| `TEST-01` | Test inventory complete | `PASS` | Inventoried `266` `.rs` integration, `62` inline `#[cfg(test)]`, `95` TS tests, `2` packaging scripts, `1` Playwright E2E script. |
| `TEST-02` | Root `tests/` structure established where safe | `PASS` | `tests/{README.md,fixtures,e2e,scripts,integration,regression,architecture,safety}` established. |
| `TEST-03` | Cargo test discovery preserved | `PASS` | All `crates/*/tests/` & `src-tauri/tests/` preserved; `Cargo.toml` unchanged. |
| `TEST-04` | Vitest and Playwright discovery preserved | `PASS` | `npm test` (`711/711`) & `playwright_release_audit.py` (`24/24`) pass cleanly. |
| `TEST-05` | CI test coverage preserved | `PASS` | `.github/workflows/ci-regression.yml` parity + `run_serial_ci_suite.sh` pass (`0` failures); missing extra `kivi-flashing` tests noted as `SK-AUD-13`. |
| `TEST-06` | Repository organization committed separately | `PASS` | Committed cleanly in `40f0bd9` & `3ed1c8d`. |
| `SK-01` | All Seed-Key algorithms inventoried | `PASS` | `12` registered + `4` unregistered + `5` parallel/duplicate/partial items documented. |
| `SK-02` | Full registry and production call graph traced | `PASS` | Full UI -> TS -> IPC -> Rust -> VM -> Transport trace in [call-graph.md](call-graph.md). |
| `SK-03` | Live hardware gate traced to actual enforcement | `PASS` | Traced to `attach.rs:171` and `ops.rs:235-275`; crate-layer omission (`SK-AUD-07`) reported. |
| `SK-04` | Mock/live separation audited | `PASS` | Audited all `Device` impls (`is_mock()`), IPC surface, and `VirtualUdsEcuDevice`/`VirtualEcuSimulator`. |
| `SK-05` | Offline known-answer test quality assessed | **`PASS_WITH_LIMITATIONS`** | Assessed all suites honestly: **`1/12`** has an independent external KA vector (`vag_sa2`); remainder rely on self-referential/structural tests or simulated math. |
| `SK-06` | VM security assessed | `PASS` | Assessed `Sa2SeedKey`, `VagSa2BytecodeVm`, `gm_seed_key_tables`, and `GmSeedKeyBytecodeVm`. |
| `SK-07` | Security findings classified | `PASS` | Classified `0 P0`, `2 P1`, `8 P2`, `4 P3`, `2 INFO` in [security-findings.md](security-findings.md). |
| `SK-08` | Physical validation program proposed | `PASS` | 8-stage `0x27`-only bench validation + software track designed in [validation-roadmap.md](validation-roadmap.md). |
| `DOC-01` | Existing documentation audited | `PASS` | Audited `README.md`, `drivers-and-interfaces.md`, `hardware-bench-validation.md`, `ecu-signoff-and-capabilities.md`, `how-to-use-id/*`, and `howToUseData.ts`. |
| `DOC-02` | Dedicated technical documentation plan prepared | `PASS` | Proposed `9`-file `docs/seed-key/` architecture & documentation change matrix without modifying guides. |
| `SAFE-01` | No physical ECU operations performed | `PASS` | Strictly offline/mock execution; no hardware bus access attempted. |
| `SAFE-02` | No Seed-Key live gate weakened | `PASS` | `allow_experimental_write` default `false`, `12/12` `verified_for_live_hardware: false`, `ops.rs`/`attach.rs` untouched. |
| `SAFE-03` | No unverified hardware claims | `PASS` | Explicit `0/12` hardware-verified & `ExperimentalUntested` disclosures throughout. |
| `SAFE-04` | No production Seed-Key code modified | `PASS` | Zero edits under `crates/kivi-flashing/`, `src-tauri/src/`, or `src/`. |
| `SAFE-05` | No protected manifest modified | `PASS` | Zero edits to `Cargo.toml`, `Cargo.lock`, `package.json`, `package-lock.json`, `ROADMAP.md`, or scanner identity files. |
