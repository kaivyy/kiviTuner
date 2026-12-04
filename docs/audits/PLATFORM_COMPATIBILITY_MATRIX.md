# kiviTuner Platform Compatibility & Release Matrix — v0.1.7

- **Target Repository:** `/root/kiviTuner` (`main` @ `8ff4b716d4946bbec6543923b9f6941672a27f10`, release tag `v0.1.7`)
- **Strict Verification Rule:** Platform runtime status separates **CI-Compiled**, **Offline/Unit Payload Verified**, **Linux Chromium/Host Executed**, and **Native OS Runtime Unexecuted** (Windows 10/11 & macOS native UI/updater flows were built in GitHub Actions, not interactively launched during this Linux host audit).

---

## 1. Cross-Platform Feature & Packaging Matrix

| Target / Runtime | Packaging / Bundle Artifacts | WebView / UI Host | Menu Bar Integration | Hardware & Bridge Support | Auto-Updater Behavior (`updater.rs`) | Observed Verification Evidence (`8ff4b71`) | Runtime Gaps / Risks |
|---|---|---|---|---|---|---|---|
| **Linux x86_64** (`ubuntu-22.04` -> `.deb`, `.rpm`, `.AppImage`) | `.deb`, `.rpm`, `.AppImage` + `packaging/linux/kivituner-setup` | `WebKitGTK 4.1` (`libwebkit2gtk-4.1-dev`, `libgtk-3-dev`) | Custom in-app `KiviMenuBar` (`#[cfg(not(target_os = "macos"))]`) | SocketCAN, USB serial (`/dev/ttyUSB*`/`/dev/ttyACM*`), ELM327, OpenPort 2.0 serial | `.AppImage`: atomic swap (`replace_appimage_atomic`) -> `restart_ready` + `restart_app()`; `.deb`/`.rpm`: opens system handler via `xdg-open` | **CI Built + Linux Unit/GUI Audited:** CI green; `test_kivituner_setup.py` + `--self-check`; Vite/Chromium Playwright GUI & responsive viewports (`12/12`, `0` overflow); Rust `--release` Stage 8/9 (`4/4`) | Native WebKitGTK window packaging runtime (`tauri` desktop windowing) & physical SocketCAN/serial ECU adapters not executed in headless CLI host; `kivituner-setup:2548` still shows stale `0.1.4` preview string (`AUD-P3-03`) |
| **Windows x64** (`x86_64-pc-windows-msvc` -> `kiviTuner_0.1.7_x64-setup.exe`) | Custom self-extracting Rust installer (`kivi-win-setup`) built `--no-bundle` via `build_win_payload.py` | Microsoft Edge `WebView2` (`tauri.conf.json`) | Custom in-app `KiviMenuBar` + frameless controls | Native 64-bit serial/FTDI + **bundled 32-bit `kivi-j2534-bridge-x86.exe`** (`tauri.windows-x64.conf.json`) for OEM 32-bit PassThru DLLs | Spawns `*-setup.exe --update --wait-pid <pid>`, flushes `workspace_session`, destroys windows (`900ms` exit) so setup replaces binary & relaunches | **CI Built + Unit Payload Audited (Native Runtime Unexecuted):** CI compiled x64 app + x86 bridge + `test_build_win_payload.py` + `kivi-win-setup` tests (`L1`) | **Native Windows WebView2 runtime, `--update --wait-pid` relaunch, custom HTML scrollbar CSS (`ui_html.html`), Authenticode code-signing, & real J2534 DLLs unexecuted on Windows hardware (`AUD-INFO-02`)** |
| **Windows x86 (32-bit)** (`i686-pc-windows-msvc` -> `kiviTuner_0.1.7_x86-setup.exe`) | Custom `kivi-win-setup` 32-bit installer (`bundle_bridge: false`) | Microsoft Edge `WebView2` | Custom in-app `KiviMenuBar` | Direct native 32-bit J2534 FFI (`j2534_ffi.rs`), FTDI/COM ports | Spawns `*-setup.exe --update --wait-pid <pid>`, flushes session, exits for installer relaunch | **CI Built + Unit Audited (Native Runtime Unexecuted):** CI cross-compiled x86 binary + `kivi-win-setup` tests (`L1`) | **Same native Windows WebView2, Authenticode unsigned SmartScreen warning, & hardware J2534 caveats as Windows x64 (`AUD-INFO-02`)** |
| **macOS Apple Silicon** (`aarch64-apple-darwin` -> `.dmg` + `.app.tar.gz`) | `.dmg` (`dmg-background.png`, `Entitlements.plist`) + `.app.tar.gz` | `WKWebView` | Native macOS global menu bar (`native_menu.rs`, `NATIVE_MENU_EVENT`) | USB serial (`/dev/cu.*`), WiFi OBD-II (`obd2_wifi`) (No J2534 PassThru or SocketCAN) | Spawns `open` on downloaded package (`mode: "package_opened"`) unless `TAURI_UPDATER_PUBKEY` enables signed `.app.tar.gz` auto-replace | **CI Built + Unit Audited (Native Runtime Unexecuted):** CI built bundle + Rust unit suites (`kivi-core/checksum/flashing/scanner`) | **Native `WKWebView`, macOS native menu actions, Apple code-signing & notarization (conditional on `APPLE_*` secrets) unexecuted on macOS host (`AUD-INFO-02`)** |
| **macOS Intel** (`x86_64-apple-darwin` -> `.dmg` + `.app.tar.gz`) | `.dmg` + `.app.tar.gz` | `WKWebView` | Native macOS global menu bar (`native_menu.rs`) | USB serial (`/dev/cu.*`), WiFi OBD-II (`obd2_wifi`) | Same as macOS `arm64` | **CI Built (Bundling & tsc/npm tests only on `x86_64-apple-darwin`):** Notice `build-desktop.yml:174` skips Rust `cargo test` on `x64` macOS runner (`matrix.os_name == 'macos-arm64'` only) | Same native `WKWebView`/signing caveats as `arm64`, plus CI skips `cargo test` step on `macos-x64` (`L0` test execution on `x64` Darwin) |
| **Browser Preview** (`Vite` static web bundle `dist/`) | Static SPA (`npm run build`) | Modern Chromium / Firefox / Safari | In-app `KiviMenuBar` (`!isTauri()`) | **Disabled / Unavailable** (no hardware I/O or native filesystem handle; browser FileReader / `localStorage` fallback) | Disabled (`APP_VERSION` display only) | **Chromium Playwright Verified (`8ff4b71`):** `12/12` `stage8_real_corpus_gui_e2e.py` + `6` viewport responsive suite (`0` errors) | Runs TS fallbacks (`xdfParser`, `memoryMapLocal`, `romIdentityLocal`) instead of Rust; no persistent desktop session blobs |

