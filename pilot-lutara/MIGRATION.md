# kiviTuner Lutara UI Migration Guide (`migration/lutara`)

Independent downstream consumer pilot for **Phase 6A/6B** connecting kiviTuner's real Rust crates (`kivi-core`, `kivi-defs`, `kivi-checksum`, `kivi-telemetry`) directly to Lutara (`kaivyy/lutara`) inside an isolated sub-workspace (`pilot-lutara/`) on branch `migration/lutara`.

- **Pinned Lutara Revision (`dev` hardening baseline):** `881985c17ed54fa7644c7778757ebb84b1d6be08`
- **Cargo Features (`pilot-lutara/Cargo.toml`):** `features = ["desktop-cpu", "visualization"]` (minimal profile with `desktop-cpu` software X11/Wayland presenter and `visualization` charts/CPU canvas; zero GPU crates, zero Node.js/JS/CSS/WebView)
- **Root Workspace Isolation:** Parent `Cargo.toml` excludes `pilot-lutara`; parent `Cargo.lock` has **0 modifications** (`pilot-lutara/Cargo.lock` independently locks `245` packages).
- **kiviTuner Production Branch (`main`):** Untouched; J2534/serial/flashing/ECU hardware write paths remain intentionally excluded in this read-only pilot.

## Architecture & Slice Coverage (Phase 6A / 6B Read-Only)

`pilot-lutara/src/` comprises **`1,429` Rust LOC** across three files (`fixture.rs`: `571`, `main.rs`: `370`, `views.rs`: `488`), calling kiviTuner domain crates directly with zero JSON IPC serialization:

1. **Application Shell (`Tabs` / `TabStyle::Segmented` + Theme Toggle):** Six navigable slices (`overview`, `config`, `maps`, `hex`, `telemetry`, `safety`), read-only status badge (`READ-ONLY · NO ECU WRITE`), and live light/dark `Theme`/`Palette` toggle (`Carbon Dark` / `Lab Light`).
2. **Overview (`StatCard`):** Deterministic synthetic `64 KiB` ROM fixture (`MemoryMap`), SHA-256 prefix (`b359edbde3c68183...`), CRC32 (`0xc84a44f6`), `119` modified bytes, `4` map defs / `272` cells, and `108` telemetry replay hits.
3. **Config & Defs (`SettingsGroup` / `KeyValue`):** Keyed read-only metadata view of `kivi_defs::MapDef` tables, bounds, and scaling rules.
4. **Calibration Maps (`DataGrid` + `PilotMapGridSource`):** Pull-based table adapter over `MemoryMap::read_value` and `kivi_defs::evaluate_scaling`, paired with tested `1,024`-row pagination.
5. **Hex Inspector (`HexView` `editable = false` + `PilotRomHexSource`):** Pull-based aligned hex/ASCII viewer reading bounded slices from `MemoryMap` with `HexHighlight::Modified` change markers and verified rejection of edit mutations while read-only, plus tested `1 MiB` synthetic ROM bounded slice reads.
6. **Telemetry Replay & Safety Scope (`LineChart` + `HeatmapChart`):** Replays `LiveEmulator::ecu_read_byte` and `get_afterglow_intensity` deterministically and documents strict isolation boundaries.

## Verification & Compatibility Gate

Run the automated qualification script (uses `-j1`, `--locked --offline`, and isolated `/var/tmp/kivituner-lutara-target` by default):

```sh
./scripts/check-lutara-pilot.sh --expect-lutara-rev 881985c17ed54fa7644c7778757ebb84b1d6be08
```

### Verified Measurements (Linux Headless + Xvfb, `881985c17ed54fa7644c7778757ebb84b1d6be08`)

- **Zero-Warning Unit & Integration Tests (`RUSTFLAGS="-D warnings"`):**
  - `pilot-lutara`: **`11 passed; 0 failed`** (`0` warnings), covering malformed `0 B` & truncated `17 B` ROM error paths, `1 MiB` bounded `HexSource`, `1,024`-entry `DataGridSource`, deterministic `LiveEmulator`, read-only `HexView` edit rejection, 6-tab state persistence, light/dark toggle, keyboard `Tab` + clean shutdown, deterministic hashes, and primed `CpuSurface` `RedrawMode::Unchanged` oracle parity.
  - Existing domain crates (parent workspace): **`54 passed; 0 failed`** (`18` `kivi-core`, `20` `kivi-defs`, `12` `kivi-checksum`, `4` `kivi-telemetry`).
- **Release Binary Size (`kivituner-lutara-pilot`):**
  - Unstripped: **`9,328,472 B`** (`8.90 MiB`)
  - Stripped: **`6,679,792 B`** (`6.37 MiB`)
