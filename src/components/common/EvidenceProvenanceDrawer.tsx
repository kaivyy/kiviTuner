import React, { useEffect, useState } from 'react';
import {
  AlertTriangle,
  CheckCircle2,
  Cpu,
  HelpCircle,
  Info,
  ShieldAlert,
  ShieldCheck,
  X,
} from 'lucide-react';
import {
  ALL_CONFIDENCE_DIMENSIONS,
  type AnalysisExecutionMode,
  type ConfidenceProfile,
  type DefinitionCompatibilityReport,
  type DimensionConfidence,
  type EvidenceRecord,
  type MapConfirmationOutcome,
  type MapConfirmationReport,
  type McuArchitectureAssessment,
} from '../../lib/confidenceProvenanceContract.ts';
import {
  buildProvenanceSummarySnapshot,
  formatAxisSummaryDisclosure,
  formatDimensionLabel,
  formatSourceTierLabel,
  getCompatibilityGradeMeta,
  getDimensionConfidenceMeta,
  getHypothesisStatusMeta,
  getMapConfirmationMeta,
  type BadgeDisplayMeta,
} from './provenanceDisplayModel.ts';

function renderToneIcon(meta: BadgeDisplayMeta) {
  switch (meta.tone) {
    case 'verified':
      return <ShieldCheck className="h-3 w-3 shrink-0" aria-hidden="true" />;
    case 'probable':
      return <CheckCircle2 className="h-3 w-3 shrink-0" aria-hidden="true" />;
    case 'warn':
      return <AlertTriangle className="h-3 w-3 shrink-0" aria-hidden="true" />;
    case 'contradicted':
      return <ShieldAlert className="h-3 w-3 shrink-0" aria-hidden="true" />;
    case 'neutral':
    default:
      return <HelpCircle className="h-3 w-3 shrink-0" aria-hidden="true" />;
  }
}

export const DimensionConfidenceBadge: React.FC<{
  confidence: DimensionConfidence;
  compact?: boolean;
}> = ({ confidence, compact = false }) => {
  const meta = getDimensionConfidenceMeta(confidence);
  return (
    <span
      className={`inline-flex shrink-0 items-center gap-1 whitespace-nowrap rounded border font-semibold ${
        compact ? 'px-1.5 py-0.5 text-[11px]' : 'px-2 py-0.5 text-xs'
      } ${meta.toneClasses}`}
    >
      {renderToneIcon(meta)}
      <span>{meta.label}</span>
    </span>
  );
};

export const CompatibilityGradeBadge: React.FC<{
  grade: DefinitionCompatibilityReport['grade'];
}> = ({ grade }) => {
  const meta = getCompatibilityGradeMeta(grade);
  return (
    <span
      data-testid="compat-grade-badge"
      className={`inline-flex shrink-0 items-center gap-1 whitespace-nowrap rounded border px-2 py-0.5 text-xs font-semibold ${meta.toneClasses}`}
    >
      {renderToneIcon(meta)}
      <span>{meta.label}</span>
    </span>
  );
};

export const MapConfirmationBadge: React.FC<{
  outcome: MapConfirmationOutcome;
  compact?: boolean;
}> = ({ outcome, compact = false }) => {
  const meta = getMapConfirmationMeta(outcome);
  return (
    <span
      data-testid={`map-confirm-badge-${outcome}`}
      className={`inline-flex shrink-0 items-center gap-1 whitespace-nowrap rounded border font-semibold ${
        compact ? 'px-1.5 py-0.5 text-[11px]' : 'px-2 py-0.5 text-xs'
      } ${meta.toneClasses}`}
    >
      {renderToneIcon(meta)}
      <span>{meta.label}</span>
    </span>
  );
};

