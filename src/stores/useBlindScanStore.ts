import { create } from 'zustand';
import type { ScanProgressEvent } from '../lib/tauriBridge.ts';
import {
  bridgeBlindV3ScanWorkspaceStream,
  bridgeCancelBlindV3Scan,
  bridgeClearCustomBlindRules,
  bridgeGetBlindRulepackSummary,
  type BlindAutoWorkspaceReport,
  type BlindV3ScanWorkspaceRequest,
  type BlindV3TableEntry,
  type RulepackSummaryDto,
} from '../lib/bridge/scannerV3Bridge.ts';
import { useMapStore } from './useMapStore.ts';

export type ScannerDrawerTab = 'blind_v2' | 'heuristics' | 'window';
export type BlindDimFilter = 'all' | '2d' | '1d';

export interface BlindScanRomContext {
  docId: string | null;
  romSize: number;
  romRevision: number;
  hasRomData: boolean;
}

export interface BlindScanRunParams {
  isDesktop: boolean;
  scanFn?: (
    req: BlindV3ScanWorkspaceRequest,
    onProgress: (event: ScanProgressEvent) => void
  ) => Promise<BlindAutoWorkspaceReport | null>;
}

export interface BlindScanStoreState {
  docId: string | null;
  romSize: number;
  romRevision: number;
  hasRomData: boolean;
  baselineRomSha256: string | null;
  scanSeq: number;
  activeTab: ScannerDrawerTab;
  userSelectedTab: boolean;
  isRunning: boolean;
  progress: ScanProgressEvent | null;
  report: BlindAutoWorkspaceReport | null;
  results: BlindV3TableEntry[];
  snapshotRev: { docId: string | null; romRevision: number } | null;
  rulepackSummary: RulepackSummaryDto | null;
  notice: string | null;
  error: string | null;
  includeFlat: boolean;
  dimFilter: BlindDimFilter;
  searchQuery: string;
  expandedKey: string | null;
  visibleCount: number;
  syncRomContext: (
    docId: string | null,
    romSize: number,
    romRevision: number,
    hasRomData: boolean,
    baselineRomSha256?: string | null
  ) => void;
  ensureDefaultTab: (isDesktop: boolean) => void;
  setActiveTab: (tab: ScannerDrawerTab) => void;
  setIncludeFlat: (v: boolean) => void;
  setDimFilter: (filter: BlindDimFilter) => void;
  setSearchQuery: (query: string) => void;
  setExpandedKey: (key: string | null) => void;
  toggleExpandedKey: (key: string) => void;
  setVisibleCount: (updater: number | ((prev: number) => number)) => void;
  setNotice: (msg: string | null) => void;
  setError: (msg: string | null) => void;
  setRulepackSummary: (summary: RulepackSummaryDto | null) => void;
  loadRulepackSummaryIfNeeded: (isDesktop: boolean) => Promise<void>;
  clearCustomRules: () => Promise<void>;
  runBlindV3Scan: (params: BlindScanRunParams) => Promise<BlindAutoWorkspaceReport | null>;
  cancelBlindV3Scan: () => void;
  setWorkbenchResult: (params: {
    docId: string | null;
    romSize: number;
    romRevision: number;
    hasRomData: boolean;
    baselineRomSha256?: string | null;
    results: BlindV3TableEntry[];
    report: BlindAutoWorkspaceReport | null;
  }) => void;
  reset: () => void;
}

const INITIAL_BLIND_SCAN_FIELDS = {
  docId: null as string | null,
  romSize: 0,
  romRevision: 0,
  hasRomData: false,
  baselineRomSha256: null as string | null,
  scanSeq: 0,
  activeTab: 'blind_v2' as ScannerDrawerTab,
  userSelectedTab: false,
  isRunning: false,
  progress: null as ScanProgressEvent | null,
  report: null as BlindAutoWorkspaceReport | null,
  results: [] as BlindV3TableEntry[],
  snapshotRev: null as { docId: string | null; romRevision: number } | null,
  rulepackSummary: null as RulepackSummaryDto | null,
  notice: null as string | null,
  error: null as string | null,
  includeFlat: false,
  dimFilter: 'all' as BlindDimFilter,
  searchQuery: '',
  expandedKey: null as string | null,
  visibleCount: 150,
};

let rulepackFetchPromise: Promise<void> | null = null;

