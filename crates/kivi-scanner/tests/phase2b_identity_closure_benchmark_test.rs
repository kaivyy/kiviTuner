//! Phase 2B — Identity Closure Regression, ZC-01..ZC-20 Gates, and Optional Corpus Validation.

use kivi_scanner::phase2b_closure::{
    run_phase2b_identity_closure, Phase2IdentityClosureScorecard,
};

#[test]
fn phase2b_identity_closure_benchmark_and_zc_gates() {
    let include_corpus = std::env::var("KIVI_PHASE2B_CORPUS")
        .ok()
        .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
    let write_scorecard = std::env::var("KIVI_WRITE_PHASE2B_SCORECARD")
        .ok()
        .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));

    let scorecard = run_phase2b_identity_closure(include_corpus);

    for c in &scorecard.synthetic_cases {
        println!(
            "P2B_SYN {} [{}] passed={} fam={} ({}) mcu={} verif={} xfam={} xgen={} unsupp={} :: {}",
            c.case_id,
            c.generation,
            c.passed,
            c.observed_family,
            c.observed_identity_status,
            c.observed_mcu_arch,
            c.observed_mcu_verification,
            c.cross_family_leak,
            c.cross_gen_leak,
            c.unsupported_confirmation,
            c.note
        );
    }
    for g in &scorecard.zc_gates {
        println!(
            "ZC_GATE {} passed={} rate={} :: {} ({})",
            g.gate_id,
            g.passed,
            g.ratio.format_md(),
            g.title,
            g.evidence
        );
    }
    if scorecard.corpus.corpus_enabled {
        for s in &scorecard.corpus.samples {
            println!(
                "P2B_CORP {} [{}] passed={} mstat={} fam={} ({}) mcu={}({}) inf={:?} ro_ok={} xfam={} xgen={} :: {}",
                s.sample_id,
                s.group,
                s.passed,
                s.measurement_status,
                s.observed_family,
                s.observed_identity_status,
                s.observed_mcu_arch,
                s.observed_mcu_verification,
                s.inferred_mcu_arch,
                s.integrity_read_only_ok,
                s.foreign_leaks,
                s.cross_gen_leaks,
                s.note
            );
        }
    }

    assert_eq!(
        scorecard.synthetic_summary.failed, 0,
        "Phase 2B synthetic failures: {:#?}",
        scorecard
            .synthetic_cases
            .iter()
            .filter(|c| !c.passed)
            .collect::<Vec<_>>()
    );
    assert_eq!(scorecard.synthetic_summary.unsupported_confirmations, 0);
    assert_eq!(scorecard.zc_gates_passed, scorecard.zc_gates_total);
    assert_eq!(scorecard.zc_gates_total, 20);
    assert!(scorecard.rulepack_valid);
    assert!(!scorecard.safety_invariants.auto_tune_apply_allowed_any_grade);
    assert_eq!(
        scorecard.historical_comparison.phase1d4_revalidated_passed,
        scorecard.historical_comparison.phase1d4_revalidated_total
    );

    if scorecard.corpus.corpus_enabled {
        assert!(scorecard.corpus.integrity_verified_read_only);
        assert_eq!(scorecard.corpus.foreign_leaks_total, 0);
        assert_eq!(scorecard.corpus.unsupported_confirmations, 0);
        assert_eq!(scorecard.corpus.five_jcz_32920_leaks, Some(0));
        assert_eq!(
            scorecard.corpus.passed_evaluated_and_abstained,
            scorecard.corpus.evaluated_count + scorecard.corpus.abstained_count
        );
    }

    assert_eq!(
        scorecard.identity_verdict,
        "IDENTITY ZERO CONFLICT ACHIEVED WITHIN VALIDATED SCOPE"
    );

    // Determinism & 0/0 serialization check
    let zc20_json = serde_json::to_string(
        scorecard
            .zc_gates
            .iter()
            .find(|g| g.gate_id == "ZC-20")
            .unwrap(),
    )
    .unwrap();
    if !include_corpus {
        assert!(
            zc20_json.contains("\"rate\":null"),
            "Disabled corpus 0/0 denominator must serialize rate as null: {zc20_json}"
        );
    }
    let json = serde_json::to_string_pretty(&scorecard).expect("serialize scorecard");
    let roundtrip: Phase2IdentityClosureScorecard =
        serde_json::from_str(&json).expect("roundtrip Phase2B scorecard");
    assert_eq!(roundtrip.zc_gates_total, 20);

    if write_scorecard {
        let out_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(|p| p.parent())
            .expect("workspace root")
            .join("docs/report/phase2/phase2_identity_closure_scorecard.json");
        std::fs::write(&out_path, &json).expect("write Phase 2B identity closure scorecard");
        println!("WROTE Phase 2B scorecard to {}", out_path.display());
    }
}
