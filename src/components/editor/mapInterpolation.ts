/**
 * Read-only map interpolation controller.
 *
 * ## Coordinate domain
 *
 * Physical interpolation (`computeMapInterpolation` with default `coordinateMode: 'physical'`)
 * requires finite, valid engineering Z values and finite, strictly ascending physical
 * breakpoints matching `rows`/`cols` on BOTH axes. Missing, virtual, unsupported, out-of-range,
 * conversion-failed, single-point, constant, decreasing, repeated, or non-monotonic axes are
 * rejected consistently in both TypeScript (`evaluateMapInterpolationSupport`) and Rust
 * (`validate_physical_interpolation_axis` in `analysis.rs`) — never sorted and never
 * silently replaced with `0..N-1` index coordinates.
 *
 * Explicit index-space interpolation (`coordinateMode: 'index'`) is kept strictly separate
 * via `bridgeInterpolateMapAtIndex`.
 *
 * ## What this module deliberately does not do
 *
 * It does not read `generateAxisLabels` (`src/lib/matrixRom.ts`), which
 * synthesises plausible-looking RPM/TPS ranges that are not present in the XDF.
 * Feeding those to the backend would query a coordinate domain the ROM does not
 * have.
 *
 * The result is never written back to a table; interpolation is an observation.
 */

import {
  bridgeInterpolateMapAt,
  bridgeInterpolateMapAtIndex,
  type MapInterpolationResult,
} from '../../lib/tauriBridge.ts';
import type { AxisProvenance } from '../../types/kivi.ts';

/** Axis domain actually used for a query. */
export type AxisSource = 'xdf' | 'index';

export type AxisSequenceKind =
  | 'strictly-ascending'
  | 'missing'
  | 'empty'
  | 'single-point'
  | 'length-mismatch'
  | 'non-finite'
  | 'constant'
  | 'decreasing'
  | 'repeated'
  | 'non-monotonic';

/** Minimal shape of a map the controller needs; avoids depending on the full `MapDef`. */
export interface InterpolatableMap {
  rows: number;
  cols: number;
  xAxisValues: number[] | null;
  yAxisValues: number[] | null;
  xAxisRawSequence?: number[] | null;
  yAxisRawSequence?: number[] | null;
  xAxisConversionError?: string | null;
  yAxisConversionError?: string | null;
  xAxisProvenance?: AxisProvenance | null;
  yAxisProvenance?: AxisProvenance | null;
  xAxisStateReason?: string | null;
  yAxisStateReason?: string | null;
  xAxisLabelsFromRom?: boolean | null;
  yAxisLabelsFromRom?: boolean | null;
  xAxisAddress?: number | null;
  yAxisAddress?: number | null;
  xAxisInBounds?: boolean | null;
  yAxisInBounds?: boolean | null;
  matrixConversionError?: string | null;
}

export interface ComputeMapInterpolationOptions {
  coordinateMode?: 'physical' | 'index';
}

export type MapInterpolationState =
  | {
      kind: 'ok';
      result: MapInterpolationResult;
      axisSource: { x: AxisSource; y: AxisSource };
      axisValues: { x: number[]; y: number[] };
    }
  | { kind: 'no-map'; message: string }
  | { kind: 'invalid-coordinate'; message: string }
  | { kind: 'degenerate'; message: string }
  | { kind: 'dimension-mismatch'; message: string }
  | { kind: 'unsupported-axis'; message: string }
  | { kind: 'error'; message: string };

/**
 * Classifies an axis coordinate sequence relative to `expectedLen` without
 * sorting, deduplicating, or normalizing values.
 */
