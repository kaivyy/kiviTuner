import type { BlindTable, MapClassification } from '../../lib/workbenchBridge.ts';
import { isAcceptedClassification } from '../../lib/ruleMatchingContract.ts';

export type BlindDimFilter = 'all' | '2d' | '1d';

export interface BlindFilterableEntry {
  readonly table: BlindTable;
  readonly classification: MapClassification | null;
}

/**
 * Shared pure filter predicate used by both the ScannerDrawer list view and
 * the "Import Filtered Tables to Explorer" action so UI display and bulk import
 * always operate on the exact same item set.
 */
export function matchesBlindSearchFilter(
  entry: BlindFilterableEntry,
  dimFilter: BlindDimFilter,
  searchQuery: string
): boolean {
  const is1d = Boolean(entry.table.is_curve || entry.table.rows <= 1);
  const dimOk = dimFilter === 'all' ? true : dimFilter === '1d' ? is1d : !is1d;
  if (!dimOk) return false;

  const q = searchQuery.trim().toLowerCase();
  if (!q) return true;

  const hex = `0x${entry.table.address.toString(16).toLowerCase()}`;
  const accepted = isAcceptedClassification(entry.classification) ? entry.classification : null;
  const role = accepted?.role_name.toLowerCase() ?? '';
  const cat = accepted?.category.toLowerCase() ?? '';
  const lbl = entry.table.label.toLowerCase();
  return hex.includes(q) || role.includes(q) || cat.includes(q) || lbl.includes(q);
}

export function filterBlindScanResults<T extends BlindFilterableEntry>(
  results: readonly T[],
  dimFilter: BlindDimFilter,
  searchQuery: string
): T[] {
  return results.filter((entry) => matchesBlindSearchFilter(entry, dimFilter, searchQuery));
}
