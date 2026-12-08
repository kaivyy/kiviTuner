use kivi_core::memory_map::MemoryMap;
use kivi_core::undo_history::BytePatch;
use kivi_defs::model::{
    checked_axis_element_byte_offset, checked_cell_byte_offset, AxisDef, AxisProvenance, MapDef,
};

pub(crate) fn ensure_writable_map(map_def: &MapDef) -> Result<(), String> {
    if map_def.read_only {
        return Err(format!(
            "Map '{}' is marked read-only and cannot be modified",
            map_def.name
        ));
    }
    Ok(())
}

fn check_axis_matches_authoritative(
    caller: Option<&AxisDef>,
    auth: Option<&AxisDef>,
    map_name: &str,
    label: &str,
) -> Result<(), String> {
    match (caller, auth) {
        (_, None) => Ok(()),
        (None, Some(a)) => {
            if a.read_only
                || a.provenance_unverified
                || a.effective_provenance() != AxisProvenance::RomBacked
            {
                return Err(format!(
                    "Map '{map_name}' omitted authoritative {label} axis metadata"
                ));
            }
            Ok(())
        }
        (Some(c), Some(a)) => {
            if !c.read_only && a.read_only {
                return Err(format!(
                    "{label} axis on '{map_name}' is marked read-only in authoritative workspace definitions"
                ));
            }
            if c.address != a.address
                || c.length != a.length
                || c.dtype != a.dtype
                || c.endian != a.endian
                || c.major_stride_bits != a.major_stride_bits
                || c.minor_stride_bits != a.minor_stride_bits
            {
                return Err(format!(
                    "{label} axis geometry on '{map_name}' does not match authoritative workspace definition"
                ));
            }
            if c.effective_provenance() != a.effective_provenance()
                || (!c.provenance_unverified && a.provenance_unverified)
            {
                return Err(format!(
                    "{label} axis provenance on '{map_name}' was forged or upgraded relative to authoritative workspace definition"
                ));
            }
            Ok(())
        }
    }
}

pub(crate) fn collect_axis_byte_ranges(axis: &AxisDef, rom_len: usize) -> Vec<(usize, usize)> {
    if axis.address == 0 || axis.length == 0 {
        return Vec::new();
    }
    let elem = axis.dtype.byte_size().max(1);
    (0..axis.length)
        .filter_map(|idx| checked_axis_element_byte_offset(axis, idx, rom_len).ok())
        .map(|off| (off, off + elem))
        .collect()
}

pub(crate) fn byte_ranges_overlap(a: &[(usize, usize)], b: &[(usize, usize)]) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a.len().saturating_mul(b.len()) <= 256 {
        return a
            .iter()
            .any(|&(s1, e1)| b.iter().any(|&(s2, e2)| s1 < e2 && s2 < e1));
    }
    let (probe, index_src) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let mut intervals = index_src.to_vec();
    intervals.sort_unstable_by_key(|&(s, e)| (s, e));
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(intervals.len());
    for (s, e) in intervals {
        if s >= e {
            continue;
        }
        if let Some(last) = merged.last_mut() {
            if s <= last.1 {
                last.1 = last.1.max(e);
                continue;
            }
        }
        merged.push((s, e));
    }
    probe.iter().any(|&(s1, e1)| {
        if s1 >= e1 {
            return false;
        }
        let idx = merged.partition_point(|&(ms, _)| ms < e1);
        idx > 0 && merged[idx - 1].1 > s1
    })
}

fn collect_map_bounding_span(map_def: &MapDef, rom_len: usize) -> Vec<(usize, usize)> {
    if map_def.rows == 0 || map_def.cols == 0 {
        return Vec::new();
    }
    let elem = map_def.dtype.byte_size().max(1);
    let mut min_off = usize::MAX;
    let mut max_end = 0usize;
    for &(r, c) in &[
        (0, 0),
        (0, map_def.cols - 1),
        (map_def.rows - 1, 0),
        (map_def.rows - 1, map_def.cols - 1),
    ] {
        if let Ok(off) = checked_cell_byte_offset(map_def, r, c, rom_len) {
            min_off = min_off.min(off);
            max_end = max_end.max(off.saturating_add(elem));
        }
    }
    if min_off < max_end {
        vec![(min_off, max_end)]
    } else {
        Vec::new()
    }
}

