use kivi_flashing::device::{Device, DeviceKind, MockDevice, ScriptedReply, TransportKind};
use kivi_flashing::j2534_types::{PassThruMsg, ProtocolId};
use kivi_flashing::quick_diag::read_dtcs_for_can_id;
use kivi_flashing::uds_diagnostics::{read_obd_live_snapshot_batched, PidPollSchedule};

fn iso_reply(bytes: Vec<u8>) -> ScriptedReply {
    ScriptedReply::Message(PassThruMsg::new(ProtocolId::Iso15765, bytes))
}

#[test]
fn reads_mode0a_permanent_dtcs_when_falling_back_from_uds_0x19() {
    let mut dev = MockDevice::new(DeviceKind::Serial, "OBD Mock", TransportKind::Serial);
    dev.open().unwrap();
    dev.connect(ProtocolId::Iso15765, 500_000).unwrap();
    dev.set_script(vec![
        // UDS 0x19 NRC 0x11 -> fall back to Mode 03/07/0A
        iso_reply(vec![0x7F, 0x19, 0x11]),
        // Mode 03: P0171
        iso_reply(vec![0x43, 0x01, 0x01, 0x71]),
        // Mode 07: empty
        iso_reply(vec![0x47, 0x00]),
        // Mode 0A: P0420 permanent
        iso_reply(vec![0x4A, 0x01, 0x04, 0x20]),
    ]);

    let res = read_dtcs_for_can_id(&mut dev, 0x7E0).expect("read dtcs");
    assert_eq!(res.dtcs.len(), 2);
    assert!(res.dtcs.iter().any(|d| d.code == "P0171" && d.status_label == "confirmed"));
    assert!(res.dtcs.iter().any(|d| d.code == "P0420" && d.status_label == "permanent" && d.source == "obd_mode0a"));
}

#[test]
fn batches_can_mode01_pids_and_falls_back_cleanly_on_clone_nack() {
    let mut dev = MockDevice::new(DeviceKind::Serial, "CAN Batch Mock", TransportKind::Serial);
    dev.open().unwrap();
    dev.connect(ProtocolId::Iso15765, 500_000).unwrap();
    dev.set_script(vec![
        // supported bitmap 01 00
        iso_reply(vec![0x41, 0x00, 0x98, 0x18, 0x00, 0x00]),
        // First batched request succeeds with RPM (0x0C = 3000) + CoolTemp (0x05 = 90C -> 130)
        iso_reply(vec![0x41, 0x0C, 0x2E, 0xE0, 0x05, 130]),
    ]);

    let snap = read_obd_live_snapshot_batched(&mut dev, 0x7E0, &[0x0C, 0x05]).expect("batched snapshot");
    assert_eq!(snap.readings.len(), 2);
    assert_eq!(snap.readings[0].pid, 0x0C);
    assert_eq!(snap.readings[0].value, 3000.0);
    assert_eq!(snap.readings[1].pid, 0x05);
    assert_eq!(snap.readings[1].value, 90.0);

    // Clone NACK fallback: batch `[0x01, 0x0C, 0x05]` fails with 7F 01 12 -> retries individually
    dev.set_script(vec![
        iso_reply(vec![0x41, 0x00, 0x98, 0x18, 0x00, 0x00]),
        iso_reply(vec![0x7F, 0x01, 0x12]),
        iso_reply(vec![0x41, 0x0C, 0x1F, 0x40]),
        iso_reply(vec![0x41, 0x05, 135]),
    ]);
    let fb = read_obd_live_snapshot_batched(&mut dev, 0x7E0, &[0x0C, 0x05]).expect("fallback");
    assert_eq!(fb.readings.len(), 2);
    assert_eq!(fb.readings[0].value, 2000.0);
    assert_eq!(fb.readings[1].value, 95.0);

    let sched = PidPollSchedule {
        fast_pids: vec![0x0C, 0x11],
        slow_pids: vec![0x05, 0x0F],
        slow_divider: 4,
    };
    assert_eq!(sched.pids_for_tick(0), vec![0x0C, 0x11, 0x05, 0x0F]);
    assert_eq!(sched.pids_for_tick(1), vec![0x0C, 0x11]);
    assert_eq!(sched.pids_for_tick(4), vec![0x0C, 0x11, 0x05, 0x0F]);
}
