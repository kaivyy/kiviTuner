import React, { useEffect, useRef, useState } from 'react';
import { AlertTriangle, CheckCircle2, ShieldAlert, ShieldCheck, Wrench, X } from 'lucide-react';
import type { ExportChecksumAssessment } from '../../lib/exportChecksumGuard';
import {
  bridgeGetRomExportPreflight,
  type RomExportPreflightReport,
} from '../../lib/bridge/windowBridge';
import { isDesktopApp } from '../../lib/tauriRuntime';
import { useAnimatedPresence } from '../../hooks/useAnimatedPresence';
import { useDialogFocusTrap } from '../../hooks/useDialogFocusTrap';

interface ExportChecksumModalProps {
  isOpen: boolean;
  filename: string;
  hasActiveFilePath?: boolean;
  assessment: ExportChecksumAssessment;
  busyAction: 'verify' | 'fix' | null;
  errorMsg: string | null;
  onVerifyChecksum: () => void;
  onFixAndExport: (opts?: { createBackup?: boolean }) => void;
  onExportAnyway: (opts?: { createBackup?: boolean }) => void;
  onOpenChecksumsWorkbench: () => void;
  onCancel: () => void;
}

export const ExportChecksumModal: React.FC<ExportChecksumModalProps> = ({
  isOpen,
  filename,
  hasActiveFilePath = false,
  assessment,
  busyAction,
  errorMsg,
  onVerifyChecksum,
  onFixAndExport,
  onExportAnyway,
  onOpenChecksumsWorkbench,
  onCancel,
}) => {
  const { mounted, state: animState } = useAnimatedPresence(isOpen, 140);
  const modalCardRef = useRef<HTMLDivElement>(null);
  const primaryBtnRef = useRef<HTMLButtonElement>(null);
  const [preflight, setPreflight] = useState<RomExportPreflightReport | null>(null);
  const [preflightLoading, setPreflightLoading] = useState(false);
  const [preflightError, setPreflightError] = useState<string | null>(null);
  const [createBackup, setCreateBackup] = useState(true);

  useDialogFocusTrap(modalCardRef, isOpen, onCancel, !busyAction);

  useEffect(() => {
    if (!isOpen) return;
    const t = window.setTimeout(() => primaryBtnRef.current?.focus(), 20);
    let cancelled = false;
    if (isDesktopApp()) {
      setPreflightLoading(true);
      setPreflightError(null);
      void bridgeGetRomExportPreflight()
        .then((report) => {
          if (!cancelled) setPreflight(report);
        })
        .catch((err) => {
          if (!cancelled) {
            setPreflightError(err instanceof Error ? err.message : String(err));
          }
        })
        .finally(() => {
          if (!cancelled) setPreflightLoading(false);
        });
    } else {
      setPreflight(null);
      setPreflightError(null);
    }
    return () => {
      cancelled = true;
      window.clearTimeout(t);
    };
  }, [isOpen, assessment.state]);

  if (!mounted) return null;

  const isValid = assessment.state === 'valid';
  const isPartial = assessment.state === 'partial';
  const isInvalid = assessment.state === 'invalid';

  return (
    <div
      data-testid="export-checksum-modal"
      role="dialog"
      aria-modal="true"
      aria-label="Konfirmasi Checksum Sebelum Export ROM"
      className={`kivi-backdrop fixed inset-0 z-50 flex items-center justify-center p-4 ${
        animState === 'closing' ? 'kivi-anim-backdrop-out' : 'kivi-anim-backdrop-in'
      }`}
      onClick={(e) => {
        if (e.target === e.currentTarget && !busyAction) onCancel();
      }}
    >
      <div
        ref={modalCardRef}
        className={`flex max-h-[90vh] w-full max-w-md flex-col overflow-hidden rounded-2xl kivi-floating-window bg-kiviSurface text-xs text-kiviInk ${
          animState === 'closing' ? 'kivi-anim-pop-out' : 'kivi-anim-pop-in'
        }`}
      >
        <div className="flex items-center justify-between border-b border-kiviBorder px-4 py-3">
          <div className="flex items-center gap-2">
            {isValid ? (
              <ShieldCheck className="h-4 w-4 text-kiviGreen" />
            ) : isInvalid ? (
              <ShieldAlert className="h-4 w-4 text-kiviRed" />
            ) : (
              <AlertTriangle className="h-4 w-4 text-kiviWarn" />
            )}
            <h2 className="text-sm font-semibold">Status Checksum Sebelum Export .bin</h2>
          </div>
          <button
            type="button"
            disabled={Boolean(busyAction)}
            aria-label="Batal export"
            onClick={onCancel}
            className="flex h-7 w-7 items-center justify-center rounded-md text-kiviMuted hover:bg-kiviElevated hover:text-kiviInk disabled:opacity-40"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="space-y-3 p-4">
          <div className="rounded-md border border-kiviBorder/70 bg-kiviBg px-3 py-2">
            <div className="text-[10px] uppercase tracking-wide text-kiviMuted">Target File</div>
            <div className="mt-0.5 truncate font-sans text-xs font-semibold text-kiviInk">
              {filename}
            </div>
          </div>

          <div
            data-testid="export-checksum-status-card"
            data-checksum-state={assessment.state}
            className={`rounded-md border px-3 py-2.5 ${
              isValid
                ? 'border-kiviGreen/50 bg-kiviGreen/10'
                : isInvalid
                  ? 'border-kiviRed/50 bg-kiviRed/10'
                  : 'border-kiviWarn/50 bg-kiviWarn/10'
            }`}
          >
            <div className="flex items-center justify-between gap-2">
              <span className="font-semibold text-kiviInk">{assessment.headline}</span>
              <span
                className={`rounded px-1.5 py-0.5 font-sans text-[10px] font-bold uppercase ${
                  isValid
                    ? 'bg-kiviGreen/20 text-kiviGreen'
                    : isInvalid
                      ? 'bg-kiviRed/20 text-kiviRed'
                      : isPartial
                        ? 'bg-kiviWarn/25 text-kiviWarn'
                        : 'bg-kiviWarn/20 text-kiviWarn'
                }`}
              >
                {assessment.state} ({assessment.coverage})
              </span>
            </div>
            <p className="mt-1 text-[11px] leading-relaxed text-kiviSecondary">
              {assessment.detail}
            </p>
            {!isValid && (
              <button
                type="button"
                disabled={Boolean(busyAction)}
                onClick={onOpenChecksumsWorkbench}
                className="mt-2 font-semibold text-kiviAccent underline hover:text-kiviInk disabled:opacity-40"
              >
                Buka Checksums Workbench (56 OEM Engines / Plugins)
              </button>
            )}
          </div>

          {(preflightLoading || preflightError || preflight) && (
            <div
              data-testid="export-preflight-summary"
              className="space-y-1.5 rounded-md border border-kiviBorder/80 bg-kiviBg px-3 py-2 text-[11px] text-kiviSecondary"
            >
              <div className="flex items-center justify-between gap-2 font-semibold text-kiviInk">
                <span>Export Preflight Report</span>
                {preflight && (
                  <span className="tabular-nums text-[10px] text-kiviMuted">
                    {preflight.modified_byte_count} modified byte(s) / {preflight.modified_cluster_count}{' '}
                    cluster(s)
                  </span>
                )}
              </div>
              {preflightLoading && <p className="text-[10px] text-kiviMuted">Checking ROM delta and checksum coverage...</p>}
              {preflightError && <p className="text-[10px] text-kiviRed">{preflightError}</p>}
              {preflight && !preflightLoading && (
                <>
                  <div className="text-[10px] text-kiviMuted">
                    Coverage: {preflight.coverage}
                    {preflight.detected_checksum_families.length > 0
                      ? ` (${preflight.detected_checksum_families.join(', ')})`
                      : ''}
                  </div>
                  {preflight.warnings.map((w, idx) => (
                    <p key={idx} className="text-[10px] text-kiviWarn">
                      {w}
                    </p>
                  ))}
                </>
              )}
            </div>
          )}

          {hasActiveFilePath && (
            <label className="flex cursor-pointer items-center gap-2 rounded-md border border-kiviBorder/70 bg-kiviBg/70 px-3 py-2 text-[11px] text-kiviInk">
              <input
                type="checkbox"
                checked={createBackup}
                onChange={(e) => setCreateBackup(e.target.checked)}
                className="h-3.5 w-3.5 shrink-0 cursor-pointer rounded accent-kiviAccent"
              />
              <span>Buat backup .bak sebelum menimpa file tujuan di disk</span>
            </label>
          )}

          {errorMsg && (
            <div
              data-testid="export-checksum-error"
              className="space-y-1.5 rounded-md border border-kiviRed/50 bg-kiviRed/10 px-3 py-2 text-[11px] text-kiviRed"
            >
              <p>{errorMsg}</p>
            </div>
          )}
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-kiviBorder bg-kiviSurface px-4 py-3">
          <div className="flex items-center gap-2">
            <button
              type="button"
              data-testid="btn-export-verify-checksum"
              disabled={Boolean(busyAction)}
              onClick={onVerifyChecksum}
              className="flex h-8 items-center gap-1.5 rounded-md border border-kiviBorder bg-kiviSurface px-2.5 text-[11px] font-medium text-kiviInk hover:border-kiviAccent disabled:opacity-40"
            >
              <CheckCircle2 className="h-3.5 w-3.5 text-kiviAccent" />
              <span>{busyAction === 'verify' ? 'Memeriksa...' : 'Verify Checksum'}</span>
            </button>
            <button
              type="button"
              data-testid="btn-export-anyway"
              disabled={Boolean(busyAction)}
              onClick={() => onExportAnyway({ createBackup })}
              className="h-8 cursor-pointer rounded-md border border-kiviWarn/40 bg-kiviWarn/10 px-2.5 text-[11px] font-medium text-kiviWarn hover:bg-kiviWarn/20 disabled:cursor-not-allowed disabled:opacity-40"
            >
              Export Tanpa Perbaiki
            </button>
          </div>

          <div className="flex items-center gap-2">
            <button
              type="button"
              data-testid="btn-export-cancel"
              disabled={Boolean(busyAction)}
              onClick={onCancel}
              className="h-8 cursor-pointer rounded-md border border-kiviBorder bg-kiviBg px-3 text-[11px] text-kiviSecondary hover:text-kiviInk disabled:cursor-not-allowed disabled:opacity-40"
            >
              Batal
            </button>
            <button
              ref={primaryBtnRef}
              type="button"
              data-testid="btn-export-fix-and-save"
              disabled={Boolean(busyAction)}
              onClick={() => onFixAndExport({ createBackup })}
              className="flex h-8 cursor-pointer items-center gap-1.5 rounded-md bg-kiviAccent px-3 text-[11px] font-semibold text-kiviAccentFg hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-40"
            >
              <Wrench className="h-3.5 w-3.5" />
              <span>
                {busyAction === 'fix'
                  ? 'Memperbaiki...'
                  : isValid
                    ? 'Export .bin Sekarang'
                    : isPartial
                      ? 'Perbaiki & Export (Partial)'
                      : 'Fix Checksum & Export'}
              </span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};
