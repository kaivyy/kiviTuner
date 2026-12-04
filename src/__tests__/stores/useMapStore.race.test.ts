import test from 'node:test';
import assert from 'node:assert/strict';
import type { MapDef } from '../../types/kivi.ts';
import {
  bridgeExtractMapMatrix,
  bridgeExtractMapRawMatrix,
  bridgeExtractOriginalMapMatrix,
  bridgeVerifyChecksum,
} from '../../lib/bridge/romBridge.ts';
import {
  bridgeGetWorkspaceMaps,
  bridgeLoadBinRaw,
  bridgeSaveBinRaw,
  bridgeSyncWorkspaceMaps,
} from '../../lib/bridge/windowBridge.ts';
import {
  bridgeAnalyzeMapSmoothing,
  bridgeComputeChecksum,
  bridgeIngestFirmware,
} from '../../lib/bridge/romMathBridge.ts';
import { formatXdfChecksumHex } from '../../lib/bridge/ecuToolsBridge.ts';
import { unwrapSyncEnvelope, WORKSPACE_SYNC_SENDER_ID } from '../../lib/workspaceSyncBridge.ts';
import { applyCoupledWritesToRom } from '../../lib/coupledMaps.ts';
import { withMockTauriDesktop } from '../../testUtils/tauriTestHelpers.ts';
import { useMapStore } from '../../stores/useMapStore.ts';

function buildSmoothRom(size = 8192, baseOffset = 0x200, axisOffset = 0x1000): Uint8Array {
  const rom = new Uint8Array(size);
  for (let t = 0; t < 4; t++) {
    const start = baseOffset + t * 0x100;
    for (let r = 0; r < 8; r++) {
      for (let c = 0; c < 8; c++) {
        const off = start + (r * 8 + c) * 2;
        const val = 800 + t * 120 + r * 90 + c * 65;
        rom[off] = val & 0xff;
        rom[off + 1] = (val >> 8) & 0xff;
      }
    }
  }
  for (let i = 0; i < 8; i++) {
    const xVal = 1000 + i * 500;
    rom[axisOffset + i * 2] = xVal & 0xff;
    rom[axisOffset + i * 2 + 1] = (xVal >> 8) & 0xff;
    const yVal = 20 + i * 15;
    rom[axisOffset + 16 + i * 2] = yVal & 0xff;
    rom[axisOffset + 16 + i * 2 + 1] = (yVal >> 8) & 0xff;
  }
  return rom;
}

function buildXdf(title: string, baseOffset = 0x200, axisOffset = 0x1000): string {
  const axisX = axisOffset.toString(16).toUpperCase();
  const axisY = (axisOffset + 16).toString(16).toUpperCase();
  const tables = ['Fuel Main', 'Ignition Main', 'Boost Target', 'Torque Limit']
    .map((name, idx) => {
      const addr = (baseOffset + idx * 0x100).toString(16).toUpperCase();
      return `
  <XDFTABLE uniqueid="0x10${idx + 1}" flags="0x0">
    <title>${name}</title>
    <XDFAXIS id="x" uniqueid="0x0">
      <EMBEDDEDDATA mmedaddress="0x${axisX}" mmedelementsizebits="16" mmedcolcount="8" mmedtypeflags="0x02" />
      <indexcount>8</indexcount>
      <units>RPM</units>
      <MATH equation="X"><VAR id="X" /></MATH>
    </XDFAXIS>
    <XDFAXIS id="y" uniqueid="0x0">
      <EMBEDDEDDATA mmedaddress="0x${axisY}" mmedelementsizebits="16" mmedrowcount="8" mmedtypeflags="0x02" />
      <indexcount>8</indexcount>
      <units>kPa</units>
      <MATH equation="X"><VAR id="X" /></MATH>
    </XDFAXIS>
    <XDFAXIS id="z">
      <EMBEDDEDDATA mmedaddress="0x${addr}" mmedelementsizebits="16" mmedrowcount="8" mmedcolcount="8" mmedtypeflags="0x02" />
      <units>val</units>
      <MATH equation="X * 0.1"><VAR id="X" /></MATH>
    </XDFAXIS>
  </XDFTABLE>`;
    })
    .join('\n');

  return `<XDFFORMAT version="1.70"><XDFHEADER><deftitle>${title}</deftitle></XDFHEADER>${tables}\n</XDFFORMAT>`;
}

test('loadXdfString race with concurrent openRomDocument never leaks stale maps into new tab', async () => {
  useMapStore.getState().reset();
  const romA = buildSmoothRom(4096, 0x200, 0x800);
  const romB = buildSmoothRom(4096, 0x300, 0x900);
  const xdfA = buildXdf('Doc A Maps', 0x200, 0x800);

  await useMapStore.getState().openRomDocument(romA, { docId: 'doc-a', label: 'DocA.bin' });
  const xdfPromise = useMapStore.getState().loadXdfString(xdfA);
  // Immediately open Doc B while XDF load on Doc A is in-flight
  await useMapStore.getState().openRomDocument(romB, { docId: 'doc-b', label: 'DocB.bin' });
  await xdfPromise;

  const state = useMapStore.getState();
  assert.equal(state.activeDocId, 'doc-b');
  assert.equal(state.maps.length, 0, 'Doc A XDF must never leak into active Doc B');
});

