use kivi_defs::model::Definitions;
use kivi_defs::patch::SignatureMatchResult;
use kivi_defs::xdf::definitions_to_workspace_maps;

pub(crate) struct DefinitionsSafetyEvaluation {
    pub verification: kivi_scanner::pair_verify::DetailedContentVerdict,
    pub identity: kivi_scanner::rom_identity::IdentityVerification,
    pub signature: SignatureMatchResult,
    pub compatibility_report:
        Option<kivi_scanner::definition_compatibility::DefinitionCompatibilityReport>,
    pub gate_reason: Option<String>,
}

#[allow(dead_code)]
pub(crate) fn evaluate_safety_gate_from_parts(
    verification: kivi_scanner::pair_verify::DetailedContentVerdict,
    identity: kivi_scanner::rom_identity::IdentityVerification,
    signature: SignatureMatchResult,
) -> DefinitionsSafetyEvaluation {
    evaluate_safety_gate_with_compat(verification, identity, signature, None)
}

pub(crate) fn evaluate_safety_gate_with_compat(
    verification: kivi_scanner::pair_verify::DetailedContentVerdict,
    identity: kivi_scanner::rom_identity::IdentityVerification,
    signature: SignatureMatchResult,
    compatibility_report: Option<
        kivi_scanner::definition_compatibility::DefinitionCompatibilityReport,
    >,
) -> DefinitionsSafetyEvaluation {
    use kivi_scanner::definition_compatibility::DefinitionCompatibilityGrade;
    use kivi_scanner::pair_verify::MatchLevel;
    use kivi_scanner::rom_identity::IdentityStatus;

    let sig_failed = signature.has_signatures && !signature.matched;
    let id_conflict = identity.status == IdentityStatus::Conflict;
    let content_mismatch = verification.match_level == MatchLevel::Mismatch;
    let unconfirmed_warning = verification.match_level == MatchLevel::Warning
        && identity.status != IdentityStatus::Confirmed
        && !signature.matched;
    let compat_gated = compatibility_report
        .as_ref()
        .is_some_and(|c| match c.grade {
            DefinitionCompatibilityGrade::ExactVerifiedMatch
            | DefinitionCompatibilityGrade::StrongProbableMatch => false,
            DefinitionCompatibilityGrade::AmbiguousCompatibility
            | DefinitionCompatibilityGrade::IncompatibleDefinition => true,
            DefinitionCompatibilityGrade::InsufficientEvidence => {
                // Table A4: 0-table / unparseable / encrypted definitions are blocked unless forced;
                // clean 1-3 table definitions remain loadable with an InsufficientEvidence notice.
                c.metrics.n_flash_expected == 0
                    || c.metrics.tables_in_rom == 0
                    || c.metrics.parse_failed
                    || c.metrics.encrypted_without_key
            }
            DefinitionCompatibilityGrade::PartialCompatibility => {
                // Gate multi-table (>=4 flash items or >=2 varying maps) and any structural defect
                // (OOB, code overlap, 0xFF erasure, size mismatch, or failed ROM-backed axes), while
                // letting clean single-table test fixtures (e.g., 1x 3x3 spike or 2x4 ramp) load.
                c.metrics.n_flash_expected >= 4
                    || c.metrics.n_multi_cell_in_rom >= 2
                    || c.metrics.n_unprojectable_or_oob > 0
                    || c.metrics.n_code_overlap_in_rom > 0
                    || c.metrics.n_blank_erased_in_rom > 0
                    || c.metrics.size_mismatch
                    || (c.axis_summary.axes_rom_checked > 0 && c.axis_summary.axes_rom_valid == 0)
            }
        });

    let mut reasons = Vec::new();
    if sig_failed {
        reasons.push("Default Def Signature check failed against loaded ROM bytes".to_string());
    }
    if id_conflict {
        reasons.push(identity.conflict_detail.clone().unwrap_or_else(|| {
            "ECU/variant identity conflict between ROM and definition".to_string()
        }));
    }
    if content_mismatch {
        reasons.push(format!(
            "Content verification mismatch ({})",
            verification.summary
        ));
    } else if unconfirmed_warning {
        reasons.push(format!(
            "Content verification warning without confirmed identity/signature ({})",
            verification.summary
        ));
    }
    if compat_gated && reasons.is_empty() {
        if let Some(ref c) = compatibility_report {
            reasons.push(format!(
                "Compatibility gate {:?} ({}): {}",
                c.grade, c.winning_rule_id, c.winning_reason
            ));
        }
    }

    let gate_reason = if reasons.is_empty() {
        None
    } else {
        Some(reasons.join("; "))
    };

    DefinitionsSafetyEvaluation {
        verification,
        identity,
        signature,
        compatibility_report,
        gate_reason,
    }
}

