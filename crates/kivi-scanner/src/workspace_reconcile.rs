//! Authoritative canonical identity, multi-source reconciliation, conflict tracking,
//! and revision-aware verification invalidation for workspace `MapDef` items.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use kivi_core::types::{DType, Endian};
use kivi_defs::model::{
    AxisDef, AxisProvenance, MapConflictRecord, MapDef, MapFieldDiff, MapKind, MapSourceRecord,
    MapVerificationHistoryEntry, MapVerificationStamp,
};

use crate::confidence_provenance::sha256_hex;
use crate::map_identity::{canonical_workspace_map_id, normalize_map_name_stem};

fn table_byte_span(map: &MapDef) -> (usize, usize) {
    let elem_bytes = map.dtype.byte_size().max(1);
    let rows = map.rows.max(1);
    let cols = map.cols.max(1);
    let minor_step = if map.minor_stride_bits != 0 {
        (map.minor_stride_bits.unsigned_abs() as usize) / 8
    } else {
        elem_bytes
    };
    let major_step = if map.major_stride_bits != 0 {
        (map.major_stride_bits.unsigned_abs() as usize) / 8
    } else if map.column_major {
        rows.saturating_mul(minor_step)
    } else {
        cols.saturating_mul(minor_step)
    };
    let major_cnt = if map.column_major { cols } else { rows };
    let minor_cnt = if map.column_major { rows } else { cols };
    let total = (major_cnt.saturating_sub(1))
        .saturating_mul(major_step)
        .saturating_add((minor_cnt.saturating_sub(1)).saturating_mul(minor_step))
        .saturating_add(elem_bytes);
    (map.address, map.address.saturating_add(total))
}

const MAX_VERIFY_HISTORY: usize = 10;

/// Metadata describing an imported definition source or user workspace action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportSourceMeta {
    pub source_id: String,
    pub source_name: String,
    pub source_format: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_sha256: Option<String>,
    pub imported_at_ms: u64,
    pub authoritative: bool,
}

impl ImportSourceMeta {
    pub fn new(
        source_id: impl Into<String>,
        source_name: impl Into<String>,
        source_format: impl Into<String>,
        source_sha256: Option<String>,
        authoritative: bool,
    ) -> Self {
        Self {
            source_id: source_id.into(),
            source_name: source_name.into(),
            source_format: source_format.into(),
            source_sha256,
            imported_at_ms: now_epoch_ms(),
            authoritative,
        }
    }
}

/// Merge policy applied when reconciling incoming maps against current workspace maps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReconcileMode {
    /// Merge non-destructively across XDF, A2L, DAMOS, KP, XML, INI, `.kivi.json`, Blind V3, and Custom.
    Merge,
    /// Incrementally merge or deduplicate incoming maps (e.g. per-card Add Map or Import Filtered) without evicting existing items sharing the same source_id.
    MergeIncremental,
    /// Replace prior `definition`-origin maps (XDF lens reload) while retaining blind/custom maps and tracking IDs.
    ReplaceDefinitionOrigin,
    /// Replace entire workspace map list cleanly with fresh canonical identity metadata.
    ReplaceAll,
}

/// Outcome metrics returned after reconciling workspace maps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceReconcileOutcome {
    pub maps: Vec<MapDef>,
    pub merged_count: usize,
    pub added_count: usize,
    pub conflict_count: usize,
    pub idempotent_count: usize,
    pub removed_stale_count: usize,
}

pub fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn dtype_bits_signed_float(dtype: DType) -> (u16, bool, bool) {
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

fn dtype_str(dtype: DType) -> &'static str {
    match dtype {
        DType::U8 => "U8",
        DType::I8 => "I8",
        DType::U16 => "U16",
        DType::I16 => "I16",
        DType::U32 => "U32",
        DType::I32 => "I32",
        DType::F32 => "F32",
    }
}

fn endian_str(endian: Endian) -> &'static str {
    match endian {
        Endian::Little => "LE",
        Endian::Big => "BE",
    }
}

fn axis_summary(ax: Option<&AxisDef>) -> Option<String> {
    let a = ax?;
    let prov = match a.effective_provenance() {
        AxisProvenance::RomBacked => "ROM",
        AxisProvenance::Fixed => "Fixed",
        AxisProvenance::Virtual => "Virtual",
        AxisProvenance::Inferred => "Inferred",
        AxisProvenance::Missing => "Missing",
        AxisProvenance::Unsupported => "Unsupported",
    };
    Some(format!(
        "{}@0x{:X}[{}]:{}",
        prov,
        a.address,
        a.length,
        a.scaling.unit.trim()
    ))
}

fn axes_compatible(a: Option<&AxisDef>, b: Option<&AxisDef>) -> bool {
    match (a, b) {
        (None, None) => true,
        // One side missing/synthetic axis does not conflict with an explicit axis from another source.
        (Some(_), None) | (None, Some(_)) => true,
        (Some(ax1), Some(ax2)) => {
            if ax1.length != ax2.length && ax1.length > 0 && ax2.length > 0 {
                return false;
            }
            let p1 = ax1.effective_provenance();
            let p2 = ax2.effective_provenance();
            if p1 == AxisProvenance::RomBacked && p2 == AxisProvenance::RomBacked {
                return ax1.address == ax2.address;
            }
            if !ax1.values.is_empty() && !ax2.values.is_empty() && ax1.values.len() == ax2.values.len()
            {
                let max_delta = ax1
                    .values
                    .iter()
                    .zip(&ax2.values)
                    .map(|(v1, v2)| (v1 - v2).abs())
                    .fold(0.0f64, f64::max);
                if max_delta > 1e-3 {
                    return false;
                }
            }
            true
        }
    }
}

