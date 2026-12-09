import React, { useEffect, useRef, useState } from 'react';
import {
  Activity,
  Binary,
  Box,
  Calculator,
  Columns,
  ExternalLink,
  Grid,
  HardDrive,
  PlusCircle,
  Search,
  Sliders,
  Upload,
  X,
} from 'lucide-react';
import type { LayoutPreset } from '../../App';
import { formatShortcutCombo } from '../../lib/keyboardPlatform';
import { KiviWaveform } from '../waveform';
import {
  HeatmapTable,
  HexdumpView,
  ScalarFlagEditor,
  Surface3DView,
  isScalarOrFlagMap,
  type CellDisplayMode,
  type HeatmapTableHandle as TableEditorHandle,
  type HexCreateMapHint,
  type MarkedRange,
  type SelectionRange,
  type TablePalette,
} from '../editor';
import type { HeatmapWriteOutcome } from '../editor/heatmap/useHeatmapActions';
import type { DetectedMapCandidate, DiffRegion } from '../../lib/tauriBridge';
import type { MapDef } from '../../types/kivi';
import type { WorkspaceTab } from '../../stores/useWorkspaceTabsStore';
import { HorizontalScrollStrip } from '../layout/HorizontalScrollStrip';
import { SplitResizeHandle } from '../layout/SplitResizeHandle';
import { isPopoutCapableTabKind } from '../layout/toolWindowRegistry';
import { computeSplitRatio } from '../layout/resizeModel';
import { WorkspaceTabContent } from './WorkspaceTabContent';
import { RomMemoryMapView } from './RomMemoryMapView';
import { useMapStore } from '../../stores/useMapStore';
import { resolveLookupTableForMap } from '../../lib/xdfParser';

export interface WorkspaceViewportProps {
  layoutPreset: LayoutPreset;
  setLayoutPreset: (preset: LayoutPreset) => void;
  maps?: MapDef[];
  selectedMap: MapDef | undefined;
  activeMatrix: number[][] | null;
  engineeringMatrix?: Array<Array<number | null>> | null;
  baseMatrix: number[][] | null;
  rawMatrix?: number[][] | null;
  displayMode: CellDisplayMode;
  setDisplayMode: (mode: CellDisplayMode) => void;
  palette: TablePalette;
  setPalette: (palette: TablePalette) => void;
  xLabels: (string | number)[];
  yLabels: (string | number)[];
  xAxisName: string;
  yAxisName: string;
  matrixConversionError?: string | null;
  diagnosticNotice?: string | null;
  interpolationAxes: { x: number[] | null; y: number[] | null };
  tableSelection: SelectionRange | null;
  setTableSelection: (range: SelectionRange | null) => void;
  onChangeMatrix: (next: number[][]) => Promise<boolean | void> | boolean | void;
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
  onPatchByte?: (offset: number, value: number) => Promise<boolean> | boolean | void;
  romData: Uint8Array | null;
  romLoaded?: boolean;
  romSize?: number;
  romRevision?: number;
  activeDocId?: string | null;
  hexMarks?: MarkedRange[];
  hexJumpAddress?: number | null;
  onCreateMapFromHex?: (startAddress: number, byteLength: number, hint?: HexCreateMapHint) => void;
  heatmapActionRef?: React.RefObject<TableEditorHandle | null>;
  onRevertToOriginal?: (selection?: SelectionRange | null) => HeatmapWriteOutcome;
  onRevertMapToOriginal?: (mapDef: MapDef, selection?: SelectionRange | null) => HeatmapWriteOutcome;
  onEditMapProperties?: () => void;
  onEditTargetMapProperties?: (mapDef: MapDef) => void;
  waveformPitch: number;
  setWaveformPitch: (pitch: number) => void;
  waveformIs16Bit: boolean;
  waveformIsBigEndian: boolean;
  diffRegions: DiffRegion[];
  detectedCandidates: DetectedMapCandidate[];
  selectedRange: { start: number; end: number } | null;
  onSelectRange: (start: number, end: number) => void;
  onJumpToWaveform: (startAddr: number, endAddr: number) => void;
  onExtractMap: () => void;
  onOpenToolkit: () => void;
  onPopOutActiveTab?: () => void;
  onRunScanner: () => void;
  onSmartImport?: () => void;
  onSmartDropFiles?: (files: FileList) => void;
  onJumpToHex?: (address: number) => void;
  onSelectMap?: (mapId: string) => void;
  activeTab?: WorkspaceTab;
  splitTab?: WorkspaceTab;
  splitRatio?: number;
  onSplitRatioChange?: (ratio: number) => void;
  onCloseSplit?: () => void;
}

