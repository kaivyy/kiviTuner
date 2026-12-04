import type { AxisDef, DType, Endian, MapDef } from '../types/kivi.ts';
import { axisElementByteOffset, dtypeByteSize, readRawValue } from './matrixRom.ts';
import { effectiveAxisProvenance } from './xdf/xdfHelpers.ts';

export type TableVerifyStatus =
  | 'smooth'
  | 'flat_constant'
  | 'flat_erasure'
  | 'noisy'
  | 'axis_invalid'
  | 'out_of_range';

export type MatchLevel = 'verified' | 'warning' | 'mismatch' | 'inconclusive';

export interface TableVerifyDiagnostic {
  id: string;
  name: string;
  address: number;
  rows: number;
  cols: number;
  status: TableVerifyStatus;
  roughness: number | null;
  axes_checked: number;
  axes_valid: number;
  reason: string;
}

export interface DetailedContentVerdict {
  match_level: MatchLevel;
  tables_total: number;
  tables_in_rom: number;
  tables_varying: number;
  tables_smooth: number;
  tables_flat_constant: number;
  tables_flat_erasure: number;
  tables_noisy: number;
  tables_axis_invalid: number;
  tables_out_of_range: number;
  axes_checked: number;
  axes_valid: number;
  smooth_fraction: number;
  axis_valid_fraction: number;
  confidence_score: number;
  conclusive: boolean;
  summary: string;
  per_table: TableVerifyDiagnostic[];
}

function readRawVerified(
  rom: Uint8Array,
  offset: number,
  dtype: DType,
  endian: Endian
): { ok: boolean; value: number; allFf: boolean } {
  const size = dtypeByteSize(dtype);
  if (offset < 0 || offset + size > rom.length) {
    return { ok: false, value: 0, allFf: false };
  }
  let allFf = true;
  for (let i = 0; i < size; i++) {
    if (rom[offset + i] !== 0xff) {
      allFf = false;
      break;
    }
  }
  if (dtype === 'f32') {
    const view = new DataView(rom.buffer, rom.byteOffset + offset, 4);
    const f = view.getFloat32(0, endian === 'little');
    if (!Number.isFinite(f)) {
      return { ok: false, value: 0, allFf };
    }
    return { ok: true, value: f, allFf };
  }
  return { ok: true, value: readRawValue(rom, offset, dtype, endian), allFf };
}

function mapCellByteOffset(mapDef: MapDef, row: number, col: number): number {
  const elemBytes = dtypeByteSize(mapDef.dtype);
  const minor = mapDef.column_major ? row : col;
  const major = mapDef.column_major ? col : row;
  const minorStride = mapDef.minor_stride_bits ?? 0;
  const majorStride = mapDef.major_stride_bits ?? 0;

  if (minorStride === 0 && majorStride === 0) {
    const minorCount = mapDef.column_major ? mapDef.rows : mapDef.cols;
    return mapDef.address + (major * minorCount + minor) * elemBytes;
  }

  let stepMinor = minorStride === 0 ? elemBytes * 8 : minorStride;
  let stepMajor = majorStride;
  if (stepMajor === 0) {
    const minorCount = mapDef.column_major ? mapDef.rows : mapDef.cols;
    stepMajor = minorCount * Math.abs(stepMinor);
  }
  const totalBits = major * stepMajor + minor * stepMinor;
  return mapDef.address + Math.trunc(totalBits / 8);
}

type AxisCheckState = 'monotonic' | 'constant' | 'invalid';

function checkEmbeddedAxis(rom: Uint8Array, ax: AxisDef): AxisCheckState {
  if (ax.length < 2 || ax.address <= 0) return 'invalid';
  const size = dtypeByteSize(ax.dtype);
  const vals: number[] = [];
  let allFf = true;
  for (let i = 0; i < ax.length; i++) {
    const off = axisElementByteOffset(ax, i);
    if (off < 0 || off + size > rom.length) return 'invalid';
    const raw = readRawVerified(rom, off, ax.dtype, ax.endian);
    if (!raw.allFf) allFf = false;
    if (!raw.ok) return 'invalid';
    vals.push(raw.value);
  }
  if (allFf) return 'invalid';
  const first = vals[0];
  if (vals.every((v) => Math.abs(v - first) <= 1e-9)) return 'constant';

  let nonDec = true;
  let nonInc = true;
  let strictStep = false;
  for (let i = 0; i + 1 < vals.length; i++) {
    if (vals[i + 1] < vals[i] - 1e-6) nonDec = false;
    if (vals[i + 1] > vals[i] + 1e-6) nonInc = false;
    if (Math.abs(vals[i + 1] - vals[i]) > 1e-6) strictStep = true;
  }
  return strictStep && (nonDec || nonInc) ? 'monotonic' : 'invalid';
}

