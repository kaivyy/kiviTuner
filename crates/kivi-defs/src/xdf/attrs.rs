use super::types::{
    apply_base_offset, decode_hex_bytes, normalize_unique_id, parse_int, parse_usize, AxisState,
    ChecksumRegionState, ConstantState, FlagState, FunctionState, ParsedProvenanceMeta,
    PatchState, TableState,
};
use kivi_core::xdf_primitives::{
    normalize_checksum_byte_or_bit_size, normalize_checksum_exact_bits,
};
use crate::model::{
    AxisProvenance, Definitions, MathVarDef, PatchEntryDef, PatchEntryOp, ScopedEquation,
    ValueLookupEntry, XdfIncludeDef, XdfIncludeOverrideDef, XdfMergeMapDef,
};
use std::collections::HashMap;

pub(super) fn read_label_attrs(e: &quick_xml::events::BytesStart) -> (usize, String) {
    let mut idx = 0usize;
    let mut val = String::new();
    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner().to_ascii_uppercase();
        if key.as_slice() == b"INDEX" {
            idx = parse_usize(&String::from_utf8_lossy(&attr.value)).unwrap_or(0);
        } else if key.as_slice() == b"VALUE" {
            val = attr
                .unescape_value()
                .map(|v| v.into_owned())
                .unwrap_or_else(|_| String::from_utf8_lossy(&attr.value).into_owned());
        }
    }
    (idx, val)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn handle_category_ref(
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

pub(super) fn handle_embedinfo(e: &quick_xml::events::BytesStart, current_axis: &mut Option<AxisState>) {
    let Some(ref mut axis) = current_axis else {
        return;
    };
    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner().to_ascii_uppercase();
        let val_str = String::from_utf8_lossy(&attr.value);
        match key.as_slice() {
            b"TYPE" | b"_TYPE" => {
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

pub(super) fn handle_kivi_meta(e: &quick_xml::events::BytesStart, current_axis: &mut Option<AxisState>) {
    let Some(ref mut axis) = current_axis else {
        return;
    };
    if axis.id == "z" {
        return;
    }

    let mut seen_keys = std::collections::HashSet::<String>::new();
    let mut raw_prov: Option<String> = None;
    let mut raw_verified: Option<String> = None;
    let mut attr_error: Option<String> = None;
    for attr_res in e.attributes() {
        let attr = match attr_res {
            Ok(a) => a,
            Err(err) => {
                attr_error = Some(format!(
                    "malformed kiviTuner provenance metadata attributes: {err}"
                ));
                break;
            }
        };
        let key_lower = String::from_utf8_lossy(attr.key.into_inner()).to_ascii_lowercase();
        if !seen_keys.insert(key_lower.clone()) {
            attr_error = Some(if key_lower == "provenance" {
                "duplicate provenance attribute in kiviTuner metadata element".to_string()
            } else {
                format!("duplicate attribute '{key_lower}' in kiviTuner metadata element")
            });
            break;
        }
        let val = match attr.unescape_value() {
            Ok(v) => v.trim().to_string(),
            Err(err) => {
                attr_error = Some(format!(
                    "malformed kiviTuner provenance metadata attribute entity: {err}"
                ));
                break;
            }
        };
        if key_lower == "provenance" {
            raw_prov = Some(val);
        } else if key_lower == "verified" {
            raw_verified = Some(val);
        }
    }

    let parsed: Result<(AxisProvenance, bool), String> = if let Some(err_msg) = attr_error {
        Err(err_msg)
    } else {
        let prov_res = match raw_prov {
            Some(ref raw) if !raw.is_empty() => match raw.to_ascii_lowercase().as_str() {
                "rom_backed" => Ok(AxisProvenance::RomBacked),
                "fixed" => Ok(AxisProvenance::Fixed),
                "virtual" => Ok(AxisProvenance::Virtual),
                "inferred" => Ok(AxisProvenance::Inferred),
                "missing" => Ok(AxisProvenance::Missing),
                "unsupported" => Ok(AxisProvenance::Unsupported),
                _ => Err(format!("unknown kiviTuner axis provenance '{raw}'")),
            },
            _ => Err(
                "malformed kiviTuner provenance metadata: missing provenance attribute".to_string(),
            ),
        };
        let verified_res = match raw_verified {
            None => Ok(false),
            Some(ref raw) if raw.eq_ignore_ascii_case("true") => Ok(false),
            Some(ref raw) if raw.eq_ignore_ascii_case("false") => Ok(true),
            Some(ref raw) => Err(format!("unknown kiviTuner axis verified flag '{raw}'")),
        };
        match (prov_res, verified_res) {
            (Ok(prov), Ok(unverified)) => Ok((prov, unverified)),
            (Err(msg), _) | (_, Err(msg)) => Err(msg),
        }
    };

    axis.kivi_provenance = match (&axis.kivi_provenance, parsed) {
        (ParsedProvenanceMeta::Invalid(prev), _) => ParsedProvenanceMeta::Invalid(prev.clone()),
        (ParsedProvenanceMeta::Absent, Ok((p, unverified))) => ParsedProvenanceMeta::Valid {
            provenance: p,
            unverified,
        },
        (ParsedProvenanceMeta::Absent, Err(msg)) => ParsedProvenanceMeta::Invalid(msg),
        (ParsedProvenanceMeta::Valid { .. }, Err(msg)) => ParsedProvenanceMeta::Invalid(msg),
        (ParsedProvenanceMeta::Valid { provenance: prev, .. }, Ok((next, _))) if *prev != next => {
            ParsedProvenanceMeta::Invalid(format!(
                "conflicting duplicate kiviTuner axis provenance metadata ({prev:?} vs {next:?})"
            ))
        }
        (ParsedProvenanceMeta::Valid { provenance: prev, .. }, Ok(_)) => ParsedProvenanceMeta::Invalid(format!(
            "duplicate kiviTuner axis provenance metadata ({prev:?})"
        )),
    };
}

pub(super) fn read_flags_attr(e: &quick_xml::events::BytesStart) -> u32 {
    for attr in e.attributes().flatten() {
        if attr.key.into_inner().eq_ignore_ascii_case(b"flags") {
            return parse_usize(&String::from_utf8_lossy(&attr.value)).unwrap_or(0) as u32;
        }
    }
    0
}

pub(super) fn read_base_vis_attrs(e: &quick_xml::events::BytesStart) -> (u32, u8) {
    let mut base_flags = 0u32;
    let mut vis_level = 0u8;
    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner().to_ascii_uppercase();
        let val = String::from_utf8_lossy(&attr.value);
        if key.as_slice() == b"BASEFLAGS" {
            base_flags = parse_usize(&val).unwrap_or(0) as u32;
        } else if key.as_slice() == b"VISLEVEL" {
            vis_level = parse_usize(&val).unwrap_or(0).min(255) as u8;
        }
    }
    (base_flags, vis_level)
}

pub(super) fn read_header_region_attrs(
    e: &quick_xml::events::BytesStart,
    header: &mut crate::model::XdfHeaderMeta,
) {
    let mut reg_type = String::new();
    let mut name = String::new();
    let mut size_raw: Option<String> = None;
    let mut size_val: Option<usize> = None;
    let mut start_addr: Option<usize> = None;

    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner().to_ascii_uppercase();
        let val = String::from_utf8_lossy(&attr.value).trim().to_string();
        if val.is_empty() {
            continue;
        }
        match key.as_slice() {
            b"TYPE" => reg_type = val,
            b"NAME" => name = val,
            b"SIZE" => {
                size_val = parse_usize(&val);
                size_raw = Some(val);
            }
            b"STARTADDRESS" => {
                start_addr = parse_usize(&val);
            }
            _ => {}
        }
    }

    let is_primary_bin_region = reg_type.eq_ignore_ascii_case("0xFFFFFFFF")
        || name.eq_ignore_ascii_case("Binary File")
        || header.region_size.is_none();
    if is_primary_bin_region {
        if let Some(sz) = size_val {
            header.region_size = Some(sz);
        }
        if let Some(raw) = size_raw {
            header.region_size_raw = Some(raw);
        }
        if let Some(st) = start_addr {
            header.region_start_address = Some(st);
        }
    }
}

pub(super) fn read_header_attrs(e: &quick_xml::events::BytesStart, definitions: &mut Definitions) {
    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner().to_ascii_uppercase();
        let val = String::from_utf8_lossy(&attr.value).trim().to_string();
        if val.is_empty() {
            continue;
        }
        match key.as_slice() {
            b"FILEVERSION" => definitions.header.file_version = Some(val),
            b"DEFGUID" => definitions.header.def_guid = Some(val),
            b"DEFTITLE" => definitions.header.title = val,
            b"AUTHOR" => definitions.header.author = val,
            b"CODEPAGE" => {
                if let Some(cp) = parse_usize(&val) {
                    definitions.header.code_page = Some(cp as u32);
                }
            }
            _ => {}
        }
    }
}

pub(super) fn read_merge_map_attrs(e: &quick_xml::events::BytesStart) -> XdfMergeMapDef {
    let mut map = XdfMergeMapDef::default();
    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner().to_ascii_uppercase();
        let val = String::from_utf8_lossy(&attr.value).trim().to_string();
        match key.as_slice() {
            b"KIND" => map.kind = parse_usize(&val).unwrap_or(0) as u32,
            b"FROM" => map.from = normalize_unique_id(&val),
            b"TO" => map.to = normalize_unique_id(&val),
            _ => {}
        }
    }
    map
}

