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

Compile-checked on Linux host (`cargo +stable check --locked --offline --target x86_64-pc-windows-gnu`: PASS, `0` errors, `54.19s`).

Release cross-linking from Linux requires `mingw-w64` (`x86_64-w64-mingw32-dlltool` and import libraries) for `windows-sys v0.61.2`. On a host lacking `mingw-w64`, build natively on Windows with MSVC or GNU toolchain:

```powershell
cargo +stable build --release --locked --manifest-path pilot-lutara\Cargo.toml
```

Config path resolution on Windows (`src/workspace_persist.rs`):
- Override: `KIVITUNER_STATE_DIR`
- Primary: `%APPDATA%\kiviTuner\workspace-v1.cfg`
- Fallback: `%LOCALAPPDATA%\kiviTuner\workspace-v1.cfg`

## 3. macOS (`aarch64-apple-darwin` / `x86_64-apple-darwin`)

Currently **BLOCKED upstream**: `lutara-platform 0.1.0-dev.8` (`src/lib.rs:10-14`) enforces:

```rust
compile_error!("The desktop-cpu profile is approved for Linux and Windows only.");
```

Reason: `dispatch 0.2.0` lacks the MIT copyright and permission notice required by Lutara's license policy. No macOS binary should be fabricated until upstream resolves or replaces that dependency.
