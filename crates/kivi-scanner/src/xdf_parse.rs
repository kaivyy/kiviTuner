//! XDF parsing compatibility adapter backed by canonical `kivi_defs::xdf::parse_xdf_full`
//! and blind axis pairing (`crate::axis_pair::pair_axes`), with zero `.unwrap()` panics.

use kivi_core::xdf_primitives::{parse_xdf_type_flags, parse_xdf_usize, xdf_dtype_to_flags};
use kivi_defs::expr::extract_raw_matrix_from_bytes;
use kivi_defs::model::{AxisDef, AxisSource, MapDef, Scaling};
use kivi_defs::xdf::parse_xdf_full;

/// One parsed XDF axis.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedXdfAxis {
    pub id: char,
    pub index_count: usize,
    pub address: usize,
    pub element_size_bits: usize,
    pub type_flags: u32,
    pub major_stride_bits: i32,
    pub minor_stride_bits: i32,
    pub embed_type: Option<u8>,
    pub units: String,
    pub math_equation: String,
}

/// A fully parsed XDF document.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedXdf {
    pub title: String,
    pub author: String,
    pub categories: Vec<(u32, String)>,
    pub constants: Vec<ParsedXdfConstant>,
    pub tables: Vec<ParsedXdfTable>,
}

/// One parsed XDF table definition.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedXdfTable {
    pub unique_id: u32,
    pub title: String,
    pub description: String,
    pub category: u32,
    pub x_axis: Option<ParsedXdfAxis>,
    pub y_axis: Option<ParsedXdfAxis>,
    pub z_axis: ParsedXdfAxis,
}

/// One parsed XDF constant definition.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedXdfConstant {
    pub unique_id: u32,
    pub title: String,
    pub description: String,
    pub category: u32,
    pub address: usize,
    pub element_size_bits: usize,
    pub type_flags: u32,
    pub units: String,
    pub math_equation: String,
}

fn uid_to_u32(uid: Option<&str>) -> u32 {
    uid.and_then(parse_xdf_usize).map(|v| v as u32).unwrap_or(0)
}

fn synth_axis(id: char, count: usize) -> ParsedXdfAxis {
    ParsedXdfAxis {
        id,
        index_count: count,
        address: 0,
        element_size_bits: 16,
        type_flags: 0,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        embed_type: None,
        units: String::new(),
        math_equation: "X".to_string(),
    }
}

fn axis_def_to_parsed(id: char, ax: &AxisDef) -> ParsedXdfAxis {
    let (bits, flags) = xdf_dtype_to_flags(ax.dtype, ax.endian, false);
    let embed_type = match ax.source {
        AxisSource::InternalPure => Some(1),
        AxisSource::LinkedFunction => Some(2),
        AxisSource::LinkedTable => Some(3),
        AxisSource::External => None,
    };
    let eq = if ax.scaling.equation.is_empty() { "X" } else { &ax.scaling.equation };
    ParsedXdfAxis {
        id,
        index_count: ax.length.max(1),
        address: ax.address,
        element_size_bits: bits as usize,
        type_flags: flags,
        major_stride_bits: ax.major_stride_bits,
        minor_stride_bits: ax.minor_stride_bits,
        embed_type,
        units: ax.scaling.unit.clone(),
        math_equation: eq.to_string(),
    }
}

impl ParsedXdf {
    pub fn pair_axes(rom: &[u8], table: &mut crate::zero_xdf_scan::DiscoveredFullTable) {
        crate::axis_pair::pair_axes(rom, table);
    }

