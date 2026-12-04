/**
 * Contract tests for the read-only map interpolation controller.
 *
 * The backend resolves `x`/`y` against **engineering axis values**, falling back
 * to cell indices when the XDF supplied no usable breakpoints. The controller
 * must mirror that rule exactly: if the frontend and backend disagree about the
 * coordinate domain, the same query silently returns a value from a different
 * place in the table.
 */

import test from 'node:test';
import assert from 'node:assert/strict';
import {
  classifyAxisSequence,
  resolveAxisBreakpoints,
  computeMapInterpolation,
  evaluateMapInterpolationSupport,
  describeInterpolation,
  describeAxisDomain,
  type InterpolatableMap,
} from '../../../components/editor/mapInterpolation.ts';
import {
  bridgeInterpolateMapAt,
  bridgeInterpolateMapAtIndex,
} from '../../../lib/bridge/romMathBridge.ts';

// Mirrors the fixture used by src-tauri/tests/xdf_axis_interpolation_test.rs
const MAP_WITH_XDF_AXES: InterpolatableMap = {
  rows: 2,
  cols: 3,
  xAxisValues: [1000, 2000, 3000],
  yAxisValues: [1, 2],
};

const MAP_WITHOUT_AXES: InterpolatableMap = {
  rows: 2,
  cols: 3,
  xAxisValues: null,
  yAxisValues: null,
};

const MATRIX = [
  [10, 20, 30],
  [40, 50, 60],
];

// ---------------------------------------------------------------------------
// Breakpoint resolution — must match `axis_breakpoints` in commands.rs
// ---------------------------------------------------------------------------

test('uses XDF values when they match the axis length', () => {
  const r = resolveAxisBreakpoints([1000, 2000, 3000], 3);
  assert.deepStrictEqual(r.values, [1000, 2000, 3000]);
  assert.strictEqual(r.source, 'xdf');
});

test('falls back to indices when values are absent', () => {
  const r = resolveAxisBreakpoints(null, 3);
  assert.deepStrictEqual(r.values, [0, 1, 2]);
  assert.strictEqual(r.source, 'index');
});

test('falls back to indices when the length does not match', () => {
  // A 2-entry axis on a 3-column table is unusable; the backend ignores it.
  const r = resolveAxisBreakpoints([1000, 2000], 3);
  assert.deepStrictEqual(r.values, [0, 1, 2]);
  assert.strictEqual(r.source, 'index');
});

test('falls back to indices for a single-entry axis', () => {
  // The backend requires at least two breakpoints to form an interval.
  const r = resolveAxisBreakpoints([1000], 1);
  assert.deepStrictEqual(r.values, [0]);
  assert.strictEqual(r.source, 'index');
});

test('falls back to indices for an empty axis', () => {
  const r = resolveAxisBreakpoints([], 2);
  assert.deepStrictEqual(r.values, [0, 1]);
  assert.strictEqual(r.source, 'index');
});

// ---------------------------------------------------------------------------
// Interpolation against engineering coordinates
// ---------------------------------------------------------------------------

test('interpolates at an exact XDF breakpoint', async () => {
  const s = await computeMapInterpolation('map_1', MAP_WITH_XDF_AXES, MATRIX, 2000, 2);
  assert.strictEqual(s.kind, 'ok');
  // col 1, row 1
  assert.strictEqual(s.result.value, 50);
  // Interior exact match: the interval is [1,2] with t=0, not [0,1].
  assert.strictEqual(s.result.x_low, 1);
  assert.strictEqual(s.result.x_t, 0);
  // y=2 is the last breakpoint, so the interval is the final one, [0,1], t=1.
  assert.strictEqual(s.result.y_low, 0);
  assert.strictEqual(s.result.y_t, 1);
});

test('interpolates between two XDF breakpoints', async () => {
  const s = await computeMapInterpolation('map_1', MAP_WITH_XDF_AXES, MATRIX, 2500, 1);
  assert.strictEqual(s.kind, 'ok');
  // Halfway between col 1 (20) and col 2 (30) at row 0.
  assert.strictEqual(s.result.value, 25);
  assert.strictEqual(s.result.x_t, 0.5);
});

