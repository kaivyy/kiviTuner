//! Two-pass consensus Auto-Porting engine for migrating definitions (XDF / A2L / DAMOS / KP)
//! from a defined source ROM to an undefined target ROM revision.

use std::collections::HashMap;

use kivi_core::types::DType;
use kivi_defs::model::{axis_element_byte_offset, AxisDef, AxisSource, ConstantDef, Definitions, FlagDef, MapDef};
use kivi_defs::xdf_export::export_xdf_definitions;
use serde::{Deserialize, Serialize};

use crate::pair_verify::{
    specs_from_map_defs, verify_tables_detailed, DetailedContentVerdict,
};
use crate::similar_maps::{
    decode_map_def_flat, search_map_layout_in_window, SimilarMapHit, SimilarMapLayoutSpec,
    SimilarMapOptions,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoPortOptions {
    pub min_pearson_r: f64,
    pub max_nrmse: f64,
    /// Search window radius (`+-bytes`) around predicted addresses; `0` searches the whole ROM.
    pub search_radius: usize,
    pub max_anchors: usize,
    pub title: Option<String>,
}

impl Default for AutoPortOptions {
    fn default() -> Self {
        Self {
            min_pearson_r: 0.90,
            max_nrmse: 0.22,
            search_radius: 0x40_000,
            max_anchors: 48,
            title: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortMethod {
    ExactOffset,
    MigratedHighConfidence,
    ShiftConsensus,
    AxisLinked,
    ContextSignature,
    Unmatched,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoPortEntry {
    pub id: String,
    pub name: String,
    pub category: String,
    pub kind: String,
    pub source_address: usize,
    pub target_address: Option<usize>,
    pub shift_bytes: isize,
    pub pearson_r: f64,
    pub nrmse: f64,
    pub confidence: f64,
    pub method: PortMethod,
    pub ported: bool,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoPortReport {
    pub total_items: usize,
    pub ported_maps: usize,
    pub ported_constants: usize,
    pub ported_flags: usize,
    pub unmatched_items: usize,
    pub consensus_shifts: Vec<(isize, usize)>,
    pub ported_definitions: Definitions,
    pub exported_xdf_xml: String,
    pub verification: DetailedContentVerdict,
    pub entries: Vec<AutoPortEntry>,
}

fn read_scalar_raw(rom: &[u8], addr: usize, dtype: DType, endian: kivi_core::types::Endian) -> Option<f64> {
    let le = endian == kivi_core::types::Endian::Little;
    match dtype {
        DType::U8 => rom.get(addr).map(|&b| b as f64),
        DType::I8 => rom.get(addr).map(|&b| (b as i8) as f64),
        DType::U16 => {
            let b: [u8; 2] = rom.get(addr..addr + 2)?.try_into().ok()?;
            Some(if le { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) } as f64)
        }
        DType::I16 => {
            let b: [u8; 2] = rom.get(addr..addr + 2)?.try_into().ok()?;
            Some(if le { i16::from_le_bytes(b) } else { i16::from_be_bytes(b) } as f64)
        }
        DType::U32 => {
            let b: [u8; 4] = rom.get(addr..addr + 4)?.try_into().ok()?;
            Some(if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } as f64)
        }
        DType::I32 => {
            let b: [u8; 4] = rom.get(addr..addr + 4)?.try_into().ok()?;
            Some(if le { i32::from_le_bytes(b) } else { i32::from_be_bytes(b) } as f64)
        }
        DType::F32 => {
            let b: [u8; 4] = rom.get(addr..addr + 4)?.try_into().ok()?;
            let v = if le { f32::from_le_bytes(b) } else { f32::from_be_bytes(b) } as f64;
            v.is_finite().then_some(v)
        }
    }
}

fn is_varying(vals: &[f64]) -> bool {
    if vals.len() < 2 {
        return false;
    }
    let lo = vals.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    (hi - lo) > 1e-9
}

fn decode_axis_vals(rom: &[u8], ax: &AxisDef) -> Option<Vec<f64>> {
    if ax.length < 2 || ax.address == 0 {
        return None;
    }
    let mut vals = Vec::with_capacity(ax.length);
    for i in 0..ax.length {
        let off = axis_element_byte_offset(ax, i);
        vals.push(read_scalar_raw(rom, off, ax.dtype, ax.endian)?);
    }
    Some(vals)
}

fn local_consensus_shift(
    src_addr: usize,
    anchor_obs: &[(usize, isize)],
    global_shifts: &[(isize, usize)],
) -> isize {
    let mut nearby: HashMap<isize, usize> = HashMap::new();
    for &(a_addr, delta) in anchor_obs {
        if a_addr.abs_diff(src_addr) <= 0x20_000 {
            *nearby.entry(delta).or_default() += 1;
        }
    }
    nearby
        .into_iter()
        .max_by_key(|&(delta, cnt)| (cnt, -(delta.unsigned_abs() as isize)))
        .map(|(delta, _)| delta)
        .or_else(|| global_shifts.first().map(|&(d, _)| d))
        .unwrap_or(0)
}

fn eval_exact_at_shift(
    src_vals: &[f64],
    spec: &SimilarMapLayoutSpec,
    target_rom: &[u8],
    cand_addr: usize,
    opts: &SimilarMapOptions,
) -> Option<SimilarMapHit> {
    let hits = search_map_layout_in_window(
        src_vals,
        spec,
        target_rom,
        cand_addr,
        cand_addr.saturating_add(16),
        opts,
    );
    hits.into_iter().find(|h| h.address == cand_addr)
}

fn port_embedded_axis(
    source_rom: &[u8],
    target_rom: &[u8],
    ax: &AxisDef,
    table_shift: isize,
    axis_cache: &mut HashMap<(usize, usize, usize, bool), usize>,
) -> AxisDef {
    let mut out = ax.clone();
    if ax.source != AxisSource::InternalPure || ax.address == 0 || ax.length < 2 {
        return out;
    }
    let cache_key = (
        ax.address,
        ax.length,
        ax.dtype.byte_size(),
        matches!(ax.dtype, DType::I8 | DType::I16 | DType::I32),
    );
    if let Some(&cached_addr) = axis_cache.get(&cache_key) {
        out.address = cached_addr;
        if let Some(vals) = decode_axis_vals(target_rom, &out) {
            out.values = vals;
        }
        return out;
    }

    let Some(src_vals) = decode_axis_vals(source_rom, ax) else {
        return out;
    };
    let shifted = (ax.address as isize + table_shift).max(0) as usize;

    let ax_opts = SimilarMapOptions {
        min_pearson_r: 0.96,
        max_nrmse: 0.12,
        exclude_overlapping_source: false,
        max_results: 4,
        ..Default::default()
    };

    let ax_spec = SimilarMapLayoutSpec {
        address: ax.address,
        rows: 1,
        cols: ax.length,
        cell_bits: (ax.dtype.byte_size() * 8) as u16,
        little_endian: ax.endian == kivi_core::types::Endian::Little,
        is_signed: matches!(ax.dtype, DType::I8 | DType::I16 | DType::I32),
        is_float: matches!(ax.dtype, DType::F32),
        column_major: false,
        major_stride_bits: ax.major_stride_bits,
        minor_stride_bits: ax.minor_stride_bits,
    };

    if is_varying(&src_vals) {
        let win_s = shifted.saturating_sub(4096);
        let win_e = shifted.saturating_add(4096);
        let hits = search_map_layout_in_window(&src_vals, &ax_spec, target_rom, win_s, win_e, &ax_opts);
        if let Some(best) = hits.first() {
            out.address = best.address;
            axis_cache.insert(cache_key, best.address);
            if let Some(vals) = decode_axis_vals(target_rom, &out) {
                out.values = vals;
            }
            return out;
        }
    }

    if shifted < target_rom.len() {
        out.address = shifted;
        axis_cache.insert(cache_key, shifted);
        if let Some(vals) = decode_axis_vals(target_rom, &out) {
            out.values = vals;
        }
    }
    out
}

fn port_scalar_with_context(
    source_rom: &[u8],
    target_rom: &[u8],
    addr: usize,
    elem_bytes: usize,
    dtype: DType,
    endian: kivi_core::types::Endian,
    predicted_shift: isize,
) -> Option<(usize, f64, PortMethod)> {
    let eb = elem_bytes.max(1);
    if addr + eb > source_rom.len() || target_rom.len() < eb {
        return None;
    }
    let ctx_pre = 8usize;
    let ctx_post = 8usize;
    let src_val = read_scalar_raw(source_rom, addr, dtype, endian);

    let score_cand = |cand: usize| -> Option<f64> {
        if cand + eb > target_rom.len() {
            return None;
        }
        let mut matched_ctx = 0usize;
        let mut total_ctx = 0usize;
        for d in 1..=ctx_pre {
            if addr >= d && cand >= d {
                total_ctx += 1;
                if source_rom[addr - d] == target_rom[cand - d] {
                    matched_ctx += 1;
                }
            }
        }
        for d in 0..ctx_post {
            let so = addr + eb + d;
            let to = cand + eb + d;
            if so < source_rom.len() && to < target_rom.len() {
                total_ctx += 1;
                if source_rom[so] == target_rom[to] {
                    matched_ctx += 1;
                }
            }
        }
        let ctx_sim = if total_ctx > 0 {
            matched_ctx as f64 / total_ctx as f64
        } else {
            0.0
        };
        let val_bonus = match (src_val, read_scalar_raw(target_rom, cand, dtype, endian)) {
            (Some(a), Some(b)) if (a - b).abs() < 1e-6 => 0.35,
            _ => 0.0,
        };
        Some(ctx_sim * 0.65 + val_bonus)
    };

    let predicted = (addr as isize + predicted_shift).max(0) as usize;
    let exact_score = score_cand(predicted).unwrap_or(0.0);
    if exact_score >= 0.72 {
        let method = if predicted == addr {
            PortMethod::ExactOffset
        } else {
            PortMethod::ShiftConsensus
        };
        return Some((predicted, exact_score.min(1.0), method));
    }

    let step = eb.clamp(1, 2);
    let win_s = predicted.saturating_sub(1024);
    let win_e = predicted.saturating_add(1024).min(target_rom.len().saturating_sub(eb));
    let mut best: Option<(usize, f64)> = None;
    let aligned_s = win_s.div_ceil(step) * step;
    for cand in (aligned_s..=win_e).step_by(step) {
        if let Some(sc) = score_cand(cand) {
            if sc >= 0.58 && best.is_none_or(|(_, bs)| sc > bs) {
                best = Some((cand, sc));
            }
        }
    }
    best.map(|(a, sc)| (a, sc.min(1.0), PortMethod::ContextSignature))
}

/// Ports unified `source_defs` (maps, 1D curves, shared axes, constants, flags)
/// from `source_rom` onto `target_rom` using two-pass shift-histogram consensus + correlation matching.
pub fn auto_port_definitions(
    source_rom: &[u8],
    source_defs: &Definitions,
    target_rom: &[u8],
    opts: &AutoPortOptions,
) -> AutoPortReport {
    let sim_opts = SimilarMapOptions {
        min_pearson_r: opts.min_pearson_r,
        max_nrmse: opts.max_nrmse,
        exclude_overlapping_source: false,
        max_results: 4,
        ..Default::default()
    };

    // Pass 1: Choose top varying anchor maps distributed across the map list & find shift consensus
    let mut anchor_indices: Vec<(usize, usize)> = source_defs
        .maps
        .iter()
        .enumerate()
        .filter_map(|(i, m)| {
            let cells = m.rows.max(1) * m.cols.max(1);
            if cells < 6 {
                return None;
            }
            let vals = decode_map_def_flat(source_rom, m)?;
            is_varying(&vals).then_some((i, cells))
        })
        .collect();
    anchor_indices.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    anchor_indices.truncate(opts.max_anchors.max(4));

    let mut anchor_obs: Vec<(usize, isize)> = Vec::new();
    let mut shift_counts: HashMap<isize, usize> = HashMap::new();
    let mut prematched_hits: HashMap<usize, SimilarMapHit> = HashMap::new();

    for (idx, _) in &anchor_indices {
        let m = &source_defs.maps[*idx];
        let spec = SimilarMapLayoutSpec::from(m);
        let Some(src_vals) = decode_map_def_flat(source_rom, m) else {
            continue;
        };
        let (ws, we) = if opts.search_radius == 0 {
            (0, target_rom.len())
        } else {
            (
                m.address.saturating_sub(opts.search_radius),
                m.address.saturating_add(opts.search_radius),
            )
        };
        let hits = search_map_layout_in_window(&src_vals, &spec, target_rom, ws, we, &sim_opts);
        let best = if !hits.is_empty() {
            hits.into_iter().next()
        } else if opts.search_radius > 0 {
            search_map_layout_in_window(&src_vals, &spec, target_rom, 0, target_rom.len(), &sim_opts)
                .into_iter()
                .next()
        } else {
            None
        };
        if let Some(hit) = best {
            let delta = hit.address as isize - m.address as isize;
            anchor_obs.push((m.address, delta));
            *shift_counts.entry(delta).or_default() += 1;
            prematched_hits.insert(*idx, hit);
        }
    }

    let mut consensus_shifts: Vec<(isize, usize)> = shift_counts.into_iter().collect();
    consensus_shifts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.abs().cmp(&b.0.abs())));

    // Pass 2: Port every map, 1D curve, shared axis, constant, and flag
    let mut ported_maps_vec: Vec<MapDef> = Vec::with_capacity(source_defs.maps.len());
    let mut ported_constants_vec: Vec<ConstantDef> = Vec::new();
    let mut ported_flags_vec: Vec<FlagDef> = Vec::new();
    let mut entries: Vec<AutoPortEntry> = Vec::new();
    let mut axis_cache: HashMap<(usize, usize, usize, bool), usize> = HashMap::new();
    let mut ported_maps = 0usize;

    for (idx, m) in source_defs.maps.iter().enumerate() {
        let predicted_shift = local_consensus_shift(m.address, &anchor_obs, &consensus_shifts);
        let spec = SimilarMapLayoutSpec::from(m);
        let src_vals_opt = decode_map_def_flat(source_rom, m);
        let varying = src_vals_opt.as_ref().is_some_and(|v| is_varying(v));

        let mut target_hit: Option<(usize, f64, f64, f64, PortMethod)> = None;

        if let Some(hit) = prematched_hits.remove(&idx) {
            let method = if hit.address == m.address {
                PortMethod::ExactOffset
            } else {
                PortMethod::MigratedHighConfidence
            };
            target_hit = Some((
                hit.address,
                hit.pearson_r,
                hit.nrmse,
                if hit.is_exact_copy { 0.99 } else { (hit.pearson_r * 0.95).clamp(0.5, 0.98) },
                method,
            ));
        } else if let Some(ref src_vals) = src_vals_opt {
            if varying {
                // Step A: Fast O(1) check at exact consensus-predicted address
                let predicted = (m.address as isize + predicted_shift).max(0) as usize;
                let mut fast_hits = Vec::new();
                for cand_delta_off in [0isize, -16, 16, -512, 512] {
                    let cand = (predicted as isize + cand_delta_off).max(0) as usize;
                    if let Some(h) = eval_exact_at_shift(src_vals, &spec, target_rom, cand, &sim_opts) {
                        fast_hits.push(h);
                        break;
                    }
                }
                if let Some(h) = fast_hits.into_iter().next() {
                    let method = if h.address == m.address {
                        PortMethod::ExactOffset
                    } else if h.address == predicted {
                        PortMethod::ShiftConsensus
                    } else {
                        PortMethod::MigratedHighConfidence
                    };
                    target_hit = Some((
                        h.address,
                        h.pearson_r,
                        h.nrmse,
                        if h.is_exact_copy { 0.99 } else { (h.pearson_r * 0.95).clamp(0.5, 0.98) },
                        method,
                    ));
                } else {
                    // Step B: Regional fine search around predicted shift (+-16 KiB) then wider search
                    let local_s = predicted.saturating_sub(0x4000);
                    let local_e = predicted.saturating_add(0x4000);
                    let mut best =
                        search_map_layout_in_window(src_vals, &spec, target_rom, local_s, local_e, &sim_opts);
                    if best.is_empty() && opts.search_radius > 0x4000 {
                        let ws = m.address.saturating_sub(opts.search_radius);
                        let we = m.address.saturating_add(opts.search_radius);
                        best = search_map_layout_in_window(src_vals, &spec, target_rom, ws, we, &sim_opts);
                    }
                    if let Some(h) = best.into_iter().next() {
                        target_hit = Some((
                            h.address,
                            h.pearson_r,
                            h.nrmse,
                            (h.pearson_r * 0.92).clamp(0.5, 0.97),
                            PortMethod::MigratedHighConfidence,
                        ));
                    }
                }
            } else {
                // Flat / uniform stock map: use neighbor consensus shift and verify byte layout at target
                let predicted = (m.address as isize + predicted_shift).max(0) as usize;
                let flat_spec = SimilarMapLayoutSpec::from(m);
                let flat_def = MapDef {
                    address: predicted,
                    ..m.clone()
                };
                if let Some(tgt_vals) = decode_map_def_flat(target_rom, &flat_def) {
                    let _ = flat_spec;
                    if !is_varying(&tgt_vals) {
                        target_hit = Some((
                            predicted,
                            1.0,
                            0.0,
                            if predicted == m.address { 0.90 } else { 0.78 },
                            if predicted == m.address {
                                PortMethod::ExactOffset
                            } else {
                                PortMethod::ShiftConsensus
                            },
                        ));
                    }
                }
            }
        }

        if let Some((t_addr, pearson_r, nrmse, confidence, method)) = target_hit {
            let eff_shift = t_addr as isize - m.address as isize;
            let mut ported = m.clone();
            ported.address = t_addr;
            if let Some(ref x) = ported.x_axis {
                ported.x_axis = Some(port_embedded_axis(source_rom, target_rom, x, eff_shift, &mut axis_cache));
            }
            if let Some(ref y) = ported.y_axis {
                ported.y_axis = Some(port_embedded_axis(source_rom, target_rom, y, eff_shift, &mut axis_cache));
            }
            ported_maps += 1;
            ported_maps_vec.push(ported);
            entries.push(AutoPortEntry {
                id: m.id.clone(),
                name: m.name.clone(),
                category: m.category.clone(),
                kind: if m.rows.min(m.cols) <= 1 {
                    "curve".to_string()
                } else {
                    "table".to_string()
                },
                source_address: m.address,
                target_address: Some(t_addr),
                shift_bytes: eff_shift,
                pearson_r,
                nrmse,
                confidence,
                method,
                ported: true,
                notes: format!(
                    "Ported via {:?} (r={:.3}, shift={}0x{:X})",
                    method,
                    pearson_r,
                    if eff_shift < 0 { "-" } else { "+" },
                    eff_shift.unsigned_abs()
                ),
            });
        } else {
            entries.push(AutoPortEntry {
                id: m.id.clone(),
                name: m.name.clone(),
                category: m.category.clone(),
                kind: if m.rows.min(m.cols) <= 1 {
                    "curve".to_string()
                } else {
                    "table".to_string()
                },
                source_address: m.address,
                target_address: None,
                shift_bytes: 0,
                pearson_r: 0.0,
                nrmse: 1.0,
                confidence: 0.0,
                method: PortMethod::Unmatched,
                ported: false,
                notes: "No matching surface or shift consensus found in target ROM".to_string(),
            });
        }
    }

    let mut ported_constants = 0usize;
    for c in &source_defs.constants {
        let predicted_shift = local_consensus_shift(c.address, &anchor_obs, &consensus_shifts);
        if let Some((t_addr, conf, method)) = port_scalar_with_context(
            source_rom,
            target_rom,
            c.address,
            c.dtype.byte_size(),
            c.dtype,
            c.endian,
            predicted_shift,
        ) {
            let eff_shift = t_addr as isize - c.address as isize;
            let mut pc = c.clone();
            pc.address = t_addr;
            ported_constants_vec.push(pc);
            ported_constants += 1;
            entries.push(AutoPortEntry {
                id: c.id.clone(),
                name: c.name.clone(),
                category: c.category.clone(),
                kind: "constant".to_string(),
                source_address: c.address,
                target_address: Some(t_addr),
                shift_bytes: eff_shift,
                pearson_r: 1.0,
                nrmse: 0.0,
                confidence: conf,
                method,
                ported: true,
                notes: format!("Context-verified constant scalar (shift {eff_shift:+} B)"),
            });
        } else {
            entries.push(AutoPortEntry {
                id: c.id.clone(),
                name: c.name.clone(),
                category: c.category.clone(),
                kind: "constant".to_string(),
                source_address: c.address,
                target_address: None,
                shift_bytes: 0,
                pearson_r: 0.0,
                nrmse: 1.0,
                confidence: 0.0,
                method: PortMethod::Unmatched,
                ported: false,
                notes: "Constant surrounding byte signature did not match target ROM".to_string(),
            });
        }
    }

    let mut ported_flags = 0usize;
    for f in &source_defs.flags {
        let predicted_shift = local_consensus_shift(f.address, &anchor_obs, &consensus_shifts);
        if let Some((t_addr, conf, method)) = port_scalar_with_context(
            source_rom,
            target_rom,
            f.address,
            f.dtype.byte_size(),
            f.dtype,
            f.endian,
            predicted_shift,
        ) {
            let eff_shift = t_addr as isize - f.address as isize;
            let mut pf = f.clone();
            pf.address = t_addr;
            ported_flags_vec.push(pf);
            ported_flags += 1;
            entries.push(AutoPortEntry {
                id: f.id.clone(),
                name: f.name.clone(),
                category: f.category.clone(),
                kind: "flag".to_string(),
                source_address: f.address,
                target_address: Some(t_addr),
                shift_bytes: eff_shift,
                pearson_r: 1.0,
                nrmse: 0.0,
                confidence: conf,
                method,
                ported: true,
                notes: format!("Context-verified switch/flag (shift {eff_shift:+} B)"),
            });
        } else {
            entries.push(AutoPortEntry {
                id: f.id.clone(),
                name: f.name.clone(),
                category: f.category.clone(),
                kind: "flag".to_string(),
                source_address: f.address,
                target_address: None,
                shift_bytes: 0,
                pearson_r: 0.0,
                nrmse: 1.0,
                confidence: 0.0,
                method: PortMethod::Unmatched,
                ported: false,
                notes: "Flag surrounding byte signature did not match target ROM".to_string(),
            });
        }
    }

    let total_items = source_defs.maps.len() + source_defs.constants.len() + source_defs.flags.len();
    let unmatched_items =
        total_items.saturating_sub(ported_maps + ported_constants + ported_flags);

    let ported_definitions = Definitions {
        maps: ported_maps_vec,
        constants: ported_constants_vec,
        flags: ported_flags_vec,
        patches: source_defs.patches.clone(),
        checksums: source_defs.checksums.clone(),
        functions: source_defs.functions.clone(),
        header: source_defs.header.clone(),
        lookup_tables: source_defs.lookup_tables.clone(),
        sync_groups: source_defs.sync_groups.clone(),
        includes: source_defs.includes.clone(),
        include_overrides: source_defs.include_overrides.clone(),
        merges: source_defs.merges.clone(),
        categories: source_defs.categories.clone(),
    };

    let verify_specs = specs_from_map_defs(&ported_definitions.maps);
    let verification = verify_tables_detailed(target_rom, &verify_specs);
    let title = opts
        .title
        .clone()
        .unwrap_or_else(|| "kiviTuner Auto-Ported Definitions".to_string());
    let exported_xdf_xml = export_xdf_definitions(&ported_definitions, &title);

    AutoPortReport {
        total_items,
        ported_maps,
        ported_constants,
        ported_flags,
        unmatched_items,
        consensus_shifts,
        ported_definitions,
        exported_xdf_xml,
        verification,
        entries,
    }
}
