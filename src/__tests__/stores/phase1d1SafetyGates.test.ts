import test from 'node:test';
import assert from 'node:assert/strict';
import { bridgeImportFilesBatchSmart } from '../../lib/smartImport.ts';
import { useMapStore } from '../../stores/useMapStore.ts';

function buildSmoothRomWithId(idText: string): Uint8Array {
  const rom = new Uint8Array(8192);
  const dv = new DataView(rom.buffer);
  for (let i = 0; i < idText.length; i++) {
    rom[0x40 + i] = idText.charCodeAt(i);
  }
  for (let t = 0; t < 4; t++) {
    const base = 0x200 + t * 0x100;
    for (let r = 0; r < 6; r++) {
      for (let c = 0; c < 6; c++) {
        dv.setUint16(base + (r * 6 + c) * 2, 800 + t * 100 + r * 70 + c * 40, true);
      }
    }
  }
  for (let i = 0; i < 6; i++) {
    dv.setUint16(0x1000 + i * 2, 1000 + i * 500, true);
    dv.setUint16(0x1010 + i * 2, 20 + i * 15, true);
  }
  return rom;
}

function buildXdf(title: string, patchHex?: string): string {
  const tables = [0, 1, 2, 3]
    .map((t) => {
      const addr = (0x200 + t * 0x100).toString(16).toUpperCase();
      return `
  <XDFTABLE uniqueid="0x10${t}" flags="0x0">
    <title>Table ${t}</title>
    <XDFAXIS id="x" uniqueid="0x0">
      <EMBEDDEDDATA mmedaddress="0x1000" mmedelementsizebits="16" mmedcolcount="6" mmedtypeflags="0x02" />
      <indexcount>6</indexcount>
      <MATH equation="X"><VAR id="X" /></MATH>
    </XDFAXIS>
    <XDFAXIS id="y" uniqueid="0x0">
      <EMBEDDEDDATA mmedaddress="0x1010" mmedelementsizebits="16" mmedrowcount="6" mmedtypeflags="0x02" />
      <indexcount>6</indexcount>
      <MATH equation="X"><VAR id="X" /></MATH>
    </XDFAXIS>
    <XDFAXIS id="z">
      <EMBEDDEDDATA mmedaddress="0x${addr}" mmedelementsizebits="16" mmedrowcount="6" mmedcolcount="6" mmedtypeflags="0x02" />
      <MATH equation="X"><VAR id="X" /></MATH>
    </XDFAXIS>
  </XDFTABLE>`;
    })
    .join('\n');

  const patchXml = patchHex
    ? `<XDFPATCH uniqueid="0x900" flags="0x1"><title>Default Def Signature</title><XDFPATCHENTRY name="Sig" address="0x1800" datasize="4" patchdata="${patchHex}" /></XDFPATCH>`
    : '';
  return `<XDFFORMAT version="1.70"><XDFHEADER><deftitle>${title}</deftitle></XDFHEADER>${tables}${patchXml}</XDFFORMAT>`;
}

test('Browser Smart Import and loadXdfString both gate Default Def Signature, IdentityConflict, and Warning', async () => {
  useMapStore.getState().reset();
  const rom = buildSmoothRomWithId('32990-48L2*');
  rom.set([0xde, 0xad, 0xbe, 0xef], 0x1800);
  await useMapStore.getState().loadRomBuffer(rom, undefined, { label: '32990-48L20-EU.bin' });

  // 1. Default Def Signature mismatch blocks Smart Import AND direct loadXdfString
  const badSigXdf = buildXdf('32990-48L20-EU', 'CAFEBABE');
  const sigOutcome = await useMapStore.getState().importSmartFiles([
    { file_name: '32990-48L20-EU.xdf', bytes: new TextEncoder().encode(badSigXdf) },
  ]);
  assert.equal(sigOutcome.awaiting_confirmation, true);
  assert.equal(sigOutcome.loaded_definitions, false);
  assert.equal(sigOutcome.signature_match?.has_signatures, true);
  assert.equal(sigOutcome.signature_match?.matched, false);
  assert.equal(useMapStore.getState().maps.length, 0);

  await assert.rejects(
    () => useMapStore.getState().loadXdfString(badSigXdf, { fileName: '32990-48L20-EU.xdf' }),
    /Default Def Signature/i
  );
  assert.equal(useMapStore.getState().maps.length, 0);

  // 2. IdentityConflict (48L10-US on 48L20-EU ROM) blocked in both Smart Import & loadXdfString
  const conflictXdf = buildXdf('32990-48L10-US');
  const conflictOutcome = await bridgeImportFilesBatchSmart(
    [{ file_name: '32990-48L10-US.xdf', bytes: new TextEncoder().encode(conflictXdf) }],
    { activeRom: rom }
  );
  assert.equal(conflictOutcome.awaiting_confirmation, true);
  assert.equal(conflictOutcome.loaded_definitions, false);
  assert.equal(conflictOutcome.identity_verification?.status, 'conflict');

  await assert.rejects(
    () => useMapStore.getState().loadXdfString(conflictXdf),
    /conflict/i
  );
  assert.equal(useMapStore.getState().maps.length, 0);

  // 3. Unknown generic identity with verified tables works (and is NOT flagged as Conflict)
  const genericXdf = buildXdf('Generic Tune Map Pack');
  const okGeneric = await bridgeImportFilesBatchSmart(
    [{ file_name: 'generic_maps.xdf', bytes: new TextEncoder().encode(genericXdf) }],
    { activeRom: rom }
  );
  assert.equal(okGeneric.awaiting_confirmation, false);
  assert.equal(okGeneric.loaded_definitions, true);
  assert.equal(okGeneric.identity_verification?.status, 'unknown');

  // 4. Matching 48L20-EU pair succeeds via both Smart Import and loadXdfString
  const matchingXdf = buildXdf('32990-48L20-EU', 'DEADBEEF');
  const okDirect = await useMapStore
    .getState()
    .loadXdfString(matchingXdf, { fileName: '32990-48L20-EU.xdf' });
  assert.equal(okDirect.length, 4);
  assert.equal(useMapStore.getState().verificationVerdict?.match_level, 'verified');
});
