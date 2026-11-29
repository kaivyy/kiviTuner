//! Wave 3.3 P2.3: Finite-difference surface descriptors (`regularity` family).
//!
//! Strictly implements the disambiguated operators from
//! `research/wave-3.3/WAVE-3.3-P2.3-SYNTHETIC-DESIGN-SPEC.md`:
//! - `canonical_smoothness`: matches [`crate::scan_metrics::smoothness`] (no factor of 2).
//! - `grad_*`: normalized `L2` gradient magnitude `||(Δx, Δy)||`.
//! - `laplacian_energy`: 5-point discrete Laplacian curvature energy.
//! - `delta_xy_ratio`: mixed second difference `Δxy` — **descriptor only, never a gate**.

use serde::{Deserialize, Serialize};

/// Regularity and separability descriptors for a 2-D matrix (`rows >= 2, cols >= 2`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct P23Descriptors {
    /// `(mean|Δx| + mean|Δy|) / (σ + 1e-5)` — identical to `scan_metrics::smoothness`.
    pub canonical_smoothness: f64,
    /// Mean normalized gradient magnitude `||(Δx, Δy)||_2 / (σ + 1e-5)`.
    pub grad_mean: f64,
    /// 95th-percentile normalized gradient magnitude.
    pub grad_p95: f64,
    /// Max normalized gradient magnitude.
    pub grad_max: f64,
    /// Normalized 5-point discrete Laplacian curvature (`0.0` when `< 3x3` or affine plane).
    pub laplacian_energy: f64,
    /// Normalized mixed second difference `|Δxy| / (σ + 1e-5)`. Descriptor only, never a gate.
    pub delta_xy_ratio: f64,
}

/// Computes all P2.3 finite-difference descriptors directly from a contiguous row-major slice
/// (`vals.len() == rows * cols`) without nested per-row `Vec<f64>` allocations.
pub fn compute_p23_descriptors_flat(
    vals: &[f64],
    rows: usize,
    cols: usize,
    grads_scratch: &mut Vec<f64>,
) -> Option<P23Descriptors> {
    if rows < 2 || cols < 2 || vals.len() != rows * cols {
        return None;
    }

    let n = vals.len() as f64;
    let sum: f64 = vals.iter().sum();
    let mean = sum / n;
    let var: f64 = vals.iter().map(|&v| (v - mean) * (v - mean)).sum::<f64>() / n;
    let denom = var.sqrt() + 1e-5;

    let mut dx_sum = 0.0;
    let mut dy_sum = 0.0;
    for r in 0..rows {
        let row = &vals[r * cols..(r + 1) * cols];
        for c in 0..cols - 1 {
            dx_sum += (row[c + 1] - row[c]).abs();
        }
    }
    for r in 0..rows - 1 {
        let r0 = &vals[r * cols..(r + 1) * cols];
        let r1 = &vals[(r + 1) * cols..(r + 2) * cols];
        for c in 0..cols {
            dy_sum += (r1[c] - r0[c]).abs();
        }
    }
    let dx_mean = dx_sum / ((rows * (cols - 1)) as f64);
    let dy_mean = dy_sum / (((rows - 1) * cols) as f64);
    let canonical_smoothness = (dx_mean + dy_mean) / denom;

    grads_scratch.clear();
    let pair_cap = (rows - 1) * (cols - 1);
    if grads_scratch.capacity() < pair_cap {
        grads_scratch.reserve(pair_cap - grads_scratch.capacity());
    }
    let mut dxy_sum = 0.0;
    for r in 0..rows - 1 {
        let r0 = &vals[r * cols..(r + 1) * cols];
        let r1 = &vals[(r + 1) * cols..(r + 2) * cols];
        for c in 0..cols - 1 {
            let dx = r0[c + 1] - r0[c];
            let dy = r1[c] - r0[c];
            grads_scratch.push((dx * dx + dy * dy).sqrt() / denom);
            let dxy = (r1[c + 1] - r1[c]) - dx;
            dxy_sum += dxy.abs();
        }
    }
    let pair_count = grads_scratch.len() as f64;
    let grad_mean = grads_scratch.iter().sum::<f64>() / pair_count;
    let delta_xy_ratio = (dxy_sum / pair_count) / denom;

    grads_scratch.sort_by(|a, b| a.total_cmp(b));
    let grad_max = *grads_scratch.last().unwrap_or(&0.0);
    let p95_idx = ((grads_scratch.len() as f64 * 0.95).ceil() as usize)
        .saturating_sub(1)
        .min(grads_scratch.len() - 1);
    let grad_p95 = grads_scratch[p95_idx];

    let laplacian_energy = if rows >= 3 && cols >= 3 {
        let mut lap_sum = 0.0;
        let interior = ((rows - 2) * (cols - 2)) as f64;
        for r in 1..rows - 1 {
            let prev = &vals[(r - 1) * cols..r * cols];
            let curr = &vals[r * cols..(r + 1) * cols];
            let next = &vals[(r + 1) * cols..(r + 2) * cols];
            for c in 1..cols - 1 {
                let lap = curr[c + 1] + curr[c - 1] + next[c] + prev[c] - 4.0 * curr[c];
                lap_sum += lap.abs();
            }
        }
        (lap_sum / interior) / denom
    } else {
        0.0
    };

    Some(P23Descriptors {
        canonical_smoothness,
        grad_mean,
        grad_p95,
        grad_max,
        laplacian_energy,
        delta_xy_ratio,
    })
}

