//! Phase 1D.4 (`GAP-004`) — Synthetic Cross-Family Regression Benchmark, Scorecard Parity &
//! Optional Local Corpus Validation Gate.

use std::path::PathBuf;

use kivi_scanner::map_classifier::{
    prepare_classifier_with_context, ClassificationDecision, ClassifierIdentityContext,
};
use kivi_scanner::regression_benchmark::{
    run_phase1d4_benchmark_with_corpus, AcceptanceGateStatus, BenchmarkFamilyGroup,
    BenchmarkScorecard, BenchmarkVerdict, ConfusionOutcome, RatioMetric, CORPUS_ENV_VAR,
};
use kivi_scanner::rule_distiller::load_merged_v3_db;

fn maybe_write_scorecard_artifacts(sc: &BenchmarkScorecard) {
    if std::env::var("KIVI_WRITE_SCORECARD").ok().as_deref() == Some("1") {
        let out_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/report/phase1d/phase1d4_scorecard.json");
        sc.write_json(&out_path)
            .expect("write docs/report/phase1d/phase1d4_scorecard.json");
    }
}

#[test]
fn phase1d4_synthetic_r1_through_r5_scorecard_and_invariants() {
    let sc = run_phase1d4_benchmark_with_corpus(false);
    assert!(sc.corpus_validation.is_none());
    assert!(sc.metadata.synthetic_ci_self_contained);
    assert!(!sc.metadata.corpus_env_enabled);
    assert_eq!(sc.schema_version, 1);
    assert_eq!(sc.phase, "1D.4");
    assert_eq!(sc.gap_id, "GAP-004");

    // Print diagnostics for all fixtures when running with --nocapture.
    for f in &sc.fixtures {
        eprintln!(
            "FIXTURE {} [{} / {:?}] pass={} conf={:?} xfam={} xgen={} tps_iap={} abst={} unsupp={} diag={}",
            f.fixture_id,
            f.family_group.label(),
            f.category,
            f.passed,
            f.confusion_outcome,
            f.cross_family_leak,
            f.cross_generation_leak,
            f.tps_iap_error,
            f.abstention_correct,
            f.unsupported_confirmation,
            f.failure_diagnostic.as_deref().unwrap_or(&f.actual_summary),
        );
    }

    // All 5 required families must be represented with >= 6 fixtures each.
    assert_eq!(sc.families.len(), 5);
    for fg in BenchmarkFamilyGroup::ALL {
        let fam = sc
            .families
            .iter()
            .find(|f| f.family_group == fg)
            .expect("family present");
        assert!(
            fam.metrics.total_fixtures >= 6,
            "{} must have >= 6 synthetic fixtures",
            fg.label()
        );
        assert!(fam.metrics.positive_total >= 1);
    }

    // Core non-regression invariants across R1-R5.
    assert_eq!(
        sc.overall.cross_family_fp, 0,
        "Cross-family false positives must be strictly 0"
    );
    assert!(sc.overall.tps_iap_checked >= 2);
    assert_eq!(
        sc.overall.tps_iap_errors, 0,
        "TPS (50x26) vs IAP (50x30) differentiation errors must be strictly 0"
    );

    // Every Positive fixture across R1-R5 must pass.
    for f in sc
        .fixtures
        .iter()
        .filter(|f| f.category == kivi_scanner::regression_benchmark::FixtureCategory::Positive)
    {
        assert!(
            f.passed,
            "Positive fixture {} failed: {:?} ({})",
            f.fixture_id, f.failure_diagnostic, f.actual_summary
        );
    }

    // Every non-intra-OEM boundary / abstention / wrong-XDF / K61 / generic-over-conflict fixture must pass.
    for f in sc
        .fixtures
        .iter()
        .filter(|f| !f.fixture_id.contains("INTRA-OEM"))
    {
        assert!(
            f.passed,
            "Invariant fixture {} failed: {:?} ({})",
            f.fixture_id, f.failure_diagnostic, f.actual_summary
        );
        assert!(!f.cross_generation_leak, "cross-gen leak in {}", f.fixture_id);
        assert!(!f.unsupported_confirmation, "unsupported confirmation in {}", f.fixture_id);
    }

    // Acceptance gates check: zero blocking failures.
    assert_ne!(
        sc.verdict,
        BenchmarkVerdict::Phase1d4Blocked,
        "Phase 1D.4 gates must not be BLOCKED: {:?}",
        sc.acceptance_gates
    );
    for gate_id in ["G1", "G2", "G4", "G6", "G7", "G9"] {
        let g = sc
            .acceptance_gates
            .iter()
            .find(|g| g.gate_id == gate_id)
            .expect("gate exists");
        assert_eq!(g.status, AcceptanceGateStatus::Pass, "Gate {gate_id} failed: {g:?}");
    }

    // Verify deterministic re-execution yields identical JSON bytes.
    let sc2 = run_phase1d4_benchmark_with_corpus(false);
    assert_eq!(
        sc.to_json_pretty().unwrap(),
        sc2.to_json_pretty().unwrap(),
        "Synthetic benchmark scorecard must be byte-for-byte deterministic"
    );

    // Verify temp JSON round-trip.
    let tmp_json = std::env::temp_dir().join("kivituner_phase1d4_scorecard_test.json");
    sc.write_json(&tmp_json).expect("write temp JSON");
    let roundtrip: BenchmarkScorecard =
        serde_json::from_str(&std::fs::read_to_string(&tmp_json).unwrap())
            .expect("parse roundtrip JSON");
    assert_eq!(sc, roundtrip);
    let _ = std::fs::remove_file(&tmp_json);

    maybe_write_scorecard_artifacts(&sc);
}

