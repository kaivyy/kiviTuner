import assert from 'node:assert/strict';
import test from 'node:test';
import {
  buildWaveformStaticKey,
  type RenderWaveformFrameParams,
} from '../../../components/waveform/waveformCanvasRender.ts';

function makeWaveformParams(
  overrides: Partial<RenderWaveformFrameParams> = {}
): RenderWaveformFrameParams {
  return {
    canvas: {} as HTMLCanvasElement,
    width: 800,
    height: 240,
    theme: 'dark',
    is16Bit: true,
    isBigEndian: false,
    totalSamples: 1024,
    zoom: 1,
    pitch: 16,
    viewOffset: 0,
    windowBuckets: null,
    zoomSlice: null,
    data: new Uint8Array(2048),
    getSample: () => 0,
    dragState: null,
    snapToPitch: false,
    selectedRange: null,
    stepBytes: 2,
    ...overrides,
  };
}

test('buildWaveformStaticKey invalidates when isBigEndian or zoomSlice changes', () => {
  const sharedData = new Uint8Array(2048);
  const leKey = buildWaveformStaticKey(
    makeWaveformParams({ data: sharedData, isBigEndian: false }),
    2
  );
  const beKey = buildWaveformStaticKey(
    makeWaveformParams({ data: sharedData, isBigEndian: true }),
    2
  );
  assert.notEqual(leKey, beKey);

  const sliceA = { start: 0x100, bytes: new Uint8Array(64) };
  const sliceB = { start: 0x200, bytes: new Uint8Array(64) };
  const keyA = buildWaveformStaticKey(
    makeWaveformParams({ data: sharedData, zoomSlice: sliceA }),
    2
  );
  const keyB = buildWaveformStaticKey(
    makeWaveformParams({ data: sharedData, zoomSlice: sliceB }),
    2
  );
  assert.notEqual(keyA, keyB);
});
