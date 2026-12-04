# Desktop Release Readiness Report — `kiviTuner` `v0.1.6` (Stage 11)

- **Date:** `2026-12-04`
- **Target Repository:** `kiviTuner` (`main` @ `3ed1c8dc75b0f6a34435d1c91f1a6d9291b3bf31` + Wave S1/S2 & Post-Wave S1 working tree)
- **App Identifier / Version:** `com.kivituner.app` / **`0.1.6`** ([`package.json`](../../../package.json#L4), [`src-tauri/tauri.conf.json`](../../../src-tauri/tauri.conf.json#L4), [`kivituner-setup`](../../../packaging/linux/kivituner-setup#L30))
- **Audit Standard:** Honest cross-platform verification distinguishing **Locally Verified**, **Cross-Language Payload Verified**, **CI Workflow Defined Only (Unexecuted Here)**, and **Not Run / Physical Hardware Excluded**.

---

## 1. Host Environment & Packaging Tool Availability (Linux Audit Host)

Verified directly on the Linux build workstation:

| Tool / Runtime | Status on Audit Host | Notes |
|---|---|---|
| `rustc` / `cargo` | Available (`$CARGO_HOME/bin/...`) | Release ELF built & debug test suite executed serially |
| `node` / `npm` | Available (`/usr/bin/node`, `/usr/bin/npm`) | Vite + TypeScript `5.7.3` + `718` Node tests executed |
| `python3` / `playwright` | Available (`/usr/bin/python3`, `/usr/local/bin/playwright`) | Chromium headless audits (`24/24` + `12/12`) executed over `dist/` |
| `dpkg-deb` | Available (`/usr/bin/dpkg-deb`) | System `.deb` packager installed |
| `rpmbuild` / `makensis` / `appimagetool` | **NOT_INSTALLED** | Not invoked locally; owned by GitHub Actions runners (`.github/workflows/build-desktop.yml`) |
| Windows / macOS GUI hosts | **NOT_AVAILABLE** | Zero Windows WebView2 or macOS WKWebView runtime execution on this Linux host |
| Physical ECU / J2534 / OpenPort / Ostrich | **NOT_ATTACHED** | `0` physical hardware operations performed |

---

## 2. Per-Platform Verification Matrix

| Platform & Target | Build | Package / Installer | Install / Upgrade Logic | GUI / Runtime | Physical ECU / Bus |
|---|---|---|---|---|---|
| **Linux (`x86_64`)** | **`LOCAL_HOST_VERIFIED`**: `cargo build --release --bin kivituner` -> `36 MiB` ELF; `vite build` (`0` warnings, `FloatingWindow` `421.22 kB`, `index` `164.66 kB`) | **`LOCAL_HOST_VERIFIED` (Assets & Scripts)** / **`CI_DEFINED` (Bundle)**: `.desktop` (`com.kivituner.app.desktop`), MIME XML (`kivituner-mime.xml`), `deb-{postinst,postrm,prerm,desktop.hbs}` present; `.deb`/`.rpm`/`.AppImage` bundling configured in `build-desktop.yml` (`appimagetool`/`rpmbuild` absent on host) | **`LOCAL_HOST_VERIFIED`**: `packaging/linux/test_kivituner_setup.py -v` **`4/4 OK`** (AppImage/deb install, upgrade `v0.1.2 -> v0.1.3`, `SHA256SUMS.txt`, preserves `~/.local/share/com.kivituner.app` & `~/.config/com.kivituner.app`); `kivituner-setup --self-check` **`OK`** | **`LOCAL_HOST_VERIFIED` (Web UI + Rust Backend)**: Chromium Playwright baseline **`24/24 true`** + Stage 8 real-corpus E2E **`12/12 true`** (`0` console/page errors, `1440x900`/`900x560`/`640x480`), plus Rust Tauri command/state E2E & PTY loopback tests (**headless GTK/WebKitGTK native shell window not launched**) | **`UNVERIFIED` (`0` live ops)**: `12/12` Seed-Key `verified_for_live_hardware: false`; hardware kernel sessions block non-mock writes (`tx == 0`) |
| **Windows (`x64` + `x86` J2534 bridge)** | **`CI_WORKFLOW_DEFINED_ONLY`**: `windows-latest` job in `.github/workflows/build-desktop.yml` (`x86_64-pc-windows-msvc` + `i686-pc-windows-msvc` for `kivi-j2534-bridge`) | **`CROSS_LANG_PAYLOAD_VERIFIED` (Offline) + `CI_WORKFLOW_DEFINED_ONLY` (NSIS)**: `test_build_win_payload.py -v` **`1/1 OK`** (`build_win_payload.py` builds `KIVIPKG1` -> verified via `kivi-win-setup::payload_roundtrip_extracts_files_and_verifies_sha256` with `CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu`); `makensis` not run locally | **`OFFLINE_UNIT_VERIFIED` (`kivi-win-setup`)**: `installer_core_test` verifies `/S`, `/D=...`, `--mode`, `--uninstall`, SHA-256 verification & path-traversal rejection in temporary dirs; Windows Registry/Elevation/Explorer shell untested on Linux | **`NOT_RUN_ON_THIS_HOST`**: Live Windows `WebView2`, UAC elevation, and 32-bit `kivi-j2534-bridge` IPC runtime unexecuted | **`UNVERIFIED`**: Zero physical J2534 DLLs (`Tactrix OP20PT32.dll`, etc.) loaded or tested |
| **macOS (`aarch64` ARM64 + `x86_64`)** | **`CI_WORKFLOW_DEFINED_ONLY`**: `macos-latest` matrix in `.github/workflows/build-desktop.yml` (`aarch64-apple-darwin` & `x86_64-apple-darwin`); `48` native menu IDs audited in prior release baseline | **`CI_WORKFLOW_DEFINED_ONLY`**: `.dmg` / `.app` target via `tauri.conf.json` (`tauri-action`); zero macOS code-signing or notarization credentials in repo | **`NOT_RUN_ON_THIS_HOST`**: `.dmg` mount & `/Applications` copy unexecuted on Linux | **`NOT_RUN_ON_THIS_HOST`**: Live `WKWebView` window lifecycle & native macOS menu unexecuted | **`UNVERIFIED`**: Zero macOS serial/J2534/FTDI adapter testing |

---

## 3. Packaging, Asset & Bundle Integrity Findings

1. **Test Code Strictly Excluded from Production Bundles:**
   - Static import grep across `src/` and `index.html` confirmed **`0` imports of `*.test.ts`** in runtime source.
   - `vite.config.ts` bundles solely from `index.html` -> `src/main.tsx`; `dist/` contains zero test files (`97` `src/**/*.test.ts` files are excluded by tree-shaking and Tauri bundles only `dist/` + the Rust executable).
2. **Version Parity Across Tooling & Installers:**
   - `package.json` (`0.1.6`), `src-tauri/tauri.conf.json` (`0.1.6`), and `packaging/linux/kivituner-setup` (`FALLBACK_VERSION = "0.1.6"`) match cleanly.
   - `Cargo.toml` (`workspace.package.version` inherited by crates including `kivi-win-setup`) and desktop bundle targets (`.deb`, `.rpm`, `.AppImage`, `nsis`, `.dmg`, `.app`) align with `com.kivituner.app`.
3. **Production Frontend Bundle Health (`npm run build`):**
   - `tsc --noEmit` -> **`0` errors**.
   - Vite production output: **`0` chunk-size warnings** (`FloatingWindow` `421.22 kB`, `App` `273.02 kB`, `ecu-domain` `232.31 kB`, `index` `164.66 kB`, `CalibrationWorkbenchModal` `155.23 kB`, `FlashPanel` `136.53 kB`, CSS `61.12 kB`).
4. **Clippy & Static Hygiene:**
   - `cargo clippy -j 1 --workspace --lib --bins`: **`0` warnings in `kivituner`**, **`0` warnings in `kivi-flashing`**, **`0` warnings in `kivi-protocol`**, **`0` new warnings** in Stage 3–9 edits; only `10` pre-existing lint warnings remain in `kivi-scanner`.

---

## 4. Release Scope Recommendation

- **`READY_FOR_OFFLINE_BENCH_ANALYSIS_RELEASE`:** The offline ECU calibration workbench (ROM ingestion, HEX/SREC/Raw import, XDF parsing/hydration/compatibility, Blind V3 discovery & confirmation caps, EPROM/word-swap/BSL utilities, diff/undo/savepoints, `.bin`/`.xdf`/`.ols`/`.hex`/`.s37` export, and Indonesian documentation) is verified cleanly across synthetic fixtures, real corpus stress suites, headless Chromium E2E, and Linux/Windows payload packaging checks.
- **Explicit Release Caveat (`UNVERIFIED_ON_LIVE_HARDWARE_AND_NON_LINUX_GUI`):**
  1. Do **not** market or enable live ECU flashing / Seed-Key hardware unlock (`12/12` algorithms remain `verified_for_live_hardware: false` and blocked fail-closed).
  2. GitHub Actions `.github/workflows/build-desktop.yml` runners on native `windows-latest` and `macos-latest` are required to produce and smoke-test signed/installable Windows `.exe` (NSIS + J2534 bridge) and macOS `.dmg`/`.app` artifacts before public multi-OS binary distribution.