test('physical mode rejects missing axes instead of silently falling back; explicit index mode stays separate', async () => {
  const phys = await computeMapInterpolation('map_1', MAP_WITHOUT_AXES, MATRIX, 1, 1);
  assert.strictEqual(phys.kind, 'unsupported-axis');
  assert.match(phys.message, /missing/i);

  const idx = await computeMapInterpolation('map_1', MAP_WITHOUT_AXES, MATRIX, 1, 1, {
    coordinateMode: 'index',
  });
  assert.strictEqual(idx.kind, 'ok');
  assert.strictEqual(idx.result.value, 50);
  assert.strictEqual(idx.axisSource.x, 'index');
  assert.strictEqual(idx.axisSource.y, 'index');
});

test('reports which axis domain was used so the UI can label its inputs', async () => {
  const withAxes = await computeMapInterpolation('map_1', MAP_WITH_XDF_AXES, MATRIX, 2000, 2);
  assert.strictEqual(withAxes.kind, 'ok');
  assert.strictEqual(withAxes.axisSource.x, 'xdf');
  assert.strictEqual(withAxes.axisSource.y, 'xdf');
  assert.deepStrictEqual(withAxes.axisValues.x, [1000, 2000, 3000]);
  assert.deepStrictEqual(withAxes.axisValues.y, [1, 2]);
});

test('clamping is reported rather than silently applied', async () => {
  const s = await computeMapInterpolation('map_1', MAP_WITH_XDF_AXES, MATRIX, 100, 2);
  assert.strictEqual(s.kind, 'ok');
  assert.strictEqual(s.result.x_clamped, true);
});

// ---------------------------------------------------------------------------
// Refusals — the controller must not invent a query
// ---------------------------------------------------------------------------

test('rejects a non-finite X coordinate', async () => {
  const s = await computeMapInterpolation('map_1', MAP_WITH_XDF_AXES, MATRIX, NaN, 2);
  assert.strictEqual(s.kind, 'invalid-coordinate');
});

test('rejects a non-finite Y coordinate', async () => {
  const s = await computeMapInterpolation('map_1', MAP_WITH_XDF_AXES, MATRIX, 2000, Infinity);
  assert.strictEqual(s.kind, 'invalid-coordinate');
});

test('rejects a 1xN map, which has no interval to interpolate over', async () => {
  const flat: InterpolatableMap = { rows: 1, cols: 3, xAxisValues: null, yAxisValues: null };
  const s = await computeMapInterpolation('map_1', flat, [[10, 20, 30]], 1, 0);
  assert.strictEqual(s.kind, 'degenerate');
});

test('rejects a matrix whose shape disagrees with the map definition', async () => {
  const wrong = [[1, 2], [3, 4]];
  const s = await computeMapInterpolation('map_1', MAP_WITH_XDF_AXES, wrong, 2000, 2);
  assert.strictEqual(s.kind, 'dimension-mismatch');
});

test('rejects a missing matrix', async () => {
  const s = await computeMapInterpolation('map_1', MAP_WITH_XDF_AXES, null, 2000, 2);
  assert.strictEqual(s.kind, 'no-map');
});

test('rejects a missing map id instead of falling back silently', async () => {
  // The desktop path resolves the map by id in Rust. An empty id makes the
  // invoke fail, and the bridge would then quietly compute in JS — so the
  // backend command would never run. Refusing up front keeps that visible.
  const s = await computeMapInterpolation('', MAP_WITH_XDF_AXES, MATRIX, 2000, 2);
  assert.strictEqual(s.kind, 'no-map');
});

// ---------------------------------------------------------------------------
// Summary text
// ---------------------------------------------------------------------------

test('summary states the value and the bracketing cells', async () => {
  const s = await computeMapInterpolation('map_1', MAP_WITH_XDF_AXES, MATRIX, 2500, 1);
  assert.strictEqual(s.kind, 'ok');
  const text = describeInterpolation(s.result);
  assert.match(text, /25\.0/);
  assert.match(text, /col 1.*2/);
});

test('summary flags a clamped coordinate', async () => {
  const s = await computeMapInterpolation('map_1', MAP_WITH_XDF_AXES, MATRIX, 100, 2);
  assert.strictEqual(s.kind, 'ok');
  assert.match(describeInterpolation(s.result), /clamp/i);
});

