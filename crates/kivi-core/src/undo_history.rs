use crate::hash::BinaryHashes;
use crate::memory_map::{MemoryError, MemoryMap};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Default maximum number of undoable transactions retained per document.
pub const DEFAULT_MAX_UNDO_DEPTH: usize = 256;
/// Default byte budget for in-memory undo patch history per document (64 MiB).
pub const DEFAULT_MAX_UNDO_BYTES: usize = 64 * 1024 * 1024;

fn default_max_undo_bytes() -> usize {
    DEFAULT_MAX_UNDO_BYTES
}

fn tx_byte_footprint(tx: &EditTransaction) -> usize {
    tx.label.len().saturating_add(
        tx.patches
            .iter()
            .map(|p| p.old_bytes.len().saturating_add(p.new_bytes.len()))
            .sum::<usize>(),
    )
}

/// Single contiguous byte patch at `offset` inside a ROM buffer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BytePatch {
    pub offset: usize,
    pub old_bytes: Vec<u8>,
    pub new_bytes: Vec<u8>,
}

/// Atomic edit transaction composed of one or more byte patches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditTransaction {
    pub id: u64,
    pub label: String,
    pub timestamp_ms: u64,
    pub patches: Vec<BytePatch>,
}

/// Snapshot of current undo/redo availability returned to callers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndoStatus {
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_count: usize,
    pub redo_count: usize,
    pub last_label: Option<String>,
    pub revision: u64,
}

/// Outcome of executing an undo or redo step against a [`MemoryMap`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndoStepOutcome {
    pub applied_label: String,
    pub changed_offsets: Vec<usize>,
    pub hashes: BinaryHashes,
    pub undo: UndoStatus,
}

/// In-place single-buffer Undo/Redo manager using compact byte patches.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UndoHistory {
    undo_stack: VecDeque<EditTransaction>,
    redo_stack: Vec<EditTransaction>,
    next_id: u64,
    revision: u64,
    max_depth: usize,
    #[serde(default = "default_max_undo_bytes")]
    max_bytes: usize,
}

impl Default for UndoHistory {
    fn default() -> Self {
        Self::with_capacity(DEFAULT_MAX_UNDO_DEPTH)
    }
}

impl UndoHistory {
    pub fn with_capacity(max_depth: usize) -> Self {
        Self::with_limits(max_depth, DEFAULT_MAX_UNDO_BYTES)
    }

