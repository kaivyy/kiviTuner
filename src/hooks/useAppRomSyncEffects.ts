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
import { useTelemetryStore } from '../stores/useTelemetryStore';
import type { WorkspaceTabsState } from '../stores/useWorkspaceTabsStore';
import type { MapDef } from '../types/kivi';
import type { LayoutPreset } from '../App';

export interface UseAppRomSyncEffectsParams {
  isDesktop: boolean;
  hasRom: boolean;
  romRevision: number;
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
  const noticeTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const [appNotice, setAppNotice] = useState<{
    message: string;
    tone: 'info' | 'success' | 'warning';
  } | null>(null);

  const [isScanning, setIsScanning] = useState<boolean>(false);
  const [scanProgress, setScanProgress] = useState<ScanProgressEvent | null>(null);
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
    () => romDocuments.find((d) => d.id === activeDocId || d.is_active),
    [romDocuments, activeDocId]
  );
  const activeDocLabel =
    activeDocSummary?.label ?? romFileName ?? (hasRom ? 'loaded.bin' : undefined);

  const notify = useCallback(
    (message: string, tone: 'info' | 'success' | 'warning' = 'info') => {
      if (noticeTimerRef.current) clearTimeout(noticeTimerRef.current);
      setAppNotice({ message, tone });
      noticeTimerRef.current = setTimeout(() => setAppNotice(null), 3800);
    },
    []
  );

  useEffect(() => {
    return () => {
      if (noticeTimerRef.current) clearTimeout(noticeTimerRef.current);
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

  const currentMapIdRef = useRef<string | null>(null);
  const currentRevRef = useRef<number>(romRevision);
  useEffect(() => {
    if (selectedMap && hasRom) {
      if (
        currentMapIdRef.current !== selectedMap.id ||
        currentRevRef.current !== romRevision ||
        !activeMatrix
      ) {
        currentMapIdRef.current = selectedMap.id;
        currentRevRef.current = romRevision;
        void extractMatrix(selectedMap);
      }
    } else {
      currentMapIdRef.current = null;
      setActiveMatrix(null);
    }
  }, [selectedMap, hasRom, romRevision, activeMatrix, extractMatrix, setActiveMatrix]);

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
  useEffect(() => {
    if (latestFrame && crosshairSync) {
      useCorrelationStore.getState().correlateFrame(latestFrame).catch(() => {});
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
