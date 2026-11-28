import React, {
  useState,
  useEffect,
  useRef,
  useCallback,
  useMemo,
  useImperativeHandle,
} from 'react';
import { type ColorPalette } from '../../lib/colorRamp';
import type { AxisDef, DType } from '../../types/kivi';
import {
  runChecksum,
  CHECKSUM_ALGORITHMS,
  type ChecksumAlgorithmId,
  type ChecksumPanelState,
} from './checksumPanel';
import {
  computeSmoothingPreview,
  isPreviewRenderable,
  type SmoothingPreviewState,
} from './smoothingPreview';
import {
  computeMapInterpolation,
  resolveAxisBreakpoints,
  type InterpolatableMap,
  type MapInterpolationState,
} from './mapInterpolation';
import {
  interpolate2D,
  interpolateHorizontal,
  interpolateVertical,
  flipSelectionHorizontal,
  flipSelectionVertical,
  mirrorSelectionLeftToRight,
  transposeSelectionSquare,
  adjustSelection,
  scaleSelection,
  smooth3x3,
} from '../../lib/interpolation';
import { isAxisRomEditable } from '../../lib/matrixRom';
import { getLinkedSlavesForMaster } from '../../lib/coupledMaps';
import {
  batchBuildZHistogram,
  createZHistogramState,
  extractTelemetryZValue,
  findNearestAxisIndex,
  recordZHistogramCell,
  type HistogramOverlayMode,
  type TelemetryZChannel,
  type ZHistogramState,
} from '../../lib/telemetryHistogram';
import { bridgeInterpolateMapRegion } from '../../lib/workbenchBridge';
import { useCorrelationStore } from '../../stores/useCorrelationStore';
import { useMapStore } from '../../stores/useMapStore';
import { useTelemetryStore } from '../../stores/useTelemetryStore';
import {
  resolveCorrelatedCell,
  type CellCoordinate,
} from '../../lib/crosshairModel';
import {
  applyPasteSpecial,
  applyTsvPaste,
  formatHeatmapCellValue,
  serializeSelectionToTsv,
} from './heatmap/heatmapClipboard';
import type { HeatmapTableHandle } from './heatmap/heatmapCommands';
import { HeatmapAnalysisBar } from './heatmap/HeatmapAnalysisBar';
import { HeatmapToolbar } from './heatmap/HeatmapToolbar';
import { HeatmapFooterBar } from './heatmap/HeatmapFooterBar';
import { HeatmapDialogs } from './heatmap/HeatmapDialogs';
import { AxisRescaleDialog } from './heatmap/AxisRescaleDialog';
import { HeatmapRow, rowSelectionProps } from './heatmap/HeatmapRow';
import { CurveProfileChart } from './heatmap/CurveProfileChart';
import {
  createHitTracerState,
  recordCellHit,
  type HitTracerState,
} from '../../lib/hitTracerModel';
import { useAnimatedPresence } from '../../hooks/useAnimatedPresence';

export interface SelectionRange {
  minR: number;
  maxR: number;
  minC: number;
  maxC: number;
}

export type CellDisplayMode = 'engineering' | 'raw_hex' | 'raw_dec' | 'delta' | 'percent_delta';
export type TablePalette = ColorPalette;

export interface HeatmapTableProps {
  title: string;
  tableId?: string;
  correlatedCell?: CellCoordinate | null;
  matrix: number[][];
  baseMatrix?: number[][];
  rawMatrix?: number[][];
  dtype?: DType;
  cellDisplayMode?: CellDisplayMode;
  palette?: TablePalette;
  xLabels?: (string | number)[];
  yLabels?: (string | number)[];
  xAxisName?: string;
  yAxisName?: string;
  unit?: string;
  decimals?: number;
  readOnly?: boolean;
  selectedRange?: SelectionRange | null;
  onSelectRange?: (range: SelectionRange | null) => void;
  onChangeMatrix: (newMatrix: number[][]) => void;
  onPatchCells?: (edits: Array<{ row: number; col: number; value: number }>, label?: string) => void;
  onPatchRawCells?: (edits: Array<{ row: number; col: number; value: number }>, label?: string) => void;
  onCellDisplayModeChange?: (mode: CellDisplayMode) => void;
  onPaletteChange?: (palette: TablePalette) => void;
  /** Active ROM bytes for the checksum panel. `null` disables the panel. */
  checksumRom?: Uint8Array | null;
  /** Enables the read-only smoothing preview controls. */
  enableSmoothingPreview?: boolean;
  /**
   * Engineering axis breakpoints from the map definition, used for the
   * read-only interpolation query. When an axis is `null` the backend falls
   * back to cell indices, and the panel labels its inputs accordingly.
   */
  interpolationAxes?: {
    x: number[] | null;
    y: number[] | null;
  } | null;
  xAxisDef?: AxisDef | null;
  yAxisDef?: AxisDef | null;
  onPatchAxis?: (
    axisKind: 'x' | 'y',
    newBreakpoints: number[],
    resampleZ: boolean,
    label?: string
  ) => Promise<boolean> | void;
  actionRef?: React.RefObject<HeatmapTableHandle | null>;
  onRevertToOriginal?: (selection?: SelectionRange | null) => void;
  onEditMapProperties?: () => void;
  fillHeight?: boolean;
}

function transposeGrid<T>(grid: T[][]): T[][] {
  const rows = grid.length;
  const cols = grid[0]?.length ?? 0;
  if (rows === 0 || cols === 0) return grid;
  return Array.from({ length: cols }, (_, c) =>
    Array.from({ length: rows }, (_, r) => grid[r][c])
  );
}

