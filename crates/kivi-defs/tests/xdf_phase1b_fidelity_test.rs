use kivi_core::types::{DType, Endian};
use kivi_defs::expr::{evaluate_scaling, extract_raw_matrix_from_bytes};
use kivi_defs::model::{AxisDef, AxisProvenance, AxisSource, Definitions, MapDef, Scaling};
use kivi_defs::xdf::{
    definitions_to_workspace_maps, hydrate_definitions_axes_from_rom, hydrate_maps_axes_from_rom,
    parse_xdf_full, parse_xdf_full_bytes,
};

#[test]
fn decodes_cp1252_and_utf_boms_without_replacement_chars() {
    // Windows-1252 bytes: 0xB0 = degree, 0xFC = u-umlaut, 0x80 = Euro
    let mut bytes = Vec::new();
    bytes.extend_from_slice(
        br#"<XDFFORMAT version="1.70"><XDFHEADER><BASEOFFSET offset="0" subtract="0"/></XDFHEADER><XDFTABLE uniqueid="0x1"><title>K"#,
    );
    bytes.push(0xFC); // ü
    bytes.extend_from_slice(br#"hlung </title><XDFAXIS id="x"><EMBEDDEDDATA mmedtypeflags="0x02" mmedaddress="0x10" mmedelementsizebits="16" mmedrowcount="1" mmedcolcount="2"/><indexcount>2</indexcount><units>"#);
    bytes.push(0xB0); // °
    bytes.extend_from_slice(br#"C</units><MATH equation="X"/></XDFAXIS><XDFAXIS id="z"><EMBEDDEDDATA mmedtypeflags="0x02" mmedaddress="0x20" mmedelementsizebits="8" mmedrowcount="1" mmedcolcount="2"/><units>"#);
    bytes.push(0x80); // €
    bytes.extend_from_slice(br#"</units><MATH equation="X"/></XDFAXIS></XDFTABLE></XDFFORMAT>"#);

    let defs = parse_xdf_full_bytes(&bytes).expect("parse cp1252 XDF bytes");
    assert_eq!(defs.maps.len(), 1);
    assert_eq!(defs.maps[0].name, "Kühlung");
    assert_eq!(defs.maps[0].x_axis.as_ref().unwrap().scaling.unit, "°C");
    assert_eq!(defs.maps[0].scaling.unit, "€");
    assert!(!defs.maps[0].x_axis.as_ref().unwrap().scaling.unit.contains('\u{FFFD}'));

    // UTF-8 BOM + UTF-16LE BOM decoding
    let xml_plain = r#"<XDFFORMAT version="1.70"><XDFTABLE uniqueid="0x2"><title>Temp °C</title><XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x10" mmedelementsizebits="8" mmedrowcount="1" mmedcolcount="2"/><MATH equation="X"/></XDFAXIS></XDFTABLE></XDFFORMAT>"#;
    let mut utf8_bom = vec![0xEF, 0xBB, 0xBF];
    utf8_bom.extend_from_slice(xml_plain.as_bytes());
    let defs_u8 = parse_xdf_full_bytes(&utf8_bom).expect("utf-8 bom");
    assert_eq!(defs_u8.maps[0].name, "Temp °C");

    let mut utf16le = vec![0xFF, 0xFE];
    for unit in xml_plain.encode_utf16() {
        utf16le.extend_from_slice(&unit.to_le_bytes());
    }
    let defs_u16 = parse_xdf_full_bytes(&utf16le).expect("utf-16le bom");
    assert_eq!(defs_u16.maps[0].name, "Temp °C");
}

#[test]
fn parses_embedinfo_underscore_type_and_explicit_provenance_states() {
    let xdf = r#"
    <XDFFORMAT version="1.70">
      <XDFFUNCTION uniqueid="0x50">
        <title>Fixed Function Axis</title>
        <XDFAXIS id="y">
          <indexcount>3</indexcount>
          <LABEL index="0" value="3000" />
          <LABEL index="1" value="1000" />
          <LABEL index="2" value="2000" />
        </XDFAXIS>
      </XDFFUNCTION>
      <XDFTABLE uniqueid="0x10">
        <title>Provenance Table</title>
        <XDFAXIS id="x">
          <embedinfo _type="1" />
          <EMBEDDEDDATA mmedtypeflags="0x02" mmedaddress="0x20" mmedelementsizebits="16" mmedrowcount="1" mmedcolcount="4" />
          <indexcount>4</indexcount>
          <decimalpl>1</decimalpl>
          <MATH equation="X * 0.5" />
        </XDFAXIS>
        <XDFAXIS id="y">
          <EMBEDDEDDATA />
          <indexcount>3</indexcount>
        </XDFAXIS>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedtypeflags="0x02" mmedaddress="0x80" mmedelementsizebits="16" mmedrowcount="3" mmedcolcount="4" />
          <MATH equation="X" />
        </XDFAXIS>
      </XDFTABLE>
      <XDFTABLE uniqueid="0x11">
        <title>Unbacked 0x0 and Linked Table</title>
        <XDFAXIS id="x">
          <EMBEDDEDDATA mmedtypeflags="0x02" mmedaddress="0x0" mmedelementsizebits="16" mmedcolcount="3" />
          <indexcount>3</indexcount>
        </XDFAXIS>
        <XDFAXIS id="y">
          <embedinfo type="2" linkobjid="0x50" />
          <indexcount>3</indexcount>
        </XDFAXIS>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedtypeflags="0x02" mmedaddress="0x100" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="3" />
        </XDFAXIS>
      </XDFTABLE>
      <XDFTABLE uniqueid="0x12">
        <title>Unresolved Link and 1pt Dummy Y</title>
        <XDFAXIS id="x">
          <embedinfo type="3" linkobjid="0xDEAD" />
          <indexcount>4</indexcount>
        </XDFAXIS>
        <XDFAXIS id="y">
          <EMBEDDEDDATA />
          <indexcount>1</indexcount>
        </XDFAXIS>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedtypeflags="0x02" mmedaddress="0x120" mmedelementsizebits="8" mmedrowcount="1" mmedcolcount="4" />
        </XDFAXIS>
      </XDFTABLE>
    </XDFFORMAT>
    "#;

    let mut defs = parse_xdf_full(xdf).expect("parse provenance fixture");
    let mut rom = vec![0xAAu8; 512];
    // Put non-zero data at 0x0 so any accidental byte-0 read is immediately detectable.
    rom[0..16].fill(0x55);
    // Repeated / plateau breakpoints at 0x20: [0, 100, 200, 200] -> scaled [0.0, 50.0, 100.0, 100.0]
    for (i, v) in [0u16, 100, 200, 200].iter().enumerate() {
        rom[0x20 + i * 2..0x22 + i * 2].copy_from_slice(&v.to_le_bytes());
    }
    hydrate_definitions_axes_from_rom(&mut defs, &rom);

    let m0 = &defs.maps[0];
    let x0 = m0.x_axis.as_ref().unwrap();
    assert_eq!(x0.source, AxisSource::InternalPure);
    assert_eq!(x0.provenance, AxisProvenance::RomBacked);
    assert_eq!(x0.raw_values, vec![0.0, 100.0, 200.0, 200.0]);
    assert_eq!(x0.values, vec![0.0, 50.0, 100.0, 100.0]);
    assert!(x0.strict_ascending_values().is_none());
    let y0 = m0.y_axis.as_ref().unwrap();
    assert_eq!(y0.provenance, AxisProvenance::Virtual);
    assert!(y0.values.is_empty());
    assert!(y0.state_reason.is_some());

    let m1 = &defs.maps[1];
    let x1 = m1.x_axis.as_ref().unwrap();
    assert_eq!(x1.provenance, AxisProvenance::Virtual);
    assert!(x1.values.is_empty(), "unbacked 0x0 must never read ROM byte 0");
    let y1 = m1.y_axis.as_ref().unwrap();
    assert_eq!(y1.provenance, AxisProvenance::Fixed);
    assert_eq!(y1.values, vec![3000.0, 1000.0, 2000.0]);
    assert_eq!(y1.labels, vec!["3000", "1000", "2000"]);

    let m2 = &defs.maps[2];
    let x2 = m2.x_axis.as_ref().unwrap();
    assert_eq!(x2.provenance, AxisProvenance::Missing);
    assert_eq!(x2.address, 0);
    assert!(x2.values.is_empty(), "unresolved link must not read ROM byte 0");
    assert!(x2.state_reason.as_deref().unwrap_or("").contains("unresolved"));
    let y2 = m2.y_axis.as_ref().unwrap();
    assert_eq!(y2.provenance, AxisProvenance::Missing);
}

#[test]
fn legacy_v111_fixed_labels_preserved_across_hydration_while_rom_axes_hydrate() {
    let legacy = "XDF\n1.110000\n\n%%HEADER%%\n\t001005 DefTitle=\"Legacy Test\"\n%%END%%\n\n%%TABLE%%\n\t040005 Title=\"Spark\"\n\t040050 SizeInBits=0x8\n\t040100 Address=0x100\n\t040150 Flags=0x2\n\t040300 Rows=0x3\n\t040305 Cols=0x4\n\t040310 XAddress=0x40\n\t040315 XSizeInBits=0x8\n\t040318 XFlags=0x2\n\t040360 YLabels=4000,2000,1000\n%%END%%\n";
    let mut defs = parse_xdf_full(legacy).expect("parse legacy v1.11");
    let mut rom = vec![0x77u8; 512];
    // Plant garbage at byte 0 to prove fixed YLabels ignore ROM[0].
    rom[0..8].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
    // Put non-monotonic U8 X-axis at 0x40:
    rom[0x40..0x44].copy_from_slice(&[10, 40, 25, 60]);

    hydrate_definitions_axes_from_rom(&mut defs, &rom);
    let m = &defs.maps[0];
    let x = m.x_axis.as_ref().unwrap();
    assert_eq!(x.source, AxisSource::InternalPure);
    assert_eq!(x.provenance, AxisProvenance::RomBacked);
    assert_eq!(x.raw_values, vec![10.0, 40.0, 25.0, 60.0]);
    assert_eq!(x.values, vec![10.0, 40.0, 25.0, 60.0]);

    let y = m.y_axis.as_ref().unwrap();
    assert_eq!(y.source, AxisSource::External);
    assert_eq!(y.provenance, AxisProvenance::Fixed);
    assert_eq!(y.values, vec![4000.0, 2000.0, 1000.0]);
    assert_eq!(y.labels, vec!["4000", "2000", "1000"]);
}

#[test]
fn preserves_all_non_ascending_axis_shapes_and_captures_conversion_and_bounds_failures() {
    let mut rom = vec![0u8; 256];
    // 1-point U16 LE at 0x10: [500]
    rom[0x10..0x12].copy_from_slice(&500u16.to_le_bytes());
    // Constant U16 LE at 0x20: [50, 50, 50]
    for i in 0..3 {
        rom[0x20 + i * 2..0x22 + i * 2].copy_from_slice(&50u16.to_le_bytes());
    }
    // Descending U16 LE at 0x30: [6000, 4000, 2000]
    for (i, v) in [6000u16, 4000, 2000].iter().enumerate() {
        rom[0x30 + i * 2..0x32 + i * 2].copy_from_slice(&v.to_le_bytes());
    }
    // Raw axis at 0x40: [0, 10, 20] with failing equation `100 / X` (div by 0 at idx 0)
    rom[0x40..0x43].copy_from_slice(&[0, 10, 20]);

    let mk = |addr: usize, len: usize, dt: DType, eq: &str, ov_len: Option<usize>| AxisDef {
        address: addr,
        length: ov_len.unwrap_or(len),
        dtype: dt,
        endian: Endian::Little,
        scaling: Scaling {
            equation: eq.to_string(),
            unit: "u".to_string(),
            decimals: 1,
        },
        source: AxisSource::InternalPure,
        provenance: AxisProvenance::RomBacked,
        ..Default::default()
    };

    let mut maps = vec![
        MapDef {
            id: "onept".into(),
            x_axis: Some(mk(0x10, 1, DType::U16, "X", None)),
            y_axis: Some(mk(0x20, 3, DType::U16, "X", None)),
            ..Default::default()
        },
        MapDef {
            id: "desc_and_fail".into(),
            x_axis: Some(mk(0x30, 3, DType::U16, "X", None)),
            y_axis: Some(mk(0x40, 3, DType::U8, "100 / X", None)),
            ..Default::default()
        },
        MapDef {
            id: "oob_and_oversize".into(),
            x_axis: Some(mk(0xFE, 4, DType::U16, "X", None)),
            y_axis: Some(mk(0x10, 1, DType::U8, "X", Some(10000))),
            ..Default::default()
        },
    ];
    hydrate_maps_axes_from_rom(&mut maps, &rom);

    assert_eq!(maps[0].x_axis.as_ref().unwrap().values, vec![500.0]);
    assert!(maps[0].x_axis.as_ref().unwrap().strict_ascending_values().is_none());
    assert_eq!(maps[0].y_axis.as_ref().unwrap().values, vec![50.0, 50.0, 50.0]);
    assert!(maps[0].y_axis.as_ref().unwrap().strict_ascending_values().is_none());

    assert_eq!(maps[1].x_axis.as_ref().unwrap().values, vec![6000.0, 4000.0, 2000.0]);
    assert!(maps[1].x_axis.as_ref().unwrap().strict_ascending_values().is_none());

    let conv_fail_y = maps[1].y_axis.as_ref().unwrap();
    assert_eq!(conv_fail_y.raw_values, vec![0.0, 10.0, 20.0]);
    assert!(
        conv_fail_y.values.is_empty(),
        "failed scaling must keep values empty rather than faking raw as eng"
    );
    assert!(conv_fail_y.conversion_error.is_some());
    assert!(conv_fail_y.state_reason.is_some());

    let oob_x = maps[2].x_axis.as_ref().unwrap();
    assert!(oob_x.raw_values.is_empty() && oob_x.values.is_empty());
    assert!(oob_x.state_reason.as_deref().unwrap_or("").contains("ROM bounds"));

    let oversize_y = maps[2].y_axis.as_ref().unwrap();
    assert_eq!(oversize_y.provenance, AxisProvenance::Unsupported);
    assert!(oversize_y.state_reason.is_some());
}

#[test]
fn strided_column_major_and_all_dtypes_decode_with_serde_roundtrip() {
    let mut rom = vec![0u8; 512];
    // 2x3 I16 BE column-major map at 0x40: cell (r, c) stored at (c * rows + r) * 2.
    let vals = [[-100i16, 200, -300], [400, -500, 600]];
    for (r, row) in vals.iter().enumerate() {
        for (c, &val) in row.iter().enumerate() {
            let off = 0x40 + (c * 2 + r) * 2;
            rom[off..off + 2].copy_from_slice(&val.to_be_bytes());
        }
    }
    // F32 LE row-major 1x2 at 0x80 with positive major/minor stride (minor_stride_bits=64 -> 8B step between cols).
    rom[0x80..0x84].copy_from_slice(&1.5f32.to_le_bytes());
    rom[0x88..0x8C].copy_from_slice(&(-2.25f32).to_le_bytes());

    let xdf = r#"
    <XDFFORMAT version="1.70">
      <XDFTABLE uniqueid="0xA1">
        <title>ColMajor I16 BE</title>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedtypeflags="0x05" mmedaddress="0x40" mmedelementsizebits="16" mmedrowcount="2" mmedcolcount="3" />
          <MATH equation="X * 0.5" />
        </XDFAXIS>
      </XDFTABLE>
      <XDFTABLE uniqueid="0xA2">
        <title>Strided F32 LE</title>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedtypeflags="0x10002" mmedaddress="0x80" mmedelementsizebits="32" mmedrowcount="1" mmedcolcount="2" mmedminorstridebits="64" />
          <MATH equation="X" />
        </XDFAXIS>
      </XDFTABLE>
    </XDFFORMAT>
    "#;
    let defs = parse_xdf_full(xdf).expect("parse layout fixture");
    let m0 = &defs.maps[0];
    assert!(m0.column_major);
    assert_eq!((m0.dtype, m0.endian), (DType::I16, Endian::Big));
    let raw0 = extract_raw_matrix_from_bytes(&rom, m0).unwrap();
    assert_eq!(raw0, vec![vec![-100.0, 200.0, -300.0], vec![400.0, -500.0, 600.0]]);
    assert!((evaluate_scaling(&m0.scaling.equation, raw0[0][0]).unwrap() - (-50.0)).abs() < 1e-9);

    let m1 = &defs.maps[1];
    assert_eq!((m1.dtype, m1.endian, m1.minor_stride_bits), (DType::F32, Endian::Little, 64));
    let raw1 = extract_raw_matrix_from_bytes(&rom, m1).unwrap();
    assert_eq!(raw1, vec![vec![1.5, -2.25]]);

    // JSON serde roundtrip + backward-compatible legacy deserialization omitting new fields
    let ax = AxisDef {
        address: 0x20,
        length: 2,
        dtype: DType::U8,
        endian: Endian::Little,
        values: vec![10.0, 20.0],
        raw_values: vec![20.0, 40.0],
        provenance: AxisProvenance::RomBacked,
        state_reason: None,
        conversion_error: Some("sample diag".into()),
        ..Default::default()
    };
    let json = serde_json::to_string(&ax).unwrap();
    let rt: AxisDef = serde_json::from_str(&json).unwrap();
    assert_eq!(rt, ax);

    let legacy_json = r#"{"address":32,"length":2,"dtype":"u8","endian":"little"}"#;
    let leg_ax: AxisDef = serde_json::from_str(legacy_json).unwrap();
    assert_eq!(leg_ax.effective_provenance(), AxisProvenance::Missing);
    assert!(!leg_ax.is_rom_editable());
    assert!(leg_ax.raw_values.is_empty());

    let ws = definitions_to_workspace_maps(&Definitions {
        maps: vec![m0.clone()],
        ..Default::default()
    });
    assert_eq!(ws.len(), 1);
}

#[test]
fn wave3_xdf_rejects_invalid_text_checksum_widths_and_bounds_legacy_v111_cells() {
    use kivi_defs::xdf::parse_xdf_full_bytes;

    let bad_datasize = r#"
    <XDFFORMAT version="1.70">
      <XDFCHECKSUM uniqueid="0x1">
        <title>BadSize</title>
        <REGION>
          <datastart>0x0</datastart>
          <dataend>0x0F</dataend>
          <storeaddress>0x0E</storeaddress>
          <datasize>12</datasize>
          <sumsize>16</sumsize>
        </REGION>
      </XDFCHECKSUM>
    </XDFFORMAT>
    "#;
    assert!(
        parse_xdf_full(bad_datasize).is_err(),
        "unsupported text <datasize> must error rather than falling back to 8-bit"
    );

    let legacy_huge = "XDF\n1.110000\n\n%%TABLE%%\n\t040005 Title=\"Huge\"\n\t040100 Address=0x100\n\t040300 Rows=5000\n\t040305 Cols=5000\n%%END%%\n";
    let parsed_legacy = parse_xdf_full(legacy_huge).expect("legacy table should clamp cleanly");
    assert_eq!(parsed_legacy.maps.len(), 1);
    assert!(
        parsed_legacy.maps[0].rows.saturating_mul(parsed_legacy.maps[0].cols)
            <= kivi_defs::xdf::MAX_TABLE_CELLS
    );

    // Odd trailing byte on UTF-16LE BOM must decode safely without panic
    let mut utf16_odd = vec![0xFFu8, 0xFE];
    for ch in "<XDFFORMAT/>".encode_utf16() {
        utf16_odd.extend_from_slice(&ch.to_le_bytes());
    }
    utf16_odd.push(0x41);
    let defs_odd = parse_xdf_full_bytes(&utf16_odd).expect("UTF-16 with trailing odd byte");
    assert!(defs_odd.maps.is_empty());
}
