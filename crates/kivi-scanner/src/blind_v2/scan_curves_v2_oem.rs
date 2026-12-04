use super::*;

/// Layer 1: Scans Bosch/Siemens inline 1-D length-prefixed curves `[len:u16/u8][ax][Z]`.
pub(super) fn scan_bosch_siemens_1d_structs(
    rom: &[u8],
    kept_ranges: &[(usize, usize)],
    include_8bit: bool,
    axis_pool: &[BlindV2Axis],
    occupied: &mut [bool],
) -> Vec<BlindV2Candidate> {
    const TILE_BYTES: usize = 64 * 1024;
    let mut tiles: Vec<(usize, usize, usize)> = Vec::new();
    for &(r_start, r_end) in kept_ranges {
        let mut cur = r_start;
        while cur < r_end {
            let main_end = (cur + TILE_BYTES).min(r_end);
            let dec_end = (main_end + 512).min(r_end);
            tiles.push((cur, main_end, dec_end));
            cur = main_end;
        }
    }
    if tiles.is_empty() {
        return Vec::new();
    }

    let endians: &[bool] = if rom.len() >= 131_072 {
        match crate::zero_xdf_scan::detect_global_endianness(rom) {
            crate::zero_xdf_scan::Endianness::LittleEndian => &[true],
            crate::zero_xdf_scan::Endianness::BigEndian => &[false],
        }
    } else {
        &[true, false]
    };
    let z_tries_16: &[(usize, bool)] = if include_8bit {
        &[(2, false), (2, true), (1, false), (1, true)]
    } else {
        &[(2, false), (2, true)]
    };
    let z_tries_8: &[(usize, bool)] = &[(1, false), (1, true), (2, false), (2, true)];

    struct Struct1dHit {
        hdr_start: usize,
        z_end: usize,
        cand: BlindV2Candidate,
    }

    // Spatial page index over `axis_pool` so Pattern B avoids an O(rom.len() * axis_pool.len()) scan on 4-8 MiB ROMs.
    const BUCKET_SHIFT: usize = 12;
    let num_buckets = rom.len().div_ceil(1 << BUCKET_SHIFT);
    let mut axis_buckets: Vec<Vec<usize>> = vec![Vec::new(); num_buckets];
    for (idx, ax) in axis_pool.iter().enumerate() {
        if ax.length <= 6 {
            continue;
        }
        let ax_end = ax
            .offset
            .saturating_add(ax.length.saturating_mul(ax.elem_bytes));
        let pair_end = if ax.length >= 24 {
            ax_end.saturating_add(ax.length.saturating_mul(ax.elem_bytes))
        } else {
            ax_end
        };
        let cov_start = ax.offset.saturating_add(1);
        let cov_end = pair_end.min(rom.len());
        if cov_start < cov_end {
            let b_first = cov_start >> BUCKET_SHIFT;
            let b_last = (cov_end - 1) >> BUCKET_SHIFT;
            for bucket in &mut axis_buckets[b_first..=b_last] {
                bucket.push(idx);
            }
        }
    }

    let mut raw_hits: Vec<Struct1dHit> = tiles
        .par_iter()
        .flat_map_iter(|&(t_start, main_end, dec_end)| {
            let mut local = Vec::new();
            // Pattern A: [len:u16][ax:len*2][Z]
            let mut off = (t_start + 1) & !1;
            while off + 16 <= main_end && off + 16 <= dec_end {
                let mut matched = false;
                for &le in endians {
                    let Some(pts) = read_u16(rom, off, le).map(|v| v as usize) else {
                        break;
                    };
                    if !(4..=64).contains(&pts) {
                        continue;
                    }
                    let ax_off = off + 2;
                    let z_off = ax_off + pts * 2;
                    if z_off + pts > dec_end || !fast_3_mono_16_1d(rom, ax_off, le) {
                        continue;
                    }
                    if occupied[off..z_off].iter().any(|&b| b) {
                        continue;
                    }
                    let Some(ax) = read_monotonic_u16_axis(rom, ax_off, pts, le)
                        .or_else(|| read_monotonic_i16_axis(rom, ax_off, pts, le))
                    else {
                        continue;
                    };
                    let ax_sp = crate::structural_diagnostics::analyze_axis_spacing(&ax.values, 2, false);
                    if ax_sp.is_coincidental_counter
                        || (ax_sp.linearity < 0.40
                            && ax_sp.spacing_kind
                                != crate::structural_diagnostics::AxisSpacingKind::ProgressiveNonUniform)
                    {
                        continue;
                    }
                    for &(eb, is_signed) in z_tries_16 {
                        let span = pts * eb;
                        if z_off + span > dec_end || occupied[z_off..z_off + span].iter().any(|&b| b) {
                            continue;
                        }
                        let Some(vals) = decode_z_1d_slice(rom, z_off, pts, eb, le, is_signed, false) else {
                            continue;
                        };
                        let Some((smooth, turns)) = curve_smoothness_and_turns(&vals) else {
                            continue;
                        };
                        if !passes_anchored_curve_gates(&vals, eb, is_signed, turns) {
                            continue;
                        }
                        let label = dtype_label_1d(eb, le && eb > 1, is_signed, false);
                        local.push(Struct1dHit {
                            hdr_start: off,
                            z_end: z_off + span,
                            cand: BlindV2Candidate {
                                address: z_off,
                                rows: 1,
                                cols: pts,
                                elem_bytes: eb,
                                little_endian: le && eb > 1,
                                dtype_label: label.to_string(),
                                is_curve: true,
                                is_flat: false,
                                x_axis: Some(ax),
                                y_axis: None,
                                smoothness: smooth,
                                p23: None,
                                quality_score: (pts as f64).sqrt() / (smooth + 0.05) + 12.0,
                                status: DiscoveryStatus::StructurallySupported,
                                detection_source: format!("bosch_siemens_1d_struct({label})"),
                                diagnostics: Default::default(),
                            },
                        });
                        matched = true;
                        break;
                    }
                    if matched {
                        break;
                    }
                }
                off += if matched { 6 } else { 2 };
            }

            // Pattern B: [len:u8][ax][Z]
            let dom_le = endians[0];
            let mut off8 = t_start;
            while off8 + 14 <= main_end && off8 + 14 <= dec_end {
                if occupied[off8] {
                    off8 += 1;
                    continue;
                }
                let pts = rom[off8] as usize;
                let mut matched = false;
                let inside_longer_axis = (6..=64).contains(&pts)
                    && axis_buckets.get(off8 >> BUCKET_SHIFT).is_some_and(|bucket| {
                        bucket.iter().any(|&ax_idx| {
                            let ax = &axis_pool[ax_idx];
                            let ax_end = ax.offset + ax.length * ax.elem_bytes;
                            let pair_end = ax_end + ax.length * ax.elem_bytes;
                            (ax.length > pts && ax.offset < off8 && ax_end > off8)
                                || (ax.length >= 24
                                    && ax.length > pts * 3
                                    && off8 >= ax_end
                                    && off8 < pair_end)
                        })
                    });
                if (6..=64).contains(&pts) && !inside_longer_axis {
                    let ax_off = off8 + 1;
                    // B2: 16-bit axis
                    let z16_off = ax_off + pts * 2;
                    if z16_off + pts <= dec_end
                        && fast_3_mono_16_1d(rom, ax_off, dom_le)
                        && !occupied[off8..z16_off].iter().any(|&b| b)
                    {
                        if let Some(ax) = read_monotonic_u16_axis(rom, ax_off, pts, dom_le)
                            .or_else(|| read_monotonic_i16_axis(rom, ax_off, pts, dom_le))
                        {
                            if axis_linearity(&ax.values).0 >= 0.50
                                && !header_byte_continues_axis(rom, ax_off, 2, dom_le, ax.values[0], ax.values[1])
                            {
                                for &(eb, is_signed) in z_tries_16 {
                                    let span = pts * eb;
                                    if z16_off + span > dec_end
                                        || occupied[z16_off..z16_off + span].iter().any(|&b| b)
                                    {
                                        continue;
                                    }
                                    let Some(vals) =
                                        decode_z_1d_slice(rom, z16_off, pts, eb, dom_le, is_signed, false)
                                    else {
                                        continue;
                                    };
                                    let Some((smooth, turns)) = curve_smoothness_and_turns(&vals) else {
                                        continue;
                                    };
                                    if (pts >= 8 && smooth >= 0.38)
                                        || !passes_anchored_curve_gates(&vals, eb, is_signed, turns)
                                    {
                                        continue;
                                    }
                                    let label = dtype_label_1d(eb, dom_le && eb > 1, is_signed, false);
                                    local.push(Struct1dHit {
                                        hdr_start: off8,
                                        z_end: z16_off + span,
                                        cand: BlindV2Candidate {
                                            address: z16_off,
                                            rows: 1,
                                            cols: pts,
                                            elem_bytes: eb,
                                            little_endian: dom_le && eb > 1,
                                            dtype_label: label.to_string(),
                                            is_curve: true,
                                            is_flat: false,
                                            x_axis: Some(ax),
                                            y_axis: None,
                                            smoothness: smooth,
                                            p23: None,
                                            quality_score: (pts as f64).sqrt() / (smooth + 0.05) + 11.0,
                                            status: DiscoveryStatus::StructurallySupported,
                                            detection_source: format!(
                                                "bosch_siemens_1d_struct(u8hdr_{label})"
                                            ),
                                            diagnostics: Default::default(),
                                        },
                                    });
                                    matched = true;
                                    break;
                                }
                            }
                        }
                    }

                    // B1: 8-bit axis
                    let z8_off = ax_off + pts;
                    if !matched
                        && include_8bit
                        && z8_off + pts <= dec_end
                        && fast_3_mono_u8_1d(rom, ax_off)
                        && !occupied[off8..z8_off].iter().any(|&b| b)
                    {
                        if let Some(ax) = read_monotonic_u8_axis(rom, ax_off, pts) {
                            let lo = ax.values.iter().copied().fold(f64::INFINITY, f64::min);
                            let hi = ax.values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                            if axis_linearity(&ax.values).0 >= 0.65
                                && (hi - lo) >= 16.0
                                && !header_byte_continues_axis(rom, ax_off, 1, false, ax.values[0], ax.values[1])
                            {
                                for &(eb, is_signed) in z_tries_8 {
                                    let span = pts * eb;
                                    if z8_off + span > dec_end
                                        || occupied[z8_off..z8_off + span].iter().any(|&b| b)
                                    {
                                        continue;
                                    }
                                    let Some(vals) =
                                        decode_z_1d_slice(rom, z8_off, pts, eb, dom_le, is_signed, false)
                                    else {
                                        continue;
                                    };
                                    let Some((smooth, turns)) = curve_smoothness_and_turns(&vals) else {
                                        continue;
                                    };
                                    if (pts >= 8 && smooth >= 0.38)
                                        || !passes_anchored_curve_gates(&vals, eb, is_signed, turns)
                                    {
                                        continue;
                                    }
                                    let label = dtype_label_1d(eb, dom_le && eb > 1, is_signed, false);
                                    local.push(Struct1dHit {
                                        hdr_start: off8,
                                        z_end: z8_off + span,
                                        cand: BlindV2Candidate {
                                            address: z8_off,
                                            rows: 1,
                                            cols: pts,
                                            elem_bytes: eb,
                                            little_endian: dom_le && eb > 1,
                                            dtype_label: label.to_string(),
                                            is_curve: true,
                                            is_flat: false,
                                            x_axis: Some(ax),
                                            y_axis: None,
                                            smoothness: smooth,
                                            p23: None,
                                            quality_score: (pts as f64).sqrt() / (smooth + 0.05) + 11.0,
                                            status: DiscoveryStatus::StructurallySupported,
                                            detection_source: format!(
                                                "bosch_siemens_1d_struct(u8hdr_{label})"
                                            ),
                                            diagnostics: Default::default(),
                                        },
                                    });
                                    matched = true;
                                    break;
                                }
                            }
                        }
                    }
                }
                off8 += if matched { 6 } else { 1 };
            }
            local
        })
        .collect();

    raw_hits.sort_by(|a, b| {
        b.cand
            .quality_score
            .total_cmp(&a.cand.quality_score)
            .then(a.cand.address.cmp(&b.cand.address))
    });

    let mut out = Vec::new();
    for hit in raw_hits {
        if hit.z_end > occupied.len() || occupied[hit.hdr_start..hit.z_end].iter().any(|&b| b) {
            continue;
        }
        mark_range_occupied(occupied, hit.hdr_start, hit.z_end);
        out.push(hit.cand);
    }
    out
}

