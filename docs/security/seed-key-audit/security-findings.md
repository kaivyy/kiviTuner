# Seed-Key Architecture & Security Audit Findings Register

**Target Repository:** `kiviTuner` (`HEAD: 3ed1c8dc75b0f6a34435d1c91f1a6d9291b3bf31`)  
**Scope:** Read-only code, IPC, UI, bytecode VM, state-machine, and verification-gate audit (`0` runtime bypasses found; `P1`/`P2`/`P3`/`INFO` findings documented below).

---

## Summary by Severity

| Severity | Count | Key Themes |
|---|---:|---|
| **P0 (Critical Live Bypass)** | 0 | No live hardware Seed-Key or flashing bypass exists in desktop IPC/UI (`0/12` `verified_for_live_hardware`, default locked `allow_experimental_write`, all production transports report `is_mock() == false`). |
| **P1 (High Functional / Validation Gap)** | 2 | Unusable Honda Shindengen engines via UI/IPC (`extra_bytes = None`); lack of independent external vectors & physical bench sign-off (`1/12` KA vector, `0/12` hardware verified). |
| **P2 (Medium Security / Robustness / UX Defects)** | 8 | Silent truncation (`algo_param as u8` / `& 0xFF`), silent opcode no-ops in GM tables, divergent `VagSa2BytecodeVm` empty-script fail-open, `parse_u32_be_from_hex` 2-byte lenience & `0x6703` fallback, missing crate-layer verification guard in `UdsHardwareKernelSession` / `HondaKLineKernelSession`, absent Flash UI Seed-Key selector (`FlashPanel.tsx` / `FlashReadWriteTab.tsx`), missing `HondaShindengenKLine` check in `attach.rs:190` + unused `SecurityLockoutWatchdog`, synthetic/simulated placeholders (`bosch_edc16`, `calculate_kds_key`) & divergent `Trionic8SecurityAccess` duplicate. |
| **P3 (Low Architectural Debt / Test Gaps)** | 4 | Unregistered/unexposed engines (`NissanHitachiSeedKey`, `UniversalSecurityAccess`, `UdsFlashingSession`, `Simos` seed-request-only), missing Tauri Calculator & TS tests, CI omitting `sa2_seed_key_test` / `honda_nissan_test` / `protocol_uds_canfd_test`, duplicate `shindengen_recovery_key` helper. |
| **INFO (Verified Controls)** | 2 | Fail-closed live flashing preconditions (`attach.rs:171`, `ops.rs:251-266`) and Ostrich 2.0 isolation verified clean. |

---

## Detailed Findings

### SK-AUD-01 — Honda Shindengen Seed-Key Engines Unusable via UI / IPC Calculator
- **Severity:** `P1`
- **Component:** Tauri IPC & Frontend Workbench Calculator
- **Evidence:** `src-tauri/src/commands/ecu_tools.rs::compute_oem_seed_key_cmd` (`L478-491`), `src/components/modals/workbench/EcuToolsTab.tsx::handleSolveSeedKey` (`L216-225`, `L520-585`), `crates/kivi-flashing/src/seed_key_registry.rs::compute_oem_seed_key` (`L276-302`)
- **Root Cause:** `compute_oem_seed_key_cmd` does not accept `State<'_, AppState>` to read `AppState.memory` (the active loaded ROM), nor does the TypeScript bridge pass ROM bytes; instead it hardcodes `extra_bytes = None`. Both `honda_shindengen_rom` and `honda_shindengen_recovery` require `extra_bytes` containing the loaded ROM image (`WRITE_KEY_SIG` / key table) and reject calls with `extra_bytes == None`.
- **Impact:** Selecting either Honda Shindengen algorithm in `EcuToolsTab` results in 100% deterministic failure (`"honda_shindengen_rom requires loaded ROM bytes"` / `"honda_shindengen_recovery requires loaded ROM bytes"`), even when a valid Honda Shindengen ROM is loaded in the active workspace tab.
- **Reproduction / Verification:** Inspect `ecu_tools.rs:484-490`: final argument passed to `compute_oem_seed_key(...)` is literal `None`. Confirmed by absence of any IPC test for `compute_oem_seed_key_cmd` in `src-tauri/tests/`.
- **Recommended Fix:** Inject `app_state: State<'_, AppState>` into `compute_oem_seed_key_cmd` (or add a dedicated ROM-aware command), lock `app_state.memory` safely for read-only slice lookup when `algorithm_id` is `"honda_shindengen_rom"` or `"honda_shindengen_recovery"`, and document clearly in `EcuToolsTab.tsx` when an active ROM must be loaded first.
- **Verification Plan:** Add `src-tauri/tests/ecu_tools_seed_key_test.rs` loading a synthetic Shindengen-signed ROM into `AppState`, asserting `compute_oem_seed_key_cmd` succeeds with loaded ROM and fails closed cleanly without a ROM.

