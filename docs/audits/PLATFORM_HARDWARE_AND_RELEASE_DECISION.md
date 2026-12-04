# kiviTuner — Platform, Hardware Bench & Release Decision (`v0.1.8`)

**Version Evaluated:** `v0.1.8` (built on `HEAD` `8ff4b716d4946bbec6543923b9f6941672a27f10` + Waves 1–5 closure changes)  
**Policy Boundaries:** Mock, loopback, and offline unit tests do not satisfy live hardware acceptance.

---

## 1. Platform Readiness Matrix

Strict separation between **Locally Executed**, **CI Build / Compile Configured** (`.github/workflows/build-desktop.yml`), and **Pending Physical OS Verification** (`AUD-INFO-02`). No native Windows or macOS UI/updater binary ran locally on this Linux host.

| Platform Target | Verified Locally on Linux | Configured in CI (`build-desktop.yml`) | Pending Native Physical Host Check |
|---|---|---|---|
| **Linux `x86_64` (`ubuntu-22.04`)** | Full `Profile C` (`2,428` Rust tests) + `52` extra `kivituner` tests, `753/753` Node tests, `0` non-protected Clippy warnings, production `--bin kivituner` check, Playwright (`28/28`), Stage 8 GUI E2E, `test_kivituner_setup.py` (`4/4`) + `--self-check`, `Profile B` corpus benchmarks | Compiles `.deb`, `.rpm`, `.AppImage`; runs frontend + Rust crates + targeted `kivituner` tests | Interactive WebKitGTK desktop hardware dialog walkthrough & `.AppImage` self-update against live release tag |
| **Windows `x64` (`x86_64-pc-windows-msvc`)** | Python-to-Rust `KIVIPKG1` payload round-trip (`test_build_win_payload.py` `1/1`), `kivi-win-setup` unit tests, Windows PII path redaction unit tests | Compiles 32-bit `kivi-j2534-bridge-x86.exe`, embeds `win-payload.kivipkg`, compiles `kivi-win-setup` dark workstation installer + `kivituner.exe`, executes frontend + Rust test suites | Live `kivi-win-setup.exe` install/upgrade (`--update --wait-pid`), WebView2 DWM borderless frame & dark/light scrollbar rendering, real 32/64-bit J2534 vendor DLL loading |
| **Windows `x86` (`i686-pc-windows-msvc`)** | Shared installer & bridge unit test logic | Compiles native 32-bit `kivituner.exe`, `win-payload.kivipkg`, and `kivi-win-setup` | Live 32-bit Windows install, WebView2 startup, direct in-process 32-bit PassThru DLL loading |
| **macOS Apple Silicon (`aarch64-apple-darwin`)** | Shared Rust/frontend logic & `native_menu::tests` | Compiles `.dmg` + `.app.tar.gz` and executes full test suite | AppKit global top menu (`native_menu.rs`), CoreFoundation serial CDC driver attachment, Gatekeeper notarized DMG verification |
| **macOS Intel (`x86_64-apple-darwin`)** | Updated `build-desktop.yml` (`AUD-INFO-02`) to compile tests for Intel target | Runs `cargo test --no-run --target x86_64-apple-darwin` + conditional `arch -x86_64` execution when Rosetta is present | Native Intel x86_64 DMG launch & CoreFoundation serial driver verification |
| **Web Preview (Browser Mode)** | Full `vite build`, Playwright `28/28`, Stage 8 GUI E2E, honest Keihin-only/Unverified checksum notice, desktop-only Toolkit/Hardware locks | Built via `npm run build` on all CI runners | None (complete supported offline preview mode) |

---

## 2. Hardware Transport, Protocol & Seed-Key Matrix (`AUD-INFO-01`)

### 2.1 Transport, Flashing & Diagnostic Targets (`0 / 17` Physical Hardware Verified)
Authoritative source: `crates/kivi-flashing/src/hardware_matrix.rs`. All 17 entries remain `ExperimentalUntested` with `is_tier_write_locked_by_default == true`:

