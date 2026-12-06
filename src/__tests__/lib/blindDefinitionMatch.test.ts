import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { MapDef } from '../../types/kivi.ts';
import {
  findMatchingWorkspaceMap,
  matchBlindCandidateToDefinitions,
  type BlindCandidateMatchInput,
} from '../../lib/blindDefinitionMatch.ts';

function defMap(overrides: Partial<MapDef> & Pick<MapDef, 'id' | 'name'>): MapDef {
  return {
    id: overrides.id,
    name: overrides.name,
    category: overrides.category ?? 'Fuel',
    address: overrides.address ?? 0x4000,
    rows: overrides.rows ?? 8,
    cols: overrides.cols ?? 8,
    dtype: overrides.dtype ?? 'u16',
    endian: overrides.endian ?? 'little',
    kind: overrides.kind ?? 'table',
    origin: overrides.origin ?? 'definition',
    scaling: overrides.scaling ?? { equation: 'X', unit: 'mg', decimals: 1 },
    source_records: overrides.source_records,
  };
}

const sampleCandidate: BlindCandidateMatchInput = {
  table: {
    address: 0x4000,
    rows: 8,
    cols: 8,
    cell_bits: 16,
    is_signed: false,
    is_float: false,
    little_endian: true,
  },
};

test('matchBlindCandidateToDefinitions identifies exact matches, already-linked 2src, layout diffs, overlaps, and misses', () => {
  const exactUnlinked = defMap({ id: 'xdf_1', name: 'Fuel Main' });
  const mExact = matchBlindCandidateToDefinitions(sampleCandidate, [exactUnlinked]);
  assert.equal(mExact?.kind, 'exact');
  if (mExact?.kind === 'exact') {
    assert.equal(mExact.map.id, 'xdf_1');
    assert.equal(mExact.isAlreadyLinked, false);
  }

  const exactLinked = defMap({
    id: 'xdf_1',
    name: 'Fuel Main',
    source_records: [
      {
        source_id: 'xdf:a',
        source_name: 'a.xdf',
        source_format: 'xdf',
        original_id: 'xdf_1',
        original_name: 'Fuel Main',
        address: 0x4000,
        rows: 8,
        cols: 8,
        dtype: 'u16',
        endian: 'little',
        is_active: true,
      },
      {
        source_id: 'blind_v3',
        source_name: 'Blind Auto V3',
        source_format: 'blind_v3',
        original_id: 'blind_v3_004000',
        original_name: 'Fuel',
        address: 0x4000,
        rows: 8,
        cols: 8,
        dtype: 'u16',
        endian: 'little',
        is_active: false,
      },
    ],
  });
  const mLinked = matchBlindCandidateToDefinitions(sampleCandidate, [exactLinked]);
  assert.equal(mLinked?.kind, 'exact');
  if (mLinked?.kind === 'exact') {
    assert.equal(mLinked.isAlreadyLinked, true);
  }

  const diffLayout = defMap({
    id: 'xdf_diff',
    name: 'Fuel Alt',
    endian: 'big',
    rows: 10,
  });
  const mDiff = matchBlindCandidateToDefinitions(sampleCandidate, [diffLayout]);
  assert.equal(mDiff?.kind, 'diff_layout');
  if (mDiff?.kind === 'diff_layout') {
    assert.ok(mDiff.diffs.some((d) => d.includes('10x8 vs 8x8')));
    assert.ok(mDiff.diffs.some((d) => d.includes('BE vs U16 LE')));
  }

  const overlapDef = defMap({
    id: 'xdf_ov',
    name: 'Fuel Neighbor',
    address: 0x4020,
    rows: 8,
    cols: 8,
  });
  const mOverlap = matchBlindCandidateToDefinitions(sampleCandidate, [overlapDef]);
  assert.equal(mOverlap?.kind, 'overlap');
  if (mOverlap?.kind === 'overlap') {
    assert.equal(mOverlap.overlapPct, 75);
  }

  const unrelatedDef = defMap({
    id: 'xdf_far',
    name: 'Spark Far',
    address: 0x9000,
  });
  assert.equal(matchBlindCandidateToDefinitions(sampleCandidate, [unrelatedDef]), null);

  const blindExisting = defMap({
    id: 'blind_existing',
    name: 'Blind Fuel',
    origin: 'blind_v3',
    category: 'Auto-Detected / Fuel',
  });
  assert.equal(matchBlindCandidateToDefinitions(sampleCandidate, [blindExisting]), null);
  assert.equal(
    findMatchingWorkspaceMap(sampleCandidate, [blindExisting])?.id,
    'blind_existing'
  );
});
