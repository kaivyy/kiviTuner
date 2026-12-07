use std::sync::Arc;
use kivi_core::types::{DType, Endian};
use kivi_defs::model::{AxisDef, AxisSource, MapDef, MapKind, Scaling};
use kivi_scanner::pair_verify::MatchLevel;
use kivituner::commands::{
    analyze_workspace_memory_map_inner, correlate_telemetry_inner,
    get_rom_session_summary_inner, import_files_batch_smart_inner, inspect_file_smart_inner,
    load_bin_data_inner, open_rom_document_bytes_inner, parse_xdf_content_inner,
    patch_map_cells_inner, port_definitions_across_roms_inner, sniff_file_kind,
    switch_rom_document_inner, sync_workspace_maps_inner, undo_rom_edit_inner,
    unload_workspace_definitions_inner, update_map_matrix_inner,
    verify_workspace_definitions_inner, with_expected_doc_guard, CellWriteInput,
    CorrelateTelemetryRequest, PortAcrossRomsRequest, SmartFileKind, SmartImportFileInput,
};
use kivituner::AppState;

fn build_smooth_rom(size: usize, table_offset: usize, axis_offset: usize) -> Vec<u8> {
    let mut rom = vec![0x00u8; size];
    for t in 0..4usize {
        let base = table_offset + t * 0x100;
        for r in 0..8usize {
            for c in 0..8usize {
                let off = base + (r * 8 + c) * 2;
                let val = (800 + t * 120 + r * 90 + c * 65) as u16;
                rom[off..off + 2].copy_from_slice(&val.to_le_bytes());
            }
        }
    }
    for i in 0..8usize {
        let xoff = axis_offset + i * 2;
        let xval = (1000 + i * 500) as u16;
        rom[xoff..xoff + 2].copy_from_slice(&xval.to_le_bytes());

        let yoff = axis_offset + 16 + i * 2;
        let yval = (20 + i * 15) as u16;
        rom[yoff..yoff + 2].copy_from_slice(&yval.to_le_bytes());
    }
    rom
}

