use kivi_core::types::{DType, Endian};
use kivi_defs::map_ops::{CellSelection, RegionInterpAxes, RegionInterpMode, RegionInterpOptions};
use kivi_defs::model::{AxisDef, AxisProvenance, AxisSource, MapDef, MapKind, Scaling};
use kivituner::commands::{
    interpolate_map_region_inner, load_bin_data_inner, patch_map_axis_and_resample_inner,
    read_rom_window_inner, redo_rom_edit_inner, undo_rom_edit_inner, AppState,
};

fn build_wave3_test_map() -> MapDef {
    MapDef {
        id: "wave3_fuel".to_string(),
        name: "Wave 3 Fuel".to_string(),
        category: "Fuel".to_string(),
        kind: MapKind::Table,
        address: 0x40,
        rows: 2,
        cols: 4,
        dtype: DType::U16,
        endian: Endian::Little,
        scaling: Scaling {
            equation: "X * 0.5".to_string(),
            unit: "%".to_string(),
            decimals: 1,
        },
        x_axis: Some(AxisDef {
            address: 0x10,
            length: 4,
            dtype: DType::U16,
            endian: Endian::Little,
            scaling: Scaling {
                equation: "X * 0.25".to_string(),
                unit: "RPM".to_string(),
                decimals: 0,
            },
            source: AxisSource::InternalPure,
            provenance: AxisProvenance::RomBacked,
            ..Default::default()
        }),
        y_axis: Some(AxisDef {
            address: 0x20,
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
    }
}

fn read_u16_le(slice: &[u8]) -> Vec<u16> {
    slice
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect()
}

#[test]
fn wave3_patch_map_axis_and_resample_ascending_and_descending_with_atomic_undo() {
    let mut rom = vec![0u8; 512];
    // X axis raw values at 0x10 (X * 0.25 -> [4000, 8000, 12000, 16000] RPM)
    for (i, raw) in [16000u16, 32000, 48000, 64000].into_iter().enumerate() {
        let off = 0x10 + i * 2;
        rom[off..off + 2].copy_from_slice(&raw.to_le_bytes());
    }
    // Y axis raw values at 0x20 ([100, 200] kPa)
    rom[0x20..0x22].copy_from_slice(&100u16.to_le_bytes());
    rom[0x22..0x24].copy_from_slice(&200u16.to_le_bytes());
    // 2x4 Z table raw values at 0x40 (X * 0.5 -> row0 [10,20,30,40], row1 [50,60,70,80])
    for (i, raw) in [20u16, 40, 60, 80, 100, 120, 140, 160].into_iter().enumerate() {
        let off = 0x40 + i * 2;
        rom[off..off + 2].copy_from_slice(&raw.to_le_bytes());
    }

    let state = AppState::default();
    load_bin_data_inner(&rom, &state).expect("load rom");
    let map = build_wave3_test_map();
    let orig_axis_bytes = rom[0x10..0x18].to_vec();
    let orig_z_bytes = rom[0x40..0x50].to_vec();

    // Rescale X axis to [2000, 6000, 10000, 14000] with Z resampling
    let outcome = patch_map_axis_and_resample_inner(
        &map,
        "x",
        &[2000.0, 6000.0, 10000.0, 14000.0],
        true,
        None,
        &state,
    )
    .expect("patch X axis and resample Z");
    assert!(outcome.changed_bytes > 0);
    assert_eq!(outcome.undo.undo_count, 1);

    // X axis raw should be scaled * 4: [8000, 24000, 40000, 56000]
    let next_axis_bytes = read_rom_window_inner(0x10, 8, &state).unwrap();
    assert_eq!(read_u16_le(&next_axis_bytes), vec![8000, 24000, 40000, 56000]);

    // Resampled Z row0:
    // 2000 <= 4000 (clamped) -> 10.0 (raw 20)
    // 6000 midpoint(4000..8000) -> 15.0 (raw 30)
    // 10000 midpoint(8000..12000) -> 25.0 (raw 50)
    // 14000 midpoint(12000..16000) -> 35.0 (raw 70)
    let next_z_bytes = read_rom_window_inner(0x40, 16, &state).unwrap();
    assert_eq!(
        read_u16_le(&next_z_bytes),
        vec![20, 30, 50, 70, 100, 110, 130, 150]
    );

    // Single Undo restores BOTH X axis AND Z bytes atomically
    let undone = undo_rom_edit_inner(&state).unwrap();
    assert!(undone.applied);
    assert_eq!(read_rom_window_inner(0x10, 8, &state).unwrap(), orig_axis_bytes);
    assert_eq!(read_rom_window_inner(0x40, 16, &state).unwrap(), orig_z_bytes);

    // Single Redo restores both again
    let redone = redo_rom_edit_inner(&state).unwrap();
    assert!(redone.applied);
    assert_eq!(read_rom_window_inner(0x10, 8, &state).unwrap(), next_axis_bytes);
    assert_eq!(read_rom_window_inner(0x40, 16, &state).unwrap(), next_z_bytes);

    // Descending axis order also resamples cleanly without error
    let desc = patch_map_axis_and_resample_inner(
        &map,
        "x",
        &[14000.0, 10000.0, 6000.0, 2000.0],
        true,
        None,
        &state,
    )
    .expect("descending new axis works");
    assert!(desc.applied_cells >= 4);
}

#[test]
fn wave3_patch_map_axis_rejects_label_axis_and_out_of_bounds() {
    let rom = vec![0u8; 512];
    let state = AppState::default();
    load_bin_data_inner(&rom, &state).expect("load rom");

    let mut label_map = build_wave3_test_map();
    label_map.x_axis.as_mut().unwrap().source = AxisSource::External;
    label_map.x_axis.as_mut().unwrap().provenance = AxisProvenance::Fixed;
    label_map.x_axis.as_mut().unwrap().address = 0;

    let err_label = patch_map_axis_and_resample_inner(
        &label_map,
        "x",
        &[1000.0, 2000.0, 3000.0, 4000.0],
        false,
        None,
        &state,
    )
    .unwrap_err();
    assert!(err_label.contains("label-only"));

    let mut oob_map = build_wave3_test_map();
    oob_map.x_axis.as_mut().unwrap().address = 0x1FC; // only 4 bytes remain, needs 8 bytes
    let err_oob = patch_map_axis_and_resample_inner(
        &oob_map,
        "x",
        &[1000.0, 2000.0, 3000.0, 4000.0],
        false,
        None,
        &state,
    )
    .unwrap_err();
    assert!(err_oob.contains("exceeds ROM length"));
}

#[test]
fn wave3_interpolate_map_region_cubic_and_linear_outer_neighbors() {
    let matrix = vec![
        vec![10.0, 10.0, 10.0, 10.0, 10.0, 10.0],
        vec![10.0, 20.0, 20.0, 20.0, 20.0, 10.0],
        vec![10.0, 20.0, 0.0, 0.0, 40.0, 10.0],
        vec![10.0, 20.0, 0.0, 0.0, 40.0, 10.0],
        vec![10.0, 60.0, 60.0, 60.0, 60.0, 10.0],
        vec![10.0, 10.0, 10.0, 10.0, 10.0, 10.0],
    ];
    let sel = CellSelection {
        row_start: 2,
        row_end: 3,
        col_start: 2,
        col_end: 3,
    };
    let lin = interpolate_map_region_inner(
        &matrix,
        sel,
        RegionInterpOptions {
            mode: RegionInterpMode::Linear,
            axes: RegionInterpAxes::AllFourSides,
            allow_extrapolation: true,
            fallback_all_sides: true,
        },
    )
    .expect("linear outer interpolation");
    assert_eq!(lin.applied_mode, RegionInterpMode::Linear);
    assert!(lin.matrix[2][2] > 20.0 && lin.matrix[2][2] < 40.0);

    let cubic = interpolate_map_region_inner(
        &matrix,
        sel,
        RegionInterpOptions {
            mode: RegionInterpMode::CubicCatmullRom,
            axes: RegionInterpAxes::AllFourSides,
            allow_extrapolation: true,
            fallback_all_sides: true,
        },
    )
    .expect("cubic outer interpolation");
    assert_eq!(cubic.applied_mode, RegionInterpMode::CubicCatmullRom);
    assert!(cubic.matrix[3][3] > 25.0);
}