fn axes_explicitly_conflict(a: Option<&AxisDef>, b: Option<&AxisDef>) -> bool {
    match (a, b) {
        (Some(ax1), Some(ax2)) => {
            if ax1.length != ax2.length && ax1.length > 0 && ax2.length > 0 {
                return true;
            }
            let p1 = ax1.effective_provenance();
            let p2 = ax2.effective_provenance();
            if p1 == AxisProvenance::RomBacked
                && p2 == AxisProvenance::RomBacked
                && ax1.address != ax2.address
            {
                return true;
            }
            if (p1 == AxisProvenance::RomBacked && p2 == AxisProvenance::Fixed && ax1.address > 0)
                || (p2 == AxisProvenance::RomBacked
                    && p1 == AxisProvenance::Fixed
                    && ax2.address > 0)
            {
                return true;
            }
            if !ax1.values.is_empty()
                && !ax2.values.is_empty()
                && ax1.values.len() == ax2.values.len()
            {
                let max_delta = ax1
                    .values
                    .iter()
                    .zip(&ax2.values)
                    .map(|(v1, v2)| (v1 - v2).abs())
                    .fold(0.0f64, f64::max);
                if max_delta > 1e-2 {
                    return true;
                }
            }
            false
        }
        _ => false,
    }
}

/// Computes deterministic canonical identity key for a workspace `MapDef`.
pub fn compute_workspace_canonical_key(
    map: &MapDef,
    rom: Option<&[u8]>,
    base_address: usize,
) -> String {
    let (bits, is_signed, is_float) = dtype_bits_signed_float(map.dtype);
    let norm_addr = map.address.saturating_sub(base_address);
    let x_ax_addr = map
        .x_axis
        .as_ref()
        .filter(|a| a.effective_provenance() == AxisProvenance::RomBacked)
        .map(|a| a.address.saturating_sub(base_address));
    let y_ax_addr = map
        .y_axis
        .as_ref()
        .filter(|a| a.effective_provenance() == AxisProvenance::RomBacked)
        .map(|a| a.address.saturating_sub(base_address));
    let payload_digest = rom
        .map(|bytes| {
            let end = table_byte_span(map).1;
            if map.address < bytes.len() && end <= bytes.len() && end > map.address {
                sha256_hex(&bytes[map.address..end])
            } else {
                String::new()
            }
        })
        .unwrap_or_default();
    let kind_tag = match map.kind {
        MapKind::Table => "tbl",
        MapKind::Constant => "const",
        MapKind::Flag => "flag",
        MapKind::Function => "fn",
    };
    let mask_tag = map
        .bit_mask
        .map(|m| format!("m{m:x}"))
        .unwrap_or_default();
    let ws_id = canonical_workspace_map_id(
        norm_addr,
        map.rows,
        map.cols,
        bits,
        map.endian == Endian::Little,
        is_signed,
        is_float,
        map.column_major,
        map.major_stride_bits,
        map.minor_stride_bits,
    );
    let raw = format!(
        "{kind_tag}|{ws_id}|{mask_tag}|x={}|y={}|p={}",
        x_ax_addr.map(|a| format!("{a:x}")).unwrap_or_default(),
        y_ax_addr.map(|a| format!("{a:x}")).unwrap_or_default(),
        payload_digest
    );
    format!("wmap:{}", &sha256_hex(raw.as_bytes())[..24])
}

/// Computes deterministic fingerprint over all verification-sensitive fields of a `MapDef`.
pub fn compute_map_fingerprint(map: &MapDef) -> String {
    let x_sig = axis_summary(map.x_axis.as_ref()).unwrap_or_default();
    let y_sig = axis_summary(map.y_axis.as_ref()).unwrap_or_default();
    let eq = map.scaling.equation.trim();
    let unit = map.scaling.unit.trim();
    let raw = format!(
        "{}|{}|{:x}|{}x{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        map.name.trim(),
        map.category.trim(),
        map.address,
        map.rows,
        map.cols,
        dtype_str(map.dtype),
        endian_str(map.endian),
        map.column_major,
        map.major_stride_bits,
        map.minor_stride_bits,
        eq,
        unit,
        map.scaling.decimals,
        x_sig,
        y_sig
    );
    sha256_hex(raw.as_bytes())[..24].to_string()
}

