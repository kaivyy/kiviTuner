//! Bounded undo/redo transaction stack that defers full-ROM hashing for large images.
//!
//! Directly reuses `kivi_core::undo_history::{BytePatch, EditTransaction, UndoStatus}`
//! and mutates `kivi_core::memory_map::MemoryMap` strictly via
//! `write_slice_deferred_hash` so single-cell undo/redo never triggers ROM-size-linear
//! SHA-256 or CRC32 recomputation.

use std::collections::VecDeque;
use std::fmt;

use kivi_core::memory_map::{MemoryError, MemoryMap};
use kivi_core::undo_history::{BytePatch, EditTransaction, UndoStatus};

/// Validation and transaction errors returned by [`crate::document::DocumentSession`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditError {
    ReadOnlyMap(String),
    InvalidMapIndex(usize),
    CellOutOfBounds { row: usize, col: usize },
    OffsetOutOfBounds { offset: usize, size: usize },
    InvalidNumber(String),
    ValueOutOfRange(String),
    ScalingError(String),
    UnsupportedRepresentation(String),
    NothingToUndo,
    NothingToRedo,
    InvalidSelection(String),
    HardwareWriteForbidden,
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReadOnlyMap(name) => write!(f, "Map '{name}' is read-only"),
            Self::InvalidMapIndex(idx) => write!(f, "Invalid map index {idx}"),
            Self::CellOutOfBounds { row, col } => write!(f, "Cell [{row},{col}] out of bounds"),
            Self::OffsetOutOfBounds { offset, size } => {
                write!(f, "Offset 0x{offset:04X} (+{size} B) exceeds ROM bounds")
            }
            Self::InvalidNumber(msg) => write!(f, "Invalid value: {msg}"),
            Self::ValueOutOfRange(msg) => write!(f, "Out of range: {msg}"),
            Self::ScalingError(msg) => write!(f, "Scaling error: {msg}"),
            Self::UnsupportedRepresentation(msg) => write!(f, "Unsupported type: {msg}"),
            Self::NothingToUndo => write!(f, "Nothing to undo"),
            Self::NothingToRedo => write!(f, "Nothing to redo"),
            Self::InvalidSelection(msg) => write!(f, "Invalid selection: {msg}"),
            Self::HardwareWriteForbidden => {
                write!(f, "Hardware ECU writes are blocked in offline session")
            }
        }
    }
}

/// Outcome of a validated offline editing transaction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditOutcome {
    Applied {
        changed_bytes: usize,
        dirty_ranges: Vec<(usize, usize)>,
        label: String,
    },
    NoOp,
}

/// Explicit freshness state for full-ROM shadow CRC32 and SHA-256 digests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChecksumFreshness {
    Verified,
    Deferred,
}

fn tx_byte_footprint(tx: &EditTransaction) -> usize {
    tx.label.len().saturating_add(
        tx.patches
            .iter()
            .map(|p| p.old_bytes.len().saturating_add(p.new_bytes.len()))
            .sum::<usize>(),
    )
}

#[derive(Debug, Clone)]
pub struct DeferredUndoStack {
    undo_stack: VecDeque<EditTransaction>,
    redo_stack: Vec<EditTransaction>,
    next_id: u64,
    revision: u64,
    max_depth: usize,
    max_bytes: usize,
    total_bytes: usize,
}

impl DeferredUndoStack {
    pub fn with_limits(max_depth: usize, max_bytes: usize) -> Self {
        Self {
            undo_stack: VecDeque::with_capacity(max_depth.min(256)),
            redo_stack: Vec::new(),
            next_id: 1,
            revision: 0,
            max_depth: max_depth.max(1),
            max_bytes: max_bytes.max(1),
            total_bytes: 0,
        }
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.revision = 0;
        self.total_bytes = 0;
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
                            p.offset
                                .saturating_add(p.old_bytes.len().max(p.new_bytes.len())),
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
                            p.offset
                                .saturating_add(p.new_bytes.len().max(p.old_bytes.len())),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn push(&mut self, label: impl Into<String>, timestamp_ms: u64, patches: Vec<BytePatch>) {
        let effective: Vec<BytePatch> = patches
            .into_iter()
            .filter(|p| p.old_bytes != p.new_bytes && !p.new_bytes.is_empty())
            .collect();
        if effective.is_empty() {
            return;
        }
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        let tx = EditTransaction {
            id,
            label: label.into(),
            timestamp_ms,
            patches: effective,
        };
        let tx_size = tx_byte_footprint(&tx);
        self.undo_stack.push_back(tx);
        self.total_bytes = self.total_bytes.saturating_add(tx_size);
        while self.undo_stack.len() > self.max_depth {
            if let Some(evicted) = self.undo_stack.pop_front() {
                self.total_bytes = self.total_bytes.saturating_sub(tx_byte_footprint(&evicted));
            }
        }
        while self.undo_stack.len() > 1 && self.total_bytes > self.max_bytes {
            if let Some(evicted) = self.undo_stack.pop_front() {
                self.total_bytes = self.total_bytes.saturating_sub(tx_byte_footprint(&evicted));
            }
        }
        self.redo_stack.clear();
        self.revision = self.revision.saturating_add(1);
    }

    /// Reverts the most recent transaction atomically without eager full-ROM hashing.
    pub fn undo(&mut self, mem: &mut MemoryMap) -> Result<(String, usize), MemoryError> {
        let mem_len = mem.len();
        let tx_ref = self.undo_stack.back().ok_or(MemoryError::OutOfBounds {
            addr: 0,
            size: mem_len,
        })?;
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
        self.total_bytes = self.total_bytes.saturating_sub(tx_byte_footprint(&tx));
        let mut changed = 0usize;
        for patch in tx.patches.iter().rev() {
            mem.write_slice_deferred_hash(patch.offset, &patch.old_bytes)?;
            changed = changed.saturating_add(patch.old_bytes.len());
        }
        let label = tx.label.clone();
        self.redo_stack.push(tx);
        self.revision = self.revision.saturating_add(1);
        Ok((label, changed))
    }

    /// Re-applies the most recently undone transaction atomically without eager full-ROM hashing.
    pub fn redo(&mut self, mem: &mut MemoryMap) -> Result<(String, usize), MemoryError> {
        let mem_len = mem.len();
        let tx_ref = self.redo_stack.last().ok_or(MemoryError::OutOfBounds {
            addr: 0,
            size: mem_len,
        })?;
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
        let tx_size = tx_byte_footprint(&tx);
        let mut changed = 0usize;
        for patch in &tx.patches {
            mem.write_slice_deferred_hash(patch.offset, &patch.new_bytes)?;
            changed = changed.saturating_add(patch.new_bytes.len());
        }
        let label = tx.label.clone();
        self.undo_stack.push_back(tx);
        self.total_bytes = self.total_bytes.saturating_add(tx_size);
        self.revision = self.revision.saturating_add(1);
        Ok((label, changed))
    }
}
