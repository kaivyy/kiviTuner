# Seed-Key Validation Roadmap, Documentation Plan & Pre-Implementation Execution Strategy

**Target Repository:** `kiviTuner` (`HEAD: 3ed1c8dc75b0f6a34435d1c91f1a6d9291b3bf31`)  
**Policy Rule:** **Plan Only.** Do **NOT** modify Seed-Key runtime code, `verified_for_live_hardware`, live safety gates, general user guides (`docs/guides/*`), or create `docs/seed-key/*.md` files until approved follow-up execution begins.

---

## 1. Staged Validation Program (`Stage 6`)

All Seed-Key promotion **MUST** strictly separate **Phase I (Software-Only Offline & Virtual ECU Verification)** from **Phase II (Profile-Specific Physical ECU Bench Validation)**. Software passes **never** unlock `verified_for_live_hardware`.

### 1.1 Phase I — Software-Only Validation Program (Zero Hardware Required)

| Track | Target Scope | Mandatory Pass Criteria |
|---|---|---|
| **I-A. Fix Calculator IPC & Input Contracts** | `compute_oem_seed_key_cmd`, `seed_key_registry.rs`, `legacy_misc.rs`, `gm_seed_key_tables`, `bytecode_security_vm.rs` | 1. Wire `AppState.memory` into `compute_oem_seed_key_cmd` for `honda_shindengen_*`.<br>2. Reject invalid `algo_param > 255`, unknown T7/T8 levels, malformed `denso_ram_kernel` XOR hex width, invalid hex, and malformed `GM` opcodes.<br>3. Make 32-bit hex parsing explicit on 2B vs 4B expectations.<br>4. Unify/deprecate `VagSa2BytecodeVm` & `Trionic8SecurityAccess` duplicates. |
| **I-B. Known-Answer Vector Expansion (Permissive / Public Sources Only)** | All `12` registered + `2` unregistered (`NissanHitachiSeedKey`, `UniversalSecurityAccess`) | Collect multi-vector KATs from open MIT/BSD specs, documented protocol literature, or captured ECU challenge transcripts (never copy GPL/proprietary binaries or copyrighted keys). Expand `vag_sa2` beyond `1` vector to multi-opcode scripts (`FOR`, `BCC`, `ROT`, negative bounds). Explicitly tag `bosch_edc16` & `KawasakiKdsProtocol::calculate_kds_key` as **Simulated / Synthetic (`never live`)**. |
| **I-C. Virtual ECU Session Protocol Simulation** | `VirtualUdsEcuDevice` + mock GM/KWP/Shindengen/Denso sessions | Exercise full `0x10 -> 0x27 <seed_subfn> -> 0x67 -> 0x27 <key_subfn>` exchanges, zero-seed already-unlocked handling, `NRC 0x35/0x36/0x37` handling, `SecurityLockoutWatchdog` cooldown across retries, and crate-level `!is_mock() => is_seed_key_verified_for_live` defense-in-depth. |
| **I-D. UI, Bridge & CI Integration** | `FlashReadWriteTab.tsx`, `EcuToolsTab.tsx`, `.github/workflows/ci-regression.yml`, `tests/scripts/run_serial_ci_suite.sh` | Add Tauri IPC tests for calculator commands, TS tests for bridges, Seed-Key status pill/selector in Flash UI, and add `sa2_seed_key_test`, `honda_nissan_test`, `protocol_uds_canfd_test`, `flash_engine_test`, and `flash_writer_test` to CI. |

### 1.2 Phase II — Profile-Specific Physical ECU Bench Program (Hardware-Gated)

> **CRITICAL SAFETY INVARIANT:** Seed-Key physical validation verifies **active security-state authentication (`0x10` + `0x27` -> positive `0x67`) WITHOUT memory erase/write (`0x31 FF 00` / `0x34` / `0x36`)**. *(Wave S1 Addendum §4.1: `0x10` session control, `0x27` seed/key submission, and `0x11` ECUReset are **NOT** passive read-only operations — they mutate volatile/NVRAM ECU session, security, and failed-attempt lockout states.)* Keep a validated full stock backup and `>= 12.6 V` stabilized bench supply before touching any physical ECU.

