use kivi_defs::xdf::{parse_xdf_full_bytes, XdfError};
use std::path::Path;

#[test]
fn detects_aes_encrypted_tpxdf_container_header() {
    let sample = b"TPXDFv6ENC\x00\x01\x02\x03ENCRYPTED_BODY";
    let err = parse_xdf_full_bytes(sample).expect_err("must reject encrypted XDF");
    match err {
        XdfError::Encrypted(msg) => {
            assert!(msg.to_ascii_lowercase().contains("encrypted"));
            assert!(!msg.contains("TunerPro"));
        }
        other => panic!("expected Encrypted error, got {other:?}"),
    }
}

#[test]
fn parses_apache2_bmw_s58_mgflasher_xdf_if_present() {
    let Some(mgf_root) = std::env::var_os("MGF_XDF_DIR").filter(|v| !v.is_empty()) else {
        return;
    };
    let mgf_base = Path::new(&mgf_root);
    let xdf_path = mgf_base
        .join("XDFs/S58/v7.3.3/MetricUnits/F4C9G595B_5c64-010_100_005_v7.3.3.MetricUnits.xdf");
    if !xdf_path.exists() {
        return;
    }
    let raw = std::fs::read(&xdf_path).expect("read Apache-2.0 XDF bytes");
    let defs = parse_xdf_full_bytes(&raw).expect("parse real S58 XDF");
    assert!(
        defs.maps.len() > 20,
        "expected dozens of BMW S58 calibration tables, got {}",
        defs.maps.len()
    );

    let b48_path = mgf_base
        .join("XDFs/B48 B58 Gen 1/Deprecated/v7.2.2/R1C9J8I2B_3076-080_029_002_v7.2.2.xdf");
    if b48_path.exists() {
        let raw_b48 = std::fs::read(&b48_path).expect("read B48/B58 XDF");
        let b48_defs = parse_xdf_full_bytes(&raw_b48).expect("parse B48/B58 XDF");
        assert!(b48_defs.maps.len() > 20);
    }
}