fn build_xdf(title: &str, addr: usize, axis_addr: usize) -> String {
    let a1 = addr;
    let a2 = addr + 0x100;
    let a3 = addr + 0x200;
    let a4 = addr + 0x300;
    format!(
        r#"<XDFFORMAT version="1.70">
  <XDFHEADER>
    <deftitle>{title}</deftitle>
  </XDFHEADER>
  <XDFTABLE uniqueid="0x101" flags="0x0">
    <title>Fuel Main Smooth</title>
    <XDFAXIS id="x" uniqueid="0x0">
      <EMBEDDEDDATA mmedaddress="0x{axis_x:X}" mmedelementsizebits="16" mmedcolcount="8" mmedtypeflags="0x02" />
      <indexcount>8</indexcount>
      <units>RPM</units>
      <MATH equation="X"><VAR id="X" /></MATH>
    </XDFAXIS>
    <XDFAXIS id="y" uniqueid="0x0">
      <EMBEDDEDDATA mmedaddress="0x{axis_y:X}" mmedelementsizebits="16" mmedrowcount="8" mmedtypeflags="0x02" />
      <indexcount>8</indexcount>
      <units>kPa</units>
      <MATH equation="X"><VAR id="X" /></MATH>
    </XDFAXIS>
    <XDFAXIS id="z">
      <EMBEDDEDDATA mmedaddress="0x{a1:X}" mmedelementsizebits="16" mmedrowcount="8" mmedcolcount="8" mmedtypeflags="0x02" />
      <units>mg/stk</units>
      <MATH equation="X * 0.1"><VAR id="X" /></MATH>
    </XDFAXIS>
  </XDFTABLE>
  <XDFTABLE uniqueid="0x102" flags="0x0">
    <title>Ignition Smooth</title>
    <XDFAXIS id="x" uniqueid="0x0">
      <EMBEDDEDDATA mmedaddress="0x{axis_x:X}" mmedelementsizebits="16" mmedcolcount="8" mmedtypeflags="0x02" />
      <indexcount>8</indexcount>
      <units>RPM</units>
      <MATH equation="X"><VAR id="X" /></MATH>
    </XDFAXIS>
    <XDFAXIS id="y" uniqueid="0x0">
      <EMBEDDEDDATA mmedaddress="0x{axis_y:X}" mmedelementsizebits="16" mmedrowcount="8" mmedtypeflags="0x02" />
      <indexcount>8</indexcount>
      <units>kPa</units>
      <MATH equation="X"><VAR id="X" /></MATH>
    </XDFAXIS>
    <XDFAXIS id="z">
      <EMBEDDEDDATA mmedaddress="0x{a2:X}" mmedelementsizebits="16" mmedrowcount="8" mmedcolcount="8" mmedtypeflags="0x02" />
      <units>deg</units>
      <MATH equation="X * 0.1"><VAR id="X" /></MATH>
    </XDFAXIS>
  </XDFTABLE>
  <XDFTABLE uniqueid="0x103" flags="0x0">
    <title>Boost Target Smooth</title>
    <XDFAXIS id="x" uniqueid="0x0">
      <EMBEDDEDDATA mmedaddress="0x{axis_x:X}" mmedelementsizebits="16" mmedcolcount="8" mmedtypeflags="0x02" />
      <indexcount>8</indexcount>
      <units>RPM</units>
      <MATH equation="X"><VAR id="X" /></MATH>
    </XDFAXIS>
    <XDFAXIS id="y" uniqueid="0x0">
      <EMBEDDEDDATA mmedaddress="0x{axis_y:X}" mmedelementsizebits="16" mmedrowcount="8" mmedtypeflags="0x02" />
      <indexcount>8</indexcount>
      <units>kPa</units>
      <MATH equation="X"><VAR id="X" /></MATH>
    </XDFAXIS>
    <XDFAXIS id="z">
      <EMBEDDEDDATA mmedaddress="0x{a3:X}" mmedelementsizebits="16" mmedrowcount="8" mmedcolcount="8" mmedtypeflags="0x02" />
      <units>kPa</units>
      <MATH equation="X * 0.1"><VAR id="X" /></MATH>
    </XDFAXIS>
  </XDFTABLE>
  <XDFTABLE uniqueid="0x104" flags="0x0">
    <title>Torque Limit Smooth</title>
    <XDFAXIS id="x" uniqueid="0x0">
      <EMBEDDEDDATA mmedaddress="0x{axis_x:X}" mmedelementsizebits="16" mmedcolcount="8" mmedtypeflags="0x02" />
      <indexcount>8</indexcount>
      <units>RPM</units>
      <MATH equation="X"><VAR id="X" /></MATH>
    </XDFAXIS>
    <XDFAXIS id="y" uniqueid="0x0">
      <EMBEDDEDDATA mmedaddress="0x{axis_y:X}" mmedelementsizebits="16" mmedrowcount="8" mmedtypeflags="0x02" />
      <indexcount>8</indexcount>
      <units>kPa</units>
      <MATH equation="X"><VAR id="X" /></MATH>
    </XDFAXIS>
    <XDFAXIS id="z">
      <EMBEDDEDDATA mmedaddress="0x{a4:X}" mmedelementsizebits="16" mmedrowcount="8" mmedcolcount="8" mmedtypeflags="0x02" />
      <units>Nm</units>
      <MATH equation="X * 0.1"><VAR id="X" /></MATH>
    </XDFAXIS>
  </XDFTABLE>
</XDFFORMAT>"#,
        axis_x = axis_addr,
        axis_y = axis_addr + 16,
    )
}

#[test]
fn sniff_detects_format_by_content_ignoring_wrong_extension() {
    let xdf = b"<XDFFORMAT version=\"1.70\"><XDFHEADER /></XDFFORMAT>";
    let (kind, conf, _) = sniff_file_kind("mislabeled.txt", xdf);
    assert_eq!(kind, SmartFileKind::Xdf);
    assert!(conf > 0.9);

    let hex = b":0400000001020304F2\n:00000001FF\n";
    let (kind_hex, _, _) = sniff_file_kind("payload.bin", hex);
    assert_eq!(kind_hex, SmartFileKind::HexSrec);

    let mut sgo = vec![0u8; 0x40];
    sgo[..16].copy_from_slice(b"SGML Object File");
    let (kind_sgo, _, _) = sniff_file_kind("raw_blob.rom", &sgo);
    assert_eq!(kind_sgo, SmartFileKind::Sgo);
}