#### Eight-Stage Physical Bench Safety Gate (Per Specific ECU Profile — Never Global!)

| Stage | Objective | Preconditions & Hard Stop Triggers | Required Artifact Evidence |
|---|---|---|---|
| **Stage 1: Bench Harness & Electrical Setup** | Verify power, termination, pinout, Ignition `KL15`/`KL30` | Stabilized `12.6–13.8 V` bench PSU (`>= 10 A`), current limiting, `120 Ω` CAN termination or K-Line pull-up verified, adapter (`OpenPort 2.0`/`J2534`/`SocketCAN`/`Raw K-Line`) probed offline; **STOP** on voltage `<12.0 V` or `>15.0 V`. | Wiring photo, PSU voltage log, adapter serial/driver version. |
| **Stage 2: Non-Invasive ID & Stock Read** | Confirm ECU part/SW identity (`DID 0xF187/0xF190` / K-Line ID) and capture stock baseline | Default diagnostic session `0x10 0x01` + `0x22` / K-Line ID + full read-only ROM dump hashed (SHA-256) and backed up externally; verify no mirror/blank trap. **STOP** on identity mismatch or ambiguous ID. | Captured ID response, stock `.bin` SHA-256, `0` errors. |
| **Stage 3: Pre-Unlock Attempt Check & Watchdog Audit** | Confirm current lockout state before requesting seeds | Confirm ECU is not in active `NRC 0x37` penalty timer; arm host `SecurityLockoutWatchdog` (max 1–2 attempts per test run so OEM 3-strike lockout is never triggered). **STOP** immediately on any `NRC 0x36` or `0x37`. | Timestamped Bus Flight Log `.asc` + `.jsonl`. |
| **Stage 4: Controlled `0x27` Seed Capture (`<= 2` Attempts)** | Receive live physical ECU seed for target subfunction/level | Enter diagnostic/programming session required for target level (`0x10 0x03` or `0x10 0x02` without erase), issue single `0x27 <level>` Seed Request, parse exact seed length & byte order. Verify zero-seed (already unlocked) vs active non-zero seed. **STOP** on unexpected length or NRC. | Exact raw CAN/K-Line hex frames (`request`, `0x67 <level> <seed>`). |
| **Stage 5: Offline Cross-Verification & Single Key Send** | Compare `compute_oem_seed_key` output against known bench/external trace BEFORE sending key | Compare calculated key bytes offline across independent tool/transcript first where available; send key **once** (`0x27 <level+1> <key>`). **Hard Stop** on `NRC 0x35 InvalidKey` — do **NOT** brute-force or retry loop! | Full request/response transcript (`0x67 <level+1>` positive ACK vs NRC), zero retries after mismatch. |
| **Stage 6: Multi-Cycle Determinism Verification** | Confirm repeatability across power cycles / varying seeds | Power-cycle ECU (`KL15` OFF >= 5s -> ON), repeat Stage 4–5 across `>= 3` distinct non-zero hardware seeds on the exact ECU hardware/SW variant. | `>= 3` distinct seed->key positive ACK pairs recorded on separate sessions. |
| **Stage 7: Failure-Mode & Recovery Check** | Confirm clean recovery (`0x11` ECUReset / session timeout `S3`) | Leave ECU cleanly back in default session `0x10 0x01`, verify OBD/ID responsiveness, check zero unexpected permanent DTCs or boot-stuck state. | Post-test healthy ID & DTC log. |
| **Stage 8: Scoped Profile Promotion Review** | Promote **specific ECU profile** metadata cleanly | Only after Stages 1–7 pass: move verification flag from engine-global `bool` to **profile-scoped verification record** (`ecu_profile`, `sw_part_number`, `security_level`, `protocol`, `adapter`, `date`, `trace_sha256`), leaving all other variants `false`. | Signed verification record checked into `docs/seed-key/` + frozen golden regression vector from captured trace. |

