use kivi_core::hash::compute_hashes;
use kivi_core::types::{DType, Endian};
use kivi_defs::model::{AxisDef, AxisSource, MapDef, MapKind, MathVarDef, Scaling, ScopedEquation};
use kivituner::commands::{
    extract_map_matrix_inner, extract_map_raw_matrix_inner, interpolate_map_at_inner,
    load_bin_data_inner, load_xdf_workspace_inner, patch_map_cells_inner,
    patch_map_raw_cells_inner, revert_map_cells_to_original_inner, save_bin_data_inner,
    CellWriteInput,
};
use kivituner::AppState;

#[test]
fn wave1_load_xdf_workspace_hydrates_16000_rpm_and_interpolates() {
    let xdf = r#"
    <XDFFORMAT version="1.70">
      <XDFHEADER>
        <CATEGORY index="0" name="Ignition" />
      </XDFHEADER>
      <XDFTABLE uniqueid="0x1">
        <title>Ign Timing 16K</title>
        <CATEGORYMEM index="0" category="1" />
        <XDFAXIS id="x">
          <embedinfo type="1" />
          <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedtypeflags="0x02" mmedrowcount="1" mmedcolcount="4" />
          <decimalpl>0</decimalpl>
          <units>RPM</units>
          <MATH equation="X" />
        </XDFAXIS>
        <XDFAXIS id="y">
          <embedinfo type="1" />
          <EMBEDDEDDATA mmedaddress="0x50" mmedelementsizebits="8" mmedrowcount="1" mmedcolcount="2" />
          <decimalpl>0</decimalpl>
          <units>kPa</units>
          <MATH equation="X" />
        </XDFAXIS>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x100" mmedelementsizebits="8" mmedrowcount="2" mmedcolcount="4" />
          <decimalpl>1</decimalpl>
          <MATH equation="X * 0.5" />
        </XDFAXIS>
      </XDFTABLE>
      <XDFCONSTANT uniqueid="0x2">
        <title>Rev Limit</title>
        <CATEGORYMEM index="0" category="1" />
        <EMBEDDEDDATA mmedaddress="0x200" mmedelementsizebits="16" mmedtypeflags="0x02" />
        <MATH equation="1875000 / X" />
      </XDFCONSTANT>
    </XDFFORMAT>"#;

    let mut rom = vec![0u8; 1024];
    for (i, rpm) in [4000u16, 8000, 12000, 16000].iter().enumerate() {
        rom[0x40 + i * 2..0x40 + i * 2 + 2].copy_from_slice(&rpm.to_le_bytes());
    }
    rom[0x50] = 20;
    rom[0x51] = 80;
    // Ignition cells at 0x100 (raw * 0.5): row 0 = [20, 40, 60, 80] => [10, 20, 30, 40]
    rom[0x100..0x104].copy_from_slice(&[20, 40, 60, 80]);
    rom[0x104..0x108].copy_from_slice(&[40, 60, 80, 100]);

    let state = AppState::default();
    load_bin_data_inner(&rom, &state).expect("load rom");
    let ws = load_xdf_workspace_inner(xdf, &state).expect("load workspace");
    assert_eq!(ws.maps.len(), 2);
    assert_eq!(ws.maps[0].kind, MapKind::Table);
    assert_eq!(ws.maps[1].kind, MapKind::Constant);
    let x_ax = ws.maps[0].x_axis.as_ref().unwrap();
    assert_eq!(x_ax.source, AxisSource::InternalPure);
    assert_eq!(x_ax.values, vec![4000.0, 8000.0, 12000.0, 16000.0]);
    assert_eq!(x_ax.labels, vec!["4000", "8000", "12000", "16000"]);

    let interp = interpolate_map_at_inner(&ws.maps[0].id, 14000.0, 20.0, &state)
        .expect("interpolate at 14000 RPM");
    // Midpoint between 12000 RPM (30 deg) and 16000 RPM (40 deg) = 35.0 deg
    assert!((interp.value - 35.0).abs() < 1e-6);
}

