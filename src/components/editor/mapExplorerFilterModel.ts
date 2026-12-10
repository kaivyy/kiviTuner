import type { MapDef, VisFilterMode } from '../../types/kivi.ts';
import type { MapConfirmationOutcome } from '../../lib/confidenceProvenanceContract.ts';
import type { TableVerifyStatus } from '../../lib/pairVerifyLocal.ts';
import {
  resolveMapStatusPresentation,
  hasUnresolvedMapConflict,
  isMapVerificationStale,
  isBlindDraftOrigin,
} from '../common/mapStatusModel.ts';
import {
  classifyMapParamType,
  classifyMapSource,
  type MapParamTypeFilter,
  type MapSourceFilter,
} from './mapTreeModel.ts';
import { buildMapDefSearchPredicate } from './searchSyntax.ts';

export type MapExplorerMode = 'simple' | 'advanced';

export type MapStatusFilter =
  | 'all'
  | 'issues'
  | 'conflicts'
  | 'stale'
  | 'blind_draft'
  | 'modified'
  | 'verified';

export interface MapExplorerFilterState {
  query: string;
  source: MapSourceFilter;
  paramType: MapParamTypeFilter;
  visFilterMode: VisFilterMode;
  visLevelFilter: number;
  statusFilter: MapStatusFilter;
  modifiedOnly: boolean;
  mode: MapExplorerMode;
}

export const DEFAULT_MAP_EXPLORER_FILTER_STATE: MapExplorerFilterState = {
  query: '',
  source: 'all',
  paramType: 'all',
  visFilterMode: 'all',
  visLevelFilter: 0,
  statusFilter: 'all',
  modifiedOnly: false,
  mode: 'simple',
};

export interface MapExplorerFilterChip {
  key: 'source' | 'paramType' | 'vis' | 'status' | 'modifiedOnly';
  label: string;
}

export const MAP_STATUS_FILTER_LABELS: Record<MapStatusFilter, string> = {
  all: 'All Statuses',
  issues: 'Issues Only',
  conflicts: 'Conflicts',
  stale: 'Stale Verification',
  blind_draft: 'Auto Drafts',
  modified: 'Modified Only',
  verified: 'Verified OK',
};

export function countActiveMapExplorerFilters(state: MapExplorerFilterState): number {
  let count = 0;
  if (state.source !== 'all') count += 1;
  if (state.paramType !== 'all') count += 1;
  if (state.visFilterMode !== 'all') count += 1;
  if (state.statusFilter !== 'all') count += 1;
  if (state.modifiedOnly) count += 1;
  return count;
}

export function describeActiveMapExplorerFilters(
  state: MapExplorerFilterState
): MapExplorerFilterChip[] {
  const chips: MapExplorerFilterChip[] = [];
  if (state.source !== 'all') {
    const label =
      state.source === 'definition'
        ? 'Source: Defs'
        : state.source === 'blind_scan'
          ? 'Source: Blind'
          : 'Source: Custom';
    chips.push({ key: 'source', label });
  }
  if (state.paramType !== 'all') {
    const label =
      state.paramType === '2d'
        ? 'Type: 2D'
        : state.paramType === '1d'
          ? 'Type: 1D'
          : 'Type: 1x1';
    chips.push({ key: 'paramType', label });
  }
  if (state.visFilterMode !== 'all') {
    const lvl = Math.max(0, Math.min(10, Math.trunc(state.visLevelFilter)));
    chips.push({
      key: 'vis',
      label: state.visFilterMode === 'exact' ? `Level = ${lvl}` : `Level <= ${lvl}`,
    });
  }
  if (state.statusFilter !== 'all') {
    chips.push({ key: 'status', label: MAP_STATUS_FILTER_LABELS[state.statusFilter] });
  }
  if (state.modifiedOnly) {
    chips.push({ key: 'modifiedOnly', label: 'Modified in ROM' });
  }
  return chips;
}

export interface MapFilterMatchContext {
  queryPredicate?: (map: MapDef) => boolean;
  lookupDiagStatus?: (map: MapDef) => TableVerifyStatus | null;
  lookupConfirmation?: (map: MapDef) => MapConfirmationOutcome | null;
  isMapModified?: (map: MapDef) => boolean;
}

export function matchesMapExplorerStatus(
  map: MapDef,
  statusFilter: MapStatusFilter,
  ctx: MapFilterMatchContext = {}
): boolean {
  if (statusFilter === 'all') return true;
  const diagStatus = ctx.lookupDiagStatus ? ctx.lookupDiagStatus(map) : null;
  const conf = ctx.lookupConfirmation ? ctx.lookupConfirmation(map) : null;
  const isModified = ctx.isMapModified ? ctx.isMapModified(map) : false;
  const status = resolveMapStatusPresentation(map, {
    diagStatus,
    confirmationOutcome: conf,
    isModified,
  });

  switch (statusFilter) {
    case 'conflicts':
      return hasUnresolvedMapConflict(map);
    case 'stale':
      return isMapVerificationStale(map);
    case 'blind_draft':
      return isBlindDraftOrigin(map.origin);
    case 'modified':
      return isModified;
    case 'verified':
      return status.kind === 'verified';
    case 'issues':
      return (
        status.kind === 'conflict' ||
        status.kind === 'contradicted' ||
        status.kind === 'axis_invalid' ||
        status.kind === 'stale' ||
        status.kind === 'needs_review'
      );
  }
}

export function matchesMapExplorerFilters(
  map: MapDef,
  filterState: MapExplorerFilterState,
  ctx: MapFilterMatchContext = {}
): boolean {
  if (filterState.source !== 'all' && classifyMapSource(map) !== filterState.source) {
    return false;
  }
  if (filterState.paramType !== 'all' && classifyMapParamType(map) !== filterState.paramType) {
    return false;
  }
  if (filterState.visFilterMode !== 'all') {
    const target = Math.max(0, Math.min(10, Math.trunc(filterState.visLevelFilter)));
    const level = map.vis_level ?? 0;
    const ok = filterState.visFilterMode === 'exact' ? level === target : level <= target;
    if (!ok) return false;
  }
  if (filterState.modifiedOnly) {
    const isModified = ctx.isMapModified ? ctx.isMapModified(map) : false;
    if (!isModified) return false;
  }
  if (!matchesMapExplorerStatus(map, filterState.statusFilter, ctx)) {
    return false;
  }
  const trimmedQuery = filterState.query.trim();
  if (trimmedQuery.length > 0) {
    const pred = ctx.queryPredicate ?? buildMapDefSearchPredicate(trimmedQuery, filterState.mode);
    if (!pred(map)) return false;
  }
  return true;
}

export function filterMapsWithExplorerState(
  maps: readonly MapDef[],
  filterState: MapExplorerFilterState,
  ctx: Omit<MapFilterMatchContext, 'queryPredicate'> = {}
): MapDef[] {
  const trimmed = filterState.query.trim();
  const queryPredicate =
    trimmed.length > 0 ? buildMapDefSearchPredicate(trimmed, filterState.mode) : undefined;
  const fullCtx: MapFilterMatchContext = { ...ctx, queryPredicate };
  return maps.filter((m) => matchesMapExplorerFilters(m, filterState, fullCtx));
}
