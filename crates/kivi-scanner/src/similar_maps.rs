//! Similar maps, parallel map clustering, and cross-ROM migration/delta transfer.
//!
//! Scans ROM images for maps matching a source 2-D template by shape-preserving
//! Pearson correlation (`r`), normalized RMSE (`NRMSE`), and optional max relative
//! difference, with strict non-overlapping NMS and cross-revision delta transfer.

use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Specification of a table within a ROM buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimilarMapSpec {
    pub address: usize,
    pub rows: usize,
    pub cols: usize,
    pub cell_bits: u16,
    pub little_endian: bool,
    pub is_signed: bool,
}

/// Layout-complete map specification supporting floats, column-major layouts, and bit strides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimilarMapLayoutSpec {
    pub address: usize,
    pub rows: usize,
    pub cols: usize,
    pub cell_bits: u16,
    pub little_endian: bool,
    pub is_signed: bool,
    pub is_float: bool,
    pub column_major: bool,
    pub major_stride_bits: i32,
    pub minor_stride_bits: i32,
}

impl From<SimilarMapSpec> for SimilarMapLayoutSpec {
    fn from(s: SimilarMapSpec) -> Self {
        Self {
            address: s.address,
            rows: s.rows,
            cols: s.cols,
            cell_bits: s.cell_bits,
            little_endian: s.little_endian,
            is_signed: s.is_signed,
            is_float: false,
            column_major: false,
            major_stride_bits: 0,
            minor_stride_bits: 0,
        }
    }
}

impl From<&kivi_defs::model::MapDef> for SimilarMapLayoutSpec {
    fn from(m: &kivi_defs::model::MapDef) -> Self {
        Self {
            address: m.address,
            rows: m.rows.max(1),
            cols: m.cols.max(1),
            cell_bits: (m.dtype.byte_size() * 8) as u16,
            little_endian: m.endian == kivi_core::types::Endian::Little,
            is_signed: matches!(
                m.dtype,
                kivi_core::types::DType::I8 | kivi_core::types::DType::I16 | kivi_core::types::DType::I32
            ),
            is_float: matches!(m.dtype, kivi_core::types::DType::F32),
            column_major: m.column_major,
            major_stride_bits: m.major_stride_bits,
            minor_stride_bits: m.minor_stride_bits,
        }
    }
}

impl SimilarMapLayoutSpec {
    /// Converts layout into a temporary `MapDef` at `address` so `kivi_defs::model::cell_byte_offset`
    /// handles column-major and positive/negative bit-stride layouts identically to the editor.
    fn to_temp_def(self, address: usize) -> kivi_defs::model::MapDef {
        use kivi_core::types::{DType, Endian};
        let dtype = if self.is_float && self.cell_bits == 32 {
            DType::F32
        } else {
            match (self.cell_bits, self.is_signed) {
                (8, false) => DType::U8,
                (8, true) => DType::I8,
                (16, false) => DType::U16,
                (16, true) => DType::I16,
                (32, false) => DType::U32,
                (32, true) => DType::I32,
                _ => DType::U8,
            }
        };
        kivi_defs::model::MapDef {
            address,
            rows: self.rows.max(1),
            cols: self.cols.max(1),
            dtype,
            endian: if self.little_endian {
                Endian::Little
            } else {
                Endian::Big
            },
            column_major: self.column_major,
            major_stride_bits: self.major_stride_bits,
            minor_stride_bits: self.minor_stride_bits,
            ..Default::default()
        }
    }

    pub fn elem_bytes(&self) -> usize {
        ((self.cell_bits / 8) as usize).max(1)
    }
}

impl SimilarMapSpec {
    /// Byte span occupied by the table cells, or `None` if width/dimensions are invalid.
    pub fn byte_len(&self) -> Option<usize> {
        if self.rows == 0 || self.cols == 0 || !matches!(self.cell_bits, 8 | 16 | 32) {
            return None;
        }
        let elem_bytes = (self.cell_bits / 8) as usize;
        self.rows
            .checked_mul(self.cols)?
            .checked_mul(elem_bytes)
    }
}

