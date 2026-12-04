# Seed-Key Wave S1 — Correctness, Integration & Defense-in-Depth Remediation Report

**Repository:** `kiviTuner`  
**Baseline HEAD:** `3ed1c8dc75b0f6a34435d1c91f1a6d9291b3bf31` (`main`)  
**Working Tree Policy:** Uncommitted cleanly for user review (`0` automatic commits, `0` protected file edits, `0` live physical ECU executions)  
**Verdict:** **`WAVE_S1_PASS_WITH_LIMITATIONS`**

---

## 1. Executive Summary & Preserved Safety Invariants

Seed-Key Wave S1 executed controlled correctness, IPC ROM binding, parser strictness, VM deduplication, crate-layer defense-in-depth, test/CI expansion, and documentation remediation without enabling live ECU programming or modifying protected manifests/scanners:

1. **`12 / 12` registered Seed-Key algorithms remain `verified_for_live_hardware: false`.**
2. **`allow_experimental_write` remains `false` by default** and ELM327 transports remain hard-blocked from write operations.
3. **Zero physical ECU hardware communication** was performed; all protocol and transport tests used offline/in-memory mock doubles (`MockDevice`, `VirtualUdsEcuDevice`, `CountingLiveStub`, `LiveKLineStub`, `happy-dom` IPC doubles).
4. **All `9 / 9` protected manifests/scanner files** and read-only external reference directories remained byte-identical against [BASELINE.md](./BASELINE.md).

---

## 2. Stage-by-Stage Remediation Summary (`Stages 0–8`)

