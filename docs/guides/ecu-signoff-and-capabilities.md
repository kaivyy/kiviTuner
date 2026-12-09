# ECU Sign-Off Matrix, Blind Auto V3 Benchmarks & UI-Backend Sync Audit

This engineering document provides the current production sign-off status for **kiviTuner** across OEM checksum repair, hardware flashing boundaries, Blind Auto V3 discovery on legacy and modern (`2–8+ MiB`) ECUs, EcuFlash reference verification, and Frontend-to-Backend (UI ↔ BE) synchronization.

---

## 1. Checksum & Flashing Sign-Off Matrix (English)

Every registered checksum algorithm in `crates/kivi-checksum` (`56` total engines across `crates/kivi-checksum/src/oem/registry.rs` and `crates/kivi-checksum/src/multi_ecu.rs`) carries an explicit `ChecksumCoverage` tier, `flasher_may_be_required` flag, and structured 5-part `OemChecksumOutcomeBreakdown` (`algorithm_recognized`, `structural_prerequisites_valid`, `checksum_calculated`, `checksum_matched`, `repair_permitted` in `crates/kivi-checksum/src/oem/diagnostics.rs`, including explicit empty-block guards in `gm_pcm.rs`) enforced by both pre-flash verification (`src-tauri/src/flash_commands/ops.rs`) and `.bin` export gating (`src/lib/exportChecksumGuard.ts`):

- **`Full` (`25` engines - Offline Sign-Off Ready, `flasher_may_be_required: false`):** All integrity blocks are verified and repaired offline. Export proceeds cleanly when checksum state is `VALID`, and pre-flash auto-repair is enabled.
- **`Partial` (`17` engines - Calibration CRC Only, `flasher_may_be_required: true`):** Integrity CRC/ADD blocks are verified or repairable, but manufacturer RSA-512/1024/2048 signatures, TPROT tuning protection, or boot monitors cannot be signed offline without OEM private keys. Export triggers an explicit confirmation warning, and flashing requires a flasher performing bench/service unlock or RSA bypass.
- **`Experimental` (`14` engines - Awaiting Silicon Acceptance, `flasher_may_be_required: true`):** Checksum algorithms are implemented and unit-tested against captured binaries, but still lack full physical bench/vehicle flash confirmation.

### 1.1 Sign-Off Summary by Vehicle & ECU Family

