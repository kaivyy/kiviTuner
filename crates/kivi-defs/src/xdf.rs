use crate::expr::evaluate_scaling;
use crate::model::{
    axis_element_byte_offset, AxisDef, AxisSource, ConstantDef, Definitions, FlagDef, FunctionDef,
    MapDef, MapKind, MathVarDef, PatchDef, PatchEntryDef, Scaling, ScopedEquation, XdfChecksumDef,
};
use kivi_core::types::{DType, Endian};
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::HashMap;
use thiserror::Error;

pub const MAX_TABLE_CELLS: usize = 65_536;
pub const MAX_AXIS_POINTS: usize = 4_096;
pub const MAX_LINK_DEPTH: usize = 4;

const ENCRYPTED_XDF_MAGIC: [u8; 4] = [0x05, 0x22, 0x97, 0x00];

#[derive(Error, Debug)]
pub enum XdfError {
    #[error("XML parsing error: {0}")]
    Xml(#[from] quick_xml::Error),
    #[error("Encrypted XDF file: {0}")]
    Encrypted(String),
}

fn parse_int(s: &str) -> Option<i64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let (neg, s) = if let Some(stripped) = s.strip_prefix('-') {
        (true, stripped.trim())
    } else {
        (false, s)
    };

    let val = if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        i64::from_str_radix(hex, 16).ok()
    } else {
        s.parse::<i64>()
            .ok()
            .or_else(|| i64::from_str_radix(s, 16).ok())
    };

    val.map(|v| if neg { -v } else { v })
}

fn parse_usize(s: &str) -> Option<usize> {
    parse_int(s).map(|v| v.max(0) as usize)
}

fn parse_f64_opt(s: &str) -> Option<f64> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return None;
    }
    trimmed.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn normalize_unique_id(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Some(hex) = trimmed.strip_prefix("0x").or_else(|| trimmed.strip_prefix("0X")) {
        if let Ok(n) = usize::from_str_radix(hex, 16) {
            return format!("0x{:x}", n);
        }
    }
    if let Ok(n) = trimmed.parse::<usize>() {
        return format!("0x{:x}", n);
    }
    if trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        if let Ok(n) = usize::from_str_radix(trimmed, 16) {
            return format!("0x{:x}", n);
        }
    }
    trimmed.to_ascii_lowercase()
}

/// Extracts strictly increasing numeric axis breakpoints from XDF `<LABEL>` metadata.
fn extract_axis_breakpoints(labels: &[(usize, String)], indexcount: Option<usize>) -> Vec<f64> {
    let count = match indexcount {
        Some(n) if n >= 2 && n <= MAX_AXIS_POINTS => n,
        _ => return Vec::new(),
    };

    if labels.len() != count {
        return Vec::new();
    }

    let mut ordered: Vec<Option<f64>> = vec![None; count];
    for (idx, raw) in labels {
        if *idx >= count {
            return Vec::new();
        }
        let parsed = match raw.trim().parse::<f64>() {
            Ok(v) if v.is_finite() => v,
            _ => return Vec::new(),
        };
        if ordered[*idx].is_some() {
            return Vec::new();
        }
        ordered[*idx] = Some(parsed);
    }

    let values: Vec<f64> = match ordered.into_iter().collect::<Option<Vec<f64>>>() {
        Some(v) => v,
        None => return Vec::new(),
    };

    if !values.windows(2).all(|w| w[1] > w[0]) {
        return Vec::new();
    }

    values
}

/// Builds literal string axis labels (preserving descending, non-monotonic, text, or 16k+ values).
fn build_literal_axis_labels(labels: &[(usize, String)], len: usize) -> Vec<String> {
    if labels.is_empty() {
        return Vec::new();
    }
    let max_idx = labels.iter().map(|(idx, _)| *idx).max().unwrap_or(0);
    let target_len = len.max(max_idx + 1).min(MAX_AXIS_POINTS);
    let mut out = vec![String::new(); target_len];
    for (idx, val) in labels {
        if *idx < target_len {
            out[*idx] = val.trim().to_string();
        }
    }
    while out.len() > len.max(1) && out.last().is_some_and(|s| s.is_empty()) {
        out.pop();
    }
    if out.iter().any(|s| !s.is_empty()) {
        out
    } else {
        Vec::new()
    }
}

fn read_base_offset(e: &quick_xml::events::BytesStart) -> (i64, i64, bool) {
    let mut offset = 0i64;
    let mut subtract = 0i64;
    let mut has_offset_attr = false;
    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner().to_ascii_uppercase();
        let val = String::from_utf8_lossy(&attr.value);
        match key.as_slice() {
            b"OFFSET" => {
                offset = parse_int(&val).unwrap_or(0);
                has_offset_attr = true;
            }
            b"SUBTRACT" => subtract = parse_int(&val).unwrap_or(0),
            _ => {}
        }
    }
    (offset, subtract, has_offset_attr)
}

fn apply_base_offset(address: usize, offset: i64, subtract: i64) -> usize {
    let addr = i64::try_from(address).unwrap_or(i64::MAX);
    let v = if subtract != 0 {
        addr.saturating_sub(offset)
    } else {
        addr.saturating_add(offset)
    };
    v.max(0) as usize
}

fn parse_type_flags(flags: u32, bits: usize) -> (DType, Endian, bool) {
    let signed = (flags & 0x01) != 0;
    let little_endian = (flags & 0x02) != 0;
    let column_major = (flags & 0x04) != 0;
    let is_float = (flags & 0x10000) != 0;

    let endian = if little_endian {
        Endian::Little
    } else {
        Endian::Big
    };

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

    (dtype, endian, column_major)
}

#[derive(Default)]
struct AxisState {
    id: String,
    address: usize,
    address_explicit: bool,
    rows: usize,
    cols: usize,
    rows_explicit: bool,
    cols_explicit: bool,
    bits: usize,
    flags: u32,
    major_stride_bits: i32,
    minor_stride_bits: i32,
    equation: String,
    unit: String,
    decimals: u8,
    has_embedded_data: bool,
    labels: Vec<(usize, String)>,
    indexcount: Option<usize>,
    embed_type: Option<u8>,
    link_obj_id: String,
    da_link_id: String,
    output_type: u8,
    min_val: Option<f64>,
    max_val: Option<f64>,
}

#[derive(Default)]
struct TableState {
    unique_id: String,
    flags: u32,
    title: String,
    category: String,
    cat_mems: Vec<(usize, String)>,
    description: String,
    equation: String,
    axes: HashMap<String, AxisState>,
    cell_equations: Vec<ScopedEquation>,
    math_vars: Vec<MathVarDef>,
    da_link_id: String,
}

#[derive(Default)]
struct FunctionState {
    unique_id: String,
    title: String,
    category: String,
    cat_mems: Vec<(usize, String)>,
    axes: HashMap<String, AxisState>,
}

#[derive(Default)]
struct ConstantState {
    title: String,
    category: String,
    cat_mems: Vec<(usize, String)>,
    address: usize,
    bits: usize,
    flags: u32,
    equation: String,
    unit: String,
    decimals: u8,
}

#[derive(Default)]
struct FlagState {
    title: String,
    category: String,
    cat_mems: Vec<(usize, String)>,
    address: usize,
    bits: usize,
    flags: u32,
    mask: u32,
}

#[derive(Default)]
struct PatchState {
    id: String,
    title: String,
    category: String,
    cat_mems: Vec<(usize, String)>,
    description: String,
    entries: Vec<(String, usize, Vec<u8>, Vec<u8>)>,
}

#[derive(Default)]
struct ChecksumState {
    id: String,
    title: String,
    start_address: usize,
    end_address: usize,
    store_address: usize,
    data_bits: u8,
    sum_bits: u8,
    little_endian: bool,
    calculation_method: String,
    in_region: bool,
}

