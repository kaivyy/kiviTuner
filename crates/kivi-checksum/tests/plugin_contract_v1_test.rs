use kivi_checksum::custom_plugin::{
    describe_checksum_plugin_contract_v1, parse_custom_checksum_plugin,
    sample_custom_checksum_plugin_json, KIVI_CHECKSUM_PLUGIN_SCHEMA_V1,
};

#[test]
fn validates_schema_version_and_contract_capabilities() {
    let sample = parse_custom_checksum_plugin(&sample_custom_checksum_plugin_json())
        .expect("parse sample plugin");
    assert_eq!(sample.schema_version, KIVI_CHECKSUM_PLUGIN_SCHEMA_V1);

    let bad_schema = r#"{
        "schema_version": "v99",
        "id": "p1",
        "name": "Bad Version",
        "family": "Test",
        "blocks": [{
            "name": "Sum8",
            "start": 0,
            "end_inclusive": 15,
            "store_offset": 15,
            "width_bits": 8,
            "endianness": "Big",
            "algorithm": "Sum"
        }]
    }"#;
    let err = parse_custom_checksum_plugin(bad_schema).expect_err("must reject v99 schema_version");
    assert!(err.contains("schema_version"), "unexpected error: {err}");

    let contract = describe_checksum_plugin_contract_v1();
    assert_eq!(contract.schema_version, KIVI_CHECKSUM_PLUGIN_SCHEMA_V1);
    assert!(contract.supported_widths.contains(&32));
    assert!(contract.max_blocks >= 64);
}
