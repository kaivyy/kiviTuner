use kivi_formats::ols_project::{
    export_ols_project, parse_ols, OlsHeader, OlsMetadata, OlsProject, OlsVersionImage,
};

#[test]
fn roundtrips_minimal_ols_project_with_version_and_metadata() {
    let rom = vec![0xA5u8; 512];
    let proj = OlsProject {
        header: OlsHeader {
            magic: 0x0B,
            format_version: 200,
            declared_size: 0,
        },
        metadata: OlsMetadata {
            make: "Honda".into(),
            model: "CBR1000RR".into(),
            ecu_name: "Keihin".into(),
            hw_number: "38770-MFL".into(),
            sw_number: "KIVI-001".into(),
            notes: "Clean export test".into(),
            ..Default::default()
        },
        versions: vec![OlsVersionImage {
            index: 0,
            name: "Version 0".into(),
            segments: vec![],
            base_address: 0x0800_0000,
            rom_data: rom.clone(),
        }],
        maps: vec![],
        warnings: vec![],
    };

    let encoded = export_ols_project(&proj).expect("export ols");
    let decoded = parse_ols(&encoded).expect("re-parse exported ols");
    assert_eq!(decoded.metadata.make, "Honda");
    assert_eq!(decoded.metadata.model, "CBR1000RR");
    assert_eq!(decoded.metadata.ecu_name, "Keihin");
    assert_eq!(decoded.metadata.hw_number, "38770-MFL");
    assert_eq!(decoded.versions.len(), 1);
    assert_eq!(decoded.versions[0].base_address, 0x0800_0000);
    assert_eq!(decoded.versions[0].rom_data, rom);
}
