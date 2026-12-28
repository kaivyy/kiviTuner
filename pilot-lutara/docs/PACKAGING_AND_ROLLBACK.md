# Local Packaging, Coexistence & Rollback Readiness (`pilot-lutara`)

This procedure documents local packaging and safe coexistence between the production Tauri v2 application (`main`) and the independent native `pilot-lutara` binary (`migration/lutara`).
No public installers, auto-updates, or production executable replacements are executed during this milestone.

## 1. Independent Build & Runtime Identity

| Aspect | Production Tauri (`main`) | Native Candidate (`pilot-lutara`) |
| --- | --- | --- |
| Source location | `src/`, `src-tauri/`, `crates/` | `pilot-lutara/` (standalone `[workspace]`) |
| Executable name | `kiviTuner` (production bundle) | `kivituner-lutara-pilot` (separate name) |
| Config directory | Tauri OS app data dir | `$KIVITUNER_STATE_DIR` or `$XDG_CONFIG_HOME/kivituner-pilot/workspace-v1.cfg` |
| Version display | `v0.1.16` | `v0.1.16` UI / `0.1.0` pilot crate on `lutara = "=0.1.0-dev.8"` |
| Icons | Root `assets/kivi-mark*.rgba` | Embedded read-only via `include_bytes!` |
| Network / HW runtime | Enabled in production build | Excluded (`desktop-cpu`, `visualization`, `0` network/HW crates) |

## 2. Portable Local Bundle Layout

```text
kivituner-native-portable/
  kivituner-lutara-pilot   (stripped release binary, 5 Linux shared libs)
  README.txt               (offline/simulator safety notice + version pin)
  LICENSE                  (GPL-3.0-or-later)
```

Startup & shutdown behavior:
- Clean launch with zero existing config directory initializes default Carbon Dark layout without panicking.
- Corrupt or mismatched `schema_version` in `workspace-v1.cfg` falls back cleanly to defaults.
- Atomic temp-write + rename prevents half-written config, `.kiviproj`, `.bin`, `.hex`, `.s37`, `.asc`, or `.jsonl` outputs on crash.
- Pending edits in open documents trigger `UnsavedChanges` modal before close (`Keep Editing` / `Save As & Continue` / `Revert & Continue` / `Discard & Continue`).

### Offline Update Manifest Verification (`src/updater_model.rs`)

- Validates local JSON manifests (`version`, `channel`, 64-hex `sha256`, 128-hex `signature_hex`, `min_project_schema`, `notes`) with a strict `64 KiB` payload limit.
- Rejects malformed JSON, invalid semver, missing channel, bad SHA-256 or Ed25519 signature metadata, and downgrades (`offered < current`).
- Zero live network access: `Check Online (Disabled)` stays locked until Phase 6C distribution and signing infrastructure approval.

## 3. Compatibility & Coexistence

- `.kiviproj` v1 manifests saved by `pilot-lutara` preserve `format_version = 1`, `rom_label`, `base_address`, RFC 4648 Base64 `original_rom_b64`, delta `commits`, `maps`, and optional `savepoints_json` (`#[serde(default)]`). Existing v1 projects without `savepoints_json` load cleanly.
- File associations remain owned by production Tauri until explicit Phase 6C cutover approval.
- Running both binaries simultaneously never collides on config paths, lockfiles, or source ROM files (source ROM overwrite is refused at runtime even with overwrite toggled).

## 4. Rollback Procedure

1. Keep production Tauri `main` (`f255118`) and its installed package untouched.
2. To revert from the native candidate, simply close `kivituner-lutara-pilot` and launch the production Tauri executable; no root manifests, database migrations, or ROM source files are altered by `pilot-lutara`.
3. Optionally remove `$XDG_CONFIG_HOME/kivituner-pilot/` to reset native preferences without affecting Tauri state.

## 5. Remaining Phase 6C Release Gates

- Signed OS installers (`.AppImage`/`.deb`/`.msi`/`.dmg`), OS metadata/resource manifests, and file-association registration.
- Native desktop qualification on Linux Wayland/X11 DRI3 (note: upstream `winit 0.30.13` X11 `GetGeometry` `BadDrawable` panic reproduces on Xvfb `xdotool windowclose`, `APP_EXIT=101`), Windows Console Session `1+` DX12, and macOS Apple Silicon Metal.
- Phase 6B-6B/6B-6C physical hardware verification and explicit owner cutover approval.

