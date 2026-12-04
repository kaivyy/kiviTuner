//! Layer 1-4 per-map confirmation engine for definition-backed (XDF/A2L/DAMOS) items.

use kivi_defs::patch::{SignatureEvaluation, SignatureRequirement};

use crate::confidence_provenance::{
    sha256_hex, ArtifactKind, CanonicalMapDeclarationKey, CanonicalScalingKey, ConfidenceDimension,
    DimensionConfidence, EvidenceOrigin, EvidencePayloadDescriptor, EvidencePolarity,
    EvidenceRelation, EvidenceStore, OriginArtifact, SignalRoot, SourceAuthorityTier,
    TechnicalReproducibility, VerificationStatus,
};
use crate::definition_compatibility::{
    check_scaling_validity, AxisOriginClass, DefinitionCompatibilityGrade, ItemAxisOutcome,
};
use crate::map_classifier::expected_mcu_arches_for_family;
use crate::mcu_arch::McuArch;
use crate::rom_identity::IdentityStatus;

use super::evidence::{
    add_workspace_identity_and_mcu_evidence, axis_key_from_compat, contradicted_dimensions_of,
    dtype_from_bits, endian_of, is_generic_map_label, make_evidence, tier_default_cap,
};
use super::types::{
    DefinitionConfirmationContext, DefinitionMapItemSpec, MapConfirmationOutcome,
    MapConfirmationReport, RomXrefEvidenceClass,
};
use super::xref::{assess_rom_xref_for_map, record_rom_xref_evidence};

fn check_definition_missing_required_axes(spec: &DefinitionMapItemSpec) -> bool {
    let a = &spec.assessment;
    if !a.is_multi_cell {
        return false;
    }
    let has_checked_or_virtual = |out_opt: Option<&ItemAxisOutcome>| {
        out_opt.is_some_and(|o| o.rom_valid || (o.virtual_checked && o.virtual_valid))
    };
    !has_checked_or_virtual(a.x_axis_outcome.as_ref())
        && !has_checked_or_virtual(a.y_axis_outcome.as_ref())
        && a.x_axis_outcome
            .as_ref()
            .is_none_or(|o| o.missing || o.origin == AxisOriginClass::UnresolvedLinked)
        && a.y_axis_outcome
            .as_ref()
            .is_none_or(|o| o.missing || o.origin == AxisOriginClass::UnresolvedLinked)
}

