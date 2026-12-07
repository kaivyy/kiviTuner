import test from 'node:test';
import assert from 'node:assert/strict';
import type { MapDef } from '../../types/kivi.ts';
import {
  toggleBitValue,
  toggleMaskBits,
  unsignedBitsToDtypeRaw,
} from '../../components/editor/scalarFlagModel.ts';
import {
  writeCellsToRom,
  writeRawCellsToRom,
} from '../../lib/matrixRom.ts';
import {
  MAX_BROWSER_UNDO_BYTES,
  MAX_MATRIX_CACHE_CELLS,
  buildMatrixCacheKey,
  clearMatrixCache,
  collectSyncTargets,
  getCachedMatrix,
  matrixCache,
  pushBrowserUndo,
  putCachedMatrix,
  type BrowserDocSlot,
} from '../../stores/mapStoreState.ts';
import { useMapStore } from '../../stores/useMapStore.ts';
import { buildUiSessionSnapshot } from '../../lib/bridge/sessionHistoryBridge.ts';
import {
  createDeferred,
  flushMicrotasks,
  withMockTauriDesktop,
} from '../../testUtils/tauriTestHelpers.ts';

function makeMap(overrides: Partial<MapDef> = {}): MapDef {
  return {
    id: 'm1',
    name: 'Test Table',
    category: 'Fuel',
    address: 0x40,
    rows: 2,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: 'raw', decimals: 0 },
    ...overrides,
  };
}

test('unsignedBitsToDtypeRaw converts MSB toggles cleanly for signed i8/i16/i32 and unsigned dtypes', () => {
  // i8 sign bit toggle: 0 -> 0x80 -> -128; and -1 (0xFF) clearing bit 0 -> 0xFE (-2)
  assert.equal(unsignedBitsToDtypeRaw(toggleBitValue(0, 7, 8), 'i8'), -128);
  assert.equal(unsignedBitsToDtypeRaw(toggleMaskBits(-1, 0x01, 8), 'i8'), -2);

  // i16 sign bit toggle: 0 -> 0x8000 -> -32768
  assert.equal(unsignedBitsToDtypeRaw(toggleBitValue(0, 15, 16), 'i16'), -32768);
  assert.equal(unsignedBitsToDtypeRaw(toggleMaskBits(0x7fff, 0x8000, 16), 'i16'), -1);

  // i32 sign bit toggle: 0 -> 0x80000000 -> -2147483648
  assert.equal(unsignedBitsToDtypeRaw(toggleBitValue(0, 31, 32), 'i32'), -2147483648);
  assert.equal(unsignedBitsToDtypeRaw(0x80000000, 'u32'), 0x80000000);
});

test('writeCellsToRom and writeRawCellsToRom reject OOB coordinates and strict raw bounds', () => {
  const rom = new Uint8Array(256);
  const map = makeMap({ rows: 2, cols: 2, dtype: 'u8' });

  assert.throws(() => writeCellsToRom(rom, map, [{ row: 2, col: 0, value: 10 }]), /outside map bounds/i);
  assert.throws(() => writeCellsToRom(rom, map, [{ row: -1, col: 0, value: 10 }]), /outside map bounds/i);

  assert.throws(() => writeRawCellsToRom(rom, map, [{ row: 0, col: 2, value: 10 }]), /outside map bounds/i);
  assert.throws(() => writeRawCellsToRom(rom, map, [{ row: 0, col: 0, value: -1 }]), /outside u8 bounds/i);
  assert.throws(() => writeRawCellsToRom(rom, map, [{ row: 0, col: 0, value: 256 }]), /outside u8 bounds/i);

  const signedMap = makeMap({ rows: 1, cols: 2, dtype: 'i8' });
  assert.throws(() => writeRawCellsToRom(rom, signedMap, [{ row: 0, col: 0, value: 128 }]), /outside i8 bounds/i);
  assert.throws(() => writeRawCellsToRom(rom, signedMap, [{ row: 0, col: 0, value: -129 }]), /outside i8 bounds/i);
});

