import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { SelectionRange } from '../components/editor';
import type { ActivityRailItemId } from '../components/workspace/activityRailModel';
import type { RightDockPanel } from '../components/workspace/rightDockModel';
import type { RomDocumentSummary } from '../lib/bridge/windowBridge';
import type {
  DetectedMapCandidate,
  DiffRegion,
  DiscoveredWindowMap,
  ScanProgressEvent,
} from '../lib/tauriBridge';
import { useCorrelationStore } from '../stores/useCorrelationStore';
import { buildSelectedMapSyncFingerprint } from '../stores/mapStoreState';
import { useTelemetryStore } from '../stores/useTelemetryStore';
import type { WorkspaceTabsState } from '../stores/useWorkspaceTabsStore';
import type { MapDef } from '../types/kivi';
import type { LayoutPreset } from '../App';

export { buildSelectedMapSyncFingerprint };

export interface UseAppRomSyncEffectsParams {
  isDesktop: boolean;
  hasRom: boolean;
  romRevision: number;
  mapsRevision?: number;
  activeDocId: string | null;
  romDocuments: RomDocumentSummary[];
  selectedMap: MapDef | undefined;
  activeMatrix: number[][] | null;
  crosshairSync: boolean;
  setTableSelection: React.Dispatch<React.SetStateAction<SelectionRange | null>>;
  setHexJumpAddress: React.Dispatch<React.SetStateAction<number | null>>;
  setLayoutPreset: React.Dispatch<React.SetStateAction<LayoutPreset>>;
  setShowMapTree: React.Dispatch<React.SetStateAction<boolean>>;
  setFocusedRailItem: React.Dispatch<React.SetStateAction<ActivityRailItemId | null>>;
  setRightPanel: (next: RightDockPanel | null) => void;
  extractMatrix: (map: MapDef) => Promise<unknown>;
  setActiveMatrix: (matrix: number[][] | null) => void;
  refreshRomSession: () => Promise<void>;
  refreshSafetyOverview: () => Promise<void>;
  checkForUpdates: (silent?: boolean) => Promise<unknown>;
  openTab: WorkspaceTabsState['openTab'];
}

