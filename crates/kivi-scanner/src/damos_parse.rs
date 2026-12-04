//! DAMOS (`.dam`) parsing — the Bosch calibration description format.
//!
//! ## Format
//!
//! DAMOS is plain text produced by `ASAP2DAM`. Header directives start a line
//! with `/TAG,`; calibration objects are numbered entries that begin with an
//! index and a type tag:
//!
//! ```text
//! 225, /SRC, vpsspu_w, {Solldruckverhaeltnis}, $382342, 2, 93, 0, 3;
//! /UMP, {}, abak, {Aufteilungsfaktor Wandfilm}, $38487C, 513, 71, fak_ub_b1, 3, $FF, K;
//! ```
//!
//! `/UMP` is a map. After the `{description}` come:
//! `address, dimension_word, ???, conversion, ???, mask, class`.
//!
//! ## The dimension word
//!
//! Rows in the **high byte**, columns in the **low byte**:
//!
//! | Word | Hex | Rows | Cols |
//! |---:|---|---:|---:|
//! | 513 | `0x0201` | 2 | 1 |
//! | 529 | `0x0211` | 2 | 17 |
//! | 257 | `0x0101` | 1 | 1 |
//!
//! Verified against the real `06A906032HF-0006.dam`, which is 92% printable with
//! 4 889 calibration objects.
//!
//! ## Why DAMOS matters
//!
//! It is what Bosch and the OEM tool chain ship, and unlike most `.kp` packs it
//! is **plaintext**, so it can be read completely — addresses, dimensions,
//! conversions and limits.

use kivi_core::types::Endian;

/// How inline Type-2, Type-3, and Type-6 `/SPZ` tables encode their leading axis headers in ROM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DamosInlineHeaderStyle {
    /// ME7 / modern count-only headers (`[nx (x_eb B)]`, `[nx, ny]`, `[count]`).
    #[default]
    CountOnly,
    /// Motronic M3.8 / M5.2 headers (`[1B src_id, 1B count]`).
    SrcIdU8AndCountU8,
    /// Bosch EDC15 / MSA15 headers (`[2B src_id, 2B count]`).
    SrcIdU16AndCountU16,
}

/// One map or variable entry (`/UMP`).
#[derive(Debug, Clone, PartialEq)]
pub struct DamosMap {
    pub name: String,
    pub description: String,
    /// Absolute address, decoded from `$XXXXXX`.
    pub address: u32,
    pub rows: usize,
    pub cols: usize,
    /// Element byte width (`1`, `2`, or `4`) decoded from the `/UMP` type/dimension word or mask.
    pub elem_bytes: usize,
    /// Whether element values are signed (`dim_word & 0x10 != 0` or signed conversion hint).
    pub is_signed: bool,
    /// True when the `/UMP` word uses Bosch scalar encoding (`0x02xx`) rather than 2-D table dims.
    pub is_scalar_dim: bool,
    /// Name of the conversion function.
    pub conversion: String,
    /// Bit mask for flag-style entries.
    pub mask: u32,
}

/// One scalar characteristic (`/SPZ`).
#[derive(Debug, Clone, PartialEq)]
pub struct DamosCharacteristic {
    pub name: String,
    pub address: u32,
}

/// Linear/rational conversion rule extracted from `<idx>, /REG, ...` + `/REP, a, b, c, d, e, f;`.
#[derive(Debug, Clone, PartialEq)]
pub struct DamosConversion {
    pub index: u32,
    pub name: String,
    pub unit: String,
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
    pub decimals: u8,
}

impl DamosConversion {
    /// Solves `INT = (a*P + b) / (c*P + d) + e` for `P(X)` in engineering units (`X' = X - e`).
    pub fn to_equation(&self) -> String {
        let (a, b, c, d, e) = (self.a, self.b, self.c, self.d, self.e);
        let x_expr = if e.abs() < 1e-12 {
            "X".to_string()
        } else {
            format!("(X - ({e}))")
        };
        if c.abs() < 1e-15 {
            if a.abs() < 1e-15
                || (b.abs() < 1e-15 && (d - a).abs() < 1e-12 && e.abs() < 1e-12)
            {
                "X".to_string()
            } else if b.abs() < 1e-15 && (a - 1.0).abs() < 1e-12 {
                format!("{x_expr} * {d}")
            } else if b.abs() < 1e-15 {
                format!("({d} * {x_expr}) / ({a})")
            } else {
                format!("({d} * {x_expr} - ({b})) / ({a})")
            }
        } else {
            format!("(({d}) * {x_expr} - ({b})) / (({a}) - ({c}) * {x_expr})")
        }
    }
}

