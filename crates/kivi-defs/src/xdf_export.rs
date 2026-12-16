//! Standalone XDF 1.70 exporter for unified [`Definitions`]
//! (maps, axes, constants, flags, patches, and XDF checksum blocks).

use crate::model::{AxisDef, Definitions, Scaling, ValueLookupTableDef};
use kivi_core::types::{DType, Endian};
use std::fmt::Write as _;

fn write_lookup_table_xml(out: &mut String, indent: &str, tbl: &ValueLookupTableDef, as_inline: bool) {
    let id_attr = if tbl.id.trim().is_empty() {
        String::new()
    } else if as_inline {
        format!(" id=\"{}\"", xml_escape(&tbl.id))
    } else {
        format!(" uniqueid=\"{}\"", xml_escape(&tbl.id))
    };
    let _ = writeln!(out, "{indent}<XDFLOOKUPTABLE{id_attr} flags=\"0x{:X}\">", tbl.flags);
    if !tbl.title.trim().is_empty() {
        let _ = writeln!(out, "{indent}  <title>{}</title>", xml_escape(&tbl.title));
    }
    for entry in &tbl.entries {
        let _ = writeln!(
            out,
            "{indent}  <tableentry input=\"{}\" output=\"{}\" />",
            xml_escape(&entry.input),
            xml_escape(&entry.output)
        );
    }
    let _ = writeln!(out, "{indent}</XDFLOOKUPTABLE>");
}

fn effective_base_flags(base_flags: u32, read_only: bool) -> u32 {
    if read_only {
        base_flags | 0x02
    } else {
        base_flags & !0x02
    }
}

fn write_item_extended_meta(
    out: &mut String,
    indent: &str,
    base_flags: u32,
    read_only: bool,
    vis_level: u8,
) {
    let bf = effective_base_flags(base_flags, read_only);
    if bf != 0 {
        let _ = writeln!(out, "{indent}<baseflags>0x{bf:X}</baseflags>");
    }
    if vis_level > 0 {
        let _ = writeln!(out, "{indent}<vislevel>{vis_level}</vislevel>");
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn dtype_to_flags(dtype: DType, endian: Endian, col_major: bool) -> (usize, u32) {
    let bits = dtype.byte_size() * 8;
    let mut flags = 0u32;
    if matches!(dtype, DType::I8 | DType::I16 | DType::I32) {
        flags |= 0x01;
    }
    if endian == Endian::Little {
        flags |= 0x02;
    }
    if col_major {
        flags |= 0x04;
    }
    if matches!(dtype, DType::F32) {
        flags |= 0x10000;
    }
    (bits, flags)
}

struct AxisXmlSpec<'a> {
    axis_id: &'a str,
    index_count: Option<usize>,
    dims: Option<(usize, usize)>,
    dtype: DType,
    endian: Endian,
    address: Option<usize>,
    major_stride_bits: i32,
    minor_stride_bits: i32,
    col_major: bool,
    output_type: u8,
    min_val: Option<f64>,
    max_val: Option<f64>,
    scaling: &'a Scaling,
    axis: Option<&'a AxisDef>,
    math_vars: &'a [crate::model::MathVarDef],
    fine_step: Option<f64>,
    coarse_step: Option<f64>,
    data_type: Option<u32>,
    unit_type: Option<u32>,
}

fn write_math_tag(
    out: &mut String,
    indent: &str,
    equation: &str,
    math_vars: &[crate::model::MathVarDef],
) {
    let eq = if equation.trim().is_empty() {
        "X"
    } else {
        equation.trim()
    };
    let _ = writeln!(out, "{indent}<MATH equation=\"{}\">", xml_escape(eq));
    let _ = writeln!(out, "{indent}  <VAR id=\"X\" />");
    for v in math_vars {
        let mut attrs = format!(
            "id=\"{}\" type=\"{}\" flags=\"0x{:X}\" sizebits=\"{}\"",
            xml_escape(&v.id),
            xml_escape(&v.kind),
            v.flags,
            v.size_bits.max(8)
        );
        if let Some(addr) = v.address {
            let _ = write!(attrs, " address=\"0x{addr:X}\"");
        }
        if let Some(ref link) = v.link_id {
            let _ = write!(attrs, " linkid=\"{}\"", xml_escape(link));
        }
        let _ = writeln!(out, "{indent}  <VAR {attrs} />");
    }
    let _ = writeln!(out, "{indent}</MATH>");
}

fn provenance_xml_token(prov: crate::model::AxisProvenance) -> &'static str {
    match prov {
        crate::model::AxisProvenance::RomBacked => "rom_backed",
        crate::model::AxisProvenance::Fixed => "fixed",
        crate::model::AxisProvenance::Virtual => "virtual",
        crate::model::AxisProvenance::Inferred => "inferred",
        crate::model::AxisProvenance::Missing => "missing",
        crate::model::AxisProvenance::Unsupported => "unsupported",
    }
}