/// Options controlling similarity search in [`find_similar_maps_in_rom`] and
/// [`find_migrated_map_across_roms`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimilarMapOptions {
    pub min_pearson_r: f64,
    pub max_nrmse: f64,
    pub max_rel_diff: Option<f64>,
    /// Scan alignment stride in bytes; `0` selects `cell_bits / 8`.
    pub stride_bytes: usize,
    pub exclude_overlapping_source: bool,
    pub max_results: usize,
}

impl Default for SimilarMapOptions {
    fn default() -> Self {
        Self {
            min_pearson_r: 0.90,
            max_nrmse: 0.20,
            max_rel_diff: None,
            stride_bytes: 0,
            exclude_overlapping_source: true,
            max_results: 64,
        }
    }
}

/// One candidate match found by similarity search.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimilarMapHit {
    pub address: usize,
    pub rows: usize,
    pub cols: usize,
    pub cell_bits: u16,
    pub little_endian: bool,
    pub pearson_r: f64,
    pub nrmse: f64,
    pub mean_abs_diff: f64,
    pub max_rel_diff: f64,
    pub is_exact_copy: bool,
}

/// A cluster of structurally similar (twin / parallel) maps sharing geometry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParallelMapGroup {
    pub group_id: usize,
    pub anchor_address: usize,
    pub member_addresses: Vec<usize>,
    pub rows: usize,
    pub cols: usize,
    pub cell_bits: u16,
    pub min_pearson_r: f64,
}

/// Mode used by [`transfer_map_delta`] when porting calibration changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeltaTransferMode {
    Absolute,
    AdditiveDelta,
    PercentageDelta,
}

#[inline]
fn read_elem_at(
    rom: &[u8],
    off: usize,
    cell_bits: u16,
    little_endian: bool,
    is_signed: bool,
) -> Option<f64> {
    match (cell_bits, is_signed) {
        (8, false) => rom.get(off).map(|&b| b as f64),
        (8, true) => rom.get(off).map(|&b| (b as i8) as f64),
        (16, false) => {
            let b: [u8; 2] = rom.get(off..off + 2)?.try_into().ok()?;
            Some(if little_endian {
                u16::from_le_bytes(b)
            } else {
                u16::from_be_bytes(b)
            } as f64)
        }
        (16, true) => {
            let b: [u8; 2] = rom.get(off..off + 2)?.try_into().ok()?;
            Some(if little_endian {
                i16::from_le_bytes(b)
            } else {
                i16::from_be_bytes(b)
            } as f64)
        }
        (32, false) => {
            let b: [u8; 4] = rom.get(off..off + 4)?.try_into().ok()?;
            Some(if little_endian {
                u32::from_le_bytes(b)
            } else {
                u32::from_be_bytes(b)
            } as f64)
        }
        (32, true) => {
            let b: [u8; 4] = rom.get(off..off + 4)?.try_into().ok()?;
            Some(if little_endian {
                i32::from_le_bytes(b)
            } else {
                i32::from_be_bytes(b)
            } as f64)
        }
        _ => None,
    }
}

#[inline]
fn read_layout_elem_at(rom: &[u8], off: usize, spec: &SimilarMapLayoutSpec) -> Option<f64> {
    if spec.is_float && spec.cell_bits == 32 {
        let b: [u8; 4] = rom.get(off..off + 4)?.try_into().ok()?;
        let v = if spec.little_endian {
            f32::from_le_bytes(b)
        } else {
            f32::from_be_bytes(b)
        } as f64;
        return v.is_finite().then_some(v);
    }
    read_elem_at(rom, off, spec.cell_bits, spec.little_endian, spec.is_signed)
}

/// Decodes a map using full `MapDef`-compatible layout (`f32`, `column_major`, `major_stride_bits`, `minor_stride_bits`).
pub fn decode_map_layout_flat(rom: &[u8], spec: &SimilarMapLayoutSpec) -> Option<Vec<f64>> {
    let eb = spec.elem_bytes();
    let def = spec.to_temp_def(spec.address);
    let mut out = Vec::with_capacity(def.rows * def.cols);
    for r in 0..def.rows {
        for c in 0..def.cols {
            let bo = kivi_defs::model::cell_byte_offset(&def, r, c, eb);
            if bo < 0 {
                return None;
            }
            let u = bo as usize;
            if u.checked_add(eb)? > rom.len() {
                return None;
            }
            out.push(read_layout_elem_at(rom, u, spec)?);
        }
    }
    Some(out)
}

