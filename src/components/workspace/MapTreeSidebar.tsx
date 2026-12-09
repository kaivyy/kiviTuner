import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useShallow } from 'zustand/react/shallow';
import {
  ChevronRight,
  ChevronsDownUp,
  ChevronsUpDown,
  Columns,
  FileCode,
  Folder,
  FolderOpen,
  HelpCircle,
  Lock,
  Pencil,
  Plus,
  Radar,
  ShieldAlert,
  ShieldCheck,
  SlidersHorizontal,
  Trash2,
  X,
} from 'lucide-react';
import {
  buildFlatTreeIndex,
  buildTreeAncestorIndex,
  collectFolderPaths,
  collectVisibleFlatRows,
  computeSidebarTreeModel,
  type FlatSidebarRow,
  type MapTreeGroup,
} from '../editor';
import {
  countActiveMapExplorerFilters,
  describeActiveMapExplorerFilters,
  matchesMapExplorerStatus,
  type MapExplorerFilterState,
} from '../editor/mapExplorerFilterModel';
import {
  hasUnresolvedMapConflict,
  resolveMapStatusPresentation,
} from '../common/mapStatusModel';
import type { DetailedContentVerdict, TableVerifyDiagnostic } from '../../lib/pairVerifyLocal';
import { bridgeGetRomDeltaLedger } from '../../lib/bridge/windowBridge';
import type { ScanProgressEvent } from '../../lib/tauriBridge';
import { isDesktopApp } from '../../lib/tauriRuntime';
import { useDrawerAnimClass } from '../../hooks/useAnimatedPresence';
import { useMapStore } from '../../stores/useMapStore';
import type { DetectedMapCandidate, MapDef } from '../../types/kivi';
import { MapExplorerFiltersPopover } from './MapExplorerFiltersPopover';
import {
  resolveMapExplorerEmptyState,
  type MapExplorerEmptyActionKind,
} from './mapExplorerEmptyState';

const verdictDiagCache = new WeakMap<
  DetailedContentVerdict,
  Map<string, TableVerifyDiagnostic>
>();

function lookupTableDiag(
  verdict: DetailedContentVerdict | null,
  mapId: string
): TableVerifyDiagnostic | null {
  if (!verdict || verdict.per_table.length === 0) return null;
  let byId = verdictDiagCache.get(verdict);
  if (!byId) {
    byId = new Map<string, TableVerifyDiagnostic>();
    for (const d of verdict.per_table) {
      byId.set(d.id, d);
    }
    verdictDiagCache.set(verdict, byId);
  }
  return byId.get(mapId) ?? null;
}

function clustersOverlapRange(
  sortedClusters: ReadonlyArray<{ start: number; end: number }>,
  start: number,
  end: number
): boolean {
  let lo = 0;
  let hi = sortedClusters.length - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >>> 1;
    const c = sortedClusters[mid];
    if (c.end <= start) {
      lo = mid + 1;
    } else if (c.start >= end) {
      hi = mid - 1;
    } else {
      return true;
    }
  }
  return false;
}

function isMapRomModified(
  map: MapDef,
  romData: Uint8Array | null,
  originalRomData: Uint8Array | null,
  desktopClusters?: ReadonlyArray<{ start: number; end: number }>
): boolean {
  const elem =
    map.dtype === 'u8' || map.dtype === 'i8'
      ? 1
      : map.dtype === 'u16' || map.dtype === 'i16'
        ? 2
        : 4;
  const totalBytes = Math.max(1, map.rows) * Math.max(1, map.cols) * elem;
  const start = map.address;
  if (!romData || !originalRomData) {
    if (start < 0 || !desktopClusters || desktopClusters.length === 0) return false;
    const end = start + totalBytes;
    return clustersOverlapRange(desktopClusters, start, end);
  }
  if (romData === originalRomData) return false;
  const end = Math.min(start + totalBytes, romData.length, originalRomData.length);
  if (start < 0 || start >= end) return false;
  for (let i = start; i < end; i += 1) {
    if (romData[i] !== originalRomData[i]) return true;
  }
  return false;
}

interface MapTreeSidebarProps {
  totalMaps: number;
  mapsCount: number;
  allMaps?: MapDef[];
  mapFilter?: string;
  onChangeMapFilter?: (value: string) => void;
  mapTree: MapTreeGroup[];
  selectedMapId: string | null;
  onSelectMap: (id: string) => void;
  onOpenMapInSplit?: (id: string) => void;
  onCreateMap?: () => void;
  onEditMap?: (map: MapDef) => void;
  onDeleteMap?: (id: string) => void;
  onClearBlindMaps?: () => void;
  onUnloadDefinitions?: () => void;
  potentialMaps?: DetectedMapCandidate[];
  onInspectPotentialInHex?: (address: number) => void;
  onPromotePotentialMap?: (candidate: DetectedMapCandidate) => void;
  isRestoringSession?: boolean;
  isLoadingDefinitions?: boolean;
  isScanning?: boolean;
  scanProgress?: ScanProgressEvent | null;
  scanError?: string | null;
  hasScannedRom?: boolean;
  onSmartImport?: () => void;
  onImportDefinition?: () => void;
  onRunScanner?: () => void;
  onClose?: () => void;
  animState?: 'open' | 'closing';
  desktopWidth?: number;
  isResizing?: boolean;
  suppressAnimation?: boolean;
  collapsePreview?: boolean;
}

const VIRTUAL_ROW_HEIGHT = 28;
const VIRTUAL_OVERSCAN = 12;

interface VirtualizedRowViewProps {
  row: FlatSidebarRow;
  isSelected: boolean;
  isFocused: boolean;
  verificationVerdict: DetailedContentVerdict | null;
  romData: Uint8Array | null;
  originalRomData: Uint8Array | null;
  desktopClusters?: ReadonlyArray<{ start: number; end: number }>;
  onToggleSection: (source: string) => void;
  onToggleFolder: (path: string) => void;
  onSelectMap: (id: string) => void;
  onFocusRow: (key: string) => void;
  onOpenMapInSplit?: (id: string) => void;
  onEditMap?: (map: MapDef) => void;
  onDeleteMap?: (id: string) => void;
  onClearBlindMaps?: () => void;
}

