# kiviTuner — Phase 6A & 6B Lutara Native UI Migration Pilot

**Branch:** `migration/lutara` (branched from unmodified `main` `f255118`, `v0.1.16`)  
**Pinned Lutara Revision:** `https://github.com/kaivyy/lutara` at `ecacdc301494144d58cdb831f71420621d9677ca` (`0.1.0-dev.5` dev baseline with Phase 5 Strategy B `ADR-004`)  
**Status:** Read-only offline pilot verified on Linux CPU (`CpuSurface` + `softbuffer`/X11 Xvfb); **no push, no merge into `main`, no live ECU I/O**.

---

## 1. Architecture & Isolation Boundary

`pilot-lutara/` is isolated as a standalone package with its own `[workspace]` and dedicated `pilot-lutara/Cargo.lock` (`244` locked crates), excluded from kiviTuner's root workspace via `exclude = ["pilot-lutara"]` in [`Cargo.toml`](../../Cargo.toml). This keeps kiviTuner's existing root `Cargo.lock`, `crates/*` domain crates, `src-tauri/` (`32,362` lines / `306` Tauri commands), and `src/` React/TypeScript frontend (`40,172` lines) byte-for-byte untouched.

Reused domain crates (unmodified):
- `kivi-core`: `MemoryMap::new`, `MemoryMap::read_value`, `MemoryMap::as_slice`, `compute_hashes`
- `kivi-checksum`: `compute_crc32`, `sum_modulo_256`
- `kivi-defs`: `MapDef`, `MapKind`, `evaluate_scaling`
- `kivi-telemetry`: `LiveEmulator::new`, `ecu_read_byte`, `get_afterglow_intensity`

UI rendering & components (`lutara` features = `["cpu-headless", "desktop-cpu", "visualization"]`):
- Custom palettes built on `Theme` / `Palette`: **Carbon Dark** (default) and **Lab Light** toggleable live without mutating ROM buffers.
- Font loading via `TextEngine::new` against `/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf` (overridable with `KIVITUNER_PILOT_FONT`).

---

## 2. Implemented Pilot Slices (1–6, Read-Only Synthetic Fixture)

All six views operate strictly on a deterministic 64 KiB (`65,536 B`) synthetic ROM (`orig_sha = b359edbde3c6818309abdfc1cea6a4102d2040e589394ff024aa4382852e21a2`, `orig_crc32 = 0xc84a44f6`) and a read-only shadow modified variant (`119` changed bytes), plus offline `LiveEmulator` replay (`108` address hits):

| Slice | View Tab | Implemented Lutara Components | Domain Data Binding |
| :--- | :--- | :--- | :--- |
| 1 | Shell (`overview`..`safety`) | `Column`, `Row`, `Tabs` (`TabStyle::Segmented`), `Badge`, `Button` | Theme switcher & read-only guard badge |
| 2 | Overview (`overview`) | `StatCard` (x6), `Card`, `KeyValue` | ROM size, SHA-256, CRC32, mod-256 diff, `replay_hits` |
| 3 | Config & Defs (`config`) | `SettingsGroup`, `KeyValue`, `Card` | `kivi_defs::MapDef` metadata (`read_only=true`) |
| 4 | Calibration Maps (`maps`) | `DataGrid` + pull-based `DataGridSource` | `MemoryMap::read_value` + `evaluate_scaling` (272 cells, zero per-cell alloc) |
| 5 | Hex Inspector (`hex`) | `HexView` (`editable=false`) + `HexSource` | Bounded `MemoryMap` slice read + `HexHighlight::Modified` |
| 6 | Telemetry Replay (`telemetry`) | `LineChart` + `HeatmapChart` | `LiveEmulator::ecu_read_byte` + `get_afterglow_intensity` (6x8) |

Additional Safety Scope tab (`safety`) summarizes active isolation boundaries.

---

## 3. Verified Linux Measurements

Environment: Linux x86_64 (`rustc 1.100.1`), `CARGO_TARGET_DIR=/var/tmp/kivituner-lutara-target`, `1200x760` viewport:

