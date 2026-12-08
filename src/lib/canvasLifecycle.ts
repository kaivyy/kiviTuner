import { BoundedLruCache } from './motion.ts';

/**
 * Releases a canvas backing store immediately by setting pixel dimensions to 0x0.
 */
export function shrinkCanvasBackingStore(canvas: HTMLCanvasElement | null | undefined): void {
  if (!canvas) return;
  if (canvas.width !== 0) canvas.width = 0;
  if (canvas.height !== 0) canvas.height = 0;
}

const activeEffectCaches = new Set<BoundedEffectCache>();

/**
 * Bounded offscreen `<canvas>` layer cache inspired by Slint's `BoxShadowCache`:
 * caps cached entries at `maxEntries` (default 16), shrinks evicted surfaces to 0x0,
 * invalidates cleanly when `devicePixelRatio` changes, and trims all surfaces on idle.
 */
export class BoundedEffectCache {
  private readonly lru: BoundedLruCache<string, HTMLCanvasElement>;
  private lastDpr = 0;

  constructor(maxEntries = 16, registerGlobal = true) {
    this.lru = new BoundedLruCache<string, HTMLCanvasElement>(maxEntries, (canvas) => {
      shrinkCanvasBackingStore(canvas);
    });
    if (registerGlobal) {
      activeEffectCaches.add(this);
    }
  }

  get size(): number {
    return this.lru.size;
  }

  get currentDpr(): number {
    return this.lastDpr;
  }

  /** Invalidates and releases all cached offscreen surfaces when DPR changes. */
  syncDpr(dpr: number): boolean {
    if (this.lastDpr === dpr) return false;
    if (this.lastDpr !== 0) {
      this.lru.clear();
    }
    this.lastDpr = dpr;
    return true;
  }

  get(key: string): HTMLCanvasElement | undefined {
    return this.lru.get(key);
  }

  set(key: string, canvas: HTMLCanvasElement): void {
    this.lru.set(key, canvas);
  }

  clear(): void {
    this.lru.clear();
  }

  dispose(): void {
    this.lru.clear();
    activeEffectCaches.delete(this);
  }
}

/** Releases all registered offscreen canvas effect caches (called on sustained background idle). */
export function trimAllCanvasEffectCaches(): number {
  let cleared = 0;
  for (const cache of activeEffectCaches) {
    if (cache.size > 0) {
      cleared += cache.size;
      cache.clear();
    }
  }
  return cleared;
}

/**
 * Subscribes to `document.visibilitychange` and display `devicePixelRatio` changes
 * so active views can shrink GPU backing stores while hidden and repaint cleanly on restore/DPR switch.
 */
export function subscribeVisibilityAndDpr(
  onHidden: () => void,
  onRestoreOrDprChange: () => void
): () => void {
  if (typeof document === 'undefined' || typeof window === 'undefined') {
    return () => {};
  }

  const handleVisibility = () => {
    if (document.hidden) {
      onHidden();
    } else {
      onRestoreOrDprChange();
    }
  };
  document.addEventListener('visibilitychange', handleVisibility);

  let mediaQuery: MediaQueryList | null = null;
  let mediaListener: (() => void) | null = null;

  const attachDprListener = () => {
    if (typeof window.matchMedia !== 'function') return;
    if (mediaQuery && mediaListener) {
      if (typeof mediaQuery.removeEventListener === 'function') {
        mediaQuery.removeEventListener('change', mediaListener);
      } else if (typeof mediaQuery.removeListener === 'function') {
        mediaQuery.removeListener(mediaListener);
      }
    }
    const currentDpr = window.devicePixelRatio || 1;
    mediaQuery = window.matchMedia(`(resolution: ${currentDpr}dppx)`);
    mediaListener = () => {
      attachDprListener();
      if (!document.hidden) {
        onRestoreOrDprChange();
      }
    };
    if (typeof mediaQuery.addEventListener === 'function') {
      mediaQuery.addEventListener('change', mediaListener);
    } else if (typeof mediaQuery.addListener === 'function') {
      mediaQuery.addListener(mediaListener);
    }
  };

  attachDprListener();

  return () => {
    document.removeEventListener('visibilitychange', handleVisibility);
    if (mediaQuery && mediaListener) {
      if (typeof mediaQuery.removeEventListener === 'function') {
        mediaQuery.removeEventListener('change', mediaListener);
      } else if (typeof mediaQuery.removeListener === 'function') {
        mediaQuery.removeListener(mediaListener);
      }
    }
  };
}
