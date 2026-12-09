import React from 'react';
import { Check } from 'lucide-react';
import { formatShortcutCombo } from '../../../lib/keyboardPlatform';

export interface SelectionStats {
  count: number;
  rows: number;
  cols: number;
  min: number;
  max: number;
  avg: number;
}

interface HeatmapFooterBarProps {
  selectionStats: SelectionStats | null;
  decimals: number;
  toastMessage: string | null;
}

export const HeatmapFooterBar: React.FC<HeatmapFooterBarProps> = ({
  selectionStats,
  decimals,
  toastMessage,
}) => (
  <>
    <div className="flex min-h-[34px] flex-wrap items-center justify-between gap-x-4 gap-y-1.5 border-t border-kiviBorder bg-kiviSurface px-3 py-2 text-xs text-kiviMuted tabular-nums">
      <div className="flex min-w-0 items-center gap-4">
        {selectionStats ? (
          <div className="flex flex-wrap items-center gap-x-3 gap-y-1 font-sans text-[11px] tabular-nums text-kiviSecondary">
            <span className="font-medium text-kiviAccent whitespace-nowrap">
              Selected: {selectionStats.rows}&times;{selectionStats.cols} ({selectionStats.count}{' '}
              cells)
            </span>
            <span className="inline-block min-w-[72px] whitespace-nowrap">Min: {selectionStats.min.toFixed(decimals)}</span>
            <span className="inline-block min-w-[72px] whitespace-nowrap">Avg: {selectionStats.avg.toFixed(decimals)}</span>
            <span className="inline-block min-w-[72px] whitespace-nowrap">Max: {selectionStats.max.toFixed(decimals)}</span>
          </div>
        ) : (
          <span className="text-[11px] text-kiviMuted">Click and drag to select cells</span>
        )}
      </div>

      <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-[11px] text-kiviMuted">
        <span className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap">
          <kbd className="rounded bg-kiviElevated px-1 py-0.5 font-sans text-[10px] text-kiviSecondary border border-kiviBorder">
            +
          </kbd>
          <span>/</span>
          <kbd className="rounded bg-kiviElevated px-1 py-0.5 font-sans text-[10px] text-kiviSecondary border border-kiviBorder">
            -
          </kbd>
          <span>Step</span>
        </span>
        <span className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap">
          <kbd className="rounded bg-kiviElevated px-1 py-0.5 font-sans text-[10px] text-kiviSecondary border border-kiviBorder">
            S
          </kbd>
          <span>Smooth</span>
        </span>
        <span className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap">
          <kbd className="rounded bg-kiviElevated px-1 py-0.5 font-sans text-[10px] text-kiviSecondary border border-kiviBorder">
            I
          </kbd>
          <span>Bilinear</span>
        </span>
        <span className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap">
          <kbd className="rounded bg-kiviElevated px-1 py-0.5 font-sans text-[10px] text-kiviSecondary border border-kiviBorder">
            P
          </kbd>
          <span>%</span>
        </span>
        <span className="inline-flex shrink-0 items-center gap-0.5 whitespace-nowrap">
          <kbd className="rounded bg-kiviElevated px-1 py-0.5 font-sans text-[10px] text-kiviSecondary border border-kiviBorder">
            {formatShortcutCombo('Ctrl+C')}
          </kbd>
          <span>/</span>
          <kbd className="rounded bg-kiviElevated px-1 py-0.5 font-sans text-[10px] text-kiviSecondary border border-kiviBorder">
            V
          </kbd>
        </span>
      </div>
    </div>

    {toastMessage && (
      <div
        data-testid="heatmap-toast"
        role="status"
        className="absolute top-12 left-1/2 -translate-x-1/2 z-40 flex items-center gap-2 rounded-lg kivi-panel-surface bg-kiviSurface px-3 py-1.5 text-xs text-kiviInk ring-1 ring-kiviAccent/30 kivi-anim-reveal"
      >
        <Check className="h-3.5 w-3.5 text-kiviAccent" />
        <span>{toastMessage}</span>
      </div>
    )}
  </>
);
