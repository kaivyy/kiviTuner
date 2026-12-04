import test from 'node:test';
import assert from 'node:assert/strict';
import type { MapDef } from '../../types/kivi.ts';
import { useMapStore } from '../../stores/useMapStore.ts';

function buildSyncRom(size = 65536): Uint8Array {
  const rom = new Uint8Array(size);
  rom[0x100] = 20;
  rom[0x101] = 22;
  rom[0x200] = 30;
  rom[0x201] = 32;
  return rom;
}

const SYNC_XDF = `<?xml version="1.0" encoding="utf-8"?>
<XDFFORMAT version="1.80">
  <XDFHEADER>
    <deftitle>Wave1 Safety</deftitle>
    <CATEGORY index="0x0" name="Fuel" />
    <SYNCGROUP name="Mirror Group" uniqueid="0xSG1" flags="0x0">
      <SYNCEDITEM ID="0x100" />
      <SYNCEDITEM ID="0x200" />
    </SYNCGROUP>
    <XDFCHECKSUM uniqueid="0xCS1">
      <title>Main Sum16</title>
      <REGION>
        <datastart>0x0</datastart>
        <dataend>0x0FFF</dataend>
        <storeaddress>0x0FFE</storeaddress>
        <datasizebits>8</datasizebits>
        <storesizebits>16</storesizebits>
        <calculationmethod>SUM1.0</calculationmethod>
      </REGION>
    </XDFCHECKSUM>
  </XDFHEADER>
  <XDFTABLE uniqueid="0x100">
    <title>Primary Fuel</title>
    <CATEGORYMEM index="0" category="1" />
    <XDFAXIS id="z">
      <EMBEDDEDDATA mmedaddress="0x100" mmedelementsizebits="8" mmedrowcount="1" mmedcolcount="2" />
      <MATH equation="X" />
    </XDFAXIS>
  </XDFTABLE>
  <XDFTABLE uniqueid="0x200">
    <title>Secondary Fuel</title>
    <CATEGORYMEM index="0" category="1" />
    <XDFAXIS id="z">
      <EMBEDDEDDATA mmedaddress="0x200" mmedelementsizebits="8" mmedrowcount="1" mmedcolcount="2" />
      <MATH equation="X" />
    </XDFAXIS>
  </XDFTABLE>
</XDFFORMAT>`;

test('fixChecksum refuses Keihin byte corruption on non-Keihin ROM without detected layout and prioritizes XDF checksums', async () => {
  useMapStore.getState().reset();
  // Create a 64 KiB synthetic non-Keihin ROM with sentinel tail byte 0xA5 and no XDF checksum
  const rom = new Uint8Array(65536);
  rom[0x10] = 0x11;
  rom[65535] = 0xa5;
  useMapStore.getState().loadRomBufferSync(rom);

  const ok = await useMapStore.getState().fixChecksum();
  assert.equal(ok, false, 'fixChecksum must fail instead of falling back to Keihin on non-Keihin ROM');
  const st = useMapStore.getState();
  assert.equal(st.romData?.[65535], 0xa5, 'last byte must NOT be overwritten by Keihin fallback');
  assert.equal(st.checksumStatus, 'invalid');

  // Now load XDF with <XDFCHECKSUM> and even a non-XDF OEM algorithmId preset
  await useMapStore.getState().loadXdfString(SYNC_XDF);
  useMapStore.setState({ checksumAlgorithmId: 'bmw_ms41', checksumAlgorithmName: 'BMW MS41' });

  const xdfOk = await useMapStore.getState().fixChecksum();
  assert.equal(xdfOk, true, 'fixChecksum must repair active XDF checksums');
  assert.equal(useMapStore.getState().checksumStatus, 'valid');
  assert.equal(useMapStore.getState().checksumCoverage, 'full');
});

