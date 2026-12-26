//! Comprehensive Phase 6B-5 offline domain parity tests covering all 6 domains
//! and safety boundaries (`#![forbid(unsafe_code)]`, immutable stock ROM, shadow-only repair,
//! and unconditional `EditError::HardwareWriteForbidden`).

use std::fs;
use std::time::{Duration, Instant};

use kivi_checksum::xdf_checksum::parse_xdf_checksums;
use kivi_core::memory_map::MemoryMap;
use kivi_core::types::{DType, Endian};
use kivi_diff::AddressCompatibility;
use kivi_formats::vbf::{serialize_to_vbf, FirmwareMemorySegment};
use kivi_physics::airflow_dynamics::CompressibleThrottleFlow;
use kivi_physics::axis_rescaling::InjectorScaler;
use kivi_physics::chemistry::FlexFuelCalculator;
use kivi_physics::fuel::{FuelInjector, FuelType};
use kivi_physics::ignition::WiebeCombustionModel;
use kivi_physics::sensors::MapSensor;
use kivi_physics::torque::TorqueStructureEngine;
use kivi_physics::transients::{DfcoController, DfcoState};

use crate::app::{PilotApp, ScannerTab, ToolkitTab};
use crate::checksum_engine::{
    extract_xdf_checksums_from_bytes, repair_session_checksums_shadow_only,
    verify_session_checksums,
};
use crate::document::{DocumentSession, EditError, EditOutcome};
use crate::domain_diff::{
    compare_sessions_for_multi_rom, compute_domain_diff, regions_to_diff_clusters,
};
use crate::file_workflow::{sniff_format, SniffedKind};
use crate::formats_import::{
    inspect_oem_container_bytes, parse_a2l_str_validated, parse_damos_str_validated,
    parse_kp_bytes_validated, parse_ols_bytes_validated,
};
use crate::project_bundle::{
    checkout_checkpoint, create_checkpoint, decode_base64, encode_base64, load_kiviproj_from_path,
    parse_kiviproj_bytes, save_kiviproj_atomic, KIVIPROJ_FORMAT_VERSION,
};
use crate::scanner_engine::{
    init_bounded_scanner_pool, promote_candidate_to_session, AsyncScannerWorker,
    DomainScanCandidate,
};

