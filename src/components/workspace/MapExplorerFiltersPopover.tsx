import React, { useEffect } from 'react';
import { RotateCcw, X } from 'lucide-react';
import type { MapParamTypeFilter, MapSourceFilter, VisFilterMode } from '../editor/mapTreeModel';
import {
  MAP_STATUS_FILTER_LABELS,
  type MapStatusFilter,
} from '../editor/mapExplorerFilterModel';

export interface MapExplorerFiltersPopoverProps {
  isOpen: boolean;
  onClose: () => void;
  sourceFilter: MapSourceFilter;
  onChangeSource: (source: MapSourceFilter) => void;
  sourceCounts: Record<MapSourceFilter, number>;
  paramTypeFilter: MapParamTypeFilter;
  onChangeParamType: (paramType: MapParamTypeFilter) => void;
  typeCounts: Record<MapParamTypeFilter, number>;
  statusFilter: MapStatusFilter;
  onChangeStatusFilter: (status: MapStatusFilter) => void;
  visFilterMode: VisFilterMode;
  visLevelFilter: number;
  onChangeVisFilter: (mode: VisFilterMode, level: number) => void;
  modifiedOnly: boolean;
  onChangeModifiedOnly: (value: boolean) => void;
  activeFilterCount: number;
  onResetAll: () => void;
}

const SOURCE_CHIPS: Array<{ id: MapSourceFilter; label: string; hint: string }> = [
  { id: 'all', label: 'All', hint: 'All map sources' },
  { id: 'definition', label: 'Defs', hint: 'XDF / A2L / DAMOS / XML definitions' },
  { id: 'blind_scan', label: 'Blind', hint: 'Blind scan & auto-detected maps' },
  { id: 'custom', label: 'Custom', hint: 'User custom & binary diff maps' },
];

const TYPE_CHIPS: Array<{ id: MapParamTypeFilter; label: string }> = [
  { id: 'all', label: 'All' },
  { id: '2d', label: '2D' },
  { id: '1d', label: '1D' },
  { id: 'scalar', label: '1x1' },
];

const STATUS_OPTIONS: MapStatusFilter[] = [
  'all',
  'issues',
  'conflicts',
  'stale',
  'blind_draft',
  'modified',
  'verified',
];

