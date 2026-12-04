import test from 'node:test';
import assert from 'node:assert/strict';
import type { MapDef } from '../../types/kivi.ts';
import { verifyTablesDetailedLocal } from '../../lib/pairVerifyLocal.ts';
import {
  analyzeRomMemoryMapLocal,
  mapSpansFromDefs,
  regionKindLabel,
} from '../../lib/memoryMapLocal.ts';
import {
  bridgeImportFilesBatchSmart,
  bridgeInspectFileSmart,
  decodeHexOrSrecLocal,
  sniffFileKindLocal,
} from '../../lib/smartImport.ts';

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

test('sniffFileKindLocal identifies ECU formats by content regardless of file extension', () => {
  const enc = new TextEncoder();
  const xdfRes = sniffFileKindLocal('mislabeled.txt', enc.encode('<XDFFORMAT version="1.70"></XDFFORMAT>'));
  assert.equal(xdfRes.kind, 'xdf');

  const a2lRes = sniffFileKindLocal('cal.dat', enc.encode('ASAP2_VERSION 1 61\n/begin MODULE ECU ""\n/begin CHARACTERISTIC F "" MAP'));
  assert.equal(a2lRes.kind, 'a2l');

  const hexLine = ':0400000001020304F2\n:00000001FF\n';
  const hexRes = sniffFileKindLocal('firmware.bin', enc.encode(hexLine));
  assert.equal(hexRes.kind, 'hex_srec');
  const decodedHex = decodeHexOrSrecLocal(enc.encode(hexLine));
  assert.deepEqual(Array.from(decodedHex.data), [1, 2, 3, 4]);
});

test('verifyTablesDetailedLocal and analyzeRomMemoryMapLocal classify smooth vs erased ROMs accurately', () => {
  const rom = buildSmoothRom();
  const maps: MapDef[] = [0, 1, 2, 3].map((idx) => ({
    id: `m-${idx}`,
    name: `Table ${idx}`,
    category: 'Fuel',
    address: 0x200 + idx * 0x100,
    rows: 8,
    cols: 8,
    dtype: 'u16',
    endian: 'little',
    scaling: { equation: 'X * 0.1', unit: 'ms', decimals: 1 },
    x_axis: {
      address: 0x1000,
      length: 8,
      dtype: 'u16',
      endian: 'little',
      scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
      source: 'internal_pure',
    },
    y_axis: {
      address: 0x1010,
      length: 8,
      dtype: 'u16',
      endian: 'little',
      scaling: { equation: 'X', unit: 'kPa', decimals: 0 },
      source: 'internal_pure',
    },
  }));

  const okVerdict = verifyTablesDetailedLocal(rom, maps);
  assert.equal(okVerdict.match_level, 'verified');
  assert.equal(okVerdict.tables_smooth, 4);

  const erased = new Uint8Array(8192).fill(0xff);
  const badVerdict = verifyTablesDetailedLocal(erased, maps);
  assert.equal(badVerdict.match_level, 'mismatch');
  assert.equal(badVerdict.tables_flat_erasure, 4);

  const memMap = analyzeRomMemoryMapLocal(rom, maps);
  assert.equal(memMap.rom_size, 8192);
  assert.ok(memMap.calibration_bytes > 0);
  assert.ok(memMap.mapped_table_coverage_pct > 0);
  assert.ok(memMap.regions.length > 0);
});

