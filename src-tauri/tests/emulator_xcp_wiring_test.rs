use kivituner::commands::{
    build_xcp_session_frames_inner, inspect_live_emulator_trace_inner,
    list_flash_modules_catalog_inner, parse_onboard_flash_log_inner,
};
use kivituner::AppState;

#[test]
fn wires_xcp_onboard_logger_live_emulator_and_module_catalog() {
    let mut dump = vec![0xAAu8, 0x55, 0x00, 0x07, 0x00, 0x00, 0x00, 0x02, 0x03];
    dump.extend_from_slice(&[10, 20, 30, 40, 50, 60]);
    let sessions = parse_onboard_flash_log_inner(&dump).expect("parse onboard log");
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].session_id, 7);
    assert_eq!(sessions[0].samples.len(), 2);

    let xcp = build_xcp_session_frames_inner(0x2000_0100, 0, 8, Some(&[0x55, 0x66]), true)
        .expect("xcp frames");
    assert_eq!(xcp.connect, vec![0xFF, 0x00]);
    assert_eq!(xcp.short_upload[0], 0xF4);
    assert!(xcp.download.is_some());

    let state = AppState::default();
    let catalog = list_flash_modules_catalog_inner(Some("Infineon"));
    assert!(catalog.len() >= 10, "expected >= 10 Infineon modules, got {}", catalog.len());
    assert!(list_flash_modules_catalog_inner(None).len() >= 45);

    {
        let mut mem_guard = state.memory.lock().unwrap();
        *mem_guard = Some(kivi_core::ingest::ingest_binary(&[0x11u8, 0x22, 0x33, 0x44]).unwrap());
    }
    let trace = inspect_live_emulator_trace_inner(&[1, 1, 2], &[100, 150, 200], 2000, &state)
        .expect("live emulator trace");
    assert_eq!(trace.read_bytes, vec![0x22, 0x22, 0x33]);
    assert_eq!(trace.hit_counts.get(&1).copied(), Some(2));
}
