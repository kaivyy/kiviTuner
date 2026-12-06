use super::finalize::{resolve_joined_category, resolve_linked_axes};
use super::types::{
    apply_base_offset, normalize_unique_id, parse_int, parse_type_flags, parse_usize,
    ChecksumRegionState, ConstantState, FlagState, XdfError, MAX_AXIS_POINTS, MAX_TABLE_CELLS,
};
use crate::model::{
    AxisDef, AxisSource, ConstantDef, Definitions, FlagDef, MapDef, MapKind, Scaling,
    XdfChecksumDef,
};
use kivi_core::xdf_primitives::{
    apply_base_offset_checked, normalize_checksum_byte_or_bit_size, normalize_checksum_exact_bits,
};
use std::collections::HashMap;

#[derive(Copy, Clone, PartialEq, Eq)]
enum SectionKind {
    Header,
    Table,
    Constant,
    Flag,
    Checksum,
}

struct LegacyFlagState {
    flag: FlagState,
    cat_ids: [Option<usize>; 3],
    set_mask: Option<u32>,
    bit_num: Option<u32>,
}

struct LegacyAxisSpec<'a> {
    address_raw: usize,
    length: usize,
    bits: usize,
    table_flags: u32,
    addr_step: i32,
    equation: String,
    unit: String,
    decimals: u8,
    output_type: u8,
    min_val: Option<f64>,
    max_val: Option<f64>,
    labels_raw: &'a str,
    link_id: &'a str,
}

#[derive(Default)]
struct LegacyTableState {
    unique_id: String,
    cat_ids: [Option<usize>; 3],
    title: String,
    description: String,
    address: usize,
    has_address: bool,
    bits: usize,
    flags: u32,
    base_flags: u32,
    vis_level: u8,
    equation: String,
    output_type: u8,
    decimals: u8,
    min_val: Option<f64>,
    max_val: Option<f64>,
    rows: usize,
    cols: usize,
    pop_by_col: bool,
    x_units: String,
    y_units: String,
    z_units: String,
    x_labels: String,
    y_labels: String,
    x_eq: String,
    y_eq: String,
    x_out_type: u8,
    y_out_type: u8,
    x_decimals: u8,
    y_decimals: u8,
    x_address: usize,
    x_data_bits: usize,
    x_addr_step: i32,
    x_min: Option<f64>,
    x_max: Option<f64>,
    x_link_id: String,
    y_address: usize,
    y_data_bits: usize,
    y_addr_step: i32,
    y_min: Option<f64>,
    y_max: Option<f64>,
    y_link_id: String,
}

impl LegacyTableState {
    fn with_defaults() -> Self {
        Self {
            bits: 8,
            rows: 1,
            cols: 1,
            output_type: 1,
            x_out_type: 1,
            y_out_type: 1,
            decimals: 2,
            x_decimals: 2,
            y_decimals: 2,
            ..Default::default()
        }
    }
}

pub(super) fn is_legacy_xdf_v111(trimmed: &str) -> bool {
    if trimmed.starts_with('<') {
        return false;
    }
    trimmed.starts_with("XDF\n")
        || trimmed.starts_with("XDF\r\n")
        || trimmed.contains("%%HEADER%%")
}

