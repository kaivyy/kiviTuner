//! 16-bit-aware structural pre-filter for Blind V2 calibration range discovery.
//!
//! Legacy `analyze_rom_blocks` prunes 4 KiB blocks whenever 8-bit entropy > 6.95 and raw byte delta > 85.0.
//! High-entropy 16-bit LE/BE calibration tables commonly alternate smoothly in high-order bytes while varying rapidly
//! in low-order bytes, causing false byte-delta pruning. Here we use finer 512 B blocks and only classify a dense
//! high-entropy block as machine code when BOTH LE and BE 16-bit adjacent word deltas exceed noise-like thresholds.

const BLOCK_SIZE: usize = 512;

fn block_word_mean_delta(chunk: &[u8], little_endian: bool) -> f64 {
    let (word_chunks, _) = chunk.as_chunks::<2>();
    let mut words = word_chunks.iter();
    let Some(&first_b) = words.next() else {
        return 0.0;
    };
    let read_w = |b: [u8; 2]| -> i32 {
        if little_endian {
            u16::from_le_bytes(b) as i32
        } else {
            u16::from_be_bytes(b) as i32
        }
    };
    let mut prev = read_w(first_b);
    let mut sum_d = 0u64;
    let mut pairs = 0usize;
    for &b in words {
        let cur = read_w(b);
        sum_d += cur.abs_diff(prev) as u64;
        prev = cur;
        pairs += 1;
    }
    if pairs == 0 {
        0.0
    } else {
        sum_d as f64 / pairs as f64
    }
}

/// Detailed block-level structural metrics for a 512 B ROM window.
#[derive(Debug, Clone, PartialEq)]
pub struct RomBlockStats {
    pub offset: usize,
    pub size: usize,
    pub entropy: f64,
    pub mean_delta_u8: f64,
    pub mean_delta_u16_le: f64,
    pub mean_delta_u16_be: f64,
    pub dominant_byte: u8,
    pub dominant_fraction: f64,
    pub is_blank: bool,
    pub is_machine_code: bool,
    pub is_encrypted: bool,
    pub should_prune: bool,
}

/// Evaluates 512 B block metrics shared between Blind V2 prefiltering and visual ROM memory mapping.
pub fn classify_rom_block_stats(offset: usize, chunk: &[u8]) -> RomBlockStats {
    let n = chunk.len();
    if n == 0 {
        return RomBlockStats {
            offset,
            size: 0,
            entropy: 0.0,
            mean_delta_u8: 0.0,
            mean_delta_u16_le: 0.0,
            mean_delta_u16_be: 0.0,
            dominant_byte: 0xFF,
            dominant_fraction: 1.0,
            is_blank: true,
            is_machine_code: false,
            is_encrypted: false,
            should_prune: true,
        };
    }

    let mut counts = [0u16; 256];
    let mut max_c = 0u16;
    let mut dom_b = 0u8;
    for &b in chunk {
        let idx = b as usize;
        counts[idx] += 1;
        if counts[idx] > max_c {
            max_c = counts[idx];
            dom_b = b;
        }
    }

    let len_f = n as f64;
    let dominant_fraction = (max_c as f64) / len_f;
    let is_blank_filler = (max_c as usize) * 100 > n * 92;

    let mut ent = 0.0f64;
    for &c in &counts {
        if c > 0 {
            let p = c as f64 / len_f;
            ent -= p * p.log2();
        }
    }
    let low_entropy_blank = ent < 0.75;
    let is_blank = is_blank_filler || low_entropy_blank;

    let mean_delta_u8 = if n > 1 {
        let mut sum_d8 = 0u64;
        for j in 0..n - 1 {
            sum_d8 += chunk[j + 1].abs_diff(chunk[j]) as u64;
        }
        sum_d8 as f64 / (n - 1) as f64
    } else {
        0.0
    };
    let mean_delta_u16_le = block_word_mean_delta(chunk, true);
    let mean_delta_u16_be = block_word_mean_delta(chunk, false);

    let is_encrypted = ent >= 7.48
        && mean_delta_u8 >= 78.0
        && mean_delta_u16_le >= 16_000.0
        && mean_delta_u16_be >= 16_000.0;
    let is_machine_code = !is_encrypted
        && ent > 6.95
        && mean_delta_u8 > 72.0
        && mean_delta_u16_le > 6500.0
        && mean_delta_u16_be > 6500.0;

    RomBlockStats {
        offset,
        size: n,
        entropy: ent,
        mean_delta_u8,
        mean_delta_u16_le,
        mean_delta_u16_be,
        dominant_byte: dom_b,
        dominant_fraction,
        is_blank,
        is_machine_code,
        is_encrypted,
        should_prune: is_blank || is_machine_code || is_encrypted,
    }
}

/// Classifies all fixed-size blocks across `rom` using the 16-bit-aware structural analyzer.
pub fn classify_rom_blocks_v2(rom: &[u8], block_size: usize) -> Vec<RomBlockStats> {
    let step = block_size.max(64);
    let mut out = Vec::with_capacity(rom.len().div_ceil(step));
    let mut s = 0usize;
    while s < rom.len() {
        let e = (s + step).min(rom.len());
        out.push(classify_rom_block_stats(s, &rom[s..e]));
        s = e;
    }
    out
}

fn should_prune_v2(chunk: &[u8]) -> bool {
    let n = chunk.len();
    if n == 0 {
        return true;
    }
    let mut counts = [0u16; 256];
    let mut max_c = 0u16;
    for &b in chunk {
        let idx = b as usize;
        counts[idx] += 1;
        if counts[idx] > max_c {
            max_c = counts[idx];
        }
    }
    if (max_c as usize) * 100 > n * 92 {
        return true;
    }
    classify_rom_block_stats(0, chunk).should_prune
}

/// Returns coalesced non-pruned calibration byte ranges `[start, end)` using 512 B 16-bit-aware blocks.
pub(super) fn calibration_ranges_v2(rom: &[u8]) -> Vec<(usize, usize)> {
    calibration_ranges_v2_public(rom)
}

/// Public 512 B 16-bit-aware calibration range detector shared with `code_xref` and `rom_memory_map`.
pub fn calibration_ranges_v2_public(rom: &[u8]) -> Vec<(usize, usize)> {
    use rayon::prelude::*;

    if rom.len() < 1024 {
        return if rom.is_empty() {
            Vec::new()
        } else {
            vec![(0, rom.len())]
        };
    }

    let pruned: Vec<bool> = if rom.len() >= 128 * 1024 {
        rom.par_chunks(BLOCK_SIZE).map(should_prune_v2).collect()
    } else {
        rom.chunks(BLOCK_SIZE).map(should_prune_v2).collect()
    };

    let mut kept = Vec::new();
    let mut in_run = false;
    let mut run_start = 0usize;

    for (i, &prune) in pruned.iter().enumerate() {
        let s = i * BLOCK_SIZE;
        if prune {
            if in_run {
                in_run = false;
                kept.push((run_start, s));
            }
        } else if !in_run {
            in_run = true;
            run_start = s;
        }
    }
    if in_run {
        kept.push((run_start, rom.len()));
    }
    kept
}
