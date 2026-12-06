//! Clean-room statistical rule distiller for Blind Auto V3.
//!
//! Extracts general structural, value-range, 3x3 extrema, axis-bound, and ECU-family
//! anchor classification rules from verified definition files (`XDF`, `A2L`, `DAMOS`,
//! `KP`, `INI`, `OLS`) plus ROM bytes, without copying proprietary titles or descriptions.

use crate::ecu_fingerprint::EcuIdentityStatus;
use crate::map_classifier::{
    classify_extrema_regions, reconciled_fingerprint_from_rom, validate_classifier_db,
    AxisDirectionKind, AxisSelector, ClassificationProposal, ConditionGroup, ExtremaRegion,
    IdentityRequirement, MapClassifierDb, MapCondition, MapRule, RuleGroup, SignatureMatchMode,
    SignatureSpec, SpecificityTier,
};
use crate::mcu_arch::{detect_mcu_arch, McuArch as HardwareMcuArch};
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_rules_error: Option<String>,
}

fn rom_contains_ascii_ci(rom: &[u8], needle: &str) -> bool {
    let n = needle.as_bytes();
    if n.is_empty() || n.len() > rom.len() {
        return false;
    }
    rom.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n))
}

#[derive(Debug, Clone)]
struct AnchorProfile {
    tag: &'static str,
    families: Vec<String>,
    exclusions: Vec<ConditionGroup>,
    expected_arch: Option<HardwareMcuArch>,
    rom_sizes: Vec<usize>,
    signature: Option<SignatureSpec>,
}

