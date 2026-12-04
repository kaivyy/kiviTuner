import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { AxisProvenance, MapDef } from '../types/kivi';
import { buildMatrixCacheKey } from '../stores/mapStoreState';
import { useMapStore } from '../stores/useMapStore';
import { isDesktopApp } from '../lib/tauriBridge';
import { extractMatrixWithStockForMap } from '../stores/slices/mapCellEditsSlice';
import { formatMapDiagnosticNotice, resolveEffectiveMapAxes } from '../lib/matrixRom';
import type { CellWriteInput } from '../lib/bridge/windowBridge';

export type MapMatrixPendingSync = 'none' | 'raw' | 'engineering';

export interface UseMapMatrixResult {
  matrix: number[][] | null;
  engineeringMatrix: Array<Array<number | null>> | null;
  baseMatrix: number[][] | null;
  rawMatrix: number[][] | null;
  failedCells: Array<[number, number]>;
  xLabels: (string | number)[];
  yLabels: (string | number)[];
  xAxisName: string;
  yAxisName: string;
  xAxisProvenance: AxisProvenance;
  yAxisProvenance: AxisProvenance;
  xAxisNotice: string | null;
  yAxisNotice: string | null;
  conversionError: string | null;
  diagnosticNotice: string | null;
  interpolationAxes: { x: number[] | null; y: number[] | null };
  error: string | null;
  pendingValueSync: MapMatrixPendingSync;
  onChangeMatrix: (next: number[][]) => Promise<boolean>;
  onPatchCells: (edits: CellWriteInput[], label?: string) => Promise<boolean>;
  onPatchRawCells: (edits: CellWriteInput[], label?: string) => Promise<boolean>;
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
  const storeEngineeringMatrix = useMapStore((s) => s.engineeringMatrix);
  const storeBaseMatrix = useMapStore((s) => s.baseMatrix);
  const storeRawMatrix = useMapStore((s) => s.rawMatrix);
  const storeFailedCells = useMapStore((s) => s.matrixFailedCells);
  const storeConversionError = useMapStore((s) => s.matrixConversionError);
  const romData = useMapStore((s) => s.romData);
  const originalRomData = useMapStore((s) => s.originalRomData);
  const romLoaded = useMapStore((s) => s.romLoaded);
  const romSize = useMapStore((s) => s.romSize);
  const romRevision = useMapStore((s) => s.romRevision);
  const mapsRevision = useMapStore((s) => s.mapsRevision);
  const maps = useMapStore((s) => s.maps);
  const activeDocId = useMapStore((s) => s.activeDocId);

  const isPrimarySelected = Boolean(mapDef && mapDef.id === selectedMapId && activeMatrix);
  const hasRom = romLoaded || Boolean(romData && romData.length > 0);
  const docMapKey = mapDef ? `${activeDocId ?? 'none'}:${mapDef.id}` : '';

  const [extracted, setExtracted] = useState<{
    docMapKey: string;
    key: string;
    matrix: number[][] | null;
    engineeringMatrix: Array<Array<number | null>> | null;
    baseMatrix: number[][] | null;
    rawMatrix: number[][] | null;
    failedCells: Array<[number, number]>;
    conversionError: string | null;
    staleFields: MapMatrixPendingSync;
  }>({
    docMapKey: '',
    key: '',
    matrix: null,
    engineeringMatrix: null,
    baseMatrix: null,
    rawMatrix: null,
    failedCells: [],
    conversionError: null,
    staleFields: 'none',
  });

  const [matrixError, setMatrixError] = useState<string | null>(null);
  const reqSeqRef = useRef(0);
  const writeOpSeqRef = useRef(0);
  const lastSettledWriteSeqRef = useRef(0);
  const pendingWritesByDocMapRef = useRef<Map<string, { count: number; maxOpSeq: number }>>(new Map());
  const isMountedRef = useRef(true);
  const activeDocMapKeyRef = useRef(docMapKey);
  activeDocMapKeyRef.current = docMapKey;
  const authExtractedRef = useRef<typeof extracted | null>(null);

