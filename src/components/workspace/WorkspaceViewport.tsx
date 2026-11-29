import React, { useEffect, useRef, useState } from 'react';
import {
  Activity,
  Binary,
  Box,
  Calculator,
  Columns,
  Grid,
  HardDrive,
  PlusCircle,
  Search,
  Sliders,
  Upload,
  X,
} from 'lucide-react';
import type { LayoutPreset } from '../../App';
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
import type { DetectedMapCandidate, DiffRegion } from '../../lib/tauriBridge';
import type { MapDef } from '../../types/kivi';
import type { WorkspaceTab } from '../../stores/useWorkspaceTabsStore';
import { HorizontalScrollStrip } from '../layout/HorizontalScrollStrip';
import { SplitResizeHandle } from '../layout/SplitResizeHandle';
import { computeSplitRatio } from '../layout/resizeModel';
import { WorkspaceTabContent } from './WorkspaceTabContent';
import { RomMemoryMapView } from './RomMemoryMapView';
import { useMapStore } from '../../stores/useMapStore';
import { resolveLookupTableForMap } from '../../lib/xdfParser';

interface WorkspaceViewportProps {
  layoutPreset: LayoutPreset;
  setLayoutPreset: (preset: LayoutPreset) => void;
  maps?: MapDef[];
  selectedMap: MapDef | undefined;
  activeMatrix: number[][] | null;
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
  interpolationAxes: { x: number[] | null; y: number[] | null };
  tableSelection: SelectionRange | null;
  setTableSelection: (range: SelectionRange | null) => void;
  onChangeMatrix: (next: number[][]) => void;
  onPatchCells?: (edits: Array<{ row: number; col: number; value: number }>, label?: string) => void;
  onPatchRawCells?: (edits: Array<{ row: number; col: number; value: number }>, label?: string) => void;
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
  onRevertToOriginal?: (selection?: SelectionRange | null) => void;
  onRevertMapToOriginal?: (mapDef: MapDef, selection?: SelectionRange | null) => void;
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
  const showScalarFlagPrimary = Boolean(
    selectedMap && activeMatrix && isScalarOrFlagMap(selectedMap) && !forceGridView
  );
  const showHexPrimary = activeTab?.kind === 'hex';
  const effectivePreset: LayoutPreset =
    activeTab?.kind === 'waveform'
      ? 'full_waveform'
      : activeTab?.kind === 'memory-map'
        ? 'memory_map'
        : activeTab?.kind === 'map-3d'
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
    const splitTargetMap =
      (splitTab.mapId ? maps.find((m) => m.id === splitTab.mapId) : undefined) ?? selectedMap;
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
              <button
                type="button"
                data-active-preset={effectivePreset === 'standard' && !showHexPrimary ? 'true' : undefined}
                onClick={() => setLayoutPreset('standard')}
                className={`flex h-6 shrink-0 items-center gap-1.5 whitespace-nowrap rounded px-2 font-medium transition-colors md:px-2.5 ${
                  effectivePreset === 'standard' && !showHexPrimary
                    ? 'bg-kiviAccent font-semibold text-kiviAccentFg'
                    : 'text-kiviSecondary hover:text-kiviInk'
                }`}
                title="Standard 2D Table View"
              >
                <Grid className="h-3.5 w-3.5 shrink-0" />
                <span>2D Table</span>
              </button>

              <button
                type="button"
                data-active-preset={effectivePreset === 'split_3d' && !showHexPrimary ? 'true' : undefined}
                onClick={() => setLayoutPreset('split_3d')}
                className={`flex h-6 shrink-0 items-center gap-1.5 whitespace-nowrap rounded px-2 font-medium transition-colors md:px-2.5 ${
                  effectivePreset === 'split_3d' && !showHexPrimary
                    ? 'bg-kiviAccent font-semibold text-kiviAccentFg'
                    : 'text-kiviSecondary hover:text-kiviInk'
                }`}
                title="Side-by-side 2D Table & 3D Surface Mesh [Ctrl+\]"
              >
                <Columns className="h-3.5 w-3.5 shrink-0" />
                <span>Split 3D</span>
              </button>

              <button
                type="button"
                data-active-preset={effectivePreset === 'split_waveform' && !showHexPrimary ? 'true' : undefined}
                onClick={() => setLayoutPreset('split_waveform')}
                className={`flex h-6 shrink-0 items-center gap-1.5 whitespace-nowrap rounded px-2 font-medium transition-colors md:px-2.5 ${
                  effectivePreset === 'split_waveform' && !showHexPrimary
                    ? 'bg-kiviAccent font-semibold text-kiviAccentFg'
                    : 'text-kiviSecondary hover:text-kiviInk'
                }`}
                title="2D Table + ROM Waveform"
              >
                <Activity className="h-3.5 w-3.5 shrink-0" />
                <span>Split Wave</span>
              </button>