// ---------------------------------------------------------------------------
// Axis domain label — the user cannot guess which domain their input is in
// ---------------------------------------------------------------------------

test('labels an XDF domain by its endpoint range', () => {
  const axis = resolveAxisBreakpoints([1000, 2000, 3000], 3);
  assert.strictEqual(describeAxisDomain(axis), '1000–3000');
});

test('labels an index domain as indices', () => {
  const axis = resolveAxisBreakpoints(null, 3);
  assert.strictEqual(describeAxisDomain(axis), 'index 0–2');
});

test('never renders a negative index for an empty axis', () => {
  const axis = resolveAxisBreakpoints(null, 0);
  assert.strictEqual(describeAxisDomain(axis), 'empty');
});

// ---------------------------------------------------------------------------
// Phase 1C strict ascending sequence classification and rejection
// ---------------------------------------------------------------------------

test('classifies all eight axis sequence shapes without sorting or mutating', () => {
  assert.strictEqual(classifyAxisSequence([10, 20, 30, 40], 4), 'strictly-ascending');
  assert.strictEqual(classifyAxisSequence([40, 30, 20, 10], 4), 'decreasing');
  assert.strictEqual(classifyAxisSequence([10, 20, 20, 40], 4), 'repeated');
  assert.strictEqual(classifyAxisSequence([25, 25, 25, 25], 4), 'constant');
  assert.strictEqual(classifyAxisSequence([10, 40, 20, 50], 4), 'non-monotonic');
  assert.strictEqual(classifyAxisSequence([500], 1), 'single-point');
  assert.strictEqual(classifyAxisSequence([], 3), 'empty');
  assert.strictEqual(classifyAxisSequence(null, 3), 'missing');
  assert.strictEqual(classifyAxisSequence([10, Number.NaN, 30], 3), 'non-finite');
});

test('resolveAxisBreakpoints, computeMapInterpolation, and bridgeInterpolateMapAt reject invalid sequences explicitly', async () => {
  const invalidCases: Array<{ name: string; vals: number[]; expectIssue: string }> = [
    { name: 'decreasing', vals: [3000, 2000, 1000], expectIssue: 'decreasing' },
    { name: 'repeated', vals: [1000, 2000, 2000], expectIssue: 'repeated' },
    { name: 'constant', vals: [1000, 1000, 1000], expectIssue: 'constant' },
    { name: 'non-monotonic', vals: [1000, 3000, 2000], expectIssue: 'non-monotonic' },
  ];

  for (const tc of invalidCases) {
    const bp = resolveAxisBreakpoints(tc.vals, 3);
    assert.strictEqual(bp.source, 'index', `${tc.name} must not become xdf source`);
    assert.deepStrictEqual(bp.values, [0, 1, 2]);
    assert.strictEqual(bp.sequenceKind, tc.expectIssue);
    assert.ok(bp.rejectedReason);

    const interpState = await computeMapInterpolation(
      'map_invalid_seq',
      { rows: 2, cols: 3, xAxisValues: tc.vals, yAxisValues: [1, 2] },
      MATRIX,
      2000,
      1.5
    );
    assert.strictEqual(interpState.kind, 'unsupported-axis');
    assert.match(interpState.message, /strictly ascending/i);

    const rawBridge = await bridgeInterpolateMapAt('map_invalid_seq', MATRIX, tc.vals, [1, 2], 2000, 1.5);
    assert.strictEqual(rawBridge, null, `${tc.name} bridge fallback must refuse interpolation`);
  }

  // Non-monotonic physical axis detected even when interpolationAxes.x was nulled out by resolveEffectiveMapAxes.
  const viaRawSeq = await computeMapInterpolation(
    'map_raw_nonmono',
    {
      rows: 2,
      cols: 3,
      xAxisValues: null,
      yAxisValues: [1, 2],
      xAxisRawSequence: [100, 300, 200],
    },
    MATRIX,
    200,
    1.5
  );
  assert.strictEqual(viaRawSeq.kind, 'unsupported-axis');
  assert.match(viaRawSeq.message, /non-monotonic/i);

  // Matrix or axis scaling failure explicitly disables interpolation.
  const convErrState = await computeMapInterpolation(
    'map_conv_err',
    {
      rows: 2,
      cols: 3,
      xAxisValues: [1000, 2000, 3000],
      yAxisValues: [1, 2],
      matrixConversionError: 'Division by zero',
    },
    MATRIX,
    2000,
    1.5
  );
  assert.strictEqual(convErrState.kind, 'unsupported-axis');
  assert.match(convErrState.message, /conversion failed/i);
});