export const WorkspaceViewport: React.FC<WorkspaceViewportProps> = React.memo(({
  layoutPreset,
  setLayoutPreset,
  maps = [],
  selectedMap,
  activeMatrix,
  engineeringMatrix = null,
  baseMatrix,
  rawMatrix = null,
  displayMode,
  setDisplayMode,
  palette,
  setPalette,
  xLabels,
  yLabels,
  xAxisName,
  yAxisName,
  matrixConversionError = null,
  diagnosticNotice = null,
  interpolationAxes,
  tableSelection,
  setTableSelection,
  onChangeMatrix,
  onPatchCells,
  onPatchRawCells,
  onPatchAxis,
  onPatchByte,
  romData,
  romLoaded = false,
  romSize = 0,
  romRevision = 0,
  activeDocId = null,
  hexMarks = [],
  hexJumpAddress = null,
  onCreateMapFromHex,
  heatmapActionRef,
  onRevertToOriginal,
  onRevertMapToOriginal,
  onEditMapProperties,
  onEditTargetMapProperties,
  waveformPitch,
  setWaveformPitch,
  waveformIs16Bit,
  waveformIsBigEndian,
  diffRegions,
  detectedCandidates,
  selectedRange,
  onSelectRange,
  onJumpToWaveform,
  onExtractMap,
  onOpenToolkit,
  onPopOutActiveTab,
  onRunScanner,
  onSmartImport,
  onSmartDropFiles,
  onJumpToHex,
  onSelectMap,
  activeTab,
  splitTab,
  splitRatio = 0.52,
  onSplitRatioChange,
  onCloseSplit,
}) => {
  const memoryMap = useMapStore((s) => s.memoryMap);
  const xdfLookupTables = useMapStore((s) => s.xdfLookupTables);
  const refreshSafetyOverview = useMapStore((s) => s.refreshSafetyOverview);
  const [forceGridView, setForceGridView] = useState(false);
  const [split3dRatio, setSplit3dRatio] = useState<number>(0.52);
  const [splitWaveRatio, setSplitWaveRatio] = useState<number>(0.56);
  const [isWorkspaceSplitRow, setIsWorkspaceSplitRow] = useState<boolean>(true);
  const [isSplit3dRow, setIsSplit3dRow] = useState<boolean>(true);

  const splitContainerRef = useRef<HTMLDivElement>(null);
  const split3dContainerRef = useRef<HTMLDivElement>(null);
  const splitWaveContainerRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    setForceGridView(false);
  }, [selectedMap?.id]);

  useEffect(() => {
    const el = splitContainerRef.current;
    if (!el) return;
    const sync = () => {
      const w = el.clientWidth;
      setIsWorkspaceSplitRow((prev) => (prev ? w > 780 : w >= 840));
    };
    sync();
    const ro = new ResizeObserver(sync);
    ro.observe(el);
    return () => ro.disconnect();
  }, [Boolean(splitTab)]);

  const effectiveRomReady = romLoaded || Boolean(romData && romData.length > 0);
  const effectiveRomSize = romData?.length ?? (romSize > 0 ? romSize : undefined);
  const showScalarFlagPrimary = Boolean(
    selectedMap && activeMatrix && isScalarOrFlagMap(selectedMap) && !forceGridView
  );
  const showHexPrimary = activeTab?.kind === 'hex';
  const effectivePreset: LayoutPreset =
    activeTab?.kind === 'map-3d'
      ? 'full_3d'
      : activeTab?.kind === 'map-split'
        ? 'split_3d'
        : layoutPreset;

  useEffect(() => {
    const el = split3dContainerRef.current;
    if (!el || effectivePreset !== 'split_3d') return;
    const sync = () => {
      const w = el.clientWidth;
      setIsSplit3dRow((prev) => (prev ? w > 880 : w >= 940));
    };
    sync();
    const ro = new ResizeObserver(sync);
    ro.observe(el);
    return () => ro.disconnect();
  }, [effectivePreset, selectedMap?.id, Boolean(activeMatrix)]);

  const renderSplitPane = () => {
    if (!splitTab) return null;
    const isMapSplitKind =
      splitTab.kind === 'map-table' ||
      splitTab.kind === 'map-3d' ||
      splitTab.kind === 'map-split';
    const splitTargetMap = isMapSplitKind
      ? (splitTab.mapId ? maps.find((m) => m.id === splitTab.mapId) : undefined) ?? selectedMap
      : undefined;
    return (
      <section
        data-testid="workspace-split-pane"
        className={`flex min-h-0 min-w-0 flex-1 flex-col bg-kiviBg ${
          isWorkspaceSplitRow ? 'border-l border-kiviBorder/60' : 'border-t border-kiviBorder/60'
        }`}
      >
        <div
          data-testid="panel-titlebar-split"
          className="flex h-9 shrink-0 items-center justify-between gap-2 bg-kiviSurface px-3 text-xs"
        >
          <span className="min-w-0 truncate whitespace-nowrap font-medium text-kiviInk">
            Split: {splitTargetMap ? splitTargetMap.name : splitTab.title}
          </span>
          {onCloseSplit && (
            <button
              type="button"
              aria-label="Close split pane"
              onClick={onCloseSplit}
              className="flex h-6 w-6 shrink-0 items-center justify-center rounded text-kiviMuted transition-colors hover:bg-kiviElevated hover:text-kiviInk"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          )}
        </div>
        <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden p-3">
          <WorkspaceTabContent
            tab={splitTab}
            mapDef={splitTargetMap}
            displayMode={displayMode}
            onCellDisplayModeChange={setDisplayMode}
            palette={palette}
            onPaletteChange={setPalette}
            hexMarks={hexMarks}
            hexJumpAddress={hexJumpAddress}
            onCreateMapFromHex={onCreateMapFromHex}
            onPatchByte={onPatchByte}
            waveformPitch={waveformPitch}
            onWaveformPitchChange={setWaveformPitch}
            waveformIs16Bit={waveformIs16Bit}
            waveformIsBigEndian={waveformIsBigEndian}
            diffRegions={diffRegions}
            detectedCandidates={detectedCandidates}
            onSelectWaveformRange={onSelectRange}
            onJumpToWaveform={onJumpToWaveform}
            onJumpToHex={onJumpToHex}
            onRunScanner={onRunScanner}
            onSelectMap={onSelectMap}
            onRevertToOriginal={onRevertMapToOriginal}
            onEditMapProperties={onEditTargetMapProperties}
          />
        </div>
      </section>
    );
  };

  return (
    <main className="flex min-w-0 flex-1 flex-col overflow-hidden bg-kiviBg">
      <div
        data-testid="workspace-viewbar"
        className="flex min-h-[44px] shrink-0 flex-nowrap items-center justify-between gap-2 overflow-hidden bg-kiviSurface px-2.5 py-1 md:px-3"
      >
        <div className="flex min-w-0 flex-1 items-center gap-2 overflow-hidden">
          <HorizontalScrollStrip
            depKey={`${effectivePreset}:${showHexPrimary}:${Boolean(selectedRange)}:${selectedMap?.id ?? ''}`}
            ariaLabel="Workspace view modes"
            stripTestId="workspace-viewmode-strip"
            className="min-h-[36px] min-w-0 flex-1 py-0.5"
            stripClassName="gap-0"
            arrowSize="xs"
            scrollLeftLabel="Scroll view modes left"
            scrollRightLabel="Scroll view modes right"
            activeSelector='[data-active-preset="true"]'
          >
            <div className="flex h-7 shrink-0 items-center gap-0.5 rounded bg-kiviBg p-0.5 text-xs">
              {(
                [
                  {
                    preset: 'standard' as const,
                    label: '2D Table',
                    title: 'Standard 2D Table View',
                    icon: <Grid className="h-3.5 w-3.5 shrink-0" />,
                  },
                  {
                    preset: 'split_3d' as const,
                    label: 'Split 3D',
                    title: `Side-by-side 2D Table & 3D Surface Mesh [${formatShortcutCombo('Ctrl+\\')}]`,
                    icon: <Columns className="h-3.5 w-3.5 shrink-0" />,
                  },
                  {
                    preset: 'split_waveform' as const,
                    label: 'Split Wave',
                    title: '2D Table + ROM Waveform',
                    icon: <Activity className="h-3.5 w-3.5 shrink-0" />,
                  },
                  {
                    preset: 'full_waveform' as const,
                    label: 'Full Waveform',
                    title: 'Full Binary Waveform Inspector',
                    icon: <Activity className="h-3.5 w-3.5 shrink-0" />,
                  },
                  {
                    preset: 'full_3d' as const,
                    label: 'Full 3D',
                    title: 'Full 3D Surface Mesh Viewer',
                    icon: <Box className="h-3.5 w-3.5 shrink-0" />,
                  },
                  {
                    preset: 'memory_map' as const,
                    label: 'Memory Map',
                    title: 'Inspect ROM Flash Segments & Unmapped Zones',
                    icon: <HardDrive className="h-3.5 w-3.5 shrink-0" />,
                  },
                ] as const
              ).map((item) => {
                const isActive = !showHexPrimary && effectivePreset === item.preset;
                return (
                  <button
                    key={item.preset}
                    type="button"
                    aria-pressed={isActive}
                    data-active-preset={isActive ? 'true' : undefined}
                    onClick={() => setLayoutPreset(item.preset)}
                    className={`flex h-6 shrink-0 items-center gap-1.5 whitespace-nowrap rounded px-2 font-medium transition-none md:px-2.5 ${
                      isActive
                        ? 'bg-kiviAccent text-kiviAccentFg'
                        : 'text-kiviSecondary hover:text-kiviInk'
                    }`}
                    title={item.title}
                  >
                    {item.icon}
                    <span>{item.label}</span>
                  </button>
                );
              })}
            </div>
          </HorizontalScrollStrip>

          {selectedMap && (
            <span
              data-testid="workspace-active-map-indicator"
              title={`Active: ${selectedMap.name}`}
              className="ml-2 hidden min-w-0 max-w-[200px] items-center gap-1 text-xs text-kiviMuted xl:max-w-[260px] 2xl:inline-flex 2xl:max-w-[320px]"
            >
              <span className="shrink-0">Active:</span>
              <span className="min-w-0 truncate font-medium text-kiviInk">
                {selectedMap.name}
              </span>
            </span>
          )}
        </div>

        <div className="flex shrink-0 items-center gap-1.5 md:gap-2">
          {onPopOutActiveTab && isPopoutCapableTabKind(activeTab?.kind) && (
            <button
              type="button"
              data-testid="viewport-popout-button"
              aria-label="Open active view in separate window"
              onClick={onPopOutActiveTab}
              className="flex h-6 shrink-0 items-center gap-1 whitespace-nowrap rounded border border-kiviBorder/60 bg-kiviElevated px-2 text-xs font-medium text-kiviSecondary transition-colors hover:border-kiviAccent/60 hover:text-kiviInk"
              title="Open current tab (2D / Split 3D / Full 3D) in separate window"
            >
              <ExternalLink className="h-3.5 w-3.5 shrink-0 text-kiviAccent" />
              <span className="hidden sm:inline">Pop Out</span>
            </button>
          )}
          <button
            type="button"
            aria-label="Open engineering toolkit"
            onClick={onOpenToolkit}
            className="flex h-6 shrink-0 items-center gap-1.5 whitespace-nowrap rounded border border-kiviBorder/60 bg-kiviElevated px-2.5 text-xs font-medium text-kiviSecondary transition-colors hover:text-kiviInk"
            title="Fuel, air mass, timing, torque, sensor decode, flash chip layout"
          >
            <Calculator className="h-3.5 w-3.5 shrink-0 text-kiviAccent" />
            <span>Toolkit</span>
          </button>

          {selectedRange && (
            <button
              type="button"
              onClick={onExtractMap}
              className="flex h-6 shrink-0 items-center gap-1.5 whitespace-nowrap rounded border border-kiviAccent/50 bg-kiviAccent/15 px-2.5 text-xs font-medium text-kiviAccent transition-colors hover:bg-kiviAccent/25"
            >
              <PlusCircle className="h-3.5 w-3.5 shrink-0" />
              <span className="font-sans tabular-nums">
                Extract Map (0x{selectedRange.start.toString(16).toUpperCase()}..0x
                {selectedRange.end.toString(16).toUpperCase()})
              </span>
            </button>
          )}
        </div>
      </div>

      <div
        ref={splitContainerRef}
        className={`flex min-h-0 flex-1 overflow-hidden ${
          splitTab ? (isWorkspaceSplitRow ? 'flex-row' : 'flex-col') : 'flex-col'
        }`}
      >
        <div
          data-testid="workspace-primary-pane"
          style={
            splitTab
              ? {
                  flex: `0 0 ${(splitRatio * 100).toFixed(2)}%`,
                }
              : undefined
          }
          className={`flex min-h-0 min-w-0 flex-col gap-3 p-3 md:gap-4 md:p-4 ${
            splitTab ? '' : 'flex-1'
          } ${
            showHexPrimary ||
            effectivePreset === 'full_3d' ||
            effectivePreset === 'split_waveform' ||
            effectivePreset === 'memory_map'
              ? 'overflow-hidden'
              : 'overflow-y-auto'
          }`}
        >
          {showHexPrimary ? (
            <div className="flex flex-1 flex-col overflow-hidden rounded-md border border-kiviBorder/60">
              <HexdumpView
                data={romData}
                romLoaded={romLoaded}
                romSize={romSize}
                romRevision={romRevision}
                activeDocId={activeDocId}
                marks={hexMarks}
                jumpAddress={hexJumpAddress}
                onCreateMapFromHex={onCreateMapFromHex}
                onPatchByte={onPatchByte}
              />
            </div>
          ) : effectivePreset === 'full_waveform' ? (
            <div className="flex min-h-0 flex-1 flex-col">
              <div className="mb-2 flex items-center justify-between">
                <div>
                  <h2 className="flex items-center gap-1.5 text-sm font-semibold text-kiviInk">
                    <Activity className="h-4 w-4 text-kiviAccent" />
                    <span>2D Binary ROM Waveform Explorer</span>
                  </h2>
                  <p className="mt-0.5 text-xs text-kiviMuted [@media(max-height:600px)]:hidden">
                    Overlay marks: Red = Diff regions, Amber = Scanned candidate maps. Click a region
                    to inspect or select.
                  </p>
                </div>
              </div>

              <div className="flex min-h-0 flex-1 flex-col">
                <KiviWaveform
                  data={romData}
                  romSize={romSize}
                  romRevision={romRevision}
                  activeDocId={activeDocId}
                  pitch={waveformPitch}
                  is16Bit={waveformIs16Bit}
                  isBigEndian={waveformIsBigEndian}
                  onPitchChange={setWaveformPitch}
                  onSelectRange={onSelectRange}
                  diffRegions={diffRegions}
                  detectedCandidates={detectedCandidates}
                  onSelectRegion={onJumpToWaveform}
                  height={420}
                  fillHeight
                />
              </div>
            </div>
          ) : effectivePreset === 'memory_map' ? (
            <div className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-md border border-kiviBorder/60 bg-kiviBg">
              <RomMemoryMapView
                romData={romData ?? null}
                romLoaded={romLoaded}
                romSize={romSize}
                activeDocId={activeDocId}
                memoryMap={memoryMap}
                maps={maps}
                onRefreshMemoryMap={() => void refreshSafetyOverview()}
                onJumpToHex={(addr) => onJumpToHex?.(addr)}
                onJumpToWaveform={(s, e) => onJumpToWaveform(s, e)}
                onRunScanner={onRunScanner}
                onSelectMap={onSelectMap}
              />
            </div>
          ) : effectivePreset === 'full_3d' ? (
            selectedMap && activeMatrix ? (
              <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
                <Surface3DView
                  title={`${selectedMap.name} (3D Full)`}
                  tableId={selectedMap.id}
                  tableUniqueId={selectedMap.unique_id ?? null}
                  matrix={activeMatrix}
                  engineeringMatrix={engineeringMatrix}
                  baseMatrix={baseMatrix || undefined}
                  rawMatrix={rawMatrix || undefined}
                  xLabels={xLabels}
                  yLabels={yLabels}
                  xAxisName={xAxisName}
                  yAxisName={yAxisName}
                  unit={selectedMap.scaling.unit || 'raw'}
                  decimals={selectedMap.scaling.decimals ?? 1}
                  selectedRange={tableSelection}
                  onSelectCell={(r, c) => setTableSelection({ minR: r, maxR: r, minC: c, maxC: c })}
                  onChangeMatrix={onChangeMatrix}
                  onPatchCells={onPatchCells}
                  readOnly={Boolean(selectedMap.read_only)}
                  conversionError={matrixConversionError}
                  diagnosticNotice={diagnosticNotice}
                  palette={palette}
                />
              </div>
            ) : (
              <div className="flex flex-1 flex-col items-center justify-center p-8 text-center text-kiviMuted">
                <Box className="mb-2 h-10 w-10 opacity-40" />
                <p className="text-sm font-medium text-kiviSecondary">Select a map to view 3D Mesh</p>
              </div>
            )
          ) : effectivePreset === 'split_3d' ? (
            selectedMap && activeMatrix ? (
              <div
                ref={split3dContainerRef}
                data-testid="split3d-container"
                className={`flex min-w-0 ${
                  isSplit3dRow ? 'min-h-0 flex-1 flex-row overflow-hidden' : 'flex-none flex-col'
                }`}
              >
                <div
                  data-testid="split3d-2d-pane"
                  style={isSplit3dRow ? { flex: `0 0 ${(split3dRatio * 100).toFixed(2)}%` } : undefined}
                  className={`flex min-w-0 flex-col overflow-hidden ${
                    isSplit3dRow ? 'min-h-0' : 'h-[70vh] min-h-[320px] flex-none'
                  }`}
                >
                  <HeatmapTable
                    fillHeight
                    title={`${selectedMap.name} (2D)`}
                    tableId={selectedMap.id}
                    matrix={activeMatrix}
                    engineeringMatrix={engineeringMatrix}
                    baseMatrix={baseMatrix || undefined}
                    rawMatrix={rawMatrix || undefined}
                    dtype={selectedMap.dtype}
                    romSize={effectiveRomSize}
                    readOnly={Boolean(selectedMap.read_only)}
                    fineStep={selectedMap.fine_step ?? null}
                    coarseStep={selectedMap.coarse_step ?? null}
                    mapUniqueId={selectedMap.unique_id ?? null}
                    lookupTable={resolveLookupTableForMap(selectedMap, xdfLookupTables)}
                    disableArbitraryInput={Boolean(selectedMap.disable_arbitrary_input)}
                    cellDisplayMode={displayMode}
                    palette={palette}
                    xLabels={xLabels}
                    yLabels={yLabels}
                    xAxisName={xAxisName}
                    yAxisName={yAxisName}
                    unit={selectedMap.scaling.unit || 'raw'}
                    decimals={selectedMap.scaling.decimals ?? 1}
                    selectedRange={tableSelection}
                    onSelectRange={setTableSelection}
                    onChangeMatrix={onChangeMatrix}
                    onPatchCells={onPatchCells}
                    onPatchRawCells={onPatchRawCells}
                    checksumRom={romData}
                    enableSmoothingPreview
                    interpolationAxes={interpolationAxes}
                    xAxisDef={selectedMap.x_axis ?? null}
                    yAxisDef={selectedMap.y_axis ?? null}
                    onPatchAxis={onPatchAxis}
                    conversionError={matrixConversionError}
                    diagnosticNotice={diagnosticNotice}
                    onCellDisplayModeChange={setDisplayMode}
                    onPaletteChange={setPalette}
                    actionRef={heatmapActionRef}
                    onRevertToOriginal={onRevertToOriginal}
                    onEditMapProperties={onEditMapProperties}
                  />
                </div>
                <SplitResizeHandle
                  orientation={isSplit3dRow ? 'vertical' : 'horizontal'}
                  ariaLabel="Resize 2D table and 3D surface split"
                  testId="resize-handle-split-3d"
                  className={isSplit3dRow ? 'mx-1' : 'my-1'}
                  onDragMove={(clientX, clientY) => {
                    const host = split3dContainerRef.current;
                    if (!host) return;
                    const rect = host.getBoundingClientRect();
                    setSplit3dRatio(
                      computeSplitRatio({
                        pointerPos: isSplit3dRow ? clientX : clientY,
                        containerStart: isSplit3dRow ? rect.left : rect.top,
                        containerSize: isSplit3dRow ? rect.width : rect.height,
                        minRatio: 0.28,
                        maxRatio: 0.72,
                      })
                    );
                  }}
                  onStep={(delta) => {
                    const size = isSplit3dRow
                      ? split3dContainerRef.current?.clientWidth || 960
                      : split3dContainerRef.current?.clientHeight || 640;
                    setSplit3dRatio((r) => Math.max(0.28, Math.min(0.72, r + delta / size)));
                  }}
                  onReset={() => setSplit3dRatio(0.52)}
                />
                <div
                  data-testid="split3d-3d-pane"
                  className={`flex min-w-0 flex-col overflow-hidden ${
                    isSplit3dRow ? 'min-h-0 flex-1' : 'h-[70vh] min-h-[320px] flex-none'
                  }`}
                >
                  <Surface3DView
                    title={`${selectedMap.name} (3D)`}
                    tableId={selectedMap.id}
                    tableUniqueId={selectedMap.unique_id ?? null}
                    matrix={activeMatrix}
                    engineeringMatrix={engineeringMatrix}
                    baseMatrix={baseMatrix || undefined}
                    rawMatrix={rawMatrix || undefined}
                    xLabels={xLabels}
                    yLabels={yLabels}
                    xAxisName={xAxisName}
                    yAxisName={yAxisName}
                    unit={selectedMap.scaling.unit || 'raw'}
                    decimals={selectedMap.scaling.decimals ?? 1}
                    selectedRange={tableSelection}
                    onSelectCell={(r, c) => setTableSelection({ minR: r, maxR: r, minC: c, maxC: c })}
                    onChangeMatrix={onChangeMatrix}
                    onPatchCells={onPatchCells}
                    readOnly={Boolean(selectedMap.read_only)}
                    conversionError={matrixConversionError}
                    diagnosticNotice={null}
                    palette={palette}
                  />
                </div>
              </div>
            ) : (
              <div className="flex flex-1 flex-col items-center justify-center p-8 text-center text-kiviMuted">
                <Columns className="mb-2 h-10 w-10 opacity-40" />
                <p className="text-sm font-medium text-kiviSecondary">
                  Select a table to open Split 3D view
                </p>
              </div>
            )
          ) : effectivePreset === 'split_waveform' ? (
            <div
              ref={splitWaveContainerRef}
              data-testid="splitwave-container"
              className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
            >
              {selectedMap && activeMatrix && (
                <div
                  style={{ flex: `0 0 ${(splitWaveRatio * 100).toFixed(2)}%` }}
                  className="flex min-h-[160px] min-w-0 flex-col overflow-hidden"
                >
                  <HeatmapTable
                    fillHeight
                    title={selectedMap.name}
                    tableId={selectedMap.id}
                    matrix={activeMatrix}
                    engineeringMatrix={engineeringMatrix}
                    baseMatrix={baseMatrix || undefined}
                    rawMatrix={rawMatrix || undefined}
                    dtype={selectedMap.dtype}
                    romSize={effectiveRomSize}
                    readOnly={Boolean(selectedMap.read_only)}
                    fineStep={selectedMap.fine_step ?? null}
                    coarseStep={selectedMap.coarse_step ?? null}
                    mapUniqueId={selectedMap.unique_id ?? null}
                    lookupTable={resolveLookupTableForMap(selectedMap, xdfLookupTables)}
                    disableArbitraryInput={Boolean(selectedMap.disable_arbitrary_input)}
                    cellDisplayMode={displayMode}
                    palette={palette}
                    xLabels={xLabels}
                    yLabels={yLabels}
                    xAxisName={xAxisName}
                    yAxisName={yAxisName}
                    unit={selectedMap.scaling.unit || 'raw'}
                    decimals={selectedMap.scaling.decimals ?? 1}
                    selectedRange={tableSelection}
                    onSelectRange={setTableSelection}
                    onChangeMatrix={onChangeMatrix}
                    onPatchCells={onPatchCells}
                    onPatchRawCells={onPatchRawCells}
                    checksumRom={romData}
                    enableSmoothingPreview
                    interpolationAxes={interpolationAxes}
                    xAxisDef={selectedMap.x_axis ?? null}
                    yAxisDef={selectedMap.y_axis ?? null}
                    onPatchAxis={onPatchAxis}
                    conversionError={matrixConversionError}
                    diagnosticNotice={diagnosticNotice}
                    onCellDisplayModeChange={setDisplayMode}
                    onPaletteChange={setPalette}
                    actionRef={heatmapActionRef}
                    onRevertToOriginal={onRevertToOriginal}
                    onEditMapProperties={onEditMapProperties}
                  />
                </div>
              )}
              {selectedMap && activeMatrix && (
                <SplitResizeHandle
                  orientation="horizontal"
                  ariaLabel="Resize 2D table and waveform split"
                  testId="resize-handle-split-wave"
                  className="my-1"
                  onDragMove={(_clientX, clientY) => {
                    const host = splitWaveContainerRef.current;
                    if (!host) return;
                    const rect = host.getBoundingClientRect();
                    setSplitWaveRatio(
                      computeSplitRatio({
                        pointerPos: clientY,
                        containerStart: rect.top,
                        containerSize: rect.height,
                        minRatio: 0.28,
                        maxRatio: 0.78,
                      })
                    );
                  }}
                  onStep={(delta) => {
                    const h = splitWaveContainerRef.current?.clientHeight || 600;
                    setSplitWaveRatio((r) => Math.max(0.28, Math.min(0.78, r + delta / h)));
                  }}
                  onReset={() => setSplitWaveRatio(0.56)}
                />
              )}
              <div className="flex min-h-[150px] flex-1 flex-col overflow-hidden rounded-md border border-kiviBorder/60 bg-kiviSurface p-2">
                <div className="mb-1.5 flex shrink-0 items-center justify-between px-1">
                  <span className="flex items-center gap-1 text-xs font-medium text-kiviSecondary">
                    <Activity className="h-3.5 w-3.5 text-kiviAccent" />
                    <span>ROM Waveform Profile (Pitch: {waveformPitch})</span>
                  </span>
                </div>
                <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
                  <KiviWaveform
                    data={romData}
                    romSize={romSize}
                    romRevision={romRevision}
                    activeDocId={activeDocId}
                    pitch={waveformPitch}
                    onPitchChange={setWaveformPitch}
                    is16Bit={waveformIs16Bit}
                    isBigEndian={waveformIsBigEndian}
                    height={220}
                    fillHeight
                    diffRegions={diffRegions}
                    detectedCandidates={detectedCandidates}
                    onSelectRange={onSelectRange}
                    onSelectRegion={onJumpToWaveform}
                  />
                </div>
              </div>
            </div>
          ) : (
            <div className="flex min-w-0 flex-1 flex-col gap-4">
              {selectedMap && activeMatrix ? (
                showScalarFlagPrimary ? (
                  <ScalarFlagEditor
                    mapDef={selectedMap}
                    value={
                      engineeringMatrix?.[0]?.[0] ??
                      (matrixConversionError ? Number.NaN : activeMatrix[0]?.[0] ?? 0)
                    }
                    baseValue={baseMatrix?.[0]?.[0] ?? null}
                    rawValue={rawMatrix?.[0]?.[0] ?? null}
                    readOnly={Boolean(selectedMap.read_only)}
                    conversionError={matrixConversionError}
                    diagnosticNotice={diagnosticNotice}
                    fineStep={selectedMap.fine_step ?? null}
                    coarseStep={selectedMap.coarse_step ?? null}
                    lookupTable={resolveLookupTableForMap(selectedMap, xdfLookupTables)}
                    disableArbitraryInput={Boolean(selectedMap.disable_arbitrary_input)}
                    onCommitValue={(nextVal) =>
                      onPatchCells
                        ? onPatchCells([{ row: 0, col: 0, value: nextVal }], `Edit ${selectedMap.name}`)
                        : onChangeMatrix([[nextVal]])
                    }
                    onCommitRawValue={
                      onPatchRawCells
                        ? (nextRaw) =>
                            onPatchRawCells([{ row: 0, col: 0, value: nextRaw }], `Raw edit ${selectedMap.name}`)
                        : undefined
                    }
                    onRevert={
                      onRevertToOriginal
                        ? () => onRevertToOriginal({ minR: 0, maxR: 0, minC: 0, maxC: 0 })
                        : undefined
                    }
                    onEditProperties={onEditMapProperties}
                    onSwitchToGrid={() => setForceGridView(true)}
                  />
                ) : (
                  <div className="flex min-w-0 flex-1 flex-col gap-2">
                    {isScalarOrFlagMap(selectedMap) && (
                      <div className="flex items-center justify-end">
                        <button
                          type="button"
                          onClick={() => setForceGridView(false)}
                          className="inline-flex items-center gap-1.5 rounded border border-kiviBorder bg-kiviSurface px-2.5 py-1 text-[11px] font-medium text-kiviSecondary hover:border-kiviBorderStrong hover:bg-kiviElevated hover:text-kiviInk"
                        >
                          <Sliders className="h-3.5 w-3.5" />
                          <span>Switch to Scalar / Flag View</span>
                        </button>
                      </div>
                    )}
                    <HeatmapTable
                      title={selectedMap.name}
                      tableId={selectedMap.id}
                      matrix={activeMatrix}
                      engineeringMatrix={engineeringMatrix}
                      baseMatrix={baseMatrix || undefined}
                      rawMatrix={rawMatrix || undefined}
                      dtype={selectedMap.dtype}
                      romSize={effectiveRomSize}
                      readOnly={Boolean(selectedMap.read_only)}
                      fineStep={selectedMap.fine_step ?? null}
                      coarseStep={selectedMap.coarse_step ?? null}
                      mapUniqueId={selectedMap.unique_id ?? null}
                      lookupTable={resolveLookupTableForMap(selectedMap, xdfLookupTables)}
                      disableArbitraryInput={Boolean(selectedMap.disable_arbitrary_input)}
                      cellDisplayMode={displayMode}
                      palette={palette}
                      xLabels={xLabels}
                      yLabels={yLabels}
                      xAxisName={xAxisName}
                      yAxisName={yAxisName}
                      unit={selectedMap.scaling.unit || 'raw'}
                      decimals={selectedMap.scaling.decimals ?? 1}
                      selectedRange={tableSelection}
                      onSelectRange={setTableSelection}
                      onChangeMatrix={onChangeMatrix}
                      onPatchCells={onPatchCells}
                      onPatchRawCells={onPatchRawCells}
                      checksumRom={romData}
                      enableSmoothingPreview
                      interpolationAxes={interpolationAxes}
                      xAxisDef={selectedMap.x_axis ?? null}
                      yAxisDef={selectedMap.y_axis ?? null}
                      onPatchAxis={onPatchAxis}
                      conversionError={matrixConversionError}
                      diagnosticNotice={diagnosticNotice}
                      onCellDisplayModeChange={setDisplayMode}
                      onPaletteChange={setPalette}
                      actionRef={heatmapActionRef}
                      onRevertToOriginal={onRevertToOriginal}
                      onEditMapProperties={onEditMapProperties}
                    />
                  </div>
                )
              ) : (
                <div
                  data-testid="workspace-welcome-dropzone"
                  onDragOver={(e) => {
                    if (onSmartDropFiles) {
                      e.preventDefault();
                    }
                  }}
                  onDrop={(e) => {
                    if (onSmartDropFiles && e.dataTransfer?.files?.length) {
                      e.preventDefault();
                      onSmartDropFiles(e.dataTransfer.files);
                    }
                  }}
                  className="flex min-h-0 flex-1 flex-col items-center overflow-y-auto rounded-xl border border-dashed border-kiviBorder/70 bg-kiviSurface/40 p-3 text-center sm:p-8"
                >
                  <div className="my-auto flex w-full flex-col items-center">
                    <div className="mb-2 flex h-10 w-10 items-center justify-center rounded-lg border border-kiviBorder bg-kiviSurface sm:mb-4 sm:h-14 sm:w-14">
                      <Binary className="h-5 w-5 text-kiviAccent sm:h-7 sm:w-7" />
                    </div>
                    <h3 className="mb-1 text-sm font-medium text-kiviInk sm:text-base">
                      {!effectiveRomReady
                        ? 'Open or Drop ECU Files'
                        : maps.length > 0
                          ? 'Select a Calibration Table or Tool Tab'
                          : 'ROM Loaded - Load Definitions or Scan'}
                    </h3>
                    <p className="mb-2 max-w-md text-xs leading-relaxed text-kiviMuted sm:mb-4">
                      {!effectiveRomReady
                        ? 'Open a firmware binary (.bin, .hex, .s19, .vbf, .sgo), definition (.xdf, .a2l, .dam, .kp, .ini, .xml), project (.ols, .kiviproj), or CSV datalog.'
                        : maps.length > 0
                          ? 'Choose a map from Map Explorer, open ROM Memory Map, or switch to Hex or Waveform view.'
                          : 'Import an XDF/A2L/INI definition file for this binary, or run Heuristic Scanner to locate candidate tables.'}
                    </p>
                    {!effectiveRomReady && (
                      <div className="mb-2.5 flex flex-wrap items-center justify-center gap-1.5 font-sans text-[10px] text-kiviSecondary sm:mb-4">
                        <span className="rounded border border-kiviBorder bg-kiviBg px-2 py-0.5">.BIN / .HEX / .S19</span>
                        <span className="rounded border border-kiviBorder bg-kiviBg px-2 py-0.5">.XDF / .A2L / .DAM</span>
                        <span className="rounded border border-kiviBorder bg-kiviBg px-2 py-0.5">.KP / .OLS / .KIVIPROJ</span>
                      </div>
                    )}
                    <div className="flex flex-wrap items-center justify-center gap-1.5 sm:gap-2.5">
                      {onSmartImport && (
                        <button
                          type="button"
                          data-testid="btn-welcome-smart-import"
                          onClick={onSmartImport}
                          className="flex min-h-[36px] cursor-pointer items-center gap-1.5 whitespace-nowrap rounded-md bg-kiviAccent px-2.5 py-1.5 text-[11px] font-semibold text-kiviAccentFg transition-opacity hover:opacity-90 focus-visible:outline-2 focus-visible:outline-kiviAccent sm:min-h-0 sm:px-4 sm:py-2 sm:text-xs"
                        >
                          <Upload className="h-3.5 w-3.5 shrink-0 sm:h-4 sm:w-4" />
                          <span>{effectiveRomReady ? 'Smart Import Files...' : 'Smart Open / Import...'}</span>
                        </button>
                      )}
                      <button
                        type="button"
                        onClick={onRunScanner}
                        disabled={!effectiveRomReady}
                        className="flex min-h-[36px] cursor-pointer items-center gap-1.5 whitespace-nowrap rounded-md border border-kiviBorder bg-kiviSurface px-2.5 py-1.5 text-[11px] font-semibold text-kiviInk transition-colors hover:border-kiviBorderStrong hover:bg-kiviElevated disabled:opacity-40 sm:min-h-0 sm:px-4 sm:py-2 sm:text-xs"
                      >
                        <Search className="h-3.5 w-3.5 shrink-0 sm:h-4 sm:w-4" />
                        <span>Run Heuristic Scanner</span>
                      </button>
                      <button
                        type="button"
                        onClick={() => setLayoutPreset('full_waveform')}
                        className="min-h-[36px] cursor-pointer whitespace-nowrap rounded-md border border-kiviBorder bg-kiviSurface px-2.5 py-1.5 text-[11px] font-semibold text-kiviInk transition-colors hover:bg-kiviElevated sm:min-h-0 sm:px-4 sm:py-2 sm:text-xs"
                      >
                        Open Waveform Explorer
                      </button>
                    </div>
                  </div>
                </div>
              )}
            </div>
          )}
        </div>

        {splitTab && (
          <SplitResizeHandle
            orientation={isWorkspaceSplitRow ? 'vertical' : 'horizontal'}
            ariaLabel="Resize workspace split pane"
            testId="resize-handle-workspace-split"
            onDragMove={(clientX, clientY) => {
              const host = splitContainerRef.current;
              if (!host || !onSplitRatioChange) return;
              const rect = host.getBoundingClientRect();
              onSplitRatioChange(
                computeSplitRatio({
                  pointerPos: isWorkspaceSplitRow ? clientX : clientY,
                  containerStart: isWorkspaceSplitRow ? rect.left : rect.top,
                  containerSize: isWorkspaceSplitRow ? rect.width : rect.height,
                  minRatio: 0.25,
                  maxRatio: 0.75,
                })
              );
            }}
            onStep={(delta) => {
              if (!onSplitRatioChange) return;
              const size = isWorkspaceSplitRow
                ? splitContainerRef.current?.clientWidth || 1000
                : splitContainerRef.current?.clientHeight || 700;
              onSplitRatioChange(splitRatio + delta / size);
            }}
            onReset={() => onSplitRatioChange?.(0.52)}
          />
        )}

        {renderSplitPane()}
      </div>
    </main>
  );
});
