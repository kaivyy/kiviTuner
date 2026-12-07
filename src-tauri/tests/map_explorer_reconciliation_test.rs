use kivi_defs::model::Scaling;
use kivi_scanner::blind_automap::{BlindTable, SuggestedScaling};
use kivi_scanner::blind_v3::{
    BlindAutoCoreReport, BlindV3Priors, BlindV3TableEntry,
};
use kivi_scanner::code_xref::CpuArch;
use kivi_scanner::ecu_fingerprint::{EcuFingerprint, EcuIdentityStatus};
use kivi_scanner::rule_distiller::RulepackSummary;
use kivituner::commands::{
    create_savepoint_inner, get_workspace_maps_inner, import_a2l_definitions_inner,
    import_files_batch_smart_inner, load_bin_data_inner, load_blind_v3_into_workspace_inner,
    open_rom_document_bytes_inner, parse_xdf_content_checked_inner, parse_xdf_content_inner,
    patch_map_cells_inner, reconcile_workspace_maps_inner, redo_rom_edit_inner,
    resolve_map_conflict_inner, restore_savepoint_inner, switch_rom_document_inner,
    sync_workspace_maps_inner, undo_rom_edit_inner,
    unload_workspace_definitions_inner, verify_workspace_definitions_inner,
    BlindAutoWorkspaceReport, BlindV3ScanWorkspaceRequest, CellWriteInput,
    ChecksumAdvisorySummary, SmartImportFileInput,
};
use kivituner::workspace_session::{
    restore_workspace_session_in_dir, save_workspace_session_in_dir,
};
use kivituner::AppState;

fn make_smooth_rom() -> Vec<u8> {
    let mut rom = vec![0xFFu8; 0x8000];
    // Monotonic RPM axis at 0x0400 (8 x U16 LE)
    for i in 0..8usize {
        let rpm = (1000 + i * 500) as u16;
        let off = 0x0400 + i * 2;
        rom[off..off + 2].copy_from_slice(&rpm.to_le_bytes());
    }
    // Smooth 4x4 U16 LE table at 0x1000
    for r in 0..4usize {
        for c in 0..4usize {
            let val = (200 + r * 30 + c * 20) as u16;
            let off = 0x1000 + (r * 4 + c) * 2;
            rom[off..off + 2].copy_from_slice(&val.to_le_bytes());
        }
    }
    // Smooth 4x4 U16 LE table at 0x2000
    for r in 0..4usize {
        for c in 0..4usize {
            let val = (300 + r * 25 + c * 15) as u16;
            let off = 0x2000 + (r * 4 + c) * 2;
            rom[off..off + 2].copy_from_slice(&val.to_le_bytes());
        }
    }
    // Smooth 4x4 U16 LE table at 0x3000
    for r in 0..4usize {
        for c in 0..4usize {
            let val = (400 + r * 20 + c * 10) as u16;
            let off = 0x3000 + (r * 4 + c) * 2;
            rom[off..off + 2].copy_from_slice(&val.to_le_bytes());
        }
    }
    rom
}

fn simple_xdf(title: &str, tbl_title: &str, addr_hex: &str, eq: &str, unit: &str) -> String {
    format!(
        r#"<XDFFORMAT version="1.70">
  <XDFHEADER><deftitle>{title}</deftitle></XDFHEADER>
  <XDFTABLE uniqueid="0x10">
    <title>{tbl_title}</title>
    <CATEGORYMEM index="0" category="1" />
    <XDFAXIS id="z">
      <EMBEDDEDDATA mmedaddress="{addr_hex}" mmedelementsizebits="16" mmedrowcount="4" mmedcolcount="4" mmedtypeflags="0x2" />
      <units>{unit}</units>
      <MATH equation="{eq}"><VAR id="X"/></MATH>
    </XDFAXIS>
    <XDFAXIS id="x" uniqueid="0x0">
      <EMBEDDEDDATA mmedaddress="0x0400" mmedelementsizebits="16" mmedcolcount="4" mmedtypeflags="0x2" />
      <indexcount>4</indexcount>
    </XDFAXIS>
  </XDFTABLE>
</XDFFORMAT>"#
    )
}

