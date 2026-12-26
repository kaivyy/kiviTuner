# kiviTuner Large Dataset & File Workflow Architecture (`Phase 6B-2`)

> **Current pin note:** Historical Phase 6B-2 record (`=0.1.0-dev.6`). Active `pilot-lutara` now runs on published `crates.io` `lutara = "=0.1.0-dev.8"` and supports `.bin`/`.rom`, `.hex`/`.srec`, `.xdf`, `.xml`, `.ini`, `.csv`/`.tsv`, `.json`, `.a2l`, `.kp`, `.dam`/`.damos`, `.ols`, `.kiviproj`, and read-only `.vbf`/`.frf`/`.sgo`/`.odx`. See [FORMAT_MATRIX.md](FORMAT_MATRIX.md).

Architecture reference for native offline file loading, XDF/JSON definition validation, incremental diff/checksum tracking, indexed Map Explorer virtualization, multi-document switching, asynchronous loading with cancellation, and safe atomic Offline Save As inside `pilot-lutara/` on branch `migration/lutara`.

All functionality consumes published **`crates.io` `lutara = "=0.1.0-dev.6"`** (`features = ["desktop-cpu", "visualization"]`, zero `[patch.crates-io]`, zero new external dependencies, `#![forbid(unsafe_code)]`). Every `.rs` source file under `pilot-lutara/src/` stays strictly under `1,000` LOC.

## 1. Format Classification & Support Matrix

`sniff_format` (`src/file_workflow.rs`) inspects both file extension and magic header bytes:

| Format | Status in Phase 6B-2 | Notes |
| --- | --- | --- |
| `.bin`, `.rom` | Supported | Bounded `256 KiB` chunked reader, max `64 MiB` (`load_bin_from_path`) |
| `.xdf` (plaintext XML) | Supported | Reuses `kivi_defs::xdf::parse_xdf_full_with_warnings` (max `32 MiB`) |
| `.xdf` (encrypted header `05 22 97`) | Detected & rejected | Fails clearly without password prompt |
| `.json` (kivi-JSON) | Supported | Reuses `kivi_defs::kivi_json::maps_from_json` |
| `.a2l`, `.ols`, `.kp`, `.damos` | Deferred | Classified explicitly by `sniff_format`, rejected with clear message |

## 2. Bounded Chunked BIN Loading & Async Cancellation

- `load_bin_from_path` reads regular files in `256 KiB` chunks with hard bounds (`> 0` bytes, `<= 64 MiB`), rejecting empty files, missing files, directories, and canceled operations before completing.
- `AsyncFileLoader` (`src/file_workflow.rs`) uses a lightweight `std::thread::spawn` worker (zero tokio/async runtime dependencies), atomic progress counters (`AtomicU64`), `AtomicBool` cancellation, and `active_job_id` stale-job discarding so rapid repeated opens or cancellations never overwrite the active document.
- `Smart Open` (`src/modals/file_dialog.rs`) integrates Lutara `FileUpload::new("drop_file", ...).native_drop(true).view()` (consumed via `Ui::take_dropped_file` targeting `scope == "drop_file" && key == "browse"`), a built-in directory browser (`MAX_BROWSER_VISIBLE = 4`), recent files, progress bar, and clearly labeled `SYNTHETIC` presets (`64 KiB + Defs`, `ROM Only`, `1 MiB (512)`, `4 MiB (1k)`, `16 MiB (2k)`).

## 3. XDF & kivi-JSON Import Validation

`parse_xdf_bytes_validated` and `validate_and_dedup_maps` (`src/xdf_import.rs`) reuse `kivi_defs` directly:

- `kivi_defs::xdf::{parse_xdf_full_with_warnings, definitions_to_workspace_maps, hydrate_maps_axes_from_rom}`
- `kivi_defs::definition::{resolve_address, validate_map_structure}`
- Tracks both duplicate `map.id` and duplicate XDF `unique_id` values in `XdfValidationReport`.
- Forces every out-of-bounds, overflowed, or structurally invalid map to `read_only = true` so invalid definitions remain inspectable with diagnostics and can never mutate shadow memory.

## 4. Incremental Diff & Lazy Checksum Tracking

To avoid stalling large ROMs (1 MiB to 16 MiB) during edits:

- `DocumentSession::commit_patches` (`src/document.rs`, helpers in `src/document_parse.rs`) runs incremental `sync_diff_for_ranges` and incremental `shadow_mod256` updates in `O(changed_bytes + k log k)` rather than scanning the full ROM.
- Above `LAZY_HASH_THRESHOLD_BYTES` (`256 KiB`), `commit_patches` marks `checksums_dirty = true` and skips eager full-ROM CRC32/SHA-256 recomputation.
- `ensure_checksums()` computes Stock/Shadow CRC32 and SHA-256 on demand (from Inspector `Verify` or Save As `Verify Checksums` / `Save Offline Copy`).
- **Known Phase 6B-3 finding:** `DocumentSession::undo()` still triggers eager full-ROM hash recomputation (`9.9 ms` at 1 MiB, `39.5 ms` at 4 MiB, `154.8 ms` at 16 MiB) while `commit_patches()` defers hashing (`18-22 us` across 1-16 MiB). Deferring hash recomputation in `undo()`/`redo()` is a low-risk Phase 6B-3 follow-up.

## 5. Indexed Search & Virtualized Map Explorer

