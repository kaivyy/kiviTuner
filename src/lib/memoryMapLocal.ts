import type { MapDef } from '../types/kivi.ts';
import { dtypeByteSize } from './matrixRom.ts';

export type RomRegionKind =
  | 'boot_vectors'
  | 'code'
  | 'calibration'
  | 'blank_erased'
  | 'blank_zero'
  | 'encrypted_or_compressed'
  | 'descriptor_or_pointers'
  | 'trailer_checksum';

export type CpuArch =
  | 'tricore'
  | 'power_pc_vle'
  | 'power_pc_book_e'
  | 'super_h'
  | 'rh850_v850'
  | 'c166'
  | 'none';

export interface RomMemoryRegion {
  start: number;
  end: number;
  size: number;
  kind: RomRegionKind;
  avg_entropy: number;
  mapped_tables_count: number;
  label: string;
}

export interface RomBlockCell {
  offset: number;
  size: number;
  kind: RomRegionKind;
  entropy: number;
  mapped: boolean;
}

export interface RomMemoryMap {
  rom_size: number;
  block_size: number;
  arch: CpuArch;
  inferred_flash_base: number;
  code_bytes: number;
  calibration_bytes: number;
  blank_bytes: number;
  encrypted_bytes: number;
  descriptor_bytes: number;
  unmapped_calibration_bytes: number;
  mapped_table_coverage_pct: number;
  regions: RomMemoryRegion[];
  blocks: RomBlockCell[];
}

export function regionKindLabel(kind: RomRegionKind): string {
  switch (kind) {
    case 'boot_vectors':
      return 'Boot & Vectors';
    case 'code':
      return 'Executable Code';
    case 'calibration':
      return 'Calibration Data';
    case 'blank_erased':
      return 'Erased Flash (0xFF)';
    case 'blank_zero':
      return 'Zero Padding (0x00)';
    case 'encrypted_or_compressed':
      return 'Encrypted / High Entropy';
    case 'descriptor_or_pointers':
      return 'Pointer Descriptors';
    case 'trailer_checksum':
      return 'Trailer & Checksum';
  }
}

export function mapSpansFromDefs(maps: MapDef[], romLength: number): Array<[number, number]> {
  const spans: Array<[number, number]> = [];
  for (const m of maps) {
    const elem = dtypeByteSize(m.dtype);
    const cells = Math.max(1, m.rows) * Math.max(1, m.cols);
    const bytesLen = cells * elem;
    if (m.address >= 0 && m.address < romLength && bytesLen > 0) {
      spans.push([m.address, Math.min(romLength, m.address + bytesLen)]);
    }
  }
  return spans.sort((a, b) => a[0] - b[0]);
}

function overlapsAnySpan(spans: Array<[number, number]>, start: number, end: number): number {
  let count = 0;
  for (const [s, e] of spans) {
    if (e > start && s < end) count += 1;
  }
  return count;
}

function blockStats(rom: Uint8Array, start: number, end: number) {
  const n = end - start;
  const counts = new Int32Array(256);
  let ffCount = 0;
  let zeroCount = 0;
  let diffSumU8 = 0;

  for (let i = start; i < end; i++) {
    const b = rom[i];
    counts[b] += 1;
    if (b === 0xff) ffCount += 1;
    if (b === 0x00) zeroCount += 1;
    if (i + 1 < end) diffSumU8 += Math.abs(rom[i + 1] - b);
  }

  let entropy = 0;
  for (let i = 0; i < 256; i++) {
    if (counts[i] > 0) {
      const p = counts[i] / n;
      entropy -= p * Math.log2(p);
    }
  }
  const meanDeltaU8 = n > 1 ? diffSumU8 / (n - 1) : 0;

  let diffSumU16Le = 0;
  let diffSumU16Be = 0;
  const words = Math.floor(n / 2);
  if (words > 1) {
    let prevLe = rom[start] | (rom[start + 1] << 8);
    let prevBe = (rom[start] << 8) | rom[start + 1];
    for (let w = 1; w < words; w++) {
      const o = start + w * 2;
      const curLe = rom[o] | (rom[o + 1] << 8);
      const curBe = (rom[o] << 8) | rom[o + 1];
      diffSumU16Le += Math.abs(curLe - prevLe);
      diffSumU16Be += Math.abs(curBe - prevBe);
      prevLe = curLe;
      prevBe = curBe;
    }
  }
  const meanDeltaU16Le = words > 1 ? diffSumU16Le / (words - 1) : 0;
  const meanDeltaU16Be = words > 1 ? diffSumU16Be / (words - 1) : 0;

  const isBlankFf = ffCount / n >= 0.985;
  const isBlankZero = zeroCount / n >= 0.985;
  const isEncrypted =
    entropy >= 7.48 &&
    meanDeltaU8 >= 78 &&
    meanDeltaU16Le >= 16000 &&
    meanDeltaU16Be >= 16000;
  const isMachineCode = entropy >= 5.7 && entropy < 7.48 && meanDeltaU8 >= 64;

  let ptrHits = 0;
  for (let o = start; o + 4 <= end; o += 4) {
    const view = new DataView(rom.buffer, rom.byteOffset + o, 4);
    const vLe = view.getUint32(0, true);
    const vBe = view.getUint32(0, false);
    if ((vLe >= 0x400 && vLe < rom.length) || (vBe >= 0x400 && vBe < rom.length)) {
      ptrHits += 1;
    }
  }

  return {
    entropy,
    isBlankFf,
    isBlankZero,
    isEncrypted,
    isMachineCode,
    isDescriptor: ptrHits >= 16 && !isMachineCode,
  };
}

