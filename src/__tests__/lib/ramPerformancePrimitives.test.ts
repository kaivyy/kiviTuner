import assert from 'node:assert/strict';
import test from 'node:test';
import {
  BoundedEffectCache,
  shrinkCanvasBackingStore,
  trimAllCanvasEffectCaches,
} from '../../lib/canvasLifecycle.ts';
import { Surface3DScratchPool } from '../../lib/surface3d.ts';
import { computeVirtualRowWindow } from '../../hooks/useVirtualRows.ts';
import {
  buildWorkspaceMapMatchIndex,
  findMatchingWorkspaceMap,
  matchBlindCandidateToDefinitions,
  type BlindCandidateMatchInput,
} from '../../lib/blindDefinitionMatch.ts';
import {
  buildMatrixCacheKey,
  clearMatrixCache,
  computeMapByteRanges,
  getCachedMatrix,
  invalidateMatrixCacheForRanges,
  mapHasUnresolvedLinks,
  putCachedMatrix,
} from '../../stores/mapStoreState.ts';
import type { MapDef } from '../../types/kivi.ts';

function fakeCanvas(width = 320, height = 180): HTMLCanvasElement {
  return { width, height } as unknown as HTMLCanvasElement;
}

function makeTestMap(
  id: string,
  address: number,
  rows = 2,
  cols = 2,
  origin: MapDef['origin'] = 'definition'
): MapDef {
  return {
    id,
    name: `Map ${id}`,
    category: 'Fuel',
    address,
    rows,
    cols,
    dtype: 'u16',
    endian: 'little',
    kind: 'table',
    origin,
    scaling: { equation: 'X', unit: 'ms', decimals: 1 },
  };
}

test('shrinkCanvasBackingStore and BoundedEffectCache evict to 0x0, reset on DPR change, and trim globally', () => {
  const evicted: HTMLCanvasElement[] = [];
  const cache = new BoundedEffectCache(2);
  cache.syncDpr(1);

  const c1 = fakeCanvas(100, 100);
  const c2 = fakeCanvas(200, 150);
  const c3 = fakeCanvas(300, 200);
  evicted.push(c1, c2, c3);

  cache.set('k1', c1);
  cache.set('k2', c2);
  assert.equal(cache.get('k1'), c1);
  cache.set('k3', c3);

  // `k2` was LRU so setting `k3` must evict `k2` and shrink its backing store to 0x0.
  assert.equal(cache.get('k2'), undefined);
  assert.equal(c2.width, 0);
  assert.equal(c2.height, 0);
  assert.equal(c1.width, 100);

  // DPR change must invalidate and shrink remaining surfaces.
  assert.equal(cache.syncDpr(2), true);
  assert.equal(cache.size, 0);
  assert.equal(c1.width, 0);
  assert.equal(c3.width, 0);

  const c4 = fakeCanvas(400, 240);
  cache.set('k4', c4);
  assert.equal(trimAllCanvasEffectCaches(), 1);
  assert.equal(c4.width, 0);
  assert.equal(c4.height, 0);

  const solo = fakeCanvas(50, 60);
  shrinkCanvasBackingStore(solo);
  assert.equal(solo.width, 0);
  assert.equal(solo.height, 0);
  cache.dispose();
});

test('Surface3DScratchPool reuses vertex and sort buffers across draws and releases backing memory', () => {
  const pool = new Surface3DScratchPool();
  const v1 = pool.acquireVertices(64);
  const s1 = pool.acquireSort(32);
  const v2 = pool.acquireVertices(32);
  const s2 = pool.acquireSort(16);

  assert.equal(v1.outX.buffer, v2.outX.buffer);
  assert.equal(s1.indices, s2.indices);
  assert.ok(pool.vertexCapacity >= 64);

  pool.release();
  assert.equal(pool.vertexCapacity, 0);
});

test('computeVirtualRowWindow bounds indices and spacer heights for scrolled, empty, and unmeasured containers', () => {
  assert.deepEqual(computeVirtualRowWindow(100, 400, 0, 32), {
    startIndex: 0,
    endIndex: 0,
    topSpacerPx: 0,
    bottomSpacerPx: 0,
  });

  const fallback = computeVirtualRowWindow(0, 0, 100, 28, 4, 25);
  assert.equal(fallback.startIndex, 0);
  assert.equal(fallback.endIndex, 25);
  assert.equal(fallback.bottomSpacerPx, 75 * 28);

  const scrolled = computeVirtualRowWindow(38 * 20, 380, 100, 38, 5);
  assert.equal(scrolled.startIndex, 15);
  assert.equal(scrolled.endIndex, 35);
  assert.equal(scrolled.topSpacerPx, 15 * 38);
  assert.equal(scrolled.bottomSpacerPx, 65 * 38);
});

test('buildWorkspaceMapMatchIndex produces identical results to linear workspace scans', () => {
  const defExact = makeTestMap('def_exact', 0x1000, 4, 4, 'definition');
  const defDiff = makeTestMap('def_diff', 0x2000, 8, 8, 'definition');
  const defOverlap = makeTestMap('def_overlap', 0x3004, 4, 4, 'definition');
  const wsMaps = [defExact, defDiff, defOverlap];
  const index = buildWorkspaceMapMatchIndex(wsMaps);

  const queries: BlindCandidateMatchInput[] = [
    {
      table: { address: 0x1000, rows: 4, cols: 4, cell_bits: 16, little_endian: true },
    },
    {
      table: { address: 0x2000, rows: 4, cols: 4, cell_bits: 16, little_endian: true },
    },
    {
      table: { address: 0x3000, rows: 4, cols: 4, cell_bits: 16, little_endian: true },
    },
    {
      table: { address: 0x9000, rows: 2, cols: 2, cell_bits: 8, little_endian: true },
    },
  ];

  for (const q of queries) {
    assert.deepEqual(
      matchBlindCandidateToDefinitions(q, index),
      matchBlindCandidateToDefinitions(q, wsMaps)
    );
    assert.deepEqual(findMatchingWorkspaceMap(q, index), findMatchingWorkspaceMap(q, wsMaps));
  }
});

