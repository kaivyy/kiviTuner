use kivi_core::types::{DType, Endian};
use kivi_defs::model::{AxisDef, AxisProvenance, AxisSource, Definitions, MapDef, Scaling};
use kivi_defs::xdf::{hydrate_definitions_axes_from_rom, hydrate_maps_axes_from_rom, parse_xdf_full};
use kivi_defs::xdf_export::export_xdf_definitions;

fn sentinel_rom(len: usize) -> Vec<u8> {
    let mut rom = vec![0x55u8; len];
    // Sentinel bytes at offset 0x00..0x08 to expose any illegal offset-0 ROM read.
    rom[0x00..0x08].copy_from_slice(&[0xDE, 0xAD, 0xBE, 0xEF, 0x11, 0x22, 0x33, 0x44]);
    // Valid X breakpoints at 0x40: [100, 200, 300, 400] (U16 LE) -> X*2 => [200, 400, 600, 800]
    for (i, v) in [100u16, 200, 300, 400].into_iter().enumerate() {
        rom[0x40 + i * 2..0x40 + i * 2 + 2].copy_from_slice(&v.to_le_bytes());
    }
    // Valid Y breakpoints at 0x50: [10, 20, 30] (U8) -> X*10 => [100, 200, 300]
    rom[0x50..0x53].copy_from_slice(&[10, 20, 30]);
    // Z data at 0x60 (3x4 U8)
    for (i, b) in (1u8..=12).enumerate() {
        rom[0x60 + i] = b;
    }
    rom
}

fn roundtrip_defs(maps: Vec<MapDef>, rom: &[u8]) -> (String, Definitions) {
    let xml = export_xdf_definitions(
        &Definitions {
            maps,
            ..Default::default()
        },
        "Phase 1C.1 Provenance Roundtrip",
    );
    let mut parsed = parse_xdf_full(&xml).expect("exported XDF should parse cleanly");
    hydrate_definitions_axes_from_rom(&mut parsed, rom);
    (xml, parsed)
}

fn make_inferred_axis(addr: usize, len: usize, unit: &str, vals: Vec<f64>) -> AxisDef {
    let labels = vals.iter().map(|v| format!("{v:.0}")).collect();
    AxisDef {
        address: addr,
        length: len,
        dtype: if len == 4 { DType::U16 } else { DType::U8 },
        endian: Endian::Little,
        scaling: Scaling {
            equation: "X".into(),
            unit: unit.into(),
            decimals: 0,
        },
        values: vals.clone(),
        raw_values: vals,
        labels,
        source: AxisSource::External,
        provenance: AxisProvenance::Inferred,
        state_reason: Some("Heuristically inferred axis from blind scan".into()),
        ..Default::default()
    }
}

fn make_rom_backed_x() -> AxisDef {
    AxisDef {
        address: 0x40,
        length: 4,
        dtype: DType::U16,
        endian: Endian::Little,
        scaling: Scaling {
            equation: "X * 2".into(),
            unit: "RPM".into(),
            decimals: 0,
        },
        source: AxisSource::InternalPure,
        provenance: AxisProvenance::RomBacked,
        ..Default::default()
    }
}

fn make_rom_backed_y() -> AxisDef {
    AxisDef {
        address: 0x50,
        length: 3,
        dtype: DType::U8,
        endian: Endian::Little,
        scaling: Scaling {
            equation: "X * 10".into(),
            unit: "kPa".into(),
            decimals: 0,
        },
        source: AxisSource::InternalPure,
        provenance: AxisProvenance::RomBacked,
        ..Default::default()
    }
}

fn base_map(id: &str, x_axis: Option<AxisDef>, y_axis: Option<AxisDef>) -> MapDef {
    MapDef {
        id: id.into(),
        name: format!("Map {id}"),
        category: "Calibration".into(),
        address: 0x60,
        rows: 3,
        cols: 4,
        dtype: DType::U8,
        endian: Endian::Little,
        scaling: Scaling::raw(DType::U8),
        x_axis,
        y_axis,
        ..Default::default()
    }
}

#[test]
fn roundtrip_preserves_inferred_axes_independently_and_together_without_upgrading_to_rom_backed() {
    let rom = sentinel_rom(256);

    // 1. Nonzero Inferred X axis paired with valid RomBacked Y axis.
    let m1 = base_map(
        "inf_x",
        Some(make_inferred_axis(0x1100, 4, "RPM_INF", vec![1100.0, 2200.0, 3300.0, 4400.0])),
        Some(make_rom_backed_y()),
    );
    // 2. Nonzero Inferred Y axis paired with valid RomBacked X axis.
    let m2 = base_map(
        "inf_y",
        Some(make_rom_backed_x()),
        Some(make_inferred_axis(0x1200, 3, "LOAD_INF", vec![15.0, 45.0, 90.0])),
    );
    // 3. Both axes Inferred with nonzero addresses.
    let m3 = base_map(
        "inf_both",
        Some(make_inferred_axis(0x1300, 4, "RPM_B", vec![800.0, 1600.0, 3200.0, 6400.0])),
        Some(make_inferred_axis(0x1400, 3, "TP_B", vec![10.0, 50.0, 100.0])),
    );

    let (xml, parsed) = roundtrip_defs(vec![m1, m2, m3], &rom);
    assert!(xml.contains("<KIVIMETA provenance=\"inferred\" />"));
    assert!(xml.contains("mmedaddress=\"0x1100\""));
    assert!(xml.contains("mmedaddress=\"0x1200\""));
    assert!(xml.contains("mmedaddress=\"0x1300\""));
    assert!(xml.contains("mmedaddress=\"0x1400\""));
    assert!(xml.contains("<KIVIMETA provenance=\"rom_backed\" />"));
    assert_eq!(parsed.maps.len(), 3);

    // Case 1 checks
    let rx1 = parsed.maps[0].x_axis.as_ref().unwrap();
    let ry1 = parsed.maps[0].y_axis.as_ref().unwrap();
    assert_eq!(rx1.provenance, AxisProvenance::Inferred);
    assert_eq!(rx1.effective_provenance(), AxisProvenance::Inferred);
    assert_eq!(rx1.address, 0x1100);
    assert_eq!(rx1.values, vec![1100.0, 2200.0, 3300.0, 4400.0]);
    assert_eq!(rx1.labels, vec!["1100", "2200", "3300", "4400"]);
    assert!(rx1.raw_values.is_empty());
    assert_eq!(rx1.scaling.unit, "RPM_INF");
    assert!(!rx1.is_rom_readable());
    assert!(!rx1.is_rom_editable());
    assert!(!rx1.is_rom_editable_for_len(rom.len()));

    assert_eq!(ry1.provenance, AxisProvenance::RomBacked);
    assert_eq!(ry1.address, 0x50);
    assert_eq!(ry1.raw_values, vec![10.0, 20.0, 30.0]);
    assert_eq!(ry1.values, vec![100.0, 200.0, 300.0]);
    assert!(ry1.is_rom_readable());
    assert!(ry1.is_rom_editable());
    assert!(ry1.is_rom_editable_for_len(rom.len()));

    // Case 2 checks
    let rx2 = parsed.maps[1].x_axis.as_ref().unwrap();
    let ry2 = parsed.maps[1].y_axis.as_ref().unwrap();
    assert_eq!(rx2.provenance, AxisProvenance::RomBacked);
    assert_eq!(rx2.address, 0x40);
    assert_eq!(rx2.raw_values, vec![100.0, 200.0, 300.0, 400.0]);
    assert_eq!(rx2.values, vec![200.0, 400.0, 600.0, 800.0]);
    assert!(rx2.is_rom_readable());
    assert!(rx2.is_rom_editable_for_len(rom.len()));

    assert_eq!(ry2.provenance, AxisProvenance::Inferred);
    assert_eq!(ry2.address, 0x1200);
    assert_eq!(ry2.values, vec![15.0, 45.0, 90.0]);
    assert!(ry2.raw_values.is_empty());
    assert!(!ry2.is_rom_readable());
    assert!(!ry2.is_rom_editable());

    // Case 3 checks
    let rx3 = parsed.maps[2].x_axis.as_ref().unwrap();
    let ry3 = parsed.maps[2].y_axis.as_ref().unwrap();
    assert_eq!(rx3.provenance, AxisProvenance::Inferred);
    assert_eq!(rx3.address, 0x1300);
    assert!(!rx3.is_rom_readable());
    assert!(!rx3.is_rom_editable());
    assert_eq!(ry3.provenance, AxisProvenance::Inferred);
    assert_eq!(ry3.address, 0x1400);
    assert!(!ry3.is_rom_readable());
    assert!(!ry3.is_rom_editable());
}

