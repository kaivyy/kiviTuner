mod common;

use common::diff_bench::{decode_axis_eng_values, decode_axis_raw_values};
use common::synthetic_kp::{build_kp_v2, build_kp_v3, SynthKpAxis, SynthKpMap};
use kivi_core::types::{DType, Endian};
use kivi_defs::expr::{evaluate_scaling, extract_raw_matrix_from_bytes};
use kivi_defs::xdf::hydrate_definitions_axes_from_rom;
use kivi_scanner::a2l_parse::parse_a2l;
use kivi_scanner::kp_parse::{parse_kp_any, KpParsedAny};
use kivi_scanner::rule_distiller::{a2l_to_definitions, kp_to_definitions};

#[test]
fn a2l_asymmetric_row_dir_and_column_dir_respects_xy_order_and_inline_std_layout() {
    // Verify ASAP2 convention: first AXIS_DESCR is X (cols), second AXIS_DESCR is Y (rows),
    // for COM_AXIS, inline STD_AXIS (testing cursor advance!), ROW_DIR, and COLUMN_DIR.
    let mut rom = vec![0u8; 2048];

    // COM_AXIS X (5 cols) @0x100 (u16 LE): [1000, 2000, 3000, 4000, 5000] (*0.5 = 500..2500 rpm)
    for (i, v) in [1000u16, 2000, 3000, 4000, 5000].into_iter().enumerate() {
        rom[0x100 + i * 2..0x100 + i * 2 + 2].copy_from_slice(&v.to_le_bytes());
    }
    // COM_AXIS Y (3 rows) @0x120 (i16 LE): [-200, 0, 400] (*0.1 = -20, 0, +40 degC)
    for (i, v) in [-200i16, 0, 400].into_iter().enumerate() {
        rom[0x120 + i * 2..0x120 + i * 2 + 2].copy_from_slice(&v.to_le_bytes());
    }

    // 1) ROW_DIR MAP (rows=3, cols=5) @0x200 (SWORD LE)
    let row_data: [[i16; 5]; 3] = [
        [-300, -150, 0, 150, 300],
        [10, 20, 30, 40, 50],
        [100, 200, 300, 400, 500],
    ];
    for (r, row) in row_data.iter().enumerate() {
        for (c, &val) in row.iter().enumerate() {
            let off = 0x200 + (r * 5 + c) * 2;
            rom[off..off + 2].copy_from_slice(&val.to_le_bytes());
        }
    }

    // 2) Inline STD_AXIS + COLUMN_DIR MAP (rows=3, cols=5) @0x300 (SWORD BE!):
    // Layout: NO_AXIS_PTS_X(1B) NO_AXIS_PTS_Y(1B) X(5*u16=10B) Y(3*u16=6B) FNC(5*3*i16 BE)
    // X @0x302..0x30C, Y @0x30C..0x312, Z @0x312..
    rom[0x300] = 5;
    rom[0x301] = 3;
    for (c, v) in [500u16, 1500, 2500, 3500, 4500].into_iter().enumerate() {
        rom[0x302 + c * 2..0x304 + c * 2].copy_from_slice(&v.to_be_bytes());
    }
    for (r, v) in [10u16, 50, 90].into_iter().enumerate() {
        rom[0x30C + r * 2..0x30E + r * 2].copy_from_slice(&v.to_be_bytes());
    }
    let col_data: [[i16; 5]; 3] = [
        [-100, -50, 0, 50, 100],
        [11, 22, 33, 44, 55],
        [-32768, -1, 0, 1, 32767],
    ];
    for (r, row) in col_data.iter().enumerate() {
        for (c, &val) in row.iter().enumerate() {
            let off = 0x312 + (c * 3 + r) * 2;
            rom[off..off + 2].copy_from_slice(&val.to_be_bytes());
        }
    }

    let a2l = r#"
    /begin MOD_COMMON "" BYTE_ORDER MSB_LAST /end MOD_COMMON
    /begin MEMORY_SEGMENT CAL "" CODE FLASH INTERN 0x800000 0x800 -1 -1 -1 -1 -1 /end MEMORY_SEGMENT
    /begin COMPU_METHOD rpm "" LINEAR "%5.1" "rpm" COEFFS_LINEAR 0.5 0 /end COMPU_METHOD
    /begin COMPU_METHOD degc "" LINEAR "%5.1" "C" COEFFS_LINEAR 0.1 0 /end COMPU_METHOD
    /begin COMPU_METHOD val "" LINEAR "%5.2" "raw_u" COEFFS_LINEAR 0.25 10.0 /end COMPU_METHOD
    /begin RECORD_LAYOUT ComRow AXIS_PTS_X 1 UWORD INDEX_INCR DIRECT AXIS_PTS_Y 2 SWORD INDEX_INCR DIRECT FNC_VALUES 3 SWORD ROW_DIR DIRECT /end RECORD_LAYOUT
    /begin RECORD_LAYOUT InlineCol NO_AXIS_PTS_X 1 UBYTE NO_AXIS_PTS_Y 2 UBYTE AXIS_PTS_X 3 UWORD INDEX_INCR DIRECT AXIS_PTS_Y 4 UWORD INDEX_INCR DIRECT FNC_VALUES 5 SWORD COLUMN_DIR DIRECT /end RECORD_LAYOUT
    /begin AXIS_PTS AX_X "" 0x800100 X ComRow 0 rpm 5 0 5000 /end AXIS_PTS
    /begin AXIS_PTS AX_Y "" 0x800120 Y ComRow 0 degc 3 -100 100 /end AXIS_PTS
    /begin CHARACTERISTIC MAP_ROW "Row Asymmetric" MAP 0x800200 ComRow 0 val -5000 5000
        /begin AXIS_DESCR COM_AXIS X rpm 5 0 5000 AXIS_PTS_REF AX_X /end AXIS_DESCR
        /begin AXIS_DESCR COM_AXIS Y degc 3 -100 100 AXIS_PTS_REF AX_Y /end AXIS_DESCR
    /end CHARACTERISTIC
    /begin CHARACTERISTIC MAP_COL "Col Inline" MAP 0x800300 InlineCol 0 val -10000 10000
        BYTE_ORDER MSB_FIRST
        /begin AXIS_DESCR STD_AXIS X rpm 5 0 5000 /end AXIS_DESCR
        /begin AXIS_DESCR STD_AXIS Y degc 3 0 100 /end AXIS_DESCR
    /end CHARACTERISTIC
    "#;

    let doc = parse_a2l(a2l).unwrap();
    assert_eq!(doc.characteristics[0].dimensions(), Some((3, 5)));
    assert_eq!(doc.characteristics[1].dimensions(), Some((3, 5)));

    let mut defs = a2l_to_definitions(&doc, Some(rom.len()));
    hydrate_definitions_axes_from_rom(&mut defs, &rom);

    let m_row = defs.maps.iter().find(|m| m.id == "a2l-MAP_ROW").unwrap();
    assert_eq!((m_row.rows, m_row.cols, m_row.column_major), (3, 5, false));
    assert_eq!(m_row.dtype, DType::I16);
    assert_eq!(m_row.endian, Endian::Little);
    let rx = m_row.x_axis.as_ref().unwrap();
    let ry = m_row.y_axis.as_ref().unwrap();
    assert_eq!((rx.address, rx.length, rx.dtype), (0x100, 5, DType::U16));
    assert_eq!((ry.address, ry.length, ry.dtype), (0x120, 3, DType::I16));
    assert_eq!(
        decode_axis_raw_values(&rom, rx),
        vec![1000.0, 2000.0, 3000.0, 4000.0, 5000.0]
    );
    assert_eq!(
        decode_axis_eng_values(&rom, rx),
        vec![500.0, 1000.0, 1500.0, 2000.0, 2500.0]
    );
    assert_eq!(decode_axis_raw_values(&rom, ry), vec![-200.0, 0.0, 400.0]);
    assert_eq!(decode_axis_eng_values(&rom, ry), vec![-20.0, 0.0, 40.0]);

    let raw_row_mat = extract_raw_matrix_from_bytes(&rom, m_row).unwrap();
    for r in 0..3 {
        for c in 0..5 {
            assert_eq!(raw_row_mat[r][c], row_data[r][c] as f64);
            let eng = evaluate_scaling(&m_row.scaling.equation, raw_row_mat[r][c]).unwrap();
            assert!((eng - (row_data[r][c] as f64 * 0.25 + 10.0)).abs() < 1e-9);
        }
    }

    let m_col = defs.maps.iter().find(|m| m.id == "a2l-MAP_COL").unwrap();
    assert_eq!((m_col.rows, m_col.cols, m_col.column_major), (3, 5, true));
    assert_eq!((m_col.address, m_col.endian), (0x312, Endian::Big));
    let cx = m_col.x_axis.as_ref().unwrap();
    let cy = m_col.y_axis.as_ref().unwrap();
    assert_eq!((cx.address, cx.length, cx.endian), (0x302, 5, Endian::Big));
    assert_eq!((cy.address, cy.length, cy.endian), (0x30C, 3, Endian::Big));

    let raw_col_mat = extract_raw_matrix_from_bytes(&rom, m_col).unwrap();
    for r in 0..3 {
        for c in 0..5 {
            assert_eq!(raw_col_mat[r][c], col_data[r][c] as f64);
        }
    }
}