---

### SK-AUD-02 — Lack of Independent Test Vectors (`1 / 12`) & Zero Physical Hardware Validation (`0 / 12`)
- **Severity:** `P1`
- **Component:** `crates/kivi-flashing/src/seed_key_registry.rs` & test suite
- **Evidence:** `crates/kivi-flashing/src/seed_key_registry.rs::list_seed_key_algorithms` (`L45-144`, `12/12` `verified_for_live_hardware: false`); `crates/kivi-flashing/tests/sa2_seed_key_test.rs` (`1` external vector); `seed_key_ext_test.rs`, `security_vm_test.rs`, `honda_nissan_test.rs`, `protocol_uds_canfd_test.rs` (self-referential checks)
- **Root Cause:** Only `vag_sa2` cites and validates an external independent reference vector (`0x1a1b1c1d -> 0x6a37f02e`). All remaining 11 registered algorithms and 4 unregistered solvers validate mathematical consistency against their own Rust implementations, synthetic test headers, or structural invariants, with zero captured real ECU request/seed/key traces.
- **Impact:** Software parity cannot detect subtle table indexing, endianness, level subfunction, or XOR-constant discrepancies against real vehicle ECUs, creating high ECU lockout (`NRC 0x35/0x36/0x37`) risk if enabled prematurely on live hardware.
- **Reproduction / Verification:** Confirmed directly via `seed_key_ext_test.rs` (`L57-76`), `honda_nissan_test.rs` (`L9-10`), `e2e_ecu_flash_lifecycle_test.rs` (`L309-312`), and test matrix inspection.
- **Recommended Fix:** Execute the staged software KA-vector sourcing + read-only non-destructive physical `0x27` bench capture program (`validation-roadmap.md`) per target ECU profile before promoting any single profile from `verified_for_live_hardware: false`.
- **Verification Plan:** Require archived trace logs (request/seed/key + `0x67` positive confirmation on physical ECU without erase/write) linked per engine ID and regression test before changing any boolean flag.

---

### SK-AUD-03 — Silent Algorithm Parameter Truncation & Out-of-Range No-Ops (`gm_*`, `saab_trionic*`, `denso_ram_kernel`, UI)
- **Severity:** `P2`
- **Component:** `seed_key_registry.rs`, `legacy_misc.rs`, `EcuToolsTab.tsx`
- **Evidence:**
  - `seed_key_registry.rs:193` (`gm_vpw`): `gm_vpw_key(algo_param as u8, seed)`
  - `seed_key_registry.rs:203` (`gm_gmlan`): `gm_can_key((algo_param & 0xFF) as u16, seed)`
  - `seed_key_registry.rs:213` (`gm_other`): `gm_can_key(GM_OTHER_ALGO_BASE + (algo_param & 0xFF), seed)`
  - `seed_key_registry.rs:88-93, 252-265` (`bosch_edc16`): **claims `"Bosch EDC16 CAN/K-Line Level 1/3"` in metadata (`name`), but computes `if seed == 0 { 0 } else { seed.rotate_left(7).wrapping_add(0x3D14_7A59) ^ 0x5A5A_A5A5 }` and ignores `algo_param` completely**. Explicitly marked `"Simulated/bench transform only (blocked on live hardware; mask 0x3D147A59)"`.
  - `seed_key_registry.rs:303-313` (`denso_ram_kernel`): parses optional `extra_hex` via `u32::from_str_radix` (ignoring `extra_bytes`) and falls back to `0x6703` if empty/absent instead of distinguishing explicit invalid parameter inputs; also accepts any hex width `1..=8` chars.
  - `legacy_misc.rs:88-137` (`saab_trionic7`, `saab_trionic8`): `_ => {}` silently no-ops invalid `method` / `level`.
  - `EcuToolsTab.tsx:218`: `Number.parseInt(algoIndex, 10) || 0` silently coerces invalid text (e.g., `"abc"`) to `0`
