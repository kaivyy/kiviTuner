use kivi_scanner::blind_v2::{blind_discover_v2, BlindV2Options};
use kivi_scanner::blind_v3::{
    blind_candidate_identity_key, discover_blind_v3, validate_blind_review_record,
    BlindCandidateReviewDecision, BlindCandidateReviewRecord, BlindV3ScanOptions,
};
use kivi_scanner::confidence_provenance::EvidenceOrigin;
use kivi_scanner::dtc_table_scan::scan_dtc_tables;
use std::time::Instant;

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[test]
fn scan_dtc_tables_handles_large_plausible_filler_runs_in_linear_time() {
    // Construct 256 KiB containing:
    // 1. 120,000 repeated plausible words `0x0101` (240 KiB, worst-case quadratic trap for old O(N^2) loop)
    // 2. Immediately followed by 12 distinct SAE P-codes (`0x0102..=0x010D`) + nearby switch mask table
    let mut rom = vec![0xFFu8; 262_144];
    let run_start = 0x1000usize;
    let repeat_words = 120_000usize;
    for i in 0..repeat_words {
        rom[run_start + i * 2..run_start + i * 2 + 2].copy_from_slice(&0x0101u16.to_be_bytes());
    }
    // Tail suffix: only 6 repeated `0x0101` words before 12 distinct words -> 18 words, 13 distinct (13*2 >= 18)
    let distinct_off = run_start + repeat_words * 2;
    for k in 0..12usize {
        let code = 0x0102u16 + k as u16;
        rom[distinct_off + k * 2..distinct_off + k * 2 + 2].copy_from_slice(&code.to_be_bytes());
    }
    // 14 copies of 0x0101 + 12 distinct words = 26 words, 13 distinct (13*2 == 26).
    let expected_start = distinct_off - 14 * 2;
    // Switch table 0x20 bytes past the end of the P-code run (in 0xFF-padded region after distinct_off)
    let sw_off = distinct_off + 24 + 0x20;
    for j in 0..26 {
        rom[sw_off + j] = if j % 3 == 0 { 1 } else { 0 };
    }

    let t0 = Instant::now();
    let hits = scan_dtc_tables(&rom, 8);
    let elapsed_ms = t0.elapsed().as_millis();

    assert!(
        elapsed_ms < 250,
        "scan_dtc_tables must run in linear time (<250ms debug), took {elapsed_ms}ms"
    );
    let be_hit = hits
        .iter()
        .find(|h| h.big_endian && h.code_table_offset == expected_start)
        .expect("must find exact suffix boundary inside plausible run");
    assert_eq!(be_hit.entry_count, 26);
    assert_eq!(be_hit.switch_table_offset, Some(sw_off));
}

