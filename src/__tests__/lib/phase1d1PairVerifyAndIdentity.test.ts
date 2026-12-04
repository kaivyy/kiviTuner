import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { verifyTablesDetailedLocal } from '../../lib/pairVerifyLocal.ts';
import { compareIdentityDetailedLocal } from '../../lib/romIdentityLocal.ts';
import { parseXdfFull, definitionsToWorkspaceMaps } from '../../lib/xdfParser.ts';

const DB = process.env.ECU_MASTER_DB?.trim() || '';

test('pairVerifyLocal rejects <4 invalid embedded axes instead of bypassing axis checks', () => {
  const rom = new Uint8Array(4096);
  // 4 smooth 4x4 u16 LE tables + 2 invalid (constant/random) ROM-backed axes
  for (let t = 0; t < 4; t++) {
    const base = 0x100 + t * 0x40;
    const view = new DataView(rom.buffer);
    for (let r = 0; r < 4; r++) {
      for (let c = 0; c < 4; c++) {
        view.setUint16(base + (r * 4 + c) * 2, 1000 + r * 80 + c * 50, true);
      }
    }
  }
  const makeMap = (i: number, withBadAxis: boolean) => ({
    id: `t${i}`,
    name: `Table ${i}`,
    category: 'Fuel',
    address: 0x100 + i * 0x40,
    rows: 4,
    cols: 4,
    dtype: 'u16' as const,
    endian: 'little' as const,
    scaling: { equation: 'X', unit: '', decimals: 0 },
    x_axis: withBadAxis
      ? {
          address: 0x600 + i * 16,
          length: 4,
          dtype: 'u16' as const,
          endian: 'little' as const,
          source: 'internal_pure' as const,
          provenance: 'rom_backed' as const,
          scaling: { equation: 'X', unit: '', decimals: 0 },
        }
      : null,
  });

  // Corrupt axes at 0x600.. (non-monotonic zeros/drop)
  const dv = new DataView(rom.buffer);
  dv.setUint16(0x600, 100, true);
  dv.setUint16(0x602, 500, true);
  dv.setUint16(0x604, 200, true);
  dv.setUint16(0x606, 900, true);
  dv.setUint16(0x610, 100, true);
  dv.setUint16(0x612, 500, true);
  dv.setUint16(0x614, 200, true);
  dv.setUint16(0x616, 900, true);

  const maps = [makeMap(0, true), makeMap(1, true), makeMap(2, false), makeMap(3, false)];
  const verdict = verifyTablesDetailedLocal(rom, maps);
  assert.equal(verdict.axes_checked, 2);
  assert.equal(verdict.axes_valid, 0);
  assert.equal(verdict.match_level, 'mismatch');
});

test('TS/Rust corpus parity on Honda K64 N04 vs N01 and Suzuki 32990 variant identity', () => {
  const k64Dir = DB ? path.join(DB, '01_MOTORCYCLES/HONDA/SPORT_CBR250RR') : '';
  if (k64Dir && fs.existsSync(k64Dir)) {
    const romN01 = new Uint8Array(fs.readFileSync(path.join(k64Dir, '38770-K64-N01.bin')));
    const romN04 = new Uint8Array(
      fs.readFileSync(path.join(k64Dir, 'CBR250RR-38770-K64-N04_BIN.bin'))
    );
    const xdfText = fs.readFileSync(
      path.join(k64Dir, 'CBR250RR_38770-K64-N04_PUBLIC_v1.xdf'),
      'latin1'
    );
    const defs = parseXdfFull(xdfText);
    const maps = definitionsToWorkspaceMaps(defs);

    const vWrong = verifyTablesDetailedLocal(romN01, maps);
    assert.notEqual(vWrong.match_level, 'verified');
    assert.equal(vWrong.match_level, 'mismatch');
    assert.ok(vWrong.axes_checked >= 2, `expected >=2 axes checked, got ${vWrong.axes_checked}`);
    assert.equal(vWrong.axes_valid, 0);

    const vOk = verifyTablesDetailedLocal(romN04, maps);
    assert.equal(vOk.match_level, 'verified');
  }

  const suzDir = DB ? path.join(DB, '01_MOTORCYCLES/SUZUKI/BIG_BIKE_GSXR_HAYABUSA') : '';
  if (suzDir && fs.existsSync(suzDir)) {
    const rom48L20 = new Uint8Array(fs.readFileSync(path.join(suzDir, '32990-48L20-EU.bin')));
    const okXdf = fs.readFileSync(path.join(suzDir, '32990-48L20-EU.xdf'), 'utf8');
    const okDefs = parseXdfFull(okXdf);
    const okId = compareIdentityDetailedLocal(
      rom48L20,
      '32990-48L20-EU.xdf',
      okDefs.header?.title ?? ''
    );
    assert.equal(okId.status, 'confirmed');

    for (const wrong of ['32990-48L10-US.xdf', '32990-48L00.xdf', '32990-48L30.xdf']) {
      const wXdf = fs.readFileSync(path.join(suzDir, wrong), 'utf8');
      const wDefs = parseXdfFull(wXdf);
      const res = compareIdentityDetailedLocal(rom48L20, wrong, wDefs.header?.title ?? '');
      assert.equal(res.status, 'conflict', `expected conflict for ${wrong}`);
    }

    const unk = compareIdentityDetailedLocal(rom48L20, 'maps.xdf', 'Generic Maps');
    assert.equal(unk.status, 'unknown');
  }
});
