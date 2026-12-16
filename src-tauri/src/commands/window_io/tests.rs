use super::*;
use kivi_core::types::{DType, Endian};
use kivi_defs::model::Scaling;

fn sample_map() -> MapDef {
    MapDef {
        id: "fuel".to_string(),
        name: "Fuel Main".to_string(),
        category: "Fuel".to_string(),
        address: 0x10,
        rows: 2,
        cols: 2,
        dtype: DType::U16,
        endian: Endian::Little,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        column_major: false,
        scaling: Scaling {
            equation: "X * 0.5".to_string(),
            unit: "ms".to_string(),
            decimals: 1,
        },
        x_axis: None,
        y_axis: None,
        ..Default::default()
    }
}

#[test]
fn patch_map_cells_and_undo_redo_restore_hashes() {
    let state = AppState::default();
    let rom = vec![0x00u8; 256];
    let initial = super::super::rom::load_bin_data_inner(&rom, &state).unwrap();
    let map = sample_map();

    let outcome = patch_map_cells_inner(
        &map,
        &[CellWriteInput {
            row: 1,
            col: 1,
            value: 20.0,
        }],
        Some("Bump cell (1,1)"),
        &state,
    )
    .unwrap();
    assert_eq!(outcome.applied_cells, 1);
    assert_eq!(outcome.changed_bytes, 2);
    assert_ne!(outcome.hashes.sha256, initial.sha256);
    assert!(outcome.undo.can_undo);
    assert!(!outcome.undo.can_redo);

    let window = read_rom_window_inner(0x16, 2, &state).unwrap();
    assert_eq!(window, vec![40, 0]);

    let undone = undo_rom_edit_inner(&state).unwrap();
    assert!(undone.applied);
    assert_eq!(undone.hashes.sha256, initial.sha256);
    assert_eq!(read_rom_window_inner(0x16, 2, &state).unwrap(), vec![0, 0]);

    let redone = redo_rom_edit_inner(&state).unwrap();
    assert!(redone.applied);
    assert_eq!(redone.hashes.sha256, outcome.hashes.sha256);
}

#[test]
fn patch_rom_bytes_validates_all_writes_before_mutating() {
    let state = AppState::default();
    let initial = super::super::rom::load_bin_data_inner(&[0xAAu8; 64], &state).unwrap();
    let err = patch_rom_bytes_inner(
        &[
            ByteWriteInput {
                offset: 4,
                bytes: vec![0x11, 0x22],
            },
            ByteWriteInput {
                offset: 60,
                bytes: vec![0; 10],
            },
        ],
        None,
        &state,
    )
    .unwrap_err();
    assert!(err.contains("exceeds ROM length"));
    assert_eq!(read_rom_window_inner(4, 2, &state).unwrap(), vec![0xAA, 0xAA]);
    assert_eq!(
        state.memory.lock().unwrap().as_ref().unwrap().hashes().sha256,
        initial.sha256
    );
}

#[test]
fn multi_rom_documents_switch_preserve_independent_rom_and_undo() {
    let state = AppState::default();
    let s1 = open_rom_document_bytes_inner(
        Some("doc-a"),
        Some("Stock.bin"),
        None,
        &[0x11u8; 128],
        &state,
    )
    .unwrap();
    assert_eq!(s1.active_doc_id.as_deref(), Some("doc-a"));

    patch_rom_bytes_inner(
        &[ByteWriteInput {
            offset: 0,
            bytes: vec![0x99],
        }],
        Some("Mark doc-a"),
        &state,
    )
    .unwrap();

    let s2 = open_rom_document_bytes_inner(
        Some("doc-b"),
        Some("Tuned.bin"),
        None,
        &[0x22u8; 256],
        &state,
    )
    .unwrap();
    assert_eq!(s2.active_doc_id.as_deref(), Some("doc-b"));
    assert_eq!(s2.documents.len(), 2);
    assert_eq!(read_rom_window_inner(0, 1, &state).unwrap(), vec![0x22]);
    assert!(!get_undo_status_inner(&state).unwrap().can_undo);

    let back = switch_rom_document_inner("doc-a", &state).unwrap();
    assert_eq!(back.size, 128);
    assert_eq!(read_rom_window_inner(0, 1, &state).unwrap(), vec![0x99]);
    assert!(get_undo_status_inner(&state).unwrap().can_undo);

    let after_close = close_rom_document_inner("doc-a", &state).unwrap();
    assert_eq!(after_close.active_doc_id.as_deref(), Some("doc-b"));
    assert_eq!(after_close.documents.len(), 1);
    assert_eq!(after_close.size, 256);
}

