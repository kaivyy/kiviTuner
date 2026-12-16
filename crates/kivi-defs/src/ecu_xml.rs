//! Standard `<roms>/<rom>`, EcuFlash `<include>`/`<scaling name="...">`, and DQ250
//! `<ecus>/<ecu_struct>` XML ECU definition importer and exporter.

use crate::model::{
    AxisDef, AxisProvenance, AxisSource, ConstantDef, Definitions, FlagDef, MapDef, Scaling,
};
use kivi_core::types::{DType, Endian};
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

const MAX_ECU_XML_DEPTH: usize = 64;
const MAX_DQ250_AXIS_POINTS: usize = 4096;
const MAX_ECU_XML_FILE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_ECU_XML_SCAN_FILES: usize = 256;

#[derive(Debug, Clone)]
struct XmlNode {
    name: String,
    attrs: BTreeMap<String, String>,
    text: String,
    children: Vec<XmlNode>,
}

impl Drop for XmlNode {
    fn drop(&mut self) {
        if self.children.is_empty() {
            return;
        }
        let mut stack = std::mem::take(&mut self.children);
        while let Some(mut node) = stack.pop() {
            if !node.children.is_empty() {
                stack.append(&mut node.children);
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EcuXmlImportResult {
    pub rom_id: String,
    pub definitions: Definitions,
    pub warnings: Vec<String>,
}

fn parse_xml_tree(xml: &str) -> Result<Vec<XmlNode>, String> {
    let mut reader = Reader::from_str(xml);
    let mut stack: Vec<XmlNode> = Vec::new();
    let mut roots: Vec<XmlNode> = Vec::new();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                if stack.len() >= MAX_ECU_XML_DEPTH {
                    return Err(format!(
                        "ECU XML nesting depth exceeds safe limit ({MAX_ECU_XML_DEPTH})"
                    ));
                }
                let name = e.name().into_inner().to_string();
                let mut attrs = BTreeMap::new();
                for a in e.attributes().flatten() {
                    let k = a.key.into_inner().to_string();
                    let v = a.normalized_value(quick_xml::XmlVersion::Implicit1_0).map(|s| s.into_owned()).unwrap_or_default();
                    attrs.insert(k, v);
                }
                stack.push(XmlNode {
                    name,
                    attrs,
                    text: String::new(),
                    children: Vec::new(),
                });
            }
            Ok(Event::Empty(e)) => {
                let name = e.name().into_inner().to_string();
                let mut attrs = BTreeMap::new();
                for a in e.attributes().flatten() {
                    let k = a.key.into_inner().to_string();
                    let v = a.normalized_value(quick_xml::XmlVersion::Implicit1_0).map(|s| s.into_owned()).unwrap_or_default();
                    attrs.insert(k, v);
                }
                let node = XmlNode {
                    name,
                    attrs,
                    text: String::new(),
                    children: Vec::new(),
                };
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(node);
                } else {
                    roots.push(node);
                }
            }
            Ok(Event::Text(e)) => {
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(e.as_ref());
                }
            }
            Ok(Event::GeneralRef(e)) => {
                if let Some(top) = stack.last_mut() {
                    crate::xdf::types::push_xml_general_ref(&mut top.text, &e);
                }
            }
            Ok(Event::End(_)) => {
                if let Some(mut done) = stack.pop() {
                    done.text = done.text.trim().to_string();
                    if let Some(parent) = stack.last_mut() {
                        parent.children.push(done);
                    } else {
                        roots.push(done);
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("ECU XML parse error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(roots)
}

fn parse_hex_addr(s: Option<&str>) -> Option<usize> {
    let clean = s?
        .trim()
        .trim_start_matches('#')
        .trim_start_matches("0x")
        .trim_start_matches("0X");
    if clean.is_empty() {
        return None;
    }
    usize::from_str_radix(clean, 16).ok()
}

fn table_addr_attr(el: &XmlNode) -> Option<&str> {
    el.attrs
        .get("storageaddress")
        .or_else(|| el.attrs.get("address"))
        .map(String::as_str)
}

fn parse_dec_size(s: Option<&str>) -> Option<usize> {
    let n = s?.trim().parse::<usize>().ok()?;
    (n > 0).then_some(n)
}

fn parse_storage_with_fallback(
    attrs: &BTreeMap<String, String>,
    fallback: Option<&XmlNode>,
    default_endian: Endian,
) -> Option<(DType, Endian)> {
    let st = attrs
        .get("storagetype")
        .or_else(|| fallback.and_then(|f| f.attrs.get("storagetype")))?
        .trim()
        .to_ascii_lowercase();
    let dtype = match st.as_str() {
        "uint8" | "u8" => DType::U8,
        "int8" | "i8" | "s8" => DType::I8,
        "uint16" | "u16" => DType::U16,
        "int16" | "i16" | "s16" => DType::I16,
        "uint32" | "u32" => DType::U32,
        "int32" | "i32" | "s32" => DType::I32,
        "float" | "f32" => DType::F32,
        _ => return None,
    };
    let endian_attr = attrs
        .get("endian")
        .or_else(|| fallback.and_then(|f| f.attrs.get("endian")));
    let endian = if dtype.byte_size() == 1 {
        Endian::Little
    } else if let Some(e) = endian_attr {
        if e.eq_ignore_ascii_case("little") {
            Endian::Little
        } else {
            Endian::Big
        }
    } else {
        default_endian
    };
    Some((dtype, endian))
}

fn digits_from_format(fmt: Option<&str>) -> u8 {
    let Some(f) = fmt else {
        return 2;
    };
    if let Some(dot) = f.find('.') {
        let digits: String = f[dot + 1..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        digits.parse::<u8>().unwrap_or(2)
    } else {
        0
    }
}

fn normalize_equation_x(raw: &str) -> String {
    let replaced_bracket = raw.trim().replace("[x]", "X").replace("[X]", "X");
    let bytes = replaced_bracket.as_bytes();
    let mut out = String::with_capacity(replaced_bracket.len() + 4);
    for (i, ch) in replaced_bracket.char_indices() {
        if ch == 'x' {
            let prev_is_word = i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
            let next_is_word = bytes
                .get(i + 1)
                .is_some_and(|&b| b.is_ascii_alphanumeric() || b == b'_');
            if !prev_is_word && !next_is_word {
                out.push('X');
                continue;
            }
        }
        if ch == '.'
            && (i == 0 || !bytes[i - 1].is_ascii_digit())
            && bytes.get(i + 1).is_some_and(|b| b.is_ascii_digit())
        {
            out.push('0');
        }
        out.push(ch);
    }
    if out.is_empty() {
        "X".to_string()
    } else {
        out
    }
}

fn extract_scaling_from<'a>(
    node: &'a XmlNode,
    named_scalings: &'a HashMap<String, XmlNode>,
) -> (Scaling, Option<&'a XmlNode>) {
    if let Some(sc) = node.children.iter().find(|c| c.name == "scaling") {
        let units = sc.attrs.get("units").cloned().unwrap_or_default();
        let decimals = digits_from_format(sc.attrs.get("format").map(String::as_str));
        let raw_eq = sc
            .attrs
            .get("expression")
            .or_else(|| sc.attrs.get("expr"))
            .or_else(|| sc.attrs.get("toexpr"))
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("X");
        return (
            Scaling {
                equation: normalize_equation_x(raw_eq),
                unit: units,
                decimals,
            },
            Some(sc),
        );
    }
    if let Some(sc_ref) = node.attrs.get("scaling") {
        if let Some(sc) = named_scalings
            .get(sc_ref)
            .or_else(|| named_scalings.get(&sc_ref.to_ascii_lowercase()))
        {
            let units = sc.attrs.get("units").cloned().unwrap_or_default();
            let decimals = digits_from_format(sc.attrs.get("format").map(String::as_str));
            let raw_eq = sc
                .attrs
                .get("expression")
                .or_else(|| sc.attrs.get("expr"))
                .or_else(|| sc.attrs.get("toexpr"))
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .unwrap_or("X");
            return (
                Scaling {
                    equation: normalize_equation_x(raw_eq),
                    unit: units,
                    decimals,
                },
                None,
            );
        }
    }
    (Scaling::default(), None)
}

fn collect_roms(root: &XmlNode, out: &mut Vec<XmlNode>) {
    let mut stack = vec![(root, 0usize)];
    while let Some((node, depth)) = stack.pop() {
        if node.name == "rom" {
            out.push(node.clone());
        } else if depth < MAX_ECU_XML_DEPTH {
            for ch in node.children.iter().rev() {
                stack.push((ch, depth + 1));
            }
        }
    }
}

#[derive(Debug, Clone, Default)]
struct RomNodeMeta {
    xmlid: String,
    internal_id_str: String,
    internal_id_addr: Option<usize>,
    filesize_bytes: Option<usize>,
    has_concrete_storage: bool,
}

fn parse_filesize_bytes(s: Option<&str>) -> Option<usize> {
    let raw = s?.trim().to_ascii_lowercase();
    if raw.is_empty() {
        return None;
    }
    if let Some(num) = raw.strip_suffix("kb") {
        num.trim().parse::<usize>().ok().map(|n| n.saturating_mul(1024))
    } else if let Some(num) = raw.strip_suffix("mb") {
        num.trim()
            .parse::<usize>()
            .ok()
            .map(|n| n.saturating_mul(1024 * 1024))
    } else if let Some(num) = raw.strip_suffix('b') {
        num.trim().parse::<usize>().ok()
    } else {
        raw.parse::<usize>().ok()
    }
}

fn rom_meta_of(rom: &XmlNode) -> RomNodeMeta {
    let mut meta = RomNodeMeta {
        has_concrete_storage: rom
            .children
            .iter()
            .any(|c| c.name == "table" && table_addr_attr(c).is_some()),
        ..Default::default()
    };
    if let Some(rid) = rom.children.iter().find(|c| c.name == "romid") {
        for ch in &rid.children {
            match ch.name.as_str() {
                "xmlid" => meta.xmlid = ch.text.trim().to_string(),
                "internalidstring" => meta.internal_id_str = ch.text.trim().to_string(),
                "internalidaddress" => meta.internal_id_addr = parse_hex_addr(Some(ch.text.as_str())),
                "filesize" => meta.filesize_bytes = parse_filesize_bytes(Some(ch.text.as_str())),
                _ => {}
            }
        }
    }
    meta
}

fn rom_id_of(rom: &XmlNode) -> String {
    rom_meta_of(rom).xmlid
}

fn select_target_rom(rom_nodes: &[XmlNode], rom_bytes: Option<&[u8]>) -> (XmlNode, Option<String>) {
    if rom_nodes.len() == 1 {
        return (rom_nodes[0].clone(), None);
    }

    if let Some(bytes) = rom_bytes {
        let mut best_idx = None;
        let mut best_score = (0u8, false, false, 0usize);
        let mut candidates_with_id = 0usize;

        for (idx, node) in rom_nodes.iter().enumerate() {
            let meta = rom_meta_of(node);
            if !meta.internal_id_str.is_empty() {
                candidates_with_id += 1;
            }
            let id_bytes = meta.internal_id_str.as_bytes();
            let exact_addr_match = id_bytes.len() >= 3
                && meta.internal_id_addr.is_some_and(|addr| {
                    addr.checked_add(id_bytes.len())
                        .is_some_and(|end| end <= bytes.len() && &bytes[addr..end] == id_bytes)
                });
            let anywhere_match = !exact_addr_match
                && id_bytes.len() >= 4
                && bytes.windows(id_bytes.len()).any(|w| w == id_bytes);
            let match_tier = if exact_addr_match {
                2u8
            } else if anywhere_match {
                1u8
            } else {
                0u8
            };
            let filesize_match = meta.filesize_bytes == Some(bytes.len());
            let score = (match_tier, filesize_match, meta.has_concrete_storage, idx);
            if best_idx.is_none() || score > best_score {
                best_idx = Some(idx);
                best_score = score;
            }
        }

        let idx = best_idx.unwrap_or(rom_nodes.len() - 1);
        let chosen = rom_nodes[idx].clone();
        let warn = if best_score.0 == 0 && candidates_with_id > 0 {
            let chosen_id = rom_id_of(&chosen);
            Some(format!(
                "No <internalidstring> in ECU XML matched loaded ROM ({candidates_with_id} candidate(s) checked); fell back to '{}'",
                if chosen_id.is_empty() { "ROM" } else { chosen_id.as_str() }
            ))
        } else {
            None
        };
        return (chosen, warn);
    }

    let chosen = rom_nodes
        .iter()
        .rev()
        .find(|n| rom_meta_of(n).has_concrete_storage)
        .cloned()
        .unwrap_or_else(|| rom_nodes[rom_nodes.len() - 1].clone());
    (chosen, None)
}

fn merge_table_nodes_depth(base: &XmlNode, over: &XmlNode, depth: usize) -> XmlNode {
    let mut merged = base.clone();
    for (k, v) in &over.attrs {
        merged.attrs.insert(k.clone(), v.clone());
    }
    if depth >= MAX_ECU_XML_DEPTH {
        return merged;
    }
    for ov_ch in &over.children {
        if ov_ch.name == "table" {
            let ov_type = ov_ch.attrs.get("type");
            let ov_name = ov_ch.attrs.get("name");
            if let Some(pos) = merged.children.iter().position(|c| {
                if c.name != "table" {
                    return false;
                }
                match (c.attrs.get("type"), ov_type) {
                    (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
                    (_, None) => match (c.attrs.get("name"), ov_name) {
                        (Some(na), Some(nb)) => na.eq_ignore_ascii_case(nb),
                        _ => false,
                    },
                    _ => false,
                }
            }) {
                let m = merge_table_nodes_depth(&merged.children[pos], ov_ch, depth + 1);
                merged.children[pos] = m;
            } else {
                merged.children.push(ov_ch.clone());
            }
        } else if matches!(ov_ch.name.as_str(), "scaling" | "description") {
            if let Some(pos) = merged.children.iter().position(|c| c.name == ov_ch.name) {
                merged.children[pos] = ov_ch.clone();
            } else {
                merged.children.push(ov_ch.clone());
            }
        }
    }
    merged
}

fn merge_table_nodes(base: &XmlNode, over: &XmlNode) -> XmlNode {
    merge_table_nodes_depth(base, over, 0)
}

fn find_nodes<'a>(root: &'a XmlNode, tag: &str, out: &mut Vec<&'a XmlNode>) {
    let mut stack = vec![(root, 0usize)];
    while let Some((node, depth)) = stack.pop() {
        if node.name == tag {
            out.push(node);
        }
        if depth < MAX_ECU_XML_DEPTH {
            for ch in node.children.iter().rev() {
                stack.push((ch, depth + 1));
            }
        }
    }
}

fn parse_dq250_ecu_struct_xml(roots: &[XmlNode]) -> Result<EcuXmlImportResult, String> {
    let mut structs = Vec::new();
    for r in roots {
        find_nodes(r, "ecu_struct", &mut structs);
    }
    if structs.is_empty() {
        return Err("No <rom> or <ecu_struct> elements found in ECU XML".to_string());
    }

    let mut defs = Definitions::default();
    let mut warnings = Vec::new();
    let st = structs[0];
    let default_endian = if st
        .attrs
        .get("endian")
        .is_some_and(|e| e.eq_ignore_ascii_case("big"))
    {
        Endian::Big
    } else {
        Endian::Little
    };

    for mnode in &st.children {
        if mnode.name != "map" {
            continue;
        }
        let mname = mnode
            .attrs
            .get("name")
            .cloned()
            .unwrap_or_else(|| format!("map_{}", defs.maps.len() + defs.constants.len()));
        let category = mnode
            .attrs
            .get("class")
            .cloned()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Other".to_string());
        let description = mnode.attrs.get("help").cloned().unwrap_or_default();

        let Some(data_el) = mnode.children.iter().find(|c| c.name == "data") else {
            warnings.push(format!("Skipped DQ250 map '{mname}': missing <data> child"));
            continue;
        };
        let Some(address) = parse_hex_addr(data_el.attrs.get("offset").map(String::as_str)) else {
            warnings.push(format!("Skipped DQ250 map '{mname}': missing hex offset"));
            continue;
        };
        let Some((dtype, endian)) = parse_storage_with_fallback(&data_el.attrs, None, default_endian)
        else {
            warnings.push(format!("Skipped DQ250 map '{mname}': missing/unknown storagetype"));
            continue;
        };
        let scaling = Scaling {
            equation: normalize_equation_x(
                data_el
                    .attrs
                    .get("func_2val")
                    .or_else(|| data_el.attrs.get("func_val"))
                    .map(String::as_str)
                    .unwrap_or("[x]"),
            ),
            unit: data_el.attrs.get("metric").cloned().unwrap_or_default(),
            decimals: digits_from_format(data_el.attrs.get("format").map(String::as_str)),
        };

        let parse_dq_axis = |tag: &str| -> (Option<AxisDef>, Option<usize>) {
            let Some(ax) = mnode.children.iter().find(|c| c.name == tag) else {
                return (None, None);
            };
            let count = parse_dec_size(ax.attrs.get("count").map(String::as_str))
                .unwrap_or(1)
                .min(MAX_DQ250_AXIS_POINTS);
            let ax_scaling = Scaling {
                equation: normalize_equation_x(
                    ax.attrs
                        .get("func_2val")
                        .or_else(|| ax.attrs.get("func_val"))
                        .map(String::as_str)
                        .unwrap_or("[x]"),
                ),
                unit: ax.attrs.get("metric").cloned().unwrap_or_default(),
                decimals: digits_from_format(ax.attrs.get("format").map(String::as_str)),
            };
            let (adtype, aend) =
                parse_storage_with_fallback(&ax.attrs, None, default_endian).unwrap_or((dtype, endian));
            if let Some(ax_addr) = parse_hex_addr(ax.attrs.get("offset").map(String::as_str)) {
                (
                    Some(AxisDef {
                        address: ax_addr,
                        length: count,
                        dtype: adtype,
                        endian: aend,
                        scaling: ax_scaling,
                        values: Vec::new(),
                        source: AxisSource::InternalPure,
                        provenance: AxisProvenance::RomBacked,
                        ..Default::default()
                    }),
                    Some(count),
                )
            } else if ax.attrs.contains_key("default") {
                let start = ax
                    .attrs
                    .get("default")
                    .and_then(|s| s.trim().parse::<f64>().ok())
                    .unwrap_or(1.0);
                let vals: Vec<f64> = (0..count).map(|k| start + k as f64).collect();
                (
                    Some(AxisDef {
                        address: 0,
                        length: count,
                        dtype: adtype,
                        endian: aend,
                        scaling: ax_scaling,
                        values: vals,
                        source: AxisSource::External,
                        provenance: AxisProvenance::Fixed,
                        ..Default::default()
                    }),
                    Some(count),
                )
            } else {
                (None, Some(count))
            }
        };

        let (y_axis, row_cnt) = parse_dq_axis("rows");
        let (x_axis, col_cnt) = parse_dq_axis("cols");
        let rows = row_cnt.unwrap_or(1);
        let cols = col_cnt.unwrap_or(1);

        if rows == 1 && cols == 1 && x_axis.is_none() && y_axis.is_none() {
            defs.constants.push(ConstantDef {
                id: format!("dq-const-{address:x}"),
                name: mname,
                category,
                address,
                dtype,
                endian,
                scaling,
                description,
                ..Default::default()
            });
        } else {
            defs.maps.push(MapDef {
                id: format!("dq-map-{address:x}"),
                name: mname,
                category,
                address,
                rows,
                cols,
                dtype,
                endian,
                column_major: false,
                major_stride_bits: 0,
                minor_stride_bits: 0,
                scaling,
                x_axis,
                y_axis,
                description,
                ..Default::default()
            });
        }
    }

    Ok(EcuXmlImportResult {
        rom_id: "DQ250_XML".to_string(),
        definitions: defs,
        warnings,
    })
}

/// Parses a `<roms>/<rom>` XML string into unified [`Definitions`], selecting
/// the best matching `<rom>` for the given optional ROM image and resolving
/// case-insensitive `<rom base="...">` inheritance chains from root to leaf.
pub fn parse_ecu_xml_for_rom(xml: &str, rom: Option<&[u8]>) -> Result<EcuXmlImportResult, String> {
    parse_ecu_xml_with_resolver(xml, rom, |_| None)
}

fn read_bounded_ecu_xml(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let file = std::fs::File::open(path)
        .map_err(|e| format!("Failed to read ECU XML '{}': {e}", path.display()))?;
    let meta = file
        .metadata()
        .map_err(|e| format!("Failed to inspect ECU XML '{}': {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("ECU XML path '{}' is not a regular file", path.display()));
    }
    if meta.len() > MAX_ECU_XML_FILE_BYTES {
        return Err(format!(
            "ECU XML '{}' exceeds {} MiB limit",
            path.display(),
            MAX_ECU_XML_FILE_BYTES / (1024 * 1024)
        ));
    }
    let mut buf = Vec::with_capacity(usize::try_from(meta.len().min(1024 * 1024)).unwrap_or(0));
    file.take(MAX_ECU_XML_FILE_BYTES.saturating_add(1))
        .read_to_end(&mut buf)
        .map_err(|e| format!("Failed reading ECU XML '{}': {e}", path.display()))?;
    if (buf.len() as u64) > MAX_ECU_XML_FILE_BYTES {
        return Err(format!(
            "ECU XML '{}' exceeds {} MiB limit",
            path.display(),
            MAX_ECU_XML_FILE_BYTES / (1024 * 1024)
        ));
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// Parses an ECU XML file from disk, resolving `<include>BASE</include>` sibling XML
/// definitions safely within the same directory.
pub fn parse_ecu_xml_from_path(path: &Path, rom: Option<&[u8]>) -> Result<EcuXmlImportResult, String> {
    let xml = read_bounded_ecu_xml(path)?;
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let canon_dir = std::fs::canonicalize(dir).ok();

    parse_ecu_xml_with_resolver(&xml, rom, |inc_name| {
        let clean = inc_name.trim();
        if clean.is_empty()
            || clean.contains('/')
            || clean.contains('\\')
            || clean.contains("..")
            || clean.contains(':')
            || clean.contains('\0')
        {
            return None;
        }
        let lower = clean.to_ascii_lowercase();
        let candidates = [
            dir.join(format!("{clean}.xml")),
            dir.join(format!("{clean}_EcuFlash.xml")),
            dir.join(format!("{clean}_ECUFlash.xml")),
        ];
        for cand in candidates {
            if let (Some(ref root), Ok(resolved)) = (&canon_dir, std::fs::canonicalize(&cand)) {
                if !resolved.starts_with(root) {
                    continue;
                }
                if let Ok(raw) = read_bounded_ecu_xml(&resolved) {
                    return Some(raw);
                }
            }
        }
        if let (Some(ref root), Ok(entries)) = (&canon_dir, std::fs::read_dir(dir)) {
            let needle = format!("<xmlid>{lower}</xmlid>");
            for entry in entries.flatten().take(MAX_ECU_XML_SCAN_FILES) {
                let p = entry.path();
                if p.extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("xml"))
                {
                    if let Ok(resolved) = std::fs::canonicalize(&p) {
                        if !resolved.starts_with(root) {
                            continue;
                        }
                        if let Ok(s) = read_bounded_ecu_xml(&resolved) {
                            if s.to_ascii_lowercase().contains(&needle) {
                                return Some(s);
                            }
                        }
                    }
                }
            }
        }
        None
    })
}

/// Parses an ECU XML string with an optional callback resolving `<rom base="...">` or
/// `<include>BASE</include>` base XML documents cleanly and without cycles.
pub fn parse_ecu_xml_with_resolver<F>(
    xml: &str,
    rom: Option<&[u8]>,
    mut resolver: F,
) -> Result<EcuXmlImportResult, String>
where
    F: FnMut(&str) -> Option<String>,
{
    let roots = parse_xml_tree(xml)?;
    let mut rom_nodes = Vec::new();
    for r in &roots {
        collect_roms(r, &mut rom_nodes);
    }
    if rom_nodes.is_empty() {
        return parse_dq250_ecu_struct_xml(&roots);
    }

    let mut by_id: HashMap<String, XmlNode> = HashMap::new();
    let index_roms = |nodes: &[XmlNode], map: &mut HashMap<String, XmlNode>| {
        for r in nodes {
            let id = rom_id_of(r);
            if !id.is_empty() {
                map.entry(id.to_ascii_lowercase()).or_insert_with(|| r.clone());
            }
        }
    };
    index_roms(&rom_nodes, &mut by_id);

    let (target, selection_warning) = select_target_rom(&rom_nodes, rom);
    let rom_id = {
        let id = rom_id_of(&target);
        if id.is_empty() { "ROM".to_string() } else { id }
    };

    // Walk <rom base="..."> and <include> inheritance chains (cycle-guarded, depth <= 8).
    let mut chain_rev = Vec::new();
    let mut visited: HashSet<String> = HashSet::new();
    let mut unresolved_includes = Vec::new();
    let mut stack = vec![target];
    while let Some(cur) = stack.pop() {
        let cid = rom_id_of(&cur).to_ascii_lowercase();
        if !cid.is_empty() && !visited.insert(cid) {
            continue;
        }
        let mut parent_ids = Vec::new();
        if let Some(base_id) = cur.attrs.get("base") {
            let k = base_id.trim();
            if !k.is_empty() {
                parent_ids.push(k.to_string());
            }
        }
        for ch in &cur.children {
            if ch.name == "include" {
                let k = ch.text.trim();
                if !k.is_empty() {
                    parent_ids.push(k.to_string());
                }
            }
        }
        chain_rev.push(cur);
        for pid in parent_ids {
            let key = pid.to_ascii_lowercase();
            if visited.contains(&key) {
                continue;
            }
            if !by_id.contains_key(&key) {
                if let Some(base_xml) = resolver(&pid) {
                    if let Ok(base_roots) = parse_xml_tree(&base_xml) {
                        let mut base_roms = Vec::new();
                        for br in &base_roots {
                            collect_roms(br, &mut base_roms);
                        }
                        index_roms(&base_roms, &mut by_id);
                    }
                }
            }
            if let Some(parent) = by_id.get(&key).cloned() {
                stack.push(parent);
            } else if !unresolved_includes.contains(&pid) {
                unresolved_includes.push(pid);
            }
        }
        if chain_rev.len() >= 16 {
            break;
        }
    }
    chain_rev.reverse(); // root -> leaf
    let chain = chain_rev;

    let mut tables_by_name: BTreeMap<String, XmlNode> = BTreeMap::new();
    let mut scalings_by_name: HashMap<String, XmlNode> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for rom in &chain {
        for ch in &rom.children {
            if ch.name == "scaling" {
                if let Some(sname) = ch.attrs.get("name").filter(|s| !s.trim().is_empty()) {
                    scalings_by_name.insert(sname.clone(), ch.clone());
                    scalings_by_name.insert(sname.to_ascii_lowercase(), ch.clone());
                }
                continue;
            }
            if ch.name != "table" {
                continue;
            }
            let tname = ch
                .attrs
                .get("name")
                .cloned()
                .unwrap_or_else(|| format!("table_{}", order.len()));
            if let Some(prev) = tables_by_name.get(&tname).cloned() {
                tables_by_name.insert(tname, merge_table_nodes(&prev, ch));
            } else {
                order.push(tname.clone());
                tables_by_name.insert(tname, ch.clone());
            }
        }
    }

    let mut defs = Definitions::default();
    let mut warnings = Vec::new();
    if let Some(w) = selection_warning {
        warnings.push(w);
    }
    for inc in unresolved_includes {
        warnings.push(format!(
            "Unresolved <include>/<rom base> reference '{inc}'; sibling base XML may be required"
        ));
    }

    for tname in order {
        let el = &tables_by_name[&tname];
        let Some(address) = parse_hex_addr(table_addr_attr(el)) else {
            continue;
        };
        let axis_children_count = el.children.iter().filter(|c| c.name == "table").count();
        let kind = el.attrs.get("type").map(String::as_str).unwrap_or_else(|| {
            if axis_children_count >= 2 {
                "3D"
            } else if axis_children_count == 1 {
                "2D"
            } else {
                "1D"
            }
        });
        let category = el
            .attrs
            .get("category")
            .cloned()
            .unwrap_or_else(|| "Other".to_string());
        if kind.eq_ignore_ascii_case("Switch") {
            let mut mask = 0xFFu32;
            if let Some(st) = el.children.iter().find(|c| c.name == "state") {
                if let Some(tok) = st
                    .attrs
                    .get("data")
                    .and_then(|s| s.split_whitespace().next())
                {
                    if let Ok(v) = u32::from_str_radix(tok.trim_start_matches("0x"), 16) {
                        mask = v;
                    }
                }
            }
            defs.flags.push(FlagDef {
                id: format!("rr-flag-{address:x}"),
                name: tname,
                category,
                address,
                dtype: DType::U8,
                mask,
                ..Default::default()
            });
            continue;
        }
        let named_sc_ref = el
            .attrs
            .get("scaling")
            .and_then(|s| scalings_by_name.get(s).or_else(|| scalings_by_name.get(&s.to_ascii_lowercase())));
        let (scaling, inline_sc) = extract_scaling_from(el, &scalings_by_name);
        let sc_fallback = inline_sc.or(named_sc_ref);
        let elements_attr = parse_dec_size(el.attrs.get("elements").map(String::as_str));
        let (dtype, endian) = match parse_storage_with_fallback(&el.attrs, sc_fallback, Endian::Big) {
            Some(pair) => pair,
            None if elements_attr.is_some() || axis_children_count > 0 => {
                warnings.push(format!(
                    "Defaulted missing storagetype to uint16 big-endian for '{tname}'"
                ));
                (DType::U16, Endian::Big)
            }
            None => {
                warnings.push(format!("Skipped table '{tname}': missing/unknown storagetype"));
                continue;
            }
        };
        let sizex = parse_dec_size(el.attrs.get("sizex").map(String::as_str));
        let sizey = parse_dec_size(el.attrs.get("sizey").map(String::as_str));

        let mut x_axis = None;
        let mut y_axis = None;
        let mut x_elements_child = None;
        let mut y_elements_child = None;
        let mut fallback_axis_idx = 0usize;
        for ax in &el.children {
            if ax.name != "table" {
                continue;
            }
            let ax_type = ax.attrs.get("type").map(String::as_str).unwrap_or("");
            let is_x = ax_type.eq_ignore_ascii_case("X Axis")
                || ax_type.eq_ignore_ascii_case("Static X Axis");
            let is_y = ax_type.eq_ignore_ascii_case("Y Axis")
                || ax_type.eq_ignore_ascii_case("Static Y Axis");
            let (eff_x, eff_y) = if !is_x && !is_y && ax_type.is_empty() && table_addr_attr(ax).is_some() {
                fallback_axis_idx += 1;
                if fallback_axis_idx == 1 && !kind.eq_ignore_ascii_case("2D") {
                    (true, false)
                } else {
                    (false, true)
                }
            } else {
                (is_x, is_y)
            };
            if !eff_x && !eff_y {
                continue;
            }
            let ax_el_cnt = parse_dec_size(ax.attrs.get("elements").map(String::as_str))
                .or_else(|| parse_dec_size(ax.attrs.get("sizex").map(String::as_str)))
                .or_else(|| parse_dec_size(ax.attrs.get("sizey").map(String::as_str)));
            if eff_x {
                x_elements_child = x_elements_child.or(ax_el_cnt);
            } else {
                y_elements_child = y_elements_child.or(ax_el_cnt);
            }
            let ax_len = if eff_x {
                sizex.or(ax_el_cnt).unwrap_or(1)
            } else {
                sizey.or(ax_el_cnt).unwrap_or(1)
            };
            let ax_named_sc = ax
                .attrs
                .get("scaling")
                .and_then(|s| scalings_by_name.get(s).or_else(|| scalings_by_name.get(&s.to_ascii_lowercase())));
            let (ax_scaling, ax_inline_sc) = extract_scaling_from(ax, &scalings_by_name);
            let axis_def = if ax_type.starts_with("Static") {
                let vals: Vec<f64> = ax
                    .children
                    .iter()
                    .filter(|c| c.name == "data")
                    .filter_map(|c| c.text.trim().parse::<f64>().ok())
                    .collect();
                let provenance = if vals.is_empty() {
                    AxisProvenance::Missing
                } else {
                    AxisProvenance::Fixed
                };
                AxisDef {
                    address: 0,
                    length: if vals.is_empty() { ax_len } else { vals.len() },
                    dtype,
                    endian,
                    scaling: ax_scaling,
                    values: vals,
                    source: AxisSource::External,
                    provenance,
                    ..Default::default()
                }
            } else if let Some(ax_addr) = parse_hex_addr(table_addr_attr(ax)) {
                let (adtype, aend) =
                    parse_storage_with_fallback(&ax.attrs, ax_inline_sc.or(ax_named_sc), endian)
                        .unwrap_or((dtype, endian));
                AxisDef {
                    address: ax_addr,
                    length: ax_len,
                    dtype: adtype,
                    endian: aend,
                    scaling: ax_scaling,
                    values: Vec::new(),
                    source: if ax_addr > 0 {
                        AxisSource::InternalPure
                    } else {
                        AxisSource::External
                    },
                    provenance: if ax_addr > 0 {
                        AxisProvenance::RomBacked
                    } else {
                        AxisProvenance::Missing
                    },
                    ..Default::default()
                }
            } else {
                continue;
            };
            if eff_x {
                x_axis = Some(axis_def);
            } else {
                y_axis = Some(axis_def);
            }
        }

        let (rows, cols) = match kind {
            "3D" => (
                sizey.or(y_elements_child).unwrap_or(1),
                sizex.or(x_elements_child).unwrap_or(1),
            ),
            "2D" => (
                sizey.or(elements_attr).or(y_elements_child).unwrap_or(1),
                sizex.or(x_elements_child).unwrap_or(1),
            ),
            "1D" => (sizey.or(elements_attr).unwrap_or(1), sizex.unwrap_or(1)),
            _ => (
                sizey.or(elements_attr).or(y_elements_child).unwrap_or(1),
                sizex.or(x_elements_child).unwrap_or(1),
            ),
        };

        if rows == 1 && cols == 1 {
            defs.constants.push(ConstantDef {
                id: format!("rr-const-{address:x}"),
                name: tname,
                category,
                address,
                dtype,
                endian,
                scaling,
                ..Default::default()
            });
            continue;
        }

        defs.maps.push(MapDef {
            id: format!("rr-map-{address:x}"),
            name: tname,
            category,
            address,
            rows,
            cols,
            dtype,
            endian,
            column_major: false,
            major_stride_bits: 0,
            minor_stride_bits: 0,
            scaling,
            x_axis,
            y_axis,
            ..Default::default()
        });
    }

    Ok(EcuXmlImportResult {
        rom_id,
        definitions: defs,
        warnings,
    })
}

/// Parses a `<roms>/<rom>` XML string into unified [`Definitions`].
///
/// Automatically resolves case-insensitive `<rom base="...">` inheritance chains from root to leaf.
pub fn parse_ecu_xml(xml: &str) -> Result<EcuXmlImportResult, String> {
    parse_ecu_xml_for_rom(xml, None)
}

fn dtype_to_ecu_xml(d: DType) -> &'static str {
    match d {
        DType::U8 => "uint8",
        DType::I8 => "int8",
        DType::U16 => "uint16",
        DType::I16 => "int16",
        DType::U32 => "uint32",
        DType::I32 => "int32",
        DType::F32 => "float",
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Exports [`Definitions`] to a standalone self-contained ECU XML document.
pub fn export_ecu_xml(defs: &Definitions, rom_id: &str) -> String {
    let mut out = String::new();
    out.push_str("<roms>\n  <rom>\n    <romid>\n");
    out.push_str(&format!("      <xmlid>{}</xmlid>\n", xml_escape(rom_id)));
    out.push_str("    </romid>\n");

    for c in &defs.constants {
        let end = if c.endian == Endian::Little { "little" } else { "big" };
        out.push_str(&format!(
            "    <table name=\"{}\" category=\"{}\" type=\"1D\" storageaddress=\"0x{:X}\" storagetype=\"{}\" endian=\"{}\">\n",
            xml_escape(&c.name),
            xml_escape(&c.category),
            c.address,
            dtype_to_ecu_xml(c.dtype),
            end,
        ));
        out.push_str(&format!(
            "      <scaling units=\"{}\" expression=\"{}\" format=\"%.{}f\" />\n",
            xml_escape(&c.scaling.unit),
            xml_escape(&c.scaling.equation),
            c.scaling.decimals,
        ));
        out.push_str("    </table>\n");
    }

    for m in &defs.maps {
        let kind = if m.rows > 1 && m.cols > 1 { "3D" } else { "2D" };
        let end = if m.endian == Endian::Little { "little" } else { "big" };
        out.push_str(&format!(
            "    <table name=\"{}\" category=\"{}\" type=\"{kind}\" storageaddress=\"0x{:X}\" storagetype=\"{}\" endian=\"{}\" sizex=\"{}\" sizey=\"{}\">\n",
            xml_escape(&m.name),
            xml_escape(&m.category),
            m.address,
            dtype_to_ecu_xml(m.dtype),
            end,
            m.cols,
            m.rows,
        ));
        out.push_str(&format!(
            "      <scaling units=\"{}\" expression=\"{}\" format=\"%.{}f\" />\n",
            xml_escape(&m.scaling.unit),
            xml_escape(&m.scaling.equation),
            m.scaling.decimals,
        ));
        for (ax_opt, role) in [(&m.x_axis, "X Axis"), (&m.y_axis, "Y Axis")] {
            if let Some(ax) = ax_opt {
                if !ax.values.is_empty() {
                    out.push_str(&format!("      <table type=\"Static {role}\">\n"));
                    for v in &ax.values {
                        out.push_str(&format!("        <data>{v}</data>\n"));
                    }
                    out.push_str("      </table>\n");
                } else {
                    let aend = if ax.endian == Endian::Little { "little" } else { "big" };
                    out.push_str(&format!(
                        "      <table type=\"{role}\" storageaddress=\"0x{:X}\" storagetype=\"{}\" endian=\"{aend}\">\n",
                        ax.address,
                        dtype_to_ecu_xml(ax.dtype),
                    ));
                    out.push_str(&format!(
                        "        <scaling units=\"{}\" expression=\"{}\" format=\"%.{}f\" />\n",
                        xml_escape(&ax.scaling.unit),
                        xml_escape(&ax.scaling.equation),
                        ax.scaling.decimals,
                    ));
                    out.push_str("      </table>\n");
                }
            }
        }
        out.push_str("    </table>\n");
    }

    out.push_str("  </rom>\n</roms>\n");
    out
}
