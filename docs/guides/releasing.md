# Release Process

Regular commits pushed to `main` or feature branches do not run the desktop installer workflow. You can push development commits freely until the codebase is ready to ship.

A build runs in [build-desktop.yml](../../.github/workflows/build-desktop.yml) only when you push a version tag matching `v*` or trigger `Run workflow` manually from the GitHub Actions tab.

## Release Workflow Behavior

| Trigger | Release State | Platform Builds Run | Auto-Publish Behavior |
|---|---|---|---|
| Push to `main` or feature branch | None | None | Does not run CI installer builds |
| Manual `workflow_dispatch` | Draft Release | All 5 OS targets | Stays `Draft` after upload so you can test artifacts safely |
| Annotated tag push (`v*`) | Public Release (`latest`) | All 5 OS targets | `publish-release` marks the release public and `latest` only when all 5 build jobs succeed |

## Step-by-Step Version Release

1. Update the version string consistently across the workspace manifests and release constants:
   - `Cargo.toml` under `[workspace.package]` (`version = "X.Y.Z"`)
   - `src-tauri/tauri.conf.json` (`"version": "X.Y.Z"`)
   - `package.json` (`"version": "X.Y.Z"`, plus `npm install --package-lock-only`)
   - `src/lib/tauriRuntime.ts` (`export const APP_VERSION = 'X.Y.Z';`)
   - `crates/kivi-win-setup/src/ui_html.html` (`ver-pill`), `packaging/linux/kivituner-setup` (`FALLBACK_VERSION`), `packaging/macos/install.sh` + `packaging/macos/test_install_macos.py`, and `src/components/workspace/blindDraftWorkflowModel.ts` (`generator_version`)
   - Release badge in [README.md](../../README.md) (`release-vX.Y.Z`) and [docs/guides/how-to-use-id/](how-to-use-id/README.md)
2. Move finalized items in [CHANGELOG.md](../../CHANGELOG.md) from `[Unreleased]` into a dated `[X.Y.Z] - YYYY-MM-DD` section.
3. Run the local pre-release verification suite:
   ```bash
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test -p kivi-core -p kivi-checksum -p kivi-defs -p kivi-physics -p kivi-formats -p kivi-telemetry -p kivi-flashing -p kivi-protocol -p kivi-j2534-bridge -p kivituner
   python3 packaging/macos/test_install_macos.py -v
   python3 packaging/linux/test_kivituner_setup.py -v
   npx tsc --noEmit
   npm test
   npm run build
   ```
4. Commit the version bump and changelog update, then push to `main`:
   ```bash
   git add Cargo.toml src-tauri/tauri.conf.json package.json CHANGELOG.md
   git commit -m "chore(release): prepare vX.Y.Z"
   git push origin main
   ```
5. Create and push an annotated version tag:
   ```bash
   git tag -a vX.Y.Z -m "kiviTuner vX.Y.Z"
   git push origin vX.Y.Z
   ```

## Pipeline Stages on Tag Push

1. `prepare-release` creates or reuses a single Draft Release matching the pushed tag and passes its `release_id` downstream so parallel build runners never race.
2. In parallel with packaging, `verify-release-gate` runs on `ubuntu-22.04` (using an isolated `release-verify-linux` Rust cache) to execute TypeScript (`tsc --noEmit`), Vitest (`npm test`), Rust workspace/Tauri integration tests, and Python/shell installer verification once instead of duplicating those test compiles across all 5 release runners.
3. Five `build-tauri` runners compile and package `--release` targets in parallel with per-target isolated `rust-cache` keys (`release-${{ matrix.os_name }}`), producing Windows x64 (`*-setup.exe` via `kivi-win-setup` with bundled `kivi-j2534-bridge-x86.exe` payload and embedded `icon.ico`), Windows x86 (`*-setup.exe`), Linux x86_64 (`.deb`, `.rpm`, `.AppImage`, plus standalone `kivituner-setup`), macOS Apple Silicon (`.dmg`, `.app.tar.gz`, plus native `install.sh` smoke check), and macOS Intel (`.dmg`, `.app.tar.gz`). `.msi` packages are intentionally omitted on Windows. When `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_UPDATER_PUBKEY` repository secrets are set, `tauri-action` also signs non-Windows updater bundles using [tauri.updater.conf.json](../../src-tauri/tauri.updater.conf.json).
4. `publish-release` aggregates artifact digests into `SHA256SUMS.txt`, uploads it to the release for in-app update verification (`Help -> Check for Updates...`), transitions the release from `Draft` to public, and marks it as the repository `latest` release only after `verify-release-gate` and all five `build-tauri` jobs pass.

If any platform fails before bundling, `publish-release` stays skipped and the partial release remains a `Draft` until fixed and re-tagged.

## Signing Keys, Notarization & Auto-Update Security

- **Keep all private keys outside the repository and CI logs:** Never commit `.key`, `.pfx`, `.p12`, `.p8`, or signing passwords. Configure CI secrets only in GitHub Repository Settings -> Secrets and variables -> Actions.
- **Tauri Updater keys:** Generate an Ed25519 updater keypair locally (`npx tauri signer generate -w ~/.tauri/kivituner.key`), store the private key and password as `TAURI_SIGNING_PRIVATE_KEY` / `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, and set `TAURI_UPDATER_PUBKEY` so [build-desktop.yml](../../.github/workflows/build-desktop.yml) injects the public key into the temporary updater config at build time.
- **macOS codesign & notarization:** Set `APPLE_CERTIFICATE` (base64 `.p12`), `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, plus App Store Connect API credentials (`APPLE_API_KEY`, `APPLE_API_ISSUER`, `APPLE_API_KEY_PATH`) or `APPLE_ID`/`APPLE_PASSWORD`/`APPLE_TEAM_ID` for automated `notarytool` submission. Without those secrets, `.dmg` / `.app` artifacts remain unsigned and users should install via [packaging/macos/install.sh](../../packaging/macos/install.sh) (`SHA256SUMS.txt`-verified, quarantine-free).
- **Windows code signing:** Configure a Windows code-signing certificate secret/HSM in CI or local Windows SDK `signtool.exe` when shipping signed `-setup.exe` builds; do not claim Windows Authenticode signing is active until verified with `signtool verify /pa`.
- **In-app update & upgrade preservation:**
  - Every platform preserves user projects, custom Blind V3 rulepacks (`kivi_custom_rules.json` and `rulepack_custom_v3.json`), sanitized crash logs (`crashes/`, capped at 20 files), session history (`history.json`), and settings across upgrades (`%APPDATA%\com.kivituner.app` on Windows; `~/Library/Application Support/com.kivituner.app` on macOS; `~/.local/share/com.kivituner.app` & `~/.config/com.kivituner.app` on Linux).
  - Linux auto-updater distinguishes `.AppImage` launches (supports in-place atomic replacement with `.AppImage.bak` rollback) from system `.deb` installs (downloads & SHA-256 verifies the `.deb` while respecting `apt`/`dpkg` ownership).
  - Download interruptions or checksum mismatches delete partial `.part` files cleanly without altering the installed application.