test('bridgeImportFilesBatchSmart loads ROM before XDF in browser fallback and gates mismatched definitions', async () => {
  const enc = new TextEncoder();
  const rom = buildSmoothRom();
  const xdf = buildXdf('Test Matching Pack');

  const insp = await bridgeInspectFileSmart('mislabeled.txt', enc.encode(xdf), null, rom);
  assert.equal(insp.kind, 'xdf');
  assert.equal(insp.verification?.match_level, 'verified');

  // XDF dropped first in batch alongside BIN: still verifies cleanly after BIN loads
  const batchOk = await bridgeImportFilesBatchSmart([
    { file_name: 'defs.xdf', bytes: enc.encode(xdf) },
    { file_name: 'tune.bin', bytes: rom },
  ]);
  assert.equal(batchOk.loaded_rom, true);
  assert.equal(batchOk.loaded_definitions, true);
  assert.equal(batchOk.awaiting_confirmation, false);
  assert.equal(batchOk.maps.length, 4);
  assert.equal(batchOk.verification?.match_level, 'verified');

  // Erased BIN + XDF triggers confirmation gate unless force_apply is set
  const erased = new Uint8Array(8192).fill(0xff);
  const gated = await bridgeImportFilesBatchSmart([
    { file_name: 'erased.bin', bytes: erased },
    { file_name: 'wrong.xdf', bytes: enc.encode(xdf), force_apply: false },
  ]);
  assert.equal(gated.loaded_rom, true);
  assert.equal(gated.loaded_definitions, false);
  assert.equal(gated.awaiting_confirmation, true);
  assert.equal(gated.mismatch_file_name, 'wrong.xdf');
  assert.equal(gated.verification?.match_level, 'mismatch');

  const forced = await bridgeImportFilesBatchSmart([
    { file_name: 'wrong.xdf', bytes: enc.encode(xdf), force_apply: true },
  ], { activeRom: erased });
  assert.equal(forced.loaded_definitions, true);
  assert.equal(forced.awaiting_confirmation, false);
  assert.equal(forced.maps.length, 4);

  const adxXml = `<ADXFORMAT version="2.10"><ADXHEADER><title>Bench ADX</title><baud>38400</baud></ADXHEADER><ADXVALUE id="RPM" title="RPM" units="rpm" /></ADXFORMAT>`;
  const adxOut = await bridgeImportFilesBatchSmart([
    { file_name: 'bench.adx', bytes: enc.encode(adxXml) },
  ]);
  assert.equal(adxOut.localDatalogCsv, null);
  assert.equal(adxOut.adx_document?.title, 'Bench ADX');
  assert.equal(adxOut.inspections[0].summary_label, '1 values, 0 commands');
});

test('sniffFileKindLocal requires WinOLS File magic header before classifying OLS projects', () => {
  const bogus = new Uint8Array(64);
  bogus[0] = 0x0b;
  assert.notEqual(sniffFileKindLocal('fake.bin', bogus).kind, 'ols_project');

  const valid = new Uint8Array(64);
  valid[0] = 0x0b;
  valid.set(new TextEncoder().encode('WinOLS File'), 4);
  valid[15] = 0;
  assert.equal(sniffFileKindLocal('project.bin', valid).kind, 'ols_project');
});

test('memoryMapLocal aligns mapSpansFromDefs stride math, region labels, and SuperH arch hint', () => {
  assert.equal(regionKindLabel('encrypted_or_compressed'), 'Encrypted / Compressed');
  assert.equal(regionKindLabel('descriptor_or_pointers'), 'Pointer & Descriptor Tables');
  assert.equal(regionKindLabel('trailer_checksum'), 'Checksum & Trailer');

  const stridedMap: MapDef = {
    id: 'strided',
    name: 'Strided Table',
    category: 'Fuel',
    address: 0x100,
    rows: 4,
    cols: 4,
    dtype: 'u16',
    endian: 'little',
    column_major: false,
    major_stride_bits: 128,
    minor_stride_bits: 0,
    scaling: { equation: 'X', unit: '', decimals: 0 },
  };
  const spans = mapSpansFromDefs([stridedMap], 4096);
  assert.deepStrictEqual(spans, [[0x100, 0x100 + 64]]);

  const colStridedMap: MapDef = {
    ...stridedMap,
    id: 'col-strided',
    rows: 2,
    cols: 5,
    column_major: true,
    major_stride_bits: 64,
  };
  assert.deepStrictEqual(mapSpansFromDefs([colStridedMap], 4096), [[0x100, 0x100 + 40]]);

  // Embed SuperH RTS + NOP bigrams inside non-blank ROM to verify CPU arch detection
  const shRom = new Uint8Array(4096).fill(0xff);
  for (let off = 0x200; off < 0x300; off += 4) {
    shRom[off] = 0x00;
    shRom[off + 1] = 0x0b;
    shRom[off + 2] = 0x00;
    shRom[off + 3] = 0x09;
  }
  const shMap = analyzeRomMemoryMapLocal(shRom, []);
  assert.equal(shMap.arch, 'super_h');
});
