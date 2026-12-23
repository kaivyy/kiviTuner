# kiviTuner — Lutara Phase 6A/6B Read-Only Pilot (`pilot-lutara`)

Isolated downstream UI integration pilot on branch `migration/lutara` using the **Lutara** Rust GUI framework (`kaivyy/lutara`, promoted to published **`crates.io` `lutara = "=0.1.0-dev.6"`** with minimal `features = ["desktop-cpu", "visualization"]`).

- **Zero mutation of production `kiviTuner`:** Root `Cargo.toml` excludes `pilot-lutara`; root `Cargo.lock` and `.gitignore` stay completely untouched (`pilot-lutara/Cargo.lock` independently pins `245` packages).
- **Direct Rust domain integration:** Reads real `kivi-core` (`MemoryMap`, `RomImage`, `LiveEmulator`, `sha256_bytes`), `kivi-defs` (`MapDef`, `MapDimensions`, `MapDataType`, `evaluate_scaling`), `kivi-checksum` (`crc32`), and `kivi-telemetry` structures directly without JSON/Tauri IPC.
- **Safety boundary:** Strictly read-only (`HexView` `editable = false`, deterministic `64 KiB` / `1 MiB` synthetic ROM fixtures, zero J2534/serial/flashing/ECU hardware I/O).

See [MIGRATION.md](docs/MIGRATION.md) for the complete architecture, paired LKG (`ecacdc3`) vs candidate (`099dd36`) benchmark table, per-view primed `RedrawMode::Unchanged` timings, live Xvfb trace, rollback steps, and Phase 6B execution plan.

## Phase 6B-0C

Full application UI audit, live Chromium React `v0.1.16` geometry extraction, and native Lutara UI implementation inside `pilot-lutara/` (still pinned to published `lutara = "=0.1.0-dev.6"`, strictly read-only):

- Complete chrome & workspace matching Tauri border discipline: seamless `k.surface` top chrome (`32px` menubar, `38px` ROM strip with active ROM card + left-grouped `+ Open ROM`, `42px` tab bar with view icons, `2px` cyan/amber underline, borderless inactive tabs, inline pin/close, `Split` + `Ctrl+K`, zero inner horizontal dividers), `44px` Activity Rail / `46px` mobile nav (`<768px`), `264px` Map Explorer (`Simple`/`Adv`, search, filters), `40px` viewbar (recessed `k.bg` pill tray with icons across `2D Table`, `Split 3D`, `Split Wave`, `Full Waveform`, `Full 3D`, `Memory Map`), exclusive `Inspector` and `Map Scanner` right docks separated by `1px` vertical hairlines, and `26px` status bar.
- Interactive 3D Surface viewer (`src/surface3d/` + `src/app/pointer.rs` via `run_cpu_windows`): Euler drag orbit, free pan (`[hand]`), mouse wheel zoom, click-to-pick vertex with cyan needle & readout pill, camera-aware calibration cage, directional Lambertian relief shading, CAD base skirt walls, optional Base ROM ghost wireframe, Camera & Options popovers, and vertical zoom/reset capsule. Primary views also feature draggable `Split 3D` (side-by-side) and `Split Wave` resize handles, cohesive framed `2D Table`, extracted `Scalar/Flag`, framed `Waveform` with `Pitch` & drag-pan, and `Memory Map` with vivid segment color swatches.
- `17` floating `Stack` modals covering **12/12** Tauri `ToolWindowKind` windows (Command Palette, 12-tab Engineering Toolkit, BIN Diff, 6-tab Workbench, Telemetry Replay with 3-col `SupercarCluster`, read-only `AFR Auto-Tune Assistant` with locked Apply, locked read-only Flash + Diagnostics, Reference Super-Catalogue, Map Properties, Multi-ROM Compare, Shortcuts, EN/ID `How To Use` with `8` chapters & Glossary, About, offline `Software Updates` with disabled Check Again, Smart Open, Export Checksum Guard, Session Safety Scope).
- Assets & design system: `assets/kivi-mark-16.rgba`, `40` cached SVG stroke icons, bundled OFL-1.1 static **Google Sans** Regular/Bold + **JetBrains Mono** Regular/Bold (`assets/fonts/`, `353 KiB` total, notices in [OFL-NOTICES.txt](assets/fonts/OFL-NOTICES.txt)), WCAG AA contrast verified by unit tests in both Carbon Dark and Lab Light.
- See [UI_AUDIT_INVENTORY.md](docs/UI_AUDIT_INVENTORY.md), [VISUAL_SPEC.md](docs/VISUAL_SPEC.md), [phase-6b-0c-full-ui-audit-qualification.md](docs/reports/phase-6b-0c-full-ui-audit-qualification.md), and [phase-6b-0c-task-record.md](docs/reports/phase-6b-0c-task-record.md).
- Review captures: run `--dump-review <new-dir>` to generate all `44` lossless scenes across Dark/Light, `4` viewports, and `1.0x/1.25x/1.5x/2.0x` HiDPI scales.

