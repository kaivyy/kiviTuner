import React, { useEffect, useRef, useState } from 'react';
import { Check, Copy } from 'lucide-react';
import type { MapRelationshipRecord } from '../../lib/bridge/scannerV3Bridge';
import { summarizeCandidateRelationships } from './blindDraftWorkflowModel';

interface BlindCandidateMetaRowProps {
  canonicalKey?: string | null;
  relationships?: readonly MapRelationshipRecord[] | null;
  isColumnMajor?: boolean;
  majorStrideBits?: number;
}

export const BlindCandidateMetaRow: React.FC<BlindCandidateMetaRowProps> = React.memo(
  ({ canonicalKey, relationships, isColumnMajor, majorStrideBits }) => {
    const [copied, setCopied] = useState(false);
    const copyTimerRef = useRef<number | null>(null);
    const relBadge = summarizeCandidateRelationships(relationships, canonicalKey);
    const hasCustomLayout = Boolean(isColumnMajor) || Boolean(majorStrideBits && majorStrideBits !== 0);

    useEffect(
      () => () => {
        if (copyTimerRef.current !== null) {
          window.clearTimeout(copyTimerRef.current);
          copyTimerRef.current = null;
        }
      },
      []
    );

    if (!canonicalKey && !relBadge && !hasCustomLayout) {
      return null;
    }

    const shortHash = canonicalKey
      ? canonicalKey.replace(/^cmap:/, '').slice(0, 10)
      : '';

    const handleCopyKey = () => {
      if (!canonicalKey) return;
      if (typeof navigator !== 'undefined' && navigator.clipboard?.writeText) {
        void navigator.clipboard.writeText(canonicalKey).catch(() => {});
      }
      setCopied(true);
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
      copyTimerRef.current = window.setTimeout(() => {
        copyTimerRef.current = null;
        setCopied(false);
      }, 1200);
    };

    return (
      <div className="mb-1.5 flex flex-wrap items-center gap-1 text-[9.5px]">
        {relBadge && (
          <span
            data-testid="blind-relationship-badge"
            title={relBadge.explanation}
            className={`rounded border px-1.5 py-0.5 font-medium ${
              relBadge.requiresReview
                ? 'border-kiviWarn/50 bg-kiviWarn/15 text-kiviWarn'
                : 'border-kiviBorder bg-kiviSurface text-kiviSecondary'
            }`}
          >
            {relBadge.label}
          </span>
        )}
        {hasCustomLayout && (
          <span className="rounded border border-kiviBorder bg-kiviSurface px-1.5 py-0.5 text-kiviSecondary tabular-nums">
            {isColumnMajor ? 'Col-Major' : 'Strided'}
            {majorStrideBits ? ` ${majorStrideBits}b` : ''}
          </span>
        )}
        {canonicalKey && (
          <button
            type="button"
            onClick={handleCopyKey}
            aria-label={`Copy canonical fingerprint ${canonicalKey}`}
            title={`Copy canonical ID: ${canonicalKey}`}
            className="inline-flex cursor-pointer items-center gap-1 rounded border border-kiviBorder/80 bg-kiviSurface px-1.5 py-0.5 font-mono text-[9px] text-kiviSecondary hover:border-kiviAccent/60 hover:text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent"
          >
            <span>#{shortHash}</span>
            {copied ? (
              <Check className="h-2.5 w-2.5 text-kiviAccent" aria-hidden="true" />
            ) : (
              <Copy className="h-2.5 w-2.5" aria-hidden="true" />
            )}
          </button>
        )}
      </div>
    );
  }
);
BlindCandidateMetaRow.displayName = 'BlindCandidateMetaRow';
