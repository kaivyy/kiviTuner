/**
 * Grouping model for the map sidebar.
 *
 * ## Why a tree
 *
 * Calibration definitions group maps into a category tree rather than a flat list.
 * A flat list of 300 maps is unusable; grouped by category it is navigable.
 * The XDF already carries the category, so the information is present — it was
 * simply not being used.
 *
 * ## Deterministic order
 *
 * Categories sort alphabetically, maps sort by name within a category. A
 * definition that loads twice must present identically, or the user loses their
 * place between sessions.
 */

import type { MapDef, VisFilterMode } from '../../types/kivi.ts';
import { buildMapDefSearchPredicate } from './searchSyntax.ts';

export type { VisFilterMode };

/** Origin filter separating Definition files (`definition`), Blind scans (`blind_scan`), and Custom/Diff maps (`custom`). */
export type MapSourceFilter = 'all' | 'definition' | 'blind_scan' | 'custom';

export const MAP_SOURCE_LABELS: Record<Exclude<MapSourceFilter, 'all'>, string> = {
  definition: 'Definitions',
  blind_scan: 'Blind Scan',
  custom: 'Custom / Diff',
};

const SOURCE_ORDER: Array<Exclude<MapSourceFilter, 'all'>> = [
  'definition',
  'blind_scan',
  'custom',
];

/** Determines whether a map belongs to loaded definitions, blind scans, or user/diff creations. */
export function classifyMapSource(map: MapDef): Exclude<MapSourceFilter, 'all'> {
  if (
    map.origin === 'definition' ||
    map.origin === 'blind_scan' ||
    map.origin === 'custom' ||
    map.origin === 'diff_inferred'
  ) {
    return map.origin === 'diff_inferred' ? 'custom' : map.origin;
  }
  if (map.origin === 'blind_v3' || map.origin === 'blind_draft' || map.origin === 'zero_xdf') {
    return 'blind_scan';
  }
  const idLower = map.id.toLowerCase();
  const catLower = (map.category ?? '').toLowerCase();
  if (
    idLower.startsWith('blind_') ||
    idLower.startsWith('v3_tbl_') ||
    idLower.startsWith('v3_lim_') ||
    idLower.startsWith('v3_dtc_') ||
    idLower.startsWith('cand_') ||
    idLower.startsWith('similar_') ||
    idLower.startsWith('migrated_') ||
    catLower.startsWith('auto-detected') ||
    catLower === 'similar maps' ||
    catLower === 'migrated maps'
  ) {
    return 'blind_scan';
  }
  if (
    idLower.startsWith('map_hex_') ||
    idLower.startsWith('map_custom_') ||
    idLower.startsWith('diff_') ||
    catLower === 'custom tables' ||
    catLower === 'discovered' ||
    catLower === 'diff regions'
  ) {
    return 'custom';
  }
  return 'definition';
}

export function countMapsBySource(maps: MapDef[]): Record<MapSourceFilter, number> {
  const counts: Record<MapSourceFilter, number> = {
    all: maps.length,
    definition: 0,
    blind_scan: 0,
    custom: 0,
  };
  for (const m of maps) {
    counts[classifyMapSource(m)]++;
  }
  return counts;
}

export function filterMapTreeBySource(
  groups: MapTreeGroup[],
  source: MapSourceFilter
): MapTreeGroup[] {
  if (source === 'all') return groups;
  const out: MapTreeGroup[] = [];
  for (const g of groups) {
    const hits = g.maps.filter((m) => classifyMapSource(m) === source);
    if (hits.length > 0) {
      out.push({ category: g.category, maps: hits });
    }
  }
  return out;
}

/** One category node holding its maps. */
export interface MapTreeGroup {
  /** Category name, or `Uncategorised` when the XDF gave none. */
  category: string;
  maps: MapDef[];
}

/** Label used when a map has no category. */
export const UNCATEGORISED = 'Uncategorised';

const NATURAL_COLLATOR = new Intl.Collator('en', { numeric: true, sensitivity: 'base' });

function folderBucketRank(name: string): number {
  if (name === UNCATEGORISED) return 5;
  const low = name.trim().toLowerCase();
  if (low === 'unused & flat') return 4;
  if (low === 'unclassified' || low === 'unknown' || low === 'unknown / unclassified') return 3;
  if (low === 'diagnostics & dtc') return 2;
  if (low === 'suspected') return 1;
  return 0;
}