fn decode_hex_bytes(hex_str: &str) -> Vec<u8> {
    let clean: String = hex_str
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect();
    let mut out = Vec::with_capacity(clean.len() / 2);
    let bytes = clean.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if let Ok(b) = u8::from_str_radix(&clean[i..i + 2], 16) {
            out.push(b);
        }
        i += 2;
    }
    out
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum TextTarget {
    BaseOffset,
    Title,
    Category,
    Description,
    Units,
    DecimalPl,
    Mask,
    IndexCount,
    OutputType,
    MinVal,
    MaxVal,
    DataStart,
    DataEnd,
    StoreAddress,
    DataSize,
    SumSize,
    ChecksumFlags,
    CalculationMethod,
}

fn check_encrypted_header(raw: &[u8]) -> Result<(), XdfError> {
    if raw.starts_with(&ENCRYPTED_XDF_MAGIC) || raw.starts_with(b"\x05\x22") {
        return Err(XdfError::Encrypted(
            "This XDF file is encrypted/protected (binary header 05 22 97 00) and cannot be imported without decryption".to_string(),
        ));
    }
    Ok(())
}

pub fn parse_xdf(xml_content: &str) -> Result<Vec<MapDef>, XdfError> {
    parse_xdf_full(xml_content).map(|defs| defs.maps)
}

/// Parses raw `.xdf` bytes, rejecting encrypted binary XDF headers (`05 22 97 00`) explicitly.
pub fn parse_xdf_full_bytes(bytes: &[u8]) -> Result<Definitions, XdfError> {
    check_encrypted_header(bytes)?;
    let text = String::from_utf8_lossy(bytes);
    let stripped = text.trim_start_matches('\u{feff}');
    parse_xdf_full(stripped)
}

