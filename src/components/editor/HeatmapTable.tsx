import React, {
  useState,
  useEffect,
  useRef,
  useCallback,
  useMemo,
} from 'react';
import { type ColorPalette } from '../../lib/colorRamp';
import type { AxisDef, DType, ValueLookupTableDef } from '../../types/kivi';
import { resolveWritableSyncPeers } from '../../lib/xdfParser';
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
import { useCorrelationStore } from '../../stores/useCorrelationStore';
import { useMapStore } from '../../stores/useMapStore';
import { useTelemetryStore } from '../../stores/useTelemetryStore';
import {
  resolveCorrelatedCell,
  type CellCoordinate,
} from '../../lib/crosshairModel';
import { formatHeatmapCellValue } from './heatmap/heatmapClipboard';
import { validateCellCommitValue } from './heatmap/heatmapEditorModel';
import type { HeatmapTableHandle } from './heatmap/heatmapCommands';
import { parseFlexibleNumericInput } from './scalarFlagModel';
import { HeatmapAnalysisBar } from './heatmap/HeatmapAnalysisBar';
import { HeatmapToolbar } from './heatmap/HeatmapToolbar';
import { HeatmapFooterBar } from './heatmap/HeatmapFooterBar';
import { HeatmapDialogs } from './heatmap/HeatmapDialogs';
import { AxisRescaleDialog } from './heatmap/AxisRescaleDialog';
import { HeatmapRow, rowSelectionProps } from './heatmap/HeatmapRow';
import { CurveProfileChart } from './heatmap/CurveProfileChart';
import {
  HeatmapColumnHeaders,
  HeatmapSetConstantDialog,
  HeatmapSyncConfirmBanner,
} from './heatmap/HeatmapTableExtras';
import { useHeatmapActions } from './heatmap/useHeatmapActions';
import { useHeatmapKeyboard } from './heatmap/useHeatmapKeyboard';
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
  fineStep?: number | null;
  coarseStep?: number | null;
  mapUniqueId?: string | null;
  lookupTable?: ValueLookupTableDef | null;
  disableArbitraryInput?: boolean;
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
  fineStep = null,
  coarseStep = null,
  mapUniqueId = null,
  lookupTable = null,
  disableArbitraryInput = false,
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
  const xdfSyncGroups = useMapStore((s) => s.xdfSyncGroups);
  const promptBeforeSyncGroup = useMapStore((s) => s.promptBeforeSyncGroup);
  const setPromptBeforeSyncGroup = useMapStore((s) => s.setPromptBeforeSyncGroup);
  const telemetryLatestFrame = useTelemetryStore((s) => s.latestFrame);
  const telemetryHistory = useTelemetryStore((s) => s.history);

  const activeMapMeta = useMemo(
    () => (tableId ? workspaceMaps.find((m) => m.id === tableId) ?? null : null),
    [workspaceMaps, tableId]
  );

  const coupledCount = useMemo(() => {
    if (!tableId) return 0;
    return getLinkedSlavesForMaster(coupledLinks, tableId, workspaceMaps).length;
  }, [coupledLinks, tableId, workspaceMaps]);

  const syncPeerInfo = useMemo(
    () =>
      resolveWritableSyncPeers(
        xdfSyncGroups,
        workspaceMaps,
        tableId,
        mapUniqueId,
        numRows,
        numCols
      ),
    [xdfSyncGroups, workspaceMaps, tableId, mapUniqueId, numRows, numCols]
  );

  const [syncConfirmed, setSyncConfirmed] = useState(false);
  const [pendingSyncAction, setPendingSyncAction] = useState<(() => void) | null>(null);

  const runWithSyncConfirmation = useCallback(
    (fn: () => void) => {
      if (readOnly) return;
      if (syncPeerInfo.count > 0 && promptBeforeSyncGroup && !syncConfirmed) {
        setPendingSyncAction(() => fn);
        return;
      }
      fn();
    },
    [readOnly, syncPeerInfo.count, promptBeforeSyncGroup, syncConfirmed]
  );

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
    setSyncConfirmed(false);
    setPendingSyncAction(null);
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
  const [engStep, setEngStep] = useState<number>(() =>
    fineStep && fineStep > 0 ? fineStep : decimals >= 2 ? 0.25 : 1
  );
  const [lsbStep, setLsbStep] = useState<number>(1);
  const stepInitRef = useRef<string>('');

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

  useEffect(() => {
    const key = `${tableId ?? ''}:${decimals}:${fineStep ?? ''}`;
    if (stepInitRef.current !== key) {
      stepInitRef.current = key;
      setEngStep(fineStep && fineStep > 0 ? fineStep : decimals >= 2 ? 0.25 : 1);
      setStepMode('eng');
      setViewTransposed(false);
      setEditingHeader(null);
      setIsAxisRescaleOpen(false);
      regionOpSeqRef.current += 1;
    }
  }, [tableId, decimals, fineStep]);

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
  }, [editingCell, readOnly, displayMode, dtype, onPatchRawCells, matrix, decimals, activeMapMeta, disableArbitraryInput, lookupTable, showToast, onChangeMatrix, onPatchCells, runWithSyncConfirmation, title]);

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

  const {
    canUseLsbStep,
    activeStepSize,
    handleStepAdjust,
    handleOuterInterpolate,
    handleFlipH,
    handleFlipV,
    handleMirrorLR,
    canTransposeSelection,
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
  } = useHeatmapActions({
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
  });

  const { handleKeyDown, handleContainerPaste } = useHeatmapKeyboard({
    onRestoreFocus: () => containerRef.current?.focus({ preventScroll: true }),
    isPercentModalOpen,
    isPasteSpecialOpen,
    isSetConstantOpen,
    editingCell,
    readOnly,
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
  });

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
        readOnly={readOnly}
        coupledCount={coupledCount}
        syncPeerCount={syncPeerInfo.count}
        lookupTitle={lookupTable?.title || lookupTable?.id || null}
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
        engStepPresets={engStepPresets}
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
        onOpenPercentModal={() => {
          if (!readOnly) setIsPercentModalOpen(true);
        }}
        onRevertToOriginal={handleRevertSelection}
        onEditMapProperties={onEditMapProperties}
        onCopyTSV={handleCopyTSV}
        onPasteTSV={() => handlePasteTSV()}
        onOpenPasteSpecial={() => {
          if (!readOnly) setIsPasteSpecialOpen(true);
        }}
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
              runWithSyncConfirmation(() => {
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
              });
            }}
          />
        </div>
      )}

      {lookupTable && lookupTable.entries.length > 0 && (disableArbitraryInput || activeMapMeta?.disable_arbitrary_input) && (
        <div
          data-testid="heatmap-lookup-strip"
          className="flex flex-wrap items-center justify-between gap-2 border-b border-kiviBorder bg-kiviBg/60 px-2.5 py-1.5 text-[11px]"
        >
          <span className="font-mono text-kiviSecondary">
            Lookup Enum ({lookupTable.title || lookupTable.id}) — arbitrary entry disabled:
          </span>
          <select
            aria-label="Apply lookup entry to selection"
            data-testid="table-lookup-select"
            disabled={readOnly}
            value=""
            onChange={(e) => {
              const num = parseFlexibleNumericInput(e.target.value);
              if (num === null) return;
              const val = Number(num.toFixed(decimals));
              runWithSyncConfirmation(() => {
                const edits: Array<{ row: number; col: number; value: number }> = [];
                for (let r = activeSelection.minR; r <= activeSelection.maxR; r++) {
                  for (let c = activeSelection.minC; c <= activeSelection.maxC; c++) {
                    edits.push({ row: r, col: c, value: val });
                  }
                }
                if (edits.length === 0) return;
                if (onPatchCells) {
                  onPatchCells(edits, `Lookup ${title}`);
                } else {
                  const next = matrix.map((row) => [...row]);
                  for (const ed of edits) {
                    if (next[ed.row]?.[ed.col] !== undefined) next[ed.row][ed.col] = ed.value;
                  }
                  onChangeMatrix(next);
                }
              });
            }}
            className="h-7 rounded border border-kiviBorder bg-kiviSurface px-2 font-mono text-[11px] text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:opacity-50"
          >
            <option value="">Pick enum value for selection...</option>
            {lookupTable.entries.map((entry, idx) => (
              <option key={`${entry.input}-${idx}`} value={entry.input}>
                {entry.output} ({entry.input})
              </option>
            ))}
          </select>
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
              <HeatmapColumnHeaders
                dispCols={dispCols}
                dispXLabels={dispXLabels}
                dispXAxisName={dispXAxisName}
                dispSelection={dispSelection}
                editingHeader={editingHeader}
                setEditingHeader={setEditingHeader}
                headerCommittedRef={headerCommittedRef}
                canEditDispX={canEditDispX}
                handleColHeaderClick={handleColHeaderClick}
                commitAxisHeaderEdit={commitAxisHeaderEdit}
              />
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

      <HeatmapSyncConfirmBanner
        syncPeerInfo={syncPeerInfo}
        pendingSyncAction={pendingSyncAction}
        setSyncConfirmed={setSyncConfirmed}
        setPendingSyncAction={setPendingSyncAction}
        setPromptBeforeSyncGroup={setPromptBeforeSyncGroup}
      />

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

      <HeatmapSetConstantDialog
        setConstantPresence={setConstantPresence}
        setIsSetConstantOpen={setIsSetConstantOpen}
        handleApplySetConstant={handleApplySetConstant}
        constantInput={constantInput}
        setConstantInput={setConstantInput}
        selectedCount={selectionStats?.count ?? 1}
      />
    </div>
  );
});
