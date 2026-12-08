import React, { useRef, useEffect, useState, useCallback, useMemo } from 'react';
import {
  ZoomIn,
  ZoomOut,
  Maximize2,
  Move,
  MousePointer,
} from 'lucide-react';

import type { DiffRegion, DetectedMapCandidate } from '../../types/kivi';
import {
  bridgeGetWaveformBuckets,
  bridgeReadRomWindow,
  type WaveformBuckets,
} from '../../lib/bridge/windowBridge';
import { useThemeStore } from '../../stores/useThemeStore';
import { byteRangesOverlap } from '../../stores/mapStoreState';
import { useMapStore } from '../../stores/useMapStore';
import { RomMemoryMapBar } from '../workspace/RomMemoryMapBar';
import {
  renderWaveformBaseCanvas,
  renderWaveformOverlayCanvas,
} from './waveformCanvasRender';
import {
  BoundedEffectCache,
  shrinkCanvasBackingStore,
  subscribeVisibilityAndDpr,
} from '../../lib/canvasLifecycle';

export interface WaveformHoverData {
  sampleIdx: number;
  byteOffset: number;
  rawValue: number;
  x: number;
  y: number;
}

interface WaveformHoverOverlayProps {
  subscribeRef: React.MutableRefObject<((info: WaveformHoverData | null) => void) | null>;
  isDragging: boolean;
  canvasWidth: number;
  is16Bit: boolean;
  diffRegions?: DiffRegion[];
  detectedCandidates?: DetectedMapCandidate[];
}

const WaveformHoverOverlay: React.FC<WaveformHoverOverlayProps> = React.memo(({
  subscribeRef,
  isDragging,
  canvasWidth,
  is16Bit,
  diffRegions,
  detectedCandidates,
}) => {
  const [hoverInfo, setHoverInfo] = useState<WaveformHoverData | null>(null);

  useEffect(() => {
    subscribeRef.current = setHoverInfo;
    return () => {
      if (subscribeRef.current === setHoverInfo) {
        subscribeRef.current = null;
      }
    };
  }, [subscribeRef]);

  if (!hoverInfo) return null;

  const matchingDiff = diffRegions?.find(
    (r) => hoverInfo.byteOffset >= r.start_addr && hoverInfo.byteOffset < r.end_addr
  );
  const matchingCandidate = detectedCandidates?.find(
    (c) => hoverInfo.byteOffset >= c.start_addr && hoverInfo.byteOffset < c.end_addr
  );
  const dockLeft = hoverInfo.x > canvasWidth * 0.55;

  return (
    <>
      {!isDragging && (
        <div
          aria-hidden="true"
          className="pointer-events-none absolute top-[22px] bottom-[26px] left-0 w-px border-l border-dashed border-kiviMuted/70"
          style={{ transform: `translateX(${hoverInfo.x}px)` }}
        />
      )}
      <div
        data-testid="waveform-hover-hud"
        className={`pointer-events-none absolute bottom-8 ${
          dockLeft ? 'left-2' : 'right-2'
        } flex max-w-[calc(100%-16px)] min-w-0 flex-wrap items-center gap-x-2 gap-y-0.5 rounded-lg kivi-panel-surface bg-kiviSurface/95 px-2.5 py-1 font-sans text-[10px] text-kiviSecondary tabular-nums`}
      >
        <span className="shrink-0 whitespace-nowrap">
          Addr: <span className="text-kiviAccent">0x{hoverInfo.byteOffset.toString(16).toUpperCase().padStart(6, '0')}</span>
        </span>
        <span className="text-kiviBorderStrong">|</span>
        <span className="shrink-0 whitespace-nowrap">
          Val:{' '}
          <span className="text-kiviInk">
            0x{hoverInfo.rawValue.toString(16).toUpperCase().padStart(is16Bit ? 4 : 2, '0')}
          </span>{' '}
          ({hoverInfo.rawValue})
        </span>
        {matchingDiff && (
          <>
            <span className="text-kiviBorderStrong">|</span>
            <span className="min-w-0 truncate text-kiviRed font-semibold">
              Diff: {matchingDiff.byte_len}B (delta {matchingDiff.max_abs_delta})
            </span>
          </>
        )}
        {matchingCandidate && (
          <>
            <span className="text-kiviBorderStrong">|</span>
            <span className="max-w-[180px] sm:max-w-[260px] truncate text-kiviWarn font-semibold">
              Candidate: {matchingCandidate.name_hint} ({matchingCandidate.confidence}%)
            </span>
          </>
        )}
      </div>
    </>
  );
});

export interface KiviWaveformProps {
  data: Uint8Array | null;
  romSize?: number;
  romRevision?: number;
  activeDocId?: string | null;
  pitch?: number;
  is16Bit?: boolean;
  isBigEndian?: boolean;
  onSelectRange?: (startByte: number, endByte: number) => void;
  className?: string;
  height?: number;
  fillHeight?: boolean;
  onPitchChange?: (pitch: number) => void;
  diffRegions?: DiffRegion[];
  detectedCandidates?: DetectedMapCandidate[];
  onSelectRegion?: (startAddr: number, endAddr: number) => void;
}