pub(crate) fn collect_map_cell_ranges_for_overlap(
    map_def: &MapDef,
    rom_len: usize,
) -> Vec<(usize, usize)> {
    let elem = map_def.dtype.byte_size().max(1);
    let Some(total) = map_def.rows.checked_mul(map_def.cols) else {
        return collect_map_bounding_span(map_def, rom_len);
    };
    if total == 0 {
        return Vec::new();
    }
    if total > 65_536 {
        return collect_map_bounding_span(map_def, rom_len);
    }
    let mut ranges = Vec::with_capacity(total);
    for r in 0..map_def.rows {
        for c in 0..map_def.cols {
            if let Ok(off) = checked_cell_byte_offset(map_def, r, c, rom_len) {
                ranges.push((off, off + elem));
            }
        }
    }
    ranges
}

/// Validates a caller-supplied `MapDef` against registered `workspace_maps` and returns
/// the authoritative `MapDef` when registered. Prevents forged `read_only`, geometry,
/// or axis-provenance downgrades across IPC boundaries.
pub(crate) fn resolve_authoritative_map_for_mutation(
    caller_map: &MapDef,
    workspace_maps: &[MapDef],
    rom_len: usize,
    explicit_z_ranges: Option<&[(usize, usize)]>,
) -> Result<MapDef, String> {
    let caller_uid = caller_map
        .unique_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let auth = workspace_maps.iter().find(|m| {
        m.id == caller_map.id
            || caller_uid.is_some_and(|u| {
                m.unique_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    == Some(u)
            })
    });

    if let Some(auth_map) = auth {
        ensure_writable_map(auth_map)?;
        ensure_writable_map(caller_map)?;
        if caller_map.address != auth_map.address
            || caller_map.rows != auth_map.rows
            || caller_map.cols != auth_map.cols
            || caller_map.dtype != auth_map.dtype
            || caller_map.endian != auth_map.endian
            || caller_map.column_major != auth_map.column_major
            || caller_map.major_stride_bits != auth_map.major_stride_bits
            || caller_map.minor_stride_bits != auth_map.minor_stride_bits
        {
            return Err(format!(
                "Map '{}' layout does not match authoritative workspace definition",
                caller_map.name
            ));
        }
        check_axis_matches_authoritative(
            caller_map.x_axis.as_ref(),
            auth_map.x_axis.as_ref(),
            &caller_map.name,
            "X",
        )?;
        check_axis_matches_authoritative(
            caller_map.y_axis.as_ref(),
            auth_map.y_axis.as_ref(),
            &caller_map.name,
            "Y",
        )?;
        return Ok(auth_map.clone());
    }

    ensure_writable_map(caller_map)?;
    if explicit_z_ranges.is_none()
        && caller_map
            .rows
            .checked_mul(caller_map.cols)
            .is_none_or(|total| total == 0 || total > 65_536)
    {
        return Err(format!(
            "Unregistered map '{}' cell dimensions ({}x{}) exceed safety bound 65536",
            caller_map.name, caller_map.rows, caller_map.cols
        ));
    }
    if !workspace_maps.is_empty() {
        let owned_ranges;
        let caller_z_ranges = match explicit_z_ranges {
            Some(r) => r,
            None => {
                owned_ranges = collect_map_cell_ranges_for_overlap(caller_map, rom_len);
                &owned_ranges
            }
        };
        if !caller_z_ranges.is_empty() {
            for ws_map in workspace_maps {
                if ws_map.read_only {
                    let ro_ranges = collect_map_cell_ranges_for_overlap(ws_map, rom_len);
                    if byte_ranges_overlap(caller_z_ranges, &ro_ranges) {
                        return Err(format!(
                            "Map '{}' overlaps read-only workspace definition '{}'",
                            caller_map.name, ws_map.name
                        ));
                    }
                }
                for ws_ax in [ws_map.x_axis.as_ref(), ws_map.y_axis.as_ref()]
                    .into_iter()
                    .flatten()
                {
                    if !ws_ax.is_rom_editable_for_len(rom_len) {
                        let protected_ax = collect_axis_byte_ranges(ws_ax, rom_len);
                        if byte_ranges_overlap(caller_z_ranges, &protected_ax) {
                            return Err(format!(
                                "Map '{}' overlaps non-editable workspace axis on '{}'",
                                caller_map.name, ws_map.name
                            ));
                        }
                    }
                }
            }
        }
    }
    Ok(caller_map.clone())
}

