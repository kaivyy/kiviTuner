//! BMW Bosch Classic Motronic M1.x / M3.x (DME 157..990) 16-bit byte-sum checksum engine.
//!
//! Adapted under the MIT License from `matiss/motronic-checksum` (`bmw_checksum.go` / `bmw_validate.go`,
//! Copyright (c) 2020 Matiss Kiris). Verified against factory BMW E30/E34/E36 32 KiB & 64 KiB EPROM dumps.

use super::{find_subslice, u16_be, write_u16_be, ChecksumCoverage, OemChecksumBlock, OemChecksumReport};

#[derive(Clone, Copy)]
struct MotronicVariant {
    code: &'static str,
    rom_len: usize,
    init: u16,
    store: usize,
    ranges: &'static [(usize, usize)],
    checks: &'static [(usize, &'static [u8])],
}

const REGIONS_173: &[(usize, usize)] = &[(0x0000, 0x1EFF), (0x2000, 0x7FFF)];

const VARIANTS: &[MotronicVariant] = &[
    MotronicVariant {
        code: "DME 0261200157 (SW 165 / 610)",
        rom_len: 0x8000,
        init: 0xB51F,
        store: 0x1F00,
        ranges: REGIONS_173,
        checks: &[
            (0x1F02, b"751"),
            (0x1EFC, &[0x03, 0x9F, 0x23, 0x01]),
            (0x2000, &[0x02, 0x25]),
        ],
    },
    MotronicVariant {
        code: "DME 0261200173 (SW 705 / 794)",
        rom_len: 0x8000,
        init: 0xB51F,
        store: 0x1F00,
        ranges: REGIONS_173,
        checks: &[
            (0x1EFC, &[0x03, 0x9F, 0x23, 0x01]),
            (0x2000, &[0x02, 0x25, 0x52, 0xFF]),
        ],
    },
    MotronicVariant {
        code: "DME 0261200950 (SW 167)",
        rom_len: 0x8000,
        init: 0xB51F,
        store: 0x1F00,
        ranges: REGIONS_173,
        checks: &[
            (0x1F02, b"059"),
            (0x1EFC, &[0x03, 0x9F, 0x23, 0x01]),
            (0x2000, &[0x02, 0x26, 0xB0, 0xFF]),
        ],
    },
    MotronicVariant {
        code: "DME 0261200990 (SW 070)",
        rom_len: 0x8000,
        init: 0xB51F,
        store: 0x1F00,
        ranges: REGIONS_173,
        checks: &[
            (0x1F02, b"099"),
            (0x1EFC, &[0x03, 0x9F, 0x23, 0x01]),
            (0x2000, &[0x02, 0x26, 0xB0, 0xFF]),
        ],
    },
    MotronicVariant {
        code: "DME 0261203590 (SW 597)",
        rom_len: 0x8000,
        init: 0xB51F,
        store: 0x1F00,
        ranges: REGIONS_173,
        checks: &[
            (0x1F02, b"095"),
            (0x1EFC, &[0x03, 0x9F, 0x23, 0x01]),
            (0x2000, &[0x02, 0x27, 0xD1, 0xFF]),
        ],
    },
    MotronicVariant {
        code: "DME 0261200402 (SW 098)",
        rom_len: 0x8000,
        init: 0,
        store: 0x7B16,
        ranges: &[(0x6AFE, 0x7B15)],
        checks: &[
            (0x6AFE, &[0x00, 0x00, 0x00]),
            (0x7B12, &[0x40, 0x22, 0x13, 0x4F]),
        ],
    },
    MotronicVariant {
        code: "DME 0261200402 (SW 599)",
        rom_len: 0x8000,
        init: 0,
        store: 0x7B32,
        ranges: &[(0x6AFE, 0x7B31)],
        checks: &[
            (0x6AFE, &[0x00, 0x00, 0x00]),
            (0x7B2E, &[0xFF, 0xFF, 0xFF, 0x44]),
        ],
    },
    MotronicVariant {
        code: "DME 0261200403 (SW 547)",
        rom_len: 0x8000,
        init: 0,
        store: 0x7980,
        ranges: &[(0x69FE, 0x797F)],
        checks: &[
            (0x69FE, &[0x00, 0x00, 0x00]),
            (0x797C, &[0x40, 0x22, 0x13, 0x4F]),
        ],
    },
    MotronicVariant {
        code: "DME 0261200403 (SW 950)",
        rom_len: 0x8000,
        init: 0,
        store: 0x799C,
        ranges: &[(0x69FE, 0x799B)],
        checks: &[
            (0x69FE, &[0x00, 0x00, 0x00]),
            (0x7998, &[0x40, 0x22, 0x13, 0x4F]),
        ],
    },
    MotronicVariant {
        code: "DME 0261200404 (SW 689)",
        rom_len: 0x10000,
        init: 0,
        store: 0xD148,
        ranges: &[(0xBFFE, 0xD147)],
        checks: &[
            (0xBFFE, &[0x00, 0x00, 0x00]),
            (0xD144, &[0xFF, 0xFF, 0xFF, 0x44]),
        ],
    },
    MotronicVariant {
        code: "DME 0261200405 (SW 951)",
        rom_len: 0x10000,
        init: 0,
        store: 0x799C,
        ranges: &[(0x69FE, 0x799B)],
        checks: &[
            (0x69FE, &[0x00, 0x00, 0x00]),
            (0x7998, &[0x45, 0xA1, 0x53, 0x48]),
        ],
    },
    MotronicVariant {
        code: "DME 0261200413 (SW 609)",
        rom_len: 0x10000,
        init: 0,
        store: 0xF7A6,
        ranges: &[(0xE000, 0xF7A5)],
        checks: &[
            (0xE000, &[0x00, 0x00, 0x02]),
            (0xF7A2, &[0xFF, 0xFF, 0xFF, 0x44]),
        ],
    },
    MotronicVariant {
        code: "DME 0261200413 (SW 623)",
        rom_len: 0x10000,
        init: 0,
        store: 0xE7B0,
        ranges: &[(0xD000, 0xE7AF)],
        checks: &[
            (0xD000, &[0x00, 0x00, 0x02]),
            (0xE7AC, &[0xFF, 0xFF, 0xFF, 0x44]),
        ],
    },
    MotronicVariant {
        code: "DME 0261200413 (SW 715)",
        rom_len: 0x10000,
        init: 0,
        store: 0xE7C2,
        ranges: &[(0xD000, 0xE7C1)],
        checks: &[
            (0xD000, &[0x00, 0x00, 0x02]),
            (0xE7BE, &[0xFF, 0xFF, 0xFF, 0x44]),
        ],
    },
    MotronicVariant {
        code: "DME 0261203484 (SW 582)",
        rom_len: 0x10000,
        init: 0,
        store: 0xED60,
        ranges: &[(0xDBFE, 0xED5F)],
        checks: &[
            (0xDBFE, &[0x00, 0x00, 0x00]),
            (0xED5C, &[0x37, 0xEC, 0x49, 0xEC]),
        ],
    },
];