| Vehicle / ECU Family | Algorithm ID(s) | Coverage Tier | Offline Repair (`repair_oem_by_id`) | RSA / Flasher Requirement | Sign-Off Status |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Honda / Keihin Moto** (`48K–1 MiB`) | `honda_keihin_moto` | `Full` | Supported (+ Save auto-fix `fix_keihin`) | None | **Signed Off (Offline CS)** |
| **Yamaha MT Series** (`MT-25/07/09`) | `yamaha_mt` | `Full` | Supported | None | **Signed Off (Offline CS)** |
| **Yamaha Aerox Connected (`RH850` `PBL_RH_TMC`)** | `yamaha_aerox_rh850` | `Experimental` | Supported (`0x080000..0x0BFC00 = 0x695A00A0`) | Boot/RSA checks may apply | **Experimental (Cal CS)** |
| **Continental M3C (`MC9S12X`, KTM/Husqvarna)** | `continental_m3c` | `Full` | Supported (2-pass `CRC-16/MODBUS`) | None | **Signed Off (Offline CS)** |
| **Bosch MSE6.0 / MSE8.0** | `bosch_mse6`, `bosch_mse8` | `Full` | Supported | None | **Signed Off (Offline CS)** |
| **Dell'Orto / Italjet / QH250** | `dellorto_ecm`, `italjet_suzuki`, `qh250` | `Full` | Supported | None | **Signed Off (Offline CS)** |
| **BMW Siemens MS42, MS43 (`+ SUM32`), MSS52/MSS54, GS20, SMG2 & Classic Motronic** | `bmw_ms42`, `bmw_ms43`, `bmw_mss54`, `bmw_gs20`, `bmw_smg2`, `bmw_motronic_classic` | `Full` | Supported | None | **Signed Off (Offline CS)** |
| **BMW Siemens MS45 / MS45.1 (`MPC555`)** | `bmw_ms45` | `Partial` | Supported (`1 MiB` full / `118 KiB` partial `CRC-32/MPEG-2`) | OEM RSA-512 zone preserved; flasher caution advised | **Partial (MPEG-2 CS + RSA-512 Preserved)** |
| **BMW Siemens MSS60 (`E9x M3 S65`)** | `bmw_mss60` | `Partial` | Supported (`5A5A5A5A` IGN/INJ Program IEEE CRC-32) | OEM RSA-1024 & parameter zone preserved | **Partial (Program CS + Flasher RSA Caution)** |
| **BMW Continental MSD80 / MSD81 (`N54`)** | `bmw_msd80` | `Partial` | Supported (`2 MiB` & `255,744 B` partial `CRC-32/MPEG-2`) | RSA boot zones untouched; flasher caution advised | **Partial (CAL/Program CS + Flasher RSA Caution)** |
| **PSA Peugeot/Citroen Siemens SID803 / SID803A** | `psa_sid803` | `Partial` | Supported (Boot/Program/Cal `CRC-32/MPEG-2`) | Secondary 64-bit `Cks2` (`@0x1000B0`) external | **Partial (MPEG-2 CS + Flasher Caution)** |
| **Volvo Bosch Motronic M4.4** | `volvo_m44` | `Full` | Supported (`128 KiB` dual `64 KiB` BE16 sums `@0xFF00`/`@0x1FF00`) | None | **Signed Off (Offline CS)** |
| **Ford Continental SID208 / SID209** | `ford_sid208_209` | `Partial` | Supported (TriCore `CRC-32/MPEG-2` descriptors + 64-bit MAC) | OEM RSA/TPROT untouched; flasher caution advised | **Partial (CRC + MAC CS + Flasher RSA Caution)** |
| **GM Delco PCM** (`P01/P59/P08/P10/P12/E38/E39/E92/E54`) | `gm_pcm` | `Full` | Supported | None | **Signed Off (Offline CS)** |
| **Bosch EDC15 & EDC16U** | `bosch_edc15`, `bosch_edc16` | `Full` | Supported (`tdi41`, `tdi41v2`, `tdi41_2002`, generalized BMW/Opel/PSA EDC16) | None | **Signed Off (Offline CS)** |
| **VAG Bosch ME7.XX & Haldex** | `vag_me7xx_crc`, `vag_haldex_cal`, `vag_haldex_asw` | `Full` | Supported (supersedes `bosch_multipoint` in `reconcile_oem_reports`) | None | **Signed Off (Offline CS)** |
| **Bosch ME7.x / BMW ME7.2 / MED9 Multipoint Tables** | `bosch_multipoint` | `Partial` | Multi-pass (`[start][end][val][~val]`) + interior-table flanking repair | ROMSYS/RSA & external/internal flash blocks preserved | **Partial (No RSA Sign)** |
| **Subaru / Mazda Denso SH705x / SH725xx** | `subaru_denso_sh7xxx` | `Full` | Supported (`3+` Subaru & `2`-record Mazda SkyActiv-D + Petrol/Diesel auto-mode) | None | **Signed Off (Offline CS)** |
| **Saab Trionic 5 / Trionic 7 & Isuzu Transtron** | `saab_trionic5`, `saab_trionic7`, `isuzu_transtron` | `Full` | Supported (`T7` TLV footer `0xFB` + `0xF2` XOR sum) | None | **Signed Off (Offline CS)** |
| **Suzuki Denso RH850** | `suzuki_denso_rh850` | `Partial` | Supported (CRC zones) | Secondary checks may require flasher | **Partial (CRC Only)** |
| **Bosch MG1CA094 (Motorcycle)** | `bosch_mg1` | `Partial` | Update + GF(2) Keep-CRC | Fixes CRCs only; **not** RSA | **Partial (No RSA Sign)** |
| **BMW MS41 & Mini EMS2000** | `bmw_ms41`, `mini_ems2k` | `Partial` | Calibration zone repair | Boot/full-flash flasher may apply | **Partial** |
| **VAG Simos 8/12/18 & DSG DQ250/DQ381** | `vag_simos_crc32`, `vag_dq250_jamcrc`, `vag_dq381_crc32` | `Partial` | CRC32 / header CRC only | **ECM3 monitor & RSA boot signature require flasher** | **Partial (Flasher RSA Req)** |
| **Hyundai/Kia SIMK4x & Continental SIM2K-250/251/260** | `hyundai_simk4x`, `hyundai_sim2k250` | `Partial` | Partial zone / `CRC-32/MPEG-2` repair | **External flasher RSA caution advised** | **Partial** |
| **BMW / VAG TriCore (`MED17`/`EDC17`/`MEVD17`)** | `bosch_tricore_med17_auto` | `Partial` | Supported for `FADECAFE` `CRC32` (`GF(2)`), `ADD32`, & `ADD16` (`11/11` EDC17CP09 verified) + verify-only RSA-1024 (`e=3`) key digest audit; explicit CRC-32C via `repair_edc17_crc32c_owned` | **OEM RSA-1024/2048 & TPROT preserved untouched — flasher bench/service unlock may be required** | **Partial (Block CS Repair + Flasher RSA Req)** |
| **Bosch Automotive `MG1` / `MD1` (`MG1CS003`/`MG1CS024`)** | `bosch_mg1_auto` | `Partial` | Supported (`00090002` BE PowerPC & `09000002` LE TriCore IEEE CRC-32 + `12345678` fill) | **OEM RSA (`FEEDAFFE`) & secondary seeds untouched — flasher bypass/resign required** | **Partial (IEEE CRC-32 + Flasher RSA Req)** |
| **Subaru Hitachi `SH72531`/`SH72543R`/`RH850`, TCUs & Mitsubishi MH8104 TCU** | `subaru_hitachi_*`, `subaru_hitachi_rh850`, `subaru_denso_tcu_sh7055`, `mitsu_mh8104_tcu` | `Experimental` | Implemented offline (`1.5/2/2.5 MiB` `0x5555`/`0xAAAA`; `4 MiB` RH850 `0x5AA5` `@0x3EFF7E`) | Flash validation pending on physical TCU/ECU | **Experimental** |
| **Legacy Bosch M3.x / M7.9.7 / ME7.4.5 / Sagem** | `bosch_me3x`, `bosch_m797`, `bosch_china_m797`, `bosch_me745`, `sagem_samand` | `Experimental` | Implemented offline | Flash validation pending on physical ECU | **Experimental** |
| **Mitsubishi Petrol Engine (`MH81xx`/`MH86xx`, Xpander) & Pajero (`4D56`/`4N15` Denso)** | — | `Unverified` | Not implemented | Requires external flasher checksum; no stock `.bin` in repo DB | **Not Supported for CS** |
| **Toyota SECOC RH850 (`Gen3/Gen4` encrypted)** | — | `Unverified` | Not implemented | Encrypted/SECOC MCU requires OEM key / commercial flasher | **Not Supported** |