test('patchActiveMapCells rolls back optimistic activeMatrix if write fails and serializes edits/undo cleanly', async () => {
  useMapStore.getState().reset();
  const rom = buildSmoothRom(4096, 0x200, 0x800);
  const smallMap: MapDef = {
    id: 'm1',
    name: 'Test Table',
    category: 'Fuel',
    address: 0x200,
    rows: 2,
    cols: 2,
    dtype: 'u16',
    endian: 'little',
    scaling: { equation: 'X', unit: 'raw', decimals: 0 },
  };
  await useMapStore.getState().loadRomBuffer(rom, undefined, { label: 'Edit.bin' });
  useMapStore.getState().setMaps([smallMap]);
  useMapStore.getState().selectMap('m1');
  const matBefore = await useMapStore.getState().extractMatrix(smallMap);
  const hashBefore = useMapStore.getState().hashes?.sha256;

  // Trigger an invalid out-of-bounds edit beyond ROM size
  const oobMap: MapDef = { ...smallMap, address: rom.length + 100 };
  useMapStore.setState({ selectedMapId: oobMap.id });
  await assert.rejects(async () => {
    await useMapStore.getState().patchActiveMapCells(oobMap, [{ row: 0, col: 0, value: 9999 }]);
  });
  assert.deepEqual(
    useMapStore.getState().activeMatrix,
    matBefore,
    'failed write must roll back optimistic activeMatrix'
  );

  // Concurrent valid edits followed by undo/redo maintain deterministic hash integrity
  useMapStore.setState({ selectedMapId: smallMap.id });
  const p1 = useMapStore.getState().patchActiveMapCells(smallMap, [{ row: 0, col: 0, value: 1234 }]);
  const p2 = useMapStore.getState().patchActiveMapCells(smallMap, [{ row: 0, col: 1, value: 2345 }]);
  await Promise.all([p1, p2]);
  assert.equal(useMapStore.getState().undoStatus.undo_count, 2);

  await useMapStore.getState().undoEdit();
  await useMapStore.getState().undoEdit();
  assert.equal(useMapStore.getState().hashes?.sha256, hashBefore);
});

test('importSmartFiles verifies matching ROM+XDF in batch and protects active maps on mismatch confirmation gate', async () => {
  useMapStore.getState().reset();
  const enc = new TextEncoder();
  const rom = buildSmoothRom();
  const xdf = buildXdf('Valid Pack');

  const ok = await useMapStore.getState().importSmartFiles([
    { file_name: 'pack.xdf', bytes: enc.encode(xdf) },
    { file_name: 'ecu.bin', bytes: rom },
  ]);
  assert.equal(ok.loaded_rom, true);
  assert.equal(ok.loaded_definitions, true);
  assert.equal(ok.awaiting_confirmation, false);

  let s = useMapStore.getState();
  assert.equal(s.maps.length, 4);
  assert.equal(s.verificationVerdict?.match_level, 'verified');
  assert.ok(s.memoryMap && s.memoryMap.rom_size === 8192);
  assert.ok(s.mapsRevision >= 1);

  // Now drop an unrelated erased ROM in a new tab and try loading the old XDF: must pause for confirmation
  const erased = new Uint8Array(8192).fill(0xff);
  await useMapStore.getState().openRomDocument(erased, { docId: 'erased', label: 'Erased.bin' });
  const gated = await useMapStore.getState().importSmartFiles([
    { file_name: 'pack.xdf', bytes: enc.encode(xdf), force_apply: false },
  ]);
  assert.equal(gated.awaiting_confirmation, true);
  assert.equal(gated.loaded_definitions, false);
  assert.equal(useMapStore.getState().maps.length, 0);

  // Force apply applies even after user confirms
  const forced = await useMapStore.getState().importSmartFiles([
    { file_name: 'pack.xdf', bytes: enc.encode(xdf), force_apply: true },
  ]);
  assert.equal(forced.loaded_definitions, true);
  assert.equal(useMapStore.getState().maps.length, 4);

  // Deleting selected map updates selection and bumps mapsRevision monotonically
  const revBeforeDelete = useMapStore.getState().mapsRevision;
  const firstId = useMapStore.getState().maps[0].id;
  useMapStore.getState().deleteMapDef(firstId);
  s = useMapStore.getState();
  assert.equal(s.maps.length, 3);
  assert.notEqual(s.selectedMapId, firstId);
  assert.ok(s.mapsRevision > revBeforeDelete);
});