/// One flash/ROM `/SPZ` calibration object with `/SPW`/`/SPX`/`/SPY`/`/FKX`/`/FKY` metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct DamosSpzObject {
    pub index: u32,
    pub name: String,
    pub description: String,
    pub spz_kind: u8,
    pub address: u32,
    /// Optional descriptor/pointer address `$addr1` when distinct from `$addr2`.
    pub pointer_address: Option<u32>,
    /// True when `/SPW` declared a non-zero type/conversion width (`0` for real Type-6 SSTs).
    pub has_spw_nonzero: bool,
    pub elem_bytes: usize,
    pub is_signed: bool,
    pub rows: usize,
    pub cols: usize,
    pub x_axis_spz_ref: Option<u32>,
    pub y_axis_spz_ref: Option<u32>,
    pub z_conv_idx: Option<u32>,
    pub x_conv_idx: Option<u32>,
    pub y_conv_idx: Option<u32>,
    pub has_spx: bool,
    pub has_spy: bool,
    pub x_elem_bytes: usize,
    pub x_is_signed: bool,
    pub y_elem_bytes: usize,
    pub y_is_signed: bool,
}

impl DamosSpzObject {
    /// True for flash 2-D calibration maps (`/SPZ` Types 3, 5, and 8) with `rows > 1 && cols > 1`.
    pub fn is_2d_map(&self) -> bool {
        matches!(self.spz_kind, 3 | 5 | 8) && self.rows > 1 && self.cols > 1
    }

    /// True for flash 1-D curves (`/SPZ` Types 2, 4, 7, and 13) with `cols >= 4 && rows <= 1`.
    pub fn is_1d_curve(&self) -> bool {
        matches!(self.spz_kind, 2 | 4 | 7 | 13) && self.cols >= 4 && self.rows <= 1
    }
}

/// A parsed DAMOS document.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DamosDocument {
    /// ECU identification from `/EPR` or `/PNR`.
    pub ecu: Option<String>,
    /// ECU family from `/SGB`.
    pub family: Option<String>,
    /// Project name from `/PRO`.
    pub project: Option<String>,
    /// EPK string from `/EPK`.
    pub epk: Option<String>,
    /// Base address from `/EAD` (excluding `$FFFF` placeholder).
    pub base_address: Option<u32>,
    /// Verified target CPU/project byte order when evidenced by header directives or ECU family.
    pub byte_order: Option<Endian>,
    /// Inline table prefix layout determined from project/family evidence.
    pub inline_header_style: DamosInlineHeaderStyle,
    pub maps: Vec<DamosMap>,
    pub characteristics: Vec<DamosCharacteristic>,
    /// Multi-line `/SPZ` calibration objects (Types 1..13), including resolved flash maps & curves.
    pub spz_objects: Vec<DamosSpzObject>,
    pub conversions: Vec<DamosConversion>,
}

impl DamosDocument {
    /// Returns the verified byte order if known, else records uncertainty as `None`.
    pub fn verified_byte_order(&self) -> Option<Endian> {
        self.byte_order
    }
}

/// Why a DAMOS file could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DamosError {
    Empty,
    NoMaps,
}

impl std::fmt::Display for DamosError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DamosError::Empty => f.write_str("the DAMOS file is empty"),
            DamosError::NoMaps => f.write_str("the DAMOS file defines no maps or characteristics"),
        }
    }
}

impl std::error::Error for DamosError {}

/// Parse `$XXXXXX` or a decimal into `u32`.
fn parse_address(text: &str) -> Option<u32> {
    let t = text.trim().trim_end_matches(',');
    if let Some(hex) = t.strip_prefix('$') {
        u32::from_str_radix(hex, 16).ok()
    } else {
        t.parse::<u32>().ok()
    }
}

/// Extract the text inside `{…}` from `text` starting at `from`.
fn brace_text(text: &str, from: usize) -> Option<(&str, usize)> {
    let open = text[from..].find('{')? + from;
    let close = text[open..].find('}')? + open;
    Some((&text[open + 1..close], close + 1))
}

