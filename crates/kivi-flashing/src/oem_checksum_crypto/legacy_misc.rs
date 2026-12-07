/// 8. Saab Trionic 5 / 7 / 8 Security Access & End-Marker Checksum.
pub struct SaabTrionicSecurityAndChecksum;

impl SaabTrionicSecurityAndChecksum {
    /// Strictly calculates the Saab Trionic 8 (`T8`) 16-bit SecurityAccess key for levels `0x01`, `0xFB`, or `0xFD`,
    /// rejecting all unsupported levels instead of falling back silently.
    pub fn try_calculate_trionic8_access_key(seed: [u8; 2], level: u8) -> Result<[u8; 2], String> {
        let val = ((seed[0] as u32) << 8) | (seed[1] as u32);
        let mut key = (((val >> 5) | (val << 11)).wrapping_add(0xB988)) & 0xFFFF;
        match level {
            0x01 => {}
            0xFB => {
                key ^= 0x8749;
                key = key.wrapping_add(0x06D3) & 0xFFFF;
                key ^= 0xCFDF;
            }
            0xFD => {
                key /= 3;
                key ^= 0x8749;
                key = key.wrapping_add(0x0ACF) & 0xFFFF;
                key ^= 0x81BF;
            }
            other => {
                return Err(format!(
                    "Unsupported Saab Trionic 8 security level 0x{other:02X} (supported levels: 0x01, 0xFB, 0xFD)"
                ));
            }
        }
        Ok([((key >> 8) & 0xFF) as u8, (key & 0xFF) as u8])
    }

    /// Calculates the Saab Trionic 8 (`T8`) 16-bit SecurityAccess key for levels `0x01`, `0xFB`, or `0xFD`.
    /// Compatibility wrapper over [`Self::try_calculate_trionic8_access_key`]; returns `[0, 0]` on unsupported levels.
    pub fn calculate_trionic8_access_key(seed: [u8; 2], level: u8) -> [u8; 2] {
        Self::try_calculate_trionic8_access_key(seed, level).unwrap_or([0, 0])
    }

    /// Strictly calculates the Saab Trionic 7 (`T7`) 16-bit SecurityAccess key across `KnockKnock` methods `0..=4`,
    /// rejecting unsupported methods instead of skipping the method-specific step.
    pub fn try_calculate_trionic7_access_key(seed: u16, method: u8) -> Result<u16, String> {
        let mut key = (seed as u32) << 2;
        key &= 0xFFFF;
        match method {
            0 => {
                key ^= 0x8142;
                key = key.wrapping_sub(0x2356);
            }
            1 => {
                key ^= 0x4081;
                key = key.wrapping_sub(0x1F6F);
            }
            2 => {
                key ^= 0x03DC;
                key = key.wrapping_sub(0x2356);
            }
            3 => {
                key ^= 0x03D7;
                key = key.wrapping_sub(0x2356);
            }
            4 => {
                key ^= 0x0409;
                key = key.wrapping_sub(0x2356);
            }
            other => {
                return Err(format!(
                    "Unsupported Saab Trionic 7 KnockKnock method {other} (supported methods: 0..=4)"
                ));
            }
        }
        Ok((key & 0xFFFF) as u16)
    }

    /// Calculates the Saab Trionic 7 (`T7`) 16-bit SecurityAccess key across `KnockKnock` methods `0..=4`.
    /// Compatibility wrapper over [`Self::try_calculate_trionic7_access_key`]; returns `0` on unsupported methods.
    pub fn calculate_trionic7_access_key(seed: u16, method: u8) -> u16 {
        Self::try_calculate_trionic7_access_key(seed, method).unwrap_or(0)
    }

    /// Locates the Trionic 5 (`T5`) end marker `[0x4E, 0xFA, 0xFB, 0xCC]` and computes the 32-bit Big-Endian additive checksum.
    pub fn calculate_trionic5_bin_checksum(bin: &[u8]) -> Result<[u8; 4], &'static str> {
        kivi_checksum::oem::asia_and_trionic::calculate_trionic5_bin_checksum(bin)
    }
}


// ============================================================================

pub struct PassthruAndTraceCodec;

impl PassthruAndTraceCodec {
    /// Custom 64-character scrambled diagnostic trace alphabet.
    pub const SCRAMBLED_TRACE_ALPHABET_64: &'static [u8; 64] =
        b"vY86gsLNZ9FbEkClmnUz]t2feXqDw7rh0By[ijxRP3T4KSaVHAWd5IucJQGo1OpM";

    /// Converts J2534 `READ_VBATT` millivolts into `(whole_volts, millivolt_remainder)`.
    pub fn format_passthru_vbatt_mv(vbatt_mv: u32) -> (u32, u32) {
        (vbatt_mv / 1000, vbatt_mv % 1000)
    }

    /// Encodes diagnostic trace bytes using the custom 64-char alphabet (LSB-first 6-bit groups).
    pub fn trace_custom64_encode(data: &[u8]) -> String {
        let mut out = String::with_capacity(((data.len() + 2) / 3) * 4);
        let mut idx = 0usize;
        while idx < data.len() {
            let b0 = data[idx] as u32;
            let b1 = if idx + 1 < data.len() { data[idx + 1] as u32 } else { 0 };
            let b2 = if idx + 2 < data.len() { data[idx + 2] as u32 } else { 0 };
            let val = (b0 << 16) | (b1 << 8) | b2;
            out.push(Self::SCRAMBLED_TRACE_ALPHABET_64[(val & 0x3F) as usize] as char);
            out.push(Self::SCRAMBLED_TRACE_ALPHABET_64[((val >> 6) & 0x3F) as usize] as char);
            out.push(Self::SCRAMBLED_TRACE_ALPHABET_64[((val >> 12) & 0x3F) as usize] as char);
            out.push(Self::SCRAMBLED_TRACE_ALPHABET_64[((val >> 18) & 0x3F) as usize] as char);
            idx += 3;
        }
        out
    }

    /// Decodes a custom-alphabet trace string back into raw bytes.
    pub fn trace_custom64_decode(encoded: &str, expected_len: usize) -> Result<Vec<u8>, String> {
        let bytes = encoded.as_bytes();
        if bytes.len() % 4 != 0 {
            return Err("Encoded trace length must be a multiple of 4".to_string());
        }
        let mut lut = [0xFFu8; 256];
        for (i, &ch) in Self::SCRAMBLED_TRACE_ALPHABET_64.iter().enumerate() {
            lut[ch as usize] = i as u8;
        }
        let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
        for chunk in bytes.chunks_exact(4) {
            let c0 = lut[chunk[0] as usize];
            let c1 = lut[chunk[1] as usize];
            let c2 = lut[chunk[2] as usize];
            let c3 = lut[chunk[3] as usize];
            if c0 == 0xFF || c1 == 0xFF || c2 == 0xFF || c3 == 0xFF {
                return Err("Invalid character in custom64 trace string".to_string());
            }
            let val = (c0 as u32) | ((c1 as u32) << 6) | ((c2 as u32) << 12) | ((c3 as u32) << 18);
            out.push(((val >> 16) & 0xFF) as u8);
            out.push(((val >> 8) & 0xFF) as u8);
            out.push((val & 0xFF) as u8);
        }
        if expected_len <= out.len() {
            out.truncate(expected_len);
        }
        Ok(out)
    }
}
