use kivi_core::corpus_test_support::{
    require_corpus_file, resolve_ecu_master_db_or_local, CorpusResolution,
};
use kivi_core::hex_ingest::{
    ingest_firmware, ingest_firmware_sparse, FirmwareFormat, HexIngestError,
};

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

fn hex_rec(rec: &[u8]) -> String {
    let sum: u8 = rec.iter().fold(0u8, |a, &b| a.wrapping_add(b));
    let cks = (!sum).wrapping_add(1);
    let mut s = String::from(":");
    for &b in rec {
        s.push_str(&format!("{b:02X}"));
    }
    s.push_str(&format!("{cks:02X}\n"));
    s
}

#[test]
fn synthetic_sparse_gt_64mib_hex_and_0pa_comments_with_type10() {
    let mut txt = String::from("; Comment header\n$$ spdaten: v1\n");
    // Tiny segment at 0x0001_0000
    txt.push_str(&hex_rec(&[0x02, 0x00, 0x00, 0x04, 0x00, 0x01]));
    txt.push_str(&hex_rec(&[0x04, 0x00, 0x00, 0x00, 0xAA, 0xBB, 0xCC, 0xDD]));
    // Distant primary segment at 0x0800_0000 (> 128 MiB away), ending with a 0x10 commit record
    txt.push_str(&hex_rec(&[0x02, 0x00, 0x00, 0x04, 0x08, 0x00]));
    txt.push_str(&hex_rec(&[
        0x08, 0x00, 0x00, 0x00, 1, 2, 3, 4, 5, 6, 7, 8,
    ]));
    txt.push_str(&hex_rec(&[0x04, 0x00, 0x08, 0x10, 0xDE, 0xAD, 0xBE, 0xEF]));
    txt.push_str(":00000001FF\n");

    // Strict contiguous flatten rejects > 64 MiB span honestly
    let strict_err = ingest_firmware(txt.as_bytes(), 0xFF).unwrap_err();
    assert!(matches!(strict_err, HexIngestError::AddressRangeTooLarge { .. }));

    // Sparse-aware ingest selects primary cluster cleanly with explicit warning
    let sparse = ingest_firmware_sparse(txt.as_bytes(), 0xFF).unwrap();
    assert_eq!(sparse.format, FirmwareFormat::IntelHex);
    assert_eq!(sparse.segments.len(), 2);
    assert_eq!(sparse.segments[0].start_address, 0x0001_0000);
    assert_eq!(sparse.segments[1].start_address, 0x0800_0000);
    assert_eq!(sparse.segments[1].data.len(), 12);
    assert_eq!(sparse.base_address, Some(0x0800_0000));
    assert_eq!(sparse.bytes, vec![1, 2, 3, 4, 5, 6, 7, 8, 0xDE, 0xAD, 0xBE, 0xEF]);
    assert!(sparse.sparse_truncated_flat);
    assert_eq!(sparse.omitted_segments, vec![(0x0001_0000, 4)]);
    assert!(!sparse.warnings.is_empty());
}

#[test]
fn real_mg1cs002_sparse_hex_and_msv80_0pa_ingest_cleanly() {
    if let Some(hex_raw) = corpus_file(
        "02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_VW_MG1CS002_TFSI/Audi_30TFSI_EA839_MG1CS002_8W0907559G_X531_E7F15b2h3.hex",
    ) {
        let sparse = ingest_firmware_sparse(&hex_raw, 0xFF)
            .expect("sparse MG1CS002 HEX should ingest cleanly");
        assert_eq!(sparse.format, FirmwareFormat::IntelHex);
        assert_eq!(sparse.segments.len(), 2);
        assert_eq!(sparse.segments[0].start_address, 0x0060_C000);
        assert_eq!(sparse.segments[0].data.len(), 147_456);
        assert_eq!(sparse.segments[1].start_address, 0x08FC_0000);
        assert_eq!(sparse.segments[1].data.len(), 8_126_464);
        assert_eq!(sparse.base_address, Some(0x08FC_0000));
        assert_eq!(sparse.bytes.len(), 8_126_464);
        assert!(sparse.sparse_truncated_flat);
        assert_eq!(sparse.omitted_segments, vec![(0x0060_C000, 147_456)]);
        assert!(!sparse.warnings.is_empty());
    }

    if let Some(p0a) = corpus_file(
        "02_CARS/BMW/BMW_MSV80_N52_N53/BMW_MSV80_RSADelete_0049QK0MI20S.0pa",
    ) {
        let res = ingest_firmware_sparse(&p0a, 0xFF)
            .expect("BMW .0pa with ';' header and record type 0x10 should ingest");
        assert_eq!(res.format, FirmwareFormat::IntelHex);
        assert!(res.record_count > 50_000);
        assert!(!res.bytes.is_empty());
    }
}
