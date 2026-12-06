//! Deterministic 10-category oracle mismatch taxonomy and Blind V3 invariant auditor.
//!
//! Used in Wave 2+ oracle audits to reconcile XDF / A2L ground-truth maps against
//! `discover_blind_v3` candidates and container/compatibility metadata without mixing
//! denominators across benchmarks or silencing unresolved mismatches.

use std::collections::{BTreeMap, HashSet};

use kivi_core::hex_ingest::{ingest_firmware_sparse, FirmwareFormat, SparseHexIngestResult};
use kivi_core::types::{DType, Endian};
use kivi_defs::model::{Definitions, MapDef};
use kivi_defs::xdf::parse_xdf_full;
use serde::{Deserialize, Serialize};

use crate::a2l_parse::parse_a2l;
use crate::blind_automap::BlindTable;
use crate::blind_v3::{
    blind_candidate_identity_key, discover_blind_v3, BlindAutoCoreReport,
    BlindCandidateReviewDecision, BlindCandidateReviewRecord, BlindV3ScanOptions,
};
use crate::confidence_provenance::sha256_hex;
use crate::map_confirmation::MapConfirmationOutcome;
use crate::definition_compatibility::{
    evaluate_a2l_compatibility, evaluate_xdf_compatibility, DefinitionCompatibilityGrade,
    DefinitionCompatibilityReport,
};
use crate::ecu_fingerprint::EcuFingerprint;
use crate::map_classifier::{reconcile_fingerprint_with_isa, reconciled_fingerprint_from_rom};
use crate::mcu_arch::detect_mcu_arch;
use crate::rom_identity::IdentityStatus;
use crate::rom_memory_map::{analyze_rom_memory_map, RomRegionKind};

/// Fixed 10-category deterministic taxonomy for unmatched/unavailable oracle items.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OracleMismatchCategory {
    FlatConstantExcluded,
    DuplicateAxis,
    GeometricallyCovered,
    AddressTranslationMismatch,
    SoftwareVersionMismatch,
    SegmentMappingMismatch,
    ScannerFalseNegative,
    OracleInvalid,
    OracleUnavailable,
    Unresolved,
}

impl OracleMismatchCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::FlatConstantExcluded => "FLAT_CONSTANT_EXCLUDED",
            Self::DuplicateAxis => "DUPLICATE_AXIS",
            Self::GeometricallyCovered => "GEOMETRICALLY_COVERED",
            Self::AddressTranslationMismatch => "ADDRESS_TRANSLATION_MISMATCH",
            Self::SoftwareVersionMismatch => "SOFTWARE_VERSION_MISMATCH",
            Self::SegmentMappingMismatch => "SEGMENT_MAPPING_MISMATCH",
            Self::ScannerFalseNegative => "SCANNER_FALSE_NEGATIVE",
            Self::OracleInvalid => "ORACLE_INVALID",
            Self::OracleUnavailable => "ORACLE_UNAVAILABLE",
            Self::Unresolved => "UNRESOLVED",
        }
    }
}

/// Disposition of a single oracle item relative to Blind V3 candidates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OracleAuditDisposition {
    MatchedExact,
    MatchedWithinTolerance,
    Mismatch(OracleMismatchCategory),
}

/// Full provenance record for one audited oracle item (or unavailable oracle target).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OracleAuditRecord {
    pub rom_path: String,
    pub rom_sha256: String,
    pub definition_path: Option<String>,
    pub definition_sha256: Option<String>,
    pub software_id: String,
    pub address_space: String,
    pub base_address: Option<u64>,
    pub segment: Option<String>,
    pub map_name: String,
    pub oracle_address: usize,
    pub oracle_rows: usize,
    pub oracle_cols: usize,
    pub oracle_cell_bits: u8,
    pub oracle_little_endian: bool,
    pub oracle_is_float: bool,
    pub oracle_axis_meta: String,
    pub nearest_candidate_id: Option<String>,
    pub covering_candidate_id: Option<String>,
    pub nearest_distance_bytes: Option<usize>,
    pub address_tolerance_bytes: usize,
    pub disposition: OracleAuditDisposition,
    pub mismatch_category: Option<OracleMismatchCategory>,
    pub classification_reason: String,
    pub evidence: String,
}

/// Aggregate invariant check result for a `BlindAutoCoreReport`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlindV3InvariantSummary {
    pub candidate_count: usize,
    pub non_finite_scores: usize,
    pub out_of_range_scores: usize,
    pub uncorroborated_confirmed_count: usize,
    pub summary_count_mismatch: bool,
    pub passed: bool,
}

/// Complete audit report for one `(ROM, optional definition)` target.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OracleAuditReport {
    pub rom_path: String,
    pub rom_sha256: String,
    pub raw_rom_sha256: String,
    pub definition_path: Option<String>,
    pub definition_sha256: Option<String>,
    pub rom_size_bytes: usize,
    pub discovered_tables: usize,
    pub discovered_2d: usize,
    pub discovered_1d: usize,
    pub multi_cell_oracle_count: usize,
    pub scalar_1x1_excluded_count: usize,
    pub matched_exact_2b: usize,
    pub matched_within_tolerance: usize,
    pub category_counts: BTreeMap<String, usize>,
    pub software_id: String,
    pub identity_family: String,
    pub identity_status: String,
    pub compatibility_grade: Option<String>,
    pub inferred_bank_delta_bytes: Option<isize>,
    pub invariants: BlindV3InvariantSummary,
    pub records: Vec<OracleAuditRecord>,
}

#[derive(Debug, Clone)]
struct CandidateSpan {
    id: String,
    data_start: usize,
    cover_start: usize,
    cover_end: usize,
}

fn format_cand_id(idx: usize, t: &BlindTable) -> String {
    format!(
        "cand#{idx}@0x{:X}_{}x{}_{}{}",
        t.address,
        t.rows,
        t.cols,
        if t.is_float {
            "f"
        } else if t.is_signed {
            "i"
        } else {
            "u"
        },
        t.cell_bits
    )
}