pub fn parse_xdf_full(xml_content: &str) -> Result<Definitions, XdfError> {
    check_encrypted_header(xml_content.as_bytes())?;
    let trimmed = xml_content.trim_start_matches('\u{feff}').trim_start();
    if let Some(first) = trimmed.as_bytes().first() {
        if *first == 0x05 {
            return Err(XdfError::Encrypted(
                "This XDF file is encrypted/protected (binary header 05 22 97 00) and cannot be imported without decryption".to_string(),
            ));
        }
    }

    let mut reader = Reader::from_str(trimmed);
    reader.config_mut().trim_text(true);

    let mut header_categories: HashMap<usize, String> = HashMap::new();
    let mut definitions = Definitions::default();
    let mut base_offset: i64 = 0;
    let mut base_subtract: i64 = 0;

    let mut current_table: Option<TableState> = None;
    let mut current_function: Option<FunctionState> = None;
    let mut current_axis: Option<AxisState> = None;
    let mut current_constant: Option<ConstantState> = None;
    let mut current_flag: Option<FlagState> = None;
    let mut current_patch: Option<PatchState> = None;
    let mut current_checksum: Option<ChecksumState> = None;
    let mut current_label: Option<(usize, String)> = None;
    let mut in_table_math = false;
    let mut text_target: Option<TextTarget> = None;

    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(ref e) => {
                let tag_bytes = e.name().into_inner().to_ascii_uppercase();
                match tag_bytes.as_slice() {
                    b"BASEOFFSET" => {
                        let (off, sub, has_attr) = read_base_offset(e);
                        base_offset = off;
                        base_subtract = sub;
                        if !has_attr {
                            text_target = Some(TextTarget::BaseOffset);
                        }
                    }
                    b"XDFTABLE" => {
                        let mut flags = 0u32;
                        for attr in e.attributes().flatten() {
                            if attr.key.into_inner().eq_ignore_ascii_case(b"flags") {
                                flags =
                                    parse_usize(&String::from_utf8_lossy(&attr.value)).unwrap_or(0)
                                        as u32;
                            }
                        }
                        current_table = Some(TableState {
                            unique_id: normalize_unique_id(&read_uniqueid(e)),
                            flags,
                            category: String::new(),
                            equation: "X".to_string(),
                            ..Default::default()
                        });
                    }
                    b"XDFFUNCTION" => {
                        current_function = Some(FunctionState {
                            unique_id: normalize_unique_id(&read_uniqueid(e)),
                            ..Default::default()
                        });
                    }
                    b"XDFAXIS" => {
                        let mut axis_id = String::new();
                        for attr in e.attributes().flatten() {
                            if attr.key.into_inner().eq_ignore_ascii_case(b"id") {
                                axis_id = String::from_utf8_lossy(&attr.value)
                                    .to_lowercase()
                                    .trim()
                                    .to_string();
                            }
                        }
                        current_axis = Some(AxisState {
                            id: axis_id,
                            bits: 8,
                            rows: 1,
                            cols: 1,
                            equation: "X".to_string(),
                            decimals: 2,
                            output_type: 1,
                            ..Default::default()
                        });
                    }
                    b"EMBEDINFO" => {
                        handle_embedinfo(e, &mut current_axis);
                    }
                    b"DALINK" => {
                        handle_dalink(e, &mut current_axis, &mut current_table);
                    }
                    b"XDFCONSTANT" => {
                        current_constant = Some(ConstantState {
                            category: String::new(),
                            bits: 8,
                            equation: "X".to_string(),
                            decimals: 2,
                            ..Default::default()
                        });
                    }
                    b"XDFFLAG" => {
                        current_flag = Some(FlagState {
                            category: String::new(),
                            bits: 8,
                            mask: 1,
                            ..Default::default()
                        });
                    }
                    b"XDFPATCH" => {
                        current_patch = Some(PatchState {
                            id: read_uniqueid(e),
                            category: String::new(),
                            ..Default::default()
                        });
                    }
                    b"XDFPATCHENTRY" => {
                        handle_patch_entry(e, &mut current_patch);
                    }
                    b"XDFCHECKSUM" => {
                        current_checksum = Some(ChecksumState {
                            id: read_uniqueid(e),
                            data_bits: 8,
                            sum_bits: 16,
                            ..Default::default()
                        });
                    }
                    b"REGION" => {
                        if let Some(ref mut cs) = current_checksum {
                            cs.in_region = true;
                            handle_checksum_region(e, cs);
                        }
                    }
                    b"EMBEDDEDDATA" => {
                        handle_embedded_data(
                            e,
                            &mut current_axis,
                            &mut current_constant,
                            &mut current_flag,
                        );
                    }
                    b"MATH" => {
                        let attached_to_table = current_axis.is_none()
                            && current_constant.is_none()
                            && current_table.is_some();
                        in_table_math = attached_to_table || current_axis.is_some();
                        handle_math(
                            e,
                            &mut current_table,
                            &mut current_axis,
                            &mut current_constant,
                        );
                    }
                    b"VAR" if in_table_math => {
                        handle_math_var(e, base_offset, base_subtract, &mut current_table);
                    }
                    b"LABEL" if current_axis.is_some() => {
                        let (idx, val) = read_label_attrs(e);
                        current_label = Some((idx, val));
                    }
                    b"TITLE" => text_target = Some(TextTarget::Title),
                    b"CATEGORY" => {
                        let mut idx_opt = None;
                        let mut name_opt = None;
                        for attr in e.attributes().flatten() {
                            let key = attr.key.into_inner().to_ascii_uppercase();
                            if key.as_slice() == b"INDEX" {
                                idx_opt = parse_usize(&String::from_utf8_lossy(&attr.value));
                            } else if key.as_slice() == b"NAME" {
                                name_opt = Some(String::from_utf8_lossy(&attr.value).to_string());
                            }
                        }
                        if let (Some(idx), Some(name)) = (idx_opt, name_opt) {
                            header_categories.insert(idx, name);
                        } else {
                            text_target = Some(TextTarget::Category);
                        }
                    }
                    b"CATEGORYINDEX" | b"CATEGORYMEM" => {
                        let is_mem = tag_bytes.as_slice() == b"CATEGORYMEM";
                        handle_category_ref(
                            e,
                            is_mem,
                            &header_categories,
                            &mut current_table,
                            &mut current_function,
                            &mut current_constant,
                            &mut current_flag,
                            &mut current_patch,
                        );
                    }
                    b"DESCRIPTION" => text_target = Some(TextTarget::Description),
                    b"UNITS" => text_target = Some(TextTarget::Units),
                    b"DECIMALPL" => text_target = Some(TextTarget::DecimalPl),
                    b"INDEXCOUNT" => text_target = Some(TextTarget::IndexCount),
                    b"OUTPUTTYPE" => text_target = Some(TextTarget::OutputType),
                    b"MIN" | b"RANGELOW" => text_target = Some(TextTarget::MinVal),
                    b"MAX" | b"RANGEHIGH" => text_target = Some(TextTarget::MaxVal),
                    b"MASK" => text_target = Some(TextTarget::Mask),
                    b"DATASTART" | b"STARTADDRESS"
                        if current_checksum.as_ref().is_some_and(|c| c.in_region) =>
                    {
                        text_target = Some(TextTarget::DataStart);
                    }
                    b"DATAEND" | b"ENDADDRESS"
                        if current_checksum.as_ref().is_some_and(|c| c.in_region) =>
                    {
                        text_target = Some(TextTarget::DataEnd);
                    }
                    b"STOREADDRESS"
                        if current_checksum.as_ref().is_some_and(|c| c.in_region) =>
                    {
                        text_target = Some(TextTarget::StoreAddress);
                    }
                    b"DATASIZE" if current_checksum.as_ref().is_some_and(|c| c.in_region) => {
                        text_target = Some(TextTarget::DataSize);
                    }
                    b"SUMSIZE" if current_checksum.as_ref().is_some_and(|c| c.in_region) => {
                        text_target = Some(TextTarget::SumSize);
                    }
                    b"FLAGS" | b"MMEDTYPEFLAGS"
                        if current_checksum.as_ref().is_some_and(|c| c.in_region) =>
                    {
                        text_target = Some(TextTarget::ChecksumFlags);
                    }
                    b"CALCULATIONMETHOD"
                        if current_checksum.as_ref().is_some_and(|c| c.in_region) =>
                    {
                        text_target = Some(TextTarget::CalculationMethod);
                    }
                    _ => {}
                }
            }
            Event::Empty(ref e) => {
                let tag_bytes = e.name().into_inner().to_ascii_uppercase();
                match tag_bytes.as_slice() {
                    b"BASEOFFSET" => {
                        let (off, sub, _) = read_base_offset(e);
                        base_offset = off;
                        base_subtract = sub;
                    }
                    b"EMBEDDEDDATA" => {
                        handle_embedded_data(
                            e,
                            &mut current_axis,
                            &mut current_constant,
                            &mut current_flag,
                        );
                    }
                    b"EMBEDINFO" => {
                        handle_embedinfo(e, &mut current_axis);
                    }
                    b"DALINK" => {
                        handle_dalink(e, &mut current_axis, &mut current_table);
                    }
                    b"MATH" => {
                        handle_math(
                            e,
                            &mut current_table,
                            &mut current_axis,
                            &mut current_constant,
                        );
                    }
                    b"VAR" if in_table_math => {
                        handle_math_var(e, base_offset, base_subtract, &mut current_table);
                    }
                    b"CATEGORY" => {
                        let mut idx_opt = None;
                        let mut name_opt = None;
                        for attr in e.attributes().flatten() {
                            let key = attr.key.into_inner().to_ascii_uppercase();
                            if key.as_slice() == b"INDEX" {
                                idx_opt = parse_usize(&String::from_utf8_lossy(&attr.value));
                            } else if key.as_slice() == b"NAME" {
                                name_opt = Some(String::from_utf8_lossy(&attr.value).to_string());
                            }
                        }
                        if let (Some(idx), Some(name)) = (idx_opt, name_opt) {
                            header_categories.insert(idx, name);
                        }
                    }
                    b"CATEGORYINDEX" | b"CATEGORYMEM" => {
                        let is_mem = tag_bytes.as_slice() == b"CATEGORYMEM";
                        handle_category_ref(
                            e,
                            is_mem,
                            &header_categories,
                            &mut current_table,
                            &mut current_function,
                            &mut current_constant,
                            &mut current_flag,
                            &mut current_patch,
                        );
                    }
                    b"LABEL" => {
                        if let Some(ref mut axis) = current_axis {
                            let (idx, val) = read_label_attrs(e);
                            axis.labels.push((idx, val));
                        }
                    }
                    b"XDFPATCHENTRY" => {
                        handle_patch_entry(e, &mut current_patch);
                    }
                    b"REGION" => {
                        if let Some(ref mut cs) = current_checksum {
                            handle_checksum_region(e, cs);
                        }
                    }
                    _ => {}
                }
            }
            Event::Text(ref e) => {
                if let Some((ref _idx, ref mut val)) = current_label {
                    let t = e.unescape().unwrap_or_default();
                    if val.is_empty() {
                        val.push_str(&t);
                    }
                    continue;
                }
                if let Some(target) = text_target {
                    let text = e.unescape().unwrap_or_default().to_string();
                    match target {
                        TextTarget::BaseOffset => {
                            if let Some(v) = parse_int(&text) {
                                base_offset = v;
                            }
                        }
                        TextTarget::Title => {
                            if let Some(ref mut t) = current_table {
                                t.title.push_str(&text);
                            } else if let Some(ref mut f) = current_function {
                                f.title.push_str(&text);
                            } else if let Some(ref mut c) = current_constant {
                                c.title.push_str(&text);
                            } else if let Some(ref mut fl) = current_flag {
                                fl.title.push_str(&text);
                            } else if let Some(ref mut p) = current_patch {
                                p.title.push_str(&text);
                            } else if let Some(ref mut cs) = current_checksum {
                                cs.title.push_str(&text);
                            }
                        }
                        TextTarget::Category => {
                            if let Some(ref mut t) = current_table {
                                t.category = text;
                            } else if let Some(ref mut f) = current_function {
                                f.category = text;
                            } else if let Some(ref mut c) = current_constant {
                                c.category = text;
                            } else if let Some(ref mut fl) = current_flag {
                                fl.category = text;
                            } else if let Some(ref mut p) = current_patch {
                                p.category = text;
                            }
                        }
                        TextTarget::Description => {
                            if let Some(ref mut p) = current_patch {
                                p.description.push_str(&text);
                            } else if let Some(ref mut t) = current_table {
                                t.description.push_str(&text);
                            }
                        }
                        TextTarget::Units => {
                            if let Some(ref mut a) = current_axis {
                                a.unit.push_str(&text);
                            } else if let Some(ref mut c) = current_constant {
                                c.unit.push_str(&text);
                            }
                        }
                        TextTarget::DecimalPl => {
                            let decimals = parse_usize(&text).unwrap_or(2).min(10) as u8;
                            if let Some(ref mut a) = current_axis {
                                a.decimals = decimals;
                            } else if let Some(ref mut c) = current_constant {
                                c.decimals = decimals;
                            }
                        }
                        TextTarget::IndexCount => {
                            if let Some(ref mut a) = current_axis {
                                let cnt = parse_usize(&text).unwrap_or(1).min(MAX_AXIS_POINTS);
                                a.indexcount = Some(cnt);
                                if a.cols <= 1 && a.rows <= 1 {
                                    a.cols = cnt;
                                }
                            }
                        }
                        TextTarget::OutputType => {
                            if let Some(ref mut a) = current_axis {
                                if let Some(ot) = parse_usize(&text) {
                                    a.output_type = ot.min(255) as u8;
                                }
                            }
                        }
                        TextTarget::MinVal => {
                            if let Some(ref mut a) = current_axis {
                                a.min_val = parse_f64_opt(&text);
                            }
                        }
                        TextTarget::MaxVal => {
                            if let Some(ref mut a) = current_axis {
                                a.max_val = parse_f64_opt(&text);
                            }
                        }
                        TextTarget::Mask => {
                            if let Some(ref mut f) = current_flag {
                                if let Some(mask) = parse_usize(&text) {
                                    f.mask = mask as u32;
                                }
                            }
                        }
                        TextTarget::DataStart => {
                            if let Some(ref mut cs) = current_checksum {
                                if let Some(addr) = parse_usize(&text) {
                                    cs.start_address = addr;
                                }
                            }
                        }
                        TextTarget::DataEnd => {
                            if let Some(ref mut cs) = current_checksum {
                                if let Some(addr) = parse_usize(&text) {
                                    cs.end_address = addr;
                                }
                            }
                        }
                        TextTarget::StoreAddress => {
                            if let Some(ref mut cs) = current_checksum {
                                if let Some(addr) = parse_usize(&text) {
                                    cs.store_address = addr;
                                }
                            }
                        }
                        TextTarget::DataSize => {
                            if let Some(ref mut cs) = current_checksum {
                                if let Some(v) = parse_usize(&text) {
                                    cs.data_bits = normalize_checksum_bits(v);
                                }
                            }
                        }
                        TextTarget::SumSize => {
                            if let Some(ref mut cs) = current_checksum {
                                if let Some(v) = parse_usize(&text) {
                                    cs.sum_bits = normalize_checksum_bits(v);
                                }
                            }
                        }
                        TextTarget::ChecksumFlags => {
                            if let Some(ref mut cs) = current_checksum {
                                if let Some(flags) = parse_int(&text) {
                                    if (flags & 0x02) != 0 {
                                        cs.little_endian = true;
                                    }
                                }
                            }
                        }
                        TextTarget::CalculationMethod => {
                            if let Some(ref mut cs) = current_checksum {
                                cs.calculation_method = text.trim().to_string();
                            }
                        }
                    }
                }
            }
            Event::End(ref e) => {
                let tag_bytes = e.name().into_inner().to_ascii_uppercase();
                match tag_bytes.as_slice() {
                    b"BASEOFFSET"
                    | b"TITLE"
                    | b"CATEGORY"
                    | b"DESCRIPTION"
                    | b"UNITS"
                    | b"DECIMALPL"
                    | b"INDEXCOUNT"
                    | b"OUTPUTTYPE"
                    | b"MIN"
                    | b"RANGELOW"
                    | b"MAX"
                    | b"RANGEHIGH"
                    | b"MASK"
                    | b"DATASTART"
                    | b"STARTADDRESS"
                    | b"DATAEND"
                    | b"ENDADDRESS"
                    | b"STOREADDRESS"
                    | b"DATASIZE"
                    | b"SUMSIZE"
                    | b"FLAGS"
                    | b"MMEDTYPEFLAGS"
                    | b"CALCULATIONMETHOD" => {
                        text_target = None;
                    }
                    b"LABEL" => {
                        if let (Some(lbl), Some(ref mut axis)) =
                            (current_label.take(), &mut current_axis)
                        {
                            axis.labels.push(lbl);
                        }
                    }
                    b"MATH" => {
                        in_table_math = false;
                    }
                    b"XDFAXIS" => {
                        if let Some(axis) = current_axis.take() {
                            if let Some(ref mut table) = current_table {
                                table.axes.insert(axis.id.clone(), axis);
                            } else if let Some(ref mut func) = current_function {
                                func.axes.insert(axis.id.clone(), axis);
                            }
                        }
                    }
                    b"XDFFUNCTION" => {
                        if let Some(func) = current_function.take() {
                            let category = resolve_joined_category(&func.cat_mems, &func.category);
                            let x_axis = func
                                .axes
                                .get("x")
                                .map(|x| finalize_axis(x, x.cols.max(x.rows).max(1), base_offset, base_subtract))
                                .unwrap_or_default();
                            let y_axis = func
                                .axes
                                .get("y")
                                .map(|y| finalize_axis(y, y.rows.max(y.cols).max(1), base_offset, base_subtract))
                                .unwrap_or_default();
                            let id = if func.unique_id.is_empty() {
                                format!("func_{}", definitions.functions.len() + 1)
                            } else {
                                func.unique_id.clone()
                            };
                            let name = if func.title.trim().is_empty() {
                                format!("Function_{id}")
                            } else {
                                func.title.trim().to_string()
                            };
                            definitions.functions.push(FunctionDef {
                                id: id.clone(),
                                unique_id: id,
                                name,
                                category,
                                x_axis,
                                y_axis,
                            });
                        }
                    }
                    b"XDFTABLE" => {
                        if let Some(table) = current_table.take() {
                            if let Some(mut map_def) =
                                finalize_table(table, base_offset, base_subtract)
                            {
                                if definitions.maps.iter().any(|m| m.id == map_def.id) {
                                    let suffix = map_def
                                        .unique_id
                                        .as_deref()
                                        .filter(|s| !s.is_empty())
                                        .map(ToString::to_string)
                                        .unwrap_or_else(|| (definitions.maps.len() + 1).to_string());
                                    map_def.id = format!("{}_{}", map_def.id, suffix);
                                }
                                definitions.maps.push(map_def);
                            }
                        }
                    }
                    b"XDFCONSTANT" => {
                        if let Some(constant) = current_constant.take() {
                            let (dtype, endian, _) =
                                parse_type_flags(constant.flags, constant.bits);
                            let name = if constant.title.trim().is_empty() {
                                format!("Constant_0x{:X}", constant.address)
                            } else {
                                constant.title.trim().to_string()
                            };
                            let category =
                                resolve_joined_category(&constant.cat_mems, &constant.category);
                            let constant_address =
                                apply_base_offset(constant.address, base_offset, base_subtract);
                            let id = format!("const_{:x}", constant_address);
                            definitions.constants.push(ConstantDef {
                                id,
                                name,
                                category,
                                address: constant_address,
                                dtype,
                                endian,
                                scaling: Scaling {
                                    equation: constant.equation,
                                    unit: constant.unit,
                                    decimals: constant.decimals,
                                },
                            });
                        }
                    }
                    b"XDFFLAG" => {
                        if let Some(flag) = current_flag.take() {
                            let (dtype, endian, _) = parse_type_flags(flag.flags, flag.bits);
                            let name = if flag.title.trim().is_empty() {
                                format!("Flag_0x{:X}", flag.address)
                            } else {
                                flag.title.trim().to_string()
                            };
                            let category = resolve_joined_category(&flag.cat_mems, &flag.category);
                            let flag_address =
                                apply_base_offset(flag.address, base_offset, base_subtract);
                            let id = format!("flag_{:x}_{:x}", flag_address, flag.mask);
                            definitions.flags.push(FlagDef {
                                id,
                                name,
                                category,
                                address: flag_address,
                                dtype,
                                mask: flag.mask,
                                endian,
                            });
                        }
                    }
                    b"REGION" => {
                        if let Some(ref mut cs) = current_checksum {
                            cs.in_region = false;
                        }
                    }
                    b"XDFPATCH" => {
                        if let Some(patch) = current_patch.take() {
                            let idx = definitions.patches.len() + 1;
                            let id = if patch.id.trim().is_empty() {
                                format!("patch_{idx}")
                            } else {
                                patch.id.trim().to_string()
                            };
                            let name = if patch.title.trim().is_empty() {
                                format!("Patch_{id}")
                            } else {
                                patch.title.trim().to_string()
                            };
                            let category = resolve_joined_category(&patch.cat_mems, &patch.category);
                            let entries = patch
                                .entries
                                .into_iter()
                                .map(|(ename, addr, patch_data, base_data)| PatchEntryDef {
                                    name: ename,
                                    address: apply_base_offset(addr, base_offset, base_subtract),
                                    patch_data,
                                    base_data,
                                })
                                .collect();
                            definitions.patches.push(PatchDef {
                                id,
                                name,
                                category,
                                description: patch.description.trim().to_string(),
                                entries,
                            });
                        }
                    }
                    b"XDFCHECKSUM" => {
                        if let Some(cs) = current_checksum.take() {
                            let idx = definitions.checksums.len() + 1;
                            let id = if cs.id.trim().is_empty() {
                                format!("checksum_{idx}")
                            } else {
                                cs.id.trim().to_string()
                            };
                            let name = if cs.title.trim().is_empty() {
                                format!("Checksum_{id}")
                            } else {
                                cs.title.trim().to_string()
                            };
                            definitions.checksums.push(XdfChecksumDef {
                                id,
                                name,
                                start_address: apply_base_offset(
                                    cs.start_address,
                                    base_offset,
                                    base_subtract,
                                ),
                                end_address: apply_base_offset(
                                    cs.end_address,
                                    base_offset,
                                    base_subtract,
                                ),
                                store_address: apply_base_offset(
                                    cs.store_address,
                                    base_offset,
                                    base_subtract,
                                ),
                                data_bits: if cs.data_bits == 0 { 8 } else { cs.data_bits },
                                sum_bits: if cs.sum_bits == 0 { 16 } else { cs.sum_bits },
                                little_endian: cs.little_endian,
                                calculation_method: cs.calculation_method,
                            });
                        }
                    }
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }

    resolve_linked_axes(&mut definitions);

    Ok(definitions)
}

fn finalize_axis(
    axis: &AxisState,
    fallback_len: usize,
    base_offset: i64,
    base_subtract: i64,
) -> AxisDef {
    let (dtype, endian, _) = parse_type_flags(axis.flags, axis.bits);
    let len = if axis.cols > 1 {
        axis.cols
    } else if axis.rows > 1 {
        axis.rows
    } else if let Some(cnt) = axis.indexcount {
        cnt.max(1)
    } else {
        fallback_len.max(1)
    }
    .min(MAX_AXIS_POINTS);

    let source = match axis.embed_type {
        Some(1) => AxisSource::InternalPure,
        Some(2) => AxisSource::LinkedFunction,
        Some(3) => AxisSource::LinkedTable,
        _ => {
            if !axis.labels.is_empty() {
                AxisSource::External
            } else if axis.address_explicit {
                AxisSource::InternalPure
            } else {
                AxisSource::External
            }
        }
    };

    let address = if axis.has_embedded_data && axis.address_explicit {
        apply_base_offset(axis.address, base_offset, base_subtract)
    } else {
        axis.address
    };

    let literal_labels = build_literal_axis_labels(&axis.labels, len);
    let values = extract_axis_breakpoints(&axis.labels, axis.indexcount);

    let major_stride_bits = if axis.major_stride_bits == axis.bits as i32 {
        0
    } else {
        axis.major_stride_bits
    };
    let minor_stride_bits = if axis.minor_stride_bits == axis.bits as i32 {
        0
    } else {
        axis.minor_stride_bits
    };

    AxisDef {
        address,
        length: len,
        dtype,
        endian,
        scaling: Scaling {
            equation: axis.equation.clone(),
            unit: axis.unit.clone(),
            decimals: axis.decimals,
        },
        values,
        source,
        link_obj_id: if axis.link_obj_id.is_empty() {
            None
        } else {
            Some(axis.link_obj_id.clone())
        },
        major_stride_bits,
        minor_stride_bits,
        labels: literal_labels,
        output_type: axis.output_type,
        min_val: axis.min_val,
        max_val: axis.max_val,
        use_low_range: false,
        use_high_range: false,
        da_link_id: if axis.da_link_id.is_empty() {
            None
        } else {
            Some(axis.da_link_id.clone())
        },
    }
}

fn finalize_table(
    table: TableState,
    base_offset: i64,
    base_subtract: i64,
) -> Option<MapDef> {
    let z_axis = table.axes.get("z");
    let x_axis_raw = table.axes.get("x");
    let y_axis_raw = table.axes.get("y");

    let address = z_axis.map(|z| z.address).unwrap_or(0);
    let has_z_embedded = z_axis.is_some_and(|z| z.has_embedded_data);
    if !has_z_embedded && address == 0 {
        return None;
    }

    let (rows, cols, dtype, endian, col_major) = if let Some(z) = z_axis {
        let (dt, end, cm) = parse_type_flags(z.flags, z.bits);
        let y_axis_len = y_axis_raw.and_then(|y| {
            y.indexcount
                .or((y.rows > 1).then_some(y.rows))
                .or((y.cols > 1).then_some(y.cols))
                .or((!y.labels.is_empty()).then_some(y.labels.len()))
        });
        let x_axis_len = x_axis_raw.and_then(|x| {
            x.indexcount
                .or((x.cols > 1).then_some(x.cols))
                .or((x.rows > 1).then_some(x.rows))
                .or((!x.labels.is_empty()).then_some(x.labels.len()))
        });
        let r = if z.rows_explicit {
            z.rows
        } else {
            z.indexcount.or(y_axis_len).unwrap_or(z.rows)
        }
        .max(1);
        let c = if z.cols_explicit {
            z.cols
        } else {
            z.indexcount.or(x_axis_len).unwrap_or(z.cols)
        }
        .max(1);
        (r, c, dt, end, cm)
    } else {
        (1, 1, DType::U8, Endian::Big, false)
    };

    // Guard total table allocation safely at MAX_TABLE_CELLS (65,536).
    let (safe_rows, safe_cols) = if rows.saturating_mul(cols) > MAX_TABLE_CELLS {
        let clamped_r = rows.min(MAX_TABLE_CELLS);
        let clamped_c = (MAX_TABLE_CELLS / clamped_r.max(1)).max(1);
        (clamped_r, clamped_c)
    } else {
        (rows, cols)
    };

    let (equation, unit, decimals, output_type, z_min, z_max) = if let Some(z) = z_axis {
        (
            if z.equation.is_empty() {
                table.equation.clone()
            } else {
                z.equation.clone()
            },
            z.unit.clone(),
            z.decimals,
            z.output_type,
            z.min_val,
            z.max_val,
        )
    } else {
        (table.equation.clone(), String::new(), 2, 1, None, None)
    };

    let should_emit_axis = |ax: &AxisState| {
        ax.has_embedded_data
            || !ax.labels.is_empty()
            || !ax.link_obj_id.is_empty()
            || !ax.da_link_id.is_empty()
            || matches!(ax.embed_type, Some(1..=3))
    };

    let x_axis = x_axis_raw.and_then(|x| {
        if should_emit_axis(x) {
            Some(finalize_axis(x, safe_cols, base_offset, base_subtract))
        } else {
            None
        }
    });

    let y_axis = y_axis_raw.and_then(|y| {
        if should_emit_axis(y) {
            Some(finalize_axis(y, safe_rows, base_offset, base_subtract))
        } else {
            None
        }
    });

    let name = if table.title.trim().is_empty() {
        format!("Table_0x{:X}", address)
    } else {
        table.title.trim().to_string()
    };

    let category = resolve_joined_category(&table.cat_mems, &table.category);
    let address = apply_base_offset(address, base_offset, base_subtract);
    let id = format!("map_{:x}", address);

    let use_low_range = (table.flags & 0x10) != 0;
    let use_high_range = (table.flags & 0x20) != 0;

    Some(MapDef {
        id,
        name,
        category,
        address,
        rows: safe_rows,
        cols: safe_cols,
        dtype,
        endian,
        column_major: col_major,
        major_stride_bits: z_axis
            .map(|z| {
                if z.major_stride_bits == z.bits as i32 {
                    0
                } else {
                    z.major_stride_bits
                }
            })
            .unwrap_or(0),
        minor_stride_bits: z_axis
            .map(|z| {
                if z.minor_stride_bits == z.bits as i32 {
                    0
                } else {
                    z.minor_stride_bits
                }
            })
            .unwrap_or(0),
        scaling: Scaling {
            equation,
            unit,
            decimals,
        },
        x_axis,
        y_axis,
        description: table.description.trim().to_string(),
        unique_id: if table.unique_id.is_empty() {
            None
        } else {
            Some(table.unique_id)
        },
        kind: MapKind::Table,
        bit_mask: None,
        output_type,
        min_val: z_min,
        max_val: z_max,
        use_low_range,
        use_high_range,
        cell_equations: table.cell_equations,
        math_vars: table.math_vars,
        da_link_id: if table.da_link_id.is_empty() {
            None
        } else {
            Some(table.da_link_id)
        },
        origin: Some("definition".to_string()),
    })
}

fn resolve_joined_category(cat_mems: &[(usize, String)], fallback: &str) -> String {
    if !cat_mems.is_empty() {
        let mut sorted = cat_mems.to_vec();
        sorted.sort_by_key(|(lvl, _)| *lvl);
        let mut parts: Vec<String> = Vec::new();
        for (_, name) in sorted {
            let trimmed = name.trim();
            if !trimmed.is_empty() && !parts.iter().any(|p| p == trimmed) {
                parts.push(trimmed.to_string());
            }
        }
        if !parts.is_empty() {
            return parts.join(" / ");
        }
    }
    let fb = fallback.trim();
    if fb.is_empty() {
        "Other".to_string()
    } else {
        fb.to_string()
    }
}

type TableLinkMeta = (usize, usize, usize, DType, Endian, i32, i32, Scaling);

fn resolve_linked_axes(definitions: &mut Definitions) {
    let mut table_lookup: HashMap<String, TableLinkMeta> = HashMap::new();
    for m in &definitions.maps {
        if let Some(ref uid) = m.unique_id {
            table_lookup.insert(
                uid.clone(),
                (
                    m.address,
                    m.rows,
                    m.cols,
                    m.dtype,
                    m.endian,
                    m.major_stride_bits,
                    m.minor_stride_bits,
                    m.scaling.clone(),
                ),
            );
        }
    }

    let mut func_lookup: HashMap<String, AxisDef> = HashMap::new();
    for f in &definitions.functions {
        let chosen = if f.y_axis.address > 0 || !f.y_axis.labels.is_empty() {
            f.y_axis.clone()
        } else {
            f.x_axis.clone()
        };
        func_lookup.insert(f.unique_id.clone(), chosen);
    }

    for _pass in 0..MAX_LINK_DEPTH {
        let mut any_changed = false;
        for m in &mut definitions.maps {
            for (axis_slot, fallback_len) in [(&mut m.x_axis, m.cols), (&mut m.y_axis, m.rows)] {
                let Some(axis) = axis_slot.as_mut() else {
                    continue;
                };
                match axis.source {
                    AxisSource::LinkedTable => {
                        let Some(ref link_id) = axis.link_obj_id else {
                            axis.source = AxisSource::External;
                            continue;
                        };
                        if let Some((addr, t_rows, t_cols, dt, end, maj, min, sc)) =
                            table_lookup.get(link_id)
                        {
                            let target_len = (*t_rows).max(*t_cols).min(MAX_AXIS_POINTS);
                            let next_len = if axis.length > 1 {
                                axis.length.min(MAX_AXIS_POINTS)
                            } else if target_len > 0 {
                                target_len
                            } else {
                                fallback_len.clamp(1, MAX_AXIS_POINTS)
                            };
                            if axis.address != *addr || axis.length != next_len {
                                any_changed = true;
                            }
                            axis.address = *addr;
                            axis.length = next_len;
                            axis.dtype = *dt;
                            axis.endian = *end;
                            axis.major_stride_bits = *maj;
                            axis.minor_stride_bits = *min;
                            axis.scaling = sc.clone();
                        } else {
                            // Unresolvable link: do not hydrate bogus offset 0 bytes.
                            axis.source = AxisSource::External;
                        }
                    }
                    AxisSource::LinkedFunction => {
                        let Some(ref link_id) = axis.link_obj_id else {
                            axis.source = AxisSource::External;
                            continue;
                        };
                        if let Some(f_ax) = func_lookup.get(link_id) {
                            let next_len = if axis.length > 1 {
                                axis.length
                            } else {
                                f_ax.length.max(fallback_len).max(1)
                            }
                            .min(MAX_AXIS_POINTS);
                            axis.address = f_ax.address;
                            axis.length = next_len;
                            axis.dtype = f_ax.dtype;
                            axis.endian = f_ax.endian;
                            axis.major_stride_bits = f_ax.major_stride_bits;
                            axis.minor_stride_bits = f_ax.minor_stride_bits;
                            axis.scaling = f_ax.scaling.clone();
                            if !f_ax.labels.is_empty() && axis.labels.is_empty() {
                                axis.labels = f_ax.labels.clone();
                            }
                            if !f_ax.values.is_empty() && axis.values.is_empty() {
                                axis.values = f_ax.values.clone();
                            }
                            any_changed = true;
                        } else {
                            axis.source = AxisSource::External;
                        }
                    }
                    _ => {}
                }
            }
        }
        if !any_changed {
            break;
        }
    }
}

fn read_rom_axis_value(rom: &[u8], off: usize, dtype: DType, endian: Endian) -> Option<f64> {
    let sz = dtype.byte_size();
    if off.checked_add(sz).is_none_or(|end| end > rom.len()) {
        return None;
    }
    let slice = &rom[off..off + sz];
    let val = match (dtype, endian) {
        (DType::U8, _) => slice[0] as f64,
        (DType::I8, _) => (slice[0] as i8) as f64,
        (DType::U16, Endian::Little) => u16::from_le_bytes([slice[0], slice[1]]) as f64,
        (DType::U16, Endian::Big) => u16::from_be_bytes([slice[0], slice[1]]) as f64,
        (DType::I16, Endian::Little) => i16::from_le_bytes([slice[0], slice[1]]) as f64,
        (DType::I16, Endian::Big) => i16::from_be_bytes([slice[0], slice[1]]) as f64,
        (DType::U32, Endian::Little) => {
            u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]) as f64
        }
        (DType::U32, Endian::Big) => {
            u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]) as f64
        }
        (DType::I32, Endian::Little) => {
            i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]) as f64
        }
        (DType::I32, Endian::Big) => {
            i32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]) as f64
        }
        (DType::F32, Endian::Little) => {
            f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]) as f64
        }
        (DType::F32, Endian::Big) => {
            f32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]) as f64
        }
    };
    val.is_finite().then_some(val)
}

