import React, { useState } from 'react';
import { Check, RotateCcw, ShieldCheck, X } from 'lucide-react';
import type {
  BlindCandidateReviewDecision,
  BlindCandidateReviewRecord,
  BlindTableGeometry,
} from '../../lib/blindReviewModel.ts';
import { useMapStore } from '../../stores/useMapStore.ts';

export interface BlindReviewActionControlsProps {
  index: number;
  table: BlindTableGeometry;
  review: BlindCandidateReviewRecord | null;
  disabled?: boolean;
  compact?: boolean;
  layout?: 'inline' | 'grid';
  onReviewChange?: (
    table: BlindTableGeometry,
    decision: BlindCandidateReviewDecision | null
  ) => Promise<void> | void;
  onError?: (message: string) => void;
}

export const BlindReviewActionControls: React.FC<BlindReviewActionControlsProps> = ({
  index,
  table,
  review,
  disabled = false,
  compact = false,
  layout = 'inline',
  onReviewChange,
  onError,
}) => {
  const setBlindCandidateReview = useMapStore((s) => s.setBlindCandidateReview);
  const [saving, setSaving] = useState(false);

  const addrHex = table.address.toString(16).toUpperCase().padStart(4, '0');
  const isConfirmed = review?.decision === 'confirmed';
  const isRejected = review?.decision === 'rejected';

  const submitDecision = async (decision: BlindCandidateReviewDecision | null) => {
    if (disabled || saving) return;
    setSaving(true);
    try {
      if (onReviewChange) {
        await onReviewChange(table, decision);
      } else {
        await setBlindCandidateReview(table, decision, null);
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      onError?.(msg);
    } finally {
      setSaving(false);
    }
  };

  const isGrid = layout === 'grid';
  const btnPad = isGrid
    ? compact
      ? 'h-[26px] w-full justify-center px-1.5 text-[9.5px]'
      : 'h-7 w-full justify-center px-2 text-[10px]'
    : compact
      ? 'justify-center px-1.5 py-0.5 text-[9.5px]'
      : 'justify-center px-2 py-0.5 text-[10px]';

  const reviewBadge = review ? (
    <span
      data-testid={`badge-blind-manual-reviewed-${index}`}
      title={`Origin: ManualReviewed (${review.decision}) | ROM ${review.rom_sha256.slice(0, 12)}`}
      className={`inline-flex min-w-0 items-center gap-1 rounded border font-semibold ${
        compact ? 'px-1 py-0.5 text-[9px]' : 'px-1.5 py-0.5 text-[9.5px]'
      } ${
        isConfirmed
          ? 'border-kiviGreen/50 bg-kiviGreen/15 text-kiviGreen'
          : 'border-kiviRed/50 bg-kiviRed/15 text-kiviRed'
      }`}
    >
      <ShieldCheck className="h-2.5 w-2.5 shrink-0" aria-hidden="true" />
      <span className={isGrid ? 'truncate' : 'whitespace-nowrap'}>
        {isConfirmed ? 'ManualReviewed: Confirmed' : 'ManualReviewed: Rejected'}
      </span>
    </span>
  ) : null;

  const clearBtn = review ? (
    <button
      type="button"
      data-testid={`btn-blind-review-clear-${index}`}
      aria-label={`Clear manual review at 0x${addrHex}`}
      disabled={disabled || saving}
      onClick={() => void submitDecision(null)}
      className={`inline-flex shrink-0 cursor-pointer items-center justify-center gap-0.5 whitespace-nowrap rounded border border-kiviBorder bg-kiviBg text-kiviMuted hover:border-kiviAccent/60 hover:text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:cursor-not-allowed disabled:opacity-50 ${
        isGrid
          ? compact
            ? 'h-[22px] px-1.5 text-[9px]'
            : 'h-6 px-2 text-[9.5px]'
          : compact
            ? 'px-1.5 py-0.5 text-[9.5px]'
            : 'px-2 py-0.5 text-[10px]'
      }`}
    >
      <RotateCcw className="h-2.5 w-2.5 shrink-0" aria-hidden="true" />
      <span>Clear</span>
    </button>
  ) : null;

  const confirmBtn = (
    <button
      type="button"
      data-testid={`btn-blind-confirm-${index}`}
      aria-pressed={isConfirmed}
      aria-label={`Confirm candidate at 0x${addrHex}`}
      disabled={disabled || saving}
      onClick={() => void submitDecision(isConfirmed ? null : 'confirmed')}
      className={`inline-flex cursor-pointer items-center gap-1 whitespace-nowrap rounded border font-medium transition-colors focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:cursor-not-allowed disabled:opacity-50 ${btnPad} ${
        isConfirmed
          ? 'border-kiviGreen bg-kiviGreen/20 text-kiviGreen'
          : 'border-kiviBorder bg-kiviSurface text-kiviSecondary hover:border-kiviGreen/60 hover:text-kiviGreen'
      }`}
    >
      <Check className="h-2.5 w-2.5 shrink-0" aria-hidden="true" />
      <span>{isConfirmed ? 'Confirmed' : 'Confirm'}</span>
    </button>
  );

  const rejectBtn = (
    <button
      type="button"
      data-testid={`btn-blind-reject-${index}`}
      aria-pressed={isRejected}
      aria-label={`Reject candidate at 0x${addrHex}`}
      disabled={disabled || saving}
      onClick={() => void submitDecision(isRejected ? null : 'rejected')}
      className={`inline-flex cursor-pointer items-center gap-1 whitespace-nowrap rounded border font-medium transition-colors focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:cursor-not-allowed disabled:opacity-50 ${btnPad} ${
        isRejected
          ? 'border-kiviRed bg-kiviRed/20 text-kiviRed'
          : 'border-kiviBorder bg-kiviSurface text-kiviSecondary hover:border-kiviRed/60 hover:text-kiviRed'
      }`}
    >
      <X className="h-2.5 w-2.5 shrink-0" aria-hidden="true" />
      <span>{isRejected ? 'Rejected' : 'Reject'}</span>
    </button>
  );

  if (isGrid) {
    return (
      <div
        data-testid={`blind-review-controls-${index}`}
        className="w-full min-w-0 space-y-1"
      >
        {review && (
          <div className="flex w-full min-w-0 items-center justify-between gap-1.5">
            {reviewBadge}
            {clearBtn}
          </div>
        )}
        <div className={`grid w-full grid-cols-2 ${compact ? 'gap-1' : 'gap-1.5'}`}>
          {confirmBtn}
          {rejectBtn}
        </div>
      </div>
    );
  }

  return (
    <div
      data-testid={`blind-review-controls-${index}`}
      className="flex flex-wrap items-center gap-1"
    >
      {reviewBadge}
      {confirmBtn}
      {rejectBtn}
      {clearBtn}
    </div>
  );
};