#[tokio::test]
async fn smart_batch_import_orders_rom_before_definition_and_gates_mismatch() {
    let state = AppState::default();
    let rom = build_smooth_rom(8192, 0x200, 0x1000);
    let xdf = build_xdf("Smooth Test", 0x200, 0x1000);

    // Put XDF FIRST in batch; smart import must load ROM first, then hydrate & verify XDF.
    let outcome = import_files_batch_smart_inner(
        &[
            SmartImportFileInput {
                file_name: "defs.xdf".to_string(),
                path: None,
                bytes: Some(xdf.as_bytes().to_vec()),
                bytes_b64: None,
                force_apply: false,
                base_address: None,
                decryption_key_hex: None,
                password: None,
            },
            SmartImportFileInput {
                file_name: "tune.bin".to_string(),
                path: None,
                bytes: Some(rom.clone()),
                bytes_b64: None,
                force_apply: false,
                base_address: None,
                decryption_key_hex: None,
                password: None,
            },
        ],
        None,
        &state,
    )
    .await
    .expect("batch import succeeds");

    assert!(outcome.loaded_rom, "errors={:?}", outcome.errors);
    assert!(
        outcome.loaded_definitions,
        "awaiting={} errors={:?} warnings={:?} verification={:?}",
        outcome.awaiting_confirmation,
        outcome.errors,
        outcome.warnings,
        outcome.verification
    );
    assert!(!outcome.awaiting_confirmation);
    assert_eq!(outcome.maps.len(), 4);
    assert_eq!(outcome.verification.as_ref().unwrap().match_level, MatchLevel::Verified);
    assert!(outcome.maps[0].x_axis.as_ref().unwrap().values.len() == 8);
    assert!(outcome.session.workspace_revision >= 2);

    // Now test mismatch confirmation gate on erased (0xFF) ROM!
    let state_mismatch = AppState::default();
    let blank_rom = vec![0xFFu8; 8192];
    let bad_xdf = build_xdf("Mismatched Def", 0x200, 0x1000);

    let gated = import_files_batch_smart_inner(
        &[
            SmartImportFileInput {
                file_name: "erased.bin".to_string(),
                path: None,
                bytes: Some(blank_rom.clone()),
                bytes_b64: None,
                force_apply: false,
                base_address: None,
                decryption_key_hex: None,
                password: None,
            },
            SmartImportFileInput {
                file_name: "wrong.xdf".to_string(),
                path: None,
                bytes: Some(bad_xdf.as_bytes().to_vec()),
                bytes_b64: None,
                force_apply: false,
                base_address: None,
                decryption_key_hex: None,
                password: None,
            },
        ],
        None,
        &state_mismatch,
    )
    .await
    .expect("gated batch import");

    assert!(gated.loaded_rom);
    assert!(!gated.loaded_definitions);
    assert!(gated.awaiting_confirmation);
    assert_eq!(gated.mismatch_file_name.as_deref(), Some("wrong.xdf"));
    assert_eq!(gated.maps.len(), 0);
    assert_eq!(gated.verification.as_ref().unwrap().match_level, MatchLevel::Mismatch);

    // Inspect individually verifies the same verdict.
    let insp = inspect_file_smart_inner("wrong.xdf", None, Some(bad_xdf.as_bytes()), &state_mismatch)
        .expect("inspect");
    assert_eq!(insp.kind, SmartFileKind::Xdf);
    assert_eq!(insp.verification.unwrap().match_level, MatchLevel::Mismatch);

    // Force apply bypasses the confirmation gate.
    let forced = import_files_batch_smart_inner(
        &[SmartImportFileInput {
            file_name: "wrong.xdf".to_string(),
            path: None,
            bytes: Some(bad_xdf.as_bytes().to_vec()),
            bytes_b64: None,
            force_apply: true,
            base_address: None,
            decryption_key_hex: None,
            password: None,
        }],
        None,
        &state_mismatch,
    )
    .await
    .expect("forced import");
    assert!(forced.loaded_definitions);
    assert!(!forced.awaiting_confirmation);
    assert_eq!(forced.maps.len(), 4);

    // Encrypted XDF without password requests user password, then succeeds when supplied.
    let enc_xdf = kivi_defs::xdf::crypto::encrypt_password_protected_xdf_for_test(
        xdf.as_bytes(),
        "tuner-owner-pw",
    );
    let locked = import_files_batch_smart_inner(
        &[SmartImportFileInput {
            file_name: "locked.xdf".to_string(),
            bytes: Some(enc_xdf.clone()),
            ..Default::default()
        }],
        None,
        &state,
    )
    .await
    .expect("locked outcome");
    assert!(locked.awaiting_confirmation);
    assert_eq!(locked.password_required_file_name.as_deref(), Some("locked.xdf"));

    let unlocked = import_files_batch_smart_inner(
        &[SmartImportFileInput {
            file_name: "locked.xdf".to_string(),
            bytes: Some(enc_xdf),
            force_apply: true,
            password: Some("tuner-owner-pw".to_string()),
            ..Default::default()
        }],
        None,
        &state,
    )
    .await
    .expect("unlocked outcome");
    assert!(unlocked.loaded_definitions);
    assert_eq!(unlocked.maps.len(), 4);
}

