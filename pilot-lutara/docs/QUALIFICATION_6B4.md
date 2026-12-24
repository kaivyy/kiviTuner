# Phase 6B-4: Matched Migration Qualification (`kiviTuner` Tauri vs Lutara)

Matched Linux Xvfb (`1280x800`, `1.0x`) comparison between the production **Tauri v2 / React `v0.1.16`** binary (`main` @ `f255118`) and the isolated **Lutara `pilot-lutara`** binary (`migration/lutara` @ `0b2c865`, strictly pinned to published `crates.io` `lutara = "=0.1.0-dev.6"` with `default-features = false`, `features = ["desktop-cpu", "visualization"]`, zero `[patch.crates-io]`).

> **Scope and Non-Equivalence Notice:** Production Tauri includes the full ECU suite (`j2534-ffi`, `kivi-{project,diff,scanner,formats,physics,flashing,protocol}`, `reqwest`, `tokio`, `tauri-plugin-updater`, embedded React `dist/`). `pilot-lutara` links offline `kivi-{core,defs,checksum,telemetry}` with synthetic/file-backed workflows only and blocks all hardware writes (`EditError::HardwareWriteForbidden`). These measurements compare startup, binary/dependency footprint, runtime process-tree memory, and idle behavior on identical hardware; they do not claim full production feature parity.

## 1. Environment & Verified Baselines

- **kiviTuner `migration/lutara`:** `0b2c86539d2e6eb833e4cc9a00e53d620cf6e81b` (`main`: `f25511810163dbcf82f96327cab5e9a30da5e8c6`)
- **Lutara `dev`:** `53291feeb91f8781ae4a94066466d5df8a42d2e0` (`main` / `v0.1.0-dev.6`: `cc7b01b6098dad8f437432ad83c913a2018fe020`)
- **Lutara Web `main`:** `fb404de0ae131b47799abea098bd6bcfd13d87cb`
- **Host:** Linux `7.0.2-6-pve` x86_64, Intel(R) Core(TM) i3-8100T CPU @ 3.10GHz (4 cores), `13 GiB` RAM, `rustc 1.100.1 (20ddd0171 2026-11-25)` (LLVM `23.1.5`), `webkit2gtk-4.1 2.54.0`, `gtk+-3.0 3.24.49`, `Chromium 155.0.8059.79`, `Node v26.13.1`, `npm 11.20.0`.
- **Storage:** Start/end `270 GiB` used / `107 GiB` available (`72%`); peak during isolated Tauri release + Rollback Drill 2 was `275 GiB` used / `102 GiB` available (`73%`). All scratch build dirs (`/var/tmp/kivituner-tauri-qual-target`, `/var/tmp/kivituner-rollback-pilot-target`, `/tmp/phase6b4_*`) removed cleanly.

## 2. Binary, Asset & Dependency Footprint

| Metric | Production Tauri (`main` `f255118`) | Lutara Pilot (`pilot-lutara`, `=0.1.0-dev.6`) | Ratio / Note |
| --- | ---: | ---: | --- |
| Release binary (raw) | `25,633,760 B` (`24.45 MiB`) | `12,763,712 B` (`12.17 MiB`) | Tauri uses `opt-level="s"`, `lto="thin"`, `strip="symbols"`; pilot uses default release profile |
| Release binary (`strip --strip-all`) | `25,633,760 B` (`24.45 MiB`) | `9,636,784 B` (`9.19 MiB`) | **`2.66x` smaller** stripped |
| Dynamic shared libs (`ldd`) | `169` | `5` | **`33.8x` fewer** (no WebKitGTK, GTK3, libsoup, cairo, pango, JSC) |
| Locked Rust packages | `512` (`Cargo.lock`) | `245` (`pilot-lutara/Cargo.lock`) | Independent lockfiles; root `Cargo.lock` untouched |
| npm packages (`package-lock.json`) | `200` (`node_modules` `153,394,080 B` / `171 MiB` disk) | `0` | Zero Node/JS runtime |
| Bundled frontend / font assets | `dist/` `2,340,058 B` (`52` files, embedded in release) | `assets/fonts/` `358,632 B` (`5` files, OFL-1.1 static) | Static `Google Sans` + `JetBrains Mono` |
| UI + host source size | `src/` `391` files / `150,472` LOC (`389` TS/TSX / `149,867` LOC) + `src-tauri/src/` `54` `.rs` / `32,362` LOC | `pilot-lutara/src/` `63` `.rs` / `27,428` LOC | Every pilot `.rs` file `< 1,000` LOC |

## 3. Matched Xvfb Desktop Runtime (`1280x800`, `1.0x`)

