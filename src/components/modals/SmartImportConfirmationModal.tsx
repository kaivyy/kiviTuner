import React, { useEffect, useRef, useState } from 'react';
import { useDialogFocusTrap } from '../../hooks/useDialogFocusTrap';
import { AlertTriangle, ChevronDown, ChevronUp, Info, KeyRound, Layers, ShieldAlert, X } from 'lucide-react';
import {
  BROWSER_LOCAL_FALLBACK_NOTICE,
  type AnalysisExecutionMode,
  type DefinitionCompatibilityReport,
} from '../../lib/confidenceProvenanceContract.ts';
import type {
  DetailedContentVerdict,
  TableVerifyStatus,
} from '../../lib/pairVerifyLocal';
import type { IdentityVerification } from '../../lib/romIdentityLocal';
import type { SignatureMatchResult } from '../../types/kivi';
import {
  CompatibilityGradeBadge,
  EvidenceProvenanceDrawer,
} from '../common/EvidenceProvenanceDrawer';
import { formatAxisSummaryDisclosure } from '../common/provenanceDisplayModel.ts';

export interface SmartImportConfirmationModalProps {
  isOpen: boolean;
  fileName: string | null;
  verdict: DetailedContentVerdict | null;
  signatureMatch?: SignatureMatchResult | null;
  passwordRequiredFileName?: string | null;
  identityVerification?: IdentityVerification | null;
  compatibilityReport?: DefinitionCompatibilityReport | null;
  analysisMode?: AnalysisExecutionMode;
  busy?: boolean;
  onCancel: () => void;
  onOpenScanner: () => void;
  onForceApply: () => void;
  onSubmitPassword?: (password: string) => void;
}

function statusBadgeMeta(status: TableVerifyStatus): {
  label: string;
  toneClass: string;
} {
  switch (status) {
    case 'smooth':
      return {
        label: 'Smooth',
        toneClass: 'border-kiviGreen/40 bg-kiviGreen/10 text-kiviGreen',
      };
    case 'flat_constant':
      return {
        label: 'Flat Constant',
        toneClass: 'border-kiviWarn/40 bg-kiviWarn/10 text-kiviWarn',
      };
    case 'flat_erasure':
      return {
        label: 'Blank 0xFF',
        toneClass: 'border-kiviRed/40 bg-kiviRed/10 text-kiviRed',
      };
    case 'noisy':
      return {
        label: 'Noisy / Code',
        toneClass: 'border-kiviRed/40 bg-kiviRed/10 text-kiviRed',
      };
    case 'axis_invalid':
      return {
        label: 'Axis Invalid',
        toneClass: 'border-kiviRed/40 bg-kiviRed/10 text-kiviRed',
      };
    case 'out_of_range':
      return {
        label: 'Out of Bounds',
        toneClass: 'border-kiviRed/40 bg-kiviRed/10 text-kiviRed',
      };
  }
}

export const SmartImportConfirmationModal: React.FC<
  SmartImportConfirmationModalProps
