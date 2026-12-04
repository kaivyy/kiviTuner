use kivi_core::types::{DType, Endian};
use kivi_defs::model::{AxisDef, AxisProvenance, AxisSource, MapDef, Scaling};
use kivituner::commands::{
    export_xdf_xml_inner, extract_map_matrix_inner, extract_map_matrix_with_status_inner,
    extract_map_raw_matrix_inner, interpolate_map_at_index_inner, interpolate_map_at_inner,
    load_bin_data_inner, patch_map_axis_and_resample_inner, patch_map_cells_inner,
    patch_map_raw_cells_inner, redo_rom_edit_inner, revert_map_cells_to_original_inner,
    save_bin_data_inner, undo_rom_edit_inner, AppState, CellWriteInput, MAX_REVERT_CELLS,
};

#[test]
fn tauri_asymmetric_3x4_and_3x5_row_and_col_major_edit_undo_redo_parity() {
    let mut rom = vec![0u8; 512];
    let vals_3x4: [[u8; 4]; 3] = [[1, 2, 3, 4], [5, 6, 7, 8], [9, 10, 11, 12]];
    let vals_3x5: [[u8; 5]; 3] = [
        [10, 20, 30, 40, 50],
        [60, 70, 80, 90, 100],
        [110, 120, 130, 140, 150],
    ];

    for r in 0..3 {
        for c in 0..4 {
            rom[0x20 + r * 4 + c] = vals_3x4[r][c];
            rom[0x40 + c * 3 + r] = vals_3x4[r][c];
        }
        for c in 0..5 {
            rom[0x80 + c * 3 + r] = vals_3x5[r][c];
        }
    }

    let rm_3x4 = MapDef {
        id: "rm_3x4".into(),
        name: "RowMajor 3x4".into(),
        address: 0x20,
        rows: 3,
        cols: 4,
        dtype: DType::U8,
        endian: Endian::Little,
        column_major: false,
        scaling: Scaling {
            equation: "X * 2".into(),
            unit: "deg".into(),
            decimals: 1,
        },
        ..Default::default()
    };
    let cm_3x4 = MapDef {
        id: "cm_3x4".into(),
        name: "ColMajor 3x4".into(),
        address: 0x40,
        rows: 3,
        cols: 4,
        column_major: true,
        ..rm_3x4.clone()
    };
    let cm_3x5 = MapDef {
        id: "cm_3x5".into(),
        name: "ColMajor 3x5".into(),
        address: 0x80,
        rows: 3,
        cols: 5,
        dtype: DType::U8,
        endian: Endian::Little,
        column_major: true,
        scaling: Scaling::raw(DType::U8),
        ..Default::default()
    };

    let state = AppState::default();
    load_bin_data_inner(&rom, &state).expect("load rom");

    assert_eq!(
        extract_map_raw_matrix_inner(&rm_3x4, &state).unwrap(),
        vec![
            vec![1.0, 2.0, 3.0, 4.0],
            vec![5.0, 6.0, 7.0, 8.0],
            vec![9.0, 10.0, 11.0, 12.0],
        ]
    );
    assert_eq!(
        extract_map_matrix_inner(&cm_3x4, &state).unwrap(),
        vec![
            vec![2.0, 4.0, 6.0, 8.0],
            vec![10.0, 12.0, 14.0, 16.0],
            vec![18.0, 20.0, 22.0, 24.0],
        ]
    );
    assert_eq!(
        extract_map_raw_matrix_inner(&cm_3x5, &state).unwrap(),
        vec![
            vec![10.0, 20.0, 30.0, 40.0, 50.0],
            vec![60.0, 70.0, 80.0, 90.0, 100.0],
            vec![110.0, 120.0, 130.0, 140.0, 150.0],
        ]
    );

    // Patch logical cell (row=2, col=3) -> physical offset 0x40 + (3*3 + 2) = 0x4B in col-major 3x4
    patch_map_cells_inner(
        &cm_3x4,
        &[CellWriteInput {
            row: 2,
            col: 3,
            value: 100.0,
        }],
        Some("Edit (2,3)"),
        &state,
    )
    .expect("patch col-major (2,3)");
    let updated_cm = extract_map_matrix_inner(&cm_3x4, &state).unwrap();
    assert_eq!(updated_cm[2][3], 100.0);
    assert_eq!(updated_cm[2][2], 22.0);
    assert_eq!(save_bin_data_inner(&state).unwrap()[0x40 + 11], 50);

    // Raw cell patch on 3x5 col-major (row=1, col=4) -> 0x80 + (4*3 + 1) = 0x8D
    patch_map_raw_cells_inner(
        &cm_3x5,
        &[CellWriteInput {
            row: 1,
            col: 4,
            value: 222.0,
        }],
        Some("Raw edit 3x5"),
        &state,
    )
    .expect("patch 3x5 raw");
    assert_eq!(
        extract_map_raw_matrix_inner(&cm_3x5, &state).unwrap()[1][4],
        222.0
    );

    // Undo and redo synchronize state consistently.
    assert!(undo_rom_edit_inner(&state).unwrap().applied);
    assert_eq!(
        extract_map_raw_matrix_inner(&cm_3x5, &state).unwrap()[1][4],
        100.0
    );
    assert!(redo_rom_edit_inner(&state).unwrap().applied);
    assert_eq!(
        extract_map_raw_matrix_inner(&cm_3x5, &state).unwrap()[1][4],
        222.0
    );
}

