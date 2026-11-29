import test from 'node:test';
import assert from 'node:assert/strict';
import type { MapDef } from '../types/kivi.ts';
import { useMapStore } from './useMapStore.ts';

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
