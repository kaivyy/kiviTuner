//! Deterministic synthetic ROM and calibration-surface generators for the Phase 1D.4 benchmark.
//!
//! Split out of `regression_benchmark.rs` to keep every source file inside the project
//! line budget.

use crate::blind_automap::{BlindAxis, BlindTable, SuggestedScaling};

pub(crate) fn write_ascii(buf: &mut [u8], off: usize, text: &str) {
    let bytes = text.as_bytes();
    if off.saturating_add(bytes.len()) <= buf.len() {
        buf[off..off + bytes.len()].copy_from_slice(bytes);
    }
}

pub(crate) fn write_u16(buf: &mut [u8], off: usize, val: u16, little_endian: bool) {
    let b = if little_endian {
        val.to_le_bytes()
    } else {
        val.to_be_bytes()
    };
    buf[off..off + 2].copy_from_slice(&b);
}

/// Injects valid C166 DPP inits and direct-memory instruction sequences so `detect_mcu_arch`
/// and `analyze_code_xrefs_for_rom` recognize genuine Infineon C166 code independently.
pub(crate) fn inject_c166_code(rom: &mut [u8], start: usize) {
    let mut off = start;
    // Interrupt vector jumps at low flash when placing at 0x0000.
    for i in 0..8 {
        if off + 4 <= rom.len() {
            rom[off] = 0xFA;
            rom[off + 1] = 0x00;
            let dst = (0x0400 + i * 0x10) as u16;
            write_u16(rom, off + 2, dst, true);
            off += 4;
        }
    }
    off = off.max(start + 0x200);
    // 4x DPP initialization sequences (E6 00/01/02/03 xx xx)
    for dpp in 0u8..4 {
        if off + 4 <= rom.len() {
            rom[off] = 0xE6;
            rom[off + 1] = dpp;
            write_u16(rom, off + 2, 0x0004 + dpp as u16, true);
            off += 4;
        }
    }
    // 24x C166 MOV direct memory instructions (F2 Fn lo hi) + EXTP+MOV xref pairs (D7 / F2).
    for i in 0..28 {
        if off + 4 <= rom.len() {
            rom[off] = 0xF2;
            rom[off + 1] = 0xF4;
            write_u16(rom, off + 2, (0x2000 + i * 4) as u16, true);
            off += 4;
        }
    }
}

/// Injects TriCore BMHD header and PFlash 0x8000_xxxx references + RET (00 90) + MOVH.A/ADDI pairs.
pub(crate) fn inject_tricore_code(rom: &mut [u8], start: usize) {
    if start + 12 <= rom.len() {
        // BMHD magic [59 B3 59 00]
        rom[start..start + 4].copy_from_slice(&[0x59, 0xB3, 0x59, 0x00]);
    }
    let mut off = (start + 0x100) & !3;
    for i in 0..24 {
        if off + 8 <= rom.len() {
            // MOVH.A a4, #0x8000 (opcode 0x91, r=4, hi=0x8000) -> 0x4000_8091? Wait:
            // code_xref: (w0 & 0xFF) == 0x91, ((w0 >> 8) & 0xF) == 0, hi = (w0 >> 12) & 0xFFFF, reg = (w0 >> 28) & 0xF
            let w0: u32 = (4 << 28) | (0x8000 << 12) | 0x0091;
            // LD.W d4, [a4]0x100 (op1=0x19, src_reg at bits 12..15 = 4)
            let w1: u32 = (4 << 12) | 0x0019;
            rom[off..off + 4].copy_from_slice(&w0.to_le_bytes());
            rom[off + 4..off + 8].copy_from_slice(&w1.to_le_bytes());
            off += 8;
        }
        if off + 8 <= rom.len() {
            // Raw 32-bit PFlash pointer 0x8000_2000+i*16 + RET (00 90) + NOP (00 00)
            let ptr: u32 = 0x8000_2000 + (i as u32) * 16;
            rom[off..off + 4].copy_from_slice(&ptr.to_le_bytes());
            rom[off + 4] = 0x00;
            rom[off + 5] = 0x90;
            rom[off + 6] = 0x00;
            rom[off + 7] = 0x00;
            off += 8;
        }
    }
}

