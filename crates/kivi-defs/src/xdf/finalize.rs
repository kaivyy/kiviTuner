use super::types::{
    apply_base_offset, build_literal_axis_labels, extract_axis_breakpoints, parse_type_flags,
    AxisState, ParsedProvenanceMeta, TableState, MAX_AXIS_POINTS, MAX_LINK_DEPTH, MAX_TABLE_CELLS,
};
use crate::model::{
    AxisDef, AxisProvenance, AxisSource, ConstantDef, Definitions, FlagDef, MapDef, MapKind,
    Scaling,
};
use kivi_core::types::{DType, Endian};
use std::collections::HashMap;

pub(super) fn finalize_axis(
    axis: &AxisState,
    fallback_len: usize,
    base_offset: i64,
    base_subtract: i64,
) -> AxisDef {
    let (dtype, endian, _) = parse_type_flags(axis.flags, axis.bits);
    let len = if axis.cols > 1 {
        axis.cols
    } else if axis.rows > 1 {
        axis.rows
    } else if let Some(cnt) = axis.indexcount {
        cnt.max(1)
    } else {
        fallback_len.max(1)
    }
    .min(MAX_AXIS_POINTS);

    let shifted_address = if axis.has_embedded_data && axis.address_explicit {
        apply_base_offset(axis.address, base_offset, base_subtract)
    } else {
        axis.address
    };

    let literal_labels = build_literal_axis_labels(&axis.labels, len);
    let values = extract_axis_breakpoints(&axis.labels, axis.indexcount);
    let has_labels = !literal_labels.is_empty() || !values.is_empty();

    let linked_fn = axis.embed_type == Some(2) && !axis.link_obj_id.is_empty();
    let linked_tbl = axis.embed_type == Some(3) && !axis.link_obj_id.is_empty();
    let rom_backed_direct =
        !linked_fn && !linked_tbl && axis.has_embedded_data && shifted_address > 0;

    let legacy_resolved = || {
        if linked_fn {
            (
                AxisSource::LinkedFunction,
                AxisProvenance::RomBacked,
                shifted_address,
                None,
            )
        } else if linked_tbl {
            (
                AxisSource::LinkedTable,
                AxisProvenance::RomBacked,
                shifted_address,
                None,
            )
        } else if rom_backed_direct {
            (
                AxisSource::InternalPure,
                AxisProvenance::RomBacked,
                shifted_address,
                None,
            )
        } else if has_labels {
            let reason = if values.is_empty() && !literal_labels.is_empty() {
                Some("fixed non-numeric or uncounted XDF axis labels".to_string())
            } else {
                None
            };
            (AxisSource::External, AxisProvenance::Fixed, 0, reason)
        } else if matches!(axis.embed_type, Some(2 | 3)) && axis.link_obj_id.is_empty() {
            (
                AxisSource::External,
                AxisProvenance::Missing,
                0,
                Some("linked axis missing linkobjid".to_string()),
            )
        } else if len > 1 || axis.has_embedded_data {
            let (prov, reason) = if len > 1 {
                (
                    AxisProvenance::Virtual,
                    Some("virtual index axis (no ROM breakpoint address)".to_string()),
                )
            } else {
                (
                    AxisProvenance::Missing,
                    Some("axis has no ROM breakpoint address or fixed labels".to_string()),
                )
            };
            (AxisSource::External, prov, 0, Some(reason.unwrap()))
        } else {
            (
                AxisSource::External,
                AxisProvenance::Missing,
                0,
                Some("axis has no breakpoint definition".to_string()),
            )
        }
    };

    let (source, provenance, provenance_unverified, address, state_reason) =
        match &axis.kivi_provenance {
            ParsedProvenanceMeta::Absent => {
                let (src, prov, addr, reason) = legacy_resolved();
                (src, prov, prov == AxisProvenance::RomBacked, addr, reason)
            }
            ParsedProvenanceMeta::Invalid(reason) => (
                AxisSource::External,
                AxisProvenance::Unsupported,
                false,
                0,
                Some(reason.clone()),
            ),
            ParsedProvenanceMeta::Valid {
                provenance: AxisProvenance::Inferred,
                ..
            } => {
                let inferred_addr = if axis.has_embedded_data && axis.address_explicit {
                    shifted_address
                } else {
                    0
                };
                (
                    AxisSource::External,
                    AxisProvenance::Inferred,
                    false,
                    inferred_addr,
                    Some(
                        "Heuristically inferred axis from blind scan; verify against ECU definition"
                            .to_string(),
                    ),
                )
            }
            ParsedProvenanceMeta::Valid {
                provenance: AxisProvenance::RomBacked,
                unverified,
            } => {
                if linked_fn {
                    (
                        AxisSource::LinkedFunction,
                        AxisProvenance::RomBacked,
                        *unverified,
                        shifted_address,
                        None,
                    )
                } else if linked_tbl {
                    (
                        AxisSource::LinkedTable,
                        AxisProvenance::RomBacked,
                        *unverified,
                        shifted_address,
                        None,
                    )
                } else if rom_backed_direct {
                    (
                        AxisSource::InternalPure,
                        AxisProvenance::RomBacked,
                        *unverified,
                        shifted_address,
                        None,
                    )
                } else if has_labels {
                    (
                        AxisSource::External,
                        AxisProvenance::Fixed,
                        false,
                        0,
                        Some(
                            "XDF metadata marked rom_backed without a valid non-zero ROM address; preserving fixed labels (ROM access blocked)"
                                .to_string(),
                        ),
                    )
                } else {
                    (
                        AxisSource::External,
                        AxisProvenance::Missing,
                        false,
                        0,
                        Some(
                            "XDF metadata marked rom_backed without a valid non-zero ROM address (ROM access blocked)"
                                .to_string(),
                        ),
                    )
                }
            }
            ParsedProvenanceMeta::Valid {
                provenance: AxisProvenance::Fixed,
                ..
            } => {
                let reason = if values.is_empty() && !literal_labels.is_empty() {
                    Some("fixed non-numeric or uncounted XDF axis labels".to_string())
                } else {
                    None
                };
                (AxisSource::External, AxisProvenance::Fixed, false, 0, reason)
            }
            ParsedProvenanceMeta::Valid {
                provenance: AxisProvenance::Virtual,
                ..
            } => (
                AxisSource::External,
                AxisProvenance::Virtual,
                false,
                0,
                Some("virtual index axis (no ROM breakpoint address)".to_string()),
            ),
            ParsedProvenanceMeta::Valid {
                provenance: AxisProvenance::Missing,
                ..
            } => {
                let reason =
                    if matches!(axis.embed_type, Some(2 | 3)) && axis.link_obj_id.is_empty() {
                        "linked axis missing linkobjid".to_string()
                    } else {
                        "axis has no ROM breakpoint address or fixed labels".to_string()
                    };
                (
                    AxisSource::External,
                    AxisProvenance::Missing,
                    false,
                    0,
                    Some(reason),
                )
            }
            ParsedProvenanceMeta::Valid {
                provenance: AxisProvenance::Unsupported,
                ..
            } => (
                AxisSource::External,
                AxisProvenance::Unsupported,
                false,
                0,
                Some("unsupported axis representation".to_string()),
            ),
        };

    let major_stride_bits = if axis.major_stride_bits == axis.bits as i32 {
        0
    } else {
        axis.major_stride_bits
    };
    let minor_stride_bits = if axis.minor_stride_bits == axis.bits as i32 {
        0
    } else {
        axis.minor_stride_bits
    };

    AxisDef {
        address,
        length: len,
        dtype,
        endian,
        scaling: Scaling {
            equation: axis.equation.clone(),
            unit: axis.unit.clone(),
            decimals: axis.decimals,
        },
        values,
        source,
        link_obj_id: if axis.link_obj_id.is_empty() {
            None
        } else {
            Some(axis.link_obj_id.clone())
        },
        major_stride_bits,
        minor_stride_bits,
        labels: literal_labels,
        output_type: axis.output_type,
        min_val: axis.min_val,
        max_val: axis.max_val,
        use_low_range: false,
        use_high_range: false,
        da_link_id: if axis.da_link_id.is_empty() {
            None
        } else {
            Some(axis.da_link_id.clone())
        },
        base_flags: axis.base_flags,
        read_only: (axis.base_flags & 0x02) != 0,
        vis_level: axis.vis_level,
        fine_step: axis.fine_step,
        coarse_step: axis.coarse_step,
        data_type: axis.data_type,
        unit_type: axis.unit_type,
        math_vars: axis.math_vars.clone(),
        provenance,
        provenance_unverified,
        raw_values: Vec::new(),
        state_reason,
        conversion_error: None,
        labels_from_rom: false,
    }
}