              <button
                type="button"
                data-active-preset={effectivePreset === 'full_waveform' && !showHexPrimary ? 'true' : undefined}
                onClick={() => setLayoutPreset('full_waveform')}
                className={`flex h-6 shrink-0 items-center gap-1.5 whitespace-nowrap rounded px-2 font-medium transition-colors md:px-2.5 ${
                  effectivePreset === 'full_waveform' && !showHexPrimary
                    ? 'bg-kiviAccent font-semibold text-kiviAccentFg'
                    : 'text-kiviSecondary hover:text-kiviInk'
                }`}
                title="Full Binary Waveform Inspector"
              >
                <Activity className="h-3.5 w-3.5 shrink-0" />
                <span>Full Waveform</span>
              </button>

              <button
                type="button"
                data-active-preset={effectivePreset === 'full_3d' && !showHexPrimary ? 'true' : undefined}
                onClick={() => setLayoutPreset('full_3d')}
                className={`flex h-6 shrink-0 items-center gap-1.5 whitespace-nowrap rounded px-2 font-medium transition-colors md:px-2.5 ${
                  effectivePreset === 'full_3d' && !showHexPrimary
                    ? 'bg-kiviAccent font-semibold text-kiviAccentFg'
                    : 'text-kiviSecondary hover:text-kiviInk'
                }`}
                title="Full 3D Surface Mesh Viewer"
              >
                <Box className="h-3.5 w-3.5 shrink-0" />
                <span>Full 3D</span>
              </button>

              <button
                type="button"
                data-active-preset={effectivePreset === 'memory_map' && !showHexPrimary ? 'true' : undefined}
                onClick={() => setLayoutPreset('memory_map')}
                className={`flex h-6 shrink-0 items-center gap-1.5 whitespace-nowrap rounded px-2 font-medium transition-colors md:px-2.5 ${
                  effectivePreset === 'memory_map' && !showHexPrimary
                    ? 'bg-kiviAccent font-semibold text-kiviAccentFg'
                    : 'text-kiviSecondary hover:text-kiviInk'
                }`}
                title="Inspect ROM Flash Segments & Unmapped Zones"
              >
                <HardDrive className="h-3.5 w-3.5 shrink-0" />
                <span>Memory Map</span>
              </button>
            </div>
          </HorizontalScrollStrip>

          {selectedMap && (
            <span className="ml-2 hidden shrink-0 whitespace-nowrap text-xs text-kiviMuted 2xl:inline">
              Active: <span className="font-medium text-kiviInk">{selectedMap.name}</span>
            </span>
          )}
        </div>

        <div className="flex shrink-0 items-center gap-1.5 md:gap-2">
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
              <span className="font-mono tabular-nums">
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
              : effectivePreset === 'split_3d'
                ? 'overflow-y-auto xl:overflow-hidden'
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
                  <p className="mt-0.5 text-xs text-kiviMuted">
                    Overlay marks: Red = Diff regions, Amber = Scanned candidate maps. Click a region
                    to inspect or select.
                  </p>
                </div>
              </div>