pub(super) fn parse_legacy_xdf_v111(content: &str) -> Result<Definitions, XdfError> {
    let mut defs = Definitions::default();
    let mut categories: HashMap<usize, String> = HashMap::new();
    let mut base_offset = 0i64;
    let mut base_subtract = 0i64;

    let mut section: Option<SectionKind> = None;
    let mut tbl: Option<LegacyTableState> = None;
    let mut cst: Option<(ConstantState, [Option<usize>; 3])> = None;
    let mut flg: Option<LegacyFlagState> = None;
    let mut chk: Option<(String, String, u32, ChecksumRegionState)> = None;

    let mut lines = content.lines();
    while let Some(raw_line) = lines.next() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        match trimmed {
            "%%HEADER%%" => {
                section = Some(SectionKind::Header);
                continue;
            }
            "%%TABLE%%" => {
                section = Some(SectionKind::Table);
                tbl = Some(LegacyTableState::with_defaults());
                continue;
            }
            "%%CONSTANT%%" => {
                section = Some(SectionKind::Constant);
                cst = Some((
                    ConstantState {
                        bits: 8,
                        equation: "X".to_string(),
                        decimals: 2,
                        output_type: 1,
                        ..Default::default()
                    },
                    [None; 3],
                ));
                continue;
            }
            "%%FLAG%%" => {
                section = Some(SectionKind::Flag);
                flg = Some(LegacyFlagState {
                    flag: FlagState {
                        bits: 8,
                        mask: 1,
                        ..Default::default()
                    },
                    cat_ids: [None; 3],
                    set_mask: None,
                    bit_num: None,
                });
                continue;
            }
            "%%CHECKSUM%%" => {
                section = Some(SectionKind::Checksum);
                chk = Some((
                    String::new(),
                    String::new(),
                    0,
                    ChecksumRegionState {
                        data_bits: 8,
                        sum_bits: 16,
                        ..Default::default()
                    },
                ));
                continue;
            }
            "%%END%%" => {
                match section.take() {
                    Some(SectionKind::Header) => {
                        let mut sorted: Vec<(usize, String)> =
                            categories.iter().map(|(&k, v)| (k, v.clone())).collect();
                        sorted.sort_by_key(|(k, _)| *k);
                        defs.categories = sorted;
                        defs.header.base_offset = base_offset;
                        defs.header.base_subtract = base_subtract != 0;
                    }
                    Some(SectionKind::Table) => {
                        if let Some(t) = tbl.take() {
                            if let Some(mut m) =
                                finalize_legacy_table(t, &categories, base_offset, base_subtract)
                            {
                                let base_id = m.id.clone();
                                if defs.maps.iter().any(|existing| existing.id == m.id) {
                                    if let Some(uid) = m.unique_id.as_deref().filter(|s| !s.is_empty()) {
                                        m.id = format!("{base_id}_{uid}");
                                    }
                                    let mut seq = defs.maps.len() + 1;
                                    while defs.maps.iter().any(|existing| existing.id == m.id) {
                                        m.id = format!("{base_id}_{seq}");
                                        seq += 1;
                                    }
                                }
                                defs.maps.push(m);
                            }
                        }
                    }
                    Some(SectionKind::Constant) => {
                        if let Some((mut c, cat_ids)) = cst.take() {
                            c.cat_mems = collect_cat_mems(&cat_ids, &categories);
                            defs.constants.push(finalize_legacy_constant(
                                c,
                                base_offset,
                                base_subtract,
                            ));
                        }
                    }
                    Some(SectionKind::Flag) => {
                        if let Some(LegacyFlagState {
                            mut flag,
                            cat_ids,
                            set_mask,
                            bit_num,
                        }) = flg.take()
                        {
                            flag.cat_mems = collect_cat_mems(&cat_ids, &categories);
                            if let Some(m) = set_mask.filter(|&v| v != 0) {
                                flag.mask = m;
                            } else if let Some(b) = bit_num {
                                flag.mask = 1u32.checked_shl(b).unwrap_or(1);
                            }
                            let (dtype, endian, _) = parse_type_flags(flag.flags, flag.bits.max(8));
                            let addr = apply_base_offset(flag.address, base_offset, base_subtract);
                            let name = non_empty_or(
                                &flag.title,
                                || format!("Flag_0x{:X}", addr),
                            );
                            let base_flag_id = format!("flag_{:x}_{:x}", addr, flag.mask);
                            let mut flag_id = base_flag_id.clone();
                            let mut fseq = defs.flags.len() + 1;
                            while defs.flags.iter().any(|existing| existing.id == flag_id) {
                                flag_id = format!("{base_flag_id}_{fseq}");
                                fseq += 1;
                            }
                            defs.flags.push(FlagDef {
                                id: flag_id,
                                name,
                                category: resolve_joined_category(&flag.cat_mems, &flag.category),
                                address: addr,
                                dtype,
                                mask: flag.mask,
                                endian,
                                unique_id: (!flag.unique_id.is_empty()).then_some(flag.unique_id),
                                base_flags: flag.base_flags,
                                read_only: (flag.base_flags & 0x02) != 0,
                                vis_level: flag.vis_level,
                                origin: None,
                            });
                        }
                    }
                    Some(SectionKind::Checksum) => {
                        if let Some((id, title, flags, reg)) = chk.take() {
                            if let Some(cs) = finalize_legacy_checksum(
                                defs.checksums.len() + 1,
                                id,
                                title,
                                flags,
                                reg,
                                base_offset,
                                base_subtract,
                            )? {
                                defs.checksums.push(cs);
                            }
                        }
                    }
                    None => {}
                }
                continue;
            }
            _ => {}
        }

        let Some(sec) = section else {
            continue;
        };
        let Some((key, mut raw_val)) = split_kv_line(trimmed) else {
            continue;
        };
        if raw_val.starts_with('"') && !has_closing_quote(&raw_val) {
            for next_line in lines.by_ref() {
                raw_val.push('\n');
                raw_val.push_str(next_line);
                if next_line.trim_end().ends_with('"') {
                    break;
                }
            }
        }

        match sec {
            SectionKind::Header => apply_header_kv(
                key,
                &raw_val,
                &mut defs,
                &mut categories,
                &mut base_offset,
                &mut base_subtract,
            ),
            SectionKind::Table => {
                if let Some(ref mut t) = tbl {
                    apply_table_kv(key, &raw_val, t);
                }
            }
            SectionKind::Constant => {
                if let Some((ref mut c, ref mut cat_ids)) = cst {
                    apply_constant_kv(key, &raw_val, c, cat_ids);
                }
            }
            SectionKind::Flag => {
                if let Some(ref mut f) = flg {
                    apply_flag_kv(
                        key,
                        &raw_val,
                        &mut f.flag,
                        &mut f.cat_ids,
                        &mut f.set_mask,
                        &mut f.bit_num,
                    );
                }
            }
            SectionKind::Checksum => {
                if let Some((ref mut id, ref mut title, ref mut flags, ref mut reg)) = chk {
                    apply_checksum_kv(key, &raw_val, id, title, flags, reg)?;
                }
            }
        }
    }

    resolve_linked_axes(&mut defs);
    Ok(defs)
}

