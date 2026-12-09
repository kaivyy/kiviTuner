import React, { useCallback, useEffect, useRef } from 'react';
import type { HexCreateMapHint } from '../components/editor';
import type { ActivityRailItemId } from '../components/workspace/activityRailModel';
import type { RightDockPanel } from '../components/workspace/rightDockModel';
import {
  bridgeConvertDiffToMap,
  bridgeScanRomHeuristicWindows,
  bridgeScanRomHeuristics,
  type DetectedMapCandidate,
  type DiffRegion,
  type DiscoveredWindowMap,
  type ScanProgressEvent,
} from '../lib/tauriBridge';
import { isDesktopApp } from '../lib/bridge/romBridge';
import { useBlindScanStore } from '../stores/useBlindScanStore';
import { useMapStore, type MapStoreState } from '../stores/useMapStore';
import type { WorkspaceTabsState } from '../stores/useWorkspaceTabsStore';
import type { MapDef } from '../types/kivi';
import type { LayoutPreset } from '../App';

export interface UseAppScannerActionsParams {
  hasRom: boolean;
  romData: Uint8Array | null;
  romRevision: number;
  activeDocId: string | null;
  selectedRange: { start: number; end: number } | null;
  waveformPitch: number;
  waveformIs16Bit: boolean;
  waveformIsBigEndian: boolean;
  scannerSensitivity: 'strict' | 'balanced' | 'aggressive';
  scannerOpSeqRef: React.MutableRefObject<number>;
  setLayoutPreset: React.Dispatch<React.SetStateAction<LayoutPreset>>;
  setHexJumpAddress: React.Dispatch<React.SetStateAction<number | null>>;
  setMapPropsModal: React.Dispatch<
    React.SetStateAction<{
      open: boolean;
      mode: 'create' | 'edit';
      map: MapDef | null;
      preset?: 'table' | 'axis' | 'scalar' | 'flag';
    }>
  >;
  setIsScanning: React.Dispatch<React.SetStateAction<boolean>>;
  setScanProgress: React.Dispatch<React.SetStateAction<ScanProgressEvent | null>>;
  setScanError?: React.Dispatch<React.SetStateAction<string | null>>;
  setHasScannedRom?: React.Dispatch<React.SetStateAction<boolean>>;
  setDetectedCandidates: React.Dispatch<React.SetStateAction<DetectedMapCandidate[]>>;
  setIsWindowScanning: React.Dispatch<React.SetStateAction<boolean>>;
  setWindowScanError: React.Dispatch<React.SetStateAction<string | null>>;
  setWindowCandidates: React.Dispatch<React.SetStateAction<DiscoveredWindowMap[]>>;
  setFocusedRailItem: React.Dispatch<React.SetStateAction<ActivityRailItemId | null>>;
  setRightPanel: (next: RightDockPanel | null) => void;
  closeOverlayDrawersIfCompact: () => void;
  handleOpenDiff: () => void;
  handleOpenMultiRomCompare?: () => void;
  openTab: WorkspaceTabsState['openTab'];
  syncMapTab: WorkspaceTabsState['syncMapTab'];
  selectMap: MapStoreState['selectMap'];
  addMaps: MapStoreState['addMaps'];
  loadRomBuffer: MapStoreState['loadRomBuffer'];
}