              <div className="min-h-[340px] flex-1">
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
                  baseMatrix={baseMatrix || undefined}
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
                className={`flex min-h-0 min-w-0 flex-1 ${
                  isSplit3dRow ? 'flex-row overflow-hidden' : 'flex-col overflow-y-auto'
                }`}
              >
                <div
                  data-testid="split3d-2d-pane"
                  style={{
                    flex: `0 0 ${(split3dRatio * 100).toFixed(2)}%`,
                  }}
                  className={`flex min-w-0 flex-col overflow-hidden ${
                    isSplit3dRow ? 'min-h-0' : 'min-h-[220px]'
                  }`}
                >
                  <HeatmapTable
                    fillHeight
                    title={`${selectedMap.name} (2D)`}
                    tableId={selectedMap.id}
                    matrix={activeMatrix}
                    baseMatrix={baseMatrix || undefined}
                    rawMatrix={rawMatrix || undefined}
                    dtype={selectedMap.dtype}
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
                  className={`flex min-w-0 flex-1 flex-col overflow-hidden ${
                    isSplit3dRow ? 'min-h-0' : 'min-h-[220px]'
                  }`}
                >
                  <Surface3DView
                    title={`${selectedMap.name} (3D)`}
                    tableId={selectedMap.id}
                    tableUniqueId={selectedMap.unique_id ?? null}
                    matrix={activeMatrix}
                    baseMatrix={baseMatrix || undefined}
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
                    baseMatrix={baseMatrix || undefined}
                    rawMatrix={rawMatrix || undefined}
                    dtype={selectedMap.dtype}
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
                <div className="min-h-0 flex-1 overflow-auto">
                  <KiviWaveform
                    data={romData}
                    romSize={romSize}
                    romRevision={romRevision}
                    activeDocId={activeDocId}
                    pitch={waveformPitch}
                    is16Bit={waveformIs16Bit}
                    isBigEndian={waveformIsBigEndian}
                    height={220}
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
                    value={activeMatrix[0]?.[0] ?? 0}
                    baseValue={baseMatrix?.[0]?.[0] ?? null}
                    rawValue={rawMatrix?.[0]?.[0] ?? null}
                    readOnly={Boolean(selectedMap.read_only)}
                    fineStep={selectedMap.fine_step ?? null}
                    coarseStep={selectedMap.coarse_step ?? null}
                    lookupTable={resolveLookupTableForMap(selectedMap, xdfLookupTables)}
                    disableArbitraryInput={Boolean(selectedMap.disable_arbitrary_input)}
                    onCommitValue={(nextVal) => {
                      if (onPatchCells) {
                        onPatchCells([{ row: 0, col: 0, value: nextVal }], `Edit ${selectedMap.name}`);
                      } else {
                        onChangeMatrix([[nextVal]]);
                      }
                    }}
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
                          className="inline-flex items-center gap-1.5 rounded border border-kiviAccent/40 bg-kiviAccent/10 px-2.5 py-1 text-[11px] font-medium text-kiviAccent hover:bg-kiviAccent/20"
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
                      baseMatrix={baseMatrix || undefined}
                      rawMatrix={rawMatrix || undefined}
                      dtype={selectedMap.dtype}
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
                  className="flex flex-1 flex-col items-center justify-center rounded-xl border border-dashed border-kiviBorder bg-kiviSurface/40 p-6 sm:p-8 text-center"
                >
                  <div className="mb-4 flex h-14 w-14 items-center justify-center rounded-lg border border-kiviBorder bg-kiviSurface">
                    <Binary className="h-7 w-7 text-kiviAccent" />
                  </div>
                  <h3 className="mb-1 text-base font-medium text-kiviInk">
                    {effectiveRomReady
                      ? 'Select a Calibration Table or Tool Tab'
                      : 'Drop or Smart Open ECU Files'}
                  </h3>
                  <p className="mb-4 max-w-md text-xs leading-relaxed text-kiviMuted">
                    {effectiveRomReady
                      ? 'Pick a mapped table from Explorer, inspect segments in ROM Memory Map, or run Auto-Scan on unmapped areas.'
                      : 'Drop or select any firmware (.bin, .hex, .s19, .vbf, .sgo), definition (.xdf, .a2l, .dam, .kp, .ini, .xml), project (.ols, .kiviproj), or CSV datalog.'}
                  </p>
                  {!effectiveRomReady && (
                    <div className="mb-4 flex flex-wrap items-center justify-center gap-1.5 font-mono text-[10px] text-kiviSecondary">
                      <span className="rounded border border-kiviBorder bg-kiviBg px-2 py-0.5">.BIN / .HEX / .S19</span>
                      <span className="rounded border border-kiviBorder bg-kiviBg px-2 py-0.5">.XDF / .A2L / .DAM</span>
                      <span className="rounded border border-kiviBorder bg-kiviBg px-2 py-0.5">.KP / .OLS / .KIVIPROJ</span>
                    </div>
                  )}
                  <div className="flex flex-wrap items-center justify-center gap-2.5">
                    {onSmartImport && (
                      <button
                        type="button"
                        data-testid="btn-welcome-smart-import"
                        onClick={onSmartImport}
                        className="flex min-h-[44px] cursor-pointer items-center gap-1.5 whitespace-nowrap rounded-md bg-kiviAccent px-4 py-2 text-xs font-semibold text-kiviAccentFg transition-opacity hover:opacity-90 focus-visible:outline-2 focus-visible:outline-kiviAccent sm:min-h-0"
                      >
                        <Upload className="h-4 w-4 shrink-0" />
                        <span>{effectiveRomReady ? 'Smart Import Files...' : 'Smart Open / Import...'}</span>
                      </button>
                    )}
                    <button
                      type="button"
                      onClick={onRunScanner}
                      disabled={!effectiveRomReady}
                      className="flex min-h-[44px] cursor-pointer items-center gap-1.5 whitespace-nowrap rounded-md border border-kiviAccent/50 bg-kiviAccent/15 px-4 py-2 text-xs font-semibold text-kiviAccent transition-colors hover:bg-kiviAccent/25 disabled:opacity-40 sm:min-h-0"
                    >
                      <Search className="h-4 w-4 shrink-0" />
                      <span>Run Heuristic Scanner</span>
                    </button>
                    <button
                      type="button"
                      onClick={() => setLayoutPreset('full_waveform')}
                      className="min-h-[44px] cursor-pointer whitespace-nowrap rounded-md border border-kiviBorder bg-kiviSurface px-4 py-2 text-xs font-semibold text-kiviInk transition-colors hover:bg-kiviElevated sm:min-h-0"
                    >
                      Open Waveform Explorer
                    </button>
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