#[test]
fn tauri_rejects_non_rom_editable_axis_mutations_and_conversion_error_interpolation() {
    let mut rom = vec![0xAAu8; 256];
    rom[0x00..0x04].copy_from_slice(&[0xDE, 0xAD, 0xBE, 0xEF]);
    rom[0x40..0x44].copy_from_slice(&[10, 20, 30, 40]);
    rom[0x50..0x52].copy_from_slice(&[0, 10]); // triggers div-by-zero on 100/X
    rom[0x60..0x64].copy_from_slice(&[1, 2, 3, 4]);

    let state = AppState::default();
    load_bin_data_inner(&rom, &state).expect("load rom");

    let mk_map = |id: &str, x_axis: AxisDef| MapDef {
        id: id.into(),
        name: format!("Map {id}"),
        address: 0x60,
        rows: 2,
        cols: 2,
        dtype: DType::U8,
        endian: Endian::Little,
        scaling: Scaling::raw(DType::U8),
        x_axis: Some(x_axis),
        y_axis: Some(AxisDef {
            address: 0x40,
            length: 2,
            dtype: DType::U8,
            endian: Endian::Little,
            source: AxisSource::InternalPure,
            provenance: AxisProvenance::RomBacked,
            values: vec![10.0, 20.0],
            scaling: Scaling::raw(DType::U8),
            ..Default::default()
        }),
        ..Default::default()
    };

    for (label, prov, addr, conv_err) in [
        ("fixed", AxisProvenance::Fixed, 0, None),
        ("virtual", AxisProvenance::Virtual, 0, None),
        ("inferred", AxisProvenance::Inferred, 0x40, None),
        ("missing", AxisProvenance::Missing, 0, None),
        ("unsupported", AxisProvenance::Unsupported, 0x40, None),
        (
            "conv_err",
            AxisProvenance::RomBacked,
            0x50,
            Some("Division by zero".to_string()),
        ),
    ] {
        let map = mk_map(
            label,
            AxisDef {
                address: addr,
                length: 2,
                dtype: DType::U8,
                endian: Endian::Little,
                source: if addr > 0 {
                    AxisSource::InternalPure
                } else {
                    AxisSource::External
                },
                provenance: prov,
                conversion_error: conv_err,
                scaling: Scaling::raw(DType::U8),
                ..Default::default()
            },
        );
        let err = patch_map_axis_and_resample_inner(&map, "x", &[100.0, 200.0], false, None, &state)
            .expect_err("non-editable provenance must fail axis write");
        assert!(!err.is_empty());
    }
    assert_eq!(save_bin_data_inner(&state).unwrap()[0x40..0x44], [10, 20, 30, 40]);
    assert_eq!(save_bin_data_inner(&state).unwrap()[0x00..0x04], [0xDE, 0xAD, 0xBE, 0xEF]);

    // Map with failing X scaling conversion (100 / X over [0, 10]) rejects interpolation explicitly.
    let err_interp_map = mk_map(
        "err_interp",
        AxisDef {
            address: 0x50,
            length: 2,
            dtype: DType::U8,
            endian: Endian::Little,
            source: AxisSource::InternalPure,
            provenance: AxisProvenance::RomBacked,
            scaling: Scaling {
                equation: "100 / X".into(),
                unit: "%".into(),
                decimals: 1,
            },
            ..Default::default()
        },
    );
    *state.maps.lock().unwrap() = vec![err_interp_map];
    let interp_err = interpolate_map_at_inner("err_interp", 5.0, 15.0, &state)
        .expect_err("axis conversion error must disable interpolation");
    assert!(interp_err.contains("Interpolation disabled"));

    // Dangerous address=0 + InternalPure + RomBacked MUST NOT edit or touch offset 0x00.
    let danger_zero_map = mk_map(
        "danger_zero",
        AxisDef {
            address: 0,
            length: 2,
            dtype: DType::U8,
            endian: Endian::Little,
            source: AxisSource::InternalPure,
            provenance: AxisProvenance::RomBacked,
            scaling: Scaling::raw(DType::U8),
            ..Default::default()
        },
    );
    let zero_err = patch_map_axis_and_resample_inner(
        &danger_zero_map,
        "x",
        &[100.0, 200.0],
        false,
        None,
        &state,
    )
    .expect_err("address=0 InternalPure+RomBacked must be rejected");
    assert!(zero_err.contains("0x00"));
    assert_eq!(
        save_bin_data_inner(&state).unwrap()[0x00..0x04],
        [0xDE, 0xAD, 0xBE, 0xEF]
    );

    // Hydrated out-of-bounds ROM-backed axis is rejected prior to ROM write via is_rom_editable().
    let mut oob_hydrated = mk_map(
        "oob_hydrated",
        AxisDef {
            address: 254,
            length: 4,
            dtype: DType::U8,
            endian: Endian::Little,
            source: AxisSource::InternalPure,
            provenance: AxisProvenance::RomBacked,
            scaling: Scaling::raw(DType::U8),
            ..Default::default()
        },
    );
    kivi_defs::xdf::hydrate_maps_axes_from_rom(std::slice::from_mut(&mut oob_hydrated), &rom);
    assert!(!oob_hydrated.x_axis.as_ref().unwrap().is_rom_editable());
    let oob_err = patch_map_axis_and_resample_inner(
        &oob_hydrated,
        "x",
        &[10.0, 20.0, 30.0, 40.0],
        false,
        None,
        &state,
    )
    .expect_err("hydrated OOB axis must be rejected before ROM write");
    assert!(oob_err.contains("exceeds ROM bounds"));
}

#[test]
fn tauri_extract_map_matrix_with_status_preserves_raw_and_marks_failed_cells() {
    let mut rom = vec![0u8; 64];
    rom[0x10..0x13].copy_from_slice(&[10, 5, 25]);
    let state = AppState::default();
    load_bin_data_inner(&rom, &state).expect("load rom");

    // Partial conversion failure on nonzero raw byte (5): 100 / (X - 5) fails at (0, 1).
    let partial_map = MapDef {
        id: "partial_div".into(),
        name: "Partial Div".into(),
        address: 0x10,
        rows: 1,
        cols: 3,
        dtype: DType::U8,
        endian: Endian::Little,
        scaling: Scaling {
            equation: "100 / (X - 5)".into(),
            unit: "%".into(),
            decimals: 1,
        },
        ..Default::default()
    };
    let status = extract_map_matrix_with_status_inner(&partial_map, &state)
        .expect("structured extraction must succeed even when scaling fails");
    assert_eq!(status.raw_matrix, vec![vec![10.0, 5.0, 25.0]]);
    assert_eq!(
        status.engineering_matrix,
        vec![vec![Some(20.0), None, Some(5.0)]]
    );
    assert_eq!(status.failed_cells, vec![(0, 1)]);
    assert_eq!(status.matrix, vec![vec![20.0, 0.0, 5.0]]);
    assert!(status
        .conversion_error
        .as_deref()
        .unwrap_or("")
        .contains("(0,1)"));

    // Valid scaling yields None conversion_error, empty failed_cells, and matching engineering values.
    let valid_map = MapDef {
        scaling: Scaling {
            equation: "X * 2".into(),
            unit: "%".into(),
            decimals: 1,
        },
        ..partial_map
    };
    let ok = extract_map_matrix_with_status_inner(&valid_map, &state).expect("valid extraction");
    assert_eq!(ok.conversion_error, None);
    assert!(ok.failed_cells.is_empty());
    assert_eq!(ok.raw_matrix, vec![vec![10.0, 5.0, 25.0]]);
    assert_eq!(
        ok.engineering_matrix,
        vec![vec![Some(20.0), Some(10.0), Some(50.0)]]
    );
}

