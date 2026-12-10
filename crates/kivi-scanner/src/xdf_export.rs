//! XDF export (Zero-XDF Z5 + Blind Auto V3 rich definition serializer).
//!
//! Ported from `ecu_engine_rust::recognition::zero_xdf_discovery::ZeroXdfEngine::export_xdf_xml`
//! and extended with Blind Auto V3 definition export delegating cleanly to
//! [`kivi_defs::xdf_export::export_xdf_definitions`].

use crate::blind_automap::BlindAxis;
use crate::blind_v3::{BlindAutoCoreReport, BlindV3Limiter, BlindV3TableEntry};
use crate::dtc_table_scan::DtcTableCandidate;
use crate::map_classifier::{ClassificationStatus, SpecificityTier};
use crate::map_confirmation::MapConfirmationOutcome;
use crate::map_identity::{normalize_category_name, MapRelationshipKind};
use kivi_core::types::{DType, Endian};
use std::collections::{HashMap, HashSet};
use kivi_defs::model::{
    AxisDef, AxisProvenance, AxisSource, ConstantDef, Definitions, FlagDef, MapDef, MapKind,
    Scaling, XdfChecksumDef,
};
use kivi_defs::xdf_export::export_xdf_definitions;

fn zero_xdf_axis_to_def(
    axis: Option<&crate::zero_xdf_scan::DiscoveredAxis>,
    len: usize,
) -> AxisDef {
    match axis {
        Some(ax) => {
            let dtype = if ax.is_16bit { DType::U16 } else { DType::U8 };
            let endian = if ax.endianness == crate::zero_xdf_scan::Endianness::LittleEndian {
                Endian::Little
            } else {
                Endian::Big
            };
            let provenance = if ax.address > 0 {
                AxisProvenance::Inferred
            } else if len > 1 {
                AxisProvenance::Virtual
            } else {
                AxisProvenance::Missing
            };
            AxisDef {
                address: ax.address,
                length: len.max(1),
                dtype,
                endian,
                scaling: Scaling {
                    equation: "X".to_string(),
                    unit: ax.estimated_unit.clone(),
                    decimals: 0,
                },
                values: ax.values.clone(),
                raw_values: ax.values.clone(),
                source: AxisSource::External,
                provenance,
                state_reason: Some(
                    "Heuristically inferred axis from blind scan; verify against ECU definition"
                        .to_string(),
                ),
                ..Default::default()
            }
        }
        None => {
            let provenance = if len > 1 {
                AxisProvenance::Virtual
            } else {
                AxisProvenance::Missing
            };
            AxisDef {
                address: 0,
                length: len.max(1),
                dtype: DType::U8,
                endian: Endian::Big,
                source: AxisSource::External,
                provenance,
                state_reason: Some(if len > 1 {
                    "virtual index axis (no ROM breakpoint address)".to_string()
                } else {
                    "axis has no breakpoint definition".to_string()
                }),
                ..Default::default()
            }
        }
    }
}

