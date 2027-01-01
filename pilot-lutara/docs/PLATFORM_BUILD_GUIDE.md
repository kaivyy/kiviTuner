# Platform Build Guide (`pilot-lutara`)

Reproducible build notes for the independent native `kiviTuner` workspace (`pilot-lutara/`), pinned to published `crates.io` `lutara = "=0.1.0-dev.10"` (`default-features = false`, `features = ["desktop-cpu", "visualization"]`).

Windows artifact checksums below remain historical. Qualify each platform independently before replacing test artifacts.

Use a clean checkout for the production lock guard. Run from the repository root with the release toolchain (Rust 1.100.1).

```sh
./scripts/check-lutara-pilot.sh --expect-lutara-version 0.1.0-dev.10
cargo clippy --locked --offline -j1 --manifest-path pilot-lutara/Cargo.toml --all-targets -- -D warnings
cargo test --locked --offline -j1 --manifest-path pilot-lutara/Cargo.toml --features hardware-sim-backend
```

## 1. Linux x64 (`x86_64-unknown-linux-gnu`)

Supported and runtime-qualified (headless bench + live Xvfb lifecycle).

```sh
RUSTFLAGS="--remap-path-prefix=$PWD=/src" \
  cargo +stable build --release --locked --offline -j1 \
  --manifest-path pilot-lutara/Cargo.toml
strip --strip-unneeded target/release/kivituner-lutara-pilot
```

Optional feature-gated `kivi-flashing` backend build:

```sh
cargo +stable test --locked --offline -j1 \
  --manifest-path pilot-lutara/Cargo.toml \
  --features hardware-sim-backend
```

Observed results (`e94242e`, `rustc 1.100.1`):
- Default stripped binary: `15,218,296 B` (`5` `ldd` entries: `linux-vdso.so.1`, `libgcc_s.so.1`, `libm.so.6`, `libc.so.6`, `/lib64/ld-linux-x86-64.so.2`).
- With `hardware-sim-backend`: `15,261,648 B` (`+43,352 B` delta).
- Path-remapped binary string check: `0` private host paths.

## 2. Windows x64 (`x86_64-pc-windows-gnu` / `x86_64-pc-windows-msvc`)

Cross-compiled and **linked** on Linux via `mingw-w64` (`scripts/build-windows-gnu.sh`, `lto = "thin"`, `codegen-units = 1`, static `libgcc`/`winpthread`, zero-dependency `build.rs` embedding icon + `VERSIONINFO` `0.1.16.0` + `PerMonitorV2` DPI manifest):

```sh
./pilot-lutara/scripts/build-windows-gnu.sh \
  --target-dir "$TMPDIR/kivituner-lutara-target" \
  --out native-test-release/kiviTuner-native-windows-x64.exe
```

Observed results (`56baece` initial Wine 10.0 baseline, subsequently verified on native Windows 11 Session `0` and Console Session `1` at `722e987` below; official `crates.io` `lutara = "=0.1.0-dev.8"`):
- Deliverable: `kiviTuner-native-windows-x64.exe` (`12,169,368 B`, `SHA-256 414d364c618105107dbb163162bec91ea754cdfff67254cabad8da3a9a85b193`, unsigned GNU portable release; NOT MSVC).
- PE DLL imports: built-in Windows OS DLLs only (zero `libgcc_s_seh-1.dll`, `libwinpthread-1.dll`, or `libstdc++-6.dll`).
- Wine 10.0 verification: `--headless-bench` exit `0` (`integrity_ok=true`, `vm_rss_kib=14,184`, `pss_kib=12,882`, Wine accounting), `--dump-ppm` exit `0` (`12` captures), Xvfb GUI smoke opened visible `1280x800` `kiviTuner` window at `t=2s` (`TERM` `RC=143`, no WM present).
- Status: `LINK VERIFIED`, `RUNTIME VERIFIED` (Wine 10.0 only), `OWNER ACCEPTANCE PENDING` (native Windows 10/11 PC and SmartScreen behavior not yet tested).

Native Windows MSVC build command (verified on native Windows 11, `rustc 1.100.1`, VS Build Tools 2022 `MSVC 14.44.35207`, Windows SDK `10.0.26100.0` `x64\rc.exe`, `KIVI_REQUIRE_WIN_RES=1`):

