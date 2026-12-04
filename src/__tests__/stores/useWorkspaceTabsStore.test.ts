import test from 'node:test';
import assert from 'node:assert/strict';
import { useWorkspaceTabsStore } from '../../stores/useWorkspaceTabsStore.ts';

test('useWorkspaceTabsStore manages tabs, split pane, pinning, and cap eviction', () => {
  const s = useWorkspaceTabsStore;
  s.getState().reset();

  s.getState().syncMapTab(
    {
      id: 'fuel_1',
      name: 'Main Fuel',
      category: 'Fuel',
      address: 0x1000,
      rows: 4,
      cols: 4,
      dtype: 'u16',
      endian: 'little',
      scaling: { equation: 'X', unit: 'ms', decimals: 2 },
    },
    'map-split'
  );
  assert.strictEqual(s.getState().tabs.length, 1);
  assert.strictEqual(s.getState().activeTabId, 'map:fuel_1');

  s.getState().openTab({ id: 'tool:hex', kind: 'hex', title: 'Hex Viewer' });
  assert.strictEqual(s.getState().activeTabId, 'tool:hex');

  s.getState().toggleSplitView();
  assert.strictEqual(s.getState().splitTabId, 'map:fuel_1');

  s.getState().setSplitRatio(0.95);
  assert.strictEqual(s.getState().splitRatio, 0.75);

  s.getState().togglePinTab('map:fuel_1');
  s.getState().closeTab('map:fuel_1');
  assert.ok(s.getState().tabs.some((t) => t.id === 'map:fuel_1'), 'pinned tab must not close');

  s.getState().togglePinTab('map:fuel_1');
  s.getState().closeTab('tool:hex');
  assert.strictEqual(s.getState().activeTabId, 'map:fuel_1');
  assert.strictEqual(s.getState().splitTabId, null);

  for (let i = 0; i < 30; i++) {
    s.getState().openTab({ id: `extra-${i}`, kind: 'waveform', title: `Wave ${i}` });
  }
  assert.ok(s.getState().tabs.length <= 24, 'tab strip enforces 24-tab ceiling');
  s.getState().reset();
});

test('syncMapTab respects forceKind so switching from split_3d back to 2D table updates existing tab kind', () => {
  const s = useWorkspaceTabsStore;
  s.getState().reset();

  const fuelMap = {
    id: 'fuel_main',
    name: 'Main Fuel',
    category: 'Fuel',
    address: 0x2000,
    rows: 16,
    cols: 16,
    dtype: 'u16' as const,
    endian: 'little' as const,
    scaling: { equation: 'X', unit: 'ms', decimals: 2 },
  };

  s.getState().syncMapTab(fuelMap, 'map-split');
  assert.strictEqual(s.getState().tabs.find((t) => t.id === 'map:fuel_main')?.kind, 'map-split');

  // Default behavior preserves existing kind when simply re-selecting the map
  s.getState().syncMapTab(fuelMap, 'map-table');
  assert.strictEqual(s.getState().tabs.find((t) => t.id === 'map:fuel_main')?.kind, 'map-split');

  // Explicit layout switch uses forceKind=true and returns to 2D table cleanly
  s.getState().syncMapTab(fuelMap, 'map-table', true);
  assert.strictEqual(s.getState().tabs.find((t) => t.id === 'map:fuel_main')?.kind, 'map-table');

  s.getState().syncMapTab(fuelMap, 'map-3d', true);
  assert.strictEqual(s.getState().tabs.find((t) => t.id === 'map:fuel_main')?.kind, 'map-3d');

  // Must emit a single atomic store update so active pill never glitches between renders
  let emitCount = 0;
  const unsub = s.subscribe(() => {
    emitCount += 1;
  });
  s.getState().syncMapTab(fuelMap, 'map-table', true);
  unsub();
  assert.strictEqual(emitCount, 1);
  assert.strictEqual(s.getState().tabs.find((t) => t.id === 'map:fuel_main')?.kind, 'map-table');
  s.getState().reset();
});

