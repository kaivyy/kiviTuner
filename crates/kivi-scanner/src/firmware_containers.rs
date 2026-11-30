//! Deterministic firmware container, descriptor-table, and RSA boundary extractors
//! for Mini-Ghidra analysis (`code_xref` & `rom_memory_map`).
//!
//! Uses verified OEM structural headers (Bosch MG1/MD1 `00090002`/`09000002`,
//! Bosch MED17/EDC17 `FADECAFE/CAFEAFFE`, Siemens `MSS60` `5A5A5A5A`, Siemens
//! MPC555/TriCore `FFFFFFFF` range tables, Denso `5AA5A55A` descriptors, Hitachi
//! `0x5555..0xAAAA`, and Keihin `0xAAAAAAAA` trailers) to supply exact virtual
//! flash bases and structural memory regions without duplicating checksum logic.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FirmwareBlockRole {
    Boot,
    Program,
    Calibration,
    DescriptorTable,
    RsaSignature,
    TrailerChecksum,
    Container,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractedFirmwareBlock {
    pub label: String,
    pub family: String,
    pub role: FirmwareBlockRole,
    pub file_start: usize,
    pub file_end: usize,
    pub virtual_start: u32,
    pub descriptor_offset: usize,
    pub little_endian: bool,
}

#[derive(Debug, Clone, Default)]
pub struct FirmwareContainerDiscovery {
    pub blocks: Vec<ExtractedFirmwareBlock>,
    pub rsa_signature_ranges: Vec<(usize, usize, String)>,
    pub base_priors: Vec<u32>,
    pub inferred_endian_le: Option<bool>,
}

#[inline]
fn u16_be(d: &[u8], off: usize) -> u16 {
    u16::from_be_bytes([d[off], d[off + 1]])
}

#[inline]
fn u32_be(d: &[u8], off: usize) -> u32 {
    u32::from_be_bytes([d[off], d[off + 1], d[off + 2], d[off + 3]])
}

#[inline]
fn u32_le(d: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([d[off], d[off + 1], d[off + 2], d[off + 3]])
}

fn find_subslice(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() || haystack.len() < from + needle.len() {
        return None;
    }
    haystack[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| from + p)
}

fn push_prior(priors: &mut Vec<u32>, prior: u32) {
    if !priors.contains(&prior) {
        priors.push(prior);
    }
}

fn push_rsa_zone(zones: &mut Vec<(usize, usize, String)>, start: usize, end: usize, label: String) {
    if zones.len() < 32 && !zones.iter().any(|(s, e, _)| *s == start && *e == end) {
        zones.push((start, end, label));
    }
}

