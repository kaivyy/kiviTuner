import type { AxisDef, AxisProvenance, MapDef, DType, Endian } from '../types/kivi.ts';
import {
  dtypeNumericBounds,
  evalEquation,
  invertEquation,
  invertEquationStrict,
  tryEvalEquation,
  type EquationContext,
} from './equationEval.ts';
import { resampleMatrixAlongAxis } from './interpolation.ts';
import { effectiveAxisProvenance } from './xdf/xdfHelpers.ts';

export function dtypeByteSize(dtype: DType): number {
  if (dtype === 'u16' || dtype === 'i16') return 2;
  if (dtype === 'u32' || dtype === 'i32' || dtype === 'f32') return 4;
  return 1;
}

/** Strict element byte width validation returning `null` for unsupported runtime dtypes. */
export function checkedDtypeByteSize(dtype: DType): 1 | 2 | 4 | null {
  if (dtype === 'u8' || dtype === 'i8') return 1;
  if (dtype === 'u16' || dtype === 'i16') return 2;
  if (dtype === 'u32' || dtype === 'i32' || dtype === 'f32') return 4;
  return null;
}

/**
 * Reads a typed raw value from ROM buffer at specified byte offset.
 */
export function readRawValue(
  rom: Uint8Array,
  offset: number,
  dtype: DType = 'u8',
  endian: Endian = 'little'
): number {
  if (offset < 0 || offset >= rom.length) return 0;
  const le = endian === 'little';
  if (dtype === 'u8') {
    return rom[offset];
  }
  if (dtype === 'i8') {
    const u = rom[offset];
    return u >= 128 ? u - 256 : u;
  }
  if (dtype === 'u16') {
    if (offset + 1 >= rom.length) return rom[offset];
    return le ? rom[offset] | (rom[offset + 1] << 8) : (rom[offset] << 8) | rom[offset + 1];
  }
  if (dtype === 'i16') {
    if (offset + 1 >= rom.length) return rom[offset];
    const u = le ? rom[offset] | (rom[offset + 1] << 8) : (rom[offset] << 8) | rom[offset + 1];
    return u >= 32768 ? u - 65536 : u;
  }
  if (offset + 3 < rom.length) {
    const view = new DataView(rom.buffer, rom.byteOffset + offset, 4);
    if (dtype === 'u32') return view.getUint32(0, le);
    if (dtype === 'i32') return view.getInt32(0, le);
    if (dtype === 'f32') {
      const f = view.getFloat32(0, le);
      return Number.isFinite(f) ? f : 0;
    }
  }
  return rom[offset];
}

/**
 * Writes a typed raw value into ROM buffer at specified byte offset.
 */
export function writeRawValue(
  rom: Uint8Array,
  offset: number,
  value: number,
  dtype: DType = 'u8',
  endian: Endian = 'little'
): void {
  if (offset < 0 || offset >= rom.length || !Number.isFinite(value)) return;
  const le = endian === 'little';
  if (dtype === 'u8') {
    rom[offset] = Math.max(0, Math.min(255, Math.round(value))) & 0xff;
  } else if (dtype === 'i8') {
    const val = Math.max(-128, Math.min(127, Math.round(value)));
    rom[offset] = (val < 0 ? val + 256 : val) & 0xff;
  } else if (dtype === 'u16') {
    if (offset + 1 >= rom.length) return;
    const clamped = Math.max(0, Math.min(65535, Math.round(value)));
    if (le) {
      rom[offset] = clamped & 0xff;
      rom[offset + 1] = (clamped >> 8) & 0xff;
    } else {
      rom[offset] = (clamped >> 8) & 0xff;
      rom[offset + 1] = clamped & 0xff;
    }
  } else if (dtype === 'i16') {
    if (offset + 1 >= rom.length) return;
    const clampedInt = Math.max(-32768, Math.min(32767, Math.round(value)));
    const clamped = clampedInt < 0 ? clampedInt + 65536 : clampedInt;
    if (le) {
      rom[offset] = clamped & 0xff;
      rom[offset + 1] = (clamped >> 8) & 0xff;
    } else {
      rom[offset] = (clamped >> 8) & 0xff;
      rom[offset + 1] = clamped & 0xff;
    }
  } else if (offset + 3 < rom.length) {
    const view = new DataView(rom.buffer, rom.byteOffset + offset, 4);
    if (dtype === 'u32') {
      view.setUint32(0, Math.max(0, Math.min(0xffffffff, Math.round(value))), le);
    } else if (dtype === 'i32') {
      view.setInt32(0, Math.max(-2147483648, Math.min(2147483647, Math.round(value))), le);
    } else if (dtype === 'f32') {
      view.setFloat32(0, value, le);
    }
  }
}

/**
 * Evaluates calibration equation from raw value to engineering unit (e.g. X * 0.5 - 40, 1875000 / X).
 */
export function evaluateScaling(raw: number, equation?: string): number {
  if (!equation) return raw;
  const v = tryEvalEquation(equation, raw);
  return v !== null && Number.isFinite(v) ? v : raw;
}

/**
 * Evaluates a calibration equation strictly, returning either the finite
 * engineering-unit result or an explicit conversion error description.
 */
export function evaluateScalingChecked(
  raw: number,
  equation?: string,
  ctx?: EquationContext
): { ok: true; value: number } | { ok: false; error: string } {
  const eq = equation?.trim() ?? '';
  if (!eq || eq === 'X' || eq === 'x' || eq === '[X]' || eq === '[x]') {
    return Number.isFinite(raw) ? { ok: true, value: raw } : { ok: false, error: 'Non-finite raw value' };
  }
  try {
    const val = evalEquation(eq, raw, ctx);
    if (!Number.isFinite(val)) {
      return { ok: false, error: `Non-finite result from "${eq}" (raw=${raw})` };
    }
    return { ok: true, value: val };
  } catch (err) {
    return { ok: false, error: err instanceof Error ? err.message : String(err) };
  }
}

/**
 * Inverts engineering unit back into raw value for writing to ROM.
 */
export function invertScaling(
  val: number,
  equation?: string,
  preserveFloat = false,
  dtype?: DType
): number {
  if (dtype) {
    return invertEquation(equation ?? 'X', val, dtype);
  }
  const solved = invertEquation(equation ?? 'X', val, preserveFloat ? 'f32' : undefined);
  return preserveFloat ? solved : Math.round(solved);
}

export function isAxisRomWithinBounds(
  axis: AxisDef | null | undefined,
  romLength: number
): boolean {
  if (!axis || axis.length <= 0 || axis.address <= 0 || romLength <= 0) {
    return false;
  }
  for (let i = 0; i < axis.length; i++) {
    if (checkedAxisElementByteOffset(axis, i, romLength) === null) return false;
  }
  return true;
}

