# ECU Sign-Off Matrix, Blind Auto V3 Benchmarks & UI-Backend Sync Audit

This engineering document provides the current production sign-off status for **kiviTuner** across OEM checksum repair, hardware flashing boundaries, Blind Auto V3 discovery on legacy and modern (`2–8+ MiB`) ECUs, EcuFlash reference verification, and Frontend-to-Backend (UI ↔ BE) synchronization.

---

## 1. Checksum & Flashing Sign-Off Matrix (English)

Every registered checksum algorithm in `crates/kivi-checksum` (`43` total engines across `crates/kivi-checksum/src/oem/registry.rs` and `crates/kivi-checksum/src/multi_ecu.rs`) carries an explicit `ChecksumCoverage` tier and `flasher_may_be_required` flag enforced by both pre-flash verification (`src-tauri/src/flash_commands/ops.rs`) and `.bin` export gating (`src/lib/exportChecksumGuard.ts`):

- **`Full` (`21` engines — Offline Sign-Off Ready, `flasher_may_be_required: false`):** All integrity blocks are verified and repaired offline. Export proceeds cleanly when checksum state is `VALID`, and pre-flash auto-repair is enabled.
- **`Partial` (`10` engines — Calibration CRC Only, `flasher_may_be_required: true`):** Integrity CRC/ADD blocks are verified or repairable, but manufacturer RSA-1024/2048 signatures, TPROT tuning protection, or boot monitors cannot be signed offline without OEM private keys. Export triggers an explicit confirmation warning, and flashing requires a flasher performing bench/service unlock or RSA bypass.
- **`Experimental` (`12` engines — Awaiting Silicon Acceptance, `flasher_may_be_required: true`):** Checksum algorithms are implemented and unit-tested against captured binaries, but still lack full physical bench/vehicle flash confirmation.

### 1.1 Sign-Off Summary by Vehicle & ECU Family

| Vehicle / ECU Family | Algorithm ID(s) | Coverage Tier | Offline Repair (`repair_oem_by_id`) | RSA / Flasher Requirement | Sign-Off Status |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Honda / Keihin Moto** (`512/768 KiB`) | `honda_keihin_moto` | `Full` | Supported (+ Save auto-fix `fix_keihin`) | None | **Signed Off (Offline CS)** |
| **Yamaha MT Series** (`MT-25/07/09`) | `yamaha_mt` | `Full` | Supported | None | **Signed Off (Offline CS)** |
| **Continental M3C (`MC9S12X`, KTM/Husqvarna)** | `continental_m3c` | `Full` | Supported (2-pass `CRC-16/MODBUS`) | None | **Signed Off (Offline CS)** |
| **Bosch MSE6.0 / MSE8.0** | `bosch_mse6`, `bosch_mse8` | `Full` | Supported | None | **Signed Off (Offline CS)** |
| **Dell'Orto / Italjet / QH250** | `dellorto_ecm`, `italjet_suzuki`, `qh250` | `Full` | Supported | None | **Signed Off (Offline CS)** |
| **BMW Siemens MS42, MS43 (`+ SUM32`), GS20, SMG2** | `bmw_ms42`, `bmw_ms43`, `bmw_gs20`, `bmw_smg2` | `Full` | Supported | None | **Signed Off (Offline CS)** |
| **GM Delco PCM** (`P01/P59/P08/P10/P12/E38/E39/E92/E54`) | `gm_pcm` | `Full` | Supported | None | **Signed Off (Offline CS)** |
| **Bosch EDC15 & EDC16U** | `bosch_edc15`, `bosch_edc16` | `Full` | Supported (`tdi41`, `tdi41v2`, `tdi41_2002`) | None | **Signed Off (Offline CS)** |
| **VAG Bosch ME7.XX & Haldex** | `vag_me7xx_crc`, `vag_haldex_cal`, `vag_haldex_asw` | `Full` | Supported | None | **Signed Off (Offline CS)** |
| **Bosch ME7.x / MED9 Multipoint Tables** | `bosch_multipoint` | `Partial` | Multi-pass (`[start][end][val][~val]`) + baseline repair | ROMSYS/RSA & external/internal flash blocks preserved | **Partial (No RSA Sign)** |
| **Subaru Denso SH7xxx / Diesel** | `subaru_denso_sh7xxx` | `Full` | Supported | None | **Signed Off (Offline CS)** |
| **Saab Trionic 5 & Isuzu Transtron** | `saab_trionic5`, `isuzu_transtron` | `Full` | Supported | None | **Signed Off (Offline CS)** |
| **Suzuki Denso RH850** | `suzuki_denso_rh850` | `Partial` | Supported (CRC zones) | Secondary checks may require flasher | **Partial (CRC Only)** |
| **Bosch MG1CA094 (Motorcycle)** | `bosch_mg1` | `Partial` | Update + GF(2) Keep-CRC | Fixes CRCs only; **not** RSA | **Partial (No RSA Sign)** |
| **BMW MS41 & Mini EMS2000** | `bmw_ms41`, `mini_ems2k` | `Partial` | Calibration zone repair | Boot/full-flash flasher may apply | **Partial** |
| **VAG Simos 8/12/18 & DSG DQ250/DQ381** | `vag_simos_crc32`, `vag_dq250_jamcrc`, `vag_dq381_crc32` | `Partial` | CRC32 / header CRC only | **ECM3 monitor & RSA boot signature require flasher** | **Partial (Flasher RSA Req)** |
| **Hyundai/Kia SIMK4x** | `hyundai_simk4x` | `Partial` | Partial zone repair | External flasher CS recommended | **Partial** |
| **BMW / VAG TriCore (`MED17`/`EDC17`/`MEVD17`)** | `bosch_tricore_med17_auto` | `Partial` | Supported for `FADECAFE` `CRC32` (`GF(2)`), `ADD32`, & `ADD16` (`11/11` EDC17CP09 verified); explicit CRC-32C via `repair_edc17_crc32c_owned` | **OEM RSA-1024/2048 & TPROT preserved untouched — flasher bench/service unlock may be required** | **Partial (Block CS Repair + Flasher RSA Req)** |
| **Bosch Automotive `MG1` / `MD1` (`MG1CS003`/`MG1CS024`)** | — | `Unverified` | Not implemented | No public OSS native checksum/RSA; commercial flasher (`PCMFlash Mod 73/89/92`) handles on write | **Not Supported for CS** |
| **Subaru Hitachi / TCU & Mitsubishi MH8104 TCU** | `subaru_hitachi_*`, `subaru_denso_tcu_sh7055`, `mitsu_mh8104_tcu` | `Experimental` | Implemented offline | Flash validation pending on physical TCU/ECU | **Experimental** |
| **Legacy Bosch M3.x / M7.9.7 / ME7.4.5 / Sagem** | `bosch_me3x`, `bosch_m797`, `bosch_china_m797`, `bosch_me745`, `sagem_samand` | `Experimental` | Implemented offline | Flash validation pending on physical ECU | **Experimental** |
| **Mitsubishi Petrol Engine (`MH81xx`/`MH86xx`, Xpander) & Pajero (`4D56`/`4N15` Denso)** | — | `Unverified` | Not implemented | Requires external flasher checksum; no stock `.bin` in repo DB | **Not Supported for CS** |
| **Toyota SECOC RH850 (`Gen3/Gen4` encrypted)** | — | `Unverified` | Not implemented | Encrypted/SECOC MCU requires OEM key / commercial flasher | **Not Supported** |