export const McuAssessmentPanel: React.FC<{
  assessment: McuArchitectureAssessment;
}> = ({ assessment }) => {
  const act = assessment.actual_architecture;
  const silicon = assessment.physical_silicon;
  const actMeta = getDimensionConfidenceMeta(act.state);

  return (
    <div
      data-testid="mcu-assessment-panel"
      className="w-full min-w-0 max-w-full space-y-2 overflow-hidden rounded-lg border border-kiviBorder bg-kiviBg p-2.5 text-[11px]"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-1.5 font-semibold text-kiviInk">
          <Cpu className="h-3.5 w-3.5 shrink-0 text-kiviAccent" aria-hidden="true" />
          <span className="truncate">Non-Circular MCU Architecture Assessment</span>
        </div>
        <DimensionConfidenceBadge confidence={act.state} compact />
      </div>

      <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,180px),1fr))] gap-1.5">
        <div className="min-w-0 rounded border border-kiviBorder/70 bg-kiviSurface px-2 py-1.5">
          <div className="text-[11px] text-kiviMuted">Actual MCU Architecture</div>
          <div className="break-words font-semibold text-kiviInk">
            {act.inferred_arch ? act.inferred_arch : 'Unknown (Unconfirmed)'}
          </div>
          <div className="break-words text-[11px] text-kiviSecondary">
            Direct ISA sources: {act.direct_isa_source_count}
            {act.derived_only ? ' / Derived prior only' : ''}
            {' / '}
            {actMeta.label}
          </div>
        </div>

        <div className="min-w-0 rounded border border-kiviBorder/70 bg-kiviSurface px-2 py-1.5">
          <div className="text-[11px] text-kiviMuted">Physical Silicon / PCB Marking</div>
          <div className="break-words font-semibold text-kiviInk">
            {silicon.inspected ? `Inspected: ${silicon.chip_marking ?? 'Recorded'}` : 'Not Inspected'}
          </div>
          <div className="break-words text-[11px] text-kiviSecondary">{silicon.note}</div>
        </div>
      </div>

      {assessment.expected_family_arches.length > 0 && (
        <div className="text-[11px] text-kiviSecondary">
          Expected family architectures:{' '}
          <span className="font-semibold text-kiviInk">
            {assessment.expected_family_arches.join(', ')}
          </span>
        </div>
      )}

      {assessment.hypotheses.length > 0 && (
        <div className="space-y-1">
          <div className="text-[11px] font-semibold uppercase tracking-wide text-kiviMuted">
            Detector &amp; Family Hypotheses ({assessment.hypotheses.length})
          </div>
          {assessment.hypotheses.map((hyp, i) => {
            const hMeta = getHypothesisStatusMeta(hyp.status);
            return (
              <div
                key={`${hyp.producer_id}-${hyp.hypothesis_arch}-${i}`}
                className="flex flex-wrap items-start justify-between gap-2 rounded border border-kiviBorder/70 bg-kiviSurface px-2 py-1"
              >
                <div className="min-w-0 flex-1">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <span className="font-semibold text-kiviInk">{hyp.hypothesis_arch}</span>
                    {hyp.raw_detector_confidence != null && (
                      <span className="text-[11px] text-kiviMuted tabular-nums">
                        (raw {hyp.raw_detector_confidence.toFixed(2)})
                      </span>
                    )}
                    <span className="text-[11px] text-kiviMuted">[{hyp.producer_id}]</span>
                  </div>
                  <p className="break-words text-[11px] text-kiviSecondary">{hyp.rationale}</p>
                </div>
                <span
                  className={`inline-flex shrink-0 items-center gap-1 rounded border px-1.5 py-0.5 text-[11px] font-semibold ${hMeta.toneClasses}`}
                >
                  {renderToneIcon(hMeta)}
                  <span>{hMeta.label}</span>
                </span>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
};

type EvidenceFilterMode = 'all' | 'supports' | 'contradicts' | 'unverified';

export interface EvidenceProvenanceDrawerProps {
  title: string;
  subtitle?: string | null;
  profile?: ConfidenceProfile | null;
  compatibilityReport?: DefinitionCompatibilityReport | null;
  mapReport?: MapConfirmationReport | null;
  mcuAssessment?: McuArchitectureAssessment | null;
  evidenceRecords?: EvidenceRecord[];
  executionMode?: AnalysisExecutionMode;
  onClose?: () => void;
  asModal?: boolean;
}

export const EvidenceProvenanceDrawer: React.FC<EvidenceProvenanceDrawerProps> = ({
  title,
  subtitle = null,
  profile: explicitProfile = null,
  compatibilityReport = null,
  mapReport = null,
  mcuAssessment = null,
  evidenceRecords: explicitRecords = [],
  executionMode = 'desktop_ipc',
  onClose,
  asModal = false,
}) => {
  const [filterMode, setFilterMode] = useState<EvidenceFilterMode>('all');

  useEffect(() => {
    if (!asModal || !onClose) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        onClose();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [asModal, onClose]);

  const effectiveProfile =
    explicitProfile ??
    mapReport?.confidence_profile ??
    compatibilityReport?.confidence_profile ??
    mcuAssessment?.confidence_profile ??
    null;

  const explicitSafe = Array.isArray(explicitRecords) ? explicitRecords : [];
  const mapSafe = Array.isArray(mapReport?.evidence_records) ? mapReport.evidence_records : [];
  const mcuSafe = Array.isArray(mcuAssessment?.evidence_records) ? mcuAssessment.evidence_records : [];
  const mergedRecords: EvidenceRecord[] =
    explicitSafe.length > 0 ? explicitSafe : mapSafe.length > 0 ? mapSafe : mcuSafe;

  const filteredRecords = mergedRecords.filter((rec) => {
    if (filterMode === 'supports') return rec.polarity === 'supports';
    if (filterMode === 'contradicts') {
      return rec.polarity === 'contradicts' || rec.verification_status === 'checked_failed';
    }
    if (filterMode === 'unverified') {
      return rec.verification_status === 'unverified' || rec.derived_only;
    }
    return true;
  });

  const snap = buildProvenanceSummarySnapshot(effectiveProfile, mcuAssessment, executionMode);

  const body = (
    <div
      data-testid="evidence-provenance-drawer"
      className="flex w-full min-w-0 max-w-full flex-col gap-3 overflow-hidden rounded-lg border border-kiviBorder bg-kiviSurface p-3 text-xs text-kiviInk"
    >
      <div className="flex items-start justify-between gap-2 border-b border-kiviBorder pb-2">
        <div className="min-w-0 flex-1 space-y-1">
          <div className="flex flex-wrap items-center gap-2">
            <h3 className="break-words text-xs font-semibold text-kiviInk">{title}</h3>
            {mapReport && <MapConfirmationBadge outcome={mapReport.outcome} compact />}
            {compatibilityReport && (
              <CompatibilityGradeBadge grade={compatibilityReport.grade} />
            )}
          </div>
          {subtitle && <p className="break-words text-[11px] text-kiviSecondary">{subtitle}</p>}
        </div>
        {onClose && (
          <button
            type="button"
            onClick={onClose}
            aria-label="Close evidence provenance drawer"
            className="cursor-pointer rounded p-1 text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent"
          >
            <X className="h-4 w-4" aria-hidden="true" />
          </button>
        )}
      </div>

      {snap.executionNotice && (
        <div
          data-testid="provenance-browser-fallback-notice"
          className="flex min-w-0 items-start gap-2 rounded border border-kiviWarn/50 bg-kiviWarn/10 p-2 text-[11px] text-kiviWarn"
        >
          <Info className="mt-0.5 h-3.5 w-3.5 shrink-0" aria-hidden="true" />
          <span className="min-w-0 break-words">{snap.executionNotice}</span>
        </div>
      )}

      {snap.hasActiveContradiction && (
        <div
          data-testid="provenance-contradiction-alert"
          role="alert"
          className="flex min-w-0 items-start gap-2 rounded border border-kiviRed/50 bg-kiviRed/10 p-2 text-[11px] text-kiviRed"
        >
          <ShieldAlert className="mt-0.5 h-3.5 w-3.5 shrink-0" aria-hidden="true" />
          <div className="min-w-0 flex-1">
            <div className="font-semibold">Active Evidence Contradiction Detected</div>
            <div className="break-words text-kiviInk">
              {snap.contradictedDimensions.length > 0
                ? `Contradicted dimensions: ${snap.contradictedDimensions.map(formatDimensionLabel).join(', ')}.`
                : 'Raw MCU detector hypothesis contradicts confirmed ECU family.'}{' '}
              Positive scores on other dimensions never suppress this contradiction.
            </div>
          </div>
        </div>
      )}

      {compatibilityReport && (
        <div className="min-w-0 space-y-1.5 rounded border border-kiviBorder/80 bg-kiviBg p-2 text-[11px]">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="font-semibold text-kiviSecondary">
              Precedence Rule {compatibilityReport.winning_rule_id}
            </span>
            <span className="min-w-0 break-words text-[11px] text-kiviMuted">
              Auto-Tune Apply: Blocked (Phase 1D.3)
            </span>
          </div>
          <p className="break-words text-kiviInk">{compatibilityReport.winning_reason}</p>
          <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,160px),1fr))] gap-1 pt-1 text-[11px] text-kiviSecondary">
            <div className="min-w-0 break-words">
              Flash in ROM: {compatibilityReport.metrics.tables_in_rom}/
              {compatibilityReport.metrics.n_flash_expected} (excluded non-flash:{' '}
              {compatibilityReport.metrics.n_excluded_non_flash})
            </div>
            <div className="min-w-0 break-words">
              Axes: {formatAxisSummaryDisclosure(compatibilityReport.axis_summary)}
            </div>
            <div className="min-w-0 break-words">
              Signature: {compatibilityReport.signature.requirement ?? 'absent'} /{' '}
              {compatibilityReport.signature.evaluation ?? 'not_applicable'}
            </div>
            <div className="min-w-0 break-words">
              Flash Policy: {compatibilityReport.action_matrix.hardware_flash_policy}
            </div>
          </div>
        </div>
      )}

      {mapReport && (
        <div className="min-w-0 space-y-1 rounded border border-kiviBorder/80 bg-kiviBg p-2 text-[11px]">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="font-semibold text-kiviSecondary">
              Map Rule {mapReport.decision_rule_id}
            </span>
            <span className="min-w-0 break-words text-[11px] text-kiviMuted">
              {formatSourceTierLabel(mapReport.source_tier)} / Direct ROM Addr Sources:{' '}
              {mapReport.direct_rom_address_sources}
            </span>
          </div>
          <p className="break-words text-kiviInk">{mapReport.rationale}</p>
          {mapReport.xref_evidence?.xref_class && (
            <div className="break-words text-[11px] text-kiviSecondary">
              XREF Class: <strong className="text-kiviInk">{mapReport.xref_evidence.xref_class}</strong>{' '}
              ({mapReport.xref_evidence.rationale})
            </div>
          )}
        </div>
      )}

      {mcuAssessment && <McuAssessmentPanel assessment={mcuAssessment} />}

      {effectiveProfile ? (
        <div className="min-w-0 space-y-1.5">
          <div className="flex min-w-0 flex-wrap items-baseline justify-between gap-x-2 gap-y-0.5">
            <div className="min-w-[180px] flex-1">
              <div className="text-[11px] font-semibold uppercase tracking-wide text-kiviMuted">
                12-Dimension Confidence Profile
              </div>
              {effectiveProfile.target_key && (
                <div
                  className="truncate font-mono text-[10px] text-kiviSecondary"
                  title={effectiveProfile.target_key}
                >
                  {effectiveProfile.target_key}
                </div>
              )}
            </div>
            <span className="shrink-0 text-[10px] text-kiviMuted">
              Independent counts per dimension
            </span>
          </div>
          <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,240px),1fr))] gap-1.5">
            {ALL_CONFIDENCE_DIMENSIONS.map((dim) => {
              const entry = effectiveProfile.dimensions[dim];
              if (!entry) return null;
              const dimLabel = formatDimensionLabel(dim);
              return (
                <div
                  key={dim}
                  className="flex min-w-0 items-center justify-between gap-2 rounded border border-kiviBorder/70 bg-kiviBg px-2 py-1.5"
                >
                  <div className="min-w-0 flex-1">
                    <div className="truncate font-medium text-kiviInk" title={dimLabel}>
                      {dimLabel}
                    </div>
                    <div className="break-words text-[10px] leading-tight text-kiviMuted tabular-nums">
                      Direct sources: {entry.direct_independent_source_count}
                      {entry.corroborating_disjoint_priors > 0
                        ? ` (+${entry.corroborating_disjoint_priors} prior)`
                        : ''}
                      {(entry.contradicting_evidence_ids?.length ?? 0) > 0
                        ? ` / Contradictions: ${entry.contradicting_evidence_ids.length}`
                        : ''}
                    </div>
                  </div>
                  <DimensionConfidenceBadge confidence={entry.confidence} compact />
                </div>
              );
            })}
          </div>
        </div>
      ) : (
        <div
          data-testid="provenance-empty-state"
          className="rounded border border-kiviBorder/70 bg-kiviBg p-2.5 text-[11px] text-kiviSecondary"
        >
          No 12-dimension confidence profile is attached yet. Run Blind Auto V3 Scan or load a
          definition in the desktop backend to populate full evidence provenance.
        </div>
      )}

      {mergedRecords.length > 0 && (
        <div className="min-w-0 space-y-1.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="shrink-0 text-[11px] font-semibold uppercase tracking-wide text-kiviMuted">
              Evidence Records ({filteredRecords.length}/{mergedRecords.length})
            </span>
            <div className="flex min-w-0 flex-1 basis-[320px] flex-wrap justify-end gap-1">
              {(['all', 'supports', 'contradicts', 'unverified'] as const).map((mode) => (
                <button
                  key={mode}
                  type="button"
                  onClick={() => setFilterMode(mode)}
                  className={`min-w-[74px] max-w-[110px] flex-1 cursor-pointer whitespace-nowrap rounded border px-1.5 py-0.5 text-center text-[11px] font-medium capitalize focus-visible:outline-2 focus-visible:outline-kiviAccent ${
                    filterMode === mode
                      ? 'border-kiviAccent bg-kiviAccent text-kiviAccentFg'
                      : 'border-kiviBorder bg-kiviBg text-kiviSecondary hover:text-kiviInk'
                  }`}
                >
                  {mode}
                </button>
              ))}
            </div>
          </div>
          <div className="max-h-44 space-y-1 overflow-y-auto pr-0.5">
            {filteredRecords.map((rec) => (
              <div
                key={rec.evidence_id}
                className="min-w-0 rounded border border-kiviBorder/70 bg-kiviBg px-2 py-1.5 text-[11px]"
              >
                <div className="flex flex-wrap items-center justify-between gap-1">
                  <span className="min-w-0 break-words font-semibold text-kiviInk">
                    {formatDimensionLabel(rec.dimension)} / {rec.producer_id}
                  </span>
                  <div className="flex flex-wrap items-center gap-1.5">
                    {rec.origin === 'manual_reviewed' && (
                      <span
                        data-testid="evidence-origin-manual-reviewed"
                        className="rounded border border-kiviGreen/50 bg-kiviGreen/15 px-1.5 py-0.5 text-[11px] font-semibold text-kiviGreen"
                      >
                        ManualReviewed
                      </span>
                    )}
                    <span className="text-kiviMuted">
                      {formatSourceTierLabel(rec.source_tier)} / {rec.verification_status}
                      {rec.derived_only ? ' / derived_only' : ''}
                    </span>
                  </div>
                </div>
                <div className="mt-0.5 break-words text-kiviSecondary">{rec.summary}</div>
                <div className="mt-0.5 break-all text-[11px] text-kiviMuted">
                  Source: {rec.source_ref} | Roots: {(rec.signal_roots ?? []).map((r) => r.kind).join(', ')}
                  {rec.relations && rec.relations.length > 0
                    ? ` | Relations: ${rec.relations.map((rel) => rel.kind).join(', ')}`
                    : ''}
                </div>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );

  if (!asModal) {
    return body;
  }

  return (
    <div
      className="kivi-backdrop fixed inset-0 z-50 flex items-center justify-center p-4"
      role="dialog"
      aria-modal="true"
      aria-label={title}
    >
      <div className="max-h-[86vh] w-full max-w-3xl overflow-y-auto overflow-x-hidden shadow-2xl">{body}</div>
    </div>
  );
};
