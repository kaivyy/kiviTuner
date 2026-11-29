import React, { useCallback } from 'react';
import { isAxisRomEditable } from '../../../lib/matrixRom';
import type { AxisDef, DType, ValueLookupTableDef } from '../../../types/kivi';
import type { CellDisplayMode } from '../HeatmapTable';
import { parseFlexibleNumericInput } from '../scalarFlagModel';
import { formatHeatmapCellValue } from './heatmapClipboard';
import { validateCellCommitValue } from './heatmapEditorModel';

export interface ActiveMapRangeMeta {
  min_val?: number | null;
  max_val?: number | null;
  use_low_range?: boolean;
  use_high_range?: boolean;
  disable_arbitrary_input?: boolean;
}

export interface UseHeatmapCellEditParams {
  title: string;
  matrix: number[][];
  rawMatrix?: number[][];
  dtype?: DType;
  displayMode: CellDisplayMode;
  decimals: number;
  readOnly: boolean;
  viewTransposed: boolean;
  activeMapMeta: ActiveMapRangeMeta | null;
  disableArbitraryInput: boolean;
  lookupTable: ValueLookupTableDef | null;
  xAxisDef: AxisDef | null;
  yAxisDef: AxisDef | null;
  xLabels?: (string | number)[];
  yLabels?: (string | number)[];
  editingCell: { r: number; c: number; value: string } | null;
  setEditingCell: React.Dispatch<React.SetStateAction<{ r: number; c: number; value: string } | null>>;
  editingHeader: { axis: 'x' | 'y'; index: number; value: string } | null;
  setEditingHeader: React.Dispatch<
    React.SetStateAction<{ axis: 'x' | 'y'; index: number; value: string } | null>
  >;
  headerCommittedRef: React.MutableRefObject<boolean>;
  showToast: (msg: string) => void;
  runWithSyncConfirmation: (fn: () => void) => void;
  onChangeMatrix: (newMatrix: number[][]) => void;
  onPatchCells?: (edits: Array<{ row: number; col: number; value: number }>, label?: string) => void;
  onPatchRawCells?: (edits: Array<{ row: number; col: number; value: number }>, label?: string) => void;
  onPatchAxis?: (
    axisKind: 'x' | 'y',
    newBreakpoints: number[],
    resampleZ: boolean,
    label?: string
  ) => Promise<boolean> | void;
}

