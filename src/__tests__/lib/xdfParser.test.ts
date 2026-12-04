import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import {
  definitionsToWorkspaceMaps,
  findSyncGroupPeersTs,
  hydrateMapsAxesFromRom,
  parseXdfBytesFull,
  parseXdfFull,
  resolveLookupTableForMap,
  resolveWritableSyncPeers,
} from '../../lib/xdfParser.ts';
import { exportDefinitions } from '../../lib/exportHelpers.ts';
import { parseIntXdf } from '../../lib/xdf/xdfHelpers.ts';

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

test('xdfParser Phase 1B: CP1252 decode, _type="1", virtual axis isolation, non-monotonic preservation, broken scaling, unresolved links', () => {
  const rom = new Uint8Array(0x100);
  // Sentinel non-zero bytes at offset 0x00 to catch accidental 0x00 reads
  rom[0x00] = 0x55;
  rom[0x01] = 0x66;
  rom[0x02] = 0x77;
  rom[0x03] = 0x88;
  // Decreasing/repeated u8 breakpoints at 0x20..0x24: [100, 80, 80, 40]
  rom.set([100, 80, 80, 40], 0x20);
  // Single-point u8 breakpoint at 0x30: [42]
  rom[0x30] = 42;
  // Broken scaling u8 breakpoints at 0x40..0x42: [10, 0]
  rom.set([10, 0], 0x40);

  const latin1XmlText = `<XDFFORMAT version="1.70">
    <XDFHEADER>
      <deftitle>Coolant Temp (\xB0C) Test</deftitle>
    </XDFHEADER>
    <XDFTABLE uniqueid="0x10">
      <title>NonMonotonic _type1 (\xB0C)</title>
      <XDFAXIS id="x">
        <EMBEDDEDDATA mmedaddress="0x20" mmedelementsizebits="8" mmedcolcount="4" />
        <indexcount>4</indexcount>
        <embedinfo _type="1" />
        <units>\xB0C</units>
        <decimalpl>1</decimalpl>
        <MATH equation="X * 0.5" />
      </XDFAXIS>
      <XDFAXIS id="y">
        <EMBEDDEDDATA />
        <indexcount>3</indexcount>
        <MATH equation="X" />
      </XDFAXIS>
      <XDFAXIS id="z">
        <EMBEDDEDDATA mmedaddress="0x50" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" />
        <MATH equation="X" />
      </XDFAXIS>
    </XDFTABLE>
    <XDFTABLE uniqueid="0x11">
      <title>SinglePoint And BrokenAndUnresolved</title>
      <XDFAXIS id="x">
        <EMBEDDEDDATA mmedaddress="0x30" mmedelementsizebits="8" mmedcolcount="1" />
        <indexcount>1</indexcount>
        <embedinfo type="1" />
        <MATH equation="X * 2" />
      </XDFAXIS>
      <XDFAXIS id="y">
        <embedinfo type="3" linkobjid="0xDEAD" />
        <indexcount>2</indexcount>
        <MATH equation="X" />
      </XDFAXIS>
      <XDFAXIS id="z">
        <EMBEDDEDDATA mmedaddress="0x70" mmedelementsizebits="8" mmedrowcount="2" mmedcolcount="1" />
        <MATH equation="X" />
      </XDFAXIS>
    </XDFTABLE>
    <XDFTABLE uniqueid="0x12">
      <title>BrokenScalingAxis</title>
      <XDFAXIS id="x">
        <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="8" mmedcolcount="2" />
        <indexcount>2</indexcount>
        <embedinfo type="1" />
        <MATH equation="100 / X" />
      </XDFAXIS>
      <XDFAXIS id="z">
        <EMBEDDEDDATA mmedaddress="0x80" mmedelementsizebits="8" mmedrowcount="1" mmedcolcount="2" />
        <MATH equation="X" />
      </XDFAXIS>
    </XDFTABLE>
  </XDFFORMAT>`;

  // Encode single-byte Windows-1252 bytes directly (0xB0 preserved as raw byte 0xB0)
  const rawBytes = new Uint8Array(latin1XmlText.length);
  for (let i = 0; i < latin1XmlText.length; i++) {
    rawBytes[i] = latin1XmlText.charCodeAt(i) & 0xff;
  }

  const defs = parseXdfBytesFull(rawBytes);
  assert.ok(defs.header?.title?.includes('\u00B0C'));
  assert.strictEqual(defs.maps[0].x_axis?.scaling.unit, '\u00B0C');

  const hydrated = hydrateMapsAxesFromRom(defs.maps, rom);

  // Table 0x10: _type="1" + non-ascending/repeated axis preserves values & raw_values;
  // virtual Y axis (<EMBEDDEDDATA /> without address) stays empty and unhydrated from 0x00!
  const t0 = hydrated[0];
  assert.strictEqual(t0.x_axis?.provenance, 'rom_backed');
  assert.deepStrictEqual(t0.x_axis?.raw_values, [100, 80, 80, 40]);
  assert.deepStrictEqual(t0.x_axis?.values, [50, 40, 40, 20]);
  assert.deepStrictEqual(t0.x_axis?.labels, ['50.0', '40.0', '40.0', '20.0']);
  assert.strictEqual(t0.y_axis?.provenance, 'virtual');
  assert.strictEqual(t0.y_axis?.values?.length ?? 0, 0);
  assert.strictEqual(t0.y_axis?.raw_values?.length ?? 0, 0);

  // Table 0x11: 1-pt ROM axis preserves physical value; unresolved linkobjid -> missing (no 0x00 read)
  const t1 = hydrated[1];
  assert.strictEqual(t1.x_axis?.provenance, 'rom_backed');
  assert.deepStrictEqual(t1.x_axis?.raw_values, [42]);
  assert.deepStrictEqual(t1.x_axis?.values, [84]);
  assert.strictEqual(t1.y_axis?.provenance, 'missing');
  assert.match(t1.y_axis?.state_reason ?? '', /unresolved linked table/i);
  assert.strictEqual(t1.y_axis?.values?.length ?? 0, 0);

  // Table 0x12: broken scaling preserves raw_values, clears values, sets conversion_error
  const t2 = hydrated[2];
  assert.strictEqual(t2.x_axis?.provenance, 'rom_backed');
  assert.deepStrictEqual(t2.x_axis?.raw_values, [10, 0]);
  assert.strictEqual(t2.x_axis?.values?.length ?? 0, 0);
  assert.ok((t2.x_axis?.conversion_error ?? '').length > 0);
});

