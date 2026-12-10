//! Canonical map identity, name/category normalization, and deterministic
//! duplicate/alias relationship analysis for Blind V3 discoveries.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

use crate::blind_automap::BlindTable;
use crate::confidence_provenance::sha256_hex;
use crate::ecu_fingerprint::{EcuFingerprint, EcuIdentityStatus};
use crate::map_classifier::{is_accepted_classification, MapClassification};
use crate::structural_diagnostics::surface_bounding_end_offset;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CategorySource {
    ManualReviewed,
    StrongSemanticEvidence,
    WeakHeuristic,
    GenericRuleLabel,
    Unclassified,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanonicalMapIdentity {
    pub canonical_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_identity_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extended_review_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rom_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ecu_family: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ecu_identity_status: Option<EcuIdentityStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_segment: Option<String>,
    pub absolute_address: usize,
    pub normalized_address: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_address: Option<u32>,
    pub rows: usize,
    pub cols: usize,
    pub dimensionality: u8,
    pub element_count: usize,
    pub dtype: String,
    pub is_signed: bool,
    pub little_endian: bool,
    pub is_curve: bool,
    pub is_column_major: bool,
    pub major_stride_bits: i32,
    pub minor_stride_bits: i32,
    pub byte_span_end: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_axis_address: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_axis_len: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_axis_fingerprint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_axis_address: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_axis_len: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_axis_fingerprint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_data_fingerprint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule_provenance: Option<String>,
    pub detector_source: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NormalizedMapLabel {
    pub canonical_identity_key: String,
    pub raw_detected_name: String,
    pub normalized_display_name: String,
    pub normalized_stem: String,
    pub semantic_category: String,
    pub folder_group: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_rule_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_reviewed_label: Option<String>,
    pub category_source: CategorySource,
    pub category_confidence: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MapRelationshipKind {
    ExactDuplicate,
    SameDataDifferentAddress,
    SameAddressDifferentLayout,
    OverlappingCandidate,
    PossibleAlias,
    SameNameDifferentMap,
    SameMapDifferentName,
    AxisShared,
    MirroredOrCopyCandidate,
    DistinctMap,
    InsufficientEvidence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RelationshipConfidence {
    Deterministic,
    Strong,
    Tentative,
    InsufficientEvidence,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MapRelationshipRecord {
    pub left_key: String,
    pub right_key: String,
    pub left_address: usize,
    pub right_address: usize,
    pub relationship: MapRelationshipKind,
    pub compared_fields: Vec<String>,
    pub matching_fields: Vec<String>,
    pub conflicting_fields: Vec<String>,
    pub evidence_sources: Vec<String>,
    pub confidence_state: RelationshipConfidence,
    pub explanation: String,
    pub safe_to_auto_group: bool,
    pub requires_human_review: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DuplicateAnalysisSummary {
    pub raw_candidate_count: usize,
    pub unique_canonical_count: usize,
    pub exact_duplicate_count: usize,
    pub same_data_different_address_count: usize,
    pub mirrored_or_copy_count: usize,
    pub same_address_different_layout_count: usize,
    pub overlapping_count: usize,
    pub possible_alias_count: usize,
    pub axis_shared_count: usize,
    pub same_name_different_map_count: usize,
    pub same_map_different_name_count: usize,
    pub distinct_map_count: usize,
    pub insufficient_evidence_count: usize,
    pub suppressed_count: usize,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub duplicates_by_ecu_family: BTreeMap<String, usize>,
}

pub fn dtype_label_from_parts(cell_bits: u16, is_signed: bool, is_float: bool) -> &'static str {
    if is_float && cell_bits == 32 {
        "f32"
    } else if cell_bits >= 32 {
        if is_signed { "i32" } else { "u32" }
    } else if cell_bits >= 16 {
        if is_signed { "i16" } else { "u16" }
    } else if is_signed {
        "i8"
    } else {
        "u8"
    }
}

/// Stable, geometry-complete workspace MapDef ID shared across Rust and TypeScript.
#[allow(clippy::too_many_arguments)]
pub fn canonical_workspace_map_id(
    address: usize,
    rows: usize,
    cols: usize,
    cell_bits: u16,
    is_signed: bool,
    is_float: bool,
    little_endian: bool,
    is_column_major: bool,
    major_stride_bits: i32,
    minor_stride_bits: i32,
) -> String {
    let dtype = dtype_label_from_parts(cell_bits, is_signed, is_float);
    let endian = if little_endian { "le" } else { "be" };
    let mut id = format!("blind_v3_{address:06x}_{rows}x{cols}_{dtype}_{endian}");
    if is_column_major {
        id.push_str("_cm");
    }
    if major_stride_bits != 0 {
        id.push_str(&format!("_ms{major_stride_bits}"));
    }
    if minor_stride_bits != 0 {
        id.push_str(&format!("_ns{minor_stride_bits}"));
    }
    id
}

/// Extended review identity key disambiguating 1D vs 2D, column-major, stride, and axes.
#[allow(clippy::too_many_arguments)]
pub fn blind_candidate_extended_identity_key(
    address: usize,
    rows: usize,
    cols: usize,
    cell_bits: u8,
    little_endian: bool,
    is_signed: bool,
    is_float: bool,
    is_curve: bool,
    is_column_major: bool,
    major_stride_bits: i32,
    minor_stride_bits: i32,
    x_axis_addr: Option<usize>,
    y_axis_addr: Option<usize>,
    rom_sha256: &str,
) -> String {
    let sign_tag = if is_float {
        "f"
    } else if is_signed {
        "i"
    } else {
        "u"
    };
    let endian_tag = if little_endian { "le" } else { "be" };
    let dim_kind = if is_curve { "1d" } else { "2d" };
    let orient = if is_column_major { "cm" } else { "rm" };
    let xa = x_axis_addr.map_or_else(|| "none".to_string(), |a| format!("0x{a:X}"));
    let ya = y_axis_addr.map_or_else(|| "none".to_string(), |a| format!("0x{a:X}"));
    format!(
        "0x{address:X}:{rows}x{cols}:{sign_tag}{cell_bits}:{endian_tag}:{dim_kind}:{orient}:{major_stride_bits}:{minor_stride_bits}:{xa}:{ya}:{}",
        rom_sha256.trim().to_ascii_lowercase()
    )
}

fn normalized_hex_sha(raw: Option<&str>) -> Option<String> {
    raw.and_then(|s| {
        let lower = s.trim().to_ascii_lowercase();
        if lower.len() == 64 && lower.bytes().all(|b| b.is_ascii_hexdigit()) {
            Some(lower)
        } else {
            None
        }
    })
}

fn axis_fingerprint(rom: &[u8], ax: &crate::blind_automap::BlindAxis) -> Option<String> {
    let eb = if ax.is_16bit { 2usize } else { 1usize };
    let span = ax.points.checked_mul(eb)?;
    if ax.address > 0 && ax.address.checked_add(span).is_some_and(|e| e <= rom.len()) {
        let digest = sha256_hex(&rom[ax.address..ax.address + span]);
        return Some(format!("ax:{}", &digest[..16]));
    }
    if ax.values.is_empty() {
        return None;
    }
    let serialized: String = ax
        .values
        .iter()
        .map(|v| format!("{v:.4}"))
        .collect::<Vec<_>>()
        .join(",");
    Some(format!("axv:{}", &sha256_hex(serialized.as_bytes())[..16]))
}

#[allow(clippy::too_many_arguments)]
pub fn build_canonical_map_identity(
    rom: &[u8],
    rom_sha256: Option<&str>,
    fingerprint: Option<&EcuFingerprint>,
    base_address: Option<u32>,
    memory_segment: Option<&str>,
    table: &BlindTable,
    is_column_major: bool,
    classification: Option<&MapClassification>,
) -> CanonicalMapIdentity {
    let rom_sha = normalized_hex_sha(rom_sha256).or_else(|| {
        if !rom.is_empty() {
            Some(sha256_hex(rom))
        } else {
            None
        }
    });
    let elem_bytes = usize::from((table.cell_bits.max(8) / 8).min(4)).max(1);
    let normalized_address = match base_address {
        Some(base) if table.address >= base as usize => table.address - base as usize,
        _ => table.address,
    };
    // Span must live in the same coordinate space as `normalized_address`.
    // Computing it from the raw address shifted every span by `base` bytes, so
    // a map at file offset `X` appeared to overlap `X + base` and unrelated
    // maps were flagged OverlappingCandidate / ExactDuplicate and suppressed.
    let end_off = surface_bounding_end_offset(
        normalized_address,
        table.rows,
        table.cols,
        elem_bytes,
        is_column_major,
        table.major_stride_bits,
        table.minor_stride_bits,
    );
    let dtype = dtype_label_from_parts(table.cell_bits, table.is_signed, table.is_float).to_string();
    let dimensionality = if table.rows <= 1 && table.cols <= 1 {
        0
    } else if table.is_curve || table.rows <= 1 {
        1
    } else {
        2
    };
    let x_axis_address = table.x_axis.as_ref().map(|a| a.address);
    let y_axis_address = table.y_axis.as_ref().map(|a| a.address);
    let x_axis_len = table.x_axis.as_ref().map(|a| a.points);
    let y_axis_len = table.y_axis.as_ref().map(|a| a.points);
    let x_axis_fingerprint = table.x_axis.as_ref().and_then(|a| axis_fingerprint(rom, a));
    let y_axis_fingerprint = table.y_axis.as_ref().and_then(|a| axis_fingerprint(rom, a));

    let raw_data_fingerprint = if !rom.is_empty()
        && normalized_address < rom.len()
        && end_off <= rom.len()
        && end_off > normalized_address
    {
        Some(format!(
            "raw:{}",
            &sha256_hex(&rom[normalized_address..end_off])[..24]
        ))
    } else {
        None
    };

    let ecu_family = fingerprint.and_then(|fp| {
        if matches!(fp.identity_status, EcuIdentityStatus::Unknown) || fp.family.trim().is_empty() {
            None
        } else {
            Some(fp.family.clone())
        }
    });

    let canonical_payload = format!(
        "v1|{}|{}|{:X}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        rom_sha.as_deref().unwrap_or("unknown_rom"),
        memory_segment.unwrap_or("unknown_seg"),
        normalized_address,
        table.rows,
        table.cols,
        u8::from(table.is_curve),
        dtype,
        u8::from(table.is_signed),
        u8::from(table.little_endian),
        u8::from(is_column_major),
        table.major_stride_bits,
        table.minor_stride_bits,
        x_axis_address.map_or_else(|| "none".to_string(), |a| format!("{a:X}")),
        y_axis_address.map_or_else(|| "none".to_string(), |a| format!("{a:X}")),
    );
    let canonical_key = format!("cmap:{}", &sha256_hex(canonical_payload.as_bytes())[..32]);

    let review_identity_key = rom_sha.as_deref().map(|sha| {
        crate::blind_v3::blind_candidate_identity_key(
            table.address,
            table.rows,
            table.cols,
            (table.cell_bits.min(32)) as u8,
            table.little_endian,
            table.is_signed,
            table.is_float,
            sha,
        )
    });
    let extended_review_key = rom_sha.as_deref().map(|sha| {
        blind_candidate_extended_identity_key(
            table.address,
            table.rows,
            table.cols,
            (table.cell_bits.min(32)) as u8,
            table.little_endian,
            table.is_signed,
            table.is_float,
            table.is_curve,
            is_column_major,
            table.major_stride_bits,
            table.minor_stride_bits,
            x_axis_address,
            y_axis_address,
            sha,
        )
    });

    CanonicalMapIdentity {
        canonical_key,
        review_identity_key,
        extended_review_key,
        rom_sha256: rom_sha,
        ecu_family,
        ecu_identity_status: fingerprint.map(|fp| fp.identity_status),
        memory_segment: memory_segment.map(ToString::to_string),
        absolute_address: table.address,
        normalized_address,
        base_address,
        rows: table.rows,
        cols: table.cols,
        dimensionality,
        element_count: table.rows.saturating_mul(table.cols),
        dtype,
        is_signed: table.is_signed,
        little_endian: table.little_endian,
        is_curve: table.is_curve,
        is_column_major,
        major_stride_bits: table.major_stride_bits,
        minor_stride_bits: table.minor_stride_bits,
        byte_span_end: end_off,
        x_axis_address,
        x_axis_len,
        x_axis_fingerprint,
        y_axis_address,
        y_axis_len,
        y_axis_fingerprint,
        raw_data_fingerprint,
        rule_provenance: classification
            .filter(|c| is_accepted_classification(c))
            .map(|c| c.rule_id.clone()),
        detector_source: table.detector_source.clone(),
    }
}

/// Strips address/dimension decorators, punctuation noise, and copy counters into a comparable stem.
pub fn normalize_map_name_stem(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    // Drop trailing `(0x...)` or `@0x... (RxC)` annotations emitted by scanners.
    if let Some(at_idx) = s.find("@0x") {
        s.truncate(at_idx);
    }
    while let Some(open_idx) = s.rfind('(') {
        let tail = &s[open_idx..];
        if tail.contains("0x") || tail.ends_with(')') && tail.contains('x') {
            s.truncate(open_idx);
        } else {
            break;
        }
    }
    let lowered = s.to_ascii_lowercase();
    let tokens: Vec<String> = lowered
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|tok| match tok {
            "ign" | "ignt" | "spark" => "ignition".to_string(),
            "inj" | "fueling" => "fuel".to_string(),
            "trq" | "tq" => "torque".to_string(),
            "tgt" => "target".to_string(),
            "lim" | "limit" => "limiter".to_string(),
            "pres" | "press" => "pressure".to_string(),
            "tmp" => "temp".to_string(),
            other => other.to_string(),
        })
        .collect();
    let mut trimmed = tokens;
    while trimmed.len() > 1 {
        let last = trimmed.last().map(String::as_str).unwrap_or("");
        if last.chars().all(|c| c.is_ascii_digit()) {
            trimmed.pop();
        } else {
            break;
        }
    }
    let stem = trimmed.join(" ");
    if stem.is_empty()
        || trimmed.iter().all(|tok| {
            matches!(
                tok.as_str(),
                "unknown" | "unclassified" | "unnamed" | "map" | "table" | "curve"
            )
        })
    {
        "unknown".to_string()
    } else {
        stem
    }
}

fn has_ascii_word(lower: &str, word: &str) -> bool {
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|part| part == word)
}

pub fn normalize_category_name(raw_category: &str) -> String {
    let clean = raw_category.trim();
    if clean.is_empty() {
        return "Unknown / Unclassified".to_string();
    }
    let unprefixed = clean.strip_prefix("Auto-Detected / ").unwrap_or(clean).trim();
    let lower = unprefixed.to_ascii_lowercase();
    if lower.contains("unused") || lower.contains("flat") {
        return "Unused & Flat".to_string();
    }
    if lower == "unknown" || lower == "unclassified" || lower == "auto-detected" {
        return "Unknown / Unclassified".to_string();
    }
    if lower == "engine calibration" {
        return "Engine Calibration".to_string();
    }
    if lower.contains("curves") || lower.contains("compensation") {
        return "Curves & Compensation".to_string();
    }
    if lower.contains("boost") || lower.contains("turbo") {
        return "Boost & Turbo".to_string();
    }
    if lower.contains("throttle") || lower.contains("torque") || lower.contains("driveability") {
        return "Torque & Throttle".to_string();
    }
    if lower.contains("limiter") || lower.contains("protection") {
        return "Limiters & Protection".to_string();
    }
    if lower.contains("fuel") || lower.contains("injection") {
        return "Fuel & Injection".to_string();
    }
    if lower.contains("ignition") || lower.contains("timing") || lower.contains("spark") {
        return "Ignition & Timing".to_string();
    }
    if lower.contains("airflow")
        || has_ascii_word(&lower, "air")
        || has_ascii_word(&lower, "load")
        || lower.contains("maf")
        || has_ascii_word(&lower, "ve")
        || lower.contains("volumetric")
    {
        return "Airflow & Load".to_string();
    }
    if lower.contains("lambda") || lower.contains("afr") || lower.contains("ho2") || lower.contains("closed loop") {
        return "Lambda & AFR".to_string();
    }
    if lower.contains("idle") || lower.contains("thermal") || lower.contains("temp") {
        return "Idle & Thermal".to_string();
    }
    if lower.contains("diagnostic") || lower.contains("dtc") {
        return "Diagnostics & DTC".to_string();
    }
    if lower.contains("traction") {
        return "Traction Control".to_string();
    }
    if lower.contains("quickshifter") || lower.contains("gear") {
        return "Quickshifter & Gear".to_string();
    }
    if lower.contains("valvetrain") || lower.contains("exhaust") {
        return "Valvetrain & Exhaust".to_string();
    }
    unprefixed.to_string()
}

pub fn build_normalized_map_label(
    identity: &CanonicalMapIdentity,
    table: &BlindTable,
    classification: Option<&MapClassification>,
    user_reviewed_label: Option<&str>,
) -> NormalizedMapLabel {
    let accepted_cls = classification.filter(|c| is_accepted_classification(c));
    let addr_hex = format!("0x{:06X}", table.address);
    let dtype_upper = identity.dtype.to_ascii_uppercase();
    let width_label = if table.is_float && table.cell_bits == 32 {
        "32-bit Float".to_string()
    } else if table.is_signed {
        format!("{}-bit Signed", table.cell_bits)
    } else {
        format!("{}-bit", table.cell_bits)
    };

    let reviewed = user_reviewed_label
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    if let Some(rev_name) = reviewed.as_ref() {
        let semantic_cat = accepted_cls
            .map(|c| normalize_category_name(&c.category))
            .unwrap_or_else(|| "Unknown / Unclassified".to_string());
        let folder_group = format!("Auto-Detected / {semantic_cat}");
        let display_name = format!("{rev_name} ({addr_hex})");
        return NormalizedMapLabel {
            canonical_identity_key: identity.canonical_key.clone(),
            raw_detected_name: table.label.clone(),
            normalized_stem: normalize_map_name_stem(rev_name),
            normalized_display_name: display_name,
            semantic_category: semantic_cat,
            folder_group,
            original_rule_label: accepted_cls.map(|c| c.role_name.clone()),
            user_reviewed_label: Some(rev_name.clone()),
            category_source: CategorySource::ManualReviewed,
            category_confidence: 1.0,
        };
    }

    if table.is_flat {
        let base_name = if table.is_curve || table.rows <= 1 {
            format!("{}-pt {} Curve", table.cols, dtype_upper)
        } else {
            format!("{}x{} {} Map", table.rows, table.cols, dtype_upper)
        };
        return NormalizedMapLabel {
            canonical_identity_key: identity.canonical_key.clone(),
            raw_detected_name: table.label.clone(),
            normalized_display_name: format!("{base_name} ({addr_hex})"),
            normalized_stem: "unknown".to_string(),
            semantic_category: "Unused & Flat".to_string(),
            folder_group: "Auto-Detected / Unused & Flat".to_string(),
            original_rule_label: accepted_cls.map(|c| c.role_name.clone()),
            user_reviewed_label: None,
            category_source: CategorySource::Unclassified,
            category_confidence: 0.0,
        };
    }

    if let Some(cls) = accepted_cls {
        if cls.category != "Unused & Flat" {
            let generic = cls.specificity_tier == crate::map_classifier::SpecificityTier::GenericFallback;
            let raw_cat = normalize_category_name(&cls.category);
            let semantic_category = if generic
                && matches!(
                    raw_cat.as_str(),
                    "Fuel & Injection"
                        | "Ignition & Timing"
                        | "Torque & Throttle"
                        | "Boost & Turbo"
                        | "Airflow & Load"
                        | "Lambda & AFR"
                ) {
                "Unknown / Unclassified".to_string()
            } else {
                raw_cat
            };
            let folder_group = if semantic_category == "Unknown / Unclassified" {
                "Auto-Detected / Unknown".to_string()
            } else {
                format!("Auto-Detected / {semantic_category}")
            };
            let category_source = if generic {
                CategorySource::GenericRuleLabel
            } else if semantic_category == "Unknown / Unclassified" {
                CategorySource::WeakHeuristic
            } else {
                CategorySource::StrongSemanticEvidence
            };
            let category_confidence = match category_source {
                CategorySource::StrongSemanticEvidence => 0.78,
                CategorySource::GenericRuleLabel => 0.35,
                CategorySource::WeakHeuristic => 0.25,
                CategorySource::ManualReviewed => 1.0,
                CategorySource::Unclassified => 0.0,
            };
            let clean_role = cls.role_name.split_whitespace().collect::<Vec<_>>().join(" ");
            return NormalizedMapLabel {
                canonical_identity_key: identity.canonical_key.clone(),
                raw_detected_name: table.label.clone(),
                normalized_display_name: format!("{clean_role} ({addr_hex})"),
                normalized_stem: normalize_map_name_stem(&clean_role),
                semantic_category,
                folder_group,
                original_rule_label: Some(cls.role_name.clone()),
                user_reviewed_label: None,
                category_source,
                category_confidence,
            };
        }
    }

    let base_name = if table.is_curve || table.rows <= 1 {
        format!("{}-pt {} Curve", table.cols, dtype_upper)
    } else {
        format!("{}x{} {} Map", table.rows, table.cols, dtype_upper)
    };
    let folder_group = if table.is_curve || table.rows <= 1 {
        format!("Auto-Detected / 1D Curves ({width_label})")
    } else {
        format!("Auto-Detected / 2D Tables ({width_label})")
    };

    NormalizedMapLabel {
        canonical_identity_key: identity.canonical_key.clone(),
        raw_detected_name: table.label.clone(),
        normalized_display_name: format!("{base_name} ({addr_hex})"),
        normalized_stem: "unknown".to_string(),
        semantic_category: "Unknown / Unclassified".to_string(),
        folder_group,
        original_rule_label: None,
        user_reviewed_label: None,
        category_source: CategorySource::Unclassified,
        category_confidence: 0.0,
    }
}

fn spans_overlap(a_start: usize, a_end: usize, b_start: usize, b_end: usize) -> bool {
    a_start < b_end && b_start < a_end
}

fn looks_like_mirror_delta(a_addr: usize, b_addr: usize) -> bool {
    let diff = a_addr.abs_diff(b_addr);
    diff >= 0x4000 && diff.is_power_of_two()
}

pub fn classify_candidate_pair(
    a: &CanonicalMapIdentity,
    a_label: Option<&NormalizedMapLabel>,
    b: &CanonicalMapIdentity,
    b_label: Option<&NormalizedMapLabel>,
) -> MapRelationshipRecord {
    let mut compared = vec![
        "normalized_address".to_string(),
        "shape".to_string(),
        "dtype".to_string(),
        "endian".to_string(),
        "layout".to_string(),
        "raw_data_fingerprint".to_string(),
        "axes".to_string(),
        "normalized_stem".to_string(),
    ];
    let mut matching = Vec::new();
    let mut conflicting = Vec::new();
    let mut sources = vec![a.detector_source.clone(), b.detector_source.clone()];
    sources.sort();
    sources.dedup();

    if a.normalized_address == b.normalized_address {
        matching.push("normalized_address".to_string());
    } else {
        conflicting.push("normalized_address".to_string());
    }
    if a.rows == b.rows && a.cols == b.cols && a.is_curve == b.is_curve {
        matching.push("shape".to_string());
    } else {
        conflicting.push("shape".to_string());
    }
    if a.dtype == b.dtype && a.is_signed == b.is_signed {
        matching.push("dtype".to_string());
    } else {
        conflicting.push("dtype".to_string());
    }
    if a.little_endian == b.little_endian {
        matching.push("endian".to_string());
    } else {
        conflicting.push("endian".to_string());
    }
    if a.is_column_major == b.is_column_major
        && a.major_stride_bits == b.major_stride_bits
        && a.minor_stride_bits == b.minor_stride_bits
    {
        matching.push("layout".to_string());
    } else {
        conflicting.push("layout".to_string());
    }

    let same_raw = match (&a.raw_data_fingerprint, &b.raw_data_fingerprint) {
        (Some(fa), Some(fb)) => {
            if fa == fb {
                matching.push("raw_data_fingerprint".to_string());
                Some(true)
            } else {
                conflicting.push("raw_data_fingerprint".to_string());
                Some(false)
            }
        }
        _ => None,
    };

    let shared_x = a.x_axis_address.zip(b.x_axis_address).is_some_and(|(x1, x2)| {
        x1 > 0 && x1 == x2 && a.x_axis_len == b.x_axis_len
    });
    let shared_y = a.y_axis_address.zip(b.y_axis_address).is_some_and(|(y1, y2)| {
        y1 > 0 && y1 == y2 && a.y_axis_len == b.y_axis_len
    });
    if shared_x || shared_y {
        matching.push("axes".to_string());
    }

    let stem_a = a_label.map(|l| l.normalized_stem.as_str()).unwrap_or("unknown");
    let stem_b = b_label.map(|l| l.normalized_stem.as_str()).unwrap_or("unknown");
    let same_stem = stem_a != "unknown" && stem_a == stem_b;
    if same_stem {
        matching.push("normalized_stem".to_string());
    } else if stem_a != "unknown" && stem_b != "unknown" {
        conflicting.push("normalized_stem".to_string());
    }

    let same_geom = a.rows == b.rows
        && a.cols == b.cols
        && a.is_curve == b.is_curve
        && a.dtype == b.dtype
        && a.is_signed == b.is_signed
        && a.little_endian == b.little_endian
        && a.is_column_major == b.is_column_major
        && a.major_stride_bits == b.major_stride_bits
        && a.minor_stride_bits == b.minor_stride_bits;

    let same_sw_family = a.rom_sha256.is_some() && a.rom_sha256 == b.rom_sha256;
    if same_sw_family {
        compared.push("rom_sha256".to_string());
        matching.push("rom_sha256".to_string());
    }

    if a.normalized_address == b.normalized_address && same_geom {
        if stem_a != "unknown" && stem_b != "unknown" && stem_a != stem_b {
            return MapRelationshipRecord {
                left_key: a.canonical_key.clone(),
                right_key: b.canonical_key.clone(),
                left_address: a.absolute_address,
                right_address: b.absolute_address,
                relationship: MapRelationshipKind::SameMapDifferentName,
                compared_fields: compared,
                matching_fields: matching,
                conflicting_fields: conflicting,
                evidence_sources: sources,
                confidence_state: RelationshipConfidence::Deterministic,
                explanation: format!(
                    "Identical geometry and address 0x{:06X} with different labels ('{}' vs '{}').",
                    a.normalized_address,
                    a_label.map_or("", |l| l.raw_detected_name.as_str()),
                    b_label.map_or("", |l| l.raw_detected_name.as_str()),
                ),
                safe_to_auto_group: false,
                requires_human_review: true,
            };
        }
        return MapRelationshipRecord {
            left_key: a.canonical_key.clone(),
            right_key: b.canonical_key.clone(),
            left_address: a.absolute_address,
            right_address: b.absolute_address,
            relationship: MapRelationshipKind::ExactDuplicate,
            compared_fields: compared,
            matching_fields: matching,
            conflicting_fields: conflicting,
            evidence_sources: sources,
            confidence_state: RelationshipConfidence::Deterministic,
            explanation: format!(
                "Exact duplicate candidate at 0x{:06X} ({}x{} {}, {}).",
                a.normalized_address,
                a.rows,
                a.cols,
                a.dtype,
                if a.little_endian { "le" } else { "be" },
            ),
            safe_to_auto_group: true,
            requires_human_review: false,
        };
    }

    if a.normalized_address == b.normalized_address && !same_geom {
        return MapRelationshipRecord {
            left_key: a.canonical_key.clone(),
            right_key: b.canonical_key.clone(),
            left_address: a.absolute_address,
            right_address: b.absolute_address,
            relationship: MapRelationshipKind::SameAddressDifferentLayout,
            compared_fields: compared,
            matching_fields: matching,
            conflicting_fields: conflicting,
            evidence_sources: sources,
            confidence_state: RelationshipConfidence::Deterministic,
            explanation: format!(
                "Same address 0x{:06X} interpreted with competing layout ({}x{} {} vs {}x{} {}).",
                a.normalized_address, a.rows, a.cols, a.dtype, b.rows, b.cols, b.dtype
            ),
            safe_to_auto_group: false,
            requires_human_review: true,
        };
    }

    if same_raw == Some(true) && a.element_count == b.element_count && a.dtype == b.dtype {
        let kind = if looks_like_mirror_delta(a.normalized_address, b.normalized_address) {
            MapRelationshipKind::MirroredOrCopyCandidate
        } else {
            MapRelationshipKind::SameDataDifferentAddress
        };
        let explain = match kind {
            MapRelationshipKind::MirroredOrCopyCandidate => format!(
                "Identical raw payload separated by power-of-two bank delta 0x{:X} (0x{:06X} vs 0x{:06X}); likely mirrored bank/code copy.",
                a.normalized_address.abs_diff(b.normalized_address),
                a.normalized_address,
                b.normalized_address,
            ),
            _ => format!(
                "Identical raw bytes across distinct addresses 0x{:06X} and 0x{:06X}.",
                a.normalized_address, b.normalized_address,
            ),
        };
        return MapRelationshipRecord {
            left_key: a.canonical_key.clone(),
            right_key: b.canonical_key.clone(),
            left_address: a.absolute_address,
            right_address: b.absolute_address,
            relationship: kind,
            compared_fields: compared,
            matching_fields: matching,
            conflicting_fields: conflicting,
            evidence_sources: sources,
            confidence_state: RelationshipConfidence::Strong,
            explanation: explain,
            safe_to_auto_group: false,
            requires_human_review: true,
        };
    }

    let overlaps_data = spans_overlap(a.normalized_address, a.byte_span_end, b.normalized_address, b.byte_span_end);
    if overlaps_data {
        let addr_delta = a.normalized_address.abs_diff(b.normalized_address);
        let is_alias = addr_delta <= 16 && a.rows == b.rows && a.cols == b.cols;
        let kind = if is_alias {
            MapRelationshipKind::PossibleAlias
        } else {
            MapRelationshipKind::OverlappingCandidate
        };
        return MapRelationshipRecord {
            left_key: a.canonical_key.clone(),
            right_key: b.canonical_key.clone(),
            left_address: a.absolute_address,
            right_address: b.absolute_address,
            relationship: kind,
            compared_fields: compared,
            matching_fields: matching,
            conflicting_fields: conflicting,
            evidence_sources: sources,
            confidence_state: RelationshipConfidence::Strong,
            explanation: if is_alias {
                format!(
                    "Near-aligned overlapping {}x{} windows (+{} bytes apart: 0x{:06X} vs 0x{:06X}); possible phase-shifted alias.",
                    a.rows, a.cols, addr_delta, a.normalized_address, b.normalized_address
                )
            } else {
                format!(
                    "Overlapping byte spans [0x{:06X}..0x{:06X}) vs [0x{:06X}..0x{:06X}).",
                    a.normalized_address, a.byte_span_end, b.normalized_address, b.byte_span_end
                )
            },
            safe_to_auto_group: false,
            requires_human_review: true,
        };
    }

    if shared_x || shared_y {
        return MapRelationshipRecord {
            left_key: a.canonical_key.clone(),
            right_key: b.canonical_key.clone(),
            left_address: a.absolute_address,
            right_address: b.absolute_address,
            relationship: MapRelationshipKind::AxisShared,
            compared_fields: compared,
            matching_fields: matching,
            conflicting_fields: conflicting,
            evidence_sources: sources,
            confidence_state: RelationshipConfidence::Strong,
            explanation: format!(
                "Tables at 0x{:06X} and 0x{:06X} reference a shared breakpoint axis.",
                a.normalized_address, b.normalized_address
            ),
            safe_to_auto_group: true,
            requires_human_review: false,
        };
    }

    if same_stem {
        return MapRelationshipRecord {
            left_key: a.canonical_key.clone(),
            right_key: b.canonical_key.clone(),
            left_address: a.absolute_address,
            right_address: b.absolute_address,
            relationship: MapRelationshipKind::SameNameDifferentMap,
            compared_fields: compared,
            matching_fields: matching,
            conflicting_fields: conflicting,
            evidence_sources: sources,
            confidence_state: RelationshipConfidence::Tentative,
            explanation: format!(
                "Both candidates normalized to stem '{}' at separate locations 0x{:06X} and 0x{:06X}; do not merge without verification.",
                stem_a, a.normalized_address, b.normalized_address
            ),
            safe_to_auto_group: false,
            requires_human_review: true,
        };
    }

    if same_raw.is_none() && (a.raw_data_fingerprint.is_none() || b.raw_data_fingerprint.is_none()) {
        return MapRelationshipRecord {
            left_key: a.canonical_key.clone(),
            right_key: b.canonical_key.clone(),
            left_address: a.absolute_address,
            right_address: b.absolute_address,
            relationship: MapRelationshipKind::InsufficientEvidence,
            compared_fields: compared,
            matching_fields: matching,
            conflicting_fields: conflicting,
            evidence_sources: sources,
            confidence_state: RelationshipConfidence::InsufficientEvidence,
            explanation: "Raw ROM byte fingerprints unavailable (out-of-bounds or metadata-only); cannot verify byte equality.".to_string(),
            safe_to_auto_group: false,
            requires_human_review: true,
        };
    }

    MapRelationshipRecord {
        left_key: a.canonical_key.clone(),
        right_key: b.canonical_key.clone(),
        left_address: a.absolute_address,
        right_address: b.absolute_address,
        relationship: MapRelationshipKind::DistinctMap,
        compared_fields: compared,
        matching_fields: matching,
        conflicting_fields: conflicting,
        evidence_sources: sources,
        confidence_state: RelationshipConfidence::Deterministic,
        explanation: "Distinct non-overlapping maps.".to_string(),
        safe_to_auto_group: false,
        requires_human_review: false,
    }
}

/// Deterministic O(N log N) sweep over candidates that classifies duplicates, aliases, overlaps,
/// shared axes, same-data copies, and name collisions without mutating or deleting candidates.
pub fn analyze_candidate_relationships(
    identities: &[CanonicalMapIdentity],
    labels: &[NormalizedMapLabel],
) -> (Vec<MapRelationshipRecord>, DuplicateAnalysisSummary) {
    let mut label_by_key: HashMap<&str, &NormalizedMapLabel> = HashMap::with_capacity(labels.len());
    for l in labels {
        label_by_key.insert(l.canonical_identity_key.as_str(), l);
    }
    let aligned_labels = labels.len() == identities.len();
    let label_for = |idx: usize, key: &str| -> Option<&NormalizedMapLabel> {
        if aligned_labels {
            if let Some(l) = labels.get(idx) {
                if l.canonical_identity_key == key {
                    return Some(l);
                }
            }
        }
        label_by_key.get(key).copied()
    };

    let mut summary = DuplicateAnalysisSummary {
        raw_candidate_count: identities.len(),
        unique_canonical_count: identities
            .iter()
            .map(|id| id.canonical_key.as_str())
            .collect::<BTreeSet<_>>()
            .len(),
        ..Default::default()
    };

    if identities.len() < 2 {
        summary.distinct_map_count = identities.len();
        return (Vec::new(), summary);
    }

    let mut candidate_pairs: BTreeSet<(usize, usize)> = BTreeSet::new();

    // 1. Address-sorted sweep for identical addresses and byte-span overlaps.
    let mut by_addr: Vec<usize> = (0..identities.len()).collect();
    by_addr.sort_by_key(|&i| (identities[i].normalized_address, identities[i].byte_span_end, i));
    for pos in 0..by_addr.len() {
        let ia = by_addr[pos];
        let a_end = identities[ia].byte_span_end;
        for &ib in by_addr.iter().skip(pos + 1) {
            if identities[ib].normalized_address >= a_end
                && identities[ib].normalized_address > identities[ia].normalized_address
            {
                break;
            }
            let pair = if ia < ib { (ia, ib) } else { (ib, ia) };
            candidate_pairs.insert(pair);
        }
    }

    // 2. Identical raw byte fingerprint buckets (different addresses / mirror copies).
    let mut by_raw: HashMap<&str, Vec<usize>> = HashMap::new();
    for (idx, id) in identities.iter().enumerate() {
        if let Some(ref raw) = id.raw_data_fingerprint {
            by_raw.entry(raw.as_str()).or_default().push(idx);
        }
    }
    for group in by_raw.into_values() {
        if group.len() < 2 {
            continue;
        }
        // Cap per-bucket edges so pathological all-zero filler buckets stay bounded.
        for pos in 0..group.len().min(32) {
            for &j in group.iter().skip(pos + 1).take(16) {
                let ia = group[pos];
                candidate_pairs.insert(if ia < j { (ia, j) } else { (j, ia) });
            }
        }
    }

    // 3. Shared axis buckets.
    let mut by_axis: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for (idx, id) in identities.iter().enumerate() {
        if let (Some(xa), Some(xl)) = (id.x_axis_address, id.x_axis_len) {
            if xa > 0 && xl > 1 {
                by_axis.entry((xa, xl)).or_default().push(idx);
            }
        }
        if let (Some(ya), Some(yl)) = (id.y_axis_address, id.y_axis_len) {
            if ya > 0 && yl > 1 {
                by_axis.entry((ya, yl)).or_default().push(idx);
            }
        }
    }
    for group in by_axis.into_values() {
        if group.len() < 2 {
            continue;
        }
        let anchor = group[0];
        for &other in group.iter().skip(1).take(16) {
            candidate_pairs.insert(if anchor < other { (anchor, other) } else { (other, anchor) });
        }
    }

    // 4. Normalized stem buckets (`SAME_NAME_DIFFERENT_MAP` visibility).
    let mut by_stem: HashMap<&str, Vec<usize>> = HashMap::new();
    for (idx, id) in identities.iter().enumerate() {
        if let Some(lbl) = label_for(idx, id.canonical_key.as_str()) {
            if lbl.normalized_stem != "unknown" {
                by_stem.entry(lbl.normalized_stem.as_str()).or_default().push(idx);
            }
        }
    }
    for group in by_stem.into_values() {
        if group.len() < 2 {
            continue;
        }
        let anchor = group[0];
        for &other in group.iter().skip(1).take(24) {
            candidate_pairs.insert(if anchor < other { (anchor, other) } else { (other, anchor) });
        }
    }

    let mut records = Vec::new();
    let mut non_distinct_nodes = vec![false; identities.len()];

    for (ia, ib) in candidate_pairs {
        let a = &identities[ia];
        let b = &identities[ib];
        let la = label_for(ia, a.canonical_key.as_str());
        let lb = label_for(ib, b.canonical_key.as_str());
        let rec = classify_candidate_pair(a, la, b, lb);
        if rec.relationship == MapRelationshipKind::DistinctMap {
            continue;
        }
        non_distinct_nodes[ia] = true;
        non_distinct_nodes[ib] = true;

        match rec.relationship {
            MapRelationshipKind::ExactDuplicate => summary.exact_duplicate_count += 1,
            MapRelationshipKind::SameDataDifferentAddress => summary.same_data_different_address_count += 1,
            MapRelationshipKind::MirroredOrCopyCandidate => summary.mirrored_or_copy_count += 1,
            MapRelationshipKind::SameAddressDifferentLayout => summary.same_address_different_layout_count += 1,
            MapRelationshipKind::OverlappingCandidate => summary.overlapping_count += 1,
            MapRelationshipKind::PossibleAlias => summary.possible_alias_count += 1,
            MapRelationshipKind::AxisShared => summary.axis_shared_count += 1,
            MapRelationshipKind::SameNameDifferentMap => summary.same_name_different_map_count += 1,
            MapRelationshipKind::SameMapDifferentName => summary.same_map_different_name_count += 1,
            MapRelationshipKind::InsufficientEvidence => summary.insufficient_evidence_count += 1,
            MapRelationshipKind::DistinctMap => {}
        }

        if matches!(
            rec.relationship,
            MapRelationshipKind::ExactDuplicate
                | MapRelationshipKind::SameMapDifferentName
                | MapRelationshipKind::PossibleAlias
                | MapRelationshipKind::SameAddressDifferentLayout
        ) {
            let fam = a
                .ecu_family
                .as_deref()
                .or(b.ecu_family.as_deref())
                .unwrap_or("Unclassified")
                .to_string();
            *summary.duplicates_by_ecu_family.entry(fam).or_insert(0) += 1;
        }

        records.push(rec);
    }

    summary.distinct_map_count = non_distinct_nodes.iter().filter(|&&hit| !hit).count();
    records.sort_by_key(|r| (r.left_address, r.right_address, r.relationship));
    (records, summary)
}
