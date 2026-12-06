use kivi_core::corpus_test_support::{
    require_corpus_file, resolve_ecu_master_db_or_local, CorpusResolution,
};
use kivi_scanner::blind_v3::{
    discover_blind_v3_with_db, infer_blind_v3_priors_with_xref, BlindV3ScanOptions,
};
use kivi_scanner::code_xref::{analyze_code_xrefs, CodeXrefReport, CpuArch};
use kivi_scanner::coherence::{evaluate_coherence_with_xref, CoherenceStatus};
use kivi_scanner::confidence_provenance::{ConfidenceDimension, DimensionConfidence};
use kivi_scanner::ecu_fingerprint::{identify_ecu_rom, EcuIdentityStatus};
use kivi_scanner::map_classifier::{
    is_accepted_classification, reconcile_fingerprint_with_isa, ClassificationStatus,
    ClassifierIdentityContext, ClassifierIdentityState, MapClassifierDb, McuArchVerificationState,
};
use kivi_scanner::mcu_arch::{detect_mcu_arch, McuArch};
use kivi_scanner::mcu_verification::assess_mcu_architecture_from_rom;
use kivi_scanner::rule_distiller::load_merged_v3_db;
use kivi_scanner::stock_registry::{match_stock_rom_registry, IntegrityStatus};

fn corpus_file(rel: &str) -> Option<Vec<u8>> {
    match resolve_ecu_master_db_or_local() {
        CorpusResolution::Available(base) => {
            let p = require_corpus_file(&base, rel);
            Some(
                std::fs::read(&p)
                    .unwrap_or_else(|e| panic!("failed reading corpus fixture {}: {e}", p.display())),
            )
        }
        CorpusResolution::NotConfigured => None,
    }
}

#[test]
fn synthetic_contradiction_downgrades_me9_tricore_and_denso_powerpc() {
    // 1. False "ME9" inside 8 MiB TriCore image -> Conflict
    let mut mg1_like = vec![0xFFu8; 8 * 1024 * 1024];
    mg1_like[0x100..0x108].copy_from_slice(b"0261S190");
    mg1_like[0x200..0x208].copy_from_slice(b"\"ME9\"abc");
    let fp_mg1 = identify_ecu_rom(&mg1_like);
    assert_eq!(fp_mg1.identity_status, EcuIdentityStatus::Confirmed);
    let mut xref_tri = CodeXrefReport::empty();
    xref_tri.arch = CpuArch::Tricore;
    xref_tri.confidence_pairs = 250;
    let rec = reconcile_fingerprint_with_isa(fp_mg1.clone(), McuArch::TriCore, Some(&xref_tri), Some(mg1_like.len()));
    assert_eq!(rec.identity_status, EcuIdentityStatus::Conflict);
    assert!(!rec.conflicts.is_empty());

    let ctx = ClassifierIdentityContext::from_parts_with_xref(
        Some(fp_mg1.clone()),
        McuArch::TriCore,
        Some(mg1_like.len()),
        None,
        Some(&xref_tri),
    );
    assert_eq!(ctx.identity_state, ClassifierIdentityState::Conflict);
    assert_eq!(ctx.mcu_arch_verified, McuArchVerificationState::ContradictsFamily);

    let coh = evaluate_coherence_with_xref(&fp_mg1, &detect_mcu_arch(&mg1_like), &[], Some(&xref_tri));
    assert_eq!(coh.status, CoherenceStatus::Conflict);
    assert!(coh.conflict);

    // 2. False "Denso SuperH" on GM PowerPC VLE image -> Conflict
    let mut e92_like = vec![0xFFu8; 4 * 1024 * 1024];
    e92_like[0x100..0x106].copy_from_slice(b"DENSO ");
    e92_like[0x120..0x12B].copy_from_slice(b"275800-8812");
    let fp_gm = identify_ecu_rom(&e92_like);
    let mut xref_ppc = CodeXrefReport::empty();
    xref_ppc.arch = CpuArch::PowerPcVle;
    xref_ppc.confidence_pairs = 400;
    let rec_gm = reconcile_fingerprint_with_isa(fp_gm.clone(), McuArch::SuperH, Some(&xref_ppc), Some(e92_like.len()));
    assert_eq!(rec_gm.identity_status, EcuIdentityStatus::Conflict);
    let coh_gm = evaluate_coherence_with_xref(&fp_gm, &detect_mcu_arch(&e92_like), &[], Some(&xref_ppc));
    assert_eq!(coh_gm.status, CoherenceStatus::Conflict);
}

