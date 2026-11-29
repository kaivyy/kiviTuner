import type { DType, MapDef } from '../../types/kivi.ts';

export interface BitFlagItem {
  bit: number;
  mask: number;
  maskHex: string;
  enabled: boolean;
}

export interface RawValueFormats {
  hex: string;
  dec: string;
  bin: string;
}

/**
 * Returns `true` when `mapDef` represents a 1x1 Scalar or Bitmask Flag parameter rather than a 1D curve or 2D calibration table.
 */
export function isScalarOrFlagMap(mapDef: MapDef | null | undefined): boolean {
  return Boolean(mapDef && mapDef.rows === 1 && mapDef.cols === 1);
}

/**
 * Returns `true` when a 1x1 parameter is configured as a bitmask switch/flag.
 */
export function isBitmaskFlagMap(mapDef: MapDef | null | undefined): boolean {
  if (!isScalarOrFlagMap(mapDef) || !mapDef) return false;
  if (mapDef.kind === 'flag' || (mapDef.bit_mask !== null && mapDef.bit_mask !== undefined)) {
    return true;
  }
  const unit = (mapDef.scaling.unit || '').toLowerCase();
  const cat = (mapDef.category || '').toLowerCase();
  const eq = (mapDef.scaling.equation || '').toLowerCase();
  return (
    unit.includes('bitmask') ||
    unit.includes('flag') ||
    cat.includes('flag') ||
    cat.includes('switch') ||
    eq.includes('&')
  );
}

/** Returns integer bit width (`8`, `16`, or `32`) for `dtype`. */
export function dtypeBitWidth(dtype: DType): 8 | 16 | 32 {
  if (dtype === 'u8' || dtype === 'i8') return 8;
  if (dtype === 'u16' || dtype === 'i16') return 16;
  return 32;
}

/**
 * Decodes an integer scalar into MSB-first bit entries (`Bit N..0`) for 8-, 16-, or 32-bit bitmasks.
 */
export function decodeBitmask(value: number, bitWidth: 8 | 16 | 32 = 8): BitFlagItem[] {
  const intBig = BigInt.asUintN(bitWidth, BigInt(Number.isFinite(value) ? Math.trunc(value) : 0));
  const hexPad = bitWidth / 4;
  const items: BitFlagItem[] = [];
  for (let bit = bitWidth - 1; bit >= 0; bit--) {
    const bitMask = 1n << BigInt(bit);
    const numMask = Number(bitMask);
    items.push({
      bit,
      mask: numMask,
      maskHex: `0x${numMask.toString(16).toUpperCase().padStart(hexPad, '0')}`,
      enabled: (intBig & bitMask) !== 0n,
    });
  }
  return items;
}

/** Toggles bit `bitIndex` on `value` within an unsigned 8-, 16-, or 32-bit bitmask. */
export function toggleBitValue(value: number, bitIndex: number, bitWidth: 8 | 16 | 32 = 8): number {
  const baseBig = BigInt.asUintN(bitWidth, BigInt(Number.isFinite(value) ? Math.trunc(value) : 0));
  if (!Number.isInteger(bitIndex) || bitIndex < 0 || bitIndex >= bitWidth) {
    return Number(baseBig);
  }
  return Number(BigInt.asUintN(bitWidth, baseBig ^ (1n << BigInt(bitIndex))));
}

/** Toggles a multi-bit or single-bit mask on `value` preserving all outside bits. */
export function toggleMaskBits(value: number, mask: number, bitWidth: 8 | 16 | 32 = 8): number {
  const baseBig = BigInt.asUintN(bitWidth, BigInt(Number.isFinite(value) ? Math.trunc(value) : 0));
  const maskBig = BigInt.asUintN(bitWidth, BigInt(Math.trunc(mask) >>> 0));
  if (maskBig === 0n) return Number(baseBig);
  const allSet = (baseBig & maskBig) === maskBig;
  const nextBig = allSet ? baseBig & ~maskBig : baseBig | maskBig;
  return Number(BigInt.asUintN(bitWidth, nextBig));
}

/**
 * Parses a numeric scalar or lookup entry value supporting decimal floats and `0x`/`-0x` hex literals.
 */
export function parseFlexibleNumericInput(raw: string): number | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  if (/^-?0x[0-9a-f]+$/i.test(trimmed)) {
    const neg = trimmed.startsWith('-');
    const hex = trimmed.replace(/^-?0x/i, '');
    const mag = Number.parseInt(hex, 16);
    if (!Number.isFinite(mag)) return null;
    return neg ? -mag : mag;
  }
  const n = Number(trimmed);
  return Number.isFinite(n) ? n : null;
}

/**
 * Returns whether manual scalar/flag bitmask buttons may mutate the ROM parameter.
 * When `disableArbitraryInput` (`0x04`) is paired with a `VALUELOOKUP` table, direct
 * unvalidated bit toggling is locked to prevent non-enumerated values.
 */
export function canMutateScalarOrFlagBits(options: {
  readOnly: boolean;
  disableArbitraryInput: boolean;
  hasLookup: boolean;
}): boolean {
  if (options.readOnly) return false;
  if (options.disableArbitraryInput && options.hasLookup) return false;
  return true;
}

/** Formats a numeric value across synchronized Hex, Decimal, and Binary representations. */
export function formatRawRepresentations(value: number, dtype: DType): RawValueFormats {
  if (!Number.isFinite(value)) {
    return { hex: '--', dec: '--', bin: '--' };
  }
  const bits = dtypeBitWidth(dtype);
  const hexDigits = bits / 4;
  if (dtype === 'f32') {
    const buf = new ArrayBuffer(4);
    const dv = new DataView(buf);
    dv.setFloat32(0, value, false);
    const u32 = dv.getUint32(0, false);
    return {
      hex: `0x${u32.toString(16).toUpperCase().padStart(8, '0')}`,
      dec: value.toFixed(4),
      bin: u32.toString(2).padStart(32, '0'),
    };
  }
  const unsigned = BigInt.asUintN(bits, BigInt(Math.trunc(value)));
  return {
    hex: `0x${unsigned.toString(16).toUpperCase().padStart(hexDigits, '0')}`,
    dec: String(Math.round(value)),
    bin: unsigned.toString(2).padStart(bits === 32 ? 16 : bits, '0'),
  };
}