/// Injects Renesas SuperH BE vector table + `sts.l pr, @-r15` / `rts; nop` + RAM pointers.
pub(crate) fn inject_superh_code(rom: &mut [u8], code_off: usize) {
    if rom.len() >= 16 {
        // SuperH BE reset PC @0 and initial SP @4 (0xFFFF_xx00)
        rom[0..4].copy_from_slice(&(code_off as u32).to_be_bytes());
        rom[4..8].copy_from_slice(&0xFFFF_F000u32.to_be_bytes());
    }
    let mut off = (code_off + 3) & !3;
    for i in 0..16 {
        if off + 12 <= rom.len() {
            // sts.l pr, @-r15 (4F22), nop (0009), rts (000B), nop (0009), 0xFFFF_8xxx pointer
            rom[off..off + 2].copy_from_slice(&0x4F22u16.to_be_bytes());
            rom[off + 2..off + 4].copy_from_slice(&0x4F26u16.to_be_bytes());
            rom[off + 4..off + 6].copy_from_slice(&0x000Bu16.to_be_bytes());
            rom[off + 6..off + 8].copy_from_slice(&0x0009u16.to_be_bytes());
            let ptr: u32 = 0xFFFF_9000 + (i as u32) * 16;
            rom[off + 8..off + 12].copy_from_slice(&ptr.to_be_bytes());
            off += 12;
        }
    }
}

/// Writes an embedded `[X_axis][4B sep][Y_axis][Z_matrix]` smooth 16-bit block aligned to a
/// 512 B boundary so Blind V2/V3 axis-anchored discovery reliably recovers table and axes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn embed_smooth_u16_table_with_axes(
    rom: &mut [u8],
    block_addr: usize,
    rows: usize,
    cols: usize,
    little_endian: bool,
    raw_min: u16,
    raw_max: u16,
    x_first: u16,
    x_last: u16,
    y_first: u16,
    y_last: u16,
) {
    let x_addr = block_addr;
    for c in 0..cols {
        let t = c as f64 / (cols.max(2) - 1) as f64;
        let v = (x_first as f64 + t * (x_last as f64 - x_first as f64)).round() as u16;
        write_u16(rom, x_addr + c * 2, v, little_endian);
    }

    // 4-byte non-monotonic fence prevents ascending/descending axis runs from merging.
    let sep_addr = x_addr + cols * 2;
    if sep_addr + 4 <= rom.len() {
        rom[sep_addr..sep_addr + 4].copy_from_slice(&[0x00, 0xFF, 0x00, 0xFF]);
    }

    let y_addr = sep_addr + 4;
    for r in 0..rows {
        let t = r as f64 / (rows.max(2) - 1) as f64;
        let v = (y_first as f64 + t * (y_last as f64 - y_first as f64)).round() as u16;
        if y_addr + (r + 1) * 2 <= rom.len() {
            write_u16(rom, y_addr + r * 2, v, little_endian);
        }
    }

    let table_addr = y_addr + rows * 2;
    let mid_r = rows / 2;
    let denom_r = (mid_r.max(1)) as f64;
    for r in 0..rows {
        let rt = 1.0 - (r as isize - mid_r as isize).unsigned_abs() as f64 / denom_r;
        let rt = rt.clamp(0.0, 1.0);
        for c in 0..cols {
            let ct = c as f64 / (cols.max(2) - 1) as f64;
            let val = raw_min as f64 + (raw_max as f64 - raw_min as f64) * (0.3 * rt + 0.7 * ct);
            let cell = val.round().clamp(raw_min as f64, raw_max as f64) as u16;
            if table_addr + (r * cols + c + 1) * 2 <= rom.len() {
                write_u16(rom, table_addr + (r * cols + c) * 2, cell, little_endian);
            }
        }
    }
}

