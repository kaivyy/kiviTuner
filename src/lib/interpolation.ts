/**
 * 2D Matrix Interpolation and Adjustment Library for ECU Calibration
 */

/** Clamp rectangle selection bounds to matrix dimensions; returns null when out of range. */
function clampBounds(
  matrix: number[][],
  minR: number,
  maxR: number,
  minC: number,
  maxC: number
): { r1: number; r2: number; c1: number; c2: number } | null {
  if (!matrix.length || !matrix[0]?.length) return null;
  const loR = Math.min(minR, maxR);
  const hiR = Math.max(minR, maxR);
  const loC = Math.min(minC, maxC);
  const hiC = Math.max(minC, maxC);
  const r1 = Math.max(0, loR);
  const r2 = Math.min(matrix.length - 1, hiR);
  const c1 = Math.max(0, loC);
  const c2 = Math.min(matrix[0].length - 1, hiC);
  if (r1 > r2 || c1 > c2) return null;
  return { r1, r2, c1, c2 };
}

function roundOptional(val: number, decimals?: number): number {
  if (!Number.isFinite(val)) return val;
  const out = decimals !== undefined ? Number(val.toFixed(decimals)) : Number(val.toPrecision(12));
  return out === 0 ? 0 : out;
}

/**
 * Performs 2D Bilinear Interpolation across the specified rectangular bounds of a matrix.
 * Interpolates smoothly using the 4 corner values (v00, v01, v10, v11).
 * If the selection is 1D (single row or single column), it gracefully degenerates to linear interpolation.
 */
export function interpolate2D(
  matrix: number[][],
  minR: number,
  maxR: number,
  minC: number,
  maxC: number
): number[][] {
  if (!matrix.length || !matrix[0]?.length) return matrix;

  const result = matrix.map((row) => [...row]);
  const bounds = clampBounds(matrix, minR, maxR, minC, maxC);
  if (!bounds) return result;
  const { r1, r2, c1, c2 } = bounds;

  if (r1 === r2 && c1 === c2) return result;

  const v00 = matrix[r1][c1];
  const v01 = matrix[r1][c2];
  const v10 = matrix[r2][c1];
  const v11 = matrix[r2][c2];

  for (let r = r1; r <= r2; r++) {
    const tr = r2 === r1 ? 0 : (r - r1) / (r2 - r1);
    for (let c = c1; c <= c2; c++) {
      const tc = c2 === c1 ? 0 : (c - c1) / (c2 - c1);
      const top = v00 * (1 - tc) + v01 * tc;
      const bottom = v10 * (1 - tc) + v11 * tc;
      result[r][c] = top * (1 - tr) + bottom * tr;
    }
  }

  return result;
}

/**
 * Performs Horizontal Linear Interpolation row-by-row across the selected columns.
 * For each row r in [minR, maxR], linearly blends between matrix[r][minC] and matrix[r][maxC].
 */
export function interpolateHorizontal(
  matrix: number[][],
  minR: number,
  maxR: number,
  minC: number,
  maxC: number
): number[][] {
  if (!matrix.length || !matrix[0]?.length) return matrix;

  const result = matrix.map((row) => [...row]);
  const bounds = clampBounds(matrix, minR, maxR, minC, maxC);
  if (!bounds) return result;
  const { r1, r2, c1, c2 } = bounds;

  if (c1 === c2) return result;

  for (let r = r1; r <= r2; r++) {
    const vStart = matrix[r][c1];
    const vEnd = matrix[r][c2];
    for (let c = c1; c <= c2; c++) {
      const tc = (c - c1) / (c2 - c1);
      result[r][c] = vStart * (1 - tc) + vEnd * tc;
    }
  }

  return result;
}

/**
 * Performs Vertical Linear Interpolation column-by-column across the selected rows.
 * For each column c in [minC, maxC], linearly blends between matrix[minR][c] and matrix[maxR][c].
 */
