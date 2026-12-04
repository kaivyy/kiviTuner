//! Six-criterion independent corroboration, DSU clustering, and 12D profile summarization.

use std::collections::{BTreeMap, BTreeSet};

use super::canonical::EvidenceRecord;
use super::schema::*;
use super::store::EvidenceStore;

impl EvidenceStore {
    fn shares_explicit_non_independent_edge(&self, a: &EvidenceRecord, b: &EvidenceRecord) -> bool {
        let check = |src: &EvidenceRecord, dst_id: &str| {
            src.relations.iter().any(|r| match r {
                EvidenceRelation::SharedOrigin {
                    peer_evidence_id, ..
                }
                | EvidenceRelation::PotentialSharedUpstream {
                    peer_evidence_id, ..
                } => peer_evidence_id == dst_id,
                EvidenceRelation::DuplicateContentOf {
                    canonical_evidence_id,
                } => canonical_evidence_id == dst_id,
                EvidenceRelation::DerivedFrom { .. } | EvidenceRelation::Contradicts { .. } => {
                    false
                }
            })
        };
        check(a, &b.evidence_id)
            || check(b, &a.evidence_id)
            || a.duplicate_aliases.contains(&b.evidence_id)
            || b.duplicate_aliases.contains(&a.evidence_id)
    }

    /// Evaluates all six Slice 1 criteria for whether two evidence records independently corroborate.
    pub fn can_corroborate(&self, a_id: &str, b_id: &str) -> CorroborationDecision {
        let mut reasons = Vec::new();
        if a_id == b_id {
            reasons.push("same evidence record cannot self-corroborate".to_string());
            return CorroborationDecision {
                is_independent: false,
                denial_reasons: reasons,
            };
        }
        let Some(a) = self.records.get(a_id) else {
            reasons.push(format!("missing evidence record '{a_id}'"));
            return CorroborationDecision {
                is_independent: false,
                denial_reasons: reasons,
            };
        };
        let Some(b) = self.records.get(b_id) else {
            reasons.push(format!("missing evidence record '{b_id}'"));
            return CorroborationDecision {
                is_independent: false,
                denial_reasons: reasons,
            };
        };

        // 5 & 6. Dimension, target claim, polarity, and complete provenance.
        if a.dimension != b.dimension {
            reasons.push(format!(
                "dimension mismatch ({} vs {})",
                a.dimension.as_str(),
                b.dimension.as_str()
            ));
        }
        if a.canonical_target_key != b.canonical_target_key {
            reasons.push("canonical target keys differ".to_string());
        }
        if a.polarity != EvidencePolarity::Supports || b.polarity != EvidencePolarity::Supports {
            reasons.push("both records must carry Supports polarity".to_string());
        }
        if !a.has_valid_provenance() || !b.has_valid_provenance() {
            reasons
                .push("missing or malformed provenance never establishes independence".to_string());
        }

        // 1. Ancestry separation.
        let anc_a = self.transitive_ancestors(a_id);
        let anc_b = self.transitive_ancestors(b_id);
        if anc_a.contains(b_id) || anc_b.contains(a_id) {
            reasons.push("direct or indirect DerivedFrom ancestry connects records".to_string());
        }

        // 2. Disjoint SignalRoots across ancestry closure.
        let roots_a = self.effective_signal_roots(a_id);
        let roots_b = self.effective_signal_roots(b_id);
        if roots_a.intersection(&roots_b).next().is_some() {
            reasons.push("shared SignalRoot across records or ancestors".to_string());
        }

        // 3 & 4. Duplicates & shared-origin / upstream assumptions.
        if a.canonical_key() == b.canonical_key() {
            reasons.push("duplicate canonical evidence identity".to_string());
        }
        if self.shares_explicit_non_independent_edge(a, b) {
            reasons.push(
                "explicit SharedOrigin, PotentialSharedUpstream, or DuplicateContentOf link"
                    .to_string(),
            );
        }
        if a.derived_only
            && b.derived_only
            && a.canonical_artifact_digest == b.canonical_artifact_digest
        {
            reasons.push("two derived-only hypotheses from the same artifact cannot independently corroborate".to_string());
        }

        CorroborationDecision {
            is_independent: reasons.is_empty(),
            denial_reasons: reasons,
        }
    }