```powershell
cargo +1.100.1-x86_64-pc-windows-msvc build --release --locked --offline -j2 --manifest-path pilot-lutara\Cargo.toml
```

Observed native Windows 11 Session `0` & Console Session `1` results (`722e987` frameless fix, official `crates.io` `lutara = "=0.1.0-dev.8"`):
- MSVC deliverable (`722e987`): `kiviTuner-native-windows-msvc-x64.exe` (`14,865,920 B`, `SHA-256 75efa1d5192b7a25c938240b929f887b0ade1478ed794af97e4eb206765c15b1`, unsigned, `0.1.16.0`, `Windows GUI`, `.rsrc 0xA000`, `18` OS/UCRT/`VCRUNTIME140.dll` imports, `0` private path hits; only bare basename `kivituner_lutara_pilot.pdb`).
- GNU portable deliverable (`722e987`): `kiviTuner-native-windows-x64.exe` (`12,170,392 B`, `SHA-256 af08902ca02e2ebbb7ef2e9cfedd53c9fc3ab55f890fb2e5f893964657fa6ee5`, `13` unique OS DLLs only).
- Frameless titlebar fix (`722e987`): Console Session `1` v1 PNGs revealed a duplicate native OS titlebar above `kiviTuner`'s custom `32px` chrome in `pilot-lutara/src/windows.rs` (zero Lutara framework bug). Adding `window_decorations_for_id(...)` (`Custom` for ids `1..=13`, `Native` for detached windows `14..=16`) resolved it on both MSVC and GNU (`1280x800` exact client = window).
- Tests on native Windows 11 MSVC: `86/86` default pilot tests PASS (`26.00s` at `722e987`, incl. `window_decorations_prevent_duplicate_os_titlebars`; `hardware-backend`/`hardware-sim-backend` skipped on Windows due to transient DNS failure fetching uncached `winreg 0.56.0`/`serialport 4.10.1`, `89/89` verified on Linux), `534/534` unit + integration tests PASS across `kivi-checksum`, `kivi-core`, `kivi-defs`, and `kivi-telemetry` (includes `54/54` `--lib`, verified in Session `0` run).
- Paired 3-trial `--headless-bench` medians (pre-`722e987` Session `0`, `GPU = 0 B`): MSVC `first_frame_us=14,871`, `inc_tab_us=6,948`, `64m edit=23/undo=3/redo=2/save_as=90,302`, `10k scroll_p95=1,966`, `telemetry_20hz p95=20,159`; GNU `first_frame_us=19,377`, `inc_tab_us=7,613`, `64m save_as=263,351`, `10k scroll_p95=2,622`, `telemetry_20hz p95=37,372`.
- Session `0` `--trace` (6s bounded idle, pre-`722e987`): MSVC `WorkingSetPrivate=3.99 MiB` (`4,186,112 B`), GNU `4.01 MiB` (`4,202,496 B`), `GPU=0 B`, `self_redraws=1`.
- Console Session `1` live desktop (`722e987`, `1920x1080`, `96` DPI, `sidMatch: true`, `LAST_TASK_RESULT=0`, `RESIDUAL_TASKS=0`):
  - MSVC empty idle: `1` proc, `9` threads, `198` handles, `startup=365.5 ms`, `WorkingSetPrivate=12.25 MiB` (`12,845,056 B`), `PeakWS=27.76 MiB`, `10s` idle `CPU delta=0.00 ms`, `GPU=0 B`, `Escape` keeps window open, `ExitCode=0`, `window_state=true`.
  - GNU empty idle: `1` proc, `9` threads, `199` handles, `startup=169.3 ms`, `WorkingSetPrivate=12.18 MiB` (`12,775,424 B`), `PeakWS=27.62 MiB`, `10s` idle `CPU delta=0.00 ms`, `GPU=0 B`, maximize/restore OK, `ExitCode=0`, `window_state=true`.
  - MSVC interactive workflow: loaded 7-map `Main Fuel Injection`, `+0.25` edits (`12.00 -> 12.50`, `Undo (2)`, `CRC 0x80DF710D (edited)`), `Ctrl+Z` undo (`12.50 -> 12.00`, `Undo (0) Redo (2)`, `CRC 0xC84A44F6`), `Ctrl+K`/`F1`/`Ctrl+,`/`Ctrl+B`/`Ctrl+O`/`Ctrl+S`/`Escape`, resize (`1040x700,1440x860,1280x800`), maximize (`1936x1048`), minimize (`WorkingSetPrivate` trimmed to `24 KiB`), restore (`1280x800`), populated `Pop Out` detached window (`876x604`, `2 -> 1` HWNDs), `ExitCode=0`.
  - Read-only installed Tauri `v0.1.15` reference (v1 run, **auto-reopened 2 prior owner ROM tabs**, not identical-content): `7` procs (`1` + `6` WebView2), `149..161` threads, `2,961..3,189` handles, `WorkingSetPrivate=304.87 MiB` init / `202.07 MiB` settled, `PeakWS=1,322.81 MiB`, `10s` idle `CPU delta=781.25 ms`, `GPU Shared=57.40 MiB`, `ExitCode=0`.
