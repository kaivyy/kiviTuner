use kivi_flashing::oem_checksum_crypto::{
    DensoSh705xBootAndEepromEngine, HondaKeihinShindengenUnifiedCore,
    SaabTrionicSecurityAndChecksum,
};
use kivi_flashing::seed_key_registry::{
    compute_oem_seed_key, is_seed_key_verified_for_live, list_seed_key_algorithms,
};

#[test]
fn registry_includes_denso_shindengen_recovery_and_trionic_solvers() {
    let ids: Vec<String> = list_seed_key_algorithms()
        .into_iter()
        .map(|a| a.id)
        .collect();
    for id in [
        "denso_ram_kernel",
        "honda_shindengen_recovery",
        "saab_trionic7",
        "saab_trionic8",
    ] {
        assert!(ids.iter().any(|x| x == id), "missing seed-key id {id}");
    }

    // Denso RAM kernel
    let seed32 = 0x1122_3344u32;
    let xor_key = 0xA5A5_5A5Au32;
    let expected_denso =
        DensoSh705xBootAndEepromEngine::calculate_denso_ram_kernel_seed_key(seed32, xor_key);
    let denso_res =
        compute_oem_seed_key("denso_ram_kernel", "11223344", 0, Some("A5A55A5A"), None)
            .expect("denso key");
    assert_eq!(denso_res.key_bytes, expected_denso.to_be_bytes());

    // Honda Shindengen recovery key from synthetic ROM signature
    let mut sh_rom = vec![0u8; 64];
    sh_rom[10..16].copy_from_slice(&[0x11, 0x22, 0x33, 0x44, 0x55, 0x66]); // params a=0x2211, b=0x4433, c=0x6655
    sh_rom[16..22].copy_from_slice(&HondaKeihinShindengenUnifiedCore::SH_R_KEYSIG);
    let expected_sh =
        HondaKeihinShindengenUnifiedCore::shindengen_recovery_key(&sh_rom, [0x12, 0x34])
            .expect("shindengen recovery");
    let sh_res = compute_oem_seed_key("honda_shindengen_recovery", "1234", 0, None, Some(&sh_rom))
        .expect("sh recovery via registry");
    assert_eq!(sh_res.key_bytes, expected_sh);

    // Saab Trionic 7 (method 0) & Trionic 8 (level 0xFB)
    let expected_t7 = SaabTrionicSecurityAndChecksum::calculate_trionic7_access_key(0x1234, 2);
    let t7_res = compute_oem_seed_key("saab_trionic7", "1234", 2, None, None).expect("t7");
    assert_eq!(t7_res.key_bytes, expected_t7.to_be_bytes());

    let expected_t8 =
        SaabTrionicSecurityAndChecksum::calculate_trionic8_access_key([0x56, 0x78], 0xFB);
    let t8_res = compute_oem_seed_key("saab_trionic8", "5678", 0xFB, None, None).expect("t8");
    assert_eq!(t8_res.key_bytes, expected_t8);
}

#[test]
fn unvalidated_seed_key_algorithms_never_claim_live_hardware_verification() {
    let algos = list_seed_key_algorithms();
    assert_eq!(algos.len(), 12, "all 12 OEM algorithms must remain available for offline derivation");
    for algo in &algos {
        assert!(
            !algo.verified_for_live_hardware,
            "algorithm '{}' must report verified_for_live_hardware=false until physically bench-verified",
            algo.id
        );
        assert!(
            !is_seed_key_verified_for_live(&algo.id),
            "is_seed_key_verified_for_live('{}') must return false without physical capture",
            algo.id
        );
    }

    // Offline Seed/Key calculation stays functional even though live-hardware verification is false.
    let me7 = compute_oem_seed_key("bosch_me7", "12345678", 0, None, None)
        .expect("offline bosch_me7 derivation must keep working");
    assert_eq!(me7.key_bytes.len(), 4);
}

