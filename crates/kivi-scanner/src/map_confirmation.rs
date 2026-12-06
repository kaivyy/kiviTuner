//! Layer 1–4 Per-Map Confirmation Engine & Five-Tier ROM XREF Provenance (Phase 1D.3 Slice 4).
//!
//! Computes an independent, isolated per-map [`MapConfirmationOutcome`] (`ConfirmedMatch`,
//! `Probable`, `Ambiguous`, `Unknown`, `Contradicted`), enforces the deterministic `M1..M10`
//! promotion and demotion table, isolates individual structural failures from sibling maps,
//! hard-caps `TierC` community XDFs and shape-only/`GenericFallback`/uncorroborated blind matches
//! at `Probable`, separates `DamosMapVariant` / axis interpretations via canonical 12-field
//! keys, and scores ROM XREF candidates using the five-tier `RomXrefEvidenceClass` + six strict
//! independence gates (`Deliverable 5 §5.3–§5.4`).


use std::collections::{BTreeMap, HashSet};

use kivi_defs::model::{Definitions, MapDef};

use crate::code_xref::CodeXrefReport;
use crate::confidence_provenance::{
    ArtifactKind, CanonicalMapDeclarationKey, CanonicalScalingKey, SourceAuthorityTier,
};
use crate::definition_compatibility::{
    CompatibilityItemBucket, DefinitionCompatibilityReport,
};
use crate::mcu_verification::McuArchitectureAssessment;
use crate::rom_memory_map::RomMemoryMap;

#[path = "map_confirmation_types.rs"]
mod types;
#[path = "map_confirmation_evidence.rs"]
mod evidence;
#[path = "map_confirmation_xref.rs"]
mod xref;
#[path = "map_confirmation_definition.rs"]
mod definition;
#[path = "map_confirmation_blind.rs"]
mod blind;

pub use blind::{
    build_rule_mcu_index, evaluate_blind_table_confirmation,
    evaluate_blind_table_confirmation_with_diagnostics,
    evaluate_blind_table_confirmation_with_rule_index, RuleMcuConstraintIndex,
    BLIND_MIN_CODE_REGION_QUALITY, BLIND_PROBABLE_LAYOUT_QUALITY_FLOOR,
};
pub use definition::evaluate_definition_map_confirmation;
pub use types::*;
pub use xref::assess_rom_xref_for_map;

use evidence::{axis_key_from_compat, dtype_from_bits, endian_of};

/// Evaluates all [`CompatibilityItemBucket::FlashMap`] entries without leaking bad maps into siblings.
pub fn evaluate_definition_workspace_confirmations(
    items: &[DefinitionMapItemSpec],
    ctx: &DefinitionConfirmationContext<'_>,
) -> WorkspaceMapConfirmationSummary {
    let mut reports = Vec::new();
    let mut counts = MapConfirmationCounts::default();

    // Detect duplicate canonical offsets with distinct axis/dimension/scaling interpretations (Volvo 50GPHJ invariant).
    let mut keys_by_addr: BTreeMap<usize, HashSet<String>> = BTreeMap::new();
    for spec in items {
        if spec.assessment.bucket != CompatibilityItemBucket::FlashMap {
            continue;
        }
        let dtype = dtype_from_bits((spec.elem_bytes * 8) as u16, spec.is_signed, spec.is_float);
        let ck = CanonicalMapDeclarationKey {
            definition_digest: spec
                .variant_discriminator
                .clone()
                .unwrap_or_else(|| ctx.definition_sha256.to_string()),
            translated_rom_address: spec.assessment.address,
            rows: spec.assessment.rows,
            cols: spec.assessment.cols,
            dtype,
            endian: endian_of(spec.little_endian),
            column_major: spec.column_major,
            major_stride_bits: spec.major_stride_bits,
            minor_stride_bits: spec.minor_stride_bits,
            x_axis_key: spec.x_axis_meta.as_ref().map(axis_key_from_compat),
            y_axis_key: spec.y_axis_meta.as_ref().map(axis_key_from_compat),
            scaling_key: CanonicalScalingKey {
                equation: spec.scaling_equation.clone(),
                unit: spec.scaling_unit.clone(),
                decimals: spec.decimals,
            },
        };
        keys_by_addr
            .entry(spec.assessment.address)
            .or_default()
            .insert(ck.canonical_digest());
    }

    for spec in items {
        if spec.assessment.bucket != CompatibilityItemBucket::FlashMap {
            continue;
        }
        let mut adjusted = spec.clone();
        if keys_by_addr
            .get(&spec.assessment.address)
            .is_some_and(|s| s.len() > 1)
        {
            adjusted.competing_interpretation_ambiguous = true;
        }
        let (rep, _) = evaluate_definition_map_confirmation(&adjusted, ctx);
        match rep.outcome {
            MapConfirmationOutcome::ConfirmedMatch => counts.confirmed_count += 1,
            MapConfirmationOutcome::Probable => counts.probable_count += 1,
            MapConfirmationOutcome::Ambiguous => counts.ambiguous_count += 1,
            MapConfirmationOutcome::Unknown => counts.unknown_count += 1,
            MapConfirmationOutcome::Contradicted => counts.contradicted_count += 1,
        }
        counts.total_maps += 1;
        reports.push(rep);
    }

    WorkspaceMapConfirmationSummary { counts, reports }
}

