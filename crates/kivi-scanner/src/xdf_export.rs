//! XDF export (Zero-XDF Z5 + Blind Auto V3 rich definition serializer).
//!
//! Ported from `ecu_engine_rust::recognition::zero_xdf_discovery::ZeroXdfEngine::export_xdf_xml`
//! and extended with Blind Auto V3 definition export delegating cleanly to
//! [`kivi_defs::xdf_export::export_xdf_definitions`].

use crate::blind_automap::BlindAxis;
use crate::blind_v3::{BlindV3Limiter, BlindV3TableEntry};
use crate::dtc_table_scan::DtcTableCandidate;
use kivi_core::types::{DType, Endian};
use kivi_defs::model::{
    AxisDef, AxisSource, ConstantDef, Definitions, FlagDef, MapDef, MapKind, Scaling,
    XdfChecksumDef,
};
use kivi_defs::xdf_export::export_xdf_definitions;
use std::fmt::Write as _;

/// Serialises discovered tables and limiters into an XDF 1.60 document.
pub fn export_xdf_xml(

    title_header: &str,
    tables: &[crate::zero_xdf_scan::DiscoveredFullTable],
    limiters: &[crate::limiter_scan::DiscoveredLimiter],
) -> String {
    let mut xdf = String::with_capacity(16384);
    let _ = writeln!(xdf, "<!-- XDF Calibration Definition Generated Autonomously by ECU Engine (Zero-XDF Engine) -->");
    let _ = writeln!(xdf, "<XDFFORMAT version=\"1.60\">");
    let _ = writeln!(xdf, "  <XDFHEADER>");
    let _ = writeln!(xdf, "    <flags>0x1</flags>");
    let _ = writeln!(xdf, "    <deftitle>{}</deftitle>", title_header);
    let _ = writeln!(xdf, "    <author>ECU Engine Autonomous Zero-XDF</author>");
    let _ = writeln!(xdf, "  </XDFHEADER>");
    xdf.push('\n');
    let _ = writeln!(xdf, "  <!-- Hierarchical 2-Tier Categories -->");
    let _ = writeln!(xdf, "  <CATEGORY index=\"0\" name=\"[TIER 1] Ignition Advance Maps\" />");
    let _ = writeln!(xdf, "  <CATEGORY index=\"1\" name=\"[TIER 1] Fuel &amp; VE Air-Charge Maps\" />");
    let _ = writeln!(xdf, "  <CATEGORY index=\"2\" name=\"[TIER 1] Boost Target &amp; Torque Limiter Maps\" />");
    let _ = writeln!(xdf, "  <CATEGORY index=\"3\" name=\"[TIER 1] RPM Limiters &amp; Critical 1D Scalars\" />");
    let _ = writeln!(xdf, "  <CATEGORY index=\"4\" name=\"[TIER 2] OEM Extended / Hidden Gem Discovery\" />");
    xdf.push('\n');

    // Export 1D Limiters / Constants
    for (i, lim) in limiters.iter().enumerate() {
        let _ = writeln!(xdf, "  <XDFCONSTANT uniqueid=\"0x{:04X}\">", 0x1000 + i);
        let _ = writeln!(xdf, "    <title>[TIER 1] {} (0x{:06X})</title>", lim.limiter_type, lim.address);
        let _ = writeln!(xdf, "    <description>Discovered Rev Limiter: {:.1} RPM</description>", lim.converted_rpm);
        let _ = writeln!(xdf, "    <CATEGORYMEM index=\"0\" category=\"3\" />");
        let _ = writeln!(xdf, "    <EMBEDDEDDATA mmedaddress=\"0x{:06X}\" mmedelementsizebits=\"16\" mmedtypeflags=\"0x02\" />", lim.address);
        let _ = writeln!(xdf, "    <units>RPM</units>");
        let _ = writeln!(xdf, "    <MATH equation=\"X\" />");
        let _ = writeln!(xdf, "  </XDFCONSTANT>");
    }

    // Export 3D Tables with X and Y Axes
    for (i, tbl) in tables.iter().enumerate() {
        let (cat_idx, type_str) = match tbl.semantic_type {
            crate::zero_xdf_scan::SemanticMapType::IgnitionAdvance => (0, "Ignition Advance Map"),
            crate::zero_xdf_scan::SemanticMapType::FuelAirChargeVE => (1, "Fuel / VE Air-Charge Map"),
            crate::zero_xdf_scan::SemanticMapType::BoostTorqueLimiter => (2, "Boost / Torque Limit Map"),
            crate::zero_xdf_scan::SemanticMapType::TargetLambdaAFR => (1, "Target Lambda / AFR Map"),
            _ => (4, "OEM Extended Calibration Map"),
        };
        let is_tier1 = tbl.confidence_score >= 0.85 && tbl.x_axis.is_some() && tbl.y_axis.is_some() && cat_idx != 4;
        let final_cat = if is_tier1 { cat_idx } else { 4 };
        let tier_prefix = if is_tier1 { "[TIER 1]" } else { "[TIER 2]" };

        let (bits, flags) = match tbl.data_format {
            crate::zero_xdf_scan::MapDataBits::Bits8 => (8, "0x01"),
            crate::zero_xdf_scan::MapDataBits::Bits16(crate::zero_xdf_scan::Endianness::LittleEndian) => (16, "0x02"),
            crate::zero_xdf_scan::MapDataBits::Bits16(crate::zero_xdf_scan::Endianness::BigEndian) => (16, "0x00"),
            crate::zero_xdf_scan::MapDataBits::Bits32(crate::zero_xdf_scan::Endianness::LittleEndian) => (32, "0x02"),
            crate::zero_xdf_scan::MapDataBits::Bits32(crate::zero_xdf_scan::Endianness::BigEndian) => (32, "0x00"),
        };

        let _ = writeln!(xdf, "  <XDFTABLE uniqueid=\"0x{:04X}\">", 0x2000 + i);
        let _ = writeln!(xdf, "    <title>{} {} (0x{:06X} - {}x{})</title>", tier_prefix, type_str, tbl.z_address, tbl.rows, tbl.cols);
        let _ = writeln!(xdf, "    <description>Smoothness: {:.3}, Confidence: {:.1}%</description>", tbl.smoothness, tbl.confidence_score * 100.0);
        let _ = writeln!(xdf, "    <CATEGORYMEM index=\"0\" category=\"{}\" />", final_cat);

        // X-Axis (Columns)
        let _ = writeln!(xdf, "    <XDFAXIS id=\"x\">");
        let _ = writeln!(xdf, "      <indexcount>{}</indexcount>", tbl.cols);
        if let Some(ref x_ax) = tbl.x_axis {
            let x_flags = if x_ax.endianness == crate::zero_xdf_scan::Endianness::LittleEndian { "0x02" } else { "0x00" };
            let x_bits = if x_ax.is_16bit { 16 } else { 8 };
            let _ = writeln!(xdf, "      <EMBEDDEDDATA mmedaddress=\"0x{:06X}\" mmedelementsizebits=\"{}\" mmedtypeflags=\"{}\" />", x_ax.address, x_bits, x_flags);
            let _ = writeln!(xdf, "      <units>{}</units>", x_ax.estimated_unit);
        }
        let _ = writeln!(xdf, "      <MATH equation=\"X\" />");
        let _ = writeln!(xdf, "    </XDFAXIS>");

        // Y-Axis (Rows)
        let _ = writeln!(xdf, "    <XDFAXIS id=\"y\">");
        let _ = writeln!(xdf, "      <indexcount>{}</indexcount>", tbl.rows);
        if let Some(ref y_ax) = tbl.y_axis {
            let y_flags = if y_ax.endianness == crate::zero_xdf_scan::Endianness::LittleEndian { "0x02" } else { "0x00" };
            let y_bits = if y_ax.is_16bit { 16 } else { 8 };
            let _ = writeln!(xdf, "      <EMBEDDEDDATA mmedaddress=\"0x{:06X}\" mmedelementsizebits=\"{}\" mmedtypeflags=\"{}\" />", y_ax.address, y_bits, y_flags);
            let _ = writeln!(xdf, "      <units>{}</units>", y_ax.estimated_unit);
        }
        let _ = writeln!(xdf, "      <MATH equation=\"X\" />");
        let _ = writeln!(xdf, "    </XDFAXIS>");

        // Z-Axis (Data Cells)
        let _ = writeln!(xdf, "    <XDFAXIS id=\"z\">");
        let _ = writeln!(xdf, "      <EMBEDDEDDATA mmedaddress=\"0x{:06X}\" mmedelementsizebits=\"{}\" mmedtypeflags=\"{}\" mmedrowcount=\"{}\" mmedcolcount=\"{}\" />",
            tbl.z_address, bits, flags, tbl.rows, tbl.cols);
        let _ = writeln!(xdf, "      <MATH equation=\"X\" />");
        let _ = writeln!(xdf, "    </XDFAXIS>");

        let _ = writeln!(xdf, "  </XDFTABLE>");
    }

    let _ = writeln!(xdf, "</XDFFORMAT>");
    xdf
}

