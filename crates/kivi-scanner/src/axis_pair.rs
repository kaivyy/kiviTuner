//! Blind axis pairing heuristics for Zero-XDF discovered tables (`pair_axes`).

use crate::zero_xdf_scan::{DiscoveredAxis, DiscoveredFullTable, Endianness, MapDataBits, is_monotonic};

fn min_max_pair(vals: &[f64]) -> Option<(f64, f64)> {
    let first = *vals.first()?;
    let last = *vals.last()?;
    Some(if first < last { (first, last) } else { (last, first) })
}

fn read_u16_vec(slice: &[u8], be: bool) -> Vec<f64> {
    slice
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| {
            if be {
                u16::from_be_bytes(*c) as f64
            } else {
                u16::from_le_bytes(*c) as f64
            }
        })
        .collect()
}

fn read_ptr24(rom: &[u8], off: usize, be: bool) -> Option<usize> {
    let b: [u8; 4] = rom.get(off..off + 4)?.try_into().ok()?;
    let raw = if be {
        u32::from_be_bytes(b)
    } else {
        u32::from_le_bytes(b)
    };
    Some((raw & 0x00FF_FFFF) as usize)
}

/// Attempts Strategy A (pointer descriptor), Strategy B (contiguous Bosch/Denso),
/// Strategy D (Keihin/Denso proximity pool), and Strategy C (calibration bank) axis pairing.
pub fn pair_axes(rom: &[u8], table: &mut DiscoveredFullTable) {
    let rows = table.rows;
    let cols = table.cols;
    let z_addr = table.z_address;
    let rom_len = rom.len();
    let is_be_table = matches!(
        table.data_format,
        MapDataBits::Bits16(Endianness::BigEndian) | MapDataBits::Bits32(Endianness::BigEndian)
    );

    // Strategy A: Denso / Hitachi 32-bit pointer descriptor scan
    let z_target_le = (z_addr as u32).to_le_bytes();
    let z_target_be = (z_addr as u32).to_be_bytes();
    let search_start = (z_addr.saturating_sub(65536) / 4) * 4;
    let search_end = (z_addr + 65536).min(rom_len.saturating_sub(12));
    let tbl_len = rows.saturating_mul(cols).saturating_mul(2);
    let tbl_end = z_addr.saturating_add(tbl_len);

    for i in (search_start..search_end).step_by(4) {
        if i >= 8 && (rom[i..i + 4] == z_target_le || rom[i..i + 4] == z_target_be) {
            let be = rom[i..i + 4] == z_target_be;
            let Some(x_ptr) = read_ptr24(rom, i - 8, be) else { continue; };
            let Some(y_ptr) = read_ptr24(rom, i - 4, be) else { continue; };
            let x_end = x_ptr.saturating_add(cols.saturating_mul(2));
            let y_end = y_ptr.saturating_add(rows.saturating_mul(2));
            if x_end <= rom_len
                && y_end <= rom_len
                && !(x_ptr < tbl_end && x_end > z_addr)
                && !(y_ptr < tbl_end && y_end > z_addr)
            {
                let x_vals = read_u16_vec(&rom[x_ptr..x_end], be);
                let y_vals = read_u16_vec(&rom[y_ptr..y_end], be);
                if is_monotonic(&x_vals) && is_monotonic(&y_vals) {
                    if let (Some((x_lo, x_hi)), Some((y_lo, y_hi))) =
                        (min_max_pair(&x_vals), min_max_pair(&y_vals))
                    {
                        let end_kind = if be { Endianness::BigEndian } else { Endianness::LittleEndian };
                        let x_unit = if (4000.0..=45000.0).contains(&x_hi) {
                            "Engine Speed (RPM)"
                        } else if (!be && x_hi > 35000.0) || (be && x_hi <= 20000.0) {
                            "Throttle Position / TPS (%)"
                        } else if x_hi >= 30000.0 && (7000.0..=8500.0).contains(&x_lo) || (be && x_hi > 20000.0) {
                            "Manifold Pressure / Vacuum (kPa)"
                        } else {
                            "Throttle / Load Axis"
                        };
                        let y_unit = if (4000.0..=45000.0).contains(&y_hi) {
                            "Engine Speed (RPM)"
                        } else if (!be && y_hi > 35000.0) || (be && y_hi <= 20000.0 && y_hi < 4000.0) {
                            "Throttle Position / TPS (%)"
                        } else if (y_hi >= 30000.0 && (7000.0..=8500.0).contains(&y_lo)) || (be && y_hi > 20000.0) {
                            "Manifold Pressure / Vacuum (kPa)"
                        } else {
                            "Engine Speed / Row Axis"
                        };
                        table.x_axis = Some(DiscoveredAxis {
                            address: x_ptr,
                            points_count: cols,
                            is_16bit: true,
                            endianness: end_kind,
                            estimated_unit: x_unit.to_string(),
                            min_val: x_lo,
                            max_val: x_hi,
                            values: x_vals,
                        });
                        table.y_axis = Some(DiscoveredAxis {
                            address: y_ptr,
                            points_count: rows,
                            is_16bit: true,
                            endianness: end_kind,
                            estimated_unit: y_unit.to_string(),
                            min_val: y_lo,
                            max_val: y_hi,
                            values: y_vals,
                        });
                        table.confidence_score = 0.99;
                        return;
                    }
                }
            }
        }
    }

    // Strategy B: Contiguous axes layout [Y][X][Z] or [X][Y][Z]
    let x_size_bytes = cols.saturating_mul(2);
    let y_size_bytes = rows.saturating_mul(2);
    if z_addr >= x_size_bytes + y_size_bytes && z_addr <= rom_len {
        for &test_be in &[is_be_table, !is_be_table] {
            let end_kind = if test_be { Endianness::BigEndian } else { Endianness::LittleEndian };
            let patterns = [
                (z_addr - x_size_bytes, z_addr - x_size_bytes - y_size_bytes, true),
                (z_addr - x_size_bytes - y_size_bytes, z_addr - y_size_bytes, false),
            ];
            for (x_cand, y_cand, p1) in patterns {
                let x_vals = read_u16_vec(&rom[x_cand..x_cand + x_size_bytes], test_be);
                let y_vals = read_u16_vec(&rom[y_cand..y_cand + y_size_bytes], test_be);
                if is_monotonic(&x_vals) && is_monotonic(&y_vals) {
                    if let (Some((x_lo, x_hi)), Some((y_lo, y_hi))) =
                        (min_max_pair(&x_vals), min_max_pair(&y_vals))
                    {
                        table.x_axis = Some(DiscoveredAxis {
                            address: x_cand,
                            points_count: cols,
                            is_16bit: true,
                            endianness: end_kind,
                            estimated_unit: if x_hi >= 4000.0 {
                                "Engine Speed (RPM)"
                            } else if p1 {
                                "Relative Engine Load (% / mbar)"
                            } else {
                                "Throttle / Load (%)"
                            }
                            .to_string(),
                            min_val: x_lo,
                            max_val: x_hi,
                            values: x_vals,
                        });
                        table.y_axis = Some(DiscoveredAxis {
                            address: y_cand,
                            points_count: rows,
                            is_16bit: true,
                            endianness: end_kind,
                            estimated_unit: if y_hi >= 4000.0 {
                                "Engine Speed (RPM)"
                            } else {
                                "Throttle / Load (%)"
                            }
                            .to_string(),
                            min_val: y_lo,
                            max_val: y_hi,
                            values: y_vals,
                        });
                        table.confidence_score = 0.98;
                        return;
                    }
                }
            }
        }
    }

    // Strategy D: Keihin / Denso shared proximity axis pool
    if table.x_axis.is_none() || table.y_axis.is_none() {
        let elem_size = match table.data_format {
            MapDataBits::Bits8 => 1,
            _ => 2,
        };
        let raw_size = rows.saturating_mul(cols).saturating_mul(elem_size);
        let step_aligned = (raw_size + 3) & !3;
        let search_start = (z_addr.saturating_sub(65536) / 4) * 4;
        let z_target = if is_be_table { z_target_be } else { z_target_le };
        let pool_end = z_addr.min(rom_len.saturating_sub(4));

        for i in (search_start..pool_end).step_by(4) {
            if rom[i..i + 4] != z_target {
                continue;
            }
            let mut s = i;
            while s >= 4 {
                let (Some(prev), Some(curr)) =
                    (read_ptr24(rom, s - 4, is_be_table), read_ptr24(rom, s, is_be_table))
                else {
                    break;
                };
                let diff = curr.saturating_sub(prev);
                if diff > 0
                    && step_aligned > 0
                    && (diff == raw_size || diff == step_aligned || diff % step_aligned == 0)
                    && prev >= 0x1000
                {
                    s -= 4;
                } else {
                    break;
                }
            }
            let Some(first_table) = read_ptr24(rom, s, is_be_table) else { continue; };

            let mut e = i;
            while e + 4 <= rom_len {
                let Some(curr) = read_ptr24(rom, e, is_be_table) else { break; };
                let nxt = read_ptr24(rom, e + 4, is_be_table).unwrap_or(0);
                let diff = nxt.saturating_sub(curr);
                if diff > 0
                    && step_aligned > 0
                    && (diff == raw_size || diff == step_aligned || diff % step_aligned == 0)
                    && nxt < rom_len
                {
                    e += 4;
                } else {
                    e += 4;
                    break;
                }
            }
            let pool_start = e;
            let y_cands = [
                first_table.saturating_sub(y_size_bytes),
                first_table.saturating_sub(y_size_bytes + 2),
                first_table.saturating_sub(y_size_bytes + 4),
            ];
            for y_cand in y_cands {
                if y_cand >= pool_start && y_cand + y_size_bytes <= first_table.min(rom_len) {
                    let y_vals = read_u16_vec(&rom[y_cand..y_cand + y_size_bytes], is_be_table);
                    if !is_monotonic(&y_vals) {
                        continue;
                    }
                    let Some((y_lo, y_hi)) = min_max_pair(&y_vals) else { continue; };
                    if !((4000.0..=20000.0).contains(&y_hi) && (y_hi - y_lo) >= 2000.0) {
                        continue;
                    }
                    let x_cands = [
                        y_cand.saturating_sub(x_size_bytes),
                        y_cand.saturating_sub(x_size_bytes + 2),
                        pool_start,
                    ];
                    for x_cand in x_cands {
                        if x_cand >= pool_start && x_cand + x_size_bytes <= y_cand {
                            let x_vals = read_u16_vec(&rom[x_cand..x_cand + x_size_bytes], is_be_table);
                            if !is_monotonic(&x_vals) {
                                continue;
                            }
                            let Some((x_lo, x_hi)) = min_max_pair(&x_vals) else { continue; };
                            if x_hi <= 4000.0 && (x_hi - x_lo) >= 50.0 {
                                let end_kind = if is_be_table {
                                    Endianness::BigEndian
                                } else {
                                    Endianness::LittleEndian
                                };
                                table.x_axis = Some(DiscoveredAxis {
                                    address: x_cand,
                                    points_count: cols,
                                    is_16bit: true,
                                    endianness: end_kind,
                                    estimated_unit: if x_cand == pool_start {
                                        "Throttle Position / TPS (%)"
                                    } else {
                                        "Manifold Pressure / Vacuum (kPa)"
                                    }
                                    .to_string(),
                                    min_val: x_lo,
                                    max_val: x_hi,
                                    values: x_vals,
                                });
                                table.y_axis = Some(DiscoveredAxis {
                                    address: y_cand,
                                    points_count: rows,
                                    is_16bit: true,
                                    endianness: end_kind,
                                    estimated_unit: "Engine Speed (RPM)".to_string(),
                                    min_val: y_lo,
                                    max_val: y_hi,
                                    values: y_vals,
                                });
                                table.confidence_score = 0.96;
                                return;
                            }
                        }
                    }
                }
            }
        }
    }

    // Strategy C: Calibration bank monotonic axis search
    if table.x_axis.is_none() || table.y_axis.is_none() {
        let bank_start = z_addr.saturating_sub(4096);
        let bank_end = (z_addr + 4096).min(rom_len);
        let is_be = matches!(
            table.data_format,
            MapDataBits::Bits16(Endianness::BigEndian) | MapDataBits::Bits32(Endianness::BigEndian)
        );
        let end_kind = if is_be { Endianness::BigEndian } else { Endianness::LittleEndian };
        let elem_sz = if matches!(table.data_format, MapDataBits::Bits8) { 1 } else { 2 };
        let tbl_end_c = z_addr.saturating_add(rows.saturating_mul(cols).saturating_mul(elem_sz));
        let mut matched_x: Option<DiscoveredAxis> = None;
        let mut matched_y: Option<DiscoveredAxis> = None;

        for off in (bank_start..bank_end).step_by(2) {
            if off < tbl_end_c && off + x_size_bytes > z_addr {
                continue;
            }
            if matched_x.is_none() && off + x_size_bytes <= rom_len {
                let vals = read_u16_vec(&rom[off..off + x_size_bytes], is_be);
                if is_monotonic(&vals) {
                    if let Some((lo, hi)) = min_max_pair(&vals) {
                        if ((400.0..=10000.0).contains(&hi) && (hi - lo) >= 500.0) || (50.0..=500.0).contains(&hi) {
                            matched_x = Some(DiscoveredAxis {
                                address: off,
                                points_count: cols,
                                is_16bit: true,
                                endianness: end_kind,
                                estimated_unit: if hi >= 400.0 {
                                    "Engine Speed (RPM)"
                                } else {
                                    "Relative Load (%)"
                                }
                                .to_string(),
                                min_val: lo,
                                max_val: hi,
                                values: vals,
                            });
                        }
                    }
                }
            }
            if matched_y.is_none() && off + y_size_bytes <= rom_len && !(off < tbl_end_c && off + y_size_bytes > z_addr) {
                let vals = read_u16_vec(&rom[off..off + y_size_bytes], is_be);
                if is_monotonic(&vals) {
                    if let Some((lo, hi)) = min_max_pair(&vals) {
                        if ((500.0..=45000.0).contains(&hi) && (hi - lo) >= 500.0) || (50.0..=500.0).contains(&hi) {
                            matched_y = Some(DiscoveredAxis {
                                address: off,
                                points_count: rows,
                                is_16bit: true,
                                endianness: end_kind,
                                estimated_unit: if hi >= 5000.0 {
                                    "Engine Load / Pressure (kPa/mbar)"
                                } else {
                                    "Engine Speed (RPM)"
                                }
                                .to_string(),
                                min_val: lo,
                                max_val: hi,
                                values: vals,
                            });
                        }
                    }
                }
            }
            if matched_x.is_some() && matched_y.is_some() {
                break;
            }
        }
        if table.x_axis.is_none() && matched_x.is_some() {
            table.x_axis = matched_x;
        }
        if table.y_axis.is_none() && matched_y.is_some() {
            table.y_axis = matched_y;
        }
    }
}
