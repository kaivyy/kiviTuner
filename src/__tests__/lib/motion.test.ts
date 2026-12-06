import test from 'node:test';
import assert from 'node:assert/strict';
import { BoundedLruCache, evaluateDecay, evaluateSpring } from '../../lib/motion.ts';

test('evaluateSpring converges smoothly across damping regimes', () => {
  for (const damping of [16, 32, 48]) {
    const spec = { stiffness: 300, damping, mass: 1, restEpsilon: 0.001 };
    const mid = evaluateSpring(80, 0, 100, 0, spec);
    assert.ok(Number.isFinite(mid.value));
    assert.ok(mid.value > 0);
    const end = evaluateSpring(2600, 0, 100, 0, spec);
    assert.equal(end.value, 100);
    assert.equal(end.settled, true);
  }
});

test('evaluateDecay settles deterministically and approaches terminal velocity limit', () => {
  const step1 = evaluateDecay(50, 10, 200, 5);
  const step2 = evaluateDecay(200, 10, 200, 5);
  assert.ok(step2.value > step1.value);
  assert.ok(Math.abs(step2.velocity) < Math.abs(step1.velocity));
  const end = evaluateDecay(2500, 10, 200, 5);
  assert.equal(end.settled, true);
  assert.equal(end.velocity, 0);
});

test('BoundedLruCache evicts oldest entry strictly past maxEntries', () => {
  const evicted: string[] = [];
  const cache = new BoundedLruCache<string, number>(2, (_v, k) => evicted.push(k));
  cache.set('a', 1);
  cache.set('b', 2);
  assert.equal(cache.get('a'), 1); // 'b' becomes oldest
  cache.set('c', 3);
  assert.equal(cache.size, 2);
  assert.deepEqual(evicted, ['b']);
  assert.equal(cache.get('b'), undefined);
  assert.equal(cache.get('a'), 1);
  assert.equal(cache.get('c'), 3);
});
