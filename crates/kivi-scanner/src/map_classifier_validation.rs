//! Rulepack schema integrity checks, specificity tier inference, and contradiction detection.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::mcu_arch::McuArch;
use crate::pattern_search::MaskedSignatureScanner;

use super::schema::{
    AxisDirectionKind, ConditionGroup, IdentityRequirement, MapClassifierDb, MapCondition,
    MapRule, RuleGroup, RuleValidationIssue, RuleValidationSeverity, RulepackValidationReport,
    SpecificityTier, SUPPORTED_RULEPACK_SCHEMA_VERSION,
};
use super::signature::{validate_signature_spec, validate_wildcard_signature};

/// Validates axis monotonicity & strict net progression (`Ascending` or `Descending`).
pub fn check_axis_direction(values: &[f64], direction: AxisDirectionKind) -> bool {
    if values.len() < 2 || values.iter().any(|v| !v.is_finite()) {
        return false;
    }
    let first = values[0];
    let last = values[values.len() - 1];
    match direction {
        AxisDirectionKind::Ascending => {
            values.windows(2).all(|w| w[1] >= w[0]) && (last - first) > 1e-6
        }
        AxisDirectionKind::Descending => {
            values.windows(2).all(|w| w[1] <= w[0]) && (first - last) > 1e-6
        }
    }
}

fn condition_required_identity(cond: &MapCondition) -> IdentityRequirement {
    match cond {
        MapCondition::EcuVariant(_) => IdentityRequirement::ExactIdentity,
        MapCondition::EcuFamily(_) => IdentityRequirement::FamilyLevel,
        MapCondition::Not(inner) => condition_required_identity(inner),
        _ => IdentityRequirement::StructuralOnly,
    }
}

fn groups_required_identity(groups: &[ConditionGroup]) -> IdentityRequirement {
    let mut req = IdentityRequirement::StructuralOnly;
    for cg in groups {
        for cond in &cg.any_of {
            req = req.max(condition_required_identity(cond));
        }
    }
    req
}

pub(super) fn compute_group_requirement(group: &RuleGroup) -> IdentityRequirement {
    group
        .identity_requirement
        .max(groups_required_identity(&group.preconditions))
}

pub(super) fn compute_rule_requirement(group: &RuleGroup, rule: &MapRule) -> IdentityRequirement {
    let mut req = compute_group_requirement(group)
        .max(rule.identity_requirement.unwrap_or(IdentityRequirement::StructuralOnly))
        .max(groups_required_identity(&rule.condition_groups));
    for path in &rule.any_of_paths {
        req = req.max(groups_required_identity(path));
    }
    req
}

fn condition_implies_tier(cond: &MapCondition) -> SpecificityTier {
    match cond {
        MapCondition::EcuVariant(_) => SpecificityTier::ExactVariant,
        MapCondition::EcuFamily(_) => SpecificityTier::EcuFamily,
        MapCondition::McuArch(_) => SpecificityTier::McuArchitecture,
        MapCondition::Signature(_)
        | MapCondition::RomPatternPresent(_)
        | MapCondition::RomAsciiContains(_)
        | MapCondition::RomSize { .. }
        | MapCondition::AddressRange { .. } => SpecificityTier::RomStructural,
        MapCondition::Not(inner) => condition_implies_tier(inner),
        _ => SpecificityTier::GenericFallback,
    }
}

fn groups_max_implied_tier(groups: &[ConditionGroup]) -> SpecificityTier {
    let mut tier = SpecificityTier::GenericFallback;
    for cg in groups {
        for cond in &cg.any_of {
            tier = tier.max(condition_implies_tier(cond));
        }
    }
    tier
}