fn split_kv_line(line: &str) -> Option<(&str, String)> {
    let eq_pos = line.find('=')?;
    let lhs = line[..eq_pos].trim();
    let val = line[eq_pos + 1..].trim().to_string();
    let key = lhs.split_whitespace().last()?;
    if key.is_empty() {
        return None;
    }
    Some((key, val))
}

fn has_closing_quote(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() >= 2 && bytes[0] == b'"' && bytes[bytes.len() - 1] == b'"'
}

fn unquote_val(raw: &str) -> String {
    let trimmed = raw.trim();
    let inner = trimmed
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(trimmed);
    let inner = inner.replace("\\r\\n", "\n").replace("\\n", "\n");
    if inner.eq_ignore_ascii_case("(null)") {
        String::new()
    } else {
        inner
    }
}

fn clean_equation(raw: &str) -> String {
    let no_quote = unquote_val(raw);
    let before_th = no_quote.split(",TH|").next().unwrap_or(&no_quote).trim();
    if before_th.is_empty() || before_th.eq_ignore_ascii_case("(null)") {
        "X".to_string()
    } else {
        before_th.to_string()
    }
}

fn parse_cat_slot(key: &str, raw_val: &str, cat_ids: &mut [Option<usize>; 3]) -> bool {
    match key.to_ascii_uppercase().as_str() {
        "CAT0ID" => {
            cat_ids[0] = parse_usize(raw_val).filter(|&v| v < 0xFF);
            true
        }
        "CAT1ID" => {
            cat_ids[1] = parse_usize(raw_val).filter(|&v| v < 0xFF);
            true
        }
        "CAT2ID" => {
            cat_ids[2] = parse_usize(raw_val).filter(|&v| v < 0xFF);
            true
        }
        _ => false,
    }
}

fn collect_cat_mems(cat_ids: &[Option<usize>; 3], categories: &HashMap<usize, String>) -> Vec<(usize, String)> {
    let mut mems = Vec::new();
    for (lvl, id_opt) in cat_ids.iter().enumerate() {
        let Some(cat_val) = id_opt else {
            continue;
        };
        let lookup_idx = if !categories.contains_key(&0) && categories.contains_key(cat_val) {
            *cat_val
        } else if *cat_val > 0 {
            *cat_val - 1
        } else {
            0
        };
        if let Some(name) = categories.get(&lookup_idx) {
            mems.push((lvl, name.clone()));
        }
    }
    mems
}

fn non_empty_or(s: &str, fallback: impl FnOnce() -> String) -> String {
    let t = s.trim();
    if t.is_empty() {
        fallback()
    } else {
        t.to_string()
    }
}

fn apply_header_kv(
    key: &str,
    raw_val: &str,
    defs: &mut Definitions,
    categories: &mut HashMap<usize, String>,
    base_offset: &mut i64,
    base_subtract: &mut i64,
) {
    let upper = key.to_ascii_uppercase();
    match upper.as_str() {
        "FILEVERS" => {
            let v = unquote_val(raw_val);
            if !v.is_empty() {
                defs.header.file_version = Some(v);
            }
        }
        "DEFTITLE" => defs.header.title = unquote_val(raw_val),
        "DESC" => defs.header.description = unquote_val(raw_val),
        "AUTHOR" => defs.header.author = unquote_val(raw_val),
        "BASEOFFSET" => *base_offset = parse_int(raw_val).unwrap_or(0),
        "GENFLAGS" => *base_subtract = parse_int(raw_val).unwrap_or(0) & 0x01,
        _ => {
            if let Some(num) = upper.strip_prefix("CATEGORY") {
                if let Ok(idx) = num.parse::<usize>() {
                    let name = unquote_val(raw_val);
                    if !name.trim().is_empty() {
                        categories.insert(idx, name);
                    }
                }
            }
        }
    }
}

