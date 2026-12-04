# Large Repository Files Inventory (`> 1,500` Lines)

Baseline source-size inventory for `kiviTuner` repository measured after Phase 2 verification (2026-12-03).

---

## 1. `kiviTuner` Source Code Files Over 1,500 Lines (`9` Files Total)

Measured via `find crates src src-tauri \( -path './src-tauri/target' -o -path './src-tauri/gen' \) -prune -o -type f \( -name '*.rs' -o -name '*.ts' -o -name '*.tsx' \) -print0 | xargs -0 wc -l`.

### 1.1 Runtime / Production System Files (`6` Source Files + `1` Embedded Rulepack)

These files compile into or execute inside the desktop Tauri application (`kivituner` / React UI):

| Lines | Path | Role & Production Callers |
|---:|---|---|
| `3,449` | [`crates/kivi-scanner/src/map_confirmation.rs`](../../crates/kivi-scanner/src/map_confirmation.rs) | Blind & definition map confirmation + M1–M10 diagnostics; called by `commands::rom`, `commands::smart_import`, and `blind_v3.rs`. |
| `2,482` | [`crates/kivi-scanner/src/map_classifier_strict.rs`](../../crates/kivi-scanner/src/map_classifier_strict.rs) | Strict rule matcher and MCU verification containment; included via `#[path = "map_classifier_strict.rs"]` in `map_classifier.rs`. |
| `2,300` | [`src/lib/ruleMatchingContract.ts`](../../src/lib/ruleMatchingContract.ts) | Frontend rule matching & MCU verification contract; imported by `ScannerDrawer.tsx`, `BlindScanTab.tsx`, `workbenchBridge.ts`, `calibrationWorkbenchController.ts`, etc. |
| `2,227` | [`crates/kivi-scanner/src/definition_compatibility.rs`](../../crates/kivi-scanner/src/definition_compatibility.rs) | Definition compatibility grading & Auto-Tune safety gate; called by `commands::rom`, `commands::smart_import`, and `commands::smart_import_xdf`. |
| `1,630` | [`src-tauri/src/commands/rom.rs`](../../src-tauri/src/commands/rom.rs) | Tauri desktop ROM load/save, matrix extraction, and compatibility commands (`commands::rom`). |
| `1,625` | [`crates/kivi-scanner/src/confidence_provenance.rs`](../../crates/kivi-scanner/src/confidence_provenance.rs) | 12-dimension confidence model, provenance ledger, and contradiction guards; shared across `kivi-scanner` and `commands::rom`. |
| *(Data)* `28,592` | [`crates/kivi-scanner/data/rulepack_v3_distilled.json`](../../crates/kivi-scanner/data/rulepack_v3_distilled.json) | Embedded at compile time via `include_str!` in [`rule_distiller.rs`](../../crates/kivi-scanner/src/rule_distiller.rs#L1050) (`14` bundled V3 rule groups / `303` rules). |

### 1.2 Test / Benchmark-Only Source Files (`3` Source Files)

These files do **not** run in the shipping user runtime path:

| Lines | Path | Role & Usage Boundary |
|---:|---|---|
| `4,491` | [`crates/kivi-scanner/src/regression_benchmark.rs`](../../crates/kivi-scanner/src/regression_benchmark.rs) | Compiled inside `kivi-scanner` (`pub mod`), but invoked exclusively by [`phase1d4_regression_benchmark_test.rs`](../../crates/kivi-scanner/tests/phase1d4_regression_benchmark_test.rs); never called by `src-tauri`. |
| `1,807` | [`src/components/editor/phase1cComponents.test.ts`](../../src/components/editor/phase1cComponents.test.ts) | Frontend component test suite (`node --test`); not imported by production UI modules. |
| `1,540` | [`src/components/editor/phase1cG11_1ScalarConsistency.test.ts`](../../src/components/editor/phase1cG11_1ScalarConsistency.test.ts) | Scalar consistency unit test suite (`node --test`); not imported by production UI modules. |

---

## 2. Workspace Non-Build Total (`95` Files Total)

Across the entire repository excluding build/VCS/dependency trees (`target`, `node_modules`, `.git`, `dist`, `src-tauri/target`, `src-tauri/gen`), **95 files** exceed `1,500` lines. Apart from the 9 source files and bundled rulepack listed above, the remainder (`85` files) consists of:
- Local knowledge-graph caches (`graphify-out/*/graph.json`, `manifest.json`, `GRAPH_REPORT.md`)
- Reference sample repositories (`reposample/` archives, binaries, JAR/DLL assets, `.git` packs)
- Historical review diffs (`.superpowers/sdd/review-*.diff`)
- Research benchmarks, migration inventories, lockfiles (`Cargo.lock`, `package-lock.json`), installer bitmaps (`sidebar.bmp`, `header.bmp`), and test fixtures (`phase1d2_parity_vectors.json`).
