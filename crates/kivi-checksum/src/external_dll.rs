//! Clean-room static metadata inspector for external checksum plugins.
//!
//! Supports:
//! 1. **Win32 PE32 `DEV###.dll` inspection (zero execution):** parses PE headers, section names
//!    (`UPX0`/`UPX1`), export directory entries (`_DefDLLProc@12` / `DefDLLProc`), and bounded ASCII
//!    hints to classify open plugins vs UPX-packed or host-authenticated proprietary WinOLS DLLs.
//! 2. **Cross-platform native CLI JSON plugins:** scripts/binaries speaking the open kiviTuner JSON
//!    plugin protocol (`--info` / `--action verify|repair --rom <in> --out <out>`).

use serde::{Deserialize, Serialize};
use std::path::Path;

const MAX_PLUGIN_INSPECT_BYTES: u64 = 32 * 1024 * 1024;
const MAX_DIR_PLUGINS: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalPluginKind {
    WinOlsDefDll,
    CliJsonPlugin,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalPluginCompat {
    /// PE32 DLL exposing `_DefDLLProc@12` / `DefDLLProc` without UPX packing or EVC host-auth markers.
    OpenDefDll,
    /// Cross-platform native executable or script (`--action verify|repair --rom <in> --out <out>`).
    CliExecutable,
    /// Proprietary EVC WinOLS plugin containing host challenge-response / `OLS` lock markers.
    HostAuthRequired,
    /// UPX-compressed binary (`UPX0`/`UPX1`); unpack offline or use a native kiviTuner engine.
    PackedUpx,
    /// Non-plugin file or unsupported ABI.
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalPluginInfo {
    pub dev_num: Option<u32>,
    pub file_name: String,
    pub path: String,
    pub size_bytes: u64,
    pub kind: ExternalPluginKind,
    pub is_pe32: bool,
    pub is_64bit: bool,
    pub is_dll: bool,
    pub upx_packed: bool,
    pub has_def_dll_proc: bool,
    pub compat: ExternalPluginCompat,
    pub compat_reason: String,
    pub description_hint: Option<String>,
    pub native_equivalent_id: Option<String>,
}

fn read_u16_le(b: &[u8], off: usize) -> Option<u16> {
    let s = b.get(off..off + 2)?;
    Some(u16::from_le_bytes([s[0], s[1]]))
}

fn read_u32_le(b: &[u8], off: usize) -> Option<u32> {
    let s = b.get(off..off + 4)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_cstr_bounded(b: &[u8], off: usize, max_len: usize) -> Option<String> {
    let tail = b.get(off..)?;
    let end = tail
        .iter()
        .take(max_len)
        .position(|&c| c == 0)
        .unwrap_or_else(|| tail.len().min(max_len));
    String::from_utf8(tail[..end].to_vec()).ok()
}

/// Parses `DEV###` from filenames like `DEV023.dll` or `dev137_custom.dll`.
pub fn parse_dev_number(file_name: &str) -> Option<u32> {
    let upper = file_name.to_ascii_uppercase();
    let idx = upper.find("DEV")?;
    let digits: String = upper[idx + 3..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse::<u32>().ok()
}

/// Maps well-known WinOLS `DEV###` IDs to native cross-platform `kivi-checksum` IDs when available.
pub fn suggest_native_equivalent(dev_num: u32) -> Option<&'static str> {
    match dev_num {
        1 | 2 | 3 | 5 | 8 | 10 | 11 | 13 | 36 | 37 | 39 | 40 => Some("bosch_edc15"),
        4 => Some("bmw_ms42"),
        14 => Some("bosch_m797"),
        18 => Some("bmw_ms43"),
        19 | 27 | 38 | 44 | 46 | 49 | 51 | 57 | 58 | 70 | 75 | 85 | 87 | 91 | 93 | 105 | 113
        | 123 | 141 => Some("bosch_multipoint"),
        20 => Some("bmw_ms41"),
        21 | 42 | 84 => Some("vag_me7xx_crc"),
        23 => Some("bmw_mss54"),
        29 => Some("mini_ems2k"),
        52 | 67 => Some("bosch_edc16"),
        77 => Some("bmw_ms45"),
        88 => Some("bosch_me745"),
        94 | 145 | 156 => Some("bosch_tricore_med17_auto"),
        98 => Some("bmw_msd80"),
        134 => Some("vag_simos_crc32"),
        137 => Some("ford_sid208_209"),
        _ => None,
    }
}

#[derive(Clone, Copy)]
struct PeSection {
    va: u32,
    vsize: u32,
    raw_ptr: u32,
    raw_size: u32,
}

fn rva_to_offset(rva: u32, sections: &[PeSection]) -> Option<usize> {
    for s in sections {
        let span = s.vsize.max(s.raw_size);
        if rva >= s.va && rva < s.va.saturating_add(span) {
            let delta = rva - s.va;
            if delta < s.raw_size {
                return Some(s.raw_ptr.saturating_add(delta) as usize);
            }
        }
    }
    None
}

fn contains_ascii(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

fn extract_ecu_hint(bytes: &[u8]) -> Option<String> {
    // Bounded printable ASCII scan for common ECU family prefixes without pulling arbitrary binary noise.
    const PREFIXES: &[&[u8]] = &[
        b"BOSCH ",
        b"SIEMENS ",
        b"CONTINENTAL ",
        b"FoMoCo ",
        b"DELPHI ",
        b"DENSO ",
        b"MARELLI ",
        b"KEFICO ",
        b"SIMOS",
        b"EDC1",
        b"MED1",
        b"MED9",
        b"SID2",
        b"SID8",
        b"MSS5",
    ];
    let scan_cap = bytes.len().min(2 * 1024 * 1024);
    let buf = &bytes[..scan_cap];
    for pat in PREFIXES {
        if let Some(pos) = buf.windows(pat.len()).position(|w| w == *pat) {
            let mut end = pos;
            while end < buf.len() && end - pos < 80 && (0x20..=0x7E).contains(&buf[end]) {
                end += 1;
            }
            if let Ok(s) = std::str::from_utf8(&buf[pos..end]) {
                let clean = s.trim();
                if clean.len() >= 5 {
                    return Some(clean.to_string());
                }
            }
        }
    }
    None
}

struct PeSummary {
    is_64bit: bool,
    is_dll: bool,
    upx_packed: bool,
    exports: Vec<String>,
}

fn parse_pe(bytes: &[u8]) -> Option<PeSummary> {
    if bytes.len() < 0x40 || &bytes[0..2] != b"MZ" {
        return None;
    }
    let lfanew = read_u32_le(bytes, 0x3C)? as usize;
    let lfanew_end = lfanew.checked_add(4)?;
    if bytes.get(lfanew..lfanew_end)? != b"PE\0\0" {
        return None;
    }
    let coff = lfanew_end;
    let num_sections = read_u16_le(bytes, coff.checked_add(2)?)? as usize;
    let opt_size = read_u16_le(bytes, coff.checked_add(16)?)? as usize;
    let characteristics = read_u16_le(bytes, coff.checked_add(18)?)?;
    let is_dll = (characteristics & 0x2000) != 0;

    let opt = coff.checked_add(20)?;
    let magic = read_u16_le(bytes, opt)?;
    let is_64bit = match magic {
        0x010B => false,
        0x020B => true,
        _ => return None,
    };
    let dd_offset = opt.checked_add(if is_64bit { 112 } else { 96 })?;
    let export_rva = read_u32_le(bytes, dd_offset).unwrap_or(0);

    let sec_table = opt.checked_add(opt_size)?;
    let max_secs = num_sections.min(64);
    let mut sections = Vec::with_capacity(max_secs);
    let mut upx_packed = false;
    for i in 0..max_secs {
        let off = sec_table.checked_add(i.checked_mul(40)?)?;
        let name_end = off.checked_add(8)?;
        let Some(name_slice) = bytes.get(off..name_end) else {
            break;
        };
        let is_upx = name_slice.starts_with(b"UPX");
        upx_packed |= is_upx;
        let vsize = read_u32_le(bytes, off.checked_add(8)?).unwrap_or(0);
        let va = read_u32_le(bytes, off.checked_add(12)?).unwrap_or(0);
        let raw_size = read_u32_le(bytes, off.checked_add(16)?).unwrap_or(0);
        let raw_ptr = read_u32_le(bytes, off.checked_add(20)?).unwrap_or(0);
        sections.push(PeSection {
            va,
            vsize,
            raw_ptr,
            raw_size,
        });
    }

    let mut exports = Vec::new();
    if export_rva != 0 {
        if let Some(exp_off) = rva_to_offset(export_rva, &sections) {
            let n_names = exp_off
                .checked_add(24)
                .and_then(|o| read_u32_le(bytes, o))
                .unwrap_or(0)
                .min(512) as usize;
            let names_rva = exp_off
                .checked_add(32)
                .and_then(|o| read_u32_le(bytes, o))
                .unwrap_or(0);
            if let Some(names_off) = rva_to_offset(names_rva, &sections) {
                for i in 0..n_names {
                    let Some(entry_off) = i.checked_mul(4).and_then(|d| names_off.checked_add(d)) else {
                        break;
                    };
                    let Some(name_rva) = read_u32_le(bytes, entry_off) else {
                        break;
                    };
                    if let Some(str_off) = rva_to_offset(name_rva, &sections) {
                        if let Some(sym) = read_cstr_bounded(bytes, str_off, 128) {
                            exports.push(sym);
                        }
                    }
                }
            }
        }
    }

    Some(PeSummary {
        is_64bit,
        is_dll,
        upx_packed,
        exports,
    })
}

fn is_cli_plugin_candidate(path: &Path, bytes: &[u8]) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if matches!(ext.as_str(), "py" | "sh" | "mjs" | "js") {
        return true;
    }
    bytes.starts_with(b"#!") || bytes.starts_with(b"\x7FELF") || bytes.starts_with(b"\xCF\xFA\xED\xFE")
}

/// Inspects an external checksum plugin statically (zero execution) from raw bytes.
pub fn inspect_external_plugin_bytes(path: &Path, bytes: &[u8]) -> ExternalPluginInfo {
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("plugin")
        .to_string();
    let dev_num = parse_dev_number(&file_name);
    let native_equivalent_id = dev_num.and_then(suggest_native_equivalent).map(ToString::to_string);
    let size_bytes = bytes.len() as u64;

    if let Some(pe) = parse_pe(bytes) {
        let has_def = pe
            .exports
            .iter()
            .any(|e| e == "_DefDLLProc@12" || e == "DefDLLProc");
        let description_hint = extract_ecu_hint(bytes);
        let has_evc_host_markers = has_def
            && ((contains_ascii(bytes, b"GetTickCount")
                && (contains_ascii(bytes, b"MFC80")
                    || contains_ascii(bytes, b"MSVCR80")
                    || contains_ascii(bytes, b"IsDebuggerPresent")
                    || contains_ascii(bytes, b"EVC")))
                || contains_ascii(bytes, b"OLS_")
                || contains_ascii(bytes, b"WinOLS"));

        let (kind, compat, compat_reason) = if pe.upx_packed {
            (
                ExternalPluginKind::WinOlsDefDll,
                ExternalPluginCompat::PackedUpx,
                "UPX-packed PE binary; unpack offline with `upx -d` or use a native kiviTuner engine."
                    .to_string(),
            )
        } else if has_evc_host_markers {
            (
                ExternalPluginKind::WinOlsDefDll,
                ExternalPluginCompat::HostAuthRequired,
                "Proprietary WinOLS DLL expects host-application authentication and cannot run via standalone bridges; use a native kiviTuner engine or official WinOLS host."
                    .to_string(),
            )
        } else if pe.is_dll && !pe.is_64bit && has_def {
            (
                ExternalPluginKind::WinOlsDefDll,
                ExternalPluginCompat::OpenDefDll,
                "32-bit PE DLL exports DefDLLProc without UPX packing; compatible with unprotected open-bridge execution on Windows or Wine."
                    .to_string(),
            )
        } else {
            (
                ExternalPluginKind::WinOlsDefDll,
                ExternalPluginCompat::Unsupported,
                "PE file does not export `_DefDLLProc@12` / `DefDLLProc` as a 32-bit plugin DLL."
                    .to_string(),
            )
        };

        return ExternalPluginInfo {
            dev_num,
            file_name,
            path: path.display().to_string(),
            size_bytes,
            kind,
            is_pe32: !pe.is_64bit,
            is_64bit: pe.is_64bit,
            is_dll: pe.is_dll,
            upx_packed: pe.upx_packed,
            has_def_dll_proc: has_def,
            compat,
            compat_reason,
            description_hint,
            native_equivalent_id,
        };
    }

    if is_cli_plugin_candidate(path, bytes) {
        return ExternalPluginInfo {
            dev_num,
            file_name,
            path: path.display().to_string(),
            size_bytes,
            kind: ExternalPluginKind::CliJsonPlugin,
            is_pe32: false,
            is_64bit: false,
            is_dll: false,
            upx_packed: false,
            has_def_dll_proc: false,
            compat: ExternalPluginCompat::CliExecutable,
            compat_reason: "Native cross-platform CLI JSON plugin candidate (--action verify|repair --rom <in> --out <out>)."
                .to_string(),
            description_hint: None,
            native_equivalent_id,
        };
    }

    ExternalPluginInfo {
        dev_num,
        file_name,
        path: path.display().to_string(),
        size_bytes,
        kind: ExternalPluginKind::Unknown,
        is_pe32: false,
        is_64bit: false,
        is_dll: false,
        upx_packed: false,
        has_def_dll_proc: false,
        compat: ExternalPluginCompat::Unsupported,
        compat_reason: "Unrecognized binary or script format.".to_string(),
        description_hint: None,
        native_equivalent_id,
    }
}

/// Inspects a single plugin file on disk with strict regular-file and size bounds.
pub fn inspect_external_plugin_file(path: &Path) -> Result<ExternalPluginInfo, String> {
    use std::io::Read;
    let file = std::fs::File::open(path)
        .map_err(|e| format!("Failed to open plugin '{}': {e}", path.display()))?;
    let meta = file
        .metadata()
        .map_err(|e| format!("Failed to stat plugin '{}': {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("Plugin path '{}' is not a regular file", path.display()));
    }
    if meta.len() > MAX_PLUGIN_INSPECT_BYTES {
        return Err(format!(
            "Plugin '{}' exceeds {} MiB inspection limit",
            path.display(),
            MAX_PLUGIN_INSPECT_BYTES / (1024 * 1024)
        ));
    }
    let mut buf = Vec::with_capacity(meta.len().min(4 * 1024 * 1024) as usize);
    file.take(MAX_PLUGIN_INSPECT_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Failed to read plugin '{}': {e}", path.display()))?;
    Ok(inspect_external_plugin_bytes(path, &buf))
}

/// Scans a directory non-recursively for `.dll` / `.py` / `.sh` / native CLI checksum plugins.
pub fn scan_external_plugins_in_dir(dir: &Path) -> Result<Vec<ExternalPluginInfo>, String> {
    let meta = std::fs::metadata(dir)
        .map_err(|e| format!("Failed to open plugin folder '{}': {e}", dir.display()))?;
    if !meta.is_dir() {
        return Err(format!("'{}' is not a directory", dir.display()));
    }
    let entries = std::fs::read_dir(dir)
        .map_err(|e| format!("Failed to read directory '{}': {e}", dir.display()))?;
    let mut plugins = Vec::new();
    for entry in entries.take(MAX_DIR_PLUGINS) {
        let Ok(entry) = entry else {
            continue;
        };
        let path = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if ext == "json" || ext == "md" || ext == "txt" {
            continue;
        }
        if let Ok(info) = inspect_external_plugin_file(&path) {
            if info.kind != ExternalPluginKind::Unknown {
                plugins.push(info);
            }
        }
    }
    plugins.sort_by(|a, b| a.dev_num.cmp(&b.dev_num).then_with(|| a.file_name.cmp(&b.file_name)));
    Ok(plugins)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_synthetic_pe32_dll(sec_name: &[u8; 8], export_name: &str, trailer: &[u8]) -> Vec<u8> {
        let mut buf = vec![0u8; 0x800];
        // DOS header
        buf[0..2].copy_from_slice(b"MZ");
        buf[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        // PE signature + COFF header @0x80
        let pe = 0x80usize;
        buf[pe..pe + 4].copy_from_slice(b"PE\0\0");
        buf[pe + 4 + 2..pe + 4 + 4].copy_from_slice(&1u16.to_le_bytes()); // 1 section
        buf[pe + 4 + 16..pe + 4 + 18].copy_from_slice(&224u16.to_le_bytes()); // opt size
        buf[pe + 4 + 18..pe + 4 + 20].copy_from_slice(&0x2102u16.to_le_bytes()); // DLL + 32bit
        // Optional header @pe+24
        let opt = pe + 24;
        buf[opt..opt + 2].copy_from_slice(&0x010Bu16.to_le_bytes()); // PE32
        buf[opt + 96..opt + 100].copy_from_slice(&0x1000u32.to_le_bytes()); // Export RVA
        buf[opt + 100..opt + 104].copy_from_slice(&0x200u32.to_le_bytes());
        // Section header #0 @opt+224
        let sec = opt + 224;
        buf[sec..sec + 8].copy_from_slice(sec_name);
        buf[sec + 8..sec + 12].copy_from_slice(&0x400u32.to_le_bytes()); // vsize
        buf[sec + 12..sec + 16].copy_from_slice(&0x1000u32.to_le_bytes()); // va
        buf[sec + 16..sec + 20].copy_from_slice(&0x400u32.to_le_bytes()); // raw_size
        buf[sec + 20..sec + 24].copy_from_slice(&0x400u32.to_le_bytes()); // raw_ptr
        // Export Directory @raw 0x400 (RVA 0x1000)
        buf[0x400 + 24..0x400 + 28].copy_from_slice(&1u32.to_le_bytes()); // NumberOfNames
        buf[0x400 + 32..0x400 + 36].copy_from_slice(&0x1040u32.to_le_bytes()); // AddressOfNames RVA
        buf[0x440..0x444].copy_from_slice(&0x1060u32.to_le_bytes()); // Name RVA -> 0x460
        let nb = export_name.as_bytes();
        buf[0x460..0x460 + nb.len()].copy_from_slice(nb);
        buf[0x460 + nb.len()] = 0;
        let end = 0x500 + trailer.len();
        if end > buf.len() {
            buf.resize(end, 0);
        }
        buf[0x500..end].copy_from_slice(trailer);
        buf
    }

    #[test]
    fn classifies_open_upx_and_host_auth_pe32_plugins() {
        let open_dll = build_synthetic_pe32_dll(b".rdata\0\0", "_DefDLLProc@12", b"BOSCH EDC16");
        let info_open = inspect_external_plugin_bytes(Path::new("/tmp/DEV067.dll"), &open_dll);
        assert_eq!(info_open.dev_num, Some(67));
        assert_eq!(info_open.compat, ExternalPluginCompat::OpenDefDll);
        assert_eq!(info_open.native_equivalent_id.as_deref(), Some("bosch_edc16"));
        assert!(info_open.has_def_dll_proc);

        let upx_dll = build_synthetic_pe32_dll(b"UPX0\0\0\0\0", "DefDLLProc", b"");
        let info_upx = inspect_external_plugin_bytes(Path::new("/tmp/DEV024.dll"), &upx_dll);
        assert_eq!(info_upx.compat, ExternalPluginCompat::PackedUpx);
        assert!(info_upx.upx_packed);

        let locked_dll = build_synthetic_pe32_dll(b".text\0\0\0", "_DefDLLProc@12", b"GetTickCount EVC WinOLS");
        let info_locked = inspect_external_plugin_bytes(Path::new("/tmp/DEV137.dll"), &locked_dll);
        assert_eq!(info_locked.compat, ExternalPluginCompat::HostAuthRequired);
        assert_eq!(info_locked.native_equivalent_id.as_deref(), Some("ford_sid208_209"));

        let cli = inspect_external_plugin_bytes(Path::new("/tmp/my_plugin.py"), b"#!/usr/bin/env python3\n");
        assert_eq!(cli.compat, ExternalPluginCompat::CliExecutable);
    }
}
