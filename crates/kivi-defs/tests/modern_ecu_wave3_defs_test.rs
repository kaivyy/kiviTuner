use std::path::PathBuf;

use kivi_core::corpus_test_support::{
    require_corpus_file, resolve_ecu_master_db_or_local, CorpusResolution,
};
use kivi_core::types::{DType, Endian};
use kivi_defs::ecu_xml::{parse_ecu_xml, parse_ecu_xml_from_path};
use kivi_defs::model::AxisProvenance;
use kivi_defs::xdf::parse_xdf_full_with_warnings;

fn corpus_path(rel: &str) -> Option<PathBuf> {
    match resolve_ecu_master_db_or_local() {
        CorpusResolution::Available(base) => Some(require_corpus_file(&base, rel)),
        CorpusResolution::NotConfigured => None,
    }
}

#[test]
fn synthetic_ecuflash_include_scaling_and_dq250_ecu_struct_parse_cleanly() {
    let dir = std::env::temp_dir().join(format!("kivi_wave3_xml_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();

    let base_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<rom>
  <romid><xmlid>SYN_BASE</xmlid></romid>
  <scaling name="psi uint16" units="psi" toexpr="x*0.05" format="%.2f" storagetype="uint16" endian="big" />
  <scaling name="RPM uint16" units="RPM" toexpr="x*0.2" format="%.0f" storagetype="uint16" endian="big" />
  <table name="Target Boost" category="Boost" type="3D" scaling="psi uint16">
    <table name="Engine Speed" type="X Axis" elements="4" scaling="RPM uint16" />
    <table name="Engine Load" type="Y Axis" elements="2" scaling="RPM uint16" />
  </table>
  <table name="Unused Table" category="Boost" type="2D" scaling="psi uint16">
    <table name="Coolant" type="Y Axis" elements="4" scaling="RPM uint16" />
  </table>
</rom>"#;
    let leaf_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<rom>
  <romid><xmlid>SYN_LEAF</xmlid></romid>
  <include>SYN_BASE</include>
  <table name="Target Boost" address="01a200">
    <table name="Engine Speed" address="01a100" />
    <table name="Engine Load" address="01a120" />
  </table>
</rom>"#;
    std::fs::write(dir.join("SYN_BASE_EcuFlash.xml"), base_xml).unwrap();
    let leaf_path = dir.join("SYN_LEAF_EcuFlash.xml");
    std::fs::write(&leaf_path, leaf_xml).unwrap();

    let res = parse_ecu_xml_from_path(&leaf_path, None).expect("EcuFlash include parse failed");
    assert_eq!(res.rom_id, "SYN_LEAF");
    assert_eq!(res.definitions.maps.len(), 1, "unmapped base tables must be omitted");
    let m = &res.definitions.maps[0];
    assert_eq!(m.name, "Target Boost");
    assert_eq!(m.address, 0x01a200);
    assert_eq!(m.rows, 2);
    assert_eq!(m.cols, 4);
    assert_eq!(m.dtype, DType::U16);
    assert_eq!(m.endian, Endian::Big);
    assert_eq!(m.scaling.unit, "psi");
    assert!(m.scaling.equation.contains("X*0.05"), "eq={}", m.scaling.equation);
    assert_eq!(m.x_axis.as_ref().unwrap().address, 0x01a100);
    assert_eq!(m.y_axis.as_ref().unwrap().address, 0x01a120);

    let _ = std::fs::remove_dir_all(&dir);

    let dq_xml = r##"<ecus><ecu_struct>
      <map name="Gear Clamp" type="3" class="Torque">
        <data offset="#184FC" storagetype="uint16" metric="Nm" format="%.2f" func_2val="[x]*.01" />
        <rows default="1" storagetype="uint8" count="5" metric="Gear" func_2val="[x]" />
        <cols offset="#184F0" storagetype="uint16" count="4" metric="%" func_2val=".1*[x]" />
      </map>
      <map name="Single Limit" type="2" class="Scalar">
        <data offset="#12000" storagetype="int16" metric="rpm" format="%.0f" func_2val="[x]" />
      </map>
    </ecu_struct></ecus>"##;
    let dq = parse_ecu_xml(dq_xml).expect("DQ250 XML parse failed");
    assert_eq!(dq.definitions.maps.len(), 1);
    assert_eq!(dq.definitions.constants.len(), 1);
    let gm = &dq.definitions.maps[0];
    assert_eq!(gm.address, 0x184FC);
    assert_eq!(gm.rows, 5);
    assert_eq!(gm.cols, 4);
    assert_eq!(gm.endian, Endian::Little);
    assert_eq!(gm.y_axis.as_ref().unwrap().provenance, AxisProvenance::Fixed);
    assert_eq!(gm.x_axis.as_ref().unwrap().address, 0x184F0);
}

#[test]
fn real_ecuflash_and_dq250_xml_definitions_parse_with_tables() {
    if let Some(p) = corpus_path(
        "02_CARS/SUBARU/SUBARU_DIT_FA20_FA24_FB16_DEFS/FA20DIT_LF73100A_EcuFlash.xml",
    ) {
        let res = parse_ecu_xml_from_path(&p, None)
            .expect("FA20DIT_LF73100A_EcuFlash.xml + FA20DIT_BASE must parse cleanly");
        assert!(
            res.definitions.maps.len() > 200,
            "expected >200 tables from FA20DIT_LF73100A, got {}",
            res.definitions.maps.len()
        );
    }

    if let Some(p) = corpus_path("02_CARS/VAG_AUDI_VOLKSWAGEN/VAG_TEMIC_DQ250_DSG_TCU/F49M_DSG_conv.xml") {
        let xml = std::fs::read_to_string(p).unwrap();
        let res = parse_ecu_xml(&xml).expect("F49M_DSG_conv.xml must parse cleanly");
        assert_eq!(
            res.definitions.maps.len() + res.definitions.constants.len(),
            98
        );
    }
}

#[test]
fn malformed_xdf_recovers_deterministic_typos_with_warnings_and_rejects_broken_docs() {
    let broken_recoverable = r#"<XDFFORMAT version="1.70">
      <XDFHEADER><deftitle>Test</deftitle></XDFHEADER>
      <XDFTABLE uniqueid="0x1">
        <title>Map 1</title>
        <XDFAXIS id="x">
          <EMBEDDEDDATA mmedtypeflags="0x1" mmedtypeflags="0x01" mmedaddress="0x100" mmedelementsizebits="16" mmedcolcount="3" />
          <indexcount>3/indexcount>
        </XDFAXIS>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x200" mmedelementsizebits="16" mmedrowcount="1" mmedcolcount="3" />
          <max>255.00000</min>
          <description>Line&#001;Ctrl</description>
        </XDFAXIS>
      </XDFTABLE>
    </XDFFORMAT>"#;
    let out = parse_xdf_full_with_warnings(broken_recoverable.as_bytes(), None)
        .expect("recoverable typos should parse");
    assert_eq!(out.definitions.maps.len(), 1);
    assert!(
        out.warnings.len() >= 3,
        "expected recovery warnings, got {:?}",
        out.warnings
    );

    let unrecoverable = "<!-- comment only -->\n<!-- empty xdf -->";
    let err = parse_xdf_full_with_warnings(unrecoverable.as_bytes(), None)
        .expect_err("empty XML must return explicit diagnostic error");
    assert!(err.to_string().contains("no root") || err.to_string().contains("Empty"));

    for rel in [
        "02_CARS/BMW/BMW_MSV70_N52/MSV70_9PP73L_730S_Full.xdf",
        "01_MOTORCYCLES/BUELL/BUELL_BUEIA_ECU/BUEIA_V5.xdf",
        "02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/R1C9J8B3B_MultiMap_full_CCv6.9_ver1.1.xdf",
        "02_CARS/BMW/BMW_E39_M5_MSS52/mss52.xdf",
    ] {
        if let Some(p) = corpus_path(rel) {
            let bytes = std::fs::read(&p).unwrap();
            let parsed = parse_xdf_full_with_warnings(&bytes, None)
                .unwrap_or_else(|e| panic!("failed recovering {rel}: {e}"));
            assert!(
                !parsed.definitions.maps.is_empty() || !parsed.definitions.constants.is_empty(),
                "expected definitions from {rel}"
            );
        }
    }

    if let Some(p) = corpus_path("02_CARS/ALFA_ROMEO/BOSCH_MOTRONIC_XDFS/145_1.6_16V_TS_0261200695_1267358244.xdf") {
        let bytes = std::fs::read(&p).unwrap();
        assert!(parse_xdf_full_with_warnings(&bytes, None).is_err());
    }
}
