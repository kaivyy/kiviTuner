import type { TelemetryFrame } from '../types/telemetry.ts';
import {
  bridgeComputeZHistogram,
  type ZHistogramResult,
} from './bridge/toolkitBridge.ts';

export type HistogramOverlayMode = 'off' | 'mean' | 'min' | 'max' | 'delta' | 'count';

export type TelemetryZChannel =
  | 'afr'
  | 'ignition_advance_deg'
  | 'injector_pulse_width_ms'
  | 'map_kpa'
  | 'tps'
  | 'ect_c'
  | 'iat_c'
  | 'battery_volts';

export const TELEMETRY_Z_CHANNELS: Array<{ id: TelemetryZChannel; label: string }> = [
  { id: 'afr', label: 'AFR' },
  { id: 'ignition_advance_deg', label: 'Ign Adv (deg)' },
  { id: 'injector_pulse_width_ms', label: 'Inj PW (ms)' },
  { id: 'map_kpa', label: 'MAP (kPa)' },
  { id: 'tps', label: 'TPS (%)' },
  { id: 'ect_c', label: 'ECT (C)' },
  { id: 'iat_c', label: 'IAT (C)' },
  { id: 'battery_volts', label: 'Batt (V)' },
];

export interface ZHistogramCellStats {
  hits: number;
  min: number;
  max: number;
  sum: number;
  mean: number;
}

export interface ZHistogramState {
  grid: Array<Array<ZHistogramCellStats | null>>;
  totalSamples: number;
  maxHits: number;
}

export function createZHistogramState(rows: number, cols: number): ZHistogramState {
  const safeRows = Math.max(0, rows);
  const safeCols = Math.max(0, cols);
  return {
    grid: Array.from({ length: safeRows }, () =>
      Array.from({ length: safeCols }, () => null)
    ),
    totalSamples: 0,
    maxHits: 0,
  };
}

export function extractTelemetryZValue(
  frame: TelemetryFrame,
  channel: TelemetryZChannel
): number | null {
  const raw = frame[channel];
  return typeof raw === 'number' && Number.isFinite(raw) ? raw : null;
}

/**
 * Nearest-breakpoint lookup matching `kivi_telemetry::histogram::HistogramTracer::find_axis_index`.
 */
export function findNearestAxisIndex(axis: number[], val: number): number {
  if (axis.length === 0 || !Number.isFinite(val)) return 0;
  let bestIdx = 0;
  let bestDist = Number.POSITIVE_INFINITY;
  for (let i = 0; i < axis.length; i++) {
    const bp = axis[i];
    if (!Number.isFinite(bp)) continue;
    const dist = Math.abs(bp - val);
    if (dist < bestDist) {
      bestDist = dist;
      bestIdx = i;
    }
  }
  return bestIdx;
}

export function recordZHistogramCell(
  prev: ZHistogramState,
  row: number,
  col: number,
  feedbackVal: number
): ZHistogramState {
  if (!Number.isFinite(feedbackVal)) return prev;
  if (row < 0 || row >= prev.grid.length) return prev;
  if (col < 0 || col >= (prev.grid[row]?.length ?? 0)) return prev;

  const existing = prev.grid[row][col];
  const nextCell: ZHistogramCellStats = existing
    ? {
        hits: existing.hits + 1,
        min: Math.min(existing.min, feedbackVal),
        max: Math.max(existing.max, feedbackVal),
        sum: existing.sum + feedbackVal,
        mean: (existing.sum + feedbackVal) / (existing.hits + 1),
      }
    : {
        hits: 1,
        min: feedbackVal,
        max: feedbackVal,
        sum: feedbackVal,
        mean: feedbackVal,
      };

  const nextRow = prev.grid[row].slice();
  nextRow[col] = nextCell;
  const nextGrid = prev.grid.slice();
  nextGrid[row] = nextRow;

  return {
    grid: nextGrid,
    totalSamples: prev.totalSamples + 1,
    maxHits: Math.max(prev.maxHits, nextCell.hits),
  };
}

