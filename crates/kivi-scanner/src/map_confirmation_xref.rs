//! Five-tier ROM XREF assessment and Deliverable 5 Sec 5.4 independence gates.

use crate::confidence_provenance::{
    ConfidenceDimension, DimensionConfidence, EvidenceOrigin, EvidencePayloadDescriptor,
    EvidencePolarity, EvidenceRelation, EvidenceStore, OriginArtifact, SignalRoot,
    SourceAuthorityTier, TechnicalReproducibility, VerificationStatus,
};
use crate::definition_compatibility::dominant_region_overlap;
use crate::rom_memory_map::RomRegionKind;

use super::evidence::make_evidence;
use super::types::{RomXrefCandidateReport, RomXrefEvidenceClass, XrefEvaluationContext};


/// Evaluates whether ROM XREF findings qualify for independent `RomAddress` attribution (`§5.3–§5.4`).
pub fn assess_rom_xref_for_map(
    map_address: usize,
    map_span_bytes: usize,
    elem_bytes: usize,
    rom_len: usize,
    ctx: &XrefEvaluationContext<'_>,
) -> RomXrefCandidateReport {
    let Some(xref) = ctx.xref_report else {
        return RomXrefCandidateReport {
            xref_class: None,
            gates_passed: [false; 6],
            matched_target_offset: None,
            matched_pointer_stride: None,
            aligned: false,
            overlaps_protected_region: false,
            shared_upstream_assumption: ctx.shared_upstream_assumption.map(ToOwned::to_owned),
            rationale: "No ROM code_xref report supplied".to_string(),
        };
    };

    if xref.confidence_pairs == 0 && xref.virtual_pointer_arrays.is_empty() {
        return RomXrefCandidateReport {
            xref_class: None,
            gates_passed: [false; 6],
            matched_target_offset: None,
            matched_pointer_stride: None,
            aligned: false,
            overlaps_protected_region: false,
            shared_upstream_assumption: ctx.shared_upstream_assumption.map(ToOwned::to_owned),
            rationale: "ROM yielded zero multi-word ISA instruction pairs or pointer arrays"
                .to_string(),
        };
    }

    let array_hit = {
        let arr = &xref.virtual_pointer_arrays;
        let lo = map_address.saturating_sub(4);
        let hi = map_address.saturating_add(4);
        let start_idx = arr.partition_point(|&(t, _, _)| t < lo);
        arr[start_idx..]
            .iter()
            .take_while(|&&(t, _, _)| t <= hi)
            .copied()
            .next()
    };
    let nearest_target = array_hit
        .map(|(t, _, _)| t)
        .or_else(|| xref.nearest_target(map_address, 4));
    let Some(target) = nearest_target else {
        return RomXrefCandidateReport {
            xref_class: None,
            gates_passed: [false; 6],
            matched_target_offset: None,
            matched_pointer_stride: None,
            aligned: false,
            overlaps_protected_region: false,
            shared_upstream_assumption: ctx.shared_upstream_assumption.map(ToOwned::to_owned),
            rationale: "No executable XREF target fell within 4 B of map start".to_string(),
        };
    };

    let matched_stride = array_hit.map(|(_, stride, _)| stride);

    // Gate 1: Independent pre-definition blind structural map boundary within <= 4 B.
    let gate1_independent_boundary = !ctx.independent_candidate_spans.is_empty() && {
        let spans = ctx.independent_candidate_spans;
        let lo = target.saturating_sub(4);
        let hi = target.saturating_add(4);
        let fast_sorted = spans.len() > 8 && spans[0].0 <= spans[spans.len() - 1].0;
        if fast_sorted {
            let start_idx = spans.partition_point(|&(s, _)| s < lo);
            spans[start_idx..]
                .iter()
                .take_while(|&&(s, _)| s <= hi)
                .any(|&(_, span)| span >= 2)
        } else {
            spans.iter().any(|&(s, span)| s.abs_diff(target) <= 4 && span >= 2)
        }
    };

    // Gate 2: ROM-only virtual flash base translation (forbids borrowed definition base or window scan).
    let gate2_rom_only_base = !ctx.used_definition_base && !ctx.anchored_on_definition_window;

    // Gate 3: False-positive rejection gates (non-Code/BootVectors/BlankErased, aligned, in-ROM).
    let req_align = if elem_bytes >= 2 { 2 } else { 1 };
    let aligned = target.is_multiple_of(req_align);
    let end = target.saturating_add(map_span_bytes.max(1));
    let in_bounds = target < rom_len && end <= rom_len;
    let region_kind = ctx
        .rom_memory_map
        .and_then(|rmm| dominant_region_overlap(target, end, &rmm.regions));
    let overlaps_protected_region = matches!(
        region_kind,
        Some(RomRegionKind::Code | RomRegionKind::BootVectors | RomRegionKind::BlankErased)
    );
    let stride_ok = matched_stride.is_none_or(|st| {
        st >= map_span_bytes
            && st <= map_span_bytes.saturating_mul(2).max(4096)
            && target + st <= rom_len
    });
    let gate3_fp_free = aligned && in_bounds && !overlaps_protected_region && stride_ok;

    // Gate 4: Non-circular across dimensions (RomAddress XREF uses ISA/Array root, separate from RomByteSpan).
    let gate4_non_circular = !ctx.snapped_from_prior_inference;

    // Gate 5: Zero shared upstream assumption tying XREF to definition/prior under check.
    let gate5_no_shared_upstream = ctx.shared_upstream_assumption.is_none();

    // Gate 6: Disjoint SignalRoot & acyclic ancestry.
    let gate6_disjoint_root = gate2_rom_only_base && !ctx.snapped_from_prior_inference;

    let gates = [
        gate1_independent_boundary,
        gate2_rom_only_base,
        gate3_fp_free,
        gate4_non_circular,
        gate5_no_shared_upstream,
        gate6_disjoint_root,
    ];

    let xref_class = if !gate2_rom_only_base {
        RomXrefEvidenceClass::DerivedFromDefinitionAddress
    } else if ctx.snapped_from_prior_inference {
        RomXrefEvidenceClass::DerivedFromPriorInference
    } else if gates.iter().all(|&g| g)
        && (ctx.distinct_code_caller_count >= 2 || ctx.simultaneous_axis_xref)
    {
        RomXrefEvidenceClass::MultiRefDataflowXref
    } else if gates.iter().all(|&g| g) && array_hit.is_some() {
        RomXrefEvidenceClass::ValidatedStructuralXref
    } else {
        RomXrefEvidenceClass::RawPointerHit
    };

    let rationale = match xref_class {
        RomXrefEvidenceClass::DerivedFromDefinitionAddress => {
            "XREF query used definition flash base or offset window — classified as DerivedFromDefinitionAddress (+0)"
                .to_string()
        }
        RomXrefEvidenceClass::DerivedFromPriorInference => {
            "XREF hit resulted from heuristic pointer snapping — classified as DerivedFromPriorInference (+0)"
                .to_string()
        }
        RomXrefEvidenceClass::MultiRefDataflowXref => format!(
            "ROM-only {:?} multi-reference dataflow XREF at 0x{target:06X} passed all 6 independence gates",
            xref.arch
        ),
        RomXrefEvidenceClass::ValidatedStructuralXref => format!(
            "ROM-only {:?} constant-stride pointer array at 0x{target:06X} (stride {:?}) passed all 6 independence gates",
            xref.arch, matched_stride
        ),
        RomXrefEvidenceClass::RawPointerHit => {
            let mut missing = Vec::new();
            if !gate1_independent_boundary {
                missing.push("missing pre-definition blind structural map boundary");
            }
            if !gate3_fp_free {
                missing.push("failed alignment/non-protected/stride check");
            }
            if !gate5_no_shared_upstream {
                missing.push("shared upstream assumption present");
            }
            if array_hit.is_none()
                && ctx.distinct_code_caller_count < 2
                && !ctx.simultaneous_axis_xref
            {
                missing.push("single uncorroborated immediate hit without pointer array or multi-ref");
            }
            format!(
                "ROM pointer hit at 0x{target:06X} classified as Class 1 RawPointerHit (+0): {}",
                missing.join("; ")
            )
        }
    };

    RomXrefCandidateReport {
        xref_class: Some(xref_class),
        gates_passed: gates,
        matched_target_offset: Some(target),
        matched_pointer_stride: matched_stride,
        aligned,
        overlaps_protected_region,
        shared_upstream_assumption: ctx.shared_upstream_assumption.map(ToOwned::to_owned),
        rationale,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn record_rom_xref_evidence(
    store: &mut EvidenceStore,
    map_id: &str,
    target_key: &str,
    rom_artifact: &OriginArtifact,
    xref_rep: &RomXrefCandidateReport,
    def_evidence_id: Option<&str>,
    blind_bbox_evidence_id: Option<&str>,
    map_address: usize,
    span_bytes: usize,
    canonical_map_key: &str,
    rom_ref: Option<&str>,
) {
    let Some(xref_class) = xref_rep.xref_class else {
        return;
    };
    let target_addr = xref_rep.matched_target_offset.unwrap_or(map_address);
    let (derived_only, relations, root, cap, ver) = match xref_class {
        RomXrefEvidenceClass::ValidatedStructuralXref => (
            false,
            Vec::new(),
            SignalRoot::RomXrefPointerArray {
                artifact_id: rom_artifact.artifact_id.clone(),
                xref_class: xref_class.as_str().to_string(),
                target_address: target_addr,
            },
            DimensionConfidence::Verified,
            VerificationStatus::CheckedValid,
        ),
        RomXrefEvidenceClass::MultiRefDataflowXref => (
            false,
            Vec::new(),
            SignalRoot::IsaMultiWordPairScan {
                artifact_id: rom_artifact.artifact_id.clone(),
                arch_family: "code_xref_dataflow".to_string(),
            },
            DimensionConfidence::Verified,
            VerificationStatus::CheckedValid,
        ),
        RomXrefEvidenceClass::DerivedFromDefinitionAddress => {
            let mut rels = Vec::new();
            if let Some(pid) = def_evidence_id {
                rels.push(EvidenceRelation::DerivedFrom {
                    parent_evidence_id: pid.to_string(),
                });
            }
            (
                true,
                rels,
                SignalRoot::DefinitionMapSpec {
                    artifact_id: rom_artifact.artifact_id.clone(),
                    canonical_decl_key: canonical_map_key.to_string(),
                },
                DimensionConfidence::WeakEvidence,
                VerificationStatus::Unverified,
            )
        }
        RomXrefEvidenceClass::DerivedFromPriorInference => {
            let mut rels = Vec::new();
            if let Some(pid) = blind_bbox_evidence_id {
                rels.push(EvidenceRelation::DerivedFrom {
                    parent_evidence_id: pid.to_string(),
                });
            }
            (
                true,
                rels,
                SignalRoot::RomByteSpan {
                    artifact_id: rom_artifact.artifact_id.clone(),
                    start: map_address,
                    end: map_address.saturating_add(span_bytes.max(1)),
                    tag: "derived_prior_snap".to_string(),
                },
                DimensionConfidence::WeakEvidence,
                VerificationStatus::Unverified,
            )
        }
        RomXrefEvidenceClass::RawPointerHit => (
            true,
            vec![EvidenceRelation::SharedOrigin {
                peer_evidence_id: format!("map:{map_id}:rom_addr_def"),
                shared_root: SignalRoot::RomByteSpan {
                    artifact_id: rom_artifact.artifact_id.clone(),
                    start: map_address,
                    end: map_address.saturating_add(span_bytes.max(1)),
                    tag: "raw_pointer_hit".to_string(),
                },
            }],
            SignalRoot::IsaMultiWordPairScan {
                artifact_id: rom_artifact.artifact_id.clone(),
                arch_family: "raw_pointer_hit".to_string(),
            },
            DimensionConfidence::WeakEvidence,
            VerificationStatus::Unverified,
        ),
    };

    store.insert_record(make_evidence(
        format!("map:{map_id}:rom_xref"),
        "rom_xref_address",
        "code_xref",
        rom_artifact,
        target_key,
        ConfidenceDimension::RomAddress,
        EvidencePolarity::Supports,
        SourceAuthorityTier::TierB,
        TechnicalReproducibility::DeterministicStructural,
        EvidenceOrigin::AutoInferred,
        &format!("code_xref::{xref_class:?}"),
        ver,
        vec![root],
        relations,
        derived_only,
        cap,
        xref_rep.rationale.clone(),
        Vec::new(),
        EvidencePayloadDescriptor {
            dimension: ConfidenceDimension::RomAddress,
            polarity: EvidencePolarity::Supports,
            addr_range: Some((target_addr, target_addr.saturating_add(span_bytes))),
            rows_cols: None,
            layout_tag: None,
            axis_tag: None,
            dtype: None,
            endian: None,
            signed_tag: None,
            equation: None,
            unit: None,
            semantic_label: Some(xref_class.as_str().to_string()),
            extra_detail: None,
        },
        rom_ref.map(ToOwned::to_owned),
        None,
    ));
}