#[test]
fn tauri_physical_interpolation_enforces_all_11_axis_states_independently_on_asymmetric_3x4() {
    let mut rom = vec![0u8; 256];
    // 3x4 row-major Z table at 0x40:
    // row 0: [10, 20, 30, 40]
    // row 1: [50, 60, 70, 80]
    // row 2: [90, 100, 110, 120]
    for (idx, val) in [10u8, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120]
        .iter()
        .enumerate()
    {
        rom[0x40 + idx] = *val;
    }

    let make_fixed_axis = |vals: Vec<f64>| AxisDef {
        address: 0,
        length: vals.len(),
        dtype: DType::U8,
        endian: Endian::Little,
        scaling: Scaling {
            equation: "X".into(),
            unit: "u".into(),
            decimals: 1,
        },
        values: vals.clone(),
        labels: vals.iter().map(|v| v.to_string()).collect(),
        source: AxisSource::External,
        provenance: AxisProvenance::Fixed,
        ..Default::default()
    };

    let valid_x = make_fixed_axis(vec![100.0, 200.0, 300.0, 400.0]);
    let valid_y = make_fixed_axis(vec![10.0, 20.0, 30.0]);

    let base_map = MapDef {
        id: "interp_3x4".into(),
        name: "Asym 3x4 Interp".into(),
        address: 0x40,
        rows: 3,
        cols: 4,
        dtype: DType::U8,
        endian: Endian::Big,
        scaling: Scaling {
            equation: "X".into(),
            unit: "%".into(),
            decimals: 1,
        },
        x_axis: Some(valid_x.clone()),
        y_axis: Some(valid_y.clone()),
        ..Default::default()
    };

    let state = AppState::default();
    load_bin_data_inner(&rom, &state).expect("load rom");

    // 1. Both strictly ascending -> succeeds with asymmetric dimensions unconfused (X=4 cols, Y=3 rows).
    *state.maps.lock().unwrap() = vec![base_map.clone()];
    let res = interpolate_map_at_inner("interp_3x4", 250.0, 15.0, &state)
        .expect("strict ascending X and Y must succeed");
    assert!((res.value - 45.0).abs() < 1e-9);
    assert_eq!(res.x_low, 1);
    assert_eq!(res.y_low, 0);

    // Invalid variants (states 2..11) tested independently on X and Y.
    let invalid_x_variants: Vec<(&str, Option<AxisDef>, &str)> = vec![
        ("x_descending", Some(make_fixed_axis(vec![400.0, 300.0, 200.0, 100.0])), "decreasing"),
        ("x_non_monotonic", Some(make_fixed_axis(vec![100.0, 300.0, 200.0, 400.0])), "non-monotonic"),
        ("x_repeated", Some(make_fixed_axis(vec![100.0, 200.0, 200.0, 400.0])), "repeated"),
        ("x_constant", Some(make_fixed_axis(vec![100.0, 100.0, 100.0, 100.0])), "constant"),
        ("x_one_point", Some(make_fixed_axis(vec![100.0])), "single"),
        ("x_empty", Some(make_fixed_axis(vec![])), "empty"),
        ("x_missing", None, "missing"),
        (
            "x_virtual",
            Some(AxisDef {
                provenance: AxisProvenance::Virtual,
                source: AxisSource::External,
                values: vec![],
                length: 4,
                ..Default::default()
            }),
            "virtual",
        ),
        (
            "x_conv_error",
            Some(AxisDef {
                conversion_error: Some("Division by zero".into()),
                ..valid_x.clone()
            }),
            "conversion failed",
        ),
        (
            "x_oob_state_reason",
            Some(AxisDef {
                address: 0x300,
                length: 4,
                provenance: AxisProvenance::RomBacked,
                source: AxisSource::InternalPure,
                values: vec![],
                state_reason: Some("ROM-backed axis at 0x300 exceeds ROM bounds".into()),
                ..Default::default()
            }),
            "exceeds ROM bounds",
        ),
    ];

    for (name, bad_x, needle) in invalid_x_variants {
        let m = MapDef {
            x_axis: bad_x,
            y_axis: Some(valid_y.clone()),
            ..base_map.clone()
        };
        *state.maps.lock().unwrap() = vec![m];
        let err = interpolate_map_at_inner("interp_3x4", 150.0, 15.0, &state)
            .expect_err(&format!("{name} must be rejected in physical interpolation"));
        assert!(
            err.to_ascii_lowercase().contains(&needle.to_ascii_lowercase()),
            "{name} error '{err}' should mention '{needle}'"
        );
    }

    let invalid_y_variants: Vec<(&str, Option<AxisDef>, &str)> = vec![
        ("y_descending", Some(make_fixed_axis(vec![30.0, 20.0, 10.0])), "decreasing"),
        ("y_non_monotonic", Some(make_fixed_axis(vec![10.0, 30.0, 20.0])), "non-monotonic"),
        ("y_repeated", Some(make_fixed_axis(vec![10.0, 20.0, 20.0])), "repeated"),
        ("y_constant", Some(make_fixed_axis(vec![20.0, 20.0, 20.0])), "constant"),
        ("y_one_point", Some(make_fixed_axis(vec![10.0])), "single"),
        ("y_empty", Some(make_fixed_axis(vec![])), "empty"),
        ("y_missing", None, "missing"),
        (
            "y_virtual",
            Some(AxisDef {
                provenance: AxisProvenance::Virtual,
                source: AxisSource::External,
                values: vec![],
                length: 3,
                ..Default::default()
            }),
            "virtual",
        ),
        (
            "y_conv_error",
            Some(AxisDef {
                conversion_error: Some("Division by zero".into()),
                ..valid_y.clone()
            }),
            "conversion failed",
        ),
        (
            "y_oob_state_reason",
            Some(AxisDef {
                address: 0x300,
                length: 3,
                provenance: AxisProvenance::RomBacked,
                source: AxisSource::InternalPure,
                values: vec![],
                state_reason: Some("ROM-backed axis at 0x300 exceeds ROM bounds".into()),
                ..Default::default()
            }),
            "exceeds ROM bounds",
        ),
    ];

    for (name, bad_y, needle) in invalid_y_variants {
        let m = MapDef {
            x_axis: Some(valid_x.clone()),
            y_axis: bad_y,
            ..base_map.clone()
        };
        *state.maps.lock().unwrap() = vec![m];
        let err = interpolate_map_at_inner("interp_3x4", 150.0, 15.0, &state)
            .expect_err(&format!("{name} must be rejected in physical interpolation"));
        assert!(
            err.to_ascii_lowercase().contains(&needle.to_ascii_lowercase()),
            "{name} error '{err}' should mention '{needle}'"
        );
    }

    // Separate explicit index-space command works cleanly on axis-less map without leaking into physical mode.
    let axisless = MapDef {
        x_axis: None,
        y_axis: None,
        ..base_map
    };
    *state.maps.lock().unwrap() = vec![axisless];
    assert!(interpolate_map_at_inner("interp_3x4", 1.5, 0.5, &state).is_err());
    let idx_res = interpolate_map_at_index_inner("interp_3x4", 1.5, 0.5, &state)
        .expect("explicit index interpolation should work");
    // col 1.5 between 20/30 (row0=25) and 60/70 (row1=65), row 0.5 -> 45.0
    assert!((idx_res.value - 45.0).abs() < 1e-9);
}