/// Computes fine-grained stale reasons and invalidated dimensions per field edit matrix.
pub fn compute_map_field_invalidations(old: &MapDef, new: &MapDef) -> (Vec<String>, Vec<String>) {
    let mut reasons = Vec::new();
    let mut dims = BTreeSet::new();
    if old.name != new.name {
        reasons.push("display_name_changed".to_string());
        dims.insert("Metadata".to_string());
    }
    if old.category != new.category {
        reasons.push("category_changed".to_string());
        dims.insert("Classification".to_string());
        dims.insert("Semantic".to_string());
    }
    if old.address != new.address {
        reasons.push("address_changed".to_string());
        dims.insert("RomAddress".to_string());
        dims.insert("Bounds".to_string());
    }
    if old.rows != new.rows || old.cols != new.cols {
        reasons.push("dimensions_changed".to_string());
        dims.insert("StructuralLayout".to_string());
        dims.insert("Dimensions".to_string());
    }
    if old.dtype != new.dtype {
        reasons.push("dtype_changed".to_string());
        dims.insert("PayloadInterpretation".to_string());
        dims.insert("Datatype".to_string());
    }
    if old.endian != new.endian {
        reasons.push("endian_changed".to_string());
        dims.insert("PayloadInterpretation".to_string());
        dims.insert("Endianness".to_string());
    }
    if old.column_major != new.column_major
        || old.major_stride_bits != new.major_stride_bits
        || old.minor_stride_bits != new.minor_stride_bits
    {
        reasons.push("orientation_or_stride_changed".to_string());
        dims.insert("LayoutValidation".to_string());
    }
    if old.x_axis != new.x_axis || old.y_axis != new.y_axis {
        reasons.push("axis_changed".to_string());
        dims.insert("AxisVerification".to_string());
    }
    if old.scaling != new.scaling {
        reasons.push("scaling_or_unit_changed".to_string());
        dims.insert("ConversionScaling".to_string());
        dims.insert("Plausibility".to_string());
    }
    (reasons, dims.into_iter().collect())
}

fn push_stamp_history(stamp: &mut MapVerificationStamp) {
    if stamp.status.is_empty() || stamp.stale {
        return;
    }
    stamp.history.push(MapVerificationHistoryEntry {
        rom_revision: stamp.rom_revision,
        maps_revision: stamp.maps_revision,
        status: stamp.status.clone(),
        reason: stamp.reason.clone().unwrap_or_default(),
        verified_at_ms: stamp.verified_at_ms,
    });
    if stamp.history.len() > MAX_VERIFY_HISTORY {
        let drop_n = stamp.history.len() - MAX_VERIFY_HISTORY;
        stamp.history.drain(0..drop_n);
    }
}

/// Marks a map's existing verification stamp as stale if any verification-sensitive field changed.
pub fn apply_field_edit_invalidation(
    old_map: &MapDef,
    new_map: &mut MapDef,
    rom_revision: u64,
    maps_revision: u64,
) {
    let (reasons, dims) = compute_map_field_invalidations(old_map, new_map);
    if reasons.is_empty() {
        return;
    }
    let Some(ref mut stamp) = new_map.verification_stamp else {
        return;
    };
    push_stamp_history(stamp);
    stamp.stale = true;
    stamp.status = "stale".to_string();
    stamp.rom_revision = rom_revision;
    stamp.maps_revision = maps_revision;
    for r in reasons {
        if !stamp.stale_reasons.contains(&r) {
            stamp.stale_reasons.push(r);
        }
    }
    for d in dims {
        if !stamp.invalidated_dimensions.contains(&d) {
            stamp.invalidated_dimensions.push(d);
        }
    }
}

fn range_overlaps(a: (usize, usize), b: (usize, usize)) -> bool {
    a.0 < b.1 && b.0 < a.1
}

/// Invalidates verification stamps on maps whose payload or ROM-backed axes intersect edited ROM ranges.
/// Passing `changed_ranges.is_empty()` treats the edit as full-ROM (e.g., undo/redo/ROM reload).
pub fn invalidate_verification_for_rom_edits(
    maps: &mut [MapDef],
    changed_ranges: &[(usize, usize)],
    rom_revision: u64,
    rom_sha256: Option<&str>,
    maps_revision: u64,
) {
    for map in maps.iter_mut() {
        if map.verification_stamp.is_none() {
            continue;
        }
        let touches = if changed_ranges.is_empty() {
            true
        } else {
            let map_span = table_byte_span(map);
            let hits_map = changed_ranges.iter().any(|&r| range_overlaps(map_span, r));
            let hits_axis = [map.x_axis.as_ref(), map.y_axis.as_ref()]
                .into_iter()
                .flatten()
                .filter(|ax| ax.effective_provenance() == AxisProvenance::RomBacked && ax.length > 0)
                .any(|ax| {
                    let ax_span = (
                        ax.address,
                        ax.address.saturating_add(ax.length.saturating_mul(ax.dtype.byte_size().max(1))),
                    );
                    changed_ranges.iter().any(|&r| range_overlaps(ax_span, r))
                });
            hits_map || hits_axis
        };
        if !touches {
            continue;
        }
        let Some(ref mut stamp) = map.verification_stamp else {
            continue;
        };
        push_stamp_history(stamp);
        stamp.stale = true;
        stamp.status = "stale".to_string();
        stamp.rom_revision = rom_revision;
        stamp.maps_revision = maps_revision;
        if let Some(sha) = rom_sha256 {
            stamp.rom_sha256 = Some(sha.to_string());
        }
        if !stamp.stale_reasons.iter().any(|r| r == "rom_bytes_changed") {
            stamp.stale_reasons.push("rom_bytes_changed".to_string());
        }
        for dim in ["PayloadInterpretation", "DownstreamChecks"] {
            if !stamp.invalidated_dimensions.iter().any(|d| d == dim) {
                stamp.invalidated_dimensions.push(dim.to_string());
            }
        }
    }
}