test('Phase 1C.2 P1-3: xdfParser isolates axis state, handles > inside quotes, and rejects malformed nesting', () => {
  // 1. Valid double-quoted and single-quoted '>' inside attribute values + independent adjacent tables.
  const quotedGtXml = `
  <XDFFORMAT version="1.70">
    <XDFCONSTANT uniqueid="0x9">
      <title>ScalarZ</title>
      <XDFAXIS id="z">
        <EMBEDDEDDATA mmedaddress="0x10" mmedelementsizebits="16" />
      </XDFAXIS>
    </XDFCONSTANT>
    <XDFTABLE uniqueid="0x1">
      <title>Quoted GT Table 1</title>
      <XDFAXIS id="x">
        <KIVIMETA provenance="inferred" />
        <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedtypeflags="0x02" mmedcolcount="2" />
        <indexcount>2</indexcount>
        <MATH equation="X > 10" />
      </XDFAXIS>
      <XDFAXIS id="y">
        <KIVIMETA provenance='fixed' />
        <indexcount>2</indexcount>
        <LABEL index='0' value='10' />
        <LABEL index='1' value='> 20' />
        <MATH equation='X > 5' />
      </XDFAXIS>
      <XDFAXIS id="z">
        <EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="2" mmedcolcount="2" />
        <MATH equation="X > 0" />
      </XDFAXIS>
    </XDFTABLE>
    <XDFTABLE uniqueid="0x2">
      <title>Adjacent Independent Table 2</title>
      <XDFAXIS id="x">
        <KIVIMETA provenance="rom_backed" />
        <EMBEDDEDDATA mmedaddress="0x50" mmedelementsizebits="8" mmedcolcount="2" />
        <indexcount>2</indexcount>
        <MATH equation="X" />
      </XDFAXIS>
      <XDFAXIS id="y">
        <KIVIMETA provenance="virtual" />
        <indexcount>2</indexcount>
      </XDFAXIS>
      <XDFAXIS id="z">
        <EMBEDDEDDATA mmedaddress="0x80" mmedelementsizebits="8" mmedrowcount="2" mmedcolcount="2" />
        <MATH equation="X" />
      </XDFAXIS>
    </XDFTABLE>
  </XDFFORMAT>`;
  const parsed = parseXdfFull(quotedGtXml);
  assert.strictEqual(parsed.constants.length, 1);
  assert.strictEqual(parsed.constants[0].name, 'ScalarZ');
  assert.strictEqual(parsed.maps.length, 2);
  assert.strictEqual(parsed.maps[0].x_axis?.provenance, 'inferred');
  assert.strictEqual(parsed.maps[0].x_axis?.scaling.equation, 'X > 10');
  assert.strictEqual(parsed.maps[0].y_axis?.provenance, 'fixed');
  assert.deepStrictEqual(parsed.maps[0].y_axis?.labels, ['10', '> 20']);
  assert.strictEqual(parsed.maps[0].y_axis?.scaling.equation, 'X > 5');
  assert.strictEqual(parsed.maps[0].scaling.equation, 'X > 0');
  assert.strictEqual(parsed.maps[1].x_axis?.provenance, 'rom_backed');
  assert.strictEqual(parsed.maps[1].x_axis?.address, 0x50);
  assert.strictEqual(parsed.maps[1].y_axis?.provenance, 'virtual');

  // 2. Malformed/unclosed axis states must reject explicitly rather than leaking across boundaries.
  const malformedCases: Array<[string, string]> = [
    [
      'unclosed_axis_before_closing_table_and_next_table',
      `<XDFFORMAT>
        <XDFTABLE uniqueid="0x1">
          <XDFAXIS id="x"><KIVIMETA provenance="rom_backed" /><EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="8" />
        </XDFTABLE>
        <XDFTABLE uniqueid="0x2">
          <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" /></XDFAXIS>
        </XDFTABLE>
      </XDFFORMAT>`,
    ],
    [
      'unclosed_axis_before_next_table',
      `<XDFFORMAT>
        <XDFTABLE uniqueid="0x1">
          <XDFAXIS id="x"><KIVIMETA provenance="rom_backed" />
          <XDFTABLE uniqueid="0x2"></XDFTABLE>
        </XDFTABLE>
      </XDFFORMAT>`,
    ],
    [
      'unclosed_axis_before_xdffunction',
      `<XDFFORMAT>
        <XDFTABLE uniqueid="0x1">
          <XDFAXIS id="x"><KIVIMETA provenance="rom_backed" />
          <XDFFUNCTION uniqueid="0x2"></XDFFUNCTION>
        </XDFTABLE>
      </XDFFORMAT>`,
    ],
    [
      'malformed_nested_axis',
      `<XDFFORMAT>
        <XDFTABLE uniqueid="0x1">
          <XDFAXIS id="x"><XDFAXIS id="y"></XDFAXIS></XDFAXIS>
          <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" /></XDFAXIS>
        </XDFTABLE>
      </XDFFORMAT>`,
    ],
    [
      'mismatched_closing_tag',
      `<XDFFORMAT>
        <XDFTABLE uniqueid="0x1">
          <XDFAXIS id="x"><MATH equation="X"></XDFAXIS></MATH>
        </XDFTABLE>
      </XDFFORMAT>`,
    ],
    [
      'stray_top_level_axis',
      `<XDFFORMAT>
        <XDFAXIS id="x"><KIVIMETA provenance="rom_backed" /></XDFAXIS>
      </XDFFORMAT>`,
    ],
    [
      'truncated_unclosed_axis_eof',
      `<XDFFORMAT><XDFTABLE uniqueid="0x1"><XDFAXIS id="x"><KIVIMETA provenance="rom_backed" />`,
    ],
  ];

  for (const [label, badXml] of malformedCases) {
    assert.throws(
      () => parseXdfFull(badXml),
      /XML parsing error/i,
      `Malformed case '${label}' must fail cleanly without cross-table state leak`
    );
  }
});

