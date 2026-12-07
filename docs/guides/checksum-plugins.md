# Checksum Engines and JSON Plugins

`kivi-checksum` verifies and repairs ROM integrity blocks before saving or flashing an edited ECU binary. It provides `56` registered OEM engines (`46` automotive/OEM entries in `oem::registry` plus `10` motorcycle/powersports engines in `multi_ecu`), XDF `<XDFCHECKSUM>` block evaluation (including `PLUGINMODULEID`, `FILENAME`, multi-pass interdependent block repair, CDATA entity decoding, and legacy `SUM1.0` / `TWOSCOMP1.0` / `ONESCOMP1.0` aliases), declarative JSON custom checksum plugins, and a static PE32 external plugin inspector + clean-room open CLI bridge. For full per-vehicle production sign-off rules (including modern RSA/TPROT handling), see the [ECU Sign-Off Matrix & Benchmarks](ecu-signoff-and-capabilities.md).

## 1. Built-In OEM Checksum Engines

Every registered engine reports a `ChecksumCoverage` tier (`Full`, `Partial`, or `Experimental`) and `flasher_may_be_required` flag via `list_oem_algorithms` / `verify_oem_by_id` / `repair_oem_by_id`, alongside automatic detection (`auto_detect_oem_checksums`).

### Motorcycle and Powersports OEM (`11` Entries incl. RH850)

| Algorithm ID | Engine Name | Scope and Algorithm |
|---|---|---|
| `honda_keihin_moto` | Honda (Keihin) | `48K–1 MiB` Keihin (`MKH`, `MKF`, `MKN`, `K64`, `MEL`, `MFL`, `MGP`, `MJC`, `MEE`, `KPP`, `KN6`, `48K`) 8-bit sum = 0 mod 256 |
| `yamaha_mt` | Yamaha MT series | MT-25 / MT-07 / MT-09 16-bit BE word sum = `0x5AA5` (`1 MiB`) or `0xE81F` (`896 KiB`) |
| `yamaha_aerox_rh850` | Yamaha Aerox Connected (RH850) | `1 MiB` `PBL_RH_TMC` calibration BE32 word balance (`0x080000..0x0BFC00 = 0x695A00A0` at `0x0BFBFC`; `Experimental`) |
| `bosch_mse6` | Bosch MSE6.0 | 16-bit BE word sum across `[start][end][cs][~cs]` descriptors |
| `bosch_mse8` | Bosch MSE8.0 | `256 KiB` block CRC-32 XOR `0xA18AFC77` with `1234567812341008` footer |
| `bosch_mg1` | Bosch MG1 (`MG1CA094`) | CRC-32 (seed `0x533F71C8`) over `DEADBEEF` blocks (standard update & GF(2) Keep-CRC; `Partial` — does not sign RSA) |
| `suzuki_denso_rh850` | Suzuki Denso RH850 | `2 MiB` RH850 trailer Field-1 CRC-16/CCITT-FALSE at `0x1FFAFE` (`Partial`; Field B/C external) |
| `dellorto_ecm` | Dell'Orto ECM | Bajaj/Dell'Orto `0xC0000` image `~byte_sum` of `0x80000..0x921FD` stored at `0x921FE` |
| `italjet_suzuki` | Italjet / Suzuki-type ECU | `0x80000` image 16-bit LE byte sum `0x20000..end` with complement near `AA55CC33` |
| `qh250` | QH250 (`E2400`) | `0x140000` image 16-bit BE word sum of `0..0x7FEF = 0` stored at `0x7FEE` |
| `continental_m3c` | Continental M3C (`MC9S12X`) | `CRC-16/MODBUS` over `FFFFFFFF`-prefixed PPAGE descriptors (KTM/Husqvarna) |

### Siemens / Continental BMW and Mini (`10` Engines)

