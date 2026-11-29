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
  | 'arm_cortex'
  | 'm68k'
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
      return 'Encrypted / Compressed';
    case 'descriptor_or_pointers':
      return 'Pointer & Descriptor Tables';
    case 'trailer_checksum':
      return 'Checksum & Trailer';
  }
}

export function mapSpansFromDefs(maps: MapDef[], romLength: number): Array<[number, number]> {
  const spans: Array<[number, number]> = [];
  for (const m of maps) {
    const elem = Math.max(1, dtypeByteSize(m.dtype));
    const rows = Math.max(1, m.rows);
    const cols = Math.max(1, m.cols);
    const majorStride = m.major_stride_bits ?? 0;
    const minorStride = m.minor_stride_bits ?? 0;
    let bytesLen: number;
    if (majorStride === 0 && minorStride === 0) {
      bytesLen = rows * cols * elem;
    } else {
      const majorCount = m.column_major ? cols : rows;
      const minorCount = m.column_major ? rows : cols;
      const minorBytes = Math.floor(Math.max(minorStride, elem * 8) / 8);
      const majorBytes = Math.floor(Math.max(majorStride, minorCount * minorBytes * 8) / 8);
      bytesLen = Math.max(elem, majorCount * majorBytes);
    }
    if (m.address >= 0 && m.address < romLength && bytesLen > 0) {
      const end = Math.min(romLength, m.address + bytesLen);
      if (end > m.address) {
        spans.push([m.address, end]);
      }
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

function u16Le(rom: Uint8Array, off: number): number {
  return rom[off] | (rom[off + 1] << 8);
}

function u32Be(rom: Uint8Array, off: number): number {
  return ((rom[off] << 24) | (rom[off + 1] << 16) | (rom[off + 2] << 8) | rom[off + 3]) >>> 0;
}

function u32Le(rom: Uint8Array, off: number): number {
  return (rom[off] | (rom[off + 1] << 8) | (rom[off + 2] << 16) | (rom[off + 3] << 24)) >>> 0;
}

function collectCodeWindows(rom: Uint8Array): Array<[number, number]> {
  const n = rom.length;
  if (n < 16) return [];
  const step = 512;
  const out: Array<[number, number]> = [];
  let wStart: number | null = null;
  for (let p = 0; p < n; p += step) {
    const end = Math.min(n, p + step);
    const first = rom[p];
    let uniform = first === 0xff || first === 0x00 || first === 0xc3;
    if (uniform) {
      for (let i = p + 1; i < end; i++) {
        if (rom[i] !== first) {
          uniform = false;
          break;
        }
      }
    }
    if (!uniform) {
      if (wStart === null) wStart = p;
    } else if (wStart !== null) {
      if (p > wStart + 8) out.push([wStart, p]);
      wStart = null;
    }
  }
  if (wStart !== null && n > wStart + 8) out.push([wStart, n]);
  return out;
}

function detectCpuArchLocal(rom: Uint8Array, windows: Array<[number, number]>): CpuArch {
  if (windows.length === 0) return 'none';
  let tricore = 0;
  let ppcVle = 0;
  let ppcBooke = 0;
  let superhRtsNop = 0;
  let superhPcrel = 0;
  let v850 = 0;
  let c166 = 0;
  let armCortex = 0;
  let m68k = 0;

  for (const [start, end] of windows) {
    let off = (start + 1) & ~1;
    const limit = Math.max(off, end - 12);
    while (off < limit) {
      if (
        rom[off] === rom[off + 1] &&
        rom[off + 1] === rom[off + 2] &&
        rom[off + 2] === rom[off + 3]
      ) {
        off += 4;
        continue;
      }

      if (off + 8 <= end) {
        const w0Le = u32Le(rom, off);
        if ((w0Le & 0x0ff) === 0x091 && ((w0Le >>> 8) & 0xf) === 0) {
          const reg = (w0Le >>> 28) & 0xf;
          const w1Le = u32Le(rom, off + 4);
          const op1 = w1Le & 0xff;
          if ((op1 === 0xd9 || op1 === 0x19 || op1 === 0x39 || op1 === 0xc9) && ((w1Le >>> 12) & 0xf) === reg) {
            tricore += 1;
          }
        }

        const w0Be = u32Be(rom, off);
        if (w0Be >>> 26 === 28 && ((w0Be >>> 11) & 0x1f) === 28) {
          const rD = (w0Be >>> 21) & 0x1f;
          if (rD !== 0) {
            for (const delta of [4, 6, 8, 10]) {
              if (off + delta + 4 <= end) {
                const w1Be = u32Be(rom, off + delta);
                const p1 = w1Be >>> 26;
                const hit =
                  (p1 === 28 && ((w1Be >>> 11) & 0x1f) === 24 && ((w1Be >>> 21) & 0x1f) === rD) ||
                  (p1 === 4 && ((w1Be >>> 16) & 0x1f) === rD) ||
                  ((p1 === 0x12 || p1 === 0x14 || p1 === 0x16) && ((w1Be >>> 16) & 0x1f) === rD);
                if (hit) {
                  ppcVle += 1;
                  break;
                }
              }
            }
          }
        }

        if ((off & 3) === 0) {
          if (w0Be >>> 26 === 15 && ((w0Be >>> 16) & 0x1f) === 0) {
            const rD = (w0Be >>> 21) & 0x1f;
            if (rD !== 0) {
              const p1 = u32Be(rom, off + 4) >>> 26;
              if ((p1 === 14 || p1 === 24) && ((u32Be(rom, off + 4) >>> 16) & 0x1f) === rD) {
                ppcBooke += 1;
              }
            }
          }
          if (w0Be === 0x4e800020) ppcBooke += 1;
        }

        const h0 = u16Le(rom, off);
        if (((h0 >>> 5) & 0x3f) === 0x32 && (h0 & 0x1f) === 0) {
          const rW = (h0 >>> 11) & 0x1f;
          if (rW !== 0) {
            const h2 = u16Le(rom, off + 4);
            const op2 = (h2 >>> 5) & 0x3f;
            if ((op2 === 0x31 || (op2 >= 0x38 && op2 <= 0x3b)) && (h2 & 0x1f) === rW) {
              v850 += 1;
            }
          }
        }
        if (u16Le(rom, off + 2) === 0x007f && (rom[off + 1] & 0xfe) === 0x06) {
          v850 += 1;
        }
      }

      if (off + 4 <= end && rom[off] === 0x00 && rom[off + 1] === 0x0b && rom[off + 2] === 0x00 && rom[off + 3] === 0x09) {
        superhRtsNop += 1;
      } else if ((rom[off] & 0xf0) === 0xd0) {
        const lit = (off & ~3) + 4 + rom[off + 1] * 4;
        if (lit + 4 <= rom.length) {
          const target = u32Be(rom, lit);
          if (target >= 0x400 && target < rom.length && lit + 6 <= rom.length) {
            const nextHi = rom[off + 2] >>> 4;
            if (nextHi === 0xd || nextHi === 0x4 || nextHi === 0xb) {
              superhPcrel += 1;
            }
          }
        }
      }

      if (
        off + 4 <= end &&
        ((rom[off] === 0xdb && rom[off + 1] === 0x00) || (rom[off] === 0xcb && rom[off + 1] === 0x00)) &&
        (rom[off + 2] === 0xe6 || rom[off + 2] === 0xf2 || rom[off + 2] === 0xca || rom[off + 2] === 0x88)
      ) {
        c166 += 1;
      }
      if (off + 8 <= end && rom[off] === 0xe6 && rom[off + 1] >>> 4 === 0xf && rom[off + 4] === 0xf2) {
        c166 += 1;
      }

      if (off + 8 <= end) {
        const mw0 = u16Le(rom, off);
        const mw1 = u16Le(rom, off + 2);
        const mt0 = u16Le(rom, off + 4);
        const mt1 = u16Le(rom, off + 6);
        if (
          (mw0 & 0xfbf0) === 0xf240 &&
          (mw1 & 0x8000) === 0 &&
          (mt0 & 0xfbf0) === 0xf2c0 &&
          (mt1 & 0x8000) === 0 &&
          ((mw1 >>> 8) & 0xf) === ((mt1 >>> 8) & 0xf)
        ) {
          armCortex += 1;
        }
        const m68 = (rom[off] << 8) | rom[off + 1];
        if ((m68 & 0xf1ff) === 0x41f9 || (m68 & 0xf1ff) === 0x207c || m68 === 0x4eb9 || m68 === 0x4ef9) {
          const ptr = u32Be(rom, off + 2);
          const nextHw = (rom[off + 6] << 8) | rom[off + 7];
          if (ptr >= 0x100 && ptr < Math.max(rom.length, 0x00400000) && (ptr & 1) === 0 && ((nextHw & 0xf1ff) === 0x41f9 || (nextHw & 0xf1ff) === 0x207c || nextHw === 0x4e75 || nextHw === 0x4eb9)) {
            m68k += 1;
          }
        }
      }

      off += 2;
    }
  }

  const minShRts = rom.length < 65536 ? 2 : 6;
  const superhVotes = superhRtsNop >= minShRts ? superhRtsNop + superhPcrel : 0;
  const minThreshold = rom.length < 65536 ? 4 : 20;

  const candidates: Array<[CpuArch, number]> = [
    ['tricore', tricore],
    ['power_pc_vle', ppcVle],
    ['power_pc_book_e', ppcBooke],
    ['super_h', superhVotes],
    ['rh850_v850', v850],
    ['c166', c166],
    ['arm_cortex', armCortex],
    ['m68k', m68k],
  ];

  let bestArch: CpuArch = 'none';
  let bestCount = minThreshold - 1;
  for (const [arch, count] of candidates) {
    if (count > bestCount) {
      bestCount = count;
      bestArch = arch;
    }
  }
  return bestArch;
}

function countBlockPointers(rom: Uint8Array, start: number, end: number, flashBase: number): number {
  if (end - start < 16) return 0;
  let hitsBe = 0;
  let hitsLe = 0;
  let prevBe = -1;
  let prevLe = -1;
  for (let o = start; o + 4 <= end; o += 4) {
    const be = u32Be(rom, o);
    const le = u32Le(rom, o);
    const beMapped = flashBase > 0 && be >= flashBase ? be - flashBase : be;
    const leMapped = flashBase > 0 && le >= flashBase ? le - flashBase : le;
    if (beMapped >= 0x400 && beMapped < rom.length && be !== prevBe) {
      hitsBe += 1;
      prevBe = be;
    }
    if (leMapped >= 0x400 && leMapped < rom.length && le !== prevLe) {
      hitsLe += 1;
      prevLe = le;
    }
  }
  return Math.max(hitsBe, hitsLe);
}

function blockStats(rom: Uint8Array, start: number, end: number, flashBase: number) {
  const n = end - start;
  const counts = new Int32Array(256);
  let maxC = 0;
  let domByte = 0xff;
  let diffSumU8 = 0;

  for (let i = start; i < end; i++) {
    const b = rom[i];
    const c = (counts[b] += 1);
    if (c > maxC) {
      maxC = c;
      domByte = b;
    }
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

  const isBlank = maxC * 100 > n * 92 || entropy < 0.75;
  const isBlankFf = isBlank && domByte === 0xff;
  const isBlankZero = isBlank && (domByte === 0x00 || entropy < 0.75);
  const isEncrypted =
    entropy >= 7.48 &&
    meanDeltaU8 >= 78 &&
    meanDeltaU16Le >= 16000 &&
    meanDeltaU16Be >= 16000;
  const isMachineCode =
    !isEncrypted &&
    entropy > 6.95 &&
    meanDeltaU8 > 72 &&
    meanDeltaU16Le > 6500 &&
    meanDeltaU16Be > 6500;

  const ptrHits = countBlockPointers(rom, start, end, flashBase);

  return {
    entropy,
    meanDeltaU8,
    isBlankFf,
    isBlankZero,
    isEncrypted,
    isMachineCode,
    ptrHits,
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
  const windows = collectCodeWindows(rom);
  const arch = detectCpuArchLocal(rom, windows);
  const inferredFlashBase = arch === 'tricore' ? 0x80000000 : 0;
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
    const st = blockStats(rom, start, end, inferredFlashBase);
    const mapped = overlapsAnySpan(sortedSpans, start, end) > 0;

    let kind: RomRegionKind;
    if (st.isBlankFf) {
      kind = 'blank_erased';
    } else if (st.isBlankZero) {
      kind = 'blank_zero';
    } else if (mapped) {
      kind = 'calibration';
    } else if (st.isEncrypted) {
      kind = 'encrypted_or_compressed';
    } else if (start < 0x1000 && st.entropy < 6.8) {
      kind = 'boot_vectors';
    } else if (rom.length >= 65536 && start >= trailerWindow && st.ptrHits === 0 && st.entropy < 6.5) {
      kind = 'trailer_checksum';
    } else if (st.ptrHits >= 16 && !st.isMachineCode) {
      kind = 'descriptor_or_pointers';
    } else if (st.isMachineCode) {
      kind = 'code';
    } else if (arch !== 'none' && st.ptrHits >= 4 && st.entropy >= 5.2 && st.meanDeltaU8 >= 56) {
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

  const targetCells = 512;
  let uiBlockSize = blockSize;
  let blocks = rawCells;
  if (rawCells.length > targetCells) {
    const group = Math.ceil(rawCells.length / targetCells);
    uiBlockSize = blockSize * group;
    const downsampled: RomBlockCell[] = [];
    for (let i = 0; i < rawCells.length; i += group) {
      const ch = rawCells.slice(i, i + group);
      const offset = ch[0].offset;
      let size = 0;
      let mapped = false;
      let entWeighted = 0;
      let calKind: RomRegionKind | null = null;
      let codeKind: RomRegionKind | null = null;
      for (const c of ch) {
        size += c.size;
        if (c.mapped) mapped = true;
        entWeighted += c.entropy * c.size;
        if (c.kind === 'calibration' && !calKind) calKind = c.kind;
        if (c.kind === 'code' && !codeKind) codeKind = c.kind;
      }
      downsampled.push({
        offset,
        size,
        kind: calKind ?? codeKind ?? ch[0].kind,
        entropy: Math.round((entWeighted / Math.max(1, size)) * 100) / 100,
        mapped,
      });
    }
    blocks = downsampled;
  }

  const mappedCalBytes = Math.max(0, calibrationBytes - unmappedCalibrationBytes);
  const mappedPct =
    calibrationBytes > 0 ? Math.min(100, (mappedCalBytes / calibrationBytes) * 100) : 0;

  return {
    rom_size: rom.length,
    block_size: uiBlockSize,
    arch,
    inferred_flash_base: inferredFlashBase,
    code_bytes: codeBytes,
    calibration_bytes: calibrationBytes,
    blank_bytes: blankBytes,
    encrypted_bytes: encryptedBytes,
    descriptor_bytes: descriptorBytes,
    unmapped_calibration_bytes: unmappedCalibrationBytes,
    mapped_table_coverage_pct: Math.round(mappedPct * 10) / 10,
    regions,
    blocks,
  };
}
