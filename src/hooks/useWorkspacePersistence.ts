import { useEffect, useRef, useState } from 'react';
import {
  applyRestoredSessionToStores,
  bridgeRestoreWorkspaceSession,
  bridgeSaveWorkspaceSession,
  buildUiSessionSnapshot,
  flushWorkspaceSessionNow,
  getRecentClearedSeq,
  loadLocalRecentRoms,
  mergeRecentRomLists,
  registerWorkspaceSessionSnapshotProvider,
  saveLocalRecentRoms,
} from '../lib/bridge/sessionHistoryBridge';
import { isDesktopApp } from '../lib/tauriRuntime';
import { getStandaloneTabParams, getStandaloneWindowId } from '../lib/windowControlsBridge';
import { subscribeWorkspaceSyncEvents } from '../lib/workspaceSyncBridge';
import { rt, saveDesktopDocMeta } from '../stores/mapStoreState';
import { useMapStore } from '../stores/useMapStore';
import { useWorkspaceTabsStore } from '../stores/useWorkspaceTabsStore';

const AUTO_SAVE_DEBOUNCE_MS = 250;

export function useWorkspacePersistence(): { isRestoringSession: boolean } {
  const hasHydratedRef = useRef(false);
  const restoringRef = useRef(false);
  const [isRestoringSession, setIsRestoringSession] = useState<boolean>(() => isDesktopApp());
  const saveTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    const isMainWindow =
      getStandaloneWindowId() === null && getStandaloneTabParams() === null;
    if (!isMainWindow) return;

    let cancelled = false;
    const isDesktop = isDesktopApp();

    const buildSnapshot = () => {
      if (!hasHydratedRef.current || restoringRef.current) return null;
      return buildUiSessionSnapshot(
        useMapStore.getState(),
        useWorkspaceTabsStore.getState().getAllDocumentTabsSnapshots()
      );
    };
    registerWorkspaceSessionSnapshotProvider(buildSnapshot);

    const scheduleSave = () => {
      if (!hasHydratedRef.current || restoringRef.current) return;
      saveLocalRecentRoms(useMapStore.getState().recentRoms);
      if (!isDesktop) return;
      if (saveTimerRef.current) clearTimeout(saveTimerRef.current);
      saveTimerRef.current = setTimeout(() => {
        saveTimerRef.current = null;
        const snapshot = buildSnapshot();
        if (!snapshot) return;
        void bridgeSaveWorkspaceSession(snapshot).catch((err) => {
          console.warn('Auto-save workspace session failed:', err);
        });
      }, AUTO_SAVE_DEBOUNCE_MS);
    };

    const unsubMap = useMapStore.subscribe((state, prev) => {
      if (
        state.romRevision === prev.romRevision &&
        state.mapsRevision === prev.mapsRevision &&
        state.workspaceRevision === prev.workspaceRevision &&
        state.activeDocId === prev.activeDocId &&
        state.romDocuments === prev.romDocuments &&
        state.selectedMapId === prev.selectedMapId &&
        state.romBaseAddress === prev.romBaseAddress &&
        state.recentRoms === prev.recentRoms &&
        state.coupledLinks === prev.coupledLinks &&
        state.projectCommits === prev.projectCommits &&
        state.checksumStatus === prev.checksumStatus &&
        state.checksumCoverage === prev.checksumCoverage &&
        state.checksumNotice === prev.checksumNotice &&
        state.maps === prev.maps &&
        state.memoryMap === prev.memoryMap &&
        state.xdfPatches === prev.xdfPatches &&
        state.xdfChecksums === prev.xdfChecksums &&
        state.xdfHeaderMeta === prev.xdfHeaderMeta &&
        state.verificationVerdict === prev.verificationVerdict
      ) {
        return;
      }
      scheduleSave();
    });

    const unsubTabs = useWorkspaceTabsStore.subscribe((state, prev) => {
      if (
        state.tabs === prev.tabs &&
        state.detachedTabs === prev.detachedTabs &&
        state.tabsByDocId === prev.tabsByDocId &&
        state.activeTabId === prev.activeTabId &&
        state.splitTabId === prev.splitTabId &&
        state.splitRatio === prev.splitRatio &&
        state.activeDocKey === prev.activeDocKey
      ) {
        return;
      }
      scheduleSave();
    });

    const handleFlush = () => {
      if (!hasHydratedRef.current || restoringRef.current) return;
      if (saveTimerRef.current) {
        clearTimeout(saveTimerRef.current);
        saveTimerRef.current = null;
      }
      saveLocalRecentRoms(useMapStore.getState().recentRoms);
      if (isDesktop) {
        void flushWorkspaceSessionNow();
      }
    };

    const handleVisibility = () => {
      if (document.visibilityState === 'hidden') {
        handleFlush();
      }
    };

    const unsubSync = subscribeWorkspaceSyncEvents((ev) => {
      if (ev.type === 'flush-session') {
        handleFlush();
      }
    });

    window.addEventListener('beforeunload', handleFlush);
    document.addEventListener('visibilitychange', handleVisibility);

    const recentSeqAtStart = getRecentClearedSeq();
    const localRecent = loadLocalRecentRoms();
    if (localRecent.length > 0 && useMapStore.getState().recentRoms.length === 0) {
      useMapStore.setState((s) => ({
        recentRoms: mergeRecentRomLists(s.recentRoms, localRecent),
      }));
    }

    if (!isDesktop) {
      hasHydratedRef.current = true;
      setIsRestoringSession(false);
    } else {
      restoringRef.current = true;
      setIsRestoringSession(true);
      void bridgeRestoreWorkspaceSession()
        .then(async (restored) => {
          if (cancelled) return;
          if (!restored) return;
          const cur = useMapStore.getState();
          const hasUserLoadedWork =
            cur.romLoaded || cur.romDocuments.length > 0 || rt.docOpSeq > 0;
          applyRestoredSessionToStores(
            restored,
            localRecent,
            (partial) => useMapStore.setState(partial),
            (activeDocId, byDocId) =>
              useWorkspaceTabsStore.getState().hydrateDocumentTabs(activeDocId, byDocId),
            hasUserLoadedWork,
            recentSeqAtStart
          );
          restoringRef.current = false;
          hasHydratedRef.current = true;
          setIsRestoringSession(false);
          if (!hasUserLoadedWork && restored.session?.loaded) {
            const after = useMapStore.getState();
            saveDesktopDocMeta(after);
            const selected = after.maps.find((m) => m.id === after.selectedMapId);
            if (selected) {
              await after.extractMatrix(selected).catch(() => undefined);
            }
            if (after.checksumStatus === null) {
              void after.verifyChecksum().catch(() => undefined);
            }
            void after.refreshSafetyOverview().catch(() => undefined);
          }
        })
        .catch((err) => {
          console.warn('Failed to restore previous workspace session:', err);
        })
        .finally(() => {
          if (cancelled) return;
          restoringRef.current = false;
          hasHydratedRef.current = true;
          setIsRestoringSession(false);
        });
    }

    return () => {
      cancelled = true;
      if (saveTimerRef.current) {
        clearTimeout(saveTimerRef.current);
        saveTimerRef.current = null;
      }
      registerWorkspaceSessionSnapshotProvider(null);
      unsubSync();
      unsubMap();
      unsubTabs();
      window.removeEventListener('beforeunload', handleFlush);
      document.removeEventListener('visibilitychange', handleVisibility);
    };
  }, []);

  return { isRestoringSession };
}