export function isAxisRomEditable(axis: AxisDef | null | undefined, romLength?: number): boolean {
  if (
    !axis ||
    axis.length <= 0 ||
    axis.address <= 0 ||
    axis.read_only ||
    axis.provenance_unverified ||
    axis.conversion_error ||
    (axis.state_reason && axis.state_reason.trim().length > 0)
  ) {
    return false;
  }
  if (effectiveAxisProvenance(axis) !== 'rom_backed') return false;
  if (romLength !== undefined && !isAxisRomWithinBounds(axis, romLength)) {
    return false;
  }
  return true;
}

export function readAxisValuesFromRom(rom: Uint8Array, axis: AxisDef): number[] {
  if (!axis || axis.length <= 0) {
    throw new Error('Cannot read ROM axis with invalid length');
  }
  if (axis.address <= 0) {
    throw new Error('Cannot read axis at ROM offset 0x00 (offset-zero ROM access blocked)');
  }
  const provenance = effectiveAxisProvenance(axis);
  if (provenance !== 'rom_backed') {
    throw new Error(`Cannot read ${provenance} axis from ROM (only rom_backed axes are readable)`);
  }
  const out: number[] = [];
  const eq = axis.scaling?.equation ?? 'X';
  const dec = axis.scaling?.decimals;
  for (let i = 0; i < axis.length; i++) {
    const off = checkedAxisElementByteOffset(axis, i, rom.length);
    if (off === null) {
      throw new Error(`Axis point ${i} exceeds ROM bounds (${rom.length} B) or has invalid stride`);
    }
    const raw = readRawValue(rom, off, axis.dtype, axis.endian);
    const scaled = evaluateScalingChecked(raw, eq);
    if (!scaled.ok) {
      throw new Error(`Axis breakpoint[${i}] scaling '${eq}' failed: ${scaled.error}`);
    }
    out.push(dec !== undefined ? Number(scaled.value.toFixed(dec)) : scaled.value);
  }
  return out;
}

/**
 * Directly writes ROM-backed axis breakpoints (`x` or `y`) and optionally resamples Z matrix
 * values along that axis before writing them back to a new ROM copy.
 */
export function writeAxisAndResampleToRom(
  rom: Uint8Array,
  map: MapDef,
  axisKind: 'x' | 'y',
  newBreakpoints: number[],
  resampleZ: boolean,
  allMaps?: MapDef[]
): Uint8Array {
  const axis = axisKind === 'x' ? map.x_axis : map.y_axis;
  if (!axis || axis.address <= 0 || !isAxisRomEditable(axis, rom.length)) {
    throw new Error(`${axisKind.toUpperCase()} axis on '${map.name}' is not ROM-backed`);
  }
  if (newBreakpoints.length !== axis.length) {
    throw new Error(`Expected ${axis.length} breakpoints, got ${newBreakpoints.length}`);
  }
  if (!newBreakpoints.every((v) => Number.isFinite(v))) {
    throw new Error('Axis breakpoints must be finite numbers');
  }

  const axisBytes = checkedDtypeByteSize(axis.dtype);
  if (axisBytes === null) {
    throw new Error(`Invalid axis dtype '${String(axis.dtype)}' on '${map.name}'`);
  }
  const axisRanges: Array<[number, number]> = [];
  for (let i = 0; i < axis.length; i++) {
    const off = checkedAxisElementByteOffset(axis, i, rom.length);
    if (off === null) {
      throw new Error(`Axis point ${i} exceeds ROM bounds (${rom.length} B) or has invalid stride`);
    }
    axisRanges.push([off, off + axisBytes]);
  }

  let resampledZ: number[][] | null = null;
  if (resampleZ) {
    if (newBreakpoints.length >= 2) {
      let strictlyAsc = true;
      let strictlyDesc = true;
      for (let i = 1; i < newBreakpoints.length; i++) {
        if (!(newBreakpoints[i] > newBreakpoints[i - 1])) strictlyAsc = false;
        if (!(newBreakpoints[i] < newBreakpoints[i - 1])) strictlyDesc = false;
      }
      if (!strictlyAsc && !strictlyDesc) {
        throw new Error('New axis breakpoints must be strictly monotonic when resampling Z values');
      }
    }
    if (axisKind === 'x' && map.cols !== axis.length) {
      throw new Error(`Cannot resample Z along X: map cols ${map.cols} != axis length ${axis.length}`);
    }
    if (axisKind === 'y' && map.rows !== axis.length) {
      throw new Error(`Cannot resample Z along Y: map rows ${map.rows} != axis length ${axis.length}`);
    }
    const zBytes = checkedDtypeByteSize(map.dtype);
    if (zBytes === null) {
      throw new Error(`Invalid map dtype '${String(map.dtype)}' on '${map.name}'`);
    }
    const zRanges: Array<[number, number]> = [];
    for (let r = 0; r < map.rows; r++) {
      for (let c = 0; c < map.cols; c++) {
        const off = checkedCellByteOffset(map, r, c, rom.length);
        if (off === null) {
          throw new Error(
            `Cell (${r},${c}) resolves outside ROM bounds (${rom.length} B) or has invalid stride`
          );
        }
        zRanges.push([off, off + zBytes]);
      }
    }
    const overlaps = axisRanges.some(([aStart, aEnd]) =>
      zRanges.some(([zStart, zEnd]) => aStart < zEnd && zStart < aEnd)
    );
    if (overlaps) {
      throw new Error(
        'Axis write byte range overlaps Z table byte range; refusing overlapping axis/Z resample'
      );
    }

    const oldBreakpoints = readAxisValuesFromRom(rom, axis);
    const curZStatus = extractMatrixWithStatusFromRom(rom, map, allMaps);
    if (curZStatus.conversionError) {
      throw new Error(
        `Cannot resample Z table '${map.name}' while engineering conversion fails: ${curZStatus.conversionError}`
      );
    }
    const curZ = curZStatus.matrix;
    resampledZ = resampleMatrixAlongAxis(
      curZ,
      axisKind,
      oldBreakpoints,
      newBreakpoints,
      map.scaling.decimals
    );
  }

  const nextRom = new Uint8Array(rom);
  const preserveAxisFloat = axis.dtype === 'f32';
  for (let i = 0; i < axis.length; i++) {
    const off = axisRanges[i][0];
    const raw = invertScaling(
      newBreakpoints[i],
      axis.scaling?.equation,
      preserveAxisFloat,
      axis.dtype
    );
    writeRawValue(nextRom, off, raw, axis.dtype, axis.endian);
  }

  if (resampledZ) {
    const edits: Array<{ row: number; col: number; value: number }> = [];
    for (let r = 0; r < resampledZ.length; r++) {
      for (let c = 0; c < resampledZ[r].length; c++) {
        edits.push({ row: r, col: c, value: resampledZ[r][c] });
      }
    }
    return writeCellsToRom(nextRom, map, edits, allMaps);
  }
  return nextRom;
}

/**
 * Computes byte offset of cell `(row, col)` inside `map`, matching Rust `kivi_defs::model::cell_byte_offset`.
 * Supports packed tables, XDF major/minor strides, negative 1D strides, and column-major layout.
 */