Run under identical `xvfb-run -a -s "-screen 0 1280x800x24" dbus-run-session` with fresh per-trial `HOME`, `XDG_*`, and `KIVITUNER_STATE_DIR`. Memory aggregates sum the entire app process tree (excluding Xvfb/dbus/python infrastructure). **`Pss`** (from `/proc/<pid>/smaps_rollup`) is the primary non-overlapping physical RAM metric; summed `VmRSS` overcounts shared pages across WebKitGTK processes and is listed separately.

- **Valid 3-process Tauri trials:** `T2`, `T3`, `T4` (`kivituner` + `WebKitNetworkProcess` + `WebKitWebProcess`).
- **Disclosed anomaly (`T1`):** Spawned only `1` process (`map_ms=None`, `Pss=77,943 KiB`, `VmRSS=108,504 KiB`) during initial Xvfb startup race; excluded from the 3-process Tauri median and replaced with `T4`.

| Metric | Tauri Default (`T2, T3, T4`, `n=3`) | Tauri SW Diag (`T_SW_DIAG`, `n=1`) | Lutara Pilot (`L1, L2, L3`, `n=3`) | Ratio (Tauri Default / Lutara) |
| --- | ---: | ---: | ---: | --- |
| X11 window map (`ms`) | `324.57` `[268.75..378.02]` | `324.62` | **`57.26`** `[55.11..58.59]` | **`5.67x` faster** |
| App processes | `3` | `3` | **`1`** | **`3x` fewer** |
| Total threads | `63` `[62..64]` | `40` | **`1`** | **`63x` fewer** |
| `t=5 s` `sum(Pss)` (`KiB`) | `251,579` (`245.68 MiB`) `[249,901..251,713]` | `189,204` (`184.77 MiB`) | **`18,087`** (`17.66 MiB`) `[18,030..18,183]` | **`13.91x` lower** (`10.46x` vs SW) |
| `t=5 s` `sum(Private_Dirty)` (`KiB`) | `91,924` (`89.77 MiB`) `[91,420..92,364]` | `53,772` (`52.51 MiB`) | **`7,496`** (`7.32 MiB`) `[7,444..7,496]` | **`12.26x` lower** |
| `t=5 s` `sum(VmRSS)` (`KiB`)* | `437,796` (`427.54 MiB`) `[435,036..438,228]` | `340,256` (`332.28 MiB`) | **`23,104`** (`22.56 MiB`) `[23,044..23,204]` | **`18.95x` lower** |
| `t=15 s` `sum(Pss)` (`KiB`) | `251,557` (`245.66 MiB`) `[249,925..251,737]` | `189,228` (`184.79 MiB`) | **`18,087`** (`17.66 MiB`) `[18,031..18,186]` | **`13.91x` lower** |
| `10 s` idle CPU (`ms` / `% 1 core`) | `0.0` (`0.0%`) `[0.0..20.0 ms]` | `10.0` (`0.1%`) | **`0.0` (`0.0%`)** `[0.0..0.0]` | Equal quiet idle |
| Xvfb `ffmpeg x11grab` frame | Black (`3,172 B`, `non_black=0.000039`, `luma=0.01`, `unique_rgb=2`) | Black (`3,172 B`, identical) | **Rendered (`54,265 B`, `non_black=0.999883`, `luma=20.13`, `unique_rgb=536`)** | Real frame on Xvfb |

*`sum(VmRSS)` double-counts shared library pages across multi-process WebKitGTK; use `sum(Pss)` for physical RAM comparison.*

**Per-process breakdown (`T4`, representative 3-process Tauri trial):**
- `kivituner` (`24` threads): `Pss = 103,168 KiB`, `Private_Dirty = 35,788 KiB`, `VmRSS = 178,172 KiB`
- `WebKitNetworkProcess` (`13` threads): `Pss = 29,635 KiB`, `Private_Dirty = 12,952 KiB`, `VmRSS = 69,004 KiB`
- `WebKitWebProcess` (`25` threads): `Pss = 118,776 KiB`, `Private_Dirty = 43,184 KiB`, `VmRSS = 190,620 KiB`

**Diagnostics & observations:**
- **Tauri black frame under non-composited Xvfb:** `tauri.conf.json` sets `"transparent": true` (`Depth: 32` visual), so both default env and `T_SW_DIAG` (`WEBKIT_DISABLE_DMABUF_RENDERER=1 WEBKIT_DISABLE_COMPOSITING_MODE=1 LIBGL_ALWAYS_SOFTWARE=1 GDK_BACKEND=x11`) output a black capture under non-composited Xvfb. Physical composited desktop verification remains open.
- **WebKitGTK `2.54.0` log quirk:** All Tauri trials emitted `CRITICAL: void webkit_memory_pressure_settings_set_conservative_threshold(...): assertion 'value < settings->configuration.strictThresholdFraction' failed`.
- **Lutara `--trace` Frame 1 & idle:** `redraws=1 submissions=1 presentation_requests=1 size=1280x800 scale=1`, `replayed=572/572`, `buf_bytes=4,096,000`, `render_us=3,203` (`[3,178..3,324]`), `convert_us=3,319` (`[3,283..3,450]`), `present_us=6` (`[5..6]`), `lifecycle trim_tier=GiveBackUnused generation=1`.
- **Lutara interactive smoke (`L_INTERACTIVE`):** `map_ms=56.48 ms`, `xdotool` sequence (`Tab`, `ctrl+k`, `Escape`, `Escape`) all returned `rc=0`, `render_us=3,180`, `convert_us=3,277`, `present_us=5`, `leftovers=[]`.