  useEffect(() => {
    isMountedRef.current = true;
    return () => {
      isMountedRef.current = false;
      writeOpSeqRef.current += 1;
    };
  }, []);

  useEffect(() => {
    writeOpSeqRef.current += 1;
  }, [docMapKey]);

  const extractKey = mapDef
    ? `${buildMatrixCacheKey(activeDocId, romRevision, mapDef)}:m${mapsRevision}`
    : '';

  useEffect(() => {
    if (!isPrimarySelected || !mapDef || !hasRom || !activeMatrix) return;
    // Keep extracted & authExtractedRef current while this map is selected in the primary
    // view so switching away never briefly renders or rolls back to stale pre-edit data.
    const syncedSnap = {
      docMapKey,
      key: extractKey,
      matrix: activeMatrix,
      engineeringMatrix: storeEngineeringMatrix,
      baseMatrix: storeBaseMatrix,
      rawMatrix: storeRawMatrix,
      failedCells: storeFailedCells,
      conversionError: storeConversionError,
      staleFields: 'none' as const,
    };
    authExtractedRef.current = syncedSnap;
    setExtracted(syncedSnap);
  }, [
    isPrimarySelected,
    mapDef,
    hasRom,
    docMapKey,
    extractKey,
    activeMatrix,
    storeEngineeringMatrix,
    storeBaseMatrix,
    storeRawMatrix,
    storeFailedCells,
    storeConversionError,
  ]);

  useEffect(() => {
    if (!mapDef || !hasRom || isPrimarySelected) {
      if (!mapDef || !hasRom) {
        reqSeqRef.current += 1;
        writeOpSeqRef.current += 1;
        authExtractedRef.current = null;
        setExtracted({
          docMapKey: '',
          key: '',
          matrix: null,
          engineeringMatrix: null,
          baseMatrix: null,
          rawMatrix: null,
          failedCells: [],
          conversionError: null,
          staleFields: 'none',
        });
        setMatrixError(null);
      }
      return;
    }
    const seq = ++reqSeqRef.current;
    const writeSeqAtStart = writeOpSeqRef.current;
    const capturedDocMapKey = docMapKey;
    const capturedKey = extractKey;
    const desktop = isDesktopApp();
    let cancelled = false;

    const run = async () => {
      try {
        const { snapshot, stock } = await extractMatrixWithStockForMap(
          mapDef,
          romData,
          originalRomData,
          maps,
          desktop
        );
        if (cancelled || seq !== reqSeqRef.current) return;
        const {
          activeMatrix: resolved,
          engineeringMatrix: engMatrix,
          rawMatrix: raw,
          matrixFailedCells: failedCells,
          matrixConversionError: conversionError,
        } = snapshot;
        const authSnap = {
          docMapKey: capturedDocMapKey,
          key: capturedKey,
          matrix: resolved,
          engineeringMatrix: engMatrix,
          baseMatrix: desktop
            ? !conversionError && stock && stock.length > 0
              ? stock
              : conversionError
                ? []
                : resolved.map((r) => [...r])
            : stock && stock.length > 0
              ? stock
              : resolved.map((r) => [...r]),
          rawMatrix: raw,
          failedCells,
          conversionError,
          staleFields: 'none' as const,
        };
        authExtractedRef.current = authSnap;
        setMatrixError(null);
        const pendingForMap = pendingWritesByDocMapRef.current.get(capturedDocMapKey);
        const blockedByActiveWrite = Boolean(
          pendingForMap &&
            pendingForMap.count > 0 &&
            pendingForMap.maxOpSeq >= writeSeqAtStart &&
            activeDocMapKeyRef.current === capturedDocMapKey
        );
        if (!blockedByActiveWrite) {
          setExtracted(authSnap);
        }
      } catch (err) {
        console.warn('useMapMatrix extract error:', err);
        if (!cancelled && seq === reqSeqRef.current) {
          setMatrixError(err instanceof Error ? err.message : String(err));
        }
      }
    };

    void run();
    return () => {
      cancelled = true;
    };
  }, [mapDef, maps, hasRom, isPrimarySelected, docMapKey, extractKey, romData, originalRomData]);