- **Root Cause:** Validation helpers accept unconstrained integers/strings and mask, cast, or fall through `_ => {}` rather than rejecting out-of-range parameters with `Err` (and `bosch_edc16` ignores `algo_param` despite claiming Levels `1/3`).
- **Impact:** Supplying `algo_param = 256` to `gm_vpw` silently computes `algo 0`; supplying method `99` to `saab_trionic7` or level `0x05` to `saab_trionic8` returns partially transformed key bytes with `Ok` status; passing non-exact short hex in `denso_ram_kernel` `extra_hex` or invalid text in `EcuToolsTab` `Algo idx` silently coerces behavior.
- **Reproduction / Verification:** Direct inspection of `seed_key_registry.rs:191-348`, `legacy_misc.rs:75-140`, and `EcuToolsTab.tsx:218`.
- **Recommended Fix:** Enforce explicit parameter bounds (`u8::try_from(algo_param)`, valid Trionic 7 `0..=4` and Trionic 8 `0x01|0xFB|0xFD`, exact hex-byte width on `denso_ram_kernel` `extra_hex`), reject invalid `algo_param` on level-claiming engines, and validate UI numeric fields before IPC dispatch.
- **Verification Plan:** Add negative unit tests for out-of-range `algo_param`, invalid security levels, malformed `denso_ram_kernel` XOR keys, and invalid UI numeric input.

---

### SK-AUD-04 — Permissive Opcode Skipping in Live GM Key Programs (`gm_seed_key_tables`) vs Strict `GmSeedKeyBytecodeVm`
- **Severity:** `P2`
- **Component:** `crates/kivi-flashing/src/gm_seed_key_tables/mod.rs` vs `bytecode_security_vm.rs`
- **Evidence:** `gm_seed_key_tables/mod.rs` (`gm_vpw_key`, `run_can_key_program`), `vpw_table.rs` (`#0` contains `0xB6`), `gmlan_table.rs` (`#0` contains `0x47`), vs `bytecode_security_vm.rs::GmSeedKeyBytecodeVm::compute_key_u16`
- **Root Cause:** `gm_vpw_key` and `run_can_key_program` end their `match` arm with `_ => {}`, silently ignoring unknown/placeholder opcodes, while the parallel `GmSeedKeyBytecodeVm` returns `Err("Unknown GM opcode")` and is unused by `compute_oem_seed_key`. Also index `0` in `GM_VPW_KEY_TABLE`/`GM_GMLAN_KEY_TABLE` holds unexecuted/placeholder entries with unhandled opcode bytes.
- **Impact:** A bad table entry or unsupported opcode fails open with a corrupted partial `key` rather than halting with an error; divergent VM semantics confuse maintainers.
- **Reproduction / Verification:** Inspect `gm_seed_key_tables/mod.rs:13-129` and `bytecode_security_vm.rs:175-259`.
- **Recommended Fix:** Explicitly clarify/reject reserved table `#0` or unhandled opcodes cleanly (or unify table execution via strict `Result` errors once GM hardware vectors confirm `#0` semantics).
- **Verification Plan:** Unit tests asserting strict failure or explicit reserved-slot handling for invalid GM opcodes/indices.

---

### SK-AUD-05 — `parse_u32_be_from_hex` Accepts 2-Byte Seeds for 4-Byte Algorithms
- **Severity:** `P2`
- **Component:** `crates/kivi-flashing/src/seed_key_registry.rs`
- **Evidence:** `seed_key_registry.rs::parse_u32_be_from_hex` (used by `vag_sa2`, `bosch_me7`, `bosch_edc16`, `subaru_denso_sh705x`, `denso_ram_kernel`)
- **Root Cause:** `parse_u32_be_from_hex` explicitly accepts `2`-byte inputs and zero-pads the high 16 bits (`[0x00, 0x00, b0, b1]`) alongside `4`-byte inputs, without verifying whether the caller/protocol expects strict 32-bit wire length.
- **Impact:** A caller accidentally pasting a 16-bit seed (`"1234"`) into a 32-bit algorithm receives an `Ok` 4-byte key computed over `0x00001234` instead of an input-length error. (Note: if any VAG SA2 / KWP2000 profile genuinely uses 16-bit zero-extended seeds, that contract should be explicit per algorithm rather than implicit.)
- **Reproduction / Verification:** Inspect `seed_key_registry.rs` hex helpers vs `security_vm_test.rs:230-233` (which only asserts 4-byte rejection on 16-bit algorithms).
- **Recommended Fix:** Make 32-bit seed parsers strict 4-byte (`exact 4 bytes`) or document explicit 2-byte zero-extension where an OEM protocol specifies 16-bit seeds.
- **Verification Plan:** Add bidirectional length-mismatch tests across all 12 registered engines.