/// Converts Zero-XDF discovery artifacts into unified [`Definitions`]
/// so all XDF exports flow through `kivi_defs::xdf_export::export_xdf_definitions`.
pub fn zero_xdf_to_definitions(
    title_header: &str,
    tables: &[crate::zero_xdf_scan::DiscoveredFullTable],
    limiters: &[crate::limiter_scan::DiscoveredLimiter],
) -> Definitions {
    let mut defs = Definitions::default();
    defs.header.title = title_header.to_string();
    defs.header.author = "ECU Engine Autonomous Zero-XDF".to_string();

    for (i, lim) in limiters.iter().enumerate() {
        defs.constants.push(ConstantDef {
            id: format!("zero_lim_{i}_{:x}", lim.address),
            name: format!("[TIER 1] {} (0x{:06X})", lim.limiter_type, lim.address),
            category: "[TIER 1] RPM Limiters & Critical 1D Scalars".to_string(),
            address: lim.address,
            dtype: DType::U16,
            endian: Endian::Little,
            scaling: Scaling {
                equation: "X".to_string(),
                unit: "RPM".to_string(),
                decimals: 0,
            },
            unique_id: Some(format!("0x{:04X}", 0x1000 + i)),
            description: format!("Discovered Rev Limiter: {:.1} RPM", lim.converted_rpm),
            ..Default::default()
        });
    }

    for (i, tbl) in tables.iter().enumerate() {
        let (base_category, type_str) = match tbl.semantic_type {
            crate::zero_xdf_scan::SemanticMapType::IgnitionAdvance => {
                ("[TIER 1] Ignition Advance Maps", "Ignition Advance Map")
            }
            crate::zero_xdf_scan::SemanticMapType::FuelAirChargeVE => (
                "[TIER 1] Fuel & VE Air-Charge Maps",
                "Fuel / VE Air-Charge Map",
            ),
            crate::zero_xdf_scan::SemanticMapType::BoostTorqueLimiter => (
                "[TIER 1] Boost Target & Torque Limiter Maps",
                "Boost / Torque Limit Map",
            ),
            crate::zero_xdf_scan::SemanticMapType::TargetLambdaAFR => (
                "[TIER 1] Fuel & VE Air-Charge Maps",
                "Target Lambda / AFR Map",
            ),
            _ => (
                "[TIER 2] OEM Extended / Hidden Gem Discovery",
                "OEM Extended Calibration Map",
            ),
        };
        let is_tier1 = tbl.confidence_score >= 0.85
            && tbl.x_axis.is_some()
            && tbl.y_axis.is_some()
            && base_category != "[TIER 2] OEM Extended / Hidden Gem Discovery";
        let category = if is_tier1 {
            base_category
        } else {
            "[TIER 2] OEM Extended / Hidden Gem Discovery"
        };
        let tier_prefix = if is_tier1 { "[TIER 1]" } else { "[TIER 2]" };

        let (dtype, endian) = match tbl.data_format {
            crate::zero_xdf_scan::MapDataBits::Bits8 => (DType::U8, Endian::Big),
            crate::zero_xdf_scan::MapDataBits::Bits16(
                crate::zero_xdf_scan::Endianness::LittleEndian,
            ) => (DType::U16, Endian::Little),
            crate::zero_xdf_scan::MapDataBits::Bits16(
                crate::zero_xdf_scan::Endianness::BigEndian,
            ) => (DType::U16, Endian::Big),
            crate::zero_xdf_scan::MapDataBits::Bits32(
                crate::zero_xdf_scan::Endianness::LittleEndian,
            ) => (DType::U32, Endian::Little),
            crate::zero_xdf_scan::MapDataBits::Bits32(
                crate::zero_xdf_scan::Endianness::BigEndian,
            ) => (DType::U32, Endian::Big),
        };

        defs.maps.push(MapDef {
            id: format!("zero_tbl_{i}_{:x}", tbl.z_address),
            name: format!(
                "{} {} (0x{:06X} - {}x{})",
                tier_prefix, type_str, tbl.z_address, tbl.rows, tbl.cols
            ),
            category: category.to_string(),
            address: tbl.z_address,
            rows: tbl.rows.max(1),
            cols: tbl.cols.max(1),
            dtype,
            endian,
            scaling: Scaling {
                equation: "X".to_string(),
                unit: String::new(),
                decimals: 0,
            },
            x_axis: Some(zero_xdf_axis_to_def(tbl.x_axis.as_ref(), tbl.cols.max(1))),
            y_axis: Some(zero_xdf_axis_to_def(tbl.y_axis.as_ref(), tbl.rows.max(1))),
            description: format!(
                "Smoothness: {:.3}, Confidence: {:.1}%",
                tbl.smoothness,
                tbl.confidence_score * 100.0
            ),
            unique_id: Some(format!("0x{:04X}", 0x2000 + i)),
            kind: MapKind::Table,
            origin: Some("zero_xdf".to_string()),
            ..Default::default()
        });
    }

    defs
}

/// Serializes Zero-XDF discovered tables and limiters into a standard XDF 1.70 document
/// via the unified [`export_xdf_definitions`] serializer.
pub fn export_xdf_xml(
    title_header: &str,
    tables: &[crate::zero_xdf_scan::DiscoveredFullTable],
    limiters: &[crate::limiter_scan::DiscoveredLimiter],
) -> String {
    let defs = zero_xdf_to_definitions(title_header, tables, limiters);
    export_xdf_definitions(&defs, title_header)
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
        if is_signed {
            DType::I32
        } else {
            DType::U32
        }
    } else if bits >= 16 {
        if is_signed {
            DType::I16
        } else {
            DType::U16
        }
    } else if is_signed {
        DType::I8
    } else {
        DType::U8
    }
}

fn blind_axis_to_def(ax: &BlindAxis) -> AxisDef {
    let dtype = if ax.is_16bit { DType::U16 } else { DType::U8 };
    let endian = if ax.little_endian {
        Endian::Little
    } else {
        Endian::Big
    };
    let eq = if ax.suggested_equation.trim().is_empty() {
        "X".to_string()
    } else {
        ax.suggested_equation.clone()
    };
    let values = if ax.suggested_values.len() == ax.points {
        ax.suggested_values.clone()
    } else {
        ax.values.clone()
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
        values,
        raw_values: ax.values.clone(),
        source: AxisSource::External,
        provenance: kivi_defs::model::AxisProvenance::Inferred,
        state_reason: Some(
            "Heuristically inferred axis from blind scan; verify against ECU definition"
                .to_string(),
        ),
        ..Default::default()
    }
}