fn axis_has_exportable_rom_address(ax: &crate::model::AxisDef) -> bool {
    let eff = ax.effective_provenance();
    ax.length > 0
        && (eff == crate::model::AxisProvenance::RomBacked
            || (eff == crate::model::AxisProvenance::Inferred && ax.address > 0))
}

fn write_axis_tag(out: &mut String, spec: AxisXmlSpec<'_>) {
    let (bits, flags) = dtype_to_flags(spec.dtype, spec.endian, spec.col_major);
    let _ = writeln!(out, "    <XDFAXIS id=\"{}\">", spec.axis_id);
    if let Some(ax) = spec.axis {
        if spec.axis_id != "z" {
            let eff_prov = ax.effective_provenance();
            if eff_prov == crate::model::AxisProvenance::RomBacked && ax.provenance_unverified {
                let _ = writeln!(
                    out,
                    "      <KIVIMETA provenance=\"{}\" verified=\"false\" />",
                    provenance_xml_token(eff_prov)
                );
            } else {
                let _ = writeln!(
                    out,
                    "      <KIVIMETA provenance=\"{}\" />",
                    provenance_xml_token(eff_prov)
                );
            }
        }
        let is_rom_backed = axis_has_exportable_rom_address(ax);
        match ax.source {
            crate::model::AxisSource::InternalPure => {
                if is_rom_backed {
                    let _ = writeln!(out, "      <embedinfo type=\"1\" />");
                }
            }
            crate::model::AxisSource::LinkedFunction => {
                if let Some(ref lid) = ax.link_obj_id {
                    let _ = writeln!(
                        out,
                        "      <embedinfo type=\"2\" linkobjid=\"{}\" />",
                        xml_escape(lid)
                    );
                }
            }
            crate::model::AxisSource::LinkedTable => {
                if let Some(ref lid) = ax.link_obj_id {
                    let _ = writeln!(
                        out,
                        "      <embedinfo type=\"3\" linkobjid=\"{}\" />",
                        xml_escape(lid)
                    );
                }
            }
            crate::model::AxisSource::External => {
                if spec.axis_id != "z" && is_rom_backed {
                    let _ = writeln!(out, "      <embedinfo type=\"1\" />");
                }
            }
        }
    }
    if let Some(addr) = spec.address {
        let mut extra = String::new();
        if let Some((rows, cols)) = spec.dims {
            let _ = write!(extra, " mmedrowcount=\"{rows}\" mmedcolcount=\"{cols}\"");
        }
        if spec.major_stride_bits != 0 {
            let _ = write!(extra, " mmedmajorstridebits=\"{}\"", spec.major_stride_bits);
        }
        if spec.minor_stride_bits != 0 {
            let _ = write!(extra, " mmedminorstridebits=\"{}\"", spec.minor_stride_bits);
        }
        let _ = writeln!(
            out,
            "      <EMBEDDEDDATA mmedaddress=\"0x{:X}\" mmedelementsizebits=\"{bits}\" mmedtypeflags=\"0x{flags:X}\"{extra} />",
            addr
        );
    } else if spec.axis.is_some() {
        let mut extra = String::new();
        if spec.major_stride_bits != 0 {
            let _ = write!(extra, " mmedmajorstridebits=\"{}\"", spec.major_stride_bits);
        }
        if spec.minor_stride_bits != 0 {
            let _ = write!(extra, " mmedminorstridebits=\"{}\"", spec.minor_stride_bits);
        }
        if !extra.is_empty() || spec.col_major {
            let _ = writeln!(
                out,
                "      <EMBEDDEDDATA mmedelementsizebits=\"{bits}\" mmedtypeflags=\"0x{flags:X}\"{extra} />"
            );
        }
    }
    if let Some(cnt) = spec.index_count {
        let _ = writeln!(out, "      <indexcount>{cnt}</indexcount>");
    }
    let out_type = spec
        .axis
        .map(|a| a.output_type.max(1))
        .unwrap_or_else(|| spec.output_type.max(1));
    let _ = writeln!(out, "      <outputtype>{out_type}</outputtype>");
    let _ = writeln!(out, "      <decimalpl>{}</decimalpl>", spec.scaling.decimals);
    if let Some(lo) = spec.min_val {
        let _ = writeln!(out, "      <min>{lo}</min>");
    }
    if let Some(hi) = spec.max_val {
        let _ = writeln!(out, "      <max>{hi}</max>");
    }
    let _ = writeln!(out, "      <units>{}</units>", xml_escape(&spec.scaling.unit));
    if let Some(ax) = spec.axis {
        let eff_prov = ax.effective_provenance();
        let suppress_stale_labels = (eff_prov == crate::model::AxisProvenance::RomBacked
            && (ax.conversion_error.is_some()
                || ax.state_reason.as_ref().is_some_and(|r| !r.trim().is_empty())))
            || (ax.labels_from_rom && eff_prov != crate::model::AxisProvenance::RomBacked);
        if !suppress_stale_labels {
            if !ax.labels.is_empty() {
                for (idx, lbl) in ax.labels.iter().enumerate() {
                    let _ = writeln!(out, "      <LABEL index=\"{idx}\" value=\"{}\" />", xml_escape(lbl));
                }
            } else {
                for (idx, val) in ax.values.iter().enumerate() {
                    let _ = writeln!(out, "      <LABEL index=\"{idx}\" value=\"{val}\" />");
                }
            }
        }
    }
    if let Some(da_id) = spec
        .axis
        .and_then(|a| a.da_link_id.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let _ = writeln!(out, "      <DALINK objid=\"{}\" />", xml_escape(da_id));
    }
    let eff_fine = spec.fine_step.or_else(|| spec.axis.and_then(|a| a.fine_step));
    let eff_coarse = spec.coarse_step.or_else(|| spec.axis.and_then(|a| a.coarse_step));
    let eff_dt = spec.data_type.or_else(|| spec.axis.and_then(|a| a.data_type));
    let eff_ut = spec.unit_type.or_else(|| spec.axis.and_then(|a| a.unit_type));
    if let Some(step) = eff_fine.filter(|v| *v > 0.0) {
        let _ = writeln!(out, "      <finestep>{step}</finestep>");
    }
    if let Some(step) = eff_coarse.filter(|v| *v > 0.0) {
        let _ = writeln!(out, "      <coarsestep>{step}</coarsestep>");
    }
    if let Some(dt) = eff_dt {
        let _ = writeln!(out, "      <datatype>{dt}</datatype>");
    }
    if let Some(ut) = eff_ut {
        let _ = writeln!(out, "      <unittype>{ut}</unittype>");
    }
    write_math_tag(out, "      ", &spec.scaling.equation, spec.math_vars);
    let _ = writeln!(out, "    </XDFAXIS>");
}