| Algorithm ID | Engine Name | Scope and Algorithm |
|---|---|---|
| `bmw_ms41` | BMW Siemens MS41 | `256 KiB` full / `24 KiB` partial CRC-16/ARC boot and calibration tables |
| `bmw_ms42` | BMW Siemens MS42 | `512 KiB` (`0110C6`) calibration (`0x4FEE0`) and program (`0x50306`) CRC-16/ARC |
| `bmw_ms43` | BMW Siemens MS43 | `512 KiB` boot/program/calibration CRC-16/ARC + dynamic C166 far-pointer dual `SUM32` sums (`430055`/`430056`/`430069`) |
| `bmw_ms45` | BMW Siemens MS45 / MS45.1 | `1 MiB` (`@0x1F800`/`@0x20000`/`@0x40100`) & `118,784 B` partial (`@0x100`) `CRC-32/MPEG-2` (RSA-512 preserved; `Partial` tier) |
| `bmw_msd80` | BMW Continental MSD80 / MSD81 | `2 MiB` (`@0x300..@0x80300`) & `255,744 B` partial `CRC-32/MPEG-2` (`Partial`; RSA zones untouched) |
| `bmw_mss54` | BMW Siemens MSS52 / MSS54 / MSS54HP | `32/64 KiB` partial (`init=0x4400` & chained bank `CRC-16/ARC`) and `512 KiB / 1 MiB` full Master (`MM`) / Slave (`SS`) boot + cal (`Full`) |
| `bmw_mss60` | BMW Siemens MSS60 (`E9x M3 S65`) | `MPC563` `5A5A5A5A` IGN/INJ Program IEEE CRC-32 (`Partial`; RSA-1024 `@+0x40` & parameter zone preserved) |
| `bmw_gs20` | BMW Siemens GS20 TCU | `64 KiB` calibration (LE16 at `0x0D`, with byte-swapped BE16 diagnostic note) / `256 KiB` program CRC-16/ARC |
| `bmw_smg2` | BMW Siemens SMG II TCU | `32 KiB` data CRC-16/ARC init `0x7878` at `8320` |
| `mini_ems2k` | Mini Siemens EMS2000 | `512 KiB` 3x CRC-16/ARC (calibration at `0x77FE0` repairable) |

### GM Delco PCM (1 Multi-Family Engine)

| Algorithm ID | Engine Name | Scope and Algorithm |
|---|---|---|
| `gm_pcm` | GM Delco PCM | Auto-detects P01, P59, P08, P10, P12, E38, E39, E92, and E54 segment word sums and CRC-16 CVNs (aliases `gm_p01`, `gm_p59`, `gm_e38`, `gm_e39`, `gm_e92` also accepted) |

### Bosch, Volvo, VAG, and Sagem (`12` Engines)

| Algorithm ID | Engine Name | Scope and Algorithm |
|---|---|---|
| `bmw_motronic_classic` | BMW Bosch Motronic M1.x / M3.x | Classic `32/64/128 KiB` DME `157/173/402/403/404/405/413/484/590/950/990` byte/word sums (MIT-ported) |
| `volvo_m44` | Volvo Bosch Motronic M4.4 | `128 KiB` dual `64 KiB` banks BE16 byte sum at `0x0FF00` & `0x1FF00` (`Full`) |
| `bosch_edc15` | Bosch VAG EDC15P/V/VM | TDI v4.1 / v4.1v2 / v4.1-2002 rotating XOR/sub zone checksums |
| `bosch_edc16` | Bosch EDC16U (`FADECAFE`) | Descriptor-based BE32 sum = `0xD01FE500` across BMW/Opel/PSA `0x100`-aligned regions |
| `vag_haldex_cal` | VAG Haldex 4Motion CAL (block 2) | 16-bit LE one's-complement word sum stored at `0x18` |
| `vag_haldex_asw` | VAG Haldex 4Motion ASW (block 3) | 16-bit LE one's-complement word sum stored at `0x208` |
| `vag_me7xx_crc` | VAG Bosch ME7.XX CRC-32 | C166 signature-driven 3-zone ME7.x CRC-32 verifier and repair |
| `bosch_me3x` | Bosch M3.x / M5.x | `128/256 KiB` page-marker byte sum verifier and repair |
| `bosch_m797` | Hyundai Bosch M7.9.7 | `512 KiB` 5-zone LE16 sum at `0x7FFE0` |
| `bosch_china_m797` | China Bosch M7.9.7 | `1 MiB` 2-zone LE16 sum at `0xFFFE8` |
| `bosch_me745` | Citroen Bosch ME7.4.5 | `832 KiB` page blocks + 3x CRC-32 |
| `sagem_samand` | Sagem Iran Khodro Samand | `832 KiB` dual `sum8` main and tail verifier and repair |

