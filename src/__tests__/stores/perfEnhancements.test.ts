import { after, test } from 'node:test';
import assert from 'node:assert/strict';
import { decodeBinaryF64Matrix, decodeBinaryMatrixWithStatus } from '../../lib/bridge/romBridge.ts';
import {
  TelemetryRingBuffer,
  shouldTrimFrontendCachesOnIdle,
  useTelemetryStore,
} from '../../stores/useTelemetryStore.ts';
import { useMapStore } from '../../stores/useMapStore.ts';
import {
  buildFlatTreeIndex,
  buildTreeAncestorIndex,
  collectVisibleFlatRows,
  computeSidebarTreeModel,
  groupMapsByCategory,
} from '../../components/editor/mapTreeModel.ts';
import {
  CAMERA_PRESETS,
  calculateMatrixCenter,
  findClosestCell,
  findClosestCellFromProjected,
  projectMatrixVerticesFlat,
} from '../../lib/surface3d.ts';
import { flushMicrotasks, withMockTauriDesktop } from '../../testUtils/tauriTestHelpers.ts';
import {
  flushAct,
  mountComponent,
  registerTsxLoaderHooks,
  setupDomEnvironment,
} from '../../testUtils/reactDomHarness.ts';
import type { MapDef } from '../../types/kivi.ts';
import type { TelemetryFrame } from '../../types/telemetry.ts';

const cleanups: Array<() => Promise<void> | void> = [];

after(async () => {
  useMapStore.getState().reset();
  useTelemetryStore.getState().reset();
  while (cleanups.length > 0) {
    const fn = cleanups.pop()!;
    await fn();
  }
});

function makeTelemetryFrame(seq: number): TelemetryFrame {
  return {
    timestamp_ms: seq * 50,
    sequence: seq,
    is_simulated: true,
    rpm: 2000 + seq * 100,
    tps: 25 + seq,
    map_kpa: 100 + seq,
    ect_c: 88,
    iat_c: 30,
    battery_volts: 13.8,
    ignition_advance_deg: 18,
    injector_pulse_width_ms: 4.2,
    afr: 14.2,
    speed_kph: 60,
    gear: 3,
    status_flags: {
      check_engine_light: false,
      limp_mode: false,
      low_voltage: false,
      overheating: false,
      stale_sample: false,
      communication_fault: false,
    },
  };
}

function makeSampleMap(id = 'm1', category = 'Fuel', address = 0x100): MapDef {
  return {
    id,
    name: `Map ${id}`,
    category,
    address,
    rows: 2,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: 'raw', decimals: 1 },
    x_axis: {
      address: 0x40,
      length: 2,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
      values: [1000, 2000],
      source: 'internal_pure',
      provenance: 'rom_backed',
    },
  };
}

test('decodeBinaryF64Matrix handles 256x256 (65,536 cells) and rejects oversized payloads', () => {
  const rows = 256;
  const cols = 256;
  const cells = rows * cols;
  const buf = new Uint8Array(8 + cells * 8);
  const view = new DataView(buf.buffer);
  view.setUint32(0, rows, true);
  view.setUint32(4, cols, true);
  view.setFloat64(8, 12.5, true);
  view.setFloat64(8 + (cells - 1) * 8, 98.75, true);

  const decoded = decodeBinaryF64Matrix(buf.buffer);
  assert.ok(decoded !== null, '65,536-cell binary matrix must decode');
  assert.equal(decoded.length, 256);
  assert.equal(decoded[0].length, 256);
  assert.equal(decoded[0][0], 12.5);
  assert.equal(decoded[255][255], 98.75);

  const oversized = new Uint8Array(8 + (cells + 1) * 8);
  const oView = new DataView(oversized.buffer);
  oView.setUint32(0, 65_537, true);
  oView.setUint32(4, 1, true);
  assert.equal(decodeBinaryF64Matrix(oversized), null);
});

