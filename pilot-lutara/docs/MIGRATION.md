# kiviTuner Lutara UI Migration Guide (`migration/lutara`)

Independent downstream consumer pilot for **Phase 6A/6B** connecting kiviTuner's real Rust crates (`kivi-core`, `kivi-defs`, `kivi-checksum`, `kivi-telemetry`) directly to Lutara (`kaivyy/lutara`) inside an isolated sub-workspace (`pilot-lutara/`) on branch `migration/lutara`.

- **Lutara Dependency (`pilot-lutara/Cargo.toml`):** Strictly pinned to published **`crates.io` `lutara = "=0.1.0-dev.10"`** (zero `[patch.crates-io]`, zero new Lutara Git/path overrides).
- **Maintenance baseline** is `beac677` (published dev.9 with the menu-height lint fix). For rollback, use that checkpoint in a separate clean checkout and follow the [platform checks](PLATFORM_BUILD_GUIDE.md). Earlier measurements retain their original pins.
- **Cargo Features (`pilot-lutara/Cargo.toml`):** `features = ["desktop-cpu", "visualization"]` (minimal profile with `desktop-cpu` software X11/Wayland presenter and `visualization` charts/CPU canvas; zero GPU crates, zero Node.js/JS/CSS/WebView)
- **Root Workspace Isolation:** Parent `Cargo.toml` excludes `pilot-lutara`; parent `Cargo.lock` and `.gitignore` have **0 modifications** (`pilot-lutara/Cargo.lock` independently locks `267` packages after Phase 6B-5 offline domain crate integration and optional `kivi-flashing` / `minisign-verify` metadata).
- **kiviTuner Production Branch (`main`):** Untouched; J2534/serial/flashing/ECU hardware write paths remain intentionally excluded and actively blocked in runtime dispatch.

## Security dependency promotion to dev.10