pub(crate) fn rollback_mem_patches(mem: &mut MemoryMap, patches: &[BytePatch]) {
    for patch in patches.iter().rev() {
        let _ = mem.write_slice_deferred_hash(patch.offset, &patch.old_bytes);
    }
}

fn axis_overlaps_changed_ranges(
    axis: &AxisDef,
    changed_ranges: &[(usize, usize)],
    changed_span: (usize, usize),
    rom_len: usize,
) -> bool {
    if axis.address == 0
        || axis.length == 0
        || axis.effective_provenance() != AxisProvenance::RomBacked
    {
        return false;
    }
    let elem = axis.dtype.byte_size().max(1);
    if let (Ok(first), Ok(last)) = (
        checked_axis_element_byte_offset(axis, 0, rom_len),
        checked_axis_element_byte_offset(axis, axis.length - 1, rom_len),
    ) {
        let ax_min = first.min(last);
        let ax_max = first.max(last).saturating_add(elem);
        if ax_max <= changed_span.0 || ax_min >= changed_span.1 {
            return false;
        }
    }
    let ax_ranges = collect_axis_byte_ranges(axis, rom_len);
    byte_ranges_overlap(&ax_ranges, changed_ranges)
}

/// Re-hydrates workspace axes only when edited byte ranges actually overlap a ROM-backed axis.
pub(crate) fn hydrate_workspace_axes_if_affected(
    maps: &mut [MapDef],
    mem: &MemoryMap,
    xdf_defs: Option<&mut kivi_defs::model::Definitions>,
    changed_ranges: &[(usize, usize)],
) -> bool {
    if changed_ranges.is_empty() {
        return false;
    }
    let rom = mem.as_slice();
    let rom_len = rom.len();
    let mut span_min = usize::MAX;
    let mut span_max = 0usize;
    for &(s, e) in changed_ranges {
        if s < e {
            span_min = span_min.min(s);
            span_max = span_max.max(e);
        }
    }
    if span_min >= span_max {
        return false;
    }
    let changed_span = (span_min, span_max);

    let mut any_axis_affected = maps.iter().any(|m| {
        [m.x_axis.as_ref(), m.y_axis.as_ref()]
            .into_iter()
            .flatten()
            .any(|ax| axis_overlaps_changed_ranges(ax, changed_ranges, changed_span, rom_len))
    });

    if let Some(defs) = xdf_defs {
        if !any_axis_affected {
            any_axis_affected = defs.maps.iter().any(|m| {
                [m.x_axis.as_ref(), m.y_axis.as_ref()]
                    .into_iter()
                    .flatten()
                    .any(|ax| axis_overlaps_changed_ranges(ax, changed_ranges, changed_span, rom_len))
            }) || defs.functions.iter().any(|f| {
                axis_overlaps_changed_ranges(&f.x_axis, changed_ranges, changed_span, rom_len)
                    || axis_overlaps_changed_ranges(&f.y_axis, changed_ranges, changed_span, rom_len)
            });
        }
        if any_axis_affected {
            kivi_defs::xdf::hydrate_maps_axes_from_rom(maps, rom);
            kivi_defs::xdf::hydrate_definitions_axes_from_rom(defs, rom);
            return true;
        }
        return false;
    }

    if any_axis_affected {
        kivi_defs::xdf::hydrate_maps_axes_from_rom(maps, rom);
        return true;
    }
    false
}