function compareFolderNames(a: string, b: string): number {
  const rankDiff = folderBucketRank(a) - folderBucketRank(b);
  if (rankDiff !== 0) return rankDiff;
  return NATURAL_COLLATOR.compare(a, b);
}

/**
 * Group maps by their `category` field.
 *
 * An empty or whitespace-only category is treated as uncategorised rather than
 * becoming a group named `""`.
 */
export function groupMapsByCategory(maps: MapDef[]): MapTreeGroup[] {
  const buckets = new Map<string, MapDef[]>();

  for (const map of maps) {
    const raw = (map.category ?? '').trim();
    const key = raw === '' ? UNCATEGORISED : raw;
    const list = buckets.get(key);
    if (list) {
      list.push(map);
    } else {
      buckets.set(key, [map]);
    }
  }

  const groups: MapTreeGroup[] = [];
  for (const [category, list] of buckets) {
    // Sort a copy so the caller's array is untouched.
    const sorted = [...list].sort((a, b) => NATURAL_COLLATOR.compare(a.name, b.name));
    groups.push({ category, maps: sorted });
  }

  groups.sort((a, b) => compareFolderNames(a.category, b.category));

  return groups;
}

/**
 * Filter groups by a free-text query.
 *
 * Matches the map name case-insensitively. A group with no surviving map is
 * dropped so the tree does not show empty branches.
 */
export function filterMapTree(
  groups: MapTreeGroup[],
  query: string,
  mode: 'simple' | 'advanced' = 'advanced'
): MapTreeGroup[] {
  const trimmed = query.trim();
  if (trimmed === '') return groups;

  const matches = buildMapDefSearchPredicate(trimmed, mode);
  const out: MapTreeGroup[] = [];
  for (const g of groups) {
    const hits = g.maps.filter(matches);
    if (hits.length > 0) {
      out.push({ category: g.category, maps: hits });
    }
  }
  return out;
}

/** Filters grouped tree by XDF visibility level (`all`, `exact`, or `max` <= level), dropping empty branches. */
export function filterMapTreeByVisibility(
  groups: MapTreeGroup[],
  mode: VisFilterMode,
  level: number
): MapTreeGroup[] {
  if (mode === 'all') return groups;
  const target = Math.max(0, Math.min(10, Math.trunc(level)));
  const out: MapTreeGroup[] = [];
  for (const g of groups) {
    const hits = g.maps.filter((m) => {
      const vis = m.vis_level ?? 0;
      return mode === 'exact' ? vis === target : vis <= target;
    });
    if (hits.length > 0) {
      out.push({ category: g.category, maps: hits });
    }
  }
  return out;
}

/** Parameter dimension filter separating 2D tables, 1D curves, and 1x1 scalars. */
export type MapParamTypeFilter = 'all' | '2d' | '1d' | 'scalar';

/** Classify a `MapDef` into `2d`, `1d`, or `scalar` (`1x1`). */
export function classifyMapParamType(map: MapDef): Exclude<MapParamTypeFilter, 'all'> {
  if (map.rows <= 1 && map.cols <= 1) return 'scalar';
  if (map.rows <= 1 || map.cols <= 1) return '1d';
  return '2d';
}

/** Count maps per parameter type category without mutating the input list. */
export function countMapsByParamType(maps: MapDef[]): Record<MapParamTypeFilter, number> {
  const counts: Record<MapParamTypeFilter, number> = {
    all: maps.length,
    '2d': 0,
    '1d': 0,
    scalar: 0,
  };
  for (const m of maps) {
    counts[classifyMapParamType(m)]++;
  }
  return counts;
}

/** Filters grouped tree by parameter dimension (`all`, `2d`, `1d`, `scalar`), dropping empty branches. */
export function filterMapTreeByParamType(
  groups: MapTreeGroup[],
  kind: MapParamTypeFilter
): MapTreeGroup[] {
  if (kind === 'all') return groups;
  const out: MapTreeGroup[] = [];
  for (const g of groups) {
    const hits = g.maps.filter((m) => classifyMapParamType(m) === kind);
    if (hits.length > 0) {
      out.push({ category: g.category, maps: hits });
    }
  }
  return out;
}

