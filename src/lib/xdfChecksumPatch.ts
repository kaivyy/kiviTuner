/**
 * Pure TypeScript XDF <XDFCHECKSUM> and <XDFPATCH> engines for Browser-mode parity
 * matching crates/kivi-checksum/src/xdf_checksum.rs and crates/kivi-defs/src/patch.rs 1:1.
 */

import type { PatchEntryOp, SignatureMatchResult } from '../types/kivi.ts';

export interface XdfChecksumSpecInput {
  id: string;
  name: string;
  start_address: number;
  end_address: number;
  store_address: number;
  data_bits: number;
  sum_bits: number;
  little_endian: boolean;
  calculation_method: string;
  plugin_module_id?: string | null;
  filename?: string | null;
}

export interface XdfChecksumVerifyOutcome {
  id: string;
  name: string;
  start_address: number;
  end_address: number;
  store_address: number;
  stored: number;
  computed: number;
  stored_hex?: string;
  computed_hex?: string;
  storedU64Hex?: string;
  computedU64Hex?: string;
  width_bits: number;
  ok: boolean;
}

export interface PatchEntryInput {
  name: string;
  address: number;
  patch_data: number[];
  base_data: number[];
  op?: PatchEntryOp;
}

export interface PatchDefInput {
  id: string;
  name: string;
  category: string;
  description: string;
  entries: PatchEntryInput[];
  flags?: number;
  base_flags?: number;
  read_only?: boolean;
  vis_level?: number;
  is_default_signature?: boolean;
}

export type PatchStatus =
  | 'Original'
  | 'Applied'
  | { Conflict: { entry_index: number; address: number } }
  | { OutOfBounds: { entry_index: number; address: number } };

export type XdfCalcMethod =
  | 'Sum'
  | 'TwosComplement'
  | 'OnesComplement'
  | 'Xor'
  | 'Crc16Ccitt'
  | 'Crc16Arc'
  | 'Crc32Ieee';

export function parseXdfCalcMethod(raw: string): XdfCalcMethod {
  const s = raw.trim().toLowerCase();
  switch (s) {
    case '':
    case '0':
    case '0x0':
    case '0x00':
    case 'sum':
    case 'sum1.0':
      return 'Sum';
    case '1':
    case '0x1':
    case '0x01':
    case 'twos_complement':
    case 'twoscomplement':
    case '2s_complement':
    case 'twos':
    case 'twoscomp1.0':
      return 'TwosComplement';
    case '2':
    case '0x2':
    case '0x02':
    case 'ones_complement':
    case 'onescomplement':
    case '1s_complement':
    case 'ones':
    case 'onescomp1.0':
      return 'OnesComplement';
    case '3':
    case '0x3':
    case '0x03':
    case 'xor':
      return 'Xor';
    case '4':
    case '0x4':
    case '0x04':
    case 'crc16_ccitt':
    case 'crc16ccitt':
      return 'Crc16Ccitt';
    case '5':
    case '0x5':
    case '0x05':
    case 'crc16_arc':
    case 'crc16arc':
    case 'crc16':
      return 'Crc16Arc';
    case '6':
    case '0x6':
    case '0x06':
    case 'crc32':
    case 'crc32_ieee':
    case 'crc32ieee':
      return 'Crc32Ieee';
    default:
      throw new Error(`unsupported XDF calculation method '${raw}'`);
  }
}

const BUILTIN_PLUGIN_IDS = new Set([
  '{910a3cf2-fcbb-4cc0-b3f6-1f0d724e7607}',
  'builtin',
  'built-in',
  'sum1.0',
  'twoscomp1.0',
  'onescomp1.0',
]);

const BUILTIN_PLUGIN_FILENAMES = new Set([
  'checksumbuiltin',
  'checksumbuiltin.dll',
  'builtin',
]);

