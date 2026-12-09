import type { MapDef } from '../../types/kivi.ts';
import type {
  AutoTuneConfig,
  CellRecommendation,
  RecommendationReport,
} from '../../types/correlation.ts';
import {
  evaluateMapEligibility,
  evaluateCellEligibility,
} from '../../lib/autotuneEligibility.ts';

export type ReviewStatusBadgeType =
  | 'Ready'
  | 'NoChange'
  | 'Clamped'
  | 'HighVariance'
  | 'InsufficientEvidence'
  | 'BlockedCategory'
  | 'Invalid';

export interface StatusBadgeViewModel {
  status: ReviewStatusBadgeType;
  label: string;
  badgeClass: string;
}

export interface CellRecommendationRowViewModel {
  row: number;
  col: number;
  coordinateLabel: string;
  currentValueStr: string;
  proposedValueStr: string;
  deltaPercentageStr: string;
  sampleCountStr: string;
  measuredAfrStr: string;
  targetAfrStr: string;
  stdDevStr: string;
  isEligible: boolean;
  canSelect: boolean;
  isSelected: boolean;
  statusBadge: StatusBadgeViewModel;
  warningText: string | null;
}

/**
 * Formats an AFR value strictly, distinguishing unavailable (null) from numeric zero.
 */
export function formatAfrValue(val: number | null | undefined): string {
  if (val === null || val === undefined) {
    return '--';
  }
  if (!Number.isFinite(val)) {
    return '--';
  }
  return `${val.toFixed(2)}:1`;
}

/**
 * Formats a CellRecommendation into a comprehensive View Model for table rendering.
 */
export function formatCellRecommendationRow(params: {
  rec: CellRecommendation;
  mapDef: MapDef;
  config: AutoTuneConfig;
  isSelected: boolean;
}): CellRecommendationRowViewModel {
  const { rec, mapDef, config, isSelected } = params;

  const mapEligibility = evaluateMapEligibility(mapDef);
  const cellEligibility = evaluateCellEligibility(rec, mapDef, config);

  const isEligible = mapEligibility.isEligible && cellEligibility.isEligible;
  const canSelect = isEligible && rec.status !== 'InsufficientEvidence';

  let statusBadge: StatusBadgeViewModel;
  if (!mapEligibility.isEligible) {
    statusBadge = {
      status: 'BlockedCategory',
      label: 'Blocked: Incompatible Map',
      badgeClass: 'bg-kiviRed/10 text-kiviRed border border-kiviRed/40',
    };
  } else if (rec.status === 'InsufficientEvidence') {
    statusBadge = {
      status: 'InsufficientEvidence',
      label: 'Insufficient Evidence',
      badgeClass: 'bg-kiviElevated text-kiviMuted border border-kiviBorder/70',
    };
  } else if (!cellEligibility.isEligible) {
    statusBadge = {
      status: 'Invalid',
      label: 'Invalid Recommendation',
      badgeClass: 'bg-kiviRed/10 text-kiviRed border border-kiviRed/40',
    };
  } else if (rec.status === 'NoChange') {
    statusBadge = {
      status: 'NoChange',
      label: 'On Target (No Change)',
      badgeClass: 'bg-kiviElevated text-kiviGreen border border-kiviBorder/70',
    };
  } else if (rec.status === 'HighVarianceWarning') {
    statusBadge = {
      status: 'HighVariance',
      label: 'High Variance Warning',
      badgeClass: 'bg-kiviWarn/15 text-kiviWarn border border-kiviWarn/40',
    };
  } else if (rec.is_clamped) {
    statusBadge = {
      status: 'Clamped',
      label: `Clamped (${rec.delta_percentage >= 0 ? '+' : ''}${rec.delta_percentage.toFixed(1)}%)`,
      badgeClass: 'bg-kiviWarn/10 text-kiviWarn border border-kiviWarn/40',
    };
  } else {
    statusBadge = {
      status: 'Ready',
      label: 'Ready for Review',
      badgeClass: 'bg-kiviGreen/10 text-kiviGreen border border-kiviGreen/40',
    };
  }

  return {
    row: rec.row,
    col: rec.col,
    coordinateLabel: `Row ${rec.row}, Col ${rec.col}`,
    currentValueStr: `${rec.original_value.toFixed(1)} ${rec.unit}`,
    proposedValueStr: `${rec.proposed_value.toFixed(1)} ${rec.unit}`,
    deltaPercentageStr: `${rec.delta_percentage >= 0 ? '+' : ''}${rec.delta_percentage.toFixed(1)}%`,
    sampleCountStr: `${rec.sample_count}`,
    measuredAfrStr: formatAfrValue(rec.mean_measured_afr),
    targetAfrStr: formatAfrValue(rec.target_afr),
    stdDevStr: `±${rec.std_dev_afr.toFixed(2)}`,
    isEligible,
    canSelect,
    isSelected,
    statusBadge,
    warningText: rec.warning ?? (cellEligibility.reason ?? null),
  };
}

export interface ReviewSummaryStats {
  totalCells: number;
  eligibleCount: number;
  clampedCount: number;
  insufficientCount: number;
  selectedCount: number;
  expectedDeltaRangeStr: string;
}