#[test]
fn roundtrip_preserves_all_ten_axis_provenance_and_safety_states() {
    let rom = sentinel_rom(256);

    // 4. Valid nonzero RomBacked X/Y
    let m_valid = base_map("valid_rom", Some(make_rom_backed_x()), Some(make_rom_backed_y()));

    // 5. Fixed
    let m_fixed = base_map(
        "fixed",
        Some(AxisDef {
            address: 0,
            length: 4,
            dtype: DType::U8,
            scaling: Scaling {
                equation: "X".into(),
                unit: "deg".into(),
                decimals: 0,
            },
            values: vec![100.0, 200.0, 300.0, 400.0],
            labels: vec!["100".into(), "200".into(), "300".into(), "400".into()],
            source: AxisSource::External,
            provenance: AxisProvenance::Fixed,
            ..Default::default()
        }),
        None,
    );

    // 6. Virtual & 7. Missing (even with length == 4, Missing must stay Missing!)
    let m_virt_miss = base_map(
        "virt_miss",
        Some(AxisDef {
            address: 0,
            length: 4,
            source: AxisSource::External,
            provenance: AxisProvenance::Virtual,
            state_reason: Some("virtual index axis".into()),
            ..Default::default()
        }),
        Some(AxisDef {
            address: 0,
            length: 3,
            source: AxisSource::External,
            provenance: AxisProvenance::Missing,
            state_reason: Some("unresolved linked axis".into()),
            ..Default::default()
        }),
    );

    // 8. Unsupported (even if nonzero address exists in-memory)
    let m_unsup = base_map(
        "unsupported",
        Some(AxisDef {
            address: 0x40,
            length: 4,
            source: AxisSource::External,
            provenance: AxisProvenance::Unsupported,
            state_reason: Some("unsupported stride encoding".into()),
            ..Default::default()
        }),
        None,
    );

    // 9. Address-zero InternalPure (both empty -> Missing and populated -> Fixed)
    let m_addr0 = base_map(
        "addr0_internal",
        Some(AxisDef {
            address: 0,
            length: 4,
            dtype: DType::U8,
            source: AxisSource::InternalPure,
            provenance: AxisProvenance::RomBacked,
            ..Default::default()
        }),
        Some(AxisDef {
            address: 0,
            length: 3,
            dtype: DType::U8,
            values: vec![500.0, 1000.0, 1500.0],
            labels: vec!["500".into(), "1000".into(), "1500".into()],
            source: AxisSource::InternalPure,
            provenance: AxisProvenance::RomBacked,
            ..Default::default()
        }),
    );

    // 10. Out-of-range RomBacked
    let m_oob = base_map(
        "oob_rom",
        Some(AxisDef {
            address: 0x300,
            length: 4,
            dtype: DType::U16,
            endian: Endian::Little,
            source: AxisSource::InternalPure,
            provenance: AxisProvenance::RomBacked,
            scaling: Scaling::raw(DType::U16),
            ..Default::default()
        }),
        None,
    );

    let (xml, parsed) = roundtrip_defs(
        vec![m_valid, m_fixed, m_virt_miss, m_unsup, m_addr0, m_oob],
        &rom,
    );
    assert!(!xml.contains("mmedaddress=\"0x0\""));
    assert!(xml.contains("<KIVIMETA provenance=\"fixed\" />"));
    assert!(xml.contains("<KIVIMETA provenance=\"virtual\" />"));
    assert!(xml.contains("<KIVIMETA provenance=\"missing\" />"));
    assert!(xml.contains("<KIVIMETA provenance=\"unsupported\" />"));
    assert!(!xml.contains("<!--")); // not comment-hacked metadata
    assert_eq!(parsed.maps.len(), 6);

    // 4. Valid RomBacked X & Y
    let vx = parsed.maps[0].x_axis.as_ref().unwrap();
    let vy = parsed.maps[0].y_axis.as_ref().unwrap();
    assert_eq!(vx.provenance, AxisProvenance::RomBacked);
    assert_eq!(vx.raw_values, vec![100.0, 200.0, 300.0, 400.0]);
    assert_eq!(vx.values, vec![200.0, 400.0, 600.0, 800.0]);
    assert!(vx.is_rom_readable());
    assert!(vx.is_rom_editable());
    assert!(vx.is_rom_editable_for_len(rom.len()));
    assert_eq!(vy.provenance, AxisProvenance::RomBacked);
    assert_eq!(vy.raw_values, vec![10.0, 20.0, 30.0]);
    assert_eq!(vy.values, vec![100.0, 200.0, 300.0]);
    assert!(vy.is_rom_editable());

    // 5. Fixed
    let fx = parsed.maps[1].x_axis.as_ref().unwrap();
    assert_eq!(fx.provenance, AxisProvenance::Fixed);
    assert_eq!(fx.address, 0);
    assert_eq!(fx.values, vec![100.0, 200.0, 300.0, 400.0]);
    assert!(fx.raw_values.is_empty());
    assert_eq!(fx.scaling.unit, "deg");
    assert!(!fx.is_rom_readable());
    assert!(!fx.is_rom_editable());
    assert!(fx.validate_interpolation_values().is_ok());

    // 6. Virtual & 7. Missing
    let vx6 = parsed.maps[2].x_axis.as_ref().unwrap();
    let my7 = parsed.maps[2].y_axis.as_ref().unwrap();
    assert_eq!(vx6.provenance, AxisProvenance::Virtual);
    assert_eq!(vx6.address, 0);
    assert!(vx6.raw_values.is_empty());
    assert!(!vx6.is_rom_editable());
    assert_eq!(my7.provenance, AxisProvenance::Missing);
    assert_eq!(my7.address, 0);
    assert!(my7.raw_values.is_empty());
    assert!(!my7.is_rom_editable());

    // 8. Unsupported
    let ux = parsed.maps[3].x_axis.as_ref().unwrap();
    assert_eq!(ux.provenance, AxisProvenance::Unsupported);
    assert_eq!(ux.address, 0);
    assert!(ux.raw_values.is_empty());
    assert!(!ux.is_rom_readable());
    assert!(!ux.is_rom_editable());

    // 9. Address-zero InternalPure (sentinel 0xDE/0xAD never read!)
    let a0x = parsed.maps[4].x_axis.as_ref().unwrap();
    let a0y = parsed.maps[4].y_axis.as_ref().unwrap();
    assert_eq!(a0x.provenance, AxisProvenance::Missing);
    assert_eq!(a0x.address, 0);
    assert!(a0x.values.is_empty() && a0x.raw_values.is_empty());
    assert!(!a0x.is_rom_readable());
    assert!(!a0x.is_rom_editable());

    assert_eq!(a0y.provenance, AxisProvenance::Fixed);
    assert_eq!(a0y.address, 0);
    assert_eq!(a0y.values, vec![500.0, 1000.0, 1500.0]);
    assert!(a0y.raw_values.is_empty());
    assert!(!a0y.is_rom_readable());
    assert!(!a0y.is_rom_editable());

    // 10. OOB RomBacked stays non-editable until valid larger ROM loads
    let oobx = parsed.maps[5].x_axis.as_ref().unwrap();
    assert_eq!(oobx.provenance, AxisProvenance::RomBacked);
    assert_eq!(oobx.address, 0x300);
    assert!(oobx.state_reason.as_deref().unwrap_or("").contains("exceeds ROM bounds"));
    assert!(!oobx.is_rom_editable());
    assert!(!oobx.is_rom_editable_for_len(rom.len()));

    let mut big_rom = vec![0u8; 0x400];
    for (i, v) in [10u16, 20, 30, 40].into_iter().enumerate() {
        big_rom[0x300 + i * 2..0x300 + i * 2 + 2].copy_from_slice(&v.to_le_bytes());
    }
    let mut recovered = vec![parsed.maps[5].clone()];
    hydrate_maps_axes_from_rom(&mut recovered, &big_rom);
    let recx = recovered[0].x_axis.as_ref().unwrap();
    assert_eq!(recx.provenance, AxisProvenance::RomBacked);
    assert_eq!(recx.values, vec![10.0, 20.0, 30.0, 40.0]);
    assert!(recx.is_rom_editable());
    assert!(recx.is_rom_editable_for_len(big_rom.len()));
}

