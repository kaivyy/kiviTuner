import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { SelectionRange } from '../HeatmapTable';

export interface UseHeatmapStatsAndToastParams {
  matrix: number[][];
  selection: SelectionRange | null;
  fineStep: number | null;
  coarseStep: number | null;
}

export function useHeatmapStatsAndToast({
  matrix,
  selection,
  fineStep,
  coarseStep,
}: UseHeatmapStatsAndToastParams) {
  const [toastMessage, setToastMessage] = useState<string | null>(null);
  const toastTimeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    return () => {
      if (toastTimeoutRef.current) clearTimeout(toastTimeoutRef.current);
    };
  }, []);

  const showToast = useCallback((msg: string) => {
    if (toastTimeoutRef.current) clearTimeout(toastTimeoutRef.current);
    setToastMessage(msg);
    toastTimeoutRef.current = setTimeout(() => setToastMessage(null), 2500);
  }, []);

  const engStepPresets = useMemo(() => {
    const base = [0.1, 0.25, 0.5, 1, 2, 5, 10];
    if (fineStep && fineStep > 0) base.push(fineStep);
    if (coarseStep && coarseStep > 0) base.push(coarseStep);
    return Array.from(new Set(base)).sort((a, b) => a - b);
  }, [fineStep, coarseStep]);

  const coarseMultiplier = useMemo(() => {
    if (fineStep && fineStep > 0 && coarseStep && coarseStep > 0) {
      return Math.max(1, coarseStep / fineStep);
    }
    return 10;
  }, [fineStep, coarseStep]);

  const { minVal, maxVal } = useMemo(() => {
    let min = Infinity;
    let max = -Infinity;
    for (let r = 0; r < matrix.length; r++) {
      for (let c = 0; c < matrix[r].length; c++) {
        const v = matrix[r][c];
        if (v < min) min = v;
        if (v > max) max = v;
      }
    }
    return {
      minVal: Number.isFinite(min) ? min : 0,
      maxVal: Number.isFinite(max) ? max : 100,
    };
  }, [matrix]);

  const selectionStats = useMemo(() => {
    if (!selection) return null;
    let count = 0;
    let sum = 0;
    let min = Infinity;
    let max = -Infinity;
    for (let r = selection.minR; r <= selection.maxR; r++) {
      for (let c = selection.minC; c <= selection.maxC; c++) {
        const v = matrix[r]?.[c];
        if (v !== undefined) {
          count++;
          sum += v;
          if (v < min) min = v;
          if (v > max) max = v;
        }
      }
    }
    if (count === 0) return null;
    return {
      count,
      rows: selection.maxR - selection.minR + 1,
      cols: selection.maxC - selection.minC + 1,
      min,
      max,
      avg: sum / count,
    };
  }, [matrix, selection]);

  const activeSelection: SelectionRange = useMemo(
    () => selection ?? { minR: 0, maxR: 0, minC: 0, maxC: 0 },
    [selection]
  );

  return {
    toastMessage,
    showToast,
    engStepPresets,
    coarseMultiplier,
    minVal,
    maxVal,
    selectionStats,
    activeSelection,
  };
}
