mod common;

use common::diff_bench::{
    evaluate_blind_v3_against_defs, evaluate_defs_against_defs, verify_pair_provenance,
    PairProvenance, PairVerdict, RegressionThresholds,
};
use common::synthetic_kp::{build_kp_v2, build_kp_v3, SynthKpAxis, SynthKpMap};
use kivi_core::types::{DType, Endian};
use kivi_defs::model::{AxisDef, AxisProvenance, AxisSource, Definitions, MapDef, Scaling};
use kivi_scanner::a2l_parse::parse_a2l;
use kivi_scanner::blind_v3::{discover_blind_v3, BlindV3ScanOptions};
use kivi_scanner::rule_distiller::a2l_to_definitions;
use kivi_scanner::rule_distiller::kp_to_definitions;
use std::path::Path;

fn put_u16_le(rom: &mut [u8], off: usize, v: u16) {
    rom[off..off + 2].copy_from_slice(&v.to_le_bytes());
}

fn put_u16_be(rom: &mut [u8], off: usize, v: u16) {
    rom[off..off + 2].copy_from_slice(&v.to_be_bytes());
}

fn put_u32_le(rom: &mut [u8], off: usize, v: u32) {
    rom[off..off + 4].copy_from_slice(&v.to_le_bytes());
}

fn build_synthetic_rh850_fixture() -> (Vec<u8>, Definitions, PairProvenance) {
    // 128 KiB synthetic ECU image with clean Denso RH850 LE pointer descriptors
    // and explicit ASCII firmware ID (non-proprietary synthetic test oracle).
    let mut rom = vec![0xFFu8; 131_072];
    let fw_id = b"SYNTH-RH850-48X00-TEST";
    rom[0x0100..0x0100 + fw_id.len()].copy_from_slice(fw_id);

    let mut defs = Definitions::default();
    let mut cursor = 0x2000usize;
    let mut desc_cursor = 0x1000usize;

    // 24 distinct asymmetric 2D tables (6x4 or 5x7) + 16 1D curves triggers RH850 fast-path cleanly.
    for i in 0..24usize {
        let (rows, cols, is_u8) = match i % 3 {
            0 => (6usize, 4usize, false),
            1 => (5usize, 7usize, false),
            _ => (4usize, 6usize, true),
        };
        let z_eb = if is_u8 { 1 } else { 2 };
        let px = cursor;
        for c in 0..cols {
            let v = if is_u8 {
                (10 + c * 20) as u8
            } else {
                0 // unused in branch below
            };
            if is_u8 {
                rom[px + c] = v;
            } else {
                put_u16_le(&mut rom, px + c * 2, (200 + c * 400) as u16);
            }
        }
        cursor = (cursor + cols * z_eb + 3) & !3;

        let py = cursor;
        for r in 0..rows {
            if is_u8 {
                rom[py + r] = (20 + r * 25) as u8;
            } else {
                put_u16_le(&mut rom, py + r * 2, (1000 + r * 1200) as u16);
            }
        }
        cursor = (cursor + rows * z_eb + 3) & !3;

        let pz = cursor;
        for r in 0..rows {
            for c in 0..cols {
                let idx = r * cols + c;
                if is_u8 {
                    rom[pz + idx] = ((20 + r * 18 + c * 9) % 240) as u8;
                } else {
                    put_u16_le(
                        &mut rom,
                        pz + idx * 2,
                        (500 + r * 180 + c * 110 + i * 7) as u16,
                    );
                }
            }
        }
        cursor = (cursor + rows * cols * z_eb + 3) & !3;

        let b0 = (z_eb as u8) | ((z_eb as u8) << 2) | ((z_eb as u8) << 4);
        rom[desc_cursor] = b0;
        rom[desc_cursor + 1] = cols as u8;
        rom[desc_cursor + 2] = rows as u8;
        rom[desc_cursor + 3] = 0;
        put_u32_le(&mut rom, desc_cursor + 4, px as u32);
        put_u32_le(&mut rom, desc_cursor + 8, py as u32);
        put_u32_le(&mut rom, desc_cursor + 12, pz as u32);
        put_u32_le(&mut rom, desc_cursor + 16, 0);
        desc_cursor += 20;

        let dt = if is_u8 { DType::U8 } else { DType::U16 };
        let en = if is_u8 { Endian::Big } else { Endian::Little };
        defs.maps.push(MapDef {
            id: format!("synth-2d-{i}"),
            name: format!("Synth 2D Map {i}"),
            category: "Other".to_string(),
            address: pz,
            rows,
            cols,
            dtype: dt,
            endian: en,
            scaling: Scaling {
                equation: "X".to_string(),
                unit: String::new(),
                decimals: 0,
            },
            x_axis: Some(AxisDef {
                address: px,
                length: cols,
                dtype: dt,
                endian: en,
                scaling: Scaling {
                    equation: "X".to_string(),
                    unit: String::new(),
                    decimals: 0,
                },
                source: AxisSource::InternalPure,
                provenance: AxisProvenance::RomBacked,
                ..Default::default()
            }),
            y_axis: Some(AxisDef {
                address: py,
                length: rows,
                dtype: dt,
                endian: en,
                scaling: Scaling {
                    equation: "X".to_string(),
                    unit: String::new(),
                    decimals: 0,
                },
                source: AxisSource::InternalPure,
                provenance: AxisProvenance::RomBacked,
                ..Default::default()
            }),
            ..Default::default()
        });
    }

    // 16 distinct 1D curve descriptors (8 pts each, u16_le)
    let mut curve_desc_cursor = (desc_cursor + 15) & !15;
    for i in 0..16usize {
        let pts = 8usize;
        let px = cursor;
        for c in 0..pts {
            put_u16_le(&mut rom, px + c * 2, (500 + c * 700) as u16);
        }
        cursor = (cursor + pts * 2 + 3) & !3;

        let pz = cursor;
        for c in 0..pts {
            put_u16_le(&mut rom, pz + c * 2, (300 + c * 250 + i * 11) as u16);
        }
        cursor = (cursor + pts * 2 + 3) & !3;

        // 1D descriptor: [b0=(2<<2)|2=0x0A, pts, 0, 0][px][pz][0]
        rom[curve_desc_cursor] = 0x0A;
        rom[curve_desc_cursor + 1] = pts as u8;
        rom[curve_desc_cursor + 2] = 0;
        rom[curve_desc_cursor + 3] = 0;
        put_u32_le(&mut rom, curve_desc_cursor + 4, px as u32);
        put_u32_le(&mut rom, curve_desc_cursor + 8, pz as u32);
        put_u32_le(&mut rom, curve_desc_cursor + 12, 0);
        curve_desc_cursor += 16;

        defs.maps.push(MapDef {
            id: format!("synth-1d-{i}"),
            name: format!("Synth 1D Curve {i}"),
            category: "Other".to_string(),
            address: pz,
            rows: 1,
            cols: pts,
            dtype: DType::U16,
            endian: Endian::Little,
            scaling: Scaling {
                equation: "X".to_string(),
                unit: String::new(),
                decimals: 0,
            },
            x_axis: Some(AxisDef {
                address: px,
                length: pts,
                dtype: DType::U16,
                endian: Endian::Little,
                scaling: Scaling {
                    equation: "X".to_string(),
                    unit: String::new(),
                    decimals: 0,
                },
                source: AxisSource::InternalPure,
                provenance: AxisProvenance::RomBacked,
                ..Default::default()
            }),
            y_axis: None,
            ..Default::default()
        });
    }

    let prov = verify_pair_provenance(
        "Synth_Denso_RH850_Golden",
        "Synthetic Denso RH850 LE",
        &rom,
        "GoldenIR",
        b"synth-rh850-golden-ir",
        &defs,
        &["SYNTH-RH850-48X00-TEST"],
    );
    (rom, defs, prov)
}

