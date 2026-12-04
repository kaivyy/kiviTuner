//! Application-path tests for the strict physical XDF axis breakpoint policy.
//!
//! Verifies that `interpolate_map_at_inner` uses **engineering coordinates**
//! when both axes carry finite strictly ascending breakpoints, and rejects
//! missing, virtual, display-only, constant, or descending axes instead of
//! silently falling back to cell indices. Explicit index-space queries use
//! `interpolate_map_at_index_inner`.

use kivituner::commands::{
    interpolate_map_at_index_inner, interpolate_map_at_inner, load_bin_data_inner,
    parse_xdf_content_inner,
};
use kivituner::AppState;

/// Builds an XDF whose x and y axes have `(index, value)` `<LABEL>` entries.
fn xdf_with_labels(
    x_labels: &[(usize, &str)],
    y_labels: &[(usize, &str)],
    x_indexcount: usize,
) -> String {
    let mut x_xml = String::new();
    for (i, v) in x_labels {
        x_xml.push_str(&format!(r#"<LABEL index="{}" value="{}" />"#, i, v));
    }
    let mut y_xml = String::new();
    for (i, v) in y_labels {
        y_xml.push_str(&format!(r#"<LABEL index="{}" value="{}" />"#, i, v));
    }
    format!(
        r#"<?xml version="1.0"?>
<XDFFORMAT version="1.60">
  <XDFTABLE uniqueid="0x4000" flags="0x1">
    <title>Fuel Map</title>
    <XDFAXIS id="x">
      <EMBEDDEDDATA mmedelementsizebits="16" mmedmajorstridebits="0" />
      <indexcount>{}</indexcount>
      <units>rpm</units>
      {}
      <MATH equation="X"><VAR id="X"/></MATH>
    </XDFAXIS>
    <XDFAXIS id="y">
      <EMBEDDEDDATA mmedelementsizebits="16" mmedmajorstridebits="0" />
      <indexcount>3</indexcount>
      <units>load</units>
      {}
      <MATH equation="X"><VAR id="X"/></MATH>
    </XDFAXIS>
    <XDFAXIS id="z">
      <EMBEDDEDDATA mmedaddress="0x4000" mmedelementsizebits="16"
                    mmedrowcount="3" mmedcolcount="4" mmedmajorstridebits="16" />
      <indexcount>3</indexcount>
      <MATH equation="X"><VAR id="X"/></MATH>
    </XDFAXIS>
  </XDFTABLE>
</XDFFORMAT>"#,
        x_indexcount, x_xml, y_xml
    )
}

fn valid_y_labels() -> &'static [(usize, &'static str)] {
    &[(0, "10"), (1, "20"), (2, "30")]
}

fn make_rom() -> Vec<u8> {
    // 12 cells, 16-bit big-endian, row-major: 10,15,20,25 / 20,25,30,35 / 30,35,40,45
    let values: [u16; 12] = [10, 15, 20, 25, 20, 25, 30, 35, 30, 35, 40, 45];
    let mut rom = vec![0u8; 0x4000 + 24];
    for (i, v) in values.iter().enumerate() {
        let off = 0x4000 + i * 2;
        rom[off] = (v >> 8) as u8;
        rom[off + 1] = (v & 0xFF) as u8;
    }
    rom
}

fn setup(xdf: &str) -> (AppState, String) {
    let state = AppState::default();
    load_bin_data_inner(&make_rom(), &state).expect("load failed");
    let maps = parse_xdf_content_inner(xdf, &state).expect("xdf parse failed");
    assert_eq!(maps.len(), 1);
    (state, maps[0].id.clone())
}

#[test]
fn interpolation_uses_engineering_coordinates_when_breakpoints_accepted() {
    // x axis: 1000..4000 rpm at indices 0..3; y axis: 10..30 load at indices 0..2.
    let xdf = xdf_with_labels(
        &[(0, "1000"), (1, "2000"), (2, "3000"), (3, "4000")],
        valid_y_labels(),
        4,
    );
    let (state, map_id) = setup(&xdf);

    // (2000 rpm, 20 load) is (col 1, row 1) -> cell value 25.
    let exact = interpolate_map_at_inner(&map_id, 2000.0, 20.0, &state).expect("interp");
    assert_eq!(exact.value, 25.0, "2000rpm/20load must hit cell value 25");
    assert_eq!(exact.x_low, 1);
    assert_eq!(exact.x_high, 2);

    // 2500 rpm sits halfway between 2000 and 3000 -> x_t = 0.5.
    let mid = interpolate_map_at_inner(&map_id, 2500.0, 20.0, &state).expect("interp");
    assert!(
        (mid.x_t - 0.5).abs() < 1e-12,
        "x_t should be 0.5, got {}",
        mid.x_t
    );
    assert_eq!(mid.value, 27.5, "halfway between 25 and 30");

    // Missing/virtual Y axis must be rejected in physical mode rather than using 0..2 silently.
    let no_y_xdf = xdf_with_labels(
        &[(0, "1000"), (1, "2000"), (2, "3000"), (3, "4000")],
        &[],
        4,
    );
    let (no_y_state, no_y_id) = setup(&no_y_xdf);
    let no_y_err = interpolate_map_at_inner(&no_y_id, 2000.0, 1.0, &no_y_state)
        .expect_err("virtual Y axis must be rejected for physical interpolation");
    assert!(no_y_err.to_ascii_lowercase().contains("virtual") || no_y_err.contains("Y"));

    // Explicit index-space query remains separate and functional.
    let idx_res =
        interpolate_map_at_index_inner(&no_y_id, 1.0, 1.0, &no_y_state).expect("explicit index");
    assert_eq!(idx_res.value, 25.0);
}

#[test]
fn interpolation_rejects_display_labels_without_silent_index_fallback() {
    // "On"/"Off" is a display label, not a strictly ascending physical breakpoint sequence.
    let xdf = xdf_with_labels(&[(0, "On"), (1, "Off")], valid_y_labels(), 4);
    let (state, map_id) = setup(&xdf);

    let err = interpolate_map_at_inner(&map_id, 1.0, 20.0, &state)
        .expect_err("display labels must reject physical interpolation");
    assert!(err.contains("Interpolation disabled") || err.contains("X"));

    // Explicit index-space interpolation remains separately addressable.
    let idx = interpolate_map_at_index_inner(&map_id, 1.0, 1.0, &state).expect("index interp");
    assert_eq!(idx.value, 25.0);
    assert_eq!(idx.x_low, 1);
}

#[test]
fn interpolation_rejects_constant_placeholder_labels() {
    // Real-world placeholder: every label is "0".
    let xdf = xdf_with_labels(
        &[(0, "0"), (1, "0"), (2, "0"), (3, "0")],
        valid_y_labels(),
        4,
    );
    let (state, map_id) = setup(&xdf);

    let err = interpolate_map_at_inner(&map_id, 0.0, 20.0, &state)
        .expect_err("constant axis must be rejected");
    assert!(err.to_ascii_lowercase().contains("constant"));
}

#[test]
fn descending_axis_is_rejected_without_index_fallback() {
    // Decreasing breakpoints must be rejected explicitly rather than silently falling back to 0..3.
    let xdf = xdf_with_labels(
        &[(0, "4000"), (1, "3000"), (2, "2000"), (3, "1000")],
        valid_y_labels(),
        4,
    );
    let (state, map_id) = setup(&xdf);

    let err = interpolate_map_at_inner(&map_id, 2500.0, 20.0, &state)
        .expect_err("decreasing axis must reject physical interpolation");
    assert!(err.to_ascii_lowercase().contains("decreasing"));

    let idx = interpolate_map_at_index_inner(&map_id, 1.0, 1.0, &state).expect("index interp");
    assert_eq!(idx.x_low, 1);
    assert_eq!(idx.value, 25.0);
}

#[test]
fn interpolation_does_not_mutate_rom_or_definitions_with_breakpoints() {
    let xdf = xdf_with_labels(
        &[(0, "1000"), (1, "2000"), (2, "3000"), (3, "4000")],
        valid_y_labels(),
        4,
    );
    let (state, map_id) = setup(&xdf);

    let rom_before = {
        let g = state.memory.lock().unwrap();
        g.as_ref().unwrap().hashes().clone()
    };
    let maps_before = {
        let g = state.maps.lock().unwrap();
        g.clone()
    };

    let _ = interpolate_map_at_inner(&map_id, 2750.0, 25.0, &state).expect("interp");

    let rom_after = {
        let g = state.memory.lock().unwrap();
        g.as_ref().unwrap().hashes().clone()
    };
    let maps_after = {
        let g = state.maps.lock().unwrap();
        g.clone()
    };

    assert_eq!(rom_before, rom_after, "ROM must not mutate");
    assert_eq!(maps_before, maps_after, "definitions must not mutate");
}