  // Keep showing same-map data seamlessly while background re-extraction runs on
  // sibling edits (Requirement 5.2G) so split panes never unmount or flash blank.
  const canReuseExtracted =
    Boolean(mapDef) && hasRom && !isPrimarySelected && extracted.docMapKey === docMapKey;

  const resolvedMatrix = useMemo(() => {
    if (!mapDef || !hasRom) return null;
    if (isPrimarySelected) return activeMatrix;
    return canReuseExtracted ? extracted.matrix : null;
  }, [mapDef, hasRom, isPrimarySelected, activeMatrix, canReuseExtracted, extracted.matrix]);

  const resolvedEngineeringMatrix = useMemo(() => {
    if (!mapDef || !hasRom) return null;
    if (isPrimarySelected) return storeEngineeringMatrix;
    return canReuseExtracted ? extracted.engineeringMatrix : null;
  }, [
    mapDef,
    hasRom,
    isPrimarySelected,
    storeEngineeringMatrix,
    canReuseExtracted,
    extracted.engineeringMatrix,
  ]);

  const resolvedBaseMatrix = useMemo(() => {
    if (!mapDef || !hasRom) return null;
    if (isPrimarySelected) return storeBaseMatrix;
    return canReuseExtracted ? extracted.baseMatrix : null;
  }, [mapDef, hasRom, isPrimarySelected, storeBaseMatrix, canReuseExtracted, extracted.baseMatrix]);

  const resolvedRawMatrix = useMemo(() => {
    if (!mapDef || !hasRom) return null;
    if (isPrimarySelected) return storeRawMatrix;
    return canReuseExtracted ? extracted.rawMatrix : null;
  }, [mapDef, hasRom, isPrimarySelected, storeRawMatrix, canReuseExtracted, extracted.rawMatrix]);

  const resolvedFailedCells = useMemo(() => {
    if (!mapDef || !hasRom) return [];
    if (isPrimarySelected) return storeFailedCells;
    return canReuseExtracted ? extracted.failedCells : [];
  }, [
    mapDef,
    hasRom,
    isPrimarySelected,
    storeFailedCells,
    canReuseExtracted,
    extracted.failedCells,
  ]);

  const resolvedConversionError = useMemo(() => {
    if (!mapDef || !hasRom) return null;
    if (isPrimarySelected) return storeConversionError;
    return canReuseExtracted ? extracted.conversionError : null;
  }, [
    mapDef,
    hasRom,
    isPrimarySelected,
    storeConversionError,
    canReuseExtracted,
    extracted.conversionError,
  ]);

  const effectiveRomSize = romSize > 0 ? romSize : (romData?.length ?? 0);
  const axes = useMemo(
    () => resolveEffectiveMapAxes(mapDef, effectiveRomSize > 0 ? effectiveRomSize : undefined),
    [mapDef, effectiveRomSize]
  );

  const diagnosticNotice = useMemo(
    () => formatMapDiagnosticNotice(resolvedConversionError, axes.xAxisNotice, axes.yAxisNotice),
    [resolvedConversionError, axes.xAxisNotice, axes.yAxisNotice]
  );

