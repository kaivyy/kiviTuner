import { after, afterEach, before, test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  flushAct,
  mountComponent,
  registerTsxLoaderHooks,
  setupDomEnvironment,
  type DomEnvironmentHandle,
  type MountedComponentHandle,
} from '../../../testUtils/reactDomHarness.ts';
import type { RomMemoryMap } from '../../../lib/memoryMapLocal.ts';
import type { RomMemoryMapBarProps } from '../../../components/workspace/RomMemoryMapBar.tsx';
import type { CurveProfileChartProps } from '../../../components/editor/heatmap/CurveProfileChart.tsx';
import type { Surface3DOverlayHudProps } from '../../../components/editor/surface3d/Surface3DOverlayHud.tsx';

let ReactMod: typeof import('react');
let RomMemoryMapBar: React.FC<RomMemoryMapBarProps>;
let CurveProfileChart: React.FC<CurveProfileChartProps>;
let Surface3DOverlayHud: React.FC<Surface3DOverlayHudProps>;
let dom: DomEnvironmentHandle | null = null;
const mounts: MountedComponentHandle[] = [];

before(async () => {
  registerTsxLoaderHooks();
  dom = setupDomEnvironment();
  ReactMod = (await import('react')).default ?? (await import('react'));
  ({ RomMemoryMapBar } = await import('../../../components/workspace/RomMemoryMapBar.tsx'));
  ({ CurveProfileChart } = await import('../../../components/editor/heatmap/CurveProfileChart.tsx'));
  ({ Surface3DOverlayHud } = await import('../../../components/editor/surface3d/Surface3DOverlayHud.tsx'));
});

afterEach(async () => {
  while (mounts.length > 0) {
    await mounts.pop()?.unmount();
  }
});

after(async () => {
  if (dom) {
    await dom.teardown();
    dom = null;
  }
});

function buildDenseMemoryMap(blockCount = 128): RomMemoryMap {
  const blockSize = 4096;
  return {
    rom_size: blockCount * blockSize,
    block_size: blockSize,
    arch: 'tricore',
    inferred_flash_base: 0x80000000,
    code_bytes: (blockCount / 2) * blockSize,
    calibration_bytes: (blockCount / 2) * blockSize,
    blank_bytes: 0,
    encrypted_bytes: 0,
    descriptor_bytes: 0,
    unmapped_calibration_bytes: blockSize,
    mapped_table_coverage_pct: 50,
    regions: [],
    blocks: Array.from({ length: blockCount }, (_, idx) => ({
      offset: idx * blockSize,
      size: blockSize,
      kind: idx % 2 === 0 ? 'calibration' : 'code',
      entropy: idx % 2 === 0 ? 5.2 : 7.1,
      mapped: idx === 10,
    })),
  };
}

test('RomMemoryMapBar keeps dedicated non-shifting readout row and omits shrink-0/borders on dense segments', async () => {
  const memoryMap = buildDenseMemoryMap(128);
  const handle = await mountComponent(
    ReactMod.createElement(RomMemoryMapBar, {
      memoryMap,
      onJumpToOffset: () => {},
      onOpenMemoryMapView: () => {},
    })
  );
  mounts.push(handle);

  const readout = handle.container.querySelector('[data-testid="rom-memory-map-readout"]');
  assert.ok(readout, 'dedicated hover readout row must always exist in layout flow');
  assert.match(readout.className, /\bh-4\b/);
  assert.match(readout.className, /\btruncate\b/);

  const segmentButtons = Array.from(handle.container.querySelectorAll('button')).filter((btn) =>
    (btn.getAttribute('title') ?? '').startsWith('0x')
  );
  assert.equal(segmentButtons.length, 128);
  for (const btn of segmentButtons) {
    assert.doesNotMatch(btn.className, /\bshrink-0\b/, 'percentage segments must not force horizontal overflow');
    assert.doesNotMatch(btn.className, /\bborder-r\b/, 'dense >48 segment strips hide inter-segment borders');
  }

  await flushAct(() => {
    segmentButtons[10].dispatchEvent(new window.MouseEvent('mouseover', { bubbles: true }));
  });
  assert.match(readout.textContent ?? '', /0xA000/i);

  await flushAct(() => {
    segmentButtons[10].dispatchEvent(new window.MouseEvent('mouseout', { bubbles: true }));
  });
  assert.match(readout.textContent ?? '', /512 KiB \| Click bar to jump/i);
});

