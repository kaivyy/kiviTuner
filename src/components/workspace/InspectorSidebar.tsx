import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  Binary,
  Check,
  ChevronDown,
  ChevronRight,
  Columns,
  Copy,
  Crosshair,
  FolderOpen,
  GitBranch,
  GitCommit,
  Info,
  Link2,
  Pencil,
  RefreshCw,
  RotateCcw,
  Save,
  ShieldAlert,
  ShieldCheck,
  Trash2,
  Wrench,
  X,
} from 'lucide-react';
import type { MapDef } from '../../types/kivi';
import { bridgeGetRomDeltaLedger, type UndoStatus } from '../../lib/bridge/windowBridge';
import { bridgeInspectXdfPatches } from '../../lib/bridge/ecuToolsBridge';
import type { PatchStatus } from '../../lib/workbenchBridge';
import { useMapStore } from '../../stores/useMapStore';
import {
  getIncomingMastersForMap,
  getLinkedSlavesForMaster,
  isEligibleCoupledSlave,
  type CouplingMode,
} from '../../lib/coupledMaps';
import { computeRomDeltaLedger, type RomDeltaLedger } from './deltaLedgerModel';
import {
  CompatibilityGradeBadge,
  EvidenceProvenanceDrawer,
  MapConfirmationBadge,
} from '../common/EvidenceProvenanceDrawer';
import { lookupMapConfirmation } from '../common/provenanceDisplayModel';
import {
  formatSourceFormatTag,
  hasUnresolvedMapConflict,
  resolveMapStatusPresentation,
} from '../common/mapStatusModel';
import type { RightDockAnimState } from './rightDockModel';
import { useDrawerAnimClass } from '../../hooks/useAnimatedPresence';
import {
  InspectorMapAnnotationSection,
  InspectorSavepointsSection,
} from './InspectorProjectTools';

interface InspectorSidebarProps {
  selectedRange: { start: number; end: number } | null;
  waveformPitch: number;
  onExtractMap: () => void;
  checksumStatus: string | null;
  checksumAlgorithmName?: string | null;
  checksumNotice?: string | null;
  onFixChecksum: () => void;
  romLoaded: boolean;
  romSize: number;
  romLabel?: string;
  hashes: { md5: string; sha256: string } | null;
  undoStatus?: UndoStatus;
  selectedMap: MapDef | undefined;
  onEditMapProperties?: (map: MapDef) => void;
  onViewInHex?: (address: number) => void;
  onRevertMapToOriginal?: () => void;
  onOpenMultiRomCompare?: () => void;
  onExportKiviProject?: () => void;
  onImportKiviProject?: () => void;
  onClose?: () => void;
  animState?: RightDockAnimState;
  desktopWidth?: number;
  isResizing?: boolean;
  suppressAnimation?: boolean;
  collapsePreview?: boolean;
}