## Pre-`0.1.0-dev.8` Update (`a782d42`, candidate Lutara `8937580`)

- **Remapped stripped binary:** `14,949,416 B` (`-58,488 B` vs Closure `15,007,904 B`), `SHA-256 b9d659abd8fe09797d32a73b8eda6cadbadd76dbf3789204356f2097e523f24e`, `5` `ldd` libs, `ZERO_PRIVATE_PATHS_IN_BINARY`.
- **Honest offline updater status:** `updater_model.rs` validates structure + SHA-256 via `kivi_core::hash::compute_hashes` with `signature_crypto_verified: false` (no Ed25519 crate in `Cargo.lock`). UI banner explicitly states `"signature NOT cryptographically verified offline; live updates disabled"`.
- **X11 close-path fix status:** Fixed in local Lutara `dev` (`cd8dc24` / `8937580`); zero-patch candidate `pilot-lutara` passed `5/5 xdotool windowclose` and `8s windowclose` exit `0`. Published `lutara = "=0.1.0-dev.7"` remains pinned until an authorized `0.1.0-dev.8` release.

## `0.1.0-dev.8` Local Preflight Binary & Audit (`087b368`)

- **Remapped stripped binary (`087b368`, `=0.1.0-dev.7`):** `14,959,392 B` (`14.27 MiB`, `+9,976 B` vs `a782d42`), `SHA-256 1f79c3d3af55360680335022aabc2daa9901ede0080ab0ee6a5637794e6abfd9`, `5` `ldd` libs, `ZERO_PRIVATE_PATHS_IN_BINARY`, `gitleaks` `no leaks found`.
- **Refreshed RustSec audit (`bc59f0e1`, `2026-12-24`, `1,691` advisories):** `0` vulns / `1` allowed unmaintained (`ttf-parser 0.25.1`) on clean `087b368` `Cargo.lock` (`257` deps). `cargo-deny` (using Lutara's `deny.toml`): `advisories ok, sources ok` (expected license/wildcard rejections strictly on local `GPL-3.0-or-later` `kivi-*` path crates).

## Published `crates.io` `=0.1.0-dev.8` Binary & Lifecycle

- **Remapped stripped binary (`=0.1.0-dev.8`):** `15,014,680 B` (`14.32 MiB`, `+55,288 B` vs `087b368` on `=0.1.0-dev.7` with `FB-1`/`FB-2`/`FB-3` adopted), `SHA-256 aa560aee307c4d4f0e1663a527fb7434b98aed01b014c7adc9bf813803ff9c5a`, `5` `ldd` libs, `ZERO_PRIVATE_PATHS_IN_BINARY`, `gitleaks` `no leaks found`.
- **X11 close-path fix live on `crates.io`:** `WM_DELETE` exit `0`, `Escape` exit `0`, `5/5 xdotool windowclose` exits `[0, 0, 0, 0, 0]`, `8s windowclose` exit `0` (`released=True`).
- **Rollback anchor:** Revert to `7ac0255` (`=0.1.0-dev.7`) or production Tauri `main` (`f255118`).

## Final Native Test Build & Ed25519 Updater Readiness (`e94242e`)

- **Real Ed25519 Minisign verification:** `updater_model.rs` now uses `minisign-verify = "0.3.0"` over canonical manifest metadata + SHA-256 digest (`signature_crypto_verified: true` only on valid Ed25519 signature against pinned `TEST-ONLY SYNTHETIC` key; live network downloads remain disabled).
- **OS config directories:** `workspace_persist.rs` supports `KIVITUNER_STATE_DIR`, Windows `%APPDATA%`/`%LOCALAPPDATA%` (`kivituner-pilot`), macOS `~/Library/Application Support` (`kivituner-pilot`), and Linux `$XDG_CONFIG_HOME`/`~/.config` (`kivituner-pilot`) with `sync_all()` atomic saves (`LegacyPrefsImport` gated `#[cfg(test)]`).
- **Historical Linux x64 ZIP build (`e94242e`):** `15,218,296 B` stripped (`SHA-256 b177034fc2ae5ffee53d0823044ee3f20132fc47587d5aaa764583ba8391af90`, `5` `ldd` libs, `0` private paths, `gitleaks` clean, `hardware-sim-backend` delta `+43,352 B`). Packaged into `kiviTuner-native-linux-x64.zip` (`6,018,331 B`) inside `kiviTuner-Native-Final-Migration-Test-Kit.zip` (`6,110,072 B`, `19` entries, `SHA-256 4cc2b7dacff075ca48b178a9d03a4d424a297653c0369ef6d903e5aaba961b7a`).

## Cross-Platform Native Standalone Test Release (`70ced94`, `56baece`)

Milestone status: **PARTIAL** (Windows x64 `.exe` and Linux x64 `.AppImage` built and verified on official published `crates.io` `lutara = "=0.1.0-dev.8"`; macOS `.dmg` artifacts blocked pending a macOS/Xcode build host).

Deliverables in `native-test-release/`:
- `kiviTuner-native-windows-x64.exe` (`12,170,392 B`, `SHA-256 af08902ca02e2ebbb7ef2e9cfedd53c9fc3ab55f890fb2e5f893964657fa6ee5`, `722e987`): unsigned MinGW-w64 GNU portable release (`lto = "thin"`), embedded icon + `VERSIONINFO` `0.1.16.0` + `PerMonitorV2` DPI manifest, OS DLLs only. Wine 10.0, native Windows 11 Session `0` (pre-`722e987`), and Console Session `1` frameless idle `RUNTIME VERIFIED` (`12.18 MiB` `WorkingSetPrivate`, `0.00 ms` 10s idle CPU, `GPU = 0 B`, `ExitCode = 0`); `OWNER ACCEPTANCE PENDING`.
- `kiviTuner-native-linux-x64.AppImage` (`6,314,488 B`, `SHA-256 c6bf2aac0be51a523fe0c132491396ca32dce5f8d26972293a897a1c3cd8599e`, `56baece`): Type-2 AppImage wrapping `14,342,312 B` stripped binary (`5` OS `ldd` libs, `hardware-sim-backend` delta `+22,448 B`). Direct FUSE, `3x --appimage-extract-and-run --headless-bench`, and Xvfb lifecycle `RUNTIME VERIFIED`.
- `kiviTuner-Native-Test-Materials.zip` (`4,184,409 B`, `SHA-256 04ea23c150bc65ebe38b0ca5b07687987a04fca7265b9c87501a805e1d2632ee`): supplementary materials only (`18` synthetic fixtures, `31` lossless PNG screenshots including `6` native Windows 11 Session `0` + `10` frameless Session `1` captures; no Tauri/personal screenshots, licenses, guides, `SHA256SUMS.txt`).
- `kiviTuner-native-windows-msvc-x64.exe` (`14,865,920 B`, `SHA-256 75efa1d5192b7a25c938240b929f887b0ade1478ed794af97e4eb206765c15b1`, `722e987`): unsigned native Windows 11 MSVC release (`18` OS/UCRT/`VCRUNTIME140.dll` imports, `0` private paths, `86/86` pilot + `534/534` core domain tests, `12/12` `max_rgb_delta=0` vs GNU pre-`722e987`, Session `0` + Console Session `1` frameless GUI `RUNTIME VERIFIED`, `ExitCode = 0`). Installed production Tauri `v0.1.15` (`27,146,240 B`, `32` DLLs + external `WebView2 159.0.4402.78`) verified intact read-only (v1 idle reference reopened 2 prior owner ROM tabs; excluded from ZIP).
- `RELEASE-TEST-NOTES.md` and `SHA256SUMS.txt` (`unzip -t`, `sha256sum -c`, privacy/em-dash scan, and `gitleaks dir` clean).
- macOS (`arm64`/`x64`): **not fabricated** (`build-macos-dmg.sh --dry-run` verified; isolated Lutara candidate `e0e9cd0` `COMPILE VERIFIED` from Linux with `winit 0.31.0-beta.5` / `dispatch2 0.3.1`). See [PLATFORM_BUILD_GUIDE.md](PLATFORM_BUILD_GUIDE.md).
