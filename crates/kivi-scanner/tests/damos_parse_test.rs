//! DAMOS (`.dam`) parsing — the Bosch calibration description format.
//!
//! ## Format
//!
//! DAMOS is a plain-text block language created by `ASAP2DAM`. Header directives
//! start a line with `/TAG,`; calibration objects are numbered entries that begin
//! with an index and a type tag:
//!
//! ```text
//! 225, /SRC, vpsspu_w, {Solldruckverhaeltnis}, $382342, 2, 93, 0, 3;
//! /UMP, {}, abak, {Aufteilungsfaktor Wandfilm}, $38487C, 513, 71, fak_ub_b1, 3, $FF, K;
//! ```
//!
//! `/UMP` is a map. Fields after the description:
//! `address, dimensions, ???, conversion, ???, mask, class`.
//!
//! The dimension word packs **rows in the high byte and columns in the low
//! byte**: `513 = 0x0201` is 2 rows × 1 column, `529 = 0x0211` is 2 × 17.
//!
//! ## Why this matters
//!
//! DAMOS is what Bosch and the OEM tool chain ship. It is plaintext — unlike most
//! `.kp` packs — so it can be read completely.

use kivi_core::types::{DType, Endian};
use kivi_defs::expr::eval_scaling;
use kivi_scanner::damos_parse::{parse_damos, DamosError, DamosInlineHeaderStyle};

const SAMPLE: &str = r#"*** Created by ASAP2DAM Version 6.26 ***
/EPR, {X505R24BO}, {4019.XX}, DAMPAR_03
/EAD, $810005
/PNR, {X505R24BO}
/SGB, {ME7.5}
;
1, /SPZ, A0, {Uebertragungsfunktionskoeffizient}, 1, $81609C, $81609C
/SPW, 57, -2, -0.0625, 0.06249809
/FKX, 0, 0, 0
/ABL, 0;
/UMP, {}, abak, {Aufteilungsfaktor Wandfilm bei BA}, $38487C, 513, 71, fak_ub_b1, 3, $FF, K;
/UMP, {}, adastep, {Adaptionsschritt fuer STADAP-Faktor}, $380A25, 529, 52, fak_sb_b1, 3, $FF, K;
223, /SRC, tumg, {Umgebungstemperatur}, $384885, 1, 408, 0, 3;
"#;

#[test]
fn the_header_identifies_the_ecu() {
    let doc = parse_damos(SAMPLE).expect("parse");
    assert_eq!(doc.ecu.as_deref(), Some("X505R24BO"));
}

#[test]
fn the_ecu_family_is_captured() {
    let doc = parse_damos(SAMPLE).expect("parse");
    assert_eq!(doc.family.as_deref(), Some("ME7.5"));
}

#[test]
fn the_base_address_is_decoded() {
    let doc = parse_damos(SAMPLE).expect("parse");
    assert_eq!(doc.base_address, Some(0x810005));
}

#[test]
fn two_maps_are_found() {
    let doc = parse_damos(SAMPLE).expect("parse");
    assert_eq!(doc.maps.len(), 2);
}

#[test]
fn a_map_name_and_address_are_captured() {
    let doc = parse_damos(SAMPLE).expect("parse");
    let m = &doc.maps[0];
    assert_eq!(m.name, "abak");
    assert_eq!(m.address, 0x38487C);
}

#[test]
fn the_dimension_word_is_split_into_rows_and_columns() {
    // 513 = 0x0201 -> 2 rows, 1 column
    let doc = parse_damos(SAMPLE).expect("parse");
    assert_eq!(doc.maps[0].rows, 2);
    assert_eq!(doc.maps[0].cols, 1);
    // 529 = 0x0211 -> 2 rows, 17 columns
    assert_eq!(doc.maps[1].rows, 2);
    assert_eq!(doc.maps[1].cols, 17);
}

#[test]
fn the_conversion_name_is_captured() {
    let doc = parse_damos(SAMPLE).expect("parse");
    assert_eq!(doc.maps[0].conversion, "fak_ub_b1");
}

