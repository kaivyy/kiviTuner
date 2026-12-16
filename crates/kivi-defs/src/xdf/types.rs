use crate::model::{
    MathVarDef, PatchEntryDef, ScopedEquation, ValueLookupEntry, ValueLookupTableDef,
    XdfMergeMapDef,
};
use kivi_core::types::{DType, Endian};
use std::collections::HashMap;
use thiserror::Error;

pub const MAX_TABLE_CELLS: usize = 65_536;
pub const MAX_AXIS_POINTS: usize = 4_096;
pub const MAX_LINK_DEPTH: usize = 4;

pub(super) const ENCRYPTED_XDF_MAGIC: [u8; 4] = [0x05, 0x22, 0x97, 0x00];

#[derive(Error, Debug)]
pub enum XdfError {
    #[error("XML parsing error: {0}")]
    Xml(#[from] quick_xml::Error),
    #[error("Encrypted XDF file: {0}")]
    Encrypted(String),
    #[error("Invalid XDF metadata: {0}")]
    Validation(String),
}

pub(super) fn parse_int(s: &str) -> Option<i64> {
    kivi_core::xdf_primitives::parse_xdf_signed(s)
}

pub(super) fn parse_usize(s: &str) -> Option<usize> {
    parse_int(s).map(|v| v.max(0) as usize)
}

pub(super) fn parse_f64_opt(s: &str) -> Option<f64> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return None;
    }
    trimmed.parse::<f64>().ok().filter(|v| v.is_finite())
}

