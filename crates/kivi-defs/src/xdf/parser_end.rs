use super::finalize::{finalize_axis, finalize_table, resolve_joined_category};
use super::types::{
    apply_base_offset, parse_type_flags, AxisState, ChecksumRegionState, ChecksumState,
    ConstantState, FlagState, FunctionState, LookupTableState, MergeState, PatchState,
    SyncGroupState, TableState, TextTarget, XdfError,
};
use crate::model::{
    ConstantDef, Definitions, FlagDef, FunctionDef, PatchDef, Scaling, SyncGroupDef,
    ValueLookupTableDef, XdfChecksumDef, XdfMergeDef,
};
use kivi_core::xdf_primitives::apply_base_offset_checked;

pub(super) struct EndTagContext<'a> {
    pub(super) definitions: &'a mut Definitions,
    pub(super) base_offset: i64,
    pub(super) base_subtract: i64,
    pub(super) current_table: &'a mut Option<TableState>,
    pub(super) current_function: &'a mut Option<FunctionState>,
    pub(super) current_axis: &'a mut Option<AxisState>,
    pub(super) current_constant: &'a mut Option<ConstantState>,
    pub(super) current_flag: &'a mut Option<FlagState>,
    pub(super) current_patch: &'a mut Option<PatchState>,
    pub(super) current_checksum: &'a mut Option<ChecksumState>,
    pub(super) current_lookup: &'a mut Option<LookupTableState>,
    pub(super) current_sync_group: &'a mut Option<SyncGroupState>,
    pub(super) current_merge: &'a mut Option<MergeState>,
    pub(super) in_xdf_header: &'a mut bool,
    pub(super) current_label: &'a mut Option<(usize, String)>,
    pub(super) in_table_math: &'a mut bool,
    pub(super) text_target: &'a mut Option<TextTarget>,
}