fn blind_entry_to_map_def(idx: usize, entry: &BlindV3TableEntry) -> MapDef {
    let t = &entry.table;
    let dtype = blind_table_dtype(t.cell_bits, t.is_signed, t.is_float);
    let endian = if t.little_endian {
        Endian::Little
    } else {
        Endian::Big
    };
    let is_column_major = entry
        .canonical_identity
        .as_ref()
        .map(|c| c.is_column_major)
        .or_else(|| entry.structure_diagnostics.as_ref().map(|d| d.is_column_major))
        .unwrap_or(false);
    let addr_hex = format!("0x{:06X}", t.address);

    let (name, category, scaling) = if let Some(cls) = entry.classification.as_ref().filter(|c| {
        crate::map_classifier::is_accepted_classification(c) && c.category != "Unused & Flat"
    }) {
        let clean_role: std::borrow::Cow<'_, str> = if cls.role_name.contains("  ") {
            std::borrow::Cow::Owned(cls.role_name.split_whitespace().collect::<Vec<_>>().join(" "))
        } else {
            std::borrow::Cow::Borrowed(cls.role_name.trim())
        };
        let display_name = entry
            .normalized_label
            .as_ref()
            .filter(|l| l.user_reviewed_label.is_some())
            .map(|l| l.normalized_display_name.clone())
            .unwrap_or_else(|| format!("{clean_role} ({addr_hex})"));
        let folder_cat = if cls.specificity_tier == SpecificityTier::GenericFallback {
            let norm = normalize_category_name(&cls.category);
            if norm == "Unknown / Unclassified" {
                "Auto-Detected / Unknown".to_string()
            } else {
                format!("Auto-Detected / Suspected / {norm}")
            }
        } else {
            entry
                .normalized_label
                .as_ref()
                .map(|l| l.folder_group.clone())
                .unwrap_or_else(|| {
                    let norm = normalize_category_name(&cls.category);
                    if norm == "Unknown / Unclassified" {
                        "Auto-Detected / Unknown".to_string()
                    } else {
                        format!("Auto-Detected / {norm}")
                    }
                })
        };
        (
            display_name,
            folder_cat,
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
        let cat = if t.is_flat {
            "Auto-Detected / Unused & Flat".to_string()
        } else if t.is_curve || t.rows <= 1 {
            "Auto-Detected / Unclassified / 1D Curves".to_string()
        } else {
            "Auto-Detected / Unclassified / 2D Tables".to_string()
        };
        let fallback_name = entry
            .normalized_label
            .as_ref()
            .filter(|l| !l.normalized_display_name.is_empty())
            .map(|l| l.normalized_display_name.clone())
            .unwrap_or_else(|| t.label.clone());
        (
            fallback_name,
            cat,
            Scaling {
                equation: eq,
                unit: t.suggested_scaling.unit.clone(),
                decimals: t.suggested_scaling.decimals,
            },
        )
    };

    let stable_id = crate::map_identity::canonical_workspace_map_id(
        t.address,
        t.rows.max(1),
        t.cols.max(1),
        t.cell_bits,
        t.is_signed,
        t.is_float,
        t.little_endian,
        is_column_major,
        t.major_stride_bits,
        t.minor_stride_bits,
    );

    MapDef {
        id: stable_id,
        name,
        category,
        address: t.address,
        rows: t.rows.max(1),
        cols: t.cols.max(1),
        dtype,
        endian,
        column_major: is_column_major,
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
    }
}

fn append_limiters_and_checksums(
    defs: &mut Definitions,
    limiters: &[&BlindV3Limiter],
    checksums: &[BlindXdfExportChecksum],
) {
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
            id: format!("blind_v3_lim_{:06x}", lim.address),
            name: format!("{} (0x{:06X})", lim.limiter_type, lim.address),
            category: "Auto-Detected / Limiters & Protection".to_string(),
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
            origin: Some("blind_v3".to_string()),
            ..Default::default()
        });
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

    defs.maps
        .extend(entries.iter().enumerate().map(|(idx, e)| blind_entry_to_map_def(idx, e)));

    let lim_refs: Vec<&BlindV3Limiter> = limiters.iter().collect();
    append_limiters_and_checksums(&mut defs, &lim_refs, checksums);

    let mut flag_idx = 0usize;
    for tbl in dtc_tables {
        let Some(sw_off) = tbl.switch_table_offset else {
            continue;
        };
        for entry in tbl.entries.iter().take(32) {
            let sw_addr = sw_off + entry.index;
            defs.flags.push(FlagDef {
                id: format!("blind_v3_dtc_{:06x}", sw_addr),
                name: format!("DTC {} Switch (0x{:06X})", entry.formatted_code, sw_addr),
                category: "Auto-Detected / Diagnostics & DTC".to_string(),
                address: sw_addr,
                dtype: DType::U8,
                endian: Endian::Little,
                mask: 0xFF,
                unique_id: Some(format!("0x{:X}", 0xB00 + flag_idx)),
                origin: Some("blind_v3".to_string()),
                ..Default::default()
            });
            flag_idx += 1;
        }
    }

    defs
}