fn match_variant(rom: &[u8]) -> Option<&'static MotronicVariant> {
    VARIANTS.iter().find(|v| {
        rom.len() == v.rom_len
            && v.checks
                .iter()
                .all(|&(off, pat)| off + pat.len() <= rom.len() && &rom[off..off + pat.len()] == pat)
    })
}

fn eval_variant_sum(rom: &[u8], v: &MotronicVariant) -> u16 {
    let mut sum = v.init;
    for &(s, e) in v.ranges {
        for &b in &rom[s..=e] {
            sum = sum.wrapping_add(b as u16);
        }
    }
    sum
}

pub fn verify_motronic_classic(rom: &[u8]) -> Option<OemChecksumReport> {
    let v = match_variant(rom)?;
    let stored = u16_be(rom, v.store);
    let computed = eval_variant_sum(rom, v);
    let ok = stored == computed;
    let start = v.ranges.first().map(|r| r.0).unwrap_or(0);
    let end = v.ranges.last().map(|r| r.1).unwrap_or(0);
    Some(OemChecksumReport {
        algorithm_id: "bmw_motronic_classic".to_string(),
        algorithm_name: "BMW Bosch Motronic M1.x / M3.x Classic DME".to_string(),
        family: "Bosch BMW Motronic".to_string(),
        variant: v.code.to_string(),
        blocks: vec![OemChecksumBlock {
            label: format!("{} 16-bit Byte Sum", v.code),
            start,
            end,
            store_offset: Some(v.store),
            stored: Some(stored as u32),
            computed: Some(computed as u32),
            width_bits: 16,
            correctable: true,
            ok,
            status: if ok { "ok" } else { "stale" }.to_string(),
        }],
        all_ok: ok,
        notes: vec![
            "BMW Classic Motronic EPROM (M1.3/M3.1/M3.3/M3.3.1); full offline checksum correction without RSA.".to_string(),
        ],
        coverage: ChecksumCoverage::Full,
        flasher_may_be_required: false,
    })
}