test('selectMap invalidates in-flight extractMatrix so stale map A never overwrites map B', async () => {
  useMapStore.getState().reset();
  clearMatrixCache();
  const extractA = createDeferred<{
    matrix: number[][];
    engineering_matrix: number[][];
    raw_matrix: number[][];
    failed_cells: Array<[number, number]>;
    conversion_error: string | null;
  }>();

  const mapA = makeMap({ id: 'map-a', name: 'Map A', address: 0x40 });
  const mapB = makeMap({ id: 'map-b', name: 'Map B', address: 0x80 });

  await withMockTauriDesktop(
    async (cmd, args) => {
      if (cmd === 'extract_map_matrix_with_status') {
        const md = args.mapDef as MapDef;
        if (md.id === 'map-a') return extractA.promise;
        return {
          matrix: [[2, 2], [2, 2]],
          engineering_matrix: [[2, 2], [2, 2]],
          raw_matrix: [[2, 2], [2, 2]],
          failed_cells: [],
          conversion_error: null,
        };
      }
      if (cmd === 'extract_original_map_matrix') {
        return [[0, 0], [0, 0]];
      }
      return null;
    },
    async () => {
      useMapStore.setState({
        isDesktop: true,
        romLoaded: true,
        romSize: 256,
        activeDocId: 'doc-1',
        romRevision: 1,
        mapsRevision: 1,
        maps: [mapA, mapB],
        selectedMapId: 'map-a',
      });

      const pA = useMapStore.getState().extractMatrix(mapA);
      await Promise.resolve();

      // User switches to Map B before Map A resolves
      useMapStore.getState().selectMap('map-b');
      await useMapStore.getState().extractMatrix(mapB);

      extractA.resolve({
        matrix: [[99, 99], [99, 99]],
        engineering_matrix: [[99, 99], [99, 99]],
        raw_matrix: [[99, 99], [99, 99]],
        failed_cells: [],
        conversion_error: null,
      });
      await pA;

      assert.equal(useMapStore.getState().selectedMapId, 'map-b');
      assert.deepEqual(useMapStore.getState().activeMatrix, [[2, 2], [2, 2]]);
    }
  );
});

test('verifyChecksum discards stale result after ROM edit and does not cancel queued fixChecksum', async () => {
  useMapStore.getState().reset();
  const deferredVerify = createDeferred<unknown[]>();

  await withMockTauriDesktop(
    async (cmd) => {
      if (cmd === 'auto_detect_oem_checksums_cmd') {
        return deferredVerify.promise;
      }
      if (cmd === 'repair_oem_checksum_cmd') {
        return {
          report: {
            algorithm_id: 'denso_sh705x',
            algorithm_name: 'Denso SH705x',
            family: 'Denso',
            variant: 'SH705x',
            blocks: [],
            all_ok: true,
            notes: [],
            coverage: 'full',
          },
          repaired_bytes: null,
          sha256: 'repaired-sha',
        };
      }
      if (cmd === 'get_undo_status') {
        return { can_undo: true, can_redo: false, undo_count: 1, redo_count: 0, last_label: 'Fix', revision: 2 };
      }
      if (cmd === 'get_rom_session_summary') {
        return {
          active_doc_id: 'doc-1',
          loaded: true,
          size: 1024,
          hashes: { md5: 'r', sha1: 'r', sha256: 'repaired-sha' },
          base_address: null,
          map_count: 0,
          rom_revision: 2,
          workspace_revision: 2,
          maps_revision: 0,
          undo: { can_undo: true, can_redo: false, undo_count: 1, redo_count: 0, last_label: 'Fix', revision: 2 },
          documents: [],
        };
      }
      return null;
    },
    async () => {
      useMapStore.setState({
        isDesktop: true,
        romLoaded: true,
        romSize: 1024,
        activeDocId: 'doc-1',
        romRevision: 1,
        checksumAlgorithmId: null,
        checksumStatus: null,
      });

      const verifyPromise = useMapStore.getState().verifyChecksum();
      // Advance romRevision as if an edit landed while verifyChecksum was in flight
      useMapStore.setState({ romRevision: 2 });
      deferredVerify.resolve([
        {
          algorithm_id: 'denso_sh705x',
          algorithm_name: 'Denso SH705x',
          coverage: 'full',
          all_ok: false,
          flasher_may_be_required: false,
        },
      ]);
      const staleOk = await verifyPromise;
      assert.equal(staleOk, false);
      assert.equal(
        useMapStore.getState().checksumStatus,
        null,
        'stale verifyChecksum must not commit status after romRevision changed'
      );

      // Now queue fixChecksum AND kick a background verifyChecksum before fixChecksum finishes:
      // verifyChecksum must NOT cancel the queued fixChecksum!
      let repairCalls = 0;
      const fixHold = createDeferred<void>();
      let detectCount = 0;
      await withMockTauriDesktop(
        async (cmd) => {
          if (cmd === 'auto_detect_oem_checksums_cmd') {
            detectCount += 1;
            return [
              {
                algorithm_id: 'denso_sh705x',
                algorithm_name: 'Denso SH705x',
                coverage: 'full',
                all_ok: detectCount >= 2,
                flasher_may_be_required: false,
              },
            ];
          }
          if (cmd === 'repair_oem_checksum_cmd') {
            repairCalls += 1;
            await fixHold.promise;
            return {
              report: {
                algorithm_id: 'denso_sh705x',
                algorithm_name: 'Denso SH705x',
                family: 'Denso',
                variant: 'SH705x',
                blocks: [],
                all_ok: true,
                notes: [],
                coverage: 'full',
              },
              repaired_bytes: null,
              sha256: 'repaired-sha',
            };
          }
          if (cmd === 'get_undo_status') {
            return { can_undo: true, can_redo: false, undo_count: 1, redo_count: 0, last_label: 'Fix', revision: 3 };
          }
          if (cmd === 'get_rom_session_summary') {
            return {
              active_doc_id: 'doc-1',
              loaded: true,
              size: 1024,
              hashes: { md5: 'r', sha1: 'r', sha256: 'repaired-sha' },
              base_address: null,
              map_count: 0,
              rom_revision: 3,
              workspace_revision: 3,
              maps_revision: 0,
              undo: { can_undo: true, can_redo: false, undo_count: 1, redo_count: 0, last_label: 'Fix', revision: 3 },
              documents: [],
            };
          }
          return null;
        },
        async () => {
          const fixP = useMapStore.getState().fixChecksum();
          await Promise.resolve();
          const bgVerifyP = useMapStore.getState().verifyChecksum();
          fixHold.resolve();
          const [fixOk] = await Promise.all([fixP, bgVerifyP]);
          assert.equal(repairCalls, 1);
          assert.equal(fixOk, true, 'background verifyChecksum must not supersede queued fixChecksum');
        }
      );
    }
  );
});

