//! Tauri command & flash-session tests for Seed/Key IPC, ROM binding,
//! strict input validation, and Honda Shindengen diagnostic-vs-write isolation.

use kivi_flashing::device::{
    Device, DeviceError, DeviceInfo, DeviceKind, MockDevice, ScriptedReply, TransportKind,
};
use kivi_flashing::hardware_kernel_session::{SharedDevice, UdsHardwareKernelSession};
use kivi_flashing::honda_kline::{HondaProtocolFraming, ShindengenSeedKeyEngine};
use kivi_flashing::j2534_types::{PassThruMsg, ProtocolId};
use kivi_flashing::oem_checksum_crypto::SaabTrionicSecurityAndChecksum;
use kivi_flashing::seed_key_registry::algorithm_requires_rom;
use kivi_flashing::specialized_flasher::{KawasakiKdsProtocol, Trionic8SecurityAccess};
use kivituner::commands::{
    compute_oem_seed_key_inner, list_seed_key_algorithms_cmd, load_bin_data_inner,
    open_rom_document_bytes_inner, switch_rom_document_inner, AppState,
};
use kivituner::flash_commands::{
    configure_flash_session_inner, dump_ecu_inner, flash_ecu_inner,
    set_experimental_write_unlock_inner, FlashEngineState, SafetyContext, SessionProtocolChoice,
    TransportChoice,
};

fn build_shindengen_rom(v5: u16, v6: u16, v7: u16, include_recovery: bool) -> Vec<u8> {
    let mut rom = vec![0xA5u8; 1024];
    rom[32..39].copy_from_slice(&ShindengenSeedKeyEngine::WRITE_KEY_SIG);
    rom[39..41].copy_from_slice(&v5.to_le_bytes());
    rom[41..43].copy_from_slice(&v6.to_le_bytes());
    rom[43..45].copy_from_slice(&v7.to_le_bytes());
    rom[47] = 0xEE;
    rom[48] = 0x00;

    if include_recovery {
        rom[120..122].copy_from_slice(&v5.to_le_bytes());
        rom[122..124].copy_from_slice(&v6.to_le_bytes());
        rom[124..126].copy_from_slice(&v7.to_le_bytes());
        rom[126..132].copy_from_slice(&ShindengenSeedKeyEngine::RECOVERY_KEY_SIG);
    }
    rom
}

fn kline_reply(header: u8, service: u8, sub: u8, payload: &[u8]) -> ScriptedReply {
    let pkt = HondaProtocolFraming::build_packet(header, service, sub, payload);
    ScriptedReply::Message(PassThruMsg::with_flags(ProtocolId::Iso14230, 0, pkt))
}

