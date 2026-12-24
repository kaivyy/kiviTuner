//! Binary difference adapter reusing `kivi_diff::engine` and `kivi_diff::address`.

use kivi_defs::model::{checked_cell_byte_offset, MapDef};
use kivi_diff::{
    compare_binaries, diff_with_address_check, AddressCompatibility, DiffKind, DiffRegion,
    DEFAULT_MAX_GAP,
};

use crate::document::DocumentSession;
use crate::fixture::DiffCluster;

/// Compares two ROM slices using `kivi_diff::diff_with_address_check` so incompatible
/// or unverifiable base addresses are rejected explicitly rather than silently misaligned.
pub fn compute_domain_diff(
    base: &[u8],
    target: &[u8],
    base_addr: Option<u32>,
    target_addr: Option<u32>,
    max_gap: usize,
) -> Result<(Vec<DiffRegion>, AddressCompatibility), String> {
    let gated = diff_with_address_check(base, base_addr, target, target_addr, max_gap)
        .map_err(|e| e.to_string())?;
    Ok((gated.regions, gated.compatibility))
}

fn kind_label(kind: &DiffKind) -> &'static str {
    match kind {
        DiffKind::Table2D { .. } => "Table 2D",
        DiffKind::Axis1D { .. } => "Axis 1D",
        DiffKind::Scalar => "Scalar",
        DiffKind::ChecksumOrRawBlock => "Raw/Checksum",
    }
}

/// Converts `kivi_diff::DiffRegion` values into UI `DiffCluster` rows enriched with matching `MapDef` names.
pub fn regions_to_diff_clusters(
    base: &[u8],
    target: &[u8],
    regions: &[DiffRegion],
    defs: &[MapDef],
) -> Vec<DiffCluster> {
    regions
        .iter()
        .map(|r| {
            let label = defs
                .iter()
                .find(|d| {
                    let span = d
                        .rows
                        .saturating_mul(d.cols)
                        .saturating_mul(d.dtype.byte_size());
                    let d_end = d.address.saturating_add(span);
                    r.start_addr < d_end && r.end_addr > d.address
                })
                .map(|d| d.name.clone())
                .unwrap_or_else(|| match r.classification {
                    DiffKind::Table2D {
                        suggested_rows,
                        suggested_cols,
                    } => format!("Region {}x{}", suggested_rows, suggested_cols),
                    DiffKind::Axis1D { length } => format!("Axis ({length})"),
                    DiffKind::Scalar => "Scalar".to_owned(),
                    DiffKind::ChecksumOrRawBlock => "Raw block".to_owned(),
                });
            let first_old = base.get(r.start_addr).copied().unwrap_or(0);
            let first_new = target.get(r.start_addr).copied().unwrap_or(0);
            DiffCluster {
                start: r.start_addr,
                end: r.end_addr,
                changed_bytes: r.changed_byte_count,
                max_delta: r.max_abs_delta.round() as i32,
                mean_delta: r.mean_delta,
                label,
                kind: kind_label(&r.classification),
                first_old,
                first_new,
            }
        })
        .collect()
}

/// Cell-level slice comparing an active `DocumentSession` map against a second ROM buffer.
#[derive(Clone, Debug)]
pub struct MultiRomMatrixDiff {
    pub map_name: String,
    pub target_name: String,
    pub total_changed_bytes: usize,
    pub total_regions: usize,
    pub rows: Vec<Vec<(f64, f64, bool)>>,
    pub col_headers: Vec<String>,
    pub row_headers: Vec<String>,
    pub target_crc32: u32,
}

/// Computes a safe bounded 6x8 matrix delta preview plus full-ROM `kivi-diff` counts.
pub fn compare_sessions_for_multi_rom(
    base: &DocumentSession,
    target_bytes: &[u8],
    target_name: &str,
    map_idx: usize,
) -> MultiRomMatrixDiff {
    let base_bytes = base.shadow().as_slice();
    let regions = compare_binaries(base_bytes, target_bytes, DEFAULT_MAX_GAP);
    let total_changed_bytes: usize = regions.iter().map(|r| r.changed_byte_count).sum();
    let total_regions = regions.len();
    let target_crc32 = kivi_checksum::compute_crc32(target_bytes);

    let Some(def) = base.defs.get(map_idx) else {
        return MultiRomMatrixDiff {
            map_name: "Unmapped ROM".to_owned(),
            target_name: target_name.to_owned(),
            total_changed_bytes,
            total_regions,
            rows: Vec::new(),
            col_headers: Vec::new(),
            row_headers: Vec::new(),
            target_crc32,
        };
    };

    let vis_rows = def.rows.clamp(1, 6);
    let vis_cols = def.cols.clamp(1, 8);
    let elem_sz = def.dtype.byte_size();
    let mut rows = Vec::with_capacity(vis_rows);
    let mut row_headers = Vec::with_capacity(vis_rows);
    let mut col_headers = Vec::with_capacity(vis_cols);
    for c in 0..vis_cols {
        col_headers.push(
            def.x_axis
                .as_ref()
                .and_then(|a| a.values.get(c))
                .map(|v| format!("{v:.0}"))
                .unwrap_or_else(|| format!("C{c}")),
        );
    }

    for r in 0..vis_rows {
        row_headers.push(
            def.y_axis
                .as_ref()
                .and_then(|a| a.values.get(r))
                .map(|v| format!("{v:.0}"))
                .unwrap_or_else(|| format!("R{r}")),
        );
        let mut cells = Vec::with_capacity(vis_cols);
        for c in 0..vis_cols {
            let off_opt = checked_cell_byte_offset(def, r, c, base_bytes.len())
                .ok()
                .filter(|&off| off.saturating_add(elem_sz) <= target_bytes.len());
            if let Some(off) = off_opt {
                let raw_base = base
                    .shadow()
                    .read_value(off, def.dtype, def.endian)
                    .unwrap_or(0.0);
                let target_map = kivi_core::memory_map::MemoryMap::new(
                    target_bytes[off..off + elem_sz].to_vec(),
                );
                let raw_target = target_map
                    .read_value(0, def.dtype, def.endian)
                    .unwrap_or(0.0);
                let eng_b = kivi_defs::expr::evaluate_scaling(&def.scaling.equation, raw_base)
                    .unwrap_or(raw_base);
                let eng_t = kivi_defs::expr::evaluate_scaling(&def.scaling.equation, raw_target)
                    .unwrap_or(raw_target);
                let changed = base_bytes[off..off + elem_sz] != target_bytes[off..off + elem_sz];
                cells.push((eng_t, eng_t - eng_b, changed));
            } else {
                cells.push((0.0, 0.0, false));
            }
        }
        rows.push(cells);
    }

    MultiRomMatrixDiff {
        map_name: def.name.clone(),
        target_name: target_name.to_owned(),
        total_changed_bytes,
        total_regions,
        rows,
        col_headers,
        row_headers,
        target_crc32,
    }
}