test('detachTab, dockTab, setDetachedTabKind, and closeDetachedTab keep tab state consistent without duplicates', () => {
  const s = useWorkspaceTabsStore;
  s.getState().reset();

  s.getState().openTab({ id: 'map:fuel', kind: 'map-table', title: 'Fuel VE', mapId: 'fuel', pinned: true });
  s.getState().openTab({ id: 'tool:hex', kind: 'hex', title: 'Hex Viewer' });
  s.getState().openInSplit({ id: 'map:fuel', kind: 'map-table', title: 'Fuel VE', mapId: 'fuel' });

  s.getState().detachTab('map:fuel');
  assert.strictEqual(s.getState().tabs.length, 1);
  assert.strictEqual(s.getState().splitTabId, null);
  assert.strictEqual(s.getState().detachedTabs.length, 1);
  assert.strictEqual(s.getState().detachedTabs[0].id, 'map:fuel');

  s.getState().setDetachedTabKind('map:fuel', 'map-3d');
  assert.strictEqual(s.getState().detachedTabs[0].kind, 'map-3d');

  s.getState().dockTab('map:fuel');
  assert.strictEqual(s.getState().detachedTabs.length, 0);
  assert.strictEqual(s.getState().tabs.length, 2);
  assert.strictEqual(s.getState().activeTabId, 'map:fuel');
  assert.strictEqual(s.getState().tabs.find((t) => t.id === 'map:fuel')?.kind, 'map-3d');

  s.getState().detachTab('tool:hex');
  assert.strictEqual(s.getState().detachedTabs.length, 1);
  s.getState().closeDetachedTab('tool:hex');
  assert.strictEqual(s.getState().detachedTabs.length, 0);
  s.getState().reset();
});

test('syncActiveDocument isolates workspace tabs across multiple open ROM documents', () => {
  const s = useWorkspaceTabsStore;
  s.getState().reset();

  const fuelMap = {
    id: 'fuel_doc1',
    name: 'Fuel Doc 1',
    category: 'Fuel',
    address: 0x100,
    rows: 8,
    cols: 8,
    dtype: 'u8' as const,
    endian: 'little' as const,
    scaling: { equation: 'X', unit: '%', decimals: 1 },
  };
  const ignMap = {
    id: 'ign_doc2',
    name: 'Ign Doc 2',
    category: 'Ignition',
    address: 0x200,
    rows: 8,
    cols: 8,
    dtype: 'u8' as const,
    endian: 'little' as const,
    scaling: { equation: 'X', unit: 'deg', decimals: 1 },
  };

  s.getState().syncActiveDocument('rom-1');
  s.getState().syncMapTab(fuelMap, 'map-table');
  s.getState().openTab({ id: 'tool:hex', kind: 'hex', title: 'Hex Viewer' });
  s.getState().openInSplit({ id: 'map:fuel_doc1', kind: 'map-table', title: 'Fuel Doc 1', mapId: 'fuel_doc1' });
  assert.strictEqual(s.getState().tabs.length, 2);
  assert.strictEqual(s.getState().activeTabId, 'tool:hex');
  assert.strictEqual(s.getState().splitTabId, 'map:fuel_doc1');
  assert.ok(s.getState().tabs.every((t) => t.docId === 'rom-1'));

  // Switch to ROM 2 -> bottom tabs must start completely separate, not mix ROM 1 tabs
  s.getState().syncActiveDocument('rom-2');
  assert.deepEqual(s.getState().tabs, []);
  assert.strictEqual(s.getState().activeTabId, null);
  assert.strictEqual(s.getState().splitTabId, null);

  s.getState().syncMapTab(ignMap, 'map-3d');
  assert.strictEqual(s.getState().tabs.length, 1);
  assert.strictEqual(s.getState().tabs[0].id, 'map:ign_doc2');
  assert.strictEqual(s.getState().tabs[0].docId, 'rom-2');

  // Switch back to ROM 1 -> restores exact ROM 1 tabs + active + split state
  s.getState().syncActiveDocument('rom-1');
  assert.strictEqual(s.getState().tabs.length, 2);
  assert.deepEqual(
    s.getState().tabs.map((t) => t.id),
    ['map:fuel_doc1', 'tool:hex']
  );
  assert.strictEqual(s.getState().activeTabId, 'tool:hex');
  assert.strictEqual(s.getState().splitTabId, 'map:fuel_doc1');

  // Detach a tab in ROM 1, close inactive ROM 2 -> ROM 2 tabs purged cleanly, ROM 1 intact
  s.getState().removeDocumentTabs('rom-2');
  assert.strictEqual(s.getState().activeDocKey, 'rom-1');
  assert.strictEqual(s.getState().getAllDocumentTabsSnapshots()['rom-2'], undefined);

  // Detach in ROM 1 then close active ROM 1 -> detached tab for ROM 1 purged cleanly
  s.getState().detachTab('tool:hex');
  assert.strictEqual(s.getState().detachedTabs.length, 1);
  s.getState().removeDocumentTabs('rom-1', null);
  assert.strictEqual(s.getState().activeDocKey, null);
  assert.deepEqual(s.getState().tabs, []);
  assert.strictEqual(s.getState().detachedTabs.length, 0);

  // Hydrate snapshots from persisted session
  s.getState().hydrateDocumentTabs('rom-2', {
    'rom-1': {
      tabs: [{ id: 'tool:waveform', kind: 'waveform', title: '2D Waveform' }],
      activeTabId: 'tool:waveform',
      splitTabId: null,
      splitRatio: 0.5,
    },
    'rom-2': {
      tabs: [{ id: 'map:ign_doc2', kind: 'map-3d', title: 'Ign Doc 2', mapId: 'ign_doc2' }],
      activeTabId: 'map:ign_doc2',
      splitTabId: null,
      splitRatio: 0.6,
    },
  });
  assert.strictEqual(s.getState().activeDocKey, 'rom-2');
  assert.strictEqual(s.getState().activeTabId, 'map:ign_doc2');
  assert.strictEqual(s.getState().splitRatio, 0.6);
  const all = s.getState().getAllDocumentTabsSnapshots();
  assert.strictEqual(all['rom-1'].tabs[0].docId, 'rom-1');
  assert.strictEqual(all['rom-2'].tabs[0].docId, 'rom-2');
  s.getState().reset();
});

