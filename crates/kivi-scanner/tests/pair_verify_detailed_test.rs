use kivi_defs::xdf::parse_xdf_full;
use kivi_scanner::a2l_parse::parse_a2l;
use kivi_scanner::damos_parse::parse_damos;
use kivi_scanner::pair_verify::{
    specs_from_a2l, specs_from_damos, specs_from_map_defs, specs_from_parsed_xdf,
    verify_tables_detailed, MatchLevel, TableVerifyStatus, VerifyAxisSpec, VerifyTableSpec,
};
use kivi_scanner::xdf_parse::parse_xdf_xml;

fn external_db_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("ECU_MASTER_DB")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .filter(|p| p.exists())
}

fn make_synthetic_pair_rom() -> (Vec<u8>, Vec<VerifyTableSpec>) {
    let mut rom: Vec<u8> = (0..0x8000).map(|i| ((i * 37) % 251) as u8).collect();
    let mut specs = Vec::new();

    // 1. 1D signed i16_le curve with valid axis
    let c_ax = 0x1000usize;
    let c_z = 0x1020usize;
    for i in 0..8usize {
        rom[c_ax + i * 2..c_ax + i * 2 + 2].copy_from_slice(&((1000 + i * 500) as u16).to_le_bytes());
        let val = (-400i16 + (i as i16) * 120).to_le_bytes();
        rom[c_z + i * 2..c_z + i * 2 + 2].copy_from_slice(&val);
    }
    specs.push(VerifyTableSpec {
        id: "curve_i16".to_string(),
        name: "Spark Trim".to_string(),
        address: c_z,
        rows: 1,
        cols: 8,
        elem_bytes: 2,
        is_signed: true,
        is_float: false,
        little_endian: true,
        column_major: false,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        x_axis: Some(VerifyAxisSpec {
            address: c_ax,
            length: 8,
            elem_bytes: 2,
            is_signed: false,
            is_float: false,
            little_endian: true,
            major_stride_bits: 0,
            minor_stride_bits: 0,
        }),
        y_axis: None,
    });

    // 2. Column-major f32_le 6x6 surface
    let f_off = 0x1400usize;
    for c in 0..6usize {
        for r in 0..6usize {
            let v = (10.0f32 + r as f32 * 2.5 + c as f32 * 1.25).to_le_bytes();
            let o = f_off + (c * 6 + r) * 4;
            rom[o..o + 4].copy_from_slice(&v);
        }
    }
    specs.push(VerifyTableSpec {
        id: "f32_colmajor".to_string(),
        name: "VE Target".to_string(),
        address: f_off,
        rows: 6,
        cols: 6,
        elem_bytes: 4,
        is_signed: false,
        is_float: true,
        little_endian: true,
        column_major: true,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        x_axis: None,
        y_axis: None,
    });

    // 3..6 Smooth 16-bit BE surfaces + 7 FlatConstant stock table
    for t in 0..4usize {
        let base = 0x2000 + t * 0x200;
        for r in 0..8usize {
            for c in 0..8usize {
                let v = (800 + r * 60 + c * 25) as u16;
                let o = base + (r * 8 + c) * 2;
                rom[o..o + 2].copy_from_slice(&v.to_be_bytes());
            }
        }
        specs.push(VerifyTableSpec {
            id: format!("smooth_{t}"),
            name: format!("Map {t}"),
            address: base,
            rows: 8,
            cols: 8,
            elem_bytes: 2,
            is_signed: false,
            is_float: false,
            little_endian: false,
            column_major: false,
            major_stride_bits: 0,
            minor_stride_bits: 0,
            x_axis: None,
            y_axis: None,
        });
    }

    // FlatConstant stock table (non-FF value 0x0800) must not fail the definition
    let flat_base = 0x3000usize;
    for i in 0..64usize {
        rom[flat_base + i * 2..flat_base + i * 2 + 2].copy_from_slice(&0x0800u16.to_be_bytes());
    }
    specs.push(VerifyTableSpec {
        id: "flat_const".to_string(),
        name: "Flat Stock Limit".to_string(),
        address: flat_base,
        rows: 8,
        cols: 8,
        elem_bytes: 2,
        is_signed: false,
        is_float: false,
        little_endian: false,
        column_major: false,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        x_axis: None,
        y_axis: None,
    });

    (rom, specs)
}

#[test]
fn synthetic_detailed_verifier_handles_curves_f32_colmajor_flat_and_erasure() {
    let (rom, specs) = make_synthetic_pair_rom();
    let v = verify_tables_detailed(&rom, &specs);
    assert_eq!(v.match_level, MatchLevel::Verified, "{v:?}");
    assert_eq!(v.tables_smooth, 6, "curve + f32 colmajor + 4 u16 maps must be smooth");
    assert_eq!(v.tables_flat_constant, 1);
    assert_eq!(v.tables_flat_erasure, 0);

    // Now test erased flash padding rejection
    let erased = vec![0xFFu8; 0x8000];
    let bad = verify_tables_detailed(&erased, &specs);
    assert_eq!(bad.match_level, MatchLevel::Mismatch, "{bad:?}");
    assert_eq!(bad.tables_flat_erasure, 7);
    assert!(bad
        .per_table
        .iter()
        .all(|t| t.status == TableVerifyStatus::FlatErasure));
}

