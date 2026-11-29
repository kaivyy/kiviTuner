import React, { useCallback, useEffect, useMemo, useRef } from 'react';
import type {
  CellDisplayMode,
  HeatmapTableHandle,
  HexCreateMapHint,
  SelectionRange,
  TablePalette,
} from '../components/editor';
import type { ActivityRailItemId } from '../components/workspace/activityRailModel';
import type { RightDockPanel } from '../components/workspace/rightDockModel';
import type { RomDocumentSummary, UndoStatus } from '../lib/bridge/windowBridge';
import {
  assessExportChecksum,
  resolveExportSaveDecision,
  type ChecksumCoverage,
  type ExportChecksumAssessment,
} from '../lib/exportChecksumGuard';
import {
  buildCalibrationReportMarkdown,
  downloadTextFile,
  exportDefinitions,
  saveRomBytesToDisk,
  serializeMapToCsv,
} from '../lib/exportHelpers';
import type { DetailedContentVerdict } from '../lib/pairVerifyLocal';
import type { SmartBatchImportOutcome, SmartImportFileInput } from '../lib/smartImport';
import {
  bridgeConvertDiffToMap,
  bridgeExportEcuIni,
  bridgeExportKpAr,
  bridgeExportXdfXml,
  bridgeScanRomHeuristicWindows,
  bridgeScanRomHeuristics,
  isDesktopApp,
  type DetectedMapCandidate,
  type DiffRegion,
  type DiscoveredWindowMap,
  type ScanProgressEvent,
} from '../lib/tauriBridge';
import type { XdfChecksumDef } from '../lib/xdfParser';
import { useMapStore, type MapStoreState, type RecentRomEntry } from '../stores/useMapStore';
import { useTelemetryStore, type TelemetryState } from '../stores/useTelemetryStore';
import type { WorkspaceTab, WorkspaceTabsState } from '../stores/useWorkspaceTabsStore';
import type { BinaryHashes, MapDef, SignatureMatchResult } from '../types/kivi';
import type { LayoutPreset } from '../App';

