use kivi_checksum::xdf_checksum::XdfChecksumSpec;
use kivi_core::types::{DType, Endian};
use kivi_defs::model::{
    ConstantDef, Definitions, FlagDef, MapDef, PatchDef, PatchEntryDef, Scaling,
};
use kivi_defs::patch::PatchStatus;
use kivi_defs::xdf_export::export_xdf_definitions;
use kivituner::commands::{
    apply_xdf_patch_inner, get_rom_delta_ledger_inner, import_a2l_definitions_inner,
    import_damos_definitions_inner, import_ols_project_inner, inspect_xdf_patches_inner,
    load_bin_data_inner, patch_rom_bytes_inner, read_original_rom_window_inner, redo_rom_edit_inner,
    repair_xdf_checksum_specs_inner, undo_rom_edit_inner, verify_xdf_checksum_specs_inner, AppState,
    ByteWriteInput,
};

#[test]
fn wave2_workspace_xdf_checksums_and_patches_with_undo() {
    let mut rom = vec![0u8; 256];
    for (i, slot) in rom.iter_mut().enumerate().take(254) {
        *slot = (i & 0xFF) as u8;
    }
    rom[0x20..0x24].copy_from_slice(&[0x11, 0x22, 0x33, 0x44]);

    let state = AppState::default();
    load_bin_data_inner(&rom, &state).expect("load rom");

    let patch = PatchDef {
        id: "p_lim".to_string(),
        name: "Limiter Delete".to_string(),
        category: "Limiters".to_string(),
        description: "Test".to_string(),
        entries: vec![PatchEntryDef {
            name: "E1".to_string(),
            address: 0x20,
            patch_data: vec![0xAA, 0xBB, 0xCC, 0xDD],
            base_data: vec![0x11, 0x22, 0x33, 0x44],
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        inspect_xdf_patches_inner(std::slice::from_ref(&patch), None, &state).unwrap(),
        vec![PatchStatus::Original]
    );

    let applied = apply_xdf_patch_inner(None, &patch, false, &state).unwrap();
    assert_eq!(applied.status_after, PatchStatus::Applied);
    assert_eq!(
        inspect_xdf_patches_inner(std::slice::from_ref(&patch), None, &state).unwrap(),
        vec![PatchStatus::Applied]
    );

    let cs_spec = XdfChecksumSpec {
        id: "cs1".to_string(),
        name: "16b LE Sum".to_string(),
        start_address: 0,
        end_address: 255,
        store_address: 254,
        data_bits: 8,
        sum_bits: 16,
        little_endian: true,
        calculation_method: "0x0".to_string(),
        ..Default::default()
    };
    let stale = verify_xdf_checksum_specs_inner(std::slice::from_ref(&cs_spec), None, &state).unwrap();
    assert!(!stale[0].ok);

    let repaired =
        repair_xdf_checksum_specs_inner(std::slice::from_ref(&cs_spec), true, None, &state)
            .unwrap();
    assert!(repaired.results[0].ok);

    // Undo repair -> stale checksum restored
    assert!(undo_rom_edit_inner(&state).unwrap().applied);
    let after_undo =
        verify_xdf_checksum_specs_inner(std::slice::from_ref(&cs_spec), None, &state).unwrap();
    assert!(!after_undo[0].ok);

    // Redo repair -> checksum valid again
    assert!(redo_rom_edit_inner(&state).unwrap().applied);
    let after_redo =
        verify_xdf_checksum_specs_inner(std::slice::from_ref(&cs_spec), None, &state).unwrap();
    assert!(after_redo[0].ok);

    // Revert patch cleanly
    let reverted = apply_xdf_patch_inner(None, &patch, true, &state).unwrap();
    assert_eq!(reverted.status_after, PatchStatus::Original);
}

#[test]
fn wave2_delta_ledger_and_original_window_stream_stock_and_modified() {
    let rom = vec![0x42u8; 128];
    let state = AppState::default();
    load_bin_data_inner(&rom, &state).expect("load rom");

    let empty_ledger = get_rom_delta_ledger_inner(12, &state).unwrap();
    assert_eq!(empty_ledger.total_changed_bytes, 0);
    assert!(empty_ledger.clusters.is_empty());

    patch_rom_bytes_inner(
        &[ByteWriteInput {
            offset: 0x10,
            bytes: vec![0x99],
        }],
        Some("Edit 1"),
        &state,
    )
    .unwrap();
    patch_rom_bytes_inner(
        &[ByteWriteInput {
            offset: 0x50,
            bytes: vec![0x77],
        }],
        Some("Edit 2"),
        &state,
    )
    .unwrap();

    let orig_slice = read_original_rom_window_inner(0x10, 8, &state).unwrap();
    assert_eq!(orig_slice, vec![0x42u8; 8]);

    let ledger = get_rom_delta_ledger_inner(12, &state).unwrap();
    assert_eq!(ledger.total_changed_bytes, 2);
    assert_eq!(ledger.total_cluster_count, 2);
    assert_eq!(ledger.clusters.len(), 2);
    assert!(!ledger.truncated);
    assert_eq!(ledger.clusters[0].start, 0x10);
    assert_eq!(ledger.clusters[1].start, 0x50);

    undo_rom_edit_inner(&state).unwrap();
    undo_rom_edit_inner(&state).unwrap();
    assert_eq!(get_rom_delta_ledger_inner(12, &state).unwrap().total_changed_bytes, 0);
}

#[test]
fn wave2_import_a2l_damos_ols_without_caps_and_export_constants_flags() {
    let mut rom = vec![0u8; 4096];
    for (i, rpm_raw) in [4000u16, 32000, 48000, 64000].into_iter().enumerate() {
        let off = 0x100 + i * 2;
        rom[off..off + 2].copy_from_slice(&rpm_raw.to_le_bytes());
    }
    let state = AppState::default();
    load_bin_data_inner(&rom, &state).expect("load rom");

    // A2L with 220 entries (>200) + RAT_FUNC RPM axis
    let mut a2l = String::from(
        r#"
    /begin MOD_COMMON "" BYTE_ORDER MSB_LAST /end MOD_COMMON
    /begin COMPU_METHOD nmot "" RAT_FUNC "%6.1" "rpm" COEFFS 0 1 0 0 0 0.25 /end COMPU_METHOD
    /begin COMPU_METHOD inv "" RAT_FUNC "%6.1" "rpm" COEFFS 0 0 1875000 0 1 0 /end COMPU_METHOD
    /begin RECORD_LAYOUT RL_U16 FNC_VALUES 1 UWORD ROW_DIR DIRECT AXIS_PTS_X 2 UWORD INDEX_INCR DIRECT /end RECORD_LAYOUT
    /begin AXIS_PTS RPM_AX "" 0x100 rpm RL_U16 0.0 nmot 4 0.0 16000.0 /end AXIS_PTS
    "#,
    );
    for idx in 0..220usize {
        let addr = 0x200 + idx * 8;
        a2l.push_str(&format!(
            r#"/begin CHARACTERISTIC C_{idx} "" CURVE 0x{addr:X} RL_U16 0.0 inv 0.0 16000.0
            /begin AXIS_DESCR COM_AXIS RPM nmot 4 0.0 16000.0 AXIS_PTS_REF RPM_AX /end AXIS_DESCR
            /end CHARACTERISTIC
            "#
        ));
    }
    let a2l_maps = import_a2l_definitions_inner(&a2l, None, false, &state).unwrap();
    assert_eq!(a2l_maps.len(), 220, "must import all 220 A2L maps without 200 cap");
    assert_eq!(
        a2l_maps[0].x_axis.as_ref().unwrap().values,
        vec![1000.0, 8000.0, 12000.0, 16000.0]
    );

    // DAMOS with /REG+/REP and SST
    let dam = r#"*** DAM Wave 2 ***
169, /REG, nmot_uw_q0p25, {}, 6, 0, {rpm}, 1, 5, 0, 16383.75
/REP, 1, 0, 0, 0.25, 0, 0;
10, /SPZ, SST_RPM, {}, 6, $100, $100
/SPW, 169, 2, 0, 16383.75
/FKX, 4, 0, 0
/ABL, 2;
20, /SPZ, FUEL_W2, {}, 7, $300, $300
/SPW, 169, 2, 0, 16383.75
/SPX, 169, 2, 0, 16383.75, 10
/FKX, 0, 0, 0
/ABL, 2;
"#;
    let dam_maps = import_damos_definitions_inner(dam, None, false, &state).unwrap();
    assert_eq!(dam_maps.len(), 1);
    assert_eq!(
        dam_maps[0].x_axis.as_ref().unwrap().values,
        vec![1000.0, 8000.0, 12000.0, 16000.0]
    );

    // Synthetic OLS v100 with 1 legacy image -> import_ols_project_inner loads ROM
    let mut ols = vec![0u8; 0x300];
    ols[0..4].copy_from_slice(&0x0000_000Bu32.to_le_bytes());
    ols[4..15].copy_from_slice(&[
        0x57, 0x69, 0x6E, 0x4F, 0x4C, 0x53, 0x20, 0x46, 0x69, 0x6C, 0x65,
    ]);
    ols[0x10..0x14].copy_from_slice(&100u32.to_le_bytes());
    let ols_len = ols.len() as u32;
    ols[0x14..0x18].copy_from_slice(&ols_len.to_le_bytes());
    // Legacy segment header at 0x100: nver-1=0, vstart=16, vrec=128, M1=0x42007899
    ols[0x100..0x104].copy_from_slice(&0u32.to_le_bytes());
    ols[0x104..0x108].copy_from_slice(&16u32.to_le_bytes());
    ols[0x108..0x10C].copy_from_slice(&128u32.to_le_bytes());
    ols[0x10C..0x110].copy_from_slice(&0x4200_7899u32.to_le_bytes());
    ols[0x120..0x1A0].fill(0x5A);

    let ols_out = import_ols_project_inner(&ols, Some(0), true, true, &state).unwrap();
    assert_eq!(ols_out.loaded_rom_len, Some(128));
    assert_eq!(ols_out.summary.versions.len(), 1);

    // Export constants and flags natively via Definitions
    let exp_defs = Definitions {
        maps: vec![MapDef {
            id: "m1".to_string(),
            name: "MainMap".to_string(),
            category: "Fuel".to_string(),
            address: 0x10,
            rows: 2,
            cols: 2,
            dtype: DType::U16,
            endian: Endian::Little,
            scaling: Scaling::default(),
            ..Default::default()
        }],
        constants: vec![ConstantDef {
            id: "c1".to_string(),
            name: "RevLimit".to_string(),
            category: "Limiters".to_string(),
            address: 0x20,
            dtype: DType::U16,
            endian: Endian::Little,
            scaling: Scaling {
                equation: "X * 0.25".to_string(),
                unit: "RPM".to_string(),
                decimals: 0,
            },
            ..Default::default()
        }],
        flags: vec![FlagDef {
            id: "f1".to_string(),
            name: "ImmoEnable".to_string(),
            category: "Flags".to_string(),
            address: 0x30,
            dtype: DType::U8,
            mask: 0x04,
            endian: Endian::Little,
            ..Default::default()
        }],
        ..Default::default()
    };
    let xdf_out = export_xdf_definitions(&exp_defs, "Wave2 Export");
    assert!(xdf_out.contains("<XDFCONSTANT"));
    assert!(xdf_out.contains("<XDFFLAG"));
}