fn apply_table_kv(key: &str, raw_val: &str, t: &mut LegacyTableState) {
    if parse_cat_slot(key, raw_val, &mut t.cat_ids) {
        return;
    }
    match key.to_ascii_uppercase().as_str() {
        "UNIQUEID" => t.unique_id = normalize_unique_id(raw_val),
        "BASEFLAGS" => t.base_flags = parse_usize(raw_val).unwrap_or(0) as u32,
        "VISLEVEL" => t.vis_level = parse_usize(raw_val).unwrap_or(0).min(10) as u8,
        "TITLE" => t.title = unquote_val(raw_val),
        "DESC" => t.description = unquote_val(raw_val),
        "ADDRESS" => {
            if let Some(a) = parse_usize(raw_val) {
                t.address = a;
                t.has_address = true;
            }
        }
        "SIZEINBITS" | "SIZEBITS" => {
            if let Some(b) = parse_usize(raw_val).filter(|&v| matches!(v, 8 | 16 | 32)) {
                t.bits = b;
            }
        }
        "FLAGS" => t.flags = parse_usize(raw_val).unwrap_or(0) as u32,
        "ZEQ" | "EQUATION" => t.equation = clean_equation(raw_val),
        "OUTTYPE" => t.output_type = parse_usize(raw_val).unwrap_or(1).clamp(1, 4) as u8,
        "DECIMALPL" => t.decimals = parse_usize(raw_val).unwrap_or(2).min(6) as u8,
        "RANGELOW" => t.min_val = raw_val.trim().parse::<f64>().ok().filter(|v| v.is_finite()),
        "RANGEHIGH" => t.max_val = raw_val.trim().parse::<f64>().ok().filter(|v| v.is_finite()),
        "ROWS" => t.rows = parse_usize(raw_val).unwrap_or(1).max(1),
        "COLS" => t.cols = parse_usize(raw_val).unwrap_or(1).max(1),
        "POPBYCOL" => t.pop_by_col = parse_usize(raw_val).unwrap_or(0) != 0,
        "XUNITS" => t.x_units = unquote_val(raw_val),
        "YUNITS" => t.y_units = unquote_val(raw_val),
        "ZUNITS" => t.z_units = unquote_val(raw_val),
        "XLABELS" => t.x_labels = raw_val.to_string(),
        "YLABELS" => t.y_labels = raw_val.to_string(),
        "XEQ" | "XLABELEQ" => t.x_eq = clean_equation(raw_val),
        "YEQ" | "YLABELEQ" => t.y_eq = clean_equation(raw_val),
        "XOUTTYPE" => t.x_out_type = parse_usize(raw_val).unwrap_or(1).clamp(1, 4) as u8,
        "YOUTTYPE" => t.y_out_type = parse_usize(raw_val).unwrap_or(1).clamp(1, 4) as u8,
        "XOUTPUTDIG" => t.x_decimals = parse_usize(raw_val).unwrap_or(2).min(6) as u8,
        "YOUTPUTDIG" => t.y_decimals = parse_usize(raw_val).unwrap_or(2).min(6) as u8,
        "XADDRESS" => t.x_address = parse_usize(raw_val).unwrap_or(0),
        "XDATASIZE" => t.x_data_bits = normalize_axis_bits(parse_usize(raw_val).unwrap_or(1)),
        "XADDRSTEP" => t.x_addr_step = parse_int(raw_val).unwrap_or(0) as i32,
        "XAXISMIN" => t.x_min = raw_val.trim().parse::<f64>().ok().filter(|v| v.is_finite()),
        "XAXISMAX" => t.x_max = raw_val.trim().parse::<f64>().ok().filter(|v| v.is_finite()),
        "XLABELLINK" => t.x_link_id = normalize_unique_id(raw_val),
        "YADDRESS" => t.y_address = parse_usize(raw_val).unwrap_or(0),
        "YDATASIZE" => t.y_data_bits = normalize_axis_bits(parse_usize(raw_val).unwrap_or(1)),
        "YADDRSTEP" => t.y_addr_step = parse_int(raw_val).unwrap_or(0) as i32,
        "YAXISMIN" => t.y_min = raw_val.trim().parse::<f64>().ok().filter(|v| v.is_finite()),
        "YAXISMAX" => t.y_max = raw_val.trim().parse::<f64>().ok().filter(|v| v.is_finite()),
        "YLABELLINK" => t.y_link_id = normalize_unique_id(raw_val),
        _ => {}
    }
}