export function cellByteOffset(map: MapDef, row: number, col: number, bytesPerElem: number): number {
  const elem = Math.max(bytesPerElem, 1) * 8;
  const maj = map.major_stride_bits ?? 0;
  const min = map.minor_stride_bits ?? 0;

  if (map.rows <= 1 || map.cols <= 1) {
    const len = Math.max(map.rows, map.cols, 1);
    const idx = map.rows <= 1 ? col : row;
    const step = maj !== 0 ? maj : min !== 0 ? min : elem;
    const bitOff = step < 0 ? Math.max(len - 1 - idx, 0) * Math.abs(step) : idx * step;
    return Math.floor((map.address * 8 + bitOff) / 8);
  }

  const colMajor = Boolean(map.column_major);
  const majorLen = colMajor ? map.rows : map.cols;
  const majorIdx = colMajor ? row : col;
  const minorIdx = colMajor ? col : row;

  let cellStep: number;
  let linePitch: number;
  if ((maj === 0 && min === 0) || (maj === elem && min === 0)) {
    cellStep = elem;
    linePitch = majorLen * elem;
  } else if (maj === 0 && min > 0) {
    if (min === elem) {
      cellStep = elem;
      linePitch = majorLen * elem;
    } else {
      cellStep = elem;
      linePitch = (majorLen - 1) * elem + min;
    }
  } else if (maj > 0 && min === 0) {
    if (maj >= majorLen * elem) {
      cellStep = elem;
      linePitch = maj;
    } else {
      cellStep = maj;
      linePitch = majorLen * maj;
    }
  } else if (maj > 0 && min > 0) {
    if (maj >= majorLen * min) {
      cellStep = min;
      linePitch = maj;
    } else {
      const gap = min > elem ? min - elem : 0;
      cellStep = maj;
      linePitch = (majorLen - 1) * maj + elem + gap;
    }
  } else {
    cellStep = min === 0 ? elem : min;
    linePitch = maj === 0 ? majorLen * elem : maj;
  }

  return Math.floor((map.address * 8 + minorIdx * linePitch + majorIdx * cellStep) / 8);
}

function rawAxisBitOffset(axis: AxisDef, idx: number): number {
  const elem = Math.max(dtypeByteSize(axis.dtype), 1) * 8;
  const maj = axis.major_stride_bits ?? 0;
  const min = axis.minor_stride_bits ?? 0;
  const step = maj !== 0 ? maj : min !== 0 ? min : elem;
  const bitOff = step < 0 ? (axis.length - 1 - idx) * Math.abs(step) : idx * step;
  return axis.address * 8 + bitOff;
}

/**
 * Computes byte offset of element `idx` inside a 1D ROM-embedded `AxisDef` (supports negative strides).
 */
export function axisElementByteOffset(axis: AxisDef, idx: number): number {
  const totalBits = rawAxisBitOffset(axis, idx);
  return Math.max(0, Math.floor(totalBits / 8));
}

/**
 * Checked axis element byte offset within `0..romLength`, returning `null` on invalid index,
 * negative bit offset, integer overflow, or out-of-bounds read/write instead of clamping to `0`.
 */
export function checkedAxisElementByteOffset(
  axis: AxisDef,
  idx: number,
  romLength: number
): number | null {
  if (!Number.isInteger(idx) || axis.length <= 0 || idx < 0 || idx >= axis.length) {
    return null;
  }
  const elemBytes = Math.max(dtypeByteSize(axis.dtype), 1);
  const totalBits = rawAxisBitOffset(axis, idx);
  if (!Number.isSafeInteger(totalBits) || totalBits < 0) {
    return null;
  }
  const byteOff = Math.floor(totalBits / 8);
  if (!Number.isSafeInteger(byteOff) || byteOff < 0 || byteOff + elemBytes > romLength) {
    return null;
  }
  return byteOff;
}

/**
 * Checked cell byte offset within `0..romLength`, returning `null` on invalid coordinates,
 * invalid dtype width, negative bit offset, integer overflow, or out-of-bounds read/write instead of clamping to `0`.
 */
export function checkedCellByteOffset(
  map: MapDef,
  row: number,
  col: number,
  romLength: number
): number | null {
  const elemBytes = checkedDtypeByteSize(map.dtype);
  if (
    elemBytes === null ||
    !Number.isSafeInteger(romLength) ||
    romLength < 0 ||
    !Number.isSafeInteger(map.address) ||
    map.address < 0 ||
    !Number.isSafeInteger(map.rows) ||
    map.rows <= 0 ||
    !Number.isSafeInteger(map.cols) ||
    map.cols <= 0 ||
    !Number.isInteger(row) ||
    !Number.isInteger(col) ||
    row < 0 ||
    col < 0 ||
    row >= map.rows ||
    col >= map.cols
  ) {
    return null;
  }
  const rawMaj = map.major_stride_bits ?? 0;
  const rawMin = map.minor_stride_bits ?? 0;
  if (!Number.isSafeInteger(rawMaj) || !Number.isSafeInteger(rawMin)) {
    return null;
  }

  const elem = BigInt(elemBytes) * 8n;
  const maj = BigInt(rawMaj);
  const min = BigInt(rawMin);
  const baseBits = BigInt(map.address) * 8n;
  const rowsB = BigInt(map.rows);
  const colsB = BigInt(map.cols);
  const rowB = BigInt(row);
  const colB = BigInt(col);

  let totalBits: bigint;
  if (rowsB <= 1n || colsB <= 1n) {
    const len = rowsB > colsB ? rowsB : colsB;
    const idx = rowsB <= 1n ? colB : rowB;
    const step = maj !== 0n ? maj : min !== 0n ? min : elem;
    const bitOff =
      step < 0n
        ? ((len - 1n - idx) > 0n ? len - 1n - idx : 0n) * (-step)
        : idx * step;
    totalBits = baseBits + bitOff;
  } else {
    const colMajor = Boolean(map.column_major);
    const majorLen = colMajor ? rowsB : colsB;
    const majorIdx = colMajor ? rowB : colB;
    const minorIdx = colMajor ? colB : rowB;

    let cellStep: bigint;
    let linePitch: bigint;
    if ((maj === 0n && min === 0n) || (maj === elem && min === 0n)) {
      cellStep = elem;
      linePitch = majorLen * elem;
    } else if (maj === 0n && min > 0n) {
      if (min === elem) {
        cellStep = elem;
        linePitch = majorLen * elem;
      } else {
        cellStep = elem;
        linePitch = (majorLen - 1n) * elem + min;
      }
    } else if (maj > 0n && min === 0n) {
      if (maj >= majorLen * elem) {
        cellStep = elem;
        linePitch = maj;
      } else {
        cellStep = maj;
        linePitch = majorLen * maj;
      }
    } else if (maj > 0n && min > 0n) {
      if (maj >= majorLen * min) {
        cellStep = min;
        linePitch = maj;
      } else {
        const gap = min > elem ? min - elem : 0n;
        cellStep = maj;
        linePitch = (majorLen - 1n) * maj + elem + gap;
      }
    } else {
      cellStep = min === 0n ? elem : min;
      linePitch = maj === 0n ? majorLen * elem : maj;
    }
    totalBits = baseBits + minorIdx * linePitch + majorIdx * cellStep;
  }

  if (totalBits < 0n) {
    return null;
  }
  const byteOffBig = totalBits / 8n;
  if (byteOffBig > BigInt(Number.MAX_SAFE_INTEGER)) {
    return null;
  }
  const byteOff = Number(byteOffBig);
  if (!Number.isSafeInteger(byteOff) || byteOff < 0 || byteOff + elemBytes > romLength) {
    return null;
  }
  return byteOff;
}

