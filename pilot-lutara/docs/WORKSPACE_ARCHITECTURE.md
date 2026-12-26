# kiviTuner Professional Workspace Architecture (`Phase 6B-3`)

> **Current pin note:** This document preserves Phase 6B-3 historical records (`=0.1.0-dev.6`). The active pilot now pins published `crates.io` `lutara = "=0.1.0-dev.8"` (zero `[patch.crates-io]`, `257` packages) with `FB-1`/`FB-2`/`FB-3` adopted and tracked in [MIGRATION.md](MIGRATION.md) and [PARITY.md](PARITY.md).

Authoritative architecture reference for multi-document state isolation, continuous Map Explorer virtualization, resizable docks, workspace persistence, detached native pop-out windows, and advanced offline visualization inside `pilot-lutara/` on branch `migration/lutara`.

All functionality consumes the published **`crates.io` `lutara = "=0.1.0-dev.6"`** registry pin (`default-features = false`, `features = ["desktop-cpu", "visualization"]`, zero `[patch.crates-io]`, `245` locked pilot packages, `#![forbid(unsafe_code)]`). Every `.rs` file under `pilot-lutara/src/` stays strictly under `1,000` LOC (max `972` LOC in `src/app/actions.rs`).

## 1. Multi-Document State & Per-ROM Lifecycle

`PilotApp` owns one active `DocumentSession` (`pub session`) plus background documents (`pub other_docs: Vec<DocumentSession>`), each paired with a `DocViewState` snapshot (`src/app/state.rs`, `src/app/file_actions.rs`):

- **Independent view state:** Switching ROM tabs saves and restores the outgoing/incoming document's `selected_map`, `open_views`, `active_view`, `workspace_mode`, `explorer_scroll_px`, `find_map`, `category_filter`, `dim_filter`, `matrix_focused_cell`, and `hex_state` without discarding pending edits or undo history.
- **Duplicate-file deduplication:** Re-opening an already open ROM path focuses the existing tab instead of loading a second conflicting shadow buffer.
- **Per-ROM close & multi-dirty shutdown:** `shell/rom_strip.rs` renders an integrated `x` close button (`icons::x_mark(10)`) on every ROM tab. Closing a dirty document or exiting the main window with multiple dirty ROMs invokes `ModalKind::UnsavedChanges` (`Keep Editing`, `Revert & Continue`, `Discard & Continue`). `CloseOtherDocs` closes clean siblings safely and stops on dirty documents.

## 2. Continuous Virtualized Map Explorer (`lutara::List`)

`src/shell/explorer.rs` replaces the fixed 18-row Phase 6B-2 pager with continuous scrolling via published **`lutara::List`** (`EXPLORER_ROW_HEIGHT = 26`):

- Backed by `DefinitionIndex::build_visible_rows_ref` so group/map flattening never lowercases strings per frame.
- `ui.scroll_change` updates `explorer_scroll_px`; keyboard `Tab`/`End` navigation stays inside the active virtual window.
- Release 3-run medians at `9b25191`: mounted rows remain strictly constant at **`19` rows** (`285` semantic nodes) across `2,000`, `5,000`, and `10,000` maps (`layout_us`: `1,790` / `2,713` / `3,030 us`; `scroll_p95_us`: `1,733` / `2,541` / `3,294 us`).
- The green validation banner places `Re-verify` and `Unload` on a second right-aligned micro-row with `8 px` scrollbar clearance so `"Valid 10000/10000 (0 RO)"` never truncates at any dock width (`200..=420 px`).

## 3. Resizable Docks, Layout Reset & Persistence

- **Resizable side docks:** `explorer_width` (`200..=420 px`, default `264`) and `inspector_width` (`240..=420 px`, default `292`) resize smoothly via drag handles alongside existing `Split 3D` and `Split Wave` handles. `cmd_reset_layout` restores defaults cleanly.
- **Zero-dependency persistence (`src/workspace_persist.rs`):** Schema-versioned (`schema_version = 1`) plain-text state file stored under `KIVITUNER_STATE_DIR` (or platform config directory), persisting recent files (`PERSIST_MAX_RECENTS = 10`), dock widths, `dark_mode`, `explorer_advanced`, `workspace_mode`, and `right_dock`. Corrupt files or mismatched schema versions reset gracefully without panicking. Missing recent entries display `(missing)` in `Smart Open` with a working `Prune` action.