fn candidate_span(idx: usize, t: &BlindTable) -> CandidateSpan {
    let eb = (t.cell_bits as usize / 8).max(1);
    let data_len = t.rows.saturating_mul(t.cols).saturating_mul(eb).max(eb);
    let data_start = t.address;
    let data_end = data_start.saturating_add(data_len);
    let mut cover_start = data_start;
    let mut cover_end = data_end;

    for ax in [t.x_axis.as_ref(), t.y_axis.as_ref()].into_iter().flatten() {
        let ab = if ax.is_16bit { 2 } else { 1 };
        let ax_start = ax.address;
        let ax_end = ax_start.saturating_add(ax.points.saturating_mul(ab));
        // Only widen contiguous block when axis sits near the matrix (e.g. header axes).
        if ax_start <= data_end + 64 && ax_end + 64 >= data_start {
            cover_start = cover_start.min(ax_start);
            cover_end = cover_end.max(ax_end);
        }
    }

    CandidateSpan {
        id: format_cand_id(idx, t),
        data_start,
        cover_start,
        cover_end,
    }
}

/// Checks deterministic candidate-score and confirmation invariants on a Blind V3 report.
pub fn verify_blind_v3_invariants(report: &BlindAutoCoreReport) -> BlindV3InvariantSummary {
    let mut non_finite_scores = 0usize;
    let mut out_of_range_scores = 0usize;
    let mut uncorroborated_confirmed_count = 0usize;
    let mut counted_confirmed = 0usize;
    let mut counted_probable = 0usize;
    let mut counted_ambiguous = 0usize;
    let mut counted_unknown = 0usize;
    let mut counted_contradicted = 0usize;

    for entry in &report.tables {
        let q = entry.table.quality_score;
        if !q.is_finite() {
            non_finite_scores += 1;
        } else if q < 0.0 {
            out_of_range_scores += 1;
        }
        if let Some(conf) = &entry.confirmation {
            match conf.outcome {
                MapConfirmationOutcome::ConfirmedMatch => {
                    counted_confirmed += 1;
                    uncorroborated_confirmed_count += 1;
                }
                MapConfirmationOutcome::Probable => counted_probable += 1,
                MapConfirmationOutcome::Ambiguous => counted_ambiguous += 1,
                MapConfirmationOutcome::Unknown => counted_unknown += 1,
                MapConfirmationOutcome::Contradicted => counted_contradicted += 1,
            }
        }
    }

    let summary_count_mismatch = report.confirmation_summary.as_ref().is_some_and(|s| {
        s.confirmed_count != counted_confirmed
            || s.probable_count != counted_probable
            || s.ambiguous_count != counted_ambiguous
            || s.unknown_count != counted_unknown
            || s.contradicted_count != counted_contradicted
    });

    BlindV3InvariantSummary {
        candidate_count: report.tables.len(),
        non_finite_scores,
        out_of_range_scores,
        uncorroborated_confirmed_count,
        summary_count_mismatch,
        passed: non_finite_scores == 0
            && out_of_range_scores == 0
            && uncorroborated_confirmed_count == 0
            && !summary_count_mismatch,
    }
}

/// Applies manual operator Confirm/Reject reviews to a Blind V3 report only when full geometry + SHA-256 match.
pub fn apply_manual_review_decisions_for_audit(
    report: &mut BlindAutoCoreReport,
    rom_sha256: &str,
    reviews: &[BlindCandidateReviewRecord],
) -> usize {
    let mut applied = 0usize;
    for entry in &mut report.tables {
        let t = &entry.table;
        let key = blind_candidate_identity_key(
            t.address,
            t.rows,
            t.cols,
            t.cell_bits as u8,
            t.little_endian,
            t.is_signed,
            t.is_float,
            rom_sha256,
        );
        if let Some(rev) = reviews.iter().find(|r| r.key == key && r.rom_sha256 == rom_sha256) {
            if let Some(conf) = &mut entry.confirmation {
                conf.outcome = match rev.decision {
                    BlindCandidateReviewDecision::Confirmed => MapConfirmationOutcome::ConfirmedMatch,
                    BlindCandidateReviewDecision::Rejected => MapConfirmationOutcome::Contradicted,
                };
                applied += 1;
            }
        }
    }
    applied
}

fn dtype_spec(dtype: DType) -> (u8, bool, bool) {
    match dtype {
        DType::U8 => (8, false, false),
        DType::I8 => (8, true, false),
        DType::U16 => (16, false, false),
        DType::I16 => (16, true, false),
        DType::U32 => (32, false, false),
        DType::I32 => (32, true, false),
        DType::F32 => (32, true, true),
    }
}

fn decode_cell(
    rom: &[u8],
    off: usize,
    bits: u8,
    is_signed: bool,
    is_float: bool,
    little_endian: bool,
) -> Option<f64> {
    let bytes = (bits / 8) as usize;
    let slice = rom.get(off..off.checked_add(bytes)?)?;
    match (bits, is_signed, is_float, little_endian) {
        (8, false, false, _) => Some(slice[0] as f64),
        (8, true, false, _) => Some((slice[0] as i8) as f64),
        (16, false, false, true) => Some(u16::from_le_bytes([slice[0], slice[1]]) as f64),
        (16, false, false, false) => Some(u16::from_be_bytes([slice[0], slice[1]]) as f64),
        (16, true, false, true) => Some(i16::from_le_bytes([slice[0], slice[1]]) as f64),
        (16, true, false, false) => Some(i16::from_be_bytes([slice[0], slice[1]]) as f64),
        (32, false, false, true) => {
            Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]) as f64)
        }
        (32, false, false, false) => {
            Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]) as f64)
        }
        (32, true, false, true) => {
            Some(i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]) as f64)
        }
        (32, true, false, false) => {
            Some(i32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]) as f64)
        }
        (32, _, true, true) => {
            let v = f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]) as f64;
            v.is_finite().then_some(v)
        }
        (32, _, true, false) => {
            let v = f32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]) as f64;
            v.is_finite().then_some(v)
        }
        _ => None,
    }
}

