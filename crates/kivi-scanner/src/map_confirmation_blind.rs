//! Layer 1-4 per-map confirmation engine for blind-discovered ROM tables.

use crate::blind_automap::BlindTable;
use crate::confidence_provenance::{
    ArtifactKind, CanonicalMapDeclarationKey, CanonicalScalingKey, ConfidenceDimension,
    DimensionConfidence, EvidenceOrigin, EvidencePayloadDescriptor, EvidencePolarity,
    EvidenceRelation, EvidenceStore, OriginArtifact, SignalRoot, SourceAuthorityTier,
    TechnicalReproducibility, VerificationStatus,
};
use crate::definition_compatibility::{check_scaling_validity, dominant_region_overlap};
use crate::map_classifier::{
    mcu_arch_matches_cpu_arch, ClassificationStatus, ClassifierIdentityState, MapClassification,
    MapClassifierDb, MapCondition, McuArchVerificationState, SpecificityTier,
};
use crate::mcu_arch::McuArch;
use crate::mcu_verification::HypothesisStatus;
use crate::rom_memory_map::RomRegionKind;

use super::evidence::{
    add_workspace_identity_and_mcu_evidence, axis_key_from_blind, contradicted_dimensions_of,
    dtype_from_bits, endian_of, make_evidence, tier_default_cap,
};
use super::types::{
    BlindTableConfirmationContext, MapConfirmationOutcome, MapConfirmationReport,
    RomXrefEvidenceClass, XrefEvaluationContext,
};
use super::xref::{assess_rom_xref_for_map, record_rom_xref_evidence};

use std::collections::HashMap;

/// Precomputed `rule_id -> McuArch` constraints index to avoid repeated linear scans over rule groups.
#[derive(Debug, Clone, Default)]
pub struct RuleMcuConstraintIndex(HashMap<String, Vec<McuArch>>);

/// Indexes every rule's merged `McuArch` preconditions/supporting constraints in one O(rules) pass.
pub fn build_rule_mcu_index(db: Option<&MapClassifierDb>) -> RuleMcuConstraintIndex {
    let Some(classifier_db) = db else {
        return RuleMcuConstraintIndex::default();
    };
    let mut index = HashMap::new();
    let collect_conds = |groups: &[crate::map_classifier::ConditionGroup], out: &mut Vec<McuArch>| {
        for cg in groups {
            for cond in &cg.any_of {
                if let MapCondition::McuArch(list) = cond {
                    for &a in list {
                        if !out.contains(&a) {
                            out.push(a);
                        }
                    }
                }
            }
        }
    };
    for group in &classifier_db.groups {
        let mut group_arches = Vec::new();
        collect_conds(&group.preconditions, &mut group_arches);
        for rule in &group.rules {
            let mut arches = group_arches.clone();
            collect_conds(&rule.condition_groups, &mut arches);
            collect_conds(&rule.supporting_conditions, &mut arches);
            for path in &rule.any_of_paths {
                collect_conds(path, &mut arches);
            }
            index.insert(rule.id.clone(), arches);
        }
    }
    RuleMcuConstraintIndex(index)
}

/// Minimum composite `quality_score` needed for a candidate inside a decoded
/// `RomRegionKind::Code` region to avoid immediate DataLayout contradiction.
/// Even above this floor, `DataLayout` confidence stays capped at `WeakEvidence`
/// until independent corroboration exists (`BLIND_PROBABLE_LAYOUT_QUALITY_FLOOR`).
pub const BLIND_MIN_CODE_REGION_QUALITY: f64 = 0.60;

/// Viability floor on unbounded `BlindTable.quality_score` (paired with non-code
/// region checks and structural cleanliness) before `DataLayout` reaches `Probable`.
pub const BLIND_PROBABLE_LAYOUT_QUALITY_FLOOR: f64 = 0.70;

fn find_rule_mcu_constraints(db: Option<&MapClassifierDb>, rule_id: &str) -> Vec<McuArch> {
    let Some(classifier_db) = db else {
        return Vec::new();
    };
    let mut arches = Vec::new();
    for group in &classifier_db.groups {
        let mut collect_conds = |groups: &[crate::map_classifier::ConditionGroup]| {
            for cg in groups {
                for cond in &cg.any_of {
                    if let MapCondition::McuArch(list) = cond {
                        for &a in list {
                            if !arches.contains(&a) {
                                arches.push(a);
                            }
                        }
                    }
                }
            }
        };
        if let Some(rule) = group.rules.iter().find(|r| r.id == rule_id) {
            collect_conds(&group.preconditions);
            collect_conds(&rule.condition_groups);
            collect_conds(&rule.supporting_conditions);
            for path in &rule.any_of_paths {
                collect_conds(path);
            }
            return arches;
        }
    }
    arches
}

fn blind_axis_is_valid(ax: &crate::blind_automap::BlindAxis, rom_len: usize) -> bool {
    if ax.points < 2 || ax.values.len() != ax.points {
        return false;
    }
    let elem = if ax.is_16bit { 2 } else { 1 };
    if ax.address == 0 || ax.address.saturating_add(ax.points.saturating_mul(elem)) > rom_len {
        return false;
    }
    if ax.values.iter().any(|v| !v.is_finite()) {
        return false;
    }
    let inc = ax.values.windows(2).all(|w| w[1] >= w[0])
        && (ax.values[ax.values.len() - 1] - ax.values[0]) > 1e-6;
    let dec = ax.values.windows(2).all(|w| w[1] <= w[0])
        && (ax.values[0] - ax.values[ax.values.len() - 1]) > 1e-6;
    inc || dec
}

