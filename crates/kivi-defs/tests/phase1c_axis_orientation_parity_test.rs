use kivi_core::types::{DType, Endian};
use kivi_defs::expr::extract_raw_matrix_from_bytes;
use kivi_defs::interp::lookup_2d_map_validated;
use kivi_defs::model::{
    cell_byte_offset, validate_strict_ascending_slice, AxisDef, AxisProvenance,
    AxisSequenceIssue, AxisSource, MapDef, Scaling,
};
use kivi_defs::xdf::{hydrate_definitions_axes_from_rom, hydrate_maps_axes_from_rom, parse_xdf_full};

#[test]
fn asymmetric_3x4_and_3x5_row_major_and_column_major_orientation_parity() {
    let mut rom = vec![0u8; 512];

    // 3x4 row-major U8 at 0x20:
    //  1  2  3  4
    //  5  6  7  8
    //  9 10 11 12
    let expected_3x4: Vec<Vec<f64>> = vec![
        vec![1.0, 2.0, 3.0, 4.0],
        vec![5.0, 6.0, 7.0, 8.0],
        vec![9.0, 10.0, 11.0, 12.0],
    ];
    for (r, row) in expected_3x4.iter().enumerate() {
        for (c, &val) in row.iter().enumerate() {
            rom[0x20 + r * 4 + c] = val as u8;
            // 3x4 column-major U16 LE at 0x60: cell (r, c) stored at (c * rows + r) * 2
            let off = 0x60 + (c * 3 + r) * 2;
            rom[off..off + 2].copy_from_slice(&(val as u16).to_le_bytes());
        }
    }

    // 3x5 matrix in both row-major (0xA0) and column-major (0xE0)
    let expected_3x5: Vec<Vec<f64>> = vec![
        vec![10.0, 20.0, 30.0, 40.0, 50.0],
        vec![60.0, 70.0, 80.0, 90.0, 100.0],
        vec![110.0, 120.0, 130.0, 140.0, 150.0],
    ];
    for (r, row) in expected_3x5.iter().enumerate() {
        for (c, &val) in row.iter().enumerate() {
            rom[0xA0 + r * 5 + c] = val as u8;
            rom[0xE0 + c * 3 + r] = val as u8;
        }
    }

    let rm_3x4 = MapDef {
        id: "rm_3x4".into(),
        address: 0x20,
        rows: 3,
        cols: 4,
        dtype: DType::U8,
        endian: Endian::Little,
        column_major: false,
        scaling: Scaling::raw(DType::U8),
        ..Default::default()
    };
    let cm_3x4 = MapDef {
        id: "cm_3x4".into(),
        address: 0x60,
        rows: 3,
        cols: 4,
        dtype: DType::U16,
        endian: Endian::Little,
        column_major: true,
        scaling: Scaling::raw(DType::U16),
        ..Default::default()
    };
    let rm_3x5 = MapDef {
        id: "rm_3x5".into(),
        address: 0xA0,
        rows: 3,
        cols: 5,
        dtype: DType::U8,
        endian: Endian::Little,
        column_major: false,
        scaling: Scaling::raw(DType::U8),
        ..Default::default()
    };
    let cm_3x5 = MapDef {
        id: "cm_3x5".into(),
        address: 0xE0,
        rows: 3,
        cols: 5,
        dtype: DType::U8,
        endian: Endian::Little,
        column_major: true,
        scaling: Scaling::raw(DType::U8),
        ..Default::default()
    };

    assert_eq!(extract_raw_matrix_from_bytes(&rom, &rm_3x4).unwrap(), expected_3x4);
    assert_eq!(extract_raw_matrix_from_bytes(&rom, &cm_3x4).unwrap(), expected_3x4);
    assert_eq!(extract_raw_matrix_from_bytes(&rom, &rm_3x5).unwrap(), expected_3x5);
    assert_eq!(extract_raw_matrix_from_bytes(&rom, &cm_3x5).unwrap(), expected_3x5);

    // Logical cell (1, 3) -> value 8 must map to distinct byte offsets in row-major vs col-major.
    assert_eq!(cell_byte_offset(&rm_3x4, 1, 3, 1), 0x20 + 7);
    assert_eq!(cell_byte_offset(&cm_3x4, 1, 3, 2), 0x60 + (3 * 3 + 1) * 2);
}

