# Test Fixture Requirements & Classification (`pilot-lutara` & linked `kivi-*`)

This document separates mandatory portable tests from private-corpus and local-research fixtures so clean checkouts behave predictably without committing proprietary ROMs, private vehicle identifiers, or external research material.

## 1. Test Tiers

| Tier | Scope | Fixture Source | Clean-Checkout Behavior |
| --- | --- | --- | --- |
| Tier 1: Mandatory Portable | `pilot-lutara` unit/editing/workspace/hw-sim/interaction/updater tests + synthetic blind-scan recall + `9` linked `kivi-*` crate suites | Deterministic in-memory synthetic generators inside repo | Runs by default; must pass with `0` failures |
| Tier 2: External Corpus (`#[ignore]`) | `kivi-scanner` local proprietary ECU corpus benchmarks (`6` existing `#[ignore]` tests) + `tests/confirmed_pairs_recall_test.rs` (`3` tests requiring gitignored `docs/migration/PAIRING_INDEX.md` and `ECU_MASTER_DB`) | Local read-only `ECU_MASTER_DB` directory and generated `docs/migration/PAIRING_INDEX.md` | Explicitly marked `#[ignore]` on reviewable branch `fix/kivi-scanner-portable-tests`; never fails portable CI |
| Tier 3: Local Research Ablation | `kivi-scanner` example `wave3_3_p1_ablation` requiring gitignored `research/wave-3.3/variants/axis_anchored_ablation.rs` | Local read-only `research/wave-3.3/` tree | Feature-gated behind `local-research-ablation` on reviewable branch `fix/kivi-scanner-portable-tests`; excluded from normal clean-checkout `--examples` builds |

## 2. Reviewable Isolated Branch (`fix/kivi-scanner-portable-tests` @ `50b264e`)

Because `migration/lutara` isolates all native migration edits inside `pilot-lutara/` without mutating shared domain crates on production `main` or overlapping pre-existing user changes, the portable test-gating fix lives on a separate unmerged local branch `fix/kivi-scanner-portable-tests` (`50b264e01e52f2404a07451e13434293baf6cadd`, verified **`1,395 passed; 0 failed; 9 ignored`** across all 9 linked crates + `kivi-scanner --examples` check PASS):

1. `crates/kivi-scanner/tests/confirmed_pairs_recall_test.rs`: marks the 3 index/corpus-dependent tests with `#[ignore = "requires local gitignored docs/migration/PAIRING_INDEX.md and ECU_MASTER_DB corpus"]` without removing or weakening any assertion.
2. `crates/kivi-scanner/Cargo.toml`: defines `local-research-ablation = []` and marks `wave3_3_p1_ablation` with `required-features = ["local-research-ablation"]`.

## 3. Running Tiers Explicitly

For the published dev.10 pilot, run the [clean-checkout guard and simulator checks](PLATFORM_BUILD_GUIDE.md) before refreshing test artifacts. Verify synthetic source bytes before and after the file and editing suites. Keep the original dev.9 artifact manifest tied to `fa50979` until the maintenance build passes.

```sh
# Tier 1: portable pilot tests (always offline-safe)
cargo +stable test --locked --offline --manifest-path pilot-lutara/Cargo.toml

# Tier 1: portable 9-crate domain tests on fix/kivi-scanner-portable-tests
cargo +stable test --locked --offline --manifest-path Cargo.toml \
  -p kivi-core -p kivi-defs -p kivi-checksum -p kivi-telemetry \
  -p kivi-project -p kivi-diff -p kivi-scanner -p kivi-formats -p kivi-physics

# Tier 2: external corpus tests (only when ECU_MASTER_DB & PAIRING_INDEX.md are present locally)
cargo +stable test --locked --offline -p kivi-scanner -- --ignored

# Tier 3: local research ablation example (only when research/wave-3.3/ is present locally)
cargo +stable build --locked --offline -p kivi-scanner --features local-research-ablation --example wave3_3_p1_ablation
```

## Pre-`0.1.0-dev.8` Verification Counts (`50b264e`, `a782d42`)

- Tier 1 (`fix/kivi-scanner-portable-tests` @ `50b264e`, 9 linked crates, `--lib --tests`, `--examples`, `--doc`): **`202` suites, `1,395` passed, `0` failed, `9` ignored** (all `9` local-corpus tests).
- `pilot-lutara` (`a782d42`): **`75/75` passed, `0` failed, `0` ignored** (includes `scanner_handles_multi_endian_bounds_and_truncated_roms_safely`, 8-case updater validation, and 3 `hash_worker` adversarial tests).

## `0.1.0-dev.8` Preflight Counts (`087b368`, `50b264e` untouched)

- Tier 1 (`fix/kivi-scanner-portable-tests` @ `50b264e`): untouched, **`202` suites, `1,395` passed, `0` failed, `9` ignored** (local-corpus tests).
- `pilot-lutara` (`087b368`): **`77/77` passed, `0` failed, `0` ignored** (adds `closing_last_large_document_releases_memory_map_and_sources` and `coalesced_multidoc_dirty_edits_both_complete_hash_verification`).

## Historical Native Test Counts & Portable Test Kit (`e94242e`)

- `pilot-lutara` default profile: **`82/82` passed, `0` failed, `0` ignored** (adds `shortcuts_modal_guard_empty_inspector_and_cached_bindiff`, `hw_sim_dry_run_rejects_dirty_boot_block_overlap`, `workflow_matrix_two_step_dry_run_and_journal_lifecycle`, `manifest_validator_verifies_ed25519_minisig_and_fails_closed`, `os_config_paths_and_readonly_legacy_import_work`).
- `pilot-lutara` `--features hardware-sim-backend`: **`86/86` passed, `0` failed, `0` ignored** (adds 4 `hw_backend::tests` covering `kivi-flashing` matrix, unconditional physical/write block, safety gate + journal + flight recorder, and `MockDevice`/`MockKernelSession` virtual cycle + cleanup).
- Portable synthetic owner test kit (`kiviTuner-Native-Final-Migration-Test-Kit.zip`): `11` deterministic synthetic fixtures under `fixtures/`, zero customer ROMs or secret signing keys.
