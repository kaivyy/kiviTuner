import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Cpu, Layers } from 'lucide-react';
import {
  regionKindLabel,
  type CpuArch,
  type RomBlockCell,
  type RomMemoryMap,
  type RomRegionKind,
} from '../../lib/memoryMapLocal';

export interface RomMemoryMapBarProps {
  memoryMap: RomMemoryMap | null;
  highlightOffset?: number | null;
  onJumpToOffset?: (offset: number, size: number) => void;
  onOpenMemoryMapView?: () => void;
  compact?: boolean;
}

export function formatCpuArchLabel(arch: CpuArch): string {
  switch (arch) {
    case 'tricore':
      return 'TriCore TC17xx/TC2xx/TC3xx';
    case 'power_pc_vle':
      return 'PowerPC MPC5xxx VLE';
    case 'power_pc_book_e':
      return 'PowerPC Book-E';
    case 'super_h':
      return 'Renesas SuperH SH705x';
    case 'rh850_v850':
      return 'Renesas RH850 / V850';
    case 'c166':
      return 'Infineon C166 / ST10';
    case 'arm_cortex':
      return 'ARM Cortex-M/R Thumb-2';
    case 'm68k':
      return 'Motorola 68000 / ColdFire';
    case 'none':
      return 'Generic / Unidentified Arch';
  }
}

export function regionToneClass(kind: RomRegionKind, mapped: boolean): string {
  if (mapped) return 'bg-kiviGreen hover:brightness-110';
  switch (kind) {
    case 'boot_vectors':
      return 'bg-kiviWarn/85 hover:brightness-110';
    case 'code':
      return 'bg-kiviMuted/70 hover:brightness-110';
    case 'calibration':
      return 'bg-kiviAccent hover:brightness-110';
    case 'descriptor_or_pointers':
      return 'bg-kiviAccent/60 hover:brightness-110';
    case 'encrypted_or_compressed':
      return 'bg-kiviRed/80 hover:brightness-110';
    case 'trailer_checksum':
      return 'bg-kiviWarn/65 hover:brightness-110';
    case 'blank_erased':
    case 'blank_zero':
      return 'bg-kiviBorder hover:brightness-110';
  }
}

interface MergedStripBlock {
  offset: number;
  size: number;
  kind: RomRegionKind;
  entropy: number;
  mapped: boolean;
}

function downsampleBlocks(blocks: RomBlockCell[], maxSegments = 220): MergedStripBlock[] {
  if (blocks.length <= maxSegments) {
    return blocks;
  }
  const step = Math.ceil(blocks.length / maxSegments);
  const out: MergedStripBlock[] = [];
  for (let i = 0; i < blocks.length; i += step) {
    const chunk = blocks.slice(i, i + step);
    const first = chunk[0];
    const last = chunk[chunk.length - 1];
    const anyMapped = chunk.some((b) => b.mapped);
    let totalEntropy = 0;
    let totalSize = 0;
    const priorityBlock =
      chunk.find((b) => b.mapped) ??
      chunk.find((b) => b.kind === 'calibration') ??
      chunk.find((b) => b.kind === 'encrypted_or_compressed') ??
      first;
    for (const c of chunk) {
      totalEntropy += c.entropy * c.size;
      totalSize += c.size;
    }
    out.push({
      offset: first.offset,
      size: last.offset + last.size - first.offset,
      kind: priorityBlock.kind,
      entropy: totalSize > 0 ? totalEntropy / totalSize : first.entropy,
      mapped: anyMapped,
    });
  }
  return out;
}

interface MemoryMapSegmentsProps {
  segments: MergedStripBlock[];
  totalSize: number;
  compact: boolean;
  highlightOffset: number | null;
  onHoverBlock: (seg: MergedStripBlock | null) => void;
  onJumpToOffset?: (offset: number, size: number) => void;
}