/// Ranks two duplicate candidates so the same twin survives on every path.
///
/// Must stay byte-for-byte equivalent to `computeEntryRank` in
/// `src/components/modals/calibrationWorkbenchController.ts`: a `not_generic`
/// bonus is only earned by an *accepted* classification, otherwise a
/// `conflict`/`ambiguous` family-tier rule would outrank an accepted generic
/// one and the two UI paths would keep different addresses.
fn entry_rank_key(idx: usize, e: &BlindV3TableEntry) -> (u8, u8, usize, u64, usize) {
    let accepted = e
        .classification
        .as_ref()
        .is_some_and(crate::map_classifier::is_accepted_classification) as u8;
    let not_generic = (accepted == 1
        && e.classification
            .as_ref()
            .is_some_and(|c| c.specificity_tier != SpecificityTier::GenericFallback)) as u8;
    let cells = e.table.rows.max(1).saturating_mul(e.table.cols.max(1));
    let q = if e.table.quality_score.is_finite() {
        (e.table.quality_score.max(0.0) * 1000.0).trunc() as u64
    } else {
        0
    };
    (not_generic, accepted, cells, q, usize::MAX - idx)
}

/// Recovers the candidate index encoded in [`entry_rank_key`]'s last field.
fn idx_from_rank(rank: &(u8, u8, usize, u64, usize)) -> usize {
    usize::MAX - rank.4
}

/// Picks which canonical keys lose to a better-ranked neighbour.
///
/// Pure and edge-list driven so the transitive- and self-edge behaviour can be
/// tested without a full [`BlindAutoCoreReport`]. Candidates are visited
/// best-rank-first; once a key is suppressed it is skipped and cannot suppress
/// anything else, so `A > B > C` keeps `A` and `C`. Self-edges are ignored so
/// a shared key does not suppress itself; the emission pass retains only the
/// single best-ranked index for each canonical key. Keys absent from
/// `rank_by_key` (already filtered as unclean) never participate.
fn greedy_suppressed<'a, I>(
    rank_by_key: &HashMap<&'a str, (u8, u8, usize, u64, usize)>,
    edges: I,
) -> HashSet<&'a str>
where
    I: IntoIterator<Item = (&'a str, &'a str)>,
{
    let mut neighbours: HashMap<&'a str, Vec<&'a str>> = HashMap::new();
    for (left, right) in edges {
        if left == right {
            continue;
        }
        if !rank_by_key.contains_key(left) || !rank_by_key.contains_key(right) {
            continue;
        }
        neighbours.entry(left).or_default().push(right);
        neighbours.entry(right).or_default().push(left);
    }
    let mut order: Vec<&'a str> = rank_by_key.keys().copied().collect();
    order.sort_by(|a, b| {
        rank_by_key[*b]
            .cmp(&rank_by_key[*a])
            .then_with(|| idx_from_rank(&rank_by_key[*a]).cmp(&idx_from_rank(&rank_by_key[*b])))
    });
    let mut suppressed: HashSet<&'a str> = HashSet::new();
    for key in order {
        if suppressed.contains(key) {
            continue;
        }
        if let Some(list) = neighbours.get(key) {
            for n in list {
                if *n != key {
                    suppressed.insert(*n);
                }
            }
        }
    }
    suppressed
}