const FNV1A_64_OFFSET = 0xcbf29ce484222325n;
const FNV1A_64_PRIME = 0x100000001b3n;
const FNV1A_64_MASK = 0xffffffffffffffffn;
const LEGACY_BUILTIN_PLUGIN_FNV1A_64 = 0xc4e6be2a3e94b1c3n;
const TEXT_ENCODER = new TextEncoder();

function fnv1a64(input: string): bigint {
  let hash = FNV1A_64_OFFSET;
  const bytes = TEXT_ENCODER.encode(input);
  for (let i = 0; i < bytes.length; i++) {
    hash ^= BigInt(bytes[i]);
    hash = (hash * FNV1A_64_PRIME) & FNV1A_64_MASK;
  }
  return hash;
}

export function validateXdfChecksumPluginTs(
  pluginModuleId?: string | null,
  filename?: string | null
): void {
  const pid = pluginModuleId?.trim();
  if (pid && !BUILTIN_PLUGIN_IDS.has(pid.toLowerCase())) {
    throw new Error(
      `External XDF checksum plugin '${pid}' cannot execute without a registered kiviTuner engine; select an OEM engine in Checksums Workbench`
    );
  }
  const fname = filename?.trim();
  if (fname) {
    const lower = fname.toLowerCase();
    if (!BUILTIN_PLUGIN_FILENAMES.has(lower) && fnv1a64(lower) !== LEGACY_BUILTIN_PLUGIN_FNV1A_64) {
      throw new Error(
        `External XDF checksum plugin module '${fname}' cannot execute natively; choose an OEM engine in Checksums Workbench`
      );
    }
  }
}

function maskForBitsBig(bits: number): bigint {
  if (bits === 8) return 0xffn;
  if (bits === 16) return 0xffffn;
  if (bits === 32) return 0xffffffffn;
  if (bits === 64) return 0xffffffffffffffffn;
  throw new Error(`unsupported sum_bits ${bits}`);
}

function decodeWordChunkBig(
  chunk: Uint8Array,
  dataBytes: number,
  le: boolean
): bigint {
  const padded = new Uint8Array(dataBytes);
  if (le) {
    padded.set(chunk, 0);
    let val = 0n;
    for (let i = dataBytes - 1; i >= 0; i--) {
      val = (val << 8n) | BigInt(padded[i]);
    }
    return val;
  }
  padded.set(chunk, dataBytes - chunk.length);
  let val = 0n;
  for (let i = 0; i < dataBytes; i++) {
    val = (val << 8n) | BigInt(padded[i]);
  }
  return val;
}

function readWordBig(buf: Uint8Array, off: number, bits: number, le: boolean): bigint {
  const bytes = bits === 8 ? 1 : bits === 16 ? 2 : bits === 32 ? 4 : bits === 64 ? 8 : -1;
  if (bytes < 0) throw new Error(`unsupported XDF word width ${bits} bits`);
  if (off < 0 || off + bytes > buf.length) {
    throw new Error(`address 0x${off.toString(16).toUpperCase()} (${bytes} B) out of bounds for ROM length ${buf.length}`);
  }
  return decodeWordChunkBig(buf.subarray(off, off + bytes), bytes, le);
}

function writeWordBig(buf: Uint8Array, off: number, bits: number, le: boolean, value: bigint): void {
  const bytes = bits === 8 ? 1 : bits === 16 ? 2 : bits === 32 ? 4 : bits === 64 ? 8 : -1;
  if (bytes < 0) throw new Error(`unsupported XDF store width ${bits} bits`);
  if (off < 0 || off + bytes > buf.length) {
    throw new Error(`store address 0x${off.toString(16).toUpperCase()} out of bounds for ROM length ${buf.length}`);
  }
  const masked = value & maskForBitsBig(bits);
  for (let i = 0; i < bytes; i++) {
    const shift = BigInt((le ? i : bytes - 1 - i) * 8);
    buf[off + i] = Number((masked >> shift) & 0xffn);
  }
}

