# kiviTuner: Lutara Phase 6A/6B Offline Editing Pilot (`pilot-lutara`)

Isolated downstream UI integration pilot on branch `migration/lutara` using the **Lutara** Rust GUI framework (`kaivyy/lutara`, pinned to published **`crates.io` `lutara = "=0.1.0-dev.10"`** with minimal `features = ["desktop-cpu", "visualization"]`, zero `[patch.crates-io]`).

- **Zero mutation of production `kiviTuner`:** Root `Cargo.toml` excludes `pilot-lutara`; root `Cargo.lock` and `.gitignore` stay completely untouched (`pilot-lutara/Cargo.lock` independently pins `267` packages).
- **Direct Rust domain integration:** Links `kivi-core`, `kivi-defs`, `kivi-checksum`, `kivi-telemetry`, `kivi-project`, `kivi-diff`, `kivi-scanner`, `kivi-formats`, and `kivi-physics` directly without JSON/Tauri IPC.
- **Safety boundary:** Offline synthetic/file shadow RAM editing only (`ECU Disconnected`, original ROM strictly immutable, opt-in shadow-only checksum repair, zero J2534/serial/flashing/ECU hardware I/O; runtime actions actively rejected via `EditError::HardwareWriteForbidden`).

See [MIGRATION.md](docs/MIGRATION.md), [DOMAIN_PARITY_6B5.md](docs/DOMAIN_PARITY_6B5.md), [EDITING_ARCHITECTURE.md](docs/EDITING_ARCHITECTURE.md), [FILE_WORKFLOW_ARCHITECTURE.md](docs/FILE_WORKFLOW_ARCHITECTURE.md), [WORKSPACE_ARCHITECTURE.md](docs/WORKSPACE_ARCHITECTURE.md), [HARDWARE_BACKEND_ARCHITECTURE.md](docs/HARDWARE_BACKEND_ARCHITECTURE.md), [PLATFORM_BUILD_GUIDE.md](docs/PLATFORM_BUILD_GUIDE.md), and [QUALIFICATION_6B4.md](docs/QUALIFICATION_6B4.md) for the complete architecture, benchmarks, and Phase 6B roadmap.

## Published security preview (`=0.1.0-dev.10`)

Only the six resolved Lutara packages change. The CPU desktop and visualization profile does not enable the GPU renderer or the Linux accessibility adapter. No application editing or hardware behavior changes. Keep existing Windows test artifacts labeled dev.9. Follow the [platform build guide](docs/PLATFORM_BUILD_GUIDE.md) and [fixture requirements](docs/TEST_FIXTURE_REQUIREMENTS.md) for independent qualification.

Linux qualification passed the dependency guard, 86 pilot tests, 54 domain tests, 90 simulator tests and Clippy with warnings denied. At 1120 × 720, Xvfb captures of dev.9, dev.10 and the extracted AppImage matched after resize and Tab. These are virtual desktop checks. Physical Windows and macOS builds remain separate.

## Historical promotion (`=0.1.0-dev.9`)

Promotes `pilot-lutara` from `=0.1.0-dev.8` to official published **`crates.io` `lutara = "=0.1.0-dev.9"`** (zero `[patch.crates-io]`, `267` lock packages, strictly the `6` active `lutara*` registry crates updated with exact `crates.io` SHA-256 digests, `lutara-render-gpu` absent, `src/modals/about.rs` and `src/views.rs` labels synced):

- **Linux verification (`rustc 1.100.1`):** `check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.9` **PASS** (`86/86` pilot tests + `54/54` core domain tests, `source=crates.io`, `root_cargo_lock=untouched`), `--features hardware-sim-backend` **`90/90` PASS (`27.18s`)**, remapped stripped binary **`14,382,504 B`** (`SHA-256 01b8e85729651265d72b64b9e94c001414d2183d214722ce1f4ba3872cecb86d`, `5` `ldd` libs, `0` private host paths), `kiviTuner-native-linux-x64.AppImage` **`6,326,776 B`** (`SHA-256 ccd84756c5e061b65c0d7c870edc626f07f4613420a33546cee00c38ec90e274`, `--appimage-extract-and-run --headless-bench` PASS), live Xvfb smoke **`RC=0`**.
- **3-run Linux headless bench medians (`=0.1.0-dev.9`):** `first_frame_us=16,357`, `inc_tab_us=6,980`, `vm_rss_kib=17,156`, `pss_kib=15,259`, `doc_switch_us=14`, `64m edit_us=17`, `64m rss_kib=97,928`, `10k scroll_p95_us=838`, `heatmap_scroll p50=6,655 us`, `window_resize_sweep p50=6,119 us`, `telemetry_20hz p50=14,024 us`.
- **Windows x64 artifacts (`=0.1.0-dev.9`):**
  - `kiviTuner-native-windows-x64.exe` (GNU portable, `12,206,744 B`, `SHA-256 a42dbb5ece65908deb496f5ce0d3606b441b3b344800b0281117dbcf93e965a3`, `0` private host paths).
  - `kiviTuner-native-windows-msvc-x64.exe` (native MSVC, `14,899,712 B`, `SHA-256 c639b0d7324f67f476648d53540db77bf9336c3413798d583d174066263ae2b1`, `0` private host paths): **`86/86` pilot tests (`25.71s`)**, headless bench (`first_frame_us=14,352`, `explorer_10k scroll_p95=1,003 us`, `heatmap_scroll p50=1,114 us`, `window_resize_sweep p50=1,121 us`, `telemetry_20hz p50=14,705 us`), Windows 11 Console Session `1` interactive smoke (`LAST_RESULT=0`, `WIN_COUNT=1`, `WS_B=29,057,024`, `PRIV_B=13,791,232`, `WM_CLOSE EXITED=True`).