#[test]
fn the_description_is_captured() {
    let doc = parse_damos(SAMPLE).expect("parse");
    assert!(doc.maps[0].description.contains("Wandfilm"));
}

#[test]
fn the_mask_is_decoded_from_hex() {
    let doc = parse_damos(SAMPLE).expect("parse");
    assert_eq!(doc.maps[0].mask, 0xFF);
}

// ---------------------------------------------------------------------------
// Rejection
// ---------------------------------------------------------------------------

#[test]
fn an_empty_input_is_rejected() {
    assert!(matches!(parse_damos("").unwrap_err(), DamosError::Empty));
}

#[test]
fn a_document_with_no_maps_is_reported() {
    let no_maps = "/EPR, {X}, {Y}, DAMPAR_03\n";
    assert!(matches!(
        parse_damos(no_maps).unwrap_err(),
        DamosError::NoMaps
    ));
}

#[test]
fn a_malformed_map_line_is_skipped_not_fatal() {
    let broken = SAMPLE.replace("$38487C", "$ZZZ");
    let doc = parse_damos(&broken).expect("parse");
    assert_eq!(doc.maps.len(), 1, "the good map survives");
}

#[test]
fn an_out_of_range_dimension_word_is_skipped() {
    // A word whose low byte is 0 would mean zero columns.
    let zero_cols = SAMPLE.replace(", 513, 71,", ", 512, 71,");
    let doc = parse_damos(&zero_cols).expect("parse");
    assert_eq!(doc.maps.len(), 1);
}

// ---------------------------------------------------------------------------
// Robustness
// ---------------------------------------------------------------------------

#[test]
fn a_map_with_a_single_cell_is_allowed() {
    // 257 = 0x0101 -> 1 row, 1 column.
    let single = "/UMP, {}, x, {d}, $1000, 257, 1, dez, 3, $FF, K;\n";
    let doc = parse_damos(single).expect("parse");
    assert_eq!(doc.maps[0].rows, 1);
    assert_eq!(doc.maps[0].cols, 1);
}

#[test]
fn the_characteristic_entries_are_counted_separately() {
    // /SPZ is a scalar characteristic, not a map.
    let doc = parse_damos(SAMPLE).expect("parse");
    assert_eq!(doc.characteristics.len(), 1);
    assert_eq!(doc.characteristics[0].name, "A0");
}

#[test]
fn a_characteristic_carries_its_address() {
    let doc = parse_damos(SAMPLE).expect("parse");
    assert_eq!(doc.characteristics[0].address, 0x81609C);
}

#[test]
fn parses_spz_flash_maps_curves_and_resolves_type7_and_type8_group_axes() {
    let sample = r#"
1, /SPZ, A0, {Scalar}, 1, $81588E, $81588E
/SPW, 48, -2, -0.0625, 0.06249809
/FKX, 0, 0, 0
/FKY, 0, 0, 0
/ABL, 0;
3032, /SPZ, SST_RPM, {RPM axis}, 6, $81005A, $81005A
/SPW, 0, 0, 0, 0
/FKX, 16, 0, 0
/FKY, 0, 0, 0
/ABL, 2;
3079, /SPZ, SST_LOAD, {Load axis}, 6, $810100, $810100
/SPW, 0, 0, 0, 0
/FKX, 12, 0, 0
/FKY, 0, 0, 0
/ABL, 2;
101, /SPZ, BRABEVI, {1D curve}, 2, $81B6B0, $81B6B0
/SPW, 7, 2, 0, 7110.5
/FKX, 8, 0, 0
/FKY, 0, 0, 0
/ABL, 2;
1775, /SPZ, FKKVS, {2D map with own axes}, 3, $81C05C, $81C05C
/SPW, 77, 2, 0, 1.999969
/FKX, 16, 0, 0
/FKY, 16, 0, 0
/ABL, 2;
30, /SPZ, AINTKAN, {Group curve}, 7, $818426, $818426
/SPW, 15, 1, 0, 255
/SPX, 165, 1, 0, 10200, 3032
/SPY, 0, 0, 0, 0, 0
/FKX, 0, 0, 0
/FKY, 0, 0, 0
/ABL, 2;
2072, /SPZ, KFAMAL, {Group 2D map}, 8, $810450, $810450
/SPW, 58, 1, 0, 0.9961
/SPX, 256, 1, 0, 191.3, 3079
/SPY, 165, 1, 0, 10200, 3032
/FKX, 0, 0, 0
/FKY, 0, 0, 0
/ABL, 2;
"#;
    let doc = parse_damos(sample).expect("parse spz sample");
    assert_eq!(doc.spz_objects.len(), 7);

    let fkkvs = doc.spz_objects.iter().find(|o| o.name == "FKKVS").unwrap();
    assert!(fkkvs.is_2d_map());
    assert_eq!((fkkvs.rows, fkkvs.cols, fkkvs.elem_bytes), (16, 16, 2));

    let kfamal = doc.spz_objects.iter().find(|o| o.name == "KFAMAL").unwrap();
    assert!(kfamal.is_2d_map());
    assert_eq!((kfamal.rows, kfamal.cols, kfamal.elem_bytes), (16, 12, 1));

    let brabevi = doc.spz_objects.iter().find(|o| o.name == "BRABEVI").unwrap();
    assert!(brabevi.is_1d_curve());
    assert_eq!((brabevi.rows, brabevi.cols, brabevi.elem_bytes), (0, 8, 2));

    let aintkan = doc.spz_objects.iter().find(|o| o.name == "AINTKAN").unwrap();
    assert!(aintkan.is_1d_curve());
    assert_eq!(aintkan.cols, 16);
}

