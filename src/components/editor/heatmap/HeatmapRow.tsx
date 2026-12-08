import React from 'react';
import type { DType } from '../../../types/kivi';
import { getPaletteStops, resolveHeatmapCellStyle, type ColorPalette } from '../../../lib/colorRamp';
import { getHeatmapCellCrosshairState } from '../../../lib/crosshairModel';
import { getCellHitVisual, type HitTracerState } from '../../../lib/hitTracerModel';
import {
  formatHistogramOverlayValue,
  type HistogramOverlayMode,
  type ZHistogramCellStats,
} from '../../../lib/telemetryHistogram';
import { formatHeatmapCellValue } from './heatmapClipboard';
import { areHeatmapRowCallbacksEqual } from './heatmapEditorModel';
import type { CellDisplayMode, SelectionRange } from '../HeatmapTable';

export interface HeatmapRowProps {
  row: number[];
  engRow?: Array<number | null>;
  baseRow?: number[];
  rawRow?: number[];
  previewRow?: number[];
  histogramRow?: Array<ZHistogramCellStats | null>;
  histogramMode?: HistogramOverlayMode;
  dtype?: DType;
  rIdx: number;
  yLabel: string | number;
  yAxisName: string;
  isRowInSelection: boolean;
  selectionMinC: number | null;
  selectionMaxC: number | null;
  anchorCol: number | null;
  editingCol: number | null;
  editingValue: string;
  correlatedCol: number | null;
  hitTraceEnabled?: boolean;
  hitTracer?: HitTracerState;
  toCanon?: (dr: number, dc: number) => { r: number; c: number };
  minVal: number;
  maxVal: number;
  palette: ColorPalette;
  displayMode: CellDisplayMode;
  decimals: number;
  readOnly: boolean;
  onRowHeaderClick: (rIdx: number) => void;
  onCellMouseDown: (rIdx: number, cIdx: number, e: React.MouseEvent) => void;
  onCellMouseEnter: (rIdx: number, cIdx: number) => void;
  onStartEdit: (rIdx: number, cIdx: number, val: number) => void;
  onChangeEditingValue: (value: string) => void;
  onCommitEdit: () => void;
  canEditYHeader?: boolean;
  editingYHeader?: boolean;
  editingYHeaderValue?: string;
  onStartEditYHeader?: (rIdx: number, currentLabel: string | number) => void;
  onChangeYHeaderValue?: (value: string) => void;
  onCommitYHeader?: () => void;
  onCancelYHeader?: () => void;
  virtualizeCols?: boolean;
  virtualStartCol?: number;
  virtualEndCol?: number;
}

const ROW_HEIGHT_PX = 28;