export function interpolateVertical(
  matrix: number[][],
  minR: number,
  maxR: number,
  minC: number,
  maxC: number
): number[][] {
  if (!matrix.length || !matrix[0]?.length) return matrix;

  const result = matrix.map((row) => [...row]);
  const bounds = clampBounds(matrix, minR, maxR, minC, maxC);
  if (!bounds) return result;
  const { r1, r2, c1, c2 } = bounds;

  if (r1 === r2) return result;

  for (let c = c1; c <= c2; c++) {
    const vStart = matrix[r1][c];
    const vEnd = matrix[r2][c];
    for (let r = r1; r <= r2; r++) {
      const tr = (r - r1) / (r2 - r1);
      result[r][c] = vStart * (1 - tr) + vEnd * tr;
    }
  }

  return result;
}

/**
 * Adjusts all cells within selection bounds by adding delta.
 */
export function adjustSelection(
  matrix: number[][],
  minR: number,
  maxR: number,
  minC: number,
  maxC: number,
  delta: number,
  decimals?: number
): number[][] {
  if (!matrix.length || !matrix[0]?.length) return matrix;

  const result = matrix.map((row) => [...row]);
  const bounds = clampBounds(matrix, minR, maxR, minC, maxC);
  if (!bounds) return result;
  const { r1, r2, c1, c2 } = bounds;

  for (let r = r1; r <= r2; r++) {
    for (let c = c1; c <= c2; c++) {
      result[r][c] = roundOptional(result[r][c] + delta, decimals);
    }
  }

  return result;
}

/**
 * Scales all cells within selection bounds by percentage (e.g. +10% => 1.10, -5% => 0.95).
 */
export function scaleSelection(
  matrix: number[][],
  minR: number,
  maxR: number,
  minC: number,
  maxC: number,
  percentage: number,
  decimals?: number
): number[][] {
  if (!matrix.length || !matrix[0]?.length) return matrix;

  const result = matrix.map((row) => [...row]);
  const bounds = clampBounds(matrix, minR, maxR, minC, maxC);
  if (!bounds) return result;
  const { r1, r2, c1, c2 } = bounds;

  for (let r = r1; r <= r2; r++) {
    for (let c = c1; c <= c2; c++) {
      result[r][c] = roundOptional((result[r][c] * (100 + percentage)) / 100, decimals);
    }
  }

  return result;
}

/**
 * Sets all cells within selection bounds to a constant value.
 */
export function setSelectionValue(
  matrix: number[][],
  minR: number,
  maxR: number,
  minC: number,
  maxC: number,
  value: number
): number[][] {
  if (!matrix.length || !matrix[0]?.length) return matrix;

  const result = matrix.map((row) => [...row]);

  const r1 = Math.max(0, Math.min(minR, maxR));
  const r2 = Math.min(matrix.length - 1, Math.max(minR, maxR));
  const c1 = Math.max(0, Math.min(minC, maxC));
  const c2 = Math.min(matrix[0].length - 1, Math.max(minC, maxC));

  for (let r = r1; r <= r2; r++) {
    for (let c = c1; c <= c2; c++) {
      result[r][c] = value;
    }
  }

  return result;
}

/**
 * Performs a 3x3 weighted Gaussian-like smoothing filter on the selected sub-rectangle.
 * Kernel weights:
 * [1, 2, 1]
 * [2, 4, 2]
 * [1, 2, 1]
 * With boundary normalization (omitting off-grid neighbors and dividing by actual sum of weights).
 */
export function smooth3x3(
  matrix: number[][],
  rMin: number,
  rMax: number,
  cMin: number,
  cMax: number,
  decimals?: number
): number[][] {
  if (!matrix.length || !matrix[0]?.length) return matrix;

  const numRows = matrix.length;
  const numCols = matrix[0].length;
  const result = matrix.map((row) => [...row]);
  const bounds = clampBounds(matrix, rMin, rMax, cMin, cMax);
  if (!bounds) return result;
  const { r1, r2, c1, c2 } = bounds;

  for (let r = r1; r <= r2; r++) {
    for (let c = c1; c <= c2; c++) {
      let sumWeighted = 0;
      let sumWeights = 0;

      for (let dr = -1; dr <= 1; dr++) {
        const nr = r + dr;
        if (nr < 0 || nr >= numRows) continue;
        for (let dc = -1; dc <= 1; dc++) {
          const nc = c + dc;
          if (nc < 0 || nc >= numCols) continue;

          const w = dr === 0 && dc === 0 ? 4 : dr === 0 || dc === 0 ? 2 : 1;
          sumWeighted += matrix[nr][nc] * w;
          sumWeights += w;
        }
      }

      if (sumWeights > 0) {
        result[r][c] = roundOptional(sumWeighted / sumWeights, decimals);
      }
    }
  }

  return result;
}