- **Maintenance after `fa50979`** passes the existing `u16` menu height directly to the window chrome and its assertion. The measurements above refer to the original promotion. See [verification steps](docs/PLATFORM_BUILD_GUIDE.md).

## Historical Cross-Platform Native Standalone Test Release (`70ced94..722e987`)

Overall status: **PARTIAL** (Windows x64 `.exe` GNU + MSVC and Linux x64 `.AppImage` built and verified on official published `crates.io` `lutara = "=0.1.0-dev.8"`, including native Windows 11 Session `0` and Console Session `1` `desktop-cpu` verification at `722e987`; Windows DX12 `desktop-gpu` / `EXP-6` remains open and macOS `.dmg` artifacts are blocked pending a macOS/Xcode host).

- **Gap closure (`70ced94`, `722e987`):** Fixed broken UI actions (`empty_actions/synth_*`, `scalar_hdr/sc_revert`, `matrix_tools/properties`, `scanner_items/cand_add`, `cat_search/cat_go`), removed orphan arms/dead fields, hardened cross-platform `file_save.rs` root exemptions & Windows no-clobber hard-links, fixed `windows.rs` chrome sync, double shortcut polling, and duplicate OS titlebar (`window_decorations_for_id`), isolated `kivituner-pilot` OS config dirs, added `windows_subsystem = "windows"` and positional CLI file open, platform-aware `Cmd+`/`Ctrl+` shortcut labels, deduplicated streaming CRC32 and `formats_import.rs` onto `kivi_scanner`/`definitions_to_workspace_maps` with `DefRomSource`, wired live `hw_backend.rs` runtime UI, and enabled `[profile.release]` (`lto = "thin"`, `codegen-units = 1`).
- **Packaging (`56baece`):** Added app icons (`assets/icon.{icns,ico,png}`), zero-dep Windows resource `build.rs`, and `scripts/build-{windows-gnu,linux-appimage,macos-dmg}.sh`.
- **Verification (`722e987` / `d26ded2`):** `--no-default-features` check & `cargo tree` clean; `rustfmt` & Clippy (`-D warnings`, default + `hardware-sim-backend`) clean; default tests `86/86`, `hardware-backend` `89/89`, `hardware-sim-backend` `90/90`, core domain `--lib` `54/54`; max LOC `978` (`src/hw_sim.rs`); `0` unsafe; `cargo-audit` `0` vulnerabilities (`1` allowed unmaintained `RUSTSEC-2026-0192`).
- **Standalone deliverables (`native-test-release/`):**
  - `kiviTuner-native-windows-x64.exe` (`12,170,392 B`, `SHA-256 af08902ca02e2ebbb7ef2e9cfedd53c9fc3ab55f890fb2e5f893964657fa6ee5`, `722e987`): unsigned GNU portable release (`LINK VERIFIED`, Wine 10.0 + native Windows 11 Session `0` & Console Session `1` frameless idle `RUNTIME VERIFIED`, `12.18 MiB` `WorkingSetPrivate`, `0.00 ms` 10s idle CPU, `GPU = 0 B`, `ExitCode = 0`, `OWNER ACCEPTANCE PENDING`).
  - `kiviTuner-native-linux-x64.AppImage` (`6,314,488 B`, `SHA-256 c6bf2aac0be51a523fe0c132491396ca32dce5f8d26972293a897a1c3cd8599e`, `56baece`): wraps `14,342,312 B` stripped binary (`5` OS `ldd` libs, `hardware-sim-backend` delta `+22,448 B`; FUSE + `3x --appimage-extract-and-run` + Xvfb `RUNTIME VERIFIED`).
  - `kiviTuner-Native-Test-Materials.zip` (`4,184,409 B`, `SHA-256 04ea23c150bc65ebe38b0ca5b07687987a04fca7265b9c87501a805e1d2632ee`): `18` synthetic fixtures, `31` lossless PNG screenshots (`11` Linux + `6` native Windows 11 Session `0` + `10` frameless Windows 11 Session `1` + `4` Windows/Wine; no Tauri/personal screenshots), licenses, guides, `SHA256SUMS.txt`.
  - `kiviTuner-native-windows-msvc-x64.exe` (`14,865,920 B`, `SHA-256 75efa1d5192b7a25c938240b929f887b0ade1478ed794af97e4eb206765c15b1`, `722e987`): unsigned native Windows 11 MSVC release (`rustc 1.100.1`, `MSVC 14.44.35207`, `rc.exe 10.0.26100.0`, `lto = "thin"`, `18` OS/UCRT/`VCRUNTIME140.dll` imports, `0` private paths; Session `0` + Console Session `1` frameless GUI `RUNTIME VERIFIED`, `86/86` pilot + `534/534` core domain tests, `12/12` `max_rgb_delta=0` vs GNU pre-`722e987`, `01-msvc-welcome-idle.png` vs `09-gnu-welcome-idle.png` byte-identical on Session `1`, populated 7-map edit/undo, resize/max/min/restore, shortcuts, modals, populated `Pop Out` multi-window, `ExitCode = 0`).
  - macOS arm64/x64: `BLOCKED` (no macOS/Xcode build host). Isolated Lutara candidate `fix/macos-desktop-cpu-winit31` @ `e0e9cd0` (`winit 0.31.0-beta.5` / `dispatch2 0.3.1`, zero `dispatch 0.2.0`) is `COMPILE VERIFIED` from Linux (`85/85` Linux pilot tests).

