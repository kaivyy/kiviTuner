import test from 'node:test';
import assert from 'node:assert/strict';
import {
  applyPatchSafeTs,
  computeXdfChecksumTs,
  inspectPatchStatusTs,
  repairXdfChecksumsTs,
  verifyXdfChecksumTs,
  type PatchDefInput,
  type XdfChecksumSpecInput,
} from './xdfChecksumPatch.ts';

function makeSpec(overrides: Partial<XdfChecksumSpecInput> = {}): XdfChecksumSpecInput {
  return {
    id: 'cs1',
    name: 'Test Checksum',
    start_address: 0,
    end_address: 15,
    store_address: 14,
    data_bits: 8,
    sum_bits: 16,
    little_endian: true,
    calculation_method: 'Sum',
    ...overrides,
  };
}

test('xdfChecksumPatch verifies and repairs Sum, TwosComplement, OnesComplement, and Xor (BE/LE)', () => {
  const methods = ['Sum', 'TwosComplement', 'OnesComplement', 'Xor'] as const;
  for (const method of methods) {
    for (const little_endian of [false, true]) {
      const rom = new Uint8Array(32);
      for (let i = 0; i < 32; i++) rom[i] = (i * 7 + 3) & 0xff;
      const spec = makeSpec({
        start_address: 0,
        end_address: 31,
        store_address: 28,
        data_bits: 16,
        sum_bits: 16,
        little_endian,
        calculation_method: method,
      });

      const { repaired, results } = repairXdfChecksumsTs(rom, [spec]);
      assert.equal(results.length, 1);
      assert.equal(results[0].ok, true, `${method} le=${little_endian} should verify after repair`);
      assert.equal(verifyXdfChecksumTs(repaired, spec).ok, true);

      // Mutate a byte outside store_address and verify checksum detects mismatch
      repaired[0] ^= 0xff;
      assert.equal(verifyXdfChecksumTs(repaired, spec).ok, false);
    }
  }
});

test('xdfChecksumPatch matches standard CRC16-CCITT, CRC16-ARC, and CRC32-IEEE vectors', () => {
  const ascii = new TextEncoder().encode('123456789');
  const buf = new Uint8Array(16);
  buf.set(ascii, 0);

  const ccittSpec = makeSpec({
    start_address: 0,
    end_address: 8,
    store_address: 10,
    data_bits: 8,
    sum_bits: 16,
    little_endian: false,
    calculation_method: 'crc16_ccitt',
  });
  assert.equal(computeXdfChecksumTs(buf, ccittSpec), 0x29b1);

  const arcSpec = makeSpec({
    start_address: 0,
    end_address: 8,
    store_address: 10,
    data_bits: 8,
    sum_bits: 16,
    little_endian: false,
    calculation_method: 'crc16_arc',
  });
  assert.equal(computeXdfChecksumTs(buf, arcSpec), 0xbb3d);

  const crc32Spec = makeSpec({
    start_address: 0,
    end_address: 8,
    store_address: 10,
    data_bits: 8,
    sum_bits: 32,
    little_endian: false,
    calculation_method: 'crc32',
  });
  assert.equal(computeXdfChecksumTs(buf, crc32Spec), 0xcbf43926);

  const { repaired, results } = repairXdfChecksumsTs(buf, [crc32Spec]);
  assert.equal(results[0].ok, true);
  assert.equal(repaired[10], 0xcb);
  assert.equal(repaired[11], 0xf4);
  assert.equal(repaired[12], 0x39);
  assert.equal(repaired[13], 0x26);
});

test('xdfChecksumPatch inspects, applies, reverts, and guards Conflict/OutOfBounds patches', () => {
  const rom = new Uint8Array([0x10, 0x20, 0x30, 0x40, 0x50, 0x60]);
  const patch: PatchDefInput = {
    id: 'p1',
    name: 'Disable Limiter',
    category: 'Limiters',
    description: 'NOP branch',
    entries: [
      {
        name: 'Branch',
        address: 2,
        base_data: [0x30, 0x40],
        patch_data: [0x90, 0x90],
      },
    ],
  };

  assert.equal(inspectPatchStatusTs(rom, patch), 'Original');
  const patched = applyPatchSafeTs(rom, patch, false);
  assert.deepStrictEqual(Array.from(patched), [0x10, 0x20, 0x90, 0x90, 0x50, 0x60]);
  assert.equal(inspectPatchStatusTs(patched, patch), 'Applied');

  const reverted = applyPatchSafeTs(patched, patch, true);
  assert.deepStrictEqual(Array.from(reverted), Array.from(rom));
  assert.equal(inspectPatchStatusTs(reverted, patch), 'Original');

  const conflictedRom = new Uint8Array([0x10, 0x20, 0xaa, 0xbb, 0x50, 0x60]);
  assert.deepStrictEqual(inspectPatchStatusTs(conflictedRom, patch), {
    Conflict: { entry_index: 0, address: 2 },
  });
  assert.throws(() => applyPatchSafeTs(conflictedRom, patch, false), /does not match/);

  const oobPatch: PatchDefInput = {
    ...patch,
    entries: [{ name: 'Bad', address: 10, base_data: [0], patch_data: [1] }],
  };
  assert.deepStrictEqual(inspectPatchStatusTs(rom, oobPatch), {
    OutOfBounds: { entry_index: 0, address: 10 },
  });
});