export function classifyAxisSequence(
  values: number[] | null | undefined,
  expectedLen: number
): AxisSequenceKind {
  if (!Array.isArray(values)) return 'missing';
  if (values.length === 0) return 'empty';
  if (values.some((v) => typeof v !== 'number' || !Number.isFinite(v))) {
    return 'non-finite';
  }
  if (values.length === 1) {
    return expectedLen <= 1 ? 'single-point' : 'length-mismatch';
  }
  if (values.length !== expectedLen) return 'length-mismatch';

  let strictAsc = true;
  let allEqual = true;
  let nonIncreasing = true;
  let nonDecreasing = true;
  for (let i = 1; i < values.length; i++) {
    if (!(values[i] > values[i - 1])) strictAsc = false;
    if (values[i] !== values[i - 1]) allEqual = false;
    if (values[i] > values[i - 1]) nonIncreasing = false;
    if (values[i] < values[i - 1]) nonDecreasing = false;
  }
  if (strictAsc) return 'strictly-ascending';
  if (allEqual) return 'constant';
  if (nonIncreasing) return 'decreasing';
  if (nonDecreasing) return 'repeated';
  return 'non-monotonic';
}

export function describeUnsupportedSequence(axisLabel: 'X' | 'Y', kind: AxisSequenceKind): string | null {
  switch (kind) {
    case 'missing':
      return `${axisLabel} axis is missing (no physical breakpoints); strictly ascending breakpoints are required for physical interpolation.`;
    case 'empty':
      return `${axisLabel} axis has no breakpoints (empty); strictly ascending breakpoints are required for physical interpolation.`;
    case 'single-point':
      return `${axisLabel} axis has only a single breakpoint; at least 2 strictly ascending breakpoints are required.`;
    case 'length-mismatch':
      return `${axisLabel} axis breakpoint count does not match map dimensions; physical interpolation is disabled.`;
    case 'constant':
      return `${axisLabel} axis breakpoints are constant (zero span); physical values are preserved for display, but strictly ascending breakpoints are required for interpolation.`;
    case 'decreasing':
      return `${axisLabel} axis breakpoints are decreasing; physical values are preserved for display, but strictly ascending breakpoints are required for interpolation.`;
    case 'repeated':
      return `${axisLabel} axis breakpoints contain repeated values; physical values are preserved for display, but strictly ascending breakpoints are required for interpolation.`;
    case 'non-monotonic':
      return `${axisLabel} axis breakpoints are non-monotonic; physical values are preserved for display, but strictly ascending breakpoints are required for interpolation.`;
    case 'non-finite':
      return `${axisLabel} axis contains non-finite values and cannot be interpolated.`;
    case 'strictly-ascending':
    default:
      return null;
  }
}

function evaluateSinglePhysicalAxisSupport(
  axisLabel: 'X' | 'Y',
  expectedLen: number,
  values: number[] | null,
  rawSequence: number[] | null | undefined,
  conversionError: string | null | undefined,
  provenance: AxisProvenance | null | undefined,
  stateReason: string | null | undefined,
  labelsFromRom?: boolean | null,
  address?: number | null,
  inBounds?: boolean | null
): string | null {
  if (conversionError) {
    return `Interpolation disabled: ${axisLabel} axis scaling conversion failed (${conversionError}).`;
  }
  if (stateReason && stateReason.trim().length > 0) {
    return `Interpolation disabled: ${axisLabel} axis is unavailable (${stateReason}).`;
  }
  if (provenance === 'virtual') {
    return `Interpolation disabled: ${axisLabel} axis is virtual and has no physical breakpoints.`;
  }
  if (provenance === 'missing') {
    return `Interpolation disabled: ${axisLabel} axis is missing (no physical breakpoints).`;
  }
  if (provenance === 'unsupported') {
    return `Interpolation disabled: ${axisLabel} axis definition is unsupported for physical interpolation.`;
  }
  if (labelsFromRom && provenance !== undefined && provenance !== null && provenance !== 'rom_backed') {
    return `Interpolation disabled: ${axisLabel} axis carries stale ROM-derived labels without ROM backing.`;
  }
  if (provenance === 'rom_backed') {
    if (address !== undefined && address !== null && address <= 0) {
      return `Interpolation disabled: ${axisLabel} axis references offset 0x00 (no valid ROM address).`;
    }
    if (inBounds === false) {
      return `Interpolation disabled: ${axisLabel} axis exceeds loaded ROM bounds.`;
    }
  }
  const candidate = rawSequence && rawSequence.length > 0 ? rawSequence : values;
  return describeUnsupportedSequence(axisLabel, classifyAxisSequence(candidate, expectedLen));
}

