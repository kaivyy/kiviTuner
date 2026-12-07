import { create } from 'zustand';
import type { MapDef } from '../types/kivi.ts';

export type WorkspaceTabKind =
  | 'map-table'
  | 'map-3d'
  | 'map-split'
  | 'hex'
  | 'waveform'
  | 'memory-map'
  | 'scanner'
  | 'diff'
  | 'workbench'
  | 'flash';

export interface WorkspaceTab {
  id: string;
  kind: WorkspaceTabKind;
  title: string;
  docId?: string;
  mapId?: string;
  pinned?: boolean;
  closable?: boolean;
}

export interface DocumentTabsSnapshot {
  tabs: WorkspaceTab[];
  detachedTabs?: WorkspaceTab[];
  activeTabId: string | null;
  splitTabId: string | null;
  splitRatio: number;
}

export interface WorkspaceTabsState {
  activeDocKey: string | null;
  tabsByDocId: Record<string, DocumentTabsSnapshot>;
  tabs: WorkspaceTab[];
  detachedTabs: WorkspaceTab[];
  activeTabId: string | null;
  splitTabId: string | null;
  splitRatio: number;

  openTab: (tab: WorkspaceTab) => void;
  activateTab: (id: string) => void;
  setActiveTab: (id: string | null) => void;
  closeTab: (id: string) => void;
  togglePinTab: (id: string) => void;
  setTabKind: (id: string, kind: WorkspaceTabKind) => void;
  detachTab: (id: string) => void;
  dockTab: (id: string) => void;
  closeDetachedTab: (id: string) => void;
  setDetachedTabKind: (id: string, kind: WorkspaceTabKind) => void;
  openInSplit: (tab: WorkspaceTab) => void;
  closeSplit: () => void;
  toggleSplitView: (fallbackTab?: WorkspaceTab) => void;
  setSplitRatio: (ratio: number) => void;
  closeOtherTabs: (keepId: string) => void;
  syncMapTab: (
    mapDef: MapDef,
    preferredKind?: 'map-table' | 'map-3d' | 'map-split',
    forceKind?: boolean
  ) => string;
  syncActiveDocument: (docId: string | null) => void;
  removeDocumentTabs: (closedDocId: string, nextActiveDocId?: string | null) => void;
  pruneMissingMapTabs: (validMapIds: Set<string>) => void;
  hydrateDocumentTabs: (activeDocId: string | null, byDocId: Record<string, DocumentTabsSnapshot>) => void;
  getAllDocumentTabsSnapshots: () => Record<string, DocumentTabsSnapshot>;
  reset: () => void;
}

const MAX_TABS = 24;
const MAX_DETACHED_TABS = 8;

function trimOverflowTabs(tabs: WorkspaceTab[], activeId: string | null, splitId: string | null): WorkspaceTab[] {
  if (tabs.length <= MAX_TABS) return tabs;
  const next = [...tabs];
  while (next.length > MAX_TABS) {
    const evictIdx = next.findIndex((t) => !t.pinned && t.id !== activeId && t.id !== splitId);
    if (evictIdx < 0) break;
    next.splice(evictIdx, 1);
  }
  return next;
}

const UNSCOPED_DOC_KEY = '__unscoped__';

function resolveDocKey(docId: string | null | undefined): string {
  return docId && docId.trim().length > 0 ? docId : UNSCOPED_DOC_KEY;
}

function emptyDocTabsSnapshot(): DocumentTabsSnapshot {
  return {
    tabs: [],
    detachedTabs: [],
    activeTabId: null,
    splitTabId: null,
    splitRatio: 0.52,
  };
}

function normalizeSnapshot(
  snapshot: DocumentTabsSnapshot | undefined,
  docId?: string | null
): DocumentTabsSnapshot {
  if (!snapshot) return emptyDocTabsSnapshot();
  const resolvedDocId = docId ?? undefined;
  const tabs = (snapshot.tabs ?? []).map((t) => ({
    ...t,
    docId: resolvedDocId ?? t.docId,
  }));
  const detachedTabs = (snapshot.detachedTabs ?? []).map((t) => ({
    ...t,
    docId: resolvedDocId ?? t.docId,
  }));
  const hasActive = Boolean(snapshot.activeTabId && tabs.some((t) => t.id === snapshot.activeTabId));
  const activeTabId = hasActive ? snapshot.activeTabId : tabs[0]?.id ?? null;
  const hasSplit = Boolean(
    snapshot.splitTabId &&
      snapshot.splitTabId !== activeTabId &&
      tabs.some((t) => t.id === snapshot.splitTabId)
  );
  const splitTabId = hasSplit ? snapshot.splitTabId : null;
  const splitRatio =
    typeof snapshot.splitRatio === 'number' && Number.isFinite(snapshot.splitRatio)
      ? Math.max(0.2, Math.min(0.8, snapshot.splitRatio))
      : 0.52;
  return { tabs, detachedTabs, activeTabId, splitTabId, splitRatio };
}

