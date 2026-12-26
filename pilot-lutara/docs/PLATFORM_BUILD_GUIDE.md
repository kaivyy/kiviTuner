# Platform Build Guide (`pilot-lutara`)

Reproducible build notes for the independent native `kiviTuner` workspace (`pilot-lutara/`), pinned to published `crates.io` `lutara = "=0.1.0-dev.8"` (`default-features = false`, `features = ["desktop-cpu", "visualization"]`).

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

Observed results (`56baece`, official `crates.io` `lutara = "=0.1.0-dev.8"`):
- Deliverable: `kiviTuner-native-windows-x64.exe` (`12,169,368 B`, `SHA-256 414d364c618105107dbb163162bec91ea754cdfff67254cabad8da3a9a85b193`, unsigned GNU portable release; NOT MSVC).
- PE DLL imports: built-in Windows OS DLLs only (zero `libgcc_s_seh-1.dll`, `libwinpthread-1.dll`, or `libstdc++-6.dll`).
- Wine 10.0 verification: `--headless-bench` exit `0` (`integrity_ok=true`, `vm_rss_kib=14,184`, `pss_kib=12,882`, Wine accounting), `--dump-ppm` exit `0` (`12` captures), Xvfb GUI smoke opened visible `1280x800` `kiviTuner` window at `t=2s` (`TERM` `RC=143`, no WM present).
- Status: `LINK VERIFIED`, `RUNTIME VERIFIED` (Wine 10.0 only), `OWNER ACCEPTANCE PENDING` (native Windows 10/11 PC and SmartScreen behavior not yet tested).

Native Windows MSVC build command (not executed on Linux host):

```powershell
cargo +stable build --release --locked --manifest-path pilot-lutara\Cargo.toml
```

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

- **Published `crates.io` `lutara-platform 0.1.0-dev.8`:** still **BLOCKED** (`compile_error!` due to `dispatch 0.2.0` lacking MIT copyright/permission notice).
- **Isolated local Lutara candidate (`fix/macos-desktop-cpu-winit31` @ `e0e9cd0`):** upgrades `winit` to `=0.31.0-beta.5` (`dispatch2 v0.3.1`, zero `dispatch v0.2`), passes `aarch64-apple-darwin` and `x86_64-apple-darwin` compile checks (`cargo check`) against `pilot-lutara` and passes `85/85` Linux pilot tests.
- **DMG packaging script (`scripts/build-macos-dmg.sh`):** verified via `--dry-run` for `arm64` and `x64`. Status: candidate `COMPILE VERIFIED`, `.dmg` artifact `BLOCKED` (no macOS/Xcode build host present; no fake `.dmg` fabricated).