/// Extracts Bosch MG1/MD1 (`00090002` BE PowerPC & `09000002` LE TriCore + `12345678` fill)
/// blocks, exact virtual flash base, and `FEEDAFFE`/`FEAFEDFE` RSA signature trailers.
fn extract_bosch_mg1(rom: &[u8], out: &mut FirmwareContainerDiscovery) {
    if rom.len() < 0x1_0000 {
        return;
    }
    const BE_TAG: [u8; 4] = [0x00, 0x09, 0x00, 0x02];
    const LE_TAG: [u8; 4] = [0x09, 0x00, 0x00, 0x02];
    const FILL: [u8; 4] = [0x12, 0x34, 0x56, 0x78];

    let mut matched_mg1 = false;
    let mut i = 8usize;
    while i + 8 <= rom.len() {
        if (i & 0xFFF) < 0x400 {
            let tag = &rom[i..i + 4];
            if tag == BE_TAG || tag == LE_TAG {
                let le = tag == LE_TAG;
                let rec = i - 8;
                let (s_va, e_va, st_va) = if le {
                    (u32_le(rom, rec), u32_le(rom, rec + 4), u32_le(rom, rec + 12))
                } else {
                    (u32_be(rom, rec), u32_be(rom, rec + 4), u32_be(rom, rec + 12))
                };
                if e_va > s_va
                    && (e_va - s_va) >= 0x100
                    && e_va.checked_add(1) == Some(st_va)
                    && (s_va & 0xFFF) < 0x400
                {
                    let blk_base = rec & !0xFFF;
                    let sf = blk_base + (s_va as usize & 0xFFF);
                    let ef = sf + (e_va - s_va) as usize;
                    let stf = ef + 1;
                    if stf + 4 <= rom.len() && stf >= 4 && rom[stf - 4..stf] == FILL {
                        matched_mg1 = true;
                        if out.inferred_endian_le.is_none() {
                            out.inferred_endian_le = Some(le);
                        }
                        let base = s_va.wrapping_sub(sf as u32);
                        push_prior(&mut out.base_priors, base);
                        let span = ef - sf + 1;
                        let role = if sf < 0x2_0000 {
                            FirmwareBlockRole::Boot
                        } else if span >= 0x20_0000 {
                            FirmwareBlockRole::Program
                        } else if blk_base >= 0x60_0000 {
                            FirmwareBlockRole::Calibration
                        } else {
                            FirmwareBlockRole::Container
                        };
                        out.blocks.push(ExtractedFirmwareBlock {
                            label: format!("MG1/MD1 Block @0x{sf:X}"),
                            family: "Bosch MG1/MD1".to_string(),
                            role,
                            file_start: sf,
                            file_end: ef,
                            virtual_start: s_va,
                            descriptor_offset: rec,
                            little_endian: le,
                        });
                    }
                }
            }
        }
        i += 4;
    }

    if matched_mg1 {
        for (marker, desc) in [
            ([0xFEu8, 0xED, 0xAF, 0xFE], "Bosch MG1 BE RSA Trailer (FEEDAFFE)"),
            ([0xFEu8, 0xAF, 0xED, 0xFE], "Bosch MG1 LE RSA Trailer (FEAFEDFE)"),
        ] {
            let mut from = 0usize;
            while let Some(pos) = find_subslice(rom, &marker, from) {
                if pos.is_multiple_of(4) {
                    let sig_s = pos.saturating_sub(0x100);
                    let sig_e = (pos + 3).min(rom.len() - 1);
                    push_rsa_zone(&mut out.rsa_signature_ranges, sig_s, sig_e, format!("{desc} @0x{pos:X}"));
                }
                from = pos + 4;
            }
        }
    }
}

/// Extracts Bosch TriCore MED17/EDC17 `FADECAFE/CAFEAFFE .. DEADBEEF` blocks and RSA-1024 zones.
fn extract_bosch_medc17(rom: &[u8], out: &mut FirmwareContainerDiscovery) {
    const MAGIC: [u8; 8] = [0xFE, 0xCA, 0xDE, 0xFA, 0xFE, 0xAF, 0xFE, 0xCA];
    let mut from = 0usize;
    while let Some(pos) = find_subslice(rom, &MAGIC, from) {
        from = pos + 4;
        if pos < 0x40 {
            continue;
        }
        let hdr = pos - 0x40;
        if hdr + 72 > rom.len() || !matches!(rom[hdr + 15], 0x80 | 0xA0) {
            continue;
        }
        let size = u32_le(rom, hdr + 4) as usize;
        let block_end = u32_le(rom, hdr + 12);
        if size < 0x100 || hdr.checked_add(size).is_none_or(|e| e > rom.len()) {
            continue;
        }
        if u32_le(rom, hdr + size - 4) != 0xDEAD_BEEF {
            continue;
        }
        if out.inferred_endian_le.is_none() {
            out.inferred_endian_le = Some(true);
        }
        let block_start = block_end.wrapping_add(4).wrapping_sub(size as u32);
        push_prior(&mut out.base_priors, block_start & 0xF000_0000);
        let role = match rom[hdr] {
            0x10 | 0x20 | 0x90 | 0xF0 => FirmwareBlockRole::Boot,
            0x60 | 0x70 | 0x80 | 0xC0 => FirmwareBlockRole::Calibration,
            _ => FirmwareBlockRole::Program,
        };
        out.blocks.push(ExtractedFirmwareBlock {
            label: format!("MED17/EDC17 Block 0x{:02X} @0x{hdr:X}", rom[hdr]),
            family: "Bosch MED17/EDC17".to_string(),
            role,
            file_start: hdr,
            file_end: hdr + size - 1,
            virtual_start: block_start,
            descriptor_offset: hdr,
            little_endian: true,
        });
        if size > 0x90 {
            let sig_start = hdr + size - 0x84;
            let sig_end = hdr + size - 5;
            let sig_head = u32_le(rom, sig_start);
            if sig_head != 0xFFFF_FFFF && sig_head != 0xAFAF_AFAF {
                push_rsa_zone(
                    &mut out.rsa_signature_ranges,
                    sig_start,
                    sig_end,
                    format!("MED17/EDC17 RSA-1024 Trailer @0x{sig_start:X}"),
                );
            }
        }
    }
}

