import React, { useEffect, useMemo, useState } from 'react';
import {
  ChevronRight,
  ChevronsDownUp,
  ChevronsUpDown,
  Columns,
  FileCode,
  Folder,
  FolderOpen,
  Lock,
  Pencil,
  Plus,
  Radar,
  ShieldAlert,
  ShieldCheck,
  Trash2,
  X,
} from 'lucide-react';
import {
  buildMapFolderTree,
  classifyMapSource,
  collectFolderPaths,
  countMapsByParamType,
  countMapsBySource,
  filterMapTree,
  filterMapTreeByParamType,
  filterMapTreeBySource,
  filterMapTreeByVisibility,
  findFolderPathsForMap,
  groupFolderTreesBySource,
  type MapFolderNode,
  type MapParamTypeFilter,
  type MapSourceFilter,
  type VisFilterMode,
} from '../editor';
import type { DetailedContentVerdict, TableVerifyDiagnostic } from '../../lib/pairVerifyLocal';
import { useMapStore } from '../../stores/useMapStore';
import type { DetectedMapCandidate, MapDef } from '../../types/kivi';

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

type MapTreeGroups = ReturnType<typeof filterMapTree>;

interface MapTreeSidebarProps {
  totalMaps: number;
  mapsCount: number;
  mapFilter: string;
  onChangeMapFilter: (value: string) => void;
  mapTree: MapTreeGroups;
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
  onClose?: () => void;
  animState?: 'open' | 'closing';
  desktopWidth?: number;
  isResizing?: boolean;
  suppressAnimation?: boolean;
  collapsePreview?: boolean;
}

interface FolderBranchProps {
  node: MapFolderNode;
  depth: number;
  expandedPaths: Set<string>;
  forceExpandAll: boolean;
  onToggleFolder: (path: string) => void;
  selectedMapId: string | null;
  onSelectMap: (id: string) => void;
  onOpenMapInSplit?: (id: string) => void;
  onEditMap?: (map: MapDef) => void;
  onDeleteMap?: (id: string) => void;
}

