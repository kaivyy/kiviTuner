use kivi_defs::xdf::crypto::{
    decrypt_legacy_rc4_xdf, decrypt_password_protected_xdf, encrypt_password_protected_xdf_for_test,
};
use kivi_defs::xdf::parse_xdf_full_with_password;

#[test]
fn roundtrips_md5_rc4_encrypted_xdf_container_with_exact_password() {
    let xml = b"<XDFFORMAT version=\"1.50\"><XDFHEADER></XDFHEADER></XDFFORMAT>";
    let blob = encrypt_password_protected_xdf_for_test(xml, "my-secret");
    assert!(decrypt_password_protected_xdf(&blob, "wrong").is_err());
    assert!(decrypt_legacy_rc4_xdf(&blob, "").is_err());

    let plain = decrypt_password_protected_xdf(&blob, "my-secret").unwrap();
    assert_eq!(plain, xml);
    assert_eq!(decrypt_legacy_rc4_xdf(&blob, "my-secret").unwrap(), xml);

    let defs = parse_xdf_full_with_password(&blob, Some("my-secret")).expect("parse decrypted xdf");
    assert_eq!(defs.header.file_version.as_deref(), None);
}