test('collectSyncTargets matches zero-padded hex unique IDs like 0x0020 and 0x20 via normalizeUniqueId', () => {
  const master = makeMap({ id: 'm-master', unique_id: '0x0020', address: 0x100 });
  const peer = makeMap({ id: 'm-peer', unique_id: '0x0030', address: 0x200 });
  const syncGroups = [
    {
      name: 'Fuel Sync',
      unique_id: '0x900',
      member_ids: ['0x20', '0x30'],
    },
  ];
  const targets = collectSyncTargets([], syncGroups, [master, peer], master);
  assert.equal(targets.length, 1);
  assert.equal(targets[0].target.id, 'm-peer');
});

test('closeRomDocument on an inactive tab does NOT abort an in-flight active document edit', async () => {
  useMapStore.getState().reset();
  const patchDeferred = createDeferred<unknown>();
  const mapA = makeMap({ id: 'map-a', address: 0x40 });

  await withMockTauriDesktop(
    async (cmd) => {
      if (cmd === 'patch_map_cells') {
        return patchDeferred.promise;
      }
      if (cmd === 'extract_map_matrix_with_status') {
        return {
          matrix: [[55, 0], [0, 0]],
          engineering_matrix: [[55, 0], [0, 0]],
          raw_matrix: [[55, 0], [0, 0]],
          failed_cells: [],
          conversion_error: null,
        };
      }
      if (cmd === 'close_rom_document') {
        return {
          active_doc_id: 'doc-a',
          loaded: true,
          size: 256,
          hashes: { md5: 'a', sha1: 'a', sha256: 'sha-a' },
          base_address: null,
          map_count: 1,
          rom_revision: 1,
          workspace_revision: 2,
          maps_revision: 1,
          undo: { can_undo: false, can_redo: false, undo_count: 0, redo_count: 0, last_label: null, revision: 1 },
          documents: [
            {
              id: 'doc-a',
              label: 'DocA',
              file_path: null,
              loaded: true,
              size: 256,
              sha256: 'sha-a',
              md5: 'a',
              base_address: null,
              map_count: 1,
              undo: { can_undo: false, can_redo: false, undo_count: 0, redo_count: 0, last_label: null, revision: 1 },
              is_active: true,
            },
          ],
        };
      }
      return null;
    },
    async () => {
      useMapStore.setState({
        isDesktop: true,
        romLoaded: true,
        romSize: 256,
        activeDocId: 'doc-a',
        romRevision: 1,
        maps: [mapA],
        selectedMapId: 'map-a',
        romDocuments: [
          {
            id: 'doc-a',
            label: 'DocA',
            file_path: null,
            loaded: true,
            size: 256,
            sha256: 'sha-a',
            md5: 'a',
            base_address: null,
            map_count: 1,
            undo: { can_undo: false, can_redo: false, undo_count: 0, redo_count: 0, last_label: null, revision: 1 },
            is_active: true,
          },
          {
            id: 'doc-b',
            label: 'DocB',
            file_path: null,
            loaded: true,
            size: 256,
            sha256: 'sha-b',
            md5: 'b',
            base_address: null,
            map_count: 0,
            undo: { can_undo: false, can_redo: false, undo_count: 0, redo_count: 0, last_label: null, revision: 1 },
            is_active: false,
          },
        ],
      });

      const editP = useMapStore.getState().patchActiveMapCells(mapA, [{ row: 0, col: 0, value: 55 }]);
      await Promise.resolve();
      await useMapStore.getState().closeRomDocument('doc-b');

      patchDeferred.resolve({
        hashes: { md5: 'a2', sha1: 'a2', sha256: 'sha-a-edited' },
        applied_cells: 1,
        changed_bytes: 1,
        undo: { can_undo: true, can_redo: false, undo_count: 1, redo_count: 0, last_label: 'Edit', revision: 2 },
        rom_revision: 2,
      });
      await editP;

      assert.equal(useMapStore.getState().hashes?.sha256, 'sha-a-edited');
      assert.equal(useMapStore.getState().romDocuments.length, 1);
    }
  );
});