pub(super) fn handle_end_tag(tag_bytes: &[u8], ctx: EndTagContext<'_>) -> Result<(), XdfError> {
    let EndTagContext {
        definitions,
        base_offset,
        base_subtract,
        current_table,
        current_function,
        current_axis,
        current_constant,
        current_flag,
        current_patch,
        current_checksum,
        current_lookup,
        current_sync_group,
        current_merge,
        in_xdf_header,
        current_label,
        in_table_math,
        text_target,
    } = ctx;
                    match tag_bytes {
                    b"XDFHEADER" => {
                        definitions.header.title = definitions.header.title.trim().to_string();
                        definitions.header.author = definitions.header.author.trim().to_string();
                        definitions.header.description =
                            definitions.header.description.trim().to_string();
                        *in_xdf_header = false;
                    }
                    b"FILEVERSION"
                    | b"DEFGUID"
                    | b"DEFTITLE"
                    | b"AUTHOR"
                    | b"OPENPASSWORD"
                    | b"MODIFYPASSWORD"
                    | b"BASEOFFSET"
                    | b"TITLE"
                    | b"CATEGORY"
                    | b"DESCRIPTION"
                    | b"UNITS"
                    | b"DECIMALPL"
                    | b"INDEXCOUNT"
                    | b"OUTPUTTYPE"
                    | b"MIN"
                    | b"RANGELOW"
                    | b"MAX"
                    | b"RANGEHIGH"
                    | b"MASK"
                    | b"BASEFLAGS"
                    | b"VISLEVEL"
                    | b"FINESTEP"
                    | b"COARSESTEP"
                    | b"DATATYPE"
                    | b"UNITTYPE"
                    | b"DATASIZEINBITS"
                    | b"PLUGINMODULEID"
                    | b"FILENAME"
                    | b"DATASTART"
                    | b"STARTADDRESS"
                    | b"DATAEND"
                    | b"ENDADDRESS"
                    | b"STOREADDRESS"
                    | b"DATASIZE"
                    | b"DATASIZEBITS"
                    | b"SUMSIZE"
                    | b"STORESIZEBITS"
                    | b"FLAGS"
                    | b"MMEDTYPEFLAGS"
                    | b"CALCULATIONMETHOD" => {
                        *text_target = None;
                    }
                    b"MERGE" => {
                        if let Some(mg) = current_merge.take() {
                            definitions.merges.push(XdfMergeDef {
                                file: mg.file,
                                guid: mg.guid,
                                maps: mg.maps,
                            });
                        }
                    }
                    b"SYNCGROUP" => {
                        if let Some(sg) = current_sync_group.take() {
                            definitions.sync_groups.push(SyncGroupDef {
                                name: sg.name,
                                description: sg.description,
                                flags: sg.flags,
                                member_ids: sg.member_ids,
                            });
                        }
                    }
                    b"XDFLOOKUPTABLE" => {
                        if let Some(lt) = current_lookup.take() {
                            let id = if lt.id.is_empty() {
                                format!("lookup_{}", definitions.lookup_tables.len() + 1)
                            } else {
                                lt.id
                            };
                            let table_def = ValueLookupTableDef {
                                id,
                                title: lt.title.trim().to_string(),
                                flags: lt.flags,
                                entries: lt.entries,
                            };
                            if let Some(ref mut constant) = current_constant {
                                constant.disable_arbitrary_input |= (table_def.flags & 0x04) != 0;
                                constant.inline_lookup = Some(table_def);
                            } else if let Some(ref mut table) = current_table {
                                table.disable_arbitrary_input |= (table_def.flags & 0x04) != 0;
                                table.inline_lookup = Some(table_def);
                            } else {
                                definitions.lookup_tables.push(table_def);
                            }
                        }
                    }
                    b"LABEL" => {
                        if let (Some(lbl), Some(ref mut axis)) =
                            (current_label.take(), &mut *current_axis)
                        {
                            axis.labels.push(lbl);
                        }
                    }
                    b"MATH" => {
                        *in_table_math = false;
                    }
                    b"XDFAXIS" => {
                        if let Some(axis) = current_axis.take() {
                            if let Some(ref mut table) = current_table {
                                table.axes.insert(axis.id.clone(), axis);
                            } else if let Some(ref mut func) = current_function {
                                func.axes.insert(axis.id.clone(), axis);
                            } else if let Some(ref mut constant) = current_constant {
                                if axis.id.is_empty() || axis.id == "z" {
                                    if axis.has_embedded_data {
                                        if axis.address_explicit || constant.address == 0 {
                                            constant.address = axis.address;
                                        }
                                        constant.bits = axis.bits;
                                        constant.flags = axis.flags;
                                    } else if constant.bits == 8 && axis.bits != 8 {
                                        constant.bits = axis.bits;
                                    }
                                    if !axis.equation.is_empty()
                                        && (axis.equation != "X" || constant.equation == "X")
                                    {
                                        constant.equation = axis.equation;
                                    }
                                    if !axis.unit.is_empty() && constant.unit.is_empty() {
                                        constant.unit = axis.unit;
                                    }
                                    if axis.decimals != 2 && constant.decimals == 2 {
                                        constant.decimals = axis.decimals;
                                    }
                                    if axis.output_type != 1 && constant.output_type == 1 {
                                        constant.output_type = axis.output_type;
                                    }
                                    if axis.min_val.is_some() && constant.min_val.is_none() {
                                        constant.min_val = axis.min_val;
                                    }
                                    if axis.max_val.is_some() && constant.max_val.is_none() {
                                        constant.max_val = axis.max_val;
                                    }
                                    if axis.fine_step.is_some() && constant.fine_step.is_none() {
                                        constant.fine_step = axis.fine_step;
                                    }
                                    if axis.coarse_step.is_some() && constant.coarse_step.is_none() {
                                        constant.coarse_step = axis.coarse_step;
                                    }
                                    if axis.data_type.is_some() && constant.data_type.is_none() {
                                        constant.data_type = axis.data_type;
                                    }
                                    if axis.unit_type.is_some() && constant.unit_type.is_none() {
                                        constant.unit_type = axis.unit_type;
                                    }
                                    for mv in axis.math_vars {
                                        if !constant.math_vars.iter().any(|existing| existing.id == mv.id) {
                                            constant.math_vars.push(mv);
                                        }
                                    }
                                    if !axis.da_link_id.is_empty() && constant.da_link_id.is_empty() {
                                        constant.da_link_id = axis.da_link_id;
                                    }
                                    if axis.base_flags != 0 {
                                        constant.base_flags |= axis.base_flags;
                                    }
                                    if axis.vis_level != 0 && constant.vis_level == 0 {
                                        constant.vis_level = axis.vis_level;
                                    }
                                }
                            }
                        }
                    }
                    b"XDFFUNCTION" => {
                        if let Some(func) = current_function.take() {
                            let category = resolve_joined_category(&func.cat_mems, &func.category);
                            let x_axis = func
                                .axes
                                .get("x")
                                .map(|x| finalize_axis(x, x.cols.max(x.rows).max(1), base_offset, base_subtract))
                                .unwrap_or_default();
                            let y_axis = func
                                .axes
                                .get("y")
                                .map(|y| finalize_axis(y, y.rows.max(y.cols).max(1), base_offset, base_subtract))
                                .unwrap_or_default();
                            let id = if func.unique_id.is_empty() {
                                format!("func_{}", definitions.functions.len() + 1)
                            } else {
                                func.unique_id.clone()
                            };
                            let name = if func.title.trim().is_empty() {
                                format!("Function_{id}")
                            } else {
                                func.title.trim().to_string()
                            };
                            definitions.functions.push(FunctionDef {
                                id: id.clone(),
                                unique_id: id,
                                name,
                                category,
                                x_axis,
                                y_axis,
                                description: func.description.trim().to_string(),
                                base_flags: func.base_flags,
                                read_only: (func.base_flags & 0x02) != 0,
                                vis_level: func.vis_level,
                            });
                        }
                    }
                    b"XDFTABLE" => {
                        if let Some(table) = current_table.take() {
                            if let Some(mut map_def) =
                                finalize_table(table, base_offset, base_subtract)
                            {
                                let base_id = map_def.id.clone();
                                if definitions.maps.iter().any(|m| m.id == map_def.id) {
                                    if let Some(uid) =
                                        map_def.unique_id.as_deref().filter(|s| !s.is_empty())
                                    {
                                        map_def.id = format!("{base_id}_{uid}");
                                    }
                                    let mut seq = definitions.maps.len() + 1;
                                    while definitions.maps.iter().any(|m| m.id == map_def.id) {
                                        map_def.id = format!("{base_id}_{seq}");
                                        seq += 1;
                                    }
                                }
                                definitions.maps.push(map_def);
                            }
                        }
                    }
                    b"XDFCONSTANT" => {
                        if current_axis.is_some() {
                            return Err(XdfError::Validation(
                                "unclosed <XDFAXIS> element before </XDFCONSTANT>".to_string(),
                            ));
                        }
                        if let Some(constant) = current_constant.take() {
                            let (dtype, endian, _) =
                                parse_type_flags(constant.flags, constant.bits);
                            let name = if constant.title.trim().is_empty() {
                                format!("Constant_0x{:X}", constant.address)
                            } else {
                                constant.title.trim().to_string()
                            };
                            let category =
                                resolve_joined_category(&constant.cat_mems, &constant.category);
                            let constant_address =
                                apply_base_offset(constant.address, base_offset, base_subtract);
                            let base_id = format!("const_{:x}", constant_address);
                            let mut id = base_id.clone();
                            if definitions.constants.iter().any(|c| c.id == id) {
                                if !constant.unique_id.is_empty() {
                                    id = format!("{}_{}", base_id, constant.unique_id);
                                }
                                let mut seq = definitions.constants.len() + 1;
                                while definitions.constants.iter().any(|c| c.id == id) {
                                    id = format!("{}_{}", base_id, seq);
                                    seq += 1;
                                }
                            }
                            definitions.constants.push(ConstantDef {
                                id,
                                name,
                                category,
                                address: constant_address,
                                dtype,
                                endian,
                                scaling: Scaling {
                                    equation: constant.equation,
                                    unit: constant.unit,
                                    decimals: constant.decimals,
                                },
                                unique_id: (!constant.unique_id.is_empty())
                                    .then_some(constant.unique_id),
                                description: constant.description.trim().to_string(),
                                base_flags: constant.base_flags,
                                read_only: (constant.base_flags & 0x02) != 0,
                                vis_level: constant.vis_level,
                                fine_step: constant.fine_step,
                                coarse_step: constant.coarse_step,
                                data_type: constant.data_type,
                                unit_type: constant.unit_type,
                                da_link_id: (!constant.da_link_id.is_empty())
                                    .then_some(constant.da_link_id),
                                lookup_ref_id: (!constant.lookup_ref_id.is_empty())
                                    .then_some(constant.lookup_ref_id),
                                inline_lookup: constant.inline_lookup,
                                disable_arbitrary_input: constant.disable_arbitrary_input,
                                output_type: constant.output_type.max(1),
                                min_val: constant.min_val,
                                max_val: constant.max_val,
                                use_low_range: (constant.item_flags & 0x10) != 0,
                                use_high_range: (constant.item_flags & 0x20) != 0,
                                math_vars: constant.math_vars,
                                origin: None,
                            });
                        }
                    }
                    b"XDFFLAG" => {
                        if let Some(flag) = current_flag.take() {
                            let (dtype, endian, _) = parse_type_flags(flag.flags, flag.bits);
                            let name = if flag.title.trim().is_empty() {
                                format!("Flag_0x{:X}", flag.address)
                            } else {
                                flag.title.trim().to_string()
                            };
                            let category = resolve_joined_category(&flag.cat_mems, &flag.category);
                            let flag_address =
                                apply_base_offset(flag.address, base_offset, base_subtract);
                            let base_id = format!("flag_{:x}_{:x}", flag_address, flag.mask);
                            let mut id = base_id.clone();
                            if definitions.flags.iter().any(|f| f.id == id) {
                                if !flag.unique_id.is_empty() {
                                    id = format!("{}_{}", base_id, flag.unique_id);
                                }
                                let mut seq = definitions.flags.len() + 1;
                                while definitions.flags.iter().any(|f| f.id == id) {
                                    id = format!("{}_{}", base_id, seq);
                                    seq += 1;
                                }
                            }
                            definitions.flags.push(FlagDef {
                                id,
                                name,
                                category,
                                address: flag_address,
                                dtype,
                                mask: flag.mask,
                                endian,
                                unique_id: (!flag.unique_id.is_empty()).then_some(flag.unique_id),
                                base_flags: flag.base_flags,
                                read_only: (flag.base_flags & 0x02) != 0,
                                vis_level: flag.vis_level,
                                origin: None,
                            });
                        }
                    }
                    b"REGION" => {
                        if let Some(ref mut cs) = current_checksum {
                            if let Some(reg) = cs.active_region.take() {
                                cs.regions.push(reg);
                            }
                        }
                    }
                    b"XDFPATCH" => {
                        if let Some(patch) = current_patch.take() {
                            let idx = definitions.patches.len() + 1;
                            let id = if patch.id.trim().is_empty() {
                                format!("patch_{idx}")
                            } else {
                                patch.id.trim().to_string()
                            };
                            let name = if patch.title.trim().is_empty() {
                                format!("Patch_{id}")
                            } else {
                                patch.title.trim().to_string()
                            };
                            let category = resolve_joined_category(&patch.cat_mems, &patch.category);
                            let entries = patch
                                .entries
                                .into_iter()
                                .map(|mut entry| {
                                    entry.address =
                                        apply_base_offset(entry.address, base_offset, base_subtract);
                                    entry
                                })
                                .collect();
                            definitions.patches.push(PatchDef {
                                id,
                                name,
                                category,
                                description: patch.description.trim().to_string(),
                                entries,
                                flags: patch.flags,
                                base_flags: patch.base_flags,
                                read_only: (patch.base_flags & 0x02) != 0,
                                vis_level: patch.vis_level,
                                is_default_signature: (patch.flags & 0x01) != 0,
                            });
                        }
                    }
                    b"XDFCHECKSUM" => {
                        if let Some(mut cs) = current_checksum.take() {
                            if let Some(dangling) = cs.active_region.take() {
                                cs.regions.push(dangling);
                            }
                            let idx = definitions.checksums.len() + 1;
                            let base_id = if cs.id.trim().is_empty() {
                                format!("checksum_{idx}")
                            } else {
                                cs.id.trim().to_string()
                            };
                            let base_name = if cs.title.trim().is_empty() {
                                format!("Checksum_{base_id}")
                            } else {
                                cs.title.trim().to_string()
                            };
                            let plugin_module_id = (!cs.plugin_module_id.is_empty())
                                .then_some(cs.plugin_module_id);
                            let filename = (!cs.filename.is_empty()).then_some(cs.filename);
                            let regions = if cs.regions.is_empty() {
                                vec![ChecksumRegionState::default()]
                            } else {
                                cs.regions
                            };
                            let multi = regions.len() > 1;
                            for (r_idx, reg) in regions.into_iter().enumerate() {
                                if let Some(err) = reg.invalid_width {
                                    return Err(XdfError::Validation(err));
                                }
                                let start_address = apply_base_offset_checked(
                                    reg.start_address,
                                    base_offset,
                                    base_subtract != 0,
                                )
                                .map_err(XdfError::Validation)?;
                                let end_address = apply_base_offset_checked(
                                    reg.end_address,
                                    base_offset,
                                    base_subtract != 0,
                                )
                                .map_err(XdfError::Validation)?;
                                let store_address = apply_base_offset_checked(
                                    reg.store_address,
                                    base_offset,
                                    base_subtract != 0,
                                )
                                .map_err(XdfError::Validation)?;
                                definitions.checksums.push(XdfChecksumDef {
                                    id: if multi {
                                        format!("{base_id}#{}", r_idx + 1)
                                    } else {
                                        base_id.clone()
                                    },
                                    name: if multi {
                                        format!("{base_name} (Region {})", r_idx + 1)
                                    } else {
                                        base_name.clone()
                                    },
                                    start_address,
                                    end_address,
                                    store_address,
                                    data_bits: if reg.data_bits == 0 { 8 } else { reg.data_bits },
                                    sum_bits: if reg.sum_bits == 0 { 16 } else { reg.sum_bits },
                                    little_endian: reg.little_endian,
                                    calculation_method: reg.calculation_method,
                                    plugin_module_id: plugin_module_id.clone(),
                                    filename: filename.clone(),
                                });
                            }
                        }
                    }
                    _ => {}
                }

    Ok(())
}