pub(super) fn finalize_table(
    table: TableState,
    base_offset: i64,
    base_subtract: i64,
) -> Option<MapDef> {
    let z_axis = table.axes.get("z");
    let x_axis_raw = table.axes.get("x");
    let y_axis_raw = table.axes.get("y");

    let address = z_axis.map(|z| z.address).unwrap_or(0);
    let has_z_embedded = z_axis.is_some_and(|z| z.has_embedded_data);
    if !has_z_embedded && address == 0 {
        return None;
    }

    let (rows, cols, dtype, endian, col_major) = if let Some(z) = z_axis {
        let (dt, end, cm) = parse_type_flags(z.flags, z.bits);
        let y_axis_len = y_axis_raw.and_then(|y| {
            y.indexcount
                .or((y.rows > 1).then_some(y.rows))
                .or((y.cols > 1).then_some(y.cols))
                .or((!y.labels.is_empty()).then_some(y.labels.len()))
        });
        let x_axis_len = x_axis_raw.and_then(|x| {
            x.indexcount
                .or((x.cols > 1).then_some(x.cols))
                .or((x.rows > 1).then_some(x.rows))
                .or((!x.labels.is_empty()).then_some(x.labels.len()))
        });
        let r = if z.rows_explicit {
            z.rows
        } else {
            z.indexcount.or(y_axis_len).unwrap_or(z.rows)
        }
        .max(1);
        let c = if z.cols_explicit {
            z.cols
        } else {
            z.indexcount.or(x_axis_len).unwrap_or(z.cols)
        }
        .max(1);
        (r, c, dt, end, cm)
    } else {
        (1, 1, DType::U8, Endian::Big, false)
    };

    // Guard total table allocation safely at MAX_TABLE_CELLS (65,536).
    let (safe_rows, safe_cols) = if rows.saturating_mul(cols) > MAX_TABLE_CELLS {
        let clamped_r = rows.min(MAX_TABLE_CELLS);
        let clamped_c = (MAX_TABLE_CELLS / clamped_r.max(1)).max(1);
        (clamped_r, clamped_c)
    } else {
        (rows, cols)
    };

    let (equation, unit, decimals, output_type, z_min, z_max) = if let Some(z) = z_axis {
        (
            if z.equation.is_empty() {
                table.equation.clone()
            } else {
                z.equation.clone()
            },
            z.unit.clone(),
            z.decimals,
            z.output_type,
            z.min_val,
            z.max_val,
        )
    } else {
        (table.equation.clone(), String::new(), 2, 1, None, None)
    };

    let should_emit_axis = |ax: &AxisState| {
        ax.has_embedded_data
            || !ax.labels.is_empty()
            || !ax.link_obj_id.is_empty()
            || !ax.da_link_id.is_empty()
            || matches!(ax.embed_type, Some(1..=3))
            || ax.kivi_provenance != ParsedProvenanceMeta::Absent
    };

    let x_axis = x_axis_raw.and_then(|x| {
        if should_emit_axis(x) {
            Some(finalize_axis(x, safe_cols, base_offset, base_subtract))
        } else {
            None
        }
    });

    let y_axis = y_axis_raw.and_then(|y| {
        if should_emit_axis(y) {
            Some(finalize_axis(y, safe_rows, base_offset, base_subtract))
        } else {
            None
        }
    });

    let name = if table.title.trim().is_empty() {
        format!("Table_0x{:X}", address)
    } else {
        table.title.trim().to_string()
    };

    let category = resolve_joined_category(&table.cat_mems, &table.category);
    let address = apply_base_offset(address, base_offset, base_subtract);
    let id = format!("map_{:x}", address);

    let use_low_range = (table.flags & 0x10) != 0;
    let use_high_range = (table.flags & 0x20) != 0;

    let (fine_step, coarse_step, data_type, unit_type, z_base_flags, z_vis) = z_axis
        .map(|z| {
            (
                z.fine_step,
                z.coarse_step,
                z.data_type,
                z.unit_type,
                z.base_flags,
                z.vis_level,
            )
        })
        .unwrap_or((None, None, None, None, 0, 0));
    let combined_base_flags = table.base_flags | z_base_flags;
    let effective_vis = if table.vis_level > 0 { table.vis_level } else { z_vis };

    Some(MapDef {
        id,
        name,
        category,
        address,
        rows: safe_rows,
        cols: safe_cols,
        dtype,
        endian,
        column_major: col_major,
        major_stride_bits: z_axis
            .map(|z| {
                if z.major_stride_bits == z.bits as i32 {
                    0
                } else {
                    z.major_stride_bits
                }
            })
            .unwrap_or(0),
        minor_stride_bits: z_axis
            .map(|z| {
                if z.minor_stride_bits == z.bits as i32 {
                    0
                } else {
                    z.minor_stride_bits
                }
            })
            .unwrap_or(0),
        scaling: Scaling {
            equation,
            unit,
            decimals,
        },
        x_axis,
        y_axis,
        description: table.description.trim().to_string(),
        unique_id: if table.unique_id.is_empty() {
            None
        } else {
            Some(table.unique_id)
        },
        kind: MapKind::Table,
        bit_mask: None,
        output_type,
        min_val: z_min,
        max_val: z_max,
        use_low_range,
        use_high_range,
        cell_equations: table.cell_equations,
        math_vars: table.math_vars,
        da_link_id: if table.da_link_id.is_empty() {
            None
        } else {
            Some(table.da_link_id)
        },
        origin: Some("definition".to_string()),
        base_flags: combined_base_flags,
        read_only: (combined_base_flags & 0x02) != 0,
        vis_level: effective_vis,
        fine_step,
        coarse_step,
        data_type,
        unit_type,
        lookup_ref_id: if table.lookup_ref_id.is_empty() {
            None
        } else {
            Some(table.lookup_ref_id)
        },
        inline_lookup: table.inline_lookup,
        disable_arbitrary_input: table.disable_arbitrary_input,
        ..Default::default()
    })
}

