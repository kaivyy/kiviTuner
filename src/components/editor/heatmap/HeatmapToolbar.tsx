import React from 'react';
import {
  Plus,
  Minus,
  Percent,
  Copy,
  ClipboardPaste,
  ClipboardList,
  Grid,
  ArrowLeftRight,
  ArrowUpDown,
  ArrowDownUp,
  FlipHorizontal,
  FlipVertical,
  SlidersHorizontal,
  Lock,
  RotateCcw,
  Settings2,
  LineChart,
  Footprints,
  Ruler,
  Spline,
} from 'lucide-react';
import type { CellDisplayMode, TablePalette } from '../HeatmapTable';
import { formatShortcutCombo } from '../../../lib/keyboardPlatform';
import {
  TELEMETRY_Z_CHANNELS,
  type HistogramOverlayMode,
  type TelemetryZChannel,
} from '../../../lib/telemetryHistogram';
import { HorizontalScrollStrip } from '../../layout/HorizontalScrollStrip';
import { useMapStore } from '../../../stores/useMapStore';

export interface HeatmapToolbarProps {
  title: string;
  tableId?: string;
  unit: string;
  numRows: number;
  numCols: number;
  readOnly?: boolean;
  conversionError?: string | null;
  coupledCount?: number;
  syncPeerCount?: number;
  lookupTitle?: string | null;
  histogramMode?: HistogramOverlayMode;
  histogramChannel?: TelemetryZChannel;
  histogramTotalSamples?: number;
  onChangeHistogramMode?: (mode: HistogramOverlayMode) => void;
  onChangeHistogramChannel?: (channel: TelemetryZChannel) => void;
  onClearHistogram?: () => void;
  stepSize: number;
  stepMode?: 'eng' | 'lsb';
  canUseLsbStep?: boolean;
  engStepPresets?: number[];
  lsbStepPresets?: number[];
  onToggleStepMode?: () => void;
  onChangeStepSize?: (step: number) => void;
  displayMode: CellDisplayMode;
  palette: TablePalette;
  hasBaseMatrix?: boolean;
  is1D?: boolean;
  canEditAxes?: boolean;
  onOpenAxisRescale?: () => void;
  viewTransposed?: boolean;
  onToggleViewTranspose?: () => void;
  canTransposeSelection?: boolean;
  showSliceChart?: boolean;
  onToggleSliceChart?: () => void;
  hitTraceEnabled?: boolean;
  hitTotalCount?: number;
  onToggleHitTrace?: () => void;
  onResetHitTrace?: () => void;
  onStepAdjust: (direction: 1 | -1, multiplier?: number) => void;
  onInterpolate2D: () => void;
  onInterpolateHorizontal: () => void;
  onInterpolateVertical: () => void;
  onInterpolateOuter?: (mode: 'Linear' | 'CubicCatmullRom') => void;
  onSmooth3x3: () => void;
  onFlipH?: () => void;
  onFlipV?: () => void;
  onMirrorLR?: () => void;
  onTransposeSelection?: () => void;
  onOpenPercentModal: () => void;
  onRevertToOriginal?: () => void;
  onEditMapProperties?: () => void;
  onCopyTSV: () => void;
  onPasteTSV: () => void;
  onOpenPasteSpecial: () => void;
  onChangeDisplayMode: (mode: CellDisplayMode) => void;
  onChangePalette: (palette: TablePalette) => void;
}