/// Split a `/UMP` line into its comma-separated fields, respecting `{}` groups.
fn split_fields(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth = 0usize;
    for ch in line.chars() {
        match ch {
            '{' => {
                depth += 1;
                cur.push(ch);
            }
            '}' => {
                depth = depth.saturating_sub(1);
                cur.push(ch);
            }
            ',' if depth == 0 => {
                out.push(std::mem::take(&mut cur));
            }
            ';' if depth == 0 => break,
            c => cur.push(c),
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out
}

/// Extract text inside `{…}` or `[…]`, or fall back to the first comma-delimited field.
fn extract_directive_value(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if let Some((v, _)) = brace_text(trimmed, 0) {
        let vt = v.trim();
        if !vt.is_empty() {
            return Some(vt.to_string());
        }
        return None;
    }
    if let Some(open) = trimmed.find('[') {
        if let Some(close) = trimmed[open..].find(']') {
            let inner = trimmed[open + 1..open + close].trim();
            if !inner.is_empty() {
                return Some(inner.to_string());
            }
            return None;
        }
    }
    let first = split_fields(trimmed).into_iter().next()?;
    let ft = first.trim().trim_matches(|c| c == '{' || c == '}');
    if ft.is_empty() {
        None
    } else {
        Some(ft.to_string())
    }
}

/// Returns `(selected_data_address, optional_distinct_pointer_address)`.
///
/// When DAMOS provides `$addr1, $addr2` and `$addr2 != 0`, `$addr2` is the target ROM map data
/// address while `$addr1` is the descriptor/pointer cell address.
fn select_spz_addresses(fields: &[String]) -> Option<(u32, Option<u32>)> {
    let mut addrs = fields.iter().filter_map(|f| {
        let t = f.trim().trim_end_matches(';');
        t.starts_with('$').then(|| parse_address(t)).flatten()
    });
    let first = addrs.next()?;
    let second = addrs.next();
    match second {
        Some(a2) if a2 != 0 && a2 != first => Some((a2, Some(first))),
        Some(a2) if a2 != 0 => Some((a2, None)),
        _ => Some((first, None)),
    }
}

/// Checks if a line starts a new numbered DAMOS block (`<digits>, ...`), ignoring continuation
/// numeric literals such as `1.599951` inside wrapped `/REG` headers.
fn starts_numbered_entry(line: &str) -> bool {
    let Some(comma) = line.find(',') else {
        return false;
    };
    let head = line[..comma].trim();
    !head.is_empty() && head.chars().all(|c| c.is_ascii_digit())
}

/// Determines target CPU byte order and inline table header layout strictly from verified
/// header identifiers without guessing a universal encoding when evidence is absent.
fn infer_project_evidence(doc: &mut DamosDocument, line: &str) {
    let upper = line.to_ascii_uppercase();
    if upper.contains("BYTE_ORDER") {
        if upper.contains("MSB_FIRST") || upper.contains("BIG_ENDIAN") {
            doc.byte_order = Some(Endian::Big);
        } else if upper.contains("MSB_LAST") || upper.contains("LITTLE_ENDIAN") {
            doc.byte_order = Some(Endian::Little);
        }
    }
    if doc.inline_header_style == DamosInlineHeaderStyle::CountOnly {
        for t in [doc.project.as_deref(), doc.family.as_deref(), doc.epk.as_deref(), doc.ecu.as_deref()]
            .into_iter()
            .flatten()
        {
            let tu = t.to_ascii_uppercase();
            if tu.contains("EDC15") || tu.contains("MSA15") {
                doc.inline_header_style = DamosInlineHeaderStyle::SrcIdU16AndCountU16;
                if doc.byte_order.is_none() {
                    doc.byte_order = Some(Endian::Little);
                }
                break;
            }
            if tu.contains("M5.2") || tu.contains("M3.8") {
                doc.inline_header_style = DamosInlineHeaderStyle::SrcIdU8AndCountU8;
                if doc.byte_order.is_none() {
                    doc.byte_order = Some(Endian::Little);
                }
                break;
            }
        }
    }
    if doc.byte_order.is_none() {
        for t in [doc.family.as_deref(), doc.project.as_deref(), doc.epk.as_deref(), doc.ecu.as_deref()]
            .into_iter()
            .flatten()
        {
            let tu = t.to_ascii_uppercase();
            if tu.contains("ME7")
                || tu.contains("EDC15")
                || tu.contains("MSA15")
                || tu.contains("M5.2")
                || tu.contains("M3.8")
            {
                doc.byte_order = Some(Endian::Little);
                break;
            }
            if tu.contains("EDC16")
                || tu.contains("MED9")
                || tu.contains("ME9")
                || tu.contains("MPC5")
                || tu.contains("M68K")
            {
                doc.byte_order = Some(Endian::Big);
                break;
            }
        }
    }
}

fn parse_spz_header(line: &str) -> Option<DamosSpzObject> {
    let pos = line.find("/SPZ,")?;
    let index = line[..pos]
        .trim()
        .trim_end_matches(',')
        .trim()
        .parse::<u32>()
        .ok()
        .unwrap_or(0);
    let fields = split_fields(&line[pos + 5..]);
    if fields.len() < 3 {
        return None;
    }
    let name = fields[0].trim().to_string();
    if name.is_empty() {
        return None;
    }
    let description = fields[1]
        .trim()
        .trim_matches(|c| c == '{' || c == '}')
        .to_string();
    let spz_kind = fields[2].trim().parse::<u8>().ok()?;
    let (address, pointer_address) = if fields.len() > 3 {
        select_spz_addresses(&fields[3..]).unwrap_or((0, None))
    } else {
        (0, None)
    };
    Some(DamosSpzObject {
        index,
        name,
        description,
        spz_kind,
        address,
        pointer_address,
        has_spw_nonzero: false,
        elem_bytes: 1,
        is_signed: false,
        rows: 0,
        cols: 0,
        x_axis_spz_ref: None,
        y_axis_spz_ref: None,
        z_conv_idx: None,
        x_conv_idx: None,
        y_conv_idx: None,
        has_spx: false,
        has_spy: false,
        x_elem_bytes: 1,
        x_is_signed: false,
        y_elem_bytes: 1,
        y_is_signed: false,
    })
}

fn apply_spz_subtag(obj: &mut DamosSpzObject, line: &str) {
    if !line.starts_with('/') && obj.address == 0 && line.contains('$') {
        let f = split_fields(line);
        if let Some((addr, ptr)) = select_spz_addresses(&f) {
            obj.address = addr;
            obj.pointer_address = ptr;
        }
        return;
    }
    if let Some(rest) = line.strip_prefix("/SPW,") {
        let f = split_fields(rest);
        if let Some(conv) = f.first().and_then(|s| s.trim().parse::<u32>().ok()) {
            if conv > 0 {
                obj.z_conv_idx = Some(conv);
            }
        }
        if f.len() >= 2 {
            if let Ok(sb) = f[1].trim().parse::<i32>() {
                obj.has_spw_nonzero = sb != 0;
                obj.is_signed = sb < 0;
                let abs_b = sb.unsigned_abs() as usize;
                obj.elem_bytes = if matches!(abs_b, 1 | 2 | 4) { abs_b } else { 1 };
            }
        }
    } else if let Some(rest) = line.strip_prefix("/SPX,") {
        let f = split_fields(rest);
        if let Some(conv) = f.first().and_then(|s| s.trim().parse::<u32>().ok()) {
            if conv > 0 {
                obj.x_conv_idx = Some(conv);
            }
        }
        if let Some(sb) = f.get(1).and_then(|s| s.trim().parse::<i32>().ok()) {
            if sb != 0 {
                obj.has_spx = true;
                obj.x_is_signed = sb < 0;
                let abs_b = sb.unsigned_abs() as usize;
                obj.x_elem_bytes = if matches!(abs_b, 1 | 2 | 4) { abs_b } else { 1 };
            }
        }
        if f.len() >= 5 {
            if let Ok(r) = f[4].trim().parse::<u32>() {
                if r > 0 {
                    obj.x_axis_spz_ref = Some(r);
                }
            }
        }
    } else if let Some(rest) = line.strip_prefix("/SPY,") {
        let f = split_fields(rest);
        if let Some(conv) = f.first().and_then(|s| s.trim().parse::<u32>().ok()) {
            if conv > 0 {
                obj.y_conv_idx = Some(conv);
            }
        }
        if let Some(sb) = f.get(1).and_then(|s| s.trim().parse::<i32>().ok()) {
            if sb != 0 {
                obj.has_spy = true;
                obj.y_is_signed = sb < 0;
                let abs_b = sb.unsigned_abs() as usize;
                obj.y_elem_bytes = if matches!(abs_b, 1 | 2 | 4) { abs_b } else { 1 };
            }
        }
        if f.len() >= 5 {
            if let Ok(r) = f[4].trim().parse::<u32>() {
                if r > 0 {
                    obj.y_axis_spz_ref = Some(r);
                }
            }
        }
    } else if let Some(rest) = line.strip_prefix("/FKX,") {
        let f = split_fields(rest);
        if let Some(c) = f.first().and_then(|s| s.trim().parse::<usize>().ok()) {
            obj.cols = c;
        }
    } else if let Some(rest) = line.strip_prefix("/FKY,") {
        let f = split_fields(rest);
        if let Some(r) = f.first().and_then(|s| s.trim().parse::<usize>().ok()) {
            obj.rows = r;
        }
    }
}

fn parse_reg_header(line: &str) -> Option<DamosConversion> {
    let pos = line.find("/REG,")?;
    let index = line[..pos]
        .trim()
        .trim_end_matches(',')
        .trim()
        .parse::<u32>()
        .ok()?;
    let fields = split_fields(&line[pos + 5..]);
    let name = fields.first()?.trim().to_string();
    if name.is_empty() {
        return None;
    }
    let unit = fields
        .get(4)
        .map(|s| s.trim().trim_matches(|c| c == '{' || c == '}').trim().to_string())
        .unwrap_or_default();
    let decimals = fields
        .get(5)
        .and_then(|s| s.trim().parse::<u8>().ok())
        .unwrap_or(2)
        .min(6);
    Some(DamosConversion {
        index,
        name,
        unit,
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
        decimals,
    })
}

fn apply_rep_line(conv: &mut DamosConversion, rest: &str) {
    let fields = split_fields(rest);
    if fields.len() >= 4 {
        let a = fields[0].trim().parse::<f64>().unwrap_or(1.0);
        let b = fields[1].trim().parse::<f64>().unwrap_or(0.0);
        let c = fields[2].trim().parse::<f64>().unwrap_or(0.0);
        let d = fields[3].trim().parse::<f64>().unwrap_or(1.0);
        let e = fields
            .get(4)
            .and_then(|s| s.trim().parse::<f64>().ok())
            .unwrap_or(0.0);
        let f = fields
            .get(5)
            .and_then(|s| s.trim().parse::<f64>().ok())
            .unwrap_or(0.0);
        if a.is_finite() && b.is_finite() && c.is_finite() && d.is_finite() {
            conv.a = a;
            conv.b = b;
            conv.c = c;
            conv.d = d;
            if e.is_finite() {
                conv.e = e;
            }
            if f.is_finite() {
                conv.f = f;
            }
        }
    }
}

/// Parse a DAMOS document (`/UMP`, multi-line `/SPZ` flash records, and `/REG`+`/REP` conversions).
pub fn parse_damos(src: &str) -> Result<DamosDocument, DamosError> {
    if src.trim().is_empty() {
        return Err(DamosError::Empty);
    }
    let mut doc = DamosDocument::default();
    let mut current_spz: Option<DamosSpzObject> = None;
    let mut current_reg: Option<DamosConversion> = None;

    let flush_spz = |doc: &mut DamosDocument, obj: DamosSpzObject| {
        if obj.address != 0 {
            doc.characteristics.push(DamosCharacteristic {
                name: obj.name.clone(),
                address: obj.address,
            });
        }
        doc.spz_objects.push(obj);
    };

    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }

        // Only a true numbered object record (`<digits>, ...`) closes a prior open block; wrapped
        // float limits (`1.599951`) inside `/REG` blocks must continue feeding `current_reg`.
        if starts_numbered_entry(line) && !line.contains("/SPZ,") && !line.contains("/REG,") {
            if let Some(obj) = current_spz.take() {
                flush_spz(&mut doc, obj);
            }
            if let Some(reg) = current_reg.take() {
                doc.conversions.push(reg);
            }
        }

        // Header directives & explicit project/encoding metadata.
        infer_project_evidence(&mut doc, line);
        if let Some(rest) = line.strip_prefix("/EPR,") {
            if let Some(v) = extract_directive_value(rest) {
                if doc.ecu.is_none() {
                    doc.ecu = Some(v);
                }
            }
            infer_project_evidence(&mut doc, line);
            continue;
        }
        if let Some(rest) = line.strip_prefix("/PNR,") {
            if let Some(v) = extract_directive_value(rest) {
                if doc.ecu.is_none() {
                    doc.ecu = Some(v);
                }
            }
            infer_project_evidence(&mut doc, line);
            continue;
        }
        if let Some(rest) = line.strip_prefix("/SGB,") {
            if let Some(v) = extract_directive_value(rest) {
                doc.family = Some(v);
            } else if doc.family.is_none() {
                doc.family = Some(String::new());
            }
            infer_project_evidence(&mut doc, line);
            continue;
        }
        if let Some(rest) = line.strip_prefix("/PRO,") {
            if let Some(v) = extract_directive_value(rest) {
                doc.project = Some(v);
            }
            infer_project_evidence(&mut doc, line);
            continue;
        }
        if let Some(rest) = line.strip_prefix("/EPK,") {
            if let Some(v) = extract_directive_value(rest) {
                doc.epk = Some(v);
            }
            infer_project_evidence(&mut doc, line);
            continue;
        }
        if let Some(rest) = line.strip_prefix("/EAD,") {
            if let Some(addr) = parse_address(rest).filter(|&a| a != 0xFFFF) {
                doc.base_address = Some(addr);
            }
            continue;
        }

        // /UMP map/variable entry.
        if let Some(rest) = line.strip_prefix("/UMP,") {
            if let Some(obj) = current_spz.take() {
                flush_spz(&mut doc, obj);
            }
            if let Some(reg) = current_reg.take() {
                doc.conversions.push(reg);
            }
            if let Some(m) = parse_ump(rest) {
                doc.maps.push(m);
            }
            continue;
        }

        // /REG conversion entry.
        if line.contains("/REG,") {
            if let Some(obj) = current_spz.take() {
                flush_spz(&mut doc, obj);
            }
            if let Some(prev) = current_reg.take() {
                doc.conversions.push(prev);
            }
            if let Some(reg) = parse_reg_header(line) {
                if line.ends_with(';') {
                    doc.conversions.push(reg);
                } else {
                    current_reg = Some(reg);
                }
            }
            continue;
        }

        if let Some(rest) = line.strip_prefix("/REP,") {
            if let Some(mut reg) = current_reg.take() {
                apply_rep_line(&mut reg, rest);
                doc.conversions.push(reg);
            }
            continue;
        }

        // Multi-line /SPZ block start: 1-line or 2-line header with `$addr1, $addr2`.
        if line.contains("/SPZ,") {
            if let Some(obj) = current_spz.take() {
                flush_spz(&mut doc, obj);
            }
            if let Some(reg) = current_reg.take() {
                doc.conversions.push(reg);
            }
            if let Some(spz) = parse_spz_header(line) {
                if line.ends_with(';') {
                    flush_spz(&mut doc, spz);
                } else {
                    current_spz = Some(spz);
                }
            }
            continue;
        }

        // Sub-tag / continuation address lines inside an open /SPZ block.
        if let Some(mut obj) = current_spz.take() {
            apply_spz_subtag(&mut obj, line);
            if line.ends_with(';') {
                flush_spz(&mut doc, obj);
            } else {
                current_spz = Some(obj);
            }
        }
    }

    if let Some(obj) = current_spz.take() {
        flush_spz(&mut doc, obj);
    }
    if let Some(reg) = current_reg.take() {
        doc.conversions.push(reg);
    }

    // Resolve Type 7 GroupCurve & Type 8 GroupMap dimensions from Type 6 SST axes.
    let type6_cols: std::collections::HashMap<u32, usize> = doc
        .spz_objects
        .iter()
        .filter(|o| o.spz_kind == 6 && o.cols > 0)
        .map(|o| (o.index, o.cols))
        .collect();
    for obj in &mut doc.spz_objects {
        if obj.spz_kind == 7 && obj.cols == 0 {
            if let Some(xr) = obj.x_axis_spz_ref {
                if let Some(&c) = type6_cols.get(&xr) {
                    obj.cols = c;
                }
            }
        } else if obj.spz_kind == 8 {
            if obj.cols == 0 {
                if let Some(xr) = obj.x_axis_spz_ref {
                    if let Some(&c) = type6_cols.get(&xr) {
                        obj.cols = c;
                    }
                }
            }
            if obj.rows == 0 {
                if let Some(yr) = obj.y_axis_spz_ref {
                    if let Some(&r) = type6_cols.get(&yr) {
                        obj.rows = r;
                    }
                }
            }
        }
    }

    if doc.maps.is_empty() && doc.characteristics.is_empty() && doc.spz_objects.is_empty() {
        return Err(DamosError::NoMaps);
    }
    Ok(doc)
}