pub(super) fn resolve_joined_category(cat_mems: &[(usize, String)], fallback: &str) -> String {
    if !cat_mems.is_empty() {
        let mut sorted = cat_mems.to_vec();
        sorted.sort_by_key(|(lvl, _)| *lvl);
        let mut parts: Vec<String> = Vec::new();
        for (_, name) in sorted {
            let trimmed = name.trim();
            if !trimmed.is_empty() && !parts.iter().any(|p| p == trimmed) {
                parts.push(trimmed.to_string());
            }
        }
        if !parts.is_empty() {
            return parts.join(" / ");
        }
    }
    let fb = fallback.trim();
    if fb.is_empty() {
        "Other".to_string()
    } else {
        fb.to_string()
    }
}

pub(super) type TableLinkMeta = (
    usize,
    usize,
    usize,
    DType,
    Endian,
    i32,
    i32,
    Scaling,
    Vec<f64>,
    Vec<String>,
    bool,
    bool,
);

fn choose_function_link_axis(f: &crate::model::FunctionDef) -> AxisDef {
    let y_present = f.y_axis.length > 0
        || f.y_axis.address > 0
        || !f.y_axis.labels.is_empty()
        || !f.y_axis.values.is_empty()
        || f.y_axis.provenance != AxisProvenance::Missing
        || f.y_axis.state_reason.is_some()
        || matches!(
            f.y_axis.source,
            AxisSource::LinkedFunction | AxisSource::LinkedTable
        );
    let mut chosen = if y_present {
        f.y_axis.clone()
    } else {
        f.x_axis.clone()
    };
    if f.read_only {
        chosen.read_only = true;
    }
    chosen
}