- **Pilot release build time (`-j1`):** `415.11 s` (`6m 55s`)
- **Pilot binary size:** `9,319,744 B` unstripped (`8.89 MiB`), **`6,673,184 B` stripped (`6.36 MiB`)**
- **Locked test suite (`pilot-lutara`):** `3 passed; 0 failed` (`0.84 s`) — SHA-256/CRC invariance, semantic roles & `hex.read_only == true`, deterministic CPU & incremental parity
- **Domain non-regression (`kivi-core --lib`):** `18 passed; 0 failed` (`0.00 s`), `git diff Cargo.lock` empty
- **Process RSS / PSS (`--headless-bench` across all 6 views):** `VmRSS = 12,920 KiB` (`12.6 MiB`), `VmHWM = 12,920 KiB` (`12.6 MiB`), `Pss = 10,861 KiB` (`10.6 MiB`)
- **Live Xvfb window trace (`kivituner-lutara-pilot --trace`):**
  - `cpu_presenter allocs=1 buf_bytes=3648000 rendered=true render_us=3674 convert_us=2893 present_us=7`
  - `frame redraws=1 submissions=1 presentation_requests=1 size=1200x760 scale=1`
  - `closed self_redraws=0 redraws=1 submissions=1 presentation_requests=1 coalesced_cursor_moves=11 gpu_releases=0 gpu_restores=0`

### Per-View `--headless-bench` Frame Timings (`1200x760` CPU)

| View | `sem_nodes` | `scene_us` | `cold_us` | `warm_us` | Deterministic Hash |
| :--- | :---: | :---: | :---: | :---: | :--- |
| `overview` | 42 | 3,732 | 4,900 | 2,378 | `0x80f8af2e2b9de887` |
| `config` | 33 | 1,479 | 1,768 | 1,753 | `0x4b4ffe6a9b41800d` |
| `maps` (`DataGrid`) | 13 | 1,983 | 4,988 | 4,874 | `0xdc2a19d86ebb0c16` |
| `hex` (`HexView`) | 14 | 4,058 | 6,121 | 5,632 | `0x69d02258f041248b` |
| `telemetry` (`LineChart` + `HeatmapChart`) | 13 | 4,290 | 1,740 | 1,711 | `0xfa54229cb29a5314` |
| `safety` | 22 | 1,043 | 1,452 | 1,159 | `0xd880d71b1ce9a75b` |

*(Note: During single-pass tab sweeps after calling `surface.render`, `surface.render_incremental` reported `mode=Full` as expected by `EXP-4` conservative 2-frame priming before switching into partial region updates.)*

---

## 4. Honest Comparison vs Existing Tauri/React Assets & Disclaimers

| Dimension | Existing Tauri / React Frontend (`main`) | Lutara Pilot (`pilot-lutara`) |
| :--- | :--- | :--- |
| Frontend source / web assets | `src/` = `5,392,388 B` (`40,172` TS/TSX LOC), `dist/` = `2,340,058 B`, `node_modules/` = `143,035,665 B` | `pilot-lutara/src/` = `1,222` Rust LOC across 3 files, `0 B` Node/JS/CSS/WebView |
| Tauri host glue | `src-tauri/src/` = `1,173,231 B` (`32,362` Rust LOC, `306` `#[tauri::command]` handlers) | Direct typed Rust calls (`0` IPC/JSON serialization boundary between UI & `kivi-*`) |
| Binary size on Linux | No packaged Tauri desktop release executable present in `target/release/` | `9,319,744 B` raw / `6,673,184 B` stripped (`~6.36 MiB`, CPU backend + `LiberationSans` external) |
| Runtime RAM on Linux | **Not measured** (headless host without built Tauri desktop/WebKitGTK process) | `VmRSS = 12,920 KiB`, `Pss = 10,861 KiB` (`--headless-bench`, `1200x760` CPU) |
| Functional scope | Full production app (XDF/A2L import, undo/redo editing, flashing, J2534/CAN/serial) | **Bounded read-only pilot (6 views over synthetic 64 KiB ROM)** |

**Explicit non-equivalence disclaimers:**
1. Tauri/WebKitGTK runtime RAM and frame latency were **not benchmarked**, so only measured disk footprint/LOC vs Lutara pilot runtime memory is reported here; direct cross-runtime memory ratios are not claimed.
2. All 6 views in `pilot-lutara` are strictly **read-only** against a synthetic fixture (`editable(false)` on `HexView`, no ECU serial/J2534/CAN access).
3. Physical Windows/macOS runs (`DX12`, `Win32/softbuffer`, `Metal`) of `pilot-lutara` were not executed in this Phase 6A/6B checkpoint.

---

## 5. Compatibility Script & Next Phase 6B Gates

Run local verification without affecting root `Cargo.lock`:

```bash
./scripts/check-lutara-pilot.sh
```

Required gates before any future write-capable Phase 6B migration slices:
1. Interactive `DataGrid` cell editing wired strictly through `kivi_core::undo_history` (shadow RAM only until explicit diff verification).
2. Read-only multi-file XDF/BIN loader via `kivi-defs` / `kivi-core::ingest` with large-ROM (`>= 1 MiB`) scroll benchmarking on `HexView` & `DataGrid`.
3. Separate safety-critical qualification on Windows (`softbuffer` + `DX12`) before connecting any J2534/serial/flash path from `kivi-protocol`.
