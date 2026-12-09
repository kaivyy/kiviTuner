import React from 'react';
import type { CellDisplayMode, HexCreateMapHint, TablePalette } from '../editor';
import type { DetectedMapCandidate, DiffRegion } from '../../lib/tauriBridge';
import type { MapStoreState } from '../../stores/useMapStore';
import { isDesktopApp } from '../../lib/tauriRuntime';
import { useUpdateStore, type UpdateStoreState } from '../../stores/useUpdateStore';
import type { WorkspaceTab, WorkspaceTabsState } from '../../stores/useWorkspaceTabsStore';
import type { MapDef } from '../../types/kivi';
import type { LayoutPreset } from '../../App';
import { DetachedWorkspaceWindow } from './DetachedWorkspaceWindow';

export interface AppHiddenInputsProps {
  isWindowDragActive: boolean;
  smartImportFileInputRef: React.RefObject<HTMLInputElement>;
  binFileInputRef: React.RefObject<HTMLInputElement>;
  openDocFileInputRef: React.RefObject<HTMLInputElement>;
  xdfFileInputRef: React.RefObject<HTMLInputElement>;
  importDefInputRef: React.RefObject<HTMLInputElement>;
  kiviProjFileInputRef: React.RefObject<HTMLInputElement>;
  handleSmartImportInputSelected: (e: React.ChangeEvent<HTMLInputElement>) => Promise<void>;
  handleBinFileSelected: (e: React.ChangeEvent<HTMLInputElement>) => Promise<void>;
  handleOpenMultiRomSelected: (e: React.ChangeEvent<HTMLInputElement>) => Promise<void>;
  handleXdfFileSelected: (e: React.ChangeEvent<HTMLInputElement>) => Promise<void>;
  handleImportDefFileSelected: (e: React.ChangeEvent<HTMLInputElement>) => Promise<void>;
  handleKiviProjFileSelected: (e: React.ChangeEvent<HTMLInputElement>) => Promise<void>;
}

export const AppHiddenInputs: React.FC<AppHiddenInputsProps> = ({
  isWindowDragActive,
  smartImportFileInputRef,
  binFileInputRef,
  openDocFileInputRef,
  xdfFileInputRef,
  importDefInputRef,
  kiviProjFileInputRef,
  handleSmartImportInputSelected,
  handleBinFileSelected,
  handleOpenMultiRomSelected,
  handleXdfFileSelected,
  handleImportDefFileSelected,
  handleKiviProjFileSelected,
}) => (
  <>
      {isWindowDragActive && (
        <div
          data-testid="window-smart-drop-overlay"
          className="pointer-events-none fixed inset-0 z-50 flex items-center justify-center border-2 border-dashed border-kiviAccent bg-kiviBg/85"
        >
          <div className="rounded-xl border border-kiviAccent/50 bg-kiviSurface px-6 py-4 text-center shadow-2xl">
            <p className="text-sm font-semibold text-kiviInk">
              Drop ECU Files to Smart Import
            </p>
            <p className="mt-1 text-xs text-kiviSecondary">
              Auto-detects ROM binaries, XDF/A2L/DAMOS/KP/INI definitions, OLS/kiviproj bundles, and CSV logs
            </p>
          </div>
        </div>
      )}
      <input
        type="file"
        multiple
        ref={smartImportFileInputRef}
        onChange={handleSmartImportInputSelected}
        accept=".bin,.rom,.hex,.ihx,.s19,.s28,.s37,.srec,.mot,.xdf,.a2l,.asap2,.dam,.damos,.kp,.ols,.xml,.ini,.vbf,.sgo,.frf,.odx,.pdx,.kiviproj,.csv"
        className="hidden"
      />
      <input
        type="file"
        ref={binFileInputRef}
        onChange={handleBinFileSelected}
        accept=".bin,.ori,.rom,.hex,.s19,.srec"
        className="hidden"
      />
      <input
        type="file"
        ref={openDocFileInputRef}
        onChange={handleOpenMultiRomSelected}
        accept=".bin,.ori,.rom,.hex,.s19,.srec"
        className="hidden"
      />
      <input
        type="file"
        ref={xdfFileInputRef}
        onChange={handleXdfFileSelected}
        accept=".xdf,.xml"
        className="hidden"
      />
      <input
        type="file"
        ref={importDefInputRef}
        onChange={handleImportDefFileSelected}
        accept=".json,.kivi.json,.xdf,.xml"
        className="hidden"
      />
      <input
        type="file"
        ref={kiviProjFileInputRef}
        onChange={handleKiviProjFileSelected}
        accept=".kiviproj,.json"
        className="hidden"
      />
  </>
);

export interface AppStatusBannersProps {
  updateStatus: UpdateStoreState['status'];
  updateBannerDismissed: UpdateStoreState['bannerDismissed'];
  updateInfo: UpdateStoreState['info'];
  openUpdateModal: UpdateStoreState['openModal'];
  downloadAndInstallUpdate: UpdateStoreState['downloadAndInstall'];
  restartToApplyUpdate: UpdateStoreState['restartToApply'];
  dismissUpdateBanner: UpdateStoreState['dismissBanner'];
  appNotice: { message: string; tone: 'info' | 'success' | 'warning' } | null;
  setAppNotice: React.Dispatch<
    React.SetStateAction<{ message: string; tone: 'info' | 'success' | 'warning' } | null>
  >;
}