- **Three-Trial Headless Benchmark Medians (`--headless-bench`, `1200x760`, CPU headless):**
  - `VmRSS`: `[12840, 12812, 12632]` KiB -> median **`12,812 KiB`**
  - `VmHWM`: `[12840, 12812, 12632]` KiB -> median **`12,812 KiB`**
  - `Pss`: `[10691, 10699, 10641]` KiB -> median **`10,691 KiB`**
  - Per-view medians (`scene_us` / `cold_us` / `warm_us` / `inc_noop_us` / `hash`):
    - `overview` (`42` semantic nodes): `3,662` / `3,262` / `1,674` / `1,801` us (`0x80f8af2e2b9de887`)
    - `config` (`33` semantic nodes): `1,472` / `1,419` / `1,282` / `1,385` us (`0x4b4ffe6a9b41800d`)
    - `maps` (`13` semantic nodes): `1,910` / `4,487` / `4,564` / `4,974` us (`0xdc2a19d86ebb0c16`)
    - `hex` (`14` semantic nodes): `3,863` / `5,483` / `5,398` / `5,549` us (`0x69d02258f041248b`)
    - `telemetry` (`13` semantic nodes): `4,162` / `1,498` / `1,327` / `1,764` us (`0xfa54229cb29a5314`)
    - `safety` (`22` semantic nodes): `1,008` / `1,039` / `1,054` / `1,113` us (`0x04835d59b3df3258`)
- **Live Xvfb Native Window Trace (`xvfb-run -s "-screen 0 1280x800x24" kivituner-lutara-pilot --trace`):**
  - Initial present: `cpu_presenter allocs=1 buf_bytes=3648000 rendered=true mode=Full dirty_rects=1 replayed=580/580 render_us=3493 convert_us=2908 present_us=6`
  - Interactive redraw (`Tab`/click) + clean `Escape` shutdown (exit `0`): `frame redraws=2 submissions=2 presentation_requests=2 size=1200x760 scale=1`, `resources released window_state=true`, `closed self_redraws=1 redraws=2 submissions=2 presentation_requests=2 coalesced_cursor_moves=0`.

## Honest Tauri / React Asset Inventory & Non-Equivalence Disclaimer

| Aspect | Existing Tauri / React `kiviTuner` (`main`) | Lutara Pilot (`pilot-lutara/`) |
| --- | --- | --- |
| UI Source & Frontend Bundle | `src/` = `5,392,388 B` (`389` `.ts`/`.tsx` files, `149,867` LOC), `dist/` = `2,340,058 B`, `node_modules/` = `153,394,080 B` | `pilot-lutara/src/` = `1,429` Rust LOC (`3` files), `0 B` Node/JS/CSS/WebView |
| Host Bridge | `src-tauri/src/` = `1,173,231 B` (`54` `.rs` files, `32,362` LOC) | Direct typed Rust calls into `kivi-*` (no JSON IPC boundary) |
| Linux Release Binary | Not built in this headless qualification workspace | `9,328,472 B` (`8.90 MiB`) raw / **`6,679,792 B` (`6.37 MiB`) stripped** |
| Runtime Memory (Linux) | **Not measured** (no live Tauri/WebKitGTK process launched) | **`VmRSS = 12,812 KiB`, `Pss = 10,691 KiB`** (3-run median, `1200x760` CPU) |
| Functional Scope | Full production ECU suite (CAN/J2534, flashing, XDF/A2L, write flows) | Read-only 6-view pilot bound to synthetic fixtures (`editable=false`, `0` HW I/O) |

**Explicit Non-Equivalence Disclaimer:** These numbers do **not** claim feature parity with the full production Tauri application or a measured runtime RAM ratio against WebKitGTK/WebView2. Comparable live comparison requires executing matched workflows on a physical desktop target (including Windows Console Session `1+`, currently `BLOCKED` pending credential rotation).

## Next Gated Phases (`Phase 6B` Continuation)

1. Interactive `shadow_ram` + `undo_history` editing for `DataGrid` and `HexView` under non-hardware fixtures.
2. Large XDF/BIN (`>= 1 MiB`) multi-map stress & scrolling benchmarks under Lutara `desktop-cpu` and `desktop-gpu`.
3. Physical Windows desktop qualification (`desktop-cpu` + DX12 `m3_16k`) strictly separated from `kivi-protocol` J2534/flash paths until explicitly approved.

## `.gitignore` Investigation & Documentation Layout

Root `/root/kiviTuner/.gitignore` intentionally ignores `docs/migration/` (so local workspace notes inside `docs/migration/` stay private and untracked without altering `.gitignore`). To ensure migration instructions remain intentionally version-controlled on branch `migration/lutara` without exposing local notes or unrelated ignored files, the authoritative version-controlled migration documentation lives at `pilot-lutara/MIGRATION.md` and `pilot-lutara/README.md`, while `docs/migration/lutara-migration.md` mirrors local verification notes outside Git.

## Upgrade & Registry Migration Procedure