#[test]
fn strict_seed_key_validation_rejects_truncation_fallbacks_and_bad_roms() {
    use kivi_flashing::gm_seed_key_tables::{try_gm_can_key, try_gm_vpw_key, GM_OTHER_ALGO_BASE};
    use kivi_flashing::honda_kline::ShindengenSeedKeyEngine;
    use kivi_flashing::oem_checksum_crypto::SaabTrionicSecurityAndChecksum;

    // parse_u32_be_from_hex rejects 2-byte seeds, odd hex digits, and unary '+'.
    for bad_seed in ["1234", "123", "+1223344", "0x0x11223344", ""] {
        assert!(
            compute_oem_seed_key("bosch_me7", bad_seed, 0, None, None).is_err(),
            "bosch_me7 must reject '{bad_seed}'"
        );
    }

    // GM algorithms reject u16->u8 truncation (>255) and unknown-opcode placeholder rows (0, 252..255).
    for alg in ["gm_vpw", "gm_gmlan", "gm_other"] {
        assert!(compute_oem_seed_key(alg, "1234", 256, None, None).is_err());
        assert!(compute_oem_seed_key(alg, "1234", 0, None, None).is_err());
    }
    assert!(try_gm_vpw_key(0, 0xFFFF).is_err());
    assert!(try_gm_vpw_key(1, 0x1234).is_ok());
    assert!(try_gm_can_key(253, 0xFFFF).is_err());
    assert!(try_gm_can_key(GM_OTHER_ALGO_BASE + 253, 0xFFFF).is_err());
    assert!(try_gm_can_key(GM_OTHER_ALGO_BASE + 1, 0x1234).is_ok());

    // Denso RAM kernel requires explicit 4- or 8-hex-digit chip_xor_key (no silent 0x6703 default).
    assert!(compute_oem_seed_key("denso_ram_kernel", "11223344", 0, None, None).is_err());
    assert!(compute_oem_seed_key("denso_ram_kernel", "11223344", 0, Some("   "), None).is_err());
    assert!(compute_oem_seed_key("denso_ram_kernel", "11223344", 0, Some("670"), None).is_err());
    assert!(compute_oem_seed_key("denso_ram_kernel", "11223344", 0, Some("6703FF"), None).is_err());
    assert!(compute_oem_seed_key("denso_ram_kernel", "11223344", 0, Some("6703"), None).is_ok());

    // Saab T7 rejects invalid methods (>4); Saab T8 supports 0x01/0xFB/0xFD and rejects 0 & invalid.
    assert!(compute_oem_seed_key("saab_trionic7", "1234", 5, None, None).is_err());
    assert!(compute_oem_seed_key("saab_trionic7", "1234", 258, None, None).is_err());
    assert!(SaabTrionicSecurityAndChecksum::try_calculate_trionic7_access_key(0x1234, 5).is_err());
    assert!(compute_oem_seed_key("saab_trionic8", "5678", 0, None, None).is_err());
    assert!(compute_oem_seed_key("saab_trionic8", "5678", 2, None, None).is_err());
    assert!(compute_oem_seed_key("saab_trionic8", "5678", 0x101, None, None).is_err());
    assert!(compute_oem_seed_key("saab_trionic8", "5678", 0x01, None, None).is_ok());
    assert!(compute_oem_seed_key("saab_trionic8", "5678", 0xFD, None, None).is_ok());
    assert!(SaabTrionicSecurityAndChecksum::try_calculate_trionic8_access_key([0x56, 0x78], 0x02).is_err());

    // Bosch EDC16 simulated single-mode rejects bogus levels instead of faking Level 1/3.
    assert!(compute_oem_seed_key("bosch_edc16", "11223344", 1, None, None).is_err());
    assert!(compute_oem_seed_key("bosch_edc16", "11223344", 0, None, None).is_ok());

    // Honda Shindengen write/recovery reject empty/too-small ROM and <6 offset recovery sig.
    assert!(compute_oem_seed_key("honda_shindengen_rom", "1234", 0, None, Some(&[])).is_err());
    assert!(compute_oem_seed_key("honda_shindengen_rom", "1234", 0, None, Some(&[0u8; 16])).is_err());
    let mut bad_rec_rom = vec![0u8; 32];
    bad_rec_rom[2..8].copy_from_slice(&ShindengenSeedKeyEngine::RECOVERY_KEY_SIG);
    assert!(
        compute_oem_seed_key("honda_shindengen_recovery", "1234", 0, None, Some(&bad_rec_rom)).is_err(),
        "recovery signature at offset < 6 must return explicit Err"
    );
}