#[test]
fn verify_workspace_and_memory_map_and_auto_port_work_end_to_end() {
    let state = AppState::default();
    let mut src_rom = build_smooth_rom(8192, 0x400, 0x1000);
    // Distinct 8-byte signature around constant at 0x900 so auto-port context matches.
    src_rom[0x8F8..0x900].copy_from_slice(b"SIG_PRE!");
    src_rom[0x900..0x902].copy_from_slice(&7500u16.to_le_bytes());
    src_rom[0x902..0x90A].copy_from_slice(b"SIG_POST");

    let mut dst_rom = build_smooth_rom(8192, 0x1200, 0x1A00);
    dst_rom[0x1738..0x1740].copy_from_slice(b"SIG_PRE!");
    dst_rom[0x1740..0x1742].copy_from_slice(&7600u16.to_le_bytes());
    dst_rom[0x1742..0x174A].copy_from_slice(b"SIG_POST");

    open_rom_document_bytes_inner(Some("src"), Some("Src.bin"), None, &src_rom, &state).unwrap();
    let make_smooth_map = |id: &str, name: &str, addr: usize| MapDef {
        id: id.to_string(),
        name: name.to_string(),
        category: "Fuel".to_string(),
        address: addr,
        rows: 8,
        cols: 8,
        dtype: DType::U16,
        endian: Endian::Little,
        scaling: Scaling {
            equation: "X * 0.1".to_string(),
            unit: "ms".to_string(),
            decimals: 1,
        },
        x_axis: Some(AxisDef {
            address: 0x1000,
            length: 8,
            dtype: DType::U16,
            endian: Endian::Little,
            source: AxisSource::InternalPure,
            ..Default::default()
        }),
        y_axis: Some(AxisDef {
            address: 0x1010,
            length: 8,
            dtype: DType::U16,
            endian: Endian::Little,
            source: AxisSource::InternalPure,
            ..Default::default()
        }),
        ..Default::default()
    };
    let maps = vec![
        make_smooth_map("fuel", "Fuel Main", 0x400),
        make_smooth_map("ign", "Ignition Main", 0x500),
        make_smooth_map("boost", "Boost Target", 0x600),
        make_smooth_map("torq", "Torque Limit", 0x700),
        MapDef {
            id: "rev".to_string(),
            name: "Rev Limit".to_string(),
            category: "Limiters".to_string(),
            address: 0x900,
            rows: 1,
            cols: 1,
            dtype: DType::U16,
            endian: Endian::Little,
            kind: MapKind::Constant,
            ..Default::default()
        },
    ];
    sync_workspace_maps_inner(maps, &state).unwrap();

    // Verify & Memory Map on src
    let verdict = verify_workspace_definitions_inner(&state).unwrap();
    assert_eq!(verdict.match_level, MatchLevel::Verified);
    let mem_map = analyze_workspace_memory_map_inner(None, &state).unwrap();
    assert_eq!(mem_map.rom_size, 8192);
    assert!(mem_map.calibration_bytes > 0);
    assert!(!mem_map.blocks.is_empty());

    // Open target doc & port across ROMs
    open_rom_document_bytes_inner(Some("dst"), Some("Dst.bin"), None, &dst_rom, &state).unwrap();
    let port_res = port_definitions_across_roms_inner(
        &PortAcrossRomsRequest {
            source_doc_id: Some("src".to_string()),
            source_rom_bytes: None,
            source_maps: None,
            target_doc_id: Some("dst".to_string()),
            target_rom_bytes: None,
            target_rom_path: None,
            options: None,
            apply_to_workspace: true,
        },
        &state,
    )
    .expect("auto port succeeds");

    assert!(port_res.applied_to_workspace);
    assert_eq!(port_res.report.ported_maps, 4);
    assert_eq!(port_res.report.ported_constants, 1);
    let ported_fuel = port_res.ported_maps.iter().find(|m| m.name == "Fuel Main").unwrap();
    assert_eq!(ported_fuel.address, 0x1200);
    let ported_rev = port_res.ported_maps.iter().find(|m| m.name == "Rev Limit").unwrap();
    assert_eq!(ported_rev.address, 0x1740);

    switch_rom_document_inner("dst", &state).unwrap();
    let dst_verdict = verify_workspace_definitions_inner(&state).unwrap();
    assert_eq!(dst_verdict.match_level, MatchLevel::Verified, "{:?}", dst_verdict);
}

