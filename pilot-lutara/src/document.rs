//! Authoritative document-owned offline calibration editing state for `pilot-lutara`.
//!
//! Directly reuses kiviTuner's domain crates (`kivi_core::memory_map::MemoryMap`,
//! `kivi_core::undo_history::UndoHistory`, `kivi_defs::expr`, `kivi_defs::map_ops`,
//! `kivi_defs::smoothing`, and `kivi_checksum`).
//!
//! Safety boundary:
//! - Original stock ROM bytes (`original`) are strictly immutable.
//! - Edits operate exclusively on 4 KiB-paged CoW shadow memory (`shadow`).
//! - Hardware writes, flashing, and overwriting source ROM files are forbidden.

use std::collections::HashSet;
#[cfg(test)]
use std::fs;
#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

use kivi_checksum::{compute_crc32, sum_modulo_256};
use kivi_core::hash::compute_hashes;
use kivi_core::memory_map::MemoryMap;
use kivi_core::types::{DType, Endian};
use kivi_core::undo_history::{BytePatch, UndoStatus};
use kivi_defs::expr::evaluate_scaling;
use kivi_defs::map_ops::{
    apply_selection_edit, interpolate_matrix_region, CellSelection, RegionInterpAxes,
    RegionInterpMode, RegionInterpOptions, SelectionEditOp,
};
use kivi_defs::model::{checked_cell_byte_offset, MapDef};
use kivi_defs::smoothing::gaussian_smooth_3x3;

use crate::app::DisplayMode;
use crate::document_parse::{
    cluster_from_offsets, coalesce_ranges, crc32_update, encode_raw_exact, encode_raw_masked,
    extract_matrix_from_mem, format_raw_hex, format_word_hex, parse_cell_input,
    parse_hex_word_input, plan_axis_breakpoint_write, plan_selection_writes_for_mem,
    plan_snapshot_diff, validate_selection_bounds, window_mod256,
};
pub use crate::document_undo::{ChecksumFreshness, DeferredUndoStack, EditError, EditOutcome};
use crate::fixture::{DiffCluster, PilotFixture};
use crate::search_index::DefinitionIndex;
use crate::xdf_import::XdfValidationReport;

/// Above this ROM size (256 KiB), CRC32/SHA-256 checksums are refreshed lazily on demand
/// rather than eagerly on every cell edit so 1-16 MiB edits stay sub-millisecond.
pub const LAZY_HASH_THRESHOLD_BYTES: usize = 256 * 1024;

/// Maximum undo transactions retained per loaded document.
pub const DOC_MAX_UNDO_DEPTH: usize = 256;
/// Maximum byte footprint retained by the document undo history (16 MiB).
pub const DOC_MAX_UNDO_BYTES: usize = 16 * 1024 * 1024;

/// Authoritative offline editing session for one synthetic or file-backed ROM document.
pub struct DocumentSession {
    pub doc_id: u64,
    pub name: String,
    pub source_path: Option<PathBuf>,
    pub last_saved_path: Option<PathBuf>,
    pub base_address: Option<u32>,
    pub source_format: String,
    original: MemoryMap,
    shadow: MemoryMap,
    donor_compare: MemoryMap,
    pub defs: Vec<MapDef>,
    pub defs_revision: u64,
    pub def_index: DefinitionIndex,
    pub xdf_report: Option<XdfValidationReport>,
    undo: DeferredUndoStack,
    revision: u64,
    tx_seq: u64,
    original_crc32: u32,
    original_mod256: u8,
    shadow_crc32: u32,
    shadow_mod256: u8,
    shadow_sha256: String,
    checksum_freshness: ChecksumFreshness,
    changed_offsets: Arc<HashSet<usize>>,
    changed_ranges: Vec<(usize, usize)>,
    diff_clusters: Vec<DiffCluster>,
    last_dirty_ranges: Vec<(usize, usize)>,
}

impl DocumentSession {
    /// Creates a clean editable synthetic session from a deterministic fixture.
    ///
    /// Starts with zero modified bytes (`shadow` shares all 4 KiB CoW pages with
    /// `original`). The historical 119-byte fixture diff is kept separate in
    /// `donor_compare` so user edits are never confused with fixture deltas.
    pub fn from_fixture(fixture: &PilotFixture, doc_id: u64) -> Self {
        let mut defs = fixture.defs.clone();
        for def in &mut defs {
            def.read_only = false;
        }
        let def_index = DefinitionIndex::build(&defs, 1);
        let original = fixture.original.clone();
        let shadow = original.clone();
        let donor_compare = fixture.modified.clone();
        let orig_sha = original.hashes().sha256.clone();
        Self {
            doc_id,
            name: "synthetic-pilot.bin".to_owned(),
            source_path: None,
            last_saved_path: None,
            base_address: None,
            source_format: "BIN (synthetic)".to_owned(),
            original,
            shadow,
            donor_compare,
            defs,
            defs_revision: 1,
            def_index,
            xdf_report: None,
            undo: DeferredUndoStack::with_limits(DOC_MAX_UNDO_DEPTH, DOC_MAX_UNDO_BYTES),
            revision: 0,
            tx_seq: 0,
            original_crc32: fixture.original_crc32,
            original_mod256: fixture.original_mod256,
            shadow_crc32: fixture.original_crc32,
            shadow_mod256: fixture.original_mod256,
            shadow_sha256: orig_sha,
            checksum_freshness: ChecksumFreshness::Verified,
            changed_offsets: Arc::new(HashSet::new()),
            changed_ranges: Vec::new(),
            diff_clusters: Vec::new(),
            last_dirty_ranges: Vec::new(),
        }
    }