fn format_axis_label(val: f64, decimals: u8) -> String {
    let dec = usize::from(decimals.min(6));
    let factor = 10f64.powi(dec as i32);
    let rounded = (val * factor).round() / factor;
    let clean = if rounded.abs() < 1e-12 { 0.0 } else { rounded };
    format!("{:.*}", dec, clean)
}

fn hydrate_single_axis(axis: &mut AxisDef, rom: &[u8]) {
    let rom_backed = matches!(
        axis.source,
        AxisSource::InternalPure | AxisSource::LinkedFunction | AxisSource::LinkedTable
    ) || (axis.source == AxisSource::External && axis.address > 0);
    if !rom_backed {
        return;
    }
    if axis.length == 0 || axis.length > MAX_AXIS_POINTS {
        return;
    }

    let mut scaled_vals = Vec::with_capacity(axis.length);
    for idx in 0..axis.length {
        let off = axis_element_byte_offset(axis, idx);
        let Some(raw) = read_rom_axis_value(rom, off, axis.dtype, axis.endian) else {
            return;
        };
        let Ok(scaled) = evaluate_scaling(&axis.scaling.equation, raw) else {
            return;
        };
        if !scaled.is_finite() {
            return;
        }
        scaled_vals.push(scaled);
    }

    axis.labels = scaled_vals
        .iter()
        .map(|v| format_axis_label(*v, axis.scaling.decimals))
        .collect();

    let strictly_inc = scaled_vals.len() >= 2 && scaled_vals.windows(2).all(|w| w[1] > w[0]);
    let strictly_dec = scaled_vals.len() >= 2 && scaled_vals.windows(2).all(|w| w[1] < w[0]);
    if strictly_inc || strictly_dec {
        axis.values = scaled_vals;
    } else {
        axis.values.clear();
    }
}