/// Decodes a unified `MapDef` into a row-major logical flat vector of raw cell values.
pub fn decode_map_def_flat(rom: &[u8], map_def: &kivi_defs::model::MapDef) -> Option<Vec<f64>> {
    let spec = SimilarMapLayoutSpec::from(map_def);
    decode_map_layout_flat(rom, &spec)
}

/// Evaluates `layout` candidate match at an explicit byte range `[search_start, search_end)` in `target_rom`.
pub fn search_map_layout_in_window(
    source_vals: &[f64],
    source: &SimilarMapLayoutSpec,
    target_rom: &[u8],
    search_start: usize,
    search_end: usize,
    opts: &SimilarMapOptions,
) -> Vec<SimilarMapHit> {
    let n = source.rows.saturating_mul(source.cols);
    let eb = source.elem_bytes();
    let span_bytes = n.saturating_mul(eb);
    if n < 2 || span_bytes > target_rom.len() || source_vals.len() != n || opts.max_results == 0 {
        return Vec::new();
    }
    let stride = if opts.stride_bytes == 0 { eb } else { opts.stride_bytes };
    let n_f = n as f64;
    let mut src_min = f64::INFINITY;
    let mut src_max = f64::NEG_INFINITY;
    let mut src_sum = 0.0;
    for &v in source_vals {
        src_min = src_min.min(v);
        src_max = src_max.max(v);
        src_sum += v;
    }
    let src_mean = src_sum / n_f;
    let src_var_sum: f64 = source_vals.iter().map(|&v| (v - src_mean).powi(2)).sum();
    if src_var_sum <= 1e-12 {
        return Vec::new();
    }
    let src_span = (src_max - src_min).max(1.0);
    let sq_err_limit = n_f * (opts.max_nrmse.max(0.0) * src_span).powi(2) + 1e-9;

    // Precompute relative cell byte offsets once from `cell_byte_offset(0, r, c)`.
    let zero_def = source.to_temp_def(0);
    let mut rel_offs = Vec::with_capacity(n);
    let mut min_rel = 0i64;
    let mut max_rel = 0i64;
    for r in 0..zero_def.rows {
        for c in 0..zero_def.cols {
            let rel = kivi_defs::model::cell_byte_offset(&zero_def, r, c, eb);
            min_rel = min_rel.min(rel);
            max_rel = max_rel.max(rel);
            rel_offs.push(rel);
        }
    }

    let lo = search_start.max((-min_rel).max(0) as usize);
    let max_valid_addr = target_rom.len().saturating_sub((max_rel.max(0) as usize) + eb);
    let hi = search_end.min(max_valid_addr.saturating_add(1));
    if lo >= hi {
        return Vec::new();
    }

    let first_aligned = lo.div_ceil(stride) * stride;
    let offsets: Vec<usize> = (first_aligned..hi).step_by(stride).collect();
    let mut raw_hits: Vec<SimilarMapHit> = offsets
        .par_chunks(2048)
        .flat_map_iter(|chunk| {
            chunk.iter().filter_map(|&off| {
                let mut sum_y = 0.0;
                let mut sum_y2 = 0.0;
                let mut sum_xy = 0.0;
                let mut sum_sq_diff = 0.0;
                let mut sum_abs_diff = 0.0;
                let mut max_rel_diff = 0.0_f64;

                for (i, &x) in source_vals.iter().enumerate() {
                    let cell_off = (off as i64 + rel_offs[i]) as usize;
                    let y = read_layout_elem_at(target_rom, cell_off, source)?;
                    let abs_diff = (y - x).abs();
                    sum_sq_diff += abs_diff * abs_diff;
                    if sum_sq_diff > sq_err_limit {
                        return None;
                    }
                    let rel = abs_diff / x.abs().max(1.0);
                    if let Some(rel_lim) = opts.max_rel_diff {
                        if rel > rel_lim {
                            return None;
                        }
                    }
                    if rel > max_rel_diff {
                        max_rel_diff = rel;
                    }
                    sum_abs_diff += abs_diff;
                    sum_y += y;
                    sum_y2 += y * y;
                    sum_xy += x * y;
                }

                let cand_var_sum = sum_y2 - (sum_y * sum_y) / n_f;
                if cand_var_sum <= 1e-12 {
                    return None;
                }
                let cov = sum_xy - (src_sum * sum_y) / n_f;
                let pearson_r = (cov / (src_var_sum * cand_var_sum).sqrt()).clamp(-1.0, 1.0);
                let nrmse = (sum_sq_diff / n_f).sqrt() / src_span;
                if pearson_r < opts.min_pearson_r || nrmse > opts.max_nrmse {
                    return None;
                }

                Some(SimilarMapHit {
                    address: off,
                    rows: source.rows,
                    cols: source.cols,
                    cell_bits: source.cell_bits,
                    little_endian: source.little_endian,
                    pearson_r,
                    nrmse,
                    mean_abs_diff: sum_abs_diff / n_f,
                    max_rel_diff,
                    is_exact_copy: sum_sq_diff == 0.0,
                })
            })
        })
        .collect();

    raw_hits.sort_by(|a, b| {
        b.is_exact_copy
            .cmp(&a.is_exact_copy)
            .then_with(|| a.nrmse.total_cmp(&b.nrmse))
            .then_with(|| b.pearson_r.total_cmp(&a.pearson_r))
            .then_with(|| a.address.cmp(&b.address))
    });

    let mut kept: Vec<SimilarMapHit> = Vec::with_capacity(raw_hits.len().min(opts.max_results));
    for hit in raw_hits {
        let h_start = hit.address;
        let h_end = h_start + span_bytes;
        if kept.iter().any(|k| h_start < k.address + span_bytes && h_end > k.address) {
            continue;
        }
        kept.push(hit);
        if kept.len() >= opts.max_results {
            break;
        }
    }
    kept
}