test('decodeBinaryMatrixWithStatus decodes KMS\\x01 planes including NaN failures and rejects bad magic', () => {
  const rows = 2;
  const cols = 2;
  const cells = rows * cols;
  const errBytes = new TextEncoder().encode('divide by zero at (0,1)');
  const buf = new Uint8Array(16 + cells * 16 + errBytes.length);
  const view = new DataView(buf.buffer);

  buf[0] = 0x4b; // 'K'
  buf[1] = 0x4d; // 'M'
  buf[2] = 0x53; // 'S'
  buf[3] = 0x01; // version 1
  view.setUint32(4, rows, true);
  view.setUint32(8, cols, true);
  view.setUint32(12, errBytes.length, true);

  const engValues = [10.5, Number.NaN, 30.25, 40.0];
  const rawValues = [105, 0, 302, 400];
  for (let i = 0; i < cells; i++) {
    view.setFloat64(16 + i * 8, engValues[i], true);
    view.setFloat64(16 + cells * 8 + i * 8, rawValues[i], true);
  }
  buf.set(errBytes, 16 + cells * 16);

  const decoded = decodeBinaryMatrixWithStatus(buf);
  assert.ok(decoded !== null);
  assert.deepEqual(decoded.matrix, [
    [10.5, 0],
    [30.25, 40.0],
  ]);
  assert.deepEqual(decoded.engineeringMatrix, [
    [10.5, null],
    [30.25, 40.0],
  ]);
  assert.deepEqual(decoded.rawMatrix, [
    [105, 0],
    [302, 400],
  ]);
  assert.deepEqual(decoded.failedCells, [[0, 1]]);
  assert.equal(decoded.conversionError, 'divide by zero at (0,1)');

  const badMagic = new Uint8Array(buf);
  badMagic[0] = 0x00;
  assert.equal(decodeBinaryMatrixWithStatus(badMagic), null);
});

test('axes_changed: false skips bridgeGetWorkspaceMaps on desktop patch commit while true triggers sync', async () => {
  useMapStore.getState().reset();
  const mapDef = makeSampleMap('m1', 'Fuel', 0x100);
  let reportAxesChanged = false;

  await withMockTauriDesktop(
    async (cmd) => {
      if (cmd === 'patch_map_cells') {
        return {
          hashes: { md5: 'm1', sha1: 's1', sha256: 'h1' },
          applied_cells: 1,
          changed_bytes: 1,
          undo: {
            can_undo: true,
            can_redo: false,
            undo_count: 1,
            redo_count: 0,
            last_label: 'Edit',
            revision: 2,
          },
          rom_revision: 2,
          axes_changed: reportAxesChanged,
        };
      }
      if (cmd === 'get_workspace_maps') {
        return [mapDef];
      }
      if (cmd === 'extract_map_matrix_with_status') {
        return {
          matrix: [
            [11, 2],
            [3, 4],
          ],
          engineering_matrix: [
            [11, 2],
            [3, 4],
          ],
          raw_matrix: [
            [11, 2],
            [3, 4],
          ],
          failed_cells: [],
          conversion_error: null,
        };
      }
      if (cmd === 'extract_map_raw_matrix') {
        return [
          [11, 2],
          [3, 4],
        ];
      }
      return null;
    },
    async (calls) => {
      useMapStore.setState({
        maps: [mapDef],
        selectedMapId: null,
        activeDocId: 'doc-1',
        romSize: 1024,
      });

      reportAxesChanged = false;
      await useMapStore.getState().patchActiveMapCells(mapDef, [{ row: 0, col: 0, value: 11 }]);
      await flushMicrotasks();
      assert.equal(
        calls.filter((c) => c.cmd === 'get_workspace_maps').length,
        0,
        'axes_changed: false must skip redundant get_workspace_maps IPC'
      );

      reportAxesChanged = true;
      await useMapStore.getState().patchActiveMapCells(mapDef, [{ row: 0, col: 1, value: 12 }]);
      await flushMicrotasks();
      assert.equal(
        calls.filter((c) => c.cmd === 'get_workspace_maps').length,
        1,
        'axes_changed: true must refresh workspace maps via IPC'
      );
    }
  );
});

test('TelemetryRingBuffer maintains circular chronological order and clear/snapshot state', () => {
  const ring = new TelemetryRingBuffer(3);
  assert.equal(ring.length, 0);
  assert.equal(ring.latest(), null);
  assert.deepEqual(ring.toArray(), []);

  ring.push(makeTelemetryFrame(1));
  ring.push(makeTelemetryFrame(2));
  ring.push(makeTelemetryFrame(3));
  ring.push(makeTelemetryFrame(4));
  ring.push(makeTelemetryFrame(5));

  assert.equal(ring.length, 3);
  assert.equal(ring.latest()?.sequence, 5);
  assert.deepEqual(
    ring.toArray().map((f) => f.sequence),
    [3, 4, 5]
  );

  ring.clear();
  assert.equal(ring.length, 0);
  assert.equal(ring.latest(), null);

  useTelemetryStore.getState().reset();
  const sampleHistory = [makeTelemetryFrame(7), makeTelemetryFrame(8)];
  useTelemetryStore.setState({ history: sampleHistory });
  assert.deepEqual(
    useTelemetryStore.getState().getHistorySnapshot().map((f) => f.sequence),
    [7, 8]
  );
});