## Historical Final Native Migration Audit (`383fa73`..`e94242e`)

Closes `dev.8` shortcut routing, caching, live view wiring, dead code, feature-gated `kivi-flashing` backend integration, Phase 6B-6C simulated workflow UI, real Ed25519 Minisign updater verification (`minisign-verify = "0.3.0"` with `TEST-ONLY SYNTHETIC` key), and cross-platform config persistence (`src/workspace_persist.rs`), keeping `lutara = "=0.1.0-dev.8"` strictly on `crates.io` (`default-features = false` excludes `kivi-flashing`, `serialport`, `winreg`, `libloading 0.9`, `tokio`, `reqwest`):

- **Verification:** `82/82` default pilot tests, `86/86` `--features hardware-sim-backend` tests, `0` Clippy warnings (`-D warnings`), all `.rs` files `< 1,000` LOC (max `978` in `src/hw_sim.rs`), `0` unsafe in `pilot-lutara`.
- **Platform builds:**
  - **Linux x64:** path-remapped stripped binary **`15,218,296 B`** (`SHA-256 b177034fc2ae5ffee53d0823044ee3f20132fc47587d5aaa764583ba8391af90`, `5` `ldd` libs, `0` private paths, `gitleaks` clean, `hardware-sim-backend` delta `+43,352 B`), `3/3` `--headless-bench`, live Xvfb `WM_DELETE_WINDOW`/`Escape`/`5x windowclose`/`8s windowclose` all exit `0`. Packaged as `kiviTuner-native-linux-x64.zip` (`6,018,331 B`) inside `kiviTuner-Native-Final-Migration-Test-Kit.zip` (`6,110,072 B`, `19` entries, `SHA-256 4cc2b7dacff075ca48b178a9d03a4d424a297653c0369ef6d903e5aaba961b7a`).
  - **Windows x64:** `cargo +stable check --locked --offline --target x86_64-pc-windows-gnu` **PASS** (`54.19s`, `0` errors); release link blocked on host lacking `x86_64-w64-mingw32-dlltool`. No Windows ZIP fabricated.
  - **macOS:** Blocked upstream (`dispatch 0.2.0` license notice; `lutara-platform 0.1.0-dev.8` `compile_error!`). No macOS ZIP fabricated.
- **Safety boundary:** Physical ECU communication, flashing, `0x27` security access, `0x2F` actuator control, and live updater downloads remain unconditionally blocked.

## Published `crates.io` Promotion (`=0.1.0-dev.8`, `FB-1`/`FB-2`/`FB-3` Adopted)

Promotes `pilot-lutara` from `=0.1.0-dev.7` to official published **`crates.io` `lutara = "=0.1.0-dev.8"`** (zero `[patch.crates-io]`, `257` lock packages, only the `6` active `lutara*` crates updated with byte-exact Stage M checksums, `0` unsafe, `0` hardware/network crates, `84` `.rs` files all `< 1,000` LOC, max `989` LOC in `src/file_workflow.rs`):

