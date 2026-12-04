import test from 'node:test';
import assert from 'node:assert/strict';
import { useMapStore } from '../../stores/useMapStore.ts';
import { desktopDocMeta } from '../../stores/mapStoreState.ts';
import { useWorkspaceTabsStore } from '../../stores/useWorkspaceTabsStore.ts';
import {
  applyRestoredSessionToStores,
  bridgeClearWorkspaceRecentRoms,
  fromRustTabsSnapshot,
  getRecentClearedSeq,
  loadLocalRecentRoms,
  saveLocalRecentRoms,
  toRustTabsSnapshot,
  type RestoredWorkspaceSession,
} from '../../lib/bridge/sessionHistoryBridge.ts';
import { withMockTauriDesktop } from '../../testUtils/tauriTestHelpers.ts';
import type { MapDef } from '../../types/kivi.ts';

function makeMap(id: string, name: string, addr: number): MapDef {
  return {
    id,
    name,
    category: 'Fuel',
    address: addr,
    rows: 4,
    cols: 4,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: 'ms', decimals: 1 },
  };
}

function makeMockStorage(): Storage {
  const data = new Map<string, string>();
  return {
    get length() {
      return data.size;
    },
    clear() {
      data.clear();
    },
    getItem(key: string) {
      return data.get(key) ?? null;
    },
    key(index: number) {
      return Array.from(data.keys())[index] ?? null;
    },
    removeItem(key: string) {
      data.delete(key);
    },
    setItem(key: string, value: string) {
      data.set(key, value);
    },
  };
}

test('multi-ROM open, switch, and close isolate bottom workspace tabs cleanly', async () => {
  useMapStore.getState().reset();
  useWorkspaceTabsStore.getState().reset();

  const romA = new Uint8Array(4096).fill(0x11);
  const romB = new Uint8Array(4096).fill(0x22);

  await useMapStore.getState().openRomDocument(romA, { docId: 'doc-a', label: 'tune_a.bin' });
  assert.strictEqual(useMapStore.getState().activeDocId, 'doc-a');
  useWorkspaceTabsStore.getState().syncMapTab(makeMap('fuel_a', 'Fuel A', 0x100), 'map-table');
  useWorkspaceTabsStore.getState().openTab({ id: 'tool:hex', kind: 'hex', title: 'Hex Viewer' });
  assert.deepEqual(
    useWorkspaceTabsStore.getState().tabs.map((t) => t.id),
    ['map:fuel_a', 'tool:hex']
  );

  // Opening second ROM clears bottom tabs so doc-a's tabs never leak into doc-b
  await useMapStore.getState().openRomDocument(romB, { docId: 'doc-b', label: 'tune_b.bin' });
  assert.strictEqual(useMapStore.getState().activeDocId, 'doc-b');
  assert.deepEqual(useWorkspaceTabsStore.getState().tabs, []);

  useWorkspaceTabsStore.getState().openTab({ id: 'tool:waveform', kind: 'waveform', title: '2D Waveform' });
  useWorkspaceTabsStore.getState().syncMapTab(makeMap('ign_b', 'Ign B', 0x200), 'map-3d');
  assert.deepEqual(
    useWorkspaceTabsStore.getState().tabs.map((t) => t.id),
    ['tool:waveform', 'map:ign_b']
  );

  // Switching back to doc-a restores exact tabs + active tab for doc-a
  await useMapStore.getState().switchRomDocument('doc-a');
  assert.strictEqual(useMapStore.getState().activeDocId, 'doc-a');
  assert.deepEqual(
    useWorkspaceTabsStore.getState().tabs.map((t) => t.id),
    ['map:fuel_a', 'tool:hex']
  );
  assert.strictEqual(useWorkspaceTabsStore.getState().activeTabId, 'tool:hex');

  // Switching back to doc-b restores doc-b tabs
  await useMapStore.getState().switchRomDocument('doc-b');
  assert.deepEqual(
    useWorkspaceTabsStore.getState().tabs.map((t) => t.id),
    ['tool:waveform', 'map:ign_b']
  );

  // Closing inactive doc-a removes doc-a tabs while leaving doc-b untouched
  await useMapStore.getState().closeRomDocument('doc-a');
  assert.strictEqual(useWorkspaceTabsStore.getState().getAllDocumentTabsSnapshots()['doc-a'], undefined);
  assert.deepEqual(
    useWorkspaceTabsStore.getState().tabs.map((t) => t.id),
    ['tool:waveform', 'map:ign_b']
  );

  // Closing active doc-b clears tabs back to empty unscoped state
  await useMapStore.getState().closeActiveRom();
  assert.strictEqual(useMapStore.getState().activeDocId, null);
  assert.deepEqual(useWorkspaceTabsStore.getState().tabs, []);

  useMapStore.getState().reset();
  useWorkspaceTabsStore.getState().reset();
});