pub(crate) fn evaluate_definitions_safety_gate(
    rom: &[u8],
    defs: &Definitions,
    file_name: Option<&str>,
    precomputed_verdict: Option<kivi_scanner::pair_verify::DetailedContentVerdict>,
) -> DefinitionsSafetyEvaluation {
    let unhydrated_maps = definitions_to_workspace_maps(defs);
    let specs = kivi_scanner::pair_verify::specs_from_map_defs(&unhydrated_maps);
    let verification = precomputed_verdict
        .unwrap_or_else(|| kivi_scanner::pair_verify::verify_tables_detailed(rom, &specs));
    let fname = file_name.unwrap_or("");
    let compatibility = kivi_scanner::definition_compatibility::evaluate_xdf_compatibility(
        rom, defs, fname, false, false,
    );
    let identity = compatibility.identity.clone();
    let signature = compatibility.signature.clone();
    evaluate_safety_gate_with_compat(verification, identity, signature, Some(compatibility))
}


pub(crate) fn compute_workspace_map_confirmations(
    rom_bytes: &[u8],
    defs: &Definitions,
    def_label: &str,
    def_raw_bytes: &[u8],
    compat: &kivi_scanner::definition_compatibility::DefinitionCompatibilityReport,
    source_tier: kivi_scanner::confidence_provenance::SourceAuthorityTier,
) -> kivi_scanner::map_confirmation::WorkspaceMapConfirmationSummary {
    let rom_sha = kivi_scanner::confidence_provenance::sha256_hex(rom_bytes);
    let def_sha = kivi_scanner::confidence_provenance::normalized_text_sha256(def_raw_bytes);
    let raw_fp = kivi_scanner::ecu_fingerprint::identify_ecu_rom(rom_bytes);
    let mcu_report = kivi_scanner::mcu_arch::detect_mcu_arch(rom_bytes);
    let xref_report = kivi_scanner::rom_memory_map::analyze_code_xrefs_for_rom(rom_bytes);
    let fp = kivi_scanner::map_classifier::reconcile_fingerprint_with_isa(
        raw_fp,
        mcu_report.arch,
        Some(&xref_report),
        Some(rom_bytes.len()),
    );
    let rom_mem_map = kivi_scanner::rom_memory_map::analyze_rom_memory_map_with_xref(
        rom_bytes,
        &[],
        Some(&xref_report),
    );
    let mcu_assessment = kivi_scanner::mcu_verification::assess_mcu_architecture(
        kivi_scanner::mcu_verification::McuVerificationInput {
            artifact: kivi_scanner::confidence_provenance::OriginArtifact {
                artifact_id: format!("rom:{rom_sha}"),
                artifact_kind: kivi_scanner::confidence_provenance::ArtifactKind::RomBinary,
                source_ref: "workspace_rom".to_string(),
                source_dataset_id: None,
                source_sha256: Some(rom_sha.clone()),
                normalized_content_sha256: Some(rom_sha.clone()),
                content_hash_available: true,
                observed_timestamp: None,
                timestamp_is_cryptographic_proof: false,
            },
            fingerprint: Some(&fp),
            mcu_report: &mcu_report,
            xref_report: Some(&xref_report),
            physical_inspection: None,
            extra_external_refs: &[],
        },
    );
    kivi_scanner::map_confirmation::evaluate_xdf_workspace_confirmations(
        defs,
        compat,
        def_label,
        &def_sha,
        &rom_sha,
        rom_bytes.len(),
        source_tier,
        Some(&mcu_assessment),
        Some(&xref_report),
        Some(&rom_mem_map),
    )
}