- **Adopted `0.1.0-dev.8` APIs:**
  - **`FB-1` Typography:** `.font_family("JetBrains Mono")` on `DataGrid` (`src/matrix.rs`) and `HexView` (`src/hex_tools.rs`).
  - **`FB-2` Window placement:** persisted `window_positions` (`src/workspace_persist.rs`, `src/app/mod.rs`, `src/app/file_actions.rs`), `run_cpu_windows_with_placement`, and `ui.window_position()` (`src/windows.rs`).
  - **`FB-3` Global shortcut routing:** `build_app_shortcuts()` (`src/windows.rs`), `handle_command_shortcut` (`src/app/parity_actions.rs`), and `ui.take_command_shortcut()` (`src/app/edit_actions.rs`).
- **Verification:** `check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.8` **PASS** (`78/78` pilot tests + `54/54` core domain tests, `source=crates.io`, `root_cargo_lock=untouched`), `cargo +stable clippy --locked --offline --all-targets -- -D warnings` (`0` warnings), remapped stripped binary **`15,014,680 B` (`14.32 MiB`)** (`SHA-256 aa560aee307c4d4f0e1663a527fb7434b98aed01b014c7adc9bf813803ff9c5a`, `5` `ldd` libs, `ZERO_PRIVATE_PATHS_IN_BINARY`, `gitleaks` `no leaks found`).
- **3-run headless bench medians (`=0.1.0-dev.8`):** `first_frame_us=14,328`, `inc_tab_us=6,873`, `vm_rss_kib=16,892`, `pss_kib=14,773`, `doc_switch_us=13`, `open_close_10x_rss_delta_kib=0`, `64m` `rss_kib=97,304` / `edit_us=23` / `undo_us=2` / `redo_us=1` / `cow_bytes=4,096` / `flat_cache_b=0` / `save_as_us=28,525`, `10k` Explorer `layout_us=1,744` / `mounted_rows=19` / `scroll_p95_us=1,463`, `64m` hash concurrency `edit_us=17` / `queue_delay_us=41` / `full_hash_ms=632` / `ui_event_during_hash_us=2,788`, `pilot_churn_16m_5x` flat (`0 KiB` intra-run drift), `pilot_churn_64m_3x` flat after initial cycle, `live_doc_bytes_after=65,536 B`, `telemetry_sim_poll_only=0 us`, `telemetry_sim_render_20hz` P95 `20,721 us`.
- **Visual diff vs Pre-`dev.8` ZIP:** `SAME=7 CHANGED=24` driven by crisp `JetBrains Mono` monospace rendering in `DataGrid` and `HexView` (inspected Dark/Light/800x600@1.25x/Hex/Split 3D/Split Wave: zero clipping, zero overlap, balanced spacing).
- **Live Xvfb lifecycle on official published `=0.1.0-dev.8`:** `WM_DELETE` exit `0` (`released=True`), `Escape` exit `0` (`released=True`), `5/5 xdotool windowclose` exits `[0, 0, 0, 0, 0]`, `8s windowclose` exit `0` (`released=True`), resolving the prior `winit 0.30.13` `GetGeometry` `BadDrawable` (`EXIT=101`) crash on published `crates.io`.
- **Open gates preserved:** Physical transports (`6B-6B`), live ECU flashing (`6B-6C`), encrypted `.frf` decryption, physical desktop/touch/multi-monitor/macOS/Windows qualification, Phase `6C` packaging/installers/signing, and owner visual acceptance.

## Full Native Migration Closure (`=0.1.0-dev.7`, Code Commit `9224d24`)

Closes visual, WCAG AA, nonplanar 3D, large-ROM RSS, updater, interaction, and portable-test gaps on published `crates.io` `lutara = "=0.1.0-dev.7"` (zero `[patch.crates-io]`, `257` lock packages, `0` unsafe, `0` hardware/network crates):

