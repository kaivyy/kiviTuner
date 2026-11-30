use crc32fast::Hasher;
use kivi_core::types::Endian;
use serde::{Deserialize, Serialize};

/// Calculates sum of bytes modulo 256.
pub fn sum_modulo_256(data: &[u8]) -> u8 {
    let mut sum: u32 = 0;
    for &b in data {
        sum = sum.wrapping_add(b as u32);
    }
    (sum & 0xFF) as u8
}

/// Calculates 8-bit two's complement.
pub fn twos_complement_8(val: u8) -> u8 {
    (!val).wrapping_add(1)
}

/// Calculates 16-bit two's complement.
pub fn twos_complement_16(val: u16) -> u16 {
    (!val).wrapping_add(1)
}

/// Calculates sum of 16-bit words modulo 65536 according to endianness.
/// If `data` has an odd length, the trailing byte is padded with 0x00.
pub fn sum_modulo_65536(data: &[u8], endian: Endian) -> u16 {
    let mut sum: u32 = 0;
    let (chunks, remainder) = data.as_chunks::<2>();
    for chunk in chunks {
        let word = match endian {
            Endian::Big => u16::from_be_bytes(*chunk),
            Endian::Little => u16::from_le_bytes(*chunk),
        };
        sum = sum.wrapping_add(word as u32);
    }
    if !remainder.is_empty() {
        let word = match endian {
            Endian::Big => u16::from_be_bytes([remainder[0], 0x00]),
            Endian::Little => u16::from_le_bytes([remainder[0], 0x00]),
        };
        sum = sum.wrapping_add(word as u32);
    }
    (sum & 0xFFFF) as u16
}

/// Computes standard IEEE 802.3 CRC32 checksum for `data`.
pub fn compute_crc32(data: &[u8]) -> u32 {
    let mut hasher = Hasher::new();
    hasher.update(data);
    hasher.finalize()
}

/// Computes CRC32 checksum for `data` with a custom initial seed.
pub fn compute_crc32_with_initial(data: &[u8], initial: u32) -> u32 {
    let mut hasher = Hasher::new_with_initial(initial);
    hasher.update(data);
    hasher.finalize()
}

/// CRC-32C (Castagnoli).
///
/// Ported from `ecu_engine_rust::math::checksum::ChecksumEngine::crc32_castagnoli`.
/// Parameters confirmed from source: reflected, polynomial `0x82F63B78`,
/// initial register `0xFFFFFFFF`, final XOR `0xFFFFFFFF`, input bytes fed
/// most-significant-bit-first within each byte after reflection.
///
/// Empty input yields `0x00000000` (the reflection of `init ^ xor_out`).
pub fn crc32_castagnoli(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0x82F6_3B78 & mask);
        }
    }
    !crc
}

/// Non-reflected (bit-forward) CRC-32 with caller-supplied parameters.
///
/// Ported from `ecu_engine_rust::math::checksum::ChecksumEngine::crc32_unreflected`.
/// The source treats each input byte as the most significant byte of the
/// register (`crc ^= (byte as u32) << 24`), shifts left, and applies `poly`
/// when the top bit is set. `init` is the raw register value (no reflection),
/// and `xor_out` is applied once at the end.
///
/// Because `init` is not complemented and `xor_out` is applied verbatim, an
/// empty buffer returns exactly `init ^ xor_out`.
pub fn crc32_unreflected(data: &[u8], poly: u32, init: u32, xor_out: u32) -> u32 {
    let mut crc = init;
    for &byte in data {
        crc ^= (byte as u32) << 24;
        for _ in 0..8 {
            if (crc & 0x8000_0000) != 0 {
                crc = (crc << 1) ^ poly;
            } else {
                crc <<= 1;
            }
        }
    }
    crc ^ xor_out
}

const fn build_crc32_mpeg2_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut crc = (i as u32) << 24;
        let mut bit = 0;
        while bit < 8 {
            crc = if (crc & 0x8000_0000) != 0 {
                (crc << 1) ^ 0x04C1_1DB7
            } else {
                crc << 1
            };
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
}

const CRC32_MPEG2_TABLE: [u32; 256] = build_crc32_mpeg2_table();

/// Fast table-driven non-reflected `CRC-32/MPEG-2` (`poly = 0x04C11DB7`, `xor_out = 0`).
pub fn crc32_mpeg2(data: &[u8], init: u32) -> u32 {
    let mut crc = init;
    for &byte in data {
        let idx = (((crc >> 24) as u8) ^ byte) as usize;
        crc = (crc << 8) ^ CRC32_MPEG2_TABLE[idx];
    }
    crc
}