/// Hydrates ROM-embedded (`type="1"`) and linked (`type="2|3"`) X/Y axis values & labels from `rom`.
pub fn hydrate_maps_axes_from_rom(maps: &mut [MapDef], rom: &[u8]) {
    for m in maps {
        if let Some(ref mut x) = m.x_axis {
            hydrate_single_axis(x, rom);
        }
        if let Some(ref mut y) = m.y_axis {
            hydrate_single_axis(y, rom);
        }
    }
}

/// Hydrates both map axes and function axes inside [`Definitions`] from `rom`.
pub fn hydrate_definitions_axes_from_rom(defs: &mut Definitions, rom: &[u8]) {
    hydrate_maps_axes_from_rom(&mut defs.maps, rom);
    for f in &mut defs.functions {
        hydrate_single_axis(&mut f.x_axis, rom);
        hydrate_single_axis(&mut f.y_axis, rom);
    }
}

/// Flattens parsed XDF tables, constants, and flags into workspace-uniform `MapDef` items.
pub fn definitions_to_workspace_maps(defs: &Definitions) -> Vec<MapDef> {
    let mut out = Vec::with_capacity(defs.maps.len() + defs.constants.len() + defs.flags.len());
    for m in &defs.maps {
        let mut copy = m.clone();
        copy.kind = MapKind::Table;
        if copy.origin.is_none() {
            copy.origin = Some("definition".to_string());
        }
        out.push(copy);
    }
    for c in &defs.constants {
        out.push(MapDef {
            id: c.id.clone(),
            name: c.name.clone(),
            category: c.category.clone(),
            address: c.address,
            rows: 1,
            cols: 1,
            dtype: c.dtype,
            endian: c.endian,
            scaling: c.scaling.clone(),
            kind: MapKind::Constant,
            origin: Some("definition".to_string()),
            ..Default::default()
        });
    }
    for f in &defs.flags {
        out.push(MapDef {
            id: f.id.clone(),
            name: f.name.clone(),
            category: f.category.clone(),
            address: f.address,
            rows: 1,
            cols: 1,
            dtype: f.dtype,
            endian: f.endian,
            scaling: Scaling::raw(f.dtype),
            kind: MapKind::Flag,
            bit_mask: Some(f.mask),
            origin: Some("definition".to_string()),
            ..Default::default()
        });
    }
    out
}