test('localStorage recent ROM persistence deduplicates, bounds length, and tolerates corruption', () => {
  const storage = makeMockStorage();

  const entries = Array.from({ length: 20 }, (_, i) => ({
    id: `path:C:\\tunes\\rom_${i}.bin`,
    label: `rom_${i}.bin`,
    filePath: `C:\\tunes\\rom_${i}.bin`,
    size: 512 * 1024,
    sha256: `${i}`.repeat(64).slice(0, 64),
    loadedAt: 1_700_000_000_000 + i,
  }));
  // Duplicate path entry should be collapsed
  saveLocalRecentRoms([entries[0], ...entries], storage);

  const loaded = loadLocalRecentRoms(storage);
  assert.strictEqual(loaded.length, 16);
  assert.strictEqual(loaded[0].label, 'rom_0.bin');

  storage.setItem('kivituner-recent-roms-v1', '{not valid json');
  assert.deepEqual(loadLocalRecentRoms(storage), []);
});

test('applyRestoredSessionToStores rehydrates multi-ROM metadata, recent ROMs, and isolated tabs', () => {
  useMapStore.getState().reset();
  useWorkspaceTabsStore.getState().reset();
  desktopDocMeta.clear();

  const mapA = makeMap('fuel_a', 'Fuel A', 0x100);
  const mapB = makeMap('ign_b', 'Ign B', 0x200);
  const rustTabsA = toRustTabsSnapshot({
    tabs: [
      { id: 'map:fuel_a', kind: 'map-table', title: 'Fuel A', mapId: 'fuel_a', docId: 'rom-1' },
    ],
    activeTabId: 'map:fuel_a',
    splitTabId: null,
    splitRatio: 0.55,
  });
  assert.strictEqual(fromRustTabsSnapshot(rustTabsA).splitRatio, 0.55);

  const restored: RestoredWorkspaceSession = {
    session: {
      active_doc_id: 'rom-1',
      loaded: true,
      size: 65536,
      hashes: { md5: 'm1', sha1: 's1', sha256: 'a'.repeat(64) },
      base_address: 0x80000,
      map_count: 1,
      undo: {
        can_undo: true,
        can_redo: false,
        undo_count: 1,
        redo_count: 0,
        last_label: 'Restored session edits',
        revision: 2,
      },
      workspace_revision: 5,
      rom_revision: 3,
      maps_revision: 2,
      documents: [
        {
          id: 'rom-1',
          label: 'civic_tune.bin',
          file_path: 'C:\\Tunes\\civic_tune.bin',
          loaded: true,
          size: 65536,
          sha256: 'a'.repeat(64),
          md5: 'm1',
          base_address: 0x80000,
          map_count: 1,
          undo: {
            can_undo: true,
            can_redo: false,
            undo_count: 1,
            redo_count: 0,
            last_label: 'Restored session edits',
            revision: 2,
          },
          is_active: true,
        },
        {
          id: 'rom-2',
          label: 'civic_stock.bin',
          file_path: 'C:\\Tunes\\civic_stock.bin',
          loaded: true,
          size: 65536,
          sha256: 'b'.repeat(64),
          md5: 'm2',
          base_address: null,
          map_count: 1,
          undo: {
            can_undo: false,
            can_redo: false,
            undo_count: 0,
            redo_count: 0,
            last_label: null,
            revision: 0,
          },
          is_active: false,
        },
      ],
    },
    maps: [mapA],
    xdf_details: null,
    commits: [{ id: 1, message: 'Stage 1 fuel', timestamp: 1700000100, delta_count: 4 }],
    savepoints: [],
    annotations: [],
    recent_roms: [
      {
        id: 'path:C:\\Tunes\\civic_tune.bin',
        label: 'civic_tune.bin',
        file_path: 'C:\\Tunes\\civic_tune.bin',
        size: 65536,
        sha256: 'a'.repeat(64),
        loaded_at: 1700000200,
      },
    ],
    tabs_by_doc_id: {
      'rom-1': rustTabsA,
      'rom-2': toRustTabsSnapshot({
        tabs: [
          { id: 'map:ign_b', kind: 'map-3d', title: 'Ign B', mapId: 'ign_b', docId: 'rom-2' },
        ],
        activeTabId: 'map:ign_b',
        splitTabId: null,
        splitRatio: 0.52,
      }),
    },
    doc_meta: {
      'rom-1': { selectedMapId: 'fuel_a', maps: [mapA], checksumStatus: 'valid' },
      'rom-2': { selectedMapId: 'ign_b', maps: [mapB], checksumStatus: 'valid' },
    },
  };

  applyRestoredSessionToStores(
    restored,
    [],
    (partial) => useMapStore.setState(partial),
    (activeDocId, byDocId) =>
      useWorkspaceTabsStore.getState().hydrateDocumentTabs(activeDocId, byDocId),
    false
  );

  const mapState = useMapStore.getState();
  assert.strictEqual(mapState.activeDocId, 'rom-1');
  assert.strictEqual(mapState.romBaseAddress, 0x80000);
  assert.strictEqual(mapState.selectedMapId, 'fuel_a');
  assert.strictEqual(mapState.recentRoms.length, 1);
  assert.strictEqual(mapState.projectCommits.length, 1);
  assert.strictEqual(desktopDocMeta.get('rom-2')?.selectedMapId, 'ign_b');

  assert.strictEqual(useWorkspaceTabsStore.getState().activeDocKey, 'rom-1');
  assert.deepEqual(
    useWorkspaceTabsStore.getState().tabs.map((t) => t.id),
    ['map:fuel_a']
  );

  useWorkspaceTabsStore.getState().syncActiveDocument('rom-2');
  assert.deepEqual(
    useWorkspaceTabsStore.getState().tabs.map((t) => t.id),
    ['map:ign_b']
  );

  useMapStore.getState().reset();
  useWorkspaceTabsStore.getState().reset();
});