    /// Counts independent supporting source clusters on `dimension` (optionally filtered to `target_key`).
    ///
    /// - Only direct (`!derived_only`), `Supports`, valid-provenance records enter connected-component counting.
    /// - Derived-only supporting priors are tracked separately in `corroborating_disjoint_priors` only if
    ///   their effective roots & ancestry are completely disjoint from the direct clusters.
    pub fn independent_source_count(
        &self,
        target_key: Option<&str>,
        dimension: ConfidenceDimension,
    ) -> IndependentSourceReport {
        let mut direct_ids = Vec::new();
        let mut derived_candidates = Vec::new();
        let mut excluded_incomplete = Vec::new();
        let mut contradicting_ids = Vec::new();
        let mut total_supporting_records = 0usize;

        for (id, rec) in &self.records {
            if rec.dimension != dimension {
                continue;
            }
            if let Some(tk) = target_key {
                if rec.canonical_target_key != tk {
                    continue;
                }
            }
            match rec.polarity {
                EvidencePolarity::Contradicts => contradicting_ids.push(id.clone()),
                EvidencePolarity::Supports => {
                    total_supporting_records += 1;
                    if !rec.has_valid_provenance() {
                        excluded_incomplete.push(id.clone());
                    } else if rec.derived_only {
                        derived_candidates.push(id.clone());
                    } else {
                        direct_ids.push(id.clone());
                    }
                }
                EvidencePolarity::Neutral => {
                    if rec.verification_status == VerificationStatus::CheckedFailed {
                        contradicting_ids.push(id.clone());
                    }
                }
            }
        }

        // Connected components over direct supporting records: edge exists iff !can_corroborate.
        let n = direct_ids.len();
        let mut parent: Vec<usize> = (0..n).collect();
        for i in 0..n {
            for j in (i + 1)..n {
                if !self
                    .can_corroborate(&direct_ids[i], &direct_ids[j])
                    .is_independent
                {
                    dsu_union(&mut parent, i, j);
                }
            }
        }
        let mut cluster_reps = Vec::new();
        let mut seen_roots = BTreeSet::new();
        for i in 0..n {
            let root = dsu_find(&mut parent, i);
            if seen_roots.insert(root) {
                cluster_reps.push(direct_ids[root].clone());
            }
        }

        // Count derived priors that agree cleanly and are root/ancestry-disjoint from all direct evidence.
        let mut direct_root_union = BTreeSet::new();
        for did in &direct_ids {
            direct_root_union.extend(self.effective_signal_roots(did));
        }
        let mut derived_prior_ids = Vec::new();
        for pid in &derived_candidates {
            let p_roots = self.effective_signal_roots(pid);
            let p_anc = self.transitive_ancestors(pid);
            let shares_anc = direct_ids.iter().any(|d| p_anc.contains(d));
            let shares_root = p_roots.intersection(&direct_root_union).next().is_some();
            if !shares_anc && !shares_root {
                derived_prior_ids.push(pid.clone());
            }
        }

        IndependentSourceReport {
            dimension,
            direct_independent_source_count: cluster_reps.len(),
            corroborating_disjoint_priors: derived_prior_ids.len(),
            total_supporting_records,
            direct_supporting_ids: direct_ids,
            cluster_representatives: cluster_reps,
            derived_prior_ids,
            excluded_incomplete_provenance_ids: excluded_incomplete,
            contradicting_ids,
        }
    }