fn align_even(addr: usize, eb: usize) -> usize {
    if eb >= 2 && !addr.is_multiple_of(2) {
        addr + 1
    } else {
        addr
    }
}

fn to_damos_dtype(bytes: usize, signed: bool) -> kivi_core::types::DType {
    use kivi_core::types::DType;
    match (bytes, signed) {
        (2, true) => DType::I16,
        (2, false) => DType::U16,
        (4, true) => DType::I32,
        (4, false) => DType::U32,
        (1, true) => DType::I8,
        _ => DType::U8,
    }
}

fn infer_ump_encoding(dims: u32, mask: u32, conversion: &str) -> Option<(usize, usize, usize, bool, bool)> {
    if dims == 1 {
        return Some((1, 1, 1, false, true));
    }
    let rows = ((dims >> 8) & 0xFF) as usize;
    let cols = (dims & 0xFF) as usize;
    if rows == 0 || cols == 0 {
        return None;
    }
    let low_eb = dims & 0x0F;
    if (dims & 0xFF00) == 0x0200 && matches!(low_eb, 1 | 2 | 4) && (dims & 0xF0) <= 0x10 {
        return Some((rows, cols, low_eb as usize, (dims & 0x10) != 0, true));
    }
    let eb = if mask > 0xFFFF {
        4
    } else if mask > 0xFF {
        2
    } else {
        1
    };
    let lower = conversion.to_ascii_lowercase();
    let signed = lower.contains("_sb_") || lower.contains("_sw_") || lower.contains("_sl_");
    Some((rows, cols, eb, signed, false))
}