  const onChangeMatrix = useCallback(
    async (next: number[][]): Promise<boolean> => {
      if (!mapDef) return false;
      const opSeq = ++writeOpSeqRef.current;
      const capturedDocMapKey = docMapKey;
      const optimisticSnap = !isPrimarySelected
        ? {
            docMapKey: capturedDocMapKey,
            key: extractKey,
            matrix: next.map((r) => [...r]),
            engineeringMatrix: resolvedConversionError ? resolvedEngineeringMatrix : next.map((r) => [...r]),
            baseMatrix: resolvedBaseMatrix,
            rawMatrix: resolvedRawMatrix,
            failedCells: resolvedFailedCells,
            conversionError: resolvedConversionError,
            staleFields: 'raw' as const,
          }
        : null;
      if (optimisticSnap) {
        setExtracted(optimisticSnap);
      }
      const pendingEntry = pendingWritesByDocMapRef.current.get(capturedDocMapKey) ?? {
        count: 0,
        maxOpSeq: 0,
      };
      pendingEntry.count += 1;
      pendingEntry.maxOpSeq = Math.max(pendingEntry.maxOpSeq, opSeq);
      pendingWritesByDocMapRef.current.set(capturedDocMapKey, pendingEntry);
      try {
        await useMapStore.getState().updateMatrix(mapDef, next);
        if (
          optimisticSnap &&
          activeDocMapKeyRef.current === capturedDocMapKey &&
          opSeq > lastSettledWriteSeqRef.current
        ) {
          lastSettledWriteSeqRef.current = opSeq;
          const prevAuth = authExtractedRef.current;
          authExtractedRef.current =
            prevAuth && prevAuth.docMapKey === capturedDocMapKey
              ? {
                  ...prevAuth,
                  matrix: optimisticSnap.matrix,
                  engineeringMatrix: optimisticSnap.engineeringMatrix,
                  staleFields: 'raw' as const,
                }
              : optimisticSnap;
        }
        return true;
      } catch (err) {
        if (
          isMountedRef.current &&
          opSeq === writeOpSeqRef.current &&
          activeDocMapKeyRef.current === capturedDocMapKey &&
          !isPrimarySelected
        ) {
          const authSnap = authExtractedRef.current;
          if (authSnap && authSnap.docMapKey === capturedDocMapKey) {
            setExtracted(authSnap);
          }
        }
        throw err;
      } finally {
        const currentEntry = pendingWritesByDocMapRef.current.get(capturedDocMapKey);
        if (currentEntry) {
          currentEntry.count -= 1;
          if (currentEntry.count <= 0) {
            pendingWritesByDocMapRef.current.delete(capturedDocMapKey);
          }
        }
      }
    },
    [
      mapDef,
      isPrimarySelected,
      docMapKey,
      extractKey,
      resolvedEngineeringMatrix,
      resolvedBaseMatrix,
      resolvedRawMatrix,
      resolvedFailedCells,
      resolvedConversionError,
    ]
  );

  const onPatchCells = useCallback(
    async (edits: CellWriteInput[], label?: string): Promise<boolean> => {
      if (!mapDef || edits.length === 0) return false;
      const opSeq = ++writeOpSeqRef.current;
      const capturedDocMapKey = docMapKey;
      const baseGrid =
        resolvedMatrix ??
        (authExtractedRef.current?.docMapKey === capturedDocMapKey
          ? authExtractedRef.current.matrix
          : null);
      const optimisticSnap =
        !isPrimarySelected && baseGrid
          ? (() => {
              const patched = baseGrid.map((r) => [...r]);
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
              return {
                docMapKey: capturedDocMapKey,
                key: extractKey,
                matrix: patched,
                engineeringMatrix: resolvedConversionError
                  ? resolvedEngineeringMatrix
                  : patched.map((r) => [...r]),
                baseMatrix: resolvedBaseMatrix,
                rawMatrix: resolvedRawMatrix,
                failedCells: resolvedFailedCells,
                conversionError: resolvedConversionError,
                staleFields: 'raw' as const,
              };
            })()
          : null;
      if (optimisticSnap) {
        setExtracted(optimisticSnap);
      }
      const pendingEntry = pendingWritesByDocMapRef.current.get(capturedDocMapKey) ?? {
        count: 0,
        maxOpSeq: 0,
      };
      pendingEntry.count += 1;
      pendingEntry.maxOpSeq = Math.max(pendingEntry.maxOpSeq, opSeq);
      pendingWritesByDocMapRef.current.set(capturedDocMapKey, pendingEntry);
      try {
        await useMapStore.getState().patchActiveMapCells(mapDef, edits, label);
        if (
          optimisticSnap &&
          activeDocMapKeyRef.current === capturedDocMapKey &&
          opSeq > lastSettledWriteSeqRef.current
        ) {
          lastSettledWriteSeqRef.current = opSeq;
          const prevAuth = authExtractedRef.current;
          if (prevAuth && prevAuth.docMapKey === capturedDocMapKey && prevAuth.matrix) {
            const nextAuthMat = prevAuth.matrix.map((r) => [...r]);
            for (const edit of edits) {
              if (
                edit.row >= 0 &&
                edit.row < nextAuthMat.length &&
                edit.col >= 0 &&
                edit.col < nextAuthMat[edit.row].length
              ) {
                nextAuthMat[edit.row][edit.col] = edit.value;
              }
            }
            authExtractedRef.current = {
              ...prevAuth,
              matrix: nextAuthMat,
              engineeringMatrix: prevAuth.conversionError
                ? prevAuth.engineeringMatrix
                : nextAuthMat.map((r) => [...r]),
              staleFields: 'raw' as const,
            };
          } else {
            authExtractedRef.current = optimisticSnap;
          }
        }
        return true;
      } catch (err) {
        if (
          isMountedRef.current &&
          opSeq === writeOpSeqRef.current &&
          activeDocMapKeyRef.current === capturedDocMapKey &&
          !isPrimarySelected
        ) {
          const authSnap = authExtractedRef.current;
          if (authSnap && authSnap.docMapKey === capturedDocMapKey) {
            setExtracted(authSnap);
          }
        }
        throw err;
      } finally {
        const currentEntry = pendingWritesByDocMapRef.current.get(capturedDocMapKey);
        if (currentEntry) {
          currentEntry.count -= 1;
          if (currentEntry.count <= 0) {
            pendingWritesByDocMapRef.current.delete(capturedDocMapKey);
          }
        }
      }
    },
    [
      mapDef,
      isPrimarySelected,
      resolvedMatrix,
      resolvedEngineeringMatrix,
      docMapKey,
      extractKey,
      resolvedBaseMatrix,
      resolvedRawMatrix,
      resolvedFailedCells,
      resolvedConversionError,
    ]
  );