#[test]
fn tauri_xdf_roundtrip_preserves_inferred_non_editability_and_rom_backed_editability() {
    use kivi_defs::model::Definitions;
    use kivi_defs::xdf::{hydrate_definitions_axes_from_rom, parse_xdf_full};
    use kivi_defs::xdf_export::export_xdf_definitions;

    let mut rom = vec![0u8; 256];
    rom[0x20..0x2C].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
    // Put distinct bytes at 0x40..0x44 so any accidental write/read would show up immediately
    rom[0x40..0x44].copy_from_slice(&[10, 20, 30, 40]);
    // Valid RomBacked Y axis at 0x50..0x53
    rom[0x50..0x53].copy_from_slice(&[15, 30, 45]);

    let orig_map = MapDef {
        id: "blind_x_rom_y".into(),
        name: "Blind X + Valid Y".into(),
        category: "Fuel".into(),
        address: 0x20,
        rows: 3,
        cols: 4,
        dtype: DType::U8,
        endian: Endian::Little,
        scaling: Scaling::raw(DType::U8),
        x_axis: Some(AxisDef {
            address: 0x40,
            length: 4,
            dtype: DType::U8,
            endian: Endian::Little,
            scaling: Scaling::raw(DType::U8),
            values: vec![100.0, 200.0, 300.0, 400.0],
            labels: vec!["100".into(), "200".into(), "300".into(), "400".into()],
            source: AxisSource::External,
            provenance: AxisProvenance::Inferred,
            ..Default::default()
        }),
        y_axis: Some(AxisDef {
            address: 0x50,
            length: 3,
            dtype: DType::U8,
            endian: Endian::Little,
            scaling: Scaling::raw(DType::U8),
            source: AxisSource::InternalPure,
            provenance: AxisProvenance::RomBacked,
            ..Default::default()
        }),
        ..Default::default()
    };

    let xml = export_xdf_definitions(
        &Definitions {
            maps: vec![orig_map],
            ..Default::default()
        },
        "Tauri Phase 1C.1 Roundtrip",
    );
    let mut reparsed = parse_xdf_full(&xml).expect("parse exported XDF");
    hydrate_definitions_axes_from_rom(&mut reparsed, &rom);
    let rt_map = reparsed.maps[0].clone();

    let rx = rt_map.x_axis.as_ref().unwrap();
    assert_eq!(rx.provenance, AxisProvenance::Inferred);
    assert_eq!(rx.address, 0x40);
    assert!(!rx.is_rom_editable());

    let ry = rt_map.y_axis.as_ref().unwrap();
    assert_eq!(ry.provenance, AxisProvenance::RomBacked);
    assert_eq!(ry.address, 0x50);
    assert!(ry.is_rom_editable());

    let state = AppState::default();
    load_bin_data_inner(&rom, &state).expect("load rom");

    // Attempting to patch the re-imported Inferred X axis must be rejected without altering ROM!
    let err = patch_map_axis_and_resample_inner(
        &rt_map,
        "x",
        &[150.0, 250.0, 350.0, 450.0],
        false,
        Some("Illegal inferred axis write"),
        &state,
    )
    .expect_err("re-imported Inferred axis must reject ROM write");
    assert!(err.to_ascii_lowercase().contains("inferred"));
    let rom_after_blocked = save_bin_data_inner(&state).expect("read rom");
    assert_eq!(&rom_after_blocked[0x40..0x44], &[10, 20, 30, 40]);

    // Valid RomBacked Y axis remains editable cleanly.
    patch_map_axis_and_resample_inner(
        &rt_map,
        "y",
        &[20.0, 40.0, 60.0],
        false,
        Some("Valid Y write"),
        &state,
    )
    .expect("re-imported valid RomBacked Y axis remains writable");
    let rom_after_y = save_bin_data_inner(&state).expect("read rom after y");
    assert_eq!(&rom_after_y[0x50..0x53], &[20, 40, 60]);
}

#[test]
fn phase1c5_new3_export_xdf_xml_hydrates_and_scrubs_axes_against_active_rom() {
    let mut rom = vec![0u8; 128];
    rom[0x40..0x43].copy_from_slice(&[11, 22, 33]);
    let state = AppState::default();
    load_bin_data_inner(&rom, &state).expect("load rom");

    let map = MapDef {
        id: "new3_export".into(),
        name: "Export Hydration Test".into(),
        category: "Fuel".into(),
        address: 0x20,
        rows: 2,
        cols: 3,
        dtype: DType::U8,
        endian: Endian::Little,
        scaling: Scaling::raw(DType::U8),
        x_axis: Some(AxisDef {
            address: 0x40,
            length: 3,
            dtype: DType::U8,
            endian: Endian::Little,
            scaling: Scaling::raw(DType::U8),
            source: AxisSource::InternalPure,
            provenance: AxisProvenance::RomBacked,
            labels_from_rom: true,
            labels: vec!["991".into(), "992".into(), "993".into()],
            ..Default::default()
        }),
        y_axis: Some(AxisDef {
            address: 0x200, // OOB for 128-byte ROM!
            length: 2,
            dtype: DType::U8,
            endian: Endian::Little,
            scaling: Scaling::raw(DType::U8),
            source: AxisSource::InternalPure,
            provenance: AxisProvenance::RomBacked,
            labels_from_rom: true,
            values: vec![555.0, 666.0],
            labels: vec!["555".into(), "666".into()],
            ..Default::default()
        }),
        ..Default::default()
    };

    let xml = export_xdf_xml_inner(Some("New-3 Test"), Some(vec![map]), &state)
        .expect("export xdf with active ROM hydration");
    assert!(xml.contains("value=\"11\"") && xml.contains("value=\"33\""), "valid X axis must be freshly hydrated from active ROM");
    assert!(!xml.contains("value=\"991\""), "stale X labels from caller must not survive ROM hydration");
    assert!(!xml.contains("value=\"555\"") && !xml.contains("value=\"666\""), "OOB Y stale labels must be scrubbed before export");
}

