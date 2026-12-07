import test from 'node:test';
import assert from 'node:assert/strict';
import {
  VIEWPORT_TOP_INSET,
  applyWindowResize,
  clampWindowPosition,
  computeInitialRect,
  fitRectToViewport,
  focusFloatingWindow,
  getMinimizedFloatingWindows,
  getTopFloatingWindowId,
  getWindowZIndex,
  registerFloatingWindow,
  requestRestoreFloatingWindow,
  resetWindowStackForTests,
  setFloatingWindowMinimized,
  subscribeWindowRestore,
  unregisterFloatingWindow,
} from '../../../components/layout/floatingWindowModel.ts';

test('computeInitialRect keeps floating windows inside desktop and mobile viewports', () => {
  const desktop = computeInitialRect(1440, 900, 700, 740, 420, 460, 0, 'center');
  assert.ok(desktop.x >= 8);
  assert.ok(desktop.y >= VIEWPORT_TOP_INSET);
  assert.ok(desktop.width >= 420 && desktop.width <= 1424);
  assert.ok(desktop.height >= 460 && desktop.height <= 900 - VIEWPORT_TOP_INSET);

  const mobile = computeInitialRect(375, 812, 880, 640, 460, 420, 0, 'center');
  assert.equal(mobile.x, 8);
  assert.equal(mobile.width, 359);
  assert.ok(mobile.height <= 812 - VIEWPORT_TOP_INSET);
});

test('clampWindowPosition keeps titlebar grab handle reachable across viewport edges', () => {
  const topClipped = clampWindowPosition(
    { x: 200, y: -120, width: 500, height: 400 },
    1440,
    900
  );
  assert.equal(topClipped.y, VIEWPORT_TOP_INSET);

  const offRight = clampWindowPosition(
    { x: 2000, y: 200, width: 500, height: 400 },
    1440,
    900
  );
  assert.equal(offRight.x, 1440 - 140);

  const offLeft = clampWindowPosition(
    { x: -1000, y: 200, width: 500, height: 400 },
    1440,
    900
  );
  assert.equal(offLeft.x, -500 + 140);
});

test('applyWindowResize enforces strict minimum bounds from SE and NW without drifting opposite edge', () => {
  const start = { x: 400, y: 200, width: 600, height: 500 };
  const bounds = { minWidth: 380, minHeight: 440 };

  const shrunkSe = applyWindowResize(start, 'se', -500, -500, bounds, 1440, 900);
  assert.deepEqual(shrunkSe, { x: 400, y: 200, width: 380, height: 440 });

  const shrunkNw = applyWindowResize(start, 'nw', 500, 500, bounds, 1440, 900);
  // Opposite bottom-right edge (1000, 700) must stay pinned!
  assert.equal(shrunkNw.x + shrunkNw.width, 1000);
  assert.equal(shrunkNw.y + shrunkNw.height, 700);
  assert.equal(shrunkNw.width, 380);
  assert.equal(shrunkNw.height, 440);
});

test('floating window focus stack updates top window and z-index cleanly', () => {
  resetWindowStackForTests();
  registerFloatingWindow('telemetry');
  registerFloatingWindow('flash');
  assert.equal(getTopFloatingWindowId(), 'flash');
  assert.ok(getWindowZIndex('flash') > getWindowZIndex('telemetry'));

  focusFloatingWindow('telemetry');
  assert.equal(getTopFloatingWindowId(), 'telemetry');
  assert.ok(getWindowZIndex('telemetry') > getWindowZIndex('flash'));

  unregisterFloatingWindow('telemetry');
  assert.equal(getTopFloatingWindowId(), 'flash');
});

test('minimized windows dock cleanly into StatusBar registry and restore on demand', () => {
  resetWindowStackForTests();
  registerFloatingWindow('diff');
  setFloatingWindowMinimized('diff', 'Binary ROM Difference Analyzer', true);
  assert.deepEqual(getMinimizedFloatingWindows(), [
    { id: 'diff', title: 'Binary ROM Difference Analyzer' },
  ]);

  const restoredIds: string[] = [];
  const unsub = subscribeWindowRestore((id) => restoredIds.push(id));
  requestRestoreFloatingWindow('diff');
  unsub();

  assert.deepEqual(restoredIds, ['diff']);
  assert.deepEqual(getMinimizedFloatingWindows(), []);
});

test('fitRectToViewport keeps shrunk desktop windows inside narrow viewports below mobile menubar', () => {
  const fitted = fitRectToViewport(
    { x: 320, y: 120, width: 960, height: 720 },
    { minWidth: 520, minHeight: 440 },
    640,
    520
  );
  assert.ok(fitted.x >= 8 && fitted.x + fitted.width <= 632);
  assert.ok(fitted.y >= 34 && fitted.y + fitted.height <= 512);
});

test('getTopFloatingWindowId skips minimized windows and selects highest non-minimized window', () => {
  resetWindowStackForTests();
  registerFloatingWindow('telemetry');
  registerFloatingWindow('flash');
  assert.equal(getTopFloatingWindowId(), 'flash');

  setFloatingWindowMinimized('flash', 'Flash Panel', true);
  assert.equal(getTopFloatingWindowId(), 'telemetry');

  setFloatingWindowMinimized('flash', 'Flash Panel', false);
  focusFloatingWindow('flash');
  assert.equal(getTopFloatingWindowId(), 'flash');
});