#[test]
fn list_and_non_rom_engines_execute_without_loaded_rom() {
    let algos = list_seed_key_algorithms_cmd();
    assert_eq!(algos.len(), 12);
    for info in &algos {
        assert!(!info.verified_for_live_hardware);
        assert_eq!(
            info.requires_rom,
            algorithm_requires_rom(&info.id),
            "requires_rom metadata mismatch on {}",
            info.id
        );
    }

    let state = AppState::default();
    let vpw = compute_oem_seed_key_inner("gm_vpw", "1234", 1, None, None, None, &state)
        .expect("gm_vpw offline without ROM");
    assert_eq!(vpw.key_bytes.len(), 2);

    let gmlan = compute_oem_seed_key_inner("gm_gmlan", "1234", 1, None, None, None, &state)
        .expect("gm_gmlan offline without ROM");
    assert_eq!(gmlan.key_bytes.len(), 2);

    let gm_other = compute_oem_seed_key_inner("gm_other", "1234", 1, None, None, None, &state)
        .expect("gm_other offline without ROM");
    assert_eq!(gm_other.key_bytes.len(), 2);

    let sa2_tape = "6802814993a55a55aa4a05878105952668058249845aa5aa558703f7806a4c";
    let sa2 = compute_oem_seed_key_inner(
        "vag_sa2",
        "1a1b1c1d",
        0,
        Some(sa2_tape),
        None,
        None,
        &state,
    )
    .expect("vag_sa2 offline vector");
    assert_eq!(sa2.key_hex, "6A37F02E");

    let me7 = compute_oem_seed_key_inner("bosch_me7", "12345678", 0, None, None, None, &state)
        .expect("bosch_me7 offline");
    assert_eq!(me7.key_bytes.len(), 4);

    let edc16 = compute_oem_seed_key_inner("bosch_edc16", "11223344", 0, None, None, None, &state)
        .expect("bosch_edc16 offline single mode");
    assert_eq!(edc16.key_bytes.len(), 4);

    let subaru = compute_oem_seed_key_inner(
        "subaru_denso_sh705x",
        "11223344",
        0,
        None,
        None,
        None,
        &state,
    )
    .expect("subaru_denso_sh705x offline");
    assert_eq!(subaru.key_bytes.len(), 4);

    let denso = compute_oem_seed_key_inner(
        "denso_ram_kernel",
        "11223344",
        0,
        Some("6703"),
        None,
        None,
        &state,
    )
    .expect("denso_ram_kernel offline");
    assert_eq!(denso.key_bytes.len(), 4);

    let t7 = compute_oem_seed_key_inner("saab_trionic7", "1234", 2, None, None, None, &state)
        .expect("saab_trionic7 offline");
    assert_eq!(t7.key_bytes.len(), 2);

    let t8 = compute_oem_seed_key_inner("saab_trionic8", "5678", 0xFB, None, None, None, &state)
        .expect("saab_trionic8 offline");
    assert_eq!(t8.key_bytes.len(), 2);
}

#[test]
fn shindengen_rom_and_recovery_read_active_workspace_rom_and_reject_stale_docs() {
    let state = AppState::default();

    // Missing ROM fails explicitly for both Shindengen variants.
    assert!(compute_oem_seed_key_inner(
        "honda_shindengen_rom",
        "1234",
        0,
        None,
        None,
        None,
        &state
    )
    .is_err());
    assert!(compute_oem_seed_key_inner(
        "honda_shindengen_recovery",
        "1234",
        0,
        None,
        None,
        None,
        &state
    )
    .is_err());

    // Open ROM 1 cleanly via window_io document store.
    let rom1 = build_shindengen_rom(0x0003, 0x0002, 0x0005, true);
    let sum1 = open_rom_document_bytes_inner(
        Some("rom-1"),
        Some("CBR250RR"),
        None,
        &rom1,
        &state,
    )
    .expect("open rom-1");
    let doc1_id = sum1.active_doc_id.clone().expect("active doc id");
    let rev1 = sum1.rom_revision;

    let write_key = compute_oem_seed_key_inner(
        "honda_shindengen_rom",
        "1234",
        0,
        None,
        Some(&doc1_id),
        Some(rev1),
        &state,
    )
    .expect("write key from workspace ROM 1");
    assert_eq!(
        write_key.key_bytes,
        ShindengenSeedKeyEngine::compute_write_key(&rom1, [0x12, 0x34])
            .unwrap()
            .to_vec()
    );

    let rec_key = compute_oem_seed_key_inner(
        "honda_shindengen_recovery",
        "1234",
        0,
        None,
        Some(&doc1_id),
        Some(rev1),
        &state,
    )
    .expect("recovery key from workspace ROM 1");
    assert_eq!(
        rec_key.key_bytes,
        ShindengenSeedKeyEngine::compute_recovery_key(&rom1, [0x12, 0x34])
            .unwrap()
            .to_vec()
    );

    // Open ROM 2 -> stale expected_doc_id ("rom-1") MUST be rejected.
    let rom2 = build_shindengen_rom(0x0009, 0x0007, 0x000B, true);
    let sum2 = open_rom_document_bytes_inner(
        Some("rom-2"),
        Some("CBR250RR-MOD"),
        None,
        &rom2,
        &state,
    )
    .expect("open rom-2");
    let err_doc = compute_oem_seed_key_inner(
        "honda_shindengen_rom",
        "1234",
        0,
        None,
        Some(&doc1_id),
        Some(sum2.rom_revision),
        &state,
    )
    .expect_err("stale doc id must fail");
    assert!(err_doc.contains("document"), "unexpected err: {err_doc}");

    // Switch back to rom-1 then mutate/reload -> stale expected_rom_revision MUST be rejected.
    let back1 = switch_rom_document_inner(&doc1_id, &state).expect("switch to rom-1");
    let stale_rev = back1.rom_revision;
    load_bin_data_inner(&rom2, &state).expect("reload into rom-1");
    let err_rev = compute_oem_seed_key_inner(
        "honda_shindengen_rom",
        "1234",
        0,
        None,
        Some(&doc1_id),
        Some(stale_rev),
        &state,
    )
    .expect_err("stale revision must fail");
    assert!(err_rev.contains("revision"), "unexpected err: {err_rev}");

    // Too-small or signature-missing active ROM fails cleanly.
    load_bin_data_inner(&[0xFFu8; 10], &state).expect("tiny rom");
    assert!(compute_oem_seed_key_inner(
        "honda_shindengen_rom",
        "1234",
        0,
        None,
        None,
        None,
        &state
    )
    .is_err());
    assert!(compute_oem_seed_key_inner(
        "honda_shindengen_recovery",
        "1234",
        0,
        None,
        None,
        None,
        &state
    )
    .is_err());

    // Signature at offset < 6 fails recovery cleanly.
    let mut bad_offset_rom = vec![0xAAu8; 32];
    bad_offset_rom[1..7].copy_from_slice(&ShindengenSeedKeyEngine::RECOVERY_KEY_SIG);
    load_bin_data_inner(&bad_offset_rom, &state).expect("bad rec");
    assert!(compute_oem_seed_key_inner(
        "honda_shindengen_recovery",
        "1234",
        0,
        None,
        None,
        None,
        &state
    )
    .is_err());
}

