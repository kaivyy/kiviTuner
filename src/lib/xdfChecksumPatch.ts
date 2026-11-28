/**
 * Pure TypeScript XDF <XDFCHECKSUM> and <XDFPATCH> engines for Browser-mode parity
 * matching crates/kivi-checksum/src/xdf_checksum.rs and crates/kivi-defs/src/patch.rs 1:1.
 */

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
}

export interface XdfChecksumVerifyOutcome {
  id: string;
  name: string;
  start_address: number;
  end_address: number;
  store_address: number;
  stored: number;
  computed: number;
  width_bits: number;
  ok: boolean;
}

export interface PatchEntryInput {
  name: string;
  address: number;
  patch_data: number[];
  base_data: number[];
}

export interface PatchDefInput {
  id: string;
  name: string;
  category: string;
  description: string;
  entries: PatchEntryInput[];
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
      return 'Sum';
    case '1':
    case '0x1':
    case '0x01':
    case 'twos_complement':
    case 'twoscomplement':
    case '2s_complement':
    case 'twos':
      return 'TwosComplement';
    case '2':
    case '0x2':
    case '0x02':
    case 'ones_complement':
    case 'onescomplement':
    case '1s_complement':
    case 'ones':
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

function maskForBits(bits: number): number {
  if (bits === 8) return 0xff;
  if (bits === 16) return 0xffff;
  if (bits === 32) return 0xffffffff;
  throw new Error(`unsupported sum_bits ${bits}`);
}

function readWord(buf: Uint8Array, off: number, bits: number, le: boolean): number {
  const bytes = bits === 8 ? 1 : bits === 16 ? 2 : bits === 32 ? 4 : -1;
  if (bytes < 0) throw new Error(`unsupported XDF word width ${bits} bits`);
  if (off < 0 || off + bytes > buf.length) {
    throw new Error(`address 0x${off.toString(16).toUpperCase()} (${bytes} B) out of bounds for ROM length ${buf.length}`);
  }
  if (bits === 8) return buf[off];
  if (bits === 16) {
    return le ? buf[off] | (buf[off + 1] << 8) : (buf[off] << 8) | buf[off + 1];
  }
  return le
    ? ((buf[off] | (buf[off + 1] << 8) | (buf[off + 2] << 16) | (buf[off + 3] << 24)) >>> 0)
    : (((buf[off] << 24) | (buf[off + 1] << 16) | (buf[off + 2] << 8) | buf[off + 3]) >>> 0);
}

function writeWord(buf: Uint8Array, off: number, bits: number, le: boolean, value: number): void {
  const bytes = bits === 8 ? 1 : bits === 16 ? 2 : bits === 32 ? 4 : -1;
  if (bytes < 0) throw new Error(`unsupported XDF store width ${bits} bits`);
  if (off < 0 || off + bytes > buf.length) {
    throw new Error(`store address 0x${off.toString(16).toUpperCase()} out of bounds for ROM length ${buf.length}`);
  }
  const u = value >>> 0;
  if (bits === 8) {
    buf[off] = u & 0xff;
    return;
  }
  if (bits === 16) {
    const b0 = u & 0xff;
    const b1 = (u >>> 8) & 0xff;
    if (le) {
      buf[off] = b0;
      buf[off + 1] = b1;
    } else {
      buf[off] = b1;
      buf[off + 1] = b0;
    }
    return;
  }
  const b0 = u & 0xff;
  const b1 = (u >>> 8) & 0xff;
  const b2 = (u >>> 16) & 0xff;
  const b3 = (u >>> 24) & 0xff;
  if (le) {
    buf[off] = b0;
    buf[off + 1] = b1;
    buf[off + 2] = b2;
    buf[off + 3] = b3;
  } else {
    buf[off] = b3;
    buf[off + 1] = b2;
    buf[off + 2] = b1;
    buf[off + 3] = b0;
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

export function computeXdfChecksumTs(rom: Uint8Array, spec: XdfChecksumSpecInput): number {
  if (spec.start_address > spec.end_address || spec.end_address >= rom.length || spec.start_address < 0) {
    throw new Error(
      `XDF checksum '${spec.name}' range 0x${spec.start_address.toString(16).toUpperCase()}..=0x${spec.end_address.toString(16).toUpperCase()} out of bounds for ${rom.length} B ROM`
    );
  }
  const method = parseXdfCalcMethod(spec.calculation_method);
  const sumMask = maskForBits(spec.sum_bits);
  if (spec.data_bits !== 8 && spec.data_bits !== 16 && spec.data_bits !== 32) {
    throw new Error(`unsupported data_bits ${spec.data_bits}`);
  }
  const dataBytes = spec.data_bits / 8;
  const storeBytes = spec.sum_bits / 8;
  const storeStart = spec.store_address;
  const storeEndExcl = storeStart + storeBytes;

  if (method === 'Crc16Ccitt' || method === 'Crc16Arc' || method === 'Crc32Ieee') {
    const filtered: number[] = [];
    for (let addr = spec.start_address; addr <= spec.end_address; addr++) {
      if (addr >= storeStart && addr < storeEndExcl) continue;
      filtered.push(rom[addr]);
    }
    const bytes = new Uint8Array(filtered);
    if (method === 'Crc16Ccitt') return (crc16Ccitt(bytes) & sumMask) >>> 0;
    if (method === 'Crc16Arc') return (crc16Arc(bytes) & sumMask) >>> 0;
    return (crc32Ieee(bytes) & sumMask) >>> 0;
  }

  let acc = 0;
  for (let addr = spec.start_address; addr + dataBytes - 1 <= spec.end_address; addr += dataBytes) {
    if (addr + dataBytes > storeStart && addr < storeEndExcl) continue;
    const word = readWord(rom, addr, spec.data_bits, spec.little_endian);
    if (method === 'Xor') {
      acc = (acc ^ word) >>> 0;
    } else {
      acc = (acc + word) >>> 0;
    }
  }
  const raw = (acc & sumMask) >>> 0;
  if (method === 'TwosComplement') return ((~raw + 1) & sumMask) >>> 0;
  if (method === 'OnesComplement') return (~raw & sumMask) >>> 0;
  return raw;
}

export function verifyXdfChecksumTs(
  rom: Uint8Array,
  spec: XdfChecksumSpecInput
): XdfChecksumVerifyOutcome {
  const computed = computeXdfChecksumTs(rom, spec);
  const stored = readWord(rom, spec.store_address, spec.sum_bits, spec.little_endian);
  return {
    id: spec.id,
    name: spec.name,
    start_address: spec.start_address,
    end_address: spec.end_address,
    store_address: spec.store_address,
    stored,
    computed,
    width_bits: spec.sum_bits,
    ok: stored === computed,
  };
}

export function repairXdfChecksumsTs(
  rom: Uint8Array,
  specs: XdfChecksumSpecInput[]
): { repaired: Uint8Array; results: XdfChecksumVerifyOutcome[] } {
  const out = new Uint8Array(rom);
  for (const spec of specs) {
    const computed = computeXdfChecksumTs(out, spec);
    writeWord(out, spec.store_address, spec.sum_bits, spec.little_endian, computed);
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
    (e) => e.patch_data.length > 0 && bytesEqualSlice(rom, e.address, e.patch_data)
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
      out.set(entry.patch_data, entry.address);
    }
  }
  return out;
}