#[test]
fn blind_v2_discovers_suffix_axes_progressive_curve_and_avoids_u32_aliasing() {
    let pattern = [0x55u8, 0xAA, 0x11];
    let mut rom: Vec<u8> = (0..32_768).map(|i| pattern[i % 3]).collect();

    // 1) Adjacent packed 12x16 u16_be surfaces (must be kept as u16_be, NOT merged into 16x16 u32_be!)
    let u16_base1 = 0x1000usize;
    let u16_base2 = u16_base1 + 12 * 16 * 2;
    for tbl in [u16_base1, u16_base2] {
        for r in 0..12 {
            for c in 0..16 {
                let v = 900u16 + (r as u16) * 18 + (c as u16) * 9;
                let o = tbl + (r * 16 + c) * 2;
                rom[o..o + 2].copy_from_slice(&v.to_be_bytes());
            }
        }
    }

    // 2) Suffix-axis [Z][X][Y] 6x6 u16_le table (MG1 layout: Z before contiguous axes)
    let z_suffix = 0x2800usize;
    for r in 0..6 {
        for c in 0..6 {
            let v = 2200u16 + (r as u16) * 140 + (c as u16) * 85;
            let o = z_suffix + (r * 6 + c) * 2;
            rom[o..o + 2].copy_from_slice(&v.to_le_bytes());
        }
    }
    let ax_x_off = z_suffix + 6 * 6 * 2;
    for i in 0..6u16 {
        let o = ax_x_off + (i as usize) * 2;
        rom[o..o + 2].copy_from_slice(&(800 + i * 600).to_le_bytes());
    }
    let ax_y_off = ax_x_off + 6 * 2;
    for i in 0..6u16 {
        let o = ax_y_off + (i as usize) * 2;
        rom[o..o + 2].copy_from_slice(&(100 + i * 150).to_le_bytes());
    }

    // 3) Progressive multi-slope axis + 1-D u8 curve (expanding steps 100..2800, max/min = 28x)
    let prog_ax = 0x4000usize;
    let prog_vals: [u16; 10] = [400, 500, 650, 900, 1300, 1900, 2800, 4100, 6000, 8800];
    for (i, &v) in prog_vals.iter().enumerate() {
        let o = prog_ax + i * 2;
        rom[o..o + 2].copy_from_slice(&v.to_be_bytes());
    }
    let prog_z = prog_ax + prog_vals.len() * 2;
    let curve_vals: [u8; 10] = [12, 24, 38, 55, 76, 98, 124, 152, 184, 215];
    rom[prog_z..prog_z + 10].copy_from_slice(&curve_vals);

    let cands = blind_discover_v2(
        &rom,
        &BlindV2Options {
            include_curves: true,
            ..BlindV2Options::default()
        },
    );

    assert!(
        cands.iter().any(|c| c.address == z_suffix && c.rows == 6 && c.cols == 6 && c.x_axis.is_some()),
        "expected suffix-axis [Z][X][Y] table @0x{z_suffix:X}, got {:?}",
        cands.iter().map(|c| (c.address, c.rows, c.cols, &c.dtype_label, &c.detection_source)).collect::<Vec<_>>()
    );
    assert!(
        !cands.iter().any(|c| c.elem_bytes == 4 && c.detection_source == "scan_32bit_tables" && c.address >= u16_base1 && c.address < u16_base2 + 64),
        "adjacent packed u16 tables must not alias as u32 32-bit surface"
    );
    assert!(
        cands.iter().any(|c| c.address == prog_z && c.is_curve && c.cols == 10),
        "expected progressive multi-slope axis curve @0x{prog_z:X}"
    );

    // Null-control Fisher-Yates shuffle keeps high 2D/1D SNR
    let mut twin = rom.clone();
    let mut rng = 0xBAD5_EED1_u64;
    let words = twin.len() / 2;
    for i in (1..words).rev() {
        let j = (splitmix64(&mut rng) as usize) % (i + 1);
        twin.swap(i * 2, j * 2);
        twin.swap(i * 2 + 1, j * 2 + 1);
    }
    let null_cands = blind_discover_v2(
        &twin,
        &BlindV2Options {
            include_curves: true,
            ..BlindV2Options::default()
        },
    );
    assert!(
        cands.len() > null_cands.len() * 3,
        "expected >3x SNR over shuffled twin: real={} null={}",
        cands.len(),
        null_cands.len()
    );

    // Blind V3 confirmation preserves zero automatic promotions and validates review hashes strictly
    let v3 = discover_blind_v3(&rom, &BlindV3ScanOptions::default());
    assert_eq!(
        v3.confirmation_summary.as_ref().map(|c| c.confirmed_count).unwrap_or(0),
        0,
        "Blind V3 must never auto-promote uncorroborated candidates to Confirmed"
    );
    let sha = "e".repeat(64);
    let review = BlindCandidateReviewRecord {
        key: blind_candidate_identity_key(z_suffix, 6, 6, 16, true, false, false, &sha),
        address: z_suffix,
        rows: 6,
        cols: 6,
        cell_bits: 16,
        little_endian: true,
        is_signed: false,
        is_float: false,
        rom_sha256: sha.clone(),
        decision: BlindCandidateReviewDecision::Confirmed,
        origin: EvidenceOrigin::ManualReviewed,
        reviewed_at_ms: 99,
        note: None,
    };
    assert!(validate_blind_review_record(&review, rom.len(), Some(&sha)).is_ok());
    assert!(validate_blind_review_record(&review, rom.len(), Some(&"f".repeat(64))).is_err());
}

#[test]
fn optional_modern_corpus_wave4_speed_and_null_snr_check() {
    let root = match kivi_core::corpus_test_support::resolve_ecu_master_db_strict() {
        kivi_core::corpus_test_support::CorpusResolution::Available(p) => p,
        kivi_core::corpus_test_support::CorpusResolution::NotConfigured => {
            println!(
                "{}",
                kivi_core::corpus_test_support::CorpusRunSummary {
                    state: kivi_core::corpus_test_support::CorpusTestState::NotRunExternalCorpus,
                    expected: 1,
                    discovered: 0,
                    valid: 0,
                    executed: 0,
                    skipped: 0,
                    failed: 0,
                    missing: 0,
                    duplicate_rows_skipped: 0,
                }
                .format_line("modern_ecu_wave4_blind")
            );
            return;
        }
    };
    let p = kivi_core::corpus_test_support::require_corpus_file(
        &root,
        "02_CARS/TOYOTA_DAIHATSU/INNOVA_REBORN_FORTUNER_VRZ_1GD_2GD/Toyota_2GD_FTV_89663-F0284_BitBox_VR_ORI.bin",
    );
    if !p.is_file() {
        return;
    }
    let rom = std::fs::read(&p).expect("read Toyota_2GD");
    let t0 = Instant::now();
    let rep = discover_blind_v3(&rom, &BlindV3ScanOptions::default());
    let secs = t0.elapsed().as_secs_f64();
    assert!(!rep.tables.is_empty());
    assert_eq!(scan_dtc_tables(&rom, 6).len(), 3235);
    assert!(!rep.dtc_tables.is_empty());
    assert!(
        secs < 45.0,
        "Toyota_2GD Blind V3 must stay fast even in unoptimized debug tests (<45s), took {secs:.2}s"
    );
}
