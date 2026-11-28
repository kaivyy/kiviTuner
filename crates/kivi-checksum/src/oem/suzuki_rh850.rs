//! Verify-first Suzuki Denso RH850 checksum engine (`32990-*` / `32920-*` 2 MiB images).
//!
//! Reads the on-ROM trailer descriptor at `0x1FFAE4` instead of trusting external XDF
//! offsets, checks companion sentinels (`0x5AA5A55A`), refuses to stamp CRCs over
//! high-entropy encrypted code dumps, and reports `ChecksumCoverage::Partial` because
//! secondary integrity fields at `0x1FFED4` and `0x1FFEF8` (8-byte MAC/signature)
//! remain external to offline Field-1 CRC-16/CCITT-FALSE repair.

use super::{u32_le, write_u16_be, u16_be, ChecksumCoverage, OemChecksumBlock, OemChecksumReport};
use crate::primitives::crc16_ccitt;

const RH850_ROM_LEN: usize = 0x20_0000;
const TRAILER_TAG_OFF: usize = 0x1FFAE4;
const TRAILER_TAG_LEN: usize = 11;
const TRAILER_PAD_OFF: usize = 0x1FFAEF;
const TRAILER_START_OFF: usize = 0x1FFAF4;
const TRAILER_END_OFF: usize = 0x1FFAF8;
const TRAILER_ZERO_OFF: usize = 0x1FFAFC;
const TRAILER_CRC_OFF: usize = 0x1FFAFE;
const SENTINEL_1_OFF: usize = 0x1FFBFC;
const SENTINEL_2_OFF: usize = 0x1FFE00;
const SENTINEL_BYTES: [u8; 4] = [0x5A, 0xA5, 0xA5, 0x5A];

#[derive(Debug, Clone)]
pub(crate) struct SuzukiRh850Trailer {
    pub tag: String,
    pub start: usize,
    pub end_incl: usize,
    pub encrypted_code: bool,
    pub stored_crc16: u16,
    pub computed_crc16: u16,
}

fn shannon_entropy(slice: &[u8]) -> f64 {
    if slice.is_empty() {
        return 0.0;
    }
    let mut counts = [0u32; 256];
    for &b in slice {
        counts[b as usize] += 1;
    }
    let len = slice.len() as f64;
    let mut ent = 0.0f64;
    for &c in &counts {
        if c > 0 {
            let p = c as f64 / len;
            ent -= p * p.log2();
        }
    }
    ent
}

fn parse_trailer(rom: &[u8]) -> Option<SuzukiRh850Trailer> {
    if rom.len() != RH850_ROM_LEN {
        return None;
    }
    let tag_bytes = &rom[TRAILER_TAG_OFF..TRAILER_TAG_OFF + TRAILER_TAG_LEN];
    if !tag_bytes.iter().all(|&b| (0x20..=0x7E).contains(&b)) {
        return None;
    }
    if !(tag_bytes.starts_with(b"ECM-")
        || tag_bytes.starts_with(b"32920-")
        || tag_bytes.starts_with(b"32990-"))
    {
        return None;
    }
    if rom[TRAILER_PAD_OFF..TRAILER_START_OFF] != [0xFF; 5] {
        return None;
    }
    let start = u32_le(rom, TRAILER_START_OFF) as usize;
    let end_incl = u32_le(rom, TRAILER_END_OFF) as usize;
    if start >= end_incl || end_incl + 1 != TRAILER_ZERO_OFF || end_incl >= rom.len() {
        return None;
    }
    if rom[TRAILER_ZERO_OFF..TRAILER_CRC_OFF] != [0x00, 0x00] {
        return None;
    }
    if rom[SENTINEL_1_OFF..SENTINEL_1_OFF + 4] != SENTINEL_BYTES
        || rom[SENTINEL_2_OFF..SENTINEL_2_OFF + 4] != SENTINEL_BYTES
    {
        return None;
    }

    let code_probe_end = (start + 0x50000).min(end_incl);
    let encrypted_code = shannon_entropy(&rom[start..code_probe_end]) > 7.80;
    let stored_crc16 = u16_be(rom, TRAILER_CRC_OFF);
    let computed_crc16 = crc16_ccitt(&rom[start..=end_incl]);
    let tag = String::from_utf8_lossy(tag_bytes).trim().to_string();

    Some(SuzukiRh850Trailer {
        tag,
        start,
        end_incl,
        encrypted_code,
        stored_crc16,
        computed_crc16,
    })
}

pub fn verify_suzuki_rh850(rom: &[u8]) -> Option<OemChecksumReport> {
    let tr = parse_trailer(rom)?;
    let crc_ok = !tr.encrypted_code && tr.stored_crc16 == tr.computed_crc16;
    let status = if tr.encrypted_code {
        "encrypted_segment"
    } else if crc_ok {
        "ok"
    } else {
        "stale"
    };
    let mut notes = vec![
        "Field 1 CRC-16/CCITT-FALSE verified from on-ROM trailer (@0x1FFAF4..0x1FFAFE).".to_string(),
        "Secondary fields (@0x1FFED4 and @0x1FFEF8 8-byte MAC over 0x10000..=0x1FFEF7) are outside offline repair; a checksum-capable flasher may be required.".to_string(),
    ];
    if tr.encrypted_code {
        notes.insert(
            0,
            "High-entropy encrypted code segment detected in 0x10000..0x60000; Field 1 CRC-16 repair disabled for safety.".to_string(),
        );
    }

    Some(OemChecksumReport {
        algorithm_id: "suzuki_denso_rh850".to_string(),
        algorithm_name: "Suzuki Denso RH850 (Field-1 CRC-16/CCITT)".to_string(),
        family: "Suzuki Denso".to_string(),
        variant: format!("2 MiB ({})", tr.tag),
        blocks: vec![OemChecksumBlock {
            label: format!("Field 1 CRC-16 ({})", tr.tag),
            start: tr.start,
            end: tr.end_incl,
            store_offset: Some(TRAILER_CRC_OFF),
            stored: Some(tr.stored_crc16 as u32),
            computed: if tr.encrypted_code {
                None
            } else {
                Some(tr.computed_crc16 as u32)
            },
            width_bits: 16,
            correctable: !tr.encrypted_code,
            ok: crc_ok,
            status: status.to_string(),
        }],
        all_ok: crc_ok,
        notes,
        coverage: ChecksumCoverage::Partial,
        flasher_may_be_required: true,
    })
}

pub fn repair_suzuki_rh850(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    let tr = parse_trailer(rom)
        .ok_or_else(|| "ROM does not match Suzuki Denso RH850 trailer signature".to_string())?;
    if tr.encrypted_code {
        return Err(
            "Encrypted code segment detected in Suzuki RH850 ROM; refusing unsafe Field-1 CRC rewrite"
                .to_string(),
        );
    }
    let mut out = rom.to_vec();
    let calc = crc16_ccitt(&out[tr.start..=tr.end_incl]);
    write_u16_be(&mut out, TRAILER_CRC_OFF, calc);
    let rep = verify_suzuki_rh850(&out)
        .ok_or_else(|| "Suzuki Denso RH850 post-repair verification failed".to_string())?;
    Ok((out, rep))
}