#[test]
fn a2l_fix_axis_handles_signed_float_non_monotonic_segments_and_extensions() {
    let a2l = r#"
    /begin MOD_COMMON "" BYTE_ORDER MSB_LAST /end MOD_COMMON
    /begin MEMORY_SEGMENT SEG_CODE "" CODE FLASH INTERN 0x800000 0x4000 -1 -1 -1 -1 -1 /end MEMORY_SEGMENT
    /begin MEMORY_SEGMENT SEG_CAL "" DATA FLASH INTERN 0x804000 0x2000 -1 -1 -1 -1 -1 /end MEMORY_SEGMENT
    /begin COMPU_METHOD lin "" LINEAR "%6.2" "C" COEFFS_LINEAR 0.5 -10 /end COMPU_METHOD
    /begin COMPU_METHOD ident "" IDENTICAL "%6.3" "kPa" /end COMPU_METHOD
    /begin RECORD_LAYOUT LayFloat FNC_VALUES 1 FLOAT32_IEEE ROW_DIR DIRECT /end RECORD_LAYOUT
    /begin RECORD_LAYOUT LayInt AXIS_PTS_X 1 SBYTE INDEX_INCR DIRECT AXIS_PTS_Y 2 SWORD INDEX_INCR DIRECT FNC_VALUES 3 SLONG ROW_DIR DIRECT /end RECORD_LAYOUT
    /begin CHARACTERISTIC FIX_CASES "Fix Edge Cases" MAP 0x804100 LayInt 0 lin -1000 1000
        ECU_ADDRESS_EXTENSION 0x02
        /begin AXIS_DESCR FIX_AXIS X lin 4 -100 100
            /begin FIX_AXIS_PAR_LIST 120 40 40 -20 /end FIX_AXIS_PAR_LIST
        /end AXIS_DESCR
        /begin AXIS_DESCR FIX_AXIS Y ident 3 -32768 32767
            FIX_AXIS_PAR -32768 12 3
        /end AXIS_DESCR
    /end CHARACTERISTIC
    /begin CHARACTERISTIC FIX_FLOAT_DEC "Fix Float Decreasing" CURVE 0x0500 LayFloat 0 ident -100 100
        ECU_ADDRESS_EXTENSION 0x80
        /begin AXIS_DESCR FIX_AXIS X ident 4 0 100
            FIX_AXIS_PAR_DIST 12.5 -3.25 4
        /end AXIS_DESCR
    /end CHARACTERISTIC
    "#;

    let doc = parse_a2l(a2l).unwrap();
    assert_eq!(doc.memory_segments.len(), 2);
    assert_eq!(doc.characteristics[0].address_extension, Some(2));
    assert_eq!(doc.characteristics[1].address_extension, Some(0x80));

    // Translator over 32 KiB ROM preserves BOTH SEG_CODE & SEG_CAL!
    let tr = doc.build_translator_for_rom(32768).expect("translator");
    assert!(tr
        .segments
        .iter()
        .any(|s| s.name.contains("SEG_CODE") && s.cpu_start_address == 0x800000));
    assert!(tr
        .segments
        .iter()
        .any(|s| s.name.contains("SEG_CAL") && s.cpu_start_address == 0x804000));

    let defs = a2l_to_definitions(&doc, Some(32768));

    // FIX_CASES: X = non-monotonic plateau+decreasing [120, 40, 40, -20] -> scaled [50, 10, 10, -20] with SBYTE;
    // Y = negative FIX_AXIS_PAR [-32768, -28672, -24576] with SWORD!
    let fix_map = defs.maps.iter().find(|m| m.id == "a2l-FIX_CASES").unwrap();
    assert_eq!(fix_map.address, 0x4100);
    assert_eq!(
        (fix_map.rows, fix_map.cols, fix_map.dtype),
        (3, 4, DType::I32)
    );
    let fx = fix_map.x_axis.as_ref().unwrap();
    assert_eq!(fx.dtype, DType::I8);
    assert_eq!(fx.values, vec![50.0, 10.0, 10.0, -20.0]);
    assert_eq!(
        decode_axis_raw_values(&[], fx),
        vec![120.0, 40.0, 40.0, -20.0]
    );

    let fy = fix_map.y_axis.as_ref().unwrap();
    assert_eq!(fy.dtype, DType::I16);
    assert_eq!(fy.values, vec![-32768.0, -28672.0, -24576.0]);

    // FIX_FLOAT_DEC: float decreasing non-integer step -> inferred DType::F32 + paged ECU_ADDRESS_EXTENSION 0x80 -> 0x800500 -> file off 0x0500!
    let flt = defs
        .maps
        .iter()
        .find(|m| m.id == "a2l-FIX_FLOAT_DEC")
        .unwrap();
    assert_eq!(flt.address, 0x0500);
    assert_eq!(flt.dtype, DType::F32);
    let flt_x = flt.x_axis.as_ref().unwrap();
    assert_eq!(flt_x.dtype, DType::F32);
    assert_eq!(flt_x.values, vec![12.5, 9.25, 6.0, 2.75]);
}