#[test]
fn hardware_kernel_sessions_block_unverified_write_before_live_bus_tx() {
    use kivi_flashing::device::{Device, DeviceError, DeviceInfo, DeviceKind, MockDevice, TransportKind};
    use kivi_flashing::hardware_kernel_session::{SharedDevice, UdsHardwareKernelSession};
    use kivi_flashing::honda_kline::{HondaEcuType, HondaEcuVendor, ShindengenSeedKeyEngine};
    use kivi_flashing::j2534_types::{PassThruMsg, ProtocolId};
    use kivi_flashing::kernel_session::{KernelError, KernelOperation, KernelSession};
    use kivi_flashing::ram_kernel::KernelArchitecture;
    use kivi_flashing::specialized_kernel_sessions::{
        HondaKLineKernelSession, RamKernelHardwareSession,
    };
    use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};

    struct CountingLiveStub {
        inner: MockDevice,
        tx_count: Arc<AtomicUsize>,
    }
    impl Device for CountingLiveStub {
        fn open(&mut self) -> Result<(), DeviceError> { self.inner.open() }
        fn close(&mut self) -> Result<(), DeviceError> { self.inner.close() }
        fn is_open(&self) -> bool { self.inner.is_open() }
        fn connect(&mut self, p: ProtocolId, b: u32) -> Result<(), DeviceError> { self.inner.connect(p, b) }
        fn disconnect(&mut self) -> Result<(), DeviceError> { self.inner.disconnect() }
        fn is_connected(&self) -> bool { self.inner.is_connected() }
        fn connected_protocol(&self) -> Option<ProtocolId> { self.inner.connected_protocol() }
        fn send(&mut self, msg: &PassThruMsg) -> Result<(), DeviceError> {
            self.tx_count.fetch_add(1, Ordering::SeqCst);
            self.inner.send(msg)
        }
        fn receive(&mut self) -> Result<PassThruMsg, DeviceError> { self.inner.receive() }
        fn read_voltage_millivolts(&mut self) -> Result<u32, DeviceError> {
            self.inner.read_voltage_millivolts()
        }
        fn info(&self) -> DeviceInfo { self.inner.info() }
        fn is_mock(&self) -> bool { false }
    }

    let tx_count = Arc::new(AtomicUsize::new(0));
    let mut inner = MockDevice::new(DeviceKind::J2534, "Live J2534 Stub", TransportKind::Usb);
    inner.open().unwrap();
    inner.connect(ProtocolId::Iso15765, 500_000).unwrap();
    let shared = SharedDevice::new(Box::new(CountingLiveStub {
        inner,
        tx_count: tx_count.clone(),
    }));

    let mut uds = UdsHardwareKernelSession::new(shared.clone(), 1024).with_seed_key("bosch_me7", 0);
    assert_eq!(uds.start(KernelOperation::Write), Err(KernelError::UploadRejected));
    assert_eq!(uds.start(KernelOperation::ReadModifyWrite), Err(KernelError::UploadRejected));

    let mut rom = vec![0xFFu8; 64];
    rom[10..17].copy_from_slice(&ShindengenSeedKeyEngine::WRITE_KEY_SIG);
    let mut shindengen = HondaKLineKernelSession::new(
        shared.clone(),
        HondaEcuVendor::Shindengen,
        HondaEcuType::ShindengenRH850,
        64,
    )
    .with_fast_baud(false)
    .with_shindengen_key_rom(rom);
    assert_eq!(shindengen.start(KernelOperation::Write), Err(KernelError::UploadRejected));

    let mut keihin = HondaKLineKernelSession::new(
        shared.clone(),
        HondaEcuVendor::Keihin,
        HondaEcuType::KeihinM32R,
        64,
    )
    .with_fast_baud(false);
    assert_eq!(keihin.start(KernelOperation::Write), Err(KernelError::UploadRejected));

    let mut ram = RamKernelHardwareSession::new(
        shared,
        KernelArchitecture::Motorola68k,
        0x00FF_8000,
        vec![0xAA; 16],
        64,
    );
    assert_eq!(ram.start(KernelOperation::Write), Err(KernelError::UploadRejected));
    assert_eq!(ram.start(KernelOperation::Read), Err(KernelError::UploadRejected));
    assert_eq!(
        tx_count.load(Ordering::SeqCst),
        0,
        "non-mock write / unverified kernel sessions must reject BEFORE transmitting any frame"
    );
}