/// Extracts Siemens MSS60 (`5A5A5A5A 33333333`) and MPC555/TriCore `FFFFFFFF` descriptor tables.
fn extract_siemens_containers(rom: &[u8], out: &mut FirmwareContainerDiscovery) {
    const MSS60_MAGIC: [u8; 8] = [0x5A, 0x5A, 0x5A, 0x5A, 0x33, 0x33, 0x33, 0x33];
    for hdr_off in [0usize, 0x1_0000usize] {
        if hdr_off + 0x200 <= rom.len() && rom[hdr_off..hdr_off + 8] == MSS60_MAGIC {
            let num_segs = u32_be(rom, hdr_off + 0x1C0) as usize;
            if (1..=16).contains(&num_segs) && hdr_off + 0x1C4 + num_segs * 8 <= rom.len() {
                if out.inferred_endian_le.is_none() {
                    out.inferred_endian_le = Some(false);
                }
                if hdr_off == 0 {
                    push_prior(&mut out.base_priors, 0x0001_0000);
                } else {
                    push_prior(&mut out.base_priors, 0);
                }
                push_rsa_zone(
                    &mut out.rsa_signature_ranges,
                    hdr_off + 0x40,
                    (hdr_off + 0x1BF).min(rom.len() - 1),
                    format!("Siemens MSS60 RSA-1024 Zone @0x{:X}", hdr_off + 0x40),
                );
                for k in 0..num_segs {
                    let t = hdr_off + 0x1C4 + k * 8;
                    let sa = u32_be(rom, t);
                    let ea = u32_be(rom, t + 4);
                    let sf_i = (sa as i64) - 0x1_0000 + (hdr_off as i64);
                    let ef_i = (ea as i64) - 0x1_0000 + (hdr_off as i64);
                    if sf_i >= 0 && ef_i >= sf_i && (ef_i as usize) < rom.len() {
                        let role = if sf_i == 0 || sf_i < 0x1_0000 {
                            FirmwareBlockRole::Boot
                        } else if k + 1 == num_segs {
                            FirmwareBlockRole::Program
                        } else {
                            FirmwareBlockRole::Container
                        };
                        out.blocks.push(ExtractedFirmwareBlock {
                            label: format!("MSS60 Seg #{k} (CPU 0x{sa:X}..0x{ea:X})"),
                            family: "Siemens MSS60".to_string(),
                            role,
                            file_start: sf_i as usize,
                            file_end: ef_i as usize,
                            virtual_start: sa,
                            descriptor_offset: t,
                            little_endian: false,
                        });
                    }
                }
                return;
            }
        }
    }

    // PSA SID803 / Siemens MPC555 `0xFFFFFFFF <crc> <cnt>` anchors
    if rom.len() == 0x20_0000 {
        for (lbl, hoff) in [
            ("SID803 Boot Desc", 0x00_8000usize),
            ("SID803 Program Desc", 0x02_0040usize),
            ("SID803 Cal Desc", 0x10_0000usize),
        ] {
            if hoff + 20 <= rom.len() && u32_be(rom, hoff) == 0xFFFF_FFFF {
                let cnt = u32_be(rom, hoff + 8) as usize;
                let stored = u32_be(rom, hoff + 4);
                if (1..=32).contains(&cnt)
                    && stored != 0
                    && stored != 0xFFFF_FFFF
                    && hoff + 12 + cnt * 8 <= rom.len()
                {
                    let map_va = |va: u32| -> Option<usize> {
                        if va < 0x0020_0000 {
                            Some(va as usize)
                        } else if (0x0040_0000..0x0060_0000).contains(&va) {
                            Some((va - 0x0040_0000) as usize)
                        } else {
                            None
                        }
                    };
                    let mut pairs_ok = true;
                    let mut min_s = usize::MAX;
                    let mut max_e = 0usize;
                    let mut base0 = 0u32;
                    for k in 0..cnt {
                        let sa = u32_be(rom, hoff + 12 + k * 8);
                        let ea = u32_be(rom, hoff + 16 + k * 8);
                        let (Some(sr), Some(er)) = (map_va(sa), map_va(ea)) else {
                            pairs_ok = false;
                            break;
                        };
                        if er < sr {
                            pairs_ok = false;
                            break;
                        }
                        if k == 0 {
                            base0 = sa.saturating_sub(sr as u32);
                        }
                        min_s = min_s.min(sr);
                        max_e = max_e.max(er);
                    }
                    if pairs_ok {
                        if out.inferred_endian_le.is_none() {
                            out.inferred_endian_le = Some(false);
                        }
                        push_prior(&mut out.base_priors, base0);
                        out.blocks.push(ExtractedFirmwareBlock {
                            label: lbl.to_string(),
                            family: "Siemens SID803".to_string(),
                            role: FirmwareBlockRole::DescriptorTable,
                            file_start: hoff,
                            file_end: hoff + 12 + cnt * 8 - 1,
                            virtual_start: (hoff as u32).wrapping_add(base0),
                            descriptor_offset: hoff,
                            little_endian: false,
                        });
                        out.blocks.push(ExtractedFirmwareBlock {
                            label: format!("{lbl} Covered Range"),
                            family: "Siemens SID803".to_string(),
                            role: if hoff == 0x10_0000 {
                                FirmwareBlockRole::Calibration
                            } else {
                                FirmwareBlockRole::Program
                            },
                            file_start: min_s,
                            file_end: max_e,
                            virtual_start: (min_s as u32).wrapping_add(base0),
                            descriptor_offset: hoff,
                            little_endian: false,
                        });
                    }
                }
            }
        }
    }
}