function roughness(grid: number[][]): number {
  const rows = grid.length;
  const cols = rows > 0 ? grid[0].length : 0;
  let sum = 0;
  let count = 0;
  for (const row of grid) {
    for (const v of row) {
      sum += v;
      count += 1;
    }
  }
  if (count < 2) return Number.POSITIVE_INFINITY;
  const mean = sum / count;
  let varSum = 0;
  for (const row of grid) {
    for (const v of row) {
      varSum += (v - mean) ** 2;
    }
  }
  const sd = Math.sqrt(varSum / count);
  if (!(sd > 1e-9)) return Number.POSITIVE_INFINITY;

  let diffSum = 0;
  let pairs = 0;
  for (let r = 0; r < rows; r++) {
    for (let c = 0; c < cols; c++) {
      if (c + 1 < cols) {
        diffSum += Math.abs(grid[r][c + 1] - grid[r][c]);
        pairs += 1;
      }
      if (r + 1 < rows) {
        diffSum += Math.abs(grid[r + 1][c] - grid[r][c]);
        pairs += 1;
      }
    }
  }
  if (pairs === 0) return Number.POSITIVE_INFINITY;
  return diffSum / pairs / sd;
}

function secondDiffRoughness(grid: number[][]): number {
  const flat = grid.flat();
  if (flat.length < 4) return Number.POSITIVE_INFINITY;
  const mean = flat.reduce((a, b) => a + b, 0) / flat.length;
  const sd = Math.sqrt(flat.reduce((acc, v) => acc + (v - mean) ** 2, 0) / flat.length);
  if (!(sd > 1e-9)) return Number.POSITIVE_INFINITY;
  let d2Sum = 0;
  for (let i = 0; i + 2 < flat.length; i++) {
    d2Sum += Math.abs(flat[i + 2] - 2 * flat[i + 1] + flat[i]);
  }
  return d2Sum / (flat.length - 2) / sd;
}

function shouldCheckAxis(ax: AxisDef | null | undefined): ax is AxisDef {
  if (!ax || ax.length < 2 || ax.address <= 0) return false;
  return effectiveAxisProvenance(ax) === 'rom_backed';
}