test('FlatTreeIndex, collectVisibleFlatRows, and buildTreeAncestorIndex index sidebar hierarchically', () => {
  const maps: MapDef[] = [
    { ...makeSampleMap('m1', 'Fuel / Idle', 0x100), origin: 'definition' },
    { ...makeSampleMap('m2', 'Fuel / WOT', 0x200), origin: 'definition' },
    { ...makeSampleMap('m3', 'Ignition', 0x300), origin: 'definition' },
  ];
  const groups = groupMapsByCategory(maps);
  const model = computeSidebarTreeModel(groups, 'all', 'all', 'all', 0, 'm2');
  const index = buildFlatTreeIndex(model, new Set(['Fuel', 'Fuel/Idle', 'Fuel/WOT', 'Ignition']), new Set(), true);

  const m2RowIdx = index.mapIndexById.get('m2');
  assert.ok(m2RowIdx !== undefined);
  assert.equal(index.rows[m2RowIdx].kind, 'map');
  assert.equal(index.rowIndexByKey.get('map:m2'), m2RowIdx);

  const slice = collectVisibleFlatRows(index, 28, 56, 28, 1, true);
  assert.equal(slice.startIndex, 0);
  assert.equal(slice.endIndex, Math.min(index.rows.length, 4));
  assert.equal(slice.topOffset, 0);
  assert.equal(slice.totalHeight, index.rows.length * 28);

  const ancestors = buildTreeAncestorIndex(model.folderTree, model.sourceSections);
  assert.deepEqual(ancestors.ancestorsById.get('m2'), ['Fuel', 'Fuel/WOT']);
  assert.equal(ancestors.sourceById.get('m2'), 'definition');
});

test('findClosestCellFromProjected matches findClosestCell without re-projection drift', () => {
  const matrix = [
    [10, 20, 30, 40],
    [15, 25, 35, 45],
    [12, 22, 32, 42],
    [18, 28, 38, 48],
  ];
  const center = calculateMatrixCenter(matrix);
  const cam = { ...CAMERA_PRESETS.ISOMETRIC, scale: 28, panX: 12, panY: -4 };
  const projected = projectMatrixVerticesFlat(matrix, center, cam, 640, 380, 0.25);

  const sampleProbes = [
    { x: projected.x[2 * 4 + 1] + 2.5, y: projected.y[2 * 4 + 1] - 1.5 },
    { x: projected.x[3 * 4 + 3] - 3, y: projected.y[3 * 4 + 3] + 2 },
  ];

  for (const probe of sampleProbes) {
    const a = findClosestCell(probe.x, probe.y, matrix, center, cam, 640, 380, 0.25);
    const b = findClosestCellFromProjected(probe.x, probe.y, projected);
    assert.ok(a && b);
    assert.equal(b.r, a.r);
    assert.equal(b.c, a.c);
    assert.ok(Math.abs(b.distance - a.distance) < 1e-9);
  }
});