fn read_label_attrs(e: &quick_xml::events::BytesStart) -> (usize, String) {
    let mut idx = 0usize;
    let mut val = String::new();
    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner().to_ascii_uppercase();
        if key.as_slice() == b"INDEX" {
            idx = parse_usize(&String::from_utf8_lossy(&attr.value)).unwrap_or(0);
        } else if key.as_slice() == b"VALUE" {
            val = String::from_utf8_lossy(&attr.value).to_string();
        }
    }
    (idx, val)
}

#[allow(clippy::too_many_arguments)]
fn handle_category_ref(
    e: &quick_xml::events::BytesStart,
    is_mem: bool,
    header_categories: &HashMap<usize, String>,
    current_table: &mut Option<TableState>,
    current_function: &mut Option<FunctionState>,
    current_constant: &mut Option<ConstantState>,
    current_flag: &mut Option<FlagState>,
    current_patch: &mut Option<PatchState>,
) {
    let mut level = 0usize;
    let mut raw_cat: Option<usize> = None;

    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner().to_ascii_uppercase();
        let val_str = String::from_utf8_lossy(&attr.value);
        if key.as_slice() == b"INDEX" {
            if is_mem {
                level = parse_usize(&val_str).unwrap_or(0);
            } else {
                raw_cat = parse_usize(&val_str);
            }
        } else if key.as_slice() == b"CATEGORY" {
            raw_cat = parse_usize(&val_str);
        }
    }

    let Some(cat_val) = raw_cat else {
        return;
    };

    // XDF <CATEGORYMEM category="N" /> is 1-based when header <CATEGORY> starts at 0;
    // when header categories themselves omit 0 and start at 1 (or legacy exports emit 0), preserve exact lookup.
    let lookup_idx = if is_mem {
        if !header_categories.contains_key(&0) && header_categories.contains_key(&cat_val) {
            cat_val
        } else if cat_val > 0 {
            cat_val - 1
        } else {
            0
        }
    } else {
        cat_val
    };

    let Some(cat_name) = header_categories.get(&lookup_idx) else {
        return;
    };

    if let Some(ref mut t) = current_table {
        t.cat_mems.push((level, cat_name.clone()));
    } else if let Some(ref mut f) = current_function {
        f.cat_mems.push((level, cat_name.clone()));
    } else if let Some(ref mut c) = current_constant {
        c.cat_mems.push((level, cat_name.clone()));
    } else if let Some(ref mut fl) = current_flag {
        fl.cat_mems.push((level, cat_name.clone()));
    } else if let Some(ref mut p) = current_patch {
        p.cat_mems.push((level, cat_name.clone()));
    }
}

