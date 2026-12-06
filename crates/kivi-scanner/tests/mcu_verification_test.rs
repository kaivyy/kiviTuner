use kivi_scanner::blind_v3::{discover_blind_v3, BlindV3ScanOptions};
use kivi_scanner::code_xref::{analyze_code_xrefs, CodeXrefReport, CpuArch};
use kivi_scanner::coherence::{evaluate_coherence_with_xref, CoherenceStatus};
use kivi_scanner::confidence_provenance::{
    sha256_hex, ArtifactKind, ConfidenceDimension, DimensionConfidence, OriginArtifact,
};
use kivi_scanner::ecu_fingerprint::{identify_ecu_rom, EcuFingerprint, EcuIdentityStatus};
use kivi_scanner::map_classifier::{
    matches_mcu_arch, ClassifierIdentityContext, ClassifierIdentityState, McuArchVerificationState,
};
use kivi_scanner::mcu_arch::{detect_mcu_arch, McuArch, McuArchReport};
use kivi_scanner::mcu_verification::{
    assess_mcu_architecture, assess_mcu_architecture_from_rom, HypothesisStatus,
    McuVerificationInput, PhysicalChipInspection,
};

fn optional_env_dir(name: &str) -> Option<std::path::PathBuf> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .filter(|p| p.exists())
}

fn synthetic_shindengen_rh850() -> Vec<u8> {
    let mut rom = vec![0xFFu8; 256 * 1024];
    rom[0x100..0x112].copy_from_slice(b"SH850T01R100_PV103");
    rom[0x1000..0x1007].copy_from_slice(&[0x11, 0x12, 0x13, 0x14, 0x15, 0x15, 0x17]);
    let n = rom.len();
    rom[n - 4..n].copy_from_slice(&[0x5A, 0x5A, 0x5A, 0x5A]);
    rom
}

#[test]
fn non_circular_verification_blocks_shared_marker_promotion_and_identity_feedback() {
    let rom = synthetic_shindengen_rh850();
    let assessment = assess_mcu_architecture_from_rom(&rom, "synth_shindengen_rh850.bin");

    // Raw detector and ecu_fingerprint share 5A5A5A5A/SH850/W_KEYSIG with 0 ISA pair scans.
    assert_eq!(
        assessment.verification_state,
        McuArchVerificationState::DerivedFromSameSignal
    );
    assert!(assessment.actual_architecture.derived_only);
    assert_eq!(assessment.actual_architecture.direct_isa_source_count, 0);
    assert_eq!(assessment.actual_architecture.inferred_arch, None);
    assert_eq!(
        assessment.actual_architecture.state,
        DimensionConfidence::WeakEvidence
    );
    assert!(!assessment.physical_silicon.inspected);
    assert_eq!(
        assessment.physical_silicon.state,
        DimensionConfidence::Unknown
    );
    assert_eq!(assessment.hypotheses.len(), 1);
    assert_eq!(assessment.hypotheses[0].hypothesis_arch, "RH850");
    assert_eq!(
        assessment.hypotheses[0].status,
        HypothesisStatus::DerivedOnly
    );

    // Coherence must report Gap (non-independent markers), never false Agree and never Conflict.
    let fp = identify_ecu_rom(&rom);
    let arch = detect_mcu_arch(&rom);
    let xref = analyze_code_xrefs(&rom, &[]);
    let coh = evaluate_coherence_with_xref(&fp, &arch, &[], Some(&xref));
    assert_eq!(
        coh.verification_state,
        Some(McuArchVerificationState::DerivedFromSameSignal)
    );
    assert!(!coh.conflict);
    assert_eq!(coh.status, CoherenceStatus::Gap);

    // Raw MCU detection without family identity NEVER upgrades EcuIdentity or EcuVariant.
    let mut anon_rom_ctx =
        ClassifierIdentityContext::from_parts(None, McuArch::Rh850, Some(rom.len()), None);
    assert_eq!(
        anon_rom_ctx.identity_state,
        ClassifierIdentityState::Unknown
    );
    assert_eq!(
        anon_rom_ctx.mcu_arch_verified,
        McuArchVerificationState::UnverifiedRaw
    );
    let anon_assess = assess_mcu_architecture(McuVerificationInput {
        artifact: OriginArtifact {
            artifact_id: "rom:anon".to_string(),
            artifact_kind: ArtifactKind::RomBinary,
            source_ref: "anon.bin".to_string(),
            source_dataset_id: None,
            source_sha256: Some(sha256_hex(b"anon")),
            normalized_content_sha256: Some(sha256_hex(b"anon")),
            content_hash_available: true,
            observed_timestamp: None,
            timestamp_is_cryptographic_proof: false,
        },
        fingerprint: None,
        mcu_report: &arch,
        xref_report: None,
        physical_inspection: None,
        extra_external_refs: &[],
    });
    assert_eq!(
        anon_assess
            .confidence_profile
            .state_of(ConfidenceDimension::EcuIdentity),
        DimensionConfidence::Unknown
    );
    assert_eq!(
        anon_assess
            .confidence_profile
            .state_of(ConfidenceDimension::EcuVariant),
        DimensionConfidence::Unknown
    );
    anon_rom_ctx.mcu_arch_verified = McuArchVerificationState::DerivedFromSameSignal;
    assert!(matches_mcu_arch(&anon_rom_ctx, &[McuArch::Rh850]));
}

