import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { MapDef } from '../types/kivi';
import { useMapStore } from '../stores/useMapStore';
import {
  bridgeExtractMapMatrix,
  bridgeExtractMapRawMatrix,
  bridgeExtractOriginalMapMatrix,
  isDesktopApp,
} from '../lib/tauriBridge';
import { resolveEffectiveMapAxes } from '../lib/matrixRom';
import type { CellWriteInput } from '../lib/bridge/windowBridge';

export interface UseMapMatrixResult {
  matrix: number[][] | null;
  baseMatrix: number[][] | null;
  rawMatrix: number[][] | null;
  xLabels: (string | number)[];
  yLabels: (string | number)[];
  xAxisName: string;
  yAxisName: string;
  interpolationAxes: { x: number[] | null; y: number[] | null };
  error: string | null;
  onChangeMatrix: (next: number[][]) => void;
  onPatchCells: (edits: CellWriteInput[], label?: string) => void;
  onPatchRawCells: (edits: CellWriteInput[], label?: string) => void;
  onPatchAxis: (
    axisKind: 'x' | 'y',
    newBreakpoints: number[],
    resampleZ: boolean,
    label?: string
  ) => Promise<boolean>;
}

/**
 * Race-safe per-map matrix extractor & writer for split panes, detached floating tabs,
 * and standalone windows. Reuses active store matrices when `mapDef` is selected, and
 * otherwise extracts directly from active + stock ROM keyed by `(docId, revision, mapDef)`.
 */
