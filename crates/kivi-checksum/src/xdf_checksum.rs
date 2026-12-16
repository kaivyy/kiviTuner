//! XDF `<XDFCHECKSUM>` parser and execution engine (verify & repair).
//!
//! Executes XDF checksum definitions against raw ROM binaries:
//! - Inclusive `[start_address..=end_address]` range (skipping `[store_address..store_address+width)`
//!   at byte granularity when the store address falls inside the summed range).
//! - Data widths: 8, 16, 32, or 64 bits (including unaligned tail bytes).
//! - Store widths: 8, 16, 32, or 64 bits (big-endian or little-endian).
//! - Calculation methods: `SUM1.0`/sum, two's complement, one's complement, XOR, CRC-16/CCITT,
//!   CRC-16/ARC, CRC-32/IEEE.
//! - Rejects unsupported external checksum plugin references explicitly instead of evaluating Sum.

use crate::primitives::{compute_crc32, crc16_arc, crc16_ccitt};
use kivi_core::xdf_primitives::{
    apply_base_offset_checked, normalize_checksum_byte_or_bit_size, normalize_checksum_exact_bits,
    parse_xdf_signed, parse_xdf_usize, validate_xdf_checksum_plugin,
};
use quick_xml::events::Event;
use quick_xml::Reader;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct XdfChecksumSpec {
    pub id: String,
    pub name: String,
    pub start_address: usize,
    pub end_address: usize,
    pub store_address: usize,
    pub data_bits: u8,
    pub sum_bits: u8,
    pub little_endian: bool,
    pub calculation_method: String,
    #[serde(default)]
    pub plugin_module_id: Option<String>,
    #[serde(default)]
    pub filename: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct XdfChecksumResult {
    pub id: String,
    pub name: String,
    pub start_address: usize,
    pub end_address: usize,
    pub store_address: usize,
    pub stored: u32,
    pub computed: u32,
    #[serde(default)]
    pub stored_u64: u64,
    #[serde(default)]
    pub computed_u64: u64,
    #[serde(default)]
    pub stored_u64_hex: String,
    #[serde(default)]
    pub computed_u64_hex: String,
    pub width_bits: u8,
    pub ok: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XdfCalcMethod {
    Sum,
    TwosComplement,
    OnesComplement,
    Xor,
    Crc16Ccitt,
    Crc16Arc,
    Crc32Ieee,
}

impl XdfCalcMethod {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let s = raw.trim().to_ascii_lowercase();
        match s.as_str() {
            "" | "0" | "0x0" | "0x00" | "sum" | "sum1.0" => Ok(Self::Sum),
            "1" | "0x1" | "0x01" | "twos_complement" | "twoscomplement" | "2s_complement"
            | "twos" | "twoscomp1.0" => Ok(Self::TwosComplement),
            "2" | "0x2" | "0x02" | "ones_complement" | "onescomplement" | "1s_complement"
            | "ones" | "onescomp1.0" => Ok(Self::OnesComplement),
            "3" | "0x3" | "0x03" | "xor" => Ok(Self::Xor),
            "4" | "0x4" | "0x04" | "crc16_ccitt" | "crc16ccitt" => Ok(Self::Crc16Ccitt),
            "5" | "0x5" | "0x05" | "crc16_arc" | "crc16arc" | "crc16" => Ok(Self::Crc16Arc),
            "6" | "0x6" | "0x06" | "crc32" | "crc32_ieee" | "crc32ieee" => Ok(Self::Crc32Ieee),
            other => Err(format!("unsupported XDF calculation method '{other}'")),
        }
    }
}

#[derive(Clone)]
struct RegionDraft {
    start_address: Option<usize>,
    end_address: Option<usize>,
    store_address: Option<usize>,
    data_bits: u8,
    sum_bits: u8,
    little_endian: bool,
    calculation_method: String,
    invalid_width: Option<String>,
}

impl Default for RegionDraft {
    fn default() -> Self {
        Self {
            start_address: None,
            end_address: None,
            store_address: None,
            data_bits: 8,
            sum_bits: 16,
            little_endian: false,
            calculation_method: String::new(),
            invalid_width: None,
        }
    }
}

#[derive(Default)]
struct ParseState {
    id: String,
    name: String,
    plugin_module_id: String,
    filename: String,
    regions: Vec<RegionDraft>,
    active_region: Option<RegionDraft>,
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum TextField {
    BaseOffset,
    Title,
    DataStart,
    DataEnd,
    StoreAddress,
    DataSize,
    DataSizeBits,
    SumSize,
    StoreSizeBits,
    CalculationMethod,
    Flags,
    PluginModuleId,
    Filename,
}

fn apply_base_offset_attrs(e: &quick_xml::events::BytesStart<'_>, offset: &mut i64, subtract: &mut bool) {
    for a in e.attributes().flatten() {
        let k = a.key.into_inner();
        let v = a.value.as_ref();
        if k.eq_ignore_ascii_case("OFFSET") {
            if let Some(parsed) = parse_xdf_signed(v) {
                *offset = parsed;
            }
        } else if k.eq_ignore_ascii_case("SUBTRACT") {
            if let Some(parsed) = parse_xdf_usize(v) {
                *subtract = parsed != 0;
            }
        }
    }
}

fn apply_region_attrs(e: &quick_xml::events::BytesStart<'_>, reg: &mut RegionDraft) {
    for a in e.attributes().flatten() {
        let k = a.key.into_inner().to_ascii_uppercase();
        let v = a.value.as_ref();
        match k.as_str() {
            "DATASTART" | "STARTADDRESS" => {
                if let Some(x) = parse_xdf_usize(v) {
                    reg.start_address = Some(x);
                }
            }
            "DATAEND" | "ENDADDRESS" => {
                if let Some(x) = parse_xdf_usize(v) {
                    reg.end_address = Some(x);
                }
            }
            "STOREADDRESS" => {
                if let Some(x) = parse_xdf_usize(v) {
                    reg.store_address = Some(x);
                }
            }
            "DATASIZEBITS" => {
                match parse_xdf_usize(v).and_then(normalize_checksum_exact_bits) {
                    Some(bits) => reg.data_bits = bits,
                    None if reg.invalid_width.is_none() => {
                        reg.invalid_width = Some(format!("unsupported datasizebits '{v}'"));
                    }
                    None => {}
                }
            }
            "STORESIZEBITS" => {
                match parse_xdf_usize(v).and_then(normalize_checksum_exact_bits) {
                    Some(bits) => reg.sum_bits = bits,
                    None if reg.invalid_width.is_none() => {
                        reg.invalid_width = Some(format!("unsupported storesizebits '{v}'"));
                    }
                    None => {}
                }
            }
            "DATASIZE" => {
                match parse_xdf_usize(v).and_then(normalize_checksum_byte_or_bit_size) {
                    Some(bits) => reg.data_bits = bits,
                    None if reg.invalid_width.is_none() => {
                        reg.invalid_width = Some(format!("unsupported datasize '{v}'"));
                    }
                    None => {}
                }
            }
            "SUMSIZE" => {
                match parse_xdf_usize(v).and_then(normalize_checksum_byte_or_bit_size) {
                    Some(bits) => reg.sum_bits = bits,
                    None if reg.invalid_width.is_none() => {
                        reg.invalid_width = Some(format!("unsupported sumsize '{v}'"));
                    }
                    None => {}
                }
            }
            "CALCULATIONMETHOD" => {
                reg.calculation_method = v.trim().to_string();
            }
            "FLAGS" | "MMEDTYPEFLAGS" => {
                if let Some(f) = parse_xdf_usize(v) {
                    reg.little_endian = (f & 0x02) != 0;
                }
            }
            _ => {}
        }
    }
}

fn push_checksum_specs(
    cs: ParseState,
    base_offset: i64,
    base_subtract: bool,
    specs: &mut Vec<XdfChecksumSpec>,
) -> Result<(), String> {
    let base_idx = specs.len() + 1;
    let base_id = if cs.id.is_empty() {
        format!("checksum_{base_idx}")
    } else {
        cs.id
    };
    let base_name = if cs.name.trim().is_empty() {
        format!("Checksum_{base_id}")
    } else {
        cs.name.trim().to_string()
    };
    let plugin_module_id = (!cs.plugin_module_id.is_empty()).then_some(cs.plugin_module_id);
    let filename = (!cs.filename.is_empty()).then_some(cs.filename);

    if cs.regions.is_empty() {
        return Err(format!(
            "XDF checksum '{base_name}' has no <REGION> element; refusing default 0x0000 checksum region"
        ));
    }
    let regions = cs.regions;
    let multi = regions.len() > 1;
    for (r_idx, reg) in regions.into_iter().enumerate() {
        if let Some(err) = reg.invalid_width {
            return Err(err);
        }
        let raw_start = reg.start_address.ok_or_else(|| {
            format!("XDF checksum '{base_name}' region {} is missing valid DATASTART", r_idx + 1)
        })?;
        let raw_end = reg.end_address.ok_or_else(|| {
            format!("XDF checksum '{base_name}' region {} is missing valid DATAEND", r_idx + 1)
        })?;
        let raw_store = reg.store_address.ok_or_else(|| {
            format!("XDF checksum '{base_name}' region {} is missing valid STOREADDRESS", r_idx + 1)
        })?;
        let start_address = apply_base_offset_checked(raw_start, base_offset, base_subtract)?;
        let end_address = apply_base_offset_checked(raw_end, base_offset, base_subtract)?;
        let store_address = apply_base_offset_checked(raw_store, base_offset, base_subtract)?;
        specs.push(XdfChecksumSpec {
            id: if multi {
                format!("{base_id}#{}", r_idx + 1)
            } else {
                base_id.clone()
            },
            name: if multi {
                format!("{base_name} (Region {})", r_idx + 1)
            } else {
                base_name.clone()
            },
            start_address,
            end_address,
            store_address,
            data_bits: reg.data_bits.max(8),
            sum_bits: reg.sum_bits.max(8),
            little_endian: reg.little_endian,
            calculation_method: reg.calculation_method,
            plugin_module_id: plugin_module_id.clone(),
            filename: filename.clone(),
        });
    }
    Ok(())
}

/// Parses `<XDFCHECKSUM>` elements directly from XDF XML text.
pub fn parse_xdf_checksums(xml: &str) -> Result<Vec<XdfChecksumSpec>, String> {
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut base_offset: i64 = 0;
    let mut base_subtract = false;
    let mut cur: Option<ParseState> = None;
    let mut field: Option<TextField> = None;
    let mut field_buf = String::new();
    let mut specs = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let tag = e.name().into_inner().to_ascii_uppercase();
                let prev_field = field;
                match tag.as_str() {
                    "BASEOFFSET" => {
                        apply_base_offset_attrs(e, &mut base_offset, &mut base_subtract);
                        field = Some(TextField::BaseOffset);
                    }
                    "XDFCHECKSUM" => {
                        let mut id = String::new();
                        let mut plugin_module_id = String::new();
                        let mut filename = String::new();
                        for a in e.attributes().flatten() {
                            let k = a.key.into_inner().to_ascii_uppercase();
                            let v = a.value.trim().to_string();
                            match k.as_str() {
                                "UNIQUEID" => id = v,
                                "PLUGINMODULEID" => plugin_module_id = v,
                                "FILENAME" => filename = v,
                                _ => {}
                            }
                        }
                        cur = Some(ParseState {
                            id,
                            plugin_module_id,
                            filename,
                            ..Default::default()
                        });
                    }
                    "REGION" => {
                        if let Some(ref mut cs) = cur {
                            let mut reg = RegionDraft::default();
                            apply_region_attrs(e, &mut reg);
                            cs.active_region = Some(reg);
                        }
                    }
                    "TITLE" if cur.is_some() => field = Some(TextField::Title),
                    "DATASTART" | "STARTADDRESS"
                        if cur.as_ref().is_some_and(|c| c.active_region.is_some()) =>
                    {
                        field = Some(TextField::DataStart);
                    }
                    "DATAEND" | "ENDADDRESS"
                        if cur.as_ref().is_some_and(|c| c.active_region.is_some()) =>
                    {
                        field = Some(TextField::DataEnd);
                    }
                    "STOREADDRESS" if cur.as_ref().is_some_and(|c| c.active_region.is_some()) => {
                        field = Some(TextField::StoreAddress);
                    }
                    "DATASIZE" if cur.as_ref().is_some_and(|c| c.active_region.is_some()) => {
                        field = Some(TextField::DataSize);
                    }
                    "DATASIZEBITS" if cur.as_ref().is_some_and(|c| c.active_region.is_some()) => {
                        field = Some(TextField::DataSizeBits);
                    }
                    "SUMSIZE" if cur.as_ref().is_some_and(|c| c.active_region.is_some()) => {
                        field = Some(TextField::SumSize);
                    }
                    "STORESIZEBITS"
                        if cur.as_ref().is_some_and(|c| c.active_region.is_some()) =>
                    {
                        field = Some(TextField::StoreSizeBits);
                    }
                    "CALCULATIONMETHOD"
                        if cur.as_ref().is_some_and(|c| c.active_region.is_some()) =>
                    {
                        field = Some(TextField::CalculationMethod);
                    }
                    "FLAGS" | "MMEDTYPEFLAGS"
                        if cur.as_ref().is_some_and(|c| c.active_region.is_some()) =>
                    {
                        field = Some(TextField::Flags);
                    }
                    "PLUGINMODULEID" if cur.is_some() => field = Some(TextField::PluginModuleId),
                    "FILENAME" if cur.is_some() => field = Some(TextField::Filename),
                    _ => {}
                }
                if field != prev_field {
                    field_buf.clear();
                }
            }
            Ok(Event::Empty(ref e)) => {
                let tag = e.name().into_inner().to_ascii_uppercase();
                match tag.as_str() {
                    "BASEOFFSET" => {
                        apply_base_offset_attrs(e, &mut base_offset, &mut base_subtract);
                    }
                    "REGION" => {
                        if let Some(ref mut cs) = cur {
                            let mut reg = RegionDraft::default();
                            apply_region_attrs(e, &mut reg);
                            cs.regions.push(reg);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(ref e)) => {
                if field.is_some() {
                    field_buf.push_str(e.as_ref());
                }
            }
            Ok(Event::GeneralRef(ref e)) => {
                if field.is_some() {
                    if let Ok(Some(ch)) = e.resolve_char_ref() {
                        field_buf.push(ch);
                    } else if let Some(ent) = quick_xml::escape::resolve_predefined_entity(e.as_ref()) {
                        field_buf.push_str(ent);
                    } else {
                        field_buf.push('&');
                        field_buf.push_str(e.as_ref());
                        field_buf.push(';');
                    }
                }
            }
            Ok(Event::CData(ref e)) => {
                if field.is_some() {
                    field_buf.push_str(e.as_ref());
                }
            }
            Ok(Event::End(ref e)) => {
                let tag = e.name().into_inner().to_ascii_uppercase();
                if let Some(active_field) = field {
                    let txt = field_buf.as_str();
                    match active_field {
                        TextField::BaseOffset => {
                            if let Some(parsed) = parse_xdf_signed(txt) {
                                base_offset = parsed;
                            }
                        }
                        _ if cur.is_some() => {
                            let cs = cur.as_mut().expect("checked");
                            match active_field {
                                TextField::Title => cs.name.push_str(txt.trim()),
                                TextField::PluginModuleId => cs.plugin_module_id = txt.trim().to_string(),
                                TextField::Filename => cs.filename = txt.trim().to_string(),
                                TextField::DataStart => {
                                    if let Some(ref mut reg) = cs.active_region {
                                        if let Some(v) = parse_xdf_usize(txt) {
                                            reg.start_address = Some(v);
                                        }
                                    }
                                }
                                TextField::DataEnd => {
                                    if let Some(ref mut reg) = cs.active_region {
                                        if let Some(v) = parse_xdf_usize(txt) {
                                            reg.end_address = Some(v);
                                        }
                                    }
                                }
                                TextField::StoreAddress => {
                                    if let Some(ref mut reg) = cs.active_region {
                                        if let Some(v) = parse_xdf_usize(txt) {
                                            reg.store_address = Some(v);
                                        }
                                    }
                                }
                                TextField::DataSize => {
                                    if let Some(ref mut reg) = cs.active_region {
                                        match parse_xdf_usize(txt).and_then(normalize_checksum_byte_or_bit_size) {
                                            Some(bits) => reg.data_bits = bits,
                                            None if reg.invalid_width.is_none() => {
                                                reg.invalid_width = Some(format!("unsupported datasize '{txt}'"));
                                            }
                                            None => {}
                                        }
                                    }
                                }
                                TextField::DataSizeBits => {
                                    if let Some(ref mut reg) = cs.active_region {
                                        match parse_xdf_usize(txt).and_then(normalize_checksum_exact_bits) {
                                            Some(bits) => reg.data_bits = bits,
                                            None if reg.invalid_width.is_none() => {
                                                reg.invalid_width = Some(format!("unsupported datasizebits '{txt}'"));
                                            }
                                            None => {}
                                        }
                                    }
                                }
                                TextField::SumSize => {
                                    if let Some(ref mut reg) = cs.active_region {
                                        match parse_xdf_usize(txt).and_then(normalize_checksum_byte_or_bit_size) {
                                            Some(bits) => reg.sum_bits = bits,
                                            None if reg.invalid_width.is_none() => {
                                                reg.invalid_width = Some(format!("unsupported sumsize '{txt}'"));
                                            }
                                            None => {}
                                        }
                                    }
                                }
                                TextField::StoreSizeBits => {
                                    if let Some(ref mut reg) = cs.active_region {
                                        match parse_xdf_usize(txt).and_then(normalize_checksum_exact_bits) {
                                            Some(bits) => reg.sum_bits = bits,
                                            None if reg.invalid_width.is_none() => {
                                                reg.invalid_width = Some(format!("unsupported storesizebits '{txt}'"));
                                            }
                                            None => {}
                                        }
                                    }
                                }
                                TextField::CalculationMethod => {
                                    if let Some(ref mut reg) = cs.active_region {
                                        reg.calculation_method = txt.trim().to_string();
                                    }
                                }
                                TextField::Flags => {
                                    if let Some(ref mut reg) = cs.active_region {
                                        if let Some(v) = parse_xdf_usize(txt) {
                                            reg.little_endian = (v & 0x02) != 0;
                                        }
                                    }
                                }
                                TextField::BaseOffset => {}
                            }
                        }
                        _ => {}
                    }
                    field_buf.clear();
                }
                match tag.as_str() {
                    "BASEOFFSET"
                    | "TITLE"
                    | "DATASTART"
                    | "STARTADDRESS"
                    | "DATAEND"
                    | "ENDADDRESS"
                    | "STOREADDRESS"
                    | "DATASIZE"
                    | "DATASIZEBITS"
                    | "SUMSIZE"
                    | "STORESIZEBITS"
                    | "CALCULATIONMETHOD"
                    | "FLAGS"
                    | "MMEDTYPEFLAGS"
                    | "PLUGINMODULEID"
                    | "FILENAME" => field = None,
                    "REGION" => {
                        field = None;
                        if let Some(ref mut cs) = cur {
                            if let Some(reg) = cs.active_region.take() {
                                cs.regions.push(reg);
                            }
                        }
                    }
                    "XDFCHECKSUM" => {
                        field = None;
                        if let Some(mut cs) = cur.take() {
                            if let Some(dangling) = cs.active_region.take() {
                                cs.regions.push(dangling);
                            }
                            push_checksum_specs(cs, base_offset, base_subtract, &mut specs)?;
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XDF checksum XML parse error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(specs)
}

fn read_word_u64(buf: &[u8], off: usize, bits: u8, le: bool) -> Result<u64, String> {
    let bytes = match bits {
        8 => 1,
        16 => 2,
        32 => 4,
        64 => 8,
        other => return Err(format!("unsupported XDF word width {other} bits")),
    };
    if off.saturating_add(bytes) > buf.len() {
        return Err(format!(
            "address {off:#X} ({bytes} B) out of bounds for ROM length {}",
            buf.len()
        ));
    }
    Ok(match bits {
        8 => buf[off] as u64,
        16 => {
            if le {
                u16::from_le_bytes([buf[off], buf[off + 1]]) as u64
            } else {
                u16::from_be_bytes([buf[off], buf[off + 1]]) as u64
            }
        }
        32 => {
            if le {
                u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]]) as u64
            } else {
                u32::from_be_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]]) as u64
            }
        }
        64 => {
            let mut arr = [0u8; 8];
            arr.copy_from_slice(&buf[off..off + 8]);
            if le {
                u64::from_le_bytes(arr)
            } else {
                u64::from_be_bytes(arr)
            }
        }
        _ => unreachable!(),
    })
}

fn decode_word_chunk(chunk: &[u8], data_bytes: usize, le: bool) -> u64 {
    let mut padded = [0u8; 8];
    let take = chunk.len().min(data_bytes).min(8);
    if le {
        padded[..take].copy_from_slice(&chunk[..take]);
    } else {
        padded[data_bytes - take..data_bytes].copy_from_slice(&chunk[..take]);
    }
    match data_bytes {
        1 => padded[0] as u64,
        2 => {
            if le {
                u16::from_le_bytes([padded[0], padded[1]]) as u64
            } else {
                u16::from_be_bytes([padded[0], padded[1]]) as u64
            }
        }
        4 => {
            let b = [padded[0], padded[1], padded[2], padded[3]];
            if le {
                u32::from_le_bytes(b) as u64
            } else {
                u32::from_be_bytes(b) as u64
            }
        }
        8 => {
            if le {
                u64::from_le_bytes(padded)
            } else {
                u64::from_be_bytes(padded)
            }
        }
        _ => 0,
    }
}

fn write_word_u64(buf: &mut [u8], off: usize, bits: u8, le: bool, value: u64) -> Result<(), String> {
    let bytes = match bits {
        8 => 1,
        16 => 2,
        32 => 4,
        64 => 8,
        other => return Err(format!("unsupported XDF store width {other} bits")),
    };
    if off.saturating_add(bytes) > buf.len() {
        return Err(format!(
            "store address {off:#X} ({bytes} B) out of bounds for ROM length {}",
            buf.len()
        ));
    }
    match bits {
        8 => buf[off] = value as u8,
        16 => {
            let b = if le {
                (value as u16).to_le_bytes()
            } else {
                (value as u16).to_be_bytes()
            };
            buf[off..off + 2].copy_from_slice(&b);
        }
        32 => {
            let b = if le {
                (value as u32).to_le_bytes()
            } else {
                (value as u32).to_be_bytes()
            };
            buf[off..off + 4].copy_from_slice(&b);
        }
        64 => {
            let b = if le {
                value.to_le_bytes()
            } else {
                value.to_be_bytes()
            };
            buf[off..off + 8].copy_from_slice(&b);
        }
        other => return Err(format!("unsupported XDF store width {other} bits")),
    }
    Ok(())
}

fn mask_for_bits_u64(bits: u8) -> Result<u64, String> {
    match bits {
        8 => Ok(0xFF),
        16 => Ok(0xFFFF),
        32 => Ok(0xFFFF_FFFF),
        64 => Ok(u64::MAX),
        other => Err(format!("unsupported sum_bits {other}")),
    }
}

fn collect_non_store_bytes(
    rom: &[u8],
    start: usize,
    end: usize,
    store_start: usize,
    store_end_excl: usize,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(end - start + 1);
    for (idx, &b) in rom[start..=end].iter().enumerate() {
        let addr = start + idx;
        if addr >= store_start && addr < store_end_excl {
            continue;
        }
        out.push(b);
    }
    out
}

/// Computes the expected stored 64-bit checksum value for `spec` over `rom`.
pub fn compute_xdf_checksum_u64(rom: &[u8], spec: &XdfChecksumSpec) -> Result<u64, String> {
    validate_xdf_checksum_plugin(spec.plugin_module_id.as_deref(), spec.filename.as_deref())?;
    if spec.start_address > spec.end_address || spec.end_address >= rom.len() {
        return Err(format!(
            "XDF checksum '{}' range {:#X}..={:#X} out of bounds for {} B ROM",
            spec.name,
            spec.start_address,
            spec.end_address,
            rom.len()
        ));
    }
    let method = XdfCalcMethod::parse(&spec.calculation_method)?;
    let sum_mask = mask_for_bits_u64(spec.sum_bits)?;
    let store_bytes = (spec.sum_bits / 8) as usize;
    let store_start = spec.store_address;
    let store_end_excl = store_start.saturating_add(store_bytes);
    if store_end_excl > rom.len() {
        return Err(format!(
            "store address {store_start:#X} ({store_bytes} B) out of bounds for ROM length {}",
            rom.len()
        ));
    }
    if !matches!(spec.data_bits, 8 | 16 | 32 | 64) {
        return Err(format!("unsupported data_bits {}", spec.data_bits));
    }
    let data_bytes = (spec.data_bits / 8) as usize;
    let val: u64 = match method {
        XdfCalcMethod::Crc16Ccitt | XdfCalcMethod::Crc16Arc | XdfCalcMethod::Crc32Ieee => {
            let payload = collect_non_store_bytes(
                rom,
                spec.start_address,
                spec.end_address,
                store_start,
                store_end_excl,
            );
            match method {
                XdfCalcMethod::Crc16Ccitt => (crc16_ccitt(&payload) as u64) & sum_mask,
                XdfCalcMethod::Crc16Arc => (crc16_arc(&payload, 0) as u64) & sum_mask,
                XdfCalcMethod::Crc32Ieee => (compute_crc32(&payload) as u64) & sum_mask,
                _ => unreachable!(),
            }
        }
        XdfCalcMethod::Sum
        | XdfCalcMethod::TwosComplement
        | XdfCalcMethod::OnesComplement
        | XdfCalcMethod::Xor => {
            let mut acc: u64 = 0;
            let mut addr = spec.start_address;
            while addr <= spec.end_address {
                let chunk_len = (spec.end_address - addr + 1).min(data_bytes);
                let mut tmp = [0u8; 8];
                for (i, slot) in tmp.iter_mut().enumerate().take(chunk_len) {
                    let b_addr = addr + i;
                    if b_addr < store_start || b_addr >= store_end_excl {
                        *slot = rom[b_addr];
                    }
                }
                let word = decode_word_chunk(&tmp[..chunk_len], data_bytes, spec.little_endian);
                match method {
                    XdfCalcMethod::Xor => acc ^= word,
                    _ => acc = acc.wrapping_add(word),
                }
                addr += data_bytes;
            }
            let raw = acc & sum_mask;
            match method {
                XdfCalcMethod::TwosComplement => (!raw).wrapping_add(1) & sum_mask,
                XdfCalcMethod::OnesComplement => (!raw) & sum_mask,
                _ => raw,
            }
        }
    };

    Ok(val)
}

/// Computes the expected stored checksum value (low 32 bits) for `spec` over `rom`.
pub fn compute_xdf_checksum(rom: &[u8], spec: &XdfChecksumSpec) -> Result<u32, String> {
    compute_xdf_checksum_u64(rom, spec).map(|v| v as u32)
}

/// Verifies a single `<XDFCHECKSUM>` specification against `rom`.
pub fn verify_xdf_checksum(rom: &[u8], spec: &XdfChecksumSpec) -> Result<XdfChecksumResult, String> {
    let computed_u64 = compute_xdf_checksum_u64(rom, spec)?;
    let stored_u64 = read_word_u64(rom, spec.store_address, spec.sum_bits, spec.little_endian)?;
    Ok(XdfChecksumResult {
        id: spec.id.clone(),
        name: spec.name.clone(),
        start_address: spec.start_address,
        end_address: spec.end_address,
        store_address: spec.store_address,
        stored: stored_u64 as u32,
        computed: computed_u64 as u32,
        stored_u64,
        computed_u64,
        stored_u64_hex: format!("{stored_u64:X}"),
        computed_u64_hex: format!("{computed_u64:X}"),
        width_bits: spec.sum_bits,
        ok: stored_u64 == computed_u64,
    })
}

/// Repairs `rom` for all supplied `<XDFCHECKSUM>` specs and returns `(repaired_rom, results)`.
pub fn repair_xdf_checksums(
    rom: &[u8],
    specs: &[XdfChecksumSpec],
) -> Result<(Vec<u8>, Vec<XdfChecksumResult>), String> {
    if specs.is_empty() {
        return Err("No XDF checksum specs provided".to_string());
    }
    let mut out = rom.to_vec();
    let max_passes = specs.len().clamp(1, 6);
    for _ in 0..max_passes {
        let before = out.clone();
        for spec in specs {
            let computed = compute_xdf_checksum_u64(&out, spec)?;
            write_word_u64(&mut out, spec.store_address, spec.sum_bits, spec.little_endian, computed)?;
        }
        if out == before {
            break;
        }
    }
    let mut results = Vec::with_capacity(specs.len());
    for spec in specs {
        results.push(verify_xdf_checksum(&out, spec)?);
    }
    if results.iter().any(|r| !r.ok) {
        return Err("XDF checksum repair did not converge for all regions (cyclic or overlapping checksum stores)".to_string());
    }
    Ok((out, results))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_xdfchecksum_tags_and_repairs_sum10() {
        let xml = r#"
        <XDFFORMAT version="1.70">
          <XDFCHECKSUM uniqueid="0xC1" pluginmoduleid="{910A3CF2-FCBB-4CC0-B3F6-1F0D724E7607}" filename="ChecksumBuiltin">
            <title>Main ROM</title>
            <REGION datastart="0x0" dataend="0x0F" storeaddress="0x0E" datasize="8" sumsize="16" mmedtypeflags="0x02" calculationmethod="SUM1.0" />
          </XDFCHECKSUM>
        </XDFFORMAT>
        "#;
        let specs = parse_xdf_checksums(xml).expect("parse xdfchecksum");
        assert_eq!(specs.len(), 1);
        assert_eq!(
            specs[0].plugin_module_id.as_deref(),
            Some("{910A3CF2-FCBB-4CC0-B3F6-1F0D724E7607}")
        );
        assert_eq!(specs[0].filename.as_deref(), Some("ChecksumBuiltin"));
        assert_eq!(specs[0].data_bits, 8);
        assert_eq!(specs[0].sum_bits, 16);
        assert!(specs[0].little_endian);

        let mut rom = vec![1u8; 16];
        rom[0x0E] = 0xAA;
        rom[0x0F] = 0xBB;
        let (repaired, res) = repair_xdf_checksums(&rom, &specs).expect("repair");
        assert!(res[0].ok);
        assert_eq!(u16::from_le_bytes([repaired[0x0E], repaired[0x0F]]), 14);
    }

    #[test]
    fn parses_cdata_entities_and_repairs_nested_regions_in_two_passes() {
        let xml = r#"
        <XDFFORMAT version="1.70">
          <XDFCHECKSUM uniqueid="0xC1">
            <title><![CDATA[Outer & Main]]></title>
            <REGION>
              <datastart>0x00</datastart>
              <dataend>0x0F</dataend>
              <storeaddress>0x0E</storeaddress>
              <datasize>8</datasize>
              <sumsize>16</sumsize>
              <calculationmethod><![CDATA[SUM1.0]]></calculationmethod>
            </REGION>
          </XDFCHECKSUM>
          <XDFCHECKSUM uniqueid="0xC2">
            <title>Inner Block</title>
            <REGION datastart="0x00" dataend="0x07" storeaddress="0x06" datasize="8" sumsize="16" calculationmethod="SUM1.0" />
          </XDFCHECKSUM>
        </XDFFORMAT>
        "#;
        let specs = parse_xdf_checksums(xml).expect("parse nested");
        assert_eq!(specs.len(), 2);
        assert_eq!(specs[0].name, "Outer & Main");
        let rom = vec![2u8; 16];
        let (_repaired, res) = repair_xdf_checksums(&rom, &specs).expect("two-pass repair");
        assert!(res.iter().all(|r| r.ok), "both outer and inner checksums must converge: {res:?}");
    }
}