### 1.2 Save & Export Sign-Off Path Behavior

- **`File -> Save As` (`save_bin_file`):** In `src-tauri/src/commands/window_io/session.rs`, automatic inline patching on file save only runs when `fix_keihin` is requested (`honda_keihin_moto`). For all car ECUs, operators run `Auto Checksums -> Repair OEM Checksum` before exporting; `exportChecksumGuard.ts` verifies `checksumStatus`, `checksumCoverage`, and `flasherMayBeRequired` before writing to disk.
- **Pre-Flash Interlock (`verify_and_prepare_checksums`):** In `src-tauri/src/flash_commands/ops.rs`, live hardware flashing refuses ambiguous multi-family matches, auto-repairs supported non-RSA algorithms if enabled, and rejects any partial/RSA algorithm (`bosch_tricore_med17_auto`) unless repaired/verified cleanly. Live hardware write also stays gated behind `Bench / Expert Write Unlock`.

---

## 2. Blind Auto V3 Benchmarks (Held-Out Legacy + Modern 2–8 MiB ECUs)

Blind Auto V3 (`crates/kivi-scanner/src/blind_v3.rs`) pairs `ecu_fingerprint`, `code_xref` architecture & flash-base detection, `blind_discover_v2` multi-width (`8/16/32-bit`, `f32`, LE/BE) discovery, precomputed `PreparedMapClassifier` rule evaluation (`rulepack_v3_distilled.json`), RPM/speed limiter heuristics, and SAE J2012 DTC scanning.

### 2.1 Modern Automotive ECUs (`2 MiB – 8 MiB`, Disjoint Unseen Test Set)

Optimization committed in `6286fbb` eliminated per-table ROM rescans (`PreparedMapClassifier` caching ROM predicates once per ROM) and introduced size-aware default table budgets (`recommended_blind_v3_max_tables`: `250 <= 1.5 MiB`, `600 <= 3 MiB`, `1200 <= 6 MiB`, `2000 > 6 MiB`):

