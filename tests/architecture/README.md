# Architecture, Parity & Contract Tests Index

Architecture verification tests validate cross-layer invariants between Rust and TypeScript:

- **Rust ↔ TypeScript Parity Contracts:**
  - `tests/fixtures/phase1d2_parity_vectors.json` <-> `crates/kivi-scanner/tests/phase1d2_parity_vectors_test.rs` + `src/__tests__/lib/phase1d2StrictRuleMatching.test.ts`
  - `tests/fixtures/phase1d3_parity_vectors.json` <-> `crates/kivi-scanner/tests/phase1d3_parity_vectors_test.rs` + `src/__tests__/lib/confidenceProvenanceContract.test.ts`
  - `src-tauri/tests/phase1c_tauri_parity_test.rs` (IPC serialization, bounds, savepoint isolation & matrix extraction parity checks)
- **Authority, UI Layout & Integration Tests (`src/__tests__/**/*.test.ts`):**
  - `src/__tests__/lib/archF04AuthorityParity.test.ts` (prevents silent fallback bypass of Rust IPC errors)
  - `src/__tests__/lib/slice4PriorityAIntegrations.test.ts` (end-to-end Priority A desktop bridge wiring)
  - `src/__tests__/lib/nativeMenuBridge.test.ts` + `src-tauri/src/native_menu.rs` unit test (`48` macOS menu IDs 1:1)
  - `src/__tests__/stores/useMapStore.race.test.ts` (async write/load/tab-switch concurrency race guarantees)
  - `src/__tests__/components/workspace/responsiveHoverLayout.test.ts` (non-shifting Memory Map / Curve hover readout rows & Surface 3D HUD clearance)
