use super::attrs::{
    handle_category_ref, handle_checksum_region, handle_dalink, handle_embedded_data,
    handle_embedinfo, handle_include_override_tag, handle_include_tag, handle_math,
    handle_math_var, handle_patch_entry, handle_value_lookup_ref, read_base_vis_attrs,
    read_defaults_bits, read_flags_attr, read_header_attrs, read_label_attrs,
    read_lookup_entry_attrs, normalize_checksum_bits, read_merge_map_attrs, read_synced_item_id,
    read_uniqueid,
};
use super::finalize::{finalize_axis, finalize_table, resolve_joined_category, resolve_linked_axes};
use super::types::{
    apply_base_offset, check_encrypted_header, normalize_unique_id, parse_f64_opt, parse_int,
    parse_type_flags, parse_usize, read_base_offset, AxisState, ChecksumRegionState,
    ChecksumState, ConstantState, FlagState, FunctionState, LookupTableState, MergeState,
    PatchState, SyncGroupState, TableState, TextTarget, XdfError, MAX_AXIS_POINTS,
};
use kivi_core::xdf_primitives::{
    apply_base_offset_checked, normalize_checksum_exact_bits,
};
use crate::model::{
    ConstantDef, Definitions, FlagDef, FunctionDef, MapDef, PatchDef, Scaling, SyncGroupDef,
    ValueLookupTableDef, XdfChecksumDef, XdfMergeDef,
};
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::HashMap;

pub fn parse_xdf(xml_content: &str) -> Result<Vec<MapDef>, XdfError> {
    parse_xdf_full(xml_content).map(|defs| defs.maps)
}

/// Parses raw `.xdf` bytes, rejecting encrypted binary XDF headers (`05 22 97 00`) explicitly.
pub fn parse_xdf_full_bytes(bytes: &[u8]) -> Result<Definitions, XdfError> {
    parse_xdf_full_with_password(bytes, None)
}