#[test]
fn bin_xdf_and_xdf_bin_converge_to_identical_canonical_keys_and_axes() {
    let rom = make_smooth_rom();
    let xdf = simple_xdf("Suite XDF", "Fuel Main", "0x1000", "X * 0.5", "mg");

    let s1 = AppState::default();
    load_bin_data_inner(&rom, &s1).expect("load bin first");
    let maps_bin_then_xdf = parse_xdf_content_inner(&xdf, &s1).expect("load xdf after bin");

    let s2 = AppState::default();
    parse_xdf_content_inner(&xdf, &s2).expect("load xdf before bin");
    load_bin_data_inner(&rom, &s2).expect("load bin after xdf");
    let maps_xdf_then_bin = get_workspace_maps_inner(&s2).expect("maps after bin");

    assert_eq!(maps_bin_then_xdf.len(), 1);
    assert_eq!(maps_xdf_then_bin.len(), 1);
    assert_eq!(
        maps_bin_then_xdf[0].canonical_key,
        maps_xdf_then_bin[0].canonical_key
    );
    assert_eq!(
        maps_bin_then_xdf[0].x_axis.as_ref().unwrap().values,
        maps_xdf_then_bin[0].x_axis.as_ref().unwrap().values
    );
    assert_eq!(
        maps_xdf_then_bin[0].x_axis.as_ref().unwrap().values,
        vec![1000.0, 1500.0, 2000.0, 2500.0]
    );
}

#[test]
fn bin_a2l_and_a2l_bin_translate_identically_via_pending_a2l_retranslation() {
    let mut rom = vec![0xFFu8; 0x10000];
    for r in 0..4usize {
        for c in 0..4usize {
            let v = (100 + r * 10 + c) as u16;
            let off = 0x1200 + (r * 4 + c) * 2;
            rom[off..off + 2].copy_from_slice(&v.to_le_bytes());
        }
    }
    let a2l = r#"
ASAP2_VERSION 1 60
/begin MODULE ECU ""
  /begin MOD_PAR ""
    /begin MEMORY_SEGMENT CAL "" DATA FLASH EXTERN 0x80000 0x10000 -1 -1 -1 -1 -1
    /end MEMORY_SEGMENT
  /end MOD_PAR
  /begin RECORD_LAYOUT RL_U16_MAP
    FNC_VALUES 1 UWORD COLUMN_DIR DIRECT
  /end RECORD_LAYOUT
  /begin COMPU_METHOD CM_FUEL "" RAT_FUNC "%6.2" "mg" COEFFS 0 1 0 0 0 1 /end COMPU_METHOD
  /begin CHARACTERISTIC KF_FUEL "Main Fuel" MAP 0x81200 RL_U16_MAP 0 CM_FUEL 0 65535
    /begin AXIS_DESCR STD_AXIS NO_INPUT_QUANTITY CM_FUEL 4 0 3
    /end AXIS_DESCR
    /begin AXIS_DESCR STD_AXIS NO_INPUT_QUANTITY CM_FUEL 4 0 3
    /end AXIS_DESCR
  /end CHARACTERISTIC
/end MODULE
"#;

    let s1 = AppState::default();
    load_bin_data_inner(&rom, &s1).expect("load bin");
    let m1 = import_a2l_definitions_inner(a2l, None, true, &s1).expect("a2l after bin");

    let s2 = AppState::default();
    import_a2l_definitions_inner(a2l, None, true, &s2).expect("a2l before bin");
    load_bin_data_inner(&rom, &s2).expect("bin after a2l re-translates");
    let m2 = get_workspace_maps_inner(&s2).expect("get maps");

    assert!(!m1.is_empty());
    assert_eq!(m2.len(), m1.len());
    assert_eq!(m1[0].address, 0x1200);
    assert_eq!(m2[0].address, 0x1200);
    assert_eq!(m1[0].canonical_key, m2[0].canonical_key);
}