type LinkEdgeTarget = (bool, String);
type TableLinkEdgeMap = HashMap<String, (usize, Option<LinkEdgeTarget>)>;
type FuncLinkEdgeMap = HashMap<String, Option<LinkEdgeTarget>>;

struct LinkedAxisResolutionContext<'a> {
    table_lookup: &'a HashMap<String, TableLinkMeta>,
    func_lookup: &'a HashMap<String, AxisDef>,
    table_edges: &'a TableLinkEdgeMap,
    func_edges: &'a FuncLinkEdgeMap,
}

fn detect_linked_cycle(
    start_uid: Option<&str>,
    start_is_table: bool,
    initial_target: &str,
    initial_target_is_table: bool,
    table_edges: &TableLinkEdgeMap,
    func_edges: &FuncLinkEdgeMap,
) -> Option<String> {
    let mut visited: std::collections::HashSet<String> = std::collections::HashSet::new();
    if let Some(uid) = start_uid.filter(|s| !s.is_empty()) {
        visited.insert(format!(
            "{}:{}",
            if start_is_table { "tbl" } else { "fn" },
            uid
        ));
    }
    let mut cur_is_table = initial_target_is_table;
    let mut cur_id = initial_target.to_string();
    for _ in 0..=MAX_LINK_DEPTH {
        let key = format!("{}:{}", if cur_is_table { "tbl" } else { "fn" }, cur_id);
        if !visited.insert(key) {
            return Some(cur_id);
        }
        let next = if cur_is_table {
            table_edges
                .get(&cur_id)
                .and_then(|(addr, ax_edge)| if *addr == 0 { ax_edge.clone() } else { None })
        } else {
            func_edges.get(&cur_id).cloned().flatten()
        };
        let (next_is_table, next_id) = next?;
        cur_is_table = next_is_table;
        cur_id = next_id;
    }
    Some(cur_id)
}

