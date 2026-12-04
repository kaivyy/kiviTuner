import { create } from 'zustand';
import {
  APP_VERSION,
  bridgeCheckForUpdate,
  bridgeDownloadAndInstallUpdate,
  bridgeExitForInstaller,
  bridgeRestartApp,
  type AppUpdateInfo,
  type UpdateDownloadProgress,
  type UpdateInstallOutcome,
} from '../lib/updaterBridge';
import { isDesktopApp } from '../lib/tauriBridge';
import { flushWorkspaceSessionNow } from '../lib/bridge/sessionHistoryBridge';
import { getStandaloneWindowId } from '../lib/windowControlsBridge';
import { emitWorkspaceSyncEvent } from '../lib/workspaceSyncBridge';

async function flushSessionAcrossWindows(): Promise<void> {
  if (isDesktopApp() && getStandaloneWindowId() !== null) {
    await emitWorkspaceSyncEvent({ type: 'flush-session' }).catch(() => undefined);
    await new Promise((resolve) => setTimeout(resolve, 150));
  }
  await flushWorkspaceSessionNow();
}
import { openToolOrFloating } from '../components/layout/toolWindowRegistry';

export type UpdateStatus =
  | 'idle'
  | 'checking'
  | 'up-to-date'
  | 'available'
  | 'downloading'
  | 'ready-to-restart'
  | 'error';

export interface UpdateStoreState {
  status: UpdateStatus;
  info: AppUpdateInfo | null;
  progress: UpdateDownloadProgress | null;
  installOutcome: UpdateInstallOutcome | null;
  error: string | null;
  isModalOpen: boolean;
  bannerDismissed: boolean;
  lastCheckedAt: number | null;
  activeOpSeq: number;

  openModal: () => void;
  closeModal: () => void;
  dismissBanner: () => void;
  resetError: () => void;
  cancelPending: () => void;
  checkForUpdates: (silent?: boolean) => Promise<void>;
  downloadAndInstall: () => Promise<void>;
  restartToApply: () => Promise<void>;
}

export const useUpdateStore = create<UpdateStoreState>((set, get) => ({
  status: 'idle',
  info: null,
  progress: null,
  installOutcome: null,
  error: null,
  isModalOpen: false,
  bannerDismissed: false,
  lastCheckedAt: null,
  activeOpSeq: 0,

  openModal: () => {
    if (isDesktopApp() && getStandaloneWindowId() !== 'updater') {
      void openToolOrFloating('updater', () => set({ isModalOpen: true }));
      return;
    }
    set({ isModalOpen: true });
  },
  closeModal: () => set({ isModalOpen: false }),
  dismissBanner: () => set({ bannerDismissed: true }),
  resetError: () =>
    set((s) => ({
      status: s.info?.updateAvailable ? 'available' : 'idle',
      error: null,
      progress: null,
    })),
  cancelPending: () =>
    set((s) => ({
      activeOpSeq: s.activeOpSeq + 1,
      status: s.info?.updateAvailable ? 'available' : 'idle',
      progress: null,
      error: null,
    })),

  checkForUpdates: async (silent = false) => {
    const inStandaloneUpdater = getStandaloneWindowId() === 'updater';
    const runCheckInCurrentContext = async () => {
      const currentStatus = get().status;
      if (currentStatus === 'checking' || currentStatus === 'downloading') return;
      const seq = get().activeOpSeq + 1;
      set({
        activeOpSeq: seq,
        status: 'checking',
        error: null,
        ...(!silent && !inStandaloneUpdater ? { isModalOpen: true } : {}),
      });
      try {
        const info = await bridgeCheckForUpdate();
        if (get().activeOpSeq !== seq) return;
        set({
          info,
          lastCheckedAt: Date.now(),
          status: info.updateAvailable ? 'available' : 'up-to-date',
          ...(info.updateAvailable ? { bannerDismissed: false } : {}),
        });
      } catch (err) {
        if (get().activeOpSeq !== seq) return;
        if (silent) {
          // Silent background check failures must not disrupt the user with noisy errors.
          set({ status: 'idle', error: null });
        } else {
          set({
            status: 'error',
            error: err instanceof Error ? err.message : String(err),
          });
        }
      }
    };

    if (!silent && !inStandaloneUpdater && isDesktopApp()) {
      await openToolOrFloating('updater', () => {
        void runCheckInCurrentContext();
      });
      return;
    }

    await runCheckInCurrentContext();
  },

  downloadAndInstall: async () => {
    const { info, status } = get();
    if (!info || status === 'downloading') return;
    const seq = get().activeOpSeq + 1;
    set({
      activeOpSeq: seq,
      status: 'downloading',
      error: null,
      progress: { downloaded: 0, total: info.assetSize, percent: 0, phase: 'Starting download...' },
    });
    try {
      await flushSessionAcrossWindows();
      const outcome = await bridgeDownloadAndInstallUpdate(info, (prog) => {
        if (get().activeOpSeq !== seq) return;
        set({ progress: prog });
      });
      if (get().activeOpSeq !== seq) return;
      if (outcome.mode === 'up_to_date') {
        set({
          installOutcome: outcome,
          status: 'up-to-date',
          progress: null,
        });
        return;
      }
      set({
        installOutcome: outcome,
        status: 'ready-to-restart',
        progress: {
          downloaded: info.assetSize ?? 1,
          total: info.assetSize ?? 1,
          percent: 100,
          phase: outcome.message,
        },
      });
    } catch (err) {
      if (get().activeOpSeq !== seq) return;
      set({
        status: 'error',
        progress: null,
        error: err instanceof Error ? err.message : String(err),
      });
    }
  },

  restartToApply: async () => {
    await flushSessionAcrossWindows();
    const outcome = get().installOutcome;
    if (outcome?.shouldExit) {
      await bridgeExitForInstaller();
    } else {
      await bridgeRestartApp();
    }
  },
}));

export function getInstalledVersionLabel(): string {
  return `v${APP_VERSION}`;
}
