import React, { useCallback } from 'react';
import { dtypeNumericBounds } from '../../../lib/equationEval';
import { isAxisRomEditable } from '../../../lib/matrixRom';
import type { AxisDef, DType, ValueLookupTableDef } from '../../../types/kivi';
import type { CellDisplayMode } from '../HeatmapTable';
import { formatWriteErrorMessage, parseFlexibleNumericInput } from '../scalarFlagModel';
import { formatHeatmapCellValue } from './heatmapClipboard';
import { validateCellCommitValue } from './heatmapEditorModel';
import { observeWriteOutcome } from './useHeatmapActions';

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
  romSize?: number;
  conversionError?: string | null;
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
  onChangeMatrix: (newMatrix: number[][]) => Promise<boolean | void> | boolean | void;
  onPatchCells?: (
    edits: Array<{ row: number; col: number; value: number }>,
    label?: string
  ) => Promise<boolean | void> | boolean | void;
  onPatchRawCells?: (
    edits: Array<{ row: number; col: number; value: number }>,
    label?: string
  ) => Promise<boolean | void> | boolean | void;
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
  romSize,
  conversionError = null,
  viewTransposed,
  activeMapMeta,
  disableArbitraryInput,
  lookupTable,
  xAxisDef,
  yAxisDef,
  xLabels: _xLabels,
  yLabels: _yLabels,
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
          const hexBig = BigInt(`0x${hexClean}`);
          const bits = dtype === 'u8' || dtype === 'i8' ? 8 : dtype === 'u16' || dtype === 'i16' ? 16 : 32;
          const maxUint = (1n << BigInt(bits)) - 1n;
          if (hexBig > maxUint) {
            showToast(
              `Raw hex 0x${hexClean.toUpperCase()} exceeds ${bits}-bit ${(dtype ?? 'value').toUpperCase()} width (max 0x${maxUint.toString(16).toUpperCase()}). ROM was not modified.`
            );
            setEditingCell(null);
            return;
          }
          if (dtype === 'f32') {
            const buf = new ArrayBuffer(4);
            const dv = new DataView(buf);
            dv.setUint32(0, Number(hexBig), false);
            rawVal = dv.getFloat32(0, false);
          } else if (dtype === 'i8' || dtype === 'i16' || dtype === 'i32') {
            rawVal = Number(BigInt.asIntN(bits, hexBig));
          } else {
            rawVal = Number(hexBig);
          }
        }
      } else {
        rawVal = Number.parseFloat(trimmed);
      }
      if (Number.isFinite(rawVal)) {
        const bounds = dtype ? dtypeNumericBounds(dtype) : null;
        if (bounds && (rawVal < bounds.min || rawVal > bounds.max)) {
          showToast(
            `Raw value ${rawVal} is outside ${(dtype ?? 'value').toUpperCase()} range [${bounds.min}, ${bounds.max}]. ROM was not modified.`
          );
          setEditingCell(null);
          return;
        }
        runWithSyncConfirmation(() => {
          try {
            observeWriteOutcome(
              onPatchRawCells([{ row: r, col: c, value: rawVal }], `Raw edit ${title} [${r},${c}]`),
              () => {},
              (errMsg) => showToast(errMsg)
            );
          } catch (err) {
            showToast(formatWriteErrorMessage(err, 'Cell edit failed. ROM was not modified.'));
          }
        });
      }
      setEditingCell(null);
      return;
    }

    if (conversionError) {
      showToast(
        'Engineering editing is disabled while scaling conversion fails; switch to Raw Dec/Hex to edit bytes'
      );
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
        try {
          if (onPatchCells) {
            observeWriteOutcome(
              onPatchCells([{ row: r, col: c, value: nextValue }], `Edit ${title} [${r},${c}]`),
              () => {},
              (errMsg) => showToast(errMsg)
            );
          } else {
            const next = matrix.map((row) => [...row]);
            next[r][c] = nextValue;
            observeWriteOutcome(
              onChangeMatrix(next),
              () => {},
              (errMsg) => showToast(errMsg)
            );
          }
        } catch (err) {
          showToast(formatWriteErrorMessage(err, 'Cell edit failed. ROM was not modified.'));
        }
      });
    }
    setEditingCell(null);
  }, [
    editingCell,
    readOnly,
    conversionError,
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

  const canEditAxisDef = useCallback(
    (def: AxisDef | null | undefined) =>
      Boolean(!readOnly && onPatchAxis && isAxisRomEditable(def ?? null, romSize)),
    [readOnly, onPatchAxis, romSize]
  );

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
    if (!axisDef || !canEditAxisDef(axisDef) || axisDef.length <= 0 || index < 0 || index >= axisDef.length) {
      showToast(`ROM axis editing is disabled for ${canonAxis.toUpperCase()} axis`);
      return;
    }
    if (
      !axisDef.values ||
      axisDef.values.length !== axisDef.length ||
      !axisDef.values.every((v) => Number.isFinite(v))
    ) {
      showToast('ROM axis breakpoints are unavailable or conversion failed; cannot edit axis header');
      return;
    }
    const nextBreakpoints = axisDef.values.map((v, i) => (i === index ? parsed : v));
    try {
      const ok = await onPatchAxis(
        canonAxis,
        nextBreakpoints,
        false,
        `Edit ${title} ${canonAxis.toUpperCase()}[${index}]`
      );
      if (ok === false) {
        showToast(`Axis update rejected for ${canonAxis.toUpperCase()} axis[${index}]`);
      } else {
        showToast(`Updated ${canonAxis.toUpperCase()} axis[${index}] = ${parsed}`);
      }
    } catch (err) {
      showToast(
        formatWriteErrorMessage(
          err,
          `Axis update failed for ${canonAxis.toUpperCase()} axis[${index}]. ROM was not modified.`
        )
      );
    }
  }, [
    editingHeader,
    headerCommittedRef,
    onPatchAxis,
    setEditingHeader,
    viewTransposed,
    xAxisDef,
    yAxisDef,
    canEditAxisDef,
    title,
    showToast,
  ]);

  return {
    formatInitialEditValue,
    commitEdit,
    commitAxisHeaderEdit,
    canEditAxisDef,
  };
}
