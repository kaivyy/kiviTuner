import { invoke } from '@tauri-apps/api/core';
import { isDesktopApp } from '../bridge/romBridge.ts';
import type {
  Definitions,
  MapDef,
  XdfMergeDef,
} from '../../types/kivi.ts';
import { definitionsToWorkspaceMaps, parseXdfFull } from '../xdfParser.ts';

export type XdfMergeAction = 'add' | 'overwrite' | 'skip';

export interface XdfMergePreviewEntry {
  kind: string;
  item_id: string;
  name: string;
  existing_name: string | null;
  action: XdfMergeAction;
}

export interface XdfResolveIncludesOutcome {
  payload: {
    maps: MapDef[];
    header?: Definitions['header'];
    patches?: Definitions['patches'];
    checksums?: Definitions['checksums'];
    functions?: Definitions['functions'];
    lookup_tables?: Definitions['lookup_tables'];
    sync_groups?: Definitions['sync_groups'];
    includes?: Definitions['includes'];
    include_overrides?: Definitions['include_overrides'];
    merges?: Definitions['merges'];
  };
  warnings: string[];
}

export interface XdfApplyMergeOutcome {
  merged_count: number;
  payload: XdfResolveIncludesOutcome['payload'];
  maps_revision: number;
}

export function previewXdfMergeTs(target: Definitions, incoming: Definitions): XdfMergePreviewEntry[] {
  const out: XdfMergePreviewEntry[] = [];
  const tGuid = target.header?.def_guid?.trim();
  const iGuid = incoming.header?.def_guid?.trim();
  if (tGuid && iGuid && tGuid.toLowerCase() === iGuid.toLowerCase()) {
    out.push({
      kind: 'guid_collision',
      item_id: iGuid,
      name: `Matching DEFGUID ${iGuid} (target and incoming share definition GUID)`,
      existing_name: target.header?.title ?? null,
      action: 'skip',
    });
  }
  const pushList = <T>(
    kind: string,
    incomingList: T[] | undefined,
    existingList: T[] | undefined,
    getId: (item: T) => string,
    getName: (item: T) => string
  ) => {
    for (const item of incomingList ?? []) {
      const id = getId(item);
      const match = (existingList ?? []).find((x) => getId(x) === id);
      out.push({
        kind,
        item_id: id,
        name: getName(item),
        existing_name: match ? getName(match) : null,
        action: match ? 'overwrite' : 'add',
      });
    }
  };
  pushList('table', incoming.maps, target.maps, (m) => m.unique_id || m.id, (m) => m.name);
  pushList('constant', incoming.constants, target.constants, (c) => c.unique_id || c.id, (c) => c.name);
  pushList('flag', incoming.flags, target.flags, (f) => f.unique_id || f.id, (f) => f.name);
  pushList('function', incoming.functions, target.functions, (f) => f.unique_id || f.id, (f) => f.name);
  pushList('checksum', incoming.checksums, target.checksums, (c) => c.id, (c) => c.name);
  pushList('sync_group', incoming.sync_groups, target.sync_groups, (s) => s.name.toLowerCase(), (s) => s.name);
  pushList('lookup_table', incoming.lookup_tables, target.lookup_tables, (l) => l.id, (l) => l.title || l.id);
  return out;
}

export function applyXdfMergeTs(
  target: Definitions,
  incoming: Definitions,
  sourceFile: string,
  overwriteExisting = true,
  selectedIds?: string[] | null
): number {
  const allow = (id: string) => !selectedIds || selectedIds.includes(id);
  let merged = 0;
  const mergeVec = <T>(
    dest: T[],
    src: T[] | undefined,
    getId: (item: T) => string
  ) => {
    for (const item of src ?? []) {
      const id = getId(item);
      if (!allow(id)) continue;
      const idx = dest.findIndex((x) => getId(x) === id);
      if (idx >= 0) {
        if (overwriteExisting) {
          dest[idx] = item;
          merged++;
        }
      } else {
        dest.push(item);
        merged++;
      }
    }
  };
  mergeVec(target.maps, incoming.maps, (m) => m.unique_id || m.id);
  mergeVec(target.constants, incoming.constants, (c) => c.unique_id || c.id);
  mergeVec(target.flags, incoming.flags, (f) => f.unique_id || f.id);
  target.functions = target.functions ?? [];
  mergeVec(target.functions, incoming.functions, (f) => f.unique_id || f.id);
  target.checksums = target.checksums ?? [];
  mergeVec(target.checksums, incoming.checksums, (c) => c.id);
  target.sync_groups = target.sync_groups ?? [];
  mergeVec(target.sync_groups, incoming.sync_groups, (s) => s.name.toLowerCase());
  target.lookup_tables = target.lookup_tables ?? [];
  mergeVec(target.lookup_tables, incoming.lookup_tables, (l) => l.id);

  if (merged > 0) {
    target.merges = target.merges ?? [];
    const mergeRec: XdfMergeDef = {
      file: sourceFile,
      guid: incoming.header?.def_guid ?? '',
      maps: [],
    };
    target.merges.push(mergeRec);
  }
  return merged;
}