## Phase 6B-0B

Start with an empty native workspace. Open **Sample + definitions** for the
read-only calibration matrix, or **Sample ROM only** for binary inspection
without definitions. The view toolbar opens Hex, waveform and replay tabs.
Use Map Explorer to search names, categories and hexadecimal addresses.
Use the activity rail to toggle the Inspector or theme.

The matrix has Stock/Compare, Eng/Raw and Cells modes. Hex supports goto,
hex-byte search, interpretation type, endianness, pitch and comparison
highlights. The binary waveform uses the same ROM bytes, with bounded
min/max bins, pan and zoom. See the [parity inventory](docs/PARITY.md).

Capture with `--dump-ppm <new-dir>`, optionally adding `--light`,
`--compact`, `--expanded` or `--scale-125`. The native runtime remains a
synthetic, read-only pilot. The production app owns real file and device
workflows.

## Phase 6B-0

The pilot now uses kiviTuner's menu hierarchy, ROM workspace tabs, Map
Explorer, Inspector, status bar and Carbon Dark or Lab Light palette.
Use **View** for theme and panel controls. The **Read-only** indicator
opens the session scope dialog. Narrow windows use a consolidated menu.
See [design tokens](docs/DESIGN.md) and [parity coverage](docs/PARITY.md).

## Commands

Run the full isolated qualification script against the published `crates.io` version (checks `crates.io` pin, `54` domain unit tests, pilot regression tests, `--headless-bench`, and root lockfile immutability):

```sh
./scripts/check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.6
```

The dev.6 pin declares a minimum Rust version of 1.100.1. On hosts with an
older default toolchain, select a separately installed supported toolchain:

```sh
KIVI_PILOT_TOOLCHAIN=1.100.1 ./scripts/check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.6
```

Run pilot tests, a release benchmark, or capture all six views manually:

```sh
CARGO_TARGET_DIR=/var/tmp/kivituner-lutara-target RUSTFLAGS="-D warnings" \
  cargo +stable test --locked --offline -j1 --manifest-path pilot-lutara/Cargo.toml

CARGO_TARGET_DIR=/var/tmp/kivituner-lutara-target \
  cargo +stable run --release --locked --offline -j1 --manifest-path pilot-lutara/Cargo.toml -- --headless-bench

CARGO_TARGET_DIR=/var/tmp/kivituner-lutara-target \
  cargo +stable run --release --locked --offline -j1 --manifest-path pilot-lutara/Cargo.toml -- --dump-ppm /var/tmp/kivi-pilot-screens
```

Run the live native X11 CPU desktop window under `xvfb-run` with trace telemetry:

```sh
CARGO_TARGET_DIR=/var/tmp/kivituner-lutara-target \
  xvfb-run -a -s "-screen 0 1280x800x24" \
  cargo +stable run --release --locked --offline -j1 --manifest-path pilot-lutara/Cargo.toml -- --trace
```

For review captures, append `--light`, `--compact` (640 × 480), or
`--scale-125` to `--dump-ppm <new-dir>`. The default is 1280 × 800 at scale 1.

## Historical Measured Summary (`099dd360f09e4bf3f8942f82e8ec08ef4436b6e7`)

- **Tests (`RUSTFLAGS="-D warnings"`):** `11/11` `pilot-lutara` tests PASS (`0` warnings); `54/54` existing domain tests (`18` `kivi-core`, `20` `kivi-defs`, `12` `kivi-checksum`, `4` `kivi-telemetry`) PASS.
- **Release executable (`kivituner-lutara-pilot`):** `9,340,208 B` (`8.91 MiB`) raw / **`6,688,688 B` (`6.38 MiB`) stripped**.
- **3-run `--headless-bench` median (`1200x760`, CPU):** `VmRSS = 12,964 KiB` (`[12964, 12988, 12956]`), `VmHWM = 12,964 KiB`, `Pss = 10,855 KiB` (`[10866, 10855, 10823]`), `inc_tab_us = 1,604 us` (`[1602, 1690, 1604]`).
- **Primed `RedrawMode::Unchanged` `inc_noop_us` vs `warm_us`:** `overview` `1,642 -> 92 us` (`17.8x`), `config` `1,268 -> 98 us` (`12.9x`), `maps` `4,506 -> 205 us` (`22.0x`), `hex` `5,305 -> 211 us` (`25.1x`), `telemetry` `1,432 -> 107 us` (`13.4x`), `safety` `991 -> 77 us` (`12.9x`).
- **Xvfb trace (`kivituner-lutara-pilot --trace`):** Frame 1 `3,323 us` (`580/580`), Frame 2 `Tab` `2,004 us` (`581/581`), `Escape` exit `0`, `resources released window_state=true`.