export const useBlindScanStore = create<BlindScanStoreState>((set, get) => ({
  ...INITIAL_BLIND_SCAN_FIELDS,

  syncRomContext: (docId, romSize, romRevision, hasRomData, baselineRomSha256) => {
    const cur = get();
    if (
      cur.docId === docId &&
      cur.romSize === romSize &&
      cur.romRevision === romRevision &&
      cur.hasRomData === hasRomData &&
      (baselineRomSha256 === undefined || cur.baselineRomSha256 === baselineRomSha256)
    ) {
      return;
    }
    // A revision-only bump means the *same* document was edited in place
    // (cell edit, undo, checksum repair). Wiping `report`/`results` there would
    // make `isReportRevisionStale` permanently false and kill both stale
    // banners, and it would destroy the scan the user is reviewing. If the
    // baseline ROM SHA-256 changed, however, a different same-size ROM replaced
    // the document slot and cached scan results/filters must reset.
    const sameBaseline =
      baselineRomSha256 === undefined ||
      cur.baselineRomSha256 === null ||
      baselineRomSha256 === null ||
      cur.baselineRomSha256 === baselineRomSha256;
    const sameDocument =
      cur.docId === docId &&
      cur.romSize === romSize &&
      cur.hasRomData === hasRomData &&
      cur.docId !== null &&
      sameBaseline;
    if (sameDocument) {
      const nextSeq = cur.scanSeq + 1;
      if (cur.isRunning) {
        void bridgeCancelBlindV3Scan();
      }
      set({
        romRevision,
        ...(baselineRomSha256 !== undefined ? { baselineRomSha256 } : {}),
        scanSeq: nextSeq,
        isRunning: false,
        progress: null,
      });
      return;
    }
    const nextSeq = cur.scanSeq + 1;
    if (cur.isRunning) {
      void bridgeCancelBlindV3Scan();
    }
    set({
      docId,
      romSize,
      romRevision,
      hasRomData,
      baselineRomSha256: baselineRomSha256 ?? null,
      scanSeq: nextSeq,
      isRunning: false,
      progress: null,
      report: null,
      results: [],
      snapshotRev: null,
      notice: null,
      error: null,
      expandedKey: null,
      visibleCount: 150,
      // Filters are per-document: a query or 1D/2D toggle left over from the
      // previous ROM would silently hide every row of the new scan.
      searchQuery: '',
      dimFilter: 'all',
    });
  },

  ensureDefaultTab: (isDesktop) => {
    const cur = get();
    if (!cur.userSelectedTab && !isDesktop && cur.activeTab === 'blind_v2') {
      set({ activeTab: 'heuristics' });
    }
  },

  setActiveTab: (activeTab) => set({ activeTab, userSelectedTab: true }),

  setIncludeFlat: (includeFlat) => set({ includeFlat }),

  setDimFilter: (dimFilter) => set({ dimFilter, visibleCount: 150 }),

  setSearchQuery: (searchQuery) => set({ searchQuery, visibleCount: 150 }),

  setExpandedKey: (expandedKey) => set({ expandedKey }),

  toggleExpandedKey: (key) =>
    set((s) => ({ expandedKey: s.expandedKey === key ? null : key })),

  setVisibleCount: (updater) =>
    set((s) => ({
      visibleCount: typeof updater === 'function' ? updater(s.visibleCount) : updater,
    })),

  setNotice: (notice) => set({ notice }),

  setError: (error) => set({ error }),

  setRulepackSummary: (rulepackSummary) => set({ rulepackSummary }),

  loadRulepackSummaryIfNeeded: async (isDesktop) => {
    if (!isDesktop || get().rulepackSummary !== null) return;
    if (rulepackFetchPromise) return rulepackFetchPromise;
    rulepackFetchPromise = bridgeGetBlindRulepackSummary()
      .then((res) => {
        if (res) {
          set({ rulepackSummary: res });
        }
      })
      .catch((err) => {
        const msg = err instanceof Error ? err.message : String(err);
        console.warn('Failed to load Blind V3 rulepack summary:', msg);
        set({ notice: `Rulepack metadata unavailable: ${msg}` });
      })
      .finally(() => {
        rulepackFetchPromise = null;
      });
    return rulepackFetchPromise;
  },

  clearCustomRules: async () => {
    set({ error: null });
    try {
      const res = await bridgeClearCustomBlindRules();
      if (res) {
        set({
          rulepackSummary: res,
          notice: 'Cleared custom local rulepack; using bundled Blind V3 + starter rules.',
        });
      }
    } catch (err) {
      set({ error: err instanceof Error ? err.message : String(err) });
    }
  },

  runBlindV3Scan: async ({ isDesktop, scanFn }) => {
    const mapState = useMapStore.getState();
    const expectedDoc = mapState.activeDocId;
    const expectedSize = mapState.romSize;
    const expectedRevision = mapState.romRevision;
    const hasRom = mapState.romLoaded || Boolean(mapState.romData);
    if (!hasRom) return null;

    if (!isDesktop) {
      set({ error: 'Blind Auto V3 runs in the desktop Rust backend.' });
      return null;
    }

    const expectedBaselineSha = mapState.baselineRomSha256 ?? mapState.hashes?.sha256 ?? null;
    get().syncRomContext(expectedDoc, expectedSize, expectedRevision, hasRom, expectedBaselineSha);
    const seq = get().scanSeq + 1;
    const includeFlat = get().includeFlat;
    let abortedStale = false;

    set({
      scanSeq: seq,
      isRunning: true,
      error: null,
      notice: null,
      visibleCount: 150,
      progress: {
        stage: 'starting',
        percent: 5,
        message: 'Running dynamic Blind Auto V3...',
      },
    });

    const invokeScan = scanFn ?? bridgeBlindV3ScanWorkspaceStream;

    try {
      const report = await invokeScan(
        {
          include_curves: true,
          include_flat: includeFlat,
          dtc_min_entries: 10,
          run_checksum_sweep: true,
        },
        (ev) => {
          if (seq !== get().scanSeq) return;
          if (ev.stage === 'stale') {
            abortedStale = true;
            set({
              scanSeq: seq + 1,
              isRunning: false,
              progress: null,
              error: ev.message || 'ROM changed during V3 scan. Please re-run Auto-Scan.',
            });
            return;
          }
          set({ progress: ev });
        }
      );

      const liveMap = useMapStore.getState();
      const stillSameRom =
        liveMap.activeDocId === expectedDoc &&
        liveMap.romSize === expectedSize &&
        liveMap.romRevision === expectedRevision;

      if (abortedStale || seq !== get().scanSeq || !stillSameRom) {
        return null;
      }

      if (!report) {
        set({
          error: 'Blind Auto V3 returned no result.',
          results: [],
          report: null,
          snapshotRev: null,
        });
        return null;
      }

      set({
        report,
        results: report.core.tables,
        snapshotRev: { docId: expectedDoc, romRevision: expectedRevision },
        error: report.is_stale
          ? 'ROM changed while Blind V3 was running; results belong to the previous ROM.'
          : null,
        progress: {
          stage: 'complete',
          percent: 100,
          message: `Blind V3: ${report.core.tables.length} maps (${report.core.classified_count} cls)`,
        },
      });
      return report;
    } catch (err) {
      if (seq === get().scanSeq) {
        set({ error: err instanceof Error ? err.message : String(err) });
      }
      return null;
    } finally {
      if (seq === get().scanSeq) {
        set({ isRunning: false });
      }
    }
  },

  cancelBlindV3Scan: () => {
    const nextSeq = get().scanSeq + 1;
    void bridgeCancelBlindV3Scan();
    set({
      scanSeq: nextSeq,
      isRunning: false,
      progress: null,
      notice: 'Blind V3 scan cancelled.',
    });
  },

  setWorkbenchResult: ({
    docId,
    romSize,
    romRevision,
    hasRomData,
    baselineRomSha256,
    results,
    report,
  }) => {
    const cur = get();
    if (cur.isRunning) {
      void bridgeCancelBlindV3Scan();
    }
    set({
      docId,
      romSize,
      romRevision,
      hasRomData,
      baselineRomSha256: baselineRomSha256 !== undefined ? baselineRomSha256 : cur.baselineRomSha256,
      scanSeq: cur.scanSeq + 1,
      isRunning: false,
      results,
      report,
      snapshotRev: { docId, romRevision },
      error: null,
      expandedKey: null,
      progress: report
        ? {
            stage: 'complete',
            percent: 100,
            message: `Blind V3: ${report.core.tables.length} maps (${report.core.classified_count} cls)`,
          }
        : null,
    });
  },

  reset: () => {
    rulepackFetchPromise = null;
    set({ ...INITIAL_BLIND_SCAN_FIELDS });
  },
}));

