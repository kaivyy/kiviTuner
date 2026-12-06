use kivi_core::types::DType;
use kivi_defs::expr::evaluate_scaling;
use kivi_defs::xdf::hydrate_definitions_axes_from_rom;
use kivi_scanner::damos_parse::parse_damos;

#[test]
fn damos_reg_rep_and_type6_sst_axes_hydrate_16000_rpm() {
    let dam = r#"*** ASAP2DAM Wave 2 Test ***
/EPR, {TEST_ECU}, {1.0}, DAMPAR_03
/EAD, $810007
/SGB, {ME7.5}
;
165, /REG, nmot_ub_q40, {}, 6, 0, {Upm}, 2, 5, 0, 10200
/REP, 1, 0, 0, 40, 0, 0;
169, /REG, nmot_uw_q0p25, {}, 6, 0, {U/min}, 2, 5, 0, 16383.75
/REP, 1, 0, 0, 0.25, 0, 0;
442, /REG, zw_sb_q0p75, {}, 6, 0, {grad KW}, 2, 5, -96, 95.25
/REP, 255, 0, 0, 191.25, 0, 0;
446, /REG, zw_TR2OT_sy, {}, 6, 0, {Grad KW}, 3, 5, -119.2503, 72.00018
/REP, -1.33333, 96, 0, 1, 0, 0;
3032, /SPZ, SST_RPM_16K, {RPM axis}, 6, $800100, $800100
/SPW, 169, 2, 0, 16383.75
/FKX, 4, 0, 0
/FKY, 0, 0, 0
/ABL, 2;
3079, /SPZ, SST_LOAD, {Load axis}, 6, $800120, $800120
/SPW, 0, 1, 0, 191.25
/FKX, 2, 0, 0
/FKY, 0, 0, 0
/ABL, 2;
2301, /SPZ, KFZW_SYNTH, {Ignition angle}, 8, $800200, $800200
/SPW, 442, -1, -96, 95.25
/SPX, 169, 2, 0, 16383.75, 3032
/SPY, 165, 1, 0, 10200, 3079
/FKX, 0, 0, 0
/FKY, 0, 0, 0
/ABL, 2;
"#;

    let doc = parse_damos(dam).expect("parse damos");
    assert_eq!(doc.conversions.len(), 4);

    let inv_reg = doc.conversion_by_name("zw_TR2OT_sy").unwrap();
    let v_zero = evaluate_scaling(&inv_reg.to_equation(), 0.0).unwrap();
    assert!((v_zero - 72.00018).abs() < 0.01);

    let mut defs = doc.to_definitions(None);
    let mut rom = vec![0u8; 2048];
    for (i, raw) in [4000u16, 32000, 48000, 64000].into_iter().enumerate() {
        let off = 0x100 + i * 2;
        rom[off..off + 2].copy_from_slice(&raw.to_le_bytes());
    }
    rom[0x120] = 1;
    rom[0x121] = 2;

    hydrate_definitions_axes_from_rom(&mut defs, &rom);
    let kfzw = defs.maps.iter().find(|m| m.name == "KFZW_SYNTH").unwrap();
    assert_eq!((kfzw.rows, kfzw.cols, kfzw.dtype), (2, 4, DType::I8));
    assert_eq!(kfzw.address, 0x200);
    assert_eq!(kfzw.scaling.unit, "grad KW");
    assert!((evaluate_scaling(&kfzw.scaling.equation, 20.0).unwrap() - 15.0).abs() < 1e-6);

    let x_ax = kfzw.x_axis.as_ref().unwrap();
    assert_eq!(x_ax.values, vec![1000.0, 8000.0, 12000.0, 16000.0]);
    let y_ax = kfzw.y_axis.as_ref().unwrap();
    assert_eq!(y_ax.values, vec![40.0, 80.0]);
}

#[test]
fn real_audi_s4_damos_conversions_and_kfzw_hydrate_cleanly() {
    let root = match kivi_core::corpus_test_support::resolve_ecu_master_db_strict() {
        kivi_core::corpus_test_support::CorpusResolution::Available(p) => p,
        kivi_core::corpus_test_support::CorpusResolution::NotConfigured => {
            println!(
                "{}",
                kivi_core::corpus_test_support::CorpusRunSummary {
                    state: kivi_core::corpus_test_support::CorpusTestState::NotRunExternalCorpus,
                    expected: 1,
                    discovered: 0,
                    valid: 0,
                    executed: 0,
                    skipped: 0,
                    failed: 0,
                    missing: 0,
                    duplicate_rows_skipped: 0,
                }
                .format_line("damos_wave2_parity")
            );
            return;
        }
    };
    let path = kivi_core::corpus_test_support::require_corpus_file(
        &root,
        "02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S4_2_7TT_ME7_1_SUITE/8D0907551M-0002.dam",
    );
    let bytes = std::fs::read(&path).expect("read external DAMOS fixture");
    let doc = parse_damos(&String::from_utf8_lossy(&bytes)).expect("parse real S4 damos");
    assert!(doc.conversions.len() >= 100);
    let defs = doc.to_definitions(None);
    let kfzw = defs.maps.iter().find(|m| m.name == "KFZW").expect("KFZW present");
    assert_ne!(kfzw.scaling.equation, "X");
    assert_eq!(kfzw.scaling.unit, "grad KW");
    assert!(kfzw.x_axis.is_some());
    assert!(kfzw.y_axis.is_some());
}
