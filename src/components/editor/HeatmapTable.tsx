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
  evaluateMapInterpolationSupport,
  resolveAxisBreakpoints,
  type InterpolatableMap,
  type MapInterpolationState,
} from './mapInterpolation';
import { effectiveAxisProvenance } from '../../lib/xdf/xdfHelpers';
import { isAxisRomWithinBounds } from '../../lib/matrixRom';
import { getLinkedSlavesForMaster } from '../../lib/coupledMaps';
import { useCorrelationStore } from '../../stores/useCorrelationStore';
import { useMapStore } from '../../stores/useMapStore';
import {
  resolveCorrelatedCell,
  type CellCoordinate,
} from '../../lib/crosshairModel';
import type { HeatmapTableHandle } from './heatmap/heatmapCommands';
import { HeatmapAnalysisBar } from './heatmap/HeatmapAnalysisBar';
import { HeatmapToolbar } from './heatmap/HeatmapToolbar';
import { HeatmapTableBody } from './heatmap/HeatmapTableBody';
import { HeatmapModalStack } from './heatmap/HeatmapModalStack';
import { useHeatmapStatsAndToast } from './heatmap/useHeatmapStatsAndToast';
import { useHeatmapTelemetryHistogram } from './heatmap/useHeatmapTelemetryHistogram';
import { useHeatmapDisplayView } from './heatmap/useHeatmapDisplayView';
import { useHeatmapCellEdit } from './heatmap/useHeatmapCellEdit';
import { useHeatmapActions, type HeatmapWriteOutcome } from './heatmap/useHeatmapActions';
import { useHeatmapKeyboard } from './heatmap/useHeatmapKeyboard';
import { createHitTracerState } from '../../lib/hitTracerModel';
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
  engineeringMatrix?: Array<Array<number | null>> | null;
  baseMatrix?: number[][];
  rawMatrix?: number[][];
  dtype?: DType;
  romSize?: number;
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
  onChangeMatrix: (newMatrix: number[][]) => Promise<boolean | void> | boolean | void;
  onPatchCells?: (
    edits: Array<{ row: number; col: number; value: number }>,
    label?: string
  ) => Promise<boolean | void> | boolean | void;
  onPatchRawCells?: (
    edits: Array<{ row: number; col: number; value: number }>,
    label?: string
  ) => Promise<boolean | void> | boolean | void;
  onCellDisplayModeChange?: (mode: CellDisplayMode) => void;
  onPaletteChange?: (palette: TablePalette) => void;
  /** Active ROM bytes for the checksum panel. `null` disables the panel. */
  checksumRom?: Uint8Array | null;
  /** Enables the read-only smoothing preview controls. */
  enableSmoothingPreview?: boolean;
  /**
   * Engineering axis breakpoints from the map definition, used for the
   * read-only physical interpolation query. Missing or invalid axes disable
   * physical interpolation rather than silently falling back to cell indices.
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
  onRevertToOriginal?: (selection?: SelectionRange | null) => HeatmapWriteOutcome;
  onEditMapProperties?: () => void;
  conversionError?: string | null;
  diagnosticNotice?: string | null;
  fillHeight?: boolean;
}

export const HeatmapTable: React.FC<HeatmapTableProps> = React.memo(({
  title,
  tableId,
  correlatedCell: propCorrelatedCell,
  matrix,
  engineeringMatrix = null,
  baseMatrix,
  rawMatrix,
  dtype,
  romSize,
  cellDisplayMode: propCellDisplayMode,
  palette: propPalette,
  xLabels,
  yLabels,
  xAxisName = 'X',
  yAxisName = 'Y',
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
  conversionError = null,
  diagnosticNotice = null,
  fillHeight = false,
}) => {
  const numRows = matrix.length;
  const numCols = matrix[0]?.length ?? 0;
  const effectiveRomSize = romSize ?? checksumRom?.length;

  const activeCorrelation = useCorrelationStore((s) => s.activeCorrelation);
  const targetTableId = useCorrelationStore((s) => s.targetTableId);
  const workspaceRomLoaded = useMapStore((s) => s.romLoaded);
  const activeDocId = useMapStore((s) => s.activeDocId);
  const coupledLinks = useMapStore((s) => s.coupledLinks);
  const workspaceMaps = useMapStore((s) => s.maps);
  const xdfSyncGroups = useMapStore((s) => s.xdfSyncGroups);
  const promptBeforeSyncGroup = useMapStore((s) => s.promptBeforeSyncGroup);
  const setPromptBeforeSyncGroup = useMapStore((s) => s.setPromptBeforeSyncGroup);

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
  }, [tableId, activeDocId]);

  useEffect(() => {
    checksumRequestRef.current += 1;
    setChecksumState(null);
    setChecksumPending(false);
  }, [checksumRom, workspaceRomLoaded, tableId, activeDocId]);

  const [interpX, setInterpX] = useState<string>('');
  const [interpY, setInterpY] = useState<string>('');
  const [interpState, setInterpState] = useState<MapInterpolationState | null>(null);
  const [interpPending, setInterpPending] = useState<boolean>(false);
  const interpRequestRef = useRef(0);

  useEffect(() => {
    setInterpState(null);
    setInterpPending(false);
    setInterpX('');
    setInterpY('');
    interpRequestRef.current += 1;
    setEditingCell(null);
    setEditingHeader(null);
    setAnchorCell(null);
    setCursorCell(null);
    setSelection(null);
  }, [tableId, activeDocId, setSelection]);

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
  const containerRef = useRef<HTMLDivElement>(null);

  const {
    toastMessage,
    showToast,
    engStepPresets,
    coarseMultiplier,
    minVal,
    maxVal,
    selectionStats,
    activeSelection,
  } = useHeatmapStatsAndToast({
    matrix,
    selection,
    fineStep,
    coarseStep,
  });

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
      xAxisRawSequence: xAxisDef?.values ?? null,
      yAxisRawSequence: yAxisDef?.values ?? null,
      xAxisConversionError: xAxisDef?.conversion_error ?? null,
      yAxisConversionError: yAxisDef?.conversion_error ?? null,
      xAxisProvenance: xAxisDef
        ? effectiveAxisProvenance(xAxisDef)
        : interpolationAxes?.x
          ? 'fixed'
          : 'missing',
      yAxisProvenance: yAxisDef
        ? effectiveAxisProvenance(yAxisDef)
        : interpolationAxes?.y
          ? 'fixed'
          : 'missing',
      xAxisStateReason: xAxisDef?.state_reason ?? null,
      yAxisStateReason: yAxisDef?.state_reason ?? null,
      xAxisLabelsFromRom: xAxisDef?.labels_from_rom ?? null,
      yAxisLabelsFromRom: yAxisDef?.labels_from_rom ?? null,
      xAxisAddress: xAxisDef?.address ?? null,
      yAxisAddress: yAxisDef?.address ?? null,
      xAxisInBounds:
        xAxisDef && effectiveRomSize !== undefined && effectiveRomSize > 0
          ? isAxisRomWithinBounds(xAxisDef, effectiveRomSize)
          : null,
      yAxisInBounds:
        yAxisDef && effectiveRomSize !== undefined && effectiveRomSize > 0
          ? isAxisRomWithinBounds(yAxisDef, effectiveRomSize)
          : null,
      matrixConversionError: conversionError ?? null,
    }),
    [
      numRows,
      numCols,
      interpolationAxes?.x,
      interpolationAxes?.y,
      xAxisDef,
      yAxisDef,
      effectiveRomSize,
      conversionError,
    ]
  );

  const interpDisabledReason = useMemo(
    () => evaluateMapInterpolationSupport(interpMapShape),
    [interpMapShape]
  );

  const {
    showSliceChart,
    setShowSliceChart,
    hitTraceEnabled,
    setHitTraceEnabled,
    hitTracer,
    setHitTracer,
    histogramMode,
    setHistogramMode,
    histogramChannel,
    setHistogramChannel,
    histogramState,
    clearHistogram,
  } = useHeatmapTelemetryHistogram({
    tableId,
    numRows,
    numCols,
    activeCorrelatedCell,
    interpXValues: interpXAxis.values,
    interpYValues: interpYAxis.values,
  });

  const dragHoverRef = useRef<{ dr: number; dc: number } | null>(null);
  const dragRafRef = useRef<number | null>(null);

  useEffect(() => {
    const handleGlobalMouseUp = () => {
      if (dragRafRef.current !== null) {
        cancelAnimationFrame(dragRafRef.current);
        dragRafRef.current = null;
      }
      dragHoverRef.current = null;
      if (isDragging) setIsDragging(false);
    };
    window.addEventListener('mouseup', handleGlobalMouseUp);
    return () => {
      window.removeEventListener('mouseup', handleGlobalMouseUp);
      if (dragRafRef.current !== null) {
        cancelAnimationFrame(dragRafRef.current);
        dragRafRef.current = null;
      }
    };
  }, [isDragging]);

  const {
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
  } = useHeatmapDisplayView({
    numRows,
    numCols,
    viewTransposed,
    matrix,
    engineeringMatrix,
    baseMatrix,
    rawMatrix,
    romSize: effectiveRomSize,
    previewMatrix,
    histogramGrid: histogramState.grid,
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
  });

  const { formatInitialEditValue, commitEdit, commitAxisHeaderEdit } = useHeatmapCellEdit({
    title,
    matrix,
    rawMatrix,
    dtype,
    displayMode,
    decimals,
    readOnly,
    romSize: effectiveRomSize,
    conversionError,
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
  });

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
    if (typeof requestAnimationFrame !== 'function') {
      const { r, c } = toCanon(dr, dc);
      setCursorCell({ r, c });
      setSelection({
        minR: Math.min(anchorCell.r, r),
        maxR: Math.max(anchorCell.r, r),
        minC: Math.min(anchorCell.c, c),
        maxC: Math.max(anchorCell.c, c),
      });
      return;
    }
    dragHoverRef.current = { dr, dc };
    if (dragRafRef.current !== null) return;
    dragRafRef.current = requestAnimationFrame(() => {
      dragRafRef.current = null;
      const pending = dragHoverRef.current;
      dragHoverRef.current = null;
      if (!pending) return;
      const { r, c } = toCanon(pending.dr, pending.dc);
      setCursorCell({ r, c });
      setSelection({
        minR: Math.min(anchorCell.r, r),
        maxR: Math.max(anchorCell.r, r),
        minC: Math.min(anchorCell.c, c),
        maxC: Math.max(anchorCell.c, c),
      });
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

  const handleColHeaderClick = useCallback((dc: number) => {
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
  }, [viewTransposed, numRows, numCols, setSelection]);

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
    guardEngineeringWrite,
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
    conversionError,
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

  const { handleKeyDown, handleContainerCopy, handleContainerPaste } = useHeatmapKeyboard({
    onRestoreFocus: () => containerRef.current?.focus({ preventScroll: true }),
    isPercentModalOpen,
    isPasteSpecialOpen,
    isSetConstantOpen,
    editingCell,
    readOnly,
    conversionError,
    displayMode,
    onGuardEngineeringAction: guardEngineeringWrite,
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

  const handleRunInterpolation = useCallback(async () => {
    if (interpDisabledReason) {
      setInterpState({ kind: 'unsupported-axis', message: interpDisabledReason });
      return;
    }
    const x = Number(interpX);
    const y = Number(interpY);
    const requestId = ++interpRequestRef.current;
    setInterpPending(true);
    const result = await computeMapInterpolation(tableId ?? '', interpMapShape, matrix, x, y);
    if (requestId !== interpRequestRef.current) return;
    setInterpState(result);
    setInterpPending(false);
  }, [interpDisabledReason, interpX, interpY, interpMapShape, matrix, tableId]);

  const tableScrollRef = useRef<HTMLDivElement>(null);
  const [tableScrollTop, setTableScrollTop] = useState(0);
  const [tableScrollLeft, setTableScrollLeft] = useState(0);
  const [tableViewportH, setTableViewportH] = useState(500);
  const [tableViewportW, setTableViewportW] = useState(900);

  useEffect(() => {
    setTableScrollTop(0);
    setTableScrollLeft(0);
    if (tableScrollRef.current) {
      tableScrollRef.current.scrollTop = 0;
      tableScrollRef.current.scrollLeft = 0;
    }
  }, [tableId, viewTransposed, activeDocId]);

  useEffect(() => {
    const el = tableScrollRef.current;
    if (!el) return;
    const syncSize = () => {
      if (el.clientHeight > 0) setTableViewportH(el.clientHeight);
      if (el.clientWidth > 0) setTableViewportW(el.clientWidth);
    };
    syncSize();
    const ro = new ResizeObserver(syncSize);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const virtualizeRows = dispRows > 24;
  const virtualStartRow = virtualizeRows ? Math.max(0, Math.floor(tableScrollTop / 28) - 8) : 0;
  const virtualEndRow = virtualizeRows
    ? Math.min(dispRows - 1, virtualStartRow + Math.ceil(tableViewportH / 28) + 16)
    : dispRows - 1;
  const virtualizeCols = dispCols > 24;
  const virtualStartCol = virtualizeCols ? Math.max(0, Math.floor(tableScrollLeft / 56) - 6) : 0;
  const virtualEndCol = virtualizeCols
    ? Math.min(dispCols - 1, virtualStartCol + Math.ceil(tableViewportW / 56) + 12)
    : dispCols - 1;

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
      onCopy={handleContainerCopy}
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
        interpDisabledReason={interpDisabledReason}
        onRunInterpolation={() => void handleRunInterpolation()}
      />

      <HeatmapToolbar
        title={title}
        tableId={tableId}
        unit={unit}
        numRows={dispRows}
        numCols={dispCols}
        readOnly={readOnly}
        conversionError={conversionError}
        coupledCount={coupledCount}
        syncPeerCount={syncPeerInfo.count}
        lookupTitle={lookupTable?.title || lookupTable?.id || null}
        histogramMode={histogramMode}
        histogramChannel={histogramChannel}
        histogramTotalSamples={histogramState.totalSamples}
        onChangeHistogramMode={setHistogramMode}
        onChangeHistogramChannel={setHistogramChannel}
        onClearHistogram={clearHistogram}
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
          if (!readOnly && !guardEngineeringWrite()) setIsPercentModalOpen(true);
        }}
        onRevertToOriginal={handleRevertSelection}
        onEditMapProperties={onEditMapProperties}
        onCopyTSV={handleCopyTSV}
        onPasteTSV={() => handlePasteTSV()}
        onOpenPasteSpecial={() => {
          if (!readOnly && !guardEngineeringWrite()) setIsPasteSpecialOpen(true);
        }}
        onChangeDisplayMode={setDisplayMode}
        onChangePalette={setPalette}
      />

      {diagnosticNotice && (
        <div
          data-testid="heatmap-diagnostic-notice"
          role="status"
          className="mx-2 my-1 rounded border border-amber-500/40 bg-amber-500/10 px-2.5 py-1.5 text-[11px] font-medium text-amber-600 dark:text-amber-200"
        >
          {diagnosticNotice}
        </div>
      )}

      <HeatmapTableBody
        title={title}
        matrix={matrix}
        numRows={numRows}
        numCols={numCols}
        is1D={is1D}
        showSliceChart={showSliceChart}
        curveValues={curveValues}
        baseCurveValues={baseCurveValues}
        curveLabels={curveLabels}
        activeSliceRowIdx={activeSliceRowIdx}
        xLabels={xLabels}
        yLabels={yLabels}
        xAxisName={xAxisName}
        yAxisName={yAxisName}
        unit={unit}
        decimals={decimals}
        readOnly={readOnly}
        conversionError={conversionError}
        onGuardEngineeringAction={guardEngineeringWrite}
        showToast={showToast}
        lookupTable={lookupTable}
        disableLookupArbitrary={Boolean(disableArbitraryInput || activeMapMeta?.disable_arbitrary_input)}
        activeSelection={activeSelection}
        runWithSyncConfirmation={runWithSyncConfirmation}
        onPatchCells={onPatchCells}
        onChangeMatrix={onChangeMatrix}
        tableScrollRef={tableScrollRef}
        virtualizeRows={virtualizeRows}
        setTableScrollTop={setTableScrollTop}
        virtualizeCols={virtualizeCols}
        setTableScrollLeft={setTableScrollLeft}
        virtualStartCol={virtualStartCol}
        virtualEndCol={virtualEndCol}
        fillHeight={fillHeight}
        handleSelectAll={handleSelectAll}
        dispRows={dispRows}
        dispCols={dispCols}
        dispXLabels={dispXLabels}
        dispYLabels={dispYLabels}
        dispXAxisName={dispXAxisName}
        dispYAxisName={dispYAxisName}
        dispSelection={dispSelection}
        editingHeader={editingHeader}
        setEditingHeader={setEditingHeader}
        headerCommittedRef={headerCommittedRef}
        canEditDispX={canEditDispX}
        canEditDispY={canEditDispY}
        handleColHeaderClick={handleColHeaderClick}
        commitAxisHeaderEdit={commitAxisHeaderEdit}
        virtualStartRow={virtualStartRow}
        virtualEndRow={virtualEndRow}
        dispMatrix={dispMatrix}
        dispEngineeringMatrix={dispEngineeringMatrix}
        dispBaseMatrix={dispBaseMatrix}
        dispRawMatrix={dispRawMatrix}
        dispPreviewMatrix={dispPreviewMatrix}
        dispHistogramGrid={dispHistogramGrid}
        histogramMode={histogramMode}
        dtype={dtype}
        dispAnchorCell={dispAnchorCell}
        dispEditingCell={dispEditingCell}
        dispCorrelatedCell={dispCorrelatedCell}
        hitTraceEnabled={hitTraceEnabled}
        hitTracer={hitTracer}
        minVal={minVal}
        maxVal={maxVal}
        palette={palette}
        displayMode={displayMode}
        handleRowHeaderClick={handleRowHeaderClick}
        handleCellMouseDown={handleCellMouseDown}
        handleCellMouseEnter={handleCellMouseEnter}
        toCanon={toCanon}
        setEditingCell={setEditingCell}
        formatInitialEditValue={formatInitialEditValue}
        commitEdit={commitEdit}
      />

      <HeatmapModalStack
        title={title}
        decimals={decimals}
        toastMessage={toastMessage}
        selectionStats={selectionStats}
        syncPeerInfo={syncPeerInfo}
        pendingSyncAction={pendingSyncAction}
        setSyncConfirmed={setSyncConfirmed}
        setPendingSyncAction={setPendingSyncAction}
        setPromptBeforeSyncGroup={setPromptBeforeSyncGroup}
        isPercentModalOpen={isPercentModalOpen}
        percentInput={percentInput}
        setPercentInput={setPercentInput}
        handleApplyPercentage={handleApplyPercentage}
        setIsPercentModalOpen={setIsPercentModalOpen}
        isPasteSpecialOpen={isPasteSpecialOpen}
        pasteSpecialMode={pasteSpecialMode}
        pasteSpecialValue={pasteSpecialValue}
        setPasteSpecialMode={setPasteSpecialMode}
        setPasteSpecialValue={setPasteSpecialValue}
        handlePasteSpecial={handlePasteSpecial}
        setIsPasteSpecialOpen={setIsPasteSpecialOpen}
        isAxisRescaleOpen={isAxisRescaleOpen}
        romSize={effectiveRomSize}
        xAxisDef={xAxisDef}
        yAxisDef={yAxisDef}
        xLabels={xLabels}
        yLabels={yLabels}
        onPatchAxis={onPatchAxis}
        showToast={showToast}
        setIsAxisRescaleOpen={setIsAxisRescaleOpen}
        setConstantPresence={setConstantPresence}
        setIsSetConstantOpen={setIsSetConstantOpen}
        handleApplySetConstant={handleApplySetConstant}
        constantInput={constantInput}
        setConstantInput={setConstantInput}
      />
    </div>
  );
});
