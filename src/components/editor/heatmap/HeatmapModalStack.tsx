import React from 'react';
import type { useAnimatedPresence } from '../../../hooks/useAnimatedPresence';
import type { AxisDef } from '../../../types/kivi';
import { AxisRescaleDialog } from './AxisRescaleDialog';
import { HeatmapDialogs } from './HeatmapDialogs';
import { HeatmapFooterBar } from './HeatmapFooterBar';
import { HeatmapSetConstantDialog, HeatmapSyncConfirmBanner } from './HeatmapTableExtras';

export interface HeatmapModalStackProps {
  title: string;
  decimals: number;
  toastMessage: string | null;
  selectionStats: {
    count: number;
    rows: number;
    cols: number;
    min: number;
    max: number;
    avg: number;
  } | null;
  syncPeerInfo: { count: number; names: string[] };
  pendingSyncAction: (() => void) | null;
  setSyncConfirmed: React.Dispatch<React.SetStateAction<boolean>>;
  setPendingSyncAction: React.Dispatch<React.SetStateAction<(() => void) | null>>;
  setPromptBeforeSyncGroup: (prompt: boolean) => void;
  isPercentModalOpen: boolean;
  percentInput: string;
  setPercentInput: React.Dispatch<React.SetStateAction<string>>;
  handleApplyPercentage: (pct: number) => void;
  setIsPercentModalOpen: React.Dispatch<React.SetStateAction<boolean>>;
  isPasteSpecialOpen: boolean;
  pasteSpecialMode: 'add' | 'multiply';
  pasteSpecialValue: string;
  setPasteSpecialMode: React.Dispatch<React.SetStateAction<'add' | 'multiply'>>;
  setPasteSpecialValue: React.Dispatch<React.SetStateAction<string>>;
  handlePasteSpecial: (mode: 'add' | 'multiply', val?: string) => Promise<void>;
  setIsPasteSpecialOpen: React.Dispatch<React.SetStateAction<boolean>>;
  isAxisRescaleOpen: boolean;
  romSize?: number;
  xAxisDef: AxisDef | null;
  yAxisDef: AxisDef | null;
  xLabels?: (string | number)[];
  yLabels?: (string | number)[];
  onPatchAxis?: (
    axisKind: 'x' | 'y',
    newBreakpoints: number[],
    resampleZ: boolean,
    label?: string
  ) => Promise<boolean> | void;
  showToast: (msg: string) => void;
  setIsAxisRescaleOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setConstantPresence: ReturnType<typeof useAnimatedPresence>;
  setIsSetConstantOpen: React.Dispatch<React.SetStateAction<boolean>>;
  handleApplySetConstant: (constantVal: number) => void;
  constantInput: string;
  setConstantInput: React.Dispatch<React.SetStateAction<string>>;
}

export const HeatmapModalStack: React.FC<HeatmapModalStackProps> = ({
  title,
  decimals,
  toastMessage,
  selectionStats,
  syncPeerInfo,
  pendingSyncAction,
  setSyncConfirmed,
  setPendingSyncAction,
  setPromptBeforeSyncGroup,
  isPercentModalOpen,
  percentInput,
  setPercentInput,
  handleApplyPercentage,
  setIsPercentModalOpen,
  isPasteSpecialOpen,
  pasteSpecialMode,
  pasteSpecialValue,
  setPasteSpecialMode,
  setPasteSpecialValue,
  handlePasteSpecial,
  setIsPasteSpecialOpen,
  isAxisRescaleOpen,
  romSize,
  xAxisDef,
  yAxisDef,
  xLabels,
  yLabels,
  onPatchAxis,
  showToast,
  setIsAxisRescaleOpen,
  setConstantPresence,
  setIsSetConstantOpen,
  handleApplySetConstant,
  constantInput,
  setConstantInput,
}) => (
  <>
    <HeatmapSyncConfirmBanner
      syncPeerInfo={syncPeerInfo}
      pendingSyncAction={pendingSyncAction}
      setSyncConfirmed={setSyncConfirmed}
      setPendingSyncAction={setPendingSyncAction}
      setPromptBeforeSyncGroup={setPromptBeforeSyncGroup}
    />

    <HeatmapFooterBar
      selectionStats={selectionStats}
      decimals={decimals}
      toastMessage={toastMessage}
    />

    <HeatmapDialogs
      isPercentModalOpen={isPercentModalOpen}
      percentInput={percentInput}
      selectedCellCount={selectionStats?.count ?? 1}
      onChangePercentInput={setPercentInput}
      onApplyPercentage={handleApplyPercentage}
      onClosePercentModal={() => setIsPercentModalOpen(false)}
      isPasteSpecialOpen={isPasteSpecialOpen}
      pasteSpecialMode={pasteSpecialMode}
      pasteSpecialValue={pasteSpecialValue}
      onChangePasteSpecialMode={setPasteSpecialMode}
      onChangePasteSpecialValue={setPasteSpecialValue}
      onRunPasteSpecial={(mode, val) => void handlePasteSpecial(mode, val)}
      onClosePasteSpecial={() => setIsPasteSpecialOpen(false)}
    />

    <AxisRescaleDialog
      open={isAxisRescaleOpen}
      mapTitle={title}
      romSize={romSize}
      xAxisDef={xAxisDef}
      yAxisDef={yAxisDef}
      xLabels={xLabels}
      yLabels={yLabels}
      onApply={async (axisKind, newBreakpoints, resampleZ) => {
        if (!onPatchAxis) return false;
        const ok = await onPatchAxis(
          axisKind,
          newBreakpoints,
          resampleZ,
          resampleZ
            ? `Rescale ${title} ${axisKind.toUpperCase()} + Resample Z`
            : `Edit ${title} ${axisKind.toUpperCase()} Axis`
        );
        if (ok === false) {
          return false;
        }
        showToast(
          resampleZ
            ? `Rescaled ${axisKind.toUpperCase()} axis & resampled Z`
            : `Updated ${axisKind.toUpperCase()} axis breakpoints`
        );
        return true;
      }}
      onClose={() => setIsAxisRescaleOpen(false)}
    />

    <HeatmapSetConstantDialog
      setConstantPresence={setConstantPresence}
      setIsSetConstantOpen={setIsSetConstantOpen}
      handleApplySetConstant={handleApplySetConstant}
      constantInput={constantInput}
      setConstantInput={setConstantInput}
      selectedCount={selectionStats?.count ?? 1}
    />
  </>
);