export const InspectorSidebar: React.FC<InspectorSidebarProps> = React.memo(({
  selectedRange,
  waveformPitch,
  onExtractMap,
  checksumStatus,
  checksumAlgorithmName,
  checksumNotice,
  onFixChecksum,
  romLoaded,
  romSize,
  romLabel,
  hashes,
  undoStatus,
  selectedMap,
  onEditMapProperties,
  onViewInHex,
  onRevertMapToOriginal,
  onOpenMultiRomCompare,
  onExportKiviProject,
  onImportKiviProject,
  onClose,
  animState = 'open',
  desktopWidth = 272,
  isResizing = false,
  suppressAnimation = false,
  collapsePreview = false,
}) => {
  const romData = useMapStore((s) => s.romData);
  const originalRomData = useMapStore((s) => s.originalRomData);
  const checksumCoverage = useMapStore((s) => s.checksumCoverage);
  const flasherMayBeRequired = useMapStore((s) => s.flasherMayBeRequired);
  const romRevision = useMapStore((s) => s.romRevision);
  const activeDocId = useMapStore((s) => s.activeDocId);
  const maps = useMapStore((s) => s.maps);
  const coupledLinks = useMapStore((s) => s.coupledLinks);
  const addCoupledLink = useMapStore((s) => s.addCoupledLink);
  const removeCoupledLink = useMapStore((s) => s.removeCoupledLink);
  const projectCommits = useMapStore((s) => s.projectCommits);
  const commitProjectSnapshot = useMapStore((s) => s.commitProjectSnapshot);
  const checkoutProjectSnapshot = useMapStore((s) => s.checkoutProjectSnapshot);
  const romDocuments = useMapStore((s) => s.romDocuments);
  const xdfPatches = useMapStore((s) => s.xdfPatches);
  const applyWorkspaceXdfPatch = useMapStore((s) => s.applyWorkspaceXdfPatch);
  const compatibilityReport = useMapStore((s) => s.compatibilityReport);
  const mapConfirmations = useMapStore((s) => s.mapConfirmations);
  const executionMode = useMapStore((s) => s.executionMode);
  const resolveMapConflict = useMapStore((s) => s.resolveMapConflict);
  const verifyWorkspaceDefinitions = useMapStore((s) => s.verifyWorkspaceDefinitions);

  const [commitMessage, setCommitMessage] = useState('');
  const [commitBusy, setCommitBusy] = useState(false);
  const [selectedSlaveId, setSelectedSlaveId] = useState('');
  const [selectedCouplingMode, setSelectedCouplingMode] = useState<CouplingMode>('delta');
  const [showInspectorProvenance, setShowInspectorProvenance] = useState(false);
  const [openSections, setOpenSections] = useState({
    romProject: true,
    selectedMap: true,
    sourcesConflicts: true,
    projectVersions: true,
    waveformSelection: false,
    checksumHealth: false,
    xdfPatches: false,
    deltaLedger: false,
  });
  const [resolvingConflictId, setResolvingConflictId] = useState<string | null>(null);
  const [reverifyBusy, setReverifyBusy] = useState(false);
  const [conflictError, setConflictError] = useState<string | null>(null);
  const [copiedTag, setCopiedTag] = useState<string | null>(null);
  const copyTimerRef = useRef<number | null>(null);

  const toggleSection = (key: keyof typeof openSections) => {
    setOpenSections((prev) => ({ ...prev, [key]: !prev[key] }));
  };

  const handleCopyValue = (tag: string, value: string) => {
    try {
      void navigator.clipboard?.writeText(value);
    } catch {
      // Ignore clipboard failures in restricted headless environments
    }
    setCopiedTag(tag);
    if (copyTimerRef.current !== null) {
      window.clearTimeout(copyTimerRef.current);
    }
    copyTimerRef.current = window.setTimeout(() => {
      setCopiedTag((prev) => (prev === tag ? null : prev));
    }, 1500);
  };

  useEffect(
    () => () => {
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
    },
    []
  );

  const selectedMapConfirmation = useMemo(
    () => lookupMapConfirmation(mapConfirmations?.reports, selectedMap?.id),
    [mapConfirmations, selectedMap?.id]
  );

  const selectedMapStatus = useMemo(
    () =>
      selectedMap
        ? resolveMapStatusPresentation(selectedMap, {
            confirmationOutcome: selectedMapConfirmation?.outcome ?? null,
          })
        : null,
    [selectedMap, selectedMapConfirmation]
  );

  const unresolvedConflicts = useMemo(
    () => (selectedMap?.conflict_records ?? []).filter((c) => !c.resolved),
    [selectedMap]
  );

  useEffect(() => {
    setShowInspectorProvenance(false);
    setConflictError(null);
  }, [activeDocId, selectedMap?.id]);

  useEffect(() => {
    if (selectedRange) {
      setOpenSections((prev) =>
        prev.waveformSelection ? prev : { ...prev, waveformSelection: true }
      );
    }
  }, [selectedRange]);

  const eligibleSlaves = useMemo(() => {
    if (!selectedMap) return [];
    return maps.filter((m) => isEligibleCoupledSlave(selectedMap, m));
  }, [maps, selectedMap]);

  const linkedSlaves = useMemo(
    () => (selectedMap ? getLinkedSlavesForMaster(coupledLinks, selectedMap.id, maps) : []),
    [coupledLinks, selectedMap, maps]
  );

  const incomingMasters = useMemo(
    () => (selectedMap ? getIncomingMastersForMap(coupledLinks, selectedMap.id) : []),
    [coupledLinks, selectedMap]
  );

  useEffect(() => {
    if (!eligibleSlaves.some((m) => m.id === selectedSlaveId)) {
      setSelectedSlaveId(eligibleSlaves[0]?.id ?? '');
    }
  }, [eligibleSlaves, selectedSlaveId]);

  const browserLedger = useMemo(
    () => computeRomDeltaLedger(romData, originalRomData, 12),
    [romData, originalRomData]
  );
  const [desktopLedger, setDesktopLedger] = useState<RomDeltaLedger>({
    totalChangedBytes: 0,
    totalClusterCount: 0,
    clusters: [],
    truncated: false,
  });
  const ledgerSeqRef = useRef(0);

  useEffect(() => {
    const seq = ++ledgerSeqRef.current;
    if (!romLoaded) {
      setDesktopLedger({
        totalChangedBytes: 0,
        totalClusterCount: 0,
        clusters: [],
        truncated: false,
      });
      return;
    }
    if (romData && originalRomData) return;
    void bridgeGetRomDeltaLedger(12, romData, originalRomData)
      .then((res) => {
        if (seq === ledgerSeqRef.current) setDesktopLedger(res);
      })
      .catch((err) => {
        if (seq === ledgerSeqRef.current) {
          console.warn('Failed to fetch desktop delta ledger:', err);
          setDesktopLedger({
            totalChangedBytes: 0,
            totalClusterCount: 0,
            clusters: [],
            truncated: false,
          });
        }
      });
  }, [romLoaded, romData, originalRomData, romRevision, activeDocId]);

  const deltaLedger = romData && originalRomData ? browserLedger : desktopLedger;

  const [patchStatuses, setPatchStatuses] = useState<PatchStatus[]>([]);
  const [patchBusyId, setPatchBusyId] = useState<string | null>(null);
  const [patchError, setPatchError] = useState<string | null>(null);
  const patchSeqRef = useRef(0);

  useEffect(() => {
    const seq = ++patchSeqRef.current;
    setPatchError(null);
    if (!romLoaded || xdfPatches.length === 0) {
      setPatchStatuses([]);
      return;
    }
    void bridgeInspectXdfPatches(xdfPatches, romData)
      .then((res) => {
        if (seq === patchSeqRef.current) setPatchStatuses(res ?? []);
      })
      .catch((err) => {
        if (seq === patchSeqRef.current) {
          setPatchStatuses([]);
          setPatchError(err instanceof Error ? err.message : String(err));
        }
      });
  }, [romLoaded, romData, romRevision, activeDocId, xdfPatches]);

  const animClass = useDrawerAnimClass(animState, suppressAnimation, 'right');

  return (
  <aside
    data-testid="drawer-inspector"
    style={{ '--kivi-panel-w': `${desktopWidth}px` } as React.CSSProperties}
    className={`absolute inset-y-0 right-0 z-40 flex w-[min(85vw,16rem)] flex-col overflow-hidden rounded-none kivi-panel-surface bg-kiviSurface lg:static lg:inset-y-auto lg:right-auto lg:z-auto lg:w-[var(--kivi-panel-w)] lg:shrink-0 lg:shadow-none lg:border-l lg:border-kiviBorder/60 ${animClass} ${
      collapsePreview ? 'opacity-55' : 'opacity-100'
    } ${isResizing || suppressAnimation ? 'transition-none' : 'transition-opacity duration-150'}`}
  >
    <div
      data-testid="panel-titlebar-inspector"
      className="flex h-9 shrink-0 items-center justify-between gap-2 bg-kiviSurface px-3 text-xs font-semibold uppercase tracking-wider text-kiviSecondary"
    >
      <div className="flex min-w-0 items-center gap-1.5">
        <Info className="h-3.5 w-3.5 shrink-0 text-kiviAccent" />
        <span className="truncate whitespace-nowrap">Inspector</span>
      </div>
      {onClose && (
        <button
          type="button"
          aria-label="Close inspector panel"
          onClick={onClose}
          className="flex h-6 w-6 shrink-0 items-center justify-center rounded text-kiviMuted transition-colors hover:bg-kiviElevated hover:text-kiviInk"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      )}
    </div>

    <div className="flex-1 space-y-3 overflow-y-auto p-3 text-xs">
      <div className="rounded-md border border-kiviBorder/60 bg-kiviBg p-2.5">
        <button
          type="button"
          aria-expanded={openSections.romProject}
          onClick={() => toggleSection('romProject')}
          className="flex w-full items-center justify-between gap-2 text-left text-[11px] font-semibold uppercase tracking-wide text-kiviSecondary hover:text-kiviInk"
        >
          <span className="flex min-w-0 items-center gap-1">
            {openSections.romProject ? (
              <ChevronDown className="h-3.5 w-3.5 shrink-0 text-kiviMuted" />
            ) : (
              <ChevronRight className="h-3.5 w-3.5 shrink-0 text-kiviMuted" />
            )}
            <span className="truncate">ROM Project</span>
          </span>
          <span className="shrink-0 font-sans text-[11px] font-normal normal-case text-kiviMuted tabular-nums">
            {romLoaded ? `${romSize.toLocaleString()} B` : 'Empty'}
          </span>
        </button>
        {openSections.romProject && (
          <div className="mt-2">
            <div className="space-y-1 text-[11px]">
              <div className="flex justify-between gap-2">
                <span className="text-kiviMuted">Document:</span>
                <span className="min-w-0 truncate font-medium text-kiviInk">
                  {romLabel ?? 'None'}
                </span>
              </div>
              <div className="flex justify-between gap-2 tabular-nums">
                <span className="text-kiviMuted">Size:</span>
                <span className="font-sans text-kiviInk">
                  {romLoaded ? `${romSize.toLocaleString()} B` : '-'}
                </span>
              </div>
              {hashes && (
                <div className="flex items-center justify-between gap-2 tabular-nums">
                  <span className="shrink-0 text-kiviMuted">SHA-256:</span>
                  <div className="flex min-w-0 items-center gap-1">
                    <span className="truncate select-text font-mono text-[11px] text-kiviSecondary" title={hashes.sha256}>
                      {hashes.sha256.slice(0, 12)}...
                    </span>
                    <button
                      type="button"
                      aria-label="Copy ROM SHA-256"
                      onClick={() => handleCopyValue('rom_sha', hashes.sha256)}
                      className="flex h-5 w-5 shrink-0 items-center justify-center rounded border border-kiviBorder/70 bg-kiviSurface text-kiviMuted hover:border-kiviBorderStrong hover:text-kiviInk"
                    >
                      {copiedTag === 'rom_sha' ? (
                        <Check className="h-3 w-3 text-kiviGreen" />
                      ) : (
                        <Copy className="h-3 w-3" />
                      )}
                    </button>
                  </div>
                </div>
              )}
              {undoStatus && (
                <div className="flex justify-between gap-2 tabular-nums">
                  <span className="text-kiviMuted">Undo / Redo:</span>
                  <span className="font-sans text-kiviInk">
                    {undoStatus.undo_count} / {undoStatus.redo_count}
                  </span>
                </div>
              )}
            </div>
            {romLoaded && onOpenMultiRomCompare && (
              <button
                type="button"
                data-testid="btn-multi-rom-compare"
                onClick={onOpenMultiRomCompare}
                className="mt-2 flex w-full items-center justify-center gap-1.5 rounded border border-kiviBorder/70 bg-kiviElevated py-1 text-[11px] font-medium text-kiviInk transition-colors hover:border-kiviAccent"
              >
                <Columns className="h-3 w-3 text-kiviAccent" />
                <span className="truncate">
                  Compare Multi-ROM ({Math.min(4, Math.max(1, romDocuments.length))}/4)
                </span>
              </button>
            )}
          </div>
        )}
      </div>

      <div
        data-testid="inspector-project-versions"
        className="rounded-md border border-kiviBorder/60 bg-kiviBg p-2.5"
      >
        <button
          type="button"
          aria-expanded={openSections.projectVersions}
          onClick={() => toggleSection('projectVersions')}
          className="flex w-full items-center justify-between gap-1 text-left text-[11px] font-semibold uppercase tracking-wide text-kiviSecondary hover:text-kiviInk"
        >
          <span className="flex min-w-0 items-center gap-1">
            {openSections.projectVersions ? (
              <ChevronDown className="h-3.5 w-3.5 shrink-0 text-kiviMuted" />
            ) : (
              <ChevronRight className="h-3.5 w-3.5 shrink-0 text-kiviMuted" />
            )}
            <GitBranch className="h-3 w-3 shrink-0 text-kiviAccent" />
            <span className="truncate">Project Versions</span>
          </span>
          <span className="shrink-0 font-sans text-[11px] text-kiviMuted tabular-nums">
            {projectCommits.length}
          </span>
        </button>

        {openSections.projectVersions && (
          <div className="mt-1.5">
            {romLoaded ? (
              <div className="space-y-2 text-[11px]">
                <form
                  onSubmit={(e) => {
                    e.preventDefault();
                    if (!commitMessage.trim() || commitBusy) return;
                    setCommitBusy(true);
                    void commitProjectSnapshot(commitMessage)
                      .then((res) => {
                        if (res) setCommitMessage('');
                      })
                      .finally(() => setCommitBusy(false));
                  }}
                  className="flex items-center gap-1"
                >
                  <input
                    type="text"
                    data-testid="project-commit-message"
                    value={commitMessage}
                    onChange={(e) => setCommitMessage(e.target.value)}
                    placeholder="Stage 1, Boost Rev..."
                    className="min-w-0 flex-1 rounded border border-kiviBorder bg-kiviSurface px-2 py-1 text-[11px] text-kiviInk placeholder:text-kiviMuted focus-visible:outline-2 focus-visible:outline-kiviAccent"
                  />
                  <button
                    type="submit"
                    data-testid="btn-commit-snapshot"
                    disabled={!commitMessage.trim() || commitBusy}
                    className="shrink-0 rounded bg-kiviAccent px-2 py-1 text-[11px] font-semibold text-kiviAccentFg disabled:opacity-40"
                  >
                    Commit
                  </button>
                </form>

                <div className="max-h-32 space-y-1 overflow-y-auto pr-0.5">
                  <div className="flex items-center justify-between gap-1 rounded border border-kiviBorder/60 bg-kiviSurface px-2 py-1">
                    <span className="min-w-0 truncate font-sans text-[11px] text-kiviSecondary">
                      #0 Original Baseline
                    </span>
                    <button
                      type="button"
                      data-testid="btn-checkout-original"
                      onClick={() => void checkoutProjectSnapshot(0)}
                      className="shrink-0 rounded border border-kiviBorder px-1.5 py-0.5 text-[11px] text-kiviInk hover:border-kiviAccent"
                    >
                      Checkout
                    </button>
                  </div>
                  {projectCommits.map((commit) => (
                    <div
                      key={commit.id}
                      className="flex items-center justify-between gap-1 rounded border border-kiviBorder/60 bg-kiviSurface px-2 py-1"
                    >
                      <div className="min-w-0 flex-1">
                        <div className="truncate font-medium text-kiviInk">
                          #{commit.id} {commit.message}
                        </div>
                        <div className="font-sans text-[11px] text-kiviMuted tabular-nums">
                          {commit.delta_count} byte delta(s)
                        </div>
                      </div>
                      <button
                        type="button"
                        data-testid={`btn-checkout-commit-${commit.id}`}
                        onClick={() => void checkoutProjectSnapshot(commit.id)}
                        className="shrink-0 rounded border border-kiviBorder px-1.5 py-0.5 text-[11px] text-kiviAccent hover:border-kiviAccent"
                      >
                        Checkout
                      </button>
                    </div>
                  ))}
                </div>
              </div>
            ) : (
              <p className="text-[11px] text-kiviMuted">
                Load a ROM to record named calibration snapshots.
              </p>
            )}

            {(onExportKiviProject || onImportKiviProject) && (
              <div className="mt-2 grid grid-cols-1 gap-1.5 border-t border-kiviBorder/60 pt-2 sm:grid-cols-2">
                {onExportKiviProject && (
                  <button
                    type="button"
                    data-testid="btn-export-kiviproj"
                    disabled={!romLoaded}
                    onClick={onExportKiviProject}
                    className="flex min-w-0 items-center justify-center gap-1 rounded border border-kiviBorder bg-kiviSurface px-1.5 py-1 text-[11px] text-kiviInk hover:border-kiviAccent disabled:opacity-40"
                  >
                    <Save className="h-3 w-3 shrink-0 text-kiviAccent" />
                    <span className="truncate">Save .kiviproj</span>
                  </button>
                )}
                {onImportKiviProject && (
                  <button
                    type="button"
                    data-testid="btn-import-kiviproj"
                    onClick={onImportKiviProject}
                    className="flex min-w-0 items-center justify-center gap-1 rounded border border-kiviBorder bg-kiviSurface px-1.5 py-1 text-[11px] text-kiviInk hover:border-kiviAccent"
                  >
                    <FolderOpen className="h-3 w-3 shrink-0 text-kiviAccent" />
                    <span className="truncate">Load .kiviproj</span>
                  </button>
                )}
              </div>
            )}
            <InspectorSavepointsSection
              romLoaded={romLoaded}
              romLabel={romLabel}
              activeDocId={activeDocId}
              romRevision={romRevision}
            />
          </div>
        )}
      </div>

      <div className="rounded-md border border-kiviBorder/60 bg-kiviBg p-2.5">
        <button
          type="button"
          aria-expanded={openSections.waveformSelection}
          onClick={() => toggleSection('waveformSelection')}
          className="flex w-full items-center justify-between gap-1 text-left text-[11px] font-semibold uppercase tracking-wide text-kiviSecondary hover:text-kiviInk"
        >
          <span className="flex min-w-0 items-center gap-1">
            {openSections.waveformSelection ? (
              <ChevronDown className="h-3.5 w-3.5 shrink-0 text-kiviMuted" />
            ) : (
              <ChevronRight className="h-3.5 w-3.5 shrink-0 text-kiviMuted" />
            )}
            <Crosshair className="h-3 w-3 shrink-0 text-kiviAccent" />
            <span className="truncate">Waveform Selection</span>
          </span>
          <span className="shrink-0 font-sans text-[11px] font-normal normal-case text-kiviMuted tabular-nums">
            {selectedRange ? `${selectedRange.end - selectedRange.start} B` : 'None'}
          </span>
        </button>
        {openSections.waveformSelection && (
          <div className="mt-1.5">
            {selectedRange ? (
              <div className="space-y-1 font-sans text-[11px] tabular-nums">
                <div className="flex justify-between">
                  <span className="text-kiviMuted">Start:</span>
                  <span className="select-text font-mono text-kiviAccent">
                    0x{selectedRange.start.toString(16).toUpperCase()}
                  </span>
                </div>
                <div className="flex justify-between">
                  <span className="text-kiviMuted">End:</span>
                  <span className="select-text font-mono text-kiviAccent">
                    0x{selectedRange.end.toString(16).toUpperCase()}
                  </span>
                </div>
                <div className="flex justify-between">
                  <span className="text-kiviMuted">Bytes:</span>
                  <span className="text-kiviInk">{selectedRange.end - selectedRange.start}</span>
                </div>
                <div className="flex justify-between">
                  <span className="text-kiviMuted">Pitch:</span>
                  <span className="text-kiviInk">{waveformPitch}</span>
                </div>
                <button
                  type="button"
                  onClick={onExtractMap}
                  className="mt-2 w-full rounded border border-kiviAccent/40 bg-kiviAccent/15 py-1 text-[11px] font-semibold text-kiviAccent transition-colors hover:bg-kiviAccent/25"
                >
                  Extract to Table Map
                </button>
              </div>
            ) : (
              <p className="text-[11px] text-kiviMuted">
                Drag across the 2D waveform to mark a map block.
              </p>
            )}
          </div>
        )}
      </div>

      <div className="rounded-md border border-kiviBorder/60 bg-kiviBg p-2.5">
        <button
          type="button"
          aria-expanded={openSections.checksumHealth}
          onClick={() => toggleSection('checksumHealth')}
          className="flex w-full items-center justify-between gap-1 text-left text-[11px] font-semibold uppercase tracking-wide text-kiviSecondary hover:text-kiviInk"
        >
          <span className="flex min-w-0 items-center gap-1">
            {openSections.checksumHealth ? (
              <ChevronDown className="h-3.5 w-3.5 shrink-0 text-kiviMuted" />
            ) : (
              <ChevronRight className="h-3.5 w-3.5 shrink-0 text-kiviMuted" />
            )}
            {checksumStatus === 'valid' && checksumCoverage === 'full' ? (
              <ShieldCheck className="h-3.5 w-3.5 shrink-0 text-kiviGreen" />
            ) : (
              <ShieldAlert className="h-3.5 w-3.5 shrink-0 text-kiviWarn" />
            )}
            <span className="truncate">Checksum Health</span>
          </span>
          <span
            className={`shrink-0 font-sans text-[11px] font-semibold uppercase ${
              checksumStatus === 'valid'
                ? checksumCoverage === 'partial' || checksumCoverage === 'experimental'
                  ? 'text-kiviWarn'
                  : 'text-kiviGreen'
                : checksumStatus === 'invalid'
                  ? 'text-kiviRed'
                  : 'text-kiviMuted'
            }`}
          >
            {checksumStatus ? checksumStatus.toUpperCase() : 'UNCHECKED'}
          </span>
        </button>
        {openSections.checksumHealth && (
          <div className="mt-1.5 space-y-1 text-[11px]">
            <div className="flex items-center justify-between gap-2">
              <span className="text-kiviMuted">Algorithm:</span>
              <span className="min-w-0 truncate font-sans text-[11px] text-kiviInk">
                {checksumAlgorithmName ?? 'Auto'}
              </span>
            </div>
            <div className="flex items-center justify-between gap-2">
              <span className="text-kiviMuted">Coverage:</span>
              <span
                className={`min-w-0 truncate font-sans text-[11px] font-semibold uppercase ${
                  checksumCoverage === 'full'
                    ? 'text-kiviGreen'
                    : checksumCoverage === 'partial' || checksumCoverage === 'experimental'
                      ? 'text-kiviWarn'
                      : 'text-kiviMuted'
                }`}
              >
                {checksumCoverage}
                {flasherMayBeRequired ? ' (Flasher CS)' : ''}
              </span>
            </div>
            <div className="flex items-center justify-between">
              <span className="text-kiviMuted">Status:</span>
              <span
                className={`font-semibold ${
                  checksumStatus === 'valid'
                    ? checksumCoverage === 'partial' || checksumCoverage === 'experimental'
                      ? 'text-kiviWarn'
                      : 'text-kiviGreen'
                    : checksumStatus === 'invalid'
                      ? 'text-kiviRed'
                      : 'text-kiviMuted'
                }`}
              >
                {checksumStatus ? checksumStatus.toUpperCase() : 'UNCHECKED'}
              </span>
            </div>
            {checksumNotice && (
              <p className="break-words text-[11px] leading-snug text-kiviMuted">{checksumNotice}</p>
            )}
            {romLoaded && (
              <button
                type="button"
                onClick={onFixChecksum}
                className="mt-1.5 w-full rounded border border-kiviBorder/70 bg-kiviElevated py-1 text-[11px] text-kiviInk transition-colors hover:border-kiviAccent"
              >
                Recalculate &amp; Repair
              </button>
            )}
            {compatibilityReport && (
              <div className="mt-2 flex flex-wrap items-center justify-between gap-1.5 border-t border-kiviBorder/60 pt-2">
                <span className="text-[11px] text-kiviMuted">Definition Gate:</span>
                <CompatibilityGradeBadge grade={compatibilityReport.grade} />
              </div>
            )}
          </div>
        )}
      </div>

      {xdfPatches.length > 0 && (
        <div
          data-testid="inspector-xdf-patches"
          className="rounded-md border border-kiviBorder/60 bg-kiviBg p-2.5"
        >
          <button
            type="button"
            aria-expanded={openSections.xdfPatches}
            onClick={() => toggleSection('xdfPatches')}
            className="flex w-full items-center justify-between gap-1 text-left text-[11px] font-semibold uppercase tracking-wide text-kiviSecondary hover:text-kiviInk"
          >
            <span className="flex min-w-0 items-center gap-1">
              {openSections.xdfPatches ? (
                <ChevronDown className="h-3.5 w-3.5 shrink-0 text-kiviMuted" />
              ) : (
                <ChevronRight className="h-3.5 w-3.5 shrink-0 text-kiviMuted" />
              )}
              <Wrench className="h-3.5 w-3.5 shrink-0 text-kiviAccent" />
              <span className="truncate">XDF Patches</span>
            </span>
            <span className="shrink-0 font-sans text-[11px] text-kiviMuted tabular-nums">
              {xdfPatches.length}
            </span>
          </button>
          {openSections.xdfPatches && (
            <div className="mt-1.5">
              {patchError && (
                <p className="mb-1.5 break-words text-[11px] leading-snug text-kiviRed">{patchError}</p>
              )}
              <div className="max-h-40 space-y-1.5 overflow-y-auto pr-0.5 text-[11px]">
                {xdfPatches.map((patch, idx) => {
                  const st = patchStatuses[idx];
                  const badge =
                    st === 'Applied'
                      ? { label: 'Applied', cls: 'border-kiviGreen/40 bg-kiviGreen/10 text-kiviGreen' }
                      : st === 'Original'
                        ? { label: 'Stock', cls: 'border-kiviBorder text-kiviMuted' }
                        : st && typeof st === 'object' && 'Conflict' in st
                          ? { label: 'Conflict', cls: 'border-kiviWarn/40 bg-kiviWarn/10 text-kiviWarn' }
                          : st && typeof st === 'object' && 'OutOfBounds' in st
                            ? { label: 'OOB', cls: 'border-kiviRed/40 bg-kiviRed/10 text-kiviRed' }
                            : { label: '...', cls: 'border-kiviBorder text-kiviMuted' };
                  return (
                    <div
                      key={patch.id || idx}
                      className="rounded border border-kiviBorder/60 bg-kiviSurface p-1.5"
                    >
                      <div className="mb-1 flex items-center justify-between gap-1.5">
                        <span className="min-w-0 truncate font-medium text-kiviInk" title={patch.description || patch.name}>
                          {patch.name}
                        </span>
                        <span className={`shrink-0 rounded border px-1 py-0.5 font-sans text-[11px] ${badge.cls}`}>
                          {badge.label}
                        </span>
                      </div>
                      <div className="flex gap-1">
                        <button
                          type="button"
                          disabled={!romLoaded || patchBusyId !== null}
                          onClick={() => {
                            setPatchBusyId(patch.id);
                            setPatchError(null);
                            void applyWorkspaceXdfPatch(patch, false)
                              .catch((err) => setPatchError(err instanceof Error ? err.message : String(err)))
                              .finally(() => setPatchBusyId(null));
                          }}
                          className="flex-1 rounded border border-kiviGreen/40 bg-kiviGreen/10 py-0.5 text-kiviGreen transition-colors hover:bg-kiviGreen/20 disabled:opacity-40"
                        >
                          Apply
                        </button>
                        <button
                          type="button"
                          disabled={!romLoaded || patchBusyId !== null}
                          onClick={() => {
                            setPatchBusyId(patch.id);
                            setPatchError(null);
                            void applyWorkspaceXdfPatch(patch, true)
                              .catch((err) => setPatchError(err instanceof Error ? err.message : String(err)))
                              .finally(() => setPatchBusyId(null));
                          }}
                          className="flex-1 rounded border border-kiviBorder/70 bg-kiviElevated py-0.5 text-kiviSecondary transition-colors hover:text-kiviInk disabled:opacity-40"
                        >
                          Revert
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          )}
        </div>
      )}

      <div
        data-testid="inspector-delta-ledger"
        className="rounded-md border border-kiviBorder/60 bg-kiviBg p-2.5"
      >
        <button
          type="button"
          aria-expanded={openSections.deltaLedger}
          onClick={() => toggleSection('deltaLedger')}
          className="flex w-full items-center justify-between gap-2 text-left"
        >
          <span className="flex min-w-0 items-center gap-1 text-[11px] font-semibold uppercase tracking-wide text-kiviSecondary">
            {openSections.deltaLedger ? (
              <ChevronDown className="h-3.5 w-3.5 shrink-0 text-kiviMuted" />
            ) : (
              <ChevronRight className="h-3.5 w-3.5 shrink-0 text-kiviMuted" />
            )}
            <GitCommit className="h-3.5 w-3.5 shrink-0 text-kiviAccent" />
            <span className="truncate">Change Ledger</span>
          </span>
          <span
            className={`shrink-0 font-sans text-[11px] font-semibold tabular-nums ${
              deltaLedger.totalChangedBytes > 0 ? 'text-kiviGreen' : 'text-kiviMuted'
            }`}
          >
            {romLoaded ? `${deltaLedger.totalChangedBytes} B` : '--'}
          </span>
        </button>

        {openSections.deltaLedger && (
          <div className="mt-1.5">
            {!romLoaded ? (
              <p className="text-[11px] text-kiviMuted">Load a ROM to track edits vs original baseline.</p>
            ) : deltaLedger.totalChangedBytes === 0 ? (
              <p className="text-[11px] text-kiviMuted">Matches Stock baseline (0 B modified).</p>
            ) : (
              <div className="space-y-1">
                <p className="text-[11px] text-kiviSecondary tabular-nums">
                  {deltaLedger.totalClusterCount} modified region(s) vs original:
                </p>
                <div className="max-h-36 space-y-1 overflow-y-auto pr-0.5 font-sans text-[11px] tabular-nums">
                  {deltaLedger.clusters.map((cluster) => (
                    <button
                      key={cluster.start}
                      type="button"
                      onClick={() => onViewInHex?.(cluster.start)}
                      disabled={!onViewInHex}
                      title="Jump to modified offset in Hex viewer"
                      className="flex w-full items-center justify-between gap-1.5 rounded border border-kiviBorder bg-kiviSurface px-2 py-1 text-left transition-colors hover:border-kiviBorderStrong hover:bg-kiviElevated"
                    >
                      <span className="min-w-0 truncate text-kiviAccent">
                        0x{cluster.start.toString(16).toUpperCase().padStart(4, '0')}
                        {cluster.end > cluster.start
                          ? `..0x${cluster.end.toString(16).toUpperCase().padStart(4, '0')}`
                          : ''}
                      </span>
                      <span className="shrink-0 text-kiviGreen">
                        {cluster.changedBytes}B ({cluster.firstOld.toString(16).toUpperCase().padStart(2, '0')}
                        &rarr;
                        {cluster.firstNew.toString(16).toUpperCase().padStart(2, '0')})
                      </span>
                    </button>
                  ))}
                </div>
                {deltaLedger.truncated && (
                  <p className="text-[11px] text-kiviMuted">Showing first 12 modified regions.</p>
                )}
              </div>
            )}
          </div>
        )}
      </div>

      {selectedMap && (
        <div className="rounded-md border border-kiviBorder/60 bg-kiviBg p-2.5">
          <button
            type="button"
            aria-expanded={openSections.selectedMap}
            onClick={() => toggleSection('selectedMap')}
            className="flex w-full flex-wrap items-center justify-between gap-1.5 text-left"
          >
            <span className="flex min-w-0 items-center gap-1 text-[11px] font-semibold uppercase tracking-wide text-kiviSecondary">
              {openSections.selectedMap ? (
                <ChevronDown className="h-3.5 w-3.5 shrink-0 text-kiviMuted" />
              ) : (
                <ChevronRight className="h-3.5 w-3.5 shrink-0 text-kiviMuted" />
              )}
              <span className="truncate">Selected Map</span>
            </span>
            {selectedMapConfirmation ? (
              <MapConfirmationBadge outcome={selectedMapConfirmation.outcome} compact />
            ) : (
              selectedMapStatus && (
                <span
                  className={`shrink-0 rounded border px-1.5 py-0.5 text-[11px] font-medium ${selectedMapStatus.badgeClasses}`}
                >
                  {selectedMapStatus.label}
                </span>
              )
            )}
          </button>

          {openSections.selectedMap && (
            <div className="mt-2">
              <div className="space-y-1 font-sans text-[11px] tabular-nums">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-kiviMuted">Offset:</span>
                  <div className="flex items-center gap-1">
                    <span className="select-text font-mono text-kiviInk">
                      0x{selectedMap.address.toString(16).toUpperCase()}
                    </span>
                    <button
                      type="button"
                      aria-label="Copy map offset"
                      onClick={() =>
                        handleCopyValue(
                          'map_offset',
                          `0x${selectedMap.address.toString(16).toUpperCase()}`
                        )
                      }
                      className="flex h-5 w-5 shrink-0 items-center justify-center rounded border border-kiviBorder/70 bg-kiviSurface text-kiviMuted hover:border-kiviBorderStrong hover:text-kiviInk"
                    >
                      {copiedTag === 'map_offset' ? (
                        <Check className="h-3 w-3 text-kiviGreen" />
                      ) : (
                        <Copy className="h-3 w-3" />
                      )}
                    </button>
                  </div>
                </div>
                <div className="flex justify-between">
                  <span className="text-kiviMuted">Dims:</span>
                  <span className="text-kiviInk">
                    {selectedMap.rows} &times; {selectedMap.cols}
                  </span>
                </div>
                <div className="flex justify-between">
                  <span className="text-kiviMuted">Format:</span>
                  <span className="text-kiviInk">
                    {selectedMap.dtype.toUpperCase()} / {selectedMap.endian}
                  </span>
                </div>
                <div className="flex justify-between gap-2">
                  <span className="text-kiviMuted">Scaling:</span>
                  <span className="min-w-0 truncate select-text text-kiviInk">
                    {selectedMap.scaling.equation || 'X'}
                  </span>
                </div>
                {(selectedMap.da_link_id ||
                  selectedMap.x_axis?.da_link_id ||
                  selectedMap.y_axis?.da_link_id) && (
                  <div className="flex justify-between gap-2">
                    <span className="text-kiviMuted">DA Link:</span>
                    <span className="min-w-0 truncate select-text text-kiviAccent" data-testid="inspector-da-link">
                      {selectedMap.da_link_id ??
                        selectedMap.x_axis?.da_link_id ??
                        selectedMap.y_axis?.da_link_id}
                    </span>
                  </div>
                )}
              </div>

              <div
                data-testid="inspector-sources-conflicts"
                className="mt-2.5 space-y-1.5 border-t border-kiviBorder pt-2 text-[11px]"
              >
                <button
                  type="button"
                  aria-expanded={openSections.sourcesConflicts}
                  onClick={() => toggleSection('sourcesConflicts')}
                  className="flex w-full items-center justify-between gap-1 text-left font-semibold uppercase tracking-wide text-kiviSecondary hover:text-kiviInk"
                >
                  <span className="flex min-w-0 items-center gap-1">
                    {openSections.sourcesConflicts ? (
                      <ChevronDown className="h-3.5 w-3.5 shrink-0 text-kiviMuted" />
                    ) : (
                      <ChevronRight className="h-3.5 w-3.5 shrink-0 text-kiviMuted" />
                    )}
                    <span className="truncate">Sources &amp; Conflicts</span>
                  </span>
                  <span className="shrink-0 font-sans text-[11px] font-medium normal-case text-kiviMuted tabular-nums">
                    {hasUnresolvedMapConflict(selectedMap)
                      ? `${unresolvedConflicts.length} conflict`
                      : `${selectedMap.source_records?.length ?? 0} src`}
                  </span>
                </button>

                {openSections.sourcesConflicts && (
                  <div className="space-y-1.5">
                    {selectedMap.canonical_key && (
                      <div className="flex items-center justify-between gap-1.5 rounded border border-kiviBorder/60 bg-kiviSurface px-2 py-1">
                        <div className="min-w-0 flex-1">
                          <div className="text-[11px] text-kiviMuted">Canonical Key</div>
                          <code
                            className="block truncate select-text text-[11px] text-kiviInk"
                            title={selectedMap.canonical_key}
                          >
                            {selectedMap.canonical_key}
                          </code>
                        </div>
                        <button
                          type="button"
                          aria-label="Copy canonical key"
                          onClick={() =>
                            handleCopyValue('canonical_key', selectedMap.canonical_key ?? '')
                          }
                          className="flex h-6 w-6 shrink-0 items-center justify-center rounded border border-kiviBorder/70 bg-kiviBg text-kiviMuted hover:border-kiviAccent hover:text-kiviInk"
                        >
                          {copiedTag === 'canonical_key' ? (
                            <Check className="h-3 w-3 text-kiviGreen" />
                          ) : (
                            <Copy className="h-3 w-3" />
                          )}
                        </button>
                      </div>
                    )}

                    {(selectedMap.verification_stamp || selectedMapStatus) && (
                      <div className="space-y-1 rounded border border-kiviBorder/60 bg-kiviSurface px-2 py-1.5">
                        <div className="flex flex-wrap items-center justify-between gap-1">
                          <span className="text-kiviMuted">Check Status</span>
                          {selectedMapStatus && (
                            <span
                              className={`rounded border px-1.5 py-0.5 text-[11px] font-medium ${selectedMapStatus.badgeClasses}`}
                            >
                              {selectedMapStatus.label}
                            </span>
                          )}
                        </div>
                        {selectedMap.verification_stamp && (
                          <div className="space-y-0.5 text-[11px] text-kiviSecondary">
                            <div className="tabular-nums">
                              Rev ROM {selectedMap.verification_stamp.rom_revision} / Maps{' '}
                              {selectedMap.verification_stamp.maps_revision}
                            </div>
                            {selectedMap.verification_stamp.stale &&
                              (selectedMap.verification_stamp.stale_reasons ?? []).length > 0 && (
                                <div className="break-words text-kiviWarn">
                                  Stale:{' '}
                                  {(selectedMap.verification_stamp.stale_reasons ?? []).join(', ')}
                                </div>
                              )}
                            {(selectedMap.verification_stamp.invalidated_dimensions ?? []).length >
                              0 && (
                              <div className="break-words text-kiviMuted">
                                Invalidated:{' '}
                                {(selectedMap.verification_stamp.invalidated_dimensions ?? []).join(
                                  ', '
                                )}
                              </div>
                            )}
                          </div>
                        )}
                        {romLoaded && (
                          <button
                            type="button"
                            data-testid="btn-reverify-workspace"
                            disabled={reverifyBusy}
                            onClick={() => {
                              setReverifyBusy(true);
                              void verifyWorkspaceDefinitions().finally(() => setReverifyBusy(false));
                            }}
                            className="inline-flex w-full items-center justify-center gap-1 rounded border border-kiviBorder bg-kiviBg py-1 text-[11px] font-medium text-kiviInk hover:border-kiviBorderStrong hover:bg-kiviElevated disabled:opacity-50"
                          >
                            <RefreshCw className={`h-3 w-3 ${reverifyBusy ? 'animate-spin' : ''}`} />
                            <span>{reverifyBusy ? 'Re-verifying...' : 'Re-verify Workspace'}</span>
                          </button>
                        )}
                      </div>
                    )}

                    {(selectedMap.source_records ?? []).length > 0 && (
                      <div className="space-y-1">
                        <div className="text-[11px] font-medium text-kiviSecondary">
                          Attached Sources ({selectedMap.source_records?.length ?? 0})
                        </div>
                        <div className="space-y-1">
                          {(selectedMap.source_records ?? []).map((srcRec) => (
                            <div
                              key={`${srcRec.source_id}-${srcRec.original_id}`}
                              className={`rounded border px-2 py-1 text-[11px] ${
                                srcRec.is_active
                                  ? 'border-kiviAccent/30 bg-kiviAccent/10'
                                  : 'border-kiviBorder/60 bg-kiviSurface'
                              }`}
                            >
                              <div className="flex flex-wrap items-center justify-between gap-1">
                                <div className="flex min-w-0 items-center gap-1">
                                  <span className="shrink-0 rounded border border-kiviBorder bg-kiviBg px-1 py-0.5 font-semibold text-kiviInk">
                                    {formatSourceFormatTag(srcRec.source_format)}
                                  </span>
                                  <span className="min-w-0 truncate font-medium text-kiviInk" title={srcRec.source_name}>
                                    {srcRec.source_name}
                                  </span>
                                </div>
                                {srcRec.is_active && (
                                  <span className="shrink-0 rounded bg-kiviAccent/20 px-1.5 py-0.5 font-semibold text-kiviAccent">
                                    Active
                                  </span>
                                )}
                              </div>
                              <div className="mt-0.5 truncate text-kiviSecondary" title={srcRec.original_name}>
                                {srcRec.original_name}
                              </div>
                              <div className="flex flex-wrap gap-x-2 text-kiviMuted tabular-nums">
                                <span className="select-text font-mono">
                                  0x{srcRec.address.toString(16).toUpperCase()}
                                </span>
                                <span className="truncate">{srcRec.equation || 'X'}</span>
                                {srcRec.unit && <span>[{srcRec.unit}]</span>}
                              </div>
                            </div>
                          ))}
                        </div>
                      </div>
                    )}

                    {conflictError && (
                      <p className="break-words rounded border border-kiviRed/40 bg-kiviRed/10 px-2 py-1 text-[11px] text-kiviRed">
                        {conflictError}
                      </p>
                    )}

                    {unresolvedConflicts.length > 0 && (
                      <div className="space-y-1.5">
                        {unresolvedConflicts.map((conflict) => {
                          const busy = resolvingConflictId === conflict.conflict_id;
                          const activeSourceId =
                            selectedMap.source_records?.find((r) => r.is_active)?.source_id ??
                            selectedMap.source_records?.[0]?.source_id ??
                            '';
                          return (
                            <div
                              key={conflict.conflict_id}
                              data-testid={`conflict-card-${conflict.other_source_id}`}
                              className="space-y-1.5 rounded border border-kiviRed/50 bg-kiviRed/10 p-2 text-[11px]"
                            >
                              <div className="font-semibold text-kiviInk break-words">
                                Conflict: {formatSourceFormatTag(conflict.other_source_format)} ({conflict.other_source_name})
                              </div>
                              {conflict.reason && (
                                <div className="break-words text-kiviSecondary">{conflict.reason}</div>
                              )}
                              {(conflict.field_diffs ?? []).length > 0 && (
                                <ul className="space-y-0.5 rounded border border-kiviBorder/60 bg-kiviSurface px-2 py-1 text-[11px]">
                                  {(conflict.field_diffs ?? []).map((diff) => (
                                    <li key={diff.field} className="break-words text-kiviSecondary">
                                      <span className="font-medium text-kiviInk">{diff.field}:</span>{' '}
                                      {diff.active_value} vs {diff.other_value}
                                    </li>
                                  ))}
                                </ul>
                              )}
                              <div className="flex flex-wrap gap-1">
                                <button
                                  type="button"
                                  data-testid={`btn-resolve-conflict-use-${conflict.other_source_id}`}
                                  disabled={busy || resolvingConflictId !== null}
                                  title={`Activate ${conflict.other_source_name} as primary definition`}
                                  onClick={() => {
                                    setResolvingConflictId(conflict.conflict_id);
                                    setConflictError(null);
                                    void resolveMapConflict(
                                      selectedMap.id,
                                      conflict.other_source_id,
                                      false
                                    )
                                      .catch((err) =>
                                        setConflictError(err instanceof Error ? err.message : String(err))
                                      )
                                      .finally(() => setResolvingConflictId(null));
                                  }}
                                  className="min-w-0 max-w-full flex-1 truncate rounded border border-kiviAccent/30 bg-kiviAccent/12 px-2 py-1 text-[11px] font-semibold text-kiviAccent hover:bg-kiviAccent/20 disabled:opacity-40"
                                >
                                  Use {conflict.other_source_name}
                                </button>
                                <button
                                  type="button"
                                  data-testid={`btn-resolve-conflict-keep-${conflict.other_source_id}`}
                                  disabled={!activeSourceId || busy || resolvingConflictId !== null}
                                  title="Keep current active source and mark conflict reviewed"
                                  onClick={() => {
                                    if (!activeSourceId) return;
                                    setResolvingConflictId(conflict.conflict_id);
                                    setConflictError(null);
                                    void resolveMapConflict(
                                      selectedMap.id,
                                      activeSourceId,
                                      true
                                    )
                                      .catch((err) =>
                                        setConflictError(err instanceof Error ? err.message : String(err))
                                      )
                                      .finally(() => setResolvingConflictId(null));
                                  }}
                                  className="min-w-0 max-w-full flex-1 truncate rounded border border-kiviBorder bg-kiviSurface px-2 py-1 text-[11px] text-kiviInk hover:border-kiviBorderStrong hover:bg-kiviElevated disabled:opacity-40"
                                >
                                  Keep Current
                                </button>
                              </div>
                            </div>
                          );
                        })}
                      </div>
                    )}
                  </div>
                )}
              </div>

              <div
                data-testid="inspector-coupled-maps"
                className="mt-2.5 space-y-1.5 border-t border-kiviBorder pt-2"
              >
                <div className="flex items-center justify-between text-[11px] font-semibold uppercase tracking-wide text-kiviSecondary">
                  <span className="flex items-center gap-1">
                    <Link2 className="h-3 w-3 shrink-0 text-kiviAccent" />
                    <span className="truncate">Parallel / Coupled Maps</span>
                  </span>
                  <span className="font-sans text-kiviMuted tabular-nums">
                    {linkedSlaves.length}
                  </span>
                </div>

                {incomingMasters.length > 0 && (
                  <p className="text-[11px] text-kiviMuted">
                    Follows {incomingMasters.length} master map link(s).
                  </p>
                )}

                {linkedSlaves.length > 0 && (
                  <div className="space-y-1">
                    {linkedSlaves.map(({ link, target }) => (
                      <div
                        key={link.id}
                        className="flex items-center justify-between gap-1 rounded border border-kiviBorder/60 bg-kiviSurface px-2 py-1 text-[11px]"
                      >
                        <span className="min-w-0 flex-1 truncate font-medium text-kiviInk">
                          {target.name}
                        </span>
                        <span className="shrink-0 rounded bg-kiviAccent/15 px-1 py-0.5 font-sans text-[11px] uppercase text-kiviAccent">
                          {link.mode}
                        </span>
                        <button
                          type="button"
                          aria-label={`Unlink ${target.name}`}
                          onClick={() => removeCoupledLink(link.id)}
                          className="shrink-0 text-kiviMuted hover:text-kiviRed"
                        >
                          <Trash2 className="h-3 w-3" />
                        </button>
                      </div>
                    ))}
                  </div>
                )}

                {eligibleSlaves.length > 0 ? (
                  <div className="flex flex-col gap-1">
                    <div className="flex items-center gap-1">
                      <select
                        aria-label="Coupled target map"
                        data-testid="select-coupled-slave"
                        value={selectedSlaveId}
                        onChange={(e) => setSelectedSlaveId(e.target.value)}
                        className="min-w-0 flex-1 rounded border border-kiviBorder bg-kiviSurface px-1.5 py-1 text-[11px] text-kiviInk"
                      >
                        {eligibleSlaves.map((cand) => (
                          <option key={cand.id} value={cand.id}>
                            {cand.name}
                          </option>
                        ))}
                      </select>
                      <select
                        aria-label="Coupling mode"
                        data-testid="select-coupled-mode"
                        value={selectedCouplingMode}
                        onChange={(e) => setSelectedCouplingMode(e.target.value as CouplingMode)}
                        className="shrink-0 rounded border border-kiviBorder bg-kiviSurface px-1 py-1 text-[11px] text-kiviInk"
                      >
                        <option value="absolute">Absolute</option>
                        <option value="delta">Delta</option>
                        <option value="percent">Percent</option>
                      </select>
                    </div>
                    <button
                      type="button"
                      data-testid="btn-add-coupled-link"
                      disabled={!selectedSlaveId}
                      onClick={() => {
                        if (selectedSlaveId) {
                          addCoupledLink(selectedMap.id, selectedSlaveId, selectedCouplingMode);
                        }
                      }}
                      className="w-full rounded border border-kiviBorder bg-kiviElevated py-1 text-[11px] font-medium text-kiviInk hover:border-kiviBorderStrong disabled:opacity-40"
                    >
                      Link Parallel Map
                    </button>
                  </div>
                ) : (
                  <p className="text-[11px] text-kiviMuted">
                    No other {selectedMap.rows}x{selectedMap.cols} maps available to link.
                  </p>
                )}
              </div>

              <InspectorMapAnnotationSection
                activeDocId={activeDocId}
                mapId={selectedMap.id}
                mapName={selectedMap.name}
              />

              <div className="mt-2.5 grid grid-cols-1 gap-1.5 border-t border-kiviBorder pt-2">
                {(selectedMapConfirmation || compatibilityReport) && (
                  <button
                    type="button"
                    data-testid="btn-inspector-provenance"
                    aria-expanded={showInspectorProvenance}
                    onClick={() => setShowInspectorProvenance(true)}
                    className="flex cursor-pointer items-center justify-center gap-1 rounded border border-kiviAccent/30 bg-kiviAccent/10 py-1 text-[11px] font-medium text-kiviAccent hover:bg-kiviAccent/18 focus-visible:outline-2 focus-visible:outline-kiviAccent"
                  >
                    <Info className="h-3 w-3" />
                    <span className="truncate">Inspect Map Provenance</span>
                  </button>
                )}
                {onEditMapProperties && (
                  <button
                    type="button"
                    onClick={() => onEditMapProperties(selectedMap)}
                    className="flex items-center justify-center gap-1 rounded border border-kiviBorder/70 bg-kiviElevated py-1 text-[11px] text-kiviInk hover:border-kiviBorderStrong"
                  >
                    <Pencil className="h-3 w-3 text-kiviAccent" />
                    <span className="truncate">Edit Map Properties</span>
                  </button>
                )}
                {onViewInHex && (
                  <button
                    type="button"
                    onClick={() => onViewInHex(selectedMap.address)}
                    className="flex items-center justify-center gap-1 rounded border border-kiviBorder/70 bg-kiviElevated py-1 text-[11px] text-kiviInk hover:border-kiviBorderStrong"
                  >
                    <Binary className="h-3 w-3 text-kiviAccent" />
                    <span className="truncate">View in Hex</span>
                  </button>
                )}
                {onRevertMapToOriginal && (
                  <button
                    type="button"
                    onClick={onRevertMapToOriginal}
                    className="flex items-center justify-center gap-1 rounded border border-kiviWarn/30 bg-kiviWarn/10 py-1 text-[11px] text-kiviWarn hover:bg-kiviWarn/18"
                  >
                    <RotateCcw className="h-3 w-3" />
                    <span className="truncate">Revert Map to Stock</span>
                  </button>
                )}
              </div>
            </div>
          )}
        </div>
      )}
      {selectedMap && showInspectorProvenance && (
        <EvidenceProvenanceDrawer
          asModal
          title={`Map Provenance: ${selectedMap.name}`}
          subtitle={`0x${selectedMap.address.toString(16).toUpperCase()} (${selectedMap.rows}x${selectedMap.cols})`}
          compatibilityReport={compatibilityReport}
          mapReport={selectedMapConfirmation}
          executionMode={executionMode}
          onClose={() => setShowInspectorProvenance(false)}
        />
      )}
    </div>
  </aside>
  );
});
InspectorSidebar.displayName = 'InspectorSidebar';
