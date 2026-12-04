# Post-Wave S1 Review, Git Preservation & Verification Baseline (`Stage 0`)

**Repository:** `kiviTuner`  
**Active Branch / HEAD:** `main` @ `3ed1c8dc75b0f6a34435d1c91f1a6d9291b3bf31` (`test(repo): organize shared test infrastructure`)  
**Previous Wave S1 Verdict Verified:** `WAVE_S1_PASS_WITH_LIMITATIONS`  
**Stage 0 Commit Status:** **UNCOMMITTED BY POLICY (`0` staged files, `0` auto-commits)** — awaiting explicit user approval per Candidate Commit Plan below.

---

## 1. Repository State Audit (Pre-Stage 1 Baseline)

- **Staged Changes (`git diff --cached --stat`):** None (`0` files).
- **Modified Tracked Files (`18` files, `+823 / -253` lines):** Every single file corresponds to Wave S1 remediation or CI test wiring; no unrelated user changes outside Wave S1 were altered or overwritten.
- **Untracked New Paths:**
  - `src-tauri/tests/ecu_tools_seed_key_test.rs`
  - `src/lib/bridge/ecuToolsBridge.test.ts`
  - `src/components/modals/workbench/ecuToolsAndFlashSafety.test.ts`
  - `docs/security/seed-key-audit/` (`SEED_KEY_COMPREHENSIVE_AUDIT.md`, `algorithm-coverage-matrix.md`, `call-graph.md`, `security-findings.md`, `test-coverage-matrix.md`, `validation-roadmap.md`, `remediation/BASELINE.md`, `remediation/SEED_KEY_WAVE_S1_REMEDIATION.md`, `remediation/POST_WAVE_S1_REVIEW.md`)
- **Location Check vs `.gitignore`:** Confirmed `.gitignore` ignores `docs/reports/` and `reports/`, **not** `docs/security/` and **not** `docs/report/` (checked with `git check-ignore -v`). All Seed-Key audit & remediation docs remain preserved under `docs/security/seed-key-audit/`.
- **Read-Only External Corpus Baseline (`$ECU_MASTER_DB`):** Git `HEAD` = `84a25f59ed431d2eca295e4ec9bb798fda27328c` (`0` modified tracked files, `20` pre-existing untracked corpus paths present before Post-Wave S1 Stage 1).

---

## 2. Protected File Integrity Check (`9 / 9` Exact Match)

| Protected File | Baseline SHA-256 | Current Stage 0 SHA-256 | Status |
|---|---|---|---|
| `ROADMAP.md` | `2ce0b2020dfbfed763f578ab17bdc38f5a8e793181000a0c905930b0f0d470de` | `2ce0b2020dfbfed763f578ab17bdc38f5a8e793181000a0c905930b0f0d470de` | **UNCHANGED** |
| `Cargo.toml` | `6975c3c773fbdc4fa259a18e6784b85096c37dea9768c90610ab2e6fc6e699da` | `6975c3c773fbdc4fa259a18e6784b85096c37dea9768c90610ab2e6fc6e699da` | **UNCHANGED** |
| `Cargo.lock` | `55fda6d54dc38123e1436393578641fefdc531ecaadd716e99d2d1fc4548cc74` | `55fda6d54dc38123e1436393578641fefdc531ecaadd716e99d2d1fc4548cc74` | **UNCHANGED** |
| `package.json` | `b1e8d487c5b7222ca9d4e54fd7d4b9f5820822e7715d19de4776535559a9f7c4` | `b1e8d487c5b7222ca9d4e54fd7d4b9f5820822e7715d19de4776535559a9f7c4` | **UNCHANGED** |
| `package-lock.json` | `ceda408aed0390320d1f0cc8afa2f1fc9a01cf277e53098d61fd8a788111bdcf` | `ceda408aed0390320d1f0cc8afa2f1fc9a01cf277e53098d61fd8a788111bdcf` | **UNCHANGED** |
| `crates/kivi-scanner/src/mcu_arch.rs` | `3dc0a7c17765a177e06c6ede06645ab0765ca0b9698957747e7501eafc68a3ab` | `3dc0a7c17765a177e06c6ede06645ab0765ca0b9698957747e7501eafc68a3ab` | **UNCHANGED** |
| `crates/kivi-scanner/src/ecu_fingerprint.rs` | `38122963d5aa3f0790b9a7bdb6700825ae17dade10556ecd6977c468e296a174` | `38122963d5aa3f0790b9a7bdb6700825ae17dade10556ecd6977c468e296a174` | **UNCHANGED** |
| `crates/kivi-scanner/src/ecu_families_ext.rs` | `af76331afaa8d499969dfc80c47280c2441316eeeb29127c1c4c9e752aa26cb0` | `af76331afaa8d499969dfc80c47280c2441316eeeb29127c1c4c9e752aa26cb0` | **UNCHANGED** |
| `crates/kivi-scanner/src/rom_identity.rs` | `ccd166fa6ddf4f0f2fbffcb8bb783514d58d6d2c4a0847f47ce12d428af4dcd9` | `ccd166fa6ddf4f0f2fbffcb8bb783514d58d6d2c4a0847f47ce12d428af4dcd9` | **UNCHANGED** |