#[test]
fn formats_sniffer_and_offline_importers_lock_oob_and_verify_containers() {
    assert_eq!(
        sniff_format(std::path::Path::new("m.a2l"), b""),
        SniffedKind::A2l
    );
    assert_eq!(
        sniff_format(std::path::Path::new("m.kp"), b""),
        SniffedKind::Kp
    );
    assert_eq!(
        sniff_format(std::path::Path::new("m.dam"), b""),
        SniffedKind::Damos
    );
    assert_eq!(
        sniff_format(std::path::Path::new("m.ols"), b""),
        SniffedKind::Ols
    );
    assert_eq!(
        sniff_format(std::path::Path::new("p.kiviproj"), b""),
        SniffedKind::KiviProj
    );
    assert_eq!(
        sniff_format(std::path::Path::new("f.vbf"), b""),
        SniffedKind::OemContainer("VBF")
    );
    assert_eq!(
        sniff_format(std::path::Path::new("f.frf"), b""),
        SniffedKind::OemContainer("FRF")
    );
    assert_eq!(
        sniff_format(std::path::Path::new("f.hex"), b""),
        SniffedKind::FirmwareHex
    );

    // 1. A2L with MEMORY_SEGMENT + valid MAP + OOB VALUE locked read_only.
    let rom = vec![0x12u8; 4096];
    let a2l = r#"
    ASAP2_VERSION 1 61
    /begin PROJECT Demo "Demo"
      /begin MODULE Mod "Mod"
        /begin MOD_PAR ""
          /begin MEMORY_SEGMENT CAL "Cal" DATA FLASH INTERN 0x80000000 0x1000 -1 -1 -1 -1 -1
          /end MEMORY_SEGMENT
        /end MOD_PAR
        /begin RECORD_LAYOUT U16Lay
          FNC_VALUES 1 UWORD ROW_DIR DIRECT
        /end RECORD_LAYOUT
        /begin COMPU_METHOD FuelScale "mg" RAT_FUNC "%.2" "mg"
          COEFFS 0 100 0 0 0 1
        /end COMPU_METHOD
        /begin CHARACTERISTIC ValidScalar "Ok scalar" VALUE 0x80000100 U16Lay 0 FuelScale 0 655
        /end CHARACTERISTIC
        /begin CHARACTERISTIC OobScalar "OOB scalar" VALUE 0x80005000 U16Lay 0 FuelScale 0 655
        /end CHARACTERISTIC
      /end MODULE
    /end PROJECT
    "#;
    let (defs, report) = parse_a2l_str_validated(a2l, &rom).expect("parse a2l");
    assert_eq!(defs.len(), 2);
    let ok_def = defs.iter().find(|d| d.name == "ValidScalar").unwrap();
    assert_eq!(ok_def.address, 0x100);
    assert!(!ok_def.read_only);
    let oob_def = defs.iter().find(|d| d.name == "OobScalar").unwrap();
    assert!(oob_def.read_only);
    assert!(report.rejected_count >= 1);

    // 2. Plaintext KP `(AR ...)` pack + malformed rejection.
    let kp_text = b"06A906032HF\nFuelMap (AR 0100)\nmg/stk\nOobMap (AR FFFF0)\n";
    let (kp_defs, kp_rep) = parse_kp_bytes_validated(kp_text, &rom).expect("parse kp");
    assert_eq!(kp_defs.len(), 2);
    assert!(
        kp_defs[0].read_only,
        "AR marker starts read-only until sized"
    );
    assert!(kp_defs[1].read_only);
    assert!(kp_rep.rejected_count >= 1);
    assert!(parse_kp_bytes_validated(b"", &rom).is_err());

    // 3. DAMOS `/UMP` + OOB lock.
    let damos = "/EPR, TESTECU;\n/EAD, $0;\n/UMP, {}, ok_map, {Test}, $0040, 257, 1, raw, 0, $FF, K;\n/UMP, {}, oob_map, {OOB}, $9000, 257, 1, raw, 0, $FF, K;\n";
    let (dam_defs, dam_rep) = parse_damos_str_validated(damos, &rom).expect("parse damos");
    assert_eq!(dam_defs.len(), 2);
    assert!(dam_rep.rejected_count >= 1);
    assert!(
        dam_defs
            .iter()
            .find(|d| d.name == "oob_map")
            .unwrap()
            .read_only
    );

    // 4. OLS invalid input error handling (must fail gracefully without panic).
    assert!(parse_ols_bytes_validated(b"not-an-ols-file", "bad.ols").is_err());

    // 5. VBF serialize -> CRC-verified read-only inspect, plus corrupted CRC rejection.
    let seg = FirmwareMemorySegment {
        start_address: 0x0001_0000,
        data: vec![0xAA; 64],
        crc16_ccitt: 0,
    };
    let mut vbf_bytes = serialize_to_vbf("SW-TEST-001", &[seg]);
    let summary = inspect_oem_container_bytes("vbf", "test.vbf", &vbf_bytes).expect("parse vbf");
    assert_eq!(summary.kind, "VBF");
    assert_eq!(summary.segments, 1);
    assert_eq!(summary.total_bytes, 64);
    assert!(summary.detail.contains("CRC16 verified"));
    let last = vbf_bytes.len() - 1;
    vbf_bytes[last] ^= 0xFF;
    assert!(inspect_oem_container_bytes("vbf", "corrupt.vbf", &vbf_bytes).is_err());

    // 6. FRF plaintext ZIP vs opaque container detection.
    let frf_zip = inspect_oem_container_bytes("frf", "a.frf", b"PK\x03\x04dummy").expect("frf zip");
    assert!(frf_zip.detail.contains("ZIP"));
    let frf_enc = inspect_oem_container_bytes("frf", "b.frf", &[0x99; 16]).expect("frf opaque");
    assert!(frf_enc.detail.contains("disabled"));
}