fn resolve_single_linked_axis(
    axis: &mut AxisDef,
    owner_uid: Option<&str>,
    owner_is_table: bool,
    fallback_len: usize,
    ctx: &LinkedAxisResolutionContext<'_>,
) -> bool {
    match axis.source {
        AxisSource::LinkedTable => {
            let Some(link_id) = axis.link_obj_id.clone().filter(|s| !s.is_empty()) else {
                let changed = axis.provenance != AxisProvenance::Missing || axis.address != 0;
                axis.source = AxisSource::External;
                axis.address = 0;
                axis.values.clear();
                axis.labels.clear();
                axis.raw_values.clear();
                axis.conversion_error = None;
                axis.labels_from_rom = false;
                axis.provenance = AxisProvenance::Missing;
                axis.provenance_unverified = false;
                axis.state_reason = Some("linked axis missing linkobjid".to_string());
                return changed;
            };
            if let Some(cyc) = detect_linked_cycle(
                owner_uid,
                owner_is_table,
                &link_id,
                true,
                ctx.table_edges,
                ctx.func_edges,
            ) {
                axis.source = AxisSource::External;
                axis.address = 0;
                axis.values.clear();
                axis.labels.clear();
                axis.raw_values.clear();
                axis.conversion_error = None;
                axis.labels_from_rom = false;
                axis.provenance = AxisProvenance::Unsupported;
                axis.provenance_unverified = false;
                axis.state_reason = Some(format!(
                    "circular linked table reference detected at '{cyc}'"
                ));
                return true;
            }
            if let Some((addr, t_rows, t_cols, dt, end, maj, min, sc, t_vals, t_lbls, t_lfr, t_ro)) =
                ctx.table_lookup.get(&link_id)
            {
                let target_len = (*t_rows).max(*t_cols).min(MAX_AXIS_POINTS);
                let next_len = if axis.length > 1 {
                    axis.length.min(MAX_AXIS_POINTS)
                } else if target_len > 0 {
                    target_len
                } else {
                    fallback_len.clamp(1, MAX_AXIS_POINTS)
                };
                let next_ro = axis.read_only || *t_ro;
                let has_static_vals = !*t_lfr && (!t_vals.is_empty() || !t_lbls.is_empty());
                let next_prov = if *addr > 0 {
                    AxisProvenance::RomBacked
                } else if has_static_vals {
                    AxisProvenance::Fixed
                } else {
                    AxisProvenance::Virtual
                };
                let next_unverified = next_prov == AxisProvenance::RomBacked && axis.provenance_unverified;
                let changed = axis.address != *addr
                    || axis.length != next_len
                    || axis.provenance != next_prov
                    || axis.provenance_unverified != next_unverified
                    || axis.read_only != next_ro;
                axis.address = *addr;
                axis.length = next_len;
                axis.dtype = *dt;
                axis.endian = *end;
                axis.major_stride_bits = *maj;
                axis.minor_stride_bits = *min;
                axis.scaling = sc.clone();
                axis.read_only = next_ro;
                axis.raw_values.clear();
                axis.conversion_error = None;
                axis.labels_from_rom = false;
                axis.provenance = next_prov;
                axis.provenance_unverified = next_unverified;
                if *addr > 0 {
                    axis.state_reason = None;
                } else if has_static_vals {
                    if axis.values.is_empty() {
                        axis.values = t_vals.clone();
                    }
                    if axis.labels.is_empty() {
                        axis.labels = t_lbls.clone();
                    }
                    axis.state_reason = None;
                } else {
                    axis.values.clear();
                    axis.labels.clear();
                    axis.state_reason = Some(format!(
                        "linked table '{link_id}' has no ROM address"
                    ));
                }
                changed
            } else {
                // Unresolvable link: do not hydrate bogus offset 0 bytes.
                axis.source = AxisSource::External;
                axis.address = 0;
                axis.values.clear();
                axis.labels.clear();
                axis.raw_values.clear();
                axis.conversion_error = None;
                axis.labels_from_rom = false;
                axis.provenance = AxisProvenance::Missing;
                axis.provenance_unverified = false;
                axis.state_reason = Some(format!("unresolved linked table '{link_id}'"));
                true
            }
        }
        AxisSource::LinkedFunction => {
            let Some(link_id) = axis.link_obj_id.clone().filter(|s| !s.is_empty()) else {
                let changed = axis.provenance != AxisProvenance::Missing || axis.address != 0;
                axis.source = AxisSource::External;
                axis.address = 0;
                axis.values.clear();
                axis.labels.clear();
                axis.raw_values.clear();
                axis.conversion_error = None;
                axis.labels_from_rom = false;
                axis.provenance = AxisProvenance::Missing;
                axis.provenance_unverified = false;
                axis.state_reason = Some("linked axis missing linkobjid".to_string());
                return changed;
            };
            if let Some(cyc) = detect_linked_cycle(
                owner_uid,
                owner_is_table,
                &link_id,
                false,
                ctx.table_edges,
                ctx.func_edges,
            ) {
                axis.source = AxisSource::External;
                axis.address = 0;
                axis.values.clear();
                axis.labels.clear();
                axis.raw_values.clear();
                axis.conversion_error = None;
                axis.labels_from_rom = false;
                axis.provenance = AxisProvenance::Unsupported;
                axis.provenance_unverified = false;
                axis.state_reason = Some(format!(
                    "circular linked function reference detected at '{cyc}'"
                ));
                return true;
            }
            if let Some(f_ax) = ctx.func_lookup.get(&link_id) {
                if axis.labels_from_rom {
                    axis.labels.clear();
                    axis.values.clear();
                }
                let target_prov = f_ax.effective_provenance();
                let next_len = if axis.length > 1 {
                    axis.length
                } else {
                    f_ax.length.max(fallback_len).max(1)
                }
                .min(MAX_AXIS_POINTS);
                let next_ro = axis.read_only || f_ax.read_only;

                let (next_addr, next_prov, next_reason) = match target_prov {
                    AxisProvenance::RomBacked if f_ax.address > 0 => (
                        f_ax.address,
                        AxisProvenance::RomBacked,
                        f_ax.state_reason.clone(),
                    ),
                    AxisProvenance::Fixed => {
                        if !f_ax.labels_from_rom && !f_ax.labels.is_empty() && axis.labels.is_empty() {
                            axis.labels = f_ax.labels.clone();
                        }
                        if !f_ax.labels_from_rom && !f_ax.values.is_empty() && axis.values.is_empty() {
                            axis.values = f_ax.values.clone();
                        }
                        (0, AxisProvenance::Fixed, f_ax.state_reason.clone())
                    }
                    AxisProvenance::Inferred => {
                        if !f_ax.labels_from_rom && !f_ax.labels.is_empty() && axis.labels.is_empty() {
                            axis.labels = f_ax.labels.clone();
                        }
                        if !f_ax.labels_from_rom && !f_ax.values.is_empty() && axis.values.is_empty() {
                            axis.values = f_ax.values.clone();
                        }
                        (
                            f_ax.address,
                            AxisProvenance::Inferred,
                            f_ax.state_reason.clone().or_else(|| {
                                Some(
                                    "Heuristically inferred linked function axis; verify against ECU definition"
                                        .to_string(),
                                )
                            }),
                        )
                    }
                    AxisProvenance::Unsupported => {
                        axis.labels.clear();
                        axis.values.clear();
                        (
                            0,
                            AxisProvenance::Unsupported,
                            f_ax.state_reason.clone().or_else(|| {
                                Some(format!(
                                    "linked function '{link_id}' has unsupported axis representation"
                                ))
                            }),
                        )
                    }
                    AxisProvenance::Virtual => {
                        axis.values.clear();
                        if !f_ax.labels_from_rom && !f_ax.labels.is_empty() && axis.labels.is_empty() {
                            axis.labels = f_ax.labels.clone();
                        }
                        (
                            0,
                            AxisProvenance::Virtual,
                            f_ax.state_reason.clone().or_else(|| {
                                Some(format!("linked function '{link_id}' is a virtual index axis"))
                            }),
                        )
                    }
                    AxisProvenance::Missing | AxisProvenance::RomBacked => {
                        axis.labels.clear();
                        axis.values.clear();
                        (
                            0,
                            AxisProvenance::Missing,
                            f_ax.state_reason.clone().or_else(|| {
                                Some(format!(
                                    "linked function '{link_id}' has no valid ROM address or fixed breakpoints"
                                ))
                            }),
                        )
                    }
                };
                if f_ax.labels_from_rom && !matches!(target_prov, AxisProvenance::RomBacked | AxisProvenance::Inferred) {
                    axis.labels.clear();
                    axis.values.clear();
                }

                let next_unverified = next_prov == AxisProvenance::RomBacked
                    && (axis.provenance_unverified || f_ax.provenance_unverified);
                let changed = axis.address != next_addr
                    || axis.length != next_len
                    || axis.provenance != next_prov
                    || axis.provenance_unverified != next_unverified
                    || axis.read_only != next_ro
                    || axis.state_reason != next_reason;

                axis.address = next_addr;
                axis.length = next_len;
                axis.dtype = f_ax.dtype;
                axis.endian = f_ax.endian;
                axis.major_stride_bits = f_ax.major_stride_bits;
                axis.minor_stride_bits = f_ax.minor_stride_bits;
                axis.scaling = f_ax.scaling.clone();
                axis.read_only = next_ro;
                if axis.math_vars.is_empty() && !f_ax.math_vars.is_empty() {
                    axis.math_vars = f_ax.math_vars.clone();
                }
                axis.raw_values.clear();
                axis.conversion_error = f_ax.conversion_error.clone();
                axis.labels_from_rom = false;
                axis.provenance = next_prov;
                axis.provenance_unverified = next_unverified;
                axis.state_reason = next_reason;
                changed
            } else {
                axis.source = AxisSource::External;
                axis.address = 0;
                axis.values.clear();
                axis.labels.clear();
                axis.raw_values.clear();
                axis.conversion_error = None;
                axis.labels_from_rom = false;
                axis.provenance = AxisProvenance::Missing;
                axis.provenance_unverified = false;
                axis.state_reason = Some(format!("unresolved linked function '{link_id}'"));
                true
            }
        }
        _ => false,
    }
}