#[test]
fn kp_v2_and_v3_boundary_widths_signedness_endian_and_embedded_non_monotonic_axes() {
    let mut rom = vec![0u8; 4096];

    // 1) I8 signed Big/Single, asymmetric 3x5 (cols=5, rows=3), org=4 (row-major), boundary [-128..127]
    let z1: [[i8; 5]; 3] = [
        [-128, -1, 0, 1, 127],
        [-64, -16, 0, 16, 64],
        [100, -100, 50, -50, 0],
    ];
    for r in 0..3 {
        for c in 0..5 {
            rom[0x100 + r * 5 + c] = z1[r][c] as u8;
        }
    }

    // 2) U16 Big-Endian HiLo column-major (org=5), asymmetric 4x2 (rows=4, cols=2) @0x200
    let z2: [[u16; 2]; 4] = [[0, 65535], [1000, 2000], [32768, 40000], [100, 200]];
    for (r, row) in z2.iter().enumerate() {
        for (c, &val) in row.iter().enumerate() {
            let off = 0x200 + (c * 4 + r) * 2;
            rom[off..off + 2].copy_from_slice(&val.to_be_bytes());
        }
    }

    // 3) I32 Big-Endian HiLo signed 2x3 (rows=2, cols=3) @0x300, boundaries i32::MIN / i32::MAX
    let z3: [[i32; 3]; 2] = [[i32::MIN, -100_000, 0], [100_000, 1_000_000, i32::MAX]];
    for (r, row) in z3.iter().enumerate() {
        for (c, &val) in row.iter().enumerate() {
            let off = 0x300 + (r * 3 + c) * 4;
            rom[off..off + 4].copy_from_slice(&val.to_be_bytes());
        }
    }

    // 4) F32 Little-Endian 1D curve (cols=4, rows=1) @0x400 with ROM-backed non-monotonic X i16 LE @0x440
    let z4: [f32; 4] = [-12.5, 0.0, 1.25, 999.5];
    for (i, v) in z4.into_iter().enumerate() {
        rom[0x400 + i * 4..0x404 + i * 4].copy_from_slice(&v.to_le_bytes());
    }
    let x4_raw: [i16; 4] = [300, -50, -50, 1200];
    for (i, v) in x4_raw.into_iter().enumerate() {
        rom[0x440 + i * 2..0x442 + i * 2].copy_from_slice(&v.to_le_bytes());
    }

    // Embedded non-monotonic BE i16 axis bytes for map 2 (`data_source = 4`)
    let mut emb_x_be = Vec::new();
    for v in [-500i16, 1200] {
        emb_x_be.extend_from_slice(&v.to_be_bytes());
    }
    let mut emb_y_be = Vec::new();
    for v in [4000u16, 1000, 2000, 500] {
        emb_y_be.extend_from_slice(&v.to_be_bytes());
    }

    let kp_maps = vec![
        SynthKpMap {
            name: "I8_SIGNED_ROW",
            id: "I8_SIGNED_ROW",
            comment: "",
            organization: 4,
            elem_type: 1,
            width: 1,
            folder_id: 1,
            signed: true,
            cols: 5,
            rows: 3,
            precision: 2,
            units: "deg",
            factor: 0.75,
            offset: -10.0,
            start: 0x100,
            end: 0x10F,
            x: SynthKpAxis::default(),
            y: SynthKpAxis::default(),
        },
        SynthKpMap {
            name: "U16_BE_COLMAJ",
            id: "U16_BE_COLMAJ",
            comment: "",
            organization: 5,
            elem_type: 2, // 16-hilo BE!
            width: 2,
            folder_id: 2,
            signed: false,
            cols: 2,
            rows: 4,
            precision: 0,
            units: "raw",
            factor: 1.0,
            offset: 0.0,
            start: 0x200,
            end: 0x210,
            x: SynthKpAxis {
                description: "EmbX",
                units: "Nm",
                factor: 0.5,
                offset: 10.0,
                data_source: 4,
                addr: 0,
                elem_type: 2,
                width: 2,
                precision: 1,
                signed: true,
                values_raw: emb_x_be,
            },
            y: SynthKpAxis {
                description: "EmbY",
                units: "rpm",
                factor: 1.0,
                offset: 0.0,
                data_source: 4,
                addr: 0,
                elem_type: 2,
                width: 2,
                precision: 0,
                signed: false,
                values_raw: emb_y_be,
            },
        },
        SynthKpMap {
            name: "I32_BE_LIMITS",
            id: "I32_BE_LIMITS",
            comment: "",
            organization: 4,
            elem_type: 4, // 32-hilo BE signed!
            width: 4,
            folder_id: 1,
            signed: true,
            cols: 3,
            rows: 2,
            precision: 0,
            units: "u",
            factor: 1.0,
            offset: 0.0,
            start: 0x300,
            end: 0x318,
            x: SynthKpAxis::default(),
            y: SynthKpAxis::default(),
        },
        SynthKpMap {
            name: "F32_LE_CURVE",
            id: "F32_LE_CURVE",
            comment: "",
            organization: 3,
            elem_type: 7, // f32 LE!
            width: 4,
            folder_id: 2,
            signed: true,
            cols: 4,
            rows: 1,
            precision: 2,
            units: "mg",
            factor: 2.0,
            offset: -5.0,
            start: 0x400,
            end: 0x410,
            x: SynthKpAxis {
                description: "NonMonoX",
                units: "C",
                factor: 0.1,
                offset: 0.0,
                data_source: 1,
                addr: 0x440,
                elem_type: 3, // 16-lohi signed!
                width: 2,
                precision: 1,
                signed: true,
                values_raw: Vec::new(),
            },
            y: SynthKpAxis::default(),
        },
    ];

    let v2 = build_kp_v2(&[(1, "Signed"), (2, "Curves")], &kp_maps);
    let v3 = build_kp_v3(&[(1, "Signed"), (2, "Curves")], &kp_maps);

    let d2 = kp_to_definitions(&v2).expect("parse V2");
    let d3 = kp_to_definitions(&v3).expect("parse V3");
    assert_eq!(d2.maps.len(), d3.maps.len());

    // V3 must achieve exact structural + value parity with V2 across all 4 tricky maps!
    for (idx, (m2, m3)) in d2.maps.iter().zip(d3.maps.iter()).enumerate() {
        assert_eq!(m3.name, m2.name, "map #{idx}");
        assert_eq!(m3.category, m2.category, "map #{idx}");
        assert_eq!(m3.address, m2.address, "map #{idx}");
        assert_eq!((m3.rows, m3.cols), (m2.rows, m2.cols), "map #{idx}");
        assert_eq!(m3.dtype, m2.dtype, "map #{idx}");
        assert_eq!(m3.endian, m2.endian, "map #{idx}");
        assert_eq!(m3.column_major, m2.column_major, "map #{idx}");

        let raw2 = extract_raw_matrix_from_bytes(&rom, m2).unwrap();
        let raw3 = extract_raw_matrix_from_bytes(&rom, m3).unwrap();
        assert_eq!(raw2, raw3, "raw matrix mismatch on {}", m3.name);
        for row in &raw3 {
            for &rv in row {
                let e2 = evaluate_scaling(&m2.scaling.equation, rv).unwrap();
                let e3 = evaluate_scaling(&m3.scaling.equation, rv).unwrap();
                assert!((e2 - e3).abs() < 1e-6);
            }
        }
    }

    // Explicitly verify embedded axis values & ROM-backed signed non-monotonic axis in V3
    let u16_be = &d3.maps[1];
    assert_eq!(u16_be.endian, Endian::Big);
    assert!(u16_be.column_major);
    assert_eq!(u16_be.x_axis.as_ref().unwrap().dtype, DType::I16);
    assert_eq!(u16_be.x_axis.as_ref().unwrap().endian, Endian::Big);
    assert_eq!(u16_be.x_axis.as_ref().unwrap().values, vec![-240.0, 610.0]);
    assert_eq!(
        u16_be.y_axis.as_ref().unwrap().values,
        vec![4000.0, 1000.0, 2000.0, 500.0]
    );

    let f32_c = &d3.maps[3];
    let f32_x = f32_c.x_axis.as_ref().unwrap();
    assert_eq!((f32_x.dtype, f32_x.endian), (DType::I16, Endian::Little));
    assert_eq!(
        decode_axis_raw_values(&rom, f32_x),
        vec![300.0, -50.0, -50.0, 1200.0]
    );
    let eng_x = decode_axis_eng_values(&rom, f32_x);
    for (a, b) in eng_x.iter().zip([30.0f64, -5.0, -5.0, 120.0]) {
        assert!((a - b).abs() < 1e-9);
    }

    // Verify folders decoded cleanly after EOCD tail in V3
    let KpParsedAny::Binary(f3) = parse_kp_any(&v3).unwrap() else {
        panic!("binary")
    };
    assert_eq!(f3.folders.len(), 2);
}