function resolveCellEquationTs(map: MapDef, r: number, c: number): string {
  const scoped = map.cell_equations;
  if (scoped && scoped.length > 0) {
    const exact = scoped.find((e) => e.row === r && e.col === c);
    if (exact) return exact.equation;
    const byRow = scoped.find((e) => e.row === r && (e.col === null || e.col === undefined));
    if (byRow) return byRow.equation;
    const byCol = scoped.find((e) => (e.row === null || e.row === undefined) && e.col === c);
    if (byCol) return byCol.equation;
  }
  return map.scaling.equation;
}

function varDTypeEndianTs(sizeBits = 8, flags = 0): { dtype: DType; endian: Endian } {
  const signed = (flags & 0x01) !== 0;
  const le = (flags & 0x02) !== 0;
  const isFloat = (flags & 0x10000) !== 0;
  const endian: Endian = le ? 'little' : 'big';
  let dtype: DType;
  if (isFloat && sizeBits === 32) dtype = 'f32';
  else if (sizeBits === 16) dtype = signed ? 'i16' : 'u16';
  else if (sizeBits === 32) dtype = signed ? 'i32' : 'u32';
  else dtype = signed ? 'i8' : 'u8';
  return { dtype, endian };
}

function resolveAddressMathVarsTs(map: MapDef, rom: Uint8Array): Record<string, number> {
  const vars: Record<string, number> = {};
  for (const v of map.math_vars ?? []) {
    if (v.kind === 'address' && v.address !== null && v.address !== undefined) {
      const { dtype, endian } = varDTypeEndianTs(v.size_bits ?? 8, v.flags ?? 0);
      const raw = readRawValue(rom, v.address, dtype, endian);
      if (Number.isFinite(raw)) vars[v.id.toUpperCase()] = raw;
    }
  }
  return vars;
}

function normalizeUidMatchKey(raw: string): string {
  const trimmed = raw.trim();
  if (/^0x[0-9a-f]+$/i.test(trimmed)) return `num:${Number.parseInt(trimmed, 16)}`;
  if (/^\d+$/.test(trimmed)) return `num:${Number.parseInt(trimmed, 10)}`;
  return `str:${trimmed.toLowerCase()}`;
}

function findLinkedMapTs(allMaps: MapDef[] | undefined, uidOrName: string): MapDef | null {
  if (!allMaps || allMaps.length === 0) return null;
  const key = normalizeUidMatchKey(uidOrName);
  const rawLower = uidOrName.trim().toLowerCase();
  for (const candidate of allMaps) {
    if (candidate.unique_id && normalizeUidMatchKey(candidate.unique_id) === key) return candidate;
    if (candidate.id.toLowerCase() === rawLower || candidate.name.toLowerCase() === rawLower) {
      return candidate;
    }
  }
  return null;
}

function makeRomReaderTs(rom: Uint8Array): (addr: number, sizeBits: number, lsbFirst: boolean, signed: boolean) => number | null {
  return (addr: number, sizeBits: number, lsbFirst: boolean, signed: boolean) => {
    const flags = (signed ? 0x01 : 0) | (lsbFirst ? 0x02 : 0);
    const { dtype, endian } = varDTypeEndianTs(sizeBits, flags);
    const byteLen = dtypeByteSize(dtype);
    if (addr < 0 || addr + byteLen > rom.length) return null;
    return readRawValue(rom, addr, dtype, endian);
  };
}

function buildCellEvalContextTs(
  rom: Uint8Array,
  map: MapDef,
  allMaps: MapDef[] | undefined,
  addrVars: Record<string, number>,
  r: number,
  c: number,
  cellAddress: number,
  depth = 0,
  baseOffset = 0
): EquationContext {
  const romReader = makeRomReaderTs(rom);
  const thatReader = (uidOrName: string, tr: number, tc: number, precalc: boolean, nextDepth: number): number | null => {
    if (nextDepth > 8) return null;
    const target = findLinkedMapTs(allMaps, uidOrName);
    if (!target) return null;
    const rr = target.rows <= 1 ? 0 : Math.min(Math.max(0, tr), target.rows - 1);
    const cc = target.cols <= 1 ? 0 : Math.min(Math.max(0, tc), target.cols - 1);
    const tBytes = dtypeByteSize(target.dtype);
    const tOff = cellByteOffset(target, rr, cc, tBytes);
    if (tOff < 0 || tOff + tBytes > rom.length) return null;
    const raw = readRawValue(rom, tOff, target.dtype, target.endian);
    if (precalc) return raw;
    const targetVars = resolveAddressMathVarsTs(target, rom);
    const targetCtx = buildCellEvalContextTs(
      rom,
      target,
      allMaps,
      targetVars,
      rr,
      cc,
      tOff,
      nextDepth,
      baseOffset
    );
    return tryEvalEquation(resolveCellEquationTs(target, rr, cc), raw, targetCtx);
  };

  let vars = addrVars;
  const linkVars = (map.math_vars ?? []).filter((v) => v.kind === 'link' && v.link_id);
  if (linkVars.length > 0 && depth < 8) {
    const merged: Record<string, number> = { ...addrVars };
    for (const v of linkVars) {
      if (!v.link_id) continue;
      const val = thatReader(v.link_id, r, c, false, depth + 1);
      if (val !== null && Number.isFinite(val)) {
        merged[v.id.toUpperCase()] = val;
      }
    }
    vars = merged;
  }

  const elemBytes = dtypeByteSize(map.dtype);
  const cellReader = (rr: number, cc: number, useRaw: boolean): number | null => {
    if (rr < 0 || rr >= map.rows || cc < 0 || cc >= map.cols) return null;
    const off = cellByteOffset(map, rr, cc, elemBytes);
    if (off < 0 || off + elemBytes > rom.length) return null;
    const raw = readRawValue(rom, off, map.dtype, map.endian);
    if (useRaw) return raw;
    const subCtx = buildCellEvalContextTs(
      rom,
      map,
      allMaps,
      addrVars,
      rr,
      cc,
      off,
      depth + 1,
      baseOffset
    );
    return tryEvalEquation(resolveCellEquationTs(map, rr, cc), raw, subCtx);
  };

  return {
    row: r,
    col: c,
    rows: map.rows,
    cols: map.cols,
    cellAddress,
    baseOffset,
    evalDepth: depth,
    vars,
    cellReader,
    romReader,
    thatReader,
  };
}