/**
 * Single frontend source of truth matching backend `validate_physical_interpolation_axis`.
 * Returns `null` only when the map supports physical 2D interpolation; otherwise returns an
 * actionable explanation used identically by UI disabled state (`interpDisabledReason`) and
 * `computeMapInterpolation`.
 */
export function evaluateMapInterpolationSupport(map: InterpolatableMap | null): string | null {
  if (!map) return 'No map selected.';
  if (map.rows < 2 || map.cols < 2) {
    return `A ${map.rows}×${map.cols} map has no 2D interval to interpolate over.`;
  }
  if (map.matrixConversionError) {
    return 'Interpolation disabled: map engineering conversion failed (raw values preserved). Fix the map scaling equation to enable interpolation.';
  }
  const xReason = evaluateSinglePhysicalAxisSupport(
    'X',
    map.cols,
    map.xAxisValues,
    map.xAxisRawSequence,
    map.xAxisConversionError,
    map.xAxisProvenance,
    map.xAxisStateReason,
    map.xAxisLabelsFromRom,
    map.xAxisAddress,
    map.xAxisInBounds
  );
  if (xReason) return xReason;

  const yReason = evaluateSinglePhysicalAxisSupport(
    'Y',
    map.rows,
    map.yAxisValues,
    map.yAxisRawSequence,
    map.yAxisConversionError,
    map.yAxisProvenance,
    map.yAxisStateReason,
    map.yAxisLabelsFromRom,
    map.yAxisAddress,
    map.yAxisInBounds
  );
  if (yReason) return yReason;

  return null;
}

/**
 * Resolves axis breakpoints for display/domain labels (`1000–4000` vs `index 0–3`).
 * Physical interpolation itself rejects non-strictly-ascending axes via `evaluateMapInterpolationSupport`.
 */
export function resolveAxisBreakpoints(
  values: number[] | null | undefined,
  len: number
): {
  values: number[];
  source: AxisSource;
  sequenceKind: AxisSequenceKind;
  rejectedReason: string | null;
} {
  const sequenceKind = classifyAxisSequence(values, len);
  if (Array.isArray(values) && len >= 2 && sequenceKind === 'strictly-ascending') {
    return {
      values: values.slice(),
      source: 'xdf',
      sequenceKind,
      rejectedReason: null,
    };
  }
  return {
    values: Array.from({ length: Math.max(0, len) }, (_, i) => i),
    source: 'index',
    sequenceKind,
    rejectedReason: describeUnsupportedSequence('X', sequenceKind),
  };
}

/**
 * Interpolates `matrix` at engineering coordinate `(x, y)` (default `'physical'` mode) or
 * explicit cell indices when `{ coordinateMode: 'index' }` is specified.
 */
