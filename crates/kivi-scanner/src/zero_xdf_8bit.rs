use super::*;

// 8-bit scanning (ported from the same source module)
// ---------------------------------------------------------------------------

/// Row-delta pre-check for 8-bit cells: max adjacent delta 45, sum bound
/// `cols · check_rows · 18`, first three rows only.
pub fn check_candidate_8bit_integer(slice: &[u8], rows: usize, cols: usize) -> bool {
    let check_rows = rows.min(3);
    let mut sum_diff = 0i32;
    for r in 0..check_rows {
        let r_off = r * cols;
        let mut prev = slice[r_off] as i32;
        for c in 1..cols {
            let curr = slice[r_off + c] as i32;
            let diff = (curr - prev).abs();
            if diff > 45 {
                return false;
            }
            sum_diff += diff;
            prev = curr;
        }
    }
    sum_diff <= (cols * check_rows * 18) as i32
}

/// Autocorrelation and smoothness for 8-bit cells.
///
/// Gates: `ac >= 0.30` and `smooth < 0.48`.
pub fn calc_ac_and_smoothness_8bit(
    slice: &[u8],
    rows: usize,
    cols: usize,
) -> Option<(f64, f64)> {
    let total_cells = rows * cols;
    let mut sum_val = 0.0f64;
    for &b in slice {
        sum_val += b as f64;
    }
    let mean_val = sum_val / total_cells as f64;

    let mut denom = 0.0f64;
    let mut num = 0.0f64;
    for i in 0..total_cells {
        let diff = slice[i] as f64 - mean_val;
        denom += diff * diff;
        if i + cols < total_cells {
            num += diff * (slice[i + cols] as f64 - mean_val);
        }
    }

    let ac = if denom < 1e-12 { 0.0 } else { num / denom };
    if ac < 0.30 {
        return None;
    }

    let mut sum_dx = 0.0f64;
    let mut sum_dy = 0.0f64;
    for r in 0..rows {
        let r_off = r * cols;
        for c in 0..cols - 1 {
            sum_dx += (slice[r_off + c + 1] as f64 - slice[r_off + c] as f64).abs();
        }
    }
    for r in 0..rows - 1 {
        let r_off1 = r * cols;
        let r_off2 = (r + 1) * cols;
        for c in 0..cols {
            sum_dy += (slice[r_off2 + c] as f64 - slice[r_off1 + c] as f64).abs();
        }
    }

    let std_dev = (denom / total_cells as f64).sqrt() + 1e-5;
    let mean_dx = sum_dx / (rows * (cols - 1)) as f64;
    let mean_dy = sum_dy / ((rows - 1) * cols) as f64;
    let smooth = (mean_dx + mean_dy) / std_dev;

    if smooth < 0.48 {
        Some((ac, smooth))
    } else {
        None
    }
}

/// Scans `rom` for 8-bit tables of the given dimensions.
struct ExactBytePrefix {
    p_sum: Vec<i64>,
    p_sq: Vec<u64>,
    p_abs: Vec<u64>,
    last_bad: Vec<i32>,
}

impl ExactBytePrefix {
    fn build(bytes: &[u8]) -> Self {
        let n = bytes.len();
        let mut p_sum = Vec::with_capacity(n + 1);
        let mut p_sq = Vec::with_capacity(n + 1);
        let mut p_abs = Vec::with_capacity(n + 1);
        let mut last_bad = Vec::with_capacity(n.saturating_sub(1));
        p_sum.push(0);
        p_sq.push(0);
        p_abs.push(0);
        let mut acc_sum = 0i64;
        let mut acc_sq = 0u64;
        let mut acc_abs = 0u64;
        let mut cur_bad = -1i32;

        for i in 0..n {
            let v = bytes[i] as i64;
            acc_sum += v;
            acc_sq += (v * v) as u64;
            p_sum.push(acc_sum);
            p_sq.push(acc_sq);
            if i > 0 {
                let d = (bytes[i] as i32 - bytes[i - 1] as i32).abs();
                if d > 45 {
                    cur_bad = (i - 1) as i32;
                }
                acc_abs += d as u64;
                p_abs.push(acc_abs);
                last_bad.push(cur_bad);
            }
        }
        if n > 0 {
            p_abs.push(acc_abs);
        }
        Self { p_sum, p_sq, p_abs, last_bad }
    }