export interface MatrixExtractionStatusResult {
  matrix: number[][];
  engineeringMatrix: Array<Array<number | null>>;
  rawMatrix: number[][];
  failedCells: Array<[number, number]>;
  conversionError: string | null;
}

function extractMatrixInternal(
  rom: Uint8Array,
  map: MapDef,
  allMaps: MapDef[] | undefined
): MatrixExtractionStatusResult {
  const matrix: number[][] = [];
  const engineeringMatrix: Array<Array<number | null>> = [];
  const rawMatrix: number[][] = [];
  const failedCells: Array<[number, number]> = [];
  const decimals = map.scaling.decimals ?? 1;
  const addrVars = resolveAddressMathVarsTs(map, rom);
  const hasScopedOrVars =
    Boolean(map.cell_equations && map.cell_equations.length > 0) ||
    Boolean(map.math_vars && map.math_vars.length > 0) ||
    /THIS|THAT|ROW|COL|CELL|ADDRESS|INDEX/i.test(map.scaling.equation);
  let firstError: string | null = null;

  for (let r = 0; r < map.rows; r++) {
    const row: number[] = [];
    const engRow: Array<number | null> = [];
    const rawRow: number[] = [];
    for (let c = 0; c < map.cols; c++) {
      const offset = checkedCellByteOffset(map, r, c, rom.length);
      if (offset === null) {
        firstError ??= `Cell (${r},${c}) resolves outside ROM bounds (${rom.length} B) or has invalid stride`;
        row.push(0);
        engRow.push(null);
        rawRow.push(0);
        failedCells.push([r, c]);
        continue;
      }
      const raw = readRawValue(rom, offset, map.dtype, map.endian);
      rawRow.push(raw);
      const eq = resolveCellEquationTs(map, r, c);
      const scaledRes =
        hasScopedOrVars || /THIS|THAT|ROW|COL|CELL|ADDRESS|INDEX/i.test(eq)
          ? evaluateScalingChecked(
              raw,
              eq,
              buildCellEvalContextTs(rom, map, allMaps, addrVars, r, c, offset, 0)
            )
          : evaluateScalingChecked(raw, eq);
      if (scaledRes.ok && Number.isFinite(scaledRes.value)) {
        const rounded = Number(scaledRes.value.toFixed(decimals));
        row.push(rounded);
        engRow.push(rounded);
      } else {
        firstError ??= scaledRes.ok
          ? `Cell (${r},${c}): Scaling produced non-finite value`
          : `Cell (${r},${c}): ${scaledRes.error}`;
        row.push(0);
        engRow.push(null);
        failedCells.push([r, c]);
      }
    }
    matrix.push(row);
    engineeringMatrix.push(engRow);
    rawMatrix.push(rawRow);
  }
  return { matrix, engineeringMatrix, rawMatrix, failedCells, conversionError: firstError };
}

/**
 * Extracts a 2D matrix of numbers from ROM data for a given MapDef.
 */
export function extractMatrixFromRom(rom: Uint8Array, map: MapDef, allMaps?: MapDef[]): number[][] {
  return extractMatrixInternal(rom, map, allMaps).matrix;
}

/**
 * Extracts 2D raw and engineering matrices from ROM data alongside conversion/bounds status.
 * Failed cells record `null` in `engineeringMatrix` and `[r, c]` in `failedCells` without
 * copying raw bytes into engineering values, while preserving the complete `rawMatrix`.
 */
export function extractMatrixWithStatusFromRom(
  rom: Uint8Array,
  map: MapDef,
  allMaps?: MapDef[]
): MatrixExtractionStatusResult {
  return extractMatrixInternal(rom, map, allMaps);
}

/**
 * Writes back a modified 2D matrix into a new ROM buffer copy.
 */
export function writeMatrixToRom(
  rom: Uint8Array,
  map: MapDef,
  matrix: number[][],
  allMaps?: MapDef[]
): Uint8Array {
  if (matrix.length !== map.rows || matrix.some((row) => row.length !== map.cols)) {
    throw new Error(
      `Matrix dimensions (${matrix.length}x${matrix[0]?.length ?? 0}) do not match map '${map.name}' (${map.rows}x${map.cols})`
    );
  }
  const nextRom = new Uint8Array(rom);
  const addrVars = resolveAddressMathVarsTs(map, rom);

  for (let r = 0; r < map.rows; r++) {
    for (let c = 0; c < map.cols; c++) {
      if (!Number.isFinite(matrix[r][c])) {
        throw new Error(`Cell (${r},${c}) value must be finite`);
      }
      const offset = checkedCellByteOffset(map, r, c, nextRom.length);
      if (offset === null) {
        throw new Error(
          `Cell (${r},${c}) resolves outside ROM bounds (${nextRom.length} B) or has invalid stride`
        );
      }
      const eq = resolveCellEquationTs(map, r, c);
      const ctx = buildCellEvalContextTs(rom, map, allMaps, addrVars, r, c, offset, 0);
      const raw = invertEquationStrict(eq, matrix[r][c], map.dtype, ctx);
      writeRawValue(nextRom, offset, raw, map.dtype, map.endian);
    }
  }
  return nextRom;
}

/**
 * Extracts raw unscaled ROM integers / f32 values for each cell of `map`.
 */
export function extractRawMatrixFromRom(rom: Uint8Array, map: MapDef): number[][] {
  const matrix: number[][] = [];
  for (let r = 0; r < map.rows; r++) {
    const row: number[] = [];
    for (let c = 0; c < map.cols; c++) {
      const offset = checkedCellByteOffset(map, r, c, rom.length);
      if (offset === null) {
        throw new Error(
          `Cell (${r},${c}) resolves outside ROM bounds (${rom.length} B) or has invalid stride`
        );
      }
      row.push(readRawValue(rom, offset, map.dtype, map.endian));
    }
    matrix.push(row);
  }
  return matrix;
}

/**
 * Patches only the edited cells in `edits` (engineering units -> dtype raw), leaving all other bytes untouched.
 */
