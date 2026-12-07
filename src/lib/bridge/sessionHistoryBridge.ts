import { invoke } from '@tauri-apps/api/core';
import { isDesktopApp } from './romBridge.ts';
import type { MapDef } from '../../types/kivi.ts';
import type { XdfWorkspacePayload } from '../xdf/xdfHelpers.ts';
import type { ProjectCommitSummary } from '../kiviProject.ts';
import {
  normalizeBlindReviewList,
  type BlindCandidateReviewRecord,
} from '../blindReviewModel.ts';
import type { RomSessionSummary } from './windowBridge.ts';
import {
  EMPTY_ROM_FIELDS,
  applySessionSummaryState,
  desktopDocMeta,
  extractXdfPayloadFields,
  rt,
  saveDesktopDocMeta,
  type DesktopDocMeta,
  type MapStoreState,
  type RecentRomEntry,
} from '../../stores/mapStoreState.ts';
import type {
  DocumentTabsSnapshot,
  WorkspaceTab,
} from '../../stores/useWorkspaceTabsStore.ts';

export const RECENT_ROMS_STORAGE_KEY = 'kivituner-recent-roms-v1';
export const MAX_PERSISTED_RECENT_ROMS = 16;

export interface RustRecentRomRecord {
  id: string;
  label: string;
  file_path: string | null;
  size: number;
  sha256: string;
  loaded_at: number;
}

export interface RustPersistedWorkspaceTab {
  id: string;
  kind: string;
  title: string;
  doc_id?: string | null;
  map_id?: string | null;
  pinned?: boolean | null;
  closable?: boolean | null;
}

export interface RustPersistedDocumentTabsSnapshot {
  tabs: RustPersistedWorkspaceTab[];
  active_tab_id: string | null;
  split_tab_id: string | null;
  split_ratio: number;
}

export interface RustWorkspaceUiSessionSnapshot {
  recent_roms: RustRecentRomRecord[];
  tabs_by_doc_id: Record<string, RustPersistedDocumentTabsSnapshot>;
  doc_meta: Record<string, Record<string, unknown>>;
  blind_reviews?: BlindCandidateReviewRecord[];
}

export interface RestoredSavepointMeta {
  id: string;
  label: string;
  rom_sha256: string;
  created_at_ms: number;
  byte_len: number;
}

export interface RestoredMapAnnotation {
  map_id: string;
  author: string;
  note: string;
  updated_at_ms: number;
}

export interface RestoredWorkspaceSession {
  session: RomSessionSummary;
  maps: MapDef[];
  xdf_details?: XdfWorkspacePayload | null;
  commits: ProjectCommitSummary[];
  savepoints: RestoredSavepointMeta[];
  annotations: RestoredMapAnnotation[];
  recent_roms: RustRecentRomRecord[];
  tabs_by_doc_id: Record<string, RustPersistedDocumentTabsSnapshot>;
  doc_meta: Record<string, Record<string, unknown>>;
  blind_reviews?: BlindCandidateReviewRecord[];
  generated_definition_draft?:
    | import('./scannerV3Bridge.ts').KiviNativeDefinitionDocument
    | null;
}

export function normalizeRecentRomEntries(entries: RecentRomEntry[]): RecentRomEntry[] {
  const seen = new Set<string>();
  const out: RecentRomEntry[] = [];
  for (const item of entries) {
    if (!item || typeof item.sha256 !== 'string' || typeof item.size !== 'number') continue;
    const key = item.filePath ? `path:${item.filePath}` : `sha:${item.sha256}`;
    if (seen.has(key)) continue;
    seen.add(key);
    out.push({
      id: item.id || key,
      label: item.label?.trim() || 'ROM',
      filePath: item.filePath ?? null,
      size: item.size,
      sha256: item.sha256,
      loadedAt: Number.isFinite(item.loadedAt) ? item.loadedAt : Date.now(),
    });
    if (out.length >= MAX_PERSISTED_RECENT_ROMS) break;
  }
  return out;
}

