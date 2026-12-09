import React, { lazy } from 'react';
import type { SelectionRange } from '../editor';
import type {
  AnalysisExecutionMode,
  DefinitionCompatibilityReport,
} from '../../lib/confidenceProvenanceContract';
import type { ExportChecksumAssessment } from '../../lib/exportChecksumGuard';
import type { DetailedContentVerdict } from '../../lib/pairVerifyLocal';
import type { IdentityVerification } from '../../lib/romIdentityLocal';
import type { SmartBatchImportOutcome, SmartImportFileInput } from '../../lib/smartImport';
import type { DiffRegion } from '../../lib/tauriBridge';
import { isDesktopApp } from '../../lib/tauriRuntime';
import { useMapStore, type MapStoreState } from '../../stores/useMapStore';
import type { TelemetryState } from '../../stores/useTelemetryStore';
import type { WorkspaceTabsState } from '../../stores/useWorkspaceTabsStore';
import type { BinaryHashes, MapDef, SignatureMatchResult } from '../../types/kivi';
import type { LayoutPreset } from '../../App';
import type { ActivityRailItemId } from './activityRailModel';
import type { RightDockPanel } from './rightDockModel';
const SmartImportConfirmationModal = lazy(() =>
  import('../modals/SmartImportConfirmationModal').then((m) => ({
    default: m.SmartImportConfirmationModal,
  }))
);

const FlashPanel = lazy(() =>
  import('../toolkit/FlashPanel').then((m) => ({ default: m.FlashPanel }))
);
const CataloguePanel = lazy(() =>
  import('../toolkit/CataloguePanel').then((m) => ({ default: m.CataloguePanel }))
);
const ShortcutsModal = lazy(() =>
  import('../modals/ShortcutsModal').then((m) => ({ default: m.ShortcutsModal }))
);
const HowToUseModal = lazy(() =>
  import('../modals/HowToUseModal').then((m) => ({ default: m.HowToUseModal }))
);
const BinDiffModal = lazy(() =>
  import('../modals/BinDiffModal').then((m) => ({ default: m.BinDiffModal }))
);
const MultiRomCompareModal = lazy(() =>
  import('../modals/MultiRomCompareModal').then((m) => ({
    default: m.MultiRomCompareModal,
  }))
);
const CalibrationWorkbenchModal = lazy(() =>
  import('../modals/CalibrationWorkbenchModal').then((m) => ({
    default: m.CalibrationWorkbenchModal,
  }))
);
const AboutModal = lazy(() =>
  import('../modals/AboutModal').then((m) => ({ default: m.AboutModal }))
);
const MapPropertiesModal = lazy(() =>
  import('../modals/MapPropertiesModal').then((m) => ({
    default: m.MapPropertiesModal,
  }))
);
const UpdateModal = lazy(() =>
  import('../modals/UpdateModal').then((m) => ({ default: m.UpdateModal }))
);
const AutoTuneReviewModal = lazy(() =>
  import('../autotune/AutoTuneReviewModal').then((m) => ({
    default: m.AutoTuneReviewModal,
  }))
);
const TelemetryDevPanel = lazy(() =>
  import('../telemetry/TelemetryDevPanel').then((m) => ({
    default: m.TelemetryDevPanel,
  }))
);
const ExportChecksumModal = lazy(() =>
  import('../modals/ExportChecksumModal').then((m) => ({
    default: m.ExportChecksumModal,
  }))
);