fn normalize_axis_bits(raw: usize) -> usize {
    match raw {
        1 | 8 => 8,
        2 | 16 => 16,
        4 | 32 => 32,
        _ => 8,
    }
}

fn build_legacy_axis(
    spec: LegacyAxisSpec<'_>,
    base_offset: i64,
    base_subtract: i64,
) -> Option<AxisDef> {
    let parsed_labels: Vec<String> = spec
        .labels_raw
        .split(',')
        .map(|s| {
            let t = s.trim();
            if t.eq_ignore_ascii_case("(null)") {
                String::new()
            } else {
                t.to_string()
            }
        })
        .collect();
    let has_labels = parsed_labels.iter().any(|s| !s.is_empty());
    let has_addr = spec.address_raw > 0;
    let has_link = !spec.link_id.is_empty();
    if !has_addr && !has_labels && !has_link {
        return None;
    }

    let (dtype, endian, _) = parse_type_flags(spec.table_flags, spec.bits.max(8));
    let mut values = Vec::new();
    if !has_addr && has_labels {
        let non_empty: Vec<&str> = parsed_labels
            .iter()
            .map(String::as_str)
            .filter(|s| !s.is_empty())
            .collect();
        if !non_empty.is_empty() {
            if let Some(nums) = non_empty
                .iter()
                .map(|s| s.parse::<f64>().ok().filter(|v| v.is_finite()))
                .collect::<Option<Vec<f64>>>()
            {
                values = nums;
            }
        }
    }

    let (source, provenance, state_reason) = if has_addr {
        (AxisSource::InternalPure, crate::model::AxisProvenance::RomBacked, None)
    } else if has_link {
        (AxisSource::LinkedTable, crate::model::AxisProvenance::RomBacked, None)
    } else if has_labels {
        let reason = if values.is_empty() {
            Some("fixed non-numeric or partial legacy XDF axis labels".to_string())
        } else {
            None
        };
        (AxisSource::External, crate::model::AxisProvenance::Fixed, reason)
    } else {
        (
            AxisSource::External,
            if spec.length > 1 {
                crate::model::AxisProvenance::Virtual
            } else {
                crate::model::AxisProvenance::Missing
            },
            Some("legacy XDF axis has no ROM address or fixed labels".to_string()),
        )
    };

    Some(AxisDef {
        address: if has_addr {
            apply_base_offset(spec.address_raw, base_offset, base_subtract)
        } else {
            0
        },
        length: spec.length.clamp(1, MAX_AXIS_POINTS),
        dtype,
        endian,
        scaling: Scaling {
            equation: if spec.equation.is_empty() {
                "X".to_string()
            } else {
                spec.equation
            },
            unit: spec.unit,
            decimals: spec.decimals,
        },
        values,
        source,
        link_obj_id: (!spec.link_id.is_empty()).then_some(spec.link_id.to_string()),
        major_stride_bits: spec.addr_step.saturating_mul(8),
        minor_stride_bits: 0,
        labels: if has_labels { parsed_labels } else { Vec::new() },
        output_type: spec.output_type,
        min_val: spec.min_val,
        max_val: spec.max_val,
        provenance,
        provenance_unverified: provenance == crate::model::AxisProvenance::RomBacked,
        state_reason,
        ..Default::default()
    })
}