function crc16Ccitt(data: Uint8Array): number {
  let crc = 0xffff;
  for (let i = 0; i < data.length; i++) {
    crc ^= data[i] << 8;
    for (let bit = 0; bit < 8; bit++) {
      if ((crc & 0x8000) !== 0) {
        crc = ((crc << 1) ^ 0x1021) & 0xffff;
      } else {
        crc = (crc << 1) & 0xffff;
      }
    }
  }
  return crc;
}

function crc16Arc(data: Uint8Array): number {
  let crc = 0;
  for (let i = 0; i < data.length; i++) {
    crc ^= data[i];
    for (let bit = 0; bit < 8; bit++) {
      crc = (crc & 1) !== 0 ? (crc >>> 1) ^ 0xa001 : crc >>> 1;
    }
  }
  return crc & 0xffff;
}

const CRC32_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) {
      c = (c & 1) !== 0 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    }
    table[n] = c >>> 0;
  }
  return table;
})();

function crc32Ieee(data: Uint8Array): number {
  let crc = 0xffffffff;
  for (let i = 0; i < data.length; i++) {
    crc = CRC32_TABLE[(crc ^ data[i]) & 0xff] ^ (crc >>> 8);
  }
  return (crc ^ 0xffffffff) >>> 0;
}

export function computeXdfChecksumBigInt(rom: Uint8Array, spec: XdfChecksumSpecInput): bigint {
  validateXdfChecksumPluginTs(spec.plugin_module_id, spec.filename);
  if (spec.start_address > spec.end_address || spec.end_address >= rom.length || spec.start_address < 0) {
    throw new Error(
      `XDF checksum '${spec.name}' range 0x${spec.start_address.toString(16).toUpperCase()}..=0x${spec.end_address.toString(16).toUpperCase()} out of bounds for ${rom.length} B ROM`
    );
  }
  const method = parseXdfCalcMethod(spec.calculation_method);
  const sumMask = maskForBitsBig(spec.sum_bits);
  if (spec.data_bits !== 8 && spec.data_bits !== 16 && spec.data_bits !== 32 && spec.data_bits !== 64) {
    throw new Error(`unsupported data_bits ${spec.data_bits}`);
  }
  const dataBytes = spec.data_bits / 8;
  const storeBytes = spec.sum_bits / 8;
  const storeStart = spec.store_address;
  const storeEndExcl = storeStart + storeBytes;
  if (storeStart < 0 || storeEndExcl > rom.length) {
    throw new Error(
      `XDF checksum '${spec.name}' store address 0x${storeStart.toString(16).toUpperCase()} (${storeBytes} B) out of bounds for ${rom.length} B ROM`
    );
  }

  if (method === 'Crc16Ccitt' || method === 'Crc16Arc' || method === 'Crc32Ieee') {
    const filtered: number[] = [];
    for (let addr = spec.start_address; addr <= spec.end_address; addr++) {
      if (addr >= storeStart && addr < storeEndExcl) continue;
      filtered.push(rom[addr]);
    }
    const bytes = new Uint8Array(filtered);
    let crc = 0n;
    if (method === 'Crc16Ccitt') crc = BigInt(crc16Ccitt(bytes));
    else if (method === 'Crc16Arc') crc = BigInt(crc16Arc(bytes));
    else crc = BigInt(crc32Ieee(bytes));
    return crc & sumMask;
  }

  let acc = 0n;
  const chunkBuf = new Uint8Array(dataBytes);
  let addr = spec.start_address;
  while (addr <= spec.end_address) {
    const remaining = spec.end_address - addr + 1;
    const take = Math.min(dataBytes, remaining);
    let allStored = true;
    for (let k = 0; k < take; k++) {
      const byteAddr = addr + k;
      if (byteAddr >= storeStart && byteAddr < storeEndExcl) {
        chunkBuf[k] = 0;
      } else {
        chunkBuf[k] = rom[byteAddr];
        allStored = false;
      }
    }
    if (!allStored) {
      const word = decodeWordChunkBig(chunkBuf.subarray(0, take), dataBytes, spec.little_endian);
      if (method === 'Xor') {
        acc ^= word;
      } else {
        acc += word;
      }
    }
    addr += dataBytes;
  }

  const raw = acc & sumMask;
  if (method === 'TwosComplement') return (~raw + 1n) & sumMask;
  if (method === 'OnesComplement') return (~raw) & sumMask;
  return raw;
}

