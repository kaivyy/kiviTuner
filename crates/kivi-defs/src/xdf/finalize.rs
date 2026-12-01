use super::types::{
    apply_base_offset, build_literal_axis_labels, extract_axis_breakpoints, parse_type_flags,
    AxisState, TableState, MAX_AXIS_POINTS, MAX_LINK_DEPTH, MAX_TABLE_CELLS,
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
    let rom_backed_direct = !linked_fn
        && !linked_tbl
        && ((axis.has_embedded_data && shifted_address > 0)
            || (axis.embed_type == Some(1) && axis.address_explicit && !has_labels));

    let (source, provenance, address, state_reason) = if linked_fn {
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
        raw_values: Vec::new(),
        state_reason,
        conversion_error: None,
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
);

pub(super) fn resolve_linked_axes(definitions: &mut Definitions) {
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
                ),
            );
        }
    }

    let mut func_lookup: HashMap<String, AxisDef> = HashMap::new();
    for f in &definitions.functions {
        let chosen = if f.y_axis.address > 0 || !f.y_axis.labels.is_empty() || !f.y_axis.values.is_empty() {
            f.y_axis.clone()
        } else {
            f.x_axis.clone()
        };
        func_lookup.insert(f.unique_id.clone(), chosen);
    }

    for _pass in 0..MAX_LINK_DEPTH {
        let mut any_changed = false;
        for m in &mut definitions.maps {
            for (axis_slot, fallback_len) in [(&mut m.x_axis, m.cols), (&mut m.y_axis, m.rows)] {
                let Some(axis) = axis_slot.as_mut() else {
                    continue;
                };
                match axis.source {
                    AxisSource::LinkedTable => {
                        let Some(ref link_id) = axis.link_obj_id else {
                            axis.source = AxisSource::External;
                            axis.address = 0;
                            axis.provenance = AxisProvenance::Missing;
                            axis.state_reason = Some("linked axis missing linkobjid".to_string());
                            continue;
                        };
                        if let Some((addr, t_rows, t_cols, dt, end, maj, min, sc, t_vals, t_lbls)) =
                            table_lookup.get(link_id)
                        {
                            let target_len = (*t_rows).max(*t_cols).min(MAX_AXIS_POINTS);
                            let next_len = if axis.length > 1 {
                                axis.length.min(MAX_AXIS_POINTS)
                            } else if target_len > 0 {
                                target_len
                            } else {
                                fallback_len.clamp(1, MAX_AXIS_POINTS)
                            };
                            if axis.address != *addr || axis.length != next_len {
                                any_changed = true;
                            }
                            axis.address = *addr;
                            axis.length = next_len;
                            axis.dtype = *dt;
                            axis.endian = *end;
                            axis.major_stride_bits = *maj;
                            axis.minor_stride_bits = *min;
                            axis.scaling = sc.clone();
                            if *addr > 0 {
                                axis.provenance = AxisProvenance::RomBacked;
                                axis.state_reason = None;
                            } else if !t_vals.is_empty() || !t_lbls.is_empty() {
                                if axis.values.is_empty() {
                                    axis.values = t_vals.clone();
                                }
                                if axis.labels.is_empty() {
                                    axis.labels = t_lbls.clone();
                                }
                                axis.provenance = AxisProvenance::Fixed;
                                axis.state_reason = None;
                            } else {
                                axis.provenance = AxisProvenance::Virtual;
                                axis.state_reason = Some(format!(
                                    "linked table '{link_id}' has no ROM address"
                                ));
                            }
                        } else {
                            // Unresolvable link: do not hydrate bogus offset 0 bytes.
                            axis.source = AxisSource::External;
                            axis.address = 0;
                            axis.provenance = AxisProvenance::Missing;
                            axis.state_reason = Some(format!("unresolved linked table '{link_id}'"));
                        }
                    }
                    AxisSource::LinkedFunction => {
                        let Some(ref link_id) = axis.link_obj_id else {
                            axis.source = AxisSource::External;
                            axis.address = 0;
                            axis.provenance = AxisProvenance::Missing;
                            axis.state_reason = Some("linked axis missing linkobjid".to_string());
                            continue;
                        };
                        if let Some(f_ax) = func_lookup.get(link_id) {
                            let next_len = if axis.length > 1 {
                                axis.length
                            } else {
                                f_ax.length.max(fallback_len).max(1)
                            }
                            .min(MAX_AXIS_POINTS);
                            axis.address = f_ax.address;
                            axis.length = next_len;
                            axis.dtype = f_ax.dtype;
                            axis.endian = f_ax.endian;
                            axis.major_stride_bits = f_ax.major_stride_bits;
                            axis.minor_stride_bits = f_ax.minor_stride_bits;
                            axis.scaling = f_ax.scaling.clone();
                            if !f_ax.labels.is_empty() && axis.labels.is_empty() {
                                axis.labels = f_ax.labels.clone();
                            }
                            if !f_ax.values.is_empty() && axis.values.is_empty() {
                                axis.values = f_ax.values.clone();
                            }
                            axis.provenance = if f_ax.address > 0 {
                                AxisProvenance::RomBacked
                            } else if !axis.labels.is_empty() || !axis.values.is_empty() {
                                AxisProvenance::Fixed
                            } else {
                                f_ax.effective_provenance()
                            };
                            axis.state_reason = if axis.provenance == AxisProvenance::RomBacked {
                                None
                            } else {
                                f_ax.state_reason.clone()
                            };
                            any_changed = true;
                        } else {
                            axis.source = AxisSource::External;
                            axis.address = 0;
                            axis.provenance = AxisProvenance::Missing;
                            axis.state_reason =
                                Some(format!("unresolved linked function '{link_id}'"));
                        }
                    }
                    _ => {}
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
            origin: Some("definition".to_string()),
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
            origin: Some("definition".to_string()),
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
            }),
            MapKind::Table | MapKind::Function => defs.maps.push(m),
        }
    }
    defs
}