    #[inline]
    fn row0_bad_jump(&self, cell: usize, cols: usize) -> Option<usize> {
        let lb = *self.last_bad.get(cell + cols - 2)?;
        if lb >= cell as i32 { Some(lb as usize + 1) } else { None }
    }

    #[inline]
    fn pass_precheck(&self, cell: usize, rows: usize, cols: usize) -> bool {
        let check_rows = rows.min(3);
        let mut sum_diff = 0u64;
        for r in 0..check_rows {
            let r_cell = cell + r * cols;
            if self.last_bad[r_cell + cols - 2] >= r_cell as i32 {
                return false;
            }
            sum_diff += self.p_abs[r_cell + cols - 1] - self.p_abs[r_cell];
        }
        sum_diff <= (cols * check_rows * 18) as u64
    }

    #[inline]
    fn dx_under_budget_conservative(&self, cell: usize, rows: usize, cols: usize) -> bool {
        let n = rows * cols;
        let s = (self.p_sum[cell + n] - self.p_sum[cell]) as i128;
        let sq = self.p_sq[cell + n] - self.p_sq[cell];
        let var_num = (sq as i128 * n as i128) - s * s;
        let denom_f = if var_num <= 0 { 0.0 } else { var_num as f64 / n as f64 };
        if denom_f < 1e-12 {
            return false;
        }
        let std_dev = (denom_f / n as f64).sqrt() + 1e-5;
        let dx_count = (rows * (cols - 1)) as f64;
        let mut sum_dx = 0u64;
        for r in 0..rows {
            let r_cell = cell + r * cols;
            sum_dx += self.p_abs[r_cell + cols - 1] - self.p_abs[r_cell];
        }
        (sum_dx as f64) <= 0.48 * std_dev * dx_count * 1.01
    }
}

pub fn scan_8bit_tables(
    rom: &[u8],
    candidate_dims: &[(usize, usize)],
    scan_start: usize,
    scan_end: usize,
) -> Vec<DiscoveredFullTable> {
    use rayon::prelude::*;

    let prefilter = analyze_rom_blocks(rom);
    let scan_ranges: Vec<(usize, usize)> = prefilter
        .kept_ranges
        .into_iter()
        .filter_map(|(s, e)| {
            let start = s.max(scan_start);
            let end = e.min(scan_end);
            if start < end { Some((start, end)) } else { None }
        })
        .collect();

    let range_prefixes: Vec<(usize, usize, ExactBytePrefix)> = scan_ranges
        .iter()
        .map(|&(start, end)| (start, end, ExactBytePrefix::build(&rom[start..end])))
        .collect();

    let per_dim: Vec<Vec<DiscoveredFullTable>> = candidate_dims
        .par_iter()
        .map(|&(rows, cols)| {
            let mut local = Vec::new();
            if rows < 2 || cols < 2 {
                return local;
            }
            let byte_len = rows * cols;
            for (start, end, pref) in &range_prefixes {
                if *start + byte_len > *end {
                    continue;
                }
                let limit_cell = end.saturating_sub(byte_len).saturating_sub(*start);
                let mut cell = 0usize;
                while cell <= limit_cell {
                    if let Some(next_c) = pref.row0_bad_jump(cell, cols) {
                        cell = next_c;
                        continue;
                    }
                    if !pref.pass_precheck(cell, rows, cols)
                        || !pref.dx_under_budget_conservative(cell, rows, cols)
                    {
                        cell += 1;
                        continue;
                    }
                    let offset = *start + cell;
                    let slice = &rom[offset..offset + byte_len];
                    if let Some((ac, smooth)) = calc_ac_and_smoothness_8bit(slice, rows, cols) {
                        let mut matrix = Vec::with_capacity(rows);
                        for r in 0..rows {
                            let mut row_vals = Vec::with_capacity(cols);
                            for c in 0..cols {
                                row_vals.push(slice[r * cols + c] as f64);
                            }
                            matrix.push(row_vals);
                        }
                        local.push(DiscoveredFullTable {
                            z_address: offset,
                            rows,
                            cols,
                            data_format: MapDataBits::Bits8,
                            semantic_type: SemanticMapType::UnknownTable,
                            confidence_score: (1.0 - smooth.min(0.9)) * ac,
                            smoothness: smooth,
                            x_axis: None,
                            y_axis: None,
                            sample_matrix: matrix,
                        });
                        cell += 8;
                        continue;
                    }
                    cell += 1;
                }
            }
            local
        })
        .collect();

    per_dim.into_iter().flatten().collect()
}

