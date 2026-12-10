use kivi_core::hash::compute_hashes;
use kivi_scanner::a2l_parse::parse_a2l;
use kivi_scanner::blind_automap::{BlindTable, SuggestedScaling};
use kivi_scanner::blind_v3::{
    BlindAutoCoreReport, BlindCandidateReviewDecision, BlindV3Priors, BlindV3TableEntry,
};
use kivi_scanner::code_xref::CpuArch;
use kivi_scanner::confidence_provenance::SignalRoot;
use kivi_scanner::definition_generator::DefinitionMaturityState;
use kivi_scanner::ecu_fingerprint::{EcuFingerprint, EcuIdentityStatus};
use kivi_scanner::rule_distiller::RulepackSummary;
use kivi_scanner::structural_diagnostics::BlindStructureDiagnostics;
use kivi_scanner::telemetry_corroboration::{
    TelemetryChannelSample, TelemetryCorroborationInput,
};
use kivituner::commands::{
    blind_v3_scan_rom_inner, corroborate_definition_telemetry_inner, export_definition_draft_inner,
    export_kiviproj_bundle_inner, generate_blind_definition_draft_inner,
    get_rom_session_summary_inner, import_files_batch_smart_inner, import_kiviproj_bundle_inner,
    load_bin_data_inner, load_blind_v3_into_workspace_inner, open_rom_document_bytes_inner,
    parse_xdf_content_inner, patch_rom_bytes_inner, set_blind_candidate_review_status_inner,
    sniff_file_kind, verify_definition_draft_inner, BlindAutoWorkspaceReport, BlindExportFormat,
    BlindV3ScanWorkspaceRequest, ByteWriteInput, ChecksumAdvisorySummary,
    SetBlindCandidateReviewInput, SmartFileKind, SmartImportFileInput,
};
use kivituner::workspace_session::{
    restore_workspace_session_in_dir, save_workspace_session_in_dir,
};
use kivituner::AppState;

fn make_rom() -> Vec<u8> {
    let mut rom = vec![0xFFu8; 0x1_0000];
    // Monotonic X-axis RPM breakpoints at 0x0800
    for i in 0..8usize {
        let rpm = (1000 + i * 500) as u16;
        let off = 0x0800 + i * 2;
        rom[off..off + 2].copy_from_slice(&rpm.to_le_bytes());
    }
    // Smooth 8x8 map at 0x1000
    for r in 0..8usize {
        for c in 0..8usize {
            let v = (120 + r * 20 + c * 15) as u16;
            let off = 0x1000 + (r * 8 + c) * 2;
            rom[off..off + 2].copy_from_slice(&v.to_le_bytes());
        }
    }
    rom
}

fn minimal_entry(addr: usize, col_major: bool, major_stride: i32) -> BlindV3TableEntry {
    let table = BlindTable {
        address: addr,
        rows: 8,
        cols: 8,
        cell_bits: 16,
        little_endian: true,
        major_stride_bits: major_stride,
        minor_stride_bits: 0,
        raw_min: 120.0,
        raw_max: 400.0,
        matrix: vec![vec![200.0; 8]; 8],
        x_axis: None,
        y_axis: None,
        suggested_scaling: SuggestedScaling {
            equation: "X".to_string(),
            unit: String::new(),
            decimals: 1,
            rationale: "raw".to_string(),
        },
        label: format!("Table @0x{addr:04X}"),
        is_signed: false,
        is_float: false,
        is_curve: false,
        detector_source: if col_major { "denso" } else { "blind_v3" }.to_string(),
        is_flat: false,
        quality_score: 0.9,
    };
    let diag = BlindStructureDiagnostics {
        is_column_major: col_major,
        major_stride_bits: major_stride,
        ..Default::default()
    };
    BlindV3TableEntry {
        table,
        classification: None,
        confirmation: None,
        structure_diagnostics: Some(diag),
        canonical_identity: None,
        normalized_label: None,
    }
}

