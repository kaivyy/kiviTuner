import test from 'node:test';
import assert from 'node:assert/strict';
import { parseDelimitedXdfTs } from '../../lib/csvXdfImport.ts';

test('csvXdfImport parses tables, constants, flags, functions, and ObjType=0 header resets', () => {
  // Canonical ObjType values: 0=Header Reset, 5=Scalar, 6=Flag, 7=Table, 8=Function
  const csv = [
    'ObjType,Name,Description,Category,ZOffsetHex,ZSizeInBits,ZSigned,ZLSBFirst,ZFloatingPt,ZEquation,ZUnits,ZPrecision,RowCount,ColCount,XOffsetHex,XUnits,YOffsetHex,YUnits,BitMask',
    '7,Main Fuel,Primary fuel map,Fuel,0x1000,16,0,1,0,X * 0.5,AFR,2,8,12,0x2000,RPM,0x2100,kPa,',
    '5,Rev Limit,Fuel cut RPM,Limiters,0x3000,16,0,1,0,X,RPM,0,1,1,,,,,',
    '6,Launch Enable,Launch switch bit,Options,0x3100,8,0,0,0,X,bool,0,1,1,,,,,0x04',
    '8,MAF Scale,Sensor curve,Sensors,0x4000,16,0,1,0,X * 0.1,g/s,1,1,16,,,,,',
    '0,Name,Category,ZOffsetHex,ZSize',
    '5,Second Pass Scalar,Misc,0x5000,8',
  ].join('\n');

  const defs = parseDelimitedXdfTs(csv);
  assert.equal(defs.maps.length, 1);
  assert.equal(defs.maps[0].address, 0x1000);
  assert.equal(defs.maps[0].rows, 8);
  assert.equal(defs.maps[0].cols, 12);
  assert.equal(defs.maps[0].endian, 'little');
  assert.equal(defs.maps[0].x_axis?.address, 0x2000);
  assert.equal(defs.maps[0].y_axis?.address, 0x2100);

  assert.equal(defs.constants.length, 2);
  assert.equal(defs.constants[0].name, 'Rev Limit');
  assert.equal(defs.constants[1].address, 0x5000);
  assert.equal(defs.flags.length, 1);
  assert.equal(defs.flags[0].mask, 0x04);
  assert.equal(defs.functions?.length, 1);
});

test('csvXdfImport auto-detects TSV delimiters', () => {
  const tsv = 'ObjType\tName\tCategory\tZOffsetHex\tZSize\tZRows\tZCols\n7\tSpark\tIgn\t0x400\t8\t4\t4';
  const defs = parseDelimitedXdfTs(tsv);
  assert.equal(defs.maps.length, 1);
  assert.equal(defs.maps[0].address, 0x400);
  assert.equal(defs.maps[0].rows, 4);
});

test('csvXdfImport supports F32, X* scalar fallbacks, zero address rows, and guards numeric ObjType=0', () => {
  const csv = [
    'ObjType,Name,Category,XOffsetHex,XSizeInBits,XFloatingPt,XEquation,XUnits,ZOffsetHex,ZSizeInBits,ZFloatingPt',
    '5,MAF Voltage Scalar,Sensors,$0,32,1,X * 1.0,g/s,,,',
    '7,Boost Target,Boost,0,16,0,X,kPa,0,32,1',
    '0,123,NotAHeader,0x10,8,0,X,,0x20,8,0',
    '5,After Guard,Misc,,,0,X,,0x200,16,0',
  ].join('\n');

  const defs = parseDelimitedXdfTs(csv);
  assert.equal(defs.constants.length, 2);
  assert.equal(defs.constants[0].address, 0);
  assert.equal(defs.constants[0].dtype, 'f32');
  assert.equal(defs.constants[0].scaling.unit, 'g/s');
  assert.equal(defs.constants[1].address, 0x200);
  assert.equal(defs.maps.length, 1);
  assert.equal(defs.maps[0].address, 0);
  assert.equal(defs.maps[0].dtype, 'f32');
  assert.equal(defs.maps[0].x_axis?.address, 0);
});
