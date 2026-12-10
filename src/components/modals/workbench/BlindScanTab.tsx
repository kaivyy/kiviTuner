import React from 'react';
import type { MapDef } from '../../../types/kivi';
import {
  applyBlindReviewToConfirmation,
  blindCandidateRowKey,
  countBlindReviews,
  findMatchingBlindReview,
  resolveStoreRomShaCandidates,
} from '../../../lib/blindReviewModel';
import { isAcceptedClassification } from '../../../lib/ruleMatchingContract';
import { useBlindScanStore } from '../../../stores/useBlindScanStore';
import { useMapStore } from '../../../stores/useMapStore';
import { EvidenceProvenanceDrawer, MapConfirmationBadge } from '../../common/EvidenceProvenanceDrawer';
import { useFloatingWindowContext } from '../../layout/FloatingWindow';
import { BlindReviewActionControls } from '../../workspace/BlindReviewActionControls';
import { BlindCandidateMetaRow } from '../../workspace/BlindCandidateMetaRow';
import { BlindDefinitionDraftPanel } from '../../workspace/BlindDefinitionDraftPanel';
import { isDesktopApp } from '../../../lib/bridge/romBridge';
import type { BlindAutoWorkspaceReport } from '../../../lib/bridge/scannerV3Bridge';
import {
  buildWorkspaceMapMatchIndex,
  findMatchingWorkspaceMap,
  matchBlindCandidateToDefinitions,
} from '../../../lib/blindDefinitionMatch';
import {
  blindTableToMapDef,
  filterCleanBlindEntriesForWorkspace,
  formatBlindFallbackName,
  formatBlindHexAddress,
  isGenericFallbackEntry,
  type ClassifiedBlindEntry,
} from '../calibrationWorkbenchController';

export interface BlindScanTabProps {
  busy: boolean;
  includeCurves: boolean;
  include8bit: boolean;
  include32bit: boolean;
  includeFlat: boolean;
  maxTables: number | undefined;
  blindResults: ClassifiedBlindEntry[];
  blindV3Report?: BlindAutoWorkspaceReport | null;
  workspaceMaps?: MapDef[];
  forceCompact?: boolean;
  onSetIncludeCurves: (v: boolean) => void;
  onSetInclude8bit: (v: boolean) => void;
  onSetInclude32bit: (v: boolean) => void;
  onSetIncludeFlat: (v: boolean) => void;
  onSetMaxTables: (v: number | undefined) => void;
  onRunScan: () => void;
  onLoadFullProject?: () => void;
  onAddMaps: (newMaps: MapDef[], selectFirst?: boolean) => void;
  onSelectMap: (mapId: string) => void;
  onInfo: (msg: string) => void;
  /** Separate channel so draft failures are not painted in the green info banner. */
  onError?: (msg: string) => void;
}

