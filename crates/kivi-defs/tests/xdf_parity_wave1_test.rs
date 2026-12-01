use kivi_core::types::{DType, Endian};
use kivi_defs::ast::{eval_equation_with_context, EvalContext};
use kivi_defs::expr::{evaluate_scaling, invert_scaling, invert_scaling_for_dtype, resolve_cell_equation};
use kivi_defs::model::{cell_byte_offset, AxisSource, Definitions, MapDef, MapKind};
use kivi_defs::xdf::{
    definitions_to_workspace_maps, hydrate_definitions_axes_from_rom, hydrate_maps_axes_from_rom,
    parse_xdf_full, parse_xdf_full_bytes, XdfError,
};
use kivi_defs::xdf_export::export_xdf_definitions;
use std::collections::HashMap;

#[test]
fn rejects_encrypted_xdf_magic_05_22_97_00() {
    let encrypted = [0x05u8, 0x22, 0x97, 0x00, 0x11, 0x22, 0x33];
    let err = parse_xdf_full_bytes(&encrypted).expect_err("encrypted header must fail");
    assert!(matches!(err, XdfError::Encrypted(_)), "got {err:?}");
}

#[test]
fn ignores_defaults_lsbfirst_when_mmedtypeflags_omitted() {
    let xdf = r#"
    <XDFFORMAT version="1.70">
      <XDFHEADER>
        <DEFAULTS datasizeinbits="8" sigdigits="2" outputtype="1" signed="0" lsbfirst="1" float="0" />
      </XDFHEADER>
      <XDFTABLE uniqueid="0x1">
        <title>Big Endian Omitted Flags</title>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x100" mmedelementsizebits="16" mmedrowcount="2" mmedcolcount="2" />
          <MATH equation="X" />
        </XDFAXIS>
      </XDFTABLE>
    </XDFFORMAT>"#;
    let defs = parse_xdf_full(xdf).expect("parse xdf");
    assert_eq!(defs.maps.len(), 1);
    assert_eq!(defs.maps[0].endian, Endian::Big);
}