/// Locates migrated matches of a full-layout `MapDef` inside `target_rom`.
pub fn find_migrated_map_def_across_roms(
    source_rom: &[u8],
    target_rom: &[u8],
    map_def: &kivi_defs::model::MapDef,
    opts: &SimilarMapOptions,
) -> Vec<SimilarMapHit> {
    let spec = SimilarMapLayoutSpec::from(map_def);
    let Some(src_vals) = decode_map_layout_flat(source_rom, &spec) else {
        return Vec::new();
    };
    search_map_layout_in_window(&src_vals, &spec, target_rom, 0, target_rom.len(), opts)
}

/// Decodes a map described by `spec` into a row-major flat vector of `f64` cells.
pub fn decode_map_flat(rom: &[u8], spec: &SimilarMapSpec) -> Option<Vec<f64>> {
    let span_bytes = spec.byte_len()?;
    let end = spec.address.checked_add(span_bytes)?;
    if end > rom.len() {
        return None;
    }
    let n = spec.rows * spec.cols;
    let elem_bytes = (spec.cell_bits / 8) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let off = spec.address + i * elem_bytes;
        out.push(read_elem_at(
            rom,
            off,
            spec.cell_bits,
            spec.little_endian,
            spec.is_signed,
        )?);
    }
    Some(out)
}

#[derive(Debug, Clone, Copy)]
struct PairMetrics {
    pearson_r: f64,
    nrmse: f64,
}

fn compare_flat_vectors(a: &[f64], b: &[f64], norm_span: f64) -> Option<PairMetrics> {
    if a.len() != b.len() || a.len() < 2 {
        return None;
    }
    let n = a.len() as f64;
    let mean_a = a.iter().sum::<f64>() / n;
    let mean_b = b.iter().sum::<f64>() / n;
    let mut var_a = 0.0;
    let mut var_b = 0.0;
    let mut cov = 0.0;
    let mut sum_sq_diff = 0.0;

    for i in 0..a.len() {
        let da = a[i] - mean_a;
        let db = b[i] - mean_b;
        var_a += da * da;
        var_b += db * db;
        cov += da * db;
        let abs_diff = (a[i] - b[i]).abs();
        sum_sq_diff += abs_diff * abs_diff;
    }

    if var_a <= 1e-12 || var_b <= 1e-12 {
        return None;
    }
    let pearson_r = (cov / (var_a * var_b).sqrt()).clamp(-1.0, 1.0);
    let rmse = (sum_sq_diff / n).sqrt();
    let nrmse = rmse / norm_span.max(1.0);
    Some(PairMetrics { pearson_r, nrmse })
}

