//! Byte-level ROM compatibility inspection across maps, scalars, axes, and code blocks.

use std::collections::HashSet;

use kivi_core::types::Endian;
use kivi_defs::model::{cell_byte_offset, MapDef};

use crate::pair_verify::{decode_scalar, dtype_from_spec, roughness, second_diff_roughness};
use crate::rom_memory_map::{analyze_rom_memory_map, RomMemoryRegion, RomRegionKind};

use super::axis::evaluate_axis_slot;
use super::precedence::evaluate_compatibility_from_snapshot;
use super::rom_helpers::{
    check_scaling_validity, check_size_mismatch_with_quirks, detect_revision_delta_from_identity,
    dominant_region_overlap, span_overlaps_true_code_or_vectors,
};
use super::schema::*;

/// Evaluates raw ROM bytes and normalized definition items into a [`DefinitionCompatibilityReport`].
pub fn evaluate_definition_compatibility(
    rom: &[u8],
    input: &CompatibilityEvaluationInput,
) -> DefinitionCompatibilityReport {
    let raw_block_stats = (!input.parse_failed && !input.encrypted_without_key && !rom.is_empty())
        .then(|| crate::blind_v2::prefilter::classify_rom_blocks_v2(rom, 512));
    let mem_map = raw_block_stats
        .as_ref()
        .map(|_| analyze_rom_memory_map(rom, &[]));
    let empty_regions: Vec<RomMemoryRegion> = Vec::new();
    let regions = mem_map
        .as_ref()
        .map(|m| m.regions.as_slice())
        .unwrap_or(&empty_regions);

    let (size_mismatch, size_note) = check_size_mismatch_with_quirks(
        rom.len(),
        input.expected_rom_size,
        input.expected_rom_size_raw.as_deref(),
    );

    let mut n_metadata_only = input.metadata_only_count;
    let mut n_excluded_non_flash = input.excluded_non_flash_count;
    let mut n_flash_expected = 0usize;
    let mut tables_in_rom = 0usize;
    let mut n_multi_cell_in_rom = 0usize;
    let mut n_scalar_in_rom = 0usize;
    let mut n_smooth_multi_cell = 0usize;
    let mut n_unprojectable_or_oob = 0usize;
    let mut n_code_overlap_in_rom = 0usize;
    let mut n_blank_erased_in_rom = 0usize;
    let mut n_bad_dtype_or_scaling = 0usize;
    let mut bad_maps = 0usize;

    let mut axis_required_maps = 0usize;
    let mut axes_expected_total = 0usize;
    let mut axes_rom_checked = 0usize;
    let mut axes_rom_valid = 0usize;
    let mut axes_virtual_checked = 0usize;
    let mut axes_virtual_malformed = 0usize;
    let mut axes_missing = 0usize;
    let mut any_unresolved_linked = false;
    let mut item_assessments = Vec::with_capacity(input.items.len());

    if !input.parse_failed && !input.encrypted_without_key {
        for item in &input.items {
            match item.bucket {
                CompatibilityItemBucket::MetadataOnly => {
                    n_metadata_only += 1;
                    continue;
                }
                CompatibilityItemBucket::ExcludedNonFlash => {
                    n_excluded_non_flash += 1;
                    continue;
                }
                CompatibilityItemBucket::FlashMap => {
                    n_flash_expected += 1;
                }
            }

            let mut reasons = Vec::new();
            let bad_dtype =
                !matches!(item.elem_bytes, 1 | 2 | 4) || item.rows == 0 || item.cols == 0;
            if item.unprojectable || item.rows == 0 || item.cols == 0 {
                n_unprojectable_or_oob += 1;
                bad_maps += 1;
                if bad_dtype {
                    n_bad_dtype_or_scaling += 1;
                }
                reasons.push("Flash item address unprojectable or invalid dimensions".to_string());
                item_assessments.push(CompatItemAssessment {
                    id: item.id.clone(),
                    name: item.name.clone(),
                    bucket: item.bucket,
                    address: item.address,
                    byte_span_end: item.address,
                    rows: item.rows,
                    cols: item.cols,
                    in_rom: false,
                    is_multi_cell: item.rows.max(item.cols) >= 2,
                    is_flat_constant: false,
                    is_smooth: false,
                    overlaps_code_or_vectors: false,
                    is_blank_erased: false,
                    failed_axis: false,
                    bad_dtype_or_scaling: bad_dtype,
                    is_bad_map: true,
                    overlapping_region: None,
                    roughness: None,
                    x_axis_outcome: None,
                    y_axis_outcome: None,
                    reasons,
                });
                continue;
            }

            let eb = item.elem_bytes;
            let map_proxy = MapDef {
                id: item.id.clone(),
                name: item.name.clone(),
                address: item.address,
                rows: item.rows,
                cols: item.cols,
                dtype: dtype_from_spec(eb, item.is_signed, item.is_float),
                endian: if item.little_endian {
                    Endian::Little
                } else {
                    Endian::Big
                },
                column_major: item.column_major,
                major_stride_bits: item.major_stride_bits,
                minor_stride_bits: item.minor_stride_bits,
                ..Default::default()
            };

            let too_large = item.rows == 0
                || item.cols == 0
                || item.rows.checked_mul(item.cols).is_none_or(|n| n > 65_536);
            let mut out_of_range = bad_dtype || too_large;
            let mut decode_nan = false;
            let mut all_ff = true;
            let mut all_zero = true;
            let mut min_off = usize::MAX;
            let mut max_end = 0usize;
            let mut grid: Vec<Vec<f64>> = if !out_of_range {
                Vec::with_capacity(item.rows)
            } else {
                Vec::new()
            };

            if !out_of_range {
                for r in 0..item.rows {
                    let mut row_vals = Vec::with_capacity(item.cols);
                    for c in 0..item.cols {
                        let byte_off = cell_byte_offset(&map_proxy, r, c, eb);
                        if byte_off < 0 || (byte_off as usize).saturating_add(eb) > rom.len() {
                            out_of_range = true;
                            break;
                        }
                        let uoff = byte_off as usize;
                        min_off = min_off.min(uoff);
                        max_end = max_end.max(uoff + eb);
                        let sl = &rom[uoff..uoff + eb];
                        if !sl.iter().all(|&b| b == 0xFF) {
                            all_ff = false;
                        }
                        if !sl.iter().all(|&b| b == 0x00) {
                            all_zero = false;
                        }
                        match decode_scalar(
                            rom,
                            uoff,
                            eb,
                            item.is_signed,
                            item.is_float,
                            item.little_endian,
                        ) {
                            Some(v) => row_vals.push(v),
                            None => {
                                decode_nan = true;
                                break;
                            }
                        }
                    }
                    if out_of_range || decode_nan {
                        break;
                    }
                    grid.push(row_vals);
                }
            }

            if out_of_range {
                n_unprojectable_or_oob += 1;
                if bad_dtype {
                    n_bad_dtype_or_scaling += 1;
                }
                bad_maps += 1;
                reasons.push(format!(
                    "Projected cell footprint exceeds ROM length 0x{:X}",
                    rom.len()
                ));
                item_assessments.push(CompatItemAssessment {
                    id: item.id.clone(),
                    name: item.name.clone(),
                    bucket: item.bucket,
                    address: item.address,
                    byte_span_end: max_end.max(item.address),
                    rows: item.rows,
                    cols: item.cols,
                    in_rom: false,
                    is_multi_cell: item.rows.max(item.cols) >= 2,
                    is_flat_constant: false,
                    is_smooth: false,
                    overlaps_code_or_vectors: false,
                    is_blank_erased: false,
                    failed_axis: false,
                    bad_dtype_or_scaling: bad_dtype,
                    is_bad_map: true,
                    overlapping_region: None,
                    roughness: None,
                    x_axis_outcome: None,
                    y_axis_outcome: None,
                    reasons,
                });
                continue;
            }

            tables_in_rom += 1;
            let is_multi_cell = item.rows.max(item.cols) >= 2;
            if is_multi_cell {
                // Multi-cell tables incremented into n_multi_cell_in_rom unless valid non-FF FlatConstant
            } else {
                n_scalar_in_rom += 1;
            }

            let sample_val = grid.first().and_then(|r| r.first()).copied();
            let scaling_ok = !item.explicit_scaling_invalid
                && check_scaling_validity(&item.scaling_equation, sample_val);
            let bad_dtype_or_scaling = bad_dtype || decode_nan || !scaling_ok;
            if bad_dtype_or_scaling {
                n_bad_dtype_or_scaling += 1;
                reasons
                    .push("Invalid element decoding or conversion scaling expression".to_string());
            }

            let overlapping_region = dominant_region_overlap(min_off, max_end, regions);
            let flat: Vec<f64> = grid.iter().flatten().copied().collect();
            let distinct: HashSet<u64> = flat.iter().map(|v| v.to_bits()).collect();
            let table_is_constant = !decode_nan && distinct.len() <= 1;

            // Evaluate required axes cleanly for multi-cell maps.
            let mut failed_axis = false;
            let mut x_outcome: Option<ItemAxisOutcome> = None;
            let mut y_outcome: Option<ItemAxisOutcome> = None;

            if is_multi_cell {
                axis_required_maps += 1;
                let need_x = item.cols >= 2;
                let need_y = item.rows >= 2;
                let (x_req_len, y_req_len) = (item.cols, item.rows);

                if need_x && need_y {
                    axes_expected_total += 2;
                    x_outcome = Some(evaluate_axis_slot(
                        rom,
                        item.x_axis.as_ref(),
                        x_req_len,
                        regions,
                        raw_block_stats.as_deref(),
                        table_is_constant,
                    ));
                    y_outcome = Some(evaluate_axis_slot(
                        rom,
                        item.y_axis.as_ref(),
                        y_req_len,
                        regions,
                        raw_block_stats.as_deref(),
                        table_is_constant,
                    ));
                } else if need_x {
                    axes_expected_total += 1;
                    // Handle XDF 1D tables storing single axis on x_axis or y_axis fallback.
                    let ax_src = item.x_axis.as_ref().or(item.y_axis.as_ref());
                    x_outcome = Some(evaluate_axis_slot(
                        rom,
                        ax_src,
                        x_req_len,
                        regions,
                        raw_block_stats.as_deref(),
                        table_is_constant,
                    ));
                } else if need_y {
                    axes_expected_total += 1;
                    let ax_src = item.y_axis.as_ref().or(item.x_axis.as_ref());
                    y_outcome = Some(evaluate_axis_slot(
                        rom,
                        ax_src,
                        y_req_len,
                        regions,
                        raw_block_stats.as_deref(),
                        table_is_constant,
                    ));
                }

                for oc in [&x_outcome, &y_outcome].into_iter().flatten() {
                    if oc.rom_checked {
                        axes_rom_checked += 1;
                        if oc.rom_valid {
                            axes_rom_valid += 1;
                        } else {
                            failed_axis = true;
                            reasons.push(oc.reason.clone());
                        }
                    } else if oc.virtual_checked {
                        axes_virtual_checked += 1;
                        if !oc.virtual_valid {
                            axes_virtual_malformed += 1;
                            failed_axis = true;
                            reasons.push(oc.reason.clone());
                        }
                    } else if oc.missing {
                        axes_missing += 1;
                    } else if oc.origin == AxisOriginClass::UnresolvedLinked {
                        any_unresolved_linked = true;
                    }
                }
            }

            let all_rom_axes_invalid_for_zero = [&x_outcome, &y_outcome]
                .into_iter()
                .flatten()
                .any(|oc| oc.rom_checked)
                && [&x_outcome, &y_outcome]
                    .into_iter()
                    .flatten()
                    .filter(|oc| oc.rom_checked)
                    .all(|oc| !oc.rom_valid);

            let has_valid_rom_axes = [&x_outcome, &y_outcome]
                .into_iter()
                .flatten()
                .any(|oc| oc.rom_checked)
                && [&x_outcome, &y_outcome]
                    .into_iter()
                    .flatten()
                    .filter(|oc| oc.rom_checked)
                    .all(|oc| oc.rom_valid);

            let is_calibration_max_threshold_curve = is_multi_cell
                && all_ff
                && has_valid_rom_axes
                && max_end.saturating_sub(min_off) <= 64
                && !matches!(overlapping_region, Some(RomRegionKind::BlankErased));

            let is_blank_erased = (is_multi_cell
                && ((all_ff && !is_calibration_max_threshold_curve)
                    || (all_zero && all_rom_axes_invalid_for_zero)))
                || (!is_multi_cell
                    && matches!(overlapping_region, Some(RomRegionKind::BlankErased)));
            if is_blank_erased {
                n_blank_erased_in_rom += 1;
                reasons.push(
                    "Projected ROM bytes are erased 0xFF (or zeroed with invalid ROM axes)"
                        .to_string(),
                );
            }

            let is_flat_constant = is_multi_cell && table_is_constant && !is_blank_erased;
            let mut is_smooth = !is_multi_cell && !is_blank_erased && !decode_nan;
            let mut r1_opt = None;

            if is_multi_cell {
                if is_blank_erased {
                    n_multi_cell_in_rom += 1;
                } else if !is_flat_constant {
                    n_multi_cell_in_rom += 1;
                    if !decode_nan {
                        let r1 = roughness(&grid);
                        let r2 = second_diff_roughness(&grid);
                        r1_opt = r1.is_finite().then_some(r1);
                        let is_1d = item.rows == 1 || item.cols == 1;
                        let is_mono_1d = is_1d
                            && flat.len() >= 3
                            && (flat.windows(2).all(|w| w[1] >= w[0])
                                || flat.windows(2).all(|w| w[0] >= w[1]));
                        is_smooth = if is_1d {
                            is_mono_1d
                                || (r1.is_finite() && r1 < 0.65)
                                || (r2.is_finite() && r2 < 0.50)
                        } else if item.rows * item.cols <= 16 {
                            r1.is_finite() && r1 < 0.60
                        } else {
                            r1.is_finite() && r1 < 0.54
                        };
                        if is_smooth {
                            n_smooth_multi_cell += 1;
                        }
                    }
                }
            }

            let overlaps_code = if is_multi_cell {
                span_overlaps_true_code_or_vectors(
                    min_off,
                    max_end,
                    rom.len(),
                    overlapping_region,
                    raw_block_stats.as_deref(),
                    is_smooth,
                )
            } else {
                // Single 1x1 scalars cannot reliably distinguish adjacent LUTs/descriptors inside 512 B
                // coarse windows; only flag explicit reset vectors (<= 0x10).
                matches!(overlapping_region, Some(RomRegionKind::BootVectors)) && max_end <= 0x10
            };
            if overlaps_code {
                n_code_overlap_in_rom += 1;
                reasons.push(
                    "Table byte span overlaps true machine-code block or reset vectors".to_string(),
                );
            }

            let is_bad_map =
                overlaps_code || is_blank_erased || failed_axis || bad_dtype_or_scaling;
            if is_bad_map {
                bad_maps += 1;
            }

            item_assessments.push(CompatItemAssessment {
                id: item.id.clone(),
                name: item.name.clone(),
                bucket: item.bucket,
                address: item.address,
                byte_span_end: max_end,
                rows: item.rows,
                cols: item.cols,
                in_rom: true,
                is_multi_cell,
                is_flat_constant,
                is_smooth,
                overlaps_code_or_vectors: overlaps_code,
                is_blank_erased,
                failed_axis,
                bad_dtype_or_scaling,
                is_bad_map,
                overlapping_region,
                roughness: r1_opt,
                x_axis_outcome: x_outcome,
                y_axis_outcome: y_outcome,
                reasons,
            });
        }
    }

    let axis_state = if axis_required_maps == 0 {
        AxisEvaluationState::NotRequired
    } else if axes_rom_checked == 0 {
        if axes_missing > 0 && axes_virtual_checked == 0 && !any_unresolved_linked {
            AxisEvaluationState::NotPresent
        } else {
            AxisEvaluationState::PresentNotChecked
        }
    } else if axes_rom_valid == axes_rom_checked && axes_missing == 0 {
        AxisEvaluationState::CheckedAllValid
    } else if (axes_rom_checked >= 2 && rational_lt(axes_rom_valid, axes_rom_checked, 45, 100))
        || (axes_rom_checked == 1 && axes_rom_valid == 0)
    {
        AxisEvaluationState::CheckedInvalid
    } else {
        AxisEvaluationState::CheckedPartiallyValid
    };

    let axis_provenance = if axis_required_maps == 0 {
        AxisOriginClass::NoneRequired
    } else if axes_rom_checked > 0 {
        AxisOriginClass::RomBackedInspected
    } else if axes_virtual_checked > 0 {
        AxisOriginClass::VirtualFixedLiteral
    } else if any_unresolved_linked {
        AxisOriginClass::UnresolvedLinked
    } else {
        AxisOriginClass::Missing
    };

    let axis_summary = AxisEvaluationSummary {
        state: axis_state,
        axis_required_maps,
        axes_expected_total,
        axes_rom_checked,
        axes_rom_valid,
        axes_virtual_checked,
        axes_virtual_malformed,
        axes_missing,
        axis_valid_fraction: (axes_rom_checked > 0)
            .then(|| axes_rom_valid as f32 / axes_rom_checked as f32),
        axis_provenance,
        inspected_against_rom: axes_rom_checked > 0,
    };

    let n_raw_declared = n_metadata_only + n_excluded_non_flash + n_flash_expected;
    let known_revision_delta =
        input.known_revision_delta || detect_revision_delta_from_identity(&input.identity);

    let snapshot = CompatibilityMetricsSnapshot {
        parse_failed: input.parse_failed,
        encrypted_without_key: input.encrypted_without_key,
        n_raw_declared,
        n_metadata_only,
        n_excluded_non_flash,
        n_flash_expected,
        tables_in_rom,
        n_multi_cell_in_rom,
        n_scalar_in_rom,
        n_smooth_multi_cell,
        n_unprojectable_or_oob,
        n_code_overlap_in_rom,
        n_blank_erased_in_rom,
        n_bad_dtype_or_scaling,
        bad_maps,
        size_mismatch,
        expected_rom_size: input.expected_rom_size,
        rom_len: Some(rom.len()),
        rom_size_ratio: None,
        known_revision_delta,
        competing_flash_bases_tie_within_10pct: input.competing_flash_bases_tie_within_10pct,
        competing_unresolved_variant_tokens: input.competing_unresolved_variant_tokens,
        flash_in_rom_fraction: None,
        oob_or_blank_fraction: None,
        code_overlap_fraction: None,
        blank_erasure_fraction: None,
        bad_dtype_or_scaling_fraction: None,
        smooth_fraction: None,
        bad_fraction: None,
        total_coverage_disclosure: 0.0,
        axis_summary,
        identity_status: input.identity.status,
        sig_requirement: input.signature.requirement,
        sig_evaluation: input.signature.evaluation,
    };

    let mut report = evaluate_compatibility_from_snapshot(
        snapshot,
        input.identity.clone(),
        input.signature.clone(),
        input.source_tier,
        input.definition_kind,
        &input.definition_label,
        input.force_apply,
    );
    if let Some(note) = size_note {
        report.diagnostics.push(note);
    }
    report.item_assessments = item_assessments;
    report
}