### Subaru and Mitsubishi (9 Engines)

| Algorithm ID | Engine Name | Scope and Algorithm |
|---|---|---|
| `subaru_denso_sh7xxx` | Subaru / Mazda Denso SH7xxx / Diesel | Auto-discovered 12-byte BE descriptors (`3+` Subaru & `2`-record Mazda SkyActiv-D, dynamic Petrol/Diesel mode) |
| `subaru_hitachi_m32r_kline` | Subaru Hitachi M32R K-Line | `512 KiB` `sum8`/`xor8` + `0x5AA5` balance at `0x7FFFA` |
| `subaru_hitachi_m32r_can` | Subaru Hitachi M32R CAN | `512 KiB` multi-zone BE32 `sum`/`XOR` + `0x5AA5` balance |
| `subaru_hitachi_sh7058` | Subaru Hitachi SH7058 CAN | `1 MiB` multi-zone BE32 `sum`/`XOR` + `0x5AA5A55A` balance at `0xFFFF8` |
| `subaru_hitachi_sh72543r` | Subaru Hitachi SH72531 / SH72543R | `1.5/2/2.5 MiB` BE16 sum = `0x5AA5` balanced at `end-2` (`0x5555..0xAAAA` auto-detected) |
| `subaru_hitachi_tcu_m32r` | Subaru Hitachi M32R CAN TCU | BE32 at `0x8020` balance + two's complement at `0x8000` |
| `subaru_denso_tcu_sh7055` | Subaru Denso SH7055 TCU | `512 KiB` 12-area BE16 sum = `0x5AA5` at `0x7FFF4` |
| `mitsu_mh8104_tcu` | Mitsubishi MH8104 CAN CVT TCU | `512 KiB` BE32 balance at `0x81FC` targeting `0x5AA45AAB` |
| `subaru_hitachi_rh850` | Subaru Hitachi RH850 | `4 MiB` RH850 LE16 word sum targeting `0x5AA5` balance at `@0x3EFF7E` (`Experimental` tier) |

### Modern Bosch TriCore/MG1, ME7/MED9 Multipoint, VAG Simos/DSG, Ford/PSA SID, Korean, Saab, and Commercial Diesel (`13` Engines)

