import test from 'node:test';
import assert from 'node:assert/strict';
import { clampDockedPanelWidths, computePanelResize, computeSplitRatio } from '../../../components/layout/resizeModel.ts';

test('computePanelResize clamps bounds and previews auto-collapse below threshold', () => {
  assert.deepEqual(
    computePanelResize({ rawWidth: 320, minWidth: 180, maxWidth: 440, collapseThreshold: 140 }),
    { width: 320, willCollapse: false }
  );
  assert.deepEqual(
    computePanelResize({ rawWidth: 600, minWidth: 180, maxWidth: 440, collapseThreshold: 140 }),
    { width: 440, willCollapse: false }
  );
  assert.deepEqual(
    computePanelResize({ rawWidth: 155, minWidth: 180, maxWidth: 440, collapseThreshold: 140 }),
    { width: 180, willCollapse: false }
  );
  assert.deepEqual(
    computePanelResize({
      rawWidth: 120,
      minWidth: 180,
      maxWidth: 440,
      collapseThreshold: 140,
      minPreviewWidth: 112,
    }),
    { width: 120, willCollapse: true }
  );
  assert.deepEqual(
    computePanelResize({
      rawWidth: 20,
      minWidth: 180,
      maxWidth: 440,
      collapseThreshold: 140,
      minPreviewWidth: 112,
    }),
    { width: 112, willCollapse: true }
  );
});

test('computeSplitRatio clamps within bounds and handles invalid geometry safely', () => {
  assert.strictEqual(
    computeSplitRatio({ pointerPos: 500, containerStart: 100, containerSize: 1000 }),
    0.4
  );
  assert.strictEqual(
    computeSplitRatio({ pointerPos: 120, containerStart: 100, containerSize: 1000 }),
    0.25
  );
  assert.strictEqual(
    computeSplitRatio({ pointerPos: 990, containerStart: 100, containerSize: 1000 }),
    0.75
  );
  assert.strictEqual(
    computeSplitRatio({ pointerPos: 200, containerStart: 100, containerSize: 0 }),
    0.5
  );
});

test('clampDockedPanelWidths preserves minimum main workspace width across viewport resizes', () => {
  const clamped = clampDockedPanelWidths({
    viewportWidth: 1040,
    railWidth: 44,
    minMainWidth: 360,
    explorerOpen: true,
    explorerWidth: 400,
    explorerMin: 180,
    explorerMax: 440,
    explorerResizing: false,
    rightOpen: true,
    rightWidth: 420,
    rightMin: 220,
    rightMax: 480,
    rightResizing: false,
  });
  const mainRemaining = 1040 - 44 - clamped.explorerWidth - clamped.rightWidth;
  assert.ok(mainRemaining >= 360, `Expected mainRemaining >= 360, got ${mainRemaining}`);
  assert.ok(clamped.explorerWidth >= 180);
  assert.ok(clamped.rightWidth >= 220);

  // During an active auto-collapse drag below minWidth, do not override collapse preview width.
  const dragging = clampDockedPanelWidths({
    viewportWidth: 1440,
    railWidth: 44,
    minMainWidth: 360,
    explorerOpen: true,
    explorerWidth: 108,
    explorerMin: 180,
    explorerMax: 440,
    explorerResizing: true,
    rightOpen: true,
    rightWidth: 280,
    rightMin: 220,
    rightMax: 480,
    rightResizing: false,
  });
  assert.strictEqual(dragging.explorerWidth, 108);
});
