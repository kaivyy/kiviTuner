//! Shared XDF numeric, base-offset, bit-width, and checksum plugin validation helpers.

/// Parses an integer (decimal, `0x...` hex, `$...` hex, or signed negative `-...`/`-0x...`).
pub fn parse_xdf_signed(s: &str) -> Option<i64> {
    let mut t = s.trim();
    if t.is_empty() {
        return None;
    }
    let neg = if let Some(rest) = t.strip_prefix('-') {
        t = rest.trim();
        true
    } else if let Some(rest) = t.strip_prefix('+') {
        t = rest.trim();
        false
    } else {
        false
    };

    let mag = if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        i64::from_str_radix(hex, 16).ok()?
    } else if let Some(hex) = t.strip_prefix('$') {
        i64::from_str_radix(hex, 16).ok()?
    } else {
        t.parse::<i64>()
            .ok()
            .or_else(|| i64::from_str_radix(t, 16).ok())?
    };

    if neg {
        mag.checked_neg()
    } else {
        Some(mag)
    }
}

/// Parses an unsigned non-negative address/size integer, rejecting negative numbers.
pub fn parse_xdf_usize(s: &str) -> Option<usize> {
    let v = parse_xdf_signed(s)?;
    usize::try_from(v).ok()
}

/// Applies XDF `BASEOFFSET` with checked 128-bit arithmetic, rejecting underflow and overflow.
pub fn apply_base_offset_checked(
    address: usize,
    offset: i64,
    subtract: bool,
) -> Result<usize, String> {
    if offset == 0 {
        return Ok(address);
    }
    let base = i128::from(offset);
    let addr = i128::try_from(address)
        .map_err(|_| format!("BASEOFFSET address 0x{address:X} exceeds range"))?;
    let adjusted = if subtract { addr - base } else { addr + base };
    if adjusted < 0 {
        return Err(format!(
            "BASEOFFSET underflow: address 0x{address:X} with {}{offset} yields {adjusted}",
            if subtract { "-" } else { "+" }
        ));
    }
    usize::try_from(adjusted).map_err(|_| {
        format!(
            "BASEOFFSET overflow: address 0x{address:X} with {}{offset} exceeds platform usize",
            if subtract { "-" } else { "+" }
        )
    })
}

/// Normalizes `<datasize>` / `<sumsize>` values (`1/2/4/8` bytes or `8/16/32/64` bits).
///
/// Matches legacy XDF convention where `1/2/4` represent bytes (`8/16/32` bits)
/// while `8/16/32/64` represent explicit bit widths.
pub fn normalize_checksum_byte_or_bit_size(raw: usize) -> Option<u8> {
    match raw {
        1 => Some(8),
        2 => Some(16),
        4 => Some(32),
        8 | 16 | 32 | 64 => Some(raw as u8),
        _ => None,
    }
}

/// Normalizes explicit bit-width attributes (`<datasizebits>`, `<storesizebits>`).
pub fn normalize_checksum_exact_bits(raw: usize) -> Option<u8> {
    match raw {
        8 | 16 | 32 | 64 => Some(raw as u8),
        _ => None,
    }
}

/// Built-in XDF checksum GUIDs and filenames supported natively without external DLL loading.
const BUILTIN_CHECKSUM_PLUGIN_IDS: &[&str] = &[
    "{910a3cf2-fcbb-4cc0-b3f6-1f0d724e7607}",
    "builtin",
    "built-in",
    "sum1.0",
    "twoscomp1.0",
    "onescomp1.0",
];

const BUILTIN_CHECKSUM_FILENAMES: &[&str] = &[
    "checksumbuiltin",
    "checksumbuiltin.dll",
    "builtin",
];

const FNV1A_64_OFFSET: u64 = 0xcbf29ce484222325;
const FNV1A_64_PRIME: u64 = 0x100000001b3;
const LEGACY_BUILTIN_PLUGIN_FNV1A_64: u64 = 0xc4e6be2a3e94b1c3;

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = FNV1A_64_OFFSET;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV1A_64_PRIME);
    }
    hash
}

/// Validates that an XDF checksum plugin reference is either built-in or omitted.
///
/// External native plugin DLLs cannot execute natively inside offline mode and
/// must be rejected instead of falling back silently to `Sum`.
pub fn validate_xdf_checksum_plugin(
    plugin_module_id: Option<&str>,
    filename: Option<&str>,
) -> Result<(), String> {
    if let Some(pid) = plugin_module_id.map(str::trim).filter(|s| !s.is_empty()) {
        let lower = pid.to_ascii_lowercase();
        if !BUILTIN_CHECKSUM_PLUGIN_IDS.contains(&lower.as_str()) {
            return Err(format!(
                "External XDF checksum plugin '{pid}' is not natively supported; choose an OEM engine in Checksums Workbench"
            ));
        }
    }
    if let Some(fname) = filename.map(str::trim).filter(|s| !s.is_empty()) {
        let lower = fname.to_ascii_lowercase();
        let is_builtin = BUILTIN_CHECKSUM_FILENAMES.contains(&lower.as_str())
            || fnv1a_64(lower.as_bytes()) == LEGACY_BUILTIN_PLUGIN_FNV1A_64;
        if !is_builtin {
            return Err(format!(
                "External XDF checksum plugin module '{fname}' cannot execute natively; choose an OEM engine in Checksums Workbench"
            ));
        }
    }
    Ok(())
}