/**
 * Resamples a 1D curve onto `newAxis` using endpoint clamping and linear interpolation.
 * Supports strictly ascending or strictly descending monotonic `oldAxis` grids.
 */
export function resample1D(
  oldAxis: number[],
  oldValues: number[],
  newAxis: number[]
): number[] {
  if (oldAxis.length !== oldValues.length || oldAxis.length === 0) {
    throw new Error('Old axis and values must have equal non-zero length');
  }
  if (newAxis.length === 0) {
    throw new Error('New axis cannot be empty');
  }
  if (
    !oldAxis.every((v) => Number.isFinite(v)) ||
    !oldValues.every((v) => Number.isFinite(v)) ||
    !newAxis.every((v) => Number.isFinite(v))
  ) {
    throw new Error('Axis values must be finite');
  }

  let axis = oldAxis;
  let vals = oldValues;
  if (oldAxis.length > 1) {
    let ascending = true;
    let descending = true;
    for (let i = 1; i < oldAxis.length; i++) {
      if (!(oldAxis[i] > oldAxis[i - 1])) ascending = false;
      if (!(oldAxis[i] < oldAxis[i - 1])) descending = false;
    }
    if (!ascending && !descending) {
      throw new Error('Axis breakpoints must be strictly monotonic before resampling');
    }
    if (descending) {
      axis = [...oldAxis].reverse();
      vals = [...oldValues].reverse();
    }
  }

  const out: number[] = new Array(newAxis.length);
  for (let i = 0; i < newAxis.length; i++) {
    const targetX = newAxis[i];
    if (targetX <= axis[0]) {
      out[i] = vals[0];
    } else if (targetX >= axis[axis.length - 1]) {
      out[i] = vals[vals.length - 1];
    } else {
      let idx = 0;
      while (idx < axis.length - 2 && axis[idx + 1] < targetX) {
        idx += 1;
      }
      const x0 = axis[idx];
      const x1 = axis[idx + 1];
      const y0 = vals[idx];
      const y1 = vals[idx + 1];
      const denom = x1 - x0;
      const t = Math.abs(denom) <= 1e-12 ? 0 : (targetX - x0) / denom;
      out[i] = y0 + t * (y1 - y0);
    }
  }
  return out;
}

/** Resamples every row (`x`) or column (`y`) of a 2D matrix onto new axis breakpoints. */
export function resampleMatrixAlongAxis(
  matrix: number[][],
  axisKind: 'x' | 'y',
  oldAxis: number[],
  newAxis: number[],
  decimals?: number
): number[][] {
  if (!matrix.length || !matrix[0]?.length) return matrix;
  const roundVal = (v: number) => roundOptional(v, decimals);

  if (axisKind === 'x') {
    return matrix.map((row) => resample1D(oldAxis, row, newAxis).map(roundVal));
  }

  const numRows = matrix.length;
  const numCols = matrix[0].length;
  const out = Array.from({ length: newAxis.length }, () => new Array<number>(numCols).fill(0));
  for (let c = 0; c < numCols; c++) {
    const colVals: number[] = [];
    for (let r = 0; r < numRows; r++) {
      colVals.push(matrix[r][c]);
    }
    const resampledCol = resample1D(oldAxis, colVals, newAxis);
    for (let r = 0; r < newAxis.length; r++) {
      out[r][c] = roundVal(resampledCol[r]);
    }
  }
  return out;
}

/** Catmull-Rom 1D cubic spline matching `kivi_defs::interp::catmull_rom_cubic_1d`. */
export function catmullRomCubic1D(
  p0: number,
  p1: number,
  p2: number,
  p3: number,
  t: number
): number {
  const t2 = t * t;
  const t3 = t2 * t;
  return (
    0.5 *
    (2 * p1 +
      (-p0 + p2) * t +
      (2 * p0 - 5 * p1 + 4 * p2 - p3) * t2 +
      (-p0 + 3 * p1 - 3 * p2 + p3) * t3)
  );
}