export const AppStatusBanners: React.FC<AppStatusBannersProps> = ({
  updateStatus,
  updateBannerDismissed,
  updateInfo,
  openUpdateModal,
  downloadAndInstallUpdate,
  restartToApplyUpdate,
  dismissUpdateBanner,
  appNotice,
  setAppNotice,
}) => {
  const updateProgress = useUpdateStore((s) => s.progress);
  const installOutcome = useUpdateStore((s) => s.installOutcome);
  const updateError = useUpdateStore((s) => s.error);
  return (
  <>
      {((updateStatus === 'available' && !updateBannerDismissed) ||
        updateStatus === 'downloading' ||
        updateStatus === 'ready-to-restart' ||
        (updateStatus === 'error' && Boolean(updateError))) &&
        (updateInfo || updateStatus === 'error') && (
          <div
            role="status"
            aria-live="polite"
            className={`kivi-anim-reveal flex flex-wrap items-center justify-between gap-2 border-b px-4 py-1 text-xs text-kiviInk ${
              updateStatus === 'error'
                ? 'border-kiviRed/40 bg-kiviRed/10'
                : 'border-kiviAccent/30 bg-kiviAccent/10'
            }`}
          >
            <span>
              {updateStatus === 'error'
                ? `Update failed: ${updateError}`
                : updateStatus === 'ready-to-restart'
                  ? installOutcome?.shouldExit
                    ? `kiviTuner v${updateInfo?.latestVersion ?? ''} installer launched. Closing to apply update...`
                    : `kiviTuner v${updateInfo?.latestVersion ?? ''} is ready. Restart to finish updating.`
                  : updateStatus === 'downloading'
                    ? `Downloading kiviTuner v${updateInfo?.latestVersion ?? ''} (${updateProgress?.percent ?? 0}%)...`
                    : `New kiviTuner release available: v${updateInfo?.latestVersion ?? ''} (installed v${updateInfo?.currentVersion ?? ''}).`}
            </span>
            <div className="flex items-center gap-2">
              {updateStatus === 'available' && (
                <button
                  type="button"
                  onClick={() => {
                    if (!isDesktopApp()) {
                      openUpdateModal();
                      return;
                    }
                    void downloadAndInstallUpdate();
                  }}
                  className="rounded bg-kiviAccent px-2.5 py-0.5 text-[11px] font-semibold text-kiviAccentFg hover:opacity-90"
                >
                  Update &amp; Download
                </button>
              )}
              {updateStatus === 'error' && (
                <button
                  type="button"
                  onClick={() => {
                    if (!isDesktopApp()) {
                      openUpdateModal();
                      return;
                    }
                    void downloadAndInstallUpdate();
                  }}
                  className="rounded border border-kiviRed/50 bg-kiviRed/20 px-2.5 py-0.5 text-[11px] font-semibold text-kiviInk hover:opacity-90"
                >
                  Retry
                </button>
              )}
              {updateStatus === 'ready-to-restart' && (
                <button
                  type="button"
                  onClick={() => void restartToApplyUpdate()}
                  className="rounded bg-emerald-600 px-2.5 py-0.5 text-[11px] font-semibold text-white hover:opacity-90"
                >
                  {installOutcome?.shouldExit ? 'Exit to Finish Update' : 'Restart Now'}
                </button>
              )}
              {updateStatus !== 'downloading' && (
                <>
                  <button
                    type="button"
                    onClick={openUpdateModal}
                    className="text-[11px] font-medium text-kiviAccent hover:underline"
                  >
                    Details
                  </button>
                  <button
                    type="button"
                    onClick={dismissUpdateBanner}
                    className="text-[11px] text-kiviMuted hover:text-kiviInk"
                  >
                    Later
                  </button>
                </>
              )}
            </div>
          </div>
        )}

      {appNotice && (
        <div
          data-testid="app-notice-banner"
          data-tone={appNotice.tone}
          role="status"
          aria-live="polite"
          className={`kivi-anim-reveal flex items-center justify-between border-b px-4 py-1 text-xs ${
            appNotice.tone === 'success'
              ? 'border-kiviGreen/35 bg-kiviGreen/10 text-kiviGreen'
              : appNotice.tone === 'warning'
                ? 'border-kiviWarn/35 bg-kiviWarn/10 text-kiviWarn'
                : 'border-kiviAccent/30 bg-kiviAccent/10 text-kiviAccent'
          }`}
        >
          <span>{appNotice.message}</span>
          <button
            type="button"
            onClick={() => setAppNotice(null)}
            className="text-[11px] font-medium hover:underline"
          >
            Dismiss
          </button>
        </div>
      )}
  </>
  );
};