fn cell_byte_offset(map: &MapDef, r: usize, c: usize, elem_bytes: usize) -> isize {
    let elem_bits = (elem_bytes * 8) as isize;
    let minor_bits = if map.minor_stride_bits != 0 {
        map.minor_stride_bits as isize
    } else {
        elem_bits
    };
    let row_bits = map.cols as isize * minor_bits + map.major_stride_bits as isize;
    let col_bits = map.rows as isize * minor_bits + map.major_stride_bits as isize;
    let bit_off = if map.column_major {
        (c as isize) * col_bits + (r as isize) * minor_bits
    } else {
        (r as isize) * row_bits + (c as isize) * minor_bits
    };
    (map.address as isize) + (bit_off / 8)
}

#[derive(Debug, Clone, Copy)]
struct MapSliceSummary {
    in_bounds: bool,
    byte_start: usize,
    byte_end: usize,
    all_constant: bool,
    all_zero_or_ff: bool,
    non_finite_count: usize,
    min_val: f64,
    max_val: f64,
    avg_step_norm: f64,
}

fn inspect_map_slice(rom: &[u8], map: &MapDef) -> MapSliceSummary {
    let (bits, is_signed, is_float) = dtype_spec(map.dtype);
    let eb = (bits / 8) as usize;
    let le = map.endian == Endian::Little;
    if map.rows == 0 || map.cols == 0 || map.rows.checked_mul(map.cols).is_none_or(|n| n > 65_536) {
        return MapSliceSummary {
            in_bounds: false,
            byte_start: map.address,
            byte_end: map.address,
            all_constant: false,
            all_zero_or_ff: false,
            non_finite_count: 0,
            min_val: 0.0,
            max_val: 0.0,
            avg_step_norm: 0.0,
        };
    }

    let mut min_off = usize::MAX;
    let mut max_end = 0usize;
    let mut min_v = f64::INFINITY;
    let mut max_v = f64::NEG_INFINITY;
    let mut non_finite = 0usize;
    let mut all_z_or_ff = true;
    let mut grid = Vec::with_capacity(map.rows);

    for r in 0..map.rows {
        let mut row_vals = Vec::with_capacity(map.cols);
        for c in 0..map.cols {
            let off = cell_byte_offset(map, r, c, eb);
            if off < 0 || (off as usize).saturating_add(eb) > rom.len() {
                return MapSliceSummary {
                    in_bounds: false,
                    byte_start: map.address,
                    byte_end: map.address.saturating_add(map.rows * map.cols * eb),
                    all_constant: false,
                    all_zero_or_ff: false,
                    non_finite_count: 0,
                    min_val: 0.0,
                    max_val: 0.0,
                    avg_step_norm: 0.0,
                };
            }
            let uoff = off as usize;
            min_off = min_off.min(uoff);
            max_end = max_end.max(uoff + eb);
            let sl = &rom[uoff..uoff + eb];
            if !sl.iter().all(|&b| b == 0x00 || b == 0xFF) {
                all_z_or_ff = false;
            }
            match decode_cell(rom, uoff, bits, is_signed, is_float, le) {
                Some(v) => {
                    min_v = min_v.min(v);
                    max_v = max_v.max(v);
                    row_vals.push(v);
                }
                None => {
                    non_finite += 1;
                    row_vals.push(f64::NAN);
                }
            }
        }
        grid.push(row_vals);
    }

    let range = (max_v - min_v).max(1e-9);
    let mut diff_sum = 0.0f64;
    let mut diff_n = 0usize;
    for r in 0..map.rows {
        for c in 0..map.cols {
            let v = grid[r][c];
            if !v.is_finite() {
                continue;
            }
            if c + 1 < map.cols && grid[r][c + 1].is_finite() {
                diff_sum += (grid[r][c + 1] - v).abs() / range;
                diff_n += 1;
            }
            if r + 1 < map.rows && grid[r + 1][c].is_finite() {
                diff_sum += (grid[r + 1][c] - v).abs() / range;
                diff_n += 1;
            }
        }
    }

    MapSliceSummary {
        in_bounds: true,
        byte_start: if min_off == usize::MAX { map.address } else { min_off },
        byte_end: max_end.max(map.address),
        all_constant: min_v.is_finite() && (max_v - min_v).abs() <= f64::EPSILON && non_finite == 0,
        all_zero_or_ff: all_z_or_ff,
        non_finite_count: non_finite,
        min_val: if min_v.is_finite() { min_v } else { 0.0 },
        max_val: if max_v.is_finite() { max_v } else { 0.0 },
        avg_step_norm: if diff_n > 0 { diff_sum / diff_n as f64 } else { 0.0 },
    }
}

fn nearest_candidate(spans: &[CandidateSpan], addr: usize) -> Option<(&CandidateSpan, usize)> {
    spans
        .iter()
        .map(|s| (s, s.data_start.abs_diff(addr)))
        .min_by_key(|(_, d)| *d)
}

fn covering_candidate(spans: &[CandidateSpan], start: usize, end: usize) -> Option<&CandidateSpan> {
    let eff_end = end.max(start.saturating_add(1));
    spans.iter().find(|s| start < s.cover_end && eff_end > s.cover_start)
}