export const HeatmapTable: React.FC<HeatmapTableProps> = React.memo(({
  title,
  tableId,
  correlatedCell: propCorrelatedCell,
  matrix,
  baseMatrix,
  rawMatrix,
  dtype,
  cellDisplayMode: propCellDisplayMode,
  palette: propPalette,
  xLabels,
  yLabels,
  xAxisName = 'TPS / Load',
  yAxisName = 'RPM',
  unit = 'Raw',
  decimals = 1,
  readOnly = false,
  selectedRange: propSelectedRange,
  onSelectRange,
  onChangeMatrix,
  onPatchCells,
  onPatchRawCells,
  onCellDisplayModeChange,
  onPaletteChange,
  checksumRom = null,
  enableSmoothingPreview = false,
  interpolationAxes = null,
  xAxisDef = null,
  yAxisDef = null,
  onPatchAxis,
  actionRef,
  onRevertToOriginal,
  onEditMapProperties,
  fillHeight = false,
}) => {
  const numRows = matrix.length;
  const numCols = matrix[0]?.length ?? 0;

  const activeCorrelation = useCorrelationStore((s) => s.activeCorrelation);
  const targetTableId = useCorrelationStore((s) => s.targetTableId);
  const workspaceRomLoaded = useMapStore((s) => s.romLoaded);
  const coupledLinks = useMapStore((s) => s.coupledLinks);
  const workspaceMaps = useMapStore((s) => s.maps);
  const telemetryLatestFrame = useTelemetryStore((s) => s.latestFrame);
  const telemetryHistory = useTelemetryStore((s) => s.history);

  const coupledCount = useMemo(() => {
    if (!tableId) return 0;
    return getLinkedSlavesForMaster(coupledLinks, tableId, workspaceMaps).length;
  }, [coupledLinks, tableId, workspaceMaps]);

  const activeCorrelatedCell: CellCoordinate | null = useMemo(() => {
    if (propCorrelatedCell !== undefined) {
      if (
        propCorrelatedCell &&
        propCorrelatedCell.r >= 0 &&
        propCorrelatedCell.r < numRows &&
        propCorrelatedCell.c >= 0 &&
        propCorrelatedCell.c < numCols
      ) {
        return propCorrelatedCell;
      }
      return null;
    }
    return resolveCorrelatedCell({
      matrixDimensions: { numRows, numCols },
      activeCorrelation,
      targetTableId,
      currentTableId: tableId,
    });
  }, [propCorrelatedCell, numRows, numCols, activeCorrelation, targetTableId, tableId]);

  const [internalDisplayMode, setInternalDisplayMode] = useState<CellDisplayMode>('engineering');
  const displayMode = propCellDisplayMode ?? internalDisplayMode;
  const setDisplayMode = useCallback(
    (mode: CellDisplayMode) => {
      setInternalDisplayMode(mode);
      onCellDisplayModeChange?.(mode);
    },
    [onCellDisplayModeChange]
  );

  const [internalPalette, setInternalPalette] = useState<TablePalette>('classic');
  const palette = propPalette ?? internalPalette;
  const setPalette = useCallback(
    (pal: TablePalette) => {
      setInternalPalette(pal);
      onPaletteChange?.(pal);
    },
    [onPaletteChange]
  );

  const [anchorCell, setAnchorCell] = useState<{ r: number; c: number } | null>(null);
  const [cursorCell, setCursorCell] = useState<{ r: number; c: number } | null>(null);
  const [internalSelection, setInternalSelection] = useState<SelectionRange | null>(null);
  const selection = propSelectedRange !== undefined ? propSelectedRange : internalSelection;
  const setSelection = useCallback(
    (newSel: SelectionRange | null) => {
      setInternalSelection(newSel);
      onSelectRange?.(newSel);
    },
    [onSelectRange]
  );
  const [isDragging, setIsDragging] = useState<boolean>(false);

  const [checksumAlgorithm, setChecksumAlgorithm] = useState<ChecksumAlgorithmId>('crc32_ieee');
  const [checksumState, setChecksumState] = useState<ChecksumPanelState | null>(null);
  const [checksumPending, setChecksumPending] = useState<boolean>(false);
  const checksumRequestRef = useRef(0);

  const [previewAlpha, setPreviewAlpha] = useState<number>(0.5);
  const [previewEnabled, setPreviewEnabled] = useState<boolean>(false);
  const [previewState, setPreviewState] = useState<SmoothingPreviewState | null>(null);
  const [previewPending, setPreviewPending] = useState<boolean>(false);
  const previewRequestRef = useRef(0);

  useEffect(() => {
    setPreviewState(null);
    setPreviewEnabled(false);
    previewRequestRef.current += 1;
  }, [tableId]);

  useEffect(() => {
    checksumRequestRef.current += 1;
    setChecksumState(null);
    setChecksumPending(false);
  }, [checksumRom, workspaceRomLoaded, tableId]);

  const [interpX, setInterpX] = useState<string>('');
  const [interpY, setInterpY] = useState<string>('');
  const [interpState, setInterpState] = useState<MapInterpolationState | null>(null);
  const [interpPending, setInterpPending] = useState<boolean>(false);
  const interpRequestRef = useRef(0);

  useEffect(() => {
    setInterpState(null);
    setInterpX('');
    setInterpY('');
    interpRequestRef.current += 1;
  }, [tableId]);

  const [editingCell, setEditingCell] = useState<{ r: number; c: number; value: string } | null>(null);
  const [isPercentModalOpen, setIsPercentModalOpen] = useState<boolean>(false);
  const [percentInput, setPercentInput] = useState<string>('5');
  const [isPasteSpecialOpen, setIsPasteSpecialOpen] = useState<boolean>(false);
  const [pasteSpecialMode, setPasteSpecialMode] = useState<'add' | 'multiply'>('add');
  const [pasteSpecialValue, setPasteSpecialValue] = useState<string>('5');
  const [isSetConstantOpen, setIsSetConstantOpen] = useState<boolean>(false);
  const setConstantPresence = useAnimatedPresence(isSetConstantOpen, 110);
  const [constantInput, setConstantInput] = useState<string>('0');
  const [isAxisRescaleOpen, setIsAxisRescaleOpen] = useState<boolean>(false);
  const [editingHeader, setEditingHeader] = useState<{
    axis: 'x' | 'y';
    index: number;
    value: string;
  } | null>(null);
  const headerCommittedRef = useRef<boolean>(false);
  const regionOpSeqRef = useRef<number>(0);

  const [viewTransposed, setViewTransposed] = useState<boolean>(false);
  const [stepMode, setStepMode] = useState<'eng' | 'lsb'>('eng');
  const [engStep, setEngStep] = useState<number>(() => (decimals >= 2 ? 0.25 : 1));
  const [lsbStep, setLsbStep] = useState<number>(1);
  const stepInitRef = useRef<string>('');

  useEffect(() => {
    const key = `${tableId ?? ''}:${decimals}`;
    if (stepInitRef.current !== key) {
      stepInitRef.current = key;
      setEngStep(decimals >= 2 ? 0.25 : 1);
      setStepMode('eng');
      setViewTransposed(false);
      setEditingHeader(null);
      setIsAxisRescaleOpen(false);
      regionOpSeqRef.current += 1;
    }
  }, [tableId, decimals]);

  const [showSliceChart, setShowSliceChart] = useState<boolean>(false);
  const [hitTraceEnabled, setHitTraceEnabled] = useState<boolean>(true);
  const [hitTracer, setHitTracer] = useState<HitTracerState>(() => createHitTracerState());
  const [histogramMode, setHistogramMode] = useState<HistogramOverlayMode>('off');
  const [histogramChannel, setHistogramChannel] = useState<TelemetryZChannel>('afr');
  const [histogramState, setHistogramState] = useState<ZHistogramState>(() =>
    createZHistogramState(numRows, numCols)
  );
  const lastHistFrameRef = useRef<typeof telemetryLatestFrame>(null);
  const lastHistHistoryRef = useRef<number>(0);

  useEffect(() => {
    setHitTracer(createHitTracerState());
    setHistogramState(createZHistogramState(numRows, numCols));
    lastHistFrameRef.current = null;
    lastHistHistoryRef.current = 0;
  }, [tableId, numRows, numCols, histogramChannel]);

  useEffect(() => {
    if (!hitTraceEnabled || !activeCorrelatedCell) return;
    setHitTracer((prev) =>
      recordCellHit(prev, activeCorrelatedCell.r, activeCorrelatedCell.c)
    );
  }, [activeCorrelatedCell, hitTraceEnabled]);
  const [toastMessage, setToastMessage] = useState<string | null>(null);
  const toastTimeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const containerRef = useRef<HTMLDivElement>(null);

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

  useEffect(() => {
    const handleGlobalMouseUp = () => {
      if (isDragging) setIsDragging(false);
    };
    window.addEventListener('mouseup', handleGlobalMouseUp);
    return () => window.removeEventListener('mouseup', handleGlobalMouseUp);
  }, [isDragging]);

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
        onPatchRawCells([{ row: r, col: c, value: rawVal }], `Raw edit ${title} [${r},${c}]`);
      }
      setEditingCell(null);
      return;
    }

    const parsed = parseFloat(trimmed);
    if (!isNaN(parsed)) {
      const rounded = Number(parsed.toFixed(decimals));
      if (onPatchCells) {
        onPatchCells([{ row: r, col: c, value: rounded }], `Edit ${title} [${r},${c}]`);
      } else {
        const next = matrix.map((row) => [...row]);
        next[r][c] = rounded;
        onChangeMatrix(next);
      }
    }
    setEditingCell(null);
  }, [editingCell, readOnly, displayMode, dtype, onPatchRawCells, matrix, decimals, onChangeMatrix, onPatchCells, title]);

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
  const dispBaseMatrix = useMemo(
    () => (baseMatrix && viewTransposed ? transposeGrid(baseMatrix) : baseMatrix),
    [baseMatrix, viewTransposed]
  );
  const dispRawMatrix = useMemo(
    () => (rawMatrix && viewTransposed ? transposeGrid(rawMatrix) : rawMatrix),
    [rawMatrix, viewTransposed]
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
    () => Boolean(!readOnly && onPatchAxis && isAxisRomEditable(xAxisDef)),
    [readOnly, onPatchAxis, xAxisDef]
  );
  const yAxisEditable = useMemo(
    () => Boolean(!readOnly && onPatchAxis && isAxisRomEditable(yAxisDef)),
    [readOnly, onPatchAxis, yAxisDef]
  );
  const canEditDispX = viewTransposed ? yAxisEditable : xAxisEditable;
  const canEditDispY = viewTransposed ? xAxisEditable : yAxisEditable;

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
  }, [editingHeader, onPatchAxis, viewTransposed, xAxisDef, yAxisDef, xLabels, yLabels, title, showToast]);

  const handleCellMouseDown = useCallback((dr: number, dc: number, e: React.MouseEvent) => {
    if (editingCell) commitEdit();
    if (editingHeader) void commitAxisHeaderEdit();
    e.preventDefault();
    containerRef.current?.focus();
    const { r, c } = toCanon(dr, dc);
    if (e.shiftKey && anchorCell) {
      setCursorCell({ r, c });
      setSelection({
        minR: Math.min(anchorCell.r, r),
        maxR: Math.max(anchorCell.r, r),
        minC: Math.min(anchorCell.c, c),
        maxC: Math.max(anchorCell.c, c),
      });
    } else {
      setAnchorCell({ r, c });
      setCursorCell({ r, c });
      setSelection({ minR: r, maxR: r, minC: c, maxC: c });
      setIsDragging(true);
    }
  }, [editingCell, commitEdit, editingHeader, commitAxisHeaderEdit, toCanon, anchorCell, setSelection]);

  const handleCellMouseEnter = useCallback((dr: number, dc: number) => {
    if (!isDragging || !anchorCell) return;
    const { r, c } = toCanon(dr, dc);
    setCursorCell({ r, c });
    setSelection({
      minR: Math.min(anchorCell.r, r),
      maxR: Math.max(anchorCell.r, r),
      minC: Math.min(anchorCell.c, c),
      maxC: Math.max(anchorCell.c, c),
    });
  }, [isDragging, anchorCell, toCanon, setSelection]);

  const handleRowHeaderClick = useCallback((dr: number) => {
    if (viewTransposed) {
      setAnchorCell({ r: 0, c: dr });
      setCursorCell({ r: numRows - 1, c: dr });
      setSelection({ minR: 0, maxR: numRows - 1, minC: dr, maxC: dr });
    } else {
      setAnchorCell({ r: dr, c: 0 });
      setCursorCell({ r: dr, c: numCols - 1 });
      setSelection({ minR: dr, maxR: dr, minC: 0, maxC: numCols - 1 });
    }
    containerRef.current?.focus();
  }, [viewTransposed, numRows, numCols, setSelection]);

  const handleColHeaderClick = (dc: number) => {
    if (viewTransposed) {
      setAnchorCell({ r: dc, c: 0 });
      setCursorCell({ r: dc, c: numCols - 1 });
      setSelection({ minR: dc, maxR: dc, minC: 0, maxC: numCols - 1 });
    } else {
      setAnchorCell({ r: 0, c: dc });
      setCursorCell({ r: numRows - 1, c: dc });
      setSelection({ minR: 0, maxR: numRows - 1, minC: dc, maxC: dc });
    }
    containerRef.current?.focus();
  };

  const handleSelectAll = useCallback(() => {
    if (numRows === 0 || numCols === 0) return;
    setAnchorCell({ r: 0, c: 0 });
    setCursorCell({ r: numRows - 1, c: numCols - 1 });
    setSelection({ minR: 0, maxR: numRows - 1, minC: 0, maxC: numCols - 1 });
    containerRef.current?.focus();
  }, [numRows, numCols, setSelection]);

  const emitMatrixDiff = useCallback(
    (next: number[][], label: string) => {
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
        if (edits.length > 0) {
          onPatchCells(edits, label);
        }
        return;
      }
      onChangeMatrix(next);
    },
    [onPatchCells, onChangeMatrix, numRows, numCols, matrix]
  );

  const canUseLsbStep = Boolean(onPatchRawCells && rawMatrix && dtype !== 'f32');
  const activeStepSize = stepMode === 'lsb' && canUseLsbStep ? lsbStep : engStep;
  const handleStepAdjust = useCallback(
    (direction: 1 | -1, multiplier = 1) => {
      if (readOnly || numRows === 0 || numCols === 0) return;
      const sel = activeSelection;
      if (stepMode === 'lsb' && canUseLsbStep && onPatchRawCells && rawMatrix) {
        const rawDelta = direction * Math.max(1, Math.round(lsbStep)) * multiplier;
        const edits: Array<{ row: number; col: number; value: number }> = [];
        for (let r = sel.minR; r <= sel.maxR; r++) {
          for (let c = sel.minC; c <= sel.maxC; c++) {
            const curRaw = rawMatrix[r]?.[c];
            if (curRaw !== undefined && Number.isFinite(curRaw)) {
              edits.push({ row: r, col: c, value: curRaw + rawDelta });
            }
          }
        }
        if (edits.length > 0) {
          onPatchRawCells(edits, `LSB Step ${title} (${rawDelta >= 0 ? '+' : ''}${rawDelta})`);
        }
        return;
      }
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
      rawMatrix,
      lsbStep,
      engStep,
      matrix,
      decimals,
      emitMatrixDiff,
      title,
    ]
  );

  const handleOuterInterpolate = useCallback(
    async (mode: 'Linear' | 'CubicCatmullRom') => {
      if (readOnly || numRows === 0 || numCols === 0) return;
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
        emitMatrixDiff(rounded, `${modeLabel} Interp ${title}`);
        showToast(`${modeLabel} interpolated (${res.applied_axes})`);
      } catch {
        if (seq !== regionOpSeqRef.current) return;
        showToast('Select interior cells or leave >= 2 border cells for outer interpolation');
      }
    },
    [readOnly, numRows, numCols, tableId, activeSelection, matrix, decimals, emitMatrixDiff, title, showToast]
  );

  const emitTransformedDispMatrix = useCallback(
    (transformedDisp: number[][], opLabel: string) => {
      const canonNext = viewTransposed ? transposeGrid(transformedDisp) : transformedDisp;
      emitMatrixDiff(canonNext, `${opLabel} ${title}`);
      showToast(`${opLabel} applied`);
    },
    [viewTransposed, emitMatrixDiff, title, showToast]
  );

  const handleFlipH = useCallback(() => {
    if (readOnly || dispRows === 0 || dispCols === 0) return;
    const sel = dispSelection ?? toCanon(activeSelection.minR, activeSelection.minC);
    const range = 'minR' in sel ? sel : { minR: sel.r, maxR: sel.r, minC: sel.c, maxC: sel.c };
    const nextDisp = flipSelectionHorizontal(
      dispMatrix,
      range.minR,
      range.maxR,
      range.minC,
      range.maxC
    );
    emitTransformedDispMatrix(nextDisp, 'Flip Horizontal');
  }, [readOnly, dispRows, dispCols, dispSelection, toCanon, activeSelection, dispMatrix, emitTransformedDispMatrix]);

  const handleFlipV = useCallback(() => {
    if (readOnly || dispRows === 0 || dispCols === 0) return;
    const sel = dispSelection ?? toCanon(activeSelection.minR, activeSelection.minC);
    const range = 'minR' in sel ? sel : { minR: sel.r, maxR: sel.r, minC: sel.c, maxC: sel.c };
    const nextDisp = flipSelectionVertical(
      dispMatrix,
      range.minR,
      range.maxR,
      range.minC,
      range.maxC
    );
    emitTransformedDispMatrix(nextDisp, 'Flip Vertical');
  }, [readOnly, dispRows, dispCols, dispSelection, toCanon, activeSelection, dispMatrix, emitTransformedDispMatrix]);

  const handleMirrorLR = useCallback(() => {
    if (readOnly || dispRows === 0 || dispCols === 0) return;
    const sel = dispSelection ?? toCanon(activeSelection.minR, activeSelection.minC);
    const range = 'minR' in sel ? sel : { minR: sel.r, maxR: sel.r, minC: sel.c, maxC: sel.c };
    const nextDisp = mirrorSelectionLeftToRight(
      dispMatrix,
      range.minR,
      range.maxR,
      range.minC,
      range.maxC
    );
    emitTransformedDispMatrix(nextDisp, 'Mirror L->R');
  }, [readOnly, dispRows, dispCols, dispSelection, toCanon, activeSelection, dispMatrix, emitTransformedDispMatrix]);

  const canTransposeSelection = useMemo(() => {
    const sel = activeSelection;
    const sr = sel.maxR - sel.minR;
    const sc = sel.maxC - sel.minC;
    return sr > 0 && sr === sc;
  }, [activeSelection]);

  const handleTransposeSelection = useCallback(() => {
    if (readOnly || numRows === 0 || numCols === 0) return;
    const sel = activeSelection;
    const res = transposeSelectionSquare(matrix, sel.minR, sel.maxR, sel.minC, sel.maxC);
    if (!res.transposed) {
      showToast('Select a square multi-cell region to transpose');
      return;
    }
    emitMatrixDiff(res.matrix, `Transpose Selection ${title}`);
    showToast('Transposed square selection');
  }, [readOnly, numRows, numCols, activeSelection, matrix, emitMatrixDiff, title, showToast]);

  const handleInterpolate2D = useCallback(() => {
    if (readOnly || numRows === 0 || numCols === 0) return;
    const sel = activeSelection;
    emitMatrixDiff(
      interpolate2D(matrix, sel.minR, sel.maxR, sel.minC, sel.maxC),
      `Interpolate 2D ${title}`
    );
    showToast(`Bilinear interpolated ${sel.maxR - sel.minR + 1}x${sel.maxC - sel.minC + 1} cells`);
  }, [readOnly, numRows, numCols, activeSelection, matrix, emitMatrixDiff, title, showToast]);

  const handleInterpolateHorizontal = useCallback(() => {
    if (readOnly || numRows === 0 || numCols === 0) return;
    const sel = activeSelection;
    emitMatrixDiff(
      interpolateHorizontal(matrix, sel.minR, sel.maxR, sel.minC, sel.maxC),
      `Interpolate Horizontal ${title}`
    );
    showToast('Horizontal interpolated rows');
  }, [readOnly, numRows, numCols, activeSelection, matrix, emitMatrixDiff, title, showToast]);

  const handleInterpolateVertical = useCallback(() => {
    if (readOnly || numRows === 0 || numCols === 0) return;
    const sel = activeSelection;
    emitMatrixDiff(
      interpolateVertical(matrix, sel.minR, sel.maxR, sel.minC, sel.maxC),
      `Interpolate Vertical ${title}`
    );
    showToast('Vertical interpolated columns');
  }, [readOnly, numRows, numCols, activeSelection, matrix, emitMatrixDiff, title, showToast]);

  const handleSmooth3x3 = useCallback(() => {
    if (readOnly || numRows === 0 || numCols === 0) return;
    const sel = activeSelection;
    emitMatrixDiff(
      smooth3x3(matrix, sel.minR, sel.maxR, sel.minC, sel.maxC, decimals),
      `Smooth 3x3 ${title}`
    );
    showToast(`Smoothed 3x3 on selection (${sel.maxR - sel.minR + 1}x${sel.maxC - sel.minC + 1} cells)`);
  }, [readOnly, numRows, numCols, activeSelection, matrix, decimals, emitMatrixDiff, title, showToast]);

  const handleApplyPercentage = useCallback(
    (pct: number) => {
      if (readOnly || numRows === 0 || numCols === 0 || isNaN(pct)) return;
      const sel = activeSelection;
      emitMatrixDiff(
        scaleSelection(matrix, sel.minR, sel.maxR, sel.minC, sel.maxC, pct, decimals),
        `Scale ${title} (${pct > 0 ? '+' : ''}${pct}%)`
      );
      setIsPercentModalOpen(false);
      showToast(`Adjusted selection by ${pct > 0 ? '+' : ''}${pct}%`);
    },
    [readOnly, numRows, numCols, activeSelection, matrix, decimals, emitMatrixDiff, title, showToast]
  );

  const handleCopyTSV = useCallback(async () => {
    if (numRows === 0 || numCols === 0) return;
    const text = serializeSelectionToTsv(matrix, activeSelection, decimals);
    try {
      await navigator.clipboard.writeText(text);
      showToast(
        `Copied ${activeSelection.maxR - activeSelection.minR + 1}x${activeSelection.maxC - activeSelection.minC + 1} cells (TSV)`
      );
    } catch {
      showToast('Clipboard copy failed');
    }
  }, [numRows, numCols, activeSelection, matrix, decimals, showToast]);

  const handlePasteTSV = useCallback(
    async (clipboardText?: string) => {
      if (readOnly || numRows === 0 || numCols === 0) return;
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
      emitMatrixDiff(res.next, `Paste ${res.pastedCount} cell(s) to ${title}`);
      setSelection(res.range);
      showToast(`Pasted ${res.pastedCount} cells from clipboard`);
    },
    [readOnly, numRows, numCols, activeSelection, matrix, decimals, emitMatrixDiff, title, setSelection, showToast]
  );

  const handlePasteSpecial = useCallback(
    async (mode: 'add' | 'multiply', explicitText?: string) => {
      if (readOnly || numRows === 0 || numCols === 0) return;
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
      emitMatrixDiff(res.next, `Paste Special (${mode}) ${title}`);
      setIsPasteSpecialOpen(false);
      showToast(
        `Paste Special (${mode === 'add' ? 'Added' : 'Multiplied'}) ${res.modifiedCount} cells`
      );
    },
    [readOnly, numRows, numCols, activeSelection, matrix, decimals, emitMatrixDiff, title, showToast]
  );

  const handleApplySetConstant = useCallback(
    (constantVal: number) => {
      if (readOnly || numRows === 0 || numCols === 0 || !Number.isFinite(constantVal)) return;
      const rounded = Number(constantVal.toFixed(decimals));
      const sel = activeSelection;
      const next = matrix.map((row, r) =>
        row.map((val, c) =>
          r >= sel.minR && r <= sel.maxR && c >= sel.minC && c <= sel.maxC ? rounded : val
        )
      );
      const count = (sel.maxR - sel.minR + 1) * (sel.maxC - sel.minC + 1);
      emitMatrixDiff(next, `Set Constant (${rounded}) on ${title}`);
      setIsSetConstantOpen(false);
      showToast(`Assigned ${rounded} to ${count} cells`);
    },
    [readOnly, numRows, numCols, decimals, activeSelection, matrix, emitMatrixDiff, title, showToast]
  );

  const handleRevertSelection = useCallback(() => {
    if (readOnly || numRows === 0 || numCols === 0) return;
    if (onRevertToOriginal) {
      onRevertToOriginal(selection ?? activeSelection);
      return;
    }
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
    if (onPatchCells) {
      onPatchCells(edits, `Revert ${edits.length} cell(s) on ${title}`);
    } else {
      onChangeMatrix(next);
    }
    showToast(`Reverted ${edits.length} cell(s) to stock`);
  }, [readOnly, numRows, numCols, onRevertToOriginal, selection, activeSelection, baseMatrix, matrix, onPatchCells, onChangeMatrix, title, showToast]);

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
      openMathDialog: () => setIsPercentModalOpen(true),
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

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (isPercentModalOpen || isPasteSpecialOpen || isSetConstantOpen) {
      if (e.key === 'Escape') {
        e.preventDefault();
        setIsPercentModalOpen(false);
        setIsPasteSpecialOpen(false);
        setIsSetConstantOpen(false);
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
      } else if (e.key === 'Escape') {
        e.preventDefault();
        setEditingCell(null);
      }
      return;
    }

    const noModifier = !e.ctrlKey && !e.metaKey && !e.altKey;

    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'c') {
      e.preventDefault();
      handleCopyTSV();
      return;
    }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'v') {
      e.preventDefault();
      if (e.shiftKey) setIsPasteSpecialOpen(true);
      else handlePasteTSV();
      return;
    }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'a') {
      e.preventDefault();
      handleSelectAll();
      return;
    }
    if (e.key === '+' || (e.key === '=' && e.shiftKey)) {
      e.preventDefault();
      handleStepAdjust(1, 1);
      return;
    }
    if (e.key === 'PageUp') {
      e.preventDefault();
      handleStepAdjust(1, 10);
      return;
    }
    if (e.key === '=' && noModifier && !e.shiftKey) {
      e.preventDefault();
      const target = cursorCell || anchorCell || { r: activeSelection.minR, c: activeSelection.minC };
      const currentVal = matrix[target.r]?.[target.c] ?? 0;
      setConstantInput(currentVal.toFixed(decimals));
      setIsSetConstantOpen(true);
      return;
    }
    if (e.key === '*') {
      e.preventDefault();
      setPasteSpecialMode('multiply');
      setIsPasteSpecialOpen(true);
      return;
    }
    if (e.key === '-' || e.key === '_') {
      e.preventDefault();
      handleStepAdjust(-1, 1);
      return;
    }
    if (e.key === 'PageDown') {
      e.preventDefault();
      handleStepAdjust(-1, 10);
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
      setIsPercentModalOpen(true);
      return;
    }
    if (e.key === 'Enter') {
      e.preventDefault();
      const target = cursorCell || anchorCell || { r: activeSelection.minR, c: activeSelection.minC };
      const currentVal = matrix[target.r]?.[target.c] ?? 0;
      setEditingCell({
        r: target.r,
        c: target.c,
        value: formatInitialEditValue(target.r, target.c, currentVal),
      });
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

  const handleContainerPaste = (e: React.ClipboardEvent) => {
    if (editingCell) return;
    const text = e.clipboardData.getData('text');
    if (text) {
      e.preventDefault();
      handlePasteTSV(text);
    }
  };

  const handleComputeChecksum = useCallback(async () => {
    if ((!checksumRom || checksumRom.length === 0) && !workspaceRomLoaded) {
      setChecksumState({ kind: 'no-rom' });
      return;
    }
    const requestId = ++checksumRequestRef.current;
    setChecksumPending(true);
    setChecksumState(null);
    const result = await runChecksum(checksumAlgorithm, checksumRom, workspaceRomLoaded);
    if (requestId !== checksumRequestRef.current) return;
    setChecksumState(result);
    setChecksumPending(false);
  }, [checksumAlgorithm, checksumRom, workspaceRomLoaded]);

  const runPreview = useCallback(
    async (alpha: number) => {
      const requestId = ++previewRequestRef.current;
      setPreviewPending(true);
      const result = await computeSmoothingPreview(tableId ?? '', matrix, alpha);
      if (requestId !== previewRequestRef.current) return;
      setPreviewState(result);
      setPreviewPending(false);
    },
    [matrix, tableId]
  );

  const handleTogglePreview = useCallback(() => {
    if (previewEnabled) {
      setPreviewEnabled(false);
      setPreviewState(null);
      previewRequestRef.current += 1;
      return;
    }
    setPreviewEnabled(true);
    void runPreview(previewAlpha);
  }, [previewAlpha, previewEnabled, runPreview]);

  const handleAlphaChange = useCallback(
    (next: number) => {
      setPreviewAlpha(next);
      if (previewEnabled) void runPreview(next);
    },
    [previewEnabled, runPreview]
  );

  const previewMatrix: number[][] | null =
    previewEnabled && previewState?.kind === 'ok' && isPreviewRenderable(previewState.report.smoothed)
      ? previewState.report.smoothed
      : null;

  const interpXAxis = useMemo(
    () => resolveAxisBreakpoints(interpolationAxes?.x ?? null, numCols),
    [interpolationAxes?.x, numCols]
  );
  const interpYAxis = useMemo(
    () => resolveAxisBreakpoints(interpolationAxes?.y ?? null, numRows),
    [interpolationAxes?.y, numRows]
  );
  const interpMapShape: InterpolatableMap = useMemo(
    () => ({
      rows: numRows,
      cols: numCols,
      xAxisValues: interpolationAxes?.x ?? null,
      yAxisValues: interpolationAxes?.y ?? null,
    }),
    [numRows, numCols, interpolationAxes?.x, interpolationAxes?.y]
  );

  const handleRunInterpolation = useCallback(async () => {
    const x = Number(interpX);
    const y = Number(interpY);
    const requestId = ++interpRequestRef.current;
    setInterpPending(true);
    const result = await computeMapInterpolation(tableId ?? '', interpMapShape, matrix, x, y);
    if (requestId !== interpRequestRef.current) return;
    setInterpState(result);
    setInterpPending(false);
  }, [interpX, interpY, interpMapShape, matrix, tableId]);

  const tableScrollRef = useRef<HTMLDivElement>(null);
  const [tableScrollTop, setTableScrollTop] = useState(0);
  const [tableViewportH, setTableViewportH] = useState(500);

  useEffect(() => {
    const el = tableScrollRef.current;
    if (!el) return;
    const syncH = () => {
      if (el.clientHeight > 0) setTableViewportH(el.clientHeight);
    };
    syncH();
    const ro = new ResizeObserver(syncH);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const dispPreviewMatrix: number[][] | null = useMemo(
    () => (previewMatrix && viewTransposed ? transposeGrid(previewMatrix) : previewMatrix),
    [previewMatrix, viewTransposed]
  );

  const dispHistogramGrid = useMemo(
    () => (viewTransposed ? transposeGrid(histogramState.grid) : histogramState.grid),
    [histogramState.grid, viewTransposed]
  );

  useEffect(() => {
    if (histogramMode === 'off') return;
    if (telemetryHistory.length === 0) return;
    if (lastHistHistoryRef.current === telemetryHistory.length) return;
    lastHistHistoryRef.current = telemetryHistory.length;
    setHistogramState(
      batchBuildZHistogram(
        interpYAxis.values,
        interpXAxis.values,
        telemetryHistory,
        (f) => f.rpm,
        (f) => f.map_kpa,
        histogramChannel
      )
    );
  }, [histogramMode, telemetryHistory, interpYAxis, interpXAxis, histogramChannel]);

  useEffect(() => {
    if (histogramMode === 'off' || !telemetryLatestFrame) return;
    if (lastHistFrameRef.current === telemetryLatestFrame) return;
    lastHistFrameRef.current = telemetryLatestFrame;
    const zVal = extractTelemetryZValue(telemetryLatestFrame, histogramChannel);
    if (zVal === null) return;
    const coord =
      activeCorrelatedCell ??
      (numRows > 0 && numCols > 0
        ? {
            r: findNearestAxisIndex(interpYAxis.values, telemetryLatestFrame.rpm),
            c: findNearestAxisIndex(interpXAxis.values, telemetryLatestFrame.map_kpa),
          }
        : null);
    if (!coord) return;
    setHistogramState((prev) => recordZHistogramCell(prev, coord.r, coord.c, zVal));
  }, [
    histogramMode,
    telemetryLatestFrame,
    activeCorrelatedCell,
    histogramChannel,
    interpYAxis,
    interpXAxis,
    numRows,
    numCols,
  ]);

  const virtualizeRows = dispRows > 48;
  const virtualStartRow = virtualizeRows ? Math.max(0, Math.floor(tableScrollTop / 28) - 8) : 0;
  const virtualEndRow = virtualizeRows
    ? Math.min(dispRows - 1, virtualStartRow + Math.ceil(tableViewportH / 28) + 16)
    : dispRows - 1;

  const hasChecksumRom = workspaceRomLoaded || (!!checksumRom && checksumRom.length > 0);
  const selectedChecksumOption = CHECKSUM_ALGORITHMS.find((a) => a.id === checksumAlgorithm);
  const canComputeChecksum = hasChecksumRom && !!selectedChecksumOption?.supported && !checksumPending;

  const is1D = numRows === 1 || numCols === 1;
  const activeSliceRowIdx = Math.max(
    0,
    Math.min(numRows - 1, cursorCell?.r ?? anchorCell?.r ?? activeSelection.minR)
  );
  const curveValues = useMemo(() => {
    if (numRows === 0 || numCols === 0) return [];
    if (numCols === 1 && numRows > 1) return matrix.map((r) => r[0] ?? 0);
    return matrix[activeSliceRowIdx] ?? [];
  }, [matrix, numRows, numCols, activeSliceRowIdx]);
  const baseCurveValues = useMemo(() => {
    if (!baseMatrix || baseMatrix.length === 0) return null;
    if (numCols === 1 && numRows > 1) return baseMatrix.map((r) => r[0] ?? 0);
    return baseMatrix[activeSliceRowIdx] ?? null;
  }, [baseMatrix, numRows, numCols, activeSliceRowIdx]);
  const curveLabels = useMemo(() => {
    if (numCols === 1 && numRows > 1) return yLabels ?? matrix.map((_, idx) => idx);
    return xLabels ?? (matrix[0] ? matrix[0].map((_, idx) => idx) : []);
  }, [numCols, numRows, xLabels, yLabels, matrix]);

  return (
    <div
      ref={containerRef}
      tabIndex={0}
      onKeyDown={handleKeyDown}
      onPaste={handleContainerPaste}
      className={`relative flex w-full min-w-0 flex-col overflow-hidden rounded-md border border-kiviBorder/60 bg-kiviSurface focus-visible:outline-2 focus-visible:outline-kiviAccent ${
        fillHeight ? 'h-full min-h-0 flex-1' : ''
      }`}
    >
      <HeatmapAnalysisBar
        showChecksum={checksumRom !== undefined}
        hasChecksumRom={hasChecksumRom}
        checksumAlgorithm={checksumAlgorithm}
        onChangeChecksumAlgorithm={(algo) => {
          setChecksumAlgorithm(algo);
          setChecksumState(null);
        }}
        checksumState={checksumState}
        checksumPending={checksumPending}
        canComputeChecksum={canComputeChecksum}
        onComputeChecksum={() => void handleComputeChecksum()}
        enableSmoothingPreview={enableSmoothingPreview}
        previewEnabled={previewEnabled}
        previewPending={previewPending}
        previewAlpha={previewAlpha}
        previewState={previewState}
        onTogglePreview={handleTogglePreview}
        onAlphaChange={handleAlphaChange}
        showInterpolation={interpolationAxes !== undefined}
        interpXAxis={interpXAxis}
        interpYAxis={interpYAxis}
        interpX={interpX}
        interpY={interpY}
        onChangeInterpX={setInterpX}
        onChangeInterpY={setInterpY}
        interpPending={interpPending}
        interpState={interpState}
        onRunInterpolation={() => void handleRunInterpolation()}
      />

      <HeatmapToolbar
        title={title}
        unit={unit}
        numRows={dispRows}
        numCols={dispCols}
        coupledCount={coupledCount}
        histogramMode={histogramMode}
        histogramChannel={histogramChannel}
        histogramTotalSamples={histogramState.totalSamples}
        onChangeHistogramMode={setHistogramMode}
        onChangeHistogramChannel={setHistogramChannel}
        onClearHistogram={() => {
          setHistogramState(createZHistogramState(numRows, numCols));
          lastHistHistoryRef.current = telemetryHistory.length;
        }}
        stepSize={activeStepSize}
        stepMode={stepMode}
        canUseLsbStep={canUseLsbStep}
        onToggleStepMode={() => setStepMode((m) => (m === 'eng' ? 'lsb' : 'eng'))}
        onChangeStepSize={(nextStep) => {
          if (!Number.isFinite(nextStep) || nextStep <= 0) return;
          if (stepMode === 'lsb' && canUseLsbStep) setLsbStep(Math.max(1, Math.round(nextStep)));
          else setEngStep(nextStep);
        }}
        displayMode={displayMode}
        palette={palette}
        hasBaseMatrix={Boolean(baseMatrix && baseMatrix.length > 0)}
        is1D={is1D}
        canEditAxes={xAxisEditable || yAxisEditable}
        onOpenAxisRescale={() => setIsAxisRescaleOpen(true)}
        viewTransposed={viewTransposed}
        onToggleViewTranspose={() => {
          setEditingCell(null);
          setEditingHeader(null);
          setViewTransposed((v) => !v);
        }}
        canTransposeSelection={canTransposeSelection}
        showSliceChart={showSliceChart}
        onToggleSliceChart={() => setShowSliceChart((v) => !v)}
        hitTraceEnabled={hitTraceEnabled}
        hitTotalCount={hitTracer.totalHits}
        onToggleHitTrace={() => setHitTraceEnabled((v) => !v)}
        onResetHitTrace={() => setHitTracer(createHitTracerState())}
        onStepAdjust={handleStepAdjust}
        onInterpolate2D={handleInterpolate2D}
        onInterpolateHorizontal={handleInterpolateHorizontal}
        onInterpolateVertical={handleInterpolateVertical}
        onInterpolateOuter={(mode) => void handleOuterInterpolate(mode)}
        onSmooth3x3={handleSmooth3x3}
        onFlipH={handleFlipH}
        onFlipV={handleFlipV}
        onMirrorLR={handleMirrorLR}
        onTransposeSelection={handleTransposeSelection}
        onOpenPercentModal={() => setIsPercentModalOpen(true)}
        onRevertToOriginal={handleRevertSelection}
        onEditMapProperties={onEditMapProperties}
        onCopyTSV={handleCopyTSV}
        onPasteTSV={() => handlePasteTSV()}
        onOpenPasteSpecial={() => setIsPasteSpecialOpen(true)}
        onChangeDisplayMode={setDisplayMode}
        onChangePalette={setPalette}
      />

      {(is1D || showSliceChart) && curveValues.length > 1 && (
        <div className="border-b border-kiviBorder p-2">
          <CurveProfileChart
            title={numCols === 1 && numRows > 1 ? `${title} (Column)` : is1D ? title : `${title} [Row ${yLabels?.[activeSliceRowIdx] ?? activeSliceRowIdx}]`}
            values={curveValues}
            baseValues={baseCurveValues}
            xLabels={curveLabels}
            xAxisName={numCols === 1 && numRows > 1 ? yAxisName : xAxisName}
            unit={unit}
            decimals={decimals}
            readOnly={readOnly}
            onPatchPoint={(idx, nextVal) => {
              const targetR = numCols === 1 && numRows > 1 ? idx : activeSliceRowIdx;
              const targetC = numCols === 1 && numRows > 1 ? 0 : idx;
              if (onPatchCells) {
                onPatchCells(
                  [{ row: targetR, col: targetC, value: nextVal }],
                  `Curve point [${targetR},${targetC}]`
                );
              } else {
                const next = matrix.map((r) => [...r]);
                if (next[targetR]?.[targetC] !== undefined) {
                  next[targetR][targetC] = nextVal;
                  onChangeMatrix(next);
                }
              }
            }}
          />
        </div>
      )}

      <div
        ref={tableScrollRef}
        onScroll={(e) => {
          if (virtualizeRows) setTableScrollTop(e.currentTarget.scrollTop);
        }}
        className={`relative min-w-0 overflow-auto select-none p-1 ${
          fillHeight ? 'min-h-0 flex-1' : 'max-h-[540px]'
        }`}
      >
        <table className="w-max min-w-full border-collapse text-center font-mono text-xs">
          <thead>
            <tr>
              <th
                onClick={handleSelectAll}
                title="Click to select entire matrix [Ctrl+A]"
                className="sticky top-0 left-0 z-30 min-w-[68px] whitespace-nowrap border border-kiviBorder bg-kiviSurface px-2.5 py-1.5 text-[11px] text-kiviSecondary cursor-pointer hover:bg-kiviElevated hover:text-kiviInk transition-colors"
              >
                <div className="flex flex-col items-center leading-tight">
                  <span className="text-[10px] text-kiviSecondary">{dispYAxisName}</span>
                  <span className="text-[9px] text-kiviMuted">\ {dispXAxisName}</span>
                </div>
              </th>
              {Array.from({ length: dispCols }).map((_, colIdx) => {
                const label = dispXLabels?.[colIdx] ?? `${colIdx}`;
                const isColInSelection =
                  dispSelection && colIdx >= dispSelection.minC && colIdx <= dispSelection.maxC;
                const isEditingHdr = editingHeader?.axis === 'x' && editingHeader.index === colIdx;
                return (
                  <th
                    key={colIdx}
                    onClick={() => {
                      if (!isEditingHdr) handleColHeaderClick(colIdx);
                    }}
                    onDoubleClick={() => {
                      if (canEditDispX) {
                        headerCommittedRef.current = false;
                        setEditingHeader({ axis: 'x', index: colIdx, value: String(label) });
                      }
                    }}
                    title={
                      canEditDispX
                        ? `Column ${colIdx} (${dispXAxisName}): Click select column, Double-Click edit ROM axis`
                        : `Column ${colIdx} (${dispXAxisName}): Click to select column`
                    }
                    className={`sticky top-0 z-20 min-w-[56px] whitespace-nowrap border border-kiviBorder px-2 py-1 cursor-pointer tabular-nums transition-colors ${
                      isColInSelection
                        ? 'bg-kiviAccent/20 text-kiviAccent font-semibold'
                        : 'bg-kiviSurface text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk'
                    }`}
                  >
                    <span className={isEditingHdr ? 'invisible' : ''}>{label}</span>
                    {isEditingHdr && (
                      <input
                        type="text"
                        size={1}
                        autoFocus
                        aria-label={`Edit X axis breakpoint ${colIdx}`}
                        value={editingHeader.value}
                        onChange={(e) =>
                          setEditingHeader((prev) => (prev ? { ...prev, value: e.target.value } : null))
                        }
                        onFocus={(e) => e.currentTarget.select()}
                        onMouseDown={(e) => e.stopPropagation()}
                        onDoubleClick={(e) => e.stopPropagation()}
                        onBlur={() => void commitAxisHeaderEdit()}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter') {
                            e.preventDefault();
                            e.stopPropagation();
                            void commitAxisHeaderEdit();
                          } else if (e.key === 'Escape') {
                            e.preventDefault();
                            e.stopPropagation();
                            headerCommittedRef.current = true;
                            setEditingHeader(null);
                          }
                        }}
                        className="absolute inset-0 z-30 h-full w-full min-w-0 bg-kiviBg px-1 text-center font-mono text-xs font-bold text-kiviAccent outline-none ring-2 ring-inset ring-kiviAccent"
                      />
                    )}
                  </th>
                );
              })}
            </tr>
          </thead>

          <tbody>
            {virtualizeRows && virtualStartRow > 0 && (
              <tr aria-hidden="true">
                <td colSpan={dispCols + 1} style={{ height: `${virtualStartRow * 28}px`, padding: 0, border: 0 }} />
              </tr>
            )}
            {dispMatrix.slice(virtualStartRow, virtualEndRow + 1).map((row, sliceIdx) => {
              const rIdx = virtualStartRow + sliceIdx;
              const yLabel = dispYLabels?.[rIdx] ?? `${rIdx}`;
              const selProps = rowSelectionProps(dispSelection, rIdx);
              const isEditingYHdr = editingHeader?.axis === 'y' && editingHeader.index === rIdx;
              return (
                <HeatmapRow
                  key={rIdx}
                  row={row}
                  baseRow={dispBaseMatrix?.[rIdx]}
                  rawRow={dispRawMatrix?.[rIdx]}
                  previewRow={dispPreviewMatrix?.[rIdx]}
                  histogramRow={dispHistogramGrid[rIdx]}
                  histogramMode={histogramMode}
                  dtype={dtype}
                  rIdx={rIdx}
                  yLabel={yLabel}
                  yAxisName={dispYAxisName}
                  isRowInSelection={selProps.isRowInSelection}
                  selectionMinC={selProps.selectionMinC}
                  selectionMaxC={selProps.selectionMaxC}
                  anchorCol={dispAnchorCell?.r === rIdx ? dispAnchorCell.c : null}
                  editingCol={dispEditingCell?.r === rIdx ? dispEditingCell.c : null}
                  editingValue={dispEditingCell?.r === rIdx ? dispEditingCell.value : ''}
                  correlatedCol={dispCorrelatedCell?.r === rIdx ? dispCorrelatedCell.c : null}
                  hitTraceEnabled={hitTraceEnabled}
                  hitTracer={hitTracer}
                  minVal={minVal}
                  maxVal={maxVal}
                  palette={palette}
                  displayMode={displayMode}
                  decimals={decimals}
                  readOnly={readOnly}
                  onRowHeaderClick={handleRowHeaderClick}
                  onCellMouseDown={handleCellMouseDown}
                  onCellMouseEnter={handleCellMouseEnter}
                  onStartEdit={(dr, dc, v) => {
                    const canon = toCanon(dr, dc);
                    setEditingCell({
                      r: canon.r,
                      c: canon.c,
                      value: formatInitialEditValue(canon.r, canon.c, v),
                    });
                  }}
                  onChangeEditingValue={(value) =>
                    setEditingCell((prev) => (prev ? { ...prev, value } : null))
                  }
                  onCommitEdit={commitEdit}
                  canEditYHeader={canEditDispY}
                  editingYHeader={isEditingYHdr}
                  editingYHeaderValue={isEditingYHdr ? editingHeader.value : ''}
                  onStartEditYHeader={(rowIdx, curLbl) => {
                    headerCommittedRef.current = false;
                    setEditingHeader({ axis: 'y', index: rowIdx, value: String(curLbl) });
                  }}
                  onChangeYHeaderValue={(value) =>
                    setEditingHeader((prev) => (prev ? { ...prev, value } : null))
                  }
                  onCommitYHeader={() => void commitAxisHeaderEdit()}
                  onCancelYHeader={() => {
                    headerCommittedRef.current = true;
                    setEditingHeader(null);
                  }}
                />
              );
            })}
            {virtualizeRows && virtualEndRow < dispRows - 1 && (
              <tr aria-hidden="true">
                <td
                  colSpan={dispCols + 1}
                  style={{ height: `${(dispRows - 1 - virtualEndRow) * 28}px`, padding: 0, border: 0 }}
                />
              </tr>
            )}
          </tbody>
        </table>
      </div>

      <HeatmapFooterBar
        selectionStats={selectionStats}
        decimals={decimals}
        toastMessage={toastMessage}
      />

      <HeatmapDialogs
        isPercentModalOpen={isPercentModalOpen}
        percentInput={percentInput}
        selectedCellCount={selectionStats?.count ?? 1}
        onChangePercentInput={setPercentInput}
        onApplyPercentage={handleApplyPercentage}
        onClosePercentModal={() => setIsPercentModalOpen(false)}
        isPasteSpecialOpen={isPasteSpecialOpen}
        pasteSpecialMode={pasteSpecialMode}
        pasteSpecialValue={pasteSpecialValue}
        onChangePasteSpecialMode={setPasteSpecialMode}
        onChangePasteSpecialValue={setPasteSpecialValue}
        onRunPasteSpecial={(mode, val) => void handlePasteSpecial(mode, val)}
        onClosePasteSpecial={() => setIsPasteSpecialOpen(false)}
      />

      <AxisRescaleDialog
        open={isAxisRescaleOpen}
        mapTitle={title}
        xAxisDef={xAxisDef}
        yAxisDef={yAxisDef}
        xLabels={xLabels}
        yLabels={yLabels}
        onApply={async (axisKind, newBreakpoints, resampleZ) => {
          if (!onPatchAxis) return;
          const ok = await onPatchAxis(
            axisKind,
            newBreakpoints,
            resampleZ,
            resampleZ
              ? `Rescale ${title} ${axisKind.toUpperCase()} + Resample Z`
              : `Edit ${title} ${axisKind.toUpperCase()} Axis`
          );
          if (ok !== false) {
            showToast(
              resampleZ
                ? `Rescaled ${axisKind.toUpperCase()} axis & resampled Z`
                : `Updated ${axisKind.toUpperCase()} axis breakpoints`
            );
          }
        }}
        onClose={() => setIsAxisRescaleOpen(false)}
      />

      {setConstantPresence.mounted && (
        <div
          className={`fixed inset-0 z-50 flex items-center justify-center bg-slate-950/40 p-4 ${
            setConstantPresence.state === 'closing'
              ? 'kivi-anim-backdrop-out'
              : 'kivi-anim-backdrop-in'
          }`}
          role="dialog"
          aria-modal="true"
          aria-label="Set Constant Cell Value"
          onClick={(e) => {
            if (e.target === e.currentTarget) setIsSetConstantOpen(false);
          }}
        >
          <form
            onSubmit={(e) => {
              e.preventDefault();
              handleApplySetConstant(Number.parseFloat(constantInput));
            }}
            className={`w-full max-w-xs space-y-3 rounded-2xl kivi-floating-window bg-kiviSurface p-4 text-xs text-kiviInk ${
              setConstantPresence.state === 'closing' ? 'kivi-anim-pop-out' : 'kivi-anim-pop-in'
            }`}
          >
            <h4 className="text-sm font-semibold">Set Constant Value (=)</h4>
            <p className="text-[11px] text-kiviSecondary">
              Assign value to {selectionStats?.count ?? 1} selected cell(s):
            </p>
            <input
              type="number"
              step="any"
              autoFocus
              aria-label="Constant cell value"
              value={constantInput}
              onChange={(e) => setConstantInput(e.target.value)}
              className="w-full rounded border border-kiviBorder/70 bg-kiviBg px-2.5 py-1.5 font-mono text-xs text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent"
            />
            <div className="flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setIsSetConstantOpen(false)}
                className="rounded border border-kiviBorder bg-kiviBg px-3 py-1 text-kiviSecondary hover:text-kiviInk"
              >
                Cancel
              </button>
              <button
                type="submit"
                className="rounded bg-kiviAccent px-3 py-1 font-semibold text-kiviAccentFg"
              >
                Apply
              </button>
            </div>
          </form>
        </div>
      )}
    </div>
  );
});