/// Checksum block metadata attached to Blind Auto V3 XDF exports.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BlindXdfExportChecksum {
    pub name: String,
    pub start_address: usize,
    pub end_address: usize,
    pub store_address: usize,
    pub data_bits: u8,
    pub sum_bits: u8,
    pub little_endian: bool,
    pub calculation_method: String,
}

fn blind_table_dtype(bits: u16, is_signed: bool, is_float: bool) -> DType {
    if is_float && bits == 32 {
        DType::F32
    } else if bits >= 32 {
        if is_signed { DType::I32 } else { DType::U32 }
    } else if bits >= 16 {
        if is_signed { DType::I16 } else { DType::U16 }
    } else if is_signed {
        DType::I8
    } else {
        DType::U8
    }
}

fn blind_axis_to_def(ax: &BlindAxis) -> AxisDef {
    let dtype = if ax.is_16bit { DType::U16 } else { DType::U8 };
    let endian = if ax.little_endian { Endian::Little } else { Endian::Big };
    let eq = if ax.suggested_equation.trim().is_empty() {
        "X".to_string()
    } else {
        ax.suggested_equation.clone()
    };
    AxisDef {
        address: ax.address,
        length: ax.points.max(1),
        dtype,
        endian,
        scaling: Scaling {
            equation: eq,
            unit: ax.suggested_unit.clone(),
            decimals: ax.suggested_decimals,
        },
        values: ax.values.clone(),
        source: AxisSource::External,
        ..Default::default()
    }
}