/// Stamps verification statuses onto workspace maps at exact `(rom_revision, maps_revision, rom_sha256)`.
pub fn stamp_workspace_verification(
    maps: &mut [MapDef],
    per_map_status: &BTreeMap<String, (String, String)>,
    rom_revision: u64,
    maps_revision: u64,
    rom_sha256: Option<&str>,
) {
    let now = now_epoch_ms();
    for map in maps.iter_mut() {
        let Some((status, reason)) = per_map_status.get(&map.id) else {
            continue;
        };
        let mut history = map
            .verification_stamp
            .as_ref()
            .map(|s| s.history.clone())
            .unwrap_or_default();
        if let Some(ref mut prev) = map.verification_stamp {
            if !prev.stale && !prev.status.is_empty() {
                push_stamp_history(prev);
                history = prev.history.clone();
            }
        }
        map.verification_stamp = Some(MapVerificationStamp {
            rom_revision,
            maps_revision,
            rom_sha256: rom_sha256.map(ToString::to_string),
            map_fingerprint: Some(compute_map_fingerprint(map)),
            status: status.clone(),
            stale: false,
            stale_reasons: Vec::new(),
            invalidated_dimensions: Vec::new(),
            reason: (!reason.is_empty()).then_some(reason.clone()),
            verified_at_ms: now,
            history,
        });
    }
}

fn infer_fallback_source_from_map(map: &MapDef) -> (String, String, String, bool) {
    match map.origin.as_deref() {
        Some("blind_v3") => (
            "blind_v3".to_string(),
            "Blind V3 Scan".to_string(),
            "blind_v3".to_string(),
            false,
        ),
        Some("blind_draft") => (
            "blind_draft".to_string(),
            "Blind V3 Draft".to_string(),
            "kivi_json".to_string(),
            false,
        ),
        Some("blind_scan") => (
            "blind_scan".to_string(),
            "Blind Scan".to_string(),
            "blind_v2".to_string(),
            false,
        ),
        Some("custom") => (
            "custom".to_string(),
            "Custom Map".to_string(),
            "custom".to_string(),
            true,
        ),
        _ => (
            "workspace_definition".to_string(),
            "Definition".to_string(),
            "definition".to_string(),
            true,
        ),
    }
}

fn build_source_record(map: &MapDef, meta: &ImportSourceMeta, is_active: bool) -> MapSourceRecord {
    MapSourceRecord {
        source_id: meta.source_id.clone(),
        source_name: meta.source_name.clone(),
        source_format: meta.source_format.clone(),
        source_sha256: meta.source_sha256.clone(),
        imported_at_ms: meta.imported_at_ms,
        original_id: map.id.clone(),
        original_name: map.name.clone(),
        category: map.category.clone(),
        address: map.address,
        rows: map.rows,
        cols: map.cols,
        dtype: map.dtype,
        endian: map.endian,
        column_major: map.column_major,
        major_stride_bits: map.major_stride_bits,
        minor_stride_bits: map.minor_stride_bits,
        equation: map.scaling.equation.clone(),
        unit: map.scaling.unit.clone(),
        x_axis_summary: axis_summary(map.x_axis.as_ref()),
        y_axis_summary: axis_summary(map.y_axis.as_ref()),
        is_active,
    }
}

fn ensure_default_source_record(map: &mut MapDef) {
    if map.source_records.is_empty() {
        let (sid, sname, sfmt, auth) = infer_fallback_source_from_map(map);
        let meta = ImportSourceMeta {
            source_id: sid,
            source_name: sname,
            source_format: sfmt,
            source_sha256: None,
            imported_at_ms: 0,
            authoritative: auth,
        };
        map.source_records.push(build_source_record(map, &meta, true));
    }
}

fn is_source_record_authoritative(rec: &MapSourceRecord) -> bool {
    !matches!(
        rec.source_format.as_str(),
        "blind_v3" | "blind_v2" | "blind_scan" | "blind_draft"
    )
}

