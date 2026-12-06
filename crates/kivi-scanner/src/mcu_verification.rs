//! Non-circular MCU architecture verification and hypothesis separation (Phase 1D.3 Slice 2).
//!
//! Keeps raw `mcu_arch.rs` detector outputs visible without suppression, separates
//! family-derived circular hints (`5A5A5A5A` / `SH850` / `SV850` / `32990-`) from genuine
//! ISA opcode/instruction-pair evidence (`IsaOpcodeVectorScan` and `code_xref`), enforces
//! zero feedback from raw MCU guesses into `EcuIdentity`, and isolates physical silicon status.

use serde::{Deserialize, Serialize};

use crate::code_xref::{analyze_code_xrefs, CodeXrefReport, CpuArch};
use crate::confidence_provenance::{
    sha256_hex, ArtifactKind, ConfidenceDimension, ConfidenceProfile, DimensionConfidence,
    EvidenceOrigin, EvidencePayloadDescriptor, EvidencePolarity, EvidenceRecord, EvidenceRelation,
    EvidenceStore, OriginArtifact, SignalRoot, SourceAuthorityTier, TechnicalReproducibility,
    VerificationStatus,
};
use crate::ecu_fingerprint::{EcuFingerprint, EcuIdentityStatus};
use crate::map_classifier::{
    classify_mcu_arch_verification_with_xref, expected_cpu_arches_for_family,
    expected_mcu_arches_for_family, mcu_arch_is_family_derived_only, mcu_arch_matches_cpu_arch,
    McuArchVerificationState,
};
use crate::mcu_arch::{detect_mcu_arch, McuArch, McuArchReport};

/// Status of an individual MCU architecture detector or prior hypothesis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HypothesisStatus {
    Corroborated,
    DerivedOnly,
    UnverifiedRaw,
    Contradicted,
}

/// Preserved raw or analytical MCU architecture hypothesis with supporting/contradicting provenance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McuHypothesisRecord {
    pub hypothesis_arch: String,
    pub producer_id: String,
    #[serde(default)]
    pub raw_detector_confidence: Option<f32>,
    pub status: HypothesisStatus,
    #[serde(default)]
    pub supporting_evidence_ids: Vec<String>,
    #[serde(default)]
    pub contradicting_evidence_ids: Vec<String>,
    pub rationale: String,
}

/// Aggregated non-circular assessment of the actual hardware MCU architecture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActualMcuArchitecture {
    #[serde(default)]
    pub inferred_arch: Option<McuArch>,
    pub state: DimensionConfidence,
    pub direct_isa_source_count: usize,
    pub derived_only: bool,
    pub has_contradicted_hypothesis: bool,
    #[serde(default)]
    pub contradicted_arches: Vec<String>,
}

/// Explicit tracking of whether physical PCB or silicon die markings were inspected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhysicalSiliconStatus {
    pub inspected: bool,
    #[serde(default)]
    pub chip_marking: Option<String>,
    pub state: DimensionConfidence,
    pub note: String,
}

impl Default for PhysicalSiliconStatus {
    fn default() -> Self {
        Self {
            inspected: false,
            chip_marking: None,
            state: DimensionConfidence::Unknown,
            note: "Not Inspected — no physical PCB or chip die marking record available"
                .to_string(),
        }
    }
}

/// Optional physical silicon inspection observation supplied by a hardware operator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhysicalChipInspection {
    pub chip_marking: String,
    pub observed_arch: McuArch,
    pub inspector_ref: String,
}

/// Complete non-circular MCU verification assessment attached to ROM diagnostics and scans.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McuArchitectureAssessment {
    pub verification_state: McuArchVerificationState,
    #[serde(default)]
    pub expected_family_arches: Vec<McuArch>,
    pub hypotheses: Vec<McuHypothesisRecord>,
    pub actual_architecture: ActualMcuArchitecture,
    #[serde(default)]
    pub external_supporting_refs: Vec<String>,
    pub physical_silicon: PhysicalSiliconStatus,
    pub confidence_profile: ConfidenceProfile,
    #[serde(default)]
    pub evidence_records: Vec<EvidenceRecord>,
}