/** Total map count across groups, for the sidebar header. */
export function countMaps(groups: MapTreeGroup[]): number {
  return groups.reduce((n, g) => n + g.maps.length, 0);
}

/** Hierarchical folder node rendered by Map Explorer. */
export interface MapFolderNode {
  id: string;
  name: string;
  path: string;
  folders: MapFolderNode[];
  maps: MapDef[];
  totalCount: number;
}

/** Splits XDF / category paths (`Fuel / Main`, `Boost > Limiters`) into clean folder segments. */
export function splitCategoryPath(category: string): string[] {
  const trimmed = category.trim();
  if (!trimmed || trimmed === UNCATEGORISED) return [UNCATEGORISED];
  const parts = trimmed
    .split(/\s*(?:\/|>|\\|\|)\s*/)
    .map((p) => p.trim())
    .filter((p) => p.length > 0);
  return parts.length > 0 ? parts : [UNCATEGORISED];
}

interface MutableFolder {
  name: string;
  path: string;
  children: Map<string, MutableFolder>;
  maps: MapDef[];
}

function finalizeFolderNode(node: MutableFolder): MapFolderNode {
  const folders = Array.from(node.children.values()).map(finalizeFolderNode);
  folders.sort((a, b) => compareFolderNames(a.name, b.name));
  const maps = [...node.maps].sort((a, b) => NATURAL_COLLATOR.compare(a.name, b.name));
  const totalCount = maps.length + folders.reduce((sum, f) => sum + f.totalCount, 0);
  return {
    id: node.path,
    name: node.name,
    path: node.path,
    folders,
    maps,
    totalCount,
  };
}

/** Builds a nested folder hierarchy from category groups while keeping `Uncategorised` last. */
export function buildMapFolderTree(groups: MapTreeGroup[]): MapFolderNode[] {
  const roots = new Map<string, MutableFolder>();

  for (const group of groups) {
    const segments = splitCategoryPath(group.category);
    let currentMap = roots;
    let currentNode: MutableFolder | null = null;
    let pathAcc = '';

    for (const seg of segments) {
      pathAcc = pathAcc ? `${pathAcc}/${seg}` : seg;
      let next = currentMap.get(seg);
      if (!next) {
        next = {
          name: seg,
          path: pathAcc,
          children: new Map<string, MutableFolder>(),
          maps: [],
        };
        currentMap.set(seg, next);
      }
      currentNode = next;
      currentMap = next.children;
    }

    if (currentNode) {
      currentNode.maps.push(...group.maps);
    }
  }

  const out = Array.from(roots.values()).map(finalizeFolderNode);
  out.sort((a, b) => compareFolderNames(a.name, b.name));
  return out;
}

/** Collects every folder path in the tree for Expand All / filter expansion. */
export function collectFolderPaths(nodes: MapFolderNode[]): string[] {
  const paths: string[] = [];
  const walk = (list: MapFolderNode[]) => {
    for (const node of list) {
      paths.push(node.path);
      if (node.folders.length > 0) walk(node.folders);
    }
  };
  walk(nodes);
  return paths;
}

/** Returns all ancestor folder paths containing `mapId`, used to reveal the selected map. */
export function findFolderPathsForMap(nodes: MapFolderNode[], mapId: string | null): string[] {
  if (!mapId) return [];
  for (const node of nodes) {
    if (node.maps.some((m) => m.id === mapId)) {
      return [node.path];
    }
    const sub = findFolderPathsForMap(node.folders, mapId);
    if (sub.length > 0) {
      return [node.path, ...sub];
    }
  }
  return [];
}

export interface MapSourceSection {
  source: Exclude<MapSourceFilter, 'all'>;
  label: string;
  folders: MapFolderNode[];
  totalCount: number;
}

/**
 * Strips the redundant leading `Auto-Detected` segment when displaying Blind Scan maps
 * inside Map Explorer (which already groups them under the `Blind Scan` source).
 */
export function stripRedundantBlindCategoryPrefix(category: string): string {
  const segments = splitCategoryPath(category);
  if (segments.length > 0 && segments[0].toLowerCase() === 'auto-detected') {
    const rest = segments.slice(1);
    return rest.length > 0 ? rest.join(' / ') : 'Unclassified';
  }
  return segments.join(' / ');
}