const MemoryMapSegments = React.memo<MemoryMapSegmentsProps>(
  ({ segments, totalSize, compact, highlightOffset, onHoverBlock, onJumpToOffset }) => {
    const stripRef = useRef<HTMLDivElement | null>(null);
    const lastPointerXRef = useRef<number | null>(null);
    const lastHoveredOffsetRef = useRef<number | null>(null);
    const showSeparators = segments.length <= 48;

    const bounds = useMemo(() => {
      const out: Array<{ startRatio: number; endRatio: number; seg: MergedStripBlock }> = [];
      let acc = 0;
      for (const seg of segments) {
        const w = totalSize > 0 ? seg.size / totalSize : 0;
        out.push({ startRatio: acc, endRatio: acc + w, seg });
        acc += w;
      }
      return out;
    }, [segments, totalSize]);

    const emitHover = useCallback(
      (seg: MergedStripBlock | null) => {
        const nextOffset = seg ? seg.offset : null;
        if (lastHoveredOffsetRef.current === nextOffset) return;
        lastHoveredOffsetRef.current = nextOffset;
        onHoverBlock(seg);
      },
      [onHoverBlock]
    );

    const resolveAtClientX = useCallback(
      (clientX: number): MergedStripBlock | null => {
        const el = stripRef.current;
        if (!el || bounds.length === 0) return null;
        const rect = el.getBoundingClientRect();
        if (rect.width <= 0 || clientX < rect.left || clientX > rect.right) {
          return null;
        }
        const ratio = Math.min(0.999999, Math.max(0, (clientX - rect.left) / rect.width));
        for (const entry of bounds) {
          if (ratio >= entry.startRatio && ratio < entry.endRatio) {
            return entry.seg;
          }
        }
        return bounds[bounds.length - 1]?.seg ?? null;
      },
      [bounds]
    );

    useEffect(() => {
      const el = stripRef.current;
      if (!el || typeof ResizeObserver === 'undefined') return;
      const observer = new ResizeObserver(() => {
        if (lastPointerXRef.current === null) return;
        const hit = resolveAtClientX(lastPointerXRef.current);
        if (hit) {
          emitHover(hit);
        }
      });
      observer.observe(el);
      return () => observer.disconnect();
    }, [emitHover, resolveAtClientX]);

    return (
      <div
        ref={stripRef}
        className={`relative flex w-full overflow-hidden rounded border border-kiviBorder bg-kiviBg ${
          compact ? 'h-2.5' : 'h-4'
        }`}
        role="group"
        aria-label="Interactive ROM region overview bar"
        onPointerMove={(e) => {
          lastPointerXRef.current = e.clientX;
          const hit = resolveAtClientX(e.clientX);
          if (hit) emitHover(hit);
        }}
        onPointerLeave={() => {
          lastPointerXRef.current = null;
          emitHover(null);
        }}
        onMouseOut={(e) => {
          const related = e.relatedTarget as Node | null;
          if (!related || !e.currentTarget.contains(related)) {
            lastPointerXRef.current = null;
            emitHover(null);
          }
        }}
      >
        {segments.map((seg) => {
          const widthPct = totalSize > 0 ? (seg.size / totalSize) * 100 : 0;
          const isCursorHere =
            highlightOffset !== null &&
            highlightOffset >= seg.offset &&
            highlightOffset < seg.offset + seg.size;
          return (
            <button
              key={seg.offset}
              type="button"
              onMouseEnter={() => emitHover(seg)}
              onFocus={() => emitHover(seg)}
              onBlur={() => emitHover(null)}
              onClick={() => onJumpToOffset?.(seg.offset, seg.size)}
              style={{ width: `${widthPct}%` }}
              title={`0x${seg.offset.toString(16).toUpperCase()} - ${
                seg.mapped ? 'Mapped Table' : regionKindLabel(seg.kind)
              } (Entropy ${seg.entropy.toFixed(2)})`}
              aria-label={`ROM offset 0x${seg.offset.toString(16).toUpperCase()}, ${
                seg.mapped ? 'Mapped Table' : regionKindLabel(seg.kind)
              }`}
              className={`h-full min-w-0 cursor-pointer transition-opacity hover:z-10 hover:ring-1 hover:ring-inset hover:ring-kiviInk/80 focus-visible:z-10 focus-visible:outline-2 focus-visible:outline-kiviInk ${
                showSeparators ? 'border-r border-kiviBorder/40 last:border-r-0' : ''
              } ${regionToneClass(seg.kind, seg.mapped)} ${
                isCursorHere ? 'ring-2 ring-inset ring-kiviInk' : ''
              }`}
            />
          );
        })}
      </div>
    );
  }
);
MemoryMapSegments.displayName = 'MemoryMapSegments';

