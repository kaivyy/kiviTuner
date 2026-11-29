use kivi_defs::ast::{eval_calibration_equation, eval_equation_with_context, EvalContext};
use kivi_defs::xdf::{definitions_to_workspace_maps, maps_to_definitions, parse_xdf_full};
use kivi_defs::xdf_export::export_xdf_definitions;

#[test]
fn log_is_natural_log_and_log10_is_base10() {
    let e = std::f64::consts::E;
    let ln_e = eval_calibration_equation("LOG(E)", 0.0).unwrap();
    assert!((ln_e - 1.0).abs() < 1e-12, "LOG(E) expected 1.0, got {ln_e}");

    let ln_e2 = eval_calibration_equation("LOG(X)", e * e).unwrap();
    assert!((ln_e2 - 2.0).abs() < 1e-12, "LOG(E^2) expected 2.0, got {ln_e2}");

    let log_base10 = eval_calibration_equation("LOG(100, 10)", 0.0).unwrap();
    assert!((log_base10 - 2.0).abs() < 1e-12);

    let log10_v = eval_calibration_equation("LOG10(100)", 0.0).unwrap();
    assert!((log10_v - 2.0).abs() < 1e-12);
}

#[test]
fn sqr_and_true_false_literals_work() {
    assert!((eval_calibration_equation("SQR(5)", 0.0).unwrap() - 25.0).abs() < 1e-12);
    assert!((eval_calibration_equation("SQRT(25)", 0.0).unwrap() - 5.0).abs() < 1e-12);
    assert_eq!(eval_calibration_equation("TRUE", 0.0).unwrap(), 1.0);
    assert_eq!(eval_calibration_equation("FALSE", 0.0).unwrap(), 0.0);
    assert_eq!(
        eval_calibration_equation("IF(TRUE; SQR(3); FALSE)", 0.0).unwrap(),
        9.0
    );
}

#[test]
fn address_4arg_reads_rom_and_0arg_returns_cell_address() {
    let ctx = EvalContext {
        row: 0,
        col: 0,
        rows: 1,
        cols: 1,
        cell_address: 0x1234,
        base_offset: 0x100,
        eval_depth: 0,
        vars: None,
        cell_reader: None,
        rom_reader: Some(&|addr, bits, lsb, signed| {
            // Confirm 4-arg ADDRESS offsets by base_offset (0x100) and forwards flags faithfully
            match (addr, bits, lsb, signed) {
                (0x110, 16, true, false) => Ok(4660.0),
                (0x110, 16, false, true) => Ok(-120.0),
                other => Err(format!("unexpected rom_reader call: {other:?}")),
            }
        }),
        that_reader: None,
    };
    assert_eq!(
        eval_equation_with_context("ADDRESS()", 0.0, &ctx).unwrap(),
        0x1234 as f64
    );
    assert_eq!(
        eval_equation_with_context("ADDRESS(0x10; 16; TRUE; FALSE)", 0.0, &ctx).unwrap(),
        4660.0
    );
    assert_eq!(
        eval_equation_with_context("ADDRESS(0x10; 16; FALSE; TRUE)", 0.0, &ctx).unwrap(),
        -120.0
    );
}

#[test]
fn that_resolves_linked_table_and_enforces_depth_limit() {
    let ok_ctx = EvalContext {
        row: 0,
        col: 0,
        rows: 2,
        cols: 2,
        cell_address: 0,
        base_offset: 0,
        eval_depth: 0,
        vars: None,
        cell_reader: None,
        rom_reader: None,
        that_reader: Some(&|uid, r, c, precalc, depth| {
            assert_eq!(depth, 1);
            match (uid, r, c, precalc) {
                ("0x200", 0, 1, false) => Ok(42.5),
                ("512", 1, 0, true) => Ok(100.0),
                other => Err(format!("unexpected that_reader: {other:?}")),
            }
        }),
    };
    assert_eq!(
        eval_equation_with_context(r#"THAT("0x200"; 0; 1; FALSE)"#, 0.0, &ok_ctx).unwrap(),
        42.5
    );
    assert_eq!(
        eval_equation_with_context("THAT(512; 1; 0; TRUE)", 0.0, &ok_ctx).unwrap(),
        100.0
    );

    let deep_ctx = EvalContext {
        eval_depth: 8,
        that_reader: ok_ctx.that_reader,
        ..Default::default()
    };
    let err = eval_equation_with_context(r#"THAT("0x200"; 0; 1; FALSE)"#, 0.0, &deep_ctx)
        .unwrap_err();
    assert!(err.to_lowercase().contains("depth") || err.to_lowercase().contains("recurs"));
}

#[test]
fn parses_var_on_constant_and_function_and_exports_sizebits() {
    let xdf = r#"<?xml version="1.0" encoding="utf-8"?>
<XDFFORMAT version="1.70">
  <XDFHEADER>
    <deftitle>VAR Parity</deftitle>
  </XDFHEADER>
  <XDFCONSTANT uniqueid="0x100">
    <title>Scaled Constant</title>
    <EMBEDDEDDATA mmedaddress="0x10" mmedelementsizebits="8" />
    <MATH equation="X * K">
      <VAR id="K" type="address" address="0x40" sizeinbits="16" flags="0x02" />
    </MATH>
  </XDFCONSTANT>
  <XDFFUNCTION uniqueid="0x101">
    <title>Linked Curve</title>
    <XDFAXIS id="x">
      <EMBEDDEDDATA mmedaddress="0x20" mmedelementsizebits="8" mmedcolcount="2" />
      <indexcount>2</indexcount>
      <MATH equation="X + S">
        <VAR id="S" type="link" linkid="0x100" />
      </MATH>
    </XDFAXIS>
    <XDFAXIS id="y">
      <EMBEDDEDDATA mmedaddress="0x30" mmedelementsizebits="8" mmedcolcount="2" />
      <indexcount>2</indexcount>
      <MATH equation="X"><VAR id="X" /></MATH>
    </XDFAXIS>
  </XDFFUNCTION>
</XDFFORMAT>"#;

    let defs = parse_xdf_full(xdf).expect("parse xdf");
    assert_eq!(defs.constants.len(), 1);
    assert_eq!(defs.constants[0].math_vars.len(), 1);
    assert_eq!(defs.constants[0].math_vars[0].id, "K");
    assert_eq!(defs.constants[0].math_vars[0].size_bits, 16);

    assert_eq!(defs.functions.len(), 1);
    assert_eq!(defs.functions[0].x_axis.math_vars.len(), 1);
    assert_eq!(defs.functions[0].x_axis.math_vars[0].id, "S");
    assert_eq!(defs.functions[0].x_axis.math_vars[0].kind, "link");

    let ws = definitions_to_workspace_maps(&defs);
    assert_eq!(ws[0].math_vars.len(), 1);
    let roundtrip_defs = maps_to_definitions(ws);
    assert_eq!(roundtrip_defs.constants[0].math_vars.len(), 1);

    let exported = export_xdf_definitions(&defs, "VAR Parity");
    assert!(
        exported.contains(r#"sizebits="16""#),
        "exported XDF should emit sizebits=\"16\", got:\n{exported}"
    );
    let reparsed = parse_xdf_full(&exported).expect("reparse exported xdf");
    assert_eq!(reparsed.constants[0].math_vars[0].size_bits, 16);
    assert_eq!(reparsed.functions[0].x_axis.math_vars[0].id, "S");
}