pub(super) fn compute_rule_specificity_tier(group: &RuleGroup, rule: &MapRule) -> SpecificityTier {
    let req = compute_rule_requirement(group, rule);
    if let Some(declared) = rule.specificity_tier.or(group.specificity_tier) {
        return declared;
    }
    let mut implied = groups_max_implied_tier(&group.preconditions)
        .max(groups_max_implied_tier(&rule.condition_groups));
    for path in &rule.any_of_paths {
        implied = implied.max(groups_max_implied_tier(path));
    }
    match req {
        IdentityRequirement::ExactIdentity => SpecificityTier::ExactVariant.max(implied),
        IdentityRequirement::FamilyLevel => SpecificityTier::EcuFamily.max(implied),
        IdentityRequirement::StructuralOnly => {
            if group.name == "Builtin Generic ECU Heuristics" {
                SpecificityTier::GenericFallback
            } else {
                SpecificityTier::RomStructural.max(implied)
            }
        }
    }
}

fn validate_condition_semantics(cond: &MapCondition) -> Result<(), String> {
    match cond {
        MapCondition::Dimensions {
            min_rows,
            max_rows,
            min_cols,
            max_cols,
        } => {
            if let (Some(lo), Some(hi)) = (min_rows, max_rows) {
                if lo > hi {
                    return Err(format!("Dimensions min_rows ({lo}) > max_rows ({hi})"));
                }
            }
            if let (Some(lo), Some(hi)) = (min_cols, max_cols) {
                if lo > hi {
                    return Err(format!("Dimensions min_cols ({lo}) > max_cols ({hi})"));
                }
            }
            Ok(())
        }
        MapCondition::CellBits(bits) => {
            if bits.is_empty() || bits.iter().any(|b| !matches!(b, 8 | 16 | 32)) {
                return Err(format!("invalid CellBits specification: {bits:?}"));
            }
            Ok(())
        }
        MapCondition::RawRange {
            min_lo,
            min_hi,
            max_lo,
            max_hi,
        } => {
            for val in [*min_lo, *min_hi, *max_lo, *max_hi].into_iter().flatten() {
                if !val.is_finite() {
                    return Err("RawRange contains non-finite bound".to_string());
                }
            }
            if let (Some(lo), Some(hi)) = (min_lo, min_hi) {
                if lo > hi {
                    return Err(format!("RawRange min_lo ({lo}) > min_hi ({hi})"));
                }
            }
            if let (Some(lo), Some(hi)) = (max_lo, max_hi) {
                if lo > hi {
                    return Err(format!("RawRange max_lo ({lo}) > max_hi ({hi})"));
                }
            }
            Ok(())
        }
        MapCondition::AxisBounds {
            first_min,
            first_max,
            last_min,
            last_max,
            ..
        } => {
            for val in [*first_min, *first_max, *last_min, *last_max]
                .into_iter()
                .flatten()
            {
                if !val.is_finite() {
                    return Err("AxisBounds contains non-finite bound".to_string());
                }
            }
            if let (Some(lo), Some(hi)) = (first_min, first_max) {
                if lo > hi {
                    return Err(format!("AxisBounds first_min ({lo}) > first_max ({hi})"));
                }
            }
            if let (Some(lo), Some(hi)) = (last_min, last_max) {
                if lo > hi {
                    return Err(format!("AxisBounds last_min ({lo}) > last_max ({hi})"));
                }
            }
            Ok(())
        }
        MapCondition::RomPatternPresent(pat) => {
            let parsed = MaskedSignatureScanner::parse_pattern(pat)
                .map_err(|e| format!("invalid RomPatternPresent '{pat}': {e}"))?;
            if parsed.len() > 256 || parsed.iter().filter(|b| b.is_some()).count() < 2 {
                return Err(format!(
                    "RomPatternPresent '{pat}' must contain at least 2 literal bytes"
                ));
            }
            Ok(())
        }
        MapCondition::RomAsciiContains(text) => {
            if text.trim().len() < 3 {
                return Err(format!(
                    "RomAsciiContains '{}' must be at least 3 characters",
                    text
                ));
            }
            Ok(())
        }
        MapCondition::Signature(spec) => validate_signature_spec(spec),
        MapCondition::EcuFamily(fams) => {
            if fams.is_empty() || fams.iter().any(|s| s.trim().is_empty()) {
                return Err("EcuFamily condition must contain at least one non-empty family name".to_string());
            }
            Ok(())
        }
        MapCondition::EcuVariant(vars) => {
            if vars.is_empty() {
                return Err("EcuVariant condition cannot be empty".to_string());
            }
            for v in vars {
                let t = v.trim();
                if t.len() < 3 {
                    return Err(format!("EcuVariant token '{v}' is too short"));
                }
                if t.contains('*') || t.contains('?') {
                    validate_wildcard_signature(t)?;
                }
            }
            Ok(())
        }
        MapCondition::McuArch(arches) => {
            if arches.is_empty() || arches.contains(&McuArch::Unknown) {
                return Err("McuArch condition must list concrete MCU architectures".to_string());
            }
            Ok(())
        }
        MapCondition::RomSize {
            min_bytes,
            max_bytes,
            exact_bytes,
        } => {
            if let (Some(lo), Some(hi)) = (min_bytes, max_bytes) {
                if lo > hi {
                    return Err(format!("RomSize min_bytes ({lo}) > max_bytes ({hi})"));
                }
            }
            if exact_bytes.contains(&0) {
                return Err("RomSize exact_bytes cannot contain 0".to_string());
            }
            if min_bytes.is_none() && max_bytes.is_none() && exact_bytes.is_empty() {
                return Err("RomSize condition must specify min, max, or exact_bytes".to_string());
            }
            Ok(())
        }
        MapCondition::AddressRange { min_addr, max_addr } => {
            if let (Some(lo), Some(hi)) = (min_addr, max_addr) {
                if lo > hi {
                    return Err(format!(
                        "AddressRange min_addr (0x{lo:X}) > max_addr (0x{hi:X})"
                    ));
                }
            }
            if min_addr.is_none() && max_addr.is_none() {
                return Err("AddressRange must specify min_addr or max_addr".to_string());
            }
            Ok(())
        }
        MapCondition::Not(inner) => validate_condition_semantics(inner),
        MapCondition::MaxPositionMask(_)
        | MapCondition::MinPositionMask(_)
        | MapCondition::IsCurve(_)
        | MapCondition::Endianness { .. }
        | MapCondition::Signedness { .. }
        | MapCondition::FloatData { .. }
        | MapCondition::AxisDirection { .. } => Ok(()),
    }
}