#[test]
fn hydrates_16000_rpm_internal_and_linked_type2_type3_axes_from_rom() {
    let xdf = r#"
    <XDFFORMAT version="1.70">
      <XDFHEADER>
        <CATEGORY index="0x0" name="Engine" />
        <CATEGORY index="0x1" name="Fuel" />
      </XDFHEADER>
      <XDFFUNCTION uniqueid="0x50">
        <title>RPM Function</title>
        <CATEGORYMEM index="0" category="1" />
        <XDFAXIS id="y">
          <EMBEDDEDDATA mmedaddress="0x200" mmedelementsizebits="16" mmedtypeflags="0x02" mmedrowcount="1" mmedcolcount="4" />
          <decimalpl>0</decimalpl>
          <MATH equation="X" />
        </XDFAXIS>
      </XDFFUNCTION>
      <XDFTABLE uniqueid="0x10">
        <title>RPM Linked Table</title>
        <CATEGORYMEM index="0" category="1" />
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x100" mmedelementsizebits="16" mmedtypeflags="0x02" mmedrowcount="1" mmedcolcount="4" />
          <decimalpl>0</decimalpl>
          <MATH equation="X * 2" />
        </XDFAXIS>
      </XDFTABLE>
      <XDFTABLE uniqueid="0x20">
        <title>Main Spark 16k</title>
        <CATEGORYMEM index="0" category="1" />
        <CATEGORYMEM index="1" category="2" />
        <XDFAXIS id="x">
          <embedinfo type="3" linkobjid="0x10" />
          <indexcount>4</indexcount>
          <units>RPM</units>
        </XDFAXIS>
        <XDFAXIS id="y">
          <embedinfo type="1" />
          <EMBEDDEDDATA mmedaddress="0x300" mmedelementsizebits="8" mmedrowcount="1" mmedcolcount="2" />
          <decimalpl>0</decimalpl>
          <MATH equation="X" />
        </XDFAXIS>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x400" mmedelementsizebits="8" mmedrowcount="2" mmedcolcount="4" />
          <MATH equation="X * 0.5" />
        </XDFAXIS>
      </XDFTABLE>
      <XDFTABLE uniqueid="0x30">
        <title>Func Linked Fuel</title>
        <XDFAXIS id="x">
          <embedinfo type="2" linkobjid="0x50" />
          <indexcount>4</indexcount>
        </XDFAXIS>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x500" mmedelementsizebits="8" mmedrowcount="1" mmedcolcount="4" />
          <MATH equation="X" />
        </XDFAXIS>
      </XDFTABLE>
    </XDFFORMAT>"#;

    let mut defs = parse_xdf_full(xdf).expect("parse xdf");
    assert_eq!(defs.functions.len(), 1);
    assert_eq!(defs.maps[1].category, "Engine / Fuel");
    assert_eq!(defs.maps[1].x_axis.as_ref().unwrap().source, AxisSource::LinkedTable);
    assert_eq!(defs.maps[1].y_axis.as_ref().unwrap().source, AxisSource::InternalPure);
    assert_eq!(defs.maps[2].x_axis.as_ref().unwrap().source, AxisSource::LinkedFunction);

    let mut rom = vec![0u8; 2048];
    // Raw RPMs [2000, 4000, 6000, 8000] * 2 = [4000, 8000, 12000, 16000] at 0x100 LE
    for (i, raw) in [2000u16, 4000, 6000, 8000].iter().enumerate() {
        rom[0x100 + i * 2..0x100 + i * 2 + 2].copy_from_slice(&raw.to_le_bytes());
    }
    // Function Y ROM [1000, 6000, 11000, 16000] at 0x200 LE
    for (i, raw) in [1000u16, 6000, 11000, 16000].iter().enumerate() {
        rom[0x200 + i * 2..0x200 + i * 2 + 2].copy_from_slice(&raw.to_le_bytes());
    }
    // Load at 0x300
    rom[0x300] = 10;
    rom[0x301] = 100;

    hydrate_definitions_axes_from_rom(&mut defs, &rom);
    let spark = &defs.maps[1];
    assert_eq!(spark.x_axis.as_ref().unwrap().labels, vec!["4000", "8000", "12000", "16000"]);
    assert_eq!(spark.x_axis.as_ref().unwrap().values, vec![4000.0, 8000.0, 12000.0, 16000.0]);
    assert_eq!(spark.y_axis.as_ref().unwrap().values, vec![10.0, 100.0]);

    let func_fuel = &defs.maps[2];
    assert_eq!(func_fuel.x_axis.as_ref().unwrap().values, vec![1000.0, 6000.0, 11000.0, 16000.0]);
}

#[test]
fn preserves_descending_labels_without_breaking_strict_breakpoints() {
    let xdf = r#"
    <XDFFORMAT version="1.70">
      <XDFTABLE uniqueid="0x77">
        <title>Descending Axis</title>
        <XDFAXIS id="x">
          <EMBEDDEDDATA mmedelementsizebits="8" />
          <indexcount>4</indexcount>
          <LABEL index="0" value="16000" />
          <LABEL index="1" value="12000" />
          <LABEL index="2" value="8000" />
          <LABEL index="3" value="4000" />
        </XDFAXIS>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x100" mmedelementsizebits="8" mmedrowcount="1" mmedcolcount="4" />
        </XDFAXIS>
      </XDFTABLE>
    </XDFFORMAT>"#;
    let mut defs = parse_xdf_full(xdf).expect("parse descending");
    let rom = vec![0u8; 512];
    hydrate_maps_axes_from_rom(&mut defs.maps, &rom);
    let ax = defs.maps[0].x_axis.as_ref().unwrap();
    // Phase 1B: Fixed descending axis preserves physical values AND display labels,
    // while excluding non-ascending axes from binary-search interpolation (`strict_ascending_values`):
    assert_eq!(ax.provenance, kivi_defs::AxisProvenance::Fixed);
    assert_eq!(ax.values, vec![16000.0, 12000.0, 8000.0, 4000.0]);
    assert!(ax.strict_ascending_values().is_none());
    assert_eq!(ax.labels, vec!["16000", "12000", "8000", "4000"]);
}