const HeatmapRowComponent: React.FC<HeatmapRowProps> = ({
  row,
  engRow,
  baseRow,
  rawRow,
  previewRow,
  histogramRow,
  histogramMode = 'off',
  dtype,
  rIdx,
  yLabel,
  yAxisName,
  isRowInSelection,
  selectionMinC,
  selectionMaxC,
  anchorCol,
  editingCol,
  editingValue,
  correlatedCol,
  hitTraceEnabled = false,
  hitTracer,
  toCanon,
  minVal,
  maxVal,
  palette,
  displayMode,
  decimals,
  readOnly,
  onRowHeaderClick,
  onCellMouseDown,
  onCellMouseEnter,
  onStartEdit,
  onChangeEditingValue,
  onCommitEdit,
  canEditYHeader = false,
  editingYHeader = false,
  editingYHeaderValue = '',
  onStartEditYHeader,
  onChangeYHeaderValue,
  onCommitYHeader,
  onCancelYHeader,
  virtualizeCols = false,
  virtualStartCol = 0,
  virtualEndCol,
}) => {
  const paletteStops = getPaletteStops(palette);
  const startCol = virtualizeCols ? Math.max(0, virtualStartCol) : 0;
  const endCol = virtualizeCols
    ? Math.min(row.length - 1, virtualEndCol ?? row.length - 1)
    : row.length - 1;
  const rowCorrelatedCoord =
    correlatedCol !== null ? { r: rIdx, c: correlatedCol } : null;

  const isFullRowSelected =
    isRowInSelection &&
    selectionMinC === 0 &&
    selectionMaxC === row.length - 1 &&
    row.length > 1;

  return (
    <tr style={{ height: `${ROW_HEIGHT_PX}px` }}>
      <th
        onClick={() => {
          if (!editingYHeader) onRowHeaderClick(rIdx);
        }}
        onDoubleClick={() => {
          if (canEditYHeader && onStartEditYHeader) {
            onStartEditYHeader(rIdx, yLabel);
          }
        }}
        title={
          canEditYHeader
            ? `Row ${rIdx} (${yAxisName}): Click select row, Double-Click edit ROM axis`
            : `Row ${rIdx} (${yAxisName}): Click to select row`
        }
        className={`sticky left-0 z-20 min-w-[68px] whitespace-nowrap border border-kiviBorder px-2.5 py-1 cursor-pointer text-right tabular-nums transition-colors ${
          isFullRowSelected
            ? 'bg-kiviAccent/20 text-kiviAccent font-semibold'
            : isRowInSelection
              ? 'bg-kiviSurface text-kiviAccent hover:bg-kiviElevated'
              : 'bg-kiviSurface text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk'
        }`}
      >
        <span className={editingYHeader ? 'invisible' : ''}>{yLabel}</span>
        {editingYHeader && (
          <input
            type="text"
            size={1}
            autoFocus
            aria-label={`Edit Y axis breakpoint ${rIdx}`}
            value={editingYHeaderValue}
            onChange={(e) => onChangeYHeaderValue?.(e.target.value)}
            onFocus={(e) => e.currentTarget.select()}
            onMouseDown={(e) => e.stopPropagation()}
            onDoubleClick={(e) => e.stopPropagation()}
            onBlur={() => onCommitYHeader?.()}
            onKeyDown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                e.stopPropagation();
                onCommitYHeader?.();
              } else if (e.key === 'Escape') {
                e.preventDefault();
                e.stopPropagation();
                onCancelYHeader?.();
              }
            }}
            className="absolute inset-0 z-30 h-full w-full min-w-0 bg-kiviBg px-1 text-right font-sans text-xs font-bold text-kiviAccent focus-visible:outline-2 focus-visible:outline-kiviAccent ring-2 ring-inset ring-kiviAccent"
          />
        )}
      </th>
      {virtualizeCols && startCol > 0 && (
        <td
          aria-hidden="true"
          style={{ width: `${startCol * 56}px`, minWidth: `${startCol * 56}px`, padding: 0, border: 0 }}
        />
      )}
      {row.slice(startCol, endCol + 1).map((val, sliceIdx) => {
        const cIdx = startCol + sliceIdx;
        const isSelected =
          isRowInSelection &&
          selectionMinC !== null &&
          selectionMaxC !== null &&
          cIdx >= selectionMinC &&
          cIdx <= selectionMaxC;
        const isAnchor = anchorCol === cIdx;
        const isEditing = editingCol === cIdx;

        const crosshairState = getHeatmapCellCrosshairState({
          r: rIdx,
          c: cIdx,
          correlatedCell: rowCorrelatedCoord,
          isSelected,
          isAnchor,
          isEditing,
        });

        const { backgroundColor: bgColor, color: textColor } = resolveHeatmapCellStyle(
          val,
          minVal,
          maxVal,
          paletteStops
        );
        const displayStr = formatHeatmapCellValue(
          val,
          rIdx,
          cIdx,
          displayMode,
          decimals,
          undefined,
          rawRow?.[cIdx],
          dtype,
          engRow?.[cIdx],
          baseRow?.[cIdx]
        );
        const previewVal = previewRow?.[cIdx];
        const canHitTrace = hitTraceEnabled && Boolean(hitTracer) && hitTracer!.totalHits > 0;
        const canonCoord = canHitTrace && toCanon ? toCanon(rIdx, cIdx) : null;
        const hitVisual = canHitTrace
          ? getCellHitVisual(
              hitTracer!,
              canonCoord ? canonCoord.r : rIdx,
              canonCoord ? canonCoord.c : cIdx
            )
          : null;
        const histStats = histogramMode !== 'off' ? histogramRow?.[cIdx] ?? null : null;
        const histOverlayStr = histStats
          ? formatHistogramOverlayValue(histStats, val, histogramMode, decimals)
          : null;

        let cellTitle = crosshairState.tooltip || '';
        if (hitVisual && hitVisual.count > 0) {
          cellTitle = cellTitle ? `${cellTitle} | Hits: ${hitVisual.count}` : `Hits: ${hitVisual.count}`;
        }
        if (histStats && histStats.hits > 0) {
          const histLabel = `Z Mean: ${histStats.mean.toFixed(decimals)} (Min: ${histStats.min.toFixed(decimals)}, Max: ${histStats.max.toFixed(decimals)}, n=${histStats.hits})`;
          cellTitle = cellTitle ? `${cellTitle} | ${histLabel}` : histLabel;
        }

        return (
          <td
            key={cIdx}
            style={{ backgroundColor: bgColor, color: textColor }}
            onMouseDown={(e) => onCellMouseDown(rIdx, cIdx, e)}
            onMouseEnter={() => onCellMouseEnter(rIdx, cIdx)}
            onDoubleClick={() => {
              if (!readOnly) onStartEdit(rIdx, cIdx, val);
            }}
            aria-current={crosshairState.ariaAttributes['aria-current']}
            title={cellTitle || undefined}
            className={`relative min-w-[56px] whitespace-nowrap border border-kiviBorder/60 px-1.5 py-1 font-semibold cursor-pointer select-none tabular-nums ${
              crosshairState.isCorrelated
                ? `${crosshairState.reticleClass} ${isAnchor ? 'ring-offset-2' : ''}`
                : isAnchor
                ? 'ring-2 ring-kiviInk z-10'
                : isSelected
                ? 'ring-1 ring-kiviInk/85 z-10'
                : 'hover:brightness-110'
            }`}
          >
            {hitVisual && hitVisual.count > 0 && (
              <>
                <span
                  aria-hidden="true"
                  className="pointer-events-none absolute inset-x-0 bottom-0 h-[3px] bg-kiviAccent"
                  style={{ opacity: Math.max(0.22, hitVisual.intensity) }}
                />
                {hitVisual.trailRank !== null && hitVisual.trailRank > 0 && (
                  <span
                    aria-hidden="true"
                    className="pointer-events-none absolute inset-0 border border-kiviAccent/50"
                    style={{ opacity: Math.max(0.18, 1 - hitVisual.trailRank * 0.07) }}
                  />
                )}
                <span
                  aria-hidden="true"
                  className="pointer-events-none absolute top-0 right-0.5 text-[9px] leading-none font-sans tabular-nums opacity-75"
                >
                  {hitVisual.count}
                </span>
              </>
            )}
            {crosshairState.isCorrelated && (
              <span
                data-testid="telemetry-crosshair-reticle"
                className="pointer-events-none absolute inset-0 rounded-[2px] border-2 border-kiviWarn/40 shadow-[0_0_6px_rgba(245,158,11,0.45)] flex items-center justify-center z-30"
                aria-hidden="true"
              >
                <span className="w-1.5 h-1.5 rounded-full bg-kiviWarn opacity-90 shadow-sm" />
              </span>
            )}
            <span
              aria-hidden={isEditing || undefined}
              className={`flex flex-col items-center leading-tight ${isEditing ? 'invisible' : ''}`}
            >
              <span>{displayStr}</span>
              {histOverlayStr && (
                <span
                  data-testid="cell-histogram-stat"
                  className="rounded bg-slate-950/65 px-1 text-[9px] font-semibold text-kiviAccent tabular-nums"
                >
                  {histOverlayStr}
                </span>
              )}
              {previewVal !== undefined && (
                <span
                  data-testid="smoothing-preview-value"
                  className="text-[10px] font-normal text-kiviWarn"
                >
                  {previewVal.toFixed(decimals)}
                </span>
              )}
            </span>
            {isEditing && (
              <input
                type="text"
                data-cell-editor="true"
                size={1}
                autoFocus
                aria-label={`Edit cell row ${rIdx} column ${cIdx}`}
                value={editingValue}
                onChange={(e) => onChangeEditingValue(e.target.value)}
                onFocus={(e) => e.currentTarget.select()}
                onMouseDown={(e) => e.stopPropagation()}
                onDoubleClick={(e) => e.stopPropagation()}
                onBlur={onCommitEdit}
                className="absolute inset-0 z-20 h-full w-full min-w-0 bg-kiviBg px-1 text-center font-sans text-xs font-bold text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent ring-2 ring-inset ring-kiviAccent"
              />
            )}
          </td>
        );
      })}
      {virtualizeCols && endCol < row.length - 1 && (
        <td
          aria-hidden="true"
          style={{
            width: `${(row.length - 1 - endCol) * 56}px`,
            minWidth: `${(row.length - 1 - endCol) * 56}px`,
            padding: 0,
            border: 0,
          }}
        />
      )}
    </tr>
  );
};