#[test]
fn waveform_buckets_and_search_pattern_work() {
    let state = AppState::default();
    let mut rom = vec![0x10u8; 512];
    rom[100] = 0xDE;
    rom[101] = 0xAD;
    rom[200] = 0xDE;
    rom[201] = 0xAD;
    rom[300] = 0xDE;
    rom[301] = 0xAD;
    super::super::rom::load_bin_data_inner(&rom, &state).unwrap();

    let hits = search_rom_pattern_inner(&[0xDE, 0xAD], 0, 2, &state).unwrap();
    assert_eq!(hits.offsets, vec![100, 200]);
    assert!(hits.truncated);

    let packed = build_waveform_buckets_bytes(None, None, 64, &state).unwrap();
    let total = u32::from_le_bytes(packed[0..4].try_into().unwrap());
    let bins = u32::from_le_bytes(packed[12..16].try_into().unwrap());
    assert_eq!(total, 512);
    assert_eq!(bins, 64);
    assert_eq!(packed.len(), 16 + 64 * 3);
}

#[test]
fn sync_workspace_maps_updates_summary_and_survives_document_switch() {
    let state = AppState::default();
    let s1 = open_rom_document_bytes_inner(
        Some("doc-1"),
        Some("Stock.bin"),
        None,
        &[0x11u8; 128],
        &state,
    )
    .unwrap();
    assert_eq!(s1.map_count, 0);

    let count = sync_workspace_maps_inner(vec![sample_map()], &state).unwrap();
    assert_eq!(count, 1);
    assert_eq!(get_workspace_maps_inner(&state).unwrap().len(), 1);
    assert_eq!(get_rom_session_summary_inner(&state).unwrap().map_count, 1);

    let s2 = open_rom_document_bytes_inner(
        Some("doc-2"),
        Some("Alt.bin"),
        None,
        &[0x22u8; 128],
        &state,
    )
    .unwrap();
    assert_eq!(s2.map_count, 0);
    assert_eq!(s2.documents.iter().find(|d| d.id == "doc-1").unwrap().map_count, 1);

    let back = switch_rom_document_inner("doc-1", &state).unwrap();
    assert_eq!(back.map_count, 1);
    assert_eq!(get_workspace_maps_inner(&state).unwrap()[0].id, "fuel");
}

#[test]
fn strict_cell_editing_rejects_out_of_range_values_without_clamping() {
    let state = AppState::default();
    let rom = vec![10u8; 32];
    crate::commands::load_bin_data_inner(&rom, &state).expect("load rom");
    let map = sample_map();

    let scaled_err = patch_map_cells_inner(
        &map,
        &[CellWriteInput {
            row: 0,
            col: 0,
            value: 40_000.0,
        }],
        None,
        &state,
    )
    .expect_err("scaled U16 overflow must be rejected");
    assert!(
        scaled_err.contains("outside U16 range"),
        "unexpected error: {scaled_err}"
    );

    let raw_err = patch_map_raw_cells_inner(
        &map,
        &[CellWriteInput {
            row: 0,
            col: 1,
            value: 70_000.0,
        }],
        None,
        &state,
    )
    .expect_err("raw U16 overflow must be rejected");
    assert!(
        raw_err.contains("outside range"),
        "unexpected error: {raw_err}"
    );

    let bytes = crate::commands::save_bin_data_inner(&state).unwrap();
    assert_eq!(bytes[0x10], 10);
    assert_eq!(bytes[0x11], 10);
}