export const useWorkspaceTabsStore = create<WorkspaceTabsState>((rawSet, get) => {
  const set = (
    partial:
      | Partial<WorkspaceTabsState>
      | ((state: WorkspaceTabsState) => Partial<WorkspaceTabsState> | WorkspaceTabsState)
  ) =>
    rawSet((state) => {
      const nextPatch =
        typeof partial === 'function' ? partial(state) : partial;
      if (nextPatch === state) return state;
      const explicitlyManaged =
        nextPatch !== state &&
        ('activeDocKey' in nextPatch || 'tabsByDocId' in nextPatch);
      if (!explicitlyManaged && state.activeDocKey) {
        const merged = { ...state, ...nextPatch };
        const key = resolveDocKey(state.activeDocKey);
        const snapped = normalizeSnapshot(
          {
            tabs: merged.tabs,
            detachedTabs: merged.detachedTabs,
            activeTabId: merged.activeTabId,
            splitTabId: merged.splitTabId,
            splitRatio: merged.splitRatio,
          },
          state.activeDocKey
        );
        return {
          ...nextPatch,
          tabs: snapped.tabs,
          detachedTabs: snapped.detachedTabs ?? [],
          activeTabId: snapped.activeTabId,
          splitTabId: snapped.splitTabId,
          splitRatio: snapped.splitRatio,
          tabsByDocId: {
            ...merged.tabsByDocId,
            [key]: snapped,
          },
        };
      }
      return nextPatch;
    });

  return {
  activeDocKey: null,
  tabsByDocId: {},
  tabs: [],
  detachedTabs: [],
  activeTabId: null,
  splitTabId: null,
  splitRatio: 0.52,

  openTab: (tab) =>
    set((state) => {
      const nextDetached = state.detachedTabs.filter((d) => d.id !== tab.id);
      const effectiveDocId = tab.docId ?? state.activeDocKey ?? undefined;
      const existing = state.tabs.find((t) => t.id === tab.id);
      if (existing) {
        const updated = state.tabs.map((t) =>
          t.id === tab.id
            ? { ...t, title: tab.title, mapId: tab.mapId ?? t.mapId, docId: effectiveDocId ?? t.docId }
            : t
        );
        return {
          tabs: updated,
          detachedTabs: nextDetached,
          activeTabId: tab.id,
          splitTabId: state.splitTabId === tab.id ? null : state.splitTabId,
        };
      }
      const added = trimOverflowTabs(
        [...state.tabs, { closable: true, pinned: false, ...tab, docId: effectiveDocId }],
        tab.id,
        state.splitTabId
      );
      return { tabs: added, detachedTabs: nextDetached, activeTabId: tab.id };
    }),

  activateTab: (id) =>
    set((state) => {
      if (!state.tabs.some((t) => t.id === id)) return state;
      return {
        activeTabId: id,
        splitTabId: state.splitTabId === id ? state.activeTabId : state.splitTabId,
      };
    }),

  setActiveTab: (id) =>
    rawSet((state) => {
      if (id !== null && !state.tabs.some((t) => t.id === id)) return state;
      const splitTabId =
        id !== null && state.splitTabId === id ? state.activeTabId : state.splitTabId;
      if (state.activeDocKey) {
        const key = resolveDocKey(state.activeDocKey);
        const snapped: DocumentTabsSnapshot = {
          tabs: state.tabs,
          detachedTabs: state.detachedTabs,
          activeTabId: id,
          splitTabId,
          splitRatio: state.splitRatio,
        };
        return {
          activeTabId: id,
          splitTabId,
          tabsByDocId: {
            ...state.tabsByDocId,
            [key]: snapped,
          },
        };
      }
      return { activeTabId: id, splitTabId };
    }),

  closeTab: (id) =>
    set((state) => {
      const target = state.tabs.find((t) => t.id === id);
      if (!target || target.pinned || target.closable === false) return state;
      const idx = state.tabs.indexOf(target);
      const nextTabs = state.tabs.filter((t) => t.id !== id);
      let nextActive = state.activeTabId;
      if (nextActive === id) {
        if (nextTabs.length === 0) {
          nextActive = null;
        } else {
          const fallbackIdx = Math.min(idx, nextTabs.length - 1);
          nextActive = nextTabs[fallbackIdx].id;
        }
      }
      const nextSplit = state.splitTabId === id || state.splitTabId === nextActive ? null : state.splitTabId;
      return {
        tabs: nextTabs,
        activeTabId: nextActive,
        splitTabId: nextSplit,
      };
    }),

  togglePinTab: (id) =>
    set((state) => ({
      tabs: state.tabs.map((t) => (t.id === id ? { ...t, pinned: !t.pinned } : t)),
    })),

  setTabKind: (id, kind) =>
    set((state) => ({
      tabs: state.tabs.map((t) => (t.id === id ? { ...t, kind } : t)),
    })),

  detachTab: (id) =>
    set((state) => {
      if (state.detachedTabs.some((d) => d.id === id)) return state;
      const target = state.tabs.find((t) => t.id === id);
      if (!target || state.detachedTabs.length >= MAX_DETACHED_TABS) return state;
      const idx = state.tabs.indexOf(target);
      const nextTabs = state.tabs.filter((t) => t.id !== id);
      let nextActive = state.activeTabId;
      if (nextActive === id) {
        nextActive = nextTabs.length === 0 ? null : nextTabs[Math.min(idx, nextTabs.length - 1)].id;
      }
      const nextSplit =
        state.splitTabId === id || state.splitTabId === nextActive ? null : state.splitTabId;
      return {
        tabs: nextTabs,
        detachedTabs: [...state.detachedTabs, { ...target, pinned: false }],
        activeTabId: nextActive,
        splitTabId: nextSplit,
      };
    }),

  dockTab: (id) =>
    set((state) => {
      const target = state.detachedTabs.find((d) => d.id === id);
      if (!target) return state;
      const scopedTarget: WorkspaceTab = {
        ...target,
        docId: state.activeDocKey ?? target.docId,
      };
      const nextDetached = state.detachedTabs.filter((d) => d.id !== id);
      const alreadyInTabs = state.tabs.some((t) => t.id === id);
      const nextTabs = alreadyInTabs
        ? state.tabs.map((t) => (t.id === id ? scopedTarget : t))
        : trimOverflowTabs([...state.tabs, scopedTarget], scopedTarget.id, state.splitTabId);
      return {
        tabs: nextTabs,
        detachedTabs: nextDetached,
        activeTabId: scopedTarget.id,
        splitTabId: state.splitTabId === scopedTarget.id ? null : state.splitTabId,
      };
    }),

  closeDetachedTab: (id) =>
    set((state) => ({
      detachedTabs: state.detachedTabs.filter((d) => d.id !== id),
    })),

  setDetachedTabKind: (id, kind) =>
    set((state) => ({
      detachedTabs: state.detachedTabs.map((d) => (d.id === id ? { ...d, kind } : d)),
    })),

  openInSplit: (tab) =>
    set((state) => {
      const nextDetached = state.detachedTabs.filter((d) => d.id !== tab.id);
      const hasTab = state.tabs.some((t) => t.id === tab.id);
      const nextTabs = hasTab
        ? state.tabs.map((t) => (t.id === tab.id ? { ...t, ...tab } : t))
        : trimOverflowTabs(
            [...state.tabs, { closable: true, pinned: false, ...tab }],
            state.activeTabId,
            tab.id
          );
      if (!state.activeTabId) {
        return { tabs: nextTabs, detachedTabs: nextDetached, activeTabId: tab.id, splitTabId: null };
      }
      if (state.activeTabId === tab.id) {
        return { tabs: nextTabs, detachedTabs: nextDetached };
      }
      return { tabs: nextTabs, detachedTabs: nextDetached, splitTabId: tab.id };
    }),

  closeSplit: () => set({ splitTabId: null }),

  toggleSplitView: (fallbackTab) =>
    set((state) => {
      if (state.splitTabId) {
        return { splitTabId: null };
      }
      const candidate = state.tabs.find((t) => t.id !== state.activeTabId);
      if (candidate) {
        return { splitTabId: candidate.id };
      }
      if (!fallbackTab) return state;
      const inserted = { closable: true, pinned: false, ...fallbackTab };
      if (!state.activeTabId) {
        return { tabs: [inserted], activeTabId: inserted.id, splitTabId: null };
      }
      if (inserted.id === state.activeTabId) return state;
      return {
        tabs: [...state.tabs, inserted],
        splitTabId: inserted.id,
      };
    }),

  setSplitRatio: (ratio) =>
    set({ splitRatio: Math.max(0.25, Math.min(0.75, ratio)) }),

  closeOtherTabs: (keepId) =>
    set((state) => {
      const nextTabs = state.tabs.filter((t) => t.id === keepId || t.pinned || t.closable === false);
      const nextActive = nextTabs.some((t) => t.id === state.activeTabId)
        ? state.activeTabId
        : nextTabs[0]?.id ?? null;
      const nextSplit = nextTabs.some((t) => t.id === state.splitTabId) && state.splitTabId !== nextActive
        ? state.splitTabId
        : null;
      return { tabs: nextTabs, activeTabId: nextActive, splitTabId: nextSplit };
    }),

  syncMapTab: (mapDef, preferredKind = 'map-split', forceKind = false) => {
    const id = `map:${mapDef.id}`;
    set((state) => {
      const nextDetached = state.detachedTabs.filter((d) => d.id !== id);
      const existing = state.tabs.find((t) => t.id === id);
      const resolvedKind = forceKind ? preferredKind : existing?.kind ?? preferredKind;
      if (existing) {
        const updated = state.tabs.map((t) =>
          t.id === id ? { ...t, title: mapDef.name, mapId: mapDef.id, kind: resolvedKind } : t
        );
        return {
          tabs: updated,
          detachedTabs: nextDetached,
          activeTabId: id,
          splitTabId: state.splitTabId === id ? null : state.splitTabId,
        };
      }
      const added = trimOverflowTabs(
        [
          ...state.tabs,
          {
            id,
            kind: resolvedKind,
            title: mapDef.name,
            mapId: mapDef.id,
            closable: true,
            pinned: false,
          },
        ],
        id,
        state.splitTabId
      );
      return { tabs: added, detachedTabs: nextDetached, activeTabId: id };
    });
    return id;
  },

  syncActiveDocument: (docId) =>
    rawSet((state) => {
      const normalizedDocId = docId && docId.trim().length > 0 ? docId : null;
      if ((state.activeDocKey ?? null) === normalizedDocId) {
        return state;
      }
      const nextTabsByDoc = { ...state.tabsByDocId };
      if (state.activeDocKey) {
        const prevKey = resolveDocKey(state.activeDocKey);
        nextTabsByDoc[prevKey] = normalizeSnapshot(
          {
            tabs: state.tabs,
            detachedTabs: state.detachedTabs,
            activeTabId: state.activeTabId,
            splitTabId: state.splitTabId,
            splitRatio: state.splitRatio,
          },
          state.activeDocKey
        );
      }
      const target = normalizedDocId
        ? normalizeSnapshot(nextTabsByDoc[resolveDocKey(normalizedDocId)], normalizedDocId)
        : emptyDocTabsSnapshot();
      if (normalizedDocId) {
        nextTabsByDoc[resolveDocKey(normalizedDocId)] = target;
      }
      return {
        activeDocKey: normalizedDocId,
        tabsByDocId: nextTabsByDoc,
        tabs: target.tabs,
        detachedTabs: target.detachedTabs ?? [],
        activeTabId: target.activeTabId,
        splitTabId: target.splitTabId,
        splitRatio: target.splitRatio,
      };
    }),

  removeDocumentTabs: (closedDocId, nextActiveDocId) =>
    rawSet((state) => {
      const closedKey = resolveDocKey(closedDocId);
      const nextTabsByDoc = { ...state.tabsByDocId };
      delete nextTabsByDoc[closedKey];

      const isClosingActive = state.activeDocKey === closedDocId;
      if (!isClosingActive && nextActiveDocId === undefined) {
        return {
          tabsByDocId: nextTabsByDoc,
          detachedTabs: state.detachedTabs.filter((t) => t.docId !== closedDocId),
        };
      }

      if (!isClosingActive && state.activeDocKey) {
        const curKey = resolveDocKey(state.activeDocKey);
        nextTabsByDoc[curKey] = normalizeSnapshot(
          {
            tabs: state.tabs,
            detachedTabs: state.detachedTabs.filter((t) => t.docId !== closedDocId),
            activeTabId: state.activeTabId,
            splitTabId: state.splitTabId,
            splitRatio: state.splitRatio,
          },
          state.activeDocKey
        );
      }

      const resolvedNext =
        nextActiveDocId !== undefined
          ? nextActiveDocId && nextActiveDocId.trim().length > 0
            ? nextActiveDocId
            : null
          : null;
      const target = resolvedNext
        ? normalizeSnapshot(nextTabsByDoc[resolveDocKey(resolvedNext)], resolvedNext)
        : emptyDocTabsSnapshot();
      if (resolvedNext) {
        nextTabsByDoc[resolveDocKey(resolvedNext)] = target;
      }
      return {
        activeDocKey: resolvedNext,
        tabsByDocId: nextTabsByDoc,
        detachedTabs: target.detachedTabs ?? [],
        tabs: target.tabs,
        activeTabId: target.activeTabId,
        splitTabId: target.splitTabId,
        splitRatio: target.splitRatio,
      };
    }),

  pruneMissingMapTabs: (validMapIds) =>
    set((state) => {
      const keepTab = (t: WorkspaceTab) => {
        const mapId = t.mapId ?? (t.id.startsWith('map:') ? t.id.slice(4) : undefined);
        return !mapId || validMapIds.has(mapId);
      };
      const nextTabs = state.tabs.filter(keepTab);
      const nextDetached = state.detachedTabs.filter(keepTab);
      if (nextTabs.length === state.tabs.length && nextDetached.length === state.detachedTabs.length) {
        return state;
      }
      const nextActive = nextTabs.some((t) => t.id === state.activeTabId)
        ? state.activeTabId
        : nextTabs[0]?.id ?? null;
      const nextSplit =
        state.splitTabId &&
        state.splitTabId !== nextActive &&
        nextTabs.some((t) => t.id === state.splitTabId)
          ? state.splitTabId
          : null;
      return {
        tabs: nextTabs,
        detachedTabs: nextDetached,
        activeTabId: nextActive,
        splitTabId: nextSplit,
      };
    }),

  hydrateDocumentTabs: (activeDocId, byDocId) =>
    rawSet(() => {
      const normalizedDocId = activeDocId && activeDocId.trim().length > 0 ? activeDocId : null;
      const nextTabsByDoc: Record<string, DocumentTabsSnapshot> = {};
      for (const [docKey, snap] of Object.entries(byDocId ?? {})) {
        if (!docKey || docKey === UNSCOPED_DOC_KEY) continue;
        nextTabsByDoc[docKey] = normalizeSnapshot(snap, docKey);
      }
      const target = normalizedDocId
        ? normalizeSnapshot(nextTabsByDoc[resolveDocKey(normalizedDocId)], normalizedDocId)
        : emptyDocTabsSnapshot();
      if (normalizedDocId) {
        nextTabsByDoc[resolveDocKey(normalizedDocId)] = target;
      }
      return {
        activeDocKey: normalizedDocId,
        tabsByDocId: nextTabsByDoc,
        detachedTabs: target.detachedTabs ?? [],
        tabs: target.tabs,
        activeTabId: target.activeTabId,
        splitTabId: target.splitTabId,
        splitRatio: target.splitRatio,
      };
    }),

  getAllDocumentTabsSnapshots: () => {
    const state = get();
    const out: Record<string, DocumentTabsSnapshot> = {};
    for (const [docKey, snap] of Object.entries(state.tabsByDocId)) {
      if (!docKey || docKey === UNSCOPED_DOC_KEY) continue;
      out[docKey] = normalizeSnapshot(snap, docKey);
    }
    if (state.activeDocKey) {
      const key = resolveDocKey(state.activeDocKey);
      out[key] = normalizeSnapshot(
        {
          tabs: state.tabs,
          detachedTabs: state.detachedTabs,
          activeTabId: state.activeTabId,
          splitTabId: state.splitTabId,
          splitRatio: state.splitRatio,
        },
        state.activeDocKey
      );
    }
    return out;
  },

  reset: () =>
    rawSet({
      activeDocKey: null,
      tabsByDocId: {},
      tabs: [],
      detachedTabs: [],
      activeTabId: null,
      splitTabId: null,
      splitRatio: 0.52,
    }),
  };
});