fn detect_cal_bank_delta(
    rom: &[u8],
    maps: &[&MapDef],
    spans: &[CandidateSpan],
    tol: usize,
) -> Option<isize> {
    if rom.len() < 0x10_0000 || maps.len() < 8 {
        return None;
    }
    let zero_at_raw = maps
        .iter()
        .filter(|m| {
            m.address + 16 <= rom.len() && rom[m.address..m.address + 16].iter().all(|&b| b == 0x00 || b == 0xFF)
        })
        .count();
    if zero_at_raw * 2 < maps.len() {
        return None;
    }

    let candidate_deltas: [isize; 6] = [
        0x20_0000,
        0x10_0000,
        0x28_0000,
        0x30_0000,
        0x40_0000,
        -(0x20_0000isize),
    ];
    let mut best: Option<(isize, usize)> = None;
    for delta in candidate_deltas {
        let mut hits = 0usize;
        let mut active_shifted = 0usize;
        for m in maps {
            let shifted = m.address as isize + delta;
            if shifted < 0 {
                continue;
            }
            let u = shifted as usize;
            let (bits, _, _) = dtype_spec(m.dtype);
            let span = m.rows.saturating_mul(m.cols).saturating_mul((bits / 8) as usize).max(2);
            if u + span > rom.len() {
                continue;
            }
            if rom[u..u + span.min(32)].iter().all(|&b| b == 0x00 || b == 0xFF) {
                continue;
            }
            active_shifted += 1;
            if nearest_candidate(spans, u).is_some_and(|(_, d)| d <= tol * 4)
                || covering_candidate(spans, u, u + span).is_some()
            {
                hits += 1;
            }
        }
        if active_shifted * 5 >= maps.len() * 3
            && hits * 4 >= active_shifted
            && best.is_none_or(|(_, bh)| hits > bh)
        {
            best = Some((delta, hits));
        }
    }
    best.map(|(d, _)| d)
}

fn detect_address_in_omitted_sparse(
    ingested: &SparseHexIngestResult,
    raw_addr: usize,
) -> Option<(u32, usize)> {
    let base = ingested.base_address.unwrap_or(0) as usize;
    let abs_guess = if raw_addr >= base { raw_addr } else { base.saturating_add(raw_addr) };
    for &(seg_start, seg_len) in &ingested.omitted_segments {
        let s = seg_start as usize;
        let e = s.saturating_add(seg_len);
        if (abs_guess >= s && abs_guess < e) || (raw_addr >= s && raw_addr < e) {
            return Some((seg_start, seg_len));
        }
    }
    None
}

fn format_axis_meta(map: &MapDef) -> String {
    let fmt_ax = |tag: &str, ax_opt: Option<&kivi_defs::model::AxisDef>| match ax_opt {
        Some(ax) => format!("{tag}:{}@0x{:X}", ax.length, ax.address),
        None => format!("{tag}:implicit"),
    };
    format!("{}|{}", fmt_ax("x", map.x_axis.as_ref()), fmt_ax("y", map.y_axis.as_ref()))
}

fn extract_software_id(fp: &EcuFingerprint, compat: Option<&DefinitionCompatibilityReport>) -> String {
    if let Some(c) = compat {
        let r = c.identity.rom_tokens.join(",");
        let d = c.identity.definition_tokens.join(",");
        if !r.is_empty() || !d.is_empty() {
            return format!("rom=[{r}] def=[{d}]");
        }
    }
    if !fp.sw_numbers.is_empty() {
        return fp.sw_numbers.join(",");
    }
    if !fp.part_numbers.is_empty() {
        return fp.part_numbers.join(",");
    }
    "unknown".to_string()
}

fn extract_toyota_ids(text: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 10 <= text.len() {
        if &text[i..i + 6] == b"89663-" {
            let mut j = i + 6;
            while j < text.len()
                && j < i + 14
                && (text[j].is_ascii_alphanumeric() || text[j] == b'-')
            {
                j += 1;
            }
            if j > i + 6 {
                let s = String::from_utf8_lossy(&text[i..j]).to_ascii_uppercase();
                if !out.contains(&s) {
                    out.push(s);
                }
            }
        }
        i += 1;
    }
    out
}

fn extract_10sw_ids(text: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 10 <= text.len() {
        if text[i..].starts_with(b"10SW") && text[i + 4..i + 10].iter().all(u8::is_ascii_alphanumeric) {
            let s = String::from_utf8_lossy(&text[i..i + 10]).to_ascii_uppercase();
            if !out.contains(&s) {
                out.push(s);
            }
        }
        i += 1;
    }
    out
}

fn detect_modern_sw_conflict(
    rom: &[u8],
    def_path: &str,
    def_title: &str,
    compat: &DefinitionCompatibilityReport,
) -> Option<String> {
    if compat.identity.status == IdentityStatus::Conflict {
        return Some(
            compat
                .identity
                .conflict_detail
                .clone()
                .unwrap_or_else(|| compat.identity.reason.clone()),
        );
    }
    let def_blob = format!("{def_path} {def_title}");
    let def_toyota = extract_toyota_ids(def_blob.as_bytes());
    let rom_toyota = extract_toyota_ids(rom);
    if !def_toyota.is_empty()
        && !rom_toyota.is_empty()
        && !def_toyota.iter().any(|d| rom_toyota.contains(d))
    {
        return Some(format!(
            "Hyphenated Toyota SW mismatch: ROM has {:?}, definition targets {:?}",
            rom_toyota, def_toyota
        ));
    }
    let def_sw = extract_10sw_ids(def_blob.as_bytes());
    let rom_sw = extract_10sw_ids(rom);
    if !def_sw.is_empty() && !rom_sw.is_empty() && !def_sw.iter().any(|d| rom_sw.contains(d)) {
        return Some(format!(
            "Bosch 10SW calibration mismatch: ROM has {:?}, definition targets {:?}",
            rom_sw, def_sw
        ));
    }
    let def_up = def_blob.to_ascii_uppercase();
    if def_up.contains("17F15") && !rom.windows(5).any(|w| w == b"17F15") && !rom_sw.is_empty() {
        return Some(format!(
            "Bosch MG1 project mismatch: ROM calibration {:?} does not contain definition tag 17F15",
            rom_sw
        ));
    }
    None
}

fn looks_like_cpu_virtual_address(addr: usize, rom_len: usize) -> bool {
    addr >= rom_len
        && (addr >= 0x8000_0000
            || addr >= 0xA000_0000
            || (0x0800_0000..0x0C00_0000).contains(&addr))
}