#[test]
fn axis_sequence_classification_preserves_display_and_rejects_invalid_interpolation() {
    assert_eq!(validate_strict_ascending_slice(&[100.0, 200.0, 300.0]), Ok(()));
    assert_eq!(
        validate_strict_ascending_slice(&[300.0, 200.0, 100.0]),
        Err(AxisSequenceIssue::Decreasing)
    );
    assert_eq!(
        validate_strict_ascending_slice(&[100.0, 200.0, 200.0, 400.0]),
        Err(AxisSequenceIssue::Repeated)
    );
    assert_eq!(
        validate_strict_ascending_slice(&[50.0, 50.0, 50.0]),
        Err(AxisSequenceIssue::Constant)
    );
    assert_eq!(
        validate_strict_ascending_slice(&[100.0, 400.0, 200.0, 500.0]),
        Err(AxisSequenceIssue::NonMonotonic)
    );
    assert_eq!(
        validate_strict_ascending_slice(&[500.0]),
        Err(AxisSequenceIssue::SinglePoint)
    );
    assert_eq!(
        validate_strict_ascending_slice(&[]),
        Err(AxisSequenceIssue::Empty)
    );
    assert_eq!(
        validate_strict_ascending_slice(&[1.0, f64::NAN, 3.0]),
        Err(AxisSequenceIssue::NonFinite)
    );

    let grid = vec![
        vec![1.0, 2.0, 3.0, 4.0],
        vec![5.0, 6.0, 7.0, 8.0],
        vec![9.0, 10.0, 11.0, 12.0],
    ];
    let ok = lookup_2d_map_validated(
        &[10.0, 20.0, 30.0, 40.0],
        &[1.0, 2.0, 3.0],
        &grid,
        25.0,
        2.0,
    )
    .expect("strictly ascending axes interpolate");
    assert!((ok - 6.5).abs() < 1e-12);

    // Every invalid sequence shape must be rejected without sorting or normalization.
    for bad_x in [
        vec![40.0, 30.0, 20.0, 10.0],
        vec![10.0, 20.0, 20.0, 40.0],
        vec![25.0, 25.0, 25.0, 25.0],
        vec![10.0, 40.0, 20.0, 50.0],
        vec![10.0],
        vec![],
    ] {
        let err = lookup_2d_map_validated(&bad_x, &[1.0, 2.0, 3.0], &grid, 20.0, 2.0)
            .expect_err("invalid X sequence must be rejected");
        assert!(err.contains("X axis invalid"));
    }

    // Physical non-monotonic axis breakpoints remain intact after ROM hydration.
    let mut rom = vec![0u8; 64];
    rom[0x10..0x14].copy_from_slice(&[40, 10, 30, 30]);
    let mut maps = vec![MapDef {
        id: "phys_nonmono".into(),
        address: 0x20,
        rows: 1,
        cols: 4,
        x_axis: Some(AxisDef {
            address: 0x10,
            length: 4,
            dtype: DType::U8,
            endian: Endian::Little,
            source: AxisSource::InternalPure,
            provenance: AxisProvenance::RomBacked,
            scaling: Scaling::raw(DType::U8),
            ..Default::default()
        }),
        ..Default::default()
    }];
    hydrate_maps_axes_from_rom(&mut maps, &rom);
    let x = maps[0].x_axis.as_ref().unwrap();
    assert_eq!(x.values, vec![40.0, 10.0, 30.0, 30.0]);
    assert_eq!(x.validate_interpolation_values(), Err(AxisSequenceIssue::NonMonotonic));
}