#[test]
fn phase1c6_authoritative_mutation_boundary_overlap_and_interp_guards() {
    use kivituner::commands::update_map_matrix_inner;

    let mut rom = vec![0x22u8; 256];
    rom[0x20..0x24].copy_from_slice(&[10, 20, 30, 40]); // Z 2x2 at 0x20..0x24
    rom[0x40..0x42].copy_from_slice(&[100, 200]); // X axis at 0x40..0x42
    rom[0x50..0x52].copy_from_slice(&[10, 20]); // Y axis at 0x50..0x52

    let state = AppState::default();
    load_bin_data_inner(&rom, &state).expect("load rom");

    // 1. Register authoritative map with Inferred X, legacy-unverified Y, and read_only Z-sibling.
    let auth_ro_map = MapDef {
        id: "auth_ro".into(),
        name: "Auth ReadOnly".into(),
        address: 0x60,
        rows: 1,
        cols: 2,
        dtype: DType::U8,
        endian: Endian::Little,
        read_only: true,
        scaling: Scaling::raw(DType::U8),
        ..Default::default()
    };
    let auth_rw_map = MapDef {
        id: "auth_rw".into(),
        name: "Auth RW With Unverified Y & Inferred X".into(),
        address: 0x20,
        rows: 2,
        cols: 2,
        dtype: DType::U8,
        endian: Endian::Little,
        scaling: Scaling::raw(DType::U8),
        x_axis: Some(AxisDef {
            address: 0x40,
            length: 2,
            dtype: DType::U8,
            endian: Endian::Little,
            source: AxisSource::External,
            provenance: AxisProvenance::Inferred,
            labels_from_rom: true,
            values: vec![100.0, 200.0],
            labels: vec!["100".into(), "200".into()],
            ..Default::default()
        }),
        y_axis: Some(AxisDef {
            address: 0x50,
            length: 2,
            dtype: DType::U8,
            endian: Endian::Little,
            source: AxisSource::InternalPure,
            provenance: AxisProvenance::RomBacked,
            provenance_unverified: true,
            ..Default::default()
        }),
        ..Default::default()
    };
    *state.maps.lock().unwrap() = vec![auth_ro_map.clone(), auth_rw_map.clone()];

    // Caller tries to forge read_only=false on auth_ro -> rejected cleanly!
    let mut forged_ro = auth_ro_map.clone();
    forged_ro.read_only = false;
    assert!(update_map_matrix_inner(&forged_ro, &[vec![99.0, 99.0]], &state).is_err());

    // Caller tries to forge provenance=RomBacked on auth_rw.x_axis -> rejected cleanly!
    let mut forged_prov = auth_rw_map.clone();
    forged_prov.x_axis.as_mut().unwrap().provenance = AxisProvenance::RomBacked;
    assert!(patch_map_axis_and_resample_inner(
        &forged_prov,
        "x",
        &[150.0, 250.0],
        false,
        None,
        &state,
    )
    .is_err());

    // Caller tries to forge provenance_unverified=false on auth_rw.y_axis -> rejected cleanly!
    let mut forged_unverified = auth_rw_map.clone();
    forged_unverified.y_axis.as_mut().unwrap().provenance_unverified = false;
    assert!(patch_map_axis_and_resample_inner(
        &forged_unverified,
        "y",
        &[15.0, 25.0],
        false,
        None,
        &state,
    )
    .is_err());

    // Stale labels_from_rom on Inferred X axis must also fail validate_physical_interpolation_axis.
    assert!(interpolate_map_at_inner("auth_rw", 150.0, 15.0, &state).is_err());

    // 2. Dimension-mismatched & NaN matrices rejected by update_map_matrix_inner.
    assert!(update_map_matrix_inner(&auth_rw_map, &[vec![1.0, 2.0]], &state).is_err());
    assert!(update_map_matrix_inner(&auth_rw_map, &[vec![1.0], vec![2.0, 3.0]], &state).is_err());
    assert!(
        update_map_matrix_inner(&auth_rw_map, &[vec![1.0, f64::NAN], vec![3.0, 4.0]], &state)
            .is_err()
    );
    assert_eq!(&save_bin_data_inner(&state).unwrap()[0x20..0x24], &[10, 20, 30, 40]);

    // 3. Axis-vs-Z byte overlap and non-monotonic resample rejected without modifying ROM.
    let overlap_state = AppState::default();
    load_bin_data_inner(&rom, &overlap_state).expect("load rom2");
    let overlapping_map = MapDef {
        id: "overlap_map".into(),
        name: "Overlap".into(),
        address: 0x20,
        rows: 2,
        cols: 2,
        dtype: DType::U8,
        endian: Endian::Little,
        scaling: Scaling::raw(DType::U8),
        x_axis: Some(AxisDef {
            address: 0x21, // Overlaps Z at 0x20..0x24!
            length: 2,
            dtype: DType::U8,
            endian: Endian::Little,
            source: AxisSource::InternalPure,
            provenance: AxisProvenance::RomBacked,
            ..Default::default()
        }),
        ..Default::default()
    };
    let overlap_err = patch_map_axis_and_resample_inner(
        &overlapping_map,
        "x",
        &[15.0, 25.0],
        true,
        None,
        &overlap_state,
    )
    .expect_err("overlapping axis and Z write range must be rejected");
    assert!(overlap_err.to_ascii_lowercase().contains("overlap"));

    // Non-monotonic new breakpoints during resample_z=true rejected without modifying ROM.
    let valid_standalone = MapDef {
        id: "mono_chk".into(),
        name: "Mono".into(),
        address: 0x20,
        rows: 2,
        cols: 2,
        dtype: DType::U8,
        endian: Endian::Little,
        scaling: Scaling::raw(DType::U8),
        x_axis: Some(AxisDef {
            address: 0x40,
            length: 2,
            dtype: DType::U8,
            endian: Endian::Little,
            source: AxisSource::InternalPure,
            provenance: AxisProvenance::RomBacked,
            ..Default::default()
        }),
        ..Default::default()
    };
    assert!(patch_map_axis_and_resample_inner(
        &valid_standalone,
        "x",
        &[100.0, 100.0],
        true,
        None,
        &overlap_state,
    )
    .is_err());
    assert_eq!(
        &save_bin_data_inner(&overlap_state).unwrap()[0x40..0x42],
        &[100, 200]
    );

    // 4. Symmetric unregistered overlap checks:
    //    (a) Unregistered caller Z write overlapping non-editable X axis (0x40..0x42) of registered `auth_rw` rejected.
    let unreg_z_hits_ax = MapDef {
        id: "unreg_z_hits_ax".into(),
        name: "Unreg Z Overlaps Inferred X".into(),
        address: 0x40,
        rows: 1,
        cols: 2,
        dtype: DType::U8,
        endian: Endian::Little,
        scaling: Scaling::raw(DType::U8),
        ..Default::default()
    };
    let z_ax_err = update_map_matrix_inner(&unreg_z_hits_ax, &[vec![77.0, 88.0]], &state)
        .expect_err("unregistered Z write overlapping non-editable workspace axis must fail");
    assert!(z_ax_err.to_ascii_lowercase().contains("overlap"));
    assert_eq!(&save_bin_data_inner(&state).unwrap()[0x40..0x42], &[100, 200]);

    //    (b) Unregistered caller axis write (resample_z=false) overlapping registered `auth_ro` Z bytes (0x60..0x62) rejected.
    let unreg_ax_hits_ro_z = MapDef {
        id: "unreg_ax_hits_ro_z".into(),
        name: "Unreg Axis Overlaps RO Z".into(),
        address: 0x70,
        rows: 1,
        cols: 2,
        dtype: DType::U8,
        endian: Endian::Little,
        scaling: Scaling::raw(DType::U8),
        x_axis: Some(AxisDef {
            address: 0x60,
            length: 2,
            dtype: DType::U8,
            endian: Endian::Little,
            source: AxisSource::InternalPure,
            provenance: AxisProvenance::RomBacked,
            ..Default::default()
        }),
        ..Default::default()
    };
    let ax_ro_err = patch_map_axis_and_resample_inner(
        &unreg_ax_hits_ro_z,
        "x",
        &[11.0, 22.0],
        false,
        None,
        &state,
    )
    .expect_err("unregistered axis write overlapping read-only workspace Z must fail");
    assert!(ax_ro_err.to_ascii_lowercase().contains("overlap"));
    assert_eq!(&save_bin_data_inner(&state).unwrap()[0x60..0x62], &[0x22, 0x22]);
}