fn search_rom_for_source_values(
    rom: &[u8],
    src_vals: &[f64],
    source: &SimilarMapSpec,
    opts: &SimilarMapOptions,
) -> Vec<SimilarMapHit> {
    let Some(span_bytes) = source.byte_len() else {
        return Vec::new();
    };
    if span_bytes > rom.len() || src_vals.len() < 2 || opts.max_results == 0 {
        return Vec::new();
    }
    let elem_bytes = (source.cell_bits / 8) as usize;
    let stride = if opts.stride_bytes == 0 {
        elem_bytes
    } else {
        opts.stride_bytes
    };
    let n = src_vals.len();
    let n_f = n as f64;

    let mut src_min = f64::INFINITY;
    let mut src_max = f64::NEG_INFINITY;
    let mut src_sum = 0.0;
    for &v in src_vals {
        if v < src_min {
            src_min = v;
        }
        if v > src_max {
            src_max = v;
        }
        src_sum += v;
    }
    let src_mean = src_sum / n_f;
    let src_var_sum: f64 = src_vals.iter().map(|&v| (v - src_mean).powi(2)).sum();
    if src_var_sum <= 1e-12 {
        return Vec::new();
    }
    let src_span = (src_max - src_min).max(1.0);
    let sq_err_limit = n_f * (opts.max_nrmse.max(0.0) * src_span).powi(2) + 1e-9;

    let src_end = source.address.saturating_add(span_bytes);
    let last_start = rom.len() - span_bytes;
    let offsets: Vec<usize> = (0..=last_start)
        .step_by(stride)
        .filter(|&off| {
            !opts.exclude_overlapping_source
                || off + span_bytes <= source.address
                || off >= src_end
        })
        .collect();

    let mut raw_hits: Vec<SimilarMapHit> = offsets
        .par_chunks(2048)
        .flat_map_iter(|chunk| {
            chunk.iter().filter_map(|&off| {
                let mut sum_y = 0.0;
                let mut sum_y2 = 0.0;
                let mut sum_xy = 0.0;
                let mut sum_sq_diff = 0.0;
                let mut sum_abs_diff = 0.0;
                let mut max_rel_diff = 0.0_f64;

                for (i, &x) in src_vals.iter().enumerate() {
                    let y = read_elem_at(
                        rom,
                        off + i * elem_bytes,
                        source.cell_bits,
                        source.little_endian,
                        source.is_signed,
                    )?;
                    let abs_diff = (y - x).abs();
                    sum_sq_diff += abs_diff * abs_diff;
                    // Monotonic partial sum: cannot decrease, so abort early once NRMSE bound fails.
                    if sum_sq_diff > sq_err_limit {
                        return None;
                    }
                    let rel = abs_diff / x.abs().max(1.0);
                    if let Some(rel_lim) = opts.max_rel_diff {
                        if rel > rel_lim {
                            return None;
                        }
                    }
                    if rel > max_rel_diff {
                        max_rel_diff = rel;
                    }
                    sum_abs_diff += abs_diff;
                    sum_y += y;
                    sum_y2 += y * y;
                    sum_xy += x * y;
                }

                let cand_var_sum = sum_y2 - (sum_y * sum_y) / n_f;
                if cand_var_sum <= 1e-12 {
                    return None;
                }
                let cov = sum_xy - (src_sum * sum_y) / n_f;
                let pearson_r = (cov / (src_var_sum * cand_var_sum).sqrt()).clamp(-1.0, 1.0);
                let nrmse = (sum_sq_diff / n_f).sqrt() / src_span;

                if pearson_r < opts.min_pearson_r || nrmse > opts.max_nrmse {
                    return None;
                }

                Some(SimilarMapHit {
                    address: off,
                    rows: source.rows,
                    cols: source.cols,
                    cell_bits: source.cell_bits,
                    little_endian: source.little_endian,
                    pearson_r,
                    nrmse,
                    mean_abs_diff: sum_abs_diff / n_f,
                    max_rel_diff,
                    is_exact_copy: sum_sq_diff == 0.0,
                })
            })
        })
        .collect();

    raw_hits.sort_by(|a, b| {
        b.is_exact_copy
            .cmp(&a.is_exact_copy)
            .then_with(|| a.nrmse.total_cmp(&b.nrmse))
            .then_with(|| b.pearson_r.total_cmp(&a.pearson_r))
            .then_with(|| a.address.cmp(&b.address))
    });

    // Strict non-overlapping NMS by hit byte span.
    let mut kept: Vec<SimilarMapHit> = Vec::with_capacity(raw_hits.len().min(opts.max_results));
    for hit in raw_hits {
        let h_start = hit.address;
        let h_end = h_start + span_bytes;
        let overlaps = kept
            .iter()
            .any(|k| h_start < k.address + span_bytes && h_end > k.address);
        if overlaps {
            continue;
        }
        kept.push(hit);
        if kept.len() >= opts.max_results {
            break;
        }
    }
    kept
}