export async function computeMapInterpolation(
  mapId: string,
  map: InterpolatableMap | null,
  matrix: number[][] | null,
  x: number,
  y: number,
  options: ComputeMapInterpolationOptions = {}
): Promise<MapInterpolationState> {
  const coordinateMode = options.coordinateMode ?? 'physical';
  if (!mapId) {
    return { kind: 'no-map', message: 'No map selected.' };
  }

  if (!map) {
    return { kind: 'no-map', message: 'No map selected.' };
  }

  if (!matrix || matrix.length === 0) {
    return { kind: 'no-map', message: 'No map data available to interpolate.' };
  }

  if (!Number.isFinite(x) || !Number.isFinite(y)) {
    return {
      kind: 'invalid-coordinate',
      message: 'Coordinates must be finite numbers.',
    };
  }

  if (map.rows < 2 || map.cols < 2) {
    return {
      kind: 'degenerate',
      message: `A ${map.rows}×${map.cols} map has no interval to interpolate over.`,
    };
  }

  if (matrix.length !== map.rows || matrix.some((row) => row.length !== map.cols)) {
    return {
      kind: 'dimension-mismatch',
      message: 'Map matrix shape does not match the map definition.',
    };
  }

  if (coordinateMode === 'index') {
    if (map.matrixConversionError) {
      return {
        kind: 'unsupported-axis',
        message:
          'Interpolation disabled: map engineering conversion failed (raw values preserved). Fix the map scaling equation to enable interpolation.',
      };
    }
    const xIdx = Array.from({ length: map.cols }, (_, i) => i);
    const yIdx = Array.from({ length: map.rows }, (_, i) => i);
    try {
      const result = await bridgeInterpolateMapAtIndex(mapId, matrix, x, y);
      if (!result) {
        return { kind: 'error', message: 'Index interpolation unavailable for this map.' };
      }
      if (!Number.isFinite(result.value)) {
        return { kind: 'error', message: 'Interpolation produced a non-finite value.' };
      }
      return {
        kind: 'ok',
        result,
        axisSource: { x: 'index', y: 'index' },
        axisValues: { x: xIdx, y: yIdx },
      };
    } catch (err) {
      return {
        kind: 'error',
        message: err instanceof Error ? err.message : String(err),
      };
    }
  }

  const unsupportedMsg = evaluateMapInterpolationSupport(map);
  if (unsupportedMsg) {
    return { kind: 'unsupported-axis', message: unsupportedMsg };
  }

  const xCandidate =
    map.xAxisValues && map.xAxisValues.length > 0 ? map.xAxisValues : map.xAxisRawSequence;
  const yCandidate =
    map.yAxisValues && map.yAxisValues.length > 0 ? map.yAxisValues : map.yAxisRawSequence;
  const xAxis = resolveAxisBreakpoints(xCandidate, map.cols);
  const yAxis = resolveAxisBreakpoints(yCandidate, map.rows);
  if (xAxis.source !== 'xdf' || yAxis.source !== 'xdf') {
    return {
      kind: 'unsupported-axis',
      message:
        xAxis.source !== 'xdf'
          ? describeUnsupportedSequence('X', xAxis.sequenceKind) ??
            'X axis is unavailable for physical interpolation.'
          : describeUnsupportedSequence('Y', yAxis.sequenceKind) ??
            'Y axis is unavailable for physical interpolation.',
    };
  }

  try {
    const result = await bridgeInterpolateMapAt(
      mapId,
      matrix,
      xAxis.values,
      yAxis.values,
      x,
      y
    );

    if (!result) {
      return {
        kind: 'error',
        message: 'Interpolation unavailable for this map.',
      };
    }

    if (!Number.isFinite(result.value)) {
      return {
        kind: 'error',
        message: 'Interpolation produced a non-finite value.',
      };
    }

    return {
      kind: 'ok',
      result,
      axisSource: { x: xAxis.source, y: yAxis.source },
      axisValues: { x: xAxis.values, y: yAxis.values },
    };
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    if (/scaling|monotonic|ascending|unsupported/i.test(msg)) {
      return { kind: 'unsupported-axis', message: msg };
    }
    return {
      kind: 'error',
      message: msg,
    };
  }
}

/**
 * Human label for the domain an axis query must be expressed in.
 *
 * The user cannot tell from the UI whether to type an engineering value or a
 * cell index, so the panel states it. An empty axis has no valid index at all —
 * rendering `index 0–-1` there would invite a query that cannot succeed.
 */
export function describeAxisDomain(axis: { values: number[]; source: AxisSource }): string {
  if (axis.values.length === 0) return 'empty';
  if (axis.source === 'index') return `index 0–${axis.values.length - 1}`;
  return `${axis.values[0]}–${axis.values[axis.values.length - 1]}`;
}

/**
 * One-line summary of an interpolation result.
 *
 * The bracketing cells are named so the user can confirm the value came from
 * where they expected, and clamping is stated because a clamped value is an
 * extrapolation the ROM does not actually contain.
 */
export function describeInterpolation(result: MapInterpolationResult): string {
  const value = result.value.toFixed(1);
  const cells = `col ${result.x_low}–${result.x_high}, row ${result.y_low}–${result.y_high}`;

  const notes: string[] = [];
  if (result.x_clamped || result.y_clamped) {
    const axes = [result.x_clamped ? 'X' : null, result.y_clamped ? 'Y' : null]
      .filter(Boolean)
      .join(' and ');
    notes.push(`${axes} clamped to the axis range`);
  }

  return notes.length > 0 ? `${value} (${cells}); ${notes.join(', ')}` : `${value} (${cells})`;
}
