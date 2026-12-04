import test from 'node:test';
import assert from 'node:assert/strict';
import {
  areHeatmapRowCallbacksEqual,
  clientYToSvgY,
  shouldIgnoreHeatmapKeyTarget,
  validateCellCommitValue,
} from '../../../../components/editor/heatmap/heatmapEditorModel.ts';
import { canMutateScalarOrFlagBits, parseFlexibleNumericInput } from '../../../../components/editor/scalarFlagModel.ts';

test('Wave 2: shouldIgnoreHeatmapKeyTarget isolates non-cell form inputs and preserves inline cell editor', () => {
  assert.equal(
    shouldIgnoreHeatmapKeyTarget({ tagName: 'INPUT', getAttribute: () => null }),
    true
  );
  assert.equal(
    shouldIgnoreHeatmapKeyTarget({ tagName: 'SELECT', getAttribute: () => null }),
    true
  );
  assert.equal(
    shouldIgnoreHeatmapKeyTarget({ tagName: 'TEXTAREA', getAttribute: () => null }),
    true
  );
  assert.equal(
    shouldIgnoreHeatmapKeyTarget({
      tagName: 'INPUT',
      getAttribute: (name: string) => (name === 'data-cell-editor' ? 'true' : null),
    }),
    false
  );
  assert.equal(shouldIgnoreHeatmapKeyTarget({ tagName: 'DIV', getAttribute: () => null }), false);
});

test('Wave 2: areHeatmapRowCallbacksEqual invalidates memo when pointer or edit callbacks change', () => {
  const noop = () => {};
  const other = () => {};
  const base = {
    onRowHeaderClick: noop,
    onCellMouseDown: noop,
    onCellMouseEnter: noop,
    onStartEdit: noop,
    onChangeEditingValue: noop,
    onCommitEdit: noop,
    onStartEditYHeader: noop,
    onChangeYHeaderValue: noop,
    onCommitYHeader: noop,
    onCancelYHeader: noop,
  };
  assert.equal(areHeatmapRowCallbacksEqual(base, { ...base }), true);
  assert.equal(areHeatmapRowCallbacksEqual(base, { ...base, onCellMouseEnter: other }), false);
  assert.equal(areHeatmapRowCallbacksEqual(base, { ...base, onCellMouseDown: other }), false);
});

test('Wave 2: parseFlexibleNumericInput parses hex/float and enforces Scalar 0x04 lookup lock & min/max clamps', () => {
  assert.equal(parseFlexibleNumericInput('0x04'), 4);
  assert.equal(parseFlexibleNumericInput('0xFF'), 255);
  assert.equal(parseFlexibleNumericInput('-12.5'), -12.5);
  assert.equal(parseFlexibleNumericInput('invalid'), null);

  assert.equal(
    canMutateScalarOrFlagBits({ readOnly: false, disableArbitraryInput: true, hasLookup: true }),
    false
  );
  assert.equal(
    canMutateScalarOrFlagBits({ readOnly: false, disableArbitraryInput: false, hasLookup: true }),
    true
  );

  // Lookup lock rejects arbitrary values not in lookup table
  const entries = [
    { input: '0x00', output: 'Off' },
    { input: '0x04', output: 'Active' },
  ];
  assert.equal(
    validateCellCommitValue(3, { disableArbitraryInput: true, lookupEntries: entries }).accepted,
    false
  );
  assert.deepEqual(
    validateCellCommitValue(4, { disableArbitraryInput: true, lookupEntries: entries }),
    { accepted: true, value: 4 }
  );

  // Min/max range clamping
  assert.deepEqual(
    validateCellCommitValue(150, { minVal: 10, maxVal: 100, useLowRange: true, useHighRange: true }),
    { accepted: true, value: 100 }
  );
});

test('Wave 2: clientYToSvgY accounts for SVG preserveAspectRatio letterbox padding on wide/narrow containers', () => {
  // SVG 560x210 inside a narrow 280x200 box -> rendered scale = min(280/560=0.5, 200/210=0.95) = 0.5
  // drawnH = 210 * 0.5 = 105px, offsetTop = 100 + (200 - 105)/2 = 147.5px
  const rect = { top: 100, width: 280, height: 200 };
  const svgYTop = clientYToSvgY(147.5, rect, 560, 210);
  const svgYBottom = clientYToSvgY(147.5 + 105, rect, 560, 210);
  assert.ok(svgYTop !== null && Math.abs(svgYTop - 0) < 1e-6);
  assert.ok(svgYBottom !== null && Math.abs(svgYBottom - 210) < 1e-6);
});
