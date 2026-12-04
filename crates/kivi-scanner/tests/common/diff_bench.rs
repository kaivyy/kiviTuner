#![allow(dead_code)]
//! Deterministic 15-dimension & 5-tier differential evaluation engine for
//! Phase 0 regression gating and cross-parser verification.

use kivi_core::types::DType;
use kivi_core::xdf_primitives::decode_rom_raw_scalar;
use kivi_defs::expr::{evaluate_scaling, extract_raw_matrix_from_bytes};
use kivi_defs::model::{
    axis_element_byte_offset, cell_byte_offset, AxisDef, AxisProvenance, Definitions, MapDef,
};
use kivi_defs::xdf::{definitions_to_workspace_maps, hydrate_maps_axes_from_rom};
use kivi_scanner::blind_v3::BlindAutoCoreReport;
use kivi_scanner::xdf_export::blind_v3_to_definitions;
use sha2::{Digest, Sha256};

/// Ground-truth reliability classification for a BIN + definition pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairVerdict {
    ConfirmedMatch,
    ProbableMatch,
    Unverified,
    Mismatch,
}

/// Immutable provenance metadata attached to a benchmark dataset pair.
#[derive(Debug, Clone)]
pub struct PairProvenance {
    pub ecu_label: String,
    pub ecu_family: String,
    pub bin_size_bytes: usize,
    pub bin_sha256_hex: String,
    pub def_format: String,
    pub def_sha256_hex: String,
    pub verdict: PairVerdict,
    pub evidence: String,
}

/// Exact coordinate and byte-offset of the first mismatched Z cell.
#[derive(Debug, Clone)]
pub struct CellMismatch {
    pub row: usize,
    pub col: usize,
    pub linear_index: usize,
    pub expected_byte_offset: usize,
    pub actual_byte_offset: usize,
    pub expected_raw: f64,
    pub actual_raw: f64,
    pub expected_eng: f64,
    pub actual_eng: f64,
}

/// Exact index and byte-offset of the first mismatched axis breakpoint.
#[derive(Debug, Clone)]
pub struct AxisMismatch {
    pub axis: &'static str,
    pub index: usize,
    pub expected_byte_offset: usize,
    pub actual_byte_offset: usize,
    pub expected_raw: f64,
    pub actual_raw: f64,
    pub expected_eng: f64,
    pub actual_eng: f64,
}

/// Per-map failure breakdown recording failing dimensions and exact offsets.
#[derive(Debug, Clone)]
pub struct MapDiffDetail {
    pub gt_name: String,
    pub gt_address: usize,
    pub cand_name: String,
    pub cand_address: usize,
    pub failing_dimensions: Vec<&'static str>,
    pub first_z_mismatch: Option<CellMismatch>,
    pub first_x_mismatch: Option<AxisMismatch>,
    pub first_y_mismatch: Option<AxisMismatch>,
}

/// Aggregated 15-dimension & 5-tier differential report.
#[derive(Debug, Default, Clone)]
pub struct DiffMetrics {
    pub gt_total_nonflat: usize,
    pub gt_2d: usize,
    pub gt_1d: usize,
    pub candidate_total: usize,
    pub matched_exact_z: usize,
    pub matched_overlap_z: usize,
    pub unmatched_candidates: usize,

    // 15 explicit comparison dimensions across matched pairs:
    pub eq_z_addr: usize,          // 1. Z-data address
    pub eq_x_addr: usize,          // 2. X-axis address
    pub eq_y_addr: usize,          // 3. Y-axis address
    pub eq_rows: usize,            // 4. Rows
    pub eq_cols: usize,            // 5. Columns
    pub eq_dims: usize,            //    Rows && Columns
    pub swapped_dims: usize,       //    Rows <-> Cols inverted
    pub eq_width: usize,           // 6. Element width (bits/bytes)
    pub eq_type_signedness: usize, // 7. Element type (float vs int) and signedness
    pub eq_byte_order: usize,      // 8. Byte order
    pub eq_col_major: usize,       // 9. Data layout (row-major vs column-major)
    pub eq_stride: usize,          // 10. Major/minor stride
    pub eq_raw_z_all: usize,       // 11. Raw Z cell values
    pub eq_raw_x_vals: usize,      // 12. Raw X-axis values
    pub eq_raw_y_vals: usize,      // 13. Raw Y-axis values
    pub eq_conv_and_eng: usize,    // 14. Conversion formula + engineering-unit Z/X/Y values
    pub eq_semantic: usize,        // 15. Semantic classification

    pub total_z_cells_compared: usize,
    pub mismatched_z_cells: usize,

    // 5 independent agreement tiers:
    pub tier_structural: usize,
    pub tier_raw_byte: usize,
    pub tier_decoded_val: usize,
    pub tier_eng_unit: usize,
    pub tier_semantic: usize,

