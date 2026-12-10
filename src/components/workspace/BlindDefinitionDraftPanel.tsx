import React, { useEffect, useId, useState } from 'react';
import { Activity, CheckCircle2, Download, FileCode2, FolderPlus, ShieldAlert } from 'lucide-react';
import type { MapDef } from '../../types/kivi';
import {
  blindExportToDownloadSpec,
  bridgeCorroborateDefinitionTelemetry,
  bridgeExportDefinitionDraft,
  bridgeGenerateBlindDefinitionDraft,
  bridgeVerifyDefinitionDraft,
  type BlindAutoWorkspaceReport,
  type BlindExportFormat,
  type DefinitionVerificationReport,
  type ExportLossReport,
  type KiviNativeDefinitionDocument,
} from '../../lib/bridge/scannerV3Bridge';
import { useTelemetryStore } from '../../stores/useTelemetryStore';
import { downloadBlob, downloadTextFile, exportDefinitions } from '../../lib/exportHelpers';
import {
  buildBrowserFallbackDraft,
  formatMaturityBadge,
  summarizeTelemetryHistoryForCorroboration,
  verifyBrowserFallbackDraft,
  type DraftSourceEntry,
} from './blindDraftWorkflowModel';

interface BlindDefinitionDraftPanelProps {
  isDesktop: boolean;
  isStale?: boolean;
  report?: BlindAutoWorkspaceReport | null;
  fallbackEntries?: readonly DraftSourceEntry[];
  romSha256?: string;
  romSize?: number;
  onNotice?: (msg: string) => void;
  onError?: (msg: string) => void;
  onLoadDraftMaps?: (maps: MapDef[]) => void;
}