export function useMapMatrix(mapDef: MapDef | undefined): UseMapMatrixResult {
  const selectedMapId = useMapStore((s) => s.selectedMapId);
  const activeMatrix = useMapStore((s) => s.activeMatrix);
  const storeBaseMatrix = useMapStore((s) => s.baseMatrix);
  const storeRawMatrix = useMapStore((s) => s.rawMatrix);
  const romData = useMapStore((s) => s.romData);
  const originalRomData = useMapStore((s) => s.originalRomData);
  const romLoaded = useMapStore((s) => s.romLoaded);
  const romRevision = useMapStore((s) => s.romRevision);
  const activeDocId = useMapStore((s) => s.activeDocId);

  const isPrimarySelected = Boolean(mapDef && mapDef.id === selectedMapId && activeMatrix);
  const hasRom = romLoaded || Boolean(romData && romData.length > 0);

  const [extracted, setExtracted] = useState<{
    key: string;
    matrix: number[][] | null;
    baseMatrix: number[][] | null;
    rawMatrix: number[][] | null;
  }>({ key: '', matrix: null, baseMatrix: null, rawMatrix: null });

  const [matrixError, setMatrixError] = useState<string | null>(null);
  const reqSeqRef = useRef(0);

  const extractKey = mapDef
    ? [
        activeDocId ?? 'none',
        romRevision,
        mapDef.id,
        mapDef.address,
        `${mapDef.rows}x${mapDef.cols}`,
        mapDef.dtype,
        mapDef.endian,
        mapDef.column_major ? 1 : 0,
        mapDef.major_stride_bits ?? 0,
        mapDef.minor_stride_bits ?? 0,
        mapDef.scaling.equation,
        mapDef.scaling.decimals,
        mapDef.cell_equations?.length ?? 0,
      ].join(':')
    : '';

  useEffect(() => {
    if (!mapDef || !hasRom || isPrimarySelected) {
      if (!mapDef || !hasRom) {
        reqSeqRef.current += 1;
        setExtracted({ key: '', matrix: null, baseMatrix: null, rawMatrix: null });
        setMatrixError(null);
      }
      return;
    }
    const seq = ++reqSeqRef.current;
    const desktop = isDesktopApp();
    let cancelled = false;

    const run = async () => {
      try {
        if (desktop) {
          const [matrix, stock, raw] = await Promise.all([
            bridgeExtractMapMatrix(mapDef, null),
            bridgeExtractOriginalMapMatrix(mapDef, null),
            bridgeExtractMapRawMatrix(mapDef, null),
          ]);
          if (cancelled || seq !== reqSeqRef.current) return;
          setExtracted({
            key: extractKey,
            matrix,
            baseMatrix: stock ?? matrix.map((r) => [...r]),
            rawMatrix: raw,
          });
          return;
        }
        const matrix = await bridgeExtractMapMatrix(mapDef, romData);
        const stock = originalRomData
          ? await bridgeExtractOriginalMapMatrix(mapDef, originalRomData)
          : null;
        const raw = await bridgeExtractMapRawMatrix(mapDef, romData);
        if (cancelled || seq !== reqSeqRef.current) return;
        setExtracted({
          key: extractKey,
          matrix,
          baseMatrix: stock ?? matrix.map((r) => [...r]),
          rawMatrix: raw,
        });
      } catch (err) {
        console.warn('useMapMatrix extract error:', err);
      }
    };

    void run();
    return () => {
      cancelled = true;
    };
  }, [mapDef, hasRom, isPrimarySelected, extractKey, romData, originalRomData]);

  const resolvedMatrix = useMemo(() => {
    if (!mapDef || !hasRom) return null;
    if (isPrimarySelected) return activeMatrix;
    return extracted.key === extractKey ? extracted.matrix : null;
  }, [mapDef, hasRom, isPrimarySelected, activeMatrix, extracted, extractKey]);

  const resolvedBaseMatrix = useMemo(() => {
    if (!mapDef || !hasRom) return null;
    if (isPrimarySelected) return storeBaseMatrix;
    return extracted.key === extractKey ? extracted.baseMatrix : null;
  }, [mapDef, hasRom, isPrimarySelected, storeBaseMatrix, extracted, extractKey]);

  const resolvedRawMatrix = useMemo(() => {
    if (!mapDef || !hasRom) return null;
    if (isPrimarySelected) return storeRawMatrix;
    return extracted.key === extractKey ? extracted.rawMatrix : null;
  }, [mapDef, hasRom, isPrimarySelected, storeRawMatrix, extracted, extractKey]);

  const axes = useMemo(() => resolveEffectiveMapAxes(mapDef), [mapDef]);

  const onChangeMatrix = useCallback(
    (next: number[][]) => {
      if (!mapDef) return;
      const prevSnap = !isPrimarySelected
        ? {
            key: extractKey,
            matrix: resolvedMatrix,
            baseMatrix: resolvedBaseMatrix,
            rawMatrix: resolvedRawMatrix,
          }
        : null;
      if (!isPrimarySelected) {
        setExtracted({
          key: extractKey,
          matrix: next,
          baseMatrix: resolvedBaseMatrix,
          rawMatrix: resolvedRawMatrix,
        });
      }
      setMatrixError(null);
      void useMapStore
        .getState()
        .updateMatrix(mapDef, next)
        .catch((err) => {
          setMatrixError(err instanceof Error ? err.message : String(err));
          if (prevSnap) setExtracted(prevSnap);
        });
    },
    [mapDef, isPrimarySelected, extractKey, resolvedMatrix, resolvedBaseMatrix, resolvedRawMatrix]
  );

  const onPatchCells = useCallback(
    (edits: CellWriteInput[], label?: string) => {
      if (!mapDef || edits.length === 0) return;
      const prevSnap =
        !isPrimarySelected && resolvedMatrix
          ? {
              key: extractKey,
              matrix: resolvedMatrix,
              baseMatrix: resolvedBaseMatrix,
              rawMatrix: resolvedRawMatrix,
            }
          : null;
      if (!isPrimarySelected && resolvedMatrix) {
        const patched = resolvedMatrix.map((r) => [...r]);
        for (const edit of edits) {
          if (
            edit.row >= 0 &&
            edit.row < patched.length &&
            edit.col >= 0 &&
            edit.col < patched[edit.row].length
          ) {
            patched[edit.row][edit.col] = edit.value;
          }
        }
        setExtracted({
          key: extractKey,
          matrix: patched,
          baseMatrix: resolvedBaseMatrix,
          rawMatrix: resolvedRawMatrix,
        });
      }
      setMatrixError(null);
      void useMapStore
        .getState()
        .patchActiveMapCells(mapDef, edits, label)
        .catch((err) => {
          setMatrixError(err instanceof Error ? err.message : String(err));
          if (prevSnap) setExtracted(prevSnap);
        });
    },
    [mapDef, isPrimarySelected, resolvedMatrix, extractKey, resolvedBaseMatrix, resolvedRawMatrix]
  );

  const onPatchRawCells = useCallback(
    (edits: CellWriteInput[], label?: string) => {
      if (!mapDef || edits.length === 0) return;
      const prevSnap =
        !isPrimarySelected && resolvedRawMatrix
          ? {
              key: extractKey,
              matrix: resolvedMatrix,
              baseMatrix: resolvedBaseMatrix,
              rawMatrix: resolvedRawMatrix,
            }
          : null;
      if (!isPrimarySelected && resolvedRawMatrix) {
        const patchedRaw = resolvedRawMatrix.map((r) => [...r]);
        for (const edit of edits) {
          if (
            edit.row >= 0 &&
            edit.row < patchedRaw.length &&
            edit.col >= 0 &&
            edit.col < patchedRaw[edit.row].length
          ) {
            patchedRaw[edit.row][edit.col] = edit.value;
          }
        }
        setExtracted({
          key: extractKey,
          matrix: resolvedMatrix,
          baseMatrix: resolvedBaseMatrix,
          rawMatrix: patchedRaw,
        });
      }
      setMatrixError(null);
      void useMapStore
        .getState()
        .patchActiveMapRawCells(mapDef, edits, label)
        .catch((err) => {
          setMatrixError(err instanceof Error ? err.message : String(err));
          if (prevSnap) setExtracted(prevSnap);
        });
    },
    [mapDef, isPrimarySelected, resolvedMatrix, resolvedBaseMatrix, resolvedRawMatrix, extractKey]
  );

  const onPatchAxis = useCallback(
    async (
      axisKind: 'x' | 'y',
      newBreakpoints: number[],
      resampleZ: boolean,
      label?: string
    ): Promise<boolean> => {
      if (!mapDef) return false;
      setMatrixError(null);
      try {
        const ok = await useMapStore
          .getState()
          .patchMapAxis(mapDef, axisKind, newBreakpoints, resampleZ, label);
        return ok;
      } catch (err) {
        setMatrixError(err instanceof Error ? err.message : String(err));
        return false;
      }
    },
    [mapDef]
  );

  return {
    matrix: resolvedMatrix,
    baseMatrix: resolvedBaseMatrix,
    rawMatrix: resolvedRawMatrix,
    xLabels: axes.xLabels,
    yLabels: axes.yLabels,
    xAxisName: axes.xAxisName,
    yAxisName: axes.yAxisName,
    interpolationAxes: axes.interpolationAxes,
    error: matrixError,
    onChangeMatrix,
    onPatchCells,
    onPatchRawCells,
    onPatchAxis,
  };
}