pub(super) fn read_synced_item_id(e: &quick_xml::events::BytesStart) -> Option<String> {
    for attr in e.attributes().flatten() {
        if attr.key.into_inner().eq_ignore_ascii_case(b"ID")
            || attr.key.into_inner().eq_ignore_ascii_case(b"OBJID")
        {
            let norm = normalize_unique_id(&String::from_utf8_lossy(&attr.value));
            if !norm.is_empty() {
                return Some(norm);
            }
        }
    }
    None
}

pub(super) fn read_lookup_entry_attrs(e: &quick_xml::events::BytesStart) -> ValueLookupEntry {
    let mut entry = ValueLookupEntry::default();
    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner().to_ascii_uppercase();
        let val = attr
            .unescape_value()
            .map(|v| v.trim().to_string())
            .unwrap_or_else(|_| String::from_utf8_lossy(&attr.value).trim().to_string());
        match key.as_slice() {
            b"INPUT" | b"VAL" | b"VALUE" => entry.input = val,
            b"OUTPUT" | b"TEXT" | b"LABEL" => entry.output = val,
            _ => {}
        }
    }
    entry
}

pub(super) fn handle_include_tag(e: &quick_xml::events::BytesStart, defs: &mut Definitions) {
    let mut path = String::new();
    let mut flags = 0u32;
    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner().to_ascii_uppercase();
        let val = String::from_utf8_lossy(&attr.value);
        if key.as_slice() == b"PATH" {
            path = val.trim().to_string();
        } else if key.as_slice() == b"FLAGS" {
            flags = parse_usize(&val).unwrap_or(0) as u32;
        }
    }
    if !path.is_empty() {
        defs.includes.push(XdfIncludeDef { path, flags });
    }
}