#[test]
fn parses_real_audi_s4_damos_flash_maps_and_curves() {
    let Some(root) = std::env::var_os("ECU_MASTER_DB").filter(|v| !v.is_empty()) else {
        return;
    };
    let path = std::path::Path::new(&root)
        .join("02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S4_2_7TT_ME7_1_SUITE/8D0907551M-0002.dam");
    let Ok(bytes) = std::fs::read(&path) else {
        return;
    };
    let txt = String::from_utf8_lossy(&bytes);
    let doc = parse_damos(&txt).expect("parse real S4 damos");
    let flash_2d: Vec<_> = doc
        .spz_objects
        .iter()
        .filter(|o| (0x800000..=0x8FFFFF).contains(&o.address) && o.is_2d_map())
        .collect();
    let flash_1d: Vec<_> = doc
        .spz_objects
        .iter()
        .filter(|o| (0x800000..=0x8FFFFF).contains(&o.address) && o.is_1d_curve())
        .collect();
    assert!(
        flash_2d.len() >= 240,
        "expected >=240 flash 2D maps, got {}",
        flash_2d.len()
    );
    assert!(
        flash_1d.len() >= 800,
        "expected >=800 flash 1D curves, got {}",
        flash_1d.len()
    );
    let unresolved = doc
        .spz_objects
        .iter()
        .filter(|o| {
            (o.spz_kind == 7 && o.cols == 0) || (o.spz_kind == 8 && (o.rows == 0 || o.cols == 0))
        })
        .count();
    assert_eq!(unresolved, 0, "expected 0 unresolved Type 7/8 group axes");
}