export function useAppRomSyncEffects({
  isDesktop,
  hasRom,
  romRevision,
  mapsRevision = 0,
  activeDocId,
  romDocuments,
  selectedMap,
  activeMatrix,
  crosshairSync,
  setTableSelection,
  setHexJumpAddress,
  setLayoutPreset,
  setShowMapTree,
  setFocusedRailItem,
  setRightPanel,
  extractMatrix,
  setActiveMatrix,
  refreshRomSession,
  refreshSafetyOverview,
  checkForUpdates,
  openTab,
}: UseAppRomSyncEffectsParams) {
  const isMountedRef = useRef(true);
  const noticeTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const [appNotice, setAppNotice] = useState<{
    message: string;
    tone: 'info' | 'success' | 'warning';
  } | null>(null);

  const [isScanning, setIsScanning] = useState<boolean>(false);
  const [scanProgress, setScanProgress] = useState<ScanProgressEvent | null>(null);
  const [scanError, setScanError] = useState<string | null>(null);
  const [hasScannedRom, setHasScannedRom] = useState<boolean>(false);
  const [scannerSensitivity, setScannerSensitivity] = useState<
    'strict' | 'balanced' | 'aggressive'
  >('balanced');
  const [detectedCandidates, setDetectedCandidates] = useState<DetectedMapCandidate[]>([]);
  const hexMarks = useMemo(
    () =>
      detectedCandidates.map((c) => ({
        name: c.name_hint,
        start: c.start_addr,
        end: c.end_addr + 1,
      })),
    [detectedCandidates]
  );
  const [windowCandidates, setWindowCandidates] = useState<DiscoveredWindowMap[]>([]);
  const [isWindowScanning, setIsWindowScanning] = useState<boolean>(false);
  const [windowScanError, setWindowScanError] = useState<string | null>(null);

  const [diffRegions, setDiffRegions] = useState<DiffRegion[]>([]);
  const [waveformPitch, setWaveformPitch] = useState<number>(16);
  const [waveformIs16Bit, setWaveformIs16Bit] = useState<boolean>(false);
  const [waveformIsBigEndian, setWaveformIsBigEndian] = useState<boolean>(false);
  const [selectedRange, setSelectedRange] = useState<{ start: number; end: number } | null>(null);
  const [romFileName, setRomFileName] = useState<string | undefined>(undefined);

  const activeDocSummary = useMemo(
    () => romDocuments.find((d) => (activeDocId ? d.id === activeDocId : d.is_active)),
    [romDocuments, activeDocId]
  );
  const activeDocLabel =
    activeDocSummary?.label ?? romFileName ?? (hasRom ? 'loaded.bin' : undefined);

  const notify = useCallback(
    (message: string, tone: 'info' | 'success' | 'warning' = 'info') => {
      if (!isMountedRef.current) return;
      if (noticeTimerRef.current) clearTimeout(noticeTimerRef.current);
      setAppNotice({ message, tone });
      noticeTimerRef.current = setTimeout(() => {
        noticeTimerRef.current = null;
        if (isMountedRef.current) {
          setAppNotice(null);
        }
      }, 3800);
    },
    []
  );

  useEffect(() => {
    isMountedRef.current = true;
    return () => {
      isMountedRef.current = false;
      if (noticeTimerRef.current) {
        clearTimeout(noticeTimerRef.current);
        noticeTimerRef.current = null;
      }
    };
  }, []);

  useEffect(() => {
    if (!isDesktop || !hasRom) return;
    const onFocus = () => {
      void refreshRomSession();
    };
    window.addEventListener('focus', onFocus);
    return () => window.removeEventListener('focus', onFocus);
  }, [isDesktop, hasRom, refreshRomSession]);

  useEffect(() => {
    if (!isDesktop) return;
    const timer = setTimeout(() => {
      void checkForUpdates(true);
    }, 3500);
    return () => clearTimeout(timer);
  }, [isDesktop, checkForUpdates]);

  // Reset per-document transient views when active document switches or closes.
  useEffect(() => {
    setDiffRegions([]);
    setDetectedCandidates([]);
    setScanError(null);
    setHasScannedRom(false);
    setWindowCandidates([]);
    setWindowScanError(null);
    setSelectedRange(null);
    setTableSelection(null);
    setHexJumpAddress(null);
  }, [activeDocId, setHexJumpAddress, setTableSelection]);

  useEffect(() => {
    if (selectedMap) {
      setWaveformPitch(selectedMap.cols);
      setWaveformIs16Bit(selectedMap.dtype === 'u16' || selectedMap.dtype === 'i16');
      setWaveformIsBigEndian(selectedMap.endian === 'big');
    }
  }, [selectedMap]);

  const currentExtractFingerprintRef = useRef<string | null>(null);
  const extractFingerprint = useMemo(
    () => buildSelectedMapSyncFingerprint(activeDocId, romRevision, mapsRevision, selectedMap),
    [activeDocId, romRevision, mapsRevision, selectedMap]
  );
  useEffect(() => {
    if (selectedMap && hasRom) {
      if (currentExtractFingerprintRef.current !== extractFingerprint || !activeMatrix) {
        currentExtractFingerprintRef.current = extractFingerprint;
        void extractMatrix(selectedMap);
      }
    } else {
      currentExtractFingerprintRef.current = null;
      setActiveMatrix(null);
    }
  }, [selectedMap, hasRom, extractFingerprint, activeMatrix, extractMatrix, setActiveMatrix]);

  const telemetrySource = useTelemetryStore((s) => s.telemetrySource);
  const sourceEpoch = useTelemetryStore((s) => s.sourceEpoch);
  const latestFrame = useTelemetryStore((s) => s.latestFrame);
  const ecuConnectionState = useTelemetryStore((s) => s.connectionState);

  useEffect(() => {
    useCorrelationStore.getState().setSourceEpoch(sourceEpoch);
  }, [sourceEpoch]);
  useEffect(() => {
    if (selectedMap) useCorrelationStore.getState().setTargetTable(selectedMap.id, selectedMap);
    else useCorrelationStore.getState().setTargetTable(null, null);
  }, [selectedMap]);
  const lastCorrelateWarnAtRef = useRef(0);
  useEffect(() => {
    if (latestFrame && crosshairSync) {
      useCorrelationStore
        .getState()
        .correlateFrame(latestFrame)
        .catch((err) => {
          const now = Date.now();
          if (now - lastCorrelateWarnAtRef.current >= 5000) {
            lastCorrelateWarnAtRef.current = now;
            console.warn('[kiviTuner] telemetry frame correlation failed:', err);
          }
        });
    }
  }, [latestFrame, crosshairSync]);
  useEffect(() => {
    useCorrelationStore.getState().invalidateOnSourceChange(telemetrySource);
  }, [telemetrySource]);
  useEffect(() => {
    if (ecuConnectionState.state !== 'Connected') {
      useCorrelationStore.getState().invalidateOnDisconnect();
    }
  }, [ecuConnectionState.state]);

  const handleSelectRange = (start: number, end: number) => setSelectedRange({ start, end });

  const handleJumpToWaveform = useCallback(
    (startAddr: number, endAddr: number) => {
      setSelectedRange({ start: startAddr, end: endAddr });
      setLayoutPreset('full_waveform');
      void refreshSafetyOverview();
      openTab({ id: 'tool:waveform', kind: 'waveform', title: '2D Waveform' });
      setFocusedRailItem('waveform');
      if (typeof window !== 'undefined' && window.innerWidth < 1024) {
        setShowMapTree(false);
        setRightPanel(null);
      }
    },
    [openTab, refreshSafetyOverview, setFocusedRailItem, setLayoutPreset, setRightPanel, setShowMapTree]
  );

  return {
    appNotice,
    setAppNotice,
    notify,
    isScanning,
    setIsScanning,
    scanProgress,
    setScanProgress,
    scanError,
    setScanError,
    hasScannedRom,
    setHasScannedRom,
    scannerSensitivity,
    setScannerSensitivity,
    detectedCandidates,
    setDetectedCandidates,
    hexMarks,
    windowCandidates,
    setWindowCandidates,
    isWindowScanning,
    setIsWindowScanning,
    windowScanError,
    setWindowScanError,
    diffRegions,
    setDiffRegions,
    waveformPitch,
    setWaveformPitch,
    waveformIs16Bit,
    waveformIsBigEndian,
    selectedRange,
    romFileName,
    setRomFileName,
    activeDocLabel,
    handleSelectRange,
    handleJumpToWaveform,
  };
}