| ECU Target | Size & Detected Arch | Before (`max=250`) | After (`auto_cap`) | After Unbounded (`max_tables=None`) | Ground-Truth Recall vs XDF |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **BMW F80 S55 MEVD17** (`000021571D8202`) | `4.00 MiB` · `Tricore` (`0x80000000`, `5,398` xrefs, `TPROT`, `RSA`) | `33.7s` · `112/503` (`22.3%`) | **`7.34s`** (`cap=1200`) · **`279/503` (`55.5%`)** | **`7.36s`** (`2,625` maps) · **`418/503` (`83.1%`)** | `83.1%` unbounded |
| **BMW B58** (`00005D55461E08`) | `8.00 MiB` · `Tricore` (`0x80000000`, `16,849` xrefs) | `77.0s` · `102/512` (`19.9%`) | **`16.47s`** (`cap=2000`) · **`249/512` (`48.6%`)** | **`17.26s`** (`4,624` maps) · **`397/512` (`77.5%`)** | `77.5%` unbounded |
| **BMW B58 MG1CS003** (`10SW002828`) | `7.75 MiB` · `PowerPcVle` (`0x08FC0000`, `9,380` xrefs) | `69.7s` · `250` maps | **`12.28s`** (`cap=2000`) · `1,923` cls | **`12.00s`** (`4,279` maps) | No matching public XDF |
| **BMW EDC17CP09 X5d** (`0281017487`) | `2.00 MiB` · `Tricore` (`0xBFF10000`, `2,756` xrefs, `TPROT`, `RSA`) | `19.4s` · `250` maps | **`4.94s`** (`cap=600`) · `591` cls | **`5.68s`** (`2,142` maps) | `3` CRC blocks + RSA guard |
| **VW Golf VII GTI Simos 18.1** | `4.50 MiB` · `Tricore` (`0xA0600000`, `511` xrefs) | `44.8s` · `250` maps | **`10.81s`** (`cap=1200`) · `1,137` cls | **`12.25s`** (`3,048` maps) | No matched XDF in repo |
| **Audi RS3 DAZA MED17.1.62** (`404L`) | `0.48 MiB` *(VR cal-only)* | `11.0s` · `278/2,298` (`12.1%`) | — | **`7.35s`** (`2,532` maps) · **`1,677/2,298` (`73.0%`)** | `73.0%` unbounded *(VR cal read)* |
| **Hyundai N SIM2K-250** | `2.63 MiB` · `Tricore` (`0xA00B0000`, `4,228` xrefs) | `27.8s` · `250` maps | — | **`8.58s`** *(raw)* (`2,867` maps) | No XDF in repo |
| **Toyota 2KD Denso Diesel** | `0.97 MiB` · `Rh850V850` (`1,252` xrefs) | — | **`18.14s`** (`cap=250`) · `237` cls | **`19.66s`** (`1,898` maps; down from `72.0s`) | High DTC FP in code (`1,546`) |
| **Toyota Yaris Cross RH850 SECOC** | `1.03 MiB` · `Denso RH850` | `41.2s` | — | `1.86s` *(raw)* (`469` raw) | Encrypted/SECOC limits recovery |
| **Mitsubishi Evo X M32R** (`52370024.hex`) | `1.00 MiB` · `arch=None` *(M32R not in `code_xref`)* | — | — | `2.36s` *(raw)* (`521` raw) | No `.xdf` matched |

### 2.2 Held-Out Legacy/Mixed Suite (`blind_v3_ecu_master_test.rs`)

- **14 Held-Out Pairs (Honda x5, Suzuki x4, Yamaha x2, GM P01 Silverado, VW Digifant G40, Volvo ME7):** Passing cleanly (`test result: ok. 1 passed; 0 failed` after commit `6286fbb`, `102.09s` release test duration).
- **Platform Note (Lamborghini / Pajero / Xpander):** Only small generational `.xdf` templates (`3–4` tables) exist under `/root/ecu_master_database/02_CARS/LAMBORGHINI` and `MITSUBISHI/{PAJERO_SPORT_*,XPANDER_*}` with zero real `.bin` dumps, so Lamborghini (VAG `MED17`/`MG1`-class) and Pajero/Xpander cannot yet be benchmarked against factory binaries in the local database.

---

## 3. EcuFlash v1.44.4870 Extraction Verification

Cross-verification against `/root/.hermes/workspace/ecuflash/` confirmed:

