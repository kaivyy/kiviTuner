import test from 'node:test';
import assert from 'node:assert/strict';
import {
  definitionsToWorkspaceMaps,
  hydrateMapsAxesFromRom,
  parseXdfBytesFull,
  parseXdfFull,
} from './xdfParser.ts';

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