#[tokio::test]
async fn concurrent_rom_xdf_edit_correlate_tasks_keep_revisions_monotonic_and_no_deadlock() {
    let state = Arc::new(AppState::default());
    let rom = build_smooth_rom(8192, 0x200, 0x1000);
    let xdf = build_xdf("Concurrent Test", 0x200, 0x1000);
    load_bin_data_inner(&rom, &state).unwrap();
    let loaded_maps = parse_xdf_content_inner(&xdf, &state).unwrap();
    let first_map = loaded_maps[0].clone();

    let s1 = Arc::clone(&state);
    let xdf_clone = xdf.clone();
    let t_defs = tokio::spawn(async move {
        for _ in 0..25 {
            let parsed = parse_xdf_content_inner(&xdf_clone, &s1).unwrap();
            assert_eq!(parsed.len(), 4);
            assert_eq!(parsed[0].x_axis.as_ref().unwrap().values.len(), 8);
            tokio::task::yield_now().await;
        }
    });

    let s2 = Arc::clone(&state);
    let map_edit = first_map.clone();
    let t_edits = tokio::spawn(async move {
        for i in 0..25u16 {
            let val = 100.0 + (i as f64);
            patch_map_cells_inner(
                &map_edit,
                &[CellWriteInput {
                    row: 0,
                    col: 0,
                    value: val,
                }],
                None,
                &s2,
            )
            .unwrap();
            let _ = undo_rom_edit_inner(&s2).unwrap();
            tokio::task::yield_now().await;
        }
    });

    let s3 = Arc::clone(&state);
    let map_id = first_map.id.clone();
    let t_corr = tokio::spawn(async move {
        for i in 0..25u64 {
            let summary = get_rom_session_summary_inner(&s3).unwrap();
            assert!(summary.loaded);
            assert!(summary.workspace_revision >= 1);
            let _ = correlate_telemetry_inner(
                CorrelateTelemetryRequest {
                    request_id: Some(format!("corr-{i}")),
                    source_epoch: Some(i),
                    table_id: Some(map_id.clone()),
                    map_def: None,
                    frame: Some(kivi_protocol::model::TelemetryFrame {
                        timestamp_ms: i * 50,
                        sequence: i,
                        is_simulated: true,
                        rpm: 2500.0,
                        tps: 30.0,
                        map_kpa: 60.0,
                        ect_c: 85.0,
                        iat_c: 28.0,
                        battery_volts: 13.9,
                        ignition_advance_deg: 22.0,
                        injector_pulse_width_ms: 4.1,
                        afr: 13.8,
                        speed_kph: 70.0,
                        gear: 3,
                        status_flags: Default::default(),
                    }),
                    binding_config: None,
                },
                &s3,
            )
            .await
            .unwrap();
            tokio::task::yield_now().await;
        }
    });

    t_defs.await.unwrap();
    t_edits.await.unwrap();
    t_corr.await.unwrap();

    let final_rev = state.revisions();
    assert!(final_rev.rom_revision >= 51);
    assert!(final_rev.maps_revision >= 26);
    assert!(final_rev.workspace_revision >= final_rev.rom_revision + final_rev.maps_revision - 1);
}