  const onPatchRawCells = useCallback(
    async (edits: CellWriteInput[], label?: string): Promise<boolean> => {
      if (!mapDef || edits.length === 0) return false;
      const opSeq = ++writeOpSeqRef.current;
      const capturedDocMapKey = docMapKey;
      const baseRaw =
        resolvedRawMatrix ??
        (authExtractedRef.current?.docMapKey === capturedDocMapKey
          ? authExtractedRef.current.rawMatrix
          : null);
      const optimisticSnap =
        !isPrimarySelected && baseRaw
          ? (() => {
              const patchedRaw = baseRaw.map((r) => [...r]);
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
              return {
                docMapKey: capturedDocMapKey,
                key: extractKey,
                matrix: resolvedMatrix,
                engineeringMatrix: resolvedEngineeringMatrix,
                baseMatrix: resolvedBaseMatrix,
                rawMatrix: patchedRaw,
                failedCells: resolvedFailedCells,
                conversionError: resolvedConversionError,
                staleFields: 'engineering' as const,
              };
            })()
          : null;
      if (optimisticSnap) {
        setExtracted(optimisticSnap);
      }
      const pendingEntry = pendingWritesByDocMapRef.current.get(capturedDocMapKey) ?? {
        count: 0,
        maxOpSeq: 0,
      };
      pendingEntry.count += 1;
      pendingEntry.maxOpSeq = Math.max(pendingEntry.maxOpSeq, opSeq);
      pendingWritesByDocMapRef.current.set(capturedDocMapKey, pendingEntry);
      try {
        await useMapStore.getState().patchActiveMapRawCells(mapDef, edits, label);
        if (
          optimisticSnap &&
          activeDocMapKeyRef.current === capturedDocMapKey &&
          opSeq > lastSettledWriteSeqRef.current
        ) {
          lastSettledWriteSeqRef.current = opSeq;
          const prevAuth = authExtractedRef.current;
          if (prevAuth && prevAuth.docMapKey === capturedDocMapKey && prevAuth.rawMatrix) {
            const nextAuthRaw = prevAuth.rawMatrix.map((r) => [...r]);
            for (const edit of edits) {
              if (
                edit.row >= 0 &&
                edit.row < nextAuthRaw.length &&
                edit.col >= 0 &&
                edit.col < nextAuthRaw[edit.row].length
              ) {
                nextAuthRaw[edit.row][edit.col] = edit.value;
              }
            }
            authExtractedRef.current = {
              ...prevAuth,
              rawMatrix: nextAuthRaw,
              staleFields: 'engineering' as const,
            };
          } else {
            authExtractedRef.current = optimisticSnap;
          }
        }
        return true;
      } catch (err) {
        if (
          isMountedRef.current &&
          opSeq === writeOpSeqRef.current &&
          activeDocMapKeyRef.current === capturedDocMapKey &&
          !isPrimarySelected
        ) {
          const authSnap = authExtractedRef.current;
          if (authSnap && authSnap.docMapKey === capturedDocMapKey) {
            setExtracted(authSnap);
          }
        }
        throw err;
      } finally {
        const currentEntry = pendingWritesByDocMapRef.current.get(capturedDocMapKey);
        if (currentEntry) {
          currentEntry.count -= 1;
          if (currentEntry.count <= 0) {
            pendingWritesByDocMapRef.current.delete(capturedDocMapKey);
          }
        }
      }
    },
    [
      mapDef,
      isPrimarySelected,
      resolvedMatrix,
      resolvedEngineeringMatrix,
      resolvedBaseMatrix,
      resolvedRawMatrix,
      docMapKey,
      extractKey,
      resolvedFailedCells,
      resolvedConversionError,
    ]
  );

