//! Rule-based semantic map classifier for blind calibration candidates.
//!
//! Assigns transparent `"Suspected ..."` role/unit/scaling proposals using
//! composable OR/AND condition groups, 3x3 extrema localization, axis bounds,
//! and optional ROM byte/ASCII signatures.


use std::collections::{HashMap, HashSet};

use crate::blind_automap::BlindTable;

#[path = "map_classifier_schema.rs"]
mod schema;
#[path = "map_classifier_signature.rs"]
mod signature;
#[path = "map_classifier_identity.rs"]
mod identity;
#[path = "map_classifier_validation.rs"]
mod validation;
#[path = "map_classifier_resolution.rs"]
mod resolution;
#[cfg(test)]
#[path = "map_classifier_strict.rs"]
mod strict;

pub use identity::{
    build_identity_conflict_classification, classify_mcu_arch_verification,
    classify_mcu_arch_verification_with_xref, detect_identity_isa_contradiction,
    expected_cpu_arches_for_family, expected_mcu_arches_for_family, matches_ecu_family,
    matches_ecu_variant, matches_mcu_arch, mcu_arch_is_family_derived_only,
    mcu_arch_matches_cpu_arch, reconcile_fingerprint_with_isa, reconciled_fingerprint_from_rom,
    reconciled_fingerprint_from_rom_with_reports, ClassifierIdentityContext,
};
pub use schema::*;
pub use signature::{
    eval_legacy_ascii_strict, eval_legacy_pattern_strict, eval_signature_spec,
    extract_rom_ascii_index, validate_signature_spec, validate_wildcard_signature,
};
pub use validation::{check_axis_direction, validate_classifier_db};

use resolution::{resolve_matched_candidates, MatchedCandidate};
use validation::{
    compute_group_requirement, compute_rule_requirement, compute_rule_specificity_tier,
};

fn check_bound_usize(val: usize, min_v: Option<usize>, max_v: Option<usize>) -> bool {
    min_v.is_none_or(|lo| val >= lo) && max_v.is_none_or(|hi| val <= hi)
}

fn check_bound_f64(val: f64, min_v: Option<f64>, max_v: Option<f64>) -> bool {
    min_v.is_none_or(|lo| val >= lo) && max_v.is_none_or(|hi| val <= hi)
}

struct RomPredicateCache<'a> {
    rom: Option<&'a [u8]>,
    tokens: Vec<RomAsciiToken>,
    runs: Vec<RomPrintableRun>,
    patterns: HashMap<&'a str, bool>,
    ascii: HashMap<&'a str, bool>,
    signatures: HashMap<&'a SignatureSpec, bool>,
}