impl DamosDocument {
    /// Looks up a `/REG` conversion rule by numeric index.
    pub fn conversion_by_index(&self, idx: u32) -> Option<&DamosConversion> {
        self.conversions.iter().find(|c| c.index == idx)
    }

    /// Looks up a `/REG` conversion rule by name (e.g., from `/UMP`).
    pub fn conversion_by_name(&self, name: &str) -> Option<&DamosConversion> {
        self.conversions.iter().find(|c| c.name == name)
    }

    /// Converts parsed DAMOS `/SPZ` (with `/REG`+`/REP` and Type-6 SST axes) and `/UMP` maps
    /// into unified [`kivi_defs::model::Definitions`], preserving verified byte order when present
    /// and falling back to Little-Endian only when no endian hint was supplied.
    pub fn to_definitions(&self, base_offset: Option<u32>) -> kivi_defs::model::Definitions {
        self.to_definitions_with_endian(base_offset, None)
    }

    /// Variant of [`Self::to_definitions`] allowing an explicit fallback [`Endian`] when the
    /// DAMOS header lacks CPU/project byte-order evidence.
    pub fn to_definitions_with_endian(
        &self,
        base_offset: Option<u32>,
        fallback_endian: Option<kivi_core::types::Endian>,
    ) -> kivi_defs::model::Definitions {
        use kivi_core::types::Endian;
        use kivi_defs::model::{
            AxisDef, AxisProvenance, AxisSource, Definitions, MapDef, MapKind, Scaling,
        };
        use std::collections::HashMap;

        let resolved_endian = self
            .byte_order
            .or(fallback_endian)
            .unwrap_or(Endian::Little);
        let inferred_base = base_offset.unwrap_or_else(|| {
            self.base_address
                .filter(|&b| b >= 0x10_0000)
                .map(|b| b & !0x0F_FFFF)
                .unwrap_or(0)
        });
        let rebase = |addr: u32| -> usize {
            if inferred_base > 0 && addr >= inferred_base {
                (addr - inferred_base) as usize
            } else {
                addr as usize
            }
        };
        let scaling_from_idx = |idx: Option<u32>| -> Scaling {
            idx.and_then(|i| self.conversion_by_index(i))
                .map(|c| Scaling {
                    equation: c.to_equation(),
                    unit: c.unit.clone(),
                    decimals: c.decimals,
                })
                .unwrap_or_default()
        };

        let sst_map: HashMap<u32, &DamosSpzObject> = self
            .spz_objects
            .iter()
            .filter(|o| o.spz_kind == 6)
            .map(|o| (o.index, o))
            .collect();

        let make_sst_axis = |sst_ref: Option<u32>,
                             len_fallback: usize,
                             conv_idx: Option<u32>,
                             ax_bytes: usize,
                             ax_signed: bool|
         -> Option<AxisDef> {
            let sst_id = sst_ref?;
            let sst = sst_map.get(&sst_id)?;
            let eff_bytes = if ax_bytes > 0 { ax_bytes } else { sst.elem_bytes };
            let eff_signed = ax_signed || sst.is_signed;
            let raw_sst_addr = rebase(sst.address);
            // Real Bosch Type-6 SSTs carry a leading count (or src_id+count) header and report
            // `/SPW, 0, 0, ...` + `/SPX` element width; synthetic SSTs omit `/SPX` and place raw
            // breakpoints directly at `sst.address`.
            let bp_addr = if sst.has_spx && !sst.has_spw_nonzero {
                match self.inline_header_style {
                    DamosInlineHeaderStyle::CountOnly => {
                        raw_sst_addr + sst.x_elem_bytes.max(1)
                    }
                    DamosInlineHeaderStyle::SrcIdU8AndCountU8 => raw_sst_addr + 2,
                    DamosInlineHeaderStyle::SrcIdU16AndCountU16 => raw_sst_addr + 4,
                }
            } else {
                raw_sst_addr
            };
            Some(AxisDef {
                address: bp_addr,
                length: sst.cols.max(len_fallback).max(1),
                dtype: to_damos_dtype(eff_bytes, eff_signed),
                endian: resolved_endian,
                scaling: scaling_from_idx(conv_idx.or(sst.z_conv_idx)),
                values: Vec::new(),
                source: if bp_addr > 0 {
                    AxisSource::InternalPure
                } else {
                    AxisSource::External
                },
                provenance: if bp_addr > 0 {
                    AxisProvenance::RomBacked
                } else {
                    AxisProvenance::Missing
                },
                ..Default::default()
            })
        };

        let make_inline_axis = |addr: usize,
                                len: usize,
                                eb: usize,
                                signed: bool,
                                conv_idx: Option<u32>|
         -> AxisDef {
            AxisDef {
                address: addr,
                length: len.max(1),
                dtype: to_damos_dtype(eb, signed),
                endian: resolved_endian,
                scaling: scaling_from_idx(conv_idx),
                values: Vec::new(),
                source: if addr > 0 {
                    AxisSource::InternalPure
                } else {
                    AxisSource::External
                },
                provenance: if addr > 0 {
                    AxisProvenance::RomBacked
                } else {
                    AxisProvenance::Missing
                },
                ..Default::default()
            }
        };

        let mut defs = Definitions::default();
        for o in &self.spz_objects {
            let is_2d = o.is_2d_map();
            let is_1d = o.is_1d_curve();
            if !is_2d && !is_1d {
                continue;
            }
            let rows = if is_2d { o.rows.max(1) } else { 1 };
            let cols = o.cols.max(1);
            let raw_addr = rebase(o.address);

            let (z_addr, x_axis, y_axis, column_major) = if o.spz_kind == 2 && o.has_spx {
                let x_eb = o.x_elem_bytes.max(1);
                let z_eb = o.elem_bytes.max(1);
                let x_addr = match self.inline_header_style {
                    DamosInlineHeaderStyle::CountOnly => raw_addr + x_eb,
                    DamosInlineHeaderStyle::SrcIdU8AndCountU8 => raw_addr + 2,
                    DamosInlineHeaderStyle::SrcIdU16AndCountU16 => raw_addr + 4,
                };
                let z_addr = align_even(x_addr + cols * x_eb, z_eb);
                (
                    z_addr,
                    Some(make_inline_axis(
                        x_addr,
                        cols,
                        x_eb,
                        o.x_is_signed,
                        o.x_conv_idx,
                    )),
                    None,
                    false,
                )
            } else if o.spz_kind == 3 && o.has_spx && o.has_spy {
                let x_eb = o.x_elem_bytes.max(1);
                let y_eb = o.y_elem_bytes.max(1);
                let z_eb = o.elem_bytes.max(1);
                let (x_addr, y_addr, z_addr) = match self.inline_header_style {
                    DamosInlineHeaderStyle::CountOnly => {
                        let heb = x_eb.min(y_eb);
                        let xa = align_even(raw_addr + 2 * heb, x_eb);
                        let ya = align_even(xa + cols * x_eb, y_eb);
                        let za = align_even(ya + rows * y_eb, z_eb);
                        (xa, ya, za)
                    }
                    DamosInlineHeaderStyle::SrcIdU8AndCountU8 => {
                        let xa = align_even(raw_addr + 2, x_eb);
                        let ya = align_even(xa + cols * x_eb + 2, y_eb);
                        let za = align_even(ya + rows * y_eb, z_eb);
                        (xa, ya, za)
                    }
                    DamosInlineHeaderStyle::SrcIdU16AndCountU16 => {
                        let xa = align_even(raw_addr + 4, x_eb);
                        let ya = align_even(xa + cols * x_eb + 4, y_eb);
                        let za = align_even(ya + rows * y_eb, z_eb);
                        (xa, ya, za)
                    }
                };
                (
                    z_addr,
                    Some(make_inline_axis(
                        x_addr,
                        cols,
                        x_eb,
                        o.x_is_signed,
                        o.x_conv_idx,
                    )),
                    Some(make_inline_axis(
                        y_addr,
                        rows,
                        y_eb,
                        o.y_is_signed,
                        o.y_conv_idx,
                    )),
                    true,
                )
            } else {
                let x_ax = make_sst_axis(
                    o.x_axis_spz_ref,
                    cols,
                    o.x_conv_idx,
                    o.x_elem_bytes,
                    o.x_is_signed,
                );
                let y_ax = if is_2d {
                    make_sst_axis(
                        o.y_axis_spz_ref,
                        rows,
                        o.y_conv_idx,
                        o.y_elem_bytes,
                        o.y_is_signed,
                    )
                } else {
                    None
                };
                (raw_addr, x_ax, y_ax, matches!(o.spz_kind, 3 | 8))
            };

            let scaling = scaling_from_idx(o.z_conv_idx);
            defs.maps.push(MapDef {
                id: format!("damos_{}_{:x}", o.name, z_addr),
                name: o.name.clone(),
                category: if is_1d {
                    "DAMOS Curves".to_string()
                } else {
                    "DAMOS Maps".to_string()
                },
                address: z_addr,
                rows,
                cols,
                dtype: to_damos_dtype(o.elem_bytes, o.is_signed),
                endian: resolved_endian,
                column_major,
                scaling,
                x_axis,
                y_axis,
                description: o.description.clone(),
                ..Default::default()
            });
        }

        for m in &self.maps {
            if m.rows == 0 || m.cols == 0 {
                continue;
            }
            let scaling = self
                .conversion_by_name(&m.conversion)
                .map(|c| Scaling {
                    equation: c.to_equation(),
                    unit: c.unit.clone(),
                    decimals: c.decimals,
                })
                .unwrap_or_default();
            let addr = rebase(m.address);
            let (rows, cols, kind, category) = if m.is_scalar_dim {
                (1, 1, MapKind::Constant, "DAMOS Constants".to_string())
            } else {
                (
                    m.rows,
                    m.cols,
                    MapKind::Table,
                    if m.rows <= 1 {
                        "DAMOS Curves".to_string()
                    } else {
                        "DAMOS Maps".to_string()
                    },
                )
            };
            defs.maps.push(MapDef {
                id: format!("damos_ump_{}_{:x}", m.name, addr),
                name: m.name.clone(),
                category,
                address: addr,
                rows,
                cols,
                dtype: to_damos_dtype(m.elem_bytes, m.is_signed),
                endian: resolved_endian,
                scaling,
                description: m.description.clone(),
                kind,
                ..Default::default()
            });
        }

        defs
    }
}