test('useMapStore enforces read_only guard, propagates SYNCGROUP peer deltas atomically, and executes bulk edits', async () => {
  useMapStore.getState().reset();
  const rom = new Uint8Array(512);
  rom[0x40] = 10;
  rom[0x41] = 20;
  rom[0x80] = 15;
  rom[0x81] = 25;
  rom[0xc0] = 55;

  const bank1: MapDef = {
    id: 'b1',
    unique_id: '0x10',
    name: 'Bank 1',
    category: 'Fuel',
    address: 0x40,
    rows: 1,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    vis_level: 1,
    scaling: { equation: 'X', unit: '%', decimals: 0 },
  };
  const bank2: MapDef = {
    id: 'b2',
    unique_id: '0x20',
    name: 'Bank 2',
    category: 'Fuel',
    address: 0x80,
    rows: 1,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    vis_level: 3,
    scaling: { equation: 'X', unit: '%', decimals: 0 },
  };
  const locked: MapDef = {
    id: 'ro',
    unique_id: '0x30',
    name: 'Locked Map',
    category: 'Fuel',
    address: 0xc0,
    rows: 1,
    cols: 1,
    dtype: 'u8',
    endian: 'little',
    read_only: true,
    scaling: { equation: 'X', unit: '%', decimals: 0 },
  };

  await useMapStore.getState().loadRomBuffer(rom, undefined, { label: 'Sync.bin' });
  useMapStore.getState().setMaps([bank1, bank2, locked]);
  useMapStore.getState().setXdfMetadata([], [], undefined, {
    xdfSyncGroups: [{ name: 'DualBank', description: '', flags: 1, member_ids: ['0x10', '0x20', '0x30'] }],
  });

  // Read-only write guard rejects mutation across all entry points
  await assert.rejects(
    async () => await useMapStore.getState().patchActiveMapCells(locked, [{ row: 0, col: 0, value: 99 }]),
    /Read-Only/i
  );
  assert.equal(useMapStore.getState().romData?.[0xc0], 55);

  // Sync group delta propagation updates Bank 2 when Bank 1 changes (+5 -> Bank 2 goes 15 -> 20)
  await useMapStore.getState().patchActiveMapCells(bank1, [{ row: 0, col: 0, value: 15 }]);
  assert.equal(useMapStore.getState().romData?.[0x40], 15);
  assert.equal(useMapStore.getState().romData?.[0x80], 20);
  // Locked peer inside sync group must stay untouched
  assert.equal(useMapStore.getState().romData?.[0xc0], 55);

  // Atomic single undo reverts both Bank 1 and Bank 2
  await useMapStore.getState().undoEdit();
  assert.equal(useMapStore.getState().romData?.[0x40], 10);
  assert.equal(useMapStore.getState().romData?.[0x80], 15);

  // Visibility filter & bulk edit report
  useMapStore.getState().setVisFilter('max', 2);
  assert.equal(useMapStore.getState().visFilterMode, 'max');
  assert.equal(useMapStore.getState().visLevelFilter, 2);

  const report = await useMapStore.getState().applyBulkEdit(null, { shift_address: 0x10 }, false);
  assert.equal(report.updated_count, 2);
  assert.equal(report.skipped_read_only, 1);
  assert.equal(useMapStore.getState().maps[0].address, 0x50);
  assert.equal(useMapStore.getState().maps[2].address, 0xc0);
});

test('importSmartFiles race with concurrent openRomDocument never leaks stale maps into new tab', async () => {
  useMapStore.getState().reset();
  const enc = new TextEncoder();
  const romA = buildSmoothRom(8192, 0x200, 0x1000);
  const romB = buildSmoothRom(8192, 0x400, 0x1200);
  const xdfA = buildXdf('Doc A Smart Pack', 0x200, 0x1000);

  await useMapStore.getState().openRomDocument(romA, { docId: 'doc-a', label: 'DocA.bin' });

  const smartPromise = useMapStore.getState().importSmartFiles([
    { file_name: 'pack-a.xdf', bytes: enc.encode(xdfA), force_apply: true },
  ]);
  await useMapStore.getState().openRomDocument(romB, { docId: 'doc-b', label: 'DocB.bin' });
  await smartPromise;

  const state = useMapStore.getState();
  assert.equal(state.activeDocId, 'doc-b');
  assert.equal(state.maps.length, 0, 'Doc A smart import must never leak into active Doc B');
});

async function withMockMapTauriDesktop(
  invokeImpl: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>,
  run: () => Promise<void>
): Promise<void> {
  await withMockTauriDesktop(
    (cmd, args) => invokeImpl(cmd, args),
    async () => {
      await run();
    }
  );
}