#[test]
#[ignore = "local proprietary ECU corpus benchmark (run with --ignored)"]
fn local_corpus_a2l_vs_xdf_and_kp_v3_vs_ols_fidelity() {
    use kivi_defs::xdf::parse_xdf_full_bytes;
    use kivi_formats::ols_project::parse_ols;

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
                .format_line("a2l_kp_fidelity")
            );
            return;
        }
    };
    let db_dir = root.join("02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF");

    // 1. BMW MG1CS201 shared maps between A2L and XDF must agree on (rows, cols) and X/Y axes!
    let bin_p = db_dir.join("00005D55508C05_b58o1_original.bin");
    let a2l_p = db_dir.join("R4C9L8N5B_5d55-080_060_005_v7.2.3.a2l");
    let xdf_p = db_dir.join("R4C9L8P7B_5d55-080_072_007_v7.3.xdf");
    if bin_p.exists() && a2l_p.exists() && xdf_p.exists() {
        let rom = std::fs::read(&bin_p).unwrap();
        let a2l_doc = parse_a2l(&String::from_utf8_lossy(&std::fs::read(&a2l_p).unwrap())).unwrap();
        let a2l_defs = a2l_to_definitions(&a2l_doc, Some(rom.len()));
        let xdf_defs = parse_xdf_full_bytes(&std::fs::read(&xdf_p).unwrap()).unwrap();

        let shared_addrs = [0x7c000eusize, 0x7c00aa, 0x7c030a, 0x7c0590];
        for &addr in &shared_addrs {
            let am = a2l_defs
                .maps
                .iter()
                .find(|m| m.address == addr)
                .expect("A2L map");
            let xm = xdf_defs
                .maps
                .iter()
                .find(|m| m.address == addr)
                .expect("XDF map");
            assert_eq!((am.rows, am.cols), (xm.rows, xm.cols), "dims @0x{addr:x}");
            assert_eq!(
                am.x_axis.as_ref().map(|a| a.address),
                xm.x_axis.as_ref().map(|a| a.address),
                "X @0x{addr:x}"
            );
            assert_eq!(
                am.y_axis.as_ref().map(|a| a.address),
                xm.y_axis.as_ref().map(|a| a.address),
                "Y @0x{addr:x}"
            );
        }

        // Inline STD_AXIS AKRGRCC @0x78be12: X=10@0x78be16(20B), Y=12@0x78be2a(24B), Z@0x78be42
        let akr = a2l_defs
            .maps
            .iter()
            .find(|m| m.id == "a2l-AKRGRCC")
            .unwrap();
        assert_eq!((akr.rows, akr.cols, akr.address), (12, 10, 0x78be42));
        assert_eq!(akr.x_axis.as_ref().unwrap().address, 0x78be16);
        assert_eq!(akr.y_axis.as_ref().unwrap().address, 0x78be2a);
    }

    // 2. BMW R1C9J8B3B WinOLS KP V3 vs matching .ols ground truth: zero mismatches on sign/endian/dtype!
    let kp_p = db_dir.join("R1C9J8B3B_MultiMap_full.ols_CCv6.9_ver1.1.kp");
    let ols_p = db_dir.join("R1C9J8B3B_MultiMap_full_stock_data_Winols_project_CCv6.9_ver1.1.ols");
    if kp_p.exists() && ols_p.exists() {
        let KpParsedAny::Binary(kf) = parse_kp_any(&std::fs::read(&kp_p).unwrap()).unwrap() else {
            panic!()
        };
        let ols = parse_ols(&std::fs::read(&ols_p).unwrap()).unwrap();
        let mut compared = 0usize;
        for om in &ols.maps {
            if let Some(km) = kf.maps.iter().find(|k| k.start == om.raw_address) {
                compared += 1;
                assert_eq!(
                    km.signed, om.data_signed,
                    "KP vs OLS Z signed '{}'",
                    km.name
                );
                assert_eq!(
                    km.elem_type, om.cell_data_type as i32,
                    "KP vs OLS Z elem_type '{}'",
                    km.name
                );
                assert_eq!(
                    km.width, om.data_size as i32,
                    "KP vs OLS Z width '{}'",
                    km.name
                );
                // Note: ols_project.rs can swap X/Y presentation vs KP's native cols/rows axis slots,
                // so verify per-axis signedness & element type by matching the shared ROM axis address.
                let ols_axes: Vec<&kivi_formats::ols_project::OlsAxis> =
                    std::iter::once(&om.x_axis)
                        .chain(om.y_axis.iter())
                        .collect();
                for (ax_label, kax) in [("X", &km.x), ("Y", &km.y)] {
                    if kax.data_source != 0 && kax.addr != 0 {
                        if let Some(oax) = ols_axes.iter().find(|o| o.pts_address == kax.addr) {
                            assert_eq!(
                                kax.signed, oax.pts_signed,
                                "KP vs OLS {ax_label} signed '{}'",
                                km.name
                            );
                            assert_eq!(
                                kax.elem_type, oax.pts_data_type as i32,
                                "KP vs OLS {ax_label} dt '{}'",
                                km.name
                            );
                        }
                    }
                }
            }
        }
        assert!(
            compared >= 150,
            "expected >=150 matched KP<->OLS entries, got {compared}"
        );
    }
}