    /// Aggregates a single [`ConfidenceDimension`] deterministically without cross-dimension leakage.
    pub fn summarize_dimension(
        &self,
        target_key: Option<&str>,
        dimension: ConfidenceDimension,
    ) -> DimensionStateEntry {
        let src = self.independent_source_count(target_key, dimension);

        let mut supporting = Vec::new();
        let mut contradicting = src.contradicting_ids.clone();
        let mut notes = Vec::new();
        let mut best_positive = DimensionConfidence::Unknown;

        for (id, rec) in &self.records {
            if rec.dimension != dimension {
                continue;
            }
            if let Some(tk) = target_key {
                if rec.canonical_target_key != tk {
                    continue;
                }
            }
            let has_contradict_edge = rec
                .relations
                .iter()
                .any(|r| matches!(r, EvidenceRelation::Contradicts { .. }))
                || !rec.contradictions.is_empty();
            if rec.polarity == EvidencePolarity::Contradicts
                || rec.verification_status == VerificationStatus::CheckedFailed
                || has_contradict_edge
            {
                if !contradicting.contains(id) {
                    contradicting.push(id.clone());
                }
                notes.push(format!(
                    "contradiction({}): {}",
                    rec.producer_id, rec.summary
                ));
                continue;
            }
            if rec.polarity != EvidencePolarity::Supports {
                continue;
            }
            supporting.push(id.clone());

            let candidate_level = if !rec.has_valid_provenance() {
                DimensionConfidence::Unverified
            } else if rec.derived_only {
                rec.max_cap.cap_positive(DimensionConfidence::Probable)
            } else {
                match (rec.source_tier, rec.verification_status) {
                    (
                        SourceAuthorityTier::TierA | SourceAuthorityTier::TierB,
                        VerificationStatus::CheckedValid,
                    ) => DimensionConfidence::Verified,
                    (SourceAuthorityTier::TierA | SourceAuthorityTier::TierB, _) => {
                        DimensionConfidence::Probable
                    }
                    (SourceAuthorityTier::TierC, VerificationStatus::CheckedValid) => {
                        DimensionConfidence::Probable
                    }
                    (
                        SourceAuthorityTier::TierC,
                        VerificationStatus::Unverified | VerificationStatus::NotEvaluated,
                    ) => DimensionConfidence::WeakEvidence,
                    (_, VerificationStatus::CheckedFailed) => DimensionConfidence::Contradicted,
                }
            }
            .cap_positive(rec.max_cap);

            if candidate_level.positive_rank() > best_positive.positive_rank() {
                best_positive = candidate_level;
            }
        }

        if !src.excluded_incomplete_provenance_ids.is_empty() {
            notes.push(format!(
                "{} supporting record(s) excluded from independent source count due to missing/malformed provenance",
                src.excluded_incomplete_provenance_ids.len()
            ));
        }

        supporting.sort();
        contradicting.sort();
        contradicting.dedup();

        // Contradictions are NEVER suppressed or averaged away by positive evidence!
        let confidence = if !contradicting.is_empty() {
            DimensionConfidence::Contradicted
        } else {
            best_positive
        };

        DimensionStateEntry {
            confidence,
            supporting_evidence_ids: supporting,
            contradicting_evidence_ids: contradicting,
            direct_independent_source_count: src.direct_independent_source_count,
            corroborating_disjoint_priors: src.corroborating_disjoint_priors,
            notes,
        }
    }

    /// Computes a full 12-dimension [`ConfidenceProfile`] for `target_key`.
    pub fn build_profile(&self, target_key: impl Into<String>) -> ConfidenceProfile {
        let tk = target_key.into();
        let mut dimensions = BTreeMap::new();
        for dim in ConfidenceDimension::ALL {
            dimensions.insert(dim, self.summarize_dimension(Some(&tk), dim));
        }
        ConfidenceProfile {
            contract_version: PROVENANCE_CONTRACT_VERSION,
            target_key: tk,
            dimensions,
        }
    }
}

fn dsu_find(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

fn dsu_union(parent: &mut [usize], a: usize, b: usize) {
    let ra = dsu_find(parent, a);
    let rb = dsu_find(parent, b);
    if ra != rb {
        if ra < rb {
            parent[rb] = ra;
        } else {
            parent[ra] = rb;
        }
    }
}
