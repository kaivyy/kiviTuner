//! Tests for the sidebar map tree model.

import test from 'node:test';
import assert from 'node:assert/strict';
import {
  UNCATEGORISED,
  buildMapFolderTree,
  classifyMapParamType,
  classifyMapSource,
  collectFolderPaths,
  computeSidebarTreeModel,
  countMaps,
  countMapsByParamType,
  countMapsBySource,
  filterMapTree,
  filterMapTreeByParamType,
  filterMapTreeBySource,
  findFolderPathsForMap,
  flattenVisibleTreeRows,
  filterMapTreeByVisibility,
  groupFolderTreesBySource,
  groupMapsByCategory,
  splitCategoryPath,
  stripRedundantBlindCategoryPrefix,
} from '../../../components/editor/mapTreeModel.ts';
import type { MapDef } from '../../../types/kivi';

function map(name: string, category: string): MapDef {
  return {
    id: name,
    name,
    category,
    address: 0,
    rows: 1,
    cols: 1,
    dataType: 'u8',
    endianness: 'le',
    units: '',
    scaling: { kind: 'linear', factor: 1, offset: 0 },
  } as unknown as MapDef;
}

test('maps are grouped by their category', () => {
  const groups = groupMapsByCategory([
    map('Fuel Main', 'Fuel'),
    map('Ignition Main', 'Ignition'),
    map('Fuel Idle', 'Fuel'),
  ]);
  assert.equal(groups.length, 2);
  const fuel = groups.find((g) => g.category === 'Fuel');
  assert.equal(fuel?.maps.length, 2);
});

test('an empty category becomes Uncategorised', () => {
  const groups = groupMapsByCategory([map('Loose', ''), map('Blank', '   ')]);
  assert.equal(groups.length, 1);
  assert.equal(groups[0].category, UNCATEGORISED);
  assert.equal(groups[0].maps.length, 2);
});

test('Uncategorised sorts last', () => {
  const groups = groupMapsByCategory([
    map('A', ''),
    map('B', 'Zebra'),
    map('C', 'Alpha'),
  ]);
  assert.deepEqual(
    groups.map((g) => g.category),
    ['Alpha', 'Zebra', UNCATEGORISED]
  );
});

test('categories sort alphabetically', () => {
  const groups = groupMapsByCategory([
    map('x', 'Zulu'),
    map('y', 'Alpha'),
    map('z', 'Mike'),
  ]);
  assert.deepEqual(
    groups.map((g) => g.category),
    ['Alpha', 'Mike', 'Zulu']
  );
});

test('maps sort by name within a category', () => {
  const groups = groupMapsByCategory([
    map('Charlie', 'F'),
    map('Alpha', 'F'),
    map('Bravo', 'F'),
  ]);
  assert.deepEqual(
    groups[0].maps.map((m) => m.name),
    ['Alpha', 'Bravo', 'Charlie']
  );
});

test('the input array is not mutated', () => {
  const input = [map('B', 'F'), map('A', 'F')];
  const before = input.map((m) => m.name);
  groupMapsByCategory(input);
  assert.deepEqual(input.map((m) => m.name), before);
});

test('an empty input yields no groups', () => {
  assert.deepEqual(groupMapsByCategory([]), []);
});

test('filtering matches names case-insensitively', () => {
  const groups = groupMapsByCategory([
    map('Fuel Main', 'Fuel'),
    map('Ignition Main', 'Ignition'),
  ]);
  const hits = filterMapTree(groups, 'FUEL');
  assert.equal(hits.length, 1);
  assert.equal(hits[0].maps.length, 1);
});

test('filtering drops groups with no match', () => {
  const groups = groupMapsByCategory([
    map('Fuel Main', 'Fuel'),
    map('Ignition Main', 'Ignition'),
  ]);
  const hits = filterMapTree(groups, 'zzz');
  assert.equal(hits.length, 0);
});

test('an empty query returns every group unchanged', () => {
  const groups = groupMapsByCategory([map('A', 'F'), map('B', 'I')]);
  assert.equal(filterMapTree(groups, '   ').length, 2);
});

test('the map count adds up across groups', () => {
  const groups = groupMapsByCategory([
    map('A', 'F'),
    map('B', 'F'),
    map('C', 'I'),
  ]);
  assert.equal(countMaps(groups), 3);
});

test('countMaps of an empty tree is zero', () => {
  assert.equal(countMaps([]), 0);
});