export const MapExplorerFiltersPopover: React.FC<MapExplorerFiltersPopoverProps> = ({
  isOpen,
  onClose,
  sourceFilter,
  onChangeSource,
  sourceCounts,
  paramTypeFilter,
  onChangeParamType,
  typeCounts,
  statusFilter,
  onChangeStatusFilter,
  visFilterMode,
  visLevelFilter,
  onChangeVisFilter,
  modifiedOnly,
  onChangeModifiedOnly,
  activeFilterCount,
  onResetAll,
}) => {
  useEffect(() => {
    if (!isOpen) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [isOpen, onClose]);

  if (!isOpen) return null;

  return (
    <div
      data-testid="explorer-filters-popover"
      role="region"
      aria-label="Map Explorer Filters"
      className="kivi-anim-reveal mt-1.5 max-h-[58vh] space-y-2.5 overflow-y-auto rounded-lg border border-kiviBorder bg-kiviBg p-2.5 text-[11px] shadow-md"
    >
      <div className="flex items-center justify-between gap-2 border-b border-kiviBorder/60 pb-1.5">
        <span className="font-semibold text-kiviInk">Filter Maps</span>
        <div className="flex items-center gap-1.5">
          {activeFilterCount > 0 && (
            <button
              type="button"
              data-testid="btn-reset-explorer-filters"
              onClick={onResetAll}
              className="inline-flex cursor-pointer items-center gap-1 rounded border border-kiviBorder bg-kiviSurface px-1.5 py-0.5 text-[11px] font-medium text-kiviSecondary hover:border-kiviBorderStrong hover:bg-kiviElevated hover:text-kiviInk"
            >
              <RotateCcw className="h-3 w-3" aria-hidden="true" />
              <span>Reset</span>
            </button>
          )}
          <button
            type="button"
            onClick={onClose}
            aria-label="Close filters panel"
            className="flex h-6 w-6 cursor-pointer items-center justify-center rounded text-kiviMuted hover:bg-kiviElevated hover:text-kiviInk"
          >
            <X className="h-3.5 w-3.5" aria-hidden="true" />
          </button>
        </div>
      </div>

      <div className="space-y-1">
        <div className="text-[11px] font-medium text-kiviSecondary">Source</div>
        <div
          role="group"
          data-testid="map-source-filter"
          aria-label="Filter by map source"
          className="grid grid-cols-2 gap-1"
        >
          {SOURCE_CHIPS.map((chip) => {
            const active = sourceFilter === chip.id;
            return (
              <button
                key={chip.id}
                type="button"
                data-testid={`source-chip-${chip.id}`}
                onClick={() => onChangeSource(chip.id)}
                title={chip.hint}
                className={`flex min-w-0 cursor-pointer items-center justify-between gap-1 rounded border px-2 py-1 text-[11px] transition-colors tabular-nums ${
                  active
                    ? 'border-kiviAccent/30 bg-kiviAccent/12 font-semibold text-kiviAccent'
                    : 'border-kiviBorder bg-kiviSurface text-kiviSecondary hover:border-kiviBorderStrong hover:text-kiviInk'
                }`}
              >
                <span className="truncate">{chip.label}</span>
                <span className="shrink-0 text-kiviMuted">{sourceCounts[chip.id]}</span>
              </button>
            );
          })}
        </div>
      </div>

      <div className="space-y-1">
        <div className="text-[11px] font-medium text-kiviSecondary">Map Type</div>
        <div
          role="group"
          data-testid="map-type-filter"
          aria-label="Filter by map geometry"
          className="grid grid-cols-4 gap-1"
        >
          {TYPE_CHIPS.map((chip) => {
            const active = paramTypeFilter === chip.id;
            return (
              <button
                key={chip.id}
                type="button"
                data-testid={`type-chip-${chip.id}`}
                onClick={() => onChangeParamType(chip.id)}
                className={`flex min-w-0 cursor-pointer flex-col items-center rounded border px-1 py-1 text-[11px] transition-colors tabular-nums ${
                  active
                    ? 'border-kiviAccent/30 bg-kiviAccent/12 font-semibold text-kiviAccent'
                    : 'border-kiviBorder bg-kiviSurface text-kiviSecondary hover:border-kiviBorderStrong hover:text-kiviInk'
                }`}
              >
                <span>{chip.label}</span>
                <span className="text-[11px] text-kiviMuted">{typeCounts[chip.id]}</span>
              </button>
            );
          })}
        </div>
      </div>

      <div className="space-y-1">
        <label htmlFor="explorer-status-select" className="block text-[11px] font-medium text-kiviSecondary">
          Status &amp; Review
        </label>
        <select
          id="explorer-status-select"
          data-testid="explorer-status-select"
          value={statusFilter}
          onChange={(e) => onChangeStatusFilter(e.target.value as MapStatusFilter)}
          className="h-7 w-full rounded border border-kiviBorder bg-kiviSurface px-2 text-[11px] text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent"
        >
          {STATUS_OPTIONS.map((opt) => (
            <option key={opt} value={opt}>
              {MAP_STATUS_FILTER_LABELS[opt]}
            </option>
          ))}
        </select>
        <label className="flex cursor-pointer items-center gap-2 pt-0.5 text-[11px] text-kiviSecondary">
          <input
            type="checkbox"
            data-testid="explorer-modified-only"
            checked={modifiedOnly}
            onChange={(e) => onChangeModifiedOnly(e.target.checked)}
            className="rounded border-kiviBorder text-kiviAccent focus:ring-kiviAccent"
          />
          <span>Only maps with edited ROM bytes</span>
        </label>
      </div>

      <div className="space-y-1">
        <div className="text-[11px] font-medium text-kiviSecondary">Visibility Level</div>
        <div
          role="group"
          data-testid="vis-level-filter"
          aria-label="Filter by visibility level"
          className="flex flex-wrap items-center gap-1"
        >
          {(['all', 'max', 'exact'] as VisFilterMode[]).map((mode) => (
            <button
              key={mode}
              type="button"
              onClick={() => onChangeVisFilter(mode, visLevelFilter)}
              className={`min-w-0 flex-1 cursor-pointer rounded border px-1.5 py-1 text-[11px] transition-colors whitespace-nowrap ${
                visFilterMode === mode
                  ? 'border-kiviAccent/30 bg-kiviAccent/12 font-semibold text-kiviAccent'
                  : 'border-kiviBorder bg-kiviSurface text-kiviSecondary hover:border-kiviBorderStrong hover:text-kiviInk'
              }`}
            >
              {mode === 'all' ? 'All' : mode === 'max' ? '<= Lv' : '= Lv'}
            </button>
          ))}
          <select
            aria-label="Visibility level threshold"
            disabled={visFilterMode === 'all'}
            value={visLevelFilter}
            onChange={(e) => onChangeVisFilter(visFilterMode, Number.parseInt(e.target.value, 10) || 0)}
            className="h-7 w-14 shrink-0 rounded border border-kiviBorder bg-kiviSurface px-1 text-[11px] text-kiviInk tabular-nums disabled:opacity-40"
          >
            {Array.from({ length: 11 }, (_, lv) => (
              <option key={lv} value={lv}>
                {lv}
              </option>
            ))}
          </select>
        </div>
      </div>
    </div>
  );
};