#[tokio::test]
async fn loading_xdf_preserves_blind_and_custom_maps_and_unload_keeps_rom() {
    let state = AppState::default();
    let rom = build_smooth_rom(8192, 0x200, 0x1000);
    load_bin_data_inner(&rom, &state).expect("load rom");

    let blind_map = MapDef {
        id: "blind_fuel_0x400".to_string(),
        unique_id: Some("blind_fuel_0x400".to_string()),
        name: "Blind Fuel Table".to_string(),
        category: "Auto-Detected (Fuel)".to_string(),
        origin: Some("blind_scan".to_string()),
        address: 0x400,
        rows: 8,
        cols: 8,
        dtype: DType::U16,
        endian: Endian::Little,
        scaling: Scaling {
            equation: "X".to_string(),
            unit: "".to_string(),
            decimals: 0,
        },
        ..Default::default()
    };
    let custom_map = MapDef {
        id: "map_custom_0x500".to_string(),
        unique_id: Some("map_custom_0x500".to_string()),
        name: "Custom Boost".to_string(),
        category: "Custom Tables".to_string(),
        origin: Some("custom".to_string()),
        address: 0x500,
        rows: 4,
        cols: 4,
        dtype: DType::U16,
        endian: Endian::Little,
        scaling: Scaling {
            equation: "X".to_string(),
            unit: "".to_string(),
            decimals: 0,
        },
        ..Default::default()
    };
    sync_workspace_maps_inner(vec![blind_map, custom_map], &state).expect("sync initial maps");

    let xdf = build_xdf("Overlay XDF", 0x200, 0x1000);
    let outcome = import_files_batch_smart_inner(
        &[SmartImportFileInput {
            file_name: "overlay.xdf".to_string(),
            path: None,
            bytes: Some(xdf.as_bytes().to_vec()),
            bytes_b64: None,
            force_apply: true,
            base_address: None,
            decryption_key_hex: None,
            password: None,
        }],
        None,
        &state,
    )
    .await
    .expect("smart import xdf succeeds");

    assert!(outcome.loaded_definitions);
    assert_eq!(
        outcome.maps.iter().filter(|m| m.address == 0x400).count(),
        1
    );
    let upgraded_400 = outcome
        .maps
        .iter()
        .find(|m| m.address == 0x400)
        .expect("0x400 map");
    assert!(upgraded_400
        .source_records
        .iter()
        .any(|r| r.original_id == "blind_fuel_0x400"));
    assert!(upgraded_400
        .source_records
        .iter()
        .any(|r| r.source_format == "xdf"));
    assert!(outcome.maps.iter().any(|m| m.id == "map_custom_0x500"));
    assert!(outcome.maps.iter().any(|m| m.name == "Fuel Main Smooth"));

    let surviving = unload_workspace_definitions_inner(&state).expect("unload xdf definitions");
    let surviving_ids: Vec<&str> = surviving.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(surviving_ids, vec!["blind_fuel_0x400", "map_custom_0x500"]);

    let summary = get_rom_session_summary_inner(&state).expect("rom summary");
    assert!(summary.loaded, "ROM must stay loaded after unloading XDF definitions");
    assert_eq!(summary.size, 8192);
}

