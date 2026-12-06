use std::collections::BTreeMap;

use kivi_scanner::blind_v3::{
    blind_candidate_identity_key, discover_blind_v3, BlindCandidateReviewDecision,
    BlindCandidateReviewRecord, BlindV3ScanOptions,
};
use kivi_scanner::confidence_provenance::{sha256_hex, EvidenceOrigin};
use kivi_scanner::map_confirmation::MapConfirmationOutcome;
use kivi_scanner::oracle_audit::{
    apply_manual_review_decisions_for_audit, audit_pair_oracle, verify_blind_v3_invariants,
    OracleAuditDisposition, OracleMismatchCategory,
};

fn build_synthetic_rom_with_table(size: usize, addr: usize, rows: usize, cols: usize, flat: bool) -> Vec<u8> {
    let mut rom = vec![0xFFu8; size];
    rom[0x40..0x4A].copy_from_slice(b"32990-TEST");
    for r in 0..rows {
        for c in 0..cols {
            let v: u16 = if flat {
                4444
            } else {
                900 + (r as u16) * 95 + (c as u16) * 65
            };
            let off = addr + (r * cols + c) * 2;
            rom[off..off + 2].copy_from_slice(&v.to_le_bytes());
        }
    }
    rom
}

fn wrap_xdf(tables_xml: &str, base_offset: i64, subtract: i64) -> Vec<u8> {
    format!(
        r#"<XDFFORMAT version="1.70">
  <XDFHEADER>
    <deftitle>Synthetic Oracle XDF</deftitle>
    <BASEOFFSET offset="{base_offset}" subtract="{subtract}" />
  </XDFHEADER>
  {tables_xml}
</XDFFORMAT>"#
    )
    .into_bytes()
}

fn xdf_table_xml(uid: u32, title: &str, addr: usize, rows: usize, cols: usize, bits: u8, flags: &str, x_addr: Option<usize>) -> String {
    let x_emb = match x_addr {
        Some(xa) => format!(
            r#"<EMBEDDEDDATA mmedtypeflags="0x02" mmedaddress="0x{xa:X}" mmedelementsizebits="16" mmedcolcount="{cols}" mmedmajorstridebits="16" mmedminorstridebits="0" />"#
        ),
        None => String::new(),
    };
    format!(
        r#"<XDFTABLE uniqueid="0x{uid:X}">
    <title>{title}</title>
    <XDFAXIS id="x"><indexcount>{cols}</indexcount>{x_emb}</XDFAXIS>
    <XDFAXIS id="y"><indexcount>{rows}</indexcount></XDFAXIS>
    <XDFAXIS id="z">
      <EMBEDDEDDATA mmedtypeflags="{flags}" mmedaddress="0x{addr:X}" mmedelementsizebits="{bits}" mmedrowcount="{rows}" mmedcolcount="{cols}" mmedmajorstridebits="0" mmedminorstridebits="0" />
    </XDFAXIS>
  </XDFTABLE>"#
    )
}

