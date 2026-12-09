import React from 'react';
import { isPrimaryModifierPressed, matchesShortcutKey } from '../../../lib/keyboardPlatform.ts';
import type { SelectionRange } from '../HeatmapTable';
import { shouldIgnoreHeatmapKeyTarget } from './heatmapEditorModel.ts';

export interface UseHeatmapKeyboardParams {
  onRestoreFocus?: () => void;
  isPercentModalOpen: boolean;
  isPasteSpecialOpen: boolean;
  isSetConstantOpen: boolean;
  editingCell: { r: number; c: number; value: string } | null;
  readOnly: boolean;
  conversionError?: string | null;
  displayMode?: 'engineering' | 'raw_hex' | 'raw_dec' | 'delta' | 'percent_delta';
  onStartCellEdit?: (r: number, c: number, currentVal: number) => void;
  onGuardEngineeringAction?: () => boolean;
  numRows: number;
  dispRows: number;
  dispCols: number;
  viewTransposed: boolean;
  coarseMultiplier: number;
  matrix: number[][];
  decimals: number;
  anchorCell: { r: number; c: number } | null;
  cursorCell: { r: number; c: number } | null;
  activeSelection: SelectionRange;
  toCanon: (dr: number, dc: number) => { r: number; c: number };
  formatInitialEditValue: (r: number, c: number, scaledVal: number) => string;
  commitEdit: () => void;
  setIsPercentModalOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setIsPasteSpecialOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setPasteSpecialMode: React.Dispatch<React.SetStateAction<'add' | 'multiply'>>;
  setIsSetConstantOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setConstantInput: React.Dispatch<React.SetStateAction<string>>;
  setEditingCell: React.Dispatch<React.SetStateAction<{ r: number; c: number; value: string } | null>>;
  setAnchorCell: React.Dispatch<React.SetStateAction<{ r: number; c: number } | null>>;
  setCursorCell: React.Dispatch<React.SetStateAction<{ r: number; c: number } | null>>;
  setSelection: (newSel: SelectionRange | null) => void;
  handleCopyTSV: (clipboardData?: DataTransfer | null) => Promise<void> | void;
  handlePasteTSV: (clipboardText?: string) => Promise<void>;
  handleSelectAll: () => void;
  handleStepAdjust: (direction: 1 | -1, multiplier?: number) => void;
  handleRevertSelection: () => void;
  handleSmooth3x3: () => void;
  handleInterpolate2D: () => void;
  handleInterpolateHorizontal: () => void;
  handleInterpolateVertical: () => void;
  handleOuterInterpolate: (mode: 'Linear' | 'CubicCatmullRom') => Promise<void>;
}