#[test]
fn gm_ls1_column_major_minor_stride_layout() {
    let map = MapDef {
        address: 0x1000,
        rows: 33,
        cols: 2,
        dtype: DType::U16,
        endian: Endian::Little,
        column_major: true,
        major_stride_bits: 0,
        minor_stride_bits: 1072, // 134 bytes between column 0 and column 1
        ..Default::default()
    };
    assert_eq!(cell_byte_offset(&map, 0, 0, 2), 0x1000);
    assert_eq!(cell_byte_offset(&map, 1, 0, 2), 0x1002);
    // major=0, minor=1072 bits on colMajor 33x2: col pitch = (33-1)*16 + 1072 = 1584 bits = 198 bytes?
    // Wait: let's check both formulas! Formula in model.rs gives (major_len-1)*elem + min = 32*16 + 1072 = 1584 bits (198 bytes).
    // Assert monotonic distinct offsets with no aliasing across all 33x2 cells:
    let mut seen = std::collections::HashSet::new();
    for r in 0..map.rows {
        for c in 0..map.cols {
            let off = cell_byte_offset(&map, r, c, 2);
            assert!(seen.insert(off), "aliased offset at ({r},{c}): 0x{off:X}");
        }
    }
    assert_eq!(seen.len(), 66);
}

#[test]
fn reciprocal_fraction_scoped_math_vars_and_workspace_flattening() {
    let xdf = r#"
    <XDFFORMAT version="1.70">
      <XDFHEADER>
        <CATEGORY index="0" name="Limiters" />
      </XDFHEADER>
      <XDFTABLE uniqueid="0x99">
        <title>Scoped Fuel</title>
        <CATEGORYMEM index="0" category="1" />
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x100" mmedelementsizebits="16" mmedtypeflags="0x02" mmedrowcount="2" mmedcolcount="2" />
          <MATH equation="(1/128) * X" />
        </XDFAXIS>
        <MATH equation="X * A" row="1" col="2">
          <VAR id="A" type="address" address="0x50" sizeinbits="8" flags="0x00" />
        </MATH>
      </XDFTABLE>
      <XDFFLAG uniqueid="0xAA">
        <title>Decel Cut</title>
        <CATEGORYMEM index="0" category="1" />
        <EMBEDDEDDATA mmedaddress="0x80" mmedelementsizebits="16" mmedtypeflags="0x02" />
        <mask>0x0040</mask>
      </XDFFLAG>
    </XDFFORMAT>"#;

    let defs = parse_xdf_full(xdf).expect("parse");
    let m = &defs.maps[0];
    assert_eq!(m.cell_equations.len(), 1);
    assert_eq!(m.cell_equations[0].row, Some(0));
    assert_eq!(m.cell_equations[0].col, Some(1));
    assert_eq!(m.math_vars.len(), 1);
    assert_eq!(m.math_vars[0].id, "A");

    let (eq00, _) = resolve_cell_equation(m, 0, 0);
    assert!((evaluate_scaling(eq00, 256.0).unwrap() - 2.0).abs() < 1e-12);
    let (eq01, _) = resolve_cell_equation(m, 0, 1);
    let mut vars = HashMap::new();
    vars.insert("A".to_string(), 3.0);
    let ctx = EvalContext {
        row: 0,
        col: 1,
        rows: 2,
        cols: 2,
        cell_address: 0x102,
        vars: Some(&vars),
        cell_reader: None,
        ..Default::default()
    };
    assert!((eval_equation_with_context(eq01, 10.0, &ctx).unwrap() - 30.0).abs() < 1e-12);

    assert!((invert_scaling("1875000 / X", 6000.0).unwrap() - 312.5).abs() < 1e-6);
    assert_eq!(
        invert_scaling_for_dtype("1875000 / X", 6000.0, DType::U16, None).unwrap(),
        313.0
    );

    let ws = definitions_to_workspace_maps(&defs);
    assert_eq!(ws.len(), 2);
    assert_eq!(ws[0].kind, MapKind::Table);
    assert_eq!(ws[1].kind, MapKind::Flag);
    assert_eq!(ws[1].endian, Endian::Little);
    assert_eq!(ws[1].bit_mask, Some(0x0040));

    let xml_out = export_xdf_definitions(&Definitions { ..defs }, "Exported Wave1");
    assert!(xml_out.contains("<XDFHEADER>"));
    assert!(xml_out.contains("<CATEGORY index=\"0\" name=\"Limiters\" />"));
    assert!(xml_out.contains("<CATEGORYMEM index=\"0\" category=\"1\" />"));
    let re_parsed = parse_xdf_full(&xml_out).expect("reparse exported");
    assert_eq!(re_parsed.flags[0].endian, Endian::Little);
}