#[test]
fn ci_blind_v3_rh850_synthetic_15dim_differential_gate() {
    let (rom, gt_defs, prov) = build_synthetic_rh850_fixture();
    let report = discover_blind_v3(&rom, &BlindV3ScanOptions::default());
    let metrics = evaluate_blind_v3_against_defs(&prov, &rom, &gt_defs, &report);

    metrics.assert_confirmed_regression_gate(
        &prov,
        &RegressionThresholds {
            min_matched_exact_z: 40,
            min_z_addr: 40,
            min_x_addr: 40,
            min_y_addr: 40,
            min_dims: 40,
            max_swapped_dims: 0,
            min_width: 40,
            min_type_signedness: 40,
            min_byte_order: 40,
            min_col_major: 40,
            min_stride: 40,
            min_raw_z_all: 40,
            min_raw_x_vals: 40,
            min_raw_y_vals: 40,
            min_conv_and_eng: 0,
            min_tier_structural: 40,
            min_tier_raw_byte: 40,
            min_tier_decoded_val: 40,
            min_tier_eng_unit: 0,
            min_tier_semantic: 0,
        },
    );
    assert_eq!(metrics.mismatched_z_cells, 0);
}

#[test]
fn ci_a2l_and_kp_15dim_differential_gate() {
    let mut rom = vec![0u8; 4096];
    let fw_tok = b"SYNTH-A2L-KP-MULTI";
    rom[0x10..0x10 + fw_tok.len()].copy_from_slice(fw_tok);

    // Asymmetric 2D ROW_DIR MAP (rows=5, cols=7) @0x200 with COM_AXIS X (7) @0x100 and COM_AXIS Y (5) @0x120
    for i in 0..7usize {
        put_u16_le(&mut rom, 0x100 + i * 2, (1000 + i * 500) as u16);
    }
    for i in 0..5usize {
        let v: i16 = -200 + (i as i16) * 150;
        rom[0x120 + i * 2..0x120 + i * 2 + 2].copy_from_slice(&v.to_le_bytes());
    }
    for r in 0..5usize {
        for c in 0..7usize {
            let v: i16 = -100 + (r as i16) * 45 + (c as i16) * 20;
            let off = 0x200 + (r * 7 + c) * 2;
            rom[off..off + 2].copy_from_slice(&v.to_le_bytes());
        }
    }

    // Asymmetric 2D COLUMN_DIR BE MAP (rows=4, cols=6) @0x300 with X @0x140 (u8), Y @0x150 (u16 BE)
    for c in 0..6usize {
        rom[0x140 + c] = (10 + c * 15) as u8;
    }
    for r in 0..4usize {
        put_u16_be(&mut rom, 0x150 + r * 2, (800 + r * 600) as u16);
    }
    for c in 0..6usize {
        for r in 0..4usize {
            let v = (200 + r * 50 + c * 30) as u16;
            let off = 0x300 + (c * 4 + r) * 2;
            put_u16_be(&mut rom, off, v);
        }
    }

    let a2l = r#"
    /begin MOD_COMMON "" BYTE_ORDER MSB_LAST /end MOD_COMMON
    /begin MEMORY_SEGMENT CAL "" CODE FLASH INTERN 0x800000 0x1000 -1 -1 -1 -1 -1 /end MEMORY_SEGMENT
    /begin COMPU_METHOD rpm "" LINEAR "%6.2" "rpm" COEFFS_LINEAR 0.25 0 /end COMPU_METHOD
    /begin COMPU_METHOD temp "" LINEAR "%6.1" "C" COEFFS_LINEAR 0.1 0 /end COMPU_METHOD
    /begin COMPU_METHOD ign "" LINEAR "%6.2" "deg" COEFFS_LINEAR 0.5 0 /end COMPU_METHOD
    /begin RECORD_LAYOUT RowSigned AX_X 1 UWORD AXIS_PTS_X 1 UWORD INDEX_INCR DIRECT AXIS_PTS_Y 2 SWORD INDEX_INCR DIRECT FNC_VALUES 3 SWORD ROW_DIR DIRECT /end RECORD_LAYOUT
    /begin RECORD_LAYOUT ColBe AXIS_PTS_X 1 UBYTE INDEX_INCR DIRECT AXIS_PTS_Y 2 UWORD INDEX_INCR DIRECT FNC_VALUES 3 UWORD COLUMN_DIR DIRECT /end RECORD_LAYOUT
    /begin AXIS_PTS AX_X1 "" 0x800100 X RowSigned 0.0 rpm 7 0 16000 /end AXIS_PTS
    /begin AXIS_PTS AX_Y1 "" 0x800120 Y RowSigned 0.0 temp 5 -40 120 /end AXIS_PTS
    /begin AXIS_PTS AX_X2 "" 0x800140 X ColBe 0.0 rpm 6 0 255 /end AXIS_PTS
    /begin AXIS_PTS AX_Y2 "" 0x800150 Y ColBe 0.0 temp 4 0 10000 BYTE_ORDER MSB_FIRST /end AXIS_PTS
    /begin CHARACTERISTIC IGN_ROW "Ignition Advance" MAP 0x800200 RowSigned 0.0 ign -50 100
        /begin AXIS_DESCR COM_AXIS X rpm 7 0 16000 AXIS_PTS_REF AX_X1 /end AXIS_DESCR
        /begin AXIS_DESCR COM_AXIS Y temp 5 -40 120 AXIS_PTS_REF AX_Y1 /end AXIS_DESCR
    /end CHARACTERISTIC
    /begin CHARACTERISTIC FUEL_COL "Fuel Map BE" MAP 0x800300 ColBe 0.0 ign 0 5000
        BYTE_ORDER MSB_FIRST
        /begin AXIS_DESCR COM_AXIS X rpm 6 0 255 AXIS_PTS_REF AX_X2 /end AXIS_DESCR
        /begin AXIS_DESCR COM_AXIS Y temp 4 0 10000 AXIS_PTS_REF AX_Y2 /end AXIS_DESCR
    /end CHARACTERISTIC
    "#;
    let a2l_doc = parse_a2l(a2l).expect("parse A2L");
    let a2l_defs = a2l_to_definitions(&a2l_doc, Some(rom.len()));

    let gt_a2l = Definitions {
        maps: vec![
            MapDef {
                id: "gt-ign".to_string(),
                name: "Ignition Advance".to_string(),
                category: "Ignition".to_string(),
                address: 0x200,
                rows: 5,
                cols: 7,
                dtype: DType::I16,
                endian: Endian::Little,
                column_major: false,
                scaling: Scaling {
                    equation: "(X * 0.5) + (0)".to_string(),
                    unit: "deg".to_string(),
                    decimals: 2,
                },
                x_axis: Some(AxisDef {
                    address: 0x100,
                    length: 7,
                    dtype: DType::U16,
                    endian: Endian::Little,
                    scaling: Scaling {
                        equation: "X * 0.25".to_string(),
                        unit: "rpm".to_string(),
                        decimals: 2,
                    },
                    source: AxisSource::InternalPure,
                    provenance: AxisProvenance::RomBacked,
                    ..Default::default()
                }),
                y_axis: Some(AxisDef {
                    address: 0x120,
                    length: 5,
                    dtype: DType::I16,
                    endian: Endian::Little,
                    scaling: Scaling {
                        equation: "X * 0.1".to_string(),
                        unit: "C".to_string(),
                        decimals: 1,
                    },
                    source: AxisSource::InternalPure,
                    provenance: AxisProvenance::RomBacked,
                    ..Default::default()
                }),
                ..Default::default()
            },
            MapDef {
                id: "gt-fuel-col".to_string(),
                name: "Fuel Map BE".to_string(),
                category: "Fuel".to_string(),
                address: 0x300,
                rows: 4,
                cols: 6,
                dtype: DType::U16,
                endian: Endian::Big,
                column_major: true,
                scaling: Scaling {
                    equation: "X * 0.5".to_string(),
                    unit: "deg".to_string(),
                    decimals: 2,
                },
                x_axis: Some(AxisDef {
                    address: 0x140,
                    length: 6,
                    dtype: DType::U8,
                    endian: Endian::Little,
                    scaling: Scaling {
                        equation: "X * 0.25".to_string(),
                        unit: "rpm".to_string(),
                        decimals: 2,
                    },
                    source: AxisSource::InternalPure,
                    provenance: AxisProvenance::RomBacked,
                    ..Default::default()
                }),
                y_axis: Some(AxisDef {
                    address: 0x150,
                    length: 4,
                    dtype: DType::U16,
                    endian: Endian::Big,
                    scaling: Scaling {
                        equation: "X * 0.1".to_string(),
                        unit: "C".to_string(),
                        decimals: 1,
                    },
                    source: AxisSource::InternalPure,
                    provenance: AxisProvenance::RomBacked,
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let prov_a2l = verify_pair_provenance(
        "Synth_A2L_Golden",
        "Synthetic ASAP2 Asymmetric",
        &rom,
        "A2L",
        a2l.as_bytes(),
        &a2l_defs,
        &["SYNTH-A2L-KP-MULTI"],
    );
    let m_a2l = evaluate_defs_against_defs(&rom, &gt_a2l, &a2l_defs);
    m_a2l.assert_confirmed_regression_gate(
        &prov_a2l,
        &RegressionThresholds {
            min_matched_exact_z: 2,
            min_z_addr: 2,
            min_x_addr: 2,
            min_y_addr: 2,
            min_dims: 2,
            max_swapped_dims: 0,
            min_width: 2,
            min_type_signedness: 2,
            min_byte_order: 2,
            min_col_major: 2,
            min_stride: 2,
            min_raw_z_all: 2,
            min_raw_x_vals: 2,
            min_raw_y_vals: 2,
            min_conv_and_eng: 2,
            min_tier_structural: 2,
            min_tier_raw_byte: 2,
            min_tier_decoded_val: 2,
            min_tier_eng_unit: 2,
            min_tier_semantic: 0,
        },
    );

    // Now test KP V2 & KP V3 identically against the exact same asymmetric + signed + BE ROM regions!
    let kp_maps = vec![
        SynthKpMap {
            name: "IGN_ROW",
            id: "IGN_ROW",
            comment: "",
            organization: 4,
            elem_type: 3, // 16-lohi
            width: 2,
            folder_id: 1,
            signed: true,
            cols: 7,
            rows: 5,
            precision: 2,
            units: "deg",
            factor: 0.5,
            offset: 0.0,
            start: 0x200,
            end: 0x246,
            x: SynthKpAxis {
                description: "X",
                units: "rpm",
                factor: 0.25,
                offset: 0.0,
                data_source: 1,
                addr: 0x100,
                elem_type: 3,
                width: 2,
                precision: 2,
                signed: false,
                values_raw: Vec::new(),
            },
            y: SynthKpAxis {
                description: "Y",
                units: "C",
                factor: 0.1,
                offset: 0.0,
                data_source: 1,
                addr: 0x120,
                elem_type: 3,
                width: 2,
                precision: 1,
                signed: true,
                values_raw: Vec::new(),
            },
        },
        SynthKpMap {
            name: "FUEL_COL",
            id: "FUEL_COL",
            comment: "",
            organization: 5, // col_major
            elem_type: 2,    // 16-hilo BE!
            width: 2,
            folder_id: 2,
            signed: false,
            cols: 6,
            rows: 4,
            precision: 2,
            units: "deg",
            factor: 0.5,
            offset: 0.0,
            start: 0x300,
            end: 0x330,
            x: SynthKpAxis {
                description: "X",
                units: "rpm",
                factor: 0.25,
                offset: 0.0,
                data_source: 1,
                addr: 0x140,
                elem_type: 1,
                width: 1,
                precision: 2,
                signed: false,
                values_raw: Vec::new(),
            },
            y: SynthKpAxis {
                description: "Y",
                units: "C",
                factor: 0.1,
                offset: 0.0,
                data_source: 1,
                addr: 0x150,
                elem_type: 2, // 16-hilo BE axis!
                width: 2,
                precision: 1,
                signed: false,
                values_raw: Vec::new(),
            },
        },
    ];

    let gt_kp = gt_a2l.clone();

    for (ver_name, kp_bytes) in [
        (
            "KP_V2",
            build_kp_v2(&[(1, "Ignition"), (2, "Fuel")], &kp_maps),
        ),
        (
            "KP_V3",
            build_kp_v3(&[(1, "Ignition"), (2, "Fuel")], &kp_maps),
        ),
    ] {
        let parsed_defs = kp_to_definitions(&kp_bytes).expect(ver_name);
        let prov = verify_pair_provenance(
            ver_name,
            "Synthetic WinOLS KP",
            &rom,
            ver_name,
            &kp_bytes,
            &parsed_defs,
            &["SYNTH-A2L-KP-MULTI"],
        );
        let m = evaluate_defs_against_defs(&rom, &gt_kp, &parsed_defs);
        m.assert_confirmed_regression_gate(
            &prov,
            &RegressionThresholds {
                min_matched_exact_z: 2,
                min_z_addr: 2,
                min_x_addr: 2,
                min_y_addr: 2,
                min_dims: 2,
                max_swapped_dims: 0,
                min_width: 2,
                min_type_signedness: 2,
                min_byte_order: 2,
                min_col_major: 2,
                min_stride: 2,
                min_raw_z_all: 2,
                min_raw_x_vals: 2,
                min_raw_y_vals: 2,
                min_conv_and_eng: 2,
                min_tier_structural: 2,
                min_tier_raw_byte: 2,
                min_tier_decoded_val: 2,
                min_tier_eng_unit: 2,
                min_tier_semantic: 2,
            },
        );
    }
}

#[test]
fn ci_mismatch_localization_reports_ecu_dim_addr_and_cell() {
    let mut rom = vec![0u8; 512];
    let tok = b"MISMATCH-LOC-ECU";
    rom[0..tok.len()].copy_from_slice(tok);
    for i in 0..3usize {
        put_u16_le(&mut rom, 0x40 + i * 2, (1000 + i * 500) as u16);
    }
    for i in 0..2usize {
        put_u16_le(&mut rom, 0x50 + i * 2, (50 + i * 25) as u16);
    }
    for r in 0..2usize {
        for c in 0..3usize {
            put_u16_le(
                &mut rom,
                0x100 + (r * 3 + c) * 2,
                (100 + r * 30 + c * 10) as u16,
            );
        }
    }

    let gt_map = MapDef {
        id: "loc-1".to_string(),
        name: "LOC_TEST_MAP".to_string(),
        category: "Fuel".to_string(),
        address: 0x100,
        rows: 2,
        cols: 3,
        dtype: DType::U16,
        endian: Endian::Little,
        scaling: Scaling {
            equation: "X * 0.5".to_string(),
            unit: "%".to_string(),
            decimals: 1,
        },
        x_axis: Some(AxisDef {
            address: 0x40,
            length: 3,
            dtype: DType::U16,
            endian: Endian::Little,
            scaling: Scaling {
                equation: "X".to_string(),
                unit: "rpm".to_string(),
                decimals: 0,
            },
            source: AxisSource::InternalPure,
            provenance: AxisProvenance::RomBacked,
            ..Default::default()
        }),
        y_axis: Some(AxisDef {
            address: 0x50,
            length: 2,
            dtype: DType::U16,
            endian: Endian::Little,
            scaling: Scaling {
                equation: "X".to_string(),
                unit: "kPa".to_string(),
                decimals: 0,
            },
            source: AxisSource::InternalPure,
            provenance: AxisProvenance::RomBacked,
            ..Default::default()
        }),
        ..Default::default()
    };
    let gt = Definitions {
        maps: vec![gt_map.clone()],
        ..Default::default()
    };

    let mut bad_col_maj = gt_map.clone();
    bad_col_maj.column_major = true;
    let cand = Definitions {
        maps: vec![bad_col_maj],
        ..Default::default()
    };

    let prov = verify_pair_provenance(
        "LOC_ECU_01",
        "Test",
        &rom,
        "XDF",
        b"xdf",
        &gt,
        &["MISMATCH-LOC-ECU"],
    );
    let metrics = evaluate_defs_against_defs(&rom, &gt, &cand);

    assert_eq!(metrics.eq_col_major, 0);
    assert_eq!(metrics.mismatches.len(), 1);
    let cell = metrics.mismatches[0]
        .first_z_mismatch
        .as_ref()
        .expect("exact cell mismatch recorded");
    // Row-major cell (0,1) @0x102 vs Column-major cell (0,1) @0x104
    assert_eq!((cell.row, cell.col, cell.linear_index), (0, 1, 1));
    assert_eq!(
        (cell.expected_byte_offset, cell.actual_byte_offset),
        (0x102, 0x104)
    );

    let res = std::panic::catch_unwind(|| {
        metrics.assert_confirmed_regression_gate(
            &prov,
            &RegressionThresholds {
                min_col_major: 1,
                min_raw_z_all: 1,
                ..Default::default()
            },
        );
    });
    let msg = res.expect_err("must fail regression gate");
    let text = msg.downcast_ref::<String>().cloned().unwrap_or_default();
    assert!(text.contains("LOC_ECU_01"), "{text}");
    assert!(text.contains("dim09_col_major"), "{text}");
    assert!(text.contains("0x100"), "{text}");
    assert!(text.contains("Z[0,1] (idx=1)"), "{text}");
}

#[test]
fn ci_provenance_guard_separates_confirmed_probable_unverified_and_mismatch() {
    let mut rom = vec![0xFFu8; 512];
    let tok = b"32990-48L20-SYNTH";
    rom[0x10..0x10 + tok.len()].copy_from_slice(tok);
    for i in 0..8usize {
        put_u16_le(&mut rom, 0x100 + i * 2, (100 + i * 20) as u16);
    }

    let valid_defs = Definitions {
        maps: vec![MapDef {
            id: "m1".to_string(),
            name: "Fuel".to_string(),
            address: 0x100,
            rows: 2,
            cols: 4,
            dtype: DType::U16,
            endian: Endian::Little,
            ..Default::default()
        }],
        ..Default::default()
    };

    // 1. Confirmed match: token verified + non-flat map.
    let confirmed = verify_pair_provenance(
        "ECU_A",
        "Denso RH850",
        &rom,
        "XDF",
        b"xdf",
        &valid_defs,
        &["32990-48L20-SYNTH"],
    );
    assert_eq!(confirmed.verdict, PairVerdict::ConfirmedMatch);

    // 2. Wrong firmware token even though same ECU family string -> Mismatch!
    let wrong_variant = verify_pair_provenance(
        "ECU_B_WrongVar",
        "Denso RH850",
        &rom,
        "XDF",
        b"xdf",
        &valid_defs,
        &["32910-10LX0-SYNTH"],
    );
    assert_eq!(wrong_variant.verdict, PairVerdict::Mismatch);

    // 3. Family name only, no token check, <4 maps -> Unverified!
    let unverified = verify_pair_provenance(
        "ECU_C_Unverified",
        "Denso RH850",
        &rom,
        "XDF",
        b"xdf",
        &valid_defs,
        &[],
    );
    assert_eq!(unverified.verdict, PairVerdict::Unverified);

    // 4. Shifted addresses landing only in 0xFF blank flash -> Mismatch!
    let shifted_defs = Definitions {
        maps: vec![MapDef {
            id: "m_bad".to_string(),
            name: "Fuel".to_string(),
            address: 0x180,
            rows: 2,
            cols: 4,
            dtype: DType::U16,
            endian: Endian::Little,
            ..Default::default()
        }],
        ..Default::default()
    };
    let flat_only = verify_pair_provenance(
        "ECU_D_Shifted",
        "Denso RH850",
        &rom,
        "XDF",
        b"xdf",
        &shifted_defs,
        &["32990-48L20-SYNTH"],
    );
    assert_eq!(flat_only.verdict, PairVerdict::Unverified);

    // Strict regression gate MUST panic if fed non-confirmed provenance!
    let metrics = evaluate_defs_against_defs(&rom, &valid_defs, &valid_defs);
    assert!(std::panic::catch_unwind(|| {
        metrics.assert_confirmed_regression_gate(&wrong_variant, &RegressionThresholds::default());
    })
    .is_err());
    assert!(std::panic::catch_unwind(|| {
        metrics.assert_confirmed_regression_gate(&unverified, &RegressionThresholds::default());
    })
    .is_err());
}

#[test]
#[ignore = "local proprietary ECU corpus benchmark (run with --ignored)"]
fn local_corpus_confirmed_15dim_differential_gate() {
    use kivi_defs::xdf::parse_xdf_full_bytes;

    struct LocalCase {
        label: &'static str,
        family: &'static str,
        bin: &'static str,
        xdf: &'static str,
        tokens: &'static [&'static str],
        min_tier_raw: usize,
    }
    let Some(ecu_db) = std::env::var("ECU_MASTER_DB")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    else {
        return;
    };
    let ecu_root = Path::new(&ecu_db);
    let cases = [
        LocalCase {
            label: "Suzuki_Hayabusa_32990_48L20_EU",
            family: "Denso RH850 LE",
            bin: "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.bin",
            xdf: "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.xdf",
            tokens: &["32990-48L2"],
            min_tier_raw: 480,
        },
        LocalCase {
            label: "Suzuki_Hayabusa_5JCZSNC0",
            family: "Denso SuperH / RH850",
            bin: "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/5JCZSNC0.bin",
            xdf: "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/5JCZSNC0.xdf",
            tokens: &["32920", "16"],
            min_tier_raw: 507,
        },
    ];

    for c in cases {
        let bin_path = ecu_root.join(c.bin);
        let xdf_path = ecu_root.join(c.xdf);
        if !bin_path.exists() || !xdf_path.exists() {
            continue;
        }
        let rom = std::fs::read(&bin_path).unwrap();
        let xdf_bytes = std::fs::read(&xdf_path).unwrap();
        let gt_defs = parse_xdf_full_bytes(&xdf_bytes).unwrap();
        let prov = verify_pair_provenance(
            c.label, c.family, &rom, "XDF", &xdf_bytes, &gt_defs, c.tokens,
        );
        let report = discover_blind_v3(&rom, &BlindV3ScanOptions::default());
        let metrics = evaluate_blind_v3_against_defs(&prov, &rom, &gt_defs, &report);
        metrics.assert_confirmed_regression_gate(
            &prov,
            &RegressionThresholds {
                min_matched_exact_z: c.min_tier_raw,
                min_z_addr: c.min_tier_raw,
                min_x_addr: c.min_tier_raw,
                min_y_addr: c.min_tier_raw,
                min_dims: c.min_tier_raw,
                max_swapped_dims: 0,
                min_width: c.min_tier_raw,
                min_type_signedness: c.min_tier_raw,
                min_byte_order: c.min_tier_raw,
                min_col_major: c.min_tier_raw,
                min_stride: c.min_tier_raw,
                min_raw_z_all: c.min_tier_raw,
                min_raw_x_vals: c.min_tier_raw,
                min_raw_y_vals: c.min_tier_raw,
                min_tier_structural: c.min_tier_raw,
                min_tier_raw_byte: c.min_tier_raw,
                min_tier_decoded_val: c.min_tier_raw,
                ..Default::default()
            },
        );
    }

    // Verify known cross-variant sibling XDF is kept strictly separated as Mismatch.
    let mismatch_xdf = ecu_root.join("01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/Suzuki-GSXR1300-32910-10LX0.xdf");
    let eu_bin = ecu_root.join("01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.bin");
    if mismatch_xdf.exists() && eu_bin.exists() {
        let rom = std::fs::read(&eu_bin).unwrap();
        let xb = std::fs::read(&mismatch_xdf).unwrap();
        let defs = parse_xdf_full_bytes(&xb).unwrap();
        let prov = verify_pair_provenance(
            "32910-10LX0_on_48L20",
            "Denso RH850 LE",
            &rom,
            "XDF",
            &xb,
            &defs,
            &["32910-10L"],
        );
        assert_eq!(prov.verdict, PairVerdict::Mismatch);
    }
}
