# kiviTuner Native Offline Calibration Editing Architecture (`Phase 6B-1`)

> **Current pin note:** Historical Phase 6B-1 record (`=0.1.0-dev.6`). Active `pilot-lutara` now runs on published `crates.io` `lutara = "=0.1.0-dev.8"` with `FB-1` (`.font_family("JetBrains Mono")` on `DataGrid`/`HexView`), `FB-2` (window placement), and `FB-3` (`ShortcutMap` / `ui.take_command_shortcut()`) adopted. See [MIGRATION.md](MIGRATION.md).

Authoritative architecture reference for document-owned offline calibration editing inside `pilot-lutara/` on branch `migration/lutara`, consuming the published **`crates.io` `lutara = "=0.1.0-dev.6"`** registry pin (`features = ["desktop-cpu", "visualization"]`, zero `[patch.crates-io]`, zero new external dependencies, `#![forbid(unsafe_code)]`).

## 1. Authoritative Ownership & Memory Model

`DocumentSession` (`src/document.rs`, parsing/encoding/coalescing helpers in `src/document_parse.rs`) is the single source of truth for every loaded ROM document:

- **`original: MemoryMap`** (immutable stock baseline): never mutated by any UI action, test helper, or revert path. Integrity is continuously verified via SHA-256 (`b359edbde3c6818309abdfc1cea6a4102d2040e589394ff024aa4382852e21a2`) and CRC32 (`0xc84a44f6`).
- **`shadow: MemoryMap`** (4 KiB paged Copy-on-Write working memory): initialized via O(1) `original.clone()` so a clean session shares all pages and reports `0` edited bytes (`is_dirty() == false`, `0 B` CoW delta). A single cell edit dirties exactly one 4 KiB page (`4,096 B` unique shadow residency).
- **`donor_compare: MemoryMap`** (read-only historical 119-byte fixture diff): strictly separated from `shadow` so user edits are never conflated with fixture deltas.
- **`undo: UndoHistory`** (`kivi_core::undo_history::UndoHistory::with_limits(256, 16 MiB)`): document-owned bounded undo/redo stack capturing exact `BytePatch` deltas across Matrix, Scalar/Flag, Hex, and atomic revert transactions.
- **Dirty & checksum state:** `changed_offsets: Arc<HashSet<usize>>`, coalesced `changed_ranges: Vec<(usize, usize)>`, `diff_clusters: Vec<DiffCluster>`, `shadow_crc32`, and `shadow_mod256` are recomputed atomically per committed transaction via `MemoryMap::diff_bytes_against`. Overlapping edits and aliased maps (`Main Fuel Injection` and `Cranking Fuel Curve` at `0x0400`) never double-count changed bytes and return to `is_dirty() == false` when restored to stock values.

## 2. Transaction Pipeline & Domain Reuse

Every edit reuses existing kiviTuner domain crates directly without duplicating math in widgets:

1. Validate document identity, writable `MapDef` (`!def.read_only`), bounds, and multi-byte EOF safety.
2. Parse and validate user input (`parse_cell_input` / `parse_hex_word_input`) using `kivi_defs::expr::{dtype_numeric_bounds, evaluate_scaling, invert_scaling_for_dtype_strict}`. Malformed, empty, non-finite (`NaN`, `inf`, `-inf`), fractional integer, and out-of-range values fail before mutating `shadow` or `undo`.
3. Encode with endian correctness (`encode_raw_exact` / `encode_raw_masked` preserving non-masked bits on `MapKind::Flag`). `format_cell_for_edit` (`RawHex`) emits two's-complement padded hex per `DType`; `format_hex_word_for_edit` formats endian-interpreted word values so Little-Endian and Big-Endian `U16`/`I16`/`U32`/`I32`/`F32` round-trip cleanly without byte-swapping.
4. Apply planned writes atomically via `MemoryMap::write_slice_deferred_hash`, filter out no-ops (`old_bytes == new_bytes`), push a bounded `BytePatch` transaction, invalidate redo history on a new edit, recompute hashes/diffs, and bump `revision: u64`.
5. Reuse `kivi_defs::map_ops::{apply_selection_edit, interpolate_matrix_region}` for `+0.25`/`-0.25` step and bilinear interpolation, and `kivi_defs::smoothing::gaussian_smooth_3x3` for 3x3 smoothing (borders preserved).

