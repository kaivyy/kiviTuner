use super::attrs::{
    handle_category_ref, handle_checksum_region, handle_dalink, handle_embedded_data,
    handle_embedinfo, handle_include_override_tag, handle_include_tag, handle_kivi_meta,
    handle_math, handle_math_var, handle_patch_entry, handle_value_lookup_ref,
    read_base_vis_attrs, read_defaults_bits, read_flags_attr, read_header_attrs,
    read_header_region_attrs, read_label_attrs,
    read_lookup_entry_attrs, read_merge_map_attrs, read_synced_item_id,
    read_uniqueid,
};
use super::finalize::resolve_linked_axes;
use super::types::{
    check_encrypted_header, normalize_unique_id, parse_f64_opt, parse_int, parse_usize,
    push_xml_general_ref, read_base_offset, AxisState, ChecksumRegionState, ChecksumState,
    ConstantState, FlagState, FunctionState, LookupTableState, MergeState, PatchState,
    SyncGroupState, TableState, TextTarget, XdfError, MAX_AXIS_POINTS,
};
use kivi_core::xdf_primitives::{
    normalize_checksum_byte_or_bit_size, normalize_checksum_exact_bits,
};
use crate::model::{Definitions, MapDef};
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::HashMap;

pub fn parse_xdf(xml_content: &str) -> Result<Vec<MapDef>, XdfError> {
    parse_xdf_full(xml_content).map(|defs| defs.maps)
}

/// Parsed XDF result pairing extracted definitions with deterministic recovery warnings.
#[derive(Debug, Clone, PartialEq)]
pub struct XdfParseOutcome {
    pub definitions: Definitions,
    pub warnings: Vec<String>,
}

/// Parses raw `.xdf` bytes, rejecting encrypted binary XDF headers (`05 22 97 00`) explicitly.
pub fn parse_xdf_full_bytes(bytes: &[u8]) -> Result<Definitions, XdfError> {
    parse_xdf_full_with_password(bytes, None)
}

/// Decodes XDF document bytes, respecting UTF BOMs, strict UTF-8, and Windows-1252 fallback.
fn decode_cp1252_byte(b: u8) -> char {
    const WIN1252_80_9F: [char; 32] = [
        '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}',
        '\u{017D}', '\u{008F}', '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}',
        '\u{2022}', '\u{2013}', '\u{2014}', '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}',
        '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
    ];
    if (0x80..=0x9F).contains(&b) {
        WIN1252_80_9F[(b - 0x80) as usize]
    } else {
        b as char
    }
}

pub(crate) fn decode_xdf_bytes(mut bytes: &[u8]) -> String {
    while let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        bytes = rest;
    }
    if bytes.len() >= 2 && matches!(&bytes[..2], [0xFF, 0xFE] | [0xFE, 0xFF]) {
        let le = bytes[0] == 0xFF;
        let (chunks, rem) = bytes[2..].as_chunks::<2>();
        let units: Vec<u16> = chunks
            .iter()
            .map(|&pair| if le { u16::from_le_bytes(pair) } else { u16::from_be_bytes(pair) })
            .collect();
        let mut decoded = String::from_utf16_lossy(&units);
        if !rem.is_empty() {
            decoded.push(char::REPLACEMENT_CHARACTER);
        }
        return decoded;
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| decode_cp1252_byte(b)).collect(),
    }
}

/// Parses raw `.xdf` bytes with optional password, returning definitions plus any recovery warnings.
pub fn parse_xdf_full_with_warnings(
    bytes: &[u8],
    password: Option<&str>,
) -> Result<XdfParseOutcome, XdfError> {
    let owned_plain;
    let effective_bytes = if bytes.starts_with(&super::types::ENCRYPTED_XDF_MAGIC) {
        if let Some(pw) = password.filter(|p| !p.is_empty()) {
            owned_plain = super::crypto::decrypt_legacy_rc4_xdf(bytes, pw)?;
            owned_plain.as_slice()
        } else {
            return Err(XdfError::Encrypted(
                "This XDF file is encrypted/protected (binary header 05 22 97 00) and cannot be imported without decryption"
                    .to_string(),
            ));
        }
    } else {
        check_encrypted_header(bytes)?;
        bytes
    };
    let text = decode_xdf_bytes(effective_bytes);
    let stripped = text.trim_start_matches('\u{feff}');
    parse_xdf_full_str_with_warnings(stripped)
}

/// Parses raw `.xdf` bytes, optionally decrypting a user-owned protected container via MD5+RC4.
pub fn parse_xdf_full_with_password(
    bytes: &[u8],
    password: Option<&str>,
) -> Result<Definitions, XdfError> {
    parse_xdf_full_with_warnings(bytes, password).map(|o| o.definitions)
}

pub fn parse_xdf_full(xml_content: &str) -> Result<Definitions, XdfError> {
    parse_xdf_full_str_with_warnings(xml_content).map(|o| o.definitions)
}