| Algorithm ID | Engine Name | Coverage | Scope and Algorithm |
|---|---|---|---|
| `vag_simos_crc32` | VAG Continental Simos 8/12/18 | `Partial` | Descriptor header & full-flash TriCore CRC32-MPEG2 repair (`ECM3` `[hi32_le, lo32_le]` monitor & RSA boot signature require flasher) |
| `vag_dq250_jamcrc` | VAG DSG DQ250 MQB | `Partial` | MQB DQ250 trailer JAMCRC (~CRC32 IEEE LE at `len - 4`) |
| `vag_dq381_crc32` | VAG DSG DQ381 | `Partial` | Header `[0x38..0x48]` BE IEEE CRC-32 (`0x44`) |
| `bosch_tricore_med17_auto` | Bosch TriCore `MED17` / `EDC17` / `MEVD17` Auto-Scanner | `Partial` | Parses `FADECAFE`/`CAFEAFFE` (`0x00` CRC32, `0x01` ADD32, `0x10` ADD16) & `0xDEADBEEF` descriptors, runs verify-only RSA-1024 (`e=3`) RIPEMD-160 digest checks (`140` public keys), and performs `GF(2)` CRC32/ADD32/ADD16 repair while preserving OEM RSA/TPROT signatures untouched |
| `bosch_mg1_auto` | Bosch MG1 / MD1 (PowerPC BE & TriCore LE) | `Partial` | Parses `00090002` BE (`SPC5777M`) / `09000002` LE (`TC298`/`TC3xx`) + `12345678` fill IEEE CRC-32 blocks; OEM `FEEDAFFE`/`FEAFEDFE` RSA & secondary seeds preserved untouched |
| `bosch_multipoint` | Bosch ME7/MED9 Self-Describing Multipoint Tables | `Partial` | Scans 16-byte `[start][end][val][~val]` tuples (`sum32-words-le/be`, `sum32-dwords-le/be`, `sum32-bytes`, `crc32-ieee` across 7 bases including `0x00810000` for BMW `ME7.2` 64 KiB, interior & contiguous edge-row flanking detection + self-covering additive multi-pass repair; external/RSA zones preserved untouched) |
| `hyundai_simk4x` | Hyundai/Kia Siemens SIMK41/SIMK43 | `Partial` | Boot/calibration area CRC/checksum verification & repair (`<= 512 KiB`) |
| `hyundai_sim2k250` | Hyundai/Kia Continental SIM2K-250 / 251 / 260 | `Partial` | `2.5 MiB` / `2.625 MiB` multi-block `CRC-32/MPEG-2` including `@0x200400` CAL (`Partial`; RSA boot flasher caution) |
| `ford_sid208_209` | Ford Continental SID208 / SID209 | `Partial` | `2/4 MiB` TriCore `CRC-32/MPEG-2` descriptors + 64-bit accumulator MAC (`0x0123456789ABCDEF` sentinel; OEM RSA/TPROT preserved) |
| `psa_sid803` | PSA Peugeot/Citroen Siemens SID803 / SID803A | `Partial` | `2 MiB` MPC555 Boot (`@0x8000`), Program (`@0x20040`), and Calibration (`@0x100000`) `CRC-32/MPEG-2` repair (secondary 64-bit `Cks2` `@0x1000B0` external) |
| `saab_trionic5` | Saab Trionic 5 (T5.2 / T5.5) | `Full` | Dual-half BE32 word-sum verification and repair (`256 KiB` / `128 KiB`) |
| `saab_trionic7` | Saab Trionic 7 (`M68332`) | `Full` | `512 KiB` backward TLV footer `0xFB` BE32 word sum + `0xF2` keyed XOR sum |
| `isuzu_transtron` | Isuzu Transtron `SH705x` / `SH725xx` | `Full` | `512 KiB – 3.75 MiB` BE32 zero-sum word balance verification & repair |

Cryptographic OEM digital signatures (such as RSA-1024/2048 / TPROT tuning protection blocks and SECOC MCUs) require manufacturer private keys and cannot be regenerated offline.

---

## 2. Declarative JSON Custom Checksum Plugins

You can define custom checksum ranges in plain JSON using the `CustomChecksumPlugin` schema from `crates/kivi-checksum/src/custom_plugin.rs`. Standard JSON numbers must be written in decimal because JSON syntax does not allow `0x` hexadecimal literals.

### Top-Level Schema

| Field | Type | Required | Description |
|---|---|---|---|
| `id` | string | Yes | Unique non-empty identifier (for example `"custom_ecu_v1"`) |
| `name` | string | Yes | Human-readable display name shown in the workbench UI |
| `family` | string | Yes | ECU or protocol family grouping label |
| `notes` | string or `null` | No | Optional implementation or address layout notes |
| `min_rom_size` | integer or `null` | No | Optional minimum accepted ROM size in bytes |
| `max_rom_size` | integer or `null` | No | Optional maximum accepted ROM size in bytes |
| `blocks` | array (`1..=64`) | Yes | Ordered list of `CustomChecksumBlock` entries (`MAX_CUSTOM_PLUGIN_BLOCKS = 64`) |

### Block Schema (`blocks[]`)

