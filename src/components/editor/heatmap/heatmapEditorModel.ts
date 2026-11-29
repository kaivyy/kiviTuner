import { parseFlexibleNumericInput } from '../scalarFlagModel.ts';

export interface KeyEventTargetLike {
  tagName?: string;
  isContentEditable?: boolean;
  getAttribute?: (name: string) => string | null;
}

/**
 * Prevents grid keyboard/paste handlers from hijacking typing inside filter/toolbar/dialog controls
 * while still allowing the inline heatmap cell input (`data-cell-editor="true"`).
 */
export function shouldIgnoreHeatmapKeyTarget(target: unknown): boolean {
  if (!target || typeof target !== 'object') return false;
  const el = target as KeyEventTargetLike;
  if (el.getAttribute?.('data-cell-editor') === 'true') return false;
  const tag = (el.tagName ?? '').toUpperCase();
  if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return true;
  if (el.isContentEditable) return true;
  return false;
}

export interface HeatmapRowCallbackProps {
  onRowHeaderClick: unknown;
  onCellMouseDown: unknown;
  onCellMouseEnter: unknown;
  onStartEdit: unknown;
  onChangeEditingValue: unknown;
  onCommitEdit: unknown;
  onStartEditYHeader?: unknown;
  onChangeYHeaderValue?: unknown;
  onCommitYHeader?: unknown;
  onCancelYHeader?: unknown;
}

/** Ensures `React.memo` never preserves stale drag or edit closures inside `HeatmapRow`. */
export function areHeatmapRowCallbacksEqual(
  prev: HeatmapRowCallbackProps,
  next: HeatmapRowCallbackProps
): boolean {
  return (
    prev.onRowHeaderClick === next.onRowHeaderClick &&
    prev.onCellMouseDown === next.onCellMouseDown &&
    prev.onCellMouseEnter === next.onCellMouseEnter &&
    prev.onStartEdit === next.onStartEdit &&
    prev.onChangeEditingValue === next.onChangeEditingValue &&
    prev.onCommitEdit === next.onCommitEdit &&
    prev.onStartEditYHeader === next.onStartEditYHeader &&
    prev.onChangeYHeaderValue === next.onChangeYHeaderValue &&
    prev.onCommitYHeader === next.onCommitYHeader &&
    prev.onCancelYHeader === next.onCancelYHeader
  );
}

/**
 * Converts client Y pointer coordinates inside a `preserveAspectRatio="xMidYMid meet"`
 * SVG container into SVG viewBox Y coordinates, eliminating letterbox vertical offset drift.
 */
export function clientYToSvgY(
  clientY: number,
  rect: { top: number; width: number; height: number },
  svgWidth: number,
  svgHeight: number
): number | null {
  if (rect.width <= 0 || rect.height <= 0 || svgWidth <= 0 || svgHeight <= 0) {
    return null;
  }
  const scale = Math.min(rect.width / svgWidth, rect.height / svgHeight);
  if (!Number.isFinite(scale) || scale <= 0) return null;
  const drawnH = svgHeight * scale;
  const offsetTop = rect.top + (rect.height - drawnH) / 2;
  return ((clientY - offsetTop) / drawnH) * svgHeight;
}

export interface CellCommitValidationOptions {
  minVal?: number | null;
  maxVal?: number | null;
  useLowRange?: boolean;
  useHighRange?: boolean;
  disableArbitraryInput?: boolean;
  lookupEntries?: Array<{ input: string; output: string }> | null;
}

/**
 * Validates and clamps a committed table cell value against XDF `VALUELOOKUP` lock (`0x04`)
 * and optional `min_val` / `max_val` limits.
 */
export function validateCellCommitValue(
  inputValue: number,
  options: CellCommitValidationOptions
): { accepted: boolean; value: number } {
  if (!Number.isFinite(inputValue)) {
    return { accepted: false, value: inputValue };
  }
  const entries = options.lookupEntries;
  if (options.disableArbitraryInput && entries && entries.length > 0) {
    const matched = entries.find((e) => {
      const n = parseFlexibleNumericInput(e.input);
      return n !== null && Math.abs(n - inputValue) < 1e-4;
    });
    if (!matched) {
      return { accepted: false, value: inputValue };
    }
    const parsed = parseFlexibleNumericInput(matched.input);
    return { accepted: true, value: parsed ?? inputValue };
  }

  let next = inputValue;
  if (
    options.minVal !== null &&
    options.minVal !== undefined &&
    Number.isFinite(options.minVal) &&
    (options.useLowRange ?? true)
  ) {
    next = Math.max(options.minVal, next);
  }
  if (
    options.maxVal !== null &&
    options.maxVal !== undefined &&
    Number.isFinite(options.maxVal) &&
    (options.useHighRange ?? true)
  ) {
    next = Math.min(options.maxVal, next);
  }
  return { accepted: true, value: next };
}
