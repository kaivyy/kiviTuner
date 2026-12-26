# Feature-Gated Hardware Backend Architecture (`pilot-lutara`)

This document describes the optional `kivi-flashing` backend adapter added in `pilot-lutara/src/hw_backend.rs` and the companion Phase 6B-6C simulated workflow UI (`pilot-lutara/src/hw_workflow.rs`).

## 1. Feature Isolation & Zero Default Bloat

In `pilot-lutara/Cargo.toml`:

- `default = []` (offline + pure-Rust `hw_sim.rs` simulator only)
- `hardware-backend = ["dep:kivi-flashing"]` (links `../crates/kivi-flashing` with `default-features = false`, keeping `j2534-ffi` / `libloading 0.9` DLL loading disabled)
- `hardware-sim-backend = ["hardware-backend", "kivi-flashing/test-doubles"]` (enables in-memory `MockDevice` and `MockKernelSession` end-to-end orchestration)

Verified dependency hygiene:
- `cargo tree --no-default-features --locked --offline` contains **zero** `kivi-flashing`, `serialport`, `winreg`, `libloading 0.9`, `tokio`, or `reqwest` entries (only the pre-existing `libloading 0.8.9` pulled transitively by `lutara-platform` / Wayland / `winit`).
- `hardware-sim-backend` stripped Linux x64 release delta (`lto = "thin"`): **`+22,448 B`** (`14,364,760 B` vs `14,342,312 B`; prior non-LTO baseline was `+43,352 B`).
- `pilot-lutara/src/hw_backend.rs` inherits `#![forbid(unsafe_code)]` and now has live runtime wiring in `hw_workflow.rs` and `modals/flash.rs` (zero `#[allow(dead_code)]`, `verify_hardware_lock_gate()`, `verification_matrix_rows()`, `validate_dry_run_safety()`, `build_recovery_checkpoint_bytes()`/`inspect_recovery_checkpoint()`, and `run_virtual_ecu_cycle()` behind `hardware-sim-backend`).

## 2. Reused `kivi-flashing` Modules

`hw_backend.rs` intentionally restricts itself to APIs verified stable across both committed `7c7a4e3` and newer local domain work:

- `kivi_flashing::hardware_matrix`: `hardware_verification_matrix()`, `is_tier_write_locked_by_default()`, `HardwareTargetCapability`, `HardwareVerificationTier` (surfaces all targets as `ExperimentalUntested` and write-locked by default).
- `kivi_flashing::flash_safety`: `check_flash_safety()`, `FlashSafetyPolicy::strict()`, `FlashTarget`, `VoltagePolicy`.
- `kivi_flashing::flight_recorder`: `BusFlightRecorder`, `BusDirection` (bounded capture and JSONL export).
- `kivi_flashing::recovery_journal`: `RecoveryJournalManager`, `JournalStage` (CRC32-protected checkpoint serialize/deserialize and resume offset).
- Under `hardware-sim-backend` only: `MockDevice`, `ScriptedReply`, `MockKernelSession`, `dump_ecu_with_progress`, and `flash_ecu_with_options_and_progress` (strictly in-memory, zero OS ports or vendor DLLs).

## 3. Unconditional Safety Locks

1. `attach_physical_transport(_)` unconditionally returns `Err(BackendError::PhysicalHardwareDisabled)`.
2. `execute_live_ecu_write(_, _)` unconditionally returns `Err(BackendError::WriteOperationBlocked)`.
3. Diagnostic write, security access (`0x27`), and actuator control (`0x2F`) remain blocked in both `hw_sim.rs` and `hw_backend.rs`.
4. `modals/flash.rs` exposes the Phase 6B-6C simulated workflow strictly offline: Hardware Verification Matrix summary, 6-item validation checklist, 2-step dry-run confirmation arm/confirm/cancel, simulated progress & cleanup status, recovery journal state (`Clean` / `CheckpointReady` / `VaultSaved` / `Cleared`), and redacted recent activity log alongside `.ASC`/`.JSONL` export.

## 4. Physical Qualification Gates

- **Phase 6B-6B (Physical Read-Only Attach):** `BLOCKED` pending authorized hardware, bench power supply, and owner sign-off.
- **Phase 6B-6C (Physical ECU Flash/Recovery):** `BLOCKED` pending Phase 6B-6B pass, seed/key and checksum sign-off, and sacrificial bench ECU.