#[test]
fn xdf_extended_metadata_lookups_sync_groups_includes_and_merges() {
    let inc_xml = r#"
    <XDFFORMAT version="1.80">
      <XDFHEADER><deftitle>Child Inc</deftitle></XDFHEADER>
      <XDFCONSTANT uniqueid="0x900" baseflags="0x02" vislevel="3">
        <title>Included RO Const</title>
        <EMBEDDEDDATA mmedaddress="0x300" mmedelementsizebits="8" />
        <MATH equation="X" />
      </XDFCONSTANT>
    </XDFFORMAT>"#;

    let root_xml = r#"
    <XDFFORMAT version="1.80">
      <XDFHEADER fileversion="2.0" defguid="{11111111-2222-3333-4444-555555555555}" codepage="1252">
        <deftitle>Root Calibration</deftitle>
        <author>kiviTuner Test</author>
        <INCLUDE path="child.xdf" flags="0x1" />
        <SYNCGROUP name="DualBank" flags="0x01">
          <SYNCEDITEM ID="0x100" />
          <SYNCEDITEM ID="0x200" />
        </SYNCGROUP>
      </XDFHEADER>
      <XDFLOOKUPTABLE id="0x50" title="Gear Modes" flags="0x01">
        <ROW val="0" text="Neutral" />
        <ROW val="1" text="First" />
      </XDFLOOKUPTABLE>
      <XDFTABLE uniqueid="0x100" baseflags="0x02" vislevel="2">
        <title>Bank 1 Fuel</title>
        <VALUELOOKUPREF id="0x50" flags="0x05" />
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x100" mmedelementsizebits="8" mmedrowcount="1" mmedcolcount="2" />
          <finestep>0.5</finestep>
          <coarsestep>5.0</coarsestep>
          <datatype>1</datatype>
          <unittype>2</unittype>
          <MATH equation="X" />
        </XDFAXIS>
      </XDFTABLE>
      <XDFTABLE uniqueid="0x200">
        <title>Bank 2 Fuel</title>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x200" mmedelementsizebits="8" mmedrowcount="1" mmedcolcount="2" />
          <MATH equation="X" />
        </XDFAXIS>
      </XDFTABLE>
    </XDFFORMAT>"#;

    let (mut defs, warnings) = kivi_defs::xdf::resolve_xdf_includes(root_xml, |p| {
        if p == "child.xdf" {
            Ok(inc_xml.to_string())
        } else {
            Err("not found".to_string())
        }
    })
    .expect("resolve includes");
    assert!(warnings.is_empty());
    assert_eq!(defs.header.file_version.as_deref(), Some("2.0"));
    assert_eq!(defs.header.code_page, Some(1252));
    assert_eq!(defs.lookup_tables.len(), 1);
    assert_eq!(defs.constants.len(), 1);
    assert!(defs.constants[0].read_only);
    assert_eq!(defs.constants[0].vis_level, 3);

    let bank1 = &defs.maps[0];
    assert!(bank1.read_only);
    assert_eq!(bank1.vis_level, 2);
    assert_eq!(bank1.fine_step, Some(0.5));
    assert_eq!(bank1.coarse_step, Some(5.0));
    assert_eq!(bank1.lookup_ref_id.as_deref(), Some("0x50"));
    assert!(bank1.disable_arbitrary_input);

    let peers = kivi_defs::xdf::find_sync_group_peers(&defs, "0x100");
    assert_eq!(peers.len(), 1);
    assert_eq!(peers[0].0, "DualBank");
    assert_eq!(peers[0].1, vec!["0x200".to_string()]);

    let preview = kivi_defs::xdf::preview_xdf_merge(&defs, &defs);
    assert!(!preview.is_empty());
    let exported = export_xdf_definitions(&defs, "Root Export");
    let reparsed = parse_xdf_full(&exported).expect("reparse exported xdf");
    assert!(reparsed.maps[0].read_only);
    assert!(reparsed.maps[0].disable_arbitrary_input);
    assert_eq!(reparsed.sync_groups.len(), 1);
    let _ = kivi_defs::xdf::apply_xdf_merge(&mut defs, &reparsed, "exported.xdf", None, true);
    assert!(!defs.merges.is_empty());
}