#[test]
fn g11_1_revert_map_cells_validation_parity() {
    let stock = vec![10u8, 20, 30, 40, 50, 60, 70, 80];
    let state = AppState::default();
    load_bin_data_inner(&stock, &state).expect("load stock rom");

    let map_2x2 = MapDef {
        id: "rev_2x2".into(),
        name: "Revert 2x2".into(),
        address: 2,
        rows: 2,
        cols: 2,
        dtype: DType::U8,
        endian: Endian::Little,
        scaling: Scaling::raw(DType::U8),
        ..Default::default()
    };
    *state.maps.lock().unwrap() = vec![map_2x2.clone()];

    // Modify all 4 cells of map_2x2 -> [1, 2, 3, 4] at offsets 2..6
    patch_map_raw_cells_inner(
        &map_2x2,
        &[
            CellWriteInput { row: 0, col: 0, value: 1.0 },
            CellWriteInput { row: 0, col: 1, value: 2.0 },
            CellWriteInput { row: 1, col: 0, value: 3.0 },
            CellWriteInput { row: 1, col: 1, value: 4.0 },
        ],
        Some("seed"),
        &state,
    )
    .expect("seed raw edits");
    let modified_snapshot = save_bin_data_inner(&state).unwrap();
    let undo_before = state.undo.lock().unwrap().status().undo_count;

    // 1. Out-of-bounds logical coords must reject cleanly without modifying ROM or undo
    for bad in [(2, 0), (0, 2), (usize::MAX, 0)] {
        assert!(
            revert_map_cells_to_original_inner(&map_2x2, Some(&[bad]), None, &state).is_err(),
            "out-of-range coordinate {bad:?} must reject"
        );
    }

    // 2. Mixed valid + invalid cell coordinates must fail atomically before mutating cell (0,0)
    assert!(
        revert_map_cells_to_original_inner(&map_2x2, Some(&[(0, 0), (0, 99)]), None, &state)
            .is_err()
    );
    assert_eq!(save_bin_data_inner(&state).unwrap(), modified_snapshot);
    assert_eq!(state.undo.lock().unwrap().status().undo_count, undo_before);

    // 3. Truncated / OOB multi-byte u16 at final byte must reject cleanly
    let oob_u16 = MapDef {
        id: "oob_u16".into(),
        name: "OOB U16".into(),
        address: 7,
        rows: 1,
        cols: 1,
        dtype: DType::U16,
        endian: Endian::Little,
        scaling: Scaling::raw(DType::U16),
        ..Default::default()
    };
    *state.maps.lock().unwrap() = vec![map_2x2.clone(), oob_u16.clone()];
    assert!(revert_map_cells_to_original_inner(&oob_u16, None, None, &state).is_err());
    assert_eq!(save_bin_data_inner(&state).unwrap(), modified_snapshot);

    // 4. Mixed valid + OOB cell map must fail atomically before reverting cell (0,0)
    let partial_oob = MapDef {
        id: "partial_oob".into(),
        name: "Partial OOB".into(),
        address: 6, // (0,0)=6 valid, (0,1)=7 valid, (1,0)=8 OOB
        rows: 2,
        cols: 2,
        dtype: DType::U8,
        endian: Endian::Little,
        scaling: Scaling::raw(DType::U8),
        ..Default::default()
    };
    *state.maps.lock().unwrap() = vec![map_2x2.clone(), partial_oob.clone()];
    assert!(
        revert_map_cells_to_original_inner(&partial_oob, Some(&[(0, 0), (1, 0)]), None, &state)
            .is_err()
    );
    assert_eq!(save_bin_data_inner(&state).unwrap(), modified_snapshot);

    // 5. Overflowing offset arithmetic (address or stride overflow) must reject cleanly
    let overflow_map = MapDef {
        id: "overflow_map".into(),
        name: "Overflow".into(),
        address: usize::MAX - 2,
        rows: 1,
        cols: 2,
        dtype: DType::U32,
        endian: Endian::Little,
        scaling: Scaling::raw(DType::U32),
        major_stride_bits: i32::MAX,
        ..Default::default()
    };
    *state.maps.lock().unwrap() = vec![map_2x2.clone(), overflow_map.clone()];
    assert!(revert_map_cells_to_original_inner(&overflow_map, None, None, &state).is_err());

    // 6. Invalid dtype string rejected at MapDef deserialization boundary
    assert!(serde_json::from_str::<DType>("\"bad_width\"").is_err());

    // 7. Explicit empty cell slice succeeds as 0-byte no-op without adding undo entry
    *state.maps.lock().unwrap() = vec![map_2x2.clone()];
    let empty_res = revert_map_cells_to_original_inner(&map_2x2, Some(&[]), None, &state)
        .expect("empty slice no-op");
    assert_eq!(empty_res.changed_bytes, 0);
    assert_eq!(empty_res.undo.undo_count, undo_before);

    // 8. Valid single-cell partial revert succeeds cleanly without disturbing neighbors
    let valid_res = revert_map_cells_to_original_inner(&map_2x2, Some(&[(0, 1)]), None, &state)
        .expect("valid partial revert");
    assert_eq!(valid_res.changed_bytes, 1);
    assert_eq!(save_bin_data_inner(&state).unwrap()[3], 40);
    assert_eq!(save_bin_data_inner(&state).unwrap()[2], 1);
}

