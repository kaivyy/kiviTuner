//! ROM-backed, virtual/literal, and linked axis validation logic.

use kivi_core::types::Endian;
use kivi_defs::model::{axis_element_byte_offset, AxisDef, AxisProvenance, AxisSource};

use crate::pair_verify::{check_embedded_axis, dtype_from_spec, AxisCheckResult, VerifyAxisSpec};
use crate::rom_memory_map::RomMemoryRegion;

use super::rom_helpers::{dominant_region_overlap, span_overlaps_true_code_or_vectors};
use super::schema::*;

fn check_rom_axis(
    rom: &[u8],
    ax: &CompatAxisInput,
    regions: &[RomMemoryRegion],
    block_stats: Option<&[crate::blind_v2::prefilter::RomBlockStats]>,
    table_is_constant: bool,
) -> ItemAxisOutcome {
    if ax.length < 2 || ax.address == 0 || ax.address >= rom.len() {
        return ItemAxisOutcome {
            origin: AxisOriginClass::RomBackedInspected,
            rom_checked: true,
            rom_valid: false,
            virtual_checked: false,
            virtual_valid: false,
            missing: false,
            is_constant: false,
            region_kind: None,
            reason: "ROM-backed axis address is zero, out-of-bounds, or length < 2".to_string(),
        };
    }

    let eb = ax.elem_bytes.max(1);
    let model_ax = AxisDef {
        address: ax.address,
        length: ax.length,
        dtype: dtype_from_spec(eb, ax.is_signed, ax.is_float),
        endian: if ax.little_endian {
            Endian::Little
        } else {
            Endian::Big
        },
        major_stride_bits: ax.major_stride_bits,
        minor_stride_bits: ax.minor_stride_bits,
        source: AxisSource::InternalPure,
        provenance: AxisProvenance::RomBacked,
        ..Default::default()
    };

    let mut min_off = usize::MAX;
    let mut max_end = 0usize;
    let mut all_ff = true;
    let mut all_zero = true;
    for i in 0..ax.length {
        let off = axis_element_byte_offset(&model_ax, i);
        let Some(end) = off.checked_add(eb) else {
            return ItemAxisOutcome {
                origin: AxisOriginClass::RomBackedInspected,
                rom_checked: true,
                rom_valid: false,
                virtual_checked: false,
                virtual_valid: false,
                missing: false,
                is_constant: false,
                region_kind: None,
                reason: "Axis offset arithmetic overflow".to_string(),
            };
        };
        if end > rom.len() {
            return ItemAxisOutcome {
                origin: AxisOriginClass::RomBackedInspected,
                rom_checked: true,
                rom_valid: false,
                virtual_checked: false,
                virtual_valid: false,
                missing: false,
                is_constant: false,
                region_kind: None,
                reason: format!("Axis bytes end at 0x{end:X} > ROM length 0x{:X}", rom.len()),
            };
        }
        min_off = min_off.min(off);
        max_end = max_end.max(end);
        let sl = &rom[off..end];
        if !sl.iter().all(|&b| b == 0xFF) {
            all_ff = false;
        }
        if !sl.iter().all(|&b| b == 0x00) {
            all_zero = false;
        }
    }

    let reg = dominant_region_overlap(min_off, max_end, regions);
    if span_overlaps_true_code_or_vectors(min_off, max_end, rom.len(), reg, block_stats, false) {
        return ItemAxisOutcome {
            origin: AxisOriginClass::RomBackedInspected,
            rom_checked: true,
            rom_valid: false,
            virtual_checked: false,
            virtual_valid: false,
            missing: false,
            is_constant: false,
            region_kind: reg,
            reason: "ROM-backed axis overlaps true machine-code block or reset vectors".to_string(),
        };
    }

    if all_ff || (!table_is_constant && all_zero) {
        return ItemAxisOutcome {
            origin: AxisOriginClass::RomBackedInspected,
            rom_checked: true,
            rom_valid: false,
            virtual_checked: false,
            virtual_valid: false,
            missing: false,
            is_constant: true,
            region_kind: reg,
            reason: "ROM-backed axis reads erased/blank fill".to_string(),
        };
    }

    let spec = VerifyAxisSpec {
        address: ax.address,
        length: ax.length,
        elem_bytes: ax.elem_bytes,
        is_signed: ax.is_signed,
        is_float: ax.is_float,
        little_endian: ax.little_endian,
        major_stride_bits: ax.major_stride_bits,
        minor_stride_bits: ax.minor_stride_bits,
    };
    match check_embedded_axis(rom, &spec) {
        AxisCheckResult::Monotonic => ItemAxisOutcome {
            origin: AxisOriginClass::RomBackedInspected,
            rom_checked: true,
            rom_valid: true,
            virtual_checked: false,
            virtual_valid: false,
            missing: false,
            is_constant: false,
            region_kind: reg,
            reason: "ROM-backed monotonic axis valid".to_string(),
        },
        AxisCheckResult::Constant => ItemAxisOutcome {
            origin: AxisOriginClass::RomBackedInspected,
            rom_checked: !table_is_constant,
            rom_valid: false,
            virtual_checked: false,
            virtual_valid: false,
            missing: false,
            is_constant: true,
            region_kind: reg,
            reason: if table_is_constant {
                "Constant axis matches stock constant table".to_string()
            } else {
                "Constant axis on varying table".to_string()
            },
        },
        AxisCheckResult::Invalid => ItemAxisOutcome {
            origin: AxisOriginClass::RomBackedInspected,
            rom_checked: true,
            rom_valid: false,
            virtual_checked: false,
            virtual_valid: false,
            missing: false,
            is_constant: false,
            region_kind: reg,
            reason: "ROM-backed axis breakpoints failed monotonicity or decode check".to_string(),
        },
    }
}