## 4. Complementary Benchmarks (Separate Domains)

### 4.1 Chromium Headless Reference over Production React `dist/` (`n=1` valid load)

Served from `/root/kiviTuner/dist` via local `python3 -m http.server` (`1280x800`, `--headless=new --disable-gpu`). Other attempts hit an `about:blank` navigation race and were excluded from metrics; this single verified load (`C3`) is reported strictly as a browser-engine reference, not WebKitGTK.

- **URL / title:** `http://127.0.0.1:40529/` / `kiviTuner | ECU Remap & Definition Suite` (`dom_nodes = 420`)
- **Load timing:** `DOMContentLoaded = 2,004.6 ms`, `load = 2,004.8 ms`, `first-contentful-paint = 2,096 ms`
- **JS heap:** `used = 4,669,896 B`, `total = 7,968,252 B`
- **Process tree:** `11` processes, `104` threads, `Pss = 399,460 KiB` (`390.10 MiB`), `sum(VmRSS) = 923,588 KiB` (`901.94 MiB`)

### 4.2 Lutara Release `--headless-bench` (3-Run Medians at `0b2c865`)

| Metric | Median | Range `[min..max]` |
| --- | ---: | --- |
| `pilot_first_frame_us` | `13,874 us` | `[13,841..13,929]` |
| `inc_tab_us` | `6,295 us` | `[6,241..6,815]` |
| `vm_rss_kib` / `vm_hwm_kib` / `pss_kib` | `15,592` / `16,856` / `13,266 KiB` | `[15,508..15,728]` / `[16,492..17,268]` / `[13,238..13,269]` |
| `single_edit_us` / `rep100_med_us` / `rep100_p95_us` | `987` / `973` / `978 us` | `[981..991]` / `[973..976]` / `[977..989]` |
| `undo_us` / `redo_us` / `revert_map_us` / `revert_all_us` | `8` / `974` / `975` / `1 us` | `[7..9]` / `[973..981]` / `[973..993]` / `[1..2]` |
| `cow_shadow_bytes` / `undo_256_rss_delta_kib` | `4,096 B` / `0 KiB` | `[4,096..4,096]` / `[0..12]` |
| `cross_view_sync_us` | `28,901 us` | `[28,869..30,712]` |
| `doc_switch_us` / `open_close_10x_rss_delta_kib` | `13 us` / `0 KiB` | `[13..14]` / `[0..0]` |
| `split_3d_us` / `split_wave_us` / `detached_popout_us` | `12,293` / `20,121` / `5,346 us` | `[12,292..12,370]` / `[19,891..20,514]` / `[5,202..5,393]` |

**Continuous `lutara::List` Explorer (`mounted_rows = 19`, `sem_nodes = 285` constant):**
- `2,000` maps: `layout_us = 1,772` `[1,767..1,774]`, `scroll_p95_us = 1,661` `[1,636..1,689]`
- `5,000` maps: `layout_us = 2,487` `[2,340..5,405]`, `scroll_p95_us = 2,392` `[2,075..2,797]`
- `10,000` maps: `layout_us = 3,285` `[3,162..3,513]`, `scroll_p95_us = 3,032` `[2,911..3,754]`

**Scale Matrix (3-run medians, `cow_bytes = 4,096 B` constant):**

| ROM | Maps | `bin_load` | `xdf_parse` | `idx_build` | `query` | `edit` | `undo` | `redo` | `deferred_hash` | `save_as` | `rss_kib` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `64 KiB` | `64` | `728 us` | `737 us` | `16 us` | `4 us` | `978 us` | `2 us` | `962 us` | `0 us` | `94 us` | `17,508` |
| `1 MiB` | `512` | `10,790 us` | `6,911 us` | `96 us` | `19 us` | `16 us` | `2 us` | `1 us` | `15,432 us` | `514 us` | `22,076` |
| `4 MiB` | `1,024` | `43,622 us` | `15,577 us` | `251 us` | `34 us` | `21 us` | `2 us` | `1 us` | `61,922 us` | `1,760 us` | `30,800` |
| `16 MiB` | `2,000` | `173,067 us` | `32,320 us` | `416 us` | `75 us` | `19 us` | `2 us` | `1 us` | `247,544 us` | `7,031 us` | `62,084` |
| `32 MiB` | `2,000` | `342,487 us` | `32,244 us` | `400 us` | `71 us` | `22 us` | `2 us` | `1 us` | `495,340 us` | `14,938 us` | `95,140` |
| `64 MiB` | `2,000` | `687,124 us` | `32,618 us` | `409 us` | `70 us` | `22 us` | `2 us` | `1 us` | `992,389 us` | `28,114 us` | `161,252` |