/// Computes all P2.3 finite-difference descriptors on a rectangular 2-D matrix.
///
/// Returns `None` if `rows < 2`, `cols < 2`, or any row length mismatches `cols`.
pub fn compute_p23_descriptors(grid: &[Vec<f64>]) -> Option<P23Descriptors> {
    let rows = grid.len();
    if rows < 2 {
        return None;
    }
    let cols = grid[0].len();
    if cols < 2 || grid.iter().any(|r| r.len() != cols) {
        return None;
    }

    let mut flat = Vec::with_capacity(rows * cols);
    for row in grid {
        flat.extend_from_slice(row);
    }
    let mut scratch = Vec::new();
    compute_p23_descriptors_flat(&flat, rows, cols, &mut scratch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_smoothness_matches_scan_metrics_without_factor_of_two() {
        let grid: Vec<Vec<f64>> = (0..8)
            .map(|r| (0..8).map(|c| 100.0 + (r * 30 + c * 15) as f64).collect())
            .collect();
        let d = compute_p23_descriptors(&grid).expect("descriptors");
        assert!((d.canonical_smoothness - crate::scan_metrics::smoothness(&grid)).abs() < 1e-12);
        // Planar additive surface has zero discrete Laplacian and zero Δxy.
        assert!(d.laplacian_energy < 1e-9);
        assert!(d.delta_xy_ratio < 1e-9);
    }

    #[test]
    fn delta_xy_distinguishes_additive_vs_multiplicative_as_descriptor() {
        let f = [3.0, 7.0, 11.0, 19.0, 23.0];
        let g = [100.0, 140.0, 190.0, 250.0, 320.0];
        let additive: Vec<Vec<f64>> = f
            .iter()
            .map(|&fi| g.iter().map(|&gj| fi + gj).collect())
            .collect();
        let multiplicative: Vec<Vec<f64>> = f
            .iter()
            .map(|&fi| g.iter().map(|&gj| fi * gj).collect())
            .collect();

        let da = compute_p23_descriptors(&additive).unwrap();
        let dm = compute_p23_descriptors(&multiplicative).unwrap();
        assert!(da.delta_xy_ratio < 1e-9);
        assert!(dm.delta_xy_ratio > 0.01);
        // Multiplicative real table still has finite bounded canonical smoothness
        // (even though Δxy != 0 and no-factor-of-2 doubles the sum vs the mis-transcribed formula).
        assert!(dm.canonical_smoothness.is_finite() && dm.canonical_smoothness < 1.2);
    }
}