#[test]
fn handles_legacy_stripped_malformed_unknown_duplicate_and_conflicting_provenance_safely() {
    let rom = sentinel_rom(256);

    // A. Legacy XDF without <KIVIMETA> keeps standard compatibility.
    let legacy_xml = r#"
    <XDFFORMAT version="1.70">
      <XDFTABLE uniqueid="0x1">
        <title>Legacy</title>
        <XDFAXIS id="x">
          <embedinfo type="1" />
          <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedtypeflags="0x02" mmedcolcount="4" />
          <indexcount>4</indexcount>
          <MATH equation="X * 2" />
        </XDFAXIS>
        <XDFAXIS id="y">
          <indexcount>3</indexcount>
          <LABEL index="0" value="10" />
          <LABEL index="1" value="20" />
          <LABEL index="2" value="30" />
        </XDFAXIS>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" />
        </XDFAXIS>
      </XDFTABLE>
    </XDFFORMAT>"#;
    let mut legacy_defs = parse_xdf_full(legacy_xml).expect("legacy xml parses");
    hydrate_definitions_axes_from_rom(&mut legacy_defs, &rom);
    assert_eq!(legacy_defs.maps[0].x_axis.as_ref().unwrap().provenance, AxisProvenance::RomBacked);
    assert_eq!(legacy_defs.maps[0].x_axis.as_ref().unwrap().values, vec![200.0, 400.0, 600.0, 800.0]);
    assert_eq!(legacy_defs.maps[0].y_axis.as_ref().unwrap().provenance, AxisProvenance::Fixed);

    // B. Stripped metadata scenario: stripping <KIVIMETA> from exported Blind V3 XML remains valid XML;
    // document clearly that without custom extension, nonzero <EMBEDDEDDATA> falls back to standard XDF rules.
    let m_inf = base_map(
        "stripped",
        Some(make_inferred_axis(0x40, 4, "RPM", vec![100.0, 200.0, 300.0, 400.0])),
        None,
    );
    let exported = export_xdf_definitions(
        &Definitions {
            maps: vec![m_inf],
            ..Default::default()
        },
        "Stripped Check",
    );
    let stripped_xml = exported
        .lines()
        .filter(|l| !l.contains("<KIVIMETA"))
        .collect::<Vec<_>>()
        .join("\n");
    let stripped_parsed = parse_xdf_full(&stripped_xml).expect("stripped XDF remains valid XML");
    assert_eq!(stripped_parsed.maps.len(), 1);
    assert_eq!(stripped_parsed.maps[0].x_axis.as_ref().unwrap().address, 0x40);

    // C. Malformed, unknown, duplicate, conflicting, and false rom_backed-without-nonzero-addr NEVER promote to RomBacked!
    let unsafe_xml = r#"
    <XDFFORMAT version="1.70">
      <XDFTABLE uniqueid="0x10">
        <title>Malformed Attr Missing + Unknown Value</title>
        <XDFAXIS id="x">
          <KIVIMETA />
          <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedtypeflags="0x02" mmedcolcount="4" />
          <indexcount>4</indexcount>
        </XDFAXIS>
        <XDFAXIS id="y">
          <KIVIMETA provenance="future_magic_type" />
          <EMBEDDEDDATA mmedaddress="0x50" mmedelementsizebits="8" mmedrowcount="3" />
          <indexcount>3</indexcount>
        </XDFAXIS>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" />
        </XDFAXIS>
      </XDFTABLE>
      <XDFTABLE uniqueid="0x11">
        <title>Duplicate + Conflicting</title>
        <XDFAXIS id="x">
          <KIVIMETA provenance="rom_backed" />
          <KIVIMETA provenance="rom_backed" />
          <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedtypeflags="0x02" mmedcolcount="4" />
          <indexcount>4</indexcount>
        </XDFAXIS>
        <XDFAXIS id="y">
          <KIVIMETA provenance="inferred" />
          <KIVIMETA provenance="rom_backed" />
          <EMBEDDEDDATA mmedaddress="0x50" mmedelementsizebits="8" mmedrowcount="3" />
          <indexcount>3</indexcount>
        </XDFAXIS>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" />
        </XDFAXIS>
      </XDFTABLE>
      <XDFTABLE uniqueid="0x12">
        <title>Claimed RomBacked @0 + Conflicting Reverse Order</title>
        <XDFAXIS id="x">
          <KIVIMETA provenance="rom_backed" />
          <EMBEDDEDDATA mmedaddress="0x0" mmedelementsizebits="8" mmedcolcount="4" />
          <indexcount>4</indexcount>
        </XDFAXIS>
        <XDFAXIS id="y">
          <KIVIMETA provenance="rom_backed" />
          <KIVIMETA provenance="unknown_token" />
          <EMBEDDEDDATA mmedaddress="0x50" mmedelementsizebits="8" mmedrowcount="3" />
          <indexcount>3</indexcount>
        </XDFAXIS>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" />
        </XDFAXIS>
      </XDFTABLE>
    </XDFFORMAT>"#;

    let mut unsafe_defs = parse_xdf_full(unsafe_xml).expect("adversarial XML parses safely without panic");
    hydrate_definitions_axes_from_rom(&mut unsafe_defs, &rom);
    assert_eq!(unsafe_defs.maps.len(), 3);

    for m in &unsafe_defs.maps {
        let x = m.x_axis.as_ref().unwrap();
        let y = m.y_axis.as_ref().unwrap();
        assert_ne!(x.provenance, AxisProvenance::RomBacked, "X on '{}' must not be RomBacked", m.name);
        assert_ne!(y.provenance, AxisProvenance::RomBacked, "Y on '{}' must not be RomBacked", m.name);
        assert!(!x.is_rom_readable(), "X on '{}' must not be readable", m.name);
        assert!(!y.is_rom_readable(), "Y on '{}' must not be readable", m.name);
        assert!(!x.is_rom_editable(), "X on '{}' must not be editable", m.name);
        assert!(!y.is_rom_editable(), "Y on '{}' must not be editable", m.name);
        assert!(x.raw_values.is_empty());
        assert!(y.raw_values.is_empty());
    }
    assert_eq!(unsafe_defs.maps[0].x_axis.as_ref().unwrap().provenance, AxisProvenance::Unsupported);
    assert_eq!(unsafe_defs.maps[0].y_axis.as_ref().unwrap().provenance, AxisProvenance::Unsupported);
    assert_eq!(unsafe_defs.maps[1].x_axis.as_ref().unwrap().provenance, AxisProvenance::Unsupported);
    assert_eq!(unsafe_defs.maps[1].y_axis.as_ref().unwrap().provenance, AxisProvenance::Unsupported);
    assert_eq!(unsafe_defs.maps[2].x_axis.as_ref().unwrap().provenance, AxisProvenance::Missing);
    assert_eq!(unsafe_defs.maps[2].y_axis.as_ref().unwrap().provenance, AxisProvenance::Unsupported);
}