export function useAppScannerActions({
  hasRom,
  romData,
  romRevision,
  activeDocId,
  selectedRange,
  waveformPitch,
  waveformIs16Bit,
  waveformIsBigEndian,
  scannerSensitivity,
  scannerOpSeqRef,
  setLayoutPreset,
  setHexJumpAddress,
  setMapPropsModal,
  setIsScanning,
  setScanProgress,
  setScanError,
  setHasScannedRom,
  setDetectedCandidates,
  setIsWindowScanning,
  setWindowScanError,
  setWindowCandidates,
  setFocusedRailItem,
  setRightPanel,
  closeOverlayDrawersIfCompact,
  handleOpenDiff,
  handleOpenMultiRomCompare,
  openTab,
  syncMapTab,
  selectMap,
  addMaps,
  loadRomBuffer,
}: UseAppScannerActionsParams) {
  const windowScannerOpSeqRef = useRef(0);

  useEffect(() => {
    scannerOpSeqRef.current += 1;
    windowScannerOpSeqRef.current += 1;
    setIsScanning(false);
    setScanProgress(null);
    setIsWindowScanning(false);
  }, [activeDocId, scannerOpSeqRef, setIsScanning, setScanProgress, setIsWindowScanning]);

  const handleJumpToHex = useCallback(
    (address: number) => {
      setHexJumpAddress(address);
      openTab({ id: 'tool:hex', kind: 'hex', title: 'Hex Viewer' });
      setFocusedRailItem('hex');
      closeOverlayDrawersIfCompact();
    },
    [openTab, setHexJumpAddress, setFocusedRailItem, closeOverlayDrawersIfCompact]
  );

  const handleCreateMapFromHex = useCallback(
    (startAddress: number, byteLength: number, hint?: HexCreateMapHint) => {
      const dtype = hint?.dtype ?? 'u8';
      const endian = hint?.endian ?? 'big';
      const elemBytes =
        dtype === 'f32' || dtype === 'u32' || dtype === 'i32'
          ? 4
          : dtype === 'u16' || dtype === 'i16'
            ? 2
            : 1;
      const elemCount = Math.max(1, Math.floor(byteLength / elemBytes));
      const cols = Math.min(16, elemCount);
      const rows = Math.max(1, Math.floor(elemCount / cols));
      const factor = hint?.factor !== undefined && Number.isFinite(hint.factor) ? hint.factor : 1;
      const offset = hint?.offset !== undefined && Number.isFinite(hint.offset) ? hint.offset : 0;
      let equation = 'X';
      if (factor !== 1 && offset !== 0) {
        equation = offset >= 0 ? `X * ${factor} + ${offset}` : `X * ${factor} - ${Math.abs(offset)}`;
      } else if (factor !== 1) {
        equation = `X * ${factor}`;
      } else if (offset !== 0) {
        equation = offset >= 0 ? `X + ${offset}` : `X - ${Math.abs(offset)}`;
      }
      const decimals = dtype === 'f32' || factor !== 1 || !Number.isInteger(offset) ? 2 : 0;
      setMapPropsModal({
        open: true,
        mode: 'create',
        preset: rows === 1 && cols === 1 ? 'scalar' : 'table',
        map: {
          id: `map_hex_${startAddress.toString(16)}`,
          name: `Hex Selection @ 0x${startAddress.toString(16).toUpperCase()}`,
          category: 'Custom Tables',
          origin: 'custom',
          address: startAddress,
          rows,
          cols,
          dtype,
          endian,
          scaling: { equation, unit: 'raw', decimals },
        },
      });
    },
    [setMapPropsModal]
  );

  const handleExtractMap = () => {
    if (!selectedRange) return;
    const length = selectedRange.end - selectedRange.start;
    const cols = waveformPitch > 0 ? waveformPitch : 16;
    const stepBytes = waveformIs16Bit ? 2 : 1;
    const rows = Math.max(1, Math.floor(Math.floor(length / stepBytes) / cols));
    const newMapId = `map_custom_${Date.now()}`;
    const newMap: MapDef = {
      id: newMapId,
      name: `Candidate Map (0x${selectedRange.start.toString(16).toUpperCase()})`,
      category: 'Discovered',
      origin: 'custom',
      address: selectedRange.start,
      rows,
      cols,
      dtype: waveformIs16Bit ? 'u16' : 'u8',
      endian: waveformIsBigEndian ? 'big' : 'little',
      scaling: { equation: 'X', unit: 'raw', decimals: 0 },
    };
    const resolved = addMaps([newMap]);
    const target = resolved[0] ?? newMap;
    selectMap(target.id);
    syncMapTab(target, 'map-table');
    setLayoutPreset('standard');
  };

  const handleExtractDiffRegion = useCallback(
    async (region: DiffRegion) => {
      const startState = useMapStore.getState();
      const startDocId = startState.activeDocId;
      const startRev = startState.romRevision;
      const converted = await bridgeConvertDiffToMap(region);
      const curState = useMapStore.getState();
      if (curState.activeDocId !== startDocId || curState.romRevision !== startRev) {
        return;
      }
      const mapDef: MapDef = {
        ...converted,
        origin: 'custom',
      };
      const resolved = addMaps([mapDef]);
      const target = resolved[0] ?? mapDef;
      selectMap(target.id);
      syncMapTab(target, 'map-table');
      setLayoutPreset('standard');
    },
    [addMaps, selectMap, setLayoutPreset, syncMapTab]
  );

  const handleExtractAllDiffTables = useCallback(
    async (regions: DiffRegion[]) => {
      const startState = useMapStore.getState();
      const startDocId = startState.activeDocId;
      const startRev = startState.romRevision;
      const newMaps: MapDef[] = [];
      for (const r of regions) {
        const converted = await bridgeConvertDiffToMap(r);
        const curState = useMapStore.getState();
        if (curState.activeDocId !== startDocId || curState.romRevision !== startRev) {
          return;
        }
        newMaps.push({
          ...converted,
          origin: 'custom',
        });
      }
      const resolved = addMaps(newMaps);
      const target = resolved[0] ?? newMaps[0];
      if (target) {
        selectMap(target.id);
        syncMapTab(target, 'map-table');
        setLayoutPreset('standard');
      }
    },
    [addMaps, selectMap, setLayoutPreset, syncMapTab]
  );

  const handleRunScanner = useCallback(async () => {
    if (!hasRom) return;
    const seq = ++scannerOpSeqRef.current;
    const expectedDoc = activeDocId;
    const expectedRev = romRevision;
    setIsScanning(true);
    setScanError?.(null);
    setScanProgress({ stage: 'starting', percent: 5, message: 'Scanning ROM heuristics' });
    closeOverlayDrawersIfCompact();
    setRightPanel('scanner');
    setFocusedRailItem('scanner');
    if (isDesktopApp()) {
      const blind = useBlindScanStore.getState();
      blind.setActiveTab('blind_v2');
      setIsScanning(false);
      setScanProgress(null);
      await blind.runBlindV3Scan({ isDesktop: true });
      return;
    }
    try {
      const minConfidence =
        scannerSensitivity === 'strict' ? 85 : scannerSensitivity === 'aggressive' ? 50 : 70;
      const results = await bridgeScanRomHeuristics(romData, minConfidence);
      const cur = useMapStore.getState();
      if (
        seq !== scannerOpSeqRef.current ||
        cur.activeDocId !== expectedDoc ||
        cur.romRevision !== expectedRev
      ) {
        return;
      }
      setDetectedCandidates(results);
      setHasScannedRom?.(true);
      setScanProgress({
        stage: 'complete',
        percent: 100,
        message: `Found ${results.length} candidate(s)`,
      });
    } catch (err) {
      if (seq !== scannerOpSeqRef.current) return;
      console.error('Scan heuristics failed:', err);
      setScanError?.(err instanceof Error ? err.message : String(err));
      setScanProgress(null);
    } finally {
      if (seq === scannerOpSeqRef.current) setIsScanning(false);
    }
  }, [
    hasRom,
    activeDocId,
    romRevision,
    romData,
    scannerSensitivity,
    scannerOpSeqRef,
    closeOverlayDrawersIfCompact,
    setRightPanel,
    setIsScanning,
    setScanProgress,
    setScanError,
    setHasScannedRom,
    setFocusedRailItem,
    setDetectedCandidates,
  ]);

  const handleVbfLoadRom = useCallback(
    async (bytes: Uint8Array, baseAddress: number) => {
      const loadedHashes = await loadRomBuffer(bytes, undefined, { label: 'VBF Segment' });
      const curState = useMapStore.getState();
      if (curState.hashes?.sha256 !== loadedHashes.sha256) {
        return;
      }
      await curState.setRomBaseAddress(baseAddress);
    },
    [loadRomBuffer]
  );

  const handleRunWindowScanner = useCallback(async () => {
    if (!hasRom) {
      setWindowScanError('Load a ROM first.');
      return;
    }
    const seq = ++windowScannerOpSeqRef.current;
    const expectedDoc = activeDocId;
    const expectedRev = romRevision;
    setIsWindowScanning(true);
    setWindowScanError(null);
    try {
      const results = await bridgeScanRomHeuristicWindows(romData, [16, 12, 8], 6, 16, true);
      const cur = useMapStore.getState();
      if (
        seq !== windowScannerOpSeqRef.current ||
        cur.activeDocId !== expectedDoc ||
        cur.romRevision !== expectedRev
      ) {
        return;
      }
      if (results === null) {
        setWindowScanError('Window scan requires the desktop application.');
        setWindowCandidates([]);
        return;
      }
      setWindowCandidates(results);
    } catch (err) {
      if (seq !== windowScannerOpSeqRef.current) return;
      setWindowScanError(err instanceof Error ? err.message : String(err));
      setWindowCandidates([]);
    } finally {
      if (seq === windowScannerOpSeqRef.current) setIsWindowScanning(false);
    }
  }, [hasRom, activeDocId, romRevision, romData, setIsWindowScanning, setWindowScanError, setWindowCandidates]);

  const handleLoadCandidate = useCallback(
    (candidate: DetectedMapCandidate) => {
      const rawHint = (candidate.category_hint || 'Discovered').trim() || 'Discovered';
      const category = rawHint.startsWith('Auto-Detected')
        ? rawHint
        : `Auto-Detected / ${rawHint}`;
      const mapDef: MapDef = {
        id: candidate.id,
        name: candidate.name_hint,
        category,
        origin: 'blind_scan',
        address: candidate.start_addr,
        rows: candidate.rows,
        cols: candidate.cols,
        dtype: candidate.dtype,
        endian: candidate.endian,
        scaling: { equation: 'X', unit: 'raw', decimals: 1 },
      };
      const resolved = addMaps([mapDef]);
      const target = resolved[0] ?? mapDef;
      selectMap(target.id);
      syncMapTab(target, 'map-table');
      setLayoutPreset('standard');
    },
    [addMaps, selectMap, setLayoutPreset, syncMapTab]
  );

  const handleQuickDiff = useCallback(
    async (target: 'base' | 'stage1' = 'base') => {
      if (target === 'stage1' && handleOpenMultiRomCompare) {
        handleOpenMultiRomCompare();
        return;
      }
      handleOpenDiff();
    },
    [handleOpenDiff, handleOpenMultiRomCompare]
  );

  return {
    handleJumpToHex,
    handleCreateMapFromHex,
    handleExtractMap,
    handleExtractDiffRegion,
    handleExtractAllDiffTables,
    handleRunScanner,
    handleVbfLoadRom,
    handleRunWindowScanner,
    handleLoadCandidate,
    handleQuickDiff,
  };
}
