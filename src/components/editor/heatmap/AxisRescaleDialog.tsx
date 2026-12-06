import React, { useEffect, useMemo, useRef, useState } from 'react';
import type { AxisDef } from '../../../types/kivi';
import { isAxisRomEditable } from '../../../lib/matrixRom';
import { useAnimatedPresence } from '../../../hooks/useAnimatedPresence';
import { useDialogFocusTrap } from '../../../hooks/useDialogFocusTrap';
import { formatWriteErrorMessage } from '../scalarFlagModel';

interface AxisRescaleDialogProps {
  open: boolean;
  mapTitle: string;
  romSize?: number;
  xAxisDef?: AxisDef | null;
  yAxisDef?: AxisDef | null;
  xLabels?: (string | number)[];
  yLabels?: (string | number)[];
  onApply: (
    axisKind: 'x' | 'y',
    newBreakpoints: number[],
    resampleZ: boolean
  ) => Promise<boolean | void> | boolean | void;
  onClose: () => void;
}

function resolveAxisDraft(axis: AxisDef | null | undefined): number[] | null {
  if (!axis || axis.length <= 0) return null;
  if (
    axis.values &&
    axis.values.length === axis.length &&
    axis.values.every((v) => Number.isFinite(v))
  ) {
    return [...axis.values];
  }
  return null;
}

function isStrictlyMonotonic(vals: number[]): boolean {
  if (vals.length <= 1) return true;
  let asc = true;
  let desc = true;
  for (let i = 1; i < vals.length; i++) {
    if (!(vals[i] > vals[i - 1])) asc = false;
    if (!(vals[i] < vals[i - 1])) desc = false;
  }
  return asc || desc;
}