test('copyMapCellsFromDocument rejects read_only targets and dimension mismatches', async () => {
  useMapStore.getState().reset();
  const romA = new Uint8Array(256).fill(10);
  const romB = new Uint8Array(256).fill(20);
  await useMapStore.getState().openRomDocument(romA, { docId: 'doc-a', label: 'A' });
  await useMapStore.getState().openRomDocument(romB, { docId: 'doc-b', label: 'B' });

  const roTarget = makeMap({ id: 'ro', read_only: true, rows: 2, cols: 2 });
  const src = makeMap({ id: 'src', rows: 2, cols: 2 });
  const mismatchTarget = makeMap({ id: 'mis', rows: 4, cols: 2 });

  await assert.rejects(
    () => useMapStore.getState().copyMapCellsFromDocument('doc-a', src, roTarget),
    /Read-Only/i
  );
  await assert.rejects(
    () => useMapStore.getState().copyMapCellsFromDocument('doc-a', src, mismatchTarget),
    /dimensions do not match/i
  );
});

test('patchRomBytes throws on NaN, negative, and out-of-bounds offsets in browser mode', async () => {
  useMapStore.getState().reset();
  await useMapStore.getState().openRomDocument(new Uint8Array(64), { docId: 'doc-1', label: 'A' });

  await assert.rejects(
    () => useMapStore.getState().patchRomBytes([{ offset: Number.NaN, bytes: [1] }]),
    /outside ROM bounds/i
  );
  await assert.rejects(
    () => useMapStore.getState().patchRomBytes([{ offset: -1, bytes: [1] }]),
    /outside ROM bounds/i
  );
  await assert.rejects(
    () => useMapStore.getState().patchRomBytes([{ offset: 63, bytes: [1, 2] }]),
    /outside ROM bounds/i
  );
});