fn validate_condition_groups_list(
    groups: &[ConditionGroup],
    ctx_label: &str,
) -> Result<(), String> {
    for (idx, cg) in groups.iter().enumerate() {
        if cg.any_of.is_empty() {
            return Err(format!("{ctx_label} group #{idx} has empty any_of"));
        }
        for cond in &cg.any_of {
            validate_condition_semantics(cond)?;
        }
    }
    Ok(())
}

fn check_rule_contradictions(group: &RuleGroup, rule: &MapRule) -> Result<(), String> {
    let mut is_curve_req: Option<bool> = None;
    let mut le_req: Option<bool> = None;
    let mut signed_req: Option<bool> = None;
    let mut float_req: Option<bool> = None;
    let mut x_dir: Option<AxisDirectionKind> = None;
    let mut y_dir: Option<AxisDirectionKind> = None;
    let mut cell_bits_intersection: Option<HashSet<u16>> = None;
    let mut min_rows = 0usize;
    let mut max_rows = usize::MAX;
    let mut min_cols = 0usize;
    let mut max_cols = usize::MAX;
    let mut min_rom = 0usize;
    let mut max_rom = usize::MAX;
    let mut exact_rom: Option<HashSet<usize>> = None;
    let mut min_addr = 0usize;
    let mut max_addr = usize::MAX;
    let mut required_families: Vec<String> = Vec::new();
    let mut required_arches: Option<Vec<McuArch>> = None;

    for cg in group.preconditions.iter().chain(rule.condition_groups.iter()) {
        if cg.any_of.len() != 1 {
            continue;
        }
        match &cg.any_of[0] {
            MapCondition::IsCurve(expected) => {
                if let Some(prev) = is_curve_req {
                    if prev != *expected {
                        return Err("contradictory IsCurve(true) and IsCurve(false)".to_string());
                    }
                }
                is_curve_req = Some(*expected);
            }
            MapCondition::Endianness { little_endian } => {
                if let Some(prev) = le_req {
                    if prev != *little_endian {
                        return Err("contradictory Endianness requirements".to_string());
                    }
                }
                le_req = Some(*little_endian);
            }
            MapCondition::Signedness { is_signed } => {
                if let Some(prev) = signed_req {
                    if prev != *is_signed {
                        return Err("contradictory Signedness requirements".to_string());
                    }
                }
                signed_req = Some(*is_signed);
            }
            MapCondition::FloatData { is_float } => {
                if let Some(prev) = float_req {
                    if prev != *is_float {
                        return Err("contradictory FloatData requirements".to_string());
                    }
                }
                float_req = Some(*is_float);
            }
            MapCondition::AxisDirection { axis, direction } => {
                let slot = match axis {
                    crate::map_classifier::AxisSelector::X => &mut x_dir,
                    crate::map_classifier::AxisSelector::Y => &mut y_dir,
                };
                if let Some(prev) = *slot {
                    if prev != *direction {
                        return Err("contradictory AxisDirection requirements on same axis".to_string());
                    }
                }
                *slot = Some(*direction);
            }
            MapCondition::CellBits(bits) => {
                let cur: HashSet<u16> = bits.iter().copied().collect();
                cell_bits_intersection = Some(match cell_bits_intersection {
                    Some(prev) => prev.intersection(&cur).copied().collect(),
                    None => cur,
                });
                if cell_bits_intersection.as_ref().is_some_and(HashSet::is_empty) {
                    return Err("contradictory CellBits requirements with empty intersection".to_string());
                }
            }
            MapCondition::Dimensions {
                min_rows: mr,
                max_rows: xr,
                min_cols: mc,
                max_cols: xc,
            } => {
                min_rows = min_rows.max(mr.unwrap_or(0));
                max_rows = max_rows.min(xr.unwrap_or(usize::MAX));
                min_cols = min_cols.max(mc.unwrap_or(0));
                max_cols = max_cols.min(xc.unwrap_or(usize::MAX));
                if min_rows > max_rows || min_cols > max_cols {
                    return Err("contradictory Dimensions bounds".to_string());
                }
            }
            MapCondition::RomSize {
                min_bytes,
                max_bytes,
                exact_bytes,
            } => {
                min_rom = min_rom.max(min_bytes.unwrap_or(0));
                max_rom = max_rom.min(max_bytes.unwrap_or(usize::MAX));
                if min_rom > max_rom {
                    return Err("contradictory RomSize min/max bounds".to_string());
                }
                if !exact_bytes.is_empty() {
                    let cur: HashSet<usize> = exact_bytes.iter().copied().collect();
                    exact_rom = Some(match exact_rom {
                        Some(prev) => prev.intersection(&cur).copied().collect(),
                        None => cur,
                    });
                    if exact_rom.as_ref().is_some_and(HashSet::is_empty) {
                        return Err("contradictory RomSize exact_bytes".to_string());
                    }
                }
            }
            MapCondition::AddressRange {
                min_addr: lo,
                max_addr: hi,
            } => {
                min_addr = min_addr.max(lo.unwrap_or(0));
                max_addr = max_addr.min(hi.unwrap_or(usize::MAX));
                if min_addr > max_addr {
                    return Err("contradictory AddressRange bounds".to_string());
                }
            }
            MapCondition::EcuFamily(fams) => {
                if required_families.is_empty() {
                    required_families = fams.iter().map(|s| s.trim().to_ascii_lowercase()).collect();
                } else {
                    let cur: HashSet<String> = fams.iter().map(|s| s.trim().to_ascii_lowercase()).collect();
                    required_families.retain(|f| cur.contains(f));
                    if required_families.is_empty() {
                        return Err("contradictory EcuFamily requirements with empty intersection".to_string());
                    }
                }
            }
            MapCondition::McuArch(arches) => {
                required_arches = Some(match required_arches {
                    Some(prev) => prev.into_iter().filter(|a| arches.contains(a)).collect(),
                    None => arches.clone(),
                });
                if required_arches.as_ref().is_some_and(Vec::is_empty) {
                    return Err("contradictory McuArch requirements with empty intersection".to_string());
                }
            }
            _ => {}
        }
    }

    if float_req == Some(true)
        && cell_bits_intersection
            .as_ref()
            .is_some_and(|s| !s.contains(&32))
    {
        return Err("contradictory FloatData(true) without 32-bit CellBits".to_string());
    }
    if let Some(exact) = exact_rom {
        if !exact.iter().any(|&b| b >= min_rom && b <= max_rom) {
            return Err("contradictory RomSize exact_bytes outside min..=max bounds".to_string());
        }
    }

    if !required_families.is_empty() {
        for ex_cg in group.exclusions.iter().chain(rule.exclusions.iter()) {
            if ex_cg.any_of.len() == 1 {
                if let MapCondition::EcuFamily(ex_fams) = &ex_cg.any_of[0] {
                    let ex_set: HashSet<String> =
                        ex_fams.iter().map(|s| s.trim().to_ascii_lowercase()).collect();
                    if required_families.iter().all(|req| ex_set.contains(req)) {
                        return Err("required EcuFamily is completely excluded by rule/group exclusions".to_string());
                    }
                }
            }
        }
    }

    Ok(())
}