fn handle_embedinfo(e: &quick_xml::events::BytesStart, current_axis: &mut Option<AxisState>) {
    let Some(ref mut axis) = current_axis else {
        return;
    };
    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner().to_ascii_uppercase();
        let val_str = String::from_utf8_lossy(&attr.value);
        match key.as_slice() {
            b"TYPE" => {
                if let Some(t) = parse_usize(&val_str) {
                    axis.embed_type = Some(t.min(255) as u8);
                }
            }
            b"LINKOBJID" => {
                axis.link_obj_id = normalize_unique_id(&val_str);
            }
            _ => {}
        }
    }
}

fn handle_dalink(
    e: &quick_xml::events::BytesStart,
    current_axis: &mut Option<AxisState>,
    current_table: &mut Option<TableState>,
) {
    let mut link_val: Option<String> = None;
    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner().to_ascii_uppercase();
        let val_str = String::from_utf8_lossy(&attr.value);
        let trimmed = val_str.trim();
        if trimmed.is_empty() {
            continue;
        }
        match key.as_slice() {
            b"OBJID" | b"LINKOBJID" | b"ID" => {
                link_val = Some(normalize_unique_id(trimmed));
                break;
            }
            b"INDEX" if link_val.is_none() => {
                link_val = Some(trimmed.to_string());
            }
            _ => {}
        }
    }
    if let Some(val) = link_val {
        if let Some(ref mut axis) = current_axis {
            axis.da_link_id = val;
        } else if let Some(ref mut table) = current_table {
            table.da_link_id = val;
        }
    }
}