#[test]
fn g11_2_revert_map_cells_65536_boundary_parity() {
    assert_eq!(MAX_REVERT_CELLS, 65_536);
    let rom_size = 70_000usize;
    let mut stock = vec![0u8; rom_size];
    for (i, byte) in stock.iter_mut().enumerate() {
        *byte = ((i * 13 + 7) & 0xff) as u8;
    }

    let state = AppState::default();
    load_bin_data_inner(&stock, &state).expect("load stock rom");

    let map_64x256 = MapDef {
        id: "map_64x256".into(),
        name: "Large 64x256".into(),
        address: 0,
        rows: 64,
        cols: 256,
        dtype: DType::U8,
        endian: Endian::Little,
        scaling: Scaling::raw(DType::U8),
        ..Default::default()
    };
    let map_256x256 = MapDef {
        id: "map_256x256".into(),
        name: "Full 256x256".into(),
        rows: 256,
        cols: 256,
        ..map_64x256.clone()
    };
    let map_65537 = MapDef {
        id: "map_65537".into(),
        name: "TooLarge 65537".into(),
        rows: 1,
        cols: 65_537,
        ..map_64x256.clone()
    };
    let map_512x512 = MapDef {
        id: "map_512x512".into(),
        name: "TooLarge 512x512".into(),
        rows: 512,
        cols: 512,
        ..map_64x256.clone()
    };
    *state.maps.lock().unwrap() = vec![
        map_64x256.clone(),
        map_256x256.clone(),
        map_65537.clone(),
        map_512x512.clone(),
    ];

    // Modify bytes 0..65_536 so every cell differs from stock
    {
        let mut mem_guard = state.memory.lock().unwrap();
        let mem = mem_guard.as_mut().unwrap();
        let flipped: Vec<u8> = stock[..65_536].iter().map(|b| b ^ 0xff).collect();
        mem.write_slice_deferred_hash(0, &flipped).unwrap();
        mem.recompute_hashes();
    }

    let modified_snap = save_bin_data_inner(&state).unwrap();
    let undo_before = state.undo.lock().unwrap().status().undo_count;

    // 1. Empty slice & duplicate coordinates
    let empty_res = revert_map_cells_to_original_inner(&map_256x256, Some(&[]), None, &state)
        .expect("empty slice benign no-op");
    assert_eq!(empty_res.changed_bytes, 0);
    assert_eq!(empty_res.applied_cells, 0);
    assert_eq!(empty_res.undo.undo_count, undo_before);

    let dup_res = revert_map_cells_to_original_inner(&map_256x256, Some(&[(0, 0), (0, 0)]), None, &state)
        .expect("duplicate coords revert cleanly");
    assert_eq!(dup_res.applied_cells, 1);
    assert_eq!(dup_res.changed_bytes, 1);
    assert_eq!(save_bin_data_inner(&state).unwrap()[0], stock[0]);
    undo_rom_edit_inner(&state).expect("undo dup cell");
    assert_eq!(save_bin_data_inner(&state).unwrap(), modified_snap);

    // 2. Rejected oversize requests (65,537 full-map, explicit 65,537 list, 512x512) & near-boundary invalid coords
    let err_65537 = revert_map_cells_to_original_inner(&map_65537, None, None, &state)
        .expect_err("65,537 full-map revert must reject");
    assert!(err_65537.contains("exceeds maximum supported"));
    let err_512 = revert_map_cells_to_original_inner(&map_512x512, None, None, &state)
        .expect_err("512x512 full-map revert must reject");
    assert!(err_512.contains("exceeds maximum supported"));
    let explicit_over = vec![(0usize, 0usize); 65_537];
    let err_explicit = revert_map_cells_to_original_inner(&map_256x256, Some(&explicit_over), None, &state)
        .expect_err("explicit 65,537-cell list must reject");
    assert!(err_explicit.contains("exceeds maximum supported"));

    assert!(revert_map_cells_to_original_inner(&map_256x256, Some(&[(255, 256)]), None, &state).is_err());
    assert!(revert_map_cells_to_original_inner(&map_256x256, Some(&[(0, 0), (255, 256)]), None, &state).is_err());

    let oob_tail_map = MapDef {
        id: "oob_tail".into(),
        name: "OOB Tail".into(),
        address: rom_size - 10,
        ..map_64x256.clone()
    };
    state.maps.lock().unwrap().push(oob_tail_map.clone());
    assert!(revert_map_cells_to_original_inner(&oob_tail_map, None, None, &state).is_err());

    // Overflowing multiplication check (rows * cols > usize::MAX)
    let overflow_dim_map = MapDef {
        id: "overflow_dim".into(),
        name: "Overflow Dim".into(),
        rows: usize::MAX,
        cols: 2,
        ..map_64x256.clone()
    };
    state.maps.lock().unwrap().push(overflow_dim_map.clone());
    assert!(revert_map_cells_to_original_inner(&overflow_dim_map, None, None, &state).is_err());

    assert_eq!(save_bin_data_inner(&state).unwrap(), modified_snap);
    assert_eq!(state.undo.lock().unwrap().status().undo_count, undo_before);

    // 3. Large 64x256 (16,384) full-map revert + undo roundtrip
    let large_res = revert_map_cells_to_original_inner(&map_64x256, None, None, &state)
        .expect("16,384 full-map revert");
    assert_eq!(large_res.applied_cells, 16_384);
    assert_eq!(large_res.changed_bytes, 16_384);
    assert_eq!(&save_bin_data_inner(&state).unwrap()[..16_384], &stock[..16_384]);
    undo_rom_edit_inner(&state).expect("undo 16,384");
    assert_eq!(save_bin_data_inner(&state).unwrap(), modified_snap);

    // 4. Retry exact 65,536-cell boundary succeeds cleanly, records 1 undo entry, and roundtrips
    let exact_res = revert_map_cells_to_original_inner(&map_256x256, None, None, &state)
        .expect("exact 65,536 full-map revert");
    assert_eq!(exact_res.applied_cells, 65_536);
    assert_eq!(exact_res.changed_bytes, 65_536);
    assert_eq!(exact_res.undo.undo_count, undo_before + 1);
    assert_eq!(&save_bin_data_inner(&state).unwrap()[..65_536], &stock[..65_536]);

    // 5. Already-at-stock 65,536 revert is benign 0-byte no-op without extra undo
    let noop_res = revert_map_cells_to_original_inner(&map_256x256, None, None, &state)
        .expect("no-op at stock");
    assert_eq!(noop_res.changed_bytes, 0);
    assert_eq!(noop_res.undo.undo_count, undo_before + 1);

    // 6. Undo/redo round-trip restores modified & reverted bytes cleanly
    undo_rom_edit_inner(&state).expect("undo exact 65,536 revert");
    assert_eq!(save_bin_data_inner(&state).unwrap(), modified_snap);
    redo_rom_edit_inner(&state).expect("redo exact 65,536 revert");
    assert_eq!(&save_bin_data_inner(&state).unwrap()[..65_536], &stock[..65_536]);
}

#[test]
fn def_sync_04_unregistered_oversized_map_rejected_and_sync09_link_var_and_axis_rehydration() {
    use kivi_defs::model::MathVarDef;
    use kivituner::commands::{patch_rom_bytes_inner, update_map_matrix_inner, ByteWriteInput};

    let mut rom = vec![0u8; 0x30000];
    // Master scalar cell referenced via MathVar Kind=Link
    rom[0x10] = 5;
    // Target 2x2 table with X * LNK + 0 scaling (so raw = physical / LNK)
    rom[0x20..0x24].copy_from_slice(&[2, 4, 6, 8]);
    // ROM-backed axes at 0x80 (y) and 0x90 (x)
    rom[0x80..0x82].copy_from_slice(&[10, 20]);
    rom[0x90..0x92].copy_from_slice(&[30, 40]);

    let link_source = MapDef {
        id: "link_src".into(),
        name: "Link Source".into(),
        address: 0x10,
        rows: 1,
        cols: 1,
        dtype: DType::U8,
        endian: Endian::Little,
        scaling: Scaling {
            equation: "X".into(),
            unit: "".into(),
            decimals: 0,
        },
        ..Default::default()
    };

    let target_map = MapDef {
        id: "target_map".into(),
        name: "Target Map".into(),
        address: 0x20,
        rows: 2,
        cols: 2,
        dtype: DType::U8,
        endian: Endian::Little,
        scaling: Scaling {
            equation: "X * K".into(),
            unit: "".into(),
            decimals: 0,
        },
        math_vars: vec![MathVarDef {
            id: "K".into(),
            kind: "link".into(),
            address: None,
            size_bits: 8,
            flags: 0,
            link_id: Some("link_src".into()),
        }],
        y_axis: Some(AxisDef {
            address: 0x80,
            length: 2,
            dtype: DType::U8,
            endian: Endian::Little,
            source: AxisSource::External,
            provenance: AxisProvenance::RomBacked,
            scaling: Scaling {
                equation: "X".into(),
                unit: "".into(),
                decimals: 0,
            },
            values: vec![0.0, 0.0],
            ..Default::default()
        }),
        x_axis: Some(AxisDef {
            address: 0x90,
            length: 2,
            dtype: DType::U8,
            endian: Endian::Little,
            source: AxisSource::External,
            provenance: AxisProvenance::RomBacked,
            scaling: Scaling {
                equation: "X".into(),
                unit: "".into(),
                decimals: 0,
            },
            values: vec![0.0, 0.0],
            ..Default::default()
        }),
        ..Default::default()
    };

    let state = AppState::default();
    load_bin_data_inner(&rom, &state).expect("load rom");
    *state.maps.lock().unwrap() = vec![link_source.clone(), target_map.clone()];

    // Unregistered oversized map (> 65_536 cells) must be rejected before write.
    let rogue_huge = MapDef {
        id: "unregistered_huge".into(),
        name: "Rogue Huge".into(),
        address: 0x100,
        rows: 65_537,
        cols: 1,
        dtype: DType::U8,
        endian: Endian::Little,
        scaling: Scaling {
            equation: "X".into(),
            unit: "".into(),
            decimals: 0,
        },
        ..Default::default()
    };
    let err = patch_map_cells_inner(
        &rogue_huge,
        &[CellWriteInput { row: 0, col: 0, value: 99.0 }],
        None,
        &state,
    )
    .expect_err("unregistered oversized caller_map must be rejected");
    assert!(
        err.to_lowercase().contains("exceed") || err.to_lowercase().contains("limit") || err.to_lowercase().contains("invalid"),
        "unexpected error message: {err}"
    );

    // Linked MathVar evaluation on cell write (50.0 / K where K=5 => raw 10).
    patch_map_cells_inner(
        &target_map,
        &[CellWriteInput { row: 0, col: 1, value: 50.0 }],
        Some("Edit linked cell"),
        &state,
    )
    .expect("patch cell using link var");
    assert_eq!(save_bin_data_inner(&state).unwrap()[0x21], 10);

    // Whole-matrix update using link var (`[[100, 100], [100, 100]]` => raw 20).
    update_map_matrix_inner(&target_map, &[vec![100.0, 100.0], vec![100.0, 100.0]], &state)
        .expect("update matrix using link var");
    assert_eq!(&save_bin_data_inner(&state).unwrap()[0x20..0x24], &[20, 20, 20, 20]);

    // Raw byte patch modifying ROM-backed axis must re-hydrate state.maps, and undo restores it.
    patch_rom_bytes_inner(
        &[ByteWriteInput {
            offset: 0x80,
            bytes: vec![55, 66],
        }],
        Some("Edit axis byte"),
        &state,
    )
    .expect("patch axis byte");
    let hydrated_after_patch = state
        .maps
        .lock()
        .unwrap()
        .iter()
        .find(|m| m.id == "target_map")
        .unwrap()
        .y_axis
        .as_ref()
        .unwrap()
        .values
        .clone();
    assert_eq!(hydrated_after_patch, vec![55.0, 66.0]);

    undo_rom_edit_inner(&state).expect("undo axis byte");
    let hydrated_after_undo = state
        .maps
        .lock()
        .unwrap()
        .iter()
        .find(|m| m.id == "target_map")
        .unwrap()
        .y_axis
        .as_ref()
        .unwrap()
        .values
        .clone();
    assert_eq!(hydrated_after_undo, vec![10.0, 20.0]);
}

