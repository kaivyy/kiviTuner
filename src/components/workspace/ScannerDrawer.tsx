import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Layers, Plus, Radar, Search, X } from 'lucide-react';
import {
  buildWorkspaceMapMatchIndex,
  findMatchingWorkspaceMap,
  matchBlindCandidateToDefinitions,
  type WorkspaceMapMatchIndex,
} from '../../lib/blindDefinitionMatch';
import { useVirtualRows } from '../../hooks/useVirtualRows';
import type {
  DetectedMapCandidate,
  DiscoveredWindowMap,
  ScanProgressEvent,
} from '../../lib/tauriBridge';
import {
  blindExportToDownloadSpec,
  bridgeExportBlindV3Definition,
  bridgeLoadBlindV3IntoWorkspace,
  bridgeTrainBlindRulesFromDefs,
  type BlindExportFormat,
  type BlindV3TableEntry,
  type MapRelationshipRecord,
  type TrainRulesPairInput,
} from '../../lib/bridge/scannerV3Bridge';
import { bridgeGetWorkspaceMaps } from '../../lib/bridge/windowBridge';
import { downloadBlob, downloadTextFile } from '../../lib/exportHelpers';
import {
  isAcceptedClassification,
  isConflictOrAmbiguousClassification,
} from '../../lib/ruleMatchingContract';
import {
  blindTableToMapDef,
  filterCleanBlindEntriesForWorkspace,
  formatBlindHexAddress,
  isGenericFallbackEntry,
} from '../modals/calibrationWorkbenchController';
import type { MapDef } from '../../types/kivi';
import type { RightDockAnimState } from './rightDockModel';
import {
  applyBlindReviewToConfirmation,
  blindCandidateRowKey,
  countBlindReviews,
  findMatchingBlindReview,
  resolveStoreRomShaCandidates,
} from '../../lib/blindReviewModel';
import { BlindReviewActionControls } from './BlindReviewActionControls';
import { BlindV3SummaryBar } from './BlindV3SummaryBar';
import { BlindCandidateMetaRow } from './BlindCandidateMetaRow';
import { BlindDefinitionDraftPanel } from './BlindDefinitionDraftPanel';
import { EvidenceProvenanceDrawer, MapConfirmationBadge } from '../common/EvidenceProvenanceDrawer';
import { filterBlindScanResults } from './scannerBlindFilter.ts';
import { DockDrawerAside } from './DockDrawerAside';
import { useBlindScanStore } from '../../stores/useBlindScanStore';
import { useMapStore } from '../../stores/useMapStore';

type ScannerTab = 'blind_v2' | 'heuristics' | 'window';

type ClassifiedBlindResult = BlindV3TableEntry;

interface ScannerDrawerProps {
  isOpen?: boolean;
  animState?: RightDockAnimState;
  onClose: () => void;
  isDesktop: boolean;
  romData: Uint8Array | null;
  scannerSensitivity: 'strict' | 'balanced' | 'aggressive';
  onChangeSensitivity: (sens: 'strict' | 'balanced' | 'aggressive') => void;
  isScanning: boolean;
  onRunScanner: () => void;
  scanProgress?: ScanProgressEvent | null;
  hasRomData: boolean;
  isWindowScanning: boolean;
  onRunWindowScanner: () => void;
  windowScanError: string | null;
  windowCandidates: DiscoveredWindowMap[];
  detectedCandidates: DetectedMapCandidate[];
  onLoadCandidate: (candidate: DetectedMapCandidate) => void;
  onAddMaps?: (maps: MapDef[], selectFirst?: boolean) => void;
  onSelectMap?: (mapId: string) => void;
  onSyncBackendMaps?: (maps: MapDef[], selectFirst?: boolean) => void;
  onJumpToWaveform: (startAddr: number, endAddr: number) => void;
  desktopWidth?: number;
  isResizing?: boolean;
  suppressAnimation?: boolean;
  collapsePreview?: boolean;
}

interface ScannerResultsListProps {
  activeTab: ScannerTab;
  blindResults: ClassifiedBlindResult[];
  filteredBlindResults: ClassifiedBlindResult[];
  visibleBlindCount: number;
  setVisibleBlindCount: (updater: number | ((prev: number) => number)) => void;
  blindReviews: ReturnType<typeof useMapStore.getState>['blindReviews'];
  romShaCandidates: ReturnType<typeof resolveStoreRomShaCandidates>;
  isReportRevisionStale: boolean;
  expandedBlindKey: string | null;
  relationships?: MapRelationshipRecord[];
  executionMode: ReturnType<typeof useMapStore.getState>['executionMode'];
  windowCandidates: DiscoveredWindowMap[];
  detectedCandidates: DetectedMapCandidate[];
  visibleHeuristicCount: number;
  setVisibleHeuristicCount: React.Dispatch<React.SetStateAction<number>>;
  onAddMaps?: (maps: MapDef[], selectFirst?: boolean) => void;
  onSelectMap?: (mapId: string) => void;
  onJumpToWaveform: (startAddr: number, endAddr: number) => void;
  onLoadCandidate: (candidate: DetectedMapCandidate) => void;
  onBlindError: (msg: string) => void;
  onToggleExpandedBlind: (key: string) => void;
  workspaceMatchIndex: WorkspaceMapMatchIndex;
  scrollContainerRef: React.RefObject<HTMLDivElement | null>;
}