    /// Creates a clean editable file-backed (or large synthetic) document session.
    pub fn from_loaded_bin(
        name: impl Into<String>,
        source_path: Option<PathBuf>,
        rom: MemoryMap,
        defs: Vec<MapDef>,
        xdf_report: Option<XdfValidationReport>,
        doc_id: u64,
    ) -> Self {
        let len = rom.len();
        let (crc, mod256, sha) = if len <= LAZY_HASH_THRESHOLD_BYTES {
            let s = rom.as_slice();
            (
                compute_crc32(s),
                sum_modulo_256(s),
                rom.hashes().sha256.clone(),
            )
        } else {
            let mut sum = 0u8;
            let mut off = 0usize;
            let mut crc_hasher = 0u32;
            while off < len {
                let take = (len - off).min(256 * 1024);
                let chunk = rom.read_window_vec(off, take);
                for &b in &chunk {
                    sum = sum.wrapping_add(b);
                }
                crc_hasher = crc32_update(crc_hasher, &chunk);
                off += take;
            }
            (crc_hasher, sum, rom.hashes().sha256.clone())
        };
        let shadow = rom.clone();
        let donor_compare = rom.clone();
        let def_index = DefinitionIndex::build(&defs, 1);
        Self {
            doc_id,
            name: name.into(),
            source_path,
            last_saved_path: None,
            base_address: None,
            source_format: "BIN".to_owned(),
            original: rom,
            shadow,
            donor_compare,
            defs,
            defs_revision: 1,
            def_index,
            xdf_report,
            undo: DeferredUndoStack::with_limits(DOC_MAX_UNDO_DEPTH, DOC_MAX_UNDO_BYTES),
            revision: 0,
            tx_seq: 0,
            original_crc32: crc,
            original_mod256: mod256,
            shadow_crc32: crc,
            shadow_mod256: mod256,
            shadow_sha256: sha,
            checksum_freshness: ChecksumFreshness::Verified,
            changed_offsets: Arc::new(HashSet::new()),
            changed_ranges: Vec::new(),
            diff_clusters: Vec::new(),
            last_dirty_ranges: Vec::new(),
        }
    }

    /// Replaces active definitions associated with this document and rebuilds its index once.
    pub fn replace_definitions(&mut self, defs: Vec<MapDef>, report: Option<XdfValidationReport>) {
        self.defs = defs;
        self.defs_revision = self.defs_revision.saturating_add(1);
        self.def_index = DefinitionIndex::build(&self.defs, self.defs_revision);
        self.xdf_report = report;
        self.diff_clusters = cluster_from_offsets(
            &self.original,
            &self.shadow,
            &self.changed_ranges,
            &self.defs,
        );
        self.revision = self.revision.saturating_add(1);
    }

    /// Creates an isolated session directly from raw synthetic bytes and defs.
    #[cfg(test)]
    pub fn from_raw(
        name: impl Into<String>,
        bytes: Vec<u8>,
        defs: Vec<MapDef>,
        doc_id: u64,
    ) -> Self {
        Self::from_loaded_bin(name, None, MemoryMap::new(bytes), defs, None, doc_id)
    }

    /// Enforces the Phase 6B-1 hardware safety boundary unconditionally.
    pub fn reject_hardware_write() -> Result<(), EditError> {
        Err(EditError::HardwareWriteForbidden)
    }

    /// Exports shadow bytes strictly to an isolated temporary synthetic test copy.
    /// Refuses paths outside `std::env::temp_dir()` to prevent overwriting source ROMs.
    #[cfg(test)]
    pub fn export_synthetic_copy(&self, dest: &Path) -> Result<usize, String> {
        let temp_root = std::env::temp_dir();
        if !dest.starts_with(&temp_root) {
            return Err(
                "Offline export in Phase 6B-1 is restricted to temporary test paths".into(),
            );
        }
        let bytes = self.shadow.as_slice();
        fs::write(dest, bytes).map_err(|e| e.to_string())?;
        Ok(bytes.len())
    }

    pub fn original(&self) -> &MemoryMap {
        &self.original
    }

