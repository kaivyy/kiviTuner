//! Shared Layer 1-4 evidence builders, canonical axis key adapters, and identity/MCU emission.

use kivi_core::types::{DType, Endian};
use kivi_defs::model::AxisProvenance;

use crate::confidence_provenance::{
    sha256_hex, CanonicalAxisKey, ConfidenceDimension, ConfidenceProfile, DimensionConfidence,
    EvidenceOrigin, EvidencePayloadDescriptor, EvidencePolarity, EvidenceRecord, EvidenceRelation,
    EvidenceStore, OriginArtifact, SignalRoot, SourceAuthorityTier, TechnicalReproducibility,
    VerificationStatus,
};
use crate::definition_compatibility::{AxisOriginClass, CompatAxisInput, DefinitionCompatibilityGrade};
use crate::map_classifier::{
    ClassifierIdentityContext, ClassifierIdentityState, McuArchVerificationState,
};
use crate::mcu_arch::McuArch;
use crate::mcu_verification::{HypothesisStatus, McuArchitectureAssessment};
use crate::rom_identity::{IdentityStatus, IdentityVerification};

pub(super) fn dtype_from_bits(bits: u16, is_signed: bool, is_float: bool) -> DType {
    match (bits / 8, is_float, is_signed) {
        (4, true, _) => DType::F32,
        (4, false, true) => DType::I32,
        (4, false, false) => DType::U32,
        (2, false, true) => DType::I16,
        (2, false, false) => DType::U16,
        (1, false, true) => DType::I8,
        _ => DType::U8,
    }
}

pub(super) fn endian_of(little_endian: bool) -> Endian {
    if little_endian {
        Endian::Little
    } else {
        Endian::Big
    }
}

pub(super) fn tier_default_cap(tier: SourceAuthorityTier) -> DimensionConfidence {
    match tier {
        SourceAuthorityTier::TierA | SourceAuthorityTier::TierB => DimensionConfidence::Verified,
        SourceAuthorityTier::TierC => DimensionConfidence::Probable,
    }
}

pub(super) fn axis_key_from_compat(ax: &CompatAxisInput) -> CanonicalAxisKey {
    let prov = match ax.origin {
        AxisOriginClass::Missing | AxisOriginClass::NoneRequired => AxisProvenance::Missing,
        AxisOriginClass::VirtualFixedLiteral => AxisProvenance::Virtual,
        AxisOriginClass::UnresolvedLinked => AxisProvenance::Fixed,
        AxisOriginClass::RomBackedInspected => AxisProvenance::RomBacked,
    };
    CanonicalAxisKey {
        provenance: prov,
        address: ax.address,
        length: ax.length,
        dtype: dtype_from_bits((ax.elem_bytes * 8) as u16, ax.is_signed, ax.is_float),
        endian: endian_of(ax.little_endian),
        major_stride_bits: ax.major_stride_bits,
        minor_stride_bits: ax.minor_stride_bits,
        values_digest: if ax.virtual_values.is_empty() {
            None
        } else {
            let enc = format!("{:?}", ax.virtual_values);
            Some(sha256_hex(enc.as_bytes()))
        },
    }
}