const FolderBranch: React.FC<FolderBranchProps> = ({
  node,
  depth,
  expandedPaths,
  forceExpandAll,
  onToggleFolder,
  selectedMapId,
  onSelectMap,
  onOpenMapInSplit,
  onEditMap,
  onDeleteMap,
}) => {
  const isOpen = forceExpandAll || expandedPaths.has(node.path);
  const verificationVerdict = useMapStore((s) => s.verificationVerdict);

  return (
    <div className={depth > 0 ? 'ml-2.5 border-l border-kiviBorder/70 pl-1.5' : ''}>
      <button
        type="button"
        onClick={() => onToggleFolder(node.path)}
        aria-expanded={isOpen}
        className="flex w-full items-center justify-between gap-1.5 rounded px-1.5 py-1 text-left text-[11px] font-medium text-kiviInk transition-colors hover:bg-kiviElevated"
      >
        <span className="flex min-w-0 items-center gap-1.5">
          <ChevronRight
            className={`h-3 w-3 shrink-0 text-kiviMuted transition-transform duration-150 ${
              isOpen ? 'rotate-90' : ''
            }`}
          />
          {isOpen ? (
            <FolderOpen className="h-3.5 w-3.5 shrink-0 text-kiviAccent" />
          ) : (
            <Folder className="h-3.5 w-3.5 shrink-0 text-kiviWarn" />
          )}
          <span className="truncate">{node.name}</span>
        </span>
        <span className="shrink-0 rounded bg-kiviBg px-1.5 py-0.5 font-sans text-[10px] text-kiviMuted tabular-nums">
          {node.totalCount}
        </span>
      </button>

      {isOpen && (
        <div className="kivi-anim-reveal mt-0.5 space-y-0.5">
          {node.folders.map((sub) => (
            <FolderBranch
              key={sub.id}
              node={sub}
              depth={depth + 1}
              expandedPaths={expandedPaths}
              forceExpandAll={forceExpandAll}
              onToggleFolder={onToggleFolder}
              selectedMapId={selectedMapId}
              onSelectMap={onSelectMap}
              onOpenMapInSplit={onOpenMapInSplit}
              onEditMap={onEditMap}
              onDeleteMap={onDeleteMap}
            />
          ))}

          {node.maps.length > 0 && (
            <ul className="space-y-0.5 pl-3">
              {node.maps.map((map) => {
                const isSelected = map.id === selectedMapId;
                const addrHex = `0x${map.address.toString(16).toUpperCase()}`;
                const diag = lookupTableDiag(verificationVerdict, map.id);
                const statusDotClass = !diag
                  ? null
                  : diag.status === 'smooth'
                    ? 'bg-kiviGreen'
                    : diag.status === 'flat_constant' || diag.status === 'axis_invalid'
                      ? 'bg-kiviWarn'
                      : 'bg-kiviRed';
                const roSuffix = map.read_only ? ' [Read-Only]' : '';
                return (
                  <li key={map.id} className="group flex items-center gap-0.5">
                    <button
                      type="button"
                      onClick={() => onSelectMap(map.id)}
                      title={
                        diag
                          ? `${map.name} (${addrHex}, ${map.rows}x${map.cols})${roSuffix} - ${diag.reason}`
                          : `${map.name} (${addrHex}, ${map.rows}x${map.cols})${roSuffix}`
                      }
                      className={`flex min-w-0 flex-1 items-center justify-between gap-1 rounded px-2 py-1 text-left text-xs transition-colors ${
                        isSelected
                          ? 'border border-kiviAccent/40 bg-kiviAccent/15 font-medium text-kiviAccent'
                          : 'border border-transparent text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk'
                      }`}
                    >
                      <span className="flex min-w-0 items-center gap-1.5">
                        {statusDotClass && (
                          <span
                            aria-hidden="true"
                            className={`h-1.5 w-1.5 shrink-0 rounded-full ${statusDotClass}`}
                          />
                        )}
                        {map.read_only && (
                          <Lock
                            aria-label="Read-Only"
                            className="h-2.5 w-2.5 shrink-0 text-kiviWarn"
                          />
                        )}
                        <span className="truncate">{map.name}</span>
                      </span>
                      <span className="shrink-0 font-sans text-[10px] text-kiviMuted tabular-nums">
                        {map.rows}&times;{map.cols}
                      </span>
                    </button>
                    <div className="flex shrink-0 items-center opacity-0 transition-opacity group-hover:opacity-100 focus-within:opacity-100">
                      {onOpenMapInSplit && (
                        <button
                          type="button"
                          onClick={() => onOpenMapInSplit(map.id)}
                          aria-label={`Open ${map.name} in split pane`}
                          title="Open in split pane"
                          className="rounded p-1 text-kiviMuted hover:bg-kiviElevated hover:text-kiviInk"
                        >
                          <Columns className="h-3 w-3" />
                        </button>
                      )}
                      {onEditMap && (
                        <button
                          type="button"
                          onClick={() => onEditMap(map)}
                          aria-label={`Edit properties of ${map.name}`}
                          title="Map properties"
                          className="rounded p-1 text-kiviMuted hover:bg-kiviElevated hover:text-kiviAccent"
                        >
                          <Pencil className="h-3 w-3" />
                        </button>
                      )}
                      {onDeleteMap && (
                        <button
                          type="button"
                          onClick={() => onDeleteMap(map.id)}
                          aria-label={`Remove ${map.name}`}
                          title="Delete map definition"
                          className="rounded p-1 text-kiviMuted hover:bg-kiviElevated hover:text-kiviRed"
                        >
                          <Trash2 className="h-3 w-3" />
                        </button>
                      )}
                    </div>
                  </li>
                );
              })}
            </ul>
          )}
        </div>
      )}
    </div>
  );
};