export const BlindScanTab: React.FC<BlindScanTabProps> = React.memo(({
  busy,
  includeCurves,
  include8bit,
  include32bit,
  includeFlat,
  maxTables,
  blindResults,
  blindV3Report = null,
  workspaceMaps,
  forceCompact,
  onSetIncludeCurves,
  onSetInclude8bit,
  onSetInclude32bit,
  onSetIncludeFlat,
  onSetMaxTables,
  onRunScan,
  onLoadFullProject,
  onAddMaps,
  onSelectMap,
  onInfo,
  onError,
}) => {
  const [visibleLimit, setVisibleLimit] = React.useState(80);
  const [expandedRowKey, setExpandedRowKey] = React.useState<string | null>(null);
  const { width: windowWidth, isCompact } = useFloatingWindowContext();
  const compactMode = forceCompact ?? (isCompact || windowWidth < 760);
  const executionMode = useMapStore((s) => s.executionMode);
  const romData = useMapStore((s) => s.romData);
  const romSize = useMapStore((s) => s.romSize);
  const romRevision = useMapStore((s) => s.romRevision);
  const activeDocId = useMapStore((s) => s.activeDocId);
  const originalRomData = useMapStore((s) => s.originalRomData);
  const scanSnapshotRev = useBlindScanStore((s) => s.snapshotRev);
  const isReportRevisionStale =
    blindV3Report !== null
      ? blindV3Report.is_stale ||
        (scanSnapshotRev !== null
          ? scanSnapshotRev.docId !== activeDocId || scanSnapshotRev.romRevision !== romRevision
          : blindV3Report.rom_revision !== romRevision)
      : blindResults.length > 0 &&
        scanSnapshotRev !== null &&
        (scanSnapshotRev.docId !== activeDocId || scanSnapshotRev.romRevision !== romRevision);
  const baselineRomSha256 = useMapStore((s) => s.baselineRomSha256);
  const hashes = useMapStore((s) => s.hashes);
  const blindReviews = useMapStore((s) => s.blindReviews);
  const storeMaps = useMapStore((s) => s.maps);
  const effectiveWorkspaceMaps = workspaceMaps ?? storeMaps;
  const workspaceMatchIndex = React.useMemo(
    () => buildWorkspaceMapMatchIndex(effectiveWorkspaceMaps),
    [effectiveWorkspaceMaps]
  );

  React.useEffect(() => {
    setVisibleLimit(80);
  }, [blindResults]);
  const romShaCandidates = React.useMemo(
    () =>
      resolveStoreRomShaCandidates(
        originalRomData,
        romData,
        hashes?.sha256,
        baselineRomSha256
      ),
    [originalRomData, romData, hashes?.sha256, baselineRomSha256]
  );
  const reviewCounts = React.useMemo(() => countBlindReviews(blindReviews), [blindReviews]);
  const shownResults = blindResults.slice(0, visibleLimit);
  const seenRowKeys = new Map<string, number>();
  const hasFullProjectAction = Boolean(blindV3Report && onLoadFullProject);
  const relationships = blindV3Report?.core.relationships;
  const cleanResults = React.useMemo(
    () => filterCleanBlindEntriesForWorkspace(blindResults, relationships),
    [blindResults, relationships]
  );

  const handleLoadFull = onLoadFullProject;
  const handleAddAll = () => {
    if (isReportRevisionStale) {
      onInfo('ROM changed after this scan completed. Run Auto-Scan V3 again before importing maps.');
      return;
    }
    onAddMaps(
      cleanResults.map((entry, i) => blindTableToMapDef(entry, i)),
      true
    );
    onInfo(`Reconciled ${cleanResults.length} clean auto-detected map(s) into Map Explorer.`);
  };

  const renderCandidateSections = () =>
    shownResults.map((entry, idx) => {
      const t = entry.table;
      const manualReview = findMatchingBlindReview(blindReviews, t, romShaCandidates);
      const effectiveConfirmation = applyBlindReviewToConfirmation(
        t,
        entry.confirmation,
        manualReview
      );
      const dtypeStr =
        t.is_float && t.cell_bits === 32
          ? 'f32'
          : `${t.is_signed ? 'i' : 'u'}${t.cell_bits}`;
      const dimKind = t.is_curve || t.rows <= 1 ? '1D' : '2D';
      const addrHex = formatBlindHexAddress(t.address);
      const isGenericSuspected = isGenericFallbackEntry(entry.classification);
      const fallbackDisplayName =
        entry.normalized_label?.normalized_display_name?.trim() ||
        (!/^(Table|Curve|Map)[\s_@0-9x]/i.test(t.label)
          ? t.label
          : formatBlindFallbackName(t, dtypeStr.toUpperCase()));
      const axisHint =
        t.x_axis?.suggested_unit || t.y_axis?.suggested_unit
          ? ` | ${[
              t.x_axis?.suggested_unit || (t.x_axis ? 'X' : ''),
              t.y_axis?.suggested_unit || (t.y_axis ? 'Y' : ''),
            ]
              .filter(Boolean)
              .join('x')}`
          : '';
      const detectorHint = t.detector_source ? ` | ${t.detector_source}` : '';
      const metaLine = `[${Math.round(t.raw_min)}..${Math.round(t.raw_max)}]${axisHint}${detectorHint}`;
      const rowKey = blindCandidateRowKey(
        t,
        seenRowKeys,
        entry.canonical_identity?.canonical_key
      );
      const isProvOpen = expandedRowKey === rowKey;
      const defMatch = matchBlindCandidateToDefinitions(entry, workspaceMatchIndex);
      const existingWsMap = findMatchingWorkspaceMap(entry, workspaceMatchIndex);

      const primaryLabel =
        defMatch?.kind === 'exact'
          ? defMatch.isAlreadyLinked
            ? 'Open Def'
            : 'Link & Open'
          : existingWsMap
            ? 'Open Map'
            : 'Add & Open';

      const handlePrimaryAction = () => {
        if (defMatch?.kind === 'exact' && defMatch.isAlreadyLinked) {
          onSelectMap(defMatch.map.id);
          return;
        }
        if (existingWsMap && defMatch?.kind !== 'exact') {
          onSelectMap(existingWsMap.id);
          return;
        }
        if (isReportRevisionStale) {
          onInfo('ROM changed after this scan completed. Run Auto-Scan V3 again before adding maps.');
          return;
        }
        const m = blindTableToMapDef(entry, idx);
        onAddMaps([m], true);
      };

      const proposalContent = (
        <div className="min-w-0">
          {entry.classification?.status === 'conflict' ? (
            <div
              className="space-y-0.5"
              title={[
                entry.classification.rationale,
                entry.classification.competing_rule_ids?.length
                  ? `Competing: ${entry.classification.competing_rule_ids.join(', ')}`
                  : '',
              ]
                .filter(Boolean)
                .join(' | ')}
            >
              <span className="inline-block max-w-full break-words rounded border border-kiviRed/50 bg-kiviRed/10 px-1.5 py-0.5 text-[10px] font-semibold text-kiviRed">
                Conflict: {entry.classification.role_name}
              </span>
              <div className="break-words text-[10px] text-kiviMuted">{t.label}</div>
            </div>
          ) : entry.classification?.status === 'ambiguous' ? (
            <div
              className="space-y-0.5"
              title={[
                entry.classification.rationale,
                entry.classification.competing_rule_ids?.length
                  ? `Competing: ${entry.classification.competing_rule_ids.join(', ')}`
                  : '',
              ]
                .filter(Boolean)
                .join(' | ')}
            >
              <span className="inline-block max-w-full break-words rounded border border-kiviWarn/50 bg-kiviWarn/15 px-1.5 py-0.5 text-[10px] font-semibold text-kiviWarn">
                Ambiguous: {entry.classification.role_name}
              </span>
              <div className="break-words text-[10px] text-kiviMuted">{t.label}</div>
            </div>
          ) : isAcceptedClassification(entry.classification) && entry.classification ? (
            <div className="flex flex-wrap items-center gap-1">
              <span className="rounded border border-kiviWarn/40 bg-kiviWarn/15 px-1.5 py-0.5 text-[10px] text-kiviWarn">
                {entry.classification.role_name}
              </span>
              {isGenericSuspected && (
                <span className="rounded border border-kiviBorder bg-kiviSurface px-1 py-0.5 text-[9px] text-kiviSecondary">
                  Suspected
                </span>
              )}
              {entry.classification.unit && (
                <span className="text-kiviMuted">({entry.classification.unit})</span>
              )}
            </div>
          ) : (
            <span className="break-words text-kiviMuted">{fallbackDisplayName}</span>
          )}
          {!compactMode && effectiveConfirmation && (
            <div className="mt-1">
              <MapConfirmationBadge outcome={effectiveConfirmation.outcome} compact />
            </div>
          )}
          {compactMode && (
            <div className="mt-1 break-words text-[10px] text-kiviMuted">{metaLine}</div>
          )}
          <div className="mt-1">
            <BlindCandidateMetaRow
              canonicalKey={entry.canonical_identity?.canonical_key}
              relationships={relationships}
              isColumnMajor={
                entry.canonical_identity?.is_column_major ??
                entry.structure_diagnostics?.is_column_major
              }
              majorStrideBits={t.major_stride_bits}
            />
          </div>
          {defMatch && (
            <div className="mt-1">
              <button
                type="button"
                data-testid={`btn-workbench-def-match-${idx}`}
                onClick={() => onSelectMap(defMatch.map.id)}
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
        </div>
      );

      const actionControlsNode = (
        <div className={compactMode ? 'w-full min-w-0 space-y-1.5' : 'ml-auto w-[208px] space-y-1'}>
          <div
            className={`grid w-full ${compactMode ? 'gap-1.5' : 'gap-1'} ${
              effectiveConfirmation ? 'grid-cols-2' : 'grid-cols-1'
            }`}
          >
            <button
              type="button"
              disabled={
                isReportRevisionStale &&
                !(defMatch?.kind === 'exact' && defMatch.isAlreadyLinked) &&
                !(existingWsMap && defMatch?.kind !== 'exact')
              }
              onClick={handlePrimaryAction}
              className={`inline-flex w-full min-w-0 cursor-pointer items-center justify-center whitespace-nowrap rounded border border-kiviBorder/70 bg-kiviElevated px-2 text-[10px] font-medium text-kiviInk hover:border-kiviAccent focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:cursor-not-allowed disabled:opacity-50 ${
                compactMode ? 'h-7' : 'h-[26px]'
              }`}
            >
              <span className="truncate">{primaryLabel}</span>
            </button>
            {effectiveConfirmation && (
              <button
                type="button"
                data-testid={`btn-workbench-blind-provenance-${idx}`}
                aria-expanded={isProvOpen}
                onClick={() => setExpandedRowKey((prev) => (prev === rowKey ? null : rowKey))}
                className={`inline-flex w-full min-w-0 cursor-pointer items-center justify-center whitespace-nowrap rounded border border-kiviBorder/70 bg-kiviBg px-2 text-[10px] font-medium text-kiviSecondary hover:border-kiviAccent hover:text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent ${
                  compactMode ? 'h-7' : 'h-[26px]'
                }`}
              >
                <span className="truncate">{isProvOpen ? 'Hide' : 'Provenance'}</span>
              </button>
            )}
          </div>
          <BlindReviewActionControls
            index={idx}
            table={t}
            review={manualReview}
            compact
            layout="grid"
            disabled={isReportRevisionStale}
            onError={(msg) => (onError ?? onInfo)(msg)}
          />
        </div>
      );

      const provenanceNode =
        effectiveConfirmation && isProvOpen ? (
          <div className="w-full min-w-0 max-w-full overflow-hidden">
            <EvidenceProvenanceDrawer
              title={effectiveConfirmation.map_name || t.label}
              subtitle={`0x${addrHex} (${t.rows}x${t.cols})`}
              mapReport={effectiveConfirmation}
              executionMode={executionMode}
            />
          </div>
        ) : null;

      if (compactMode) {
        return (
          <div
            key={rowKey}
            className="min-w-0 space-y-2 rounded border border-kiviBorder bg-kiviSurface/40 p-2.5 text-[11px] tabular-nums"
          >
            <div className="flex flex-wrap items-center justify-between gap-1.5">
              <div className="flex flex-wrap items-center gap-1.5">
                <span className="font-mono font-semibold text-kiviAccent">0x{addrHex}</span>
                <span className="text-kiviInk">
                  {t.rows}x{t.cols}
                </span>
                <span className="rounded bg-kiviElevated px-1 py-0.5 text-[9px] text-kiviMuted">
                  {dimKind}
                </span>
                <span className="text-kiviSecondary">
                  {dtypeStr} {t.little_endian ? 'LE' : 'BE'}
                </span>
              </div>
              {effectiveConfirmation && (
                <MapConfirmationBadge outcome={effectiveConfirmation.outcome} compact />
              )}
            </div>
            {proposalContent}
            <div className="border-t border-kiviBorder/50 pt-2">{actionControlsNode}</div>
            {provenanceNode && <div className="pt-1">{provenanceNode}</div>}
          </div>
        );
      }

      return (
        <React.Fragment key={rowKey}>
          <tr className="border-t border-kiviBorder align-top">
            <td className="px-2 py-2 font-mono text-kiviAccent">0x{addrHex}</td>
            <td className="px-2 py-2">
              {t.rows}x{t.cols}{' '}
              <span className="ml-1 rounded bg-kiviElevated px-1 py-0.5 text-[9px] text-kiviMuted">
                {dimKind}
              </span>
            </td>
            <td className="break-words px-2 py-2">
              {dtypeStr} {t.little_endian ? 'LE' : 'BE'}
              <div className="text-[9px] text-kiviMuted">{metaLine}</div>
            </td>
            <td className="min-w-0 px-2 py-2">{proposalContent}</td>
            <td className="px-2 py-2 text-right">{actionControlsNode}</td>
          </tr>
          {provenanceNode && (
            <tr className="border-t border-kiviBorder/60 bg-kiviBg">
              <td colSpan={5} className="max-w-0 p-2">
                {provenanceNode}
              </td>
            </tr>
          )}
        </React.Fragment>
      );
    });

  return (
  <div className="min-w-0 space-y-3">
    {isReportRevisionStale && (
      <div
        data-testid="workbench-blind-stale-banner"
        className="rounded border border-kiviWarn/50 bg-kiviWarn/15 px-2 py-1 text-[10px] text-kiviWarn"
      >
        ROM edited since last scan: results belong to revision #
        {blindV3Report?.rom_revision}. Re-run Auto-Scan V3 to sync.
      </div>
    )}
    <div className="space-y-2.5 rounded border border-kiviBorder bg-kiviSurface p-3">
      <div className="flex flex-wrap items-center gap-x-3.5 gap-y-1.5">
        <label className="flex cursor-pointer items-center gap-1.5 whitespace-nowrap text-kiviSecondary">
          <input
            type="checkbox"
            checked={includeCurves}
            onChange={(e) => onSetIncludeCurves(e.target.checked)}
          />
          <span>1D Curves</span>
        </label>
        <label className="flex cursor-pointer items-center gap-1.5 whitespace-nowrap text-kiviSecondary">
          <input
            type="checkbox"
            checked={include8bit}
            onChange={(e) => onSetInclude8bit(e.target.checked)}
          />
          <span>8-Bit Tables</span>
        </label>
        <label className="flex cursor-pointer items-center gap-1.5 whitespace-nowrap text-kiviSecondary">
          <input
            type="checkbox"
            checked={include32bit}
            onChange={(e) => onSetInclude32bit(e.target.checked)}
          />
          <span>32-Bit Tables</span>
        </label>
        <label className="flex cursor-pointer items-center gap-1.5 whitespace-nowrap text-kiviSecondary">
          <input
            type="checkbox"
            checked={includeFlat}
            onChange={(e) => onSetIncludeFlat(e.target.checked)}
          />
          <span>Include Flat</span>
        </label>
        <label className="flex cursor-pointer items-center gap-1.5 whitespace-nowrap text-kiviSecondary">
          <input
            type="checkbox"
            checked={maxTables === undefined}
            onChange={(e) => onSetMaxTables(e.target.checked ? undefined : 500)}
          />
          <span>Dynamic (No Cap)</span>
        </label>
        {maxTables !== undefined && (
          <label className="flex items-center gap-1.5 whitespace-nowrap text-kiviSecondary">
            <span>Limit</span>
            <input
              type="number"
              min={1}
              value={maxTables}
              onChange={(e) => {
                const v = Number(e.target.value);
                onSetMaxTables(Number.isFinite(v) && v >= 1 ? Math.floor(v) : 1);
              }}
              className="w-20 rounded border border-kiviBorder bg-kiviBg px-2 py-0.5 text-kiviInk tabular-nums focus:border-kiviAccent focus-visible:outline-2 focus-visible:outline-kiviAccent"
            />
          </label>
        )}
      </div>

      {compactMode ? (
        <div
          data-testid="workbench-blind-action-bar"
          className="space-y-1.5 border-t border-kiviBorder/60 pt-2.5"
        >
          <button
            type="button"
            disabled={busy}
            onClick={onRunScan}
            className="inline-flex h-8 w-full cursor-pointer items-center justify-center whitespace-nowrap rounded bg-kiviAccent/20 px-3 font-medium text-kiviAccent hover:bg-kiviAccent/30 focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:cursor-not-allowed disabled:opacity-50"
          >
            {busy ? 'Scanning (V3)...' : 'Run Blind V3 Auto-Scan'}
          </button>
          {blindResults.length > 0 && (
            <div className={`grid w-full gap-1.5 ${hasFullProjectAction ? 'grid-cols-2' : 'grid-cols-1'}`}>
              {hasFullProjectAction && (
                <button
                  type="button"
                  disabled={busy || isReportRevisionStale}
                  onClick={handleLoadFull}
                  title={`Load Full Project (${cleanResults.length} + Lim/DTC)`}
                  className="inline-flex h-7 w-full min-w-0 cursor-pointer items-center justify-center rounded border border-kiviAccent/50 bg-kiviAccent/20 px-2 font-medium text-kiviAccent hover:bg-kiviAccent/30 focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:cursor-not-allowed disabled:opacity-50"
                >
                  <span className="truncate">Load Full Project ({cleanResults.length} + Lim/DTC)</span>
                </button>
              )}
              <button
                type="button"
                disabled={busy || isReportRevisionStale || cleanResults.length === 0}
                onClick={handleAddAll}
                title={`Add All (${cleanResults.length})`}
                className="inline-flex h-7 w-full min-w-0 cursor-pointer items-center justify-center rounded border border-kiviAccent/40 bg-kiviAccent/15 px-2 font-medium text-kiviAccent hover:bg-kiviAccent/25 focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:cursor-not-allowed disabled:opacity-50"
              >
                <span className="truncate">Add All ({cleanResults.length})</span>
              </button>
            </div>
          )}
          {reviewCounts.total > 0 && (
            <div
              data-testid="workbench-blind-review-summary"
              className="flex w-full items-center justify-center rounded border border-kiviGreen/40 bg-kiviGreen/10 px-2 py-1 text-[10px] text-kiviInk tabular-nums"
            >
              Reviewed: {reviewCounts.confirmed} confirmed · {reviewCounts.rejected} rejected
            </div>
          )}
        </div>
      ) : (
        <div
          data-testid="workbench-blind-action-bar"
          className="flex flex-wrap items-center justify-between gap-2 border-t border-kiviBorder/60 pt-2.5"
        >
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={busy}
              onClick={onRunScan}
              className="inline-flex h-7 min-w-[172px] shrink-0 cursor-pointer items-center justify-center whitespace-nowrap rounded bg-kiviAccent/20 px-3 font-medium text-kiviAccent hover:bg-kiviAccent/30 focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:cursor-not-allowed disabled:opacity-50"
            >
              {busy ? 'Scanning (V3)...' : 'Run Blind V3 Auto-Scan'}
            </button>
            {reviewCounts.total > 0 && (
              <span
                data-testid="workbench-blind-review-summary"
                className="inline-flex h-7 items-center whitespace-nowrap rounded border border-kiviGreen/40 bg-kiviGreen/10 px-2 text-[10px] text-kiviInk tabular-nums"
              >
                Reviewed: {reviewCounts.confirmed} confirmed · {reviewCounts.rejected} rejected
              </span>
            )}
          </div>
          {blindResults.length > 0 && (
            <div className="flex flex-wrap items-center justify-end gap-1.5">
              {hasFullProjectAction && (
                <button
                  type="button"
                  disabled={busy || isReportRevisionStale}
                  onClick={handleLoadFull}
                  className="inline-flex h-7 cursor-pointer items-center justify-center whitespace-nowrap rounded border border-kiviAccent/50 bg-kiviAccent/20 px-2.5 font-medium text-kiviAccent hover:bg-kiviAccent/30 focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:cursor-not-allowed disabled:opacity-50"
                >
                  Load Full Project ({cleanResults.length} + Lim/DTC)
                </button>
              )}
              <button
                type="button"
                disabled={busy || isReportRevisionStale || cleanResults.length === 0}
                onClick={handleAddAll}
                className="inline-flex h-7 cursor-pointer items-center justify-center whitespace-nowrap rounded border border-kiviAccent/40 bg-kiviAccent/15 px-2.5 font-medium text-kiviAccent hover:bg-kiviAccent/25 focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:cursor-not-allowed disabled:opacity-50"
              >
                Add All ({cleanResults.length})
              </button>
            </div>
          )}
        </div>
      )}
    </div>

    {blindResults.length === 0 ? (
      <p className="text-kiviMuted">
        Run Auto-Scan + Classifier on a loaded ROM to detect non-overlapping 2D/1D tables and group
        them into structured Map Explorer folders.
      </p>
    ) : (
      <div className="min-w-0 space-y-2">
        <BlindDefinitionDraftPanel
          isDesktop={isDesktopApp()}
          isStale={isReportRevisionStale}
          report={blindV3Report}
          fallbackEntries={blindResults}
          romSha256={romShaCandidates?.[0] ?? ''}
          romSize={romSize > 0 ? romSize : romData?.length ?? 0}
          onNotice={onInfo}
          onError={onError ?? onInfo}
          onLoadDraftMaps={(maps) => onAddMaps(maps, true)}
        />
        <div className="min-w-0 overflow-hidden rounded border border-kiviBorder">
          {compactMode ? (
            <div data-testid="workbench-blind-compact-list" className="min-w-0 space-y-2 p-2">
              {renderCandidateSections()}
            </div>
          ) : (
            <div className="min-w-0 overflow-x-auto">
              <table className="w-full table-fixed text-left text-[11px] tabular-nums">
                <thead className="bg-kiviSurface text-kiviMuted">
                  <tr>
                    <th className="w-[74px] px-2 py-1.5">Offset</th>
                    <th className="w-[76px] px-2 py-1.5">Shape</th>
                    <th className="w-[140px] px-2 py-1.5">Type</th>
                    <th className="px-2 py-1.5">Classification Proposal</th>
                    <th className="w-[224px] px-2 py-1.5 text-right">Action</th>
                  </tr>
                </thead>
                <tbody className="text-kiviInk">{renderCandidateSections()}</tbody>
              </table>
            </div>
          )}
          {blindResults.length > shownResults.length && (
            <div className="flex flex-wrap items-center justify-between gap-2 border-t border-kiviBorder bg-kiviSurface px-3 py-1.5 text-[11px] text-kiviSecondary">
              <span className="tabular-nums">
                Showing {shownResults.length} of {blindResults.length} tables
              </span>
              <div className={compactMode ? 'grid w-full grid-cols-2 gap-1.5' : 'flex items-center gap-2'}>
                <button
                  type="button"
                  onClick={() => setVisibleLimit((n) => n + 80)}
                  className="inline-flex h-7 cursor-pointer items-center justify-center whitespace-nowrap rounded border border-kiviBorder bg-kiviBg px-2.5 text-kiviInk hover:border-kiviAccent focus-visible:outline-2 focus-visible:outline-kiviAccent"
                >
                  Show +80
                </button>
                <button
                  type="button"
                  onClick={() => setVisibleLimit(blindResults.length)}
                  className="inline-flex h-7 cursor-pointer items-center justify-center whitespace-nowrap rounded border border-kiviAccent/40 bg-kiviAccent/15 px-2.5 text-kiviAccent hover:bg-kiviAccent/25 focus-visible:outline-2 focus-visible:outline-kiviAccent"
                >
                  Show All
                </button>
              </div>
            </div>
          )}
        </div>
      </div>
    )}
  </div>
  );
});
BlindScanTab.displayName = 'BlindScanTab';