#[test]
fn real_factory_pairs_pass_and_cross_rom_mismatches_fail() {
    let pairs: &[(&str, &str, &str)] = &[
        (
            "Suzuki_48L20_EU",
            "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.bin",
            "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.xdf",
        ),
        (
            "Suzuki_48L00",
            "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L00.bin",
            "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L00.xdf",
        ),
        (
            "Suzuki_5JCZSJB0",
            "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/5JCZSJB0.bin",
            "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/5JCZSJB0.xdf",
        ),
        (
            "BMW_S58_MG1CS024",
            "02_CARS/BMW/S58_M3_M4_G80_G82_A2L_XDF/00005C64144606_original.bin",
            "02_CARS/BMW/S58_M3_M4_G80_G82_A2L_XDF/00005C64144606.xdf",
        ),
        (
            "BMW_B58_Gen2_MG1CS201",
            "02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/00005D55289606_MapSwitchBase.bin",
            "02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/00005D55289606.xdf",
        ),
        (
            "BMW_S63_F90_MG1",
            "02_CARS/BMW/N63_S63_TWIN_TURBO_V8_A2L_XDF/00004ACF287806_original.bin",
            "02_CARS/BMW/N63_S63_TWIN_TURBO_V8_A2L_XDF/00004ACF287806.xdf",
        ),
        (
            "BMW_B58_Gen1_MG1CS003",
            "02_CARS/BMW/MG_FLASHER_B58_B48_S58_S55_XDFS/B48 B58 Gen 1/BMW_B58_3.0T_BOSCH_MG1CS003_10SW002828_iRom_original.bin",
            "02_CARS/BMW/MG_FLASHER_B58_B48_S58_S55_XDFS/B48 B58 Gen 1/BMW_B58_MG1CS003_R0C9J772B.xdf",
        ),
        (
            "BMW_S55_MEVD17",
            "02_CARS/BMW/BMW_F_SERIES_N55_S55_N13_MEVD17/000021571DAA01_MapSwitchBase.bin",
            "02_CARS/BMW/BMW_F_SERIES_N55_S55_N13_MEVD17/000021571DAA01.xdf",
        ),
        (
            "Audi_RS3_MED17",
            "02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_TTRS_RS3_MED17_1_62/MED17_1_62_8S0907404L__0001_STOCK.bin",
            "02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_TTRS_RS3_MED17_1_62/404L_normal.xdf",
        ),
        (
            "Suzuki_5JCZSNC0",
            "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/5JCZSNC0.bin",
            "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/5JCZSNC0.xdf",
        ),
        (
            "Honda_MSX125_K26_B13",
            "01_MOTORCYCLES/HONDA/MINI_MOTO_MSX125_MONKEY/38770-K26-B13.bin",
            "01_MOTORCYCLES/HONDA/MINI_MOTO_MSX125_MONKEY/38770-K26-B13.xdf",
        ),
        (
            "Honda_CBR250RR_K64",
            "01_MOTORCYCLES/HONDA/SPORT_CBR250RR/CBR250RR-38770-K64-ND1_BIN.bin",
            "01_MOTORCYCLES/HONDA/SPORT_CBR250RR/CBR250RR_38770-K64-ND1_PUBLIC_v1.xdf",
        ),
    ];

    // Single-table XDFs (< 4 tables) must honestly report Inconclusive rather than overclaiming.
    if let Some(db) = external_db_dir() {
        for (bin_rel, xdf_rel) in [
            (
                "02_CARS/VOLVO_SAAB/VOLVO_ME7_T5_R/50WRHJ-23WRA.bin",
                "02_CARS/VOLVO_SAAB/VOLVO_ME7_T5_R/50WRHJ-23WRA.xdf",
            ),
            (
                "02_CARS/VAG_AUDI_VOLKSWAGEN/GOLF_MK4_A3_MOTRONIC_1_8T_AGU/06A906018CG.bin",
                "02_CARS/VAG_AUDI_VOLKSWAGEN/GOLF_MK4_A3_MOTRONIC_1_8T_AGU/06A906018CG.xdf",
            ),
        ] {
            let b_p = db.join(bin_rel);
            let x_p = db.join(xdf_rel);
            if b_p.exists() && x_p.exists() {
                let rom = std::fs::read(&b_p).unwrap();
                let xml = String::from_utf8_lossy(&std::fs::read(&x_p).unwrap()).into_owned();
                let defs = parse_xdf_full(&xml).unwrap();
                let specs = specs_from_map_defs(&defs.maps);
                let v = verify_tables_detailed(&rom, &specs);
                assert_eq!(v.match_level, MatchLevel::Inconclusive, "{v:?}");
            }
        }

        for &(label, rel_bin, rel_xdf) in pairs {
            let bin_p = db.join(rel_bin);
            let xdf_p = db.join(rel_xdf);
            if !bin_p.exists() || !xdf_p.exists() {
                continue;
            }
            let rom = std::fs::read(&bin_p).unwrap();
            let raw_xdf = std::fs::read(&xdf_p).unwrap();
            let xml = String::from_utf8_lossy(&raw_xdf);
            let defs = parse_xdf_full(&xml).expect("parse_xdf_full");
            let specs = specs_from_map_defs(&defs.maps);
            let v = verify_tables_detailed(&rom, &specs);
            eprintln!(
                "FACTORY {label}: {:?} score={:.2} {}",
                v.match_level, v.confidence_score, v.summary
            );
            assert!(
                matches!(v.match_level, MatchLevel::Verified),
                "expected Verified on factory pair {label}, got {:?}: {}",
                v.match_level,
                v.summary
            );

            let parsed = parse_xdf_xml(&xml).expect("parse_xdf_xml");
            let p_specs = specs_from_parsed_xdf(&parsed);
            let pv = verify_tables_detailed(&rom, &p_specs);
            assert!(
                matches!(pv.match_level, MatchLevel::Verified | MatchLevel::Warning),
                "expected Verified/Warning via ParsedXdf on {label}, got {:?}: {}",
                pv.match_level,
                pv.summary
            );
        }

        // Wrong-ROM swap tests (including hard same-brand MG1 S58 XDF on S63 BIN!)
        let mismatches: &[(&str, &str, &str)] = &[
            (
                "BMW_S58_XDF_on_S63_BIN",
                "02_CARS/BMW/N63_S63_TWIN_TURBO_V8_A2L_XDF/00004ACF287806_original.bin",
                "02_CARS/BMW/S58_M3_M4_G80_G82_A2L_XDF/00005C64144606.xdf",
            ),
            (
                "Suzuki_48L20_XDF_on_5JCZSJB0_BIN",
                "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/5JCZSJB0.bin",
                "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.xdf",
            ),
            (
                "Honda_CBR250RR_XDF_on_BMW_S58_BIN",
                "02_CARS/BMW/S58_M3_M4_G80_G82_A2L_XDF/00005C64144606_original.bin",
                "01_MOTORCYCLES/HONDA/SPORT_CBR250RR/CBR250RR_38770-K64-ND1_PUBLIC_v1.xdf",
            ),
        ];

        for &(label, rel_bin, rel_xdf) in mismatches {
            let bin_p = db.join(rel_bin);
            let xdf_p = db.join(rel_xdf);
            if !bin_p.exists() || !xdf_p.exists() {
                continue;
            }
            let rom = std::fs::read(&bin_p).unwrap();
            let raw_xdf = std::fs::read(&xdf_p).unwrap();
            let xml = String::from_utf8_lossy(&raw_xdf);
            let defs = parse_xdf_full(&xml).unwrap();
            let specs = specs_from_map_defs(&defs.maps);
            let v = verify_tables_detailed(&rom, &specs);
            eprintln!(
                "MISMATCH {label}: {:?} score={:.2} {}",
                v.match_level, v.confidence_score, v.summary
            );
            assert!(
                matches!(v.match_level, MatchLevel::Mismatch | MatchLevel::Warning),
                "mismatched pair {label} must NOT verify as Verified: {:?} ({})",
                v.match_level,
                v.summary
            );
        }
    }

    // Smoke test A2L and DAMOS spec builders on synthetic documents
    let a2l_src = r#"
    /begin PROJECT P "p"
      /begin MODULE M "m"
        /begin RECORD_LAYOUT RL
          FNC_VALUES 1 UWORD ROW_DIR DIRECT
        /end RECORD_LAYOUT
        /begin CHARACTERISTIC MAP1 "m" MAP 0x2000 RL 0 CM 0 100
          /begin AXIS_DESCR STD_AXIS NO_INPUT 0 8 0 100 /end AXIS_DESCR
          /begin AXIS_DESCR STD_AXIS NO_INPUT 0 8 0 100 /end AXIS_DESCR
        /end CHARACTERISTIC
      /end MODULE
    /end PROJECT"#;
    if let Ok(doc) = parse_a2l(a2l_src) {
        let a2l_specs = specs_from_a2l(&doc, None);
        assert_eq!(a2l_specs.len(), 1);
    }

    let dam_src = "1, /UMP, {}, test_map, {Test}, $2000, 2056, 0, c, 0, $FF, K;\n";
    if let Ok(doc) = parse_damos(dam_src) {
        let dam_specs = specs_from_damos(&doc, None);
        assert_eq!(dam_specs.len(), 1);
    }
}