export interface UseAppDocumentActionsParams {
  isDesktop: boolean;
  hasRom: boolean;
  romSize: number;
  romData: Uint8Array | null;
  romRevision: number;
  activeDocId: string | null;
  activeDocLabel: string | undefined;
  romFileName: string | undefined;
  romDocuments: RomDocumentSummary[];
  recentRoms: RecentRomEntry[];
  hashes: BinaryHashes | null;
  undoStatus: UndoStatus;
  checksumStatus: MapStoreState['checksumStatus'];
  checksumAlgorithmName: string | null;
  checksumNotice: string | null;
  checksumCoverage: ChecksumCoverage;
  flasherMayBeRequired: boolean;
  xdfChecksums: XdfChecksumDef[];
  maps: MapDef[];
  selectedMap: MapDef | undefined;
  activeMatrix: number[][] | null;
  baseMatrix: number[][] | null;
  activeTab: WorkspaceTab | undefined;
  tabs: WorkspaceTab[];
  selectedRange: { start: number; end: number } | null;
  waveformPitch: number;
  waveformIs16Bit: boolean;
  waveformIsBigEndian: boolean;
  scannerSensitivity: 'strict' | 'balanced' | 'aggressive';
  smartImportSeqRef: React.MutableRefObject<number>;
  scannerOpSeqRef: React.MutableRefObject<number>;
  binFileInputRef: React.RefObject<HTMLInputElement | null>;
  heatmapActionRef: React.RefObject<HeatmapTableHandle | null>;
  notify: (message: string, tone?: 'info' | 'success' | 'warning') => void;
  setPendingSmartConfirm: React.Dispatch<
    React.SetStateAction<{
      inputs: SmartImportFileInput[];
      fileName: string | null;
      verdict: DetailedContentVerdict | null;
      signatureMatch?: SignatureMatchResult | null;
      passwordRequiredFileName?: string | null;
    } | null>
  >;
  setIsWindowDragActive: React.Dispatch<React.SetStateAction<boolean>>;
  setRomFileName: React.Dispatch<React.SetStateAction<string | undefined>>;
  setLayoutPreset: React.Dispatch<React.SetStateAction<LayoutPreset>>;
  setExportGuardError: React.Dispatch<React.SetStateAction<string | null>>;
  setPendingExportSave: React.Dispatch<React.SetStateAction<{ forcePicker: boolean } | null>>;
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
  setDetectedCandidates: React.Dispatch<React.SetStateAction<DetectedMapCandidate[]>>;
  setIsWindowScanning: React.Dispatch<React.SetStateAction<boolean>>;
  setWindowScanError: React.Dispatch<React.SetStateAction<string | null>>;
  setWindowCandidates: React.Dispatch<React.SetStateAction<DiscoveredWindowMap[]>>;
  setFocusedRailItem: React.Dispatch<React.SetStateAction<ActivityRailItemId | null>>;
  setRightPanel: (next: RightDockPanel | null) => void;
  setDisplayMode: React.Dispatch<React.SetStateAction<CellDisplayMode>>;
  setPalette: React.Dispatch<React.SetStateAction<TablePalette>>;
  closeOverlayDrawersIfCompact: () => void;
  handleOpenWaveformTab: () => void;
  handleOpenMemoryMapTab: () => void;
  handleOpenDiff: () => void;
  openTab: WorkspaceTabsState['openTab'];
  activateTab: WorkspaceTabsState['activateTab'];
  closeTab: WorkspaceTabsState['closeTab'];
  setTabKind: WorkspaceTabsState['setTabKind'];
  syncMapTab: WorkspaceTabsState['syncMapTab'];
  toggleSplitView: WorkspaceTabsState['toggleSplitView'];
  selectMap: MapStoreState['selectMap'];
  addMaps: MapStoreState['addMaps'];
  importSmartFiles: MapStoreState['importSmartFiles'];
  loadRomBuffer: MapStoreState['loadRomBuffer'];
  openRomDocument: MapStoreState['openRomDocument'];
  openRomDocumentFile: MapStoreState['openRomDocumentFile'];
  switchRomDocument: MapStoreState['switchRomDocument'];
  loadXdfString: MapStoreState['loadXdfString'];
  exportKiviProject: MapStoreState['exportKiviProject'];
  importKiviProject: MapStoreState['importKiviProject'];
  exportRom: MapStoreState['exportRom'];
  setActiveMatrix: MapStoreState['setActiveMatrix'];
  updateMatrix: MapStoreState['updateMatrix'];
  patchActiveMapCells: MapStoreState['patchActiveMapCells'];
  patchActiveMapRawCells: MapStoreState['patchActiveMapRawCells'];
  patchMapAxis: MapStoreState['patchMapAxis'];
  revertMapToOriginal: MapStoreState['revertMapToOriginal'];
  exportDatalogCsv: TelemetryState['exportDatalogCsv'];
}