export const KiviWaveform: React.FC<KiviWaveformProps> = ({
  data,
  romSize = 0,
  romRevision = 0,
  activeDocId = null,
  pitch: propPitch = 16,
  is16Bit: propIs16Bit = false,
  isBigEndian: propIsBigEndian = false,
  onSelectRange,
  className = '',
  height = 240,
  fillHeight = false,
  onPitchChange,
  diffRegions,
  detectedCandidates,
  onSelectRegion,
}) => {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const overlayCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const canvasRectRef = useRef<{ left: number; top: number; width: number; height: number } | null>(
    null
  );
  const hoverRafRef = useRef<number | null>(null);
  const dragRafRef = useRef<number | null>(null);
  const pendingDragXRef = useRef<number | null>(null);
  const dragModeRef = useRef<{
    mode: 'select' | 'pan';
    startX: number;
    initialOffset: number;
    rectWidth: number;
  } | null>(null);
  const pendingHoverRef = useRef<{
    sampleIdx: number;
    byteOffset: number;
    rawValue: number;
    x: number;
    y: number;
  } | null>(null);
  const theme = useThemeStore((s) => s.theme);

  // Controlled/Uncontrolled internal state
  const [pitch, setPitch] = useState<number>(propPitch);
  const [is16Bit, setIs16Bit] = useState<boolean>(propIs16Bit);
  const [isBigEndian, setIsBigEndian] = useState<boolean>(propIsBigEndian);
  const [snapToPitch, setSnapToPitch] = useState<boolean>(true);
  const [interactionMode, setInteractionMode] = useState<'select' | 'pan'>('select');

  // Sync prop changes
  useEffect(() => {
    if (propPitch !== undefined) setPitch(propPitch);
  }, [propPitch]);

  useEffect(() => {
    if (propIs16Bit !== undefined) setIs16Bit(propIs16Bit);
  }, [propIs16Bit]);

  useEffect(() => {
    if (propIsBigEndian !== undefined) setIsBigEndian(propIsBigEndian);
  }, [propIsBigEndian]);

  const updatePitch = useCallback(
    (newPitch: number) => {
      const clamped = Math.max(1, Math.min(128, newPitch));
      setPitch(clamped);
      if (onPitchChange) onPitchChange(clamped);
    },
    [onPitchChange]
  );

  // Layout dimensions from ResizeObserver
  const [canvasDimensions, setCanvasDimensions] = useState<{ width: number; height: number }>({
    width: 800,
    height,
  });
  const baseCacheRef = useRef<BoundedEffectCache | null>(null);
  const [visibilityTick, setVisibilityTick] = useState(0);
  const lastFetchedWindowRef = useRef<{
    docId: string | null;
    rev: number;
    startByte: number;
    endByte: number;
    width: number;
    stepBytes: number;
    byteLen: number;
  } | null>(null);

  // Calculate total sample count from either browser buffer or Rust single-owner size
  const byteLen = data && data.length > 0 ? data.length : romSize;
  const stepBytes = is16Bit ? 2 : 1;
  const totalSamples = useMemo(() => {
    return Math.floor(byteLen / stepBytes);
  }, [byteLen, stepBytes]);

  const [windowBuckets, setWindowBuckets] = useState<WaveformBuckets | null>(null);
  const [zoomSlice, setZoomSlice] = useState<{ start: number; bytes: Uint8Array } | null>(null);

  // Viewport navigation state
  const [zoom, setZoom] = useState<number>(() => Math.min(1024, Math.max(16, totalSamples || 1024)));
  const [viewOffset, setViewOffset] = useState<number>(0);
  const memoryMap = useMapStore((s) => s.memoryMap);

  // Selection state (sample indices)
  const [selectedRange, setSelectedRange] = useState<{ start: number; end: number } | null>(null);

  // Reset ROM-scoped zoom/offset/bucket/selection state whenever the active document changes.
  useEffect(() => {
    setSelectedRange(null);
    setViewOffset(0);
    setZoom(Math.min(1024, Math.max(16, totalSamples || 1024)));
    setWindowBuckets(null);
    setZoomSlice(null);
  }, [activeDocId]);

  // Mouse interaction state
  const [dragState, setDragState] = useState<{
    isDragging: boolean;
    mode: 'select' | 'pan';
    startX: number;
    currentX: number;
    initialOffset: number;
  } | null>(null);

  const hoverNotifyRef = useRef<((info: WaveformHoverData | null) => void) | null>(null);

  // ResizeObserver to track container dimensions and cache canvas rect for zero-reflow pointer moves
  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;

    const refreshRect = () => {
      const cr = canvasRef.current?.getBoundingClientRect();
      if (cr) {
        canvasRectRef.current = {
          left: cr.left,
          top: cr.top,
          width: cr.width,
          height: cr.height,
        };
      }
    };

    const ro = new ResizeObserver((entries) => {
      for (const entry of entries) {
        const { width, height: h } = entry.contentRect;
        if (width <= 0 || h <= 0) {
          setCanvasDimensions((prev) => (prev.width === 0 && prev.height === 0 ? prev : { width: 0, height: 0 }));
          shrinkCanvasBackingStore(canvasRef.current);
          shrinkCanvasBackingStore(overlayCanvasRef.current);
          continue;
        }
        const nextW = Math.floor(width);
        const nextH = Math.floor(h);
        setCanvasDimensions((prev) =>
          prev.width === nextW && prev.height === nextH ? prev : { width: nextW, height: nextH }
        );
      }
      refreshRect();
    });

    ro.observe(container);
    refreshRect();
    window.addEventListener('resize', refreshRect, { passive: true });
    window.addEventListener('scroll', refreshRect, { passive: true, capture: true });
    const unsubVisibilityDpr = subscribeVisibilityAndDpr(
      () => {
        shrinkCanvasBackingStore(canvasRef.current);
        shrinkCanvasBackingStore(overlayCanvasRef.current);
        baseCacheRef.current?.clear();
      },
      () => {
        refreshRect();
        setVisibilityTick((t) => t + 1);
      }
    );
    return () => {
      ro.disconnect();
      unsubVisibilityDpr();
      window.removeEventListener('resize', refreshRect);
      window.removeEventListener('scroll', refreshRect, { capture: true });
      if (hoverRafRef.current !== null) {
        cancelAnimationFrame(hoverRafRef.current);
        hoverRafRef.current = null;
      }
      if (dragRafRef.current !== null) {
        cancelAnimationFrame(dragRafRef.current);
        dragRafRef.current = null;
      }
      shrinkCanvasBackingStore(canvasRef.current);
      shrinkCanvasBackingStore(overlayCanvasRef.current);
      baseCacheRef.current?.dispose();
      baseCacheRef.current = null;
    };
  }, []);

  // Fetch decimated buckets (and fine window when zoomed in on single-owner desktop ROM)
  useEffect(() => {
    if (byteLen === 0) {
      lastFetchedWindowRef.current = null;
      setWindowBuckets(null);
      setZoomSlice(null);
      return;
    }
    const startByte = Math.max(0, Math.min(byteLen, Math.floor(viewOffset * stepBytes)));
    const endByte = Math.max(
      startByte,
      Math.min(byteLen, Math.ceil((viewOffset + zoom) * stepBytes))
    );
    const width = Math.max(64, canvasDimensions.width);
    const samplesPerPixel = Math.max(1, zoom) / width;

    const prevFetch = lastFetchedWindowRef.current;
    const dirtyRanges = useMapStore.getState().lastDirtyRanges;
    if (
      prevFetch &&
      prevFetch.docId === activeDocId &&
      prevFetch.rev !== romRevision &&
      prevFetch.startByte === startByte &&
      prevFetch.endByte === endByte &&
      prevFetch.width === width &&
      prevFetch.stepBytes === stepBytes &&
      prevFetch.byteLen === byteLen &&
      dirtyRanges.length > 0 &&
      !byteRangesOverlap([[startByte, endByte]], dirtyRanges)
    ) {
      prevFetch.rev = romRevision;
      return;
    }
    lastFetchedWindowRef.current = {
      docId: activeDocId,
      rev: romRevision,
      startByte,
      endByte,
      width,
      stepBytes,
      byteLen,
    };

    let cancelled = false;
    setZoomSlice(null);
    void bridgeGetWaveformBuckets(
      startByte,
      endByte,
      Math.min(2048, width),
      data
    )
      .then((res) => {
        if (!cancelled && res) setWindowBuckets(res);
      })
      .catch((err) => {
        if (!cancelled) console.warn('Waveform bucket fetch failed:', err);
      });

    if ((!data || data.length === 0) && samplesPerPixel <= 4 && endByte > startByte) {
      const sliceLen = Math.min(16384, endByte - startByte);
      void bridgeReadRomWindow(startByte, sliceLen, null)
        .then((bytes) => {
          if (!cancelled) setZoomSlice({ start: startByte, bytes });
        })
        .catch((err) => {
          if (!cancelled) console.warn('Waveform zoom slice read failed:', err);
        });
    } else {
      setZoomSlice(null);
    }

    return () => {
      cancelled = true;
    };
  }, [byteLen, romRevision, activeDocId, viewOffset, zoom, stepBytes, canvasDimensions.width, data]);

  // Update zoom if totalSamples changes drastically
  useEffect(() => {
    if (totalSamples > 0 && zoom > totalSamples) {
      setZoom(Math.max(16, Math.min(1024, totalSamples)));
      setViewOffset(0);
    }
  }, [totalSamples, zoom]);

  // Read single sample value from local buffer or windowed slice
  const getSample = useCallback(
    (idx: number): number => {
      if (idx < 0 || idx >= totalSamples) return 0;
      const bIdx = idx * stepBytes;
      if (data && data.length > 0) {
        if (is16Bit) {
          if (bIdx + 1 >= data.length) return 0;
          return isBigEndian
            ? (data[bIdx] << 8) | data[bIdx + 1]
            : data[bIdx] | (data[bIdx + 1] << 8);
        }
        return data[bIdx] ?? 0;
      }
      if (zoomSlice) {
        const rel = bIdx - zoomSlice.start;
        if (is16Bit) {
          if (rel >= 0 && rel + 1 < zoomSlice.bytes.length) {
            return isBigEndian
              ? (zoomSlice.bytes[rel] << 8) | zoomSlice.bytes[rel + 1]
              : zoomSlice.bytes[rel] | (zoomSlice.bytes[rel + 1] << 8);
          }
        } else if (rel >= 0 && rel < zoomSlice.bytes.length) {
          return zoomSlice.bytes[rel];
        }
      }
      if (windowBuckets && windowBuckets.buckets.length > 0) {
        const spanBytes = Math.max(1, windowBuckets.endOffset - windowBuckets.startOffset);
        const rel = Math.max(0, Math.min(1, (bIdx - windowBuckets.startOffset) / spanBytes));
        const bPos = Math.min(
          windowBuckets.buckets.length - 1,
          Math.floor(rel * windowBuckets.buckets.length)
        );
        const avg = windowBuckets.buckets[bPos].avg;
        return is16Bit ? avg * 257 : avg;
      }
      return 0;
    },
    [data, zoomSlice, windowBuckets, is16Bit, isBigEndian, totalSamples, stepBytes]
  );

  // Event-driven base waveform drawing routine (decoupled from drag/selection state)
  const renderBaseFrame = useCallback(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    if (
      canvasDimensions.width <= 0 ||
      canvasDimensions.height <= 0 ||
      (typeof document !== 'undefined' && document.hidden)
    ) {
      shrinkCanvasBackingStore(canvas);
      return;
    }
    baseCacheRef.current ??= new BoundedEffectCache(16);
    renderWaveformBaseCanvas({
      canvas,
      width: canvasDimensions.width,
      height: canvasDimensions.height,
      theme,
      is16Bit,
      isBigEndian,
      totalSamples,
      zoom,
      pitch,
      viewOffset,
      windowBuckets,
      zoomSlice,
      data,
      getSample,
      detectedCandidates,
      diffRegions,
      stepBytes,
      baseLayerCache: baseCacheRef.current,
    });
  }, [
    canvasDimensions,
    data,
    getSample,
    is16Bit,
    isBigEndian,
    pitch,
    stepBytes,
    totalSamples,
    viewOffset,
    zoom,
    windowBuckets,
    zoomSlice,
    diffRegions,
    detectedCandidates,
    theme,
    visibilityTick,
  ]);

  const renderOverlayFrame = useCallback(() => {
    const overlay = overlayCanvasRef.current;
    if (!overlay) return;
    if (
      canvasDimensions.width <= 0 ||
      canvasDimensions.height <= 0 ||
      (typeof document !== 'undefined' && document.hidden)
    ) {
      shrinkCanvasBackingStore(overlay);
      return;
    }
    renderWaveformOverlayCanvas({
      canvas: overlay,
      width: canvasDimensions.width,
      height: canvasDimensions.height,
      totalSamples,
      zoom,
      pitch,
      viewOffset,
      dragState,
      snapToPitch,
      selectedRange,
      stepBytes,
    });
  }, [
    canvasDimensions,
    totalSamples,
    zoom,
    pitch,
    viewOffset,
    dragState,
    snapToPitch,
    selectedRange,
    stepBytes,
    visibilityTick,
  ]);

  // Event-driven render on viewport/data/theme state transitions
  useEffect(() => {
    renderBaseFrame();
  }, [renderBaseFrame]);

  useEffect(() => {
    renderOverlayFrame();
  }, [renderOverlayFrame]);

  const getCachedRect = () => {
    const cached = canvasRectRef.current;
    if (cached && cached.width > 0) return cached;
    const measured = canvasRef.current?.getBoundingClientRect();
    if (!measured) return null;
    canvasRectRef.current = {
      left: measured.left,
      top: measured.top,
      width: measured.width,
      height: measured.height,
    };
    return canvasRectRef.current;
  };

  // Mouse Wheel: Zoom towards cursor position
  const handleWheel = (e: React.WheelEvent<HTMLCanvasElement>) => {
    e.preventDefault();
    if (totalSamples === 0) return;

    const rect = getCachedRect();
    if (!rect) return;

    const mouseX = Math.max(0, Math.min(rect.width, e.clientX - rect.left));
    const cursorRatio = mouseX / rect.width;
    const cursorSample = viewOffset + cursorRatio * zoom;

    // Zoom multiplier
    const factor = e.deltaY < 0 ? 0.8 : 1.25;
    const minZoom = Math.min(16, totalSamples);
    const maxZoom = Math.max(16, totalSamples);
    const newZoom = Math.round(Math.max(minZoom, Math.min(maxZoom, zoom * factor)));

    // Keep cursor sample steady
    const newOffset = Math.round(
      Math.max(0, Math.min(totalSamples - newZoom, cursorSample - cursorRatio * newZoom))
    );

    setZoom(newZoom);
    setViewOffset(newOffset);
  };

  // Mouse Down: Start selection or pan
  const handleMouseDown = (e: React.MouseEvent<HTMLCanvasElement>) => {
    const measured = canvasRef.current?.getBoundingClientRect();
    if (measured) {
      canvasRectRef.current = {
        left: measured.left,
        top: measured.top,
        width: measured.width,
        height: measured.height,
      };
    }
    const rect = getCachedRect();
    if (!rect || totalSamples === 0) return;

    const x = e.clientX - rect.left;
    // Determine mode: middle click or active pan mode activates pan
    const isPan = e.button === 1 || e.shiftKey || interactionMode === 'pan';
    const mode = isPan ? 'pan' : 'select';

    dragModeRef.current = {
      mode,
      startX: x,
      initialOffset: viewOffset,
      rectWidth: Math.max(1, rect.width),
    };
    pendingDragXRef.current = x;
    setDragState({
      isDragging: true,
      mode,
      startX: x,
      currentX: x,
      initialOffset: viewOffset,
    });
  };

  const refreshCanvasRect = () => {
    const measured = canvasRef.current?.getBoundingClientRect();
    if (!measured || measured.width <= 0) return null;
    canvasRectRef.current = {
      left: measured.left,
      top: measured.top,
      width: measured.width,
      height: measured.height,
    };
    return canvasRectRef.current;
  };

  // Mouse Move: Update selection, pan, and rAF-throttled hover DOM crosshair overlay
  const handleMouseMove = (e: React.MouseEvent<HTMLCanvasElement>) => {
    const rect = getCachedRect();
    if (!rect || rect.width <= 0) return;

    const x = Math.max(0, Math.min(rect.width, e.clientX - rect.left));
    const y = Math.max(0, Math.min(rect.height, e.clientY - rect.top));

    if (totalSamples > 0) {
      const sampleIdx = Math.max(
        0,
        Math.min(totalSamples - 1, Math.floor(viewOffset + (x / rect.width) * zoom))
      );
      const byteOffset = sampleIdx * stepBytes;
      const rawValue = getSample(sampleIdx);
      pendingHoverRef.current = { sampleIdx, byteOffset, rawValue, x, y };
      if (hoverRafRef.current === null) {
        hoverRafRef.current = requestAnimationFrame(() => {
          hoverRafRef.current = null;
          hoverNotifyRef.current?.(pendingHoverRef.current);
        });
      }
    }

    if (!dragState || !dragState.isDragging) return;

    pendingDragXRef.current = x;
    if (dragModeRef.current) {
      dragModeRef.current.rectWidth = Math.max(1, rect.width);
    }
    if (dragRafRef.current !== null) return;
    dragRafRef.current = requestAnimationFrame(() => {
      dragRafRef.current = null;
      const latestX = pendingDragXRef.current;
      const active = dragModeRef.current;
      if (latestX === null || !active) return;

      if (active.mode === 'pan') {
        const dx = latestX - active.startX;
        const sampleDelta = Math.round((dx / active.rectWidth) * zoom);
        const newOffset = Math.max(
          0,
          Math.min(totalSamples - zoom, active.initialOffset - sampleDelta)
        );
        setViewOffset(newOffset);
      } else {
        setDragState((prev) => (prev ? { ...prev, currentX: latestX } : null));
      }
    });
  };

  // Mouse Up: Finalize selection or pan
  const handleMouseUp = () => {
    if (dragRafRef.current !== null) {
      cancelAnimationFrame(dragRafRef.current);
      dragRafRef.current = null;
    }
    const finalX = pendingDragXRef.current;
    pendingDragXRef.current = null;
    dragModeRef.current = null;

    if (!dragState) return;

    const currentX = finalX ?? dragState.currentX;
    if (dragState.mode === 'select' && canvasRef.current) {
      const width = canvasRef.current.clientWidth || 800;
      const s1 = Math.floor(viewOffset + (dragState.startX / width) * zoom);
      const s2 = Math.floor(viewOffset + (currentX / width) * zoom);

      let start = Math.max(0, Math.min(s1, s2));
      let end = Math.min(totalSamples - 1, Math.max(s1, s2));

      // Click without drag clears selection or selects clicked overlay region
      if (Math.abs(currentX - dragState.startX) < 3) {
        const clickedByte = s1 * stepBytes;
        const hitDiff = diffRegions?.find(
          (r) => clickedByte >= r.start_addr && clickedByte < r.end_addr
        );
        if (hitDiff) {
          onSelectRegion?.(hitDiff.start_addr, hitDiff.end_addr);
          const startSample = Math.floor(hitDiff.start_addr / stepBytes);
          const endSample = Math.max(startSample, Math.floor(hitDiff.end_addr / stepBytes) - 1);
          setSelectedRange({ start: startSample, end: endSample });
          onSelectRange?.(hitDiff.start_addr, hitDiff.end_addr);
          setDragState(null);
          return;
        }

        const hitCandidate = detectedCandidates?.find(
          (c) => clickedByte >= c.start_addr && clickedByte < c.end_addr
        );
        if (hitCandidate) {
          onSelectRegion?.(hitCandidate.start_addr, hitCandidate.end_addr);
          const startSample = Math.floor(hitCandidate.start_addr / stepBytes);
          const endSample = Math.max(startSample, Math.floor(hitCandidate.end_addr / stepBytes) - 1);
          setSelectedRange({ start: startSample, end: endSample });
          onSelectRange?.(hitCandidate.start_addr, hitCandidate.end_addr);
          setDragState(null);
          return;
        }

        setSelectedRange(null);
      } else {
        if (snapToPitch && pitch > 1) {
          start = Math.floor(start / pitch) * pitch;
          end = Math.min(totalSamples - 1, Math.ceil((end + 1) / pitch) * pitch - 1);
        }

        setSelectedRange({ start, end });
        const startByte = start * stepBytes;
        const endByte = (end + 1) * stepBytes;
        if (onSelectRange) {
          onSelectRange(startByte, endByte);
        }
      }
    }

    setDragState(null);
  };

  const handleMouseLeave = () => {
    if (hoverRafRef.current !== null) {
      cancelAnimationFrame(hoverRafRef.current);
      hoverRafRef.current = null;
    }
    pendingHoverRef.current = null;
    hoverNotifyRef.current?.(null);
    if (dragState) {
      handleMouseUp();
    }
  };

  // Zoom control helpers
  const handleZoomIn = () => {
    const minZoom = Math.min(16, totalSamples);
    const newZoom = Math.max(minZoom, Math.round(zoom * 0.7));
    const newOffset = Math.min(totalSamples - newZoom, viewOffset + Math.round((zoom - newZoom) / 2));
    setZoom(newZoom);
    setViewOffset(Math.max(0, newOffset));
  };

  const handleZoomOut = () => {
    const maxZoom = Math.max(16, totalSamples);
    const newZoom = Math.min(maxZoom, Math.round(zoom * 1.4));
    const newOffset = Math.max(0, Math.min(totalSamples - newZoom, viewOffset - Math.round((newZoom - zoom) / 2)));
    setZoom(newZoom);
    setViewOffset(newOffset);
  };

  const handleFitAll = () => {
    setZoom(Math.max(16, totalSamples));
    setViewOffset(0);
  };

  // Minimap track click/drag to jump viewport
  const handleMinimapClick = (e: React.MouseEvent<HTMLDivElement>) => {
    if (totalSamples <= 0) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const clickRatio = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
    const targetCenter = Math.floor(clickRatio * totalSamples);
    const newOffset = Math.max(0, Math.min(totalSamples - zoom, targetCenter - Math.floor(zoom / 2)));
    setViewOffset(newOffset);
  };

  // Scoped keyboard navigation when waveform container is focused
  const handleContainerKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (['INPUT', 'SELECT', 'TEXTAREA'].includes((e.target as HTMLElement)?.tagName)) return;
    const noMod = !e.ctrlKey && !e.metaKey && !e.altKey;
    if (noMod && (e.key === '[' || e.key === '{')) {
      e.preventDefault();
      updatePitch(pitch - 1);
    } else if (noMod && (e.key === ']' || e.key === '}')) {
      e.preventDefault();
      updatePitch(pitch + 1);
    } else if (noMod && (e.key === 'b' || e.key === 'B')) {
      e.preventDefault();
      setIs16Bit((prev) => !prev);
    } else if (noMod && (e.key === 'e' || e.key === 'E')) {
      e.preventDefault();
      setIsBigEndian((prev) => !prev);
    } else if (e.key === 'Escape') {
      setSelectedRange(null);
    }
  };

  return (
    <div
      tabIndex={0}
      onKeyDown={handleContainerKeyDown}
      className={`flex min-w-0 flex-col overflow-hidden rounded-md border border-kiviBorder/60 bg-kiviBg text-kiviInk select-none focus-visible:outline-2 focus-visible:outline-kiviAccent ${
        fillHeight ? 'h-full min-h-0 flex-1' : ''
      } ${className}`}
    >
      {/* Waveform Controls Toolbar */}
      <div className="flex flex-wrap items-center justify-between border-b border-kiviBorder/50 bg-kiviSurface px-3 py-1.5 text-xs gap-2">
        {/* Left Toolbar: Bit depth, Endianness & Pitch */}
        <div className="flex items-center gap-2 flex-wrap">
          {/* Bit depth toggle */}
          <div className="flex items-center rounded bg-kiviSurface p-0.5 border border-kiviBorder/60">
            <button
              type="button"
              onClick={() => setIs16Bit(false)}
              className={`px-2 py-0.5 rounded text-[11px] font-medium transition-colors ${
                !is16Bit
                  ? 'bg-kiviAccent text-kiviAccentFg font-semibold'
                  : 'text-kiviMuted hover:text-kiviInk'
              }`}
            >
              8-Bit
            </button>
            <button
              type="button"
              onClick={() => setIs16Bit(true)}
              className={`px-2 py-0.5 rounded text-[11px] font-medium transition-colors ${
                is16Bit
                  ? 'bg-kiviAccent text-kiviAccentFg font-semibold'
                  : 'text-kiviMuted hover:text-kiviInk'
              }`}
            >
              16-Bit
            </button>
          </div>

          {/* Endianness toggle (only active/visible in 16-bit mode) */}
          {is16Bit && (
            <div className="flex items-center rounded bg-kiviSurface p-0.5 border border-kiviBorder/60">
              <button
                type="button"
                onClick={() => setIsBigEndian(false)}
                className={`px-2 py-0.5 rounded text-[11px] font-sans transition-colors ${
                  !isBigEndian
                    ? 'bg-kiviAccent/15 text-kiviAccent font-semibold border border-kiviAccent/40'
                    : 'text-kiviMuted hover:text-kiviInk'
                }`}
                title="Little Endian (Intel / ARM / Renesas)"
              >
                LE
              </button>
              <button
                type="button"
                onClick={() => setIsBigEndian(true)}
                className={`px-2 py-0.5 rounded text-[11px] font-sans transition-colors ${
                  isBigEndian
                    ? 'bg-kiviAccent/15 text-kiviAccent font-semibold border border-kiviAccent/40'
                    : 'text-kiviMuted hover:text-kiviInk'
                }`}
                title="Big Endian (Motorola / PowerPC / MPC5xx)"
              >
                BE
              </button>
            </div>
          )}


          {/* Column Pitch Guide Controls */}
          <div className="flex items-center gap-1">
            <span className="text-[11px] text-kiviMuted">Pitch:</span>
            <div className="flex items-center rounded border border-kiviBorder bg-kiviSurface font-sans">
              <button
                type="button"
                onClick={() => updatePitch(pitch - 1)}
                className="px-1.5 py-0.5 text-kiviMuted hover:text-kiviInk hover:bg-kiviElevated transition-colors"
                title="Decrease pitch ([)"
              >
                -
              </button>
              <span className="px-1.5 py-0.5 text-[11px] text-kiviAccent min-w-[24px] text-center font-bold">
                {pitch}
              </span>
              <button
                type="button"
                onClick={() => updatePitch(pitch + 1)}
                className="px-1.5 py-0.5 text-kiviMuted hover:text-kiviInk hover:bg-kiviElevated transition-colors"
                title="Increase pitch (])"
              >
                +
              </button>
            </div>

            {/* Quick pitch presets */}
            <div className="flex items-center gap-0.5 text-[10px] font-sans text-kiviMuted">
              {[8, 12, 16, 20, 32].map((pVal) => (
                <button
                  key={pVal}
                  type="button"
                  onClick={() => updatePitch(pVal)}
                  className={`px-1 py-0.5 rounded hover:bg-kiviElevated transition-colors ${
                    pitch === pVal ? 'text-kiviAccent font-bold' : ''
                  }`}
                >
                  {pVal}
                </button>
              ))}
            </div>

            {/* Snap to Pitch toggle */}
            <label className="flex items-center gap-1 ml-1 cursor-pointer text-[10px] text-kiviMuted hover:text-kiviInk">
              <input
                type="checkbox"
                checked={snapToPitch}
                onChange={(e) => setSnapToPitch(e.target.checked)}
                className="rounded border-kiviBorder bg-kiviSurface text-kiviAccent focus:ring-0 h-3 w-3"
              />
              <span>Snap</span>
            </label>
          </div>
        </div>

        {/* Center: Selected range summary */}
        {selectedRange && (
          <div className="flex items-center gap-1.5 rounded bg-kiviAccent/10 border border-kiviAccent/40 px-2 py-0.5 text-[11px] font-sans text-kiviAccent tabular-nums">
            <MousePointer className="h-3 w-3 text-kiviAccent" />
            <span>
              0x{(selectedRange.start * stepBytes).toString(16).toUpperCase()}..0x
              {((selectedRange.end + 1) * stepBytes).toString(16).toUpperCase()} (
              {(selectedRange.end - selectedRange.start + 1) * stepBytes} B)
            </span>
            <button
              type="button"
              aria-label="Clear selected byte range"
              onClick={() => setSelectedRange(null)}
              className="ml-1 cursor-pointer text-[10px] text-kiviMuted hover:text-kiviInk"
              title="Clear selection"
            >
              &times;
            </button>
          </div>
        )}

        {/* Right Toolbar: Tools, Zoom & Navigation */}
        <div className="flex items-center gap-1.5">
          {/* Interaction Mode Toggle */}
          <div className="flex items-center rounded bg-kiviSurface p-0.5 border border-kiviBorder/60">
            <button
              type="button"
              aria-label="Select range tool"
              aria-pressed={interactionMode === 'select'}
              onClick={() => setInteractionMode('select')}
              className={`p-1 rounded transition-colors ${
                interactionMode === 'select'
                  ? 'bg-kiviAccent text-kiviAccentFg'
                  : 'text-kiviMuted hover:text-kiviInk'
              }`}
              title="Select Range Tool (Drag to highlight bytes)"
            >
              <MousePointer className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              aria-label="Pan ROM navigation tool"
              aria-pressed={interactionMode === 'pan'}
              onClick={() => setInteractionMode('pan')}
              className={`p-1 rounded transition-colors ${
                interactionMode === 'pan'
                  ? 'bg-kiviAccent text-kiviAccentFg'
                  : 'text-kiviMuted hover:text-kiviInk'
              }`}
              title="Pan Tool (Drag to navigate ROM)"
            >
              <Move className="h-3.5 w-3.5" />
            </button>
          </div>


          {/* Zoom Buttons */}
          <button
            type="button"
            aria-label="Zoom in waveform"
            onClick={handleZoomIn}
            className="p-1 rounded text-kiviSecondary hover:text-kiviInk hover:bg-kiviElevated transition-colors"
            title="Zoom In"
          >
            <ZoomIn className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            aria-label="Zoom out waveform"
            onClick={handleZoomOut}
            className="p-1 rounded text-kiviSecondary hover:text-kiviInk hover:bg-kiviElevated transition-colors"
            title="Zoom Out"
          >
            <ZoomOut className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            aria-label="Fit entire file"
            onClick={handleFitAll}
            className="p-1 rounded text-kiviSecondary hover:text-kiviInk hover:bg-kiviElevated transition-colors"
            title="Fit Entire File"
          >
            <Maximize2 className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      {memoryMap && memoryMap.rom_size > 0 && (
        <div className="min-w-0 shrink-0 border-b border-kiviBorder/50 bg-kiviBg/80 px-2.5 py-1.5 [@media(max-height:600px)]:hidden">
          <RomMemoryMapBar
            compact
            memoryMap={memoryMap}
            highlightOffset={Math.floor(viewOffset * stepBytes)}
            onJumpToOffset={(off) =>
              setViewOffset(
                Math.max(
                  0,
                  Math.min(Math.max(0, totalSamples - zoom), Math.floor(off / stepBytes))
                )
              )
            }
          />
        </div>
      )}

      {/* Main Waveform Canvas Viewport */}
      <div
        ref={containerRef}
        className={`relative w-full overflow-hidden bg-kiviBg ${fillHeight ? 'min-h-[96px] sm:min-h-[140px] flex-1' : ''}`}
        style={fillHeight ? undefined : { height: `${height}px` }}
      >
        <canvas
          ref={canvasRef}
          className={`absolute inset-0 block h-full w-full ${
            interactionMode === 'select' ? 'cursor-crosshair' : 'cursor-grab active:cursor-grabbing'
          }`}
          onMouseDown={handleMouseDown}
          onMouseEnter={refreshCanvasRect}
          onMouseMove={handleMouseMove}
          onMouseUp={handleMouseUp}
          onMouseLeave={handleMouseLeave}
          onWheel={handleWheel}
        />
        <canvas
          ref={overlayCanvasRef}
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 block h-full w-full"
        />

        {/* Isolated Hover Crosshair & HUD (never re-renders parent KiviWaveform on mouse move) */}
        <WaveformHoverOverlay
          subscribeRef={hoverNotifyRef}
          isDragging={Boolean(dragState)}
          canvasWidth={canvasDimensions.width}
          is16Bit={is16Bit}
          diffRegions={diffRegions}
          detectedCandidates={detectedCandidates}
        />
      </div>

      {/* Minimap ROM Navigation Scrub Bar */}
      <div
        role="slider"
        tabIndex={0}
        aria-label="ROM waveform minimap navigation"
        aria-valuemin={0}
        aria-valuemax={Math.max(0, totalSamples)}
        aria-valuenow={viewOffset}
        onClick={handleMinimapClick}
        onKeyDown={(e) => {
          const step = Math.max(1, Math.floor(zoom * 0.25));
          if (e.key === 'ArrowRight' || e.key === 'PageDown') {
            e.preventDefault();
            setViewOffset((v) => Math.min(Math.max(0, totalSamples - zoom), v + step));
          } else if (e.key === 'ArrowLeft' || e.key === 'PageUp') {
            e.preventDefault();
            setViewOffset((v) => Math.max(0, v - step));
          } else if (e.key === 'Home') {
            e.preventDefault();
            setViewOffset(0);
          } else if (e.key === 'End') {
            e.preventDefault();
            setViewOffset(Math.max(0, totalSamples - zoom));
          }
        }}
        className="relative h-4 shrink-0 w-full bg-kiviSurface border-t border-kiviBorder cursor-pointer group flex items-center focus-visible:outline-2 focus-visible:outline-kiviAccent"
        title="ROM Minimap: Click or use arrow keys to jump viewport"
      >
        {totalSamples > 0 && (
          <div
            className="absolute h-full bg-kiviAccent/25 border-x border-kiviAccent/60 transition-[left,width] duration-75"
            style={{
              left: `${(viewOffset / totalSamples) * 100}%`,
              width: `${Math.max(1, (zoom / totalSamples) * 100)}%`,
            }}
          />
        )}
        <div className="absolute left-2 text-[9px] font-sans text-kiviMuted pointer-events-none tabular-nums">
          ROM Extent: {byteLen} bytes ({totalSamples} samples)
        </div>
        <div className="absolute right-2 text-[9px] font-sans text-kiviMuted pointer-events-none tabular-nums">
          Viewing {viewOffset}..{Math.min(totalSamples, viewOffset + zoom)}
        </div>
      </div>
    </div>
  );
};

export default KiviWaveform;
