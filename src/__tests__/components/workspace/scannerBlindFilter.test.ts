import test from 'node:test';
import assert from 'node:assert/strict';
import {
  filterBlindScanResults,
  matchesBlindSearchFilter,
  type BlindFilterableEntry,
} from '../../../components/workspace/scannerBlindFilter.ts';
import {
  filterCleanBlindEntriesForWorkspace,
  type ClassifiedBlindEntry,
} from '../../../components/modals/calibrationWorkbenchController.ts';
import type { BlindTable, MapClassification } from '../../../lib/workbenchBridge.ts';

function makeEntry(
  addr: number,
  rows: number,
  isCurve: boolean,
  cls: MapClassification | null
): BlindFilterableEntry {
  const table: BlindTable = {
    address: addr,
    rows,
    cols: 12,
    cell_bits: 16,
    little_endian: true,
    major_stride_bits: 0,
    minor_stride_bits: 0,
    raw_min: 10,
    raw_max: 200,
    matrix: [[10, 200]],
    x_axis: null,
    y_axis: null,
    suggested_scaling: { equation: 'X', unit: '', decimals: 0, rationale: 'test' },
    label: isCurve ? `Curve_0x${addr.toString(16)}` : `Map_0x${addr.toString(16)}`,
    is_curve: isCurve,
  };
  return { table, classification: cls };
}

const acceptedFuel: MapClassification = {
  rule_id: 'fuel_base',
  group_name: 'Fuel',
  role_name: 'Suspected Fuel Base',
  category: 'Fuel & Injection',
  unit: 'ms',
  equation: 'X',
  factor: 1,
  offset: 0,
  decimals: 1,
  min_region: 'TopLeft',
  max_region: 'BottomRight',
  is_proposal: true,
  rationale: 'matched',
  status: 'matched',
};

const conflictCls: MapClassification = {
  rule_id: 'ecu_identity_conflict',
  group_name: 'Identity Conflict Gate',
  role_name: 'Conflicting ECU Identity',
  category: 'Classification Conflict',
  unit: '',
  equation: 'X',
  factor: 1,
  offset: 0,
  decimals: 0,
  min_region: 'Inner',
  max_region: 'Inner',
  is_proposal: false,
  rationale: 'conflict',
  status: 'conflict',
  conflicts: ['conflict'],
  competing_rule_ids: ['a', 'b'],
};

const ambiguousCls: MapClassification = {
  ...conflictCls,
  rule_id: 'ambiguous_rule_tie',
  group_name: 'Ambiguity Gate',
  role_name: 'Ambiguous Classification',
  category: 'Ambiguous Match',
  status: 'ambiguous',
};

test('filterBlindScanResults keeps UI display and bulk-import filtering consistent', () => {
  const entries = [
    makeEntry(0x1000, 16, false, acceptedFuel),
    makeEntry(0x2000, 1, true, acceptedFuel),
    makeEntry(0x3000, 12, false, conflictCls),
    makeEntry(0x4000, 10, false, ambiguousCls),
  ];

  // Unfiltered dimension modes include all rows matching dimension filter
  assert.equal(filterBlindScanResults(entries, 'all', '').length, 4);
  assert.equal(filterBlindScanResults(entries, '2d', '').length, 3);
  assert.equal(filterBlindScanResults(entries, '1d', '').length, 1);

  // Accepted role/category search matches only accepted rows, never conflict/ambiguous diagnostic titles
  const byConflictWord = filterBlindScanResults(entries, 'all', 'conflict');
  assert.equal(byConflictWord.length, 0);
  const byAmbiguousWord = filterBlindScanResults(entries, 'all', 'ambiguous');
  assert.equal(byAmbiguousWord.length, 0);

  // Offset and label search still find conflict/ambiguous entries deterministically
  const byHex = filterBlindScanResults(entries, 'all', '0x3000');
  assert.deepEqual(
    byHex.map((e) => e.table.address),
    [0x3000]
  );

  // Role search + dimension filter narrows consistently
  const fuel2d = filterBlindScanResults(entries, '2d', 'injection');
  assert.deepEqual(
    fuel2d.map((e) => e.table.address),
    [0x1000]
  );
  assert.equal(matchesBlindSearchFilter(entries[0], '1d', 'injection'), false);
});

test('an active search query cannot smuggle unclean entries past the clean filter', () => {
  // ScannerDrawer narrows first (search/dim), then applies the production
  // clean filter over the full result set. This asserts the *production*
  // predicate, not a hand-rolled copy, so the test fails if the filter regresses.
  const flatEntry: ClassifiedBlindEntry = {
    table: { ...makeEntry(0x5000, 4, false, acceptedFuel).table, is_flat: true },
    classification: acceptedFuel,
  };
  const contradictedEntry: ClassifiedBlindEntry = {
    table: makeEntry(0x6000, 8, false, acceptedFuel).table,
    classification: acceptedFuel,
    confirmation: { outcome: 'contradicted' } as never,
  };
  const conflictEntry: ClassifiedBlindEntry = makeEntry(0x7000, 8, false, conflictCls);
  const okEntry: ClassifiedBlindEntry = makeEntry(0x8000, 8, false, acceptedFuel);

  const visible = filterBlindScanResults(
    [flatEntry, contradictedEntry, conflictEntry, okEntry],
    'all',
    'map'
  );
  assert.equal(visible.length, 4, 'query matches every entry by label');

  const importable = filterCleanBlindEntriesForWorkspace(visible);
  assert.deepEqual(
    importable.map((e) => e.table.address),
    [0x8000],
    'only the clean entry survives, even with an active query'
  );
});

test('object-identity clean set blocks unclean sibling sharing canonical key or address with clean winner', () => {
  const cleanWinner: ClassifiedBlindEntry = {
    table: makeEntry(0x9000, 8, false, acceptedFuel).table,
    classification: acceptedFuel,
    canonical_identity: { canonical_key: 'cmap:shared_9000' },
  };
  const uncleanSameKey: ClassifiedBlindEntry = {
    table: { ...makeEntry(0x9000, 8, false, conflictCls).table, is_flat: true },
    classification: conflictCls,
    canonical_identity: { canonical_key: 'cmap:shared_9000' },
  };
  const cleanNoKey: ClassifiedBlindEntry = {
    table: makeEntry(0x9400, 8, false, acceptedFuel).table,
    classification: acceptedFuel,
  };
  const uncleanSameAddrNoKey: ClassifiedBlindEntry = {
    table: { ...makeEntry(0x9400, 8, false, conflictCls).table, is_flat: true },
    classification: conflictCls,
  };

  const allEntries = [cleanWinner, uncleanSameKey, cleanNoKey, uncleanSameAddrNoKey];
  const cleanSet = new Set(filterCleanBlindEntriesForWorkspace(allEntries, []));
  const visible = filterBlindScanResults(allEntries, 'all', 'map');
  const importable = visible.filter((e) => cleanSet.has(e));

  assert.equal(importable.length, 2);
  assert.ok(importable.includes(cleanWinner));
  assert.ok(importable.includes(cleanNoKey));
  assert.ok(!importable.includes(uncleanSameKey));
  assert.ok(!importable.includes(uncleanSameAddrNoKey));
});
