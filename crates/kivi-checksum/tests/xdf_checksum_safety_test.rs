use kivi_checksum::xdf_checksum::{
    compute_xdf_checksum, parse_xdf_checksums, repair_xdf_checksums, verify_xdf_checksum,
    XdfChecksumSpec,
};

#[test]
fn parses_datasizebits_storesizebits_and_multi_region_inside_one_xdfchecksum() {
    let xml = r#"
<XDFFORMAT version="1.80">
  <XDFHEADER>
    <BASEOFFSET>0x100</BASEOFFSET>
  </XDFHEADER>
  <XDFCHECKSUM uniqueid="0xD10">
    <title>Dual Region 64-bit Checksum</title>
    <REGION>
      <datastart>0x100</datastart>
      <dataend>0x11F</dataend>
      <storeaddress>0x118</storeaddress>
      <datasizebits>32</datasizebits>
      <storesizebits>64</storesizebits>
      <flags>0x02</flags>
      <calculationmethod>SUM1.0</calculationmethod>
    </REGION>
    <REGION datastart="0x120" dataend="0x13F" storeaddress="0x13E" datasizebits="16" storesizebits="16" flags="0x00" calculationmethod="TWOSCOMP1.0" />
  </XDFCHECKSUM>
</XDFFORMAT>
"#;
    // With text <BASEOFFSET>0x100</BASEOFFSET> (subtract = false), 0x100 shifts to 0x200!
    // Wait: test negative/subtract too separately. Here let's check both regions survive and bit sizes match.
    let specs = parse_xdf_checksums(xml).expect("parse dual-region xdfchecksum");
    assert_eq!(specs.len(), 2, "must preserve BOTH <REGION> entries instead of overwriting first");

    assert_eq!(specs[0].data_bits, 32);
    assert_eq!(specs[0].sum_bits, 64);
    assert_eq!(specs[0].start_address, 0x200);
    assert_eq!(specs[0].end_address, 0x21F);
    assert_eq!(specs[0].store_address, 0x218);
    assert!(specs[0].little_endian);

    assert_eq!(specs[1].data_bits, 16);
    assert_eq!(specs[1].sum_bits, 16);
    assert_eq!(specs[1].start_address, 0x220);
    assert_eq!(specs[1].end_address, 0x23F);
    assert_eq!(specs[1].store_address, 0x23E);
    assert!(!specs[1].little_endian);
}

#[test]
fn verifies_and_repairs_64bit_xdf_checksum_le_and_be() {
    for little_endian in [true, false] {
        let mut rom = vec![0u8; 64];
        for (i, b) in rom.iter_mut().enumerate().take(48) {
            *b = (i as u8).wrapping_mul(17).wrapping_add(5);
        }
        let spec = XdfChecksumSpec {
            id: "u64_test".to_string(),
            name: "64-bit Sum".to_string(),
            start_address: 0,
            end_address: 63,
            store_address: 56,
            data_bits: 64,
            sum_bits: 64,
            little_endian,
            calculation_method: "SUM1.0".to_string(),
            plugin_module_id: None,
            filename: None,
        };
        let (repaired, results) =
            repair_xdf_checksums(&rom, std::slice::from_ref(&spec)).expect("64-bit repair");
        assert!(results[0].ok, "64-bit checksum must verify after repair");
        assert_eq!(results[0].width_bits, 64);
        assert!(verify_xdf_checksum(&repaired, &spec).unwrap().ok);

        // Mutating high-word byte inside first u64 word must invalidate 64-bit checksum!
        let mut corrupted = repaired.clone();
        corrupted[7] ^= 0x80;
        assert!(!verify_xdf_checksum(&corrupted, &spec).unwrap().ok);
    }
}

#[test]
fn exact_byte_skip_does_not_skip_valid_bytes_when_data_wider_than_store_and_keeps_unaligned_tail() {
    // 32-bit BE data words across 0x00..=0x11 (18 bytes -> 2 unaligned tail bytes!).
    // 16-bit BE store lives at 0x08..0x0A (low-word bytes 0x0A..0x0C carry valid bits 0..15!).
    let mut rom = vec![0u8; 32];
    for (i, b) in rom.iter_mut().enumerate() {
        *b = (i as u8) + 1;
    }
    let spec = XdfChecksumSpec {
        id: "exact_skip".to_string(),
        name: "Exact Byte Skip 32->16".to_string(),
        start_address: 0x00,
        end_address: 0x11,
        store_address: 0x08,
        data_bits: 32,
        sum_bits: 16,
        little_endian: false,
        calculation_method: "Sum".to_string(),
        plugin_module_id: None,
        filename: None,
    };
    let baseline = compute_xdf_checksum(&rom, &spec).expect("compute exact byte skip");

    // Byte 0x0B is bits 0..7 of BE 32-bit word at 0x08..0x0C (previously skipped as whole word!).
    let mut rom_adjacent_mut = rom.clone();
    rom_adjacent_mut[0x0B] ^= 0x55;
    assert_ne!(
        baseline,
        compute_xdf_checksum(&rom_adjacent_mut, &spec).unwrap(),
        "valid data bytes immediately following a smaller checksum store must affect checksum"
    );

    // Mutate unaligned BE tail byte at 0x11 (end = 0x11 leaves 2-byte partial word at 0x10..=0x11)!
    let mut rom_tail_mut = rom.clone();
    rom_tail_mut[0x11] ^= 0x33;
    let after_tail = compute_xdf_checksum(&rom_tail_mut, &spec).expect("compute tail");
    assert_ne!(
        baseline, after_tail,
        "unaligned trailing bytes inside inclusive range must affect checksum"
    );
}

#[test]
fn rejects_unsupported_external_plugin_instead_of_evaluating_sum() {
    let rom = vec![0x11u8; 64];
    let external_spec = XdfChecksumSpec {
        id: "ext_plug".to_string(),
        name: "External Plugin".to_string(),
        start_address: 0,
        end_address: 63,
        store_address: 60,
        data_bits: 8,
        sum_bits: 32,
        little_endian: true,
        calculation_method: "Sum".to_string(),
        plugin_module_id: Some("{AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE}".to_string()),
        filename: Some("BoschME7ChecksumPlugin.dll".to_string()),
    };
    let err = compute_xdf_checksum(&rom, &external_spec)
        .expect_err("external plugin GUID/DLL must not silently fall back to Sum");
    assert!(
        err.to_ascii_lowercase().contains("plugin"),
        "expected plugin error, got: {err}"
    );
}

#[test]
fn rejects_baseoffset_underflow_instead_of_clamping_to_zero() {
    let xml = r#"
<XDFFORMAT version="1.80">
  <XDFHEADER>
    <BASEOFFSET offset="0x1000" subtract="1" />
  </XDFHEADER>
  <XDFCHECKSUM uniqueid="0x1">
    <title>Underflowing Checksum</title>
    <REGION>
      <datastart>0x0100</datastart>
      <dataend>0x1200</dataend>
      <storeaddress>0x0080</storeaddress>
      <datasizebits>8</datasizebits>
      <storesizebits>16</storesizebits>
      <calculationmethod>Sum</calculationmethod>
    </REGION>
  </XDFCHECKSUM>
</XDFFORMAT>
"#;
    let err = parse_xdf_checksums(xml)
        .expect_err("BASEOFFSET subtract underflow must return an explicit error instead of clamping to 0");
    assert!(
        err.to_ascii_lowercase().contains("underflow") || err.to_ascii_lowercase().contains("baseoffset"),
        "expected underflow diagnostic, got: {err}"
    );
}