    pub fn parse_xdf_xml(xml: &str) -> Result<ParsedXdf, String> {
        if !xml.to_ascii_uppercase().contains("<XDFHEADER") {
            return Err("Missing <XDFHEADER> section in XDF document".to_string());
        }
        let defs = parse_xdf_full(xml).map_err(|e| e.to_string())?;
        if defs.maps.is_empty() && defs.constants.is_empty() {
            return Err("No <XDFTABLE> or <XDFCONSTANT> definitions found in XDF document".into());
        }
        let categories: Vec<(u32, String)> = defs.categories.iter().map(|(i, n)| (*i as u32, n.clone())).collect();
        let cat_id = |name: &str| {
            defs.categories.iter().find(|(_, n)| n.eq_ignore_ascii_case(name)).map(|(i, _)| *i as u32).unwrap_or(0)
        };
        let constants = defs.constants.iter().map(|c| {
            let (bits, flags) = xdf_dtype_to_flags(c.dtype, c.endian, false);
            ParsedXdfConstant {
                unique_id: uid_to_u32(c.unique_id.as_deref()),
                title: c.name.clone(),
                description: c.description.clone(),
                category: cat_id(&c.category),
                address: c.address,
                element_size_bits: bits as usize,
                type_flags: flags,
                units: c.scaling.unit.clone(),
                math_equation: c.scaling.equation.clone(),
            }
        }).collect();
        let tables = defs.maps.iter().map(|m| {
            let (bits, flags) = xdf_dtype_to_flags(m.dtype, m.endian, m.column_major);
            ParsedXdfTable {
                unique_id: uid_to_u32(m.unique_id.as_deref()),
                title: m.name.clone(),
                description: m.description.clone(),
                category: cat_id(&m.category),
                x_axis: m.x_axis.as_ref().map(|a| axis_def_to_parsed('x', a)).or_else(|| (m.cols > 1).then(|| synth_axis('x', m.cols))),
                y_axis: m.y_axis.as_ref().map(|a| axis_def_to_parsed('y', a)).or_else(|| (m.rows > 1).then(|| synth_axis('y', m.rows))),
                z_axis: ParsedXdfAxis {
                    id: 'z',
                    index_count: m.rows.saturating_mul(m.cols).max(1),
                    address: m.address,
                    element_size_bits: bits as usize,
                    type_flags: flags,
                    major_stride_bits: m.major_stride_bits,
                    minor_stride_bits: m.minor_stride_bits,
                    embed_type: None,
                    units: m.scaling.unit.clone(),
                    math_equation: m.scaling.equation.clone(),
                },
            }
        }).collect();
        Ok(ParsedXdf {
            title: if defs.header.title.trim().is_empty() { "Unknown XDF".into() } else { defs.header.title },
            author: if defs.header.author.trim().is_empty() { "kiviTuner".into() } else { defs.header.author },
            categories,
            constants,
            tables,
        })
    }

    pub fn extract_table_matrix_from_bin(rom: &[u8], table_def: &ParsedXdfTable) -> Result<Vec<Vec<f64>>, String> {
        let z = &table_def.z_axis;
        if !matches!(z.element_size_bits, 8 | 16 | 32) {
            return Err(format!("Unsupported bit size: {}", z.element_size_bits));
        }
        let rows = table_def.y_axis.as_ref().map(|a| a.index_count).unwrap_or(1).max(1);
        let cols = table_def.x_axis.as_ref().map(|a| a.index_count).unwrap_or(1).max(1);
        let (dtype, endian, column_major) = parse_xdf_type_flags(z.type_flags, z.element_size_bits);
        let map_def = MapDef {
            id: format!("0x{:X}", table_def.unique_id),
            name: table_def.title.clone(),
            address: z.address,
            rows,
            cols,
            dtype,
            endian,
            column_major,
            major_stride_bits: z.major_stride_bits,
            minor_stride_bits: z.minor_stride_bits,
            scaling: Scaling { equation: z.math_equation.clone(), unit: z.units.clone(), decimals: 2 },
            ..Default::default()
        };
        extract_raw_matrix_from_bytes(rom, &map_def)
    }
}

pub fn parse_xdf_xml(xml: &str) -> Result<ParsedXdf, String> { ParsedXdf::parse_xdf_xml(xml) }

pub fn extract_table_matrix_from_bin(rom: &[u8], table_def: &ParsedXdfTable) -> Result<Vec<Vec<f64>>, String> {
    ParsedXdf::extract_table_matrix_from_bin(rom, table_def)
}