#[test]
fn phase1d4_scorecard_zero_denominator_and_markdown_consistency() {
    let empty_ratio = RatioMetric::from_counts(0, 0);
    assert_eq!(empty_ratio.rate, None);
    let empty_json = serde_json::to_string(&empty_ratio).unwrap();
    assert!(
        empty_json.contains("\"rate\":null"),
        "0/0 ratio must serialize rate as null, got {empty_json}"
    );
    assert_eq!(empty_ratio.format_md(), "N/A (0/0)");

    let half_ratio = RatioMetric::from_counts(1, 2);
    assert_eq!(half_ratio.rate, Some(0.5));
    assert_eq!(half_ratio.format_md(), "50.00% (1/2)");

    let sc = run_phase1d4_benchmark_with_corpus(false);
    let md = sc.render_markdown_scorecard();
    assert!(md.contains(sc.verdict.as_str()));
    assert!(md.contains(&format!(
        "{}/{}",
        sc.overall.passed, sc.overall.total_fixtures
    )));
    for fam in &sc.families {
        assert!(md.contains(&fam.family_label), "Missing {}", fam.family_label);
        assert!(
            md.contains(&fam.metrics.tps_iap_differentiation_accuracy.format_md()),
            "Missing exact TPS/IAP metric string for {}",
            fam.family_label
        );
    }
    for f in &sc.fixtures {
        assert!(md.contains(&f.fixture_id), "Markdown missing {}", f.fixture_id);
        if f.confusion_outcome == ConfusionOutcome::FalsePositive {
            assert!(md.contains("FalsePositive"));
        }
    }
}