fn segment_label_for_offset(ingested: &SparseHexIngestResult, off: usize) -> Option<String> {
    if matches!(ingested.format, FirmwareFormat::RawBinary) {
        return None;
    }
    let base = ingested.base_address.unwrap_or(0) as usize;
    let abs_va = base.saturating_add(off);
    ingested
        .segments
        .iter()
        .find(|s| {
            let st = s.start_address as usize;
            abs_va >= st && abs_va < st.saturating_add(s.data.len())
        })
        .map(|s| format!("seg@0x{:08X}({}B)", s.start_address, s.data.len()))
}

fn parse_definition_for_rom(
    def_path: &str,
    def_bytes: &[u8],
    rom: &[u8],
) -> Result<(Definitions, DefinitionCompatibilityReport, String), String> {
    let lower = def_path.to_ascii_lowercase();
    let text = String::from_utf8_lossy(def_bytes);
    if lower.ends_with(".xdf") {
        let defs = parse_xdf_full(&text).map_err(|e| format!("XDF parse error: {e}"))?;
        let compat = evaluate_xdf_compatibility(rom, &defs, def_path, false, false);
        let addr_space = if defs.header.base_offset != 0 {
            format!(
                "xdf_base_offset(off={},sub={})",
                defs.header.base_offset, defs.header.base_subtract
            )
        } else {
            "xdf_file_offset".to_string()
        };
        Ok((defs, compat, addr_space))
    } else if lower.ends_with(".a2l") {
        let doc = parse_a2l(&text).map_err(|e| format!("A2L parse error: {e}"))?;
        let tr = doc.build_translator_for_rom(rom.len());
        let defs = doc.to_definitions(tr.as_ref());
        let compat = evaluate_a2l_compatibility(rom, &doc, tr.as_ref(), def_path, false);
        let addr_space = if tr.is_some() {
            "a2l_memory_segment_translated".to_string()
        } else {
            "a2l_raw_untranslated".to_string()
        };
        Ok((defs, compat, addr_space))
    } else {
        Err(format!("Unsupported oracle format for `{def_path}`"))
    }
}