pub(super) fn handle_include_override_tag(e: &quick_xml::events::BytesStart, defs: &mut Definitions) {
    let mut item = XdfIncludeOverrideDef::default();
    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner().to_ascii_uppercase();
        let val = String::from_utf8_lossy(&attr.value);
        match key.as_slice() {
            b"PATH" => item.path = val.trim().to_string(),
            b"ID" => item.id = normalize_unique_id(&val),
            b"SRCID" => item.source_id = normalize_unique_id(&val),
            _ => {}
        }
    }
    if !item.path.is_empty() || !item.id.is_empty() {
        defs.include_overrides.push(item);
    }
}

pub(super) fn handle_value_lookup_ref(
    e: &quick_xml::events::BytesStart,
    current_constant: &mut Option<ConstantState>,
    current_table: &mut Option<TableState>,
) {
    let mut ref_id = String::new();
    let mut flags = 0u32;
    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner().to_ascii_uppercase();
        let val = String::from_utf8_lossy(&attr.value);
        match key.as_slice() {
            b"ID" | b"OBJID" | b"LINKOBJID" => ref_id = normalize_unique_id(&val),
            b"FLAGS" => flags = parse_usize(&val).unwrap_or(0) as u32,
            _ => {}
        }
    }
    let disable_arb = (flags & 0x04) != 0;
    if let Some(ref mut c) = current_constant {
        if !ref_id.is_empty() {
            c.lookup_ref_id = ref_id;
        }
        c.disable_arbitrary_input |= disable_arb;
    } else if let Some(ref mut t) = current_table {
        if !ref_id.is_empty() {
            t.lookup_ref_id = ref_id;
        }
        t.disable_arbitrary_input |= disable_arb;
    }
}

