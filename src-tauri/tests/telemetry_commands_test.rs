use kivi_protocol::driver::EcuDriver;
use kivi_protocol::faults::SimFault;
use kivi_protocol::model::ConnectionState;
use kivi_protocol::simulator::{SimMode, VirtualEcuSimulator};
use kivituner::commands::{
    connect_ecu_inner, disconnect_ecu_inner, export_datalog_csv_inner, export_datalog_xdl_inner,
    get_connection_status_inner, get_datalog_status_inner, get_latest_telemetry_inner,
    import_datalog_csv_inner, list_ecu_drivers_inner, start_datalog_recording_inner,
    stop_datalog_recording_inner,
};
use kivituner::{AppState, TelemetryManager};
use std::sync::Arc;
use std::time::Duration;

async fn poll_until_some<T, F, Fut>(
    timeout: Duration,
    step: Duration,
    desc: &str,
    mut probe: F,
) -> T
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Option<T>>,
{
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if let Some(val) = probe().await {
            return val;
        }
        if tokio::time::Instant::now() >= deadline {
            panic!("Timed out after {timeout:?} waiting for {desc}");
        }
        tokio::time::sleep(step).await;
    }
}

#[test]
fn test_list_ecu_drivers_exposes_opt_in_virtual_simulator() {
    let state = AppState::default();
    let drivers = list_ecu_drivers_inner(&state).expect("Failed to list drivers");
    let sim = drivers.iter().find(|d| d.id == "virtual_simulator");
    assert!(sim.is_some(), "Expected opt-in virtual_simulator driver");
    assert!(sim.unwrap().is_simulator);
    assert!(drivers
        .iter()
        .filter(|d| d.id != "virtual_simulator")
        .all(|d| !d.is_simulator));
}

#[tokio::test]
async fn test_initial_status_and_telemetry_empty() {
    let state = AppState::default();
    let status = get_connection_status_inner(&state).await.expect("Status failed");
    assert_eq!(status, ConnectionState::Disconnected);

    let latest = get_latest_telemetry_inner(&state).await.expect("Telemetry query failed");
    assert!(latest.is_none());
}

#[tokio::test]
async fn test_connect_virtual_or_unknown_driver_fails() {
    let state = AppState::default();
    let err_missing = connect_ecu_inner("non_existent_serial_port", None, &state)
        .await
        .unwrap_err();
    assert!(!err_missing.is_empty());

    let err_sim = connect_ecu_inner("virtual_bench", None, &state)
        .await
        .unwrap_err();
    assert!(err_sim.contains("Unknown hardware telemetry driver"));
}

#[tokio::test]
async fn test_connect_and_disconnect_lifecycle_via_trait_injection() {
    let state = AppState::default();
    let sim = Arc::new(VirtualEcuSimulator::new(SimMode::IdleWarmup));

    let identity = state
        .telemetry
        .connect_driver(sim.clone(), None)
        .await
        .expect("Connect failed");
    assert_eq!(identity.ecu_id, "SIM-BENCH-01");

    let status = get_connection_status_inner(&state).await.expect("Status query failed");
    match status {
        ConnectionState::Connected { identity: id } => assert_eq!(id.ecu_id, "SIM-BENCH-01"),
        _ => panic!("Expected Connected state, got {:?}", status),
    }

    let second_connect = state.telemetry.connect_driver(sim.clone(), None).await;
    assert!(second_connect.is_err());

    disconnect_ecu_inner(None, &state).await.expect("Disconnect failed");
    assert_eq!(
        get_connection_status_inner(&state).await.expect("Status query failed"),
        ConnectionState::Disconnected
    );
    disconnect_ecu_inner(None, &state).await.expect("Idempotent disconnect failed");
}

