import type { BinaryHashes } from '../../types/kivi.ts';
import type { CoupledLink } from '../../lib/coupledMaps.ts';
import { isEligibleCoupledSlave } from '../../lib/coupledMaps.ts';
import { isDesktopApp } from '../../lib/tauriBridge.ts';
import {
  bridgeGetRomSessionSummary,
  bridgeGetUndoStatus,
  computeHashesLocal,
  type RomSessionSummary,
  type UndoStatus,
} from '../../lib/bridge/windowBridge.ts';
import {
  bridgeProjectCheckoutSnapshot,
  bridgeProjectCommitSnapshot,
  bridgeRestoreSavepoint,
} from '../../lib/bridge/projectBridge.ts';
import {
  commitBrowserProjectSnapshot,
  reconstructRomAtCommit,
  summarizeProjectCommits,
  type ProjectCommitSummary,
} from '../../lib/kiviProject.ts';
import { extractStatusAndRawForMap } from './mapCellEditsSlice.ts';
import {
  clearMatrixCache,
  diffByteSlices,
  enqueueWrite,
  getActiveBrowserSlot,
  nextMonotonicWorkspaceRevision,
  pushBrowserUndo,
  rt,
  saveDesktopDocMeta,
  toBrowserSummaries,
  toBrowserUndoStatus,
  type HydrateAndSyncFn,
  type MapStoreState,
  type StoreGet,
  type StoreSet,
} from '../mapStoreState.ts';

/**
 * Coupled-link and project-history (commit / checkout / savepoint / export / import)
 * actions for the map store, split out of `mapSessionProjectSlice.ts` to hold every
 * source file inside the project line budget.
 */
