import assert from 'node:assert/strict';
import { after, afterEach, before, beforeEach, test } from 'node:test';
import {
  flushAct,
  mountComponent,
  registerTsxLoaderHooks,
  setupDomEnvironment,
  type DomEnvironmentHandle,
  type MountedComponentHandle,
} from '../../../testUtils/reactDomHarness.ts';
import type { RomMemoryMapBarProps } from '../../../components/workspace/RomMemoryMapBar.tsx';
import type { RomMemoryMapViewProps } from '../../../components/workspace/RomMemoryMapView.tsx';
import type { RomMemoryMap } from '../../../lib/memoryMapLocal.ts';

let ReactMod: typeof import('react');
let RomMemoryMapBar: React.FC<RomMemoryMapBarProps>;
let RomMemoryMapView: React.FC<RomMemoryMapViewProps>;

function makeSampleMemoryMap(): RomMemoryMap {
  return {
    rom_size: 0x4_0000,
    block_size: 512,
    arch: 'tricore',
    inferred_flash_base: 0x8000_0000,
    code_bytes: 0x2_0000,
    calibration_bytes: 0x1_0000,
    blank_bytes: 0x1_0000,
    encrypted_bytes: 0,
    descriptor_bytes: 0,
    unmapped_calibration_bytes: 0x1_0000,
    mapped_table_coverage_pct: 12.5,
    regions: [
      {
        start: 0x0,
        end: 0x2_0000,
        size: 0x2_0000,
        kind: 'code',
        avg_entropy: 6.1,
        mapped_tables_count: 0,
        label: 'Primary TriCore Code',
      },
      {
        start: 0x2_0000,
        end: 0x3_0000,
        size: 0x1_0000,
        kind: 'calibration',
        avg_entropy: 4.2,
        mapped_tables_count: 1,
        label: 'Fuel & Torque Calibration',
      },
      {
        start: 0x3_0000,
        end: 0x4_0000,
        size: 0x1_0000,
        kind: 'blank_erased',
        avg_entropy: 0.0,
        mapped_tables_count: 0,
        label: 'Erased Trailer',
      },
    ],
    blocks: [
      { offset: 0x0, size: 0x2_0000, kind: 'code', entropy: 6.1, mapped: false },
      { offset: 0x2_0000, size: 0x1_0000, kind: 'calibration', entropy: 4.2, mapped: true },
      { offset: 0x3_0000, size: 0x1_0000, kind: 'blank_erased', entropy: 0.0, mapped: false },
    ],
  };
}

let env: DomEnvironmentHandle;
const mounts: MountedComponentHandle[] = [];
const roCallbacks: Array<() => void> = [];
let mockStripWidth = 800;

before(async () => {
  await registerTsxLoaderHooks();
  ({ default: ReactMod } = await import('react'));
  ({ RomMemoryMapBar } = await import('../../../components/workspace/RomMemoryMapBar.tsx'));
  ({ RomMemoryMapView } = await import('../../../components/workspace/RomMemoryMapView.tsx'));
});

beforeEach(() => {
  env = setupDomEnvironment();
  mockStripWidth = 800;
  roCallbacks.length = 0;
  (globalThis as unknown as { ResizeObserver: unknown }).ResizeObserver = class MockResizeObserver {
    private cb: (entries: Array<{ contentRect: { width: number } }>) => void;
    constructor(cb: (entries: Array<{ contentRect: { width: number } }>) => void) {
      this.cb = cb;
      roCallbacks.push(() => this.cb([{ contentRect: { width: mockStripWidth } }]));
    }
    observe() {}
    unobserve() {}
    disconnect() {}
  };
});

afterEach(async () => {
  while (mounts.length > 0) {
    await mounts.pop()?.unmount();
  }
  await env.teardown();
});

after(() => {});

test('RomMemoryMapBar: container hover + ResizeObserver re-samples without Click bar to jump flicker', async () => {
  const m = await mountComponent(
    ReactMod.createElement(RomMemoryMapBar, {
      memoryMap: makeSampleMemoryMap(),
      onJumpToOffset: () => {},
    })
  );
  mounts.push(m);

  const strip = m.container.querySelector('[role="group"]') as HTMLElement;
  assert.ok(strip);
  strip.getBoundingClientRect = () =>
    ({
      left: 0,
      top: 0,
      right: mockStripWidth,
      bottom: 16,
      width: mockStripWidth,
      height: 16,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    }) as DOMRect;

  const buttons = Array.from(strip.querySelectorAll('button'));
  assert.strictEqual(buttons.length, 3);

  await flushAct(async () => {
    strip.dispatchEvent(
      new env.window.MouseEvent('pointermove', {
        bubbles: true,
        clientX: 100,
        clientY: 8,
      }) as unknown as Event
    );
  });
  const readout = m.container.querySelector('[data-testid="rom-memory-map-readout"]');
  assert.ok(readout?.textContent?.includes('0x0 ('));

  // Simulate moving across sibling segment boundary inside strip: mouseout with relatedTarget inside strip must NOT flash null
  await flushAct(async () => {
    buttons[0].dispatchEvent(
      new env.window.MouseEvent('mouseout', {
        bubbles: true,
        relatedTarget: buttons[1] as never,
      }) as unknown as Event
    );
  });
  assert.ok(
    !readout?.textContent?.includes('Click bar to jump'),
    'Moving between adjacent segments must not drop hover to Click bar to jump'
  );

  // Shrink width dynamically under stationary clientX=100 -> 100/180 = 0.555 -> maps to 0x20000 cleanly without null flash
  mockStripWidth = 180;
  await flushAct(async () => {
    for (const cb of roCallbacks) cb();
  });
  assert.ok(readout?.textContent?.includes('0x20000'));
  assert.ok(!readout?.textContent?.includes('Click bar to jump'));

  // Only leaving the outer strip resets the readout
  await flushAct(async () => {
    strip.dispatchEvent(
      new env.window.MouseEvent('mouseout', {
        bubbles: true,
        relatedTarget: undefined,
      }) as unknown as Event
    );
  });
  assert.ok(readout?.textContent?.includes('Click bar to jump'));
});

test('RomMemoryMapView: switches Structural Segments to compact non-overflowing cards below 740px', async () => {
  mockStripWidth = 560;
  const m = await mountComponent(
    ReactMod.createElement(RomMemoryMapView, {
      romData: new Uint8Array(64),
      romLoaded: true,
      romSize: 0x4_0000,
      memoryMap: makeSampleMemoryMap(),
      maps: [],
      onRefreshMemoryMap: () => {},
      onJumpToHex: () => {},
      onJumpToWaveform: () => {},
      onRunScanner: () => {},
    })
  );
  mounts.push(m);

  // Trigger resize observer notifications after initial mount
  await flushAct(async () => {
    for (const cb of roCallbacks) cb();
  });
  assert.ok(
    m.container.querySelector('[data-testid="structural-segments-cards"]'),
    'Compact card view should render at narrow pane widths (< 740px)'
  );
  assert.strictEqual(m.container.querySelector('table'), null);

  // Expand width >= 740px -> restores full desktop table
  mockStripWidth = 960;
  await flushAct(async () => {
    for (const cb of roCallbacks) cb();
  });
  assert.ok(m.container.querySelector('table'));
});