#[test]
fn disjoint_code_xref_and_physical_inspection_corroborate_without_circularity() {
    let rom = synthetic_shindengen_rh850();
    let fp = identify_ecu_rom(&rom);
    let mcu_report = detect_mcu_arch(&rom);
    let mut xref = CodeXrefReport::empty();
    xref.arch = CpuArch::Rh850V850;
    xref.confidence_pairs = 28;
    xref.inferred_flash_base = 0x0000_0000;

    let sha = sha256_hex(&rom);
    let artifact = OriginArtifact {
        artifact_id: format!("rom:{sha}"),
        artifact_kind: ArtifactKind::RomBinary,
        source_ref: "shindengen_with_xref.bin".to_string(),
        source_dataset_id: None,
        source_sha256: Some(sha.clone()),
        normalized_content_sha256: Some(sha.clone()),
        content_hash_available: true,
        observed_timestamp: None,
        timestamp_is_cryptographic_proof: false,
    };

    let corroborated = assess_mcu_architecture(McuVerificationInput {
        artifact: artifact.clone(),
        fingerprint: Some(&fp),
        mcu_report: &mcu_report,
        xref_report: Some(&xref),
        physical_inspection: None,
        extra_external_refs: &[],
    });
    assert_eq!(
        corroborated.verification_state,
        McuArchVerificationState::IndependentlyCorroborated
    );
    assert_eq!(
        corroborated.actual_architecture.inferred_arch,
        Some(McuArch::Rh850)
    );
    assert_eq!(
        corroborated.actual_architecture.state,
        DimensionConfidence::Probable
    );
    assert_eq!(corroborated.actual_architecture.direct_isa_source_count, 1);
    assert!(!corroborated.actual_architecture.derived_only);
    assert!(!corroborated.physical_silicon.inspected);
    assert_eq!(
        corroborated.physical_silicon.state,
        DimensionConfidence::Unknown
    );

    // Physical chip inspection upgrades physical_silicon and Verified actual architecture.
    let phys = PhysicalChipInspection {
        chip_marking: "R7F7015813AFP-C".to_string(),
        observed_arch: McuArch::Rh850,
        inspector_ref: "bench_microscope_photo_01".to_string(),
    };
    let physically_verified = assess_mcu_architecture(McuVerificationInput {
        artifact,
        fingerprint: Some(&fp),
        mcu_report: &mcu_report,
        xref_report: Some(&xref),
        physical_inspection: Some(&phys),
        extra_external_refs: &[],
    });
    assert!(physically_verified.physical_silicon.inspected);
    assert_eq!(
        physically_verified.physical_silicon.chip_marking.as_deref(),
        Some("R7F7015813AFP-C")
    );
    assert_eq!(
        physically_verified.physical_silicon.state,
        DimensionConfidence::Verified
    );
    assert_eq!(
        physically_verified.actual_architecture.state,
        DimensionConfidence::Verified
    );
}