- **Key closures (`12431f1`, `4741852`, `9224d24`):** Nonplanar `12x16` VE dome (`surface3d/nonplanar.rs`), WCAG AA `DARK.border_strong = 0x64748B` (`3.81:1`), `matrix.rs` scrollbar/compact/narrow polish, `panels.rs` `ScrollArea`, `hex_tools.rs` compact footer, `waveform.rs` direct `rect` bars, `Save As & Continue` unsaved-changes option, `SIM BUS`/`REPLAY`/`"Disconnect"` telemetry labels, offline update manifest validator (`src/updater_model.rs`, network disabled), early `rom_vec` drop (`64m` `flat_cache_b=0`, RSS down to `97,532 KiB` / `95.2 MiB`), and isolated portable domain test branch (`fix/kivi-scanner-portable-tests` @ `50b264e`, unmerged).
- **Verification:** `72/72` pilot tests (`0` Clippy warnings), `1,395 passed; 0 failed; 9 ignored` portable 9-crate tests (`50b264e`), `19,307,880 B` raw / `15,007,904 B` (`14.31 MiB`) stripped (`5` `ldd` libs, `ZERO_PRIVATE_PATHS_IN_BINARY`), 3-run medians `vm_rss_kib=16,824` / `pss_kib=14,686`, `0` Xvfb idle redraws (`8s`), `12/12` real `Ui::dispatch` trace PASS, `0` `cargo-audit` vulns, `gitleaks` `0` leaks.
- **Lutara local candidate (`dev` @ `7f4c13f`, NOT pushed, NOT bumped to `0.1.0-dev.8`):** `FB-1`, `FB-2`, and `FB-3` all `CANDIDATE-QUALIFIED` (zero-patch `pilot-lutara` `72/72` + release build + `fb-check`).
- **Review package:** `kiviTuner-Full-Native-Migration-Closure-Review.zip` (`9,572,501 B` / `9.13 MiB`, SHA-256 `ebde4a0afda60e6e46de393aedca6f5310a83df8430257487dda468ceeb27ade`, `31` lossless scenes + `11` before/after + `2` contact sheets + `SHA256SUMS.txt` `48/48 OK`).
- **Open gates & caveats:** Physical transports (`6B-6B`), live ECU flashing (`6B-6C`), encrypted `.frf` decryption, physical desktop/touch/multi-monitor qualification, upstream `winit 0.30.13` X11 `GetGeometry` `BadDrawable` panic on Xvfb `xdotool windowclose` (`APP_EXIT=101`), Phase `6C` packaging/installers, and owner visual acceptance. See [MIGRATION.md](docs/MIGRATION.md), [PARITY.md](docs/PARITY.md), and [FORMAT_MATRIX.md](docs/FORMAT_MATRIX.md).

## Historical Full Native Migration Qualification (`=0.1.0-dev.7`, Local `369151e`)

Extends Phase 6B-5 toward full offline functional parity on published `crates.io` `lutara = "=0.1.0-dev.7"` (zero `[patch.crates-io]`, `257` lock packages, `0` unsafe, `0` hardware/network crates):

- **Coverage:** `.hex`/`.srec`, `.xml`/`.ini`/`.csv`, `.xdf`/`.json` export, `kivi-project` `base_address`/savepoints/annotations, OEM checksum registry (`66` engines) + two-step confirm, editable Map Properties/`+ New Map`/monotonic Axis editing, TSV clipboard, live offline `VeAutoTuneEngine`, Preferences/Toasts/Shortcuts, and **Phase 6B-6A** simulator/firewall/redacted flight recorder (`hw_sim.rs`).
- **Verification:** `64/64` pilot tests (`0` Clippy warnings), `1,395/3/6` 9-crate domain tests (`3` missing uncommitted `PAIRING_INDEX.md`), `14.19 MiB` stripped, `5` `ldd` libs, `17,368 KiB` RSS / `15,347 KiB` PSS (3-run median), `0` Xvfb idle redraws, `0` `cargo-audit` vulns, `gitleaks` `0` leaks.
- **Review harness:** Run `--dump-full-migration-review <new-dir>` to capture all `29` lossless scenes covering main workspace, Dark/Light, responsive sizes, `800x600 @ 1.25x`, formats, editing, workbench, preferences, detached 3D pop-out, Phase 6B-6A simulator states, and unsaved-changes guard.
- **Open gates:** Physical transports (`6B-6B`), live ECU flashing (`6B-6C`), encrypted `.frf` decryption, physical desktop testing, and owner visual acceptance. See [MIGRATION.md](docs/MIGRATION.md), [PARITY.md](docs/PARITY.md), and [FORMAT_MATRIX.md](docs/FORMAT_MATRIX.md).

## Phase 6B-5

Promotes `pilot-lutara` to published `crates.io` `=0.1.0-dev.7` (`abcf198`), adopts `ui.take_shortcut()` / `ui.take_gesture()`, and integrates 5 offline domain crates (`kivi-project`, `kivi-diff`, `kivi-scanner`, `kivi-formats`, `kivi-physics`; `245 -> 257` lock packages, zero `kivi-flashing`/`kivi-protocol`/`kivi-j2534-bridge`/`reqwest`). See [DOMAIN_PARITY_6B5.md](docs/DOMAIN_PARITY_6B5.md):

