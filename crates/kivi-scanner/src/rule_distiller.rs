//! Clean-room statistical rule distiller for Blind Auto V3.
//!
//! Extracts general structural, value-range, 3x3 extrema, axis-bound, and ECU-family
//! anchor classification rules from verified definition files (`XDF`, `A2L`, `DAMOS`,
//! `KP`, `INI`, `OLS`) plus ROM bytes, without copying proprietary titles or descriptions.

use crate::map_classifier::{
    classify_extrema_regions, AxisSelector, ClassificationProposal, ConditionGroup, ExtremaRegion,
    MapClassifierDb, MapCondition, MapRule, RuleGroup,
};
use crate::rule_distiller_taxonomy::{classify_map_semantic, sanitize_unit, RoleSpec};
pub use crate::rule_distiller_taxonomy::{
    a2l_to_definitions, damos_to_definitions, extract_linear_factor_offset, kp_to_definitions,
};
use kivi_core::xdf_primitives::decode_rom_raw_scalar;
use kivi_defs::expr::extract_raw_matrix_from_bytes;
use kivi_defs::model::{axis_element_byte_offset, AxisDef, Definitions};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleTier {
    Starter,
    BundledV3,
    UserCustom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DistillOptions {
    pub group_name: String,
    pub min_support: usize,
    pub base_priority: u32,
    pub include_curves: bool,
    pub include_generic_cross_family: bool,
    #[serde(default)]
    pub max_rules_per_group: Option<usize>,
}

impl Default for DistillOptions {
    fn default() -> Self {
        Self {
            group_name: "Custom Distilled Rules".to_string(),
            min_support: 1,
            base_priority: 230,
            include_curves: true,
            include_generic_cross_family: true,
            max_rules_per_group: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DistillReport {
    pub rules_generated: usize,
    pub maps_inspected: usize,
    pub maps_accepted: usize,
    pub skipped_flat: usize,
    pub skipped_unmapped_role: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RulepackSummary {
    pub total_groups: usize,
    pub total_rules: usize,
    pub bundled_v3_rules: usize,
    pub custom_rules: usize,
    pub starter_rules: usize,
    pub group_names: Vec<String>,
}

fn rom_contains_ascii_ci(rom: &[u8], needle: &str) -> bool {
    let n = needle.as_bytes();
    if n.is_empty() || n.len() > rom.len() {
        return false;
    }
    rom.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n))
}

fn detect_family_anchor(rom: Option<&[u8]>) -> Option<&'static str> {
    let bytes = rom?;
    const FAMILY_MARKERS: &[&str] = &[
        "32990-",
        "32920-",
        "38770",
        "BBP-",
        "EDC17",
        "MED17",
        "EDC16",
        "EDC15",
        "ME7.",
        "MS43",
        "MS41",
        "0261",
        "0281",
    ];
    FAMILY_MARKERS
        .iter()
        .copied()
        .find(|m| rom_contains_ascii_ci(bytes, m))
}

fn dim_bucket(n: usize) -> usize {
    match n {
        0..=1 => 1,
        2..=5 => 4,
        6..=10 => 8,
        11..=14 => 12,
        15..=20 => 16,
        21..=30 => 24,
        31..=42 => 36,
        _ => 48,
    }
}

fn decode_axis_endpoints(rom: &[u8], ax: &AxisDef) -> Option<(f64, f64)> {
    if ax.length < 2 || ax.address >= rom.len() {
        return None;
    }
    let off0 = axis_element_byte_offset(ax, 0);
    let off1 = axis_element_byte_offset(ax, ax.length - 1);
    let bsz = ax.dtype.byte_size();
    if off0.saturating_add(bsz) > rom.len() || off1.saturating_add(bsz) > rom.len() {
        return None;
    }
    let first = decode_rom_raw_scalar(rom, off0, ax.dtype, ax.endian).ok()?;
    let last = decode_rom_raw_scalar(rom, off1, ax.dtype, ax.endian).ok()?;
    if first.is_finite() && last.is_finite() && (last - first).abs() > 1e-6 {
        Some((first.min(last), first.max(last)))
    } else {
        None
    }
}

#[derive(Debug, Clone)]
struct MapObservation {
    source_idx: usize,
    anchor: Option<&'static str>,
    role: RoleSpec,
    is_curve: bool,
    cell_bits: u8,
    rows: usize,
    cols: usize,
    raw_min: Option<f64>,
    raw_max: Option<f64>,
    max_region: Option<ExtremaRegion>,
    x_bounds: Option<(f64, f64)>,
    y_bounds: Option<(f64, f64)>,
    factor: f64,
    offset: f64,
    unit: &'static str,
    decimals: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct ClusterKey {
    anchor: Option<&'static str>,
    role_key: &'static str,
    is_curve: bool,
    cell_bits: u8,
    row_bucket: usize,
    col_bucket: usize,
}

fn median_f64(mut vals: Vec<f64>) -> Option<f64> {
    if vals.is_empty() {
        return None;
    }
    vals.sort_by(|a, b| a.total_cmp(b));
    let mid = vals.len() / 2;
    if vals.len().is_multiple_of(2) {
        Some(0.5 * (vals[mid - 1] + vals[mid]))
    } else {
        Some(vals[mid])
    }
}

fn percentile_range(mut vals: Vec<f64>, lo_pct: f64, hi_pct: f64) -> Option<(f64, f64)> {
    if vals.is_empty() {
        return None;
    }
    vals.sort_by(|a, b| a.total_cmp(b));
    let lo_idx = ((vals.len() - 1) as f64 * lo_pct).floor() as usize;
    let hi_idx = ((vals.len() - 1) as f64 * hi_pct).ceil() as usize;
    Some((vals[lo_idx], vals[hi_idx.min(vals.len() - 1)]))
}

fn widen_range(lo: f64, hi: f64, rel_pad: f64, abs_pad: f64) -> (f64, f64) {
    let span = (hi - lo).abs();
    let pad = (span * rel_pad).max(lo.abs().max(hi.abs()) * 0.12).max(abs_pad);
    ((lo - pad * 0.5).floor(), (hi + pad * 0.5).ceil())
}

fn sanitize_rule_id(anchor: Option<&str>, key: &str, is_curve: bool, bits: u8, rb: usize, cb: usize) -> String {
    let tag = anchor
        .unwrap_or("generic")
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect::<String>()
        .trim_matches('_')
        .to_string();
    let dim_tag = if is_curve { "1d" } else { "2d" };
    format!("v3_{tag}_{key}_{dim_tag}_{bits}b_{rb}x{cb}")
}

fn build_cluster_rule(key: &ClusterKey, obs: &[&MapObservation], opts: &DistillOptions) -> MapRule {
    let sample = obs[0];
    let min_r = obs.iter().map(|o| o.rows).min().unwrap_or(1);
    let max_r = obs.iter().map(|o| o.rows).max().unwrap_or(1);
    let min_c = obs.iter().map(|o| o.cols).min().unwrap_or(4);
    let max_c = obs.iter().map(|o| o.cols).max().unwrap_or(4);

    let mut condition_groups = vec![
        ConditionGroup { any_of: vec![MapCondition::IsCurve(key.is_curve)] },
        ConditionGroup { any_of: vec![MapCondition::CellBits(vec![u16::from(key.cell_bits)])] },
        ConditionGroup {
            any_of: vec![MapCondition::Dimensions {
                min_rows: if key.is_curve { None } else { Some(min_r.saturating_sub((min_r / 5).max(1)).max(2)) },
                max_rows: if key.is_curve { None } else { Some(max_r + (max_r / 5).max(2)) },
                min_cols: Some(min_c.saturating_sub((min_c / 5).max(1)).max(4)),
                max_cols: Some(max_c + (max_c / 4).max(3)),
            }],
        },
    ];

    if let (Some((min_lo, min_hi)), Some((max_lo, max_hi))) = (
        percentile_range(obs.iter().filter_map(|o| o.raw_min).collect(), 0.05, 0.95),
        percentile_range(obs.iter().filter_map(|o| o.raw_max).collect(), 0.05, 0.95),
    ) {
        let (wl_min, wh_min) = widen_range(min_lo, min_hi, 0.20, 4.0);
        let (wl_max, wh_max) = widen_range(max_lo, max_hi, 0.25, 8.0);
        condition_groups.push(ConditionGroup {
            any_of: vec![MapCondition::RawRange {
                min_lo: Some(wl_min),
                min_hi: Some(wh_min.max(wl_min + 1.0)),
                max_lo: Some(wl_max.max(0.0)),
                max_hi: Some(wh_max.max(wl_max + 2.0)),
            }],
        });
    }

    if !key.is_curve {
        let mut mask = [false; 9];
        for o in obs {
            if let Some(reg) = o.max_region {
                mask[reg.index()] = true;
            }
        }
        let active = mask.iter().filter(|&&b| b).count();
        if (1..=5).contains(&active) {
            condition_groups.push(ConditionGroup {
                any_of: vec![MapCondition::MaxPositionMask(mask)],
            });
        }
    }

    let x_bounds: Vec<(f64, f64)> = obs.iter().filter_map(|o| o.x_bounds).collect();
    let y_bounds: Vec<(f64, f64)> = obs.iter().filter_map(|o| o.y_bounds).collect();
    if x_bounds.len() * 2 >= obs.len() && (!x_bounds.is_empty() || !y_bounds.is_empty()) {
        let mut axis_conds = Vec::new();
        if !x_bounds.is_empty() {
            let l_lo = x_bounds.iter().map(|b| b.1).fold(f64::INFINITY, f64::min);
            let l_hi = x_bounds.iter().map(|b| b.1).fold(f64::NEG_INFINITY, f64::max);
            let (last_min, last_max) = widen_range(l_lo, l_hi, 0.25, 20.0);
            axis_conds.push(MapCondition::AxisBounds {
                axis: AxisSelector::X,
                first_min: None,
                first_max: None,
                last_min: Some(last_min.max(0.0)),
                last_max: Some(last_max.max(last_min + 10.0)),
            });
        }
        if !y_bounds.is_empty() {
            let l_lo = y_bounds.iter().map(|b| b.1).fold(f64::INFINITY, f64::min);
            let l_hi = y_bounds.iter().map(|b| b.1).fold(f64::NEG_INFINITY, f64::max);
            let (last_min, last_max) = widen_range(l_lo, l_hi, 0.25, 20.0);
            axis_conds.push(MapCondition::AxisBounds {
                axis: AxisSelector::Y,
                first_min: None,
                first_max: None,
                last_min: Some(last_min.max(0.0)),
                last_max: Some(last_max.max(last_min + 10.0)),
            });
        }
        if !axis_conds.is_empty() {
            condition_groups.push(ConditionGroup { any_of: axis_conds });
        }
    }

    let non_id: Vec<&MapObservation> = obs
        .iter()
        .copied()
        .filter(|o| (o.factor - 1.0).abs() > 1e-6 || o.offset.abs() > 1e-6)
        .collect();
    let (factor, offset, unit, decimals) = if non_id.len() * 2 >= obs.len() && !non_id.is_empty() {
        let f = median_f64(non_id.iter().map(|o| o.factor).collect()).unwrap_or(1.0);
        let off = median_f64(non_id.iter().map(|o| o.offset).collect()).unwrap_or(0.0);
        (f, off, non_id[0].unit, non_id[0].decimals)
    } else {
        (1.0, 0.0, sample.unit, sample.decimals)
    };

    let support_bonus = (obs.len() as u32).min(12);
    let anchor_bonus = if key.anchor.is_some() { 18 } else { 0 };
    let priority = opts.base_priority + sample.role.priority_boost + support_bonus + anchor_bonus;
    let id = sanitize_rule_id(key.anchor, key.role_key, key.is_curve, key.cell_bits, key.row_bucket, key.col_bucket);
    let desc = match key.anchor {
        Some(a) => format!("Clean-room statistical rule for {} {} ({}-bit, {a})", if key.is_curve { "1D" } else { "2D" }, sample.role.role_name, key.cell_bits),
        None => format!("Clean-room cross-ECU rule for {} {} ({}-bit)", if key.is_curve { "1D" } else { "2D" }, sample.role.role_name, key.cell_bits),
    };

    MapRule {
        id,
        description: desc,
        condition_groups,
        proposal: ClassificationProposal {
            role_name: sample.role.role_name.to_string(),
            category: sample.role.category.to_string(),
            unit: unit.to_string(),
            factor,
            offset,
            decimals,
            priority,
        },
    }
}

pub fn distill_rules_from_definitions(
    sources: &[(&Definitions, Option<&[u8]>)],
    opts: &DistillOptions,
) -> (MapClassifierDb, DistillReport) {
    let mut obs = Vec::new();
    let mut report = DistillReport {
        rules_generated: 0,
        maps_inspected: 0,
        maps_accepted: 0,
        skipped_flat: 0,
        skipped_unmapped_role: 0,
    };

    for (src_idx, &(defs, rom_opt)) in sources.iter().enumerate() {
        let anchor = detect_family_anchor(rom_opt);
        for m in &defs.maps {
            if m.rows * m.cols < 4 || m.rows > 128 || m.cols > 128 {
                continue;
            }
            let is_curve = m.rows <= 1 || m.cols <= 1;
            if is_curve && !opts.include_curves {
                continue;
            }
            report.maps_inspected += 1;
            let Some(role) = classify_map_semantic(m) else {
                report.skipped_unmapped_role += 1;
                continue;
            };

            let (raw_min, raw_max, max_region, x_bounds, y_bounds) = if let Some(rom) = rom_opt {
                let Ok(matrix) = extract_raw_matrix_from_bytes(rom, m) else {
                    continue;
                };
                let mut r_min = f64::INFINITY;
                let mut r_max = f64::NEG_INFINITY;
                for row in &matrix {
                    for &v in row {
                        if v.is_finite() {
                            r_min = r_min.min(v);
                            r_max = r_max.max(v);
                        }
                    }
                }
                if !r_min.is_finite() || (r_max - r_min).abs() < 1e-6 {
                    report.skipped_flat += 1;
                    continue;
                }
                let (_, max_reg) = classify_extrema_regions(&matrix);
                let xb = m.x_axis.as_ref().and_then(|ax| decode_axis_endpoints(rom, ax));
                let yb = m.y_axis.as_ref().and_then(|ax| decode_axis_endpoints(rom, ax));
                (Some(r_min), Some(r_max), Some(max_reg), xb, yb)
            } else {
                (None, None, None, None, None)
            };

            let (eff_rows, eff_cols) = if is_curve {
                (1usize, m.rows.max(m.cols))
            } else {
                (m.rows, m.cols)
            };
            let bits = (m.dtype.byte_size() * 8) as u8;
            if !matches!(bits, 8 | 16 | 32) {
                continue;
            }
            let (factor, offset) = extract_linear_factor_offset(&m.scaling.equation);
            let unit = sanitize_unit(&m.scaling.unit, role.default_unit);
            let decimals = m.scaling.decimals.min(4).max(role.default_decimals);
            report.maps_accepted += 1;

            obs.push(MapObservation {
                source_idx: src_idx,
                anchor,
                role,
                is_curve,
                cell_bits: bits,
                rows: eff_rows,
                cols: eff_cols,
                raw_min,
                raw_max,
                max_region,
                x_bounds,
                y_bounds,
                factor,
                offset,
                unit,
                decimals,
            });
        }
    }

    let mut anchored_clusters: BTreeMap<ClusterKey, Vec<&MapObservation>> = BTreeMap::new();
    let mut generic_clusters: BTreeMap<ClusterKey, Vec<&MapObservation>> = BTreeMap::new();
    for o in &obs {
        let key = ClusterKey {
            anchor: o.anchor,
            role_key: o.role.key,
            is_curve: o.is_curve,
            cell_bits: o.cell_bits,
            row_bucket: dim_bucket(o.rows),
            col_bucket: dim_bucket(o.cols),
        };
        anchored_clusters.entry(key).or_default().push(o);
        if o.anchor.is_some() && opts.include_generic_cross_family {
            generic_clusters
                .entry(ClusterKey {
                    anchor: None,
                    role_key: o.role.key,
                    is_curve: o.is_curve,
                    cell_bits: o.cell_bits,
                    row_bucket: dim_bucket(o.rows),
                    col_bucket: dim_bucket(o.cols),
                })
                .or_default()
                .push(o);
        }
    }

    let min_sup = opts.min_support.max(1);
    let mut by_anchor: BTreeMap<Option<&'static str>, Vec<MapRule>> = BTreeMap::new();
    for (k, items) in anchored_clusters {
        if items.len() >= min_sup {
            by_anchor.entry(k.anchor).or_default().push(build_cluster_rule(&k, &items, opts));
        }
    }
    for (k, items) in generic_clusters {
        let src_count: BTreeSet<usize> = items.iter().map(|o| o.source_idx).collect();
        if items.len() >= min_sup.max(2) && (sources.len() == 1 || src_count.len() >= 2) {
            by_anchor.entry(None).or_default().push(build_cluster_rule(&k, &items, opts));
        }
    }

    let mut groups = Vec::new();
    for (anchor_opt, mut rules) in by_anchor {
        if rules.is_empty() {
            continue;
        }
        rules.sort_by(|a, b| b.proposal.priority.cmp(&a.proposal.priority).then(a.id.cmp(&b.id)));
        if let Some(cap) = opts.max_rules_per_group {
            let limit = if anchor_opt.is_none() { cap.saturating_mul(2) } else { cap };
            rules.truncate(limit);
        }
        report.rules_generated += rules.len();
        let (name, preconditions) = match anchor_opt {
            Some(a) => (
                format!("{} ({a})", opts.group_name),
                vec![ConditionGroup { any_of: vec![MapCondition::RomAsciiContains(a.to_string())] }],
            ),
            None => (opts.group_name.clone(), Vec::new()),
        };
        groups.push(RuleGroup { name, preconditions, rules });
    }

    (MapClassifierDb { schema_version: 1, groups }, report)
}

fn push_dedup_groups(dst: &mut Vec<RuleGroup>, src: &MapClassifierDb, seen: &mut BTreeSet<String>) {
    for grp in &src.groups {
        let rules: Vec<MapRule> = grp
            .rules
            .iter()
            .filter(|r| seen.insert(r.id.clone()))
            .cloned()
            .collect();
        if !rules.is_empty() {
            dst.push(RuleGroup {
                name: grp.name.clone(),
                preconditions: grp.preconditions.clone(),
                rules,
            });
        }
    }
}

pub fn merge_classifier_dbs(
    starter: &MapClassifierDb,
    bundled_v3: Option<&MapClassifierDb>,
    user_custom: Option<&MapClassifierDb>,
) -> MapClassifierDb {
    let mut seen = BTreeSet::new();
    let mut groups = Vec::new();
    if let Some(custom) = user_custom {
        push_dedup_groups(&mut groups, custom, &mut seen);
    }
    if let Some(bundled) = bundled_v3 {
        push_dedup_groups(&mut groups, bundled, &mut seen);
    }
    push_dedup_groups(&mut groups, starter, &mut seen);
    MapClassifierDb { schema_version: 1, groups }
}

pub fn load_merged_v3_db(custom_rules_json: Option<&str>) -> MapClassifierDb {
    let starter = MapClassifierDb::builtin_starter_db();
    let bundled = MapClassifierDb::builtin_v3_distilled_db();
    let custom = custom_rules_json
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| MapClassifierDb::from_json_str(s).ok());
    merge_classifier_dbs(&starter, Some(&bundled), custom.as_ref())
}

pub fn summarize_classifier_db(db: &MapClassifierDb) -> RulepackSummary {
    let mut bundled_v3_rules = 0usize;
    let mut custom_rules = 0usize;
    let mut starter_rules = 0usize;
    let mut group_names = Vec::new();
    for g in &db.groups {
        group_names.push(g.name.clone());
        let is_custom = g.name.starts_with("Custom");
        let is_v3 = g.name.contains("V3");
        for r in &g.rules {
            if is_custom || r.proposal.priority >= 220 {
                custom_rules += 1;
            } else if is_v3 || r.proposal.priority >= 140 {
                bundled_v3_rules += 1;
            } else {
                starter_rules += 1;
            }
        }
    }
    RulepackSummary {
        total_groups: db.groups.len(),
        total_rules: bundled_v3_rules + custom_rules + starter_rules,
        bundled_v3_rules,
        custom_rules,
        starter_rules,
        group_names,
    }
}

impl MapClassifierDb {
    pub fn builtin_v3_distilled_db() -> Self {
        Self::from_json_str(include_str!("../data/rulepack_v3_distilled.json")).unwrap_or(
            MapClassifierDb {
                schema_version: 1,
                groups: Vec::new(),
            },
        )
    }

    pub fn default_v3_db() -> Self {
        load_merged_v3_db(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blind_automap::{BlindAxis, BlindTable, SuggestedScaling};
    use crate::map_classifier::classify_blind_table;
    use kivi_core::types::{DType, Endian};
    use kivi_defs::model::{MapDef, MapKind, Scaling};

    fn sample_blind_table(address: usize, is_flat: bool, x_axis: Option<BlindAxis>) -> BlindTable {
        let matrix = if is_flat {
            vec![vec![0.0; 8]; 8]
        } else {
            (0..8)
                .map(|r| (0..8).map(|c| 80.0 + (r * 12 + c * 6) as f64).collect())
                .collect()
        };
        BlindTable {
            address,
            rows: 8,
            cols: 8,
            cell_bits: 16,
            little_endian: true,
            major_stride_bits: 0,
            minor_stride_bits: 0,
            raw_min: if is_flat { 0.0 } else { 80.0 },
            raw_max: if is_flat { 0.0 } else { 206.0 },
            matrix,
            x_axis,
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
            is_flat,
            quality_score: 0.9,
        }
    }

    fn synthetic_rom_with_maps() -> Vec<u8> {
        let mut rom = vec![0xFFu8; 0x2000];
        rom[0x10..0x1A].copy_from_slice(b"32990-TEST");
        for &base in &[0x200usize, 0x600usize] {
            for r in 0..8 {
                for c in 0..8 {
                    let val = 80u16 + (r * 12 + c * 6) as u16;
                    let off = base + (r * 8 + c) * 2;
                    rom[off..off + 2].copy_from_slice(&val.to_le_bytes());
                }
            }
        }
        for c in 0..8 {
            let rpm = 1000u16 + (c as u16) * 1500;
            let off = 0x400 + c * 2;
            rom[off..off + 2].copy_from_slice(&rpm.to_le_bytes());
        }
        rom
    }

    fn make_ign_map(name: &str, addr: usize) -> MapDef {
        MapDef {
            id: name.to_string(),
            name: name.to_string(),
            category: "Ignition (c) AcmeTuning https://example.com".to_string(),
            address: addr,
            rows: 8,
            cols: 8,
            dtype: DType::U16,
            endian: Endian::Little,
            scaling: Scaling { equation: "X * 0.5 - 10".to_string(), unit: "deg".to_string(), decimals: 1 },
            x_axis: Some(AxisDef { address: 0x400, length: 8, dtype: DType::U16, endian: Endian::Little, ..Default::default() }),
            kind: MapKind::Table,
            ..Default::default()
        }
    }

    #[test]
    fn distills_clean_room_rules_without_leaking_proprietary_strings() {
        let rom = synthetic_rom_with_maps();
        let defs = Definitions {
            maps: vec![
                make_ign_map("KFZW Secret Spark Map (c) Acme", 0x200),
                make_ign_map("Main Timing Acme Copyrighted", 0x600),
            ],
            ..Default::default()
        };
        let opts = DistillOptions {
            group_name: "Bundled V3 Distilled".to_string(),
            min_support: 2,
            base_priority: 155,
            include_curves: true,
            include_generic_cross_family: true,
            max_rules_per_group: None,
        };
        let (db, report) = distill_rules_from_definitions(&[(&defs, Some(&rom))], &opts);
        assert_eq!(report.maps_accepted, 2);
        assert!(report.rules_generated >= 1);
        let serialized = db.to_json_pretty().unwrap();
        assert!(!serialized.contains("Acme"));
        assert!(!serialized.contains("example.com"));
        assert!(!serialized.contains("Secret"));
        assert!(serialized.contains("Suspected Ignition / Spark Advance"));

        let cand = sample_blind_table(
            0x200,
            false,
            Some(BlindAxis {
                address: 0x400,
                points: 8,
                is_16bit: true,
                little_endian: true,
                values: vec![1000.0, 2500.0, 4000.0, 5500.0, 7000.0, 8500.0, 10000.0, 11500.0],
                suggested_name: "RPM".to_string(),
                suggested_unit: "RPM".to_string(),
                suggested_equation: "X".to_string(),
                suggested_decimals: 0,
                suggested_values: Vec::new(),
            }),
        );
        let cls = classify_blind_table(&cand, Some(&rom), &db).expect("rule should classify");
        assert_eq!(cls.role_name, "Suspected Ignition / Spark Advance");
        assert!((cls.factor - 0.5).abs() < 1e-6);
        assert!((cls.offset + 10.0).abs() < 1e-6);
    }

    #[test]
    fn merge_respects_user_over_bundled_over_starter_and_keeps_flat_filter() {
        let starter = MapClassifierDb::builtin_starter_db();
        let bundled = MapClassifierDb {
            schema_version: 1,
            groups: vec![RuleGroup {
                name: "Distilled ECU Rulepack V3".to_string(),
                preconditions: Vec::new(),
                rules: vec![MapRule {
                    id: "shared_rule".to_string(),
                    description: "Bundled".to_string(),
                    condition_groups: vec![ConditionGroup { any_of: vec![MapCondition::IsCurve(false)] }],
                    proposal: ClassificationProposal {
                        role_name: "Suspected Main Fuel Map".to_string(),
                        category: "Fuel & Injection".to_string(),
                        unit: "raw".to_string(),
                        factor: 1.0,
                        offset: 0.0,
                        decimals: 0,
                        priority: 150,
                    },
                }],
            }],
        };
        let custom = MapClassifierDb {
            schema_version: 1,
            groups: vec![RuleGroup {
                name: "Custom Distilled Rules".to_string(),
                preconditions: Vec::new(),
                rules: vec![MapRule {
                    id: "shared_rule".to_string(),
                    description: "Custom override".to_string(),
                    condition_groups: vec![ConditionGroup { any_of: vec![MapCondition::IsCurve(false)] }],
                    proposal: ClassificationProposal {
                        role_name: "Suspected Torque / Driver Wish Map".to_string(),
                        category: "Torque & Driveability".to_string(),
                        unit: "Nm".to_string(),
                        factor: 0.1,
                        offset: 0.0,
                        decimals: 1,
                        priority: 240,
                    },
                }],
            }],
        };
        let merged = merge_classifier_dbs(&starter, Some(&bundled), Some(&custom));
        let summary = summarize_classifier_db(&merged);
        assert_eq!(summary.custom_rules, 1);
        assert_eq!(summary.bundled_v3_rules, 0);
        assert!(summary.starter_rules >= 10);

        let tbl = sample_blind_table(0x100, false, None);
        let cls = classify_blind_table(&tbl, None, &merged).expect("custom overrides");
        assert_eq!(cls.role_name, "Suspected Torque / Driver Wish Map");

        let flat_cls = classify_blind_table(&sample_blind_table(0x100, true, None), None, &merged)
            .expect("flat filter preserved");
        assert_eq!(flat_cls.category, "Unused & Flat");
    }

    #[test]
    fn bundled_v3_rulepack_loads_with_clean_room_taxonomy() {
        let bundled = MapClassifierDb::builtin_v3_distilled_db();
        assert!(!bundled.groups.is_empty(), "bundled V3 rulepack should be non-empty");
        let serialized = bundled.to_json_pretty().unwrap();
        assert!(!serialized.contains("Copyright"));
        for g in &bundled.groups {
            for r in &g.rules {
                assert!(
                    r.proposal.role_name.starts_with("Suspected "),
                    "non-clean-room role_name: {}",
                    r.proposal.role_name
                );
            }
        }
        let default_db = MapClassifierDb::default_v3_db();
        let summary = summarize_classifier_db(&default_db);
        assert!(summary.bundled_v3_rules >= 50);
        assert!(summary.starter_rules >= 10);
    }
}