fn compute_field_diffs(a: &MapDef, b: &MapDef) -> Vec<MapFieldDiff> {
    let mut diffs = Vec::new();
    if a.address != b.address {
        diffs.push(MapFieldDiff {
            field: "address".to_string(),
            active_value: format!("0x{:X}", a.address),
            other_value: format!("0x{:X}", b.address),
        });
    }
    if a.rows != b.rows || a.cols != b.cols {
        diffs.push(MapFieldDiff {
            field: "dimensions".to_string(),
            active_value: format!("{}x{}", a.rows, a.cols),
            other_value: format!("{}x{}", b.rows, b.cols),
        });
    }
    if a.dtype != b.dtype {
        diffs.push(MapFieldDiff {
            field: "dtype".to_string(),
            active_value: dtype_str(a.dtype).to_string(),
            other_value: dtype_str(b.dtype).to_string(),
        });
    }
    if a.endian != b.endian {
        diffs.push(MapFieldDiff {
            field: "endian".to_string(),
            active_value: endian_str(a.endian).to_string(),
            other_value: endian_str(b.endian).to_string(),
        });
    }
    if a.column_major != b.column_major {
        diffs.push(MapFieldDiff {
            field: "orientation".to_string(),
            active_value: if a.column_major { "column_major" } else { "row_major" }.to_string(),
            other_value: if b.column_major { "column_major" } else { "row_major" }.to_string(),
        });
    }
    if a.major_stride_bits != b.major_stride_bits || a.minor_stride_bits != b.minor_stride_bits {
        diffs.push(MapFieldDiff {
            field: "strides".to_string(),
            active_value: format!("{}/{}", a.major_stride_bits, a.minor_stride_bits),
            other_value: format!("{}/{}", b.major_stride_bits, b.minor_stride_bits),
        });
    }
    let ax_x1 = axis_summary(a.x_axis.as_ref()).unwrap_or_else(|| "none".to_string());
    let ax_x2 = axis_summary(b.x_axis.as_ref()).unwrap_or_else(|| "none".to_string());
    if ax_x1 != ax_x2 {
        diffs.push(MapFieldDiff {
            field: "x_axis".to_string(),
            active_value: ax_x1,
            other_value: ax_x2,
        });
    }
    let ax_y1 = axis_summary(a.y_axis.as_ref()).unwrap_or_else(|| "none".to_string());
    let ax_y2 = axis_summary(b.y_axis.as_ref()).unwrap_or_else(|| "none".to_string());
    if ax_y1 != ax_y2 {
        diffs.push(MapFieldDiff {
            field: "y_axis".to_string(),
            active_value: ax_y1,
            other_value: ax_y2,
        });
    }
    if a.scaling.equation.trim() != b.scaling.equation.trim() {
        diffs.push(MapFieldDiff {
            field: "equation".to_string(),
            active_value: a.scaling.equation.clone(),
            other_value: b.scaling.equation.clone(),
        });
    }
    if a.scaling.unit.trim() != b.scaling.unit.trim() {
        diffs.push(MapFieldDiff {
            field: "unit".to_string(),
            active_value: a.scaling.unit.clone(),
            other_value: b.scaling.unit.clone(),
        });
    }
    diffs
}

fn maps_structurally_identical_and_compatible(a: &MapDef, b: &MapDef) -> bool {
    a.kind == b.kind
        && a.address == b.address
        && a.rows == b.rows
        && a.cols == b.cols
        && a.dtype == b.dtype
        && a.endian == b.endian
        && a.column_major == b.column_major
        && a.major_stride_bits == b.major_stride_bits
        && a.minor_stride_bits == b.minor_stride_bits
        && a.bit_mask == b.bit_mask
        && axes_compatible(a.x_axis.as_ref(), b.x_axis.as_ref())
        && axes_compatible(a.y_axis.as_ref(), b.y_axis.as_ref())
}

fn scaling_conflicts_between_authoritative(a: &MapDef, b: &MapDef) -> bool {
    let eq1 = a.scaling.equation.trim();
    let eq2 = b.scaling.equation.trim();
    let u1 = a.scaling.unit.trim();
    let u2 = b.scaling.unit.trim();
    let eq_diff = !eq1.is_empty() && !eq2.is_empty() && eq1 != eq2;
    let unit_diff = !u1.is_empty() && !u2.is_empty() && u1 != u2;
    eq_diff || unit_diff
}

fn merge_compatible_map(
    target: &mut MapDef,
    incoming: &MapDef,
    meta: &ImportSourceMeta,
    canonical_key: String,
) {
    let target_auth = target
        .source_records
        .iter()
        .filter(|r| r.is_active)
        .any(is_source_record_authoritative)
        || !matches!(
            target.origin.as_deref(),
            Some("blind_v3") | Some("blind_draft") | Some("blind_scan")
        );

    let incoming_wins = !target_auth && meta.authoritative;

    if target.x_axis.is_none() && incoming.x_axis.is_some() {
        target.x_axis = incoming.x_axis.clone();
    }
    if target.y_axis.is_none() && incoming.y_axis.is_some() {
        target.y_axis = incoming.y_axis.clone();
    }

    if incoming_wins {
        let saved_x_axis = target.x_axis.take();
        let saved_y_axis = target.y_axis.take();
        let saved_sources = std::mem::take(&mut target.source_records);
        let saved_conflicts = std::mem::take(&mut target.conflict_records);
        let saved_stamp = target.verification_stamp.take();
        *target = incoming.clone();
        if target.x_axis.is_none() {
            target.x_axis = saved_x_axis;
        }
        if target.y_axis.is_none() {
            target.y_axis = saved_y_axis;
        }
        target.canonical_key = Some(canonical_key);
        target.source_records = saved_sources;
        for rec in &mut target.source_records {
            rec.is_active = false;
        }
        target.conflict_records = saved_conflicts;
        target.verification_stamp = saved_stamp;
        target.origin = incoming
            .origin
            .clone()
            .or_else(|| Some("definition".to_string()));
    } else if target.canonical_key.is_none() {
        target.canonical_key = Some(canonical_key);
    }

    if target.source_records.iter().any(|r| r.source_id == meta.source_id) {
        for rec in &mut target.source_records {
            if rec.source_id == meta.source_id {
                let mut next_rec = build_source_record(incoming, meta, incoming_wins || rec.is_active);
                if next_rec.source_sha256.is_none() && rec.source_sha256.is_some() {
                    next_rec.source_sha256 = rec.source_sha256.clone();
                }
                *rec = next_rec;
            }
        }
    } else {
        target
            .source_records
            .push(build_source_record(incoming, meta, incoming_wins));
    }
    target
        .source_records
        .sort_by(|a, b| a.source_id.cmp(&b.source_id));

    if incoming_wins {
        if let Some(ref mut stamp) = target.verification_stamp {
            push_stamp_history(stamp);
            stamp.stale = true;
            stamp.status = "stale".to_string();
            if !stamp
                .stale_reasons
                .iter()
                .any(|r| r == "active_source_superseded")
            {
                stamp
                    .stale_reasons
                    .push("active_source_superseded".to_string());
            }
        }
    }
}

