//! Regression tests for Phase 6B-6A simulated hardware abstraction, safety gates,
//! diagnostic write firewall, and redacted flight recorder.

use std::time::{Duration, Instant};

use crate::hw_sim::{
    redact_sensitive_payload, ConnectionState, DiagFirewallPolicy, FlashSafetyError,
    FlashSafetyPolicy, FlightRecorder, SimFault, SimulatedTransport, TransportKind,
    MAX_FLIGHT_FRAMES, MIN_SAFE_BATTERY_MV,
};

fn wait_until_idle(sim: &mut SimulatedTransport) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        sim.poll();
        if !sim.state.is_busy() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn hw_sim_blocks_all_physical_transports_and_writes() {
    let policy = FlashSafetyPolicy::default();
    assert_eq!(
        policy.authorize_transport(TransportKind::SimulatorBench),
        Ok(())
    );
    for kind in [
        TransportKind::PhysicalJ2534Blocked,
        TransportKind::PhysicalSerialBlocked,
        TransportKind::PhysicalCanBlocked,
        TransportKind::PhysicalBleBlocked,
    ] {
        assert_eq!(
            policy.authorize_transport(kind),
            Err(FlashSafetyError::PhysicalHardwareDisabled)
        );
    }
    // Even if a caller mutates allow_ecu_writes, runtime gate still refuses writes.
    let mut overridden = FlashSafetyPolicy {
        allow_ecu_writes: true,
        allow_physical_hw: false,
        min_battery_mv: MIN_SAFE_BATTERY_MV,
    };
    assert_eq!(
        overridden.authorize_write(),
        Err(FlashSafetyError::WriteOperationBlocked)
    );
    overridden.allow_physical_hw = true;
    assert_eq!(
        overridden.authorize_transport(TransportKind::SimulatorBench),
        Err(FlashSafetyError::PhysicalHardwareDisabled)
    );
}

#[test]
fn hw_sim_diag_firewall_blocks_write_and_security_sids() {
    let fw = DiagFirewallPolicy;
    for allowed in [0x01u8, 0x03, 0x09, 0x22] {
        assert_eq!(fw.check_uds_sid(allowed), Ok(()));
    }
    for blocked in [0x11u8, 0x27, 0x2E, 0x2F, 0x31, 0x34, 0x35, 0x36, 0x37, 0x3D] {
        assert_eq!(
            fw.check_uds_sid(blocked),
            Err(FlashSafetyError::RawDiagWriteBlocked { sid: blocked })
        );
    }
}