test('Phase 1C Remediation: all 11 axis states independently on X and Y of asymmetric 3x4 map match Rust strictness', async () => {
  const matrix3x4 = [
    [10, 20, 30, 40],
    [50, 60, 70, 80],
    [90, 100, 110, 120],
  ];
  const validMap: InterpolatableMap = {
    rows: 3,
    cols: 4,
    xAxisValues: [100, 200, 300, 400],
    yAxisValues: [10, 20, 30],
    xAxisProvenance: 'rom_backed',
    yAxisProvenance: 'rom_backed',
  };

  assert.strictEqual(evaluateMapInterpolationSupport(validMap), null);
  const okRes = await computeMapInterpolation('asym_3x4', validMap, matrix3x4, 250, 15);
  assert.strictEqual(okRes.kind, 'ok');
  assert.strictEqual(okRes.result.value, 45);
  assert.strictEqual(okRes.axisSource.x, 'xdf');
  assert.strictEqual(okRes.axisSource.y, 'xdf');

  const xCases: Array<{ name: string; patch: Partial<InterpolatableMap>; expect: RegExp }> = [
    { name: 'x_descending', patch: { xAxisValues: [400, 300, 200, 100] }, expect: /decreasing/i },
    { name: 'x_non_monotonic', patch: { xAxisValues: [100, 300, 200, 400] }, expect: /non-monotonic/i },
    { name: 'x_repeated', patch: { xAxisValues: [100, 200, 200, 400] }, expect: /repeated/i },
    { name: 'x_constant', patch: { xAxisValues: [100, 100, 100, 100] }, expect: /constant/i },
    { name: 'x_one_point', patch: { xAxisValues: [100] }, expect: /breakpoint count/i },
    { name: 'x_empty', patch: { xAxisValues: [] }, expect: /empty/i },
    { name: 'x_missing', patch: { xAxisValues: null, xAxisProvenance: 'missing' }, expect: /missing/i },
    { name: 'x_virtual', patch: { xAxisValues: null, xAxisProvenance: 'virtual' }, expect: /virtual/i },
    { name: 'x_conv_err', patch: { xAxisConversionError: 'Division by zero' }, expect: /conversion failed/i },
    {
      name: 'x_oob_reason',
      patch: { xAxisValues: null, xAxisStateReason: 'ROM-backed axis at 0x300 exceeds ROM bounds' },
      expect: /exceeds ROM bounds/i,
    },
  ];

  for (const tc of xCases) {
    const m: InterpolatableMap = { ...validMap, ...tc.patch };
    const reason = evaluateMapInterpolationSupport(m);
    assert.ok(reason, `${tc.name} evaluateMapInterpolationSupport must reject`);
    assert.match(reason, tc.expect, `${tc.name} reason mismatch: ${reason}`);
    const res = await computeMapInterpolation('asym_3x4', m, matrix3x4, 150, 15);
    assert.strictEqual(res.kind, 'unsupported-axis', `${tc.name} must not fall back`);
  }

  const yCases: Array<{ name: string; patch: Partial<InterpolatableMap>; expect: RegExp }> = [
    { name: 'y_descending', patch: { yAxisValues: [30, 20, 10] }, expect: /decreasing/i },
    { name: 'y_non_monotonic', patch: { yAxisValues: [10, 30, 20] }, expect: /non-monotonic/i },
    { name: 'y_repeated', patch: { yAxisValues: [10, 20, 20] }, expect: /repeated/i },
    { name: 'y_constant', patch: { yAxisValues: [20, 20, 20] }, expect: /constant/i },
    { name: 'y_one_point', patch: { yAxisValues: [10] }, expect: /breakpoint count/i },
    { name: 'y_empty', patch: { yAxisValues: [] }, expect: /empty/i },
    { name: 'y_missing', patch: { yAxisValues: null, yAxisProvenance: 'missing' }, expect: /missing/i },
    { name: 'y_virtual', patch: { yAxisValues: null, yAxisProvenance: 'virtual' }, expect: /virtual/i },
    { name: 'y_conv_err', patch: { yAxisConversionError: 'Division by zero' }, expect: /conversion failed/i },
    {
      name: 'y_oob_reason',
      patch: { yAxisValues: null, yAxisStateReason: 'ROM-backed axis at 0x300 exceeds ROM bounds' },
      expect: /exceeds ROM bounds/i,
    },
  ];

  for (const tc of yCases) {
    const m: InterpolatableMap = { ...validMap, ...tc.patch };
    const reason = evaluateMapInterpolationSupport(m);
    assert.ok(reason, `${tc.name} evaluateMapInterpolationSupport must reject`);
    assert.match(reason, tc.expect, `${tc.name} reason mismatch: ${reason}`);
    const res = await computeMapInterpolation('asym_3x4', m, matrix3x4, 150, 15);
    assert.strictEqual(res.kind, 'unsupported-axis', `${tc.name} must not fall back`);
  }
});