    pub mismatches: Vec<MapDiffDetail>,
}

/// Minimum expected floor per metric for deterministic CI/local regression checks.
#[derive(Debug, Default, Clone, Copy)]
pub struct RegressionThresholds {
    pub min_matched_exact_z: usize,
    pub min_z_addr: usize,
    pub min_x_addr: usize,
    pub min_y_addr: usize,
    pub min_dims: usize,
    pub max_swapped_dims: usize,
    pub min_width: usize,
    pub min_type_signedness: usize,
    pub min_byte_order: usize,
    pub min_col_major: usize,
    pub min_stride: usize,
    pub min_raw_z_all: usize,
    pub min_raw_x_vals: usize,
    pub min_raw_y_vals: usize,
    pub min_conv_and_eng: usize,
    pub min_tier_structural: usize,
    pub min_tier_raw_byte: usize,
    pub min_tier_decoded_val: usize,
    pub min_tier_eng_unit: usize,
    pub min_tier_semantic: usize,
}

struct CandidateView<'a> {
    map: &'a MapDef,
    z_matrix_override: Option<&'a [Vec<f64>]>,
    z_eq_override: Option<&'a str>,
    x_raw_override: Option<&'a [f64]>,
    x_eng_override: Option<&'a [f64]>,
    y_raw_override: Option<&'a [f64]>,
    y_eng_override: Option<&'a [f64]>,
    semantic_text: String,
}

/// Computes lowercase hex SHA-256 digest for deterministic dataset provenance.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Builds a [`PairProvenance`] record by verifying firmware ASCII identifiers and
/// non-flat map hydration validity rather than trusting ECU family names alone.
pub fn verify_pair_provenance(
    ecu_label: &str,
    ecu_family: &str,
    rom: &[u8],
    def_format: &str,
    def_bytes: &[u8],
    defs: &Definitions,
    required_rom_tokens: &[&str],
) -> PairProvenance {
    let mut maps = definitions_to_workspace_maps(defs);
    hydrate_maps_axes_from_rom(&mut maps, rom);

    let in_bounds = maps
        .iter()
        .filter(|m| {
            let need = m.rows.max(1) * m.cols.max(1) * m.dtype.byte_size().max(1);
            m.address.saturating_add(need) <= rom.len()
        })
        .count();
    let nonflat = maps.iter().filter(|m| is_nonflat_gt(rom, m)).count();

    let token_hits = required_rom_tokens
        .iter()
        .filter(|tok| !tok.is_empty() && rom.windows(tok.len()).any(|w| w == tok.as_bytes()))
        .count();

    let (verdict, evidence) = if in_bounds == 0 || maps.is_empty() {
        (
            PairVerdict::Mismatch,
            format!(
                "0/{} definitions land in ROM bounds ({} B)",
                maps.len(),
                rom.len()
            ),
        )
    } else if !required_rom_tokens.is_empty() && token_hits < required_rom_tokens.len() {
        (
            PairVerdict::Mismatch,
            format!(
                "ROM missing firmware ID tokens ({token_hits}/{} matched); family name alone rejected",
                required_rom_tokens.len()
            ),
        )
    } else if nonflat == 0 {
        (
            PairVerdict::Unverified,
            format!("0/{in_bounds} in-bounds maps have non-flat variation"),
        )
    } else if required_rom_tokens.is_empty() && nonflat < 4 {
        (
            PairVerdict::Unverified,
            format!("Insufficient ground-truth coverage ({nonflat} non-flat maps, no explicit firmware token check)"),
        )
    } else if required_rom_tokens.is_empty() {
        (
            PairVerdict::ProbableMatch,
            format!("{nonflat}/{in_bounds} non-flat maps valid without explicit firmware token verification"),
        )
    } else {
        (
            PairVerdict::ConfirmedMatch,
            format!(
                "Verified {token_hits}/{} firmware ID tokens and {nonflat}/{} valid non-flat maps",
                required_rom_tokens.len(),
                maps.len()
            ),
        )
    };

    PairProvenance {
        ecu_label: ecu_label.to_string(),
        ecu_family: ecu_family.to_string(),
        bin_size_bytes: rom.len(),
        bin_sha256_hex: sha256_hex(rom),
        def_format: def_format.to_string(),
        def_sha256_hex: sha256_hex(def_bytes),
        verdict,
        evidence,
    }
}