export function analyzeRomMemoryMapLocal(rom: Uint8Array, maps: MapDef[] = []): RomMemoryMap {
  if (rom.length === 0) {
    return {
      rom_size: 0,
      block_size: 512,
      arch: 'none',
      inferred_flash_base: 0,
      code_bytes: 0,
      calibration_bytes: 0,
      blank_bytes: 0,
      encrypted_bytes: 0,
      descriptor_bytes: 0,
      unmapped_calibration_bytes: 0,
      mapped_table_coverage_pct: 0,
      regions: [],
      blocks: [],
    };
  }

  const blockSize = 512;
  const sortedSpans = mapSpansFromDefs(maps, rom.length);
  const rawCells: RomBlockCell[] = [];
  let codeBytes = 0;
  let calibrationBytes = 0;
  let blankBytes = 0;
  let encryptedBytes = 0;
  let descriptorBytes = 0;
  let unmappedCalibrationBytes = 0;

  const trailerWindow = Math.max(0, rom.length - 2048);

  for (let start = 0; start < rom.length; start += blockSize) {
    const end = Math.min(rom.length, start + blockSize);
    const size = end - start;
    const st = blockStats(rom, start, end);
    const mapped = overlapsAnySpan(sortedSpans, start, end) > 0;

    let kind: RomRegionKind;
    if (mapped) {
      kind = 'calibration';
    } else if (st.isBlankFf) {
      kind = 'blank_erased';
    } else if (st.isBlankZero) {
      kind = 'blank_zero';
    } else if (st.isEncrypted) {
      kind = 'encrypted_or_compressed';
    } else if (start < 0x1000 && st.entropy < 6.8) {
      kind = 'boot_vectors';
    } else if (rom.length >= 65536 && start >= trailerWindow && st.entropy < 6.5) {
      kind = 'trailer_checksum';
    } else if (st.isDescriptor) {
      kind = 'descriptor_or_pointers';
    } else if (st.isMachineCode) {
      kind = 'code';
    } else {
      kind = 'calibration';
    }

    switch (kind) {
      case 'code':
      case 'boot_vectors':
        codeBytes += size;
        break;
      case 'calibration':
        calibrationBytes += size;
        if (!mapped) unmappedCalibrationBytes += size;
        break;
      case 'blank_erased':
      case 'blank_zero':
        blankBytes += size;
        break;
      case 'encrypted_or_compressed':
        encryptedBytes += size;
        break;
      case 'descriptor_or_pointers':
      case 'trailer_checksum':
        descriptorBytes += size;
        break;
    }

    rawCells.push({
      offset: start,
      size,
      kind,
      entropy: Math.round(st.entropy * 100) / 100,
      mapped,
    });
  }

  const regions: RomMemoryRegion[] = [];
  let curKind: RomRegionKind | null = null;
  let curStart = 0;
  let curEnd = 0;
  let entSum = 0;
  let byteSum = 0;

  const flush = (kind: RomRegionKind, start: number, end: number, avgE: number) => {
    regions.push({
      start,
      end,
      size: end - start,
      kind,
      avg_entropy: Math.round(avgE * 100) / 100,
      mapped_tables_count: overlapsAnySpan(sortedSpans, start, end),
      label: `${regionKindLabel(kind)} (0x${start.toString(16).toUpperCase()}..0x${end.toString(16).toUpperCase()})`,
    });
  };

  for (const cell of rawCells) {
    if (curKind === cell.kind) {
      curEnd = cell.offset + cell.size;
      entSum += cell.entropy * cell.size;
      byteSum += cell.size;
    } else {
      if (curKind !== null) {
        flush(curKind, curStart, curEnd, entSum / Math.max(1, byteSum));
      }
      curKind = cell.kind;
      curStart = cell.offset;
      curEnd = cell.offset + cell.size;
      entSum = cell.entropy * cell.size;
      byteSum = cell.size;
    }
  }
  if (curKind !== null) {
    flush(curKind, curStart, curEnd, entSum / Math.max(1, byteSum));
  }

  const mappedCalBytes = Math.max(0, calibrationBytes - unmappedCalibrationBytes);
  const mappedPct =
    calibrationBytes > 0 ? Math.min(100, (mappedCalBytes / calibrationBytes) * 100) : 0;

  return {
    rom_size: rom.length,
    block_size: blockSize,
    arch: 'none',
    inferred_flash_base: 0,
    code_bytes: codeBytes,
    calibration_bytes: calibrationBytes,
    blank_bytes: blankBytes,
    encrypted_bytes: encryptedBytes,
    descriptor_bytes: descriptorBytes,
    unmapped_calibration_bytes: unmappedCalibrationBytes,
    mapped_table_coverage_pct: Math.round(mappedPct * 10) / 10,
    regions,
    blocks: rawCells,
  };
}