- Pixel parity: Session `1` frameless idle `01-msvc-welcome-idle.png` vs `09-gnu-welcome-idle.png` byte-identical (`SHA-256 65b3e7ebdcfdad2731ffa87e86ecad0e96b171cbf51eb0d46427838bad677f5b`); Session `0` MSVC vs GNU `12/12` `max_rgb_delta=0`; GNU vs Wine 10.0 `4/4` `max_rgb_delta=0`.
- Status: `LINK VERIFIED`, Session `0` & Console Session `1` `desktop-cpu` `RUNTIME VERIFIED`, `OWNER ACCEPTANCE PENDING` (Windows DX12 `desktop-gpu` remains open separately).

Config path resolution on Windows (`src/workspace_persist.rs`):
- Override: `KIVITUNER_STATE_DIR`
- Primary: `%APPDATA%\kivituner-pilot\workspace-v1.cfg`
- Fallback: `%LOCALAPPDATA%\kivituner-pilot\workspace-v1.cfg`

## 3. Linux x64 AppImage Packaging

Packaged via `scripts/build-linux-appimage.sh` using official `AppImage/type2-runtime` (`runtime-x86_64`, `944,632 B`, `SHA-256 617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46`):
- Stripped binary (`lto = "thin"`): **`14,342,312 B`** (`SHA-256 82a222b22c579cc75c62b45f6820173a7d82c53dc4b22252ab0973c91fa59111`, `-875,984 B` vs prior `15,218,296 B`, `5` OS `ldd` libs, `0` private paths, `gitleaks` clean).
- Optional `hardware-sim-backend` stripped binary delta: **`+22,448 B`** (`14,364,760 B`).
- Deliverable: `kiviTuner-native-linux-x64.AppImage` (`6,314,488 B`, `SHA-256 c6bf2aac0be51a523fe0c132491396ca32dce5f8d26972293a897a1c3cd8599e`).
- Verified: `--appimage-extract`, direct FUSE launch (`timeout 90`, exit `0`, zero stderr), `3x --appimage-extract-and-run --headless-bench`, and Xvfb lifecycle (`WM_DELETE_WINDOW`, `5/5 windowclose`, `8s` idle `0` delta). Status: `LINK VERIFIED`, `RUNTIME VERIFIED` (Linux FUSE/extract-and-run/Xvfb), `OWNER ACCEPTANCE PENDING`.

## 4. macOS (`aarch64-apple-darwin` / `x86_64-apple-darwin`)

- **Published `crates.io` `lutara-platform 0.1.0-dev.10`:** still **BLOCKED** (`compile_error!` due to `dispatch 0.2.0` lacking MIT copyright/permission notice).
- **Isolated local Lutara candidate (`fix/macos-desktop-cpu-winit31` @ `e0e9cd0`):** upgrades `winit` to `=0.31.0-beta.5` (`dispatch2 v0.3.1`, zero `dispatch v0.2`), passes `aarch64-apple-darwin` and `x86_64-apple-darwin` compile checks (`cargo check`) against `pilot-lutara` and passes `85/85` Linux pilot tests.
- **DMG packaging script (`scripts/build-macos-dmg.sh`):** verified via `--dry-run` for `arm64` and `x64`. Status: candidate `COMPILE VERIFIED`, `.dmg` artifact `BLOCKED` (no macOS/Xcode build host present; no fake `.dmg` fabricated).
