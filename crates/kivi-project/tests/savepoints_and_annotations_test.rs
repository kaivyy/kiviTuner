use kivi_core::hash::compute_hashes;
use kivi_project::savepoints::SavepointManager;

#[test]
fn creates_restores_sha256_savepoints_and_persists_annotations() {
    let mut mgr = SavepointManager::default();
    let rom_a = vec![0x11u8, 0x22, 0x33, 0x44];
    let rom_b = vec![0x99u8, 0x88, 0x77, 0x66];
    let expected_sha = compute_hashes(&rom_a).sha256;

    let meta_a = mgr.create_savepoint("Stock backup", &rom_a, 1_700_000_000_000);
    assert_eq!(meta_a.rom_sha256, expected_sha);
    assert_eq!(meta_a.byte_len, 4);

    let _meta_b = mgr.create_savepoint("Lean trim", &rom_b, 1_700_000_010_000);
    assert_eq!(mgr.list_savepoints().len(), 2);

    let restored = mgr.restore_savepoint(&meta_a.id).expect("restore savepoint A");
    assert_eq!(restored, rom_a);

    mgr.set_annotation("fuel_main", "tuner", "Verified on dyno at 91 RON", 1_700_000_020_000);
    let json = mgr.export_json().expect("export json");
    let roundtrip = SavepointManager::import_json(&json).expect("import json");
    assert_eq!(roundtrip.list_savepoints().len(), 2);
    assert_eq!(
        roundtrip.get_annotation("fuel_main").map(|a| a.note.as_str()),
        Some("Verified on dyno at 91 RON")
    );
}