#[tokio::test]
async fn smart_import_handles_dq250_xml_ecuflash_include_and_malformed_xdf_warnings() {
    let state = AppState::default();
    let dq_xml = r##"<ecus><ecu_struct>
      <map name="Gear Clamp" type="3" class="Torque">
        <data offset="#100" storagetype="uint16" metric="Nm" format="%.2f" func_2val="[x]*.01" />
        <rows default="1" storagetype="uint8" count="2" metric="Gear" func_2val="[x]" />
        <cols offset="#120" storagetype="uint16" count="2" metric="%" func_2val="[x]*.1" />
      </map>
    </ecu_struct></ecus>"##;
    let (kind, _, _) = sniff_file_kind("F49M_DSG_conv.xml", dq_xml.as_bytes());
    assert_eq!(kind, SmartFileKind::EcuXml);

    let dq_outcome = import_files_batch_smart_inner(
        &[SmartImportFileInput {
            file_name: "F49M_DSG_conv.xml".to_string(),
            path: None,
            bytes: Some(dq_xml.as_bytes().to_vec()),
            bytes_b64: None,
            force_apply: true,
            base_address: None,
            decryption_key_hex: None,
            password: None,
        }],
        None,
        &state,
    )
    .await
    .expect("DQ250 smart import");
    assert!(dq_outcome.loaded_definitions);
    assert_eq!(dq_outcome.maps.len(), 1);
    assert_eq!(dq_outcome.maps[0].address, 0x100);

    let dir = std::env::temp_dir().join(format!("kivi_tauri_wave3_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let base_p = dir.join("TAURI_BASE_EcuFlash.xml");
    let leaf_p = dir.join("TAURI_LEAF_EcuFlash.xml");
    std::fs::write(
        &base_p,
        r#"<rom><romid><xmlid>TAURI_BASE</xmlid></romid>
          <scaling name="psi16" units="psi" toexpr="x*0.1" format="%.1f" storagetype="uint16" endian="big" />
          <table name="Target Rail" type="2D" scaling="psi16">
            <table name="RPM" type="Y Axis" elements="4" scaling="psi16" />
          </table>
        </rom>"#,
    )
    .unwrap();
    let leaf_xml = r#"<rom><romid><xmlid>TAURI_LEAF</xmlid></romid><include>TAURI_BASE</include>
      <table name="Target Rail" address="0200"><table name="RPM" address="0240" /></table></rom>"#;
    std::fs::write(&leaf_p, leaf_xml).unwrap();

    let ef_outcome = import_files_batch_smart_inner(
        &[SmartImportFileInput {
            file_name: "TAURI_LEAF_EcuFlash.xml".to_string(),
            path: Some(leaf_p.to_string_lossy().into_owned()),
            bytes: None,
            bytes_b64: None,
            force_apply: true,
            base_address: None,
            decryption_key_hex: None,
            password: None,
        }],
        None,
        &state,
    )
    .await
    .expect("EcuFlash path include smart import");
    assert!(ef_outcome.loaded_definitions);
    assert_eq!(ef_outcome.maps.len(), 2);
    assert!(ef_outcome
        .maps
        .iter()
        .any(|m| m.address == 0x0100 && m.name == "Gear Clamp"));
    let ef_map = ef_outcome
        .maps
        .iter()
        .find(|m| m.address == 0x0200)
        .expect("EcuFlash Target Rail");
    assert_eq!(ef_map.rows, 4);
    let _ = std::fs::remove_dir_all(&dir);

    let typo_xdf = r#"<XDFFORMAT version="1.70">
      <XDFHEADER><deftitle>Typo</deftitle></XDFHEADER>
      <XDFTABLE uniqueid="0x1">
        <title>Fuel</title>
        <XDFAXIS id="x">
          <EMBEDDEDDATA mmedaddress="0x10" mmedelementsizebits="8" mmedcolcount="2" />
          <indexcount>2/indexcount>
        </XDFAXIS>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x20" mmedelementsizebits="8" mmedrowcount="1" mmedcolcount="2" />
        </XDFAXIS>
      </XDFTABLE>
    </XDFFORMAT>"#;
    let xdf_outcome = import_files_batch_smart_inner(
        &[SmartImportFileInput {
            file_name: "typo.xdf".to_string(),
            path: None,
            bytes: Some(typo_xdf.as_bytes().to_vec()),
            bytes_b64: None,
            force_apply: true,
            base_address: None,
            decryption_key_hex: None,
            password: None,
        }],
        None,
        &state,
    )
    .await
    .expect("recoverable XDF import");
    assert!(xdf_outcome.loaded_definitions);
    assert!(
        xdf_outcome.warnings.iter().any(|w| w.contains("indexcount")),
        "expected XDF recovery warning, got: {:?}",
        xdf_outcome.warnings
    );
}

#[tokio::test]
async fn smart_import_discloses_sparse_vbf_segment_gaps_and_huge_span() {
    use kivi_checksum::primitives::crc16_ccitt;
    use kivi_formats::vbf::{serialize_to_vbf, FirmwareMemorySegment};

    let vbf_seg = |addr: u32, data: Vec<u8>| FirmwareMemorySegment {
        start_address: addr,
        crc16_ccitt: crc16_ccitt(&data),
        data,
    };

    let state = AppState::default();
    let vbf_with_gap = serialize_to_vbf(
        "TEST_GAP_PART",
        &[
            vbf_seg(0x0001_0000, vec![0xAA; 64]),
            vbf_seg(0x0001_0400, vec![0xBB; 64]),
        ],
    );
    let out_gap = import_files_batch_smart_inner(
        &[SmartImportFileInput {
            file_name: "sparse_gap.vbf".to_string(),
            path: None,
            bytes: Some(vbf_with_gap),
            bytes_b64: None,
            force_apply: true,
            base_address: None,
            decryption_key_hex: None,
            password: None,
        }],
        None,
        &state,
    )
    .await
    .expect("sparse VBF gap import");
    assert!(out_gap.loaded_rom);
    assert!(
        out_gap.warnings.iter().any(|w| w.contains("gap B filled with 0xFF")),
        "expected sparse gap warning, got: {:?}",
        out_gap.warnings
    );

    let vbf_wide = serialize_to_vbf(
        "TEST_WIDE_PART",
        &[
            vbf_seg(0x0000_1000, vec![0x11; 32]),
            vbf_seg(0x0400_1000, vec![0x22; 32]),
        ],
    );
    let out_wide = import_files_batch_smart_inner(
        &[SmartImportFileInput {
            file_name: "sparse_wide.vbf".to_string(),
            path: None,
            bytes: Some(vbf_wide),
            bytes_b64: None,
            force_apply: true,
            base_address: None,
            decryption_key_hex: None,
            password: None,
        }],
        None,
        &state,
    )
    .await
    .expect("wide VBF import");
    assert!(out_wide.loaded_rom);
    assert!(
        out_wide
            .warnings
            .iter()
            .any(|w| w.contains("exceeds 32 MiB flat assembly cap")),
        "expected wide sparse truncation warning, got: {:?}",
        out_wide.warnings
    );
}

#[test]
fn update_map_matrix_returns_outcome_and_expected_doc_guard_blocks_stale_doc() {
    let state = AppState::default();
    let rom_a = vec![0x10u8; 512];
    let rom_b = vec![0x20u8; 512];
    let sum_a = open_rom_document_bytes_inner(
        Some("doc-a"),
        Some("DocA"),
        None,
        &rom_a,
        &state,
    )
    .expect("open doc A");
    let doc_a_id = sum_a.active_doc_id.expect("doc-a id");

    let map_def = MapDef {
        id: "m_test".to_string(),
        name: "Test Table".to_string(),
        category: "Fuel".to_string(),
        address: 0x40,
        rows: 1,
        cols: 2,
        dtype: DType::U8,
        endian: Endian::Little,
        scaling: Scaling {
            equation: "X".to_string(),
            unit: "raw".to_string(),
            decimals: 0,
        },
        kind: MapKind::Table,
        ..MapDef::default()
    };
    sync_workspace_maps_inner(vec![map_def.clone()], &state).expect("sync map on doc A");

    let outcome = with_expected_doc_guard(&state, Some(&doc_a_id), || {
        update_map_matrix_inner(&map_def, &[vec![42.0, 43.0]], &state)
    })
    .expect("update_map_matrix on active doc-a");
    assert_eq!(outcome.applied_cells, 2);
    assert_eq!(outcome.changed_bytes, 2);
    assert!(outcome.undo.can_undo);
    assert!(outcome.rom_revision >= 1);

    // Switch to Doc B, then try mutating with stale expected_doc_id = doc-a -> rejected before mutation!
    let sum_b = open_rom_document_bytes_inner(
        Some("doc-b"),
        Some("DocB"),
        None,
        &rom_b,
        &state,
    )
    .expect("open doc B");
    let doc_b_id = sum_b.active_doc_id.expect("doc-b id");
    let doc_b_sha_before = get_rom_session_summary_inner(&state)
        .expect("summary B")
        .hashes
        .expect("hashes B")
        .sha256;

    let stale_err = with_expected_doc_guard(&state, Some(&doc_a_id), || {
        update_map_matrix_inner(&map_def, &[vec![99.0, 99.0]], &state)
    })
    .expect_err("stale doc-a write must be blocked while doc-b is active");
    assert!(stale_err.contains(&doc_a_id) || stale_err.contains(&doc_b_id));

    let doc_b_sha_after = get_rom_session_summary_inner(&state)
        .expect("summary B after")
        .hashes
        .expect("hashes B after")
        .sha256;
    assert_eq!(
        doc_b_sha_before, doc_b_sha_after,
        "rejected stale cross-doc write must not mutate doc-b"
    );
}
