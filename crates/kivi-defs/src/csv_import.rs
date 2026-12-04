//! Character-delimited (CSV / TSV / custom delimiter) XDF definition importer.
//!
//! Supports `ObjType` (`0` = Field ID Header redefinition, `5` = Scalar,
//! `6` = Flag, `7` = Table, `8` = Function) and `X*`/`Y*`/`Z*`/`Bit*` columns.

use crate::model::{
    AxisDef, AxisProvenance, AxisSource, ConstantDef, Definitions, FlagDef, FunctionDef, MapDef,
    MapKind, Scaling,
};
use kivi_core::types::{DType, Endian};
use std::collections::HashMap;

fn parse_csv_hex_or_dec(raw: &str) -> Option<usize> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        return usize::from_str_radix(hex, 16).ok();
    }
    if let Some(hex) = s.strip_prefix('$') {
        return usize::from_str_radix(hex, 16).ok();
    }
    s.parse::<usize>().ok()
}

fn parse_csv_hex_only(raw: &str) -> Option<usize> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let clean = s
        .strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .or_else(|| s.strip_prefix('$'))
        .unwrap_or(s);
    usize::from_str_radix(clean, 16).ok()
}

fn parse_csv_bool(raw: &str) -> bool {
    matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on" | "y"
    )
}

fn make_dtype(bits: usize, signed: bool, endian_le: bool, is_float: bool) -> (DType, Endian) {
    let endian = if endian_le { Endian::Little } else { Endian::Big };
    let dtype = if is_float && bits == 32 {
        DType::F32
    } else {
        match bits {
            16 => {
                if signed {
                    DType::I16
                } else {
                    DType::U16
                }
            }
            32 => {
                if signed {
                    DType::I32
                } else {
                    DType::U32
                }
            }
            _ => {
                if signed {
                    DType::I8
                } else {
                    DType::U8
                }
            }
        }
    };
    (dtype, endian)
}

fn parse_output_type(raw: &str) -> u8 {
    match raw.trim().to_ascii_lowercase().as_str() {
        "float" | "floating" => 1,
        "int" | "integer" | "signed" => 2,
        "hex" | "hexadecimal" => 3,
        "string" | "str" => 4,
        _ => 1,
    }
}

fn split_delimited_row(line: &str, delimiter: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            if in_quotes && chars.peek() == Some(&'"') {
                cur.push('"');
                chars.next();
            } else {
                in_quotes = !in_quotes;
            }
        } else if c == delimiter && !in_quotes {
            out.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(c);
        }
    }
    out.push(cur.trim().to_string());
    out
}

fn detect_delimiter(content: &str) -> char {
    let first = content.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let tabs = first.matches('\t').count();
    let semis = first.matches(';').count();
    let pipes = first.matches('|').count();
    let commas = first.matches(',').count();
    if tabs >= commas && tabs >= semis && tabs >= pipes && tabs > 0 {
        '\t'
    } else if pipes >= commas && pipes >= semis && pipes > 0 {
        '|'
    } else if semis >= commas && semis > 0 {
        ';'
    } else {
        ','
    }
}

