import test from 'node:test';
import assert from 'node:assert/strict';
import {
  definitionsToWorkspaceMaps,
  findSyncGroupPeersTs,
  hydrateMapsAxesFromRom,
  parseXdfBytesFull,
  parseXdfFull,
  resolveLookupTableForMap,
  resolveWritableSyncPeers,
} from './xdfParser.ts';
import { exportDefinitions } from './exportHelpers.ts';

test('xdfParser: rejects encrypted binary XDF header 05 22 97 00', () => {
  const encrypted = new Uint8Array([0x05, 0x22, 0x97, 0x00, 0x41, 0x42]);
  assert.throws(() => parseXdfBytesFull(encrypted), /Encrypted XDF file/i);
});

test('xdfParser: hydrates 16000 RPM type=1 and linked type=3 axes plus 1-based categories', () => {
  const xdf = `
  <XDFFORMAT version="1.70">
    <XDFHEADER>
      <BASEOFFSET offset="0x0" subtract="0" />
      <DEFAULTS lsbfirst="1" />
      <CATEGORY index="0" name="Fuel" />
      <CATEGORY index="1" name="Main" />
    </XDFHEADER>
    <XDFTABLE uniqueid="0x10">
      <title>RPM Axis Normalizer</title>
      <CATEGORYMEM index="0" category="1" />
      <XDFAXIS id="z">
        <EMBEDDEDDATA mmedtypeflags="0x02" mmedaddress="0x20" mmedelementsizebits="16" mmedrowcount="1" mmedcolcount="4" />
        <decimalpl>0</decimalpl>
        <MATH equation="X" />
      </XDFAXIS>
    </XDFTABLE>
    <XDFTABLE uniqueid="0x20">
      <title>Main Fuel 16K</title>
      <CATEGORYMEM index="0" category="1" />
      <CATEGORYMEM index="1" category="2" />
      <XDFAXIS id="x">
        <embedinfo type="3" linkobjid="0x10" />
        <indexcount>4</indexcount>
        <units>RPM</units>
      </XDFAXIS>
      <XDFAXIS id="y">
        <embedinfo type="1" />
        <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="8" mmedrowcount="1" mmedcolcount="2" />
        <decimalpl>0</decimalpl>
        <MATH equation="X" />
      </XDFAXIS>
      <XDFAXIS id="z">
        <EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="2" mmedcolcount="4" />
        <MATH equation="1875000 / X" />
      </XDFAXIS>
    </XDFTABLE>
    <XDFFLAG uniqueid="0x30">
      <title>Quickshifter Enable</title>
      <CATEGORYMEM index="0" category="1" />
      <EMBEDDEDDATA mmedaddress="0x80" mmedelementsizebits="16" mmedtypeflags="0x02" />
      <mask>0x0100</mask>
    </XDFFLAG>
  </XDFFORMAT>`;

  const defs = parseXdfFull(xdf);
  assert.strictEqual(defs.maps.length, 2);
  // DEFAULTS lsbfirst="1" is never inherited when mmedtypeflags is omitted:
  assert.strictEqual(defs.maps[1].endian, 'big');
  assert.strictEqual(defs.maps[1].category, 'Fuel / Main');

  const rom = new Uint8Array(256);
  // Little-endian u16 RPM breakpoints at 0x20: 4000, 8000, 12000, 16000
  const rpms = [4000, 8000, 12000, 16000];
  rpms.forEach((rpm, i) => {
    rom[0x20 + i * 2] = rpm & 0xff;
    rom[0x20 + i * 2 + 1] = (rpm >> 8) & 0xff;
  });
  // Y-axis at 0x40: [20, 100]
  rom[0x40] = 20;
  rom[0x41] = 100;

  const workspaceMaps = hydrateMapsAxesFromRom(definitionsToWorkspaceMaps(defs), rom);
  const fuelMap = workspaceMaps.find((m) => m.name === 'Main Fuel 16K');
  assert.ok(fuelMap);
  assert.deepStrictEqual(fuelMap.x_axis?.labels, ['4000', '8000', '12000', '16000']);
  assert.deepStrictEqual(fuelMap.x_axis?.values, [4000, 8000, 12000, 16000]);
  assert.deepStrictEqual(fuelMap.y_axis?.values, [20, 100]);

  const flagItem = workspaceMaps.find((m) => m.kind === 'flag');
  assert.ok(flagItem);
  assert.strictEqual(flagItem.dtype, 'u16');
  assert.strictEqual(flagItem.endian, 'little');
  assert.strictEqual(flagItem.bit_mask, 0x0100);
});