- **Coverage:** `.a2l`/`.kp`/`.dam`/`.ols` offline importers (OOB locked `read_only = true`), read-only `.vbf` (CRC16 verified)/`.frf`/`.sgo`/`.odx` inspection, production-compatible `.kiviproj` v1 bundles & checkpoints, `kivi-diff` address-gated BinDiff & cross-session Multi-ROM Compare, bounded 2-thread `kivi-scanner` worker + `Add Map` promotion, `kivi-physics` Engineering Toolkit, and `kivi-checksum` verify + opt-in shadow-RAM-only repair (undoable).
- **Verification:** `./scripts/check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.7` PASS, `53/53` pilot tests, `54/54` core domain tests, `0` Clippy warnings, `12.90 MiB` stripped (`+3.71 MiB` vs 6B-4, `1.90x` smaller than Tauri `24.45 MiB`), `5` `ldd` libs, `16,484 KiB` RSS / `14,467 KiB` PSS (3-run median), `redraws=1` / `0` idle redraws on Xvfb `1280x800`.

## Phase 6B-4

Matched Linux Xvfb (`1280x800`, `1.0x`) qualification comparing production Tauri v2 (`main` @ `f255118`, `webkit2gtk-4.1 2.54.0`) against `pilot-lutara` (`0b2c865`, published `crates.io` `=0.1.0-dev.6`). See [QUALIFICATION_6B4.md](docs/QUALIFICATION_6B4.md):

- **Footprint:** stripped `9.19 MiB` vs `24.45 MiB` (`2.66x` smaller), `5` vs `169` `ldd` shared libs, `245` vs `512` Rust lock packages, `0` vs `200` npm packages.
- **Runtime (`n=3` valid 3-process Tauri trials `T2..T4` vs `L1..L3`):** `Pss` **`18,087 KiB`** (`17.66 MiB`) vs `251,579 KiB` (`245.68 MiB`, **`13.91x` lower**), `Private_Dirty` `7,496` vs `91,924 KiB`, `map_ms` **`57.26 ms`** vs `324.57 ms` (**`5.67x` faster**), `1` proc / `1` thread vs `3` procs / `63` threads, `0.0%` idle CPU on both.
- **Non-regression & rollback:** `npm test` `870/870`, `kivituner --lib` `77/77`, `pilot` `47/47`, domain `54/54`; Rollback Drill 1 (`f255118`) and Drill 2 (`3f1cf3c`) both PASS. Production Tauri stays active for ECU/flashing/hardware and unmigrated domains.

## Phase 6B-3

Closes Phase 6B-1/6B-2 gaps and adds the multi-document professional workspace on published **`crates.io` `lutara = "=0.1.0-dev.6"`** (zero `[patch.crates-io]`, zero new external dependencies, `245` locked pins, `#![forbid(unsafe_code)]`):

- **Gap closure:** `DeferredUndoStack` (`src/document_undo.rs`) cuts `16 MiB` undo from `154.774 ms` to **`2 us`** (`64 MiB` undo **`2 us`**) with explicit `ChecksumFreshness::{Verified, Deferred}` (`"CRC PENDING"`), single reusable `AsyncFileLoader` thread, XML nesting depth guard (`64`), `64 MiB` boundary suite, and hardened `save_shadow_as` (ancestor symlinks, `(dev, ino)` hard-link identity, Unix no-clobber `hard_link`).
- **Workspace:** Per-ROM `DocViewState`, duplicate-file dedup, per-ROM `x` close + multi-dirty shutdown guard, continuous **`lutara::List`** Map Explorer (`19` mounted rows constant across `2k`/`5k`/`10k` maps), resizable Explorer/Inspector docks + `cmd_reset_layout`, schema-v1 persistence (`src/workspace_persist.rs`), and `16` native `CpuWindow`s (`3` detached pop-outs sharing `Rc<RefCell<PilotApp>>`).
- **Visualization & review:** Heatmap legend + `*N chg` footer, live waveform `defs` + amber changed-range overlay, dynamic bounded-sampled Memory Map, `XdfValidationReport` in Map Properties, explicit offline telemetry labels, and 18-scene `kiviTuner-Phase6B3-Professional-Workspace-Review.zip` (`--dump-workspace-review <new-dir>`).
- **Verification (`9b25191`):** `47/47` `pilot-lutara` tests (`0` Clippy warnings), `9,636,784 B` (`9.19 MiB`) stripped, `16,008 KiB` RSS, `13,785 KiB` PSS, `doc_switch_us = 13 us`, `open_close_10x_rss_delta_kib = 0`.

## Phase 6B-2