#[test]
fn parses_element_widths_signedness_and_byte_order_without_universal_guess() {
    let base_body = r#"/UMP, {}, u8_s, {U8 {nested} scalar}, $1000, 513, 1, c_u8, 0, $FF, K;
/UMP, {}, u16_s, {U16 scalar}, $1002, 514, 1, c_u16, 0, $FFFF, K;
/UMP, {}, u32_s, {U32 scalar}, $1004, 516, 1, c_u32, 0, $FFFFFFFF, K;
/UMP, {}, i8_s, {I8 scalar}, $1008, 529, 1, c_i8, 0, $FF, K;
/UMP, {}, i16_s, {I16 scalar}, $100A, 530, 1, c_i16, 0, $FFFF, K;
/UMP, {}, i32_s, {I32 scalar}, $100C, 532, 1, c_i32, 0, $FFFFFFFF, K;
/UMP, {}, tbl_2d, {2D 8x4 array}, $1020, 2052, 1, c_u8, 0, $FF, K;
1, /REG, 0, 255, 0, 1, 0, 0, 0, c_u8, {}, {%};
/REP, 1, 0, 0, 1, 0, 256;
2, /REG, 0, 65535, 0, 1, 0, 0, 0, c_u16, {}, {raw};
/REP, 1, 0, 0, 1, 0, 65536;
3, /REG, 0, 4294967295, 0, 1, 0, 0, 0, c_u32, {}, {raw32};
/REP, 1, 0, 0, 1, 0, 4294967296;
4, /REG, -128, 127, 0, 1, 0, 0, 0, c_i8, {}, {deg};
/REP, 1, 0, 0, 1, 0, 256;
5, /REG, -32768, 32767, 0, 1, 0, 0, 0, c_i16, {}, {deg16};
/REP, 1, 0, 0, 1, 0, 65536;
6, /REG, -2147483648, 2147483647, 0, 1, 0, 0, 0, c_i32, {}, {deg32};
/REP, 1, 0, 0, 1, 0, 4294967296;
"#;

    // 1. Unknown project/family header must NOT invent a universal byte order.
    let unknown_doc = format!(
        "*** ASAP2DAM ***\n/EPR, {{CUSTOM_ECU}}, {{1.0}}, MOD\n/SGB, {{UNKNOWN_FAMILY}}\n;\n{base_body}"
    );
    let parsed_unknown = parse_damos(&unknown_doc).expect("parse unknown family");
    assert_eq!(parsed_unknown.byte_order, None);
    assert_eq!(parsed_unknown.verified_byte_order(), None);

    // Explicit fallback supplies Endian::Little when calling to_definitions_with_endian.
    let defs_le = parsed_unknown.to_definitions_with_endian(None, Some(Endian::Little));
    let expect = [
        ("u8_s", 1, 1, DType::U8, Endian::Little),
        ("u16_s", 1, 1, DType::U16, Endian::Little),
        ("u32_s", 1, 1, DType::U32, Endian::Little),
        ("i8_s", 1, 1, DType::I8, Endian::Little),
        ("i16_s", 1, 1, DType::I16, Endian::Little),
        ("i32_s", 1, 1, DType::I32, Endian::Little),
        ("tbl_2d", 8, 4, DType::U8, Endian::Little),
    ];
    for (name, r, c, dt, en) in expect {
        let m = defs_le
            .maps
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("missing {name}"));
        assert_eq!((m.rows, m.cols, m.dtype, m.endian), (r, c, dt, en), "mismatch on {name}");
    }

    // 2. Explicit Big-Endian header vs Little-Endian header.
    let be_doc = format!(
        "*** ASAP2DAM ***\n/EPR, {{VAG_EDC16}}, {{1.0}}, MOD\n/SGB, {{EDC16U34}}\nBYTE_ORDER MSB_FIRST\n;\n{base_body}"
    );
    let parsed_be = parse_damos(&be_doc).expect("parse BE family");
    assert_eq!(parsed_be.byte_order, Some(Endian::Big));
    let defs_be = parsed_be.to_definitions(None);
    let m16_be = defs_be.maps.iter().find(|m| m.name == "u16_s").unwrap();
    assert_eq!((m16_be.dtype, m16_be.endian), (DType::U16, Endian::Big));

    let le_doc = format!(
        "*** ASAP2DAM ***\n/EPR, {{BMW_EDC15}}, {{1.0}}, MOD\n/SGB, {{EDC15C}}\n;\n{base_body}"
    );
    let parsed_le = parse_damos(&le_doc).expect("parse LE family");
    assert_eq!(parsed_le.byte_order, Some(Endian::Little));
    assert_eq!(
        parsed_le.inline_header_style,
        DamosInlineHeaderStyle::SrcIdU16AndCountU16
    );
}