export interface AppSecondaryModalsProps {
  isCatalogueOpen: boolean;
  setIsCatalogueOpen: React.Dispatch<React.SetStateAction<boolean>>;
  isFlashPanelOpen: boolean;
  setIsFlashPanelOpen: React.Dispatch<React.SetStateAction<boolean>>;
  flashPanelTab?: 'flash' | 'diagnostics';
  romData: Uint8Array | null;
  loadRomBuffer: MapStoreState['loadRomBuffer'];
  isDiffModalOpen: boolean;
  setIsDiffModalOpen: React.Dispatch<React.SetStateAction<boolean>>;
  diffRegions: DiffRegion[];
  setDiffRegions: React.Dispatch<React.SetStateAction<DiffRegion[]>>;
  handleJumpToWaveform: (startAddr: number, endAddr: number) => void;
  handleExtractDiffRegion: (region: DiffRegion) => Promise<void>;
  handleExtractAllDiffTables: (regions: DiffRegion[]) => Promise<void>;
  handleVbfLoadRom: (bytes: Uint8Array, baseAddress: number) => Promise<void>;
  isMultiRomCompareOpen: boolean;
  setIsMultiRomCompareOpen: React.Dispatch<React.SetStateAction<boolean>>;
  selectedMap: MapDef | undefined;
  openDocFileInputRef: React.RefObject<HTMLInputElement | null>;
  notify: (message: string, tone?: 'info' | 'success' | 'warning') => void;
  pendingExportSave: { forcePicker: boolean } | null;
  setPendingExportSave: React.Dispatch<React.SetStateAction<{ forcePicker: boolean } | null>>;
  activeDocLabel: string | undefined;
  exportChecksumAssessment: ExportChecksumAssessment;
  exportBusyAction: 'verify' | 'fix' | null;
  setExportBusyAction: React.Dispatch<React.SetStateAction<'verify' | 'fix' | null>>;
  exportGuardError: string | null;
  setExportGuardError: React.Dispatch<React.SetStateAction<string | null>>;
  verifyChecksum: MapStoreState['verifyChecksum'];
  fixChecksum: MapStoreState['fixChecksum'];
  checksumStatus: MapStoreState['checksumStatus'];
  executeSaveRomBytes: (
    forcePicker: boolean,
    assessmentOverride?: ExportChecksumAssessment,
    opts?: { createBackup?: boolean }
  ) => Promise<boolean>;
  handleOpenWorkbench: () => void;
  isWorkbenchOpen: boolean;
  setIsWorkbenchOpen: React.Dispatch<React.SetStateAction<boolean>>;
  hasRom: boolean;
  romSize: number;
  maps: MapDef[];
  activeMatrix: number[][] | null;
  tableSelection: SelectionRange | null;
  addMaps: MapStoreState['addMaps'];
  handleSelectMap: (id: string) => void;
  refreshRomSession: MapStoreState['refreshRomSession'];
  patchRomBytes: MapStoreState['patchRomBytes'];
  updateMatrix: MapStoreState['updateMatrix'];
  updateMapDef: MapStoreState['updateMapDef'];
  mapPropsModal: {
    open: boolean;
    mode: 'create' | 'edit';
    map: MapDef | null;
    preset?: 'table' | 'axis' | 'scalar' | 'flag';
  };
  setMapPropsModal: React.Dispatch<
    React.SetStateAction<{
      open: boolean;
      mode: 'create' | 'edit';
      map: MapDef | null;
      preset?: 'table' | 'axis' | 'scalar' | 'flag';
    }>
  >;
  selectMap: MapStoreState['selectMap'];
  syncMapTab: WorkspaceTabsState['syncMapTab'];
  setLayoutPreset: React.Dispatch<React.SetStateAction<LayoutPreset>>;
  isAboutOpen: boolean;
  setIsAboutOpen: React.Dispatch<React.SetStateAction<boolean>>;
  isDesktop: boolean;
  hashes: BinaryHashes | null;
  checksumAlgorithmName: string | null;
  isShortcutsOpen: boolean;
  setIsShortcutsOpen: React.Dispatch<React.SetStateAction<boolean>>;
  isHowToUseOpen: boolean;
  setIsHowToUseOpen: React.Dispatch<React.SetStateAction<boolean>>;
  isAutoTuneReviewOpen: boolean;
  setIsAutoTuneReviewOpen: React.Dispatch<React.SetStateAction<boolean>>;
  isUpdateModalOpen: boolean;
  isTelemetryPanelOpen: boolean;
  toggleTelemetryPanel: TelemetryState['togglePanel'];
  pendingSmartConfirm: {
    inputs: SmartImportFileInput[];
    fileName: string | null;
    verdict: DetailedContentVerdict | null;
    signatureMatch?: SignatureMatchResult | null;
    passwordRequiredFileName?: string | null;
    identityVerification?: IdentityVerification | null;
    compatibilityReport?: DefinitionCompatibilityReport | null;
    analysisMode?: AnalysisExecutionMode;
  } | null;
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
  smartConfirmBusy: boolean;
  setSmartConfirmBusy: React.Dispatch<React.SetStateAction<boolean>>;
  setRightPanel: (next: RightDockPanel | null) => void;
  setFocusedRailItem: React.Dispatch<React.SetStateAction<ActivityRailItemId | null>>;
  handleRunScanner: () => Promise<void>;
  importSmartFiles: MapStoreState['importSmartFiles'];
  handleApplySmartImportOutcome: (outcome: SmartBatchImportOutcome, inputs: SmartImportFileInput[]) => Promise<void>;
}

