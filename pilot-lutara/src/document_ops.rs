//! Cell, selection, hex, axis, undo/redo, and revert operations on [`DocumentSession`].

use kivi_core::types::{DType, Endian};
use kivi_defs::expr::evaluate_scaling;
use kivi_defs::map_ops::{
    apply_selection_edit, interpolate_matrix_region, CellSelection, RegionInterpAxes,
    RegionInterpMode, RegionInterpOptions, SelectionEditOp,
};
use kivi_defs::model::{checked_cell_byte_offset, MapDef};
use kivi_defs::smoothing::gaussian_smooth_3x3;

use crate::app::DisplayMode;
use crate::document::{DocumentSession, EditError, EditOutcome, LAZY_HASH_THRESHOLD_BYTES};
use crate::document_parse::{
    coalesce_ranges, encode_raw_exact, encode_raw_masked, extract_matrix_from_mem,
    parse_cell_input, parse_hex_word_input, plan_axis_breakpoint_write,
    plan_selection_writes_for_mem, plan_snapshot_diff_mem, validate_selection_bounds,
};

impl DocumentSession {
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

    /// Undoes the last transaction via `DeferredUndoStack` without eager full-ROM hashing.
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

    /// Redoes the last undone transaction via `DeferredUndoStack` without eager full-ROM hashing.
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

    /// Atomically applies a full shadow-RAM snapshot without materializing `flat_cache`.
    pub fn apply_shadow_snapshot(
        &mut self,
        target_bytes: &[u8],
        label: String,
    ) -> Result<EditOutcome, EditError> {
        let planned = plan_snapshot_diff_mem(&self.shadow, target_bytes)?;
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