#[test]
fn c166_family_with_separate_opcode_and_xref_evidence_never_counts_ascii_identity_as_isa() {
    let fp = EcuFingerprint {
        manufacturer: "Siemens".to_string(),
        family: "BMW MS43".to_string(),
        variant: Some("430069 512 KiB".to_string()),
        cal_ids: vec!["430069".to_string()],
        hw_numbers: Vec::new(),
        sw_numbers: Vec::new(),
        part_numbers: Vec::new(),
        confidence: 0.96,
        evidence: vec!["MS43 ASCII".to_string()],
        identity_status: EcuIdentityStatus::Confirmed,
        secondary_part_numbers: Vec::new(),
        conflicts: Vec::new(),
    };
    let mcu_report = McuArchReport {
        arch: McuArch::C166,
        instruction_count: 1400,
        reference_count: 260,
        dpp_inits: vec![(0, 0x0010)],
        confidence: 0.94,
    };
    let mut xref = CodeXrefReport::empty();
    xref.arch = CpuArch::C166;
    xref.confidence_pairs = 42;

    let assess = assess_mcu_architecture(McuVerificationInput {
        artifact: OriginArtifact {
            artifact_id: "rom:ms43_synth".to_string(),
            artifact_kind: ArtifactKind::RomBinary,
            source_ref: "ms43.bin".to_string(),
            source_dataset_id: None,
            source_sha256: Some(sha256_hex(b"ms43")),
            normalized_content_sha256: Some(sha256_hex(b"ms43")),
            content_hash_available: true,
            observed_timestamp: None,
            timestamp_is_cryptographic_proof: false,
        },
        fingerprint: Some(&fp),
        mcu_report: &mcu_report,
        xref_report: Some(&xref),
        physical_inspection: None,
        extra_external_refs: &[],
    });

    assert_eq!(
        assess.verification_state,
        McuArchVerificationState::IndependentlyCorroborated
    );
    // 2 direct ISA sources (mcu_arch IsaOpcodeVectorScan + code_xref IsaMultiWordPairScan).
    // ECU identity remains strictly on EcuIdentity dimension and is NEVER counted on McuArchitecture.
    assert_eq!(assess.actual_architecture.direct_isa_source_count, 2);
    assert_eq!(
        assess.actual_architecture.inferred_arch,
        Some(McuArch::C166)
    );
    assert_eq!(
        assess.actual_architecture.state,
        DimensionConfidence::Verified
    );
    assert_eq!(
        assess
            .confidence_profile
            .state_of(ConfidenceDimension::EcuIdentity),
        DimensionConfidence::Verified
    );
    let id_count = assess
        .evidence_records
        .iter()
        .filter(|r| r.dimension == ConfidenceDimension::EcuIdentity)
        .count();
    let mcu_direct_from_identity = assess
        .evidence_records
        .iter()
        .filter(|r| {
            r.dimension == ConfidenceDimension::McuArchitecture
                && r.producer_id == "identify_ecu_rom"
        })
        .count();
    assert_eq!(id_count, 1);
    assert_eq!(mcu_direct_from_identity, 0);
}

