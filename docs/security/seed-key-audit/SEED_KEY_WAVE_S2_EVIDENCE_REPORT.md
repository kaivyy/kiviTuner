# Seed-Key Wave S2 — Independent Evidence & Unregistered Solver Review Report

- **Date:** `2026-12-04`
- **Repository Target:** `kiviTuner` (`HEAD` `3ed1c8dc75b0f6a34435d1c91f1a6d9291b3bf31` + Wave S1/S2 working tree)
- **Closes Roadmap Findings:** `SK-AUD-02` (Known-Answer Evidence Gap) & `SK-AUD-11` (Unregistered / Parallel Solver Disposition)
- **Primary Evidence Catalog:** [`seed_key_known_answer_vectors.md`](evidence/seed_key_known_answer_vectors.md)

---

## 1. Executive Verdict

Wave S2 establishes a strict, honest evidence boundary across all **`12` registered Seed-Key algorithms** and **`4+` unregistered/parallel solvers** without modifying live-hardware policy:

- **`12 / 12` registered algorithms enforce `verified_for_live_hardware: false`**.
- **Independent External KAT Coverage (`1 / 12`):** `vag_sa2` now verifies **`2 / 2`** upstream MIT-published known-answer vectors from upstream `sa2_seed_key` (`0x1A1B1C1D -> 0x6A37F02E` AND `0xA04EB1ED -> 0x3C7876D8`) both directly on [`Sa2SeedKey`](../../../crates/kivi-flashing/src/sa2_seed_key.rs) AND through [`compute_oem_seed_key`](../../../crates/kivi-flashing/src/seed_key_registry.rs#L263-L284).
- **Remaining Registered Solvers (`10` unverified offline math + `1` explicit simulated placeholder):** Documented honestly as **`NOT_AVAILABLE`** for external KATs and backed by algebraic specification cross-checks (`honda_shindengen_rom` `V7 > 0` / `V7 == 0`, `saab_trionic7` methods `0..=4`, `saab_trionic8` `0x01`/`0xFB`/`0xFD`, `gm_*` `0xFFFF` bypass) plus strict Wave S1 rejection guards (`algo_param` bounds, malformed hex, bad opcodes, missing ROM signatures).
- **Real Vault Signature Check (`$ECU_MASTER_DB/01_MOTORCYCLES/HONDA`):** Scanned all Honda `.bin`/`.ori`/`.rom` dumps in the read-only vault for `WRITE_KEY_SIG` (`11 12 13 14 15 15 17`) and `RECOVERY_KEY_SIG` (`91 91 0D 00 9E 8D`). **`0` files matched**, confirming that Honda vault binaries are Keihin PGM-FI dumps and no real Shindengen dump exists in the offline corpus for real-ROM KAT derivation.
- **Simulation & Live Defense-in-Depth Confirmed:** Both `bosch_edc16` (`"Bosch EDC16 Simulated Benchmark Transform (Single Mode)"`) and `KawasakiKdsProtocol::calculate_kds_key` (`KDS_KEY_IS_SIMULATED_PLACEHOLDER == true`) are explicitly labeled simulated placeholders, and [`UdsHardwareKernelSession`](../../../crates/kivi-flashing/src/hardware_kernel_session.rs) / [`HondaKLineKernelSession`](../../../crates/kivi-flashing/src/specialized_kernel_sessions.rs) / [`RamKernelHardwareSession`](../../../crates/kivi-flashing/src/specialized_kernel_sessions.rs) fail closed before transmitting any frame on `!is_mock()`.

---

## 2. Verification Scope Executed After Wave S2 Test Additions

Added `wave_s2_seed_key_vectors_and_unregistered_engine_checks` to [`seed_key_ext_test.rs`](../../../crates/kivi-flashing/tests/seed_key_ext_test.rs#L223-L307) and re-executed all 5 offline Seed-Key crates (`--test-threads=1`):

| Suite | Result | Verified Scope |
|---|---|---|
| [`honda_nissan_test.rs`](../../../crates/kivi-flashing/tests/honda_nissan_test.rs) | `26 passed; 0 failed` | Shindengen framing, `WRITE_KEY_SIG` / `RECOVERY_KEY_SIG` rejection, `NissanHitachiSeedKey::compute_key2` determinism & sensitivity |
| [`protocol_uds_canfd_test.rs`](../../../crates/kivi-flashing/tests/protocol_uds_canfd_test.rs) | `36 passed; 0 failed` | `SeedKeyAlgorithm::default()` (`bosch_me7`), `SecurityLockoutWatchdog` `0x36`/`0x37`, `UdsFlashingSession` |
| [`sa2_seed_key_test.rs`](../../../crates/kivi-flashing/tests/sa2_seed_key_test.rs) | `14 passed; 0 failed` | Both MIT `sa2_seed_key` published vectors (`0x6A37F02E` & `0x3C7876D8`), nested `FOR`/`NEXT`/`BCC`/`BRA`/`SUB`, `STEP_LIMIT` |
| [`security_vm_test.rs`](../../../crates/kivi-flashing/tests/security_vm_test.rs) | `16 passed; 0 failed` | `VagSa2BytecodeVm`, `GmSeedKeyBytecodeVm`, `FeistelCanKernelSecurity`, 4B-on-2B rejections |
| [`seed_key_ext_test.rs`](../../../crates/kivi-flashing/tests/seed_key_ext_test.rs) | `5 passed; 0 failed` | `12/12 verified_for_live_hardware == false`, Wave S1 strict bounds, live kernel fail-closed check (`tx_count == 0`), Wave S2 upstream SA2 vectors, T7/T8/Shindengen algebraic checks, `UniversalSecurityAccess` & `KawasakiKdsProtocol` placeholder checks |
| **TOTAL** | **`97 passed; 0 failed`** | Zero mock/CI exclusions; zero physical ECU communication |

---

## 3. Physical Bench Prerequisites (Still `0 / 12` Authorized)

Before any single `(algorithm_id, ecu_profile, sw_part_number)` can leave `verified_for_live_hardware: false`, Stages 1–8 of [`validation-roadmap.md`](validation-roadmap.md#L21-L49) must be executed with stabilized `12.6–13.8 V` bench power, non-destructive `0x10` + `0x27` capture (without erase/write `0x31/0x34/0x36`), archived `.asc`/`.jsonl` bus traces across `>= 3` power cycles, and profile-scoped metadata promotion (leaving `bosch_edc16` and `calculate_kds_key` permanently barred until genuine OEM algorithms replace the placeholders).
