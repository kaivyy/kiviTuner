# Seed-Key Test Coverage & Vector Quality Matrix

**Target Repository:** `kiviTuner` (`HEAD: 3ed1c8dc75b0f6a34435d1c91f1a6d9291b3bf31`)  
**Policy Rule:** Test passes verify software math/state-machine consistency only; **never** physical ECU hardware equivalence.

---

## 1. Per-Suite Seed-Key & Flashing Test Inventory

| Crate / Target | Test Binary | Total Tests | Passed (Latest Observed) | Seed-Key / Security Scope Covered | Test Category | Included in `.github/workflows/ci-regression.yml`? |
|---|---|---:|---:|---|---|---|
| `kivi-flashing` | `tests/sa2_seed_key_test.rs` | 13 | 13 | VAG SA2 VM: **1 external KA vector** (`0x1a1b1c1d -> 0x6a37f02e`), determinism, seed sensitivity, opcodes, loop bound `STEP_LIMIT`, empty/truncated/unknown-opcode errors | Known-Answer (`1`) + Property + Negative | **No** (not in `L65` list!) |
| `kivi-flashing` | `tests/seed_key_ext_test.rs` | 2 | 2 | `12/12` `verified_for_live_hardware == false`; registry output parity for `denso_ram_kernel`, `honda_shindengen_recovery`, `saab_trionic7`, `saab_trionic8`, `bosch_me7` | Registry Contract + Self-Referential Parity | Yes (`L65`) |
| `kivi-flashing` | `tests/security_vm_test.rs` | 16 | 16 | `VagSa2BytecodeVm` (including `Ok(seed)` on empty tape), `GmSeedKeyBytecodeVm`, `gm_can_key == GmSeedKeyBytecodeVm` parity, `FeistelCanKernelSecurity`, `subaru_denso_sh705x`, 4B seed rejection on 16-bit engines (`gm_vpw`, `gm_gmlan`, `gm_other`, `honda_shindengen_rom`) | Self-Referential + Negative Width + Property | Yes (`L65`) |
| `kivi-flashing` | `tests/honda_nissan_test.rs` | 26 | 26 | Includes 5 Seed-Key tests: `ShindengenSeedKeyEngine::{write,recovery}` missing-signature & empty-ROM errors + `NissanHitachiSeedKey::compute_key2` determinism & seed diff | Structural + Negative | **No** (not in `L65` list!) |
| `kivi-flashing` | `tests/protocol_uds_canfd_test.rs` | 36 | 36 | Includes 6 Seed-Key/Security tests: `SeedKeyAlgorithm` `0 => 0`, `rotl(5) ^ 0x48A35912`, diff seed, `SecurityLockoutWatchdog` (`3` failures -> timer, `0x36`/`0x37`, expiry) | Formula Self-Check + State Machine | **No** (not in `L65` list!) |
| `kivi-flashing` | `src/` (`--lib`) | 36 | 36 | Includes `specialized_kernel_sessions::tests::honda_shindengen_kline_solves_challenge_key_from_rom` (synthetic `WRITE_KEY_SIG` ROM on `MockDevice`) + `hardware_matrix::tests::matrix_entries_are_complete_and_honest` | Unit Mock Lifecycle + Policy | Yes (`L63`) |
| `kivi-flashing` | `tests/flash_safety_test.rs` | 14 | 14 | ROM size match, stock backup/written-first/checksum safety gates | Safety Policy Unit | Yes (`L65`) |
| `kivi-flashing` | `tests/flash_engine_test.rs` | 20 | 20 | `dump_ecu`/`flash_ecu`/RAII `CleanupGuard` | Safety / Orchestration | **No** |
| `kivi-flashing` | `tests/flash_writer_test.rs` | 23 | 23 | Sector writer, `PreFlashCheckStatus::SecurityAccessLocked` | Protocol State | **No** |
| `kivituner` | `tests/flash_commands_test.rs` | 22 | 22 | `is_seed_key_verified_for_live`, `set_experimental_write_unlock`, non-mock rejection for `None`, `bosch_me7`, `bosch_edc16`, ELM327 read-only enforcement | Tauri Live-Gate Integration | Yes (`L82`) |
| `kivituner` | `tests/e2e_ecu_flash_lifecycle_test.rs` | 3 | 3 | `VirtualUdsEcuDevice` (`is_mock() == true`): E2E `bosch_me7` unlock/erase/write/verify + wrong key (`bosch_edc16`) NRC `0x35` before erase | Virtual ECU E2E + Negative NRC | Yes (`L82`) |
| `kivituner` | `tests/ostrich_safety_boundary_test.rs` | 2 | 2 | Ostrich SRAM boundary & `FlashEngineState` isolation | Safety Boundary | No in GHA (`L82`), Yes in `run_serial_ci_suite.sh` (`L40`) |
| Frontend / TS | `src/**/*.test.ts` + `E2E` | `0` for Seed-Key | N/A | **Zero** TS unit or Playwright backend tests cover `list_seed_key_algorithms_cmd`, `compute_oem_seed_key_cmd`, `ecuToolsBridge.ts`, `EcuToolsTab.tsx`, `FlashSafetyFlightCard.tsx` | **Missing Coverage** | **Gap** |