#[test]
fn real_corpus_k61_and_honda_suzuki_bmw_vag_non_circular_mcu_verification() {
    if let Some(analist_dir) = optional_env_dir("ANALIST_PRO_DIR") {
        let k61_path = analist_dir.join("_3D_Chart_Graph.BEAT POP K61-601.bin");
        if k61_path.exists() {
            let rom = std::fs::read(&k61_path).expect("read K61-601");
            let assess = assess_mcu_architecture_from_rom(&rom, "BEAT POP K61-601.bin");
            assert_eq!(
                assess.verification_state,
                McuArchVerificationState::ContradictsFamily
            );
            assert!(assess.actual_architecture.has_contradicted_hypothesis);
            assert_eq!(assess.actual_architecture.inferred_arch, None);
            assert_eq!(
                assess.actual_architecture.state,
                DimensionConfidence::Unknown
            );
            assert!(assess
                .actual_architecture
                .contradicted_arches
                .iter()
                .any(|a| a == "TriCore"));
            let tricore_hyp = assess
                .hypotheses
                .iter()
                .find(|h| h.producer_id == "mcu_arch" && h.hypothesis_arch == "TriCore")
                .expect("K61-601 raw TriCore hypothesis must be preserved");
            assert_eq!(tricore_hyp.status, HypothesisStatus::Contradicted);
            assert!(
                tricore_hyp
                    .raw_detector_confidence
                    .is_some_and(|c| c > 0.85),
                "expected preserved confidence ~0.91, got {:?}",
                tricore_hyp.raw_detector_confidence
            );
            assert!(!assess.physical_silicon.inspected);
            assert_eq!(assess.physical_silicon.state, DimensionConfidence::Unknown);
            assert!(
                assess
                    .external_supporting_refs
                    .iter()
                    .any(|r| r.contains("honda_kline.rs")),
                "expected honda_kline.rs ref: {:?}",
                assess.external_supporting_refs
            );
            assert_eq!(
                assess
                    .confidence_profile
                    .state_of(ConfidenceDimension::EcuIdentity),
                DimensionConfidence::Verified
            );

            let fp = identify_ecu_rom(&rom);
            let arch = detect_mcu_arch(&rom);
            let xref = analyze_code_xrefs(&rom, &[]);
            let coh = evaluate_coherence_with_xref(&fp, &arch, &[], Some(&xref));
            assert_eq!(coh.status, CoherenceStatus::Conflict);
            assert!(coh.conflict);

            let blind_rep = discover_blind_v3(&rom, &BlindV3ScanOptions::default());
            assert!(blind_rep.mcu_assessment.is_some());
        }
    }

    let mut sample_roms: Vec<(&str, std::path::PathBuf)> = Vec::new();
    if let Some(analist_dir) = optional_env_dir("ANALIST_PRO_DIR") {
        sample_roms.extend([
            ("KIA-30400-N01", analist_dir.join("_3D_Chart_Graph.BEAT KIA-30400-N01.bin")),
            ("KIA-30400-N11", analist_dir.join("_3D_Chart_Graph.BEAT KIA-30400-N11.bin")),
            ("KIA-30400-N12", analist_dir.join("_3D_Chart_Graph.BEAT KIA-30400-N12.bin")),
            ("K97G-N01", analist_dir.join("_3D_Chart_Graph.PCX 150 - K97G-N01.bin")),
            ("K97G-N31", analist_dir.join("_3D_Chart_Graph.PCX 150 - K97G-N31.bin")),
            ("K60R-B71", analist_dir.join("_3D_Chart_Graph.VARIO 125 K60R-B71.bin")),
        ]);
    }
    if let Some(ecu_db_dir) = optional_env_dir("ECU_MASTER_DB") {
        sample_roms.extend([
            ("32990-48L20-EU", ecu_db_dir.join("01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.bin")),
            ("5JCZSNC0", ecu_db_dir.join("01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/5JCZSNC0.bin")),
            ("MS43-430069", ecu_db_dir.join("02_CARS/BMW/SIEMENS_MS43/base/MS43_WBABW510X0PK46741_430069_512KB.bin")),
            ("ME7.1-8D0907551M", ecu_db_dir.join("02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S4_2_7TT_ME7_1_SUITE/8D0907551M-0002.bin")),
        ]);
    }

    for (label, p) in &sample_roms {
        if !p.exists() {
            continue;
        }
        let rom = std::fs::read(p).expect("read corpus rom");
        let fp = identify_ecu_rom(&rom);
        let raw_mcu = detect_mcu_arch(&rom);
        let xref = analyze_code_xrefs(&rom, &[]);
        let assess = assess_mcu_architecture_from_rom(&rom, *label);
        eprintln!(
            "SLICE2_CORPUS label={} fp_fam={:?} fp_status={:?} raw_mcu={:?}({:.2}) mcu_ver={:?} xref_arch={:?} xref_pairs={} direct_isa={} derived_only={} inferred={:?} actual_state={:?} phys_inspected={}",
            label,
            fp.family,
            fp.identity_status,
            raw_mcu.arch,
            raw_mcu.confidence,
            assess.verification_state,
            xref.arch,
            xref.confidence_pairs,
            assess.actual_architecture.direct_isa_source_count,
            assess.actual_architecture.derived_only,
            assess.actual_architecture.inferred_arch,
            assess.actual_architecture.state,
            assess.physical_silicon.inspected
        );
        assert!(!assess.physical_silicon.inspected);
        assert_eq!(assess.physical_silicon.state, DimensionConfidence::Unknown);
        if *label == "ME7.1-8D0907551M" {
            assert_eq!(
                assess.verification_state,
                McuArchVerificationState::ContradictsFamily
            );
            assert!(assess.actual_architecture.has_contradicted_hypothesis);
            assert_eq!(
                assess.actual_architecture.inferred_arch,
                Some(McuArch::C166)
            );
            assert_eq!(
                assess.actual_architecture.state,
                DimensionConfidence::Probable
            );
            assert!(assess
                .actual_architecture
                .contradicted_arches
                .iter()
                .any(|a| a == "TriCore"));
        } else if *label == "32990-48L20-EU"
            || *label == "5JCZSNC0"
            || label.starts_with("KIA-")
            || label.starts_with("K97G-")
            || label.starts_with("K60R-")
        {
            assert_eq!(
                assess.verification_state,
                McuArchVerificationState::IndependentlyCorroborated
            );
            assert_eq!(
                assess.actual_architecture.state,
                DimensionConfidence::Probable
            );
            if *label == "5JCZSNC0" {
                assert_eq!(
                    assess.actual_architecture.inferred_arch,
                    Some(McuArch::Rh850)
                );
            }
        }
    }
}
