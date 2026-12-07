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

#[test]
fn savepoints_enforce_byte_budget_while_retaining_newest() {
    let mut mgr = SavepointManager::with_limits(16, 64);
    let sp1 = mgr.create_savepoint("First", &[1u8; 32], 100);
    let sp2 = mgr.create_savepoint("Second", &[2u8; 32], 200);
    assert_eq!(mgr.list_savepoints().len(), 2);
    assert_eq!(mgr.list_savepoints()[0].id, sp1.id);

    // Third 32B savepoint pushes total to 96B > 64B, so oldest (sp1) is evicted.
    let sp3 = mgr.create_savepoint("Third", &[3u8; 32], 300);
    let list = mgr.list_savepoints();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].id, sp2.id);
    assert_eq!(list[1].id, sp3.id);

    // Oversized single savepoint still retains at least that newest entry.
    let sp4 = mgr.create_savepoint("Huge", &[4u8; 128], 400);
    let list_after = mgr.list_savepoints();
    assert_eq!(list_after.len(), 1);
    assert_eq!(list_after[0].id, sp4.id);
}
