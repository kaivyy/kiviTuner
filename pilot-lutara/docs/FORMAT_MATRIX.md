# Supported File-Format Matrix (`pilot-lutara`)

Last audited against local `migration/lutara` (`9224d24`) offline crates and `pilot-lutara/src/`.
Every format entry distinguishes read-only inspection from editing or export support.
Original source files are never overwritten, and encrypted firmware containers are never decrypted speculatively.
Offline `kivi-defs::xdf` export uses `parse_xdf_bytes_validated_for_map` (`xdf_import.rs`), and portable 9-crate domain tests pass `1,395 passed; 0 failed; 9 ignored` on isolated branch `fix/kivi-scanner-portable-tests` (`50b264e`).

| Format | Extensions | Import / Read | Edit / Export | Validation & Safety Limits | Underlying Crate | Status (Post-Stage D) |
| --- | --- | --- | --- | --- | --- | --- |
| Raw ROM / BIN | `.bin`, `.rom`, `.ori`, `.mod` | Bounded 256 KiB chunked read (`MAX_BINARY_SIZE = 64 MiB`) | CoW shadow edit; atomic `Save As` (no-clobber, no-symlink, no source overwrite) | Rejects empty, directory, symlink, traversal, > 64 MiB | `kivi-core::ingest`, `memory_map` | `COMPLETE` (offline) |
| TunerPro XDF | `.xdf` (XML & legacy v1.11 binary header `0x05 0x22 0x97`) | XML parse + `<XDFCHECKSUM>` extraction | Offline `.xdf` export (`export_xdf_definitions`) | `MAX_DEF_FILE_BYTES = 32 MiB`, `MAX_XML_NESTING_DEPTH = 64`, OOB/invalid locked `read_only = true` | `kivi-defs::xdf`, `xdf_export`, `kivi-checksum::xdf_checksum` | `COMPLETE` (offline) |
| ASAP2 A2L | `.a2l` | Parse characteristics, conversions, layouts, address translation | Read-only import | Bounded `32 MiB`; unsupported types (`ASCII`/`Unknown`) and OOB locked `read_only = true` | `kivi-scanner::a2l_parse` | `COMPLETE` (read-only def import) |
| WinOLS KP | `.kp` (binary & plaintext `AR`) | Parse binary/plaintext map descriptors | Read-only import | Unknown elem type or OOB locked `read_only = true` | `kivi-scanner::kp_parse` | `COMPLETE` (read-only def import) |
| DAMOS / DAM | `.dam`, `.damos` | Parse map definitions | Read-only import | Bounded `32 MiB`; OOB/invalid locked `read_only = true` | `kivi-scanner::damos_parse` | `COMPLETE` (read-only def import) |
| WinOLS OLS | `.ols` | Project metadata, optional ROM image, map defs | Read-only import | Bounded ROM/def limits; OOB locked `read_only = true` | `kivi-formats::ols_project` | `COMPLETE` (read-only import) |
| ECUFlash / RomRaider XML | `.xml` | Parse ROM definitions | Read-only import | Bounded `32 MiB`; OOB/invalid locked `read_only = true` | `kivi-defs::ecu_xml` | `COMPLETE` (offline; `parity_workflows_tests.rs`) |
| TunerStudio INI | `.ini` | Parse constants & table bindings | Read-only import | Bounded `32 MiB`; OOB/invalid locked `read_only = true` | `kivi-defs::ecu_ini` | `COMPLETE` (offline; `parity_workflows_tests.rs`) |
| Delimited CSV/TSV defs | `.csv`, `.tsv` | Parse delimited map table definitions | TSV selection clipboard copy/paste | Bounded `32 MiB`; OOB/invalid locked `read_only = true` | `kivi-defs::csv_import` | `COMPLETE` (offline; `parity_workflows_tests.rs`) |
| kivi-JSON | `.json` | Load JSON map definitions | Export active definitions to `.json` | Schema validation + dedup + OOB read-only lock | `kivi-defs`, `serde_json` | `COMPLETE` (offline) |
| kiviTuner Project | `.kiviproj` (v1) | Load base ROM (Base64), `base_address`, commits, defs, savepoints, annotations | Atomic save (`MAX_KIVIPROJ_BYTES = 96 MiB`, `MAX_PROJECT_COMMITS = 256`) | Rejects bad version, traversal/NUL labels, bad Base64, OOB deltas; undoable checkout | `kivi-project::{delta, savepoints}` | `COMPLETE` (hardening in Stage D) |
| Volvo/Ford VBF | `.vbf` | Read-only segment inspection + CRC16 verify | Read-only (no write/flash) | Never flashes; read-only container inspection | `kivi-formats::vbf` | `COMPLETE` (read-only inspection) |
| VAG FRF / SGO / ODX | `.frf`, `.sgo`, `.odx` | Plaintext container classification & inspection | Read-only (no speculative decryption, no packing/flash) | Encrypted containers remain read-only; no bypass | `kivi-formats::container` | `COMPLETE` (read-only inspection; decryption `DEFERRED`) |
| Intel HEX | `.hex`, `.ihex` | Record parse, `02`/`04` extended addr, checksum, sparse segments, overlap/overflow guard | Atomic offline `I32HEX` export (`serialize_to_i32hex`) | Bounded `MAX_BINARY_SIZE` / `MAX_FIRMWARE_SPAN`; preserves `base_address` | `kivi-core::{hex_ingest, hex_export}` | `COMPLETE` (offline; `parity_workflows_tests.rs`) |
| Motorola S-Record | `.s19`, `.s28`, `.s37`, `.srec`, `.mot` | Record parse (`S1`/`S2`/`S3`), checksum, sparse segments, overlap/overflow guard | Atomic offline `S37` export (`serialize_to_s37`) | Bounded `MAX_BINARY_SIZE` / `MAX_FIRMWARE_SPAN`; preserves `base_address` | `kivi-core::{hex_ingest, hex_export}` | `COMPLETE` (offline; `parity_workflows_tests.rs`) |