/// Converts Blind Auto V3 discovery artifacts into unified [`Definitions`]
/// for direct workspace insertion or XDF serialization.
pub fn blind_v3_to_definitions(
    title_header: &str,
    entries: &[BlindV3TableEntry],
    limiters: &[BlindV3Limiter],
    dtc_tables: &[DtcTableCandidate],
    checksums: &[BlindXdfExportChecksum],
) -> Definitions {
    let mut defs = Definitions::default();
    defs.header.title = title_header.to_string();
    defs.header.author = "kiviTuner Blind Auto V3".to_string();

    for (idx, entry) in entries.iter().enumerate() {
        let t = &entry.table;
        let dtype = blind_table_dtype(t.cell_bits, t.is_signed, t.is_float);
        let endian = if t.little_endian { Endian::Little } else { Endian::Big };
        let addr_hex = format!("0x{:X}", t.address);

        let (name, category, scaling) = if let Some(cls) = entry
            .classification
            .as_ref()
            .filter(|c| c.category != "Unused & Flat")
        {
            (
                format!("{} ({addr_hex})", cls.role_name),
                if cls.category.trim().is_empty() {
                    "Auto-Detected".to_string()
                } else {
                    cls.category.clone()
                },
                Scaling {
                    equation: if cls.equation.trim().is_empty() {
                        "X".to_string()
                    } else {
                        cls.equation.clone()
                    },
                    unit: cls.unit.clone(),
                    decimals: cls.decimals,
                },
            )
        } else {
            let eq = if t.suggested_scaling.equation.trim().is_empty() {
                "X".to_string()
            } else {
                t.suggested_scaling.equation.clone()
            };
            (
                t.label.clone(),
                if t.is_flat {
                    "Unused & Flat".to_string()
                } else if t.is_curve || t.rows <= 1 {
                    "Auto-Detected / 1D Curves".to_string()
                } else {
                    "Auto-Detected / 2D Tables".to_string()
                },
                Scaling {
                    equation: eq,
                    unit: t.suggested_scaling.unit.clone(),
                    decimals: t.suggested_scaling.decimals,
                },
            )
        };

        defs.maps.push(MapDef {
            id: format!("v3_tbl_{idx}_{:x}", t.address),
            name,
            category,
            address: t.address,
            rows: t.rows.max(1),
            cols: t.cols.max(1),
            dtype,
            endian,
            major_stride_bits: t.major_stride_bits,
            minor_stride_bits: t.minor_stride_bits,
            scaling,
            x_axis: t.x_axis.as_ref().map(blind_axis_to_def),
            y_axis: t.y_axis.as_ref().map(blind_axis_to_def),
            description: format!("Blind Auto V3 proposal [{}]", t.detector_source),
            unique_id: Some(format!("0x{:X}", 0x100 + idx)),
            kind: MapKind::Table,
            origin: Some("blind_v3".to_string()),
            ..Default::default()
        });
    }

    for (idx, lim) in limiters.iter().enumerate() {
        let factor = if lim.raw_value > 0 && lim.converted_rpm.is_finite() {
            lim.converted_rpm / (lim.raw_value as f64)
        } else {
            1.0
        };
        let eq = if (factor - 1.0).abs() < 1e-9 {
            "X".to_string()
        } else {
            format!("X * {:.6}", factor)
        };
        defs.constants.push(ConstantDef {
            id: format!("v3_lim_{idx}_{:x}", lim.address),
            name: format!("{} (0x{:X})", lim.limiter_type, lim.address),
            category: "Limiters & Protection".to_string(),
            address: lim.address,
            dtype: DType::U16,
            endian: Endian::Little,
            scaling: Scaling {
                equation: eq,
                unit: "RPM".to_string(),
                decimals: 0,
            },
            description: format!("Estimated {:.0} RPM", lim.converted_rpm),
            unique_id: Some(format!("0x{:X}", 0x900 + idx)),
            ..Default::default()
        });
    }

    let mut flag_idx = 0usize;
    for tbl in dtc_tables {
        let Some(sw_off) = tbl.switch_table_offset else {
            continue;
        };
        for entry in tbl.entries.iter().take(32) {
            defs.flags.push(FlagDef {
                id: format!("v3_dtc_{flag_idx}_{:x}", sw_off + entry.index),
                name: format!("DTC {} Switch (0x{:X})", entry.formatted_code, sw_off + entry.index),
                category: "Diagnostics / DTC".to_string(),
                address: sw_off + entry.index,
                dtype: DType::U8,
                endian: Endian::Little,
                mask: 0xFF,
                unique_id: Some(format!("0x{:X}", 0xB00 + flag_idx)),
                ..Default::default()
            });
            flag_idx += 1;
        }
    }

    for (idx, cs) in checksums.iter().enumerate() {
        defs.checksums.push(XdfChecksumDef {
            id: format!("0x{:X}", 0x2000 + idx),
            name: cs.name.clone(),
            start_address: cs.start_address,
            end_address: cs.end_address,
            store_address: cs.store_address,
            data_bits: cs.data_bits.max(8),
            sum_bits: cs.sum_bits.max(8),
            little_endian: cs.little_endian,
            calculation_method: cs.calculation_method.clone(),
            plugin_module_id: None,
            filename: None,
        });
    }

    defs
}

