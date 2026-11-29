use kivi_checksum::primitives::{
    append_bin_eof_crc32, compute_crc32, repair_bin_eof_crc32, verify_bin_eof_crc32,
};

#[test]
fn bin_eof_crc32_append_verify_and_repair_work_in_le_and_be() {
    let payload = b"KIVI_ROM_PAYLOAD_2026".to_vec();
    let expected_crc = compute_crc32(&payload);

    let with_le = append_bin_eof_crc32(&payload, true);
    assert_eq!(with_le.len(), payload.len() + 4);
    let rep_le = verify_bin_eof_crc32(&with_le, true).expect("verify LE");
    assert!(rep_le.valid);
    assert_eq!(rep_le.stored_crc32, expected_crc);
    assert_eq!(rep_le.computed_crc32, expected_crc);
    assert_eq!(rep_le.payload_len, payload.len());

    let with_be = append_bin_eof_crc32(&payload, false);
    let rep_be = verify_bin_eof_crc32(&with_be, false).expect("verify BE");
    assert!(rep_be.valid);
    assert_eq!(rep_be.stored_crc32, expected_crc);

    let mut corrupt = with_le.clone();
    corrupt[0] ^= 0xFF;
    let bad = verify_bin_eof_crc32(&corrupt, true).expect("verify corrupt");
    assert!(!bad.valid);

    let repaired = repair_bin_eof_crc32(&corrupt, true).expect("repair");
    let fixed = verify_bin_eof_crc32(&repaired, true).expect("re-verify");
    assert!(fixed.valid);

    assert!(verify_bin_eof_crc32(&[1, 2, 3, 4], true).is_err());
}