test('desktop refreshRomSession and importSmartFiles isolate maps/selection across ROM switches', async () => {
  useMapStore.getState().reset();
  useWorkspaceTabsStore.getState().reset();
  desktopDocMeta.clear();

  const mapA = makeMap('fuel_a', 'Fuel A', 0x100);
  const mapB = makeMap('ign_b', 'Ign B', 0x200);
  const summaryA = {
    active_doc_id: 'rom-a',
    loaded: true,
    size: 4096,
    hashes: { md5: 'ma', sha1: 'sa', sha256: 'a'.repeat(64) },
    base_address: 0x1000,
    map_count: 1,
    undo: { can_undo: false, can_redo: false, undo_count: 0, redo_count: 0, last_label: null, revision: 1 },
    workspace_revision: 1,
    rom_revision: 1,
    maps_revision: 1,
    documents: [
      {
        id: 'rom-a',
        label: 'rom_a.bin',
        file_path: 'rom_a.bin',
        loaded: true,
        size: 4096,
        sha256: 'a'.repeat(64),
        md5: 'ma',
        base_address: 0x1000,
        map_count: 1,
        undo: { can_undo: false, can_redo: false, undo_count: 0, redo_count: 0, last_label: null, revision: 1 },
        is_active: true,
      },
    ],
  };
  const summaryB = {
    ...summaryA,
    active_doc_id: 'rom-b',
    hashes: { md5: 'mb', sha1: 'sb', sha256: 'b'.repeat(64) },
    base_address: 0x2000,
    workspace_revision: 2,
    documents: [
      { ...summaryA.documents[0], is_active: false },
      {
        id: 'rom-b',
        label: 'rom_b.bin',
        file_path: 'rom_b.bin',
        loaded: true,
        size: 4096,
        sha256: 'b'.repeat(64),
        md5: 'mb',
        base_address: 0x2000,
        map_count: 1,
        undo: { can_undo: false, can_redo: false, undo_count: 0, redo_count: 0, last_label: null, revision: 1 },
        is_active: true,
      },
    ],
  };

  let activeBackendDoc: 'rom-a' | 'rom-b' = 'rom-a';

  await withMockTauriDesktop(
    (cmd) => {
      if (cmd === 'get_rom_session_summary') {
        return activeBackendDoc === 'rom-a' ? summaryA : summaryB;
      }
      if (cmd === 'get_workspace_maps') {
        return activeBackendDoc === 'rom-a' ? [mapA] : [mapB];
      }
      if (cmd === 'import_files_batch_smart_cmd') {
        activeBackendDoc = 'rom-b';
        return {
          loaded_rom: true,
          loaded_definitions: true,
          loaded_project: false,
          awaiting_confirmation: false,
          maps: [mapB],
          inspections: [],
          warnings: [],
          session: summaryB,
          verification: null,
          compatibility_report: null,
          signature_match: null,
          analysis_mode: 'desktop_ipc',
          xdf_details: null,
        };
      }
      if (cmd === 'extract_map_matrix') {
        return { raw: [[1]], engineering: [[1]], failed_cells: 0, conversion_error: null };
      }
      return null;
    },
    async () => {
      useMapStore.setState({
        isDesktop: true,
        romLoaded: true,
        romSize: 4096,
        activeDocId: 'rom-a',
        romDocuments: summaryA.documents,
        maps: [mapA],
        selectedMapId: 'fuel_a',
        hashes: summaryA.hashes,
        romBaseAddress: 0x1000,
      });
      useWorkspaceTabsStore.getState().syncActiveDocument('rom-a');
      useWorkspaceTabsStore.getState().syncMapTab(mapA, 'map-table');

      await useMapStore.getState().importSmartFiles([{ file_name: 'rom_b.bin', bytes: new Uint8Array(4096) }]);
      assert.strictEqual(useMapStore.getState().activeDocId, 'rom-b');
      assert.deepEqual(
        useMapStore.getState().maps.map((m) => m.id),
        ['ign_b']
      );
      assert.strictEqual(useMapStore.getState().selectedMapId, 'ign_b');
      assert.deepEqual(desktopDocMeta.get('rom-a')?.maps.map((m) => m.id), ['fuel_a']);

      // Simulate backend active doc change without UI click -> refreshRomSession isolates maps & selection
      activeBackendDoc = 'rom-a';
      await useMapStore.getState().refreshRomSession();
      assert.strictEqual(useMapStore.getState().activeDocId, 'rom-a');
      assert.deepEqual(
        useMapStore.getState().maps.map((m) => m.id),
        ['fuel_a']
      );
      assert.strictEqual(useMapStore.getState().selectedMapId, 'fuel_a');
    }
  );

  useMapStore.getState().reset();
  useWorkspaceTabsStore.getState().reset();
});