test('fixChecksum desktop catch does not clobber checksumStatus after concurrent document switch', async () => {
  useMapStore.getState().reset();
  let rejectRepair: ((err: Error) => void) | null = null;

  await withMockMapTauriDesktop(
    async (cmd, args) => {
      if (cmd === 'open_rom_document_raw') {
        return {
          active_doc_id: 'doc-b',
          loaded: true,
          size: 1024,
          hashes: { md5: 'b', sha1: 'b', sha256: 'b' },
          base_address: null,
          map_count: 0,
          undo: { can_undo: false, can_redo: false, undo_count: 0, redo_count: 0, last_label: null, revision: 1 },
          documents: [
            {
              id: 'doc-b',
              label: 'DocB.bin',
              file_path: null,
              loaded: true,
              size: 1024,
              sha256: 'b',
              md5: 'b',
              base_address: null,
              map_count: 0,
              undo: { can_undo: false, can_redo: false, undo_count: 0, redo_count: 0, last_label: null, revision: 1 },
              is_active: true,
            },
          ],
        };
      }
      if (cmd === 'auto_detect_oem_checksums_cmd') {
        return [
          {
            algorithm_id: 'denso_sh705x',
            algorithm_name: 'Denso SH705x',
            coverage: 'full',
            all_ok: false,
            flasher_may_be_required: false,
          },
        ];
      }
      if (cmd === 'repair_oem_checksum_cmd') {
        return await new Promise((_, reject) => {
          rejectRepair = reject;
        });
      }
      if (cmd === 'verify_workspace_definitions_cmd' || cmd === 'get_workspace_safety_overview_cmd') {
        return null;
      }
      void args;
      return null;
    },
    async () => {
      useMapStore.setState({
        romLoaded: true,
        activeDocId: 'doc-a',
        checksumStatus: null,
        checksumAlgorithmId: null,
      });

      const fixPromise = useMapStore.getState().fixChecksum();
      await Promise.resolve();
      await Promise.resolve();

      await useMapStore.getState().openRomDocument(new Uint8Array(1024), {
        docId: 'doc-b',
        label: 'DocB.bin',
      });
      assert.equal(useMapStore.getState().activeDocId, 'doc-b');
      assert.equal(useMapStore.getState().checksumStatus, null);

      rejectRepair?.(new Error('repair failed on doc-a'));
      const fixed = await fixPromise;
      assert.equal(fixed, false);
      assert.equal(
        useMapStore.getState().checksumStatus,
        null,
        'stale fixChecksum catch must not mark newer document invalid'
      );
    }
  );
});

test('patchActiveMapRawCells stops coupled slave writes if active document switches mid-loop', async () => {
  useMapStore.getState().reset();
  let resolveSlaveExtract: ((mat: number[][]) => void) | null = null;
  let markSlaveExtractStarted: (() => void) | null = null;
  const slaveExtractStarted = new Promise<void>((resolve) => {
    markSlaveExtractStarted = resolve;
  });
  const slavePatches: string[] = [];

  const master: MapDef = {
    id: 'master-1',
    name: 'Master',
    category: 'Fuel',
    address: 0x100,
    rows: 1,
    cols: 1,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: '%', decimals: 0 },
  };
  const slave: MapDef = {
    ...master,
    id: 'slave-1',
    name: 'Slave',
    address: 0x200,
  };

  let extractCount = 0;
  await withMockMapTauriDesktop(
    async (cmd, args) => {
      if (cmd === 'extract_map_matrix') {
        extractCount += 1;
        if (extractCount === 1) return [[10]]; // masterBefore
        if (extractCount === 2) return [[20]]; // masterAfter
        if (extractCount === 3) {
          return await new Promise<number[][]>((resolve) => {
            resolveSlaveExtract = resolve;
            markSlaveExtractStarted?.();
          });
        }
        return [[20]];
      }
      if (cmd === 'patch_map_raw_cells') {
        return {
          hashes: { md5: 'a', sha1: 'a', sha256: 'a' },
          applied_cells: 1,
          changed_bytes: 1,
          undo: { can_undo: true, can_redo: false, undo_count: 1, redo_count: 0, last_label: null, revision: 1 },
        };
      }
      if (cmd === 'patch_map_cells') {
        const def = args?.mapDef as MapDef | undefined;
        slavePatches.push(def?.id ?? 'unknown');
        return {
          hashes: { md5: 's', sha1: 's', sha256: 's' },
          applied_cells: 1,
          changed_bytes: 1,
          undo: { can_undo: true, can_redo: false, undo_count: 1, redo_count: 0, last_label: null, revision: 2 },
        };
      }
      if (cmd === 'open_rom_document_raw') {
        return {
          active_doc_id: 'doc-b',
          loaded: true,
          size: 1024,
          hashes: { md5: 'b', sha1: 'b', sha256: 'b' },
          base_address: null,
          map_count: 0,
          undo: { can_undo: false, can_redo: false, undo_count: 0, redo_count: 0, last_label: null, revision: 1 },
          documents: [],
        };
      }
      return null;
    },
    async () => {
      useMapStore.setState({
        romLoaded: true,
        activeDocId: 'doc-a',
        maps: [master, slave],
        selectedMapId: master.id,
        rawMatrix: [[10]],
        coupledLinks: [{ id: 'link-1', masterMapId: master.id, slaveMapId: slave.id, mode: 'delta' }],
      });

      const patchPromise = useMapStore.getState().patchActiveMapRawCells(master, [
        { row: 0, col: 0, value: 20 },
      ]);
      await slaveExtractStarted;

      await useMapStore.getState().openRomDocument(new Uint8Array(1024), {
        docId: 'doc-b',
        label: 'DocB.bin',
      });
      resolveSlaveExtract?.([[15]]);
      await patchPromise;

      assert.deepEqual(
        slavePatches,
        [],
        'coupled slave patch must not run after active document switched'
      );
    }
  );
});

