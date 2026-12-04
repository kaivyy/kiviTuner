import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  applyPatchSafeTs,
  computeXdfChecksumTs,
  inspectPatchStatusTs,
  matchDefaultDefSignaturesTs,
  parseXdfCalcMethod,
  repairXdfChecksumsTs,
  validateXdfChecksumPluginTs,
  verifyXdfChecksumTs,
  type PatchDefInput,
  type XdfChecksumSpecInput,
} from '../../lib/xdfChecksumPatch.ts';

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

test('xdfChecksumPatch handles bitwise ops (lor/land/lxor/lclr), read-only lock, Default Def Signature, and SUM1.0 aliases', () => {
  assert.equal(parseXdfCalcMethod('SUM1.0'), 'Sum');
  assert.equal(parseXdfCalcMethod('TWOSCOMP1.0'), 'TwosComplement');
  assert.equal(parseXdfCalcMethod('ONESCOMP1.0'), 'OnesComplement');

  const rom = new Uint8Array([0b1010_0000, 0x11, 0x22, 0x00, 0x00, 0x00]);
  const bitwisePatch: PatchDefInput = {
    id: 'p_bit',
    name: 'Mask Flags',
    category: 'Flags',
    description: 'Bitwise ops',
    entries: [
      { name: 'OR bit0', address: 0, base_data: [0b1010_0000], patch_data: [0b0000_0001], op: 'lor' },
      { name: 'CLR bit4', address: 1, base_data: [0x11], patch_data: [0x01], op: 'lclr' },
      { name: 'XOR bit1', address: 2, base_data: [0x22], patch_data: [0x02], op: 'lxor' },
    ],
  };
  const applied = applyPatchSafeTs(rom, bitwisePatch, false);
  assert.equal(applied[0], 0b1010_0001);
  assert.equal(applied[1], 0x10);
  assert.equal(applied[2], 0x20);
  const reverted = applyPatchSafeTs(applied, bitwisePatch, true);
  assert.deepStrictEqual(Array.from(reverted), Array.from(rom));

  const roPatch: PatchDefInput = {
    ...bitwisePatch,
    id: 'p_ro',
    read_only: true,
  };
  assert.throws(() => applyPatchSafeTs(rom, roPatch, false), /read-only/i);

  const sigPatch: PatchDefInput = {
    id: 'p_sig',
    name: 'ECU ID Sig',
    category: 'Header',
    description: '',
    is_default_signature: true,
    entries: [{ name: 'Magic', address: 1, base_data: [], patch_data: [0x11, 0x22] }],
  };
  const sigRes = matchDefaultDefSignaturesTs(rom, [sigPatch]);
  assert.equal(sigRes.has_signatures, true);
  assert.equal(sigRes.matched, true);
  assert.deepStrictEqual(sigRes.matched_patch_names, ['ECU ID Sig']);
});

test('xdfChecksumPatch handles 64-bit sums, exact byte-skip when data_bits > sum_bits, unaligned tails, and rejects external plugins', () => {
  const rom = new Uint8Array(64);
  for (let i = 0; i < 48; i++) rom[i] = (i * 19 + 7) & 0xff;

  const spec64 = makeSpec({
    id: 'u64_cs',
    start_address: 0,
    end_address: 63,
    store_address: 56,
    data_bits: 64,
    sum_bits: 64,
    little_endian: true,
    calculation_method: 'SUM1.0',
  });
  const { repaired, results } = repairXdfChecksumsTs(rom, [spec64]);
  assert.equal(results[0].ok, true);
  assert.equal(results[0].width_bits, 64);
  assert.equal(verifyXdfChecksumTs(repaired, spec64).ok, true);

  // Exact byte-skip when data_bits=32 and sum_bits=16 + unaligned tail byte (BE puts 0x0A..0x0B in LSB!)
  const buf = new Uint8Array(32);
  for (let i = 0; i < buf.length; i++) buf[i] = i + 1;
  const skipSpec = makeSpec({
    start_address: 0,
    end_address: 0x11,
    store_address: 0x08,
    data_bits: 32,
    sum_bits: 16,
    little_endian: false,
    calculation_method: 'Sum',
  });
  const baseVal = computeXdfChecksumTs(buf, skipSpec);
  const adj = new Uint8Array(buf);
  adj[0x0a] ^= 0x55;
  assert.notEqual(computeXdfChecksumTs(adj, skipSpec), baseVal);
  const tail = new Uint8Array(buf);
  tail[0x11] ^= 0x33;
  assert.notEqual(computeXdfChecksumTs(tail, skipSpec), baseVal);

  // External plugin must throw explicitly instead of evaluating Sum
  assert.throws(
    () =>
      computeXdfChecksumTs(
        buf,
        makeSpec({
          plugin_module_id: '{AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE}',
          filename: 'ExternalVendorPlugin.dll',
        })
      ),
    /plugin/i
  );
});

