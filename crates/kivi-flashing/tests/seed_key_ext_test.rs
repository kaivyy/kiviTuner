use kivi_flashing::oem_checksum_crypto::{
    DensoSh705xBootAndEepromEngine, HondaKeihinShindengenUnifiedCore,
    SaabTrionicSecurityAndChecksum,
};
use kivi_flashing::seed_key_registry::{compute_oem_seed_key, list_seed_key_algorithms};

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