#[test]
fn ipc_validation_rejects_truncations_unknown_opcodes_and_invalid_params() {
    let state = AppState::default();

    for (algo, seed, param, extra) in [
        ("unknown_algo", "1234", 0, None),
        ("bosch_me7", "1234", 0, None),
        ("vag_sa2", "1234", 0, Some("4C")),
        ("gm_vpw", "1234", 256, None),
        ("gm_vpw", "1234", 0, None),
        ("gm_gmlan", "1234", 253, None),
        ("gm_other", "1234", 252, None),
        ("denso_ram_kernel", "11223344", 0, None),
        ("denso_ram_kernel", "11223344", 0, Some("670")),
        ("saab_trionic7", "1234", 5, None),
        ("saab_trionic8", "5678", 0, None),
        ("saab_trionic8", "5678", 2, None),
        ("bosch_edc16", "11223344", 1, None),
    ] {
        assert!(
            compute_oem_seed_key_inner(algo, seed, param, extra, None, None, &state).is_err(),
            "expected ({algo}, seed={seed}, param={param}, extra={extra:?}) to fail"
        );
    }

    // Trionic8 wrapper parity & KDS simulated marker sanity check.
    for lvl in [0x01u8, 0xFB, 0xFD] {
        assert_eq!(
            Trionic8SecurityAccess::try_calculate_access_key([0x56, 0x78], lvl).unwrap(),
            SaabTrionicSecurityAndChecksum::try_calculate_trionic8_access_key([0x56, 0x78], lvl)
                .unwrap()
        );
        assert_eq!(
            Trionic8SecurityAccess::calculate_access_key([0x56, 0x78], lvl),
            SaabTrionicSecurityAndChecksum::calculate_trionic8_access_key([0x56, 0x78], lvl)
        );
    }
    assert!(Trionic8SecurityAccess::try_calculate_access_key([0x56, 0x78], 0x02).is_err());
    const { assert!(KawasakiKdsProtocol::KDS_KEY_IS_SIMULATED_PLACEHOLDER); }
}