export function mergeRecentRomLists(
  primary: RecentRomEntry[],
  secondary: RecentRomEntry[]
): RecentRomEntry[] {
  const combined = [...primary, ...secondary].sort((a, b) => (b.loadedAt ?? 0) - (a.loadedAt ?? 0));
  return normalizeRecentRomEntries(combined);
}

export function loadLocalRecentRoms(storage?: Pick<Storage, 'getItem'> | null): RecentRomEntry[] {
  try {
    const store =
      storage ??
      (typeof globalThis !== 'undefined' && 'localStorage' in globalThis
        ? globalThis.localStorage
        : null);
    if (!store) return [];
    const raw = store.getItem(RECENT_ROMS_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return normalizeRecentRomEntries(parsed as RecentRomEntry[]);
  } catch {
    return [];
  }
}

export function saveLocalRecentRoms(
  entries: RecentRomEntry[],
  storage?: Pick<Storage, 'setItem'> | null
): void {
  try {
    const store =
      storage ??
      (typeof globalThis !== 'undefined' && 'localStorage' in globalThis
        ? globalThis.localStorage
        : null);
    if (!store) return;
    const normalized = normalizeRecentRomEntries(entries);
    store.setItem(RECENT_ROMS_STORAGE_KEY, JSON.stringify(normalized));
  } catch {
    // Storage quota or private context failures must never crash editing.
  }
}

export function toRustRecentRom(entry: RecentRomEntry): RustRecentRomRecord {
  return {
    id: entry.id,
    label: entry.label,
    file_path: entry.filePath ?? null,
    size: entry.size,
    sha256: entry.sha256,
    loaded_at: Math.max(0, Math.round(entry.loadedAt || 0)),
  };
}

export function fromRustRecentRom(record: RustRecentRomRecord): RecentRomEntry {
  return {
    id: record.id,
    label: record.label,
    filePath: record.file_path ?? null,
    size: record.size,
    sha256: record.sha256,
    loadedAt: record.loaded_at,
  };
}

export function toRustTabsSnapshot(
  snap: DocumentTabsSnapshot
): RustPersistedDocumentTabsSnapshot {
  return {
    tabs: snap.tabs.map((t) => ({
      id: t.id,
      kind: t.kind,
      title: t.title,
      doc_id: t.docId ?? null,
      map_id: t.mapId ?? null,
      pinned: t.pinned ?? false,
      closable: t.closable ?? true,
    })),
    active_tab_id: snap.activeTabId ?? null,
    split_tab_id: snap.splitTabId ?? null,
    split_ratio: Number.isFinite(snap.splitRatio) ? snap.splitRatio : 0.52,
  };
}

export function fromRustTabsSnapshot(
  snap: RustPersistedDocumentTabsSnapshot
): DocumentTabsSnapshot {
  return {
    tabs: (snap.tabs ?? []).map((t) => ({
      id: t.id,
      kind: t.kind as WorkspaceTab['kind'],
      title: t.title,
      ...(t.doc_id ? { docId: t.doc_id } : {}),
      ...(t.map_id ? { mapId: t.map_id } : {}),
      ...(t.pinned !== undefined && t.pinned !== null ? { pinned: t.pinned } : {}),
      ...(t.closable !== undefined && t.closable !== null ? { closable: t.closable } : {}),
    })),
    activeTabId: snap.active_tab_id ?? null,
    splitTabId: snap.split_tab_id ?? null,
    splitRatio: typeof snap.split_ratio === 'number' ? snap.split_ratio : 0.52,
  };
}

export function buildUiSessionSnapshot(
  mapState: MapStoreState,
  tabsByDocId: Record<string, DocumentTabsSnapshot>
): RustWorkspaceUiSessionSnapshot {
  saveDesktopDocMeta(mapState);
  const rustTabs: Record<string, RustPersistedDocumentTabsSnapshot> = {};
  for (const [docId, snap] of Object.entries(tabsByDocId)) {
    rustTabs[docId] = toRustTabsSnapshot(snap);
  }
  const docMetaRecord: Record<string, Record<string, unknown>> = {};
  for (const [docId, meta] of desktopDocMeta.entries()) {
    const slim = { ...(meta as unknown as Record<string, unknown>) };
    delete slim.maps;
    delete slim.blindReviews;
    delete slim.generatedDefinitionDraft;
    delete slim.compatibilityReport;
    delete slim.mapConfirmations;
    delete slim.memoryMap;
    delete slim.xdfLookupTables;
    docMetaRecord[docId] = slim;
  }
  return {
    recent_roms: normalizeRecentRomEntries(mapState.recentRoms).map(toRustRecentRom),
    tabs_by_doc_id: rustTabs,
    doc_meta: docMetaRecord,
  };
}

let pendingSessionSave: Promise<void> = Promise.resolve();
let recentClearedSeq = 0;
let latestSnapshotProvider: (() => RustWorkspaceUiSessionSnapshot | null) | null = null;

export function getRecentClearedSeq(): number {
  return recentClearedSeq;
}

export function registerWorkspaceSessionSnapshotProvider(
  provider: (() => RustWorkspaceUiSessionSnapshot | null) | null
): void {
  latestSnapshotProvider = provider;
}

export async function bridgeSaveWorkspaceSession(
  snapshot: RustWorkspaceUiSessionSnapshot
): Promise<void> {
  if (!isDesktopApp()) return;
  const run = async () => {
    await invoke<void>('save_workspace_session_cmd', { snapshot });
  };
  pendingSessionSave = pendingSessionSave.then(run, run);
  await pendingSessionSave;
}

export async function bridgeRestoreWorkspaceSession(): Promise<RestoredWorkspaceSession | null> {
  if (!isDesktopApp()) return null;
  return await invoke<RestoredWorkspaceSession | null>('restore_workspace_session_cmd');
}

export async function bridgeClearWorkspaceRecentRoms(): Promise<void> {
  recentClearedSeq += 1;
  saveLocalRecentRoms([]);
  if (!isDesktopApp()) return;
  const run = async () => {
    await invoke<void>('clear_workspace_recent_roms_cmd');
  };
  pendingSessionSave = pendingSessionSave.then(run, run);
  await pendingSessionSave;
}

export async function flushWorkspaceSessionNow(): Promise<void> {
  if (!isDesktopApp()) return;
  const snapshot = latestSnapshotProvider?.();
  if (!snapshot) return;
  try {
    await bridgeSaveWorkspaceSession(snapshot);
  } catch (err) {
    console.warn('Failed to flush workspace session:', err);
  }
}

export function applyRestoredSessionToStores(
  restored: RestoredWorkspaceSession,
  localRecent: RecentRomEntry[],
  setMapState: (
    partial: Partial<MapStoreState> | ((s: MapStoreState) => Partial<MapStoreState>)
  ) => void,
  hydrateTabs: (
    activeDocId: string | null,
    byDocId: Record<string, DocumentTabsSnapshot>
  ) => void,
  hasUserLoadedWork: boolean,
  recentSeqAtStart: number = recentClearedSeq
): void {
  const wasClearedInFlight = recentClearedSeq !== recentSeqAtStart;
  const restoredRecent = wasClearedInFlight
    ? []
    : (restored.recent_roms ?? []).map(fromRustRecentRom);
  const mergedRecent = wasClearedInFlight
    ? []
    : mergeRecentRomLists(restoredRecent, localRecent);
  saveLocalRecentRoms(mergedRecent);

  if (hasUserLoadedWork) {
    setMapState((s) => ({
      recentRoms: wasClearedInFlight ? [] : mergeRecentRomLists(s.recentRoms, mergedRecent),
    }));
    return;
  }

  rt.docOpSeq += 1;
  rt.defOpSeq += 1;
  rt.extractSeq += 1;

  desktopDocMeta.clear();
  for (const [docId, rawMeta] of Object.entries(restored.doc_meta ?? {})) {
    if (rawMeta && typeof rawMeta === 'object') {
      desktopDocMeta.set(docId, rawMeta as unknown as DesktopDocMeta);
    }
  }

  const tsTabs: Record<string, DocumentTabsSnapshot> = {};
  for (const [docId, rustSnap] of Object.entries(restored.tabs_by_doc_id ?? {})) {
    tsTabs[docId] = fromRustTabsSnapshot(rustSnap);
  }
  const activeDocId = restored.session?.active_doc_id ?? null;
  hydrateTabs(activeDocId, tsTabs);

  if (!restored.session?.loaded) {
    setMapState({ recentRoms: mergedRecent });
    return;
  }

  const savedActiveMeta = activeDocId ? desktopDocMeta.get(activeDocId) : undefined;
  const restoredMaps =
    restored.maps && restored.maps.length > 0 ? restored.maps : savedActiveMeta?.maps ?? [];
  const selectedId =
    savedActiveMeta?.selectedMapId &&
    restoredMaps.some((m) => m.id === savedActiveMeta.selectedMapId)
      ? savedActiveMeta.selectedMapId
      : restoredMaps[0]?.id ?? null;
  const xdfFields = restored.xdf_details
    ? extractXdfPayloadFields(restored.xdf_details)
    : savedActiveMeta
      ? {
          xdfPatches: savedActiveMeta.xdfPatches ?? [],
          xdfChecksums: savedActiveMeta.xdfChecksums ?? [],
          xdfFunctions: savedActiveMeta.xdfFunctions ?? [],
          xdfHeaderMeta: savedActiveMeta.xdfHeaderMeta ?? null,
          xdfLookupTables: savedActiveMeta.xdfLookupTables ?? [],
          xdfSyncGroups: savedActiveMeta.xdfSyncGroups ?? [],
          xdfIncludes: savedActiveMeta.xdfIncludes ?? [],
          xdfMerges: savedActiveMeta.xdfMerges ?? [],
          xdfSignatureMatch: savedActiveMeta.xdfSignatureMatch ?? null,
        }
      : {};

  setMapState((s) => ({
    ...EMPTY_ROM_FIELDS,
    ...applySessionSummaryState(restored.session, selectedId, s.workspaceRevision),
    maps: restoredMaps,
    ...xdfFields,
    coupledLinks: savedActiveMeta?.coupledLinks ?? [],
    projectCommits:
      restored.commits && restored.commits.length > 0
        ? restored.commits
        : savedActiveMeta?.projectCommits ?? [],
    checksumStatus: savedActiveMeta?.checksumStatus ?? null,
    checksumAlgorithmId: savedActiveMeta?.checksumAlgorithmId ?? null,
    checksumAlgorithmName: savedActiveMeta?.checksumAlgorithmName ?? null,
    checksumNotice: savedActiveMeta?.checksumNotice ?? null,
    checksumCoverage: savedActiveMeta?.checksumCoverage ?? 'unverified',
    flasherMayBeRequired: savedActiveMeta?.flasherMayBeRequired ?? false,
    verificationVerdict: savedActiveMeta?.verificationVerdict ?? null,
    compatibilityReport: savedActiveMeta?.compatibilityReport ?? null,
    mapConfirmations: savedActiveMeta?.mapConfirmations ?? null,
    memoryMap: savedActiveMeta?.memoryMap ?? null,
    blindReviews: normalizeBlindReviewList(
      restored.blind_reviews !== undefined && restored.blind_reviews !== null
        ? restored.blind_reviews
        : savedActiveMeta?.blindReviews ?? []
    ),
    generatedDefinitionDraft: restored.generated_definition_draft ?? null,
    recentRoms: mergedRecent,
    romRevision: restored.session.rom_revision ?? s.romRevision + 1,
  }));
}
