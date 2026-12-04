//! Phase 2A — ECU Identity, Generation Isolation, and Non-Circular MCU Closure Tests.
//!
//! 100% deterministic synthetic unit/integration verification for every positive
//! and hard-negative control authorized in Phase 2A:
//! - BMW MS41 / MS42 / MS43 (concatenated header + offset) / MSS54 (tripled 21132x) / MEVD17
//! - VAG ME7 / EDC15 / EDC16 (including OBD 03G906021* + 1037*) / EDC17 + SB_V co-occurrence
//! - Suzuki 32990 RH850, Gen 3 5JCZ (32920-10LC* RH850), and Gen 2 32920 SuperH
//! - GM Delco-less P01 (512K) / P59 (1M) multi-signal detection + strict negatives
//! - Honda Keihin (K64 SuperH corroboration vs K61/MGZ TriCore contradiction) & abstention

use kivi_scanner::blind_v3::{discover_blind_v3_with_db, BlindV3ScanOptions};
use kivi_scanner::confidence_provenance::DimensionConfidence;
use kivi_scanner::ecu_fingerprint::{identify_ecu_rom, EcuFingerprint, EcuIdentityStatus};
use kivi_scanner::map_classifier::{
    classify_blind_table_with_context, ClassificationDecision, ClassifierIdentityContext,
    McuArchVerificationState, SpecificityTier,
};
use kivi_scanner::mcu_arch::{detect_mcu_arch, McuArch};
use kivi_scanner::mcu_verification::assess_mcu_architecture_from_rom;
use kivi_scanner::rule_distiller::load_merged_v3_db;

fn write_ascii(buf: &mut [u8], off: usize, s: &str) {
    let bytes = s.as_bytes();
    buf[off..off + bytes.len()].copy_from_slice(bytes);
}

fn seed_c166_vector_and_dpp(buf: &mut [u8], code_off: usize) {
    // Inject explicit C166 0xFA JMPS interrupt vector slots at 0x0000..0x0020
    for slot in 0..8usize {
        let off = slot * 4;
        buf[off] = 0xFA;
        buf[off + 1] = 0x00;
        buf[off + 2] = 0x00;
        buf[off + 3] = 0x10;
    }
    // Inject DPP0..3 initialization (E6 00..03 lo hi) + F2 direct-memory references
    let mut off = code_off;
    for dpp in 0x00u8..=0x03u8 {
        buf[off..off + 4].copy_from_slice(&[0xE6, dpp, 0x02, 0x00]);
        off += 4;
    }
    for i in 0..32usize {
        buf[off + i * 4..off + i * 4 + 4].copy_from_slice(&[0xF2, 0xF4, 0x10, 0x20]);
    }
    buf[off + 128..off + 130].copy_from_slice(&[0xCB, 0x00]);
}

fn seed_rh850_pairs(buf: &mut [u8], off: usize, count: usize) {
    // movhi + ld/st pair encoding recognized by mcu_arch & code_xref:
    // h0: (0x32 << 5) | (r_w << 11) with r_w=3, h2: (0x38 << 5) | 3
    let r_w: u16 = 3;
    let h0 = (0x32u16 << 5) | (r_w << 11);
    let h2 = (0x38u16 << 5) | r_w;
    for i in 0..count {
        let p = off + i * 8;
        if p + 8 <= buf.len() {
            buf[p..p + 2].copy_from_slice(&h0.to_le_bytes());
            buf[p + 2..p + 4].copy_from_slice(&0x0004u16.to_le_bytes());
            buf[p + 4..p + 6].copy_from_slice(&h2.to_le_bytes());
            buf[p + 6..p + 8].copy_from_slice(&0x0010u16.to_le_bytes());
        }
    }
}