#[test]
fn handles_dual_address_spz_ead_ffff_asymmetric_inline_and_reg_continuations() {
    // Tests:
    // - /EAD, $FFFF ignored (unset sentinel)
    // - 2-line /SPZ continuation header ($addr1, $addr2) picking non-zero $addr2
    // - Inline Type-2 & Type-3 even alignment + EDC15 SrcIdU16AndCountU16 header size (Z follows inline X/Y)
    // - Type-6 synthetic SST (has /SPW non-zero without /SPX) -> raw breakpoints at address
    // - Asymmetric Type-7 curve & Type-8 COLUMN_DIR map
    // - Wrapped multiline /REG limits + /REP a,b,c,d,e conversion formula parity
    let doc_text = r#"*** Created by ASAP2DAM Version 5.20 ***
/EPR, {EDC15_TEST}, {4Z}, DAM
/EAD, $FFFF
/SGB, {MSA15}
;
1, /REG, t_c, {temp}, {C}, 2,
-50.00000,
1.599951
/REP, 10, 500, 0, 1, 0, 65536;
2, /REG, pct_e, {load}, {%}, 2, 0, 100
/REP, 1, 0, 0, 2, 10, 65536;
10, /SPZ, c_dual, {Two-line SPZ header {nested}}, 2
$1500, $8000
/SPW, 1, -2, -50.0, 149.95
/SPX, 1, 2, 0.0, 100.0, 999
/FKX, 5, 0, 0
/FKY, 0, 0, 0
/ABL, 2;
11, /SPZ, m_asym_t3, {Inline asymmetric 3x7 map}, 3, $1502, $9001
/SPW, 1, -2, -327.68, 327.67
/SPX, 1, 2, 0.0, 100.0, 0
/SPY, 1, 2, 0.0, 200.0, 0
/FKX, 3, 0, 0
/FKY, 7, 0, 0
/ABL, 2;
12, /SPZ, sst_syn, {Synthetic Type-6 SST}, 6, $A100, $A100
/SPW, 1, 1, 0.0, 100.0
/FKX, 6, 0, 0
/ABL, 2;
13, /SPZ, curve_syn, {Type-7 curve using synthetic SST}, 7, $A200, $A200
/SPW, 1, 1, 0.0, 100.0
/SPX, 1, 1, 0.0, 100.0, 12
/FKX, 6, 0, 0
/ABL, 2;
14, /SPZ, grp_x, {Shared X axis}, 6, $B000, $B000
/SPX, 1, 2, 0.0, 100.0, 0
/FKX, 4, 0, 0
/ABL, 2;
15, /SPZ, grp_y, {Shared Y axis}, 6, $B020, $B020
/SPX, 1, 2, 0.0, 200.0, 0
/FKX, 9, 0, 0
/ABL, 2;
16, /SPZ, m_t8_asym, {Group 9x4 COLUMN_DIR map}, 8, $C000, $C000
/SPW, 1, 1, 0.0, 100.0
/SPX, 1, 2, 0.0, 100.0, 14
/SPY, 1, 2, 0.0, 200.0, 15
/FKX, 4, 0, 0
/FKY, 9, 0, 0
/ABL, 2;
"#;

    let doc = parse_damos(doc_text).expect("parse complex DAMOS");
    assert_eq!(doc.spz_objects.len(), 7);
    assert_eq!(doc.conversions.len(), 2);

    let defs = doc.to_definitions(None);
    // 1. Dual-line /SPZ + EDC15 Type-2 inline header [2B src_id + 2B count + 5*2B x] = 14 bytes after $8000.
    let c_dual = defs.maps.iter().find(|m| m.name == "c_dual").unwrap();
    assert_eq!(c_dual.address, 0x800E);
    assert_eq!(c_dual.x_axis.as_ref().unwrap().address, 0x8004);
    assert_eq!((c_dual.rows, c_dual.cols), (1, 5));
    // Parity check: /REP 10, 500, 0, 1, 0, 65536 -> (X - 500) / 10
    for (raw, expected) in [(0.0, -50.0), (500.0, 0.0), (1999.5, 149.95)] {
        let got = eval_scaling(&c_dual.scaling.equation, raw).unwrap();
        assert!((got - expected).abs() < 1e-6, "raw={raw}: got={got}, expected={expected}");
    }

    // 2. Odd base $9001 aligns even (+1 -> $9002) for u16 inline header, then [2+2+6] + [2+2+14] = 28 -> Z=$901E!
    let m_t3 = defs.maps.iter().find(|m| m.name == "m_asym_t3").unwrap();
    assert_eq!(m_t3.address, 0x901E);
    assert_eq!(m_t3.x_axis.as_ref().unwrap().address, 0x9006);
    assert_eq!(m_t3.y_axis.as_ref().unwrap().address, 0x9010);
    assert_eq!((m_t3.rows, m_t3.cols, m_t3.column_major), (7, 3, true));
    assert_eq!(m_t3.dtype, DType::I16);

    // 3. Synthetic Type-6 SST (without /SPX, with /SPW!=0) keeps raw breakpoint address $A100!
    let c_syn = defs.maps.iter().find(|m| m.name == "curve_syn").unwrap();
    assert_eq!(c_syn.address, 0xA200);
    assert_eq!(c_syn.x_axis.as_ref().unwrap().address, 0xA100);
    assert_eq!((c_syn.rows, c_syn.cols), (1, 6));

    // 4. Asymmetric Type-8 COLUMN_DIR map keeps cols=/SPX=4, rows=/SPY=9, col_maj=true,
    //    and real Type-6 SST axes advance +4 bytes past [2B src_id + 2B count].
    let m_t8 = defs.maps.iter().find(|m| m.name == "m_t8_asym").unwrap();
    assert_eq!((m_t8.address, m_t8.rows, m_t8.cols, m_t8.column_major), (0xC000, 9, 4, true));
    assert_eq!(m_t8.x_axis.as_ref().unwrap().address, 0xB004);
    assert_eq!(m_t8.y_axis.as_ref().unwrap().address, 0xB024);

    // 5. /REP with non-zero e=10 -> (2 * (X - 10)) / 1, verified at boundary values.
    let mut conv_e = doc.conversions[1].clone();
    conv_e.decimals = 2;
    let eq_e = conv_e.to_equation();
    for (raw, expected) in [(10.0, 0.0), (60.0, 100.0), (0.0, -20.0)] {
        let got = eval_scaling(&eq_e, raw).unwrap();
        assert!((got - expected).abs() < 1e-6, "eq={eq_e} raw={raw} got={got} exp={expected}");
    }
}