export type RegionInterpModeTs = 'Linear' | 'CubicCatmullRom';
export type RegionInterpAxesTs = 'HorizontalOnly' | 'VerticalOnly' | 'AllFourSides';

export interface RegionInterpSelectionTs {
  row_start: number;
  row_end: number;
  col_start: number;
  col_end: number;
}

export interface RegionInterpOptionsTs {
  mode: RegionInterpModeTs;
  axes: RegionInterpAxesTs;
  allow_extrapolation: boolean;
  fallback_all_sides: boolean;
}

export interface RegionInterpResultTs {
  matrix: number[][];
  applied_mode: RegionInterpModeTs;
  applied_axes: RegionInterpAxesTs;
  used_extrapolation: boolean;
}

interface AxisFillTs {
  patch: number[][];
  usedCubic: boolean;
  usedExtrapolation: boolean;
}

/** Non-uniform 1D Catmull-Rom spline via Barry-Goldman pyramid at knot `t`. */
function catmullRomNonuniform1DTs(
  p0: number,
  p1: number,
  p2: number,
  p3: number,
  t0: number,
  t1: number,
  t2: number,
  t3: number,
  t: number
): number {
  const a1 = Math.abs(t1 - t0) < 1e-12 ? p1 : ((t1 - t) / (t1 - t0)) * p0 + ((t - t0) / (t1 - t0)) * p1;
  const a2 = Math.abs(t2 - t1) < 1e-12 ? p1 : ((t2 - t) / (t2 - t1)) * p1 + ((t - t1) / (t2 - t1)) * p2;
  const a3 = Math.abs(t3 - t2) < 1e-12 ? p2 : ((t3 - t) / (t3 - t2)) * p2 + ((t - t2) / (t3 - t2)) * p3;
  const b1 = Math.abs(t2 - t0) < 1e-12 ? a2 : ((t2 - t) / (t2 - t0)) * a1 + ((t - t0) / (t2 - t0)) * a2;
  const b2 = Math.abs(t3 - t1) < 1e-12 ? a2 : ((t3 - t) / (t3 - t1)) * a2 + ((t - t1) / (t3 - t1)) * a3;
  return Math.abs(t2 - t1) < 1e-12 ? b1 : ((t2 - t) / (t2 - t1)) * b1 + ((t - t1) / (t2 - t1)) * b2;
}

function tryHorizontalFillTs(
  matrix: number[][],
  sel: RegionInterpSelectionTs,
  cols: number,
  mode: RegionInterpModeTs,
  allowExtrapolation: boolean
): AxisFillTs | null {
  const h = sel.row_end - sel.row_start + 1;
  const w = sel.col_end - sel.col_start + 1;
  const hasLeft = sel.col_start > 0;
  const hasRight = sel.col_end + 1 < cols;

  if (hasLeft && hasRight) {
    const cLeft = sel.col_start - 1;
    const cRight = sel.col_end + 1;
    const span = cRight - cLeft;
    const canCubic = mode === 'CubicCatmullRom' && sel.col_start >= 2 && sel.col_end + 2 < cols;
    const patch = Array.from({ length: h }, () => new Array<number>(w).fill(0));
    for (let r = sel.row_start; r <= sel.row_end; r++) {
      const dr = r - sel.row_start;
      const p0 = matrix[r][cLeft];
      const p1 = matrix[r][cRight];
      for (let c = sel.col_start; c <= sel.col_end; c++) {
        const dc = c - sel.col_start;
        patch[dr][dc] = canCubic
          ? catmullRomNonuniform1DTs(
              matrix[r][sel.col_start - 2],
              p0,
              p1,
              matrix[r][sel.col_end + 2],
              sel.col_start - 2,
              cLeft,
              cRight,
              sel.col_end + 2,
              c
            )
          : p0 + ((c - cLeft) / span) * (p1 - p0);
      }
    }
    return { patch, usedCubic: canCubic, usedExtrapolation: false };
  }

  if (!allowExtrapolation) return null;

  if (!hasLeft && sel.col_end + 2 < cols) {
    const cNear = sel.col_end + 1;
    const cFar = sel.col_end + 2;
    const patch = Array.from({ length: h }, () => new Array<number>(w).fill(0));
    for (let r = sel.row_start; r <= sel.row_end; r++) {
      const dr = r - sel.row_start;
      const slopeLeft = matrix[r][cNear] - matrix[r][cFar];
      for (let c = sel.col_start; c <= sel.col_end; c++) {
        patch[dr][c - sel.col_start] = matrix[r][cNear] + slopeLeft * (cNear - c);
      }
    }
    return { patch, usedCubic: false, usedExtrapolation: true };
  }

  if (!hasRight && sel.col_start >= 2) {
    const cFar = sel.col_start - 2;
    const cNear = sel.col_start - 1;
    const patch = Array.from({ length: h }, () => new Array<number>(w).fill(0));
    for (let r = sel.row_start; r <= sel.row_end; r++) {
      const dr = r - sel.row_start;
      const slopeRight = matrix[r][cNear] - matrix[r][cFar];
      for (let c = sel.col_start; c <= sel.col_end; c++) {
        patch[dr][c - sel.col_start] = matrix[r][cNear] + slopeRight * (c - cNear);
      }
    }
    return { patch, usedCubic: false, usedExtrapolation: true };
  }

  return null;
}