fn is_non_definition_origin(map: &MapDef) -> bool {
    if let Some(origin) = map.origin.as_deref() {
        if matches!(
            origin,
            "blind_scan" | "blind_v3" | "blind_draft" | "custom" | "zero_xdf" | "diff_inferred"
        ) {
            return true;
        }
        if origin == "definition" {
            return false;
        }
    }
    let id_lower = map.id.to_ascii_lowercase();
    let cat_lower = map.category.to_ascii_lowercase();
    id_lower.starts_with("blind_")
        || id_lower.starts_with("v3_tbl_")
        || id_lower.starts_with("v3_lim_")
        || id_lower.starts_with("v3_dtc_")
        || id_lower.starts_with("zero_tbl_")
        || id_lower.starts_with("cand_")
        || id_lower.starts_with("similar_")
        || id_lower.starts_with("migrated_")
        || id_lower.starts_with("map_hex_")
        || id_lower.starts_with("map_custom_")
        || id_lower.starts_with("diff_")
        || cat_lower.starts_with("auto-detected")
        || cat_lower == "similar maps"
        || cat_lower == "migrated maps"
        || cat_lower == "custom tables"
        || cat_lower == "discovered"
        || cat_lower == "diff regions"
        || cat_lower == "diff inferred"
}

fn ensure_unique_map_id(candidate: &str, used_ids: &mut HashSet<String>, source_id: &str) -> String {
    if !used_ids.contains(candidate) {
        used_ids.insert(candidate.to_string());
        return candidate.to_string();
    }
    let short_src: String = source_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(12)
        .collect();
    let base = format!("{candidate}__{short_src}");
    if !used_ids.contains(&base) {
        used_ids.insert(base.clone());
        return base;
    }
    let mut idx = 2usize;
    loop {
        let next = format!("{base}_{idx}");
        if !used_ids.contains(&next) {
            used_ids.insert(next.clone());
            return next;
        }
        idx += 1;
    }
}

