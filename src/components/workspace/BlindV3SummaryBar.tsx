import React, { useRef } from 'react';
import { AlertTriangle, BookOpen, Download, FolderPlus, ShieldCheck, Trash2 } from 'lucide-react';
import type {
  BlindAutoWorkspaceReport,
  BlindExportFormat,
  RulepackSummaryDto,
} from '../../lib/bridge/scannerV3Bridge';

interface BlindV3SummaryBarProps {
  report: BlindAutoWorkspaceReport | null;
  rulepackSummary: RulepackSummaryDto | null;
  isBusy: boolean;
  onLoadFullProject: () => void;
  onExport: (format: BlindExportFormat) => void;
  onTrainFiles: (files: FileList) => void;
  onClearCustomRules: () => void;
}

export const BlindV3SummaryBar: React.FC<BlindV3SummaryBarProps> = ({
  report,
  rulepackSummary,
  isBusy,
  onLoadFullProject,
  onExport,
  onTrainFiles,
  onClearCustomRules,
}) => {
  const fileInputRef = useRef<HTMLInputElement>(null);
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
          <span className="shrink-0 rounded border border-kiviAccent/40 bg-kiviAccent/10 px-1.5 py-0.5 text-[9px] font-semibold text-kiviAccent tabular-nums">
            V3:{bundledCount}
            {customCount > 0 ? ` + Custom:${customCount}` : ''}
          </span>
        </div>
      )}

      {report && (
        <>
          <div className="grid grid-cols-2 gap-1 text-[9px] text-kiviMuted tabular-nums">
            <span className="truncate" title={report.core.priors.fingerprint.family}>
              ECU: {report.core.priors.fingerprint.family}
            </span>
            <span className="truncate text-right">
              Arch: {report.core.priors.arch}
            </span>
            <span>
              Maps: <strong className="text-kiviInk">{totalTables}</strong> ({clsPct}% cls)
            </span>
            <span className="text-right">
              Lim:{report.core.limiters.length} | DTC:{report.core.dtc_tables.length}
            </span>
          </div>

          <div className="flex items-center gap-1 text-[9px] text-kiviSecondary">
            <ShieldCheck className="h-3 w-3 shrink-0 text-kiviGreen" />
            <span className="truncate" title={report.checksum_summary.status_label}>
              {report.checksum_summary.status_label}
            </span>
          </div>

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
            <div className="grid grid-cols-3 gap-1 pt-0.5">
              <button
                type="button"
                disabled={isBusy}
                onClick={onLoadFullProject}
                className="flex items-center justify-center gap-1 rounded border border-kiviAccent/50 bg-kiviAccent/15 px-1.5 py-1 font-semibold text-kiviAccent hover:bg-kiviAccent/25 disabled:opacity-50"
              >
                <FolderPlus className="h-3 w-3 shrink-0" />
                <span className="truncate">Load All</span>
              </button>
              <button
                type="button"
                disabled={isBusy}
                onClick={() => onExport('xdf')}
                title="Export discovered Blind V3 tables to a new .xdf definition file (does not import definitions)"
                className="flex items-center justify-center gap-1 rounded border border-kiviBorder bg-kiviSurface px-1.5 py-1 text-kiviInk hover:border-kiviAccent/50 disabled:opacity-50"
              >
                <Download className="h-3 w-3 shrink-0" />
                <span>Save .xdf</span>
              </button>
              <button
                type="button"
                disabled={isBusy}
                onClick={() => onExport('ols')}
                title="Export discovered Blind V3 tables to a WinOLS .ols project file"
                className="flex items-center justify-center gap-1 rounded border border-kiviBorder bg-kiviSurface px-1.5 py-1 text-kiviInk hover:border-kiviAccent/50 disabled:opacity-50"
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
            className="flex flex-1 items-center justify-center gap-1 rounded border border-kiviBorder bg-kiviSurface px-2 py-1 text-[10px] text-kiviSecondary hover:border-kiviAccent/50 hover:text-kiviInk disabled:opacity-50"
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
              className="flex h-6 w-6 shrink-0 items-center justify-center rounded border border-kiviBorder bg-kiviSurface text-kiviMuted hover:border-kiviRed/50 hover:text-kiviRed disabled:opacity-50"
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