- `DefinitionIndex` (`src/search_index.rs`) precomputes lowercased names, categories, and hex addresses once when definitions load or change, memoizing queries keyed by `(query, category_filter, dim_filter, defs_revision)`.
- `build_visible_rows_ref` flattens matching groups and maps immutably during render without lowercasing strings per frame.
- `shell/explorer.rs` renders strictly bounded windows of `EXPLORER_WINDOW_ROWS = 18` rows with a fixed top pagination bar (`exp_pager`: `Prev`, `{start+1}-{end}/{total_rows}`, `Next`), keeping `2,000`-map layout around `1.79 ms` (`241` semantic nodes).

## 6. Multi-Document Isolation

- `PilotApp` keeps the active document in `pub session: DocumentSession` and background open documents in `pub other_docs: Vec<DocumentSession>`.
- Switching documents (`switch_to_doc`) performs an O(1) `std::mem::swap`, preserving independent `shadow`, `undo`/`redo`, dirty counts, and definitions with zero cross-document leakage.
- `shell/rom_strip.rs` keys each tab container (`rs_tab_col`) by `doc.doc_id` so multiple open ROMs never collide on UI scopes.
- `ModalKind::UnsavedChanges` guards transitions and closing when the active document is dirty.

## 7. Safe Offline Save As Boundary

`save_shadow_as` (`src/file_workflow.rs`) enforces strict offline safety:

- Rejects empty paths, `..` path traversal, directories, and symlinks.
- Refuses overwriting the immutable source ROM path **even when `overwrite_existing = true`** (`SaveError::SourceOverwriteForbidden`).
- Refuses overwriting an existing non-source target unless `overwrite_existing = true` (`SaveError::TargetExists`).
- Writes to a sibling temporary file, calls `sync_all()`, atomically replaces the target via `fs::rename`, and cleans up the temp file on any failure.
- Performs offline CRC32 comparison only. Zero ECU writes, flashing, J2534/CAN/serial I/O, or automatic checksum repair.

## 8. Phase 6B-3 Reliability Hardening

- **Single bounded worker (`src/file_workflow.rs`):** `AsyncFileLoader` refactored from per-load `thread::spawn` to one single reusable `std::thread` (`spawn_count == 1`), shut down cleanly with `Shutdown` + `join()` on `Drop`.
- **XML nesting depth guard (`src/xdf_import.rs`):** Zero-DOM pre-scan enforces `MAX_XML_NESTING_DEPTH = 64` before `kivi_defs::xdf` parsing, preventing deeply nested resource exhaustion.
- **64 MiB boundary qualification (`src/reliability_tests.rs`):** Verified exact boundary acceptance and oversized rejection (`> 64 MiB` BIN, `> 32 MiB` XDF) across `64 KiB`, `1 MiB`, `4 MiB`, `16 MiB`, `32 MiB`, and `64 MiB` (`cow_bytes = 4,096 B` single page at every size).
- **Hardened `save_shadow_as` (zero `unsafe`):** Rejects symlinked ancestor directories, checks `(dev, ino)` hard-link identity against the source ROM even when `overwrite_existing = true`, uses Unix no-clobber `fs::hard_link` + unlink when `overwrite_existing = false`, re-checks metadata on overwrite, cleans up temporary files on failure, and performs best-effort parent directory `sync_all()`.

## Pre-`0.1.0-dev.8` Coalescing Hash Worker & Zero-`flat_cache` Hot Paths (`7638178`, `a782d42`)

- `hash_worker.rs` now uses a bounded 1-slot coalescing `Arc<(Mutex<WorkerSlot>, Condvar)>` queue with `HashWorkerStats`, `cancel_doc(doc_id)`, and `(doc_id, revision)` result routing across active and background open documents.
- `hex_tools.rs` reads `1`-byte windows for inspector formatting and overlapping `256 KiB` `read_window_vec` windows for hex search (`0 B` `flat_cache`).
- `64 MiB` benchmark: `flat_cache_b=0`, `edit_us=17`, `queue_delay_us=43`, `full_hash_ms=630.82`, `ui_event_during_hash_us=2,397`, `rss_delta_kib=256`.

## `0.1.0-dev.8` Preflight Coalesced Multi-Doc Verification (`087b368`)

- `close_other_docs_immediate` invokes `cancel_doc(d.doc_id)` for closed background documents.
- `poll_hash_worker` invokes `schedule_next_dirty_hash()` when the 1-slot worker completes so coalesced dirty edits across multiple open documents all finish background verification automatically (covered by `coalesced_multidoc_dirty_edits_both_complete_hash_verification`).
- 3-run `64 MiB` concurrency medians: `edit_us=17`, `queue_delay_us=43`, `full_hash_ms=639.89`, `e2e_avail_ms=640.73`, `ui_event_during_hash_us=2,812`, `flat_cache_b=0`, `rss_delta_kib=1,528`, `submitted=1`, `coalesced=0`, `completed=1`.

## Published `crates.io` `=0.1.0-dev.8` Verification

- 3-run `64 MiB` concurrency medians: `edit_us=17`, `queue_delay_us=41`, `full_hash_ms=632`, `e2e_avail_ms=633`, `ui_event_during_hash_us=2,788`, `flat_cache_b=0`, `rss_delta_kib=1,532`, `submitted=1`, `coalesced=0`, `completed=1`.
- `pilot_multidoc_16m` & churn: `live_doc_bytes_after=65,536 B`, `hex_source_bytes_after=65,536 B`, `other_docs=0`, `view_states=1`, `hash_busy_after=false`, `pilot_churn_16m_5x` flat (`0 KiB` intra-run drift), `pilot_churn_64m_3x` flat after cycle 1.