---

## 2. Algorithm-by-Algorithm Test Quality Classification

| Algorithm / Component | Independent External Vector? | Self-Referential / Formula Check? | Determinism & Distinct Seeds? | Endianness & Byte-Length Validation? | Malformed Parameter / Level Error Check? | Malformed Bytecode / Script Bounds Check? | Live Gate Rejection (`!is_mock()`) Tested? |
|---|---|---|---|---|---|---|---|
| `gm_vpw` | **No** | **No** (not invoked in `seed_key_ext_test.rs`!) | **No** | Rejects 4B seed only (`security_vm_test.rs`) | **Missing** (`algo_param > 255` wraps) | **Missing** (skips invalid opcodes) | Tested indirectly via `None`/`unverified` branch (`ops.rs`) |
| `gm_gmlan` | **No** | Yes (`GmSeedKeyBytecodeVm == gm_can_key`) | Partially (`0x0000`, `0x1234`, `0xABCD` in loop) | Rejects 4B seed only | **Missing** (`>255` masked) | **Gap** (live `run_can_key_program` skips invalid opcodes; VM tested with valid GMLAN table) | Same |
| `gm_other` | **No** | **No** | **No** | Rejects 4B seed only | **Missing** | **Missing** | Same |
| `vag_sa2` | **YES (`1` vector):** `sa2_seed_key` README `0x1a1b1c1d -> 0x6a37f02e` | Yes (`VagSa2BytecodeVm == compute_sa2_key`) | Yes (`sa2_seed_key_test.rs`) | Partial: accepts 2B and 4B seeds (`parse_u32_be_from_hex` quirk untested) | N/A | **Yes** (`Sa2Error::{EmptyTape, UnexpectedEnd, UnknownOpcode, StepLimitExceeded}`; also `VagSa2BytecodeVm` `Ok(seed)` tested) | Same |
| `bosch_me7` | **No** | Yes (`seed.rotate_left(5) ^ 0x48A3_5912`) | Yes | Partial: accepts 2B and 4B seeds (untested edge) | Ignores param silently | N/A | **Yes** (`flash_commands_test.rs:455`) |
| `bosch_edc16` | **No** (explicit simulated math) | **No** unit test asserts key formula output | **No** | Partial (accepts 2B/4B) | `algo_param` completely ignored despite Level `1/3` metadata | N/A | **Yes** (`flash_commands_test.rs:343, 503` + `e2e_ecu_flash_lifecycle_test.rs:558`) |
| `subaru_denso_sh705x` | **No** | Yes (registry parity vs `solve_stock_security_key`) | Yes | Partial (accepts 2B/4B) | Ignored silently | N/A | Registry unverified |
| `honda_shindengen_rom` | **No** (synthetic `WRITE_KEY_SIG` ROM) | Yes (`specialized_kernel_sessions` mock) | Determinism untested directly on output! | Rejects 4B seed + empty ROM + missing signature | N/A | ROM length/sig bounds checked | Blocked by `ops.rs:257` (`selected_seed_key_algo == None`); IPC broken (`extra_bytes = None`) |
| `honda_shindengen_recovery` | **No** | Yes (registry vs `compute_recovery_key`) | No distinct-seed output assertion | Rejects missing sig; empty ROM unchecked via registry | N/A | ROM length/sig checked | Same; IPC broken (`extra_bytes = None`) |
| `denso_ram_kernel` | **No** | Yes (`seed_key_ext_test.rs`) | **No** | Accepts 2B/4B | Partial: uses `extra_hex` (`u32::from_str_radix`, any hex length `1..=8`, ignores `extra_bytes`), empty -> `0x6703` | N/A | Registry unverified |
| `saab_trionic7` | **No** | Yes (method `2` only) | **No** | Expects 2B BE (`>2B` unverified in test) | **Missing** (methods `0,1,3,4` & `>4` silent no-op untested) | N/A | Registry unverified |
| `saab_trionic8` | **No** | Yes (level `0xFB` only) | **No** | Expects 2B BE | **Missing** (levels `0x01`, `0xFD`, `0 -> 0xFB` & invalid levels untested) | N/A | Registry unverified |
| `NissanHitachiSeedKey` | **No** | Determinism only (`honda_nissan_test.rs`) | Yes | Fixed `[u8; 4]` signature | N/A | N/A | Unregistered |
| `UniversalSecurityAccess` | **No** | **None observed** | **None observed** | Fixed `[u8; 4]` | N/A | N/A | Unregistered |
| `KawasakiKdsProtocol::calculate_kds_key` | **No** (synthetic ASCII formula) | **None observed** | **None observed** | Fixed `[u8; 4]` | N/A | N/A | Unregistered |