fn finalize_legacy_table(
    t: LegacyTableState,
    categories: &HashMap<usize, String>,
    base_offset: i64,
    base_subtract: i64,
) -> Option<MapDef> {
    if !t.has_address || (t.address == 0 && t.x_address == 0 && t.y_address == 0) {
        return None;
    }
    let (dtype, endian, col_major_flag) = parse_type_flags(t.flags, t.bits.max(8));
    let col_major = col_major_flag || t.pop_by_col;
    let address = if t.address > 0 {
        apply_base_offset(t.address, base_offset, base_subtract)
    } else {
        0
    };
    let raw_rows = t.rows.max(1);
    let raw_cols = t.cols.max(1);
    let (rows, cols) = if raw_rows.saturating_mul(raw_cols) > MAX_TABLE_CELLS {
        let clamped_r = raw_rows.min(MAX_TABLE_CELLS);
        let clamped_c = (MAX_TABLE_CELLS / clamped_r.max(1)).max(1);
        (clamped_r, clamped_c)
    } else {
        (raw_rows, raw_cols)
    };
    let cat_mems = collect_cat_mems(&t.cat_ids, categories);
    let name = non_empty_or(&t.title, || format!("Table_0x{:X}", address));

    let x_axis = build_legacy_axis(
        LegacyAxisSpec {
            address_raw: t.x_address,
            length: cols,
            bits: t.x_data_bits.max(8),
            table_flags: t.flags,
            addr_step: t.x_addr_step,
            equation: t.x_eq,
            unit: t.x_units,
            decimals: t.x_decimals,
            output_type: t.x_out_type,
            min_val: t.x_min,
            max_val: t.x_max,
            labels_raw: &t.x_labels,
            link_id: &t.x_link_id,
        },
        base_offset,
        base_subtract,
    );
    let y_axis = build_legacy_axis(
        LegacyAxisSpec {
            address_raw: t.y_address,
            length: rows,
            bits: t.y_data_bits.max(8),
            table_flags: t.flags,
            addr_step: t.y_addr_step,
            equation: t.y_eq,
            unit: t.y_units,
            decimals: t.y_decimals,
            output_type: t.y_out_type,
            min_val: t.y_min,
            max_val: t.y_max,
            labels_raw: &t.y_labels,
            link_id: &t.y_link_id,
        },
        base_offset,
        base_subtract,
    );

    Some(MapDef {
        id: format!("map_{:x}", address),
        name,
        category: resolve_joined_category(&cat_mems, ""),
        address,
        rows,
        cols,
        dtype,
        endian,
        column_major: col_major,
        scaling: Scaling {
            equation: if t.equation.is_empty() {
                "X".to_string()
            } else {
                t.equation
            },
            unit: t.z_units,
            decimals: t.decimals,
        },
        x_axis,
        y_axis,
        description: t.description.trim().to_string(),
        unique_id: (!t.unique_id.is_empty()).then_some(t.unique_id),
        kind: MapKind::Table,
        output_type: t.output_type,
        min_val: t.min_val,
        max_val: t.max_val,
        use_low_range: (t.flags & 0x10) != 0,
        use_high_range: (t.flags & 0x20) != 0,
        origin: Some("definition".to_string()),
        base_flags: t.base_flags,
        read_only: (t.base_flags & 0x02) != 0,
        vis_level: t.vis_level,
        ..Default::default()
    })
}

fn apply_constant_kv(
    key: &str,
    raw_val: &str,
    c: &mut ConstantState,
    cat_ids: &mut [Option<usize>; 3],
) {
    if parse_cat_slot(key, raw_val, cat_ids) {
        return;
    }
    match key.to_ascii_uppercase().as_str() {
        "UNIQUEID" => c.unique_id = normalize_unique_id(raw_val),
        "BASEFLAGS" => c.base_flags = parse_usize(raw_val).unwrap_or(0) as u32,
        "VISLEVEL" => c.vis_level = parse_usize(raw_val).unwrap_or(0).min(10) as u8,
        "TITLE" => c.title = unquote_val(raw_val),
        "DESC" => c.description = unquote_val(raw_val),
        "UNITS" => c.unit = unquote_val(raw_val),
        "SIZEINBITS" | "SIZEBITS" => {
            if let Some(b) = parse_usize(raw_val).filter(|&v| matches!(v, 8 | 16 | 32)) {
                c.bits = b;
            }
        }
        "ADDRESS" => c.address = parse_usize(raw_val).unwrap_or(0),
        "FLAGS" => c.flags = parse_usize(raw_val).unwrap_or(0) as u32,
        "EQUATION" => c.equation = clean_equation(raw_val),
        "OUTTYPE" => c.output_type = parse_usize(raw_val).unwrap_or(1).clamp(1, 4) as u8,
        "DECIMALPL" => c.decimals = parse_usize(raw_val).unwrap_or(2).min(6) as u8,
        "RANGELOW" => c.min_val = raw_val.trim().parse::<f64>().ok().filter(|v| v.is_finite()),
        "RANGEHIGH" => c.max_val = raw_val.trim().parse::<f64>().ok().filter(|v| v.is_finite()),
        _ => {}
    }
}

fn finalize_legacy_constant(
    c: ConstantState,
    base_offset: i64,
    base_subtract: i64,
) -> ConstantDef {
    let (dtype, endian, _) = parse_type_flags(c.flags, c.bits.max(8));
    let addr = apply_base_offset(c.address, base_offset, base_subtract);
    let name = non_empty_or(&c.title, || format!("Constant_0x{:X}", addr));
    ConstantDef {
        id: format!("const_{:x}", addr),
        name,
        category: resolve_joined_category(&c.cat_mems, &c.category),
        address: addr,
        dtype,
        endian,
        scaling: Scaling {
            equation: c.equation,
            unit: c.unit,
            decimals: c.decimals,
        },
        unique_id: (!c.unique_id.is_empty()).then_some(c.unique_id),
        description: c.description.trim().to_string(),
        base_flags: c.base_flags,
        read_only: (c.base_flags & 0x02) != 0,
        vis_level: c.vis_level,
        output_type: c.output_type.max(1),
        min_val: c.min_val,
        max_val: c.max_val,
        use_low_range: (c.flags & 0x10) != 0,
        use_high_range: (c.flags & 0x20) != 0,
        ..Default::default()
    }
}