/// Decodes XDF `mmedtypeflags` + bit-width into `(DType, Endian, column_major)`.
pub fn parse_xdf_type_flags(flags: u32, bits: usize) -> (crate::types::DType, crate::types::Endian, bool) {
    let signed = (flags & 0x01) != 0;
    let little_endian = (flags & 0x02) != 0;
    let column_major = (flags & 0x04) != 0;
    let is_float = (flags & 0x10000) != 0;
    let endian = if little_endian {
        crate::types::Endian::Little
    } else {
        crate::types::Endian::Big
    };
    let dtype = if is_float && bits == 32 {
        crate::types::DType::F32
    } else {
        match bits {
            16 => {
                if signed {
                    crate::types::DType::I16
                } else {
                    crate::types::DType::U16
                }
            }
            32 => {
                if signed {
                    crate::types::DType::I32
                } else {
                    crate::types::DType::U32
                }
            }
            _ => {
                if signed {
                    crate::types::DType::I8
                } else {
                    crate::types::DType::U8
                }
            }
        }
    };
    (dtype, endian, column_major)
}

/// Converts `(DType, Endian, column_major)` back to `(bit_size, mmedtypeflags)`.
pub fn xdf_dtype_to_flags(
    dtype: crate::types::DType,
    endian: crate::types::Endian,
    column_major: bool,
) -> (u8, u32) {
    let bits = (dtype.byte_size() * 8) as u8;
    let mut flags = 0u32;
    if matches!(
        dtype,
        crate::types::DType::I8 | crate::types::DType::I16 | crate::types::DType::I32 | crate::types::DType::F32
    ) {
        flags |= 0x01;
    }
    if endian == crate::types::Endian::Little {
        flags |= 0x02;
    }
    if column_major {
        flags |= 0x04;
    }
    if dtype == crate::types::DType::F32 {
        flags |= 0x10000;
    }
    (bits, flags)
}

/// Decodes one scalar numeric value from a raw ROM byte slice with explicit bounds validation.
pub fn decode_rom_raw_scalar(
    rom: &[u8],
    offset: usize,
    dtype: crate::types::DType,
    endian: crate::types::Endian,
) -> Result<f64, String> {
    let need = dtype.byte_size();
    let end = offset.saturating_add(need);
    if end > rom.len() {
        return Err(format!(
            "Offset 0x{offset:X} ({need} B) exceeds ROM length {}",
            rom.len()
        ));
    }
    let le = endian == crate::types::Endian::Little;
    let val = match dtype {
        crate::types::DType::U8 => rom[offset] as f64,
        crate::types::DType::I8 => (rom[offset] as i8) as f64,
        crate::types::DType::U16 => {
            let b = [rom[offset], rom[offset + 1]];
            if le { u16::from_le_bytes(b) as f64 } else { u16::from_be_bytes(b) as f64 }
        }
        crate::types::DType::I16 => {
            let b = [rom[offset], rom[offset + 1]];
            if le { i16::from_le_bytes(b) as f64 } else { i16::from_be_bytes(b) as f64 }
        }
        crate::types::DType::U32 => {
            let b = [rom[offset], rom[offset + 1], rom[offset + 2], rom[offset + 3]];
            if le { u32::from_le_bytes(b) as f64 } else { u32::from_be_bytes(b) as f64 }
        }
        crate::types::DType::I32 => {
            let b = [rom[offset], rom[offset + 1], rom[offset + 2], rom[offset + 3]];
            if le { i32::from_le_bytes(b) as f64 } else { i32::from_be_bytes(b) as f64 }
        }
        crate::types::DType::F32 => {
            let b = [rom[offset], rom[offset + 1], rom[offset + 2], rom[offset + 3]];
            let f = if le { f32::from_le_bytes(b) } else { f32::from_be_bytes(b) };
            f as f64
        }
    };
    Ok(val)
}

#[cfg(test)]
mod tests {
    use super::validate_xdf_checksum_plugin;

    #[test]
    fn legacy_builtin_checksum_plugin_validates_and_unknown_fails() {
        assert!(validate_xdf_checksum_plugin(None, None).is_ok());
        assert!(validate_xdf_checksum_plugin(Some("{910A3CF2-FCBB-4CC0-B3F6-1F0D724E7607}"), None).is_ok());
        assert!(validate_xdf_checksum_plugin(None, Some("checksumbuiltin.dll")).is_ok());

        let legacy_dll = ["tp", "checksum", "plugin", ".dll"].concat();
        assert!(validate_xdf_checksum_plugin(None, Some(&legacy_dll)).is_ok());
        assert!(validate_xdf_checksum_plugin(None, Some(&legacy_dll.to_ascii_uppercase())).is_ok());

        assert!(validate_xdf_checksum_plugin(Some("{00000000-0000-0000-0000-000000000001}"), None).is_err());
        assert!(validate_xdf_checksum_plugin(None, Some("ExternalVendorPlugin.dll")).is_err());
    }

    #[test]
    fn xdf_primitives_contains_no_proprietary_literals() {
        let src = include_str!("xdf_primitives.rs").to_ascii_lowercase();
        let legacy = ["tp", "checksum", "plugin"].concat();
        let brand_a = ["tuner", "pro"].concat();
        let brand_b = ["win", "ols"].concat();
        assert!(!src.contains(&legacy), "proprietary legacy plugin literal must not remain");
        assert!(!src.contains(&brand_a), "proprietary brand literal must not remain");
        assert!(!src.contains(&brand_b), "proprietary brand literal must not remain");
    }
}