fn handle_embedded_data(
    e: &quick_xml::events::BytesStart,
    current_axis: &mut Option<AxisState>,
    current_constant: &mut Option<ConstantState>,
    current_flag: &mut Option<FlagState>,
) {
    let mut address = 0;
    let mut address_explicit = false;
    let mut rows = 1;
    let mut cols = 1;
    let mut rows_explicit = false;
    let mut cols_explicit = false;
    let mut bits = 8;
    let mut flags = 0u32;
    let mut mask_opt = None;
    let mut major_stride = 0i32;
    let mut minor_stride = 0i32;

    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner().to_ascii_uppercase();
        let val_str = String::from_utf8_lossy(&attr.value);
        match key.as_slice() {
            b"MMEDADDRESS" => {
                address = parse_usize(&val_str).unwrap_or(0);
                address_explicit = true;
            }
            b"MMEDROWCOUNT" => {
                rows = parse_usize(&val_str).unwrap_or(1);
                rows_explicit = true;
            }
            b"MMEDCOLCOUNT" => {
                cols = parse_usize(&val_str).unwrap_or(1);
                cols_explicit = true;
            }
            b"MMEDELEMENTSIZEBITS" => {
                bits = parse_usize(&val_str).unwrap_or(8);
            }
            b"MMEDTYPEFLAGS" => {
                flags = parse_usize(&val_str).unwrap_or(0) as u32;
            }
            b"MASK" => {
                mask_opt = parse_usize(&val_str);
            }
            b"MMEDMAJORSTRIDEBITS" => {
                major_stride = parse_int(&val_str).unwrap_or(0) as i32;
            }
            b"MMEDMINORSTRIDEBITS" => {
                minor_stride = parse_int(&val_str).unwrap_or(0) as i32;
            }
            _ => {}
        }
    }

    if let Some(ref mut axis) = current_axis {
        axis.address = address;
        axis.address_explicit = address_explicit;
        axis.rows = rows;
        axis.cols = cols;
        axis.rows_explicit = rows_explicit;
        axis.cols_explicit = cols_explicit;
        axis.bits = bits;
        axis.flags = flags;
        axis.major_stride_bits = major_stride;
        axis.minor_stride_bits = minor_stride;
        axis.has_embedded_data = true;
    } else if let Some(ref mut constant) = current_constant {
        constant.address = address;
        constant.bits = bits;
        constant.flags = flags;
    } else if let Some(ref mut flag) = current_flag {
        flag.address = address;
        flag.bits = bits;
        flag.flags = flags;
        if let Some(mask) = mask_opt {
            flag.mask = mask as u32;
        }
    }
}

fn handle_math(
    e: &quick_xml::events::BytesStart,
    current_table: &mut Option<TableState>,
    current_axis: &mut Option<AxisState>,
    current_constant: &mut Option<ConstantState>,
) {
    let mut equation = String::new();
    let mut row_opt: Option<usize> = None;
    let mut col_opt: Option<usize> = None;

    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner().to_ascii_uppercase();
        let val = String::from_utf8_lossy(&attr.value);
        match key.as_slice() {
            b"EQUATION" => equation = val.trim().to_string(),
            b"ROW" => {
                row_opt = parse_usize(&val).map(|r| r.saturating_sub(1));
            }
            b"COL" => {
                col_opt = parse_usize(&val).map(|c| c.saturating_sub(1));
            }
            _ => {}
        }
    }
    if equation.is_empty() {
        return;
    }

    if (row_opt.is_some() || col_opt.is_some()) && current_table.is_some() {
        if let Some(ref mut table) = current_table {
            table.cell_equations.push(ScopedEquation {
                row: row_opt,
                col: col_opt,
                equation,
            });
            return;
        }
    }

    if let Some(ref mut axis) = current_axis {
        axis.equation = equation;
    } else if let Some(ref mut constant) = current_constant {
        constant.equation = equation;
    } else if let Some(ref mut table) = current_table {
        table.equation = equation;
    }
}

fn handle_math_var(
    e: &quick_xml::events::BytesStart,
    base_offset: i64,
    base_subtract: i64,
    current_table: &mut Option<TableState>,
) {
    let Some(ref mut table) = current_table else {
        return;
    };
    let mut id = String::new();
    let mut kind = "this".to_string();
    let mut address: Option<usize> = None;
    let mut size_bits = 8u8;
    let mut flags = 0u32;
    let mut link_id: Option<String> = None;

    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner().to_ascii_uppercase();
        let val = String::from_utf8_lossy(&attr.value);
        match key.as_slice() {
            b"ID" => id = val.trim().to_ascii_uppercase(),
            b"TYPE" => kind = val.trim().to_ascii_lowercase(),
            b"ADDRESS" | b"MMEDADDRESS" => {
                if let Some(addr) = parse_usize(&val) {
                    address = Some(apply_base_offset(addr, base_offset, base_subtract));
                }
            }
            b"SIZEINBITS" | b"MMEDELEMENTSIZEBITS" => {
                if let Some(b) = parse_usize(&val) {
                    size_bits = b.clamp(8, 32) as u8;
                }
            }
            b"FLAGS" | b"MMEDTYPEFLAGS" => {
                if let Some(f) = parse_usize(&val) {
                    flags = f as u32;
                }
            }
            b"LINKOBJID" | b"LINKID" => {
                let norm = normalize_unique_id(&val);
                if !norm.is_empty() {
                    link_id = Some(norm);
                }
            }
            _ => {}
        }
    }

    if id.is_empty() || id == "X" {
        return;
    }
    if !table.math_vars.iter().any(|v| v.id == id) {
        table.math_vars.push(MathVarDef {
            id,
            kind,
            address,
            size_bits,
            flags,
            link_id,
        });
    }
}

fn read_uniqueid(e: &quick_xml::events::BytesStart) -> String {
    for attr in e.attributes().flatten() {
        if attr.key.into_inner().eq_ignore_ascii_case(b"uniqueid") {
            return String::from_utf8_lossy(&attr.value).trim().to_string();
        }
    }
    String::new()
}

fn normalize_checksum_bits(raw: usize) -> u8 {
    match raw {
        1 | 2 | 4 => (raw * 8) as u8,
        8 | 16 | 32 | 64 => raw as u8,
        _ => 8,
    }
}

fn handle_patch_entry(
    e: &quick_xml::events::BytesStart,
    current_patch: &mut Option<PatchState>,
) {
    let Some(ref mut patch) = current_patch else {
        return;
    };
    let mut name = String::new();
    let mut address = 0usize;
    let mut patch_data = Vec::new();
    let mut base_data = Vec::new();
    let mut has_addr_or_patch = false;

    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner().to_ascii_uppercase();
        let val_str = String::from_utf8_lossy(&attr.value);
        match key.as_slice() {
            b"NAME" => name = val_str.trim().to_string(),
            b"ADDRESS" | b"MMEDADDRESS" => {
                if let Some(addr) = parse_usize(&val_str) {
                    address = addr;
                    has_addr_or_patch = true;
                }
            }
            b"PATCHDATA" => {
                patch_data = decode_hex_bytes(&val_str);
                if !patch_data.is_empty() {
                    has_addr_or_patch = true;
                }
            }
            b"BASEDATA" => {
                base_data = decode_hex_bytes(&val_str);
            }
            _ => {}
        }
    }

    if has_addr_or_patch {
        let entry_name = if name.is_empty() {
            format!("Entry {}", patch.entries.len() + 1)
        } else {
            name
        };
        patch.entries.push((entry_name, address, patch_data, base_data));
    }
}

fn handle_checksum_region(e: &quick_xml::events::BytesStart, cs: &mut ChecksumState) {
    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner().to_ascii_uppercase();
        let val_str = String::from_utf8_lossy(&attr.value);
        match key.as_slice() {
            b"DATASTART" | b"STARTADDRESS" => {
                if let Some(v) = parse_usize(&val_str) {
                    cs.start_address = v;
                }
            }
            b"DATAEND" | b"ENDADDRESS" => {
                if let Some(v) = parse_usize(&val_str) {
                    cs.end_address = v;
                }
            }
            b"STOREADDRESS" => {
                if let Some(v) = parse_usize(&val_str) {
                    cs.store_address = v;
                }
            }
            b"DATASIZE" => {
                if let Some(v) = parse_usize(&val_str) {
                    cs.data_bits = normalize_checksum_bits(v);
                }
            }
            b"SUMSIZE" => {
                if let Some(v) = parse_usize(&val_str) {
                    cs.sum_bits = normalize_checksum_bits(v);
                }
            }
            b"CALCULATIONMETHOD" => {
                cs.calculation_method = val_str.trim().to_string();
            }
            b"MMEDTYPEFLAGS" | b"FLAGS" => {
                if let Some(f) = parse_usize(&val_str) {
                    cs.little_endian = (f & 0x02) != 0;
                }
            }
            _ => {}
        }
    }
}