fn family_profile_for_name(fam: &str) -> Option<AnchorProfile> {
    let fam = fam.trim();
    if fam.is_empty() || fam.eq_ignore_ascii_case("Unclassified Binary") {
        return None;
    }
    let excl_fams = |list: &[&str]| -> Vec<ConditionGroup> {
        vec![ConditionGroup {
            any_of: vec![MapCondition::EcuFamily(
                list.iter().map(|s| (*s).to_string()).collect(),
            )],
        }]
    };
    let sig_prefix = |pat: &str| {
        Some(SignatureSpec {
            mode: SignatureMatchMode::AnchoredPrefix,
            pattern: pat.to_string(),
            ..Default::default()
        })
    };
    let sig_prefix_len = |pat: &str, len: usize| {
        Some(SignatureSpec {
            mode: SignatureMatchMode::AnchoredPrefix,
            pattern: pat.to_string(),
            min_len: Some(len),
            max_len: Some(len),
            ..Default::default()
        })
    };
    let sig_exact = |pat: &str| {
        Some(SignatureSpec {
            mode: SignatureMatchMode::ExactToken,
            pattern: pat.to_string(),
            ..Default::default()
        })
    };

    match fam {
        "Suzuki Denso RH850" => Some(AnchorProfile {
            tag: "32990-",
            families: vec!["Suzuki Denso RH850".to_string()],
            exclusions: excl_fams(&["Suzuki Denso SuperH"]),
            expected_arch: Some(HardwareMcuArch::Rh850),
            rom_sizes: Vec::new(),
            signature: sig_prefix("32990-"),
        }),
        "Suzuki Denso SuperH" => {
            let mut ex = excl_fams(&["Suzuki Denso RH850"]);
            ex.push(ConditionGroup {
                any_of: vec![MapCondition::Signature(SignatureSpec {
                    mode: SignatureMatchMode::AnchoredPrefix,
                    pattern: "32990-".to_string(),
                    ..Default::default()
                })],
            });
            Some(AnchorProfile {
                tag: "32920-",
                families: vec!["Suzuki Denso SuperH".to_string()],
                exclusions: ex,
                expected_arch: Some(HardwareMcuArch::SuperH),
                rom_sizes: Vec::new(),
                signature: sig_prefix("32920-"),
            })
        }
        "Honda PGM-FI / Keihin" => Some(AnchorProfile {
            tag: "keihin_38770",
            families: vec!["Honda PGM-FI / Keihin".to_string()],
            exclusions: excl_fams(&[
                "Honda PGM-FI / Shindengen RH850",
                "Honda PGM-FI / Shindengen V850",
                "Suzuki Denso RH850",
                "Suzuki Denso SuperH",
            ]),
            expected_arch: None,
            rom_sizes: Vec::new(),
            signature: None,
        }),
        "BMW MS41" => Some(AnchorProfile {
            tag: "ms41",
            families: vec!["BMW MS41".to_string()],
            exclusions: excl_fams(&["BMW MS42", "BMW MS43", "BMW MSS54", "Bosch ME7", "Bosch EDC17"]),
            expected_arch: Some(HardwareMcuArch::C166),
            rom_sizes: vec![0x4_0000, 0x6000],
            signature: None,
        }),
        "BMW MS42" => Some(AnchorProfile {
            tag: "ms42",
            families: vec!["BMW MS42".to_string()],
            exclusions: excl_fams(&["BMW MS41", "BMW MS43", "BMW MSS54", "Bosch ME7", "Bosch EDC17"]),
            expected_arch: Some(HardwareMcuArch::C166),
            rom_sizes: vec![0x8_0000, 0x8000],
            signature: None,
        }),
        "BMW MS43" => Some(AnchorProfile {
            tag: "MS43",
            families: vec!["BMW MS43".to_string()],
            exclusions: excl_fams(&["BMW MS41", "BMW MS42", "BMW MSS54", "Bosch ME7", "Bosch EDC17"]),
            expected_arch: Some(HardwareMcuArch::C166),
            rom_sizes: Vec::new(),
            signature: sig_exact("MS43"),
        }),
        "BMW MSS54" => Some(AnchorProfile {
            tag: "mss54",
            families: vec!["BMW MSS54".to_string()],
            exclusions: excl_fams(&["BMW MS41", "BMW MS42", "BMW MS43", "Bosch ME7", "Bosch EDC17"]),
            expected_arch: None,
            rom_sizes: vec![0x8_0000, 0x4_0000, 0x1_0000],
            signature: None,
        }),
        "BMW MEVD17" | "Bosch MED17" => Some(AnchorProfile {
            tag: "mevd17",
            families: vec!["BMW MEVD17".to_string(), "Bosch MED17".to_string()],
            exclusions: excl_fams(&["Bosch EDC17", "Bosch ME7", "BMW MS43"]),
            expected_arch: Some(HardwareMcuArch::TriCore),
            rom_sizes: Vec::new(),
            signature: sig_prefix("MEVD17"),
        }),
        "Bosch EDC17" | "EDC17 / MED17" => Some(AnchorProfile {
            tag: "EDC17",
            families: vec![
                "Bosch EDC17".to_string(),
                "Bosch MED17".to_string(),
                "EDC17 / MED17".to_string(),
            ],
            exclusions: excl_fams(&["Bosch EDC15P", "Bosch EDC15VM+", "Bosch EDC16U31", "Bosch EDC16U34", "Bosch ME7"]),
            expected_arch: None,
            rom_sizes: Vec::new(),
            signature: sig_prefix("EDC17"),
        }),
        "Bosch EDC16U34" | "Bosch EDC16U31" | "Bosch EDC16U1" | "EDC16 / MED9 / ME9" => Some(AnchorProfile {
            tag: "edc16",
            families: vec![
                "Bosch EDC16U34".to_string(),
                "Bosch EDC16U31".to_string(),
                "Bosch EDC16U1".to_string(),
                "EDC16 / MED9 / ME9".to_string(),
            ],
            exclusions: excl_fams(&["Bosch EDC15P", "Bosch EDC15VM+", "Bosch EDC17", "Bosch MED17", "Bosch ME7"]),
            expected_arch: None,
            rom_sizes: Vec::new(),
            signature: None,
        }),
        "Bosch EDC15P" | "Bosch EDC15VM+" | "EDC15 / MSA15 / EDC3.x" => Some(AnchorProfile {
            tag: "edc15",
            families: vec![
                "Bosch EDC15P".to_string(),
                "Bosch EDC15VM+".to_string(),
                "EDC15 / MSA15 / EDC3.x".to_string(),
            ],
            exclusions: excl_fams(&["Bosch EDC16U31", "Bosch EDC16U34", "Bosch EDC16U1", "Bosch EDC17", "Bosch ME7"]),
            expected_arch: Some(HardwareMcuArch::C166),
            rom_sizes: Vec::new(),
            signature: None,
        }),
        "Bosch ME7" | "ME7.9.10 / ME7.9" => Some(AnchorProfile {
            tag: "ME7.",
            families: vec!["Bosch ME7".to_string(), "ME7.9.10 / ME7.9".to_string()],
            exclusions: excl_fams(&["Bosch EDC15P", "Bosch EDC16U31", "Bosch EDC16U34", "Bosch EDC17", "BMW MS43"]),
            expected_arch: None,
            rom_sizes: Vec::new(),
            signature: sig_prefix("ME7."),
        }),
        "Bosch MED9" => Some(AnchorProfile {
            tag: "MED9",
            families: vec!["Bosch MED9".to_string(), "EDC16 / MED9 / ME9".to_string()],
            exclusions: Vec::new(),
            expected_arch: None,
            rom_sizes: Vec::new(),
            signature: sig_prefix("MED9"),
        }),
        "Bosch Motronic Petrol" => Some(AnchorProfile {
            tag: "0261",
            families: vec![
                "Bosch Motronic Petrol".to_string(),
                "Bosch ME7".to_string(),
                "Bosch MED9".to_string(),
                "Bosch MED17".to_string(),
                "Bosch EDC17".to_string(),
            ],
            exclusions: Vec::new(),
            expected_arch: None,
            rom_sizes: Vec::new(),
            signature: sig_prefix_len("0261", 10),
        }),
        "GM P01 (512K)" => Some(AnchorProfile {
            tag: "gm_p01",
            families: vec!["GM P01 (512K)".to_string()],
            exclusions: excl_fams(&["GM P59 (1M)", "GM E38 (2M)", "GM E39 (3M)", "GM E92 (4M)"]),
            expected_arch: None,
            rom_sizes: vec![0x8_0000],
            signature: None,
        }),
        "GM P59 (1M)" => Some(AnchorProfile {
            tag: "gm_p59",
            families: vec!["GM P59 (1M)".to_string()],
            exclusions: excl_fams(&["GM P01 (512K)", "GM E38 (2M)", "GM E39 (3M)", "GM E92 (4M)"]),
            expected_arch: None,
            rom_sizes: vec![0x10_0000],
            signature: None,
        }),
        _ => None,
    }
}