#[test]
fn p1_1_rehydration_clears_stale_rom_labels_preserves_static_and_recovers() {
    let mut big_rom = sentinel_rom(1024);
    for (i, v) in [10u16, 20, 30, 40].into_iter().enumerate() {
        big_rom[0x300 + i * 2..0x300 + i * 2 + 2].copy_from_slice(&v.to_le_bytes());
    }
    let small_rom = sentinel_rom(256);

    let oob_map = base_map(
        "p1_1_oob",
        Some(AxisDef {
            address: 0x300,
            length: 4,
            dtype: DType::U16,
            endian: Endian::Little,
            source: AxisSource::InternalPure,
            provenance: AxisProvenance::RomBacked,
            scaling: Scaling {
                equation: "X".into(),
                unit: "RPM".into(),
                decimals: 0,
            },
            ..Default::default()
        }),
        None,
    );
    let fixed_static_map = base_map(
        "p1_1_fixed",
        Some(AxisDef {
            address: 0,
            length: 3,
            dtype: DType::U8,
            scaling: Scaling {
                equation: "X".into(),
                unit: "deg".into(),
                decimals: 0,
            },
            values: vec![10.0, 20.0, 30.0],
            labels: vec!["10".into(), "20".into(), "30".into()],
            source: AxisSource::External,
            provenance: AxisProvenance::Fixed,
            ..Default::default()
        }),
        None,
    );
    let virtual_static_map = base_map(
        "p1_1_virtual",
        Some(AxisDef {
            address: 0,
            length: 3,
            dtype: DType::U8,
            labels: vec!["Idx0".into(), "Idx1".into(), "Idx2".into()],
            source: AxisSource::External,
            provenance: AxisProvenance::Virtual,
            ..Default::default()
        }),
        None,
    );

    // 1. Hydrate valid axis from larger ROM.
    let mut maps = vec![oob_map, fixed_static_map, virtual_static_map];
    hydrate_maps_axes_from_rom(&mut maps, &big_rom);
    let hx1 = maps[0].x_axis.as_ref().unwrap();
    assert_eq!(hx1.values, vec![10.0, 20.0, 30.0, 40.0]);
    assert_eq!(hx1.labels, vec!["10", "20", "30", "40"]);
    assert!(hx1.labels_from_rom);
    assert!(hx1.is_rom_editable_for_len(big_rom.len()));

    // 2. Rehydrate against smaller ROM -> OOB must clear stale values, raw_values, and labels.
    hydrate_maps_axes_from_rom(&mut maps, &small_rom);
    let oob_x = maps[0].x_axis.as_ref().unwrap();
    assert_eq!(oob_x.provenance, AxisProvenance::RomBacked);
    assert!(oob_x.values.is_empty());
    assert!(oob_x.raw_values.is_empty());
    assert!(oob_x.labels.is_empty());
    assert!(!oob_x.labels_from_rom);
    assert!(oob_x.state_reason.as_deref().unwrap_or("").contains("exceeds ROM bounds"));
    assert!(!oob_x.is_rom_editable());

    // 3. Exported XDF must not emit stale <LABEL> entries for the OOB axis.
    let oob_xml = export_xdf_definitions(
        &Definitions {
            maps: vec![maps[0].clone()],
            ..Default::default()
        },
        "OOB Export Check",
    );
    assert!(!oob_xml.contains("<LABEL "));

    // 4. Static labels on Fixed and Virtual axes remain intact across hydration and export.
    assert_eq!(maps[1].x_axis.as_ref().unwrap().labels, vec!["10", "20", "30"]);
    assert_eq!(maps[1].x_axis.as_ref().unwrap().values, vec![10.0, 20.0, 30.0]);
    assert!(!maps[1].x_axis.as_ref().unwrap().labels_from_rom);
    assert_eq!(maps[2].x_axis.as_ref().unwrap().labels, vec!["Idx0", "Idx1", "Idx2"]);
    assert!(!maps[2].x_axis.as_ref().unwrap().labels_from_rom);
    let static_xml = export_xdf_definitions(
        &Definitions {
            maps: vec![maps[1].clone(), maps[2].clone()],
            ..Default::default()
        },
        "Static Export Check",
    );
    assert!(static_xml.contains("<LABEL index=\"0\" value=\"10\" />"));
    assert!(static_xml.contains("<LABEL index=\"0\" value=\"Idx0\" />"));

    // 5. Larger ROM recovery restores valid hydration cleanly.
    hydrate_maps_axes_from_rom(&mut maps, &big_rom);
    let rec_x = maps[0].x_axis.as_ref().unwrap();
    assert!(rec_x.state_reason.is_none());
    assert_eq!(rec_x.values, vec![10.0, 20.0, 30.0, 40.0]);
    assert_eq!(rec_x.labels, vec!["10", "20", "30", "40"]);
    assert!(rec_x.labels_from_rom);
    assert!(rec_x.is_rom_editable_for_len(big_rom.len()));

    // 6. Scaling conversion failure and address-0 transition also clear stale ROM-derived labels.
    let mut bad_scale_map = maps[0].clone();
    bad_scale_map.x_axis.as_mut().unwrap().scaling.equation = "100 / (X - 20)".into();
    hydrate_maps_axes_from_rom(std::slice::from_mut(&mut bad_scale_map), &big_rom);
    let bx = bad_scale_map.x_axis.as_ref().unwrap();
    assert!(bx.conversion_error.is_some());
    assert!(bx.values.is_empty());
    assert!(bx.labels.is_empty());
    assert!(!bx.labels_from_rom);
    assert_eq!(bx.raw_values, vec![10.0, 20.0, 30.0, 40.0]);
    let conv_xml = export_xdf_definitions(
        &Definitions {
            maps: vec![bad_scale_map],
            ..Default::default()
        },
        "Conv Fail Export Check",
    );
    assert!(!conv_xml.contains("<LABEL "));

    let mut addr0_after_hydrate = maps[0].clone();
    addr0_after_hydrate.x_axis.as_mut().unwrap().address = 0;
    hydrate_maps_axes_from_rom(std::slice::from_mut(&mut addr0_after_hydrate), &big_rom);
    let z0 = addr0_after_hydrate.x_axis.as_ref().unwrap();
    assert_eq!(z0.provenance, AxisProvenance::Missing);
    assert!(z0.values.is_empty());
    assert!(z0.raw_values.is_empty());
    assert!(z0.labels.is_empty());
    assert!(!z0.labels_from_rom);
}