### 1.2 Save & Export Sign-Off Path Behavior

- **`File -> Save As` (`save_bin_file` & `exportChecksumGuard.ts`):** In `src-tauri/src/commands/window_io/session.rs`, automatic inline patching on file save only runs when `fix_keihin` is requested (`honda_keihin_moto`). For all car ECUs, operators run `Auto Checksums -> Repair OEM Checksum` or toolbar `Fix Checksum` (`mapDefsAndRomSlice.ts`, repairing co-layered inner `bosch_multipoint` before outer `bosch_tricore_med17_auto`, and persisting buffer repairs cleanly); `exportChecksumGuard.ts` (`reconcileOemReports`, `summarizeOemReports`, `combineXdfWithOemRisk`, `assessExportChecksum`) merges XDF `<XDFCHECKSUM>` results with OEM RSA/TPROT risk and `ChecksumsTab` re-syncs full store checksum metadata after every workbench action.
- **Pre-Flash Interlock (`verify_and_prepare_checksums`):** In `src-tauri/src/flash_commands/ops.rs`, live hardware flashing reconciles superseded subsets (`reconcile_oem_reports`), permits additive Bosch co-layered repairs in inner-then-outer order (`are_reports_co_layered`), refuses unrelated ambiguous multi-family matches, cross re-verifies all families post-repair, and keeps live hardware write gated behind `Bench / Expert Write Unlock`.
- **External Plugins (`src-tauri/src/commands/external_dll.rs` & `tools/winols_bridge/main.c`):** PE32 DLL scanning executes strictly zero plugin code (`external_dll.rs`). Open/unprotected `DefDLLProc` DLLs (via user-compiled bridge/Wine) and cross-platform CLI JSON plugins write isolated temp ROM copies (`0600` on Unix, RAII cleanup), enforce a `30s` hard timeout, and commit repaired slices only via `apply_repaired_slice_if_unchanged`; host-locked proprietary DLLs (`HostAuthRequired`) and UPX binaries (`PackedUpx`) are flagged and never bypassed.

