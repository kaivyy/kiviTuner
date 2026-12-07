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
