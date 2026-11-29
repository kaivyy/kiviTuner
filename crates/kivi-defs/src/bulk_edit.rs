//! Bulk calibration definition transformations (offset shift, signedness, endianness,
//! visibility level, and category assignment) while honoring read-only locks.

use crate::model::{Definitions, MapDef};
use kivi_core::types::{DType, Endian};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BulkEditOp {
    ShiftAddress(i64),
    SetSigned(bool),
    SetLittleEndian(bool),
    SetVisibilityLevel(u8),
    SetCategory(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BulkEditReport {
    pub updated_count: usize,
    pub skipped_read_only: usize,
}

fn apply_signed_to_dtype(dtype: DType, signed: bool) -> DType {
    match (dtype, signed) {
        (DType::U8 | DType::I8, true) => DType::I8,
        (DType::U8 | DType::I8, false) => DType::U8,
        (DType::U16 | DType::I16, true) => DType::I16,
        (DType::U16 | DType::I16, false) => DType::U16,
        (DType::U32 | DType::I32, true) => DType::I32,
        (DType::U32 | DType::I32, false) => DType::U32,
        (DType::F32, _) => DType::F32,
    }
}

fn shift_addr(addr: usize, delta: i64) -> usize {
    if delta >= 0 {
        addr.saturating_add(delta as usize)
    } else {
        addr.saturating_sub(delta.unsigned_abs() as usize)
    }
}

/// Applies `op` across all items in `maps` (optionally limited to `target_ids`).
/// Respects `read_only` unless `force_read_only == true`.
pub fn bulk_edit_maps(
    maps: &mut [MapDef],
    target_ids: Option<&[String]>,
    op: &BulkEditOp,
    force_read_only: bool,
) -> BulkEditReport {
    let mut report = BulkEditReport::default();

    for m in maps.iter_mut() {
        if let Some(ids) = target_ids {
            if !ids.iter().any(|id| id == &m.id) {
                continue;
            }
        }
        if m.read_only && !force_read_only {
            report.skipped_read_only += 1;
            continue;
        }
        match op {
            BulkEditOp::ShiftAddress(delta) => {
                m.address = shift_addr(m.address, *delta);
                if let Some(ref mut x) = m.x_axis {
                    if x.address > 0 {
                        x.address = shift_addr(x.address, *delta);
                    }
                }
                if let Some(ref mut y) = m.y_axis {
                    if y.address > 0 {
                        y.address = shift_addr(y.address, *delta);
                    }
                }
            }
            BulkEditOp::SetSigned(signed) => {
                m.dtype = apply_signed_to_dtype(m.dtype, *signed);
            }
            BulkEditOp::SetLittleEndian(le) => {
                m.endian = if *le { Endian::Little } else { Endian::Big };
            }
            BulkEditOp::SetVisibilityLevel(lvl) => {
                m.vis_level = (*lvl).min(10);
            }
            BulkEditOp::SetCategory(cat) => {
                let c = cat.trim();
                if !c.is_empty() {
                    m.category = c.to_string();
                }
            }
        }
        report.updated_count += 1;
    }

    report
}

/// Applies `op` across all tables, constants, and flags inside `defs`.
pub fn bulk_edit_definitions(
    defs: &mut Definitions,
    op: &BulkEditOp,
    force_read_only: bool,
) -> BulkEditReport {
    let mut report = bulk_edit_maps(&mut defs.maps, None, op, force_read_only);

    for c in &mut defs.constants {
        if c.read_only && !force_read_only {
            report.skipped_read_only += 1;
            continue;
        }
        match op {
            BulkEditOp::ShiftAddress(delta) => c.address = shift_addr(c.address, *delta),
            BulkEditOp::SetSigned(signed) => c.dtype = apply_signed_to_dtype(c.dtype, *signed),
            BulkEditOp::SetLittleEndian(le) => {
                c.endian = if *le { Endian::Little } else { Endian::Big };
            }
            BulkEditOp::SetVisibilityLevel(lvl) => c.vis_level = (*lvl).min(10),
            BulkEditOp::SetCategory(cat) => {
                let trimmed = cat.trim();
                if !trimmed.is_empty() {
                    c.category = trimmed.to_string();
                }
            }
        }
        report.updated_count += 1;
    }

    for f in &mut defs.flags {
        if f.read_only && !force_read_only {
            report.skipped_read_only += 1;
            continue;
        }
        match op {
            BulkEditOp::ShiftAddress(delta) => f.address = shift_addr(f.address, *delta),
            BulkEditOp::SetSigned(_) => {}
            BulkEditOp::SetLittleEndian(le) => {
                f.endian = if *le { Endian::Little } else { Endian::Big };
            }
            BulkEditOp::SetVisibilityLevel(lvl) => f.vis_level = (*lvl).min(10),
            BulkEditOp::SetCategory(cat) => {
                let trimmed = cat.trim();
                if !trimmed.is_empty() {
                    f.category = trimmed.to_string();
                }
            }
        }
        report.updated_count += 1;
    }

    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bulk_edit_shifts_and_respects_read_only() {
        let mut maps = vec![
            MapDef {
                id: "m1".to_string(),
                address: 0x100,
                dtype: DType::U16,
                endian: Endian::Big,
                ..Default::default()
            },
            MapDef {
                id: "m2".to_string(),
                address: 0x200,
                read_only: true,
                ..Default::default()
            },
        ];

        let rep = bulk_edit_maps(&mut maps, None, &BulkEditOp::ShiftAddress(0x20), false);
        assert_eq!(rep.updated_count, 1);
        assert_eq!(rep.skipped_read_only, 1);
        assert_eq!(maps[0].address, 0x120);
        assert_eq!(maps[1].address, 0x200);

        bulk_edit_maps(&mut maps, None, &BulkEditOp::SetSigned(true), false);
        assert_eq!(maps[0].dtype, DType::I16);
        bulk_edit_maps(&mut maps, None, &BulkEditOp::SetLittleEndian(true), false);
        assert_eq!(maps[0].endian, Endian::Little);
    }
}