## 3. Cross-View Synchronization

Views never maintain private shadow buffers:

- `PilotApp::sync_sources()` performs O(1) CoW `Arc` refresh of `PilotMapGridSource` and `PilotRomHexSource` only when `session.revision()` advances.
- **Calibration Matrix (`src/matrix.rs`):** amber highlight on cells where `shadow != original` (or `donor_compare` in Compare mode), integrated inline edit bar (`[r,c] 0xADDR`, `Stock`, `TextInput`, `Apply`/`Cancel`/`Orig`), full-width validation feedback row, live `curve_profile_chart`.
- **Scalar & 16-bit Flag (`src/scalar.rs`):** interactive `-/+`, `TextInput`, `Apply`, `Revert Stock`, live delta/%, and 16-bit `bit_toggle` switches sharing the same `DocumentSession`.
- **Hex Viewer (`src/hex_tools.rs`):** editable `HexView` with compact word-editor bar, live `inspector_line` showing `[Orig: 0xXX]`, and `"Offline Editing ({N} edited B)"` status footer.
- **Waveform (`src/waveform.rs`), 3D Surface (`src/surface3d/`), Inspector (`src/panels.rs`), Explorer (`src/shell/explorer.rs`), Chrome (`src/shell/chrome.rs`), BIN Diff (`src/modals/bindiff.rs`):** all read directly from `DocumentSession`. BIN Diff explicitly toggles `Session Edits` vs `Donor Fixture`.

## 4. Safety Boundary & Unsaved Changes

- Hardware writes, flashing, J2534, CAN, and serial I/O remain disabled in UI and actively blocked in runtime dispatch via `DocumentSession::reject_hardware_write() -> Err(EditError::HardwareWriteForbidden)` for keys `flash_write`, `flash_erase`, `autotune_apply`, and `ecu_write`.
- `export_synthetic_copy` is test-only (`#[cfg(test)]`) and refuses paths outside `std::env::temp_dir()`.
- `ModalKind::UnsavedChanges` guards `close_rom`, `load_defined`, `load_rom`, `reset_session`, and main window close (`win_controls/close`) with three explicit options: **Keep Editing**, **Revert & Continue**, and **Discard & Continue** (zero redundant text `Close` button).

## 5. Published `lutara = "=0.1.0-dev.6"` Gaps & Mitigation

Three generic framework gaps were observed on published `0.1.0-dev.6`:

1. `Ui::dispatch` in `lutara-ui` unconditionally returns `None` after `grid_text`/`hex_text`/`grid_key_state`/`hex_key_state`, so `Desktop::dispatch` does not auto-invoke `activate` on inline `DataGrid`/`HexView` commits.
2. `Key` enum lacks `Key::Undo` / `Key::Redo` and `lutara-platform` lacks `Ctrl+Z` / `Ctrl+Shift+Z` / `Ctrl+Y` mapping.
3. `GridState` lacks double-click-to-edit on editable cells.

**Mitigation:** `pilot-lutara` stays strictly on published `crates.io` `=0.1.0-dev.6` by draining `drain_widget_events(ui)` in `src/windows.rs` and providing integrated `TextInput` + `Apply`/`Cancel`/`Orig`/`Undo`/`Redo` bars. The generic upstream fixes (exact-once dispatch, focus-aware `Key::{Undo, Redo}` + `Ui::take_shortcut()`, and `!is_editing`-guarded double-click grid edit) have since been hardened and merged into Lutara `dev` (`a2fd734`, unpublished `0.1.0-dev.7` candidate; see Stage A closure).

## 6. Phase 6B-2 Incremental Diff & Lazy Checksum Update