#[test]
fn axis_provenance_editability_and_offset_zero_isolation() {
    let mut rom = vec![0x77u8; 128];
    // Sentinel bytes at offset 0x00 to catch any bogus offset-0 reads.
    rom[0x00..0x08].copy_from_slice(&[0xDE, 0xAD, 0xBE, 0xEF, 0x11, 0x22, 0x33, 0x44]);

    let xdf = r#"
    <XDFFORMAT version="1.70">
      <XDFTABLE uniqueid="0x1">
        <title>Virtual + Unresolved Link</title>
        <XDFAXIS id="x">
          <EMBEDDEDDATA />
          <indexcount>4</indexcount>
        </XDFAXIS>
        <XDFAXIS id="y">
          <embedinfo type="2" linkobjid="0xMISSING" />
          <indexcount>3</indexcount>
        </XDFAXIS>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" />
        </XDFAXIS>
      </XDFTABLE>
    </XDFFORMAT>"#;
    let mut defs = parse_xdf_full(xdf).expect("parse xdf");
    hydrate_definitions_axes_from_rom(&mut defs, &rom);

    let x_virt = defs.maps[0].x_axis.as_ref().unwrap();
    assert_eq!(x_virt.provenance, AxisProvenance::Virtual);
    assert!(x_virt.values.is_empty() && x_virt.raw_values.is_empty());
    assert!(!x_virt.is_rom_editable());

    let y_missing = defs.maps[0].y_axis.as_ref().unwrap();
    assert_eq!(y_missing.provenance, AxisProvenance::Missing);
    assert!(y_missing.values.is_empty() && y_missing.raw_values.is_empty());
    assert!(!y_missing.is_rom_editable());

    // Zero-address InternalPure with unset provenance (e.g. legacy struct or partial parse)
    // must NOT be promoted to RomBacked or editable.
    let zero_unset = AxisDef {
        address: 0,
        length: 4,
        source: AxisSource::InternalPure,
        ..Default::default()
    };
    assert_eq!(zero_unset.effective_provenance(), AxisProvenance::Missing);
    assert!(!zero_unset.is_rom_editable());

    // LinkedFunction/LinkedTable marked RomBacked at offset 0 must fail safely without reading 0xDE.
    let mut map_corrupt = MapDef {
        id: "corrupt_link".into(),
        x_axis: Some(AxisDef {
            address: 0,
            length: 4,
            dtype: DType::U8,
            source: AxisSource::LinkedFunction,
            provenance: AxisProvenance::RomBacked,
            ..Default::default()
        }),
        ..Default::default()
    };
    hydrate_maps_axes_from_rom(std::slice::from_mut(&mut map_corrupt), &rom);
    let corrupted_x = map_corrupt.x_axis.as_ref().unwrap();
    assert_eq!(corrupted_x.provenance, AxisProvenance::Missing);
    assert!(corrupted_x.values.is_empty() && corrupted_x.raw_values.is_empty());
    assert!(!corrupted_x.is_rom_editable());

    // Fixed, Inferred, Unsupported, read_only RomBacked, and conversion-error RomBacked are not ROM-editable.
    let fixed = AxisDef {
        length: 3,
        values: vec![10.0, 20.0, 30.0],
        provenance: AxisProvenance::Fixed,
        ..Default::default()
    };
    let inferred = AxisDef {
        address: 0x20,
        length: 3,
        values: vec![10.0, 20.0, 30.0],
        provenance: AxisProvenance::Inferred,
        ..Default::default()
    };
    let unsupported = AxisDef {
        address: 0x20,
        length: 3,
        provenance: AxisProvenance::Unsupported,
        ..Default::default()
    };
    let ro_rom = AxisDef {
        address: 0x20,
        length: 3,
        source: AxisSource::InternalPure,
        provenance: AxisProvenance::RomBacked,
        read_only: true,
        ..Default::default()
    };
    let err_rom = AxisDef {
        address: 0x20,
        length: 3,
        source: AxisSource::InternalPure,
        provenance: AxisProvenance::RomBacked,
        conversion_error: Some("division by zero".into()),
        ..Default::default()
    };
    let ok_rom = AxisDef {
        address: 0x20,
        length: 3,
        source: AxisSource::InternalPure,
        provenance: AxisProvenance::RomBacked,
        ..Default::default()
    };

    assert!(!fixed.is_rom_editable());
    assert!(!inferred.is_rom_editable());
    assert!(!unsupported.is_rom_editable());
    assert!(!ro_rom.is_rom_editable());
    assert!(!err_rom.is_rom_editable());
    assert!(ok_rom.is_rom_editable());
}