#[test]
fn honda_shindengen_attach_permits_read_diag_and_blocks_live_write() {
    struct LiveKLineStub(MockDevice);
    impl Device for LiveKLineStub {
        fn open(&mut self) -> Result<(), DeviceError> { self.0.open() }
        fn close(&mut self) -> Result<(), DeviceError> { self.0.close() }
        fn is_open(&self) -> bool { self.0.is_open() }
        fn connect(&mut self, p: ProtocolId, b: u32) -> Result<(), DeviceError> { self.0.connect(p, b) }
        fn disconnect(&mut self) -> Result<(), DeviceError> { self.0.disconnect() }
        fn is_connected(&self) -> bool { self.0.is_connected() }
        fn connected_protocol(&self) -> Option<ProtocolId> { self.0.connected_protocol() }
        fn send(&mut self, m: &PassThruMsg) -> Result<(), DeviceError> { self.0.send(m) }
        fn receive(&mut self) -> Result<PassThruMsg, DeviceError> { self.0.receive() }
        fn read_voltage_millivolts(&mut self) -> Result<u32, DeviceError> { self.0.read_voltage_millivolts() }
        fn info(&self) -> DeviceInfo { self.0.info() }
        fn is_mock(&self) -> bool { false }
    }

    let rom = build_shindengen_rom(0x0003, 0x0002, 0x0005, false);
    let app_state = AppState::default();
    load_bin_data_inner(&rom, &app_state).expect("load rom");

    let chunk: Vec<u8> = (0u8..128).map(|i| i.wrapping_mul(3).wrapping_add(1)).collect();
    let mut mock = MockDevice::new(DeviceKind::OpenPort2, "Live K-Line Stub", TransportKind::Usb);
    mock.open().unwrap();
    mock.connect(ProtocolId::Iso14230, 10_400).unwrap();
    mock.set_script(vec![
        kline_reply(0xFE, 0x72, 0x00, &[]),     // wakeup
        kline_reply(0x7B, 0x42, 0x05, &[0x12, 0x34]), // seed
        kline_reply(0x7B, 0x42, 0x10, &chunk),  // 128-byte read chunk
        kline_reply(0xFE, 0x72, 0x00, &[]),     // cleanup wakeup
    ]);

    let shared = SharedDevice::new(Box::new(LiveKLineStub(mock)));
    let flash_state = FlashEngineState::default();
    let placeholder_sess = UdsHardwareKernelSession::new(shared.clone(), 128);
    flash_state.attach_shared_transport(
        shared,
        Box::new(placeholder_sess),
        TransportChoice::OpenPort2,
    );

    configure_flash_session_inner(
        SessionProtocolChoice::HondaShindengenKLine {
            fast_baud: Some(false),
        },
        128,
        &flash_state,
        Some(&app_state),
    )
    .expect("HondaShindengenKLine diagnostic read session must attach even on non-mock device");

    let dump = dump_ecu_inner(0, 128, 128, &flash_state)
        .expect("HondaShindengenKLine diagnostic read must succeed without write unlock");
    assert_eq!(dump.bytes, chunk);

    flash_state.set_safety_context(SafetyContext {
        expected_rom_size: Some(rom.len()),
        base_address: 0,
        is_known_ecu: true,
        has_stock_backup: true,
        stock_written_first: true,
        checksum_correction_enabled: true,
    });
    set_experimental_write_unlock_inner(true, &flash_state);
    let write_err = flash_ecu_inner(0, &rom, 128, &flash_state)
        .expect_err("live Shindengen write must stay blocked even with unlock and ROM loaded");
    assert!(
        write_err.contains("honda_shindengen_rom") && write_err.contains("blocked on live hardware"),
        "unexpected error: {write_err}"
    );
}