fn eval_denso_rec_ok(rom: &[u8], off: usize) -> Option<(u32, u32, bool)> {
    if off + 12 > rom.len() {
        return None;
    }
    let s = u32_be(rom, off);
    let e = u32_be(rom, off + 4);
    let stored = u32_be(rom, off + 8);
    if s == 0 && e == 0 && stored == 0x5AA5_A55A {
        return Some((0, 0, true));
    }
    if !s.is_multiple_of(4) || e % 4 != 3 || e <= s || e - s < 31 || (e as usize) >= rom.len() {
        return None;
    }
    if stored == 0x5AA5_A55A {
        return Some((s, e, true));
    }
    if stored == 0 || stored == 0xFFFF_FFFF {
        return None;
    }
    let mut sum = 0u32;
    let mut p = s as usize;
    let end_excl = (e as usize) + 1;
    while p < end_excl {
        sum = sum.wrapping_add(u32_be(rom, p));
        p += 4;
    }
    Some((s, e, sum.wrapping_add(stored) == 0x5AA5_A55A))
}

/// Extracts Denso SH705x/SH725xx descriptor tables, Yamaha RH850 (`PBL_RH_TMC`),
/// and Subaru Hitachi (`0x5555..0xAAAA`) block bounds.
fn extract_denso_and_hitachi(rom: &[u8], out: &mut FirmwareContainerDiscovery) {
    // Yamaha Aerox RH850 (`PBL_RH_TMC`)
    if rom.len() == 0x10_0000
        && rom[0x24..0x2C] == [0xA5, 0x5A, 0x5A, 0xA5, 0xA5, 0x5A, 0x5A, 0xA5]
        && rom[0x30..0x3A] == *b"PBL_RH_TMC"
    {
        out.inferred_endian_le = Some(true);
        push_prior(&mut out.base_priors, 0);
        out.blocks.push(ExtractedFirmwareBlock {
            label: "Aerox RH850 Boot/Code".to_string(),
            family: "Yamaha RH850".to_string(),
            role: FirmwareBlockRole::Boot,
            file_start: 0,
            file_end: 0x07_FFFF,
            virtual_start: 0,
            descriptor_offset: 0x30,
            little_endian: true,
        });
        out.blocks.push(ExtractedFirmwareBlock {
            label: "Aerox RH850 Calibration Block".to_string(),
            family: "Yamaha RH850".to_string(),
            role: FirmwareBlockRole::Calibration,
            file_start: 0x08_0000,
            file_end: 0x0B_FBFF,
            virtual_start: 0x08_0000,
            descriptor_offset: 0x0B_FBFC,
            little_endian: false,
        });
        return;
    }

    // Subaru Hitachi SH72531 (1.5 MiB) / SH72543R (2/2.5 MiB) 0x5555..0xAAAA container
    let hitachi_start = match rom.len() {
        0x18_0000 => Some(0x8000usize),
        0x20_0000 | 0x28_0000 => Some(0x6000usize),
        _ => None,
    };
    if let Some(start) = hitachi_start {
        if rom.len() > start + 0x100
            && u16_be(rom, start) == 0x5555
            && u16_be(rom, rom.len() - 0x0E) == 0xAAAA
        {
            out.inferred_endian_le = Some(false);
            push_prior(&mut out.base_priors, 0);
            out.blocks.push(ExtractedFirmwareBlock {
                label: format!("Hitachi SH725xx Protected Flash @0x{start:X}"),
                family: "Subaru Hitachi SH725xx".to_string(),
                role: FirmwareBlockRole::Container,
                file_start: start,
                file_end: rom.len() - 3,
                virtual_start: start as u32,
                descriptor_offset: rom.len() - 0x0E,
                little_endian: false,
            });
            out.blocks.push(ExtractedFirmwareBlock {
                label: "Hitachi Trailer 0xAAAA / Balance16".to_string(),
                family: "Subaru Hitachi SH725xx".to_string(),
                role: FirmwareBlockRole::TrailerChecksum,
                file_start: rom.len() - 0x10,
                file_end: rom.len() - 1,
                virtual_start: (rom.len() - 0x10) as u32,
                descriptor_offset: rom.len() - 2,
                little_endian: false,
            });
            return;
        }
    }

    // Fast pre-screened Denso SH7xxx descriptor scan
    if rom.len() >= 24 {
        let mut i = 0usize;
        while i + 24 <= rom.len() {
            let s0 = u32_be(rom, i);
            let e0 = u32_be(rom, i + 4);
            let st0 = u32_be(rom, i + 8);
            let s1 = u32_be(rom, i + 12);
            let e1 = u32_be(rom, i + 16);
            if s0.is_multiple_of(4)
                && e0 % 4 == 3
                && e0 > s0
                && e0 - s0 >= 31
                && (e0 as usize) < rom.len()
                && st0 != 0
                && st0 != 0xFFFF_FFFF
                && s1.is_multiple_of(4)
                && e1 % 4 == 3
                && e1 > s1
                && e1 < rom.len() as u32
                && e0 < s1
            {
                let mut entries = Vec::new();
                let mut ok_count = 0usize;
                let mut j = i;
                while entries.len() < 16 {
                    let Some((s, e, ok)) = eval_denso_rec_ok(rom, j) else {
                        break;
                    };
                    if s == 0 && e == 0 {
                        break;
                    }
                    if ok {
                        ok_count += 1;
                    }
                    entries.push((s, e));
                    j += 12;
                }
                let span_sum: u64 = entries.iter().map(|(s, e)| (*e as u64 - *s as u64) + 1).sum();
                if entries.len() >= 2 && ok_count >= 1 && span_sum >= 0x4_0000 {
                    out.inferred_endian_le = Some(false);
                    push_prior(&mut out.base_priors, 0);
                    out.blocks.push(ExtractedFirmwareBlock {
                        label: format!("Denso Descriptor Table ({} entries)", entries.len()),
                        family: "Denso SH7xxx".to_string(),
                        role: FirmwareBlockRole::DescriptorTable,
                        file_start: i,
                        file_end: i + entries.len() * 12 - 1,
                        virtual_start: i as u32,
                        descriptor_offset: i,
                        little_endian: false,
                    });
                    for (idx, (s, e)) in entries.into_iter().enumerate() {
                        out.blocks.push(ExtractedFirmwareBlock {
                            label: format!("Denso Block #{idx}"),
                            family: "Denso SH7xxx".to_string(),
                            role: FirmwareBlockRole::Container,
                            file_start: s as usize,
                            file_end: e as usize,
                            virtual_start: s,
                            descriptor_offset: i + idx * 12,
                            little_endian: false,
                        });
                    }
                    return;
                }
            }
            i += 4;
        }
    }
}

