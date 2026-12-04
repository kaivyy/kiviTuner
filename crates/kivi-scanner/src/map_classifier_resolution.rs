//! Deterministic multi-candidate resolution, cross-domain conflict detection, and ambiguity gates.

use std::collections::{BTreeSet, HashSet};

use super::schema::{
    ClassificationDecision, ClassificationStatus, ExtremaRegion, MapClassification, MapCondition,
    MapRule, RuleGroup, SpecificityTier,
};

pub(super) struct MatchedCandidate<'a> {
    pub group_name: &'a str,
    pub group: &'a RuleGroup,
    pub rule: &'a MapRule,
    pub tier: SpecificityTier,
    pub supporting_hits: usize,
}

fn format_proposal_equation_strict(factor: f64, offset: f64) -> String {
    if (factor - 1.0).abs() < 1e-12 && offset.abs() < 1e-12 {
        "X".to_string()
    } else if offset.abs() < 1e-12 {
        format!("X * {factor}")
    } else if offset > 0.0 {
        format!("X * {factor} + {offset}")
    } else {
        format!("X * {factor} - {}", -offset)
    }
}

pub(super) fn detect_cross_candidate_domain_conflicts(candidates: &[MatchedCandidate<'_>]) -> Vec<String> {
    let mut conflicts = Vec::new();
    let mut fam_intersection: Option<HashSet<String>> = None;
    let mut arch_intersection: Option<HashSet<String>> = None;
    let mut min_rom = 0usize;
    let mut max_rom = usize::MAX;
    let mut exact_rom: Option<HashSet<usize>> = None;

    for cand in candidates {
        for cg in cand
            .group
            .preconditions
            .iter()
            .chain(cand.rule.condition_groups.iter())
        {
            if cg.any_of.len() != 1 {
                continue;
            }
            match &cg.any_of[0] {
                MapCondition::EcuFamily(fams) => {
                    let cur: HashSet<String> =
                        fams.iter().map(|s| s.trim().to_ascii_lowercase()).collect();
                    fam_intersection = Some(match fam_intersection {
                        Some(prev) => prev.intersection(&cur).cloned().collect(),
                        None => cur,
                    });
                }
                MapCondition::McuArch(arches) => {
                    let cur: HashSet<String> = arches.iter().map(|a| format!("{a:?}")).collect();
                    arch_intersection = Some(match arch_intersection {
                        Some(prev) => prev.intersection(&cur).cloned().collect(),
                        None => cur,
                    });
                }
                MapCondition::RomSize {
                    min_bytes,
                    max_bytes,
                    exact_bytes,
                } => {
                    min_rom = min_rom.max(min_bytes.unwrap_or(0));
                    max_rom = max_rom.min(max_bytes.unwrap_or(usize::MAX));
                    if !exact_bytes.is_empty() {
                        let cur: HashSet<usize> = exact_bytes.iter().copied().collect();
                        exact_rom = Some(match exact_rom {
                            Some(prev) => prev.intersection(&cur).copied().collect(),
                            None => cur,
                        });
                    }
                }
                _ => {}
            }
        }
    }

    if fam_intersection.as_ref().is_some_and(HashSet::is_empty) {
        conflicts.push("Contradictory ECU family requirements across matched rules".to_string());
    }
    if arch_intersection.as_ref().is_some_and(HashSet::is_empty) {
        conflicts.push("Contradictory MCU architecture requirements across matched rules".to_string());
    }
    if min_rom > max_rom
        || exact_rom.as_ref().is_some_and(HashSet::is_empty)
        || exact_rom
            .as_ref()
            .is_some_and(|s| !s.iter().any(|&v| v >= min_rom && v <= max_rom))
    {
        conflicts.push("Contradictory ROM size constraints across matched rules".to_string());
    }

    conflicts
}

/// Resolves all matched candidates deterministically across specificity tiers, conflicts, and ties.
pub(super) fn resolve_matched_candidates(
    candidates: &[MatchedCandidate<'_>],
    min_region: ExtremaRegion,
    max_region: ExtremaRegion,
) -> ClassificationDecision {
    let mut all_ids: BTreeSet<String> = BTreeSet::new();
    for c in candidates {
        all_ids.insert(c.rule.id.clone());
    }

    let domain_conflicts = detect_cross_candidate_domain_conflicts(candidates);
    if !domain_conflicts.is_empty() {
        let competing_rule_ids: Vec<String> = all_ids.into_iter().collect();
        return ClassificationDecision::Conflict(MapClassification {
            rule_id: "rule_domain_conflict".to_string(),
            group_name: "Conflict Detection".to_string(),
            role_name: "Conflicting Classification Rules".to_string(),
            category: "Classification Conflict".to_string(),
            unit: String::new(),
            equation: "X".to_string(),
            factor: 1.0,
            offset: 0.0,
            decimals: 0,
            min_region,
            max_region,
            is_proposal: false,
            rationale: format!(
                "Contradictory rule domains matched ({}): {}",
                competing_rule_ids.join(", "),
                domain_conflicts.join("; ")
            ),
            status: ClassificationStatus::Conflict,
            specificity_tier: candidates.iter().map(|c| c.tier).max().unwrap_or_default(),
            conflicts: domain_conflicts,
            competing_rule_ids,
        });
    }

    let top_tier = candidates
        .iter()
        .map(|c| c.tier)
        .max()
        .unwrap_or(SpecificityTier::GenericFallback);
    let tier_cands: Vec<&MatchedCandidate<'_>> =
        candidates.iter().filter(|c| c.tier == top_tier).collect();

    let tier_id_set: HashSet<&str> = tier_cands.iter().map(|c| c.rule.id.as_str()).collect();
    let mut mutex_pairs: BTreeSet<String> = BTreeSet::new();
    let mut mutex_ids: BTreeSet<String> = BTreeSet::new();
    for c in &tier_cands {
        for excl in &c.rule.mutually_exclusive_with {
            if tier_id_set.contains(excl.as_str()) && excl.as_str() != c.rule.id.as_str() {
                let (a, b) = if c.rule.id.as_str() < excl.as_str() {
                    (c.rule.id.as_str(), excl.as_str())
                } else {
                    (excl.as_str(), c.rule.id.as_str())
                };
                mutex_pairs.insert(format!("Mutually exclusive rules matched: {a} vs {b}"));
                mutex_ids.insert(a.to_string());
                mutex_ids.insert(b.to_string());
            }
        }
    }
    if !mutex_pairs.is_empty() {
        let conflicts: Vec<String> = mutex_pairs.into_iter().collect();
        let competing_rule_ids: Vec<String> = mutex_ids.into_iter().collect();
        return ClassificationDecision::Conflict(MapClassification {
            rule_id: "rule_mutual_exclusion_conflict".to_string(),
            group_name: "Conflict Detection".to_string(),
            role_name: "Mutually Exclusive Rule Conflict".to_string(),
            category: "Classification Conflict".to_string(),
            unit: String::new(),
            equation: "X".to_string(),
            factor: 1.0,
            offset: 0.0,
            decimals: 0,
            min_region,
            max_region,
            is_proposal: false,
            rationale: conflicts.join("; "),
            status: ClassificationStatus::Conflict,
            specificity_tier: top_tier,
            conflicts,
            competing_rule_ids,
        });
    }

    let top_prio = tier_cands
        .iter()
        .map(|c| c.rule.proposal.priority)
        .max()
        .unwrap_or(0);
    let mut tied: Vec<&MatchedCandidate<'_>> = tier_cands
        .into_iter()
        .filter(|c| c.rule.proposal.priority == top_prio)
        .collect();
    tied.sort_by(|a, b| a.rule.id.cmp(&b.rule.id));

    let mut distinct_semantics: BTreeSet<(String, String)> = BTreeSet::new();
    let mut tied_ids: Vec<String> = Vec::with_capacity(tied.len());
    let mut conflict_descriptions = Vec::new();
    for c in &tied {
        distinct_semantics.insert((
            c.rule.proposal.role_name.trim().to_ascii_lowercase(),
            c.rule.proposal.category.trim().to_ascii_lowercase(),
        ));
        tied_ids.push(c.rule.id.clone());
        conflict_descriptions.push(format!(
            "{} -> {} [{}]",
            c.rule.id, c.rule.proposal.role_name, c.rule.proposal.category
        ));
    }

    if distinct_semantics.len() > 1 {
        return ClassificationDecision::Ambiguous(MapClassification {
            rule_id: "ambiguous_rule_tie".to_string(),
            group_name: "Ambiguity Gate".to_string(),
            role_name: "Ambiguous Classification".to_string(),
            category: "Ambiguous Match".to_string(),
            unit: String::new(),
            equation: "X".to_string(),
            factor: 1.0,
            offset: 0.0,
            decimals: 0,
            min_region,
            max_region,
            is_proposal: false,
            rationale: format!(
                "Ambiguous tie at tier {}, priority {}: {}",
                top_tier.as_str(),
                top_prio,
                conflict_descriptions.join("; ")
            ),
            status: ClassificationStatus::Ambiguous,
            specificity_tier: top_tier,
            conflicts: conflict_descriptions,
            competing_rule_ids: tied_ids,
        });
    }

    let winner = tied[0];
    let p = &winner.rule.proposal;
    let supporting_note = if winner.supporting_hits > 0 {
        format!("; {} supporting evidence group(s) satisfied", winner.supporting_hits)
    } else {
        String::new()
    };
    let competing = if tied_ids.len() > 1 {
        tied_ids
    } else {
        Vec::new()
    };
    ClassificationDecision::Matched(MapClassification {
        rule_id: winner.rule.id.clone(),
        group_name: winner.group_name.to_string(),
        role_name: p.role_name.clone(),
        category: p.category.clone(),
        unit: p.unit.clone(),
        equation: format_proposal_equation_strict(p.factor, p.offset),
        factor: p.factor,
        offset: p.offset,
        decimals: p.decimals,
        min_region,
        max_region,
        is_proposal: true,
        rationale: format!(
            "{} (matched rule '{}' in '{}' at {}{})",
            winner.rule.description,
            winner.rule.id,
            winner.group_name,
            winner.tier.as_str(),
            supporting_note
        ),
        status: ClassificationStatus::Matched,
        specificity_tier: winner.tier,
        conflicts: Vec::new(),
        competing_rule_ids: competing,
    })
}