const VirtualizedRowView: React.FC<VirtualizedRowViewProps> = React.memo(({
  row,
  isSelected,
  isFocused,
  verificationVerdict,
  romData,
  originalRomData,
  desktopClusters,
  onToggleSection,
  onToggleFolder,
  onSelectMap,
  onFocusRow,
  onOpenMapInSplit,
  onEditMap,
  onDeleteMap,
  onClearBlindMaps,
}) => {
  if (row.kind === 'section') {
    const toneClass =
      row.source === 'blind_scan'
        ? 'border-kiviWarn/40 bg-kiviWarn/10 text-kiviWarn'
        : row.source === 'custom'
          ? 'border-kiviAccent/30 bg-kiviAccent/10 text-kiviAccent'
          : 'border-kiviBorder/70 bg-kiviBg/60 text-kiviSecondary';
    return (
      <div
        role="treeitem"
        aria-level={1}
        aria-expanded={!row.isCollapsed}
        aria-selected={false}
        tabIndex={isFocused ? 0 : -1}
        data-tree-key={row.key}
        data-testid={`explorer-section-${row.source}`}
        style={{ height: `${VIRTUAL_ROW_HEIGHT}px` }}
        onFocus={() => onFocusRow(row.key)}
        onClick={() => onToggleSection(row.source)}
        className={`flex cursor-pointer items-center justify-between gap-1 rounded border px-1.5 text-[11px] font-semibold uppercase tracking-wide focus-visible:outline-2 focus-visible:outline-kiviAccent ${toneClass}`}
      >
        <span className="flex min-w-0 flex-1 items-center gap-1 text-left">
          <ChevronRight
            className={`h-3.5 w-3.5 shrink-0 transition-transform duration-150 ${
              row.isCollapsed ? '' : 'rotate-90'
            }`}
            aria-hidden="true"
          />
          <span className="truncate">{row.label}</span>
          <span className="ml-auto font-sans text-[11px] tabular-nums">{row.totalCount}</span>
        </span>
        {row.source === 'blind_scan' && onClearBlindMaps && (
          <button
            type="button"
            data-testid="btn-clear-blind-maps"
            onClick={(e) => {
              e.stopPropagation();
              onClearBlindMaps();
            }}
            title="Clear Blind Scan maps from Map Explorer without unloading XDF definitions"
            className="shrink-0 cursor-pointer rounded border border-kiviWarn/40 px-1.5 py-0.5 text-[11px] font-semibold text-kiviWarn hover:bg-kiviWarn/20"
          >
            Clear
          </button>
        )}
      </div>
    );
  }

  if (row.kind === 'folder') {
    const indentPx = row.depth * 12;
    return (
      <div style={{ height: `${VIRTUAL_ROW_HEIGHT}px`, paddingLeft: `${indentPx}px` }}>
        <button
          type="button"
          role="treeitem"
          aria-level={row.depth + 1}
          aria-expanded={row.isOpen}
          aria-selected={false}
          tabIndex={isFocused ? 0 : -1}
          data-tree-key={row.key}
          onFocus={() => onFocusRow(row.key)}
          onClick={() => onToggleFolder(row.togglePath)}
          className="flex h-full w-full cursor-pointer items-center justify-between gap-1.5 rounded px-1.5 text-left text-[11px] font-medium text-kiviInk transition-colors hover:bg-kiviElevated focus-visible:outline-2 focus-visible:outline-kiviAccent"
        >
          <span className="flex min-w-0 items-center gap-1.5">
            <ChevronRight
              className={`h-3.5 w-3.5 shrink-0 text-kiviMuted transition-transform duration-150 ${
                row.isOpen ? 'rotate-90' : ''
              }`}
              aria-hidden="true"
            />
            {row.isOpen ? (
              <FolderOpen className="h-3.5 w-3.5 shrink-0 text-kiviAccent" aria-hidden="true" />
            ) : (
              <Folder className="h-3.5 w-3.5 shrink-0 text-kiviWarn" aria-hidden="true" />
            )}
            <span className="truncate">{row.node.name}</span>
          </span>
          <span className="shrink-0 rounded bg-kiviBg px-1.5 py-0.5 font-sans text-[11px] text-kiviMuted tabular-nums">
            {row.node.totalCount}
          </span>
        </button>
      </div>
    );
  }

  const { map, depth } = row;
  const addrHex = `0x${map.address.toString(16).toUpperCase()}`;
  const diag = lookupTableDiag(verificationVerdict, map.id);
  const modified = isMapRomModified(map, romData, originalRomData, desktopClusters);
  const statusMeta = resolveMapStatusPresentation(map, {
    diagStatus: diag?.status ?? null,
    diagReason: diag?.reason ?? null,
    isModified: modified,
  });
  const sourceCount = map.source_records?.length ?? 0;
  const roSuffix = map.read_only ? ' [Read-Only]' : '';
  const indentPx = Math.max(8, depth * 12 + 4);
  const hasActions = Boolean(onOpenMapInSplit || onEditMap || onDeleteMap);

  return (
    <div
      style={{ height: `${VIRTUAL_ROW_HEIGHT}px`, paddingLeft: `${indentPx}px` }}
      className="group flex items-center gap-0.5 pr-1"
    >
      <button
        type="button"
        role="treeitem"
        aria-level={depth + 1}
        aria-selected={isSelected}
        tabIndex={isFocused ? 0 : -1}
        data-tree-key={row.key}
        data-testid={`map-row-${map.id}`}
        onFocus={() => onFocusRow(row.key)}
        onClick={() => onSelectMap(map.id)}
        title={
          statusMeta.reason
            ? `${map.name} (${addrHex}, ${map.rows}x${map.cols})${roSuffix} - ${statusMeta.label}: ${statusMeta.reason}`
            : `${map.name} (${addrHex}, ${map.rows}x${map.cols})${roSuffix}`
        }
        className={`flex h-full min-w-0 flex-1 cursor-pointer items-center justify-between gap-1 rounded px-2 text-left text-xs transition-colors focus-visible:outline-2 focus-visible:outline-kiviAccent ${
          isSelected
            ? 'border border-kiviAccent/40 bg-kiviAccent/15 font-medium text-kiviAccent'
            : 'border border-transparent text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk'
        }`}
      >
        <span className="flex min-w-0 items-center gap-1.5">
          {statusMeta.kind !== 'default' && (
            <span
              aria-hidden="true"
              className={`h-2 w-2 shrink-0 rounded-full ${statusMeta.dotClass}`}
            />
          )}
          {map.read_only && (
            <Lock
              aria-label="Read-Only"
              className="h-3 w-3 shrink-0 text-kiviWarn"
            />
          )}
          <span className="truncate">{map.name}</span>
        </span>
        <span className="flex shrink-0 items-center gap-1">
          {hasUnresolvedMapConflict(map) && (
            <span
              data-testid={`map-conflict-pill-${map.id}`}
              className="rounded border border-kiviRed/50 bg-kiviRed/10 px-1 py-0.5 text-[11px] font-semibold leading-none text-kiviRed"
            >
              Conflict
            </span>
          )}
          {sourceCount > 1 && (
            <span
              title={`Reconciled from ${sourceCount} sources`}
              className={`rounded border border-kiviBorder bg-kiviSurface px-1 py-0.5 text-[11px] leading-none text-kiviSecondary tabular-nums ${
                hasActions ? 'group-hover:hidden' : ''
              }`}
            >
              {sourceCount}src
            </span>
          )}
          <span
            className={`font-sans text-[11px] text-kiviMuted tabular-nums ${
              hasActions ? 'group-hover:hidden' : ''
            }`}
          >
            {map.rows}&times;{map.cols}
          </span>
        </span>
      </button>

      {hasActions && (
        <div
          data-testid={`map-row-actions-${map.id}`}
          className="flex w-0 shrink-0 items-center gap-0.5 overflow-hidden opacity-0 transition-opacity group-hover:w-auto group-hover:overflow-visible group-hover:opacity-100 focus-within:w-auto focus-within:overflow-visible focus-within:opacity-100"
        >
          {onOpenMapInSplit && (
            <button
              type="button"
              tabIndex={isSelected ? 0 : -1}
              onClick={() => onOpenMapInSplit(map.id)}
              aria-label={`Open ${map.name} in split pane`}
              title="Open in split pane"
              className="cursor-pointer rounded p-1 text-kiviMuted hover:bg-kiviElevated hover:text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent"
            >
              <Columns className="h-3 w-3" aria-hidden="true" />
            </button>
          )}
          {onEditMap && (
            <button
              type="button"
              tabIndex={isSelected ? 0 : -1}
              onClick={() => onEditMap(map)}
              aria-label={`Edit properties for ${map.name}`}
              title="Edit map properties"
              className="cursor-pointer rounded p-1 text-kiviMuted hover:bg-kiviElevated hover:text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent"
            >
              <Pencil className="h-3 w-3" aria-hidden="true" />
            </button>
          )}
          {onDeleteMap && (
            <button
              type="button"
              tabIndex={isSelected ? 0 : -1}
              onClick={() => onDeleteMap(map.id)}
              aria-label={`Remove ${map.name} from workspace`}
              title="Remove map"
              className="cursor-pointer rounded p-1 text-kiviMuted hover:bg-kiviElevated hover:text-kiviRed focus-visible:outline-2 focus-visible:outline-kiviAccent"
            >
              <Trash2 className="h-3 w-3" aria-hidden="true" />
            </button>
          )}
        </div>
      )}
    </div>
  );
});
VirtualizedRowView.displayName = 'VirtualizedRowView';