function tryVerticalFillTs(
  matrix: number[][],
  sel: RegionInterpSelectionTs,
  rows: number,
  mode: RegionInterpModeTs,
  allowExtrapolation: boolean
): AxisFillTs | null {
  const h = sel.row_end - sel.row_start + 1;
  const w = sel.col_end - sel.col_start + 1;
  const hasTop = sel.row_start > 0;
  const hasBottom = sel.row_end + 1 < rows;

  if (hasTop && hasBottom) {
    const rTop = sel.row_start - 1;
    const rBottom = sel.row_end + 1;
    const span = rBottom - rTop;
    const canCubic = mode === 'CubicCatmullRom' && sel.row_start >= 2 && sel.row_end + 2 < rows;
    const patch = Array.from({ length: h }, () => new Array<number>(w).fill(0));
    for (let c = sel.col_start; c <= sel.col_end; c++) {
      const dc = c - sel.col_start;
      const p0 = matrix[rTop][c];
      const p1 = matrix[rBottom][c];
      for (let r = sel.row_start; r <= sel.row_end; r++) {
        const dr = r - sel.row_start;
        patch[dr][dc] = canCubic
          ? catmullRomNonuniform1DTs(
              matrix[sel.row_start - 2][c],
              p0,
              p1,
              matrix[sel.row_end + 2][c],
              sel.row_start - 2,
              rTop,
              rBottom,
              sel.row_end + 2,
              r
            )
          : p0 + ((r - rTop) / span) * (p1 - p0);
      }
    }
    return { patch, usedCubic: canCubic, usedExtrapolation: false };
  }

  if (!allowExtrapolation) return null;

  if (!hasTop && sel.row_end + 2 < rows) {
    const rNear = sel.row_end + 1;
    const rFar = sel.row_end + 2;
    const patch = Array.from({ length: h }, () => new Array<number>(w).fill(0));
    for (let c = sel.col_start; c <= sel.col_end; c++) {
      const dc = c - sel.col_start;
      const slopeUp = matrix[rNear][c] - matrix[rFar][c];
      for (let r = sel.row_start; r <= sel.row_end; r++) {
        patch[r - sel.row_start][dc] = matrix[rNear][c] + slopeUp * (rNear - r);
      }
    }
    return { patch, usedCubic: false, usedExtrapolation: true };
  }

  if (!hasBottom && sel.row_start >= 2) {
    const rFar = sel.row_start - 2;
    const rNear = sel.row_start - 1;
    const patch = Array.from({ length: h }, () => new Array<number>(w).fill(0));
    for (let c = sel.col_start; c <= sel.col_end; c++) {
      const dc = c - sel.col_start;
      const slopeDown = matrix[rNear][c] - matrix[rFar][c];
      for (let r = sel.row_start; r <= sel.row_end; r++) {
        patch[r - sel.row_start][dc] = matrix[rNear][c] + slopeDown * (r - rNear);
      }
    }
    return { patch, usedCubic: false, usedExtrapolation: true };
  }

  return null;
}