    pub fn with_limits(max_depth: usize, max_bytes: usize) -> Self {
        Self {
            undo_stack: VecDeque::with_capacity(max_depth.min(256)),
            redo_stack: Vec::new(),
            next_id: 1,
            revision: 0,
            max_depth: max_depth.max(1),
            max_bytes: max_bytes.max(1),
        }
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.revision = 0;
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn status(&self) -> UndoStatus {
        UndoStatus {
            can_undo: !self.undo_stack.is_empty(),
            can_redo: !self.redo_stack.is_empty(),
            undo_count: self.undo_stack.len(),
            redo_count: self.redo_stack.len(),
            last_label: self.undo_stack.back().map(|t| t.label.clone()),
            revision: self.revision,
        }
    }

    pub fn next_undo_ranges(&self) -> Vec<(usize, usize)> {
        self.undo_stack
            .back()
            .map(|tx| {
                tx.patches
                    .iter()
                    .map(|p| {
                        (
                            p.offset,
                            p.offset.saturating_add(p.old_bytes.len().max(p.new_bytes.len())),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn next_redo_ranges(&self) -> Vec<(usize, usize)> {
        self.redo_stack
            .last()
            .map(|tx| {
                tx.patches
                    .iter()
                    .map(|p| {
                        (
                            p.offset,
                            p.offset.saturating_add(p.new_bytes.len().max(p.old_bytes.len())),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Records a committed transaction whose patches have already been written to `MemoryMap`.
    /// Empty or no-op transactions (`old_bytes == new_bytes` for all patches) are ignored.
    pub fn push(&mut self, label: impl Into<String>, timestamp_ms: u64, patches: Vec<BytePatch>) {
        let effective: Vec<BytePatch> = patches
            .into_iter()
            .filter(|p| p.old_bytes != p.new_bytes && !p.new_bytes.is_empty())
            .collect();
        if effective.is_empty() {
            return;
        }
        let id = self.next_id;
        self.next_id += 1;
        self.undo_stack.push_back(EditTransaction {
            id,
            label: label.into(),
            timestamp_ms,
            patches: effective,
        });
        while self.undo_stack.len() > self.max_depth.max(1) {
            self.undo_stack.pop_front();
        }
        let max_bytes = if self.max_bytes == 0 {
            DEFAULT_MAX_UNDO_BYTES
        } else {
            self.max_bytes
        };
        let mut total_bytes: usize = self.undo_stack.iter().map(tx_byte_footprint).sum();
        while self.undo_stack.len() > 1 && total_bytes > max_bytes {
            if let Some(evicted) = self.undo_stack.pop_front() {
                total_bytes = total_bytes.saturating_sub(tx_byte_footprint(&evicted));
            } else {
                break;
            }
        }
        self.redo_stack.clear();
        self.revision = self.revision.saturating_add(1);
    }

    /// Reverts the most recent transaction in-place and recomputes hashes once.
    pub fn undo(&mut self, mem: &mut MemoryMap) -> Result<UndoStepOutcome, MemoryError> {
        let mem_len = mem.len();
        let tx_ref = match self.undo_stack.back() {
            Some(tx) => tx,
            None => {
                return Err(MemoryError::OutOfBounds {
                    addr: 0,
                    size: mem_len,
                });
            }
        };
        for patch in tx_ref.patches.iter().rev() {
            let valid = patch
                .offset
                .checked_add(patch.old_bytes.len())
                .is_some_and(|end| end <= mem_len);
            if !valid {
                return Err(MemoryError::OutOfBounds {
                    addr: patch.offset,
                    size: patch.old_bytes.len(),
                });
            }
        }
        let tx = self.undo_stack.pop_back().expect("validated above");
        let mut changed_offsets = Vec::with_capacity(tx.patches.len());
        for patch in tx.patches.iter().rev() {
            mem.write_slice_deferred_hash(patch.offset, &patch.old_bytes)?;
            changed_offsets.push(patch.offset);
        }
        let hashes = mem.recompute_hashes().clone();
        let label = tx.label.clone();
        self.redo_stack.push(tx);
        self.revision = self.revision.saturating_add(1);
        Ok(UndoStepOutcome {
            applied_label: label,
            changed_offsets,
            hashes,
            undo: self.status(),
        })
    }

    /// Re-applies the most recently undone transaction in-place and recomputes hashes once.
    pub fn redo(&mut self, mem: &mut MemoryMap) -> Result<UndoStepOutcome, MemoryError> {
        let mem_len = mem.len();
        let tx_ref = match self.redo_stack.last() {
            Some(tx) => tx,
            None => {
                return Err(MemoryError::OutOfBounds {
                    addr: 0,
                    size: mem_len,
                });
            }
        };
        for patch in &tx_ref.patches {
            let valid = patch
                .offset
                .checked_add(patch.new_bytes.len())
                .is_some_and(|end| end <= mem_len);
            if !valid {
                return Err(MemoryError::OutOfBounds {
                    addr: patch.offset,
                    size: patch.new_bytes.len(),
                });
            }
        }
        let tx = self.redo_stack.pop().expect("validated above");
        let mut changed_offsets = Vec::with_capacity(tx.patches.len());
        for patch in &tx.patches {
            mem.write_slice_deferred_hash(patch.offset, &patch.new_bytes)?;
            changed_offsets.push(patch.offset);
        }
        let hashes = mem.recompute_hashes().clone();
        let label = tx.label.clone();
        self.undo_stack.push_back(tx);
        self.revision = self.revision.saturating_add(1);
        Ok(UndoStepOutcome {
            applied_label: label,
            changed_offsets,
            hashes,
            undo: self.status(),
        })
    }
}

impl UndoHistory {
    pub const DEFAULT_PERSISTED_MAX_STEPS: usize = 100;
    pub const DEFAULT_PERSISTED_MAX_BYTES: usize = 4 * 1024 * 1024;

    /// Exports a bounded copy of undo/redo stacks (newest transactions first within byte/step caps).
    pub fn export_bounded_snapshot(&self, max_steps: usize, max_total_bytes: usize) -> Self {
        let step_cap = max_steps.max(1);
        let mut remaining_bytes = max_total_bytes;

        let mut kept_undo_rev = Vec::new();
        for tx in self.undo_stack.iter().rev().take(step_cap) {
            let tx_bytes: usize = tx
                .patches
                .iter()
                .map(|p| p.old_bytes.len().saturating_add(p.new_bytes.len()))
                .sum();
            if !kept_undo_rev.is_empty() && tx_bytes > remaining_bytes {
                break;
            }
            if tx_bytes <= remaining_bytes {
                remaining_bytes -= tx_bytes;
                kept_undo_rev.push(tx.clone());
            } else {
                break;
            }
        }
        kept_undo_rev.reverse();

        let mut kept_redo_rev = Vec::new();
        for tx in self.redo_stack.iter().rev().take(step_cap) {
            let tx_bytes: usize = tx
                .patches
                .iter()
                .map(|p| p.old_bytes.len().saturating_add(p.new_bytes.len()))
                .sum();
            if tx_bytes > remaining_bytes {
                break;
            }
            remaining_bytes -= tx_bytes;
            kept_redo_rev.push(tx.clone());
        }
        kept_redo_rev.reverse();

        Self {
            undo_stack: kept_undo_rev.into_iter().collect(),
            redo_stack: kept_redo_rev,
            next_id: self.next_id,
            revision: self.revision,
            max_depth: self.max_depth.max(1),
            max_bytes: if self.max_bytes == 0 {
                DEFAULT_MAX_UNDO_BYTES
            } else {
                self.max_bytes
            },
        }
    }

    /// Validates a deserialized undo/redo snapshot against `current_rom` byte contents and bounds.
    pub fn restore_validated(mut snapshot: Self, current_rom: &[u8]) -> Result<Self, &'static str> {
        if snapshot.max_depth == 0 {
            snapshot.max_depth = 128;
        }
        if snapshot.max_bytes == 0 {
            snapshot.max_bytes = DEFAULT_MAX_UNDO_BYTES;
        }
        if snapshot.undo_stack.len() > Self::DEFAULT_PERSISTED_MAX_STEPS * 4
            || snapshot.redo_stack.len() > Self::DEFAULT_PERSISTED_MAX_STEPS * 4
        {
            return Err("Persisted undo/redo stack exceeds maximum supported length");
        }

        let mut sim_undo = current_rom.to_vec();
        for tx in snapshot.undo_stack.iter().rev() {
            if tx.patches.is_empty() {
                return Err("Persisted undo transaction contains zero patches");
            }
            for patch in tx.patches.iter().rev() {
                if patch.old_bytes.len() != patch.new_bytes.len() {
                    return Err("Persisted undo patch byte lengths mismatch");
                }
                let Some(end) = patch.offset.checked_add(patch.new_bytes.len()) else {
                    return Err("Persisted undo patch offset overflow");
                };
                if end > sim_undo.len() {
                    return Err("Persisted undo patch exceeds loaded ROM bounds");
                }
                if sim_undo[patch.offset..end] != patch.new_bytes[..] {
                    return Err("Persisted undo history does not match restored ROM bytes");
                }
                sim_undo[patch.offset..end].copy_from_slice(&patch.old_bytes);
            }
        }

        let mut sim_redo = current_rom.to_vec();
        for tx in snapshot.redo_stack.iter().rev() {
            if tx.patches.is_empty() {
                return Err("Persisted redo transaction contains zero patches");
            }
            for patch in &tx.patches {
                if patch.old_bytes.len() != patch.new_bytes.len() {
                    return Err("Persisted redo patch byte lengths mismatch");
                }
                let Some(end) = patch.offset.checked_add(patch.old_bytes.len()) else {
                    return Err("Persisted redo patch offset overflow");
                };
                if end > sim_redo.len() {
                    return Err("Persisted redo patch exceeds loaded ROM bounds");
                }
                if sim_redo[patch.offset..end] != patch.old_bytes[..] {
                    return Err("Persisted redo history does not match restored ROM bytes");
                }
                sim_redo[patch.offset..end].copy_from_slice(&patch.new_bytes);
            }
        }

        let max_id = snapshot
            .undo_stack
            .iter()
            .chain(snapshot.redo_stack.iter())
            .map(|tx| tx.id)
            .max()
            .unwrap_or(0);
        if snapshot.next_id <= max_id {
            snapshot.next_id = max_id.saturating_add(1);
        }
        Ok(snapshot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_redo_roundtrip_preserves_hashes_and_truncates_redo_branch() {
        let initial = vec![0x10u8; 32];
        let mut mem = MemoryMap::new(initial.clone());
        let h0 = mem.hashes().clone();
        let mut hist = UndoHistory::with_capacity(8);

        let (o1, n1) = mem.write_slice_deferred_hash(4, &[0xAA, 0xBB]).unwrap();
        let h1 = mem.recompute_hashes().clone();
        hist.push(
            "Edit cell",
            100,
            vec![BytePatch {
                offset: 4,
                old_bytes: o1,
                new_bytes: n1,
            }],
        );
        assert_eq!(&mem.as_slice()[4..6], &[0xAA, 0xBB]);
        assert!(hist.status().can_undo);
        assert!(!hist.status().can_redo);

        let (o2, n2) = mem.write_slice_deferred_hash(8, &[0xCC]).unwrap();
        let h2 = mem.recompute_hashes().clone();
        hist.push(
            "Edit second",
            200,
            vec![BytePatch {
                offset: 8,
                old_bytes: o2,
                new_bytes: n2,
            }],
        );

        let u1 = hist.undo(&mut mem).unwrap();
        assert_eq!(u1.hashes, h1);
        assert_eq!(mem.as_slice()[8], 0x10);
        assert!(u1.undo.can_redo);

        let u0 = hist.undo(&mut mem).unwrap();
        assert_eq!(u0.hashes, h0);
        assert_eq!(mem.as_slice(), initial.as_slice());

        let r1 = hist.redo(&mut mem).unwrap();
        assert_eq!(r1.hashes, h1);
        assert_eq!(&mem.as_slice()[4..6], &[0xAA, 0xBB]);

        let r2 = hist.redo(&mut mem).unwrap();
        assert_eq!(r2.hashes, h2);
        assert_eq!(mem.as_slice()[8], 0xCC);

        // Undo once and apply a new edit: redo stack must clear.
        hist.undo(&mut mem).unwrap();
        let (o3, n3) = mem.write_slice_deferred_hash(12, &[0xDD]).unwrap();
        mem.recompute_hashes();
        hist.push(
            "Branch edit",
            300,
            vec![BytePatch {
                offset: 12,
                old_bytes: o3,
                new_bytes: n3,
            }],
        );
        assert!(!hist.status().can_redo);
        assert_eq!(hist.status().undo_count, 2);
    }

    #[test]
    fn undo_capacity_is_capped_and_noop_ignored() {
        let mut mem = MemoryMap::new(vec![0u8; 16]);
        let mut hist = UndoHistory::with_capacity(2);
        // No-op push is ignored
        hist.push(
            "noop",
            1,
            vec![BytePatch {
                offset: 0,
                old_bytes: vec![0],
                new_bytes: vec![0],
            }],
        );
        assert_eq!(hist.status().undo_count, 0);

        for i in 1u8..=4 {
            let (old_bytes, new_bytes) = mem.write_slice_deferred_hash(0, &[i]).unwrap();
            hist.push(
                format!("step {i}"),
                i as u64,
                vec![BytePatch {
                    offset: 0,
                    old_bytes,
                    new_bytes,
                }],
            );
        }
        assert_eq!(hist.status().undo_count, 2);
        assert_eq!(hist.status().last_label.as_deref(), Some("step 4"));
    }

    #[test]
    fn bounded_snapshot_and_validated_restore_preserve_undo_and_redo_steps() {
        let initial = vec![0x00u8; 32];
        let mut mem = MemoryMap::new(initial);
        let mut hist = UndoHistory::with_capacity(16);

        for i in 1u8..=4 {
            let off = (i as usize) * 2;
            let (old_bytes, new_bytes) = mem.write_slice_deferred_hash(off, &[i, i + 10]).unwrap();
            mem.recompute_hashes();
            hist.push(
                format!("Step {i}"),
                u64::from(i) * 100,
                vec![BytePatch {
                    offset: off,
                    old_bytes,
                    new_bytes,
                }],
            );
        }

        // Undo step 4 so redo_stack also holds Step 4
        hist.undo(&mut mem).unwrap();
        let snap = hist.export_bounded_snapshot(2, 1024);
        assert_eq!(snap.status().undo_count, 2);
        assert_eq!(snap.status().redo_count, 1);

        let mut restored =
            UndoHistory::restore_validated(snap, mem.as_slice()).expect("validate");

        assert_eq!(restored.status().undo_count, 2);
        assert_eq!(restored.status().redo_count, 1);

        // Redo Step 4, then Undo Step 4 and Step 3 sequentially
        let r = restored.redo(&mut mem).unwrap();
        assert_eq!(r.applied_label, "Step 4");
        assert_eq!(mem.as_slice()[8], 4);

        let u4 = restored.undo(&mut mem).unwrap();
        assert_eq!(u4.applied_label, "Step 4");
        assert_eq!(mem.as_slice()[8], 0);

        let u3 = restored.undo(&mut mem).unwrap();
        assert_eq!(u3.applied_label, "Step 3");
        assert_eq!(mem.as_slice()[6], 0);

        // Corrupt current byte mismatch fails restore_validated cleanly
        let mut tampered_rom = mem.as_slice().to_vec();
        tampered_rom[4] = 0xFE;
        assert!(UndoHistory::restore_validated(restored, &tampered_rom).is_err());
    }

    #[test]
    fn undo_byte_budget_evicts_oldest_while_retaining_newest() {
        let mut mem = MemoryMap::new(vec![0u8; 64]);
        let mut hist = UndoHistory::with_limits(16, 40);

        for i in 1u8..=3 {
            let off = ((i as usize) - 1) * 16;
            let next = vec![i; 12];
            let (old_bytes, new_bytes) = mem.write_slice_deferred_hash(off, &next).unwrap();
            hist.push(
                format!("s{i}"),
                i as u64,
                vec![BytePatch {
                    offset: off,
                    old_bytes,
                    new_bytes,
                }],
            );
        }
        // Each tx footprint is ~26 bytes (label len 2 + 12 old + 12 new), so only 1 fits in 40B.
        assert_eq!(hist.status().undo_count, 1);
        assert_eq!(hist.status().last_label.as_deref(), Some("s3"));

        // Pushing a single tx larger than max_bytes still retains at least that newest tx.
        let mut tight = UndoHistory::with_limits(16, 4);
        let (old_b, new_b) = mem.write_slice_deferred_hash(0, &[99u8; 8]).unwrap();
        tight.push(
            "oversize",
            99,
            vec![BytePatch {
                offset: 0,
                old_bytes: old_b,
                new_bytes: new_b,
            }],
        );
        assert_eq!(tight.status().undo_count, 1);
        assert_eq!(tight.status().last_label.as_deref(), Some("oversize"));
    }
}
