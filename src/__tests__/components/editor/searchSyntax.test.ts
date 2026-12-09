import test from 'node:test';
import assert from 'node:assert/strict';
import type { MapDef } from '../../../types/kivi.ts';
import { buildSearchPredicate, mapToSearchableItem } from '../../../components/editor/searchSyntax.ts';

function sampleMap(overrides: Partial<MapDef> = {}): MapDef {
  return {
    id: 'm1',
    name: 'Main Fuel Target',
    category: 'Fuel / Primary',
    description: 'High load mixture',
    address: 0x1200,
    rows: 16,
    cols: 16,
    dtype: 'u16',
    endian: 'little',
    scaling: { equation: 'X * 0.01', unit: 'AFR', decimals: 2 },
    unique_id: '0x1200',
    ...overrides,
  };
}

test('searchSyntax supports AND, OR, NOT, negation, quotes, and field prefixes', () => {
  const maps = [
    sampleMap({ id: '1', name: 'Main Fuel Target', category: 'Fuel / Primary', address: 0x1200 }),
    sampleMap({ id: '2', name: 'Idle Fuel Trim', category: 'Fuel / Idle', address: 0x1400, scaling: { equation: 'X', unit: '%', decimals: 1 } }),
    sampleMap({ id: '3', name: 'High Octane Ignition', category: 'Ignition', address: 0x2200, scaling: { equation: 'X * 0.5', unit: 'deg', decimals: 1 } }),
  ];

  const matchFuelNotIdle = buildSearchPredicate('fuel AND NOT idle');
  assert.deepEqual(
    maps.filter((m) => matchFuelNotIdle(mapToSearchableItem(m))).map((m) => m.id),
    ['1']
  );

  const matchPrefix = buildSearchPredicate('(cat:ignition OR unit:AFR) -trim');
  assert.deepEqual(
    maps.filter((m) => matchPrefix(mapToSearchableItem(m))).map((m) => m.id),
    ['1', '3']
  );

  const matchAddr = buildSearchPredicate('addr:0x1400');
  assert.deepEqual(
    maps.filter((m) => matchAddr(mapToSearchableItem(m))).map((m) => m.id),
    ['2']
  );

  const matchPhrase = buildSearchPredicate('"High Octane Ignition"');
  assert.deepEqual(
    maps.filter((m) => matchPhrase(mapToSearchableItem(m))).map((m) => m.id),
    ['3']
  );
});

test('searchSyntax requires uppercase AND/OR/NOT so lowercase conjunctions match literally', () => {
  const maps = [
    sampleMap({ id: '1', name: 'Fuel and Spark Map', category: 'Primary' }),
    sampleMap({ id: '2', name: 'Fuel Target', category: 'Spark' }),
    sampleMap({ id: '3', name: 'Idle or Boost Control', category: 'Air' }),
    sampleMap({ id: '4', name: 'Not Ready Flag', category: 'Flags' }),
  ];

  const literalAnd = buildSearchPredicate('Fuel and Spark');
  assert.deepEqual(
    maps.filter((m) => literalAnd(mapToSearchableItem(m))).map((m) => m.id),
    ['1']
  );

  const literalOr = buildSearchPredicate('Idle or Boost');
  assert.deepEqual(
    maps.filter((m) => literalOr(mapToSearchableItem(m))).map((m) => m.id),
    ['3']
  );

  const literalNot = buildSearchPredicate('Not Ready');
  assert.deepEqual(
    maps.filter((m) => literalNot(mapToSearchableItem(m))).map((m) => m.id),
    ['4']
  );

  const trailingOp = buildSearchPredicate('Fuel AND');
  assert.deepEqual(
    maps.filter((m) => trailingOp(mapToSearchableItem(m))).map((m) => m.id),
    ['1', '2']
  );

  const paddedDraft = sampleMap({
    id: '5',
    address: 0x1a40,
    origin: 'blind_v3',
  });
  assert.equal(buildSearchPredicate('addr:001a40')(mapToSearchableItem(paddedDraft)), true);
  assert.equal(buildSearchPredicate('status:blind_draft')(mapToSearchableItem(paddedDraft)), true);
});