/// Builds a standalone synthetic `BlindTable` directly matching calibration shape & axis specs.
#[allow(clippy::too_many_arguments)]
pub(crate) fn synthetic_probe_table(
    label: &str,
    address: usize,
    rows: usize,
    cols: usize,
    cell_bits: u16,
    little_endian: bool,
    raw_min: f64,
    raw_max: f64,
    x_first: f64,
    x_last: f64,
    y_first: f64,
    y_last: f64,
    peak_right_edge: bool,
) -> BlindTable {
    let mut matrix = vec![vec![0.0f64; cols]; rows];
    let mid_r = rows / 2;
    for (r, row) in matrix.iter_mut().enumerate() {
        let ry = if peak_right_edge {
            1.0 - (r as isize - mid_r as isize).unsigned_abs() as f64 / (rows.max(2) as f64 * 0.6)
        } else {
            r as f64 / (rows.max(2) - 1) as f64
        }
        .clamp(0.0, 1.0);
        for (c, cell) in row.iter_mut().enumerate() {
            let cx = c as f64 / (cols.max(2) - 1) as f64;
            let frac = (0.3 * ry + 0.7 * cx).clamp(0.0, 1.0);
            *cell = raw_min + (raw_max - raw_min) * frac;
        }
    }
    if let Some(last) = matrix.get_mut(if peak_right_edge { mid_r } else { rows - 1 }) {
        if let Some(c) = last.get_mut(cols - 1) {
            *c = raw_max;
        }
    }
    matrix[0][0] = raw_min;

    let x_vals: Vec<f64> = (0..cols)
        .map(|i| {
            let t = i as f64 / (cols.max(2) - 1) as f64;
            x_first + t * (x_last - x_first)
        })
        .collect();
    let y_vals: Vec<f64> = (0..rows)
        .map(|i| {
            let t = i as f64 / (rows.max(2) - 1) as f64;
            y_first + t * (y_last - y_first)
        })
        .collect();

    BlindTable {
        address,
        rows,
        cols,
        cell_bits,
        little_endian,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        raw_min,
        raw_max,
        matrix,
        x_axis: Some(BlindAxis {
            address: address.saturating_sub(cols * (cell_bits as usize / 8).max(1)),
            points: cols,
            is_16bit: cell_bits >= 16,
            little_endian,
            values: x_vals,
            suggested_name: String::new(),
            suggested_unit: String::new(),
            suggested_equation: String::new(),
            suggested_decimals: 0,
            suggested_values: Vec::new(),
        }),
        y_axis: Some(BlindAxis {
            address: address + rows * cols * (cell_bits as usize / 8).max(1),
            points: rows,
            is_16bit: cell_bits >= 16,
            little_endian,
            values: y_vals,
            suggested_name: String::new(),
            suggested_unit: String::new(),
            suggested_equation: String::new(),
            suggested_decimals: 0,
            suggested_values: Vec::new(),
        }),
        suggested_scaling: SuggestedScaling {
            equation: "X".to_string(),
            unit: "raw".to_string(),
            decimals: 0,
            rationale: "synthetic benchmark probe".to_string(),
        },
        label: label.to_string(),
        is_signed: false,
        is_float: false,
        is_curve: rows == 1,
        detector_source: "synthetic_benchmark".to_string(),
        is_flat: false,
        quality_score: 0.92,
    }
}

/// Finalizes a synthetic Honda Shindengen ROM with `5A5A5A5A` trailer, optional write/recovery key,
/// and compensated zero-sum 32-bit LE checksum.
pub(crate) fn finalize_shindengen_rom(
    size: usize,
    platform_tag: &str,
    part_num: &str,
    with_keysig: bool,
    with_recovery: bool,
) -> Vec<u8> {
    let mut rom = vec![0xFFu8; size];
    write_ascii(&mut rom, 0x20, part_num);
    write_ascii(&mut rom, 0x100, platform_tag);
    if with_keysig {
        rom[0x300..0x307].copy_from_slice(&[0x11, 0x12, 0x13, 0x14, 0x15, 0x15, 0x17]);
    }
    if with_recovery {
        rom[0x320..0x326].copy_from_slice(&[0x91, 0x91, 0x0D, 0x00, 0x9E, 0x8D]);
    }
    rom[size - 4..size].copy_from_slice(&[0x5A, 0x5A, 0x5A, 0x5A]);
    let fix_off = size - 8;
    rom[fix_off..fix_off + 4].copy_from_slice(&[0, 0, 0, 0]);
    let sum = rom
        .as_chunks::<4>()
        .0
        .iter()
        .fold(0u32, |acc, c| acc.wrapping_add(u32::from_le_bytes(*c)));
    let patch = 0u32.wrapping_sub(sum);
    rom[fix_off..fix_off + 4].copy_from_slice(&patch.to_le_bytes());
    rom
}