fn family_profile_from_fingerprint(bytes: &[u8]) -> Option<AnchorProfile> {
    let fp = reconciled_fingerprint_from_rom(bytes);
    if fp.identity_status == EcuIdentityStatus::Conflict {
        return None;
    }
    let fam = fp.family.trim();
    if !fam.is_empty() && !fam.eq_ignore_ascii_case("Unclassified Binary") {
        if let Some(p) = family_profile_for_name(fam) {
            return Some(p);
        }
    }
    let m = ["BBP-", "EDC16", "EDC15", "MS41", "38770", "0261", "0281"]
        .into_iter()
        .find(|&needle| rom_contains_ascii_ci(bytes, needle))?;
    let sig = if m == "0261" || m == "0281" {
        SignatureSpec {
            mode: SignatureMatchMode::AnchoredPrefix,
            pattern: m.to_string(),
            min_len: Some(10),
            max_len: Some(10),
            ..Default::default()
        }
    } else {
        SignatureSpec {
            mode: SignatureMatchMode::AnchoredPrefix,
            pattern: m.to_string(),
            ..Default::default()
        }
    };
    Some(AnchorProfile {
        tag: m,
        families: vec![if fam.is_empty() { m.to_string() } else { fam.to_string() }],
        exclusions: Vec::new(),
        expected_arch: None,
        rom_sizes: Vec::new(),
        signature: Some(sig),
    })
}

fn detect_family_anchor(rom: Option<&[u8]>) -> Option<&'static str> {
    let bytes = rom?;
    if let Some(profile) = family_profile_from_fingerprint(bytes) {
        return Some(profile.tag);
    }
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
        Some((first, last))
    } else {
        None
    }
}

#[derive(Debug, Clone)]
struct MapObservation {
    source_idx: usize,
    anchor: Option<&'static str>,
    anchor_families: Vec<String>,
    anchor_exclusions: Vec<ConditionGroup>,
    anchor_arch: Option<HardwareMcuArch>,
    anchor_rom_sizes: Vec<usize>,
    anchor_signature: Option<SignatureSpec>,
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

    let is_wide_fuel = key.role_key.contains("fuel_") && min_c >= 24;
    let dim_min_cols = if is_wide_fuel {
        min_c.saturating_sub(2)
    } else {
        min_c.saturating_sub((min_c / 5).max(1)).max(4)
    };
    let dim_max_cols = if is_wide_fuel {
        max_c + 2
    } else {
        max_c + (max_c / 4).max(3)
    };
    let mut condition_groups = vec![
        ConditionGroup { any_of: vec![MapCondition::IsCurve(key.is_curve)] },
        ConditionGroup { any_of: vec![MapCondition::CellBits(vec![u16::from(key.cell_bits)])] },
        ConditionGroup {
            any_of: vec![MapCondition::Dimensions {
                min_rows: if key.is_curve { None } else { Some(min_r.saturating_sub((min_r / 5).max(1)).max(2)) },
                max_rows: if key.is_curve { None } else { Some(max_r + (max_r / 5).max(2)) },
                min_cols: Some(dim_min_cols),
                max_cols: Some(dim_max_cols),
            }],
        },
    ];