---

## 3. Diff vs Remediation Report Reconciliation (`SEED_KEY_WAVE_S1_REMEDIATION.md`)

All Wave S1 runtime & documentation claims match the inspected diff and safety scan (`0` matches for `verified_for_live_hardware:\s*true` across `crates/`, `src-tauri/`, `src/`):
- **SK-AUD-01 (`compute_oem_seed_key_cmd` / `AppState`):** `ecu_tools.rs` locks `documents -> memory` in canonical order, validates `expected_doc_id` and `expected_rom_revision`, borrows `&[u8]` zero-copy only for `algorithm_requires_rom` (`honda_shindengen_rom`, `honda_shindengen_recovery`), and rejects raw ROM uploads from frontend.
- **SK-AUD-03 / 04 / 05 (Parsers, bounds & opcodes):** `gm_seed_key_tables/mod.rs` (`try_gm_vpw_key`, `try_gm_can_key`), `legacy_misc.rs` (`try_calculate_trionic7_access_key`, `try_calculate_trionic8_access_key`), `seed_key_registry.rs` (`u8::try_from`, 4-byte `parse_u32_be_from_hex`, ASCII-hex `parse_hex_bytes`, explicit `denso_ram_kernel` XOR key width without `0x6703` fallback, `bosch_edc16` single-mode `algo_param == 0` guard), `ecuToolsBridge.ts` (`parseSeedKeyAlgoIndex`), and `EcuToolsTab.tsx` match report claims 1:1.
- **SK-AUD-06 (SA2 VM unification):** `VagSa2BytecodeVm::execute` delegates directly to `Sa2SeedKey::with_step_limit(self.max_steps)` and rejects empty scripts consistently.
- **SK-AUD-07 / 09 / 10 (Live crate guards & placeholders):** `UdsHardwareKernelSession::start`, `HondaKLineKernelSession::start`, and `RamKernelHardwareSession::start` enforce `!is_mock()` before wire TX; `Trionic8SecurityAccess` delegates to `SaabTrionicSecurityAndChecksum`; `KawasakiKdsProtocol::KDS_KEY_IS_SIMULATED_PLACEHOLDER = true` and `SecurityLockoutWatchdog` standalone status are clearly documented; `attach.rs` preserves diagnostic read attach for `HondaShindengenKLine` while marking `honda_shindengen_rom` when ROM is loaded.
- **SK-AUD-08 & Roadmap Addendum:** `FlashPanel.tsx` and `FlashReadWriteTab.tsx` remain untouched (no interactive live Seed-Key selector exposed); `validation-roadmap.md` includes the dated Wave S1 Addendum clarifying active state mutation of `0x27`/`0x10`/`0x11`.
- **Stage 0 Regression Finding:** `0` regressions introduced by Wave S1.

---

## 4. Reproduced Stage 0 Test Results & Execution Mode Classification

All Wave S1 commands were re-run fresh in Stage 0 (`exit 0`, zero failures):

| Suite / Command | Passed / Failed / Ignored | Execution Mode Classification |
|---|---:|---|
| `./node_modules/.bin/tsc --noEmit` | `0` errors | Offline static TypeScript check |
| `npm test` (`node --test "src/**/*.test.ts"`) | **`718 / 0 / 0`** (`3` top-level `describe` suites) | Offline unit fixtures + `happy-dom` / `installMockTauriIpc` DOM doubles |
| `kivi-flashing --lib` | **`36 / 0 / 0`** | Offline framing math + `MockDevice` / loopback PTY tests |
| `kivi-flashing --test flash_engine_test` | **`20 / 0 / 0`** | `MockDevice` + `MockKernelSession` lifecycle doubles |
| `kivi-flashing --test flash_safety_test` | **`14 / 0 / 0`** | Offline pure policy unit fixtures |
| `kivi-flashing --test flash_writer_test` | **`23 / 0 / 0`** | Offline UDS frame layout & interlock fixtures |
| `kivi-flashing --test honda_nissan_test` | **`26 / 0 / 0`** | Offline K-Line/Hitachi synthetic fixtures |
| `kivi-flashing --test protocol_uds_canfd_test` | **`36 / 0 / 0`** | Offline ISO 14229/15765 synthetic frame & watchdog fixtures |
| `kivi-flashing --test sa2_seed_key_test` | **`14 / 0 / 0`** | Offline SA2 bytecode fixtures (2 published MIT KATs + boundary cases) |
| `kivi-flashing --test security_vm_test` | **`16 / 0 / 0`** | Offline Feistel & GM/SA2 bytecode VM fixtures |
| `kivi-flashing --test seed_key_ext_test` | **`4 / 0 / 0`** | Offline registry validation + `CountingLiveStub` non-mock guard test |
| `kivituner --lib` | **`28 / 0 / 0`** | Offline Tauri inner command/state unit tests + mock device tests |
| `kivituner --test ecu_tools_seed_key_test` | **`4 / 0 / 0`** | Offline `AppState` IPC fixtures + `LiveKLineStub` non-mock session test |
| `kivituner --test flash_commands_test` | **`22 / 0 / 0`** | `MockDevice` / `LiveStubDevice` / `MockKernelSession` safety-gate doubles |
| `kivituner --test e2e_ecu_flash_lifecycle_test` | **`3 / 0 / 0`** | `VirtualUdsEcuDevice` in-memory ECU simulator (mock lifecycle) |
| `kivituner --test ostrich_safety_boundary_test` | **`2 / 0 / 0`** | `MockOstrichTransport` serial loopback double |

