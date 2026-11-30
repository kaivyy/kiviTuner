import React, { useEffect, useState } from 'react';
import { AlertTriangle, KeyRound, Layers, ShieldAlert, X } from 'lucide-react';
import type {
  DetailedContentVerdict,
  TableVerifyStatus,
} from '../../lib/pairVerifyLocal';
import type { SignatureMatchResult } from '../../types/kivi';

export interface SmartImportConfirmationModalProps {
  isOpen: boolean;
  fileName: string | null;
  verdict: DetailedContentVerdict | null;
  signatureMatch?: SignatureMatchResult | null;
  passwordRequiredFileName?: string | null;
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
  busy = false,
  onCancel,
  onOpenScanner,
  onForceApply,
  onSubmitPassword,
}) => {
  const [xdfPassword, setXdfPassword] = useState('');

  useEffect(() => {
    if (!isOpen) {
      setXdfPassword('');
      return;
    }
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !busy) {
        e.preventDefault();
        onCancel();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [isOpen, busy, onCancel]);

  if (!isOpen || (!verdict && !passwordRequiredFileName)) return null;

  const isPasswordPrompt = Boolean(passwordRequiredFileName);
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
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/65 p-4"
      role="dialog"
      aria-modal="true"
      aria-labelledby="smart-import-confirm-title"
      data-testid="modal-smart-import-confirm"
    >
      <div className="flex max-h-[88vh] w-full max-w-2xl flex-col overflow-hidden rounded-xl border border-kiviBorder bg-kiviSurface shadow-2xl">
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
                  : 'Definition Does Not Match Loaded ROM'}
              </h2>
              <p className="mt-0.5 text-xs text-kiviSecondary">
                {isPasswordPrompt
                  ? `${passwordRequiredFileName ?? fileName ?? 'XDF file'} uses MD5+RC4 protection. Enter the owner password to decrypt and import it.`
                  : fileName
                    ? `${fileName} failed content verification against the active ROM bytes.`
                    : 'Imported definitions failed content verification against the active ROM bytes.'}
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

          {verdict && (
            <>
              <div className="rounded-lg border border-kiviRed/40 bg-kiviRed/10 p-3 text-kiviInk">
                <div className="flex items-center gap-1.5 font-semibold text-kiviRed">
                  <AlertTriangle className="h-4 w-4 shrink-0" />
                  <span>
                    Mismatch Detected (Confidence{' '}
                    {Math.round(verdict.confidence_score * 100)}%)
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

          {signatureMatch?.has_signatures && (
            <div
              data-testid="smart-confirm-signature-banner"
              className={`rounded-lg border px-3 py-2 font-sans text-[11px] ${
                signatureMatch.matched
                  ? 'border-kiviGreen/40 bg-kiviGreen/10 text-kiviGreen'
                  : 'border-kiviWarn/40 bg-kiviWarn/10 text-kiviWarn'
              }`}
            >
              Default Def Signature Check:{' '}
              <strong>
                {signatureMatch.matched
                  ? `Matched (${signatureMatch.matched_patch_names.join(', ')})`
                  : 'Mismatch against loaded ROM signature bytes'}
              </strong>
            </div>
          )}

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
              <div className="max-h-56 overflow-y-auto">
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
          {verdict && (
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
                {busy ? 'Applying...' : 'Load Anyway (Force Apply)'}
              </button>
            </>
          )}
        </div>
      </div>
    </div>
  );
};