/// Splits tables into Tier-1 (high confidence, both axes, core semantic type)
/// and Tier-2 (everything else that survived the scan).
pub fn categorize_into_tiers(
    tables: &[DiscoveredFullTable],
) -> (Vec<DiscoveredFullTable>, Vec<DiscoveredFullTable>) {
    let mut tier1 = Vec::new();
    let mut tier2 = Vec::new();

    for tbl in tables {
        let is_high_confidence = tbl.confidence_score >= 0.85;
        let has_both_axes = tbl.x_axis.is_some() && tbl.y_axis.is_some();
        let is_core_type = matches!(
            tbl.semantic_type,
            SemanticMapType::IgnitionAdvance
                | SemanticMapType::FuelAirChargeVE
                | SemanticMapType::BoostTorqueLimiter
                | SemanticMapType::TargetLambdaAFR
        );

        if is_high_confidence && has_both_axes && is_core_type {
            tier1.push(tbl.clone());
        } else {
            tier2.push(tbl.clone());
        }
    }
    (tier1, tier2)
}

/// Votes on the ROM's global byte order from vector-table and smoothness cues.
///
/// Falls back to little-endian when the ROM is too short or no cue fires,
/// matching the source.
pub fn detect_global_endianness(rom: &[u8]) -> Endianness {
    if rom.len() < 16 {
        return Endianness::LittleEndian;
    }

    // Architecture vector table: e.g. Denso SH7052.
    if rom[0] == 0x00 && rom[1] == 0x00 && (0x01..=0x40).contains(&rom[2]) && rom[3] == 0x00 {
        let be_sp = u32::from_be_bytes([rom[4], rom[5], rom[6], rom[7]]);
        if be_sp >= 0xFF00_0000 || (0x0000_1000..=0x0200_0000).contains(&be_sp) {
            return Endianness::BigEndian;
        }
    }

    // Keihin 38770 header.
    if rom.len() >= 8 && rom[0] == 0x00 && rom[1] == 0x5A && rom[2] == 0x00 && rom[3] == 0x5A {
        return Endianness::BigEndian;
    }

    // Smoothness vote over sampled windows.
    let sample_rows = 8usize;
    let sample_cols = 16usize;
    let byte_len = sample_rows * sample_cols * 2;
    let mut le_votes = 0usize;
    let mut be_votes = 0usize;

    let mut offset = 0usize;
    while offset + byte_len <= rom.len() {
        let slice = &rom[offset..offset + byte_len];
        let pass_le = check_candidate_16bit_integer(slice, sample_rows, sample_cols, Endianness::LittleEndian);
        let pass_be = check_candidate_16bit_integer(slice, sample_rows, sample_cols, Endianness::BigEndian);
        if pass_le || pass_be {
            let res_le = if pass_le {
                calc_ac_and_smoothness_16bit(slice, sample_rows, sample_cols, Endianness::LittleEndian)
            } else {
                None
            };
            let res_be = if pass_be {
                calc_ac_and_smoothness_16bit(slice, sample_rows, sample_cols, Endianness::BigEndian)
            } else {
                None
            };
            match (res_le, res_be) {
                (Some((_, sm_le)), Some((_, sm_be))) => {
                    if sm_le < sm_be * 0.75 {
                        le_votes += 1;
                    } else if sm_be < sm_le * 0.75 {
                        be_votes += 1;
                    }
                }
                (Some(_), None) => le_votes += 1,
                (None, Some(_)) => be_votes += 1,
                (None, None) => {}
            }
        }
        offset += 512;
        if (le_votes + be_votes) >= 30 {
            break;
        }
    }

    if be_votes > le_votes {
        Endianness::BigEndian
    } else {
        Endianness::LittleEndian
    }
}