export const HeatmapRow = React.memo(HeatmapRowComponent, (prev, next) => {
  return (
    prev.row === next.row &&
    prev.engRow === next.engRow &&
    prev.baseRow === next.baseRow &&
    prev.rawRow === next.rawRow &&
    prev.previewRow === next.previewRow &&
    prev.histogramMode === next.histogramMode &&
    prev.histogramRow === next.histogramRow &&
    prev.dtype === next.dtype &&
    prev.yLabel === next.yLabel &&
    prev.isRowInSelection === next.isRowInSelection &&
    prev.selectionMinC === next.selectionMinC &&
    prev.selectionMaxC === next.selectionMaxC &&
    prev.anchorCol === next.anchorCol &&
    prev.editingCol === next.editingCol &&
    (prev.editingCol === null || prev.editingValue === next.editingValue) &&
    prev.correlatedCol === next.correlatedCol &&
    prev.minVal === next.minVal &&
    prev.maxVal === next.maxVal &&
    prev.palette === next.palette &&
    prev.displayMode === next.displayMode &&
    prev.decimals === next.decimals &&
    prev.readOnly === next.readOnly &&
    prev.hitTraceEnabled === next.hitTraceEnabled &&
    (!next.hitTraceEnabled || prev.hitTracer === next.hitTracer) &&
    prev.canEditYHeader === next.canEditYHeader &&
    prev.editingYHeader === next.editingYHeader &&
    (!next.editingYHeader || prev.editingYHeaderValue === next.editingYHeaderValue) &&
    prev.virtualizeCols === next.virtualizeCols &&
    prev.virtualStartCol === next.virtualStartCol &&
    prev.virtualEndCol === next.virtualEndCol &&
    prev.toCanon === next.toCanon &&
    areHeatmapRowCallbacksEqual(prev, next)
  );
});

export function rowSelectionProps(selection: SelectionRange | null, rIdx: number) {
  const inRow = Boolean(selection && rIdx >= selection.minR && rIdx <= selection.maxR);
  return {
    isRowInSelection: inRow,
    selectionMinC: inRow && selection ? selection.minC : null,
    selectionMaxC: inRow && selection ? selection.maxC : null,
  };
}
