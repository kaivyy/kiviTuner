use kivi_core::types::{DType, Endian};
use kivi_defs::ecu_ini::parse_ecu_ini;
use kivi_defs::ecu_xml::{export_ecu_xml, parse_ecu_xml, parse_ecu_xml_for_rom};
use kivi_defs::model::AxisProvenance;
use std::path::Path;

#[test]
fn ecu_xml_inheritance_switch_and_export_roundtrip() {
    let xml = r#"
    <roms>
      <rom>
        <romid><xmlid>BASE_ROM</xmlid></romid>
        <table name="VE Table" category="Fuel" type="3D" storageaddress="0x1000" storagetype="uint16" endian="little" sizex="4" sizey="2">
          <scaling units="%" expression="x*0.5" format="%.1f" />
          <table type="X Axis" storageaddress="0x800" storagetype="uint16" endian="little">
            <scaling units="RPM" expression="x" format="%.0f" />
          </table>
          <table type="Static Y Axis">
            <data>20</data><data>100</data>
          </table>
        </table>
      </rom>
      <rom base="BASE_ROM">
        <romid><xmlid>CHILD_ROM</xmlid></romid>
        <table name="VE Table" storageaddress="0x2000" />
        <table name="Rear O2" category="Emissions" type="Switch" storageaddress="0x3456" sizex="1">
          <state name="Off" data="00" />
          <state name="On" data="01" />
        </table>
      </rom>
    </roms>"#;

    let res = parse_ecu_xml(xml).unwrap();
    assert_eq!(res.rom_id, "CHILD_ROM");
    assert_eq!(res.definitions.maps.len(), 1);
    assert_eq!(res.definitions.maps[0].address, 0x2000);
    assert_eq!(res.definitions.maps[0].rows, 2);
    assert_eq!(res.definitions.maps[0].cols, 4);
    assert_eq!(res.definitions.maps[0].dtype, DType::U16);
    assert_eq!(res.definitions.maps[0].endian, Endian::Little);
    assert_eq!(res.definitions.flags.len(), 1);
    assert_eq!(res.definitions.flags[0].address, 0x3456);

    let exported = export_ecu_xml(&res.definitions, "CHILD_ROM");
    let reimported = parse_ecu_xml(&exported).unwrap();
    assert_eq!(reimported.definitions.maps[0].address, 0x2000);
    assert_eq!(reimported.definitions.maps[0].rows, 2);
    assert_eq!(reimported.definitions.maps[0].cols, 4);
}

#[test]
fn ecu_ini_parses_speeduino_and_converts_definitions() {
    if let Some(real_ini) = std::env::var("SPEEDUINO_INI_PATH")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
        .filter(|p| p.exists())
    {
        let text = std::fs::read_to_string(&real_ini).unwrap();
        let parsed = parse_ecu_ini(&text, &[]);
        assert!(parsed.signature.contains("speeduino"));
        assert!(!parsed.page_sizes.is_empty());
        assert!(parsed.constants.len() > 20);
        assert!(!parsed.tables.is_empty());
        let defs = parsed.to_definitions();
        assert!(!defs.maps.is_empty());
    }
}

#[test]
fn ast_literal_zero_shift_range_and_depth_guard() {
    use kivi_defs::ast::eval_calibration_equation;

    assert_eq!(eval_calibration_equation("0", 42.0).unwrap(), 0.0);
    assert_eq!(eval_calibration_equation("0 + X * 0", 42.0).unwrap(), 0.0);
    assert_eq!(eval_calibration_equation("X + 0", 7.5).unwrap(), 7.5);
    assert_eq!(eval_calibration_equation("1 << 4", 0.0).unwrap(), 16.0);
    assert!(eval_calibration_equation("X << 64", 1.0).is_err());
    assert!(eval_calibration_equation("X >> 64", 8.0).is_err());
    assert!(eval_calibration_equation("X << -1", 1.0).is_err());

    let deep = format!("{}X{}", "(".repeat(200), ")".repeat(200));
    assert!(eval_calibration_equation(&deep, 1.0).is_err());
}