fn get_col(cols: &[String], col_map: &HashMap<String, usize>, key: &str) -> String {
    col_map
        .get(&key.to_ascii_lowercase())
        .and_then(|&idx| cols.get(idx))
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn build_col_map(headers: &[String]) -> HashMap<String, usize> {
    let mut map = HashMap::new();
    for (idx, h) in headers.iter().enumerate() {
        let k = h.trim().to_ascii_lowercase();
        if !k.is_empty() {
            map.insert(k, idx);
        }
    }
    map
}

fn parse_axis_from_row(cols: &[String], col_map: &HashMap<String, usize>, prefix: &str, default_len: usize) -> Option<AxisDef> {
    let off_hex = get_col(cols, col_map, &format!("{prefix}OffsetHex"));
    let off_int = get_col(cols, col_map, &format!("{prefix}OffsetInt"));
    let address = parse_csv_hex_only(&off_hex)
        .or_else(|| parse_csv_hex_or_dec(&off_int))
        .unwrap_or(0);
    let bits = get_col(cols, col_map, &format!("{prefix}SizeInBits"))
        .parse::<usize>()
        .ok()
        .filter(|b| matches!(*b, 8 | 16 | 32))
        .unwrap_or(8);
    let signed = parse_csv_bool(&get_col(cols, col_map, &format!("{prefix}Signed")));
    let is_float = parse_csv_bool(&get_col(cols, col_map, &format!("{prefix}FloatingPt")));
    let lsb = parse_csv_bool(&get_col(cols, col_map, &format!("{prefix}LSBFirst")));
    let (dtype, endian) = make_dtype(bits, signed, lsb, is_float);
    let eq = {
        let s = get_col(cols, col_map, &format!("{prefix}Equation"));
        if s.is_empty() { "X".to_string() } else { s }
    };
    let unit = get_col(cols, col_map, &format!("{prefix}Units"));
    let decimals = get_col(cols, col_map, &format!("{prefix}Precision"))
        .parse::<u8>()
        .unwrap_or(2)
        .min(6);
    let output_type = parse_output_type(&get_col(cols, col_map, &format!("{prefix}OutputType")));
    let min_val = get_col(cols, col_map, &format!("{prefix}RangeLow"))
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite());
    let max_val = get_col(cols, col_map, &format!("{prefix}RangeHigh"))
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite());

    if address == 0 && eq == "X" && unit.is_empty() && off_hex.is_empty() && off_int.is_empty() {
        return None;
    }

    Some(AxisDef {
        address,
        length: default_len.max(1),
        dtype,
        endian,
        scaling: Scaling {
            equation: eq,
            unit,
            decimals,
        },
        source: if address > 0 {
            AxisSource::InternalPure
        } else {
            AxisSource::External
        },
        provenance: if address > 0 {
            AxisProvenance::RomBacked
        } else {
            AxisProvenance::Missing
        },
        output_type,
        min_val,
        max_val,
        ..Default::default()
    })
}

