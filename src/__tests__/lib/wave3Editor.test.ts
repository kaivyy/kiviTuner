import test from 'node:test';
import assert from 'node:assert/strict';
import {
  catmullRomCubic1D,
  flipSelectionHorizontal,
  flipSelectionVertical,
  interpolate2D,
  interpolateMatrixRegionTs,
  mirrorSelectionLeftToRight,
  resample1D,
  resampleMatrixAlongAxis,
  scaleSelection,
  transposeSelectionSquare,
} from '../../lib/interpolation.ts';
import { readAxisValuesFromRom, writeAxisAndResampleToRom } from '../../lib/matrixRom.ts';
import { computeVertexDragDelta, type CameraState } from '../../lib/surface3d.ts';
import type { MapDef } from '../../types/kivi.ts';

test('resample1D handles ascending, descending, clamping, and invalid monotonic grids', () => {
  const resAsc = resample1D([1000, 2000, 4000], [10, 20, 40], [500, 1500, 3000, 5000]);
  assert.deepEqual(resAsc, [10, 15, 30, 40]);

  const resDesc = resample1D([4000, 2000, 1000], [40, 20, 10], [1500, 3000]);
  assert.deepEqual(resDesc, [15, 30]);

  assert.throws(
    () => resample1D([1000, 3000, 2000], [10, 20, 30], [1500]),
    /monotonic/i
  );
});

test('writeAxisAndResampleToRom writes ROM X axis and resamples Z values cleanly', () => {
  const rom = new Uint8Array(128);
  const dv = new DataView(rom.buffer);
  // X axis (u16 LE @ 0x10): 1000, 2000, 3000, 4000
  [1000, 2000, 3000, 4000].forEach((v, i) => dv.setUint16(0x10 + i * 2, v, true));
  // 2x4 Z matrix (u16 LE @ 0x30): [10,20,30,40] and [20,40,60,80]
  [10, 20, 30, 40, 20, 40, 60, 80].forEach((v, i) => dv.setUint16(0x30 + i * 2, v, true));

  const mapDef: MapDef = {
    id: 'm1',
    name: 'VE',
    category: 'Fuel',
    address: 0x30,
    rows: 2,
    cols: 4,
    dtype: 'u16',
    endian: 'little',
    scaling: { equation: 'X', unit: '%', decimals: 0 },
    x_axis: {
      address: 0x10,
      length: 4,
      dtype: 'u16',
      endian: 'little',
      scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
      source: 'internal_pure',
      provenance: 'rom_backed',
    },
  };

  const nextRom = writeAxisAndResampleToRom(rom, mapDef, 'x', [1500, 2500, 3500, 4500], true);
  assert.deepEqual(readAxisValuesFromRom(nextRom, mapDef.x_axis!), [1500, 2500, 3500, 4500]);

  const nextDv = new DataView(nextRom.buffer);
  const resampledRow0 = [0, 1, 2, 3].map((i) => nextDv.getUint16(0x30 + i * 2, true));
  assert.deepEqual(resampledRow0, [15, 25, 35, 40]);

  const matY = resampleMatrixAlongAxis(
    [
      [10, 20],
      [30, 40],
    ],
    'y',
    [100, 200],
    [125, 175],
    1
  );
  assert.deepEqual(matY, [
    [15, 25],
    [25, 35],
  ]);
});