> = ({
  isOpen,
  fileName,
  verdict,
  signatureMatch = null,
  passwordRequiredFileName = null,
  identityVerification = null,
  compatibilityReport = null,
  analysisMode = 'desktop_ipc',
  busy = false,
  onCancel,
  onOpenScanner,
  onForceApply,
  onSubmitPassword,
}) => {
  const [xdfPassword, setXdfPassword] = useState('');
  const [showProvenance, setShowProvenance] = useState(false);
  const modalCardRef = useRef<HTMLDivElement>(null);

  const hasSafetyBlock =
    Boolean(verdict) ||
    identityVerification?.status === 'conflict' ||
    Boolean(signatureMatch?.has_signatures && !signatureMatch.matched) ||
    (Boolean(compatibilityReport) && compatibilityReport?.grade !== 'exact_verified_match');

  useDialogFocusTrap(
    modalCardRef,
    isOpen && (hasSafetyBlock || Boolean(passwordRequiredFileName)),
    onCancel,
    !busy
  );

  useEffect(() => {
    if (!isOpen) {
      setXdfPassword('');
      setShowProvenance(false);
    }
  }, [isOpen]);

  if (!isOpen || (!hasSafetyBlock && !passwordRequiredFileName)) return null;

  const isDiagnosticForceOnly =
    Boolean(compatibilityReport?.action_matrix.force_apply_diagnostic_only) ||
    compatibilityReport?.grade === 'incompatible_definition';

  const isPasswordPrompt = Boolean(passwordRequiredFileName);
  const isIdentityConflict = identityVerification?.status === 'conflict';
  const flatCount = verdict ? verdict.tables_flat_constant + verdict.tables_flat_erasure : 0;
  const issueRows = verdict
    ? [...verdict.per_table]
        .sort((a, b) => {
          const aRank = a.status === 'smooth' ? 1 : 0;
          const bRank = b.status === 'smooth' ? 1 : 0;
          return aRank - bRank || a.address - b.address;
        })
        .slice(0, 60)
    : [];

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/65 p-4"
      role="dialog"
      aria-modal="true"
      aria-labelledby="smart-import-confirm-title"
      data-testid="modal-smart-import-confirm"
    >
      <div
        ref={modalCardRef}
        className="flex max-h-[88vh] w-full max-w-2xl flex-col overflow-hidden rounded-xl border border-kiviBorder bg-kiviSurface shadow-2xl"
      >
        <div className="flex items-start justify-between gap-3 border-b border-kiviBorder bg-kiviSurface px-4 py-3">
          <div className="flex items-start gap-2.5">
            <ShieldAlert className="mt-0.5 h-5 w-5 shrink-0 text-kiviRed" />
            <div>
              <h2
                id="smart-import-confirm-title"
                className="text-sm font-semibold text-kiviInk"
              >
                {isPasswordPrompt
                  ? 'Password-Protected XDF Definition'
                  : isIdentityConflict
                    ? 'ECU / Variant Identity Conflict Detected'
                    : 'Definition Safety Check Requires Confirmation'}
              </h2>
              <p className="mt-0.5 text-xs text-kiviSecondary">
                {isPasswordPrompt
                  ? `${passwordRequiredFileName ?? fileName ?? 'XDF file'} uses MD5+RC4 protection. Enter the owner password to decrypt and import it.`
                  : fileName
                    ? `${fileName} did not pass ROM verification, identity, or signature checks.`
                    : 'Imported definitions did not pass ROM verification, identity, or signature checks.'}
              </p>
            </div>
          </div>
          <button
            type="button"
            disabled={busy}
            onClick={onCancel}
            aria-label="Close mismatch confirmation dialog"
            className="cursor-pointer rounded p-1 text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:opacity-50"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="flex-1 space-y-3 overflow-y-auto p-4 text-xs">
          {isPasswordPrompt && (
            <form
              onSubmit={(e) => {
                e.preventDefault();
                if (xdfPassword && onSubmitPassword && !busy) {
                  onSubmitPassword(xdfPassword);
                }
              }}
              className="space-y-2 rounded-lg border border-kiviAccent/40 bg-kiviBg p-3"
            >
              <label
                htmlFor="smart-import-xdf-password"
                className="flex items-center gap-1.5 font-semibold text-kiviInk"
              >
                <KeyRound className="h-3.5 w-3.5 text-kiviAccent" />
                <span>XDF Owner Password</span>
              </label>
              <div className="flex items-center gap-2">
                <input
                  id="smart-import-xdf-password"
                  type="password"
                  value={xdfPassword}
                  disabled={busy}
                  onChange={(e) => setXdfPassword(e.target.value)}
                  placeholder="Enter XDF password"
                  className="flex-1 rounded border border-kiviBorder bg-kiviSurface px-2.5 py-1.5 text-xs text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent"
                />
                <button
                  type="submit"
                  disabled={busy || !xdfPassword}
                  className="cursor-pointer rounded-md border border-kiviAccent/50 bg-kiviAccent/20 px-3 py-1.5 text-xs font-semibold text-kiviAccent hover:bg-kiviAccent/30 focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:opacity-50"
                >
                  {busy ? 'Decrypting...' : 'Decrypt & Import'}
                </button>
              </div>
            </form>
          )}

          {analysisMode === 'browser_local_fallback' && (
            <div
              data-testid="smart-confirm-browser-fallback-banner"
              className="flex items-start gap-2 rounded-lg border border-kiviWarn/40 bg-kiviWarn/10 p-2.5 text-[11px] text-kiviWarn"
            >
              <Info className="mt-0.5 h-3.5 w-3.5 shrink-0" aria-hidden="true" />
              <span>{BROWSER_LOCAL_FALLBACK_NOTICE}</span>
            </div>
          )}

          {compatibilityReport && (
            <div
              data-testid="smart-confirm-compatibility-panel"
              className="space-y-2 rounded-lg border border-kiviBorder bg-kiviBg p-3 text-[11px]"
            >
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2">
                  <CompatibilityGradeBadge grade={compatibilityReport.grade} />
                  <span className="text-[10.5px] font-medium text-kiviSecondary">
                    Rule {compatibilityReport.winning_rule_id}
                  </span>
                </div>
                <button
                  type="button"
                  data-testid="btn-toggle-import-provenance"
                  aria-expanded={showProvenance}
                  onClick={() => setShowProvenance((prev) => !prev)}
                  className="inline-flex cursor-pointer items-center gap-1 rounded border border-kiviBorder bg-kiviSurface px-2 py-0.5 text-[10.5px] font-medium text-kiviInk hover:bg-kiviElevated focus-visible:outline-2 focus-visible:outline-kiviAccent"
                >
                  <span>{showProvenance ? 'Hide Provenance' : 'Inspect Provenance'}</span>
                  {showProvenance ? (
                    <ChevronUp className="h-3 w-3" aria-hidden="true" />
                  ) : (
                    <ChevronDown className="h-3 w-3" aria-hidden="true" />
                  )}
                </button>
              </div>
              <p className="text-kiviSecondary">{compatibilityReport.winning_reason}</p>
              <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-3">
                <div className="rounded border border-kiviBorder/70 bg-kiviSurface px-2 py-1">
                  <div className="text-[9.5px] uppercase text-kiviMuted">Axis Inspection</div>
                  <div className="mt-0.5 font-medium text-kiviInk">
                    {formatAxisSummaryDisclosure(compatibilityReport.axis_summary)}
                  </div>
                </div>
                <div className="rounded border border-kiviBorder/70 bg-kiviSurface px-2 py-1">
                  <div className="text-[9.5px] uppercase text-kiviMuted">XDF Signature Gate</div>
                  <div className="mt-0.5 font-medium text-kiviInk">
                    {compatibilityReport.signature.requirement ?? 'absent'} /{' '}
                    {compatibilityReport.signature.evaluation ?? 'not_applicable'}
                  </div>
                </div>
                <div className="rounded border border-kiviBorder/70 bg-kiviSurface px-2 py-1">
                  <div className="text-[9.5px] uppercase text-kiviMuted">Safety Action Policy</div>
                  <div className="mt-0.5 font-medium text-kiviInk">
                    Edit: {compatibilityReport.action_matrix.edit_map_values_policy} | Flash:{' '}
                    {compatibilityReport.action_matrix.hardware_flash_policy} | Auto-Tune: Blocked
                  </div>
                </div>
              </div>
              {compatibilityReport.action_matrix.caution_banner && (
                <div className="rounded border border-kiviWarn/40 bg-kiviWarn/10 px-2.5 py-1.5 text-[10.5px] text-kiviWarn">
                  {compatibilityReport.action_matrix.caution_banner}
                </div>
              )}
              {showProvenance && (
                <EvidenceProvenanceDrawer
                  title="Definition Compatibility Provenance"
                  subtitle={fileName}
                  compatibilityReport={compatibilityReport}
                  executionMode={analysisMode}
                />
              )}
            </div>
          )}

          {identityVerification?.status === 'conflict' && (
            <div
              data-testid="smart-confirm-identity-conflict-banner"
              className="rounded-lg border border-kiviRed/40 bg-kiviRed/10 p-3 text-xs text-kiviInk"
            >
              <div className="flex items-center gap-1.5 font-semibold text-kiviRed">
                <AlertTriangle className="h-4 w-4 shrink-0" />
                <span>ECU Identity Conflict (Distinct from Unknown Identity)</span>
              </div>
              <p className="mt-1 leading-relaxed text-kiviSecondary">
                {identityVerification.conflict_detail ?? identityVerification.reason}
              </p>
            </div>
          )}

          {identityVerification?.status === 'unknown' && (
            <div
              data-testid="smart-confirm-identity-unknown-banner"
              className="rounded-lg border border-kiviBorder bg-kiviBg p-2.5 text-[11px] text-kiviSecondary"
            >
              ECU Identity Status: <strong>Unknown</strong> ({identityVerification.reason})
            </div>
          )}

          {signatureMatch?.has_signatures && (
            <div
              data-testid="smart-confirm-signature-banner"
              className={`rounded-lg border px-3 py-2 font-sans text-[11px] ${
                signatureMatch.matched
                  ? 'border-kiviGreen/40 bg-kiviGreen/10 text-kiviGreen'
                  : 'border-kiviRed/40 bg-kiviRed/10 text-kiviRed'
              }`}
            >
              Default Def Signature Check:{' '}
              <strong>
                {signatureMatch.matched
                  ? `Matched (${signatureMatch.matched_patch_names.join(', ')})`
                  : 'Failed against loaded ROM signature bytes'}
              </strong>
            </div>
          )}

          {verdict && (
            <>
              <div className="rounded-lg border border-kiviRed/40 bg-kiviRed/10 p-3 text-kiviInk">
                <div className="flex items-center gap-1.5 font-semibold text-kiviRed">
                  <AlertTriangle className="h-4 w-4 shrink-0" />
                  <span>
                    {verdict.match_level === 'warning'
                      ? `Partial / Warning Verdict (${Math.round(verdict.confidence_score * 100)}%)`
                      : `Mismatch Detected (Confidence ${Math.round(verdict.confidence_score * 100)}%)`}
                  </span>
                </div>
                <p className="mt-1 text-xs leading-relaxed text-kiviSecondary">
                  {verdict.summary}
                </p>
                <p className="mt-1 text-[11px] text-kiviMuted">
                  Using wrong offsets or XDF definitions can edit code or unrelated
                  tables instead of the intended calibration maps.
                </p>
              </div>

          <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
            <div className="rounded-md border border-kiviBorder bg-kiviBg p-2.5">
              <div className="text-[10px] uppercase tracking-wider text-kiviMuted">
                Smooth Maps
              </div>
              <div className="mt-0.5 font-sans text-sm font-semibold tabular-nums text-kiviGreen">
                {verdict.tables_smooth} / {verdict.tables_total}
              </div>
            </div>
            <div className="rounded-md border border-kiviBorder bg-kiviBg p-2.5">
              <div className="text-[10px] uppercase tracking-wider text-kiviMuted">
                Noisy / Code
              </div>
              <div className="mt-0.5 font-sans text-sm font-semibold tabular-nums text-kiviRed">
                {verdict.tables_noisy}
              </div>
            </div>
            <div className="rounded-md border border-kiviBorder bg-kiviBg p-2.5">
              <div className="text-[10px] uppercase tracking-wider text-kiviMuted">
                Flat / Erased
              </div>
              <div className="mt-0.5 font-sans text-sm font-semibold tabular-nums text-kiviWarn">
                {flatCount}
              </div>
            </div>
            <div className="rounded-md border border-kiviBorder bg-kiviBg p-2.5">
              <div className="text-[10px] uppercase tracking-wider text-kiviMuted">
                Out of Bounds
              </div>
              <div className="mt-0.5 font-sans text-sm font-semibold tabular-nums text-kiviRed">
                {verdict.tables_out_of_range}
              </div>
            </div>
          </div>

          {issueRows.length > 0 && (
            <div className="overflow-hidden rounded-lg border border-kiviBorder bg-kiviBg">
              <div className="border-b border-kiviBorder px-3 py-1.5 text-[11px] font-semibold text-kiviSecondary">
                Per-Table Verification Sample ({issueRows.length} of{' '}
                {verdict.per_table.length})
              </div>
              <div className="max-h-56 overflow-x-auto overflow-y-auto">
                <table className="w-full text-left font-sans text-[11px]">
                  <thead className="sticky top-0 bg-kiviSurface text-[10px] uppercase text-kiviMuted">
                    <tr>
                      <th className="px-2.5 py-1.5">Table</th>
                      <th className="px-2 py-1.5">Addr</th>
                      <th className="px-2 py-1.5">Size</th>
                      <th className="px-2 py-1.5">Status</th>
                      <th className="px-2.5 py-1.5">Reason</th>
                    </tr>
                  </thead>
                  <tbody>
                    {issueRows.map((row) => {
                      const badge = statusBadgeMeta(row.status);
                      return (
                        <tr
                          key={`${row.id}-${row.address}`}
                          className="border-t border-kiviBorder/60 text-kiviSecondary"
                        >
                          <td className="max-w-[150px] truncate px-2.5 py-1.5 font-sans font-medium text-kiviInk">
                            {row.name}
                          </td>
                          <td className="px-2 py-1.5 tabular-nums">
                            0x{row.address.toString(16).toUpperCase()}
                          </td>
                          <td className="px-2 py-1.5 tabular-nums">
                            {row.rows}x{row.cols}
                          </td>
                          <td className="px-2 py-1.5">
                            <span
                              className={`inline-block rounded border px-1.5 py-0.5 text-[10px] font-semibold ${badge.toneClass}`}
                            >
                              {badge.label}
                            </span>
                          </td>
                          <td className="max-w-[200px] truncate px-2.5 py-1.5 font-sans text-[11px] text-kiviMuted">
                            {row.reason}
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            </div>
          )}
            </>
          )}
        </div>

        <div className="flex flex-wrap items-center justify-end gap-2 border-t border-kiviBorder bg-kiviSurface px-4 py-3">
          <button
            type="button"
            disabled={busy}
            onClick={onCancel}
            data-testid="btn-mismatch-cancel"
            className="cursor-pointer rounded-md border border-kiviBorder bg-kiviSurface px-3 py-1.5 text-xs font-medium text-kiviInk hover:bg-kiviElevated focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:opacity-50"
          >
            Cancel
          </button>
          {!isPasswordPrompt && hasSafetyBlock && (
            <>
              <button
                type="button"
                disabled={busy}
                onClick={onOpenScanner}
                data-testid="btn-mismatch-scanner"
                className="flex cursor-pointer items-center gap-1.5 rounded-md border border-kiviAccent/50 bg-kiviAccent/15 px-3 py-1.5 text-xs font-semibold text-kiviAccent hover:bg-kiviAccent/25 focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:opacity-50"
              >
                <Layers className="h-3.5 w-3.5" />
                <span>Open Auto-Scanner Instead</span>
              </button>
              <button
                type="button"
                disabled={busy}
                onClick={onForceApply}
                data-testid="btn-mismatch-force"
                className="cursor-pointer rounded-md border border-kiviRed/50 bg-kiviRed/15 px-3 py-1.5 text-xs font-semibold text-kiviRed hover:bg-kiviRed/25 focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:opacity-50"
              >
                {isDiagnosticForceOnly
                  ? busy
                    ? 'Opening Diagnostic View...'
                    : 'Inspect Anyway (Diagnostic Inspection Mode Only)'
                  : busy
                    ? 'Applying...'
                    : 'Load Anyway (Force Apply)'}
              </button>
            </>
          )}
        </div>
      </div>
    </div>
  );
};