export function verifyTablesDetailedLocal(rom: Uint8Array, maps: MapDef[]): DetailedContentVerdict {
  const specs = maps.filter((m) => Math.max(m.rows, m.cols) >= 2 && (m.kind ?? 'table') === 'table');
  let tables_in_rom = 0;
  let tables_varying = 0;
  let tables_smooth = 0;
  let tables_flat_constant = 0;
  let tables_flat_erasure = 0;
  let tables_noisy = 0;
  let tables_axis_invalid = 0;
  let tables_out_of_range = 0;
  let totalAxesChecked = 0;
  let totalAxesValid = 0;
  const per_table: TableVerifyDiagnostic[] = [];

  for (const spec of specs) {
    const rows = Math.max(1, spec.rows);
    const cols = Math.max(1, spec.cols);
    const grid: number[][] = [];
    let outOfRange = false;
    let decodeNan = false;
    let allFf = true;

    for (let r = 0; r < rows && !outOfRange && !decodeNan; r++) {
      const rowVals: number[] = [];
      for (let c = 0; c < cols; c++) {
        const off = mapCellByteOffset(spec, r, c);
        if (off < 0 || off + dtypeByteSize(spec.dtype) > rom.length) {
          outOfRange = true;
          break;
        }
        const cell = readRawVerified(rom, off, spec.dtype, spec.endian);
        if (!cell.allFf) allFf = false;
        if (!cell.ok) {
          decodeNan = true;
          break;
        }
        rowVals.push(cell.value);
      }
      grid.push(rowVals);
    }

    if (outOfRange) {
      tables_out_of_range += 1;
      per_table.push({
        id: spec.id,
        name: spec.name,
        address: spec.address,
        rows,
        cols,
        status: 'out_of_range',
        roughness: null,
        axes_checked: 0,
        axes_valid: 0,
        reason: `Table bytes exceed ROM size (0x${rom.length.toString(16).toUpperCase()} bytes)`,
      });
      continue;
    }

    tables_in_rom += 1;

    let axChecked = 0;
    let axValid = 0;
    let axConst = 0;
    for (const ax of [spec.x_axis, spec.y_axis]) {
      if (shouldCheckAxis(ax)) {
        const st = checkEmbeddedAxis(rom, ax);
        if (st === 'monotonic') {
          axChecked += 1;
          axValid += 1;
        } else if (st === 'constant') {
          axConst += 1;
        } else {
          axChecked += 1;
        }
      }
    }

    if (allFf) {
      totalAxesChecked += axChecked;
      totalAxesValid += axValid;
      tables_flat_erasure += 1;
      per_table.push({
        id: spec.id,
        name: spec.name,
        address: spec.address,
        rows,
        cols,
        status: 'flat_erasure',
        roughness: null,
        axes_checked: axChecked,
        axes_valid: axValid,
        reason: 'Cells contain uniform flash erasure (0xFF)',
      });
      continue;
    }

    if (decodeNan) {
      totalAxesChecked += axChecked + axConst;
      totalAxesValid += axValid;
      tables_varying += 1;
      tables_noisy += 1;
      per_table.push({
        id: spec.id,
        name: spec.name,
        address: spec.address,
        rows,
        cols,
        status: 'noisy',
        roughness: null,
        axes_checked: axChecked + axConst,
        axes_valid: axValid,
        reason: 'Non-finite floating point cell values indicate misaligned table definition',
      });
      continue;
    }

    const flat = grid.flat();
    const minVal = Math.min(...flat);
    const maxVal = Math.max(...flat);
    if (maxVal === minVal) {
      totalAxesChecked += axChecked;
      totalAxesValid += axValid;
      if (axChecked > 0 && axValid === 0) {
        tables_axis_invalid += 1;
        per_table.push({
          id: spec.id,
          name: spec.name,
          address: spec.address,
          rows,
          cols,
          status: 'axis_invalid',
          roughness: null,
          axes_checked: axChecked,
          axes_valid: axValid,
          reason: 'Flat table with invalid embedded axis breakpoints',
        });
      } else {
        tables_flat_constant += 1;
        per_table.push({
          id: spec.id,
          name: spec.name,
          address: spec.address,
          rows,
          cols,
          status: 'flat_constant',
          roughness: null,
          axes_checked: axChecked,
          axes_valid: axValid,
          reason: 'Table holds a constant stock value across all cells',
        });
      }
      continue;
    }

    const effAxChecked = axChecked + axConst;
    totalAxesChecked += effAxChecked;
    totalAxesValid += axValid;
    tables_varying += 1;

    const r1 = roughness(grid);
    const r2 = secondDiffRoughness(grid);
    const is1D = rows === 1 || cols === 1;

    if (effAxChecked > 0 && axValid === 0) {
      tables_axis_invalid += 1;
      per_table.push({
        id: spec.id,
        name: spec.name,
        address: spec.address,
        rows,
        cols,
        status: 'axis_invalid',
        roughness: Number.isFinite(r1) ? r1 : null,
        axes_checked: effAxChecked,
        axes_valid: axValid,
        reason: 'Embedded axis breakpoints are non-monotonic, constant, or out of ROM',
      });
      continue;
    }

    let mono1D = false;
    if (is1D && flat.length >= 3) {
      let nonDec = true;
      let nonInc = true;
      for (let i = 0; i + 1 < flat.length; i++) {
        if (flat[i + 1] < flat[i]) nonDec = false;
        if (flat[i + 1] > flat[i]) nonInc = false;
      }
      mono1D = nonDec || nonInc;
    }

    const smoothOk = is1D
      ? mono1D || (Number.isFinite(r1) && r1 < 0.65) || (Number.isFinite(r2) && r2 < 0.5)
      : rows * cols <= 16
        ? Number.isFinite(r1) && r1 < 0.6
        : Number.isFinite(r1) && r1 < 0.54;

    if (smoothOk) {
      tables_smooth += 1;
      per_table.push({
        id: spec.id,
        name: spec.name,
        address: spec.address,
        rows,
        cols,
        status: 'smooth',
        roughness: Number.isFinite(r1) ? r1 : null,
        axes_checked: effAxChecked,
        axes_valid: axValid,
        reason: 'Smooth calibration data with consistent layout',
      });
    } else {
      tables_noisy += 1;
      per_table.push({
        id: spec.id,
        name: spec.name,
        address: spec.address,
        rows,
        cols,
        status: 'noisy',
        roughness: Number.isFinite(r1) ? r1 : null,
        axes_checked: effAxChecked,
        axes_valid: axValid,
        reason: `Discontinuous or random byte pattern (roughness ${Number.isFinite(r1) ? r1.toFixed(2) : 'NaN'})`,
      });
    }
  }

  const tables_total = specs.length;
  const nonConstantChecked = tables_varying + tables_flat_erasure + tables_axis_invalid;
  const smooth_fraction = nonConstantChecked > 0 ? tables_smooth / nonConstantChecked : 0;
  const axis_valid_fraction = totalAxesChecked > 0 ? totalAxesValid / totalAxesChecked : 1;
  const in_rom_fraction = tables_total > 0 ? tables_in_rom / tables_total : 0;

  const allOutOfRange = tables_total >= 4 && tables_in_rom === 0;
  const conclusive =
    allOutOfRange ||
    (tables_in_rom >= 4 && (nonConstantChecked >= 4 || tables_flat_erasure >= 4));

  const rawConf =
    allOutOfRange
      ? 0
      : totalAxesChecked >= 4
        ? 0.6 * smooth_fraction + 0.3 * axis_valid_fraction + 0.1 * in_rom_fraction
        : totalAxesChecked > 0
          ? 0.65 * smooth_fraction + 0.25 * axis_valid_fraction + 0.1 * in_rom_fraction
          : 0.85 * smooth_fraction + 0.15 * in_rom_fraction;
  const confidence_score = Math.min(1, Math.max(0, rawConf));

  let match_level: MatchLevel;
  if (allOutOfRange) {
    match_level = 'mismatch';
  } else if (!conclusive) {
    match_level = 'inconclusive';
  } else if (in_rom_fraction < 0.35 || tables_smooth === 0) {
    match_level = 'mismatch';
  } else if (totalAxesChecked > 0 && axis_valid_fraction < 0.45) {
    match_level = 'mismatch';
  } else if (
    smooth_fraction >= 0.65 &&
    (totalAxesChecked === 0 || axis_valid_fraction >= 0.7) &&
    in_rom_fraction >= 0.7
  ) {
    match_level = 'verified';
  } else if (
    smooth_fraction >= 0.4 &&
    (totalAxesChecked === 0 || axis_valid_fraction >= 0.45)
  ) {
    match_level = 'warning';
  } else {
    match_level = 'mismatch';
  }

  return {
    match_level,
    tables_total,
    tables_in_rom,
    tables_varying,
    tables_smooth,
    tables_flat_constant,
    tables_flat_erasure,
    tables_noisy: tables_noisy,
    tables_axis_invalid,
    tables_out_of_range,
    axes_checked: totalAxesChecked,
    axes_valid: totalAxesValid,
    smooth_fraction,
    axis_valid_fraction,
    confidence_score,
    conclusive,
    summary: `${tables_in_rom} of ${tables_total} tables in ROM (${tables_smooth} smooth, ${tables_flat_constant} constant, ${tables_noisy + tables_flat_erasure} noisy, ${tables_axis_invalid} invalid axes, ${tables_out_of_range} out of range); smooth ${Math.round(smooth_fraction * 100)}%, axes ${Math.round(axis_valid_fraction * 100)}%`,
    per_table,
  };
}
