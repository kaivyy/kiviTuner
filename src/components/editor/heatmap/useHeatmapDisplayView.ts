import { useCallback, useMemo } from 'react';
import type { CellCoordinate } from '../../../lib/crosshairModel';
import { isAxisRomEditable } from '../../../lib/matrixRom';
import type { ZHistogramState } from '../../../lib/telemetryHistogram';
import type { AxisDef } from '../../../types/kivi';
import type { SelectionRange } from '../HeatmapTable';

export function transposeGrid<T>(grid: T[][]): T[][] {
  const rows = grid.length;
  const cols = grid[0]?.length ?? 0;
  if (rows === 0 || cols === 0) return grid;
  return Array.from({ length: cols }, (_, c) =>
    Array.from({ length: rows }, (_, r) => grid[r][c])
  );
}

export interface UseHeatmapDisplayViewParams {
  numRows: number;
  numCols: number;
  viewTransposed: boolean;
  matrix: number[][];
  engineeringMatrix?: Array<Array<number | null>> | null;
  baseMatrix?: number[][];
  rawMatrix?: number[][];
  romSize?: number;
  previewMatrix: number[][] | null;
  histogramGrid: ZHistogramState['grid'];
  xLabels?: (string | number)[];
  yLabels?: (string | number)[];
  xAxisName: string;
  yAxisName: string;
  selection: SelectionRange | null;
  anchorCell: { r: number; c: number } | null;
  activeCorrelatedCell: CellCoordinate | null;
  editingCell: { r: number; c: number; value: string } | null;
  readOnly: boolean;
  onPatchAxis?: (
    axisKind: 'x' | 'y',
    newBreakpoints: number[],
    resampleZ: boolean,
    label?: string
  ) => Promise<boolean> | void;
  xAxisDef: AxisDef | null;
  yAxisDef: AxisDef | null;
}

export function useHeatmapDisplayView({
  numRows,
  numCols,
  viewTransposed,
  matrix,
  engineeringMatrix,
  baseMatrix,
  rawMatrix,
  romSize,
  previewMatrix,
  histogramGrid,
  xLabels,
  yLabels,
  xAxisName,
  yAxisName,
  selection,
  anchorCell,
  activeCorrelatedCell,
  editingCell,
  readOnly,
  onPatchAxis,
  xAxisDef,
  yAxisDef,
}: UseHeatmapDisplayViewParams) {
  const toCanon = useCallback(
    (dr: number, dc: number) => (viewTransposed ? { r: dc, c: dr } : { r: dr, c: dc }),
    [viewTransposed]
  );

  const dispRows = viewTransposed ? numCols : numRows;
  const dispCols = viewTransposed ? numRows : numCols;

  const dispMatrix = useMemo(
    () => (viewTransposed ? transposeGrid(matrix) : matrix),
    [matrix, viewTransposed]
  );
  const dispEngineeringMatrix = useMemo(
    () =>
      engineeringMatrix && viewTransposed ? transposeGrid(engineeringMatrix) : engineeringMatrix,
    [engineeringMatrix, viewTransposed]
  );
  const dispBaseMatrix = useMemo(
    () => (baseMatrix && viewTransposed ? transposeGrid(baseMatrix) : baseMatrix),
    [baseMatrix, viewTransposed]
  );
  const dispRawMatrix = useMemo(
    () => (rawMatrix && viewTransposed ? transposeGrid(rawMatrix) : rawMatrix),
    [rawMatrix, viewTransposed]
  );
  const dispPreviewMatrix: number[][] | null = useMemo(
    () => (previewMatrix && viewTransposed ? transposeGrid(previewMatrix) : previewMatrix),
    [previewMatrix, viewTransposed]
  );
  const dispHistogramGrid = useMemo(
    () => (viewTransposed ? transposeGrid(histogramGrid) : histogramGrid),
    [histogramGrid, viewTransposed]
  );
  const dispXLabels = viewTransposed ? yLabels : xLabels;
  const dispYLabels = viewTransposed ? xLabels : yLabels;
  const dispXAxisName = viewTransposed ? yAxisName : xAxisName;
  const dispYAxisName = viewTransposed ? xAxisName : yAxisName;

  const dispSelection: SelectionRange | null = useMemo(() => {
    if (!selection) return null;
    return viewTransposed
      ? {
          minR: selection.minC,
          maxR: selection.maxC,
          minC: selection.minR,
          maxC: selection.maxR,
        }
      : selection;
  }, [selection, viewTransposed]);

  const dispAnchorCell = useMemo(() => {
    if (!anchorCell) return null;
    return viewTransposed ? { r: anchorCell.c, c: anchorCell.r } : anchorCell;
  }, [anchorCell, viewTransposed]);

  const dispCorrelatedCell = useMemo(() => {
    if (!activeCorrelatedCell) return null;
    return viewTransposed
      ? { r: activeCorrelatedCell.c, c: activeCorrelatedCell.r }
      : activeCorrelatedCell;
  }, [activeCorrelatedCell, viewTransposed]);

  const dispEditingCell = useMemo(() => {
    if (!editingCell) return null;
    return viewTransposed
      ? { r: editingCell.c, c: editingCell.r, value: editingCell.value }
      : editingCell;
  }, [editingCell, viewTransposed]);

  const xAxisEditable = useMemo(
    () => Boolean(!readOnly && onPatchAxis && isAxisRomEditable(xAxisDef, romSize)),
    [readOnly, onPatchAxis, xAxisDef, romSize]
  );
  const yAxisEditable = useMemo(
    () => Boolean(!readOnly && onPatchAxis && isAxisRomEditable(yAxisDef, romSize)),
    [readOnly, onPatchAxis, yAxisDef, romSize]
  );
  const canEditDispX = viewTransposed ? yAxisEditable : xAxisEditable;
  const canEditDispY = viewTransposed ? xAxisEditable : yAxisEditable;

  return {
    toCanon,
    dispRows,
    dispCols,
    dispMatrix,
    dispEngineeringMatrix,
    dispBaseMatrix,
    dispRawMatrix,
    dispPreviewMatrix,
    dispHistogramGrid,
    dispXLabels,
    dispYLabels,
    dispXAxisName,
    dispYAxisName,
    dispSelection,
    dispAnchorCell,
    dispCorrelatedCell,
    dispEditingCell,
    xAxisEditable,
    yAxisEditable,
    canEditDispX,
    canEditDispY,
  };
}