---

## 3. Specific Verification Blind Spots

1. **`1 / 12` Independent External Vectors:** Only `vag_sa2` cites and checks an external upstream reference vector (`0x1a1b1c1d -> 0x6a37f02e`). All remaining 11 registered algorithms and 4 unregistered solvers lack external reference capture or OEM known-answer vectors (`KAT`s).
2. **`parse_u32_be_from_hex` 2-Byte Lenience:** Tests enforce rejecting 4-byte seeds on 2-byte algorithms (`gm_vpw`, `gm_gmlan`, `gm_other`, `honda_shindengen_rom`), yet **zero tests** check whether passing a 2-byte hex seed (`"1234"`) to a 4-byte algorithm (`vag_sa2`, `bosch_me7`, `bosch_edc16`, `subaru_denso_sh705x`, `denso_ram_kernel`) fails or zero-pads MSB (`0x00001234`).
3. **Zero Tauri Calculator Tests:** `list_seed_key_algorithms_cmd` and `compute_oem_seed_key_cmd` have **no tests** in `src-tauri/tests/`, which allowed `compute_oem_seed_key_cmd`'s `extra_bytes = None` defect (`honda_shindengen_*` unusable from UI) to ship undetected.
4. **Partial CI Binary Selection:** Neither `.github/workflows/ci-regression.yml` nor `tests/scripts/run_serial_ci_suite.sh` executes `sa2_seed_key_test`, `honda_nissan_test`, `protocol_uds_canfd_test`, `flash_engine_test`, or `flash_writer_test`.
5. **Untested Error Paths:**
   - Invalid hex strings, odd-length hex strings, `"0x"` prefix edge cases on `parse_u16_be_from_hex` / `parse_u32_be_from_hex` / `decode_hex_bytes`.
   - `algo_param > 255` on `gm_vpw`/`gm_gmlan`/`gm_other`/`saab_trionic7`/`saab_trionic8`.
   - Invalid opcodes inside `GM_VPW_KEY_TABLE`, `GM_GMLAN_KEY_TABLE`, and `GM_OTHER_KEY_TABLE` (`#0` starts with invalid/unhandled byte `0xB6` in VPW / `0x47` in GMLAN).