#[test]
fn export_preflight_and_non_overwriting_bak_backup_work() {
    let state = AppState::default();
    let rom = vec![0x11u8; 64];
    crate::commands::load_bin_data_inner(&rom, &state).expect("load rom");
    let map = sample_map();
    patch_map_raw_cells_inner(
        &map,
        &[CellWriteInput {
            row: 0,
            col: 0,
            value: 0x2222 as f64,
        }],
        None,
        &state,
    )
    .expect("patch cell");

    let preflight = get_rom_export_preflight_inner(&state).expect("preflight");
    assert_eq!(preflight.rom_size, 64);
    assert_eq!(preflight.modified_byte_count, 2);
    assert_eq!(preflight.modified_cluster_count, 1);

    let tmp_dir = std::env::temp_dir().join(format!("kivi_save_bak_{}", std::process::id()));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let dest = tmp_dir.join("tuned.bin");
    std::fs::write(&dest, b"ORIGINAL_ON_DISK").unwrap();

    save_bin_file_inner(dest.to_str().unwrap(), false, true, &state).expect("save with bak");
    let bak1 = std::path::PathBuf::from(format!("{}.bak", dest.display()));
    assert_eq!(std::fs::read(&bak1).unwrap(), b"ORIGINAL_ON_DISK");

    save_bin_file_inner(dest.to_str().unwrap(), false, true, &state).expect("save again with bak");
    let bak2 = std::path::PathBuf::from(format!("{}.bak.2", dest.display()));
    assert!(bak2.exists(), "second backup must not overwrite .bak");
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn patch_reports_axes_changed_only_when_rom_backed_axis_bytes_are_touched() {
    use kivi_defs::model::{AxisDef, AxisProvenance, AxisSource};

    let state = AppState::default();
    let mut rom = vec![0x00u8; 256];
    rom[0x40..0x44].copy_from_slice(&[10, 20, 30, 40]);
    crate::commands::load_bin_data_inner(&rom, &state).expect("load rom");

    let mut map = sample_map();
    map.x_axis = Some(AxisDef {
        length: 2,
        address: 0x40,
        dtype: DType::U8,
        endian: Endian::Little,
        provenance: AxisProvenance::RomBacked,
        source: AxisSource::InternalPure,
        scaling: Scaling {
            equation: "X * 10".to_string(),
            unit: "RPM".to_string(),
            decimals: 0,
        },
        ..Default::default()
    });
    sync_workspace_maps_inner(vec![map.clone()], &state).expect("sync map");

    // 1. Editing pure Z cell does NOT overlap axis at 0x40..0x42
    let z_outcome = patch_map_cells_inner(
        &map,
        &[CellWriteInput {
            row: 0,
            col: 0,
            value: 15.0,
        }],
        None,
        &state,
    )
    .expect("patch Z cell");
    assert_eq!(z_outcome.applied_cells, 1);
    assert!(!z_outcome.axes_changed);

    let z_undo = undo_rom_edit_inner(&state).expect("undo Z cell");
    assert!(z_undo.applied);
    assert!(!z_undo.axes_changed);

    // 2. Editing ROM-backed axis byte 0x40 reports axes_changed == true
    let ax_outcome = patch_rom_bytes_inner(
        &[ByteWriteInput {
            offset: 0x40,
            bytes: vec![99],
        }],
        None,
        &state,
    )
    .expect("patch axis byte");
    assert!(ax_outcome.axes_changed);
    let updated_maps = get_workspace_maps_inner(&state).expect("get maps");
    assert_eq!(updated_maps[0].x_axis.as_ref().unwrap().values[0], 990.0);

    let ax_undo = undo_rom_edit_inner(&state).expect("undo axis byte");
    assert!(ax_undo.applied);
    assert!(ax_undo.axes_changed);
    let reverted_maps = get_workspace_maps_inner(&state).expect("get maps after undo");
    assert_eq!(reverted_maps[0].x_axis.as_ref().unwrap().values[0], 100.0);
}

#[test]
fn coalesce_dirty_ranges_and_patch_outcomes_emit_merged_spans() {
    assert_eq!(
        coalesce_dirty_ranges(&[(20, 24), (10, 14), (12, 18), (18, 20), (50, 50), (60, 55)]),
        vec![(10, 24)]
    );

    let state = AppState::default();
    let rom = vec![0x10u8; 256];
    let map = sample_map();
    open_rom_document_bytes_inner(None, Some("ROM"), None, &rom, &state).expect("open");
    sync_workspace_maps_inner(vec![map.clone()], &state).expect("sync");

    let patch_out = patch_rom_bytes_inner(
        &[
            ByteWriteInput {
                offset: 0x14,
                bytes: vec![0xAA, 0xBB],
            },
            ByteWriteInput {
                offset: 0x10,
                bytes: vec![0x01, 0x02, 0x03, 0x04],
            },
        ],
        Some("merged"),
        &state,
    )
    .expect("patch bytes");
    assert_eq!(patch_out.dirty_ranges, vec![(0x10, 0x16)]);

    let undo_out = undo_rom_edit_inner(&state).expect("undo");
    assert_eq!(undo_out.dirty_ranges, vec![(0x10, 0x16)]);

    let redo_out = redo_rom_edit_inner(&state).expect("redo");
    assert_eq!(redo_out.dirty_ranges, vec![(0x10, 0x16)]);
}

#[test]
fn memory_map_serde_roundtrip_and_workspace_vbf_serialization_work() {
    let mem = kivi_core::memory_map::MemoryMap::with_base(vec![0xABu8; 4096 + 32], Some(0x8000));
    let json = serde_json::to_string(&mem).expect("serialize MemoryMap");
    let decoded: kivi_core::memory_map::MemoryMap =
        serde_json::from_str(&json).expect("deserialize MemoryMap");
    assert_eq!(decoded.base_address(), Some(0x8000));
    assert_eq!(decoded.hashes(), mem.hashes());
    assert_eq!(decoded.read_window_vec(0, decoded.len()), mem.as_slice());

    let legacy_val = serde_json::json!({
        "data": [1u8, 2, 3, 4],
        "hashes": mem.hashes(),
    });
    let legacy: kivi_core::memory_map::MemoryMap =
        serde_json::from_value(legacy_val).expect("legacy deserialize");
    assert_eq!(legacy.base_address(), None);
    assert_eq!(legacy.len(), 4);

    let state = AppState::default();
    open_rom_document_bytes_inner(None, Some("VBF"), None, &[0x42u8; 512], &state)
        .expect("open");
    let vbf_bytes = crate::commands::rom::serialize_workspace_vbf_inner("KIVITEST", 0x10000, &state)
        .expect("serialize_workspace_vbf");
    assert!(!vbf_bytes.is_empty());
    let header_str = String::from_utf8_lossy(&vbf_bytes[..vbf_bytes.len().min(256)]);
    assert!(header_str.contains("KIVITEST"));
}

#[test]
fn flag_masked_rmw_lookup_constraint_and_keihin_mel_save_work_cleanly() {
    use kivi_defs::model::{MapKind, ValueLookupEntry, ValueLookupTableDef};

    let state = AppState::default();
    let mut rom = vec![0x00u8; 256];
    rom[0x10] = 0xA0;
    open_rom_document_bytes_inner(None, Some("FlagAndLookup"), None, &rom, &state).expect("open");

    let flag_map = MapDef {
        id: "flag_bit2".to_string(),
        name: "Immo Flag".to_string(),
        address: 0x10,
        rows: 1,
        cols: 1,
        dtype: DType::U8,
        kind: MapKind::Flag,
        bit_mask: Some(0x04),
        scaling: Scaling {
            equation: "X".to_string(),
            ..Default::default()
        },
        ..Default::default()
    };
    let mut restricted = sample_map();
    restricted.id = "restricted".to_string();
    restricted.address = 0x20;
    restricted.rows = 1;
    restricted.cols = 1;
    restricted.dtype = DType::U8;
    restricted.scaling.equation = "X".to_string();
    restricted.disable_arbitrary_input = true;
    restricted.inline_lookup = Some(ValueLookupTableDef {
        id: "lut1".to_string(),
        title: "Modes".to_string(),
        flags: 0,
        entries: vec![
            ValueLookupEntry { input: "10".to_string(), output: "Low".to_string() },
            ValueLookupEntry { input: "20".to_string(), output: "High".to_string() },
        ],
    });
    sync_workspace_maps_inner(vec![flag_map.clone(), restricted.clone()], &state).expect("sync");

    // 1. Flag RMW sets bit 0x04 while keeping 0xA0 bits intact, then clears back to 0xA0.
    patch_map_cells_inner(
        &flag_map,
        &[CellWriteInput { row: 0, col: 0, value: 1.0 }],
        None,
        &state,
    )
    .expect("set flag bit");
    let after_set = crate::commands::rom::save_bin_data_inner(&state).unwrap();
    assert_eq!(after_set[0x10], 0xA4);

    patch_map_cells_inner(
        &flag_map,
        &[CellWriteInput { row: 0, col: 0, value: 0.0 }],
        None,
        &state,
    )
    .expect("clear flag bit");
    let after_clear = crate::commands::rom::save_bin_data_inner(&state).unwrap();
    assert_eq!(after_clear[0x10], 0xA0);

    // 2. disable_arbitrary_input rejects raw values missing from the lookup table.
    assert!(patch_map_raw_cells_inner(
        &restricted,
        &[CellWriteInput { row: 0, col: 0, value: 15.0 }],
        None,
        &state,
    ).is_err());
    patch_map_raw_cells_inner(
        &restricted,
        &[CellWriteInput { row: 0, col: 0, value: 20.0 }],
        None,
        &state,
    )
    .expect("lookup-matched value succeeds");

    // 3. Keihin 256 KiB MEL layout updates n-4 on save without touching n-1.
    let n = 0x40000usize;
    let mut mel = vec![0x00u8; n];
    mel[0] = 0x12;
    mel[n - 34..n - 26].copy_from_slice(b"MEL600D1");
    mel[n - 26..n - 4].fill(0xFF);
    mel[n - 4] = 0x00;
    mel[n - 3..n].fill(0xFF);
    open_rom_document_bytes_inner(None, Some("MEL"), None, &mel, &state).expect("open mel");
    assert!(!crate::commands::rom::verify_checksum_keihin_inner(&state).unwrap());

    let tmp_dir = std::env::temp_dir().join(format!("kivi_keihin_mel_{}", std::process::id()));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let dest = tmp_dir.join("mel_fixed.bin");
    save_bin_file_inner(dest.to_str().unwrap(), true, false, &state).expect("save with keihin fix");
    let on_disk = std::fs::read(&dest).unwrap();
    let _ = std::fs::remove_dir_all(&tmp_dir);

    assert_eq!(on_disk[n - 1], 0xFF, "MEL trailer n-1 must stay 0xFF");
    assert_ne!(on_disk[n - 4], 0x00, "MEL checksum at n-4 must be repaired");
    assert!(crate::commands::rom::verify_checksum_keihin_inner(&state).unwrap());
}