| Field | Type | Required | Description |
|---|---|---|---|
| `name` | string | Yes | Non-empty block label |
| `start` | integer | Yes | Inclusive start byte offset in decimal |
| `end_inclusive` | integer | Yes | Inclusive end byte offset (`>= start` and `< rom.len()`) |
| `store_offset` | integer | Yes | Byte offset where the checksum word is stored (`store_offset + width_bits / 8 <= rom.len()`) |
| `width_bits` | `8` \| `16` \| `32` | Yes | Checksum word size in bits |
| `endianness` | `"Big"` \| `"Little"` | Yes | Byte order used both for multi-byte word accumulation and stored word reading/writing |
| `algorithm` | enum string | Yes | One of the 10 supported algorithms below |
| `exclude_store_from_range` | boolean | No | Defaults to `true`; skips the bytes at `store_offset..store_offset + width_bytes` if they fall inside `start..=end_inclusive` |
| `target_magic` | integer or `null` | No | Optional constant target `magic` (supported only for `"Sum"` and `"TwosComplement"`), solving `(magic - sum) mod 2^width_bits` so total sum equals `target_magic` |

### Supported `algorithm` Values and Bit Widths

| `algorithm` | Allowed `width_bits` | Computation Summary |
|---|---|---|
| `"Sum"` | `8`, `16`, `32` | Wrapping word sum (`magic.wrapping_sub(sum)` if `target_magic` is set) |
| `"TwosComplement"` | `8`, `16`, `32` | `target_magic.unwrap_or(0).wrapping_sub(sum)` masked to `width_bits` |
| `"OnesComplement"` | `8`, `16`, `32` | Bitwise `!sum` masked to `width_bits` |
| `"Xor"` | `8`, `16`, `32` | Bitwise XOR across words of `width_bits` width |
| `"Crc8Maxim"` | `8` | 8-bit Maxim/Dallas CRC (polynomial `0x31` reflected) |
| `"Crc16Ccitt"` | `16` | 16-bit CCITT-FALSE CRC (`0x1021`, init `0xFFFF`) |
| `"Crc16Arc"` | `16` | 16-bit ARC / IBM CRC |
| `"Crc32Ieee"` | `32` | Standard ISO-HDLC / IEEE CRC-32 |
| `"Crc32Castagnoli"` | `32` | CRC-32C (Castagnoli) |
| `"Crc32Simos"` | `32` | Unreflected Simos CRC-32 |

---

## 3. JSON Examples

### Example A: Dual-Block Plugin (`Sum16 TwosComplement` + `CRC32 IEEE`)

Matches the built-in template returned by `sample_custom_checksum_plugin_json()` (block 1 covers bytes `0..127` with stored word at `126` / `0x7E`; block 2 covers `128..251` with little-endian CRC-32 at `252` / `0xFC`):

```json
{
  "id": "example_dual_block_v1",
  "name": "Example Dual-Block ECU Plugin",
  "family": "Generic 16-bit + CRC32",
  "notes": "Adjust start/end_inclusive/store_offset addresses for your ROM layout.",
  "min_rom_size": 256,
  "max_rom_size": null,
  "blocks": [
    {
      "name": "Calibration Sum16 Two's Complement",
      "start": 0,
      "end_inclusive": 127,
      "store_offset": 126,
      "width_bits": 16,
      "endianness": "Big",
      "algorithm": "TwosComplement",
      "exclude_store_from_range": true,
      "target_magic": null
    },
    {
      "name": "Code Footer CRC32 IEEE",
      "start": 128,
      "end_inclusive": 251,
      "store_offset": 252,
      "width_bits": 32,
      "endianness": "Little",
      "algorithm": "Crc32Ieee",
      "exclude_store_from_range": true,
      "target_magic": null
    }
  ]
}
```

### Example B: Constant-Target Balance Word (`0x5AA5` = `23205`)

When an ECU expects a 16-bit Big Endian sum across `0x00000..0x7FFFF` (`0..524287`) including a balance word at `0x7FFFE` (`524286`) to equal `0x5AA5` (`23205`), set `algorithm` to `"Sum"`, `exclude_store_from_range` to `true`, and `target_magic` to `23205`:

```json
{
  "id": "example_5aa5_balance_v1",
  "name": "512 KiB 0x5AA5 Word-Balance ECU",
  "family": "Custom 16-bit Balance",
  "notes": "Writes (23205 - sum) mod 65536 to offset 0x7FFFE.",
  "min_rom_size": 524288,
  "max_rom_size": 524288,
  "blocks": [
    {
      "name": "Main 512 KiB Word Sum Balance",
      "start": 0,
      "end_inclusive": 524287,
      "store_offset": 524286,
      "width_bits": 16,
      "endianness": "Big",
      "algorithm": "Sum",
      "exclude_store_from_range": true,
      "target_magic": 23205
    }
  ]
}
```

---

## 4. Common Validation Errors

| Error Condition | Reason and Fix |
|---|---|
| `Plugin 'id' cannot be empty` / `name` empty | Supply non-empty `id`, `name`, and `name` inside every block. |
| `Plugin defines N blocks (max 64)` | Keep `blocks.length` between `1` and `64`. |
| `end_inclusive is before start` or `exceeds ROM length` | Ensure `start <= end_inclusive < rom.len()`. |
| `width_bits must be 8, 16, or 32` | Use integer `8`, `16`, or `32` only. |
| `algorithm ... is incompatible with X-bit width` | Match CRC algorithms to their native width (`Crc8Maxim` = `8`, `Crc16*` = `16`, `Crc32*` = `32`). |
| `target_magic is only supported with Sum or TwosComplement` | Set `target_magic` to `null` for `OnesComplement`, `Xor`, and all CRC algorithms. |

---

## 5. External Checksum Plugins (`DEV###.dll` Static Inspector & Open CLI Bridge)

In `Calibration Workbench -> Checksums`, kiviTuner provides a cross-platform **External Checksum Plugins** inspector (`crates/kivi-checksum/src/external_dll.rs` + `src-tauri/src/commands/external_dll.rs`):

- **Zero-Execution Static PE32 Analysis:** Scanning a plugin folder parses PE headers (`MZ` / `PE\0\0`), section tables (`UPX0`/`UPX1`), `_DefDLLProc@12` / `DefDLLProc` export tables, MSVC/MFC80 host-check markers (`GetTickCount`, `IsDebuggerPresent`, `MFC80`, `MSVCR80`), and ASCII ECU description hints directly in pure Rust without loading third-party binaries into kiviTuner's process.
- **Native Equivalence Hints:** Well-known `DEV###` filenames map directly to built-in cross-platform kiviTuner engines (for example `DEV023` -> `bmw_mss54`, `DEV057` -> `bosch_multipoint`, `DEV067` -> `bosch_edc16`, `DEV098` -> `bmw_msd80`, `DEV137` -> `ford_sid208_209`) with a one-click `Use Native` button.
- **Security & License Boundary:** Proprietary host-authenticated WinOLS DLLs (`host_auth_required`, including MSVC/MFC80 `GetTickCount`/`IsDebuggerPresent` host-challenge modules) and UPX-packed binaries (`packed_upx`) are flagged statically and **never bypassed or spoofed**; kiviTuner does not bundle proprietary DLLs or Windows executables.
- **Open `DefDLLProc` C Bridge (`tools/winols_bridge/main.c`):** Provided as clean-room `GPL-3.0-or-later` C source calling documented `DefDLLProc(opcode, param1, param2)` opcodes (`0x78`/`0x75`/`0x6F`/`0x70`/`0x71`) over isolated temporary files for unprotected open third-party plugins (natively on Windows or via Wine on Linux/macOS when compiled by the user).
- **Native Cross-Platform CLI JSON Plugins:** Executable binaries or scripts (`.py` / `.sh` / `.mjs` / native ELF/Mach-O) can implement `--action verify|repair --rom <in> --out <out>` printing single-line JSON `{"status":"ok|stale|error","ok":true|false,"modified":true|false,"message":"..."}` to stdout. Repairs commit to the workspace only when the active document ID, SHA-256 hash, and `rom_revision` match the pre-run snapshot (`apply_repaired_slice_if_unchanged`).