#[test]
fn real_corpus_modern_identity_contradictions_caught_without_false_conflicts() {
    // 1. VAG MG1CS002 (raw protected fingerprint hits "ME9" -> must become Conflict downstream)
    if let Some(mg1) = corpus_file(
        "02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_VW_MG1CS002_TFSI/VAG_Audi_MG1CS002_TC298_10SW002412_10SW070448_Original.ori",
    ) {
        let fp = identify_ecu_rom(&mg1);
        let mcu = detect_mcu_arch(&mg1);
        let xref = analyze_code_xrefs(&mg1, &[]);
        assert_eq!(xref.arch, CpuArch::Tricore);
        let rec = reconcile_fingerprint_with_isa(fp.clone(), mcu.arch, Some(&xref), Some(mg1.len()));
        assert_eq!(rec.identity_status, EcuIdentityStatus::Conflict);
        let ctx = ClassifierIdentityContext::from_parts_with_xref(
            Some(fp.clone()),
            mcu.arch,
            Some(mg1.len()),
            None,
            Some(&xref),
        );
        assert_eq!(ctx.identity_state, ClassifierIdentityState::Conflict);
        let coh = evaluate_coherence_with_xref(&fp, &mcu, &[], Some(&xref));
        assert_eq!(coh.status, CoherenceStatus::Conflict);
        let assess = assess_mcu_architecture_from_rom(&mg1, "mg1cs002");
        assert!(assess.actual_architecture.has_contradicted_hypothesis);
    }

    // 2. GM E92A & E39a (raw protected fingerprint hits "Denso SuperH" -> must become Conflict downstream)
    for rel in [
        "02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/E39a_3072KiB_12664221.bin",
        "02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/E92A-2018-Sierra-5.3-auto-ECM.bin",
    ] {
        if let Some(rom) = corpus_file(rel) {
            let fp = identify_ecu_rom(&rom);
            let mcu = detect_mcu_arch(&rom);
            let xref = analyze_code_xrefs(&rom, &[]);
            let rec = reconcile_fingerprint_with_isa(fp.clone(), mcu.arch, Some(&xref), Some(rom.len()));
            assert_eq!(rec.identity_status, EcuIdentityStatus::Conflict, "{rel} should be Conflict");
            let coh = evaluate_coherence_with_xref(&fp, &mcu, &[], Some(&xref));
            assert!(coh.conflict, "{rel} coherence must report conflict");
        }
    }

    // 3. Genuine positive controls MUST NOT be downgraded to Conflict:
    if let Some(isuzu) = corpus_file(
        "02_CARS/ISUZU/ISUZU_DENSO_SH7058_DIESEL/Isuzu_Denso_SH7058_898149-4410_275800-8053.bin",
    ) {
        let fp = identify_ecu_rom(&isuzu);
        let mcu = detect_mcu_arch(&isuzu);
        let xref = analyze_code_xrefs(&isuzu, &[]);
        let rec = reconcile_fingerprint_with_isa(fp, mcu.arch, Some(&xref), Some(isuzu.len()));
        assert_ne!(rec.identity_status, EcuIdentityStatus::Conflict);
    }

    if let Some(edc16) = corpus_file(
        "02_CARS/ALFA_ROMEO/BOSCH_EDC15C_EDC16C39_ORIGINAL_DUMPS/159_2_4JTD_0281012145_391303.bin",
    ) {
        let fp = identify_ecu_rom(&edc16);
        let mcu = detect_mcu_arch(&edc16);
        let xref = analyze_code_xrefs(&edc16, &[]);
        let rec = reconcile_fingerprint_with_isa(fp, mcu.arch, Some(&xref), Some(edc16.len()));
        assert_ne!(rec.identity_status, EcuIdentityStatus::Conflict);
    }
}