export function useHeatmapKeyboard({
  onRestoreFocus,
  isPercentModalOpen,
  isPasteSpecialOpen,
  isSetConstantOpen,
  editingCell,
  readOnly,
  conversionError = null,
  displayMode = 'engineering',
  onStartCellEdit,
  onGuardEngineeringAction,
  numRows,
  dispRows,
  dispCols,
  viewTransposed,
  coarseMultiplier,
  matrix,
  decimals,
  anchorCell,
  cursorCell,
  activeSelection,
  toCanon,
  formatInitialEditValue,
  commitEdit,
  setIsPercentModalOpen,
  setIsPasteSpecialOpen,
  setPasteSpecialMode,
  setIsSetConstantOpen,
  setConstantInput,
  setEditingCell,
  setAnchorCell,
  setCursorCell,
  setSelection,
  handleCopyTSV,
  handlePasteTSV,
  handleSelectAll,
  handleStepAdjust,
  handleRevertSelection,
  handleSmooth3x3,
  handleInterpolate2D,
  handleInterpolateHorizontal,
  handleInterpolateVertical,
  handleOuterInterpolate,
}: UseHeatmapKeyboardParams) {
  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.nativeEvent?.isComposing || e.key === 'Dead' || e.key === 'Process') {
      return;
    }
    if (shouldIgnoreHeatmapKeyTarget(e.target)) {
      return;
    }
    if (isPercentModalOpen || isPasteSpecialOpen || isSetConstantOpen) {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        e.nativeEvent.stopImmediatePropagation?.();
        setIsPercentModalOpen(false);
        setIsPasteSpecialOpen(false);
        setIsSetConstantOpen(false);
        requestAnimationFrame(() => onRestoreFocus?.());
      }
      return;
    }
    if (editingCell) {
      if (e.key === 'Enter') {
        e.preventDefault();
        commitEdit();
        if (editingCell.r < numRows - 1) {
          const nextR = editingCell.r + 1;
          setAnchorCell({ r: nextR, c: editingCell.c });
          setCursorCell({ r: nextR, c: editingCell.c });
          setSelection({ minR: nextR, maxR: nextR, minC: editingCell.c, maxC: editingCell.c });
        }
        requestAnimationFrame(() => onRestoreFocus?.());
      } else if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        e.nativeEvent.stopImmediatePropagation?.();
        setEditingCell(null);
        requestAnimationFrame(() => onRestoreFocus?.());
      }
      return;
    }

    const noModifier = !e.ctrlKey && !e.metaKey && !e.altKey;
    const primary = isPrimaryModifierPressed(e);

    if (primary && !e.altKey && matchesShortcutKey(e, 'c', 'KeyC')) {
      e.preventDefault();
      void handleCopyTSV();
      return;
    }
    if (primary && !e.altKey && matchesShortcutKey(e, 'v', 'KeyV')) {
      e.preventDefault();
      if (readOnly) return;
      if (e.shiftKey) {
        if (conversionError && onGuardEngineeringAction?.()) return;
        setIsPasteSpecialOpen(true);
      } else {
        handlePasteTSV();
      }
      return;
    }
    if (primary && !e.shiftKey && !e.altKey && matchesShortcutKey(e, 'a', 'KeyA')) {
      e.preventDefault();
      handleSelectAll();
      return;
    }
    if ((e.key === '+' || (e.key === '=' && e.shiftKey)) && noModifier) {
      e.preventDefault();
      handleStepAdjust(1, 1);
      return;
    }
    if (e.key === 'PageUp' && noModifier) {
      e.preventDefault();
      handleStepAdjust(1, coarseMultiplier);
      return;
    }
    if (e.key === '=' && noModifier && !e.shiftKey) {
      e.preventDefault();
      if (readOnly) return;
      if (conversionError && onGuardEngineeringAction?.()) return;
      const target = cursorCell || anchorCell || { r: activeSelection.minR, c: activeSelection.minC };
      const currentVal = matrix[target.r]?.[target.c] ?? 0;
      setConstantInput(currentVal.toFixed(decimals));
      setIsSetConstantOpen(true);
      return;
    }
    if (e.key === '*' && noModifier) {
      e.preventDefault();
      if (readOnly) return;
      if (conversionError && onGuardEngineeringAction?.()) return;
      setPasteSpecialMode('multiply');
      setIsPasteSpecialOpen(true);
      return;
    }
    if ((e.key === '-' || e.key === '_') && noModifier) {
      e.preventDefault();
      handleStepAdjust(-1, 1);
      return;
    }
    if (e.key === 'PageDown' && noModifier) {
      e.preventDefault();
      handleStepAdjust(-1, coarseMultiplier);
      return;
    }
    if ((e.key === 'Backspace' || e.key === 'Delete') && noModifier) {
      e.preventDefault();
      handleRevertSelection();
      return;
    }
    if (noModifier && e.key.toLowerCase() === 's') {
      e.preventDefault();
      handleSmooth3x3();
      return;
    }
    if (noModifier && e.key.toLowerCase() === 'i') {
      e.preventDefault();
      handleInterpolate2D();
      return;
    }
    if (noModifier && e.key.toLowerCase() === 'h') {
      e.preventDefault();
      handleInterpolateHorizontal();
      return;
    }
    if (noModifier && e.key.toLowerCase() === 'v') {
      e.preventDefault();
      handleInterpolateVertical();
      return;
    }
    if (noModifier && e.key.toLowerCase() === 'o') {
      e.preventDefault();
      void handleOuterInterpolate('Linear');
      return;
    }
    if (noModifier && e.key.toLowerCase() === 'c') {
      e.preventDefault();
      void handleOuterInterpolate('CubicCatmullRom');
      return;
    }
    if (noModifier && (e.key.toLowerCase() === 'p' || e.key === '%')) {
      e.preventDefault();
      if (readOnly) return;
      if (conversionError && onGuardEngineeringAction?.()) return;
      setIsPercentModalOpen(true);
      return;
    }
    if (e.key === 'Enter') {
      e.preventDefault();
      if (readOnly) return;
      if (
        conversionError &&
        displayMode !== 'raw_hex' &&
        displayMode !== 'raw_dec' &&
        onGuardEngineeringAction?.()
      ) {
        return;
      }
      const target = cursorCell || anchorCell || { r: activeSelection.minR, c: activeSelection.minC };
      const currentVal = matrix[target.r]?.[target.c] ?? 0;
      if (onStartCellEdit) {
        onStartCellEdit(target.r, target.c, currentVal);
      } else {
        setEditingCell({
          r: target.r,
          c: target.c,
          value: formatInitialEditValue(target.r, target.c, currentVal),
        });
      }
      return;
    }

    if (['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(e.key)) {
      e.preventDefault();
      const canonAnchor = anchorCell || { r: activeSelection.minR, c: activeSelection.minC };
      const canonCurrent = e.shiftKey ? (cursorCell || canonAnchor) : canonAnchor;
      const dispCur = viewTransposed
        ? { r: canonCurrent.c, c: canonCurrent.r }
        : canonCurrent;
      let nextDispR = dispCur.r;
      let nextDispC = dispCur.c;
      if (e.key === 'ArrowUp') nextDispR = Math.max(0, dispCur.r - 1);
      if (e.key === 'ArrowDown') nextDispR = Math.min(dispRows - 1, dispCur.r + 1);
      if (e.key === 'ArrowLeft') nextDispC = Math.max(0, dispCur.c - 1);
      if (e.key === 'ArrowRight') nextDispC = Math.min(dispCols - 1, dispCur.c + 1);
      const { r: newR, c: newC } = toCanon(nextDispR, nextDispC);
      if (e.shiftKey) {
        if (!anchorCell) setAnchorCell(canonAnchor);
        setCursorCell({ r: newR, c: newC });
        setSelection({
          minR: Math.min(canonAnchor.r, newR),
          maxR: Math.max(canonAnchor.r, newR),
          minC: Math.min(canonAnchor.c, newC),
          maxC: Math.max(canonAnchor.c, newC),
        });
      } else {
        setAnchorCell({ r: newR, c: newC });
        setCursorCell({ r: newR, c: newC });
        setSelection({ minR: newR, maxR: newR, minC: newC, maxC: newC });
      }
    }
  };

  const handleContainerCopy = (e: React.ClipboardEvent) => {
    if (editingCell || shouldIgnoreHeatmapKeyTarget(e.target)) return;
    const text = typeof window !== 'undefined' ? window.getSelection()?.toString() ?? '' : '';
    if (text) return;
    e.preventDefault();
    const nativeClipboard =
      e.clipboardData ?? (e.nativeEvent as ClipboardEvent | undefined)?.clipboardData ?? null;
    void handleCopyTSV(nativeClipboard);
  };

  const handleContainerPaste = (e: React.ClipboardEvent) => {
    if (editingCell || shouldIgnoreHeatmapKeyTarget(e.target)) return;
    const text = e.clipboardData.getData('text');
    if (text) {
      e.preventDefault();
      handlePasteTSV(text);
    }
  };

  return { handleKeyDown, handleContainerCopy, handleContainerPaste };
}
