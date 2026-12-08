import { useEffect, useState, type RefObject } from 'react';

export interface VirtualRowWindow {
  startIndex: number;
  endIndex: number;
  topSpacerPx: number;
  bottomSpacerPx: number;
}

/**
 * Computes fixed-row virtualized `[startIndex, endIndex)` bounds and spacer heights
 * (adapted cleanly from `egui::ScrollArea::show_rows` / Floem `VirtualList`).
 */
export function computeVirtualRowWindow(
  scrollTop: number,
  viewportHeight: number,
  totalCount: number,
  rowHeight: number,
  overscan = 6,
  fallbackVisibleCount = 32
): VirtualRowWindow {
  if (totalCount <= 0) {
    return { startIndex: 0, endIndex: 0, topSpacerPx: 0, bottomSpacerPx: 0 };
  }
  const safeRowHeight = Math.max(1, rowHeight);
  const safeOverscan = Math.max(0, Math.trunc(overscan));
  if (viewportHeight <= 0) {
    const endIndex = Math.min(totalCount, Math.max(1, Math.trunc(fallbackVisibleCount)));
    return {
      startIndex: 0,
      endIndex,
      topSpacerPx: 0,
      bottomSpacerPx: Math.max(0, totalCount - endIndex) * safeRowHeight,
    };
  }
  const safeScrollTop = Math.max(0, scrollTop);
  const firstVisible = Math.floor(safeScrollTop / safeRowHeight);
  const visibleRows = Math.ceil(viewportHeight / safeRowHeight);
  const startIndex = Math.max(0, Math.min(totalCount - 1, firstVisible - safeOverscan));
  const endIndex = Math.min(totalCount, firstVisible + visibleRows + safeOverscan);
  return {
    startIndex,
    endIndex,
    topSpacerPx: startIndex * safeRowHeight,
    bottomSpacerPx: Math.max(0, totalCount - endIndex) * safeRowHeight,
  };
}

export interface UseVirtualRowsOptions {
  totalCount: number;
  rowHeight: number;
  containerRef: RefObject<HTMLElement | null>;
  overscan?: number;
  fallbackVisibleCount?: number;
}

/**
 * Tracks a scroll container with passive `scroll` (rAF-coalesced) and `ResizeObserver`
 * so long tables/lists keep a constant bounded DOM count.
 */
export function useVirtualRows({
  totalCount,
  rowHeight,
  containerRef,
  overscan = 6,
  fallbackVisibleCount = 32,
}: UseVirtualRowsOptions): VirtualRowWindow {
  const [viewport, setViewport] = useState<{ scrollTop: number; height: number }>({
    scrollTop: 0,
    height: 0,
  });

  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;

    let rafId: number | null = null;
    const sync = () => {
      const nextTop = el.scrollTop;
      const nextHeight = el.clientHeight;
      setViewport((prev) =>
        prev.scrollTop === nextTop && prev.height === nextHeight
          ? prev
          : { scrollTop: nextTop, height: nextHeight }
      );
    };

    const onScroll = () => {
      if (rafId !== null) return;
      if (typeof requestAnimationFrame === 'function') {
        rafId = requestAnimationFrame(() => {
          rafId = null;
          sync();
        });
      } else {
        sync();
      }
    };

    sync();
    el.addEventListener('scroll', onScroll, { passive: true });
    let observer: ResizeObserver | null = null;
    if (typeof ResizeObserver === 'function') {
      observer = new ResizeObserver(sync);
      observer.observe(el);
    }

    return () => {
      el.removeEventListener('scroll', onScroll);
      observer?.disconnect();
      if (rafId !== null && typeof cancelAnimationFrame === 'function') {
        cancelAnimationFrame(rafId);
      }
    };
  }, [containerRef, totalCount]);

  return computeVirtualRowWindow(
    viewport.scrollTop,
    viewport.height,
    totalCount,
    rowHeight,
    overscan,
    fallbackVisibleCount
  );
}