/// Validates schema integrity, uniqueness, condition semantics, and intra-rule consistency of `db`.
pub fn validate_classifier_db(db: &MapClassifierDb) -> RulepackValidationReport {
    let mut id_counts: BTreeMap<String, usize> = BTreeMap::new();
    for group in &db.groups {
        for rule in &group.rules {
            let trimmed = rule.id.trim();
            if !trimmed.is_empty() {
                *id_counts.entry(trimmed.to_string()).or_insert(0) += 1;
            }
        }
    }

    let duplicate_rule_ids: Vec<String> = id_counts
        .into_iter()
        .filter(|(_, count)| *count > 1)
        .map(|(id, _)| id)
        .collect();
    let dup_set: HashSet<&str> = duplicate_rule_ids.iter().map(String::as_str).collect();

    let mut issues = Vec::new();
    let mut rejected_set: BTreeSet<String> = BTreeSet::new();

    if db.schema_version != SUPPORTED_RULEPACK_SCHEMA_VERSION {
        issues.push(RuleValidationIssue {
            severity: RuleValidationSeverity::Error,
            group_name: String::new(),
            rule_id: None,
            message: format!(
                "Unsupported rulepack schema_version {} (expected {})",
                db.schema_version, SUPPORTED_RULEPACK_SCHEMA_VERSION
            ),
        });
        for group in &db.groups {
            for rule in &group.rules {
                let rid = rule.id.trim();
                if !rid.is_empty() {
                    rejected_set.insert(rid.to_string());
                }
            }
        }
        return RulepackValidationReport {
            is_valid: false,
            duplicate_rule_ids,
            rejected_rule_ids: rejected_set.into_iter().collect(),
            issues,
        };
    }

    for group in &db.groups {
        let mut group_err: Option<String> = None;
        if let Err(e) = validate_condition_groups_list(&group.preconditions, "group precondition") {
            group_err = Some(e);
        } else if let Err(e) = validate_condition_groups_list(&group.exclusions, "group exclusion") {
            group_err = Some(e);
        }
        if let Some(ref msg) = group_err {
            issues.push(RuleValidationIssue {
                severity: RuleValidationSeverity::Error,
                group_name: group.name.clone(),
                rule_id: None,
                message: msg.clone(),
            });
        }

        for rule in &group.rules {
            let rid = rule.id.trim();
            if let Some(ref gmsg) = group_err {
                if !rid.is_empty() {
                    rejected_set.insert(rid.to_string());
                }
                issues.push(RuleValidationIssue {
                    severity: RuleValidationSeverity::Error,
                    group_name: group.name.clone(),
                    rule_id: (!rid.is_empty()).then(|| rid.to_string()),
                    message: format!("rejected by invalid group condition: {gmsg}"),
                });
                continue;
            }
            if rid.is_empty() {
                issues.push(RuleValidationIssue {
                    severity: RuleValidationSeverity::Error,
                    group_name: group.name.clone(),
                    rule_id: None,
                    message: "rule ID cannot be empty".to_string(),
                });
                continue;
            }
            if dup_set.contains(rid) {
                rejected_set.insert(rid.to_string());
                issues.push(RuleValidationIssue {
                    severity: RuleValidationSeverity::Error,
                    group_name: group.name.clone(),
                    rule_id: Some(rid.to_string()),
                    message: format!("duplicate rule ID '{rid}' across rulepack"),
                });
                continue;
            }
            if rule.proposal.role_name.trim().is_empty() {
                rejected_set.insert(rid.to_string());
                issues.push(RuleValidationIssue {
                    severity: RuleValidationSeverity::Error,
                    group_name: group.name.clone(),
                    rule_id: Some(rid.to_string()),
                    message: "proposal role_name cannot be empty".to_string(),
                });
                continue;
            }
            if !rule.proposal.factor.is_finite() || !rule.proposal.offset.is_finite() {
                rejected_set.insert(rid.to_string());
                issues.push(RuleValidationIssue {
                    severity: RuleValidationSeverity::Error,
                    group_name: group.name.clone(),
                    rule_id: Some(rid.to_string()),
                    message: "proposal factor/offset must be finite".to_string(),
                });
                continue;
            }

            let has_valid_path = !rule.condition_groups.is_empty()
                || rule.any_of_paths.iter().any(|p| !p.is_empty());
            if !has_valid_path {
                rejected_set.insert(rid.to_string());
                issues.push(RuleValidationIssue {
                    severity: RuleValidationSeverity::Error,
                    group_name: group.name.clone(),
                    rule_id: Some(rid.to_string()),
                    message: "rule must specify at least one condition group or alternative path".to_string(),
                });
                continue;
            }

            if let Err(msg) = validate_condition_groups_list(&rule.condition_groups, "condition_groups")
                .and_then(|_| validate_condition_groups_list(&rule.exclusions, "exclusions"))
                .and_then(|_| {
                    validate_condition_groups_list(
                        &rule.supporting_conditions,
                        "supporting_conditions",
                    )
                })
                .and_then(|_| {
                    for (pi, path) in rule.any_of_paths.iter().enumerate() {
                        if path.is_empty() {
                            return Err(format!("any_of_paths[{pi}] cannot be empty"));
                        }
                        validate_condition_groups_list(path, &format!("any_of_paths[{pi}]"))?;
                    }
                    Ok(())
                })
                .and_then(|_| check_rule_contradictions(group, rule))
                .and_then(|_| {
                    let req = compute_rule_requirement(group, rule);
                    if let Some(tier) = rule.specificity_tier.or(group.specificity_tier) {
                        if matches!(
                            tier,
                            SpecificityTier::ExactVariant | SpecificityTier::ExactEcuIdentity
                        ) && req < IdentityRequirement::ExactIdentity
                        {
                            return Err(format!(
                                "specificity tier {} requires ExactIdentity requirement",
                                tier.as_str()
                            ));
                        }
                        if tier == SpecificityTier::EcuFamily
                            && req < IdentityRequirement::FamilyLevel
                        {
                            return Err(
                                "specificity tier EcuFamily requires at least FamilyLevel requirement"
                                    .to_string(),
                            );
                        }
                    }
                    Ok(())
                })
            {
                rejected_set.insert(rid.to_string());
                issues.push(RuleValidationIssue {
                    severity: RuleValidationSeverity::Error,
                    group_name: group.name.clone(),
                    rule_id: Some(rid.to_string()),
                    message: msg,
                });
            }
        }
    }

    RulepackValidationReport {
        is_valid: issues.is_empty(),
        duplicate_rule_ids,
        rejected_rule_ids: rejected_set.into_iter().collect(),
        issues,
    }
}