export const AppSecondaryModals: React.FC<AppSecondaryModalsProps> = ({
  isCatalogueOpen,
  setIsCatalogueOpen,
  isFlashPanelOpen,
  setIsFlashPanelOpen,
  flashPanelTab = 'flash',
  romData,
  loadRomBuffer,
  isDiffModalOpen,
  setIsDiffModalOpen,
  diffRegions,
  setDiffRegions,
  handleJumpToWaveform,
  handleExtractDiffRegion,
  handleExtractAllDiffTables,
  handleVbfLoadRom,
  isMultiRomCompareOpen,
  setIsMultiRomCompareOpen,
  selectedMap,
  openDocFileInputRef,
  notify,
  pendingExportSave,
  setPendingExportSave,
  activeDocLabel,
  exportChecksumAssessment,
  exportBusyAction,
  setExportBusyAction,
  exportGuardError,
  setExportGuardError,
  verifyChecksum,
  fixChecksum,
  checksumStatus,
  executeSaveRomBytes,
  handleOpenWorkbench,
  isWorkbenchOpen,
  setIsWorkbenchOpen,
  hasRom,
  romSize,
  maps,
  activeMatrix,
  tableSelection,
  addMaps,
  handleSelectMap,
  refreshRomSession,
  patchRomBytes,
  updateMatrix,
  updateMapDef,
  mapPropsModal,
  setMapPropsModal,
  selectMap,
  syncMapTab,
  setLayoutPreset,
  isAboutOpen,
  setIsAboutOpen,
  isDesktop,
  hashes,
  checksumAlgorithmName,
  isShortcutsOpen,
  setIsShortcutsOpen,
  isHowToUseOpen,
  setIsHowToUseOpen,
  isAutoTuneReviewOpen,
  setIsAutoTuneReviewOpen,
  isUpdateModalOpen,
  isTelemetryPanelOpen,
  toggleTelemetryPanel,
  pendingSmartConfirm,
  setPendingSmartConfirm,
  smartConfirmBusy,
  setSmartConfirmBusy,
  setRightPanel,
  setFocusedRailItem,
  handleRunScanner,
  importSmartFiles,
  handleApplySmartImportOutcome,
}) => (
  <>
        {isCatalogueOpen && (
          <CataloguePanel isOpen={isCatalogueOpen} onClose={() => setIsCatalogueOpen(false)} />
        )}
        {isFlashPanelOpen && (
          <FlashPanel
            isOpen={isFlashPanelOpen}
            onClose={() => setIsFlashPanelOpen(false)}
            rom={romData}
            initialTab={flashPanelTab}
            onDumped={async (bytes, baseAddress) => {
              await loadRomBuffer(bytes, undefined, {
                label: `ECU Dump @ 0x${baseAddress.toString(16).toUpperCase()}`,
              });
              useMapStore.getState().setRomBaseAddress(baseAddress);
            }}
          />
        )}
        {isDiffModalOpen && (
          <BinDiffModal
            isOpen={isDiffModalOpen}
            onClose={() => setIsDiffModalOpen(false)}
            baseRom={romData}
            currentDiffs={diffRegions}
            onDiffsChange={setDiffRegions}
            onJumpToWaveform={handleJumpToWaveform}
            onExtractMap={handleExtractDiffRegion}
            onExtractAllTables={handleExtractAllDiffTables}
            onVbfLoadRom={handleVbfLoadRom}
          />
        )}
        {isMultiRomCompareOpen && (
          <MultiRomCompareModal
            isOpen={isMultiRomCompareOpen}
            onClose={() => setIsMultiRomCompareOpen(false)}
            selectedMap={selectedMap}
            onOpenExtraRom={() => openDocFileInputRef.current?.click()}
            onCopied={(msg) => notify(msg)}
          />
        )}
        {pendingExportSave && (
          <ExportChecksumModal
            isOpen={Boolean(pendingExportSave)}
            filename={activeDocLabel ? `edited_${activeDocLabel}` : 'kivituner_modified.bin'}
            hasActiveFilePath={Boolean(
              isDesktop &&
                !pendingExportSave.forcePicker &&
                useMapStore.getState().romDocuments.find(
                  (d) => d.id === useMapStore.getState().activeDocId
                )?.file_path
            )}
            assessment={exportChecksumAssessment}
            busyAction={exportBusyAction}
            errorMsg={exportGuardError}
            onVerifyChecksum={() => {
              setExportGuardError(null);
              setExportBusyAction('verify');
              void verifyChecksum()
                .then((ok) => {
                  if (!ok) {
                    setExportGuardError(
                      'Verifikasi gagal atau layout checksum belum terdeteksi otomatis.'
                    );
                  }
                })
                .catch((err) => {
                  setExportGuardError(err instanceof Error ? err.message : String(err));
                })
                .finally(() => setExportBusyAction(null));
            }}
            onFixAndExport={(opts) => {
              const forcePicker = pendingExportSave.forcePicker;
              setExportGuardError(null);
              if (checksumStatus === 'valid' && !exportChecksumAssessment.requiresConfirmation) {
                setPendingExportSave(null);
                void executeSaveRomBytes(forcePicker, exportChecksumAssessment, opts);
                return;
              }
              setExportBusyAction('fix');
              void fixChecksum()
                .then(async (ok) => {
                  if (!ok) {
                    setExportGuardError(
                      'Auto-repair checksum tidak menemukan layout bawaan. Buka Checksums Workbench untuk memilih algoritma/XDF checksum.'
                    );
                    return;
                  }
                  setPendingExportSave(null);
                  await executeSaveRomBytes(forcePicker, undefined, opts);
                })
                .catch((err) => {
                  setExportGuardError(err instanceof Error ? err.message : String(err));
                })
                .finally(() => setExportBusyAction(null));
            }}
            onExportAnyway={(opts) => {
              const forcePicker = pendingExportSave.forcePicker;
              setPendingExportSave(null);
              void executeSaveRomBytes(forcePicker, exportChecksumAssessment, opts);
            }}
            onOpenChecksumsWorkbench={() => {
              setPendingExportSave(null);
              handleOpenWorkbench();
            }}
            onCancel={() => {
              setPendingExportSave(null);
              setExportGuardError(null);
            }}
          />
        )}
        {isWorkbenchOpen && (
          <CalibrationWorkbenchModal
            isOpen={isWorkbenchOpen}
            onClose={() => setIsWorkbenchOpen(false)}
            rom={romData}
            romLoaded={hasRom}
            romSize={romSize}
            maps={maps}
            selectedMap={selectedMap ?? null}
            activeMatrix={activeMatrix}
            selection={tableSelection}
            onAddMaps={(newMaps, selectFirst) => {
              const resolved = addMaps(newMaps);
              const target = resolved[0] ?? newMaps[0];
              if (selectFirst && target) {
                handleSelectMap(target.id);
              }
            }}
            onSelectMap={(mapId) => handleSelectMap(mapId)}
            onRomUpdated={async (nextRom, checksumOk) => {
              if (!hasRom || nextRom.length !== romSize) {
                await loadRomBuffer(nextRom, undefined, { label: activeDocLabel });
              } else if (romData) {
                const writes: Array<{ offset: number; bytes: number[] }> = [];
                for (let i = 0; i < nextRom.length; i++) {
                  if (nextRom[i] !== romData[i]) {
                    writes.push({ offset: i, bytes: [nextRom[i]] });
                  }
                }
                if (writes.length > 0) {
                  await patchRomBytes(writes, 'Workbench Checksum Repair');
                }
              } else if (isDesktopApp()) {
                await refreshRomSession();
              }
              if (checksumOk !== undefined) {
                useMapStore.getState().setChecksumStatus(checksumOk ? 'valid' : 'invalid');
              }
            }}
            onMatrixUpdated={async (mapDef, nextMatrix) => {
              await updateMatrix(mapDef, nextMatrix);
            }}
            onUpdateMapScaling={(mapId, equation) => {
              const target = maps.find((m) => m.id === mapId);
              if (target) {
                void updateMapDef({ ...target, scaling: { ...target.scaling, equation } });
              }
            }}
          />
        )}
        {mapPropsModal.open && (
          <MapPropertiesModal
            isOpen={mapPropsModal.open}
            onClose={() => setMapPropsModal((s) => ({ ...s, open: false }))}
            initialMap={mapPropsModal.map}
            mode={mapPropsModal.mode}
            createPresetType={mapPropsModal.preset}
            romSize={romSize}
            onSaveMap={async (mapDef) => {
              await updateMapDef(mapDef);
              selectMap(mapDef.id);
              syncMapTab(mapDef, 'map-table');
              setLayoutPreset('standard');
              notify(
                mapPropsModal.mode === 'edit'
                  ? `Updated ${mapDef.name}`
                  : `Added ${mapDef.name}`
              );
            }}
          />
        )}
        {isAboutOpen && (
          <AboutModal
            isOpen={isAboutOpen}
            onClose={() => setIsAboutOpen(false)}
            isDesktop={isDesktop}
            romLabel={activeDocLabel ?? 'None'}
            romSize={romSize}
            sha256={hashes?.sha256 ?? null}
            mapsCount={maps.length}
            checksumAlgorithmName={checksumAlgorithmName}
          />
        )}
        {isShortcutsOpen && (
          <ShortcutsModal isOpen={isShortcutsOpen} onClose={() => setIsShortcutsOpen(false)} />
        )}
        {isHowToUseOpen && (
          <HowToUseModal isOpen={isHowToUseOpen} onClose={() => setIsHowToUseOpen(false)} />
        )}
        {isAutoTuneReviewOpen && (
          <AutoTuneReviewModal
            isOpen={isAutoTuneReviewOpen}
            onClose={() => setIsAutoTuneReviewOpen(false)}
          />
        )}
        {isUpdateModalOpen && <UpdateModal />}
        {isTelemetryPanelOpen && (
          <TelemetryDevPanel onClose={() => toggleTelemetryPanel(false)} />
        )}
        {pendingSmartConfirm && (
          <SmartImportConfirmationModal
            isOpen={Boolean(pendingSmartConfirm)}
            fileName={pendingSmartConfirm.fileName}
            verdict={pendingSmartConfirm.verdict}
            signatureMatch={pendingSmartConfirm.signatureMatch ?? null}
            passwordRequiredFileName={pendingSmartConfirm.passwordRequiredFileName ?? null}
            identityVerification={pendingSmartConfirm.identityVerification ?? null}
            compatibilityReport={pendingSmartConfirm.compatibilityReport ?? null}
            analysisMode={pendingSmartConfirm.analysisMode ?? 'desktop_ipc'}
            busy={smartConfirmBusy}
            onCancel={() => {
              setPendingSmartConfirm(null);
              notify('Definition import cancelled; existing maps remain untouched.', 'info');
            }}
            onOpenScanner={() => {
              setPendingSmartConfirm(null);
              setRightPanel('scanner');
              setFocusedRailItem('scanner');
              if (hasRom) void handleRunScanner();
            }}
            onSubmitPassword={(password) => {
              const unlockedInputs = pendingSmartConfirm.inputs.map((inp) => ({
                ...inp,
                password,
              }));
              setSmartConfirmBusy(true);
              void importSmartFiles(unlockedInputs)
                .then(async (res) => {
                  setPendingSmartConfirm(null);
                  await handleApplySmartImportOutcome(res, unlockedInputs);
                })
                .catch((err) => {
                  notify(
                    `XDF unlock failed: ${err instanceof Error ? err.message : String(err)}`,
                    'warning'
                  );
                })
                .finally(() => setSmartConfirmBusy(false));
            }}
            onForceApply={() => {
              const forcedInputs = pendingSmartConfirm.inputs.map((inp) => ({
                ...inp,
                force_apply: true,
              }));
              setSmartConfirmBusy(true);
              void importSmartFiles(forcedInputs)
                .then(async (res) => {
                  setPendingSmartConfirm(null);
                  await handleApplySmartImportOutcome(res, forcedInputs);
                })
                .catch((err) => {
                  notify(
                    `Force import failed: ${err instanceof Error ? err.message : String(err)}`,
                    'warning'
                  );
                })
                .finally(() => setSmartConfirmBusy(false));
            }}
          />
        )}
  </>
);
