//! Deterministic `EvidenceStore` ingestion, canonical deduplication, and DAG ancestry queries.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use super::canonical::EvidenceRecord;
use super::schema::*;

/// Maximum hops allowed during bounded ancestry DFS/BFS traversal.
const MAX_ANCESTRY_HOPS: usize = 512;

/// Deterministic store tracking artifacts, canonical evidence records, DAG ancestry,
/// shared roots, duplicates, contradictions, and cycle rejections.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceStore {
    pub artifacts: BTreeMap<String, OriginArtifact>,
    pub records: BTreeMap<String, EvidenceRecord>,
    /// Exact canonical 5-tuple hash -> canonical keeper `evidence_id`.
    pub exact_dedup_index: BTreeMap<String, String>,
    pub cycle_rejections: Vec<CycleRejectionEvent>,
}

impl EvidenceStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers or updates an [`OriginArtifact`] deterministically.
    pub fn register_artifact(&mut self, mut artifact: OriginArtifact) {
        if artifact.timestamp_is_cryptographic_proof {
            // Defense-in-depth: timestamps require signed manifest verification, never assumed valid here.
            artifact.timestamp_is_cryptographic_proof = false;
        }
        self.artifacts
            .insert(artifact.artifact_id.clone(), artifact);
    }

    /// Inserts an [`EvidenceRecord`] deterministically and idempotently.
    ///
    /// Exact duplicates under `(evidence_type, producer_id, canonical_artifact_digest,
    /// canonical_target_key, normalized_payload_digest)` are folded into the lexicographically
    /// earliest keeper ID so the store state is order-independent.
    /// Missing/incomplete provenance records are never merged into each other or counted as
    /// independent corroborators.
    pub fn insert_record(&mut self, mut record: EvidenceRecord) -> InsertRecordOutcome {
        record.duplicate_aliases.sort();
        record.duplicate_aliases.dedup();
        let raw_id = record.evidence_id.trim().to_string();
        if raw_id.is_empty() {
            let synthetic_id = format!("malformed_id_{}", self.records.len() + 1);
            record.evidence_id = synthetic_id.clone();
            record.provenance_complete = false;
            record.signal_roots.push(SignalRoot::MalformedOrMissing {
                reason: "empty evidence_id".to_string(),
            });
            self.records.insert(synthetic_id.clone(), record);
            return InsertRecordOutcome::PreservedNonEquivalent {
                record_id: synthetic_id,
                reason: "malformed empty evidence_id preserved without merging".to_string(),
            };
        }

        // Verify any inline DerivedFrom relations do not introduce cycles before storing.
        let inline_parents: Vec<String> = record
            .direct_parents()
            .into_iter()
            .map(ToOwned::to_owned)
            .collect();
        for p in &inline_parents {
            if p == &raw_id || self.would_create_cycle(&raw_id, p) {
                self.cycle_rejections.push(CycleRejectionEvent {
                    attempted_child: raw_id.clone(),
                    attempted_parent: p.clone(),
                    cycle_path: vec![raw_id.clone(), p.clone(), raw_id.clone()],
                    dimension: record.dimension,
                    reason: "rejected cyclic DerivedFrom edge on insert".to_string(),
                });
                record.relations.retain(|r| {
                    !matches!(r, EvidenceRelation::DerivedFrom { parent_evidence_id } if parent_evidence_id == p)
                });
                record.derived_only = true;
                record.max_cap = DimensionConfidence::Unverified;
            }
        }

        if !record.has_valid_provenance() {
            record.provenance_complete = false;
            self.records.insert(raw_id.clone(), record);
            return InsertRecordOutcome::PreservedNonEquivalent {
                record_id: raw_id,
                reason: "incomplete provenance preserved cleanly without dedup merge".to_string(),
            };
        }

        let key_hash = record.canonical_key().stable_hash();
        if let Some(existing_id) = self.exact_dedup_index.get(&key_hash).cloned() {
            if existing_id == raw_id {
                return InsertRecordOutcome::DeduplicatedInto {
                    canonical_id: existing_id,
                    alias_id: raw_id,
                };
            }
            if raw_id < existing_id {
                // Swap deterministically so final keeper ID & aliases are order-independent!
                if let Some(old_rec) = self.records.remove(&existing_id) {
                    let mut aliases = old_rec.duplicate_aliases;
                    aliases.push(existing_id.clone());
                    aliases.extend(record.duplicate_aliases.clone());
                    aliases.retain(|a| a != &raw_id);
                    aliases.sort();
                    aliases.dedup();
                    record.duplicate_aliases = aliases;
                    self.exact_dedup_index.insert(key_hash, raw_id.clone());
                    self.records.insert(raw_id.clone(), record);
                    return InsertRecordOutcome::DeduplicatedInto {
                        canonical_id: raw_id,
                        alias_id: existing_id,
                    };
                }
            }
            if let Some(keeper) = self.records.get_mut(&existing_id) {
                if !keeper.duplicate_aliases.contains(&raw_id) {
                    keeper.duplicate_aliases.push(raw_id.clone());
                    keeper.duplicate_aliases.extend(record.duplicate_aliases);
                    keeper.duplicate_aliases.sort();
                    keeper.duplicate_aliases.dedup();
                }
            }
            return InsertRecordOutcome::DeduplicatedInto {
                canonical_id: existing_id,
                alias_id: raw_id,
            };
        }

        self.exact_dedup_index.insert(key_hash, raw_id.clone());
        self.records.insert(raw_id.clone(), record);
        InsertRecordOutcome::Inserted {
            canonical_id: raw_id,
        }
    }

    /// Adds a causal `DerivedFrom` edge (`child_id -> parent_id`), rejecting direct and indirect cycles.
    pub fn add_derivation_edge(
        &mut self,
        child_id: &str,
        parent_id: &str,
    ) -> Result<(), CycleRejectionEvent> {
        let dim = self
            .records
            .get(child_id)
            .map_or(ConfidenceDimension::EcuIdentity, |r| r.dimension);

        if child_id == parent_id {
            let ev = CycleRejectionEvent {
                attempted_child: child_id.to_string(),
                attempted_parent: parent_id.to_string(),
                cycle_path: vec![child_id.to_string(), parent_id.to_string()],
                dimension: dim,
                reason: "direct self-derivation cycle rejected".to_string(),
            };
            self.cycle_rejections.push(ev.clone());
            return Err(ev);
        }

        if let Some(path) = self.find_ancestor_path(parent_id, child_id) {
            let mut full = vec![child_id.to_string()];
            full.extend(path);
            let ev = CycleRejectionEvent {
                attempted_child: child_id.to_string(),
                attempted_parent: parent_id.to_string(),
                cycle_path: full,
                dimension: dim,
                reason: "indirect circular DerivedFrom ancestry rejected".to_string(),
            };
            self.cycle_rejections.push(ev.clone());
            return Err(ev);
        }

        if let Some(rec) = self.records.get_mut(child_id) {
            let edge = EvidenceRelation::DerivedFrom {
                parent_evidence_id: parent_id.to_string(),
            };
            if !rec.relations.contains(&edge) {
                rec.relations.push(edge);
            }
        }
        Ok(())
    }

    /// Attaches a symmetric/directional non-derivation relation or delegates `DerivedFrom` cycle-safely.
    pub fn add_relation(
        &mut self,
        record_id: &str,
        relation: EvidenceRelation,
    ) -> Result<(), CycleRejectionEvent> {
        match relation {
            EvidenceRelation::DerivedFrom { parent_evidence_id } => {
                self.add_derivation_edge(record_id, &parent_evidence_id)
            }
            other => {
                if let Some(rec) = self.records.get_mut(record_id) {
                    if !rec.relations.contains(&other) {
                        rec.relations.push(other);
                    }
                }
                Ok(())
            }
        }
    }

    /// Computes transitive `DerivedFrom` ancestor IDs using cycle-safe bounded traversal.
    pub fn transitive_ancestors(&self, start_id: &str) -> BTreeSet<String> {
        let mut ancestors = BTreeSet::new();
        let mut queue = VecDeque::new();
        let mut visited = BTreeSet::new();
        visited.insert(start_id.to_string());

        if let Some(rec) = self.records.get(start_id) {
            for p in rec.direct_parents() {
                if p != start_id && ancestors.insert(p.to_string()) {
                    queue.push_back((p.to_string(), 1usize));
                }
            }
        }

        while let Some((cur, depth)) = queue.pop_front() {
            if depth >= MAX_ANCESTRY_HOPS || !visited.insert(cur.clone()) {
                continue;
            }
            if let Some(rec) = self.records.get(&cur) {
                for p in rec.direct_parents() {
                    if p != start_id && ancestors.insert(p.to_string()) {
                        queue.push_back((p.to_string(), depth + 1));
                    }
                }
            }
        }
        ancestors
    }

    /// Union of a record's direct `signal_roots` and all transitive ancestors' `signal_roots`.
    pub fn effective_signal_roots(&self, id: &str) -> BTreeSet<SignalRoot> {
        let mut roots = BTreeSet::new();
        if let Some(rec) = self.records.get(id) {
            for r in &rec.signal_roots {
                roots.insert(r.clone());
            }
        }
        for anc in self.transitive_ancestors(id) {
            if let Some(rec) = self.records.get(&anc) {
                for r in &rec.signal_roots {
                    roots.insert(r.clone());
                }
            }
        }
        roots
    }

    fn would_create_cycle(&self, child_id: &str, parent_id: &str) -> bool {
        child_id == parent_id || self.find_ancestor_path(parent_id, child_id).is_some()
    }

    fn find_ancestor_path(&self, from_id: &str, goal_id: &str) -> Option<Vec<String>> {
        let mut queue: VecDeque<Vec<String>> = VecDeque::new();
        let mut visited = BTreeSet::new();
        queue.push_back(vec![from_id.to_string()]);

        while let Some(path) = queue.pop_front() {
            let cur = path.last()?;
            if cur == goal_id {
                return Some(path);
            }
            if path.len() >= MAX_ANCESTRY_HOPS || !visited.insert(cur.clone()) {
                continue;
            }
            if let Some(rec) = self.records.get(cur) {
                for p in rec.direct_parents() {
                    let mut next = path.clone();
                    next.push(p.to_string());
                    queue.push_back(next);
                }
            }
        }
        None
    }
}