#[test]
fn axis_address_zero_internal_pure_and_oob_safety_remediation() {
    use kivi_defs::model::Definitions;
    use kivi_defs::xdf_export::export_xdf_definitions;

    // Distinct sentinel bytes at 0x00..0x08 to detect any accidental offset-0 read.
    let mut rom = vec![0x77u8; 128];
    rom[0x00..0x08].copy_from_slice(&[0xDE, 0xAD, 0xBE, 0xEF, 0x11, 0x22, 0x33, 0x44]);
    rom[0x30..0x34].copy_from_slice(&[10, 20, 30, 40]);

    // 1. Dangerous combination: address=0, source=InternalPure, explicit provenance=RomBacked (empty values).
    let dangerous_empty = AxisDef {
        address: 0,
        length: 4,
        dtype: DType::U8,
        endian: Endian::Little,
        source: AxisSource::InternalPure,
        provenance: AxisProvenance::RomBacked,
        scaling: Scaling::raw(DType::U8),
        ..Default::default()
    };
    assert_eq!(dangerous_empty.effective_provenance(), AxisProvenance::Missing);
    assert!(!dangerous_empty.is_rom_readable());
    assert!(!dangerous_empty.is_rom_editable());

    // 2. Dangerous combination with pre-populated definition values preserves values cleanly without reading byte 0.
    let dangerous_with_vals = AxisDef {
        values: vec![1000.0, 2000.0, 3000.0, 4000.0],
        labels: vec!["1000".into(), "2000".into(), "3000".into(), "4000".into()],
        ..dangerous_empty.clone()
    };
    assert_eq!(dangerous_with_vals.effective_provenance(), AxisProvenance::Fixed);
    assert!(!dangerous_with_vals.is_rom_readable());
    assert!(!dangerous_with_vals.is_rom_editable());

    // 3. XDF <embedinfo type="1" /> with explicit mmedaddress="0x0" must NOT parse as RomBacked InternalPure.
    let xdf_zero_embed = r#"
    <XDFFORMAT version="1.70">
      <XDFTABLE uniqueid="0x1">
        <title>Addr Zero Embedinfo</title>
        <XDFAXIS id="x">
          <embedinfo type="1" />
          <EMBEDDEDDATA mmedaddress="0x0" mmedelementsizebits="8" mmedcolcount="4" />
          <indexcount>4</indexcount>
        </XDFAXIS>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="8" mmedrowcount="1" mmedcolcount="4" />
        </XDFAXIS>
      </XDFTABLE>
    </XDFFORMAT>"#;
    let parsed_zero = parse_xdf_full(xdf_zero_embed).expect("parse zero embed xdf");
    let parsed_x = parsed_zero.maps[0].x_axis.as_ref().unwrap();
    assert_ne!(parsed_x.effective_provenance(), AxisProvenance::RomBacked);
    assert!(!parsed_x.is_rom_editable());

    let mut test_maps = vec![
        MapDef {
            id: "danger_empty".into(),
            address: 0x40,
            rows: 1,
            cols: 4,
            x_axis: Some(dangerous_empty),
            y_axis: Some(dangerous_with_vals),
            ..Default::default()
        },
        MapDef {
            id: "other_zero_cases".into(),
            address: 0x50,
            rows: 1,
            cols: 3,
            x_axis: Some(AxisDef {
                address: 0,
                length: 3,
                dtype: DType::U8,
                source: AxisSource::External,
                provenance: AxisProvenance::Inferred,
                scaling: Scaling::raw(DType::U8),
                ..Default::default()
            }),
            y_axis: Some(AxisDef {
                address: 0,
                length: 1,
                dtype: DType::U8,
                source: AxisSource::InternalPure,
                provenance: AxisProvenance::Missing,
                scaling: Scaling::raw(DType::U8),
                ..Default::default()
            }),
            ..Default::default()
        },
    ];
    hydrate_maps_axes_from_rom(&mut test_maps, &rom);

    let h_empty = test_maps[0].x_axis.as_ref().unwrap();
    assert_eq!(h_empty.provenance, AxisProvenance::Missing);
    assert!(h_empty.values.is_empty() && h_empty.raw_values.is_empty());
    assert!(!h_empty.is_rom_editable());
    assert!(h_empty.state_reason.as_deref().unwrap_or("").contains("0x00"));

    let h_vals = test_maps[0].y_axis.as_ref().unwrap();
    assert_eq!(h_vals.provenance, AxisProvenance::Fixed);
    assert!(h_vals.raw_values.is_empty());
    assert_eq!(h_vals.values, vec![1000.0, 2000.0, 3000.0, 4000.0]);
    assert!(!h_vals.is_rom_editable());
    assert!(h_vals.state_reason.as_deref().unwrap_or("").contains("0x00"));

    let h_inf = test_maps[1].x_axis.as_ref().unwrap();
    assert_eq!(h_inf.provenance, AxisProvenance::Inferred);
    assert!(h_inf.raw_values.is_empty());
    assert!(!h_inf.is_rom_editable());

    let h_miss = test_maps[1].y_axis.as_ref().unwrap();
    assert_eq!(h_miss.provenance, AxisProvenance::Missing);
    assert!(h_miss.raw_values.is_empty());
    assert!(!h_miss.is_rom_editable());

    // Exporting XDF must NOT emit <embedinfo type="1" /> or mmedaddress="0x0" for address-zero axes.
    let exported = export_xdf_definitions(
        &Definitions {
            maps: vec![test_maps[0].clone()],
            ..Default::default()
        },
        "Zero Safety Export",
    );
    assert!(!exported.contains("<embedinfo type=\"1\" />"));
    assert!(!exported.contains("mmedaddress=\"0x0\""));

    // Exporting Inferred @ 0, Unsupported @ 0x1100, and Inferred @ 0x1100 (Blind V3):
    // zero/unsupported never emit ROM addresses, while nonzero Inferred keeps mmedaddress
    // cleanly without becoming ROM-editable.
    let mut inf_zero_map = test_maps[1].clone();
    inf_zero_map.y_axis = Some(AxisDef {
        address: 0x1100,
        length: 3,
        dtype: DType::U8,
        source: AxisSource::External,
        provenance: AxisProvenance::Unsupported,
        scaling: Scaling::raw(DType::U8),
        ..Default::default()
    });
    let exported_zero_inf_and_unsup = export_xdf_definitions(
        &Definitions {
            maps: vec![inf_zero_map],
            ..Default::default()
        },
        "Zero Inferred and Unsupported Export",
    );
    assert!(!exported_zero_inf_and_unsup.contains("<embedinfo type=\"1\" />"));
    assert!(!exported_zero_inf_and_unsup.contains("mmedaddress=\"0x0\""));
    assert!(!exported_zero_inf_and_unsup.contains("mmedaddress=\"0x1100\""));

    let inf_nonzero = AxisDef {
        address: 0x1100,
        length: 4,
        dtype: DType::U16,
        endian: Endian::Little,
        values: vec![1000.0, 2000.0, 3000.0, 4000.0],
        source: AxisSource::External,
        provenance: AxisProvenance::Inferred,
        scaling: Scaling::raw(DType::U16),
        ..Default::default()
    };
    assert!(!inf_nonzero.is_rom_editable());
    let exported_inf_nonzero = export_xdf_definitions(
        &Definitions {
            maps: vec![MapDef {
                id: "inf_nonzero".into(),
                address: 0x1200,
                rows: 1,
                cols: 4,
                x_axis: Some(inf_nonzero),
                ..Default::default()
            }],
            ..Default::default()
        },
        "Nonzero Inferred Blind Export",
    );
    assert!(exported_inf_nonzero.contains("mmedaddress=\"0x1100\""));

    // OOB ROM-backed cases (C.3): addr == rom.len(), addr > rom.len(), partial tail, and recovery.
    let mut oob_maps = vec![
        MapDef {
            id: "oob_eq".into(),
            address: 0x40,
            rows: 1,
            cols: 2,
            x_axis: Some(AxisDef {
                address: rom.len(),
                length: 2,
                dtype: DType::U8,
                source: AxisSource::InternalPure,
                provenance: AxisProvenance::RomBacked,
                ..Default::default()
            }),
            ..Default::default()
        },
        MapDef {
            id: "oob_gt".into(),
            address: 0x40,
            rows: 1,
            cols: 2,
            x_axis: Some(AxisDef {
                address: rom.len() + 32,
                length: 2,
                dtype: DType::U8,
                source: AxisSource::InternalPure,
                provenance: AxisProvenance::RomBacked,
                ..Default::default()
            }),
            ..Default::default()
        },
        MapDef {
            id: "oob_partial".into(),
            address: 0x40,
            rows: 1,
            cols: 4,
            x_axis: Some(AxisDef {
                address: rom.len() - 2,
                length: 4,
                dtype: DType::U8,
                source: AxisSource::InternalPure,
                provenance: AxisProvenance::RomBacked,
                ..Default::default()
            }),
            ..Default::default()
        },
    ];
    hydrate_maps_axes_from_rom(&mut oob_maps, &rom);
    for m in &oob_maps {
        let ax = m.x_axis.as_ref().unwrap();
        assert_eq!(ax.provenance, AxisProvenance::RomBacked);
        assert!(ax.state_reason.is_some());
        assert!(!ax.is_rom_editable());
        assert!(!ax.is_rom_editable_for_len(rom.len()));
    }

    // Recovery after loading a valid larger ROM containing all OOB breakpoints.
    let mut larger_rom = vec![0u8; 512];
    for i in 0..8usize {
        larger_rom[126 + i] = (i as u8 + 1) * 10;
        larger_rom[160 + i] = (i as u8 + 1) * 20;
    }
    hydrate_maps_axes_from_rom(&mut oob_maps, &larger_rom);
    for m in &oob_maps {
        let ax = m.x_axis.as_ref().unwrap();
        assert_eq!(ax.provenance, AxisProvenance::RomBacked);
        assert!(ax.state_reason.is_none());
        assert!(ax.is_rom_editable());
        assert!(ax.is_rom_editable_for_len(larger_rom.len()));
        assert!(!ax.values.is_empty());
    }
}
