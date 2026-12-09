import test from 'node:test';
import assert from 'node:assert/strict';
import {
  applyPasteSpecial,
  applyTsvPaste,
} from '../../../../components/editor/heatmap/heatmapClipboard.ts';
import { useHeatmapKeyboard } from '../../../../components/editor/heatmap/useHeatmapKeyboard.ts';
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

test('Wave 2: heatmapClipboard trims leading spaces, rejects Infinity strings, and computes ragged maxC', () => {
  const base = [
    [1, 2, 3, 4],
    [5, 6, 7, 8],
  ];
  const sel = { minR: 0, maxR: 0, minC: 1, maxC: 1 };

  const infPaste = applyTsvPaste(base, sel, 1, 'Infinity\t-Infinity');
  assert.equal(infPaste, null);

  const infSpecial = applyPasteSpecial(base, sel, 1, 'add', 'Infinity');
  assert.equal(infSpecial, null);

  const ragged = applyTsvPaste(base, sel, 1, '  10\n  20\t30\t40\n\n');
  assert.ok(ragged);
  assert.equal(ragged.pastedCount, 4);
  assert.equal(ragged.range.minC, 1);
  assert.equal(ragged.range.maxC, 3);
  assert.equal(ragged.next[0][1], 10);
  assert.equal(ragged.next[1][1], 20);
  assert.equal(ragged.next[1][2], 30);
  assert.equal(ragged.next[1][3], 40);
});

test('Wave 2: useHeatmapKeyboard ignores Ctrl++/Ctrl+-/Meta++/Meta+- zoom chords and triggers step adjust cleanly', () => {
  let stepCalls = 0;
  const noop = () => {};
  const { handleKeyDown } = useHeatmapKeyboard({
    isPercentModalOpen: false,
    isPasteSpecialOpen: false,
    isSetConstantOpen: false,
    editingCell: null,
    readOnly: false,
    numRows: 2,
    dispRows: 2,
    dispCols: 2,
    viewTransposed: false,
    coarseMultiplier: 5,
    matrix: [
      [1, 2],
      [3, 4],
    ],
    decimals: 1,
    anchorCell: { r: 0, c: 0 },
    cursorCell: { r: 0, c: 0 },
    activeSelection: { minR: 0, maxR: 0, minC: 0, maxC: 0 },
    toCanon: (r, c) => ({ r, c }),
    formatInitialEditValue: (_r, _c, v) => String(v),
    commitEdit: noop,
    setIsPercentModalOpen: noop,
    setIsPasteSpecialOpen: noop,
    setPasteSpecialMode: noop,
    setIsSetConstantOpen: noop,
    setConstantInput: noop,
    setEditingCell: noop,
    setAnchorCell: noop,
    setCursorCell: noop,
    setSelection: noop,
    handleCopyTSV: noop,
    handlePasteTSV: async () => {},
    handleSelectAll: noop,
    handleStepAdjust: () => {
      stepCalls += 1;
    },
    handleRevertSelection: noop,
    handleSmooth3x3: noop,
    handleInterpolate2D: noop,
    handleInterpolateHorizontal: noop,
    handleInterpolateVertical: noop,
    handleOuterInterpolate: async () => {},
  });

  const makeKeyEvent = (key: string, mods: Partial<{ ctrlKey: boolean; metaKey: boolean; altKey: boolean; shiftKey: boolean }> = {}) =>
    ({
      key,
      ctrlKey: Boolean(mods.ctrlKey),
      metaKey: Boolean(mods.metaKey),
      altKey: Boolean(mods.altKey),
      shiftKey: Boolean(mods.shiftKey),
      target: { tagName: 'DIV', getAttribute: () => null },
      nativeEvent: { isComposing: false },
      preventDefault: noop,
      stopPropagation: noop,
    }) as unknown as Parameters<typeof handleKeyDown>[0];

  handleKeyDown(makeKeyEvent('+', { ctrlKey: true }));
  handleKeyDown(makeKeyEvent('-', { ctrlKey: true }));
  handleKeyDown(makeKeyEvent('+', { metaKey: true }));
  handleKeyDown(makeKeyEvent('-', { metaKey: true }));
  handleKeyDown(makeKeyEvent('*', { ctrlKey: true }));
  assert.equal(stepCalls, 0);

  handleKeyDown(makeKeyEvent('+', { shiftKey: true }));
  handleKeyDown(makeKeyEvent('-', {}));
  assert.equal(stepCalls, 2);
});
