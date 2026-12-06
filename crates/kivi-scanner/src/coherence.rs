//! Cross-checks ECU identity, detected CPU instruction set architecture,
//! and checksum verifier agreement (`Agree | Stale | Gap | Conflict | Na`).
//!
//! Model adapted from `openremap-core` (`openremap/core/services/coherence.py`),
//! licensed under the MIT License (Copyright (c) 2026 v-arapidis).

use serde::{Deserialize, Serialize};

use crate::code_xref::{CodeXrefReport, CpuArch};
use crate::confidence_provenance::{sha256_hex, ArtifactKind, OriginArtifact};
use crate::ecu_fingerprint::{EcuFingerprint, EcuIdentityStatus};
use crate::map_classifier::{
    classify_mcu_arch_verification_with_xref, detect_identity_isa_contradiction,
    expected_cpu_arches_for_family, reconcile_fingerprint_with_isa, McuArchVerificationState,
};
use crate::mcu_arch::{McuArch, McuArchReport};
use crate::mcu_verification::{
    assess_mcu_architecture, McuArchitectureAssessment, McuVerificationInput,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoherenceStatus {
    Na,
    Agree,
    Gap,
    Stale,
    Conflict,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoherenceChecksumObservation {
    pub detector: String,
    pub family_hint: String,
    pub verified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoherenceCheckItem {
    pub dimension: String,
    pub status: CoherenceStatus,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoherenceReport {
    pub status: CoherenceStatus,
    pub conflict: bool,
    pub expected_arch: Option<McuArch>,
    pub detected_arch: McuArch,
    pub checks: Vec<CoherenceCheckItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verification_state: Option<McuArchVerificationState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcu_assessment: Option<McuArchitectureAssessment>,
}

/// Maps a known `(manufacturer, family)` identity string to its expected MCU ISA.
pub fn expected_arch_for_family(manufacturer: &str, family: &str) -> Option<McuArch> {
    let m = manufacturer.to_ascii_lowercase();
    let f = family.to_ascii_lowercase();

    if f.contains("rh850") {
        return Some(McuArch::Rh850);
    }
    if f.contains("v850") {
        return Some(McuArch::V850);
    }
    if f.contains("edc17")
        || f.contains("med17")
        || f.contains("me17")
        || f.contains("mevd17")
        || f.contains("pcr2.1")
        || f.contains("msd80")
        || f.contains("msd81")
        || f.contains("msv80")
        || f.contains("msv90")
        || f.contains("sim2k-250")
        || f.contains("sim2k-260")
        || f.contains("sid208")
        || f.contains("sid209")
    {
        return Some(McuArch::TriCore);
    }
    if f.contains("sh705")
        || f.contains("sh725")
        || f.contains("dcm3.7")
        || (m.contains("denso") && !f.contains("hc16"))
        || m.contains("hitachi")
    {
        return Some(McuArch::SuperH);
    }
    if f.contains("iaw 4lv") || f.contains("m68k") {
        return Some(McuArch::M68k);
    }
    if f.contains("me7") || f.contains("edc15") || f.contains("m1.5") || f.contains("ems2000") || f.contains("sid801") {
        return Some(McuArch::C166);
    }
    if f.contains("lh") || f.contains("m1.x") || f.contains("m2.x") || f.contains("mono") {
        return Some(McuArch::Mcs51);
    }
    None
}

fn family_matches_hint(hint: &str, identity: &EcuFingerprint) -> bool {
    let h = hint.trim().to_ascii_lowercase();
    if h.is_empty() {
        return false;
    }
    identity.family.to_ascii_lowercase().contains(&h)
        || identity.manufacturer.to_ascii_lowercase().contains(&h)
}

fn check_identity_checksums(
    identity: &EcuFingerprint,
    checksums: &[CoherenceChecksumObservation],
) -> CoherenceCheckItem {
    if checksums.is_empty() {
        return CoherenceCheckItem {
            dimension: "identity_checksum".to_string(),
            status: CoherenceStatus::Gap,
            detail: "No OEM checksum detector matched this binary".to_string(),
        };
    }

    if identity.identity_status == EcuIdentityStatus::Conflict {
        let names = checksums
            .iter()
            .map(|c| c.detector.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        return CoherenceCheckItem {
            dimension: "identity_checksum".to_string(),
            status: CoherenceStatus::Conflict,
            detail: if names.is_empty() {
                format!(
                    "ECU identity {} {} is contradicted; checksum corroboration blocked",
                    identity.manufacturer, identity.family
                )
            } else {
                format!(
                    "Checksum ({names}) cannot corroborate contradicted ECU identity ({} {})",
                    identity.manufacturer, identity.family
                )
            },
        };
    }

    let known_family = !identity.family.eq_ignore_ascii_case("unknown")
        && !identity.manufacturer.eq_ignore_ascii_case("unknown");
    if !known_family {
        let names = checksums
            .iter()
            .map(|c| c.detector.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        return CoherenceCheckItem {
            dimension: "identity_checksum".to_string(),
            status: CoherenceStatus::Gap,
            detail: format!("Checksum ({names}) ran but identity family is unknown"),
        };
    }

    let conflicting: Vec<&str> = checksums
        .iter()
        .filter(|c| c.verified && !c.family_hint.is_empty() && !family_matches_hint(&c.family_hint, identity))
        .map(|c| c.detector.as_str())
        .collect();
    if !conflicting.is_empty() {
        return CoherenceCheckItem {
            dimension: "identity_checksum".to_string(),
            status: CoherenceStatus::Conflict,
            detail: format!(
                "Verified checksum(s) [{}] conflict with identity {} {}",
                conflicting.join(", "),
                identity.manufacturer,
                identity.family
            ),
        };
    }

    let agreeing: Vec<&CoherenceChecksumObservation> = checksums
        .iter()
        .filter(|c| family_matches_hint(&c.family_hint, identity))
        .collect();
    if agreeing.is_empty() {
        return CoherenceCheckItem {
            dimension: "identity_checksum".to_string(),
            status: CoherenceStatus::Gap,
            detail: "Checksum detector(s) do not map to identified ECU family".to_string(),
        };
    }

    if agreeing.iter().all(|c| c.verified) {
        return CoherenceCheckItem {
            dimension: "identity_checksum".to_string(),
            status: CoherenceStatus::Agree,
            detail: format!("Checksum agrees with {} {}", identity.manufacturer, identity.family),
        };
    }

    CoherenceCheckItem {
        dimension: "identity_checksum".to_string(),
        status: CoherenceStatus::Stale,
        detail: format!(
            "Checksum matches {} {} but does not verify (tuned / needs recalculation)",
            identity.manufacturer, identity.family
        ),
    }
}

fn check_identity_arch(
    identity: &EcuFingerprint,
    arch_report: &McuArchReport,
    expected_arch: Option<McuArch>,
    verification_state: McuArchVerificationState,
    xref_report: Option<&CodeXrefReport>,
) -> CoherenceCheckItem {
    if let Some(reason) =
        detect_identity_isa_contradiction(Some(identity), arch_report.arch, xref_report, None)
    {
        return CoherenceCheckItem {
            dimension: "identity_arch".to_string(),
            status: CoherenceStatus::Conflict,
            detail: reason,
        };
    }
    if let (Some(expected_cpus), Some(xr)) =
        (expected_cpu_arches_for_family(&identity.family), xref_report)
    {
        if xr.arch != CpuArch::None
            && xr.confidence_pairs >= 50
            && !expected_cpus.contains(&xr.arch)
        {
            return CoherenceCheckItem {
                dimension: "identity_arch".to_string(),
                status: CoherenceStatus::Conflict,
                detail: format!(
                    "Detected code_xref {} ({} pairs) conflicts with ECU family {}",
                    xr.arch.as_label(),
                    xr.confidence_pairs,
                    identity.family
                ),
            };
        }
    }
    if arch_report.arch == McuArch::Unknown {
        return CoherenceCheckItem {
            dimension: "identity_arch".to_string(),
            status: CoherenceStatus::Gap,
            detail: "CPU architecture scan was inconclusive".to_string(),
        };
    }

    if verification_state == McuArchVerificationState::ContradictsFamily {
        return CoherenceCheckItem {
            dimension: "identity_arch".to_string(),
            status: CoherenceStatus::Conflict,
            detail: format!(
                "Detected CPU {:?} conflicts with ECU family {}",
                arch_report.arch, identity.family
            ),
        };
    }

    if verification_state == McuArchVerificationState::DerivedFromSameSignal {
        return CoherenceCheckItem {
            dimension: "identity_arch".to_string(),
            status: CoherenceStatus::Gap,
            detail: format!(
                "Detected CPU {:?} shares family markers with {} without independent multi-word ISA corroboration (derived_from_same_signal)",
                arch_report.arch, identity.family
            ),
        };
    }

    match expected_arch {
        None => CoherenceCheckItem {
            dimension: "identity_arch".to_string(),
            status: CoherenceStatus::Gap,
            detail: format!(
                "Detected CPU {:?} for unmapped family {}",
                arch_report.arch, identity.family
            ),
        },
        Some(expected) if expected == arch_report.arch => CoherenceCheckItem {
            dimension: "identity_arch".to_string(),
            status: CoherenceStatus::Agree,
            detail: format!("Detected CPU {:?} matches {}", arch_report.arch, identity.family),
        },
        Some(expected) => CoherenceCheckItem {
            dimension: "identity_arch".to_string(),
            status: CoherenceStatus::Conflict,
            detail: format!(
                "Detected CPU {:?} conflicts with expected {:?} for {}",
                arch_report.arch, expected, identity.family
            ),
        },
    }
}

/// Evaluates cross-checks between ECU identity, MCU architecture, and OEM checksums.
pub fn evaluate_coherence(
    identity: &EcuFingerprint,
    arch_report: &McuArchReport,
    checksums: &[CoherenceChecksumObservation],
) -> CoherenceReport {
    evaluate_coherence_with_xref(identity, arch_report, checksums, None)
}

/// Evaluates cross-checks including independent `code_xref` ISA corroboration and provenance.
pub fn evaluate_coherence_with_xref(
    identity: &EcuFingerprint,
    arch_report: &McuArchReport,
    checksums: &[CoherenceChecksumObservation],
    xref_report: Option<&CodeXrefReport>,
) -> CoherenceReport {
    let reconciled = reconcile_fingerprint_with_isa(
        identity.clone(),
        arch_report.arch,
        xref_report,
        None,
    );
    let expected_arch = expected_arch_for_family(&reconciled.manufacturer, &reconciled.family);
    let verification_state =
        classify_mcu_arch_verification_with_xref(Some(&reconciled), arch_report.arch, xref_report);
    let checks = vec![
        check_identity_checksums(&reconciled, checksums),
        check_identity_arch(
            &reconciled,
            arch_report,
            expected_arch,
            verification_state,
            xref_report,
        ),
    ];
    let status = checks
        .iter()
        .map(|c| c.status)
        .max()
        .unwrap_or(CoherenceStatus::Na);
    let conflict = checks.iter().any(|c| c.status == CoherenceStatus::Conflict);

    let synth_key = format!(
        "{}|{}|{:?}",
        reconciled.manufacturer, reconciled.family, arch_report.arch
    );
    let synth_sha = sha256_hex(synth_key.as_bytes());
    let artifact = OriginArtifact {
        artifact_id: format!("coherence:{synth_sha}"),
        artifact_kind: ArtifactKind::RomBinary,
        source_ref: format!("coherence:{}", reconciled.family),
        source_dataset_id: None,
        source_sha256: None,
        normalized_content_sha256: None,
        content_hash_available: false,
        observed_timestamp: None,
        timestamp_is_cryptographic_proof: false,
    };
    let mcu_assessment = assess_mcu_architecture(McuVerificationInput {
        artifact,
        fingerprint: Some(&reconciled),
        mcu_report: arch_report,
        xref_report,
        physical_inspection: None,
        extra_external_refs: &[],
    });

    CoherenceReport {
        status,
        conflict,
        expected_arch,
        detected_arch: arch_report.arch,
        checks,
        verification_state: Some(verification_state),
        mcu_assessment: Some(mcu_assessment),
    }
}