#[test]
fn wave1_raw_patch_and_byte_exact_stock_revert_with_lossy_scaling() {
    let mut rom = vec![0xAAu8; 512];
    // 2x2 u8 map at 0x80 with lossy X * 0.3 scaling
    rom[0x80..0x84].copy_from_slice(&[11, 22, 33, 44]);
    let stock_hashes = compute_hashes(&rom);

    let map = MapDef {
        id: "lossy".to_string(),
        name: "Lossy Fuel".to_string(),
        address: 0x80,
        rows: 2,
        cols: 2,
        dtype: DType::U8,
        endian: Endian::Big,
        scaling: Scaling {
            equation: "X * 0.3".to_string(),
            unit: "ms".to_string(),
            decimals: 1,
        },
        ..Default::default()
    };

    let state = AppState::default();
    load_bin_data_inner(&rom, &state).expect("load rom");

    // Patch raw cell (0, 1) cleanly without disturbing neighbors
    patch_map_raw_cells_inner(
        &map,
        &[CellWriteInput { row: 0, col: 1, value: 99.0 }],
        Some("Raw cell edit"),
        &state,
    )
    .expect("patch raw");

    let raw_mat = extract_map_raw_matrix_inner(&map, &state).expect("extract raw");
    assert_eq!(raw_mat, vec![vec![11.0, 99.0], vec![33.0, 44.0]]);

    // Also modify (1, 0) via scaled edit
    patch_map_cells_inner(
        &map,
        &[CellWriteInput { row: 1, col: 0, value: 15.0 }],
        Some("Scaled edit"),
        &state,
    )
    .expect("patch scaled");

    // Partial byte-exact revert on (0, 1) leaves (1, 0) modified
    revert_map_cells_to_original_inner(&map, Some(&[(0, 1)]), None, &state).expect("partial revert");
    let mid_bytes = save_bin_data_inner(&state).expect("save mid");
    assert_eq!(mid_bytes[0x81], 22);
    assert_eq!(mid_bytes[0x82], 50);

    // Full byte-exact revert restores exact SHA-256 baseline with 0 quantization drift
    let full = revert_map_cells_to_original_inner(&map, None, None, &state).expect("full revert");
    assert_eq!(full.hashes.sha256, stock_hashes.sha256);
}

#[test]
fn wave1_scoped_math_and_var_table_reads_and_writes() {
    let mut rom = vec![0u8; 256];
    rom[0x20] = 4; // VAR A = 4
    rom[0x40] = 10;
    rom[0x41] = 5;

    let map = MapDef {
        id: "scoped".to_string(),
        name: "Scoped Table".to_string(),
        address: 0x40,
        rows: 1,
        cols: 2,
        dtype: DType::U8,
        endian: Endian::Big,
        scaling: Scaling {
            equation: "X * 2".to_string(),
            unit: "ms".to_string(),
            decimals: 1,
        },
        x_axis: Some(AxisDef::default()),
        cell_equations: vec![ScopedEquation {
            row: Some(0),
            col: Some(1),
            equation: "X * A".to_string(),
        }],
        math_vars: vec![MathVarDef {
            id: "A".to_string(),
            kind: "address".to_string(),
            address: Some(0x20),
            size_bits: 8,
            flags: 0,
            link_id: None,
        }],
        ..Default::default()
    };

    let state = AppState::default();
    load_bin_data_inner(&rom, &state).expect("load");
    let matrix = extract_map_matrix_inner(&map, &state).expect("extract");
    assert_eq!(matrix, vec![vec![20.0, 20.0]]); // 10*2=20, 5*A(4)=20

    patch_map_cells_inner(
        &map,
        &[CellWriteInput { row: 0, col: 1, value: 32.0 }],
        None,
        &state,
    )
    .expect("write");
    let raw = extract_map_raw_matrix_inner(&map, &state).expect("raw");
    assert_eq!(raw, vec![vec![10.0, 8.0]]); // 32 / A(4) = 8, (0,0) untouched
}
