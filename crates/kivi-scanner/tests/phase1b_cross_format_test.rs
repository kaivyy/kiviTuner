mod common;

use common::diff_bench::{
    evaluate_defs_against_defs, verify_pair_provenance, PairVerdict, RegressionThresholds,
};
use kivi_core::types::{DType, Endian};
use kivi_defs::expr::extract_raw_matrix_from_bytes;
use kivi_defs::model::{AxisDef, AxisProvenance, AxisSource, Definitions, MapDef, Scaling};
use kivi_defs::xdf::{
    definitions_to_workspace_maps, hydrate_definitions_axes_from_rom, hydrate_maps_axes_from_rom,
    parse_xdf_full_bytes,
};
use kivi_formats::ols_project::{parse_ols, OlsAxis, OlsProject};
use kivi_scanner::a2l_parse::parse_a2l;
use kivi_scanner::damos_parse::parse_damos;
use kivi_scanner::rule_distiller::kp_to_definitions;
use kivi_scanner::rule_distiller_taxonomy::a2l_to_definitions;

fn ols_to_defs(proj: &OlsProject, rom_len: Option<usize>) -> Definitions {
    let base_address = proj.versions.first().map(|v| v.base_address).unwrap_or(0) as usize;
    let to_off = |addr: u32| -> usize {
        let a = addr as usize;
        if let Some(len) = rom_len {
            if a < len {
                return a;
            }
            if base_address > 0 && a >= base_address && a - base_address < len {
                return a - base_address;
            }
        }
        a
    };
    let make_axis = |ax: &OlsAxis, len: usize| -> Option<AxisDef> {
        if len == 0 || !ax.has_pts_address || ax.pts_address == 0 {
            return None;
        }
        let dt = match (ax.pts_data_size, ax.pts_signed, ax.pts_data_type) {
            (4, _, 6 | 7) => DType::F32,
            (1, true, _) => DType::I8,
            (1, false, _) => DType::U8,
            (2, true, _) => DType::I16,
            (2, false, _) => DType::U16,
            (4, true, _) => DType::I32,
            (4, false, _) => DType::U32,
            _ => DType::U8,
        };
        let addr = to_off(ax.pts_address);
        Some(AxisDef {
            address: addr,
            length: len.max(1),
            dtype: dt,
            endian: if ax.pts_big_endian {
                Endian::Big
            } else {
                Endian::Little
            },
            scaling: Scaling {
                equation: if ax.has_scaling {
                    format!("X * {} + {}", ax.scale, ax.offset)
                } else {
                    "X".to_string()
                },
                unit: ax.unit.clone(),
                decimals: 2,
            },
            source: AxisSource::InternalPure,
            provenance: if addr > 0 {
                AxisProvenance::RomBacked
            } else {
                AxisProvenance::Missing
            },
            ..Default::default()
        })
    };
    let mut maps = Vec::new();
    for (idx, m) in proj.maps.iter().enumerate() {
        let rows = m.ny.max(1);
        let cols = m.nx.max(1);
        if m.kind == "VALUE" && rows <= 1 && cols <= 1 {
            continue;
        }
        let dt = match (m.data_size, m.data_signed, m.cell_data_type) {
            (4, _, 6 | 7) => DType::F32,
            (1, true, _) => DType::I8,
            (1, false, _) => DType::U8,
            (2, true, _) => DType::I16,
            (2, false, _) => DType::U16,
            (4, true, _) => DType::I32,
            (4, false, _) => DType::U32,
            _ => DType::U8,
        };
        maps.push(MapDef {
            id: format!("ols-{idx}-0x{:x}", m.address),
            name: m.name.clone(),
            category: "OLS".to_string(),
            address: to_off(m.address),
            rows,
            cols,
            dtype: dt,
            endian: if m.cell_big_endian {
                Endian::Big
            } else {
                Endian::Little
            },
            column_major: m.column_major,
            scaling: Scaling {
                equation: if m.has_scaling {
                    format!("X * {} + {}", m.scale, m.offset)
                } else {
                    "X".to_string()
                },
                unit: m.unit.clone(),
                decimals: 2,
            },
            x_axis: make_axis(&m.x_axis, cols),
            y_axis: if rows > 1 {
                m.y_axis.as_ref().and_then(|ya| make_axis(ya, rows))
            } else {
                None
            },
            ..Default::default()
        });
    }
    Definitions {
        maps,
        ..Default::default()
    }
}

fn is_logical_transpose_equivalent(rom: &[u8], gt: &MapDef, cand: &MapDef) -> bool {
    if gt.rows != cand.cols || gt.cols != cand.rows {
        return false;
    }
    let Ok(gt_raw) = extract_raw_matrix_from_bytes(rom, gt) else {
        return false;
    };
    let Ok(cand_raw) = extract_raw_matrix_from_bytes(rom, cand) else {
        return false;
    };
    let cell_eq = (0..gt.rows).all(|r| (0..gt.cols).all(|c| gt_raw[r][c] == cand_raw[c][r]));
    let x_addr = |m: &MapDef| m.x_axis.as_ref().map(|a| a.address).unwrap_or(0);
    let y_addr = |m: &MapDef| m.y_axis.as_ref().map(|a| a.address).unwrap_or(0);
    cell_eq && x_addr(gt) == y_addr(cand) && y_addr(gt) == x_addr(cand)
}