test('clearRecentRoms sequence guard prevents in-flight restore from resurrecting cleared recents', async () => {
  useMapStore.getState().reset();
  useWorkspaceTabsStore.getState().reset();

  const seqAtStart = getRecentClearedSeq();
  await bridgeClearWorkspaceRecentRoms();

  const restored: RestoredWorkspaceSession = {
    session: {
      active_doc_id: null,
      loaded: false,
      size: 0,
      hashes: null,
      base_address: null,
      map_count: 0,
      undo: {
        can_undo: false,
        can_redo: false,
        undo_count: 0,
        redo_count: 0,
        last_label: null,
        revision: 0,
      },
      workspace_revision: 1,
      rom_revision: 0,
      maps_revision: 0,
      documents: [],
    },
    maps: [],
    commits: [],
    savepoints: [],
    annotations: [],
    recent_roms: [
      {
        id: 'path:C:\\Tunes\\stale.bin',
        label: 'stale.bin',
        file_path: 'C:\\Tunes\\stale.bin',
        size: 1024,
        sha256: 'f'.repeat(64),
        loaded_at: 10,
      },
    ],
    tabs_by_doc_id: {},
    doc_meta: {},
  };

  applyRestoredSessionToStores(
    restored,
    [],
    (partial) =>
      useMapStore.setState((s) =>
        typeof partial === 'function' ? partial(s) : partial
      ),
    () => {},
    false,
    seqAtStart
  );
  assert.deepEqual(useMapStore.getState().recentRoms, []);
  useMapStore.getState().reset();
});