/**
 * Computes aggregate summary metrics across the report.
 */
export function getReviewSummaryStats(params: {
  report: RecommendationReport | null;
  mapDef: MapDef | null;
  selectedCoords: { row: number; col: number }[];
  config: AutoTuneConfig;
}): ReviewSummaryStats {
  const { report, mapDef, selectedCoords, config } = params;

  if (!report || !mapDef || !evaluateMapEligibility(mapDef).isEligible) {
    return {
      totalCells: report?.cells.length ?? 0,
      eligibleCount: 0,
      clampedCount: 0,
      insufficientCount: 0,
      selectedCount: 0,
      expectedDeltaRangeStr: '--',
    };
  }

  let eligibleCount = 0;
  let clampedCount = 0;
  let insufficientCount = 0;

  const selectedKeySet = new Set(selectedCoords.map((c) => `${c.row}:${c.col}`));
  const seenSelectedKeys = new Set<string>();
  const selectedDeltas: number[] = [];

  for (const rec of report.cells) {
    const el = evaluateCellEligibility(rec, mapDef, config);
    if (el.isEligible) {
      eligibleCount++;
    }
    if (rec.is_clamped) {
      clampedCount++;
    }
    if (rec.status === 'InsufficientEvidence') {
      insufficientCount++;
    }

    const coordKey = `${rec.row}:${rec.col}`;
    if (
      selectedKeySet.has(coordKey) &&
      !seenSelectedKeys.has(coordKey) &&
      el.isEligible &&
      rec.status !== 'InsufficientEvidence'
    ) {
      seenSelectedKeys.add(coordKey);
      selectedDeltas.push(rec.delta_percentage);
    }
  }

  let expectedDeltaRangeStr = '--';
  if (selectedDeltas.length > 0) {
    const min = Math.min(...selectedDeltas);
    const max = Math.max(...selectedDeltas);
    expectedDeltaRangeStr = `${min >= 0 ? '+' : ''}${min.toFixed(1)}% to ${max >= 0 ? '+' : ''}${max.toFixed(1)}%`;
  }

  return {
    totalCells: report.cells.length,
    eligibleCount,
    clampedCount,
    insufficientCount,
    selectedCount: seenSelectedKeys.size,
    expectedDeltaRangeStr,
  };
}

/**
 * Builds WAI-ARIA accessible dialog attributes.
 */
export function getDialogAriaAttributes(titleId: string, descId?: string) {
  return {
    role: 'dialog' as const,
    'aria-modal': 'true' as const,
    'aria-labelledby': titleId,
    'aria-describedby': descId,
  };
}

export interface AutoTuneCommitBatchResult {
  ok: boolean;
  edits: Array<{ row: number; col: number; value: number }>;
  summaryLabel: string;
  error?: string;
}

/**
 * Validates user-selected Auto-Tune recommendations and builds an explicit cell
 * write batch for atomic Undo/Redo application. Never includes unselected,
 * stale, blocked, or InsufficientEvidence cells.
 */
export function buildAutoTuneCommitEdits(params: {
  report: RecommendationReport | null;
  mapDef: MapDef | null;
  selectedCoords: Array<{ row: number; col: number }>;
  config: AutoTuneConfig;
  isFresh: boolean;
  staleReason?: string | null;
}): AutoTuneCommitBatchResult {
  const { report, mapDef, selectedCoords, config, isFresh, staleReason } = params;
  if (!report || !mapDef) {
    return { ok: false, edits: [], summaryLabel: '', error: 'No active report or calibration map.' };
  }
  const mapEl = evaluateMapEligibility(mapDef);
  if (!mapEl.isEligible) {
    return { ok: false, edits: [], summaryLabel: '', error: mapEl.blockerReason ?? 'Map is ineligible.' };
  }
  if (!isFresh) {
    return {
      ok: false,
      edits: [],
      summaryLabel: '',
      error: staleReason ?? 'Auto-Tune recommendations are stale; re-analyze before applying.',
    };
  }
  if (selectedCoords.length === 0) {
    return { ok: false, edits: [], summaryLabel: '', error: 'Select at least one eligible cell.' };
  }

  const edits: Array<{ row: number; col: number; value: number }> = [];
  for (const coord of selectedCoords) {
    const rec = report.cells.find((c) => c.row === coord.row && c.col === coord.col);
    if (!rec) {
      return {
        ok: false,
        edits: [],
        summaryLabel: '',
        error: `Missing recommendation at (${coord.row}, ${coord.col}).`,
      };
    }
    const cellEl = evaluateCellEligibility(rec, mapDef, config);
    if (!cellEl.isEligible || rec.status === 'InsufficientEvidence') {
      return {
        ok: false,
        edits: [],
        summaryLabel: '',
        error: cellEl.reason ?? `Cell [${rec.row}, ${rec.col}] cannot be committed.`,
      };
    }
    edits.push({ row: rec.row, col: rec.col, value: rec.proposed_value });
  }

  return {
    ok: true,
    edits,
    summaryLabel: `Auto-Tune AFR Apply (${edits.length} cells on ${mapDef.name})`,
  };
}