Adds real offline file workflows, XDF/JSON validation, multi-document switching, indexed search, virtualized Map Explorer, and scalable large-dataset editing (still strictly on published **`crates.io` `lutara = "=0.1.0-dev.6"`**, zero `[patch.crates-io]`):

- `Smart Open` (`src/modals/file_dialog.rs`): `FileUpload::native_drop` dropzone, path bar + `Up`/`Cancel`, directory browser, recent files, progress bar, and clearly labeled `SYNTHETIC` presets (`64 KiB`, `1 MiB`, `4 MiB`, `16 MiB`).
- Bounded `256 KiB` chunked BIN loader (max `64 MiB`), `kivi_defs` XDF/kivi-JSON validation (`src/xdf_import.rs`: duplicate `id`/`unique_id` tracking, OOB/invalid maps locked `read_only = true`), and `std::thread` `AsyncFileLoader` with cancellation and stale-job discard.
- Incremental diff & lazy checksums (`> 256 KiB`), precomputed `DefinitionIndex` (`src/search_index.rs`), virtualized Map Explorer (`EXPLORER_WINDOW_ROWS = 18`, fixed top `exp_pager`), and O(1) multi-document swap (`session` + `other_docs` + keyed `rom_strip`).
- Safe atomic Offline Save As (`save_shadow_as`: refuses source overwrite even with `overwrite = true`, rejects traversal/symlinks/dirs, sibling temp + `sync_all()` + `fs::rename`, zero ECU writes or auto-checksum repair).
- Verification: `39/39` `pilot-lutara` tests (`0` Clippy warnings), `9,505,488 B` stripped, `16 MiB` (`2,000` maps) single-cell edit **`22 us`** (`4,096 B` CoW), `query_us = 73 us`, `explorer_2k_layout_us = 1,786 us`, 14-scene `kiviTuner-Phase6B2-File-Workflow-Review.zip` (`--dump-file-review <new-dir>`).

## Phase 6B-1

Adds authoritative document-owned offline calibration editing on synthetic data using the restored published `lutara = "=0.1.0-dev.6"` pin:

- `DocumentSession` (`src/document.rs` + `src/document_parse.rs`): immutable `original` baseline, 4 KiB CoW `shadow` memory, separate read-only `donor_compare`, bounded `UndoHistory` (256 steps / 16 MiB), coalesced dirty ranges, live CRC32/mod256/SHA-256.
- Interactive Matrix editing (`Eng`/`RawDec`/`RawHex`/`Delta`/`PctDelta`, `+0.25`/`-0.25`, `Bilinear`, `Smooth 3x3`, inline editor bar, full-width validation banner), Scalar & 16-bit Flag bitmask editing, and endian-safe editable `HexView`.
- Live cross-view sync across Matrix, Scalar/Flag, Hex, Waveform, 3D Surface, Inspector, Explorer, ROM strip, Tab bar, Status bar, and BIN Diff (`Session Edits` vs `Donor Fixture`).
- Atomic revert (`cell`/`range`/`map`/`all` + undo-of-revert) and `ModalKind::UnsavedChanges` guard (`Keep Editing` / `Revert & Continue` / `Discard & Continue`).
- Generic Lutara `0.1.0-dev.6` dispatch fixes (`Ui::dispatch` return ID, `Key::{Undo, Redo}`, double-click grid edit) staged cleanly on upstream `kaivyy/lutara` branch `fix/phase6b1-grid-hex-dispatch` (`ccdb793`, later integrated into `0.1.0-dev.7`).
- Review captures: run `--dump-editing-review <new-dir>` to generate all `14` lossless editing scenes and `interaction-trace.txt`.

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
./scripts/check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.8
```

The dev.8 pin declares a minimum Rust version of 1.100.1. On hosts with an
older default toolchain, select a separately installed supported toolchain:

```sh
KIVI_PILOT_TOOLCHAIN=1.100.1 ./scripts/check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.8
```

Run pilot tests, a release benchmark, or capture all six views manually:

```sh
CARGO_TARGET_DIR="$TMPDIR/kivituner-lutara-target" RUSTFLAGS="-D warnings" \
  cargo +stable test --locked --offline -j1 --manifest-path pilot-lutara/Cargo.toml

CARGO_TARGET_DIR="$TMPDIR/kivituner-lutara-target" \
  cargo +stable run --release --locked --offline -j1 --manifest-path pilot-lutara/Cargo.toml -- --headless-bench

CARGO_TARGET_DIR="$TMPDIR/kivituner-lutara-target" \
  cargo +stable run --release --locked --offline -j1 --manifest-path pilot-lutara/Cargo.toml -- --dump-ppm "$TMPDIR/kivi-pilot-screens"
```

Run the live native X11 CPU desktop window under `xvfb-run` with trace telemetry:

```sh
CARGO_TARGET_DIR="$TMPDIR/kivituner-lutara-target" \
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