| ID | Category | Target Name | Read / Write | Unlock Req | Current Tier & Automated Scope |
|---|---|---|---|---|---|
| `transport_openport2` | Transport | Tactrix OpenPort 2.0 (USB-CDC) | Yes / Yes | Yes | `ExperimentalUntested` (virtual CDC framing tests only) |
| `transport_j2534` | Transport | SAE J2534 Pass-Thru DLL/SO (Win32/Win64 + Bridge) | Yes / Yes | Yes | `ExperimentalUntested` (Win32 stdcall/Win64 FFI layout + IPC tested) |
| `transport_socketcan` | Transport | Linux SocketCAN (`AF_CAN` + ISO-TP) | Yes / Yes | Yes | `ExperimentalUntested` (classic CAN + software ISO-TP tests) |
| `transport_doip` | Transport | ISO 13400 DoIP Ethernet | Yes / Yes | Yes | `ExperimentalUntested` (header codec + activation unit-tested) |
| `transport_elm_serial` | Transport | ELM327 / STN1110 Serial & Bluetooth SPP | Yes / **No** | Yes | `ExperimentalUntested` (AT state machine & auto-baud tested; flashing disabled) |
| `transport_elm_wifi` | Transport | ELM327 Wi-Fi TCP OBD (`192.168.0.10:35000`) | Yes / **No** | Yes | `ExperimentalUntested` (loopback TCP AT bridge tested; flashing disabled) |
| `transport_kline_serial` | Transport | Raw K-Line USB-UART (FTDI / CH340 KKL 409.1) | Yes / Yes | Yes | `ExperimentalUntested` (70/120 ms wakeup + echo strip tested) |
| `transport_ostrich2` | Transport | Ostrich 2.0 Real-Time EPROM Emulator | Yes / Yes | **No** (SRAM) | `ExperimentalUntested` (`'V'` identity guard & `<= 64 KB` mock SRAM; `ostrich_write_range_cmd` isolated) |
| `proto_uds_iso14229` | Protocol | UDS ISO 14229 (CAN / DoIP) | Yes / Yes | Yes | `ExperimentalUntested` (virtual ECU dump/erase/flash/NRC lifecycle tested) |
| `proto_gm_delco` | Protocol | GM Delco VPW / GMLAN (`P01`/`P59`/`E38`/`E92`) | Yes / Yes | Yes | `ExperimentalUntested` (256-algo Seed/Key tables & VPW framing tested) |
| `proto_denso_sh705x` | Protocol | Denso SuperH `SH705x` (SSM CAN / K-Line) | Yes / Yes | Yes | `ExperimentalUntested` (Feistel & RAM kernel mock tests) |
| `proto_honda_moto` | Protocol | Honda Keihin / Shindengen Moto K-Line | Yes / Yes | Yes | `ExperimentalUntested` (write bounds, ROM key extraction & K-Line framing tested) |
| `proto_vag_sa2` | Protocol | VAG SA2 / Bosch ME7 / Simos Container | Yes / Yes | Yes | `ExperimentalUntested` (SA2 VM & ODX/FRF/SGO codecs tested) |
| `diag_obd_extended_pids` | Diagnostics | OBD-II Mode `01` (54+ PIDs), Mode `02`/`06`/`0A` & Multi-ECU | Yes / **No** | No | `ExperimentalUntested` (J1979 decoders, DTC dict, `0x7E0..0x7E7` + 29-bit loopback tested) |
| `diag_uds_service_active_test` | Diagnostics | UDS `0x10`/`0x22`/`0x2F`/`0x31` Service Reset & Active Tests | Yes / **No** | No | `ExperimentalUntested` (DIDs, RoutineControl, IOControl Return-Control mock-tested) |
| `diag_moto_honda_kline` | Diagnostics | Honda PGM-FI K-Line Diagnostics (`Table 11`/`73`/`74`/`60`) | Yes / **No** | No | `ExperimentalUntested` (70/120 ms wakeup, 5-byte ID, blink tables mock-tested) |
| `diag_moto_yamaha_kds_sds` | Diagnostics | Yamaha K-Line / Euro 5 CAN, Kawasaki KDS & Suzuki SDS | Yes / **No** | No | `ExperimentalUntested` (KWP fast-init + Euro 5 CAN fallback mock-tested) |