fn byte_pos_to_line_col(text: &str, byte_pos: usize) -> (usize, usize) {
    let clamped = byte_pos.min(text.len());
    let mut line = 1usize;
    let mut col = 1usize;
    for &b in &text.as_bytes()[..clamped] {
        if b == b'\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

fn recover_xdf_xml(input: &str) -> (String, Vec<String>) {
    let mut warnings = Vec::new();
    let mut out_lines = Vec::new();

    for (idx, line_raw) in input.split_inclusive('\n').enumerate() {
        let line_no = idx + 1;
        let has_nl = line_raw.ends_with('\n');
        let line = line_raw.strip_suffix('\n').unwrap_or(line_raw);
        let has_cr = line.ends_with('\r');
        let mut cur = line.strip_suffix('\r').unwrap_or(line).to_string();

        // 1. Strip XML 1.0 invalid control character numeric references (e.g., &#001;).
        if cur.contains("&#") {
            let mut cleaned = String::with_capacity(cur.len());
            let mut rest = cur.as_str();
            let mut changed = false;
            while let Some(pos) = rest.find("&#") {
                cleaned.push_str(&rest[..pos]);
                let after = &rest[pos + 2..];
                if let Some(semi) = after.find(';') {
                    let body = &after[..semi];
                    let code_opt = if let Some(hex) = body.strip_prefix('x').or_else(|| body.strip_prefix('X')) {
                        u32::from_str_radix(hex, 16).ok()
                    } else {
                        body.parse::<u32>().ok()
                    };
                    if let Some(code) = code_opt {
                        let invalid_ctrl = code < 0x20 && !matches!(code, 0x09 | 0x0A | 0x0D);
                        if invalid_ctrl {
                            changed = true;
                            rest = &after[semi + 1..];
                            continue;
                        }
                    }
                }
                cleaned.push_str("&#");
                rest = after;
            }
            if changed {
                cleaned.push_str(rest);
                cur = cleaned;
                warnings.push(format!(
                    "Removed invalid XML control character reference near line {line_no}"
                ));
            }
        }

        // 2. Fix single-line missing '<' before closing tag: <tag ...>val/tag>
        let trimmed = cur.trim();
        if trimmed.starts_with('<') && !trimmed.starts_with("<!") && !trimmed.starts_with("<?") {
            if let Some(gt) = cur.find('>') {
                let open_slice = &cur[cur.find('<').unwrap_or(0) + 1..gt];
                let tag_name = open_slice
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_end_matches('/')
                    .to_string();
                let is_empty_tag = open_slice.trim_end().ends_with('/');
                if !tag_name.is_empty() && !is_empty_tag {
                    let after_open = &cur[gt + 1..];
                    let bad_close = format!("/{tag_name}>");
                    let good_close = format!("</{tag_name}>");
                    if let Some(rel_bad) = after_open.find(&bad_close) {
                        let preceding = &after_open[..rel_bad];
                        if !preceding.ends_with('<') && !preceding.contains('<') && !preceding.contains('>') {
                            let abs_bad = gt + 1 + rel_bad;
                            let fixed = format!(
                                "{}{good_close}{}",
                                &cur[..abs_bad],
                                &cur[abs_bad + bad_close.len()..]
                            );
                            cur = fixed;
                            warnings.push(format!(
                                "Recovered missing '<' in closing tag '<{tag_name}>.../{tag_name}>' at line {line_no}"
                            ));
                        }
                    } else if tag_name.eq_ignore_ascii_case("min")
                        && after_open.contains("</max>")
                        && !after_open.split("</max>").next().unwrap_or("").contains('<')
                    {
                        cur = cur.replacen("</max>", "</min>", 1);
                        warnings.push(format!(
                            "Recovered mismatched scalar closing tag '<min>...</max>' at line {line_no}"
                        ));
                    } else if tag_name.eq_ignore_ascii_case("max")
                        && after_open.contains("</min>")
                        && !after_open.split("</min>").next().unwrap_or("").contains('<')
                    {
                        cur = cur.replacen("</min>", "</max>", 1);
                        warnings.push(format!(
                            "Recovered mismatched scalar closing tag '<max>...</min>' at line {line_no}"
                        ));
                    }
                }
            }
        }

        // 3. Deduplicate repeated attributes on a single opening/empty XML tag line.
        if let (Some(lt), Some(gt)) = (cur.find('<'), cur.rfind('>')) {
            if gt > lt {
                let tag_inner = &cur[lt + 1..gt];
                if !tag_inner.starts_with('/') && !tag_inner.starts_with('!') && !tag_inner.starts_with('?') {
                    if let Some((deduped, dup_names)) = dedup_xml_tag_attrs(tag_inner) {
                        cur = format!("{}<{deduped}>{}", &cur[..lt], &cur[gt + 1..]);
                        for name in dup_names {
                            warnings.push(format!(
                                "Deduplicated repeated attribute '{name}' in XDF tag at line {line_no}"
                            ));
                        }
                    }
                }
            }
        }

        out_lines.push(cur);
        if has_cr {
            out_lines.push("\r".to_string());
        }
        if has_nl {
            out_lines.push("\n".to_string());
        }
    }

    (out_lines.concat(), warnings)
}

fn dedup_xml_tag_attrs(tag_inner: &str) -> Option<(String, Vec<String>)> {
    let self_close = tag_inner.trim_end().ends_with('/');
    let core = tag_inner.trim_end().trim_end_matches('/').trim_end();
    let bytes = core.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let tag_name = &core[..i];
    if tag_name.is_empty() || i >= bytes.len() {
        return None;
    }
    let mut seen: Vec<String> = Vec::new();
    let mut kept: Vec<String> = Vec::new();
    let mut dups: Vec<String> = Vec::new();
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let k_start = i;
        while i < bytes.len() && bytes[i] != b'=' && !bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let key = &core[k_start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            return None;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || !matches!(bytes[i], b'"' | b'\'') {
            return None;
        }
        let quote = bytes[i];
        i += 1;
        let v_start = i;
        while i < bytes.len() && bytes[i] != quote {
            i += 1;
        }
        if i >= bytes.len() {
            return None;
        }
        let val = &core[v_start..i];
        i += 1;
        let key_lc = key.to_ascii_lowercase();
        if seen.contains(&key_lc) {
            dups.push(key.to_string());
        } else {
            seen.push(key_lc);
            kept.push(format!(r#"{key}="{val}""#));
        }
    }
    if dups.is_empty() {
        return None;
    }
    let rebuilt = if self_close {
        format!("{tag_name} {} /", kept.join(" "))
    } else {
        format!("{tag_name} {}", kept.join(" "))
    };
    Some((rebuilt, dups))
}

fn parse_xdf_full_str_with_warnings(xml_content: &str) -> Result<XdfParseOutcome, XdfError> {
    check_encrypted_header(xml_content.as_bytes())?;
    let trimmed = xml_content.trim_start_matches('\u{feff}').trim_start();
    if let Some(first) = trimmed.as_bytes().first() {
        if *first == 0x05 {
            return Err(XdfError::Encrypted(
                "This XDF file is encrypted/protected (binary header 05 22 97 00) and cannot be imported without decryption".to_string(),
            ));
        }
    }

    if super::legacy_v111::is_legacy_xdf_v111(trimmed) {
        return super::legacy_v111::parse_legacy_xdf_v111(trimmed).map(|definitions| {
            XdfParseOutcome {
                definitions,
                warnings: Vec::new(),
            }
        });
    }

    match parse_xdf_xml_strict(trimmed) {
        Ok(definitions) => Ok(XdfParseOutcome {
            definitions,
            warnings: Vec::new(),
        }),
        Err(first_err) => {
            let (recovered, warnings) = recover_xdf_xml(trimmed);
            if warnings.is_empty() {
                return Err(first_err);
            }
            match parse_xdf_xml_strict(&recovered) {
                Ok(definitions) => Ok(XdfParseOutcome {
                    definitions,
                    warnings,
                }),
                Err(second_err) => Err(second_err),
            }
        }
    }
}

fn parse_xdf_xml_strict(trimmed: &str) -> Result<Definitions, XdfError> {
    let mut reader = Reader::from_str(trimmed);

    let mut header_categories: HashMap<usize, String> = HashMap::new();
    let mut definitions = Definitions::default();
    let mut base_offset: i64 = 0;
    let mut base_subtract: i64 = 0;
    let mut default_bits: usize = 8;
    let mut saw_element = false;
    let mut open_xdf_format = false;

    let mut current_table: Option<TableState> = None;
    let mut current_function: Option<FunctionState> = None;
    let mut current_axis: Option<AxisState> = None;
    let mut current_constant: Option<ConstantState> = None;
    let mut current_flag: Option<FlagState> = None;
    let mut current_patch: Option<PatchState> = None;
    let mut current_checksum: Option<ChecksumState> = None;
    let mut current_lookup: Option<LookupTableState> = None;
    let mut current_sync_group: Option<SyncGroupState> = None;
    let mut current_merge: Option<MergeState> = None;
    let mut in_xdf_header = false;
    let mut current_label: Option<(usize, String)> = None;
    let mut in_table_math = false;
    let mut text_target: Option<TextTarget> = None;

    let mut buf = Vec::new();

    loop {
        let ev = match reader.read_event_into(&mut buf) {
            Ok(ev) => ev,
            Err(e) => {
                let pos = reader.error_position() as usize;
                let (line, col) = byte_pos_to_line_col(trimmed, pos);
                return Err(XdfError::Validation(format!(
                    "Malformed XDF XML at line {line}, column {col}: {e}"
                )));
            }
        };
        match ev {
            Event::Start(ref e) => {
                saw_element = true;
                let tag_str = e.name().into_inner().to_ascii_uppercase();
                let tag_bytes = tag_str.as_bytes();
                match tag_bytes {
                    b"XDFFORMAT" => {
                        open_xdf_format = true;
                        read_header_attrs(e, &mut definitions);
                    }
                    b"XDFHEADER" => {
                        in_xdf_header = true;
                        read_header_attrs(e, &mut definitions);
                    }
                    b"DEFAULTS" if in_xdf_header => {
                        if let Some(b) = read_defaults_bits(e) {
                            default_bits = b;
                        }
                    }
                    b"FILEVERSION" if in_xdf_header => text_target = Some(TextTarget::FileVersion),
                    b"DEFGUID" if in_xdf_header => text_target = Some(TextTarget::DefGuid),
                    b"DEFTITLE" if in_xdf_header => text_target = Some(TextTarget::DefTitle),
                    b"AUTHOR" if in_xdf_header => text_target = Some(TextTarget::Author),
                    b"OPENPASSWORD" if in_xdf_header => text_target = Some(TextTarget::OpenPassword),
                    b"MODIFYPASSWORD" if in_xdf_header => text_target = Some(TextTarget::ModifyPassword),
                    b"BASEOFFSET" => {
                        let (off, sub, has_attr) = read_base_offset(e);
                        base_offset = off;
                        base_subtract = sub;
                        definitions.header.base_offset = off;
                        definitions.header.base_subtract = sub != 0;
                        if !has_attr {
                            text_target = Some(TextTarget::BaseOffset);
                        }
                    }
                    b"INCLUDE" => handle_include_tag(e, &mut definitions),
                    b"INCLUDEOVERRIDE" => handle_include_override_tag(e, &mut definitions),
                    b"MERGE" => {
                        let mut file = String::new();
                        let mut guid = String::new();
                        for attr in e.attributes().flatten() {
                            let k = attr.key.into_inner();
                            let v = attr.value.trim().to_string();
                            if k.eq_ignore_ascii_case("FILE") {
                                file = v;
                            } else if k.eq_ignore_ascii_case("GUID") {
                                guid = v;
                            }
                        }
                        current_merge = Some(MergeState {
                            file,
                            guid,
                            maps: Vec::new(),
                        });
                    }
                    b"MAP" if current_merge.is_some() => {
                        if let Some(ref mut mg) = current_merge {
                            mg.maps.push(read_merge_map_attrs(e));
                        }
                    }
                    b"SYNCGROUP" => {
                        let mut sg = SyncGroupState::default();
                        for attr in e.attributes().flatten() {
                            let k = attr.key.into_inner().to_ascii_uppercase();
                            let v = attr.value.as_ref();
                            match k.as_str() {
                                "NAME" => sg.name = v.trim().to_string(),
                                "DESC" => sg.description = v.trim().to_string(),
                                "FLAGS" => sg.flags = parse_usize(v).unwrap_or(0) as u32,
                                _ => {}
                            }
                        }
                        current_sync_group = Some(sg);
                    }
                    b"SYNCEDITEM" if current_sync_group.is_some() => {
                        if let Some(ref mut sg) = current_sync_group {
                            if let Some(id) = read_synced_item_id(e) {
                                sg.member_ids.push(id);
                            }
                        }
                    }
                    b"XDFLOOKUPTABLE" => {
                        let mut id = String::new();
                        let mut title = String::new();
                        let mut flags = 0u32;
                        for attr in e.attributes().flatten() {
                            let k = attr.key.into_inner().to_ascii_uppercase();
                            let v = attr.value.as_ref();
                            if k == "UNIQUEID" || k == "ID" {
                                id = normalize_unique_id(v);
                            } else if k == "TITLE" {
                                title = v.trim().to_string();
                            } else if k == "FLAGS" {
                                flags = parse_usize(v).unwrap_or(0) as u32;
                            }
                        }
                        current_lookup = Some(LookupTableState {
                            id,
                            title,
                            flags,
                            entries: Vec::new(),
                        });
                    }
                    b"TABLEENTRY" | b"ROW" if current_lookup.is_some() => {
                        if let Some(ref mut lt) = current_lookup {
                            lt.entries.push(read_lookup_entry_attrs(e));
                        }
                    }
                    b"VALUELOOKUPREF" => {
                        handle_value_lookup_ref(e, &mut current_constant, &mut current_table);
                    }
                    b"XDFTABLE" => {
                        let has_open_item = current_table.is_some()
                            || current_function.is_some()
                            || current_constant.is_some()
                            || current_flag.is_some()
                            || current_patch.is_some()
                            || current_checksum.is_some();
                        if current_axis.is_some() || has_open_item {
                            return Err(XdfError::Validation(
                                "malformed nested item/axis element before <XDFTABLE>"
                                    .to_string(),
                            ));
                        }
                        let flags = read_flags_attr(e);
                        let (base_flags, vis_level) = read_base_vis_attrs(e);
                        current_table = Some(TableState {
                            unique_id: normalize_unique_id(&read_uniqueid(e)),
                            flags,
                            base_flags,
                            vis_level,
                            category: String::new(),
                            equation: "X".to_string(),
                            ..Default::default()
                        });
                    }
                    b"XDFFUNCTION" => {
                        let has_open_item = current_table.is_some()
                            || current_function.is_some()
                            || current_constant.is_some()
                            || current_flag.is_some()
                            || current_patch.is_some()
                            || current_checksum.is_some();
                        if current_axis.is_some() || has_open_item {
                            return Err(XdfError::Validation(
                                "malformed nested item/axis element before <XDFFUNCTION>"
                                    .to_string(),
                            ));
                        }
                        let (base_flags, vis_level) = read_base_vis_attrs(e);
                        current_function = Some(FunctionState {
                            unique_id: normalize_unique_id(&read_uniqueid(e)),
                            base_flags,
                            vis_level,
                            ..Default::default()
                        });
                    }
                    b"XDFAXIS" => {
                        if current_axis.is_some() {
                            return Err(XdfError::Validation(
                                "malformed nested or unclosed <XDFAXIS> element".to_string(),
                            ));
                        }
                        if current_table.is_none()
                            && current_function.is_none()
                            && current_constant.is_none()
                        {
                            return Err(XdfError::Validation(
                                "<XDFAXIS> outside <XDFTABLE>, <XDFFUNCTION>, or <XDFCONSTANT>"
                                    .to_string(),
                            ));
                        }
                        let mut axis_id = String::new();
                        for attr in e.attributes().flatten() {
                            if attr.key.into_inner().eq_ignore_ascii_case("id") {
                                axis_id = attr.value.to_lowercase().trim().to_string();
                            }
                        }
                        let (base_flags, vis_level) = read_base_vis_attrs(e);
                        current_axis = Some(AxisState {
                            id: axis_id,
                            bits: default_bits,
                            rows: 1,
                            cols: 1,
                            equation: "X".to_string(),
                            decimals: 2,
                            output_type: 1,
                            base_flags,
                            vis_level,
                            ..Default::default()
                        });
                    }
                    b"EMBEDINFO" => {
                        handle_embedinfo(e, &mut current_axis);
                    }
                    b"KIVIMETA" => {
                        handle_kivi_meta(e, &mut current_axis);
                    }
                    b"DALINK" => {
                        handle_dalink(e, &mut current_axis, &mut current_table, &mut current_constant);
                    }
                    b"XDFCONSTANT" => {
                        let has_open_item = current_table.is_some()
                            || current_function.is_some()
                            || current_constant.is_some()
                            || current_flag.is_some()
                            || current_patch.is_some()
                            || current_checksum.is_some();
                        if current_axis.is_some() || has_open_item {
                            return Err(XdfError::Validation(
                                "malformed nested item/axis element before <XDFCONSTANT>"
                                    .to_string(),
                            ));
                        }
                        let item_flags = read_flags_attr(e);
                        let (base_flags, vis_level) = read_base_vis_attrs(e);
                        current_constant = Some(ConstantState {
                            unique_id: normalize_unique_id(&read_uniqueid(e)),
                            category: String::new(),
                            bits: default_bits,
                            item_flags,
                            base_flags,
                            vis_level,
                            equation: "X".to_string(),
                            decimals: 2,
                            output_type: 1,
                            ..Default::default()
                        });
                    }
                    b"XDFFLAG" => {
                        let has_open_item = current_table.is_some()
                            || current_function.is_some()
                            || current_constant.is_some()
                            || current_flag.is_some()
                            || current_patch.is_some()
                            || current_checksum.is_some();
                        if current_axis.is_some() || has_open_item {
                            return Err(XdfError::Validation(
                                "malformed nested item/axis element before <XDFFLAG>".to_string(),
                            ));
                        }
                        let (base_flags, vis_level) = read_base_vis_attrs(e);
                        current_flag = Some(FlagState {
                            unique_id: normalize_unique_id(&read_uniqueid(e)),
                            base_flags,
                            vis_level,
                            category: String::new(),
                            bits: 8,
                            mask: 1,
                            ..Default::default()
                        });
                    }
                    b"XDFPATCH" => {
                        let has_open_item = current_table.is_some()
                            || current_function.is_some()
                            || current_constant.is_some()
                            || current_flag.is_some()
                            || current_patch.is_some()
                            || current_checksum.is_some();
                        if current_axis.is_some() || has_open_item {
                            return Err(XdfError::Validation(
                                "malformed nested item/axis element before <XDFPATCH>".to_string(),
                            ));
                        }
                        let flags = read_flags_attr(e);
                        let (base_flags, vis_level) = read_base_vis_attrs(e);
                        current_patch = Some(PatchState {
                            id: read_uniqueid(e),
                            flags,
                            base_flags,
                            vis_level,
                            category: String::new(),
                            ..Default::default()
                        });
                    }
                    b"XDFPATCHENTRY" => {
                        handle_patch_entry(e, &mut current_patch);
                    }
                    b"XDFCHECKSUM" => {
                        let has_open_item = current_table.is_some()
                            || current_function.is_some()
                            || current_constant.is_some()
                            || current_flag.is_some()
                            || current_patch.is_some()
                            || current_checksum.is_some();
                        if current_axis.is_some() || has_open_item {
                            return Err(XdfError::Validation(
                                "malformed nested item/axis element before <XDFCHECKSUM>"
                                    .to_string(),
                            ));
                        }
                        current_checksum = Some(ChecksumState {
                            id: read_uniqueid(e),
                            ..Default::default()
                        });
                    }
                    b"REGION" => {
                        if let Some(ref mut cs) = current_checksum {
                            let mut reg = ChecksumRegionState::default();
                            handle_checksum_region(e, &mut reg);
                            cs.active_region = Some(reg);
                        } else if in_xdf_header {
                            read_header_region_attrs(e, &mut definitions.header);
                        }
                    }
                    b"EMBEDDEDDATA" | b"EMBEDDED" => {
                        handle_embedded_data(
                            e,
                            default_bits,
                            &mut current_axis,
                            &mut current_constant,
                            &mut current_flag,
                        );
                    }
                    b"MATH" => {
                        in_table_math = current_table.is_some()
                            || current_axis.is_some()
                            || current_constant.is_some();
                        handle_math(
                            e,
                            &mut current_table,
                            &mut current_axis,
                            &mut current_constant,
                        );
                    }
                    b"VAR" if in_table_math => {
                        handle_math_var(
                            e,
                            base_offset,
                            base_subtract,
                            &mut current_table,
                            &mut current_axis,
                            &mut current_constant,
                        );
                    }
                    b"LABEL" if current_axis.is_some() => {
                        let (idx, val) = read_label_attrs(e);
                        current_label = Some((idx, val));
                    }
                    b"TITLE" => text_target = Some(TextTarget::Title),
                    b"CATEGORY" | b"XDFCATEGORY" => {
                        let mut idx_opt = None;
                        let mut name_opt = None;
                        for attr in e.attributes().flatten() {
                            let key = attr.key.into_inner();
                            if key.eq_ignore_ascii_case("INDEX") {
                                idx_opt = parse_usize(attr.value.as_ref());
                            } else if key.eq_ignore_ascii_case("NAME") {
                                name_opt = Some(attr.value.to_string());
                            }
                        }
                        if let (Some(idx), Some(name)) = (idx_opt, name_opt) {
                            if !header_categories.contains_key(&idx) {
                                definitions.categories.push((idx, name.clone()));
                            }
                            header_categories.insert(idx, name);
                        } else if tag_bytes == b"CATEGORY" {
                            text_target = Some(TextTarget::Category);
                        }
                    }
                    b"CATEGORYINDEX" | b"CATEGORYMEM" => {
                        let is_mem = tag_bytes == b"CATEGORYMEM";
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
                    b"BASEFLAGS" => text_target = Some(TextTarget::BaseFlags),
                    b"VISLEVEL" => text_target = Some(TextTarget::VisLevel),
                    b"FINESTEP" => text_target = Some(TextTarget::FineStep),
                    b"COARSESTEP" => text_target = Some(TextTarget::CoarseStep),
                    b"DATATYPE" => text_target = Some(TextTarget::DataType),
                    b"UNITTYPE" => text_target = Some(TextTarget::UnitType),
                    b"PLUGINMODULEID" if current_checksum.is_some() => {
                        text_target = Some(TextTarget::PluginModuleId);
                    }
                    b"FILENAME" if current_checksum.is_some() => {
                        text_target = Some(TextTarget::Filename);
                    }
                    b"DATASTART" | b"STARTADDRESS"
                        if current_checksum
                            .as_ref()
                            .is_some_and(|c| c.active_region.is_some()) =>
                    {
                        text_target = Some(TextTarget::DataStart);
                    }
                    b"DATAEND" | b"ENDADDRESS"
                        if current_checksum
                            .as_ref()
                            .is_some_and(|c| c.active_region.is_some()) =>
                    {
                        text_target = Some(TextTarget::DataEnd);
                    }
                    b"STOREADDRESS"
                        if current_checksum
                            .as_ref()
                            .is_some_and(|c| c.active_region.is_some()) =>
                    {
                        text_target = Some(TextTarget::StoreAddress);
                    }
                    b"DATASIZE"
                        if current_checksum
                            .as_ref()
                            .is_some_and(|c| c.active_region.is_some()) =>
                    {
                        text_target = Some(TextTarget::DataSize);
                    }
                    b"DATASIZEBITS" => {
                        if current_checksum.as_ref().is_some_and(|c| c.active_region.is_some()) {
                            text_target = Some(TextTarget::DataSizeBits);
                        }
                    }
                    b"DATASIZEINBITS" => {
                        if !current_checksum.as_ref().is_some_and(|c| c.active_region.is_some()) {
                            text_target = Some(TextTarget::ElementSizeBits);
                        }
                    }
                    b"SUMSIZE"
                        if current_checksum
                            .as_ref()
                            .is_some_and(|c| c.active_region.is_some()) =>
                    {
                        text_target = Some(TextTarget::SumSize);
                    }
                    b"STORESIZEBITS"
                        if current_checksum
                            .as_ref()
                            .is_some_and(|c| c.active_region.is_some()) =>
                    {
                        text_target = Some(TextTarget::StoreSizeBits);
                    }
                    b"FLAGS" | b"MMEDTYPEFLAGS"
                        if current_checksum
                            .as_ref()
                            .is_some_and(|c| c.active_region.is_some()) =>
                    {
                        text_target = Some(TextTarget::ChecksumFlags);
                    }
                    b"CALCULATIONMETHOD"
                        if current_checksum
                            .as_ref()
                            .is_some_and(|c| c.active_region.is_some()) =>
                    {
                        text_target = Some(TextTarget::CalculationMethod);
                    }
                    _ => {}
                }
            }
            Event::Empty(ref e) => {
                saw_element = true;
                let tag_str = e.name().into_inner().to_ascii_uppercase();
                let tag_bytes = tag_str.as_bytes();
                match tag_bytes {
                    b"BASEOFFSET" => {
                        let (off, sub, _) = read_base_offset(e);
                        base_offset = off;
                        base_subtract = sub;
                        definitions.header.base_offset = off;
                        definitions.header.base_subtract = sub != 0;
                    }
                    b"DEFAULTS" if in_xdf_header => {
                        if let Some(b) = read_defaults_bits(e) {
                            default_bits = b;
                        }
                    }
                    b"INCLUDE" => handle_include_tag(e, &mut definitions),
                    b"INCLUDEOVERRIDE" => handle_include_override_tag(e, &mut definitions),
                    b"MAP" if current_merge.is_some() => {
                        if let Some(ref mut mg) = current_merge {
                            mg.maps.push(read_merge_map_attrs(e));
                        }
                    }
                    b"SYNCEDITEM" if current_sync_group.is_some() => {
                        if let Some(ref mut sg) = current_sync_group {
                            if let Some(id) = read_synced_item_id(e) {
                                sg.member_ids.push(id);
                            }
                        }
                    }
                    b"TABLEENTRY" | b"ROW" if current_lookup.is_some() => {
                        if let Some(ref mut lt) = current_lookup {
                            lt.entries.push(read_lookup_entry_attrs(e));
                        }
                    }
                    b"VALUELOOKUPREF" => {
                        handle_value_lookup_ref(e, &mut current_constant, &mut current_table);
                    }
                    b"EMBEDDEDDATA" | b"EMBEDDED" => {
                        handle_embedded_data(
                            e,
                            default_bits,
                            &mut current_axis,
                            &mut current_constant,
                            &mut current_flag,
                        );
                    }
                    b"EMBEDINFO" => {
                        handle_embedinfo(e, &mut current_axis);
                    }
                    b"KIVIMETA" => {
                        handle_kivi_meta(e, &mut current_axis);
                    }
                    b"DALINK" => {
                        handle_dalink(e, &mut current_axis, &mut current_table, &mut current_constant);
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
                        handle_math_var(
                            e,
                            base_offset,
                            base_subtract,
                            &mut current_table,
                            &mut current_axis,
                            &mut current_constant,
                        );
                    }
                    b"CATEGORY" | b"XDFCATEGORY" => {
                        let mut idx_opt = None;
                        let mut name_opt = None;
                        for attr in e.attributes().flatten() {
                            let key = attr.key.into_inner();
                            if key.eq_ignore_ascii_case("INDEX") {
                                idx_opt = parse_usize(attr.value.as_ref());
                            } else if key.eq_ignore_ascii_case("NAME") {
                                name_opt = Some(attr.value.to_string());
                            }
                        }
                        if let (Some(idx), Some(name)) = (idx_opt, name_opt) {
                            if !header_categories.contains_key(&idx) {
                                definitions.categories.push((idx, name.clone()));
                            }
                            header_categories.insert(idx, name);
                        }
                    }
                    b"CATEGORYINDEX" | b"CATEGORYMEM" => {
                        let is_mem = tag_bytes == b"CATEGORYMEM";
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
                            let mut reg = ChecksumRegionState::default();
                            handle_checksum_region(e, &mut reg);
                            cs.regions.push(reg);
                        } else if in_xdf_header {
                            read_header_region_attrs(e, &mut definitions.header);
                        }
                    }
                    _ => {}
                }
            }
            Event::Text(ref e) => {
                let t = e.as_ref();
                if let Some((ref _idx, ref mut val)) = current_label {
                    if val.is_empty() {
                        val.push_str(t);
                    }
                    continue;
                }
                if let Some(target) = text_target {
                    let text = t.to_string();
                    match target {
                        TextTarget::FileVersion => {
                            let v = text.trim().to_string();
                            if !v.is_empty() {
                                definitions.header.file_version = Some(v);
                            }
                        }
                        TextTarget::DefGuid => {
                            let g = text.trim().to_string();
                            if !g.is_empty() {
                                definitions.header.def_guid = Some(g);
                            }
                        }
                        TextTarget::DefTitle => definitions.header.title.push_str(&text),
                        TextTarget::Author => definitions.header.author.push_str(&text),
                        TextTarget::OpenPassword => {
                            if !text.trim().is_empty() {
                                definitions.header.has_open_password = true;
                            }
                        }
                        TextTarget::ModifyPassword => {
                            if !text.trim().is_empty() {
                                definitions.header.has_modify_password = true;
                            }
                        }
                        TextTarget::BaseOffset => {
                            if let Some(v) = parse_int(&text) {
                                base_offset = v;
                                definitions.header.base_offset = v;
                            }
                        }
                        TextTarget::Title => {
                            if let Some(ref mut lt) = current_lookup {
                                lt.title.push_str(&text);
                            } else if let Some(ref mut t) = current_table {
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
                            } else if in_xdf_header {
                                definitions.header.title.push_str(&text);
                            }
                        }
                        TextTarget::Category => {
                            if let Some(ref mut t) = current_table {
                                t.category.push_str(&text);
                            } else if let Some(ref mut f) = current_function {
                                f.category.push_str(&text);
                            } else if let Some(ref mut c) = current_constant {
                                c.category.push_str(&text);
                            } else if let Some(ref mut fl) = current_flag {
                                fl.category.push_str(&text);
                            } else if let Some(ref mut p) = current_patch {
                                p.category.push_str(&text);
                            }
                        }
                        TextTarget::Description => {
                            if let Some(ref mut p) = current_patch {
                                p.description.push_str(&text);
                            } else if let Some(ref mut t) = current_table {
                                t.description.push_str(&text);
                            } else if let Some(ref mut f) = current_function {
                                f.description.push_str(&text);
                            } else if let Some(ref mut c) = current_constant {
                                c.description.push_str(&text);
                            } else if in_xdf_header {
                                definitions.header.description.push_str(&text);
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
                            if let Some(ot) = parse_usize(&text) {
                                let clamped = ot.min(255) as u8;
                                if let Some(ref mut a) = current_axis {
                                    a.output_type = clamped;
                                } else if let Some(ref mut c) = current_constant {
                                    c.output_type = clamped;
                                }
                            }
                        }
                        TextTarget::MinVal => {
                            let val = parse_f64_opt(&text);
                            if let Some(ref mut a) = current_axis {
                                a.min_val = val;
                            } else if let Some(ref mut c) = current_constant {
                                c.min_val = val;
                            }
                        }
                        TextTarget::MaxVal => {
                            let val = parse_f64_opt(&text);
                            if let Some(ref mut a) = current_axis {
                                a.max_val = val;
                            } else if let Some(ref mut c) = current_constant {
                                c.max_val = val;
                            }
                        }
                        TextTarget::Mask => {
                            if let Some(ref mut f) = current_flag {
                                if let Some(mask) = parse_usize(&text) {
                                    f.mask = mask as u32;
                                }
                            }
                        }
                        TextTarget::BaseFlags => {
                            if let Some(bf) = parse_usize(&text) {
                                let bf_u32 = bf as u32;
                                if let Some(ref mut a) = current_axis {
                                    a.base_flags = bf_u32;
                                } else if let Some(ref mut t) = current_table {
                                    t.base_flags = bf_u32;
                                } else if let Some(ref mut f) = current_function {
                                    f.base_flags = bf_u32;
                                } else if let Some(ref mut c) = current_constant {
                                    c.base_flags = bf_u32;
                                } else if let Some(ref mut fl) = current_flag {
                                    fl.base_flags = bf_u32;
                                } else if let Some(ref mut p) = current_patch {
                                    p.base_flags = bf_u32;
                                }
                            }
                        }
                        TextTarget::VisLevel => {
                            if let Some(vl) = parse_usize(&text) {
                                let lvl = vl.min(10) as u8;
                                if let Some(ref mut a) = current_axis {
                                    a.vis_level = lvl;
                                } else if let Some(ref mut t) = current_table {
                                    t.vis_level = lvl;
                                } else if let Some(ref mut f) = current_function {
                                    f.vis_level = lvl;
                                } else if let Some(ref mut c) = current_constant {
                                    c.vis_level = lvl;
                                } else if let Some(ref mut fl) = current_flag {
                                    fl.vis_level = lvl;
                                } else if let Some(ref mut p) = current_patch {
                                    p.vis_level = lvl;
                                }
                            }
                        }
                        TextTarget::FineStep => {
                            if let Some(v) = parse_f64_opt(&text).filter(|v| *v > 0.0) {
                                if let Some(ref mut a) = current_axis {
                                    a.fine_step = Some(v);
                                } else if let Some(ref mut c) = current_constant {
                                    c.fine_step = Some(v);
                                }
                            }
                        }
                        TextTarget::CoarseStep => {
                            if let Some(v) = parse_f64_opt(&text).filter(|v| *v > 0.0) {
                                if let Some(ref mut a) = current_axis {
                                    a.coarse_step = Some(v);
                                } else if let Some(ref mut c) = current_constant {
                                    c.coarse_step = Some(v);
                                }
                            }
                        }
                        TextTarget::DataType => {
                            if let Some(v) = parse_usize(&text) {
                                let dt = v as u32;
                                if let Some(ref mut a) = current_axis {
                                    a.data_type = Some(dt);
                                } else if let Some(ref mut c) = current_constant {
                                    c.data_type = Some(dt);
                                }
                            }
                        }
                        TextTarget::UnitType => {
                            if let Some(v) = parse_usize(&text) {
                                let ut = v as u32;
                                if let Some(ref mut a) = current_axis {
                                    a.unit_type = Some(ut);
                                } else if let Some(ref mut c) = current_constant {
                                    c.unit_type = Some(ut);
                                }
                            }
                        }
                        TextTarget::ElementSizeBits => {
                            if let Some(b) = parse_usize(&text).filter(|&v| matches!(v, 8 | 16 | 32)) {
                                if let Some(ref mut a) = current_axis {
                                    a.bits = b;
                                } else if let Some(ref mut c) = current_constant {
                                    c.bits = b;
                                }
                            }
                        }
                        TextTarget::PluginModuleId => {
                            if let Some(ref mut cs) = current_checksum {
                                cs.plugin_module_id = text.trim().to_string();
                            }
                        }
                        TextTarget::Filename => {
                            if let Some(ref mut cs) = current_checksum {
                                cs.filename = text.trim().to_string();
                            }
                        }
                        TextTarget::DataStart => {
                            if let Some(ref mut cs) = current_checksum {
                                if let Some(ref mut reg) = cs.active_region {
                                    if let Some(addr) = parse_usize(&text) {
                                        reg.start_address = addr;
                                    }
                                }
                            }
                        }
                        TextTarget::DataEnd => {
                            if let Some(ref mut cs) = current_checksum {
                                if let Some(ref mut reg) = cs.active_region {
                                    if let Some(addr) = parse_usize(&text) {
                                        reg.end_address = addr;
                                    }
                                }
                            }
                        }
                        TextTarget::StoreAddress => {
                            if let Some(ref mut cs) = current_checksum {
                                if let Some(ref mut reg) = cs.active_region {
                                    if let Some(addr) = parse_usize(&text) {
                                        reg.store_address = addr;
                                    }
                                }
                            }
                        }
                        TextTarget::DataSize => {
                            if let Some(ref mut cs) = current_checksum {
                                if let Some(ref mut reg) = cs.active_region {
                                    if !text.trim().is_empty() {
                                        match parse_usize(&text)
                                            .and_then(normalize_checksum_byte_or_bit_size)
                                        {
                                            Some(bits) => reg.data_bits = bits,
                                            None if reg.invalid_width.is_none() => {
                                                reg.invalid_width =
                                                    Some(format!("unsupported datasize '{text}'"));
                                            }
                                            None => {}
                                        }
                                    }
                                }
                            }
                        }
                        TextTarget::DataSizeBits => {
                            if let Some(ref mut cs) = current_checksum {
                                if let Some(ref mut reg) = cs.active_region {
                                    if !text.trim().is_empty() {
                                        match parse_usize(&text)
                                            .and_then(normalize_checksum_exact_bits)
                                        {
                                            Some(bits) => reg.data_bits = bits,
                                            None if reg.invalid_width.is_none() => {
                                                reg.invalid_width = Some(format!(
                                                    "unsupported datasizebits '{text}'"
                                                ));
                                            }
                                            None => {}
                                        }
                                    }
                                }
                            }
                        }
                        TextTarget::SumSize => {
                            if let Some(ref mut cs) = current_checksum {
                                if let Some(ref mut reg) = cs.active_region {
                                    if !text.trim().is_empty() {
                                        match parse_usize(&text)
                                            .and_then(normalize_checksum_byte_or_bit_size)
                                        {
                                            Some(bits) => reg.sum_bits = bits,
                                            None if reg.invalid_width.is_none() => {
                                                reg.invalid_width =
                                                    Some(format!("unsupported sumsize '{text}'"));
                                            }
                                            None => {}
                                        }
                                    }
                                }
                            }
                        }
                        TextTarget::StoreSizeBits => {
                            if let Some(ref mut cs) = current_checksum {
                                if let Some(ref mut reg) = cs.active_region {
                                    if !text.trim().is_empty() {
                                        match parse_usize(&text)
                                            .and_then(normalize_checksum_exact_bits)
                                        {
                                            Some(bits) => reg.sum_bits = bits,
                                            None if reg.invalid_width.is_none() => {
                                                reg.invalid_width = Some(format!(
                                                    "unsupported storesizebits '{text}'"
                                                ));
                                            }
                                            None => {}
                                        }
                                    }
                                }
                            }
                        }
                        TextTarget::ChecksumFlags => {
                            if let Some(ref mut cs) = current_checksum {
                                if let Some(ref mut reg) = cs.active_region {
                                    if let Some(flags) = parse_int(&text) {
                                        if (flags & 0x02) != 0 {
                                            reg.little_endian = true;
                                        }
                                    }
                                }
                            }
                        }
                        TextTarget::CalculationMethod => {
                            if let Some(ref mut cs) = current_checksum {
                                if let Some(ref mut reg) = cs.active_region {
                                    reg.calculation_method = text.trim().to_string();
                                }
                            }
                        }
                    }
                }
            }
            Event::GeneralRef(ref e) => {
                let mut resolved = String::new();
                push_xml_general_ref(&mut resolved, e);
                if let Some((ref _idx, ref mut val)) = current_label {
                    val.push_str(&resolved);
                    continue;
                }
                if let Some(target) = text_target {
                    match target {
                        TextTarget::DefTitle => definitions.header.title.push_str(&resolved),
                        TextTarget::Author => definitions.header.author.push_str(&resolved),
                        TextTarget::Title => {
                            if let Some(ref mut lt) = current_lookup {
                                lt.title.push_str(&resolved);
                            } else if let Some(ref mut t) = current_table {
                                t.title.push_str(&resolved);
                            } else if let Some(ref mut f) = current_function {
                                f.title.push_str(&resolved);
                            } else if let Some(ref mut c) = current_constant {
                                c.title.push_str(&resolved);
                            } else if let Some(ref mut fl) = current_flag {
                                fl.title.push_str(&resolved);
                            } else if let Some(ref mut p) = current_patch {
                                p.title.push_str(&resolved);
                            } else if let Some(ref mut cs) = current_checksum {
                                cs.title.push_str(&resolved);
                            } else if in_xdf_header {
                                definitions.header.title.push_str(&resolved);
                            }
                        }
                        TextTarget::Category => {
                            if let Some(ref mut t) = current_table {
                                t.category.push_str(&resolved);
                            } else if let Some(ref mut f) = current_function {
                                f.category.push_str(&resolved);
                            } else if let Some(ref mut c) = current_constant {
                                c.category.push_str(&resolved);
                            } else if let Some(ref mut fl) = current_flag {
                                fl.category.push_str(&resolved);
                            } else if let Some(ref mut p) = current_patch {
                                p.category.push_str(&resolved);
                            }
                        }
                        TextTarget::Description => {
                            if let Some(ref mut p) = current_patch {
                                p.description.push_str(&resolved);
                            } else if let Some(ref mut t) = current_table {
                                t.description.push_str(&resolved);
                            } else if let Some(ref mut f) = current_function {
                                f.description.push_str(&resolved);
                            } else if let Some(ref mut c) = current_constant {
                                c.description.push_str(&resolved);
                            } else if in_xdf_header {
                                definitions.header.description.push_str(&resolved);
                            }
                        }
                        TextTarget::Units => {
                            if let Some(ref mut a) = current_axis {
                                a.unit.push_str(&resolved);
                            } else if let Some(ref mut c) = current_constant {
                                c.unit.push_str(&resolved);
                            }
                        }
                        _ => {}
                    }
                }
            }
            Event::End(ref e) => {
                let tag_str = e.name().into_inner().to_ascii_uppercase();
                let tag_bytes = tag_str.as_bytes();
                if tag_bytes == b"XDFFORMAT" {
                    open_xdf_format = false;
                }
                super::parser_end::handle_end_tag(
                    tag_bytes,
                    super::parser_end::EndTagContext {
                        definitions: &mut definitions,
                        base_offset,
                        base_subtract,
                        current_table: &mut current_table,
                        current_function: &mut current_function,
                        current_axis: &mut current_axis,
                        current_constant: &mut current_constant,
                        current_flag: &mut current_flag,
                        current_patch: &mut current_patch,
                        current_checksum: &mut current_checksum,
                        current_lookup: &mut current_lookup,
                        current_sync_group: &mut current_sync_group,
                        current_merge: &mut current_merge,
                        in_xdf_header: &mut in_xdf_header,
                        current_label: &mut current_label,
                        in_table_math: &mut in_table_math,
                        text_target: &mut text_target,
                    },
                )?;
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }

    if !saw_element {
        return Err(XdfError::Validation(
            "Empty XDF XML document: no root or definition elements found".to_string(),
        ));
    }
    if open_xdf_format
        && definitions.maps.is_empty()
        && definitions.constants.is_empty()
        && definitions.flags.is_empty()
        && definitions.patches.is_empty()
        && definitions.checksums.is_empty()
        && definitions.functions.is_empty()
    {
        return Err(XdfError::Validation(
            "Truncated XDF XML document: unclosed <XDFFORMAT> root element with 0 definitions"
                .to_string(),
        ));
    }
    if current_axis.is_some()
        || current_table.is_some()
        || current_function.is_some()
        || current_constant.is_some()
        || current_flag.is_some()
        || current_patch.is_some()
        || current_checksum.is_some()
    {
        return Err(XdfError::Validation(
            "unclosed XDF container or axis at end of document".to_string(),
        ));
    }

    resolve_linked_axes(&mut definitions);

    Ok(definitions)
}