/// Serializes Blind Auto V3 results (classified maps/axes, limiters, DTC switches, checksums)
/// into standard XDF XML compatible with TunerPro and `kivi_defs::xdf::parse_xdf_full`.
pub fn export_blind_v3_xdf_xml(
    title_header: &str,
    entries: &[BlindV3TableEntry],
    limiters: &[BlindV3Limiter],
    dtc_tables: &[DtcTableCandidate],
    checksums: &[BlindXdfExportChecksum],
) -> String {
    let defs = blind_v3_to_definitions(title_header, entries, limiters, dtc_tables, checksums);
    export_xdf_definitions(&defs, title_header)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blind_automap::{BlindTable, SuggestedScaling};
    use crate::dtc_table_scan::DtcCodeEntry;
    use crate::map_classifier::{ExtremaRegion, MapClassification};
    use kivi_defs::xdf::parse_xdf_full;

    #[test]
    fn blind_v3_xdf_export_roundtrips_through_kivi_defs_parser() {
        let entries = vec![BlindV3TableEntry {
            table: BlindTable {
                address: 0x1200,
                rows: 8,
                cols: 8,
                cell_bits: 16,
                little_endian: true,
                major_stride_bits: 0,
                minor_stride_bits: 0,
                raw_min: 50.0,
                raw_max: 240.0,
                matrix: vec![vec![100.0; 8]; 8],
                x_axis: Some(BlindAxis {
                    address: 0x1100,
                    points: 8,
                    is_16bit: true,
                    little_endian: true,
                    values: vec![1000.0; 8],
                    suggested_name: "RPM".to_string(),
                    suggested_unit: "RPM".to_string(),
                    suggested_equation: "X".to_string(),
                    suggested_decimals: 0,
                    suggested_values: Vec::new(),
                }),
                y_axis: None,
                suggested_scaling: SuggestedScaling {
                    equation: "X".to_string(),
                    unit: String::new(),
                    decimals: 0,
                    rationale: String::new(),
                },
                label: "8x8".to_string(),
                is_signed: false,
                is_float: false,
                is_curve: false,
                detector_source: "test".to_string(),
                is_flat: false,
                quality_score: 0.9,
            },
            classification: Some(MapClassification {
                rule_id: "r1".to_string(),
                group_name: "V3".to_string(),
                role_name: "Suspected Ignition / Spark Advance".to_string(),
                category: "Ignition & Timing".to_string(),
                unit: "deg".to_string(),
                equation: "X * 0.75".to_string(),
                factor: 0.75,
                offset: 0.0,
                decimals: 1,
                min_region: ExtremaRegion::BottomLeft,
                max_region: ExtremaRegion::TopRight,
                is_proposal: true,
                rationale: "test".to_string(),
            }),
        }];
        let limiters = vec![BlindV3Limiter {
            address: 0x2000,
            raw_value: 25600,
            converted_rpm: 10000.0,
            limiter_type: "Hard Cut Rev Limiter".to_string(),
        }];
        let dtc_tables = vec![DtcTableCandidate {
            code_table_offset: 0x3000,
            big_endian: true,
            entry_count: 1,
            switch_table_offset: Some(0x3100),
            entries: vec![DtcCodeEntry {
                index: 0,
                raw_code: 0x0420,
                formatted_code: "P0420".to_string(),
                switch_value: Some(1),
            }],
        }];
        let checksums = vec![BlindXdfExportChecksum {
            name: "Main Sum".to_string(),
            start_address: 0,
            end_address: 0x3FFE,
            store_address: 0x3FFF,
            data_bits: 8,
            sum_bits: 8,
            little_endian: true,
            calculation_method: "SUM".to_string(),
        }];

        let xml = export_blind_v3_xdf_xml(
            "Blind V3 Test Export",
            &entries,
            &limiters,
            &dtc_tables,
            &checksums,
        );
        let parsed = parse_xdf_full(&xml).expect("exported V3 XDF should parse cleanly");
        assert_eq!(parsed.maps.len(), 1);
        assert_eq!(parsed.maps[0].address, 0x1200);
        assert!(parsed.maps[0].name.contains("Suspected Ignition / Spark Advance"));
        assert_eq!(parsed.maps[0].scaling.equation, "X * 0.75");
        assert_eq!(parsed.maps[0].scaling.unit, "deg");
        assert_eq!(parsed.maps[0].x_axis.as_ref().unwrap().address, 0x1100);
        assert_eq!(parsed.constants.len(), 1);
        assert_eq!(parsed.flags.len(), 1);
        assert_eq!(parsed.checksums.len(), 1);
    }
}