//! Phase 2 Blind V3 Accuracy Enhancement benchmark & scorecard verification test.

use kivi_scanner::phase2_benchmark::run_phase2_benchmark_with_corpus;

#[test]
fn phase2_blind_v3_all_six_workstreams_pass_without_regressions() {
    let include_corpus = std::env::var("KIVI_PHASE2_CORPUS")
        .ok()
        .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
    let scorecard = run_phase2_benchmark_with_corpus(include_corpus);

    for p in &scorecard.probes {
        println!(
            "PROBE {} [{}] passed={} :: {}",
            p.probe_id, p.workstream, p.passed, p.detail
        );
    }
    for s in &scorecard.corpus_samples {
        println!(
            "CORPUS {} fam={} ({}) verif={} tables={} cls={} fam_cls={} axes={} ambig_dt={} bf={} split={} xgen={} :: {}",
            s.sample_id,
            s.observed_family,
            s.observed_identity_status,
            s.observed_mcu_verification,
            s.tables_discovered,
            s.classified_count,
            s.family_tier_classified_count,
            s.tables_with_axes,
            s.ambiguous_dtype_tables,
            s.bitfield_flagged_tables,
            s.compound_split_or_cliff_tables,
            s.cross_gen_leaks,
            s.note
        );
    }

    assert_eq!(
        scorecard.failed_probes, 0,
        "Phase 2 probes had failures: {:#?}",
        scorecard
            .probes
            .iter()
            .filter(|p| !p.passed)
            .collect::<Vec<_>>()
    );
    assert!(scorecard.zero_conflict.rulepack_zero_conflict);
    assert!(scorecard.phase1d4_comparison.bundled_v3_rules_phase2 >= 300);

    if let Some(leaks) = scorecard.phase1d4_comparison.phase2_corpus_5jcz_cross_gen_leaks {
        assert_eq!(leaks, 0, "5JCZ 32920- cross-gen leak must remain 0");
    }

    if include_corpus {
        let out_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(|p| p.parent())
            .expect("workspace root")
            .join("docs/report/phase2/phase2_blind_v3_accuracy_enhancement_scorecard.json");
        let json = serde_json::to_string_pretty(&scorecard).expect("serialize Phase 2 scorecard");
        std::fs::write(&out_path, json).expect("write Phase 2 scorecard JSON");
        println!("WROTE Phase 2 scorecard to {}", out_path.display());
    }
}