### 1.3 Seed-Key (`SecurityAccess 0x27`) Physical Hardware Validation Status (`0 / 12`)

All **`12 / 12`** registered Seed-Key algorithms in [`crates/kivi-flashing/src/seed_key_registry.rs`](../../crates/kivi-flashing/src/seed_key_registry.rs) currently enforce **`verified_for_live_hardware: false`** and **have NOT been physically bench-tested or vehicle-verified on target ECU silicon**:

- **Live Hardware Writes Fail-Closed:** Live `KernelSession` paths (`UdsHardwareKernelSession`, `HondaKLineKernelSession`, `RamKernelHardwareSession`) reject unverified Seed-Key writes before transmitting frames onto real transports.
- **Offline Evidence vs. Physical Proof:** Only `vag_sa2` has external published known-answer vector (`KAT`) offline verification (`2/2` MIT vectors); `bosch_edc16` and `KawasakiKdsProtocol::calculate_kds_key` remain explicitly labeled simulated placeholders. Offline unit tests and virtual ECU loops do not authorize physical flashing. See [SEED_KEY_COMPREHENSIVE_AUDIT.md](../security/seed-key-audit/SEED_KEY_COMPREHENSIVE_AUDIT.md) and [SEED_KEY_WAVE_S2_EVIDENCE_REPORT.md](../security/seed-key-audit/SEED_KEY_WAVE_S2_EVIDENCE_REPORT.md).

---

## 2. Blind Auto V3 Benchmarks (Held-Out Legacy + Modern 2–8 MiB ECUs)

Blind Auto V3 (`crates/kivi-scanner/src/blind_v3.rs`) pairs `ecu_fingerprint`, `code_xref` Mini-Ghidra architecture & container detection, `blind_discover_v2` multi-width (`8/16/32-bit`, `f32`, LE/BE) discovery, **dynamic uncapped selection (`max_tables: None` by default with `is_acceptable_uncapped_candidate` adaptive noise-floor pruning)**, `BLIND_MIN_CODE_REGION_QUALITY = 0.60` / `BLIND_PROBABLE_LAYOUT_QUALITY_FLOOR = 0.70` (`RomRegionKind::Code` uncorroborated `DataLayout` evidence capped at `WeakEvidence` in `map_confirmation_blind.rs`), precomputed `PreparedMapClassifier` rule evaluation (`rulepack_v3_distilled.json`), RPM/speed limiter heuristics, and SAE J2012 DTC scanning. See [Maintenance, ROM Extraction & Blind V3 Guide](maintenance-and-enhancement.md) for test invocation commands and future recall extension points.

### 2.1 Modern & Cross-Brand ECU Results (Uncapped Default `max_tables = None`)

Optimization in `6286fbb` eliminated per-table ROM rescans (`PreparedMapClassifier`), and the `v0.1.4` dynamic uncapped pipeline removed the static `250`–`2000` ceiling altogether while tuning `M68k` NMS shapes and `<= 128 KiB` 8-bit calibration block scans:

| ECU Target | Size & Detected Arch | Legacy (`max=250`) | Previous (`auto_cap`) | Current Dynamic Uncapped (`max_tables=None`) | Notes / GT Recall |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **BMW F90 M5 S63** (`8 MiB`) | `8.00 MiB` · `Tricore` | — | — | `4,879` maps (`32.58s`) · **`422/508` (`83%`)** | `7,690` DTC entries |
| **BMW F80 S55 MEVD17** | `4.00 MiB` · `Tricore` | `33.7s` · `112/503` (`22.3%`) | `7.34s` · `279/503` (`55.5%`) | `2,859` maps (`11.38s`) · **`602/1138` (`53%`)** *(supercomplete GT)* / **`418/503` (`83.1%`)** | `3,616` DTC entries |
| **BMW B58 MG1CS003** | `7.75 MiB` · `PowerPcVle` | `69.7s` · `250` maps | `12.28s` · `1,923` cls | `4,280` maps (`18.04s`) · **`318/411` (`77%`)** | `3,483` classified |
| **BMW B58 Gen2 & G80 M3 S58** | `8.00 MiB` · `Tricore` | — | — | `4,786` (`487/1161` = `42%`) / `5,044` (`506/1193` = `42%`) | High TriCore candidate density |
| **Hyundai i30N SIM2K-250** | `2.50 MiB` · `Tricore` | `27.8s` · `250` maps | — | `2,529` maps (`12.01s`) · **`1,410/2,263` (`62%`)** | Full supercomplete GT match |
| **BMW E90 N54 INA0S** (`MSD80`) | `2.00 MiB` · `Tricore` | — | — | `1,911` maps (`8.37s`) · **`384/581` (`66%`)** | — |
| **BMW 530d EDC17CP09** | `2.00 MiB` · `Tricore` | `19.4s` · `250` maps | `4.94s` (`cap=600`) | `1,498` maps (`6.49s`) · `167/1,140` (`15%`) | RSA/TPROT preserved |
| **BMW E60 545i ME9** | `128 KiB` · `PowerPcBookE` | `253/1,448` (`17%`, `250` cap) | — | **`583` maps (`2.17s`) · `608/1,448` (`42%`)** | +355 GT maps unlocked |
| **GM Corvette C5** (`2004`) | `1.00 MiB` · `M68k` | `88/177` (`50%`, `250` cap) | — | **`462` maps (`2.28s`) · `108/177` (`61%`)** | M68k NMS interference fixed |
| **Honda CBR600RR / CBR250RR HRC** | `256 KiB` / `1 MiB` | — | — | `736` (`50/62` = `81%`) / `574` (`28/47` = `60%`) | Moto benchmark verified |
| **Suzuki Busa Gen3 (EU / Enc)** | `2.00 MiB` · `Rh850` | — | — | `480` (`484/791` = `61%`) / `506` (**`115/119` = `97%`**) | Matched RH850 & SuperH |
| **Porsche 993 Turbo & Ducati 900SS** | `128 KiB` | — | — | **`4/4` (`100%`)** / **`13/17` (`76%`)** | Classic EPROM full coverage |
| **Toyota Veloz RH850 SECOC & Evo X M32R** | `1.03 MiB` / `1.00 MiB` | — | — | `469` maps / `521` maps | SECOC / `M32R` ISA gap |

### 2.2 Held-Out Legacy/Mixed & Deduplicated Modern Corpus Benchmarks