#[test]
fn m52_inline_src_u8_count_u8_resolves_z_after_16bit_alignment() {
    // M5.2 uses [1B src_id, 1B count] inline header while unsupported delta-encoded
    // breakpoint payloads remain flagged only at axis-decode stage; Z/X/Y byte offsets are exact.
    let doc_text = r#"*** Created by ASAP2DAM ***
/EPR, {M52_TEST}, {52}, DAM
/SGB, {M5.2}
;
1, /SPZ, m_m52, {M5.2 asymmetric 5x3}, 3, $4000, $4000
/SPW, 1, 2, 0.0, 65535.0
/SPX, 1, 1, 0.0, 6000.0, 0
/SPY, 1, 2, 0.0, 6000.0, 0
/FKX, 5, 0, 0
/FKY, 3, 0, 0
/ABL, 2;
"#;
    let doc = parse_damos(doc_text).expect("parse M5.2 DAMOS");
    assert_eq!(doc.byte_order, Some(Endian::Little));
    assert_eq!(
        doc.inline_header_style,
        DamosInlineHeaderStyle::SrcIdU8AndCountU8
    );
    let defs = doc.to_definitions(None);
    let m = &defs.maps[0];
    // X axis: $4000=[id(1), cnt(1)], pts=$4002..$4007 (5*1B) -> aligned to $4008 for 16-bit Y axis
    // Y axis: $4008=[id(1), cnt(1)], pts=$400A..$4010 (3*2B) -> aligned at $4010 for Z!
    assert_eq!(m.x_axis.as_ref().unwrap().address, 0x4002);
    assert_eq!(m.y_axis.as_ref().unwrap().address, 0x400A);
    assert_eq!(m.address, 0x4010);
    assert_eq!((m.rows, m.cols, m.endian), (3, 5, Endian::Little));
}
