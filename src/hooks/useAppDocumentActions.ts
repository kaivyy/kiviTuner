import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type {
  CellDisplayMode,
  HeatmapTableHandle,
  SelectionRange,
  TablePalette,
} from '../components/editor';
import type { ActivityRailItemId } from '../components/workspace/activityRailModel';
import type { RightDockPanel } from '../components/workspace/rightDockModel';
import { formatShortcutCombo } from '../lib/keyboardPlatform';
import type { NativeFilesSelectedPayload } from '../lib/nativeMenuBridge';
import {
  bridgeSaveBinFile,
  type RomDocumentSummary,
  type UndoStatus,
} from '../lib/bridge/windowBridge';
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
  extractKiviJsonMaps,
  saveRomBytesToDisk,
  serializeMapToCsv,
} from '../lib/exportHelpers';
import type { DetailedContentVerdict } from '../lib/pairVerifyLocal';
import type { IdentityVerification } from '../lib/romIdentityLocal';
import {
  extractOutcomeCompatibilityReport,
  type SmartBatchImportOutcome,
  type SmartImportFileInput,
} from '../lib/smartImport';
import {
  bridgeExportEcuIni,
  bridgeExportKpAr,
  bridgeExportTuningReport,
  bridgeExportXdfXml,
  isDesktopApp,
  type DetectedMapCandidate,
  type DiscoveredWindowMap,
  type ScanProgressEvent,
} from '../lib/tauriBridge';
import { useAppScannerActions } from './useAppScannerActions';
import type { XdfChecksumDef } from '../lib/xdfParser';
import { hydrateMapsAxesFromRom } from '../lib/xdfParser';
import { flushWriteQueue } from '../stores/mapStoreState';
import { useMapStore, type MapStoreState, type RecentRomEntry } from '../stores/useMapStore';
import { useTelemetryStore, type TelemetryState } from '../stores/useTelemetryStore';
import {
  useWorkspaceTabsStore,
  type WorkspaceTab,
  type WorkspaceTabsState,
} from '../stores/useWorkspaceTabsStore';
import type {
  AnalysisExecutionMode,
  DefinitionCompatibilityReport,
} from '../lib/confidenceProvenanceContract';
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
      identityVerification?: IdentityVerification | null;
      compatibilityReport?: DefinitionCompatibilityReport | null;
      analysisMode?: AnalysisExecutionMode;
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
  setScanError?: React.Dispatch<React.SetStateAction<string | null>>;
  setHasScannedRom?: React.Dispatch<React.SetStateAction<boolean>>;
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
  handleOpenMultiRomCompare?: () => void;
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
  activeTab: _activeTab,
  tabs: _tabs,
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
  setScanError,
  setHasScannedRom,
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
  handleOpenMultiRomCompare,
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
  loadXdfString: _loadXdfString,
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
  const [isLoadingDefinitions, setIsLoadingDefinitions] = useState(false);
  const defLoadSeqRef = useRef(0);

  const handleApplySmartImportOutcome = useCallback(
    async (outcome: SmartBatchImportOutcome, inputs: SmartImportFileInput[]) => {
      if (outcome.loaded_datalog && outcome.localDatalogCsv) {
        await useTelemetryStore.getState().importDatalogCsv(outcome.localDatalogCsv);
      }

      if (outcome.awaiting_confirmation) {
        const compatReport = extractOutcomeCompatibilityReport(outcome);
        setPendingSmartConfirm({
          inputs,
          fileName: outcome.password_required_file_name ?? outcome.mismatch_file_name,
          verdict: outcome.verification ?? null,
          signatureMatch: outcome.signature_match ?? null,
          passwordRequiredFileName: outcome.password_required_file_name ?? null,
          identityVerification: outcome.identity_verification ?? null,
          compatibilityReport: compatReport,
          analysisMode: outcome.analysis_mode ?? 'desktop_ipc',
        });
        notify(
          outcome.password_required_file_name
            ? `Password required to unlock ${outcome.password_required_file_name}.`
            : outcome.identity_verification?.status === 'conflict'
              ? `ECU identity conflict on ${outcome.mismatch_file_name ?? 'file'}: confirmation required.`
              : `Definition safety check flagged ${outcome.mismatch_file_name ?? 'file'}: confirmation required.`,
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

      const uniqueWarnings = Array.from(
        new Set(outcome.warnings.map((w) => w.trim()).filter((w) => w.length > 0))
      );
      if (outcome.errors.length > 0) {
        notify([...outcome.errors, ...uniqueWarnings].join(' | '), 'warning');
      } else if (uniqueWarnings.length > 0) {
        notify(uniqueWarnings.join(' | '), 'warning');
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
      const loadSeq = ++defLoadSeqRef.current;
      setIsLoadingDefinitions(true);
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
      } finally {
        if (loadSeq === defLoadSeqRef.current) setIsLoadingDefinitions(false);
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
    async (newMatrix: number[][]): Promise<boolean> => {
      if (selectedMap) {
        await updateMatrix(selectedMap, newMatrix);
        return true;
      }
      setActiveMatrix(newMatrix);
      return true;
    },
    [selectedMap, updateMatrix, setActiveMatrix]
  );

  const handlePatchCells = useCallback(
    async (edits: Array<{ row: number; col: number; value: number }>, label?: string): Promise<boolean> => {
      if (!selectedMap) return false;
      await patchActiveMapCells(selectedMap, edits, label);
      return true;
    },
    [selectedMap, patchActiveMapCells]
  );

  const handlePatchRawCells = useCallback(
    async (edits: Array<{ row: number; col: number; value: number }>, label?: string): Promise<boolean> => {
      if (!selectedMap) return false;
      await patchActiveMapRawCells(selectedMap, edits, label);
      return true;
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
    const revBefore = useMapStore.getState().romRevision;
    try {
      await loadRomBuffer(new Uint8Array(await file.arrayBuffer()), undefined, { label: file.name });
      if (useMapStore.getState().romRevision !== revBefore) {
        setRomFileName(file.name);
      }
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
    const docBefore = useMapStore.getState().activeDocId;
    const revBefore = useMapStore.getState().romRevision;
    try {
      await openRomDocument(new Uint8Array(await file.arrayBuffer()), { label: file.name });
      const st = useMapStore.getState();
      if (st.activeDocId !== docBefore || st.romRevision !== revBefore) {
        setRomFileName(file.name);
      }
      if (useWorkspaceTabsStore.getState().tabs.length === 0) {
        handleOpenWaveformTab();
      }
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
      await handleRunSmartImportBatch([{ file_name: file.name, bytes }]);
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
      const baseName = activeDocLabel || romFileName || 'project';
      const filename = `${baseName.replace(/\.[^.]+$/, '')}.kiviproj`;
      downloadTextFile(jsonStr, filename, 'application/json;charset=utf-8');
      notify(`Saved project bundle ${filename}`);
    } catch (err) {
      notify(`Export .kiviproj failed: ${err instanceof Error ? err.message : String(err)}`);
    }
  }, [exportKiviProject, activeDocLabel, romFileName, notify]);

  const handleKiviProjFileSelected = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const revBefore = useMapStore.getState().romRevision;
    const loadSeq = ++defLoadSeqRef.current;
    setIsLoadingDefinitions(true);
    try {
      const text = await file.text();
      const ok = await importKiviProject(text);
      if (loadSeq !== defLoadSeqRef.current) return;
      if (ok) {
        const st = useMapStore.getState();
        if (st.romRevision !== revBefore) {
          setRomFileName(file.name);
        }
        if (st.maps.length > 0) syncMapTab(st.maps[0], 'map-table');
        notify(`Imported project bundle ${file.name}`);
      }
    } catch (err) {
      if (loadSeq === defLoadSeqRef.current) {
        notify(`Failed to load .kiviproj: ${err instanceof Error ? err.message : String(err)}`);
      }
    } finally {
      if (loadSeq === defLoadSeqRef.current) setIsLoadingDefinitions(false);
      e.target.value = '';
    }
  };

  const applyImportedJsonMapsText = useCallback(
    (fileName: string, text: string) => {
      const parsed = JSON.parse(text) as unknown;
      const incoming = extractKiviJsonMaps(parsed);
      if (incoming.length === 0) {
        notify('No map definitions found in JSON file.');
        return;
      }
      const resolved = addMaps(incoming);
      const target = resolved[0] ?? incoming[0];
      if (target) {
        selectMap(target.id);
        syncMapTab(target, 'map-table');
      }
      notify(`Imported ${incoming.length} definition(s) from ${fileName}`);
    },
    [addMaps, notify, selectMap, syncMapTab]
  );

  const handleImportDefFileSelected = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const loadSeq = ++defLoadSeqRef.current;
    setIsLoadingDefinitions(true);
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      if (loadSeq !== defLoadSeqRef.current) return;
      if (file.name.toLowerCase().endsWith('.xdf')) {
        await handleRunSmartImportBatch([{ file_name: file.name, bytes }]);
        return;
      }
      const text = new TextDecoder('utf-8').decode(bytes);
      if (file.name.toLowerCase().endsWith('.xml')) {
        await handleRunSmartImportBatch([{ file_name: file.name, bytes }]);
      } else {
        applyImportedJsonMapsText(file.name, text);
      }
    } catch (err) {
      if (loadSeq === defLoadSeqRef.current) {
        notify(`Definition import failed: ${err instanceof Error ? err.message : String(err)}`);
      }
    } finally {
      if (loadSeq === defLoadSeqRef.current) setIsLoadingDefinitions(false);
      e.target.value = '';
    }
  };

  const handleNativeFilesSelected = useCallback(
    async (payload: NativeFilesSelectedPayload) => {
      const paths = payload.paths.filter((p) => typeof p === 'string' && p.length > 0);
      if (paths.length === 0) return;

      const basename = (p: string) => p.split(/[/\\]/).pop() || p;
      const inputs: SmartImportFileInput[] = paths.map((p) => ({
        file_name: basename(p),
        path: p,
      }));

      try {
        if (payload.action === 'def.import-json') {
          const firstName = inputs[0].file_name;
          if (/\.(?:xdf|xml)$/i.test(firstName)) {
            await handleRunSmartImportBatch(inputs);
          } else if (typeof payload.text_content === 'string') {
            applyImportedJsonMapsText(firstName, payload.text_content);
          } else {
            notify(`Failed to read JSON definition from ${firstName}`, 'warning');
          }
          return;
        }

        if (payload.action === 'file.open-rom-tab' && /\.(?:bin|ori|rom)$/i.test(inputs[0].file_name)) {
          const docBefore = useMapStore.getState().activeDocId;
          const revBefore = useMapStore.getState().romRevision;
          const opened = await openRomDocumentFile(paths[0], { label: inputs[0].file_name });
          if (!opened) return;
          const st = useMapStore.getState();
          if (st.activeDocId !== docBefore || st.romRevision !== revBefore) {
            setRomFileName(inputs[0].file_name);
          }
          if (useWorkspaceTabsStore.getState().tabs.length === 0) {
            handleOpenWaveformTab();
          }
          notify(`Opened project tab ${inputs[0].file_name}`);
          return;
        }

        await handleRunSmartImportBatch(inputs);
      } catch (err) {
        notify(`Failed to open file: ${err instanceof Error ? err.message : String(err)}`, 'warning');
      }
    },
    [
      applyImportedJsonMapsText,
      handleOpenWaveformTab,
      handleRunSmartImportBatch,
      notify,
      openRomDocumentFile,
      setRomFileName,
    ]
  );

  const assessFromStoreState = useCallback(
    (st: Pick<
      MapStoreState,
      | 'checksumStatus'
      | 'checksumAlgorithmName'
      | 'checksumNotice'
      | 'checksumCoverage'
      | 'flasherMayBeRequired'
      | 'xdfChecksums'
      | 'undoStatus'
    >): ExportChecksumAssessment =>
      assessExportChecksum({
        checksumStatus: st.checksumStatus,
        checksumAlgorithmName: st.checksumAlgorithmName,
        checksumNotice: st.checksumNotice,
        checksumCoverage: st.checksumCoverage,
        flasherMayBeRequired: st.flasherMayBeRequired,
        xdfChecksumCount: st.xdfChecksums.length,
        undoCount: st.undoStatus.undo_count,
      }),
    []
  );

  const executeSaveRomBytes = useCallback(
    async (
      forcePicker: boolean,
      assessmentOverride?: ExportChecksumAssessment,
      opts?: { createBackup?: boolean }
    ) => {
      await flushWriteQueue();
      const st = useMapStore.getState();
      const activeDoc = st.romDocuments.find((d) => d.id === st.activeDocId);
      if (isDesktopApp() && !forcePicker && activeDoc?.file_path) {
        const createBackup = opts?.createBackup ?? true;
        const savedHashes = await bridgeSaveBinFile(activeDoc.file_path, {
          createBackup,
        });
        if (savedHashes) {
          const assessment = assessmentOverride ?? assessFromStoreState(st);
          const baseNotice = assessment.exportNoticeMessage(activeDoc.file_path);
          notify(
            createBackup ? `${baseNotice} (.bak safety copy verified)` : baseNotice,
            assessment.exportNoticeTone
          );
          return true;
        }
      }
      const bytes = await exportRom();
      if (!bytes) {
        notify('Load a ROM first before saving.');
        return false;
      }
      const suggested = activeDocLabel ? `edited_${activeDocLabel}` : 'kivituner_modified.bin';
      const outcome = await saveRomBytesToDisk(bytes, suggested, forcePicker);
      if (outcome.saved) {
        const assessment = assessmentOverride ?? assessFromStoreState(useMapStore.getState());
        notify(assessment.exportNoticeMessage(outcome.filename), assessment.exportNoticeTone);
      }
      return outcome.saved;
    },
    [exportRom, activeDocLabel, notify, assessFromStoreState]
  );

  const exportChecksumAssessment = useMemo(
    () =>
      assessFromStoreState({
        checksumStatus,
        checksumAlgorithmName,
        checksumNotice,
        checksumCoverage,
        flasherMayBeRequired,
        xdfChecksums,
        undoStatus,
      }),
    [
      assessFromStoreState,
      checksumStatus,
      checksumAlgorithmName,
      checksumNotice,
      checksumCoverage,
      flasherMayBeRequired,
      xdfChecksums,
      undoStatus,
    ]
  );

  const handleSaveRom = useCallback(
    async (forcePicker = false) => {
      const latest = useMapStore.getState();
      const latestHasRom = latest.romLoaded || Boolean(latest.romData);
      const latestAssessment = assessFromStoreState(latest);
      const decision = resolveExportSaveDecision(latestHasRom, latestAssessment);
      if (!latestHasRom) {
        notify('Load a ROM first before saving.');
        return;
      }
      if (decision.canSaveDirect) {
        await executeSaveRomBytes(forcePicker, latestAssessment);
        return;
      }
      setExportGuardError(null);
      setPendingExportSave({ forcePicker });
    },
    [assessFromStoreState, executeSaveRomBytes, notify, setExportGuardError, setPendingExportSave]
  );

  const handleExportCsv = useCallback(() => {
    if (!selectedMap || !activeMatrix) {
      notify('Select a loaded calibration table to export CSV.');
      return;
    }
    const csv = serializeMapToCsv(selectedMap, activeMatrix, baseMatrix, romSize || undefined);
    const cleanName = selectedMap.name.replace(/[^A-Za-z0-9_-]/g, '_');
    downloadTextFile(csv, `${cleanName}.csv`, 'text/csv;charset=utf-8');
    notify(`Exported ${cleanName}.csv`);
  }, [selectedMap, activeMatrix, baseMatrix, romSize, notify]);

  const handleExportReport = useCallback(
    async (format: 'markdown' | 'html' = 'markdown') => {
      if (!hasRom) {
        notify('Load a ROM first to export a calibration report.');
        return;
      }
      if (isDesktopApp()) {
        try {
          const content = await bridgeExportTuningReport(format, {
            baseLabel: 'Stock Baseline',
            tunedLabel: activeDocLabel ?? 'Tuned ROM',
            title: 'kiviTuner Calibration Report',
          });
          if (!content) {
            notify('Desktop backend unavailable for tuning report export.');
            return;
          }
          const isHtml = format === 'html';
          const filename = isHtml
            ? 'kivituner_calibration_report.html'
            : 'kivituner_calibration_report.md';
          downloadTextFile(
            content,
            filename,
            isHtml ? 'text/html;charset=utf-8' : 'text/markdown;charset=utf-8'
          );
          notify(`Exported ${filename}`);
        } catch (err) {
          notify(`Export report failed: ${err instanceof Error ? err.message : String(err)}`);
        }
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
    },
    [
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
    ]
  );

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
        const effectiveRomSize = romSize || stateNow.romSize || stateNow.romData?.length || 0;
        const exportMaps =
          format === 'xdf' && stateNow.romData
            ? hydrateMapsAxesFromRom(maps, stateNow.romData)
            : maps;
        const fallback = exportDefinitions(
          exportMaps,
          format,
          effectiveRomSize,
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

  const {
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
  } = useAppScannerActions({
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
  });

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
      let targetPreset: LayoutPreset | null = null;
      let targetMapKind: 'map-table' | 'map-split' | 'map-3d' = 'map-table';
      if (l === 'table' || l === 'standard') {
        targetPreset = 'standard';
        targetMapKind = 'map-table';
      } else if (l === 'split' || l === 'split_3d') {
        targetPreset = 'split_3d';
        targetMapKind = 'map-split';
      } else if (l === 'split_waveform') {
        targetPreset = 'split_waveform';
        targetMapKind = 'map-table';
      } else if (l === 'surface3d' || l === 'full_3d') {
        targetPreset = 'full_3d';
        targetMapKind = 'map-3d';
      }
      if (!targetPreset) return;

      const store = useWorkspaceTabsStore.getState();
      const liveActive = store.tabs.find((t) => t.id === store.activeTabId);

      setFocusedRailItem((cur) =>
        cur === 'hex' || cur === 'waveform' || cur === 'memory-map' ? null : cur
      );
      setLayoutPreset(targetPreset);

      if (selectedMap) {
        syncMapTab(selectedMap, targetMapKind, true);
        return;
      }

      if (
        liveActive?.kind === 'hex' ||
        liveActive?.kind === 'waveform' ||
        liveActive?.kind === 'memory-map'
      ) {
        const mapTab = store.tabs.find((t) => t.kind.startsWith('map-'));
        if (mapTab) {
          setTabKind(mapTab.id, targetMapKind);
          activateTab(mapTab.id);
        } else if (liveActive.pinned) {
          useWorkspaceTabsStore.getState().setActiveTab(null);
        } else {
          closeTab(liveActive.id);
        }
      } else if (liveActive?.kind.startsWith('map-') && liveActive.kind !== targetMapKind) {
        setTabKind(liveActive.id, targetMapKind);
      }
    },
    [
      activateTab,
      closeTab,
      selectedMap,
      setTabKind,
      syncMapTab,
      handleOpenWaveformTab,
      handleOpenMemoryMapTab,
      setFocusedRailItem,
      setLayoutPreset,
    ]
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
        const opened = await openRomDocumentFile(rec.filePath, { label: rec.label });
        if (!opened) return;
        if (useWorkspaceTabsStore.getState().tabs.length === 0) {
          handleOpenWaveformTab();
        }
        notify(`Re-opened ${rec.label}`);
        return;
      }
      notify(`Select "${rec.label}" again via Open ROM (${formatShortcutCombo('Ctrl+O')}) in Web mode.`);
      binFileInputRef.current?.click();
    },
    [recentRoms, romDocuments, switchRomDocument, openRomDocumentFile, handleOpenWaveformTab, notify]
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
    handleNativeFilesSelected,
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
    isLoadingDefinitions,
  };
}