export function writeCellsToRom(
  rom: Uint8Array,
  map: MapDef,
  edits: Array<{ row: number; col: number; value: number }>,
  allMaps?: MapDef[]
): Uint8Array {
  const nextRom = new Uint8Array(rom);
  const addrVars = resolveAddressMathVarsTs(map, rom);

  for (const edit of edits) {
    if (
      !Number.isInteger(edit.row) ||
      !Number.isInteger(edit.col) ||
      edit.row < 0 ||
      edit.row >= map.rows ||
      edit.col < 0 ||
      edit.col >= map.cols
    ) {
      throw new Error(
        `Cell (${edit.row},${edit.col}) is outside map bounds (${map.rows}x${map.cols})`
      );
    }
    if (!Number.isFinite(edit.value)) {
      throw new Error(`Cell (${edit.row},${edit.col}) value must be finite`);
    }
    const offset = checkedCellByteOffset(map, edit.row, edit.col, rom.length);
    if (offset === null) {
      throw new Error(
        `Cell (${edit.row},${edit.col}) resolves outside ROM bounds (${rom.length} B) or has invalid stride`
      );
    }
    const eq = resolveCellEquationTs(map, edit.row, edit.col);
    const ctx = buildCellEvalContextTs(rom, map, allMaps, addrVars, edit.row, edit.col, offset, 0);
    const raw = invertEquationStrict(eq, edit.value, map.dtype, ctx);
    writeRawValue(nextRom, offset, raw, map.dtype, map.endian);
  }
  return nextRom;
}

/**
 * Patches only the edited cells in `edits` using direct raw ROM numeric values.
 */
export function writeRawCellsToRom(
  rom: Uint8Array,
  map: MapDef,
  edits: Array<{ row: number; col: number; value: number }>
): Uint8Array {
  const bounds = dtypeNumericBounds(map.dtype);
  const nextRom = new Uint8Array(rom);
  for (const edit of edits) {
    if (
      !Number.isInteger(edit.row) ||
      !Number.isInteger(edit.col) ||
      edit.row < 0 ||
      edit.row >= map.rows ||
      edit.col < 0 ||
      edit.col >= map.cols
    ) {
      throw new Error(
        `Cell (${edit.row},${edit.col}) is outside map bounds (${map.rows}x${map.cols})`
      );
    }
    if (!Number.isFinite(edit.value)) {
      throw new Error(`Cell (${edit.row},${edit.col}) raw value must be finite`);
    }
    const rawVal = bounds.isInteger ? Math.round(edit.value) : edit.value;
    if (!Number.isFinite(rawVal) || rawVal < bounds.min || rawVal > bounds.max) {
      throw new Error(
        `Cell (${edit.row},${edit.col}) raw value ${edit.value} is outside ${map.dtype} bounds [${bounds.min}, ${bounds.max}]`
      );
    }
    const offset = checkedCellByteOffset(map, edit.row, edit.col, rom.length);
    if (offset === null) {
      throw new Error(
        `Cell (${edit.row},${edit.col}) resolves outside ROM bounds (${rom.length} B) or has invalid stride`
      );
    }
    writeRawValue(nextRom, offset, rawVal, map.dtype, map.endian);
  }
  return nextRom;
}

/**
 * Maximum cell count permitted in a single map revert request, matching Rust
 * `MAX_REVERT_CELLS` (`patching.rs`), `MAX_TABLE_CELLS`, and `MAX_UI_MATRIX_CELLS`.
 */
export const MAX_REVERT_CELLS = 65_536;

/**
 * Restores exact stock raw bytes from `originalRom` into `rom` for requested cells
 * (or all cells when `cells` is null/undefined), validating the 65,536-cell contract and
 * every coordinate and offset atomically against `Math.min(rom.length, originalRom.length)`
 * before copying any byte.
 */
export function revertMapCellsBytes(
  rom: Uint8Array,
  originalRom: Uint8Array,
  map: MapDef,
  cells?: Array<[number, number]> | null
): Uint8Array {
  const elemBytes = checkedDtypeByteSize(map.dtype);
  if (elemBytes === null) {
    throw new Error(`Invalid element dtype "${String(map.dtype)}" for revert on map "${map.name}"`);
  }
  const romLen = Math.min(rom.length, originalRom.length);

  let coords: Array<[number, number]>;
  if (cells !== null && cells !== undefined) {
    if (cells.length === 0) {
      return new Uint8Array(rom);
    }
    if (cells.length > MAX_REVERT_CELLS) {
      throw new Error(
        `Revert cell count ${cells.length} exceeds maximum supported limit of ${MAX_REVERT_CELLS} cells`
      );
    }
    coords = cells;
  } else {
    if (
      !Number.isSafeInteger(map.rows) ||
      !Number.isSafeInteger(map.cols) ||
      map.rows < 0 ||
      map.cols < 0
    ) {
      throw new Error(
        `Invalid map dimensions (${map.rows}x${map.cols}) for revert on map "${map.name}"`
      );
    }
    if (map.rows === 0 || map.cols === 0) {
      return new Uint8Array(rom);
    }
    const totalCells = BigInt(map.rows) * BigInt(map.cols);
    if (totalCells > BigInt(MAX_REVERT_CELLS)) {
      throw new Error(
        `Map cell count ${totalCells} exceeds maximum supported revert limit of ${MAX_REVERT_CELLS} cells`
      );
    }
    coords = [];
    for (let r = 0; r < map.rows; r++) {
      for (let c = 0; c < map.cols; c++) {
        coords.push([r, c]);
      }
    }
  }

  if (coords.length === 0) {
    return new Uint8Array(rom);
  }

  const seenOffsets = new Set<number>();
  const plannedOffsets: number[] = [];
  for (const [r, c] of coords) {
    const offset = checkedCellByteOffset(map, r, c, romLen);
    if (offset === null) {
      throw new Error(
        `Cell (${r},${c}) resolves outside ROM bounds (${romLen} B) or has invalid offset/width`
      );
    }
    if (!seenOffsets.has(offset)) {
      seenOffsets.add(offset);
      plannedOffsets.push(offset);
    }
  }

  const nextRom = new Uint8Array(rom);
  for (const offset of plannedOffsets) {
    for (let b = 0; b < elemBytes; b++) {
      nextRom[offset + b] = originalRom[offset + b];
    }
  }
  return nextRom;
}

function formatAxisValuesList(vals: number[], decimals = 0): string[] {
  const dec = Math.max(0, Math.min(6, decimals));
  const factor = Math.pow(10, dec);
  return vals.map((v) => {
    const r = Math.round(v * factor) / factor;
    const clean = Math.abs(r) < 1e-12 ? 0 : r;
    return clean.toFixed(dec);
  });
}

function isAxisUnavailableForDisplayOrInterp(
  axis: AxisDef | null | undefined,
  provenance: AxisProvenance,
  romLength?: number
): { unavailable: boolean; romOobNotice: string | null } {
  if (!axis) return { unavailable: false, romOobNotice: null };
  const hasConvErr = Boolean(axis.conversion_error && axis.conversion_error.trim().length > 0);
  const hasStateReason = Boolean(axis.state_reason && axis.state_reason.trim().length > 0);
  const romZero = provenance === 'rom_backed' && axis.address <= 0;
  const romOob =
    provenance === 'rom_backed' &&
    romLength !== undefined &&
    axis.address > 0 &&
    !isAxisRomWithinBounds(axis, romLength);
  const staleRomDerived = Boolean(axis.labels_from_rom) && provenance !== 'rom_backed';
  const unavailable =
    staleRomDerived || (provenance === 'rom_backed' && (hasConvErr || hasStateReason || romZero || romOob));
  const romOobNotice = romOob
    ? `ROM-backed axis at 0x${axis.address.toString(16).toUpperCase()} exceeds ROM bounds (${romLength} B) — raw and engineering breakpoints unavailable; axis editing and interpolation disabled. Check ROM bounds or axis address.`
    : null;
  return { unavailable, romOobNotice };
}