#[test]
fn hw_sim_lazy_worker_connect_read_diag_faults_and_disconnect() {
    let mut sim = SimulatedTransport::default();
    // Zero background threads spawned while disconnected.
    assert!(!sim.has_worker());
    assert_eq!(sim.state, ConnectionState::Disconnected);

    sim.connect_simulator(4096).expect("sim connect");
    assert!(sim.has_worker());
    wait_until_idle(&mut sim);
    assert!(matches!(sim.state, ConnectionState::Connected(ref id) if id.is_simulator));

    // Read-only simulated dump completes cleanly.
    sim.start_simulated_read(4096).expect("sim read");
    wait_until_idle(&mut sim);
    assert!(sim.last_message.contains("zero HW writes"));

    // Pre-flash dry-run validates voltage, size, and differential sectors without writing.
    let orig = vec![0xAAu8; 4096];
    let mut shadow = orig.clone();
    shadow[12] = 0x55;
    let plan_msg = sim
        .policy
        .check_dry_run_plan(&sim.state, 13_200, &orig, &shadow, None)
        .expect("dry-run pass");
    assert!(plan_msg.contains("writes STILL BLOCKED"));
    assert_eq!(
        sim.policy
            .check_dry_run_plan(&sim.state, 11_000, &orig, &shadow, None),
        Err(FlashSafetyError::LowBatteryVoltage {
            mv: 11_000,
            min_mv: MIN_SAFE_BATTERY_MV
        })
    );
    assert!(matches!(
        sim.policy
            .check_dry_run_plan(&sim.state, 13_200, &orig[..128], &shadow[..128], None),
        Err(FlashSafetyError::TargetSizeMismatch { .. })
    ));

    // Allowed read-only diagnostic query succeeds; write SID is blocked before worker dispatch.
    assert_eq!(
        sim.send_diag_query("UDS-SIM", 0x27, "27 01"),
        Err(FlashSafetyError::RawDiagWriteBlocked { sid: 0x27 })
    );
    sim.send_diag_query("UDS-SIM", 0x22, "22 F1 90")
        .expect("read query");
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if sim.poll() && sim.last_message.contains("CAL-ID") {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(sim.last_message.contains("CAL-ID"));

    // Deterministic telemetry stepping works only when connected.
    let tick = sim.step_telemetry().expect("tick");
    assert_eq!(tick.seq, 1);

    // Fault injection covers Timeout, Disconnect, TransportFailure, InvalidResponse, DeviceUnavailable.
    for fault in [
        SimFault::Timeout,
        SimFault::UnexpectedDisconnect,
        SimFault::TransportFailure,
        SimFault::InvalidResponse,
        SimFault::DeviceUnavailable,
    ] {
        sim.fault = fault;
        sim.connect_simulator(4096).expect("fault connect");
        wait_until_idle(&mut sim);
        assert_eq!(sim.state, ConnectionState::Faulted(fault));
    }

    // Cooperative cancel transitions busy state cleanly to Cancelled.
    sim.fault = SimFault::None;
    sim.mode = crate::hw_sim::SimMode::SlowBus;
    sim.connect_simulator(4096).expect("slow connect");
    sim.cancel_active();
    assert_eq!(sim.state, ConnectionState::Cancelled);

    sim.disconnect();
    assert_eq!(sim.state, ConnectionState::Disconnected);
    assert!(sim.step_telemetry().is_err());
}

#[test]
fn flight_recorder_redacts_pii_bounds_ring_and_exports_atomically() {
    let redacted = redact_sensitive_payload("VIN 1FA6P8CF2H5200001 token=abc123 key=deadbeef");
    assert!(!redacted.contains("1FA6P8CF2H5200001"));
    assert!(!redacted.contains("abc123"));
    assert!(!redacted.contains("deadbeef"));
    assert!(redacted.contains("1FA**************"));
    assert!(redacted.contains("[REDACTED]"));

    let mut rec = FlightRecorder::default();
    for i in 0..(MAX_FLIGHT_FRAMES + 20) {
        rec.record("TX", 0x7E0, "SIM", &format!("frame={i} 1FA6P8CF2H5200001"));
    }
    assert_eq!(rec.len(), MAX_FLIGHT_FRAMES);
    assert!(!rec.to_asc().contains("1FA6P8CF2H5200001"));
    assert!(!rec.to_jsonl().contains("1FA6P8CF2H5200001"));

    let asc_path =
        std::env::temp_dir().join(format!("kivituner-hw-sim-test-{}.asc", std::process::id()));
    let jsonl_path = std::env::temp_dir().join(format!(
        "kivituner-hw-sim-test-{}.jsonl",
        std::process::id()
    ));
    assert!(rec.export_asc_atomic(&asc_path, true).expect("asc") > 0);
    assert!(rec.export_jsonl_atomic(&jsonl_path, true).expect("jsonl") > 0);
    let _ = std::fs::remove_file(&asc_path);
    let _ = std::fs::remove_file(&jsonl_path);

    // JSONL export must escape quotes and sanitize newlines cleanly.
    let mut esc_rec = FlightRecorder::default();
    esc_rec.record("TX", 0x7E0, "SIM", "say \"hi\"\nline2");
    let line = esc_rec.to_jsonl();
    let parsed: serde_json::Value = serde_json::from_str(line.trim()).expect("valid JSONL line");
    assert_eq!(parsed["payload"], "say \"hi\" line2");
}

#[test]
fn hw_sim_dry_run_rejects_dirty_boot_block_overlap() {
    // Intel 28F200BX (0x0089_2274) has a protected Boot block at 0x00000..0x04000 (index 0).
    let orig = vec![0xAAu8; 256 * 1024];
    let mut shadow = orig.clone();
    shadow[0x0010] = 0x55;
    let state = ConnectionState::Connected(crate::hw_sim::EcuIdentity::synthetic(orig.len()));
    let policy = FlashSafetyPolicy::default();
    assert_eq!(
        policy.check_dry_run_plan(&state, 13_400, &orig, &shadow, Some(0x0089_2274)),
        Err(FlashSafetyError::UnsafeBootBlock { index: 0 })
    );
    // Clean boot block with edit in Calibration region (0x08000..) passes dry-run.
    let mut cal_shadow = orig.clone();
    cal_shadow[0x08100] = 0x55;
    assert!(policy
        .check_dry_run_plan(&state, 13_400, &orig, &cal_shadow, Some(0x0089_2274))
        .is_ok());
}