pub(super) fn resolve_linked_axes(definitions: &mut Definitions) {
    let table_edges: TableLinkEdgeMap = definitions
        .maps
        .iter()
        .filter_map(|m| {
            let uid = m.unique_id.as_ref().filter(|s| !s.is_empty())?;
            let ax_edge = m.x_axis.as_ref().and_then(|ax| match ax.source {
                AxisSource::LinkedTable => ax.link_obj_id.clone().map(|id| (true, id)),
                AxisSource::LinkedFunction => ax.link_obj_id.clone().map(|id| (false, id)),
                _ => None,
            });
            Some((uid.clone(), (m.address, ax_edge)))
        })
        .collect();
    let func_edges: FuncLinkEdgeMap = definitions
        .functions
        .iter()
        .filter(|f| !f.unique_id.is_empty())
        .map(|f| {
            let chosen = choose_function_link_axis(f);
            let edge = match chosen.source {
                AxisSource::LinkedTable => chosen.link_obj_id.map(|id| (true, id)),
                AxisSource::LinkedFunction => chosen.link_obj_id.map(|id| (false, id)),
                _ => None,
            };
            (f.unique_id.clone(), edge)
        })
        .collect();

    for _pass in 0..MAX_LINK_DEPTH {
        let mut table_lookup: HashMap<String, TableLinkMeta> = HashMap::new();
        for m in &definitions.maps {
            if let Some(ref uid) = m.unique_id {
                table_lookup.insert(
                    uid.clone(),
                    (
                        m.address,
                        m.rows,
                        m.cols,
                        m.dtype,
                        m.endian,
                        m.major_stride_bits,
                        m.minor_stride_bits,
                        m.scaling.clone(),
                        m.x_axis.as_ref().map(|a| a.values.clone()).unwrap_or_default(),
                        m.x_axis.as_ref().map(|a| a.labels.clone()).unwrap_or_default(),
                        m.x_axis.as_ref().is_some_and(|a| a.labels_from_rom),
                        m.read_only,
                    ),
                );
            }
        }

        let mut func_lookup: HashMap<String, AxisDef> = HashMap::new();
        for f in &definitions.functions {
            func_lookup.insert(f.unique_id.clone(), choose_function_link_axis(f));
        }

        let mut any_changed = false;
        let func_ctx = LinkedAxisResolutionContext {
            table_lookup: &table_lookup,
            func_lookup: &func_lookup,
            table_edges: &table_edges,
            func_edges: &func_edges,
        };
        for f in &mut definitions.functions {
            let f_uid = (!f.unique_id.is_empty()).then(|| f.unique_id.clone());
            if matches!(f.x_axis.source, AxisSource::LinkedTable | AxisSource::LinkedFunction) {
                let fb = f.x_axis.length.max(1);
                if resolve_single_linked_axis(
                    &mut f.x_axis,
                    f_uid.as_deref(),
                    false,
                    fb,
                    &func_ctx,
                ) {
                    any_changed = true;
                }
            }
            if matches!(f.y_axis.source, AxisSource::LinkedTable | AxisSource::LinkedFunction) {
                let fb = f.y_axis.length.max(1);
                if resolve_single_linked_axis(
                    &mut f.y_axis,
                    f_uid.as_deref(),
                    false,
                    fb,
                    &func_ctx,
                ) {
                    any_changed = true;
                }
            }
        }

        let refreshed_func_lookup: HashMap<String, AxisDef> = definitions
            .functions
            .iter()
            .map(|f| (f.unique_id.clone(), choose_function_link_axis(f)))
            .collect();
        let map_ctx = LinkedAxisResolutionContext {
            table_lookup: &table_lookup,
            func_lookup: &refreshed_func_lookup,
            table_edges: &table_edges,
            func_edges: &func_edges,
        };

        for m in &mut definitions.maps {
            let m_uid = m.unique_id.clone();
            let cols = m.cols;
            let rows = m.rows;
            if let Some(ref mut axis) = m.x_axis {
                if resolve_single_linked_axis(axis, m_uid.as_deref(), true, cols, &map_ctx) {
                    any_changed = true;
                }
            }
            if let Some(ref mut axis) = m.y_axis {
                if resolve_single_linked_axis(axis, m_uid.as_deref(), true, rows, &map_ctx) {
                    any_changed = true;
                }
            }
        }
        if !any_changed {
            break;
        }
    }
}