test('external checksum plugin error contains neither proprietary names nor browser mode wording and keeps legacy built-in digest parity', () => {
  const forbiddenRe = new RegExp(
    ['browser mode', ['tuner', 'pro'].join(''), ['win', 'ols'].join(''), ['tp', 'checksum', 'plugin'].join('')].join('|'),
    'i'
  );
  const src = readFileSync(new URL('../../lib/xdfChecksumPatch.ts', import.meta.url), 'utf8');
  assert.equal(forbiddenRe.test(src), false, 'xdfChecksumPatch.ts must not contain proprietary or browser mode literals');

  assert.throws(
    () =>
      verifyXdfChecksumTs(
        new Uint8Array(64),
        makeSpec({
          id: 'cs1',
          name: 'Ext',
          start_address: 0,
          end_address: 31,
          store_address: 32,
          data_bits: 8,
          sum_bits: 16,
          little_endian: false,
          calculation_method: 'sum',
          plugin_module_id: '{00000000-0000-0000-0000-000000000001}',
        })
      ),
    (err: unknown) => {
      const msg = err instanceof Error ? err.message : String(err);
      return !forbiddenRe.test(msg) && msg.includes('registered kiviTuner engine');
    }
  );

  // Legacy built-in filename still validates case-insensitively via FNV-1a digest
  const legacyFilename = ['tp', 'checksum', 'plugin', '.dll'].join('');
  assert.doesNotThrow(() => validateXdfChecksumPluginTs(null, legacyFilename));
  assert.doesNotThrow(() => validateXdfChecksumPluginTs(null, `  ${legacyFilename.toUpperCase()}  `));
  assert.doesNotThrow(() => validateXdfChecksumPluginTs(null, 'checksumbuiltin.dll'));
  assert.throws(() => validateXdfChecksumPluginTs(null, 'UnknownExternalPlugin.dll'), /External XDF checksum plugin module/);
});

test('verifyXdfChecksumTs exposes full un-narrowed 64-bit hex strings via storedU64Hex and computedU64Hex', () => {
  // 0x123456789ABCDEF1 exceeds Number.MAX_SAFE_INTEGER (2^53 - 1) and loses low bits as Number
  const rom = new Uint8Array(16);
  // First 8 bytes as LE u64: 0x123456789ABCDEF1
  const val = 0x123456789abcdef1n;
  for (let i = 0; i < 8; i++) {
    rom[i] = Number((val >> BigInt(i * 8)) & 0xffn);
  }
  // Store identical LE u64 at offset 8..16
  rom.set(rom.subarray(0, 8), 8);

  const spec64 = makeSpec({
    id: 'u64_precision',
    start_address: 0,
    end_address: 15,
    store_address: 8,
    data_bits: 64,
    sum_bits: 64,
    little_endian: true,
    calculation_method: 'Sum',
  });

  const outcome = verifyXdfChecksumTs(rom, spec64);
  assert.equal(outcome.ok, true);
  assert.equal(outcome.storedU64Hex, '0x123456789ABCDEF1');
  assert.equal(outcome.computedU64Hex, '0x123456789ABCDEF1');
});

test('repairXdfChecksumsTs converges nested checksums in two passes matching Rust', () => {
  const outer = makeSpec({
    id: 'outer',
    name: 'Outer (Region 1)',
    start_address: 0x00,
    end_address: 0x0f,
    store_address: 0x0e,
    data_bits: 8,
    sum_bits: 16,
    little_endian: false,
    calculation_method: 'SUM1.0',
  });
  const inner = makeSpec({
    id: 'inner',
    name: 'Inner (Region 1)',
    start_address: 0x00,
    end_address: 0x07,
    store_address: 0x06,
    data_bits: 8,
    sum_bits: 16,
    little_endian: false,
    calculation_method: 'SUM1.0',
  });
  const rom = new Uint8Array(16).fill(2);
  const { results } = repairXdfChecksumsTs(rom, [outer, inner]);
  assert.ok(results.every((r) => r.ok), 'both nested outer and inner checksums must pass after 2-pass repair');
});