## Pre-`0.1.0-dev.8` Final Stability Qualification (`a782d42`, published `lutara = "=0.1.0-dev.7"`)

- **Source hygiene & modularity (`789e7e2`):** Split `document_ops.rs` (`389` LOC) from `document.rs` (`631` LOC) and `app/modal_actions.rs` from `app/actions.rs`. All `84` files under `pilot-lutara/src/` are strictly `< 1,000` LOC (max `989` LOC in `src/file_workflow.rs`), `0` `unsafe`, `0` em dashes.
- **Performance & memory (`7638178`):** Replaced `hash_worker` with a bounded 1-slot coalescing `Arc<(Mutex<WorkerSlot>, Condvar)>` worker (`cancel_doc`, `(doc_id, revision)` routing); removed `flat_cache` allocations from `document_ops`, `document::verify_original_integrity`, `hex_tools`, and `execute_save_as` (`flat_cache_b=0` through `64 MiB`); cached `DefinitionIndex` categories and `Rc<Vec<ExplorerRow>>` (`10k` scroll P95 recovered from `3,832 us` to **`2,055 us`** `[1,464, 2,130]`).
- **Release binary & runtime (`a782d42`):** Remapped stripped release binary **`14,949,416 B`** (`-58,488 B` vs Closure `15,007,904 B`), `SHA-256 b9d659abd8fe09797d32a73b8eda6cadbadd76dbf3789204356f2097e523f24e`, `5` `ldd` libs, `ZERO_PRIVATE_PATHS_IN_BINARY`. `30s` live Xvfb idle (`1280x800`): `cpu_s=0.0400 -> 0.0400` (`delta=0.0000`), `VmRSS=24,144 KiB` (`delta=0`), `Pss=19,353 KiB`, `2` threads, `self_redraws=0`, `WM_DELETE_WINDOW` & `Escape` exit `0`.
- **Tests & candidate compatibility:** `pilot-lutara` `75/75` tests PASS (`0` Clippy `-D warnings` issues); `check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.7` PASS; isolated `fix/kivi-scanner-portable-tests` (`50b264e`) 9-crate audit `202` suites / `1,395` passed / `0` failed / `9` ignored; zero-patch disposable candidate against Lutara `8937580` passed `75/75`, release build, `WM_DELETE_WINDOW`, `Escape`, `5/5 xdotool windowclose`, and `8s windowclose` (all exit `0`).
- **Review package:** `Lutara-kiviTuner-Pre-dev8-Final-Qualification-Review.zip` (`5,865,923 B`, `SHA-256 073b72aafd50409728faf91919240c8575bedf1f028c895447a62fa56fb4c025`, `43` entries, `30/31` identical PNGs + `1/31` honest amber offline updater scene `31-updater-manifest-verified-dark.png`).

## `0.1.0-dev.8` Local Release Preflight (`087b368`, published `lutara = "=0.1.0-dev.7"`)

- **Resource recovery & hash worker (`087b368`):** Closing the last open large ROM drops `MemoryMap` buffers immediately (`live_doc_bytes_after=65,536 B`, `hex_source_bytes_after=65,536 B`), `close_other_docs_immediate` cancels closed doc jobs, `poll_hash_worker` reschedules coalesced multi-doc dirty edits, and `telemetry_canvas.rs` caches `build_trend_history` via `OnceLock`.
- **Verification:** `check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.7` **PASS**, **`77/77`** pilot tests (`0` Clippy warnings, `84` files, max `989` LOC, `0` unsafe), remapped stripped binary **`14,959,392 B` (`14.27 MiB`)** (`SHA-256 1f79c3d3af55360680335022aabc2daa9901ede0080ab0ee6a5637794e6abfd9`, `5` `ldd` libs, `ZERO_PRIVATE_PATHS_IN_BINARY`, `gitleaks` clean), **`SAME=31 CHANGED=0`** visual diff vs Closure ZIP, `5x 16 MiB` (`0 KiB` intra-run drift) & `3x 64 MiB` churn flat peaks, `64m` RSS `97,084 KiB`, `10k` Explorer scroll P95 `1,477 us`, `n=50` `telemetry_sim_render_20hz` P95 `18,782 us` (`37.6%` of `50 ms` budget) / `poll_only=0 us`, refreshed RustSec DB `bc59f0e1` (`0` vulns / `1` allowed unmaintained), and zero-patch candidate against Lutara `f61c5ea` (`77/77` + `dev8_fb123_consumer_behavior` `3/3` + release build + Xvfb `WM_DELETE`/`Escape`/`5x`/`8s` `windowclose` exit `0`).
