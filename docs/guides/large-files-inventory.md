# Repository Source-Size Budget & Large Files Inventory (`<= 1,500` Lines Policy)

Verified across `crates/`, `src/`, and `src-tauri/src/` on **2026-12-10 (`v0.1.15`)**: **`0` source code files (`*.rs`, `*.ts`, `*.tsx`) exceed `1,500` lines**.

---

## 1. Current Modularity Status (`0` Code Files Over `1,500` Lines)

Measured via:

```bash
find src src-tauri/src crates -type f \( -name '*.ts' -o -name '*.tsx' -o -name '*.rs' \) -exec wc -l {} + | awk '$1 > 1500 && $2 != "total" {print}'
```

All legacy monolithic files from the 2026-12-03 baseline have been decomposed along clear responsibility boundaries:

| Former Monolith | Modularized Structure (`<= 1,500` Lines per File) |
|---|---|
| `crates/kivi-scanner/src/map_confirmation.rs` | `map_confirmation.rs`, `map_confirmation_blind.rs`, `map_confirmation_definition.rs`, `map_confirmation_evidence.rs`, `map_confirmation_types.rs`, `map_confirmation_xref.rs` |
| `crates/kivi-scanner/src/map_classifier_strict.rs` | `map_classifier.rs`, `map_classifier_identity.rs`, `map_classifier_resolution.rs`, `map_classifier_rules.rs`, `map_classifier_schema.rs`, `map_classifier_signature.rs`, `map_classifier_strict.rs`, `map_classifier_validation.rs` |
| `crates/kivi-scanner/src/definition_compatibility.rs` | `definition_compatibility.rs`, `definition_compatibility_{adapters,axis,precedence,rom_eval,rom_helpers,safety_matrix,schema}.rs` |
| `crates/kivi-scanner/src/confidence_provenance.rs` | `confidence_provenance.rs`, `confidence_provenance_{canonical,corroboration,schema,store}.rs` |
| `crates/kivi-scanner/src/workspace_reconcile.rs` | `workspace_reconcile.rs` (`1,437`) + `map_source_authority.rs` (`143`) |
| `crates/kivi-scanner/src/regression_benchmark.rs` | `regression_benchmark.rs` (`1,386`) + `regression_benchmark_{fixtures,families,families_r3_r5,corpus}.rs` |
| `src-tauri/src/commands/rom.rs` | `rom.rs`, `rom_eval.rs`, `rom_firmware_containers.rs`, `rom_matrix_codec.rs`, `rom_mutation_guard.rs`, `rom_reference_verify.rs`, `rom_session_lifecycle.rs`, `rom_xdf_safety_gate.rs`, `rom_xdf_workspace.rs` |
| `src-tauri/src/commands/scanner_v3.rs` | `scanner_v3.rs` (`1,380`) + `scanner_v3_reviews.rs` (`424`) + `scanner_v3_tests.rs` (`155`) |
| `src/lib/ruleMatchingContract.ts` | `ruleMatchingContract.ts` (`92`) + `src/lib/classifier/{classificationDecisions,classifierSchema,identityVerification,localRuleEvaluator,rulepackValidation,signatureMatcher}.ts` |
| `src/stores/slices/mapDefsAndRomSlice.ts` & `mapSessionProjectSlice.ts` | `mapDefsAndRomSlice.ts` (`889`) + `mapChecksumActionsSlice.ts` (`821`); `mapSessionProjectSlice.ts` (`1,445`) + `mapProjectActionsSlice.ts` (`213`) |
| `src/__tests__/components/editor/phase1cComponents.test.ts` & `phase1cG11_1ScalarConsistency.test.ts` | `phase1cComponents.test.ts` (`752`) + `phase1cComponentsHarness.ts` (`238`) + `phase1cComponentsEfG.test.ts` (`892`); `phase1cG11_1ScalarConsistency.test.ts` (`1,384`) + `phase1cG11_1ScalarErrorScrub.test.ts` (`162`) |

---

## 2. Non-Code Embedded Data Assets (`> 1,500` Lines)

| Lines | Path | Role & Usage Boundary |
|---:|---|---|
| `28,592` | [`crates/kivi-scanner/data/rulepack_v3_distilled.json`](../../crates/kivi-scanner/data/rulepack_v3_distilled.json) | Generated JSON rulepack embedded at compile time via `include_str!` in [`rule_distiller.rs`](../../crates/kivi-scanner/src/rule_distiller.rs#L1050) and parsed lazily once (`OnceLock`). |

Reference sample repositories (`reposample/`), local knowledge-graph caches (`graphify-out/`), internal research fixtures, build outputs (`target/`, `dist/`), and `node_modules/` are excluded/gitignored from source distribution.