fn check_virtual_axis(ax: &CompatAxisInput, expected_len: usize) -> ItemAxisOutcome {
    if !ax.virtual_values.is_empty() {
        let len_ok = ax.virtual_values.len() == expected_len || ax.length == expected_len;
        let finite_ok = ax.virtual_values.iter().all(|v| v.is_finite());
        let mono_ok = ax.virtual_values.len() < 2
            || ax.virtual_values.windows(2).all(|w| w[1] > w[0])
            || ax.virtual_values.windows(2).all(|w| w[0] > w[1])
            || (ax.virtual_values.windows(2).all(|w| w[1] >= w[0])
                && ax.virtual_values.last() != ax.virtual_values.first())
            || (ax.virtual_values.windows(2).all(|w| w[0] >= w[1])
                && ax.virtual_values.first() != ax.virtual_values.last());
        let valid = len_ok && finite_ok && mono_ok;
        return ItemAxisOutcome {
            origin: AxisOriginClass::VirtualFixedLiteral,
            rom_checked: false,
            rom_valid: false,
            virtual_checked: true,
            virtual_valid: valid,
            missing: false,
            is_constant: false,
            region_kind: None,
            reason: if valid {
                "Virtual/Fixed literal axis passed syntax & monotonicity sanity check".to_string()
            } else {
                "Malformed virtual literal axis (non-finite, length mismatch, or non-monotonic)"
                    .to_string()
            },
        };
    }

    ItemAxisOutcome {
        origin: AxisOriginClass::VirtualFixedLiteral,
        rom_checked: false,
        rom_valid: false,
        virtual_checked: true,
        virtual_valid: ax.has_virtual_labels && (ax.length == 0 || ax.length == expected_len),
        missing: false,
        is_constant: false,
        region_kind: None,
        reason: if ax.has_virtual_labels {
            "Virtual string labels present (not ROM-backed)".to_string()
        } else {
            "Empty virtual axis metadata".to_string()
        },
    }
}

pub(super) fn evaluate_axis_slot(
    rom: &[u8],
    ax_opt: Option<&CompatAxisInput>,
    expected_len: usize,
    regions: &[RomMemoryRegion],
    block_stats: Option<&[crate::blind_v2::prefilter::RomBlockStats]>,
    table_is_constant: bool,
) -> ItemAxisOutcome {
    let Some(ax) = ax_opt else {
        return ItemAxisOutcome {
            origin: AxisOriginClass::Missing,
            rom_checked: false,
            rom_valid: false,
            virtual_checked: false,
            virtual_valid: false,
            missing: true,
            is_constant: false,
            region_kind: None,
            reason: "Expected axis declaration is missing".to_string(),
        };
    };
    match ax.origin {
        AxisOriginClass::RomBackedInspected => {
            check_rom_axis(rom, ax, regions, block_stats, table_is_constant)
        }
        AxisOriginClass::VirtualFixedLiteral => check_virtual_axis(ax, expected_len),
        AxisOriginClass::UnresolvedLinked => ItemAxisOutcome {
            origin: AxisOriginClass::UnresolvedLinked,
            rom_checked: false,
            rom_valid: false,
            virtual_checked: false,
            virtual_valid: false,
            missing: false,
            is_constant: false,
            region_kind: None,
            reason: "Linked axis unresolved against ROM".to_string(),
        },
        AxisOriginClass::Missing | AxisOriginClass::NoneRequired => ItemAxisOutcome {
            origin: AxisOriginClass::Missing,
            rom_checked: false,
            rom_valid: false,
            virtual_checked: false,
            virtual_valid: false,
            missing: true,
            is_constant: false,
            region_kind: None,
            reason: "Axis provenance marked Missing".to_string(),
        },
    }
}