    if let (Some((min_lo, min_hi)), Some((max_lo, max_hi))) = (
        percentile_range(obs.iter().filter_map(|o| o.raw_min).collect(), 0.05, 0.95),
        percentile_range(obs.iter().filter_map(|o| o.raw_max).collect(), 0.05, 0.95),
    ) {
        let (wl_min, wh_min) = widen_range(min_lo, min_hi, 0.20, 4.0);
        let (wl_max, wh_max) = widen_range(max_lo, max_hi, 0.25, 8.0);
        let max_lo_v = if min_lo < 0.0 { wl_max } else { wl_max.max(0.0) };
        let max_hi_v = wh_max.max(max_lo_v + 2.0);
        condition_groups.push(ConditionGroup {
            any_of: vec![MapCondition::RawRange {
                min_lo: Some(wl_min),
                min_hi: Some(wh_min.max(wl_min + 1.0)),
                max_lo: Some(max_lo_v),
                max_hi: Some(max_hi_v),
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
    let emit_axis_group = |bounds: &[(f64, f64)], axis: AxisSelector, out: &mut Vec<ConditionGroup>| {
        if bounds.is_empty() {
            return;
        }
        let f_lo = bounds.iter().map(|b| b.0).fold(f64::INFINITY, f64::min);
        let f_hi = bounds.iter().map(|b| b.0).fold(f64::NEG_INFINITY, f64::max);
        let l_lo = bounds.iter().map(|b| b.1).fold(f64::INFINITY, f64::min);
        let l_hi = bounds.iter().map(|b| b.1).fold(f64::NEG_INFINITY, f64::max);
        let (first_min, first_max) = widen_range(f_lo, f_hi, 0.25, 20.0);
        let (last_min, last_max) = widen_range(l_lo, l_hi, 0.25, 20.0);
        out.push(ConditionGroup {
            any_of: vec![MapCondition::AxisBounds {
                axis,
                first_min: Some(first_min.max(0.0)),
                first_max: Some(first_max.max(first_min.max(0.0) + 10.0)),
                last_min: Some(last_min.max(0.0)),
                last_max: Some(last_max.max(last_min.max(0.0) + 10.0)),
            }],
        });
        let all_asc = bounds.iter().all(|&(f, l)| l > f + 1e-6);
        let all_desc = bounds.iter().all(|&(f, l)| f > l + 1e-6);
        if all_asc {
            out.push(ConditionGroup {
                any_of: vec![MapCondition::AxisDirection {
                    axis,
                    direction: AxisDirectionKind::Ascending,
                }],
            });
        } else if all_desc {
            out.push(ConditionGroup {
                any_of: vec![MapCondition::AxisDirection {
                    axis,
                    direction: AxisDirectionKind::Descending,
                }],
            });
        }
    };
    if x_bounds.len() * 2 >= obs.len() && !x_bounds.is_empty() {
        emit_axis_group(&x_bounds, AxisSelector::X, &mut condition_groups);
    }
    if y_bounds.len() * 2 >= obs.len() && !y_bounds.is_empty() {
        emit_axis_group(&y_bounds, AxisSelector::Y, &mut condition_groups);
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
        ..Default::default()
    }
}

pub fn distill_rules_from_definitions(
    sources: &[(&Definitions, Option<&[u8]>)],
    opts: &DistillOptions,
) -> (MapClassifierDb, DistillReport) {
    distill_rules_from_sources(
        &sources.iter().map(|&(d, r)| (d, r, None)).collect::<Vec<_>>(),
        opts,
    )
}

type DistillSourceEntry<'a> = (&'a Definitions, Option<&'a [u8]>, Option<&'a str>);

/// Distills clean-room statistical rules using an explicit verified ECU family label
/// per source when a partial or stock binary omits literal ASCII markers.
pub fn distill_rules_with_explicit_families(
    sources: &[DistillSourceEntry<'_>],
    opts: &DistillOptions,
) -> (MapClassifierDb, DistillReport) {
    distill_rules_from_sources(sources, opts)
}

fn distill_rules_from_sources(
    sources: &[DistillSourceEntry<'_>],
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

    for (src_idx, &(defs, rom_opt, explicit_fam)) in sources.iter().enumerate() {
        let anchor_profile = explicit_fam
            .and_then(family_profile_for_name)
            .or_else(|| rom_opt.and_then(family_profile_from_fingerprint));
        let anchor = anchor_profile
            .as_ref()
            .map(|p| p.tag)
            .or_else(|| detect_family_anchor(rom_opt));
        let anchor_families = anchor_profile
            .as_ref()
            .map(|p| p.families.clone())
            .unwrap_or_default();
        let anchor_exclusions = anchor_profile
            .as_ref()
            .map(|p| p.exclusions.clone())
            .unwrap_or_default();
        let anchor_rom_sizes = anchor_profile
            .as_ref()
            .map(|p| p.rom_sizes.clone())
            .unwrap_or_default();
        let anchor_signature = anchor_profile
            .as_ref()
            .and_then(|p| p.signature.clone());
        let anchor_arch = match &anchor_profile {
            Some(p) => p.expected_arch,
            None => rom_opt
                .map(|r| detect_mcu_arch(r).arch)
                .filter(|&a| a != HardwareMcuArch::Unknown),
        };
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
                anchor_families: anchor_families.clone(),
                anchor_exclusions: anchor_exclusions.clone(),
                anchor_arch,
                anchor_rom_sizes: anchor_rom_sizes.clone(),
                anchor_signature: anchor_signature.clone(),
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
    #[allow(clippy::type_complexity)]
    let mut by_anchor: BTreeMap<
        Option<&'static str>,
        Vec<(
            MapRule,
            Vec<String>,
            Vec<ConditionGroup>,
            Option<HardwareMcuArch>,
            Vec<usize>,
            Option<SignatureSpec>,
        )>,
    > = BTreeMap::new();
    let mut emitted_ids = BTreeSet::new();
    let mut alloc_unique = |mut rule: MapRule| -> MapRule {
        if !emitted_ids.insert(rule.id.clone()) {
            let base = rule.id.clone();
            let mut n = 2usize;
            while !emitted_ids.insert(format!("{base}_{n}")) {
                n += 1;
            }
            rule.id = format!("{base}_{n}");
        }
        rule
    };
    for (k, items) in anchored_clusters {
        if items.len() >= min_sup {
            let fams = items[0].anchor_families.clone();
            let ex = items[0].anchor_exclusions.clone();
            let arch = items[0].anchor_arch;
            let rom_sizes = items[0].anchor_rom_sizes.clone();
            let sig = items[0].anchor_signature.clone();
            let rule = alloc_unique(build_cluster_rule(&k, &items, opts));
            by_anchor
                .entry(k.anchor)
                .or_default()
                .push((rule, fams, ex, arch, rom_sizes, sig));
        }
    }
    for (k, items) in generic_clusters {
        let src_count: BTreeSet<usize> = items.iter().map(|o| o.source_idx).collect();
        if items.len() >= min_sup.max(2) && (sources.len() == 1 || src_count.len() >= 2) {
            let rule = alloc_unique(build_cluster_rule(&k, &items, opts));
            by_anchor
                .entry(None)
                .or_default()
                .push((rule, Vec::new(), Vec::new(), None, Vec::new(), None));
        }
    }

    let mut groups = Vec::new();
    for (anchor_opt, mut items) in by_anchor {
        if items.is_empty() {
            continue;
        }
        items.sort_by(|a, b| {
            b.0.proposal
                .priority
                .cmp(&a.0.proposal.priority)
                .then(a.0.id.cmp(&b.0.id))
        });
        if let Some(cap) = opts.max_rules_per_group {
            let limit = if anchor_opt.is_none() { cap.saturating_mul(2) } else { cap };
            items.truncate(limit);
        }
        let sample_fams = items[0].1.clone();
        let sample_ex = items[0].2.clone();
        let sample_arch = items[0].3;
        let sample_sizes = items[0].4.clone();
        let sample_sig = items[0].5.clone();
        let rules: Vec<MapRule> = items.into_iter().map(|(r, _, _, _, _, _)| r).collect();
        report.rules_generated += rules.len();
        let (name, preconditions, exclusions, identity_requirement, specificity_tier) = match anchor_opt {
            Some(a) => {
                let mut pre = Vec::new();
                if let Some(sig_spec) = sample_sig {
                    pre.push(ConditionGroup {
                        any_of: vec![MapCondition::Signature(sig_spec)],
                    });
                } else if sample_fams.is_empty() {
                    let sig_spec = if a == "0261" || a == "0281" {
                        SignatureSpec {
                            mode: SignatureMatchMode::AnchoredPrefix,
                            pattern: a.to_string(),
                            min_len: Some(10),
                            max_len: Some(10),
                            ..Default::default()
                        }
                    } else {
                        SignatureSpec {
                            mode: SignatureMatchMode::AnchoredPrefix,
                            pattern: a.to_string(),
                            ..Default::default()
                        }
                    };
                    pre.push(ConditionGroup {
                        any_of: vec![MapCondition::Signature(sig_spec)],
                    });
                }
                if !sample_fams.is_empty() {
                    pre.push(ConditionGroup {
                        any_of: vec![MapCondition::EcuFamily(sample_fams)],
                    });
                }
                if let Some(arch) = sample_arch {
                    pre.push(ConditionGroup {
                        any_of: vec![MapCondition::McuArch(vec![arch])],
                    });
                }
                if !sample_sizes.is_empty() {
                    pre.push(ConditionGroup {
                        any_of: vec![MapCondition::RomSize {
                            min_bytes: None,
                            max_bytes: None,
                            exact_bytes: sample_sizes,
                        }],
                    });
                }
                (
                    format!("{} ({a})", opts.group_name),
                    pre,
                    sample_ex,
                    IdentityRequirement::FamilyLevel,
                    Some(SpecificityTier::EcuFamily),
                )
            }
            None => (
                opts.group_name.clone(),
                Vec::new(),
                Vec::new(),
                IdentityRequirement::StructuralOnly,
                Some(SpecificityTier::GenericFallback),
            ),
        };
        groups.push(RuleGroup {
            name,
            preconditions,
            exclusions,
            identity_requirement,
            specificity_tier,
            rules,
        });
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
            let mut next = grp.clone();
            next.rules = rules;
            dst.push(next);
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

static BUILTIN_V3_DISTILLED_DB: std::sync::OnceLock<MapClassifierDb> = std::sync::OnceLock::new();
static DEFAULT_V3_MERGED_DB: std::sync::OnceLock<MapClassifierDb> = std::sync::OnceLock::new();

pub fn builtin_v3_distilled_db_ref() -> &'static MapClassifierDb {
    BUILTIN_V3_DISTILLED_DB.get_or_init(|| {
        MapClassifierDb::from_json_str(include_str!("../data/rulepack_v3_distilled.json")).unwrap_or(
            MapClassifierDb {
                schema_version: 1,
                groups: Vec::new(),
            },
        )
    })
}

pub fn default_v3_db_ref() -> &'static MapClassifierDb {
    DEFAULT_V3_MERGED_DB.get_or_init(|| {
        let starter = MapClassifierDb::builtin_starter_db();
        let bundled = builtin_v3_distilled_db_ref();
        merge_classifier_dbs(&starter, Some(bundled), None)
    })
}

pub fn load_merged_v3_db_with_diagnostics(
    custom_rules_json: Option<&str>,
) -> (MapClassifierDb, Option<String>) {
    let mut custom_err: Option<String> = None;
    let custom = match custom_rules_json.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => match MapClassifierDb::from_json_str(raw) {
            Ok(parsed) => {
                let report = validate_classifier_db(&parsed);
                if report.is_valid {
                    Some(parsed)
                } else {
                    let details: Vec<String> = report
                        .issues
                        .iter()
                        .take(3)
                        .map(|i| match i.rule_id.as_deref() {
                            Some(id) => format!("{}/{}: {}", i.group_name, id, i.message),
                            None if !i.group_name.is_empty() => {
                                format!("{}: {}", i.group_name, i.message)
                            }
                            None => i.message.clone(),
                        })
                        .collect();
                    custom_err = Some(format!(
                        "Ignored invalid custom rulepack (duplicates: {:?}): {}",
                        report.duplicate_rule_ids,
                        details.join("; ")
                    ));
                    None
                }
            }
            Err(e) => {
                custom_err = Some(format!("Ignored malformed custom rulepack JSON: {e}"));
                None
            }
        },
        None => None,
    };
    if custom.is_none() {
        return (default_v3_db_ref().clone(), custom_err);
    }
    let starter = MapClassifierDb::builtin_starter_db();
    let bundled = builtin_v3_distilled_db_ref();
    (
        merge_classifier_dbs(&starter, Some(bundled), custom.as_ref()),
        custom_err,
    )
}

pub fn load_merged_v3_db(custom_rules_json: Option<&str>) -> MapClassifierDb {
    load_merged_v3_db_with_diagnostics(custom_rules_json).0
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
        custom_rules_error: None,
    }
}

impl MapClassifierDb {
    pub fn builtin_v3_distilled_db() -> Self {
        builtin_v3_distilled_db_ref().clone()
    }

    pub fn default_v3_db() -> Self {
        default_v3_db_ref().clone()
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
            x_axis: Some(AxisDef {
                address: 0x400,
                length: 8,
                dtype: DType::U16,
                endian: Endian::Little,
                provenance: kivi_defs::model::AxisProvenance::RomBacked,
                ..Default::default()
            }),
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
                    ..Default::default()
                }],
                ..Default::default()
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
                    ..Default::default()
                }],
                ..Default::default()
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
        let starter = MapClassifierDb::builtin_starter_db();
        assert!(
            validate_classifier_db(&starter).is_valid,
            "starter db validation issues: {:?}",
            validate_classifier_db(&starter).issues
        );
        assert!(
            validate_classifier_db(&bundled).is_valid,
            "bundled V3 validation issues: {:?}",
            validate_classifier_db(&bundled).issues
        );
        assert!(
            validate_classifier_db(&default_db).is_valid,
            "merged default V3 validation issues: {:?}",
            validate_classifier_db(&default_db).issues
        );
        let summary = summarize_classifier_db(&default_db);
        assert!(summary.bundled_v3_rules >= 50);
        assert!(summary.starter_rules >= 10);
        assert!(summary.custom_rules_error.is_none());
    }

    #[test]
    fn enforces_schema_version_and_surfaces_malformed_custom_rulepack_diagnostics() {
        // 1. Supported schema_version == 1 passes validation and loads cleanly
        let valid_custom_json = r#"{
          "schema_version": 1,
          "groups": [{
            "name": "Custom Test",
            "preconditions": [],
            "rules": [{
              "id": "custom_schema1_ok",
              "description": "Valid v1 rule",
              "condition_groups": [{ "any_of": [{ "kind": "IsCurve", "value": false }] }],
              "proposal": { "role_name": "Suspected Fuel Custom", "category": "Fuel", "unit": "ms", "factor": 1.0, "offset": 0.0, "decimals": 1, "priority": 240 }
            }]
          }]
        }"#;
        let (db_ok, err_ok) = load_merged_v3_db_with_diagnostics(Some(valid_custom_json));
        assert!(err_ok.is_none(), "expected no error for schema_version=1, got {err_ok:?}");
        assert!(db_ok.groups.iter().any(|g| g.name == "Custom Test"));

        // 2. Missing schema_version fails closed safely while preserving valid built-ins
        let missing_version = r#"{ "groups": [] }"#;
        let (db_missing, err_missing) = load_merged_v3_db_with_diagnostics(Some(missing_version));
        assert!(err_missing.as_deref().is_some_and(|m| m.contains("schema_version")));
        assert!(db_missing.groups.iter().any(|g| g.name.contains("V3")));

        // 3. Unsupported schema_version (0 and 2) fail validator and surface diagnostic
        for bad_ver in [0u32, 2u32] {
            let unsupported = format!(r#"{{ "schema_version": {bad_ver}, "groups": [] }}"#);
            let parsed = MapClassifierDb::from_json_str(&unsupported).unwrap();
            let rep = validate_classifier_db(&parsed);
            assert!(!rep.is_valid);
            assert!(rep.issues.iter().any(|i| i.message.contains("Unsupported rulepack schema_version")));

            let (db_bad, err_bad) = load_merged_v3_db_with_diagnostics(Some(&unsupported));
            assert!(err_bad.as_deref().is_some_and(|m| m.contains("schema_version")));
            assert!(db_bad.groups.iter().any(|g| g.name.contains("V3")));
        }

        // 4. Malformed persisted JSON preserves built-ins and surfaces parse diagnostic
        let (db_malformed, err_malformed) = load_merged_v3_db_with_diagnostics(Some("{corrupt json"));
        assert!(err_malformed.as_deref().is_some_and(|m| m.contains("malformed custom rulepack JSON")));
        assert!(db_malformed.groups.iter().any(|g| g.name == "Builtin Generic ECU Heuristics"));
    }

    #[test]
    #[ignore = "Requires read-only local ECU_MASTER_DB corpus for rulepack verification"]
    fn verify_and_inspect_phase2_corpus_distilled_groups() {
        let ecu_db = std::env::var("ECU_MASTER_DB")
            .expect("Set ECU_MASTER_DB to run ignored rulepack verification");
        let ecu_root = std::path::Path::new(&ecu_db);
        let pairs: Vec<(&str, &str, &str, &str)> = vec![
            (
                "Honda PGM-FI / Keihin",
                "01_MOTORCYCLES/HONDA/BIG_BIKE_CBR650_CB1000_XADV/38770-MGZ-A03.bin",
                "01_MOTORCYCLES/HONDA/BIG_BIKE_CBR650_CB1000_XADV/38770-MGZ.xdf",
                "xdf",
            ),
            (
                "Honda PGM-FI / Keihin",
                "01_MOTORCYCLES/HONDA/CBR_SPORT/CBR1000RR_FIREBLADE/38770-MEL-D01.bin",
                "01_MOTORCYCLES/HONDA/CBR_SPORT/CBR1000RR_FIREBLADE/38770-MEL.xdf",
                "xdf",
            ),
            (
                "Honda PGM-FI / Keihin",
                "01_MOTORCYCLES/HONDA/CBR_SPORT/CBR250R_CBR250RR/38770-K64-N04.bin",
                "01_MOTORCYCLES/HONDA/CBR_SPORT/CBR250RR/CBR250RR_38770-K64-N04_PUBLIC_v1.xdf",
                "xdf",
            ),
            (
                "BMW MS42",
                "02_CARS/BMW/SIEMENS_MS42/Siemens_MS42_0110C6_E36Z3_M52TUB20_EU3.bin",
                "02_CARS/BMW/SIEMENS_MS42/Siemens_MS42_0110C6_ENG_512K_v1.3.xdf",
                "xdf",
            ),
            (
                "BMW MSS54",
                "02_CARS/BMW/BMW_E46_M3_MSS54_MSS54HP/211323002501J469_US_6MT_heated_DMTL.bin",
                "02_CARS/BMW/BMW_E46_M3_MSS54_MSS54HP/hw2801_V4_Complete.xdf",
                "xdf",
            ),
            (
                "BMW MEVD17",
                "02_CARS/BMW/BMW_F_SERIES_N55_S55_N13_MEVD17/00000D07596401_original.bin",
                "02_CARS/BMW/BMW_F_SERIES_N55_S55_N13_MEVD17/00000D07596401.xdf",
                "xdf",
            ),
            (
                "Bosch EDC16U34",
                "02_CARS/VAG_AUDI_VOLKSWAGEN/SKODA_SEAT_TDI_TFSI_ORIGINAL_BINS/Octavia_2.ori",
                "02_CARS/VAG_AUDI_VOLKSWAGEN/PASSAT_1_9TDI_EDC16U34_WINOLS/PassatMaps.kp",
                "kp",
            ),
            (
                "Bosch EDC16U31",
                "02_CARS/BMW/EDC16_320D_330XD/BMW_EDC16.hex",
                "02_CARS/BMW/EDC16_320D_330XD/8S9E3383.A2L",
                "a2l_hex",
            ),
            (
                "GM P01 (512K)",
                "02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/12212156_1G1YY22G6X5111143.bin",
                "02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/OS12212156 - 2002 512kB PCM - v6 - no password.xdf",
                "xdf",
            ),
            (
                "GM P59 (1M)",
                "02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/2004_5.bin",
                "02_CARS/GM_CHEVROLET/GM_GEN4_GEN5_E38_E67_E78_E92_LBZ/No Password - 12587603_release.xdf",
                "xdf",
            ),
        ];
        let mut loaded: Vec<(Definitions, Vec<u8>, &'static str)> = Vec::new();
        for &(fam, bp_rel, dp_rel, kind) in &pairs {
            let bp = ecu_root.join(bp_rel);
            let dp = ecu_root.join(dp_rel);
            let def_bytes = std::fs::read(&dp).expect("corpus def readable");
            let (rom, defs) = if kind == "a2l_hex" {
                let hex_str = std::fs::read_to_string(&bp).expect("corpus hex readable");
                let ingested = kivi_core::hex_ingest::ingest_hex_text(&hex_str, 0xFF).expect("hex ingest");
                let a2l_str = String::from_utf8_lossy(&def_bytes);
                let doc = crate::a2l_parse::parse_a2l(&a2l_str).expect("a2l parse");
                let d = a2l_to_definitions(&doc, Some(ingested.bytes.len()));
                (ingested.bytes, d)
            } else {
                let r = std::fs::read(&bp).expect("corpus bin readable");
                let d = if kind == "kp" {
                    kp_to_definitions(&def_bytes).expect("kp parse")
                } else {
                    kivi_defs::parse_xdf_full_bytes(&def_bytes).expect("xdf parse")
                };
                (r, d)
            };
            eprintln!("LOADED {fam}: tables={} rom_bytes={}", defs.maps.len(), rom.len());
            loaded.push((defs, rom, fam));
        }
        let src_refs: Vec<DistillSourceEntry<'_>> = loaded
            .iter()
            .map(|(d, r, f)| (d, Some(r.as_slice()), Some(*f)))
            .collect();
        let opts = DistillOptions {
            group_name: "Distilled ECU Rulepack V3".to_string(),
            min_support: 1,
            base_priority: 155,
            include_curves: true,
            include_generic_cross_family: false,
            max_rules_per_group: Some(16),
        };
        let (db, report) = distill_rules_with_explicit_families(&src_refs, &opts);
        let val = validate_classifier_db(&db);
        assert!(val.is_valid, "validation failed: {:?}", val.issues);
        eprintln!("DISTILL REPORT: {:?} groups={}", report, db.groups.len());
        for g in &db.groups {
            eprintln!("  GROUP {} rules={}", g.name, g.rules.len());
        }
        if let Ok(out_path) = std::env::var("KIVI_DUMP_PHASE2_RULES_PATH") {
            let out_json = serde_json::to_string_pretty(&db.groups).unwrap();
            if let Some(parent) = std::path::Path::new(&out_path).parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            std::fs::write(&out_path, out_json).unwrap();
        }
    }
}