impl<'a> RomPredicateCache<'a> {
    fn collect_cond<'b>(
        cond: &'a MapCondition,
        rom: Option<&'a [u8]>,
        tokens: &[RomAsciiToken],
        runs: &[RomPrintableRun],
        patterns: &'b mut HashMap<&'a str, bool>,
        ascii: &'b mut HashMap<&'a str, bool>,
        signatures: &'b mut HashMap<&'a SignatureSpec, bool>,
    ) {
        match cond {
            MapCondition::RomPatternPresent(pat) => {
                patterns.entry(pat.as_str()).or_insert_with(|| {
                    rom.is_some_and(|bytes| eval_legacy_pattern_strict(bytes, pat))
                });
            }
            MapCondition::RomAsciiContains(text) => {
                ascii.entry(text.as_str()).or_insert_with(|| {
                    rom.is_some_and(|bytes| eval_legacy_ascii_strict(bytes, tokens, text))
                });
            }
            MapCondition::Signature(spec) => {
                signatures.entry(spec).or_insert_with(|| {
                    rom.is_some_and(|bytes| eval_signature_spec(bytes, tokens, runs, spec))
                });
            }
            MapCondition::Not(inner) => {
                Self::collect_cond(inner, rom, tokens, runs, patterns, ascii, signatures);
            }
            _ => {}
        }
    }

    fn collect_groups<'b>(
        groups: &'a [ConditionGroup],
        rom: Option<&'a [u8]>,
        tokens: &[RomAsciiToken],
        runs: &[RomPrintableRun],
        patterns: &'b mut HashMap<&'a str, bool>,
        ascii: &'b mut HashMap<&'a str, bool>,
        signatures: &'b mut HashMap<&'a SignatureSpec, bool>,
    ) {
        for cg in groups {
            for cond in &cg.any_of {
                Self::collect_cond(cond, rom, tokens, runs, patterns, ascii, signatures);
            }
        }
    }

    fn build(rom: Option<&'a [u8]>, db: &'a MapClassifierDb) -> Self {
        let (tokens, runs) = rom
            .map(extract_rom_ascii_index)
            .unwrap_or_else(|| (Vec::new(), Vec::new()));
        let mut patterns = HashMap::new();
        let mut ascii = HashMap::new();
        let mut signatures = HashMap::new();
        for group in &db.groups {
            Self::collect_groups(
                &group.preconditions,
                rom,
                &tokens,
                &runs,
                &mut patterns,
                &mut ascii,
                &mut signatures,
            );
            Self::collect_groups(
                &group.exclusions,
                rom,
                &tokens,
                &runs,
                &mut patterns,
                &mut ascii,
                &mut signatures,
            );
            for rule in &group.rules {
                Self::collect_groups(
                    &rule.condition_groups,
                    rom,
                    &tokens,
                    &runs,
                    &mut patterns,
                    &mut ascii,
                    &mut signatures,
                );
                Self::collect_groups(
                    &rule.exclusions,
                    rom,
                    &tokens,
                    &runs,
                    &mut patterns,
                    &mut ascii,
                    &mut signatures,
                );
                Self::collect_groups(
                    &rule.supporting_conditions,
                    rom,
                    &tokens,
                    &runs,
                    &mut patterns,
                    &mut ascii,
                    &mut signatures,
                );
                for path in &rule.any_of_paths {
                    Self::collect_groups(
                        path,
                        rom,
                        &tokens,
                        &runs,
                        &mut patterns,
                        &mut ascii,
                        &mut signatures,
                    );
                }
            }
        }
        Self {
            rom,
            tokens,
            runs,
            patterns,
            ascii,
            signatures,
        }
    }

    fn eval_pattern(&self, pat: &str) -> bool {
        if let Some(&cached) = self.patterns.get(pat) {
            return cached;
        }
        self.rom
            .is_some_and(|bytes| eval_legacy_pattern_strict(bytes, pat))
    }

    fn eval_ascii(&self, text: &str) -> bool {
        if let Some(&cached) = self.ascii.get(text) {
            return cached;
        }
        self.rom
            .is_some_and(|bytes| eval_legacy_ascii_strict(bytes, &self.tokens, text))
    }

    fn eval_signature(&self, spec: &SignatureSpec) -> bool {
        if let Some(&cached) = self.signatures.get(spec) {
            return cached;
        }
        self.rom
            .is_some_and(|bytes| eval_signature_spec(bytes, &self.tokens, &self.runs, spec))
    }
}