export const HeatmapToolbar: React.FC<HeatmapToolbarProps> = React.memo(({
  title,
  tableId,
  unit,
  numRows,
  numCols,
  readOnly = false,
  conversionError = null,
  coupledCount = 0,
  syncPeerCount = 0,
  lookupTitle = null,
  histogramMode = 'off',
  histogramChannel = 'afr',
  histogramTotalSamples = 0,
  onChangeHistogramMode,
  onChangeHistogramChannel,
  onClearHistogram,
  stepSize,
  stepMode = 'eng',
  canUseLsbStep = false,
  engStepPresets = [0.1, 0.25, 0.5, 1, 2, 5, 10],
  lsbStepPresets = [1, 2, 5, 10],
  onToggleStepMode,
  onChangeStepSize,
  displayMode,
  palette,
  hasBaseMatrix = false,
  is1D = false,
  canEditAxes = false,
  onOpenAxisRescale,
  viewTransposed = false,
  onToggleViewTranspose,
  canTransposeSelection = false,
  showSliceChart = false,
  onToggleSliceChart,
  hitTraceEnabled = false,
  hitTotalCount = 0,
  onToggleHitTrace,
  onResetHitTrace,
  onStepAdjust,
  onInterpolate2D,
  onInterpolateHorizontal,
  onInterpolateVertical,
  onInterpolateOuter,
  onSmooth3x3,
  onFlipH,
  onFlipV,
  onMirrorLR,
  onTransposeSelection,
  onOpenPercentModal,
  onRevertToOriginal,
  onEditMapProperties,
  onCopyTSV,
  onPasteTSV,
  onOpenPasteSpecial,
  onChangeDisplayMode,
  onChangePalette,
}) => {
  const verificationVerdict = useMapStore((s) => s.verificationVerdict);
  const selectedMapId = useMapStore((s) => s.selectedMapId);
  const effectiveTableId = tableId ?? selectedMapId;
  const tableVerifyDiag = effectiveTableId
    ? verificationVerdict?.per_table.find((d) => d.id === effectiveTableId) ?? null
    : null;
  const verifyPill = tableVerifyDiag
    ? tableVerifyDiag.status === 'smooth'
      ? {
          label: 'Verified',
          tone: 'border-kiviGreen/40 bg-kiviGreen/10 text-kiviGreen',
        }
      : tableVerifyDiag.status === 'flat_constant'
        ? {
            label: 'Flat Table',
            tone: 'border-kiviWarn/40 bg-kiviWarn/10 text-kiviWarn',
          }
        : tableVerifyDiag.status === 'axis_invalid'
          ? {
              label: 'Axis Warning',
              tone: 'border-kiviWarn/40 bg-kiviWarn/10 text-kiviWarn',
            }
          : {
              label: 'Check Offset',
              tone: 'border-kiviRed/40 bg-kiviRed/10 text-kiviRed',
            }
    : null;
  const engDisabled = Boolean(readOnly || conversionError);
  const stepDisabled = Boolean(readOnly || (conversionError && !(stepMode === 'lsb' && canUseLsbStep)));
  const activePresets = stepMode === 'lsb' ? lsbStepPresets : engStepPresets;
  const presetsWithCurrent = activePresets.includes(stepSize)
    ? activePresets
    : [stepSize, ...activePresets].sort((a, b) => a - b);
  return (
  <div
    data-testid="heatmap-toolbar-card"
    className="flex shrink-0 flex-col border-b border-kiviBorder/60 bg-kiviElevated/45"
  >
    <div className="flex h-10 shrink-0 flex-nowrap items-center justify-between gap-2 px-3">
      <div className="flex min-w-0 flex-1 items-center gap-2">
        <Grid className="h-4 w-4 shrink-0 text-kiviAccent" />
        <h3 className="truncate text-sm font-semibold text-kiviInk" title={title}>
          {title}
        </h3>
      </div>
      <div className="flex shrink-0 items-center gap-1.5">
        {readOnly && (
          <span
            data-testid="toolbar-readonly-badge"
            title="Parameter marked Read-Only by definition (baseflags 0x02)"
            className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap rounded-md border border-kiviWarn/50 bg-kiviWarn/15 px-2 py-0.5 font-sans text-[10px] font-semibold text-kiviWarn"
          >
            <Lock className="h-2.5 w-2.5 shrink-0" />
            <span>Read-Only</span>
          </span>
        )}
        {lookupTitle && (
          <span
            data-testid="toolbar-lookup-badge"
            title={`Value lookup table: ${lookupTitle}`}
            className="hidden sm:inline-flex shrink-0 whitespace-nowrap rounded-md border border-kiviBorder/70 bg-kiviBg px-2 py-0.5 font-sans text-[10px] text-kiviSecondary"
          >
            Lookup: {lookupTitle}
          </span>
        )}
        {verifyPill && tableVerifyDiag && (
          <span
            data-testid="toolbar-verify-badge"
            title={tableVerifyDiag.reason}
            className={`shrink-0 whitespace-nowrap rounded-md border px-2 py-0.5 font-sans text-[10px] font-semibold ${verifyPill.tone}`}
          >
            {verifyPill.label}
          </span>
        )}
        {syncPeerCount > 0 && (
          <span
            data-testid="toolbar-sync-badge"
            title={`Auto-synced with ${syncPeerCount} group peer(s)`}
            className="shrink-0 whitespace-nowrap rounded-md border border-kiviAccent/30 bg-kiviAccent/12 px-2 py-0.5 font-sans text-[10px] font-semibold text-kiviAccent"
          >
            Sync: {syncPeerCount}
          </span>
        )}
        {coupledCount > 0 && (
          <span
            data-testid="toolbar-coupled-badge"
            title={`Linked to ${coupledCount} parallel map(s)`}
            className="shrink-0 whitespace-nowrap rounded-md border border-kiviAccent/30 bg-kiviAccent/12 px-2 py-0.5 font-sans text-[10px] font-semibold text-kiviAccent"
          >
            Linked: {coupledCount}
          </span>
        )}
        <span className="shrink-0 whitespace-nowrap rounded-md border border-kiviBorder/60 bg-kiviBg px-2 py-0.5 font-sans text-[11px] text-kiviSecondary">
          {unit}
        </span>
        <span className="shrink-0 whitespace-nowrap text-xs text-kiviMuted tabular-nums">
          {numRows} &times; {numCols}
        </span>
      </div>
    </div>

    <HorizontalScrollStrip
      ariaLabel="Table editing tools"
      stripTestId="heatmap-toolbar-strip"
      depKey={`${displayMode}:${palette}:${hitTraceEnabled}:${hitTotalCount}:${showSliceChart}:${is1D}:${stepSize}:${stepMode}:${viewTransposed}:${canEditAxes}:${coupledCount}:${syncPeerCount}:${readOnly}:${Boolean(conversionError)}:${histogramMode}:${histogramChannel}:${histogramTotalSamples}`}
      className="min-h-[44px] border-t border-kiviBorder/40 px-2.5 py-1.5"
      stripClassName="gap-1.5 text-xs"
      arrowSize="xs"
      scrollLeftLabel="Scroll table tools left"
      scrollRightLabel="Scroll table tools right"
    >
      <div className="flex h-7 shrink-0 items-center gap-0.5 rounded-lg border border-kiviBorder/60 bg-kiviSurface p-0.5">
        <button
          type="button"
          data-testid="btn-step-inc"
          disabled={stepDisabled}
          onClick={() => onStepAdjust(1, 1)}
          title="Increment selection (+ / =, PageUp for 10x)"
          className="flex h-6 shrink-0 items-center gap-1 whitespace-nowrap rounded-md px-2 text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk disabled:opacity-40 transition-colors"
        >
          <Plus className="h-3.5 w-3.5 shrink-0 text-kiviGreen" />
          <span>+{stepSize}{stepMode === 'lsb' ? 'L' : ''}</span>
        </button>
        <button
          type="button"
          data-testid="btn-step-dec"
          disabled={stepDisabled}
          onClick={() => onStepAdjust(-1, 1)}
          title="Decrement selection (-, PageDown for 10x)"
          className="flex h-6 shrink-0 items-center gap-1 whitespace-nowrap rounded-md px-2 text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk disabled:opacity-40 transition-colors"
        >
          <Minus className="h-3.5 w-3.5 shrink-0 text-kiviRed" />
          <span>-{stepSize}{stepMode === 'lsb' ? 'L' : ''}</span>
        </button>
        {onChangeStepSize && (
          <select
            aria-label="Step size"
            data-testid="step-size-select"
            value={stepSize}
            onChange={(e) => onChangeStepSize(Number.parseFloat(e.target.value))}
            className="h-6 min-w-[46px] cursor-pointer rounded bg-kiviBg px-1.5 font-sans text-[10px] text-kiviInk tabular-nums focus-visible:outline-2 focus-visible:outline-kiviAccent"
            title="Configure step increment size"
          >
            {presetsWithCurrent.map((v) => (
              <option key={v} value={v} className="bg-kiviSurface text-kiviInk">
                {v}
              </option>
            ))}
          </select>
        )}
        {onToggleStepMode && (
          <button
            type="button"
            data-testid="btn-step-lsb"
            disabled={!canUseLsbStep && stepMode !== 'lsb'}
            aria-pressed={stepMode === 'lsb'}
            onClick={onToggleStepMode}
            title={
              canUseLsbStep
                ? 'Toggle 1-LSB raw ROM count stepping'
                : 'Raw 1-LSB stepping requires an integer table baseline'
            }
            className={`h-6 shrink-0 whitespace-nowrap rounded-md px-1.5 font-sans text-[10px] font-semibold transition-colors disabled:opacity-40 ${
              stepMode === 'lsb'
                ? 'bg-kiviAccent text-kiviAccentFg'
                : 'text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk'
            }`}
          >
            LSB
          </button>
        )}
      </div>

      <div className="flex h-7 shrink-0 items-center rounded-lg border border-kiviBorder/60 bg-kiviSurface p-0.5">
        <button
          type="button"
          disabled={engDisabled}
          onClick={onInterpolate2D}
          title="2D Bilinear Interpolate selection corners [I]"
          className="flex h-6 shrink-0 items-center gap-1 whitespace-nowrap rounded-md px-2 text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk disabled:opacity-40 transition-colors"
        >
          <Grid className="h-3.5 w-3.5 shrink-0 text-kiviAccent" />
          <span>Bilinear (I)</span>
        </button>
        <button
          type="button"
          disabled={engDisabled}
          onClick={onInterpolateHorizontal}
          title="Horizontal Interpolate row endpoints [H]"
          className="flex h-6 shrink-0 items-center gap-1 whitespace-nowrap rounded-md px-2 text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk disabled:opacity-40 transition-colors"
        >
          <ArrowLeftRight className="h-3.5 w-3.5 shrink-0 text-kiviAccent" />
          <span>H</span>
        </button>
        <button
          type="button"
          disabled={engDisabled}
          onClick={onInterpolateVertical}
          title="Vertical Interpolate column endpoints [V]"
          className="flex h-6 shrink-0 items-center gap-1 whitespace-nowrap rounded-md px-2 text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk disabled:opacity-40 transition-colors"
        >
          <ArrowUpDown className="h-3.5 w-3.5 shrink-0 text-kiviAccent" />
          <span>V</span>
        </button>
        {onInterpolateOuter && (
          <>
            <button
              type="button"
              disabled={engDisabled}
              data-testid="btn-interp-outer"
              onClick={() => onInterpolateOuter('Linear')}
              title="Interpolate from surrounding outer border neighbors [O]"
              className="flex h-6 shrink-0 items-center gap-1 whitespace-nowrap rounded-md px-1.5 text-[11px] text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk disabled:opacity-40 transition-colors"
            >
              <span>Outer (O)</span>
            </button>
            <button
              type="button"
              disabled={engDisabled}
              data-testid="btn-interp-cubic"
              onClick={() => onInterpolateOuter('CubicCatmullRom')}
              title="Cubic Catmull-Rom spline from surrounding border neighbors [C]"
              className="flex h-6 shrink-0 items-center gap-1 whitespace-nowrap rounded-md px-1.5 text-[11px] text-kiviAccent hover:bg-kiviElevated hover:text-kiviInk disabled:opacity-40 transition-colors"
            >
              <Spline className="h-3 w-3 shrink-0" />
              <span>Cubic (C)</span>
            </button>
          </>
        )}
        <button
          type="button"
          disabled={engDisabled}
          onClick={onSmooth3x3}
          title="Smooth 3x3 Gaussian filter [S]"
          className="flex h-6 shrink-0 items-center gap-1 whitespace-nowrap rounded-md px-2 text-kiviWarn hover:bg-kiviElevated hover:text-kiviInk disabled:opacity-40 transition-colors"
        >
          <SlidersHorizontal className="h-3.5 w-3.5 shrink-0 text-kiviWarn" />
          <span>Smooth 3x3 (S)</span>
        </button>
      </div>

      {(onFlipH || onFlipV || onMirrorLR || onTransposeSelection || onToggleViewTranspose) && (
        <div className="flex h-7 shrink-0 items-center rounded-lg border border-kiviBorder/60 bg-kiviSurface p-0.5">
          {onFlipH && (
            <button
              type="button"
              disabled={engDisabled}
              data-testid="btn-flip-h"
              onClick={onFlipH}
              title="Flip selection horizontally"
              className="flex h-6 shrink-0 items-center gap-1 whitespace-nowrap rounded-md px-1.5 text-[11px] text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk disabled:opacity-40 transition-colors"
            >
              <FlipHorizontal className="h-3.5 w-3.5 shrink-0" />
              <span>Flip H</span>
            </button>
          )}
          {onFlipV && (
            <button
              type="button"
              disabled={engDisabled}
              data-testid="btn-flip-v"
              onClick={onFlipV}
              title="Flip selection vertically"
              className="flex h-6 shrink-0 items-center gap-1 whitespace-nowrap rounded-md px-1.5 text-[11px] text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk disabled:opacity-40 transition-colors"
            >
              <FlipVertical className="h-3.5 w-3.5 shrink-0" />
              <span>Flip V</span>
            </button>
          )}
          {onMirrorLR && (
            <button
              type="button"
              disabled={engDisabled}
              data-testid="btn-mirror-lr"
              onClick={onMirrorLR}
              title="Mirror left half of selection onto right half"
              className="flex h-6 shrink-0 items-center whitespace-nowrap rounded-md px-1.5 text-[11px] text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk disabled:opacity-40 transition-colors"
            >
              <span>Mirror</span>
            </button>
          )}
          {onTransposeSelection && (
            <button
              type="button"
              data-testid="btn-transpose-sel"
              disabled={engDisabled || !canTransposeSelection}
              onClick={onTransposeSelection}
              title="Transpose square sub-selection in place"
              className="flex h-6 shrink-0 items-center whitespace-nowrap rounded-md px-1.5 text-[11px] text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk disabled:opacity-40 transition-colors"
            >
              <span>Transpose</span>
            </button>
          )}
          {onToggleViewTranspose && (
            <button
              type="button"
              data-testid="btn-swap-xy"
              aria-pressed={viewTransposed}
              onClick={onToggleViewTranspose}
              title="Swap X and Y display orientation"
              className={`flex h-6 shrink-0 items-center gap-1 whitespace-nowrap rounded-md px-1.5 text-[11px] transition-colors ${
                viewTransposed
                  ? 'bg-kiviAccent/20 text-kiviAccent font-semibold'
                  : 'text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk'
              }`}
            >
              <ArrowDownUp className="h-3 w-3 shrink-0" />
              <span>Swap X/Y</span>
            </button>
          )}
        </div>
      )}

      {canEditAxes && onOpenAxisRescale && (
        <button
          type="button"
          disabled={readOnly}
          data-testid="btn-rescale-axis"
          onClick={onOpenAxisRescale}
          title="Edit ROM-backed axis breakpoints and resample Z table values"
          className="flex h-7 shrink-0 items-center gap-1 whitespace-nowrap rounded-lg border border-kiviBorder/60 bg-kiviSurface px-2.5 text-kiviAccent hover:bg-kiviElevated disabled:opacity-40 transition-colors"
        >
          <Ruler className="h-3.5 w-3.5 shrink-0" />
          <span>Rescale Axis</span>
        </button>
      )}

      <button
        type="button"
        disabled={engDisabled}
        onClick={onOpenPercentModal}
        title="Adjust selection by percentage [P or %]"
        className="flex h-7 shrink-0 items-center gap-1 whitespace-nowrap rounded-lg border border-kiviBorder/60 bg-kiviSurface px-2.5 text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk disabled:opacity-40 transition-colors"
      >
        <Percent className="h-3.5 w-3.5 shrink-0 text-kiviWarn" />
        <span>% Adjust</span>
      </button>

      <div className="flex h-7 shrink-0 items-center rounded-lg border border-kiviBorder/60 bg-kiviSurface p-0.5">
        <button
          type="button"
          aria-label="Copy selection as TSV"
          onClick={onCopyTSV}
          title={`Copy selection as TSV [${formatShortcutCombo('Ctrl+C')}]`}
          className="flex h-6 shrink-0 items-center rounded-md px-1.5 text-kiviSecondary transition-colors hover:bg-kiviElevated hover:text-kiviInk"
        >
          <Copy className="h-3.5 w-3.5" />
        </button>
        <button
          type="button"
          aria-label="Paste TSV"
          disabled={engDisabled}
          onClick={onPasteTSV}
          title={`Paste TSV [${formatShortcutCombo('Ctrl+V')}]`}
          className="flex h-6 shrink-0 items-center rounded-md px-1.5 text-kiviSecondary transition-colors hover:bg-kiviElevated hover:text-kiviInk disabled:opacity-40"
        >
          <ClipboardPaste className="h-3.5 w-3.5" />
        </button>
        <button
          type="button"
          disabled={engDisabled}
          onClick={onOpenPasteSpecial}
          title={`Paste Special (Add / Multiply) [${formatShortcutCombo('Ctrl+Shift+V')}]`}
          className="flex h-6 shrink-0 items-center gap-1 whitespace-nowrap rounded-md px-1.5 text-[11px] text-kiviAccent transition-colors hover:bg-kiviElevated hover:text-kiviInk disabled:opacity-40"
        >
          <ClipboardList className="h-3.5 w-3.5 shrink-0" />
          <span>Special</span>
        </button>
      </div>

      {(onRevertToOriginal || onEditMapProperties || (!is1D && onToggleSliceChart)) && (
        <div className="flex h-7 shrink-0 items-center rounded-lg border border-kiviBorder/60 bg-kiviSurface p-0.5">
          {!is1D && onToggleSliceChart && (
            <button
              type="button"
              aria-label="Toggle 2D Row Slice Profile Chart"
              aria-pressed={showSliceChart}
              onClick={onToggleSliceChart}
              title="Toggle 2D Row Slice Profile Chart"
              className={`flex h-6 shrink-0 items-center rounded-md px-1.5 transition-colors ${
                showSliceChart
                  ? 'bg-kiviAccent/20 text-kiviAccent'
                  : 'text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk'
              }`}
            >
              <LineChart className="h-3.5 w-3.5" />
            </button>
          )}
          {onToggleHitTrace && (
            <>
              <button
                type="button"
                aria-pressed={hitTraceEnabled}
                onClick={onToggleHitTrace}
                title="Toggle live cell hit-trace dwell overlay"
                className={`flex h-6 shrink-0 items-center gap-1 whitespace-nowrap rounded-md px-1.5 text-[11px] transition-colors ${
                  hitTraceEnabled
                    ? 'bg-kiviAccent/10 text-kiviAccent dark:bg-kiviAccent/20'
                    : 'text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk'
                }`}
              >
                <Footprints className="h-3.5 w-3.5 shrink-0" />
                <span>Hit Trail</span>
                {hitTotalCount > 0 && (
                  <span className="font-sans text-[10px] tabular-nums">({hitTotalCount})</span>
                )}
              </button>
              {hitTotalCount > 0 && onResetHitTrace && (
                <button
                  type="button"
                  onClick={onResetHitTrace}
                  title="Clear live hit counts"
                  className="flex h-6 shrink-0 items-center whitespace-nowrap rounded-md px-1.5 text-[10px] text-kiviMuted hover:bg-kiviElevated hover:text-kiviInk transition-colors"
                >
                  Clear Hits
                </button>
              )}
            </>
          )}
          {onRevertToOriginal && (
            <button
              type="button"
              disabled={readOnly || !hasBaseMatrix}
              onClick={onRevertToOriginal}
              title="Revert selected cells to stock baseline [Backspace]"
              className="flex h-6 shrink-0 items-center gap-1 whitespace-nowrap rounded-md px-1.5 text-[11px] text-kiviWarn transition-colors hover:bg-kiviElevated disabled:opacity-40"
            >
              <RotateCcw className="h-3.5 w-3.5 shrink-0" />
              <span>Revert</span>
            </button>
          )}
          {onEditMapProperties && (
            <button
              type="button"
              onClick={onEditMapProperties}
              title="Edit Map Definition Properties"
              className="flex h-6 shrink-0 items-center gap-1 whitespace-nowrap rounded-md px-1.5 text-[11px] text-kiviSecondary transition-colors hover:bg-kiviElevated hover:text-kiviInk"
            >
              <Settings2 className="h-3.5 w-3.5 shrink-0" />
              <span>Props</span>
            </button>
          )}
        </div>
      )}

      <select
        aria-label="Cell Display Mode"
        value={displayMode}
        onChange={(e) => onChangeDisplayMode(e.target.value as CellDisplayMode)}
        className="h-7 cursor-pointer shrink-0 whitespace-nowrap rounded-lg border border-kiviBorder/70 bg-kiviSurface px-2 text-[11px] text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent"
        title="Cell Display Mode"
      >
        <option value="engineering">Engineering</option>
        <option value="raw_hex">Raw Hex</option>
        <option value="raw_dec">Raw Dec</option>
        <option value="delta">Delta vs Base</option>
        <option value="percent_delta">% Delta</option>
      </select>

      <select
        aria-label="Heatmap Palette"
        value={palette}
        onChange={(e) => onChangePalette(e.target.value as TablePalette)}
        className="h-7 cursor-pointer shrink-0 whitespace-nowrap rounded-lg border border-kiviBorder/70 bg-kiviSurface px-2 text-[11px] text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent"
        title="Heatmap Palette"
      >
        <option value="classic">Classic</option>
        <option value="thermal">Thermal</option>
        <option value="spectrum">Spectrum</option>
        <option value="monochrome">Monochrome</option>
      </select>

      {onChangeHistogramMode && (
        <div className="flex h-7 shrink-0 items-center gap-1 rounded-lg border border-kiviBorder/70 bg-kiviSurface px-1">
          <select
            aria-label="Telemetry Histogram Overlay Mode"
            data-testid="select-histogram-mode"
            value={histogramMode}
            onChange={(e) => onChangeHistogramMode(e.target.value as HistogramOverlayMode)}
            title="Z-Channel Telemetry Histogram Overlay"
            className="h-6 cursor-pointer bg-transparent px-1 text-[11px] text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent"
          >
            <option value="off">Hist: Off</option>
            <option value="mean">Hist: Mean</option>
            <option value="min">Hist: Min</option>
            <option value="max">Hist: Max</option>
            <option value="delta">Hist: Delta</option>
            <option value="count">Hist: Count</option>
          </select>
          {histogramMode !== 'off' && onChangeHistogramChannel && (
            <select
              aria-label="Telemetry Histogram Z Channel"
              data-testid="select-histogram-channel"
              value={histogramChannel}
              onChange={(e) => onChangeHistogramChannel(e.target.value as TelemetryZChannel)}
              title="Telemetry Channel for Z Histogram"
              className="h-6 cursor-pointer border-l border-kiviBorder/60 bg-transparent pl-1 text-[11px] text-kiviAccent focus-visible:outline-2 focus-visible:outline-kiviAccent"
            >
              {TELEMETRY_Z_CHANNELS.map((ch) => (
                <option key={ch.id} value={ch.id}>
                  {ch.label}
                </option>
              ))}
            </select>
          )}
          {histogramMode !== 'off' && histogramTotalSamples > 0 && onClearHistogram && (
            <button
              type="button"
              onClick={onClearHistogram}
              title={`Clear ${histogramTotalSamples} histogram sample(s)`}
              className="h-5 rounded px-1 text-[10px] text-kiviMuted hover:bg-kiviElevated hover:text-kiviInk"
            >
              Clear
            </button>
          )}
        </div>
      )}
    </HorizontalScrollStrip>
  </div>
  );
});
HeatmapToolbar.displayName = 'HeatmapToolbar';
