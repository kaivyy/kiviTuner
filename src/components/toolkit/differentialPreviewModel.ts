import type { FlashBlockEntry, FlashTargetReport } from '../../lib/bridge/romBridge.ts';

export interface FlashSiliconPreset {
  chipId: number;
  hexId: string;
  label: string;
}

export const FLASH_SILICON_PRESETS: readonly FlashSiliconPreset[] = [
  { chipId: 0x00892274, hexId: '0x00892274', label: 'Intel 28F200BX (256 KiB Bottom-Boot)' },
  { chipId: 0x00894471, hexId: '0x00894471', label: 'Intel 28F400B (512 KiB Bottom-Boot)' },
  { chipId: 0x00012258, hexId: '0x00012258', label: 'AMD Am29F400BT (512 KiB Top-Boot)' },
  { chipId: 0x000122d7, hexId: '0x000122D7', label: 'AMD Am29F800BB (1024 KiB Bottom-Boot)' },
];

export interface SiliconPartitionGap {
  gapStart: number;
  gapEnd: number;
  gapBytes: number;
}

export interface FlashSiliconGapSummary {
  mappedBytes: number;
  unmappedBytes: number;
  gaps: SiliconPartitionGap[];
  hasPartitionGap: boolean;
  warningMessage: string | null;
}

export function parseJedecChipIdHex(text: string): number | null {
  const clean = text.trim().replace(/^0x/i, '');
  if (!/^[0-9a-f]{1,8}$/i.test(clean)) return null;
  const parsed = Number.parseInt(clean, 16);
  return Number.isInteger(parsed) && parsed > 0 ? parsed >>> 0 : null;
}

/**
 * Inspects NOR flash descriptor blocks for non-contiguous address ranges or
 * under-mapped total chip capacity (for example AMD Am29F400BT `0x40000..0x70000`).
 */
export function analyzeFlashSiliconGaps(target: FlashTargetReport): FlashSiliconGapSummary {
  const sorted = [...target.blocks].sort((a, b) => a.start_address - b.start_address);
  let mappedBytes = 0;
  let cursor = 0;
  const gaps: SiliconPartitionGap[] = [];

  for (const blk of sorted) {
    if (blk.start_address > cursor) {
      gaps.push({
        gapStart: cursor,
        gapEnd: blk.start_address,
        gapBytes: blk.start_address - cursor,
      });
    }
    mappedBytes += blk.length;
    const end = blk.start_address + blk.length;
    if (end > cursor) cursor = end;
  }

  if (cursor < target.total_size_bytes) {
    gaps.push({
      gapStart: cursor,
      gapEnd: target.total_size_bytes,
      gapBytes: target.total_size_bytes - cursor,
    });
  }

  const unmappedBytes = Math.max(0, target.total_size_bytes - mappedBytes);
  const hasPartitionGap = gaps.length > 0 || unmappedBytes > 0;
  let warningMessage: string | null = null;

  if (hasPartitionGap) {
    const gapRanges = gaps
      .map(
        (g) =>
          `0x${g.gapStart.toString(16).toUpperCase()}..0x${g.gapEnd.toString(16).toUpperCase()} (${Math.round(g.gapBytes / 1024)} KiB)`
      )
      .join(', ');
    warningMessage =
      `Descriptor blocks sum to ${mappedBytes.toLocaleString()} B out of ${target.total_size_bytes.toLocaleString()} B` +
      (gapRanges ? ` — unmapped partition gap: ${gapRanges}` : '') +
      '. Sequential differential preview covers only declared sector sizes; verify bootloader layout before bench programming.';
  }

  return {
    mappedBytes,
    unmappedBytes,
    gaps,
    hasPartitionGap,
    warningMessage,
  };
}

/** Derives sequential sector lengths for `DifferentialFlashPlanner` from silicon blocks. */
export function sectorSizesFromFlashBlocks(blocks: readonly FlashBlockEntry[]): number[] {
  return blocks
    .map((b) => Math.max(0, Math.trunc(b.length)))
    .filter((len) => len > 0);
}