---

### SK-AUD-06 — Divergent `VagSa2BytecodeVm` Empty-Script Fail-Open Duplicate
- **Severity:** `P2`
- **Component:** `crates/kivi-flashing/src/bytecode_security_vm.rs` vs `sa2_seed_key.rs`
- **Evidence:** `bytecode_security_vm.rs::VagSa2BytecodeVm::compute_key` (`max_steps = 4096`, returns `Ok(seed)` on empty script); `sa2_seed_key.rs::Sa2SeedKey::execute` (`STEP_LIMIT = 100_000`, returns `Err(Sa2Error::EmptyTape)` on empty script); `security_vm_test.rs:121-133` explicitly documents the quirk.
- **Root Cause:** `bytecode_security_vm.rs` retains a parallel SA2 interpreter with lower loop limit (`4096` vs `100_000`) and fail-open behavior (`Ok(seed)` for empty script). While `seed_key_registry.rs` calls the canonical `Sa2SeedKey`, `VagSa2BytecodeVm` remains public API.
- **Impact:** Direct library callers of `VagSa2BytecodeVm` receive `Ok(seed)` on an empty tape (and hit early step-limit aborts on valid long SA2 scripts >4096 steps).
- **Reproduction / Verification:** Read `bytecode_security_vm.rs:1-174` vs `sa2_seed_key.rs:1-241` and run `security_vm_test::an_empty_script_returns_the_seed_unchanged`.
- **Recommended Fix:** Deprecate/delegate `VagSa2BytecodeVm` to canonical `Sa2SeedKey::execute` so a single fail-closed SA2 interpreter owns both VM paths.
- **Verification Plan:** Ensure `sa2_seed_key_test` and `security_vm_test` pass against unified behavior (fail closed on empty tape after deprecation/migration).

---

### SK-AUD-07 — Missing Crate-Layer `is_seed_key_verified_for_live` Defense in Kernel Sessions & `attach.rs:190` UX Gap
- **Severity:** `P2`
- **Component:** `crates/kivi-flashing/src/{hardware_kernel_session.rs,specialized_kernel_sessions.rs}`, `src-tauri/src/flash_commands/attach.rs`
- **Evidence:**
  - `hardware_kernel_session.rs:140`: `UdsHardwareKernelSession::new` defaults `seed_key_algo_id` to `"bosch_me7"`, `start(Write)` (`L252`) calls `compute_oem_seed_key` without checking `!self.device.is_mock() && is_seed_key_verified_for_live(&self.seed_key_algo_id)`.
  - `specialized_kernel_sessions.rs:170`: `HondaKLineKernelSession::start(Write)` calls `ShindengenSeedKeyEngine::compute_write_key` without checking `is_seed_key_verified_for_live("honda_shindengen_rom")`.
  - `specialized_kernel_sessions.rs:425`: `RamKernelHardwareSession::start` uploads `kernel_payload` on `Read` if payload is non-empty (UI currently sends `[]`).
  - `attach.rs:190`: `HondaShindengenKLine` branch in `configure_flash_session_inner` does not check `is_seed_key_verified_for_live("honda_shindengen_rom")` at configuration time (blocked later by `ops.rs:257` because `selected_seed_key_algo == None`).