/// Evaluates ONE blind discovery table cleanly using Layer 1–4 provenance & M1..M10 rules.
pub fn evaluate_blind_table_confirmation(
    table: &BlindTable,
    classification: Option<&MapClassification>,
    ctx: &BlindTableConfirmationContext<'_>,
) -> (MapConfirmationReport, EvidenceStore) {
    evaluate_blind_table_confirmation_with_diagnostics(table, classification, ctx, None)
}

/// Evaluates ONE blind discovery table cleanly with optional Phase 2 P2-01..P2-03
/// structural diagnostics (layout/stride, axis spacing/provenance, datatype ambiguity).
pub fn evaluate_blind_table_confirmation_with_diagnostics(
    table: &BlindTable,
    classification: Option<&MapClassification>,
    ctx: &BlindTableConfirmationContext<'_>,
    struct_diag: Option<&crate::structural_diagnostics::BlindStructureDiagnostics>,
) -> (MapConfirmationReport, EvidenceStore) {
    evaluate_blind_table_confirmation_with_rule_index(table, classification, ctx, struct_diag, None)
}

/// Variant reusing a prebuilt [`RuleMcuConstraintIndex`] across many tables.
pub fn evaluate_blind_table_confirmation_with_rule_index(
    table: &BlindTable,
    classification: Option<&MapClassification>,
    ctx: &BlindTableConfirmationContext<'_>,
    struct_diag: Option<&crate::structural_diagnostics::BlindStructureDiagnostics>,
    rule_index: Option<&RuleMcuConstraintIndex>,
) -> (MapConfirmationReport, EvidenceStore) {
    use crate::structural_diagnostics::{cell_byte_offset, AxisSpacingKind};
    let rom_ref_str = if ctx.rom_sha256.is_empty() {
        "rom:memory".to_string()
    } else {
        format!("rom:{}", ctx.rom_sha256)
    };
    let rom_artifact = OriginArtifact {
        artifact_id: rom_ref_str.clone(),
        artifact_kind: ArtifactKind::RomBinary,
        source_ref: rom_ref_str.clone(),
        source_dataset_id: None,
        source_sha256: (!ctx.rom_sha256.is_empty()).then(|| ctx.rom_sha256.to_string()),
        normalized_content_sha256: (!ctx.rom_sha256.is_empty()).then(|| ctx.rom_sha256.to_string()),
        content_hash_available: !ctx.rom_sha256.is_empty(),
        observed_timestamp: None,
        timestamp_is_cryptographic_proof: false,
    };

    let elem_bytes = usize::from(table.cell_bits.max(8) / 8).max(1);
    let is_col_major = struct_diag.is_some_and(|d| d.is_column_major);
    let max_last_off = if table.rows > 0 && table.cols > 0 {
        cell_byte_offset(
            table.address,
            table.rows,
            table.cols,
            table.rows - 1,
            table.cols - 1,
            elem_bytes,
            is_col_major,
            table.major_stride_bits,
            table.minor_stride_bits,
        )
        .and_then(|o| o.checked_add(elem_bytes))
    } else {
        None
    };
    let span_bytes = table
        .rows
        .saturating_mul(table.cols)
        .saturating_mul(elem_bytes);
    let byte_end = max_last_off.unwrap_or_else(|| table.address.saturating_add(span_bytes));
    let map_id = format!("blind_{:06X}_{}x{}", table.address, table.rows, table.cols);
    let dtype = dtype_from_bits(table.cell_bits, table.is_signed, table.is_float);
    let endian = endian_of(table.little_endian);

    let canonical_key_obj = CanonicalMapDeclarationKey {
        definition_digest: rom_artifact.artifact_id.clone(),
        translated_rom_address: table.address,
        rows: table.rows,
        cols: table.cols,
        dtype,
        endian,
        column_major: is_col_major,
        major_stride_bits: table.major_stride_bits,
        minor_stride_bits: table.minor_stride_bits,
        x_axis_key: table.x_axis.as_ref().map(axis_key_from_blind),
        y_axis_key: table.y_axis.as_ref().map(axis_key_from_blind),
        scaling_key: CanonicalScalingKey {
            equation: classification
                .map(|c| c.equation.clone())
                .unwrap_or_else(|| table.suggested_scaling.equation.clone()),
            unit: classification
                .map(|c| c.unit.clone())
                .unwrap_or_else(|| table.suggested_scaling.unit.clone()),
            decimals: classification
                .map(|c| c.decimals)
                .unwrap_or(table.suggested_scaling.decimals),
        },
    };
    let canonical_map_key = format!("map:{}", canonical_key_obj.canonical_digest());

    let mut store = EvidenceStore::new();
    store.register_artifact(rom_artifact.clone());

    let rule_mcu_arches = classification
        .map(|c| {
            rule_index
                .and_then(|idx| idx.0.get(&c.rule_id).cloned())
                .unwrap_or_else(|| find_rule_mcu_constraints(ctx.classifier_db, &c.rule_id))
        })
        .unwrap_or_default();

    let (workspace_ok, _) = add_workspace_identity_and_mcu_evidence(
        &mut store,
        &canonical_map_key,
        &map_id,
        &rom_artifact,
        None,
        ctx.identity_context.identity_verification.as_ref(),
        Some(ctx.identity_context),
        Some(ctx.mcu_assessment),
        &rule_mcu_arches,
        None,
        Some(&rom_ref_str),
        None,
    );

    // Layer 2 structural checks on blind candidate
    let in_rom = table.rows >= 1
        && table.cols >= 1
        && matches!(elem_bytes, 1 | 2 | 4)
        && max_last_off.is_some()
        && byte_end <= ctx.rom_len;
    let partial_truncated = struct_diag.is_some_and(|d| d.partial_or_truncated);
    let high_erasure = struct_diag.is_some_and(|d| d.has_high_erasure_fraction);
    let layout_ambiguous = struct_diag.is_some_and(|d| d.layout_ambiguous);
    let dtype_ambiguous = struct_diag.is_some_and(|d| d.dtype_ambiguous);
    let endian_ambiguous = struct_diag.is_some_and(|d| d.endianness_ambiguous);
    let signed_ambiguous = struct_diag.is_some_and(|d| d.signedness_ambiguous);
    let packed_bitfield = struct_diag.is_some_and(|d| d.packed_bitfield_suspected);
    let unaligned_width = struct_diag.is_some_and(|d| !d.alignment_valid);
    let has_compound_split = struct_diag.is_some_and(|d| d.compound_split_col.is_some());
    let scaling_is_heuristic = struct_diag.is_some_and(|d| d.scaling_is_heuristic);
    let axis_step_anomaly = struct_diag.is_some_and(|d| {
        d.x_axis_diag
            .as_ref()
            .is_some_and(|a| a.spacing_kind == AxisSpacingKind::PiecewiseStepAnomaly)
            || d.y_axis_diag
                .as_ref()
                .is_some_and(|a| a.spacing_kind == AxisSpacingKind::PiecewiseStepAnomaly)
    });
    let axis_shared_reuse = struct_diag
        .map(|d| {
            let xr = d.x_axis_diag.as_ref().map(|a| a.shared_ref_count).unwrap_or(0);
            let yr = d.y_axis_diag.as_ref().map(|a| a.shared_ref_count).unwrap_or(0);
            xr.max(yr)
        })
        .unwrap_or(0);
    let non_finite_cell = table.matrix.iter().flatten().any(|v| !v.is_finite());
    let region_kind = dominant_region_overlap(table.address, byte_end, &ctx.rom_memory_map.regions);
    let overlaps_code_or_vectors = region_kind == Some(RomRegionKind::BlankErased)
        || (region_kind == Some(RomRegionKind::BootVectors)
            && ((ctx.rom_len >= 131_072 && table.quality_score < BLIND_MIN_CODE_REGION_QUALITY)
                || byte_end <= 0x10))
        || (region_kind == Some(RomRegionKind::Code)
            && table.quality_score < BLIND_MIN_CODE_REGION_QUALITY);
    let is_blank_ff = in_rom
        && (table.raw_max - table.raw_min).abs() < 1e-9
        && (((elem_bytes == 1) && (table.raw_max - 255.0).abs() < 1e-6)
            || ((elem_bytes == 2) && (table.raw_max - 65535.0).abs() < 1e-6));

    let x_present = table.x_axis.is_some();
    let y_present = table.y_axis.is_some();
    let x_valid = table
        .x_axis
        .as_ref()
        .is_some_and(|ax| blind_axis_is_valid(ax, ctx.rom_len));
    let y_valid = table
        .y_axis
        .as_ref()
        .is_some_and(|ax| blind_axis_is_valid(ax, ctx.rom_len));
    let failed_axis = (x_present && !x_valid) || (y_present && !y_valid);

    let scaling_eq = classification
        .map(|c| c.equation.as_str())
        .unwrap_or(table.suggested_scaling.equation.as_str());
    let bad_scaling = !check_scaling_validity(scaling_eq, Some(table.raw_max));

    let layer2_ok = in_rom
        && !non_finite_cell
        && !overlaps_code_or_vectors
        && !is_blank_ff
        && !failed_axis
        && !bad_scaling;

    let blind_span_root = SignalRoot::RomByteSpan {
        artifact_id: rom_artifact.artifact_id.clone(),
        start: table.address,
        end: table.address.saturating_add(span_bytes.max(1)),
        tag: table.detector_source.clone(),
    };

    let blind_bbox_id = format!("map:{map_id}:blind_bbox");
    store.insert_record(make_evidence(
        blind_bbox_id.clone(),
        "blind_rom_address",
        &table.detector_source,
        &rom_artifact,
        &canonical_map_key,
        ConfidenceDimension::RomAddress,
        if in_rom && !overlaps_code_or_vectors && !is_blank_ff {
            EvidencePolarity::Supports
        } else {
            EvidencePolarity::Contradicts
        },
        SourceAuthorityTier::TierB,
        TechnicalReproducibility::DeterministicStructural,
        EvidenceOrigin::AutoInferred,
        "blind_v2::candidate",
        if in_rom && !overlaps_code_or_vectors && !is_blank_ff {
            VerificationStatus::CheckedValid
        } else {
            VerificationStatus::CheckedFailed
        },
        vec![blind_span_root.clone()],
        Vec::new(),
        false,
        DimensionConfidence::Probable,
        format!(
            "Blind detector '{}' at 0x{:06X}..0x{:06X}",
            table.detector_source, table.address, byte_end
        ),
        if !in_rom || overlaps_code_or_vectors || is_blank_ff {
            vec![
                "Blind candidate resides OOB, in BootVectors/BlankErased, or weak Code region"
                    .to_string(),
            ]
        } else {
            Vec::new()
        },
        EvidencePayloadDescriptor {
            dimension: ConfidenceDimension::RomAddress,
            polarity: EvidencePolarity::Supports,
            addr_range: Some((table.address, byte_end)),
            rows_cols: Some((table.rows, table.cols)),
            layout_tag: Some(table.detector_source.clone()),
            axis_tag: None,
            dtype: Some(dtype),
            endian: Some(endian),
            signed_tag: Some(table.is_signed),
            equation: Some(scaling_eq.to_string()),
            unit: None,
            semantic_label: Some(table.label.clone()),
            extra_detail: None,
        },
        Some(rom_ref_str.clone()),
        None,
    ));

    // Peer/external corroborators (e.g., orthogonal Tier A/B definition)
    let mut external_tier_ab = false;
    for (pidx, peer) in ctx.external_corroborators.iter().enumerate() {
        let peer_art = OriginArtifact {
            artifact_id: peer.artifact_id.clone(),
            artifact_kind: peer.artifact_kind,
            source_ref: peer.source_ref.clone(),
            source_dataset_id: None,
            source_sha256: peer.source_sha256.clone(),
            normalized_content_sha256: peer.normalized_content_sha256.clone(),
            content_hash_available: peer.source_sha256.is_some()
                || peer.normalized_content_sha256.is_some(),
            observed_timestamp: None,
            timestamp_is_cryptographic_proof: false,
        };
        store.register_artifact(peer_art.clone());
        if matches!(
            peer.source_tier,
            SourceAuthorityTier::TierA | SourceAuthorityTier::TierB
        ) && peer.shared_upstream_assumption.is_none()
        {
            external_tier_ab = true;
        }
        store.insert_record(make_evidence(
            format!("map:{map_id}:ext_peer:{pidx}"),
            "external_corroborator",
            &peer.artifact_id,
            &peer_art,
            &canonical_map_key,
            ConfidenceDimension::RomAddress,
            EvidencePolarity::Supports,
            peer.source_tier,
            TechnicalReproducibility::DeterministicStructural,
            EvidenceOrigin::ManualReviewed,
            "external_corroboration",
            VerificationStatus::CheckedValid,
            vec![peer.signal_root.clone()],
            peer.shared_upstream_assumption
                .as_ref()
                .map(|a| {
                    vec![EvidenceRelation::PotentialSharedUpstream {
                        peer_evidence_id: blind_bbox_id.clone(),
                        assumption: a.clone(),
                    }]
                })
                .unwrap_or_default(),
            false,
            tier_default_cap(peer.source_tier),
            format!(
                "External source '{}' confirms 0x{:06X}",
                peer.source_ref, table.address
            ),
            Vec::new(),
            EvidencePayloadDescriptor {
                dimension: ConfidenceDimension::RomAddress,
                polarity: EvidencePolarity::Supports,
                addr_range: Some((table.address, byte_end)),
                rows_cols: Some((table.rows, table.cols)),
                layout_tag: None,
                axis_tag: None,
                dtype: None,
                endian: None,
                signed_tag: None,
                equation: None,
                unit: None,
                semantic_label: Some(table.label.clone()),
                extra_detail: None,
            },
            Some(rom_ref_str.clone()),
            Some(peer.source_ref.clone()),
        ));
    }

    let xref_ctx = XrefEvaluationContext {
        xref_report: ctx.xref_report,
        rom_memory_map: Some(ctx.rom_memory_map),
        independent_candidate_spans: ctx.independent_candidate_spans,
        used_definition_base: false,
        anchored_on_definition_window: false,
        snapped_from_prior_inference: table.detector_source.contains("pointer_snap"),
        distinct_code_caller_count: if ctx
            .xref_report
            .is_some_and(|xr| xr.nearest_target(table.address, 4).is_some())
        {
            1
        } else {
            0
        },
        simultaneous_axis_xref: ctx.xref_report.is_some_and(|xr| {
            xr.nearest_target(table.address, 4).is_some()
                && table
                    .x_axis
                    .as_ref()
                    .is_some_and(|ax| xr.nearest_target(ax.address, 4).is_some())
        }),
        shared_upstream_assumption: None,
    };
    let xref_rep = assess_rom_xref_for_map(
        table.address,
        span_bytes,
        elem_bytes,
        ctx.rom_len,
        &xref_ctx,
    );
    if xref_rep.xref_class.is_some() {
        record_rom_xref_evidence(
            &mut store,
            &map_id,
            &canonical_map_key,
            &rom_artifact,
            &xref_rep,
            None,
            Some(&blind_bbox_id),
            table.address,
            span_bytes,
            &canonical_map_key,
            Some(&rom_ref_str),
        );
    }
    let xref_independent_tier_ab = xref_rep
        .xref_class
        .is_some_and(RomXrefEvidenceClass::enters_independent_rom_address_count);

    // Populate DataDimensions / DataLayout / AxisIdentification / DataType / SignednessEndianness
    store.insert_record(make_evidence(
        format!("map:{map_id}:data_dims"),
        "blind_data_dimensions",
        &table.detector_source,
        &rom_artifact,
        &canonical_map_key,
        ConfidenceDimension::DataDimensions,
        if in_rom {
            EvidencePolarity::Supports
        } else {
            EvidencePolarity::Contradicts
        },
        SourceAuthorityTier::TierB,
        TechnicalReproducibility::HeuristicAutomated,
        EvidenceOrigin::AutoInferred,
        "blind_v2::shape_inference",
        if in_rom {
            VerificationStatus::CheckedValid
        } else {
            VerificationStatus::CheckedFailed
        },
        vec![blind_span_root.clone()],
        Vec::new(),
        false,
        if in_rom && !layout_ambiguous && !partial_truncated && !has_compound_split {
            DimensionConfidence::Probable
        } else {
            DimensionConfidence::WeakEvidence
        },
        format!(
            "Inferred blind shape {}x{}{}",
            table.rows,
            table.cols,
            if has_compound_split { " (compound split/cliff)" } else { "" }
        ),
        Vec::new(),
        EvidencePayloadDescriptor {
            dimension: ConfidenceDimension::DataDimensions,
            polarity: EvidencePolarity::Supports,
            addr_range: Some((table.address, byte_end)),
            rows_cols: Some((table.rows, table.cols)),
            layout_tag: if layout_ambiguous || has_compound_split || partial_truncated {
                Some("ambiguous_or_truncated".to_string())
            } else {
                None
            },
            axis_tag: None,
            dtype: Some(dtype),
            endian: Some(endian),
            signed_tag: Some(table.is_signed),
            equation: None,
            unit: None,
            semantic_label: None,
            extra_detail: None,
        },
        Some(rom_ref_str.clone()),
        None,
    ));

    store.insert_record(make_evidence(
        format!("map:{map_id}:data_layout"),
        "blind_data_layout",
        "rom_memory_map",
        &rom_artifact,
        &canonical_map_key,
        ConfidenceDimension::DataLayout,
        if in_rom && !overlaps_code_or_vectors && !is_blank_ff {
            EvidencePolarity::Supports
        } else {
            EvidencePolarity::Contradicts
        },
        SourceAuthorityTier::TierA,
        TechnicalReproducibility::DeterministicStructural,
        EvidenceOrigin::AutoInferred,
        "rom_memory_map",
        if in_rom && !overlaps_code_or_vectors && !is_blank_ff {
            VerificationStatus::CheckedValid
        } else {
            VerificationStatus::CheckedFailed
        },
        vec![SignalRoot::MemoryRegionPartition {
            artifact_id: rom_artifact.artifact_id.clone(),
            region_kind: format!("{region_kind:?}"),
        }],
        Vec::new(),
        false,
        if table.quality_score >= BLIND_PROBABLE_LAYOUT_QUALITY_FLOOR
            && region_kind != Some(RomRegionKind::Code)
            && !layout_ambiguous
            && !partial_truncated
            && !high_erasure
            && !unaligned_width
        {
            DimensionConfidence::Probable
        } else {
            DimensionConfidence::WeakEvidence
        },
        format!(
            "Quality {:.2}, region={region_kind:?}, col_major={is_col_major}, stride=({},{})",
            table.quality_score, table.major_stride_bits, table.minor_stride_bits
        ),
        if in_rom && !overlaps_code_or_vectors && !is_blank_ff {
            Vec::new()
        } else {
            vec!["Table overlaps blank/erased/code ROM region".to_string()]
        },
        EvidencePayloadDescriptor {
            dimension: ConfidenceDimension::DataLayout,
            polarity: EvidencePolarity::Supports,
            addr_range: Some((table.address, byte_end)),
            rows_cols: Some((table.rows, table.cols)),
            layout_tag: Some(if is_col_major {
                format!("{region_kind:?}:column_major")
            } else {
                format!("{region_kind:?}")
            }),
            axis_tag: None,
            dtype: None,
            endian: None,
            signed_tag: None,
            equation: None,
            unit: None,
            semantic_label: None,
            extra_detail: None,
        },
        Some(rom_ref_str.clone()),
        None,
    ));

    if x_present || y_present {
        let ax_ok = !failed_axis;
        let ax_addr = table
            .x_axis
            .as_ref()
            .map(|a| a.address)
            .unwrap_or(table.address);
        store.insert_record(make_evidence(
            format!("map:{map_id}:axis"),
            "blind_axis",
            "axis_detector",
            &rom_artifact,
            &canonical_map_key,
            ConfidenceDimension::AxisIdentification,
            if ax_ok {
                EvidencePolarity::Supports
            } else {
                EvidencePolarity::Contradicts
            },
            SourceAuthorityTier::TierB,
            TechnicalReproducibility::DeterministicStructural,
            EvidenceOrigin::AutoInferred,
            "axis_detector::monotonic_scan",
            if ax_ok {
                VerificationStatus::CheckedValid
            } else {
                VerificationStatus::CheckedFailed
            },
            vec![SignalRoot::RomByteSpan {
                artifact_id: rom_artifact.artifact_id.clone(),
                start: ax_addr,
                end: ax_addr.saturating_add(8),
                tag: "blind_axis".to_string(),
            }],
            Vec::new(),
            false,
            if ax_ok && !axis_step_anomaly {
                DimensionConfidence::Probable
            } else if ax_ok {
                DimensionConfidence::WeakEvidence
            } else {
                DimensionConfidence::Contradicted
            },
            format!(
                "X axis={x_present}(ok={x_valid}), Y axis={y_present}(ok={y_valid}), shared_refs={axis_shared_reuse}"
            ),
            if !ax_ok {
                vec!["Detected adjacent axis failed bounds/monotonicity check".to_string()]
            } else {
                Vec::new()
            },
            EvidencePayloadDescriptor {
                dimension: ConfidenceDimension::AxisIdentification,
                polarity: if ax_ok {
                    EvidencePolarity::Supports
                } else {
                    EvidencePolarity::Contradicts
                },
                addr_range: None,
                rows_cols: Some((table.rows, table.cols)),
                layout_tag: None,
                axis_tag: Some("blind_axis".to_string()),
                dtype: None,
                endian: None,
                signed_tag: None,
                equation: None,
                unit: None,
                semantic_label: None,
                extra_detail: None,
            },
            Some(rom_ref_str.clone()),
            None,
        ));
    }

    store.insert_record(make_evidence(
        format!("map:{map_id}:dtype"),
        "blind_dtype",
        &table.detector_source,
        &rom_artifact,
        &canonical_map_key,
        ConfidenceDimension::DataType,
        if !non_finite_cell && matches!(elem_bytes, 1 | 2 | 4) {
            EvidencePolarity::Supports
        } else {
            EvidencePolarity::Contradicts
        },
        SourceAuthorityTier::TierB,
        TechnicalReproducibility::HeuristicAutomated,
        EvidenceOrigin::AutoInferred,
        "blind_v2::dtype_inference",
        VerificationStatus::Unverified,
        vec![blind_span_root.clone()],
        Vec::new(),
        false,
        if !non_finite_cell
            && matches!(elem_bytes, 1 | 2 | 4)
            && !dtype_ambiguous
            && !packed_bitfield
            && !unaligned_width
        {
            DimensionConfidence::Probable
        } else {
            DimensionConfidence::WeakEvidence
        },
        format!("Blind dtype {dtype:?} ({}-bit)", table.cell_bits),
        if !non_finite_cell && matches!(elem_bytes, 1 | 2 | 4) {
            Vec::new()
        } else {
            vec!["Invalid element width or non-finite cell".to_string()]
        },
        EvidencePayloadDescriptor {
            dimension: ConfidenceDimension::DataType,
            polarity: EvidencePolarity::Supports,
            addr_range: Some((table.address, byte_end)),
            rows_cols: None,
            layout_tag: None,
            axis_tag: None,
            dtype: Some(dtype),
            endian: Some(endian),
            signed_tag: Some(table.is_signed),
            equation: None,
            unit: None,
            semantic_label: None,
            extra_detail: None,
        },
        Some(rom_ref_str.clone()),
        None,
    ));

    store.insert_record(make_evidence(
        format!("map:{map_id}:endian"),
        "blind_endianness",
        &table.detector_source,
        &rom_artifact,
        &canonical_map_key,
        ConfidenceDimension::SignednessEndianness,
        EvidencePolarity::Supports,
        SourceAuthorityTier::TierB,
        TechnicalReproducibility::HeuristicAutomated,
        EvidenceOrigin::AutoInferred,
        "blind_v2::auto_endian",
        VerificationStatus::Unverified,
        vec![blind_span_root.clone()],
        Vec::new(),
        false,
        if !endian_ambiguous && !signed_ambiguous {
            DimensionConfidence::Probable
        } else {
            DimensionConfidence::WeakEvidence
        },
        format!(
            "Auto-endian={endian:?}, signed={}{}{}",
            table.is_signed,
            if endian_ambiguous { " (competing endian smooth)" } else { "" },
            if signed_ambiguous { " (competing sign smooth)" } else { "" },
        ),
        Vec::new(),
        EvidencePayloadDescriptor {
            dimension: ConfidenceDimension::SignednessEndianness,
            polarity: EvidencePolarity::Supports,
            addr_range: None,
            rows_cols: None,
            layout_tag: None,
            axis_tag: None,
            dtype: Some(dtype),
            endian: Some(endian),
            signed_tag: Some(table.is_signed),
            equation: None,
            unit: None,
            semantic_label: None,
            extra_detail: None,
        },
        Some(rom_ref_str.clone()),
        None,
    ));

    // ConversionScaling & SemanticClassification (honest heuristic vs matched rule)
    let cls_ambiguous = classification.is_some_and(|c| c.status == ClassificationStatus::Ambiguous);
    let cls_conflict = classification.is_some_and(|c| {
        c.status == ClassificationStatus::Conflict || (!cls_ambiguous && !c.conflicts.is_empty())
    });
    let mcu_rule_contradicted = !rule_mcu_arches.is_empty()
        && rule_mcu_arches.iter().any(|req| {
            ctx.mcu_assessment.verification_state == McuArchVerificationState::ContradictsFamily
                || ctx.mcu_assessment.hypotheses.iter().any(|h| {
                    h.status == HypothesisStatus::Contradicted
                        && h.hypothesis_arch
                            .to_ascii_lowercase()
                            .contains(&format!("{req:?}").to_ascii_lowercase())
                })
        });
    let is_flat_unused = table.is_flat
        || classification
            .is_some_and(|c| c.category == "Unused & Flat" || c.rule_id == "flat_unused_table");

    if let Some(cls) = classification {
        let sem_pol = if cls_conflict || mcu_rule_contradicted {
            EvidencePolarity::Contradicts
        } else {
            EvidencePolarity::Supports
        };
        let sem_cap = if cls.specificity_tier >= SpecificityTier::EcuFamily
            && !is_flat_unused
            && !cls_ambiguous
        {
            DimensionConfidence::Probable
        } else {
            DimensionConfidence::WeakEvidence
        };
        store.insert_record(make_evidence(
            format!("map:{map_id}:semantic_rule"),
            "map_classifier_rule",
            "map_classifier_strict",
            &rom_artifact,
            &canonical_map_key,
            ConfidenceDimension::SemanticClassification,
            sem_pol,
            SourceAuthorityTier::TierB,
            TechnicalReproducibility::DeterministicStructural,
            EvidenceOrigin::AutoInferred,
            &format!("rule:{}", cls.rule_id),
            if sem_pol == EvidencePolarity::Supports {
                VerificationStatus::CheckedValid
            } else {
                VerificationStatus::CheckedFailed
            },
            vec![blind_span_root.clone()],
            Vec::new(),
            is_flat_unused || cls.specificity_tier < SpecificityTier::EcuFamily,
            sem_cap,
            format!(
                "Rule '{}' ({}, tier={:?}, status={:?})",
                cls.rule_id, cls.role_name, cls.specificity_tier, cls.status
            ),
            cls.conflicts.clone(),
            EvidencePayloadDescriptor {
                dimension: ConfidenceDimension::SemanticClassification,
                polarity: sem_pol,
                addr_range: Some((table.address, byte_end)),
                rows_cols: Some((table.rows, table.cols)),
                layout_tag: None,
                axis_tag: None,
                dtype: None,
                endian: None,
                signed_tag: None,
                equation: Some(cls.equation.clone()),
                unit: Some(cls.unit.clone()),
                semantic_label: Some(cls.role_name.clone()),
                extra_detail: Some(cls.specificity_tier.as_str().to_string()),
            },
            Some(rom_ref_str.clone()),
            None,
        ));
    }

    store.insert_record(make_evidence(
        format!("map:{map_id}:scaling"),
        "blind_scaling",
        if classification.is_some() {
            "map_classifier_strict"
        } else {
            "blind_automap::suggest_scaling"
        },
        &rom_artifact,
        &canonical_map_key,
        ConfidenceDimension::ConversionScaling,
        if bad_scaling {
            EvidencePolarity::Contradicts
        } else {
            EvidencePolarity::Supports
        },
        SourceAuthorityTier::TierB,
        TechnicalReproducibility::HeuristicAutomated,
        EvidenceOrigin::AutoInferred,
        "scaling_check",
        if classification.is_some() && !is_flat_unused && !bad_scaling {
            VerificationStatus::CheckedValid
        } else {
            VerificationStatus::Unverified
        },
        vec![blind_span_root],
        Vec::new(),
        true,
        if classification.is_some_and(|c| c.specificity_tier >= SpecificityTier::EcuFamily)
            && !scaling_is_heuristic
        {
            DimensionConfidence::Probable
        } else {
            DimensionConfidence::WeakEvidence
        },
        format!(
            "Scaling proposal '{}'{}",
            scaling_eq,
            if scaling_is_heuristic
                || classification.is_none_or(|c| c.specificity_tier < SpecificityTier::EcuFamily)
            {
                " (bare-ROM numeric heuristic only)"
            } else {
                ""
            }
        ),
        if bad_scaling {
            vec!["Non-finite blind scaling expression".to_string()]
        } else {
            Vec::new()
        },
        EvidencePayloadDescriptor {
            dimension: ConfidenceDimension::ConversionScaling,
            polarity: if bad_scaling {
                EvidencePolarity::Contradicts
            } else {
                EvidencePolarity::Supports
            },
            addr_range: None,
            rows_cols: None,
            layout_tag: None,
            axis_tag: None,
            dtype: None,
            endian: None,
            signed_tag: None,
            equation: Some(scaling_eq.to_string()),
            unit: None,
            semantic_label: None,
            extra_detail: None,
        },
        Some(rom_ref_str),
        None,
    ));

    let profile = store.build_profile(canonical_map_key.clone());
    let rom_addr_src =
        store.independent_source_count(Some(&canonical_map_key), ConfidenceDimension::RomAddress);
    let direct_rom_address_sources = rom_addr_src.direct_independent_source_count;
    let conflicting_dimensions = contradicted_dimensions_of(&profile);

    // Check family/MCU compatibility for the blind rule (if rule declares McuArch).
    // A rule is compatible when one of its required arches matches either the
    // ROM's inferred arch *or* an arch independently corroborated by code xref.
    // The previous form compared the ROM's own inferred arch against xref, which
    // says nothing about what the rule requires — a rule demanding TriCore was
    // accepted on a SuperH ROM whenever xref agreed with the ROM.
    let inferred_arch = ctx.mcu_assessment.actual_architecture.inferred_arch;
    let mcu_compatible = rule_mcu_arches.is_empty()
        || (!mcu_rule_contradicted
            && rule_mcu_arches.iter().any(|rule_arch| {
                inferred_arch == Some(*rule_arch)
                    || ctx
                        .xref_report
                        .is_some_and(|x| mcu_arch_matches_cpu_arch(*rule_arch, x.arch))
            }));
    let layer3_ok = !cls_conflict && !mcu_rule_contradicted && mcu_compatible;

    let has_valid_axis = x_valid || y_valid;
    let (outcome, rule_id, rationale) = if !workspace_ok {
        (
            MapConfirmationOutcome::Contradicted,
            "M1_IDENTITY_OR_COMPAT_CONFLICT".to_string(),
            format!(
                "Workspace identity conflict: {}",
                ctx.identity_context.conflicts.join("; ")
            ),
        )
    } else if !layer2_ok {
        (
            MapConfirmationOutcome::Contradicted,
            "M2_STRUCTURAL_FAILURE".to_string(),
            "Blind candidate failed ROM bounds, protected BootVectors/BlankErased region, axis, or scaling check"
                .to_string(),
        )
    } else if !layer3_ok {
        (
            MapConfirmationOutcome::Contradicted,
            "M3_SEMANTIC_OR_MCU_CONFLICT".to_string(),
            "Semantic rule conflict or matched rule MCU requirement contradicted".to_string(),
        )
    } else if packed_bitfield || (dtype_ambiguous && endian_ambiguous && layout_ambiguous) {
        (
            MapConfirmationOutcome::Ambiguous,
            "M9_STRUCTURAL_AMBIGUITY_OR_BITFIELD".to_string(),
            if packed_bitfield {
                "Structural geometry matches discrete bitfield/flag block rather than confirmed calibration map"
                    .to_string()
            } else {
                "Competing layout, endianness, and datatype hypotheses remain unresolved"
                    .to_string()
            },
        )
    } else if cls_ambiguous {
        (
            MapConfirmationOutcome::Ambiguous,
            "M8_SEMANTIC_AMBIGUITY".to_string(),
            "Multiple competing semantic classification rules matched cleanly".to_string(),
        )
    } else if is_flat_unused || classification.is_none() {
        (
            MapConfirmationOutcome::Unknown,
            "M10_BLIND_FLAT_OR_UNMATCHED".to_string(),
            if is_flat_unused {
                "Constant/flat region excluded from active calibration proposals".to_string()
            } else {
                "Unmatched blind table lacks verified semantic & scaling identity".to_string()
            },
        )
    } else if let Some(cls) = classification {
        let is_family_or_higher = cls.specificity_tier >= SpecificityTier::EcuFamily
            && ctx.identity_context.identity_state == ClassifierIdentityState::Confirmed;
        if is_family_or_higher
            && has_valid_axis
            && (xref_independent_tier_ab || external_tier_ab)
            && direct_rom_address_sources >= 2
        {
            (
                MapConfirmationOutcome::ConfirmedMatch,
                "M4_CONFIRMED_EXACT_MATCH".to_string(),
                format!(
                    "Exact identity + family-tier rule '{}' ({}) corroborated by independent Tier B XREF/source",
                    cls.rule_id, cls.role_name
                ),
            )
        } else if ctx.identity_context.identity_state != ClassifierIdentityState::Confirmed {
            (
                MapConfirmationOutcome::Probable,
                "M6_STRONG_PROBABLE_IDENTITY_CAP".to_string(),
                format!(
                    "Blind proposal '{}' capped at Probable without Confirmed identity",
                    cls.role_name
                ),
            )
        } else {
            (
                MapConfirmationOutcome::Probable,
                "M5_BLIND_SHAPE_OR_UNCORROBORATED_PROBABLE".to_string(),
                format!(
                    "Blind classification '{}' ({:?}) hard-capped at Probable without independent Tier A/B corroboration",
                    cls.role_name, cls.specificity_tier
                ),
            )
        }
    } else {
        (
            MapConfirmationOutcome::Unknown,
            "M10_BLIND_FLAT_OR_UNMATCHED".to_string(),
            "Unmatched blind table".to_string(),
        )
    };

    let evidence_records = if ctx.include_evidence_records {
        store.records.values().cloned().collect()
    } else {
        Vec::new()
    };

    let report = MapConfirmationReport {
        map_id,
        map_name: table.label.clone(),
        canonical_map_key,
        address: table.address,
        rows: table.rows,
        cols: table.cols,
        outcome,
        decision_rule_id: rule_id,
        rationale,
        source_tier: SourceAuthorityTier::TierB,
        layer1_workspace_gate_ok: workspace_ok,
        layer2_structural_gate_ok: layer2_ok,
        layer3_semantic_gate_ok: layer3_ok,
        direct_rom_address_sources,
        conflicting_dimensions,
        xref_evidence: xref_rep.xref_class.map(|_| xref_rep),
        confidence_profile: profile,
        evidence_records,
    };
    (report, store)
}