function buildSourceFolderTree(
  groups: MapTreeGroup[],
  source: Exclude<MapSourceFilter, 'all'>
): MapFolderNode[] {
  if (source !== 'blind_scan') {
    return buildMapFolderTree(groups);
  }
  const normalized = new Map<string, MapDef[]>();
  for (const g of groups) {
    const cleanCat = stripRedundantBlindCategoryPrefix(g.category);
    const bucket = normalized.get(cleanCat);
    if (bucket) {
      bucket.push(...g.maps);
    } else {
      normalized.set(cleanCat, [...g.maps]);
    }
  }
  const cleanGroups: MapTreeGroup[] = [];
  for (const [category, maps] of normalized) {
    cleanGroups.push({ category, maps });
  }
  return buildMapFolderTree(cleanGroups);
}

/** Builds independent folder trees per origin (`definition`, `blind_scan`, `custom`) so categories never collide. */
export function groupFolderTreesBySource(groups: MapTreeGroup[]): MapSourceSection[] {
  const sections: MapSourceSection[] = [];
  for (const source of SOURCE_ORDER) {
    const sourceGroups = filterMapTreeBySource(groups, source);
    if (sourceGroups.length === 0) continue;
    const folders = buildSourceFolderTree(sourceGroups, source);
    const totalCount = folders.reduce((sum, f) => sum + f.totalCount, 0);
    sections.push({
      source,
      label: MAP_SOURCE_LABELS[source],
      folders,
      totalCount,
    });
  }
  return sections;
}

export interface SidebarTreeModel {
  sourceCounts: Record<MapSourceFilter, number>;
  typeCounts: Record<MapParamTypeFilter, number>;
  filteredCount: number;
  activeMap: MapDef | null;
  activeMapSource: Exclude<MapSourceFilter, 'all'> | null;
  showSeparatedSections: boolean;
  folderTree: MapFolderNode[];
  sourceSections: MapSourceSection[];
}

/**
 * Computes source counts, type counts, filtered folder tree / source sections in a single merged pass.
 */