/// Flattens parsed XDF tables, constants, and flags into workspace-uniform `MapDef` items.
pub fn definitions_to_workspace_maps(defs: &Definitions) -> Vec<MapDef> {
    let mut out = Vec::with_capacity(defs.maps.len() + defs.constants.len() + defs.flags.len());
    for m in &defs.maps {
        let mut copy = m.clone();
        copy.kind = MapKind::Table;
        if copy.origin.is_none() {
            copy.origin = Some("definition".to_string());
        }
        out.push(copy);
    }
    for c in &defs.constants {
        out.push(MapDef {
            id: c.id.clone(),
            name: c.name.clone(),
            category: c.category.clone(),
            address: c.address,
            rows: 1,
            cols: 1,
            dtype: c.dtype,
            endian: c.endian,
            scaling: c.scaling.clone(),
            description: c.description.clone(),
            unique_id: c.unique_id.clone(),
            kind: MapKind::Constant,
            output_type: c.output_type.max(1),
            min_val: c.min_val,
            max_val: c.max_val,
            use_low_range: c.use_low_range,
            use_high_range: c.use_high_range,
            da_link_id: c.da_link_id.clone(),
            origin: c.origin.clone().or_else(|| Some("definition".to_string())),
            base_flags: c.base_flags,
            read_only: c.read_only,
            vis_level: c.vis_level,
            fine_step: c.fine_step,
            coarse_step: c.coarse_step,
            data_type: c.data_type,
            unit_type: c.unit_type,
            lookup_ref_id: c.lookup_ref_id.clone(),
            inline_lookup: c.inline_lookup.clone(),
            disable_arbitrary_input: c.disable_arbitrary_input,
            math_vars: c.math_vars.clone(),
            ..Default::default()
        });
    }
    for f in &defs.flags {
        out.push(MapDef {
            id: f.id.clone(),
            name: f.name.clone(),
            category: f.category.clone(),
            address: f.address,
            rows: 1,
            cols: 1,
            dtype: f.dtype,
            endian: f.endian,
            scaling: Scaling::raw(f.dtype),
            unique_id: f.unique_id.clone(),
            kind: MapKind::Flag,
            bit_mask: Some(f.mask),
            origin: f.origin.clone().or_else(|| Some("definition".to_string())),
            base_flags: f.base_flags,
            read_only: f.read_only,
            vis_level: f.vis_level,
            ..Default::default()
        });
    }
    out
}