- **14 Held-Out Pairs (`blind_v3_ecu_master_test.rs`):** Passing cleanly (`1 passed; 0 failed`, `36.06s`): after separating `Ambiguous` ties from `Conflict`, enforcing `Signedness` on timing correction, and suppressing ~47 false-positive `GenericFallback` `"Boost & Turbo"` matches on N/A Honda/Suzuki motorcycles, latest verified totals are `TOTAL GT=1983 | V2 recall=1878/1983 sem=446 acc=3864/4325 (89.3%) | V3 recall=1878/1983 sem_all=724 sem_acc=677 acc=3684/4351 some=3999 amb=315 (84.7%)`. Multi-ISA support (`SuperH` + `PowerPcVle` + `PowerPcBookE`) in `map_classifier_identity.rs` also resolves false ISA conflicts on PowerPC Keihin ROMs (`Honda_CBR500R_MGZ`: `WSRec 2/83 -> 24/83`, `16 -> 388` workspace maps). See the dedicated [Blind Auto V3 Cross-Brand Benchmark Report](blind-v3-cross-brand-benchmark-report.md) for the full 14-ECU workspace scorecard, `.kp` (`25/25`, `55,376` maps), and 20-ECU cross-brand breakdown.
- **Stage 5 / Stage 9 Modern Corpus (`13,544` deduplicated files in `$ECU_MASTER_DB`, snapshot `d3385acf`) & Toyota 2GD Suffix Profiling:** Passing cleanly across `251` `sample_deep` ROMs (`Confirmed=117, Conflict=2, Unknown=132`, `suspected_cross_oem_leaks=[]`), `42` `sample_fast` ROMs (`scorable_recall=2100/3576` across `10` scorable pairs, `3,864` resolved catalog pairs), and `--release` Stage 9 latencies (`1 MiB` VAG ME7 `0.90s`, `2 MiB` Suzuki 48L20 `0.40s`, `8 MiB` BMW S63 `context=0.220s`, `classify=0.144s`, `confirm=0.288s`, `x20` open/close `0` leaked pages), while `scan_dtc_tables` on `Toyota_2GD` accelerated `5,868.2x` (`162,547.9 ms` -> `27.7 ms`, overall `profile_toyota_2gd` sum `47.2x`). Honest non-OK failure states are preserved for partial reads without descriptors (`PartialReadMissingDescriptors`), unsupported families (`UnsupportedFamily`), `.rwd` encrypted payloads (`EncryptedUnsupported`), and contradicted/unknown ECU identities (`Conflict`/`Unknown`). See also [GAP_CLOSURE_AND_VERIFICATION_REPORT.md](../audits/GAP_CLOSURE_AND_VERIFICATION_REPORT.md).
- **Super-Complete Cross-Era Suite (`1995–2026`, `128 KiB–8 MiB`, `supercomplete_cross_era_checksum_test.rs` & `blind_v3_supercomplete_test.rs`):** Passing cleanly (`32` Blind Auto V3 ECUs including `14` matched XML `.xdf` pairs and `3` `.ols` round-trips) alongside `20` multi-brand ECUs in `real_other_ecus_xdf_kp_a2l_test.rs` and `12` diverse formats in `blind_v3_diverse_roms_test.rs`.
- **Platform Note (Lamborghini / Pajero / Xpander):** Only small generational `.xdf` templates (`3–4` tables) exist for `Lamborghini` and `Mitsubishi Pajero Sport / Xpander` without real `.bin` dumps in the local validation corpus, so Lamborghini (VAG `MED17`/`MG1`-class) and Pajero/Xpander cannot yet be benchmarked against factory binaries.

---

## 3. EcuFlash v1.44.4870 Extraction Verification

Cross-verification against local EcuFlash v1.44.4870 reference artifacts confirmed:

1. **Binaries & Drivers:** `ecuflash.exe` (`7,840,904` B, SHA-256 `5e1b1729...`) and `drivers/openport 2.0/op20pt32.dll` (`1,781,896` B, SHA-256 `f4320848...`) are statically packed with randomized section names (`yzxczxtn`, `iyuokhzd`), showing `33` stub procedures / `121` strings in `ecuflash.exe` and `6` stubs in `op20pt32.dll`, alongside `openport.sys` (`x86`/`x64`) and FTDI OpenPort 1.3 drivers (`ftd2xx.dll`, `ftdibus.sys`). Because `ecuflash.exe` is packed, internal seed-key and checksum algorithms (`subarudbw`, `mitsucan`, `mitsuh8`, `subarudiesel`) cannot be extracted from static stub inspection alone.
2. **ROM Metadata:** `rommetadata/` contains **745 XML files** (`521` `subaru/`, `206` `mitsubishi/`, `18` `read templates/`) spanning `12` flash methods (`subarucan`, `sti05`, `wrx02`, `mitsukernel`, `mitsucan`, `subarubrz`, etc.) and `12` MCU models (`SH7052`/`7055`/`7058`/`7059`/`72531`/`72543R`, `M32176F4`/`F6`/`M32186F8`, `68HC16Y5`, `H8539F`/`FA`).
3. **J2534 SDK & Colormaps:** `samples/` contains **20 files** (including `J2534.h`, `J2534.cpp`, and `j2534_tactrix.h` defining `ISO9141_L`, `ISO9141_INNO`, `ISO14230_L`, `TX_IOCTL_BASE`, `READ_PROG_VOLTAGE`, and `PassThruSetProgrammingVoltage`). Note: `colormaps/` actually holds **86 `.map` files** (slightly above the earlier `74` count).