test('per-ROM detachedTabs isolation, dockTab docId stamping, pruneMissingMapTabs, and unscoped isolation on close', () => {
  const s = useWorkspaceTabsStore;
  s.getState().reset();

  const mapA = {
    id: 'map_a',
    name: 'Fuel A',
    category: 'Fuel',
    address: 0x100,
    rows: 4,
    cols: 4,
    dtype: 'u8' as const,
    endian: 'little' as const,
    scaling: { equation: 'X', unit: '%', decimals: 1 },
  };
  const mapKeep = { ...mapA, id: 'map_keep', name: 'Keep Map', address: 0x200 };

  // Pre-existing unscoped tab must NEVER be restored after closing the last ROM
  s.getState().openTab({ id: 'tool:scanner', kind: 'scanner', title: 'Scanner' });

  s.getState().syncActiveDocument('rom-1');
  s.getState().syncMapTab(mapA, 'map-table');
  s.getState().syncMapTab(mapKeep, 'map-3d');
  s.getState().openTab({ id: 'tool:hex', kind: 'hex', title: 'Hex Viewer' });
  s.getState().detachTab('map:map_a');
  assert.strictEqual(s.getState().detachedTabs.length, 1);
  assert.strictEqual(s.getState().detachedTabs[0].docId, 'rom-1');

  // Switching to rom-2 must isolate detachedTabs too
  s.getState().syncActiveDocument('rom-2');
  assert.strictEqual(s.getState().detachedTabs.length, 0);
  s.getState().openTab({ id: 'tool:waveform', kind: 'waveform', title: '2D Waveform' });
  s.getState().detachTab('tool:waveform');
  assert.strictEqual(s.getState().detachedTabs.length, 1);
  assert.strictEqual(s.getState().detachedTabs[0].docId, 'rom-2');

  // Switch back to rom-1, dockTab must stamp docId and only rom-1 detached tab is present
  s.getState().syncActiveDocument('rom-1');
  assert.deepEqual(
    s.getState().detachedTabs.map((t) => t.id),
    ['map:map_a']
  );
  s.getState().dockTab('map:map_a');
  assert.strictEqual(s.getState().detachedTabs.length, 0);
  assert.strictEqual(s.getState().tabs.find((t) => t.id === 'map:map_a')?.docId, 'rom-1');

  // pruneMissingMapTabs removes deleted/unloaded maps while preserving tool tabs + valid maps
  s.getState().pruneMissingMapTabs(new Set(['map_keep']));
  assert.deepEqual(
    s.getState().tabs.map((t) => t.id),
    ['map:map_keep', 'tool:hex']
  );

  // Closing rom-1 to rom-2 then rom-2 to null must NOT revive earlier unscoped tabs
  s.getState().removeDocumentTabs('rom-1', 'rom-2');
  assert.strictEqual(s.getState().activeDocKey, 'rom-2');
  assert.deepEqual(
    s.getState().detachedTabs.map((t) => t.id),
    ['tool:waveform']
  );
  s.getState().removeDocumentTabs('rom-2', null);
  assert.strictEqual(s.getState().activeDocKey, null);
  assert.deepEqual(s.getState().tabs, []);
  assert.deepEqual(s.getState().detachedTabs, []);
  s.getState().reset();
});