/**
 * Pure-TS mirror of `kivi_defs::map_ops::interpolate_matrix_region` using unselected surrounding
 * border cells (Linear / Catmull-Rom cubic + optional border extrapolation).
 */
export function interpolateMatrixRegionTs(
  matrix: number[][],
  sel: RegionInterpSelectionTs,
  opts: RegionInterpOptionsTs
): RegionInterpResultTs {
  const rows = matrix.length;
  const cols = matrix[0]?.length ?? 0;
  if (rows === 0 || cols === 0 || matrix.some((r) => r.length !== cols)) {
    throw new Error('Matrix must be non-empty and rectangular');
  }
  if (
    sel.row_start > sel.row_end ||
    sel.row_end >= rows ||
    sel.col_start > sel.col_end ||
    sel.col_end >= cols ||
    sel.row_start < 0 ||
    sel.col_start < 0
  ) {
    throw new Error('Selection is out of matrix bounds');
  }

  const hFill = () => tryHorizontalFillTs(matrix, sel, cols, opts.mode, opts.allow_extrapolation);
  const vFill = () => tryVerticalFillTs(matrix, sel, rows, opts.mode, opts.allow_extrapolation);

  let patch: number[][];
  let appliedAxes: RegionInterpAxesTs;
  let usedCubic: boolean;
  let usedExtrapolation: boolean;

  if (opts.axes === 'HorizontalOnly') {
    const h = hFill();
    if (h) {
      ({ patch, usedCubic, usedExtrapolation } = h);
      appliedAxes = 'HorizontalOnly';
    } else if (opts.fallback_all_sides) {
      const v = vFill();
      if (!v) throw new Error('Insufficient unselected border cells for region interpolation');
      ({ patch, usedCubic, usedExtrapolation } = v);
      appliedAxes = 'VerticalOnly';
    } else {
      throw new Error('Insufficient unselected border cells for horizontal interpolation');
    }
  } else if (opts.axes === 'VerticalOnly') {
    const v = vFill();
    if (v) {
      ({ patch, usedCubic, usedExtrapolation } = v);
      appliedAxes = 'VerticalOnly';
    } else if (opts.fallback_all_sides) {
      const h = hFill();
      if (!h) throw new Error('Insufficient unselected border cells for region interpolation');
      ({ patch, usedCubic, usedExtrapolation } = h);
      appliedAxes = 'HorizontalOnly';
    } else {
      throw new Error('Insufficient unselected border cells for vertical interpolation');
    }
  } else {
    const h = hFill();
    const v = vFill();
    if (h && v) {
      if (!h.usedExtrapolation && !v.usedExtrapolation) {
        const rTop = sel.row_start - 1;
        const rBottom = sel.row_end + 1;
        const cLeft = sel.col_start - 1;
        const cRight = sel.col_end + 1;
        const b00 = matrix[rTop][cLeft];
        const b01 = matrix[rTop][cRight];
        const b10 = matrix[rBottom][cLeft];
        const b11 = matrix[rBottom][cRight];
        const rSpan = rBottom - rTop;
        const cSpan = cRight - cLeft;
        patch = h.patch.map((row, dr) => {
          const vt = (sel.row_start + dr - rTop) / rSpan;
          return row.map((hv, dc) => {
            const ut = (sel.col_start + dc - cLeft) / cSpan;
            const b =
              (1 - vt) * (1 - ut) * b00 +
              (1 - vt) * ut * b01 +
              vt * (1 - ut) * b10 +
              vt * ut * b11;
            return hv + v.patch[dr][dc] - b;
          });
        });
      } else {
        patch = h.patch.map((row, dr) => row.map((hv, dc) => 0.5 * (hv + v.patch[dr][dc])));
      }
      appliedAxes = 'AllFourSides';
      usedCubic = h.usedCubic || v.usedCubic;
      usedExtrapolation = h.usedExtrapolation || v.usedExtrapolation;
    } else if (h) {
      ({ patch, usedCubic, usedExtrapolation } = h);
      appliedAxes = 'HorizontalOnly';
    } else if (v) {
      ({ patch, usedCubic, usedExtrapolation } = v);
      appliedAxes = 'VerticalOnly';
    } else {
      throw new Error('Insufficient unselected border cells for region interpolation');
    }
  }

  const out = matrix.map((row) => [...row]);
  for (let dr = 0; dr < patch.length; dr++) {
    for (let dc = 0; dc < patch[dr].length; dc++) {
      out[sel.row_start + dr][sel.col_start + dc] = patch[dr][dc];
    }
  }
  return {
    matrix: out,
    applied_mode: usedCubic ? 'CubicCatmullRom' : 'Linear',
    applied_axes: appliedAxes,
    used_extrapolation: usedExtrapolation,
  };
}