test('interpolateMatrixRegionTs supports Linear, CubicCatmullRom, and rejects full-table borderless fills', () => {
  assert.equal(catmullRomCubic1D(0, 10, 20, 30, 0.5), 15);
  const grid = Array.from({ length: 6 }, (_, r) =>
    Array.from({ length: 6 }, (_, c) => (r + 1) * 10 + (c + 1))
  );
  grid[2][2] = 0;
  grid[2][3] = 0;
  grid[3][2] = 0;
  grid[3][3] = 0;

  const linear = interpolateMatrixRegionTs(
    grid,
    { row_start: 2, row_end: 3, col_start: 2, col_end: 3 },
    { mode: 'Linear', axes: 'AllFourSides', allow_extrapolation: true, fallback_all_sides: true }
  );
  assert.equal(linear.applied_mode, 'Linear');
  assert.ok(Math.abs(linear.matrix[2][2] - 33) < 1e-9);

  const cubic = interpolateMatrixRegionTs(
    grid,
    { row_start: 2, row_end: 3, col_start: 2, col_end: 3 },
    { mode: 'CubicCatmullRom', axes: 'AllFourSides', allow_extrapolation: true, fallback_all_sides: true }
  );
  assert.equal(cubic.applied_mode, 'CubicCatmullRom');
  // Non-uniform Barry-Goldman Catmull-Rom + Bilinear Coons patch reproduces a linear plane exactly.
  assert.ok(Math.abs(cubic.matrix[2][2] - 33) < 1e-9);
  assert.ok(Math.abs(cubic.matrix[3][3] - 44) < 1e-9);

  assert.throws(
    () =>
      interpolateMatrixRegionTs(
        grid,
        { row_start: 0, row_end: 5, col_start: 0, col_end: 5 },
        { mode: 'Linear', axes: 'AllFourSides', allow_extrapolation: true, fallback_all_sides: true }
      ),
    /border/i
  );
});

test('flipSelectionHorizontal, flipSelectionVertical, mirrorSelectionLeftToRight, transposeSelectionSquare work cleanly', () => {
  const m = [
    [1, 2, 3, 4],
    [5, 6, 7, 8],
    [9, 10, 11, 12],
  ];
  assert.deepEqual(flipSelectionHorizontal(m, 0, 1, 0, 3)[0], [4, 3, 2, 1]);
  assert.deepEqual(flipSelectionVertical(m, 0, 2, 0, 0).map((r) => r[0]), [9, 5, 1]);
  assert.deepEqual(mirrorSelectionLeftToRight(m, 0, 0, 0, 3)[0], [1, 2, 2, 1]);

  const sq = transposeSelectionSquare(m, 0, 2, 0, 2);
  assert.equal(sq.transposed, true);
  assert.deepEqual(sq.matrix[0], [1, 5, 9, 4]);

  const nonSq = transposeSelectionSquare(m, 0, 1, 0, 2);
  assert.equal(nonSq.transposed, false);
});

test('computeVertexDragDelta maps upward mouse drag to positive Z delta across isometric and top-down views', () => {
  const isoCam: CameraState = { yaw: -Math.PI / 4, pitch: Math.PI / 6, scale: 20, panX: 0, panY: 0 };
  const dIso = computeVertexDragDelta(-20, isoCam, 0.5, false);
  assert.ok(dIso > 0, `expected positive delta on upward drag, got ${dIso}`);

  const dFine = computeVertexDragDelta(-20, isoCam, 0.5, true);
  assert.ok(Math.abs(dFine - dIso * 0.2) < 1e-9);

  const topCam: CameraState = { yaw: 0, pitch: Math.PI / 2, scale: 20, panX: 0, panY: 0 };
  const dTop = computeVertexDragDelta(-20, topCam, 0.5, false);
  assert.ok(Number.isFinite(dTop) && dTop > 0);
});

test('selection ops handle out-of-range bounds safely and preserve tiny float magnitudes', () => {
  const m = [
    [1, 2],
    [3, 4],
  ];
  assert.deepEqual(interpolate2D(m, 100, 200, 100, 200), m);
  assert.deepEqual(interpolate2D(m, -5, -1, -5, -1), m);
  const tiny = scaleSelection([[1e-8]], 0, 0, 0, 0, 10);
  assert.ok(Math.abs(tiny[0][0] - 1.1e-8) < 1e-18, `expected 1.1e-8, got ${tiny[0][0]}`);
});
