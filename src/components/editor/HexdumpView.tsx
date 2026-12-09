/**
 * Virtualized hex viewer with 4 KiB LRU window cache, pattern search,
 * live multi-type data inspector strip, byte selection, and race-safe async paging.
 */

import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  findAdjacentMark,
  findContainingMark,
  formatHexCellValue,
  formatOffset,
  hexWordByteSize,
  hasWildcardHexTokens,
  isMarked,
  parseAddress,
  parseHexCellEdit,
  parseHexMaskedSearchQuery,
  parseHexSearchQuery,
  printable,
  type HexNumberFormat,
  type HexWordMode,
  type MarkedRange,
} from './hexdumpModel';
import { HexdumpToolbar } from './HexdumpToolbar';
import type { DType, Endian } from '../../types/kivi';
import {
  bridgeReadOriginalRomWindow,
  bridgeReadRomWindow,
  bridgeSearchRomMaskedPattern,
  bridgeSearchRomPattern,
} from '../../lib/bridge/windowBridge';
import { byteRangesOverlap } from '../../stores/mapStoreState';
import { useMapStore } from '../../stores/useMapStore';
import { RomMemoryMapBar } from '../workspace/RomMemoryMapBar';

export interface HexCreateMapHint {
  dtype?: DType;
  endian?: Endian;
  factor?: number;
  offset?: number;
}

export interface HexdumpViewProps {
  data: Uint8Array | null;
  romSize?: number;
  romLoaded?: boolean;
  romRevision?: number;
  activeDocId?: string | null;
  /** Byte ranges to outline, e.g. discovered maps. */
  marks?: MarkedRange[];
  /** Rows to prefetch per virtual page step (retained for prop compatibility). */
  pageRows?: number;
  jumpAddress?: number | null;
  onCreateMapFromHex?: (
    startAddress: number,
    byteLength: number,
    hint?: HexCreateMapHint
  ) => void;
  onPatchByte?: (offset: number, value: number) => Promise<boolean> | boolean | void;
}

const ROW_HEIGHT = 22;
const OVERSCAN_ROWS = 12;
const PAGE_SIZE = 4096;
const MAX_CACHED_PAGES = 16;