export function createProjectActions(
  set: StoreSet,
  get: StoreGet,
  hydrateAndSyncMaps: HydrateAndSyncFn,
  applyDesktopRestoredSnapshotState: (
    hashes: BinaryHashes,
    undoStatus: UndoStatus,
    commits: ProjectCommitSummary[] | undefined,
    targetDocId: string | null,
    targetDocSeq: number,
    sessionSummary?: RomSessionSummary | null
  ) => Promise<boolean>
): Partial<MapStoreState> {
  return {
    addCoupledLink: (masterMapId, slaveMapId, mode) => {
      const state = get();
      const master = state.maps.find((m) => m.id === masterMapId);
      const slave = state.maps.find((m) => m.id === slaveMapId);
      if (!master || !slave || !isEligibleCoupledSlave(master, slave)) return;
      const id = `${masterMapId}=>${slaveMapId}`;
      const filtered = state.coupledLinks.filter((l) => l.id !== id);
      const nextLinks: CoupledLink[] = [...filtered, { id, masterMapId, slaveMapId, mode }];
      const slot = getActiveBrowserSlot(state.activeDocId);
      if (slot) slot.coupledLinks = nextLinks;
      set({ coupledLinks: nextLinks });
      if (isDesktopApp()) saveDesktopDocMeta(get());
    },

    removeCoupledLink: (linkId) => {
      const state = get();
      const nextLinks = state.coupledLinks.filter((l) => l.id !== linkId);
      const slot = getActiveBrowserSlot(state.activeDocId);
      if (slot) slot.coupledLinks = nextLinks;
      set({ coupledLinks: nextLinks });
      if (isDesktopApp()) saveDesktopDocMeta(get());
    },

    commitProjectSnapshot: async (message) => {
      const trimmed = message.trim();
      if (!trimmed) return null;
      const targetDocId = get().activeDocId;
      const targetDocSeq = rt.docOpSeq;

      return await enqueueWrite(async () => {
        if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return null;
        const state = get();
        if (isDesktopApp()) {
          const res = await bridgeProjectCommitSnapshot(trimmed, targetDocId);
          if (!res || rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return null;
          set({ projectCommits: res.commits });
          saveDesktopDocMeta(get());
          return res.commit;
        }
        if (!state.romData || !state.originalRomData) return null;
        const slot = getActiveBrowserSlot(targetDocId);
        const prevCommits = slot?.projectCommits ?? [];
        const { commits, summary } = commitBrowserProjectSnapshot(
          state.originalRomData,
          state.romData,
          prevCommits,
          trimmed
        );
        if (slot) slot.projectCommits = commits;
        set({ projectCommits: summarizeProjectCommits(commits) });
        return summary;
      });
    },

    checkoutProjectSnapshot: async (commitId) => {
      clearMatrixCache();
      const targetDocId = get().activeDocId;
      const targetDocSeq = rt.docOpSeq;

      return await enqueueWrite(async () => {
        if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        const state = get();
        if (isDesktopApp()) {
          const res = await bridgeProjectCheckoutSnapshot(commitId, targetDocId);
          if (!res || rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
          return await applyDesktopRestoredSnapshotState(
            res.hashes,
            res.undo,
            res.commits,
            targetDocId,
            targetDocSeq
          );
        }

        if (!state.romData || !state.originalRomData) return false;
        const slot = getActiveBrowserSlot(targetDocId);
        const commits = slot?.projectCommits ?? [];
        const nextRom = reconstructRomAtCommit(state.originalRomData, commits, commitId);
        const patches = diffByteSlices(state.romData, nextRom);
        const hashes = computeHashesLocal(nextRom);
        const selectedMap = state.maps.find((m) => m.id === state.selectedMapId);
        const refreshedSnap = selectedMap
          ? await extractStatusAndRawForMap(selectedMap, nextRom, state.maps, false)
          : undefined;
        if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        rt.browserRevision += 1;
        rt.extractSeq += 1;
        rt.checksumSeq += 1;
        clearMatrixCache();
        if (slot && patches.length > 0) {
          pushBrowserUndo(
            slot,
            commitId === 0 ? 'Checkout Original Baseline' : `Checkout Snapshot #${commitId}`,
            patches
          );
          slot.romData = nextRom;
          slot.hashes = hashes;
        }
        if (slot) {
          slot.checksumStatus = null;
          slot.checksumNotice = null;
        }
        set((s) => ({
          romData: nextRom,
          hashes,
          checksumStatus: null,
          checksumNotice: null,
          romRevision: rt.browserRevision,
          workspaceRevision: nextMonotonicWorkspaceRevision(s.workspaceRevision),
          undoStatus: toBrowserUndoStatus(slot, rt.browserRevision),
          romDocuments: toBrowserSummaries(targetDocId, rt.browserRevision),
          ...(refreshedSnap && selectedMap && s.selectedMapId === selectedMap.id
            ? {
                activeMatrix: refreshedSnap.activeMatrix,
                engineeringMatrix: refreshedSnap.engineeringMatrix,
                rawMatrix: refreshedSnap.rawMatrix,
                matrixFailedCells: refreshedSnap.matrixFailedCells,
                matrixConversionError: refreshedSnap.matrixConversionError,
              }
            : {}),
        }));
        void hydrateAndSyncMaps(get().maps, nextRom, targetDocId, targetDocSeq);
        void get().verifyChecksum();
        return true;
      });
    },

    restoreSavepoint: async (savepointId) => {
      const trimmed = savepointId.trim();
      if (!trimmed || !isDesktopApp()) return false;
      clearMatrixCache();
      const targetDocId = get().activeDocId;
      const targetDocSeq = rt.docOpSeq;

      return await enqueueWrite(async () => {
        if (rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        const res = await bridgeRestoreSavepoint(trimmed, targetDocId);
        if (!res || rt.docOpSeq !== targetDocSeq || get().activeDocId !== targetDocId) return false;
        const [undo, sessionSummary] = await Promise.all([
          bridgeGetUndoStatus(),
          bridgeGetRomSessionSummary().catch(() => null),
        ]);
        return await applyDesktopRestoredSnapshotState(
          res.hashes,
          undo,
          undefined,
          targetDocId,
          targetDocSeq,
          sessionSummary
        );
      });
    },
  };
}
