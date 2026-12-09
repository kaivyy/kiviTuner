import React, { useCallback, useImperativeHandle, useMemo, useRef } from 'react';
import {
  adjustSelection,
  flipSelectionHorizontal,
  flipSelectionVertical,
  interpolate2D,
  interpolateHorizontal,
  interpolateVertical,
  mirrorSelectionLeftToRight,
  scaleSelection,
  smooth3x3,
  transposeSelectionSquare,
} from '../../../lib/interpolation';
import { dtypeNumericBounds } from '../../../lib/equationEval';
import { bridgeInterpolateMapRegion } from '../../../lib/workbenchBridge';
import type { DType } from '../../../types/kivi';
import type { CellDisplayMode, SelectionRange } from '../HeatmapTable';
import { formatWriteErrorMessage } from '../scalarFlagModel';
import { applyPasteSpecial, applyTsvPaste, serializeSelectionToTsv } from './heatmapClipboard';
import type { HeatmapTableHandle } from './heatmapCommands';

function transposeGrid<T>(grid: T[][]): T[][] {
  const rows = grid.length;
  const cols = grid[0]?.length ?? 0;
  if (rows === 0 || cols === 0) return grid;
  return Array.from({ length: cols }, (_, c) =>
    Array.from({ length: rows }, (_, r) => grid[r][c])
  );
}

const DEFAULT_HEATMAP_WRITE_ERROR = 'Operation was rejected and did not modify the ROM';

export type HeatmapWriteOutcome = Promise<boolean | void> | boolean | void;

export function observeWriteOutcome(
  result: HeatmapWriteOutcome,
  onSuccess: () => void,
  onFailure: (message: string, rawError?: unknown) => void
): void {
  if (
    result !== null &&
    result !== undefined &&
    typeof result === 'object' &&
    'then' in result &&
    typeof result.then === 'function'
  ) {
    void result.then(
      (resolved) => {
        if (resolved === false) {
          onFailure(DEFAULT_HEATMAP_WRITE_ERROR);
        } else {
          onSuccess();
        }
      },
      (err: unknown) => {
        onFailure(formatWriteErrorMessage(err, DEFAULT_HEATMAP_WRITE_ERROR), err);
      }
    );
    return;
  }
  if (result === false) {
    onFailure(DEFAULT_HEATMAP_WRITE_ERROR);
    return;
  }
  onSuccess();
}

export interface UseHeatmapActionsParams {
  title: string;
  tableId?: string;
  matrix: number[][];
  baseMatrix?: number[][];
  rawMatrix?: number[][];
  dtype?: DType;
  numRows: number;
  numCols: number;
  dispRows: number;
  dispCols: number;
  dispMatrix: number[][];
  dispSelection: SelectionRange | null;
  viewTransposed: boolean;
  readOnly: boolean;
  conversionError?: string | null;
  decimals: number;
  selection: SelectionRange | null;
  activeSelection: SelectionRange;
  anchorCell: { r: number; c: number } | null;
  cursorCell: { r: number; c: number } | null;
  stepMode: 'eng' | 'lsb';
  engStep: number;
  lsbStep: number;
  regionOpSeqRef: React.MutableRefObject<number>;
  actionRef?: React.RefObject<HeatmapTableHandle | null>;
  toCanon: (dr: number, dc: number) => { r: number; c: number };
  setSelection: (newSel: SelectionRange | null) => void;
  setAnchorCell: React.Dispatch<React.SetStateAction<{ r: number; c: number } | null>>;
  setCursorCell: React.Dispatch<React.SetStateAction<{ r: number; c: number } | null>>;
  setDisplayMode: (mode: CellDisplayMode) => void;
  setIsPercentModalOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setIsPasteSpecialOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setPasteSpecialMode: React.Dispatch<React.SetStateAction<'add' | 'multiply'>>;
  setPasteSpecialValue: React.Dispatch<React.SetStateAction<string>>;
  setIsSetConstantOpen: React.Dispatch<React.SetStateAction<boolean>>;
  handleSelectAll: () => void;
  showToast: (msg: string) => void;
  runWithSyncConfirmation: (fn: () => void) => void;
  onChangeMatrix: (newMatrix: number[][]) => HeatmapWriteOutcome;
  onPatchCells?: (
    edits: Array<{ row: number; col: number; value: number }>,
    label?: string
  ) => HeatmapWriteOutcome;
  onPatchRawCells?: (
    edits: Array<{ row: number; col: number; value: number }>,
    label?: string
  ) => HeatmapWriteOutcome;
  onRevertToOriginal?: (selection?: SelectionRange | null) => HeatmapWriteOutcome;
}

