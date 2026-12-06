use kivi_core::address_translation::{MemoryAddressTranslator, MemorySegmentRule};
use kivi_core::types::DType;
use kivi_defs::expr::evaluate_scaling;
use kivi_defs::model::AxisSource;
use kivi_defs::xdf::hydrate_definitions_axes_from_rom;
use kivi_scanner::a2l_parse::{parse_a2l, A2lCompuKind};

#[test]
fn a2l_rat_func_inversion_linear_form_identical_and_axes() {
    let a2l = r#"
    /begin MOD_COMMON ""
        BYTE_ORDER MSB_LAST
    /end MOD_COMMON

    /begin COMPU_METHOD nmot_uw_q0p25 "" RAT_FUNC "%6.2" "rpm" COEFFS 0 1 0 0 0 0.25 /end COMPU_METHOD
    /begin COMPU_METHOD fak_ub_b1 "" RAT_FUNC "%6.4" "-" COEFFS 0 256 0 0 0 1 /end COMPU_METHOD
    /begin COMPU_METHOD inv_period "" RAT_FUNC "%6.1" "rpm" COEFFS 0 0 1875000 0 1 0 /end COMPU_METHOD
    /begin COMPU_METHOD lin_temp "" LINEAR "%5.1" "C" COEFFS_LINEAR 0.5 -40 /end COMPU_METHOD
    /begin COMPU_METHOD form_deg "" FORM "%5.2" "deg" /begin FORMULA "X1 * 0.75 - 48" /end FORMULA /end COMPU_METHOD
    /begin COMPU_METHOD ident "" IDENTICAL "%5.0" "raw" /end COMPU_METHOD

    /begin RECORD_LAYOUT ComAxisRpm
        NO_AXIS_PTS_X 1 UBYTE
        AXIS_PTS_X 2 UWORD INDEX_INCR DIRECT
    /end RECORD_LAYOUT

    /begin RECORD_LAYOUT StdInlineMap
        NO_AXIS_PTS_X 1 UBYTE
        NO_AXIS_PTS_Y 2 UBYTE
        AXIS_PTS_X 3 UWORD INDEX_INCR DIRECT
        AXIS_PTS_Y 4 UWORD INDEX_INCR DIRECT
        FNC_VALUES 5 UWORD COLUMN_DIR DIRECT
    /end RECORD_LAYOUT

    /begin RECORD_LAYOUT ValBlkLayout
        FNC_VALUES 1 SWORD COLUMN_DIR DIRECT
    /end RECORD_LAYOUT

    /begin AXIS_PTS RPM_COM "Common RPM axis" 0x800100 rpm ComAxisRpm 0.0 nmot_uw_q0p25 4 0.0 16000.0 /end AXIS_PTS

    /begin CHARACTERISTIC MAIN_FUEL "Main Fuel" MAP 0x800200 ComAxisRpm 0.0 ident 0.0 255.0
        /begin AXIS_DESCR FIX_AXIS TPS lin_temp 3 0.0 100.0
            /begin FIX_AXIS_PAR_LIST 80 120 160 /end FIX_AXIS_PAR_LIST
        /end AXIS_DESCR
        /begin AXIS_DESCR COM_AXIS RPM nmot_uw_q0p25 4 0.0 16000.0
            AXIS_PTS_REF RPM_COM
        /end AXIS_DESCR
    /end CHARACTERISTIC

    /begin CHARACTERISTIC STD_CURVE "Inline curve" CURVE 0x800300 StdInlineMap 0.0 form_deg 0.0 90.0
        /begin AXIS_DESCR STD_AXIS RPM nmot_uw_q0p25 3 0.0 16000.0 /end AXIS_DESCR
    /end CHARACTERISTIC

    /begin CHARACTERISTIC FIX_SHIFT_CURVE "Fix shift" CURVE 0x800400 ValBlkLayout 0.0 inv_period 0.0 16000.0
        /begin AXIS_DESCR FIX_AXIS IDX ident 4 0.0 4000.0
            FIX_AXIS_PAR 500 8 4
        /end AXIS_DESCR
    /end CHARACTERISTIC

    /begin CHARACTERISTIC BLK_MAT "Matrix ValBlk" VAL_BLK 0x800500 ValBlkLayout 0.0 lin_temp -40.0 150.0
        MATRIX_DIM 2 4
    /end CHARACTERISTIC
    "#;

    let doc = parse_a2l(a2l).expect("parse Wave 2 A2L");

    let rpm_cm = doc.conversion_for("nmot_uw_q0p25").unwrap();
    assert_eq!(rpm_cm.kind, A2lCompuKind::RatFunc);
    assert!((rpm_cm.int_to_phys(64000.0) - 16000.0).abs() < 1e-6);

    let fak_cm = doc.conversion_for("fak_ub_b1").unwrap();
    assert!((fak_cm.int_to_phys(256.0) - 1.0).abs() < 1e-6);

    let inv_cm = doc.conversion_for("inv_period").unwrap();
    assert!((inv_cm.int_to_phys(125.0) - 15000.0).abs() < 1e-6);
    assert!((inv_cm.int_to_phys(300.0) - 6250.0).abs() < 1e-6);

    let lin_cm = doc.conversion_for("lin_temp").unwrap();
    assert_eq!(lin_cm.kind, A2lCompuKind::Linear);
    assert!((lin_cm.int_to_phys(100.0) - 10.0).abs() < 1e-6);

    let form_cm = doc.conversion_for("form_deg").unwrap();
    assert_eq!(form_cm.kind, A2lCompuKind::Form);
    assert!((form_cm.int_to_phys(100.0) - 27.0).abs() < 1e-6);

    let tr = MemoryAddressTranslator {
        segments: vec![MemorySegmentRule {
            name: "ECU".to_string(),
            cpu_start_address: 0x80_0000,
            cpu_end_address: 0x80_FFFF,
            raw_file_offset: 0,
        }],
    };
    let mut defs = doc.to_definitions(Some(&tr));

    // Build synthetic 2 KiB ROM:
    // @0x100: count byte (4) + 4x u16 LE [4000, 32000, 48000, 64000] -> *0.25 = [1000, 8000, 12000, 16000]
    // @0x300: 1 byte no_x + 1 byte no_y + 3x u16 LE [8000, 40000, 64000] -> *0.25 = [2000, 10000, 16000] + curve data @0x308
    let mut rom = vec![0u8; 2048];
    rom[0x100] = 4;
    for (i, raw) in [4000u16, 32000, 48000, 64000].into_iter().enumerate() {
        let off = 0x101 + i * 2;
        rom[off..off + 2].copy_from_slice(&raw.to_le_bytes());
    }
    rom[0x300] = 3;
    rom[0x301] = 0;
    for (i, raw) in [8000u16, 40000, 64000].into_iter().enumerate() {
        let off = 0x302 + i * 2;
        rom[off..off + 2].copy_from_slice(&raw.to_le_bytes());
    }

    hydrate_definitions_axes_from_rom(&mut defs, &rom);

    let main_fuel = defs.maps.iter().find(|m| m.name == "MAIN_FUEL").unwrap();
    assert_eq!((main_fuel.rows, main_fuel.cols), (4, 3));
    let fix_x = main_fuel.x_axis.as_ref().unwrap();
    assert_eq!(fix_x.source, AxisSource::External);
    assert_eq!(fix_x.values, vec![0.0, 20.0, 40.0]);
    let com_y = main_fuel.y_axis.as_ref().unwrap();
    assert_eq!(com_y.address, 0x101);
    assert_eq!(com_y.values, vec![1000.0, 8000.0, 12000.0, 16000.0]);

    let std_curve = defs.maps.iter().find(|m| m.name == "STD_CURVE").unwrap();
    assert!(std_curve.column_major);
    assert_eq!(std_curve.address, 0x308);
    let std_x = std_curve.x_axis.as_ref().unwrap();
    assert_eq!(std_x.address, 0x302);
    assert_eq!(std_x.values, vec![2000.0, 10000.0, 16000.0]);

    let fix_shift = defs.maps.iter().find(|m| m.name == "FIX_SHIFT_CURVE").unwrap();
    let fs_x = fix_shift.x_axis.as_ref().unwrap();
    assert_eq!(fs_x.values, vec![500.0, 756.0, 1012.0, 1268.0]);
    assert!((evaluate_scaling(&fix_shift.scaling.equation, 125.0).unwrap() - 15000.0).abs() < 1e-6);

    let blk = defs.maps.iter().find(|m| m.name == "BLK_MAT").unwrap();
    assert_eq!((blk.rows, blk.cols, blk.dtype), (2, 4, DType::I16));
}

#[test]
fn real_med9_a2l_compu_methods_invert_cleanly() {
    let root = match kivi_core::corpus_test_support::resolve_ecu_master_db_or_local() {
        kivi_core::corpus_test_support::CorpusResolution::Available(p) => p,
        kivi_core::corpus_test_support::CorpusResolution::NotConfigured => return,
    };
    let path = kivi_core::corpus_test_support::require_corpus_file(
        &root,
        "02_CARS/VAG_AUDI_VOLKSWAGEN/VW_GOLF_GTI_MK5_MED9_1/Bosch_MED9_1_TFSI_Factory_Definitions.a2l",
    );
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    let doc = parse_a2l(&String::from_utf8_lossy(&bytes)).expect("parse MED9.1 A2L");
    let rpm = doc
        .conversion_for("nmot_uw_q0p25")
        .expect("nmot_uw_q0p25 present");
    assert!((rpm.int_to_phys(64000.0) - 16000.0).abs() < 1e-6);
    let fak = doc.conversion_for("fak_ub_b1").expect("fak_ub_b1 present");
    assert!((fak.int_to_phys(256.0) - 1.0).abs() < 1e-6);
}