1. **Binaries & Drivers:** `ecuflash.exe` (`7,840,904` B, SHA-256 `5e1b1729...`) and `drivers/openport 2.0/op20pt32.dll` (`1,781,896` B, SHA-256 `f4320848...`) are statically packed with randomized section names (`yzxczxtn`, `iyuokhzd`), showing `33` stub procedures / `121` strings in `ecuflash.exe` and `6` stubs in `op20pt32.dll`, alongside `openport.sys` (`x86`/`x64`) and FTDI OpenPort 1.3 drivers (`ftd2xx.dll`, `ftdibus.sys`). Because `ecuflash.exe` is packed, internal seed-key and checksum algorithms (`subarudbw`, `mitsucan`, `mitsuh8`, `subarudiesel`) cannot be extracted from static stub inspection alone.
2. **ROM Metadata:** `rommetadata/` contains **745 XML files** (`521` `subaru/`, `206` `mitsubishi/`, `18` `read templates/`) spanning `12` flash methods (`subarucan`, `sti05`, `wrx02`, `mitsukernel`, `mitsucan`, `subarubrz`, etc.) and `12` MCU models (`SH7052`/`7055`/`7058`/`7059`/`72531`/`72543R`, `M32176F4`/`F6`/`M32186F8`, `68HC16Y5`, `H8539F`/`FA`).
3. **J2534 SDK & Colormaps:** `samples/` contains **20 files** (including `J2534.h`, `J2534.cpp`, and `j2534_tactrix.h` defining `ISO9141_L`, `ISO9141_INNO`, `ISO14230_L`, `TX_IOCTL_BASE`, `READ_PROG_VOLTAGE`, and `PassThruSetProgrammingVoltage`). Note: `colormaps/` actually holds **86 `.map` files** (slightly above the earlier `74` count).

---

## 4. Frontend ↔ Backend (UI ↔ BE) Sync Audit Summary

Automated AST/regex cross-checking and manual component tracing verified:

1. **IPC Handler Parity (`293 / 293` Commands):** Every `#[tauri::command]` declared in `src-tauri/src/` is registered in `generate_handler![]` (`src-tauri/src/lib.rs`). All `260` direct frontend `invoke(...)` sites plus `19` dynamic-helper call sites resolve cleanly with **zero missing backend handlers** and **zero parameter-key mismatches** (`7` streaming endpoints intentionally pass `tauri::ipc::Request<'_>` raw byte bodies).
2. **MenuBar (`KiviMenuBar.tsx` / `menuModel.ts` / `App.tsx`):** `68 / 68` callbacks in `MenuBarCallbacks` are bound in `src/lib/appMenuCallbacks.ts`. Right-hand telemetry pills (`checksumStatus`, `checksumCoverage`, `flasherMayBeRequired`, `displayModeText`, `romName`, `romSizeBytes`) react live to Zustand store state. *(Note: `deltaCount` / `Diffs` pill tracks Binary Diff regions rather than incrementing automatically on single inline edits without running Diff, whereas `undo_count` and `romRevision` update immediately on every write.)*
3. **Map Explorer (`MapTreeSidebar.tsx` + `ScannerDrawer.tsx`):**
   - Fixed a real sync bug in `ScannerDrawer.tsx` (`handleLoadFullBlindProject`) + `AppWorkspaceDrawers.tsx`: previously, clicking **Load All** ran `bridgeLoadBlindV3IntoWorkspace` (storing tables, limiters, DTC tables, hydrated axes, and XDF checksums on the Rust backend) and immediately followed with `onAddMaps`, which ran `enqueueMapSync` and overwrote Rust `state.maps` without limiters/DTCs. It now pulls authoritative backend maps via `bridgeGetWorkspaceMaps()`, updates the store via `setMaps(wsMaps, false)` + `refreshSafetyOverview()` without clobbering backend state, and preserves browser fallback.
4. **2D Tables, 1D Curves, 3D Surface & Detached Windows:** `HeatmapTable`, `CurveProfileChart`, and `Surface3DView` share the serialized write queue (`enqueueWrite`) and race-guarded extraction hook (`useMapMatrix.ts` keyed by `activeDocId + romRevision + mapDef`), keeping split 2D/3D selections, `SYNCGROUP` peers, `undoStatus`, and detached OS studio windows (`workspace-snapshot`, `rom-updated`) synchronized.
5. **Map Memory (`RomMemoryMapView.tsx`), Hex Inspector (`HexdumpView.tsx`), and Waveform (`KiviWaveform.tsx`):** `HexdumpView` flushes its 4 KiB LRU page and diff-baseline caches whenever `romRevision`, `data`, or `activeDocId` changes; byte writes (`patchRomBytes`) bump `romRevision`, which triggers `useAppRomSyncEffects` to re-extract `activeMatrix`/`rawMatrix` for affected tables and invalidates `checksumStatus`. `RomMemoryMapView` refreshes code cross-references (`bridgeInspectCodeXref`) automatically whenever `memoryMap` or `activeDocId` updates.
