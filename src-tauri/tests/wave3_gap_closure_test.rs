use kivi_core::types::{DType, Endian};
use kivi_defs::model::{MapDef, Scaling};
use kivituner::commands::{
    export_ecu_xml_inner, load_bin_data_inner, merge_partial_read_inner,
    search_rom_masked_pattern_inner, AppState,
};
use kivituner::toolkit::compute_z_histogram_inner;

#[test]
fn z_histogram_ascending_descending_and_midpoint_ties_match_contract() {
    // Ascending axes: midpoint 1500.0 between [1000, 2000] goes to lower index 0
    let asc = compute_z_histogram_inner(
        vec![1000.0, 2000.0, 3000.0],
        vec![40.0, 80.0],
        &[(1500.0, 40.0, 14.2), (2600.0, 75.0, 12.8)],
        None,
    )
    .expect("asc histogram");
    assert_eq!(asc.total_samples, 2);
    assert!(asc.cells.iter().any(|c| c.row == 0 && c.col == 0 && c.hits == 1));
    assert!(asc.cells.iter().any(|c| c.row == 2 && c.col == 1 && c.hits == 1));

    // Descending axes: must still map to nearest breakpoint
    let desc = compute_z_histogram_inner(
        vec![3000.0, 2000.0, 1000.0],
        vec![80.0, 40.0],
        &[(1200.0, 42.0, 14.5), (2900.0, 78.0, 13.1)],
        None,
    )
    .expect("desc histogram");
    assert!(desc.cells.iter().any(|c| c.row == 2 && c.col == 1 && c.hits == 1));
    assert!(desc.cells.iter().any(|c| c.row == 0 && c.col == 0 && c.hits == 1));
}

#[test]
fn search_rom_masked_pattern_handles_wildcards_chunk_boundaries_and_preserves_rom() {
    let state = AppState::default();
    let mut rom = vec![0x00u8; 70_000];
    // Regular hit
    rom[0x120..0x124].copy_from_slice(&[0xDE, 0x11, 0xAD, 0xEF]);
    // Hit straddling CHUNK_BYTES (65_536) boundary
    rom[65_534..65_538].copy_from_slice(&[0xDE, 0x99, 0xAD, 0xEF]);

    load_bin_data_inner(&rom, &state).expect("load rom");
    let before = state
        .memory
        .lock()
        .unwrap()
        .as_ref()
        .unwrap()
        .hashes()
        .clone();

    let hits = search_rom_masked_pattern_inner("DE ?? AD EF", 0, 512, &state).expect("masked search");
    assert_eq!(hits.offsets, vec![0x120, 65_534]);
    assert!(!hits.truncated);
    assert_eq!(hits.total_len, 70_000);

    // Invalid hex pattern must reject explicitly
    assert!(search_rom_masked_pattern_inner("ZZ ??", 0, 512, &state).is_err());

    let after = state
        .memory
        .lock()
        .unwrap()
        .as_ref()
        .unwrap()
        .hashes()
        .clone();
    assert_eq!(before, after);
}

#[test]
fn merge_partial_read_validates_bounds_and_never_mutates_active_rom() {
    let state = AppState::default();
    let active = vec![0xAAu8; 64];
    load_bin_data_inner(&active, &state).expect("load rom");
    let hash_before = state
        .memory
        .lock()
        .unwrap()
        .as_ref()
        .unwrap()
        .hashes()
        .clone();

    // Blank 0xFF merge
    let blank_merged =
        merge_partial_read_inner(false, 64, 0x8000_0000, 0x8000_0010, &[0x11, 0x22], &state)
            .expect("blank merge");
    assert_eq!(&blank_merged[0..16], &[0xFF; 16]);
    assert_eq!(&blank_merged[16..18], &[0x11, 0x22]);

    // Active ROM base merge (read-only on AppState)
    let active_merged =
        merge_partial_read_inner(true, 64, 0x8000_0000, 0x8000_0020, &[0x33, 0x44], &state)
            .expect("active base merge");
    assert_eq!(&active_merged[0..32], &[0xAA; 32]);
    assert_eq!(&active_merged[32..34], &[0x33, 0x44]);

    // Reject below-base and overflow
    assert!(
        merge_partial_read_inner(false, 64, 0x8000_0100, 0x8000_0010, &[0x11], &state).is_err()
    );
    assert!(
        merge_partial_read_inner(false, 64, 0x8000_0000, 0x8000_003F, &[0x11, 0x22], &state)
            .is_err()
    );
    assert!(
        merge_partial_read_inner(true, 128, 0x8000_0000, 0x8000_0000, &[0x11], &state).is_err()
    );

    let hash_after = state
        .memory
        .lock()
        .unwrap()
        .as_ref()
        .unwrap()
        .hashes()
        .clone();
    assert_eq!(hash_before, hash_after);
}

#[test]
fn export_ecu_xml_escapes_special_characters_safely() {
    let state = AppState::default();
    let maps = vec![MapDef {
        id: "m1".to_string(),
        name: "Fuel <Main> & \"Test\"".to_string(),
        category: "Cat & <Tag>".to_string(),
        address: 0x1000,
        rows: 4,
        cols: 4,
        dtype: DType::U16,
        endian: Endian::Little,
        scaling: Scaling {
            equation: "X*0.5 & 1".to_string(),
            unit: "AFR <14>".to_string(),
            decimals: 2,
        },
        ..Default::default()
    }];

    let xml = export_ecu_xml_inner("ECU <01> & \"A\"", Some(maps), &state).expect("export xml");
    assert!(xml.contains("&lt;01&gt; &amp; &quot;A&quot;"));
    assert!(xml.contains("Fuel &lt;Main&gt; &amp; &quot;Test&quot;"));
    assert!(xml.contains("Cat &amp; &lt;Tag&gt;"));
    assert!(!xml.contains("<script>"));
    assert!(!xml.contains("Fuel <Main>"));
}