    pub fn shadow(&self) -> &MemoryMap {
        &self.shadow
    }

    pub fn donor_compare(&self) -> &MemoryMap {
        &self.donor_compare
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn is_dirty(&self) -> bool {
        !self.changed_offsets.is_empty()
    }

    pub fn changed_byte_count(&self) -> usize {
        self.changed_offsets.len()
    }

    pub fn changed_offsets(&self) -> &Arc<HashSet<usize>> {
        &self.changed_offsets
    }

    pub fn changed_ranges(&self) -> &[(usize, usize)] {
        &self.changed_ranges
    }

    pub fn diff_clusters(&self) -> &[DiffCluster] {
        &self.diff_clusters
    }

    #[allow(dead_code)]
    pub fn last_dirty_ranges(&self) -> &[(usize, usize)] {
        &self.last_dirty_ranges
    }

    pub fn undo_status(&self) -> UndoStatus {
        self.undo.status()
    }

    pub fn original_crc32(&self) -> u32 {
        self.original_crc32
    }

    pub fn original_mod256(&self) -> u8 {
        self.original_mod256
    }

    pub fn shadow_crc32(&self) -> u32 {
        self.shadow_crc32
    }

    pub fn shadow_mod256(&self) -> u8 {
        self.shadow_mod256
    }

    pub fn original_sha256(&self) -> &str {
        &self.original.hashes().sha256
    }

    #[cfg(test)]
    pub fn shadow_sha256(&self) -> &str {
        &self.shadow_sha256
    }

    #[cfg(test)]
    pub fn checksum_freshness(&self) -> ChecksumFreshness {
        self.checksum_freshness
    }

    pub fn checksums_dirty(&self) -> bool {
        self.checksum_freshness == ChecksumFreshness::Deferred
    }

    pub fn shadow_crc32_verified(&self) -> Option<u32> {
        (self.checksum_freshness == ChecksumFreshness::Verified).then_some(self.shadow_crc32)
    }

    pub fn shadow_sha256_verified(&self) -> Option<&str> {
        (self.checksum_freshness == ChecksumFreshness::Verified)
            .then_some(self.shadow_sha256.as_str())
    }

    /// Recomputes full shadow CRC32 and SHA-256 on demand (export, verification, BIN diff).
    pub fn ensure_checksums(&mut self) {
        if self.checksum_freshness == ChecksumFreshness::Verified {
            return;
        }
        if !self.is_dirty() {
            self.shadow_crc32 = self.original_crc32;
            self.shadow_mod256 = self.original_mod256;
            self.shadow_sha256 = self.original.hashes().sha256.clone();
            self.checksum_freshness = ChecksumFreshness::Verified;
            return;
        }
        let len = self.shadow.len();
        let mut crc_state = 0u32;
        let mut off = 0usize;
        while off < len {
            let take = (len - off).min(256 * 1024);
            let chunk = self.shadow.read_window_vec(off, take);
            crc_state = crc32_update(crc_state, &chunk);
            off += take;
        }
        self.shadow_crc32 = crc_state;
        self.shadow.recompute_hashes();
        self.shadow_sha256 = self.shadow.hashes().sha256.clone();
        self.checksum_freshness = ChecksumFreshness::Verified;
    }

    /// Applies an off-thread verified checksum result matching the active revision.
    pub fn apply_verified_hashes(&mut self, crc32: u32, sha256: String) {
        self.shadow_crc32 = crc32;
        self.shadow_sha256 = sha256;
        self.checksum_freshness = ChecksumFreshness::Verified;
    }

    pub fn unique_shadow_bytes(&self) -> usize {
        self.shadow.unique_resident_bytes_against(&self.original)
    }

    pub fn verify_original_integrity(&self, expected_sha: &str, expected_crc: u32) -> bool {
        let current = compute_hashes(self.original.as_slice());
        current.sha256 == expected_sha && compute_crc32(self.original.as_slice()) == expected_crc
    }

    pub fn def(&self, map_idx: usize) -> Result<&MapDef, EditError> {
        self.defs
            .get(map_idx)
            .ok_or(EditError::InvalidMapIndex(map_idx))
    }

    pub fn is_offset_modified(&self, offset: usize) -> bool {
        self.changed_offsets.contains(&offset)
    }

    pub fn is_range_modified(&self, start: usize, len: usize) -> bool {
        (start..start.saturating_add(len)).any(|off| self.changed_offsets.contains(&off))
    }

    /// Reads `(raw_shadow, eng_shadow, eng_orig, cell_changed)` for a map cell.
    pub fn read_cell(
        &self,
        map_idx: usize,
        row: usize,
        col: usize,
    ) -> Result<(f64, f64, f64, bool), EditError> {
        let def = self.def(map_idx)?;
        let off = checked_cell_byte_offset(def, row, col, self.shadow.len())
            .map_err(|_| EditError::CellOutOfBounds { row, col })?;
        let orig_raw = self
            .original
            .read_value(off, def.dtype, def.endian)
            .map_err(|e| EditError::OffsetOutOfBounds {
                offset: off,
                size: e.to_string().len().min(def.dtype.byte_size()),
            })?;
        let shadow_raw = self
            .shadow
            .read_value(off, def.dtype, def.endian)
            .map_err(|_| EditError::OffsetOutOfBounds {
                offset: off,
                size: def.dtype.byte_size(),
            })?;
        let orig_eng = evaluate_scaling(&def.scaling.equation, orig_raw)
            .map_err(|e| EditError::ScalingError(e.to_string()))?;
        let shadow_eng = evaluate_scaling(&def.scaling.equation, shadow_raw)
            .map_err(|e| EditError::ScalingError(e.to_string()))?;
        let changed = self.is_range_modified(off, def.dtype.byte_size());
        Ok((shadow_raw, shadow_eng, orig_eng, changed))
    }

    pub fn map_changed_cell_count(&self, map_idx: usize) -> usize {
        let Ok(def) = self.def(map_idx) else {
            return 0;
        };
        let sz = def.dtype.byte_size();
        let mut count = 0usize;
        for r in 0..def.rows {
            for c in 0..def.cols {
                if let Ok(off) = checked_cell_byte_offset(def, r, c, self.shadow.len()) {
                    if self.is_range_modified(off, sz) {
                        count += 1;
                    }
                }
            }
        }
        count
    }

    pub fn format_cell_for_edit(
        &self,
        map_idx: usize,
        row: usize,
        col: usize,
        mode: DisplayMode,
    ) -> Option<String> {
        let def = self.def(map_idx).ok()?;
        let (raw, eng, orig_eng, _) = self.read_cell(map_idx, row, col).ok()?;
        Some(match mode {
            DisplayMode::RawDec => format!("{raw:.0}"),
            DisplayMode::RawHex => format_raw_hex(def.dtype, raw),
            DisplayMode::Delta => format!("{:+.2}", eng - orig_eng),
            DisplayMode::PctDelta => {
                if orig_eng.abs() > 1e-6 {
                    format!("{:+.1}%", ((eng - orig_eng) / orig_eng) * 100.0)
                } else {
                    "0.0%".to_owned()
                }
            }
            DisplayMode::Eng => format!("{eng:.*}", usize::from(def.scaling.decimals.min(4))),
        })
    }

    pub fn format_hex_word_for_edit(
        &self,
        offset: usize,
        kind: DType,
        endian: Endian,
        decimal: bool,
    ) -> Option<String> {
        let sz = kind.byte_size();
        if offset.checked_add(sz).is_none_or(|e| e > self.shadow.len()) {
            return None;
        }
        if decimal {
            let v = self.shadow.read_value(offset, kind, endian).ok()?;
            Some(if kind == DType::F32 {
                format!("{v:.3}")
            } else {
                format!("{v:.0}")
            })
        } else {
            let raw = self.shadow.read_window_vec(offset, sz);
            Some(format_word_hex(&raw, kind, endian))
        }
    }

    fn ensure_writable(&self, map_idx: usize) -> Result<MapDef, EditError> {
        let def = self.def(map_idx)?;
        if def.read_only {
            return Err(EditError::ReadOnlyMap(def.name.clone()));
        }
        Ok(def.clone())
    }

    /// Incrementally updates `changed_offsets`, `shadow_mod256`, `changed_ranges`, and
    /// `diff_clusters` in O(changed_bytes + k log k) without flattening or hashing large ROMs.
    fn sync_diff_for_ranges(&mut self, touched: &[(usize, usize)]) {
        if touched.is_empty() {
            return;
        }
        let mut set = (*self.changed_offsets).clone();
        for &(start, end) in touched {
            let len = end.saturating_sub(start);
            if len == 0 {
                continue;
            }
            let orig = self.original.read_window_vec(start, len);
            let shad = self.shadow.read_window_vec(start, len);
            for (i, (&ob, &sb)) in orig.iter().zip(shad.iter()).enumerate() {
                let off = start + i;
                if ob == sb {
                    set.remove(&off);
                } else {
                    set.insert(off);
                }
            }
        }
        self.changed_offsets = Arc::new(set);
        if self.changed_offsets.is_empty() {
            self.changed_ranges.clear();
            self.diff_clusters.clear();
            self.shadow_crc32 = self.original_crc32;
            self.shadow_mod256 = self.original_mod256;
            self.shadow_sha256 = self.original.hashes().sha256.clone();
            self.checksum_freshness = ChecksumFreshness::Verified;
            return;
        }
        let mut raw_ranges: Vec<(usize, usize)> =
            self.changed_offsets.iter().map(|&o| (o, o + 1)).collect();
        raw_ranges.sort_unstable_by_key(|&(s, _)| s);
        self.changed_ranges = coalesce_ranges(&raw_ranges);
        self.diff_clusters = cluster_from_offsets(
            &self.original,
            &self.shadow,
            &self.changed_ranges,
            &self.defs,
        );
        self.checksum_freshness = ChecksumFreshness::Deferred;
    }

    fn window_mod256(&self, ranges: &[(usize, usize)]) -> u8 {
        window_mod256(&self.shadow, ranges)
    }

    fn reset_diff_state_clean(&mut self) {
        self.changed_offsets = Arc::new(HashSet::new());
        self.changed_ranges.clear();
        self.diff_clusters.clear();
        self.shadow_crc32 = self.original_crc32;
        self.shadow_mod256 = self.original_mod256;
        self.shadow_sha256 = self.original.hashes().sha256.clone();
        self.checksum_freshness = ChecksumFreshness::Verified;
    }

    fn commit_patches(&mut self, label: String, patches: Vec<BytePatch>) -> EditOutcome {
        let effective: Vec<BytePatch> = patches
            .into_iter()
            .filter(|p| p.old_bytes != p.new_bytes && !p.new_bytes.is_empty())
            .collect();
        if effective.is_empty() {
            return EditOutcome::NoOp;
        }
        let changed_bytes: usize = effective.iter().map(|p| p.new_bytes.len()).sum();
        for p in &effective {
            for (&ob, &nb) in p.old_bytes.iter().zip(p.new_bytes.iter()) {
                self.shadow_mod256 = self.shadow_mod256.wrapping_sub(ob).wrapping_add(nb);
            }
        }
        let dirty_ranges = coalesce_ranges(
            &effective
                .iter()
                .map(|p| (p.offset, p.offset.saturating_add(p.new_bytes.len())))
                .collect::<Vec<_>>(),
        );
        self.tx_seq = self.tx_seq.saturating_add(1);
        self.undo.push(label.clone(), self.tx_seq, effective);
        self.sync_diff_for_ranges(&dirty_ranges);
        if self.shadow.len() <= LAZY_HASH_THRESHOLD_BYTES {
            self.ensure_checksums();
        }
        self.last_dirty_ranges = dirty_ranges.clone();
        self.revision = self.revision.saturating_add(1);
        EditOutcome::Applied {
            changed_bytes,
            dirty_ranges,
            label,
        }
    }

    fn apply_planned_writes_atomic(
        &mut self,
        planned: &[(usize, Vec<u8>)],
        label: String,
    ) -> Result<EditOutcome, EditError> {
        let len = self.shadow.len();
        for (off, bytes) in planned {
            if off.checked_add(bytes.len()).is_none_or(|e| e > len) {
                return Err(EditError::OffsetOutOfBounds {
                    offset: *off,
                    size: bytes.len(),
                });
            }
        }
        let mut patches = Vec::with_capacity(planned.len());
        for (off, bytes) in planned {
            match self.shadow.write_slice_deferred_hash(*off, bytes) {
                Ok((old_bytes, new_bytes)) => {
                    if old_bytes != new_bytes {
                        patches.push(BytePatch {
                            offset: *off,
                            old_bytes,
                            new_bytes,
                        });
                    }
                }
                Err(_) => {
                    for p in patches.iter().rev() {
                        let _ = self
                            .shadow
                            .write_slice_deferred_hash(p.offset, &p.old_bytes);
                    }
                    return Err(EditError::OffsetOutOfBounds {
                        offset: *off,
                        size: bytes.len(),
                    });
                }
            }
        }
        Ok(self.commit_patches(label, patches))
    }

    /// Validates and writes one calibration cell from user text in the active display mode.
    pub fn edit_map_cell_text(
        &mut self,
        map_idx: usize,
        row: usize,
        col: usize,
        text: &str,
        mode: DisplayMode,
    ) -> Result<EditOutcome, EditError> {
        let def = self.ensure_writable(map_idx)?;
        let off = checked_cell_byte_offset(&def, row, col, self.shadow.len())
            .map_err(|_| EditError::CellOutOfBounds { row, col })?;
        let orig_raw = self
            .original
            .read_value(off, def.dtype, def.endian)
            .map_err(|_| EditError::OffsetOutOfBounds {
                offset: off,
                size: def.dtype.byte_size(),
            })?;
        let orig_eng = evaluate_scaling(&def.scaling.equation, orig_raw)
            .map_err(|e| EditError::ScalingError(e.to_string()))?;
        let raw_val = parse_cell_input(text, mode, &def, orig_eng)?;
        let encoded = encode_raw_masked(&self.shadow, off, raw_val, &def)?;
        let label = format!("Edit {} [{row},{col}]", def.name);
        self.apply_planned_writes_atomic(&[(off, encoded)], label)
    }

    /// Adjusts a cell or selection by `delta` (engineering delta in Eng/Delta/Pct modes,
    /// raw integer step in RawDec/RawHex modes) as a single atomic undoable transaction.
    pub fn apply_map_selection_step(
        &mut self,
        map_idx: usize,
        sel: CellSelection,
        delta: f64,
        mode: DisplayMode,
    ) -> Result<EditOutcome, EditError> {
        let def = self.ensure_writable(map_idx)?;
        validate_selection_bounds(&def, sel)?;
        if !delta.is_finite() {
            return Err(EditError::InvalidNumber("Step must be finite".into()));
        }
        let is_raw = matches!(mode, DisplayMode::RawDec | DisplayMode::RawHex);
        let matrix = self.extract_matrix(&def, !is_raw)?;
        let step = if is_raw {
            delta.signum().max(-1.0)
        } else {
            delta
        };
        let updated = apply_selection_edit(&matrix, sel, SelectionEditOp::AddDelta(step))
            .map_err(|e| EditError::InvalidSelection(e.to_string()))?;
        let planned = self.plan_selection_writes(&def, sel, &updated, !is_raw)?;
        let label = format!("Step {} ({step:+.2})", def.name);
        self.apply_planned_writes_atomic(&planned, label)
    }

    /// Applies a typed bulk edit operation (`AddDelta`, `ScalePercent`, `SetAbsolute`, `ClampRange`)
    /// across a rectangular selection as one atomic undoable shadow transaction.
    pub fn apply_map_selection_op(
        &mut self,
        map_idx: usize,
        sel: CellSelection,
        op: SelectionEditOp,
    ) -> Result<EditOutcome, EditError> {
        let def = self.ensure_writable(map_idx)?;
        validate_selection_bounds(&def, sel)?;
        let matrix = self.extract_matrix(&def, true)?;
        let updated = apply_selection_edit(&matrix, sel, op)
            .map_err(|e| EditError::InvalidSelection(e.to_string()))?;
        let planned = self.plan_selection_writes(&def, sel, &updated, true)?;
        let label = format!("Bulk edit {}", def.name);
        self.apply_planned_writes_atomic(&planned, label)
    }

    /// Bilinearly interpolates a rectangular region using surrounding border cells.
    pub fn apply_map_selection_interpolate(
        &mut self,
        map_idx: usize,
        sel: CellSelection,
    ) -> Result<EditOutcome, EditError> {
        let def = self.ensure_writable(map_idx)?;
        validate_selection_bounds(&def, sel)?;
        let matrix = self.extract_matrix(&def, true)?;
        let opts = RegionInterpOptions {
            mode: RegionInterpMode::Linear,
            axes: RegionInterpAxes::AllFourSides,
            allow_extrapolation: false,
            fallback_all_sides: true,
        };
        let res = interpolate_matrix_region(&matrix, sel, opts)
            .map_err(|e| EditError::InvalidSelection(e.to_string()))?;
        let planned = self.plan_selection_writes(&def, sel, &res.matrix, true)?;
        let label = format!("Interpolate {}", def.name);
        self.apply_planned_writes_atomic(&planned, label)
    }

    /// Applies 3x3 Gaussian smoothing across a 2D map (preserving borders unchanged).
    pub fn apply_map_smooth_3x3(&mut self, map_idx: usize) -> Result<EditOutcome, EditError> {
        let def = self.ensure_writable(map_idx)?;
        if def.rows < 3 || def.cols < 3 {
            return Err(EditError::InvalidSelection(
                "3x3 smoothing requires at least a 3x3 table".into(),
            ));
        }
        let matrix = self.extract_matrix(&def, true)?;
        let smoothed = gaussian_smooth_3x3(&matrix, 1.0);
        let sel = CellSelection {
            row_start: 1,
            row_end: def.rows - 2,
            col_start: 1,
            col_end: def.cols - 2,
        };
        let planned = self.plan_selection_writes(&def, sel, &smoothed, true)?;
        let label = format!("Smooth 3x3 {}", def.name);
        self.apply_planned_writes_atomic(&planned, label)
    }

    /// Toggles one bit inside a flag/bitmask parameter atomically.
    pub fn toggle_flag_bit(&mut self, map_idx: usize, bit: u8) -> Result<EditOutcome, EditError> {
        let def = self.ensure_writable(map_idx)?;
        let bits = def.dtype.byte_size() * 8;
        if usize::from(bit) >= bits || def.dtype == DType::F32 {
            return Err(EditError::UnsupportedRepresentation(format!(
                "Bit {bit} unsupported for {:?}",
                def.dtype
            )));
        }
        let off = checked_cell_byte_offset(&def, 0, 0, self.shadow.len())
            .map_err(|_| EditError::CellOutOfBounds { row: 0, col: 0 })?;
        let cur = self
            .shadow
            .read_value(off, def.dtype, def.endian)
            .map_err(|_| EditError::OffsetOutOfBounds {
                offset: off,
                size: def.dtype.byte_size(),
            })? as u32;
        let next = cur ^ (1u32 << bit);
        let encoded = encode_raw_exact(f64::from(next), def.dtype, def.endian)?;
        let label = format!("Toggle {} bit {bit}", def.name);
        self.apply_planned_writes_atomic(&[(off, encoded)], label)
    }

    /// Edits one single byte directly (used by native `HexView` nibble & ASCII edits).
    pub fn edit_hex_byte(&mut self, offset: usize, new_byte: u8) -> Result<EditOutcome, EditError> {
        if offset >= self.shadow.len() {
            return Err(EditError::OffsetOutOfBounds { offset, size: 1 });
        }
        let label = format!("Hex edit @ 0x{offset:04X} -> 0x{new_byte:02X}");
        self.apply_planned_writes_atomic(&[(offset, vec![new_byte])], label)
    }

    /// Validates and writes a multi-byte or single-byte typed word at `offset`.
    pub fn edit_hex_word_text(
        &mut self,
        offset: usize,
        text: &str,
        kind: DType,
        endian: Endian,
        decimal: bool,
    ) -> Result<EditOutcome, EditError> {
        let size = kind.byte_size();
        if offset
            .checked_add(size)
            .is_none_or(|e| e > self.shadow.len())
        {
            return Err(EditError::OffsetOutOfBounds { offset, size });
        }
        let bytes = parse_hex_word_input(text, kind, endian, decimal)?;
        let label = format!("Hex {kind:?} @ 0x{offset:04X}");
        self.apply_planned_writes_atomic(&[(offset, bytes)], label)
    }

    /// Undoes the last transaction via [`DeferredUndoStack`] without eager full-ROM hashing.
    pub fn undo(&mut self) -> Result<EditOutcome, EditError> {
        if !self.undo.status().can_undo {
            return Err(EditError::NothingToUndo);
        }
        let coalesced = coalesce_ranges(&self.undo.next_undo_ranges());
        let pre_sum = self.window_mod256(&coalesced);
        let (label, changed_bytes) =
            self.undo
                .undo(&mut self.shadow)
                .map_err(|e| EditError::OffsetOutOfBounds {
                    offset: 0,
                    size: e.to_string().len(),
                })?;
        self.finish_undo_redo(label, changed_bytes, pre_sum, coalesced)
    }

    /// Redoes the last undone transaction via [`DeferredUndoStack`] without eager full-ROM hashing.
    pub fn redo(&mut self) -> Result<EditOutcome, EditError> {
        if !self.undo.status().can_redo {
            return Err(EditError::NothingToRedo);
        }
        let coalesced = coalesce_ranges(&self.undo.next_redo_ranges());
        let pre_sum = self.window_mod256(&coalesced);
        let (label, changed_bytes) =
            self.undo
                .redo(&mut self.shadow)
                .map_err(|e| EditError::OffsetOutOfBounds {
                    offset: 0,
                    size: e.to_string().len(),
                })?;
        self.finish_undo_redo(label, changed_bytes, pre_sum, coalesced)
    }

    fn finish_undo_redo(
        &mut self,
        label: String,
        changed_bytes: usize,
        pre_sum: u8,
        coalesced: Vec<(usize, usize)>,
    ) -> Result<EditOutcome, EditError> {
        let post_sum = self.window_mod256(&coalesced);
        self.shadow_mod256 = self
            .shadow_mod256
            .wrapping_sub(pre_sum)
            .wrapping_add(post_sum);
        self.sync_diff_for_ranges(&coalesced);
        if self.is_dirty() && self.shadow.len() <= LAZY_HASH_THRESHOLD_BYTES {
            self.ensure_checksums();
        }
        self.last_dirty_ranges = coalesced;
        self.revision = self.revision.saturating_add(1);
        Ok(EditOutcome::Applied {
            changed_bytes,
            dirty_ranges: self.last_dirty_ranges.clone(),
            label,
        })
    }

    /// Reverts one cell back to its original immutable byte value (undoable).
    pub fn revert_cell(
        &mut self,
        map_idx: usize,
        row: usize,
        col: usize,
    ) -> Result<EditOutcome, EditError> {
        let def = self.ensure_writable(map_idx)?;
        let off = checked_cell_byte_offset(&def, row, col, self.shadow.len())
            .map_err(|_| EditError::CellOutOfBounds { row, col })?;
        let orig_bytes = self.original.read_window_vec(off, def.dtype.byte_size());
        let label = format!("Revert {} [{row},{col}]", def.name);
        self.apply_planned_writes_atomic(&[(off, orig_bytes)], label)
    }

    /// Reverts an entire map back to original immutable bytes atomically (undoable).
    pub fn revert_map(&mut self, map_idx: usize) -> Result<EditOutcome, EditError> {
        let def = self.ensure_writable(map_idx)?;
        let sz = def.dtype.byte_size();
        let mut planned = Vec::new();
        for r in 0..def.rows {
            for c in 0..def.cols {
                let off = checked_cell_byte_offset(&def, r, c, self.shadow.len())
                    .map_err(|_| EditError::CellOutOfBounds { row: r, col: c })?;
                let orig = self.original.read_window_vec(off, sz);
                let cur = self.shadow.read_window_vec(off, sz);
                if orig != cur {
                    planned.push((off, orig));
                }
            }
        }
        if planned.is_empty() {
            return Ok(EditOutcome::NoOp);
        }
        let label = format!("Revert map {}", def.name);
        self.apply_planned_writes_atomic(&planned, label)
    }

    /// Edits one ROM-backed axis breakpoint atomically with strict monotonicity validation.
    pub fn edit_axis_breakpoint(
        &mut self,
        map_idx: usize,
        is_y: bool,
        idx: usize,
        new_eng: f64,
    ) -> Result<EditOutcome, EditError> {
        let def = self.ensure_writable(map_idx)?;
        let (off, encoded, actual_eng) =
            plan_axis_breakpoint_write(self.shadow.len(), &def, is_y, idx, new_eng)?;
        let axis_name = if is_y { "Y" } else { "X" };
        let outcome = self.apply_planned_writes_atomic(
            &[(off, encoded)],
            format!("Edit {} {axis_name}[{idx}] = {actual_eng:.2}", def.name),
        )?;
        if matches!(outcome, EditOutcome::Applied { .. }) {
            if let Some(m) = self.defs.get_mut(map_idx) {
                let axis = if is_y { &mut m.y_axis } else { &mut m.x_axis };
                if let Some(ax) = axis.as_mut() {
                    if let Some(slot) = ax.values.get_mut(idx) {
                        *slot = actual_eng;
                    }
                }
            }
            self.revision = self.revision.saturating_add(1);
        }
        Ok(outcome)
    }

    /// Reverts a contiguous byte range back to original bytes atomically (undoable).
    pub fn revert_hex_range(
        &mut self,
        offset: usize,
        len: usize,
    ) -> Result<EditOutcome, EditError> {
        if len == 0 {
            return Ok(EditOutcome::NoOp);
        }
        if offset
            .checked_add(len)
            .is_none_or(|e| e > self.shadow.len())
        {
            return Err(EditError::OffsetOutOfBounds { offset, size: len });
        }
        let orig = self.original.read_window_vec(offset, len);
        let label = format!("Revert 0x{offset:04X} ({len} B)");
        self.apply_planned_writes_atomic(&[(offset, orig)], label)
    }

    /// Reverts all session edits back to original stock bytes atomically (undoable).
    /// Operates strictly in O(changed_ranges) without scanning untouched pages.
    pub fn revert_all(&mut self) -> Result<EditOutcome, EditError> {
        if self.changed_ranges.is_empty() {
            return Ok(EditOutcome::NoOp);
        }
        let planned: Vec<(usize, Vec<u8>)> = self
            .changed_ranges
            .iter()
            .map(|&(s, e)| (s, self.original.read_window_vec(s, e - s)))
            .collect();
        self.apply_planned_writes_atomic(&planned, "Revert all offline edits".to_owned())
    }

    /// Atomically applies a full shadow-RAM snapshot (used by `.kiviproj` checkout and
    /// opt-in shadow-only checksum repair). Original immutable ROM bytes are never modified
    /// and the entire diff is recorded as one undoable transaction.
    pub fn apply_shadow_snapshot(
        &mut self,
        target_bytes: &[u8],
        label: String,
    ) -> Result<EditOutcome, EditError> {
        let planned = plan_snapshot_diff(self.shadow.as_slice(), target_bytes)?;
        if planned.is_empty() {
            return Ok(EditOutcome::NoOp);
        }
        self.apply_planned_writes_atomic(&planned, label)
    }

    /// Hard-resets the session to a clean baseline (used after user confirms discarding edits).
    pub fn reset_clean(&mut self) {
        self.doc_id = self.doc_id.saturating_add(1);
        self.shadow = self.original.clone();
        self.undo.clear();
        self.reset_diff_state_clean();
        self.last_dirty_ranges.clear();
        self.revision = self.revision.saturating_add(1);
    }

    fn extract_matrix(&self, def: &MapDef, scaled: bool) -> Result<Vec<Vec<f64>>, EditError> {
        extract_matrix_from_mem(&self.shadow, def, scaled)
    }

    fn plan_selection_writes(
        &self,
        def: &MapDef,
        sel: CellSelection,
        matrix: &[Vec<f64>],
        scaled: bool,
    ) -> Result<Vec<(usize, Vec<u8>)>, EditError> {
        plan_selection_writes_for_mem(&self.shadow, def, sel, matrix, scaled)
    }
}