/// Inputs for [`assess_mcu_architecture`].
pub struct McuVerificationInput<'a> {
    pub artifact: OriginArtifact,
    pub fingerprint: Option<&'a EcuFingerprint>,
    pub mcu_report: &'a McuArchReport,
    pub xref_report: Option<&'a CodeXrefReport>,
    pub physical_inspection: Option<&'a PhysicalChipInspection>,
    pub extra_external_refs: &'a [String],
}

fn format_mcu_arch_label(arch: McuArch) -> String {
    match arch {
        McuArch::C166 => "C166".to_string(),
        McuArch::Mcs51 => "MCS-51".to_string(),
        McuArch::Mcs96 => "MCS-96".to_string(),
        McuArch::ArmCortexM => "ARM Cortex-M".to_string(),
        McuArch::ArmCortexR => "ARM Cortex-R".to_string(),
        McuArch::SuperH => "SuperH".to_string(),
        McuArch::TriCore => "TriCore".to_string(),
        McuArch::M68k => "M68k".to_string(),
        McuArch::Rh850 => "RH850".to_string(),
        McuArch::V850 => "V850".to_string(),
        McuArch::Unknown => "Unknown".to_string(),
    }
}

/// Known repository references for Honda Keihin hardware families (informational context only).
pub fn default_external_refs_for_fingerprint(fp: Option<&EcuFingerprint>) -> Vec<String> {
    let Some(fp) = fp else {
        return Vec::new();
    };
    let fam = fp.family.to_ascii_lowercase();
    let mut refs = Vec::new();
    if fam.contains("keihin") {
        refs.push(
            "crates/kivi-flashing/src/honda_kline.rs::HondaEcuType::{KeihinH8C, KeihinM32R, KeihinOther}"
                .to_string(),
        );
        refs.push("crates/kivi-checksum/src/multi_ecu.rs::honda_keihin_moto".to_string());
    } else if fam.contains("shindengen") {
        refs.push(
            "crates/kivi-flashing/src/honda_kline.rs::HondaEcuType::ShindengenRH850".to_string(),
        );
    }
    refs
}

fn build_rom_identity_roots(artifact_id: &str, fp: &EcuFingerprint) -> Vec<SignalRoot> {
    let fam = fp.family.to_ascii_lowercase();
    let mut roots = Vec::new();
    if fam.contains("shindengen") {
        roots.push(SignalRoot::RomByteSpan {
            artifact_id: artifact_id.to_string(),
            start: 0,
            end: 0,
            tag: "shindengen_5a5a5a5a_key".to_string(),
        });
        roots.push(SignalRoot::RomAsciiToken {
            artifact_id: artifact_id.to_string(),
            token: if fam.contains("v850") {
                "SV850".to_string()
            } else {
                "SH850".to_string()
            },
            offset: 0,
        });
    } else if fam.contains("suzuki denso rh850") {
        roots.push(SignalRoot::RomAsciiToken {
            artifact_id: artifact_id.to_string(),
            token: "32990-".to_string(),
            offset: 0,
        });
    } else {
        let token = fp
            .part_numbers
            .first()
            .or_else(|| fp.cal_ids.first())
            .or_else(|| fp.hw_numbers.first())
            .cloned()
            .unwrap_or_else(|| format!("family:{}", fp.family));
        roots.push(SignalRoot::RomAsciiToken {
            artifact_id: artifact_id.to_string(),
            token,
            offset: 0,
        });
    }
    roots
}

struct RecordSpec<'a> {
    evidence_id: String,
    evidence_type: &'a str,
    producer_id: &'a str,
    artifact: &'a OriginArtifact,
    target_key: &'a str,
    descriptor: &'a EvidencePayloadDescriptor,
    source_tier: SourceAuthorityTier,
    verification_status: VerificationStatus,
    signal_roots: Vec<SignalRoot>,
    relations: Vec<EvidenceRelation>,
    derived_only: bool,
    max_cap: DimensionConfidence,
    summary: String,
}

