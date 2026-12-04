//! Whole-ROM structural memory-map classifier and coverage analyzer.
//!
//! Combines `blind_v2::prefilter` 512 B 16-bit-aware entropy/delta telemetry,
//! Mini-Ghidra CPU code cross-reference layout, pointer descriptors, and optional
//! loaded/discovered definition overlays into a unified visual memory map.

use serde::{Deserialize, Serialize};

use crate::blind_v2::prefilter::{classify_rom_blocks_v2, RomBlockStats};
use crate::code_xref::{analyze_code_xrefs, CodeXrefReport, CpuArch};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RomRegionKind {
    BootVectors,
    Code,
    Calibration,
    BlankErased,
    BlankZero,
    EncryptedOrCompressed,
    DescriptorOrPointers,
    TrailerChecksum,
}

impl RomRegionKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::BootVectors => "Boot & Vectors",
            Self::Code => "Executable Code",
            Self::Calibration => "Calibration Data",
            Self::BlankErased => "Erased Flash (0xFF)",
            Self::BlankZero => "Zero Padding (0x00)",
            Self::EncryptedOrCompressed => "Encrypted / Compressed",
            Self::DescriptorOrPointers => "Pointer & Descriptor Tables",
            Self::TrailerChecksum => "Checksum & Trailer",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RomMemoryRegion {
    pub start: usize,
    pub end: usize,
    pub size: usize,
    pub kind: RomRegionKind,
    pub avg_entropy: f64,
    pub mapped_tables_count: usize,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RomBlockCell {
    pub offset: usize,
    pub size: usize,
    pub kind: RomRegionKind,
    pub entropy: f64,
    pub mapped: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RomMemoryMap {
    pub rom_size: usize,
    pub block_size: usize,
    pub arch: CpuArch,
    pub inferred_flash_base: u32,
    pub code_bytes: usize,
    pub calibration_bytes: usize,
    pub blank_bytes: usize,
    pub encrypted_bytes: usize,
    pub descriptor_bytes: usize,
    pub unmapped_calibration_bytes: usize,
    pub mapped_table_coverage_pct: f64,
    pub regions: Vec<RomMemoryRegion>,
    pub blocks: Vec<RomBlockCell>,
}

/// Counts aligned 32-bit in-ROM / virtual-base pointers inside a block.
fn count_block_pointers(chunk: &[u8], rom_len: usize, flash_base: u32) -> usize {
    if chunk.len() < 16 {
        return 0;
    }
    let mut hits_be = 0usize;
    let mut hits_le = 0usize;
    let mut prev_be = 0u32;
    let mut prev_le = 0u32;
    for w in chunk.as_chunks::<4>().0 {
        let be = u32::from_be_bytes([w[0], w[1], w[2], w[3]]);
        let le = u32::from_le_bytes([w[0], w[1], w[2], w[3]]);
        let be_mapped = if flash_base > 0 && be >= flash_base {
            (be - flash_base) as usize
        } else {
            be as usize
        };
        let le_mapped = if flash_base > 0 && le >= flash_base {
            (le - flash_base) as usize
        } else {
            le as usize
        };
        if (0x400..rom_len).contains(&be_mapped) && be != prev_be {
            hits_be += 1;
            prev_be = be;
        }
        if (0x400..rom_len).contains(&le_mapped) && le != prev_le {
            hits_le += 1;
            prev_le = le;
        }
    }
    hits_be.max(hits_le)
}

#[inline]
fn overlaps_any_span(spans: &[(usize, usize)], s: usize, e: usize) -> usize {
    let idx = spans.partition_point(|&(a, _)| a < e);
    let lo = idx.saturating_sub(16);
    spans[lo..idx.min(spans.len())]
        .iter()
        .filter(|&&(a, b)| a < e && b > s)
        .count()
}

fn classify_single_block(
    rom: &[u8],
    stat: &RomBlockStats,
    mapped_spans: &[(usize, usize)],
    code_xref: &CodeXrefReport,
) -> (RomRegionKind, bool) {
    let s = stat.offset;
    let e = s + stat.size;
    let is_mapped = overlaps_any_span(mapped_spans, s, e) > 0;

    if stat.is_blank {
        if stat.dominant_byte == 0xFF {
            return (RomRegionKind::BlankErased, is_mapped);
        }
        if stat.dominant_byte == 0x00 || stat.entropy < 0.75 {
            return (RomRegionKind::BlankZero, is_mapped);
        }
    }

    if is_mapped {
        return (RomRegionKind::Calibration, true);
    }

    if code_xref
        .rsa_signature_ranges
        .iter()
        .any(|&(rs, re, _)| rs < e && re >= s)
        || code_xref.firmware_blocks.iter().any(|b| {
            matches!(
                b.role,
                crate::code_xref::FirmwareBlockRole::RsaSignature
                    | crate::code_xref::FirmwareBlockRole::TrailerChecksum
            ) && b.file_start < e
                && b.file_end >= s
        })
    {
        return (RomRegionKind::TrailerChecksum, false);
    }

    if code_xref.firmware_blocks.iter().any(|b| {
        b.role == crate::code_xref::FirmwareBlockRole::DescriptorTable
            && b.file_start < e
            && b.file_end >= s
    }) && !stat.is_machine_code
    {
        return (RomRegionKind::DescriptorOrPointers, false);
    }

    if stat.is_encrypted {
        return (RomRegionKind::EncryptedOrCompressed, false);
    }

    if s < 0x1000 && stat.entropy < 6.8 {
        return (RomRegionKind::BootVectors, false);
    }

    let trailer_window = rom.len().saturating_sub(2048);
    if rom.len() >= 65_536
        && s >= trailer_window
        && count_block_pointers(&rom[s..e], rom.len(), code_xref.inferred_flash_base) == 0
        && stat.entropy < 6.5
    {
        return (RomRegionKind::TrailerChecksum, false);
    }

    let ptrs = count_block_pointers(&rom[s..e], rom.len(), code_xref.inferred_flash_base);
    if ptrs >= 16 && !stat.is_machine_code {
        return (RomRegionKind::DescriptorOrPointers, false);
    }

    if stat.is_machine_code {
        return (RomRegionKind::Code, false);
    }

    // Check SuperH / V850 / C166 code density when arch is detected and block has zero pointer-only rows
    if code_xref.arch != CpuArch::None && ptrs >= 4 && stat.entropy >= 5.2 && stat.mean_delta_u8 >= 56.0 {
        return (RomRegionKind::Code, false);
    }

    (RomRegionKind::Calibration, false)
}

/// Analyzes `rom` into semantic flash regions (boot vectors, executable code,
/// calibration data, pointer descriptors, trailer/checksum, erased/zero padding, and
/// encrypted segments) optionally overlaid with `(start, end)` mapped table spans.
/// Extracts Mini-Ghidra CPU architecture, flash base, and code cross-references using
/// pre-computed 512 B block telemetry (excluding blank/high-entropy pruned windows).
pub fn analyze_code_xrefs_from_stats(rom: &[u8], raw_stats: &[RomBlockStats]) -> CodeXrefReport {
    let cal_ranges: Vec<(usize, usize)> = raw_stats
        .iter()
        .filter(|b| !b.should_prune)
        .map(|b| (b.offset, b.offset + b.size))
        .collect();
    analyze_code_xrefs(rom, &cal_ranges)
}

/// Runs Mini-Ghidra CPU architecture detection and code cross-reference extraction for a raw ROM.
pub fn analyze_code_xrefs_for_rom(rom: &[u8]) -> CodeXrefReport {
    if rom.is_empty() {
        return CodeXrefReport::empty();
    }
    let raw_stats = classify_rom_blocks_v2(rom, 512);
    analyze_code_xrefs_from_stats(rom, &raw_stats)
}

/// Classifies a full ROM into structural regions (`boot_vectors`, `code`, `calibration`, `blank_*`,
/// encrypted segments) optionally overlaid with `(start, end)` mapped table spans.
pub fn analyze_rom_memory_map(rom: &[u8], mapped_spans: &[(usize, usize)]) -> RomMemoryMap {
    analyze_rom_memory_map_with_xref(rom, mapped_spans, None)
}

/// Variant reusing a precomputed [`CodeXrefReport`] to avoid scanning code twice during Blind discovery.
pub fn analyze_rom_memory_map_with_xref(
    rom: &[u8],
    mapped_spans: &[(usize, usize)],
    precomputed_xref: Option<&CodeXrefReport>,
) -> RomMemoryMap {
    if rom.is_empty() {
        return analyze_rom_memory_map_from_stats_and_xref(rom, &[], mapped_spans, &CodeXrefReport::empty());
    }
    let raw_stats = classify_rom_blocks_v2(rom, 512);
    let owned_xref;
    let code_xref = match precomputed_xref {
        Some(x) => x,
        None => {
            let cal_ranges = crate::blind_v2::prefilter::coalesce_calibration_ranges(&raw_stats, rom.len());
            owned_xref = analyze_code_xrefs(rom, &cal_ranges);
            &owned_xref
        }
    };
    analyze_rom_memory_map_from_stats_and_xref(rom, &raw_stats, mapped_spans, code_xref)
}

/// Builds a [`RomMemoryMap`] reusing both precomputed 512 B stats and [`CodeXrefReport`].
pub fn analyze_rom_memory_map_from_stats_and_xref(
    rom: &[u8],
    raw_stats: &[RomBlockStats],
    mapped_spans: &[(usize, usize)],
    code_xref: &CodeXrefReport,
) -> RomMemoryMap {
    if rom.is_empty() {
        return RomMemoryMap {
            rom_size: 0,
            block_size: 512,
            arch: CpuArch::None,
            inferred_flash_base: 0,
            code_bytes: 0,
            calibration_bytes: 0,
            blank_bytes: 0,
            encrypted_bytes: 0,
            descriptor_bytes: 0,
            unmapped_calibration_bytes: 0,
            mapped_table_coverage_pct: 0.0,
            regions: Vec::new(),
            blocks: Vec::new(),
        };
    }

    let mut sorted_spans = mapped_spans.to_vec();
    sorted_spans.sort_unstable();

    let raw_block_size = 512usize;
    let mut raw_cells = Vec::with_capacity(raw_stats.len());
    let mut code_bytes = 0usize;
    let mut calibration_bytes = 0usize;
    let mut blank_bytes = 0usize;
    let mut encrypted_bytes = 0usize;
    let mut descriptor_bytes = 0usize;
    let mut unmapped_calibration_bytes = 0usize;

    for stat in raw_stats {
        let (kind, mapped) = classify_single_block(rom, stat, &sorted_spans, code_xref);
        match kind {
            RomRegionKind::Code | RomRegionKind::BootVectors => code_bytes += stat.size,
            RomRegionKind::Calibration => {
                calibration_bytes += stat.size;
                if !mapped {
                    unmapped_calibration_bytes += stat.size;
                }
            }
            RomRegionKind::BlankErased | RomRegionKind::BlankZero => blank_bytes += stat.size,
            RomRegionKind::EncryptedOrCompressed => encrypted_bytes += stat.size,
            RomRegionKind::DescriptorOrPointers | RomRegionKind::TrailerChecksum => {
                descriptor_bytes += stat.size
            }
        }
        raw_cells.push(RomBlockCell {
            offset: stat.offset,
            size: stat.size,
            kind,
            entropy: (stat.entropy * 100.0).round() / 100.0,
            mapped,
        });
    }

    // Coalesce contiguous blocks into compact clean regions
    let mut regions: Vec<RomMemoryRegion> = Vec::new();
    let mut cur_kind: Option<RomRegionKind> = None;
    let mut cur_start = 0usize;
    let mut cur_end = 0usize;
    let mut ent_sum = 0.0f64;
    let mut byte_sum = 0usize;

    let flush_region = |regions: &mut Vec<RomMemoryRegion>,
                        kind: RomRegionKind,
                        start: usize,
                        end: usize,
                        avg_e: f64| {
        let mapped_tables_count = overlaps_any_span(&sorted_spans, start, end);
        regions.push(RomMemoryRegion {
            start,
            end,
            size: end - start,
            kind,
            avg_entropy: (avg_e * 100.0).round() / 100.0,
            mapped_tables_count,
            label: format!("{} (0x{:X}..0x{:X})", kind.label(), start, end),
        });
    };

    for cell in &raw_cells {
        match cur_kind {
            Some(k) if k == cell.kind => {
                cur_end = cell.offset + cell.size;
                ent_sum += cell.entropy * (cell.size as f64);
                byte_sum += cell.size;
            }
            Some(k) => {
                flush_region(
                    &mut regions,
                    k,
                    cur_start,
                    cur_end,
                    ent_sum / (byte_sum.max(1) as f64),
                );
                cur_kind = Some(cell.kind);
                cur_start = cell.offset;
                cur_end = cell.offset + cell.size;
                ent_sum = cell.entropy * (cell.size as f64);
                byte_sum = cell.size;
            }
            None => {
                cur_kind = Some(cell.kind);
                cur_start = cell.offset;
                cur_end = cell.offset + cell.size;
                ent_sum = cell.entropy * (cell.size as f64);
                byte_sum = cell.size;
            }
        }
    }
    if let Some(k) = cur_kind {
        flush_region(
            &mut regions,
            k,
            cur_start,
            cur_end,
            ent_sum / (byte_sum.max(1) as f64),
        );
    }

    // Downsample visual strip blocks to at most 512 cells for responsive IPC & UI rendering.
    let target_cells = 512usize;
    let (ui_block_size, blocks) = if raw_cells.len() <= target_cells {
        (raw_block_size, raw_cells)
    } else {
        let group = raw_cells.len().div_ceil(target_cells);
        let eff_block_size = raw_block_size * group;
        let downsampled = raw_cells
            .chunks(group)
            .map(|ch| {
                let offset = ch[0].offset;
                let size: usize = ch.iter().map(|c| c.size).sum();
                let mapped = ch.iter().any(|c| c.mapped);
                let entropy =
                    ch.iter().map(|c| c.entropy * c.size as f64).sum::<f64>() / (size.max(1) as f64);
                let kind = ch
                    .iter()
                    .find(|c| c.kind == RomRegionKind::Calibration)
                    .or_else(|| ch.iter().find(|c| c.kind == RomRegionKind::Code))
                    .or_else(|| ch.first())
                    .map(|c| c.kind)
                    .unwrap_or(RomRegionKind::BlankErased);
                RomBlockCell {
                    offset,
                    size,
                    kind,
                    entropy: (entropy * 100.0).round() / 100.0,
                    mapped,
                }
            })
            .collect();
        (eff_block_size, downsampled)
    };

    let covered_cal = calibration_bytes.saturating_sub(unmapped_calibration_bytes);
    let mapped_table_coverage_pct = if calibration_bytes > 0 {
        ((covered_cal as f64 / calibration_bytes as f64) * 1000.0).round() / 10.0
    } else {
        0.0
    };

    RomMemoryMap {
        rom_size: rom.len(),
        block_size: ui_block_size,
        arch: code_xref.arch,
        inferred_flash_base: code_xref.inferred_flash_base,
        code_bytes,
        calibration_bytes,
        blank_bytes,
        encrypted_bytes,
        descriptor_bytes,
        unmapped_calibration_bytes,
        mapped_table_coverage_pct,
        regions,
        blocks,
    }
}