pub fn evaluate_blind_v3_against_defs(
    provenance: &PairProvenance,
    rom: &[u8],
    gt_defs: &Definitions,
    report: &BlindAutoCoreReport,
) -> DiffMetrics {
    let blind_defs = blind_v3_to_definitions(
        &provenance.ecu_label,
        &report.tables,
        &report.limiters,
        &report.dtc_tables,
        &[],
    );
    let mut blind_ws_maps = definitions_to_workspace_maps(&blind_defs);
    hydrate_maps_axes_from_rom(&mut blind_ws_maps, rom);

    let mut views = Vec::with_capacity(report.tables.len());
    for (entry, map) in report.tables.iter().zip(blind_ws_maps.iter()) {
        let bt = &entry.table;
        let z_eq = entry
            .classification
            .as_ref()
            .filter(|c| (c.factor - 1.0).abs() > 1e-9 || c.offset.abs() > 1e-9)
            .map(|c| c.equation.as_str())
            .unwrap_or(bt.suggested_scaling.equation.as_str());
        let sem = entry
            .classification
            .as_ref()
            .map(|c| format!("{} {}", c.category, c.role_name))
            .unwrap_or_default();
        views.push(CandidateView {
            map,
            z_matrix_override: Some(&bt.matrix),
            z_eq_override: Some(z_eq),
            x_raw_override: bt.x_axis.as_ref().map(|a| a.values.as_slice()),
            x_eng_override: bt.x_axis.as_ref().map(|a| {
                if a.suggested_values.is_empty() {
                    a.values.as_slice()
                } else {
                    a.suggested_values.as_slice()
                }
            }),
            y_raw_override: bt.y_axis.as_ref().map(|a| a.values.as_slice()),
            y_eng_override: bt.y_axis.as_ref().map(|a| {
                if a.suggested_values.is_empty() {
                    a.values.as_slice()
                } else {
                    a.suggested_values.as_slice()
                }
            }),
            semantic_text: sem,
        });
    }
    evaluate_views_against_defs(rom, gt_defs, &views)
}

pub fn evaluate_defs_against_defs(
    rom: &[u8],
    gt_defs: &Definitions,
    cand_defs: &Definitions,
) -> DiffMetrics {
    let mut cand_maps = definitions_to_workspace_maps(cand_defs);
    hydrate_maps_axes_from_rom(&mut cand_maps, rom);
    let views: Vec<CandidateView<'_>> = cand_maps
        .iter()
        .map(|map| CandidateView {
            map,
            z_matrix_override: None,
            z_eq_override: None,
            x_raw_override: None,
            x_eng_override: None,
            y_raw_override: None,
            y_eng_override: None,
            semantic_text: format!("{} {}", map.category, map.name),
        })
        .collect();
    evaluate_views_against_defs(rom, gt_defs, &views)
}