export function computeSidebarTreeModel(
  mapTree: MapTreeGroup[],
  sourceFilter: MapSourceFilter,
  paramTypeFilter: MapParamTypeFilter,
  visFilterMode: VisFilterMode,
  visLevelFilter: number,
  selectedMapId: string | null
): SidebarTreeModel {
  const sourceCounts: Record<MapSourceFilter, number> = {
    all: 0,
    definition: 0,
    blind_scan: 0,
    custom: 0,
  };
  const typeCounts: Record<MapParamTypeFilter, number> = {
    all: 0,
    '2d': 0,
    '1d': 0,
    scalar: 0,
  };

  let activeMap: MapDef | null = null;
  let activeMapSource: Exclude<MapSourceFilter, 'all'> | null = null;
  let filteredCount = 0;
  const visTarget = Math.max(0, Math.min(10, Math.trunc(visLevelFilter)));
  const checkVis = visFilterMode !== 'all';

  const groupsBySource: Record<Exclude<MapSourceFilter, 'all'>, MapTreeGroup[]> = {
    definition: [],
    blind_scan: [],
    custom: [],
  };
  const mergedGroups: MapTreeGroup[] = [];

  for (const group of mapTree) {
    let defHits: MapDef[] | null = null;
    let blindHits: MapDef[] | null = null;
    let customHits: MapDef[] | null = null;
    let singleHits: MapDef[] | null = null;

    for (const m of group.maps) {
      const src = classifyMapSource(m);
      sourceCounts.all += 1;
      sourceCounts[src] += 1;

      if (sourceFilter !== 'all' && src !== sourceFilter) {
        continue;
      }

      if (m.id === selectedMapId) {
        activeMap = m;
        activeMapSource = src;
      }

      const kind = classifyMapParamType(m);
      typeCounts.all += 1;
      typeCounts[kind] += 1;

      if (paramTypeFilter !== 'all' && kind !== paramTypeFilter) {
        continue;
      }

      if (checkVis) {
        const vis = m.vis_level ?? 0;
        const ok = visFilterMode === 'exact' ? vis === visTarget : vis <= visTarget;
        if (!ok) continue;
      }

      if (sourceFilter === 'all') {
        if (src === 'definition') (defHits ??= []).push(m);
        else if (src === 'blind_scan') (blindHits ??= []).push(m);
        else (customHits ??= []).push(m);
      }
      (singleHits ??= []).push(m);
      filteredCount += 1;
    }

    if (singleHits) {
      mergedGroups.push({ category: group.category, maps: singleHits });
    }
    if (sourceFilter === 'all') {
      if (defHits) groupsBySource.definition.push({ category: group.category, maps: defHits });
      if (blindHits) groupsBySource.blind_scan.push({ category: group.category, maps: blindHits });
      if (customHits) groupsBySource.custom.push({ category: group.category, maps: customHits });
    }
  }

  let presentSourceCount = 0;
  for (const src of SOURCE_ORDER) {
    if (groupsBySource[src].length > 0) presentSourceCount += 1;
  }
  const showSeparatedSections = sourceFilter === 'all' && presentSourceCount > 1;

  if (showSeparatedSections) {
    const sourceSections: MapSourceSection[] = [];
    for (const src of SOURCE_ORDER) {
      const srcGroups = groupsBySource[src];
      if (srcGroups.length === 0) continue;
      const folders = buildSourceFolderTree(srcGroups, src);
      const totalCount = folders.reduce((sum, f) => sum + f.totalCount, 0);
      sourceSections.push({
        source: src,
        label: MAP_SOURCE_LABELS[src],
        folders,
        totalCount,
      });
    }
    return {
      sourceCounts,
      typeCounts,
      filteredCount,
      activeMap,
      activeMapSource,
      showSeparatedSections: true,
      folderTree: [],
      sourceSections,
    };
  }

  const singleBlindSource =
    sourceFilter === 'blind_scan' ||
    (sourceFilter === 'all' &&
      groupsBySource.blind_scan.length > 0 &&
      groupsBySource.definition.length === 0 &&
      groupsBySource.custom.length === 0);

  return {
    sourceCounts,
    typeCounts,
    filteredCount,
    activeMap,
    activeMapSource,
    showSeparatedSections: false,
    folderTree: singleBlindSource
      ? buildSourceFolderTree(mergedGroups, 'blind_scan')
      : buildMapFolderTree(mergedGroups),
    sourceSections: [],
  };
}

export type FlatSidebarRow =
  | {
      kind: 'section';
      key: string;
      source: Exclude<MapSourceFilter, 'all'>;
      label: string;
      totalCount: number;
      isCollapsed: boolean;
    }
  | {
      kind: 'folder';
      key: string;
      node: MapFolderNode;
      depth: number;
      isOpen: boolean;
      togglePath: string;
    }
  | {
      kind: 'map';
      key: string;
      map: MapDef;
      depth: number;
    };

/** Flattens visible sections, open folders, and maps into one contiguous linear array for O(1) viewport slicing. */
export function flattenVisibleTreeRows(
  model: Pick<SidebarTreeModel, 'showSeparatedSections' | 'folderTree' | 'sourceSections' | 'activeMapSource'>,
  expandedPaths: Set<string>,
  collapsedSections: Set<string>,
  forceExpandAll: boolean
): FlatSidebarRow[] {
  const rows: FlatSidebarRow[] = [];

  const appendBranch = (nodes: MapFolderNode[], depth: number, keyPrefix: string) => {
    for (const node of nodes) {
      const isOpen = forceExpandAll || expandedPaths.has(node.path);
      rows.push({
        kind: 'folder',
        key: `${keyPrefix}folder:${node.path}`,
        node,
        depth,
        isOpen,
        togglePath: node.path,
      });
      if (!isOpen) continue;
      if (node.folders.length > 0) {
        appendBranch(node.folders, depth + 1, keyPrefix);
      }
      for (const m of node.maps) {
        rows.push({
          kind: 'map',
          key: `${keyPrefix}map:${m.id}`,
          map: m,
          depth: depth + 1,
        });
      }
    }
  };

  if (model.showSeparatedSections) {
    for (const sec of model.sourceSections) {
      const isCollapsed =
        !forceExpandAll &&
        collapsedSections.has(sec.source) &&
        model.activeMapSource !== sec.source;
      rows.push({
        kind: 'section',
        key: `sec:${sec.source}`,
        source: sec.source,
        label: sec.label,
        totalCount: sec.totalCount,
        isCollapsed,
      });
      if (!isCollapsed) {
        appendBranch(sec.folders, 0, `${sec.source}:`);
      }
    }
  } else {
    appendBranch(model.folderTree, 0, '');
  }

  return rows;
}