test('importSmartFiles serializes cleanly with queued patchActiveMapCells without enqueueWrite deadlock', async () => {
  useMapStore.getState().reset();
  const enc = new TextEncoder();
  const rom = buildSmoothRom(8192, 0x200, 0x1000);
  const xdf = buildXdf('Queued Pack', 0x200, 0x1000);

  await useMapStore.getState().importSmartFiles([
    { file_name: 'pack.xdf', bytes: enc.encode(xdf) },
    { file_name: 'ecu.bin', bytes: rom },
  ]);
  const map0 = useMapStore.getState().maps[0];
  assert.ok(map0);

  // Queue a cell edit and a subsequent smart ROM+XDF import concurrently; must serialize cleanly without deadlock
  const editPromise = useMapStore.getState().patchActiveMapCells(map0, [{ row: 0, col: 0, value: 99 }]);
  const rom2 = buildSmoothRom(8192, 0x300, 0x1100);
  const xdf2 = buildXdf('Next Pack', 0x300, 0x1100);
  const importPromise = useMapStore.getState().importSmartFiles([
    { file_name: 'next.xdf', bytes: enc.encode(xdf2) },
    { file_name: 'next.bin', bytes: rom2 },
  ]);

  await Promise.all([editPromise, importPromise]);
  assert.equal(useMapStore.getState().romDocuments.length, 2);
  assert.equal(useMapStore.getState().maps.length, 4);
});

test('switchRomDocument preserves checksumStatus and checksumNotice per document', async () => {
  useMapStore.getState().reset();
  const romA = buildSmoothRom(256, 0x20, 0x80);
  // Make Keihin 8-bit sum valid on romA: all 256 bytes sum to 0 mod 256
  let sumA = 0;
  for (let i = 0; i < 255; i++) sumA = (sumA + romA[i]) & 0xff;
  romA[255] = (-sumA) & 0xff;

  const romB = new Uint8Array(256).fill(0x55);
  romB[255] = 0x56;

  await useMapStore.getState().openRomDocument(romA, { docId: 'doc-a', label: 'ValidA.bin' });
  const okA = await useMapStore.getState().verifyChecksum();
  assert.equal(okA, true);
  assert.equal(useMapStore.getState().checksumStatus, 'valid');
  const noticeA = useMapStore.getState().checksumNotice;

  await useMapStore.getState().openRomDocument(romB, { docId: 'doc-b', label: 'BadB.bin' });
  const okB = await useMapStore.getState().verifyChecksum();
  assert.equal(okB, false);
  assert.equal(useMapStore.getState().checksumStatus, 'invalid');

  await useMapStore.getState().switchRomDocument('doc-a');
  assert.equal(useMapStore.getState().checksumStatus, 'valid');
  assert.equal(useMapStore.getState().checksumNotice, noticeA);

  await useMapStore.getState().switchRomDocument('doc-b');
  assert.equal(useMapStore.getState().checksumStatus, 'invalid');
});

test('concurrent duplicate fixChecksum invokes superseded first request cleanly without mutating twice', async () => {
  useMapStore.getState().reset();
  let fixCalls = 0;
  let releaseFirst: (() => void) | null = null;
  let markFirstEntered: (() => void) | null = null;
  const firstEntered = new Promise<void>((r) => {
    markFirstEntered = r;
  });

  await withMockMapTauriDesktop(
    async (cmd) => {
      if (cmd === 'auto_detect_oem_checksums_cmd') {
        return [
          {
            algorithm_id: 'denso_sh705x',
            algorithm_name: 'Denso SH705x',
            coverage: 'full',
            all_ok: fixCalls >= 2,
            flasher_may_be_required: false,
          },
        ];
      }
      if (cmd === 'repair_oem_checksum_cmd') {
        fixCalls += 1;
        if (fixCalls === 1) {
          markFirstEntered?.();
          await new Promise<void>((r) => {
            releaseFirst = r;
          });
        }
        return {
          report: {
            algorithm_id: 'denso_sh705x',
            algorithm_name: 'Denso SH705x',
            coverage: 'full',
            all_ok: true,
            flasher_may_be_required: false,
          },
          repaired_bytes: null,
        };
      }
      if (cmd === 'get_undo_status_cmd') {
        return { can_undo: true, can_redo: false, undo_count: 1, redo_count: 0, last_label: 'fix', revision: 1 };
      }
      return null;
    },
    async () => {
      useMapStore.setState({
        romLoaded: true,
        activeDocId: 'doc-dup',
        checksumStatus: 'invalid',
        checksumAlgorithmId: 'denso_sh705x',
      });
      const first = useMapStore.getState().fixChecksum();
      await firstEntered;
      const second = useMapStore.getState().fixChecksum();
      releaseFirst?.();
      const [r1, r2] = await Promise.all([first, second]);
      assert.equal(r1, false, 'superseded fixChecksum must abort as stale');
      assert.equal(r2, true, 'latest fixChecksum must commit valid status');
      assert.equal(useMapStore.getState().checksumStatus, 'valid');
    }
  );
});