test('xdfParser: parses extended header, lookups, sync groups, read-only, visibility, steps, and exports roundtrip', () => {
  const xml = `
  <XDFFORMAT version="1.80">
    <XDFHEADER fileversion="2.0" defguid="{11111111-2222-3333-4444-555555555555}" codepage="1252">
      <deftitle>Extended XDF Test Pack</deftitle>
      <author>kiviTuner</author>
      <SYNCGROUP name="DualBank" flags="0x01">
        <SYNCEDITEM ID="0x100" />
        <SYNCEDITEM ID="0x200" />
      </SYNCGROUP>
    </XDFHEADER>
    <XDFLOOKUPTABLE id="0x50" title="Mode Select" flags="0x01">
      <ROW val="0" text="Stock" />
      <ROW val="1" text="Race" />
    </XDFLOOKUPTABLE>
    <XDFTABLE uniqueid="0x100" baseflags="0x02" vislevel="2">
      <title>Bank 1 Fuel</title>
      <VALUELOOKUPREF id="0x50" flags="0x05" />
      <XDFAXIS id="z">
        <EMBEDDEDDATA mmedaddress="0x100" mmedelementsizebits="8" mmedrowcount="1" mmedcolcount="2" />
        <finestep>0.5</finestep>
        <coarsestep>5.0</coarsestep>
        <MATH equation="X" />
      </XDFAXIS>
    </XDFTABLE>
    <XDFTABLE uniqueid="0x200">
      <title>Bank 2 Fuel</title>
      <XDFAXIS id="z">
        <EMBEDDEDDATA mmedaddress="0x200" mmedelementsizebits="8" mmedrowcount="1" mmedcolcount="2" />
        <MATH equation="X" />
      </XDFAXIS>
    </XDFTABLE>
  </XDFFORMAT>`;

  const defs = parseXdfFull(xml);
  assert.strictEqual(defs.header?.file_version, '2.0');
  assert.strictEqual(defs.lookup_tables?.length, 1);
  assert.strictEqual(defs.sync_groups?.length, 1);

  const wsMaps = definitionsToWorkspaceMaps(defs);
  const bank1 = wsMaps[0];
  assert.strictEqual(bank1.read_only, true);
  assert.strictEqual(bank1.vis_level, 2);
  assert.strictEqual(bank1.fine_step, 0.5);
  assert.strictEqual(bank1.coarse_step, 5.0);
  assert.strictEqual(bank1.disable_arbitrary_input, true);

  const lookup = resolveLookupTableForMap(bank1, defs.lookup_tables ?? []);
  assert.strictEqual(lookup?.entries.length, 2);
  const peers = findSyncGroupPeersTs(defs.sync_groups ?? [], '0x100');
  assert.deepStrictEqual(peers[0].peerIds, ['0x200']);
  const writablePeers = resolveWritableSyncPeers(
    defs.sync_groups ?? [],
    wsMaps,
    wsMaps[1].id,
    wsMaps[1].unique_id,
    1,
    2
  );
  // Bank 1 is read_only so writable peer count from Bank 2's perspective is 0
  assert.strictEqual(writablePeers.count, 0);

  const exported = exportDefinitions(wsMaps, 'xdf', 1024, {
    header: defs.header,
    lookupTables: defs.lookup_tables,
    syncGroups: defs.sync_groups,
  }).content;
  const reparsed = parseXdfFull(exported);
  assert.strictEqual(reparsed.maps[0].read_only, true);
  assert.strictEqual(reparsed.sync_groups?.length, 1);
});