/// Converts workspace `MapDef` items back into structured `Definitions` (`tables`, `constants`, `flags`).
pub fn maps_to_definitions(maps: Vec<MapDef>) -> Definitions {
    let mut defs = Definitions::default();
    for m in maps {
        match m.kind {
            MapKind::Constant => defs.constants.push(ConstantDef {
                id: m.id,
                name: m.name,
                category: m.category,
                address: m.address,
                dtype: m.dtype,
                endian: m.endian,
                scaling: m.scaling,
                unique_id: m.unique_id,
                description: m.description,
                base_flags: m.base_flags,
                read_only: m.read_only,
                vis_level: m.vis_level,
                fine_step: m.fine_step,
                coarse_step: m.coarse_step,
                data_type: m.data_type,
                unit_type: m.unit_type,
                da_link_id: m.da_link_id,
                lookup_ref_id: m.lookup_ref_id,
                inline_lookup: m.inline_lookup,
                disable_arbitrary_input: m.disable_arbitrary_input,
                output_type: m.output_type,
                min_val: m.min_val,
                max_val: m.max_val,
                use_low_range: m.use_low_range,
                use_high_range: m.use_high_range,
                math_vars: m.math_vars,
                origin: m.origin,
            }),
            MapKind::Flag => defs.flags.push(FlagDef {
                id: m.id,
                name: m.name,
                category: m.category,
                address: m.address,
                dtype: m.dtype,
                mask: m.bit_mask.unwrap_or(1),
                endian: m.endian,
                unique_id: m.unique_id,
                base_flags: m.base_flags,
                read_only: m.read_only,
                vis_level: m.vis_level,
                origin: m.origin,
            }),
            MapKind::Table | MapKind::Function => defs.maps.push(m),
        }
    }
    defs
}