fn evaluate_condition(
    cond: &MapCondition,
    table: &BlindTable,
    rom_cache: &RomPredicateCache<'_>,
    identity_context: &ClassifierIdentityContext,
    min_reg: ExtremaRegion,
    max_reg: ExtremaRegion,
) -> bool {
    match cond {
        MapCondition::Dimensions {
            min_rows,
            max_rows,
            min_cols,
            max_cols,
        } => {
            check_bound_usize(table.rows, *min_rows, *max_rows)
                && check_bound_usize(table.cols, *min_cols, *max_cols)
        }
        MapCondition::CellBits(bits) => bits.contains(&table.cell_bits),
        MapCondition::RawRange {
            min_lo,
            min_hi,
            max_lo,
            max_hi,
        } => {
            check_bound_f64(table.raw_min, *min_lo, *min_hi)
                && check_bound_f64(table.raw_max, *max_lo, *max_hi)
        }
        MapCondition::AxisBounds {
            axis,
            first_min,
            first_max,
            last_min,
            last_max,
        } => {
            let ax = match axis {
                AxisSelector::X => table.x_axis.as_ref(),
                AxisSelector::Y => table.y_axis.as_ref(),
            };
            let Some(ax) = ax else {
                return false;
            };
            let (Some(&first), Some(&last)) = (ax.values.first(), ax.values.last()) else {
                return false;
            };
            check_bound_f64(first, *first_min, *first_max)
                && check_bound_f64(last, *last_min, *last_max)
        }
        MapCondition::MaxPositionMask(mask) => mask[max_reg.index()],
        MapCondition::MinPositionMask(mask) => mask[min_reg.index()],
        MapCondition::RomPatternPresent(pat) => rom_cache.eval_pattern(pat),
        MapCondition::RomAsciiContains(text) => rom_cache.eval_ascii(text),
        MapCondition::Signature(spec) => rom_cache.eval_signature(spec),
        MapCondition::EcuFamily(allowed) => matches_ecu_family(identity_context, allowed),
        MapCondition::EcuVariant(allowed) => matches_ecu_variant(identity_context, allowed),
        MapCondition::McuArch(allowed) => matches_mcu_arch(identity_context, allowed),
        MapCondition::RomSize {
            min_bytes,
            max_bytes,
            exact_bytes,
        } => {
            let Some(len) = identity_context
                .rom_len
                .or_else(|| rom_cache.rom.map(|r| r.len()))
            else {
                return false;
            };
            check_bound_usize(len, *min_bytes, *max_bytes)
                && (exact_bytes.is_empty() || exact_bytes.contains(&len))
        }
        MapCondition::AddressRange { min_addr, max_addr } => {
            if let (Some(lo), Some(hi)) = (min_addr, max_addr) {
                if lo > hi {
                    return false;
                }
            }
            let span = table
                .rows
                .max(1)
                .saturating_mul(table.cols.max(1))
                .saturating_mul((table.cell_bits as usize / 8).max(1));
            let end_addr = table.address.saturating_add(span.saturating_sub(1));
            min_addr.is_none_or(|lo| table.address >= lo)
                && max_addr.is_none_or(|hi| end_addr <= hi)
        }
        MapCondition::Endianness { little_endian } => table.little_endian == *little_endian,
        MapCondition::Signedness { is_signed } => table.is_signed == *is_signed,
        MapCondition::FloatData { is_float } => table.is_float == *is_float,
        MapCondition::AxisDirection { axis, direction } => {
            let ax = match axis {
                AxisSelector::X => table.x_axis.as_ref(),
                AxisSelector::Y => table.y_axis.as_ref(),
            };
            ax.is_some_and(|a| check_axis_direction(&a.values, *direction))
        }
        MapCondition::IsCurve(expected) => {
            let is_curve = table.rows <= 1 && table.cols >= 2;
            is_curve == *expected
        }
        MapCondition::Not(inner) => !evaluate_condition(
            inner,
            table,
            rom_cache,
            identity_context,
            min_reg,
            max_reg,
        ),
    }
}

fn evaluate_groups(
    groups: &[ConditionGroup],
    table: &BlindTable,
    rom_cache: &RomPredicateCache<'_>,
    identity_context: &ClassifierIdentityContext,
    min_reg: ExtremaRegion,
    max_reg: ExtremaRegion,
) -> bool {
    groups.iter().all(|g| {
        !g.any_of.is_empty()
            && g.any_of.iter().any(|c| {
                evaluate_condition(c, table, rom_cache, identity_context, min_reg, max_reg)
            })
    })
}

fn evaluate_any_exclusion(
    exclusions: &[ConditionGroup],
    table: &BlindTable,
    rom_cache: &RomPredicateCache<'_>,
    identity_context: &ClassifierIdentityContext,
    min_reg: ExtremaRegion,
    max_reg: ExtremaRegion,
) -> bool {
    exclusions.iter().any(|g| {
        !g.any_of.is_empty()
            && g.any_of.iter().any(|c| {
                evaluate_condition(c, table, rom_cache, identity_context, min_reg, max_reg)
            })
    })
}

#[path = "map_classifier_rules.rs"]
mod rules;

/// Precompiled ROM-level predicate cache for fast batch [`MapClassifierDb`] evaluation.
///
/// Precomputes every `RomPatternPresent` and `RomAsciiContains` check once per ROM so
/// classifying thousands of tables on 4-8 MiB modern ECUs avoids O(N_tables * ROM_len) rescans.
pub struct PreparedMapClassifier<'a> {
    db: &'a MapClassifierDb,
    is_builtin_db: bool,
    rom_cache: RomPredicateCache<'a>,
    identity_context: ClassifierIdentityContext,
    validation_report: RulepackValidationReport,
    rejected_ids: HashSet<String>,
    pre_blocked_reasons: Vec<String>,
    active_groups: Vec<&'a RuleGroup>,
}

