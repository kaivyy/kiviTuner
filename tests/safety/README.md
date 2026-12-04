# Hardware & Calibration Safety Boundary Tests Index

All safety boundary tests operate **strictly offline** via mock/virtual devices (`is_mock() == true`, `MockOstrichEmulator`) or POSIX PTY loopbacks — never touching real ECUs or live serial/CAN adapters:

- **Ostrich 2.0 Isolation & Fail-Closed Handshake:**
  - `crates/kivi-protocol/src/ostrich.rs` (`#[cfg(test)]`: `4` unit tests verifying `'V'` handshake, bounds, zero-TX reject, disconnect invalidation)
  - `src-tauri/tests/ostrich_safety_boundary_test.rs` (`2` Tauri boundary tests isolating Ostrich from flash state/engines)
- **Live Seed-Key Fail-Closed & VM Sandboxing:**
  - `crates/kivi-flashing/tests/seed_key_ext_test.rs` (`12/12` algorithms report `verified_for_live_hardware: false`)
  - `crates/kivi-flashing/tests/security_vm_test.rs` (`16` bytecode VM bounds/safety tests)
  - `crates/kivi-flashing/tests/flash_safety_test.rs` (`14` pre-flash interlock tests)
  - `src-tauri/tests/flash_commands_test.rs` (`22`), `e2e_ecu_flash_lifecycle_test.rs` (`3`), `security_hardening_test.rs` (`3`), `wave1_safety_test.rs` (`2`)
- **Auto-Tune Apply Safety Gate:**
  - `crates/kivi-scanner/tests/phase1d3_parity_vectors_test.rs`, `phase2b_identity_closure_benchmark_test.rs` (`ZC-18`), and `src/__tests__/components/autotune/autoTuneReviewModel.test.ts` / `src/__tests__/lib/confidenceProvenanceContract.test.ts` (verifying `auto_tune_apply_allowed === false` across all 6 compatibility grades).