#### Physical Validation Scope by Family Category

| Algorithm Family | Required Profile Granularity & Caution Notes |
|---|---|
| `vag_sa2` | Must validate **per ECU SW / FRF/ODX `SA2` bytecode script** (same engine ID runs arbitrary per-ECU SA2 bytecode from `CBOOT`/flash container). Never promote globally. |
| `gm_vpw` / `gm_gmlan` / `gm_other` | Must validate per exact **table algorithm index (`0..255` / `256..511`) and PCM platform (`P01`/`P59`/`E38`/`E92`, etc.)** — `algo #N` validated on `E38` proves nothing for `algo #M`. Exclude table `#0` invalid opcodes. |
| `honda_shindengen_rom` / `honda_shindengen_recovery` | Validate per Honda Shindengen bike part number & matching stock `.bin` key-table signature (`WRITE_KEY_SIG`); verify 70ms/120ms wakeup + half-duplex K-Line echo stripping first (`Raw K-Line` / `OpenPort 2.0`). |
| `subaru_denso_sh705x` / `denso_ram_kernel` | Validate per exact Denso CAN ID + MCU (`SH7055`/`SH7058`) + specific kernel `xor_key`; verify whether ECU uses stock CAN Feistel vs `0x6703`/`0x6705`/etc. RAM kernel mask. |
| `saab_trionic7` / `saab_trionic8` | Validate T7 (`M68332`) separately by method (`0..4`), and T8 separately per access level (`0x01`/`0xFB`/`0xFD`). |
| `bosch_me7` | **High Caution:** `SeedKeyAlgorithm::default()` (`0x48A3_5912`) is a generic placeholder/default, NOT a universal Bosch ME7 OEM factory key; requires real ME7 SW/seed capture before any live promotion. |
| `bosch_edc16` & `KawasakiKdsProtocol::calculate_kds_key` | **DO NOT BENCH TEST AS-IS:** Both are confirmed simulated placeholders (`seed.rotate_left(7).wrapping_add(0x3D14_7A59) ^ 0x5A5A_A5A5`, `'Kawa'/'saki'/'ZX25'`). Must be replaced with legitimate clean-room OEM protocol logic before bench Stage 1. |

---

## 2. Documentation Gap Audit & Proposed `docs/seed-key/` Plan (`Stage 7`)

### 2.1 Existing Documentation Audit & Change Matrix (`Plan Only — Do Not Modify Yet`)