export const BlindDefinitionDraftPanel: React.FC<BlindDefinitionDraftPanelProps> = React.memo(
  ({
    isDesktop,
    isStale = false,
    report = null,
    fallbackEntries = [],
    romSha256 = '',
    romSize = 0,
    onNotice,
    onError,
    onLoadDraftMaps,
  }) => {
    const titleInputId = useId();
    const [draft, setDraft] = useState<KiviNativeDefinitionDocument | null>(null);
    const [verification, setVerification] = useState<DefinitionVerificationReport | null>(null);
    const [lossReport, setLossReport] = useState<ExportLossReport | null>(null);
    const [busyAction, setBusyAction] = useState<string | null>(null);
    const [isExpanded, setIsExpanded] = useState(true);
    const [visibleLimit, setVisibleLimit] = useState(15);
    const telemetrySessionId = useTelemetryStore((s) => s.playbackSession?.session_id ?? null);

    useEffect(() => {
      setDraft(null);
      setVerification(null);
      setLossReport(null);
    }, [report, romSha256]);

    const hasCandidates = Boolean(report && report.core.tables.length > 0) || fallbackEntries.length > 0;
    if (!hasCandidates) {
      return null;
    }

    const handleGenerate = async () => {
      if (isStale) {
        onError?.('ROM changed after this scan completed. Re-run Blind V3 before generating a draft.');
        return;
      }
      setBusyAction('generate');
      setVerification(null);
      setLossReport(null);
      try {
        if (isDesktop && report) {
          const generated = await bridgeGenerateBlindDefinitionDraft(report);
          if (generated) {
            setDraft(generated);
            setIsExpanded(true);
            setVisibleLimit(15);
            onNotice?.(`Generated definition draft with ${generated.maps.length} map(s).`);
            return;
          }
        }
        const localDoc = buildBrowserFallbackDraft(
          report ? report.core.tables : fallbackEntries,
          romSha256,
          romSize,
          report?.core.priors.fingerprint.family || 'Unknown ECU',
          report?.core.relationships ?? []
        );
        setDraft(localDoc);
        setIsExpanded(true);
        setVisibleLimit(15);
        onNotice?.(`Generated local browser draft with ${localDoc.maps.length} map(s).`);
      } catch (err) {
        onError?.(err instanceof Error ? err.message : String(err));
      } finally {
        setBusyAction(null);
      }
    };

    const handleVerifyOffline = async () => {
      if (!draft) return;
      if (isStale) {
        onError?.('ROM changed after this scan completed. Re-run Blind V3 before verifying this draft.');
        return;
      }
      setBusyAction('verify');
      try {
        if (isDesktop) {
          const outcome = await bridgeVerifyDefinitionDraft(draft, true);
          if (outcome) {
            setDraft(outcome.draft);
            setVerification(outcome.report);
            onNotice?.(
              `Offline verification: ${outcome.report.passed_count}/${outcome.report.total_maps} passed, ${outcome.report.error_count} error(s).`
            );
            return;
          }
        }
        const clone: KiviNativeDefinitionDocument = {
          ...draft,
          maps: draft.maps.map((m) => ({ ...m })),
        };
        const rep = verifyBrowserFallbackDraft(clone, romSize);
        setDraft(clone);
        setVerification(rep);
        onNotice?.(`Local bounds check: ${rep.passed_count}/${rep.total_maps} passed.`);
      } catch (err) {
        onError?.(err instanceof Error ? err.message : String(err));
      } finally {
        setBusyAction(null);
      }
    };

    const handleCorroborateTelemetry = async () => {
      if (!draft) return;
      if (isStale) {
        onError?.('ROM changed after this scan completed. Re-run Blind V3 before corroborating this draft.');
        return;
      }
      const inputs = summarizeTelemetryHistoryForCorroboration(
        useTelemetryStore.getState().getHistorySnapshot(),
        telemetrySessionId
      );
      if (inputs.length === 0) {
        onNotice?.('Load a non-simulated recorded datalog with at least 5 samples to corroborate axes read-only.');
        return;
      }
      setBusyAction('telemetry');
      try {
        if (isDesktop) {
          const outcome = await bridgeCorroborateDefinitionTelemetry(inputs, draft);
          if (outcome) {
            setDraft(outcome.draft);
            onNotice?.(
              `Read-only telemetry check matched ${outcome.report.matched_map_count} map(s) (${outcome.report.promoted_map_count} promoted <= telemetry cap).`
            );
            return;
          }
        }
        onNotice?.('Read-only telemetry corroboration requires the desktop verification engine.');
      } catch (err) {
        onError?.(err instanceof Error ? err.message : String(err));
      } finally {
        setBusyAction(null);
      }
    };

    const handleExportDraft = async (format: BlindExportFormat) => {
      if (!draft) return;
      if (isStale) {
        onError?.('ROM changed after this scan completed. Re-run Blind V3 before exporting this draft.');
        return;
      }
      setBusyAction(`export:${format}`);
      try {
        if (isDesktop) {
          const out = await bridgeExportDefinitionDraft(format, draft, draft.title);
          if (out) {
            setLossReport(out.loss_report ?? null);
            const spec = blindExportToDownloadSpec(out);
            if (!spec) {
              onError?.(`Failed to serialize ${format} draft export.`);
              return;
            }
            if (spec.kind === 'text') {
              downloadTextFile(spec.content, spec.filename, spec.mime);
            } else {
              const buf = new ArrayBuffer(spec.bytes.byteLength);
              new Uint8Array(buf).set(spec.bytes);
              downloadBlob(new Blob([buf], { type: spec.mime }), spec.filename);
            }
            onNotice?.(`Exported ${spec.filename}`);
            return;
          }
        }

        if (format === 'kivi_json') {
          const stem = draft.title.replace(/[^A-Za-z0-9_-]+/g, '_') || 'blind_draft';
          downloadTextFile(
            JSON.stringify(draft, null, 2),
            `${stem}.kivi.json`,
            'application/json'
          );
          setLossReport({
            target_format: 'kivi_json',
            exported_map_count: draft.maps.length,
            dropped_or_downgraded_count: 0,
            is_lossless: true,
            items: [],
          });
          onNotice?.(`Exported ${stem}.kivi.json (lossless v2 draft)`);
        } else if (format === 'xdf') {
          const out = exportDefinitions(draft.workspace_maps, 'xdf', romSize || draft.rom_size);
          downloadTextFile(out.content, out.filename, out.mime);
          setLossReport({
            target_format: 'xdf',
            exported_map_count: draft.workspace_maps.length,
            dropped_or_downgraded_count: 1,
            is_lossless: false,
            items: [
              {
                severity: 'info',
                code: 'dropped_maturity_fsm',
                field_or_feature: 'maturity_state',
                message: 'Maturity states, alternatives, and duplicate links are omitted from XDF XML.',
              },
            ],
          });
          onNotice?.(`Exported ${out.filename}`);
        } else {
          onError?.('Limited A2L draft export requires the desktop backend.');
        }
      } catch (err) {
        onError?.(err instanceof Error ? err.message : String(err));
      } finally {
        setBusyAction(null);
      }
    };

    const updateDraftMapField = (
      canonicalKey: string,
      field: 'name' | 'category',
      value: string
    ) => {
      setDraft((prev) => {
        if (!prev) return prev;
        const nextMaps = prev.maps.map((item) => {
          if (item.canonical_identity.canonical_key !== canonicalKey) return item;
          const updatedDef = { ...item.map_def, [field]: value };
          return {
            ...item,
            user_edited: true,
            map_def: updatedDef,
          };
        });
        const allowedIds = new Set(prev.workspace_maps.map((m) => m.id));
        return {
          ...prev,
          maps: nextMaps,
          workspace_maps: nextMaps
            .filter(
              (m) => m.maturity !== 'rejected_or_conflicting' && allowedIds.has(m.map_def.id)
            )
            .map((m) => m.map_def),
        };
      });
    };

    const applyScalingAlternative = (canonicalKey: string, altIdx: number) => {
      setDraft((prev) => {
        if (!prev) return prev;
        const nextMaps = prev.maps.map((item) => {
          if (item.canonical_identity.canonical_key !== canonicalKey) return item;
          const alt = item.scaling_inference.alternatives?.[altIdx];
          if (!alt) return item;
          const nextMapDef: MapDef = {
            ...item.map_def,
            scaling: {
              equation: alt.equation,
              unit: alt.unit ?? '',
              decimals: alt.decimals,
            },
          };
          return {
            ...item,
            user_edited: true,
            scaling_inference: {
              ...item.scaling_inference,
              equation: alt.equation,
              unit: alt.unit ?? null,
              decimals: alt.decimals,
              is_corroborated: alt.corroborated,
            },
            map_def: nextMapDef,
          };
        });
        const allowedIds = new Set(prev.workspace_maps.map((m) => m.id));
        return {
          ...prev,
          maps: nextMaps,
          workspace_maps: nextMaps
            .filter(
              (m) => m.maturity !== 'rejected_or_conflicting' && allowedIds.has(m.map_def.id)
            )
            .map((m) => m.map_def),
        };
      });
    };

    const shownMaps = draft ? draft.maps.slice(0, visibleLimit) : [];

    return (
      <div
        data-testid="blind-definition-draft-panel"
        className="min-w-0 space-y-2 rounded border border-kiviBorder bg-kiviSurface/70 p-2 text-[11px]"
      >
        <div className="flex flex-wrap items-center justify-between gap-2">
          <button
            type="button"
            disabled={busyAction !== null || isStale}
            data-testid="btn-generate-definition-draft"
            onClick={() => void handleGenerate()}
            className="inline-flex h-7 cursor-pointer items-center gap-1 whitespace-nowrap rounded border border-kiviAccent/30 bg-kiviAccent/12 px-2.5 text-[11px] font-semibold text-kiviAccent hover:bg-kiviAccent/20 focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:cursor-not-allowed disabled:opacity-50"
          >
            <FileCode2 className="h-3 w-3 shrink-0" aria-hidden="true" />
            <span>
              {busyAction === 'generate'
                ? 'Generating Draft...'
                : draft
                  ? 'Regenerate Draft'
                  : 'Generate Definition Draft'}
            </span>
          </button>
          {draft && (
            <button
              type="button"
              onClick={() => setIsExpanded((v) => !v)}
              aria-expanded={isExpanded}
              className="inline-flex h-7 cursor-pointer items-center justify-center whitespace-nowrap rounded border border-kiviBorder bg-kiviBg px-2.5 text-[11px] text-kiviSecondary hover:text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent"
            >
              {isExpanded ? 'Hide Draft' : `Show Draft (${draft.maps.length})`}
            </button>
          )}
        </div>

        {draft && isExpanded && (
          <div className="space-y-2 border-t border-kiviBorder/60 pt-2">
            <div className="space-y-1">
              <label htmlFor={titleInputId} className="block text-[11px] font-medium text-kiviSecondary">
                Draft Definition Title
              </label>
              <input
                id={titleInputId}
                type="text"
                value={draft.title}
                onChange={(e) => setDraft({ ...draft, title: e.target.value })}
                className="w-full min-w-0 rounded border border-kiviBorder bg-kiviBg px-2 py-1 text-[11px] text-kiviInk focus:border-kiviAccent focus-visible:outline-2 focus-visible:outline-kiviAccent"
              />
              <div className="flex flex-wrap gap-2 text-[11px] text-kiviMuted tabular-nums">
                <span>Family: {draft.ecu_family}</span>
                <span>Maps: {draft.maps.length}</span>
                {draft.duplicate_summary && (
                  <span>
                    Unique: {draft.duplicate_summary.unique_canonical_count} | Dup:{' '}
                    {draft.duplicate_summary.exact_duplicate_count}
                  </span>
                )}
              </div>
            </div>

            <div className="space-y-1.5">
              <div
                data-testid="draft-workflow-actions"
                className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,136px),1fr))] gap-1.5"
              >
                <button
                  type="button"
                  disabled={busyAction !== null || isStale}
                  data-testid="btn-verify-draft-offline"
                  onClick={() => void handleVerifyOffline()}
                  className="inline-flex h-7 w-full min-w-0 cursor-pointer items-center justify-center gap-1 whitespace-nowrap rounded border border-kiviBorder bg-kiviBg px-2 text-[11px] font-medium text-kiviInk hover:border-kiviBorderStrong hover:bg-kiviElevated focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:cursor-not-allowed disabled:opacity-50"
                >
                  <CheckCircle2 className="h-3 w-3 shrink-0" aria-hidden="true" />
                  <span className="truncate">Verify Offline</span>
                </button>
                <button
                  type="button"
                  disabled={busyAction !== null || !isDesktop || isStale}
                  data-testid="btn-corroborate-telemetry"
                  title="Compare draft axes/ranges strictly read-only against recorded non-simulated datalog channels"
                  onClick={() => void handleCorroborateTelemetry()}
                  className="inline-flex h-7 w-full min-w-0 cursor-pointer items-center justify-center gap-1 whitespace-nowrap rounded border border-kiviBorder bg-kiviBg px-2 text-[11px] font-medium text-kiviInk hover:border-kiviBorderStrong hover:bg-kiviElevated focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:cursor-not-allowed disabled:opacity-50"
                >
                  <Activity className="h-3 w-3 shrink-0" aria-hidden="true" />
                  <span className="truncate">Corroborate RO Log</span>
                </button>
                {onLoadDraftMaps && (
                  <button
                    type="button"
                    disabled={busyAction !== null || isStale || draft.workspace_maps.length === 0}
                    onClick={() => onLoadDraftMaps(draft.workspace_maps)}
                    className="inline-flex h-7 w-full min-w-0 cursor-pointer items-center justify-center gap-1 whitespace-nowrap rounded border border-kiviBorder bg-kiviBg px-2 text-[11px] font-medium text-kiviInk hover:border-kiviBorderStrong hover:bg-kiviElevated focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:cursor-not-allowed disabled:opacity-50"
                  >
                    <FolderPlus className="h-3 w-3 shrink-0" aria-hidden="true" />
                    <span className="truncate">Load Draft Maps</span>
                  </button>
                )}
              </div>
              <div
                data-testid="draft-export-actions"
                className="grid grid-cols-3 gap-1.5"
              >
                <button
                  type="button"
                  disabled={busyAction !== null || isStale}
                  data-testid="btn-export-draft-kivi-json"
                  onClick={() => void handleExportDraft('kivi_json')}
                  className="inline-flex h-7 w-full min-w-0 cursor-pointer items-center justify-center gap-1 whitespace-nowrap rounded border border-kiviBorder bg-kiviBg px-1.5 text-[11px] text-kiviInk hover:border-kiviBorderStrong hover:bg-kiviElevated focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:cursor-not-allowed disabled:opacity-50"
                >
                  <Download className="h-3 w-3 shrink-0" aria-hidden="true" />
                  <span className="truncate">.kivi.json</span>
                </button>
                <button
                  type="button"
                  disabled={busyAction !== null || isStale}
                  data-testid="btn-export-draft-xdf"
                  onClick={() => void handleExportDraft('xdf')}
                  className="inline-flex h-7 w-full min-w-0 cursor-pointer items-center justify-center gap-1 whitespace-nowrap rounded border border-kiviBorder bg-kiviBg px-1.5 text-[11px] text-kiviInk hover:border-kiviBorderStrong hover:bg-kiviElevated focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:cursor-not-allowed disabled:opacity-50"
                >
                  <Download className="h-3 w-3 shrink-0" aria-hidden="true" />
                  <span className="truncate">.xdf</span>
                </button>
                <button
                  type="button"
                  disabled={busyAction !== null || !isDesktop || isStale}
                  data-testid="btn-export-draft-a2l"
                  title={
                    isDesktop
                      ? 'Export limited ASAP2 A2L draft (includes loss report)'
                      : 'A2L export requires the desktop backend'
                  }
                  onClick={() => void handleExportDraft('a2l_draft')}
                  className="inline-flex h-7 w-full min-w-0 cursor-pointer items-center justify-center gap-1 whitespace-nowrap rounded border border-kiviBorder bg-kiviBg px-1.5 text-[11px] text-kiviInk hover:border-kiviBorderStrong hover:bg-kiviElevated focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:cursor-not-allowed disabled:opacity-50"
                >
                  <Download className="h-3 w-3 shrink-0" aria-hidden="true" />
                  <span className="truncate">.a2l Draft</span>
                </button>
              </div>
            </div>

            {verification && (
              <div
                data-testid="draft-verification-summary"
                className={`space-y-1 rounded border p-1.5 text-[11px] ${
                  verification.error_count > 0
                    ? 'border-kiviRed/50 bg-kiviRed/10 text-kiviInk'
                    : 'border-kiviWarn/50 bg-kiviWarn/15 text-kiviInk'
                }`}
              >
                <div className="flex flex-wrap items-center justify-between gap-2 font-semibold">
                  <span>
                    Verification: {verification.passed_count}/{verification.total_maps} passed
                  </span>
                  <span className="tabular-nums">
                    {verification.warning_count} warn | {verification.error_count} err
                  </span>
                </div>
                {verification.issues && verification.issues.length > 0 && (
                  <ul className="max-h-24 space-y-0.5 overflow-y-auto text-[11px] text-kiviSecondary">
                    {verification.issues.slice(0, 8).map((iss, idx) => (
                      <li key={`${iss.code}-${iss.map_id ?? 'doc'}-${idx}`}>
                        [{iss.severity.toUpperCase()}] {iss.message}
                      </li>
                    ))}
                  </ul>
                )}
              </div>
            )}

            {lossReport && (
              <div
                data-testid="draft-export-loss-report"
                className="space-y-1 rounded border border-kiviBorder bg-kiviBg p-1.5 text-[11px]"
              >
                <div className="flex items-center gap-1 font-semibold text-kiviInk">
                  <ShieldAlert className="h-3 w-3 shrink-0 text-kiviWarn" aria-hidden="true" />
                  <span>
                    Export ({lossReport.target_format}):{' '}
                    {lossReport.is_lossless
                      ? 'Lossless v2 draft'
                      : `${lossReport.dropped_or_downgraded_count} loss disclosure(s)`}
                  </span>
                </div>
                {lossReport.items && lossReport.items.length > 0 && (
                  <ul className="space-y-0.5 text-[11px] text-kiviSecondary">
                    {lossReport.items.map((item) => (
                      <li key={item.code}>{item.message}</li>
                    ))}
                  </ul>
                )}
              </div>
            )}

            <div className="max-h-64 space-y-1.5 overflow-y-auto pr-0.5">
              {shownMaps.map((item) => {
                const ck = item.canonical_identity.canonical_key;
                const badge = formatMaturityBadge(item.maturity);
                const nameId = `draft-name-${ck}`;
                const catId = `draft-cat-${ck}`;
                return (
                  <div
                    key={ck}
                    className="space-y-1 rounded border border-kiviBorder/80 bg-kiviBg p-1.5"
                  >
                    <div className="flex flex-wrap items-center justify-between gap-1">
                      <span
                        data-testid="draft-maturity-badge"
                        title={badge.tooltip}
                        className={`rounded border px-1.5 py-0.5 text-[11px] font-semibold ${badge.className}`}
                      >
                        {badge.label}
                      </span>
                      <span className="break-words text-[11px] text-kiviMuted tabular-nums">
                        0x{item.map_def.address.toString(16).toUpperCase()} ({item.map_def.rows}x
                        {item.map_def.cols}) | Eq: {item.scaling_inference.equation}{' '}
                        {item.scaling_inference.unit
                          ? `[${item.scaling_inference.unit}]`
                          : '[unit uncorroborated]'}
                      </span>
                    </div>
                    <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,165px),1fr))] gap-1.5">
                      <div className="min-w-0">
                        <label htmlFor={nameId} className="block text-[11px] text-kiviMuted">
                          Draft Label
                        </label>
                        <input
                          id={nameId}
                          type="text"
                          value={item.map_def.name}
                          onChange={(e) => updateDraftMapField(ck, 'name', e.target.value)}
                          className="w-full min-w-0 rounded border border-kiviBorder/70 bg-kiviSurface px-1.5 py-0.5 text-[11px] text-kiviInk focus:border-kiviAccent focus-visible:outline-2 focus-visible:outline-kiviAccent"
                        />
                      </div>
                      <div className="min-w-0">
                        <label htmlFor={catId} className="block text-[11px] text-kiviMuted">
                          Category Group
                        </label>
                        <input
                          id={catId}
                          type="text"
                          value={item.map_def.category}
                          onChange={(e) => updateDraftMapField(ck, 'category', e.target.value)}
                          className="w-full min-w-0 rounded border border-kiviBorder/70 bg-kiviSurface px-1.5 py-0.5 text-[11px] text-kiviInk focus:border-kiviAccent focus-visible:outline-2 focus-visible:outline-kiviAccent"
                        />
                      </div>
                    </div>
                    {item.scaling_inference.alternatives &&
                      item.scaling_inference.alternatives.length > 0 && (
                        <div className="flex flex-wrap items-center gap-1 text-[11px] text-kiviSecondary">
                          <span>Scaling alt:</span>
                          {item.scaling_inference.alternatives.map((alt, idx) => (
                            <button
                              key={`${ck}-alt-${idx}`}
                              type="button"
                              title={alt.rationale}
                              onClick={() => applyScalingAlternative(ck, idx)}
                              className="cursor-pointer rounded border border-kiviBorder bg-kiviSurface px-1.5 py-0.5 text-[11px] text-kiviInk hover:border-kiviAccent/60 focus-visible:outline-2 focus-visible:outline-kiviAccent"
                            >
                              {alt.equation}
                              {alt.unit ? ` (${alt.unit})` : ''}
                            </button>
                          ))}
                        </div>
                      )}
                  </div>
                );
              })}
            </div>

            {draft.maps.length > shownMaps.length && (
              <button
                type="button"
                onClick={() => setVisibleLimit((n) => n + 15)}
                className="w-full cursor-pointer rounded border border-kiviBorder bg-kiviBg py-1 text-[11px] text-kiviSecondary hover:border-kiviAccent hover:text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent"
              >
                Show +15 ({draft.maps.length - shownMaps.length} remaining)
              </button>
            )}
          </div>
        )}
      </div>
    );
  }
);
BlindDefinitionDraftPanel.displayName = 'BlindDefinitionDraftPanel';
