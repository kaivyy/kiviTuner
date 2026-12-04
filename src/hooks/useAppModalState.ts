import { useEffect, useState } from 'react';
import type { CellDisplayMode, SelectionRange, TablePalette } from '../components/editor';
import type { DetailedContentVerdict } from '../lib/pairVerifyLocal';
import type { IdentityVerification } from '../lib/romIdentityLocal';
import type { SmartImportFileInput } from '../lib/smartImport';
import type {
  AnalysisExecutionMode,
  DefinitionCompatibilityReport,
} from '../lib/confidenceProvenanceContract';
import type { MapDef, SignatureMatchResult } from '../types/kivi';

export function useAppModalState() {
  const [tableSelection, setTableSelection] = useState<SelectionRange | null>(null);
  const [displayMode, setDisplayMode] = useState<CellDisplayMode>('engineering');
  const [palette, setPalette] = useState<TablePalette>('classic');
  const [crosshairSync, setCrosshairSync] = useState<boolean>(true);

  const [isShortcutsOpen, setIsShortcutsOpen] = useState<boolean>(false);
  const [isHowToUseOpen, setIsHowToUseOpen] = useState<boolean>(false);
  const [isDiffModalOpen, setIsDiffModalOpen] = useState<boolean>(false);
  const [isMultiRomCompareOpen, setIsMultiRomCompareOpen] = useState<boolean>(false);
  const [isToolkitOpen, setIsToolkitOpen] = useState<boolean>(false);
  const [isFlashPanelOpen, setIsFlashPanelOpen] = useState<boolean>(false);
  const [flashPanelTab, setFlashPanelTab] = useState<'flash' | 'diagnostics'>('flash');

  useEffect(() => {
    if (!isFlashPanelOpen && flashPanelTab !== 'flash') {
      setFlashPanelTab('flash');
    }
  }, [isFlashPanelOpen, flashPanelTab]);
  const [isCatalogueOpen, setIsCatalogueOpen] = useState<boolean>(false);
  const [isWorkbenchOpen, setIsWorkbenchOpen] = useState<boolean>(false);
  const [isAboutOpen, setIsAboutOpen] = useState<boolean>(false);
  const [isCommandPaletteOpen, setIsCommandPaletteOpen] = useState<boolean>(false);
  const [mapFilter, setMapFilter] = useState<string>('');
  const [isAutoTuneReviewOpen, setIsAutoTuneReviewOpen] = useState<boolean>(false);
  const [mapPropsModal, setMapPropsModal] = useState<{
    open: boolean;
    mode: 'create' | 'edit';
    map: MapDef | null;
    preset?: 'table' | 'axis' | 'scalar' | 'flag';
  }>({ open: false, mode: 'create', map: null });
  const [hexJumpAddress, setHexJumpAddress] = useState<number | null>(null);
  const [pendingExportSave, setPendingExportSave] = useState<{ forcePicker: boolean } | null>(null);
  const [exportBusyAction, setExportBusyAction] = useState<'verify' | 'fix' | null>(null);
  const [exportGuardError, setExportGuardError] = useState<string | null>(null);
  const [pendingSmartConfirm, setPendingSmartConfirm] = useState<{
    inputs: SmartImportFileInput[];
    fileName: string | null;
    verdict: DetailedContentVerdict | null;
    signatureMatch?: SignatureMatchResult | null;
    passwordRequiredFileName?: string | null;
    identityVerification?: IdentityVerification | null;
    compatibilityReport?: DefinitionCompatibilityReport | null;
    analysisMode?: AnalysisExecutionMode;
  } | null>(null);
  const [smartConfirmBusy, setSmartConfirmBusy] = useState<boolean>(false);
  const [isWindowDragActive, setIsWindowDragActive] = useState<boolean>(false);

  return {
    tableSelection,
    setTableSelection,
    displayMode,
    setDisplayMode,
    palette,
    setPalette,
    crosshairSync,
    setCrosshairSync,
    isShortcutsOpen,
    setIsShortcutsOpen,
    isHowToUseOpen,
    setIsHowToUseOpen,
    isDiffModalOpen,
    setIsDiffModalOpen,
    isMultiRomCompareOpen,
    setIsMultiRomCompareOpen,
    isToolkitOpen,
    setIsToolkitOpen,
    isFlashPanelOpen,
    setIsFlashPanelOpen,
    flashPanelTab,
    setFlashPanelTab,
    isCatalogueOpen,
    setIsCatalogueOpen,
    isWorkbenchOpen,
    setIsWorkbenchOpen,
    isAboutOpen,
    setIsAboutOpen,
    isCommandPaletteOpen,
    setIsCommandPaletteOpen,
    mapFilter,
    setMapFilter,
    isAutoTuneReviewOpen,
    setIsAutoTuneReviewOpen,
    mapPropsModal,
    setMapPropsModal,
    hexJumpAddress,
    setHexJumpAddress,
    pendingExportSave,
    setPendingExportSave,
    exportBusyAction,
    setExportBusyAction,
    exportGuardError,
    setExportGuardError,
    pendingSmartConfirm,
    setPendingSmartConfirm,
    smartConfirmBusy,
    setSmartConfirmBusy,
    isWindowDragActive,
    setIsWindowDragActive,
  };
}