function extractStrictNumericBreakpoints(
  axis: AxisDef | null | undefined,
  expectedLen: number,
  romLength?: number
): number[] | null {
  if (!axis || expectedLen < 2) return null;
  const provenance = effectiveAxisProvenance(axis);
  if (provenance === 'virtual' || provenance === 'missing' || provenance === 'unsupported') {
    return null;
  }
  if (axis.conversion_error && axis.conversion_error.trim().length > 0) {
    return null;
  }
  if (axis.state_reason && axis.state_reason.trim().length > 0) {
    return null;
  }
  if (axis.labels_from_rom && provenance !== 'rom_backed') {
    return null;
  }
  if (
    provenance === 'rom_backed' &&
    (axis.address <= 0 || (romLength !== undefined && !isAxisRomWithinBounds(axis, romLength)))
  ) {
    return null;
  }
  if (axis.values && axis.values.length === expectedLen) {
    const ok = axis.values.every((v, i) => Number.isFinite(v) && (i === 0 || v > axis.values![i - 1]));
    if (ok) return [...axis.values];
  }
  if (axis.labels && axis.labels.length === expectedLen) {
    const parsed = axis.labels.map((lbl) => Number(String(lbl).trim()));
    const ok = parsed.every((v, i) => Number.isFinite(v) && (i === 0 || v > parsed[i - 1]));
    if (ok) return parsed;
  }
  return null;
}

function computeAxisNotice(
  axis: AxisDef | null | undefined,
  provenance: AxisProvenance,
  count: number,
  showingRawFallback: boolean
): string | null {
  if (!axis) return null;
  if (axis.conversion_error) {
    const rawAvailable = Boolean(axis.raw_values && axis.raw_values.length > 0) || showingRawFallback;
    return rawAvailable
      ? `Scaling conversion failed (${axis.conversion_error}) — showing raw ROM breakpoints; engineering values unavailable, axis editing and interpolation disabled. Fix the axis scaling equation in Map Properties.`
      : `Scaling conversion failed (${axis.conversion_error}) — raw and engineering breakpoints unavailable; axis editing and interpolation disabled. Fix the axis scaling equation or ROM address.`;
  }
  if (provenance === 'unsupported') {
    const detail = axis.state_reason ?? 'Unsupported axis representation';
    return `${detail} — engineering values unavailable; ROM axis editing disabled. Verify or update the axis definition.`;
  }
  if (provenance === 'inferred') {
    const detail = axis.state_reason ?? 'Heuristically inferred axis from blind scan';
    return `${detail} — estimated breakpoints shown without confirmation; ROM axis editing disabled. Verify breakpoints against an ECU definition.`;
  }
  if (provenance === 'rom_backed') {
    if (axis.state_reason && axis.state_reason.trim().length > 0) {
      return `${axis.state_reason} — raw and engineering breakpoints unavailable; axis editing and interpolation disabled. Check ROM bounds or axis address.`;
    }
    if (axis.provenance_unverified) {
      return 'Legacy XDF axis without verified provenance metadata — breakpoints loaded read-only; ROM axis editing disabled until verified.';
    }
  }
  if (
    provenance === 'virtual' &&
    (axis.length > 1 || count > 1) &&
    axis.state_reason &&
    axis.state_reason.trim().length > 0
  ) {
    return `${axis.state_reason} — display uses 0-based cell indices; ROM axis editing and physical interpolation disabled.`;
  }
  if (
    axis.state_reason &&
    axis.state_reason.includes('offset 0x00') &&
    (provenance === 'missing' || provenance === 'fixed')
  ) {
    return provenance === 'fixed'
      ? `${axis.state_reason} — definition breakpoints preserved; ROM axis editing disabled.`
      : `${axis.state_reason} — raw and engineering breakpoints unavailable; axis editing and physical interpolation disabled. Assign a valid non-zero ROM address.`;
  }
  if (provenance === 'fixed' && axis.state_reason && axis.state_reason.trim().length > 0) {
    return `${axis.state_reason} — definition breakpoints preserved; ROM axis editing and physical interpolation disabled.`;
  }
  if (
    provenance === 'missing' &&
    (axis.length > 1 || count > 1) &&
    axis.state_reason &&
    axis.state_reason.trim().length > 0
  ) {
    return `${axis.state_reason} — raw and engineering breakpoints unavailable; axis editing and physical interpolation disabled. Load the referenced axis/function definition or assign a valid non-zero ROM address.`;
  }
  return null;
}

/**
 * Resolves real axis display labels from `axis.labels` -> `axis.values` -> clean 0-based indices,
 * along with axis provenance and any diagnostic conversion/resolution notices.
 * Never fabricates synthetic 800..8000 RPM ranges.
 */