#[test]
fn multi_xdf_conflict_resolution_and_a2l_preserve_persists_across_session_restart() {
    let rom = make_smooth_rom();
    let xdf_1 = simple_xdf("Pack A", "Spark Advance", "0x2000", "X * 0.5", "deg");
    let xdf_2 = simple_xdf("Pack B", "Spark Advance Alt", "0x2000", "X * 0.75", "degBTDC");
    let xdf_3 = simple_xdf("Pack C", "Boost Target", "0x3000", "X * 0.01", "bar");
    let a2l = r#"
ASAP2_VERSION 1 60
/begin MODULE ECU ""
  /begin COMPU_METHOD CM_RPM "" RAT_FUNC "%6.0" "rpm" COEFFS 0 1 0 0 0 1 /end COMPU_METHOD
  /begin CHARACTERISTIC LIM_RPM "Rev Limiter" VALUE 0x1800 RL_U16 0 CM_RPM 0 16000
  /end CHARACTERISTIC
/end MODULE
"#;

    let src = AppState::default();
    load_bin_data_inner(&rom, &src).expect("load bin");
    parse_xdf_content_checked_inner(&xdf_1, Some("pack_a.xdf"), true, &src).expect("load xdf 1");
    parse_xdf_content_checked_inner(&xdf_2, Some("pack_b.xdf"), true, &src).expect("load xdf 2");
    parse_xdf_content_checked_inner(&xdf_3, Some("pack_c.xdf"), true, &src).expect("load xdf 3");
    import_a2l_definitions_inner(a2l, None, true, &src).expect("merge a2l without wipe");

    let maps = get_workspace_maps_inner(&src).expect("get merged maps");
    assert!(maps.iter().any(|m| m.address == 0x2000 && !m.conflict_records.is_empty()));
    assert!(maps.iter().any(|m| m.address == 0x3000));
    assert!(maps.iter().any(|m| m.name == "LIM_RPM" && m.address == 0x1800));

    let target_id = maps
        .iter()
        .find(|m| m.address == 0x2000 && !m.conflict_records.is_empty())
        .unwrap()
        .id
        .clone();
    let resolved = resolve_map_conflict_inner(&target_id, "xdf:pack_b.xdf", false, &src)
        .expect("resolve conflict choosing pack_b");
    let chosen = resolved.iter().find(|m| m.id == target_id).unwrap();
    assert_eq!(chosen.scaling.equation, "X * 0.75");
    assert!(chosen.conflict_records.iter().all(|c| c.resolved));

    let dir = std::env::temp_dir().join(format!("kivi_me_reconcile_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    save_workspace_session_in_dir(&src, None, &dir).expect("save session");

    let dst = AppState::default();
    let restored = restore_workspace_session_in_dir(&dst, &dir)
        .expect("restore ok")
        .expect("session restored");
    let r_chosen = restored.maps.iter().find(|m| m.id == target_id).unwrap();
    assert_eq!(r_chosen.scaling.equation, "X * 0.75");
    assert!(r_chosen.conflict_records.iter().all(|c| c.resolved));
    assert!(restored.maps.iter().any(|m| m.name == "LIM_RPM" && m.address == 0x1800));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn blind_v3_upgrades_with_xdf_without_duplicate_and_falls_back_on_unload() {
    let rom = make_smooth_rom();
    let state = AppState::default();
    load_bin_data_inner(&rom, &state).expect("load rom");
    let rev = state.revisions().rom_revision;

    let report = BlindAutoWorkspaceReport {
        rom_revision: rev,
        core: BlindAutoCoreReport {
            priors: BlindV3Priors {
                fingerprint: EcuFingerprint {
                    manufacturer: "Honda".to_string(),
                    family: "Keihin".to_string(),
                    variant: None,
                    cal_ids: Vec::new(),
                    hw_numbers: Vec::new(),
                    sw_numbers: Vec::new(),
                    part_numbers: Vec::new(),
                    confidence: 0.8,
                    evidence: Vec::new(),
                    identity_status: EcuIdentityStatus::Tentative,
                    secondary_part_numbers: Vec::new(),
                    conflicts: Vec::new(),
                },
                arch: CpuArch::SuperH,
                inferred_flash_base: 0,
                code_xref_count: 4,
                is_bike: true,
                prefer_little_endian: true,
                preferred_include_8bit: false,
                preferred_include_32bit: false,
                preferred_shapes: vec![(4, 4)],
            },
            tables: vec![BlindV3TableEntry {
                table: BlindTable {
                    label: "Auto Table 0x1000".to_string(),
                    address: 0x1000,
                    rows: 4,
                    cols: 4,
                    cell_bits: 16,
                    little_endian: true,
                    major_stride_bits: 0,
                    minor_stride_bits: 0,
                    raw_min: 200.0,
                    raw_max: 350.0,
                    matrix: vec![vec![250.0; 4]; 4],
                    is_signed: false,
                    is_float: false,
                    x_axis: None,
                    y_axis: None,
                    suggested_scaling: SuggestedScaling {
                        equation: "X".to_string(),
                        unit: "".to_string(),
                        decimals: 1,
                        rationale: "raw".to_string(),
                    },
                    is_curve: false,
                    is_flat: false,
                    detector_source: "test".to_string(),
                    quality_score: 0.9,
                },
                classification: None,
                confirmation: None,
                structure_diagnostics: None,
                canonical_identity: None,
                normalized_label: None,
            }],
            classified_count: 0,
            limiters: Vec::new(),
            dtc_tables: Vec::new(),
            rulepack: RulepackSummary {
                total_groups: 0,
                total_rules: 0,
                bundled_v3_rules: 0,
                custom_rules: 0,
                starter_rules: 0,
                group_names: Vec::new(),
                custom_rules_error: None,
            },
            mcu_assessment: None,
            confirmation_summary: None,
            relationships: Vec::new(),
            duplicate_summary: None,
        },
        checksum_summary: ChecksumAdvisorySummary {
            oem_reports: Vec::new(),
            sweep_matches: Vec::new(),
            rsa_tprot_warning: false,
            tprot_zones: Vec::new(),
            status_label: "None".to_string(),
        },
        is_stale: false,
    };

    assert_eq!(load_blind_v3_into_workspace_inner(&report, true, &state).unwrap(), 1);
    let xdf = simple_xdf("Overlay", "Authoritative Fuel", "0x1000", "X * 0.5", "mg");
    let merged = parse_xdf_content_checked_inner(&xdf, Some("overlay.xdf"), true, &state)
        .expect("overlay xdf");
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].name, "Authoritative Fuel");
    assert_eq!(merged[0].source_records.len(), 2);

    let after_unload = unload_workspace_definitions_inner(&state).expect("unload xdf");
    assert_eq!(after_unload.len(), 1);
    assert_eq!(after_unload[0].origin.as_deref(), Some("blind_v3"));
}

#[tokio::test]
async fn kivi_json_v2_draft_is_scoped_per_document_and_persists_across_session_restart() {
    let rom_a = make_smooth_rom();
    let rom_b = vec![0x55u8; 0x4000];
    let state = AppState::default();

    open_rom_document_bytes_inner(Some("doc-a"), Some("ROM_A.bin"), None, &rom_a, &state).unwrap();
    let report = kivituner::commands::blind_v3_scan_rom_inner(
        &rom_a,
        &BlindV3ScanWorkspaceRequest::default(),
        None,
        state.revisions().rom_revision,
        false,
    )
    .expect("scan rom_a");
    let draft_a = kivituner::commands::generate_blind_definition_draft_inner(
        &report,
        Some("Draft A"),
        &state,
    )
    .expect("generate draft A");
    let draft_json = serde_json::to_string_pretty(&draft_a).unwrap();

    // Re-import via smart import restores full KiviNativeDefinitionDocument into state.generated_definition_draft
    let empty_state = AppState::default();
    open_rom_document_bytes_inner(Some("doc-a"), Some("ROM_A.bin"), None, &rom_a, &empty_state)
        .unwrap();
    let imp = import_files_batch_smart_inner(
        &[SmartImportFileInput {
            file_name: "draft_a.kivi.json".to_string(),
            path: None,
            bytes: Some(draft_json.into_bytes()),
            bytes_b64: None,
            force_apply: true,
            base_address: None,
            decryption_key_hex: None,
            password: None,
        }],
        None,
        &empty_state,
    )
    .await
    .expect("smart import kivi.json v2");
    assert!(imp.generated_definition_draft.is_some());
    assert_eq!(
        imp.generated_definition_draft.as_ref().unwrap().title,
        "Draft A"
    );

    // Switching to Doc B clears active draft; switching back to Doc A restores it
    open_rom_document_bytes_inner(Some("doc-b"), Some("ROM_B.bin"), None, &rom_b, &empty_state)
        .unwrap();
    assert!(empty_state.generated_definition_draft.lock().unwrap().is_none());
    switch_rom_document_inner("doc-a", &empty_state).unwrap();
    assert_eq!(
        empty_state
            .generated_definition_draft
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .title,
        "Draft A"
    );

    let dir = std::env::temp_dir().join(format!("kivi_me_draft_session_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    save_workspace_session_in_dir(&empty_state, None, &dir).unwrap();
    let restarted = AppState::default();
    let restored = restore_workspace_session_in_dir(&restarted, &dir)
        .unwrap()
        .unwrap();
    assert_eq!(
        restored
            .generated_definition_draft
            .as_ref()
            .map(|d| d.title.as_str()),
        Some("Draft A")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn savepoint_restore_is_undoable_and_edits_invalidate_verification_stamps() {
    let rom = make_smooth_rom();
    let xdf = simple_xdf("Verify XDF", "Fuel Main", "0x1000", "X", "raw");
    let state = AppState::default();
    load_bin_data_inner(&rom, &state).expect("load rom");
    parse_xdf_content_checked_inner(&xdf, Some("verify.xdf"), true, &state).expect("load xdf");

    verify_workspace_definitions_inner(&state).expect("initial verify");
    let maps = get_workspace_maps_inner(&state).unwrap();
    assert!(!maps[0].verification_stamp.as_ref().unwrap().stale);

    let sp = create_savepoint_inner(Some("Before Patch"), &state).expect("savepoint");
    let patched = patch_map_cells_inner(
        &maps[0],
        &[CellWriteInput {
            row: 0,
            col: 0,
            value: 999.0,
        }],
        Some("Patch cell 0,0"),
        &state,
    )
    .expect("patch cell");
    assert_ne!(patched.hashes.sha256, kivi_core::hash::compute_hashes(&rom).sha256);

    let after_patch = get_workspace_maps_inner(&state).unwrap();
    let st_patch = after_patch[0].verification_stamp.as_ref().unwrap();
    assert!(st_patch.stale);
    assert!(st_patch.stale_reasons.contains(&"rom_bytes_changed".to_string()));

    // Restore savepoint pushes reversible undo transaction instead of clearing undo
    let sp_out = restore_savepoint_inner(&sp.id, &state).expect("restore savepoint");
    assert_eq!(sp_out.hashes.sha256, kivi_core::hash::compute_hashes(&rom).sha256);
    let undone = undo_rom_edit_inner(&state).expect("undo savepoint restore");
    assert!(undone.applied);
    assert_eq!(undone.description.as_deref(), Some("Restore savepoint"));
    assert_eq!(undone.hashes.sha256, patched.hashes.sha256);

    // Re-verify refreshes stamp cleanly, and field edit marks it stale again
    verify_workspace_definitions_inner(&state).expect("re-verify");
    let mut edited = get_workspace_maps_inner(&state).unwrap();
    assert!(!edited[0].verification_stamp.as_ref().unwrap().stale);
    edited[0].scaling = Scaling {
        equation: "X * 0.2".to_string(),
        unit: "mg".to_string(),
        decimals: 1,
    };
    sync_workspace_maps_inner(edited, &state).expect("sync edited scaling");
    let after_field = get_workspace_maps_inner(&state).unwrap();
    assert!(after_field[0].verification_stamp.as_ref().unwrap().stale);
}

#[test]
fn reconcile_workspace_maps_merges_incremental_blind_card_into_loaded_xdf_without_duplicate() {
    let rom = make_smooth_rom();
    let xdf = simple_xdf("Main XDF", "Fuel Main", "0x1000", "X * 0.5", "mg");
    let state = AppState::default();
    load_bin_data_inner(&rom, &state).expect("load rom");
    parse_xdf_content_checked_inner(&xdf, Some("main.xdf"), true, &state).expect("load xdf");

    let blind_same = kivi_defs::model::MapDef {
        id: "blind_v3_001000_4x4_u16_le".to_string(),
        name: "Fuel Role (0x001000)".to_string(),
        category: "Auto-Detected / Fuel".to_string(),
        address: 0x1000,
        rows: 4,
        cols: 4,
        dtype: kivi_core::types::DType::U16,
        endian: kivi_core::types::Endian::Little,
        scaling: Scaling {
            equation: "X".to_string(),
            unit: "raw".to_string(),
            decimals: 1,
        },
        origin: Some("blind_v3".to_string()),
        ..Default::default()
    };
    let blind_new = kivi_defs::model::MapDef {
        id: "blind_v3_002000_4x4_u16_le".to_string(),
        name: "Spark Role (0x002000)".to_string(),
        category: "Auto-Detected / Ignition".to_string(),
        address: 0x2000,
        rows: 4,
        cols: 4,
        dtype: kivi_core::types::DType::U16,
        endian: kivi_core::types::Endian::Little,
        scaling: Scaling {
            equation: "X".to_string(),
            unit: "raw".to_string(),
            decimals: 1,
        },
        origin: Some("blind_v3".to_string()),
        ..Default::default()
    };

    let after_first = reconcile_workspace_maps_inner(
        vec![blind_same],
        None,
        None,
        None,
        None,
        &state,
    )
    .expect("reconcile matching blind map");
    assert_eq!(after_first.len(), 1);
    assert_eq!(after_first[0].name, "Fuel Main");
    assert_eq!(after_first[0].source_records.len(), 2);

    let after_second = reconcile_workspace_maps_inner(
        vec![blind_new],
        None,
        None,
        None,
        None,
        &state,
    )
    .expect("reconcile second blind map");
    assert_eq!(after_second.len(), 2);
    assert!(after_second.iter().any(|m| m.address == 0x2000));
}

#[test]
fn blind_v3_expanded_rescan_on_same_rom_sha_is_not_dropped_as_idempotent() {
    let rom = make_smooth_rom();
    let state = AppState::default();
    load_bin_data_inner(&rom, &state).expect("load rom");
    let rev = state.revisions().rom_revision;

    let first_table = BlindV3TableEntry {
        table: BlindTable {
            label: "Auto Table 0x1000".to_string(),
            address: 0x1000,
            rows: 4,
            cols: 4,
            cell_bits: 16,
            little_endian: true,
            major_stride_bits: 0,
            minor_stride_bits: 0,
            raw_min: 200.0,
            raw_max: 350.0,
            matrix: vec![vec![250.0; 4]; 4],
            is_signed: false,
            is_float: false,
            x_axis: None,
            y_axis: None,
            suggested_scaling: SuggestedScaling {
                equation: "X".to_string(),
                unit: "".to_string(),
                decimals: 1,
                rationale: "raw".to_string(),
            },
            is_curve: false,
            is_flat: false,
            detector_source: "test".to_string(),
            quality_score: 0.9,
        },
        classification: None,
        confirmation: None,
        structure_diagnostics: None,
        canonical_identity: None,
        normalized_label: None,
    };
    let mut second_table = first_table.clone();
    second_table.table.label = "Auto Table 0x2000".to_string();
    second_table.table.address = 0x2000;

    let report1 = BlindAutoWorkspaceReport {
        rom_revision: rev,
        core: BlindAutoCoreReport {
            priors: BlindV3Priors {
                fingerprint: EcuFingerprint {
                    manufacturer: "Suzuki".to_string(),
                    family: "Denso".to_string(),
                    variant: None,
                    cal_ids: Vec::new(),
                    hw_numbers: Vec::new(),
                    sw_numbers: Vec::new(),
                    part_numbers: Vec::new(),
                    confidence: 0.9,
                    evidence: Vec::new(),
                    identity_status: EcuIdentityStatus::Tentative,
                    secondary_part_numbers: Vec::new(),
                    conflicts: Vec::new(),
                },
                arch: CpuArch::SuperH,
                inferred_flash_base: 0,
                code_xref_count: 4,
                is_bike: true,
                prefer_little_endian: true,
                preferred_include_8bit: false,
                preferred_include_32bit: false,
                preferred_shapes: vec![(4, 4)],
            },
            tables: vec![first_table],
            classified_count: 0,
            limiters: Vec::new(),
            dtc_tables: Vec::new(),
            rulepack: RulepackSummary {
                total_groups: 0,
                total_rules: 0,
                bundled_v3_rules: 0,
                custom_rules: 0,
                starter_rules: 0,
                group_names: Vec::new(),
                custom_rules_error: None,
            },
            mcu_assessment: None,
            confirmation_summary: None,
            relationships: Vec::new(),
            duplicate_summary: None,
        },
        checksum_summary: ChecksumAdvisorySummary {
            oem_reports: Vec::new(),
            sweep_matches: Vec::new(),
            rsa_tprot_warning: false,
            tprot_zones: Vec::new(),
            status_label: "None".to_string(),
        },
        is_stale: false,
    };

    let mut report2 = report1.clone();
    report2.core.tables.push(second_table);

    assert_eq!(load_blind_v3_into_workspace_inner(&report1, true, &state).unwrap(), 1);
    assert_eq!(load_blind_v3_into_workspace_inner(&report2, true, &state).unwrap(), 2);
}

#[test]
fn patch_undo_and_redo_outcomes_report_authoritative_rom_revision() {
    let rom = make_smooth_rom();
    let xdf = simple_xdf("Rev XDF", "Fuel Main", "0x1000", "X", "raw");
    let state = AppState::default();
    load_bin_data_inner(&rom, &state).expect("load rom");
    let maps = parse_xdf_content_inner(&xdf, &state).expect("parse xdf");
    let map = maps[0].clone();

    let patched = patch_map_cells_inner(
        &map,
        &[CellWriteInput {
            row: 0,
            col: 0,
            value: 555.0,
        }],
        Some("Test edit"),
        &state,
    )
    .expect("patch cell");
    assert_eq!(patched.rom_revision, state.revisions().rom_revision);
    assert!(patched.rom_revision > 0);

    let undone = undo_rom_edit_inner(&state).expect("undo edit");
    assert_eq!(undone.rom_revision, state.revisions().rom_revision);
    assert!(undone.rom_revision > patched.rom_revision);

    let redone = redo_rom_edit_inner(&state).expect("redo edit");
    assert_eq!(redone.rom_revision, state.revisions().rom_revision);
    assert!(redone.rom_revision > undone.rom_revision);
}

#[test]
fn real_32990_48l20_eu_bin_and_xdf_load_with_zero_conflicts() {
    let corpus_root = match kivi_core::corpus_test_support::resolve_ecu_master_db_strict() {
        kivi_core::corpus_test_support::CorpusResolution::Available(root) => root,
        kivi_core::corpus_test_support::CorpusResolution::NotConfigured => {
            eprintln!("Skipping real_32990 test: ECU_MASTER_DB is not configured.");
            return;
        }
    };
    let bin_path = kivi_core::corpus_test_support::resolve_corpus_rel_path(
        &corpus_root,
        "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.bin",
    );
    let xdf_path = kivi_core::corpus_test_support::resolve_corpus_rel_path(
        &corpus_root,
        "01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA/32990-48L20-EU.xdf",
    );
    if !bin_path.exists() || !xdf_path.exists() {
        eprintln!("Skipping real_32990 test: corpus files not present on this host.");
        return;
    }

    let bin_bytes = std::fs::read(bin_path).expect("read 32990-48L20-EU.bin");
    let xdf_text = std::fs::read_to_string(xdf_path).expect("read 32990-48L20-EU.xdf");

    let start = std::time::Instant::now();
    let state = AppState::default();
    load_bin_data_inner(&bin_bytes, &state).expect("load 32990 bin");
    let maps = parse_xdf_content_checked_inner(&xdf_text, Some("32990-48L20-EU.xdf"), true, &state)
        .expect("parse and reconcile 32990-48L20-EU.xdf");
    let elapsed = start.elapsed();

    let conflict_maps: Vec<_> = maps
        .iter()
        .filter(|m| !m.conflict_records.is_empty())
        .map(|m| (&m.name, m.conflict_records.len()))
        .collect();

    eprintln!(
        "real_32990: loaded {} maps, {} maps with conflicts, elapsed {:.2?}",
        maps.len(),
        conflict_maps.len(),
        elapsed
    );
    assert_eq!(maps.len(), 4084, "all 4084 XDF definitions must load");
    assert!(
        conflict_maps.is_empty(),
        "expected 0 conflicts on single 32990 XDF, found: {:?}",
        &conflict_maps[..conflict_maps.len().min(10)]
    );
}