## 4. 16 Native `CpuWindow`s & Detached Pop-Outs

`src/windows.rs` registers `16` native `lutara::CpuWindow` entries sharing a single `Rc<RefCell<PilotApp>>` (`0` duplicated ROM buffers):

- Window `1`: Main workspace window.
- Windows `2..=13`: Standalone tool windows (`Toolkit`, `BinDiff`, `Workbench`, `Telemetry`, `Autotune`, `Flash`, `Catalogue`, `MapProperties`, `MultiRomCompare`, `Shortcuts`, `HowToUse`, `About`/`Updater` group).
- Windows `14..=16`: Three detached workspace pop-out views (`Map2D`, `Waveform`, `Surface3D`) launched via the `"Pop Out"` chrome action (`popout_workspace`). Closing a detached window preserves the authoritative `DocumentSession` and main workspace.
- **Known `0.1.0-dev.6` limitation:** `lutara::CpuWindow` does not expose OS screen `(x, y)` position restoration across restarts; pop-out positions remain OS-placed.

## 5. Advanced Visualization & Inspection

- **Calibration Matrix (`src/matrix.rs`):** `heatmap_legend` color bar + `*N chg` footer, minimum column width `56 px` (`.clamp(56, 80)`) preventing leading-digit clipping inside narrow `Split 3D` and `800x600 @ 1.25x` columns.
- **Waveform (`src/waveform.rs`):** Live `session.defs` coverage overlay + amber `session.changed_ranges()` overlay synced to edits without modifying source data.
- **Memory Map (`src/memory_map.rs`):** Dynamic bounded-sampled `compute_segments(&session)` wired to `app/actions.rs`, scaling cleanly across `64 KiB` to `64 MiB` ROMs (verified in `09-memory-map-4mib-dark.png`).
- **Map Properties (`src/modals/map_props.rs`):** Surfaces `XdfValidationReport` counts and warnings alongside read-only lock status.
- **Telemetry Replay (`src/modals/telemetry.rs`):** Explicitly labeled `"ECU Telemetry Replay (Offline)"` / `"Offline Replay Buffer"` so no synthetic stream resembles a live hardware link.

## 6. Dependency Upgrade & Rollback Procedure

- **Current pin:** `lutara = { version = "=0.1.0-dev.6", default-features = false, features = ["desktop-cpu", "visualization"] }` in `pilot-lutara/Cargo.toml` (zero `[patch.crates-io]`).
- **Upgrading to future published `0.1.0-dev.7` (after authorized publish):**
  1. Confirm `0.1.0-dev.7` is live on `crates.io` (`7/7` crates) and includes the `dev` Stage A (`a2fd734`) + Stage B3 (`394b438`) compatibility changes.
  2. Bump the exact pin in `pilot-lutara/Cargo.toml` only, refresh `pilot-lutara/Cargo.lock`, optionally remove `drain_widget_events` workaround only if `Ui::dispatch` returns events directly without duplication, and run `./scripts/check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.7`.
  3. Verify `git diff Cargo.toml Cargo.lock .gitignore src/ src-tauri/ crates/` remains unchanged for production Tauri.
- **Rollback:** Revert the single `pilot-lutara/Cargo.toml` + `pilot-lutara/Cargo.lock` commit and re-run `./scripts/check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.6`.
- **Verified forward compatibility (Stage B4):** Isolated candidate tests against `kaivyy/lutara` `dev` (`394b438` and refreshed `a61c0c5` with touchscreen/gestures/mouse/stylus/file-hover) verify compatibility with zero Rust source changes thanks to `run_cpu_windows_with_decorations` preserving `dev.6` `CpuWindow` struct literals (`47/47` tests, release build OK, Xvfb trace `replayed=572/572 render_us=3334 convert_us=3505 present_us=7`).

## Pre-`0.1.0-dev.8` Modularity, Explorer Index & Lifecycle (`789e7e2`, `7638178`, `a782d42`)