test('loadXdfString preserves Blind/Custom maps and unloadDefinitions keeps ROM intact', async () => {
  useMapStore.getState().reset();
  const rom = buildSmoothRom(8192, 0x200, 0x1000);
  await useMapStore.getState().openRomDocument(rom, {
    docId: 'doc-xdf-preserve',
    label: 'ecu_test.bin',
  });

  const blindMap: MapDef = {
    id: 'blind_fuel_0x400',
    unique_id: 'blind_fuel_0x400',
    name: 'Blind Fuel Table',
    category: 'Auto-Detected (Fuel)',
    origin: 'blind_scan',
    address: 0x400,
    rows: 8,
    cols: 8,
    dtype: 'u16',
    endian: 'little',
    vis_level: 0,
    scaling: { equation: 'X', unit: '', decimals: 0 },
  };
  const customMap: MapDef = {
    id: 'map_custom_0x500',
    unique_id: 'map_custom_0x500',
    name: 'My Custom Map',
    category: 'Custom Tables',
    origin: 'custom',
    address: 0x500,
    rows: 4,
    cols: 4,
    dtype: 'u16',
    endian: 'little',
    vis_level: 0,
    scaling: { equation: 'X', unit: '', decimals: 0 },
  };

  useMapStore.getState().addMaps([blindMap, customMap]);
  assert.equal(useMapStore.getState().maps.length, 2);

  // Loading an XDF must overlay definition maps WITHOUT wiping Blind Scan or Custom maps.
  const defs = await useMapStore.getState().loadXdfString(buildXdf('Overlay Lens'));
  assert.equal(defs.length, 4);
  let state = useMapStore.getState();
  assert.equal(state.maps.length, 6);
  assert.ok(state.maps.some((m) => m.id === 'blind_fuel_0x400'));
  assert.ok(state.maps.some((m) => m.id === 'map_custom_0x500'));
  assert.ok(state.maps.some((m) => m.name === 'Fuel Main'));

  // Unloading XDF definitions removes definition tables while keeping ROM + Blind/Custom maps.
  await useMapStore.getState().unloadDefinitions();
  state = useMapStore.getState();
  assert.equal(state.romLoaded, true);
  assert.equal(state.romData?.length, 8192);
  assert.deepEqual(
    state.maps.map((m) => m.id),
    ['blind_fuel_0x400', 'map_custom_0x500']
  );
  assert.equal(state.xdfChecksums.length, 0);
  assert.equal(state.xdfPatches.length, 0);
});

test('Phase 1C.5: desktop updateMatrix rolls back optimistic activeMatrix and rejects on IPC failure', async () => {
  useMapStore.getState().reset();
  const editMap: MapDef = {
    id: 'ipc_fail_map',
    name: 'IPC Fail Map',
    category: 'Fuel',
    address: 0x20,
    rows: 1,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: 'raw', decimals: 0 },
  };

  await withMockMapTauriDesktop(
    async (cmd) => {
      if (cmd === 'update_map_matrix') {
        throw new Error('authoritative backend write rejected');
      }
      return null;
    },
    async () => {
      useMapStore.setState({
        isDesktop: true,
        romLoaded: true,
        romSize: 256,
        activeDocId: 'desktop-write',
        maps: [editMap],
        selectedMapId: editMap.id,
        activeMatrix: [[10, 20]],
      });

      await assert.rejects(
        () => useMapStore.getState().updateMatrix(editMap, [[99, 88]]),
        /authoritative backend write rejected/i
      );
      assert.deepEqual(
        useMapStore.getState().activeMatrix,
        [[10, 20]],
        'optimistic activeMatrix must roll back on desktop updateMatrix IPC error'
      );
    }
  );
  useMapStore.getState().reset();
});

test('Phase 1C.5: stale failed loadXdfString never clobbers newer document lastXdfError', async () => {
  useMapStore.getState().reset();
  let rejectXdf: ((err: Error) => void) | null = null;

  await withMockMapTauriDesktop(
    async (cmd) => {
      if (cmd === 'load_xdf_workspace') {
        return await new Promise((_, reject) => {
          rejectXdf = reject;
        });
      }
      if (cmd === 'open_rom_document_raw') {
        return {
          active_doc_id: 'doc-fresh',
          loaded: true,
          size: 512,
          hashes: { md5: 'f', sha1: 'f', sha256: 'f' },
          base_address: null,
          map_count: 0,
          undo: { can_undo: false, can_redo: false, undo_count: 0, redo_count: 0, last_label: null, revision: 1 },
          documents: [
            {
              id: 'doc-fresh',
              label: 'Fresh.bin',
              file_path: null,
              loaded: true,
              size: 512,
              sha256: 'f',
              md5: 'f',
              base_address: null,
              map_count: 0,
              undo: { can_undo: false, can_redo: false, undo_count: 0, redo_count: 0, last_label: null, revision: 1 },
              is_active: true,
            },
          ],
        };
      }
      return null;
    },
    async () => {
      useMapStore.setState({ activeDocId: 'doc-old', romLoaded: true, lastXdfError: null });
      const pendingXdf = useMapStore.getState().loadXdfString('<XDFFORMAT />');
      await useMapStore.getState().openRomDocument(new Uint8Array(512), {
        docId: 'doc-fresh',
        label: 'Fresh.bin',
      });
      rejectXdf?.(new Error('stale XML failure'));
      await assert.rejects(() => pendingXdf, /stale XML failure/);
      assert.equal(useMapStore.getState().activeDocId, 'doc-fresh');
      assert.equal(
        useMapStore.getState().lastXdfError,
        null,
        'stale failed loadXdfString must not write lastXdfError into newer document'
      );
    }
  );
  useMapStore.getState().reset();
});