export interface AppDetachedWindowsProps {
  detachedTabs: WorkspaceTab[];
  maps: MapDef[];
  displayMode: CellDisplayMode;
  setDisplayMode: React.Dispatch<React.SetStateAction<CellDisplayMode>>;
  palette: TablePalette;
  setPalette: React.Dispatch<React.SetStateAction<TablePalette>>;
  hexMarks: Array<{ name: string; start: number; end: number }>;
  hexJumpAddress: number | null;
  handleCreateMapFromHex: (startAddress: number, byteLength: number, hint?: HexCreateMapHint) => void;
  patchRomBytes: MapStoreState['patchRomBytes'];
  waveformPitch: number;
  setWaveformPitch: React.Dispatch<React.SetStateAction<number>>;
  waveformIs16Bit: boolean;
  waveformIsBigEndian: boolean;
  diffRegions: DiffRegion[];
  detectedCandidates: DetectedMapCandidate[];
  handleSelectRange: (start: number, end: number) => void;
  handleJumpToWaveform: (startAddr: number, endAddr: number) => void;
  handleJumpToHex?: (address: number) => void;
  handleRunScanner?: () => void;
  revertMapToOriginal: MapStoreState['revertMapToOriginal'];
  setMapPropsModal: React.Dispatch<
    React.SetStateAction<{
      open: boolean;
      mode: 'create' | 'edit';
      map: MapDef | null;
      preset?: 'table' | 'axis' | 'scalar' | 'flag';
    }>
  >;
  setDetachedTabKind: WorkspaceTabsState['setDetachedTabKind'];
  dockTab: WorkspaceTabsState['dockTab'];
  setLayoutPreset: React.Dispatch<React.SetStateAction<LayoutPreset>>;
  selectMap: MapStoreState['selectMap'];
  closeDetachedTab: WorkspaceTabsState['closeDetachedTab'];
}

export const AppDetachedWindows: React.FC<AppDetachedWindowsProps> = ({
  detachedTabs,
  maps,
  displayMode,
  setDisplayMode,
  palette,
  setPalette,
  hexMarks,
  hexJumpAddress,
  handleCreateMapFromHex,
  patchRomBytes,
  waveformPitch,
  setWaveformPitch,
  waveformIs16Bit,
  waveformIsBigEndian,
  diffRegions,
  detectedCandidates,
  handleSelectRange,
  handleJumpToWaveform,
  handleJumpToHex,
  handleRunScanner,
  revertMapToOriginal,
  setMapPropsModal,
  setDetachedTabKind,
  dockTab,
  setLayoutPreset,
  selectMap,
  closeDetachedTab,
}) => (
  <>
      {detachedTabs.map((tab, idx) => (
        <DetachedWorkspaceWindow
          key={tab.id}
          tab={tab}
          cascadeIndex={idx}
          mapDef={tab.mapId ? maps.find((m) => m.id === tab.mapId) : undefined}
          displayMode={displayMode}
          onCellDisplayModeChange={setDisplayMode}
          palette={palette}
          onPaletteChange={setPalette}
          hexMarks={hexMarks}
          hexJumpAddress={hexJumpAddress}
          onCreateMapFromHex={handleCreateMapFromHex}
          onPatchByte={(offset, value) =>
            patchRomBytes([{ offset, bytes: [value] }], `Hex edit 0x${offset.toString(16).toUpperCase()}`)
          }
          waveformPitch={waveformPitch}
          onWaveformPitchChange={setWaveformPitch}
          waveformIs16Bit={waveformIs16Bit}
          waveformIsBigEndian={waveformIsBigEndian}
          diffRegions={diffRegions}
          detectedCandidates={detectedCandidates}
          onSelectWaveformRange={handleSelectRange}
          onJumpToWaveform={handleJumpToWaveform}
          onJumpToHex={handleJumpToHex}
          onRunScanner={handleRunScanner}
          onSelectMap={selectMap}
          onRevertToOriginal={async (targetMap, sel) => {
            await revertMapToOriginal(targetMap, sel ?? null);
          }}
          onEditMapProperties={(targetMap) =>
            setMapPropsModal({ open: true, mode: 'edit', map: targetMap })
          }
          onSetKind={setDetachedTabKind}
          onDock={(id) => {
            dockTab(id);
            const docked = detachedTabs.find((d) => d.id === id);
            if (docked?.kind === 'map-table' || docked?.kind === 'map-3d' || docked?.kind === 'map-split') {
              setLayoutPreset(
                docked.kind === 'map-3d'
                  ? 'full_3d'
                  : docked.kind === 'map-split'
                    ? 'split_3d'
                    : 'standard'
              );
              if (docked.mapId) selectMap(docked.mapId);
            } else if (docked?.kind === 'waveform') {
              setLayoutPreset('full_waveform');
            } else if (docked?.kind === 'memory-map') {
              setLayoutPreset('memory_map');
            } else if (docked?.kind === 'hex') {
              setLayoutPreset('standard');
            }
          }}
          onClose={closeDetachedTab}
        />
      ))}
  </>
);