#[test]
fn def_sync_06_and_workbench_savepoints_annotations_and_safety_gate_scoped_per_document() {
    use kivituner::commands::{
        apply_xdf_merge_inner, close_rom_document_inner, create_savepoint_inner,
        list_map_annotations_inner, list_savepoints_inner, open_rom_document_bytes_inner,
        parse_xdf_full_details_inner, restore_savepoint_inner, set_map_annotation_inner,
        switch_rom_document_inner,
    };

    let state = AppState::default();
    let rom_a = vec![0x11u8; 4096];
    let rom_b = vec![0x22u8; 4096];

    let sum_a = open_rom_document_bytes_inner(None, Some("Doc A"), None, &rom_a, &state)
        .expect("open Doc A");
    let id_a = sum_a.active_doc_id.expect("doc A id");
    let sp_a = create_savepoint_inner(Some("SP A"), &state).expect("create savepoint A");
    set_map_annotation_inner("map_a", Some("alice"), "Note for Doc A", &state)
        .expect("annotate A");

    let sum_b = open_rom_document_bytes_inner(None, Some("Doc B"), None, &rom_b, &state)
        .expect("open Doc B");
    let id_b = sum_b.active_doc_id.expect("doc B id");
    assert_ne!(id_a, id_b);
    assert!(
        list_savepoints_inner(&state).unwrap().is_empty(),
        "Doc B must start with empty savepoints"
    );
    assert!(
        list_map_annotations_inner(&state).unwrap().is_empty(),
        "Doc B must start with empty annotations"
    );
    assert!(
        restore_savepoint_inner(&sp_a.id, &state).is_err(),
        "Doc A savepoint must not be restorable from Doc B"
    );

    let custom_map = MapDef {
        id: "map_custom_user".into(),
        name: "User Custom".into(),
        origin: Some("custom".into()),
        address: 0x200,
        rows: 2,
        cols: 2,
        dtype: DType::U8,
        endian: Endian::Little,
        scaling: Scaling {
            equation: "X".into(),
            unit: "".into(),
            decimals: 0,
        },
        ..Default::default()
    };
    state.maps.lock().unwrap().push(custom_map);

    // Mismatched / failing XDF with 4 out-of-bounds tables over 4KiB ROM must be blocked by Workbench gate!
    let unsafe_xdf = r#"
<XDFFORMAT version="1.70">
  <XDFTABLE uniqueid="0x1"><title>T1</title><XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x9000" mmedelementsizebits="8" mmedrowcount="2" mmedcolcount="2"/><indexcount>4</indexcount></XDFAXIS></XDFTABLE>
  <XDFTABLE uniqueid="0x2"><title>T2</title><XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0xA000" mmedelementsizebits="8" mmedrowcount="2" mmedcolcount="2"/><indexcount>4</indexcount></XDFAXIS></XDFTABLE>
  <XDFTABLE uniqueid="0x3"><title>T3</title><XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0xB000" mmedelementsizebits="8" mmedrowcount="2" mmedcolcount="2"/><indexcount>4</indexcount></XDFAXIS></XDFTABLE>
  <XDFTABLE uniqueid="0x4"><title>T4</title><XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0xC000" mmedelementsizebits="8" mmedrowcount="2" mmedcolcount="2"/><indexcount>4</indexcount></XDFAXIS></XDFTABLE>
</XDFFORMAT>"#;
    assert!(
        parse_xdf_full_details_inner(unsafe_xdf, &state).is_err(),
        "parse_xdf_full_details must enforce safety gate when ROM is loaded"
    );
    assert!(
        apply_xdf_merge_inner(unsafe_xdf, "bad.xdf", None, true, false, &state).is_err(),
        "apply_xdf_merge must enforce safety gate when force_apply is false"
    );
    // Forced merge must still preserve custom user map.
    let merged = apply_xdf_merge_inner(unsafe_xdf, "forced.xdf", None, true, true, &state)
        .expect("forced merge");
    assert!(
        merged.payload.maps.iter().any(|m| m.id == "map_custom_user"),
        "apply_xdf_merge must preserve custom/blind non-definition maps"
    );

    // Switch back to Doc A -> Doc A savepoints/annotations restored cleanly.
    switch_rom_document_inner(&id_a, &state).expect("switch back to A");
    assert_eq!(list_savepoints_inner(&state).unwrap().len(), 1);
    assert_eq!(list_map_annotations_inner(&state).unwrap().len(), 1);
    close_rom_document_inner(&id_b, &state).expect("close B");
}