test('Surface3DView spring camera animation settles and stops scheduling requestAnimationFrame', async () => {
  const dom = setupDomEnvironment();
  registerTsxLoaderHooks();

  const scheduled = new Map<number, FrameRequestCallback>();
  let nextId = 1;
  let totalScheduled = 0;
  let fakeNow = 1000;

  const g = globalThis as unknown as {
    requestAnimationFrame: (cb: FrameRequestCallback) => number;
    cancelAnimationFrame: (id: number) => void;
    matchMedia: Window['matchMedia'];
  };
  const winObj = dom.window as unknown as {
    requestAnimationFrame: (cb: FrameRequestCallback) => number;
    cancelAnimationFrame: (id: number) => void;
    matchMedia: Window['matchMedia'];
    performance: { now: () => number };
  };
  const origGlobalRaf = g.requestAnimationFrame;
  const origGlobalCancel = g.cancelAnimationFrame;
  const origGlobalMatchMedia = g.matchMedia;
  const origWinRaf = winObj.requestAnimationFrame;
  const origWinCancel = winObj.cancelAnimationFrame;
  const origWinMatchMedia = winObj.matchMedia;
  const origPerfNow = performance.now;

  const mockMatchMedia = ((query: string) => ({
    matches: false,
    media: query,
    onchange: null,
    addListener() {},
    removeListener() {},
    addEventListener() {},
    removeEventListener() {},
    dispatchEvent() {
      return false;
    },
  })) as unknown as Window['matchMedia'];

  const mockRaf = (cb: FrameRequestCallback): number => {
    const id = nextId++;
    totalScheduled += 1;
    scheduled.set(id, cb);
    return id;
  };
  const mockCancel = (id: number): void => {
    scheduled.delete(id);
  };

  g.requestAnimationFrame = mockRaf;
  g.cancelAnimationFrame = mockCancel;
  g.matchMedia = mockMatchMedia;
  winObj.requestAnimationFrame = mockRaf;
  winObj.cancelAnimationFrame = mockCancel;
  winObj.matchMedia = mockMatchMedia;
  Object.defineProperty(performance, 'now', {
    configurable: true,
    value: () => fakeNow,
  });

  let mounted: Awaited<ReturnType<typeof mountComponent>> | null = null;
  try {
    const React = await import('react');
    const { Surface3DView } = await import('../../components/editor/Surface3DView.tsx');
    mounted = await mountComponent(
      React.createElement(Surface3DView, {
        title: 'Spring Test',
        tableId: 'spring_test_tbl',
        matrix: [
          [10, 20, 30, 40],
          [15, 25, 35, 45],
          [20, 30, 40, 50],
          [25, 35, 45, 55],
        ],
      })
    );

    const zoomInBtn = mounted.container.querySelector<HTMLButtonElement>('button[aria-label="Zoom In"]');
    const resetBtn = mounted.container.querySelector<HTMLButtonElement>(
      'button[aria-label="Reset Camera & Zoom"]'
    );
    assert.ok(zoomInBtn && resetBtn);

    await flushAct(async () => {
      zoomInBtn.click();
    });

    totalScheduled = 0;
    scheduled.clear();

    await flushAct(async () => {
      resetBtn.click();
    });

    const getScheduledSize = (): number => scheduled.size;
    assert.equal(getScheduledSize(), 1, 'spring animation must schedule initial frame');

    const timestamps = [1016, 1250, 3000];
    for (const ts of timestamps) {
      if (getScheduledSize() === 0) break;
      fakeNow = ts;
      const batch = Array.from(scheduled.entries());
      scheduled.clear();
      await flushAct(async () => {
        for (const [, cb] of batch) {
          cb(ts);
        }
      });
    }

    assert.equal(getScheduledSize(), 0, 'settled spring must stop scheduling requestAnimationFrame');
    assert.ok(totalScheduled >= 1 && totalScheduled <= timestamps.length + 1);
  } finally {
    if (mounted) {
      await mounted.unmount();
    }
    g.requestAnimationFrame = origGlobalRaf;
    g.cancelAnimationFrame = origGlobalCancel;
    g.matchMedia = origGlobalMatchMedia;
    winObj.requestAnimationFrame = origWinRaf;
    winObj.cancelAnimationFrame = origWinCancel;
    winObj.matchMedia = origWinMatchMedia;
    Object.defineProperty(performance, 'now', {
      configurable: true,
      value: origPerfNow,
    });
    await dom.teardown();
  }
});

test('shouldTrimFrontendCachesOnIdle permits cache eviction only when hidden and hardware/playback streams are idle', () => {
  assert.equal(
    shouldTrimFrontendCachesOnIdle(true, {
      connectionState: { state: 'Disconnected' },
      isRecording: false,
      isPlaybackActive: false,
    }),
    true
  );

  assert.equal(
    shouldTrimFrontendCachesOnIdle(false, {
      connectionState: { state: 'Disconnected' },
      isRecording: false,
      isPlaybackActive: false,
    }),
    false
  );

  assert.equal(
    shouldTrimFrontendCachesOnIdle(true, {
      connectionState: { state: 'Connecting', details: { attempt: 1 } },
      isRecording: false,
      isPlaybackActive: false,
    }),
    false
  );

  assert.equal(
    shouldTrimFrontendCachesOnIdle(true, {
      connectionState: { state: 'Disconnected' },
      isRecording: true,
      isPlaybackActive: false,
    }),
    false
  );

  assert.equal(
    shouldTrimFrontendCachesOnIdle(true, {
      connectionState: { state: 'Disconnected' },
      isRecording: false,
      isPlaybackActive: true,
    }),
    false
  );
});