export interface FlatTreeIndex {
  rows: FlatSidebarRow[];
  mapIndexById: Map<string, number>;
  rowIndexByKey: Map<string, number>;
}

export interface VisibleFlatRowSlice {
  rows: FlatSidebarRow[];
  startIndex: number;
  endIndex: number;
  topOffset: number;
  totalHeight: number;
}

/** Builds pre-indexed flat tree rows for O(1) map-ID and row-key lookups. */
export function buildFlatTreeIndex(
  model: Pick<SidebarTreeModel, 'showSeparatedSections' | 'folderTree' | 'sourceSections' | 'activeMapSource'>,
  expandedPaths: Set<string>,
  collapsedSections: Set<string>,
  forceExpandAll: boolean
): FlatTreeIndex {
  const rows = flattenVisibleTreeRows(model, expandedPaths, collapsedSections, forceExpandAll);
  const mapIndexById = new Map<string, number>();
  const rowIndexByKey = new Map<string, number>();
  for (let i = 0; i < rows.length; i++) {
    const row = rows[i];
    rowIndexByKey.set(row.key, i);
    if (row.kind === 'map' && !mapIndexById.has(row.map.id)) {
      mapIndexById.set(row.map.id, i);
    }
  }
  return { rows, mapIndexById, rowIndexByKey };
}

/** Slices the visible viewport window from a prebuilt `FlatTreeIndex` in O(k) viewport height. */
export function collectVisibleFlatRows(
  index: FlatTreeIndex,
  scrollTop: number,
  viewportHeight: number,
  rowHeight: number,
  overscan: number,
  shouldVirtualize: boolean = true
): VisibleFlatRowSlice {
  const { rows } = index;
  const totalHeight = rows.length * rowHeight;
  if (!shouldVirtualize) {
    return {
      rows,
      startIndex: 0,
      endIndex: rows.length,
      topOffset: 0,
      totalHeight,
    };
  }
  const effViewport = viewportHeight > 0 ? viewportHeight : 520;
  const maxScroll = Math.max(0, totalHeight - effViewport);
  const clamped = Math.min(Math.max(0, scrollTop), maxScroll);
  const startIndex = Math.max(0, Math.floor(clamped / rowHeight) - overscan);
  const capacity = Math.ceil(effViewport / rowHeight) + overscan * 2;
  const endIndex = Math.min(rows.length, startIndex + capacity);
  return {
    rows: rows.slice(startIndex, endIndex),
    startIndex,
    endIndex,
    topOffset: startIndex * rowHeight,
    totalHeight,
  };
}

export interface TreeAncestorIndex {
  ancestorsById: Map<string, string[]>;
  sourceById: Map<string, Exclude<MapSourceFilter, 'all'>>;
}

/** Precomputes ancestor folder paths and active source section per map ID in one pass. */
export function buildTreeAncestorIndex(
  folderTree: MapFolderNode[],
  sourceSections: MapSourceSection[]
): TreeAncestorIndex {
  const ancestorsById = new Map<string, string[]>();
  const sourceById = new Map<string, Exclude<MapSourceFilter, 'all'>>();

  const walk = (
    nodes: MapFolderNode[],
    trail: string[],
    sectionSource: Exclude<MapSourceFilter, 'all'> | null
  ) => {
    for (const node of nodes) {
      const nextTrail = [...trail, node.path];
      for (const m of node.maps) {
        ancestorsById.set(m.id, nextTrail);
        sourceById.set(m.id, sectionSource ?? classifyMapSource(m));
      }
      if (node.folders.length > 0) {
        walk(node.folders, nextTrail, sectionSource);
      }
    }
  };

  if (sourceSections.length > 0) {
    for (const sec of sourceSections) {
      walk(sec.folders, [], sec.source);
    }
  } else {
    walk(folderTree, [], null);
  }

  return { ancestorsById, sourceById };
}