> **Zero** Stage 0 tests touch physical hardware or the external `$ECU_MASTER_DB` corpus.

---

## 5. Candidate Commit Plan (Awaiting Explicit User Approval)

**Do NOT combine Wave S1 remediation with Post-Wave S1 corpus/integration commits.** Current Wave S1 files split cleanly into three logical candidate commits:

### Candidate Commit W1 — Seed-Key Runtime Hardening, ROM IPC Binding & Defense-in-Depth
- **Suggested Message:** `fix(seed-key,flashing): enforce ROM workspace binding, strict parsing, SA2 unification, and live kernel guards`
- **Diff Summary:** `13` modified runtime source files (out of `18` modified tracked files total)
- **File List (with Stage 0 SHA-256):**
  - `crates/kivi-flashing/src/seed_key_registry.rs` (`6b7a5f0d...`)
  - `crates/kivi-flashing/src/gm_seed_key_tables/mod.rs` (`8d1d9868...`)
  - `crates/kivi-flashing/src/oem_checksum_crypto/legacy_misc.rs` (`20801179...`)
  - `crates/kivi-flashing/src/sa2_seed_key.rs` (`3fd5e99c...`)
  - `crates/kivi-flashing/src/bytecode_security_vm.rs` (`42856141...`)
  - `crates/kivi-flashing/src/hardware_kernel_session.rs` (`8b2e15e5...`)
  - `crates/kivi-flashing/src/specialized_kernel_sessions.rs` (`72e8d1fe...`)
  - `crates/kivi-flashing/src/specialized_flasher.rs` (`b43a6170...`)
  - `crates/kivi-flashing/src/uds.rs` (`8797cf81...`)
  - `src-tauri/src/commands/ecu_tools.rs` (`b20ee5c0...`)
  - `src-tauri/src/flash_commands/attach.rs` (`fba36fee...`)
  - `src/lib/bridge/ecuToolsBridge.ts` (`e88cabce...`)
  - `src/components/modals/workbench/EcuToolsTab.tsx` (`6de836d9...`)
  *(13 runtime source files across Rust crates, Tauri IPC, and React UI)*

### Candidate Commit W2 — Seed-Key Regression Suites & CI Target Expansion
- **Suggested Message:** `test(seed-key,ci): add Tauri IPC, UI/bridge TS tests, SA2/guard vectors, and expand serial CI targets`
- **Diff Summary:** `5` modified files + `3` new test files
- **File List:**
  - `crates/kivi-flashing/tests/sa2_seed_key_test.rs` (`d6df4f42...`)
  - `crates/kivi-flashing/tests/security_vm_test.rs` (`8bb781f0...`)
  - `crates/kivi-flashing/tests/seed_key_ext_test.rs` (`a1e5039a...`)
  - `src-tauri/tests/ecu_tools_seed_key_test.rs` (`90f8f8ae...`) *(new)*
  - `src/lib/bridge/ecuToolsBridge.test.ts` (`7d5e27b2...`) *(new)*
  - `src/components/modals/workbench/ecuToolsAndFlashSafety.test.ts` (`8ca8eec3...`) *(new)*
  - `.github/workflows/ci-regression.yml` (`e81e931d...`)
  - `tests/scripts/run_serial_ci_suite.sh` (`731b1458...`)

### Candidate Commit W3 — Security Audit Deliverables & Wave S1 Remediation Reports
- **Suggested Message:** `docs(security): add Seed-Key comprehensive audit, validation roadmap addendum, and Wave S1 reports`
- **Diff Summary:** `docs/security/seed-key-audit/` (`9` markdown files, untracked)
- **File List:**
  - `docs/security/seed-key-audit/SEED_KEY_COMPREHENSIVE_AUDIT.md`
  - `docs/security/seed-key-audit/algorithm-coverage-matrix.md`
  - `docs/security/seed-key-audit/call-graph.md`
  - `docs/security/seed-key-audit/security-findings.md`
  - `docs/security/seed-key-audit/test-coverage-matrix.md`
  - `docs/security/seed-key-audit/validation-roadmap.md` (`c4f79e9b...`)
  - `docs/security/seed-key-audit/remediation/BASELINE.md`
  - `docs/security/seed-key-audit/remediation/SEED_KEY_WAVE_S1_REMEDIATION.md` (`88c2d02a...`)
  - `docs/security/seed-key-audit/remediation/POST_WAVE_S1_REVIEW.md`