/// Converts a Blind Auto V3 report into a noise-filtered workspace [`Definitions`] pack:
/// drops contradicted/bitfield/overlapping duplicates and summarizes DTC switch banks
/// so Map Explorer stays lean and responsive.
pub fn blind_v3_core_to_workspace_definitions(
    title_header: &str,
    core: &BlindAutoCoreReport,
    checksums: &[BlindXdfExportChecksum],
) -> Definitions {
    let mut defs = Definitions::default();
    defs.header.title = title_header.to_string();
    defs.header.author = "kiviTuner Blind Auto V3".to_string();

    // Clean filtering happens *before* rank/suppression. Ranking an unclean
    // candidate (flat, contradicted, conflicted, bitfield, erased) lets it
    // suppress a clean twin, and then the unclean one is dropped too — both
    // copies vanish. Filtering first keeps the comparison set clean.
    let is_clean = |e: &BlindV3TableEntry| -> bool {
        if e.table.is_flat {
            return false;
        }
        if e
            .confirmation
            .as_ref()
            .is_some_and(|c| c.outcome == MapConfirmationOutcome::Contradicted)
        {
            return false;
        }
        if e.classification.as_ref().is_some_and(|c| {
            c.status == ClassificationStatus::Conflict
                || c.rule_id == "M9_STRUCTURAL_AMBIGUITY_OR_BITFIELD"
        }) {
            return false;
        }
        if e.structure_diagnostics
            .as_ref()
            .is_some_and(|d| d.packed_bitfield_suspected || d.has_high_erasure_fraction)
        {
            return false;
        }
        // M9 is written to the confirmation layer, not the classification one.
        if e.confirmation
            .as_ref()
            .is_some_and(|c| c.decision_rule_id == "M9_STRUCTURAL_AMBIGUITY_OR_BITFIELD")
        {
            return false;
        }
        true
    };

    let mut rank_by_key: HashMap<&str, (u8, u8, usize, u64, usize)> =
        HashMap::with_capacity(core.tables.len());
    for (idx, e) in core.tables.iter().enumerate() {
        if !is_clean(e) {
            continue;
        }
        let Some(ref cid) = e.canonical_identity else {
            continue;
        };
        let rank = entry_rank_key(idx, e);
        // A canonical key may be shared by exact duplicates. Keep the strongest
        // rank for that key, otherwise a weaker twin would decide the outcome.
        rank_by_key
            .entry(cid.canonical_key.as_str())
            .and_modify(|existing| {
                if rank > *existing {
                    *existing = rank;
                }
            })
            .or_insert(rank);
    }

    // Greedy descending-rank suppression. Walking best-first means a candidate
    // already beaten by a stronger one can no longer eliminate a third: with
    // `A > B > C`, `A` overlaps `B` and `B` overlaps `C`, `B` is gone before it
    // can take `C` down. Self-edges (`left == right`, emitted when two exact
    // duplicates share a canonical key) are skipped — suppressing that key
    // would erase every copy.
    let suppressed = greedy_suppressed(
        &rank_by_key,
        core.relationships
            .iter()
            .filter(|rel| {
                matches!(
                    rel.relationship,
                    MapRelationshipKind::ExactDuplicate
                        | MapRelationshipKind::SameAddressDifferentLayout
                        | MapRelationshipKind::PossibleAlias
                        | MapRelationshipKind::OverlappingCandidate
                )
            })
            .map(|rel| (rel.left_key.as_str(), rel.right_key.as_str())),
    );

    let mut map_idx = 0usize;
    for (idx, entry) in core.tables.iter().enumerate() {
        if !is_clean(entry) {
            continue;
        }
        if let Some(ref cid) = entry.canonical_identity {
            let key = cid.canonical_key.as_str();
            if suppressed.contains(key) {
                continue;
            }
            // Collapse exact duplicates sharing one canonical key to the single
            // highest-ranked index (mirrors `filterCleanBlindEntriesForWorkspace`).
            if rank_by_key.get(key).is_some_and(|best| idx_from_rank(best) != idx) {
                continue;
            }
        }
        defs.maps.push(blind_entry_to_map_def(map_idx, entry));
        map_idx += 1;
    }

    let mut seen_lim_addrs = HashSet::new();
    let mut kept_limiters = Vec::new();
    for lim in &core.limiters {
        if !(5_000.0..=18_500.0).contains(&lim.converted_rpm) {
            continue;
        }
        if seen_lim_addrs.insert(lim.address) {
            kept_limiters.push(lim);
            if kept_limiters.len() >= 32 {
                break;
            }
        }
    }
    append_limiters_and_checksums(&mut defs, &kept_limiters, checksums);

    let mut seen_sw_banks = HashSet::new();
    let mut bank_count = 0usize;
    for tbl in &core.dtc_tables {
        let Some(sw_off) = tbl.switch_table_offset else {
            continue;
        };
        if !seen_sw_banks.insert(sw_off) {
            continue;
        }
        let len = tbl.entries.len().clamp(1, 64);
        let first_code = tbl
            .entries
            .first()
            .map(|e| e.formatted_code.as_str())
            .unwrap_or("DTC");
        let last_code = tbl
            .entries
            .get(len - 1)
            .map(|e| e.formatted_code.as_str())
            .unwrap_or(first_code);
        defs.maps.push(MapDef {
            id: crate::map_identity::canonical_workspace_map_id(
                sw_off,
                1,
                len,
                8,
                false,
                false,
                !tbl.big_endian,
                false,
                0,
                0,
            ),
            name: format!("DTC Switch Bank ({first_code}..{last_code}) (0x{sw_off:06X})"),
            category: "Auto-Detected / Diagnostics & DTC".to_string(),
            address: sw_off,
            rows: 1,
            cols: len,
            dtype: DType::U8,
            endian: if tbl.big_endian { Endian::Big } else { Endian::Little },
            scaling: Scaling {
                equation: "X".to_string(),
                unit: "sw".to_string(),
                decimals: 0,
            },
            description: format!("Blind V3 DTC switch array ({} entries)", tbl.entry_count),
            unique_id: Some(format!("0x{:X}", 0xB00 + bank_count)),
            kind: MapKind::Table,
            origin: Some("blind_v3".to_string()),
            ..Default::default()
        });
        bank_count += 1;
        if bank_count >= 16 {
            break;
        }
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
                ..Default::default()
            }),
            confirmation: None,
            structure_diagnostics: None,
            canonical_identity: None,
            normalized_label: None,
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
        assert!(parsed.maps[0]
            .name
            .contains("Suspected Ignition / Spark Advance"));
        assert_eq!(parsed.maps[0].scaling.equation, "X * 0.75");
        assert_eq!(parsed.maps[0].scaling.unit, "deg");
        let x_ax = parsed.maps[0].x_axis.as_ref().unwrap();
        assert_eq!(x_ax.address, 0x1100);
        assert_eq!(x_ax.provenance, kivi_defs::model::AxisProvenance::Inferred);
        assert!(!x_ax.is_rom_readable());
        assert!(!x_ax.is_rom_editable());
        assert_eq!(parsed.constants.len(), 1);
        assert_eq!(parsed.flags.len(), 1);
        assert_eq!(parsed.checksums.len(), 1);
    }

    #[test]
    fn zero_xdf_export_delegates_to_unified_serializer_preserving_inferred_provenance() {
        use crate::zero_xdf_scan::{
            DiscoveredAxis, DiscoveredFullTable, Endianness, MapDataBits, SemanticMapType,
        };
        let tables = vec![DiscoveredFullTable {
            z_address: 0x3000,
            rows: 3,
            cols: 4,
            data_format: MapDataBits::Bits16(Endianness::LittleEndian),
            semantic_type: SemanticMapType::FuelAirChargeVE,
            confidence_score: 0.91,
            smoothness: 0.1,
            x_axis: Some(DiscoveredAxis {
                address: 0x2000,
                points_count: 4,
                is_16bit: true,
                endianness: Endianness::LittleEndian,
                estimated_unit: "RPM & Load".to_string(),
                min_val: 1000.0,
                max_val: 4000.0,
                values: vec![1000.0, 2000.0, 3000.0, 4000.0],
            }),
            y_axis: None,
            sample_matrix: vec![vec![1.0; 4]; 3],
        }];
        let xml = export_xdf_xml("Zero <Scan> & Test", &tables, &[]);
        assert!(xml.contains("Zero &lt;Scan&gt; &amp; Test"));
        assert!(xml.contains("<KIVIMETA provenance=\"inferred\" />"));
        assert!(xml.contains("<KIVIMETA provenance=\"virtual\" />"));
        let parsed = parse_xdf_full(&xml).expect("parse zero_xdf export");
        assert_eq!(parsed.maps.len(), 1);
        let x = parsed.maps[0].x_axis.as_ref().unwrap();
        assert_eq!(x.provenance, AxisProvenance::Inferred);
        assert_eq!(x.address, 0x2000);
        assert_eq!(x.scaling.unit, "RPM & Load");
        assert!(!x.is_rom_readable());
        assert!(!x.is_rom_editable());
        let y = parsed.maps[0].y_axis.as_ref().unwrap();
        assert_eq!(y.provenance, AxisProvenance::Virtual);
        assert!(!y.is_rom_editable());
    }

    #[test]
    fn blind_v3_workspace_definitions_filters_noise_compacts_dtcs_and_routes_suspected() {
        let mut rom = vec![0xFFu8; 0x8000];
        for r in 0..8usize {
            for c in 0..8usize {
                let v = (1000 + r * 90 + c * 60) as u16;
                let off = 0x1000 + (r * 8 + c) * 2;
                rom[off..off + 2].copy_from_slice(&v.to_le_bytes());
            }
        }
        for c in 0..8usize {
            let ax = (5632 + c * 1280) as u16;
            let off = 0x0FF0 + c * 2;
            rom[off..off + 2].copy_from_slice(&ax.to_le_bytes());
        }

        let mut report = crate::blind_v3::discover_blind_v3(
            &rom,
            &crate::blind_v3::BlindV3ScanOptions::default(),
        );
        if let Some(first) = report.tables.first_mut() {
            first.table.x_axis = Some(BlindAxis {
                address: 0x0FF0,
                points: 8,
                is_16bit: true,
                little_endian: true,
                values: (0..8).map(|i| (5632 + i * 1280) as f64).collect(),
                suggested_name: "RPM".to_string(),
                suggested_unit: "RPM".to_string(),
                suggested_equation: "X/2.56".to_string(),
                suggested_decimals: 0,
                suggested_values: (0..8).map(|i| ((5632 + i * 1280) as f64 / 2.56).round()).collect(),
            });
            first.classification = Some(MapClassification {
                rule_id: "gen_fuel".to_string(),
                group_name: "Generic".to_string(),
                role_name: "Suspected Fuel Map".to_string(),
                category: "Fuel & Injection".to_string(),
                unit: "ms".to_string(),
                equation: "X * 0.001".to_string(),
                factor: 0.001,
                offset: 0.0,
                decimals: 3,
                is_proposal: true,
                status: ClassificationStatus::Matched,
                specificity_tier: SpecificityTier::GenericFallback,
                ..Default::default()
            });
        }
        report.dtc_tables.push(DtcTableCandidate {
            code_table_offset: 0x2000,
            big_endian: true,
            entry_count: 16,
            switch_table_offset: Some(0x2100),
            entries: (0..16)
                .map(|i| DtcCodeEntry {
                    index: i,
                    raw_code: 0x0420 + i as u16,
                    formatted_code: format!("P04{:02X}", 0x20 + i),
                    switch_value: Some(1),
                })
                .collect(),
        });

        let defs = blind_v3_core_to_workspace_definitions("Workspace", &report, &[]);
        assert!(defs.flags.is_empty(), "workspace load should compact DTC flags into switch banks");
        assert!(
            defs.maps.iter().any(|m| m.category == "Auto-Detected / Suspected / Fuel & Injection"),
            "GenericFallback map should keep domain under Suspected folder"
        );
        let bank = defs
            .maps
            .iter()
            .find(|m| m.category == "Auto-Detected / Diagnostics & DTC")
            .expect("compacted DTC switch bank");
        assert_eq!((bank.rows, bank.cols), (1, 16));
        let first_ax = defs.maps[0].x_axis.as_ref().unwrap();
        assert_eq!(first_ax.values[0], 2200.0);
        assert_eq!(first_ax.raw_values[0], 5632.0);
    }

    fn rank_classification(
        status: ClassificationStatus,
        tier: SpecificityTier,
    ) -> MapClassification {
        MapClassification {
            rule_id: "rank_test".to_string(),
            group_name: "Rank".to_string(),
            role_name: "Rank Test".to_string(),
            category: "Fuel & Injection".to_string(),
            is_proposal: true,
            status,
            specificity_tier: tier,
            ..Default::default()
        }
    }

    fn rank_entry(
        address: usize,
        cells: usize,
        cls: MapClassification,
        quality: f64,
    ) -> BlindV3TableEntry {
        BlindV3TableEntry {
            table: crate::blind_automap::BlindTable {
                address,
                rows: cells,
                cols: 1,
                cell_bits: 16,
                little_endian: true,
                major_stride_bits: 0,
                minor_stride_bits: 0,
                raw_min: 0.0,
                raw_max: 100.0,
                matrix: Vec::new(),
                x_axis: None,
                y_axis: None,
                suggested_scaling: SuggestedScaling {
                    equation: "X".to_string(),
                    unit: String::new(),
                    decimals: 0,
                    rationale: "rank parity test".to_string(),
                },
                label: "rank".to_string(),
                detector_source: "test".to_string(),
                quality_score: quality,
                is_flat: false,
                is_signed: false,
                is_float: false,
                is_curve: false,
            },
            classification: Some(cls),
            confirmation: None,
            structure_diagnostics: None,
            canonical_identity: None,
            normalized_label: None,
        }
    }

    #[test]
    fn entry_rank_matches_typescript_compute_entry_rank() {
        // `not_generic` is only earned by an accepted classification, so an
        // ambiguous family-tier rule can never outrank an accepted generic one.
        // Kept in lockstep with `computeEntryRank` in
        // `src/components/modals/calibrationWorkbenchController.ts`.
        let ambiguous_family = rank_entry(
            0x1000,
            64,
            rank_classification(ClassificationStatus::Ambiguous, SpecificityTier::EcuFamily),
            10.0,
        );
        let accepted_generic = rank_entry(
            0x2000,
            64,
            rank_classification(ClassificationStatus::Matched, SpecificityTier::GenericFallback),
            10.0,
        );
        assert!(
            entry_rank_key(0, &accepted_generic) > entry_rank_key(1, &ambiguous_family),
            "accepted generic must outrank ambiguous family-tier (TS parity)"
        );

        // A generic-fallback twin must never beat a specific one at equal shape.
        let accepted_specific = rank_entry(
            0x3000,
            64,
            rank_classification(ClassificationStatus::Matched, SpecificityTier::EcuFamily),
            10.0,
        );
        assert!(
            entry_rank_key(0, &accepted_specific) > entry_rank_key(0, &accepted_generic),
            "specific accepted rule must outrank generic accepted rule"
        );

        // `not_generic` alone is not enough: shape/quality break ties after it.
        let small_specific = rank_entry(
            0x4000,
            4,
            rank_classification(ClassificationStatus::Matched, SpecificityTier::EcuFamily),
            10.0,
        );
        let big_generic = rank_entry(
            0x5000,
            256,
            rank_classification(ClassificationStatus::Matched, SpecificityTier::GenericFallback),
            10.0,
        );
        assert!(
            entry_rank_key(0, &small_specific) > entry_rank_key(0, &big_generic),
            "specificity outranks cell count"
        );
    }

    fn rank(v0: u8, v1: u8, cells: usize, q: u64, idx: usize) -> (u8, u8, usize, u64, usize) {
        (v0, v1, cells, q, usize::MAX - idx)
    }

    #[test]
    fn greedy_suppression_ignores_self_edges() {
        // Two exact duplicates share canonical key K -> edge (K, K). Suppressing
        // K would erase every copy, so the key must survive.
        let mut ranks: HashMap<&str, (u8, u8, usize, u64, usize)> = HashMap::new();
        ranks.insert("K", rank(1, 1, 64, 1000, 0));
        let suppressed = greedy_suppressed(&ranks, vec![("K", "K")]);
        assert!(!suppressed.contains("K"), "shared-key self edge must not self-suppress");
    }

    #[test]
    fn greedy_suppression_is_transitive_safe() {
        // A > B > C; A overlaps B, B overlaps C, A disjoint from C.
        let mut ranks: HashMap<&str, (u8, u8, usize, u64, usize)> = HashMap::new();
        ranks.insert("A", rank(1, 1, 16, 1000, 0));
        ranks.insert("B", rank(1, 1, 8, 1000, 1));
        ranks.insert("C", rank(1, 1, 4, 1000, 2));
        let suppressed = greedy_suppressed(&ranks, vec![("A", "B"), ("B", "C")]);
        assert!(suppressed.contains("B"), "weaker B loses to A");
        assert!(!suppressed.contains("A"));
        assert!(!suppressed.contains("C"), "beaten B must not also kill C");
    }

    #[test]
    fn greedy_suppression_skips_unranked_neighbours() {
        // An unclean candidate is absent from `rank_by_key`; its edge must not
        // drag down a clean neighbour.
        let mut ranks: HashMap<&str, (u8, u8, usize, u64, usize)> = HashMap::new();
        ranks.insert("C", rank(1, 1, 4, 1000, 0));
        let suppressed = greedy_suppressed(&ranks, vec![("U", "C")]);
        assert!(suppressed.is_empty(), "unranked U cannot suppress C");
    }

    #[test]
    fn exact_duplicate_canonical_keys_collapse_to_single_winner() {
        let rom = vec![0x2Au8; 0x2000];
        let mut weaker = rank_entry(
            0x400,
            64,
            rank_classification(ClassificationStatus::Matched, SpecificityTier::GenericFallback),
            0.50,
        );
        let mut stronger = rank_entry(
            0x400,
            64,
            rank_classification(ClassificationStatus::Matched, SpecificityTier::EcuFamily),
            0.85,
        );
        if let Some(ref mut c) = weaker.classification {
            c.role_name = "Weaker Twin Role".to_string();
        }
        if let Some(ref mut c) = stronger.classification {
            c.role_name = "Stronger Twin Role".to_string();
        }
        stronger.table.label = "Stronger Twin".to_string();
        weaker.table.label = "Weaker Twin".to_string();
        let id = crate::map_identity::build_canonical_map_identity(
            &rom,
            None,
            None,
            None,
            None,
            &weaker.table,
            false,
            weaker.classification.as_ref(),
        );
        weaker.canonical_identity = Some(id.clone());
        stronger.canonical_identity = Some(id.clone());

        let core = crate::blind_v3::BlindAutoCoreReport {
            priors: crate::blind_v3::BlindV3Priors {
                fingerprint: crate::ecu_fingerprint::EcuFingerprint {
                    manufacturer: "Test".to_string(),
                    family: "Test".to_string(),
                    variant: None,
                    cal_ids: Vec::new(),
                    hw_numbers: Vec::new(),
                    sw_numbers: Vec::new(),
                    part_numbers: Vec::new(),
                    confidence: 0.5,
                    evidence: Vec::new(),
                    identity_status: crate::ecu_fingerprint::EcuIdentityStatus::Unknown,
                    secondary_part_numbers: Vec::new(),
                    conflicts: Vec::new(),
                },
                arch: crate::code_xref::CpuArch::None,
                inferred_flash_base: 0,
                code_xref_count: 0,
                is_bike: false,
                prefer_little_endian: true,
                preferred_include_8bit: false,
                preferred_include_32bit: false,
                preferred_shapes: Vec::new(),
            },
            tables: vec![weaker, stronger],
            classified_count: 2,
            limiters: Vec::new(),
            dtc_tables: Vec::new(),
            rulepack: crate::rule_distiller::RulepackSummary {
                total_groups: 0,
                total_rules: 0,
                bundled_v3_rules: 0,
                custom_rules: 0,
                starter_rules: 0,
                group_names: Vec::new(),
                custom_rules_error: None,
            },
            mcu_assessment: None,
            confirmation_summary: None,
            relationships: vec![crate::map_identity::classify_candidate_pair(
                &id, None, &id, None,
            )],
            duplicate_summary: None,
        };

        let defs = blind_v3_core_to_workspace_definitions("Dup Test", &core, &[]);
        assert_eq!(defs.maps.len(), 1, "exact duplicate canonical keys must collapse to 1 survivor");
        assert!(
            defs.maps[0].name.contains("Stronger Twin Role"),
            "stronger twin must win: got {}",
            defs.maps[0].name
        );

        // NaN / truncation / zero-dim parity with TypeScript computeEntryRank
        let mut nan_zero = rank_entry(
            0x500,
            0,
            rank_classification(ClassificationStatus::Matched, SpecificityTier::EcuFamily),
            f64::NAN,
        );
        nan_zero.table.cols = 0;
        let rk = entry_rank_key(0, &nan_zero);
        assert_eq!(rk.2, 1, "0x0 cells must clamp to 1 like TS");
        assert_eq!(rk.3, 0, "NaN quality must map to 0 like TS");
    }

}