---

## 4. Frontend ↔ Backend (UI ↔ BE) Sync Audit Summary

Automated AST/regex cross-checking and manual component tracing verified:

1. **IPC Handler Parity (`290` Commands, Safety Allowlist Audited):** Every `#[tauri::command]` registered in `generate_handler![]` (`src-tauri/src/lib.rs`) is cross-checked by `src/__tests__/lib/ipcAllowlist.test.ts`: `289` commands have active non-test TypeScript callers under `src/`, `1` command (`ostrich_write_range_cmd`) is intentionally kept isolated behind an explicit safety allowlist (raw SRAM write blocked from general UI), and `0` accidental orphaned commands remain after Wave 3 pruning (`22` legacy/superseded handlers removed) and Wave 4 diagnostic additions (`get_crash_diagnostics_summary_cmd`, `export_diagnostic_bundle_cmd`). Multi-PID live OBD polling uses `diag_read_live_pids_batched` (`src/components/toolkit/flashController.ts`), Z-histogram evaluation is unified onto Rust `compute_z_histogram`, and sector-aware silicon safety layout previews render via `DifferentialFlashPreview`.
2. **MenuBar (`KiviMenuBar.tsx` / `menuModel.ts` / `App.tsx`):** `68 / 68` callbacks in `MenuBarCallbacks` are bound in `src/lib/appMenuCallbacks.ts`. Right-hand telemetry pills (`checksumStatus`, `checksumCoverage`, `flasherMayBeRequired`, `displayModeText`, `romName`, `romSizeBytes`) react live to Zustand store state. *(Note: `deltaCount` / `Diffs` pill tracks Binary Diff regions rather than incrementing automatically on single inline edits without running Diff, whereas `undo_count` and `romRevision` update immediately on every write.)*
3. **Map Explorer (`MapTreeSidebar.tsx` + `ScannerDrawer.tsx`):**
   - Fixed a real sync bug in `ScannerDrawer.tsx` (`handleLoadFullBlindProject`) + `AppWorkspaceDrawers.tsx`: previously, clicking **Load All** ran `bridgeLoadBlindV3IntoWorkspace` (storing tables, limiters, DTC tables, hydrated axes, and XDF checksums on the Rust backend) and immediately followed with `onAddMaps`, which ran `enqueueMapSync` and overwrote Rust `state.maps` without limiters/DTCs. It now pulls authoritative backend maps via `bridgeGetWorkspaceMaps()`, updates the store via `setMaps(wsMaps, false)` + `refreshSafetyOverview()` without clobbering backend state, and preserves browser fallback.
4. **2D Tables, 1D Curves, 3D Surface & Detached Windows:** `HeatmapTable`, `CurveProfileChart`, and `Surface3DView` share the serialized write queue (`enqueueWrite`) and race-guarded extraction hook (`useMapMatrix.ts` keyed by `activeDocId + romRevision + mapDef`), keeping split 2D/3D selections, `SYNCGROUP` peers, `undoStatus`, and detached OS studio windows (`workspace-snapshot`, `rom-updated`) synchronized.
5. **Map Memory (`RomMemoryMapView.tsx`), Hex Inspector (`HexdumpView.tsx`), and Waveform (`KiviWaveform.tsx`):** `HexdumpView` flushes its 4 KiB LRU page and diff-baseline caches whenever `romRevision`, `data`, or `activeDocId` changes; byte writes (`patchRomBytes`) bump `romRevision`, which triggers `useAppRomSyncEffects` to re-extract `activeMatrix`/`rawMatrix` for affected tables and invalidates `checksumStatus`. `RomMemoryMapView` refreshes code cross-references (`bridgeInspectCodeXref`) automatically whenever `memoryMap` or `activeDocId` updates.