const ScannerResultsList: React.FC<ScannerResultsListProps> = React.memo(
  ({
    activeTab,
    blindResults,
    filteredBlindResults,
    visibleBlindCount,
    setVisibleBlindCount,
    blindReviews,
    romShaCandidates,
    isReportRevisionStale,
    expandedBlindKey,
    relationships = [],
    executionMode,
    windowCandidates,
    detectedCandidates,
    visibleHeuristicCount,
    setVisibleHeuristicCount,
    onAddMaps,
    onSelectMap,
    onJumpToWaveform,
    onLoadCandidate,
    onBlindError,
    onToggleExpandedBlind,
    workspaceMatchIndex,
    scrollContainerRef,
  }) => {
    const windowWin = useVirtualRows({
      totalCount: activeTab === 'window' ? windowCandidates.length : 0,
      rowHeight: 34,
      containerRef: scrollContainerRef,
      fallbackVisibleCount: 40,
    });
    if (activeTab === 'blind_v2') {
      if (blindResults.length === 0) {
        return (
          <div className="flex flex-col items-center justify-center p-6 text-center text-xs text-kiviMuted">
            <Layers className="mb-2 h-8 w-8 opacity-40" />
            <p>Run Multi-Brand Auto-Scan to discover 2D maps and 1D curves without an XDF.</p>
          </div>
        );
      }
      const displayed = filteredBlindResults.slice(0, visibleBlindCount);
      const seenRowKeys = new Map<string, number>();
      return (
        <>
          {displayed.map((entry, idx) => {
            const t = entry.table;
            const manualReview = findMatchingBlindReview(blindReviews, t, romShaCandidates);
            const effectiveConfirmation = applyBlindReviewToConfirmation(
              t,
              entry.confirmation,
              manualReview
            );
            const dtypeBadge = t.is_float
              ? 'f32'
              : `${t.is_signed ? 'i' : 'u'}${t.cell_bits}`;
            const addrHex = formatBlindHexAddress(t.address);
            const acceptedCls = isAcceptedClassification(entry.classification)
              ? entry.classification
              : null;
            const isGenericSuspected = isGenericFallbackEntry(acceptedCls);
            const isConflictOrAmbig = isConflictOrAmbiguousClassification(entry.classification);
            const conflictStatus = entry.classification?.status;
            const competingIds = entry.classification?.competing_rule_ids ?? [];
            const conflictTip = entry.classification
              ? [
                  entry.classification.rationale,
                  competingIds.length > 0 ? `Competing rules: ${competingIds.join(', ')}` : '',
                ]
                  .filter(Boolean)
                  .join(' | ')
              : undefined;
            const label =
              acceptedCls?.role_name ??
              (t.is_curve || t.rows <= 1
                ? `${t.cols}-pt ${dtypeBadge.toUpperCase()} Curve (0x${addrHex})`
                : `${t.rows}x${t.cols} ${dtypeBadge.toUpperCase()} Map (0x${addrHex})`);
            const srcTag = t.detector_source?.includes('rh850')
              ? 'RH850'
              : t.detector_source?.includes('denso_sh')
                ? 'Denso SH'
                : t.detector_source?.includes('bosch')
                  ? 'Bosch'
                  : t.detector_source?.includes('anchored')
                    ? 'Anchored'
                    : t.detector_source?.includes('pointer')
                      ? 'Pointer'
                      : 'Window';
            const axisHint = [
              t.x_axis?.suggested_unit || (t.x_axis ? 'X' : ''),
              t.y_axis?.suggested_unit || (t.y_axis ? 'Y' : ''),
            ]
              .filter(Boolean)
              .join(' x ');
            const itemKey = blindCandidateRowKey(
              t,
              seenRowKeys,
              entry.canonical_identity?.canonical_key ?? null
            );
            const defMatch = matchBlindCandidateToDefinitions(entry, workspaceMatchIndex);
            const existingWsMap = findMatchingWorkspaceMap(entry, workspaceMatchIndex);
            return (
              <div
                key={itemKey}
                className="w-full min-w-0 max-w-full overflow-hidden rounded-md border border-kiviBorder/80 bg-kiviBg p-2.5 text-xs transition-colors hover:border-kiviBorderStrong"
              >
                <div className="mb-1.5 space-y-1">
                  <div className="flex items-start justify-between gap-1.5">
                    <span
                      className="min-w-0 flex-1 break-words text-[11px] font-semibold leading-snug text-kiviInk"
                      title={conflictTip ?? acceptedCls?.rationale}
                    >
                      {label}
                    </span>
                    <span className="shrink-0 rounded border border-kiviGreen/30 bg-kiviGreen/12 px-1.5 py-0.5 text-[10px] font-semibold text-kiviGreen tabular-nums">
                      {t.is_curve || t.rows <= 1 ? '1D' : '2D'}
                    </span>
                  </div>
                  <div className="flex flex-wrap items-center gap-1">
                    {isConflictOrAmbig && (
                      <span
                        className={
                          conflictStatus === 'conflict'
                            ? 'rounded border border-kiviRed/50 bg-kiviRed/10 px-1 py-0.5 text-[9px] font-semibold text-kiviRed'
                            : 'rounded border border-kiviWarn/50 bg-kiviWarn/15 px-1 py-0.5 text-[9px] font-semibold text-kiviWarn'
                        }
                        title={conflictTip}
                      >
                        {conflictStatus === 'conflict' ? 'Conflict' : 'Ambiguous'}
                      </span>
                    )}
                    {effectiveConfirmation && (
                      <MapConfirmationBadge outcome={effectiveConfirmation.outcome} compact />
                    )}
                    {acceptedCls?.unit && (
                      <span
                        className="rounded border border-kiviAccent/30 bg-kiviAccent/10 px-1 py-0.5 text-[10px] text-kiviAccent tabular-nums"
                        title={acceptedCls.rationale || `Category: ${acceptedCls.category}`}
                      >
                        {acceptedCls.unit}
                      </span>
                    )}
                    {isGenericSuspected && (
                      <span className="rounded border border-kiviBorder bg-kiviSurface px-1 py-0.5 text-[9px] text-kiviSecondary">
                        Suspected
                      </span>
                    )}
                    <span className="rounded border border-kiviBorder bg-kiviSurface px-1 py-0.5 text-[9px] text-kiviSecondary">
                      {srcTag}
                    </span>
                  </div>
                </div>
                <div className="mb-2 text-[10px] text-kiviMuted tabular-nums">
                  0x{addrHex} | {t.rows}x{t.cols} | {dtypeBadge}{' '}
                  {t.little_endian ? 'LE' : 'BE'} | [{Math.round(t.raw_min)}..{Math.round(t.raw_max)}]
                  {acceptedCls
                    ? ` | ${acceptedCls.category}`
                    : isConflictOrAmbig && entry.classification
                      ? ` | ${entry.classification.category}`
                      : ''}
                  {axisHint ? ` | ${axisHint}` : ''}
                </div>
                <BlindCandidateMetaRow
                  canonicalKey={entry.canonical_identity?.canonical_key}
                  relationships={relationships}
                  isColumnMajor={
                    entry.canonical_identity?.is_column_major ??
                    entry.structure_diagnostics?.is_column_major
                  }
                  majorStrideBits={t.major_stride_bits}
                />
                {defMatch && (
                  <div className="mb-1.5 flex flex-wrap items-center gap-1">
                    <button
                      type="button"
                      data-testid={`btn-blind-def-match-${idx}`}
                      onClick={() => onSelectMap?.(defMatch.map.id)}
                      title={
                        defMatch.kind === 'exact'
                          ? `Matches loaded definition "${defMatch.map.name}". Click to open map.`
                          : defMatch.kind === 'diff_layout'
                            ? `Same address as "${defMatch.map.name}" (${defMatch.diffs.join(', ')}). Click to open definition map.`
                            : `Overlaps loaded definition "${defMatch.map.name}" (${defMatch.overlapPct}%). Click to open definition map.`
                      }
                      className={`inline-flex max-w-full cursor-pointer items-center gap-1 rounded border px-1.5 py-0.5 text-[10px] font-medium transition-colors focus-visible:outline-2 focus-visible:outline-kiviAccent ${
                        defMatch.kind === 'exact'
                          ? 'border-kiviGreen/45 bg-kiviGreen/10 text-kiviGreen hover:bg-kiviGreen/20'
                          : defMatch.kind === 'diff_layout'
                            ? 'border-kiviRed/45 bg-kiviRed/10 text-kiviRed hover:bg-kiviRed/20'
                            : 'border-kiviWarn/45 bg-kiviWarn/10 text-kiviWarn hover:bg-kiviWarn/20'
                      }`}
                    >
                      <span className="truncate">
                        {defMatch.kind === 'exact'
                          ? `Matches Def: ${defMatch.map.name}${defMatch.isAlreadyLinked ? ' (2src)' : ''}`
                          : defMatch.kind === 'diff_layout'
                            ? `Differs from Def: ${defMatch.map.name} (${defMatch.diffs.join(', ')})`
                            : `Overlaps Def: ${defMatch.map.name} (${defMatch.overlapPct}%)`}
                      </span>
                    </button>
                  </div>
                )}
                <div className="flex gap-1.5">
                  {(onAddMaps || (defMatch?.kind === 'exact' && defMatch.isAlreadyLinked) || existingWsMap) && (
                    <button
                      type="button"
                      disabled={
                        isReportRevisionStale &&
                        !(defMatch?.kind === 'exact' && defMatch.isAlreadyLinked) &&
                        !(existingWsMap && defMatch?.kind !== 'exact')
                      }
                      onClick={() => {
                        if (defMatch?.kind === 'exact' && defMatch.isAlreadyLinked) {
                          onSelectMap?.(defMatch.map.id);
                          return;
                        }
                        if (existingWsMap && defMatch?.kind !== 'exact') {
                          onSelectMap?.(existingWsMap.id);
                          return;
                        }
                        if (isReportRevisionStale) {
                          onBlindError('ROM changed after this scan completed. Run Blind V3 again before adding maps.');
                          return;
                        }
                        onAddMaps?.([blindTableToMapDef(entry, idx)], true);
                      }}
                      className="flex-1 cursor-pointer rounded border border-kiviAccent/30 bg-kiviAccent/12 py-1 text-[10px] font-semibold text-kiviAccent hover:bg-kiviAccent/20 focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:cursor-not-allowed disabled:opacity-50"
                    >
                      {defMatch?.kind === 'exact'
                        ? defMatch.isAlreadyLinked
                          ? 'Open Def'
                          : 'Link & Open'
                        : existingWsMap
                          ? 'Open Map'
                          : 'Add Map'}
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() =>
                      onJumpToWaveform(
                        t.address,
                        t.address + t.rows * t.cols * Math.max(1, Math.floor(t.cell_bits / 8))
                      )
                    }
                    className="cursor-pointer rounded border border-kiviBorder bg-kiviSurface px-2 py-1 text-[10px] text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent"
                  >
                    Waveform
                  </button>
                  {effectiveConfirmation && (
                    <button
                      type="button"
                      data-testid={`btn-blind-provenance-${idx}`}
                      aria-expanded={expandedBlindKey === itemKey}
                      onClick={() => onToggleExpandedBlind(itemKey)}
                      className="cursor-pointer rounded border border-kiviBorder bg-kiviSurface px-2 py-1 text-[10px] text-kiviInk hover:border-kiviBorderStrong hover:bg-kiviElevated focus-visible:outline-2 focus-visible:outline-kiviAccent"
                    >
                      {expandedBlindKey === itemKey ? 'Hide' : 'Provenance'}
                    </button>
                  )}
                </div>
                <div className="mt-1.5">
                  <BlindReviewActionControls
                    index={idx}
                    table={t}
                    review={manualReview}
                    disabled={isReportRevisionStale}
                    compact
                    layout="grid"
                    onError={onBlindError}
                  />
                </div>
                {effectiveConfirmation && expandedBlindKey === itemKey && (
                  <div className="mt-2">
                    <EvidenceProvenanceDrawer
                      title={label}
                      subtitle={`0x${addrHex} (${t.rows}x${t.cols})`}
                      mapReport={effectiveConfirmation}
                      executionMode={executionMode}
                    />
                  </div>
                )}
              </div>
            );
          })}
          {filteredBlindResults.length > displayed.length && (
            <div className="flex items-center justify-between gap-2 rounded border border-kiviBorder bg-kiviSurface px-2.5 py-1.5 text-[10px] text-kiviSecondary">
              <span className="tabular-nums">
                Showing {displayed.length} of {filteredBlindResults.length}
              </span>
              <div className="flex gap-1.5">
                <button
                  type="button"
                  onClick={() => setVisibleBlindCount((n) => n + 80)}
                  className="rounded border border-kiviBorder bg-kiviBg px-2 py-0.5 text-kiviInk hover:border-kiviBorderStrong hover:bg-kiviElevated"
                >
                  +80 More
                </button>
                <button
                  type="button"
                  onClick={() => setVisibleBlindCount(filteredBlindResults.length)}
                  className="rounded border border-kiviAccent/30 bg-kiviAccent/12 px-2 py-0.5 text-kiviAccent hover:bg-kiviAccent/20"
                >
                  Show All
                </button>
              </div>
            </div>
          )}
        </>
      );
    }

    if (activeTab === 'window') {
      if (windowCandidates.length === 0) {
        return (
          <div className="flex flex-col items-center justify-center p-6 text-center text-xs text-kiviMuted">
            <Search className="mb-2 h-8 w-8 opacity-40" />
            <p>Run 16-bit window detector to find sliding gradient regions.</p>
          </div>
        );
      }
      return (
        <>
          {windowWin.topSpacerPx > 0 && (
            <div aria-hidden="true" style={{ height: windowWin.topSpacerPx }} />
          )}
          {windowCandidates.slice(windowWin.startIndex, windowWin.endIndex).map((c) => (
            <div
              key={`win-${c.offset}-${c.rows}x${c.cols}`}
              className="flex items-center justify-between rounded border border-kiviBorder bg-kiviBg px-2.5 py-2 font-sans text-[10px] text-kiviSecondary tabular-nums"
            >
              <span>
                0x{c.offset.toString(16).toUpperCase()} | {c.rows}x{c.cols} |{' '}
                {c.is_little_endian ? 'LE' : 'BE'} | {c.score.toFixed(1)}
              </span>
              <button
                type="button"
                onClick={() => onJumpToWaveform(c.offset, c.offset + c.rows * c.cols * 2)}
                className="rounded border border-kiviBorder bg-kiviSurface px-1.5 py-0.5 text-[10px] hover:text-kiviInk"
              >
                Jump
              </button>
            </div>
          ))}
          {windowWin.bottomSpacerPx > 0 && (
            <div aria-hidden="true" style={{ height: windowWin.bottomSpacerPx }} />
          )}
        </>
      );
    }

    if (detectedCandidates.length === 0) {
      return (
        <div className="flex flex-col items-center justify-center p-6 text-center text-xs text-kiviMuted">
          <Search className="mb-2 h-8 w-8 opacity-40" />
          <p>No heuristic candidates scanned yet.</p>
        </div>
      );
    }

    const visibleHeuristics = detectedCandidates.slice(0, visibleHeuristicCount);
    return (
      <>
        {visibleHeuristics.map((c, idx) => (
          <div
            key={`${c.id}-${c.start_addr}-${idx}`}
            className="rounded-md border border-kiviBorder/80 bg-kiviBg p-2.5 text-xs transition-colors hover:border-kiviBorderStrong"
          >
            <div className="mb-1.5 flex items-start justify-between gap-1">
              <span className="truncate text-[11px] font-semibold text-kiviInk" title={c.name_hint}>
                {c.name_hint}
              </span>
              <span
                className={`rounded border px-1.5 py-0.5 font-sans text-[10px] font-semibold tabular-nums ${
                  c.confidence >= 80
                    ? 'border-kiviGreen/40 bg-kiviGreen/15 text-kiviGreen'
                    : 'border-kiviWarn/40 bg-kiviWarn/15 text-kiviWarn'
                }`}
              >
                {c.confidence}%
              </span>
            </div>

            <div className="mb-2 space-y-0.5 font-sans text-[10px] text-kiviMuted tabular-nums">
              <div className="flex justify-between">
                <span>Address:</span>
                <span className="text-kiviSecondary">
                  0x{c.start_addr.toString(16).toUpperCase()}..0x
                  {c.end_addr.toString(16).toUpperCase()}
                </span>
              </div>
              <div className="flex justify-between">
                <span>Dimensions:</span>
                <span className="text-kiviSecondary">
                  {c.rows} x {c.cols} ({c.dtype})
                </span>
              </div>
            </div>

            <div className="flex items-center gap-1.5 border-t border-kiviBorder pt-1.5">
              <button
                type="button"
                onClick={() => onLoadCandidate(c)}
                className="flex-1 rounded border border-kiviAccent/30 bg-kiviAccent/12 py-1 text-center text-[10px] font-semibold text-kiviAccent transition-colors hover:bg-kiviAccent/20"
              >
                Load Map
              </button>
              <button
                type="button"
                onClick={() => onJumpToWaveform(c.start_addr, c.end_addr)}
                className="rounded border border-kiviBorder bg-kiviSurface px-2 py-1 text-[10px] text-kiviSecondary transition-colors hover:bg-kiviElevated hover:text-kiviInk"
              >
                Waveform
              </button>
            </div>
          </div>
        ))}
        {detectedCandidates.length > visibleHeuristics.length && (
          <div className="flex items-center justify-between gap-2 rounded border border-kiviBorder bg-kiviSurface px-2.5 py-1.5 text-[10px] text-kiviSecondary">
            <span className="tabular-nums">
              Showing {visibleHeuristics.length} of {detectedCandidates.length}
            </span>
            <div className="flex gap-1.5">
              <button
                type="button"
                onClick={() => setVisibleHeuristicCount((n) => n + 60)}
                className="rounded border border-kiviBorder bg-kiviBg px-2 py-0.5 text-kiviInk hover:border-kiviBorderStrong hover:bg-kiviElevated"
              >
                +60 More
              </button>
              <button
                type="button"
                onClick={() => setVisibleHeuristicCount(detectedCandidates.length)}
                className="rounded border border-kiviAccent/30 bg-kiviAccent/12 px-2 py-0.5 text-kiviAccent hover:bg-kiviAccent/20"
              >
                Show All
              </button>
            </div>
          </div>
        )}
      </>
    );
  }
);
ScannerResultsList.displayName = 'ScannerResultsList';

export const ScannerDrawer: React.FC<ScannerDrawerProps> = React.memo(({
  isOpen = true,
  animState = 'open',
  onClose,
  isDesktop,
  romData,
  scannerSensitivity,
  onChangeSensitivity,
  isScanning,
  onRunScanner,
  scanProgress = null,
  hasRomData,
  isWindowScanning,
  onRunWindowScanner,
  windowScanError,
  windowCandidates,
  detectedCandidates,
  onLoadCandidate,
  onAddMaps,
  onSelectMap,
  onSyncBackendMaps,
  onJumpToWaveform,
  desktopWidth = 312,
  isResizing = false,
  suppressAnimation = false,
  collapsePreview = false,
}) => {
  const activeDocId = useMapStore((s) => s.activeDocId);
  const workspaceMaps = useMapStore((s) => s.maps);
  const storeSelectMap = useMapStore((s) => s.selectMap);
  const handleSelectWorkspaceMap = useCallback(
    (mapId: string) => {
      if (onSelectMap) {
        onSelectMap(mapId);
      } else {
        storeSelectMap(mapId);
      }
    },
    [onSelectMap, storeSelectMap]
  );
  const romSize = useMapStore((s) => s.romSize);
  const romRevision = useMapStore((s) => s.romRevision);
  const executionMode = useMapStore((s) => s.executionMode);
  const hashes = useMapStore((s) => s.hashes);
  const originalRomData = useMapStore((s) => s.originalRomData);
  const baselineRomSha256 = useMapStore((s) => s.baselineRomSha256);
  const blindReviews = useMapStore((s) => s.blindReviews);
  const activeTab = useBlindScanStore((s) => s.activeTab);
  const setActiveTab = useBlindScanStore((s) => s.setActiveTab);
  const ensureDefaultTab = useBlindScanStore((s) => s.ensureDefaultTab);
  const syncBlindRomContext = useBlindScanStore((s) => s.syncRomContext);
  const isBlindRunning = useBlindScanStore((s) => s.isRunning);
  const blindProgress = useBlindScanStore((s) => s.progress);
  const blindResults = useBlindScanStore((s) => s.results);
  const blindV3Report = useBlindScanStore((s) => s.report);
  const scanSnapshotRev = useBlindScanStore((s) => s.snapshotRev);
  const rulepackSummary = useBlindScanStore((s) => s.rulepackSummary);
  const setRulepackSummary = useBlindScanStore((s) => s.setRulepackSummary);
  const loadRulepackSummaryIfNeeded = useBlindScanStore((s) => s.loadRulepackSummaryIfNeeded);
  const blindNotice = useBlindScanStore((s) => s.notice);
  const setBlindNotice = useBlindScanStore((s) => s.setNotice);
  const blindError = useBlindScanStore((s) => s.error);
  const setBlindError = useBlindScanStore((s) => s.setError);
  const includeFlatBlind = useBlindScanStore((s) => s.includeFlat);
  const setIncludeFlatBlind = useBlindScanStore((s) => s.setIncludeFlat);
  const blindDimFilter = useBlindScanStore((s) => s.dimFilter);
  const setBlindDimFilter = useBlindScanStore((s) => s.setDimFilter);
  const blindSearchQuery = useBlindScanStore((s) => s.searchQuery);
  const setBlindSearchQuery = useBlindScanStore((s) => s.setSearchQuery);
  const visibleBlindCount = useBlindScanStore((s) => s.visibleCount);
  const setVisibleBlindCount = useBlindScanStore((s) => s.setVisibleCount);
  const expandedBlindKey = useBlindScanStore((s) => s.expandedKey);
  const handleToggleExpandedBlind = useBlindScanStore((s) => s.toggleExpandedKey);
  const runBlindV3Scan = useBlindScanStore((s) => s.runBlindV3Scan);
  const clearCustomRules = useBlindScanStore((s) => s.clearCustomRules);
  const cancelBlindV3Scan = useBlindScanStore((s) => s.cancelBlindV3Scan);
  const [visibleHeuristicCount, setVisibleHeuristicCount] = useState(60);
  const scrollBodyRef = useRef<HTMLDivElement>(null);
  const blindRomRef = useRef({ activeDocId, romSize, romRevision });
  blindRomRef.current = { activeDocId, romSize, romRevision };
  const workspaceMatchIndex = useMemo(
    () => buildWorkspaceMapMatchIndex(workspaceMaps),
    [workspaceMaps]
  );

  useEffect(() => {
    setVisibleHeuristicCount(60);
  }, [detectedCandidates]);

  const romShaCandidates = useMemo(
    () =>
      resolveStoreRomShaCandidates(
        originalRomData,
        romData,
        hashes?.sha256,
        baselineRomSha256
      ),
    [originalRomData, romData, hashes?.sha256, baselineRomSha256]
  );
  const reviewCounts = useMemo(() => countBlindReviews(blindReviews), [blindReviews]);

  useEffect(() => {
    ensureDefaultTab(isDesktop);
  }, [isDesktop, ensureDefaultTab]);

  const effectiveBaselineSha = baselineRomSha256 ?? hashes?.sha256 ?? null;

  useEffect(() => {
    syncBlindRomContext(activeDocId, romSize, romRevision, hasRomData, effectiveBaselineSha);
  }, [activeDocId, romSize, romRevision, hasRomData, effectiveBaselineSha, syncBlindRomContext]);

  const isReportRevisionStale =
    blindV3Report !== null
      ? blindV3Report.is_stale ||
        (scanSnapshotRev !== null
          ? scanSnapshotRev.docId !== activeDocId || scanSnapshotRev.romRevision !== romRevision
          : blindV3Report.rom_revision !== romRevision)
      : blindResults.length > 0 &&
        scanSnapshotRev !== null &&
        (scanSnapshotRev.docId !== activeDocId || scanSnapshotRev.romRevision !== romRevision);

  const filteredBlindResults = useMemo(
    () => filterBlindScanResults(blindResults, blindDimFilter, blindSearchQuery),
    [blindResults, blindDimFilter, blindSearchQuery]
  );

  // Bulk import always applies the clean filter; search/dim narrowing only
  // decides which visible rows are eligible, never whether an unclean
  // (flat/contradicted/conflict/bitfield) row may enter Map Explorer.
  //
  // Dedup runs over the *full* result set first, and membership is checked by
  // object identity so an unclean duplicate sharing a canonical key or address
  // with a clean survivor can never be re-admitted.
  const cleanBlindResultsSet = useMemo(
    () =>
      new Set(
        filterCleanBlindEntriesForWorkspace(blindResults, blindV3Report?.core.relationships)
      ),
    [blindResults, blindV3Report?.core.relationships]
  );

  const importableFilteredBlindResults = useMemo(
    () => filteredBlindResults.filter((e) => cleanBlindResultsSet.has(e)),
    [filteredBlindResults, cleanBlindResultsSet]
  );

  useEffect(() => {
    if (!isDesktop || !isOpen) return;
    void loadRulepackSummaryIfNeeded(isDesktop);
  }, [isDesktop, isOpen, loadRulepackSummaryIfNeeded]);

  useEffect(() => {
    if (!isOpen || animState === 'closing') return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        onClose();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [isOpen, animState, onClose]);

  const handleRunBlindV3 = () => runBlindV3Scan({ isDesktop });

  const handleCancelBlindScan = () => {
    cancelBlindV3Scan();
  };

  const handleLoadFullBlindProject = async () => {
    if (!blindV3Report || !onAddMaps) return;
    if (isReportRevisionStale) {
      setBlindError('ROM changed after this scan completed. Run Blind V3 again before loading into Map Explorer.');
      return;
    }
    const seq = useBlindScanStore.getState().scanSeq;
    const expectedDoc = activeDocId;
    setBlindError(null);
    try {
      const added = await bridgeLoadBlindV3IntoWorkspace(blindV3Report, false);
      if (seq !== useBlindScanStore.getState().scanSeq || blindRomRef.current.activeDocId !== expectedDoc) return;
      const wsMaps = added !== null ? await bridgeGetWorkspaceMaps() : null;
      if (seq !== useBlindScanStore.getState().scanSeq || blindRomRef.current.activeDocId !== expectedDoc) return;
      if (wsMaps && wsMaps.length > 0) {
        if (onSyncBackendMaps) {
          onSyncBackendMaps(wsMaps, true);
        } else {
          useMapStore.getState().setMaps(wsMaps, false);
          useMapStore.getState().selectMap(wsMaps[0].id);
        }
        await useMapStore.getState().refreshSafetyOverview();
        void useMapStore.getState().verifyChecksum();
        if (seq !== useBlindScanStore.getState().scanSeq || blindRomRef.current.activeDocId !== expectedDoc) return;
        setBlindNotice(
          `Synced ${added ?? wsMaps.length} Blind V3 item(s) (${wsMaps.length} total in Map Explorer, incl. limiters/DTCs).`
        );
        return;
      }
      const mapped = filterCleanBlindEntriesForWorkspace(
        blindResults,
        blindV3Report.core.relationships
      ).map((r, i) => blindTableToMapDef(r, i));
      onAddMaps(mapped, true);
      setBlindNotice(`Loaded ${mapped.length} clean Blind V3 map(s) into Map Explorer.`);
    } catch (err) {
      if (seq === useBlindScanStore.getState().scanSeq) {
        setBlindError(err instanceof Error ? err.message : String(err));
      }
    }
  };

  const handleExportBlind = async (format: BlindExportFormat) => {
    if (!blindV3Report) return;
    if (isReportRevisionStale) {
      setBlindError('ROM changed after this scan completed. Run Blind V3 again before exporting definitions.');
      return;
    }
    setBlindError(null);
    try {
      const out = await bridgeExportBlindV3Definition(blindV3Report, format);
      const spec = out ? blindExportToDownloadSpec(out) : null;
      if (!spec) {
        setBlindError('Failed to serialize Blind V3 export.');
        return;
      }
      if (spec.kind === 'text') {
        downloadTextFile(spec.content, spec.filename, spec.mime);
      } else {
        const buf = new ArrayBuffer(spec.bytes.byteLength);
        new Uint8Array(buf).set(spec.bytes);
        downloadBlob(new Blob([buf], { type: spec.mime }), spec.filename);
      }
      const lossHint =
        out?.loss_report && !out.loss_report.is_lossless && out.loss_report.items?.length
          ? ` (${out.loss_report.items[0].message})`
          : '';
      setBlindNotice(`Exported ${spec.filename}${lossHint}`);
    } catch (err) {
      setBlindError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleTrainRules = async (files: FileList) => {
    setBlindError(null);
    setBlindNotice(null);
    try {
      const pairs: TrainRulesPairInput[] = [];
      const romArray =
        !isDesktop && romData && romData.length > 0 ? Array.from(romData) : undefined;
      for (const file of Array.from(files)) {
        const buf = new Uint8Array(await file.arrayBuffer());
        pairs.push({
          def_name: file.name,
          def_bytes: Array.from(buf),
          rom_bytes: romArray,
        });
      }
      const outcome = await bridgeTrainBlindRulesFromDefs(pairs, true);
      if (!outcome) return;
      setRulepackSummary(outcome.summary);
      setBlindNotice(
        `Distilled ${outcome.distill_report.rules_generated} custom rule(s) from ${pairs.length} file(s).`
      );
    } catch (err) {
      setBlindError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleClearCustomRules = () => clearCustomRules();

  if (!isOpen && animState !== 'closing') return null;

  return (
    <DockDrawerAside
      side="right"
      animState={animState}
      desktopWidth={desktopWidth}
      isResizing={isResizing}
      suppressAnimation={suppressAnimation}
      collapsePreview={collapsePreview}
      mobileWidthClass="w-[min(92vw,21rem)]"
      testId="drawer-scanner"
      ariaLabel="ROM Scanner Drawer"
    >
      <div
        data-testid="panel-titlebar-scanner"
        className="flex h-9 shrink-0 items-center justify-between gap-2 bg-kiviSurface px-3 text-xs font-semibold uppercase tracking-wider text-kiviSecondary"
      >
        <div className="flex min-w-0 items-center gap-1.5">
          <Radar className="h-3.5 w-3.5 shrink-0 text-kiviAccent" />
          <h2 className="truncate whitespace-nowrap">ROM Discovery Scanner</h2>
        </div>
        <button
          type="button"
          onClick={onClose}
          aria-label="Close scanner"
          className="flex h-6 w-6 shrink-0 items-center justify-center rounded text-kiviMuted transition-colors hover:bg-kiviElevated hover:text-kiviInk"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>

      <div className="shrink-0 bg-kiviSurface px-3 py-2">
        <div className="grid grid-cols-3 gap-1 rounded border border-kiviBorder bg-kiviBg p-0.5 text-[10px]">
          <button
            type="button"
            onClick={() => setActiveTab('blind_v2')}
            className={`rounded py-1 font-semibold transition-colors ${
              activeTab === 'blind_v2'
                ? 'bg-kiviAccent text-kiviAccentFg'
                : 'text-kiviSecondary hover:text-kiviInk'
            }`}
          >
            Auto-Scan V3
          </button>
          <button
            type="button"
            onClick={() => setActiveTab('heuristics')}
            className={`rounded py-1 font-semibold transition-colors ${
              activeTab === 'heuristics'
                ? 'bg-kiviAccent text-kiviAccentFg'
                : 'text-kiviSecondary hover:text-kiviInk'
            }`}
          >
            Heuristics
          </button>
          <button
            type="button"
            onClick={() => setActiveTab('window')}
            className={`rounded py-1 font-semibold transition-colors ${
              activeTab === 'window'
                ? 'bg-kiviAccent text-kiviAccentFg'
                : 'text-kiviSecondary hover:text-kiviInk'
            }`}
          >
            16-bit Win
          </button>
        </div>
      </div>

      <div
        ref={scrollBodyRef}
        data-testid="scanner-scroll-body"
        className="min-h-0 flex-1 space-y-2.5 overflow-y-auto p-3"
        aria-live="polite"
      >
        <div className="space-y-2 rounded border border-kiviBorder/50 bg-kiviBg/40 p-2.5">
          {activeTab !== 'blind_v2' && (
            <div className="flex items-center justify-between text-xs">
              <label htmlFor="scanner-sensitivity" className="text-[11px] text-kiviSecondary">
                Sensitivity:
              </label>
              <select
                id="scanner-sensitivity"
                value={scannerSensitivity}
                onChange={(e) =>
                  onChangeSensitivity(e.target.value as 'strict' | 'balanced' | 'aggressive')
                }
                className="rounded border border-kiviBorder/70 bg-kiviSurface px-2 py-0.5 text-[11px] text-kiviInk"
              >
                <option value="strict">Strict (High Conf)</option>
                <option value="balanced">Balanced</option>
                <option value="aggressive">Aggressive (Low Threshold)</option>
              </select>
            </div>
          )}

          {activeTab === 'blind_v2' && (
            <div className="space-y-2">
              <label className="flex items-center justify-between text-[11px] text-kiviSecondary">
                <span>Include flat/unused maps</span>
                <input
                  type="checkbox"
                  data-testid="chk-scanner-include-flat"
                  checked={includeFlatBlind}
                  onChange={(e) => setIncludeFlatBlind(e.target.checked)}
                />
              </label>
              <div className="flex gap-1.5">
                <button
                  type="button"
                  disabled={!hasRomData || isBlindRunning}
                  onClick={() => void handleRunBlindV3()}
                  className="flex flex-1 items-center justify-center gap-1.5 rounded bg-kiviAccent py-1.5 text-xs font-semibold text-kiviAccentFg transition-opacity hover:opacity-90 disabled:opacity-50"
                >
                  <Layers className="h-3.5 w-3.5" />
                  <span>{isBlindRunning ? 'Scanning ROM (V3)...' : 'Run Blind V3 Auto-Scan'}</span>
                </button>
                {isBlindRunning && (
                  <button
                    type="button"
                    onClick={handleCancelBlindScan}
                    className="shrink-0 rounded border border-kiviRed/50 bg-kiviRed/10 px-2.5 py-1.5 text-[11px] font-medium text-kiviRed hover:bg-kiviRed/20"
                  >
                    Cancel
                  </button>
                )}
              </div>
              {isReportRevisionStale && (
                <div className="rounded border border-kiviWarn/50 bg-kiviWarn/15 px-2 py-1 text-[10px] text-kiviWarn">
                  ROM edited since last scan: results belong to revision #{blindV3Report?.rom_revision}. Re-run to sync.
                </div>
              )}
              <BlindV3SummaryBar
                report={blindV3Report}
                rulepackSummary={rulepackSummary}
                isBusy={isBlindRunning}
                isStale={isReportRevisionStale}
                onLoadFullProject={() => void handleLoadFullBlindProject()}
                onExport={(fmt) => void handleExportBlind(fmt)}
                onTrainFiles={(files) => void handleTrainRules(files)}
                onClearCustomRules={() => void handleClearCustomRules()}
              />
              {blindResults.length > 0 && (
                <BlindDefinitionDraftPanel
                  isDesktop={isDesktop}
                  isStale={isReportRevisionStale}
                  report={blindV3Report}
                  fallbackEntries={blindResults}
                  romSha256={romShaCandidates?.[0] ?? ''}
                  romSize={romSize > 0 ? romSize : romData?.length ?? 0}
                  onNotice={setBlindNotice}
                  onError={setBlindError}
                  onLoadDraftMaps={onAddMaps ? (maps) => onAddMaps(maps, true) : undefined}
                />
              )}
              {reviewCounts.total > 0 && (
                <div
                  data-testid="blind-review-summary-pill"
                  className="flex items-center justify-between rounded border border-kiviGreen/40 bg-kiviGreen/10 px-2 py-1 text-[10px] text-kiviInk"
                >
                  <span className="font-medium">Manual Blind Reviews (persisted)</span>
                  <span className="tabular-nums text-kiviSecondary">
                    {reviewCounts.confirmed} confirmed · {reviewCounts.rejected} rejected
                  </span>
                </div>
              )}
              {blindNotice && <p className="text-[10px] text-kiviGreen">{blindNotice}</p>}
              {blindProgress && (
                <div className="space-y-1 text-[10px]">
                  <div className="flex justify-between text-kiviSecondary">
                    <span className="truncate">{blindProgress.message}</span>
                    <span className="tabular-nums">{blindProgress.percent}%</span>
                  </div>
                  <div className="h-1.5 w-full overflow-hidden rounded bg-kiviBg">
                    <div
                      className="h-full bg-kiviAccent transition-all"
                      style={{ width: `${Math.min(100, Math.max(0, blindProgress.percent))}%` }}
                    />
                  </div>
                </div>
              )}
              {blindError && <p className="text-[10px] text-kiviRed">{blindError}</p>}
              {blindResults.length > 0 && (
                <>
                  <input
                    type="search"
                    value={blindSearchQuery}
                    onChange={(e) => setBlindSearchQuery(e.target.value)}
                    placeholder="Filter by role, offset, category..."
                    aria-label="Filter discovered tables"
                    className="w-full rounded border border-kiviBorder/70 bg-kiviSurface px-2 py-1 text-[11px] text-kiviInk placeholder:text-kiviMuted focus:border-kiviAccent focus-visible:outline-2 focus-visible:outline-kiviAccent"
                  />
                  <div className="grid grid-cols-3 gap-1 rounded border border-kiviBorder/70 bg-kiviBg p-0.5 text-[10px]">
                    {(['all', '2d', '1d'] as const).map((dim) => {
                      const count =
                        dim === 'all'
                          ? blindResults.length
                          : blindResults.filter((r) =>
                              dim === '1d'
                                ? Boolean(r.table.is_curve || r.table.rows <= 1)
                                : !r.table.is_curve && r.table.rows > 1
                            ).length;
                      return (
                        <button
                          key={dim}
                          type="button"
                          onClick={() => setBlindDimFilter(dim)}
                          className={`rounded py-0.5 font-medium uppercase transition-colors ${
                            blindDimFilter === dim
                              ? 'bg-kiviAccent text-kiviAccentFg'
                              : 'text-kiviSecondary hover:text-kiviInk'
                          }`}
                        >
                          {dim} ({count})
                        </button>
                      );
                    })}
                  </div>
                  {onAddMaps && (
                    <button
                      type="button"
                      data-testid="btn-import-visible-blind"
                      disabled={isReportRevisionStale || importableFilteredBlindResults.length === 0}
                      onClick={() => {
                        if (isReportRevisionStale) {
                          setBlindError('ROM changed after this scan completed. Run Blind V3 again before importing maps.');
                          return;
                        }
                        const mapped = importableFilteredBlindResults.map((r, i) =>
                          blindTableToMapDef(r, i)
                        );
                        onAddMaps(mapped, true);
                        setBlindNotice(
                          `Reconciled ${mapped.length} Blind V3 table(s) into Map Explorer.`
                        );
                      }}
                      className="flex w-full items-center justify-center gap-1 rounded border border-kiviAccent/30 bg-kiviAccent/12 py-1.5 text-[11px] font-semibold text-kiviAccent hover:bg-kiviAccent/20 disabled:cursor-not-allowed disabled:opacity-50"
                    >
                      <Plus className="h-3 w-3 shrink-0" />
                      <span>Import Filtered Tables to Explorer ({importableFilteredBlindResults.length})</span>
                    </button>
                  )}
                </>
              )}
            </div>
          )}

          {activeTab === 'heuristics' && (
            <div className="space-y-2">
              <button
                type="button"
                disabled={isScanning || !hasRomData}
                onClick={onRunScanner}
                className="flex w-full items-center justify-center gap-1.5 rounded bg-kiviAccent py-1.5 text-xs font-semibold text-kiviAccentFg transition-opacity hover:opacity-90 disabled:opacity-50"
              >
                <Search className="h-3.5 w-3.5" />
                <span>{isScanning ? 'Scanning Binary...' : 'Run Heuristic Auto-Scan'}</span>
              </button>
              {scanProgress && (
                <div className="space-y-1 text-[10px]">
                  <div className="flex justify-between text-kiviSecondary">
                    <span className="truncate">{scanProgress.message}</span>
                    <span className="tabular-nums">{scanProgress.percent}%</span>
                  </div>
                  <div className="h-1.5 w-full overflow-hidden rounded bg-kiviBg">
                    <div
                      className="h-full bg-kiviAccent transition-all"
                      style={{ width: `${scanProgress.percent}%` }}
                    />
                  </div>
                </div>
              )}
            </div>
          )}

          {activeTab === 'window' && (
            <div className="space-y-1.5">
              <button
                type="button"
                disabled={isWindowScanning || !hasRomData}
                onClick={onRunWindowScanner}
                className="flex w-full items-center justify-center gap-1.5 rounded border border-kiviBorder/70 bg-kiviElevated py-1.5 text-xs font-medium text-kiviInk transition-colors hover:border-kiviBorderStrong disabled:opacity-50"
              >
                <Search className="h-3.5 w-3.5 text-kiviAccent" />
                <span>{isWindowScanning ? 'Scanning windows...' : 'Scan 16-bit windows'}</span>
              </button>
              <p className="text-[10px] leading-tight text-kiviMuted">
                Separate detector - scores are on a different scale and are not comparable with the
                auto-scan results above.
              </p>
              {windowScanError && <p className="text-[10px] text-kiviRed">{windowScanError}</p>}
            </div>
          )}
        </div>

        <ScannerResultsList
          activeTab={activeTab}
          blindResults={blindResults}
          filteredBlindResults={filteredBlindResults}
          visibleBlindCount={visibleBlindCount}
          setVisibleBlindCount={setVisibleBlindCount}
          blindReviews={blindReviews}
          romShaCandidates={romShaCandidates}
          isReportRevisionStale={isReportRevisionStale}
          expandedBlindKey={expandedBlindKey}
          relationships={blindV3Report?.core.relationships ?? []}
          executionMode={executionMode}
          windowCandidates={windowCandidates}
          detectedCandidates={detectedCandidates}
          visibleHeuristicCount={visibleHeuristicCount}
          setVisibleHeuristicCount={setVisibleHeuristicCount}
          onAddMaps={onAddMaps}
          onSelectMap={handleSelectWorkspaceMap}
          workspaceMatchIndex={workspaceMatchIndex}
          scrollContainerRef={scrollBodyRef}
          onJumpToWaveform={onJumpToWaveform}
          onLoadCandidate={onLoadCandidate}
          onBlindError={setBlindError}
          onToggleExpandedBlind={handleToggleExpandedBlind}
        />
      </div>
    </DockDrawerAside>
  );
});
ScannerDrawer.displayName = 'ScannerDrawer';