### 2.2 Seed-Key Registry (`0 / 12` Live-Hardware Verified) & Bench Sign-Off Gates
- **All 12 Seed-Key algorithms retain `verified_for_live_hardware: false`** in `crates/kivi-flashing/src/seed_key_registry.rs` (`ZC-19` & `run_corpus_profile.sh`): `gm_vpw`, `gm_gmlan`, `gm_other`, `vag_sa2` (offline vectors verified), `bosch_me7`, `bosch_edc16` (**Simulated Benchmark Transform** placeholder — Level 1/3 OEM variants unimplemented), `subaru_denso_sh705x`, `honda_shindengen_rom` (`requires_rom: true`), `honda_shindengen_recovery` (`requires_rom: true`), `denso_ram_kernel`, `saab_trionic7`, `saab_trionic8`.
- **Mandatory Hardware Safety Locks Preserved:** Auto-Tune Apply hard-blocked across all 6 compatibility grades (`ZC-18`); `virtual_simulator` blocks Read/UDS `0x23`/Flash in both Rust and React; physical bench sign-off requires `12.6–13.8 V` DC (`>= 10 A`), stock full-image readback + SHA-256 verification, `DifferentialFlashPreview` sector/gap review (e.g., `Am29F400BT` `0x40000..0x70000`), verified checksums (with OEM private-key RSA/TPROT/SECOC warnings), physical bus captures, and `0`-mismatch post-write verification.

---

## 3. Remaining Open Items Register

| ID | Category | Scope / Location | Condition & Resolution Path |
|---|---|---|---|
| **OPEN-HW-01** | Safety (`AUD-INFO-01`) | `hardware_matrix.rs` (`0 / 17` physical HW) | Requires live bench captures on real adapters/ECUs (`docs/guides/hardware-bench-validation.md`) before lifting `ExperimentalUntested`. |
| **OPEN-HW-02** | Safety (`AUD-INFO-01`) | `seed_key_registry.rs` (`0 / 12` live-verified) | Live `0x27` SecurityAccess remains blocked fail-closed pending physical bench validation; `bosch_edc16` remains a simulated transform. |
| **OPEN-PLAT-01** | Platform (`AUD-INFO-02`) | Native Win `x64`/`x86` & macOS `arm64`/`x64` GUI runtime | Requires executing downloaded CI artifacts on physical Windows (`kivi-win-setup.exe`, `--update --wait-pid`, WebView2, real J2534 DLLs) and macOS hosts. |
| **OPEN-LINT-01** | Protected Baseline | `ecu_fingerprint.rs:253`, `rom_identity.rs:181` | `2` Clippy advisory lints remain untouched due to protected-file checksum rule (`0` warnings elsewhere). |
| **OPEN-REV-01** | Inherent Limits (`AUD-INFO-03`) | `.vbf` subset, `.phf`/`.a2l`/DAMOS/`.adx`/SP-Daten/`.bcb` read-only, RSA/TPROT/SECOC | Documented design and cryptographic boundaries (`Partial` checksums flag `flasher_may_be_required: true`). |
| **OPEN-SCAN-01** | Future Enhancement | Indirect TriCore/ME9/MG1/M32R tables & missing Lamborghini/Pajero/Xpander corpus BINs | Out of `v0.1.8` scope; tracked in `docs/guides/maintenance-and-enhancement.md` Section 4.1. |

---

## 4. Final Release Readiness Decision

| Deployment Tier | Verdict | Conditions & Maintainer Action |
|---|---|---|
| **Offline Workbench (Calibration Editing, Reverse-Engineering, Multi-ROM Diff, Checksums, Project Persistence, Opt-In `virtual_simulator`) — Linux & Web Preview** | **APPROVED** | Verified post-edits across `tsc`, `npm test` (`753/753`), `Profile C` (`2,428` Rust tests + `52` extra `kivituner` tests), Playwright (`28/28`), Stage 8 GUI E2E, and `Profile B --require-corpus` (`Stage 3/4/5/8/9`, `Phase 2B`, `blind_v3_ecu_master_test`). |
| **Windows (`x64`/`x86`) & macOS (`arm64`/`x64`) Installers** | **CONDITIONALLY APPROVED PENDING NATIVE CI SMOKE** | Trigger `.github/workflows/build-desktop.yml` (`Run workflow`) on a reviewed candidate commit and complete Section 1 native interactive install/update/WebView2/DMG smoke checks before publishing public release assets. |
| **Unattended Physical ECU Flashing (`Read/Write/0x27`)** | **BLOCKED FAIL-CLOSED** | Keep `v0.1.8` (`0/17` / `0/12`) hardware flashing fail-closed guarded until physical bus captures verify target protocols individually. |