fn build_evidence_record(spec: RecordSpec<'_>) -> EvidenceRecord {
    let artifact_digest = spec
        .artifact
        .canonical_digest()
        .unwrap_or(&spec.artifact.artifact_id)
        .to_string();
    EvidenceRecord {
        evidence_id: spec.evidence_id,
        evidence_type: spec.evidence_type.to_string(),
        producer_id: spec.producer_id.to_string(),
        canonical_artifact_digest: artifact_digest,
        canonical_target_key: spec.target_key.to_string(),
        normalized_payload_digest: spec.descriptor.digest(),
        dimension: spec.descriptor.dimension,
        polarity: spec.descriptor.polarity,
        source_tier: spec.source_tier,
        reproducibility: if matches!(
            spec.artifact.artifact_kind,
            ArtifactKind::HardwareInspection
        ) {
            TechnicalReproducibility::ManualObservation
        } else if spec.artifact.content_hash_available {
            TechnicalReproducibility::DeterministicCryptographic
        } else {
            TechnicalReproducibility::HeuristicAutomated
        },
        origin: if matches!(
            spec.artifact.artifact_kind,
            ArtifactKind::HardwareInspection
        ) {
            EvidenceOrigin::ManualReviewed
        } else {
            EvidenceOrigin::AutoInferred
        },
        origin_artifact_id: spec.artifact.artifact_id.clone(),
        source_ref: spec.artifact.source_ref.clone(),
        ecu_rom_ref: Some(spec.artifact.artifact_id.clone()),
        definition_ref: None,
        verification_method: spec.producer_id.to_string(),
        verification_status: spec.verification_status,
        signal_roots: spec.signal_roots,
        relations: spec.relations,
        derived_only: spec.derived_only,
        max_cap: spec.max_cap,
        summary: spec.summary,
        contradictions: Vec::new(),
        duplicate_aliases: Vec::new(),
        provenance_complete: true,
        benchmark_or_test_ref: None,
    }
}

/// Evaluates non-circular MCU architecture provenance directly from raw ROM bytes.
pub fn assess_mcu_architecture_from_rom(
    rom: &[u8],
    source_ref: impl Into<String>,
) -> McuArchitectureAssessment {
    let mcu_report = detect_mcu_arch(rom);
    let xref_report = analyze_code_xrefs(rom, &[]);
    let fp = crate::map_classifier::reconciled_fingerprint_from_rom_with_reports(
        rom,
        mcu_report.arch,
        Some(&xref_report),
    );
    let sha = sha256_hex(rom);
    let artifact = OriginArtifact {
        artifact_id: format!("rom:{sha}"),
        artifact_kind: ArtifactKind::RomBinary,
        source_ref: source_ref.into(),
        source_dataset_id: None,
        source_sha256: Some(sha.clone()),
        normalized_content_sha256: Some(sha),
        content_hash_available: true,
        observed_timestamp: None,
        timestamp_is_cryptographic_proof: false,
    };
    assess_mcu_architecture(McuVerificationInput {
        artifact,
        fingerprint: Some(&fp),
        mcu_report: &mcu_report,
        xref_report: Some(&xref_report),
        physical_inspection: None,
        extra_external_refs: &[],
    })
}

