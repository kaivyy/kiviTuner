use kivi_core::corpus_test_support::{
    require_corpus_file, resolve_ecu_master_db_or_local, CorpusResolution,
};
use kivi_formats::bmw_spdaten::parse_hex_or_srec;
use kivi_formats::container::SgoContainer;
use kivi_formats::honda_rwd::{parse_honda_rwd_summary, HondaRwdPayloadStatus};

fn corpus_file(rel: &str) -> Option<Vec<u8>> {
    match resolve_ecu_master_db_or_local() {
        CorpusResolution::Available(base) => {
            let p = require_corpus_file(&base, rel);
            Some(
                std::fs::read(&p)
                    .unwrap_or_else(|e| panic!("failed reading corpus fixture {}: {e}", p.display())),
            )
        }
        CorpusResolution::NotConfigured => None,
    }
}

#[test]
fn bmw_0pa_spdaten_parses_record_type_0x10_cleanly() {
    if let Some(raw) = corpus_file(
        "02_CARS/BMW/BMW_MSV80_N52_N53/BMW_MSV80_RSADelete_0049QK0MI20S.0pa",
    ) {
        let text = String::from_utf8_lossy(&raw);
        let doc = parse_hex_or_srec(&text).expect("BMW .0pa must parse including record type 0x10");
        assert_eq!(doc.format, "bmw_spdaten_ihex");
        assert!(!doc.segments.is_empty());
        let total_bytes: usize = doc.segments.iter().map(|s| s.data.len()).sum();
        assert!(total_bytes > 1_000_000, "expected >1 MiB payload, got {total_bytes}");
    }
}

#[test]
fn real_vag_odis_sgo_containers_extract_metadata_and_bcb_blocks() {
    if let Some(sgo1) = corpus_file(
        "02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_A3_MED17_5/06J906026AF_4060.sgo",
    ) {
        let c = SgoContainer::parse_sgo(&sgo1).expect("06J906026AF_4060.sgo must parse");
        assert!(c.part_number.contains("06J906026AF"), "got {:?}", c.part_number);
        assert_eq!(c.sw_version, "4060");
        assert!(!c.part_number.contains('\u{FFFD}') && !c.part_number.contains('ÿ'));
        assert_eq!(c.blocks.len(), 4);
        assert_eq!(c.blocks[0].block_address, 0x8000_4000);
        assert_eq!(c.blocks[0].data.len(), c.blocks[0].expected_decompressed_len as usize);
        assert_eq!(c.blocks[0].data.len(), 48_896);
    }

    if let Some(sgo2) = corpus_file(
        "02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_A3_MED17_5/07K906055M_9971.sgo",
    ) {
        let c = SgoContainer::parse_sgo(&sgo2).expect("07K906055M_9971.sgo must parse");
        assert!(c.part_number.contains("07K906055M"), "got {:?}", c.part_number);
        assert_eq!(c.sw_version, "9971");
        assert_eq!(c.blocks.len(), 5);
    }
}

#[test]
fn honda_rwd_tlv_extracts_part_numbers_and_reports_honest_encrypted_status() {
    for rel in [
        "02_CARS/HONDA_ACURA/CIVIC_1_5L_TURBO_L15B/HONDA_CRV_CIVIC_TURBO_2017-2022_1.5L_L15B7_KEIHIN_37805-5LA-C940-M1.rwd",
        "02_CARS/HONDA_ACURA/ACURA_TSX_TL_RSX_MDX_RDX/OFFICIAL_CALIBRATION_PACKAGES/28101-5J4-3050.rwd",
    ] {
        if let Some(raw) = corpus_file(rel) {
            let summary = parse_honda_rwd_summary(&raw).expect(".rwd header should parse");
            assert!(!summary.part_numbers.is_empty());
            match summary.payload_status {
                HondaRwdPayloadStatus::EncryptedUnsupported { payload_len, .. } => {
                    assert!(payload_len > 100_000);
                }
            }
        }
    }
}