/// Convenience helper for XDF workspaces combining parsed [`Definitions`] and Slice 3 [`DefinitionCompatibilityReport`].
#[allow(clippy::too_many_arguments)]
pub fn evaluate_xdf_workspace_confirmations(
    defs: &Definitions,
    compat_report: &DefinitionCompatibilityReport,
    definition_label: &str,
    definition_sha256: &str,
    rom_sha256: &str,
    rom_len: usize,
    source_tier: SourceAuthorityTier,
    mcu_assessment: Option<&McuArchitectureAssessment>,
    xref_report: Option<&CodeXrefReport>,
    rom_memory_map: Option<&RomMemoryMap>,
) -> WorkspaceMapConfirmationSummary {
    let mut map_by_id: BTreeMap<String, &MapDef> = BTreeMap::new();
    for m in &defs.maps {
        map_by_id.insert(m.id.clone(), m);
    }
    let items: Vec<DefinitionMapItemSpec> = compat_report
        .item_assessments
        .iter()
        .filter(|a| a.bucket == CompatibilityItemBucket::FlashMap)
        .map(|a| {
            DefinitionMapItemSpec::from_assessment_and_map(a.clone(), map_by_id.get(&a.id).copied())
        })
        .collect();
    let ctx = DefinitionConfirmationContext {
        compat_report,
        definition_kind: ArtifactKind::DefinitionXdf,
        definition_label,
        definition_sha256,
        rom_sha256,
        rom_len,
        source_tier,
        mcu_assessment,
        xref_ctx: XrefEvaluationContext {
            xref_report,
            rom_memory_map,
            ..XrefEvaluationContext::default()
        },
        peers: &[],
        competing_unresolved_variant_tokens: compat_report
            .metrics
            .competing_unresolved_variant_tokens,
        include_evidence_records: items.len() <= 256,
    };
    evaluate_definition_workspace_confirmations(&items, &ctx)
}

/// Tallies one confirmation outcome into [`MapConfirmationCounts`].
pub fn record_confirmation_outcome(
    counts: &mut MapConfirmationCounts,
    outcome: MapConfirmationOutcome,
) {
    counts.total_maps += 1;
    match outcome {
        MapConfirmationOutcome::ConfirmedMatch => counts.confirmed_count += 1,
        MapConfirmationOutcome::Probable => counts.probable_count += 1,
        MapConfirmationOutcome::Ambiguous => counts.ambiguous_count += 1,
        MapConfirmationOutcome::Unknown => counts.unknown_count += 1,
        MapConfirmationOutcome::Contradicted => counts.contradicted_count += 1,
    }
}

/// Counts [`MapConfirmationReport`] outcomes cleanly across any collection.
pub fn summarize_confirmation_counts(reports: &[MapConfirmationReport]) -> MapConfirmationCounts {
    let mut counts = MapConfirmationCounts::default();
    for r in reports {
        record_confirmation_outcome(&mut counts, r.outcome);
    }
    counts
}