/// Parses raw `.xdf` bytes, optionally decrypting a user-owned protected container via MD5+RC4.
pub fn parse_xdf_full_with_password(
    bytes: &[u8],
    password: Option<&str>,
) -> Result<Definitions, XdfError> {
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
    let text = String::from_utf8_lossy(effective_bytes);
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
    let mut default_bits: usize = 8;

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
        match reader.read_event_into(&mut buf)? {
            Event::Start(ref e) => {
                let tag_bytes = e.name().into_inner().to_ascii_uppercase();
                match tag_bytes.as_slice() {
                    b"XDFFORMAT" => {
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
                            let k = attr.key.into_inner().to_ascii_uppercase();
                            let v = String::from_utf8_lossy(&attr.value).trim().to_string();
                            if k.as_slice() == b"FILE" {
                                file = v;
                            } else if k.as_slice() == b"GUID" {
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
                            let v = String::from_utf8_lossy(&attr.value);
                            match k.as_slice() {
                                b"NAME" => sg.name = v.trim().to_string(),
                                b"DESC" => sg.description = v.trim().to_string(),
                                b"FLAGS" => sg.flags = parse_usize(&v).unwrap_or(0) as u32,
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
                            let v = String::from_utf8_lossy(&attr.value);
                            if k.as_slice() == b"UNIQUEID" || k.as_slice() == b"ID" {
                                id = normalize_unique_id(&v);
                            } else if k.as_slice() == b"TITLE" {
                                title = v.trim().to_string();
                            } else if k.as_slice() == b"FLAGS" {
                                flags = parse_usize(&v).unwrap_or(0) as u32;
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
                        let (base_flags, vis_level) = read_base_vis_attrs(e);
                        current_function = Some(FunctionState {
                            unique_id: normalize_unique_id(&read_uniqueid(e)),
                            base_flags,
                            vis_level,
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
                    b"DALINK" => {
                        handle_dalink(e, &mut current_axis, &mut current_table, &mut current_constant);
                    }
                    b"XDFCONSTANT" => {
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
                            let key = attr.key.into_inner().to_ascii_uppercase();
                            if key.as_slice() == b"INDEX" {
                                idx_opt = parse_usize(&String::from_utf8_lossy(&attr.value));
                            } else if key.as_slice() == b"NAME" {
                                name_opt = Some(String::from_utf8_lossy(&attr.value).to_string());
                            }
                        }
                        if let (Some(idx), Some(name)) = (idx_opt, name_opt) {
                            if !header_categories.contains_key(&idx) {
                                definitions.categories.push((idx, name.clone()));
                            }
                            header_categories.insert(idx, name);
                        } else if tag_bytes.as_slice() == b"CATEGORY" {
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
                let tag_bytes = e.name().into_inner().to_ascii_uppercase();
                match tag_bytes.as_slice() {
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
                            let key = attr.key.into_inner().to_ascii_uppercase();
                            if key.as_slice() == b"INDEX" {
                                idx_opt = parse_usize(&String::from_utf8_lossy(&attr.value));
                            } else if key.as_slice() == b"NAME" {
                                name_opt = Some(String::from_utf8_lossy(&attr.value).to_string());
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
                            let mut reg = ChecksumRegionState::default();
                            handle_checksum_region(e, &mut reg);
                            cs.regions.push(reg);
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
                                    if let Some(v) = parse_usize(&text) {
                                        reg.data_bits = normalize_checksum_bits(v);
                                    }
                                }
                            }
                        }
                        TextTarget::DataSizeBits => {
                            if let Some(ref mut cs) = current_checksum {
                                if let Some(ref mut reg) = cs.active_region {
                                    match parse_usize(&text).and_then(normalize_checksum_exact_bits) {
                                        Some(bits) => reg.data_bits = bits,
                                        None => {
                                            reg.invalid_width = Some(format!("unsupported datasizebits '{text}'"));
                                        }
                                    }
                                }
                            }
                        }
                        TextTarget::SumSize => {
                            if let Some(ref mut cs) = current_checksum {
                                if let Some(ref mut reg) = cs.active_region {
                                    if let Some(v) = parse_usize(&text) {
                                        reg.sum_bits = normalize_checksum_bits(v);
                                    }
                                }
                            }
                        }
                        TextTarget::StoreSizeBits => {
                            if let Some(ref mut cs) = current_checksum {
                                if let Some(ref mut reg) = cs.active_region {
                                    match parse_usize(&text).and_then(normalize_checksum_exact_bits) {
                                        Some(bits) => reg.sum_bits = bits,
                                        None => {
                                            reg.invalid_width = Some(format!("unsupported storesizebits '{text}'"));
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
            Event::End(ref e) => {
                let tag_bytes = e.name().into_inner().to_ascii_uppercase();
                match tag_bytes.as_slice() {
                    b"XDFHEADER" => {
                        in_xdf_header = false;
                    }
                    b"FILEVERSION"
                    | b"DEFGUID"
                    | b"DEFTITLE"
                    | b"AUTHOR"
                    | b"OPENPASSWORD"
                    | b"MODIFYPASSWORD"
                    | b"BASEOFFSET"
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
                    | b"BASEFLAGS"
                    | b"VISLEVEL"
                    | b"FINESTEP"
                    | b"COARSESTEP"
                    | b"DATATYPE"
                    | b"UNITTYPE"
                    | b"DATASIZEINBITS"
                    | b"PLUGINMODULEID"
                    | b"FILENAME"
                    | b"DATASTART"
                    | b"STARTADDRESS"
                    | b"DATAEND"
                    | b"ENDADDRESS"
                    | b"STOREADDRESS"
                    | b"DATASIZE"
                    | b"DATASIZEBITS"
                    | b"SUMSIZE"
                    | b"STORESIZEBITS"
                    | b"FLAGS"
                    | b"MMEDTYPEFLAGS"
                    | b"CALCULATIONMETHOD" => {
                        text_target = None;
                    }
                    b"MERGE" => {
                        if let Some(mg) = current_merge.take() {
                            definitions.merges.push(XdfMergeDef {
                                file: mg.file,
                                guid: mg.guid,
                                maps: mg.maps,
                            });
                        }
                    }
                    b"SYNCGROUP" => {
                        if let Some(sg) = current_sync_group.take() {
                            definitions.sync_groups.push(SyncGroupDef {
                                name: sg.name,
                                description: sg.description,
                                flags: sg.flags,
                                member_ids: sg.member_ids,
                            });
                        }
                    }
                    b"XDFLOOKUPTABLE" => {
                        if let Some(lt) = current_lookup.take() {
                            let id = if lt.id.is_empty() {
                                format!("lookup_{}", definitions.lookup_tables.len() + 1)
                            } else {
                                lt.id
                            };
                            let table_def = ValueLookupTableDef {
                                id,
                                title: lt.title.trim().to_string(),
                                flags: lt.flags,
                                entries: lt.entries,
                            };
                            if let Some(ref mut constant) = current_constant {
                                constant.disable_arbitrary_input |= (table_def.flags & 0x04) != 0;
                                constant.inline_lookup = Some(table_def);
                            } else if let Some(ref mut table) = current_table {
                                table.disable_arbitrary_input |= (table_def.flags & 0x04) != 0;
                                table.inline_lookup = Some(table_def);
                            } else {
                                definitions.lookup_tables.push(table_def);
                            }
                        }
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
                                description: func.description.trim().to_string(),
                                base_flags: func.base_flags,
                                read_only: (func.base_flags & 0x02) != 0,
                                vis_level: func.vis_level,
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
                                unique_id: (!constant.unique_id.is_empty())
                                    .then_some(constant.unique_id),
                                description: constant.description.trim().to_string(),
                                base_flags: constant.base_flags,
                                read_only: (constant.base_flags & 0x02) != 0,
                                vis_level: constant.vis_level,
                                fine_step: constant.fine_step,
                                coarse_step: constant.coarse_step,
                                data_type: constant.data_type,
                                unit_type: constant.unit_type,
                                da_link_id: (!constant.da_link_id.is_empty())
                                    .then_some(constant.da_link_id),
                                lookup_ref_id: (!constant.lookup_ref_id.is_empty())
                                    .then_some(constant.lookup_ref_id),
                                inline_lookup: constant.inline_lookup,
                                disable_arbitrary_input: constant.disable_arbitrary_input,
                                output_type: constant.output_type.max(1),
                                min_val: constant.min_val,
                                max_val: constant.max_val,
                                use_low_range: (constant.item_flags & 0x10) != 0,
                                use_high_range: (constant.item_flags & 0x20) != 0,
                                math_vars: constant.math_vars,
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
                                unique_id: (!flag.unique_id.is_empty()).then_some(flag.unique_id),
                                base_flags: flag.base_flags,
                                read_only: (flag.base_flags & 0x02) != 0,
                                vis_level: flag.vis_level,
                            });
                        }
                    }
                    b"REGION" => {
                        if let Some(ref mut cs) = current_checksum {
                            if let Some(reg) = cs.active_region.take() {
                                cs.regions.push(reg);
                            }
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
                                .map(|mut entry| {
                                    entry.address =
                                        apply_base_offset(entry.address, base_offset, base_subtract);
                                    entry
                                })
                                .collect();
                            definitions.patches.push(PatchDef {
                                id,
                                name,
                                category,
                                description: patch.description.trim().to_string(),
                                entries,
                                flags: patch.flags,
                                base_flags: patch.base_flags,
                                read_only: (patch.base_flags & 0x02) != 0,
                                vis_level: patch.vis_level,
                                is_default_signature: (patch.flags & 0x01) != 0,
                            });
                        }
                    }
                    b"XDFCHECKSUM" => {
                        if let Some(mut cs) = current_checksum.take() {
                            if let Some(dangling) = cs.active_region.take() {
                                cs.regions.push(dangling);
                            }
                            let idx = definitions.checksums.len() + 1;
                            let base_id = if cs.id.trim().is_empty() {
                                format!("checksum_{idx}")
                            } else {
                                cs.id.trim().to_string()
                            };
                            let base_name = if cs.title.trim().is_empty() {
                                format!("Checksum_{base_id}")
                            } else {
                                cs.title.trim().to_string()
                            };
                            let plugin_module_id = (!cs.plugin_module_id.is_empty())
                                .then_some(cs.plugin_module_id);
                            let filename = (!cs.filename.is_empty()).then_some(cs.filename);
                            let regions = if cs.regions.is_empty() {
                                vec![ChecksumRegionState::default()]
                            } else {
                                cs.regions
                            };
                            let multi = regions.len() > 1;
                            for (r_idx, reg) in regions.into_iter().enumerate() {
                                if let Some(err) = reg.invalid_width {
                                    return Err(XdfError::Validation(err));
                                }
                                let start_address = apply_base_offset_checked(
                                    reg.start_address,
                                    base_offset,
                                    base_subtract != 0,
                                )
                                .map_err(XdfError::Validation)?;
                                let end_address = apply_base_offset_checked(
                                    reg.end_address,
                                    base_offset,
                                    base_subtract != 0,
                                )
                                .map_err(XdfError::Validation)?;
                                let store_address = apply_base_offset_checked(
                                    reg.store_address,
                                    base_offset,
                                    base_subtract != 0,
                                )
                                .map_err(XdfError::Validation)?;
                                definitions.checksums.push(XdfChecksumDef {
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
                                    data_bits: if reg.data_bits == 0 { 8 } else { reg.data_bits },
                                    sum_bits: if reg.sum_bits == 0 { 16 } else { reg.sum_bits },
                                    little_endian: reg.little_endian,
                                    calculation_method: reg.calculation_method,
                                    plugin_module_id: plugin_module_id.clone(),
                                    filename: filename.clone(),
                                });
                            }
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