#[test]
fn downstream_consumers_reconcile_contradictions_keep_unknown_and_block_family_rules() {
    // 1. Unknown modern binary stays Unknown (never fabricated into an OEM family)
    let mut unknown_modern = vec![0xA5u8; 2 * 1024 * 1024];
    let marker = b"UNKNOWN_MODERN_SW";
    unknown_modern[0x400..0x400 + marker.len()].copy_from_slice(marker);
    let anon_ctx = ClassifierIdentityContext::from_rom(&unknown_modern);
    assert_eq!(anon_ctx.identity_state, ClassifierIdentityState::Unknown);
    assert_eq!(
        anon_ctx
            .fingerprint
            .as_ref()
            .map(|f| f.identity_status),
        Some(EcuIdentityStatus::Unknown)
    );
    let anon_priors = infer_blind_v3_priors_with_xref(&unknown_modern, &analyze_code_xrefs(&unknown_modern, &[]));
    assert_eq!(anon_priors.fingerprint.identity_status, EcuIdentityStatus::Unknown);

    // 1b. Synthetic MG1-size binary with false "ME9" -> Stock registry refuses false family match cleanly
    let mut mg1_synth = vec![0xFFu8; 8 * 1024 * 1024];
    mg1_synth[0x100..0x108].copy_from_slice(b"0261S190");
    mg1_synth[0x200..0x208].copy_from_slice(b"\"ME9\"abc");
    let mut xref_tri = CodeXrefReport::empty();
    xref_tri.arch = CpuArch::Tricore;
    xref_tri.confidence_pairs = 200;
    let rec_synth = reconcile_fingerprint_with_isa(identify_ecu_rom(&mg1_synth), McuArch::TriCore, Some(&xref_tri), Some(mg1_synth.len()));
    assert_eq!(rec_synth.identity_status, EcuIdentityStatus::Conflict);

    // 2. Real MG1CS002 (if mounted) & GM E92A: Blind V3 priors, coherence, stock_registry,
    // and map classifier must ALL surface Conflict and zero accepted family rules may fire.
    let db = load_merged_v3_db(None);
    if let Some(mg1) = corpus_file(
        "02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_VW_MG1CS002_TFSI/VAG_Audi_MG1CS002_TC298_10SW002412_10SW070448_Original.ori",
    ) {
        let rep = discover_blind_v3_with_db(&mg1, &BlindV3ScanOptions::default(), &db);
        assert_eq!(rep.priors.fingerprint.identity_status, EcuIdentityStatus::Conflict);
        assert!(
            rep.tables.iter().all(|e| {
                e.classification
                    .as_ref()
                    .is_none_or(|c| c.status == ClassificationStatus::Conflict || !is_accepted_classification(c))
            }),
            "contradicted MG1CS002 identity must never allow accepted family rules to fire"
        );

        let stock = match_stock_rom_registry(&mg1, None).expect("stock check");
        assert_eq!(stock.fingerprint.identity_status, EcuIdentityStatus::Conflict);
        assert_eq!(stock.integrity_status, IntegrityStatus::Unrecognized);

        let fp_raw = identify_ecu_rom(&mg1);
        let coh = evaluate_coherence_with_xref(&fp_raw, &detect_mcu_arch(&mg1), &[], Some(&analyze_code_xrefs(&mg1, &[])));
        assert_eq!(coh.status, CoherenceStatus::Conflict);
        let assess = coh.mcu_assessment.expect("coherence mcu_assessment");
        assert_eq!(
            assess.confidence_profile.state_of(ConfidenceDimension::EcuIdentity),
            DimensionConfidence::Contradicted
        );
    }

    if let Some(e92) = corpus_file(
        "02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/E92A-2018-Sierra-5.3-auto-ECM.bin",
    ) {
        let ctx = ClassifierIdentityContext::from_rom(&e92);
        assert_eq!(ctx.identity_state, ClassifierIdentityState::Conflict);
        assert_eq!(ctx.mcu_arch_verified, McuArchVerificationState::ContradictsFamily);
        let rep = discover_blind_v3_with_db(&e92, &BlindV3ScanOptions::default(), &db);
        assert_eq!(rep.priors.fingerprint.identity_status, EcuIdentityStatus::Conflict);
        assert!(
            rep.tables.iter().all(|e| {
                e.classification
                    .as_ref()
                    .is_none_or(|c| c.status == ClassificationStatus::Conflict || !is_accepted_classification(c))
            }),
            "contradicted GM E92A identity must never fire Denso SuperH rules"
        );
        let empty_db = MapClassifierDb { schema_version: 1, groups: Vec::new() };
        let rep_empty = discover_blind_v3_with_db(&e92, &BlindV3ScanOptions::default(), &empty_db);
        assert_eq!(rep_empty.priors.fingerprint.identity_status, EcuIdentityStatus::Conflict);
    }
}