/// Reconciles `incoming` maps into `existing` workspace maps safely without silent overwrites.
pub fn reconcile_workspace_maps(
    mut existing: Vec<MapDef>,
    incoming: Vec<MapDef>,
    source: &ImportSourceMeta,
    rom: Option<&[u8]>,
    base_address: usize,
    mode: ReconcileMode,
) -> WorkspaceReconcileOutcome {
    let mut merged_count = 0usize;
    let mut added_count = 0usize;
    let mut conflict_count = 0usize;
    let mut idempotent_count = 0usize;
    let mut removed_stale_count = 0usize;

    match mode {
        ReconcileMode::ReplaceAll => {
            let mut out = Vec::with_capacity(incoming.len());
            let mut used_ids = HashSet::new();
            for mut m in incoming {
                m.canonical_key = Some(compute_workspace_canonical_key(&m, rom, base_address));
                m.id = ensure_unique_map_id(&m.id, &mut used_ids, &source.source_id);
                if m.source_records.is_empty() {
                    m.source_records.push(build_source_record(&m, source, true));
                }
                added_count += 1;
                out.push(m);
            }
            return WorkspaceReconcileOutcome {
                maps: out,
                merged_count,
                added_count,
                conflict_count,
                idempotent_count,
                removed_stale_count,
            };
        }
        ReconcileMode::ReplaceDefinitionOrigin => {
            let before = existing.len();
            existing.retain(is_non_definition_origin);
            removed_stale_count += before.saturating_sub(existing.len());
        }
        ReconcileMode::Merge | ReconcileMode::MergeIncremental => {}
    }

    for m in &mut existing {
        if m.canonical_key.is_none() {
            m.canonical_key = Some(compute_workspace_canonical_key(m, rom, base_address));
        }
        ensure_default_source_record(m);
    }

    if !matches!(mode, ReconcileMode::MergeIncremental) {
        // Handle re-import of same source_id (exact idempotency vs modified content refresh).
        let matching_shas: Vec<Option<String>> = existing
            .iter()
            .flat_map(|m| m.source_records.iter())
            .filter(|r| r.source_id == source.source_id)
            .map(|r| r.source_sha256.clone())
            .collect();

        if !matching_shas.is_empty() {
            let same_hash = source.source_sha256.is_some()
                && matching_shas
                    .iter()
                    .all(|s| s.as_ref() == source.source_sha256.as_ref());
            if same_hash {
                idempotent_count = incoming.len();
                conflict_count = existing
                    .iter()
                    .filter(|m| m.conflict_records.iter().any(|c| !c.resolved))
                    .count();
                return WorkspaceReconcileOutcome {
                    maps: existing,
                    merged_count,
                    added_count,
                    conflict_count,
                    idempotent_count,
                    removed_stale_count,
                };
            }
            // Modified re-import of this source: remove exclusive stale maps and strip old source records.
            let mut retained = Vec::with_capacity(existing.len());
            let mut removed_ids = HashSet::new();
            for mut m in existing {
                let had_source = m.source_records.iter().any(|r| r.source_id == source.source_id);
                if had_source {
                    m.source_records.retain(|r| r.source_id != source.source_id);
                    if m.source_records.is_empty() {
                        removed_stale_count += 1;
                        removed_ids.insert(m.id.clone());
                        continue;
                    }
                    if !m.source_records.iter().any(|r| r.is_active) {
                        if let Some(best) = m.source_records.first_mut() {
                            best.is_active = true;
                        }
                    }
                    if let Some(ref mut stamp) = m.verification_stamp {
                        push_stamp_history(stamp);
                        stamp.stale = true;
                        stamp.status = "stale".to_string();
                    }
                }
                retained.push(m);
            }
            if !removed_ids.is_empty() {
                for m in &mut retained {
                    m.conflict_records
                        .retain(|c| !removed_ids.contains(&c.other_map_id));
                }
            }
            existing = retained;
        }
    }

    let mut used_ids: HashSet<String> = existing.iter().map(|m| m.id.clone()).collect();

    for mut inc in incoming {
        let ckey = compute_workspace_canonical_key(&inc, rom, base_address);
        let inc_span = table_byte_span(&inc);

        let mut compatible_idx: Option<usize> = None;
        let mut conflict_indices: Vec<(usize, &'static str, Vec<MapFieldDiff>)> = Vec::new();

        for (idx, ex) in existing.iter().enumerate() {
            let exact_layout = maps_structurally_identical_and_compatible(ex, &inc);
            let ex_auth = ex
                .source_records
                .iter()
                .filter(|r| r.is_active)
                .any(is_source_record_authoritative)
                || !matches!(
                    ex.origin.as_deref(),
                    Some("blind_v3") | Some("blind_draft") | Some("blind_scan")
                );

            if exact_layout {
                if ex_auth && source.authoritative && scaling_conflicts_between_authoritative(ex, &inc) {
                    let diffs = compute_field_diffs(ex, &inc);
                    conflict_indices.push((idx, "SameMapConflictingScaling", diffs));
                } else if compatible_idx.is_none() {
                    compatible_idx = Some(idx);
                }
                continue;
            }

            if ex.kind == inc.kind && ex.address == inc.address && (ex.rows == inc.rows && ex.cols == inc.cols) {
                let diffs = compute_field_diffs(ex, &inc);
                let kind = if axes_explicitly_conflict(ex.x_axis.as_ref(), inc.x_axis.as_ref())
                    || axes_explicitly_conflict(ex.y_axis.as_ref(), inc.y_axis.as_ref())
                {
                    "SameAddressConflictingAxis"
                } else {
                    "SameAddressDifferentLayout"
                };
                conflict_indices.push((idx, kind, diffs));
                continue;
            }

            let ex_span = table_byte_span(ex);
            if ex.kind == inc.kind && inc_span.1 > inc_span.0 && ex_span.1 > ex_span.0 && range_overlaps(ex_span, inc_span)
            {
                let overlap_len = ex_span.1.min(inc_span.1).saturating_sub(ex_span.0.max(inc_span.0));
                let min_len = (ex_span.1 - ex_span.0).min(inc_span.1 - inc_span.0).max(1);
                // Partial overlaps or same-name structural conflicts are retained separately with explicit metadata.
                let diffs = compute_field_diffs(ex, &inc);
                if overlap_len * 2 >= min_len || normalize_map_name_stem(&ex.name) == normalize_map_name_stem(&inc.name)
                {
                    conflict_indices.push((idx, "OverlappingCandidate", diffs));
                }
            }
        }

        if let Some(m_idx) = compatible_idx {
            merge_compatible_map(&mut existing[m_idx], &inc, source, ckey);
            merged_count += 1;
            continue;
        }

        inc.canonical_key = Some(ckey);
        inc.id = ensure_unique_map_id(&inc.id, &mut used_ids, &source.source_id);
        if inc.source_records.is_empty() {
            inc.source_records.push(build_source_record(&inc, source, true));
        }

        for (c_idx, rel_kind, diffs) in conflict_indices {
            if diffs.is_empty() {
                continue;
            }
            let ex_id = existing[c_idx].id.clone();
            let ex_src = existing[c_idx]
                .source_records
                .iter()
                .find(|r| r.is_active)
                .or_else(|| existing[c_idx].source_records.first())
                .cloned();
            let (ex_sid, ex_sname, ex_sfmt) = ex_src
                .map(|r| (r.source_id, r.source_name, r.source_format))
                .unwrap_or_else(|| {
                    (
                        "existing".to_string(),
                        "Existing Source".to_string(),
                        "definition".to_string(),
                    )
                });

            let cid = format!("conf_{}_{}", existing[c_idx].id, inc.id);
            let reason = format!(
                "{rel_kind}: {} field(s) differ between '{}' and '{}'",
                diffs.len(),
                ex_sname,
                source.source_name
            );
            let mut reverse_diffs = Vec::with_capacity(diffs.len());
            for d in &diffs {
                reverse_diffs.push(MapFieldDiff {
                    field: d.field.clone(),
                    active_value: d.other_value.clone(),
                    other_value: d.active_value.clone(),
                });
            }
            if !existing[c_idx]
                .conflict_records
                .iter()
                .any(|c| c.other_map_id == inc.id)
            {
                existing[c_idx].conflict_records.push(MapConflictRecord {
                    conflict_id: cid.clone(),
                    other_map_id: inc.id.clone(),
                    other_source_id: source.source_id.clone(),
                    other_source_name: source.source_name.clone(),
                    other_source_format: source.source_format.clone(),
                    relationship_kind: rel_kind.to_string(),
                    field_diffs: diffs,
                    reason: reason.clone(),
                    resolved: false,
                    resolved_source_id: None,
                });
            }
            inc.conflict_records.push(MapConflictRecord {
                conflict_id: cid,
                other_map_id: ex_id,
                other_source_id: ex_sid,
                other_source_name: ex_sname,
                other_source_format: ex_sfmt,
                relationship_kind: rel_kind.to_string(),
                field_diffs: reverse_diffs,
                reason,
                resolved: false,
                resolved_source_id: None,
            });
            conflict_count += 1;
        }

        existing.push(inc);
        added_count += 1;
    }

    // Order deterministically by (address, rows, cols, id) across equivalent import orders?
    // Preserve user/definition priority while keeping exact-match items deterministic.
    let active_conflicts = existing
        .iter()
        .filter(|m| m.conflict_records.iter().any(|c| !c.resolved))
        .count();

    WorkspaceReconcileOutcome {
        maps: existing,
        merged_count,
        added_count,
        conflict_count: conflict_count.max(active_conflicts),
        idempotent_count,
        removed_stale_count,
    }
}

/// Explicitly resolves a recorded multi-source conflict without losing traceability.
pub fn resolve_map_conflict(
    maps: &mut Vec<MapDef>,
    target_map_id: &str,
    chosen_source_id: &str,
    keep_alternate: bool,
    rom: Option<&[u8]>,
    base_address: usize,
    rom_revision: u64,
    maps_revision: u64,
) -> Result<MapDef, String> {
    let target_idx = maps
        .iter()
        .position(|m| m.id == target_map_id)
        .ok_or_else(|| format!("Map '{target_map_id}' not found"))?;

    let mut chosen_from_other: Option<(usize, MapDef)> = None;
    if !maps[target_idx]
        .source_records
        .iter()
        .any(|r| r.source_id == chosen_source_id)
    {
        let related_ids: Vec<String> = maps[target_idx]
            .conflict_records
            .iter()
            .map(|c| c.other_map_id.clone())
            .collect();
        for (idx, cand) in maps.iter().enumerate() {
            if related_ids.contains(&cand.id)
                && cand
                    .source_records
                    .iter()
                    .any(|r| r.source_id == chosen_source_id)
            {
                chosen_from_other = Some((idx, cand.clone()));
                break;
            }
        }
    }

    if let Some((other_idx, chosen_map)) = chosen_from_other {
        let old_target = maps[target_idx].clone();
        let mut combined_sources = old_target.source_records.clone();
        for rec in &mut combined_sources {
            rec.is_active = false;
        }
        for mut rec in chosen_map.source_records.clone() {
            rec.is_active = rec.source_id == chosen_source_id;
            if let Some(existing_rec) = combined_sources
                .iter_mut()
                .find(|r| r.source_id == rec.source_id)
            {
                *existing_rec = rec;
            } else {
                combined_sources.push(rec);
            }
        }
        let mut updated = chosen_map.clone();
        updated.id = old_target.id.clone();
        updated.source_records = combined_sources;
        updated.conflict_records = old_target
            .conflict_records
            .iter()
            .cloned()
            .map(|mut c| {
                if c.other_map_id == chosen_map.id {
                    c.resolved = true;
                    c.resolved_source_id = Some(chosen_source_id.to_string());
                }
                c
            })
            .collect();
        updated.canonical_key = Some(compute_workspace_canonical_key(&updated, rom, base_address));
        updated.verification_stamp = old_target.verification_stamp.clone();
        apply_field_edit_invalidation(&old_target, &mut updated, rom_revision, maps_revision);
        maps[target_idx] = updated.clone();

        if !keep_alternate {
            maps.remove(other_idx);
        } else {
            for c in &mut maps[other_idx].conflict_records {
                if c.other_map_id == old_target.id {
                    c.resolved = true;
                    c.resolved_source_id = Some(chosen_source_id.to_string());
                }
            }
        }
        return Ok(updated);
    }

    for r in &mut maps[target_idx].source_records {
        r.is_active = r.source_id == chosen_source_id;
    }
    let other_ids: Vec<String> = maps[target_idx]
        .conflict_records
        .iter()
        .map(|c| c.other_map_id.clone())
        .collect();
    for c in &mut maps[target_idx].conflict_records {
        c.resolved = true;
        c.resolved_source_id = Some(chosen_source_id.to_string());
    }
    let result = maps[target_idx].clone();
    if !keep_alternate && !other_ids.is_empty() {
        let mut alt_sources = Vec::new();
        for m in maps.iter() {
            if other_ids.contains(&m.id) && m.id != target_map_id {
                for mut r in m.source_records.clone() {
                    r.is_active = false;
                    alt_sources.push(r);
                }
            }
        }
        maps.retain(|m| m.id == target_map_id || !other_ids.contains(&m.id));
        if let Some(t) = maps.iter_mut().find(|m| m.id == target_map_id) {
            for r in alt_sources {
                if !t.source_records.iter().any(|x| x.source_id == r.source_id) {
                    t.source_records.push(r);
                }
            }
            return Ok(t.clone());
        }
    }
    Ok(result)
}