## Safety Classification Notes

- **Edit/export formats** never overwrite the immutable source file (`save_shadow_as` / `write_bytes_atomic` enforce canonical path equality, Unix `(dev, ino)` hard-link identity, symlinked ancestor rejection, and `..` traversal rejection).
- **Firmware containers** (`.vbf`, `.frf`, `.sgo`, `.odx`) are inspection-only. No container is ever sent to a physical ECU or flasher from `pilot-lutara`.
- **Encrypted proprietary containers** (e.g., encrypted `.frf`) are intentionally NOT decrypted speculatively.
- **Unmapped or invalid definition entries** are retained visibly in the workspace with `read_only = true` rather than silently discarded or allowed to corrupt shadow RAM.

## Pre-`0.1.0-dev.8` Hardening Note (`a782d42`)

- `execute_save_as` clones an immutable CoW `MemoryMap` snapshot and streams `read_window_vec` for HEX/SREC export (`flat_cache_b = 0`).
- Offline updater manifest verification (`updater_model.rs`) validated structure + SHA-256 via `kivi_core::hash::compute_hashes` with `signature_crypto_verified: false` (superseded by `e94242e` below).

## Final Native Audit Delta (`383fa73`, `e94242e`)

- `.sgo` and `.odx` inspection in `formats_import.rs` now delegates directly to `kivi_formats` (`SgoContainer::parse_sgo` and `parse_odx_flash`) read-only with honest diagnostics on invalid/opaque containers.
- `file_save.rs` extracted from `file_workflow.rs` (`write_bytes_atomic` writes `&[u8]` directly without allocating a `MemoryMap`).
- `updater_model.rs` upgraded to real Ed25519 Minisign verification via `minisign-verify = "0.3.0"` against a pinned `TEST-ONLY SYNTHETIC` public key (`signature_crypto_verified: true` only on valid Ed25519 signature + matching SHA-256 + canonical metadata).