Use the [published security preview](https://github.com/kaivyy/lutara/releases/tag/v0.1.0-dev.10). Check the pilot lock separately with `cargo audit -f pilot-lutara/Cargo.lock`. No zbus dependency is active in this profile. If adding Linux accessibility later, check the [application lock guidance](https://github.com/kaivyy/lutara/blob/v0.1.0-dev.10/SECURITY.md) before accepting the graph.

## Historical `crates.io` `=0.1.0-dev.8` Promotion & `FB-1`/`FB-2`/`FB-3` Adoption

Promotes `pilot-lutara/` on `migration/lutara` from `=0.1.0-dev.7` to official published **`crates.io` `lutara = "=0.1.0-dev.8"`** (upstream release `main` @ `7e822d4ec21615aca67c18725d04334eb9525b82`, annotated tag `v0.1.0-dev.8` `fbd6078f992c1ca11ebcb9b101e9cfd49a8bedc0`, OIDC run `51940970013`). Only the `6` active `lutara*` crates updated in `pilot-lutara/Cargo.lock` (`257` packages, byte-exact checksums, zero `[patch.crates-io]`, zero hardware/network crates, `0` unsafe).

- **Adopted APIs:** `FB-1` (`.font_family("JetBrains Mono")` in `matrix.rs` and `hex_tools.rs`), `FB-2` (persisted `window_positions`, `run_cpu_windows_with_placement`, `ui.window_position()` in `workspace_persist.rs`, `app/mod.rs`, `app/file_actions.rs`, `windows.rs`), and `FB-3` (`build_app_shortcuts()`, `handle_command_shortcut`, `ui.take_command_shortcut()` in `windows.rs`, `app/parity_actions.rs`, `app/edit_actions.rs`). Regression test `fb1_fb2_fb3_published_dev8_adoption_in_pilot_app` added in `workspace_tests.rs`.
- **Verification:** `check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.8` **PASS** (`78/78` pilot tests + `54/54` core domain tests, `source=crates.io`, `root_cargo_lock=untouched`), Clippy `--all-targets -- -D warnings` `0` warnings, `84` `.rs` files all `< 1,000` LOC (max `989` in `file_workflow.rs`).
- **Remapped stripped binary & 3-run medians:** **`15,014,680 B` (`14.32 MiB`)** (`SHA-256 aa560aee307c4d4f0e1663a527fb7434b98aed01b014c7adc9bf813803ff9c5a`, `5` `ldd` libs, `ZERO_PRIVATE_PATHS_IN_BINARY`, `gitleaks` clean), `first_frame_us=14,328`, `inc_tab_us=6,873`, `vm_rss_kib=16,892`, `pss_kib=14,773`, `doc_switch_us=13`, `open_close_10x_rss_delta_kib=0`, `64m` `rss_kib=97,304` / `edit_us=23` / `undo_us=2` / `redo_us=1` / `cow_bytes=4,096` / `flat_cache_b=0` / `save_as_us=28,525`, `10k` Explorer `layout_us=1,744` / `mounted_rows=19` / `scroll_p95_us=1,463`, `64m` hash concurrency `edit_us=17` / `full_hash_ms=632` / `ui_event_during_hash_us=2,788`, `live_doc_bytes_after=65,536 B`, `pilot_churn_16m_5x` flat (`0 KiB` intra-run drift), `pilot_churn_64m_3x` flat after initial cycle, `telemetry_sim_poll_only=0 us`, `telemetry_sim_render_20hz` P95 `20,721 us`.
- **Visual diff & live Xvfb lifecycle:** `SAME=7 CHANGED=24` vs Pre-`dev.8` ZIP (verified `JetBrains Mono` shift inside `DataGrid`/`HexView` across `01`, `02`, `05`, `08`, `10`, `30`); `WM_DELETE` exit `0`, `Escape` exit `0`, `5/5 xdotool windowclose` exits `[0, 0, 0, 0, 0]`, `8s windowclose` exit `0` (`released=True`).
- **Rollback anchor:** Previous `=0.1.0-dev.7` pin remains at `7ac02557e4d75808e323d3688045367ed0caa476` (and production Tauri `main` untouched at `f255118`).
- **Local final reports (gitignored):** [dev8-final-release-qualification.md](reports/dev8-final-release-qualification.md) and [dev8-release-task-record.md](reports/dev8-release-task-record.md).

## Native Windows 11 Session `0` Qualification (`=0.1.0-dev.8`, GNU + MSVC)

Qualified both the portable MinGW-w64 GNU `.exe` (`12,169,368 B`) and a freshly built native Windows 11 MSVC `.exe` (`14,865,920 B`, `SHA-256 3db843593a6e1d718a65f48752121a27ff19696ebfea4fca1a0ba922144baaa8`, `rustc 1.100.1`, `MSVC 14.44.35207`, `rc.exe 10.0.26100.0`, `KIVI_REQUIRE_WIN_RES=1`, `0` private paths) on physical Windows 11 hardware (`Intel Core i3-8100T` / `Intel UHD Graphics 630`, `12 GiB` RAM, official `crates.io` `lutara = "=0.1.0-dev.8"`, zero `[patch.crates-io]`):

- **Tests:** Fixed 1 Windows path-separator assertion in `src/workspace_persist.rs:418`; `85/85` default pilot tests PASS (`25.72s`) and `534/534` unit + integration tests PASS across `kivi-checksum`, `kivi-core`, `kivi-defs`, and `kivi-telemetry` (includes `54/54` `--lib`). Optional `hardware-backend`/`hardware-sim-backend` tests skipped on Windows due to transient DNS failure for uncached `winreg 0.56.0`/`serialport 4.10.1` (`89/89` verified on Linux).
- **3-trial `--headless-bench` medians (`GPU = 0 B`):** MSVC `first_frame_us=14,871` / `inc_tab_us=6,948` / `64m save_as=90,302` / `10k scroll_p95=1,966` / `telemetry_20hz p95=20,159`; GNU `19,377` / `7,613` / `263,351` / `2,622` / `37,372`.
- **Session `0` `--trace` (6s bounded idle):** MSVC `WorkingSetPrivate=3.99 MiB`, GNU `4.01 MiB`, `GPU=0 B`, `self_redraws=1`.
- **Pixel parity:** Native Windows 11 MSVC vs GNU `12/12` `max_rgb_delta=0`; GNU vs Wine 10.0 `4/4` `max_rgb_delta=0`.
- **Honest interactive boundary & Tauri footprint:** Installed production Tauri `v0.1.15` (`27,146,240 B`, `32` DLLs + external `WebView2 159.0.4402.78`) was audited read-only and remains intact. Interactive Console Session `1+` GUI qualification was initially **`BLOCKED`** during Session `0` (`SID_MATCH=False`, zero-impersonation rules) and was subsequently completed for `desktop-cpu` in `722e987` (see `Native Windows 11 Console Session 1 Live GUI Qualification` below); Windows DX12 `desktop-gpu` / `EXP-6` remains open.
- **Windows storage hygiene:** Reclaimed stale target dirs (`18.98 -> 4.27 GiB / 20.00 GiB`, peak `8.00 GiB`), `0` stray processes/tasks.
- **Local reports (gitignored):** [windows-native-qualification.md](reports/windows-native-qualification.md) and [windows-native-task-record.md](reports/windows-native-task-record.md).

## Final Native Architecture Audit, Hardware Backend & Test Kit (`383fa73`..`e94242e`)

Local-only milestone inside `pilot-lutara/` on top of `7c7a4e3` (no `git push`, no `main` merge, no `dev.9` bump, zero edits outside `pilot-lutara/`):

- **`383fa73` (Audit, Routing, Caching, Live Views):** `dispatch_shortcuts_first` in `windows.rs` (drains `take_command_shortcut` before `activate_no_rebuild` so unfocused `Ctrl+K` never triggers close), modal guard allowing only `Escape`, unshadowed Workbench/Explorer/Inspector actions, `RefCell` zero-copy `CachedBinDiff`/`MultiRomMatrixDiff` caches, live `rom_layout_card`, live simulator tick overlay + offline bounded CSV datalogger in `modals/telemetry.rs`, `file_save.rs` split, SGO/ODX delegation, dead-code removal, and `UnsafeBootBlock` overlap fix.
- **`495d415` (Feature-Gated `kivi-flashing` & Phase 6B-6C Sim UI):** Added optional `hardware-backend` (`kivi-flashing` `default-features = false`) and `hardware-sim-backend` (`kivi-flashing/test-doubles`) features, `src/hw_backend.rs`, and `src/hw_workflow.rs` (Hardware Verification Matrix, 6-item checklist, 2-step dry-run arm/confirm/cancel, progress/cleanup/journal badges, recent redacted activity log). Verified default tree has zero `kivi-flashing`/`serialport`/`winreg`/`libloading 0.9`/`tokio`/`reqwest`.
- **`e94242e` (Ed25519 Minisign Updater & Cross-Platform Config):** Added `minisign-verify = "0.3.0"` real Ed25519 Minisign verification (synthetic `TEST-ONLY` public key; live downloads disabled) in `src/updater_model.rs` / `src/modals/updater.rs`, plus OS config dir resolution, `sync_all()` atomic saves, and read-only legacy JSON preference import in `src/workspace_persist.rs`.
- **Linux x64 binary (`e94242e`):** `15,218,296 B` stripped (`SHA-256 b177034fc2ae5ffee53d0823044ee3f20132fc47587d5aaa764583ba8391af90`, `5` `ldd` libs, `0` private paths, `gitleaks` clean, `hardware-sim-backend` delta `+43,352 B`). 3-run medians: `first_frame_us=14,163`, `inc_tab_us=6,454`, `vm_rss_kib=16,812`, `pss_kib=14,813`, `64m` `rss_kib=97,484` / `edit_us=21` / `undo_us=2` / `redo_us=2` / `cow_bytes=4,096` / `flat_cache_b=0`, `10k` Explorer `mounted_rows=19` / `scroll_p95_us=1,523`, `telemetry_sim_poll_only=0 us`, `telemetry_sim_render_20hz` P95 `21,336 us`. Live Xvfb: `WM_DELETE_WINDOW`, `ESCAPE_THEN_CLOSE`, `5/5 windowclose`, `8s windowclose` all `rc=0`.
- **Windows x64 & macOS:** `cargo +stable check --target x86_64-pc-windows-gnu` PASS (`54.19s`); release link blocked by missing `x86_64-w64-mingw32-dlltool` (`windows-sys v0.61.2`). macOS blocked by `dispatch 0.2.0` license notice (`lutara-platform 0.1.0-dev.8` `compile_error!`).
- **Owner Test Kit:** `kiviTuner-Native-Final-Migration-Test-Kit.zip` (`6,110,072 B`, `19` entries, `SHA-256 4cc2b7dacff075ca48b178a9d03a4d424a297653c0369ef6d903e5aaba961b7a`, `sha256sum -c` OK, `0` private paths, `0` em dashes, `gitleaks` clean). See [HARDWARE_BACKEND_ARCHITECTURE.md](HARDWARE_BACKEND_ARCHITECTURE.md) and [PLATFORM_BUILD_GUIDE.md](PLATFORM_BUILD_GUIDE.md).

## Full Native Migration Closure (`=0.1.0-dev.7`, Code Commit `9224d24`)

Closes visual, accessibility, memory, updater, interaction, and portable-test findings from the Full Native Migration milestone while keeping `lutara = "=0.1.0-dev.7"` strictly pinned to `crates.io` (zero `[patch.crates-io]`, `257` locked packages, `0` unsafe, `0` forbidden hardware/network crates).

- **Local commits on `migration/lutara`:** `12431f1` (visual, WCAG AA, nonplanar `12x16` VE dome, `rom_vec` drop, `Save As & Continue`, offline updater validator, `hw_sim` labels, 31-scene harness), `4741852` (`TEST_FIXTURE_REQUIREMENTS.md` & `PACKAGING_AND_ROLLBACK.md`), `9224d24` (compact matrix `axis_width=72`/legend reserve, scanner empty text, compact hex footer, non-overlapping 3D corner ticks, Split Wave offset clearance, trace `revert_map`).
- **Isolated domain branch (unmerged):** `fix/kivi-scanner-portable-tests` @ `50b264e01e52f2404a07451e13434293baf6cadd` (`#[ignore]` on 3 external-corpus tests, `local-research-ablation` feature gate; 9-crate portable tests **`1,395 passed; 0 failed; 9 ignored`**).
- **Local Lutara candidate (`dev` @ `7f4c13f73fa851307fb1b39a64851f771ef76fd6`, docs `9321221`, NOT pushed, NOT bumped to `0.1.0-dev.8`):** `FB-1`, `FB-2`, and `FB-3` all `CANDIDATE-QUALIFIED` (zero-patch `pilot-lutara` `72/72` + release build + `fb-check` `FB1_FB2_FB3_CONSUMER_PASS`).
- **Footprint & 3-run release medians (`9224d24`, remapped):** `19,307,880 B` raw / **`15,007,904 B` (`14.31 MiB`) stripped** (`SHA-256 eaddd507df5f84afd22b41f9a6cb0b450510b179045a8fbfe7a7533320445850`), `5` `ldd` libs, `ZERO_PRIVATE_PATHS_IN_BINARY`, `vm_rss_kib=16,824` (`[16732, 16908]`), `pss_kib=14,686` (`[14636, 14756]`), `64m` `flat_cache_b=0` / `rss_kib=97,532 KiB` (`95.2 MiB`), `edit_us=20`, `undo_us=2`, `redo_us=1`, `cow_bytes=4096`, `10k` Explorer `mounted_rows=19`, `open_close_10x_rss_delta_kib=0`, live Xvfb `1280x800` `redraws=1` / `0` idle redraws (`8s`) / `24,072 kB` RSS / `19,409 kB` PSS.
- **Close caveat (honest):** `xdotool windowclose` on Xvfb reproduces upstream `winit 0.30.13` X11 panic (`x11/window.rs:1248`, `GetGeometry` `BadDrawable`, `error_code: 9`, `APP_EXIT=101`) after drawable destruction.
- **Review package:** `kiviTuner-Full-Native-Migration-Closure-Review.zip` (`9,572,501 B` / `9.13 MiB`, SHA-256 `ebde4a0afda60e6e46de393aedca6f5310a83df8430257487dda468ceeb27ade`, `48` hashed files + `SHA256SUMS.txt` `ALL OK`, `gitleaks` `0` leaks, `12/12` `actual-interaction-trace.txt` PASS).
- **Local reports (gitignored):** [full-native-migration-closure-qualification.md](reports/full-native-migration-closure-qualification.md) and [full-native-migration-closure-task-record.md](reports/full-native-migration-closure-task-record.md).

## Historical Full Native Migration Qualification (`=0.1.0-dev.7`, Local Checkpoint `369151e`)

Advances `pilot-lutara/` (`migration/lutara`, NOT pushed) toward complete offline functional parity with production Tauri v0.1.16 (`main` @ `f255118`) while keeping `lutara = "=0.1.0-dev.7"` strictly pinned to `crates.io` (zero `[patch.crates-io]`, `257` locked packages, `0` unsafe, `0` forbidden hardware/network crates).

- **Closed offline parity:** `.hex`/`.srec`, `.xml`/`.ini`/`.csv`, `.xdf`/`.json` export, `kivi-project` `base_address`/savepoints/annotations, OEM checksum registry (`66` engines) + two-step arm/confirm shadow repair, editable Map Properties/`+ New Map`/monotonic Axis editing, TSV clipboard, live offline `VeAutoTuneEngine`, Preferences/Toasts/Shortcuts, and **Phase 6B-6A** simulated hardware/diagnostic firewall/redacted flight recorder (`hw_sim.rs`, [HARDWARE_SIM_ARCHITECTURE.md](HARDWARE_SIM_ARCHITECTURE.md), [PACKAGING_AND_ROLLBACK.md](PACKAGING_AND_ROLLBACK.md)).
- **Verified checks:** `check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.7` PASS, **`64/64`** pilot tests (`0` Clippy warnings), **`1,395 passed; 3 failed; 6 ignored`** across all 9 linked domain crates (`3` in `kivi-scanner` `confirmed_pairs_recall_test` missing uncommitted `PAIRING_INDEX.md`; `6` require local `ECU_MASTER_DB`; `0` doc-tests), uncommitted 10-variant `DType` forward-compat PASS.
- **Stage I local Lutara candidate (`dev` @ `a7472ce`, NOT pushed, NOT bumped to `dev.8`):** `FB-1` moved `font_family` onto `DataGrid`/`HexView` builders after candidate qual caught `E0063` on a `0.1.0-dev.7` `HexStyle` literal, keeping `GridStyle`/`HexStyle` 100% compatible, plus `Overlay::{hide_chevron, min_width}` and `FB-2` `Ui::window_position` / `WindowPlacement` / `run_cpu_windows_with_placement`; isolated candidate qual passed **`64/64`** with zero patches to `pilot-lutara`.
- **Footprint & 3-run release medians:** `19,146,960 B` raw / **`14,878,848 B` (`14.19 MiB`) stripped**, `5` `ldd` libs, `0` leaked path strings, `vm_rss_kib=17,368`, `pss_kib=15,347`, `undo_us=8` (`64k`) / `2` (`16m..64m`), `10k` Explorer `layout_us=3,073` / `mounted_rows=19`, `open_close_10x_rss_delta_kib=0`, live Xvfb `1280x800` `redraws=1` / `0` idle redraws / `24,684 kB` RSS / `19,852 kB` PSS.
- **Review package:** `kiviTuner-Full-Native-Migration-Review.zip` (`7,905,783 B` / `7.54 MiB`, SHA-256 `71ef31c3c4d8c3865db6e60023fd8db828addfd2c347e8cbb720fe5e4f890e76`, 29 lossless PNGs + 3 contact sheets + `SHA256SUMS.txt` `36/36 OK`). Visual inspection fixed path sanitization in `07`, checksum clipping in `16`, and `J2534 (Locked)` button fit in `25` (`369151e`).
- **Security & privacy:** Offline `advisory-db` (`2026-12-22`), `cargo-audit` `0` vulns (`pilot-lutara`: `1` `unmaintained` warning `ttf-parser`; `lutara`: `4` tracked `SEC-11`), `cargo-deny` `licenses ok, sources ok`, `gitleaks` `0` leaks.
- **Local reports (gitignored):** [full-native-migration-qualification.md](reports/full-native-migration-qualification.md) and [full-native-migration-task-record.md](reports/full-native-migration-task-record.md).
- **Open gates:** Physical transports (`6B-6B`), live ECU writes/flashing (`6B-6C`), encrypted `.frf` decryption, physical Linux/Windows/macOS desktop & input qualification, and owner visual acceptance.

## Phase 6B-5: Offline Domain Parity (`=0.1.0-dev.7`)

Promotes `pilot-lutara` to published **`crates.io` `lutara = "=0.1.0-dev.7"`** (`abcf198`), adopts native `ui.take_shortcut()` (`Key::Undo`/`Key::Redo`) and `ui.take_gesture()` (`TouchGesture::Pinch`), and links the 5 offline domain crates (`kivi-project`, `kivi-diff`, `kivi-scanner`, `kivi-formats`, `kivi-physics`; `245 -> 257` lock packages, zero `kivi-flashing`/`kivi-protocol`/`kivi-j2534-bridge`/`reqwest`, zero `tokio` in active native graph).

- Architecture & verification: [DOMAIN_PARITY_6B5.md](DOMAIN_PARITY_6B5.md)
- Local qualification report (gitignored): [phase-6b-5-offline-domain-parity.md](reports/phase-6b-5-offline-domain-parity.md)
- Local task record (gitignored): [phase-6b-5-task-record.md](reports/phase-6b-5-task-record.md)
- New focused modules (all `.rs` files strictly `< 1,000` LOC, max `document.rs` `985`, `#![forbid(unsafe_code)]`): `formats_import.rs`, `project_bundle.rs`, `domain_diff.rs`, `scanner_engine.rs`, `checksum_engine.rs`, `app/domain_actions.rs`, plus `kivi-physics` in `app/toolkit_math.rs` and `6` comprehensive tests in `domain_parity_tests.rs`.
- Verified: `check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.7` **PASS**, `53/53` pilot tests, `54/54` core domain tests, `0` Clippy warnings (`-D warnings`), 5 newly linked upstream crates test run exited `0` (`0` failed, `0` ignored, `0` doc-test failures; tailed output confirmed `65/65` across final `7` `kivi-scanner` targets).
- Binary & runtime (3-run medians): `17,565,704 B` raw / **`13,522,864 B` (`12.90 MiB`) stripped** (`+3.71 MiB` vs 6B-4 `9.19 MiB`, `1.90x` smaller than Tauri `24.45 MiB`), **`5` `ldd` libs**, `first_frame_us=13,863`, `vm_rss_kib=16,484`, `pss_kib=14,467`, `undo_us=8` (`64k`) / `1-2` (`16m/64m`), `open_close_10x_rss_delta_kib=0`, live Xvfb `1280x800` `redraws=1`, `0` idle redraws, `non_black_ratio=0.999885`.

## Phase 6B-1: Native Calibration Editing & State Management

Implements authoritative document-owned offline synthetic editing (`DocumentSession` in `src/document.rs` + `src/document_parse.rs`) while restoring the strict published **`crates.io` `lutara = "=0.1.0-dev.6"`** registry pin (`3f1cf3c`).

- Architecture reference: [EDITING_ARCHITECTURE.md](EDITING_ARCHITECTURE.md)
- Local qualification report (gitignored): [phase-6b-1-calibration-editing-qualification.md](reports/phase-6b-1-calibration-editing-qualification.md)
- Local task record (gitignored): [phase-6b-1-task-record.md](reports/phase-6b-1-task-record.md)
- Commits on `migration/lutara`: `3f1cf3c` (dev.6 pin restore), `75a2a55` (`DocumentSession`), `534a45e` (editing actions & unsaved guard), `08c8972` (cross-view editing UI), `6fcd246` (`edit_tests.rs`, `pilot_editing_bench`, review dumper, visual polish).
- Isolated upstream Lutara fix branch (now shipped in `0.1.0-dev.7`): `kaivyy/lutara` `fix/phase6b1-grid-hex-dispatch` (`ccdb793`) adding `Key::{Undo, Redo}`, `Ui::dispatch` returning `Some(id)` on `DataGrid`/`HexView` events, 400 ms double-click inline grid edit, and `Ctrl+Z`/`Ctrl+Shift+Z`/`Ctrl+Y` mapping (`130/130` `lutara-ui`, `20/20` `lutara-core`, `10/10` `lutara-platform` tests).
- Verified 3-run release medians (`--headless-bench`, `8,387,440 B` stripped binary, `11,229,104 B` raw): `first_frame_us=13,900`, `inc_tab_us=6,432`, `vm_rss_kib=15,076`, `vm_hwm_kib=16,364`, `pss_kib=13,063`, `single_edit_us=678`, `repeated_100_edits_median_us=666`, `repeated_100_edits_p95_us=680`, `undo_us=629`, `redo_us=666`, `revert_map_us=668`, `revert_all_us=624`, `cow_shadow_bytes=4,096`, `cross_view_sync_us=27,897`, `undo_256_rss_delta_kib=0`.
- Review package: `kiviTuner-Phase6B1-Editing-Review.zip` (`4,341,418 B`, SHA-256 `4432471598feffb90458305f44dcd3cc87ab04b51363bd37e9a0b15c6201dd4d`, 14 lossless PNGs + 3 contact sheets + `INDEX.md` + `interaction-trace.txt` + `SHA256SUMS.txt`, untracked).
- Live Xvfb trace (`1280x800`, `1.0x`): `cpu_presenter allocs=1 buf_bytes=4096000 rendered=true mode=Full dirty_rects=1 replayed=576/576 render_us=3548 convert_us=3733 present_us=8`.
- **Safety boundary:** Original synthetic ROM remains strictly immutable (`SHA-256 b359edbde3c6818309abdfc1cea6a4102d2040e589394ff024aa4382852e21a2`, `CRC32 0xc84a44f6`). Hardware writes, flashing, and production disk writes remain disabled and rejected at runtime (`EditError::HardwareWriteForbidden`).

## Phase 6B-0C: Full Application UI Audit, Visual Fidelity & Design Excellence

Expands `pilot-lutara/` to complete read-only native UI coverage matching the forensic React `v0.1.16` audit ([UI_AUDIT_INVENTORY.md](UI_AUDIT_INVENTORY.md)) and live Chromium geometry ([VISUAL_SPEC.md](VISUAL_SPEC.md)), keeping `lutara = "=0.1.0-dev.6"` unchanged on `crates.io`.

- [Phase 6B-0C qualification (Indonesian)](reports/phase-6b-0c-full-ui-audit-qualification.md)
- [Phase 6B-0C task record](reports/phase-6b-0c-task-record.md)
- Isolated generic Lutara ergonomics branch (not merged/published): `feat/phase6b0c-ui-ergonomics` (`ae32c27`) adding `HexStyle::font_family`, `GridStyle::font_family`, `Overlay::hide_chevron`, and `Overlay::min_width` (`110/110` `lutara-ui` tests pass).
- Verified release 3-run medians (interactive 3D Surface drag orbit/pan/wheel/pick + calibration cage/Lambertian shading/HUD popovers, horizontal `Split 3D` & vertical `Split Wave` draggable handles, framed `2D Table`/`Waveform`, extracted `Scalar/Flag`, `Memory Map` swatches, Tauri border parity, **12/12** `ToolWindowKind` / `17` modals, bundled `Google Sans` + `JetBrains Mono` OFL-1.1 fonts): `8,080,696 B` stripped, `15,160 KiB` `VmRSS`, `16,560 KiB` `VmHWM`, `12,981 KiB` `Pss`, `13,828 us` first frame, `5,888 us` `inc_tab_us`, `0` idle redraws on Xvfb `1.0x` and `1.25x` (`18/18` pilot tests, `54/54` domain tests, `43` `.rs` modules all `< 1,000` LOC, `40` icons, `44` PNG captures).
- Review package: `kiviTuner-Lutara-Phase6B0C-Full-UI-Review.zip` (`16,540,342 B`, SHA-256 `8c79674adbe158c82c042fd48fa81f96ca88bd5f4b5436410cde6f32899a0f91`, `85` files incl. `sheet-01` 5 rows with Split 3D/Wave parity & `sheet-02` 12 tiles with `43`/`44`, untracked).
- Frameless OS-adaptive window chrome (Lutara Batch 1 local patch `5c322f5`, pre-`0.1.0-dev.7`): `WindowDecorations::Custom(WindowChrome::new(32).resize_border(6).controls_side(...))`, `WindowControlsStyle::{LeftTrafficLights, RightWindowsIcons}` (macOS/Linux top-left Tahoe traffic lights, Windows top-right vector icons), `WindowState` focus/maximize sync, extracted `src/shell/window_controls.rs`, and pixel-aligned `menu_anchor` flyout offsets. All **17/17** modals now use unified OS-adaptive corner controls (`modal_controls`, zero redundant text `Close` buttons) with in-app maximize toggle, and all **12/12** `ToolWindowKind` windows (`ids 2..=13`) are registered as lazy frameless OS `CpuWindow`s via `src/windows.rs` (opened from header `Pop Out`; `20/20` pilot tests, `54/54` domain tests, `0` Clippy warnings, Xvfb `redraws=1` / `0` idle redraws).
- Pending owner visual acceptance before Phase 6B-1.

## Phase 6B-0B: Visual Parity Closure & Professional Workspace Polish

The native pilot supports three synthetic document states, compact icon
navigation, document-scoped tabs, and a contextual Inspector. The workbench
routes the matrix, stock Hex viewer, binary waveform, and offline replay
to separate views. Calibration remains read-only.

- [Phase 6B-0B qualification](reports/phase-6b-0b-visual-parity-qualification.md)
- [Phase 6B-0B task record](reports/phase-6b-0b-task-record.md)
- [Design system](DESIGN.md) and [visual parity inventory](PARITY.md)

Run the compatibility gate from the repository root with the installed
published minimum Rust version. Keep the manifest and both lockfiles
pinned. Reproduce the 6B-0 rollback anchor at
`461db68fff218dfea2df45dbe61e79a8e7eb79a5` in a separate checkout or
revert this checkpoint's commits on the migration branch.

```sh
KIVI_PILOT_TOOLCHAIN=1.100.1 ./scripts/check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.6
```

Owner visual review and the matched Tauri desktop gate remain open.
Phase 6B-1 editing follows those applicable gates.

## Phase 6B-0: Native UI Parity & Design System

The native checkpoint adds a responsive shell around the existing six
read-only views. `app.rs` owns routing and restorable view state, `shell.rs`
composes the chrome and workspace, `views.rs` paints the active view,
`theme.rs` translates kiviTuner tokens, and `fixture.rs` retains direct
typed domain calls. `qualify.rs` and `tests.rs` hold the diagnostic and test paths.
Application logic stays independent of the framework.

- [Native design system](DESIGN.md)
- [Component and interaction parity inventory](PARITY.md)
- [Qualification](reports/phase-6b-0-ui-parity-qualification.md)
- [Task record](reports/phase-6b-0-task-record.md)

The measurements and source counts below are retained as the pre-6B-0 baseline.

## Historical Architecture & Slice Coverage (Phase 6A / 6B Read-Only)

`pilot-lutara/src/` comprises **`1,479` Rust LOC** across three files (`fixture.rs`: `571`, `main.rs`: `420`, `views.rs`: `488`), calling kiviTuner domain crates directly with zero JSON IPC serialization:

1. **Application Shell (`Tabs` / `TabStyle::Segmented` + Theme Toggle):** Six navigable slices (`overview`, `config`, `maps`, `hex`, `telemetry`, `safety`), read-only status badge (`READ-ONLY · NO ECU WRITE`), and live light/dark `Theme`/`Palette` toggle (`Carbon Dark` / `Lab Light`).
2. **Overview (`StatCard`):** Deterministic synthetic `64 KiB` ROM fixture (`MemoryMap`), SHA-256 prefix (`b359edbde3c68183...`), CRC32 (`0xc84a44f6`), `119` modified bytes, `4` map defs / `272` cells, and `108` telemetry replay hits.
3. **Config & Defs (`SettingsGroup` / `KeyValue`):** Keyed read-only metadata view of `kivi_defs::MapDef` tables, bounds, and scaling rules.
4. **Calibration Maps (`DataGrid` + `PilotMapGridSource`):** Pull-based table adapter over `MemoryMap::read_value` and `kivi_defs::evaluate_scaling`, paired with tested `1,024`-row pagination.
5. **Hex Inspector (`HexView` `editable = false` + `PilotRomHexSource`):** Pull-based aligned hex/ASCII viewer reading bounded slices from `MemoryMap` with `HexHighlight::Modified` change markers and verified rejection of edit mutations while read-only, plus tested `1 MiB` synthetic ROM bounded slice reads.
6. **Telemetry Replay & Safety Scope (`LineChart` + `HeatmapChart`):** Replays `LiveEmulator::ecu_read_byte` and `get_afterglow_intensity` deterministically and documents strict isolation boundaries.

### Pilot CLI & Verification Flags

- `--headless-bench`: runs deterministic headless render, memory (`VmRSS` / `VmHWM` / `Pss`), tab-switch, and primed `RedrawMode::Unchanged` no-op timings across all 6 views.
- `--dump-ppm <dir>`: renders and writes all 6 real views (`01-overview.ppm` through `06-safety.ppm`) as lossless PPM files for visual review packaging.
- `--trace`: launches the native X11 CPU desktop window (verified under `xvfb-run`) and logs frame timing, redraw mode, and resource cleanup.

## Verification & Compatibility Gate

Run the automated qualification script (uses `-j1`, `--locked --offline`, and isolated `$TMPDIR/kivituner-lutara-target` by default):

```sh
./scripts/check-lutara-pilot.sh --expect-lutara-rev 099dd360f09e4bf3f8942f82e8ec08ef4436b6e7
```

Post-publication registry verification (verified **PASS** after `0.1.0-dev.6` went live on `crates.io` via OIDC run `51139142659`):

```sh
./scripts/check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.6
```

Verified result on published `crates.io` `0.1.0-dev.6`:
- `[check-lutara-pilot] PASS (lutara_version=0.1.0-dev.6, source=crates.io, root_cargo_lock=untouched)`
- All `6` `lutara*` packages resolved from `registry+https://github.com/rust-lang/crates.io-index` at `0.1.0-dev.6` (zero mixed Git/version entries).
- Single-run headless check (`1200x760`, CPU): `VmRSS = 13,060 KiB`, `VmHWM = 13,060 KiB`, `Pss = 10,964 KiB`, `inc_tab_us = 1,714 us` (`mode=Full`), primed `RedrawMode::Unchanged` `inc_noop_us`: `overview` `99 us`, `config` `103 us`, `maps` `207 us`, `hex` `208 us`, `telemetry` `106 us`, `safety` `75 us`.
- Domain unit tests: `54/54` PASS (`18` `kivi-core`, `20` `kivi-defs`, `12` `kivi-checksum`, `4` `kivi-telemetry`).

### Paired Compatibility Comparison (LKG vs Hardened Candidate)

| Metric | Prior LKG (`660aba9` / Lutara `ecacdc3`) | Hardened Candidate (`099dd36`) |
| --- | --- | --- |
| `pilot-lutara` Tests | `3/3` PASS | **`11/11` PASS** (`RUSTFLAGS="-D warnings"`, `0` warnings) |
| Domain Crate Tests | `18/18` `kivi-core` PASS | **`54/54` PASS** (`18` `kivi-core`, `20` `kivi-defs`, `12` `kivi-checksum`, `4` `kivi-telemetry`) |
| Release Binary (Raw / Stripped) | Not recorded in paired run | `9,340,208 B` (`8.91 MiB`) / **`6,688,688 B` (`6.38 MiB`)** |
| `VmRSS` (median, `1200x760` CPU) | `12,952 KiB` | **`12,964 KiB`** (`[12964, 12988, 12956]`) |
| `VmHWM` (median) | `12,952 KiB` | **`12,964 KiB`** |
| `Pss` (median) | `10,671 KiB` | **`10,855 KiB`** (`[10866, 10855, 10823]`) |
| `inc_tab_us` (median, `mode=Full`) | `1,820 us` | **`1,604 us`** (`[1602, 1690, 1604]`) |
| `inc_noop_us` Methodology | Unprimed (`1,042..5,536 us`, `mode=Full`) | **Primed `RedrawMode::Unchanged` (`77..211 us`, `12.9x–25.1x` vs `warm_us`)** |

### Per-View Primed `inc_noop_us` (`RedrawMode::Unchanged`) vs `warm_us` (`099dd36`)

| View | `warm_us` | Primed `inc_noop_us` | Speedup | Deterministic Hash |
| --- | ---: | ---: | ---: | --- |
| `overview` | `1,642` | `92` | **`17.8x`** | `0x80f8af2e2b9de887` |
| `config` | `1,268` | `98` | **`12.9x`** | `0x4b4ffe6a9b41800d` |
| `maps` | `4,506` | `205` | **`22.0x`** | `0xdc2a19d86ebb0c16` |
| `hex` | `5,305` | `211` | **`25.1x`** | `0x69d02258f041248b` |
| `telemetry` | `1,432` | `107` | **`13.4x`** | `0xfa54229cb29a5314` |
| `safety` | `991` | `77` | **`12.9x`** | `0xb0597a8a3a9a3cb3` |

*(Root cause of the earlier `inc_noop_us > warm_us` measurement: `CpuSurface::render()` resets `damage`, so calling `render_incremental()` immediately afterward always executed an unprimed Frame-1 `Full` pass with blob fingerprinting. Upstream Lutara `099dd36` skipped unused Frame-1 fingerprinting and switched `Fnv::write_bytes` to safe 8-byte `chunks_exact(8)` hashing, and `pilot-lutara` now primes the damage tracker before timing `inc_noop_us` and asserts `RedrawMode::Unchanged`.)*

### Verified Live Xvfb Native Window Trace (`099dd36`)

- Command: `xvfb-run -a -s "-screen 0 1280x800x24" kivituner-lutara-pilot --trace`
- Frame 1 (initial): `3,323 us` (`580/580`)
- Frame 2 (`Tab`): `2,004 us` (`581/581`)
- Shutdown: `Escape` exit `0`, `resources released window_state=true`

## Honest Tauri / React Asset Inventory & Non-Equivalence Disclaimer

| Aspect | Existing Tauri / React `kiviTuner` (`main`) | Lutara Pilot (`pilot-lutara/`) |
| --- | --- | --- |
| UI Source & Frontend Bundle | `src/` = `5,392,388 B` (`389` `.ts`/`.tsx` files, `149,867` LOC), `dist/` = `2,340,058 B`, `node_modules/` = `153,394,080 B` | `pilot-lutara/src/` = `1,479` Rust LOC (`3` files), `0 B` Node/JS/CSS/WebView |
| Host Bridge | `src-tauri/src/` = `1,173,231 B` (`54` `.rs` files, `32,362` LOC) | Direct typed Rust calls into `kivi-*` (no JSON IPC boundary) |
| Linux Release Binary | Not built in this headless qualification workspace | `9,340,208 B` (`8.91 MiB`) raw / **`6,688,688 B` (`6.38 MiB`) stripped** |
| Runtime Memory (Linux) | **Not measured** (no live Tauri/WebKitGTK process launched) | **`VmRSS = 12,964 KiB`, `Pss = 10,855 KiB`** (3-run median, `1200x760` CPU) |
| Functional Scope | Full production ECU suite (CAN/J2534, flashing, XDF/A2L, write flows) | Read-only 6-view pilot bound to synthetic fixtures (`editable=false`, `0` HW I/O) |

**Explicit Non-Equivalence Disclaimer:** These numbers do **not** claim feature parity with the full production Tauri application or a measured runtime RAM ratio against WebKitGTK/WebView2. Comparable live comparison requires executing matched workflows on a physical desktop target (including Windows Console Session `1+`, currently `BLOCKED` pending credential rotation).

## Historical Phase 6B scope retained by the numbered roadmap

All editing qualification must start on synthetic or isolated file-backed data before any real hardware operation; `kiviTuner` production `main` stays untouched until each gate passes:

1. **Workspace shell:** Docking/split-pane workspace layout, persistent session state, keyboard command routing, and multi-document ROM tabs.
2. **Unified design system & theme:** Cohesive semantic tokens, density presets, typography scale, and light/dark parity across all calibration/diagnostic views.
3. **Large XDF/BIN workflows:** Real `>= 1 MiB` XDF/A2L definitions and binary loading, indexing, search/filtering, and virtualized scrolling across `desktop-cpu` and `desktop-gpu`.
4. **Editable calibration tables:** Interactive `DataGrid` cell editing, range selection, bulk math ops, axis editing, and copy/paste on synthetic/file-backed buffers.
5. **Shadow-memory editing & undo/redo:** Wire `shadow_ram` + `undo_history` transactions, dirty markers, diff highlights, and atomic revert before any hardware write path.
6. **Validation & error handling:** Schema/checksum/bounds validation banners, explicit read-only locks, safe recovery for corrupt/truncated ROMs, and zero-panic error flows.
7. **Telemetry visualization:** Real-time/replay multi-channel `LineChart`, `HeatmapChart`, cursor readout, zoom/pan, and bounded ring-buffer retention.
8. **Advanced inspection tools:** Synchronized `HexView` / `DataGrid` / diff inspector, search across ROM patterns, and annotation bookmarks.
9. **Platform integration:** Native file dialogs, drag-and-drop ROM open, clipboard, HiDPI/IME/accessibility checks, and physical Linux DRI3/Wayland + Windows (`softbuffer` / DX12 `m3_16k`) desktop qualification.
10. **Matched Tauri vs Lutara benchmarks:** Side-by-side cold start, memory (RSS/PSS/Private Working Set), scroll latency, and idle CPU on identical physical hardware and equivalent workflows.
11. **Packaging & rollback strategy:** Reproducible release bundling, feature flags, automated smoke checks, and documented atomic rollback to prior verified pins.
12. **Safety-gated hardware boundary:** Keep `kivi-protocol` J2534/serial/flashing/ECU write flows strictly disabled until synthetic/file-backed qualification passes and explicit owner sign-off is recorded.

## `.gitignore` Investigation & Documentation Layout

Root `.gitignore` intentionally ignores `docs/migration/` (so local workspace notes inside `docs/migration/` stay private and untracked without altering `.gitignore`). To ensure migration instructions remain intentionally version-controlled on branch `migration/lutara` without exposing local notes or unrelated ignored files, the authoritative version-controlled migration documentation lives at `pilot-lutara/docs/MIGRATION.md` and `pilot-lutara/README.md`, while `docs/migration/lutara-migration.md` mirrors local verification notes outside Git.

## Upgrade & Registry Migration Procedure

1. **Pre-release immutable Git pin upgrades (before `0.1.0-dev.6` publication):**
   - Update only the `lutara` `rev = "<verified-full-sha>"` entry in `pilot-lutara/Cargo.toml` (keep `features = ["desktop-cpu", "visualization"]`; never use floating `branch = "dev"` or `branch = "main"`).
   - Refresh only the isolated lockfile (`cargo update --manifest-path pilot-lutara/Cargo.toml -p lutara ...`), leaving root `Cargo.lock` untouched (`git diff --quiet Cargo.lock`).
   - Run the compatibility gate before keeping any pin bump:
     ```sh
     ./scripts/check-lutara-pilot.sh --expect-lutara-rev <verified-full-sha>
     ```
2. **Post-publication migration to `crates.io` `0.1.0-dev.6` (only after all 7 crates pass publication & consumer checks):**
   - Replace the Git dependency in `pilot-lutara/Cargo.toml` with the exact pinned version:
     ```toml
     lutara = { version = "=0.1.0-dev.6", features = ["desktop-cpu", "visualization"] }
     ```
   - Regenerate `pilot-lutara/Cargo.lock`, run `cargo +stable test --locked --offline -j1 --manifest-path pilot-lutara/Cargo.toml` and `./scripts/check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.6`, and confirm root `Cargo.lock` remains untouched.

## Rollback Procedure

If an upstream Lutara pin introduces a build break, behavioral regression, or test failure, roll back atomically by restoring **both** `pilot-lutara/Cargo.toml` and `pilot-lutara/Cargo.lock` together to a last-known-good pinned commit:

- Prior LKG (`ecacdc3`): `kiviTuner@660aba9` (Lutara `ecacdc301494144d58cdb831f71420621d9677ca`)
- Previous hardened baseline (`881985c`): `kiviTuner@e361a5a` (Lutara `881985c17ed54fa7644c7778757ebb84b1d6be08`)
- Current hardened candidate (`099dd36`): Lutara `099dd360f09e4bf3f8942f82e8ec08ef4436b6e7`

```sh
git checkout <last-known-good-kiviTuner-sha> -- pilot-lutara/Cargo.toml pilot-lutara/Cargo.lock
./scripts/check-lutara-pilot.sh --expect-lutara-rev <last-known-good-lutara-sha>
git diff --quiet Cargo.lock .gitignore
```

## Known Gaps & Framework Feedback Ledger

### Explicit Known Gaps
- **Read-only synthetic scope:** `HexView` enforces `editable = false`, fixtures are synthetic (`64 KiB` / `1 MiB`), and all J2534/serial/flashing/ECU hardware write paths remain intentionally excluded (`Phase 6A/6B` remains partial pre-release validation).
- **Platform & renderer scope:** Verified on Linux headless CPU + Xvfb (`desktop-cpu`); physical Linux X11 DRI3/Wayland, Windows DX12 / Console Session `1+` (`EXP-6 = BLOCKED`), and macOS Metal are unexecuted here.
- **Tauri runtime baseline:** Existing Tauri/WebKitGTK live memory on Linux was not launched or measured on this headless host, so no runtime RAM equivalence or multiplier against Tauri is claimed.

### Framework Feedback Ledger (`ecacdc3` -> `881985c` -> `099dd36` + `pilot-lutara`)

| Side | Item / Finding | Status / Resolution |
| --- | --- | --- |
| **Upstream Lutara (`881985c`)** | `SoftPresenter` called full `render()` instead of `render_incremental()`, plus allocator pointer-reuse ABA hazard on `Command::Image`/`Command::Mask` | **Fixed in Lutara (`97dd92c`):** wired `SoftPresenter::draw` to `cpu.render_incremental` and added `DamageState::blob_hashes` + `tests/damage_aba.rs` |
| **Upstream Lutara (`881985c`)** | `MAX_SPATIAL_GROUPS` overflow left stale `active_spatial`, `update_colors` mismatch under compact glyphs, and `Resized` spurious restore hazard | **Fixed in Lutara (`97dd92c`):** reset `active_spatial = 0` (`tests/spatial_overflow.rs`), added `quad_index_map` guard, and gated restore on `is_minimized() && !occluded` |
| **Upstream Lutara (`881985c`)** | Parallel GPU parity suite overwrite collision + missing offline `.crate` extraction consumer smoke check | **Fixed in Lutara (`4129a69`, `881985c`):** isolated capture suites via `src/capture_isolation.rs` (`45` manifests) and added `tools/verify-packages.py --verify-extract` |
| **Upstream Lutara (`099dd36`)** | Unused Frame-1 blob fingerprinting on `viewport != key` and byte-at-a-time FNV hashing slowed unchanged-frame checks; Linux DRM fdinfo double-counted shared client IDs | **Fixed in Lutara (`099dd36`):** skipped Frame-1 fingerprinting (`Cold -> Priming`), upgraded `Fnv::write_bytes` to 8-byte `chunks_exact(8)`, and deduplicated `drm-client-id:` in `sample_os_memory_domains` |
| **Downstream `pilot-lutara` (`099dd36` update)** | Unprimed `inc_noop_us` timed Frame-1 `Full`, missing post-publication `--expect-lutara-version` guard, and no direct view PPM dumper | **Fixed in kiviTuner:** primed damage tracker before `inc_noop_us` (`12.9x–25.1x` `RedrawMode::Unchanged`), added `--expect-lutara-version <semver>` (negative guard verified), and added `--dump-ppm <dir>` (`1,479` Rust LOC, `11/11` pilot + `54/54` domain tests) |


### Phase 6B-0 feedback

| Owner | Finding | Disposition |
| --- | --- | --- |
| kiviTuner | Production frameless title bar and platform menus differ from the pilot's native OS frame. | Use ordinary dev.6 window decorations for this checkpoint. Investigate physical capabilities with the Phase 6B-3 workspace changes. |
| kiviTuner | React/Tauri ships Google Sans Variable from `@fontsource-variable/google-sans` 5.3.4 (SIL OFL 1.1). `src/styles/fonts.css` defines Latin and Latin Extended WOFF2 subsets for weights 400–700, including italics. `src/styles/globals.css` uses a distinct monospace fallback stack beginning with JetBrains Mono, Fira Code and Cascadia Mono. | The pilot uses Liberation Sans through Lutara dev.6. Native font loading accepts TrueType/OpenType data. Sharing the browser face requires a compatible, licensed font file. |
| kiviTuner | Grid inspection state is available through hierarchy export in dev.6. | Capture it only when leaving or rebuilding a mounted grid. Use the narrower HexView semantic snapshot where available. |
| Qualification environment | Installed Rust 1.99.1 falls below the published dev.6 minimum 1.100.1. | Keep manifests and lockfiles pinned. The compatibility script accepts an installed toolchain through `KIVI_PILOT_TOOLCHAIN`; use 1.100.1 for the published minimum. |
| Platform API | The dev.6 responsive CPU callback exposes logical bounds. Its public wrapper offers no minimum-window argument or raster-scale callback. | Qualify layout at 640 × 480 and offscreen rasterization at 125%. Leave OS enforcement and physical scale transitions to the platform track. |
| Physical platform | Tauri/WebKitGTK has no usable desktop frame in the current Xvfb probe. | Compare the React runtime and retained guide images. Measure a matched Tauri desktop workload separately. |

No framework patch or dependency override is required for the implemented
native shell. To roll back the UI checkpoint, revert its reviewed commits
on the migration branch or reproduce the prior published-pin pilot at
`e2e9c43f2348f28e5f774761d27f218081453e36` in a separate checkout.


### Phase 6B-0B feedback

| Owner | Reproducer and disposition |
| --- | --- |
| Lutara styling | The dev.6 `Row::menu_bar` uses dropdown triggers with chevrons. The pilot now composes compact `Overlay::context_menu` triggers in `Row::toolbar`. Pointer and keyboard activation, including the compact menu branches, work with the existing dispatcher. A dedicated flat menubar trigger remains a reusable candidate. |
| kiviTuner application | The workspace uses content-sized icon tabs and a separate selected ROM chip. The Explorer uses a compact accessible search field, filtered counts, category ordering, and same-row dimensions. The close control still closes the active workspace tab. |
| kiviTuner application | Horizontal gutters follow the React shell at desktop size. Menubar and status use 12 logical px, ROM and view tabs use 8 px, and the editor and side panels use 10 px. Matrix, Hex and plots receive the available editor width after visible panel widths, separators and gutters. |
| kiviTuner application | Definition search learns only the bounded fixtures. Numeric row and column indices reflect definitions without explicit breakpoint axes. Advanced discovery, imported files, cross-document state and matching split remain gated. |
| Lutara styling / application | HexView renders the byte grid with the dev.6 font path. Decimal mode changes the application readout. A byte-grid formatter and custom monospace face remain separate gaps. |
| Platform | A deliberately captured 1280 × 800 depth-32 Tauri window remained black under Xvfb, including direct-window capture with the DMA-BUF renderer disabled and software GL requested. Chromium captures use identical synthetic bytes and four definitions for the matrix pair. |

## Phase 6B-2 Large Dataset & File Workflow Integration

Completed on branch `migration/lutara` (`abe65c6`, `399a3b9`, `fbb74d1`, `549b480`), strictly pinned to published **`crates.io` `lutara = "=0.1.0-dev.6"`** (`features = ["desktop-cpu", "visualization"]`, zero `[patch.crates-io]`, zero new external dependencies, zero production `kiviTuner` mutations). See [FILE_WORKFLOW_ARCHITECTURE.md](FILE_WORKFLOW_ARCHITECTURE.md).

- **Capabilities added:** Smart Open modal with Lutara `FileUpload::native_drop`, bounded `256 KiB` chunked BIN loader (max `64 MiB`), `kivi_defs` XDF & kivi-JSON validation (duplicate `id`/`unique_id` detection, invalid/OOB maps locked `read_only = true`), `std::thread` `AsyncFileLoader` with cancel & stale-job discard, precomputed `DefinitionIndex` + virtualized Map Explorer (`EXPLORER_WINDOW_ROWS = 18`, fixed top `exp_pager`), O(1) multi-document swap (`session` + `other_docs` + keyed `rom_strip`), incremental `sync_diff_for_ranges` + lazy checksums above `256 KiB`, and safe atomic Offline Save As (`save_shadow_as` protecting immutable source ROMs even when `overwrite = true`).
- **Verification:** `39/39` `pilot-lutara` unit/workflow tests pass (`0` Clippy warnings under `--all-targets -- -D warnings`), every `.rs` file in `pilot-lutara/src/` `< 1,000` LOC (max `document.rs` `993` LOC), live Xvfb trace `render_us=3134 convert_us=3265 present_us=6` (`0` panics).
- **Binary size:** `12,607,960 B` raw / **`9,505,488 B` (`9.07 MiB`) stripped**.
- **3-run release medians (`--headless-bench`):** `first_frame_us=13,869`, `inc_tab_us=7,286`, `VmRSS=16,096 KiB`, `VmHWM=17,380 KiB`, `Pss=13,969 KiB`, `single_edit_us=983`, `rep100_med_us=976`, `undo_us=617`, `redo_us=1,567`, `revert_map_us=977`, `revert_all_us=2`, `undo_256_rss_delta_kib=0`, `explorer_2k_layout_us=1,786` (`sem_nodes=241`).
- **Cross-view sync breakdown (`64 KiB`):** `pilot_editing_bench cross_view_sync_us=28,875` measures two full cold `1280x800` software renders (Hex + Maps); actual breakdown is `domain_edit_us=1,035`, `source_sync_us=10`, `layout_us=1,608`, `scene_us=6,555`, `inc_render_us=4,606` (`Full`), `full_render_us=4,194`.
- **Scale matrix (3-run medians):**
  - `64 KiB` (`64` maps): `bin_load=729 us`, `xdf=734 us`, `idx=15 us`, `query=4 us`, `edit=984 us`, `undo=604 us`, `cow=4,096 B`, `save=85 us`, `rss=17,828 KiB`.
  - `1 MiB` (`512` maps): `bin_load=11,129 us`, `xdf=7,040 us`, `idx=104 us`, `query=19 us`, `edit=18 us`, `undo=9,945 us`, `cow=4,096 B`, `save=495 us`, `rss=22,440 KiB`.
  - `4 MiB` (`1,024` maps): `bin_load=45,070 us`, `xdf=14,895 us`, `idx=220 us`, `query=39 us`, `edit=22 us`, `undo=39,495 us`, `cow=4,096 B`, `save=1,762 us`, `rss=31,164 KiB`.
  - `16 MiB` (`2,000` maps): `bin_load=174,892 us`, `xdf=31,877 us`, `idx=451 us`, `query=73 us`, `edit=22 us`, `undo=154,774 us`, `cow=4,096 B`, `save=7,262 us`, `rss=62,444 KiB`.
- **Honest Phase 6B-3 finding:** `DocumentSession::undo()` eagerly recomputes full-ROM checksums on `1-16 MiB` ROMs (`9.9/39.5/154.8 ms`), unlike `commit_patches()` (`18-22 us`). Deferring hashes in `undo`/`redo` is flagged for Phase 6B-3.
- **Visual review package:** `kiviTuner-Phase6B2-File-Workflow-Review.zip` (`4,077,226 B`, SHA-256 `bd3334d3c0af06b2fb3b9576ac9da6cace99a7ec015f3bb41663415d3ff5c313`, `14` lossless PNGs + `3` contact sheets + `INDEX.md` + `interaction-trace.txt` + `SHA256SUMS.txt`). Visual inspection caught & fixed `Smart Open` height, `Offline Save As` badge clipping/truncation, and Inspector hardcoded ROM size (`549b480`).

## Phase 6B-3 · Gap Closure, Professional Workspace & Reliability Hardening (`migration/lutara`)

Executed on `migration/lutara` (`272c646`, `6088c12`, `450f239`, `4ec5252`, `9b25191`) keeping `pilot-lutara/Cargo.toml` strictly pinned to published **`crates.io` `lutara = "=0.1.0-dev.6"`** (`features = ["desktop-cpu", "visualization"]`, zero `[patch.crates-io]`, `245` locked pins, `#![forbid(unsafe_code)]`, max file `972` LOC). See [WORKSPACE_ARCHITECTURE.md](WORKSPACE_ARCHITECTURE.md).

- **Gap closures (Stage C):** `DeferredUndoStack` (`src/document_undo.rs`) defers full-ROM hashing on undo/redo (`16 MiB` undo `154.774 ms -> 2 us`, `64 MiB` undo `2 us`), explicit `ChecksumFreshness::{Verified, Deferred}` (`"CRC PENDING"`), single reusable `AsyncFileLoader` thread (`spawn_count == 1`), XML depth guard (`64`), `64 MiB` boundary qualification, and hardened `save_shadow_as` (ancestor symlinks, hard-link `(dev, ino)` identity, Unix no-clobber `hard_link`).
- **Workspace (Stage D):** Per-ROM `DocViewState`, duplicate-file dedup, per-ROM `x` close + multi-dirty shutdown guard, continuous **`lutara::List`** Explorer (`mounted_rows = 19` constant across `2k`/`5k`/`10k` maps), resizable Explorer/Inspector docks + `cmd_reset_layout`, schema-v1 persistence (`workspace_persist.rs`) + missing-recent `Prune`, and `16` native `CpuWindow`s (`3` detached pop-outs sharing `Rc<RefCell<PilotApp>>`).
- **Visualization (Stage E):** Heatmap legend + `*N chg` footer, live waveform `defs` + amber changed-range overlay, dynamic bounded-sampled Memory Map (`64 KiB..64 MiB`), `XdfValidationReport` in Map Properties, explicit `"ECU Telemetry Replay (Offline)"` labels.
- **Visual polish (`9b25191`):** Caught and fixed 4 defects during full-res inspection of all 18 scenes: `DataGrid` min column width `44 -> 56 px` (no left-digit clipping in `Split 3D` and `800x600 @ 1.25x`), stacked Explorer validation banner buttons + `8 px` scrollbar gap, `hex_inspector_footer` clearance (`204 -> 222`), and accurate offline labels (`01`/`03`).
- **Measured release medians (`9b25191`):** `12,763,760 B` raw / **`9,636,784 B` (`9.19 MiB`) stripped**, `first_frame_us = 13,905`, `inc_tab_us = 6,245`, `vm_rss_kib = 16,008`, `pss_kib = 13,785`, `doc_switch_us = 13`, `open_close_10x_rss_delta_kib = 0`, `64 MiB` edit `21 us` / undo `2 us` / `4,096 B` CoW.
- **Visual review package:** `kiviTuner-Phase6B3-Professional-Workspace-Review.zip` (`5,503,130 B`, SHA-256 `f63a842300ec08fa4562d6b60a2f187f4c3fe828a82111c29d1c5eae36ddf796`, `18` lossless PNGs + `3` contact sheets + `INDEX.md` + `benchmark-notes.md` + `interaction-trace.txt` + `SHA256SUMS.txt`). Owner visual acceptance pending.
- **Framework feedback update:** `CpuWindow`/`GpuWindow` source compatibility with `0.1.0-dev.6` struct literals restored on Lutara `dev` (`394b438`, `run_*_windows_with_decorations`). Isolated Stage B4 candidate tests passed with zero Rust source patches against both `394b438` (`47/47`, Xvfb `render_us=3145 convert_us=3305 present_us=8`) and refreshed `a61c0c5` (touchscreen, multi-touch/trackpad gestures, extra mouse buttons, stylus bridge, file hover, unified `scroll_at`: `47/47` in `22.42s`, release build `6m 56s`, Xvfb `replayed=572/572 render_us=3334 convert_us=3505 present_us=7`, `frame redraws=1 submissions=1 presentation_requests=1 size=1280x800 scale=1`; disposable candidates removed). New `dev.6` gap logged: OS screen `(x, y)` pop-out position restoration API not exposed.

## Phase 6B-4: Matched Migration Qualification (`kiviTuner` Tauri vs Lutara)

Completed on Linux Xvfb (`1280x800`, `1.0x`) comparing production Tauri v2 (`main` @ `f255118`, `webkit2gtk-4.1 2.54.0`) against `pilot-lutara` (`migration/lutara` @ `0b2c865`, strictly pinned to published `crates.io` `lutara = "=0.1.0-dev.6"`). Full tables and disclaimers live in [QUALIFICATION_6B4.md](QUALIFICATION_6B4.md).

- **Footprint:** stripped binary **`9,636,784 B`** (`9.19 MiB`) vs `25,633,760 B` (`24.45 MiB`, **`2.66x` smaller**); `ldd` shared libs **`5`** vs `169` (**`33.8x` fewer**); `245` vs `512` Cargo lock packages; `0` vs `200` npm packages.
- **Matched Xvfb runtime (`n=3` valid 3-process Tauri trials `T2..T4` vs `L1..L3`):** `map_ms` **`57.26 ms`** vs `324.57 ms` (**`5.67x` faster**); `t=5 s` `Pss` **`18,087 KiB`** (`17.66 MiB`) vs `251,579 KiB` (`245.68 MiB`, **`13.91x` lower**; `10.46x` vs software-flag `T_SW_DIAG` `189,204 KiB`); `Private_Dirty` **`7,496 KiB`** vs `91,924 KiB` (**`12.26x` lower**); `sum(VmRSS)` **`23,104 KiB`** vs `437,796 KiB` (**`18.95x` lower**); `1` proc / `1` thread vs `3` procs / `63` threads; `10 s` idle CPU `0.0%` on both (`redraws=1`, real frame `non_black=0.999883` on Lutara vs black depth-32 non-composited frame on Tauri).
- **Non-regression & rollback drills:** `npm test` `870/870`, `kivituner --lib` `77/77`, `pilot` `47/47`, domain `54/54`. Drill 1 (`main` `f255118`) PASS (`54/54`, clean `Cargo.toml`); Drill 2 (anchor `3f1cf3c`, `=0.1.0-dev.6`) PASS (`check-lutara-pilot.sh`, `20/20` pilot + `54/54` domain).
- **Readiness decision:** GO for offline calibration workflows (Linux CPU/Xvfb scope); keep production Tauri for shipping ECU/flashing/hardware and unmigrated domains (`.kiviproj`, `.a2l`, `.ols`, scanner, physics, checksum repair, updater). Owner visual acceptance, `0.1.0-dev.7` publish decision, and physical desktop gates remain open.

## Pre-`0.1.0-dev.8` Final Stability, Performance, Security & Reliability Qualification (`a782d42`)

Completed locally on `migration/lutara` keeping published `lutara = "=0.1.0-dev.7"` pinned (`789e7e2`, `7638178`, `a782d42`; no push, no `Cargo.lock` edit, no changes to production Tauri `main` @ `f255118`).

- **X11 close-path fix qualified in candidate workspace:** Root cause of the prior `dev.7` `xdotool windowclose` `BadDrawable` (`EXIT=101`) panic confirmed in `winit 0.30.13` synchronous `GetGeometry` calls during `about_to_wait`/redraw. Fixed in local Lutara `dev` (`cd8dc24` / `8937580`) and verified against zero-patch candidate `pilot-lutara` (`75/75` tests, release build, `WM_DELETE_WINDOW`/`Escape`/`5x xdotool windowclose`/`8s windowclose` all exit `0`, `released=True`).
- **Measured performance & memory (`3`-run medians `[min, max]`):** `10k` explorer `scroll_p95_us = 2,055 [1,464, 2,130]` (down from `3,832 us`); `64 MiB` `flat_cache_b = 0`, `edit_us = 21`, `undo_us = 2`, `redo_us = 1`, `rss_kib = 97,232`; `64 MiB` background hash concurrency `edit_us = 17`, `queue_delay_us = 43`, `full_hash_ms = 630.82`, `ui_event_during_hash_us = 2,397`, `rss_delta_kib = 256`; `2x 16 MiB` multi-doc `flat_cache_a/b = 0`, `rss_peak = rss_post_close = 139,120 KiB` (glibc arena retention noted; 10x 1 MiB churn delta `0`); `n=25` sustained P50/P95/P99 (`split_wave` `9.69/11.79/15.32 ms`, `split_3d` `6.88/8.78/11.80 ms`, `heatmap` `3.34/4.83/7.24 ms`, `resize` `3.30/3.42/3.45 ms`, `telemetry_sim_tick` `18.54/19.16/19.41 ms`).
- **Visual diff & archive:** `30/31` PNGs 0-pixel identical to Closure ZIP; `31-updater-manifest-verified-dark.png` changed (`21,436 px`, `2.093%`) to amber honest offline warning (`signature NOT cryptographically verified offline`). Packed `Lutara-kiviTuner-Pre-dev8-Final-Qualification-Review.zip` (`5,865,923 B`, `SHA-256 073b72aafd50409728faf91919240c8575bedf1f028c895447a62fa56fb4c025`).
- **Scanner branch & security:** Isolated audit of `fix/kivi-scanner-portable-tests` (`50b264e`) passed `202` suites / `1,395` passed / `0` failed / `9` ignored (local corpus). Offline `cargo-audit` (`advisory-db e333f6553aec20a43f15246f83b2054bc0b64ca2`) found `0` vulns / `1` allowed warning (`ttf-parser 0.25.1` `RUSTSEC-2026-0192`) on clean `pilot-lutara/Cargo.lock` (dirty `md-5` diff preserved untouched); `gitleaks` found `0` leaks across `19` commits, `1.61 MB` pilot source, stripped binary, and review archive.

## `0.1.0-dev.8` Local Release Preflight (`087b368`, published `lutara = "=0.1.0-dev.7"`)

- **Resource recovery & hash worker fixes (`087b368`):** `close_doc_by_id_immediate` replaces `self.session` with a lightweight `DocumentSession::from_fixture(&self.fixture, fresh_id)` instead of `reset_clean()` so closing the last 16/64 MiB document drops its `MemoryMap` buffers immediately; `close_other_docs_immediate` calls `cancel_doc(d.doc_id)`; `poll_hash_worker` calls `schedule_next_dirty_hash()` so coalesced multi-document dirty edits all complete background verification; `modals/telemetry_canvas.rs` caches `build_trend_history` via `OnceLock`.
- **Verification (`087b368`, clean worktree):** `check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.7` **PASS**, **`77/77`** pilot tests (`0` Clippy warnings, `84` files, max `989` LOC, `0` unsafe), remapped stripped binary **`14,959,392 B` (`14.27 MiB`)** (`SHA-256 1f79c3d3af55360680335022aabc2daa9901ede0080ab0ee6a5637794e6abfd9`, `5` `ldd` libs, `ZERO_PRIVATE_PATHS_IN_BINARY`, `gitleaks` `no leaks found`), 31-scene RGBA diff **`SAME=31 CHANGED=0`**.
- **3-run release medians (`n=50`, churn):** `64m` `rss_kib=97,084` (`[96976, 97212]`), `edit_us=20`, `undo_us=2`, `redo_us=1`, `cow_bytes=4,096`, `flat_cache_b=0`, `save_as_us=29,746`; `10k` Explorer `layout_us=1,744`, `mounted_rows=19`, `sem_nodes=291`, `scroll_p95_us=1,477`; `pilot_multidoc_16m` `live_doc_bytes_after=65,536 B`, `hex_source_bytes_after=65,536 B`, `other_docs_after=0`, `view_states_after=1`, `hash_busy_after=false` (arena-retained `rss_post_close_kib=139,052`, `pss_post_close_kib=136,845`, `anon_post_close_kib=128,544`); `pilot_churn_16m_5x` run 1..3 `[139132]*5` / `[139052]*5` / `[138876]*5` (`0 KiB` monotonic drift, `live_doc_bytes_after=65,536 B`); `pilot_churn_64m_3x` run 1..3 `[155804,155928,155928]` / `[155724,155736,155736]` / `[155552,155564,155564]` (`live_doc_bytes_after=65,536 B`); `n=50` sustained `split_wave_pan_zoom` P50 `9,639` / P95 `10,453` / P99 `13,635 us`, `split_3d_orbit_pan` P50 `6,965` / P95 `8,253` / P99 `11,329 us`, `heatmap_scroll` P50 `3,328` / P95 `3,605` / P99 `7,076 us`, `window_resize_sweep` P50 `3,307` / P95 `3,505` / P99 `3,567 us`, `telemetry_sim_poll_only` `0 us`, `telemetry_sim_render_20hz` P50 `18,229` / P95 `18,782` / P99 `18,835 us` (`37.6%` of `20 Hz` `50 ms` budget).
- **Security & Lutara candidate (`f61c5ea`):** Refreshed RustSec DB `bc59f0e1` (`2026-12-24`, `1,691` advisories): `0` vulns / `1` allowed unmaintained (`ttf-parser 0.25.1`) on clean `087b368` `Cargo.lock` (`257` deps). Disposable zero-patch candidate against Lutara `f61c5ea` passed `77/77` unit tests + `dev8_fb123_consumer_behavior` (`3/3`: `FB1_CONSUMER_OK cmds=507 rast=146`, `FB2_CONSUMER_OK recovered=[510, 240]`, `FB3_CONSUMER_OK`) + release build + Xvfb (`WM_DELETE`, `Escape`, `5/5 xdotool windowclose`, `8s windowclose` all exit `0`, `released=True`). Pin remains published `=0.1.0-dev.7` pending owner authorization for Part II release.

## Cross-Platform Native Qualification & Standalone Test Release (`70ced94`, `56baece`)

- **Overall status:** **PARTIAL** (Windows x64 `.exe` and Linux x64 `.AppImage` built and verified on official published `crates.io` `lutara = "=0.1.0-dev.8"`; macOS `.dmg` artifacts `BLOCKED` pending macOS/Xcode build host).
- **Gap closure (`70ced94`):** Broken UI action fixes (`empty_actions/synth_*`, `scalar_hdr/sc_revert`, `matrix_tools/properties`, `scanner_items/cand_add`, `cat_search/cat_go`), orphan arm/dead-field cleanup, cross-platform `file_save.rs` root exemptions & Windows no-clobber hard-links, `windows.rs` chrome sync & single shortcut polling, isolated `kivituner-pilot` OS config dirs, `windows_subsystem = "windows"` & positional CLI open, `Cmd+`/`Ctrl+` labels, streaming CRC32 consolidation, `formats_import.rs` dedup onto `kivi_scanner`/`definitions_to_workspace_maps` + `DefRomSource`, live `hw_backend.rs` UI wiring, and `[profile.release]` (`lto = "thin"`, `codegen-units = 1`).
- **Packaging (`56baece`):** App icons (`assets/icon.{icns,ico,png}`), zero-dep Windows resource `build.rs`, and `scripts/build-{windows-gnu,linux-appimage,macos-dmg}.sh`.
- **Tests:** `--no-default-features` check & `cargo tree` clean; default `85/85`, `hardware-backend` `88/88`, `hardware-sim-backend` `89/89`, combined `89/89`; max LOC `978` (`src/hw_sim.rs`); `0` unsafe.
- **macOS candidate (`fix/macos-desktop-cpu-winit31` @ `e0e9cd0`, NOT shipped in binaries):** `winit =0.31.0-beta.5` (`dispatch2 v0.3.1`, zero `dispatch v0.2`) passes `aarch64-apple-darwin` & `x86_64-apple-darwin` `cargo check` and `85/85` Linux pilot tests (`COMPILE VERIFIED` only).
- **Standalone deliverables (`native-test-release/`):**
  - `kiviTuner-native-windows-x64.exe` (`12,169,368 B`, `SHA-256 414d364c618105107dbb163162bec91ea754cdfff67254cabad8da3a9a85b193`): unsigned GNU portable release; Wine 10.0 `--headless-bench` exit `0` (`vm_rss_kib=14,184`, `pss_kib=12,882`, Wine accounting; `64m edit=19-25 us`, `undo=3`, `redo=2`, `flat_cache_b=0`), `12` PPMs, visible `1280x800` Xvfb window (`TERM` `RC=143`, no WM).
  - `kiviTuner-native-linux-x64.AppImage` (`6,314,488 B`, `SHA-256 c6bf2aac0be51a523fe0c132491396ca32dce5f8d26972293a897a1c3cd8599e`): wraps `14,342,312 B` stripped binary (`5` OS `ldd` libs, `hardware-sim-backend` delta `+22,448 B`); FUSE exit `0`; `3x --appimage-extract-and-run` medians (`first_frame_us=14,189`, `vm_rss_kib=16,152`, `pss_kib=14,148`, `64m rss=96,816` / `edit=19` / `undo=2` / `redo=1` / `flat_cache_b=0`, `10k` Explorer `19` rows / `scroll_p95_us=1,594`, `telemetry_20hz p95=19,263`); Xvfb `WM_DELETE_WINDOW`/`5x`/`8s` idle exit `0` (`self_redraws=0`, `Escape` leaves main window open).
  - `kiviTuner-Native-Test-Materials.zip` (`2,132,058 B`, `SHA-256 b53556c4087b4982fd9f4be4d21e01fd03d93d0de0ee2c0cd9c672dd73f8bf02`): `18` synthetic fixtures, `15` PNG screenshots, licenses, guides, `SHA256SUMS.txt`.
- **Gates open:** macOS/Xcode build & notarization, Windows DX12 `desktop-gpu` / `EXP-6`, Linux physical Wayland/DRI3/touch/IME/Orca, Phase 6B-6B/6B-6C physical ECU qualification, production signing & live updater (`DEFERRED`).

## Native Windows 11 Console Session 1 Live GUI Qualification (`722e987`)

Completed on native Windows 11 (`1920x1080`, `96` DPI, `sidMatch: true` interactive task launch, `LAST_TASK_RESULT=0`, `RESIDUAL_TASKS=0`) with official published `crates.io` `lutara = "=0.1.0-dev.8"`:

- **Frameless single-titlebar fix (`722e987`, `pilot-lutara/src/windows.rs`):** v1 Session `1` PNGs exposed a duplicate native OS titlebar above `kiviTuner`'s custom `32px` chrome (zero Lutara framework bug). Adding `window_decorations_for_id(...)` (`Custom` for ids `1..=13`, `Native` for detached windows `14..=16`) fixed both MSVC and GNU (`86/86` native Windows 11 MSVC pilot tests PASS, `26.00s`, incl. `window_decorations_prevent_duplicate_os_titlebars`).
- **Rebuilt Windows deliverables (`native-test-release/`, Linux AppImage unchanged @ `56baece`):**
  - `kiviTuner-native-windows-x64.exe` (`12,170,392 B`, `SHA-256 af08902ca02e2ebbb7ef2e9cfedd53c9fc3ab55f890fb2e5f893964657fa6ee5`, `13` OS DLLs, `0` private paths).
  - `kiviTuner-native-windows-msvc-x64.exe` (`14,865,920 B`, `SHA-256 75efa1d5192b7a25c938240b929f887b0ade1478ed794af97e4eb206765c15b1`, `18` OS/UCRT/`VCRUNTIME140.dll` imports, `0` private paths).
  - `kiviTuner-Native-Test-Materials.zip` (`4,184,409 B`, `SHA-256 04ea23c150bc65ebe38b0ca5b07687987a04fca7265b9c87501a805e1d2632ee`, `62` entries, `61/61` internal SHA-256 OK, `10` clean frameless `screenshots/windows-session1/*.png`, zero Tauri/personal screenshots).
- **Session `1` runtime results (empty welcome start):** MSVC `1` proc / `9` threads / `198` handles, `startup=365.5 ms`, `WorkingSetPrivate=12.25 MiB` (`12,845,056 B`), `PeakWS=27.76 MiB`, `10s` idle `CPU delta=0.00 ms`, `GPU=0 B`, `ExitCode=0`, `window_state=true`; GNU `1` proc / `9` threads / `199` handles, `startup=169.3 ms`, `WorkingSetPrivate=12.18 MiB` (`12,775,424 B`), `PeakWS=27.62 MiB`, `10s` idle `CPU delta=0.00 ms`, `GPU=0 B`, maximize/restore OK, `ExitCode=0`, `window_state=true`. Idle `1280x800` captures `01-msvc-welcome-idle.png` and `09-gnu-welcome-idle.png` are byte-identical (`SHA-256 65b3e7ebdcfdad2731ffa87e86ecad0e96b171cbf51eb0d46427838bad677f5b`).
- **MSVC Session `1` interactive workflow:** Loaded 7-map `Main Fuel Injection`, clicked `+0.25` twice (`12.00 -> 12.50`, `Undo (2)`, `CRC 0x80DF710D (edited)`), pressed `Ctrl+Z` twice (`12.50 -> 12.00`, `Undo (0) Redo (2)`, `CRC 0xC84A44F6`), `Ctrl+K`/`F1`/`Ctrl+,`/`Ctrl+B`/`Ctrl+O`/`Ctrl+S`/`Escape`, resize (`1040x700,1440x860,1280x800`), maximize (`1936x1048`), minimize (`WorkingSetPrivate` trimmed to `24 KiB`), restore (`1280x800`), populated `Pop Out` detached window (`876x604`, `2 -> 1` HWNDs), `ExitCode=0`.
- **Read-only Tauri `v0.1.15` reference (not identical-content):** Auto-reopened 2 prior owner ROM tabs (`7` procs, `149..161` threads, `2,961..3,189` handles, `WorkingSetPrivate=304.87 MiB` init / `202.07 MiB` settled, `PeakWS=1,322.81 MiB`, `10s` idle `CPU delta=781.25 ms`, `GPU Shared=57.40 MiB`, `ExitCode=0`, `lingeringNewWv=0`; personal ROM filenames and screenshot excluded).
- **Cleanup:** Windows temp dir deleted (`4.27 GiB / 20.00 GiB`), `0` stray processes/tasks, `%APPDATA%\kivituner-pilot` absent, installed Tauri `v0.1.15` (`27,146,240 B`) intact.