| Existing Document | Current Seed-Key Content Observed | Verified Gap | Proposed Future Update | Target Dedicated `docs/seed-key/` Document |
|---|---|---|---|---|
| [README.md](../../../README.md) (`L143`) | Notes automated tests validate *"seed-key math"* against mock transports and points to Hardware Bench Validation Guide. | No link to dedicated technical Seed-Key docs; does not name `0/12` hardware status explicitly on main README. | Add concise note citing `0/12 verified_for_live_hardware` status and link to `docs/seed-key/README.md`. | `docs/seed-key/README.md` |
| [docs/hardware/drivers-and-interfaces.md](../../../docs/hardware/drivers-and-interfaces.md) (`L117-118`) | Explains `seed_key_registry.rs` tracks `verified_for_live_hardware` and blocks unverified engines on live hardware. | Does not clarify `0/12` status, adapter-to-Seed-Key compatibility (`ELM327` write block, `UdsHardwareKernelSession` vs `HondaKLineKernelSession`), or UI/IPC calculator contract. | Cross-link `docs/seed-key/architecture.md` & `algorithm-registry.md`. | `docs/seed-key/architecture.md`<br>`docs/seed-key/algorithm-registry.md` |
| [docs/guides/hardware-bench-validation.md](../../../docs/guides/hardware-bench-validation.md) (`L1-22`) | 22-line summary noting unit tests use `MockDevice`/`MockKernelSession`, battery voltage checks, stock backup, and recovery. | No 8-stage non-destructive `0x27` Seed-Key verification procedure, no lockout (`NRC 0x35/0x36/0x37`) protocol, no profile-scoped promotion rule. | Expand or cross-link to the formal 8-stage Seed-Key Physical Validation Program. | `docs/seed-key/hardware-validation-program.md` |
| [docs/guides/ecu-signoff-and-capabilities.md](../../../docs/guides/ecu-signoff-and-capabilities.md) (`L1-108`) | Comprehensive Checksum & Blind V3 Sign-Off matrix; notes `ecuflash.exe` packed (`33` stubs) prevents extracting Denso/Mitsu Seed-Key from stubs. | Missing Seed-Key (`0/12`) sign-off sub-matrix alongside checksum sign-off matrix. | Add explicit Seed-Key sign-off section linking `docs/seed-key/algorithm-registry.md`. | `docs/seed-key/algorithm-registry.md`<br>`docs/seed-key/supported-ecu-profiles.md` |
| [docs/guides/maintenance-and-enhancement.md](../../../docs/guides/maintenance-and-enhancement.md) (`L149`) | Mentions extending seed-key providers while keeping `ops.rs` gates intact. | Lacks detail on VM deduplication (`Sa2SeedKey` vs `VagSa2BytecodeVm`), unregistered solvers, or strict input contracts. | Link architectural invariants & contributor checklist in `docs/seed-key/`. | `docs/seed-key/architecture.md`<br>`docs/seed-key/known-limitations.md` |
| [docs/OPEN_SOURCE_REFERENCE_INTEGRATION.md](../../../docs/OPEN_SOURCE_REFERENCE_INTEGRATION.md) (`L19, L64`) | Notes `sa2_seed_key` (MIT) already ported to `bytecode_security_vm.rs`, `sa2_seed_key.rs`, `seed_key_registry.rs`, `gm_seed_key_tables/`. | Does not note `VagSa2BytecodeVm` vs `Sa2SeedKey` divergence or simulated status of `bosch_edc16` / `calculate_kds_key`. | Keep historical snapshot or add footnote cross-linking `known-limitations.md`. | `docs/seed-key/known-limitations.md` |
| Indonesian Guides:<br>• [docs/guides/how-to-use-id/README.md](../../../docs/guides/how-to-use-id/README.md) (`L48`)<br>• [docs/guides/how-to-use-id/03-panduan-fitur.md](../../../docs/guides/how-to-use-id/03-panduan-fitur.md) (`L100, L150`)<br>• [docs/guides/how-to-use-id/04-workflow-troubleshooting-glossary.md](../../../docs/guides/how-to-use-id/04-workflow-troubleshooting-glossary.md) (`L63, L77`)<br>• [src/components/modals/howToUseData.ts](../../../src/components/modals/howToUseData.ts) (`L325-336`) | Accurately disclose that all 12 Seed-Key algorithms have `verified_for_live_hardware: false`, live flashing requires `FLASH` + unlock, and UDS `0x27` definition. | 1. Does **not** warn users in `03-panduan-fitur.md` & `howToUseData.ts` that `honda_shindengen_rom` / `honda_shindengen_recovery` currently fail in `ECU Tools` Calculator due to `extra_bytes = None`.<br>2. Does **not** document Seed-Key inputs (`Algo idx / level`, `Extra / SA2 hex`), simulated status of `bosch_edc16`, or why `FlashPanel` does not expose a Seed-Key dropdown yet. | Update `03-panduan-fitur.md`, `04-workflow-troubleshooting-glossary.md`, and in-app `howToUseData.ts` once calculator & UI fixes land (keep English UI labels intact). | All `docs/seed-key/*` (engineering spec backing ID user docs) |

