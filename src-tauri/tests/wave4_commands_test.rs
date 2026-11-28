use kivi_core::types::{DType, Endian};
use kivi_defs::model::{AxisDef, AxisSource, MapDef, Scaling};
use kivi_defs::xdf::parse_xdf_full;
use kivi_defs::xdf_export::export_xdf_definitions;
use kivituner::commands::project::{
    export_kiviproj_bundle_inner, import_kiviproj_bundle_inner, project_checkout_snapshot_inner,
    project_commit_snapshot_inner, project_list_snapshots_inner, CoupledLinkRecord,
};
use kivituner::commands::rom::extract_map_matrix_inner;
use kivituner::commands::window_io::{
    copy_map_cells_from_document_inner, extract_map_from_document_inner,
    open_rom_document_bytes_inner, patch_coupled_map_cells_inner, patch_map_cells_inner,
    sync_workspace_maps_inner, undo_rom_edit_inner, CellWriteInput, CoupledSlaveInput,
    MapCouplingModeInput,
};
use kivituner::commands::AppState;
use kivituner::toolkit::compute_z_histogram_inner;

fn make_map(id: &str, name: &str, address: usize, rows: usize, cols: usize) -> MapDef {
    MapDef {
        id: id.to_string(),
        name: name.to_string(),
        category: "Fuel".to_string(),
        address,
        rows,
        cols,
        dtype: DType::U8,
        endian: Endian::Big,
        scaling: Scaling {
            equation: "X".to_string(),
            unit: "raw".to_string(),
            decimals: 0,
        },
        x_axis: Some(AxisDef {
            address: 0,
            length: cols,
            dtype: DType::U8,
            endian: Endian::Big,
            scaling: Scaling {
                equation: "X".to_string(),
                unit: "kPa".to_string(),
                decimals: 0,
            },
            values: (0..cols).map(|i| 20.0 + (i as f64) * 20.0).collect(),
            source: AxisSource::External,
            ..Default::default()
        }),
        y_axis: Some(AxisDef {
            address: 0,
            length: rows,
            dtype: DType::U8,
            endian: Endian::Big,
            scaling: Scaling {
                equation: "X".to_string(),
                unit: "RPM".to_string(),
                decimals: 0,
            },
            values: (0..rows).map(|i| 1000.0 + (i as f64) * 1000.0).collect(),
            source: AxisSource::External,
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn coupled_maps_sync_all_modes_with_atomic_single_undo() {
    let state = AppState::default();
    let mut rom = vec![0u8; 256];
    // Master @ 0x10 (2x2): [10, 20; 30, 40]
    rom[0x10..0x14].copy_from_slice(&[10, 20, 30, 40]);
    // Slave Delta @ 0x20 (2x2): [15, 25; 35, 45]
    rom[0x20..0x24].copy_from_slice(&[15, 25, 35, 45]);
    // Slave Percent @ 0x30 (2x2): [20, 40; 60, 80]
    rom[0x30..0x34].copy_from_slice(&[20, 40, 60, 80]);
    // Slave Absolute @ 0x40 (2x2): [1, 2; 3, 4]
    rom[0x40..0x44].copy_from_slice(&[1, 2, 3, 4]);

    open_rom_document_bytes_inner(Some("doc-a"), Some("Master.bin"), None, &rom, &state).unwrap();
    let master = make_map("m", "Fuel B1", 0x10, 2, 2);
    let slave_delta = make_map("sd", "Fuel B2 Delta", 0x20, 2, 2);
    let slave_pct = make_map("sp", "Fuel B3 Pct", 0x30, 2, 2);
    let slave_abs = make_map("sa", "Fuel B4 Abs", 0x40, 2, 2);

    // Master (0,0) 10 -> 15 (+5, +50%)
    let out = patch_coupled_map_cells_inner(
        &master,
        &[CellWriteInput {
            row: 0,
            col: 0,
            value: 15.0,
        }],
        &[
            CoupledSlaveInput {
                map_def: slave_delta.clone(),
                mode: MapCouplingModeInput::Delta,
            },
            CoupledSlaveInput {
                map_def: slave_pct.clone(),
                mode: MapCouplingModeInput::Percent,
            },
            CoupledSlaveInput {
                map_def: slave_abs.clone(),
                mode: MapCouplingModeInput::Absolute,
            },
        ],
        None,
        &state,
    )
    .unwrap();
    assert_eq!(out.undo.undo_count, 1);
    assert_eq!(extract_map_matrix_inner(&master, &state).unwrap()[0][0], 15.0);
    assert_eq!(
        extract_map_matrix_inner(&slave_delta, &state).unwrap()[0][0],
        20.0
    );
    assert_eq!(
        extract_map_matrix_inner(&slave_pct, &state).unwrap()[0][0],
        30.0
    );
    assert_eq!(
        extract_map_matrix_inner(&slave_abs, &state).unwrap()[0][0],
        15.0
    );

    // Dimension mismatch fails atomically without mutating ROM.
    let bad_slave = make_map("bad", "Bad", 0x50, 3, 2);
    let err = patch_coupled_map_cells_inner(
        &master,
        &[CellWriteInput {
            row: 0,
            col: 1,
            value: 50.0,
        }],
        &[CoupledSlaveInput {
            map_def: bad_slave,
            mode: MapCouplingModeInput::Absolute,
        }],
        None,
        &state,
    )
    .unwrap_err();
    assert!(err.contains("do not match"));
    assert_eq!(extract_map_matrix_inner(&master, &state).unwrap()[0][1], 20.0);

    // Single undo reverts master AND all 3 coupled slaves cleanly.
    let undo_out = undo_rom_edit_inner(&state).unwrap();
    assert!(undo_out.applied);
    assert_eq!(extract_map_matrix_inner(&master, &state).unwrap()[0][0], 10.0);
    assert_eq!(
        extract_map_matrix_inner(&slave_delta, &state).unwrap()[0][0],
        15.0
    );
    assert_eq!(
        extract_map_matrix_inner(&slave_pct, &state).unwrap()[0][0],
        20.0
    );
    assert_eq!(
        extract_map_matrix_inner(&slave_abs, &state).unwrap()[0][0],
        1.0
    );
}

#[test]
fn project_snapshots_and_kiviproj_bundle_round_trip() {
    let state = AppState::default();
    let rom = vec![10u8; 128];
    open_rom_document_bytes_inner(Some("orig-doc"), Some("CivicStock.bin"), None, &rom, &state)
        .unwrap();
    let fuel = make_map("fuel", "Main Fuel", 0x10, 2, 2);
    sync_workspace_maps_inner(vec![fuel.clone()], &state).unwrap();

    // Stage 1 edit & commit
    patch_map_cells_inner(
        &fuel,
        &[CellWriteInput {
            row: 0,
            col: 0,
            value: 25.0,
        }],
        None,
        &state,
    )
    .unwrap();
    let s1 = project_commit_snapshot_inner("Stage 1", &state).unwrap();
    assert_eq!(s1.commit.id, 1);
    assert_eq!(s1.commit.delta_count, 1);

    // Stage 2 edit & commit
    patch_map_cells_inner(
        &fuel,
        &[CellWriteInput {
            row: 1,
            col: 1,
            value: 44.0,
        }],
        None,
        &state,
    )
    .unwrap();
    let s2 = project_commit_snapshot_inner("Stage 2", &state).unwrap();
    assert_eq!(s2.commit.id, 2);
    assert_eq!(project_list_snapshots_inner(&state).unwrap().len(), 2);

    // Checkout Stage 1 & verify single undo restores Stage 2
    let co = project_checkout_snapshot_inner(1, &state).unwrap();
    assert_eq!(co.checked_out_id, 1);
    let mat_s1 = extract_map_matrix_inner(&fuel, &state).unwrap();
    assert_eq!(mat_s1[0][0], 25.0);
    assert_eq!(mat_s1[1][1], 10.0);

    undo_rom_edit_inner(&state).unwrap();
    let mat_restored_s2 = extract_map_matrix_inner(&fuel, &state).unwrap();
    assert_eq!(mat_restored_s2[1][1], 44.0);

    // Export .kiviproj & import into fresh AppState
    let links = vec![CoupledLinkRecord {
        id: "fuel=>ign".to_string(),
        master_map_id: "fuel".to_string(),
        slave_map_id: "ign".to_string(),
        mode: "delta".to_string(),
    }];
    let json = export_kiviproj_bundle_inner(Some("CivicTune"), links, &state).unwrap();

    let fresh_state = AppState::default();
    let imported = import_kiviproj_bundle_inner(&json, &fresh_state).unwrap();
    assert_eq!(imported.commits.len(), 2);
    assert_eq!(imported.maps.len(), 1);
    assert_eq!(imported.coupled_links.len(), 1);
    let loaded_mat = extract_map_matrix_inner(&fuel, &fresh_state).unwrap();
    assert_eq!(loaded_mat[0][0], 25.0);
    assert_eq!(loaded_mat[1][1], 44.0);

    // Checkout Original Baseline in imported project
    project_checkout_snapshot_inner(0, &fresh_state).unwrap();
    let stock_mat = extract_map_matrix_inner(&fuel, &fresh_state).unwrap();
    assert_eq!(stock_mat[0][0], 10.0);
    assert_eq!(stock_mat[1][1], 10.0);

    // Corrupt commit address rejected cleanly without modifying workspace
    let mut bad_val: serde_json::Value = serde_json::from_str(&json).unwrap();
    bad_val["commits"][0]["deltas"][0]["address"] = serde_json::json!(9_999_999);
    let bad_json = serde_json::to_string(&bad_val).unwrap();
    assert!(import_kiviproj_bundle_inner(&bad_json, &fresh_state).is_err());
}

#[test]
fn multi_rom_extract_and_copy_cells_work_atomically() {
    let state = AppState::default();
    let mut stock = vec![10u8; 128];
    let mut stage1 = vec![20u8; 128];
    let mut race = vec![30u8; 128];
    stock[0x10] = 12;
    stage1[0x10] = 24;
    race[0x10] = 48;
    race[0x13] = 55;

    open_rom_document_bytes_inner(Some("stock"), Some("Stock.bin"), None, &stock, &state).unwrap();
    open_rom_document_bytes_inner(Some("stage1"), Some("Stage1.bin"), None, &stage1, &state)
        .unwrap();
    open_rom_document_bytes_inner(Some("race"), Some("Race.bin"), None, &race, &state).unwrap();

    // Switch back to Stock as active target while extracting Stage1 & Race
    let fuel = make_map("fuel", "Fuel", 0x10, 2, 2);
    kivituner::commands::window_io::switch_rom_document_inner("stock", &state).unwrap();
    let stage1_mat = extract_map_from_document_inner("stage1", &fuel, &state).unwrap();
    let race_mat = extract_map_from_document_inner("race", &fuel, &state).unwrap();
    assert_eq!(stage1_mat[0][0], 24.0);
    assert_eq!(race_mat[0][0], 48.0);
    assert_eq!(race_mat[1][1], 55.0);

    // Copy only (1, 1) from Race -> Stock
    copy_map_cells_from_document_inner("race", &fuel, &fuel, Some(&[(1, 1)]), None, &state)
        .unwrap();
    let after_copy = extract_map_matrix_inner(&fuel, &state).unwrap();
    assert_eq!(after_copy[0][0], 12.0);
    assert_eq!(after_copy[1][1], 55.0);

    undo_rom_edit_inner(&state).unwrap();
    let after_undo = extract_map_matrix_inner(&fuel, &state).unwrap();
    assert_eq!(after_undo[1][1], 10.0);
}

#[test]
fn xdf_dalink_round_trips_and_z_histogram_computes_stats() {
    let xml = r#"
<XDFFORMAT version="1.70">
  <XDFHEADER>
    <BASEOFFSET offset="0" subtract="0" />
    <CATEGORY index="0" name="Fuel" />
  </XDFHEADER>
  <XDFTABLE uniqueid="0x100" flags="0x0">
    <title>VE Table</title>
    <CATEGORYMEM index="0" category="1" />
    <DALINK objid="0x5500" />
    <XDFAXIS id="x">
      <DALINK objid="0x4200" />
      <indexcount>2</indexcount>
      <LABEL index="0" value="40" />
      <LABEL index="1" value="80" />
      <MATH equation="X"><VAR id="X" /></MATH>
    </XDFAXIS>
    <XDFAXIS id="y">
      <indexcount>2</indexcount>
      <LABEL index="0" value="1000" />
      <LABEL index="1" value="2000" />
      <MATH equation="X"><VAR id="X" /></MATH>
    </XDFAXIS>
    <XDFAXIS id="z">
      <EMBEDDEDDATA mmedaddress="0x10" mmedelementsizebits="8" mmedtypeflags="0x0" mmedrowcount="2" mmedcolcount="2" />
      <MATH equation="X"><VAR id="X" /></MATH>
    </XDFAXIS>
  </XDFTABLE>
</XDFFORMAT>
"#;
    let defs = parse_xdf_full(xml).unwrap();
    assert_eq!(defs.maps.len(), 1);
    assert_eq!(defs.maps[0].da_link_id.as_deref(), Some("0x5500"));
    assert_eq!(
        defs.maps[0]
            .x_axis
            .as_ref()
            .and_then(|a| a.da_link_id.as_deref()),
        Some("0x4200")
    );

    let exported = export_xdf_definitions(&defs, "DA Link Test");
    let reparsed = parse_xdf_full(&exported).unwrap();
    assert_eq!(reparsed.maps[0].da_link_id.as_deref(), Some("0x5500"));
    assert_eq!(
        reparsed.maps[0]
            .x_axis
            .as_ref()
            .and_then(|a| a.da_link_id.as_deref()),
        Some("0x4200")
    );

    let target = vec![vec![14.0, 13.0], vec![13.5, 12.5]];
    let hist = compute_z_histogram_inner(
        vec![1000.0, 2000.0],
        vec![40.0, 80.0],
        &[
            (1020.0, 42.0, 14.2),
            (1050.0, 38.0, 14.6),
            (1990.0, 81.0, 12.0),
        ],
        Some(&target),
    )
    .unwrap();
    assert_eq!(hist.total_samples, 3);
    let c00 = hist
        .cells
        .iter()
        .find(|c| c.row == 0 && c.col == 0)
        .unwrap();
    assert_eq!(c00.hits, 2);
    assert!((c00.min - 14.2).abs() < 1e-6);
    assert!((c00.max - 14.6).abs() < 1e-6);
    assert!((c00.mean - 14.4).abs() < 1e-6);
    assert!((c00.delta.unwrap() - 0.4).abs() < 1e-6);
}