test('invalidateMatrixCacheForRanges evicts overlapping maps, promotes disjoint maps, and preserves other documents', () => {
  clearMatrixCache();
  const mapA = makeTestMap('mapA', 0x100, 2, 2);
  const mapB = makeTestMap('mapB', 0x800, 2, 2);
  mapB.x_axis = {
    address: 0x900,
    length: 2,
    dtype: 'u16',
    endian: 'little',
    values: [1000, 2000],
    scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
  };

  assert.deepEqual(computeMapByteRanges(mapA), [[0x100, 0x108]]);
  assert.deepEqual(computeMapByteRanges(mapB), [
    [0x800, 0x808],
    [0x900, 0x904],
  ]);

  const kARev1 = buildMatrixCacheKey('doc-1', 1, mapA, 1);
  const kBRev1 = buildMatrixCacheKey('doc-1', 1, mapB, 1);
  const kOtherDoc = buildMatrixCacheKey('doc-2', 1, mapA, 1);

  putCachedMatrix(kARev1, [[1]], [[1]], [[1]], null, undefined, [], {
    docId: 'doc-1',
    revision: 1,
    mapDef: mapA,
  });
  putCachedMatrix(kBRev1, [[2]], [[2]], [[2]], null, undefined, [], {
    docId: 'doc-1',
    revision: 1,
    mapDef: mapB,
  });
  putCachedMatrix(kOtherDoc, [[9]], [[9]], [[9]], null, undefined, [], {
    docId: 'doc-2',
    revision: 1,
    mapDef: mapA,
  });

  // Dirty range inside mapA [0x100..0x102) must evict mapA, promote mapB to rev 2, and leave doc-2 untouched.
  invalidateMatrixCacheForRanges([[0x100, 0x102]], 'doc-1', 1, 2);

  assert.equal(getCachedMatrix(kARev1), undefined);
  assert.equal(getCachedMatrix(buildMatrixCacheKey('doc-1', 2, mapA, 1)), undefined);
  assert.equal(getCachedMatrix(kBRev1), undefined);
  assert.deepEqual(getCachedMatrix(buildMatrixCacheKey('doc-1', 2, mapB, 1))?.active, [[2]]);
  assert.deepEqual(getCachedMatrix(kOtherDoc)?.active, [[9]]);

  clearMatrixCache();
});

test('linked-table maps are always stale: unresolved links disable disjoint-range promotion', () => {
  const plain = makeTestMap('plain', 0x100, 2, 2);
  assert.equal(mapHasUnresolvedLinks(plain), false);

  const linkedVar: MapDef = {
    ...plain,
    id: 'linked_var',
    math_vars: [{ id: 'v1', kind: 'link', link_id: 'other_table' }],
  };
  assert.equal(mapHasUnresolvedLinks(linkedVar), true);

  const linkedAxis: MapDef = {
    ...plain,
    id: 'linked_axis',
    x_axis: {
      address: 0,
      length: 2,
      dtype: 'u16',
      endian: 'little',
      values: undefined,
      link_obj_id: 'axis_table',
      scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
    },
  };
  assert.equal(mapHasUnresolvedLinks(linkedAxis), true);

  const axisLinkedVar: MapDef = {
    ...plain,
    id: 'axis_linked_var',
    x_axis: {
      address: 0x300,
      length: 2,
      dtype: 'u16',
      endian: 'little',
      scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
      math_vars: [{ id: 'a1', kind: 'link', link_id: 'external_fn' }],
    },
  };
  assert.equal(mapHasUnresolvedLinks(axisLinkedVar), true);

  const inlineThatEq: MapDef = {
    ...plain,
    id: 'inline_that',
    scaling: { equation: 'X + THAT(0x400)', unit: '', decimals: 1 },
  };
  assert.equal(mapHasUnresolvedLinks(inlineThatEq), true);

  const inlineCellAddressEq: MapDef = {
    ...plain,
    id: 'inline_cell_addr',
    cell_equations: [{ row: 0, col: 0, equation: 'X * ADDRESS(0x500)' }],
  };
  assert.equal(mapHasUnresolvedLinks(inlineCellAddressEq), true);

  // A cached linked map gets no `ranges`, so invalidation evicts it on any dirty range
  // instead of promoting it to the next revision with a stale matrix.
  const kLinked = buildMatrixCacheKey('doc-1', 1, linkedVar, 1);
  putCachedMatrix(kLinked, [[3]], [[3]], [[3]], null, undefined, [], {
    docId: 'doc-1',
    revision: 1,
    mapDef: linkedVar,
  });
  invalidateMatrixCacheForRanges([[0x900, 0x904]], 'doc-1', 1, 2);
  assert.equal(getCachedMatrix(kLinked), undefined);
  assert.equal(getCachedMatrix(buildMatrixCacheKey('doc-1', 2, linkedVar, 1)), undefined);
  clearMatrixCache();
});