/// Serializes unified [`Definitions`] into a standard XDF 1.70 XML document.
pub fn export_xdf_definitions(defs: &Definitions, title: &str) -> String {
    let mut categories: Vec<String> = Vec::new();
    let mut register_cat = |cat: &str| -> usize {
        let name = if cat.trim().is_empty() { "Other" } else { cat.trim() };
        if let Some(pos) = categories.iter().position(|c| c == name) {
            pos
        } else {
            categories.push(name.to_string());
            categories.len() - 1
        }
    };
    for m in &defs.maps {
        register_cat(&m.category);
    }
    for c in &defs.constants {
        register_cat(&c.category);
    }
    for f in &defs.flags {
        register_cat(&f.category);
    }
    for p in &defs.patches {
        register_cat(&p.category);
    }
    for fn_def in &defs.functions {
        register_cat(&fn_def.category);
    }

    let mut out = String::with_capacity(8192);
    let cp_attr = defs
        .header
        .code_page
        .map(|cp| format!(" codepage=\"{cp}\""))
        .unwrap_or_else(|| " codepage=\"65001\"".to_string());
    let _ = writeln!(out, "<XDFFORMAT version=\"1.70\"{cp_attr}>");
    let _ = writeln!(out, "  <XDFHEADER>");
    let _ = writeln!(out, "    <flags>0x1</flags>");
    if let Some(ref fv) = defs.header.file_version {
        let _ = writeln!(out, "    <fileversion>{}</fileversion>", xml_escape(fv));
    }
    if let Some(ref guid) = defs.header.def_guid {
        let _ = writeln!(out, "    <defguid>{}</defguid>", xml_escape(guid));
    }
    let effective_title = if !title.trim().is_empty() {
        title.trim()
    } else if !defs.header.title.trim().is_empty() {
        defs.header.title.trim()
    } else {
        "kiviTuner Calibration Export"
    };
    let effective_author = if defs.header.author.trim().is_empty() {
        "kiviTuner"
    } else {
        defs.header.author.trim()
    };
    let _ = writeln!(out, "    <deftitle>{}</deftitle>", xml_escape(effective_title));
    if !defs.header.description.trim().is_empty() {
        let _ = writeln!(
            out,
            "    <description>{}</description>",
            xml_escape(&defs.header.description)
        );
    }
    let _ = writeln!(out, "    <author>{}</author>", xml_escape(effective_author));
    // All addresses and MATH VAR offsets in `Definitions` are already rebased on parse;
    // emit zero BASEOFFSET so re-importing the exported XDF never applies a second shift.
    let _ = writeln!(out, "    <BASEOFFSET offset=\"0\" subtract=\"0\" />");
    for inc in &defs.includes {
        let _ = writeln!(
            out,
            "    <INCLUDE path=\"{}\" flags=\"0x{:X}\" />",
            xml_escape(&inc.path),
            inc.flags
        );
    }
    for ov in &defs.include_overrides {
        let _ = writeln!(
            out,
            "    <INCLUDEOVERRIDE path=\"{}\" id=\"{}\" srcid=\"{}\" />",
            xml_escape(&ov.path),
            xml_escape(&ov.id),
            xml_escape(&ov.source_id)
        );
    }
    for mg in &defs.merges {
        if mg.maps.is_empty() {
            let _ = writeln!(
                out,
                "    <MERGE file=\"{}\" guid=\"{}\" />",
                xml_escape(&mg.file),
                xml_escape(&mg.guid)
            );
        } else {
            let _ = writeln!(
                out,
                "    <MERGE file=\"{}\" guid=\"{}\">",
                xml_escape(&mg.file),
                xml_escape(&mg.guid)
            );
            for mm in &mg.maps {
                let _ = writeln!(
                    out,
                    "      <MAP kind=\"{}\" from=\"{}\" to=\"{}\" />",
                    mm.kind,
                    xml_escape(&mm.from),
                    xml_escape(&mm.to)
                );
            }
            let _ = writeln!(out, "    </MERGE>");
        }
    }
    for lt in &defs.lookup_tables {
        write_lookup_table_xml(&mut out, "    ", lt, false);
    }
    for sg in &defs.sync_groups {
        let _ = writeln!(
            out,
            "    <SYNCGROUP name=\"{}\" desc=\"{}\" flags=\"0x{:X}\">",
            xml_escape(&sg.name),
            xml_escape(&sg.description),
            sg.flags
        );
        for mid in &sg.member_ids {
            let _ = writeln!(out, "      <SYNCEDITEM ID=\"{}\" />", xml_escape(mid));
        }
        let _ = writeln!(out, "    </SYNCGROUP>");
    }
    for (idx, cat) in categories.iter().enumerate() {
        let _ = writeln!(
            out,
            "    <CATEGORY index=\"{idx}\" name=\"{}\" />",
            xml_escape(cat)
        );
    }
    let _ = writeln!(out, "  </XDFHEADER>");

    for (idx, c) in defs.constants.iter().enumerate() {
        let cat_idx = categories.iter().position(|x| x == &c.category).unwrap_or(0) + 1;
        let (bits, flags) = dtype_to_flags(c.dtype, c.endian, false);
        let uid = c
            .unique_id
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("0x{:X}", 0x100 + idx));
        let item_flags = (u32::from(c.use_low_range) * 0x10) | (u32::from(c.use_high_range) * 0x20);
        let _ = writeln!(
            out,
            "  <XDFCONSTANT uniqueid=\"{}\" flags=\"0x{item_flags:X}\">",
            xml_escape(&uid)
        );
        let _ = writeln!(out, "    <title>{}</title>", xml_escape(&c.name));
        if !c.description.trim().is_empty() {
            let _ = writeln!(out, "    <description>{}</description>", xml_escape(&c.description));
        }
        write_item_extended_meta(&mut out, "    ", c.base_flags, c.read_only, c.vis_level);
        let _ = writeln!(out, "    <CATEGORYMEM index=\"0\" category=\"{cat_idx}\" />");
        let _ = writeln!(
            out,
            "    <EMBEDDEDDATA mmedaddress=\"0x{:X}\" mmedelementsizebits=\"{bits}\" mmedtypeflags=\"0x{flags:X}\" />",
            c.address
        );
        let _ = writeln!(out, "    <units>{}</units>", xml_escape(&c.scaling.unit));
        let _ = writeln!(out, "    <outputtype>{}</outputtype>", c.output_type.max(1));
        let _ = writeln!(out, "    <decimalpl>{}</decimalpl>", c.scaling.decimals);
        if let Some(lo) = c.min_val {
            let _ = writeln!(out, "    <rangelow>{lo}</rangelow>");
        }
        if let Some(hi) = c.max_val {
            let _ = writeln!(out, "    <rangehigh>{hi}</rangehigh>");
        }
        if let Some(step) = c.fine_step.filter(|v| *v > 0.0) {
            let _ = writeln!(out, "    <finestep>{step}</finestep>");
        }
        if let Some(step) = c.coarse_step.filter(|v| *v > 0.0) {
            let _ = writeln!(out, "    <coarsestep>{step}</coarsestep>");
        }
        if let Some(dt) = c.data_type {
            let _ = writeln!(out, "    <datatype>{dt}</datatype>");
        }
        if let Some(ut) = c.unit_type {
            let _ = writeln!(out, "    <unittype>{ut}</unittype>");
        }
        if let Some(ref da) = c.da_link_id {
            let _ = writeln!(out, "    <DALINK objid=\"{}\" />", xml_escape(da));
        }
        write_math_tag(&mut out, "    ", &c.scaling.equation, &c.math_vars);
        if let Some(ref lref) = c.lookup_ref_id {
            let lflags = 0x01 | (u32::from(c.disable_arbitrary_input) * 0x04);
            let _ = writeln!(
                out,
                "    <VALUELOOKUPREF id=\"{}\" flags=\"0x{lflags:X}\" />",
                xml_escape(lref)
            );
        }
        if let Some(ref inline_lt) = c.inline_lookup {
            let mut copy = inline_lt.clone();
            copy.flags |= 0x02 | (u32::from(c.disable_arbitrary_input) * 0x04);
            write_lookup_table_xml(&mut out, "    ", &copy, true);
        }
        let _ = writeln!(out, "  </XDFCONSTANT>");
    }

    for (idx, f) in defs.flags.iter().enumerate() {
        let cat_idx = categories.iter().position(|x| x == &f.category).unwrap_or(0) + 1;
        let (bits, flags) = dtype_to_flags(f.dtype, f.endian, false);
        let uid = f
            .unique_id
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("0x{:X}", 0x800 + idx));
        let _ = writeln!(out, "  <XDFFLAG uniqueid=\"{}\">", xml_escape(&uid));
        let _ = writeln!(out, "    <title>{}</title>", xml_escape(&f.name));
        write_item_extended_meta(&mut out, "    ", f.base_flags, f.read_only, f.vis_level);
        let _ = writeln!(out, "    <CATEGORYMEM index=\"0\" category=\"{cat_idx}\" />");
        let _ = writeln!(
            out,
            "    <EMBEDDEDDATA mmedaddress=\"0x{:X}\" mmedelementsizebits=\"{bits}\" mmedtypeflags=\"0x{flags:X}\" />",
            f.address
        );
        let _ = writeln!(out, "    <mask>0x{:X}</mask>", f.mask);
        let _ = writeln!(out, "  </XDFFLAG>");
    }

    for (idx, p) in defs.patches.iter().enumerate() {
        let cat_idx = categories.iter().position(|x| x == &p.category).unwrap_or(0) + 1;
        let p_flags = p.flags | u32::from(p.is_default_signature);
        let _ = writeln!(out, "  <XDFPATCH uniqueid=\"0x{:X}\" flags=\"0x{p_flags:X}\">", 0x1000 + idx);
        let _ = writeln!(out, "    <title>{}</title>", xml_escape(&p.name));
        write_item_extended_meta(&mut out, "    ", p.base_flags, p.read_only, p.vis_level);
        if !p.description.trim().is_empty() {
            let _ = writeln!(out, "    <description>{}</description>", xml_escape(&p.description));
        }
        let _ = writeln!(out, "    <CATEGORYMEM index=\"0\" category=\"{cat_idx}\" />");
        for entry in &p.entries {
            let patch_hex: String = entry.patch_data.iter().map(|b| format!("{b:02X}")).collect();
            let base_hex: String = entry.base_data.iter().map(|b| format!("{b:02X}")).collect();
            let op_attr = entry
                .op
                .to_xdf_code()
                .map(|c| format!(" op=\"{c}\""))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "    <XDFPATCHENTRY name=\"{}\"{op_attr} address=\"0x{:X}\" datasize=\"{}\" patchdata=\"{patch_hex}\" basedata=\"{base_hex}\" />",
                xml_escape(&entry.name),
                entry.address,
                entry.patch_data.len(),
            );
        }
        let _ = writeln!(out, "  </XDFPATCH>");
    }

    for (idx, cs) in defs.checksums.iter().enumerate() {
        let _ = writeln!(out, "  <XDFCHECKSUM uniqueid=\"0x{:X}\">", 0x2000 + idx);
        let _ = writeln!(out, "    <title>{}</title>", xml_escape(&cs.name));
        if let Some(ref pid) = cs.plugin_module_id {
            let _ = writeln!(out, "    <pluginmoduleid>{}</pluginmoduleid>", xml_escape(pid));
        }
        if let Some(ref fname) = cs.filename {
            let _ = writeln!(out, "    <filename>{}</filename>", xml_escape(fname));
        }
        let _ = writeln!(out, "    <REGION>");
        let _ = writeln!(out, "      <datastart>0x{:X}</datastart>", cs.start_address);
        let _ = writeln!(out, "      <dataend>0x{:X}</dataend>", cs.end_address);
        let _ = writeln!(out, "      <storeaddress>0x{:X}</storeaddress>", cs.store_address);
        let _ = writeln!(out, "      <datasizebits>{}</datasizebits>", cs.data_bits);
        let _ = writeln!(out, "      <storesizebits>{}</storesizebits>", cs.sum_bits);
        let flags = if cs.little_endian { 0x02 } else { 0x00 };
        let _ = writeln!(out, "      <flags>0x{flags:X}</flags>");
        let _ = writeln!(out, "      <calculationmethod>{}</calculationmethod>", xml_escape(&cs.calculation_method));
        let _ = writeln!(out, "    </REGION>");
        let _ = writeln!(out, "  </XDFCHECKSUM>");
    }

    for (idx, fn_def) in defs.functions.iter().enumerate() {
        let cat_idx = categories.iter().position(|x| x == &fn_def.category).unwrap_or(0) + 1;
        let uid = if fn_def.unique_id.trim().is_empty() {
            format!("0x{:X}", 0x2800 + idx)
        } else {
            fn_def.unique_id.clone()
        };
        let _ = writeln!(out, "  <XDFFUNCTION uniqueid=\"{}\">", xml_escape(&uid));
        let _ = writeln!(out, "    <title>{}</title>", xml_escape(&fn_def.name));
        if !fn_def.description.trim().is_empty() {
            let _ = writeln!(out, "    <description>{}</description>", xml_escape(&fn_def.description));
        }
        write_item_extended_meta(&mut out, "    ", fn_def.base_flags, fn_def.read_only, fn_def.vis_level);
        let _ = writeln!(out, "    <CATEGORYMEM index=\"0\" category=\"{cat_idx}\" />");
        write_axis_tag(
            &mut out,
            AxisXmlSpec {
                axis_id: "x",
                index_count: Some(fn_def.x_axis.length.max(1)),
                dims: None,
                dtype: fn_def.x_axis.dtype,
                endian: fn_def.x_axis.endian,
                address: axis_has_exportable_rom_address(&fn_def.x_axis).then_some(fn_def.x_axis.address),
                major_stride_bits: fn_def.x_axis.major_stride_bits,
                minor_stride_bits: fn_def.x_axis.minor_stride_bits,
                col_major: false,
                output_type: fn_def.x_axis.output_type,
                min_val: fn_def.x_axis.min_val,
                max_val: fn_def.x_axis.max_val,
                scaling: &fn_def.x_axis.scaling,
                axis: Some(&fn_def.x_axis),
                math_vars: &fn_def.x_axis.math_vars,
                fine_step: None,
                coarse_step: None,
                data_type: None,
                unit_type: None,
            },
        );
        write_axis_tag(
            &mut out,
            AxisXmlSpec {
                axis_id: "y",
                index_count: Some(fn_def.y_axis.length.max(1)),
                dims: None,
                dtype: fn_def.y_axis.dtype,
                endian: fn_def.y_axis.endian,
                address: axis_has_exportable_rom_address(&fn_def.y_axis).then_some(fn_def.y_axis.address),
                major_stride_bits: fn_def.y_axis.major_stride_bits,
                minor_stride_bits: fn_def.y_axis.minor_stride_bits,
                col_major: false,
                output_type: fn_def.y_axis.output_type,
                min_val: fn_def.y_axis.min_val,
                max_val: fn_def.y_axis.max_val,
                scaling: &fn_def.y_axis.scaling,
                axis: Some(&fn_def.y_axis),
                math_vars: &fn_def.y_axis.math_vars,
                fine_step: None,
                coarse_step: None,
                data_type: None,
                unit_type: None,
            },
        );
        let _ = writeln!(out, "  </XDFFUNCTION>");
    }

    for (idx, m) in defs.maps.iter().enumerate() {
        let cat_idx = categories.iter().position(|x| x == &m.category).unwrap_or(0) + 1;
        let table_uid = m
            .unique_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("0x{:X}", 0x3000 + idx));
        let tflags = (u32::from(m.use_low_range) * 0x10) | (u32::from(m.use_high_range) * 0x20);
        let _ = writeln!(out, "  <XDFTABLE uniqueid=\"{}\" flags=\"0x{tflags:X}\">", xml_escape(&table_uid));
        let _ = writeln!(out, "    <title>{}</title>", xml_escape(&m.name));
        write_item_extended_meta(&mut out, "    ", m.base_flags, m.read_only, m.vis_level);
        if !m.description.trim().is_empty() {
            let _ = writeln!(out, "    <description>{}</description>", xml_escape(&m.description));
        }
        let _ = writeln!(out, "    <CATEGORYMEM index=\"0\" category=\"{cat_idx}\" />");
        if let Some(da_id) = m
            .da_link_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let _ = writeln!(out, "    <DALINK objid=\"{}\" />", xml_escape(da_id));
        }
        if let Some(ref lref) = m.lookup_ref_id {
            let lflags = 0x01 | (u32::from(m.disable_arbitrary_input) * 0x04);
            let _ = writeln!(
                out,
                "    <VALUELOOKUPREF id=\"{}\" flags=\"0x{lflags:X}\" />",
                xml_escape(lref)
            );
        }
        if let Some(ref inline_lt) = m.inline_lookup {
            let mut copy = inline_lt.clone();
            copy.flags |= 0x02 | (u32::from(m.disable_arbitrary_input) * 0x04);
            write_lookup_table_xml(&mut out, "    ", &copy, true);
        }

        if let Some(ref x) = m.x_axis {
            let x_addr = (!matches!(
                x.source,
                crate::model::AxisSource::LinkedTable | crate::model::AxisSource::LinkedFunction
            ) && axis_has_exportable_rom_address(x))
            .then_some(x.address);
            write_axis_tag(
                &mut out,
                AxisXmlSpec {
                    axis_id: "x",
                    index_count: Some(m.cols.max(x.length).max(1)),
                    dims: None,
                    dtype: x.dtype,
                    endian: x.endian,
                    address: x_addr,
                    major_stride_bits: x.major_stride_bits,
                    minor_stride_bits: x.minor_stride_bits,
                    col_major: false,
                    output_type: x.output_type,
                    min_val: x.min_val,
                    max_val: x.max_val,
                    scaling: &x.scaling,
                    axis: Some(x),
                    math_vars: &x.math_vars,
                    fine_step: None,
                    coarse_step: None,
                    data_type: None,
                    unit_type: None,
                },
            );
        } else {
            let default_scaling = Scaling::default();
            write_axis_tag(
                &mut out,
                AxisXmlSpec {
                    axis_id: "x",
                    index_count: Some(m.cols.max(1)),
                    dims: None,
                    dtype: DType::U8,
                    endian: Endian::Little,
                    address: None,
                    major_stride_bits: 0,
                    minor_stride_bits: 0,
                    col_major: false,
                    output_type: 1,
                    min_val: None,
                    max_val: None,
                    scaling: &default_scaling,
                    axis: None,
                    math_vars: &[],
                    fine_step: None,
                    coarse_step: None,
                    data_type: None,
                    unit_type: None,
                },
            );
        }

        if let Some(ref y) = m.y_axis {
            let y_addr = (!matches!(
                y.source,
                crate::model::AxisSource::LinkedTable | crate::model::AxisSource::LinkedFunction
            ) && axis_has_exportable_rom_address(y))
            .then_some(y.address);
            write_axis_tag(
                &mut out,
                AxisXmlSpec {
                    axis_id: "y",
                    index_count: Some(m.rows.max(y.length).max(1)),
                    dims: None,
                    dtype: y.dtype,
                    endian: y.endian,
                    address: y_addr,
                    major_stride_bits: y.major_stride_bits,
                    minor_stride_bits: y.minor_stride_bits,
                    col_major: false,
                    output_type: y.output_type,
                    min_val: y.min_val,
                    max_val: y.max_val,
                    scaling: &y.scaling,
                    axis: Some(y),
                    math_vars: &y.math_vars,
                    fine_step: None,
                    coarse_step: None,
                    data_type: None,
                    unit_type: None,
                },
            );
        } else {
            let default_scaling = Scaling::default();
            write_axis_tag(
                &mut out,
                AxisXmlSpec {
                    axis_id: "y",
                    index_count: Some(m.rows.max(1)),
                    dims: None,
                    dtype: DType::U8,
                    endian: Endian::Little,
                    address: None,
                    major_stride_bits: 0,
                    minor_stride_bits: 0,
                    col_major: false,
                    output_type: 1,
                    min_val: None,
                    max_val: None,
                    scaling: &default_scaling,
                    axis: None,
                    math_vars: &[],
                    fine_step: None,
                    coarse_step: None,
                    data_type: None,
                    unit_type: None,
                },
            );
        }

        write_axis_tag(
            &mut out,
            AxisXmlSpec {
                axis_id: "z",
                index_count: None,
                dims: Some((m.rows.max(1), m.cols.max(1))),
                dtype: m.dtype,
                endian: m.endian,
                address: Some(m.address),
                major_stride_bits: m.major_stride_bits,
                minor_stride_bits: m.minor_stride_bits,
                col_major: m.column_major,
                output_type: m.output_type,
                min_val: m.min_val,
                max_val: m.max_val,
                scaling: &m.scaling,
                axis: None,
                math_vars: &m.math_vars,
                fine_step: m.fine_step,
                coarse_step: m.coarse_step,
                data_type: m.data_type,
                unit_type: m.unit_type,
            },
        );
        let _ = writeln!(out, "  </XDFTABLE>");
    }

    let _ = writeln!(out, "</XDFFORMAT>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ConstantDef, FlagDef, MapDef, PatchDef, PatchEntryDef};
    use crate::xdf::parse_xdf_full;

    #[test]
    fn xdf_definitions_roundtrip_through_parser() {
        let defs = Definitions {
            maps: vec![MapDef {
                id: "m1".to_string(),
                name: "Fuel Veil".to_string(),
                category: "Fuel".to_string(),
                address: 0x4200,
                rows: 4,
                cols: 6,
                dtype: DType::U16,
                endian: Endian::Little,
                column_major: true,
                major_stride_bits: 128,
                minor_stride_bits: 0,
                scaling: Scaling {
                    equation: "X * 0.5".to_string(),
                    unit: "AFR".to_string(),
                    decimals: 2,
                },
                x_axis: Some(AxisDef {
                    address: 0x4100,
                    length: 6,
                    dtype: DType::U16,
                    endian: Endian::Little,
                    scaling: Scaling {
                        equation: "X".to_string(),
                        unit: "RPM".to_string(),
                        decimals: 0,
                    },
                    values: vec![1000.0, 2000.0, 3000.0, 4000.0, 5000.0, 6000.0],
                    source: crate::model::AxisSource::InternalPure,
                    provenance: crate::model::AxisProvenance::RomBacked,
                    ..Default::default()
                }),
                y_axis: None,
                ..Default::default()
            }],
            constants: vec![ConstantDef {
                id: "c1".to_string(),
                name: "Rev Cut".to_string(),
                category: "Limiters".to_string(),
                address: 0x100,
                dtype: DType::U16,
                endian: Endian::Big,
                scaling: Scaling {
                    equation: "X * 2".to_string(),
                    unit: "RPM".to_string(),
                    decimals: 0,
                },
                ..Default::default()
            }],
            flags: vec![FlagDef {
                id: "f1".to_string(),
                name: "Launch Ctrl".to_string(),
                category: "Features".to_string(),
                address: 0x102,
                dtype: DType::U8,
                mask: 0x04,
                ..Default::default()
            }],
            patches: vec![PatchDef {
                id: "p1".to_string(),
                name: "Immo Off".to_string(),
                category: "Patches".to_string(),
                description: "Bench patch".to_string(),
                entries: vec![PatchEntryDef {
                    name: "Byte0".to_string(),
                    address: 0x200,
                    patch_data: vec![0xEA, 0x00],
                    base_data: vec![0x01, 0x02],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            checksums: vec![],
            ..Default::default()
        };

        let xml = export_xdf_definitions(&defs, "kiviTuner Roundtrip");
        let parsed = parse_xdf_full(&xml).expect("parse exported xdf");
        assert_eq!(parsed.maps.len(), 1);
        let m = &parsed.maps[0];
        assert_eq!(m.name, "Fuel Veil");
        assert_eq!(m.address, 0x4200);
        assert_eq!(m.rows, 4);
        assert_eq!(m.cols, 6);
        assert_eq!(m.dtype, DType::U16);
        assert_eq!(m.endian, Endian::Little);
        assert!(m.column_major);
        assert_eq!(m.major_stride_bits, 128);
        assert_eq!(m.x_axis.as_ref().unwrap().values.len(), 6);
        assert_eq!(parsed.constants.len(), 1);
        assert_eq!(parsed.constants[0].name, "Rev Cut");
        assert_eq!(parsed.flags.len(), 1);
        assert_eq!(parsed.flags[0].mask, 0x04);
        assert_eq!(parsed.patches.len(), 1);
        assert_eq!(parsed.patches[0].entries[0].patch_data, vec![0xEA, 0x00]);
    }

    #[test]
    fn export_normalizes_zero_baseoffset_and_preserves_rom_backed_axis_at_zero() {
        use crate::model::{AxisDef, AxisProvenance, AxisSource};

        let mut defs = Definitions::default();
        defs.header.base_offset = 0x1000;
        defs.constants.push(crate::model::ConstantDef {
            id: "c0".to_string(),
            name: "Scalar".to_string(),
            category: "General".to_string(),
            address: 0x2000,
            dtype: DType::U8,
            ..Default::default()
        });
        defs.maps.push(MapDef {
            id: "m0".to_string(),
            name: "Main".to_string(),
            category: "Fuel".to_string(),
            address: 0x3000,
            rows: 1,
            cols: 2,
            dtype: DType::U8,
            x_axis: Some(AxisDef {
                address: 0x100,
                length: 2,
                dtype: DType::U16,
                endian: Endian::Little,
                values: vec![1000.0, 2000.0],
                source: AxisSource::InternalPure,
                provenance: AxisProvenance::RomBacked,
                ..Default::default()
            }),
            ..Default::default()
        });

        let xml = export_xdf_definitions(&defs, "ZeroAxis");
        assert!(
            xml.contains(r#"<BASEOFFSET offset="0" subtract="0" />"#),
            "expected zero BASEOFFSET header, got:\n{xml}"
        );
        assert!(
            xml.contains(r#"<EMBEDDEDDATA mmedaddress="0x100""#),
            "expected ROM-backed axis export, got:\n{xml}"
        );
        let parsed = parse_xdf_full(&xml).expect("roundtrip parse");
        assert_eq!(parsed.constants[0].address, 0x2000);
        assert_eq!(parsed.maps[0].address, 0x3000);
    }
}