fn evaluate_views_against_defs(
    rom: &[u8],
    gt_defs: &Definitions,
    views: &[CandidateView<'_>],
) -> DiffMetrics {
    let mut gt_maps = definitions_to_workspace_maps(gt_defs);
    hydrate_maps_axes_from_rom(&mut gt_maps, rom);

    let mut gt_nonflat: Vec<&MapDef> = gt_maps.iter().filter(|m| is_nonflat_gt(rom, m)).collect();
    gt_nonflat.sort_by(|a, b| a.address.cmp(&b.address).then(a.name.cmp(&b.name)));

    let mut metrics = DiffMetrics {
        gt_total_nonflat: gt_nonflat.len(),
        candidate_total: views.len(),
        ..Default::default()
    };
    let mut matched_flags = vec![false; views.len()];

    for gt in gt_nonflat {
        if gt.rows > 1 && gt.cols > 1 {
            metrics.gt_2d += 1;
        } else {
            metrics.gt_1d += 1;
        }
        let gt_span = gt.rows.max(1) * gt.cols.max(1) * gt.dtype.byte_size().max(1);
        let best_idx = views
            .iter()
            .enumerate()
            .find(|(_, v)| v.map.address == gt.address)
            .map(|(i, _)| i)
            .or_else(|| {
                views
                    .iter()
                    .enumerate()
                    .find(|(_, v)| {
                        let b_span =
                            v.map.rows.max(1) * v.map.cols.max(1) * v.map.dtype.byte_size().max(1);
                        spans_overlap_50(gt.address, gt_span, v.map.address, b_span)
                    })
                    .map(|(i, _)| i)
            });

        let Some(c_idx) = best_idx else { continue };
        matched_flags[c_idx] = true;
        compare_single_pair(rom, gt, &views[c_idx], &mut metrics);
    }

    metrics.unmatched_candidates = matched_flags.iter().filter(|m| !**m).count();
    metrics
}

fn compare_single_pair(rom: &[u8], gt: &MapDef, cand: &CandidateView<'_>, m: &mut DiffMetrics) {
    let cm = cand.map;
    let mut fail_dims: Vec<&'static str> = Vec::new();

    let z_addr_ok = cm.address == gt.address;
    if z_addr_ok {
        m.matched_exact_z += 1;
        m.eq_z_addr += 1;
    } else {
        m.matched_overlap_z += 1;
        fail_dims.push("1:z_address");
    }

    let gt_x = real_axis(&gt.x_axis);
    let gt_y = real_axis(&gt.y_axis);
    let cm_x = real_axis(&cm.x_axis);
    let cm_y = real_axis(&cm.y_axis);

    let x_addr_ok = match (gt_x, cm_x) {
        (Some(gx), Some(cx)) => gx.address == cx.address,
        (None, None) => true,
        _ => false,
    };
    let y_addr_ok = match (gt_y, cm_y) {
        (Some(gy), Some(cy)) => gy.address == cy.address,
        (None, None) => true,
        _ => false,
    };
    if x_addr_ok {
        m.eq_x_addr += 1;
    } else {
        fail_dims.push("2:x_axis_address");
    }
    if y_addr_ok {
        m.eq_y_addr += 1;
    } else {
        fail_dims.push("3:y_axis_address");
    }

    let rows_ok = cm.rows == gt.rows;
    let cols_ok = cm.cols == gt.cols;
    let dims_ok = rows_ok && cols_ok;
    let dims_swap = cm.rows != cm.cols && cm.rows == gt.cols && cm.cols == gt.rows;
    if rows_ok {
        m.eq_rows += 1;
    } else {
        fail_dims.push("4:rows");
    }
    if cols_ok {
        m.eq_cols += 1;
    } else {
        fail_dims.push("5:cols");
    }
    if dims_ok {
        m.eq_dims += 1;
    }
    if dims_swap {
        m.swapped_dims += 1;
    }

    let width_ok = cm.dtype.byte_size() == gt.dtype.byte_size();
    let type_sign_ok = dtype_is_signed(cm.dtype) == dtype_is_signed(gt.dtype)
        && dtype_is_float(cm.dtype) == dtype_is_float(gt.dtype);
    let endian_ok = cm.dtype.byte_size() <= 1 || cm.endian == gt.endian;
    let layout_ok = cm.column_major == gt.column_major;
    let stride_ok = cm.major_stride_bits == gt.major_stride_bits
        && cm.minor_stride_bits == gt.minor_stride_bits;

    if width_ok {
        m.eq_width += 1;
    } else {
        fail_dims.push("6:element_width");
    }
    if type_sign_ok {
        m.eq_type_signedness += 1;
    } else {
        fail_dims.push("7:element_type_signedness");
    }
    if endian_ok {
        m.eq_byte_order += 1;
    } else {
        fail_dims.push("8:byte_order");
    }
    if layout_ok {
        m.eq_col_major += 1;
    } else {
        fail_dims.push("9:data_layout");
    }
    if stride_ok {
        m.eq_stride += 1;
    } else {
        fail_dims.push("10:stride");
    }

    let gt_raw = extract_raw_matrix_from_bytes(rom, gt).unwrap_or_default();
    let cand_raw_owned: Vec<Vec<f64>>;
    let cand_raw: &[Vec<f64>] = if let Some(ov) = cand.z_matrix_override {
        ov
    } else {
        cand_raw_owned = extract_raw_matrix_from_bytes(rom, cm).unwrap_or_default();
        &cand_raw_owned
    };

    let cand_z_eq = cand.z_eq_override.unwrap_or(&cm.scaling.equation);
    let mut first_z_mismatch: Option<CellMismatch> = None;
    let mut bad_cells = 0usize;
    let mut z_all_ok = false;
    let mut z_eng_ok = false;

    if gt_raw.len() == gt.rows
        && gt_raw.first().is_some_and(|r| r.len() == gt.cols)
        && cand_raw.len() == gt.rows
        && cand_raw.first().is_some_and(|r| r.len() == gt.cols)
    {
        z_eng_ok = true;
        for r in 0..gt.rows {
            for c in 0..gt.cols {
                m.total_z_cells_compared += 1;
                let gr = gt_raw[r][c];
                let cr = cand_raw[r][c];
                let gp = evaluate_scaling(&gt.scaling.equation, gr).unwrap_or(gr);
                let cp = evaluate_scaling(cand_z_eq, cr).unwrap_or(cr);
                let raw_diff = (gr - cr).abs() > 1e-4;
                let eng_diff = (gp - cp).abs() > 0.02 * gp.abs().max(1.0);
                if raw_diff {
                    bad_cells += 1;
                }
                if eng_diff {
                    z_eng_ok = false;
                }
                if (raw_diff || eng_diff) && first_z_mismatch.is_none() {
                    first_z_mismatch = Some(CellMismatch {
                        row: r,
                        col: c,
                        linear_index: r * gt.cols + c,
                        expected_byte_offset: cell_byte_offset(gt, r, c, gt.dtype.byte_size())
                            .max(0) as usize,
                        actual_byte_offset: cell_byte_offset(cm, r, c, cm.dtype.byte_size()).max(0)
                            as usize,
                        expected_raw: gr,
                        actual_raw: cr,
                        expected_eng: gp,
                        actual_eng: cp,
                    });
                }
            }
        }
        m.mismatched_z_cells += bad_cells;
        z_all_ok = bad_cells == 0;
    } else {
        m.total_z_cells_compared += gt.rows.saturating_mul(gt.cols);
        m.mismatched_z_cells += gt.rows.saturating_mul(gt.cols);
        first_z_mismatch = Some(CellMismatch {
            row: 0,
            col: 0,
            linear_index: 0,
            expected_byte_offset: gt.address,
            actual_byte_offset: cm.address,
            expected_raw: gt_raw
                .first()
                .and_then(|r| r.first().copied())
                .unwrap_or(f64::NAN),
            actual_raw: cand_raw
                .first()
                .and_then(|r| r.first().copied())
                .unwrap_or(f64::NAN),
            expected_eng: f64::NAN,
            actual_eng: f64::NAN,
        });
    }
    if z_all_ok {
        m.eq_raw_z_all += 1;
    } else {
        fail_dims.push("11:raw_z_values");
    }

    let (x_raw_ok, first_x_mismatch, x_eng_ok) = compare_axis_side(
        "X",
        rom,
        gt_x,
        cm_x,
        cand.x_raw_override,
        cand.x_eng_override,
    );
    let (y_raw_ok, first_y_mismatch, y_eng_ok) = compare_axis_side(
        "Y",
        rom,
        gt_y,
        cm_y,
        cand.y_raw_override,
        cand.y_eng_override,
    );
    if x_raw_ok {
        m.eq_raw_x_vals += 1;
    } else {
        fail_dims.push("12:raw_x_values");
    }
    if y_raw_ok {
        m.eq_raw_y_vals += 1;
    } else {
        fail_dims.push("13:raw_y_values");
    }

    let (gf, go) = normalize_linear(&gt.scaling.equation);
    let (cf, co) = normalize_linear(cand_z_eq);
    let formula_ok = (gf - cf).abs() <= 1e-3 * gf.abs().max(1.0) && (go - co).abs() <= 1e-2;
    let conv_and_eng_ok = z_eng_ok && x_eng_ok && y_eng_ok && (formula_ok || z_eng_ok);
    if conv_and_eng_ok {
        m.eq_conv_and_eng += 1;
    } else {
        fail_dims.push("14:conversion_eng_units");
    }

    let gt_sem = semantic_bucket(&format!("{} {}", gt.category, gt.name));
    let cm_sem = semantic_bucket(&cand.semantic_text);
    let sem_ok = gt_sem == cm_sem;
    if sem_ok {
        m.eq_semantic += 1;
    } else if gt_sem != "other" {
        fail_dims.push("15:semantic");
    }

    let is_struct = z_addr_ok
        && x_addr_ok
        && y_addr_ok
        && dims_ok
        && width_ok
        && type_sign_ok
        && endian_ok
        && layout_ok
        && stride_ok;
    let is_raw = is_struct && z_all_ok && x_raw_ok && y_raw_ok;
    let is_dec = z_all_ok && x_raw_ok && y_raw_ok;
    let is_eng = z_eng_ok && x_eng_ok && y_eng_ok;

    if is_struct {
        m.tier_structural += 1;
    }
    if is_raw {
        m.tier_raw_byte += 1;
    }
    if is_dec {
        m.tier_decoded_val += 1;
    }
    if is_eng {
        m.tier_eng_unit += 1;
    }
    if sem_ok {
        m.tier_semantic += 1;
    }

    if !fail_dims.is_empty() {
        m.mismatches.push(MapDiffDetail {
            gt_name: gt.name.clone(),
            gt_address: gt.address,
            cand_name: cm.name.clone(),
            cand_address: cm.address,
            failing_dimensions: fail_dims,
            first_z_mismatch,
            first_x_mismatch,
            first_y_mismatch,
        });
    }
}

fn compare_axis_side(
    label: &'static str,
    rom: &[u8],
    gt_ax: Option<&AxisDef>,
    cm_ax: Option<&AxisDef>,
    raw_override: Option<&[f64]>,
    eng_override: Option<&[f64]>,
) -> (bool, Option<AxisMismatch>, bool) {
    match (gt_ax, cm_ax) {
        (None, None) => (true, None, true),
        (Some(gx), Some(cx)) => {
            let gt_raw = decode_axis_raw_values(rom, gx);
            let gt_eng = decode_axis_eng_values(rom, gx);
            let cm_raw = raw_override
                .map(|s| s.to_vec())
                .unwrap_or_else(|| decode_axis_raw_values(rom, cx));
            let cm_eng = eng_override
                .map(|s| s.to_vec())
                .unwrap_or_else(|| decode_axis_eng_values(rom, cx));

            let raw_mismatch =
                find_axis_mismatch(label, gx, cx, (&gt_raw, &cm_raw), (&gt_eng, &cm_eng), false);
            let eng_mismatch =
                find_axis_mismatch(label, gx, cx, (&gt_raw, &cm_raw), (&gt_eng, &cm_eng), true);
            (
                raw_mismatch.is_none(),
                raw_mismatch.or(eng_mismatch.clone()),
                eng_mismatch.is_none(),
            )
        }
        (Some(gx), None) => (
            false,
            Some(AxisMismatch {
                axis: label,
                index: 0,
                expected_byte_offset: gx.address,
                actual_byte_offset: 0,
                expected_raw: decode_axis_raw_values(rom, gx)
                    .first()
                    .copied()
                    .unwrap_or(f64::NAN),
                actual_raw: f64::NAN,
                expected_eng: decode_axis_eng_values(rom, gx)
                    .first()
                    .copied()
                    .unwrap_or(f64::NAN),
                actual_eng: f64::NAN,
            }),
            false,
        ),
        (None, Some(cx)) => (
            false,
            Some(AxisMismatch {
                axis: label,
                index: 0,
                expected_byte_offset: 0,
                actual_byte_offset: cx.address,
                expected_raw: f64::NAN,
                actual_raw: decode_axis_raw_values(rom, cx)
                    .first()
                    .copied()
                    .unwrap_or(f64::NAN),
                expected_eng: f64::NAN,
                actual_eng: decode_axis_eng_values(rom, cx)
                    .first()
                    .copied()
                    .unwrap_or(f64::NAN),
            }),
            false,
        ),
    }
}

fn find_axis_mismatch(
    axis: &'static str,
    gx: &AxisDef,
    cx: &AxisDef,
    raw_pair: (&[f64], &[f64]),
    eng_pair: (&[f64], &[f64]),
    check_eng: bool,
) -> Option<AxisMismatch> {
    let (gt_raw, cm_raw) = raw_pair;
    let (gt_eng, cm_eng) = eng_pair;
    let (a, b) = if check_eng {
        (gt_eng, cm_eng)
    } else {
        (gt_raw, cm_raw)
    };
    let (rel_tol, abs_tol): (f64, f64) = if check_eng { (0.02, 0.2) } else { (1e-6, 1e-4) };
    if a.is_empty() || a.len() != b.len() {
        return Some(AxisMismatch {
            axis,
            index: 0,
            expected_byte_offset: gx.address,
            actual_byte_offset: cx.address,
            expected_raw: gt_raw.first().copied().unwrap_or(f64::NAN),
            actual_raw: cm_raw.first().copied().unwrap_or(f64::NAN),
            expected_eng: gt_eng.first().copied().unwrap_or(f64::NAN),
            actual_eng: cm_eng.first().copied().unwrap_or(f64::NAN),
        });
    }
    for (idx, (&av, &bv)) in a.iter().zip(b.iter()).enumerate() {
        let tol = abs_tol.max(rel_tol * av.abs().max(bv.abs()));
        if (av - bv).abs() > tol {
            return Some(AxisMismatch {
                axis,
                index: idx,
                expected_byte_offset: axis_element_byte_offset(gx, idx),
                actual_byte_offset: axis_element_byte_offset(cx, idx),
                expected_raw: gt_raw.get(idx).copied().unwrap_or(f64::NAN),
                actual_raw: cm_raw.get(idx).copied().unwrap_or(f64::NAN),
                expected_eng: gt_eng.get(idx).copied().unwrap_or(f64::NAN),
                actual_eng: cm_eng.get(idx).copied().unwrap_or(f64::NAN),
            });
        }
    }
    None
}

impl DiffMetrics {
    /// Asserts that `provenance` is a confirmed match and every requested
    /// dimension/tier meets its regression floor, reporting exact ECU + dimension
    /// + mismatch address/cell diagnostics on failure.
    pub fn assert_confirmed_regression_gate(
        &self,
        prov: &PairProvenance,
        t: &RegressionThresholds,
    ) {
        assert_eq!(
            prov.verdict,
            PairVerdict::ConfirmedMatch,
            "Strict regression gate requires ConfirmedMatch provenance, got {:?} for '{}' ({})",
            prov.verdict,
            prov.ecu_label,
            prov.evidence
        );

        let mut failures: Vec<String> = Vec::new();
        let mut check_min = |dim: &str, actual: usize, expected: usize| {
            if actual < expected {
                failures.push(format!("{dim}: actual={actual} < min={expected}"));
            }
        };
        check_min(
            "matched_exact_z",
            self.matched_exact_z,
            t.min_matched_exact_z,
        );
        check_min("dim01_z_address", self.eq_z_addr, t.min_z_addr);
        check_min("dim02_x_address", self.eq_x_addr, t.min_x_addr);
        check_min("dim03_y_address", self.eq_y_addr, t.min_y_addr);
        check_min("dim04_05_dims", self.eq_dims, t.min_dims);
        check_min("dim06_element_width", self.eq_width, t.min_width);
        check_min(
            "dim07_type_signedness",
            self.eq_type_signedness,
            t.min_type_signedness,
        );
        check_min("dim08_byte_order", self.eq_byte_order, t.min_byte_order);
        check_min("dim09_col_major", self.eq_col_major, t.min_col_major);
        check_min("dim10_stride", self.eq_stride, t.min_stride);
        check_min("dim11_raw_z_all", self.eq_raw_z_all, t.min_raw_z_all);
        check_min("dim12_raw_x_vals", self.eq_raw_x_vals, t.min_raw_x_vals);
        check_min("dim13_raw_y_vals", self.eq_raw_y_vals, t.min_raw_y_vals);
        check_min(
            "dim14_conv_and_eng",
            self.eq_conv_and_eng,
            t.min_conv_and_eng,
        );
        check_min(
            "tier1_structural",
            self.tier_structural,
            t.min_tier_structural,
        );
        check_min("tier2_raw_byte", self.tier_raw_byte, t.min_tier_raw_byte);
        check_min(
            "tier3_decoded_val",
            self.tier_decoded_val,
            t.min_tier_decoded_val,
        );
        check_min("tier4_eng_unit", self.tier_eng_unit, t.min_tier_eng_unit);
        check_min("tier5_semantic", self.tier_semantic, t.min_tier_semantic);
        if self.swapped_dims > t.max_swapped_dims {
            failures.push(format!(
                "dim04_05_swapped_dims: actual={} > max={}",
                self.swapped_dims, t.max_swapped_dims
            ));
        }

        if !failures.is_empty() {
            let sample = self
                .mismatches
                .iter()
                .take(5)
                .map(format_mismatch_detail)
                .collect::<Vec<_>>()
                .join("\n  ");
            panic!(
                "Differential regression failure on ECU '{}' ({}, bin={} B sha={}, def={} sha={}):\n  Failing checks: {}\n  Tiers (Structural={}, RawByte={}, Decoded={}, Eng={}, Sem={})\n  Sample mismatches:\n  {}",
                prov.ecu_label,
                prov.ecu_family,
                prov.bin_size_bytes,
                &prov.bin_sha256_hex[..12],
                prov.def_format,
                &prov.def_sha256_hex[..12],
                failures.join("; "),
                self.tier_structural,
                self.tier_raw_byte,
                self.tier_decoded_val,
                self.tier_eng_unit,
                self.tier_semantic,
                sample
            );
        }
    }
}

fn format_mismatch_detail(d: &MapDiffDetail) -> String {
    let mut parts = vec![format!(
        "Map '{}' @0x{:X} vs '{}' @0x{:X} dims={:?}",
        d.gt_name, d.gt_address, d.cand_name, d.cand_address, d.failing_dimensions
    )];
    if let Some(z) = &d.first_z_mismatch {
        parts.push(format!(
            "Z[{},{}] (idx={}) @exp=0x{:X} vs act=0x{:X} raw=({} vs {}) eng=({} vs {})",
            z.row,
            z.col,
            z.linear_index,
            z.expected_byte_offset,
            z.actual_byte_offset,
            z.expected_raw,
            z.actual_raw,
            z.expected_eng,
            z.actual_eng
        ));
    }
    if let Some(x) = &d.first_x_mismatch {
        parts.push(format!(
            "{}[{}] @exp=0x{:X} vs act=0x{:X} raw=({} vs {})",
            x.axis,
            x.index,
            x.expected_byte_offset,
            x.actual_byte_offset,
            x.expected_raw,
            x.actual_raw
        ));
    }
    if let Some(y) = &d.first_y_mismatch {
        parts.push(format!(
            "{}[{}] @exp=0x{:X} vs act=0x{:X} raw=({} vs {})",
            y.axis,
            y.index,
            y.expected_byte_offset,
            y.actual_byte_offset,
            y.expected_raw,
            y.actual_raw
        ));
    }
    parts.join(" | ")
}

pub fn decode_axis_raw_values(rom: &[u8], ax: &AxisDef) -> Vec<f64> {
    let prov = ax.effective_provenance();
    if !matches!(prov, AxisProvenance::RomBacked | AxisProvenance::Inferred) || ax.address == 0 {
        if !ax.values.is_empty() {
            let (slope, intercept) = normalize_linear(&ax.scaling.equation);
            if slope.abs() > 1e-12 {
                return ax
                    .values
                    .iter()
                    .map(|&phys| (phys - intercept) / slope)
                    .collect();
            }
            return ax.values.clone();
        }
        return Vec::new();
    }
    let mut out = Vec::with_capacity(ax.length);
    for i in 0..ax.length {
        let off = axis_element_byte_offset(ax, i);
        match decode_rom_raw_scalar(rom, off, ax.dtype, ax.endian) {
            Ok(v) if v.is_finite() => out.push(v),
            _ => return Vec::new(),
        }
    }
    out
}

pub fn decode_axis_eng_values(rom: &[u8], ax: &AxisDef) -> Vec<f64> {
    if ax.address == 0 && !ax.values.is_empty() {
        return ax.values.clone();
    }
    let raw = decode_axis_raw_values(rom, ax);
    if raw.is_empty() {
        return ax.values.clone();
    }
    raw.into_iter()
        .map(|v| evaluate_scaling(&ax.scaling.equation, v).unwrap_or(v))
        .collect()
}

fn real_axis(opt: &Option<AxisDef>) -> Option<&AxisDef> {
    opt.as_ref().filter(|a| {
        !matches!(
            a.effective_provenance(),
            AxisProvenance::Virtual | AxisProvenance::Missing | AxisProvenance::Unsupported
        ) && !(a.address == 0 && a.length <= 1)
    })
}

fn dtype_is_signed(dt: DType) -> bool {
    matches!(dt, DType::I8 | DType::I16 | DType::I32)
}

fn dtype_is_float(dt: DType) -> bool {
    matches!(dt, DType::F32)
}

fn is_nonflat_gt(rom: &[u8], m: &MapDef) -> bool {
    let cells = m.rows.saturating_mul(m.cols);
    if cells < 4 || m.address >= rom.len() {
        return false;
    }
    let Ok(mat) = extract_raw_matrix_from_bytes(rom, m) else {
        return false;
    };
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for row in mat {
        for v in row {
            if v.is_finite() {
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
    }
    lo.is_finite() && (hi - lo).abs() >= 1.0
}

fn spans_overlap_50(a_start: usize, a_len: usize, b_start: usize, b_len: usize) -> bool {
    if a_start.abs_diff(b_start) <= 4 {
        return true;
    }
    let a_end = a_start.saturating_add(a_len);
    let b_end = b_start.saturating_add(b_len);
    let ov = a_end.min(b_end).saturating_sub(a_start.max(b_start));
    ov * 2 >= a_len.min(b_len).max(1)
}

fn normalize_linear(eq: &str) -> (f64, f64) {
    let y0 = evaluate_scaling(eq, 0.0).unwrap_or(0.0);
    let y100 = evaluate_scaling(eq, 100.0).unwrap_or(100.0);
    ((y100 - y0) / 100.0, y0)
}

pub fn semantic_bucket(text: &str) -> &'static str {
    let s = text.to_ascii_lowercase();
    if s.contains("fuel")
        || s.contains("inj")
        || s.contains("lambda")
        || s.contains("afr")
        || s.contains("iap")
        || s.contains("tps")
    {
        "fuel"
    } else if s.contains("ign")
        || s.contains("spark")
        || s.contains("timing")
        || s.contains("adv")
        || s.contains("dwell")
        || s.contains("kfzw")
    {
        "ign"
    } else if s.contains("air")
        || s.contains("ve ")
        || s.contains("load")
        || s.contains("maf")
        || s.contains("kfmiop")
    {
        "air"
    } else if s.contains("boost")
        || s.contains("turbo")
        || s.contains("waste")
        || s.contains("ldrxn")
    {
        "boost"
    } else if s.contains("torque")
        || s.contains("throttle")
        || s.contains("dbw")
        || s.contains("etv")
        || s.contains("pedal")
        || s.contains("kfmirl")
    {
        "torque"
    } else if s.contains("vvt")
        || s.contains("vva")
        || s.contains("cam")
        || s.contains("exhaust")
        || s.contains("pair")
        || s.contains("egr")
    {
        "valve"
    } else if s.contains("idle")
        || s.contains("isc")
        || s.contains("temp")
        || s.contains("fan")
        || s.contains("ect")
        || s.contains("iat")
    {
        "thermal"
    } else if s.contains("limit") || s.contains("rev") || s.contains("speed") {
        "limit"
    } else {
        "other"
    }
}