pub(super) fn normalize_unique_id(s: &str) -> String {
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

/// Extracts numeric axis breakpoints from XDF `<LABEL>` metadata while preserving 1-point,
/// constant, decreasing, repeated-breakpoint, and valid non-monotonic lookup axes.
pub(super) fn extract_axis_breakpoints(labels: &[(usize, String)], indexcount: Option<usize>) -> Vec<f64> {
    let count = match indexcount {
        Some(n) if n >= 1 && n <= MAX_AXIS_POINTS => n,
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

    ordered.into_iter().collect::<Option<Vec<f64>>>().unwrap_or_default()
}

/// Builds literal string axis labels (preserving descending, non-monotonic, text, or 16k+ values).
pub(super) fn build_literal_axis_labels(labels: &[(usize, String)], len: usize) -> Vec<String> {
    if labels.is_empty() {
        return Vec::new();
    }
    let max_idx = labels.iter().map(|(idx, _)| *idx).max().unwrap_or(0);
    let target_len = len.max(max_idx.saturating_add(1)).min(MAX_AXIS_POINTS);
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

pub(crate) fn push_xml_general_ref(dst: &mut String, e: &quick_xml::events::BytesRef<'_>) {
    if let Ok(Some(ch)) = e.resolve_char_ref() {
        dst.push(ch);
    } else if let Some(ent) = quick_xml::escape::resolve_predefined_entity(e.as_ref()) {
        dst.push_str(ent);
    } else {
        dst.push('&');
        dst.push_str(e.as_ref());
        dst.push(';');
    }
}

pub(super) fn read_base_offset(e: &quick_xml::events::BytesStart) -> (i64, i64, bool) {
    let mut offset = 0i64;
    let mut subtract = 0i64;
    let mut has_offset_attr = false;
    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner();
        let val = attr.value.as_ref();
        if key.eq_ignore_ascii_case("OFFSET") {
            offset = parse_int(val).unwrap_or(0);
            has_offset_attr = true;
        } else if key.eq_ignore_ascii_case("SUBTRACT") {
            subtract = parse_int(val).unwrap_or(0);
        }
    }
    (offset, subtract, has_offset_attr)
}

pub(super) fn apply_base_offset(address: usize, offset: i64, subtract: i64) -> usize {
    let addr = i64::try_from(address).unwrap_or(i64::MAX);
    let v = if subtract != 0 {
        addr.saturating_sub(offset)
    } else {
        addr.saturating_add(offset)
    };
    v.max(0) as usize
}

pub(super) fn parse_type_flags(flags: u32, bits: usize) -> (DType, Endian, bool) {
    kivi_core::xdf_primitives::parse_xdf_type_flags(flags, bits)
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) enum ParsedProvenanceMeta {
    #[default]
    Absent,
    Valid {
        provenance: crate::model::AxisProvenance,
        unverified: bool,
    },
    Invalid(String),
}

#[derive(Default)]
pub(super) struct AxisState {
    pub(super) id: String,
    pub(super) address: usize,
    pub(super) address_explicit: bool,
    pub(super) rows: usize,
    pub(super) cols: usize,
    pub(super) rows_explicit: bool,
    pub(super) cols_explicit: bool,
    pub(super) bits: usize,
    pub(super) flags: u32,
    pub(super) major_stride_bits: i32,
    pub(super) minor_stride_bits: i32,
    pub(super) equation: String,
    pub(super) unit: String,
    pub(super) decimals: u8,
    pub(super) has_embedded_data: bool,
    pub(super) labels: Vec<(usize, String)>,
    pub(super) indexcount: Option<usize>,
    pub(super) embed_type: Option<u8>,
    pub(super) link_obj_id: String,
    pub(super) da_link_id: String,
    pub(super) output_type: u8,
    pub(super) min_val: Option<f64>,
    pub(super) max_val: Option<f64>,
    pub(super) base_flags: u32,
    pub(super) vis_level: u8,
    pub(super) fine_step: Option<f64>,
    pub(super) coarse_step: Option<f64>,
    pub(super) data_type: Option<u32>,
    pub(super) unit_type: Option<u32>,
    pub(super) math_vars: Vec<MathVarDef>,
    pub(super) kivi_provenance: ParsedProvenanceMeta,
}

#[derive(Default)]
pub(super) struct TableState {
    pub(super) unique_id: String,
    pub(super) flags: u32,
    pub(super) base_flags: u32,
    pub(super) vis_level: u8,
    pub(super) title: String,
    pub(super) category: String,
    pub(super) cat_mems: Vec<(usize, String)>,
    pub(super) description: String,
    pub(super) equation: String,
    pub(super) axes: HashMap<String, AxisState>,
    pub(super) cell_equations: Vec<ScopedEquation>,
    pub(super) math_vars: Vec<MathVarDef>,
    pub(super) da_link_id: String,
    pub(super) lookup_ref_id: String,
    pub(super) inline_lookup: Option<ValueLookupTableDef>,
    pub(super) disable_arbitrary_input: bool,
}

#[derive(Default)]
pub(super) struct FunctionState {
    pub(super) unique_id: String,
    pub(super) title: String,
    pub(super) description: String,
    pub(super) base_flags: u32,
    pub(super) vis_level: u8,
    pub(super) category: String,
    pub(super) cat_mems: Vec<(usize, String)>,
    pub(super) axes: HashMap<String, AxisState>,
}

#[derive(Default)]
pub(super) struct ConstantState {
    pub(super) unique_id: String,
    pub(super) title: String,
    pub(super) description: String,
    pub(super) category: String,
    pub(super) cat_mems: Vec<(usize, String)>,
    pub(super) address: usize,
    pub(super) bits: usize,
    pub(super) flags: u32,
    pub(super) item_flags: u32,
    pub(super) base_flags: u32,
    pub(super) vis_level: u8,
    pub(super) equation: String,
    pub(super) unit: String,
    pub(super) decimals: u8,
    pub(super) fine_step: Option<f64>,
    pub(super) coarse_step: Option<f64>,
    pub(super) data_type: Option<u32>,
    pub(super) unit_type: Option<u32>,
    pub(super) da_link_id: String,
    pub(super) lookup_ref_id: String,
    pub(super) inline_lookup: Option<ValueLookupTableDef>,
    pub(super) disable_arbitrary_input: bool,
    pub(super) output_type: u8,
    pub(super) min_val: Option<f64>,
    pub(super) max_val: Option<f64>,
    pub(super) math_vars: Vec<MathVarDef>,
}

#[derive(Default)]
pub(super) struct FlagState {
    pub(super) unique_id: String,
    pub(super) title: String,
    pub(super) category: String,
    pub(super) cat_mems: Vec<(usize, String)>,
    pub(super) address: usize,
    pub(super) bits: usize,
    pub(super) flags: u32,
    pub(super) base_flags: u32,
    pub(super) vis_level: u8,
    pub(super) mask: u32,
}

#[derive(Default)]
pub(super) struct PatchState {
    pub(super) id: String,
    pub(super) flags: u32,
    pub(super) base_flags: u32,
    pub(super) vis_level: u8,
    pub(super) title: String,
    pub(super) category: String,
    pub(super) cat_mems: Vec<(usize, String)>,
    pub(super) description: String,
    pub(super) entries: Vec<PatchEntryDef>,
}

#[derive(Default)]
pub(super) struct LookupTableState {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) flags: u32,
    pub(super) entries: Vec<ValueLookupEntry>,
}

#[derive(Default)]
pub(super) struct SyncGroupState {
    pub(super) name: String,
    pub(super) description: String,
    pub(super) flags: u32,
    pub(super) member_ids: Vec<String>,
}

#[derive(Default)]
pub(super) struct MergeState {
    pub(super) file: String,
    pub(super) guid: String,
    pub(super) maps: Vec<XdfMergeMapDef>,
}

#[derive(Clone)]
pub(super) struct ChecksumRegionState {
    pub(super) start_address: usize,
    pub(super) end_address: usize,
    pub(super) store_address: usize,
    pub(super) data_bits: u8,
    pub(super) sum_bits: u8,
    pub(super) little_endian: bool,
    pub(super) calculation_method: String,
    pub(super) invalid_width: Option<String>,
}

impl Default for ChecksumRegionState {
    fn default() -> Self {
        Self {
            start_address: 0,
            end_address: 0,
            store_address: 0,
            data_bits: 8,
            sum_bits: 16,
            little_endian: false,
            calculation_method: String::new(),
            invalid_width: None,
        }
    }
}

#[derive(Default)]
pub(super) struct ChecksumState {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) plugin_module_id: String,
    pub(super) filename: String,
    pub(super) regions: Vec<ChecksumRegionState>,
    pub(super) active_region: Option<ChecksumRegionState>,
}