**Per-view `inc_noop_us` (`RedrawMode::Unchanged`):** `overview` `168 us` (`warm=2,012`), `config` `134 us` (`2,032`), `maps` `242 us` (`4,157`), `hex` `337 us` (`5,518`), `telemetry` `191 us` (`2,518`), `safety` `132 us` (`2,043`), `waveform` `376 us` (`9,274`), `memory_map` `223 us` (`3,697`).

## 5. Production Tauri Non-Regression & Rollback Qualification Drills

### 5.1 Non-Regression Results (Zero Tracked Production Edits)

- Production frontend (`npm test`): **`870/870` pass** (`0` fail).
- Production Tauri host (`cargo +stable test --locked --offline -j1 -p kivituner --lib`): **`77/77` pass** (`0` fail, `0` ignored).
- Domain crates (`kivi-core 18`, `kivi-defs 20`, `kivi-checksum 12`, `kivi-telemetry 4`): **`54/54` pass**.
- Pilot (`./scripts/check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.6`): **`47/47` pilot + `54/54` domain pass**, `6` `crates.io` `lutara*` crates at `0.1.0-dev.6`, root `Cargo.lock` untouched.

### 5.2 Executed Non-Destructive Rollback Drills

| Drill | Target | Verification | Result |
| --- | --- | --- | --- |
| Drill 1 | Detached worktree at production `main` (`f255118`) | Verified `pilot-lutara/` absent, root `Cargo.toml` clean of `pilot-lutara`, domain tests `kivi-{checksum,core,defs,telemetry} --lib` offline (`12+18+20+4`) | **PASS (`54/54`)** |
| Drill 2 | Detached worktree at pilot anchor (`3f1cf3c`, restored `=0.1.0-dev.6`) | Executed `scripts/check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.6` in isolated scratch target (`7m 03s` release build, `20/20` pilot, `54/54` domain, `--headless-bench` `15,080 KiB` RSS / `12,673 KiB` PSS) | **PASS** |

Both drills ran in `/var/tmp/kivituner-rollback-drill`, removed cleanly afterward (`git worktree list` shows only `/root/kiviTuner 0b2c865 [migration/lutara]`).

## 6. Go / No-Go Migration Readiness Matrix

| Area | Status | Evidence / Remaining Gate |
| --- | --- | --- |
| Offline calibration workbench (`BIN`, `XDF/kivi-JSON`, CoW shadow RAM, undo/redo, Hex, Matrix, Waveform, 3D, `16` windows) | **GO (Linux CPU/Xvfb scope)** | `13.91x` lower `Pss`, `5.67x` faster X11 map, `2.66x` smaller stripped binary, `33.8x` fewer shared libs, `47/47` pilot + `54/54` domain, both rollback drills PASS. |
| Visual acceptance & physical desktop parity | **OPEN GATE** | Owner visual review of Phase 6B-0C..6B-3 ZIP archives pending; physical Linux DRI3/Wayland, Windows Session `1+` (`EXP-6`), and macOS Metal unverified. Tauri renders black under non-composited Xvfb. |
| Lutara framework upgrades (`0.1.0-dev.7`) | **PENDING OWNER** | Stage A (`a2fd734`), Stage B3 (`394b438`), and input support (`a61c0c5`) verified zero-patch on `dev`; `pilot-lutara` remains strictly on `=0.1.0-dev.6` until owner authorizes publish. |
| Production domain parity (`.kiviproj`, `.a2l`, `.ols`, scanner, physics, checksum repair, updater) | **DEFERRED (Phase 6B-5+)** | Implemented in production Tauri (`main`); not yet migrated into `pilot-lutara`. |
| Live ECU / J2534 / CAN / serial / flashing / autotune writes | **NO-GO / BLOCKED** | Intentionally excluded and actively rejected at runtime (`EditError::HardwareWriteForbidden`). Keep production Tauri as the operational flashing/hardware app until dedicated hardware safety qualification passes. |

**Recommendation:** Keep production Tauri (`main` @ `f255118`) as the shipping hardware/ECU application while advancing `migration/lutara` for offline calibration workflows once owner visual acceptance is recorded and Phase 6B-5 domain parity begins.
