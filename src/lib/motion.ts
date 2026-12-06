/**
 * Clean-room closed-form spring/decay animation math and bounded LRU cache helpers.
 *
 * Uses exact analytical harmonic-oscillator equations (underdamped, critically damped,
 * and overdamped) so motion is frame-rate independent with zero Euler integration drift.
 */

export interface SpringSpec {
  stiffness: number;
  damping: number;
  mass?: number;
  restEpsilon?: number;
}

export const DEFAULT_UI_SPRING: SpringSpec = {
  stiffness: 260,
  damping: 26,
  mass: 1,
  restEpsilon: 0.002,
};

/** Returns `true` when OS/browser requests reduced motion (or in headless SSR mocks safely). */
export function prefersReducedMotion(): boolean {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return false;
  }
  try {
    return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  } catch {
    return false;
  }
}

/**
 * Evaluates a closed-form damped spring from `from` -> `to` at `elapsedMs`.
 */
export function evaluateSpring(
  elapsedMs: number,
  from: number,
  to: number,
  initialVelocity = 0,
  spec: SpringSpec = DEFAULT_UI_SPRING
): { value: number; velocity: number; settled: boolean } {
  const delta = from - to;
  const eps = spec.restEpsilon ?? 0.002;
  if (
    !Number.isFinite(elapsedMs) ||
    elapsedMs <= 0
  ) {
    return { value: from, velocity: initialVelocity, settled: Math.abs(delta) <= eps && Math.abs(initialVelocity) <= eps };
  }
  if (Math.abs(delta) <= eps && Math.abs(initialVelocity) <= eps) {
    return { value: to, velocity: 0, settled: true };
  }

  const m = Math.max(0.01, spec.mass ?? 1);
  const k = Math.max(0.01, spec.stiffness);
  const c = Math.max(0.01, spec.damping);
  const t = elapsedMs / 1000;
  const omega0 = Math.sqrt(k / m);
  const zeta = c / (2 * Math.sqrt(k * m));

  let disp: number;
  let vel: number;

  if (zeta < 1 - 1e-4) {
    const omegaD = omega0 * Math.sqrt(1 - zeta * zeta);
    const decay = Math.exp(-zeta * omega0 * t);
    const A = delta;
    const B = (initialVelocity + zeta * omega0 * delta) / omegaD;
    const cos = Math.cos(omegaD * t);
    const sin = Math.sin(omegaD * t);
    disp = decay * (A * cos + B * sin);
    vel =
      decay *
      ((-zeta * omega0 * A + omegaD * B) * cos - (zeta * omega0 * B + omegaD * A) * sin);
  } else if (zeta <= 1 + 1e-4) {
    const decay = Math.exp(-omega0 * t);
    const A = delta;
    const B = initialVelocity + omega0 * delta;
    disp = decay * (A + B * t);
    vel = decay * (B - omega0 * (A + B * t));
  } else {
    const sq = Math.sqrt(zeta * zeta - 1);
    const r1 = -omega0 * (zeta - sq);
    const r2 = -omega0 * (zeta + sq);
    const c2 = (initialVelocity - r1 * delta) / (r2 - r1);
    const c1 = delta - c2;
    const e1 = Math.exp(r1 * t);
    const e2 = Math.exp(r2 * t);
    disp = c1 * e1 + c2 * e2;
    vel = c1 * r1 * e1 + c2 * r2 * e2;
  }

  const settled = (Math.abs(disp) <= eps && Math.abs(vel) <= eps) || t >= 2.5;
  if (settled) {
    return { value: to, velocity: 0, settled: true };
  }
  return { value: to + disp, velocity: vel, settled: false };
}

/**
 * Closed-form exponential decay (used for inertial scroll/pan coasting).
 */
export function evaluateDecay(
  elapsedMs: number,
  initialValue: number,
  initialVelocityPerSec: number,
  decayRatePerSec = 4.5,
  restEpsilon = 0.05
): { value: number; velocity: number; settled: boolean } {
  if (!Number.isFinite(elapsedMs) || elapsedMs <= 0) {
    return {
      value: initialValue,
      velocity: initialVelocityPerSec,
      settled: Math.abs(initialVelocityPerSec) <= restEpsilon,
    };
  }
  const t = elapsedMs / 1000;
  const k = Math.max(0.1, decayRatePerSec);
  const expFactor = Math.exp(-k * t);
  const value = initialValue + (initialVelocityPerSec / k) * (1 - expFactor);
  const velocity = initialVelocityPerSec * expFactor;
  const settled = Math.abs(velocity) <= restEpsilon || t >= 2.0;
  return {
    value,
    velocity: settled ? 0 : velocity,
    settled,
  };
}

/**
 * Bounded LRU cache storing offscreen surfaces / render layers up to `maxEntries`.
 */
export class BoundedLruCache<K, V> {
  private readonly map = new Map<K, V>();
  readonly maxEntries: number;
  private readonly onEvict?: (value: V, key: K) => void;

  constructor(maxEntries = 16, onEvict?: (value: V, key: K) => void) {
    this.maxEntries = Math.max(1, Math.trunc(maxEntries));
    this.onEvict = onEvict;
  }

  get size(): number {
    return this.map.size;
  }

  get(key: K): V | undefined {
    const val = this.map.get(key);
    if (val === undefined) return undefined;
    // Refresh recency order in O(1) Map operations.
    this.map.delete(key);
    this.map.set(key, val);
    return val;
  }

  set(key: K, value: V): void {
    if (this.map.has(key)) {
      this.map.delete(key);
    } else if (this.map.size >= this.maxEntries) {
      const oldestKey = this.map.keys().next().value;
      if (oldestKey !== undefined) {
        const oldVal = this.map.get(oldestKey);
        this.map.delete(oldestKey);
        if (oldVal !== undefined && this.onEvict) {
          this.onEvict(oldVal, oldestKey);
        }
      }
    }
    this.map.set(key, value);
  }

  clear(): void {
    if (this.onEvict) {
      for (const [k, v] of this.map) {
        this.onEvict(v, k);
      }
    }
    this.map.clear();
  }
}