/// Extracts Honda Keihin trailer checksum boundaries (0xAAAAAAAA / KPP / 48K).
fn extract_keihin_trailers(rom: &[u8], out: &mut FirmwareContainerDiscovery) {
    let n = rom.len();
    if !(0xC000..=0x10_0000).contains(&n) {
        return;
    }
    let trailer = if matches!(n, 0x40000 | 0x80000 | 0x100000)
        && rom[n - 4..n] == [0xAA, 0xAA, 0xAA, 0xAA]
        && rom[n - 16..n - 8] == [0xFF; 8]
    {
        Some((n - 16, n - 1, "Keihin 0xAAAAAAAA Trailer"))
    } else if n == 0x100000
        && rom[0x7FFFC..0x80000] == [0xAA, 0xAA, 0xAA, 0xAA]
        && rom[0x80000..n].iter().all(|&b| b == 0xFF)
    {
        Some((0x7FFF0, 0x7FFFF, "Keihin K64 512K Active Trailer"))
    } else if n == 0xC000
        && rom[n - 16..n - 1]
            == [
                0x43, 0xE2, 0x00, 0xFF, 0x00, 0xE2, 0x00, 0xFF, 0x00, 0xE2, 0x00, 0xFF, 0x4D,
                0xE2, 0x00,
            ]
    {
        Some((n - 16, n - 1, "Keihin 48K Sum8 Trailer"))
    } else if n == 0xE000 && rom[n - 8..n] == [0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xAA, 0xAA] {
        Some((n - 16, n - 1, "Keihin 56K KPP Trailer"))
    } else {
        None
    };

    if let Some((s, e, lbl)) = trailer {
        out.blocks.push(ExtractedFirmwareBlock {
            label: lbl.to_string(),
            family: "Honda Keihin".to_string(),
            role: FirmwareBlockRole::TrailerChecksum,
            file_start: s,
            file_end: e,
            virtual_start: s as u32,
            descriptor_offset: s,
            little_endian: false,
        });
    }
}

/// Runs all deterministic firmware container, descriptor, and RSA signature extractors on `rom`.
pub fn extract_firmware_containers(rom: &[u8]) -> FirmwareContainerDiscovery {
    let mut out = FirmwareContainerDiscovery::default();
    if rom.len() < 256 {
        return out;
    }
    extract_bosch_mg1(rom, &mut out);
    extract_bosch_medc17(rom, &mut out);
    extract_siemens_containers(rom, &mut out);
    extract_denso_and_hitachi(rom, &mut out);
    extract_keihin_trailers(rom, &mut out);
    out
}