fn group_precondition_possible(
    group: &RuleGroup,
    cache: &RomPredicateCache<'_>,
    ctx: &ClassifierIdentityContext,
) -> bool {
    if ctx.allows_requirement(compute_group_requirement(group)).is_err() {
        return false;
    }
    group.preconditions.iter().all(|cg| {
        if cg.any_of.is_empty() {
            return false;
        }
        let all_rom_or_id = cg.any_of.iter().all(|c| {
            matches!(
                c,
                MapCondition::RomPatternPresent(_)
                    | MapCondition::RomAsciiContains(_)
                    | MapCondition::Signature(_)
                    | MapCondition::EcuFamily(_)
                    | MapCondition::EcuVariant(_)
                    | MapCondition::McuArch(_)
                    | MapCondition::RomSize { .. }
            )
        });
        if !all_rom_or_id {
            return true;
        }
        cg.any_of.iter().any(|c| match c {
            MapCondition::RomPatternPresent(p) => cache.eval_pattern(p),
            MapCondition::RomAsciiContains(t) => cache.eval_ascii(t),
            MapCondition::Signature(s) => cache.eval_signature(s),
            MapCondition::EcuFamily(f) => matches_ecu_family(ctx, f),
            MapCondition::EcuVariant(v) => matches_ecu_variant(ctx, v),
            MapCondition::McuArch(a) => matches_mcu_arch(ctx, a),
            MapCondition::RomSize {
                min_bytes,
                max_bytes,
                exact_bytes,
            } => ctx
                .rom_len
                .or_else(|| cache.rom.map(|r| r.len()))
                .is_some_and(|len| {
                    check_bound_usize(len, *min_bytes, *max_bytes)
                        && (exact_bytes.is_empty() || exact_bytes.contains(&len))
                }),
            _ => true,
        })
    })
}

/// Builds a reusable per-ROM classifier handle with Phase 1D.1 identity context, validation,
/// and cached ROM predicates.
pub fn prepare_classifier_with_context<'a>(
    rom: Option<&'a [u8]>,
    db: &'a MapClassifierDb,
    identity_context: ClassifierIdentityContext,
) -> PreparedMapClassifier<'a> {
    let validation_report = validate_classifier_db(db);
    let rejected_ids: HashSet<String> = validation_report
        .rejected_rule_ids
        .iter()
        .cloned()
        .collect();
    let rom_cache = RomPredicateCache::build(rom, db);
    let is_builtin_db = db
        .groups
        .iter()
        .any(|g| g.name == "Builtin Generic ECU Heuristics");
    let mut pre_blocked_reasons = Vec::new();
    if !validation_report.is_valid && rejected_ids.is_empty() {
        pre_blocked_reasons.push("rulepack validation failed".to_string());
    }
    let mut active_groups = Vec::new();
    for g in &db.groups {
        let group_req = compute_group_requirement(g);
        if let Err(reason) = identity_context.allows_requirement(group_req) {
            pre_blocked_reasons.push(format!("{}: {reason}", g.name));
            continue;
        }
        if group_precondition_possible(g, &rom_cache, &identity_context) {
            active_groups.push(g);
        }
    }
    PreparedMapClassifier {
        db,
        is_builtin_db,
        rom_cache,
        identity_context,
        validation_report,
        rejected_ids,
        pre_blocked_reasons,
        active_groups,
    }
}

/// Builds a reusable per-ROM classifier handle deriving identity from `rom` via Phase 1D.1 detectors.
pub fn prepare_classifier<'a>(
    rom: Option<&'a [u8]>,
    db: &'a MapClassifierDb,
) -> PreparedMapClassifier<'a> {
    let identity_context = match rom {
        Some(bytes) => ClassifierIdentityContext::from_rom(bytes),
        None => ClassifierIdentityContext::unknown(None),
    };
    prepare_classifier_with_context(rom, db, identity_context)
}