### 2.2 Proposed Dedicated `docs/seed-key/` Structure (**Proposed Outline Only — No Files Created Yet**)

1. **`docs/seed-key/README.md`** — Overview, safety policy (`0/12` hardware verified), audience map, quick glossary (`UDS 0x27`, `SA2`, `ROM-keyed K-Line`, `RAM Kernel`), links to Indonesian user guides.
2. **`docs/seed-key/architecture.md`** — Layer architecture (`EcuToolsTab`/`FlashPanel` -> TS bridge -> Tauri IPC -> `seed_key_registry` -> VMs/solvers -> `KernelSession` -> `Device`), trust boundaries (`is_mock()`), and canonical VM vs legacy duplicate relationships.
3. **`docs/seed-key/algorithm-registry.md`** — Complete spec of the `12` registered IDs, `4` unregistered engines, simulated placeholders, and per-profile verification schema roadmap (`bool` -> `VerificationEvidenceRecord`).
4. **`docs/seed-key/input-output-contracts.md`** — Exact byte lengths, BE/LE ordering, hex parsing rules (`2B` vs `4B`), `algo_param`/`security_level` mapping, `extra_bytes` requirements (`SA2`, Shindengen ROM, Denso XOR key), and `Err` contracts.
5. **`docs/seed-key/security-model.md`** — Fail-closed preconditions (`allow_experimental_write`, `is_seed_key_verified_for_live`, ELM327 block, stock backup, voltage window), `SecurityLockoutWatchdog` (`NRC 0x35/0x36/0x37`), and hardware-damage prevention rules.
6. **`docs/seed-key/test-and-vector-validation.md`** — Distinction between independent external KA vectors vs self-referential checks, property/negative testing standards, and CI workflow enforcement rules.
7. **`docs/seed-key/hardware-validation-program.md`** — Full 8-stage non-destructive (`0x27` only) physical bench SOP, bus capture archival requirements, and profile promotion checklist.
8. **`docs/seed-key/supported-ecu-profiles.md`** — Mapping from Seed-Key algorithms to concrete ECU families, protocols, adapters (`OpenPort 2.0`, `J2534`, `SocketCAN`, `DoIP`, `Raw K-Line`), and verified vs unverified matrix.
9. **`docs/seed-key/known-limitations.md`** — Explicit register of current defects (`honda_shindengen_*` calculator IPC gap, `bosch_edc16` & `calculate_kds_key` synthetic math, GM `#0` / opcode skipping, `algo_param` truncation, unexposed `NissanHitachi` / `UniversalSecurityAccess`, absent `FlashPanel` Seed-Key picker, `Simos` seed-request-only flow).

### 2.3 Mandatory Status Taxonomy for `docs/seed-key/` (Section 10.1 Policy)

Every document under `docs/seed-key/` MUST explicitly distinguish the following **8 independent verification states** (never collapsing them into a vague `"supported"` badge):
1. **Implemented:** Code exists in Rust (`crates/kivi-flashing`).
2. **Registered:** Exposed via `seed_key_registry::list_seed_key_algorithms()` (`12` IDs vs unregistered solvers).
3. **Available for Offline Calculation:** Executable cleanly via `compute_oem_seed_key` / UI Calculator (note current IPC defect blocking `honda_shindengen_*` in UI).
4. **Verified by Independent Known-Answer Vectors:** Matches trusted external KATs (`1/12` — `vag_sa2` single vector only).
5. **Verified in Simulator:** Exercised inside synthetic virtual ECU loops (e.g., `VirtualUdsEcuDevice` with `bosch_me7`).
6. **Verified in Mock Sessions:** Exercised via `MockDevice` / `MockKernelSession` tests (`is_mock() == true`).
7. **Verified on Physical Hardware:** Backed by archived real ECU bus capture traces (`0/12` today).
8. **Authorized for Live Hardware Use:** `verified_for_live_hardware: true` (and desktop `Bench / Expert Write Unlock` precondition passed; `0/12` today).