export function useAppDocumentActions({
  isDesktop,
  hasRom,
  romSize,
  romData,
  romRevision,
  activeDocId,
  activeDocLabel,
  romFileName,
  romDocuments,
  recentRoms,
  hashes,
  undoStatus,
  checksumStatus,
  checksumAlgorithmName,
  checksumNotice,
  checksumCoverage,
  flasherMayBeRequired,
  xdfChecksums,
  maps,
  selectedMap,
  activeMatrix,
  baseMatrix,
  activeTab,
  tabs,
  selectedRange,
  waveformPitch,
  waveformIs16Bit,
  waveformIsBigEndian,
  scannerSensitivity,
  smartImportSeqRef,
  scannerOpSeqRef,
  binFileInputRef,
  heatmapActionRef,
  notify,
  setPendingSmartConfirm,
  setIsWindowDragActive,
  setRomFileName,
  setLayoutPreset,
  setExportGuardError,
  setPendingExportSave,
  setHexJumpAddress,
  setMapPropsModal,
  setIsScanning,
  setScanProgress,
  setDetectedCandidates,
  setIsWindowScanning,
  setWindowScanError,
  setWindowCandidates,
  setFocusedRailItem,
  setRightPanel,
  setDisplayMode,
  setPalette,
  closeOverlayDrawersIfCompact,
  handleOpenWaveformTab,
  handleOpenMemoryMapTab,
  handleOpenDiff,
  openTab,
  activateTab,
  closeTab,
  setTabKind,
  syncMapTab,
  toggleSplitView,
  selectMap,
  addMaps,
  importSmartFiles,
  loadRomBuffer,
  openRomDocument,
  openRomDocumentFile,
  switchRomDocument,
  loadXdfString,
  exportKiviProject,
  importKiviProject,
  exportRom,
  setActiveMatrix,
  updateMatrix,
  patchActiveMapCells,
  patchActiveMapRawCells,
  patchMapAxis,
  revertMapToOriginal,
  exportDatalogCsv,
}: UseAppDocumentActionsParams) {
  const handleApplySmartImportOutcome = useCallback(
    async (outcome: SmartBatchImportOutcome, inputs: SmartImportFileInput[]) => {
      if (outcome.loaded_datalog && outcome.localDatalogCsv) {
        await useTelemetryStore.getState().importDatalogCsv(outcome.localDatalogCsv);
      }

      if (
        outcome.awaiting_confirmation &&
        (outcome.verification || outcome.password_required_file_name)
      ) {
        setPendingSmartConfirm({
          inputs,
          fileName: outcome.password_required_file_name ?? outcome.mismatch_file_name,
          verdict: outcome.verification ?? null,
          signatureMatch: outcome.signature_match ?? null,
          passwordRequiredFileName: outcome.password_required_file_name ?? null,
        });
        notify(
          outcome.password_required_file_name
            ? `Password required to unlock ${outcome.password_required_file_name}.`
            : `Definition mismatch on ${outcome.mismatch_file_name ?? 'file'}: confirmation required.`,
          'warning'
        );
        return;
      }

      const curState = useMapStore.getState();
      const loadedDoc = curState.romDocuments.find((d) => d.id === curState.activeDocId);
      if (loadedDoc?.label) {
        setRomFileName(loadedDoc.label);
      }

      if (outcome.maps.length > 0) {
        syncMapTab(outcome.maps[0], 'map-table');
      } else if (outcome.loaded_rom) {
        openTab({ id: 'tool:memory-map', kind: 'memory-map', title: 'ROM Memory Map' });
        setLayoutPreset('memory_map');
      }

      if (outcome.errors.length > 0) {
        notify(outcome.errors.join(' | '), 'warning');
      } else if (outcome.warnings.length > 0) {
        notify(outcome.warnings[0], 'warning');
      } else {
        const parts: string[] = [];
        if (outcome.loaded_rom) parts.push('ROM');
        if (outcome.loaded_definitions) parts.push(`${outcome.maps.length} definition(s)`);
        if (outcome.loaded_project) parts.push('project bundle');
        if (outcome.loaded_datalog) parts.push('telemetry datalog');
        notify(
          parts.length > 0
            ? `Smart Import loaded ${parts.join(', ')}.`
            : 'No recognized ECU files imported.',
          parts.length > 0 ? 'success' : 'warning'
        );
      }
    },
    [notify, openTab, syncMapTab]
  );

  const handleRunSmartImportBatch = useCallback(
    async (inputs: SmartImportFileInput[]) => {
      if (inputs.length === 0) return;
      const seq = ++smartImportSeqRef.current;
      try {
        const outcome = await importSmartFiles(inputs);
        if (seq !== smartImportSeqRef.current) return;
        await handleApplySmartImportOutcome(outcome, inputs);
      } catch (err) {
        if (seq !== smartImportSeqRef.current) return;
        notify(
          `Smart Import failed: ${err instanceof Error ? err.message : String(err)}`,
          'warning'
        );
      }
    },
    [importSmartFiles, handleApplySmartImportOutcome, notify]
  );

  const handleSmartDropFiles = useCallback(
    async (fileList: FileList | File[]) => {
      const files = Array.from(fileList);
      if (files.length === 0) return;
      const inputs: SmartImportFileInput[] = await Promise.all(
        files.map(async (f) => ({
          file_name: f.name,
          bytes: new Uint8Array(await f.arrayBuffer()),
        }))
      );
      await handleRunSmartImportBatch(inputs);
    },
    [handleRunSmartImportBatch]
  );

  const handleSmartImportInputSelected = useCallback(
    async (e: React.ChangeEvent<HTMLInputElement>) => {
      const files = e.target.files;
      if (!files || files.length === 0) return;
      try {
        await handleSmartDropFiles(files);
      } finally {
        e.target.value = '';
      }
    },
    [handleSmartDropFiles]
  );

  const runSmartDropRef = useRef(handleRunSmartImportBatch);
  const windowScannerOpSeqRef = useRef(0);
  runSmartDropRef.current = handleRunSmartImportBatch;

  useEffect(() => {
    if (!isDesktop) return;
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void import('@tauri-apps/api/webview')
      .then(async ({ getCurrentWebview }) => {
        const stop = await getCurrentWebview().onDragDropEvent((event) => {
          if (disposed) return;
          if (event.payload.type === 'enter' || event.payload.type === 'over') {
            setIsWindowDragActive(true);
          } else if (event.payload.type === 'leave') {
            setIsWindowDragActive(false);
          } else if (event.payload.type === 'drop') {
            setIsWindowDragActive(false);
            const inputs: SmartImportFileInput[] = event.payload.paths.map((p) => ({
              file_name: p.split(/[/\\]/).pop() || p,
              path: p,
            }));
            void runSmartDropRef.current(inputs);
          }
        });
        if (disposed) {
          stop();
          return;
        }
        unlisten = stop;
      })
      .catch(() => {
        // Ignore drag-drop setup in unsupported webview contexts
      });
    return () => {
      disposed = true;
      if (unlisten) {
        unlisten();
        unlisten = null;
      }
    };
  }, [isDesktop]);

  const handleToggleSplitView = useCallback(() => {
    toggleSplitView({ id: 'tool:hex', kind: 'hex', title: 'Hex Viewer' });
  }, [toggleSplitView]);

  const handleChangeMatrix = useCallback(
    (newMatrix: number[][]) => {
      if (selectedMap) void updateMatrix(selectedMap, newMatrix);
      else setActiveMatrix(newMatrix);
    },
    [selectedMap, updateMatrix, setActiveMatrix]
  );

  const handlePatchCells = useCallback(
    (edits: Array<{ row: number; col: number; value: number }>, label?: string) => {
      if (selectedMap) {
        void patchActiveMapCells(selectedMap, edits, label);
      }
    },
    [selectedMap, patchActiveMapCells]
  );

  const handlePatchRawCells = useCallback(
    (edits: Array<{ row: number; col: number; value: number }>, label?: string) => {
      if (selectedMap) {
        void patchActiveMapRawCells(selectedMap, edits, label);
      }
    },
    [selectedMap, patchActiveMapRawCells]
  );

  const handlePatchAxis = useCallback(
    async (
      axisKind: 'x' | 'y',
      newBreakpoints: number[],
      resampleZ: boolean,
      label?: string
    ): Promise<boolean> => {
      if (!selectedMap) return false;
      return await patchMapAxis(selectedMap, axisKind, newBreakpoints, resampleZ, label);
    },
    [selectedMap, patchMapAxis]
  );

  const handleBinFileSelected = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    try {
      await loadRomBuffer(new Uint8Array(await file.arrayBuffer()), undefined, { label: file.name });
      setRomFileName(file.name);
      handleOpenWaveformTab();
      notify(`Loaded ${file.name}`);
    } catch (err) {
      notify(`Failed to open ROM: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      e.target.value = '';
    }
  };

  const handleOpenMultiRomSelected = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    try {
      await openRomDocument(new Uint8Array(await file.arrayBuffer()), { label: file.name });
      setRomFileName(file.name);
      notify(`Opened project tab ${file.name}`);
    } catch (err) {
      notify(`Failed to open tab: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      e.target.value = '';
    }
  };

  const handleXdfFileSelected = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      if (bytes.length >= 2 && bytes[0] === 0x05 && bytes[1] === 0x22) {
        throw new Error(
          'Encrypted XDF file: this XDF uses protected binary encoding (header 05 22 97 00) and cannot be imported without decryption'
        );
      }
      const defs = await loadXdfString(new TextDecoder('utf-8').decode(bytes));
      if (defs.length > 0) {
        syncMapTab(defs[0], 'map-table');
      }
      notify(`Loaded ${defs.length} map definition(s)`);
    } catch (err) {
      notify(`Failed to parse XDF: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      e.target.value = '';
    }
  };

  const handleExportKiviProject = useCallback(async () => {
    try {
      const jsonStr = await exportKiviProject();
      if (!jsonStr) {
        notify('Load a ROM before saving a .kiviproj bundle');
        return;
      }
      const filename = `${(romFileName || 'project').replace(/\.[^.]+$/, '')}.kiviproj`;
      downloadTextFile(jsonStr, filename, 'application/json;charset=utf-8');
      notify(`Saved project bundle ${filename}`);
    } catch (err) {
      notify(`Export .kiviproj failed: ${err instanceof Error ? err.message : String(err)}`);
    }
  }, [exportKiviProject, romFileName, notify]);

  const handleKiviProjFileSelected = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    try {
      const text = await file.text();
      const ok = await importKiviProject(text);
      if (ok) {
        setRomFileName(file.name);
        const curMaps = useMapStore.getState().maps;
        if (curMaps.length > 0) syncMapTab(curMaps[0], 'map-table');
        notify(`Imported project bundle ${file.name}`);
      }
    } catch (err) {
      notify(`Failed to load .kiviproj: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      e.target.value = '';
    }
  };

  const handleImportDefFileSelected = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      if (bytes.length >= 2 && bytes[0] === 0x05 && bytes[1] === 0x22) {
        throw new Error(
          'Encrypted XDF file: this XDF uses protected binary encoding (header 05 22 97 00) and cannot be imported without decryption'
        );
      }
      const text = new TextDecoder('utf-8').decode(bytes);
      if (file.name.toLowerCase().endsWith('.xdf') || file.name.toLowerCase().endsWith('.xml')) {
        const defs = await loadXdfString(text);
        if (defs.length > 0) syncMapTab(defs[0], 'map-table');
        notify(`Imported ${defs.length} definition(s) from ${file.name}`);
      } else {
        const parsed = JSON.parse(text) as MapDef[] | { maps?: MapDef[] };
        const incoming = Array.isArray(parsed) ? parsed : Array.isArray(parsed.maps) ? parsed.maps : [];
        if (incoming.length === 0) {
          notify('No map definitions found in JSON file.');
          return;
        }
        addMaps(incoming);
        syncMapTab(incoming[0], 'map-table');
        notify(`Imported ${incoming.length} definition(s) from ${file.name}`);
      }
    } catch (err) {
      notify(`Definition import failed: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      e.target.value = '';
    }
  };

  const executeSaveRomBytes = useCallback(
    async (forcePicker: boolean, assessmentOverride?: ExportChecksumAssessment) => {
      const bytes = await exportRom();
      if (!bytes) {
        notify('Load a ROM first before saving.');
        return false;
      }
      const suggested = activeDocLabel ? `edited_${activeDocLabel}` : 'kivituner_modified.bin';
      const outcome = await saveRomBytesToDisk(bytes, suggested, forcePicker);
      if (outcome.saved) {
        const latestState = useMapStore.getState();
        const assessment =
          assessmentOverride ??
          assessExportChecksum({
            checksumStatus: latestState.checksumStatus,
            checksumAlgorithmName: latestState.checksumAlgorithmName,
            checksumNotice: latestState.checksumNotice,
            checksumCoverage: latestState.checksumCoverage,
            flasherMayBeRequired: latestState.flasherMayBeRequired,
            xdfChecksumCount: latestState.xdfChecksums.length,
            undoCount: latestState.undoStatus.undo_count,
          });
        notify(assessment.exportNoticeMessage(outcome.filename), assessment.exportNoticeTone);
      }
      return outcome.saved;
    },
    [exportRom, activeDocLabel, notify]
  );

  const exportChecksumAssessment = useMemo(
    () =>
      assessExportChecksum({
        checksumStatus,
        checksumAlgorithmName,
        checksumNotice,
        checksumCoverage,
        flasherMayBeRequired,
        xdfChecksumCount: xdfChecksums.length,
        undoCount: undoStatus.undo_count,
      }),
    [
      checksumStatus,
      checksumAlgorithmName,
      checksumNotice,
      checksumCoverage,
      flasherMayBeRequired,
      xdfChecksums.length,
      undoStatus.undo_count,
    ]
  );

  const handleSaveRom = useCallback(
    async (forcePicker = false) => {
      const decision = resolveExportSaveDecision(hasRom, exportChecksumAssessment);
      if (!hasRom) {
        notify('Load a ROM first before saving.');
        return;
      }
      if (decision.canSaveDirect) {
        await executeSaveRomBytes(forcePicker, exportChecksumAssessment);
        return;
      }
      setExportGuardError(null);
      setPendingExportSave({ forcePicker });
    },
    [hasRom, executeSaveRomBytes, exportChecksumAssessment, notify]
  );

  const handleExportCsv = useCallback(() => {
    if (!selectedMap || !activeMatrix) {
      notify('Select a loaded calibration table to export CSV.');
      return;
    }
    const csv = serializeMapToCsv(selectedMap, activeMatrix, baseMatrix);
    const cleanName = selectedMap.name.replace(/[^A-Za-z0-9_-]/g, '_');
    downloadTextFile(csv, `${cleanName}.csv`, 'text/csv;charset=utf-8');
    notify(`Exported ${cleanName}.csv`);
  }, [selectedMap, activeMatrix, baseMatrix, notify]);

  const handleExportReport = useCallback(() => {
    if (!hasRom) {
      notify('Load a ROM first to export a calibration report.');
      return;
    }
    const md = buildCalibrationReportMarkdown({
      romLabel: activeDocLabel ?? 'loaded.bin',
      romSize,
      hashes,
      checksumStatus,
      checksumAlgorithmName,
      maps,
      selectedMap,
      activeMatrix,
      baseMatrix,
    });
    downloadTextFile(md, 'kivituner_calibration_report.md', 'text/markdown;charset=utf-8');
    notify('Exported kivituner_calibration_report.md');
  }, [
    hasRom,
    activeDocLabel,
    romSize,
    hashes,
    checksumStatus,
    checksumAlgorithmName,
    maps,
    selectedMap,
    activeMatrix,
    baseMatrix,
    notify,
  ]);

  const handleExportDef = useCallback(
    async (format: 'xdf' | 'json' | 'ini' | 'kp') => {
      try {
        if (format === 'xdf') {
          const xml = await bridgeExportXdfXml(activeDocLabel ?? 'kiviTuner Calibration', maps);
          if (xml) {
            downloadTextFile(xml, 'kivituner_export.xdf', 'application/xml');
            notify('Exported kivituner_export.xdf');
            return;
          }
        } else if (format === 'ini') {
          const ini = await bridgeExportEcuIni('kiviTuner Export 1.0', undefined, maps);
          if (ini) {
            downloadTextFile(ini, 'kivituner_export.ini');
            notify('Exported kivituner_export.ini');
            return;
          }
        } else if (format === 'kp') {
          const kp = await bridgeExportKpAr(activeDocLabel ?? 'kiviTuner', maps);
          if (kp) {
            downloadTextFile(kp, 'kivituner_export.kp.txt');
            notify('Exported kivituner_export.kp.txt');
            return;
          }
        }
        const stateNow = useMapStore.getState();
        const fallback = exportDefinitions(
          maps,
          format,
          romSize,
          format === 'xdf'
            ? {
                header: stateNow.xdfHeaderMeta ?? undefined,
                lookupTables: stateNow.xdfLookupTables,
                syncGroups: stateNow.xdfSyncGroups,
              }
            : undefined
        );
        downloadTextFile(fallback.content, fallback.filename, fallback.mime);
        notify(`Exported ${fallback.filename}`);
      } catch (err) {
        notify(`Export failed: ${err instanceof Error ? err.message : String(err)}`);
      }
    },
    [maps, activeDocLabel, romSize, notify]
  );

  const handleExportLogCsv = useCallback(async () => {
    try {
      const csv = await exportDatalogCsv();
      if (!csv) return;
      downloadTextFile(csv, `kivi_datalog_${Date.now()}.csv`, 'text/csv;charset=utf-8');
      notify('Exported telemetry CSV datalog');
    } catch (err) {
      notify(`Failed to export datalog: ${err instanceof Error ? err.message : String(err)}`);
    }
  }, [exportDatalogCsv, notify]);

  const handleJumpToHex = useCallback(
    (address: number) => {
      setHexJumpAddress(address);
      openTab({ id: 'tool:hex', kind: 'hex', title: 'Hex Viewer' });
    },
    [openTab]
  );

  const handleCreateMapFromHex = useCallback(
    (startAddress: number, byteLength: number, hint?: HexCreateMapHint) => {
      const dtype = hint?.dtype ?? 'u8';
      const endian = hint?.endian ?? 'big';
      const elemBytes = dtype === 'f32' || dtype === 'u32' || dtype === 'i32' ? 4 : dtype === 'u16' || dtype === 'i16' ? 2 : 1;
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
    []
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
    addMaps([newMap]);
    selectMap(newMapId);
    syncMapTab(newMap, 'map-table');
    setLayoutPreset('standard');
  };

  const handleExtractDiffRegion = useCallback(
    async (region: DiffRegion) => {
      const mapDef: MapDef = {
        ...(await bridgeConvertDiffToMap(region)),
        origin: 'custom',
      };
      addMaps([mapDef]);
      selectMap(mapDef.id);
      syncMapTab(mapDef, 'map-table');
      setLayoutPreset('standard');
    },
    [addMaps, selectMap, syncMapTab]
  );

  const handleExtractAllDiffTables = useCallback(
    async (regions: DiffRegion[]) => {
      const newMaps: MapDef[] = [];
      for (const r of regions) {
        newMaps.push({
          ...(await bridgeConvertDiffToMap(r)),
          origin: 'custom',
        });
      }
      addMaps(newMaps);
      if (newMaps.length > 0) {
        selectMap(newMaps[0].id);
        syncMapTab(newMaps[0], 'map-table');
        setLayoutPreset('standard');
      }
    },
    [addMaps, selectMap, syncMapTab]
  );

  const handleRunScanner = useCallback(async () => {
    if (!hasRom) return;
    const seq = ++scannerOpSeqRef.current;
    const expectedDoc = activeDocId;
    const expectedRev = romRevision;
    setIsScanning(true);
    setScanProgress({ stage: 'starting', percent: 5, message: 'Scanning ROM heuristics' });
    closeOverlayDrawersIfCompact();
    setRightPanel('scanner');
    setFocusedRailItem('scanner');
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
      setScanProgress({
        stage: 'complete',
        percent: 100,
        message: `Found ${results.length} candidate(s)`,
      });
    } catch (err) {
      if (seq !== scannerOpSeqRef.current) return;
      console.error('Scan heuristics failed:', err);
      setScanProgress(null);
    } finally {
      if (seq === scannerOpSeqRef.current) setIsScanning(false);
    }
  }, [hasRom, activeDocId, romRevision, romData, scannerSensitivity, closeOverlayDrawersIfCompact, setRightPanel]);

  const handleVbfLoadRom = useCallback(
    async (bytes: Uint8Array, baseAddress: number) => {
      await loadRomBuffer(bytes, undefined, { label: 'VBF Segment' });
      useMapStore.getState().setRomBaseAddress(baseAddress);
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
  }, [hasRom, activeDocId, romRevision, romData]);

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
      addMaps([mapDef]);
      selectMap(mapDef.id);
      syncMapTab(mapDef, 'map-table');
      setLayoutPreset('standard');
    },
    [addMaps, selectMap, syncMapTab]
  );

  const handleQuickDiff = useCallback(async () => {
    handleOpenDiff();
  }, [handleOpenDiff]);

  const handleLayoutChange = useCallback(
    (layout: string) => {
      const l = layout.toLowerCase().replace('-', '_');
      if (l === 'waveform' || l === 'full_waveform') {
        setLayoutPreset('full_waveform');
        handleOpenWaveformTab();
        return;
      }
      if (l === 'memory_map') {
        setLayoutPreset('memory_map');
        handleOpenMemoryMapTab();
        return;
      }
      // When currently viewing tool:hex, tool:waveform, or tool:memory-map, switch back to a map tab or close the tool tab
      if (
        activeTab?.kind === 'hex' ||
        activeTab?.kind === 'waveform' ||
        activeTab?.kind === 'memory-map'
      ) {
        const mapTab = tabs.find((t) => t.kind.startsWith('map-'));
        if (mapTab) {
          activateTab(mapTab.id);
        } else {
          closeTab(activeTab.id);
        }
      }
      if (l === 'table' || l === 'standard') {
        setFocusedRailItem((cur) => (cur === 'hex' || cur === 'waveform' ? null : cur));
        setLayoutPreset('standard');
        if (activeTab?.kind.startsWith('map-')) setTabKind(activeTab.id, 'map-table');
        if (selectedMap) syncMapTab(selectedMap, 'map-table', true);
      } else if (l === 'split' || l === 'split_3d') {
        setFocusedRailItem((cur) => (cur === 'hex' || cur === 'waveform' ? null : cur));
        setLayoutPreset('split_3d');
        if (activeTab?.kind.startsWith('map-')) setTabKind(activeTab.id, 'map-split');
        if (selectedMap) syncMapTab(selectedMap, 'map-split', true);
      } else if (l === 'split_waveform') {
        setFocusedRailItem((cur) => (cur === 'hex' || cur === 'waveform' ? null : cur));
        setLayoutPreset('split_waveform');
        if (activeTab?.kind.startsWith('map-')) setTabKind(activeTab.id, 'map-table');
        if (selectedMap) syncMapTab(selectedMap, 'map-table', true);
      } else if (l === 'surface3d' || l === 'full_3d') {
        setFocusedRailItem((cur) => (cur === 'hex' || cur === 'waveform' ? null : cur));
        setLayoutPreset('full_3d');
        if (activeTab?.kind.startsWith('map-')) setTabKind(activeTab.id, 'map-3d');
        if (selectedMap) syncMapTab(selectedMap, 'map-3d', true);
      }
    },
    [activeTab, tabs, activateTab, closeTab, selectedMap, setTabKind, syncMapTab, handleOpenWaveformTab]
  );

  const handleDisplayModeChange = useCallback((mode: string) => {
    const m = mode.toLowerCase();
    if (m === 'eng' || m === 'engineering') setDisplayMode('engineering');
    else if (m === 'hex' || m === 'raw_hex') setDisplayMode('raw_hex');
    else if (m === 'dec' || m === 'raw_dec') setDisplayMode('raw_dec');
    else if (m === 'delta') setDisplayMode('delta');
    else if (m === 'pct-delta' || m === 'pct_delta' || m === 'percent_delta')
      setDisplayMode('percent_delta');
  }, []);

  const handlePaletteChange = useCallback((pal: string) => {
    const p = pal.toLowerCase();
    if (p === 'thermal') setPalette('thermal');
    else if (p === 'spectrum') setPalette('spectrum');
    else if (p === 'mono' || p === 'monochrome') setPalette('monochrome');
    else setPalette('classic');
  }, []);

  const handleRevertToOriginal = useCallback(
    async (selection?: SelectionRange | null) => {
      if (!selectedMap) {
        notify('Select a map table first.');
        return;
      }
      const reverted = await revertMapToOriginal(selectedMap, selection ?? null);
      notify(
        reverted
          ? selection
            ? 'Reverted selected cells to stock baseline'
            : `Reverted ${selectedMap.name} to stock baseline`
          : 'Cells already match stock baseline'
      );
    },
    [selectedMap, revertMapToOriginal, notify]
  );

  const handleOpenRecentRom = useCallback(
    async (entryId: string) => {
      const rec = recentRoms.find((r) => r.id === entryId);
      if (!rec) return;
      const openDoc = romDocuments.find(
        (d) =>
          (rec.filePath && d.file_path === rec.filePath) ||
          (rec.sha256 && d.sha256 === rec.sha256)
      );
      if (openDoc) {
        await switchRomDocument(openDoc.id);
        notify(`Switched to ${openDoc.label}`);
        return;
      }
      if (isDesktopApp() && rec.filePath) {
        await openRomDocumentFile(rec.filePath, { label: rec.label });
        notify(`Re-opened ${rec.label}`);
        return;
      }
      notify(`Select "${rec.label}" again via Open ROM (Ctrl+O) in Web mode.`);
      binFileInputRef.current?.click();
    },
    [recentRoms, romDocuments, switchRomDocument, openRomDocumentFile, notify]
  );

  const runTableAction = useCallback(
    (fn: (handle: HeatmapTableHandle) => void) => {
      const handle = heatmapActionRef.current;
      if (!handle) {
        notify('Focus an open 2D map table to run table edit commands.');
        return;
      }
      fn(handle);
    },
    [notify]
  );

  return {
    handleApplySmartImportOutcome,
    handleSmartDropFiles,
    handleSmartImportInputSelected,
    handleToggleSplitView,
    handleChangeMatrix,
    handlePatchCells,
    handlePatchRawCells,
    handlePatchAxis,
    handleBinFileSelected,
    handleOpenMultiRomSelected,
    handleXdfFileSelected,
    handleExportKiviProject,
    handleKiviProjFileSelected,
    handleImportDefFileSelected,
    executeSaveRomBytes,
    exportChecksumAssessment,
    handleSaveRom,
    handleExportCsv,
    handleExportReport,
    handleExportDef,
    handleExportLogCsv,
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
    handleLayoutChange,
    handleDisplayModeChange,
    handlePaletteChange,
    handleRevertToOriginal,
    handleOpenRecentRom,
    runTableAction,
  };
}