/// Simos 8 / 12 / 18 block CRC-32.
///
/// Ported from `ecu_engine_rust::math::checksum::ChecksumEngine::crc32_simos`.
/// Equivalent to [`crc32_unreflected`] with polynomial `0x04C11DB7`,
/// initial value `0x00000000`, and final XOR `0x00000000`.
pub fn crc32_simos(data: &[u8]) -> u32 {
    crc32_mpeg2(data, 0x0000_0000)
}

/// CRC-16/CCITT-FALSE.
///
/// Ported from `ecu_engine_rust::formats::VbfContainerCodec::crc16_ccitt`.
/// Parameters confirmed from source: polynomial `0x1021`, initial register
/// `0xFFFF`, **no** input/output reflection, **no** final XOR. Each input byte
/// is XORed into the high byte of the register before eight left shifts.
///
/// Empty input yields `0xFFFF`. This is CCITT-FALSE, not XMODEM (init `0x0000`).
pub fn crc16_ccitt(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in data {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            if (crc & 0x8000) != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

/// CRC-16/ARC (reflected polynomial `0xA001` / `0x8005` normal).
///
/// Used across Siemens MS41/MS43/GS20/SMG2, Mini EMS2000, and GM E38/E39/E92 CVN.
/// Standard check value: `crc16_arc(b"123456789", 0) == 0xBB3D`.
pub fn crc16_arc(data: &[u8], init: u16) -> u16 {
    let mut crc = init;
    for &b in data {
        crc ^= b as u16;
        for _ in 0..8 {
            crc = if (crc & 1) != 0 {
                (crc >> 1) ^ 0xA001
            } else {
                crc >> 1
            };
        }
    }
    crc
}

/// CRC-8 (reflected polynomial `0x8C` / Dallas-Maxim).
pub fn crc8_maxim(data: &[u8], init: u8) -> u8 {
    let mut crc = init;
    for &b in data {
        crc ^= b;
        for _ in 0..8 {
            crc = if (crc & 1) != 0 {
                (crc >> 1) ^ 0x8C
            } else {
                crc >> 1
            };
        }
    }
    crc
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BinEofCrc32Report {
    pub payload_len: usize,
    pub stored_crc32: u32,
    pub computed_crc32: u32,
    pub valid: bool,
    pub little_endian: bool,
}

/// Verifies a trailing 4-byte IEEE 802.3 CRC32 footer over `data[..len - 4]`.
pub fn verify_bin_eof_crc32(data: &[u8], little_endian: bool) -> Result<BinEofCrc32Report, String> {
    if data.len() < 5 {
        return Err("Binary must contain at least 5 bytes (payload + 4-byte EOF CRC32 trailer)".to_string());
    }
    let split = data.len() - 4;
    let payload = &data[..split];
    let tail = [data[split], data[split + 1], data[split + 2], data[split + 3]];
    let stored_crc32 = if little_endian {
        u32::from_le_bytes(tail)
    } else {
        u32::from_be_bytes(tail)
    };
    let computed_crc32 = compute_crc32(payload);
    Ok(BinEofCrc32Report {
        payload_len: split,
        stored_crc32,
        computed_crc32,
        valid: stored_crc32 == computed_crc32,
        little_endian,
    })
}

/// Returns a new binary buffer with the 4-byte IEEE 802.3 CRC32 footer appended.
pub fn append_bin_eof_crc32(data: &[u8], little_endian: bool) -> Vec<u8> {
    let crc = compute_crc32(data);
    let mut out = Vec::with_capacity(data.len() + 4);
    out.extend_from_slice(data);
    let bytes = if little_endian {
        crc.to_le_bytes()
    } else {
        crc.to_be_bytes()
    };
    out.extend_from_slice(&bytes);
    out
}

/// Recomputes and writes the trailing 4-byte IEEE 802.3 CRC32 footer in place.
pub fn repair_bin_eof_crc32(data: &[u8], little_endian: bool) -> Result<Vec<u8>, String> {
    let rep = verify_bin_eof_crc32(data, little_endian)?;
    let mut out = data.to_vec();
    let bytes = if little_endian {
        rep.computed_crc32.to_le_bytes()
    } else {
        rep.computed_crc32.to_be_bytes()
    };
    let split = out.len() - 4;
    out[split..].copy_from_slice(&bytes);
    Ok(out)
}
