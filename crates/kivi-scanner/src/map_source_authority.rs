//! Source-provenance classification and authority ranking for workspace `MapDef` items.
//!
//! Split out of `workspace_reconcile.rs` (line-budget) — these helpers decide which
//! import source wins when a map already exists, so they sit next to the merge logic
//! rather than inside it.

use kivi_defs::model::{AxisDef, AxisProvenance, MapDef, MapSourceRecord};

use super::{axis_summary, ImportSourceMeta};

pub(crate) fn infer_fallback_source_from_map(map: &MapDef) -> (String, String, String, bool) {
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
            "blind_draft".to_string(),
            false,
        ),
        Some("blind_scan") => (
            "blind_scan".to_string(),
            "Blind Scan".to_string(),
            "blind_v2".to_string(),
            false,
        ),
        Some("zero_xdf") => (
            "zero_xdf".to_string(),
            "Zero-XDF Scan".to_string(),
            "zero_xdf".to_string(),
            false,
        ),
        Some("diff_inferred") => (
            "diff_inferred".to_string(),
            "Diff Inferred".to_string(),
            "diff_inferred".to_string(),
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

pub(crate) fn build_source_record(map: &MapDef, meta: &ImportSourceMeta, is_active: bool) -> MapSourceRecord {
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

pub(crate) fn ensure_default_source_record(map: &mut MapDef) {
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

pub(crate) fn is_source_record_authoritative(rec: &MapSourceRecord) -> bool {
    !matches!(
        rec.source_format.as_str(),
        "blind_v3" | "blind_v2" | "blind_scan" | "blind_draft" | "zero_xdf" | "diff_inferred"
    )
}

pub(crate) fn is_map_authoritative(map: &MapDef) -> bool {
    let active: Vec<&MapSourceRecord> =
        map.source_records.iter().filter(|r| r.is_active).collect();
    if !active.is_empty() {
        return active.into_iter().any(|r| {
            if r.source_format == "kivi_json" {
                map.origin.as_deref() != Some("blind_draft")
            } else {
                is_source_record_authoritative(r)
            }
        });
    }
    !matches!(
        map.origin.as_deref(),
        Some("blind_v3")
            | Some("blind_draft")
            | Some("blind_scan")
            | Some("zero_xdf")
            | Some("diff_inferred")
    )
}

pub(crate) fn should_upgrade_axis(existing: Option<&AxisDef>, incoming: Option<&AxisDef>) -> bool {
    let Some(inc) = incoming else {
        return false;
    };
    let inc_p = inc.effective_provenance();
    match existing {
        None => true,
        Some(ex) => {
            let ex_p = ex.effective_provenance();
            matches!(
                ex_p,
                AxisProvenance::Missing | AxisProvenance::Virtual | AxisProvenance::Inferred
            ) && matches!(inc_p, AxisProvenance::RomBacked | AxisProvenance::Fixed)
        }
    }
}