test('Phase 1C Closure: desktop bridges propagate real IPC errors and fall back only on missing handlers', async () => {
  const sampleMap: MapDef = {
    id: 'bridge_err_map',
    name: 'Bridge Err Map',
    category: 'Fuel',
    address: 0,
    rows: 1,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: 'raw', decimals: 0 },
  };
  const sampleRom = new Uint8Array([10, 20, 30, 0xc4]); // 10+20+30+196 = 256 => 8-bit sum 0

  await withMockMapTauriDesktop(
    async (cmd, args) => {
      if (cmd === 'compute_checksum' && args?.algorithm === 'crc16_modbus') {
        throw new Error('Unsupported checksum algorithm: crc16_modbus');
      }
      if (cmd === 'ingest_firmware_data') throw new Error('Invalid Intel HEX checksum at line 1');
      throw new Error(`Desktop IPC failed: ${cmd}`);
    },
    async () => {
      await assert.rejects(() => bridgeLoadBinRaw(sampleRom, 'a.bin'), /Desktop IPC failed: load_bin_raw/);
      await assert.rejects(() => bridgeSaveBinRaw(sampleRom), /Desktop IPC failed: save_bin_raw/);
      await assert.rejects(() => bridgeSyncWorkspaceMaps([sampleMap]), /Desktop IPC failed: sync_workspace_maps/);
      await assert.rejects(() => bridgeGetWorkspaceMaps(), /Desktop IPC failed: get_workspace_maps/);
      await assert.rejects(() => bridgeExtractMapRawMatrix(sampleMap, sampleRom), /Desktop IPC failed: extract_map_raw_matrix/);
      await assert.rejects(() => bridgeExtractMapMatrix(sampleMap, sampleRom), /Desktop IPC failed: extract_map_matrix/);
      await assert.rejects(() => bridgeExtractOriginalMapMatrix(sampleMap, sampleRom), /Desktop IPC failed: extract_original_map_matrix/);
      await assert.rejects(() => bridgeVerifyChecksum(sampleRom), /Desktop IPC failed: verify_checksum_keihin/);
      await assert.rejects(() => bridgeComputeChecksum('crc32_ieee', sampleRom), /Desktop IPC failed: compute_checksum/);
      await assert.rejects(() => bridgeAnalyzeMapSmoothing('bridge_err_map', [[10, 20]], 0.5), /Desktop IPC failed: analyze_map_smoothing/);

      // Documented validation rejections still return null gracefully:
      assert.equal(await bridgeComputeChecksum('crc16_modbus', sampleRom), null);
      assert.equal(await bridgeIngestFirmware(new TextEncoder().encode(':0100000000')), null);

      useMapStore.setState({ romLoaded: true, activeDocId: 'chk-err', romData: sampleRom });
      const ok = await useMapStore.getState().verifyChecksum();
      assert.equal(ok, false);
      assert.equal(useMapStore.getState().checksumStatus, null);
      assert.match(useMapStore.getState().checksumNotice ?? '', /Desktop IPC failed: auto_detect_oem_checksums_cmd/);
    }
  );

  // Missing-handler IPC errors still gracefully fall back to browser/mock behavior:
  await withMockMapTauriDesktop(
    async (cmd) => {
      throw new Error(`Command ${cmd} not found`);
    },
    async () => {
      assert.deepEqual(await bridgeExtractMapMatrix(sampleMap, sampleRom), [[10, 20]]);
      assert.deepEqual(await bridgeSaveBinRaw(sampleRom), sampleRom);
      assert.equal(await bridgeVerifyChecksum(sampleRom), true);
      assert.equal(await bridgeGetWorkspaceMaps(), null);
    }
  );
  useMapStore.getState().reset();
});