/** Flips the selected columns horizontally within each selected row. */
export function flipSelectionHorizontal(
  matrix: number[][],
  minR: number,
  maxR: number,
  minC: number,
  maxC: number
): number[][] {
  if (!matrix.length || !matrix[0]?.length) return matrix;
  const result = matrix.map((row) => [...row]);
  const bounds = clampBounds(matrix, minR, maxR, minC, maxC);
  if (!bounds || bounds.c1 >= bounds.c2) return result;
  const { r1, r2, c1, c2 } = bounds;
  for (let r = r1; r <= r2; r++) {
    for (let c = c1; c <= c2; c++) {
      result[r][c] = matrix[r][c2 - (c - c1)];
    }
  }
  return result;
}

/** Flips the selected rows vertically within each selected column. */
export function flipSelectionVertical(
  matrix: number[][],
  minR: number,
  maxR: number,
  minC: number,
  maxC: number
): number[][] {
  if (!matrix.length || !matrix[0]?.length) return matrix;
  const result = matrix.map((row) => [...row]);
  const bounds = clampBounds(matrix, minR, maxR, minC, maxC);
  if (!bounds || bounds.r1 >= bounds.r2) return result;
  const { r1, r2, c1, c2 } = bounds;
  for (let r = r1; r <= r2; r++) {
    for (let c = c1; c <= c2; c++) {
      result[r][c] = matrix[r2 - (r - r1)][c];
    }
  }
  return result;
}

/** Mirrors left half of the selection onto the right half symmetrically (`L -> R`). */
export function mirrorSelectionLeftToRight(
  matrix: number[][],
  minR: number,
  maxR: number,
  minC: number,
  maxC: number
): number[][] {
  if (!matrix.length || !matrix[0]?.length) return matrix;
  const result = matrix.map((row) => [...row]);
  const bounds = clampBounds(matrix, minR, maxR, minC, maxC);
  if (!bounds || bounds.c1 >= bounds.c2) return result;
  const { r1, r2, c1, c2 } = bounds;
  const mid = Math.floor((c1 + c2) / 2);
  for (let r = r1; r <= r2; r++) {
    for (let c = mid + 1; c <= c2; c++) {
      result[r][c] = matrix[r][c1 + (c2 - c)];
    }
  }
  return result;
}

/** Transposes a square sub-selection in place when `(r2 - r1) === (c2 - c1) && r2 > r1`. */
export function transposeSelectionSquare(
  matrix: number[][],
  minR: number,
  maxR: number,
  minC: number,
  maxC: number
): { matrix: number[][]; transposed: boolean } {
  if (!matrix.length || !matrix[0]?.length) return { matrix, transposed: false };
  const result = matrix.map((row) => [...row]);
  const bounds = clampBounds(matrix, minR, maxR, minC, maxC);
  if (!bounds) return { matrix: result, transposed: false };
  const { r1, r2, c1, c2 } = bounds;
  const spanR = r2 - r1;
  const spanC = c2 - c1;
  if (spanR !== spanC || spanR <= 0) {
    return { matrix: result, transposed: false };
  }
  for (let dr = 0; dr <= spanR; dr++) {
    for (let dc = 0; dc <= spanC; dc++) {
      result[r1 + dr][c1 + dc] = matrix[r1 + dc][c1 + dr];
    }
  }
  return { matrix: result, transposed: true };
}