#[test]
fn desktop_baseline_sha256_tracks_original_across_edits_and_session_restore() {
    let mut rom = make_rom();
    // Populate non-blank bytes at 0x2000 for the synthetic overlay XDF definition
    for i in 0..4usize {
        let v = (100 + i * 25) as u16;
        let off = 0x2000 + i * 2;
        rom[off..off + 2].copy_from_slice(&v.to_le_bytes());
    }
    let orig_sha = compute_hashes(&rom).sha256;
    let state = AppState::default();
    let open_sum = open_rom_document_bytes_inner(None, Some("Base.bin"), None, &rom, &state)
        .expect("open doc");
    assert_eq!(open_sum.baseline_sha256.as_deref(), Some(orig_sha.as_str()));

    let outcome = patch_rom_bytes_inner(
        &[ByteWriteInput {
            offset: 0x1000,
            bytes: vec![0xAA, 0xBB],
        }],
        Some("Edit cell"),
        &state,
    )
    .expect("patch bytes");
    assert_ne!(outcome.hashes.sha256, orig_sha);

    let after_edit = get_rom_session_summary_inner(&state).expect("summary after edit");
    assert_eq!(after_edit.baseline_sha256.as_deref(), Some(orig_sha.as_str()));
    assert_eq!(
        after_edit.hashes.as_ref().map(|h| h.sha256.as_str()),
        Some(outcome.hashes.sha256.as_str())
    );

    let dir = std::env::temp_dir().join(format!(
        "kivi_wave6_sess_{}_{}",
        std::process::id(),
        &orig_sha[..8]
    ));
    let _ = std::fs::remove_dir_all(&dir);
    save_workspace_session_in_dir(&state, None, &dir).expect("save session");

    let state2 = AppState::default();
    let restored = restore_workspace_session_in_dir(&state2, &dir)
        .expect("restore session")
        .expect("must have restored payload");
    assert_eq!(restored.session.baseline_sha256.as_deref(), Some(orig_sha.as_str()));
    assert_eq!(
        restored.session.hashes.as_ref().map(|h| h.sha256.as_str()),
        Some(outcome.hashes.sha256.as_str())
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn desktop_path_a_b_dedup_distinguishes_orientation_and_preserves_blind_v3_on_xdf_reload() {
    let mut rom = make_rom();
    // Populate non-blank bytes at 0x2000 for the synthetic overlay XDF definition
    for i in 0..4usize {
        let v = (100 + i * 25) as u16;
        let off = 0x2000 + i * 2;
        rom[off..off + 2].copy_from_slice(&v.to_le_bytes());
    }
    let state = AppState::default();
    load_bin_data_inner(&rom, &state).expect("load rom");
    let rev = state.revisions().rom_revision;

    let report = BlindAutoWorkspaceReport {
        rom_revision: rev,
        core: BlindAutoCoreReport {
            priors: BlindV3Priors {
                fingerprint: EcuFingerprint {
                    manufacturer: "Test".to_string(),
                    family: "TestFamily".to_string(),
                    variant: None,
                    cal_ids: Vec::new(),
                    hw_numbers: Vec::new(),
                    sw_numbers: Vec::new(),
                    part_numbers: Vec::new(),
                    confidence: 0.7,
                    evidence: Vec::new(),
                    identity_status: EcuIdentityStatus::Tentative,
                    secondary_part_numbers: Vec::new(),
                    conflicts: Vec::new(),
                },
                arch: CpuArch::SuperH,
                inferred_flash_base: 0,
                code_xref_count: 12,
                is_bike: false,
                prefer_little_endian: true,
                preferred_include_8bit: false,
                preferred_include_32bit: false,
                preferred_shapes: vec![(8, 8)],
            },
            tables: vec![
                minimal_entry(0x1000, false, 0),
                minimal_entry(0x1000, true, 0),
                minimal_entry(0x1000, false, 256),
            ],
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
            status_label: "No Verified Checksum".to_string(),
        },
        is_stale: false,
    };

    let loaded = load_blind_v3_into_workspace_inner(&report, true, &state).expect("load blind v3");
    assert_eq!(loaded, 3);
    {
        let maps = state.maps.lock().unwrap();
        assert!(maps.iter().all(|m| m.origin.as_deref() == Some("blind_v3")));
        assert_eq!(maps.iter().filter(|m| m.column_major).count(), 1);
    }

    // Importing an XDF must preserve existing blind_v3 maps (not treat them as definitions)
    let xdf = r#"<XDFFORMAT version="1.70">
      <XDFHEADER><deftitle>Overlay Def</deftitle></XDFHEADER>
      <XDFTABLE uniqueid="0x50">
        <title>Def Spark</title>
        <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x2000" mmedelementsizebits="16" mmedrowcount="2" mmedcolcount="2" mmedtypeflags="0x2" /></XDFAXIS>
      </XDFTABLE>
    </XDFFORMAT>"#;
    let combined = parse_xdf_content_inner(xdf, &state).expect("load xdf overlay");
    assert_eq!(combined.len(), 4);
    assert_eq!(
        combined.iter().filter(|m| m.origin.as_deref() == Some("blind_v3")).count(),
        3
    );
}

#[tokio::test]
async fn desktop_draft_verify_telemetry_export_kivi_json_and_kiviproj_roundtrip() {
    let mut rom = make_rom();
    // Populate non-blank bytes at 0x2000 for the synthetic overlay XDF definition
    for i in 0..4usize {
        let v = (100 + i * 25) as u16;
        let off = 0x2000 + i * 2;
        rom[off..off + 2].copy_from_slice(&v.to_le_bytes());
    }
    let orig_sha = compute_hashes(&rom).sha256;
    let state = AppState::default();
    load_bin_data_inner(&rom, &state).expect("load rom");
    let rev = state.revisions().rom_revision;

    let report = blind_v3_scan_rom_inner(
        &rom,
        &BlindV3ScanWorkspaceRequest::default(),
        None,
        rev,
        false,
    )
    .expect("blind v3 scan");
    assert!(!report.core.tables.is_empty());

    let first_tbl = &report.core.tables[0].table;
    let reviews = set_blind_candidate_review_status_inner(
        &SetBlindCandidateReviewInput {
            address: first_tbl.address,
            rows: first_tbl.rows,
            cols: first_tbl.cols,
            cell_bits: (first_tbl.cell_bits.min(255)) as u8,
            little_endian: first_tbl.little_endian,
            is_signed: first_tbl.is_signed,
            is_float: first_tbl.is_float,
            decision: Some(BlindCandidateReviewDecision::Confirmed),
            note: Some("Desktop wave6 test confirmation".to_string()),
            expected_rom_sha256: Some(orig_sha.clone()),
        },
        &state,
    )
    .expect("record review");
    assert_eq!(reviews.len(), 1);

    let draft = generate_blind_definition_draft_inner(&report, Some("Bench Draft"), &state)
        .expect("generate draft");
    assert_eq!(draft.schema_version, 2);
    assert_eq!(draft.maps[0].maturity, DefinitionMaturityState::UserReviewedDraft);

    let verified = verify_definition_draft_inner(None, true, &state).expect("verify draft");
    assert!(verified.report.passed);
    assert_ne!(verified.draft.maps[0].maturity, DefinitionMaturityState::OemAuthenticated);

    let span = (first_tbl.raw_max - first_tbl.raw_min).max(10.0);
    let telem_in = vec![TelemetryCorroborationInput {
        log_id: "road_log_01".to_string(),
        recorded_at_ms: Some(1_700_000_000),
        channels: vec![
            TelemetryChannelSample {
                channel_name: "Engine_Speed_RPM".to_string(),
                unit: Some("rpm".to_string()),
                min_value: 1050.0,
                max_value: 4400.0,
                sample_count: 100,
            },
            TelemetryChannelSample {
                channel_name: "Fuel_Pulse_Raw".to_string(),
                unit: None,
                min_value: first_tbl.raw_min + span * 0.1,
                max_value: first_tbl.raw_max - span * 0.1,
                sample_count: 100,
            },
        ],
    }];
    let telem_out = corroborate_definition_telemetry_inner(&telem_in, None, &state)
        .expect("telemetry corroboration");
    assert!(telem_out.report.matched_map_count >= 1);
    assert!(telem_out
        .draft
        .maps
        .iter()
        .all(|m| m.maturity != DefinitionMaturityState::OemAuthenticated));
    assert!(telem_out.draft.maps.iter().any(|m| {
        m.evidence_records.iter().any(|ev| {
            ev.signal_roots
                .iter()
                .any(|r| matches!(r, SignalRoot::RecordedTelemetryChannel { .. }))
        })
    }));

    // Exports with loss accounting
    let kivi_out = export_definition_draft_inner(BlindExportFormat::KiviJson, None, None, &state)
        .expect("kivi json export");
    let kivi_text = kivi_out.text_payload.expect("kivi json text");
    assert!(kivi_out.loss_report.unwrap().is_lossless);
    let (sniff_kind, _, _) = sniff_file_kind("draft.kividef", kivi_text.as_bytes());
    assert_eq!(sniff_kind, SmartFileKind::KiviDefinitionJson);

    let a2l_out = export_definition_draft_inner(BlindExportFormat::A2lDraft, None, None, &state)
        .expect("a2l export");
    assert!(!a2l_out.loss_report.unwrap().is_lossless);
    assert!(parse_a2l(a2l_out.text_payload.as_deref().unwrap()).is_ok());

    let ols_out = export_definition_draft_inner(BlindExportFormat::Ols, None, None, &state)
        .expect("ols export");
    assert_eq!(
        ols_out.loss_report.as_ref().unwrap().items[0].code,
        "ols_binary_snapshot_omits_maps"
    );

    // .kiviproj bundle preserves blind_reviews AND generated_definition_draft
    let bundle_json =
        export_kiviproj_bundle_inner(Some("BenchROM"), Vec::new(), &state).expect("export kiviproj");

    let state_reopened = AppState::default();
    let outcome = import_files_batch_smart_inner(
        &[SmartImportFileInput {
            file_name: "bench.kiviproj".to_string(),
            path: None,
            bytes: Some(bundle_json.as_bytes().to_vec()),
            bytes_b64: None,
            force_apply: false,
            base_address: None,
            decryption_key_hex: None,
            password: None,
        }],
        None,
        &state_reopened,
    )
    .await
    .expect("smart import kiviproj");

    assert!(outcome.loaded_project);
    assert_eq!(outcome.blind_reviews.len(), 1);
    let restored_draft = outcome
        .generated_definition_draft
        .expect("Smart Import .kiviproj must restore generated_definition_draft");
    assert_eq!(restored_draft.title, "Bench Draft");
    assert_eq!(restored_draft.rom_sha256, orig_sha);

    // Also test Smart Import of .kivi.json v2 draft directly
    let state_def_import = AppState::default();
    load_bin_data_inner(&rom, &state_def_import).expect("load rom into fresh state");
    let json_import_outcome = import_files_batch_smart_inner(
        &[SmartImportFileInput {
            file_name: "bench.kivi.json".to_string(),
            path: None,
            bytes: Some(kivi_text.as_bytes().to_vec()),
            bytes_b64: None,
            force_apply: false,
            base_address: None,
            decryption_key_hex: None,
            password: None,
        }],
        None,
        &state_def_import,
    )
    .await
    .expect("smart import kivi.json");
    assert!(json_import_outcome.loaded_definitions);
    assert!(!json_import_outcome.maps.is_empty());

    // Direct bundle import preserves baseline ROM hash without mutating ROM
    let direct_reopen = import_kiviproj_bundle_inner(&bundle_json, &AppState::default())
        .expect("direct kiviproj import");
    assert_eq!(direct_reopen.session.baseline_sha256.as_deref(), Some(orig_sha.as_str()));
    assert!(direct_reopen.generated_definition_draft.is_some());
}
