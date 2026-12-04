import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  Binary,
  Columns,
  Crosshair,
  FolderOpen,
  GitBranch,
  GitCommit,
  Info,
  Link2,
  Pencil,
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
import type { RightDockAnimState } from './rightDockModel';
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

export const InspectorSidebar: React.FC<InspectorSidebarProps> = ({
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

  const [commitMessage, setCommitMessage] = useState('');
  const [commitBusy, setCommitBusy] = useState(false);
  const [selectedSlaveId, setSelectedSlaveId] = useState('');
  const [selectedCouplingMode, setSelectedCouplingMode] = useState<CouplingMode>('delta');
  const [showInspectorProvenance, setShowInspectorProvenance] = useState(false);

  const selectedMapConfirmation = useMemo(
    () => lookupMapConfirmation(mapConfirmations?.reports, selectedMap?.id),
    [mapConfirmations, selectedMap?.id]
  );

  useEffect(() => {
    setShowInspectorProvenance(false);
  }, [activeDocId, selectedMap?.id]);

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
      .catch(() => {
        if (seq === patchSeqRef.current) setPatchStatuses([]);
      });
  }, [romLoaded, romData, romRevision, activeDocId, xdfPatches]);

  const animClass = suppressAnimation
    ? ''
    : animState === 'closing'
      ? 'kivi-anim-slide-right-out'
      : animState === 'swap'
        ? 'kivi-anim-fade-in'
        : 'kivi-anim-slide-right-in';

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
        <h3 className="mb-1.5 text-[11px] font-semibold uppercase tracking-wide text-kiviSecondary">
          ROM Project
        </h3>
        <div className="space-y-1 text-[11px]">
          <div className="flex justify-between gap-2">
            <span className="text-kiviMuted">Document:</span>
            <span className="truncate font-medium text-kiviInk">{romLabel ?? 'None'}</span>
          </div>
          <div className="flex justify-between gap-2 tabular-nums">
            <span className="text-kiviMuted">Size:</span>
            <span className="font-sans text-kiviInk">
              {romLoaded ? `${romSize.toLocaleString()} B` : '-'}
            </span>
          </div>
          {hashes && (
            <div className="flex justify-between gap-2 tabular-nums">
              <span className="text-kiviMuted">SHA-256:</span>
              <span className="font-sans text-kiviSecondary" title={hashes.sha256}>
                {hashes.sha256.slice(0, 12)}...
              </span>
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
            <span>Compare Multi-ROM ({Math.min(4, Math.max(1, romDocuments.length))}/4)</span>
          </button>
        )}
      </div>

      <div
        data-testid="inspector-project-versions"
        className="rounded-md border border-kiviBorder/60 bg-kiviBg p-2.5"
      >
        <h3 className="mb-1.5 flex items-center justify-between gap-1 text-[11px] font-semibold uppercase tracking-wide text-kiviSecondary">
          <span className="flex items-center gap-1">
            <GitBranch className="h-3 w-3 text-kiviAccent" />
            <span>Project Versions</span>
          </span>
          <span className="font-sans text-[10px] text-kiviMuted tabular-nums">
            {projectCommits.length}
          </span>
        </h3>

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
                className="shrink-0 rounded bg-kiviAccent px-2 py-1 text-[10px] font-semibold text-kiviAccentFg disabled:opacity-40"
              >
                Commit
              </button>
            </form>

            <div className="max-h-32 space-y-1 overflow-y-auto pr-0.5">
              <div className="flex items-center justify-between gap-1 rounded border border-kiviBorder/60 bg-kiviSurface px-2 py-1">
                <span className="truncate font-sans text-[10px] text-kiviSecondary">
                  #0 Original Baseline
                </span>
                <button
                  type="button"
                  data-testid="btn-checkout-original"
                  onClick={() => void checkoutProjectSnapshot(0)}
                  className="shrink-0 rounded border border-kiviBorder px-1.5 py-0.5 text-[10px] text-kiviInk hover:border-kiviAccent"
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
                    <div className="font-sans text-[9px] text-kiviMuted tabular-nums">
                      {commit.delta_count} byte delta(s)
                    </div>
                  </div>
                  <button
                    type="button"
                    data-testid={`btn-checkout-commit-${commit.id}`}
                    onClick={() => void checkoutProjectSnapshot(commit.id)}
                    className="shrink-0 rounded border border-kiviBorder px-1.5 py-0.5 text-[10px] text-kiviAccent hover:border-kiviAccent"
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
          <div className="mt-2 grid grid-cols-2 gap-1.5 border-t border-kiviBorder/60 pt-2">
            {onExportKiviProject && (
              <button
                type="button"
                data-testid="btn-export-kiviproj"
                disabled={!romLoaded}
                onClick={onExportKiviProject}
                className="flex items-center justify-center gap-1 rounded border border-kiviBorder bg-kiviSurface py-1 text-[10px] text-kiviInk hover:border-kiviAccent disabled:opacity-40"
              >
                <Save className="h-3 w-3 text-kiviAccent" />
                <span>Save .kiviproj</span>
              </button>
            )}
            {onImportKiviProject && (
              <button
                type="button"
                data-testid="btn-import-kiviproj"
                onClick={onImportKiviProject}
                className="flex items-center justify-center gap-1 rounded border border-kiviBorder bg-kiviSurface py-1 text-[10px] text-kiviInk hover:border-kiviAccent"
              >
                <FolderOpen className="h-3 w-3 text-kiviAccent" />
                <span>Load .kiviproj</span>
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

      <div className="rounded-md border border-kiviBorder/60 bg-kiviBg p-2.5">
        <h3 className="mb-1.5 flex items-center gap-1 text-[11px] font-semibold uppercase tracking-wide text-kiviSecondary">
          <Crosshair className="h-3 w-3 text-kiviAccent" />
          <span>Waveform Selection</span>
        </h3>
        {selectedRange ? (
          <div className="space-y-1 font-sans text-[11px] tabular-nums">
            <div className="flex justify-between">
              <span className="text-kiviMuted">Start:</span>
              <span className="text-kiviAccent">0x{selectedRange.start.toString(16).toUpperCase()}</span>
            </div>
            <div className="flex justify-between">
              <span className="text-kiviMuted">End:</span>
              <span className="text-kiviAccent">0x{selectedRange.end.toString(16).toUpperCase()}</span>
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

      <div className="rounded-md border border-kiviBorder/60 bg-kiviBg p-2.5">
        <h3 className="mb-1.5 flex items-center gap-1 text-[11px] font-semibold uppercase tracking-wide text-kiviSecondary">
          {checksumStatus === 'valid' && checksumCoverage === 'full' ? (
            <ShieldCheck className="h-3.5 w-3.5 text-kiviGreen" />
          ) : (
            <ShieldAlert className="h-3.5 w-3.5 text-kiviWarn" />
          )}
          <span>Checksum Health</span>
        </h3>
        <div className="space-y-1 text-[11px]">
          <div className="flex items-center justify-between gap-2">
            <span className="text-kiviMuted">Algorithm:</span>
            <span className="truncate font-sans text-[10px] text-kiviInk">
              {checksumAlgorithmName ?? 'Auto'}
            </span>
          </div>
          <div className="flex items-center justify-between">
            <span className="text-kiviMuted">Coverage:</span>
            <span
              className={`font-sans text-[10px] font-semibold uppercase ${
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
            <p className="text-[10px] leading-snug text-kiviMuted">{checksumNotice}</p>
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
              <span className="text-[10px] text-kiviMuted">Definition Gate:</span>
              <CompatibilityGradeBadge grade={compatibilityReport.grade} />
            </div>
          )}
        </div>
      </div>

      {xdfPatches.length > 0 && (
        <div
          data-testid="inspector-xdf-patches"
          className="rounded-md border border-kiviBorder/60 bg-kiviBg p-2.5"
        >
          <h3 className="mb-1.5 flex items-center gap-1 text-[11px] font-semibold uppercase tracking-wide text-kiviSecondary">
            <Wrench className="h-3.5 w-3.5 text-kiviAccent" />
            <span>XDF Patches ({xdfPatches.length})</span>
          </h3>
          {patchError && (
            <p className="mb-1.5 text-[10px] leading-snug text-kiviRed">{patchError}</p>
          )}
          <div className="max-h-40 space-y-1.5 overflow-y-auto pr-0.5 text-[10px]">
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
                    <span className="truncate font-medium text-kiviInk" title={patch.description || patch.name}>
                      {patch.name}
                    </span>
                    <span className={`shrink-0 rounded border px-1 py-0.5 font-sans text-[9px] ${badge.cls}`}>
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

      <div
        data-testid="inspector-delta-ledger"
        className="rounded-md border border-kiviBorder/60 bg-kiviBg p-2.5"
      >
        <div className="mb-1.5 flex items-center justify-between gap-2">
          <h3 className="flex items-center gap-1 text-[11px] font-semibold uppercase tracking-wide text-kiviSecondary">
            <GitCommit className="h-3.5 w-3.5 text-kiviAccent" />
            <span>Change Ledger</span>
          </h3>
          <span
            className={`font-sans text-[10px] font-semibold tabular-nums ${
              deltaLedger.totalChangedBytes > 0 ? 'text-kiviGreen' : 'text-kiviMuted'
            }`}
          >
            {romLoaded ? `${deltaLedger.totalChangedBytes} B` : '--'}
          </span>
        </div>

        {!romLoaded ? (
          <p className="text-[10px] text-kiviMuted">Load a ROM to track edits vs original baseline.</p>
        ) : deltaLedger.totalChangedBytes === 0 ? (
          <p className="text-[10px] text-kiviMuted">Matches Stock baseline (0 B modified).</p>
        ) : (
          <div className="space-y-1">
            <p className="text-[10px] text-kiviSecondary tabular-nums">
              {deltaLedger.totalClusterCount} modified region(s) vs original:
            </p>
            <div className="max-h-36 space-y-1 overflow-y-auto pr-0.5 font-sans text-[10px] tabular-nums">
              {deltaLedger.clusters.map((cluster) => (
                <button
                  key={cluster.start}
                  type="button"
                  onClick={() => onViewInHex?.(cluster.start)}
                  disabled={!onViewInHex}
                  title="Jump to modified offset in Hex viewer"
                  className="flex w-full items-center justify-between gap-1.5 rounded border border-kiviBorder bg-kiviSurface px-2 py-1 text-left transition-colors hover:border-kiviAccent/60 hover:bg-kiviElevated"
                >
                  <span className="truncate text-kiviAccent">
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
              <p className="text-[9px] text-kiviMuted">Showing first 12 modified regions.</p>
            )}
          </div>
        )}
      </div>

      {selectedMap && (
        <div className="rounded-md border border-kiviBorder/60 bg-kiviBg p-2.5">
          <div className="mb-1.5 flex flex-wrap items-center justify-between gap-1.5">
            <h3 className="text-[11px] font-semibold uppercase tracking-wide text-kiviSecondary">
              Selected Map
            </h3>
            {selectedMapConfirmation && (
              <MapConfirmationBadge outcome={selectedMapConfirmation.outcome} compact />
            )}
          </div>
          <div className="space-y-1 font-sans text-[11px] tabular-nums">
            <div className="flex justify-between">
              <span className="text-kiviMuted">Offset:</span>
              <span className="text-kiviInk">0x{selectedMap.address.toString(16).toUpperCase()}</span>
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
              <span className="truncate text-kiviInk">{selectedMap.scaling.equation || 'X'}</span>
            </div>
            {(selectedMap.da_link_id ||
              selectedMap.x_axis?.da_link_id ||
              selectedMap.y_axis?.da_link_id) && (
              <div className="flex justify-between gap-2">
                <span className="text-kiviMuted">DA Link:</span>
                <span className="truncate text-kiviAccent" data-testid="inspector-da-link">
                  {selectedMap.da_link_id ??
                    selectedMap.x_axis?.da_link_id ??
                    selectedMap.y_axis?.da_link_id}
                </span>
              </div>
            )}
          </div>

          <div
            data-testid="inspector-coupled-maps"
            className="mt-2.5 space-y-1.5 border-t border-kiviBorder pt-2"
          >
            <div className="flex items-center justify-between text-[10px] font-semibold uppercase tracking-wide text-kiviSecondary">
              <span className="flex items-center gap-1">
                <Link2 className="h-3 w-3 text-kiviAccent" />
                <span>Parallel / Coupled Maps</span>
              </span>
              <span className="font-sans text-kiviMuted tabular-nums">
                {linkedSlaves.length}
              </span>
            </div>

            {incomingMasters.length > 0 && (
              <p className="text-[10px] text-kiviMuted">
                Follows {incomingMasters.length} master map link(s).
              </p>
            )}

            {linkedSlaves.length > 0 && (
              <div className="space-y-1">
                {linkedSlaves.map(({ link, target }) => (
                  <div
                    key={link.id}
                    className="flex items-center justify-between gap-1 rounded border border-kiviBorder/60 bg-kiviSurface px-2 py-1 text-[10px]"
                  >
                    <span className="min-w-0 flex-1 truncate font-medium text-kiviInk">
                      {target.name}
                    </span>
                    <span className="shrink-0 rounded bg-kiviAccent/15 px-1 py-0.5 font-sans text-[9px] uppercase text-kiviAccent">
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
                    className="min-w-0 flex-1 rounded border border-kiviBorder bg-kiviSurface px-1.5 py-1 text-[10px] text-kiviInk"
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
                    className="shrink-0 rounded border border-kiviBorder bg-kiviSurface px-1 py-1 text-[10px] text-kiviInk"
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
                  className="w-full rounded border border-kiviAccent/40 bg-kiviAccent/10 py-1 text-[10px] font-semibold text-kiviAccent hover:bg-kiviAccent/20 disabled:opacity-40"
                >
                  Link Parallel Map
                </button>
              </div>
            ) : (
              <p className="text-[10px] text-kiviMuted">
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
                className="flex cursor-pointer items-center justify-center gap-1 rounded border border-kiviAccent/40 bg-kiviAccent/10 py-1 text-[11px] font-medium text-kiviAccent hover:bg-kiviAccent/20 focus-visible:outline-2 focus-visible:outline-kiviAccent"
              >
                <Info className="h-3 w-3" />
                <span>Inspect Map Provenance</span>
              </button>
            )}
            {onEditMapProperties && (
              <button
                type="button"
                onClick={() => onEditMapProperties(selectedMap)}
                className="flex items-center justify-center gap-1 rounded border border-kiviBorder/70 bg-kiviElevated py-1 text-[11px] text-kiviInk hover:border-kiviAccent"
              >
                <Pencil className="h-3 w-3 text-kiviAccent" />
                <span>Edit Map Properties</span>
              </button>
            )}
            {onViewInHex && (
              <button
                type="button"
                onClick={() => onViewInHex(selectedMap.address)}
                className="flex items-center justify-center gap-1 rounded border border-kiviBorder/70 bg-kiviElevated py-1 text-[11px] text-kiviInk hover:border-kiviAccent"
              >
                <Binary className="h-3 w-3 text-kiviAccent" />
                <span>View in Hex</span>
              </button>
            )}
            {onRevertMapToOriginal && (
              <button
                type="button"
                onClick={onRevertMapToOriginal}
                className="flex items-center justify-center gap-1 rounded border border-kiviWarn/40 bg-kiviWarn/10 py-1 text-[11px] text-kiviWarn hover:bg-kiviWarn/20"
              >
                <RotateCcw className="h-3 w-3" />
                <span>Revert Map to Stock</span>
              </button>
            )}
          </div>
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
};