1. **Pre-release immutable Git pin upgrades (before `0.1.0-dev.6` publication):**
   - Update only the `lutara` `rev = "<verified-full-sha>"` entry in `pilot-lutara/Cargo.toml` (keep `features = ["desktop-cpu", "visualization"]`; never use floating `branch = "dev"` or `branch = "main"`).
   - Refresh only the isolated lockfile (`cargo update --manifest-path pilot-lutara/Cargo.toml -p lutara ...`), leaving root `/root/kiviTuner/Cargo.lock` untouched (`git diff --quiet Cargo.lock`).
   - Run the compatibility gate before keeping any pin bump:
     ```sh
     ./scripts/check-lutara-pilot.sh --expect-lutara-rev <verified-full-sha>
     ```
2. **Post-publication migration to `crates.io` `0.1.0-dev.6` (only after all 7 crates pass publication & consumer checks):**
   - Replace the Git dependency in `pilot-lutara/Cargo.toml` with the exact pinned version:
     ```toml
     lutara = { version = "=0.1.0-dev.6", features = ["desktop-cpu", "visualization"] }
     ```
   - Regenerate `pilot-lutara/Cargo.lock`, run `cargo +stable test --locked --offline -j1 --manifest-path pilot-lutara/Cargo.toml` and `./scripts/check-lutara-pilot.sh`, and confirm root `Cargo.lock` remains untouched.

## Rollback Procedure

If an upstream Lutara pin introduces a build break, behavioral regression, or test failure, roll back atomically by restoring **both** `pilot-lutara/Cargo.toml` and `pilot-lutara/Cargo.lock` together to the last-known-good pinned commit (for example prior verified baseline `ecacdc301494144d58cdb831f71420621d9677ca`, or `f7966810480ee9ee8e19c4b2b8d6d7097dfad10c` for `881985c17ed54fa7644c7778757ebb84b1d6be08`):

```sh
git checkout <last-known-good-kiviTuner-sha> -- pilot-lutara/Cargo.toml pilot-lutara/Cargo.lock
./scripts/check-lutara-pilot.sh --expect-lutara-rev <last-known-good-lutara-sha>
git diff --quiet Cargo.lock
```

## Known Gaps & Framework Feedback Ledger

### Explicit Known Gaps
- **Read-only synthetic scope:** `HexView` enforces `editable = false`, fixtures are synthetic (`64 KiB` / `1 MiB`), and all J2534/serial/flashing/ECU hardware write paths remain intentionally excluded (`Phase 6A/6B` remains partial pre-release validation).
- **Platform & renderer scope:** Verified on Linux headless CPU + Xvfb (`desktop-cpu`); physical Linux X11 DRI3/Wayland, Windows DX12 / Console Session `1+` (`EXP-6 = BLOCKED`), and macOS Metal are unexecuted here.
- **Tauri runtime baseline:** Existing Tauri/WebKitGTK live memory on Linux was not launched or measured on this headless host, so no runtime RAM equivalence or multiplier against Tauri is claimed.

### Framework Feedback Ledger (`ecacdc3` -> `881985c` + `pilot-lutara`)

| Side | Item / Finding | Status / Resolution |
| --- | --- | --- |
| **Upstream Lutara (`881985c`)** | `SoftPresenter` called full `render()` instead of `render_incremental()`, plus allocator pointer-reuse ABA hazard on `Command::Image`/`Command::Mask` | **Fixed in Lutara (`97dd92c`):** wired `SoftPresenter::draw` to `cpu.render_incremental` and added `DamageState::blob_hashes` + `tests/damage_aba.rs` |
| **Upstream Lutara (`881985c`)** | `MAX_SPATIAL_GROUPS` overflow left stale `active_spatial`, `update_colors` mismatch under compact glyphs, and `Resized` spurious restore hazard | **Fixed in Lutara (`97dd92c`):** reset `active_spatial = 0` (`tests/spatial_overflow.rs`), added `quad_index_map` guard, and gated restore on `is_minimized() && !occluded` |
| **Upstream Lutara (`881985c`)** | Parallel GPU parity suite overwrite collision + missing offline `.crate` extraction consumer smoke check | **Fixed in Lutara (`4129a69`, `881985c`):** isolated capture suites via `src/capture_isolation.rs` (`45` manifests) and added `tools/verify-packages.py --verify-extract` |
| **Downstream `pilot-lutara` (`f796681`)** | Unneeded `"cpu-headless"` feature duplication in manifest, floating pin check, and limited 3-test smoke coverage | **Fixed in kiviTuner:** trimmed features to `["desktop-cpu", "visualization"]`, enforced `--expect-lutara-rev` & all `54` domain unit tests in `scripts/check-lutara-pilot.sh`, and expanded `pilot-lutara` to `11` zero-warning tests (`1,429` Rust LOC) |