test('Wave 1C: switchRomDocument preserves backend maps, restoreSavepoint/refreshRomSession stay synced, and 64-bit XDF hex + self-echo filters hold', async () => {
  useMapStore.getState().reset();
  const docAMap: MapDef = {
    id: 'doc_a_map',
    name: 'Doc A Fuel',
    category: 'Fuel',
    address: 0x20,
    rows: 1,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: '', decimals: 0 },
  };
  let syncCalls: unknown[] = [];

  await withMockMapTauriDesktop(
    async (cmd, args) => {
      if (cmd === 'sync_workspace_maps') {
        syncCalls.push(args);
        return 0;
      }
      if (cmd === 'switch_rom_document') {
        return {
          active_doc_id: 'rom-a',
          loaded: true,
          size: 4096,
          hashes: { sha256: 'hash-a', md5: 'md5-a' },
          base_address: 0x8000,
          map_count: 1,
          rom_revision: 3,
          workspace_revision: 5,
          maps_revision: 2,
          undo: { can_undo: false, can_redo: false, undo_count: 0, redo_count: 0, last_label: null, revision: 3 },
          documents: [
            {
              id: 'rom-a',
              label: 'Doc A',
              file_path: null,
              loaded: true,
              size: 4096,
              sha256: 'hash-a',
              md5: 'md5-a',
              base_address: 0x8000,
              map_count: 1,
              undo: { can_undo: false, can_redo: false, undo_count: 0, redo_count: 0, last_label: null, revision: 3 },
              is_active: true,
            },
          ],
        };
      }
      if (cmd === 'get_workspace_maps') {
        return [docAMap];
      }
      if (cmd === 'restore_savepoint_cmd') {
        return { id: 'sp-1', hashes: { sha256: 'hash-sp', md5: 'md5-sp' }, byte_len: 4096 };
      }
      if (cmd === 'get_undo_status') {
        return { can_undo: false, can_redo: false, undo_count: 0, redo_count: 0, last_label: null, revision: 4 };
      }
      if (cmd === 'get_rom_session_summary') {
        return {
          active_doc_id: 'rom-a',
          loaded: true,
          size: 4096,
          hashes: { sha256: 'hash-sp', md5: 'md5-sp' },
          base_address: 0x8000,
          map_count: 1,
          rom_revision: 4,
          workspace_revision: 6,
          maps_revision: 2,
          undo: { can_undo: false, can_redo: false, undo_count: 0, redo_count: 0, last_label: null, revision: 4 },
          documents: [
            {
              id: 'rom-a',
              label: 'Doc A',
              file_path: null,
              loaded: true,
              size: 4096,
              sha256: 'hash-sp',
              md5: 'md5-sp',
              base_address: 0x8000,
              map_count: 1,
              undo: { can_undo: false, can_redo: false, undo_count: 0, redo_count: 0, last_label: null, revision: 4 },
              is_active: true,
            },
          ],
        };
      }
      if (cmd === 'extract_map_matrix_with_status') {
        return {
          matrix: [[42, 84]],
          engineering_matrix: [[42, 84]],
          raw_matrix: [[42, 84]],
          failed_cells: [],
          conversion_error: null,
        };
      }
      if (cmd === 'verify_checksum_keihin') return true;
      if (cmd === 'auto_detect_checksums') return [];
      if (
        cmd === 'verify_workspace_definitions_cmd' ||
        cmd === 'get_workspace_safety_overview_cmd' ||
        cmd === 'analyze_workspace_memory_map_cmd'
      ) {
        return null;
      }
      throw new Error(`Command ${cmd} not found`);
    },
    async () => {
      useMapStore.setState({ romLoaded: true, activeDocId: 'rom-b', romRevision: 1 });
      await useMapStore.getState().switchRomDocument('rom-a');
      assert.equal(useMapStore.getState().maps.length, 1);
      assert.equal(useMapStore.getState().maps[0].id, 'doc_a_map');
      assert.equal(syncCalls.length, 0, 'switchRomDocument must not wipe backend maps with empty sync');

      const restored = await useMapStore.getState().restoreSavepoint('sp-1');
      assert.equal(restored, true);
      assert.equal(useMapStore.getState().romDocuments[0]?.sha256, 'hash-sp');
      assert.deepEqual(useMapStore.getState().activeMatrix, [[42, 84]]);

      await useMapStore.getState().refreshRomSession();
      assert.equal(useMapStore.getState().hashes?.sha256, 'hash-sp');
      await Promise.resolve();
      await Promise.resolve();
    }
  );

  // 64-bit XDF checksum hex formatting avoids u32 truncation.
  const hex = formatXdfChecksumHex(
    {
      id: 'cs1',
      name: '64-bit Checksum',
      start_address: 0,
      end_address: 0x100,
      store_address: 0x200,
      stored: 0x11223344,
      computed: 0x55667788,
      stored_u64_hex: 'AABBCCDD11223344',
      computed_u64_hex: '1122334455667788',
      width_bits: 64,
      ok: false,
    },
    'stored'
  );
  assert.equal(hex, 'AABBCCDD11223344');

  // Self-origin workspace sync envelopes are dropped cleanly.
  assert.equal(
    unwrapSyncEnvelope({
      senderId: WORKSPACE_SYNC_SENDER_ID,
      payload: { type: 'rom-updated', sourceWindowId: WORKSPACE_SYNC_SENDER_ID },
    }),
    null
  );
  assert.ok(
    unwrapSyncEnvelope({
      senderId: 'other-window-id',
      payload: { type: 'rom-updated', revision: 7 },
    })
  );

  // Coupled writes forward allMaps for link variables cleanly.
  const linkRom = new Uint8Array(64);
  linkRom[0x00] = 2; // link multiplier
  linkRom[0x10] = 10; // master cell
  linkRom[0x20] = 15; // slave cell
  const linkSrc: MapDef = {
    id: 'k_link',
    name: 'K Link',
    category: 'Constants',
    address: 0x00,
    rows: 1,
    cols: 1,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: '', decimals: 0 },
  };
  const master: MapDef = {
    ...linkSrc,
    id: 'master_m',
    name: 'Master',
    address: 0x10,
    scaling: { equation: 'X * K', unit: '', decimals: 0 },
    math_vars: [{ id: 'K', kind: 'link', link_id: 'k_link' }],
  };
  const slave: MapDef = { ...master, id: 'slave_m', name: 'Slave', address: 0x20 };
  const coupledRom = applyCoupledWritesToRom(
    linkRom,
    master,
    [{ row: 0, col: 0, value: 30 }],
    [{ mapDef: slave, mode: 'delta' }],
    [linkSrc, master, slave]
  );
  assert.equal(coupledRom[0x10], 15);
  assert.equal(coupledRom[0x20], 20);
  useMapStore.getState().reset();
});