fn apply_flag_kv(
    key: &str,
    raw_val: &str,
    f: &mut FlagState,
    cat_ids: &mut [Option<usize>; 3],
    set_mask: &mut Option<u32>,
    bit_num: &mut Option<u32>,
) {
    if parse_cat_slot(key, raw_val, cat_ids) {
        return;
    }
    match key.to_ascii_uppercase().as_str() {
        "UNIQUEID" => f.unique_id = normalize_unique_id(raw_val),
        "BASEFLAGS" => f.base_flags = parse_usize(raw_val).unwrap_or(0) as u32,
        "VISLEVEL" => f.vis_level = parse_usize(raw_val).unwrap_or(0).min(10) as u8,
        "TITLE" => f.title = unquote_val(raw_val),
        "SIZEINBITS" | "SIZEBITS" => {
            if let Some(b) = parse_usize(raw_val).filter(|&v| matches!(v, 8 | 16 | 32)) {
                f.bits = b;
            }
        }
        "ADDRESS" => f.address = parse_usize(raw_val).unwrap_or(0),
        "FLAGS" => f.flags = parse_usize(raw_val).unwrap_or(0) as u32,
        "BITNUMBER" => *bit_num = parse_usize(raw_val).map(|b| b as u32),
        "SETMASK" | "SETVALUE" => {
            if let Some(m) = parse_usize(raw_val) {
                *set_mask = Some(m as u32);
            }
        }
        _ => {}
    }
}

fn apply_checksum_kv(
    key: &str,
    raw_val: &str,
    id: &mut String,
    title: &mut String,
    flags: &mut u32,
    reg: &mut ChecksumRegionState,
) -> Result<(), XdfError> {
    match key.to_ascii_uppercase().as_str() {
        "UNIQUEID" => *id = normalize_unique_id(raw_val),
        "TITLE" => *title = unquote_val(raw_val),
        "DATASTART" => {
            if let Some(a) = parse_usize(raw_val) {
                reg.start_address = a;
            }
        }
        "DATAEND" => {
            if let Some(a) = parse_usize(raw_val) {
                reg.end_address = a;
            }
        }
        "STOREADDR" => {
            if let Some(a) = parse_usize(raw_val) {
                reg.store_address = a;
            }
        }
        "DATASIZEBITS" => {
            if let Some(v) = parse_usize(raw_val) {
                reg.data_bits = normalize_checksum_exact_bits(v)
                    .or_else(|| normalize_checksum_byte_or_bit_size(v))
                    .ok_or_else(|| XdfError::Validation(format!("unsupported legacy XDF DataSizeBits '{raw_val}'")))?;
            }
        }
        "SIZEBITS" => {
            if let Some(v) = parse_usize(raw_val) {
                reg.sum_bits = normalize_checksum_exact_bits(v)
                    .or_else(|| normalize_checksum_byte_or_bit_size(v))
                    .ok_or_else(|| XdfError::Validation(format!("unsupported legacy XDF SizeBits '{raw_val}'")))?;
            }
        }
        "CALCMETHOD" => {
            reg.calculation_method = match parse_usize(raw_val) {
                Some(0) => "0".to_string(),
                Some(1) => "1".to_string(),
                Some(n) => n.to_string(),
                None => unquote_val(raw_val),
            };
        }
        "FLAGS" => {
            *flags = parse_usize(raw_val).unwrap_or(0) as u32;
            if (*flags & 0x02) != 0 {
                reg.little_endian = true;
            }
        }
        _ => {}
    }
    Ok(())
}