export function useHeatmapCellEdit({
  title,
  matrix,
  rawMatrix,
  dtype,
  displayMode,
  decimals,
  readOnly,
  viewTransposed,
  activeMapMeta,
  disableArbitraryInput,
  lookupTable,
  xAxisDef,
  yAxisDef,
  xLabels,
  yLabels,
  editingCell,
  setEditingCell,
  editingHeader,
  setEditingHeader,
  headerCommittedRef,
  showToast,
  runWithSyncConfirmation,
  onChangeMatrix,
  onPatchCells,
  onPatchRawCells,
  onPatchAxis,
}: UseHeatmapCellEditParams) {
  const formatInitialEditValue = useCallback(
    (r: number, c: number, scaledVal: number): string => {
      if (displayMode === 'raw_hex') {
        return formatHeatmapCellValue(
          scaledVal,
          r,
          c,
          'raw_hex',
          decimals,
          undefined,
          rawMatrix?.[r]?.[c],
          dtype
        );
      }
      if (displayMode === 'raw_dec') {
        const raw = rawMatrix?.[r]?.[c];
        return raw !== undefined && Number.isFinite(raw) ? String(raw) : String(Math.round(scaledVal));
      }
      return scaledVal.toFixed(decimals);
    },
    [displayMode, decimals, rawMatrix, dtype]
  );

  const commitEdit = useCallback(() => {
    if (!editingCell || readOnly) return;
    const { r, c, value } = editingCell;
    const trimmed = value.trim();

    if ((displayMode === 'raw_hex' || displayMode === 'raw_dec') && onPatchRawCells) {
      let rawVal = Number.NaN;
      if (displayMode === 'raw_hex') {
        const hexClean = trimmed.replace(/^0x/i, '');
        if (/^[0-9a-fA-F]+$/.test(hexClean)) {
          const parsedInt = Number.parseInt(hexClean, 16);
          if (Number.isFinite(parsedInt)) {
            if (dtype === 'f32') {
              const buf = new ArrayBuffer(4);
              const dv = new DataView(buf);
              dv.setUint32(0, parsedInt >>> 0, false);
              rawVal = dv.getFloat32(0, false);
            } else if (dtype === 'i8' || dtype === 'i16' || dtype === 'i32') {
              const bits = dtype === 'i8' ? 8 : dtype === 'i16' ? 16 : 32;
              rawVal = Number(BigInt.asIntN(bits, BigInt.asUintN(bits, BigInt(parsedInt >>> 0))));
            } else {
              rawVal = parsedInt;
            }
          }
        }
      } else {
        rawVal = Number.parseFloat(trimmed);
      }
      if (Number.isFinite(rawVal)) {
        runWithSyncConfirmation(() =>
          onPatchRawCells([{ row: r, col: c, value: rawVal }], `Raw edit ${title} [${r},${c}]`)
        );
      }
      setEditingCell(null);
      return;
    }

    const parsed = parseFlexibleNumericInput(trimmed);
    if (parsed !== null) {
      const rounded = Number(parsed.toFixed(decimals));
      const validated = validateCellCommitValue(rounded, {
        minVal: activeMapMeta?.min_val,
        maxVal: activeMapMeta?.max_val,
        useLowRange: activeMapMeta?.use_low_range,
        useHighRange: activeMapMeta?.use_high_range,
        disableArbitraryInput: Boolean(disableArbitraryInput || activeMapMeta?.disable_arbitrary_input),
        lookupEntries: lookupTable?.entries,
      });
      if (!validated.accepted) {
        showToast('Value restricted to XDF lookup options');
        setEditingCell(null);
        return;
      }
      const nextValue = Number(validated.value.toFixed(decimals));
      runWithSyncConfirmation(() => {
        if (onPatchCells) {
          onPatchCells([{ row: r, col: c, value: nextValue }], `Edit ${title} [${r},${c}]`);
        } else {
          const next = matrix.map((row) => [...row]);
          next[r][c] = nextValue;
          onChangeMatrix(next);
        }
      });
    }
    setEditingCell(null);
  }, [
    editingCell,
    readOnly,
    displayMode,
    dtype,
    onPatchRawCells,
    matrix,
    decimals,
    activeMapMeta,
    disableArbitraryInput,
    lookupTable,
    showToast,
    onChangeMatrix,
    onPatchCells,
    runWithSyncConfirmation,
    setEditingCell,
    title,
  ]);

  const commitAxisHeaderEdit = useCallback(async () => {
    if (!editingHeader || headerCommittedRef.current || !onPatchAxis) return;
    headerCommittedRef.current = true;
    const { axis: dispAxis, index, value } = editingHeader;
    setEditingHeader(null);
    const parsed = Number.parseFloat(value.trim());
    if (!Number.isFinite(parsed)) return;
    const canonAxis: 'x' | 'y' = viewTransposed
      ? dispAxis === 'x'
        ? 'y'
        : 'x'
      : dispAxis;
    const axisDef = canonAxis === 'x' ? xAxisDef : yAxisDef;
    const srcLabels = canonAxis === 'x' ? xLabels : yLabels;
    if (!axisDef || axisDef.length <= 0 || index < 0 || index >= axisDef.length) return;
    const nextBreakpoints = Array.from({ length: axisDef.length }, (_, i) => {
      if (i === index) return parsed;
      if (axisDef.values && axisDef.values[i] !== undefined && Number.isFinite(axisDef.values[i])) {
        return axisDef.values[i];
      }
      const parsedLbl = Number(String(srcLabels?.[i] ?? '').trim());
      return Number.isFinite(parsedLbl) ? parsedLbl : i;
    });
    try {
      const ok = await onPatchAxis(
        canonAxis,
        nextBreakpoints,
        false,
        `Edit ${title} ${canonAxis.toUpperCase()}[${index}]`
      );
      if (ok !== false) {
        showToast(`Updated ${canonAxis.toUpperCase()} axis[${index}] = ${parsed}`);
      }
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err));
    }
  }, [
    editingHeader,
    headerCommittedRef,
    onPatchAxis,
    setEditingHeader,
    viewTransposed,
    xAxisDef,
    yAxisDef,
    xLabels,
    yLabels,
    title,
    showToast,
  ]);

  const canEditAxisDef = useCallback(
    (def: AxisDef | null | undefined) => Boolean(!readOnly && onPatchAxis && isAxisRomEditable(def ?? null)),
    [readOnly, onPatchAxis]
  );

  return {
    formatInitialEditValue,
    commitEdit,
    commitAxisHeaderEdit,
    canEditAxisDef,
  };
}