pub(super) fn decode_hex_bytes(hex_str: &str) -> Vec<u8> {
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
pub(super) enum TextTarget {
    FileVersion,
    DefGuid,
    DefTitle,
    Author,
    OpenPassword,
    ModifyPassword,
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
    BaseFlags,
    VisLevel,
    FineStep,
    CoarseStep,
    DataType,
    UnitType,
    ElementSizeBits,
    PluginModuleId,
    Filename,
    DataStart,
    DataEnd,
    StoreAddress,
    DataSize,
    DataSizeBits,
    SumSize,
    StoreSizeBits,
    ChecksumFlags,
    CalculationMethod,
}

pub(super) fn check_encrypted_header(raw: &[u8]) -> Result<(), XdfError> {
    if raw.starts_with(&ENCRYPTED_XDF_MAGIC) || raw.starts_with(b"\x05\x22") {
        return Err(XdfError::Encrypted(
            "This XDF file is encrypted/protected (binary header 05 22 97 00) and cannot be imported without decryption".to_string(),
        ));
    }
    if raw.starts_with(b"TPXDF") && raw.get(5..10).is_some_and(|s| s.windows(3).any(|w| w.eq_ignore_ascii_case(b"ENC"))) {
        return Err(XdfError::Encrypted(
            "Encrypted AES XDF container detected — password decryption required before import".to_string(),
        ));
    }
    Ok(())
}