fn finalize_legacy_checksum(
    idx: usize,
    id: String,
    title: String,
    _flags: u32,
    reg: ChecksumRegionState,
    base_offset: i64,
    base_subtract: i64,
) -> Result<Option<XdfChecksumDef>, XdfError> {
    if reg.start_address == 0 && reg.end_address == 0 && reg.store_address == 0 {
        return Ok(None);
    }
    let base_id = if id.trim().is_empty() {
        format!("checksum_{idx}")
    } else {
        id
    };
    let name = if title.trim().is_empty() {
        format!("Checksum_{base_id}")
    } else {
        title
    };
    let start_address = apply_base_offset_checked(reg.start_address, base_offset, base_subtract != 0)
        .map_err(XdfError::Validation)?;
    let end_address = apply_base_offset_checked(reg.end_address, base_offset, base_subtract != 0)
        .map_err(XdfError::Validation)?;
    let store_address = apply_base_offset_checked(reg.store_address, base_offset, base_subtract != 0)
        .map_err(XdfError::Validation)?;

    Ok(Some(XdfChecksumDef {
        id: base_id,
        name,
        start_address,
        end_address,
        store_address,
        data_bits: if reg.data_bits == 0 { 8 } else { reg.data_bits },
        sum_bits: if reg.sum_bits == 0 { 16 } else { reg.sum_bits },
        little_endian: reg.little_endian,
        calculation_method: reg.calculation_method,
        plugin_module_id: None,
        filename: None,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xdf::parse_xdf_full;
    use kivi_core::types::{DType, Endian};

    #[test]
    fn parses_legacy_v111_tables_constants_flags_checksums_and_base_offset() {
        let raw = r#"XDF
1.110000

%%HEADER%%
	001005 DefTitle         ="Legacy DME"
	001035 BaseOffset       =-32768
	001300 GenFlags         =0x0
	002000 Category0        ="Fuel"
	002001 Category1        ="WOT"
%%END%%

%%TABLE%%
	000002 UniqueID         =0x6CC1
	000100 Cat0ID           =0x1
	000101 Cat1ID           =0x2
	040005 Title            ="Ignition WOT"
	040010 Desc             ="Line 1
Line 2"
	040050 SizeInBits       =0x10
	040100 Address          =0x9000
	040150 Flags            =0x33
	040200 ZEq              =(X*0.75)-22.5,TH|0|0|0|0|
	040210 DecimalPl        =0x1
	040300 Rows             =0x10
	040305 Cols             =0x1
	040325 YUnits           ="RPM"
	040330 ZUnits           ="deg"
	040350 XLabels          =(null)
	040360 YLabels          =800,1200,1600
	040364 YEq              =X,TH|0|0|0|0|
%%END%%

%%CONSTANT%%
	000002 UniqueID         =0x74FC
	020005 Title            ="Rev Limit"
	020020 Units            ="RPM"
	020050 SizeInBits       =0x10
	020100 Address          =0x9200
	020150 Flags            =0x2
	020200 Equation         =X*40,TH|0|0|0|0|
%%END%%

%%FLAG%%
	000002 UniqueID         =0x3702
	030005 Title            ="Option Flag"
	030100 Address          =0x9300
	030200 BitNumber        =0x3
%%END%%

%%CHECKSUM%%
	000002 UniqueID         =0x4968
	010005 Title            ="Main Checksum"
	010010 DataStart        =0xD000
	010015 DataEnd          =0xE7C1
	010025 StoreAddr        =0xE7C2
	010030 CalcMethod       =0x0
	010050 Flags            =0x0
%%END%%
"#;
        let defs = parse_xdf_full(raw).expect("legacy v1.11 should parse");
        assert_eq!(defs.header.title, "Legacy DME");
        assert_eq!(defs.header.base_offset, -32768);
        assert_eq!(defs.maps.len(), 1);
        let m = &defs.maps[0];
        assert_eq!(m.name, "Ignition WOT");
        assert_eq!(m.category, "Fuel / WOT");
        assert_eq!(m.address, 0x1000);
        assert_eq!(m.rows, 16);
        assert_eq!(m.cols, 1);
        assert_eq!(m.dtype, DType::I16);
        assert_eq!(m.endian, Endian::Little);
        assert_eq!(m.scaling.equation, "(X*0.75)-22.5");
        assert_eq!(m.scaling.unit, "deg");
        assert!(m.x_axis.is_none());
        let y = m.y_axis.as_ref().expect("Y axis present");
        assert_eq!(y.source, AxisSource::External);
        assert_eq!(y.provenance, crate::model::AxisProvenance::Fixed);
        assert_eq!(y.values, vec![800.0, 1200.0, 1600.0]);
        assert_eq!(defs.constants.len(), 1);
        assert_eq!(defs.constants[0].address, 0x1200);
        assert_eq!(defs.constants[0].dtype, DType::U16);
        assert_eq!(defs.constants[0].endian, Endian::Little);
        assert_eq!(defs.constants[0].scaling.equation, "X*40");
        assert_eq!(defs.flags.len(), 1);
        assert_eq!(defs.flags[0].address, 0x1300);
        assert_eq!(defs.flags[0].mask, 8);
        assert_eq!(defs.checksums.len(), 1);
        assert_eq!(defs.checksums[0].start_address, 0x5000);
        assert_eq!(defs.checksums[0].store_address, 0x67C2);
    }
}