#[test]
fn phase1d4_negative_self_check_blocks_family_rules_when_identity_removed() {
    // Proves benchmark rules require genuine identity rather than matching unconditionally.
    let db = load_merged_v3_db(None);
    let unknown_clf = prepare_classifier_with_context(
        None,
        &db,
        ClassifierIdentityContext::unknown(Some(0x20_0000)),
    );
    let sc = run_phase1d4_benchmark_with_corpus(false);
    let ms43_or_me7_count = sc
        .fixtures
        .iter()
        .filter(|f| f.observed_rule_id.as_deref().is_some_and(|r| r.starts_with("v3_ms43_") || r.starts_with("v3_me7_")))
        .count();
    assert!(
        ms43_or_me7_count >= 2,
        "Positive MS43 and ME7 fixtures must activate their family rules"
    );

    // Without identity context, every FamilyLevel group (32990, 32920, MS43, ME7, EDC17) must block.
    let dummy_probe = kivi_scanner::blind_automap::BlindTable {
        address: 0x60000,
        rows: 8,
        cols: 8,
        cell_bits: 16,
        little_endian: true,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        raw_min: 500.0,
        raw_max: 12000.0,
        matrix: vec![vec![1000.0; 8]; 8],
        x_axis: None,
        y_axis: None,
        suggested_scaling: kivi_scanner::blind_automap::SuggestedScaling {
            equation: "X".to_string(),
            unit: "raw".to_string(),
            decimals: 0,
            rationale: "test".to_string(),
        },
        label: "Probe".to_string(),
        is_signed: false,
        is_float: false,
        is_curve: false,
        detector_source: "test".to_string(),
        is_flat: false,
        quality_score: 0.9,
    };
    if let ClassificationDecision::Matched(cls) = unknown_clf.classify_detailed(&dummy_probe) {
        assert!(
            !cls.rule_id.starts_with("v3_32990_")
                && !cls.rule_id.starts_with("v3_32920_")
                && !cls.rule_id.starts_with("v3_ms43_")
                && !cls.rule_id.starts_with("v3_me7_")
                && !cls.rule_id.starts_with("v3_edc17_"),
            "Family rule {} leaked without identity context",
            cls.rule_id
        );
    }
}

#[test]
fn phase1d4_optional_local_corpus_validation() {
    if std::env::var(CORPUS_ENV_VAR).ok().as_deref() != Some("1") {
        eprintln!(
            "INFO: skipping optional Phase 1D.4 local corpus validation (set {CORPUS_ENV_VAR}=1 to run)"
        );
        return;
    }

    let sc = run_phase1d4_benchmark_with_corpus(true);
    let corpus = sc
        .corpus_validation
        .as_ref()
        .expect("corpus_validation populated when env var enabled");

    for s in &corpus.samples {
        eprintln!(
            "CORPUS {} [{}] status={} fam={} ({}) verif={} tables={} xfam={} xgen={} note={}",
            s.sample_id,
            s.family_group.label(),
            s.measurement_status,
            s.observed_family,
            s.observed_identity_status,
            s.observed_mcu_verification,
            s.blind_tables_discovered,
            s.foreign_leaks,
            s.cross_gen_leaks,
            s.note,
        );
    }
    maybe_write_scorecard_artifacts(&sc);

    assert!(corpus.integrity_verified_read_only, "Corpus integrity check failed");
    assert_eq!(corpus.foreign_leaks_total, 0, "Corpus foreign leaks detected");
    for s in &corpus.samples {
        if s.sample_id != "CORP-SUZ-32990-5JCZ" {
            assert_eq!(
                s.cross_gen_leaks, 0,
                "Unexpected cross-gen leak in corpus sample {}",
                s.sample_id
            );
            assert_ne!(
                s.measurement_status, "Failed",
                "Unexpected corpus failure in {}: {}",
                s.sample_id, s.note
            );
        }
    }
    assert_eq!(
        corpus.wrong_xdf_rejected, corpus.wrong_xdf_checked,
        "Wrong XDF mismatch check failed"
    );
    assert_eq!(
        corpus.suzuki_tps_iap_errors, 0,
        "Suzuki corpus TPS/IAP errors detected"
    );
    assert_ne!(sc.verdict, BenchmarkVerdict::Phase1d4Blocked);

    maybe_write_scorecard_artifacts(&sc);
}