test('Phase 1C.3B: cross-container nesting, EOF validation, single-pass entities, KIVIMETA attr duplicates, and XDFCONSTANT z-axis', () => {
  const crossAndTruncatedCases: Array<[string, string]> = [
    ['table_in_const', '<XDFFORMAT><XDFTABLE uniqueid="0x1"><XDFCONSTANT uniqueid="0x2"></XDFCONSTANT></XDFTABLE></XDFFORMAT>'],
    ['flag_in_table', '<XDFFORMAT><XDFTABLE uniqueid="0x1"><XDFFLAG uniqueid="0x2"></XDFFLAG></XDFTABLE></XDFFORMAT>'],
    ['patch_in_table', '<XDFFORMAT><XDFTABLE uniqueid="0x1"><XDFPATCH uniqueid="0x2"></XDFPATCH></XDFTABLE></XDFFORMAT>'],
    ['checksum_in_table', '<XDFFORMAT><XDFTABLE uniqueid="0x1"><XDFCHECKSUM uniqueid="0x2"></XDFCHECKSUM></XDFTABLE></XDFFORMAT>'],
    ['table_in_constant', '<XDFFORMAT><XDFCONSTANT uniqueid="0x1"><XDFTABLE uniqueid="0x2"></XDFTABLE></XDFCONSTANT></XDFFORMAT>'],
    ['func_in_flag', '<XDFFORMAT><XDFFLAG uniqueid="0x1"><XDFFUNCTION uniqueid="0x2"></XDFFUNCTION></XDFFLAG></XDFFORMAT>'],
    ['checksum_in_patch', '<XDFFORMAT><XDFPATCH uniqueid="0x1"><XDFCHECKSUM uniqueid="0x2"></XDFCHECKSUM></XDFPATCH></XDFFORMAT>'],
    ['table_in_checksum', '<XDFFORMAT><XDFCHECKSUM uniqueid="0x1"><XDFTABLE uniqueid="0x2"></XDFTABLE></XDFCHECKSUM></XDFFORMAT>'],
    ['eof_constant', '<XDFFORMAT><XDFCONSTANT uniqueid="0x1"><title>Unclosed</title>'],
    ['eof_flag', '<XDFFORMAT><XDFFLAG uniqueid="0x1"><title>Unclosed</title>'],
    ['eof_patch', '<XDFFORMAT><XDFPATCH uniqueid="0x1"><title>Unclosed</title>'],
    ['eof_checksum', '<XDFFORMAT><XDFCHECKSUM uniqueid="0x1"><title>Unclosed</title>'],
    ['unclosed_axis_in_constant', '<XDFFORMAT><XDFCONSTANT uniqueid="0x1"><XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x10" /></XDFCONSTANT></XDFFORMAT>'],
    ['table_in_const_axis', '<XDFFORMAT><XDFCONSTANT uniqueid="0x1"><XDFAXIS id="z"><XDFTABLE uniqueid="0x2"></XDFTABLE></XDFAXIS></XDFCONSTANT></XDFFORMAT>'],
  ];

  for (const [label, badXml] of crossAndTruncatedCases) {
    assert.throws(
      () => parseXdfFull(badXml),
      /XML parsing error/i,
      `Container error case '${label}' must fail`
    );
  }

  const xml = `
  <XDFFORMAT version="1.70">
    <XDFCONSTANT uniqueid="0x55">
      <title>CC_Scalar &amp;lt;Nm&amp;gt;</title>
      <XDFAXIS id="z">
        <EMBEDDEDDATA mmedaddress="0x1234" mmedelementsizebits="16" mmedtypeflags="0x02" />
        <units>Nm</units>
        <decimalpl>1</decimalpl>
        <MATH equation="X * 0.5" />
      </XDFAXIS>
    </XDFCONSTANT>
    <XDFTABLE uniqueid="0x10">
      <title>DupMetaNonProv &amp;#60;Safe&amp;#62;</title>
      <XDFAXIS id="x">
        <KIVIMETA provenance="rom_backed" NOTE="a" note="b" />
        <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedtypeflags="0x02" mmedcolcount="2" />
        <indexcount>2</indexcount>
      </XDFAXIS>
      <XDFAXIS id="y">
        <KIVIMETA provenance="fixed" />
        <indexcount>2</indexcount>
        <LABEL index="0" value="&amp;lt;0&amp;gt;" />
        <LABEL index="1" value="&amp;#60;1&amp;#62;" />
      </XDFAXIS>
      <XDFAXIS id="z">
        <EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="2" mmedcolcount="2" />
      </XDFAXIS>
    </XDFTABLE>
  </XDFFORMAT>`;

  const defs = parseXdfFull(xml);
  assert.strictEqual(defs.constants.length, 1);
  assert.strictEqual(defs.constants[0].address, 0x1234);
  assert.strictEqual(defs.constants[0].dtype, 'u16');
  assert.strictEqual(defs.constants[0].endian, 'little');
  assert.strictEqual(defs.constants[0].scaling.equation, 'X * 0.5');
  assert.strictEqual(defs.constants[0].scaling.unit, 'Nm');
  assert.strictEqual(defs.constants[0].scaling.decimals, 1);
  assert.strictEqual(defs.constants[0].name, 'CC_Scalar &lt;Nm&gt;');

  assert.strictEqual(defs.maps.length, 1);
  assert.strictEqual(defs.maps[0].name, 'DupMetaNonProv &#60;Safe&#62;');
  assert.strictEqual(defs.maps[0].x_axis?.provenance, 'unsupported');
  assert.strictEqual(defs.maps[0].x_axis?.address, 0);
  assert.deepStrictEqual(defs.maps[0].y_axis?.labels, ['&lt;0&gt;', '&#60;1&#62;']);

  const ecuDbRoot = process.env.ECU_MASTER_DB?.trim() || '';
  const ccv69Path = ecuDbRoot
    ? `${ecuDbRoot}/02_CARS/BMW/B48_B58_GEN1_GEN2_A2L_XDF/R1C9J8B3B_MultiMap_full_CCv6.9_ver1.1.xdf`
    : '';
  if (ccv69Path && fs.existsSync(ccv69Path)) {
    const ccv69 = parseXdfBytesFull(new Uint8Array(fs.readFileSync(ccv69Path)));
    assert.strictEqual(ccv69.constants.length, 39);
    assert.ok(ccv69.constants.every((c) => c.address > 0));
  }
});