#[test]
fn ecu_xml_case_insensitive_base_and_rom_internalid_selection() {
    let xml = r#"
    <roms>
      <rom>
        <romid><xmlid>RX8Base</xmlid></romid>
        <table name="Fuel Map" category="Fuel" type="2D" storagetype="uint8" endian="big" sizey="4">
          <scaling units="deg" expression="(x * 2) + 0" format="0.00" />
          <table name="Engine Speed" type="Y Axis" storagetype="float" endian="big" />
        </table>
      </rom>
      <rom base="Rx8Base">
        <romid>
          <xmlid>60E0G500</xmlid>
          <internalidaddress>10</internalidaddress>
          <internalidstring>60E0G500</internalidstring>
          <filesize>64b</filesize>
        </romid>
        <table name="Fuel Map" storageaddress="0x20">
          <table type="Y Axis" storageaddress="0x30" />
        </table>
      </rom>
      <rom base="Rx8Base">
        <romid>
          <xmlid>60E15120</xmlid>
          <internalidaddress>10</internalidaddress>
          <internalidstring>60E15120</internalidstring>
          <filesize>64b</filesize>
        </romid>
        <table name="Fuel Map" storageaddress="0x28" />
      </rom>
    </roms>"#;

    let mut rom = vec![0u8; 64];
    rom[0x10..0x18].copy_from_slice(b"60E0G500");
    let matched = parse_ecu_xml_for_rom(xml, Some(&rom)).expect("parse with ROM");
    assert_eq!(matched.rom_id, "60E0G500");
    assert!(matched.warnings.is_empty(), "unexpected warnings: {:?}", matched.warnings);
    assert_eq!(matched.definitions.maps.len(), 1);
    assert_eq!(matched.definitions.maps[0].address, 0x20);
    assert_eq!(matched.definitions.maps[0].dtype, DType::U8);
    let y_ax = matched.definitions.maps[0].y_axis.as_ref().expect("inherited Y axis");
    assert_eq!(y_ax.address, 0x30);
    assert_eq!(y_ax.dtype, DType::F32);
    assert_eq!(y_ax.endian, Endian::Big);
    assert_eq!(y_ax.provenance, AxisProvenance::RomBacked);

    // Mismatched ROM ID falls back explicitly with warning instead of silent corruption
    let other_rom = vec![0u8; 64];
    let unmatched = parse_ecu_xml_for_rom(xml, Some(&other_rom)).expect("fallback parse");
    assert_eq!(unmatched.rom_id, "60E15120");
    assert!(
        unmatched.warnings.iter().any(|w| w.contains("No <internalidstring>")),
        "expected unmatched internalidstring warning, got {:?}",
        unmatched.warnings
    );

    // Real DS-35 RX-8 regression check when database fixture is present
    if let Some(ecu_db) = std::env::var("ECU_MASTER_DB")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        let ecu_root = Path::new(&ecu_db);
        let rx8_rom_p = ecu_root.join("02_CARS/MAZDA/MAZDA_RX8_RENESIS_13B/N3ZHEC00013H6060_V2.bin");
        let rx8_xml_p = ecu_root.join("02_CARS/MAZDA/MAZDA_RX8_RENESIS_13B/rx8_defs.xml");
        if rx8_rom_p.exists() && rx8_xml_p.exists() {
            let rx8_rom = std::fs::read(&rx8_rom_p).unwrap();
            let rx8_xml = std::fs::read_to_string(&rx8_xml_p).unwrap();
            let res = parse_ecu_xml_for_rom(&rx8_xml, Some(&rx8_rom)).unwrap();
            assert_eq!(res.rom_id, "60E0G500");
            assert!(res.definitions.maps.len() > 100, "got {} maps", res.definitions.maps.len());
        }
    }
}