#[test]
fn p1_2_duplicate_and_malformed_single_tag_kivimeta_attributes_fail_closed() {
    let rom = sentinel_rom(256);

    let invalid_cases = [
        ("dup_rom_backed", r#"<KIVIMETA provenance="rom_backed" provenance="rom_backed" />"#),
        ("dup_inferred", r#"<KIVIMETA provenance="inferred" provenance="inferred" />"#),
        ("rom_then_inferred", r#"<KIVIMETA provenance="rom_backed" provenance="inferred" />"#),
        ("inferred_then_rom", r#"<KIVIMETA provenance="inferred" provenance="rom_backed" />"#),
        ("mixed_case_dup_1", r#"<KIVIMETA provenance="rom_backed" PROVENANCE="inferred" />"#),
        ("mixed_case_dup_2", r#"<KIVIMETA Provenance="inferred" PROVENANCE="rom_backed" />"#),
        ("unrelated_plus_dup", r#"<KIVIMETA version="1" provenance="rom_backed" note="a" provenance="inferred" />"#),
        ("malformed_stray_attr", r#"<KIVIMETA provenance="rom_backed" strayattr />"#),
        ("malformed_unquoted", r#"<KIVIMETA provenance=rom_backed />"#),
        (
            "invalid_then_valid_sibling",
            r#"<KIVIMETA provenance="rom_backed" provenance="inferred" /><KIVIMETA provenance="rom_backed" />"#,
        ),
        ("empty_provenance_attr", r#"<KIVIMETA provenance="" />"#),
    ];

    for (case_name, meta_xml) in invalid_cases {
        let xml = format!(
            r#"
            <XDFFORMAT version="1.70">
              <XDFTABLE uniqueid="0x1">
                <title>{case_name}</title>
                <XDFAXIS id="x">
                  {meta_xml}
                  <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedtypeflags="0x02" mmedcolcount="4" />
                  <indexcount>4</indexcount>
                </XDFAXIS>
                <XDFAXIS id="z">
                  <EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" />
                </XDFAXIS>
              </XDFTABLE>
            </XDFFORMAT>"#
        );
        let mut defs = parse_xdf_full(&xml).expect("invalid KIVIMETA should parse fail-closed");
        hydrate_definitions_axes_from_rom(&mut defs, &rom);
        let x = defs.maps[0].x_axis.as_ref().unwrap();
        assert_eq!(x.provenance, AxisProvenance::Unsupported, "{case_name} must fail closed");
        assert_eq!(x.address, 0, "{case_name} must zero address");
        assert!(!x.is_rom_readable(), "{case_name} must not be ROM-readable");
        assert!(!x.is_rom_editable(), "{case_name} must not be ROM-editable");
        assert!(x.raw_values.is_empty(), "{case_name} must not read ROM");
    }

    // Valid control with unrelated attrs + mixed-case attr/token.
    let valid_xml = r#"
    <XDFFORMAT version="1.70">
      <XDFTABLE uniqueid="0x2">
        <title>MixedCaseControl</title>
        <XDFAXIS id="x">
          <KIVIMETA version="1" ProVeNaNcE="Inferred" note="ok" />
          <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedtypeflags="0x02" mmedcolcount="4" />
          <indexcount>4</indexcount>
        </XDFAXIS>
        <XDFAXIS id="y">
          <KIVIMETA version="1" PROVENANCE="ROM_BACKED" />
          <EMBEDDEDDATA mmedaddress="0x50" mmedelementsizebits="8" mmedrowcount="3" />
          <indexcount>3</indexcount>
        </XDFAXIS>
        <XDFAXIS id="z">
          <KIVIMETA provenance="rom_backed" provenance="inferred" />
          <EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" />
        </XDFAXIS>
      </XDFTABLE>
    </XDFFORMAT>"#;
    let mut valid_defs = parse_xdf_full(valid_xml).expect("valid mixed-case control parses");
    hydrate_definitions_axes_from_rom(&mut valid_defs, &rom);
    let x = valid_defs.maps[0].x_axis.as_ref().unwrap();
    let y = valid_defs.maps[0].y_axis.as_ref().unwrap();
    assert_eq!(x.provenance, AxisProvenance::Inferred);
    assert_eq!(x.address, 0x40);
    assert!(!x.is_rom_readable());
    assert!(!x.is_rom_editable());
    assert_eq!(y.provenance, AxisProvenance::RomBacked);
    assert_eq!(y.address, 0x50);
    assert!(y.is_rom_editable_for_len(rom.len()));
}

#[test]
fn p1_3_malformed_nested_axes_rejected_and_quoted_gt_attributes_preserved() {
    let valid_gt_xml = r#"
    <XDFFORMAT version="1.70">
      <XDFCONSTANT uniqueid="0x9">
        <title>ScalarZ</title>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x10" mmedelementsizebits="16" />
        </XDFAXIS>
      </XDFCONSTANT>
      <XDFTABLE uniqueid="0x1">
        <title>QuotedGT</title>
        <XDFAXIS id="x">
          <KIVIMETA provenance="inferred" />
          <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedtypeflags="0x02" mmedcolcount="4" />
          <indexcount>4</indexcount>
          <MATH equation="X > 10" />
        </XDFAXIS>
        <XDFAXIS id="y">
          <KIVIMETA provenance='fixed' />
          <indexcount>2</indexcount>
          <LABEL index='0' value='10' />
          <LABEL index='1' value='> 20' />
          <MATH equation='X > 5' />
        </XDFAXIS>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="2" mmedcolcount="4" />
          <MATH equation="X > 0" />
        </XDFAXIS>
      </XDFTABLE>
    </XDFFORMAT>"#;
    let defs = parse_xdf_full(valid_gt_xml).expect("quoted '>' and XDFCONSTANT axis attributes parse cleanly");
    assert_eq!(defs.constants.len(), 1);
    assert_eq!(defs.constants[0].name, "ScalarZ");
    assert_eq!(defs.maps.len(), 1);
    assert_eq!(defs.maps[0].x_axis.as_ref().unwrap().scaling.equation, "X > 10");
    assert_eq!(defs.maps[0].y_axis.as_ref().unwrap().scaling.equation, "X > 5");
    assert_eq!(defs.maps[0].y_axis.as_ref().unwrap().labels, vec!["10", "> 20"]);
    assert_eq!(defs.maps[0].scaling.equation, "X > 0");

    for bad_xml in [
        r#"<XDFFORMAT><XDFTABLE uniqueid="0x1"><XDFAXIS id="x"><KIVIMETA provenance="rom_backed" /></XDFTABLE><XDFTABLE uniqueid="0x2"><XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" /></XDFAXIS></XDFTABLE></XDFFORMAT>"#,
        r#"<XDFFORMAT><XDFTABLE uniqueid="0x1"><XDFAXIS id="x"><KIVIMETA provenance="rom_backed" /><XDFFUNCTION uniqueid="0x2"></XDFFUNCTION></XDFTABLE></XDFFORMAT>"#,
        r#"<XDFFORMAT><XDFTABLE uniqueid="0x1"><XDFAXIS id="x"><XDFAXIS id="y"></XDFAXIS></XDFAXIS><XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" /></XDFAXIS></XDFTABLE></XDFFORMAT>"#,
        r#"<XDFFORMAT><XDFAXIS id="x"><KIVIMETA provenance="rom_backed" /></XDFAXIS></XDFFORMAT>"#,
        r#"<XDFFORMAT><XDFTABLE uniqueid="0x1"><XDFAXIS id="x"><KIVIMETA provenance="rom_backed" />"#,
    ] {
        assert!(parse_xdf_full(bad_xml).is_err(), "malformed XML must return Err: {bad_xml}");
    }
}

#[test]
fn phase1c3a_effective_provenance_matrix_and_missing_fail_closed() {
    let cases = [
        (AxisProvenance::Missing, 0x40usize, false, false, AxisProvenance::Missing),
        (AxisProvenance::Missing, 0x0usize, false, true, AxisProvenance::Missing),
        (AxisProvenance::Missing, 0x40usize, true, true, AxisProvenance::Missing),
        (AxisProvenance::Fixed, 0x0usize, false, true, AxisProvenance::Fixed),
        (AxisProvenance::Fixed, 0x40usize, false, true, AxisProvenance::Fixed),
        (AxisProvenance::Fixed, 0x0usize, true, true, AxisProvenance::Missing),
        (AxisProvenance::RomBacked, 0x0usize, false, false, AxisProvenance::Missing),
        (AxisProvenance::Inferred, 0x0usize, false, false, AxisProvenance::Inferred),
        (AxisProvenance::Inferred, 0x40usize, false, true, AxisProvenance::Inferred),
        (AxisProvenance::RomBacked, 0x40usize, false, false, AxisProvenance::RomBacked),
        (AxisProvenance::Virtual, 0x0usize, false, true, AxisProvenance::Virtual),
        (AxisProvenance::Unsupported, 0x40usize, false, false, AxisProvenance::Unsupported),
    ];

    for (provenance, address, labels_from_rom, has_vals, expected) in cases {
        let ax = AxisDef {
            address,
            length: 2,
            dtype: DType::U16,
            endian: Endian::Little,
            provenance,
            labels_from_rom,
            values: if has_vals { vec![10.0, 20.0] } else { Vec::new() },
            labels: if has_vals { vec!["10".into(), "20".into()] } else { Vec::new() },
            ..Default::default()
        };
        assert_eq!(
            ax.effective_provenance(),
            expected,
            "provenance={provenance:?} addr={address:#x} labels_from_rom={labels_from_rom} has_vals={has_vals}"
        );
        assert_eq!(ax.is_rom_readable(), expected == AxisProvenance::RomBacked);
        assert_eq!(ax.is_rom_editable(), expected == AxisProvenance::RomBacked);
    }

    // P2-2: Legacy JSON omitting provenance never upgrades to RomBacked or Fixed.
    let rom = sentinel_rom(256);
    let legacy_addr: AxisDef =
        serde_json::from_str(r#"{"address":64,"length":4,"dtype":"u16","endian":"little"}"#)
            .expect("deserialize legacy addr axis");
    assert_eq!(legacy_addr.effective_provenance(), AxisProvenance::Missing);
    assert!(!legacy_addr.is_rom_readable());
    assert!(!legacy_addr.is_rom_editable_for_len(rom.len()));

    let legacy_vals: AxisDef =
        serde_json::from_str(r#"{"address":0,"length":2,"dtype":"u8","endian":"little","values":[10,20]}"#)
            .expect("deserialize legacy value axis");
    assert_eq!(legacy_vals.effective_provenance(), AxisProvenance::Missing);

    let mut maps = vec![base_map("legacy_missing_json", Some(legacy_addr), None)];
    hydrate_maps_axes_from_rom(&mut maps, &rom);
    let hx = maps[0].x_axis.as_ref().unwrap();
    assert_eq!(hx.effective_provenance(), AxisProvenance::Missing);
    assert!(hx.values.is_empty());
    assert!(hx.raw_values.is_empty());
    let exported = export_xdf_definitions(
        &Definitions {
            maps: maps.clone(),
            ..Default::default()
        },
        "Legacy Missing Export",
    );
    assert!(!exported.contains("mmedaddress=\"0x40\""));
    assert!(!exported.contains("<LABEL "));
    let reparsed = parse_xdf_full(&exported).expect("reparse missing export");
    assert_eq!(reparsed.maps[0].x_axis.as_ref().unwrap().effective_provenance(), AxisProvenance::Missing);
    assert!(!reparsed.maps[0].x_axis.as_ref().unwrap().is_rom_editable());
}

#[test]
fn phase1c3a_linked_function_preserves_provenance_readonly_and_clears_stale_on_invalid_targets() {
    let rom = sentinel_rom(256);
    let xml = r#"
    <XDFFORMAT version="1.70">
      <XDFFUNCTION uniqueid="0x100">
        <title>InferredFn</title>
        <XDFAXIS id="x">
          <KIVIMETA provenance="inferred" />
          <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedtypeflags="0x02" mmedcolcount="4" />
          <indexcount>4</indexcount>
          <LABEL index="0" value="1100" />
          <LABEL index="1" value="2200" />
          <LABEL index="2" value="3300" />
          <LABEL index="3" value="4400" />
          <MATH equation="X * 2" />
        </XDFAXIS>
      </XDFFUNCTION>
      <XDFFUNCTION uniqueid="0x101">
        <title>UnsupportedFn</title>
        <XDFAXIS id="x">
          <KIVIMETA provenance="unsupported" />
          <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedcolcount="4" />
          <indexcount>4</indexcount>
        </XDFAXIS>
      </XDFFUNCTION>
      <XDFFUNCTION uniqueid="0x102">
        <title>VirtualFn</title>
        <XDFAXIS id="x">
          <KIVIMETA provenance="virtual" />
          <indexcount>4</indexcount>
          <LABEL index="0" value="Idx0" />
          <LABEL index="1" value="Idx1" />
          <LABEL index="2" value="Idx2" />
          <LABEL index="3" value="Idx3" />
        </XDFAXIS>
      </XDFFUNCTION>
      <XDFFUNCTION uniqueid="0x103">
        <title>FixedFn</title>
        <XDFAXIS id="x">
          <KIVIMETA provenance="fixed" />
          <indexcount>4</indexcount>
          <LABEL index="0" value="100" />
          <LABEL index="1" value="200" />
          <LABEL index="2" value="300" />
          <LABEL index="3" value="400" />
        </XDFAXIS>
      </XDFFUNCTION>
      <XDFFUNCTION uniqueid="0x104">
        <title>ReadOnlyRomFn</title>
        <XDFAXIS id="x" baseflags="0x2">
          <KIVIMETA provenance="rom_backed" />
          <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedtypeflags="0x02" mmedcolcount="4" />
          <indexcount>4</indexcount>
          <MATH equation="X * 2" />
        </XDFAXIS>
      </XDFFUNCTION>
      <XDFFUNCTION uniqueid="0x105">
        <title>ZeroAddrFn</title>
        <XDFAXIS id="x">
          <KIVIMETA provenance="rom_backed" />
          <EMBEDDEDDATA mmedaddress="0x0" mmedelementsizebits="16" mmedcolcount="4" />
          <indexcount>4</indexcount>
        </XDFAXIS>
      </XDFFUNCTION>
      <XDFFUNCTION uniqueid="0x106">
        <title>CycleA</title>
        <XDFAXIS id="x"><EMBEDINFO type="2" linkobjid="0x107" /><indexcount>4</indexcount></XDFAXIS>
      </XDFFUNCTION>
      <XDFFUNCTION uniqueid="0x107">
        <title>CycleB</title>
        <XDFAXIS id="x"><EMBEDINFO type="2" linkobjid="0x106" /><indexcount>4</indexcount></XDFAXIS>
      </XDFFUNCTION>

      <XDFTABLE uniqueid="0x200">
        <title>LinkInferred</title>
        <XDFAXIS id="x"><EMBEDINFO type="2" linkobjid="0x100" /><indexcount>4</indexcount></XDFAXIS>
        <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" /></XDFAXIS>
      </XDFTABLE>
      <XDFTABLE uniqueid="0x201">
        <title>LinkUnsupported</title>
        <XDFAXIS id="x"><EMBEDINFO type="2" linkobjid="0x101" /><indexcount>4</indexcount></XDFAXIS>
        <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" /></XDFAXIS>
      </XDFTABLE>
      <XDFTABLE uniqueid="0x202">
        <title>LinkVirtual</title>
        <XDFAXIS id="x"><EMBEDINFO type="2" linkobjid="0x102" /><indexcount>4</indexcount></XDFAXIS>
        <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" /></XDFAXIS>
      </XDFTABLE>
      <XDFTABLE uniqueid="0x203">
        <title>LinkFixed</title>
        <XDFAXIS id="x"><EMBEDINFO type="2" linkobjid="0x103" /><indexcount>4</indexcount></XDFAXIS>
        <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" /></XDFAXIS>
      </XDFTABLE>
      <XDFTABLE uniqueid="0x204">
        <title>LinkReadOnlyRom</title>
        <XDFAXIS id="x"><EMBEDINFO type="2" linkobjid="0x104" /><indexcount>4</indexcount></XDFAXIS>
        <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" /></XDFAXIS>
      </XDFTABLE>
      <XDFTABLE uniqueid="0x205">
        <title>LinkZeroAddrWithStale</title>
        <XDFAXIS id="x">
          <EMBEDINFO type="2" linkobjid="0x105" />
          <indexcount>4</indexcount>
          <LABEL index="0" value="999" />
          <LABEL index="1" value="888" />
          <LABEL index="2" value="777" />
          <LABEL index="3" value="666" />
        </XDFAXIS>
        <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" /></XDFAXIS>
      </XDFTABLE>
      <XDFTABLE uniqueid="0x206">
        <title>LinkCycle</title>
        <XDFAXIS id="x"><EMBEDINFO type="2" linkobjid="0x106" /><indexcount>4</indexcount><LABEL index="0" value="1" /></XDFAXIS>
        <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" /></XDFAXIS>
      </XDFTABLE>
      <XDFTABLE uniqueid="0x207">
        <title>LinkDangling</title>
        <XDFAXIS id="x"><EMBEDINFO type="2" linkobjid="0xDEAD" /><indexcount>4</indexcount><LABEL index="0" value="1" /></XDFAXIS>
        <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" /></XDFAXIS>
      </XDFTABLE>
    </XDFFORMAT>"#;

    let mut defs = parse_xdf_full(xml).expect("parse linked function variants");
    hydrate_maps_axes_from_rom(&mut defs.maps, &rom);

    let find = |title: &str| defs.maps.iter().find(|m| m.name == title).unwrap().x_axis.as_ref().unwrap();

    // P2-3: Inferred stays Inferred with its static values & never reads or writes ROM.
    let inf = find("LinkInferred");
    assert_eq!(inf.provenance, AxisProvenance::Inferred);
    assert_eq!(inf.address, 0x40);
    assert_eq!(inf.values, vec![1100.0, 2200.0, 3300.0, 4400.0]);
    assert!(inf.raw_values.is_empty());
    assert!(!inf.is_rom_readable());
    assert!(!inf.is_rom_editable());

    let uns = find("LinkUnsupported");
    assert_eq!(uns.provenance, AxisProvenance::Unsupported);
    assert_eq!(uns.address, 0);
    assert!(uns.values.is_empty());
    assert!(!uns.is_rom_readable());

    let vrt = find("LinkVirtual");
    assert_eq!(vrt.provenance, AxisProvenance::Virtual);
    assert_eq!(vrt.labels, vec!["Idx0", "Idx1", "Idx2", "Idx3"]);

    let fix = find("LinkFixed");
    assert_eq!(fix.provenance, AxisProvenance::Fixed);
    assert_eq!(fix.values, vec![100.0, 200.0, 300.0, 400.0]);
    assert!(!fix.is_rom_readable());

    let ro = find("LinkReadOnlyRom");
    assert_eq!(ro.provenance, AxisProvenance::RomBacked);
    assert!(ro.read_only);
    assert!(!ro.is_rom_editable());
    assert!(ro.is_rom_readable());

    let cyc = find("LinkCycle");
    assert_eq!(cyc.effective_provenance(), AxisProvenance::Unsupported);
    assert_eq!(cyc.address, 0);
    assert!(cyc.values.is_empty());
    assert!(cyc.raw_values.is_empty());
    assert!(cyc.labels.is_empty());
    assert!(!cyc.labels_from_rom);

    for fail_name in ["LinkZeroAddrWithStale", "LinkDangling"] {
        let ax = find(fail_name);
        assert_eq!(ax.effective_provenance(), AxisProvenance::Missing, "{fail_name}");
        assert_eq!(ax.address, 0, "{fail_name}");
        assert!(ax.values.is_empty(), "{fail_name}");
        assert!(ax.raw_values.is_empty(), "{fail_name}");
        assert!(ax.labels.is_empty(), "{fail_name}");
        assert!(!ax.labels_from_rom, "{fail_name}");
    }
}

#[test]
fn phase1c3a_hydration_clears_labels_from_rom_on_non_rom_backed_axes() {
    let rom = sentinel_rom(256);
    let mut maps = vec![
        base_map(
            "fixed_poisoned_from_rom",
            Some(AxisDef {
                address: 0,
                length: 2,
                dtype: DType::U8,
                provenance: AxisProvenance::Fixed,
                labels_from_rom: true,
                values: vec![10.0, 20.0],
                raw_values: vec![10.0, 20.0],
                labels: vec!["10".into(), "20".into()],
                conversion_error: Some("stale error".into()),
                ..Default::default()
            }),
            None,
        ),
        base_map(
            "inferred_poisoned_from_rom",
            Some(AxisDef {
                address: 0x40,
                length: 4,
                dtype: DType::U16,
                endian: Endian::Little,
                provenance: AxisProvenance::Inferred,
                labels_from_rom: true,
                values: vec![99.0, 99.0, 99.0, 99.0],
                raw_values: vec![99.0, 99.0, 99.0, 99.0],
                labels: vec!["99".into(); 4],
                conversion_error: Some("stale error".into()),
                ..Default::default()
            }),
            None,
        ),
        base_map(
            "unsupported_poisoned",
            Some(AxisDef {
                address: 0x40,
                length: 4,
                dtype: DType::U16,
                provenance: AxisProvenance::Unsupported,
                labels_from_rom: true,
                values: vec![1.0, 2.0, 3.0, 4.0],
                raw_values: vec![1.0, 2.0, 3.0, 4.0],
                labels: vec!["1".into(), "2".into(), "3".into(), "4".into()],
                conversion_error: Some("stale error".into()),
                ..Default::default()
            }),
            None,
        ),
    ];

    hydrate_maps_axes_from_rom(&mut maps, &rom);

    let fixed_x = maps[0].x_axis.as_ref().unwrap();
    assert_eq!(fixed_x.effective_provenance(), AxisProvenance::Missing);
    assert!(fixed_x.values.is_empty());
    assert!(fixed_x.raw_values.is_empty());
    assert!(fixed_x.labels.is_empty());
    assert!(!fixed_x.labels_from_rom);
    assert!(fixed_x.conversion_error.is_none());

    let inf_x = maps[1].x_axis.as_ref().unwrap();
    assert_eq!(inf_x.provenance, AxisProvenance::Inferred);
    assert!(!inf_x.labels_from_rom);
    assert!(inf_x.conversion_error.is_none());
    assert!(inf_x.values.is_empty());
    assert!(inf_x.raw_values.is_empty());
    assert!(inf_x.labels.is_empty());
    assert!(!inf_x.is_rom_readable());
    assert!(!inf_x.is_rom_editable());

    let uns_x = maps[2].x_axis.as_ref().unwrap();
    assert_eq!(uns_x.provenance, AxisProvenance::Unsupported);
    assert!(!uns_x.is_rom_readable());
    assert!(!uns_x.is_rom_editable());
    assert!(uns_x.values.is_empty());
    assert!(uns_x.raw_values.is_empty());
    assert!(uns_x.labels.is_empty());
    assert!(!uns_x.labels_from_rom);
    assert!(uns_x.conversion_error.is_none());
}

#[test]
fn phase1c3b_xml_container_nesting_eof_entity_and_constant_z_axis_integrity() {
    // Cross-container nesting & unclosed containers at EOF must all return Err.
    for bad_xml in [
        r#"<XDFFORMAT><XDFTABLE uniqueid="0x1"><XDFCONSTANT uniqueid="0x2"></XDFCONSTANT></XDFTABLE></XDFFORMAT>"#,
        r#"<XDFFORMAT><XDFTABLE uniqueid="0x1"><XDFFLAG uniqueid="0x2"></XDFFLAG></XDFTABLE></XDFFORMAT>"#,
        r#"<XDFFORMAT><XDFTABLE uniqueid="0x1"><XDFPATCH uniqueid="0x2"></XDFPATCH></XDFTABLE></XDFFORMAT>"#,
        r#"<XDFFORMAT><XDFTABLE uniqueid="0x1"><XDFCHECKSUM uniqueid="0x2"></XDFCHECKSUM></XDFTABLE></XDFFORMAT>"#,
        r#"<XDFFORMAT><XDFCONSTANT uniqueid="0x1"><XDFTABLE uniqueid="0x2"></XDFTABLE></XDFCONSTANT></XDFFORMAT>"#,
        r#"<XDFFORMAT><XDFFLAG uniqueid="0x1"><XDFFUNCTION uniqueid="0x2"></XDFFUNCTION></XDFFLAG></XDFFORMAT>"#,
        r#"<XDFFORMAT><XDFPATCH uniqueid="0x1"><XDFCHECKSUM uniqueid="0x2"></XDFCHECKSUM></XDFPATCH></XDFFORMAT>"#,
        r#"<XDFFORMAT><XDFCHECKSUM uniqueid="0x1"><XDFTABLE uniqueid="0x2"></XDFTABLE></XDFCHECKSUM></XDFFORMAT>"#,
        r#"<XDFFORMAT><XDFCONSTANT uniqueid="0x1"><title>Unclosed</title>"#,
        r#"<XDFFORMAT><XDFFLAG uniqueid="0x1"><title>Unclosed</title>"#,
        r#"<XDFFORMAT><XDFPATCH uniqueid="0x1"><title>Unclosed</title>"#,
        r#"<XDFFORMAT><XDFCHECKSUM uniqueid="0x1"><title>Unclosed</title>"#,
        r#"<XDFFORMAT><XDFCONSTANT uniqueid="0x1"><XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x10" /></XDFCONSTANT></XDFFORMAT>"#,
        r#"<XDFFORMAT><XDFCONSTANT uniqueid="0x1"><XDFAXIS id="z"><XDFTABLE uniqueid="0x2"></XDFTABLE></XDFAXIS></XDFCONSTANT></XDFFORMAT>"#,
    ] {
        assert!(parse_xdf_full(bad_xml).is_err(), "expected validation error for: {bad_xml}");
    }

    // Duplicate non-provenance / mixed-case attributes on KIVIMETA must fail closed, and valid XML entities decode once without double-decoding.
    let xml = r#"
    <XDFFORMAT version="1.70">
      <XDFCONSTANT uniqueid="0x55">
        <title>CC_Scalar &amp;lt;Nm&amp;gt;</title>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x1234" mmedelementsizebits="16" mmedtypeflags="0x02" />
          <units>Nm</units>
          <decimalpl>1</decimalpl>
          <MATH equation="X * 0.5" />
        </XDFAXIS>
      </XDFCONSTANT>
      <XDFTABLE uniqueid="0x10">
        <title>DupMetaNonProv &amp;#60;Safe&amp;#62;</title>
        <XDFAXIS id="x">
          <KIVIMETA provenance="rom_backed" NOTE="a" note="b" />
          <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedtypeflags="0x02" mmedcolcount="2" />
          <indexcount>2</indexcount>
        </XDFAXIS>
        <XDFAXIS id="y">
          <KIVIMETA provenance="fixed" />
          <indexcount>2</indexcount>
          <LABEL index="0" value="&amp;lt;0&amp;gt;" />
          <LABEL index="1" value="&amp;#60;1&amp;#62;" />
        </XDFAXIS>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="2" mmedcolcount="2" />
        </XDFAXIS>
      </XDFTABLE>
    </XDFFORMAT>"#;
    let defs = parse_xdf_full(xml).expect("parse CC scalar + entity + dup attr test");
    assert_eq!(defs.constants.len(), 1);
    assert_eq!(defs.constants[0].address, 0x1234);
    assert_eq!(defs.constants[0].dtype, DType::U16);
    assert_eq!(defs.constants[0].endian, Endian::Little);
    assert_eq!(defs.constants[0].scaling.equation, "X * 0.5");
    assert_eq!(defs.constants[0].scaling.unit, "Nm");
    assert_eq!(defs.constants[0].scaling.decimals, 1);
    assert_eq!(defs.constants[0].name, "CC_Scalar &lt;Nm&gt;");

    assert_eq!(defs.maps.len(), 1);
    assert_eq!(defs.maps[0].name, "DupMetaNonProv &#60;Safe&#62;");
    let dup_x = defs.maps[0].x_axis.as_ref().unwrap();
    assert_eq!(dup_x.provenance, AxisProvenance::Unsupported);
    assert_eq!(dup_x.address, 0);
    let y_labels = &defs.maps[0].y_axis.as_ref().unwrap().labels;
    assert_eq!(y_labels, &vec!["&lt;0&gt;".to_string(), "&#60;1&#62;".to_string()]);

    if let Some(ecu_db) = std::env::var("ECU_MASTER_DB")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        let ccv69_path = std::path::Path::new(&ecu_db).join(
            "02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/R1C9J8B3B_MultiMap_full_CCv6.9_ver1.1.xdf",
        );
        if ccv69_path.exists() {
            let bytes = std::fs::read(&ccv69_path).expect("read CCv6.9 XDF");
            let ccv69 = kivi_defs::xdf::parse_xdf_full_bytes(&bytes).expect("parse CCv6.9 XDF");
            assert_eq!(ccv69.constants.len(), 39);
            assert!(ccv69.constants.iter().all(|c| c.address > 0));
        }
    }
}

#[test]
fn phase1c4_p2_1_legacy_unverified_xdf_is_readable_but_read_only_across_roundtrip() {
    let rom = sentinel_rom(256);
    let legacy_xml = r#"
    <XDFFORMAT version="1.70">
      <XDFTABLE uniqueid="0x1">
        <title>LegacyNoKiviMeta</title>
        <XDFAXIS id="x">
          <embedinfo type="1" />
          <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedtypeflags="0x02" mmedcolcount="4" />
          <indexcount>4</indexcount>
          <MATH equation="X * 2" />
        </XDFAXIS>
        <XDFAXIS id="y">
          <KIVIMETA provenance="rom_backed" />
          <EMBEDDEDDATA mmedaddress="0x50" mmedelementsizebits="8" mmedrowcount="3" />
          <indexcount>3</indexcount>
          <MATH equation="X * 10" />
        </XDFAXIS>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" />
        </XDFAXIS>
      </XDFTABLE>
      <XDFTABLE uniqueid="0x2">
        <title>ExplicitVerifiedFlags</title>
        <XDFAXIS id="x">
          <KIVIMETA provenance="rom_backed" verified="false" />
          <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedtypeflags="0x02" mmedcolcount="4" />
          <indexcount>4</indexcount>
        </XDFAXIS>
        <XDFAXIS id="y">
          <KIVIMETA provenance="rom_backed" verified="true" />
          <EMBEDDEDDATA mmedaddress="0x50" mmedelementsizebits="8" mmedrowcount="3" />
          <indexcount>3</indexcount>
        </XDFAXIS>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" />
        </XDFAXIS>
      </XDFTABLE>
      <XDFTABLE uniqueid="0x3">
        <title>MalformedVerifiedFlag</title>
        <XDFAXIS id="x">
          <KIVIMETA provenance="rom_backed" verified="maybe" />
          <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedtypeflags="0x02" mmedcolcount="4" />
          <indexcount>4</indexcount>
        </XDFAXIS>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" />
        </XDFAXIS>
      </XDFTABLE>
    </XDFFORMAT>"#;

    let mut defs = parse_xdf_full(legacy_xml).expect("parse legacy and explicit verified flags");
    hydrate_definitions_axes_from_rom(&mut defs, &rom);

    let leg_x = defs.maps[0].x_axis.as_ref().unwrap();
    let leg_y = defs.maps[0].y_axis.as_ref().unwrap();
    assert_eq!(leg_x.provenance, AxisProvenance::RomBacked);
    assert!(leg_x.provenance_unverified);
    assert_eq!(leg_x.values, vec![200.0, 400.0, 600.0, 800.0]);
    assert!(leg_x.is_rom_readable());
    assert!(!leg_x.is_rom_editable());
    assert!(!leg_x.is_rom_editable_for_len(rom.len()));

    assert_eq!(leg_y.provenance, AxisProvenance::RomBacked);
    assert!(!leg_y.provenance_unverified);
    assert!(leg_y.is_rom_editable_for_len(rom.len()));

    // Export and re-import must NOT launder provenance_unverified into verified editable ROM-backed!
    let exported = export_xdf_definitions(&defs, "P2-1 Roundtrip Check");
    assert!(exported.contains("<KIVIMETA provenance=\"rom_backed\" verified=\"false\" />"));
    let mut reparsed = parse_xdf_full(&exported).expect("reparse exported unverified XDF");
    hydrate_definitions_axes_from_rom(&mut reparsed, &rom);

    let rt_x = reparsed.maps[0].x_axis.as_ref().unwrap();
    assert_eq!(rt_x.provenance, AxisProvenance::RomBacked);
    assert!(rt_x.provenance_unverified);
    assert!(rt_x.is_rom_readable());
    assert!(!rt_x.is_rom_editable());

    let rt_y = reparsed.maps[0].y_axis.as_ref().unwrap();
    assert!(!rt_y.provenance_unverified);
    assert!(rt_y.is_rom_editable_for_len(rom.len()));

    // Explicit verified="false" / "true" & malformed verified="maybe"
    let exp_false = reparsed.maps[1].x_axis.as_ref().unwrap();
    let exp_true = reparsed.maps[1].y_axis.as_ref().unwrap();
    assert!(exp_false.provenance_unverified);
    assert!(!exp_false.is_rom_editable());
    assert!(!exp_true.provenance_unverified);
    assert!(exp_true.is_rom_editable_for_len(rom.len()));

    let bad_verified = reparsed.maps[2].x_axis.as_ref().unwrap();
    assert_eq!(bad_verified.provenance, AxisProvenance::Unsupported);
    assert_eq!(bad_verified.address, 0);
    assert!(!bad_verified.is_rom_readable());
    assert!(!bad_verified.is_rom_editable());
}

#[test]
fn phase1c5_new2_xdf_export_suppresses_stale_labels_from_rom_on_non_rom_backed_axes() {
    let mut defs = Definitions {
        maps: vec![MapDef {
            id: "stale_labels_test".into(),
            name: "Stale Labels Test".into(),
            category: "Fuel".into(),
            address: 0x20,
            rows: 2,
            cols: 2,
            dtype: DType::U8,
            endian: Endian::Little,
            scaling: Scaling::raw(DType::U8),
            x_axis: Some(AxisDef {
                address: 0x40,
                length: 2,
                dtype: DType::U8,
                endian: Endian::Little,
                scaling: Scaling::raw(DType::U8),
                source: AxisSource::External,
                provenance: AxisProvenance::Inferred,
                labels_from_rom: true,
                values: vec![777.0, 888.0],
                labels: vec!["777".into(), "888".into()],
                ..Default::default()
            }),
            y_axis: Some(AxisDef {
                address: 0,
                length: 2,
                dtype: DType::U8,
                endian: Endian::Little,
                scaling: Scaling::raw(DType::U8),
                source: AxisSource::External,
                provenance: AxisProvenance::Fixed,
                labels_from_rom: false,
                values: vec![15.0, 35.0],
                labels: vec!["15".into(), "35".into()],
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };

    let xml = export_xdf_definitions(&defs, "New-2 Test");
    assert!(
        !xml.contains("value=\"777\"") && !xml.contains("value=\"888\""),
        "stale ROM-derived labels on Inferred axis must not be exported"
    );
    assert!(
        xml.contains("value=\"15\"") && xml.contains("value=\"35\""),
        "static non-ROM labels on Fixed axis must be preserved"
    );

    // Even a Fixed/Virtual axis marked labels_from_rom=true must suppress stale labels.
    defs.maps[0].y_axis.as_mut().unwrap().labels_from_rom = true;
    let xml_fixed_stale = export_xdf_definitions(&defs, "New-2 Stale Fixed");
    assert!(!xml_fixed_stale.contains("value=\"15\""));
}

#[test]
fn phase1c6_checked_offsets_and_validated_interpolation_reject_underflow_ragged_and_non_finite() {
    use kivi_defs::interp::{lookup_2d_map, lookup_2d_map_validated, InterpError};
    use kivi_defs::model::{checked_axis_element_byte_offset, checked_cell_byte_offset};

    let neg_axis = AxisDef {
        address: 0,
        length: 4,
        dtype: DType::U8,
        endian: Endian::Little,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        provenance: AxisProvenance::RomBacked,
        ..Default::default()
    };
    assert!(checked_axis_element_byte_offset(&neg_axis, 4, 64).is_err());

    // Negative 2D map stride underflow from address 0 must fail instead of clamping to 0.
    let neg_map = MapDef {
        id: "neg_2d".into(),
        name: "Neg Stride 2D".into(),
        address: 0,
        rows: 2,
        cols: 2,
        dtype: DType::U8,
        endian: Endian::Little,
        major_stride_bits: -16,
        minor_stride_bits: -8,
        ..Default::default()
    };
    assert!(checked_cell_byte_offset(&neg_map, 1, 1, 64).is_err());

    // Out-of-bounds trailing element rejected.
    let oob_axis = AxisDef {
        address: 62,
        length: 2,
        dtype: DType::U16,
        endian: Endian::Little,
        provenance: AxisProvenance::RomBacked,
        ..Default::default()
    };
    assert!(checked_axis_element_byte_offset(&oob_axis, 0, 64).is_ok());
    assert!(checked_axis_element_byte_offset(&oob_axis, 1, 64).is_err());
    assert!(!oob_axis.is_rom_editable_for_len(64));

    // Ragged 2D matrix rejected by lookup_2d_map and lookup_2d_map_validated.
    let ragged = vec![vec![1.0, 2.0], vec![3.0]];
    assert_eq!(
        lookup_2d_map(&[10.0, 20.0], &[1.0, 2.0], &ragged, 15.0, 1.5),
        Err(InterpError::MapColsMismatch)
    );
    assert!(lookup_2d_map_validated(&[10.0, 20.0], &[1.0, 2.0], &ragged, 15.0, 1.5).is_err());

    // Non-finite Z cell rejected by lookup_2d_map_validated.
    let nan_z = vec![vec![1.0, f64::NAN], vec![3.0, 4.0]];
    assert!(lookup_2d_map_validated(&[10.0, 20.0], &[1.0, 2.0], &nan_z, 15.0, 1.5).is_err());
}
