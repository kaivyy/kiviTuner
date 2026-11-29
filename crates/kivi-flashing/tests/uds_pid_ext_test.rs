use kivi_flashing::serial_elm_device::{
    elm_adaptive_timing_command, elm_atdpn_command, parse_elm_dpn_protocol,
};
use kivi_flashing::uds_diagnostics::{decode_obd_pid_data_public, list_supported_mode01_pids};

#[test]
fn decodes_extended_sae_j1979_pids_and_elm_at_helpers() {
    let pids = list_supported_mode01_pids();
    for expected in [0x5Bu8, 0x64, 0x65, 0x66, 0x67, 0x68, 0x70, 0x7A, 0x83, 0x8E, 0x9D, 0x9F] {
        assert!(pids.contains(&expected), "missing Mode 01 PID 0x{expected:02X}");
    }

    // 0x5B Hybrid battery pack remaining life: A * 100 / 255 -> 0xFF => 100.0%
    let bat = decode_obd_pid_data_public(0x5B, &[0xFF]).expect("0x5B decode");
    assert!((bat.value - 100.0).abs() < 0.1);

    // 0x64 Engine percent torque idle/p1: B - 125 (byte[1] = 175 => +50 %)
    let trq = decode_obd_pid_data_public(0x64, &[125, 175, 175, 175, 175]).expect("0x64 decode");
    assert!((trq.value - 50.0).abs() < 0.1);

    // 0x67 ECT sensor 1 (byte[1] - 40): byte[1] = 130 => 90 C
    let ect2 = decode_obd_pid_data_public(0x67, &[0x03, 130, 125]).expect("0x67 decode");
    assert!((ect2.value - 90.0).abs() < 0.1);

    // 0x8E Engine friction percent torque: A - 125 (145 => +20 %)
    let fric = decode_obd_pid_data_public(0x8E, &[145]).expect("0x8E decode");
    assert!((fric.value - 20.0).abs() < 0.1);

    // 0x9D Engine fuel rate (multi): ((A*256)+B) * 0.02 -> 500 => 10.0 g/s
    let frate = decode_obd_pid_data_public(0x9D, &[0x01, 0xF4, 0x00, 0x00]).expect("0x9D decode");
    assert!((frate.value - 10.0).abs() < 0.1);

    assert_eq!(elm_atdpn_command(), "ATDPN");
    assert_eq!(elm_adaptive_timing_command(1), "ATAT1");
    assert_eq!(elm_adaptive_timing_command(2), "ATAT2");
    assert_eq!(parse_elm_dpn_protocol("A6\r\r>"), "ISO 15765-4 CAN (11-bit 500k)");
}