#[tokio::test]
async fn test_telemetry_streaming_modes_and_fault_injection() {
    let state = AppState::default();
    let sim = Arc::new(VirtualEcuSimulator::new(SimMode::IdleWarmup));
    state.telemetry.connect_driver(sim.clone(), None).await.expect("Connect failed");

    sim.set_mode(SimMode::DynoPull);
    sim.inject_fault(SimFault::SensorRange {
        sensor: "rpm".to_string(),
        value: 12500.0,
    });
    sim.inject_fault(SimFault::None);

    let frame = poll_until_some(
        Duration::from_secs(2),
        Duration::from_millis(10),
        "cached simulator telemetry frame",
        || async {
            get_latest_telemetry_inner(&state)
                .await
                .expect("Get telemetry failed")
        },
    )
    .await;
    assert!(frame.rpm >= 500.0 && frame.rpm <= 13000.0);
    assert!(frame.battery_volts > 9.0 && frame.battery_volts < 16.0);

    disconnect_ecu_inner(None, &state).await.expect("Disconnect failed");
}

#[tokio::test]
async fn test_telemetry_manager_direct_lifecycle() {
    let manager = TelemetryManager::new();
    let drivers = manager.list_drivers();
    assert!(drivers
        .iter()
        .any(|d| d.id == "virtual_simulator" && d.is_simulator));
    assert!(drivers
        .iter()
        .filter(|d| d.id != "virtual_simulator")
        .all(|d| !d.is_simulator));
    assert_eq!(manager.get_status().await, ConnectionState::Disconnected);

    let sim = Arc::new(VirtualEcuSimulator::new(SimMode::IdleWarmup));
    let identity = manager.connect_driver(sim.clone(), None).await.expect("Connect failed");
    assert_eq!(identity.ecu_id, "SIM-BENCH-01");
    assert!(matches!(manager.get_status().await, ConnectionState::Connected { .. }));

    sim.set_mode(SimMode::DynoPull);
    let _frame = poll_until_some(
        Duration::from_secs(2),
        Duration::from_millis(10),
        "TelemetryManager latest frame",
        || manager.get_latest_frame(),
    )
    .await;

    manager.disconnect(None).await.expect("Disconnect failed");
    assert_eq!(manager.get_status().await, ConnectionState::Disconnected);
    let _ = sim.descriptor();
}

#[tokio::test]
async fn test_virtual_simulator_connect_blocks_flash_and_preserves_csv_xdl_provenance() {
    let state = AppState::default();
    let identity = connect_ecu_inner("virtual_simulator:dyno", None, &state)
        .await
        .expect("virtual_simulator connect failed");
    assert!(identity.is_simulated);
    assert_eq!(identity.ecu_id, "SIM-BENCH-01");
    assert!(
        kivituner::flash_commands::guard_physical_flash_against_simulator(&state).is_err(),
        "physical flash operations must be blocked while virtual_simulator is active"
    );

    start_datalog_recording_inner(Some("Bench test".to_string()), None, &state)
        .await
        .expect("start recording");
    let _first = poll_until_some(
        Duration::from_secs(2),
        Duration::from_millis(15),
        "virtual simulator frame",
        || async {
            get_datalog_status_inner(&state)
                .await
                .ok()
                .filter(|st| st.sample_count >= 2)
        },
    )
    .await;
    stop_datalog_recording_inner(None, &state)
        .await
        .expect("stop recording");

    let csv = export_datalog_csv_inner(&state)
        .await
        .expect("export CSV");
    assert!(csv.contains("# simulated: true\n"));
    let xdl = export_datalog_xdl_inner(&state)
        .await
        .expect("export XDL");
    assert!(xdl.contains("simulated=\"true\""));

    let reimported = import_datalog_csv_inner(csv, None, &state)
        .await
        .expect("re-import CSV");
    assert_eq!(reimported.ecu_identity.as_ref().map(|e| e.is_simulated), Some(true));

    disconnect_ecu_inner(None, &state)
        .await
        .expect("disconnect");
    kivituner::flash_commands::guard_physical_flash_against_simulator(&state)
        .expect("flash block clears after disconnect");
}