| Stage | Target Finding(s) | Implemented Changes & Decisions | Primary Modified / Created Files |
|---|---|---|---|
| **0** | Baseline lock | Verified clean baseline (`3ed1c8d`), protected SHA-256 digests (`9/9`), and read-only reference semantics (`ecu_engine_rust`, `sa2_seed_key` MIT). | [BASELINE.md](./BASELINE.md) |
| **1** | `SK-AUD-01` | Made `compute_oem_seed_key_cmd` ROM-aware via `State<'_, AppState>` (`compute_oem_seed_key_inner`): acquires `documents -> memory` in canonical workspace lock order only for `algorithm_requires_rom` engines (`honda_shindengen_rom`, `honda_shindengen_recovery`), checks optional `expected_doc_id` and `expected_rom_revision`, borrows `mem.as_slice()` zero-copy, and **never** accepts raw ROM bytes from frontend IPC. Exposed `requires_rom` metadata + strict size/offset errors (`ShindengenSeedKeyEngine::compute_recovery_key`). | `src-tauri/src/commands/ecu_tools.rs`, `crates/kivi-flashing/src/seed_key_registry.rs`, `src/lib/bridge/ecuToolsBridge.ts`, `src/components/modals/workbench/EcuToolsTab.tsx` |
| **2** | `SK-AUD-03`, `SK-AUD-04`, `SK-AUD-05` | • Removed silent truncations (`algo_param as u8`, `& 0xFF`) using `u8::try_from`.<br>• Added `try_gm_vpw_key` / `try_gm_can_key` returning `Err` on unknown opcodes (e.g. `#0`, GMLAN `#252..255`, GM-Other `#252..254`) and out-of-range indices.<br>• Added `try_calculate_trionic7_access_key` (`0..=4`) and `try_calculate_trionic8_access_key` (`0x01`, `0xFB`, `0xFD`; rejects `0` & invalid levels).<br>• Removed silent `0x6703` fallback and loose hex width in `denso_ram_kernel` (now requires explicit `4` or `8` ASCII hex digits).<br>• Made `parse_u32_be_from_hex` strict 4-byte BE (no 2-byte zero-padding) and tightened `parse_hex_bytes` against unary `+` / double `0x0x`.<br>• Relabeled `bosch_edc16` as simulated single-mode transform (`algo_param != 0` rejected).<br>• Replaced UI `parseInt(algoIndex, 10) || 0` with `parseSeedKeyAlgoIndex` + `getSeedKeyUiContract`. | `crates/kivi-flashing/src/seed_key_registry.rs`, `crates/kivi-flashing/src/gm_seed_key_tables/mod.rs`, `crates/kivi-flashing/src/oem_checksum_crypto/legacy_misc.rs`, `src/lib/bridge/ecuToolsBridge.ts`, `src/components/modals/workbench/EcuToolsTab.tsx` |
| **3** | `SK-AUD-06` | Unified `VagSa2BytecodeVm::execute` directly onto canonical `Sa2SeedKey::with_step_limit(self.max_steps)` while preserving `pub max_steps: usize` (`4096` default) and `Result<u32, &'static str>` public API; empty scripts now return `Err` consistently. Added tests covering the second published MIT upstream vector (`0xA04EB1ED -> 0x3C7876D8`), `FOR 0`, `SUB` borrow + `BCC`, `BRA` bounds, unmatched `NEXT`, and custom step limits. | `crates/kivi-flashing/src/sa2_seed_key.rs`, `crates/kivi-flashing/src/bytecode_security_vm.rs`, `crates/kivi-flashing/tests/security_vm_test.rs`, `crates/kivi-flashing/tests/sa2_seed_key_test.rs` |
| **4** | `SK-AUD-07` | Added crate-level `!is_mock()` defense-in-depth checks at the top of `UdsHardwareKernelSession::start` (`Write`/`ReadModifyWrite` checking `is_seed_key_verified_for_live`), `HondaKLineKernelSession::start` (`Write`/`ReadModifyWrite` for Shindengen & Keihin), and `RamKernelHardwareSession::start` (writes and non-empty RAM payload downloads). Rejects `KernelError::UploadRejected` **before** transmitting any wire frames while keeping diagnostic reads and `MockDevice` tests working. | `crates/kivi-flashing/src/hardware_kernel_session.rs`, `crates/kivi-flashing/src/specialized_kernel_sessions.rs`, `crates/kivi-flashing/tests/seed_key_ext_test.rs` |
| **5** | `SK-AUD-09`, `SK-AUD-10`, `attach.rs:190` | • Unified `Trionic8SecurityAccess` onto `SaabTrionicSecurityAndChecksum` (`try_calculate_access_key` + `calculate_access_key`).<br>• Tagged `KawasakiKdsProtocol::KDS_KEY_IS_SIMULATED_PLACEHOLDER = true` and `bosch_edc16` as simulated/placeholder transforms.<br>• Updated `attach.rs` (`HondaShindengenKLine`) to track `"honda_shindengen_rom"` when an active workspace ROM is attached so write preflight reports explicit unverified-algo rejection while diagnostic `Read` remains functional even on non-mock read transports.<br>• Audited `SecurityLockoutWatchdog` and kept it standalone rather than forcing hardcoded `3 attempts / 600s` assumptions onto all UDS sessions (`UdsHardwareKernelSession` already aborts immediately on `0x35`/`0x36`/`0x37` NRCs without retries). | `crates/kivi-flashing/src/specialized_flasher.rs`, `crates/kivi-flashing/src/uds.rs`, `src-tauri/src/flash_commands/attach.rs` |
| **6** | `SK-AUD-12`, `SK-AUD-13`, `SK-AUD-14` | • Added Tauri IPC Seed-Key & Shindengen attach integration suite (`4` tests).<br>• Added TypeScript bridge unit suite (`5` tests) and happy-dom React component integration suite (`2` tests) covering `EcuToolsTab.tsx` and `FlashSafetyFlightCard.tsx`.<br>• Added `sa2_seed_key_test`, `honda_nissan_test`, `protocol_uds_canfd_test`, `flash_engine_test`, `flash_writer_test`, and `ecu_tools_seed_key_test` into both CI and the serial verification script. | `src-tauri/tests/ecu_tools_seed_key_test.rs`, `src/lib/bridge/ecuToolsBridge.test.ts`, `src/components/modals/workbench/ecuToolsAndFlashSafety.test.ts`, `.github/workflows/ci-regression.yml`, `tests/scripts/run_serial_ci_suite.sh` |
| **7** | `SK-AUD-08` | Evaluated `FlashPanel.tsx`, `FlashReadWriteTab.tsx`, and `FlashSafetyFlightCard.tsx`. Decision: **`DO_NOT_IMPLEMENT` / `IMPLEMENTATION_REQUIRES_SEPARATE_AUTHORIZATION`** — intentionally withheld interactive Seed-Key selector/unlock controls from the live Flash UI while `0/12` algorithms have physical bench verification (pinned via DOM assertion in `ecuToolsAndFlashSafety.test.ts`). | Review decision documented here & in `validation-roadmap.md` |
| **8** | Protocol doc fix | Added dated Wave S1 Technical Addendum (§4) and inline safety note in `validation-roadmap.md` clarifying that `0x27`, `0x10`, and `0x11` mutate ECU state (not passive read-only), lockout limits/timers vary by OEM, and Flash UI selector addition is withheld pending physical bench sign-off. | [validation-roadmap.md](../validation-roadmap.md) |

---

## 3. Final Offline / Mock Verification Results (`bash tests/scripts/run_serial_ci_suite.sh`, Exit `0`)

All commands ran serially after the final code/doc edits (`CARGO_BUILD_JOBS=1`, `-j 1`, `--test-threads=1`):

1. **Frontend & Packaging:**
   - `./node_modules/.bin/tsc --noEmit`: **`0` errors**
   - `npm test` (`node --test "src/**/*.test.ts"`): **`718 / 718` passed (`3` suites, `0` failed, `0` skipped)** — includes `5` new tests in `ecuToolsBridge.test.ts` and `2` new tests in `ecuToolsAndFlashSafety.test.ts`.
   - `npm run build`: **passed**
   - `packaging/linux/test_kivituner_setup.py`: **`4 / 4` OK**; `kivituner-setup --self-check`: **OK**; `test_build_win_payload.py`: **`1 / 1` OK**; `tests/e2e/playwright_release_audit.py`: **passed (`console_errors: []`, `page_errors: []`)**.