/// Scans `rom` for maps structurally similar to the template at `source`.
pub fn find_similar_maps_in_rom(
    rom: &[u8],
    source: &SimilarMapSpec,
    opts: &SimilarMapOptions,
) -> Vec<SimilarMapHit> {
    let Some(src_vals) = decode_map_flat(rom, source) else {
        return Vec::new();
    };
    search_rom_for_source_values(rom, &src_vals, source, opts)
}

/// Extracts `source` from `source_rom` and locates corresponding (possibly shifted)
/// maps inside `target_rom`.
pub fn find_migrated_map_across_roms(
    source_rom: &[u8],
    target_rom: &[u8],
    source: &SimilarMapSpec,
    opts: &SimilarMapOptions,
) -> Vec<SimilarMapHit> {
    let Some(src_vals) = decode_map_flat(source_rom, source) else {
        return Vec::new();
    };
    let mut target_opts = opts.clone();
    target_opts.exclude_overlapping_source = false;
    search_rom_for_source_values(target_rom, &src_vals, source, &target_opts)
}

struct DisjointSet {
    parent: Vec<usize>,
}

impl DisjointSet {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra != rb {
            self.parent[rb] = ra;
        }
    }
}

/// Clusters compatible same-geometry maps into synchronized parallel-map groups.
pub fn discover_parallel_map_groups(
    rom: &[u8],
    maps: &[SimilarMapSpec],
    min_pearson_r: f64,
    max_nrmse: f64,
) -> Vec<ParallelMapGroup> {
    let layouts: Vec<SimilarMapLayoutSpec> = maps.iter().copied().map(SimilarMapLayoutSpec::from).collect();
    discover_parallel_map_layouts(rom, &layouts, min_pearson_r, max_nrmse)
}

