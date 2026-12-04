mod common;

use common::diff_bench::{
    evaluate_defs_against_defs, verify_pair_provenance, DiffMetrics, PairVerdict,
    RegressionThresholds,
};
use kivi_core::types::{DType, Endian};
use kivi_defs::model::{AxisDef, AxisProvenance, AxisSource, Definitions, MapDef, Scaling};
use kivi_defs::xdf::parse_xdf_full_bytes;
use kivi_formats::ols_project::{parse_ols, OlsAxis, OlsProject};
use kivi_scanner::a2l_parse::parse_a2l;
use kivi_scanner::damos_parse::parse_damos;
use kivi_scanner::rule_distiller::{damos_to_definitions, kp_to_definitions};
use kivi_scanner::rule_distiller_taxonomy::a2l_to_definitions;
use std::path::Path;

fn write_num(rom: &mut [u8], addr: usize, dtype: DType, endian: Endian, raw: f64) {
    let le = endian == Endian::Little;
    match dtype {
        DType::U8 => rom[addr] = raw as u8,
        DType::I8 => rom[addr] = (raw as i8) as u8,
        DType::U16 => {
            let v = raw as u16;
            let b = if le { v.to_le_bytes() } else { v.to_be_bytes() };
            rom[addr..addr + 2].copy_from_slice(&b);
        }
        DType::I16 => {
            let v = raw as i16;
            let b = if le { v.to_le_bytes() } else { v.to_be_bytes() };
            rom[addr..addr + 2].copy_from_slice(&b);
        }
        DType::U32 => {
            let v = raw as u32;
            let b = if le { v.to_le_bytes() } else { v.to_be_bytes() };
            rom[addr..addr + 4].copy_from_slice(&b);
        }
        DType::I32 => {
            let v = raw as i32;
            let b = if le { v.to_le_bytes() } else { v.to_be_bytes() };
            rom[addr..addr + 4].copy_from_slice(&b);
        }
        DType::F32 => {
            let v = raw as f32;
            let b = if le { v.to_le_bytes() } else { v.to_be_bytes() };
            rom[addr..addr + 4].copy_from_slice(&b);
        }
    }
}

fn ols_dtype_like_app(bytes: usize, signed: bool, dt_code: u32) -> DType {
    if bytes == 4 && matches!(dt_code, 6 | 7) {
        DType::F32
    } else {
        match (bytes, signed) {
            (1, true) => DType::I8,
            (1, false) => DType::U8,
            (2, true) => DType::I16,
            (2, false) => DType::U16,
            (4, true) => DType::I32,
            (4, false) => DType::U32,
            _ => DType::U8,
        }
    }
}

/// Mirrors `src-tauri/src/commands/formats.rs::ols_project_to_definitions` for self-contained
/// differential verification inside `kivi-scanner`.
fn ols_to_defs_like_app(proj: &OlsProject, rom_len: Option<usize>) -> Definitions {
    let base_address = proj.versions.first().map(|v| v.base_address).unwrap_or(0) as usize;
    let to_off = |addr: u32| -> usize {
        let a = addr as usize;
        if let Some(len) = rom_len {
            if a < len {
                return a;
            }
            if base_address > 0 && a >= base_address && a - base_address < len {
                return a - base_address;
            }
        }
        a
    };
    let make_axis = |ax: &OlsAxis, len: usize| -> Option<AxisDef> {
        if len == 0 || !ax.has_pts_address || ax.pts_address == 0 {
            return None;
        }
        let addr = to_off(ax.pts_address);
        Some(AxisDef {
            address: addr,
            length: len.max(1),
            dtype: ols_dtype_like_app(ax.pts_data_size, ax.pts_signed, ax.pts_data_type),
            endian: if ax.pts_big_endian {
                Endian::Big
            } else {
                Endian::Little
            },
            scaling: Scaling {
                equation: if ax.has_scaling {
                    format!("X * {} + {}", ax.scale, ax.offset)
                } else {
                    "X".to_string()
                },
                unit: ax.unit.clone(),
                decimals: 2,
            },
            values: Vec::new(),
            source: AxisSource::InternalPure,
            provenance: if addr > 0 {
                AxisProvenance::RomBacked
            } else {
                AxisProvenance::Missing
            },
            ..Default::default()
        })
    };

    let mut defs = Definitions::default();
    for (idx, m) in proj.maps.iter().enumerate() {
        let rows = m.ny.max(1);
        let cols = m.nx.max(1);
        if m.kind == "VALUE" && rows <= 1 && cols <= 1 {
            continue;
        }
        let dt = ols_dtype_like_app(m.data_size, m.data_signed, m.cell_data_type);
        let x_axis = make_axis(&m.x_axis, cols);
        let y_axis = if rows > 1 {
            m.y_axis.as_ref().and_then(|ya| make_axis(ya, rows))
        } else {
            None
        };
        defs.maps.push(MapDef {
            id: format!("ols-{idx}-0x{:x}", m.address),
            name: m.name.clone(),
            category: "OLS".to_string(),
            address: to_off(m.address),
            rows,
            cols,
            dtype: dt,
            endian: if m.cell_big_endian {
                Endian::Big
            } else {
                Endian::Little
            },
            column_major: m.column_major,
            scaling: Scaling {
                equation: if m.has_scaling {
                    format!("X * {} + {}", m.scale, m.offset)
                } else {
                    "X".to_string()
                },
                unit: m.unit.clone(),
                decimals: 2,
            },
            x_axis,
            y_axis,
            description: m.description.clone(),
            ..Default::default()
        });
    }
    defs
}

fn exact_thresholds(n: usize) -> RegressionThresholds {
    RegressionThresholds {
        min_matched_exact_z: n,
        min_z_addr: n,
        min_x_addr: n,
        min_y_addr: n,
        min_dims: n,
        max_swapped_dims: 0,
        min_width: n,
        min_type_signedness: n,
        min_byte_order: n,
        min_col_major: n,
        min_stride: n,
        min_raw_z_all: n,
        min_raw_x_vals: n,
        min_raw_y_vals: n,
        min_conv_and_eng: n,
        min_tier_structural: n,
        min_tier_raw_byte: n,
        min_tier_decoded_val: n,
        min_tier_eng_unit: n,
        min_tier_semantic: n,
    }
}

