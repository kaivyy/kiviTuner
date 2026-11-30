//! ECU-guided Blind Auto V3 orchestrator.
//!
//! Combines `ecu_fingerprint`, `code_xref` CPU architecture/flash-base priors,
//! `blind_discover_v2`, distilled V3 classification rules (`user > bundled_v3 > starter`),
//! RPM/speed limiter heuristics, and SAE DTC table discovery.

use crate::blind_automap::{blind_v2_candidates_to_tables_classified, BlindTable};
use crate::blind_v2::{blind_discover_v2, select_top_blind_v2_candidates, BlindV2Options};
use crate::code_xref::CpuArch;
use crate::dtc_table_scan::{scan_dtc_tables, DtcTableCandidate};
use crate::ecu_fingerprint::{identify_ecu_rom, EcuFingerprint};
use crate::limiter_scan::{scan_limiters, DiscoveredLimiter};
use crate::map_classifier::{MapClassification, MapClassifierDb};
use crate::rom_memory_map::analyze_code_xrefs_for_rom;
use crate::rule_distiller::{load_merged_v3_db, summarize_classifier_db, RulepackSummary};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlindV3Priors {
    pub fingerprint: EcuFingerprint,
    pub arch: CpuArch,
    pub inferred_flash_base: u32,
    pub code_xref_count: usize,
    pub is_bike: bool,
    pub prefer_little_endian: bool,
    pub preferred_include_8bit: bool,
    pub preferred_include_32bit: bool,
    pub preferred_shapes: Vec<(usize, usize)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlindV3ScanOptions {
    pub include_curves: bool,
    pub include_8bit: Option<bool>,
    pub include_32bit: Option<bool>,
    pub include_flat: bool,
    pub max_tables: Option<usize>,
    pub dtc_min_entries: usize,
    #[serde(default)]
    pub custom_rules_json: Option<String>,
}

/// Recommended default `max_tables` budget scaled to ROM binary size so 4-8 MiB
/// modern ECUs are not truncated at 250 tables while <=1.5 MiB ROMs stay compact.
pub fn recommended_blind_v3_max_tables(rom_len: usize) -> usize {
    if rom_len <= 1_572_864 {
        250
    } else if rom_len <= 3_145_728 {
        600
    } else if rom_len <= 6_291_456 {
        1200
    } else {
        2000
    }
}

impl BlindV3ScanOptions {
    /// Returns uncapped dynamic V3 scan options (`max_tables: None`) across all ROM sizes.
    pub fn default_for_rom_len(_rom_len: usize) -> Self {
        Self::default()
    }
}

impl Default for BlindV3ScanOptions {
    fn default() -> Self {
        Self {
            include_curves: true,
            include_8bit: None,
            include_32bit: None,
            include_flat: false,
            max_tables: None,
            dtc_min_entries: 10,
            custom_rules_json: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlindV3Limiter {
    pub address: usize,
    pub raw_value: u32,
    pub converted_rpm: f64,
    pub limiter_type: String,
}

impl From<&DiscoveredLimiter> for BlindV3Limiter {
    fn from(lim: &DiscoveredLimiter) -> Self {
        Self {
            address: lim.address,
            raw_value: lim.raw_value,
            converted_rpm: lim.converted_rpm,
            limiter_type: lim.limiter_type.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlindV3TableEntry {
    pub table: BlindTable,
    pub classification: Option<MapClassification>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlindAutoCoreReport {
    pub priors: BlindV3Priors,
    pub tables: Vec<BlindV3TableEntry>,
    pub classified_count: usize,
    pub limiters: Vec<BlindV3Limiter>,
    pub dtc_tables: Vec<DtcTableCandidate>,
    pub rulepack: RulepackSummary,
}

fn family_contains_any(fp: &EcuFingerprint, needles: &[&str]) -> bool {
    let mfg = fp.manufacturer.to_ascii_lowercase();
    let fam = fp.family.to_ascii_lowercase();
    needles
        .iter()
        .any(|n| mfg.contains(n) || fam.contains(n))
}

fn preferred_shapes_for_family(
    fp: &EcuFingerprint,
    arch: CpuArch,
    is_bike: bool,
    rom_len: usize,
) -> Vec<(usize, usize)> {
    let mut shapes = Vec::new();
    let mut push_unique = |list: &[(usize, usize)]| {
        for &s in list {
            if !shapes.contains(&s) {
                shapes.push(s);
            }
        }
    };

    if is_bike && rom_len <= 131_072 && !family_contains_any(fp, &["bosch", "me7", "denso"]) {
        push_unique(&[(17, 12), (15, 12), (5, 8), (6, 10), (8, 10)]);
    }

    // Note: Do NOT inject large speculative square grids (e.g. 17x17 / 19x19) for M68k:
    // adjacent smaller calibration tables get swallowed in overlapping NMS deduplication.

    // Bosch/Siemens MPC5xx/C166/ME9 calibration blocks (not TriCore MED17/EDC17 where huge speculative grids hurt NMS).
    if !family_contains_any(fp, &["med17", "edc17", "mg1", "md1"])
        && (matches!(arch, CpuArch::PowerPcBookE | CpuArch::C166)
            || (rom_len <= 131_072
                && family_contains_any(fp, &["me9", "med9", "edc16", "motronic"])))
    {
        push_unique(&[
            (5, 8),
            (8, 5),
            (6, 10),
            (10, 6),
            (4, 10),
            (10, 4),
            (4, 12),
            (12, 4),
            (3, 8),
            (8, 3),
        ]);
    }

    // Classic small-EPROM automotive & KE-Jetronic calibration blocks.
    if rom_len <= 65_536 && !is_bike {
        push_unique(&[
            (5, 8),
            (8, 5),
            (6, 10),
            (10, 6),
            (4, 8),
            (8, 4),
            (8, 12),
            (12, 12),
            (16, 16),
        ]);
    }

    shapes
}

/// Derives hardware/endianness/shape priors from `ecu_fingerprint` and `code_xref`.
pub fn infer_blind_v3_priors(rom: &[u8]) -> BlindV3Priors {
    let fingerprint = identify_ecu_rom(rom);
    let xref = analyze_code_xrefs_for_rom(rom);

    let is_bike = family_contains_any(
        &fingerprint,
        &["keihin", "honda", "suzuki", "yamaha", "kawasaki", "ducati"],
    ) || (rom.len() <= 131_072
        && !family_contains_any(&fingerprint, &["siemens", "bmw", "bosch", "delco"]));

    let prefer_little_endian = match xref.arch {
        CpuArch::Tricore | CpuArch::Rh850V850 | CpuArch::C166 | CpuArch::ArmCortex => true,
        CpuArch::PowerPcVle | CpuArch::PowerPcBookE | CpuArch::SuperH | CpuArch::M68k => false,
        CpuArch::None => !family_contains_any(&fingerprint, &["superh", "sh70", "keihin", "m68"]),
    };

    // 8-bit tables still appear in 512KB-2MB Honda, Bosch ME7/MED17, and GM ROMs,
    // so keep 8-bit enabled by default unless the caller explicitly disables it.
    let preferred_include_8bit = true;

    let preferred_include_32bit = rom.len() >= 262_144
        || matches!(
            xref.arch,
            CpuArch::Tricore | CpuArch::PowerPcVle | CpuArch::PowerPcBookE | CpuArch::Rh850V850 | CpuArch::ArmCortex
        );

    let preferred_shapes = preferred_shapes_for_family(&fingerprint, xref.arch, is_bike, rom.len());

    BlindV3Priors {
        fingerprint,
        arch: xref.arch,
        inferred_flash_base: xref.inferred_flash_base,
        code_xref_count: xref.target_offsets.len(),
        is_bike,
        prefer_little_endian,
        preferred_include_8bit,
        preferred_include_32bit,
        preferred_shapes,
    }
}

/// Builds ECU-guided `BlindV2Options` for both full V3 orchestration and legacy V2 wrappers.
pub fn build_guided_blind_v2_options(
    rom: &[u8],
    include_curves: bool,
    include_8bit: Option<bool>,
    include_32bit: Option<bool>,
) -> (BlindV3Priors, BlindV2Options) {
    let priors = infer_blind_v3_priors(rom);
    let v2_opts = BlindV2Options {
        include_8bit: include_8bit.unwrap_or(priors.preferred_include_8bit),
        include_32bit: include_32bit.unwrap_or(priors.preferred_include_32bit),
        include_curves,
        include_prefiltered_2d: true,
        scan_both_16bit_endians: true,
        max_gap: 64,
        padding_offsets: vec![0, 2, 4],
        extra_shapes: priors.preferred_shapes.clone(),
    };
    (priors, v2_opts)
}

/// Runs Blind Auto V3 discovery with an explicit caller-supplied classifier database.
pub fn discover_blind_v3_with_db(
    rom: &[u8],
    opts: &BlindV3ScanOptions,
    db: &MapClassifierDb,
) -> BlindAutoCoreReport {
    let (priors, v2_opts) = build_guided_blind_v2_options(
        rom,
        opts.include_curves,
        opts.include_8bit,
        opts.include_32bit,
    );
    let discovered = blind_discover_v2(rom, &v2_opts);
    let selected = select_top_blind_v2_candidates(discovered, opts.max_tables, opts.include_flat);
    let classified_tables = blind_v2_candidates_to_tables_classified(rom, &selected, Some(db));

    let mut classified_count = 0usize;
    let entries: Vec<BlindV3TableEntry> = classified_tables
        .into_iter()
        .map(|(table, classification)| {
            if classification
                .as_ref()
                .is_some_and(|c| c.category != "Unused & Flat")
            {
                classified_count += 1;
            }
            BlindV3TableEntry {
                table,
                classification,
            }
        })
        .collect();

    let limiters: Vec<BlindV3Limiter> = scan_limiters(rom, priors.is_bike)
        .iter()
        .map(BlindV3Limiter::from)
        .collect();
    let dtc_tables = scan_dtc_tables(rom, opts.dtc_min_entries.max(3));
    let rulepack = summarize_classifier_db(db);

    BlindAutoCoreReport {
        priors,
        tables: entries,
        classified_count,
        limiters,
        dtc_tables,
        rulepack,
    }
}

/// Runs Blind Auto V3 discovery using the merged V3 rulepack (`custom > bundled_v3 > starter`).
pub fn discover_blind_v3(rom: &[u8], opts: &BlindV3ScanOptions) -> BlindAutoCoreReport {
    let db = load_merged_v3_db(opts.custom_rules_json.as_deref());
    discover_blind_v3_with_db(rom, opts, &db)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_calibrated_rom() -> Vec<u8> {
        let mut rom = vec![0xFFu8; 0x8000];
        rom[0x40..0x4A].copy_from_slice(b"32990-TEST");
        for r in 0..12 {
            for c in 0..12 {
                let v = 900u16 + (r * 95 + c * 65) as u16;
                let off = 0x1000 + (r * 12 + c) * 2;
                rom[off..off + 2].copy_from_slice(&v.to_le_bytes());
            }
        }
        for c in 0..12 {
            let rpm = 1000u16 + (c as u16) * 800;
            let off = 0x1000 - (12 - c) * 2;
            rom[off..off + 2].copy_from_slice(&rpm.to_le_bytes());
        }
        for (i, &code) in [0x0101u16, 0x0105, 0x0110, 0x0115, 0x0120, 0x0300]
            .iter()
            .enumerate()
        {
            rom[0x3000 + i * 2..0x3000 + i * 2 + 2].copy_from_slice(&code.to_be_bytes());
            rom[0x3040 + i] = if i % 2 == 0 { 1 } else { 0 };
        }
        rom
    }

    #[test]
    fn infers_motorcycle_priors_and_discovers_maps_with_dtc() {
        let rom = synthetic_calibrated_rom();
        let priors = infer_blind_v3_priors(&rom);
        assert!(priors.is_bike);
        assert!(priors.fingerprint.family.contains("Suzuki"));

        let report = discover_blind_v3(&rom, &BlindV3ScanOptions::default());
        assert!(!report.tables.is_empty(), "expected discovered calibration tables");
        assert!(!report.dtc_tables.is_empty(), "expected DTC table discovery");
        assert!(report.rulepack.bundled_v3_rules >= 50);
    }

    #[test]
    fn infers_tricore_automotive_priors_from_markers() {
        let mut rom = vec![0xFFu8; 0x8_0000];
        rom[0x200..0x205].copy_from_slice(b"MED17");
        let priors = infer_blind_v3_priors(&rom);
        assert!(!priors.is_bike);
        assert!(priors.preferred_include_8bit);
        assert!(priors.preferred_include_32bit);
        assert!(priors.preferred_shapes.is_empty());
    }

    #[test]
    fn scales_recommended_max_tables_for_modern_roms() {
        assert_eq!(recommended_blind_v3_max_tables(512 * 1024), 250);
        assert_eq!(recommended_blind_v3_max_tables(2 * 1024 * 1024), 600);
        assert_eq!(recommended_blind_v3_max_tables(4 * 1024 * 1024), 1200);
        assert_eq!(recommended_blind_v3_max_tables(8 * 1024 * 1024), 2000);
    }

    #[test]
    fn default_v3_options_are_dynamically_uncapped_across_rom_sizes() {
        assert_eq!(BlindV3ScanOptions::default().max_tables, None);
        for &sz in &[128 * 1024, 512 * 1024, 2 * 1024 * 1024, 8 * 1024 * 1024] {
            assert_eq!(
                BlindV3ScanOptions::default_for_rom_len(sz).max_tables,
                None,
                "ROM size {sz} must default to uncapped dynamic discovery"
            );
        }
    }
}