export function resolveDisplayAxisLabels(
  map: MapDef | undefined | null,
  romLength?: number
): {
  xLabels: (string | number)[];
  yLabels: (string | number)[];
  xAxisName: string;
  yAxisName: string;
  xAxisProvenance: AxisProvenance;
  yAxisProvenance: AxisProvenance;
  xAxisNotice: string | null;
  yAxisNotice: string | null;
} {
  if (!map) {
    return {
      xLabels: [],
      yLabels: [],
      xAxisName: 'X',
      yAxisName: 'Y',
      xAxisProvenance: 'missing',
      yAxisProvenance: 'missing',
      xAxisNotice: null,
      yAxisNotice: null,
    };
  }

  const resolveSingle = (axis: AxisDef | null | undefined, count: number) => {
    const provenance: AxisProvenance = axis ? effectiveAxisProvenance(axis) : 'missing';
    const target = Math.max(1, count);
    const { unavailable, romOobNotice } = isAxisUnavailableForDisplayOrInterp(
      axis,
      provenance,
      romLength
    );
    if (romOobNotice) {
      const hasFreshOobReason = Boolean(axis?.state_reason && /exceeds ROM/i.test(axis.state_reason));
      return {
        labels: Array.from({ length: target }, (_, i) => String(i)),
        provenance,
        notice: hasFreshOobReason
          ? (computeAxisNotice(axis, provenance, count, false) ?? romOobNotice)
          : romOobNotice,
        hasReal: false,
        showingRaw: false,
      };
    }
    if (axis?.conversion_error && axis.raw_values && axis.raw_values.length > 0) {
      const formatted = formatAxisValuesList(axis.raw_values, 0);
      return {
        labels: Array.from({ length: target }, (_, i) => formatted[i] ?? String(i)),
        provenance,
        notice: computeAxisNotice(axis, provenance, count, true),
        hasReal: true,
        showingRaw: true,
      };
    }
    if (!unavailable && axis?.labels && axis.labels.length > 0) {
      return {
        labels: Array.from({ length: target }, (_, i) => {
          const raw = axis.labels?.[i];
          return raw !== undefined && raw !== '' ? raw : String(i);
        }),
        provenance,
        notice: computeAxisNotice(axis, provenance, count, false),
        hasReal: true,
        showingRaw: false,
      };
    }
    if (!unavailable && axis?.values && axis.values.length > 0) {
      const formatted = formatAxisValuesList(axis.values, axis.scaling?.decimals ?? 0);
      return {
        labels: Array.from({ length: target }, (_, i) => formatted[i] ?? String(i)),
        provenance,
        notice: computeAxisNotice(axis, provenance, count, false),
        hasReal: true,
        showingRaw: false,
      };
    }
    return {
      labels: Array.from({ length: target }, (_, i) => String(i)),
      provenance,
      notice: computeAxisNotice(axis, provenance, count, false) ?? romOobNotice,
      hasReal: false,
      showingRaw: false,
    };
  };

  const xRes = resolveSingle(map.x_axis, map.cols);
  const yRes = resolveSingle(map.y_axis, map.rows);
  const xUnit = map.x_axis?.scaling?.unit?.trim();
  const yUnit = map.y_axis?.scaling?.unit?.trim();
  const xAxisName = xRes.showingRaw
    ? 'X (raw)'
    : xRes.provenance === 'inferred'
      ? xUnit
        ? `X (${xUnit} · Inferred)`
        : 'X Axis (Inferred)'
      : xRes.hasReal
        ? xUnit
          ? `X (${xUnit})`
          : 'X Axis'
        : xUnit
          ? `Col (${xUnit})`
          : 'Col';
  const yAxisName = yRes.showingRaw
    ? 'Y (raw)'
    : yRes.provenance === 'inferred'
      ? yUnit
        ? `Y (${yUnit} · Inferred)`
        : 'Y Axis (Inferred)'
      : yRes.hasReal
        ? yUnit
          ? `Y (${yUnit})`
          : 'Y Axis'
        : yUnit
          ? `Row (${yUnit})`
          : 'Row';
  return {
    xLabels: xRes.labels,
    yLabels: yRes.labels,
    xAxisName,
    yAxisName,
    xAxisProvenance: xRes.provenance,
    yAxisProvenance: yRes.provenance,
    xAxisNotice: xRes.notice,
    yAxisNotice: yRes.notice,
  };
}

/**
 * Generates synthetic or user-defined axis labels for RPM (Y-axis) and TPS/MAP (X-axis).
 */
export function generateAxisLabels(
  rows: number,
  cols: number,
  mapName: string = ''
): { xLabels: string[]; yLabels: string[]; xAxisName: string; yAxisName: string } {
  const isBoost = mapName.toLowerCase().includes('boost');

  const xAxisName = isBoost ? 'MAP (kPa)' : 'TPS (%)';
  const yAxisName = 'RPM';

  // Realistic RPM breakpoints (Y-axis)
  const yLabels: string[] = [];
  const minRpm = 800;
  const maxRpm = 8000;
  for (let r = 0; r < rows; r++) {
    if (rows === 1) {
      yLabels.push(`${minRpm}`);
    } else {
      const rpm = Math.round((minRpm + (maxRpm - minRpm) * (r / (rows - 1))) / 100) * 100;
      yLabels.push(`${rpm}`);
    }
  }

  // Realistic TPS or MAP breakpoints (X-axis)
  const xLabels: string[] = [];
  if (isBoost) {
    const minKpa = 100;
    const maxKpa = 240;
    for (let c = 0; c < cols; c++) {
      if (cols === 1) {
        xLabels.push(`${minKpa}`);
      } else {
        const kpa = Math.round(minKpa + (maxKpa - minKpa) * (c / (cols - 1)));
        xLabels.push(`${kpa}`);
      }
    }
  } else {
    for (let c = 0; c < cols; c++) {
      if (cols === 1) {
        xLabels.push('0%');
      } else {
        const pct = Math.round((c / (cols - 1)) * 100);
        xLabels.push(`${pct}%`);
      }
    }
  }

  return { xLabels, yLabels, xAxisName, yAxisName };
}

/**
 * Resolves effective display axis labels, provenance, notices & real numeric interpolation breakpoints.
 * Falls back cleanly to 0-based indices (`null` breakpoints) instead of fabricating 800..8000 RPM ranges.
 */
export function resolveEffectiveMapAxes(
  mapDef: MapDef | undefined,
  romLength?: number
): {
  xLabels: (string | number)[];
  yLabels: (string | number)[];
  xAxisName: string;
  yAxisName: string;
  xAxisProvenance: AxisProvenance;
  yAxisProvenance: AxisProvenance;
  xAxisNotice: string | null;
  yAxisNotice: string | null;
  interpolationAxes: { x: number[] | null; y: number[] | null };
} {
  if (!mapDef) {
    return {
      xLabels: [],
      yLabels: [],
      xAxisName: 'Col',
      yAxisName: 'Row',
      xAxisProvenance: 'missing',
      yAxisProvenance: 'missing',
      xAxisNotice: null,
      yAxisNotice: null,
      interpolationAxes: { x: null, y: null },
    };
  }
  const resolved = resolveDisplayAxisLabels(mapDef, romLength);
  return {
    xLabels: resolved.xLabels,
    yLabels: resolved.yLabels,
    xAxisName: resolved.xAxisName,
    yAxisName: resolved.yAxisName,
    xAxisProvenance: resolved.xAxisProvenance,
    yAxisProvenance: resolved.yAxisProvenance,
    xAxisNotice: resolved.xAxisNotice,
    yAxisNotice: resolved.yAxisNotice,
    interpolationAxes: {
      x: extractStrictNumericBreakpoints(mapDef.x_axis, mapDef.cols, romLength),
      y: extractStrictNumericBreakpoints(mapDef.y_axis, mapDef.rows, romLength),
    },
  };
}

/**
 * Formats matrix conversion and axis diagnostic notices into a single actionable diagnostic string.
 */
export function formatMapDiagnosticNotice(
  matrixConversionError?: string | null,
  xAxisNotice?: string | null,
  yAxisNotice?: string | null
): string | null {
  const parts: string[] = [];
  if (matrixConversionError) {
    parts.push(
      `Matrix scaling failed (${matrixConversionError}) — Z table cells affected: raw ROM values preserved, engineering values unavailable, engineering editing and interpolation disabled. Switch to Raw Dec/Hex to edit bytes or fix the scaling equation in Map Properties.`
    );
  }
  if (xAxisNotice) {
    parts.push(`X axis breakpoints: ${xAxisNotice}`);
  }
  if (yAxisNotice) {
    parts.push(`Y axis breakpoints: ${yAxisNotice}`);
  }
  return parts.length > 0 ? parts.join(' | ') : null;
}