test('CurveProfileChart reserves dedicated h-4 readout row and Surface3DOverlayHud clears top-right toolbar buttons', async () => {
  const chart = await mountComponent(
    ReactMod.createElement(CurveProfileChart, {
      title: 'Target AFR Curve',
      values: [14.7, 13.8, 12.6, 11.9],
      baseValues: [14.7, 14.0, 12.8, 12.2],
      xLabels: [1000, 2000, 3000, 4000],
      xAxisName: 'RPM',
      unit: 'AFR',
      decimals: 1,
    })
  );
  mounts.push(chart);

  const curveReadout = chart.container.querySelector('[data-testid="curve-profile-readout"]');
  assert.ok(curveReadout, 'curve chart must render fixed-height readout row');
  assert.match(curveReadout.className, /\bh-4\b/);
  assert.match(curveReadout.className, /\btruncate\b/);

  const points = chart.container.querySelectorAll('circle');
  assert.equal(points.length, 4);

  const hud = await mountComponent(
    ReactMod.createElement(Surface3DOverlayHud, {
      activeCellCoord: { r: 1, c: 2 },
      activeCellValue: 25.5,
      activeDelta: 1.5,
      decimals: 1,
      unit: 'deg',
      xLabels: [10, 20, 30, 40],
      yLabels: [1000, 2000, 3000],
      readOnly: false,
      panMode: false,
      onTogglePanMode: () => {},
      vertexDragMode: false,
      onToggleVertexDragMode: () => {},
      activePreset: null,
      applyPreset: () => {},
      handleResetCamera: () => {},
      renderMode: 'smooth',
      setRenderMode: () => {},
      showCage: true,
      setShowCage: () => {},
      showGhost: false,
      setShowGhost: () => {},
      showColorScale: true,
      setShowColorScale: () => {},
      activePalette: 'thermal',
      setActivePalette: () => {},
      initialPalette: 'thermal',
      elevationMultiplier: 1,
      setElevationMultiplier: () => {},
      extremes: { min: 10, max: 40 },
      colorScaleGradient: 'linear-gradient(to right, #00f, #f00)',
      handleZoom: () => {},
    })
  );
  mounts.push(hud);

  const pill = hud.container.querySelector('[data-testid="surface3d-cell-pill"]');
  assert.ok(pill);
  assert.match(pill.className, /max-w-\[calc\(100%-156px\)\]/);

  const mapViewSrc = readFileSync('src/components/workspace/RomMemoryMapView.tsx', 'utf8');
  assert.doesNotMatch(mapViewSrc, /text-kiviDanger/);
  assert.match(mapViewSrc, /text-kiviRed/);
});

test('Wave 5: HeatmapDialogs uses viewport-fixed ARIA dialog and rejects non-finite percentage inputs', async () => {
  const { HeatmapDialogs } = await import('../../../components/editor/heatmap/HeatmapDialogs.tsx');
  let applied: number | null = null;
  const h = await mountComponent(
    ReactMod.createElement(HeatmapDialogs, {
      isPercentModalOpen: true,
      percentInput: 'abc',
      selectedCellCount: 4,
      onChangePercentInput: () => {},
      onApplyPercentage: (pct: number) => {
        applied = pct;
      },
      onClosePercentModal: () => {},
      isPasteSpecialOpen: false,
      pasteSpecialMode: 'add',
      pasteSpecialValue: '',
      onChangePasteSpecialMode: () => {},
      onChangePasteSpecialValue: () => {},
      onRunPasteSpecial: () => {},
      onClosePasteSpecial: () => {},
    })
  );
  mounts.push(h);

  const dialog = h.container.querySelector('[role="dialog"][aria-modal="true"]');
  assert.ok(dialog, 'HeatmapDialogs must expose accessible dialog ARIA attributes');
  assert.match(h.container.innerHTML, /fixed inset-0/);
  assert.ok(h.container.querySelector('[role="alert"]'), 'non-finite percent input must surface validation alert');

  const applyBtn = Array.from(h.container.querySelectorAll('button')).find((b) =>
    b.textContent?.includes('Apply')
  );
  assert.ok(applyBtn && (applyBtn as HTMLButtonElement).disabled, 'Apply must be disabled on invalid percent');
  (applyBtn as HTMLButtonElement).click();
  await flushAct();
  assert.strictEqual(applied, null);

  const appSrc = readFileSync('src/App.tsx', 'utf8');
  const floatWinSrc = readFileSync('src/components/layout/FloatingWindow.tsx', 'utf8');
  const viewportSrc = readFileSync('src/components/workspace/WorkspaceViewport.tsx', 'utf8');
  const hexdumpSrc = readFileSync('src/components/editor/HexdumpView.tsx', 'utf8');
  assert.match(appSrc, /\bh-dvh\b/);
  assert.match(floatWinSrc, /\bh-dvh\b/);
  assert.match(viewportSrc, /\bfillHeight\b/);
  assert.match(hexdumpSrc, /min-w-\[4\.5rem\]/);
});