impl<'a> PreparedMapClassifier<'a> {
    /// Returns the Phase 1D.1 ECU identity context bound to this classifier handle.
    pub fn identity_context(&self) -> &ClassifierIdentityContext {
        &self.identity_context
    }

    /// Returns the rulepack validation diagnostics emitted for this classifier database.
    pub fn validation_report(&self) -> &RulepackValidationReport {
        &self.validation_report
    }

    /// Classifies `table` returning an explicit decision (`Matched`, `Conflict`, `Ambiguous`, or `Unmatched`).
    pub fn classify_detailed(&self, table: &BlindTable) -> ClassificationDecision {
        classify_with_context_detailed(
            table,
            self.active_groups.iter().copied(),
            self.is_builtin_db,
            &self.rom_cache,
            &self.identity_context,
            &self.rejected_ids,
            &self.pre_blocked_reasons,
        )
    }

    /// Classifies `table` using the precomputed per-ROM predicate cache and Phase 1D.1 identity gate.
    pub fn classify(&self, table: &BlindTable) -> Option<MapClassification> {
        match self.classify_detailed(table) {
            ClassificationDecision::Matched(c)
            | ClassificationDecision::Conflict(c)
            | ClassificationDecision::Ambiguous(c) => Some(c),
            ClassificationDecision::Unmatched { .. } => None,
        }
    }

    /// Returns the underlying database referenced by this prepared classifier.
    pub fn db(&self) -> &'a MapClassifierDb {
        self.db
    }
}

/// True for either boost-category spelling used in the rule packs.
fn is_boost_category(category: &str) -> bool {
    let c = category.trim().to_ascii_lowercase();
    c == "boost & turbo" || c == "boost & torque" || c.starts_with("boost")
}

fn is_naturally_aspirated_moto_family(ctx: &ClassifierIdentityContext) -> bool {
    if !matches!(
        ctx.identity_state,
        ClassifierIdentityState::Confirmed | ClassifierIdentityState::FamilyMatchUnverified
    ) {
        return false;
    }
    ctx.fingerprint.as_ref().is_some_and(|fp| {
        let f = fp.family.to_ascii_lowercase();
        !f.contains("turbo")
            && (f.contains("honda pgm-fi") || f.contains("suzuki denso") || f.starts_with("yamaha"))
    })
}