#[test]
fn wave_s2_seed_key_vectors_and_unregistered_engine_checks() {
    use kivi_flashing::bench_protocol::UniversalSecurityAccess;
    use kivi_flashing::honda_kline::ShindengenSeedKeyEngine;
    use kivi_flashing::nissan_hitachi::NissanHitachiSeedKey;
    use kivi_flashing::specialized_flasher::KawasakiKdsProtocol;

    // 1. VAG SA2 through seed_key_registry against both independent MIT sa2_seed_key KAT vectors
    let sa2_v1_tape = "6802814993A55A55AA4A05878105952668058249845AA5AA558703F7806A4C";
    let sa2_v1 = compute_oem_seed_key("vag_sa2", "1A1B1C1D", 0, Some(sa2_v1_tape), None)
        .expect("SA2 upstream vector #1");
    assert_eq!(sa2_v1.key_hex, "6A37F02E");

    let sa2_v2_tape = "6802814A10680493080820094A05872212195482499307122011824A058703112010824A0181494C";
    let sa2_v2 = compute_oem_seed_key("vag_sa2", "A04EB1ED", 0, Some(sa2_v2_tape), None)
        .expect("SA2 upstream vector #2");
    assert_eq!(sa2_v2.key_hex, "3C7876D8");

    // 2. Honda Shindengen affine formula check (v7 > 0 vs v7 == 0 guard, hand-derived from spec)
    let mut rom_nonzero_v7 = vec![0u8; 40];
    rom_nonzero_v7[0..7].copy_from_slice(&ShindengenSeedKeyEngine::WRITE_KEY_SIG);
    rom_nonzero_v7[7..9].copy_from_slice(&10u16.to_le_bytes()); // V5 = 10
    rom_nonzero_v7[9..11].copy_from_slice(&3u16.to_le_bytes()); // V6 = 3
    rom_nonzero_v7[11..13].copy_from_slice(&7u16.to_le_bytes()); // V7 = 7
    rom_nonzero_v7[15] = 0xEE;
    rom_nonzero_v7[16] = 0x00;
    // seed = 0x0014 (20): v8 = 3 * (20 + 10) = 90; key = 90 + (20 % 7) = 96 = 0x0060
    let w1 = compute_oem_seed_key("honda_shindengen_rom", "0014", 0, None, Some(&rom_nonzero_v7))
        .expect("shindengen v7>0");
    assert_eq!(w1.key_hex, "0060");

    let mut rom_zero_v7 = rom_nonzero_v7.clone();
    rom_zero_v7[11..13].copy_from_slice(&0u16.to_le_bytes()); // V7 = 0 -> + seed fallback
    // seed = 0x0014 (20): v8 = 90; key = 90 + 20 = 110 = 0x006E
    let w0 = compute_oem_seed_key("honda_shindengen_rom", "0014", 0, None, Some(&rom_zero_v7))
        .expect("shindengen v7==0");
    assert_eq!(w0.key_hex, "006E");

    // 3. Saab Trionic 7 (all 5 methods 0..=4) and Trionic 8 (levels 0x01, 0xFB, 0xFD)
    // Hand-derived expectations for seed = 0x1000: ((val<<2) = 0x4000):
    assert_eq!(compute_oem_seed_key("saab_trionic7", "1000", 0, None, None).unwrap().key_hex, "9DEC");
    assert_eq!(compute_oem_seed_key("saab_trionic7", "1000", 1, None, None).unwrap().key_hex, "E112");
    assert_eq!(compute_oem_seed_key("saab_trionic7", "1000", 2, None, None).unwrap().key_hex, "2086");
    assert_eq!(compute_oem_seed_key("saab_trionic7", "1000", 3, None, None).unwrap().key_hex, "2081");
    assert_eq!(compute_oem_seed_key("saab_trionic7", "1000", 4, None, None).unwrap().key_hex, "20B3");
    assert!(compute_oem_seed_key("saab_trionic7", "1000", 5, None, None).is_err());

    // T8 seed = 0x0020: ror5(0x0020) = 0x0001; + 0xB988 = 0xB989 for level 0x01
    assert_eq!(compute_oem_seed_key("saab_trionic8", "0020", 0x01, None, None).unwrap().key_hex, "B989");
    assert!(compute_oem_seed_key("saab_trionic8", "0020", 0xFB, None, None).is_ok());
    assert!(compute_oem_seed_key("saab_trionic8", "0020", 0xFD, None, None).is_ok());
    assert!(compute_oem_seed_key("saab_trionic8", "0020", 0x00, None, None).is_err());

    // 4. GM 0xFFFF special-case bypass across valid table entries (#1)
    for alg in ["gm_vpw", "gm_gmlan", "gm_other"] {
        assert_eq!(
            compute_oem_seed_key(alg, "FFFF", 1, None, None).unwrap().key_hex,
            "FFFF",
            "{alg} #1 must preserve 0xFFFF fixed return"
        );
    }

    // 5. Unregistered / standalone solvers (SK-AUD-11 offline determinism & boundary checks)
    let f1 = UniversalSecurityAccess::solve_feistel_5round([0x12, 0x34, 0x56, 0x78]);
    let f2 = UniversalSecurityAccess::solve_feistel_5round([0x12, 0x34, 0x56, 0x78]);
    let f3 = UniversalSecurityAccess::solve_feistel_5round([0x12, 0x34, 0x56, 0x79]);
    assert_eq!(f1, f2);
    assert_ne!(f1, f3);

    let r1 = UniversalSecurityAccess::solve_rotate_xor_5round([0xAA, 0xBB, 0xCC, 0xDD]);
    let r2 = UniversalSecurityAccess::solve_rotate_xor_5round([0xAA, 0xBB, 0xCC, 0xDD]);
    let r3 = UniversalSecurityAccess::solve_rotate_xor_5round([0xAA, 0xBB, 0xCC, 0xDE]);
    assert_eq!(r1, r2);
    assert_ne!(r1, r3);

    let nh1 = NissanHitachiSeedKey::compute_key2([0x01, 0x02, 0x03, 0x04]);
    let nh2 = NissanHitachiSeedKey::compute_key2([0x01, 0x02, 0x03, 0x05]);
    assert_ne!(nh1, nh2);

    const { assert!(KawasakiKdsProtocol::KDS_KEY_IS_SIMULATED_PLACEHOLDER); }
    assert_eq!(
        KawasakiKdsProtocol::calculate_kds_key([0, 0, 0, 0]),
        [0x0D, 0x80, 0x6E, 0x6C]
    );
}
