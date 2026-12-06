import { useEffect, useRef, useState } from 'react';

export type PresenceState = 'open' | 'closing';

export function prefersReducedMotion(): boolean {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return false;
  }
  return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

/**
 * Keeps an overlay, drawer, or modal mounted briefly during its CSS exit
 * transition so both open and close feel smooth without retaining idle DOM.
 */
export function useAnimatedPresence(
  isOpen: boolean,
  exitMs = 120
): { mounted: boolean; state: PresenceState } {
  const [mounted, setMounted] = useState(isOpen);
  const [state, setState] = useState<PresenceState>(isOpen ? 'open' : 'closing');

  useEffect(() => {
    if (isOpen) {
      setMounted(true);
      setState('open');
      return;
    }
    if (!mounted) return;
    if (prefersReducedMotion() || exitMs <= 0) {
      setState('closing');
      setMounted(false);
      return;
    }
    setState('closing');
    const timer = window.setTimeout(() => {
      setMounted(false);
    }, exitMs);
    return () => window.clearTimeout(timer);
  }, [isOpen, exitMs, mounted]);

  return { mounted, state };
}

/**
 * Resolves drawer enter/exit animation classes without re-triggering entrance
 * keyframes when suppressAnimation toggles during viewport resizes.
 */
export function useDrawerAnimClass(
  animState: PresenceState | 'swap',
  suppressAnimation: boolean,
  side: 'left' | 'right'
): string {
  const enterClassRef = useRef<string>(
    suppressAnimation
      ? ''
      : animState === 'swap'
        ? 'kivi-anim-fade-in'
        : side === 'left'
          ? 'kivi-anim-slide-left-in'
          : 'kivi-anim-slide-right-in'
  );

  if (animState === 'closing') {
    return suppressAnimation
      ? ''
      : side === 'left'
        ? 'kivi-anim-slide-left-out'
        : 'kivi-anim-slide-right-out';
  }

  return enterClassRef.current;
}