- Extracted `app/modal_actions.rs` from `app/actions.rs`; all `84` Rust source files in `pilot-lutara/src/` remain `< 1,000` LOC (max `989` LOC).
- Precomputed `DefinitionIndex` categories and cached `Rc<Vec<ExplorerRow>>` keyed by `(query, category, dim_filter, collapsed, defs_revision)` with `cat_idx` on `ExplorerRow::Group`. `10,000`-map scroll P95 recovered from `3,832 us` to **`2,055 us`** (`mounted_rows=19`, `sem_nodes=291`).
- Live Xvfb idle check (`30s`, `1280x800`): `delta_cpu_s=0.0000`, `delta_rss_kib=0`, `self_redraws=0`, `WM_DELETE_WINDOW`/`Escape` exit `0`.
- Candidate `pilot-lutara` against local Lutara `8937580` passed `WM_DELETE_WINDOW`, `Escape`, `5/5 xdotool windowclose`, and `8s windowclose` (all exit `0`, zero `BadDrawable`).

## `0.1.0-dev.8` Preflight Recovery & Explorer Results (`087b368`)

- `10,000`-map Map Explorer 3-run medians: `layout_us=1,744` (`[1734, 1752]`), `mounted_rows=19`, `sem_nodes=291`, `scroll_p95_us=1,477` (`[1467, 1482]`).
- `pilot_multidoc_16m` & churn (`5x 16 MiB`, `3x 64 MiB`): closing the last open large document replaces `self.session` with a lightweight fixture session so `live_doc_bytes_after` and `hex_source_bytes_after` return to **`65,536 B`**, `other_docs=0`, `view_states=1`, `hash_busy_after=false`, with flat glibc-retained arena peaks (`16m_5x`: `0 KiB` drift within run; `64m_3x`: `+12 KiB` cycle 1->2, `0 KiB` cycle 2->3).
- `n=50` sustained ops: `split_wave_pan_zoom` P95 `10,453 us`, `split_3d_orbit_pan` P95 `8,253 us`, `heatmap_scroll` P95 `3,605 us`, `window_resize_sweep` P95 `3,505 us`.

## Published `crates.io` `=0.1.0-dev.8` Adoption (`FB-2`, `FB-3`)

- `src/workspace_persist.rs` persists `window_positions`, synced through `src/app/mod.rs` and `src/app/file_actions.rs`.
- `src/windows.rs` adopts `run_cpu_windows_with_placement` + `ui.window_position()` (`FB-2`) and `build_app_shortcuts()` (`FB-3`), routed via `handle_command_shortcut` (`src/app/parity_actions.rs`) and `ui.take_command_shortcut()` (`src/app/edit_actions.rs`).
- Verified `10,000`-map Explorer 3-run medians: `layout_us=1,744`, `mounted_rows=19`, `sem_nodes=291`, `scroll_p95_us=1,463`; `doc_switch_us=13`; `open_close_10x_rss_delta_kib=0`; live Xvfb `WM_DELETE`, `Escape`, `5/5 xdotool windowclose`, and `8s windowclose` all exit `0`.
- `n=50` sustained ops (3-run medians): `split_wave_pan_zoom` P95 `12,182 us`, `split_3d_orbit_pan` P95 `8,245 us`, `heatmap_scroll` P95 `3,645 us`, `window_resize_sweep` P95 `3,633 us`, `telemetry_sim_poll_only` P95 `0 us`, `telemetry_sim_render_20hz` P95 `20,721 us`.

## Final Native Cross-Platform & Routing Closure (`383fa73`, `e94242e`)

- `windows.rs`: `dispatch_shortcuts_first` drains `take_command_shortcut()` / `take_shortcut()` / `take_gesture()` before `activate_no_rebuild()` across main, tool, and detached windows; added `Ctrl+B`, `Ctrl+,`, and `F1`.
- `app/parity_actions.rs`: modal guard allows only `"escape"` while a modal is open.
- `workspace_persist.rs`: OS config dir resolution (`KIVITUNER_STATE_DIR` -> Windows `%APPDATA%`/`%LOCALAPPDATA%` -> macOS `~/Library/Application Support` -> Linux `$XDG_CONFIG_HOME`/`~/.config`), unique temp filename + `sync_all()` atomic save, and read-only `import_legacy_prefs_readonly()`.
- `app/domain_actions.rs`: `RefCell` zero-copy `CachedBinDiff` and `MultiRomMatrixDiff` caches avoid per-frame full-ROM cloning.