export const MapTreeSidebar: React.FC<MapTreeSidebarProps> = React.memo(({
  totalMaps,
  mapsCount,
  mapFilter,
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
  onClose,
  animState = 'open',
  desktopWidth = 264,
  isResizing = false,
  suppressAnimation = false,
  collapsePreview = false,
}) => {
  const [sourceFilter, setSourceFilter] = useState<MapSourceFilter>('all');
  const [paramTypeFilter, setParamTypeFilter] = useState<MapParamTypeFilter>('all');
  const [potentialOpen, setPotentialOpen] = useState<boolean>(false);
  const [expandedPaths, setExpandedPaths] = useState<Set<string>>(() => new Set());
  const [collapsedSections, setCollapsedSections] = useState<Set<string>>(() => new Set());
  const verificationVerdict = useMapStore((s) => s.verificationVerdict);
  const verifyWorkspaceDefinitions = useMapStore((s) => s.verifyWorkspaceDefinitions);
  const visFilterMode = useMapStore((s) => s.visFilterMode);
  const visLevelFilter = useMapStore((s) => s.visLevelFilter);
  const setVisFilter = useMapStore((s) => s.setVisFilter);
  const xdfSignatureMatch = useMapStore((s) => s.xdfSignatureMatch);
  const romLoaded = useMapStore((s) => s.romLoaded);
  const romData = useMapStore((s) => s.romData);
  const hasRom = romLoaded || Boolean(romData && romData.length > 0);

  const flatFilteredMaps = useMemo(() => mapTree.flatMap((g) => g.maps), [mapTree]);
  const sourceCounts = useMemo(() => countMapsBySource(flatFilteredMaps), [flatFilteredMaps]);
  const sourceTree = useMemo(
    () => filterMapTreeBySource(mapTree, sourceFilter),
    [mapTree, sourceFilter]
  );
  const sourceFlatMaps = useMemo(() => sourceTree.flatMap((g) => g.maps), [sourceTree]);
  const typeCounts = useMemo(() => countMapsByParamType(sourceFlatMaps), [sourceFlatMaps]);
  const typeTree = useMemo(
    () => filterMapTreeByParamType(sourceTree, paramTypeFilter),
    [sourceTree, paramTypeFilter]
  );
  const visibleTree = useMemo(
    () => filterMapTreeByVisibility(typeTree, visFilterMode, visLevelFilter),
    [typeTree, visFilterMode, visLevelFilter]
  );
  const folderTree = useMemo(() => buildMapFolderTree(visibleTree), [visibleTree]);
  const sourceSections = useMemo(() => groupFolderTreesBySource(visibleTree), [visibleTree]);

  useEffect(() => {
    if (sourceFilter !== 'all' && sourceCounts[sourceFilter] === 0) {
      setSourceFilter('all');
    }
  }, [sourceFilter, sourceCounts]);

  // Expand small top-level trees automatically on load; keep large category trees tidy & collapsed.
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

  // Always keep ancestor folders of the active map expanded cleanly.
  useEffect(() => {
    const ancestors = findFolderPathsForMap(folderTree, selectedMapId);
    if (ancestors.length === 0) return;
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
  }, [folderTree, selectedMapId]);

  const handleToggleFolder = (path: string) => {
    setExpandedPaths((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  };

  const handleExpandAll = () => {
    const paths = new Set<string>(collectFolderPaths(folderTree));
    for (const sec of sourceSections) {
      for (const p of collectFolderPaths(sec.folders)) paths.add(`${sec.source}:${p}`);
    }
    setExpandedPaths(paths);
    setCollapsedSections(new Set());
  };

  const handleCollapseAll = () => {
    setExpandedPaths(new Set());
  };

  const toggleSection = (source: string) => {
    setCollapsedSections((prev) => {
      const next = new Set(prev);
      if (next.has(source)) next.delete(source);
      else next.add(source);
      return next;
    });
  };

  const sourceChips: Array<{ id: MapSourceFilter; label: string; hint: string }> = [
    { id: 'all', label: 'All', hint: 'Show all tables across loaded definitions, Blind scans, and Custom maps' },
    { id: 'definition', label: 'Defs', hint: 'External definition lens (XDF / A2L / OLS / DAMOS) overlaid on the loaded ROM' },
    { id: 'blind_scan', label: 'Blind', hint: 'Auto-detected tables from ROM Discovery (preserved even when loading or unloading XDF)' },
    { id: 'custom', label: 'Custom', hint: 'User-created tables or Binary Diff maps' },
  ];

  const filterChips: Array<{ id: MapParamTypeFilter; label: string }> = [
    { id: 'all', label: 'All' },
    { id: '2d', label: '2D' },
    { id: '1d', label: '1D' },
    { id: 'scalar', label: '1x1' },
  ];

  const forceExpandAll = mapFilter.trim().length > 0;
  const activeMap = useMemo(
    () => sourceFlatMaps.find((m) => m.id === selectedMapId) ?? null,
    [sourceFlatMaps, selectedMapId]
  );
  const activeMapSource = activeMap ? classifyMapSource(activeMap) : null;
  const showSeparatedSections = sourceFilter === 'all' && sourceSections.length > 1;

  return (
    <aside
      data-testid="drawer-map-explorer"
      style={{ '--kivi-panel-w': `${desktopWidth}px` } as React.CSSProperties}
      className={`absolute inset-y-0 left-0 md:left-11 z-40 flex w-[min(85vw,16.5rem)] flex-col overflow-hidden rounded-none kivi-panel-surface bg-kiviSurface lg:static lg:inset-y-auto lg:left-auto lg:z-auto lg:w-[var(--kivi-panel-w)] lg:shrink-0 lg:shadow-none lg:border-r lg:border-kiviBorder/60 ${
        suppressAnimation ? '' : animState === 'closing' ? 'kivi-anim-slide-left-out' : 'kivi-anim-slide-left-in'
      } ${collapsePreview ? 'opacity-55' : 'opacity-100'} ${isResizing || suppressAnimation ? 'transition-none' : 'transition-opacity duration-150'}`}
    >
      <div
        data-testid="panel-titlebar-map-explorer"
        className="flex h-9 shrink-0 items-center justify-between gap-2 bg-kiviSurface px-3 text-xs font-semibold uppercase tracking-wider text-kiviSecondary"
      >
        <span className="min-w-0 truncate whitespace-nowrap">Map Explorer</span>
        <div className="flex shrink-0 items-center gap-1">
          <span className="mr-0.5 font-sans text-[11px] font-normal text-kiviMuted tabular-nums">
            {totalMaps}
          </span>
          {folderTree.length > 0 && (
            <>
              <button
                type="button"
                onClick={handleExpandAll}
                aria-label="Expand all folders"
                title="Expand all folders"
                className="flex h-6 w-6 shrink-0 items-center justify-center rounded bg-kiviBg/70 text-kiviMuted transition-colors hover:bg-kiviElevated hover:text-kiviInk"
              >
                <ChevronsUpDown className="h-3 w-3" />
              </button>
              <button
                type="button"
                onClick={handleCollapseAll}
                aria-label="Collapse all folders"
                title="Collapse all folders"
                className="flex h-6 w-6 shrink-0 items-center justify-center rounded bg-kiviBg/70 text-kiviMuted transition-colors hover:bg-kiviElevated hover:text-kiviInk"
              >
                <ChevronsDownUp className="h-3 w-3" />
              </button>
            </>
          )}
          {onCreateMap && (
            <button
              type="button"
              onClick={onCreateMap}
              aria-label="Create new map definition"
              title="Create new map definition"
              className="flex h-6 w-6 shrink-0 items-center justify-center rounded bg-kiviBg/70 text-kiviSecondary transition-colors hover:bg-kiviElevated hover:text-kiviAccent"
            >
              <Plus className="h-3.5 w-3.5" />
            </button>
          )}
          {onClose && (
            <button
              type="button"
              aria-label="Close map explorer"
              onClick={onClose}
              className="flex h-6 w-6 shrink-0 items-center justify-center rounded text-kiviMuted transition-colors hover:bg-kiviElevated hover:text-kiviInk lg:hidden"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          )}
        </div>
      </div>

      <div className="space-y-1.5 border-b border-kiviBorder/50 px-2.5 pb-2 pt-1">
        <input
          type="text"
          aria-label="Filter maps"
          placeholder="Filter (AND, OR, NOT, cat:, unit:, addr:)..."
          title="Supports boolean expressions (AND, OR, NOT, -term, quotes) and prefixes: cat:, kind:, unit:, addr:"
          value={mapFilter}
          onChange={(e) => onChangeMapFilter(e.target.value)}
          className="w-full rounded border border-kiviBorder/70 bg-kiviBg px-2 py-1 text-[11px] text-kiviInk placeholder:text-kiviMuted focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-kiviAccent"
        />
        <div
          role="group"
          data-testid="map-source-filter"
          aria-label="Filter by map source"
          className="grid grid-cols-4 gap-1 text-[10px]"
        >
          {sourceChips.map((chip) => {
            const active = sourceFilter === chip.id;
            return (
              <button
                key={chip.id}
                type="button"
                data-testid={`source-chip-${chip.id}`}
                onClick={() => setSourceFilter(chip.id)}
                className={`min-w-0 truncate rounded border px-1 py-0.5 font-sans transition-colors tabular-nums whitespace-nowrap ${
                  active
                    ? 'border-kiviAccent/60 bg-kiviAccent/15 font-semibold text-kiviAccent'
                    : 'border-kiviBorder bg-kiviBg text-kiviMuted hover:text-kiviInk'
                }`}
                title={`${chip.label} (${sourceCounts[chip.id]}): ${chip.hint}`}
              >
                {chip.label} {sourceCounts[chip.id]}
              </button>
            );
          })}
        </div>
        <div
          role="group"
          aria-label="Filter by parameter dimension"
          className="grid grid-cols-4 gap-1 text-[10px]"
        >
          {filterChips.map((chip) => {
            const active = paramTypeFilter === chip.id;
            return (
              <button
                key={chip.id}
                type="button"
                onClick={() => setParamTypeFilter(chip.id)}
                className={`rounded border px-1 py-0.5 font-sans transition-colors tabular-nums whitespace-nowrap ${
                  active
                    ? 'border-kiviAccent/60 bg-kiviAccent/15 font-semibold text-kiviAccent'
                    : 'border-kiviBorder bg-kiviBg text-kiviMuted hover:text-kiviInk'
                }`}
              >
                {chip.label} {typeCounts[chip.id]}
              </button>
            );
          })}
        </div>
        <div
          role="group"
          data-testid="vis-level-filter"
          aria-label="Filter by visibility level"
          className="flex items-center gap-1 text-[10px]"
        >
          <span className="shrink-0 font-sans text-[9px] uppercase text-kiviMuted">Vis</span>
          {(['all', 'max', 'exact'] as VisFilterMode[]).map((mode) => (
            <button
              key={mode}
              type="button"
              onClick={() => setVisFilter(mode, visLevelFilter)}
              className={`min-w-0 flex-1 rounded border px-1 py-0.5 font-sans transition-colors whitespace-nowrap ${
                visFilterMode === mode
                  ? 'border-kiviAccent/60 bg-kiviAccent/15 font-semibold text-kiviAccent'
                  : 'border-kiviBorder bg-kiviBg text-kiviMuted hover:text-kiviInk'
              }`}
              title={
                mode === 'all'
                  ? 'Show all visibility levels'
                  : mode === 'max'
                    ? 'Show levels <= target'
                    : 'Show only exact level'
              }
            >
              {mode === 'all' ? 'All' : mode === 'max' ? '<=Lv' : '=Lv'}
            </button>
          ))}
          <select
            aria-label="Visibility level threshold"
            disabled={visFilterMode === 'all'}
            value={visLevelFilter}
            onChange={(e) => setVisFilter(visFilterMode, Number.parseInt(e.target.value, 10) || 0)}
            className="h-5 w-11 shrink-0 rounded border border-kiviBorder bg-kiviBg px-1 font-sans text-[10px] text-kiviInk tabular-nums disabled:opacity-40"
          >
            {Array.from({ length: 11 }, (_, lv) => (
              <option key={lv} value={lv}>
                {lv}
              </option>
            ))}
          </select>
        </div>
      </div>

      <div className="flex-1 overflow-y-auto p-2 space-y-2">
        {potentialMaps.length > 0 && (
          <div
            data-testid="explorer-potential-maps"
            className="rounded-lg border border-kiviWarn/40 bg-kiviWarn/5 p-1.5"
          >
            <button
              type="button"
              onClick={() => setPotentialOpen((v) => !v)}
              className="flex w-full items-center justify-between px-1 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-kiviWarn"
            >
              <span className="flex items-center gap-1">
                <ChevronRight
                  className={`h-3 w-3 shrink-0 transition-transform duration-150 ${
                    potentialOpen ? 'rotate-90' : ''
                  }`}
                />
                <Radar className="h-3 w-3 shrink-0" />
                <span>Candidate Regions</span>
              </span>
              <span className="font-sans tabular-nums">{potentialMaps.length}</span>
            </button>

            {potentialOpen && (
              <ul className="kivi-anim-reveal mt-1 max-h-40 space-y-0.5 overflow-y-auto">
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
                      className="flex min-w-0 flex-1 items-center justify-between gap-1 text-left text-kiviSecondary hover:text-kiviInk"
                    >
                      <span className="truncate">{cand.name_hint}</span>
                      <span className="shrink-0 font-sans text-[9px] text-kiviWarn tabular-nums">
                        {cand.rows}&times;{cand.cols}
                      </span>
                    </button>
                    {onPromotePotentialMap && (
                      <button
                        type="button"
                        aria-label={`Promote ${cand.name_hint} to map`}
                        title="Add candidate to Map Explorer"
                        onClick={() => onPromotePotentialMap(cand)}
                        className="shrink-0 rounded p-0.5 text-kiviWarn opacity-75 hover:bg-kiviWarn/20 hover:opacity-100"
                      >
                        <Plus className="h-3 w-3" />
                      </button>
                    )}
                  </li>
                ))}
              </ul>
            )}
          </div>
        )}

        {sourceFilter === 'blind_scan' && sourceCounts.blind_scan > 0 && onClearBlindMaps && (
          <div className="flex items-center justify-between rounded border border-kiviWarn/40 bg-kiviWarn/10 px-2 py-1 text-[10px]">
            <span className="font-semibold text-kiviWarn">
              Blind Scan ({sourceCounts.blind_scan})
            </span>
            <button
              type="button"
              data-testid="btn-clear-blind-maps"
              onClick={onClearBlindMaps}
              className="rounded border border-kiviWarn/40 px-1.5 py-0.5 text-[10px] font-medium text-kiviWarn hover:bg-kiviWarn/20"
            >
              Clear Blind
            </button>
          </div>
        )}

        {sourceFilter === 'definition' && sourceCounts.definition > 0 && onUnloadDefinitions && (
          <div className="flex items-center justify-between gap-2 rounded border border-kiviAccent/35 bg-kiviAccent/10 px-2 py-1 text-[10px]">
            <span className="truncate font-semibold text-kiviAccent">
              XDF Lens ({sourceCounts.definition})
            </span>
            <button
              type="button"
              data-testid="btn-unload-definitions"
              title="Close loaded XDF/definition overlay while keeping the active ROM and Blind/Custom maps open"
              onClick={onUnloadDefinitions}
              className="shrink-0 rounded border border-kiviAccent/45 px-1.5 py-0.5 text-[10px] font-medium text-kiviAccent hover:bg-kiviAccent/20"
            >
              Unload Defs
            </button>
          </div>
        )}

        {hasRom && mapsCount > 0 && (
          <div
            data-testid="explorer-verification-banner"
            className={`mb-2 rounded-md border px-2 py-1.5 text-[10px] ${
              !verificationVerdict
                ? 'border-kiviBorder bg-kiviBg/70 text-kiviSecondary'
                : verificationVerdict.match_level === 'verified'
                  ? 'border-kiviGreen/40 bg-kiviGreen/10 text-kiviGreen'
                  : verificationVerdict.match_level === 'warning' ||
                      verificationVerdict.match_level === 'inconclusive'
                    ? 'border-kiviWarn/40 bg-kiviWarn/10 text-kiviWarn'
                    : 'border-kiviRed/40 bg-kiviRed/10 text-kiviRed'
            }`}
          >
            <div className="flex items-center justify-between gap-1.5">
              <span className="inline-flex min-w-0 items-center gap-1 font-semibold">
                {verificationVerdict?.match_level === 'verified' ? (
                  <ShieldCheck className="h-3.5 w-3.5 shrink-0" />
                ) : (
                  <ShieldAlert className="h-3.5 w-3.5 shrink-0" />
                )}
                <span className="truncate">
                  {verificationVerdict
                    ? verificationVerdict.match_level === 'verified'
                      ? `Verified (${verificationVerdict.tables_smooth}/${verificationVerdict.tables_total})`
                      : verificationVerdict.match_level === 'warning'
                        ? `Partial Match (${verificationVerdict.tables_smooth}/${verificationVerdict.tables_total})`
                        : verificationVerdict.match_level === 'mismatch'
                          ? `Mismatch (${verificationVerdict.tables_smooth}/${verificationVerdict.tables_total} smooth)`
                          : `Inconclusive (${verificationVerdict.tables_smooth}/${verificationVerdict.tables_total})`
                    : 'Definitions not yet verified'}
                </span>
              </span>
              <button
                type="button"
                data-testid="btn-verify-definitions"
                onClick={() => void verifyWorkspaceDefinitions()}
                className="shrink-0 cursor-pointer rounded border border-current/35 px-1.5 py-0.5 text-[9px] font-semibold hover:bg-white/10 focus-visible:outline-2 focus-visible:outline-kiviAccent"
              >
                {verificationVerdict ? 'Re-verify' : 'Verify'}
              </button>
            </div>
            {xdfSignatureMatch?.has_signatures && (
              <div
                data-testid="explorer-signature-badge"
                title={
                  xdfSignatureMatch.matched_patch_names.length > 0
                    ? `Matched patches: ${xdfSignatureMatch.matched_patch_names.join(', ')}`
                    : 'No default signature patch bytes matched this ROM'
                }
                className={`mt-1 flex items-center justify-between gap-1 rounded border px-1.5 py-0.5 font-sans text-[9px] ${
                  xdfSignatureMatch.matched
                    ? 'border-kiviGreen/40 bg-kiviGreen/10 text-kiviGreen'
                    : 'border-kiviRed/40 bg-kiviRed/10 text-kiviRed'
                }`}
              >
                <span className="truncate">
                  Def Signature: {xdfSignatureMatch.matched ? 'Matched' : 'Mismatch'}
                </span>
                <span className="shrink-0 tabular-nums">
                  {xdfSignatureMatch.matched_patch_names.length} hit(s)
                </span>
              </div>
            )}
          </div>
        )}

        {folderTree.length === 0 ? (
          <div className="flex flex-col items-center justify-center p-6 text-center text-xs text-kiviMuted">
            <FileCode className="mb-2 h-8 w-8 text-kiviMuted opacity-50" />
            <p>{mapsCount === 0 ? 'No map definitions loaded.' : 'No map matches the current filter.'}</p>
            <p className="mt-1 text-[11px] text-kiviMuted">
              {mapsCount === 0 ? 'Import XDF, A2L, INI, or run Auto-Scan from the Activity Rail.' : ''}
            </p>
          </div>
        ) : showSeparatedSections ? (
          <div className="space-y-2.5">
            {sourceSections.map((sec) => {
              const isSectionCollapsed = !forceExpandAll && collapsedSections.has(sec.source) && activeMapSource !== sec.source;
              const toneClass =
                sec.source === 'blind_scan'
                  ? 'border-kiviWarn/40 bg-kiviWarn/5'
                  : sec.source === 'custom'
                    ? 'border-kiviAccent/30 bg-kiviAccent/5'
                    : 'border-kiviBorder/70 bg-kiviBg/50';
              const headerTextClass =
                sec.source === 'blind_scan'
                  ? 'text-kiviWarn'
                  : sec.source === 'custom'
                    ? 'text-kiviAccent'
                    : 'text-kiviSecondary';
              return (
                <div
                  key={sec.source}
                  data-testid={`explorer-section-${sec.source}`}
                  className={`rounded-md border p-1 ${toneClass}`}
                >
                  <div className="flex items-center justify-between gap-1 px-1 py-0.5">
                    <button
                      type="button"
                      onClick={() => toggleSection(sec.source)}
                      aria-expanded={!isSectionCollapsed}
                      className={`flex min-w-0 flex-1 items-center gap-1 text-left text-[10px] font-semibold uppercase tracking-wider ${headerTextClass}`}
                    >
                      <ChevronRight
                        className={`h-3 w-3 shrink-0 transition-transform duration-150 ${
                          isSectionCollapsed ? '' : 'rotate-90'
                        }`}
                      />
                      <span className="truncate">{sec.label}</span>
                      <span className="ml-auto font-sans text-[10px] tabular-nums">
                        {sec.totalCount}
                      </span>
                    </button>
                    {sec.source === 'blind_scan' && onClearBlindMaps && (
                      <button
                        type="button"
                        data-testid="btn-clear-blind-maps"
                        onClick={onClearBlindMaps}
                        title="Clear Blind Scan maps from Map Explorer without unloading XDF definitions"
                        className="shrink-0 rounded border border-kiviWarn/40 px-1.5 py-0.5 text-[9px] font-semibold text-kiviWarn hover:bg-kiviWarn/20"
                      >
                        Clear
                      </button>
                    )}
                  </div>
                  {!isSectionCollapsed && (
                    <div className="mt-1 space-y-1">
                      {sec.folders.map((folder) => (
                        <FolderBranch
                          key={`${sec.source}:${folder.id}`}
                          node={folder}
                          depth={0}
                          expandedPaths={expandedPaths}
                          forceExpandAll={forceExpandAll}
                          onToggleFolder={handleToggleFolder}
                          selectedMapId={selectedMapId}
                          onSelectMap={onSelectMap}
                          onOpenMapInSplit={onOpenMapInSplit}
                          onEditMap={onEditMap}
                          onDeleteMap={onDeleteMap}
                        />
                      ))}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        ) : (
          <div className="space-y-1">
            {folderTree.map((folder) => (
              <FolderBranch
                key={folder.id}
                node={folder}
                depth={0}
                expandedPaths={expandedPaths}
                forceExpandAll={forceExpandAll}
                onToggleFolder={handleToggleFolder}
                selectedMapId={selectedMapId}
                onSelectMap={onSelectMap}
                onOpenMapInSplit={onOpenMapInSplit}
                onEditMap={onEditMap}
                onDeleteMap={onDeleteMap}
              />
            ))}
          </div>
        )}
      </div>
    </aside>
  );
});
