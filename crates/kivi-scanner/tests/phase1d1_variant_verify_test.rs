use kivi_defs::xdf::parse_xdf_full;
use kivi_scanner::pair_verify::{
    specs_from_map_defs, verify_tables_detailed, MatchLevel,
};
use kivi_scanner::rom_identity::{compare_identity, compare_identity_detailed, IdentityStatus};

fn optional_ecu_master_db() -> Option<std::path::PathBuf> {
    std::env::var("ECU_MASTER_DB")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
        .filter(|p| p.exists())
}

#[test]
fn suzuki_32990_variant_cross_pairs_conflict_never_share() {
    let Some(db_root) = optional_ecu_master_db() else {
        return;
    };
    let suz_dir = db_root.join("01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA");
    if !suz_dir.exists() {
        return;
    }
    let rom_48l20 = std::fs::read(suz_dir.join("32990-48L20-EU.bin")).unwrap();
    let rom_48l30 = std::fs::read(suz_dir.join("32990-48L30.bin")).unwrap();

    // Matching pair: Confirmed + Shared
    let ok_xdf = std::fs::read_to_string(suz_dir.join("32990-48L20-EU.xdf")).unwrap();
    let ok_defs = parse_xdf_full(&ok_xdf).unwrap();
    let ok_legacy = compare_identity(&rom_48l20, "32990-48L20-EU.xdf", &ok_defs.header.title);
    assert!(ok_legacy.is_confirmed(), "matching 48L20 must confirm: {ok_legacy:?}");
    let ok_det = compare_identity_detailed(&rom_48l20, "32990-48L20-EU.xdf", &ok_defs.header.title);
    assert_eq!(ok_det.status, IdentityStatus::Confirmed, "{ok_det:?}");

    // Cross-variant XDFs on 48L20 BIN (including filename-only and title-only) -> Conflict, never Confirmed!
    for wrong in ["32990-48L10-US.xdf", "32990-48L00.xdf", "32990-48L30.xdf"] {
        let xml = String::from_utf8_lossy(&std::fs::read(suz_dir.join(wrong)).unwrap()).into_owned();
        let defs = parse_xdf_full(&xml).unwrap();
        let legacy = compare_identity(&rom_48l20, wrong, &defs.header.title);
        assert!(
            !legacy.is_confirmed(),
            "cross-variant {wrong} on 48L20 falsely confirmed: {legacy:?}"
        );
        let det = compare_identity_detailed(&rom_48l20, wrong, &defs.header.title);
        assert_eq!(det.status, IdentityStatus::Conflict, "{wrong}: {det:?}");

        // Direct title-only check (without filename, mirroring direct XDF load).
        let title_only = compare_identity_detailed(&rom_48l20, "", &defs.header.title);
        assert_eq!(
            title_only.status,
            IdentityStatus::Conflict,
            "title-only {wrong} must still detect conflict: {title_only:?}"
        );
    }

    // 48L30 BIN contains 32920-48L2 embedded secondary string; must NEVER falsely confirm 48L20 XDF!
    let l30_vs_l20 = compare_identity_detailed(&rom_48l30, "32990-48L20-EU.xdf", &ok_defs.header.title);
    assert_eq!(l30_vs_l20.status, IdentityStatus::Conflict, "{l30_vs_l20:?}");

    // Unknown identity is cleanly distinguishable from Conflict.
    let unk = compare_identity_detailed(&rom_48l20, "custom_maps.xdf", "Custom Ignition Curves");
    assert_eq!(unk.status, IdentityStatus::Unknown, "{unk:?}");
    assert!(unk.conflict_detail.is_none());
}

#[test]
fn honda_k64_n04_xdf_on_n01_bin_never_returns_verified_while_matching_n04_verifies() {
    let Some(db_root) = optional_ecu_master_db() else {
        return;
    };
    let k64_dir = db_root.join("01_MOTORCYCLES/HONDA/CBR_SPORT/CBR250RR");
    if !k64_dir.exists() {
        panic!("missing expected corpus dir {}", k64_dir.display());
    }
    let rom_n01 = std::fs::read(k64_dir.join("38770-K64-N01.bin")).unwrap();
    let rom_n04 = std::fs::read(db_root.join("01_MOTORCYCLES/HONDA/CBR_SPORT/CBR250R_CBR250RR/38770-K64-N04.bin")).unwrap();
    let xdf_n04_raw = String::from_utf8_lossy(
        &std::fs::read(k64_dir.join("CBR250RR_38770-K64-N04_PUBLIC_v1.xdf")).unwrap(),
    )
    .into_owned();
    let defs_n04 = parse_xdf_full(&xdf_n04_raw).unwrap();
    let specs_n04 = specs_from_map_defs(&defs_n04.maps);

    // Wrong variant: N04 XDF on N01 BIN MUST NOT verify as Verified (0/3 embedded axes valid -> Mismatch).
    let v_wrong = verify_tables_detailed(&rom_n01, &specs_n04);
    assert_ne!(
        v_wrong.match_level,
        MatchLevel::Verified,
        "K64-N04 XDF falsely verified on K64-N01 BIN: {v_wrong:?}"
    );
    assert_eq!(v_wrong.match_level, MatchLevel::Mismatch, "{v_wrong:?}");
    assert!(
        v_wrong.axes_checked >= 2,
        "expected >=2 ROM-backed axes checked, got {:?}",
        v_wrong.axes_checked
    );
    assert_eq!(v_wrong.axes_valid, 0);

    // Matching variant: N04 XDF on N04 BIN MUST still verify as Verified (all checked axes valid).
    let v_ok = verify_tables_detailed(&rom_n04, &specs_n04);
    assert_eq!(v_ok.match_level, MatchLevel::Verified, "{v_ok:?}");
    assert!(
        v_ok.axes_checked >= 2 && v_ok.axes_valid == v_ok.axes_checked,
        "N04 axes on N04 ROM: checked={} valid={} per_table={:?}",
        v_ok.axes_checked,
        v_ok.axes_valid,
        v_ok.per_table.iter().filter(|t| t.axes_checked > 0).collect::<Vec<_>>()
    );
}