export const AxisRescaleDialog: React.FC<AxisRescaleDialogProps> = ({
  open,
  mapTitle,
  romSize,
  xAxisDef,
  yAxisDef,
  xLabels: _xLabels,
  yLabels: _yLabels,
  onApply,
  onClose,
}) => {
  const presence = useAnimatedPresence(open, 110);
  const xEditable = useMemo(() => isAxisRomEditable(xAxisDef, romSize), [xAxisDef, romSize]);
  const yEditable = useMemo(() => isAxisRomEditable(yAxisDef, romSize), [yAxisDef, romSize]);

  const [axisKind, setAxisKind] = useState<'x' | 'y'>('y');
  const [draftValues, setDraftValues] = useState<string[]>([]);
  const [linearStart, setLinearStart] = useState<string>('');
  const [linearEnd, setLinearEnd] = useState<string>('');
  const [resampleZ, setResampleZ] = useState<boolean>(true);
  const [busy, setBusy] = useState<boolean>(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const dialogFormRef = useRef<HTMLFormElement>(null);

  useDialogFocusTrap(dialogFormRef, open, onClose, !busy);

  useEffect(() => {
    if (!open) return;
    const preferred: 'x' | 'y' = yEditable ? 'y' : 'x';
    setAxisKind(preferred);
    setErrorMsg(null);
  }, [open, xEditable, yEditable]);

  const activeAxis = axisKind === 'x' ? xAxisDef : yAxisDef;

  useEffect(() => {
    if (!open) return;
    const vals = resolveAxisDraft(activeAxis);
    if (!vals) {
      setDraftValues([]);
      setLinearStart('');
      setLinearEnd('');
      setResampleZ(false);
      setErrorMsg(
        activeAxis?.conversion_error
          ? `Axis scaling conversion failed (${activeAxis.conversion_error}); axis rescaling is disabled.`
          : 'ROM axis breakpoints are not hydrated; axis rescaling is disabled.'
      );
      return;
    }
    const dec = Math.max(0, Math.min(4, activeAxis?.scaling?.decimals ?? 0));
    setDraftValues(vals.map((v) => v.toFixed(dec)));
    setLinearStart(vals.length > 0 ? vals[0].toFixed(dec) : '');
    setLinearEnd(vals.length > 1 ? vals[vals.length - 1].toFixed(dec) : '');
    setResampleZ(vals.length > 1 && isStrictlyMonotonic(vals));
    setErrorMsg(null);
  }, [open, axisKind, activeAxis]);

  if (!presence.mounted || (!xEditable && !yEditable)) {
    return null;
  }

  const dec = Math.max(0, Math.min(6, activeAxis?.scaling?.decimals ?? 0));

  const handleFillLinear = () => {
    const start = Number.parseFloat(linearStart);
    const end = Number.parseFloat(linearEnd);
    const count = draftValues.length;
    if (!Number.isFinite(start) || !Number.isFinite(end) || count === 0) {
      setErrorMsg('Enter valid finite Start and End values for linear fill.');
      return;
    }
    const next = Array.from({ length: count }, (_, idx) => {
      if (count === 1) return start.toFixed(dec);
      const val = start + ((end - start) * idx) / (count - 1);
      return val.toFixed(dec);
    });
    setDraftValues(next);
    setErrorMsg(null);
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const nums = draftValues.map((s) => Number.parseFloat(s.trim()));
    if (nums.length === 0 || nums.some((n) => !Number.isFinite(n))) {
      setErrorMsg('All axis breakpoints must be valid numbers.');
      return;
    }
    setBusy(true);
    setErrorMsg(null);
    try {
      const ok = await onApply(axisKind, nums, resampleZ);
      if (ok === false) {
        setErrorMsg('Axis update was rejected by validation or ROM bounds check.');
        return;
      }
      onClose();
    } catch (err) {
      setErrorMsg(
        formatWriteErrorMessage(
          err,
          'Axis update was rejected by validation or ROM bounds check.'
        )
      );
    } finally {
      setBusy(false);
    }
  };

  return (
    <div
      className={`kivi-backdrop fixed inset-0 z-50 flex items-center justify-center p-4 ${
        presence.state === 'closing' ? 'kivi-anim-backdrop-out' : 'kivi-anim-backdrop-in'
      }`}
      role="dialog"
      aria-modal="true"
      aria-label="Edit ROM Axis and Resample Table"
      data-testid="axis-rescale-dialog"
      onClick={(e) => {
        if (e.target === e.currentTarget && !busy) onClose();
      }}
    >
      <form
        ref={dialogFormRef}
        onSubmit={(e) => void handleSubmit(e)}
        className={`max-h-[90vh] w-full max-w-lg space-y-3 overflow-y-auto rounded-2xl kivi-floating-window bg-kiviSurface p-4 text-xs text-kiviInk ${
          presence.state === 'closing' ? 'kivi-anim-pop-out' : 'kivi-anim-pop-in'
        }`}
      >
        <div className="flex items-center justify-between gap-2">
          <div>
            <h4 className="text-sm font-semibold">Edit ROM Axis Breakpoints</h4>
            <p className="text-[11px] text-kiviMuted">{mapTitle}</p>
          </div>
          <div className="flex items-center gap-1 rounded-lg border border-kiviBorder/60 bg-kiviBg p-0.5">
            {xEditable && (
              <button
                type="button"
                data-testid="axis-tab-x"
                onClick={() => setAxisKind('x')}
                className={`rounded-md px-2.5 py-1 text-[11px] font-medium transition-colors ${
                  axisKind === 'x'
                    ? 'bg-kiviAccent text-kiviAccentFg'
                    : 'text-kiviSecondary hover:text-kiviInk'
                }`}
              >
                X Axis ({xAxisDef?.length ?? 0})
              </button>
            )}
            {yEditable && (
              <button
                type="button"
                data-testid="axis-tab-y"
                onClick={() => setAxisKind('y')}
                className={`rounded-md px-2.5 py-1 text-[11px] font-medium transition-colors ${
                  axisKind === 'y'
                    ? 'bg-kiviAccent text-kiviAccentFg'
                    : 'text-kiviSecondary hover:text-kiviInk'
                }`}
              >
                Y Axis ({yAxisDef?.length ?? 0})
              </button>
            )}
          </div>
        </div>

        {activeAxis && (
          <div className="flex flex-wrap items-center gap-3 rounded-md border border-kiviBorder/60 bg-kiviBg px-2.5 py-1.5 font-sans text-[10px] text-kiviSecondary">
            <span>Addr: 0x{activeAxis.address.toString(16).toUpperCase()}</span>
            <span>Type: {activeAxis.dtype.toUpperCase()}</span>
            <span>Endian: {activeAxis.endian}</span>
            <span>Eq: {activeAxis.scaling?.equation || 'X'}</span>
          </div>
        )}

        <div className="flex flex-wrap items-end gap-2 rounded-md border border-kiviBorder/60 bg-kiviBg p-2">
          <div className="flex-1 min-w-[90px]">
            <label className="mb-0.5 block text-[10px] text-kiviMuted" htmlFor="axis-lin-start">
              Start
            </label>
            <input
              id="axis-lin-start"
              type="number"
              step="any"
              value={linearStart}
              onChange={(e) => setLinearStart(e.target.value)}
              className="w-full rounded border border-kiviBorder/70 bg-kiviSurface px-2 py-1 font-sans text-xs text-kiviInk tabular-nums"
            />
          </div>
          <div className="flex-1 min-w-[90px]">
            <label className="mb-0.5 block text-[10px] text-kiviMuted" htmlFor="axis-lin-end">
              End
            </label>
            <input
              id="axis-lin-end"
              type="number"
              step="any"
              value={linearEnd}
              onChange={(e) => setLinearEnd(e.target.value)}
              className="w-full rounded border border-kiviBorder/70 bg-kiviSurface px-2 py-1 font-sans text-xs text-kiviInk tabular-nums"
            />
          </div>
          <button
            type="button"
            data-testid="axis-fill-linear-btn"
            disabled={busy || draftValues.length === 0}
            onClick={handleFillLinear}
            className="rounded border border-kiviBorder bg-kiviElevated px-2.5 py-1 text-[11px] font-medium text-kiviInk hover:border-kiviAccent disabled:opacity-40"
          >
            Fill Linear
          </button>
        </div>

        <div className="grid max-h-48 grid-cols-4 gap-1.5 overflow-y-auto rounded-md border border-kiviBorder/60 bg-kiviBg p-2 sm:grid-cols-6">
          {draftValues.map((val, idx) => (
            <label key={idx} className="flex flex-col gap-0.5">
              <span className="font-sans text-[9px] text-kiviMuted">#{idx}</span>
              <input
                type="number"
                step="any"
                aria-label={`Breakpoint ${idx}`}
                data-testid={`axis-bp-input-${idx}`}
                value={val}
                onChange={(e) => {
                  const next = [...draftValues];
                  next[idx] = e.target.value;
                  setDraftValues(next);
                }}
                className="w-full rounded border border-kiviBorder/70 bg-kiviSurface px-1.5 py-1 font-sans text-[11px] text-kiviInk tabular-nums focus-visible:outline-2 focus-visible:outline-kiviAccent"
              />
            </label>
          ))}
        </div>

        <label className="flex cursor-pointer items-center gap-2 rounded-md border border-kiviBorder/60 bg-kiviBg px-2.5 py-2 text-[11px]">
          <input
            type="checkbox"
            checked={resampleZ}
            onChange={(e) => setResampleZ(e.target.checked)}
            data-testid="axis-resample-z-checkbox"
            className="h-3.5 w-3.5 rounded accent-kiviAccent"
          />
          <span>Resample Z table values along this axis to preserve curve shape (1 atomic undo)</span>
        </label>

        {errorMsg && (
          <p
            data-testid="axis-rescale-error"
            role="alert"
            className="rounded border border-kiviRed/40 bg-kiviRed/10 px-2.5 py-1.5 text-[11px] text-kiviRed"
          >
            {errorMsg}
          </p>
        )}

        <div className="flex justify-end gap-2 pt-1">
          <button
            type="button"
            disabled={busy}
            onClick={onClose}
            className="rounded border border-kiviBorder bg-kiviBg px-3 py-1 text-kiviSecondary hover:text-kiviInk disabled:opacity-40"
          >
            Cancel
          </button>
          <button
            type="submit"
            disabled={busy || draftValues.length === 0}
            data-testid="axis-rescale-apply"
            className="rounded bg-kiviAccent px-3 py-1 font-semibold text-kiviAccentFg disabled:opacity-50"
          >
            {busy ? 'Applying...' : 'Write Axis to ROM'}
          </button>
        </div>
      </form>
    </div>
  );
};
