import React, { useRef, useState } from 'react';
import {
  AlertTriangle,
  BookOpen,
  ChevronDown,
  ChevronUp,
  Download,
  FolderPlus,
  ShieldCheck,
  Trash2,
} from 'lucide-react';
import type { AnalysisExecutionMode } from '../../lib/confidenceProvenanceContract.ts';
import type {
  BlindAutoWorkspaceReport,
  BlindExportFormat,
  RulepackSummaryDto,
} from '../../lib/bridge/scannerV3Bridge';
import { useMapStore } from '../../stores/useMapStore';
import { EvidenceProvenanceDrawer } from '../common/EvidenceProvenanceDrawer';
import { formatEcuIdentityDisplay } from '../common/provenanceDisplayModel';

interface BlindV3SummaryBarProps {
  report: BlindAutoWorkspaceReport | null;
  rulepackSummary: RulepackSummaryDto | null;
  executionMode?: AnalysisExecutionMode;
  isBusy: boolean;
  isStale?: boolean;
  onLoadFullProject: () => void;
  onExport: (format: BlindExportFormat) => void;
  onTrainFiles: (files: FileList) => void;
  onClearCustomRules: () => void;
}

export const BlindV3SummaryBar: React.FC<BlindV3SummaryBarProps> = ({
  report,
  rulepackSummary,
  executionMode,
  isBusy,
  isStale = false,
  onLoadFullProject,
  onExport,
  onTrainFiles,
  onClearCustomRules,
}) => {
  const fileInputRef = useRef<HTMLInputElement>(null);
  const [showProvenance, setShowProvenance] = useState(false);
  const storeExecutionMode = useMapStore((s) => s.executionMode);
  const effectiveExecutionMode = executionMode ?? storeExecutionMode;
  const confSummary = report?.core.confirmation_summary ?? null;
  const ecuIdDisplay = report
    ? formatEcuIdentityDisplay(report.core.priors.fingerprint, null)
    : null;
  const mcuAssessment = report?.core.mcu_assessment ?? null;
  const summary = report?.core.rulepack ?? rulepackSummary?.summary ?? null;
  const customCount = summary?.custom_rules ?? 0;
  const bundledCount = summary?.bundled_v3_rules ?? 0;
  const totalTables = report?.core.tables.length ?? 0;
  const clsPct =
    totalTables > 0 && report
      ? Math.round((report.core.classified_count * 100) / totalTables)
      : 0;

  return (
    <div className="space-y-1.5 rounded border border-kiviBorder/80 bg-kiviBg/70 p-2 text-[10px]">
      {summary && (
        <div className="flex items-center justify-between gap-1 text-kiviSecondary">
          <span className="truncate font-semibold text-kiviInk">
            Blind Auto V3 Rulepack
          </span>
          <span className="shrink-0 rounded border border-kiviAccent/30 bg-kiviAccent/10 px-1.5 py-0.5 text-[10px] font-semibold text-kiviAccent tabular-nums">
            V3:{bundledCount}
            {customCount > 0 ? ` + Custom:${customCount}` : ''}
          </span>
        </div>
      )}

      {summary?.custom_rules_error && (
        <div
          data-testid="blind-v3-custom-rules-error"
          className="rounded border border-kiviWarn/50 bg-kiviWarn/15 px-1.5 py-1 text-[9px] text-kiviWarn"
          title={summary.custom_rules_error}
        >
          Custom rulepack ignored: {summary.custom_rules_error}
        </div>
      )}

      {report && ecuIdDisplay && (
        <>
          <div className="space-y-0.5 text-[9.5px] text-kiviMuted tabular-nums">
            <div className="flex flex-wrap items-baseline justify-between gap-x-2 gap-y-0.5">
              <span
                data-testid="blind-v3-ecu-identity"
                className={`min-w-0 break-words ${
                  ecuIdDisplay.state === 'contradicted'
                    ? 'font-semibold text-kiviRed'
                    : ecuIdDisplay.state === 'unknown'
                      ? 'text-kiviMuted'
                      : 'text-kiviInk'
                }`}
                title={
                  ecuIdDisplay.rawCandidateLabel && ecuIdDisplay.state === 'contradicted'
                    ? `${ecuIdDisplay.reconciledLabel} (raw: ${ecuIdDisplay.rawCandidateLabel})`
                    : ecuIdDisplay.reconciledLabel
                }
              >
                ECU: {ecuIdDisplay.reconciledLabel}
                {ecuIdDisplay.state !== 'confirmed' ? ` [${ecuIdDisplay.badgeLabel}]` : ''}
              </span>
              <span className="shrink-0">
                Arch: {report.core.priors.arch}
              </span>
            </div>
            <div className="flex flex-wrap items-center justify-between gap-x-2">
              <span>
                Maps: <strong className="text-kiviInk">{totalTables}</strong> ({clsPct}% cls)
              </span>
              <span>
                Lim:{report.core.limiters.length} | DTC:{report.core.dtc_tables.length}
              </span>
            </div>
          </div>

          <div className="flex items-center gap-1 text-[9px] text-kiviSecondary">
            <ShieldCheck className="h-3 w-3 shrink-0 text-kiviGreen" />
            <span className="truncate" title={report.checksum_summary.status_label}>
              {report.checksum_summary.status_label}
            </span>
          </div>

          {(confSummary || mcuAssessment) && (
            <div className="space-y-1.5 rounded border border-kiviBorder/70 bg-kiviSurface p-1.5 text-[9.5px]">
              <div className="flex flex-wrap items-center justify-between gap-1">
                {confSummary ? (
                  <span data-testid="blind-v3-confirmation-summary" className="text-kiviSecondary tabular-nums">
                    Conf {confSummary.confirmed_count} | Prob {confSummary.probable_count} | Amb{' '}
                    {confSummary.ambiguous_count} | Unk {confSummary.unknown_count}
                    {confSummary.contradicted_count > 0
                      ? ` | Contr ${confSummary.contradicted_count}`
                      : ''}
                  </span>
                ) : (
                  <span className="text-kiviSecondary">MCU Provenance Available</span>
                )}
                {mcuAssessment && (
                  <button
                    type="button"
                    data-testid="btn-toggle-blindv3-provenance"
                    aria-expanded={showProvenance}
                    onClick={() => setShowProvenance((prev) => !prev)}
                    className="inline-flex cursor-pointer items-center gap-0.5 rounded border border-kiviBorder bg-kiviBg px-1.5 py-0.5 text-[9px] font-medium text-kiviInk hover:bg-kiviElevated focus-visible:outline-2 focus-visible:outline-kiviAccent"
                  >
                    <span>{showProvenance ? 'Hide MCU' : 'MCU Provenance'}</span>
                    {showProvenance ? (
                      <ChevronUp className="h-2.5 w-2.5" aria-hidden="true" />
                    ) : (
                      <ChevronDown className="h-2.5 w-2.5" aria-hidden="true" />
                    )}
                  </button>
                )}
              </div>
              {showProvenance && mcuAssessment && (
                <EvidenceProvenanceDrawer
                  title="Blind Auto V3 MCU Provenance"
                  subtitle={`${formatEcuIdentityDisplay(report.core.priors.fingerprint, null).reconciledLabel} (${report.core.priors.arch})`}
                  mcuAssessment={mcuAssessment}
                  executionMode={effectiveExecutionMode}
                />
              )}
            </div>
          )}

          {report.checksum_summary.rsa_tprot_warning && (
            <div
              data-testid="blind-v3-tprot-warning"
              className="flex items-start gap-1.5 rounded border border-kiviWarn/50 bg-kiviWarn/15 p-1.5 text-[9px] text-kiviWarn"
            >
              <AlertTriangle className="mt-0.5 h-3 w-3 shrink-0" />
              <div>
                <div className="font-semibold">RSA / TPROT Guard Detected</div>
                <div className="opacity-90">
                  {report.checksum_summary.tprot_zones[0] ??
                    'Flasher boot/service unlock may be required alongside calibration CRCs.'}
                </div>
              </div>
            </div>
          )}

          {totalTables > 0 && (
            <div className="flex flex-wrap gap-1 pt-0.5">
              <button
                type="button"
                disabled={isBusy || isStale}
                onClick={onLoadFullProject}
                title={isStale ? 'ROM edited since scan; re-run Auto-Scan V3 first' : undefined}
                className="flex min-w-[78px] flex-1 cursor-pointer items-center justify-center gap-1 whitespace-nowrap rounded border border-kiviAccent/30 bg-kiviAccent/12 px-2 py-1 font-semibold text-kiviAccent hover:bg-kiviAccent/20 disabled:cursor-not-allowed disabled:opacity-50"
              >
                <FolderPlus className="h-3 w-3 shrink-0" />
                <span>Load All</span>
              </button>
              <button
                type="button"
                disabled={isBusy || isStale}
                onClick={() => onExport('xdf')}
                title={
                  isStale
                    ? 'ROM edited since scan; re-run Auto-Scan V3 first'
                    : 'Export discovered Blind V3 tables to a new .xdf definition file (does not import definitions)'
                }
                className="flex min-w-[78px] flex-1 cursor-pointer items-center justify-center gap-1 whitespace-nowrap rounded border border-kiviBorder bg-kiviSurface px-2 py-1 text-kiviInk hover:border-kiviBorderStrong hover:bg-kiviElevated disabled:cursor-not-allowed disabled:opacity-50"
              >
                <Download className="h-3 w-3 shrink-0" />
                <span>Save .xdf</span>
              </button>
              <button
                type="button"
                disabled={isBusy || isStale}
                onClick={() => onExport('ols')}
                title={
                  isStale
                    ? 'ROM edited since scan; re-run Auto-Scan V3 first'
                    : 'Save a WinOLS .ols snapshot: raw ROM image + project metadata. Discovered map/axis tables are NOT included — use Save .xdf for definitions'
                }
                className="flex min-w-[78px] flex-1 cursor-pointer items-center justify-center gap-1 whitespace-nowrap rounded border border-kiviBorder bg-kiviSurface px-2 py-1 text-kiviInk hover:border-kiviBorderStrong hover:bg-kiviElevated disabled:cursor-not-allowed disabled:opacity-50"
              >
                <Download className="h-3 w-3 shrink-0" />
                <span>Save .ols</span>
              </button>
            </div>
          )}
        </>
      )}

      <div className="space-y-1 border-t border-kiviBorder/50 pt-1">
        <div className="flex items-center gap-1">
          <input
            ref={fileInputRef}
            type="file"
            multiple
            accept=".xdf,.a2l,.dam,.damos,.kp,.ini,.ols"
            className="hidden"
            onChange={(e) => {
              if (e.target.files && e.target.files.length > 0) {
                onTrainFiles(e.target.files);
                e.target.value = '';
              }
            }}
          />
          <button
            type="button"
            disabled={isBusy}
            onClick={() => fileInputRef.current?.click()}
            title="Distill recurring table & axis signatures from verified .xdf/.a2l/.damos/.kp/.ini/.ols files into AppData kivi_custom_rules.json for future Auto-Scan V3 runs"
            className="flex flex-1 items-center justify-center gap-1 rounded border border-kiviBorder bg-kiviSurface px-2 py-1 text-[10px] text-kiviSecondary hover:border-kiviBorderStrong hover:bg-kiviElevated hover:text-kiviInk disabled:opacity-50"
          >
            <BookOpen className="h-3 w-3 shrink-0" />
            <span>Learn Rules from Defs</span>
          </button>
          {customCount > 0 && (
            <button
              type="button"
              disabled={isBusy}
              onClick={onClearCustomRules}
              title="Clear custom distilled rules"
              aria-label="Clear custom rules"
              className="flex h-6 w-6 shrink-0 items-center justify-center rounded border border-kiviBorder bg-kiviSurface text-kiviMuted hover:border-kiviRed/35 hover:text-kiviRed disabled:opacity-50"
            >
              <Trash2 className="h-3 w-3" />
            </button>
          )}
        </div>
        <p className="text-[9.5px] leading-tight text-kiviMuted">
          Teaches Auto-Scan V3 table signatures from known def files for future ROMs.
        </p>
      </div>
    </div>
  );
};