test('SYNCGROUP propagates across patchActiveMapRawCells, updateMatrix, and revertMapToOriginal, and undo/redo bumps workspaceRevision', async () => {
  useMapStore.getState().reset();
  useMapStore.getState().setPromptBeforeSyncGroup(false);
  const rom = buildSyncRom(8192);
  await useMapStore.getState().loadRomBuffer(rom);
  await useMapStore.getState().loadXdfString(SYNC_XDF);

  const maps = useMapStore.getState().maps;
  const primary = maps.find((m: MapDef) => m.name === 'Primary Fuel')!;
  assert.ok(primary);

  // Raw cell edit on primary (+5 delta: 20 -> 25) should mirror to secondary (30 -> 35)
  await useMapStore.getState().patchActiveMapRawCells(primary, [{ row: 0, col: 0, value: 25 }]);
  assert.equal(useMapStore.getState().romData?.[0x200], 35, 'patchActiveMapRawCells must sync SYNCGROUP peer');

  // updateMatrix (+5 delta: 25 -> 30) should mirror to secondary (35 -> 40)
  await useMapStore.getState().updateMatrix(primary, [[30, 22]]);
  assert.equal(useMapStore.getState().romData?.[0x200], 40, 'updateMatrix must sync SYNCGROUP peer');

  // revertMapToOriginal should also sync peer back to stock (30) when SyncGroup active
  await useMapStore.getState().revertMapToOriginal(primary);
  assert.equal(useMapStore.getState().romData?.[0x100], 20);
  assert.equal(useMapStore.getState().romData?.[0x200], 30, 'revertMapToOriginal must sync SYNCGROUP peer');

  const revBeforeUndo = useMapStore.getState().workspaceRevision;
  assert.equal(await useMapStore.getState().undoEdit(), true);
  assert.ok(
    useMapStore.getState().workspaceRevision > revBeforeUndo,
    'undoEdit must increment workspaceRevision'
  );
  const revBeforeRedo = useMapStore.getState().workspaceRevision;
  assert.equal(await useMapStore.getState().redoEdit(), true);
  assert.ok(
    useMapStore.getState().workspaceRevision > revBeforeRedo,
    'redoEdit must increment workspaceRevision'
  );
});

test('.kiviproj export and import preserve extended XDF checksums, sync groups, lookup tables, and header metadata', async () => {
  useMapStore.getState().reset();
  const rom = buildSyncRom(8192);
  await useMapStore.getState().loadRomBuffer(rom);
  await useMapStore.getState().loadXdfString(SYNC_XDF);

  const json = await useMapStore.getState().exportKiviProject();
  assert.ok(json && json.length > 0);

  useMapStore.getState().reset();
  const imported = await useMapStore.getState().importKiviProject(json);
  assert.equal(imported, true);
  const st = useMapStore.getState();
  assert.equal(st.xdfChecksums.length, 1, 'xdfChecksums must survive .kiviproj round-trip');
  assert.equal(st.xdfSyncGroups.length, 1, 'xdfSyncGroups must survive .kiviproj round-trip');
  assert.equal(st.xdfHeaderMeta?.title, 'Wave1 Safety');
});

test('closeRomDocument on inactive tab preserves active tab maps, checksums, and XDF state', async () => {
  useMapStore.getState().reset();
  const romA = buildSyncRom(8192);
  const romB = buildSyncRom(8192);
  await useMapStore.getState().openRomDocument(romA, { label: 'DocA' });
  const docAId = useMapStore.getState().activeDocId!;
  await useMapStore.getState().openRomDocument(romB, { label: 'DocB' });
  const docBId = useMapStore.getState().activeDocId!;
  await useMapStore.getState().loadXdfString(SYNC_XDF);
  assert.equal(await useMapStore.getState().fixChecksum(), true);
  assert.equal(useMapStore.getState().checksumStatus, 'valid');
  assert.equal(useMapStore.getState().checksumCoverage, 'full');

  await useMapStore.getState().closeRomDocument(docAId);
  const st = useMapStore.getState();
  assert.equal(st.activeDocId, docBId, 'activeDocId must stay on DocB');
  assert.equal(st.xdfChecksums.length, 1, 'DocB xdfChecksums must stay intact');
  assert.equal(st.checksumStatus, 'valid', 'DocB checksumStatus must stay valid');
  assert.equal(st.checksumCoverage, 'full', 'DocB checksumCoverage must stay full');
  assert.equal(st.romDocuments.length, 1);
});
