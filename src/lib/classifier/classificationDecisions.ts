/**
 * UI-facing classification decision and stale-epoch predicates.
 */

import type { MapClassification } from '../workbenchBridge.ts';
import type { ClassificationEpoch } from './classifierSchema.ts';

export function isAcceptedClassification(cls: MapClassification | null | undefined): boolean {
  return Boolean(cls && (cls.status ?? 'matched') === 'matched' && cls.is_proposal);
}

export function isConflictOrAmbiguousClassification(
  cls: MapClassification | null | undefined
): boolean {
  return Boolean(cls && (cls.status === 'conflict' || cls.status === 'ambiguous'));
}

export function buildClassificationEpochKey(epoch: ClassificationEpoch): string {
  return `${epoch.activeDocId ?? 'none'}|rev:${epoch.romRevision}|size:${epoch.effectiveRomSize}|rom:${epoch.hasRom ? 1 : 0}`;
}

export function isClassificationEpochCurrent(
  expected: ClassificationEpoch,
  current: ClassificationEpoch
): boolean {
  return (
    expected.activeDocId === current.activeDocId &&
    expected.romRevision === current.romRevision &&
    expected.effectiveRomSize === current.effectiveRomSize &&
    expected.hasRom === current.hasRom
  );
}