/// Clusters compatible layout-complete maps (`F32`, `column_major`, bit-stride aware)
/// into synchronized twin / parallel map groups.
pub fn discover_parallel_map_layouts(
    rom: &[u8],
    maps: &[SimilarMapLayoutSpec],
    min_pearson_r: f64,
    max_nrmse: f64,
) -> Vec<ParallelMapGroup> {
    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    struct BucketKey {
        rows: usize,
        cols: usize,
        cell_bits: u16,
        little_endian: bool,
        is_signed: bool,
        is_float: bool,
        column_major: bool,
    }

    struct DecodedMap {
        spec: SimilarMapLayoutSpec,
        vals: Vec<f64>,
        span: f64,
    }

    let mut buckets: BTreeMap<BucketKey, Vec<DecodedMap>> = BTreeMap::new();
    for &spec in maps {
        let Some(vals) = decode_map_layout_flat(rom, &spec) else {
            continue;
        };
        if vals.len() < 2 {
            continue;
        }
        let min_v = vals.iter().copied().fold(f64::INFINITY, f64::min);
        let max_v = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let span = (max_v - min_v).max(1.0);
        let key = BucketKey {
            rows: spec.rows,
            cols: spec.cols,
            cell_bits: spec.cell_bits,
            little_endian: spec.little_endian,
            is_signed: spec.is_signed,
            is_float: spec.is_float,
            column_major: spec.column_major,
        };
        buckets.entry(key).or_default().push(DecodedMap { spec, vals, span });
    }

    let mut raw_groups: Vec<ParallelMapGroup> = Vec::new();
    for (key, mut entries) in buckets {
        entries.sort_by_key(|e| e.spec.address);
        entries.dedup_by_key(|e| e.spec.address);
        if entries.len() < 2 {
            continue;
        }

        let m = entries.len();
        let mut dsu = DisjointSet::new(m);
        for i in 0..m {
            for j in (i + 1)..m {
                let norm = entries[i].span.min(entries[j].span);
                if let Some(pm) = compare_flat_vectors(&entries[i].vals, &entries[j].vals, norm) {
                    if pm.pearson_r >= min_pearson_r && pm.nrmse <= max_nrmse {
                        dsu.union(i, j);
                    }
                }
            }
        }

        let mut comps: HashMap<usize, Vec<usize>> = HashMap::new();
        for idx in 0..m {
            comps.entry(dsu.find(idx)).or_default().push(idx);
        }

        for (_root, member_idxs) in comps {
            if member_idxs.len() < 2 {
                continue;
            }
            let mut min_r = 1.0_f64;
            for a_pos in 0..member_idxs.len() {
                for b_pos in (a_pos + 1)..member_idxs.len() {
                    let i = member_idxs[a_pos];
                    let j = member_idxs[b_pos];
                    let norm = entries[i].span.min(entries[j].span);
                    if let Some(pm) = compare_flat_vectors(&entries[i].vals, &entries[j].vals, norm)
                    {
                        if pm.pearson_r < min_r {
                            min_r = pm.pearson_r;
                        }
                    } else {
                        min_r = min_r.min(0.0);
                    }
                }
            }
            let mut member_addresses: Vec<usize> = member_idxs
                .iter()
                .map(|&idx| entries[idx].spec.address)
                .collect();
            member_addresses.sort_unstable();
            raw_groups.push(ParallelMapGroup {
                group_id: 0,
                anchor_address: member_addresses[0],
                member_addresses,
                rows: key.rows,
                cols: key.cols,
                cell_bits: key.cell_bits,
                min_pearson_r: min_r,
            });
        }
    }

    raw_groups.sort_by_key(|g| (g.anchor_address, g.rows, g.cols, g.cell_bits));
    for (idx, g) in raw_groups.iter_mut().enumerate() {
        g.group_id = idx + 1;
    }
    raw_groups
}

/// Discovers twin / parallel calibration map groups across full workspace `MapDef` entries (including IEEE F32 maps).
pub fn discover_twin_map_candidates_in_defs(
    rom: &[u8],
    defs: &[kivi_defs::model::MapDef],
    min_pearson_r: f64,
    max_nrmse: f64,
) -> Vec<ParallelMapGroup> {
    let layouts: Vec<SimilarMapLayoutSpec> = defs
        .iter()
        .filter(|m| m.rows * m.cols >= 2)
        .map(SimilarMapLayoutSpec::from)
        .collect();
    discover_parallel_map_layouts(rom, &layouts, min_pearson_r, max_nrmse)
}

/// Transfers calibration modifications from `source` onto `target_orig` using `mode`.
pub fn transfer_map_delta(
    source_orig: &[Vec<f64>],
    source_tuned: &[Vec<f64>],
    target_orig: &[Vec<f64>],
    mode: DeltaTransferMode,
) -> Result<Vec<Vec<f64>>, String> {
    let rows = source_orig.len();
    if rows == 0 {
        return Err("source_orig matrix cannot be empty".to_string());
    }
    let cols = source_orig[0].len();
    if cols == 0 || source_orig.iter().any(|r| r.len() != cols) {
        return Err("source_orig matrix must be rectangular and non-empty".to_string());
    }
    let same_shape = |m: &[Vec<f64>]| m.len() == rows && m.iter().all(|r| r.len() == cols);
    if !same_shape(source_tuned) || !same_shape(target_orig) {
        return Err(format!(
            "all matrices must share {rows}x{cols} dimensions for delta transfer"
        ));
    }

    let mut out = vec![vec![0.0; cols]; rows];
    for r in 0..rows {
        for c in 0..cols {
            let so = source_orig[r][c];
            let st = source_tuned[r][c];
            let to = target_orig[r][c];
            out[r][c] = match mode {
                DeltaTransferMode::Absolute => st,
                DeltaTransferMode::AdditiveDelta => to + (st - so),
                DeltaTransferMode::PercentageDelta => {
                    if so.abs() > 1e-9 {
                        to * (st / so)
                    } else {
                        to + (st - so)
                    }
                }
            };
        }
    }
    Ok(out)
}