/// Parses delimited CSV/TSV parameter rows into unified XDF [`Definitions`].
pub fn parse_delimited_xdf(content: &str, delimiter: Option<char>) -> Result<Definitions, String> {
    let delim = delimiter.unwrap_or_else(|| detect_delimiter(content));
    let mut defs = Definitions::default();
    let mut col_map: Option<HashMap<String, usize>> = None;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        let cols = split_delimited_row(line, delim);
        if cols.is_empty() {
            continue;
        }

        if col_map.is_none() {
            // Accept either an explicit ObjType==0 row followed by header, or direct column-name header row.
            let lower0 = cols[0].to_ascii_lowercase();
            if lower0 == "0" && cols.iter().any(|c| c.eq_ignore_ascii_case("Name") || c.eq_ignore_ascii_case("ObjType")) {
                col_map = Some(build_col_map(&cols));
                continue;
            }
            if cols.iter().any(|c| c.eq_ignore_ascii_case("ObjType") || c.eq_ignore_ascii_case("Name")) {
                col_map = Some(build_col_map(&cols));
                continue;
            }
            return Err("CSV XDF missing column header row with 'ObjType' or 'Name'".to_string());
        }

        let map_ref = col_map.as_ref().expect("col_map checked");
        let obj_raw = get_col(&cols, map_ref, "ObjType");
        if obj_raw == "0"
            && cols.iter().any(|c| {
                c.eq_ignore_ascii_case("Name")
                    || c.eq_ignore_ascii_case("Title")
                    || c.to_ascii_lowercase().contains("offset")
            })
        {
            col_map = Some(build_col_map(&cols));
            continue;
        }

        let obj_type = obj_raw.parse::<u8>().unwrap_or(5);
        let name = {
            let n = get_col(&cols, map_ref, "Name");
            if n.is_empty() {
                format!("Param_{}", defs.maps.len() + defs.constants.len() + defs.flags.len() + 1)
            } else {
                n
            }
        };
        let description = get_col(&cols, map_ref, "Description");
        let category = {
            let c = get_col(&cols, map_ref, "Category");
            if c.is_empty() { "Imported CSV".to_string() } else { c }
        };

        match obj_type {
            // 5 = Scalar Constant
            5 => {
                let addr = parse_csv_hex_only(&get_col(&cols, map_ref, "ZOffsetHex"))
                    .or_else(|| parse_csv_hex_or_dec(&get_col(&cols, map_ref, "ZOffsetInt")))
                    .or_else(|| parse_csv_hex_only(&get_col(&cols, map_ref, "XOffsetHex")))
                    .or_else(|| parse_csv_hex_or_dec(&get_col(&cols, map_ref, "XOffsetInt")))
                    .unwrap_or(0);
                let bits = get_col(&cols, map_ref, "ZSizeInBits")
                    .parse::<usize>()
                    .ok()
                    .or_else(|| get_col(&cols, map_ref, "XSizeInBits").parse::<usize>().ok())
                    .unwrap_or(8);
                let signed = parse_csv_bool(&get_col(&cols, map_ref, "ZSigned"))
                    || parse_csv_bool(&get_col(&cols, map_ref, "XSigned"));
                let is_float = parse_csv_bool(&get_col(&cols, map_ref, "ZFloatingPt"))
                    || parse_csv_bool(&get_col(&cols, map_ref, "XFloatingPt"));
                let lsb = parse_csv_bool(&get_col(&cols, map_ref, "ZLSBFirst"))
                    || parse_csv_bool(&get_col(&cols, map_ref, "XLSBFirst"));
                let (dtype, endian) = make_dtype(bits, signed, lsb, is_float);
                let eq = {
                    let s = get_col(&cols, map_ref, "ZEquation");
                    if !s.is_empty() {
                        s
                    } else {
                        let x = get_col(&cols, map_ref, "XEquation");
                        if x.is_empty() { "X".to_string() } else { x }
                    }
                };
                let unit = {
                    let s = get_col(&cols, map_ref, "ZUnits");
                    if s.is_empty() { get_col(&cols, map_ref, "XUnits") } else { s }
                };
                let decimals = get_col(&cols, map_ref, "ZPrecision")
                    .parse::<u8>()
                    .ok()
                    .or_else(|| get_col(&cols, map_ref, "XPrecision").parse::<u8>().ok())
                    .unwrap_or(2)
                    .min(6);
                defs.constants.push(ConstantDef {
                    id: format!("csv_const_{addr:x}_{}", defs.constants.len() + 1),
                    name,
                    category,
                    address: addr,
                    dtype,
                    endian,
                    scaling: Scaling { equation: eq, unit, decimals },
                    description,
                    ..Default::default()
                });
            }
            // 6 = Bitmask Flag
            6 => {
                let addr = parse_csv_hex_only(&get_col(&cols, map_ref, "ZOffsetHex"))
                    .or_else(|| parse_csv_hex_or_dec(&get_col(&cols, map_ref, "ZOffsetInt")))
                    .or_else(|| parse_csv_hex_only(&get_col(&cols, map_ref, "XOffsetHex")))
                    .or_else(|| parse_csv_hex_or_dec(&get_col(&cols, map_ref, "XOffsetInt")))
                    .unwrap_or(0);
                let bits = get_col(&cols, map_ref, "ZSizeInBits")
                    .parse::<usize>()
                    .ok()
                    .or_else(|| get_col(&cols, map_ref, "XSizeInBits").parse::<usize>().ok())
                    .unwrap_or(8);
                let lsb = parse_csv_bool(&get_col(&cols, map_ref, "ZLSBFirst"))
                    || parse_csv_bool(&get_col(&cols, map_ref, "XLSBFirst"));
                let (dtype, endian) = make_dtype(bits, false, lsb, false);
                let mask = parse_csv_hex_only(&get_col(&cols, map_ref, "BitMask"))
                    .map(|m| m as u32)
                    .or_else(|| {
                        get_col(&cols, map_ref, "BitNumber")
                            .parse::<u32>()
                            .ok()
                            .filter(|&b| b < 32)
                            .map(|b| 1u32 << b)
                    })
                    .unwrap_or(1);
                defs.flags.push(FlagDef {
                    id: format!("csv_flag_{addr:x}_{mask:x}"),
                    name,
                    category,
                    address: addr,
                    dtype,
                    mask,
                    endian,
                    ..Default::default()
                });
            }
            // 7 = Table
            7 => {
                let addr = parse_csv_hex_only(&get_col(&cols, map_ref, "ZOffsetHex"))
                    .or_else(|| parse_csv_hex_or_dec(&get_col(&cols, map_ref, "ZOffsetInt")))
                    .unwrap_or(0);
                let rows = get_col(&cols, map_ref, "RowCount")
                    .parse::<usize>()
                    .unwrap_or(1)
                    .clamp(1, 2048);
                let cols_cnt = get_col(&cols, map_ref, "ColCount")
                    .parse::<usize>()
                    .unwrap_or(1)
                    .clamp(1, 2048);
                let bits = get_col(&cols, map_ref, "ZSizeInBits")
                    .parse::<usize>()
                    .unwrap_or(8);
                let signed = parse_csv_bool(&get_col(&cols, map_ref, "ZSigned"));
                let is_float = parse_csv_bool(&get_col(&cols, map_ref, "ZFloatingPt"));
                let lsb = parse_csv_bool(&get_col(&cols, map_ref, "ZLSBFirst"));
                let (dtype, endian) = make_dtype(bits, signed, lsb, is_float);
                let eq = {
                    let s = get_col(&cols, map_ref, "ZEquation");
                    if s.is_empty() { "X".to_string() } else { s }
                };
                let unit = get_col(&cols, map_ref, "ZUnits");
                let decimals = get_col(&cols, map_ref, "ZPrecision")
                    .parse::<u8>()
                    .unwrap_or(2)
                    .min(6);
                let min_val = get_col(&cols, map_ref, "ZRangeLow")
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite());
                let max_val = get_col(&cols, map_ref, "ZRangeHigh")
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite());
                let x_axis = parse_axis_from_row(&cols, map_ref, "X", cols_cnt);
                let y_axis = parse_axis_from_row(&cols, map_ref, "Y", rows);

                defs.maps.push(MapDef {
                    id: format!("csv_map_{addr:x}_{}", defs.maps.len() + 1),
                    name,
                    category,
                    address: addr,
                    rows,
                    cols: cols_cnt,
                    dtype,
                    endian,
                    scaling: Scaling { equation: eq, unit, decimals },
                    x_axis,
                    y_axis,
                    description,
                    kind: MapKind::Table,
                    min_val,
                    max_val,
                    origin: Some("definition".to_string()),
                    ..Default::default()
                });
            }
            // 8 = Function
            8 => {
                let len = get_col(&cols, map_ref, "RowCount")
                    .parse::<usize>()
                    .ok()
                    .or_else(|| get_col(&cols, map_ref, "ColCount").parse::<usize>().ok())
                    .unwrap_or(8)
                    .clamp(1, 2048);
                let x_axis = parse_axis_from_row(&cols, map_ref, "X", len).unwrap_or_default();
                let y_axis = parse_axis_from_row(&cols, map_ref, "Y", len).unwrap_or_default();
                let uid = format!("csv_fn_{}", defs.functions.len() + 1);
                defs.functions.push(FunctionDef {
                    id: uid.clone(),
                    unique_id: uid,
                    name,
                    category,
                    x_axis,
                    y_axis,
                    description,
                    ..Default::default()
                });
            }
            _ => {}
        }
    }

    Ok(defs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_tab_and_comma_delimited_xdf_rows() {
        let tsv = "\
ObjType\tName\tDescription\tCategory\tZOffsetHex\tZSizeInBits\tZSigned\tZLSBFirst\tZUnits\tZEquation\tZPrecision\tRowCount\tColCount\tXOffsetHex\tXSizeInBits\tBitMask
5\tRev Cut\tHard cut\tLimiters\t$100\t16\tfalse\ttrue\tRPM\tX * 0.5\t0\t\t\t\t\t
6\tVTEC Switch\tSolenoid\tFlags\t0x110\t8\tfalse\tfalse\t\t\t\t\t\t\t\t$80
7\tFuel Map\tMain fuel\tFuel\t0x200\t16\tfalse\ttrue\tAFR\tX * 0.1\t1\t4\t8\t0x180\t16\t";

        let defs = parse_delimited_xdf(tsv, None).expect("parse csv xdf");
        assert_eq!(defs.constants.len(), 1);
        assert_eq!(defs.constants[0].address, 0x100);
        assert_eq!(defs.constants[0].endian, Endian::Little);
        assert_eq!(defs.constants[0].scaling.equation, "X * 0.5");

        assert_eq!(defs.flags.len(), 1);
        assert_eq!(defs.flags[0].address, 0x110);
        assert_eq!(defs.flags[0].mask, 0x80);

        assert_eq!(defs.maps.len(), 1);
        assert_eq!(defs.maps[0].rows, 4);
        assert_eq!(defs.maps[0].cols, 8);
        assert_eq!(defs.maps[0].x_axis.as_ref().unwrap().address, 0x180);
    }
}