#[test]
fn kiviproj_v1_round_trip_checkpoints_rollback_and_safety_guards() {
    let raw = vec![0x20u8; 512];
    let b64 = encode_base64(&raw);
    assert_eq!(decode_base64(&b64).unwrap(), raw);
    assert!(decode_base64("abc").is_err());
    assert!(decode_base64("ab==cd==").is_err());

    let mut session = DocumentSession::from_raw("bundle.bin", raw.clone(), Vec::new(), 7);
    let mut commits = Vec::new();
    session.edit_hex_byte(0x10, 0x77).unwrap();
    let c1 = create_checkpoint(
        session.original().as_slice(),
        session.shadow().as_slice(),
        &mut commits,
        "First tune",
        1000,
    )
    .expect("c1");
    assert_eq!(c1.deltas.len(), 1);
    session.edit_hex_byte(0x20, 0x99).unwrap();
    let c2 = create_checkpoint(
        session.original().as_slice(),
        session.shadow().as_slice(),
        &mut commits,
        "Second tune",
        2000,
    )
    .expect("c2");
    assert_eq!(c2.deltas.len(), 1);

    // Checkout #1 and #0 are undoable and preserve immutable original bytes.
    let out = checkout_checkpoint(&mut session, &commits, c1.id).unwrap();
    assert!(matches!(out, EditOutcome::Applied { .. }));
    assert_eq!(session.shadow().as_slice()[0x10], 0x77);
    assert_eq!(session.shadow().as_slice()[0x20], 0x20);
    session.undo().unwrap();
    assert_eq!(session.shadow().as_slice()[0x20], 0x99);
    checkout_checkpoint(&mut session, &commits, 0).unwrap();
    assert_eq!(session.shadow().as_slice(), raw.as_slice());
    checkout_checkpoint(&mut session, &commits, c2.id).unwrap();

    let tmp_dir = std::env::temp_dir().join(format!("kivi-6b5-proj-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp_dir);
    fs::create_dir_all(&tmp_dir).unwrap();
    let proj_path = tmp_dir.join("demo.kiviproj");
    let src_path = tmp_dir.join("stock.bin");
    fs::write(&src_path, &raw).unwrap();

    // Source overwrite guard refuses saving .kiviproj over the stock ROM.
    assert!(save_kiviproj_atomic(&src_path, Some(&src_path), &session, &commits, true).is_err());
    // Path traversal guard rejects `..`.
    let trav = tmp_dir.join("sub").join("..").join("bad.kiviproj");
    assert!(save_kiviproj_atomic(&trav, Some(&src_path), &session, &commits, true).is_err());

    let written =
        save_kiviproj_atomic(&proj_path, Some(&src_path), &session, &commits, false).unwrap();
    assert!(written > 100);
    let loaded = load_kiviproj_from_path(&proj_path).expect("load kiviproj");
    assert_eq!(loaded.original_rom, raw);
    assert_eq!(loaded.current_rom[0x10], 0x77);
    assert_eq!(loaded.current_rom[0x20], 0x99);
    assert_eq!(loaded.commits.len(), 2);

    // Corrupt JSON and wrong version are rejected explicitly.
    assert!(parse_kiviproj_bytes(b"{broken").is_err());
    let bad_ver = serde_json::json!({
        "format_version": KIVIPROJ_FORMAT_VERSION + 9,
        "rom_label": "x",
        "base_address": null,
        "original_rom_b64": encode_base64(&[1, 2, 3]),
        "commits": [],
        "maps": []
    });
    assert!(parse_kiviproj_bytes(bad_ver.to_string().as_bytes()).is_err());
    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn domain_diff_address_gating_and_multi_rom_cross_session_compare() {
    let base = vec![0x10u8; 256];
    let mut target = base.clone();
    target[0x40] = 0x20;
    target[0x41] = 0x22;

    let (regions, compat) =
        compute_domain_diff(&base, &target, None, None, 4).expect("raw bin diff");
    assert_eq!(compat, AddressCompatibility::UnknownBases);
    assert_eq!(regions.len(), 1);
    let clusters = regions_to_diff_clusters(&base, &target, &regions, &[]);
    assert_eq!(clusters[0].changed_bytes, 2);

    let (_, match_compat) =
        compute_domain_diff(&base, &target, Some(0x8000), Some(0x8000), 4).expect("matching bases");
    assert_eq!(match_compat, AddressCompatibility::MatchingBases(0x8000));
    assert!(compute_domain_diff(&base, &target, Some(0x8000), Some(0x9000), 4).is_err());
    assert!(compute_domain_diff(&base, &target, Some(0x8000), None, 4).is_err());

    let mut app = PilotApp::new();
    let mut other_bytes = app.session.original().as_slice().to_vec();
    other_bytes[0x0400] ^= 0x01;
    let other_doc = DocumentSession::from_loaded_bin(
        "other-tune.bin",
        None,
        MemoryMap::new(other_bytes.clone()),
        app.session.defs.clone(),
        None,
        99,
    );
    let cmp = compare_sessions_for_multi_rom(&app.session, &other_bytes, &other_doc.name, 0);
    assert_eq!(cmp.total_changed_bytes, 1);
    assert!(!cmp.rows.is_empty());
    app.other_docs.push(other_doc);
    app.domain.diff_target_doc_id = Some(99);
    let diff = app.compute_bindiff_view();
    assert_eq!(diff.changed_bytes, 1);
    assert_eq!(diff.target_label, "other-tune.bin");
}

#[test]
fn scanner_worker_runs_cancels_and_promotes_candidate_to_session() {
    init_bounded_scanner_pool();
    let mut rom = vec![0u8; 4096];
    // Embed a monotonic smooth table region at 0x0200 (16x8 u16 BE).
    for r in 0..8usize {
        for c in 0..16usize {
            let v = (1000 + r * 80 + c * 25) as u16;
            let off = 0x0200 + (r * 16 + c) * 2;
            rom[off..off + 2].copy_from_slice(&v.to_be_bytes());
        }
    }

    let mut worker = AsyncScannerWorker::default();
    let stale_id = worker.start_scan(ScannerTab::Heuristics, 50, rom.clone());
    worker.cancel();
    assert!(!worker.is_scanning());
    let active_id = worker.start_scan(ScannerTab::Heuristics, 50, rom);
    assert_ne!(stale_id, active_id);

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut got = None;
    while Instant::now() < deadline {
        if let Some(res) = worker.poll() {
            got = Some(res);
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let res = got.expect("scanner worker completed");
    assert_eq!(res.job_id, active_id);

    let mut session = DocumentSession::from_raw("scan.bin", vec![0x11; 2048], Vec::new(), 10);
    let cand = DomainScanCandidate {
        id: "scan_000100_4x4".to_owned(),
        address: 0x100,
        rows: 4,
        cols: 4,
        dtype: DType::U16,
        endian: Endian::Big,
        confidence: 88,
        label: "Scanned Fuel 4x4".to_owned(),
        category: "Scanned".to_owned(),
        is_curve: false,
        source: "Heuristics",
    };
    let idx = promote_candidate_to_session(&mut session, &cand).expect("promote");
    assert_eq!(session.defs.len(), 1);
    assert_eq!(session.defs[idx].name, "Scanned Fuel 4x4");
    // Re-promoting same candidate id returns the existing index without duplication.
    assert_eq!(
        promote_candidate_to_session(&mut session, &cand).unwrap(),
        idx
    );
    assert_eq!(session.defs.len(), 1);
}

#[test]
fn toolkit_uses_real_kivi_physics_models_across_all_tabs() {
    let mut app = PilotApp::new();
    let tabs = [
        ToolkitTab::FuelPulse,
        ToolkitTab::AirMass,
        ToolkitTab::ThrottleFlow,
        ToolkitTab::Rescale,
        ToolkitTab::SparkTiming,
        ToolkitTab::Torque,
        ToolkitTab::Transients,
        ToolkitTab::Chemistry,
        ToolkitTab::Sensor,
        ToolkitTab::FlashChip,
        ToolkitTab::HitMap,
        ToolkitTab::Dtc,
    ];
    for tab in tabs {
        app.toolkit_tab = tab;
        app.compute_toolkit();
        assert!(app.toolkit.computed);
        assert!(!app.toolkit.output_line_1.is_empty());
        assert!(!app.toolkit.output_line_1.contains("NaN"));
        assert!(!app.toolkit.output_line_2.contains("NaN"));
    }

    // Spot-check direct crate parity.
    assert!((FuelInjector::default().get_dead_time_ms(13.8) - 0.896).abs() < 0.05);
    assert!((FuelType::E85Ethanol.stoichiometric_afr() - 9.81).abs() < 0.01);
    assert!((CompressibleThrottleFlow::critical_pressure_ratio() - 0.52828).abs() < 0.001);
    assert!(InjectorScaler::rescale_pulse_width(5.0, 1.0, 200.0, 310.0, 0.9).is_ok());
    assert!(WiebeCombustionModel::default()
        .calculate_mfb50_angle_atdc(20.0)
        .is_finite());
    assert!(TorqueStructureEngine::default().calculate_driver_requested_torque(70.0, 5000.0) > 0.0);
    let mut dfco = DfcoController::default();
    assert_eq!(dfco.update(3200.0, 0.5, 60.0, 88.0), 0.0);
    assert_eq!(dfco.state, DfcoState::ActiveFuelCut);
    assert!(FlexFuelCalculator::calculate_blend_stoich_afr(85.0) < 11.0);
    assert!((MapSensor::default().voltage_to_kpa(2.5) - 57.5).abs() < 0.1);
}

#[test]
fn checksum_verify_and_opt_in_shadow_repair_preserve_stock_and_block_hardware() {
    assert_eq!(
        DocumentSession::reject_hardware_write(),
        Err(EditError::HardwareWriteForbidden)
    );

    let xdf_xml = r#"
    <XDFFORMAT version="1.70">
      <XDFCHECKSUM uniqueid="0xC1">
        <title>Main Sum16</title>
        <REGION datastart="0x00" dataend="0x3F" storeaddress="0x3E" datasize="8" sumsize="16" mmedtypeflags="0x00" calculationmethod="SUM1.0" />
      </XDFCHECKSUM>
    </XDFFORMAT>
    "#;
    let specs = extract_xdf_checksums_from_bytes(xdf_xml.as_bytes());
    assert_eq!(specs.len(), 1);
    assert_eq!(parse_xdf_checksums(xdf_xml).unwrap().len(), 1);

    // Build a 64-byte ROM whose initial SUM16 at 0x3E..=0x3F is valid.
    let mut rom = vec![0x01u8; 64];
    let init_sum: u16 = rom[0..0x3E].iter().map(|&b| u16::from(b)).sum();
    rom[0x3E..0x40].copy_from_slice(&init_sum.to_be_bytes());
    let mut session = DocumentSession::from_raw("csum.bin", rom.clone(), Vec::new(), 11);

    let clean = verify_session_checksums(&mut session, &specs);
    assert!(!clean.has_mismatch());
    assert!(clean.supported_engines_count >= 9);

    // Edit one byte -> verify detects mismatch -> opt-in shadow repair fixes it -> undo reverts.
    session.edit_hex_byte(0x05, 0x0B).unwrap();
    let dirty = verify_session_checksums(&mut session, &specs);
    assert!(dirty.has_mismatch());

    let (outcome, repaired) =
        repair_session_checksums_shadow_only(&mut session, &specs, None).expect("repair shadow");
    assert!(matches!(outcome, EditOutcome::Applied { .. }));
    assert!(!repaired.has_mismatch());
    // Original stock ROM remains strictly byte-identical.
    assert_eq!(session.original().as_slice(), rom.as_slice());

    // Undo reverts the shadow-only checksum repair cleanly.
    session.undo().unwrap();
    let after_undo = verify_session_checksums(&mut session, &specs);
    assert!(after_undo.has_mismatch());
    assert_eq!(session.original().as_slice(), rom.as_slice());
}

#[test]
fn synthetic_blind_scan_recall_and_xdf_pairing_runs_without_external_corpus() {
    use kivi_scanner::curve_scan::{scan_curves, CurveScanOptions, Endian as ScanEndian};
    use kivi_scanner::xdf_parse::parse_xdf_xml;
    use kivi_scanner::zero_xdf_scan::{scan_16bit_tables_auto_endian, scan_8bit_tables};

    // Deterministic mid-entropy non-blank background so Z2 4 KiB block prefilter keeps the block.
    let mut rom: Vec<u8> = (0..4096usize)
        .map(|i| ((i.wrapping_mul(13) / 17) % 16) as u8 * 0x10 + 0x05)
        .collect();
    // 1. Embedded 8x12 u16 BE monotonic calibration table at 0x0200.
    for r in 0..8usize {
        for c in 0..12usize {
            let v = (1200 + r * 260 + c * 95) as u16;
            let off = 0x0200 + (r * 12 + c) * 2;
            rom[off..off + 2].copy_from_slice(&v.to_be_bytes());
        }
    }
    // 2. Embedded 6x8 u8 monotonic calibration table at 0x0600.
    for r in 0..6usize {
        for c in 0..8usize {
            rom[0x0600 + r * 8 + c] = (20 + r * 22 + c * 10) as u8;
        }
    }
    // 3. Embedded 1x10 u16 BE smooth monotonic curve at 0x0900.
    for i in 0..10usize {
        let v = (800 + i * 310) as u16;
        let off = 0x0900 + i * 2;
        rom[off..off + 2].copy_from_slice(&v.to_be_bytes());
    }

    let xdf = r#"
    <XDFFORMAT version="1.70">
      <XDFHEADER>
        <flags>0x1</flags>
        <deftitle>Synthetic Blind Scan Fixture</deftitle>
      </XDFHEADER>
      <XDFTABLE uniqueid="0xT1">
        <title>Synth Fuel 8x12</title>
        <XDFAXIS id="x"><indexcount>12</indexcount></XDFAXIS>
        <XDFAXIS id="y"><indexcount>8</indexcount></XDFAXIS>
        <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x0200" mmedelementsizebits="16" mmedrowcount="8" mmedcolcount="12" /></XDFAXIS>
      </XDFTABLE>
      <XDFTABLE uniqueid="0xT2">
        <title>Synth Trim 6x8</title>
        <XDFAXIS id="x"><indexcount>8</indexcount></XDFAXIS>
        <XDFAXIS id="y"><indexcount>6</indexcount></XDFAXIS>
        <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x0600" mmedelementsizebits="8" mmedrowcount="6" mmedcolcount="8" /></XDFAXIS>
      </XDFTABLE>
      <XDFTABLE uniqueid="0xC1">
        <title>Synth Curve 1x10</title>
        <XDFAXIS id="x"><indexcount>10</indexcount></XDFAXIS>
        <XDFAXIS id="y"><indexcount>1</indexcount></XDFAXIS>
        <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x0900" mmedelementsizebits="16" mmedrowcount="1" mmedcolcount="10" /></XDFAXIS>
      </XDFTABLE>
    </XDFFORMAT>
    "#;
    let parsed = parse_xdf_xml(xdf).expect("parse synthetic XDF");
    assert_eq!(parsed.tables.len(), 3);

    let shapes = [(8usize, 12usize), (6, 8)];
    let mut found_2d = scan_16bit_tables_auto_endian(&rom, &shapes, 0, rom.len());
    found_2d.extend(scan_8bit_tables(&rom, &shapes, 0, rom.len()));
    let curves = scan_curves(
        &rom,
        &CurveScanOptions {
            min_points: 4,
            max_points: 20,
            endian: ScanEndian::Big,
            include_8bit: true,
            allow_monotonic: true,
            ..Default::default()
        },
    );
    let mut hit_addrs: Vec<usize> = found_2d.iter().map(|t| t.z_address).collect();
    hit_addrs.extend(curves.iter().map(|c| c.address));
    let hit_u16 = hit_addrs.iter().any(|&a| a.abs_diff(0x0200) <= 16);
    let hit_u8 = hit_addrs.iter().any(|&a| a.abs_diff(0x0600) <= 16);
    let hit_curve = hit_addrs.iter().any(|&a| a.abs_diff(0x0900) <= 16);
    assert!(
        hit_u16 || hit_u8 || hit_curve,
        "synthetic blind scan must recover embedded structures (hits={hit_addrs:?})"
    );
    assert!(hit_u16, "expected 8x12 u16 table near 0x0200");
}

#[test]
fn scanner_handles_multi_endian_bounds_and_truncated_roms_safely() {
    use kivi_scanner::curve_scan::{scan_curves, CurveScanOptions, Endian as ScanEndian};
    use kivi_scanner::zero_xdf_scan::{scan_16bit_tables_auto_endian, scan_8bit_tables};

    // Empty / tiny / truncated ROMs must never panic or produce out-of-bounds hits.
    let shapes = [(8usize, 12usize), (6, 8)];
    for tiny in [vec![], vec![0xFFu8; 3], vec![0x12u8; 31]] {
        assert!(scan_16bit_tables_auto_endian(&tiny, &shapes, 0, tiny.len()).is_empty());
        assert!(scan_8bit_tables(&tiny, &shapes, 0, tiny.len()).is_empty());
        assert!(scan_curves(&tiny, &CurveScanOptions::default()).is_empty());
    }

    // Little-endian smooth 8x12 u16 table + big-endian curve on mid-entropy background
    // so the scanner's 4 KiB Z2 block prefilter and ac/smoothness gates both accept it.
    let mut rom: Vec<u8> = (0..4096usize)
        .map(|i| ((i.wrapping_mul(13) / 17) % 16) as u8 * 0x10 + 0x05)
        .collect();
    for r in 0..8usize {
        for c in 0..12usize {
            let v = (1200 + r * 260 + c * 95) as u16;
            let off = 0x0400 + (r * 12 + c) * 2;
            rom[off..off + 2].copy_from_slice(&v.to_le_bytes());
        }
    }
    for i in 0..12usize {
        let v = (500 + i * 250) as u16;
        let off = 0x0A00 + i * 2;
        rom[off..off + 2].copy_from_slice(&v.to_be_bytes());
    }
    let found_le = scan_16bit_tables_auto_endian(&rom, &shapes, 0, rom.len());
    for t in &found_le {
        let end = t.z_address.saturating_add(t.rows * t.cols * 2);
        assert!(end <= rom.len(), "table hit out of bounds: {t:?}");
    }
    assert!(
        found_le.iter().any(|t| {
            let end = t.z_address.saturating_add(t.rows * t.cols * 2);
            t.z_address < 0x0400 + 8 * 12 * 2
                && end > 0x0400
                && t.rows == 8
                && t.cols == 12
                && format!("{:?}", t.data_format) == "Bits16(LittleEndian)"
        }),
        "expected LE 8x12 u16 table overlapping 0x0400..0x04C0 (hits={found_le:?})"
    );
    let curves_be = scan_curves(
        &rom,
        &CurveScanOptions {
            min_points: 4,
            max_points: 20,
            endian: ScanEndian::Big,
            include_8bit: false,
            allow_monotonic: true,
            ..Default::default()
        },
    );
    for c in &curves_be {
        assert!(c.address < rom.len(), "curve address out of bounds: {c:?}");
    }
}