fn summarize_metrics(tag: &str, m: &DiffMetrics) {
    println!(
        "[{tag}] gt_nonflat={} (2d={} 1d={}) cand={} matched_exact={} matched_ovlp={} unmatched={} | \
         z={} x={} y={} dims={} (swap={}) width={} sign={} endian={} colmaj={} stride={} rawZ={} rawX={} rawY={} eng={} | \
         tiers(struct={}, raw={}, dec={}, eng={}, sem={})",
        m.gt_total_nonflat,
        m.gt_2d,
        m.gt_1d,
        m.candidate_total,
        m.matched_exact_z,
        m.matched_overlap_z,
        m.unmatched_candidates,
        m.eq_z_addr,
        m.eq_x_addr,
        m.eq_y_addr,
        m.eq_dims,
        m.swapped_dims,
        m.eq_width,
        m.eq_type_signedness,
        m.eq_byte_order,
        m.eq_col_major,
        m.eq_stride,
        m.eq_raw_z_all,
        m.eq_raw_x_vals,
        m.eq_raw_y_vals,
        m.eq_conv_and_eng,
        m.tier_structural,
        m.tier_raw_byte,
        m.tier_decoded_val,
        m.tier_eng_unit,
        m.tier_semantic
    );
    for mm in m.mismatches.iter().take(12) {
        println!(
            "  MISMATCH gt='{}'@0x{:x} cand='{}'@0x{:x} dims={:?}",
            mm.gt_name, mm.gt_address, mm.cand_name, mm.cand_address, mm.failing_dimensions
        );
    }
}

fn push_ols_cstr(buf: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    buf.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    if !bytes.is_empty() {
        buf.extend_from_slice(bytes);
        buf.push(0);
    }
}