export function computeXdfChecksumTs(rom: Uint8Array, spec: XdfChecksumSpecInput): number {
  return Number(computeXdfChecksumBigInt(rom, spec));
}

export function verifyXdfChecksumTs(
  rom: Uint8Array,
  spec: XdfChecksumSpecInput
): XdfChecksumVerifyOutcome {
  const computedBig = computeXdfChecksumBigInt(rom, spec);
  const storedBig = readWordBig(rom, spec.store_address, spec.sum_bits, spec.little_endian);
  const hexWidth = spec.sum_bits / 4;
  return {
    id: spec.id,
    name: spec.name,
    start_address: spec.start_address,
    end_address: spec.end_address,
    store_address: spec.store_address,
    stored: Number(storedBig),
    computed: Number(computedBig),
    stored_hex: `0x${storedBig.toString(16).toUpperCase().padStart(hexWidth, '0')}`,
    computed_hex: `0x${computedBig.toString(16).toUpperCase().padStart(hexWidth, '0')}`,
    storedU64Hex: `0x${storedBig.toString(16).toUpperCase().padStart(16, '0')}`,
    computedU64Hex: `0x${computedBig.toString(16).toUpperCase().padStart(16, '0')}`,
    width_bits: spec.sum_bits,
    ok: storedBig === computedBig,
  };
}

export function repairXdfChecksumsTs(
  rom: Uint8Array,
  specs: XdfChecksumSpecInput[]
): { repaired: Uint8Array; results: XdfChecksumVerifyOutcome[] } {
  const out = new Uint8Array(rom);
  const passes = specs.length > 1 ? 2 : 1;
  for (let pass = 0; pass < passes; pass++) {
    for (const spec of specs) {
      const computed = computeXdfChecksumBigInt(out, spec);
      writeWordBig(out, spec.store_address, spec.sum_bits, spec.little_endian, computed);
    }
  }
  const results = specs.map((spec) => verifyXdfChecksumTs(out, spec));
  return { repaired: out, results };
}

function bytesEqualSlice(buf: Uint8Array, offset: number, expected: number[]): boolean {
  for (let i = 0; i < expected.length; i++) {
    if (buf[offset + i] !== expected[i]) return false;
  }
  return true;
}

function entryIsAppliedTs(
  rom: Uint8Array,
  address: number,
  patchData: number[],
  baseData: number[],
  op: PatchEntryOp = 'overwrite'
): boolean {
  if (patchData.length === 0 || address + patchData.length > rom.length) return false;
  const hasBase = baseData.length === patchData.length && !patchData.every((v, i) => v === baseData[i]);
  for (let i = 0; i < patchData.length; i++) {
    const cur = rom[address + i];
    const pat = patchData[i];
    const base = baseData[i] ?? 0;
    switch (op) {
      case 'overwrite':
        if (cur !== pat) return false;
        break;
      case 'lor':
        if (hasBase ? cur !== (base | pat) : (cur & pat) !== pat) return false;
        break;
      case 'land':
        if (hasBase ? cur !== (base & pat) : (cur & ~pat) !== 0) return false;
        break;
      case 'lxor':
        if (!hasBase || cur !== (base ^ pat)) return false;
        break;
      case 'lclr':
        if (hasBase ? cur !== (base & ~pat) : (cur & pat) !== 0) return false;
        break;
    }
  }
  return true;
}