test('classifyMapParamType, countMapsByParamType, and filterMapTreeByParamType separate 2D, 1D, and 1x1 scalars', () => {
  const s = { ...map('RevLimit', 'Limiters'), rows: 1, cols: 1 };
  const c = { ...map('WOTSpark', 'Spark'), rows: 1, cols: 12 };
  const t = { ...map('MainFuel', 'Fuel'), rows: 16, cols: 16 };
  assert.equal(classifyMapParamType(s), 'scalar');
  assert.equal(classifyMapParamType(c), '1d');
  assert.equal(classifyMapParamType(t), '2d');

  const counts = countMapsByParamType([s, c, t]);
  assert.deepEqual(counts, { all: 3, '2d': 1, '1d': 1, scalar: 1 });

  const tree = groupMapsByCategory([s, c, t]);
  assert.equal(filterMapTreeByParamType(tree, 'scalar')[0].maps[0].name, 'RevLimit');
  assert.equal(filterMapTreeByParamType(tree, '1d')[0].maps[0].name, 'WOTSpark');
  assert.equal(filterMapTreeByParamType(tree, '2d')[0].maps[0].name, 'MainFuel');
});

test('buildMapFolderTree constructs nested folders, counts, and selected-map ancestor paths', () => {
  assert.deepEqual(splitCategoryPath('Auto-Detected / 2D Tables (16-bit)'), [
    'Auto-Detected',
    '2D Tables (16-bit)',
  ]);
  assert.deepEqual(splitCategoryPath('Fuel > Main'), ['Fuel', 'Main']);

  const maps = [
    { ...map('Fuel Table A', 'Auto-Detected / 2D Tables (16-bit)'), id: 'm1' },
    { ...map('Curve A', 'Auto-Detected / 1D Curves (16-bit)'), id: 'm2' },
    { ...map('Spark Main', 'Ignition'), id: 'm3' },
    { ...map('Loose Map', ''), id: 'm4' },
  ];
  const folders = buildMapFolderTree(groupMapsByCategory(maps));
  assert.deepEqual(
    folders.map((f) => [f.name, f.totalCount]),
    [
      ['Auto-Detected', 2],
      ['Ignition', 1],
      [UNCATEGORISED, 1],
    ]
  );

  const autoNode = folders[0];
  assert.equal(autoNode.folders.length, 2);
  assert.deepEqual(findFolderPathsForMap(folders, 'm1'), [
    'Auto-Detected',
    'Auto-Detected/2D Tables (16-bit)',
  ]);
  assert.equal(collectFolderPaths(folders).length, 5);
});

test('classifyMapSource, countMapsBySource, filterMapTreeBySource, and groupFolderTreesBySource isolate XDF vs Blind Scan vs Custom', () => {
  const xdfFuel: MapDef = { ...map('Main Fuel', 'Fuel'), id: 'map_100', origin: 'definition' };
  const blindFuel: MapDef = {
    ...map('Blind Fuel (0x200)', 'Auto-Detected / Fuel'),
    id: 'blind_v2_200_8x8',
    origin: 'blind_scan',
  };
  const customHex: MapDef = {
    ...map('Hex Map', 'Custom Tables'),
    id: 'map_hex_300',
    origin: 'custom',
  };
  const legacyBlind: MapDef = {
    ...map('Suspected Spark', 'Auto-Detected / Ignition'),
    id: 'cand_400',
  };

  assert.equal(classifyMapSource(xdfFuel), 'definition');
  assert.equal(classifyMapSource(blindFuel), 'blind_scan');
  assert.equal(classifyMapSource(customHex), 'custom');
  assert.equal(classifyMapSource(legacyBlind), 'blind_scan');

  const counts = countMapsBySource([xdfFuel, blindFuel, customHex, legacyBlind]);
  assert.deepEqual(counts, { all: 4, definition: 1, blind_scan: 2, custom: 1 });

  const grouped = groupMapsByCategory([xdfFuel, blindFuel, customHex, legacyBlind]);
  assert.equal(filterMapTreeBySource(grouped, 'definition').length, 1);
  assert.equal(filterMapTreeBySource(grouped, 'blind_scan').length, 2);

  const sections = groupFolderTreesBySource(grouped);
  assert.deepEqual(
    sections.map((s) => [s.source, s.totalCount]),
    [
      ['definition', 1],
      ['blind_scan', 2],
      ['custom', 1],
    ]
  );
  assert.equal(sections[0].folders[0].name, 'Fuel');
  assert.equal(sections[1].folders[0].name, 'Fuel');
  assert.equal(stripRedundantBlindCategoryPrefix('Auto-Detected / Fuel & Injection'), 'Fuel & Injection');
  assert.equal(stripRedundantBlindCategoryPrefix('Auto-Detected'), 'Unclassified');

  // Blind-Scan-only workspace also strips the redundant leading Auto-Detected folder.
  const blindOnlyTree = groupMapsByCategory([blindFuel, legacyBlind]);
  const blindOnlyModel = computeSidebarTreeModel(blindOnlyTree, 'all', 'all', 'all', 0, null);
  assert.equal(blindOnlyModel.showSeparatedSections, false);
  assert.deepEqual(
    blindOnlyModel.folderTree.map((f) => f.name),
    ['Fuel', 'Ignition']
  );
});