export function batchBuildZHistogram(
  rowAxis: number[],
  colAxis: number[],
  frames: TelemetryFrame[],
  rowSelector: (f: TelemetryFrame) => number,
  colSelector: (f: TelemetryFrame) => number,
  zChannel: TelemetryZChannel
): ZHistogramState {
  const rows = rowAxis.length;
  const cols = colAxis.length;
  const grid: Array<Array<ZHistogramCellStats | null>> = Array.from({ length: rows }, () =>
    Array.from({ length: cols }, () => null)
  );
  let totalSamples = 0;
  let maxHits = 0;

  if (rows === 0 || cols === 0) return { grid, totalSamples: 0, maxHits: 0 };

  for (const frame of frames) {
    const xVal = colSelector(frame);
    const yVal = rowSelector(frame);
    const zVal = extractTelemetryZValue(frame, zChannel);
    if (zVal === null || !Number.isFinite(xVal) || !Number.isFinite(yVal)) continue;
    const r = findNearestAxisIndex(rowAxis, yVal);
    const c = findNearestAxisIndex(colAxis, xVal);
    const existing = grid[r][c];
    const nextCell: ZHistogramCellStats = existing
      ? {
          hits: existing.hits + 1,
          min: Math.min(existing.min, zVal),
          max: Math.max(existing.max, zVal),
          sum: existing.sum + zVal,
          mean: (existing.sum + zVal) / (existing.hits + 1),
        }
      : {
          hits: 1,
          min: zVal,
          max: zVal,
          sum: zVal,
          mean: zVal,
        };
    grid[r][c] = nextCell;
    totalSamples += 1;
    if (nextCell.hits > maxHits) maxHits = nextCell.hits;
  }

  return { grid, totalSamples, maxHits };
}

export function formatHistogramOverlayValue(
  stats: ZHistogramCellStats,
  targetValue: number,
  mode: HistogramOverlayMode,
  decimals: number
): string | null {
  if (mode === 'off' || stats.hits <= 0) return null;
  const dec = Math.max(0, Math.min(4, decimals));
  if (mode === 'count') return `${stats.hits}x`;
  if (mode === 'mean') return stats.mean.toFixed(dec);
  if (mode === 'min') return stats.min.toFixed(dec);
  if (mode === 'max') return stats.max.toFixed(dec);
  if (mode === 'delta') {
    const delta = stats.mean - targetValue;
    return `${delta >= 0 ? '+' : ''}${delta.toFixed(dec)}`;
  }
  return null;
}

/** Converts a Rust `compute_z_histogram` IPC response into a `ZHistogramState`. */
export function zHistogramResultToState(
  res: ZHistogramResult,
  rows: number,
  cols: number
): ZHistogramState {
  const safeRows = Math.max(0, rows);
  const safeCols = Math.max(0, cols);
  const grid = Array.from({ length: safeRows }, () =>
    Array.from({ length: safeCols }, () => null as ZHistogramCellStats | null)
  );
  let maxHits = 0;
  for (const cell of res.cells) {
    if (cell.row < 0 || cell.row >= safeRows || cell.col < 0 || cell.col >= safeCols) {
      continue;
    }
    grid[cell.row][cell.col] = {
      hits: cell.hits,
      min: cell.min,
      max: cell.max,
      sum: cell.mean * cell.hits,
      mean: cell.mean,
    };
    if (cell.hits > maxHits) {
      maxHits = cell.hits;
    }
  }
  return {
    grid,
    totalSamples: res.total_samples,
    maxHits,
  };
}

/**
 * Single-authority Z-histogram evaluator: uses Rust `compute_z_histogram` on desktop
 * and falls back to browser JS only when the desktop IPC handler is unavailable.
 */
export async function computeZHistogramUnified(params: {
  rowAxis: number[];
  colAxis: number[];
  frames: TelemetryFrame[];
  rowSelector: (f: TelemetryFrame) => number;
  colSelector: (f: TelemetryFrame) => number;
  channel: TelemetryZChannel;
  targetTable?: number[][] | null;
}): Promise<ZHistogramState> {
  const { rowAxis, colAxis, frames, rowSelector, colSelector, channel, targetTable } = params;
  if (rowAxis.length === 0 || colAxis.length === 0 || frames.length === 0) {
    return createZHistogramState(rowAxis.length, colAxis.length);
  }
  const samples: Array<[number, number, number]> = [];
  for (const f of frames) {
    const rVal = rowSelector(f);
    const cVal = colSelector(f);
    const zVal = extractTelemetryZValue(f, channel);
    if (
      zVal !== null &&
      typeof rVal === 'number' &&
      Number.isFinite(rVal) &&
      typeof cVal === 'number' &&
      Number.isFinite(cVal)
    ) {
      samples.push([rVal, cVal, zVal]);
    }
  }
  if (samples.length === 0) {
    return createZHistogramState(rowAxis.length, colAxis.length);
  }

  const desktopRes = await bridgeComputeZHistogram(rowAxis, colAxis, samples, targetTable ?? null);
  if (desktopRes !== null) {
    return zHistogramResultToState(desktopRes, rowAxis.length, colAxis.length);
  }
  return batchBuildZHistogram(rowAxis, colAxis, frames, rowSelector, colSelector, channel);
}