export function inspectPatchStatusTs(rom: Uint8Array, patch: PatchDefInput): PatchStatus {
  if (patch.entries.length === 0) return 'Original';
  for (let idx = 0; idx < patch.entries.length; idx++) {
    const entry = patch.entries[idx];
    if (
      entry.address < 0 ||
      entry.address + entry.patch_data.length > rom.length ||
      entry.address + entry.base_data.length > rom.length
    ) {
      return { OutOfBounds: { entry_index: idx, address: entry.address } };
    }
  }
  const allApplied = patch.entries.every(
    (e) =>
      e.patch_data.length > 0 &&
      entryIsAppliedTs(rom, e.address, e.patch_data, e.base_data, e.op ?? 'overwrite')
  );
  if (allApplied) return 'Applied';

  for (let idx = 0; idx < patch.entries.length; idx++) {
    const entry = patch.entries[idx];
    if (entry.base_data.length > 0 && !bytesEqualSlice(rom, entry.address, entry.base_data)) {
      return { Conflict: { entry_index: idx, address: entry.address } };
    }
  }
  return 'Original';
}

export function applyPatchSafeTs(rom: Uint8Array, patch: PatchDefInput, revert: boolean): Uint8Array {
  if (patch.read_only) {
    throw new Error(`Patch '${patch.name}' is marked Read-Only and cannot be applied or reverted`);
  }
  if (patch.entries.length === 0) {
    throw new Error(`Patch '${patch.name}' has no patch entries`);
  }
  const status = inspectPatchStatusTs(rom, patch);
  if (typeof status === 'object' && 'OutOfBounds' in status) {
    throw new Error(
      `Patch '${patch.name}' entry #${status.OutOfBounds.entry_index} at 0x${status.OutOfBounds.address.toString(16).toUpperCase()} exceeds ROM length 0x${rom.length.toString(16).toUpperCase()}`
    );
  }
  if (typeof status === 'object' && 'Conflict' in status) {
    throw new Error(
      `Patch '${patch.name}' entry #${status.Conflict.entry_index} at 0x${status.Conflict.address.toString(16).toUpperCase()} does not match expected stock or patched bytes`
    );
  }
  if (status === 'Applied' && !revert) return new Uint8Array(rom);
  if (status === 'Original' && revert) {
    if (patch.entries.some((e) => e.base_data.length === 0)) {
      throw new Error(`Patch '${patch.name}' cannot be reverted because stock base_data is missing`);
    }
    return new Uint8Array(rom);
  }

  const out = new Uint8Array(rom);
  if (revert) {
    for (let idx = 0; idx < patch.entries.length; idx++) {
      const entry = patch.entries[idx];
      if (entry.base_data.length === 0) {
        throw new Error(`Patch '${patch.name}' entry #${idx} has no stock base_data to revert`);
      }
      out.set(entry.base_data, entry.address);
    }
  } else {
    for (const entry of patch.entries) {
      const op = entry.op ?? 'overwrite';
      for (let i = 0; i < entry.patch_data.length; i++) {
        const idx = entry.address + i;
        const p = entry.patch_data[i] & 0xff;
        if (op === 'lor') out[idx] = (out[idx] | p) & 0xff;
        else if (op === 'land') out[idx] = (out[idx] & p) & 0xff;
        else if (op === 'lxor') out[idx] = (out[idx] ^ p) & 0xff;
        else if (op === 'lclr') out[idx] = (out[idx] & ~p) & 0xff;
        else out[idx] = p;
      }
    }
  }
  return out;
}

export function matchDefaultDefSignaturesTs(
  rom: Uint8Array,
  patches: PatchDefInput[]
): SignatureMatchResult {
  const sigPatches = patches.filter((p) => Boolean(p.is_default_signature) && p.entries.length > 0);
  if (sigPatches.length === 0) {
    return { has_signatures: false, matched: false, matched_patch_names: [] };
  }
  const matchedNames: string[] = [];
  for (const patch of sigPatches) {
    const ok = patch.entries.every(
      (e) =>
        e.patch_data.length > 0 &&
        e.address >= 0 &&
        e.address + e.patch_data.length <= rom.length &&
        bytesEqualSlice(rom, e.address, e.patch_data)
    );
    if (ok) matchedNames.push(patch.name);
  }
  return {
    has_signatures: true,
    matched: matchedNames.length > 0,
    matched_patch_names: matchedNames,
  };
}