> **Invariant Disclosure:** `verified_for_live_hardware: false` does **NOT** mean "algorithm does not exist" — it means physical ECU verification is absent so live hardware writes remain fail-closed. Conversely, passing offline unit tests, bytecode VM checks, or virtual ECU simulations is **NOT** physical hardware validation.

---

## 3. Proposed Follow-Up Implementation Roadmap (`After User Approval`)

1. **Wave S1 — Critical Calculator & Input-Validation Hardening (`P1`/`P2` Software):** Fix `compute_oem_seed_key_cmd` (`extra_bytes` via `AppState.memory` / frontend payload), replace silent coercions (`algo_param` bounds, T7/T8 invalid level error, strict GM opcode errors, strict 4B seed lengths, `denso_ram_kernel` malformed XOR error), consolidate `VagSa2BytecodeVm` & `Trionic8SecurityAccess` duplicates, and add `src-tauri/tests/ecu_tools_seed_key_test.rs` + `Vitest`/`node:test` calculator coverage.
2. **Wave S2 — Defense-in-Depth & Flash UI Exposure (`P2`):** Enforce `is_seed_key_verified_for_live` inside `kivi-flashing` `KernelSession::start(Write)`, fix `attach.rs:190` Shindengen gate timing, wire `SecurityLockoutWatchdog`, add guarded `FlashReadWriteTab.tsx` Seed-Key selector + verification badge, and expand `.github/workflows/ci-regression.yml` + `run_serial_ci_suite.sh` to run ALL `15` `kivi-flashing` suites.
3. **Wave S3 — Dedicated Technical Documentation (`Stage 7 Execution`):** Materialize all 9 files in `docs/seed-key/` and update cross-references in `README.md`, `docs/hardware/drivers-and-interfaces.md`, `docs/guides/*`, and `howToUseData.ts`.
4. **Wave S4 — Staged Offline Vectors & Physical Bench Verification (`Stage 6 Execution`):** Gather independent KATs for offline verification, then execute the 8-stage non-erase (`0x27` state-mutating authentication) physical bench campaign per target ECU profile before any single profile changes from `verified_for_live_hardware: false`.

---

## 4. Wave S1 Technical Addendum & Corrections (2026-12-04)

This dated addendum preserves the original pre-remediation roadmap above while correcting inaccurate protocol characterizations and updating status after Seed-Key Wave S1 execution:

### 4.1 Protocol State-Mutation Corrections (`0x27`, `0x10`, `0x11`)

1. **`0x27` SecurityAccess Key Submission Is State-Mutating (NOT Passive Read-Only):**
   - Original wording in §1.2 (`L23`) described `0x10 + 0x27` as *"read-only authentication"*. That description is **incorrect**.
   - Sending `0x10` (`DiagnosticSessionControl`) transitions the ECU out of Default Session (`0x01`) into Extended (`0x03`) or Programming (`0x02`) session states, changing active diagnostics, communication timing, and flash preconditions.
   - Sending `0x27 <key>` **actively mutates ECU security state**: on success it unlocks privileged RAM/flash services; on rejection (`NRC 0x35` / `0x36` / `0x37`) it **increments non-volatile or ignition-retained failed-attempt counters** and can lock out further SecurityAccess attempts across power cycles.
2. **`0x11` ECUReset & Session Transitions Mutate ECU State:**
   - Original Stage 7 (`L35`) listed `0x11` ECUReset under a *"read-only authentication"* heading. `0x11` hard/soft resets reboot MCU execution, clear volatile RAM/session locks, interrupt active tasks, and must only be triggered intentionally during controlled recovery checks.