test('filterMapTree supports boolean expressions and filterMapTreeByVisibility filters vis_level cleanly', () => {
  const m1: MapDef = { ...map('Main Fuel', 'Fuel / Main'), id: 'm1', address: 0x100, vis_level: 1 };
  const m2: MapDef = { ...map('Idle Fuel', 'Fuel / Idle'), id: 'm2', address: 0x200, vis_level: 4 };
  const m3: MapDef = { ...map('Ignition High', 'Ignition'), id: 'm3', address: 0x300, vis_level: 2 };
  const tree = groupMapsByCategory([m1, m2, m3]);

  const boolHits = filterMapTree(tree, '(fuel OR ignition) AND NOT idle');
  assert.deepEqual(
    boolHits.flatMap((g) => g.maps.map((m) => m.id)),
    ['m1', 'm3']
  );

  assert.deepEqual(
    filterMapTreeByVisibility(tree, 'max', 2).flatMap((g) => g.maps.map((m) => m.id)),
    ['m1', 'm3']
  );
  assert.deepEqual(
    filterMapTreeByVisibility(tree, 'exact', 4).flatMap((g) => g.maps.map((m) => m.id)),
    ['m2']
  );
  assert.equal(filterMapTreeByVisibility(tree, 'all', 2).length, 3);
});

test('computeSidebarTreeModel and flattenVisibleTreeRows produce deterministic single-pass virtual rows', () => {
  const maps: MapDef[] = [
    { ...map('Fuel Table', 'Fuel / Main'), id: 'def_1', origin: 'definition', rows: 16, cols: 16 } as MapDef,
    { ...map('Boost Curve', 'Fuel / Boost'), id: 'blind_1', origin: 'blind_scan', rows: 1, cols: 12 } as MapDef,
    { ...map('Trim Scalar', 'Custom'), id: 'cust_1', origin: 'custom', rows: 1, cols: 1 } as MapDef,
  ];
  const grouped = groupMapsByCategory(maps);
  const model = computeSidebarTreeModel(grouped, 'all', 'all', 'all', 0, 'blind_1');
  assert.equal(model.showSeparatedSections, true);
  assert.equal(model.sourceCounts.all, 3);
  assert.equal(model.sourceCounts.blind_scan, 1);
  assert.equal(model.typeCounts['2d'], 1);
  assert.equal(model.typeCounts['1d'], 1);
  assert.equal(model.typeCounts.scalar, 1);

  const collapsed = flattenVisibleTreeRows(model, new Set(), new Set(), false);
  assert.equal(
    collapsed.filter((r) => r.kind === 'map').length,
    0
  );

  const expandedAll = flattenVisibleTreeRows(model, new Set(), new Set(), true);
  assert.deepEqual(
    expandedAll.filter((r) => r.kind === 'map').map((r) => (r.kind === 'map' ? r.map.id : '')),
    ['def_1', 'blind_1', 'cust_1']
  );
});

test('groupMapsByCategory uses natural numeric sort and places Unclassified/DTC after tuning domains', () => {
  const groups = groupMapsByCategory([
    map('16x16 U16 Map', 'Auto-Detected / Ignition & Timing'),
    map('10-pt U16 Curve', 'Auto-Detected / Fuel & Injection'),
    map('8-pt U16 Curve', 'Auto-Detected / Fuel & Injection'),
    map('Raw Junk', 'Auto-Detected / Unclassified / 2D Tables'),
    map('DTC Switch Bank', 'Auto-Detected / Diagnostics & DTC'),
    map('Fuel Draft', 'Auto-Detected / Suspected / Fuel & Injection'),
  ]);
  const folders = buildMapFolderTree(filterMapTreeBySource(groups, 'all'));
  const cleanSections = computeSidebarTreeModel(groups, 'blind_scan', 'all', 'all', 0, null);
  assert.deepEqual(
    cleanSections.folderTree.map((f) => f.name),
    ['Fuel & Injection', 'Ignition & Timing', 'Suspected', 'Diagnostics & DTC', 'Unclassified']
  );
  assert.deepEqual(
    cleanSections.folderTree[0].maps.map((m) => m.name),
    ['8-pt U16 Curve', '10-pt U16 Curve']
  );
  assert.equal(folders[0].name, 'Auto-Detected');
});