- **Root Cause:** Verification enforcement lives solely in `src-tauri/src/flash_commands/{attach.rs,ops.rs}` rather than being reinforced inside `kivi-flashing`'s `KernelSession` implementations.
- **Impact:** Safe in the shipped Tauri desktop app (`ops.rs:257` blocks before `start()`), but violates defense-in-depth if any downstream Rust consumer instantiates `UdsHardwareKernelSession` or `HondaKLineKernelSession` directly with a live `Device`; and creates inconsistent configuration UX for Shindengen K-Line.
- **Reproduction / Verification:** Code inspection across `hardware_kernel_session.rs:120-265`, `specialized_kernel_sessions.rs:125-215, 340-565`, and `attach.rs:152-235`.
- **Recommended Fix:** Enforce `if !self.device.is_mock() && !is_seed_key_verified_for_live(...)` inside `UdsHardwareKernelSession::start(Write)` and `HondaKLineKernelSession::start(Write)` (unless an explicit audited test/bench override is required), guard `RamKernelHardwareSession` upload on `Write`/explicit kernel-read flag, and enforce Shindengen verification check at `attach.rs:190`.
- **Verification Plan:** Unit tests proving live non-mock `Device` doubles fail closed at `KernelSession::start(Write)` when algorithm is unverified.

---

### SK-AUD-08 — Missing UI Seed-Key Selector / Status in `FlashPanel.tsx` & `FlashReadWriteTab.tsx`
- **Severity:** `P2`
- **Component:** `src/components/toolkit/{FlashPanel.tsx,FlashReadWriteTab.tsx}`
- **Evidence:** `FlashPanel.tsx:373-381` sends `{ kind: 'uds_standard' }` (omitting `seed_key_algo_id`, `seed_key_param`, `security_level`); `FlashReadWriteTab.tsx:357-367` offers only 4 protocol strings with no Seed-Key dropdown or live-verification badge.
- **Root Cause:** `FlashPanel` exposes `list_seed_key_algorithms_cmd` nowhere; only `EcuToolsTab` lists the 12 Seed-Key engines, even though `SessionProtocolChoice::UdsStandard` (`attach.rs:152-157`) accepts `seed_key_algo_id`, `seed_key_param`, and `security_level`.
- **Impact:** Operators configuring a UDS flash session cannot inspect or select a Seed-Key profile directly inside `FlashPanel`, forcing implicit fallback to `"bosch_me7"` at the crate default while blocking at `ops.rs:257` (`selected_seed_key_algo == None`). Even once future profiles reach hardware verification, UI wiring would be absent.
- **Reproduction / Verification:** `rg` search across `src/components/toolkit/` + direct read of `FlashPanel.tsx` and `FlashReadWriteTab.tsx:340-415`.
- **Recommended Fix:** Add read-only / gated Seed-Key selector + verification-status pill to `FlashReadWriteTab.tsx` backed by `bridgeListSeedKeyAlgorithms()`, clearly keeping unverified engines visibly disabled for live writes until `verified_for_live_hardware === true`.
- **Verification Plan:** Frontend component tests asserting `FlashReadWriteTab` displays verification status and never emits an enabled live-write flow for unverified profiles.

---

### SK-AUD-09 — Simulated Placeholder Implementations & Divergent `Trionic8` Duplicate
- **Severity:** `P2`
- **Component:** `seed_key_registry.rs` (`bosch_edc16`), `specialized_flasher.rs` (`KawasakiKdsProtocol::calculate_kds_key`, `Trionic8SecurityAccess`), `legacy_misc.rs`
- **Evidence:**
  - `seed_key_registry.rs:88-93, 252-265`: `bosch_edc16` documented `"Simulated/bench transform only (blocked on live hardware; mask 0x3D147A59)"`, ignores `algo_param`/claimed Levels `1/3`, and computes `if seed == 0 { 0 } else { seed.rotate_left(7).wrapping_add(0x3D14_7A59) ^ 0x5A5A_A5A5 }`.
  - `specialized_flasher.rs:415-424`: `calculate_kds_key` documented *"Simulated/bench-only Kawasaki Denso SecurityAccess key routine (unverified against live KDS hardware)"* using ASCII literals `'Kawa'`/`'saki'`/`'ZX25'`.
  - `specialized_flasher.rs:315-337`: `Trionic8SecurityAccess::calculate_access_key` duplicates `legacy_misc.rs::calculate_trionic8_access_key` while missing `0x01` match arm (`0xFB`/`0xFD` only).