// Keep Blind V3 cache strictly scoped to the currently active ROM and free heap immediately on close/switch.
let prevSubDocId: string | null = null;
let prevSubRomSize = 0;
let prevSubRomRev = 0;
let prevSubHasRom = false;
let prevSubBaselineSha: string | null = null;
let subInitialized = false;

useMapStore.subscribe((state) => {
  const nextDocId = state.activeDocId;
  const nextRomSize = state.romSize;
  const nextRomRev = state.romRevision;
  const nextHasRom = state.romLoaded || Boolean(state.romData);
  const nextBaselineSha = state.baselineRomSha256 ?? state.hashes?.sha256 ?? null;
  if (
    subInitialized &&
    prevSubDocId === nextDocId &&
    prevSubRomSize === nextRomSize &&
    prevSubRomRev === nextRomRev &&
    prevSubHasRom === nextHasRom &&
    prevSubBaselineSha === nextBaselineSha
  ) {
    return;
  }
  subInitialized = true;
  prevSubDocId = nextDocId;
  prevSubRomSize = nextRomSize;
  prevSubRomRev = nextRomRev;
  prevSubHasRom = nextHasRom;
  prevSubBaselineSha = nextBaselineSha;
  useBlindScanStore
    .getState()
    .syncRomContext(nextDocId, nextRomSize, nextRomRev, nextHasRom, nextBaselineSha);
});