/// Finalizes a synthetic Honda Keihin ROM (`K61` 256K or `K64` 1M) with structural trailer & 8-bit sum == 0.
pub(crate) fn finalize_keihin_rom(size: usize, cal_id: &str, part_num: &str, aa_trailer_mode: bool) -> Vec<u8> {
    let mut rom = vec![0xFFu8; size];
    if aa_trailer_mode {
        // K64 512K active trailer @ 0x7FFFC (mirrors real 1 MiB CBR250RR structure)
        write_ascii(&mut rom, 0x120, part_num);
        rom[0x2000] = 0x00;
        write_ascii(&mut rom, 0x2001, cal_id);
        rom[0x2001 + cal_id.len()] = 0x00;
        let t_end = if size == 0x10_0000 { 0x8_0000 } else { size };
        rom[t_end - 16..t_end - 8].fill(0xFF);
        rom[t_end - 7..t_end - 4].fill(0xFF);
        rom[t_end - 4..t_end].copy_from_slice(&[0xAA, 0xAA, 0xAA, 0xAA]);
    } else {
        // K61 256K [00 5A 00 5A] header + cal ID + 8-bit sum == 0
        rom[0..4].copy_from_slice(&[0x00, 0x5A, 0x00, 0x5A]);
        write_ascii(&mut rom, 0x120, part_num);
        let cal_off = 0x3D16C.min(size - 16);
        rom[cal_off - 1] = b' ';
        write_ascii(&mut rom, cal_off, cal_id);
        rom[cal_off + cal_id.len()] = b' ';
        let fix_off = size - 8;
        let sum: u8 = rom
            .iter()
            .enumerate()
            .filter(|&(i, _)| i != fix_off)
            .fold(0u8, |a, (_, &b)| a.wrapping_add(b));
        rom[fix_off] = 0u8.wrapping_sub(sum);
    }
    rom
}

// ---------------------------------------------------------------------------
// Cross-Family & Cross-Generation Adversarial Probe Bank
// ---------------------------------------------------------------------------

pub(crate) struct AdversarialProbe {
    pub(crate) id: &'static str,
    pub(crate) table: BlindTable,
}

pub(crate) fn adversarial_probe_bank() -> Vec<AdversarialProbe> {
    vec![
        AdversarialProbe {
            id: "probe_suzuki_32990_iap",
            table: synthetic_probe_table(
                "Probe_32990_IAP",
                0x80000,
                50,
                30,
                16,
                true,
                420.0,
                4200.0,
                40000.0,
                8000.0,
                1000.0,
                41000.0,
                true,
            ),
        },
        AdversarialProbe {
            id: "probe_suzuki_32990_tps",
            table: synthetic_probe_table(
                "Probe_32990_TPS",
                0x90000,
                50,
                26,
                16,
                true,
                420.0,
                4200.0,
                500.0,
                42000.0,
                1000.0,
                41000.0,
                true,
            ),
        },
        AdversarialProbe {
            id: "probe_suzuki_32920_spark_36x24",
            table: synthetic_probe_table(
                "Probe_32920_Spark",
                0x20000,
                36,
                24,
                16,
                false,
                1.0,
                20000.0,
                500.0,
                40000.0,
                500.0,
                40000.0,
                true,
            ),
        },
        AdversarialProbe {
            id: "probe_bmw_ms43_lambda_8x8",
            table: synthetic_probe_table(
                "Probe_MS43_Lambda",
                0x60000,
                8,
                8,
                16,
                true,
                500.0,
                12000.0,
                500.0,
                6500.0,
                500.0,
                6500.0,
                false,
            ),
        },
        AdversarialProbe {
            id: "probe_vag_me7_spark_16x12",
            table: synthetic_probe_table(
                "Probe_ME7_Spark",
                0x14000,
                16,
                12,
                8,
                true,
                5.0,
                55.0,
                400.0,
                6500.0,
                100.0,
                2500.0,
                true,
            ),
        },
        AdversarialProbe {
            id: "probe_vag_edc17_boost_12x12",
            table: synthetic_probe_table(
                "Probe_EDC17_Boost",
                0x120000,
                12,
                12,
                16,
                true,
                900.0,
                2600.0,
                1000.0,
                4800.0,
                5.0,
                90.0,
                true,
            ),
        },
    ]
}