3. **Lockout Counters, Delay Timers & Subfunction Offsets Vary by OEM / ECU:**
   - Original Stage 3 (`L31`) referenced `"OEM 3-strike lockout"` and `SecurityLockoutWatchdog`'s `600_000 ms` default, and Stage 5 (`L33`) wrote `<level>` / `<level+1>` generically.
   - In production automotive and motorcycle ECUs, max failed attempts vary (`2..5` attempts), lockout durations vary (`10 s` to `15+ min`, or ignition-ON-without-timeout wait vs NVRAM counter latching), and non-UDS protocols (e.g., Honda Shindengen `0x7B 0x05/0x06`, KWP2000) use vendor-specific subcommands rather than ISO 14229 `level + 1`.
   - Consequently, `SecurityLockoutWatchdog` (`crates/kivi-flashing/src/uds.rs`) remains a standalone host utility until per-ECU retry/delay profiles and monotonic elapsed-time inputs are defined; meanwhile `UdsHardwareKernelSession` halts immediately on any `0x35`/`0x36`/`0x37` NRC without automatic retry loops.

### 4.2 Wave S1 Scope Adjustments Against Original Section 3 Proposal

| Proposal Item | Original Audit Note | Wave S1 Actual Resolution |
|---|---|---|
| Calculator ROM binding (`SK-AUD-01`) | Proposed passing ROM via `AppState.memory` / frontend payload | Implemented strictly server-side in `compute_oem_seed_key_cmd` locking `documents -> memory` in canonical order (`expected_doc_id` + `expected_rom_revision` checks; **never** accepts raw ROM bytes from frontend). |
| Strict input validation & SA2 unification (`SK-AUD-03..06`) | Listed across Wave S1 | Implemented: strict 4B `parse_u32_be_from_hex`, no `u16 as u8` / `& 0xFF` truncation, explicit T7/T8 checked methods (`try_calculate_*`), explicit `denso_ram_kernel` 4/8-hex-char `chip_xor_key` (no `0x6703` fallback), strict GM opcode errors (`try_gm_*`), and `VagSa2BytecodeVm` delegated directly to canonical `Sa2SeedKey`. |
| Crate-level hardware guard (`SK-AUD-07`) | Proposed in Wave S2 | Implemented in Wave S1 inside `UdsHardwareKernelSession::start`, `HondaKLineKernelSession::start`, and `RamKernelHardwareSession::start` (fail closed before live bus TX when `!is_mock()`). |
| Flash UI Seed-Key selector (`SK-AUD-08`) | Suggested adding guarded selector in `FlashReadWriteTab.tsx` | **Decision: `DO_NOT_IMPLEMENT` / `IMPLEMENTATION_REQUIRES_SEPARATE_AUTHORIZATION`.** Keeping live Flash UI free of interactive Seed-Key selection/unlock actions until at least one profile completes independent physical bench verification and dedicated authorization prevents misleading `0/12` hardware UI exposure. |
| Placeholders & T8 duplicate (`SK-AUD-09`) | Clarify synthetic math and T8 duplicate | Implemented: `bosch_edc16` relabeled as single-mode simulated transform (`algo_param != 0` rejected); `KawasakiKdsProtocol::KDS_KEY_IS_SIMULATED_PLACEHOLDER` added; `Trionic8SecurityAccess` delegated directly to `SaabTrionicSecurityAndChecksum`. |
| CI & test expansion (`SK-AUD-12..14`) | Add Tauri IPC, TS bridge/UI tests & CI suites | Implemented in Wave S1 (`src-tauri/tests/ecu_tools_seed_key_test.rs`, `src/lib/bridge/ecuToolsBridge.test.ts`, `src/components/modals/workbench/ecuToolsAndFlashSafety.test.ts`, plus `sa2_seed_key_test`, `honda_nissan_test`, `protocol_uds_canfd_test`, `flash_engine_test`, `flash_writer_test` in CI & serial script). |