/// Audits one `(ROM, optional XDF/A2L definition)` pair against `discover_blind_v3`
/// using the strict 10-category deterministic taxonomy and invariant checks.
pub fn audit_pair_oracle(
    rom_path: &str,
    rom_raw_bytes: &[u8],
    def_path: Option<&str>,
    def_bytes: Option<&[u8]>,
    tolerance_bytes: usize,
) -> OracleAuditReport {
    let tol = tolerance_bytes.max(2);
    let raw_rom_sha256 = sha256_hex(rom_raw_bytes);
    let ingested = match ingest_firmware_sparse(rom_raw_bytes, 0xFF) {
        Ok(r) => r,
        Err(_) => SparseHexIngestResult {
            format: FirmwareFormat::RawBinary,
            segments: Vec::new(),
            base_address: None,
            bytes: rom_raw_bytes.to_vec(),
            primary_segment_index: 0,
            total_payload_bytes: rom_raw_bytes.len(),
            address_span: rom_raw_bytes.len() as u64,
            sparse_truncated_flat: false,
            omitted_segments: Vec::new(),
            warnings: vec!["Container parse failed; fell back to raw buffer".to_string()],
            record_count: 0,
            entry_point: None,
        },
    };

    let rom = &ingested.bytes;
    let rom_sha256 = sha256_hex(rom);
    let def_sha256 = def_bytes.map(sha256_hex);
    let mcu = detect_mcu_arch(rom);
    let raw_fp = reconciled_fingerprint_from_rom(rom);
    let base_address_u64 = ingested.base_address.map(|b| b as u64);

    let report = discover_blind_v3(
        rom,
        &BlindV3ScanOptions {
            include_curves: true,
            ..BlindV3ScanOptions::default()
        },
    );
    let invariants = verify_blind_v3_invariants(&report);
    let discovered_2d = report.tables.iter().filter(|e| !e.table.is_curve).count();
    let discovered_1d = report.tables.iter().filter(|e| e.table.is_curve).count();
    let spans: Vec<CandidateSpan> = report
        .tables
        .iter()
        .enumerate()
        .map(|(idx, e)| candidate_span(idx, &e.table))
        .collect();

    let mut category_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut records = Vec::new();

    let (Some(dpath), Some(dbytes)) = (def_path, def_bytes) else {
        let mut counts = BTreeMap::new();
        counts.insert(OracleMismatchCategory::OracleUnavailable.as_str().to_string(), 1);
        let fp = reconcile_fingerprint_with_isa(raw_fp, mcu.arch, None, Some(rom.len()));
        records.push(OracleAuditRecord {
            rom_path: rom_path.to_string(),
            rom_sha256: rom_sha256.clone(),
            definition_path: def_path.map(str::to_string),
            definition_sha256: def_sha256.clone(),
            software_id: extract_software_id(&fp, None),
            address_space: if ingested.base_address.is_some() {
                "sparse_primary_cluster".to_string()
            } else {
                "raw_binary".to_string()
            },
            base_address: base_address_u64,
            segment: None,
            map_name: "<NO_ORACLE_PAIR>".to_string(),
            oracle_address: 0,
            oracle_rows: 0,
            oracle_cols: 0,
            oracle_cell_bits: 0,
            oracle_little_endian: true,
            oracle_is_float: false,
            oracle_axis_meta: String::new(),
            nearest_candidate_id: None,
            covering_candidate_id: None,
            nearest_distance_bytes: None,
            address_tolerance_bytes: tol,
            disposition: OracleAuditDisposition::Mismatch(OracleMismatchCategory::OracleUnavailable),
            mismatch_category: Some(OracleMismatchCategory::OracleUnavailable),
            classification_reason: "No XDF/A2L ground-truth definition available for ROM"
                .to_string(),
            evidence: format!(
                "rom_len={} discovered={} (2D={}, 1D={})",
                rom.len(),
                report.tables.len(),
                discovered_2d,
                discovered_1d
            ),
        });
        return OracleAuditReport {
            rom_path: rom_path.to_string(),
            rom_sha256,
            raw_rom_sha256,
            definition_path: def_path.map(str::to_string),
            definition_sha256: def_sha256,
            rom_size_bytes: rom.len(),
            discovered_tables: report.tables.len(),
            discovered_2d,
            discovered_1d,
            multi_cell_oracle_count: 0,
            scalar_1x1_excluded_count: 0,
            matched_exact_2b: 0,
            matched_within_tolerance: 0,
            category_counts: counts,
            software_id: extract_software_id(&fp, None),
            identity_family: fp.family.clone(),
            identity_status: format!("{:?}", fp.identity_status),
            compatibility_grade: None,
            inferred_bank_delta_bytes: None,
            invariants,
            records,
        };
    };

    let (defs, compat, base_addr_space) = match parse_definition_for_rom(dpath, dbytes, rom) {
        Ok(v) => v,
        Err(err) => {
            let cat = if dpath.to_ascii_lowercase().ends_with(".cfg")
                || dpath.to_ascii_lowercase().ends_with(".ecu")
            {
                OracleMismatchCategory::OracleUnavailable
            } else {
                OracleMismatchCategory::OracleInvalid
            };
            category_counts.insert(cat.as_str().to_string(), 1);
            records.push(OracleAuditRecord {
                rom_path: rom_path.to_string(),
                rom_sha256: rom_sha256.clone(),
                definition_path: Some(dpath.to_string()),
                definition_sha256: def_sha256.clone(),
                software_id: extract_software_id(&raw_fp, None),
                address_space: "unparsed_definition".to_string(),
                base_address: base_address_u64,
                segment: None,
                map_name: "<DEFINITION_PARSE_ERROR>".to_string(),
                oracle_address: 0,
                oracle_rows: 0,
                oracle_cols: 0,
                oracle_cell_bits: 0,
                oracle_little_endian: true,
                oracle_is_float: false,
                oracle_axis_meta: String::new(),
                nearest_candidate_id: None,
                covering_candidate_id: None,
                nearest_distance_bytes: None,
                address_tolerance_bytes: tol,
                disposition: OracleAuditDisposition::Mismatch(cat),
                mismatch_category: Some(cat),
                classification_reason: err.clone(),
                evidence: format!("file={dpath}"),
            });
            return OracleAuditReport {
                rom_path: rom_path.to_string(),
                rom_sha256,
                raw_rom_sha256,
                definition_path: Some(dpath.to_string()),
                definition_sha256: def_sha256,
                rom_size_bytes: rom.len(),
                discovered_tables: report.tables.len(),
                discovered_2d,
                discovered_1d,
                multi_cell_oracle_count: 0,
                scalar_1x1_excluded_count: 0,
                matched_exact_2b: 0,
                matched_within_tolerance: 0,
                category_counts,
                software_id: extract_software_id(&raw_fp, None),
                identity_family: raw_fp.family.clone(),
                identity_status: format!("{:?}", raw_fp.identity_status),
                compatibility_grade: None,
                inferred_bank_delta_bytes: None,
                invariants,
                records,
            };
        }
    };

    let software_id = extract_software_id(&raw_fp, Some(&compat));
    let mut multi_cell_maps: Vec<&MapDef> = Vec::new();
    let mut scalar_1x1_excluded_count = 0usize;
    for m in &defs.maps {
        if m.rows.max(m.cols) >= 2 {
            multi_cell_maps.push(m);
        } else {
            scalar_1x1_excluded_count += 1;
        }
    }

    if multi_cell_maps.is_empty() {
        let cat = OracleMismatchCategory::OracleUnavailable;
        category_counts.insert(cat.as_str().to_string(), 1);
        records.push(OracleAuditRecord {
            rom_path: rom_path.to_string(),
            rom_sha256: rom_sha256.clone(),
            definition_path: Some(dpath.to_string()),
            definition_sha256: def_sha256.clone(),
            software_id: software_id.clone(),
            address_space: base_addr_space,
            base_address: base_address_u64,
            segment: None,
            map_name: "<NO_MULTI_CELL_TABLES>".to_string(),
            oracle_address: 0,
            oracle_rows: 0,
            oracle_cols: 0,
            oracle_cell_bits: 0,
            oracle_little_endian: true,
            oracle_is_float: false,
            oracle_axis_meta: String::new(),
            nearest_candidate_id: None,
            covering_candidate_id: None,
            nearest_distance_bytes: None,
            address_tolerance_bytes: tol,
            disposition: OracleAuditDisposition::Mismatch(cat),
            mismatch_category: Some(cat),
            classification_reason: format!(
                "Definition has 0 multi-cell tables ({scalar_1x1_excluded_count} 1x1 scalars, {} constants)",
                defs.constants.len()
            ),
            evidence: compat.winning_reason.clone(),
        });
        return OracleAuditReport {
            rom_path: rom_path.to_string(),
            rom_sha256,
            raw_rom_sha256,
            definition_path: Some(dpath.to_string()),
            definition_sha256: def_sha256,
            rom_size_bytes: rom.len(),
            discovered_tables: report.tables.len(),
            discovered_2d,
            discovered_1d,
            multi_cell_oracle_count: 0,
            scalar_1x1_excluded_count,
            matched_exact_2b: 0,
            matched_within_tolerance: 0,
            category_counts,
            software_id,
            identity_family: raw_fp.family.clone(),
            identity_status: format!("{:?}", raw_fp.identity_status),
            compatibility_grade: Some(format!("{:?}", compat.grade)),
            inferred_bank_delta_bytes: None,
            invariants,
            records,
        };
    }

    let bank_delta = detect_cal_bank_delta(rom, &multi_cell_maps, &spans, tol);
    let sw_conflict_detail = detect_modern_sw_conflict(rom, dpath, &defs.header.title, &compat);
    let sw_conflict = sw_conflict_detail.is_some();
    let rom_mem_map = analyze_rom_memory_map(rom, &[]);

    // Track declared axis addresses so standalone 1D entries mirroring a 2D table's axis are marked DUPLICATE_AXIS.
    let mut parent_axis_footprints: HashSet<(usize, usize)> = HashSet::new();
    for m in &multi_cell_maps {
        if m.rows > 1 && m.cols > 1 {
            if let Some(ax) = &m.x_axis {
                if ax.address > 0 {
                    parent_axis_footprints.insert((ax.address, ax.length.max(1)));
                }
            }
            if let Some(ax) = &m.y_axis {
                if ax.address > 0 {
                    parent_axis_footprints.insert((ax.address, ax.length.max(1)));
                }
            }
        }
    }
    let mut seen_table_keys: HashSet<(usize, usize, usize)> = HashSet::new();
    let mut matched_exact_2b = 0usize;
    let mut matched_within_tolerance = 0usize;

    for m in &multi_cell_maps {
        let (bits, is_signed, is_float) = dtype_spec(m.dtype);
        let le = m.endian == Endian::Little;
        let axis_meta = format_axis_meta(m);
        let seg_lbl = segment_label_for_offset(&ingested, m.address);

        let nearest = nearest_candidate(&spans, m.address);
        let nearest_id = nearest.map(|(s, _)| s.id.clone());
        let nearest_dist = nearest.map(|(_, d)| d);
        let cov = covering_candidate(
            &spans,
            m.address,
            m.address
                .saturating_add(m.rows.saturating_mul(m.cols).saturating_mul((bits / 8) as usize)),
        );
        let cov_id = cov.map(|s| s.id.clone());

        let is_dup_entry = !seen_table_keys.insert((m.address, m.rows, m.cols));
        let is_dup_axis = (m.rows == 1 || m.cols == 1)
            && parent_axis_footprints.contains(&(m.address, m.rows.max(m.cols)));

        if !is_dup_entry && !is_dup_axis {
            if let Some(dist) = nearest_dist {
                if dist <= tol {
                    let disp = if dist <= 2 {
                        matched_exact_2b += 1;
                        matched_within_tolerance += 1;
                        OracleAuditDisposition::MatchedExact
                    } else {
                        matched_within_tolerance += 1;
                        OracleAuditDisposition::MatchedWithinTolerance
                    };
                    records.push(OracleAuditRecord {
                        rom_path: rom_path.to_string(),
                        rom_sha256: rom_sha256.clone(),
                        definition_path: Some(dpath.to_string()),
                        definition_sha256: def_sha256.clone(),
                        software_id: software_id.clone(),
                        address_space: base_addr_space.clone(),
                        base_address: base_address_u64,
                        segment: seg_lbl,
                        map_name: m.name.clone(),
                        oracle_address: m.address,
                        oracle_rows: m.rows,
                        oracle_cols: m.cols,
                        oracle_cell_bits: bits,
                        oracle_little_endian: le,
                        oracle_is_float: is_float,
                        oracle_axis_meta: axis_meta,
                        nearest_candidate_id: nearest_id,
                        covering_candidate_id: cov_id,
                        nearest_distance_bytes: nearest_dist,
                        address_tolerance_bytes: tol,
                        disposition: disp,
                        mismatch_category: None,
                        classification_reason: format!(
                            "Matched Blind V3 candidate within {dist} B (tol {tol} B)"
                        ),
                        evidence: String::new(),
                    });
                    continue;
                }
            }
        }

        // Unmatched or duplicate item: classify deterministically in strict priority order.
        let slice = inspect_map_slice(rom, m);

        let (cat, reason, ev) = if m.rows == 0
            || m.cols == 0
            || m.rows.checked_mul(m.cols).is_none_or(|n| n > 65_536)
        {
            (
                OracleMismatchCategory::OracleInvalid,
                format!("Invalid oracle table dimensions {}x{}", m.rows, m.cols),
                "dimension bounds".to_string(),
            )
        } else if let Some((seg_addr, seg_len)) = detect_address_in_omitted_sparse(&ingested, m.address) {
            (
                OracleMismatchCategory::SegmentMappingMismatch,
                format!(
                    "Oracle address 0x{:X} belongs to omitted sparse container segment @0x{:08X} ({seg_len}B)",
                    m.address, seg_addr
                ),
                format!("omitted_segments={} sparse_truncated={}", ingested.omitted_segments.len(), ingested.sparse_truncated_flat),
            )
        } else if !slice.in_bounds && looks_like_cpu_virtual_address(m.address, rom.len()) {
            (
                OracleMismatchCategory::AddressTranslationMismatch,
                format!(
                    "Untranslated virtual CPU address 0x{:X} outside reconstructed buffer len 0x{:X}",
                    m.address,
                    rom.len()
                ),
                format!("base_address={:?}", ingested.base_address),
            )
        } else if !slice.in_bounds {
            let reason_tag = if compat.metrics.size_mismatch {
                (
                    OracleMismatchCategory::SegmentMappingMismatch,
                    format!(
                        "Oracle footprint [0x{:X}..0x{:X}) exceeds partial/truncated ROM size 0x{:X}",
                        m.address, slice.byte_end, rom.len()
                    ),
                    format!("size_mismatch=true rom_len={}", rom.len()),
                )
            } else {
                (
                    OracleMismatchCategory::OracleInvalid,
                    format!(
                        "Oracle address/span [0x{:X}..0x{:X}) out of ROM bounds 0x{:X}",
                        m.address, slice.byte_end, rom.len()
                    ),
                    format!("rom_len={}", rom.len()),
                )
            };
            reason_tag
        } else if is_dup_entry || is_dup_axis {
            (
                OracleMismatchCategory::DuplicateAxis,
                if is_dup_axis {
                    format!(
                        "1D entry @0x{:X} ({}x{}) duplicates an existing multi-cell table axis",
                        m.address, m.rows, m.cols
                    )
                } else {
                    format!(
                        "Duplicate oracle table footprint @0x{:X} ({}x{})",
                        m.address, m.rows, m.cols
                    )
                },
                format!("dup_axis={is_dup_axis} dup_entry={is_dup_entry}"),
            )
        } else if let Some(delta) = bank_delta.filter(|&d| {
            slice.all_zero_or_ff
                && (m.address as isize + d) >= 0
                && ((m.address as isize + d) as usize) < rom.len()
        }) {
            let shifted = (m.address as isize + delta) as usize;
            let shifted_hit = nearest_candidate(&spans, shifted);
            (
                OracleMismatchCategory::AddressTranslationMismatch,
                format!(
                    "Raw oracle @0x{:X} sits in empty fill; shifted calibration bank @0x{:X} (delta={delta:+#X}) maps to active calibration flash",
                    m.address, shifted
                ),
                shifted_hit
                    .map(|(s, dist)| format!("shifted_nearest={} dist={}B", s.id, dist))
                    .unwrap_or_else(|| format!("shifted=0x{shifted:X}")),
            )
        } else if slice.all_constant {
            (
                OracleMismatchCategory::FlatConstantExcluded,
                format!(
                    "Constant matrix in stock ROM (min==max=={:.3}), excluded when include_flat=false",
                    slice.min_val
                ),
                format!("all_z_or_ff={} range=[0x{:X}..0x{:X})", slice.all_zero_or_ff, slice.byte_start, slice.byte_end),
            )
        } else if slice.non_finite_count > 0 {
            (
                OracleMismatchCategory::OracleInvalid,
                format!(
                    "Oracle float/cell decoding produced {} non-finite cell(s)",
                    slice.non_finite_count
                ),
                format!("dtype={bits}b float={is_float} le={le}"),
            )
        } else if sw_conflict {
            (
                OracleMismatchCategory::SoftwareVersionMismatch,
                sw_conflict_detail
                    .clone()
                    .unwrap_or_else(|| compat.identity.reason.clone()),
                format!("rom_ids={:?} def_ids={:?}", compat.identity.rom_tokens, compat.identity.definition_tokens),
            )
        } else if compat.grade == DefinitionCompatibilityGrade::IncompatibleDefinition
            && rom_mem_map.regions.iter().any(|reg| {
                matches!(reg.kind, RomRegionKind::Code | RomRegionKind::BootVectors)
                    && slice.byte_start < reg.end
                    && slice.byte_end > reg.start
            })
            && slice.avg_step_norm > 0.25
        {
            (
                OracleMismatchCategory::OracleInvalid,
                format!(
                    "Incompatible definition points into executable code/vectors (avg_step={:.3}, range=[{:.1}..{:.1}])",
                    slice.avg_step_norm, slice.min_val, slice.max_val
                ),
                format!("compat={:?} addr=0x{:X}", compat.grade, m.address),
            )
        } else if let Some(cspan) = cov {
            (
                OracleMismatchCategory::GeometricallyCovered,
                format!(
                    "Oracle region [0x{:X}..0x{:X}) overlaps Blind V3 candidate {} [0x{:X}..0x{:X})",
                    slice.byte_start, slice.byte_end, cspan.id, cspan.cover_start, cspan.cover_end
                ),
                format!("cand={}", cspan.id),
            )
        } else if slice.avg_step_norm <= 0.35 || slice.max_val > slice.min_val {
            if compat.metrics.size_mismatch && ingested.sparse_truncated_flat {
                (
                    OracleMismatchCategory::SegmentMappingMismatch,
                    "Sparse container cluster truncation shifted/omitted region".to_string(),
                    format!("avg_step={:.3}", slice.avg_step_norm),
                )
            } else {
                (
                    OracleMismatchCategory::ScannerFalseNegative,
                    format!(
                        "Valid mapped non-flat oracle ({}x{} {}{}, avg_step={:.3}) not detected within {} B",
                        m.rows,
                        m.cols,
                        if is_float { "f" } else if is_signed { "i" } else { "u" },
                        bits,
                        slice.avg_step_norm,
                        tol
                    ),
                    format!(
                        "nearest={:?} dist={:?} range=[{:.1}..{:.1}]",
                        nearest_id, nearest_dist, slice.min_val, slice.max_val
                    ),
                )
            }
        } else {
            (
                OracleMismatchCategory::Unresolved,
                "Unable to attribute oracle mismatch deterministically".to_string(),
                format!("avg_step={:.3}", slice.avg_step_norm),
            )
        };

        *category_counts.entry(cat.as_str().to_string()).or_insert(0) += 1;
        records.push(OracleAuditRecord {
            rom_path: rom_path.to_string(),
            rom_sha256: rom_sha256.clone(),
            definition_path: Some(dpath.to_string()),
            definition_sha256: def_sha256.clone(),
            software_id: software_id.clone(),
            address_space: base_addr_space.clone(),
            base_address: base_address_u64,
            segment: seg_lbl,
            map_name: m.name.clone(),
            oracle_address: m.address,
            oracle_rows: m.rows,
            oracle_cols: m.cols,
            oracle_cell_bits: bits,
            oracle_little_endian: le,
            oracle_is_float: is_float,
            oracle_axis_meta: axis_meta,
            nearest_candidate_id: nearest_id,
            covering_candidate_id: cov_id,
            nearest_distance_bytes: nearest_dist,
            address_tolerance_bytes: tol,
            disposition: OracleAuditDisposition::Mismatch(cat),
            mismatch_category: Some(cat),
            classification_reason: reason,
            evidence: ev,
        });
    }

    OracleAuditReport {
        rom_path: rom_path.to_string(),
        rom_sha256,
        raw_rom_sha256,
        definition_path: Some(dpath.to_string()),
        definition_sha256: def_sha256,
        rom_size_bytes: rom.len(),
        discovered_tables: report.tables.len(),
        discovered_2d,
        discovered_1d,
        multi_cell_oracle_count: multi_cell_maps.len(),
        scalar_1x1_excluded_count,
        matched_exact_2b,
        matched_within_tolerance,
        category_counts,
        software_id,
        identity_family: raw_fp.family,
        identity_status: format!("{:?}", raw_fp.identity_status),
        compatibility_grade: Some(format!("{:?}", compat.grade)),
        inferred_bank_delta_bytes: bank_delta,
        invariants,
        records,
    }
}