/// Parse the body of a `/UMP` line.
///
/// Layout: `{flags}, name, {description}, $address, dims, ?, conversion, ?, $mask, class`
fn parse_ump(body: &str) -> Option<DamosMap> {
    let fields = split_fields(body);
    // Need at least: {}, name, {desc}, address, dims, ?, conversion
    if fields.len() < 7 {
        return None;
    }
    let name = fields[1].trim().to_string();
    if name.is_empty() {
        return None;
    }
    let description = fields[2].trim().trim_matches(|c| c == '{' || c == '}').to_string();
    let address = parse_address(&fields[3])?;

    let dims: u32 = fields[4].trim().parse().ok()?;
    let conversion = fields[6].trim().to_string();
    // The mask is the last `$…` field; the first one is the address, which was
    // already consumed from fields[3].
    let mask = fields
        .iter()
        .skip(4)
        .filter_map(|f| f.trim().strip_prefix('$').and_then(|h| u32::from_str_radix(h, 16).ok()))
        .next_back()
        .unwrap_or(0);

    let (rows, cols, elem_bytes, is_signed, is_scalar_dim) =
        infer_ump_encoding(dims, mask, &conversion)?;

    Some(DamosMap {
        name,
        description,
        address,
        rows,
        cols,
        elem_bytes,
        is_signed,
        is_scalar_dim,
        conversion,
        mask,
    })
}