export function useHeatmapActions({
  title,
  tableId,
  matrix,
  baseMatrix,
  rawMatrix,
  dtype,
  numRows,
  numCols,
  dispRows,
  dispCols,
  dispMatrix,
  dispSelection,
  viewTransposed,
  readOnly,
  conversionError = null,
  decimals,
  selection,
  activeSelection,
  anchorCell,
  cursorCell,
  stepMode,
  engStep,
  lsbStep,
  regionOpSeqRef,
  actionRef,
  toCanon,
  setSelection,
  setAnchorCell,
  setCursorCell,
  setDisplayMode,
  setIsPercentModalOpen,
  setIsPasteSpecialOpen,
  setPasteSpecialMode,
  setPasteSpecialValue,
  setIsSetConstantOpen,
  handleSelectAll,
  showToast,
  runWithSyncConfirmation,
  onChangeMatrix,
  onPatchCells,
  onPatchRawCells,
  onRevertToOriginal,
}: UseHeatmapActionsParams) {
  const guardEngineeringWrite = useCallback((): boolean => {
    if (!conversionError) return false;
    showToast(
      'Engineering editing is disabled while scaling conversion fails; switch to Raw Dec/Hex or LSB step mode'
    );
    return true;
  }, [conversionError, showToast]);

  const emitMatrixDiff = useCallback(
    (
      next: number[][],
      label: string,
      successMessage?: string,
      onApplied?: () => void
    ): boolean => {
      if (readOnly || guardEngineeringWrite()) return false;
      if (onPatchCells) {
        const edits: Array<{ row: number; col: number; value: number }> = [];
        for (let r = 0; r < numRows; r++) {
          for (let c = 0; c < numCols; c++) {
            const v = next[r]?.[c];
            if (v !== undefined && v !== matrix[r]?.[c]) {
              edits.push({ row: r, col: c, value: v });
            }
          }
        }
        if (edits.length === 0) return false;
        runWithSyncConfirmation(() => {
          try {
            observeWriteOutcome(
              onPatchCells(edits, label),
              () => {
                onApplied?.();
                if (successMessage) showToast(successMessage);
              },
              (errMsg) => showToast(errMsg)
            );
          } catch (err) {
            showToast(formatWriteErrorMessage(err, DEFAULT_HEATMAP_WRITE_ERROR));
          }
        });
        return true;
      }
      runWithSyncConfirmation(() => {
        try {
          observeWriteOutcome(
            onChangeMatrix(next),
            () => {
              onApplied?.();
              if (successMessage) showToast(successMessage);
            },
            (errMsg) => showToast(errMsg)
          );
        } catch (err) {
          showToast(formatWriteErrorMessage(err, DEFAULT_HEATMAP_WRITE_ERROR));
        }
      });
      return true;
    },
    [
      readOnly,
      guardEngineeringWrite,
      onPatchCells,
      onChangeMatrix,
      runWithSyncConfirmation,
      numRows,
      numCols,
      matrix,
      showToast,
    ]
  );

  const canUseLsbStep = Boolean(onPatchRawCells && rawMatrix && dtype !== 'f32');
  const activeStepSize = stepMode === 'lsb' && canUseLsbStep ? lsbStep : engStep;
  const handleStepAdjust = useCallback(
    (direction: 1 | -1, multiplier = 1) => {
      if (readOnly || numRows === 0 || numCols === 0) return;
      const sel = activeSelection;
      if (stepMode === 'lsb' && canUseLsbStep && onPatchRawCells && rawMatrix) {
        const rawDelta = direction * Math.max(1, Math.round(lsbStep)) * multiplier;
        const bounds = dtype ? dtypeNumericBounds(dtype) : null;
        const edits: Array<{ row: number; col: number; value: number }> = [];
        for (let r = sel.minR; r <= sel.maxR; r++) {
          for (let c = sel.minC; c <= sel.maxC; c++) {
            const curRaw = rawMatrix[r]?.[c];
            if (curRaw !== undefined && Number.isFinite(curRaw)) {
              const rawTarget = curRaw + rawDelta;
              const nextVal = bounds ? Math.max(bounds.min, Math.min(bounds.max, rawTarget)) : rawTarget;
              if (nextVal !== curRaw) {
                edits.push({ row: r, col: c, value: nextVal });
              }
            }
          }
        }
        if (edits.length > 0) {
          runWithSyncConfirmation(() => {
            try {
              observeWriteOutcome(
                onPatchRawCells(edits, `LSB Step ${title} (${rawDelta >= 0 ? '+' : ''}${rawDelta})`),
                () => {},
                (errMsg) => showToast(errMsg)
              );
            } catch (err) {
              showToast(formatWriteErrorMessage(err, DEFAULT_HEATMAP_WRITE_ERROR));
            }
          });
        }
        return;
      }
      if (guardEngineeringWrite()) return;
      const delta = direction * engStep * multiplier;
      const next = adjustSelection(matrix, sel.minR, sel.maxR, sel.minC, sel.maxC, delta, decimals);
      emitMatrixDiff(next, `Step ${title} (${delta >= 0 ? '+' : ''}${delta})`);
    },
    [
      readOnly,
      numRows,
      numCols,
      activeSelection,
      stepMode,
      canUseLsbStep,
      onPatchRawCells,
      runWithSyncConfirmation,
      guardEngineeringWrite,
      rawMatrix,
      lsbStep,
      engStep,
      matrix,
      decimals,
      emitMatrixDiff,
      title,
      showToast,
    ]
  );

  const handleOuterInterpolate = useCallback(
    async (mode: 'Linear' | 'CubicCatmullRom') => {
      if (readOnly || numRows === 0 || numCols === 0 || guardEngineeringWrite()) return;
      const seq = ++regionOpSeqRef.current;
      const targetTable = tableId;
      const sel = activeSelection;
      const baseSnapshot = matrix;
      try {
        const res = await bridgeInterpolateMapRegion(
          baseSnapshot,
          {
            row_start: sel.minR,
            row_end: sel.maxR,
            col_start: sel.minC,
            col_end: sel.maxC,
          },
          {
            mode,
            axes: 'AllFourSides',
            allow_extrapolation: true,
            fallback_all_sides: true,
          }
        );
        if (!res || seq !== regionOpSeqRef.current || targetTable !== tableId) return;
        const factor = Math.pow(10, Math.max(0, Math.min(6, decimals)));
        const rounded = res.matrix.map((row, r) =>
          row.map((val, c) =>
            r >= sel.minR && r <= sel.maxR && c >= sel.minC && c <= sel.maxC
              ? Math.round(val * factor) / factor
              : val
          )
        );
        const modeLabel = res.applied_mode === 'CubicCatmullRom' ? 'Cubic' : 'Outer Linear';
        emitMatrixDiff(
          rounded,
          `${modeLabel} Interp ${title}`,
          `${modeLabel} interpolated (${res.applied_axes})`
        );
      } catch {
        if (seq !== regionOpSeqRef.current) return;
        showToast('Select interior cells or leave >= 2 border cells for outer interpolation');
      }
    },
    [readOnly, numRows, numCols, guardEngineeringWrite, regionOpSeqRef, tableId, activeSelection, matrix, decimals, emitMatrixDiff, title, showToast]
  );

  const emitTransformedDispMatrix = useCallback(
    (transformedDisp: number[][], opLabel: string) => {
      if (readOnly || guardEngineeringWrite()) return;
      const canonNext = viewTransposed ? transposeGrid(transformedDisp) : transformedDisp;
      emitMatrixDiff(canonNext, `${opLabel} ${title}`, `${opLabel} applied`);
    },
    [readOnly, guardEngineeringWrite, viewTransposed, emitMatrixDiff, title]
  );

  const resolveDispRange = useCallback((): SelectionRange => {
    if (dispSelection) return dispSelection;
    if (!viewTransposed) return activeSelection;
    const c1 = toCanon(activeSelection.minR, activeSelection.minC);
    const c2 = toCanon(activeSelection.maxR, activeSelection.maxC);
    return {
      minR: Math.min(c1.r, c2.r),
      maxR: Math.max(c1.r, c2.r),
      minC: Math.min(c1.c, c2.c),
      maxC: Math.max(c1.c, c2.c),
    };
  }, [dispSelection, viewTransposed, activeSelection, toCanon]);

  const handleFlipH = useCallback(() => {
    if (readOnly || dispRows === 0 || dispCols === 0 || guardEngineeringWrite()) return;
    const range = resolveDispRange();
    const nextDisp = flipSelectionHorizontal(
      dispMatrix,
      range.minR,
      range.maxR,
      range.minC,
      range.maxC
    );
    emitTransformedDispMatrix(nextDisp, 'Flip Horizontal');
  }, [readOnly, dispRows, dispCols, guardEngineeringWrite, resolveDispRange, dispMatrix, emitTransformedDispMatrix]);

  const handleFlipV = useCallback(() => {
    if (readOnly || dispRows === 0 || dispCols === 0 || guardEngineeringWrite()) return;
    const range = resolveDispRange();
    const nextDisp = flipSelectionVertical(
      dispMatrix,
      range.minR,
      range.maxR,
      range.minC,
      range.maxC
    );
    emitTransformedDispMatrix(nextDisp, 'Flip Vertical');
  }, [readOnly, dispRows, dispCols, guardEngineeringWrite, resolveDispRange, dispMatrix, emitTransformedDispMatrix]);

  const handleMirrorLR = useCallback(() => {
    if (readOnly || dispRows === 0 || dispCols === 0 || guardEngineeringWrite()) return;
    const range = resolveDispRange();
    const nextDisp = mirrorSelectionLeftToRight(
      dispMatrix,
      range.minR,
      range.maxR,
      range.minC,
      range.maxC
    );
    emitTransformedDispMatrix(nextDisp, 'Mirror L->R');
  }, [readOnly, dispRows, dispCols, guardEngineeringWrite, resolveDispRange, dispMatrix, emitTransformedDispMatrix]);

  const canTransposeSelection = useMemo(() => {
    const sel = activeSelection;
    const sr = sel.maxR - sel.minR;
    const sc = sel.maxC - sel.minC;
    return sr > 0 && sr === sc;
  }, [activeSelection]);

  const handleTransposeSelection = useCallback(() => {
    if (readOnly || numRows === 0 || numCols === 0 || guardEngineeringWrite()) return;
    const sel = activeSelection;
    const res = transposeSelectionSquare(matrix, sel.minR, sel.maxR, sel.minC, sel.maxC);
    if (!res.transposed) {
      showToast('Select a square multi-cell region to transpose');
      return;
    }
    emitMatrixDiff(res.matrix, `Transpose Selection ${title}`, 'Transposed square selection');
  }, [readOnly, numRows, numCols, guardEngineeringWrite, activeSelection, matrix, emitMatrixDiff, title, showToast]);

  const handleInterpolate2D = useCallback(() => {
    if (readOnly || numRows === 0 || numCols === 0 || guardEngineeringWrite()) return;
    const sel = activeSelection;
    emitMatrixDiff(
      interpolate2D(matrix, sel.minR, sel.maxR, sel.minC, sel.maxC),
      `Interpolate 2D ${title}`,
      `Bilinear interpolated ${sel.maxR - sel.minR + 1}x${sel.maxC - sel.minC + 1} cells`
    );
  }, [readOnly, numRows, numCols, guardEngineeringWrite, activeSelection, matrix, emitMatrixDiff, title]);

  const handleInterpolateHorizontal = useCallback(() => {
    if (readOnly || numRows === 0 || numCols === 0 || guardEngineeringWrite()) return;
    const sel = activeSelection;
    const next = viewTransposed
      ? interpolateVertical(matrix, sel.minR, sel.maxR, sel.minC, sel.maxC)
      : interpolateHorizontal(matrix, sel.minR, sel.maxR, sel.minC, sel.maxC);
    emitMatrixDiff(
      next,
      `Interpolate Horizontal ${title}`,
      'Horizontal interpolated rows'
    );
  }, [readOnly, numRows, numCols, guardEngineeringWrite, viewTransposed, activeSelection, matrix, emitMatrixDiff, title]);

  const handleInterpolateVertical = useCallback(() => {
    if (readOnly || numRows === 0 || numCols === 0 || guardEngineeringWrite()) return;
    const sel = activeSelection;
    const next = viewTransposed
      ? interpolateHorizontal(matrix, sel.minR, sel.maxR, sel.minC, sel.maxC)
      : interpolateVertical(matrix, sel.minR, sel.maxR, sel.minC, sel.maxC);
    emitMatrixDiff(
      next,
      `Interpolate Vertical ${title}`,
      'Vertical interpolated columns'
    );
  }, [readOnly, numRows, numCols, guardEngineeringWrite, viewTransposed, activeSelection, matrix, emitMatrixDiff, title]);

  const handleSmooth3x3 = useCallback(() => {
    if (readOnly || numRows === 0 || numCols === 0 || guardEngineeringWrite()) return;
    const sel = activeSelection;
    emitMatrixDiff(
      smooth3x3(matrix, sel.minR, sel.maxR, sel.minC, sel.maxC, decimals),
      `Smooth 3x3 ${title}`,
      `Smoothed 3x3 on selection (${sel.maxR - sel.minR + 1}x${sel.maxC - sel.minC + 1} cells)`
    );
  }, [readOnly, numRows, numCols, guardEngineeringWrite, activeSelection, matrix, decimals, emitMatrixDiff, title]);

  const handleApplyPercentage = useCallback(
    (pct: number) => {
      if (readOnly || numRows === 0 || numCols === 0 || isNaN(pct) || guardEngineeringWrite()) {
        return;
      }
      const sel = activeSelection;
      emitMatrixDiff(
        scaleSelection(matrix, sel.minR, sel.maxR, sel.minC, sel.maxC, pct, decimals),
        `Scale ${title} (${pct > 0 ? '+' : ''}${pct}%)`,
        `Adjusted selection by ${pct > 0 ? '+' : ''}${pct}%`,
        () => setIsPercentModalOpen(false)
      );
    },
    [readOnly, numRows, numCols, guardEngineeringWrite, activeSelection, matrix, decimals, emitMatrixDiff, title, setIsPercentModalOpen]
  );

  const handleCopyTSV = useCallback(async (clipboardData?: DataTransfer | null) => {
    if (numRows === 0 || numCols === 0) return;
    const text = serializeSelectionToTsv(matrix, activeSelection, decimals);
    const copiedCount = `${activeSelection.maxR - activeSelection.minR + 1}x${activeSelection.maxC - activeSelection.minC + 1}`;
    if (clipboardData && typeof clipboardData.setData === 'function') {
      clipboardData.setData('text/plain', text);
      showToast(`Copied ${copiedCount} cells (TSV)`);
      return;
    }
    try {
      await navigator.clipboard.writeText(text);
      showToast(`Copied ${copiedCount} cells (TSV)`);
    } catch {
      showToast('Clipboard copy failed');
    }
  }, [numRows, numCols, activeSelection, matrix, decimals, showToast]);

  const handlePasteTSV = useCallback(
    async (clipboardText?: string) => {
      if (readOnly || numRows === 0 || numCols === 0 || guardEngineeringWrite()) return;
      let text = clipboardText;
      if (!text) {
        try {
          text = await navigator.clipboard.readText();
        } catch {
          showToast('Clipboard read failed');
          return;
        }
      }
      const res = applyTsvPaste(matrix, activeSelection, decimals, text);
      if (!res) return;
      emitMatrixDiff(
        res.next,
        `Paste ${res.pastedCount} cell(s) to ${title}`,
        `Pasted ${res.pastedCount} cells from clipboard`,
        () => setSelection(res.range)
      );
    },
    [readOnly, numRows, numCols, guardEngineeringWrite, matrix, activeSelection, decimals, emitMatrixDiff, title, setSelection, showToast]
  );

  const handlePasteSpecial = useCallback(
    async (mode: 'add' | 'multiply', explicitText?: string) => {
      if (readOnly || numRows === 0 || numCols === 0 || guardEngineeringWrite()) return;
      let text = explicitText;
      if (!text) {
        try {
          text = await navigator.clipboard.readText();
        } catch {
          showToast('Clipboard read failed');
          return;
        }
      }
      if (!text || text.trim() === '') {
        showToast('Clipboard is empty');
        return;
      }
      const res = applyPasteSpecial(matrix, activeSelection, decimals, mode, text);
      if (!res) return;
      emitMatrixDiff(
        res.next,
        `Paste Special (${mode}) ${title}`,
        `Paste Special (${mode === 'add' ? 'Added' : 'Multiplied'}) ${res.modifiedCount} cells`,
        () => setIsPasteSpecialOpen(false)
      );
    },
    [readOnly, numRows, numCols, guardEngineeringWrite, matrix, activeSelection, decimals, emitMatrixDiff, title, setIsPasteSpecialOpen, showToast]
  );

  const handleApplySetConstant = useCallback(
    (constantVal: number) => {
      if (
        readOnly ||
        numRows === 0 ||
        numCols === 0 ||
        !Number.isFinite(constantVal) ||
        guardEngineeringWrite()
      ) {
        return;
      }
      const rounded = Number(constantVal.toFixed(decimals));
      const sel = activeSelection;
      const next = matrix.map((row, r) =>
        row.map((val, c) =>
          r >= sel.minR && r <= sel.maxR && c >= sel.minC && c <= sel.maxC ? rounded : val
        )
      );
      const count = (sel.maxR - sel.minR + 1) * (sel.maxC - sel.minC + 1);
      emitMatrixDiff(
        next,
        `Set Constant (${rounded}) on ${title}`,
        `Assigned ${rounded} to ${count} cells`,
        () => setIsSetConstantOpen(false)
      );
    },
    [readOnly, numRows, numCols, guardEngineeringWrite, decimals, activeSelection, matrix, emitMatrixDiff, title, setIsSetConstantOpen]
  );

  const handleRevertSelection = useCallback(() => {
    if (readOnly || numRows === 0 || numCols === 0) return;
    if (onRevertToOriginal) {
      runWithSyncConfirmation(() => {
        try {
          observeWriteOutcome(
            onRevertToOriginal(selection ?? activeSelection),
            () => {},
            (errMsg) => showToast(errMsg)
          );
        } catch (err) {
          showToast(formatWriteErrorMessage(err, DEFAULT_HEATMAP_WRITE_ERROR));
        }
      });
      return;
    }
    if (guardEngineeringWrite()) return;
    if (!baseMatrix) {
      showToast('No stock baseline loaded for revert');
      return;
    }
    const sel = activeSelection;
    const edits: Array<{ row: number; col: number; value: number }> = [];
    const next = matrix.map((row, r) =>
      row.map((val, c) => {
        if (r >= sel.minR && r <= sel.maxR && c >= sel.minC && c <= sel.maxC) {
          const stock = baseMatrix[r]?.[c];
          if (stock !== undefined && stock !== val) {
            edits.push({ row: r, col: c, value: stock });
            return stock;
          }
        }
        return val;
      })
    );
    if (edits.length === 0) {
      showToast('Selection already matches stock');
      return;
    }
    runWithSyncConfirmation(() => {
      try {
        const res = onPatchCells
          ? onPatchCells(edits, `Revert ${edits.length} cell(s) on ${title}`)
          : onChangeMatrix(next);
        observeWriteOutcome(
          res,
          () => showToast(`Reverted ${edits.length} cell(s) to stock`),
          (errMsg) => showToast(errMsg)
        );
      } catch (err) {
        showToast(formatWriteErrorMessage(err, DEFAULT_HEATMAP_WRITE_ERROR));
      }
    });
  }, [readOnly, numRows, numCols, onRevertToOriginal, guardEngineeringWrite, runWithSyncConfirmation, selection, activeSelection, baseMatrix, matrix, onPatchCells, onChangeMatrix, title, showToast]);

  const handleInvertSelection = useCallback(() => {
    if (numRows === 0 || numCols === 0) return;
    const sel = activeSelection;
    const coversAll =
      sel.minR === 0 && sel.maxR === numRows - 1 && sel.minC === 0 && sel.maxC === numCols - 1;
    if (coversAll) {
      const target = cursorCell || anchorCell || { r: 0, c: 0 };
      setSelection({ minR: target.r, maxR: target.r, minC: target.c, maxC: target.c });
      return;
    }
    if (sel.minR > 0) {
      setSelection({ minR: 0, maxR: sel.minR - 1, minC: 0, maxC: numCols - 1 });
    } else if (sel.maxR < numRows - 1) {
      setSelection({ minR: sel.maxR + 1, maxR: numRows - 1, minC: 0, maxC: numCols - 1 });
    } else if (sel.minC > 0) {
      setSelection({ minR: 0, maxR: numRows - 1, minC: 0, maxC: sel.minC - 1 });
    } else if (sel.maxC < numCols - 1) {
      setSelection({ minR: 0, maxR: numRows - 1, minC: sel.maxC + 1, maxC: numCols - 1 });
    }
  }, [numRows, numCols, activeSelection, cursorCell, anchorCell, setSelection]);

  useImperativeHandle(
    actionRef,
    () => ({
      copySelection: () => void handleCopyTSV(),
      pasteSelection: () => void handlePasteTSV(),
      pasteSpecial: (mode) => {
        if (readOnly || guardEngineeringWrite()) return;
        if (mode === 'multiply' || mode === 'add') {
          setPasteSpecialMode(mode);
          setIsPasteSpecialOpen(true);
        } else {
          setDisplayMode('raw_hex');
        }
      },
      selectAll: handleSelectAll,
      invertSelection: handleInvertSelection,
      clearSelection: () => {
        setAnchorCell(null);
        setCursorCell(null);
        setSelection(null);
      },
      openMathDialog: (op) => {
        if (readOnly || guardEngineeringWrite()) return;
        if (op === 'set') {
          setIsSetConstantOpen(true);
        } else if (op === 'add') {
          setPasteSpecialMode('add');
          setIsPasteSpecialOpen(true);
        } else if (op === 'subtract') {
          setPasteSpecialMode('add');
          setPasteSpecialValue((v) => (v.startsWith('-') ? v : `-${v.replace(/^\+/, '')}`));
          setIsPasteSpecialOpen(true);
        } else {
          setIsPercentModalOpen(true);
        }
      },
      applySmooth3x3: handleSmooth3x3,
      applyInterpolate: (mode) => {
        if (mode === 'horizontal') handleInterpolateHorizontal();
        else if (mode === 'vertical') handleInterpolateVertical();
        else handleInterpolate2D();
      },
      revertSelectionToOriginal: handleRevertSelection,
    }),
    [
      handleCopyTSV,
      handlePasteTSV,
      setDisplayMode,
      handleSelectAll,
      handleInvertSelection,
      setSelection,
      handleSmooth3x3,
      handleInterpolateHorizontal,
      handleInterpolateVertical,
      handleInterpolate2D,
      handleRevertSelection,
    ]
  );

  const latestHandlersRef = useRef({
    guardEngineeringWrite,
    handleStepAdjust,
    handleOuterInterpolate,
    handleFlipH,
    handleFlipV,
    handleMirrorLR,
    handleTransposeSelection,
    handleInterpolate2D,
    handleInterpolateHorizontal,
    handleInterpolateVertical,
    handleSmooth3x3,
    handleApplyPercentage,
    handleCopyTSV,
    handlePasteTSV,
    handlePasteSpecial,
    handleApplySetConstant,
    handleRevertSelection,
  });
  latestHandlersRef.current = {
    guardEngineeringWrite,
    handleStepAdjust,
    handleOuterInterpolate,
    handleFlipH,
    handleFlipV,
    handleMirrorLR,
    handleTransposeSelection,
    handleInterpolate2D,
    handleInterpolateHorizontal,
    handleInterpolateVertical,
    handleSmooth3x3,
    handleApplyPercentage,
    handleCopyTSV,
    handlePasteTSV,
    handlePasteSpecial,
    handleApplySetConstant,
    handleRevertSelection,
  };

  const stableHandlers = useMemo(
    () => ({
      guardEngineeringWrite: () => latestHandlersRef.current.guardEngineeringWrite(),
      handleStepAdjust: (direction: 1 | -1, multiplier = 1) =>
        latestHandlersRef.current.handleStepAdjust(direction, multiplier),
      handleOuterInterpolate: (mode: 'Linear' | 'CubicCatmullRom') =>
        latestHandlersRef.current.handleOuterInterpolate(mode),
      handleFlipH: () => latestHandlersRef.current.handleFlipH(),
      handleFlipV: () => latestHandlersRef.current.handleFlipV(),
      handleMirrorLR: () => latestHandlersRef.current.handleMirrorLR(),
      handleTransposeSelection: () => latestHandlersRef.current.handleTransposeSelection(),
      handleInterpolate2D: () => latestHandlersRef.current.handleInterpolate2D(),
      handleInterpolateHorizontal: () => latestHandlersRef.current.handleInterpolateHorizontal(),
      handleInterpolateVertical: () => latestHandlersRef.current.handleInterpolateVertical(),
      handleSmooth3x3: () => latestHandlersRef.current.handleSmooth3x3(),
      handleApplyPercentage: (pct: number) => latestHandlersRef.current.handleApplyPercentage(pct),
      handleCopyTSV: (clipboardData?: DataTransfer | null) =>
        latestHandlersRef.current.handleCopyTSV(clipboardData),
      handlePasteTSV: (clipboardText?: string) =>
        latestHandlersRef.current.handlePasteTSV(clipboardText),
      handlePasteSpecial: (mode: 'add' | 'multiply', explicitText?: string) =>
        latestHandlersRef.current.handlePasteSpecial(mode, explicitText),
      handleApplySetConstant: (constantVal: number) =>
        latestHandlersRef.current.handleApplySetConstant(constantVal),
      handleRevertSelection: () => latestHandlersRef.current.handleRevertSelection(),
    }),
    []
  );

  return {
    canUseLsbStep,
    activeStepSize,
    canTransposeSelection,
    ...stableHandlers,
  };
}