export async function bridgeResolveXdfIncludes(
  rootXml: string,
  baseDir?: string | null,
  includeFiles?: Record<string, string>,
  applyToWorkspace = true
): Promise<XdfResolveIncludesOutcome> {
  if (isDesktopApp()) {
    return await invoke<XdfResolveIncludesOutcome>('resolve_xdf_includes_cmd', {
      rootXml,
      baseDir: baseDir ?? null,
      includeFiles: includeFiles ?? null,
      applyToWorkspace,
    });
  }

  const rootDefs = parseXdfFull(rootXml);
  const warnings: string[] = [];
  const visited = new Set<string>();
  const overrides = new Set(
    (rootDefs.include_overrides ?? []).map((o) => o.source_id || o.id).filter(Boolean)
  );
  for (const inc of rootDefs.includes ?? []) {
    const norm = inc.path.replace(/\\/g, '/').toLowerCase();
    if (visited.has(norm)) {
      warnings.push(`Circular XDF include skipped: ${inc.path}`);
      continue;
    }
    visited.add(norm);
    const childXml = includeFiles?.[inc.path];
    if (!childXml) {
      warnings.push(`Skipped unread XDF include '${inc.path}' (provide file in browser mode)`);
      continue;
    }
    const child = parseXdfFull(childXml);
    const notOverridden = (id: string) => !overrides.has(id);
    for (const m of child.maps) if (notOverridden(m.unique_id || m.id)) rootDefs.maps.push(m);
    for (const c of child.constants) if (notOverridden(c.unique_id || c.id)) rootDefs.constants.push(c);
    for (const f of child.flags) if (notOverridden(f.unique_id || f.id)) rootDefs.flags.push(f);
    rootDefs.checksums = rootDefs.checksums ?? [];
    for (const cs of child.checksums ?? []) if (notOverridden(cs.id)) rootDefs.checksums.push(cs);
  }
  return {
    payload: {
      maps: definitionsToWorkspaceMaps(rootDefs),
      header: rootDefs.header,
      patches: rootDefs.patches,
      checksums: rootDefs.checksums,
      functions: rootDefs.functions,
      lookup_tables: rootDefs.lookup_tables,
      sync_groups: rootDefs.sync_groups,
      includes: rootDefs.includes,
      include_overrides: rootDefs.include_overrides,
      merges: rootDefs.merges,
    },
    warnings,
  };
}

export async function bridgePreviewXdfMerge(
  targetDefs: Definitions,
  incomingXml: string
): Promise<XdfMergePreviewEntry[]> {
  if (isDesktopApp()) {
    return await invoke<XdfMergePreviewEntry[]>('preview_xdf_merge_cmd', {
      incomingXml,
    });
  }
  const incoming = parseXdfFull(incomingXml);
  return previewXdfMergeTs(targetDefs, incoming);
}

export async function bridgeApplyXdfMerge(
  targetDefs: Definitions,
  incomingXml: string,
  sourceFile: string,
  overwriteExisting = true,
  selectedIds?: string[] | null
): Promise<XdfApplyMergeOutcome> {
  if (isDesktopApp()) {
    return await invoke<XdfApplyMergeOutcome>('apply_xdf_merge_cmd', {
      incomingXml,
      sourceFile,
      selectedIds: selectedIds ?? null,
      overwriteExisting,
    });
  }
  const incoming = parseXdfFull(incomingXml);
  const copy: Definitions = structuredClone(targetDefs);
  const mergedCount = applyXdfMergeTs(copy, incoming, sourceFile, overwriteExisting, selectedIds);
  return {
    merged_count: mergedCount,
    payload: {
      maps: definitionsToWorkspaceMaps(copy),
      header: copy.header,
      patches: copy.patches,
      checksums: copy.checksums,
      functions: copy.functions,
      lookup_tables: copy.lookup_tables,
      sync_groups: copy.sync_groups,
      includes: copy.includes,
      include_overrides: copy.include_overrides,
      merges: copy.merges,
    },
    maps_revision: 0,
  };
}
