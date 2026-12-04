# Regression Suites Index (Synthetic CI vs Read-Only Corpus)

Regression gates are partitioned strictly between self-contained PR CI checks (`.github/workflows/ci-regression.yml`) and optional read-only workstation corpus suites:

- **Self-Contained Phase 1D / Phase 2 Synthetic Benchmarks (`crates/kivi-scanner/tests/`):**
  - `phase1d4_regression_benchmark_test.rs` (`40` deterministic fixtures + scorecard schema)
  - `phase2_blind_v3_benchmark_test.rs` (`20` probes across P2-01..P2-06)
  - `phase2a_identity_closure_test.rs` (`BMW`, `VAG`, `Suzuki`, `GM`, `Honda` identity & MCU closure)
  - `phase2b_identity_closure_benchmark_test.rs` (`26` synthetic cases + `ZC-01..ZC-20` zero-conflict gates)
  - `phase1d2_parity_vectors_test.rs` & `phase1d3_parity_vectors_test.rs` (consume `tests/fixtures/*.json`)
- **Filtered Corpus-Dependent CI Binaries (Excluded in PR Gate):**
  - `--skip` filters on `damos_parse_test`, `damos_wave2_parity_test`, `pair_verify_detailed_test`, `rom_identity_test`, `phase1d2_strict_rule_matching_test`, `mcu_verification_test`, `definition_compatibility_test`, `map_confirmation_test`, and `phase1d1_safety_gates_test`.
  - Standalone corpus-only binaries: `phase1d1_variant_verify_test.rs`, `phase1d3_multi_ecu_benchmark_test.rs`, `blind_v3_ecu_master_test.rs`, `bin_xdf_647_pairs_test.rs`, and `4` `#[ignore]` local-corpus fidelity/rulepack tests.
- **Automated Serial Runner:** Execute `bash tests/scripts/run_serial_ci_suite.sh`.