#[test]
fn ci_phase1b_xdf_15dim_differential_gate() {
    let mut rom = vec![0u8; 2048];
    // Non-zero sentinel at 0x00..0x20 to catch any bogus offset-0 reads by virtual axes.
    for (i, b) in rom[0x00..0x20].iter_mut().enumerate() {
        *b = (0xA0 + i) as u8;
    }
    // Firmware provenance token.
    let fw_tok = b"TEST_PHASE1B_BMW_FW01";
    rom[0x100..0x100 + fw_tok.len()].copy_from_slice(fw_tok);

    // Table 1 Z @ 0x200: 3x4 i16 BE column-major (`mmedtypeflags="0x05"`), `X * 0.1`.
    // In column-major storage, index = c * rows + r.
    let z1_vals: [[i16; 4]; 3] = [
        [100, 120, 140, 160],
        [-50, 200, 220, 240],
        [300, 320, 340, 360],
    ];
    for (c, _) in (0..4).enumerate() {
        for (r, row) in z1_vals.iter().enumerate() {
            let off = 0x200 + (c * 3 + r) * 2;
            rom[off..off + 2].copy_from_slice(&row[c].to_be_bytes());
        }
    }
    // Table 1 X axis @ 0x240: 4 u16 LE, non-ascending / repeated raw [500, 1000, 1000, 2000], `X * 2`.
    for (i, raw) in [500u16, 1000, 1000, 2000].iter().enumerate() {
        let off = 0x240 + i * 2;
        rom[off..off + 2].copy_from_slice(&raw.to_le_bytes());
    }
    // Linked Axis Helper @ 0x280: 1x3 u8 `[10, 20, 30]`, `X * 10`.
    rom[0x280..0x283].copy_from_slice(&[10, 20, 30]);

    // Table 2 Z @ 0x300: 2x3 f32 LE row-major (`mmedtypeflags="0x10002"`), `X * 1`.
    let z2_vals: [[f32; 3]; 2] = [[1.5, 2.5, 3.5], [4.5, 5.5, 6.5]];
    for (r, row) in z2_vals.iter().enumerate() {
        for (c, val) in row.iter().enumerate() {
            let off = 0x300 + (r * 3 + c) * 4;
            rom[off..off + 4].copy_from_slice(&val.to_le_bytes());
        }
    }
    // Linked function Y axis @ 0x340: 2 i16 BE `[-50, 100]`, `X * 0.1` -> `[-5.0, 10.0]`.
    for (i, raw) in [-50i16, 100i16].iter().enumerate() {
        let off = 0x340 + i * 2;
        rom[off..off + 2].copy_from_slice(&raw.to_be_bytes());
    }

    // Build XDF bytes with Windows-1252 byte 0xB0 (`°`), BASEOFFSET 0x100, and `_type="1"`.
    let xml_latin1_body = concat!(
        "<XDFFORMAT version=\"1.70\">\n",
        "  <XDFHEADER>\n",
        "    <deftitle>TEST_PHASE1B_BMW_FW01 Temp (\u{00B0}C)</deftitle>\n",
        "    <BASEOFFSET offset=\"0x100\" subtract=\"0\" />\n",
        "  </XDFHEADER>\n",
        "  <XDFFUNCTION uniqueid=\"0xF1\">\n",
        "    <title>Func Y</title>\n",
        "    <XDFAXIS id=\"y\">\n",
        "      <EMBEDDEDDATA mmedaddress=\"0x240\" mmedelementsizebits=\"16\" mmedtypeflags=\"0x01\" mmedcolcount=\"2\" />\n",
        "      <indexcount>2</indexcount>\n",
        "      <decimalpl>1</decimalpl>\n",
        "      <MATH equation=\"X * 0.1\" />\n",
        "    </XDFAXIS>\n",
        "  </XDFFUNCTION>\n",
        "  <XDFTABLE uniqueid=\"0x99\">\n",
        "    <title>Axis Helper</title>\n",
        "    <XDFAXIS id=\"z\">\n",
        "      <EMBEDDEDDATA mmedaddress=\"0x180\" mmedelementsizebits=\"8\" mmedtypeflags=\"0x02\" mmedrowcount=\"1\" mmedcolcount=\"3\" />\n",
        "      <units>\u{00B0}C</units>\n",
        "      <MATH equation=\"X * 10\" />\n",
        "    </XDFAXIS>\n",
        "  </XDFTABLE>\n",
        "  <XDFTABLE uniqueid=\"0x10\">\n",
        "    <title>Main Fuel ColMaj</title>\n",
        "    <XDFAXIS id=\"x\">\n",
        "      <EMBEDDEDDATA mmedaddress=\"0x140\" mmedelementsizebits=\"16\" mmedtypeflags=\"0x02\" mmedcolcount=\"4\" />\n",
        "      <indexcount>4</indexcount>\n",
        "      <embedinfo _type=\"1\" />\n",
        "      <units>RPM</units>\n",
        "      <MATH equation=\"X * 2\" />\n",
        "    </XDFAXIS>\n",
        "    <XDFAXIS id=\"y\">\n",
        "      <indexcount>3</indexcount>\n",
        "      <embedinfo type=\"3\" linkobjid=\"0x99\" />\n",
        "      <MATH equation=\"X\" />\n",
        "    </XDFAXIS>\n",
        "    <XDFAXIS id=\"z\">\n",
        "      <EMBEDDEDDATA mmedaddress=\"0x100\" mmedelementsizebits=\"16\" mmedtypeflags=\"0x05\" mmedrowcount=\"3\" mmedcolcount=\"4\" />\n",
        "      <decimalpl>1</decimalpl>\n",
        "      <MATH equation=\"X * 0.1\" />\n",
        "    </XDFAXIS>\n",
        "  </XDFTABLE>\n",
        "  <XDFTABLE uniqueid=\"0x20\">\n",
        "    <title>Boost Float Virtual Table</title>\n",
        "    <XDFAXIS id=\"x\">\n",
        "      <EMBEDDEDDATA />\n",
        "      <indexcount>3</indexcount>\n",
        "      <MATH equation=\"X\" />\n",
        "    </XDFAXIS>\n",
        "    <XDFAXIS id=\"y\">\n",
        "      <indexcount>2</indexcount>\n",
        "      <embedinfo type=\"2\" linkobjid=\"0xF1\" />\n",
        "      <MATH equation=\"X\" />\n",
        "    </XDFAXIS>\n",
        "    <XDFAXIS id=\"z\">\n",
        "      <EMBEDDEDDATA mmedaddress=\"0x200\" mmedelementsizebits=\"32\" mmedtypeflags=\"0x10002\" mmedrowcount=\"2\" mmedcolcount=\"3\" />\n",
        "      <decimalpl>1</decimalpl>\n",
        "      <MATH equation=\"X\" />\n",
        "    </XDFAXIS>\n",
        "  </XDFTABLE>\n",
        "</XDFFORMAT>\n"
    );
    let xdf_bytes: Vec<u8> = xml_latin1_body
        .chars()
        .map(|ch| {
            assert!((ch as u32) <= 0xFF);
            ch as u8
        })
        .collect();

    let mut xdf_defs = parse_xdf_full_bytes(&xdf_bytes).expect("CP1252 XDF should parse cleanly");
    assert_eq!(xdf_defs.header.title, "TEST_PHASE1B_BMW_FW01 Temp (°C)");
    hydrate_definitions_axes_from_rom(&mut xdf_defs, &rom);
    let xdf_ws = Definitions {
        maps: definitions_to_workspace_maps(&xdf_defs),
        ..Default::default()
    };

    // Independent ground-truth Definitions (2 multi-cell tables; helper 0x280 has 3 cells and is also in both).
    let gt_defs = Definitions {
        maps: vec![
            MapDef {
                id: "gt-helper".to_string(),
                name: "Axis Helper".to_string(),
                category: "Test".to_string(),
                address: 0x280,
                rows: 1,
                cols: 3,
                dtype: DType::U8,
                endian: Endian::Little,
                column_major: false,
                scaling: Scaling {
                    equation: "X * 10".to_string(),
                    unit: "°C".to_string(),
                    decimals: 0,
                },
                ..Default::default()
            },
            MapDef {
                id: "gt-main".to_string(),
                name: "Main Fuel ColMaj".to_string(),
                category: "Fuel".to_string(),
                address: 0x200,
                rows: 3,
                cols: 4,
                dtype: DType::I16,
                endian: Endian::Big,
                column_major: true,
                scaling: Scaling {
                    equation: "X * 0.1".to_string(),
                    unit: String::new(),
                    decimals: 1,
                },
                x_axis: Some(AxisDef {
                    address: 0x240,
                    length: 4,
                    dtype: DType::U16,
                    endian: Endian::Little,
                    scaling: Scaling {
                        equation: "X * 2".to_string(),
                        unit: "RPM".to_string(),
                        decimals: 0,
                    },
                    values: vec![1000.0, 2000.0, 2000.0, 4000.0],
                    raw_values: vec![500.0, 1000.0, 1000.0, 2000.0],
                    source: AxisSource::InternalPure,
                    provenance: AxisProvenance::RomBacked,
                    ..Default::default()
                }),
                y_axis: Some(AxisDef {
                    address: 0x280,
                    length: 3,
                    dtype: DType::U8,
                    endian: Endian::Little,
                    scaling: Scaling {
                        equation: "X * 10".to_string(),
                        unit: "°C".to_string(),
                        decimals: 0,
                    },
                    values: vec![100.0, 200.0, 300.0],
                    raw_values: vec![10.0, 20.0, 30.0],
                    source: AxisSource::LinkedTable,
                    provenance: AxisProvenance::RomBacked,
                    ..Default::default()
                }),
                ..Default::default()
            },
            MapDef {
                id: "gt-float".to_string(),
                name: "Boost Float Virtual Table".to_string(),
                category: "Boost".to_string(),
                address: 0x300,
                rows: 2,
                cols: 3,
                dtype: DType::F32,
                endian: Endian::Little,
                column_major: false,
                scaling: Scaling {
                    equation: "X".to_string(),
                    unit: String::new(),
                    decimals: 1,
                },
                x_axis: None,
                y_axis: Some(AxisDef {
                    address: 0x340,
                    length: 2,
                    dtype: DType::I16,
                    endian: Endian::Big,
                    scaling: Scaling {
                        equation: "X * 0.1".to_string(),
                        unit: String::new(),
                        decimals: 1,
                    },
                    values: vec![-5.0, 10.0],
                    raw_values: vec![-50.0, 100.0],
                    source: AxisSource::LinkedFunction,
                    provenance: AxisProvenance::RomBacked,
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let prov = verify_pair_provenance(
        "PHASE1B_SYNTH",
        "SYNTH_BMW",
        &rom,
        "XDF",
        &xdf_bytes,
        &xdf_ws,
        &["TEST_PHASE1B_BMW_FW01"],
    );
    assert_eq!(prov.verdict, PairVerdict::ConfirmedMatch);

    let metrics = evaluate_defs_against_defs(&rom, &gt_defs, &xdf_ws);
    let thresholds = RegressionThresholds {
        min_matched_exact_z: 2,
        min_z_addr: 2,
        min_x_addr: 2,
        min_y_addr: 2,
        min_dims: 2,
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
        max_swapped_dims: 0,
    };
    metrics.assert_confirmed_regression_gate(&prov, &thresholds);

    // Explicitly verify Phase 1B AxisProvenance & interpolation guard contracts.
    let t_main = xdf_ws.maps.iter().find(|m| m.address == 0x200).unwrap();
    let x_main = t_main.x_axis.as_ref().unwrap();
    assert_eq!(x_main.effective_provenance(), AxisProvenance::RomBacked);
    assert_eq!(x_main.raw_values, vec![500.0, 1000.0, 1000.0, 2000.0]);
    assert_eq!(x_main.values, vec![1000.0, 2000.0, 2000.0, 4000.0]);
    assert!(x_main.strict_ascending_values().is_none());
    let y_main = t_main.y_axis.as_ref().unwrap();
    assert_eq!(y_main.effective_provenance(), AxisProvenance::RomBacked);
    assert_eq!(y_main.strict_ascending_values(), Some(&[100.0, 200.0, 300.0][..]));

    let t_float = xdf_ws.maps.iter().find(|m| m.address == 0x300).unwrap();
    let x_virt = t_float.x_axis.as_ref().unwrap();
    assert_eq!(x_virt.effective_provenance(), AxisProvenance::Virtual);
    assert!(x_virt.values.is_empty());
    assert!(x_virt.raw_values.is_empty());
}

#[test]
fn ci_phase1b_logical_vs_storage_orientation_reporting() {
    let mut rom = vec![0u8; 512];
    for r in 0..4usize {
        for c in 0..6usize {
            let v = (r * 100 + c) as u16;
            let off = 0x40 + (r * 6 + c) * 2;
            rom[off..off + 2].copy_from_slice(&v.to_le_bytes());
        }
    }
    let ax_x = AxisDef {
        address: 0x100,
        length: 6,
        dtype: DType::U16,
        endian: Endian::Little,
        scaling: Scaling {
            equation: "X".to_string(),
            unit: "RPM".to_string(),
            decimals: 0,
        },
        source: AxisSource::InternalPure,
        provenance: AxisProvenance::RomBacked,
        ..Default::default()
    };
    let ax_y = AxisDef {
        address: 0x140,
        length: 4,
        dtype: DType::U16,
        endian: Endian::Little,
        scaling: Scaling {
            equation: "X".to_string(),
            unit: "Load".to_string(),
            decimals: 0,
        },
        source: AxisSource::InternalPure,
        provenance: AxisProvenance::RomBacked,
        ..Default::default()
    };

    let row_major_map = MapDef {
        id: "rm".to_string(),
        name: "AsymRowMajor".to_string(),
        category: "Fuel".to_string(),
        address: 0x40,
        rows: 4,
        cols: 6,
        dtype: DType::U16,
        endian: Endian::Little,
        column_major: false,
        scaling: Scaling {
            equation: "X".to_string(),
            unit: String::new(),
            decimals: 0,
        },
        x_axis: Some(ax_x.clone()),
        y_axis: Some(ax_y.clone()),
        ..Default::default()
    };

    let transposed_col_major_map = MapDef {
        id: "cm".to_string(),
        name: "AsymColMajor".to_string(),
        category: "Fuel".to_string(),
        address: 0x40,
        rows: 6,
        cols: 4,
        dtype: DType::U16,
        endian: Endian::Little,
        column_major: true,
        scaling: Scaling {
            equation: "X".to_string(),
            unit: String::new(),
            decimals: 0,
        },
        x_axis: Some(AxisDef {
            address: 0x140,
            length: 4,
            ..ax_y
        }),
        y_axis: Some(AxisDef {
            address: 0x100,
            length: 6,
            ..ax_x
        }),
        ..Default::default()
    };

    let gt = Definitions {
        maps: vec![row_major_map.clone()],
        ..Default::default()
    };
    let cand = Definitions {
        maps: vec![transposed_col_major_map.clone()],
        ..Default::default()
    };

    let metrics = evaluate_defs_against_defs(&rom, &gt, &cand);
    assert_eq!(metrics.matched_exact_z, 1);
    assert_eq!(metrics.swapped_dims, 1);
    assert_eq!(metrics.eq_col_major, 0);
    assert_eq!(metrics.eq_x_addr, 0);
    assert_eq!(metrics.eq_y_addr, 0);
    assert!(is_logical_transpose_equivalent(
        &rom,
        &row_major_map,
        &transposed_col_major_map
    ));
}

#[test]
#[ignore = "requires local ECU_MASTER_DB corpus"]
fn local_corpus_phase1b_cases_a_through_g() {
    let db = std::env::var("ECU_MASTER_DB").unwrap_or_default();
    let db = db.trim().to_string();
    assert!(
        !db.is_empty() && std::path::Path::new(&db).exists(),
        "local ECU corpus not found (set ECU_MASTER_DB)"
    );

    // --- CASE A: X5 ME7.2 DAMOS vs OLS logical orientation vs storage order ---
    {
        let ols_b = std::fs::read(format!("{db}/02_CARS/BMW/BOSCH_ME72_V8_M62TU_X5_E39/X5dam.ols")).unwrap();
        let x5_ols = parse_ols(&ols_b).unwrap();
        let rom = &x5_ols.versions[0].rom_data;
        let ols_defs = ols_to_defs(&x5_ols, Some(rom.len()));
        let dam_b = std::fs::read(format!("{db}/02_CARS/BMW/BOSCH_ME72_V8_M62TU_X5_E39/e18_000.dam")).unwrap();
        let dam_s: String = dam_b.iter().map(|&c| c as char).collect();
        let dam_doc = parse_damos(&dam_s).unwrap();
        let mut dam_defs = dam_doc.to_definitions_with_endian(None, Some(Endian::Little));
        for m in &mut dam_defs.maps {
            if m.address >= 0x800000 { m.address -= 0x800000; }
            if let Some(ax) = &mut m.x_axis { if ax.address >= 0x800000 { ax.address -= 0x800000; } }
            if let Some(ax) = &mut m.y_axis { if ax.address >= 0x800000 { ax.address -= 0x800000; } }
        }
        let mut exact = 0usize;
        let mut asym_transposed = 0usize;
        let mut sym_transposed = 0usize;
        let mut other_diff = 0usize;
        for dm in &dam_defs.maps {
            if dm.rows * dm.cols < 4 { continue; }
            let Some(om) = ols_defs.maps.iter().find(|o| o.address == dm.address) else { continue; };
            let dr = extract_raw_matrix_from_bytes(rom, dm).unwrap_or_default();
            let or = extract_raw_matrix_from_bytes(rom, om).unwrap_or_default();
            if dr == or {
                exact += 1;
            } else if is_logical_transpose_equivalent(rom, dm, om) {
                if dm.rows == dm.cols { sym_transposed += 1; } else { asym_transposed += 1; }
            } else {
                other_diff += 1;
            }
        }
        println!(
            "CASE A X5 ME7.2: exact={exact}, asym_transposed_equiv={asym_transposed}, sym_transposed_equiv={sym_transposed}, other_diff={other_diff}"
        );
        assert!(exact >= 360);
        assert!(asym_transposed >= 80);
        assert!(sym_transposed >= 60);
        assert_eq!(other_diff, 0, "expected zero physical ROM byte differences");
    }

    // --- CASE B: 4ZB1379 A2L vs DAMOS on 512K ROM (`SRC_ADDR_X` + `NO_AXIS_PTS_X` inline header) ---
    {
        let ols = parse_ols(&std::fs::read(format!("{db}/02_CARS/BMW/EDC16_320D_330XD/BMW-330D-0 090799 14-0281010314-788016-DAMOS.OLS")).unwrap()).unwrap();
        let rom = &ols.versions[0].rom_data;
        let words: Vec<u16> = rom[0x71818..0x7182C]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| u16::from_le_bytes(pair))
            .collect();
        println!("CASE B 4ZB1379 MSA15_KL118 words @0x71818 = {words:?}");
        assert_eq!(words, vec![55962, 4, 0, 102, 921, 1023, 125, 375, 2375, 2625]);
    }

    // --- CASE C: BMW MG1 R1C9J8B3B KP vs OLS + XDF + A2L ---
    {
        let r1_ols_b = std::fs::read(format!("{db}/02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/R1C9J8B3B_MultiMap_full_stock_data_Winols_project_CCv6.9_ver1.1.ols")).unwrap();
        let r1_ols = parse_ols(&r1_ols_b).unwrap();
        let rom = &r1_ols.versions[0].rom_data;
        let ols_defs = ols_to_defs(&r1_ols, Some(rom.len()));
        let kp_defs = kp_to_definitions(&std::fs::read(format!("{db}/02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/R1C9J8B3B_MultiMap_full.ols_CCv6.9_ver1.1.kp")).unwrap()).unwrap();
        let eval_c = evaluate_defs_against_defs(rom, &kp_defs, &ols_defs);
        println!(
            "CASE C R1C9J8B3B KP(gt={}) vs OLS(cand={}): exact={} rawZ={} cm={}",
            eval_c.gt_total_nonflat, eval_c.candidate_total, eval_c.matched_exact_z, eval_c.eq_raw_z_all, eval_c.eq_col_major
        );
        assert_eq!(eval_c.matched_exact_z, 18);

        let cc_xdf = parse_xdf_full_bytes(&std::fs::read(format!("{db}/02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/R1C9J8B3B_MultiMap_full_CCv6.9_ver1.1.xdf")).unwrap())
            .expect("CCv6.9 XDF with duplicate attributes must parse cleanly");
        assert!(cc_xdf.maps.len() >= 120);
        assert!(cc_xdf.constants.len() >= 35);

        let full_xdf = parse_xdf_full_bytes(&std::fs::read(format!("{db}/02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/R1C9J8B3B_3076-080_017_003_v7.3.xdf")).unwrap()).unwrap();
        let full_rom = std::fs::read(format!("{db}/02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/R1C9J8B3B_original.bin")).unwrap();
        let mut xdf_ws = definitions_to_workspace_maps(&full_xdf);
        hydrate_maps_axes_from_rom(&mut xdf_ws, &full_rom);
        let a2l_doc = parse_a2l(&String::from_utf8_lossy(&std::fs::read(format!("{db}/02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/R1C9J8B3B_3076-080_017_003_v7.3.a2l")).unwrap())).unwrap();
        let mut a2l_defs = a2l_to_definitions(&a2l_doc, None);
        for m in &mut a2l_defs.maps {
            if m.address >= 0x9000000 { m.address -= 0x9000000; }
            if let Some(ax) = &mut m.x_axis { if ax.address >= 0x9000000 { ax.address -= 0x9000000; } }
            if let Some(ax) = &mut m.y_axis { if ax.address >= 0x9000000 { ax.address -= 0x9000000; } }
        }
        let xdf_as_defs = Definitions { maps: xdf_ws, ..Default::default() };
        let m_cx = evaluate_defs_against_defs(&full_rom, &a2l_defs, &xdf_as_defs);
        println!(
            "CASE C R1C9J8B3B A2L(gt={}) vs XDF(cand={}): exact={} dims={} cm={} rawZ={} eng={}",
            m_cx.gt_total_nonflat, m_cx.candidate_total, m_cx.matched_exact_z, m_cx.eq_dims, m_cx.eq_col_major, m_cx.eq_raw_z_all, m_cx.eq_conv_and_eng
        );
        assert!(m_cx.matched_exact_z >= 150);
        assert_eq!(m_cx.eq_raw_z_all, m_cx.matched_exact_z);
        assert!(m_cx.eq_dims >= m_cx.matched_exact_z);
        assert!(m_cx.eq_col_major >= m_cx.matched_exact_z);
    }

    // --- CASE D: BMW B58 MG1CS201 N5B (Metric vs Imperial units) & P7B A2L vs XDF ---
    {
        let rom_n5b = std::fs::read(format!("{db}/02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/00005D55503C05_b58o1_original.bin")).unwrap();
        let a2l_n5b_b = std::fs::read(format!("{db}/02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/R4C9L8N5B_5d55-080_060_005_v7.2.3.a2l")).unwrap();
        let a2l_n5b_s: String = a2l_n5b_b.iter().map(|&c| c as char).collect();
        let a2l_n5b = a2l_to_definitions(&parse_a2l(&a2l_n5b_s).unwrap(), Some(rom_n5b.len()));
        let prov_a2l = verify_pair_provenance("N5B", "MG1CS201", &rom_n5b, "A2L", &a2l_n5b_b, &a2l_n5b, &["R4C9L8N5B"]);
        assert_eq!(prov_a2l.verdict, PairVerdict::ConfirmedMatch);

        let xdf_metric_b = std::fs::read(format!("{db}/02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/R4C9L8N5B_5d55-080_060_005_v7.3.3.MetricUnits.xdf")).unwrap();
        let mut xdf_metric = parse_xdf_full_bytes(&xdf_metric_b).unwrap();
        hydrate_definitions_axes_from_rom(&mut xdf_metric, &rom_n5b);
        let ws_metric = Definitions { maps: definitions_to_workspace_maps(&xdf_metric), ..Default::default() };
        let prov_metric = verify_pair_provenance("N5B", "MG1CS201", &rom_n5b, "XDF", &xdf_metric_b, &ws_metric, &["R4C9L8N5B"]);
        assert_eq!(prov_metric.verdict, PairVerdict::ConfirmedMatch);

        let m_metric = evaluate_defs_against_defs(&rom_n5b, &a2l_n5b, &ws_metric);
        println!(
            "CASE D N5B MetricUnits: exact={} dims={} cm={} rawZ={} eng={} tiers=({},{},{},{})",
            m_metric.matched_exact_z, m_metric.eq_dims, m_metric.eq_col_major, m_metric.eq_raw_z_all, m_metric.eq_conv_and_eng,
            m_metric.tier_structural, m_metric.tier_raw_byte, m_metric.tier_decoded_val, m_metric.tier_eng_unit
        );
        assert_eq!(m_metric.matched_exact_z, 176);
        assert_eq!(m_metric.eq_dims, 176);
        assert_eq!(m_metric.eq_col_major, 176);
        assert_eq!(m_metric.eq_raw_z_all, 176);
        assert!(m_metric.eq_conv_and_eng >= 166);

        let rom_p7b = std::fs::read(format!("{db}/02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/00005D55504807_b58o1_original.bin")).unwrap();
        let a2l_p7b_b = std::fs::read(format!("{db}/02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/R4C9L8P7B_5d55-080_072_007_v7.3.a2l")).unwrap();
        let a2l_p7b_s: String = a2l_p7b_b.iter().map(|&c| c as char).collect();
        let a2l_p7b = a2l_to_definitions(&parse_a2l(&a2l_p7b_s).unwrap(), Some(rom_p7b.len()));
        let xdf_p7b_b = std::fs::read(format!("{db}/02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/R4C9L8P7B_5d55-080_072_007_v7.3.xdf")).unwrap();
        let mut xdf_p7b = parse_xdf_full_bytes(&xdf_p7b_b).unwrap();
        hydrate_definitions_axes_from_rom(&mut xdf_p7b, &rom_p7b);
        let ws_p7b = Definitions { maps: definitions_to_workspace_maps(&xdf_p7b), ..Default::default() };
        let m_p7b = evaluate_defs_against_defs(&rom_p7b, &a2l_p7b, &ws_p7b);
        println!(
            "CASE D P7B: exact={} dims={} cm={} rawZ={} eng={}",
            m_p7b.matched_exact_z, m_p7b.eq_dims, m_p7b.eq_col_major, m_p7b.eq_raw_z_all, m_p7b.eq_conv_and_eng
        );
        assert_eq!(m_p7b.matched_exact_z, 186);
        assert_eq!(m_p7b.eq_dims, 186);
        assert_eq!(m_p7b.eq_col_major, 186);
        assert_eq!(m_p7b.eq_raw_z_all, 186);
    }

    // --- CASE E: BMW S58 G80 M3 A2L vs XDF (`COLUMN_DIR`) ---
    {
        let rom = std::fs::read(format!("{db}/02_CARS/BMW/S58_M3_M4_G80_G82_A2L_XDF/00005C64144606_original.bin")).unwrap();
        let a2l_b = std::fs::read(format!("{db}/02_CARS/BMW/S58_M3_M4_G80_G82_A2L_XDF/F4C9L8E6B_5c64-020_070_006_v7.3.a2l")).unwrap();
        let a2l_s: String = a2l_b.iter().map(|&c| c as char).collect();
        let a2l_defs = a2l_to_definitions(&parse_a2l(&a2l_s).unwrap(), Some(rom.len()));
        let xdf_b = std::fs::read(format!("{db}/02_CARS/BMW/S58_M3_M4_G80_G82_A2L_XDF/F4C9L8E6B_5c64-020_070_006_v7.3.xdf")).unwrap();
        let mut xdf_defs = parse_xdf_full_bytes(&xdf_b).unwrap();
        hydrate_definitions_axes_from_rom(&mut xdf_defs, &rom);
        let xdf_ws = Definitions { maps: definitions_to_workspace_maps(&xdf_defs), ..Default::default() };
        let m_e = evaluate_defs_against_defs(&rom, &a2l_defs, &xdf_ws);
        println!(
            "CASE E S58 A2L vs XDF: exact={} dims={} cm={} rawZ={} eng={}",
            m_e.matched_exact_z, m_e.eq_dims, m_e.eq_col_major, m_e.eq_raw_z_all, m_e.eq_conv_and_eng
        );
        assert_eq!(m_e.matched_exact_z, 188);
        assert_eq!(m_e.eq_dims, 188);
        assert_eq!(m_e.eq_col_major, 188);
        assert_eq!(m_e.eq_raw_z_all, 188);
    }

    // --- CASE F: VW Passat EDC16U34 KP vs OLS external/0x0 X axes ---
    {
        let pas_ols = parse_ols(&std::fs::read(format!("{db}/02_CARS/VAG_AUDI_VOLKSWAGEN/PASSAT_1_9TDI_EDC16U34_WINOLS/VW PASSAT 1.9 PD EDC16U34.ols")).unwrap()).unwrap();
        let kp_defs = kp_to_definitions(&std::fs::read(format!("{db}/02_CARS/VAG_AUDI_VOLKSWAGEN/PASSAT_1_9TDI_EDC16U34_WINOLS/PassatMaps.kp")).unwrap()).unwrap();
        let mut eng_vw_count = 0usize;
        let mut ols_no_pts_count = 0usize;
        for km in &kp_defs.maps {
            if let Some(om) = pas_ols.maps.iter().find(|o| o.address as usize == km.address) {
                if om.name.contains("Eng_") && om.name.contains("_VW") {
                    eng_vw_count += 1;
                    let kp_x_addr = km.x_axis.as_ref().map(|a| a.address).unwrap_or(0);
                    assert_eq!(kp_x_addr, 0);
                    if !om.x_axis.has_pts_address {
                        ols_no_pts_count += 1;
                    }
                }
            }
        }
        println!("CASE F VW Passat EDC16U34: eng_vw_count={eng_vw_count}, ols_no_pts_count={ols_no_pts_count}");
        assert_eq!(eng_vw_count, 6);
        assert_eq!(ols_no_pts_count, 4);
    }

    // --- CASE G: Suzuki RH850 32990-48L20-EU XDF Axis Hydration & Provenance ---
    {
        let rom = std::fs::read(format!("{db}/01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.bin")).unwrap();
        let xdf_b = std::fs::read(format!("{db}/01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.xdf")).unwrap();
        let mut xdf_defs = parse_xdf_full_bytes(&xdf_b).unwrap();
        hydrate_definitions_axes_from_rom(&mut xdf_defs, &rom);

        let mut rom_backed_empty_x = 0usize;
        let mut rom_backed_empty_y = 0usize;
        for m in &xdf_defs.maps {
            if let Some(ref x) = m.x_axis {
                if x.effective_provenance() == AxisProvenance::RomBacked && x.values.is_empty() {
                    rom_backed_empty_x += 1;
                }
            }
            if let Some(ref y) = m.y_axis {
                if y.address == 0 && y.length <= 1 {
                    assert_ne!(y.effective_provenance(), AxisProvenance::RomBacked);
                }
                if y.effective_provenance() == AxisProvenance::RomBacked && y.values.is_empty() {
                    rom_backed_empty_y += 1;
                }
            }
        }
        let main_tp_rpm = xdf_defs
            .maps
            .iter()
            .find(|m| {
                m.address == 0x159498
                    && m.x_axis.as_ref().is_some_and(|x| x.address == 0x156ADC)
            })
            .expect("Fuel :: TP x RPM (data @0x159498, X @0x156ADC) must exist");
        let main_x = main_tp_rpm.x_axis.as_ref().unwrap();
        assert_eq!(main_x.effective_provenance(), AxisProvenance::RomBacked);
        assert_eq!(main_x.values.len(), 26);
        assert_eq!(main_x.raw_values.len(), 26);
        println!(
            "CASE G Suzuki 48L20 ({} maps): rom_backed_empty=(x:{rom_backed_empty_x}, y:{rom_backed_empty_y}), main_0x156ADC_x_len={}",
            xdf_defs.maps.len(),
            main_x.values.len()
        );
        assert_eq!(rom_backed_empty_x, 0);
        assert_eq!(rom_backed_empty_y, 0);
    }
}

#[test]
fn ci_diff_bench_never_reads_offset_zero_for_zero_address_axes() {
    use common::diff_bench::{decode_axis_eng_values, decode_axis_raw_values};

    let mut rom = vec![0x55u8; 256];
    rom[0x00..0x08].copy_from_slice(&[0xDE, 0xAD, 0xBE, 0xEF, 0x01, 0x02, 0x03, 0x04]);
    rom[0x40..0x44].copy_from_slice(&[10, 20, 30, 40]);

    for (source, provenance) in [
        (AxisSource::InternalPure, AxisProvenance::RomBacked),
        (AxisSource::External, AxisProvenance::Inferred),
        (AxisSource::External, AxisProvenance::Virtual),
        (AxisSource::External, AxisProvenance::Fixed),
        (AxisSource::External, AxisProvenance::Missing),
    ] {
        let ax = AxisDef {
            address: 0,
            length: 4,
            dtype: DType::U8,
            endian: Endian::Little,
            source,
            provenance,
            scaling: Scaling::raw(DType::U8),
            ..Default::default()
        };
        assert!(decode_axis_raw_values(&rom, &ax).is_empty());
        assert!(decode_axis_eng_values(&rom, &ax).is_empty());
    }

    let valid_inferred = AxisDef {
        address: 0x40,
        length: 4,
        dtype: DType::U8,
        endian: Endian::Little,
        source: AxisSource::External,
        provenance: AxisProvenance::Inferred,
        scaling: Scaling::raw(DType::U8),
        ..Default::default()
    };
    assert_eq!(
        decode_axis_raw_values(&rom, &valid_inferred),
        vec![10.0, 20.0, 30.0, 40.0]
    );
}