fn push_ols_axis(
    buf: &mut Vec<u8>,
    schema: u32,
    ax: (&str, &str, u32, u32, bool, f64, f64),
) {
    let (name, unit, pts_addr, dt, signed, scale, offset) = ax;
    push_ols_cstr(buf, name);
    push_ols_cstr(buf, unit);
    buf.extend_from_slice(&scale.to_le_bytes());
    buf.extend_from_slice(&offset.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&pts_addr.to_le_bytes());
    buf.extend_from_slice(&dt.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    let cell_bits = match dt {
        0 | 1 => 2u32,
        2 | 3 => 10,
        _ => 16,
    };
    buf.extend_from_slice(&cell_bits.to_le_bytes());
    buf.extend_from_slice(&[0u8; 2]);
    if schema >= 264 {
        buf.extend_from_slice(&0.0f64.to_le_bytes());
    }
    if schema >= 241 {
        buf.extend_from_slice(&0u32.to_le_bytes());
    }
    buf.extend_from_slice(&0u32.to_le_bytes()); // >=8
    buf.push(if signed { 1 } else { 0 }); // >=12
    buf.extend_from_slice(&0u32.to_le_bytes()); // >=73 inline_count=0
    buf.extend_from_slice(&0u32.to_le_bytes()); // >=77
    buf.extend_from_slice(&0u32.to_le_bytes()); // >=91
}

#[allow(clippy::too_many_arguments)]
fn push_ols_map(
    buf: &mut Vec<u8>,
    schema: u32,
    desc: &str,
    name: &str,
    kt: u32,
    cell_dt: u32,
    signed: bool,
    nx: u32,
    ny: u32,
    z_addr: u32,
    elem_bytes: u32,
    unit: &str,
    scale: f64,
    offset: f64,
    x: (&str, &str, u32, u32, bool, f64, f64),
    y: (&str, &str, u32, u32, bool, f64, f64),
) {
    push_ols_cstr(buf, desc);
    buf.extend_from_slice(&kt.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&cell_dt.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&10u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    push_ols_cstr(buf, name);
    buf.extend_from_slice(&0u32.to_le_bytes()); // >=94
    buf.push(0); // >=74
    if schema >= 123 {
        buf.extend_from_slice(&0u32.to_le_bytes());
    }
    buf.extend_from_slice(&[0u8; 48]);
    buf.push(0);
    buf.push(if signed { 1 } else { 0 });
    buf.push(0);
    buf.push(0);
    buf.extend_from_slice(&nx.to_le_bytes());
    buf.extend_from_slice(&ny.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    push_ols_cstr(buf, "");
    push_ols_cstr(buf, unit);
    buf.extend_from_slice(&scale.to_le_bytes());
    buf.extend_from_slice(&offset.to_le_bytes());
    buf.extend_from_slice(&z_addr.to_le_bytes());
    buf.extend_from_slice(&(z_addr + nx * ny * elem_bytes).to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    if schema >= 264 {
        buf.extend_from_slice(&0.0f64.to_le_bytes());
    }
    buf.extend_from_slice(&0u32.to_le_bytes()); // >=61
    buf.extend_from_slice(&[0u8; 16]); // >=105
    push_ols_axis(buf, schema, x);
    push_ols_axis(buf, schema, y);
    buf.extend_from_slice(&[1, 1, 1]);
}

#[test]
fn ci_damos_15dim_differential_gate() {
    // 1. Self-contained Little-Endian EDC15/ME7 synthetic ROM + DAMOS across U8/U16/I16/U32,
    //    asymmetric Type-2 (1x5), Type-3 inline (3x4), Type-8 COLUMN_DIR (5x3), 2-line SPZ, multiline REG/REP.
    let mut rom_le = vec![0u8; 0x2000];
    let tok_le = b"KIVI_DAMOS_LE_V1";
    rom_le[0x10..0x10 + tok_le.len()].copy_from_slice(tok_le);

    // 1x5 U8 LE curve: Type-2 @ 0x200 with EDC15 header [src_id(2), cnt(2), 5*u16 x @ 0x204..0x20E], Z @ 0x20E
    for i in 0..5 {
        write_num(&mut rom_le, 0x204 + i * 2, DType::U16, Endian::Little, (800 + i * 500) as f64);
        write_num(&mut rom_le, 0x20E + i, DType::U8, Endian::Little, (40 + i * 15) as f64);
    }
    // 3x4 I16 LE inline Type-3 map @ 0x300 (COLUMN_DIR):
    // X header [2+2+4*u16] => x_addr=0x304..0x30C; Y header [2+2+3*u8] => y_addr=0x310..0x313 => aligned z=0x314 (3*4*2B)
    for c in 0..4 {
        write_num(&mut rom_le, 0x304 + c * 2, DType::U16, Endian::Little, (1000 + c * 800) as f64);
    }
    for r in 0..3 {
        write_num(&mut rom_le, 0x310 + r, DType::U8, Endian::Little, (20 + r * 30) as f64);
    }
    for c in 0..4 {
        for r in 0..3 {
            let v = -120.0 + (c * 45 + r * 15) as f64;
            write_num(&mut rom_le, 0x314 + (c * 3 + r) * 2, DType::I16, Endian::Little, v);
        }
    }
    // Type-6 SST X @ 0x400 ([4B] -> 0x404, len 3 u16), SST Y @ 0x420 ([4B] -> 0x424, len 5 u16),
    // Type-8 U32 LE map @ 0x500 (rows=5, cols=3, col_maj=true -> 5*3*4B)
    for c in 0..3 {
        write_num(&mut rom_le, 0x404 + c * 2, DType::U16, Endian::Little, (100 + c * 50) as f64);
    }
    for r in 0..5 {
        write_num(&mut rom_le, 0x424 + r * 2, DType::U16, Endian::Little, (1200 + r * 700) as f64);
    }
    for c in 0..3 {
        for r in 0..5 {
            write_num(
                &mut rom_le,
                0x500 + (c * 5 + r) * 4,
                DType::U32,
                Endian::Little,
                (5000 + c * 1500 + r * 300) as f64,
            );
        }
    }

    let dam_le_txt = r#"*** Created by ASAP2DAM ***
/EPR, {EDC15_CI}, {V1}, DAM
/EAD, $FFFF
/SGB, {EDC15C}
;
1, /REG, conv_u8_fuel, {Fuel %}, {%}, 1,
0.000,
100.000
/REP, 2, 0, 0, 1, 0, 256;
2, /REG, conv_rpm, {RPM}, {rpm}, 0, 0, 8000
/REP, 1, 0, 0, 1, 0, 65536;
3, /REG, conv_i16_ign, {Ignition}, {deg}, 2, -327.68, 327.67
/REP, 10, 0, 0, 1, 0, 65536;
4, /REG, conv_u32_inj, {Inj us}, {us}, 0, 0, 100000
/REP, 1, 0, 0, 1, 0, 4294967296;
10, /SPZ, FuelLimit_KL, {Fuel limiter curve}, 2
$0100, $0200
/SPW, 1, 1, 0.0, 100.0
/SPX, 2, 2, 0.0, 6000.0, 0
/FKX, 5, 0, 0
/FKY, 0, 0, 0
/ABL, 2;
11, /SPZ, IgnBase_KF, {Ignition base map}, 3, $0110, $0300
/SPW, 3, -2, -200.0, 200.0
/SPX, 2, 2, 0.0, 6000.0, 0
/SPY, 1, 1, 0.0, 100.0, 0
/FKX, 4, 0, 0
/FKY, 3, 0, 0
/ABL, 2;
12, /SPZ, AxLoad_SST, {Load SST}, 6, $0400, $0400
/SPX, 2, 2, 0.0, 300.0, 0
/FKX, 3, 0, 0
/ABL, 2;
13, /SPZ, AxRpm_SST, {RPM SST}, 6, $0420, $0420
/SPX, 2, 2, 0.0, 6000.0, 0
/FKX, 5, 0, 0
/ABL, 2;
14, /SPZ, BoostTarget_KF, {Boost target map}, 8, $0500, $0500
/SPW, 4, 4, 0.0, 50000.0
/SPX, 2, 2, 0.0, 300.0, 12
/SPY, 2, 2, 0.0, 6000.0, 13
/FKX, 3, 0, 0
/FKY, 5, 0, 0
/ABL, 2;
"#;

    let gt_le = Definitions {
        maps: vec![
            MapDef {
                id: "gt-le-0".into(),
                name: "FuelLimit_KL".into(),
                address: 0x20E,
                rows: 1,
                cols: 5,
                dtype: DType::U8,
                endian: Endian::Little,
                column_major: false,
                scaling: Scaling { equation: "X * 0.5".into(), unit: "%".into(), decimals: 1 },
                x_axis: Some(AxisDef {
                    address: 0x204,
                    length: 5,
                    dtype: DType::U16,
                    endian: Endian::Little,
                    scaling: Scaling { equation: "X".into(), unit: "rpm".into(), decimals: 0 },
                    source: AxisSource::InternalPure,
                    provenance: AxisProvenance::RomBacked,
                    ..Default::default()
                }),
                ..Default::default()
            },
            MapDef {
                id: "gt-le-1".into(),
                name: "IgnBase_KF".into(),
                address: 0x314,
                rows: 3,
                cols: 4,
                dtype: DType::I16,
                endian: Endian::Little,
                column_major: true,
                scaling: Scaling { equation: "X * 0.1".into(), unit: "deg".into(), decimals: 2 },
                x_axis: Some(AxisDef {
                    address: 0x304,
                    length: 4,
                    dtype: DType::U16,
                    endian: Endian::Little,
                    scaling: Scaling { equation: "X".into(), unit: "rpm".into(), decimals: 0 },
                    source: AxisSource::InternalPure,
                    provenance: AxisProvenance::RomBacked,
                    ..Default::default()
                }),
                y_axis: Some(AxisDef {
                    address: 0x310,
                    length: 3,
                    dtype: DType::U8,
                    endian: Endian::Little,
                    scaling: Scaling { equation: "X * 0.5".into(), unit: "%".into(), decimals: 1 },
                    source: AxisSource::InternalPure,
                    provenance: AxisProvenance::RomBacked,
                    ..Default::default()
                }),
                ..Default::default()
            },
            MapDef {
                id: "gt-le-2".into(),
                name: "BoostTarget_KF".into(),
                address: 0x500,
                rows: 5,
                cols: 3,
                dtype: DType::U32,
                endian: Endian::Little,
                column_major: true,
                scaling: Scaling { equation: "X".into(), unit: "us".into(), decimals: 0 },
                x_axis: Some(AxisDef {
                    address: 0x404,
                    length: 3,
                    dtype: DType::U16,
                    endian: Endian::Little,
                    scaling: Scaling { equation: "X".into(), unit: "rpm".into(), decimals: 0 },
                    source: AxisSource::InternalPure,
                    provenance: AxisProvenance::RomBacked,
                    ..Default::default()
                }),
                y_axis: Some(AxisDef {
                    address: 0x424,
                    length: 5,
                    dtype: DType::U16,
                    endian: Endian::Little,
                    scaling: Scaling { equation: "X".into(), unit: "rpm".into(), decimals: 0 },
                    source: AxisSource::InternalPure,
                    provenance: AxisProvenance::RomBacked,
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let doc_le = parse_damos(dam_le_txt).expect("parse synthetic LE DAMOS");
    let cand_le = damos_to_definitions(&doc_le, None);
    let prov_le = verify_pair_provenance(
        "CI_DAMOS_EDC15_LE",
        "EDC15 Little-Endian",
        &rom_le,
        "DAM",
        dam_le_txt.as_bytes(),
        &gt_le,
        &["KIVI_DAMOS_LE_V1"],
    );
    assert_eq!(prov_le.verdict, PairVerdict::ConfirmedMatch);
    let metrics_le = evaluate_defs_against_defs(&rom_le, &gt_le, &cand_le);
    let metrics_le_repeat = evaluate_defs_against_defs(&rom_le, &gt_le, &cand_le);
    assert_eq!(
        format!("{:?}", metrics_le),
        format!("{:?}", metrics_le_repeat),
        "must be deterministic"
    );
    metrics_le.assert_confirmed_regression_gate(&prov_le, &exact_thresholds(3));

    // 2. Self-contained Big-Endian EDC16 synthetic ROM + DAMOS (Type-7 U16 BE curve + Type-8 4x3 I16 BE map).
    let mut rom_be = vec![0u8; 0x1000];
    let tok_be = b"KIVI_DAMOS_BE_V1";
    rom_be[0x10..0x10 + tok_be.len()].copy_from_slice(tok_be);
    for i in 0..4 {
        write_num(&mut rom_be, 0x200 + i * 2, DType::U16, Endian::Big, (600 + i * 400) as f64);
        write_num(&mut rom_be, 0x240 + i * 2, DType::U16, Endian::Big, (1000 + i * 500) as f64);
    }
    for i in 0..3 {
        write_num(&mut rom_be, 0x220 + i * 2, DType::U16, Endian::Big, (50 + i * 25) as f64);
    }
    for c in 0..3 {
        for r in 0..4 {
            write_num(
                &mut rom_be,
                0x300 + (c * 4 + r) * 2,
                DType::I16,
                Endian::Big,
                (-80 + (c * 30 + r * 10) as i32) as f64,
            );
        }
    }
    let dam_be_txt = r#"*** Created by ASAP2DAM ***
/EPR, {EDC16_CI}, {V1}, DAM
/SGB, {EDC16U34}
;
1, /REG, c_trq, {Torque}, {Nm}, 1, -100, 500
/REP, 1, 0, 0, 1, 0, 65536;
10, /SPZ, sst_x, {X}, 6, $0200, $0200
/SPX, 1, 2, 0, 6000, 0
/FKX, 4, 0, 0
/ABL, 2;
11, /SPZ, sst_c, {Cols}, 6, $0220, $0220
/SPX, 1, 2, 0, 100, 0
/FKX, 3, 0, 0
/ABL, 2;
12, /SPZ, TorqueLimit_KL, {Torque limiter}, 7, $0240, $0240
/SPW, 1, 2, 0, 5000
/SPX, 1, 2, 0, 6000, 10
/FKX, 4, 0, 0
/ABL, 2;
13, /SPZ, FuelMain_KF, {Main fuel map}, 8, $0300, $0300
/SPW, 1, -2, -100, 500
/SPX, 1, 2, 0, 100, 11
/SPY, 1, 2, 0, 6000, 10
/FKX, 3, 0, 0
/FKY, 4, 0, 0
/ABL, 2;
"#;
    let gt_be = Definitions {
        maps: vec![
            MapDef {
                id: "gt-be-0".into(),
                name: "TorqueLimit_KL".into(),
                address: 0x240,
                rows: 1,
                cols: 4,
                dtype: DType::U16,
                endian: Endian::Big,
                scaling: Scaling { equation: "X".into(), unit: "Nm".into(), decimals: 1 },
                x_axis: Some(AxisDef {
                    address: 0x202,
                    length: 4,
                    dtype: DType::U16,
                    endian: Endian::Big,
                    scaling: Scaling { equation: "X".into(), unit: "Nm".into(), decimals: 1 },
                    source: AxisSource::InternalPure,
                    provenance: AxisProvenance::RomBacked,
                    ..Default::default()
                }),
                ..Default::default()
            },
            MapDef {
                id: "gt-be-1".into(),
                name: "FuelMain_KF".into(),
                address: 0x300,
                rows: 4,
                cols: 3,
                dtype: DType::I16,
                endian: Endian::Big,
                column_major: true,
                scaling: Scaling { equation: "X".into(), unit: "Nm".into(), decimals: 1 },
                x_axis: Some(AxisDef {
                    address: 0x222,
                    length: 3,
                    dtype: DType::U16,
                    endian: Endian::Big,
                    scaling: Scaling { equation: "X".into(), unit: "Nm".into(), decimals: 1 },
                    source: AxisSource::InternalPure,
                    provenance: AxisProvenance::RomBacked,
                    ..Default::default()
                }),
                y_axis: Some(AxisDef {
                    address: 0x202,
                    length: 4,
                    dtype: DType::U16,
                    endian: Endian::Big,
                    scaling: Scaling { equation: "X".into(), unit: "Nm".into(), decimals: 1 },
                    source: AxisSource::InternalPure,
                    provenance: AxisProvenance::RomBacked,
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let doc_be = parse_damos(dam_be_txt).expect("parse synthetic BE DAMOS");
    let cand_be = damos_to_definitions(&doc_be, None);
    let prov_be = verify_pair_provenance(
        "CI_DAMOS_EDC16_BE",
        "EDC16 Big-Endian",
        &rom_be,
        "DAM",
        dam_be_txt.as_bytes(),
        &gt_be,
        &["KIVI_DAMOS_BE_V1"],
    );
    assert_eq!(prov_be.verdict, PairVerdict::ConfirmedMatch);
    let metrics_be = evaluate_defs_against_defs(&rom_be, &gt_be, &cand_be);
    metrics_be.assert_confirmed_regression_gate(&prov_be, &exact_thresholds(2));
}

#[test]
fn ci_ols_15dim_differential_gate() {
    // Self-contained Legacy schema=117 (M1 + LEGACY_DATA_MAGIC + embedded FADE bytes) +
    // Modern schema=269 (0xFADE_CAFE 0x8000_0000 rebase) OLS 15-dim gates across U8/U16/I16/F32 BE&LE.
    let ols_sig: [u8; 11] = *b"WinOLS File";

    // Build legacy schema=117 OLS buffer with maps at 0x200 and M1 ROM after maps.
    let mut ols_v117 = vec![0u8; 0x200];
    ols_v117[0..4].copy_from_slice(&0x0000_000Bu32.to_le_bytes());
    ols_v117[4..15].copy_from_slice(&ols_sig);
    ols_v117[0x10..0x14].copy_from_slice(&117u32.to_le_bytes());
    push_ols_map(
        &mut ols_v117,
        117,
        "Boost kt5 row-major",
        "BoostLim_M",
        5,
        3, // U16 LE
        false,
        5,
        3,
        0x0080,
        2,
        "mbar",
        0.5,
        10.0,
        ("EngineSpeed", "rpm", 0x0020, 3, false, 1.0, 0.0),
        ("AirTemp", "C", 0x0030, 0, false, 1.0, 0.0),
    );
    push_ols_map(
        &mut ols_v117,
        117,
        "Injection kt4 F32 BE",
        "InjTime_M",
        4,
        6, // F32 BE
        true,
        4,
        2,
        0x00E0,
        4,
        "ms",
        1.0,
        0.0,
        ("LoadPct", "%", 0x0040, 2, true, 1.0, 0.0),
        ("Coolant", "C", 0x0050, 0, true, 1.0, 0.0),
    );
    let m1_hdr = ols_v117.len() + 8;
    let magic_off = m1_hdr + 24;
    let rom_len = 0x200u32;
    ols_v117.resize(magic_off + 4 + rom_len as usize, 0);
    ols_v117[m1_hdr..m1_hdr + 4].copy_from_slice(&0u32.to_le_bytes());
    ols_v117[m1_hdr + 4..m1_hdr + 8].copy_from_slice(&(magic_off as u32).to_le_bytes());
    ols_v117[m1_hdr + 8..m1_hdr + 12].copy_from_slice(&rom_len.to_le_bytes());
    ols_v117[m1_hdr + 12..m1_hdr + 16].copy_from_slice(&0x4200_7899u32.to_le_bytes());
    ols_v117[magic_off..magic_off + 4].copy_from_slice(&0x9872_8833u32.to_le_bytes());

    let r0 = magic_off + 4;
    // Plant embedded FADE/CAFE boot pattern + firmware token inside legacy ROM payload!
    ols_v117[r0..r0 + 8].copy_from_slice(&[0xFE, 0xCA, 0xDE, 0xFA, 0xFE, 0xAF, 0xFE, 0xCA]);
    let tok_117 = b"KIVI_OLS_117_V1";
    ols_v117[r0 + 0x180..r0 + 0x180 + tok_117.len()].copy_from_slice(tok_117);
    let rom_slice = &mut ols_v117[r0..r0 + rom_len as usize];
    for c in 0..5 {
        write_num(rom_slice, 0x20 + c * 2, DType::U16, Endian::Little, (1000 + c * 500) as f64);
    }
    for r in 0..3 {
        write_num(rom_slice, 0x30 + r, DType::U8, Endian::Little, (20 + r * 30) as f64);
    }
    for r in 0..3 {
        for c in 0..5 {
            write_num(rom_slice, 0x80 + (r * 5 + c) * 2, DType::U16, Endian::Little, (100 + r * 40 + c * 15) as f64);
        }
    }
    for c in 0..4 {
        write_num(rom_slice, 0x40 + c * 2, DType::I16, Endian::Big, (-20 + c as i32 * 30) as f64);
    }
    for r in 0..2 {
        write_num(rom_slice, 0x50 + r, DType::I8, Endian::Little, (-10 + r as i32 * 40) as f64);
    }
    for r in 0..2 {
        for c in 0..4 {
            write_num(rom_slice, 0xE0 + (r * 4 + c) * 4, DType::F32, Endian::Big, 1.25 + (r * 4 + c) as f64 * 0.5);
        }
    }
    let total_117 = ols_v117.len() as u32;
    ols_v117[0x14..0x18].copy_from_slice(&total_117.to_le_bytes());

    let proj_117 = parse_ols(&ols_v117).expect("parse synthetic legacy OLS");
    let rom_117 = &proj_117.versions[0].rom_data;
    let cand_117 = ols_to_defs_like_app(&proj_117, Some(rom_117.len()));
    let gt_117 = Definitions {
        maps: vec![
            MapDef {
                id: "gt-ols-0".into(),
                name: "BoostLim_M".into(),
                address: 0x0080,
                rows: 3,
                cols: 5,
                dtype: DType::U16,
                endian: Endian::Little,
                column_major: false,
                scaling: Scaling { equation: "X * 0.5 + 10".into(), unit: "mbar".into(), decimals: 2 },
                x_axis: Some(AxisDef {
                    address: 0x0020,
                    length: 5,
                    dtype: DType::U16,
                    endian: Endian::Little,
                    scaling: Scaling { equation: "X".into(), unit: "rpm".into(), decimals: 2 },
                    source: AxisSource::InternalPure,
                    provenance: AxisProvenance::RomBacked,
                    ..Default::default()
                }),
                y_axis: Some(AxisDef {
                    address: 0x0030,
                    length: 3,
                    dtype: DType::U8,
                    endian: Endian::Little,
                    scaling: Scaling { equation: "X".into(), unit: "C".into(), decimals: 2 },
                    source: AxisSource::InternalPure,
                    provenance: AxisProvenance::RomBacked,
                    ..Default::default()
                }),
                ..Default::default()
            },
            MapDef {
                id: "gt-ols-1".into(),
                name: "InjTime_M".into(),
                address: 0x00E0,
                rows: 2,
                cols: 4,
                dtype: DType::F32,
                endian: Endian::Big,
                column_major: false,
                scaling: Scaling { equation: "X".into(), unit: "ms".into(), decimals: 2 },
                x_axis: Some(AxisDef {
                    address: 0x0040,
                    length: 4,
                    dtype: DType::I16,
                    endian: Endian::Big,
                    scaling: Scaling { equation: "X".into(), unit: "%".into(), decimals: 2 },
                    source: AxisSource::InternalPure,
                    provenance: AxisProvenance::RomBacked,
                    ..Default::default()
                }),
                y_axis: Some(AxisDef {
                    address: 0x0050,
                    length: 2,
                    dtype: DType::I8,
                    endian: Endian::Little,
                    scaling: Scaling { equation: "X".into(), unit: "C".into(), decimals: 2 },
                    source: AxisSource::InternalPure,
                    provenance: AxisProvenance::RomBacked,
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let prov_117 = verify_pair_provenance(
        "CI_OLS_v117_LEGACY_MAGIC",
        "WinOLS v117 Row-Major",
        rom_117,
        "OLS",
        &ols_v117,
        &gt_117,
        &["KIVI_OLS_117_V1"],
    );
    assert_eq!(prov_117.verdict, PairVerdict::ConfirmedMatch);
    let m117 = evaluate_defs_against_defs(rom_117, &gt_117, &cand_117);
    let m117_rep = evaluate_defs_against_defs(rom_117, &gt_117, &cand_117);
    assert_eq!(format!("{:?}", m117), format!("{:?}", m117_rep), "must be deterministic");
    m117.assert_confirmed_regression_gate(&prov_117, &exact_thresholds(2));

    // Also verify schema=269 modern 0xFADE_CAFE project with F32 LE (dt=7) & Tricore rebase!
    let mut ols_v269 = vec![0u8; 0x300];
    ols_v269[0..4].copy_from_slice(&0x0000_000Bu32.to_le_bytes());
    ols_v269[4..15].copy_from_slice(&ols_sig);
    ols_v269[0x10..0x14].copy_from_slice(&269u32.to_le_bytes());
    let desc_off = 0x60usize;
    let fade_off = desc_off + 20;
    ols_v269[desc_off - 18..desc_off - 8].copy_from_slice(b"MOD269_TAG");
    ols_v269[desc_off..desc_off + 4].copy_from_slice(&0x3333_4444u32.to_le_bytes());
    ols_v269[desc_off + 12..desc_off + 16].copy_from_slice(&0x8000_0000u32.to_le_bytes());
    ols_v269[desc_off + 16..desc_off + 20].copy_from_slice(&0x8000_01BFu32.to_le_bytes());
    ols_v269[fade_off..fade_off + 4].copy_from_slice(&0xFADE_CAFEu32.to_le_bytes());
    ols_v269[fade_off + 4..fade_off + 8].copy_from_slice(&0xCAFE_AFFEu32.to_le_bytes());
    // Payload of modern descriptor lives at [0x90..0x1C8], base_address=0x8000_004C.
    let tok_269 = b"KIVI_OLS_269_V1";
    ols_v269[0x90..0x90 + tok_269.len()].copy_from_slice(tok_269);
    // Write 4xF32 LE X axis at file 0xB0 (ROM 0xB0-0x90=0x20 -> vaddr 0x8000_006C),
    // 3xU16 LE Y axis at file 0xD0 (ROM 0x40 -> vaddr 0x8000_008C),
    // 4x3 F32 LE Z at file 0xF0 (ROM 0x60 -> vaddr 0x8000_00AC).
    for c in 0..4 {
        write_num(&mut ols_v269, 0xB0 + c * 4, DType::F32, Endian::Little, 10.0 + c as f64 * 25.0);
    }
    for r in 0..3 {
        write_num(&mut ols_v269, 0xD0 + r * 2, DType::U16, Endian::Little, (1000 + r * 1000) as f64);
    }
    for r in 0..3 {
        for c in 0..4 {
            write_num(&mut ols_v269, 0xF0 + (r * 4 + c) * 4, DType::F32, Endian::Little, 50.0 + (r * 4 + c) as f64 * 12.5);
        }
    }
    ols_v269.resize(0x200, 0);
    push_ols_map(
        &mut ols_v269,
        269,
        "Tricore Torque Request",
        "TrqEng_M",
        5,
        7, // F32 LE
        true,
        4,
        3,
        0x8000_00AC,
        4,
        "Nm",
        1.0,
        0.0,
        ("AccPed", "%", 0x8000_006C, 7, true, 1.0, 0.0),
        ("EngSpd", "rpm", 0x8000_008C, 3, false, 1.0, 0.0),
    );
    let total_269 = ols_v269.len() as u32;
    ols_v269[0x14..0x18].copy_from_slice(&total_269.to_le_bytes());

    let proj_269 = parse_ols(&ols_v269).expect("parse schema-269 OLS");
    let rom_269 = &proj_269.versions[0].rom_data;
    let cand_269 = ols_to_defs_like_app(&proj_269, Some(rom_269.len()));
    let gt_269 = Definitions {
        maps: vec![MapDef {
            id: "gt-269-0".into(),
            name: "TrqEng_M".into(),
            address: 0x60,
            rows: 3,
            cols: 4,
            dtype: DType::F32,
            endian: Endian::Little,
            column_major: false,
            scaling: Scaling { equation: "X".into(), unit: "Nm".into(), decimals: 2 },
            x_axis: Some(AxisDef {
                address: 0x20,
                length: 4,
                dtype: DType::F32,
                endian: Endian::Little,
                scaling: Scaling { equation: "X".into(), unit: "%".into(), decimals: 2 },
                source: AxisSource::InternalPure,
                provenance: AxisProvenance::RomBacked,
                ..Default::default()
            }),
            y_axis: Some(AxisDef {
                address: 0x40,
                length: 3,
                dtype: DType::U16,
                endian: Endian::Little,
                scaling: Scaling { equation: "X".into(), unit: "rpm".into(), decimals: 2 },
                source: AxisSource::InternalPure,
                provenance: AxisProvenance::RomBacked,
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    let prov_269 = verify_pair_provenance(
        "CI_OLS_v269_TRICORE",
        "WinOLS v269 F32 LE",
        rom_269,
        "OLS",
        &ols_v269,
        &gt_269,
        &["KIVI_OLS_269_V1"],
    );
    assert_eq!(prov_269.verdict, PairVerdict::ConfirmedMatch);
    let m269 = evaluate_defs_against_defs(rom_269, &gt_269, &cand_269);
    m269.assert_confirmed_regression_gate(&prov_269, &exact_thresholds(1));
}

#[test]
fn ci_damos_ols_provenance_separation_and_documented_boundaries() {
    // 1. Unknown DAMOS header must NOT guess universal endianness.
    let unknown_dam = "*** ASAP2DAM ***\n/EPR, {UNK}, {01}, D\n/SGB, {GENERIC}\n;\n/UMP, {}, x_var, {var}, $0010, 514, 1, c1, 0, $FFFF, K;\n";
    let unk = parse_damos(unknown_dam).expect("parse generic DAMOS");
    assert_eq!(unk.byte_order, None);

    // 2. Documented unsupported /REP modulo wrap preserves `f` field cleanly.
    let rep_f_dam = "*** ASAP2DAM ***\n/SGB, {ME7}\n;\n1, /REG, wrap_c, {c}, {u}, 2, 0, 100\n/REP, 1, 0, 0, 1, 0, 65536;\n/UMP, {}, v1, {v}, $10, 514, 1, wrap_c, 0, $FFFF, K;\n";
    let rep_doc = parse_damos(rep_f_dam).expect("parse DAMOS with modulo f");
    assert_eq!(rep_doc.conversions[0].f, 65536.0);

    // 3. Provenance separation: wrong firmware token, flat ROM, and empty token checks stay strictly separated.
    let mut rom = vec![0u8; 0x200];
    rom[0x10..0x18].copy_from_slice(b"TOK_REAL");
    for i in 0..8 {
        rom[0x40 + i] = (i * 17) as u8;
    }
    let defs = Definitions {
        maps: vec![MapDef {
            id: "s0".into(),
            name: "Curve".into(),
            address: 0x40,
            rows: 1,
            cols: 8,
            dtype: DType::U8,
            endian: Endian::Little,
            ..Default::default()
        }],
        ..Default::default()
    };
    let mismatched = verify_pair_provenance("WrongVar", "EDC15", &rom, "DAM", b"", &defs, &["TOK_OTHER"]);
    let unverified = verify_pair_provenance("NoTok", "EDC15", &rom, "DAM", b"", &defs, &[]);
    let flat_rom = vec![0u8; 0x200];
    let flat = verify_pair_provenance("Flat", "EDC15", &flat_rom, "DAM", b"", &defs, &["TOK"]);
    assert_eq!(mismatched.verdict, PairVerdict::Mismatch);
    assert_eq!(unverified.verdict, PairVerdict::Unverified);
    assert_eq!(flat.verdict, PairVerdict::Mismatch);

    let self_metrics = evaluate_defs_against_defs(&rom, &defs, &defs);
    assert!(std::panic::catch_unwind(|| {
        self_metrics.assert_confirmed_regression_gate(&mismatched, &RegressionThresholds::default());
    })
    .is_err());
}

#[test]
#[ignore = "local proprietary DAMOS & OLS differential benchmark (run with --include-ignored)"]
fn local_corpus_damos_and_ols_differential_gates() {
    let Ok(db) = std::env::var("ECU_MASTER_DB") else {
        eprintln!("SKIP: ECU_MASTER_DB not set");
        return;
    };
    if db.trim().is_empty() || !Path::new(&db).exists() {
        return;
    }

    // 1. Audi S4 ME7.1: 8D0907551M XDF (gt) vs DAMOS (cand) against real BIN
    let s4_bin_p = format!("{db}/02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S4_2_7TT_ME7_1_SUITE/8D0907551M-0002.bin");
    let s4_dam_p = format!("{db}/02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S4_2_7TT_ME7_1_SUITE/8D0907551M-0002.dam");
    let s4_xdf_p = format!("{db}/02_CARS/VAG_AUDI_VOLKSWAGEN/AUDI_S4_2_7TT_ME7_1_SUITE/8D0907551M-20190711.xdf");
    if Path::new(&s4_bin_p).exists() {
        let rom = std::fs::read(&s4_bin_p).unwrap();
        let dam_b = std::fs::read(&s4_dam_p).unwrap();
        let dam_s: String = dam_b.iter().map(|&c| c as char).collect();
        let dam_doc = parse_damos(&dam_s).unwrap();
        let dam_defs = damos_to_definitions(&dam_doc, None);
        let xdf_b = std::fs::read(&s4_xdf_p).unwrap();
        let xdf_defs = parse_xdf_full_bytes(&xdf_b).unwrap();
        let prov = verify_pair_provenance("S4_ME71_DAMOS", "ME7.1", &rom, "DAM", &dam_b, &xdf_defs, &["8D0907551M"]);
        assert_eq!(prov.verdict, PairVerdict::ConfirmedMatch);
        let m = evaluate_defs_against_defs(&rom, &xdf_defs, &dam_defs);
        summarize_metrics("AFTER S4 ME7.1 XDF(gt) vs DAMOS(cand)", &m);
        assert!(m.matched_exact_z >= 140 && m.matched_overlap_z == 0);
        assert!(m.tier_structural >= 33 && m.tier_raw_byte >= 33 && m.tier_decoded_val >= 41 && m.tier_eng_unit >= 33);
    }

    // 2. BMW E46 330d EDC15C (4ZB1379): A2L (-0x80000) vs DAMOS (+0x70000) on 512 KiB BMW-330D.OLS ROM
    let dam_4z_p = format!("{db}/02_CARS/BMW/EDC16_320D_330XD/4ZB1379.DAM");
    let a2l_4z_p = format!("{db}/02_CARS/BMW/EDC16_320D_330XD/4ZB1379.A2L");
    let ols_330d_p = format!("{db}/02_CARS/BMW/EDC16_320D_330XD/BMW-330D-0 090799 14-0281010314-788016-DAMOS.OLS");
    if Path::new(&dam_4z_p).exists() && Path::new(&a2l_4z_p).exists() && Path::new(&ols_330d_p).exists() {
        let dam_b = std::fs::read(&dam_4z_p).unwrap();
        let dam_s: String = dam_b.iter().map(|&c| c as char).collect();
        let dam_doc = parse_damos(&dam_s).unwrap();
        let mut dam_defs = damos_to_definitions(&dam_doc, None);
        assert!(dam_doc.spz_objects.len() >= 4440 && dam_defs.maps.len() >= 220);
        for m in &mut dam_defs.maps {
            if m.address < 0x10000 { m.address += 0x70000; }
            if let Some(ax) = &mut m.x_axis { if ax.address < 0x10000 { ax.address += 0x70000; } }
            if let Some(ax) = &mut m.y_axis { if ax.address < 0x10000 { ax.address += 0x70000; } }
        }
        let a2l_b = std::fs::read(&a2l_4z_p).unwrap();
        let a2l_s: String = a2l_b.iter().map(|&c| c as char).collect();
        let a2l_doc = parse_a2l(&a2l_s).unwrap();
        let ols_proj = parse_ols(&std::fs::read(&ols_330d_p).unwrap()).unwrap();
        let rom_330d = &ols_proj.versions[0].rom_data;
        let mut a2l_defs = a2l_to_definitions(&a2l_doc, Some(rom_330d.len()));
        for m in &mut a2l_defs.maps {
            if (0xF0000..0x100000).contains(&m.address) { m.address -= 0x80000; }
            if let Some(ax) = &mut m.x_axis { if (0xF0000..0x100000).contains(&ax.address) { ax.address -= 0x80000; } }
            if let Some(ax) = &mut m.y_axis { if (0xF0000..0x100000).contains(&ax.address) { ax.address -= 0x80000; } }
        }
        let m4z = evaluate_defs_against_defs(rom_330d, &a2l_defs, &dam_defs);
        summarize_metrics("AFTER 4ZB1379 A2L(gt) vs DAMOS(cand) [BMW-330D 512K ROM]", &m4z);
        assert!(m4z.eq_dims >= 100 && m4z.swapped_dims == 0 && m4z.eq_col_major >= 48);
    }

    // 3. BMW ME7.2 X5: e18_000.dam vs X5dam.ols
    let x5_p = format!("{db}/02_CARS/BMW/BOSCH_ME72_V8_M62TU_X5_E39/X5dam.ols");
    let e18_p = format!("{db}/02_CARS/BMW/BOSCH_ME72_V8_M62TU_X5_E39/e18_000.dam");
    if Path::new(&x5_p).exists() && Path::new(&e18_p).exists() {
        let x5_ols = parse_ols(&std::fs::read(&x5_p).unwrap()).unwrap();
        let rom_x5 = &x5_ols.versions[0].rom_data;
        let x5_defs = ols_to_defs_like_app(&x5_ols, Some(rom_x5.len()));
        let e18_b = std::fs::read(&e18_p).unwrap();
        let e18_s: String = e18_b.iter().map(|&c| c as char).collect();
        let e18_dam = parse_damos(&e18_s).unwrap();
        let mut e18_defs = e18_dam.to_definitions_with_endian(None, Some(Endian::Little));
        for m in &mut e18_defs.maps {
            if m.address >= 0x800000 { m.address -= 0x800000; }
            if let Some(ax) = &mut m.x_axis { if ax.address >= 0x800000 { ax.address -= 0x800000; } }
            if let Some(ax) = &mut m.y_axis { if ax.address >= 0x800000 { ax.address -= 0x800000; } }
        }
        let mx5 = evaluate_defs_against_defs(rom_x5, &e18_defs, &x5_defs);
        summarize_metrics("AFTER X5 ME7.2 e18_000.DAM(gt) vs X5dam.OLS(cand)", &mx5);
        assert!(mx5.tier_structural >= 255 && mx5.tier_raw_byte >= 255 && mx5.tier_decoded_val >= 255);
    }

    // 4. VW Passat 1.9 PD EDC16U34 (schema=117): PassatMaps.kp vs VW PASSAT OLS
    let pas_ols_p = format!("{db}/02_CARS/VAG_AUDI_VOLKSWAGEN/PASSAT_1_9TDI_EDC16U34_WINOLS/VW PASSAT 1.9 PD EDC16U34.ols");
    let pas_kp_p = format!("{db}/02_CARS/VAG_AUDI_VOLKSWAGEN/PASSAT_1_9TDI_EDC16U34_WINOLS/PassatMaps.kp");
    if Path::new(&pas_ols_p).exists() && Path::new(&pas_kp_p).exists() {
        let pas_ols = parse_ols(&std::fs::read(&pas_ols_p).unwrap()).unwrap();
        let rom = &pas_ols.versions[0].rom_data;
        let ols_defs = ols_to_defs_like_app(&pas_ols, Some(rom.len()));
        let kp_defs = kp_to_definitions(&std::fs::read(&pas_kp_p).unwrap()).unwrap();
        let mpas = evaluate_defs_against_defs(rom, &kp_defs, &ols_defs);
        summarize_metrics("AFTER OLS Passat_EDC16U34 KP(gt) vs OLS(cand)", &mpas);
        assert!(mpas.matched_exact_z >= 265 && mpas.swapped_dims == 0 && mpas.eq_x_addr >= 260 && mpas.eq_y_addr >= 264);
        assert!(mpas.tier_structural >= 138 && mpas.tier_raw_byte >= 138 && mpas.tier_decoded_val >= 142 && mpas.tier_eng_unit >= 121);
    }

    // 5. BMW R1C9J8B3B MG1 (schema=597): KP vs OLS (legacy M1 base_address=0, row-major)
    let r1_ols_p = format!("{db}/02_CARS/BMW/MG_FLASHER_B58_B48_S58_S55_XDFS/B48 B58 Gen 1/Deprecated/v6.9/R1C9J8B3B/R1C9J8B3B_MultiMap_full_stock_data_Winols_project_CCv6.9_ver1.1.ols");
    let r1_kp_p = format!("{db}/02_CARS/BMW/MG_FLASHER_B58_B48_S58_S55_XDFS/B48 B58 Gen 1/Deprecated/v6.9/R1C9J8B3B/R1C9J8B3B_MultiMap_full.ols_CCv6.9_ver1.1.kp");
    if Path::new(&r1_ols_p).exists() && Path::new(&r1_kp_p).exists() {
        let r1_ols = parse_ols(&std::fs::read(&r1_ols_p).unwrap()).unwrap();
        let rom = &r1_ols.versions[0].rom_data;
        let ols_defs = ols_to_defs_like_app(&r1_ols, Some(rom.len()));
        let kp_defs = kp_to_definitions(&std::fs::read(&r1_kp_p).unwrap()).unwrap();
        let mr1 = evaluate_defs_against_defs(rom, &kp_defs, &ols_defs);
        summarize_metrics("AFTER OLS R1C9J8B3B_v597 KP(gt) vs OLS(cand)", &mr1);
        assert_eq!((mr1.matched_exact_z, mr1.matched_overlap_z, mr1.swapped_dims), (18, 0, 0));
        assert_eq!((mr1.eq_z_addr, mr1.eq_x_addr, mr1.eq_y_addr, mr1.eq_dims), (18, 18, 18, 18));
        assert_eq!((mr1.eq_raw_x_vals, mr1.eq_raw_y_vals), (18, 18));
    }

    // 6. BMW EDC17CP09 (schema=269) full 2 MiB ROM + F32 LE & 167_3000.DAM parse check
    let edc17_p = format!("{db}/02_CARS/BMW/EDC17_CP02_CP09_330D_530D_X5D/BMW EDC17CP09 530D.ols");
    if Path::new(&edc17_p).exists() {
        let proj = parse_ols(&std::fs::read(&edc17_p).unwrap()).unwrap();
        assert_eq!(proj.versions[0].rom_data.len(), 2_097_152);
        assert!(proj.maps.iter().any(|m| m.cell_data_type == 7 && m.data_size == 4));
    }
    let m5_dam_p = format!("{db}/02_CARS/BMW/BMW_E39_M5_S62_MSS52/167_3000.DAM");
    if Path::new(&m5_dam_p).exists() {
        let b = std::fs::read(&m5_dam_p).unwrap();
        let s: String = b.iter().map(|&c| c as char).collect();
        let d = parse_damos(&s).unwrap();
        assert!(d.spz_objects.len() >= 1390 && d.maps.len() >= 1200);
    }
}