pub fn repair_motronic_classic(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    let v = match_variant(rom)
        .ok_or_else(|| "ROM does not match a known BMW Classic Motronic M1.x/M3.x signature".to_string())?;
    let mut out = rom.to_vec();
    let calc = eval_variant_sum(&out, v);
    write_u16_be(&mut out, v.store, calc);
    let rep = verify_motronic_classic(&out)
        .ok_or_else(|| "Motronic Classic post-repair verification failed".to_string())?;
    Ok((out, rep))
}

// ===========================================================================
// Volvo Bosch Motronic M4.4 (128 KiB dual 64 KiB banks, BE16 sum @0xFF00/0x1FF00)
// ===========================================================================

const VOLVO_M44_LEN: usize = 0x2_0000;
const VOLVO_M44_SLOTS: [(&str, usize, usize, usize); 2] = [
    ("M4.4 Lower Bank 0", 0x00000, 0x0FEFF, 0x0FF00),
    ("M4.4 Upper Bank 1", 0x10000, 0x1FEFF, 0x1FF00),
];

fn matches_volvo_m44_layout(rom: &[u8], strict_auto_detect: bool) -> bool {
    if rom.len() != VOLVO_M44_LEN {
        return false;
    }
    let has_ver_tag = find_subslice(rom, b"/M4.4/", 0).is_some();
    let has_trailer_ff10 =
        rom[0x0FFFC..0x0FFFE] == [0xFF, 0x10] && rom[0x1FFFC..0x1FFFE] == [0xFF, 0x10];
    if strict_auto_detect {
        has_ver_tag && has_trailer_ff10
    } else {
        find_subslice(rom, b"M4.4", 0).is_some() || has_trailer_ff10
    }
}

fn byte_sum16(rom: &[u8], start: usize, end_inclusive: usize) -> u16 {
    rom[start..=end_inclusive]
        .iter()
        .fold(0u16, |acc, &b| acc.wrapping_add(b as u16))
}

/// Verifies Volvo Bosch Motronic M4.4 128 KiB ROMs (`B6304` S90/960/850 families).
pub fn verify_volvo_m44(rom: &[u8]) -> Option<OemChecksumReport> {
    if !matches_volvo_m44_layout(rom, false) {
        return None;
    }
    let mut blocks = Vec::with_capacity(2);
    for (label, start, end, store) in VOLVO_M44_SLOTS {
        let stored = u16_be(rom, store);
        let computed = byte_sum16(rom, start, end);
        let ok = stored == computed;
        blocks.push(OemChecksumBlock {
            label: label.to_string(),
            start,
            end,
            store_offset: Some(store),
            stored: Some(stored as u32),
            computed: Some(computed as u32),
            width_bits: 16,
            correctable: true,
            ok,
            status: if ok { "ok" } else { "stale" }.to_string(),
        });
    }
    let all_ok = blocks.iter().all(|b| b.ok);
    Some(OemChecksumReport {
        algorithm_id: "volvo_m44".to_string(),
        algorithm_name: "Volvo Bosch Motronic M4.4 (Dual Bank BE16 Sum)".to_string(),
        family: "Bosch Volvo Motronic".to_string(),
        variant: "128 KiB M4.4".to_string(),
        blocks,
        all_ok,
        notes: vec![
            "Lower bank 0x00000..0x0FEFF -> BE16 @0x0FF00; upper bank 0x10000..0x1FEFF -> BE16 @0x1FF00.".to_string(),
        ],
        coverage: ChecksumCoverage::Full,
        flasher_may_be_required: false,
    })
}

/// Signature-gated detector for `auto_detect_oem_checksums`.
pub fn auto_detect_volvo_m44(rom: &[u8]) -> Option<OemChecksumReport> {
    if matches_volvo_m44_layout(rom, true) {
        verify_volvo_m44(rom)
    } else {
        None
    }
}

/// Repairs both 64 KiB bank sums in a Volvo Motronic M4.4 128 KiB ROM.
pub fn repair_volvo_m44(rom: &[u8]) -> Result<(Vec<u8>, OemChecksumReport), String> {
    if !matches_volvo_m44_layout(rom, false) {
        return Err("ROM does not match Volvo Bosch Motronic M4.4 128 KiB layout".to_string());
    }
    let mut out = rom.to_vec();
    for (_, start, end, store) in VOLVO_M44_SLOTS {
        let calc = byte_sum16(&out, start, end);
        write_u16_be(&mut out, store, calc);
    }
    let rep = verify_volvo_m44(&out)
        .ok_or_else(|| "Volvo M4.4 post-repair verification failed".to_string())?;
    Ok((out, rep))
}