test('Phase 1C Remediation: desktop Tauri interpolation errors propagate instead of falling back to JS', async () => {
  const g = globalThis as unknown as {
    window?: Record<string, unknown>;
    isTauri?: boolean;
  };
  const prevWindow = g.window;
  const prevIsTauri = g.isTauri;
  let invokeCount = 0;
  g.isTauri = true;
  g.window = {
    __TAURI_INTERNALS__: {
      invoke: async () => {
        invokeCount += 1;
        throw new Error('Interpolation disabled by backend policy');
      },
    },
  };
  try {
    await assert.rejects(
      () => bridgeInterpolateMapAt('map_1', MATRIX, [1000, 2000, 3000], [1, 2], 2000, 2),
      /Interpolation disabled by backend policy/
    );
    const state = await computeMapInterpolation('map_1', MAP_WITH_XDF_AXES, MATRIX, 2000, 2);
    assert.strictEqual(state.kind, 'error');
    if (state.kind === 'error') {
      assert.match(state.message, /Interpolation disabled by backend policy/);
    }
    assert.strictEqual(invokeCount, 2);
  } finally {
    g.window = prevWindow;
    g.isTauri = prevIsTauri;
  }
});

test('Phase 1C.6: physical interpolation closes silent 0..N-1 fallback and rejects ragged/non-finite matrices', async () => {
  // Stale labels_from_rom on inferred axis rejected in both evaluator and computeMapInterpolation.
  const staleInferred: InterpolatableMap = {
    rows: 2,
    cols: 3,
    xAxisValues: [100, 200, 300],
    yAxisValues: [1, 2],
    xAxisProvenance: 'inferred',
    xAxisLabelsFromRom: true,
    yAxisProvenance: 'rom_backed',
  };
  assert.match(evaluateMapInterpolationSupport(staleInferred) ?? '', /stale ROM-derived labels/i);
  const staleRes = await computeMapInterpolation('m_stale', staleInferred, MATRIX, 150, 1.5);
  assert.strictEqual(staleRes.kind, 'unsupported-axis');

  // Ragged 2D matrices & non-finite cells rejected instead of silently interpolating.
  const ragged = [
    [10, 20, 30],
    [40, 50],
  ];
  assert.strictEqual(
    await bridgeInterpolateMapAt('ragged', ragged, [100, 200, 300], [1, 2], 150, 1.5),
    null
  );
  assert.strictEqual(await bridgeInterpolateMapAtIndex('ragged', ragged, 1, 1), null);
  const nanMat = [
    [10, Number.NaN, 30],
    [40, 50, 60],
  ];
  assert.strictEqual(
    await bridgeInterpolateMapAt('nan', nanMat, [100, 200, 300], [1, 2], 150, 1.5),
    null
  );
  assert.strictEqual(await bridgeInterpolateMapAtIndex('nan', nanMat, 1, 1), null);
});