/// Evaluates ONE definition-backed map cleanly with a per-map isolated [`EvidenceStore`] & [`ConfidenceProfile`].
pub fn evaluate_definition_map_confirmation(
    item: &DefinitionMapItemSpec,
    ctx: &DefinitionConfirmationContext<'_>,
) -> (MapConfirmationReport, EvidenceStore) {
    let a = &item.assessment;
    let rom_ref_str = if ctx.rom_sha256.is_empty() {
        "rom:memory".to_string()
    } else {
        format!("rom:{}", ctx.rom_sha256)
    };
    let def_ref_str = format!("{}@{}", ctx.definition_label, ctx.definition_sha256);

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
    let def_artifact = OriginArtifact {
        artifact_id: format!("def:{}", sha256_hex(def_ref_str.as_bytes())),
        artifact_kind: ctx.definition_kind,
        source_ref: ctx.definition_label.to_string(),
        source_dataset_id: None,
        source_sha256: (!ctx.definition_sha256.is_empty())
            .then(|| ctx.definition_sha256.to_string()),
        normalized_content_sha256: (!ctx.definition_sha256.is_empty())
            .then(|| ctx.definition_sha256.to_string()),
        content_hash_available: !ctx.definition_sha256.is_empty(),
        observed_timestamp: None,
        timestamp_is_cryptographic_proof: false,
    };

    let dtype = dtype_from_bits((item.elem_bytes * 8) as u16, item.is_signed, item.is_float);
    let endian = endian_of(item.little_endian);
    let canonical_key_obj = CanonicalMapDeclarationKey {
        definition_digest: if let Some(var) = item.variant_discriminator.as_ref() {
            format!("{}:{var}", def_artifact.artifact_id)
        } else {
            def_artifact.artifact_id.clone()
        },
        translated_rom_address: a.address,
        rows: a.rows,
        cols: a.cols,
        dtype,
        endian,
        column_major: item.column_major,
        major_stride_bits: item.major_stride_bits,
        minor_stride_bits: item.minor_stride_bits,
        x_axis_key: item.x_axis_meta.as_ref().map(axis_key_from_compat),
        y_axis_key: item.y_axis_meta.as_ref().map(axis_key_from_compat),
        scaling_key: CanonicalScalingKey {
            equation: item.scaling_equation.clone(),
            unit: item.scaling_unit.clone(),
            decimals: item.decimals,
        },
    };
    let canonical_map_key = format!("map:{}", canonical_key_obj.canonical_digest());
    let span_bytes = a.byte_span_end.saturating_sub(a.address).max(
        a.rows
            .saturating_mul(a.cols)
            .saturating_mul(item.elem_bytes.max(1)),
    );

    let mut store = EvidenceStore::new();
    store.register_artifact(rom_artifact.clone());
    store.register_artifact(def_artifact.clone());

    let matched_rule_arches: Vec<McuArch> = item
        .expected_family_hint
        .as_deref()
        .and_then(expected_mcu_arches_for_family)
        .map(|s| s.to_vec())
        .unwrap_or_default();

    let (workspace_ok, _id_conflicts) = add_workspace_identity_and_mcu_evidence(
        &mut store,
        &canonical_map_key,
        &a.id,
        &rom_artifact,
        Some(&def_artifact),
        Some(&ctx.compat_report.identity),
        None,
        ctx.mcu_assessment,
        &matched_rule_arches,
        Some(ctx.compat_report.grade),
        Some(&rom_ref_str),
        Some(&def_ref_str),
    );

    let def_spec_root = SignalRoot::DefinitionMapSpec {
        artifact_id: def_artifact.artifact_id.clone(),
        canonical_decl_key: canonical_map_key.clone(),
    };

    // Layer 2: RomAddress (definition + optional independent XREF + optional peers)
    let def_addr_id = format!("map:{}:rom_addr_def", a.id);
    let (addr_pol, addr_ver, addr_contrad) =
        if !a.in_rom || a.overlaps_code_or_vectors || a.is_blank_erased {
            (
                EvidencePolarity::Contradicts,
                VerificationStatus::CheckedFailed,
                vec![a.reasons.join("; ")],
            )
        } else {
            (
                EvidencePolarity::Supports,
                VerificationStatus::CheckedValid,
                Vec::new(),
            )
        };
    store.insert_record(make_evidence(
        def_addr_id.clone(),
        "definition_map_address",
        "definition_compatibility",
        &def_artifact,
        &canonical_map_key,
        ConfidenceDimension::RomAddress,
        addr_pol,
        ctx.source_tier,
        TechnicalReproducibility::DeterministicStructural,
        EvidenceOrigin::ManualReviewed,
        "definition_compatibility::rom_projection",
        addr_ver,
        vec![def_spec_root.clone()],
        Vec::new(),
        false,
        tier_default_cap(ctx.source_tier),
        format!(
            "Definition places '{}' at 0x{:06X} ({}x{})",
            a.name, a.address, a.rows, a.cols
        ),
        addr_contrad,
        EvidencePayloadDescriptor {
            dimension: ConfidenceDimension::RomAddress,
            polarity: addr_pol,
            addr_range: Some((a.address, a.address.saturating_add(span_bytes))),
            rows_cols: Some((a.rows, a.cols)),
            layout_tag: None,
            axis_tag: None,
            dtype: Some(dtype),
            endian: Some(endian),
            signed_tag: Some(item.is_signed),
            equation: Some(item.scaling_equation.clone()),
            unit: Some(item.scaling_unit.clone()),
            semantic_label: Some(a.name.clone()),
            extra_detail: item.variant_discriminator.clone(),
        },
        Some(rom_ref_str.clone()),
        Some(def_ref_str.clone()),
    ));

    // Attach peer sources on RomAddress (respecting PotentialSharedUpstream e.g. XDF+DAMOS DS-18/DS-19!)
    let mut has_orthogonal_tier_ab_peer = false;
    let mut has_shared_upstream_with_peer = false;
    for (pidx, peer) in ctx.peers.iter().enumerate() {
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

        let implied_shared_xdf_damos = (ctx.definition_kind == ArtifactKind::DefinitionXdf
            && ctx.source_tier == SourceAuthorityTier::TierC
            && matches!(
                peer.artifact_kind,
                ArtifactKind::DefinitionDamos | ArtifactKind::DefinitionA2l
            ))
            || (peer.artifact_kind == ArtifactKind::DefinitionXdf
                && peer.source_tier == SourceAuthorityTier::TierC
                && matches!(
                    ctx.definition_kind,
                    ArtifactKind::DefinitionDamos | ArtifactKind::DefinitionA2l
                ));

        let assumption_opt = peer.shared_upstream_assumption.clone().or_else(|| {
            (!peer.proven_independent_from_primary && implied_shared_xdf_damos).then(|| {
                "Community XDF and DAMOS/A2L commonly share upstream calibration address origins"
                    .to_string()
            })
        });

        let mut relations = Vec::new();
        if let Some(ref assumption) = assumption_opt {
            has_shared_upstream_with_peer = true;
            relations.push(EvidenceRelation::PotentialSharedUpstream {
                peer_evidence_id: def_addr_id.clone(),
                assumption: assumption.clone(),
            });
        } else if matches!(
            peer.source_tier,
            SourceAuthorityTier::TierA | SourceAuthorityTier::TierB
        ) && a.in_rom
            && !a.overlaps_code_or_vectors
            && !a.is_blank_erased
        {
            has_orthogonal_tier_ab_peer = true;
        }

        store.insert_record(make_evidence(
            format!("map:{}:peer_rom_addr:{pidx}", a.id),
            "peer_rom_address",
            &peer.artifact_id,
            &peer_art,
            &canonical_map_key,
            ConfidenceDimension::RomAddress,
            EvidencePolarity::Supports,
            peer.source_tier,
            TechnicalReproducibility::DeterministicStructural,
            EvidenceOrigin::ManualReviewed,
            "peer_source_cross_check",
            if a.in_rom && !a.overlaps_code_or_vectors && !a.is_blank_erased {
                VerificationStatus::CheckedValid
            } else {
                VerificationStatus::Unverified
            },
            vec![peer.signal_root.clone()],
            relations,
            false,
            tier_default_cap(peer.source_tier),
            format!(
                "Peer source '{}' locates '{}' at 0x{:06X}",
                peer.source_ref, a.name, a.address
            ),
            Vec::new(),
            EvidencePayloadDescriptor {
                dimension: ConfidenceDimension::RomAddress,
                polarity: EvidencePolarity::Supports,
                addr_range: Some((a.address, a.address.saturating_add(span_bytes))),
                rows_cols: Some((a.rows, a.cols)),
                layout_tag: None,
                axis_tag: None,
                dtype: None,
                endian: None,
                signed_tag: None,
                equation: None,
                unit: None,
                semantic_label: Some(a.name.clone()),
                extra_detail: peer.assumes_cpu_endian_base.clone(),
            },
            Some(rom_ref_str.clone()),
            Some(peer.source_ref.clone()),
        ));
    }

    // Optional ROM XREF assessment
    let xref_rep = assess_rom_xref_for_map(
        a.address,
        span_bytes,
        item.elem_bytes,
        ctx.rom_len,
        &ctx.xref_ctx,
    );
    if xref_rep.xref_class.is_some() {
        record_rom_xref_evidence(
            &mut store,
            &a.id,
            &canonical_map_key,
            &rom_artifact,
            &xref_rep,
            Some(&def_addr_id),
            None,
            a.address,
            span_bytes,
            &canonical_map_key,
            Some(&rom_ref_str),
        );
    }
    let xref_independent_tier_ab = xref_rep
        .xref_class
        .is_some_and(RomXrefEvidenceClass::enters_independent_rom_address_count);

    // Remaining Layer 2 dimensions
    let dim_ok = a.rows >= 1 && a.cols >= 1 && a.in_rom && !a.bad_dtype_or_scaling;
    store.insert_record(make_evidence(
        format!("map:{}:data_dims", a.id),
        "data_dimensions",
        "definition_compatibility",
        &def_artifact,
        &canonical_map_key,
        ConfidenceDimension::DataDimensions,
        if dim_ok {
            EvidencePolarity::Supports
        } else {
            EvidencePolarity::Contradicts
        },
        ctx.source_tier,
        TechnicalReproducibility::DeterministicStructural,
        EvidenceOrigin::AutoInferred,
        "definition_compatibility::bounds_check",
        if dim_ok {
            VerificationStatus::CheckedValid
        } else {
            VerificationStatus::CheckedFailed
        },
        vec![SignalRoot::RomByteSpan {
            artifact_id: rom_artifact.artifact_id.clone(),
            start: a.address,
            end: a.address.saturating_add(span_bytes.max(1)),
            tag: "def_dims".to_string(),
        }],
        Vec::new(),
        false,
        DimensionConfidence::Probable,
        format!("{}x{} map bounds valid={dim_ok}", a.rows, a.cols),
        if dim_ok {
            Vec::new()
        } else {
            a.reasons.clone()
        },
        EvidencePayloadDescriptor {
            dimension: ConfidenceDimension::DataDimensions,
            polarity: if dim_ok {
                EvidencePolarity::Supports
            } else {
                EvidencePolarity::Contradicts
            },
            addr_range: Some((a.address, a.address.saturating_add(span_bytes))),
            rows_cols: Some((a.rows, a.cols)),
            layout_tag: None,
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
        Some(def_ref_str.clone()),
    ));

    let layout_ok =
        a.in_rom && !a.overlaps_code_or_vectors && !a.is_blank_erased && !a.bad_dtype_or_scaling;
    let layout_reason = if a.overlaps_code_or_vectors {
        format!("Overlaps protected region {:?}", a.overlapping_region)
    } else if a.is_blank_erased {
        "Resides in blank/erased flash (0xFF / dead 0x00)".to_string()
    } else if !a.in_rom {
        "Projected footprint lies out of ROM bounds".to_string()
    } else if a.is_smooth {
        format!(
            "Calibration region non-blank & smooth (roughness={:?})",
            a.roughness
        )
    } else {
        "Calibration region non-CODE non-Blank".to_string()
    };
    store.insert_record(make_evidence(
        format!("map:{}:data_layout", a.id),
        "data_layout",
        "rom_memory_map",
        &rom_artifact,
        &canonical_map_key,
        ConfidenceDimension::DataLayout,
        if layout_ok {
            EvidencePolarity::Supports
        } else {
            EvidencePolarity::Contradicts
        },
        SourceAuthorityTier::TierA,
        TechnicalReproducibility::DeterministicStructural,
        EvidenceOrigin::AutoInferred,
        "rom_memory_map::layout",
        if layout_ok {
            VerificationStatus::CheckedValid
        } else {
            VerificationStatus::CheckedFailed
        },
        vec![SignalRoot::MemoryRegionPartition {
            artifact_id: rom_artifact.artifact_id.clone(),
            region_kind: format!("{:?}", a.overlapping_region),
        }],
        Vec::new(),
        false,
        if a.is_smooth {
            DimensionConfidence::Verified
        } else {
            DimensionConfidence::Probable
        },
        layout_reason.clone(),
        if layout_ok {
            Vec::new()
        } else {
            vec![layout_reason]
        },
        EvidencePayloadDescriptor {
            dimension: ConfidenceDimension::DataLayout,
            polarity: if layout_ok {
                EvidencePolarity::Supports
            } else {
                EvidencePolarity::Contradicts
            },
            addr_range: Some((a.address, a.byte_span_end)),
            rows_cols: Some((a.rows, a.cols)),
            layout_tag: Some(format!("smooth={}", a.is_smooth)),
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
        Some(def_ref_str.clone()),
    ));

    let missing_required_axes = check_definition_missing_required_axes(item);
    let (ax_pol, ax_ver, ax_cap, ax_desc) = if a.failed_axis {
        (
            EvidencePolarity::Contradicts,
            VerificationStatus::CheckedFailed,
            DimensionConfidence::Contradicted,
            "Checked ROM or virtual axis failed validity gate".to_string(),
        )
    } else if !a.is_multi_cell {
        (
            EvidencePolarity::Supports,
            VerificationStatus::CheckedValid,
            DimensionConfidence::Verified,
            "1x1 scalar does not require axes".to_string(),
        )
    } else if missing_required_axes {
        (
            EvidencePolarity::Neutral,
            VerificationStatus::NotEvaluated,
            DimensionConfidence::Unknown,
            "Multi-cell map missing required axis declarations".to_string(),
        )
    } else {
        let rom_valid_any = [a.x_axis_outcome.as_ref(), a.y_axis_outcome.as_ref()]
            .into_iter()
            .flatten()
            .any(|o| o.rom_checked && o.rom_valid);
        (
            EvidencePolarity::Supports,
            if rom_valid_any {
                VerificationStatus::CheckedValid
            } else {
                VerificationStatus::Unverified
            },
            if rom_valid_any {
                DimensionConfidence::Verified
            } else {
                DimensionConfidence::Probable
            },
            if rom_valid_any {
                "ROM-backed monotonic axis verified".to_string()
            } else {
                "Virtual/fixed definition axis present".to_string()
            },
        )
    };
    if ax_pol != EvidencePolarity::Neutral {
        store.insert_record(make_evidence(
            format!("map:{}:axis_id", a.id),
            "axis_identification",
            "definition_compatibility",
            &def_artifact,
            &canonical_map_key,
            ConfidenceDimension::AxisIdentification,
            ax_pol,
            if a.x_axis_outcome.as_ref().is_some_and(|o| o.rom_valid)
                || a.y_axis_outcome.as_ref().is_some_and(|o| o.rom_valid)
            {
                SourceAuthorityTier::TierA
            } else {
                ctx.source_tier
            },
            TechnicalReproducibility::DeterministicStructural,
            EvidenceOrigin::AutoInferred,
            "definition_compatibility::axis_check",
            ax_ver,
            vec![def_spec_root.clone()],
            Vec::new(),
            false,
            ax_cap,
            ax_desc.clone(),
            if ax_pol == EvidencePolarity::Contradicts {
                vec![ax_desc]
            } else {
                Vec::new()
            },
            EvidencePayloadDescriptor {
                dimension: ConfidenceDimension::AxisIdentification,
                polarity: ax_pol,
                addr_range: Some((a.address, a.byte_span_end)),
                rows_cols: Some((a.rows, a.cols)),
                layout_tag: None,
                axis_tag: Some("axis".to_string()),
                dtype: None,
                endian: None,
                signed_tag: None,
                equation: None,
                unit: None,
                semantic_label: None,
                extra_detail: None,
            },
            Some(rom_ref_str.clone()),
            Some(def_ref_str.clone()),
        ));
    }

    // DataType & SignednessEndianness
    let dtype_ok = matches!(item.elem_bytes, 1 | 2 | 4) && !a.bad_dtype_or_scaling;
    store.insert_record(make_evidence(
        format!("map:{}:dtype", a.id),
        "data_type",
        "definition_compatibility",
        &def_artifact,
        &canonical_map_key,
        ConfidenceDimension::DataType,
        if dtype_ok {
            EvidencePolarity::Supports
        } else {
            EvidencePolarity::Contradicts
        },
        ctx.source_tier,
        TechnicalReproducibility::DeterministicStructural,
        EvidenceOrigin::AutoInferred,
        "dtype_decoder_check",
        if dtype_ok {
            VerificationStatus::CheckedValid
        } else {
            VerificationStatus::CheckedFailed
        },
        vec![def_spec_root.clone()],
        Vec::new(),
        false,
        tier_default_cap(ctx.source_tier),
        format!("DType {dtype:?} ({} B) valid={dtype_ok}", item.elem_bytes),
        if dtype_ok {
            Vec::new()
        } else {
            vec!["Invalid element byte width or non-finite cell".to_string()]
        },
        EvidencePayloadDescriptor {
            dimension: ConfidenceDimension::DataType,
            polarity: if dtype_ok {
                EvidencePolarity::Supports
            } else {
                EvidencePolarity::Contradicts
            },
            addr_range: Some((a.address, a.byte_span_end)),
            rows_cols: None,
            layout_tag: None,
            axis_tag: None,
            dtype: Some(dtype),
            endian: Some(endian),
            signed_tag: Some(item.is_signed),
            equation: None,
            unit: None,
            semantic_label: None,
            extra_detail: None,
        },
        Some(rom_ref_str.clone()),
        Some(def_ref_str.clone()),
    ));

    let endian_ok = !item.endian_conflict && dtype_ok;
    store.insert_record(make_evidence(
        format!("map:{}:endian", a.id),
        "signedness_endianness",
        "definition_compatibility",
        &def_artifact,
        &canonical_map_key,
        ConfidenceDimension::SignednessEndianness,
        if endian_ok {
            EvidencePolarity::Supports
        } else {
            EvidencePolarity::Contradicts
        },
        ctx.source_tier,
        TechnicalReproducibility::DeterministicStructural,
        EvidenceOrigin::AutoInferred,
        "endian_signedness_check",
        if endian_ok {
            VerificationStatus::CheckedValid
        } else {
            VerificationStatus::CheckedFailed
        },
        vec![def_spec_root.clone()],
        Vec::new(),
        false,
        if a.is_smooth {
            DimensionConfidence::Probable
        } else {
            DimensionConfidence::WeakEvidence
        },
        format!("Endian={endian:?}, signed={}", item.is_signed),
        if endian_ok {
            Vec::new()
        } else {
            vec!["Endianness or signedness conflict".to_string()]
        },
        EvidencePayloadDescriptor {
            dimension: ConfidenceDimension::SignednessEndianness,
            polarity: if endian_ok {
                EvidencePolarity::Supports
            } else {
                EvidencePolarity::Contradicts
            },
            addr_range: None,
            rows_cols: None,
            layout_tag: None,
            axis_tag: None,
            dtype: Some(dtype),
            endian: Some(endian),
            signed_tag: Some(item.is_signed),
            equation: None,
            unit: None,
            semantic_label: None,
            extra_detail: None,
        },
        Some(rom_ref_str.clone()),
        Some(def_ref_str.clone()),
    ));

    // ConversionScaling & SemanticClassification
    let scaling_ok =
        !a.bad_dtype_or_scaling && check_scaling_validity(&item.scaling_equation, None);
    let scaling_explicit =
        !item.scaling_equation.trim().is_empty() || !item.scaling_unit.trim().is_empty();
    store.insert_record(make_evidence(
        format!("map:{}:scaling", a.id),
        "conversion_scaling",
        "definition_scaling",
        &def_artifact,
        &canonical_map_key,
        ConfidenceDimension::ConversionScaling,
        if scaling_ok {
            EvidencePolarity::Supports
        } else {
            EvidencePolarity::Contradicts
        },
        ctx.source_tier,
        TechnicalReproducibility::DeterministicStructural,
        EvidenceOrigin::ManualReviewed,
        "kivi_defs::expr::evaluate_scaling",
        if scaling_ok {
            VerificationStatus::CheckedValid
        } else {
            VerificationStatus::CheckedFailed
        },
        vec![def_spec_root.clone()],
        Vec::new(),
        false,
        if scaling_ok && scaling_explicit {
            tier_default_cap(ctx.source_tier)
        } else if scaling_ok {
            DimensionConfidence::Probable
        } else {
            DimensionConfidence::Contradicted
        },
        format!(
            "Scaling eq='{}' unit='{}' valid={scaling_ok}",
            item.scaling_equation, item.scaling_unit
        ),
        if scaling_ok {
            Vec::new()
        } else {
            vec!["Invalid/non-finite conversion scaling".to_string()]
        },
        EvidencePayloadDescriptor {
            dimension: ConfidenceDimension::ConversionScaling,
            polarity: if scaling_ok {
                EvidencePolarity::Supports
            } else {
                EvidencePolarity::Contradicts
            },
            addr_range: None,
            rows_cols: None,
            layout_tag: None,
            axis_tag: None,
            dtype: None,
            endian: None,
            signed_tag: None,
            equation: Some(item.scaling_equation.clone()),
            unit: Some(item.scaling_unit.clone()),
            semantic_label: None,
            extra_detail: None,
        },
        Some(rom_ref_str.clone()),
        Some(def_ref_str.clone()),
    ));

    let generic_label = is_generic_map_label(&a.name);
    let sem_pol = if item.semantic_conflict {
        EvidencePolarity::Contradicts
    } else if !generic_label {
        EvidencePolarity::Supports
    } else {
        EvidencePolarity::Neutral
    };
    if sem_pol != EvidencePolarity::Neutral {
        store.insert_record(make_evidence(
            format!("map:{}:semantic", a.id),
            "definition_semantic_symbol",
            "definition_symbol",
            &def_artifact,
            &canonical_map_key,
            ConfidenceDimension::SemanticClassification,
            sem_pol,
            ctx.source_tier,
            TechnicalReproducibility::DeterministicStructural,
            EvidenceOrigin::ManualReviewed,
            "definition_symbol_name",
            if sem_pol == EvidencePolarity::Supports {
                VerificationStatus::CheckedValid
            } else {
                VerificationStatus::CheckedFailed
            },
            vec![def_spec_root],
            Vec::new(),
            false,
            tier_default_cap(ctx.source_tier),
            format!("Definition symbol '{}' ({:?})", a.name, ctx.source_tier),
            if item.semantic_conflict {
                vec!["Semantic role conflict on definition symbol".to_string()]
            } else {
                Vec::new()
            },
            EvidencePayloadDescriptor {
                dimension: ConfidenceDimension::SemanticClassification,
                polarity: sem_pol,
                addr_range: None,
                rows_cols: None,
                layout_tag: None,
                axis_tag: None,
                dtype: None,
                endian: None,
                signed_tag: None,
                equation: None,
                unit: None,
                semantic_label: Some(a.name.clone()),
                extra_detail: None,
            },
            Some(rom_ref_str),
            Some(def_ref_str),
        ));
    }

    let profile = store.build_profile(canonical_map_key.clone());
    let rom_addr_src =
        store.independent_source_count(Some(&canonical_map_key), ConfidenceDimension::RomAddress);
    let direct_rom_address_sources = rom_addr_src.direct_independent_source_count;
    let conflicting_dimensions = contradicted_dimensions_of(&profile);

    let layer2_ok = a.in_rom
        && !a.overlaps_code_or_vectors
        && !a.is_blank_erased
        && !a.failed_axis
        && !a.bad_dtype_or_scaling
        && !item.endian_conflict;
    let family_contradiction = item.expected_family_hint.as_ref().is_some_and(|hint| {
        !ctx.compat_report.identity.rom_tokens.is_empty()
            && ctx.compat_report.identity.rom_tokens.iter().all(|rid| {
                !rid.to_ascii_lowercase()
                    .contains(&hint.to_ascii_lowercase())
            })
            && ctx.compat_report.identity.status == IdentityStatus::Confirmed
    });
    let mcu_rule_contradiction = profile
        .dimensions
        .get(&ConfidenceDimension::McuArchitecture)
        .is_some_and(|e| e.confidence == DimensionConfidence::Contradicted);
    let layer3_ok = !item.semantic_conflict && !mcu_rule_contradiction && !family_contradiction;

    // Deterministic M1..M10 Priority Decision Table
    let has_sig_required_ok = ctx.compat_report.signature.requirement
        != SignatureRequirement::Required
        || ctx.compat_report.signature.evaluation == SignatureEvaluation::Matched;
    let can_tier_ab_confirm = matches!(
        ctx.source_tier,
        SourceAuthorityTier::TierA | SourceAuthorityTier::TierB
    ) || (ctx.source_tier == SourceAuthorityTier::TierC
        && !has_shared_upstream_with_peer
        && (has_orthogonal_tier_ab_peer || xref_independent_tier_ab));

    let (outcome, rule_id, rationale) = if !workspace_ok {
        (
            MapConfirmationOutcome::Contradicted,
            "M1_IDENTITY_OR_COMPAT_CONFLICT".to_string(),
            format!(
                "Workspace blocked: identity={:?}, compatibility={:?}",
                ctx.compat_report.identity.status, ctx.compat_report.grade
            ),
        )
    } else if !layer2_ok {
        (
            MapConfirmationOutcome::Contradicted,
            "M2_STRUCTURAL_FAILURE".to_string(),
            format!(
                "Per-map Layer 2 structural defect isolated to '{}': {}",
                a.name,
                a.reasons.join("; ")
            ),
        )
    } else if !layer3_ok {
        (
            MapConfirmationOutcome::Contradicted,
            "M3_SEMANTIC_OR_MCU_CONFLICT".to_string(),
            "Map semantic rule or MCU requirement contradicted by ROM identity/hardware assessment"
                .to_string(),
        )
    } else if matches!(
        ctx.compat_report.grade,
        DefinitionCompatibilityGrade::PartialCompatibility
            | DefinitionCompatibilityGrade::AmbiguousCompatibility
    ) {
        (
            MapConfirmationOutcome::Ambiguous,
            "M7_WORKSPACE_PARTIAL_OR_AMBIGUOUS".to_string(),
            format!(
                "Workspace compatibility grade {:?} prevents confirmation despite locally clean bytes",
                ctx.compat_report.grade
            ),
        )
    } else if item.competing_interpretation_ambiguous || ctx.competing_unresolved_variant_tokens {
        (
            MapConfirmationOutcome::Ambiguous,
            "M8_SEMANTIC_AMBIGUITY".to_string(),
            "Competing unresolved variant tokens or multiple map interpretations at target"
                .to_string(),
        )
    } else if ctx.compat_report.grade == DefinitionCompatibilityGrade::InsufficientEvidence
        || (missing_required_axes && generic_label && !scaling_explicit)
    {
        (
            MapConfirmationOutcome::Unknown,
            "M9_INSUFFICIENT_OR_MISSING_AXIS".to_string(),
            "Insufficient workspace evidence or missing required axes without semantic/scaling support"
                .to_string(),
        )
    } else if missing_required_axes {
        (
            MapConfirmationOutcome::Unknown,
            "M9_MISSING_MULTI_CELL_AXES".to_string(),
            format!(
                "Multi-cell map '{}' ({}x{}) is missing required axis identification",
                a.name, a.rows, a.cols
            ),
        )
    } else if ctx.compat_report.grade == DefinitionCompatibilityGrade::StrongProbableMatch
        || ctx.compat_report.identity.status != IdentityStatus::Confirmed
        || !has_sig_required_ok
    {
        (
            MapConfirmationOutcome::Probable,
            "M6_STRONG_PROBABLE_IDENTITY_CAP".to_string(),
            format!(
                "Structurally valid map capped at Probable due to {:?} / identity={:?}",
                ctx.compat_report.grade, ctx.compat_report.identity.status
            ),
        )
    } else if generic_label {
        (
            MapConfirmationOutcome::Probable,
            "M5_GENERIC_LABEL_PROBABLE_CAP".to_string(),
            "Generic placeholder symbol name capped at Probable (requires concrete semantic role)"
                .to_string(),
        )
    } else if !can_tier_ab_confirm {
        (
            MapConfirmationOutcome::Probable,
            "M4_TIER_C_HARD_CAP_PROBABLE".to_string(),
            "Community XDF (Tier C) hard-capped at Probable without orthogonal Tier A/B corroboration"
                .to_string(),
        )
    } else {
        (
            MapConfirmationOutcome::ConfirmedMatch,
            "M4_CONFIRMED_EXACT_MATCH".to_string(),
            format!(
                "ExactVerifiedMatch + Layer 2 structural validity + {:?} non-generic symbol '{}' confirmed",
                ctx.source_tier, a.name
            ),
        )
    };

    let evidence_records = if ctx.include_evidence_records {
        store.records.values().cloned().collect()
    } else {
        Vec::new()
    };

    let report = MapConfirmationReport {
        map_id: a.id.clone(),
        map_name: a.name.clone(),
        canonical_map_key,
        address: a.address,
        rows: a.rows,
        cols: a.cols,
        outcome,
        decision_rule_id: rule_id,
        rationale,
        source_tier: ctx.source_tier,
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
