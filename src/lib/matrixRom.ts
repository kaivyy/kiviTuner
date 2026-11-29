import type { AxisDef, MapDef, DType, Endian } from '../types/kivi.ts';
import { invertEquation, tryEvalEquation, type EquationContext } from './equationEval.ts';
import { resampleMatrixAlongAxis } from './interpolation.ts';

export function dtypeByteSize(dtype: DType): number {
  if (dtype === 'u16' || dtype === 'i16') return 2;
  if (dtype === 'u32' || dtype === 'i32' || dtype === 'f32') return 4;
  return 1;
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

export function isAxisRomEditable(axis: AxisDef | null | undefined): boolean {
  if (!axis || axis.length <= 0) return false;
  if (
    axis.source === 'internal_pure' ||
    axis.source === 'linked_function' ||
    axis.source === 'linked_table'
  ) {
    return true;
  }
  return axis.source === 'external' && axis.address > 0;
}

export function readAxisValuesFromRom(rom: Uint8Array, axis: AxisDef): number[] {
  const out: number[] = [];
  const bytes = dtypeByteSize(axis.dtype);
  const eq = axis.scaling?.equation ?? 'X';
  const dec = axis.scaling?.decimals;
  for (let i = 0; i < axis.length; i++) {
    const off = axisElementByteOffset(axis, i);
    if (off < 0 || off + bytes > rom.length) {
      throw new Error(`Axis point ${i} at 0x${off.toString(16).toUpperCase()} out of ROM bounds`);
    }
    const raw = readRawValue(rom, off, axis.dtype, axis.endian);
    const scaled = evaluateScaling(raw, eq);
    out.push(dec !== undefined ? Number(scaled.toFixed(dec)) : scaled);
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
  resampleZ: boolean
): Uint8Array {
  const axis = axisKind === 'x' ? map.x_axis : map.y_axis;
  if (!isAxisRomEditable(axis) || !axis) {
    throw new Error(`${axisKind.toUpperCase()} axis on '${map.name}' is not ROM-backed`);
  }
  if (newBreakpoints.length !== axis.length) {
    throw new Error(`Expected ${axis.length} breakpoints, got ${newBreakpoints.length}`);
  }
  if (!newBreakpoints.every((v) => Number.isFinite(v))) {
    throw new Error('Axis breakpoints must be finite numbers');
  }

  const axisBytes = dtypeByteSize(axis.dtype);
  const zBytes = dtypeByteSize(map.dtype);
  for (let i = 0; i < axis.length; i++) {
    const off = axisElementByteOffset(axis, i);
    if (off < 0 || off + axisBytes > rom.length) {
      throw new Error(`Axis offset 0x${off.toString(16).toUpperCase()} out of ROM bounds`);
    }
  }

  let resampledZ: number[][] | null = null;
  if (resampleZ) {
    if (axisKind === 'x' && map.cols !== axis.length) {
      throw new Error(`Cannot resample Z along X: map cols ${map.cols} != axis length ${axis.length}`);
    }
    if (axisKind === 'y' && map.rows !== axis.length) {
      throw new Error(`Cannot resample Z along Y: map rows ${map.rows} != axis length ${axis.length}`);
    }
    const oldBreakpoints = readAxisValuesFromRom(rom, axis);
    const curZ = extractMatrixFromRom(rom, map);
    resampledZ = resampleMatrixAlongAxis(
      curZ,
      axisKind,
      oldBreakpoints,
      newBreakpoints,
      map.scaling.decimals
    );
    for (let r = 0; r < map.rows; r++) {
      for (let c = 0; c < map.cols; c++) {
        const off = cellByteOffset(map, r, c, zBytes);
        if (off < 0 || off + zBytes > rom.length) {
          throw new Error(`Cell (${r},${c}) offset 0x${off.toString(16).toUpperCase()} out of ROM bounds`);
        }
      }
    }
  }

  const nextRom = new Uint8Array(rom);
  const preserveAxisFloat = axis.dtype === 'f32';
  for (let i = 0; i < axis.length; i++) {
    const off = axisElementByteOffset(axis, i);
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
    return writeCellsToRom(nextRom, map, edits);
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

/**
 * Computes byte offset of element `idx` inside a 1D ROM-embedded `AxisDef` (supports negative strides).
 */
export function axisElementByteOffset(axis: AxisDef, idx: number): number {
  const elem = Math.max(dtypeByteSize(axis.dtype), 1) * 8;
  const maj = axis.major_stride_bits ?? 0;
  const min = axis.minor_stride_bits ?? 0;
  const step = maj !== 0 ? maj : min !== 0 ? min : elem;
  const bitOff =
    step < 0 ? Math.max(axis.length - 1 - idx, 0) * Math.abs(step) : idx * step;
  return Math.max(0, Math.floor((axis.address * 8 + bitOff) / 8));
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
  depth = 0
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
    const targetCtx = buildCellEvalContextTs(rom, target, allMaps, targetVars, rr, cc, tOff, nextDepth);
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
    const subCtx = buildCellEvalContextTs(rom, map, allMaps, addrVars, rr, cc, off, depth + 1);
    return tryEvalEquation(resolveCellEquationTs(map, rr, cc), raw, subCtx);
  };

  return {
    row: r,
    col: c,
    rows: map.rows,
    cols: map.cols,
    cellAddress,
    evalDepth: depth,
    vars,
    cellReader,
    romReader,
    thatReader,
  };
}

/**
 * Extracts a 2D matrix of numbers from ROM data for a given MapDef.
 */
export function extractMatrixFromRom(rom: Uint8Array, map: MapDef, allMaps?: MapDef[]): number[][] {
  const bytesPerElem = dtypeByteSize(map.dtype);
  const matrix: number[][] = [];
  const decimals = map.scaling.decimals ?? 1;
  const addrVars = resolveAddressMathVarsTs(map, rom);
  const hasScopedOrVars =
    Boolean(map.cell_equations && map.cell_equations.length > 0) ||
    Boolean(map.math_vars && map.math_vars.length > 0) ||
    /THIS|THAT|ROW|COL|CELL|ADDRESS|INDEX/i.test(map.scaling.equation);

  for (let r = 0; r < map.rows; r++) {
    const row: number[] = [];
    for (let c = 0; c < map.cols; c++) {
      const offset = cellByteOffset(map, r, c, bytesPerElem);
      const raw = readRawValue(rom, offset, map.dtype, map.endian);
      const eq = resolveCellEquationTs(map, r, c);
      let scaled: number | null;
      if (hasScopedOrVars || /THIS|THAT|ROW|COL|CELL|ADDRESS|INDEX/i.test(eq)) {
        const ctx = buildCellEvalContextTs(rom, map, allMaps, addrVars, r, c, offset, 0);
        scaled = tryEvalEquation(eq, raw, ctx);
      } else {
        scaled = evaluateScaling(raw, eq);
      }
      row.push(scaled !== null && Number.isFinite(scaled) ? Number(scaled.toFixed(decimals)) : 0);
    }
    matrix.push(row);
  }
  return matrix;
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
  const nextRom = new Uint8Array(rom);
  const bytesPerElem = dtypeByteSize(map.dtype);
  const addrVars = resolveAddressMathVarsTs(map, rom);

  for (let r = 0; r < Math.min(map.rows, matrix.length); r++) {
    for (let c = 0; c < Math.min(map.cols, matrix[r].length); c++) {
      const offset = cellByteOffset(map, r, c, bytesPerElem);
      if (offset < 0 || offset + bytesPerElem > nextRom.length) {
        throw new Error(
          `Cell (${r},${c}) offset 0x${offset.toString(16).toUpperCase()} (${bytesPerElem} B) out of ROM bounds (${nextRom.length} B)`
        );
      }
      const eq = resolveCellEquationTs(map, r, c);
      const ctx = buildCellEvalContextTs(rom, map, allMaps, addrVars, r, c, offset, 0);
      const raw = invertEquation(eq, matrix[r][c], map.dtype, ctx);
      writeRawValue(nextRom, offset, raw, map.dtype, map.endian);
    }
  }
  return nextRom;
}

/**
 * Extracts raw unscaled ROM integers / f32 values for each cell of `map`.
 */
export function extractRawMatrixFromRom(rom: Uint8Array, map: MapDef): number[][] {
  const bytesPerElem = dtypeByteSize(map.dtype);
  const matrix: number[][] = [];
  for (let r = 0; r < map.rows; r++) {
    const row: number[] = [];
    for (let c = 0; c < map.cols; c++) {
      const offset = cellByteOffset(map, r, c, bytesPerElem);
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
  const bytesPerElem = dtypeByteSize(map.dtype);
  const addrVars = resolveAddressMathVarsTs(map, rom);

  for (const edit of edits) {
    if (edit.row < 0 || edit.row >= map.rows || edit.col < 0 || edit.col >= map.cols) continue;
    const offset = cellByteOffset(map, edit.row, edit.col, bytesPerElem);
    if (offset < 0 || offset + bytesPerElem > rom.length) {
      throw new Error(
        `Cell (${edit.row},${edit.col}) offset 0x${offset.toString(16).toUpperCase()} (${bytesPerElem} B) out of ROM bounds (${rom.length} B)`
      );
    }
    const eq = resolveCellEquationTs(map, edit.row, edit.col);
    const ctx = buildCellEvalContextTs(rom, map, allMaps, addrVars, edit.row, edit.col, offset, 0);
    const raw = invertEquation(eq, edit.value, map.dtype, ctx);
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
  const nextRom = new Uint8Array(rom);
  const bytesPerElem = dtypeByteSize(map.dtype);
  for (const edit of edits) {
    if (edit.row < 0 || edit.row >= map.rows || edit.col < 0 || edit.col >= map.cols) continue;
    const offset = cellByteOffset(map, edit.row, edit.col, bytesPerElem);
    if (offset < 0 || offset + bytesPerElem > rom.length) {
      throw new Error(
        `Cell (${edit.row},${edit.col}) offset 0x${offset.toString(16).toUpperCase()} (${bytesPerElem} B) out of ROM bounds (${rom.length} B)`
      );
    }
    writeRawValue(nextRom, offset, edit.value, map.dtype, map.endian);
  }
  return nextRom;
}

/**
 * Restores exact stock raw bytes from `originalRom` into `rom` for requested cells (or all cells when `cells` is null/undefined).
 */
export function revertMapCellsBytes(
  rom: Uint8Array,
  originalRom: Uint8Array,
  map: MapDef,
  cells?: Array<[number, number]> | null
): Uint8Array {
  const nextRom = new Uint8Array(rom);
  const bytesPerElem = dtypeByteSize(map.dtype);
  const copyCell = (r: number, c: number) => {
    if (r < 0 || r >= map.rows || c < 0 || c >= map.cols) return;
    const offset = cellByteOffset(map, r, c, bytesPerElem);
    if (offset < 0 || offset + bytesPerElem > originalRom.length || offset + bytesPerElem > nextRom.length) {
      return;
    }
    for (let b = 0; b < bytesPerElem; b++) {
      nextRom[offset + b] = originalRom[offset + b];
    }
  };
  if (cells && cells.length > 0) {
    for (const [r, c] of cells) copyCell(r, c);
  } else {
    for (let r = 0; r < map.rows; r++) {
      for (let c = 0; c < map.cols; c++) copyCell(r, c);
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

function extractStrictNumericBreakpoints(
  axis: AxisDef | null | undefined,
  expectedLen: number
): number[] | null {
  if (!axis || expectedLen < 2) return null;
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

/**
 * Resolves real axis display labels from `axis.labels` -> `axis.values` -> clean 0-based indices.
 * Never fabricates synthetic 800..8000 RPM ranges.
 */
export function resolveDisplayAxisLabels(map: MapDef | undefined | null): {
  xLabels: (string | number)[];
  yLabels: (string | number)[];
  xAxisName: string;
  yAxisName: string;
} {
  if (!map) {
    return { xLabels: [], yLabels: [], xAxisName: 'X', yAxisName: 'Y' };
  }

  const resolveSingle = (axis: AxisDef | null | undefined, count: number): string[] => {
    const target = Math.max(1, count);
    if (axis?.labels && axis.labels.length > 0) {
      return Array.from({ length: target }, (_, i) => {
        const raw = axis.labels?.[i];
        return raw !== undefined && raw !== '' ? raw : String(i);
      });
    }
    if (axis?.values && axis.values.length > 0) {
      const formatted = formatAxisValuesList(axis.values, axis.scaling?.decimals ?? 0);
      return Array.from({ length: target }, (_, i) => formatted[i] ?? String(i));
    }
    return Array.from({ length: target }, (_, i) => String(i));
  };

  const xLabels = resolveSingle(map.x_axis, map.cols);
  const yLabels = resolveSingle(map.y_axis, map.rows);
  const xUnit = map.x_axis?.scaling?.unit?.trim();
  const yUnit = map.y_axis?.scaling?.unit?.trim();
  const hasRealX = Boolean(
    (map.x_axis?.labels && map.x_axis.labels.length > 0) ||
      (map.x_axis?.values && map.x_axis.values.length > 0)
  );
  const hasRealY = Boolean(
    (map.y_axis?.labels && map.y_axis.labels.length > 0) ||
      (map.y_axis?.values && map.y_axis.values.length > 0)
  );
  const xAxisName = hasRealX ? (xUnit ? `X (${xUnit})` : 'X Axis') : xUnit ? `Col (${xUnit})` : 'Col';
  const yAxisName = hasRealY ? (yUnit ? `Y (${yUnit})` : 'Y Axis') : yUnit ? `Row (${yUnit})` : 'Row';
  return { xLabels, yLabels, xAxisName, yAxisName };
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
 * Resolves effective display axis labels & real numeric interpolation breakpoints.
 * Falls back cleanly to 0-based indices (`null` breakpoints) instead of fabricating 800..8000 RPM ranges.
 */
export function resolveEffectiveMapAxes(mapDef: MapDef | undefined): {
  xLabels: (string | number)[];
  yLabels: (string | number)[];
  xAxisName: string;
  yAxisName: string;
  interpolationAxes: { x: number[] | null; y: number[] | null };
} {
  if (!mapDef) {
    return {
      xLabels: [],
      yLabels: [],
      xAxisName: 'Col',
      yAxisName: 'Row',
      interpolationAxes: { x: null, y: null },
    };
  }
  const resolved = resolveDisplayAxisLabels(mapDef);
  return {
    xLabels: resolved.xLabels,
    yLabels: resolved.yLabels,
    xAxisName: resolved.xAxisName,
    yAxisName: resolved.yAxisName,
    interpolationAxes: {
      x: extractStrictNumericBreakpoints(mapDef.x_axis, mapDef.cols),
      y: extractStrictNumericBreakpoints(mapDef.y_axis, mapDef.rows),
    },
  };
}