2. **Rust Build & Static Checks:**
   - `cargo check -j 1 --workspace --all-targets`: **passed**
   - `cargo clippy -j 1 --workspace --lib --bins`: **passed**
   - `cargo build -j 1 --manifest-path src-tauri/Cargo.toml --bin kivituner`: **passed**
3. **Key Seed-Key, Flashing & Tauri Integration Test Binaries (verbatim counts from final serial run):**
   - `kivi-flashing --lib`: **`36` passed, `0` failed**
   - `kivi-flashing --test flash_engine_test`: **`20` passed, `0` failed** *(newly CI-wired)*
   - `kivi-flashing --test flash_safety_test`: **`14` passed, `0` failed**
   - `kivi-flashing --test flash_writer_test`: **`23` passed, `0` failed** *(newly CI-wired)*
   - `kivi-flashing --test honda_nissan_test`: **`26` passed, `0` failed** *(newly CI-wired)*
   - `kivi-flashing --test protocol_uds_canfd_test`: **`36` passed, `0` failed** *(newly CI-wired)*
   - `kivi-flashing --test sa2_seed_key_test`: **`14` passed, `0` failed** *(newly CI-wired; +1 boundary/vector suite)*
   - `kivi-flashing --test security_vm_test`: **`16` passed, `0` failed**
   - `kivi-flashing --test seed_key_ext_test`: **`4` passed, `0` failed** *(+2 strict/crate-guard suites)*
   - `kivituner --lib`: **`28` passed, `0` failed**
   - `kivituner --test ecu_tools_seed_key_test`: **`4` passed, `0` failed** *(new)*
   - `kivituner --test flash_commands_test`: **`22` passed, `0` failed**
   - `kivituner --test e2e_ecu_flash_lifecycle_test`: **`3` passed, `0` failed**
   - `kivituner --test ostrich_safety_boundary_test`: **`2` passed, `0` failed**
   - *(All remaining offline crates, `kivi-protocol` PTY suites, `kivi-scanner` synthetic gates with expected `--skip` / `#[ignore]` corpus exclusions when offline dataset/host filters apply, and remaining `kivituner` command suites passed `0` failures in gates 3–5.)*

---

## 4. Protected File SHA-256 Integrity Check (`9 / 9` Unchanged)

| Protected File | SHA-256 Digest (`BASELINE.md` & Post-Wave S1 Match) |
|---|---|
| `ROADMAP.md` | `2ce0b2020dfbfed763f578ab17bdc38f5a8e793181000a0c905930b0f0d470de` |
| `Cargo.toml` | `6975c3c773fbdc4fa259a18e6784b85096c37dea9768c90610ab2e6fc6e699da` |
| `Cargo.lock` | `55fda6d54dc38123e1436393578641fefdc531ecaadd716e99d2d1fc4548cc74` |
| `package.json` | `b1e8d487c5b7222ca9d4e54fd7d4b9f5820822e7715d19de4776535559a9f7c4` |
| `package-lock.json` | `ceda408aed0390320d1f0cc8afa2f1fc9a01cf277e53098d61fd8a788111bdcf` |
| `crates/kivi-scanner/src/mcu_arch.rs` | `3dc0a7c17765a177e06c6ede06645ab0765ca0b9698957747e7501eafc68a3ab` |
| `crates/kivi-scanner/src/ecu_fingerprint.rs` | `38122963d5aa3f0790b9a7bdb6700825ae17dade10556ecd6977c468e296a174` |
| `crates/kivi-scanner/src/ecu_families_ext.rs` | `af76331afaa8d499969dfc80c47280c2441316eeeb29127c1c4c9e752aa26cb0` |
| `crates/kivi-scanner/src/rom_identity.rs` | `ccd166fa6ddf4f0f2fbffcb8bb783514d58d6d2c4a0847f47ce12d428af4dcd9` |

---

## 5. Remaining Limitations & Verdict Basis (`WAVE_S1_PASS_WITH_LIMITATIONS`)

Wave S1 closed every targeted software correctness, ROM-binding, parser/parameter, VM consistency, crate-layer live-guard, CI, and documentation accuracy defect verified in `SEED_KEY_COMPREHENSIVE_AUDIT` without regressions. The verdict carries explicit **`WITH_LIMITATIONS`** qualifiers by design:
1. **`0 / 12` physical ECU hardware sign-off (`verified_for_live_hardware: false`):** Live hardware unlocks/flashes remain blocked until separate physical `0x27`-only bench captures exist per target ECU profile.
2. **Limited external known-answer vectors beyond `vag_sa2` (`2` published upstream vectors):** All synthetic/bench transforms (`bosch_edc16`, `KawasakiKdsProtocol::calculate_kds_key`) remain explicitly marked simulated placeholders.
3. **Standalone `SecurityLockoutWatchdog` & withheld Flash UI Seed-Key selector:** Retained offline/deferred intentionally until per-ECU retry/timer calibration and profile promotion are authorized.