---

## 2. Published Release `v0.1.7` Artifacts & CI Evidence

GitHub Actions workflows verified for `v0.1.7` (`main` @ `8ff4b716d4946bbec6543923b9f6941672a27f10`):
- **CI Regression & Release Build Checks (`47381769897` & `47381789254`):** `8 / 8` jobs `completed / success`.
- **Published `v0.1.7` Release Assets (`10` assets):**

| Asset Filename | Target Platform | Exact Verified Size (Bytes) | Integrity Notes |
|---|---|---:|---|
| `kiviTuner_0.1.7_x64-setup.exe` | Windows x64 | `12,529,152` | Embeds 64-bit `kiviTuner.exe` + 32-bit `kivi-j2534-bridge-x86.exe` |
| `kiviTuner_0.1.7_x86-setup.exe` | Windows x86 | `10,720,256` | Embeds 32-bit `kiviTuner.exe` (native 32-bit J2534 FFI) |
| `kiviTuner_0.1.7_amd64.deb` | Debian / Ubuntu Linux | `11,861,636` | System `.deb` package |
| `kiviTuner-0.1.7-1.x86_64.rpm` | Fedora / RHEL Linux | `11,865,573` | System `.rpm` package |
| `kiviTuner_0.1.7_amd64.AppImage` | Portable Linux x86_64 | `89,102,840` | Portable image; supports in-place atomic self-update swap |
| `kiviTuner_0.1.7_aarch64.dmg` | macOS Apple Silicon | `10,901,443` | Drag-to-Applications disk image |
| `kiviTuner_0.1.7_aarch64.app.tar.gz` | macOS Apple Silicon Updater | `10,714,490` | Signed updater tarball (activated if CI key present) |
| `kiviTuner_0.1.7_x64.dmg` | macOS Intel | `11,317,245` | Drag-to-Applications disk image |
| `kiviTuner_0.1.7_x64.app.tar.gz` | macOS Intel Updater | `11,138,521` | Signed updater tarball (activated if CI key present) |
| `SHA256SUMS.txt` | All Targets | `916` | Generated by `publish-release` over downloaded workflow artifacts |

---

## 3. Signing, Updater Security, Crash Reporting & Operational Hygiene

1. **Conditional Code-Signing & Notarization (`build-desktop.yml`):**
   - macOS code-signing (`APPLE_CERTIFICATE`, `APPLE_SIGNING_IDENTITY`, `APPLE_API_KEY` / `APPLE_ID`) and `tauri-plugin-updater` artifact signing (`TAURI_UPDATER_PUBKEY`, `TAURI_SIGNING_PRIVATE_KEY`) are gated cleanly on repository secrets.
   - Windows builds use custom Rust setup (`kivi-win-setup`) with `--no-bundle`; no Authenticode `signtool` step runs in `build-desktop.yml`, meaning Windows SmartScreen prompts remain expected on unsigned public downloads (`AUD-INFO-02`).
2. **In-App Update Architecture (`src-tauri/src/updater.rs` & `kivi-win-setup`):**
   - `DOWNLOAD_IN_FLIGHT` and `SHUTTING_DOWN` atomic guards prevent duplicate installer downloads or mid-write session corruption.
   - Linux `.AppImage` updates use `.AppImage.bak` rollback protection (`replace_appimage_atomic`); Windows updates launch `--update --wait-pid <pid>` and wait cleanly while terminating all Tauri windows before file overwrite.
3. **Crash Reporting & Diagnostics (`AUD-P3-02`):**
   - **MISSING:** Neither `src-tauri/src/main.rs` nor `lib.rs` installs a custom `std::panic::set_hook` crash writer, minidump generator, or user crash-bundle exporter. Unhandled Rust panics log to stderr and terminate without persisting post-mortem diagnostics alongside `history.json`.
4. **Uninstall & Data Hygiene (`crates/kivi-win-setup`):**
   - `plan.rs` separates install directory (`AppData\Local\kiviTuner` or `Program Files\kiviTuner`) from user data directories (`user_data_dir` / `local_data_dir` / `custom_rulepack_exists`) so updates and `--update` flows preserve workspace sessions cleanly (`CurrentUser` vs `AllUsers`).