fn classify_with_context_detailed<'a, I>(
    table: &BlindTable,
    groups: I,
    is_builtin_db: bool,
    rom_cache: &RomPredicateCache<'_>,
    identity_context: &ClassifierIdentityContext,
    rejected_ids: &HashSet<String>,
    pre_blocked_reasons: &[String],
) -> ClassificationDecision
where
    I: IntoIterator<Item = &'a RuleGroup>,
{
    let (min_region, max_region) = classify_extrema_regions(&table.matrix);
    if identity_context.identity_state == ClassifierIdentityState::Conflict {
        return ClassificationDecision::Conflict(build_identity_conflict_classification(
            identity_context,
            min_region,
            max_region,
        ));
    }
    if is_builtin_db && (table.is_flat || (table.raw_max - table.raw_min).abs() < 1e-9) {
        return ClassificationDecision::Matched(MapClassification {
            rule_id: "flat_unused_table".to_string(),
            group_name: "Structural Filter".to_string(),
            role_name: "Flat / Unused Table".to_string(),
            category: "Unused & Flat".to_string(),
            unit: String::new(),
            equation: "X".to_string(),
            factor: 1.0,
            offset: 0.0,
            decimals: 0,
            min_region,
            max_region,
            is_proposal: true,
            rationale: "Constant cell matrix; excluded from Fuel/Ignition tuning suggestions".to_string(),
            status: ClassificationStatus::Matched,
            specificity_tier: SpecificityTier::RomStructural,
            conflicts: Vec::new(),
            competing_rule_ids: Vec::new(),
        });
    }

    let mut blocked_reasons = pre_blocked_reasons.to_vec();
    let mut matched_candidates: Vec<MatchedCandidate<'a>> = Vec::new();

    for group in groups {
        let group_req = compute_group_requirement(group);
        if let Err(reason) = identity_context.allows_requirement(group_req) {
            blocked_reasons.push(format!("{}: {reason}", group.name));
            continue;
        }
        if !evaluate_groups(
            &group.preconditions,
            table,
            rom_cache,
            identity_context,
            min_region,
            max_region,
        ) {
            continue;
        }
        if evaluate_any_exclusion(
            &group.exclusions,
            table,
            rom_cache,
            identity_context,
            min_region,
            max_region,
        ) {
            blocked_reasons.push(format!("{}: excluded by group exclusion condition", group.name));
            continue;
        }
        for rule in &group.rules {
            let rid = rule.id.trim();
            if rid.is_empty() || rejected_ids.contains(rid) {
                blocked_reasons.push(format!(
                    "{}: rejected invalid or duplicate rule",
                    if rid.is_empty() { "<empty>" } else { rid }
                ));
                continue;
            }
            let tier = compute_rule_specificity_tier(group, rule);
            // Both spellings occur: curated rules use "Boost & Turbo", the
            // generic builtin `boost_torque_target_16bit` uses "Boost & Torque".
            // Checking one let the other slip past the naturally-aspirated
            // motorcycle guard and get normalized to "Boost & Turbo" later.
            if tier == SpecificityTier::GenericFallback
                && is_boost_category(&rule.proposal.category)
                && is_naturally_aspirated_moto_family(identity_context)
            {
                continue;
            }
            let rule_req = compute_rule_requirement(group, rule);
            if let Err(reason) = identity_context.allows_requirement(rule_req) {
                blocked_reasons.push(format!("{}: {reason}", rule.id));
                continue;
            }
            let mandatory_ok = evaluate_groups(
                &rule.condition_groups,
                table,
                rom_cache,
                identity_context,
                min_region,
                max_region,
            );
            if !mandatory_ok {
                continue;
            }
            if !rule.any_of_paths.is_empty()
                && !rule.any_of_paths.iter().any(|path| {
                    !path.is_empty()
                        && evaluate_groups(
                            path,
                            table,
                            rom_cache,
                            identity_context,
                            min_region,
                            max_region,
                        )
                })
            {
                continue;
            }
            if evaluate_any_exclusion(
                &rule.exclusions,
                table,
                rom_cache,
                identity_context,
                min_region,
                max_region,
            ) {
                blocked_reasons.push(format!("{}: excluded by rule exclusion condition", rule.id));
                continue;
            }
            let supporting_hits = rule
                .supporting_conditions
                .iter()
                .filter(|cg| {
                    !cg.any_of.is_empty()
                        && cg.any_of.iter().any(|c| {
                            evaluate_condition(
                                c,
                                table,
                                rom_cache,
                                identity_context,
                                min_region,
                                max_region,
                            )
                        })
                })
                .count();
            matched_candidates.push(MatchedCandidate {
                group_name: &group.name,
                group,
                rule,
                tier,
                supporting_hits,
            });
        }
    }

    if matched_candidates.is_empty() {
        blocked_reasons.sort();
        blocked_reasons.dedup();
        return ClassificationDecision::Unmatched { blocked_reasons };
    }
    resolve_matched_candidates(&matched_candidates, min_region, max_region)
}

/// Evaluates `db` against `table` with an explicit [`ClassifierIdentityContext`].
pub fn classify_blind_table_with_context(
    table: &BlindTable,
    rom: Option<&[u8]>,
    db: &MapClassifierDb,
    identity_context: &ClassifierIdentityContext,
) -> ClassificationDecision {
    prepare_classifier_with_context(rom, db, identity_context.clone()).classify_detailed(table)
}

/// Evaluates `db` against `table` (and optional full `rom` bytes) and returns the
/// highest-priority matching semantic proposal or explicit conflict/ambiguity outcome.
pub fn classify_blind_table(
    table: &BlindTable,
    rom: Option<&[u8]>,
    db: &MapClassifierDb,
) -> Option<MapClassification> {
    let identity_context = match rom {
        Some(bytes) => ClassifierIdentityContext::from_rom(bytes),
        None => ClassifierIdentityContext::unknown(None),
    };
    match classify_blind_table_with_context(table, rom, db, &identity_context) {
        ClassificationDecision::Matched(c)
        | ClassificationDecision::Conflict(c)
        | ClassificationDecision::Ambiguous(c) => Some(c),
        ClassificationDecision::Unmatched { .. } => None,
    }
}