pub(super) fn axis_key_from_blind(ax: &crate::blind_automap::BlindAxis) -> CanonicalAxisKey {
    CanonicalAxisKey {
        provenance: if ax.address > 0 {
            AxisProvenance::RomBacked
        } else {
            AxisProvenance::Missing
        },
        address: ax.address,
        length: ax.points,
        dtype: if ax.is_16bit { DType::U16 } else { DType::U8 },
        endian: endian_of(ax.little_endian),
        major_stride_bits: 0,
        minor_stride_bits: 0,
        values_digest: None,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn make_evidence(
    evidence_id: String,
    evidence_type: &str,
    producer_id: &str,
    artifact: &OriginArtifact,
    target_key: &str,
    dimension: ConfidenceDimension,
    polarity: EvidencePolarity,
    source_tier: SourceAuthorityTier,
    reproducibility: TechnicalReproducibility,
    origin: EvidenceOrigin,
    verification_method: &str,
    verification_status: VerificationStatus,
    signal_roots: Vec<SignalRoot>,
    relations: Vec<EvidenceRelation>,
    derived_only: bool,
    max_cap: DimensionConfidence,
    summary: String,
    contradictions: Vec<String>,
    payload: EvidencePayloadDescriptor,
    ecu_rom_ref: Option<String>,
    definition_ref: Option<String>,
) -> EvidenceRecord {
    let artifact_digest = artifact
        .canonical_digest()
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| artifact.artifact_id.clone());
    EvidenceRecord {
        evidence_id,
        evidence_type: evidence_type.to_string(),
        producer_id: producer_id.to_string(),
        canonical_artifact_digest: artifact_digest,
        canonical_target_key: target_key.to_string(),
        normalized_payload_digest: payload.digest(),
        dimension,
        polarity,
        source_tier,
        reproducibility,
        origin,
        origin_artifact_id: artifact.artifact_id.clone(),
        source_ref: artifact.source_ref.clone(),
        ecu_rom_ref,
        definition_ref,
        verification_method: verification_method.to_string(),
        verification_status,
        signal_roots,
        relations,
        derived_only,
        max_cap,
        summary,
        contradictions,
        duplicate_aliases: Vec::new(),
        provenance_complete: true,
        benchmark_or_test_ref: None,
    }
}

pub(super) fn is_generic_map_label(name: &str) -> bool {
    let low = name.trim().to_ascii_lowercase();
    low.is_empty()
        || low == "untitled"
        || low == "new table"
        || low == "unknown"
        || low.starts_with("table @0x")
        || low.starts_with("map @0x")
        || low.starts_with("curve @0x")
        || low.starts_with("flat/constant @0x")
        || low.starts_with("flat_unused")
}

pub(super) fn identity_confidence_for_status(
    status: IdentityStatus,
) -> (EvidencePolarity, VerificationStatus, DimensionConfidence) {
    match status {
        IdentityStatus::Confirmed => (
            EvidencePolarity::Supports,
            VerificationStatus::CheckedValid,
            DimensionConfidence::Probable,
        ),
        IdentityStatus::FamilyMatchUnverified => (
            EvidencePolarity::Supports,
            VerificationStatus::Unverified,
            DimensionConfidence::WeakEvidence,
        ),
        IdentityStatus::Conflict => (
            EvidencePolarity::Contradicts,
            VerificationStatus::CheckedFailed,
            DimensionConfidence::Contradicted,
        ),
        IdentityStatus::Unknown => (
            EvidencePolarity::Neutral,
            VerificationStatus::NotEvaluated,
            DimensionConfidence::Unknown,
        ),
    }
}

pub(super) fn contradicted_dimensions_of(profile: &ConfidenceProfile) -> Vec<ConfidenceDimension> {
    profile
        .dimensions
        .iter()
        .filter(|(_, entry)| entry.confidence == DimensionConfidence::Contradicted)
        .map(|(dim, _)| *dim)
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn add_workspace_identity_and_mcu_evidence(
    store: &mut EvidenceStore,
    target_key: &str,
    map_id: &str,
    rom_artifact: &OriginArtifact,
    def_artifact: Option<&OriginArtifact>,
    identity: Option<&IdentityVerification>,
    classifier_ctx: Option<&ClassifierIdentityContext>,
    mcu_assessment: Option<&McuArchitectureAssessment>,
    matched_rule_mcu_arches: &[McuArch],
    def_grade: Option<DefinitionCompatibilityGrade>,
    rom_ref: Option<&str>,
    def_ref: Option<&str>,
) -> (bool, Vec<String>) {
    let mut id_conflicts = Vec::new();
    let rom_ref_opt = rom_ref.map(ToOwned::to_owned);
    let def_ref_opt = def_ref.map(ToOwned::to_owned);

    // 1. EcuIdentity & EcuVariant
    if let Some(idv) = identity {
        let (pol, ver, cap) = identity_confidence_for_status(idv.status);
        let msg = if idv.status == IdentityStatus::Conflict {
            let detail = idv.conflict_detail.clone().unwrap_or_else(|| {
                "Identity/variant conflict between ROM and definition".to_string()
            });
            id_conflicts.push(detail.clone());
            detail
        } else {
            format!(
                "ROM identity status {:?} ({:?} -> {:?})",
                idv.status, idv.rom_tokens, idv.definition_tokens
            )
        };
        let src_art = def_artifact.unwrap_or(rom_artifact);
        store.insert_record(make_evidence(
            format!("map:{map_id}:ecu_identity"),
            "ecu_identity_check",
            "rom_identity",
            src_art,
            target_key,
            ConfidenceDimension::EcuIdentity,
            pol,
            SourceAuthorityTier::TierA,
            TechnicalReproducibility::DeterministicStructural,
            EvidenceOrigin::AutoInferred,
            "rom_identity::compare_identity_detailed",
            ver,
            vec![SignalRoot::RomAsciiToken {
                artifact_id: rom_artifact.artifact_id.clone(),
                token: idv
                    .matched_token
                    .clone()
                    .or_else(|| idv.rom_tokens.first().cloned())
                    .unwrap_or_else(|| "none".to_string()),
                offset: 0,
            }],
            Vec::new(),
            false,
            cap,
            msg.clone(),
            if pol == EvidencePolarity::Contradicts {
                vec![msg.clone()]
            } else {
                Vec::new()
            },
            EvidencePayloadDescriptor {
                dimension: ConfidenceDimension::EcuIdentity,
                polarity: pol,
                addr_range: None,
                rows_cols: None,
                layout_tag: None,
                axis_tag: None,
                dtype: None,
                endian: None,
                signed_tag: None,
                equation: None,
                unit: None,
                semantic_label: idv
                    .matched_token
                    .clone()
                    .or_else(|| idv.rom_tokens.first().cloned()),
                extra_detail: Some(format!("{:?}", idv.status)),
            },
            rom_ref_opt.clone(),
            def_ref_opt.clone(),
        ));

        let var_pol = if idv.status == IdentityStatus::Conflict {
            EvidencePolarity::Contradicts
        } else if idv.matched_token.is_some()
            && idv.status == IdentityStatus::Confirmed
            && !idv.rom_tokens.is_empty()
        {
            EvidencePolarity::Supports
        } else {
            EvidencePolarity::Neutral
        };
        let var_cap = if idv.status == IdentityStatus::Conflict {
            DimensionConfidence::Contradicted
        } else {
            DimensionConfidence::Probable
        };
        if var_pol != EvidencePolarity::Neutral {
            store.insert_record(make_evidence(
                format!("map:{map_id}:ecu_variant"),
                "ecu_variant_check",
                "rom_identity",
                src_art,
                target_key,
                ConfidenceDimension::EcuVariant,
                var_pol,
                SourceAuthorityTier::TierA,
                TechnicalReproducibility::DeterministicStructural,
                EvidenceOrigin::AutoInferred,
                "rom_identity::variant_compare",
                ver,
                vec![SignalRoot::RomAsciiToken {
                    artifact_id: rom_artifact.artifact_id.clone(),
                    token: idv
                        .matched_token
                        .clone()
                        .or_else(|| idv.rom_tokens.first().cloned())
                        .unwrap_or_else(|| "variant".to_string()),
                    offset: 1,
                }],
                Vec::new(),
                false,
                var_cap,
                format!(
                    "ROM tokens {:?} vs def tokens {:?} (matched={:?})",
                    idv.rom_tokens, idv.definition_tokens, idv.matched_token
                ),
                if var_pol == EvidencePolarity::Contradicts {
                    vec![msg]
                } else {
                    Vec::new()
                },
                EvidencePayloadDescriptor {
                    dimension: ConfidenceDimension::EcuVariant,
                    polarity: var_pol,
                    addr_range: None,
                    rows_cols: None,
                    layout_tag: None,
                    axis_tag: None,
                    dtype: None,
                    endian: None,
                    signed_tag: None,
                    equation: None,
                    unit: None,
                    semantic_label: idv
                        .matched_token
                        .clone()
                        .or_else(|| idv.rom_tokens.first().cloned()),
                    extra_detail: None,
                },
                rom_ref_opt.clone(),
                def_ref_opt.clone(),
            ));
        }
    } else if let Some(ctx) = classifier_ctx {
        let (pol, ver, cap, detail) = match ctx.identity_state {
            ClassifierIdentityState::Conflict => {
                let d = ctx.conflicts.join("; ");
                id_conflicts.push(d.clone());
                (
                    EvidencePolarity::Contradicts,
                    VerificationStatus::CheckedFailed,
                    DimensionConfidence::Contradicted,
                    d,
                )
            }
            ClassifierIdentityState::Confirmed => (
                EvidencePolarity::Supports,
                VerificationStatus::CheckedValid,
                DimensionConfidence::Probable,
                ctx.fingerprint
                    .as_ref()
                    .map(|f| format!("{} / {}", f.manufacturer, f.family))
                    .unwrap_or_else(|| "confirmed_identity".to_string()),
            ),
            ClassifierIdentityState::FamilyMatchUnverified => (
                EvidencePolarity::Supports,
                VerificationStatus::Unverified,
                DimensionConfidence::WeakEvidence,
                ctx.fingerprint
                    .as_ref()
                    .map(|f| format!("{} (family-only)", f.family))
                    .unwrap_or_else(|| "family_match_unverified".to_string()),
            ),
            ClassifierIdentityState::Unknown => (
                EvidencePolarity::Neutral,
                VerificationStatus::NotEvaluated,
                DimensionConfidence::Unknown,
                "unknown ECU identity".to_string(),
            ),
        };
        if pol != EvidencePolarity::Neutral {
            store.insert_record(make_evidence(
                format!("map:{map_id}:ecu_identity"),
                "classifier_identity_context",
                "ecu_fingerprint",
                rom_artifact,
                target_key,
                ConfidenceDimension::EcuIdentity,
                pol,
                SourceAuthorityTier::TierA,
                TechnicalReproducibility::DeterministicStructural,
                EvidenceOrigin::AutoInferred,
                "ecu_fingerprint::identify_ecu_rom",
                ver,
                vec![SignalRoot::RomAsciiToken {
                    artifact_id: rom_artifact.artifact_id.clone(),
                    token: detail.clone(),
                    offset: 0,
                }],
                Vec::new(),
                false,
                cap,
                detail.clone(),
                if pol == EvidencePolarity::Contradicts {
                    vec![detail.clone()]
                } else {
                    Vec::new()
                },
                EvidencePayloadDescriptor {
                    dimension: ConfidenceDimension::EcuIdentity,
                    polarity: pol,
                    addr_range: None,
                    rows_cols: None,
                    layout_tag: None,
                    axis_tag: None,
                    dtype: None,
                    endian: None,
                    signed_tag: None,
                    equation: None,
                    unit: None,
                    semantic_label: Some(detail),
                    extra_detail: None,
                },
                rom_ref_opt.clone(),
                None,
            ));
            let var_cap = match ctx.identity_state {
                ClassifierIdentityState::Confirmed => DimensionConfidence::Probable,
                ClassifierIdentityState::Conflict => DimensionConfidence::Contradicted,
                _ => DimensionConfidence::WeakEvidence,
            };
            store.insert_record(make_evidence(
                format!("map:{map_id}:ecu_variant"),
                "classifier_variant_context",
                "ecu_fingerprint",
                rom_artifact,
                target_key,
                ConfidenceDimension::EcuVariant,
                pol,
                SourceAuthorityTier::TierB,
                TechnicalReproducibility::DeterministicStructural,
                EvidenceOrigin::AutoInferred,
                "ecu_fingerprint::variant",
                ver,
                vec![SignalRoot::RomAsciiToken {
                    artifact_id: rom_artifact.artifact_id.clone(),
                    token: format!("{:?}", ctx.identity_state),
                    offset: 2,
                }],
                Vec::new(),
                false,
                var_cap,
                format!("Classifier variant state {:?}", ctx.identity_state),
                Vec::new(),
                EvidencePayloadDescriptor {
                    dimension: ConfidenceDimension::EcuVariant,
                    polarity: pol,
                    addr_range: None,
                    rows_cols: None,
                    layout_tag: None,
                    axis_tag: None,
                    dtype: None,
                    endian: None,
                    signed_tag: None,
                    equation: None,
                    unit: None,
                    semantic_label: Some(format!("{:?}", ctx.identity_state)),
                    extra_detail: None,
                },
                rom_ref_opt.clone(),
                None,
            ));
        }
    }

    // 2. McuArchitecture (strict non-circular K61-601 isolation)
    if let Some(mcu) = mcu_assessment {
        let contradicted_rule_arch = matched_rule_mcu_arches.iter().any(|req| {
            mcu.hypotheses.iter().any(|h| {
                h.status == HypothesisStatus::Contradicted
                    && h.hypothesis_arch
                        .to_ascii_lowercase()
                        .contains(&format!("{req:?}").to_ascii_lowercase())
            })
        });
        if contradicted_rule_arch {
            store.insert_record(make_evidence(
                format!("map:{map_id}:mcu_rule_conflict"),
                "mcu_rule_conflict",
                "mcu_verification",
                rom_artifact,
                target_key,
                ConfidenceDimension::McuArchitecture,
                EvidencePolarity::Contradicts,
                SourceAuthorityTier::TierA,
                TechnicalReproducibility::DeterministicStructural,
                EvidenceOrigin::AutoInferred,
                "mcu_verification::rule_arch_check",
                VerificationStatus::CheckedFailed,
                vec![SignalRoot::IsaOpcodeVectorScan {
                    artifact_id: rom_artifact.artifact_id.clone(),
                    arch_family: format!("{matched_rule_mcu_arches:?}"),
                }],
                Vec::new(),
                false,
                DimensionConfidence::Contradicted,
                format!(
                    "Matched rule relies on MCU architecture {matched_rule_mcu_arches:?} contradicted by hardware identity"
                ),
                vec!["Rule MCU requirement contradicts confirmed ECU family".to_string()],
                EvidencePayloadDescriptor {
                    dimension: ConfidenceDimension::McuArchitecture,
                    polarity: EvidencePolarity::Contradicts,
                    addr_range: None,
                    rows_cols: None,
                    layout_tag: None,
                    axis_tag: None,
                    dtype: None,
                    endian: None,
                    signed_tag: None,
                    equation: None,
                    unit: None,
                    semantic_label: Some(format!("{matched_rule_mcu_arches:?}")),
                    extra_detail: Some("contradicted_rule_arch".to_string()),
                },
                rom_ref_opt.clone(),
                def_ref_opt.clone(),
            ));
        } else if let Some(arch) = mcu.actual_architecture.inferred_arch {
            let (pol, ver, derived, cap) = match mcu.verification_state {
                McuArchVerificationState::IndependentlyCorroborated => (
                    EvidencePolarity::Supports,
                    VerificationStatus::CheckedValid,
                    false,
                    mcu.actual_architecture.state,
                ),
                McuArchVerificationState::DerivedFromSameSignal => (
                    EvidencePolarity::Supports,
                    VerificationStatus::Unverified,
                    true,
                    DimensionConfidence::Probable,
                ),
                McuArchVerificationState::UnverifiedRaw => (
                    EvidencePolarity::Supports,
                    VerificationStatus::Unverified,
                    false,
                    DimensionConfidence::WeakEvidence,
                ),
                McuArchVerificationState::ContradictsFamily | McuArchVerificationState::Unknown => {
                    (
                        EvidencePolarity::Neutral,
                        VerificationStatus::NotEvaluated,
                        true,
                        DimensionConfidence::Unknown,
                    )
                }
            };
            if pol == EvidencePolarity::Supports {
                let root = if derived {
                    SignalRoot::RomAsciiToken {
                        artifact_id: rom_artifact.artifact_id.clone(),
                        token: format!("{arch:?}"),
                        offset: 0,
                    }
                } else {
                    SignalRoot::IsaMultiWordPairScan {
                        artifact_id: rom_artifact.artifact_id.clone(),
                        arch_family: format!("{arch:?}"),
                    }
                };
                store.insert_record(make_evidence(
                    format!("map:{map_id}:mcu_arch"),
                    "mcu_architecture",
                    "mcu_verification",
                    rom_artifact,
                    target_key,
                    ConfidenceDimension::McuArchitecture,
                    pol,
                    SourceAuthorityTier::TierB,
                    TechnicalReproducibility::DeterministicStructural,
                    EvidenceOrigin::AutoInferred,
                    "mcu_verification::assess_mcu_architecture",
                    ver,
                    vec![root],
                    Vec::new(),
                    derived,
                    cap,
                    format!(
                        "MCU {arch:?} ({:?}, {} direct ISA source(s))",
                        mcu.verification_state, mcu.actual_architecture.direct_isa_source_count
                    ),
                    Vec::new(),
                    EvidencePayloadDescriptor {
                        dimension: ConfidenceDimension::McuArchitecture,
                        polarity: pol,
                        addr_range: None,
                        rows_cols: None,
                        layout_tag: None,
                        axis_tag: None,
                        dtype: None,
                        endian: None,
                        signed_tag: None,
                        equation: None,
                        unit: None,
                        semantic_label: Some(format!("{arch:?}")),
                        extra_detail: None,
                    },
                    rom_ref_opt.clone(),
                    def_ref_opt.clone(),
                ));
            }
        }
    }

    // 3. DefinitionCompatibility
    if let Some(grade) = def_grade {
        let (pol, ver, cap) = match grade {
            DefinitionCompatibilityGrade::ExactVerifiedMatch => (
                EvidencePolarity::Supports,
                VerificationStatus::CheckedValid,
                DimensionConfidence::Verified,
            ),
            DefinitionCompatibilityGrade::StrongProbableMatch => (
                EvidencePolarity::Supports,
                VerificationStatus::CheckedValid,
                DimensionConfidence::Probable,
            ),
            DefinitionCompatibilityGrade::PartialCompatibility
            | DefinitionCompatibilityGrade::AmbiguousCompatibility => (
                EvidencePolarity::Supports,
                VerificationStatus::Unverified,
                DimensionConfidence::WeakEvidence,
            ),
            DefinitionCompatibilityGrade::IncompatibleDefinition => (
                EvidencePolarity::Contradicts,
                VerificationStatus::CheckedFailed,
                DimensionConfidence::Contradicted,
            ),
            DefinitionCompatibilityGrade::InsufficientEvidence => (
                EvidencePolarity::Neutral,
                VerificationStatus::NotEvaluated,
                DimensionConfidence::Unknown,
            ),
        };
        if pol != EvidencePolarity::Neutral {
            let src_art = def_artifact.unwrap_or(rom_artifact);
            store.insert_record(make_evidence(
                format!("map:{map_id}:def_compat"),
                "definition_compatibility",
                "definition_compatibility",
                src_art,
                target_key,
                ConfidenceDimension::DefinitionCompatibility,
                pol,
                SourceAuthorityTier::TierA,
                TechnicalReproducibility::DeterministicStructural,
                EvidenceOrigin::AutoInferred,
                "definition_compatibility::evaluate",
                ver,
                vec![SignalRoot::DefinitionHeaderMeta {
                    artifact_id: src_art.artifact_id.clone(),
                    field: format!("{grade:?}"),
                }],
                Vec::new(),
                false,
                cap,
                format!("Workspace compatibility grade {grade:?}"),
                if pol == EvidencePolarity::Contradicts {
                    vec![format!("IncompatibleDefinition ({grade:?})")]
                } else {
                    Vec::new()
                },
                EvidencePayloadDescriptor {
                    dimension: ConfidenceDimension::DefinitionCompatibility,
                    polarity: pol,
                    addr_range: None,
                    rows_cols: None,
                    layout_tag: None,
                    axis_tag: None,
                    dtype: None,
                    endian: None,
                    signed_tag: None,
                    equation: None,
                    unit: None,
                    semantic_label: Some(format!("{grade:?}")),
                    extra_detail: None,
                },
                rom_ref_opt,
                def_ref_opt,
            ));
        }
    }

    let workspace_ok = id_conflicts.is_empty()
        && def_grade != Some(DefinitionCompatibilityGrade::IncompatibleDefinition);
    (workspace_ok, id_conflicts)
}