export const RomMemoryMapBar: React.FC<RomMemoryMapBarProps> = ({
  memoryMap,
  highlightOffset = null,
  onJumpToOffset,
  onOpenMemoryMapView,
  compact = false,
}) => {
  const [hoveredBlock, setHoveredBlock] = useState<MergedStripBlock | null>(null);

  const segments = useMemo(
    () => (memoryMap ? downsampleBlocks(memoryMap.blocks, compact ? 160 : 240) : []),
    [memoryMap, compact]
  );

  if (!memoryMap || memoryMap.rom_size === 0) return null;

  const totalSize = memoryMap.rom_size;
  const readoutText = hoveredBlock
    ? `0x${hoveredBlock.offset.toString(16).toUpperCase()} (${(
        hoveredBlock.size / 1024
      ).toFixed(1)} KiB) | ${
        hoveredBlock.mapped ? 'Mapped Table' : regionKindLabel(hoveredBlock.kind)
      } | H=${hoveredBlock.entropy.toFixed(2)}`
    : highlightOffset !== null
      ? `Cursor 0x${highlightOffset.toString(16).toUpperCase()}`
      : `${(totalSize / 1024).toFixed(0)} KiB | Click bar to jump`;

  return (
    <div
      data-testid="rom-memory-map-bar"
      className="flex min-w-0 flex-col gap-1.5 rounded-md border border-kiviBorder/70 bg-kiviSurface px-2.5 py-2 text-[11px]"
    >
      <div className="flex h-6 min-w-0 flex-nowrap items-center justify-between gap-2">
        <div className="flex min-w-0 flex-nowrap items-center gap-2 overflow-hidden">
          <span className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap font-semibold text-kiviInk">
            <Layers className="h-3.5 w-3.5 text-kiviAccent" />
            <span>ROM Layout</span>
          </span>
          {memoryMap.arch !== 'none' && (
            <span className="inline-flex min-w-0 max-w-[14rem] items-center gap-1 truncate rounded border border-kiviBorder bg-kiviBg px-1.5 py-0.5 font-sans text-[10px] text-kiviSecondary">
              <Cpu className="h-3 w-3 shrink-0 text-kiviAccent" />
              <span className="truncate">{formatCpuArchLabel(memoryMap.arch)}</span>
            </span>
          )}
          <span className="hidden sm:inline shrink-0 whitespace-nowrap font-sans text-[10px] tabular-nums text-kiviMuted">
            Mapped {memoryMap.mapped_table_coverage_pct.toFixed(1)}% of Cal
          </span>
        </div>

        {onOpenMemoryMapView && (
          <button
            type="button"
            onClick={onOpenMemoryMapView}
            className="shrink-0 whitespace-nowrap cursor-pointer rounded border border-kiviBorder bg-kiviBg px-2 py-0.5 text-[10px] font-medium text-kiviInk hover:border-kiviAccent/60 hover:bg-kiviElevated focus-visible:outline-2 focus-visible:outline-kiviAccent"
          >
            Memory Map
          </button>
        )}
      </div>

      {/* Dedicated single-line fixed-height status strip prevents hover wrapping/flicker */}
      <div
        data-testid="rom-memory-map-readout"
        className="h-4 w-full min-w-0 truncate whitespace-nowrap font-sans text-[10px] leading-4 tabular-nums text-kiviSecondary"
        title={readoutText}
      >
        <span className={hoveredBlock ? 'text-kiviInk' : 'text-kiviSecondary'}>{readoutText}</span>
      </div>

      <MemoryMapSegments
        segments={segments}
        totalSize={totalSize}
        compact={compact}
        highlightOffset={highlightOffset}
        onHoverBlock={setHoveredBlock}
        onJumpToOffset={onJumpToOffset}
      />

      {!compact && (
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-[10px] text-kiviMuted">
          <span className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap">
            <span className="h-2 w-2 shrink-0 rounded-sm bg-kiviGreen" /> Mapped Tables
          </span>
          <span className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap">
            <span className="h-2 w-2 shrink-0 rounded-sm bg-kiviAccent" /> Unmapped Calibration
          </span>
          <span className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap">
            <span className="h-2 w-2 shrink-0 rounded-sm bg-kiviMuted/70" /> Code
          </span>
          <span className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap">
            <span className="h-2 w-2 shrink-0 rounded-sm bg-kiviWarn/85" /> Boot / Checksum
          </span>
          <span className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap">
            <span className="h-2 w-2 shrink-0 rounded-sm bg-kiviRed/80" /> Encrypted / Compressed
          </span>
          <span className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap">
            <span className="h-2 w-2 shrink-0 rounded-sm bg-kiviBorder" /> Blank
          </span>
        </div>
      )}
    </div>
  );
};