#[test]
fn deterministic_10_category_oracle_taxonomy_covers_every_variant() {
    // Base ROM with:
    // - 0x1000..: real 8x8 smooth table (matched + parent for DuplicateAxis & GeometricallyCovered)
    // - 0x0FE0..: parent's 8x2 X-axis run
    // - 0x3000..: flat constant table
    let mut rom = build_synthetic_rom_with_table(0x8000, 0x1000, 12, 12, false);
    for i in 0..12u16 {
        let off = 0x0FE8 + (i as usize) * 2;
        rom[off..off + 2].copy_from_slice(&(1000 + i * 500).to_le_bytes());
    }
    for r in 0..12 {
        for c in 0..12 {
            let off = 0x3000 + (r * 12 + c) * 2;
            rom[off..off + 2].copy_from_slice(&4444u16.to_le_bytes());
        }
    }
    // High-roughness non-smooth small 2x2 byte cluster at 0x4200 that Blind V3 won't detect as a table
    rom[0x4200..0x4208].copy_from_slice(&[0x12, 0xF1, 0x03, 0xE8, 0x19, 0xD2, 0x07, 0xC4]);

    // 1. Exact match + FlatConstantExcluded + DuplicateAxis + GeometricallyCovered + ScannerFalseNegative + OracleInvalid + AddressTranslationMismatch
    let xml = wrap_xdf(
        &[
            xdf_table_xml(1, "Fuel Main", 0x1000, 12, 12, 16, "0x02", Some(0x0FE8)),
            xdf_table_xml(2, "Fuel Flat", 0x3000, 12, 12, 16, "0x02", None),
            xdf_table_xml(3, "Dup Entry", 0x1000, 12, 12, 16, "0x02", None),
            xdf_table_xml(4, "Dup Axis 1D", 0x0FE8, 1, 12, 16, "0x02", None),
            xdf_table_xml(5, "Covered Interior", 0x1040, 4, 4, 16, "0x02", None),
            xdf_table_xml(6, "OOB CPU Virtual", 0x8000_2000, 4, 4, 16, "0x02", None),
            xdf_table_xml(7, "OOB Invalid", 0x0002_0000, 4, 4, 16, "0x02", None),
            xdf_table_xml(8, "Tiny Missed 2x2", 0x4200, 2, 2, 16, "0x02", None),
        ]
        .join("\n"),
        0,
        0,
    );
    let rep = audit_pair_oracle("synth.bin", &rom, Some("synth.xdf"), Some(&xml), 16);
    assert!(rep.invariants.passed, "invariants failed: {:?}", rep.invariants);
    assert_eq!(rep.invariants.uncorroborated_confirmed_count, 0);
    assert_eq!(rep.matched_within_tolerance, 1);

    let by_name: BTreeMap<&str, Option<OracleMismatchCategory>> = rep
        .records
        .iter()
        .map(|r| (r.map_name.as_str(), r.mismatch_category))
        .collect();
    assert_eq!(by_name["Fuel Main"], None);
    assert_eq!(by_name["Fuel Flat"], Some(OracleMismatchCategory::FlatConstantExcluded));
    assert_eq!(by_name["Dup Entry"], Some(OracleMismatchCategory::DuplicateAxis));
    assert_eq!(by_name["Dup Axis 1D"], Some(OracleMismatchCategory::DuplicateAxis));
    assert_eq!(by_name["Covered Interior"], Some(OracleMismatchCategory::GeometricallyCovered));
    assert_eq!(by_name["OOB CPU Virtual"], Some(OracleMismatchCategory::AddressTranslationMismatch));
    assert_eq!(by_name["OOB Invalid"], Some(OracleMismatchCategory::OracleInvalid));
    assert_eq!(by_name["Tiny Missed 2x2"], Some(OracleMismatchCategory::ScannerFalseNegative));

    // 2. OracleUnavailable when no def supplied
    let unavail = audit_pair_oracle("synth.bin", &rom, None, None, 16);
    assert_eq!(
        unavail.records[0].mismatch_category,
        Some(OracleMismatchCategory::OracleUnavailable)
    );

    // 3. SoftwareVersionMismatch when ROM ID vs Def ID conflict
    let mut sw_rom = vec![0xFFu8; 0x8000];
    sw_rom[0x10..0x1C].copy_from_slice(b"89663-F0284\0");
    for r in 0..8 {
        for c in 0..8 {
            let v: u16 = ((r * 71 + c * 31) % 300) as u16;
            let o = 0x4500 + (r * 8 + c) * 2;
            sw_rom[o..o + 2].copy_from_slice(&v.to_le_bytes());
        }
    }
    let sw_xdf = wrap_xdf(
        &xdf_table_xml(10, "Mismatch SW Table", 0x4500, 8, 8, 16, "0x02", None),
        0,
        0,
    );
    let sw_rep = audit_pair_oracle(
        "Toyota_89663-F0284.bin",
        &sw_rom,
        Some("TOYOTA_89663-F0110_2GD.xdf"),
        Some(&sw_xdf),
        16,
    );
    assert_eq!(
        sw_rep.records[0].mismatch_category,
        Some(OracleMismatchCategory::SoftwareVersionMismatch)
    );

    // 4. SegmentMappingMismatch on sparse Intel HEX with >64 MiB omitted segment
    let sparse_hex = b":0200000480007A\n:10000000000102030405060708090A0B0C0D0E0F78\n:0200000490006A\n:10000000A0A1A2A3A4A5A6A7A8A9AAABACADAEAF78\n:00000001FF\n";
    let seg_xdf = wrap_xdf(
        &xdf_table_xml(11, "Omitted Segment Table", 0x8000_0000, 4, 4, 8, "0x00", None),
        0,
        0,
    );
    let seg_rep = audit_pair_oracle("sparse.hex", sparse_hex, Some("sparse.xdf"), Some(&seg_xdf), 16);
    assert_eq!(
        seg_rep.records[0].mismatch_category,
        Some(OracleMismatchCategory::SegmentMappingMismatch)
    );
}