`commit_patches` now updates `changed_offsets`, `changed_ranges`, `diff_clusters`, and `shadow_mod256` incrementally (`O(changed_bytes + k log k)`) and defers full-ROM CRC32/SHA-256 recomputation (`checksums_dirty = true`) for ROMs larger than `256 KiB` (`LAZY_HASH_THRESHOLD_BYTES`). Single-cell edits on `16 MiB` ROMs drop to **`22 us`** median (`4,096 B` single CoW page).

## 7. Phase 6B-3 Deferred Undo/Redo Hashing & `ChecksumFreshness`

`DeferredUndoStack` (`src/document_undo.rs`) replaces eager `kivi_core::undo_history::UndoHistory::undo/redo` hashing inside `pilot-lutara` (keeping `crates/kivi-core` unmodified):

- Reuses `kivi_core::undo_history::{BytePatch, EditTransaction, UndoStatus}` and `MemoryMap::write_slice_deferred_hash` across edit, undo, redo, map revert, and full revert.
- Introduces explicit `ChecksumFreshness::{Verified, Deferred}` semantics. Verified accessors (`shadow_crc32_verified()`, `shadow_sha256_verified()`) return `None` when `Deferred`, and the chrome/inspector/status bar display `"CRC PENDING"` / `"PENDING (Verify)"` rather than presenting stale checksums as verified.
- Explicit `ensure_checksums()` recomputes reference-exact CRC32 and SHA-256 on demand (measured separately as `deferred_hash_us`).
- Measured 3-run median single-cell undo latency at `9b25191`: **`1-2 us`** from `64 KiB` all the way to **`64 MiB`** (`16 MiB` undo dropped from `154.774 ms` to **`2 us`**, `~77,387x` faster). See [WORKSPACE_ARCHITECTURE.md](WORKSPACE_ARCHITECTURE.md).

## Pre-`0.1.0-dev.8` Split & Streaming Diff (`789e7e2`, `7638178`)

- Extracted `document_ops.rs` (`389` LOC) from `document.rs` (`631` LOC).
- Replaced flat-buffer diffing in `apply_shadow_snapshot` with chunked `plan_snapshot_diff_mem` (`256 KiB` chunks) and updated `verify_original_integrity` to stream `read_window_vec` without `original.as_slice()`.

## `0.1.0-dev.8` Preflight Last-Document Drop (`087b368`)

- Closing the last open document (`close_doc_by_id_immediate`) replaces `self.session` with `DocumentSession::from_fixture(&self.fixture, fresh_id)` instead of `reset_clean()`, releasing 16/64 MiB `MemoryMap` buffers and `hex_source` immediately (`live_doc_bytes_after=65,536 B`, `hex_source_bytes_after=65,536 B`).
- `64 MiB` 3-run medians: `rss_kib=97,084` (`[96976, 97212]`), `edit_us=20`, `undo_us=2`, `redo_us=1`, `cow_bytes=4,096`, `flat_cache_b=0`, `save_as_us=29,746`.

## Published `crates.io` `=0.1.0-dev.8` Adoption (`FB-1`, `FB-3`)

- `src/matrix.rs` and `src/hex_tools.rs` call `.font_family("JetBrains Mono")` (`FB-1`), aligning tabular numeric and hex columns across Dark/Light/HiDPI scenes.
- `src/app/edit_actions.rs` consumes `ui.take_command_shortcut()` (`FB-3`) before fallback handlers so focused editors and modals retain priority.
- `64 MiB` 3-run medians: `rss_kib=97,304`, `edit_us=23`, `undo_us=2`, `redo_us=1`, `cow_bytes=4,096`, `flat_cache_b=0`, `save_as_us=28,525`.

## Final Native Cleanup (`383fa73`)

- `document.rs` / `document_ops.rs`: removed unused `last_dirty_ranges` field and getter (passes coalesced ranges directly).
- `domain_diff.rs`: replaced per-cell `MemoryMap::new` allocation inside `compare_sessions_for_multi_rom` with direct `def.dtype.read_f64(&target_bytes[off..off + elem_sz], def.endian)`.
- `waveform.rs`: `rom_layout_card` now reads live `session.shadow().len()` and bounded `session.defs` spans across Hex, Waveform, and Memory Map views.