/// Evaluates non-circular MCU architecture provenance from precomputed detector reports.
pub fn assess_mcu_architecture(input: McuVerificationInput<'_>) -> McuArchitectureAssessment {
    let mut store = EvidenceStore::new();
    let artifact = input.artifact;
    store.register_artifact(artifact.clone());
    let target_key = format!("rom:{}", artifact.artifact_id);

    let reconciled_fp = input.fingerprint.map(|raw| {
        crate::map_classifier::reconcile_fingerprint_with_isa(
            raw.clone(),
            input.mcu_report.arch,
            input.xref_report,
            None,
        )
    });
    let fp = reconciled_fp.as_ref();
    let known_fp = fp.filter(|f| f.identity_status != EcuIdentityStatus::Unknown);
    let expected_family_arches: Vec<McuArch> = known_fp
        .and_then(|f| expected_mcu_arches_for_family(&f.family))
        .map(|s| s.to_vec())
        .unwrap_or_default();
    let has_family_arch_constraint = known_fp
        .and_then(|f| expected_mcu_arches_for_family(&f.family))
        .is_some();

    let verification_state =
        classify_mcu_arch_verification_with_xref(fp, input.mcu_report.arch, input.xref_report);

    let mut hypotheses: Vec<McuHypothesisRecord> = Vec::new();
    let mut contradicted_arches: Vec<String> = Vec::new();
    let mut identity_roots: Vec<SignalRoot> = Vec::new();
    let mut ev_identity_id: Option<String> = None;

    // 1. ECU identity goes onto EcuIdentity / EcuVariant ONLY — NEVER counted as direct MCU ISA source.
    if let Some(f) = fp {
        if f.identity_status != EcuIdentityStatus::Unknown {
            identity_roots = build_rom_identity_roots(&artifact.artifact_id, f);
            let id_desc = EvidencePayloadDescriptor {
                dimension: ConfidenceDimension::EcuIdentity,
                polarity: if f.identity_status == EcuIdentityStatus::Conflict {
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
                equation: None,
                unit: None,
                semantic_label: Some(f.family.clone()),
                extra_detail: Some(format!("status={:?}", f.identity_status)),
            };
            let id_status = if f.identity_status == EcuIdentityStatus::Confirmed {
                VerificationStatus::CheckedValid
            } else if f.identity_status == EcuIdentityStatus::Conflict {
                VerificationStatus::CheckedFailed
            } else {
                VerificationStatus::Unverified
            };
            let eid = format!("ev_identity_{}", artifact.artifact_id);
            let rec = build_evidence_record(RecordSpec {
                evidence_id: eid.clone(),
                evidence_type: "ecu_fingerprint",
                producer_id: "identify_ecu_rom",
                artifact: &artifact,
                target_key: &target_key,
                descriptor: &id_desc,
                source_tier: SourceAuthorityTier::TierB,
                verification_status: id_status,
                signal_roots: identity_roots.clone(),
                relations: Vec::new(),
                derived_only: false,
                max_cap: if f.identity_status == EcuIdentityStatus::Confirmed {
                    DimensionConfidence::Verified
                } else {
                    DimensionConfidence::Probable
                },
                summary: format!("ECU identity {} ({:?})", f.family, f.identity_status),
            });
            store.insert_record(rec);
            ev_identity_id = Some(eid);

            if !f.part_numbers.is_empty() || !f.cal_ids.is_empty() || !f.hw_numbers.is_empty() {
                let var_label = f
                    .part_numbers
                    .first()
                    .or_else(|| f.cal_ids.first())
                    .or_else(|| f.hw_numbers.first())
                    .cloned()
                    .unwrap_or_default();
                let var_desc = EvidencePayloadDescriptor {
                    dimension: ConfidenceDimension::EcuVariant,
                    polarity: EvidencePolarity::Supports,
                    addr_range: None,
                    rows_cols: None,
                    layout_tag: None,
                    axis_tag: None,
                    dtype: None,
                    endian: None,
                    signed_tag: None,
                    equation: None,
                    unit: None,
                    semantic_label: Some(var_label.clone()),
                    extra_detail: f.variant.clone(),
                };
                let vrec = build_evidence_record(RecordSpec {
                    evidence_id: format!("ev_variant_{}", artifact.artifact_id),
                    evidence_type: "ecu_variant",
                    producer_id: "identify_ecu_rom",
                    artifact: &artifact,
                    target_key: &target_key,
                    descriptor: &var_desc,
                    source_tier: SourceAuthorityTier::TierB,
                    verification_status: VerificationStatus::CheckedValid,
                    signal_roots: identity_roots.clone(),
                    relations: Vec::new(),
                    derived_only: false,
                    max_cap: DimensionConfidence::Verified,
                    summary: format!("Variant token '{var_label}' verified in ROM"),
                });
                store.insert_record(vrec);
            }
        }
    }

    // 2. Preserve raw mcu_arch detector output as an inspectable hypothesis record.
    let mut derived_only_flag = false;
    if input.mcu_report.arch != McuArch::Unknown {
        let mcu_arch = input.mcu_report.arch;
        let mcu_label = format_mcu_arch_label(mcu_arch);
        let is_derived_marker = mcu_arch_is_family_derived_only(mcu_arch);
        let contradicts_family =
            has_family_arch_constraint && !expected_family_arches.contains(&mcu_arch);

        let (roots, relations, derived_only, max_cap, ver_status) = if is_derived_marker {
            let shared_roots = if identity_roots.is_empty() {
                vec![SignalRoot::RomByteSpan {
                    artifact_id: artifact.artifact_id.clone(),
                    start: 0,
                    end: 0,
                    tag: "renesas_5a5a_or_32990".to_string(),
                }]
            } else {
                identity_roots.clone()
            };
            let rels = if let Some(ref eid) = ev_identity_id {
                vec![EvidenceRelation::DerivedFrom {
                    parent_evidence_id: eid.clone(),
                }]
            } else {
                Vec::new()
            };
            (
                shared_roots,
                rels,
                true,
                DimensionConfidence::WeakEvidence,
                VerificationStatus::Unverified,
            )
        } else {
            (
                vec![SignalRoot::IsaOpcodeVectorScan {
                    artifact_id: artifact.artifact_id.clone(),
                    arch_family: mcu_label.clone(),
                }],
                Vec::new(),
                false,
                DimensionConfidence::Probable,
                if contradicts_family {
                    VerificationStatus::CheckedFailed
                } else {
                    VerificationStatus::CheckedValid
                },
            )
        };

        let raw_ev_id = format!("ev_mcu_arch_raw_{}", artifact.artifact_id);
        let raw_desc = EvidencePayloadDescriptor {
            dimension: ConfidenceDimension::McuArchitecture,
            polarity: EvidencePolarity::Supports,
            addr_range: None,
            rows_cols: None,
            layout_tag: Some("mcu_arch_detector".to_string()),
            axis_tag: None,
            dtype: None,
            endian: None,
            signed_tag: None,
            equation: None,
            unit: None,
            semantic_label: Some(mcu_label.clone()),
            extra_detail: Some(format!("confidence={:.2}", input.mcu_report.confidence)),
        };
        let raw_rec = build_evidence_record(RecordSpec {
            evidence_id: raw_ev_id.clone(),
            evidence_type: "mcu_arch_raw",
            producer_id: "mcu_arch",
            artifact: &artifact,
            target_key: &target_key,
            descriptor: &raw_desc,
            source_tier: SourceAuthorityTier::TierC,
            verification_status: ver_status,
            signal_roots: roots,
            relations,
            derived_only,
            max_cap,
            summary: format!(
                "Raw mcu_arch::detect_mcu_arch proposed {} (confidence {:.2})",
                mcu_label, input.mcu_report.confidence
            ),
        });
        store.insert_record(raw_rec);

        let mut hyp_supporting = vec![raw_ev_id.clone()];
        let mut hyp_contradicting = Vec::new();
        let hyp_status = if contradicts_family {
            let contra_id = format!("ev_family_contra_mcu_{}", artifact.artifact_id);
            let fam_name = known_fp.map(|f| f.family.as_str()).unwrap_or("Unknown");
            let contra_desc = EvidencePayloadDescriptor {
                dimension: ConfidenceDimension::McuArchitecture,
                polarity: EvidencePolarity::Contradicts,
                addr_range: None,
                rows_cols: None,
                layout_tag: Some("family_arch_constraint".to_string()),
                axis_tag: None,
                dtype: None,
                endian: None,
                signed_tag: None,
                equation: None,
                unit: None,
                semantic_label: Some(mcu_label.clone()),
                extra_detail: Some(format!("incompatible_with={fam_name}")),
            };
            let contra_rec = build_evidence_record(RecordSpec {
                evidence_id: contra_id.clone(),
                evidence_type: "family_mcu_contradiction",
                producer_id: "ecu_fingerprint",
                artifact: &artifact,
                target_key: &target_key,
                descriptor: &contra_desc,
                source_tier: SourceAuthorityTier::TierB,
                verification_status: VerificationStatus::CheckedValid,
                signal_roots: identity_roots.clone(),
                relations: vec![EvidenceRelation::Contradicts {
                    peer_evidence_id: raw_ev_id.clone(),
                    reason: format!("{mcu_label} is incompatible with family '{fam_name}'"),
                }],
                derived_only: false,
                max_cap: DimensionConfidence::Contradicted,
                summary: format!(
                    "Raw {mcu_label} hypothesis contradicted by ECU family '{fam_name}'"
                ),
            });
            store.insert_record(contra_rec);
            hyp_contradicting.push(contra_id);
            if !contradicted_arches.contains(&mcu_label) {
                contradicted_arches.push(mcu_label.clone());
            }
            HypothesisStatus::Contradicted
        } else if is_derived_marker {
            let xref_agrees = input.xref_report.is_some_and(|x| {
                x.confidence_pairs > 0 && mcu_arch_matches_cpu_arch(mcu_arch, x.arch)
            });
            if xref_agrees {
                if let Some(x) = input.xref_report {
                    hyp_supporting.push(format!(
                        "ev_code_xref_{:?}_{}",
                        x.arch, artifact.artifact_id
                    ));
                }
                HypothesisStatus::Corroborated
            } else {
                derived_only_flag = true;
                HypothesisStatus::DerivedOnly
            }
        } else if known_fp.is_none() || !has_family_arch_constraint {
            HypothesisStatus::UnverifiedRaw
        } else {
            HypothesisStatus::Corroborated
        };

        let rationale = match hyp_status {
            HypothesisStatus::Contradicted => format!(
                "Raw heuristic {} ({:.2}) contradicts ECU family compatibility; preserved as contradicted hypothesis",
                mcu_label, input.mcu_report.confidence
            ),
            HypothesisStatus::DerivedOnly => format!(
                "Raw {} marker shares SignalRoot with ECU family fingerprint; zero independent multi-word ISA pairs corroborate it",
                mcu_label
            ),
            HypothesisStatus::UnverifiedRaw => format!(
                "Structural ISA walker detected {} ({:.2}) without confirmed family identity",
                mcu_label, input.mcu_report.confidence
            ),
            HypothesisStatus::Corroborated => format!(
                "Raw {} detection corroborated without shared-signal circularity",
                mcu_label
            ),
        };

        hypotheses.push(McuHypothesisRecord {
            hypothesis_arch: mcu_label,
            producer_id: "mcu_arch".to_string(),
            raw_detector_confidence: Some(input.mcu_report.confidence),
            status: hyp_status,
            supporting_evidence_ids: hyp_supporting,
            contradicting_evidence_ids: hyp_contradicting,
            rationale,
        });
    }

    // 3. Independent multi-word ISA instruction-pair evidence from code_xref.
    let mut xref_confirmed_arch: Option<McuArch> = None;
    if let Some(xref) = input.xref_report {
        if xref.arch != CpuArch::None && xref.confidence_pairs > 0 {
            let xref_label = xref.arch.as_label().to_string();
            let xref_ev_id = format!("ev_code_xref_{:?}_{}", xref.arch, artifact.artifact_id);
            let expected_cpus = known_fp.and_then(|f| expected_cpu_arches_for_family(&f.family));
            let agrees_with_expected = if has_family_arch_constraint {
                expected_family_arches
                    .iter()
                    .any(|&exp| mcu_arch_matches_cpu_arch(exp, xref.arch))
            } else if let Some(cpus) = expected_cpus {
                cpus.contains(&xref.arch)
            } else {
                true
            };

            let xref_desc = EvidencePayloadDescriptor {
                dimension: ConfidenceDimension::McuArchitecture,
                polarity: EvidencePolarity::Supports,
                addr_range: None,
                rows_cols: None,
                layout_tag: Some("code_xref_multiword".to_string()),
                axis_tag: None,
                dtype: None,
                endian: None,
                signed_tag: None,
                equation: None,
                unit: None,
                semantic_label: Some(xref_label.clone()),
                extra_detail: Some(format!("confidence_pairs={}", xref.confidence_pairs)),
            };
            let xref_rec = build_evidence_record(RecordSpec {
                evidence_id: xref_ev_id.clone(),
                evidence_type: "code_xref_isa",
                producer_id: "code_xref",
                artifact: &artifact,
                target_key: &target_key,
                descriptor: &xref_desc,
                source_tier: SourceAuthorityTier::TierB,
                verification_status: if agrees_with_expected {
                    VerificationStatus::CheckedValid
                } else {
                    VerificationStatus::CheckedFailed
                },
                signal_roots: vec![SignalRoot::IsaMultiWordPairScan {
                    artifact_id: artifact.artifact_id.clone(),
                    arch_family: format!("{:?}", xref.arch),
                }],
                relations: if !has_family_arch_constraint
                    && input.mcu_report.arch != McuArch::Unknown
                    && !mcu_arch_matches_cpu_arch(input.mcu_report.arch, xref.arch)
                {
                    vec![EvidenceRelation::Contradicts {
                        peer_evidence_id: format!("ev_mcu_arch_raw_{}", artifact.artifact_id),
                        reason: format!(
                            "code_xref {xref_label} conflicts with raw mcu_arch {:?} without family oracle",
                            input.mcu_report.arch
                        ),
                    }]
                } else {
                    Vec::new()
                },
                derived_only: false,
                max_cap: DimensionConfidence::Probable,
                summary: format!(
                    "code_xref multi-word ISA scan found {} pairs for {}",
                    xref.confidence_pairs, xref_label
                ),
            });
            store.insert_record(xref_rec);

            let conflicting_unmapped_detectors = !has_family_arch_constraint
                && input.mcu_report.arch != McuArch::Unknown
                && !mcu_arch_matches_cpu_arch(input.mcu_report.arch, xref.arch);
            let matched_expected_arch = expected_family_arches
                .iter()
                .copied()
                .find(|&exp| mcu_arch_matches_cpu_arch(exp, xref.arch));
            if agrees_with_expected && !conflicting_unmapped_detectors {
                xref_confirmed_arch = matched_expected_arch.or(match xref.arch {
                    CpuArch::Tricore => Some(McuArch::TriCore),
                    CpuArch::SuperH => Some(McuArch::SuperH),
                    CpuArch::C166 => Some(McuArch::C166),
                    CpuArch::M68k => Some(McuArch::M68k),
                    _ => None,
                });
            } else {
                contradicted_arches.push(xref_label.clone());
                if conflicting_unmapped_detectors {
                    let raw_label = format_mcu_arch_label(input.mcu_report.arch);
                    if !contradicted_arches.contains(&raw_label) {
                        contradicted_arches.push(raw_label);
                    }
                }
            }

            hypotheses.push(McuHypothesisRecord {
                hypothesis_arch: xref_label,
                producer_id: "code_xref".to_string(),
                raw_detector_confidence: None,
                status: if !agrees_with_expected {
                    HypothesisStatus::Contradicted
                } else if known_fp.is_none() || !has_family_arch_constraint {
                    HypothesisStatus::UnverifiedRaw
                } else {
                    HypothesisStatus::Corroborated
                },
                supporting_evidence_ids: vec![xref_ev_id],
                contradicting_evidence_ids: Vec::new(),
                rationale: format!(
                    "Independent multi-word opcode-pair scan ({} pairs, base 0x{:08X})",
                    xref.confidence_pairs, xref.inferred_flash_base
                ),
            });
        }
    }

    // 4. Optional physical PCB / chip die marking inspection.
    let mut physical_silicon = PhysicalSiliconStatus::default();
    let mut physical_arch: Option<McuArch> = None;
    if let Some(phys) = input.physical_inspection {
        let matches_expected =
            !has_family_arch_constraint || expected_family_arches.contains(&phys.observed_arch);
        let phys_artifact = OriginArtifact {
            artifact_id: format!("phys:{}", phys.chip_marking),
            artifact_kind: ArtifactKind::HardwareInspection,
            source_ref: phys.inspector_ref.clone(),
            source_dataset_id: None,
            source_sha256: Some(sha256_hex(phys.chip_marking.as_bytes())),
            normalized_content_sha256: Some(sha256_hex(phys.chip_marking.as_bytes())),
            content_hash_available: true,
            observed_timestamp: None,
            timestamp_is_cryptographic_proof: false,
        };
        store.register_artifact(phys_artifact.clone());
        let phys_desc = EvidencePayloadDescriptor {
            dimension: ConfidenceDimension::McuArchitecture,
            polarity: if matches_expected {
                EvidencePolarity::Supports
            } else {
                EvidencePolarity::Contradicts
            },
            addr_range: None,
            rows_cols: None,
            layout_tag: Some("physical_chip_marking".to_string()),
            axis_tag: None,
            dtype: None,
            endian: None,
            signed_tag: None,
            equation: None,
            unit: None,
            semantic_label: Some(phys.chip_marking.clone()),
            extra_detail: Some(format_mcu_arch_label(phys.observed_arch)),
        };
        let phys_rec = build_evidence_record(RecordSpec {
            evidence_id: format!("ev_phys_{}", phys.chip_marking),
            evidence_type: "physical_silicon",
            producer_id: "manual_pcb_inspection",
            artifact: &phys_artifact,
            target_key: &target_key,
            descriptor: &phys_desc,
            source_tier: SourceAuthorityTier::TierA,
            verification_status: if matches_expected {
                VerificationStatus::CheckedValid
            } else {
                VerificationStatus::CheckedFailed
            },
            signal_roots: vec![SignalRoot::PhysicalChipMarking {
                marking_id: phys.chip_marking.clone(),
            }],
            relations: Vec::new(),
            derived_only: false,
            max_cap: DimensionConfidence::Verified,
            summary: format!("Physical die marking '{}'", phys.chip_marking),
        });
        store.insert_record(phys_rec);
        let state = if matches_expected {
            physical_arch = Some(phys.observed_arch);
            DimensionConfidence::Verified
        } else {
            contradicted_arches.push(format_mcu_arch_label(phys.observed_arch));
            DimensionConfidence::Contradicted
        };
        physical_silicon = PhysicalSiliconStatus {
            inspected: true,
            chip_marking: Some(phys.chip_marking.clone()),
            state,
            note: format!("Physical inspection: {}", phys.inspector_ref),
        };
    }

    let profile = store.build_profile(&target_key);
    let mcu_dim_entry = profile
        .dimensions
        .get(&ConfidenceDimension::McuArchitecture)
        .cloned()
        .unwrap_or_default();
    let direct_isa_count = mcu_dim_entry.direct_independent_source_count;
    let has_contradicted_hypothesis = !contradicted_arches.is_empty();

    // Actual architecture stays strictly None/Unknown on K61-601 or when only derived markers exist,
    // while allowing family-corroborated code_xref to survive a false raw mcu_arch heuristic (e.g. ME7.1).
    let (inferred_arch, actual_state) = if let Some(arch) = physical_arch {
        (Some(arch), DimensionConfidence::Verified)
    } else if verification_state == McuArchVerificationState::IndependentlyCorroborated
        || (direct_isa_count > 0
            && verification_state == McuArchVerificationState::UnverifiedRaw
            && !has_contradicted_hypothesis)
        || (has_family_arch_constraint && xref_confirmed_arch.is_some())
    {
        let candidate = xref_confirmed_arch.or(
            if input.mcu_report.arch != McuArch::Unknown
                && verification_state != McuArchVerificationState::ContradictsFamily
            {
                Some(input.mcu_report.arch)
            } else {
                None
            },
        );
        let st = if direct_isa_count >= 2
            && verification_state == McuArchVerificationState::IndependentlyCorroborated
        {
            DimensionConfidence::Verified
        } else if candidate.is_some() {
            DimensionConfidence::Probable
        } else {
            DimensionConfidence::Unknown
        };
        (candidate, st)
    } else if derived_only_flag && !has_contradicted_hypothesis {
        (None, DimensionConfidence::WeakEvidence)
    } else {
        (None, DimensionConfidence::Unknown)
    };

    let mut external_supporting_refs = default_external_refs_for_fingerprint(fp);
    for r in input.extra_external_refs {
        if !external_supporting_refs.contains(r) {
            external_supporting_refs.push(r.clone());
        }
    }

    let evidence_records: Vec<EvidenceRecord> = store.records.values().cloned().collect();

    McuArchitectureAssessment {
        verification_state,
        expected_family_arches,
        hypotheses,
        actual_architecture: ActualMcuArchitecture {
            inferred_arch,
            state: actual_state,
            direct_isa_source_count: direct_isa_count,
            derived_only: derived_only_flag,
            has_contradicted_hypothesis,
            contradicted_arches,
        },
        external_supporting_refs,
        physical_silicon,
        confidence_profile: profile,
        evidence_records,
    }
}
