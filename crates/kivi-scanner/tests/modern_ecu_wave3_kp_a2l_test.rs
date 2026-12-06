use std::path::PathBuf;

use kivi_core::corpus_test_support::{
    require_corpus_file, resolve_ecu_master_db_or_local, CorpusResolution,
};
use kivi_scanner::a2l_parse::parse_a2l;
use kivi_scanner::kp_parse::{parse_kp_any, KpLayout, KpParsedAny};
use kivi_scanner::rule_distiller_taxonomy::a2l_to_definitions;

fn corpus_path(rel: &str) -> Option<PathBuf> {
    match resolve_ecu_master_db_or_local() {
        CorpusResolution::Available(base) => Some(require_corpus_file(&base, rel)),
        CorpusResolution::NotConfigured => None,
    }
}

#[test]
fn kp_header_0x83_ols5_parses_real_bmw_map_pack() {
    if let Some(p) = corpus_path("02_CARS/BMW/BMW_COMMUNITY_BIN_XDF/map_list.kp") {
        let data = std::fs::read(&p).unwrap();
        let parsed = parse_kp_any(&data).expect("map_list.kp (0x83) must parse cleanly");
        let KpParsedAny::Binary(bin) = parsed else {
            panic!("expected binary .kp for map_list.kp");
        };
        assert_eq!(bin.header_id, 0x83);
        assert_eq!(bin.layout, KpLayout::V1Ext);
        assert_eq!(bin.maps.len(), 29);
        assert_eq!(bin.folders.len(), 2);
        assert_eq!(bin.maps[0].name, "driver wish");
        assert_eq!(bin.maps[0].rows, 15);
        assert_eq!(bin.maps[0].cols, 9);
        assert_eq!(bin.maps[0].start, 0x0E_0186);
        let defs = bin.to_definitions();
        assert_eq!(defs.maps.len(), 29);
    }
}

#[test]
fn pcr21_rl_identity_stub_a2ls_parse_characteristics_and_axes() {
    let synthetic = r#"
ASAP2_VERSION 1 60
/begin PROJECT STUB ""
/begin MODULE M ""
  /begin AXIS_PTS AX_178574 "stub" 0x178574 RL_IDENTITY 0 NO_INPUT_QUANTITY 1.0 2
  /end AXIS_PTS
  /begin CHARACTERISTIC CurveStub "c" CURVE 0x18D0F0 RL_IDENTITY 0 NO_INPUT_QUANTITY 1.0
    /begin AXIS_DESCR STD_AXIS NO_INPUT_QUANTITY NO_INPUT_QUANTITY 16
    /end AXIS_DESCR
  /end CHARACTERISTIC
  /begin CHARACTERISTIC MapStub "m" MAP 0x1CF9C0 RL_IDENTITY 0 NO_INPUT_QUANTITY 1.0 8 16
  /end CHARACTERISTIC
/end MODULE
/end PROJECT
"#;
    let doc = parse_a2l(synthetic).expect("stub A2L should parse");
    assert_eq!(doc.axis_pts.len(), 1);
    assert_eq!(doc.axis_pts[0].max_axis_points, 2);
    assert_eq!(doc.characteristics.len(), 2);
    assert_eq!(doc.characteristics[0].axes[0].max_axis_points, 16);
    assert_eq!(doc.characteristics[1].dimensions(), Some((8, 16)));
    let defs = a2l_to_definitions(&doc, Some(0x20_0000));
    assert_eq!(defs.maps.len(), 2);
    assert_eq!(defs.maps[1].rows, 8);
    assert_eq!(defs.maps[1].cols, 16);

    for (rel, min_chars) in [
        ("02_CARS/VAG_AUDI_VOLKSWAGEN/VAG_SIEMENS_PCR2_1_TDI/PCR21_Golf9980_STAGE1_VALIDATED.a2l", 20),
        ("02_CARS/VAG_AUDI_VOLKSWAGEN/VAG_SIEMENS_PCR2_1_TDI/PCR21_Golf9980_REVERSE.a2l", 50),
        ("02_CARS/VAG_AUDI_VOLKSWAGEN/VAG_SIEMENS_PCR2_1_TDI/PCR21_Golf9980_RAIL_PATH.a2l", 5),
    ] {
        if let Some(p) = corpus_path(rel) {
            let txt = std::fs::read_to_string(&p).unwrap();
            let d = parse_a2l(&txt).unwrap_or_else(|e| panic!("failed {rel}: {e}"));
            assert!(
                d.characteristics.len() >= min_chars,
                "{rel}: expected >= {min_chars} characteristics, got {}",
                d.characteristics.len()
            );
            let out_defs = a2l_to_definitions(&d, Some(0x20_0000));
            assert!(!out_defs.maps.is_empty() || !out_defs.constants.is_empty());
        }
    }
}

#[test]
fn mg1cs002_a2l_translator_maps_calibration_cluster_from_paired_hex() {
    let Some(a2l_path) = corpus_path(
        "02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_VW_MG1CS002_TFSI/Audi_30TFSI_EA839_MG1CS002_17F15_1Flut_P1303.a2l",
    ) else {
        return;
    };
    let Some(hex_path) = corpus_path(
        "02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_VW_MG1CS002_TFSI/Audi_30TFSI_EA839_MG1CS002_8W0907559G_X531_E7F15b2h3.hex",
    ) else {
        return;
    };

    let hex_bytes = std::fs::read(hex_path).unwrap();
    let ingest = kivi_core::hex_ingest::ingest_firmware_sparse(&hex_bytes, 0xFF).unwrap();
    assert_eq!(ingest.base_address, Some(0x08FC_0000));
    assert_eq!(ingest.bytes.len(), 8_126_464);

    let a2l_raw = std::fs::read(a2l_path).unwrap();
    let a2l_txt = String::from_utf8_lossy(&a2l_raw);
    let doc = parse_a2l(&a2l_txt).unwrap();
    let tr = doc
        .build_translator_for_rom(ingest.bytes.len())
        .expect("MG1CS002 translator must match 8,126,464 B calibration cluster");
    // Data calibration segment 0x0960_0000 maps to file offset 0x0960_0000 - 0x08FC_0000 = 0x0064_0000.
    let res = kivi_core::address_translation::cpu_to_raw(&tr, 0x0960_02D4).unwrap();
    assert!(!res.is_identity_fallback);
    assert_eq!(res.value, 0x0064_02D4);
    assert!(
        &ingest.bytes[0x006B_9E20..0x006B_9E60]
            .windows(b"8W0907559G".len())
            .any(|w| w == b"8W0907559G"),
        "expected SW PN 8W0907559G inside translated HEX cluster"
    );
}