pub(super) fn handle_dalink(
    e: &quick_xml::events::BytesStart,
    current_axis: &mut Option<AxisState>,
    current_table: &mut Option<TableState>,
    current_constant: &mut Option<ConstantState>,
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
        } else if let Some(ref mut constant) = current_constant {
            constant.da_link_id = val;
        }
    }
}

pub(super) fn read_defaults_bits(e: &quick_xml::events::BytesStart) -> Option<usize> {
    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner().to_ascii_uppercase();
        if matches!(key.as_slice(), b"DATASIZEINBITS" | b"SIZEBITS" | b"MMEDELEMENTSIZEBITS") {
            let val = String::from_utf8_lossy(&attr.value);
            if let Some(bits) = parse_usize(&val).filter(|&b| matches!(b, 8 | 16 | 32)) {
                return Some(bits);
            }
        }
    }
    None
}

pub(super) fn handle_embedded_data(
    e: &quick_xml::events::BytesStart,
    default_bits: usize,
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
    let mut count_opt: Option<usize> = None;
    let mut embed_type_opt: Option<u8> = None;
    let mut bits = default_bits;
    let mut flags = 0u32;
    let mut mask_opt = None;
    let mut major_stride = 0i32;
    let mut minor_stride = 0i32;

    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner().to_ascii_uppercase();
        let val_str = String::from_utf8_lossy(&attr.value);
        match key.as_slice() {
            b"MMEDADDRESS" | b"ADDRESS" => {
                address = parse_usize(&val_str).unwrap_or(0);
                address_explicit = true;
            }
            b"MMEDROWCOUNT" | b"ROWCOUNT" => {
                rows = parse_usize(&val_str).unwrap_or(1);
                rows_explicit = true;
            }
            b"MMEDCOLCOUNT" | b"COLCOUNT" => {
                cols = parse_usize(&val_str).unwrap_or(1);
                cols_explicit = true;
            }
            b"COUNT" => {
                count_opt = parse_usize(&val_str).filter(|&n| n >= 1);
            }
            b"TYPE" => {
                embed_type_opt = parse_usize(&val_str).map(|t| t.min(255) as u8);
            }
            b"MMEDELEMENTSIZEBITS" | b"DATASIZEINBITS" | b"SIZEBITS" => {
                bits = parse_usize(&val_str).unwrap_or(default_bits);
            }
            b"MMEDTYPEFLAGS" | b"TYPEFLAGS" | b"FLAGS" => {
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
        if let Some(t) = embed_type_opt {
            axis.embed_type = Some(t);
        }
        if let Some(cnt) = count_opt {
            if !axis.id.eq_ignore_ascii_case("z") && axis.indexcount.is_none() {
                axis.indexcount = Some(cnt);
            }
        }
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

pub(super) fn handle_math(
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
        let val = attr
            .unescape_value()
            .map(|v| v.into_owned())
            .unwrap_or_else(|_| String::from_utf8_lossy(&attr.value).into_owned());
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

pub(super) fn handle_math_var(
    e: &quick_xml::events::BytesStart,
    base_offset: i64,
    base_subtract: i64,
    current_table: &mut Option<TableState>,
    current_axis: &mut Option<AxisState>,
    current_constant: &mut Option<ConstantState>,
) {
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
            b"SIZEINBITS" | b"SIZEBITS" | b"DATASIZEINBITS" | b"MMEDELEMENTSIZEBITS" => {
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
    let var = MathVarDef {
        id: id.clone(),
        kind,
        address,
        size_bits,
        flags,
        link_id,
    };
    let target = if let Some(ref mut axis) = current_axis {
        if axis.id.eq_ignore_ascii_case("z") {
            if let Some(ref mut table) = current_table {
                &mut table.math_vars
            } else {
                &mut axis.math_vars
            }
        } else {
            &mut axis.math_vars
        }
    } else if let Some(ref mut constant) = current_constant {
        &mut constant.math_vars
    } else if let Some(ref mut table) = current_table {
        &mut table.math_vars
    } else {
        return;
    };
    if !target.iter().any(|v| v.id == id) {
        target.push(var);
    }
}

pub(super) fn read_uniqueid(e: &quick_xml::events::BytesStart) -> String {
    for attr in e.attributes().flatten() {
        if attr.key.into_inner().eq_ignore_ascii_case(b"uniqueid") {
            return String::from_utf8_lossy(&attr.value).trim().to_string();
        }
    }
    String::new()
}

pub(super) fn handle_checksum_region(
    e: &quick_xml::events::BytesStart,
    reg: &mut ChecksumRegionState,
) {
    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner().to_ascii_uppercase();
        let val_str = String::from_utf8_lossy(&attr.value);
        match key.as_slice() {
            b"DATASTART" | b"STARTADDRESS" => {
                if let Some(v) = parse_usize(&val_str) {
                    reg.start_address = v;
                }
            }
            b"DATAEND" | b"ENDADDRESS" => {
                if let Some(v) = parse_usize(&val_str) {
                    reg.end_address = v;
                }
            }
            b"STOREADDRESS" => {
                if let Some(v) = parse_usize(&val_str) {
                    reg.store_address = v;
                }
            }
            b"DATASIZEBITS" => match parse_usize(&val_str).and_then(normalize_checksum_exact_bits) {
                Some(bits) => reg.data_bits = bits,
                None if reg.invalid_width.is_none() => {
                    reg.invalid_width = Some(format!("unsupported datasizebits '{val_str}'"));
                }
                None => {}
            },
            b"STORESIZEBITS" => match parse_usize(&val_str).and_then(normalize_checksum_exact_bits) {
                Some(bits) => reg.sum_bits = bits,
                None if reg.invalid_width.is_none() => {
                    reg.invalid_width = Some(format!("unsupported storesizebits '{val_str}'"));
                }
                None => {}
            },
            b"DATASIZE" => match parse_usize(&val_str).and_then(normalize_checksum_byte_or_bit_size) {
                Some(bits) => reg.data_bits = bits,
                None if reg.invalid_width.is_none() => {
                    reg.invalid_width = Some(format!("unsupported datasize '{val_str}'"));
                }
                None => {}
            },
            b"SUMSIZE" => match parse_usize(&val_str).and_then(normalize_checksum_byte_or_bit_size) {
                Some(bits) => reg.sum_bits = bits,
                None if reg.invalid_width.is_none() => {
                    reg.invalid_width = Some(format!("unsupported sumsize '{val_str}'"));
                }
                None => {}
            },
            b"CALCULATIONMETHOD" => {
                reg.calculation_method = val_str.trim().to_string();
            }
            b"MMEDTYPEFLAGS" | b"FLAGS" => {
                if let Some(f) = parse_usize(&val_str) {
                    reg.little_endian = (f & 0x02) != 0;
                }
            }
            _ => {}
        }
    }
}

pub(super) fn handle_patch_entry(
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
    let mut op = PatchEntryOp::Overwrite;
    let mut has_addr_or_patch = false;

    for attr in e.attributes().flatten() {
        let key = attr.key.into_inner().to_ascii_uppercase();
        let val_str = String::from_utf8_lossy(&attr.value);
        match key.as_slice() {
            b"NAME" => name = val_str.trim().to_string(),
            b"OP" => op = PatchEntryOp::from_xdf_attr(&val_str),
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
        patch.entries.push(PatchEntryDef {
            name: entry_name,
            address,
            patch_data,
            base_data,
            op,
        });
    }
}