- **Root Cause:** Historical porting retained simulated placeholders and duplicate struct methods without consolidation or explicit compile/metadata markers separating real ported math from synthetic formulas.
- **Impact:** Risk of developer confusion (e.g., calling `Trionic8SecurityAccess` for level `0x01`, or mistaking `bosch_edc16`/`calculate_kds_key` synthetic transforms for OEM firmware math).
- **Reproduction / Verification:** Inspected verbatim at `specialized_flasher.rs:310-425` and `seed_key_registry.rs:88-94, 252-265`.
- **Recommended Fix:** Mark `is_simulated_placeholder: bool` cleanly on metadata (when refactoring in follow-up phase), remove/delegate duplicate `Trionic8SecurityAccess`, and prohibit simulated math outside virtual tests.
- **Verification Plan:** Unit tests confirming single canonical T8 implementation (`0x01`, `0xFB`, `0xFD`) and explicit placeholder labeling.

---

### SK-AUD-10 — `SecurityLockoutWatchdog` Implemented & Tested Standalone, Not Enforced in Live Session Loop
- **Severity:** `P2`
- **Component:** `crates/kivi-flashing/src/uds.rs` vs `hardware_kernel_session.rs` / `src-tauri/src/flash_commands/state.rs`
- **Evidence:** `uds.rs:463-511` (`SecurityLockoutWatchdog`: max `3` failed attempts, `600_000` ms cooldown), `hardware_kernel_session.rs` (does not import or hold `SecurityLockoutWatchdog`).
- **Root Cause:** `SecurityLockoutWatchdog` was ported cleanly to `uds.rs` and unit tested in `protocol_uds_canfd_test.rs`, but never integrated into `UdsHardwareKernelSession` or `FlashEngineState`.
- **Impact:** Single failed `flash_ecu` cleans up cleanly on `NRC 0x35/0x36/0x37`, yet repeated manual retries by an operator are not software-throttled across attempts on the desktop host before potentially triggering permanent/10-minute OEM bootloader lockouts.
- **Reproduction / Verification:** Inspect `hardware_kernel_session.rs` and `state.rs` (`0` references to `SecurityLockoutWatchdog`).
- **Recommended Fix:** Track `SecurityLockoutWatchdog` per attached ECU/transport session in `FlashEngineState` / `UdsHardwareKernelSession`, respecting `NRC 0x35/0x36/0x37` cooldown windows prior to retrying `0x27`.
- **Verification Plan:** Add state-machine tests proving repeated `0x35` failures lock retry until cooldown elapses.

---

### SK-AUD-11..14 — Low-Severity Architectural Consolidation & CI Coverage Gaps (`P3`)
- **SK-AUD-11 (`P3`):** Unregistered / unexposed standalone engines (`NissanHitachiSeedKey::compute_key2`, `UniversalSecurityAccess::{solve_feistel_5round, solve_rotate_xor_5round}`, `UdsFlashingSession`, `HondaKeihinShindengenUnifiedCore::shindengen_recovery_key` duplicate, and `simos_uds_protocol` sending `0x27` seed request only without key derivation) lack clear registry cataloguing or deprecation notices.
- **SK-AUD-12 (`P3`):** Zero Tauri IPC integration tests in `src-tauri/tests/` exercise `list_seed_key_algorithms_cmd` or `compute_oem_seed_key_cmd`.
- **SK-AUD-13 (`P3`):** `.github/workflows/ci-regression.yml` and `tests/scripts/run_serial_ci_suite.sh` run `seed_key_ext_test`, `security_vm_test`, `flash_safety_test`, `flash_commands_test`, and `e2e_ecu_flash_lifecycle_test`, omitting `sa2_seed_key_test`, `honda_nissan_test`, `protocol_uds_canfd_test`, `flash_engine_test`, and `flash_writer_test`.
- **SK-AUD-14 (`P3`):** Zero Vitest / `node:test` / Playwright tests cover `ecuToolsBridge.ts`, `EcuToolsTab.tsx`, or `FlashSafetyFlightCard.tsx`.

---

### SK-INFO-01 & SK-INFO-02 — Confirmed Working Safety Controls (`INFO`)
- **SK-INFO-01:** Fail-closed live write precondition ordering (`ops.rs:242-266` & `attach.rs:171`) blocks all real hardware writes (`allow_experimental_write == false` by default, ELM327 serial/Wi-Fi hard-blocked, `0/12` `verified_for_live_hardware`, no IPC `MockDevice` construction, `attach_custom_transport` non-command).
- **SK-INFO-02:** Ostrich 2.0 real-time EPROM emulator commands are completely isolated from `FlashEngineState` and UDS/K-Line live flashing (`ostrich_safety_boundary_test.rs`).