export const HexdumpView: React.FC<HexdumpViewProps> = ({
  data,
  romSize: propRomSize,
  romLoaded = false,
  romRevision = 0,
  activeDocId = null,
  marks = [],
  pageRows = 64,
  jumpAddress = null,
  onCreateMapFromHex,
  onPatchByte,
}) => {
  const originalRomData = useMapStore((s) => s.originalRomData);
  const [bytesPerRow, setBytesPerRow] = useState<number>(16);
  const [wordMode, setWordMode] = useState<HexWordMode>('8bit');
  const [numFormat, setNumFormat] = useState<HexNumberFormat>('hex');
  const [signedMode, setSignedMode] = useState<boolean>(false);
  const [factorText, setFactorText] = useState<string>('1');
  const [offsetText, setOffsetText] = useState<string>('0');
  const [showDiffHighlight, setShowDiffHighlight] = useState<boolean>(true);
  const cellStep = hexWordByteSize(wordMode);
  const effectiveBytesPerRow = Math.max(cellStep, Math.ceil(bytesPerRow / cellStep) * cellStep);
  const parsedFactor = Number.parseFloat(factorText);
  const scaleFactor = Number.isFinite(parsedFactor) && Math.abs(parsedFactor) > 1e-12 ? parsedFactor : 1;
  const parsedOffset = Number.parseFloat(offsetText);
  const scaleOffset = Number.isFinite(parsedOffset) ? parsedOffset : 0;
  const formatOpts = useMemo(
    () => ({ signed: signedMode, factor: scaleFactor, offset: scaleOffset }),
    [signedMode, scaleFactor, scaleOffset]
  );
  const effectiveLength = data && data.length > 0 ? data.length : romLoaded ? propRomSize ?? 0 : 0;
  const totalRows = Math.ceil(effectiveLength / effectiveBytesPerRow);

  const scrollRef = useRef<HTMLDivElement | null>(null);
  const pagesRef = useRef<Map<number, Uint8Array>>(new Map());
  const inflightRef = useRef<Map<number, number>>(new Map());
  const origPagesRef = useRef<Map<number, Uint8Array>>(new Map());
  const origInflightRef = useRef<Map<number, number>>(new Map());
  const pageGenRef = useRef<number>(0);
  const prevRomRevisionRef = useRef<number>(romRevision);
  const searchSeqRef = useRef<number>(0);
  const committedEditRef = useRef<boolean>(false);

  const [viewportHeight, setViewportHeight] = useState(480);
  const [scrollTop, setScrollTop] = useState(0);
  const [cacheVersion, setCacheVersion] = useState(0);

  const [jumpText, setJumpText] = useState('0x000000');
  const memoryMap = useMapStore((s) => s.memoryMap);
  const [searchText, setSearchText] = useState('');
  const [searchHits, setSearchHits] = useState<number[]>([]);
  const [searchHitIdx, setSearchHitIdx] = useState(0);
  const [searchMessage, setSearchMessage] = useState<string | null>(null);
  const [editingCell, setEditingCell] = useState<{
    offset: number;
    value: string;
    initialValue: string;
    byteCount: 1 | 2 | 4;
  } | null>(null);
  const [cursorOffset, setCursorOffset] = useState<number>(0);
  const [selectionRange, setSelectionRange] = useState<{ start: number; end: number } | null>(null);
  const [inspectorEndian, setInspectorEndian] = useState<'big' | 'little'>('big');

  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    const updateHeight = () => {
      const h = el.clientHeight;
      if (h > 0) setViewportHeight(h);
    };
    updateHeight();
    const ro = new ResizeObserver(updateHeight);
    ro.observe(el);
    return () => {
      ro.disconnect();
      pageGenRef.current += 1;
      pagesRef.current.clear();
      inflightRef.current.clear();
      origPagesRef.current.clear();
      origInflightRef.current.clear();
    };
  }, []);

  useEffect(() => {
    prevRomRevisionRef.current = romRevision;
    pageGenRef.current += 1;
    pagesRef.current.clear();
    inflightRef.current.clear();
    origPagesRef.current.clear();
    origInflightRef.current.clear();
    setCacheVersion((v) => v + 1);
  }, [activeDocId, effectiveLength]);

  useEffect(() => {
    const isIncrementalStep = romRevision === prevRomRevisionRef.current + 1;
    prevRomRevisionRef.current = romRevision;
    pageGenRef.current += 1;
    inflightRef.current.clear();
    const dirtyRanges = useMapStore.getState().lastDirtyRanges;
    if (isIncrementalStep && dirtyRanges.length > 0) {
      for (const pageIdx of Array.from(pagesRef.current.keys())) {
        const pageStart = pageIdx * PAGE_SIZE;
        if (byteRangesOverlap([[pageStart, pageStart + PAGE_SIZE]], dirtyRanges)) {
          pagesRef.current.delete(pageIdx);
        }
      }
    } else {
      pagesRef.current.clear();
    }
    setCacheVersion((v) => v + 1);
  }, [data, romRevision]);

  useEffect(() => {
    const nextCap = Math.max(0, totalRows * ROW_HEIGHT - viewportHeight);
    if (scrollRef.current && scrollRef.current.scrollTop > nextCap) {
      scrollRef.current.scrollTop = nextCap;
    }
    setScrollTop((prev) => (prev > nextCap ? nextCap : prev));
  }, [effectiveLength, totalRows, viewportHeight]);

  const lastJumpedRef = useRef<{ docId: string | null; addr: number } | null>(null);

  useEffect(() => {
    searchSeqRef.current += 1;
    setSearchHits([]);
    setSearchHitIdx(0);
    setSearchMessage(null);
    setEditingCell(null);
    setSelectionRange(null);
  }, [activeDocId, effectiveLength]);

  useEffect(() => {
    setScrollTop(0);
    if (scrollRef.current) {
      scrollRef.current.scrollTop = 0;
    }
    setCursorOffset(0);
    setJumpText('0x000000');
    lastJumpedRef.current = null;
  }, [activeDocId]);

  const firstVisibleRow = Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN_ROWS);
  const visibleRowCount = Math.max(1, Math.ceil(viewportHeight / ROW_HEIGHT) + OVERSCAN_ROWS * 2);
  const lastVisibleRow = Math.min(Math.max(0, totalRows - 1), firstVisibleRow + visibleRowCount);

  useEffect(() => {
    if (effectiveLength === 0) return;
    const gen = pageGenRef.current;
    const startByte = firstVisibleRow * effectiveBytesPerRow;
    const endByte = Math.min(effectiveLength, (lastVisibleRow + 1) * effectiveBytesPerRow);
    const startPage = Math.floor(startByte / PAGE_SIZE);
    const endPage = Math.floor(Math.max(0, endByte - 1) / PAGE_SIZE);
    const neededPages: number[] = [];

    for (let p = startPage; p <= endPage; p++) {
      neededPages.push(p);
    }
    if ((endPage + 1) * PAGE_SIZE < effectiveLength) {
      neededPages.push(endPage + 1);
    }

    for (const pageIdx of neededPages) {
      if (
        (!data || data.length === 0) &&
        !pagesRef.current.has(pageIdx) &&
        inflightRef.current.get(pageIdx) !== gen
      ) {
        inflightRef.current.set(pageIdx, gen);
        const offset = pageIdx * PAGE_SIZE;
        const length = Math.min(PAGE_SIZE, effectiveLength - offset);
        void bridgeReadRomWindow(offset, length, data)
          .then((bytes) => {
            if (gen !== pageGenRef.current) return;
            const map = pagesRef.current;
            if (map.has(pageIdx)) map.delete(pageIdx);
            map.set(pageIdx, bytes);
            while (map.size > MAX_CACHED_PAGES) {
              const oldestKey = map.keys().next().value;
              if (oldestKey === undefined) break;
              map.delete(oldestKey);
            }
            setCacheVersion((v) => v + 1);
          })
          .catch((err) => {
            if (gen === pageGenRef.current) {
              console.warn('Hex window read failed:', err);
            }
          })
          .finally(() => {
            if (inflightRef.current.get(pageIdx) === gen) {
              inflightRef.current.delete(pageIdx);
            }
          });
      }

      if (
        showDiffHighlight &&
        romLoaded &&
        !originalRomData &&
        !origPagesRef.current.has(pageIdx) &&
        origInflightRef.current.get(pageIdx) !== gen
      ) {
        origInflightRef.current.set(pageIdx, gen);
        const offset = pageIdx * PAGE_SIZE;
        const length = Math.min(PAGE_SIZE, effectiveLength - offset);
        void bridgeReadOriginalRomWindow(offset, length, null)
          .then((bytes) => {
            if (gen !== pageGenRef.current) return;
            const map = origPagesRef.current;
            if (map.has(pageIdx)) map.delete(pageIdx);
            map.set(pageIdx, bytes);
            while (map.size > MAX_CACHED_PAGES) {
              const oldestKey = map.keys().next().value;
              if (oldestKey === undefined) break;
              map.delete(oldestKey);
            }
            setCacheVersion((v) => v + 1);
          })
          .catch((err) => {
            if (gen === pageGenRef.current) {
              console.warn('Hex window read failed:', err);
            }
          })
          .finally(() => {
            if (origInflightRef.current.get(pageIdx) === gen) {
              origInflightRef.current.delete(pageIdx);
            }
          });
      }
    }
  }, [effectiveLength, firstVisibleRow, lastVisibleRow, data, romRevision, activeDocId, showDiffHighlight, romLoaded, originalRomData]);

  const readCachedByte = useCallback(
    (offset: number): number | null => {
      if (offset < 0 || offset >= effectiveLength) return null;
      if (data && offset < data.length) {
        return data[offset];
      }
      const pageIdx = Math.floor(offset / PAGE_SIZE);
      const page = pagesRef.current.get(pageIdx);
      if (!page) return null;
      const inPage = offset - pageIdx * PAGE_SIZE;
      return inPage >= 0 && inPage < page.length ? page[inPage] : null;
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [data, cacheVersion, effectiveLength]
  );

  const readCachedOrigByte = useCallback(
    (offset: number): number | undefined => {
      if (offset < 0 || offset >= effectiveLength) return undefined;
      if (originalRomData && offset < originalRomData.length) {
        return originalRomData[offset];
      }
      const pageIdx = Math.floor(offset / PAGE_SIZE);
      const page = origPagesRef.current.get(pageIdx);
      if (!page) return undefined;
      const inPage = offset - pageIdx * PAGE_SIZE;
      return inPage >= 0 && inPage < page.length ? page[inPage] : undefined;
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [originalRomData, cacheVersion, effectiveLength]
  );

  const visibleRows = useMemo(() => {
    if (effectiveLength === 0 || totalRows === 0) return [];
    const step = cellStep;
    const rows: Array<{
      offset: number;
      marked: boolean;
      cells: Array<{
        offset: number;
        bytes: Array<number | null>;
        marked: boolean;
        modified: boolean;
        origBytes: number[];
      }>;
      ascii: string;
    }> = [];

    for (let rowIdx = firstVisibleRow; rowIdx <= lastVisibleRow; rowIdx++) {
      const offset = rowIdx * effectiveBytesPerRow;
      const rowEnd = Math.min(offset + effectiveBytesPerRow, effectiveLength);
      const cells: Array<{
        offset: number;
        bytes: Array<number | null>;
        marked: boolean;
        modified: boolean;
        origBytes: number[];
      }> = [];
      let ascii = '';
      let anyMarked = false;

      for (let i = 0; i < rowEnd - offset; i += step) {
        const bOff = offset + i;
        const count = Math.min(step, rowEnd - bOff);
        const cellBytes: Array<number | null> = [];
        let marked = false;
        const origBytes: number[] = [];
        let modified = false;

        for (let k = 0; k < count; k++) {
          const byteOff = bOff + k;
          const curVal = readCachedByte(byteOff);
          cellBytes.push(curVal);
          if (isMarked(byteOff, marks)) marked = true;
          const origVal = readCachedOrigByte(byteOff);
          if (origVal !== undefined) origBytes.push(origVal);
          if (showDiffHighlight && origVal !== undefined && curVal !== null && origVal !== curVal) {
            modified = true;
          }
          ascii += curVal === null ? ' ' : printable(curVal);
        }
        if (marked) anyMarked = true;
        cells.push({ offset: bOff, bytes: cellBytes, marked, modified, origBytes });
      }

      rows.push({ offset, marked: anyMarked, cells, ascii });
    }
    return rows;
  }, [
    effectiveLength,
    totalRows,
    firstVisibleRow,
    lastVisibleRow,
    effectiveBytesPerRow,
    cellStep,
    marks,
    readCachedByte,
    readCachedOrigByte,
    showDiffHighlight,
  ]);

  const jumpToOffset = useCallback(
    (addr: number) => {
      const clamped = Math.max(0, Math.min(addr, Math.max(0, effectiveLength - 1)));
      const row = Math.max(0, Math.min(Math.floor(clamped / effectiveBytesPerRow), Math.max(0, totalRows - 1)));
      const targetTop = row * ROW_HEIGHT;
      if (scrollRef.current) {
        scrollRef.current.scrollTop = targetTop;
      }
      setScrollTop(targetTop);
      setCursorOffset(clamped);
      setJumpText(`0x${clamped.toString(16).toUpperCase().padStart(6, '0')}`);
    },
    [totalRows, effectiveLength, effectiveBytesPerRow]
  );

  useEffect(() => {
    if (jumpAddress === null || jumpAddress === undefined) {
      lastJumpedRef.current = null;
      return;
    }
    if (effectiveLength <= 0) return;
    const prev = lastJumpedRef.current;
    if (prev && prev.docId === activeDocId && prev.addr === jumpAddress) {
      return;
    }
    lastJumpedRef.current = { docId: activeDocId, addr: jumpAddress };
    jumpToOffset(jumpAddress);
  }, [jumpAddress, activeDocId, effectiveLength, jumpToOffset]);

  const handleJump = () => {
    const addr = parseAddress(jumpText);
    if (addr === null) return;
    jumpToOffset(addr);
  };

  const handleSearch = async () => {
    const seq = ++searchSeqRef.current;
    let res;
    if (hasWildcardHexTokens(searchText)) {
      const maskedTokens = parseHexMaskedSearchQuery(searchText);
      if (!maskedTokens) {
        setSearchHits([]);
        setSearchMessage('Enter hex bytes with ?? wildcards (at least 1 concrete byte, e.g. DE ?? 10)');
        return;
      }
      const normalizedPattern = maskedTokens
        .map((b) => (b === null ? '??' : b.toString(16).toUpperCase().padStart(2, '0')))
        .join(' ');
      try {
        res = await bridgeSearchRomMaskedPattern(normalizedPattern, maskedTokens, 0, 512, data);
      } catch (err) {
        if (seq === searchSeqRef.current) {
          setSearchHits([]);
          setSearchMessage(err instanceof Error ? err.message : String(err));
        }
        return;
      }
    } else {
      const pattern = parseHexSearchQuery(searchText);
      if (!pattern) {
        setSearchHits([]);
        setSearchMessage('Enter hex bytes (e.g. DE ?? 10) or "ASCII"');
        return;
      }
      try {
        res = await bridgeSearchRomPattern(pattern, 0, 512, data);
      } catch (err) {
        if (seq === searchSeqRef.current) {
          setSearchHits([]);
          setSearchMessage(err instanceof Error ? err.message : String(err));
        }
        return;
      }
    }
    if (seq !== searchSeqRef.current) return;
    setSearchHits(res.offsets);
    setSearchHitIdx(0);
    if (res.offsets.length === 0) {
      setSearchMessage('No matches');
    } else {
      setSearchMessage(`${res.offsets.length}${res.truncated ? '+' : ''} matches`);
      jumpToOffset(res.offsets[0]);
    }
  };

  const cycleHit = (delta: number) => {
    if (searchHits.length === 0) return;
    const nextIdx = (searchHitIdx + delta + searchHits.length) % searchHits.length;
    setSearchHitIdx(nextIdx);
    jumpToOffset(searchHits[nextIdx]);
  };

  const commitByteEdit = async () => {
    if (!editingCell || committedEditRef.current) return;
    committedEditRef.current = true;
    const { offset, value, initialValue, byteCount } = editingCell;
    setEditingCell(null);
    if (value.trim() === initialValue) return;
    const activeWordMode: HexWordMode =
      byteCount === 1 ? '8bit' : byteCount === 2 ? '16bit' : wordMode === 'f32' ? 'f32' : '32bit';
    const nextBytes = parseHexCellEdit(value, activeWordMode, inspectorEndian, numFormat, formatOpts);
    if (!nextBytes || nextBytes.length !== byteCount) return;

    try {
      if (byteCount === 1 && onPatchByte) {
        await onPatchByte(offset, nextBytes[0]);
        return;
      }

      await useMapStore
        .getState()
        .patchRomBytes(
          [{ offset, bytes: nextBytes }],
          `Hex ${activeWordMode} @ 0x${offset.toString(16).toUpperCase()}`
        );
    } catch (err) {
      console.error('Hexdump byte edit failed:', err);
    }
  };

  const inspectorValues = useMemo(() => {
    const b0 = readCachedByte(cursorOffset);
    const b1 = readCachedByte(cursorOffset + 1);
    const b2 = readCachedByte(cursorOffset + 2);
    const b3 = readCachedByte(cursorOffset + 3);
    if (b0 === null) return null;

    const u8 = b0;
    const i8 = u8 > 127 ? u8 - 256 : u8;
    const bin = u8.toString(2).padStart(8, '0');
    let u16: number | null = null;
    let i16: number | null = null;
    if (b1 !== null) {
      u16 = inspectorEndian === 'little' ? b0 | (b1 << 8) : (b0 << 8) | b1;
      i16 = u16 > 32767 ? u16 - 65536 : u16;
    }
    let u32: number | null = null;
    let i32: number | null = null;
    let f32: number | null = null;
    if (b1 !== null && b2 !== null && b3 !== null) {
      const buf = new Uint8Array([b0, b1, b2, b3]);
      const dv = new DataView(buf.buffer);
      const le = inspectorEndian === 'little';
      u32 = dv.getUint32(0, le);
      i32 = dv.getInt32(0, le);
      f32 = dv.getFloat32(0, le);
    }
    return { u8, i8, u16, i16, u32, i32, f32, bin, ascii: printable(u8) };
  }, [cursorOffset, inspectorEndian, readCachedByte]);

  if (effectiveLength === 0) {
    return (
      <div className="flex h-full items-center justify-center p-6 text-center text-xs text-kiviMuted">
        Load a ROM to inspect its hex bytes.
      </div>
    );
  }

  const currentRow = Math.floor(scrollTop / ROW_HEIGHT);
  const activeSearchHit = searchHits[searchHitIdx] ?? -1;
  const selStart = selectionRange ? Math.min(selectionRange.start, selectionRange.end) : cursorOffset;
  const selEnd = selectionRange ? Math.max(selectionRange.start, selectionRange.end) : cursorOffset;
  const activeMark = findContainingMark(cursorOffset, marks);
  const cellsPerRowCount = Math.ceil(effectiveBytesPerRow / cellStep);
  const hasScaleOpts = scaleFactor !== 1 || scaleOffset !== 0;
  const cellWidthClass =
    cellStep === 4
      ? numFormat === 'hex'
        ? 'w-[70px]'
        : 'w-[84px]'
      : cellStep === 2
        ? numFormat === 'dec'
          ? hasScaleOpts || signedMode
            ? 'w-[60px]'
            : 'w-[46px]'
          : 'w-[38px]'
        : numFormat === 'dec'
          ? hasScaleOpts || signedMode
            ? 'w-[44px]'
            : 'w-[28px]'
          : 'w-[22px]';

  const currentCreateHint = (): HexCreateMapHint => {
    const dtype: DType =
      wordMode === 'f32'
        ? 'f32'
        : wordMode === '32bit'
          ? signedMode
            ? 'i32'
            : 'u32'
          : wordMode === '16bit'
            ? signedMode
              ? 'i16'
              : 'u16'
            : signedMode
              ? 'i8'
              : 'u8';
    return {
      dtype,
      endian: inspectorEndian,
      factor: scaleFactor,
      offset: scaleOffset,
    };
  };

  const stepColumns = (delta: number) => {
    setBytesPerRow((prev) => Math.max(cellStep, Math.min(32, prev + delta * cellStep)));
  };

  const jumpPotentialMark = (dir: 'next' | 'prev') => {
    const next = findAdjacentMark(cursorOffset, marks, dir);
    if (next) jumpToOffset(next.start);
  };

  const handleContainerKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const tag = (e.target as HTMLElement | null)?.tagName;
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || e.ctrlKey || e.metaKey || e.altKey) {
      return;
    }
    if (e.key === 'w' || e.key === 'W') {
      e.preventDefault();
      stepColumns(-1);
    } else if (e.key === 'm' || e.key === 'M') {
      e.preventDefault();
      stepColumns(1);
    } else if ((e.key === 'f' || e.key === 'F') && marks.length > 0) {
      e.preventDefault();
      jumpPotentialMark(e.shiftKey ? 'prev' : 'next');
    } else if ((e.key === 'k' || e.key === 'K') && onCreateMapFromHex) {
      e.preventDefault();
      const start = selectionRange ? selStart : cursorOffset;
      const len = selectionRange ? selEnd - selStart + 1 : Math.max(64, cellStep * 16);
      onCreateMapFromHex(start, len, currentCreateHint());
    }
  };

  return (
    <div
      tabIndex={0}
      onKeyDown={handleContainerKeyDown}
      className="flex h-full min-w-0 flex-col bg-kiviBg font-sans text-[11px] text-kiviInk focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-kiviAccent"
    >
      <HexdumpToolbar
        jumpText={jumpText}
        setJumpText={setJumpText}
        handleJump={handleJump}
        wordMode={wordMode}
        setWordMode={setWordMode}
        signedMode={signedMode}
        setSignedMode={setSignedMode}
        numFormat={numFormat}
        setNumFormat={setNumFormat}
        factorText={factorText}
        setFactorText={setFactorText}
        offsetText={offsetText}
        setOffsetText={setOffsetText}
        bytesPerRow={bytesPerRow}
        setBytesPerRow={setBytesPerRow}
        stepColumns={stepColumns}
        showDiffHighlight={showDiffHighlight}
        setShowDiffHighlight={setShowDiffHighlight}
        marks={marks}
        jumpPotentialMark={jumpPotentialMark}
        searchText={searchText}
        setSearchText={setSearchText}
        handleSearch={handleSearch}
        searchHits={searchHits}
        searchHitIdx={searchHitIdx}
        cycleHit={cycleHit}
        searchMessage={searchMessage}
        onCreateMapFromHex={onCreateMapFromHex}
        activeMark={activeMark}
        currentCreateHint={currentCreateHint}
        selectionRange={selectionRange}
        selStart={selStart}
        selEnd={selEnd}
        cursorOffset={cursorOffset}
        jumpToOffset={jumpToOffset}
        currentRow={currentRow}
        pageRows={pageRows}
        effectiveBytesPerRow={effectiveBytesPerRow}
      />

      {memoryMap && memoryMap.rom_size > 0 && (
        <div className="border-b border-kiviBorder/50 bg-kiviBg/80 px-2.5 py-1.5">
          <RomMemoryMapBar
            compact
            memoryMap={memoryMap}
            highlightOffset={cursorOffset}
            onJumpToOffset={(off) => jumpToOffset(off)}
          />
        </div>
      )}

      <div
        ref={scrollRef}
        onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
        className="relative flex-1 overflow-auto px-3 py-1 font-mono"
      >
        <div style={{ height: `${totalRows * ROW_HEIGHT}px`, position: 'relative' }}>
          <div
            style={{
              position: 'absolute',
              top: `${firstVisibleRow * ROW_HEIGHT}px`,
              left: 0,
              right: 0,
            }}
          >
            {visibleRows.map((row) => (
              <div
                key={row.offset}
                style={{ height: `${ROW_HEIGHT}px` }}
                className={`flex items-center gap-3 whitespace-pre ${
                  row.marked ? 'bg-kiviWarn/10 text-kiviWarn' : 'text-kiviInk'
                }`}
              >
                <span className="w-20 shrink-0 text-kiviMuted tabular-nums">
                  {formatOffset(row.offset)}
                </span>

                <div className="flex items-center gap-1">
                  {row.cells.map((cell) => {
                    const isEditing = editingCell?.offset === cell.offset;
                    const cellSpan = cell.bytes.length;
                    const isSearchHit =
                      activeSearchHit >= cell.offset && activeSearchHit < cell.offset + cellSpan;
                    const isCursor =
                      cursorOffset >= cell.offset && cursorOffset < cell.offset + cellSpan;
                    const isSelectedByte =
                      selectionRange !== null &&
                      cell.offset + cellSpan - 1 >= selStart &&
                      cell.offset <= selEnd;
                    if (isEditing) {
                      return (
                        <input
                          key={cell.offset}
                          type="text"
                          size={1}
                          autoFocus
                          maxLength={24}
                          value={editingCell.value}
                          onChange={(e) =>
                            setEditingCell({ ...editingCell, value: e.target.value })
                          }
                          onFocus={(e) => e.currentTarget.select()}
                          onMouseDown={(e) => e.stopPropagation()}
                          onBlur={() => void commitByteEdit()}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter') {
                              e.preventDefault();
                              void commitByteEdit();
                            } else if (e.key === 'Escape') {
                              e.preventDefault();
                              e.stopPropagation();
                              committedEditRef.current = true;
                              setEditingCell(null);
                            }
                          }}
                          className={`${cellWidthClass} min-w-[4.5rem] w-auto px-1 shrink-0 rounded border border-kiviAccent bg-kiviBg text-center text-[11px] font-bold text-kiviAccent focus-visible:outline-2 focus-visible:outline-kiviAccent`}
                        />
                      );
                    }
                    const displayVal = formatHexCellValue(
                      cell.bytes,
                      wordMode,
                      inspectorEndian,
                      numFormat,
                      formatOpts
                    );
                    const origWordMode: HexWordMode =
                      cellSpan === 4 ? (wordMode === 'f32' ? 'f32' : '32bit') : cellSpan === 2 ? '16bit' : '8bit';
                    const origHint =
                      cell.modified && cell.origBytes.length > 0
                        ? ` (Orig: ${formatHexCellValue(
                            cell.origBytes,
                            origWordMode,
                            inspectorEndian,
                            numFormat,
                            formatOpts
                          ).trim()})`
                        : '';
                    return (
                      <button
                        key={cell.offset}
                        type="button"
                        onClick={(e) => {
                          if (e.shiftKey) {
                            setSelectionRange({ start: cursorOffset, end: cell.offset });
                            return;
                          }
                          setSelectionRange(null);
                          setCursorOffset(cell.offset);
                        }}
                        onDoubleClick={() => {
                          if (cell.bytes.some((b) => b === null)) return;
                          const byteCount = cellSpan === 4 ? 4 : cellSpan === 2 ? 2 : 1;
                          if (cellSpan !== byteCount) return;
                          committedEditRef.current = false;
                          setCursorOffset(cell.offset);
                          const initial = displayVal.trim();
                          setEditingCell({
                            offset: cell.offset,
                            byteCount,
                            value: initial,
                            initialValue: initial,
                          });
                        }}
                        title={`0x${cell.offset.toString(16).toUpperCase()}${origHint} - Click inspect, Shift+Click select, Double-Click edit`}
                        className={`${cellWidthClass} rounded px-0.5 text-center tabular-nums transition-colors ${
                          isSearchHit
                            ? 'bg-kiviAccent font-bold text-kiviAccentFg'
                            : isCursor
                              ? 'border border-kiviAccent bg-kiviAccent/20 font-bold text-kiviAccent'
                              : cell.modified
                                ? 'border border-kiviGreen/40 bg-kiviGreen/15 font-semibold text-kiviGreen hover:bg-kiviGreen/25'
                                : isSelectedByte
                                  ? 'bg-kiviAccent/15 text-kiviInk'
                                  : cell.marked
                                    ? 'text-kiviWarn hover:bg-kiviWarn/20'
                                    : 'text-kiviInk hover:bg-kiviElevated'
                        }`}
                      >
                        {displayVal}
                      </button>
                    );
                  })}
                  {row.cells.length < cellsPerRowCount &&
                    Array.from({ length: cellsPerRowCount - row.cells.length }).map((_, idx) => (
                      <span key={`pad-${idx}`} className={`${cellWidthClass} text-center opacity-0`}>
                        00
                      </span>
                    ))}
                </div>

                <span className="pl-2 text-kiviSecondary">{row.ascii}</span>
              </div>
            ))}
          </div>
        </div>
      </div>

      {/* Live Data Inspector Footer Strip */}
      <div className="flex min-h-[30px] flex-wrap items-center justify-between gap-2 border-t border-kiviBorder bg-kiviSurface px-3 py-1.5 text-[10px] text-kiviSecondary tabular-nums">
        <div className="flex flex-wrap items-center gap-3">
          <span className="inline-block min-w-[72px] font-semibold text-kiviAccent">
            @ 0x{cursorOffset.toString(16).toUpperCase().padStart(6, '0')}
          </span>
          <button
            type="button"
            onClick={() => setInspectorEndian((e) => (e === 'big' ? 'little' : 'big'))}
            className="w-7 rounded border border-kiviBorder bg-kiviBg px-1.5 py-0.5 text-center text-[10px] font-semibold text-kiviInk hover:border-kiviAccent"
            title="Toggle Data Inspector byte order"
          >
            {inspectorEndian === 'big' ? 'BE' : 'LE'}
          </button>
          {inspectorValues && (
            <>
              <span className="inline-block min-w-[44px]">u8: <strong className="text-kiviInk">{inspectorValues.u8}</strong></span>
              <span className="inline-block min-w-[48px]">i8: <strong className="text-kiviInk">{inspectorValues.i8}</strong></span>
              {inspectorValues.u16 !== null && (
                <span className="inline-block min-w-[126px]">
                  u16: <strong className="text-kiviInk">{inspectorValues.u16}</strong> / i16:{' '}
                  <strong className="text-kiviInk">{inspectorValues.i16}</strong>
                </span>
              )}
              {inspectorValues.u32 !== null && (
                <span className="inline-block min-w-[186px]">
                  u32: <strong className="text-kiviInk">{inspectorValues.u32}</strong> / f32:{' '}
                  <strong className="text-kiviInk">
                    {Number.isFinite(inspectorValues.f32)
                      ? inspectorValues.f32?.toPrecision(5)
                      : 'NaN'}
                  </strong>
                </span>
              )}
              <span className="inline-block min-w-[82px]">bin: <strong className="text-kiviInk">{inspectorValues.bin}</strong></span>
              <span className="inline-block min-w-[48px]">chr: <strong className="text-kiviInk">&lsquo;{inspectorValues.ascii}&rsquo;</strong></span>
            </>
          )}
        </div>
        <span className="text-kiviMuted">
          {effectiveLength.toLocaleString()} B | Click inspect, Shift+Click range, Double-Click edit
        </span>
      </div>
    </div>
  );
};
