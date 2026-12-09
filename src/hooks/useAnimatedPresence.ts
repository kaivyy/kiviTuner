import { useEffect, useRef, useState } from 'react';

export type PresenceState = 'entering' | 'open' | 'closing';

export function prefersReducedMotion(): boolean {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return false;
  }
  return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

/**
 * Keeps an overlay, drawer, or modal mounted during its CSS transition.
 * When `animateEnter` is enabled for dynamic toggles, starts one frame in
 * `'entering'` before promoting via rAF to `'open'` so width/transform glide smoothly.
 */
export function useAnimatedPresence(
  isOpen: boolean,
  exitMs = 120,
  animateEnter = false
): { mounted: boolean; state: PresenceState } {
  const [mounted, setMounted] = useState(isOpen);
  const [state, setState] = useState<PresenceState>(isOpen ? 'open' : 'closing');
  const mountedRef = useRef(isOpen);

  useEffect(() => {
    let raf1: number | null = null;
    let raf2: number | null = null;

    if (isOpen) {
      const wasMounted = mountedRef.current;
      mountedRef.current = true;
      setMounted(true);

      if (
        animateEnter &&
        !wasMounted &&
        !prefersReducedMotion() &&
        typeof requestAnimationFrame === 'function'
      ) {
        setState('entering');
        raf1 = requestAnimationFrame(() => {
          raf2 = requestAnimationFrame(() => {
            setState('open');
          });
        });
      } else {
        setState('open');
      }

      return () => {
        if (raf1 !== null && typeof cancelAnimationFrame === 'function') cancelAnimationFrame(raf1);
        if (raf2 !== null && typeof cancelAnimationFrame === 'function') cancelAnimationFrame(raf2);
      };
    }

    if (!mountedRef.current) return;
    if (prefersReducedMotion() || exitMs <= 0) {
      mountedRef.current = false;
      setState('closing');
      setMounted(false);
      return;
    }

    setState('closing');
    const timer = setTimeout(() => {
      mountedRef.current = false;
      setMounted(false);
    }, exitMs);
    return () => clearTimeout(timer);
  }, [isOpen, exitMs, animateEnter]);

  // Derive `'closing'` synchronously on render when closing begins so drawers and resize
  // handles start collapsing together on frame 0 instead of lagging 1 effect tick behind.
  const effectiveState: PresenceState =
    !isOpen && mounted
      ? 'closing'
      : isOpen && !mounted && animateEnter && !prefersReducedMotion()
        ? 'entering'
        : state;

  return { mounted, state: effectiveState };
}
