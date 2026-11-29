use kivi_core::types::{DType, Endian};
use kivi_defs::model::MapDef;
use kivi_scanner::axis_detector::detect_axes_extended;
use kivi_scanner::similar_maps::discover_twin_map_candidates_in_defs;

#[test]
fn detects_plausible_ieee754_float32_axes_and_ignores_subnormal_noise() {
    let mut rom = vec![0xFFu8; 512];
    // Write 10-point F32 LE load axis at 0x40 (64): 0.25 ..= 2.50
    for i in 0..10usize {
        let val = 0.25f32 * ((i + 1) as f32);
        let off = 0x40 + i * 4;
        rom[off..off + 4].copy_from_slice(&val.to_le_bytes());
    }
    // Write bogus subnormal / tiny monotonic floats at 0x100 (must be filtered out)
    for i in 0..10usize {
        let bits = 1u32 + (i as u32);
        let off = 0x100 + i * 4;
        rom[off..off + 4].copy_from_slice(&bits.to_le_bytes());
    }

    let axes = detect_axes_extended(&rom, 8, 32, 2.0, true);
    assert!(
        axes.iter()
            .any(|a| a.start_addr == 0x40 && a.dtype == DType::F32 && a.endian == Endian::Little && a.length == 10),
        "expected F32 LE axis at 0x40, got {axes:?}"
    );
    assert!(
        !axes.iter().any(|a| a.start_addr == 0x100),
        "subnormal noise at 0x100 must be rejected"
    );
}

#[test]
fn discovers_float32_twin_maps_across_map_definitions() {
    let mut rom = vec![0x00u8; 512];
    // Twin 4x4 f32_le maps at 0x20 and 0x100 (Bank 1 & Bank 2 lambda targets)
    for r in 0..4usize {
        for c in 0..4usize {
            let v1 = 0.80f32 + (r as f32) * 0.04 + (c as f32) * 0.01;
            let v2 = v1 + 0.002f32;
            let idx = r * 4 + c;
            rom[0x20 + idx * 4..0x24 + idx * 4].copy_from_slice(&v1.to_le_bytes());
            rom[0x100 + idx * 4..0x104 + idx * 4].copy_from_slice(&v2.to_le_bytes());
        }
    }

    let defs = vec![
        MapDef {
            name: "Lambda Bank 1".to_string(),
            address: 0x20,
            rows: 4,
            cols: 4,
            dtype: DType::F32,
            endian: Endian::Little,
            ..Default::default()
        },
        MapDef {
            name: "Lambda Bank 2".to_string(),
            address: 0x100,
            rows: 4,
            cols: 4,
            dtype: DType::F32,
            endian: Endian::Little,
            ..Default::default()
        },
    ];

    let groups = discover_twin_map_candidates_in_defs(&rom, &defs, 0.95, 0.05);
    assert_eq!(groups.len(), 1, "expected 1 F32 twin-map group: {groups:?}");
    assert_eq!(groups[0].member_addresses, vec![0x20, 0x100]);
    assert_eq!(groups[0].cell_bits, 32);
}