test('pushBrowserUndo enforces MAX_BROWSER_UNDO_BYTES while retaining the newest transaction', () => {
  const slot: BrowserDocSlot = {
    id: 'doc-1',
    label: 'ROM',
    filePath: null,
    romData: new Uint8Array(64),
    originalRomData: new Uint8Array(64),
    hashes: { md5: 'm', sha1: 's1', sha256: 's256' },
    maps: [],
    xdfPatches: [],
    xdfChecksums: [],
    xdfFunctions: [],
    xdfHeaderMeta: null,
    xdfLookupTables: [],
    xdfSyncGroups: [],
    xdfIncludes: [],
    xdfMerges: [],
    xdfSignatureMatch: null,
    selectedMapId: null,
    baseAddress: null,
    checksumStatus: null,
    checksumAlgorithmId: null,
    checksumAlgorithmName: null,
    checksumNotice: null,
    checksumCoverage: 'unverified',
    flasherMayBeRequired: false,
    verificationVerdict: null,
    compatibilityReport: null,
    mapConfirmations: null,
    executionMode: 'browser_local_fallback',
    memoryMap: null,
    undoStack: [],
    redoStack: [],
    coupledLinks: [],
    projectCommits: [],
    blindReviews: [],
    generatedDefinitionDraft: null,
  };

  // Push two 20 MiB entries -> total 40 MiB * 2 (old + new) = 80 MiB > 64 MiB -> oldest evicted!
  const chunk = Math.floor(MAX_BROWSER_UNDO_BYTES / 3);
  pushBrowserUndo(slot, 'first', [
    { offset: 0, oldBytes: new Uint8Array(chunk), newBytes: new Uint8Array(chunk).fill(1) },
  ]);
  assert.equal(slot.undoStack.length, 1);

  pushBrowserUndo(slot, 'second', [
    { offset: 0, oldBytes: new Uint8Array(chunk), newBytes: new Uint8Array(chunk).fill(2) },
  ]);
  assert.equal(slot.undoStack.length, 1);
  assert.equal(slot.undoStack[0].label, 'second');

  // Even a single entry exceeding MAX_BROWSER_UNDO_BYTES must still be retained
  const huge = MAX_BROWSER_UNDO_BYTES;
  pushBrowserUndo(slot, 'oversize', [
    { offset: 0, oldBytes: new Uint8Array(huge), newBytes: new Uint8Array(huge).fill(3) },
  ]);
  assert.equal(slot.undoStack.length, 1);
  assert.equal(slot.undoStack[0].label, 'oversize');
});

test('buildMatrixCacheKey includes mapsRevision and putCachedMatrix enforces MAX_MATRIX_CACHE_CELLS', () => {
  clearMatrixCache();
  const map = makeMap({ id: 'cache-map' });
  const k1 = buildMatrixCacheKey('doc-1', 1, map, 1);
  const k2 = buildMatrixCacheKey('doc-1', 1, map, 2);
  assert.notEqual(k1, k2);

  // Create 5 matrices of 256 x 256 = 65,536 cells each -> 4 fit (262,144), 5th evicts oldest!
  const mkMat = (val: number) =>
    Array.from({ length: 256 }, () => new Array<number>(256).fill(val));
  for (let i = 1; i <= 5; i += 1) {
    putCachedMatrix(`k-${i}`, mkMat(i), mkMat(0), mkMat(i));
  }
  assert.equal(getCachedMatrix('k-1'), undefined, 'oldest entry evicted to stay within cell budget');
  assert.ok(getCachedMatrix('k-5'), 'newest entry retained');

  let totalCells = 0;
  for (const entry of matrixCache.values()) {
    for (const row of entry.active) totalCells += row.length;
  }
  assert.ok(totalCells <= MAX_MATRIX_CACHE_CELLS);
  clearMatrixCache();
});

test('buildUiSessionSnapshot strips heavy transient metadata fields', async () => {
  useMapStore.getState().reset();
  useMapStore.setState({
    activeDocId: 'doc-slim',
    generatedDefinitionDraft: {
      ecu_id: 'ECU',
      version: '1',
      tables: [],
    } as never,
    compatibilityReport: { summary: 'heavy' } as never,
    mapConfirmations: { total: 100 } as never,
    memoryMap: { regions: [] } as never,
    xdfLookupTables: [{ name: 'big-lut', entries: [] }] as never,
  });

  const snap = buildUiSessionSnapshot(useMapStore.getState(), {});
  const meta = snap.doc_meta['doc-slim'] ?? {};
  for (const stripped of [
    'maps',
    'blindReviews',
    'generatedDefinitionDraft',
    'compatibilityReport',
    'mapConfirmations',
    'memoryMap',
    'xdfLookupTables',
  ]) {
    assert.equal(
      Object.prototype.hasOwnProperty.call(meta, stripped),
      false,
      `expected ${stripped} to be omitted from lightweight UI session snapshot`
    );
  }
  await flushMicrotasks();
});