test('Wave 3 XDF parity: legacy v1.11, $HEX prefix, header DEFAULTS, (Region N) naming, and strict checksum widths', () => {
  assert.strictEqual(parseIntXdf('$1A2B'), 0x1a2b);
  assert.strictEqual(parseIntXdf('-$20'), -0x20);

  const legacy =
    'XDF\n1.110000\n\n%%HEADER%%\n\t001005 DefTitle="Legacy Test"\n\t001007 BaseOffset=$10\n%%END%%\n\n%%TABLE%%\n\t040005 Title="Spark"\n\t040050 SizeInBits=0x10\n\t040100 Address=0x100\n\t040150 Flags=0x2\n\t040300 Rows=0x2\n\t040305 Cols=0x3\n\t040310 XAddress=0x40\n\t040315 XDataSize=2\n\t040360 YLabels=4000,2000\n%%END%%\n';
  const legacyDefs = parseXdfFull(legacy);
  assert.strictEqual(legacyDefs.header?.title, 'Legacy Test');
  assert.strictEqual(legacyDefs.header?.base_offset, 0x10);
  assert.strictEqual(legacyDefs.maps.length, 1);
  assert.strictEqual(legacyDefs.maps[0].address, 0x110);
  assert.strictEqual(legacyDefs.maps[0].dtype, 'u16');
  assert.strictEqual(legacyDefs.maps[0].endian, 'little');
  assert.deepStrictEqual(legacyDefs.maps[0].y_axis?.values, [4000, 2000]);

  const xmlDefaultsAndRegions = `<?xml version="1.0" encoding="utf-8"?>
<XDFFORMAT version="1.70">
  <XDFHEADER>
    <DEFAULTS datasizeinbits="16" />
  </XDFHEADER>
  <XDFCONSTANT uniqueid="0x11">
    <title>Default16Const</title>
    <XDFAXIS id="z">
      <EMBEDDEDDATA mmedaddress="0x20" mmedtypeflags="0x02" />
    </XDFAXIS>
  </XDFCONSTANT>
  <XDFCHECKSUM uniqueid="0x99">
    <title>DualRegion</title>
    <REGION datastart="0x0" dataend="0x0F" storeaddress="0x0E" datasize="8" sumsize="16" />
    <REGION datastart="0x10" dataend="0x1F" storeaddress="0x1E" datasize="8" sumsize="16" />
  </XDFCHECKSUM>
</XDFFORMAT>`;
  const defs = parseXdfFull(xmlDefaultsAndRegions);
  assert.strictEqual(defs.constants[0].dtype, 'u16');
  assert.strictEqual(defs.checksums?.[0].name, 'DualRegion (Region 1)');
  assert.strictEqual(defs.checksums?.[1].name, 'DualRegion (Region 2)');

  const badWidthXml = `<XDFFORMAT><XDFCHECKSUM><REGION><datastart>0</datastart><dataend>15</dataend><storeaddress>14</storeaddress><datasize>12</datasize><sumsize>16</sumsize></REGION></XDFCHECKSUM></XDFFORMAT>`;
  assert.throws(() => parseXdfFull(badWidthXml), /unsupported datasize/i);
});