#[test]
fn blind_v3_invariants_and_strict_manual_review_key_matching() {
    let rom = build_synthetic_rom_with_table(0x8000, 0x1000, 12, 12, false);
    let mut rep = discover_blind_v3(&rom, &BlindV3ScanOptions::default());
    let inv = verify_blind_v3_invariants(&rep);
    assert!(inv.passed, "invariants failed: {inv:?}");
    assert_eq!(inv.uncorroborated_confirmed_count, 0);

    let target = rep
        .tables
        .iter()
        .find(|e| e.table.address == 0x1000)
        .expect("found 0x1000 candidate")
        .table
        .clone();
    let rom_sha = sha256_hex(&rom);
    let key = blind_candidate_identity_key(
        target.address,
        target.rows,
        target.cols,
        target.cell_bits as u8,
        target.little_endian,
        target.is_signed,
        target.is_float,
        &rom_sha,
    );
    let reviews = vec![
        BlindCandidateReviewRecord {
            key: key.clone(),
            address: target.address,
            rows: target.rows,
            cols: target.cols,
            cell_bits: target.cell_bits as u8,
            little_endian: target.little_endian,
            is_signed: target.is_signed,
            is_float: target.is_float,
            rom_sha256: rom_sha.clone(),
            decision: BlindCandidateReviewDecision::Confirmed,
            origin: EvidenceOrigin::ManualReviewed,
            reviewed_at_ms: 123,
            note: Some("Operator confirmed".into()),
        },
        // Mismatched ROM SHA must never match!
        BlindCandidateReviewRecord {
            key: blind_candidate_identity_key(
                target.address,
                target.rows,
                target.cols,
                target.cell_bits as u8,
                target.little_endian,
                target.is_signed,
                target.is_float,
                &"a".repeat(64),
            ),
            address: target.address,
            rows: target.rows,
            cols: target.cols,
            cell_bits: target.cell_bits as u8,
            little_endian: target.little_endian,
            is_signed: target.is_signed,
            is_float: target.is_float,
            rom_sha256: "a".repeat(64),
            decision: BlindCandidateReviewDecision::Rejected,
            origin: EvidenceOrigin::ManualReviewed,
            reviewed_at_ms: 124,
            note: None,
        },
    ];
    let applied = apply_manual_review_decisions_for_audit(&mut rep, &rom_sha, &reviews);
    assert_eq!(applied, 1);
    let updated = rep.tables.iter().find(|e| e.table.address == 0x1000).unwrap();
    assert_eq!(
        updated.confirmation.as_ref().unwrap().outcome,
        MapConfirmationOutcome::ConfirmedMatch
    );
}