  const onPatchAxis = useCallback(
    async (
      axisKind: 'x' | 'y',
      newBreakpoints: number[],
      resampleZ: boolean,
      label?: string
    ): Promise<boolean> => {
      if (!mapDef) return false;
      const opSeq = ++writeOpSeqRef.current;
      const capturedDocMapKey = docMapKey;
      const pendingEntry = pendingWritesByDocMapRef.current.get(capturedDocMapKey) ?? {
        count: 0,
        maxOpSeq: 0,
      };
      pendingEntry.count += 1;
      pendingEntry.maxOpSeq = Math.max(pendingEntry.maxOpSeq, opSeq);
      pendingWritesByDocMapRef.current.set(capturedDocMapKey, pendingEntry);
      try {
        const applied = await useMapStore
          .getState()
          .patchMapAxis(mapDef, axisKind, newBreakpoints, resampleZ, label);
        if (
          applied &&
          activeDocMapKeyRef.current === capturedDocMapKey &&
          opSeq > lastSettledWriteSeqRef.current
        ) {
          lastSettledWriteSeqRef.current = opSeq;
          authExtractedRef.current = null;
        }
        return applied;
      } finally {
        const curEntry = pendingWritesByDocMapRef.current.get(capturedDocMapKey);
        if (curEntry) {
          curEntry.count = Math.max(0, curEntry.count - 1);
          if (curEntry.count === 0) {
            pendingWritesByDocMapRef.current.delete(capturedDocMapKey);
          }
        }
      }
    },
    [mapDef, docMapKey]
  );

  return {
    matrix: resolvedMatrix,
    engineeringMatrix: resolvedEngineeringMatrix,
    baseMatrix: resolvedBaseMatrix,
    rawMatrix: resolvedRawMatrix,
    failedCells: resolvedFailedCells,
    xLabels: axes.xLabels,
    yLabels: axes.yLabels,
    xAxisName: axes.xAxisName,
    yAxisName: axes.yAxisName,
    xAxisProvenance: axes.xAxisProvenance,
    yAxisProvenance: axes.yAxisProvenance,
    xAxisNotice: axes.xAxisNotice,
    yAxisNotice: axes.yAxisNotice,
    conversionError: resolvedConversionError,
    diagnosticNotice,
    interpolationAxes: axes.interpolationAxes,
    error: matrixError,
    pendingValueSync: !mapDef || !hasRom || isPrimarySelected ? 'none' : canReuseExtracted ? extracted.staleFields : 'none',
    onChangeMatrix,
    onPatchCells,
    onPatchRawCells,
    onPatchAxis,
  };
}