fn seed_m68k_code(buf: &mut [u8], code_off: usize) {
    // LINK A6,#-4 ; MOVEM.L ; UNLK A6 ; RTS patterns
    for i in 0..48usize {
        let p = code_off + i * 8;
        if p + 8 <= buf.len() {
            buf[p..p + 2].copy_from_slice(&0x4E56u16.to_be_bytes());
            buf[p + 2..p + 4].copy_from_slice(&0xFFF8u16.to_be_bytes());
            buf[p + 4..p + 6].copy_from_slice(&0x4E5Eu16.to_be_bytes());
            buf[p + 6..p + 8].copy_from_slice(&0x4E75u16.to_be_bytes());
        }
    }
}

fn seed_superh_code(buf: &mut [u8], code_off: usize) {
    // SH reset vector SP/PC + PC-rel MOV.L @(disp,PC) -> literal target in ROM + RTS+NOP
    buf[0..4].copy_from_slice(&0x0000_1000u32.to_be_bytes());
    buf[4..8].copy_from_slice(&0xFFFF_1000u32.to_be_bytes());
    let lit_base = (code_off + 0x200) & !3;
    for k in 0..32usize {
        if lit_base + k * 4 + 4 <= buf.len() {
            buf[lit_base + k * 4..lit_base + k * 4 + 4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        }
    }
    for i in 0..64usize {
        let p = (code_off + i * 6) & !1;
        if p + 6 <= buf.len() && p + 64 < lit_base {
            let disp = ((lit_base - ((p & !3) + 4)) / 4).min(255) as u8;
            buf[p..p + 2].copy_from_slice(&[0xD0, disp]);
            buf[p + 2..p + 4].copy_from_slice(&0x000Bu16.to_be_bytes());
            buf[p + 4..p + 6].copy_from_slice(&0x0009u16.to_be_bytes());
        }
    }
}

fn seed_tricore_code(buf: &mut [u8], off: usize) {
    // TriCore BMHD marker at 0x0000 + MOVH.A a1,0 + BOL LD.W [a1]0x1000 (EA=0x1000 in ROM) + RET (00 90)
    buf[0..4].copy_from_slice(&[0x59, 0xB3, 0x59, 0x00]);
    for i in 0..32usize {
        let p = off + i * 12;
        if p + 12 <= buf.len() {
            buf[p..p + 4].copy_from_slice(&0x1000_0091u32.to_le_bytes());
            buf[p + 4..p + 8].copy_from_slice(&0x0100_10D9u32.to_le_bytes());
            buf[p + 8..p + 12].copy_from_slice(&0x8001_0000u32.to_le_bytes());
        }
    }
    buf[off + 384..off + 386].copy_from_slice(&[0x00, 0x90]);
}

fn assess(rom: &[u8], _fp: &EcuFingerprint) -> McuArchVerificationState {
    assess_mcu_architecture_from_rom(rom, "phase2a_test").verification_state
}

#[test]
fn bmw_generations_ms41_ms42_ms43_concat_mss54_and_mevd17_positive_and_hard_negative() {
    // 1. BMW MS41 (256K + [4E 00 FF FF]) positive
    let mut ms41 = vec![0xFFu8; 256 * 1024];
    ms41[0x1200..0x1204].copy_from_slice(&[0x4E, 0x00, 0xFF, 0xFF]);
    write_ascii(&mut ms41, 0x1300, "MS410 1429861");
    let fp_ms41 = identify_ecu_rom(&ms41);
    assert_eq!(fp_ms41.identity_status, EcuIdentityStatus::Confirmed);
    assert_eq!(fp_ms41.family, "BMW MS41");

    // 2. BMW MS42 positive + C166 JMPS table corroboration (no TriCore false positive)
    let mut ms42 = vec![0xFFu8; 0x8_0000];
    seed_c166_vector_and_dpp(&mut ms42, 0x1000);
    write_ascii(&mut ms42, 0x3F80, "5WK9037---0405221713MS420002");
    write_ascii(&mut ms42, 0x48008, "0110C60");
    let fp_ms42 = identify_ecu_rom(&ms42);
    assert_eq!(fp_ms42.identity_status, EcuIdentityStatus::Confirmed);
    assert_eq!(fp_ms42.family, "BMW MS42");
    assert_eq!(detect_mcu_arch(&ms42).arch, McuArch::C166);
    assert_eq!(assess(&ms42, &fp_ms42), McuArchVerificationState::IndependentlyCorroborated);

    // 3. BMW MS43 concatenated Siemens header "...37MS4306..." + cal 430069 + C166
    let mut ms43 = vec![0xFFu8; 0x8_0000];
    seed_c166_vector_and_dpp(&mut ms43, 0x1000);
    write_ascii(&mut ms43, 0x3F80, "5WK90027--1061330037MS4306041405115841657735");
    write_ascii(&mut ms43, 0x48000, "/01100220133104402551"); // long table noise must NOT fire MS42!
    write_ascii(&mut ms43, 0x6FFBA, "430069");
    let fp_ms43 = identify_ecu_rom(&ms43);
    assert_eq!(fp_ms43.identity_status, EcuIdentityStatus::Confirmed);
    assert_eq!(fp_ms43.family, "BMW MS43");
    assert!(fp_ms43.cal_ids.iter().any(|c| c == "430069"));
    assert!(
        fp_ms43.evidence.iter().any(|e| e.contains("@0x3F80")),
        "MS43 concatenated evidence must preserve exact byte offset: {:?}",
        fp_ms43.evidence
    );
    assert_eq!(detect_mcu_arch(&ms43).arch, McuArch::C166);

    // 4. MS43 hard negatives: arbitrary "MS43" substring or bare concat without 4300xx -> Unknown
    let mut arbitrary_ms43 = vec![0xFFu8; 0x8_0000];
    write_ascii(&mut arbitrary_ms43, 0x2000, "FOOMS43BAR RANDOMTEXTMS43TEST MYMS43ECU");
    assert_eq!(identify_ecu_rom(&arbitrary_ms43).identity_status, EcuIdentityStatus::Unknown);

    let mut ms43_no_cal = vec![0xFFu8; 0x8_0000];
    write_ascii(&mut ms43_no_cal, 0x3F80, "5WK90027--1061330037MS4306041405115841657735");
    assert_eq!(
        identify_ecu_rom(&ms43_no_cal).identity_status,
        EcuIdentityStatus::Unknown,
        "Concatenated MS43 header without calibration ID must safely abstain"
    );

    // 5. BMW MSS54 tripled 16-byte IDs (211322/211323/211325) + M68k full detection
    for (sz, id, expect_var) in [
        (0x8_0000usize, "211322002801J429", "MSS54"),
        (0x10_0000usize, "211323002501J469", "MSS54HP"),
        (0x1_0000usize, "211325000401PD31", "MSS54 CSL"),
    ] {
        let mut mss = vec![0xFFu8; sz];
        if sz >= 0x8_0000 {
            mss[0..4].copy_from_slice(&0x0000_0000u32.to_be_bytes());
            mss[4..8].copy_from_slice(&0x0000_0200u32.to_be_bytes());
            seed_m68k_code(&mut mss, 0x1000);
        }
        let tripled = format!("{id}{id}{id}");
        write_ascii(&mut mss, 0x4000, &tripled);
        let fp_mss = identify_ecu_rom(&mss);
        assert_eq!(fp_mss.identity_status, EcuIdentityStatus::Confirmed);
        assert_eq!(fp_mss.family, "BMW MSS54");
        assert!(fp_mss.variant.as_deref().is_some_and(|v| v.contains(expect_var)));
        assert_eq!(fp_mss.cal_ids, vec![id.to_string()]);
        if sz >= 0x8_0000 {
            assert_eq!(detect_mcu_arch(&mss).arch, McuArch::M68k);
        }
    }

    // 6. MSS54 hard negatives: partial prefixes "211322" / "211323" and bare "MSS54" -> Unknown
    let mut mss_partial = vec![0xFFu8; 0x8_0000];
    write_ascii(&mut mss_partial, 0x2000, "211322 211323 BMW_MSS54 SIEMENS");
    assert_eq!(identify_ecu_rom(&mss_partial).identity_status, EcuIdentityStatus::Unknown);

    // 7. BMW MEVD17 positive with legitimate Bosch TriCore boot/cal SB_V co-occurrence
    let mut mevd17 = vec![0xFFu8; 0x40_0000];
    seed_tricore_code(&mut mevd17, 0x100);
    write_ascii(&mut mevd17, 0x4000, "MEVD1729 MED17 0261S07555 ME(D)/EDC17 SB_V10.00.00");
    let fp_mevd17 = identify_ecu_rom(&mevd17);
    assert_eq!(fp_mevd17.identity_status, EcuIdentityStatus::Confirmed);
    assert_eq!(fp_mevd17.family, "Bosch MED17");
    assert_eq!(detect_mcu_arch(&mevd17).arch, McuArch::TriCore);

    // 8. Intra-OEM & Cross-OEM BMW conflicts: MS41+MS42, MS42+MS43, MS43+MSS54, MS43+MEVD17, MSS54+MEVD17
    let mut c_41_42 = ms41.clone();
    write_ascii(&mut c_41_42, 0x5000, "MS42 0110C60 SIEMENS");
    assert_eq!(identify_ecu_rom(&c_41_42).identity_status, EcuIdentityStatus::Conflict);

    let mut c_42_43 = ms42.clone();
    write_ascii(&mut c_42_43, 0x6000, "MS43 430069");
    assert_eq!(identify_ecu_rom(&c_42_43).identity_status, EcuIdentityStatus::Conflict);

    let mut c_43_54 = ms43.clone();
    write_ascii(&mut c_43_54, 0x7000, "211323002501J469211323002501J469211323002501J469");
    assert_eq!(identify_ecu_rom(&c_43_54).identity_status, EcuIdentityStatus::Conflict);

    let mut c_43_17 = mevd17.clone();
    write_ascii(&mut c_43_17, 0x7000, "5WK90027--1061330037MS43060414051158 430069");
    assert_eq!(identify_ecu_rom(&c_43_17).identity_status, EcuIdentityStatus::Conflict);

    let mut c_54_17 = mevd17.clone();
    write_ascii(&mut c_54_17, 0x7000, "211322002801J429211322002801J429211322002801J429");
    assert_eq!(identify_ecu_rom(&c_54_17).identity_status, EcuIdentityStatus::Conflict);
}

#[test]
fn vag_bosch_generations_obd_edc16_conflicts_and_mfg_only_abstention() {
    // 1. Valid EDC16 OBD partial (03G906021AN + 1037393521P447HAXN, no 0281 or EDC16 ASCII)
    let mut edc16_obd = vec![0xFFu8; 0x20_0000];
    write_ascii(&mut edc16_obd, 0x180010, "1037393521P447HAXN");
    write_ascii(&mut edc16_obd, 0x1C0CBE, "03G906021AN 03G906021TC");
    let fp_edc16 = identify_ecu_rom(&edc16_obd);
    assert_eq!(fp_edc16.identity_status, EcuIdentityStatus::Confirmed);
    assert!(fp_edc16.family.contains("EDC16"));

    // 1b. PN without Bosch SW/HW -> abstains safely
    let mut edc16_pn_only = vec![0xFFu8; 0x20_0000];
    write_ascii(&mut edc16_pn_only, 0x1C0CBE, "03G906021AN");
    assert_eq!(identify_ecu_rom(&edc16_pn_only).identity_status, EcuIdentityStatus::Unknown);

    // 2. Valid EDC17 + SB_V boot/cal co-occurrence (not a conflict)
    let mut edc17 = vec![0xFFu8; 0x20_0000];
    seed_tricore_code(&mut edc17, 0x100);
    write_ascii(&mut edc17, 0x2000, "EDC17 03L906018AA 0281016123 ME(D)/EDC17 SB_V10");
    let fp_edc17 = identify_ecu_rom(&edc17);
    assert_eq!(fp_edc17.identity_status, EcuIdentityStatus::Confirmed);
    assert_eq!(fp_edc17.family, "Bosch EDC17");

    // 3. Incompatible VAG Bosch generation conflicts -> Conflict
    let mut c_15_17 = edc17.clone();
    write_ascii(&mut c_15_17, 0x5000, "EDC15P 038906019CJ");
    assert_eq!(identify_ecu_rom(&c_15_17).identity_status, EcuIdentityStatus::Conflict);

    let mut c_me7_17 = edc17.clone();
    write_ascii(&mut c_me7_17, 0x5000, "ME7.5 0261207955");
    assert_eq!(identify_ecu_rom(&c_me7_17).identity_status, EcuIdentityStatus::Conflict);

    let mut c_16_17 = edc17.clone();
    write_ascii(&mut c_16_17, 0x5000, "EDC16U34 03G906021AN");
    assert_eq!(identify_ecu_rom(&c_16_17).identity_status, EcuIdentityStatus::Conflict);

    // 4. Shared Bosch manufacturer-only tokens without generation identity -> Unknown
    let mut mfg_only = vec![0xFFu8; 0x10_0000];
    write_ascii(&mut mfg_only, 0x1000, "BOSCH 0261 1037000001");
    assert_eq!(identify_ecu_rom(&mfg_only).identity_status, EcuIdentityStatus::Unknown);
}

#[test]
fn suzuki_gen3_5jcz_rh850_closure_vs_gen2_superh_and_rulepack_isolation() {
    let db = load_merged_v3_db(None);

    // Synthetic Gen 3 5JCZ (2 MiB, 0x0..0xFFFF erased, [E0 57 40 10] vector @0x10000, BSW_RH_CORE, 32920-10LC0, RH850 ISA)
    let mut rom_5jcz = vec![0xFFu8; 0x20_0000];
    rom_5jcz[0x10000..0x10004].copy_from_slice(&[0xE0, 0x57, 0x40, 0x10]);
    seed_rh850_pairs(&mut rom_5jcz, 0x12000, 60);
    write_ascii(&mut rom_5jcz, 0x18000, "BSW_RH_CORE_A RV850 32920-10LC0 5JCZSNC0");

    let fp = identify_ecu_rom(&rom_5jcz);
    assert_eq!(fp.identity_status, EcuIdentityStatus::Confirmed);
    assert_eq!(fp.family, "Suzuki Denso RH850");
    assert_eq!(detect_mcu_arch(&rom_5jcz).arch, McuArch::Rh850);
    assert_eq!(assess(&rom_5jcz, &fp), McuArchVerificationState::IndependentlyCorroborated);

    // Zero 32920 rule leakage onto Gen 3 5JCZ
    let rep = discover_blind_v3_with_db(&rom_5jcz, &BlindV3ScanOptions::default(), &db);
    let leaked_32920 = rep
        .tables
        .iter()
        .filter(|t| t.classification.as_ref().is_some_and(|c| c.rule_id.starts_with("v3_32920_")))
        .count();
    assert_eq!(leaked_32920, 0, "Gen 3 5JCZ must never fire 32920 SuperH rules");

    // Gen 2 32920-41G00 SuperH still cleanly corroborated
    let mut rom_41g = vec![0xFFu8; 0x4_0000];
    seed_superh_code(&mut rom_41g, 0x200);
    write_ascii(&mut rom_41g, 0x3000, "DENSO 32920-41G00");
    let fp_sh = identify_ecu_rom(&rom_41g);
    assert_eq!(fp_sh.identity_status, EcuIdentityStatus::Confirmed);
    assert_eq!(fp_sh.family, "Suzuki Denso SuperH");
    assert_eq!(detect_mcu_arch(&rom_41g).arch, McuArch::SuperH);
    assert_eq!(assess(&rom_41g, &fp_sh), McuArchVerificationState::IndependentlyCorroborated);

    // Bad MCU (TriCore code inside RH850 wrapper) -> contradicts RH850 and suppresses inferred MCU
    let mut bad_mcu = vec![0xFFu8; 0x20_0000];
    seed_tricore_code(&mut bad_mcu, 0x1000);
    write_ascii(&mut bad_mcu, 0x4000, "32990-48L20 ECM-010L0");
    let full_bad = assess_mcu_architecture_from_rom(&bad_mcu, "bad_mcu");
    assert!(full_bad.actual_architecture.has_contradicted_hypothesis);
    assert_eq!(full_bad.actual_architecture.inferred_arch, None);
    assert_eq!(full_bad.actual_architecture.state, DimensionConfidence::Unknown);
}

#[test]
fn gm_p01_p59_delco_less_multi_signal_positive_and_negative_controls() {
    // P01 (512K): M68k reset vector + dual 0x4AFC + OS struct 12212156
    let mut p01 = vec![0xFFu8; 0x8_0000];
    p01[0..8].copy_from_slice(&[0x00, 0xFF, 0xCE, 0x00, 0x00, 0x00, 0x04, 0x40]);
    p01[0x1FFFE..0x20000].copy_from_slice(&[0x4A, 0xFC]);
    p01[0x7FFFE..0x80000].copy_from_slice(&[0x4A, 0xFC]);
    let os_p01 = b"12212156\0\0\0\0\0\0\0\0\x04\xA7";
    p01[0x20040..0x20040 + os_p01.len()].copy_from_slice(os_p01);
    seed_m68k_code(&mut p01, 0x440);
    let fp_p01 = identify_ecu_rom(&p01);
    assert_eq!(fp_p01.identity_status, EcuIdentityStatus::Confirmed);
    assert_eq!(fp_p01.family, "GM P01 (512K)");
    assert_eq!(fp_p01.cal_ids, vec!["12212156"]);
    assert_eq!(detect_mcu_arch(&p01).arch, McuArch::M68k);

    // P59 (1M): M68k reset vector + dual 0x4AFC + OS struct 12587603
    let mut p59 = vec![0xFFu8; 0x10_0000];
    p59[0..8].copy_from_slice(&[0x00, 0xFF, 0xCE, 0x00, 0x00, 0x00, 0x04, 0x40]);
    p59[0x1FFFE..0x20000].copy_from_slice(&[0x4A, 0xFC]);
    p59[0xFFFFE..0x10_0000].copy_from_slice(&[0x4A, 0xFC]);
    let os_p59 = b"12587603\0\0\0\0\0\0\0\0\x04\xA7";
    p59[0x20040..0x20040 + os_p59.len()].copy_from_slice(os_p59);
    seed_m68k_code(&mut p59, 0x440);
    let fp_p59 = identify_ecu_rom(&p59);
    assert_eq!(fp_p59.identity_status, EcuIdentityStatus::Confirmed);
    assert_eq!(fp_p59.family, "GM P59 (1M)");
    assert_eq!(fp_p59.cal_ids, vec!["12587603"]);

    // Negative 1: Reset vector ONLY -> Unknown
    let mut vec_only = vec![0xFFu8; 0x8_0000];
    vec_only[0..8].copy_from_slice(&[0x00, 0xFF, 0xCE, 0x00, 0x00, 0x00, 0x04, 0x40]);
    assert_eq!(identify_ecu_rom(&vec_only).identity_status, EcuIdentityStatus::Unknown);

    // Negative 2: Reset vector + dual 0x4AFC WITHOUT OS struct -> Unknown
    let mut no_os = vec_only.clone();
    no_os[0x1FFFE..0x20000].copy_from_slice(&[0x4A, 0xFC]);
    no_os[0x7FFFE..0x80000].copy_from_slice(&[0x4A, 0xFC]);
    assert_eq!(identify_ecu_rom(&no_os).identity_status, EcuIdentityStatus::Unknown);

    // Negative 3: Bare 512K noise -> Unknown
    let bare = vec![0xAAu8; 0x8_0000];
    assert_eq!(identify_ecu_rom(&bare).identity_status, EcuIdentityStatus::Unknown);
}

#[test]
fn honda_keihin_superh_corroboration_contradiction_and_bare_bin_abstention() {
    // 1. Bare Honda BIN without Keihin checksum/trailer structure or OEM part/brand signature -> Unknown
    let mut bare_honda = vec![0x55u8; 0x4_0000];
    write_ascii(&mut bare_honda, 0x1000, "HONDA PGM K64 256K");
    assert_eq!(identify_ecu_rom(&bare_honda).identity_status, EcuIdentityStatus::Unknown);

    // 2. K64 Keihin with SuperH ISA + KEIHIN + valid Keihin cal -> Confirmed + IndependentlyCorroborated
    let mut k64_sh = vec![0xFFu8; 0x10_0000];
    seed_superh_code(&mut k64_sh, 0x1000);
    write_ascii(&mut k64_sh, 0x4000, "KEIHIN 38770-K64-N04 K64J108");
    let fp_k64 = identify_ecu_rom(&k64_sh);
    assert_eq!(fp_k64.identity_status, EcuIdentityStatus::Confirmed);
    assert_eq!(fp_k64.family, "Honda PGM-FI / Keihin");
    assert_eq!(detect_mcu_arch(&k64_sh).arch, McuArch::SuperH);
    assert_eq!(assess(&k64_sh, &fp_k64), McuArchVerificationState::IndependentlyCorroborated);

    // 3. Keihin with contradictory TriCore detection -> ContradictsFamily suppressed
    let mut k61_tc = vec![0xFFu8; 0x4_0000];
    seed_tricore_code(&mut k61_tc, 0x100);
    write_ascii(&mut k61_tc, 0x2000, "KEIHIN 38770-K61-601 K61J101");
    let fp_k61 = identify_ecu_rom(&k61_tc);
    assert_eq!(fp_k61.identity_status, EcuIdentityStatus::Confirmed);
    assert_eq!(assess(&k61_tc, &fp_k61), McuArchVerificationState::ContradictsFamily);
    // Classifier must block family-tier rules under ContradictsFamily
    let db = load_merged_v3_db(None);
    let ctx = ClassifierIdentityContext::from_rom(&k61_tc);
    assert_eq!(ctx.mcu_arch_verified, McuArchVerificationState::ContradictsFamily);
    let tbl = kivi_scanner::blind_automap::BlindTable {
        address: 0x30000,
        rows: 8,
        cols: 8,
        cell_bits: 16,
        little_endian: true,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        raw_min: 100.0,
        raw_max: 2000.0,
        matrix: vec![vec![500.0; 8]; 8],
        x_axis: None,
        y_axis: None,
        suggested_scaling: kivi_scanner::blind_automap::SuggestedScaling {
            equation: "X".to_string(),
            unit: String::new(),
            decimals: 0,
            rationale: String::new(),
        },
        label: "probe".to_string(),
        is_signed: false,
        is_float: false,
        is_curve: false,
        detector_source: "test".to_string(),
        is_flat: false,
        quality_score: 0.9,
    };
    let dec = classify_blind_table_with_context(&tbl, Some(&k61_tc), &db, &ctx);
    assert_eq!(ctx.mcu_arch_verified, McuArchVerificationState::ContradictsFamily);
    assert!(
        !matches!(
            dec,
            ClassificationDecision::Matched(ref c) if c.specificity_tier >= SpecificityTier::EcuFamily
        ),
        "ContradictsFamily must block family/exact classification, got {dec:?}"
    );
}