#[test]
#[ignore = "Requires external ECU_MASTER_DB corpus"]
fn modern_and_heldout_oracle_taxonomy_audit() {
    let root_buf = match kivi_core::corpus_test_support::resolve_ecu_master_db_strict() {
        kivi_core::corpus_test_support::CorpusResolution::Available(p) => p,
        kivi_core::corpus_test_support::CorpusResolution::NotConfigured => {
            println!(
                "{}",
                kivi_core::corpus_test_support::CorpusRunSummary {
                    state: kivi_core::corpus_test_support::CorpusTestState::NotRunExternalCorpus,
                    expected: 19,
                    discovered: 0,
                    valid: 0,
                    executed: 0,
                    skipped: 0,
                    failed: 0,
                    missing: 0,
                    duplicate_rows_skipped: 0,
                }
                .format_line("modern_ecu_wave2_oracle")
            );
            return;
        }
    };
    let root = root_buf.as_path();

    let targets: Vec<(&str, &str, Option<&str>)> = vec![
        // Modern ECU targets
        ("BMW_B58_MG1CS003", "02_CARS/BMW/S58_M3_M4_G80_G82_A2L_XDF/BMW_B58_3.0T_BOSCH_MG1CS003_10SW002828_iRom_original.bin", Some("02_CARS/BMW/S58_M3_M4_G80_G82_A2L_XDF/BMW_B58_MG1CS003_R0C9J772B.xdf")),
        ("BMW_S58_MG1CS024_00005C640A6405", "02_CARS/BMW/S58_M3_M4_G80_G82_A2L_XDF/00005C640A6405_original.bin", Some("02_CARS/BMW/S58_M3_M4_G80_G82_A2L_XDF/00005C640A6405.xdf")),
        ("BMW_S58_MG1CS024_00005C64144606", "02_CARS/BMW/S58_M3_M4_G80_G82_A2L_XDF/00005C64144606_original.bin", Some("02_CARS/BMW/S58_M3_M4_G80_G82_A2L_XDF/00005C64144606.xdf")),
        ("Hyundai_SIM2K250_CNNKKM_TAA", "02_CARS/HYUNDAI_KIA/SIM2K_250_260_HYUNDAI_KIA_N_PERFORMANCE/Original_CNNKKM_TAA.bin", Some("02_CARS/HYUNDAI_KIA/SIM2K_250_260_HYUNDAI_KIA_N_PERFORMANCE/CNNKKM___TAA.xdf")),
        ("Hyundai_SIM2K250_CNPNKM_FT5A", "02_CARS/HYUNDAI_KIA/SIM2K_250_260_HYUNDAI_KIA_N_PERFORMANCE/Original_CNPNKM_FT5A.bin", Some("02_CARS/HYUNDAI_KIA/SIM2K_250_260_HYUNDAI_KIA_N_PERFORMANCE/CNPNKM__FT5A.xdf")),
        ("Hyundai_SIM2K250_OSPNKM_T3A", "02_CARS/HYUNDAI_KIA/SIM2K_250_260_HYUNDAI_KIA_N_PERFORMANCE/Original_OSPNKM_T3A.bin", Some("02_CARS/HYUNDAI_KIA/SIM2K_250_260_HYUNDAI_KIA_N_PERFORMANCE/OSPNKM___T3A.xdf")),
        ("Hyundai_SIM2K250_Genesis_G70", "02_CARS/HYUNDAI_KIA/SIM2K_250_GENESIS/SIM2K-250_606X0A5000000_Original.bin", Some("02_CARS/HYUNDAI_KIA/SIM2K_250_GENESIS/HYUNDAI_SIM2K_250_TURBO_G70.xdf")),
        ("VAG_Simos18_8V0906259J_vs_SC8S50", "02_CARS/VAG_AUDI_VOLKSWAGEN/SIMOS_18_EA888_GEN3_GOLF_R_GTI_S3/SIMOS18_8V0906259J_SC800S5000000_Original.bin", Some("02_CARS/VAG_AUDI_VOLKSWAGEN/SIMOS_18_EA888_GEN3_GOLF_R_GTI_S3/SC8S50_8V0906259K__simos-definitions.xdf")),
        ("VAG_Simos18_8T2907115_vs_8V0906264L", "02_CARS/VAG_AUDI_VOLKSWAGEN/SIMOS_18_EA888_GEN3_GOLF_R_GTI_S3/Audi_A5_2.0TFSI_Simos18.1_8T2907115_0007_SC800H1400_Stock.bin", Some("02_CARS/VAG_AUDI_VOLKSWAGEN/SIMOS_18_EA888_GEN3_GOLF_R_GTI_S3/8v0906264L__simos-definitions.xdf")),
        ("VAG_Simos18_GolfGTI_NoOracle", "02_CARS/VAG_AUDI_VOLKSWAGEN/SIMOS_18_EA888_GEN3_GOLF_R_GTI_S3/VW_Golf_VII_GTI_2.0TFSI_Simos18.ori", None),
        ("Toyota_2GD_F0284_vs_F0110", "02_CARS/TOYOTA_DAIHATSU/INNOVA_REBORN_FORTUNER_VRZ_1GD_2GD/Toyota_2GD_FTV_89663-F0284_BitBox_VR_ORI.bin", Some("02_CARS/TOYOTA_DAIHATSU/INNOVA_REBORN_FORTUNER_VRZ_1GD_2GD/TOYOTA_89663-F0110_2GD.xdf")),
        ("Audi_MED17_1_62_8S0907404L", "02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_RS3_TTRS_MED17_2_5TFSI_DAZA/MED17_1_62_8S0907404L_0001_STOCK.bin", Some("02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_TTRS_RS3_MED17_1_62/404L_normal.xdf")),
        ("Audi_MG1CS002_HEX_A2L", "02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_VW_MG1CS002_TFSI/Audi_30TFSI_EA839_MG1CS002_8W0907559G_X531_E7F15b2h3.hex", Some("02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_VW_MG1CS002_TFSI/Audi_30TFSI_EA839_MG1CS002_17F15_1Flut_P1303.a2l")),
        ("Audi_MG1CS002_ORI_NoOracleMatch", "02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_VW_MG1CS002_TFSI/VAG_Audi_MG1CS002_TC298_10SW002412_10SW070448_Original.ori", Some("02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_VW_MG1CS002_TFSI/Audi_30TFSI_EA839_MG1CS002_17F15_1Flut_P1303.a2l")),
        // Held-out 14 subset with misses in benchmark
        ("HeldOut_Honda_CB150R_K94_T02", "01_MOTORCYCLES/HONDA/SPORT_CB150R_CBR150R/HONDA_CB150R_EXMOTION_K94_T02_96KB_ORI.bin", Some("01_MOTORCYCLES/HONDA/SPORT_CB150R_CBR150R/HONDA_38770-K94-T02_CBR150R_(Indonesia).xdf")),
        ("HeldOut_Honda_CBR150R_KPP_T03", "01_MOTORCYCLES/HONDA/CBR_SPORT/CBR150R/38770-KPP-T03.bin", Some("01_MOTORCYCLES/HONDA/SPORT_CB150R_CBR150R/HONDA_38770-KPP-T03_CBR150R_(2011-2015).xdf")),
        ("HeldOut_Suzuki_GSXR1000_41G00", "01_MOTORCYCLES/SUZUKI/GSXR_1000_K5_K6_DENSO_32920_41G00/32920-41G00.bin", Some("01_MOTORCYCLES/SUZUKI/GSX_R1000_DENSO_41G00/32920-41G00.xdf")),
        ("HeldOut_GM_P01_Silverado", "02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/2002_Chevrolet_Silverado_Truck_Manual_LM7_5.bin", Some("02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/OS12212156 - 2002 512kB PCM - v6 - no password.xdf")),
        ("HeldOut_VW_Digifant_G40", "02_CARS/VAG_AUDI_VOLKSWAGEN/VAG_DIGIFANT_G40_G60/G40_Mk2_StockEprom.BIN", Some("02_CARS/VAG_AUDI_VOLKSWAGEN/VAG_DIGIFANT_G40_G60/G40_Mk2_StockEprom.xdf")),
    ];

    eprintln!("\n=== WAVE 2 10-CATEGORY ORACLE TAXONOMY AUDIT ===");
    for (label, r_rel, d_rel_opt) in &targets {
        let rp = root.join(r_rel);
        assert!(rp.is_file(), "Missing ROM fixture {r_rel}");
        let rbytes = std::fs::read(&rp).expect("read ROM");
        let dbytes = d_rel_opt.map(|dr| {
            let dp = root.join(dr);
            assert!(dp.is_file(), "Missing def fixture {dr}");
            std::fs::read(&dp).expect("read def")
        });
        let rep = audit_pair_oracle(r_rel, &rbytes, *d_rel_opt, dbytes.as_deref(), 16);
        assert!(rep.invariants.passed, "{label}: invariant failure {:?}", rep.invariants);
        eprintln!(
            "{label:<36} | fam={} [{}] | grade={:<22} | disc={} ({}D2/{}D1) | gt_multi={} (1x1_excl={}) | hit<=16={} (<=2={}) | bank_delta={:?} | misses={:?}",
            rep.identity_family,
            rep.identity_status,
            rep.compatibility_grade.as_deref().unwrap_or("None"),
            rep.discovered_tables,
            rep.discovered_2d,
            rep.discovered_1d,
            rep.multi_cell_oracle_count,
            rep.scalar_1x1_excluded_count,
            rep.matched_within_tolerance,
            rep.matched_exact_2b,
            rep.inferred_bank_delta_bytes,
            rep.category_counts,
        );
        let fn_list: Vec<_> = rep
            .records
            .iter()
            .filter(|r| r.mismatch_category == Some(OracleMismatchCategory::ScannerFalseNegative))
            .collect();
        if !fn_list.is_empty() {
            let fn_tiny_1d = fn_list.iter().filter(|r| r.oracle_rows.min(r.oracle_cols) == 1 && r.oracle_rows.max(r.oracle_cols) < 6).count();
            let fn_1d_ge6 = fn_list.iter().filter(|r| r.oracle_rows.min(r.oracle_cols) == 1 && r.oracle_rows.max(r.oracle_cols) >= 6).count();
            let fn_2d = fn_list.iter().filter(|r| r.oracle_rows > 1 && r.oracle_cols > 1).count();
            eprintln!(
                "   -> FN breakdown (total={}): tiny_1D(<6pt)={} 1D(>=6pt)={} 2D={}",
                fn_list.len(), fn_tiny_1d, fn_1d_ge6, fn_2d
            );
        }
        // Log up to 3 sample misses from highest category for evidence
        for rec in rep.records.iter().filter(|r| matches!(r.disposition, OracleAuditDisposition::Mismatch(_))).take(3) {
            eprintln!(
                "   -> [{}] {:?} @0x{:X} ({}x{} {}{}) reason={} ev={}",
                rec.mismatch_category.unwrap().as_str(),
                rec.map_name,
                rec.oracle_address,
                rec.oracle_rows,
                rec.oracle_cols,
                if rec.oracle_is_float { "f" } else { "u/i" },
                rec.oracle_cell_bits,
                rec.classification_reason,
                rec.evidence,
            );
        }
    }
}