test('xdfParser: parses datasizebits/storesizebits, multi-REGION inside XDFCHECKSUM, child PLUGINMODULEID, and text BASEOFFSET', () => {
  const xml = `<?xml version="1.0" encoding="utf-8"?>
<XDFFORMAT version="1.80">
  <XDFHEADER>
    <BASEOFFSET>0x100</BASEOFFSET>
    <XDFCHECKSUM uniqueid="0xD10">
      <title>Multi Region Checksum</title>
      <pluginmoduleid>{910A3CF2-FCBB-4CC0-B3F6-1F0D724E7607}</pluginmoduleid>
      <filename>ChecksumBuiltin</filename>
      <REGION>
        <datastart>0x100</datastart>
        <dataend>0x11F</dataend>
        <storeaddress>0x118</storeaddress>
        <datasizebits>32</datasizebits>
        <storesizebits>64</storesizebits>
        <flags>0x02</flags>
        <calculationmethod>SUM1.0</calculationmethod>
      </REGION>
      <REGION datastart="0x120" dataend="0x13F" storeaddress="0x13E" datasizebits="16" storesizebits="16" flags="0x00" calculationmethod="TWOSCOMP1.0" />
    </XDFCHECKSUM>
  </XDFHEADER>
</XDFFORMAT>`;

  const defs = parseXdfFull(xml);
  assert.strictEqual(defs.header?.base_offset, 0x100, 'text BASEOFFSET must set header.base_offset');
  const checksums = defs.checksums ?? [];
  assert.strictEqual(checksums.length, 2, 'both <REGION> blocks inside <XDFCHECKSUM> must be preserved');
  assert.strictEqual(checksums[0].data_bits, 32);
  assert.strictEqual(checksums[0].sum_bits, 64);
  assert.strictEqual(checksums[0].start_address, 0x200);
  assert.strictEqual(checksums[0].plugin_module_id, '{910A3CF2-FCBB-4CC0-B3F6-1F0D724E7607}');
  assert.strictEqual(checksums[0].filename, 'ChecksumBuiltin');
  assert.strictEqual(checksums[1].data_bits, 16);
  assert.strictEqual(checksums[1].sum_bits, 16);
  assert.strictEqual(checksums[1].start_address, 0x220);
});

test('xdfParser extended parity: parses full header, constants 0x10/0x20, z vislevel, SYNCGROUP desc, XDFFUNCTION description, inline table lookup', () => {
  const extXml = `<?xml version="1.0" encoding="utf-8"?>
<XDFFORMAT version="1.80">
  <XDFHEADER>
    <fileversion>2.1</fileversion>
    <defguid>{11111111-2222-3333-4444-555555555555}</defguid>
    <deftitle>Wave3 Extended XDF Parity</deftitle>
    <openpassword>open_pw</openpassword>
    <modifypassword>edit_pw</modifypassword>
    <BASEOFFSET>0x1000</BASEOFFSET>
    <SYNCGROUP name="SG1" desc="Sync Desc" flags="0x1">
      <SYNCEDITEM ID="0x100" />
    </SYNCGROUP>
  </XDFHEADER>
  <XDFCONSTANT uniqueid="0x50" flags="0x30">
    <title>Range Const</title>
    <EMBEDDEDDATA mmedaddress="0x10" mmedelementsizebits="8" />
    <MATH equation="X" />
  </XDFCONSTANT>
  <XDFFLAG uniqueid="0x51">
    <title>Flag Default</title>
    <EMBEDDEDDATA mmedaddress="0x12" mmedelementsizebits="8" mmedtypeflags="0x02" />
    <mask>0x04</mask>
  </XDFFLAG>
  <XDFFUNCTION uniqueid="0x52">
    <title>MAF Curve</title>
    <description>Transfer</description>
    <XDFAXIS id="x"><EMBEDDEDDATA mmedaddress="0x20" mmedelementsizebits="8" mmedcolcount="2" /><indexcount>2</indexcount><MATH equation="X" /></XDFAXIS>
    <XDFAXIS id="y"><EMBEDDEDDATA mmedaddress="0x22" mmedelementsizebits="8" mmedcolcount="2" /><indexcount>2</indexcount><MATH equation="X" /></XDFAXIS>
  </XDFFUNCTION>
  <XDFTABLE uniqueid="0x100">
    <title>Main VE</title>
    <XDFLOOKUPTABLE id="inl_t" flags="0x04">
      <title>Inline Modes</title>
      <tableentry input="1" output="Sport" />
    </XDFLOOKUPTABLE>
    <XDFAXIS id="z" vislevel="7">
      <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="8" mmedrowcount="1" mmedcolcount="2" />
      <MATH equation="X" />
    </XDFAXIS>
  </XDFTABLE>
</XDFFORMAT>`;

  const defs = parseXdfFull(extXml);
  assert.strictEqual(defs.header?.file_version, '2.1');
  assert.strictEqual(defs.header?.def_guid, '{11111111-2222-3333-4444-555555555555}');
  assert.strictEqual(defs.header?.has_open_password, true);
  assert.strictEqual(defs.header?.has_modify_password, true);
  assert.strictEqual(defs.header?.base_offset, 0x1000);
  assert.strictEqual(defs.constants[0].use_low_range, true);
  assert.strictEqual(defs.constants[0].use_high_range, true);
  assert.strictEqual(defs.sync_groups?.[0].description, 'Sync Desc');
  assert.strictEqual(defs.functions?.[0].description, 'Transfer');
  assert.strictEqual(defs.maps[0].vis_level, 7);
  assert.strictEqual(defs.maps[0].inline_lookup?.id, 'inl_t');
});