export const MapTreeSidebar: React.FC<MapTreeSidebarProps> = React.memo(({
  totalMaps,
  mapsCount,
  allMaps: propAllMaps,
  mapFilter: propMapFilter,
  onChangeMapFilter,
  mapTree,
  selectedMapId,
  onSelectMap,
  onOpenMapInSplit,
  onCreateMap,
  onEditMap,
  onDeleteMap,
  onClearBlindMaps,
  onUnloadDefinitions,
  potentialMaps = [],
  onInspectPotentialInHex,
  onPromotePotentialMap,
  isRestoringSession = false,
  isLoadingDefinitions = false,
  isScanning = false,
  scanProgress = null,
  scanError = null,
  hasScannedRom = false,
  onSmartImport,
  onImportDefinition,
  onRunScanner,
  onClose,
  animState = 'open',
  desktopWidth = 264,
  isResizing = false,
  suppressAnimation = false,
  collapsePreview = false,
}) => {
  const {
    storeMapFilter,
    sourceFilter,
    paramTypeFilter,
    statusFilter,
    modifiedOnly,
    explorerMode,
    visFilterMode,
    visLevelFilter,
    verificationVerdict,
    xdfSignatureMatch,
    storeMaps,
    activeDocId,
    romRevision,
    undoCount,
    romLoaded,
    romData,
    originalRomData,
  } = useMapStore(
    useShallow((s) => ({
      storeMapFilter: s.mapFilter,
      sourceFilter: s.sourceFilter,
      paramTypeFilter: s.paramTypeFilter,
      statusFilter: s.statusFilter,
      modifiedOnly: s.modifiedOnly,
      explorerMode: s.explorerMode,
      visFilterMode: s.visFilterMode,
      visLevelFilter: s.visLevelFilter,
      verificationVerdict: s.verificationVerdict,
      xdfSignatureMatch: s.xdfSignatureMatch,
      storeMaps: s.maps,
      activeDocId: s.activeDocId,
      romRevision: s.romRevision,
      undoCount: s.undoStatus?.undo_count ?? 0,
      romLoaded: s.romLoaded,
      romData: s.romData,
      originalRomData: s.originalRomData,
    }))
  );
  const {
    setMapFilter: setStoreMapFilter,
    setSourceFilter,
    setParamTypeFilter,
    setStatusFilter,
    setModifiedOnly,
    setExplorerMode,
    setVisFilter,
    resetMapFilters,
    verifyWorkspaceDefinitions,
  } = useMapStore.getState();
  const resolvedAllMaps = propAllMaps ?? storeMaps;
  const hasRom = romLoaded || Boolean(romData && romData.length > 0);
  const [desktopClusters, setDesktopClusters] = useState<Array<{ start: number; end: number }>>([]);

  useEffect(() => {
    if (!isDesktopApp() || !romLoaded || romData) {
      setDesktopClusters([]);
      return;
    }
    let cancelled = false;
    void bridgeGetRomDeltaLedger(512, null, null)
      .then((ledger) => {
        if (!cancelled) {
          const sorted = ledger.clusters
            .map((c) => ({ start: c.start, end: c.end }))
            .sort((a, b) => a.start - b.start);
          setDesktopClusters(sorted);
        }
      })
      .catch(() => {
        if (!cancelled) setDesktopClusters([]);
      });
    return () => {
      cancelled = true;
    };
  }, [romLoaded, romData, activeDocId, romRevision, undoCount]);

  const effectiveQuery = propMapFilter ?? storeMapFilter;
  const handleQueryChange = useCallback(
    (next: string) => {
      setStoreMapFilter(next);
      onChangeMapFilter?.(next);
    },
    [setStoreMapFilter, onChangeMapFilter]
  );

  const [filtersOpen, setFiltersOpen] = useState<boolean>(false);
  const [syntaxHelpOpen, setSyntaxHelpOpen] = useState<boolean>(false);
  const [potentialOpen, setPotentialOpen] = useState<boolean>(false);
  const [expandedPaths, setExpandedPaths] = useState<Set<string>>(() => new Set());
  const [collapsedSections, setCollapsedSections] = useState<Set<string>>(() => new Set());
  const [focusedRowKey, setFocusedRowKey] = useState<string | null>(null);

  const scrollContainerRef = useRef<HTMLDivElement | null>(null);
  const [scrollTop, setScrollTop] = useState(0);
  const [viewportHeight, setViewportHeight] = useState(0);

  const statusFilteredTree = useMemo(() => {
    if (statusFilter === 'all' && !modifiedOnly) return mapTree;
    const out: MapTreeGroup[] = [];
    for (const group of mapTree) {
      const hits = group.maps.filter((m) => {
        if (modifiedOnly && !isMapRomModified(m, romData, originalRomData, desktopClusters)) {
          return false;
        }
        return matchesMapExplorerStatus(m, statusFilter, {
          lookupDiagStatus: (cand) => lookupTableDiag(verificationVerdict, cand.id)?.status ?? null,
          isMapModified: (cand) => isMapRomModified(cand, romData, originalRomData, desktopClusters),
        });
      });
      if (hits.length > 0) {
        out.push({ category: group.category, maps: hits });
      }
    }
    return out;
  }, [mapTree, statusFilter, modifiedOnly, verificationVerdict, romData, originalRomData, desktopClusters]);

  const treeModel = useMemo(
    () =>
      computeSidebarTreeModel(
        statusFilteredTree,
        sourceFilter,
        paramTypeFilter,
        visFilterMode,
        visLevelFilter,
        null
      ),
    [statusFilteredTree, sourceFilter, paramTypeFilter, visFilterMode, visLevelFilter]
  );

  const {
    typeCounts,
    filteredCount,
    showSeparatedSections,
    folderTree,
    sourceSections,
  } = treeModel;

  const ancestorIndex = useMemo(
    () => buildTreeAncestorIndex(folderTree, sourceSections),
    [folderTree, sourceSections]
  );

  const activeMapSource = useMemo(
    () => (selectedMapId ? ancestorIndex.sourceById.get(selectedMapId) ?? null : null),
    [ancestorIndex, selectedMapId]
  );

  const filterStateObj: MapExplorerFilterState = useMemo(
    () => ({
      query: effectiveQuery,
      source: sourceFilter,
      paramType: paramTypeFilter,
      visFilterMode,
      visLevelFilter,
      statusFilter,
      modifiedOnly,
      mode: explorerMode,
    }),
    [effectiveQuery, sourceFilter, paramTypeFilter, visFilterMode, visLevelFilter, statusFilter, modifiedOnly, explorerMode]
  );

  const activeFilterCount = countActiveMapExplorerFilters(filterStateObj);
  const activeFilterChips = useMemo(
    () => describeActiveMapExplorerFilters(filterStateObj),
    [filterStateObj]
  );

  const { unfilteredSourceCounts, unresolvedConflictCount, staleStampCount } = useMemo(() => {
    const counts = {
      all: 0,
      definition: 0,
      blind_scan: 0,
      custom: 0,
    };
    let conflicts = 0;
    let stale = 0;
    const visitMap = (m: MapDef) => {
      counts.all += 1;
      if (m.origin === 'blind_scan' || m.origin === 'blind_v3' || m.origin === 'blind_draft' || m.origin === 'zero_xdf') {
        counts.blind_scan += 1;
      } else if (m.origin === 'custom') {
        counts.custom += 1;
      } else {
        counts.definition += 1;
      }
      if (hasUnresolvedMapConflict(m)) conflicts += 1;
      if (m.verification_stamp?.stale) stale += 1;
    };
    if (resolvedAllMaps.length > 0) {
      for (const m of resolvedAllMaps) visitMap(m);
    } else {
      for (const g of mapTree) {
        for (const m of g.maps) visitMap(m);
      }
    }
    return {
      unfilteredSourceCounts: counts,
      unresolvedConflictCount: conflicts,
      staleStampCount: stale,
    };
  }, [resolvedAllMaps, mapTree]);

  useEffect(() => {
    if (
      sourceFilter !== 'all' &&
      unfilteredSourceCounts[sourceFilter] === 0 &&
      effectiveQuery.trim().length === 0 &&
      statusFilter === 'all' &&
      !modifiedOnly
    ) {
      setSourceFilter('all');
    }
  }, [sourceFilter, unfilteredSourceCounts, effectiveQuery, statusFilter, modifiedOnly, setSourceFilter]);

  const folderSignature = useMemo(
    () => folderTree.map((f) => f.path).join('|'),
    [folderTree]
  );
  useEffect(() => {
    setExpandedPaths((prev) => {
      if (folderTree.length === 0) return prev;
      if (prev.size === 0 && folderTree.length <= 6) {
        return new Set(folderTree.map((f) => f.path));
      }
      return prev;
    });
  }, [folderSignature, folderTree]);

  useEffect(() => {
    if (!selectedMapId) return;
    const ancestors = ancestorIndex.ancestorsById.get(selectedMapId);
    if (!ancestors || ancestors.length === 0) return;
    setExpandedPaths((prev) => {
      let changed = false;
      const next = new Set(prev);
      for (const path of ancestors) {
        if (!next.has(path)) {
          next.add(path);
          changed = true;
        }
      }
      return changed ? next : prev;
    });
  }, [ancestorIndex, selectedMapId]);

  const handleToggleFolder = useCallback((path: string) => {
    setExpandedPaths((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  }, []);

  const handleExpandAll = useCallback(() => {
    const paths = new Set<string>(collectFolderPaths(folderTree));
    for (const sec of sourceSections) {
      for (const p of collectFolderPaths(sec.folders)) paths.add(p);
    }
    setExpandedPaths(paths);
    setCollapsedSections(new Set());
  }, [folderTree, sourceSections]);

  const handleCollapseAll = useCallback(() => {
    setExpandedPaths(new Set());
  }, []);

  const toggleSection = useCallback((source: string) => {
    setCollapsedSections((prev) => {
      const next = new Set(prev);
      if (next.has(source)) next.delete(source);
      else next.add(source);
      return next;
    });
  }, []);

  const forceExpandAll =
    effectiveQuery.trim().length > 0 || statusFilter !== 'all' || modifiedOnly;

  const flatTreeIndex = useMemo(
    () =>
      buildFlatTreeIndex(
        {
          showSeparatedSections,
          folderTree,
          sourceSections,
          activeMapSource,
        },
        expandedPaths,
        collapsedSections,
        forceExpandAll
      ),
    [
      showSeparatedSections,
      folderTree,
      sourceSections,
      activeMapSource,
      expandedPaths,
      collapsedSections,
      forceExpandAll,
    ]
  );
  const visibleRows = flatTreeIndex.rows;

  useEffect(() => {
    const el = scrollContainerRef.current;
    if (!el) return;
    const updateHeight = () => setViewportHeight(el.clientHeight || 0);
    updateHeight();
    if (typeof ResizeObserver === 'function') {
      const obs = new ResizeObserver(updateHeight);
      obs.observe(el);
      return () => obs.disconnect();
    }
    return undefined;
  }, []);

  useEffect(() => {
    if (visibleRows.length === 0) {
      setFocusedRowKey(null);
      return;
    }
    setFocusedRowKey((prev) => {
      if (prev && flatTreeIndex.rowIndexByKey.has(prev)) return prev;
      if (selectedMapId) {
        const idx = flatTreeIndex.mapIndexById.get(selectedMapId);
        if (idx !== undefined && visibleRows[idx]) return visibleRows[idx].key;
      }
      return visibleRows[0].key;
    });
  }, [flatTreeIndex, visibleRows, selectedMapId]);

  const handleTreeKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLDivElement>) => {
      if (visibleRows.length === 0) return;
      const curIdx = focusedRowKey !== null ? (flatTreeIndex.rowIndexByKey.get(focusedRowKey) ?? 0) : 0;
      const curRow = visibleRows[curIdx];
      if (!curRow) return;

      const focusIndex = (nextIdx: number) => {
        const clamped = Math.max(0, Math.min(visibleRows.length - 1, nextIdx));
        const nextRow = visibleRows[clamped];
        if (!nextRow) return;
        setFocusedRowKey(nextRow.key);
        const scroller = scrollContainerRef.current;
        if (scroller) {
          const itemTop = clamped * VIRTUAL_ROW_HEIGHT;
          const itemBot = itemTop + VIRTUAL_ROW_HEIGHT;
          if (itemTop < scroller.scrollTop) scroller.scrollTop = itemTop;
          else if (itemBot > scroller.scrollTop + scroller.clientHeight) {
            scroller.scrollTop = Math.max(0, itemBot - scroller.clientHeight);
          }
          requestAnimationFrame(() => {
            const btn = scroller.querySelector<HTMLElement>(
              `[data-tree-key="${CSS.escape(nextRow.key)}"]`
            );
            btn?.focus();
          });
        }
      };

      if (e.key === 'ArrowDown') {
        e.preventDefault();
        focusIndex(curIdx + 1);
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        focusIndex(curIdx - 1);
      } else if (e.key === 'Home') {
        e.preventDefault();
        focusIndex(0);
      } else if (e.key === 'End') {
        e.preventDefault();
        focusIndex(visibleRows.length - 1);
      } else if (e.key === 'ArrowRight') {
        e.preventDefault();
        if (curRow.kind === 'section' && curRow.isCollapsed) {
          toggleSection(curRow.source);
        } else if (curRow.kind === 'folder') {
          if (!curRow.isOpen) handleToggleFolder(curRow.togglePath);
          else focusIndex(curIdx + 1);
        }
      } else if (e.key === 'ArrowLeft') {
        e.preventDefault();
        if (curRow.kind === 'section' && !curRow.isCollapsed) {
          toggleSection(curRow.source);
        } else if (curRow.kind === 'folder' && curRow.isOpen) {
          handleToggleFolder(curRow.togglePath);
        } else {
          for (let i = curIdx - 1; i >= 0; i -= 1) {
            const prev = visibleRows[i];
            if (prev.kind === 'folder' || prev.kind === 'section') {
              focusIndex(i);
              break;
            }
          }
        }
      } else if (e.key === 'Enter' || e.key === ' ') {
        if (e.target instanceof HTMLElement && e.target.closest('button')) return;
        e.preventDefault();
        if (curRow.kind === 'map') onSelectMap(curRow.map.id);
        else if (curRow.kind === 'folder') handleToggleFolder(curRow.togglePath);
        else if (curRow.kind === 'section') toggleSection(curRow.source);
      }
    },
    [flatTreeIndex, visibleRows, focusedRowKey, handleToggleFolder, toggleSection, onSelectMap]
  );

  const visibleFilteredMapCount = filteredCount;

  const totalFlatHeight = visibleRows.length * VIRTUAL_ROW_HEIGHT;
  const effectiveViewport = viewportHeight > 0 ? viewportHeight : 520;
  const maxScrollTop = Math.max(0, totalFlatHeight - effectiveViewport);
  const clampedScrollTop = Math.min(scrollTop, maxScrollTop);
  useEffect(() => {
    if (scrollTop > maxScrollTop) {
      setScrollTop(maxScrollTop);
      if (scrollContainerRef.current) {
        scrollContainerRef.current.scrollTop = maxScrollTop;
      }
    }
  }, [scrollTop, maxScrollTop]);
  const shouldVirtualize = viewportHeight > 0 || visibleRows.length > 60;
  const visibleSlice = useMemo(
    () =>
      collectVisibleFlatRows(
        flatTreeIndex,
        clampedScrollTop,
        effectiveViewport,
        VIRTUAL_ROW_HEIGHT,
        VIRTUAL_OVERSCAN,
        shouldVirtualize
      ),
    [flatTreeIndex, clampedScrollTop, effectiveViewport, shouldVirtualize]
  );
  const renderedRows = visibleSlice.rows;
  const topOffset = visibleSlice.topOffset;

  const hasVerificationIssues =
    unresolvedConflictCount > 0 ||
    staleStampCount > 0 ||
    (verificationVerdict != null &&
      (verificationVerdict.tables_axis_invalid > 0 ||
        verificationVerdict.tables_out_of_range > 0 ||
        verificationVerdict.match_level === 'mismatch'));

  const bannerToneClass = hasVerificationIssues
    ? 'border-kiviRed/30 bg-kiviRed/10 text-kiviRed'
    : !verificationVerdict
      ? 'border-kiviBorder bg-kiviBg/70 text-kiviSecondary'
      : verificationVerdict.match_level === 'verified'
        ? 'border-kiviGreen/30 bg-kiviGreen/10 text-kiviGreen'
        : 'border-kiviWarn/30 bg-kiviWarn/10 text-kiviWarn';

  const emptyStateDescriptor = useMemo(
    () =>
      resolveMapExplorerEmptyState({
        hasRom,
        mapsCount,
        visibleCount: visibleRows.length,
        hasActiveFilters: activeFilterCount > 0,
        query: effectiveQuery,
        isRestoringSession,
        isLoadingDefinitions,
        isScanning,
        scanProgressMessage: scanProgress?.message ?? null,
        scanProgressPercent: scanProgress?.percent ?? null,
        scanError,
        hasScannedRom,
      }),
    [
      hasRom,
      mapsCount,
      visibleRows.length,
      activeFilterCount,
      effectiveQuery,
      isRestoringSession,
      isLoadingDefinitions,
      isScanning,
      scanProgress,
      scanError,
      hasScannedRom,
    ]
  );

  const handleEmptyAction = useCallback(
    (actionKind: MapExplorerEmptyActionKind) => {
      if (actionKind === 'reset_filters') {
        resetMapFilters();
        onChangeMapFilter?.('');
      } else if (actionKind === 'smart_open') {
        onSmartImport?.();
      } else if (actionKind === 'import_definition') {
        (onImportDefinition ?? onSmartImport)?.();
      } else if (actionKind === 'run_scan' || actionKind === 'retry_scan') {
        onRunScanner?.();
      }
    },
    [resetMapFilters, onChangeMapFilter, onSmartImport, onImportDefinition, onRunScanner]
  );

  const isEmptyActionAvailable = useCallback(
    (actionKind: MapExplorerEmptyActionKind) => {
      if (actionKind === 'reset_filters') return true;
      if (actionKind === 'smart_open') return Boolean(onSmartImport);
      if (actionKind === 'import_definition') return Boolean(onImportDefinition || onSmartImport);
      if (actionKind === 'run_scan' || actionKind === 'retry_scan') return Boolean(onRunScanner && hasRom);
      return false;
    },
    [onSmartImport, onImportDefinition, onRunScanner, hasRom]
  );

  const animClass = useDrawerAnimClass(animState, suppressAnimation, 'left');

  return (
    <aside
      data-testid="drawer-map-explorer"
      style={{ '--kivi-panel-w': `${desktopWidth}px` } as React.CSSProperties}
      className={`absolute inset-y-0 left-0 md:left-11 z-40 flex w-[min(85vw,16.5rem)] flex-col overflow-hidden rounded-none kivi-panel-surface bg-kiviSurface lg:static lg:inset-y-auto lg:left-auto lg:z-auto lg:w-[var(--kivi-panel-w)] lg:shrink-0 lg:shadow-none lg:border-r lg:border-kiviBorder/60 ${animClass} ${
        collapsePreview ? 'opacity-55' : 'opacity-100'
      } ${isResizing || suppressAnimation ? 'transition-none' : 'transition-opacity duration-150'}`}
    >
      <div
        data-testid="panel-titlebar-map-explorer"
        className="flex h-9 shrink-0 items-center justify-between gap-1.5 bg-kiviSurface px-2.5 text-xs font-semibold uppercase tracking-wider text-kiviSecondary"
      >
        <div className="flex min-w-0 items-center gap-1.5">
          <span className="truncate whitespace-nowrap">Map Explorer</span>
          <span
            data-testid="explorer-map-count"
            className="shrink-0 rounded bg-kiviBg px-1.5 py-0.5 font-sans text-[11px] font-normal text-kiviMuted tabular-nums"
          >
            {visibleFilteredMapCount !== totalMaps
              ? `${visibleFilteredMapCount}/${totalMaps}`
              : totalMaps}
          </span>
        </div>
        <div className="flex shrink-0 items-center gap-1">
          {onCreateMap && (
            <button
              type="button"
              onClick={onCreateMap}
              aria-label="Create new map definition"
              title="Create new map definition"
              className="flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded bg-kiviBg/70 text-kiviSecondary transition-colors hover:bg-kiviElevated hover:text-kiviAccent"
            >
              <Plus className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          )}
          {onClose && (
            <button
              type="button"
              aria-label="Close map explorer"
              onClick={onClose}
              className="flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded text-kiviMuted transition-colors hover:bg-kiviElevated hover:text-kiviInk lg:hidden"
            >
              <X className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          )}
        </div>
      </div>

      <div className="shrink-0 space-y-1.5 border-b border-kiviBorderSubtle px-2.5 pb-2 pt-1">
        <div className="relative flex items-center">
          <input
            type="text"
            data-testid="explorer-search-input"
            aria-label="Filter maps"
            placeholder={
              explorerMode === 'advanced'
                ? 'Syntax: kind:2d AND cat:fuel -idle...'
                : 'Search maps by name, folder, 0x...'
            }
            value={effectiveQuery}
            onChange={(e) => handleQueryChange(e.target.value)}
            className="h-7 w-full rounded border border-kiviBorder/70 bg-kiviBg px-2 pr-7 text-[11px] text-kiviInk placeholder:text-kiviMuted focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-kiviAccent"
          />
          {effectiveQuery.length > 0 && (
            <button
              type="button"
              aria-label="Clear search query"
              onClick={() => handleQueryChange('')}
              className="absolute right-1.5 flex h-5 w-5 cursor-pointer items-center justify-center rounded text-kiviMuted hover:bg-kiviElevated hover:text-kiviInk"
            >
              <X className="h-3 w-3" aria-hidden="true" />
            </button>
          )}
        </div>

        <div className="flex flex-wrap items-center justify-between gap-1">
          <div className="flex min-w-0 items-center gap-1">
            <button
              type="button"
              data-testid="explorer-filters-trigger"
              aria-expanded={filtersOpen}
              onClick={() => setFiltersOpen((v) => !v)}
              className={`inline-flex h-6 cursor-pointer items-center gap-1 rounded border px-2 text-[11px] font-medium transition-colors whitespace-nowrap ${
                filtersOpen || activeFilterCount > 0
                  ? 'border-kiviAccent/30 bg-kiviAccent/12 text-kiviAccent'
                  : 'border-kiviBorder bg-kiviBg text-kiviSecondary hover:border-kiviBorderStrong hover:text-kiviInk'
              }`}
            >
              <SlidersHorizontal className="h-3 w-3 shrink-0" aria-hidden="true" />
              <span>Filters</span>
              {activeFilterCount > 0 && (
                <span
                  data-testid="explorer-filters-badge"
                  className="rounded-full bg-kiviAccent px-1.5 text-[11px] font-semibold leading-tight text-kiviAccentFg tabular-nums"
                >
                  {activeFilterCount}
                </span>
              )}
            </button>

            <button
              type="button"
              data-testid="explorer-mode-toggle"
              aria-pressed={explorerMode === 'advanced'}
              onClick={() => {
                const next = explorerMode === 'simple' ? 'advanced' : 'simple';
                setExplorerMode(next);
                if (next === 'simple') setSyntaxHelpOpen(false);
              }}
              title="Toggle between beginner-friendly Simple search and Boolean/prefix Advanced mode"
              className={`h-6 cursor-pointer rounded border px-1.5 text-[11px] font-medium transition-colors whitespace-nowrap ${
                explorerMode === 'advanced'
                  ? 'border-kiviAccent/30 bg-kiviAccent/12 text-kiviAccent'
                  : 'border-kiviBorder bg-kiviBg text-kiviSecondary hover:border-kiviBorderStrong hover:text-kiviInk'
              }`}
            >
              {explorerMode === 'advanced' ? 'Adv' : 'Simple'}
            </button>

            {explorerMode === 'advanced' && (
              <button
                type="button"
                data-testid="explorer-syntax-help-btn"
                aria-expanded={syntaxHelpOpen}
                aria-label="Search syntax help"
                title="Show Advanced search syntax examples"
                onClick={() => setSyntaxHelpOpen((v) => !v)}
                className="flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded border border-kiviBorder bg-kiviBg text-kiviSecondary hover:text-kiviInk"
              >
                <HelpCircle className="h-3.5 w-3.5" aria-hidden="true" />
              </button>
            )}
          </div>

          {(folderTree.length > 0 || sourceSections.length > 0) && (
            <div className="flex shrink-0 items-center gap-1">
              <button
                type="button"
                onClick={handleExpandAll}
                aria-label="Expand all folders"
                title="Expand all folders"
                className="flex h-6 w-6 cursor-pointer items-center justify-center rounded border border-kiviBorder/60 bg-kiviBg text-kiviMuted hover:bg-kiviElevated hover:text-kiviInk"
              >
                <ChevronsUpDown className="h-3 w-3" aria-hidden="true" />
              </button>
              <button
                type="button"
                onClick={handleCollapseAll}
                aria-label="Collapse all folders"
                title="Collapse all folders"
                className="flex h-6 w-6 cursor-pointer items-center justify-center rounded border border-kiviBorder/60 bg-kiviBg text-kiviMuted hover:bg-kiviElevated hover:text-kiviInk"
              >
                <ChevronsDownUp className="h-3 w-3" aria-hidden="true" />
              </button>
            </div>
          )}
        </div>

        {explorerMode === 'advanced' && syntaxHelpOpen && (
          <div
            data-testid="explorer-syntax-help-popover"
            className="kivi-anim-reveal rounded border border-kiviBorder bg-kiviBg p-2 text-[11px] text-kiviSecondary"
          >
            <div className="mb-1 font-semibold text-kiviInk">Advanced Query Syntax</div>
            <div className="space-y-0.5 leading-snug">
              <div><code>AND</code>, <code>OR</code>, <code>NOT</code>, <code>-term</code>, <code>"exact phrase"</code></div>
              <div><code>kind:2d</code> | <code>1d</code> | <code>scalar</code>, <code>cat:fuel</code>, <code>unit:deg</code></div>
              <div><code>addr:1000</code>, <code>source:a2l</code> | <code>xdf</code>, <code>status:conflict</code> | <code>stale</code></div>
            </div>
          </div>
        )}

        {activeFilterChips.length > 0 && (
          <div
            data-testid="explorer-active-chips"
            className="flex flex-wrap items-center gap-1 pt-0.5"
          >
            {activeFilterChips.map((chip) => (
              <button
                key={chip.key}
                type="button"
                onClick={() => {
                  if (chip.key === 'source') setSourceFilter('all');
                  else if (chip.key === 'paramType') setParamTypeFilter('all');
                  else if (chip.key === 'vis') setVisFilter('all', visLevelFilter);
                  else if (chip.key === 'status') setStatusFilter('all');
                  else if (chip.key === 'modifiedOnly') setModifiedOnly(false);
                }}
                title="Click to clear filter"
                className="inline-flex cursor-pointer items-center gap-1 rounded border border-kiviAccent/30 bg-kiviAccent/10 px-1.5 py-0.5 text-[11px] text-kiviAccent hover:bg-kiviAccent/18"
              >
                <span>{chip.label}</span>
                <X className="h-3 w-3" aria-hidden="true" />
              </button>
            ))}
          </div>
        )}

        <MapExplorerFiltersPopover
          isOpen={filtersOpen}
          onClose={() => setFiltersOpen(false)}
          sourceFilter={sourceFilter}
          onChangeSource={setSourceFilter}
          sourceCounts={unfilteredSourceCounts}
          paramTypeFilter={paramTypeFilter}
          onChangeParamType={setParamTypeFilter}
          typeCounts={typeCounts}
          statusFilter={statusFilter}
          onChangeStatusFilter={setStatusFilter}
          visFilterMode={visFilterMode}
          visLevelFilter={visLevelFilter}
          onChangeVisFilter={setVisFilter}
          modifiedOnly={modifiedOnly}
          onChangeModifiedOnly={setModifiedOnly}
          activeFilterCount={activeFilterCount}
          onResetAll={resetMapFilters}
        />
      </div>

      {(potentialMaps.length > 0 ||
        (hasRom && mapsCount > 0) ||
        (unfilteredSourceCounts.definition > 0 && onUnloadDefinitions) ||
        (unfilteredSourceCounts.blind_scan > 0 && onClearBlindMaps)) && (
        <div className="shrink-0 space-y-1.5 border-b border-kiviBorder/40 px-2.5 py-2">
          {potentialMaps.length > 0 && (
            <div
              data-testid="explorer-potential-maps"
              className="rounded-lg border border-kiviWarn/25 bg-kiviWarn/5 p-1.5"
            >
              <button
                type="button"
                onClick={() => setPotentialOpen((v) => !v)}
                className="flex w-full cursor-pointer items-center justify-between px-1 py-0.5 text-[11px] font-semibold uppercase tracking-wide text-kiviWarn"
              >
                <span className="flex min-w-0 items-center gap-1">
                  <ChevronRight
                    className={`h-3 w-3 shrink-0 transition-transform duration-150 ${
                      potentialOpen ? 'rotate-90' : ''
                    }`}
                    aria-hidden="true"
                  />
                  <Radar className="h-3 w-3 shrink-0" aria-hidden="true" />
                  <span className="truncate">Candidate Regions</span>
                </span>
                <span className="shrink-0 font-sans tabular-nums">{potentialMaps.length}</span>
              </button>

              {potentialOpen && (
                <ul className="kivi-anim-reveal mt-1 max-h-36 space-y-0.5 overflow-y-auto">
                  {potentialMaps.slice(0, 30).map((cand, idx) => (
                    <li
                      key={`${cand.id}-${cand.start_addr}-${idx}`}
                      className="group flex items-center gap-1 rounded border border-transparent px-1.5 py-0.5 text-[11px] hover:border-kiviWarn/40 hover:bg-kiviBg"
                    >
                      <button
                        type="button"
                        onClick={() => onInspectPotentialInHex?.(cand.start_addr)}
                        onDoubleClick={() => onPromotePotentialMap?.(cand)}
                        title={`Click to inspect in Hex (0x${cand.start_addr.toString(16).toUpperCase()}), Double-click or + to add`}
                        className="flex min-w-0 flex-1 cursor-pointer items-center justify-between gap-1 text-left text-kiviSecondary hover:text-kiviInk"
                      >
                        <span className="truncate">{cand.name_hint}</span>
                        <span className="shrink-0 font-sans text-[11px] text-kiviWarn tabular-nums">
                          {cand.rows}&times;{cand.cols}
                        </span>
                      </button>
                      {onPromotePotentialMap && (
                        <button
                          type="button"
                          aria-label={`Promote ${cand.name_hint} to map`}
                          title="Add candidate to Map Explorer"
                          onClick={() => onPromotePotentialMap(cand)}
                          className="shrink-0 cursor-pointer rounded p-0.5 text-kiviWarn opacity-75 hover:bg-kiviWarn/20 hover:opacity-100"
                        >
                          <Plus className="h-3 w-3" aria-hidden="true" />
                        </button>
                      )}
                    </li>
                  ))}
                </ul>
              )}
            </div>
          )}

          {hasRom && mapsCount > 0 && (
            <div
              data-testid="explorer-verification-banner"
              className={`rounded-md border px-2 py-1.5 text-[11px] ${bannerToneClass}`}
            >
              <div className="flex flex-wrap items-center justify-between gap-1">
                <span className="inline-flex min-w-0 items-center gap-1 font-semibold">
                  {hasVerificationIssues ||
                  (verificationVerdict && verificationVerdict.match_level !== 'verified') ? (
                    <ShieldAlert className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                  ) : (
                    <ShieldCheck className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                  )}
                  <span className="truncate">
                    {unresolvedConflictCount > 0
                      ? `${unresolvedConflictCount} map conflict(s)`
                      : staleStampCount > 0
                        ? `${staleStampCount} stale check(s)`
                        : verificationVerdict
                          ? verificationVerdict.match_level === 'verified' && !hasVerificationIssues
                            ? `Verified (${verificationVerdict.tables_smooth}/${verificationVerdict.tables_total})`
                            : `${verificationVerdict.tables_smooth}/${verificationVerdict.tables_total} smooth (${verificationVerdict.tables_axis_invalid} axis)`
                          : 'Not yet verified'}
                  </span>
                </span>
                <div className="flex shrink-0 items-center gap-1">
                  <button
                    type="button"
                    data-testid="btn-verify-definitions"
                    onClick={() => void verifyWorkspaceDefinitions()}
                    className="cursor-pointer rounded border border-current/35 px-1.5 py-0.5 text-[11px] font-semibold hover:bg-kiviElevated focus-visible:outline-2 focus-visible:outline-kiviAccent"
                  >
                    {verificationVerdict ? 'Re-verify' : 'Verify'}
                  </button>
                  {unfilteredSourceCounts.definition > 0 && onUnloadDefinitions && (
                      <button
                        type="button"
                        data-testid="btn-unload-definitions"
                        title="Close loaded definition lens while keeping ROM and Blind/Custom maps"
                        onClick={onUnloadDefinitions}
                        className="cursor-pointer rounded border border-current/35 px-1.5 py-0.5 text-[11px] font-medium hover:bg-kiviElevated"
                      >
                        Unload
                      </button>
                    )}
                  {unfilteredSourceCounts.blind_scan > 0 && onClearBlindMaps && (
                      <button
                        type="button"
                        data-testid="btn-clear-blind-maps"
                        onClick={onClearBlindMaps}
                        className="cursor-pointer rounded border border-kiviWarn/30 px-1.5 py-0.5 text-[11px] font-medium text-kiviWarn hover:bg-kiviWarn/15"
                      >
                        Clear Blind
                      </button>
                    )}
                </div>
              </div>
              {xdfSignatureMatch?.has_signatures && (
                <div
                  data-testid="explorer-signature-badge"
                  title={
                    xdfSignatureMatch.matched_patch_names.length > 0
                      ? `Matched patches: ${xdfSignatureMatch.matched_patch_names.join(', ')}`
                      : 'No default signature patch bytes matched this ROM'
                  }
                  className={`mt-1 flex items-center justify-between gap-1 rounded border px-1.5 py-0.5 font-sans text-[11px] ${
                    !xdfSignatureMatch.matched
                      ? 'border-kiviRed/40 bg-kiviRed/10 text-kiviRed'
                      : hasVerificationIssues
                        ? 'border-kiviWarn/45 bg-kiviWarn/15 text-kiviWarn'
                        : 'border-kiviGreen/40 bg-kiviGreen/10 text-kiviGreen'
                  }`}
                >
                  <span className="truncate">
                    Signature: {xdfSignatureMatch.matched ? 'Matched' : 'Mismatch'}
                  </span>
                  <span className="shrink-0 tabular-nums">
                    {xdfSignatureMatch.matched_patch_names.length} hit(s)
                  </span>
                </div>
              )}
            </div>
          )}

          {(!hasRom || mapsCount === 0) &&
            unfilteredSourceCounts.definition > 0 &&
            onUnloadDefinitions && (
              <div className="flex items-center justify-between gap-2 rounded border border-kiviBorder bg-kiviBg px-2 py-1 text-[11px]">
                <span className="truncate font-semibold text-kiviInk">
                  Definition Lens ({unfilteredSourceCounts.definition})
                </span>
                <button
                  type="button"
                  data-testid="btn-unload-definitions"
                  onClick={onUnloadDefinitions}
                  className="shrink-0 cursor-pointer rounded border border-kiviBorder bg-kiviSurface px-1.5 py-0.5 text-[11px] font-medium text-kiviSecondary hover:border-kiviBorderStrong hover:text-kiviInk"
                >
                  Unload Defs
                </button>
              </div>
            )}
        </div>
      )}

      <div
        ref={scrollContainerRef}
        role="tree"
        aria-label="Calibration maps"
        onScroll={(e) => {
          const rawTop = e.currentTarget.scrollTop;
          const bucket = Math.floor(rawTop / (VIRTUAL_ROW_HEIGHT * 2)) * (VIRTUAL_ROW_HEIGHT * 2);
          setScrollTop((prev) => (prev === bucket ? prev : bucket));
        }}
        onKeyDown={handleTreeKeyDown}
        className="flex-1 overflow-y-auto p-2"
      >
        {visibleRows.length === 0 ? (
          <div
            data-testid="map-explorer-empty-state"
            data-empty-kind={emptyStateDescriptor.kind}
            className="flex flex-col items-center justify-center p-5 text-center text-xs text-kiviMuted"
          >
            <FileCode className="mb-2 h-7 w-7 text-kiviMuted opacity-50" aria-hidden="true" />
            <p className="font-medium text-kiviInk">{emptyStateDescriptor.title}</p>
            <p className="mt-1 max-w-[240px] text-[11px] leading-relaxed text-kiviMuted">
              {emptyStateDescriptor.description}
            </p>
            {(emptyStateDescriptor.primaryAction || emptyStateDescriptor.secondaryAction) && (
              <div className="mt-3 flex flex-wrap items-center justify-center gap-1.5">
                {emptyStateDescriptor.primaryAction &&
                  isEmptyActionAvailable(emptyStateDescriptor.primaryAction.kind) && (
                    <button
                      type="button"
                      data-testid={`empty-action-${emptyStateDescriptor.primaryAction.kind}`}
                      onClick={() => handleEmptyAction(emptyStateDescriptor.primaryAction!.kind)}
                      className="cursor-pointer rounded bg-kiviAccent px-2.5 py-1 text-[11px] font-semibold text-kiviAccentFg transition-opacity hover:opacity-90"
                    >
                      {emptyStateDescriptor.primaryAction.label}
                    </button>
                  )}
                {emptyStateDescriptor.secondaryAction &&
                  isEmptyActionAvailable(emptyStateDescriptor.secondaryAction.kind) && (
                    <button
                      type="button"
                      data-testid={`empty-action-${emptyStateDescriptor.secondaryAction.kind}`}
                      onClick={() => handleEmptyAction(emptyStateDescriptor.secondaryAction!.kind)}
                      className="cursor-pointer rounded border border-kiviBorder bg-kiviBg px-2.5 py-1 text-[11px] font-medium text-kiviInk transition-colors hover:border-kiviBorderStrong hover:bg-kiviElevated"
                    >
                      {emptyStateDescriptor.secondaryAction.label}
                    </button>
                  )}
              </div>
            )}
          </div>
        ) : shouldVirtualize ? (
          <div
            data-testid="map-tree-virtual-list"
            style={{ height: `${totalFlatHeight}px`, position: 'relative' }}
          >
            <div style={{ transform: `translateY(${topOffset}px)` }}>
              {renderedRows.map((row) => (
                <VirtualizedRowView
                  key={row.key}
                  row={row}
                  isSelected={row.kind === 'map' && row.map.id === selectedMapId}
                  isFocused={row.key === focusedRowKey}
                  verificationVerdict={verificationVerdict}
                  romData={romData}
                  originalRomData={originalRomData}
                  desktopClusters={desktopClusters}
                  onToggleSection={toggleSection}
                  onToggleFolder={handleToggleFolder}
                  onSelectMap={onSelectMap}
                  onFocusRow={setFocusedRowKey}
                  onOpenMapInSplit={onOpenMapInSplit}
                  onEditMap={onEditMap}
                  onDeleteMap={onDeleteMap}
                  onClearBlindMaps={onClearBlindMaps}
                />
              ))}
            </div>
          </div>
        ) : (
          <div data-testid="map-tree-virtual-list" className="space-y-0.5">
            {renderedRows.map((row) => (
              <VirtualizedRowView
                key={row.key}
                row={row}
                isSelected={row.kind === 'map' && row.map.id === selectedMapId}
                isFocused={row.key === focusedRowKey}
                verificationVerdict={verificationVerdict}
                romData={romData}
                originalRomData={originalRomData}
                desktopClusters={desktopClusters}
                onToggleSection={toggleSection}
                onToggleFolder={handleToggleFolder}
                onSelectMap={onSelectMap}
                onFocusRow={setFocusedRowKey}
                onOpenMapInSplit={onOpenMapInSplit}
                onEditMap={onEditMap}
                onDeleteMap={onDeleteMap}
                onClearBlindMaps={onClearBlindMaps}
              />
            ))}
          </div>
        )}
      </div>
    </aside>
  );
});
MapTreeSidebar.displayName = 'MapTreeSidebar';
