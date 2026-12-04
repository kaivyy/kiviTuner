import assert from 'node:assert/strict';
import { after, afterEach, before, beforeEach, test } from 'node:test';
import type { ReactNode } from 'react';
import {
  hasWildcardHexTokens,
  parseHexMaskedSearchQuery,
} from '../../components/editor/hexdumpModel.ts';
import {
  analyzeFlashSiliconGaps,
  parseJedecChipIdHex,
  sectorSizesFromFlashBlocks,
} from '../../components/toolkit/differentialPreviewModel.ts';
import { runReadLivePids } from '../../components/toolkit/flashController.ts';
import { bridgeMergePartialRead } from '../../lib/bridge/ecuToolsBridge.ts';
import { bridgeSearchRomMaskedPattern } from '../../lib/bridge/windowBridge.ts';
import { exportDefinitions } from '../../lib/exportHelpers.ts';
import {
  computeZHistogramUnified,
  zHistogramResultToState,
} from '../../lib/telemetryHistogram.ts';
import type { MapDef } from '../../types/kivi.ts';
import type { TelemetryFrame } from '../../types/telemetry.ts';
import {
  flushAct,
  mountComponent,
  registerTsxLoaderHooks,
  setupDomEnvironment,
  type DomEnvironmentHandle,
  type MountedComponentHandle,
} from '../../testUtils/reactDomHarness.ts';
import { installMockTauriIpc, type MockTauriIpcHandle } from '../../testUtils/tauriTestHelpers.ts';
import type { DifferentialFlashPreviewProps } from '../../components/toolkit/DifferentialFlashPreview.tsx';
import type { MapStoreState } from '../../stores/mapStoreState.ts';

let ReactMod: typeof import('react');
let DifferentialFlashPreview: React.FC<DifferentialFlashPreviewProps>;
let useMapStore: {
  <T>(selector: (state: MapStoreState) => T): T;
  getState: () => MapStoreState;
  setState: (partial: Partial<MapStoreState>) => void;
};

let dom: DomEnvironmentHandle | null = null;
let mockTauri: MockTauriIpcHandle | null = null;
const activeMounts: MountedComponentHandle[] = [];

before(async () => {
  dom = setupDomEnvironment();
  registerTsxLoaderHooks();
  ReactMod = await import('react');
  useMapStore = (await import('../../stores/useMapStore.ts')).useMapStore;
  DifferentialFlashPreview = (
    await import('../../components/toolkit/DifferentialFlashPreview.tsx')
  ).DifferentialFlashPreview;
});

beforeEach(() => {
  if (typeof document !== 'undefined') document.body.innerHTML = '';
  useMapStore.getState().reset();
});

afterEach(async () => {
  while (activeMounts.length > 0) {
    const h = activeMounts.pop();
    if (h) await h.unmount();
  }
  if (mockTauri) {
    mockTauri.restore();
    mockTauri = null;
  }
  if (typeof document !== 'undefined') document.body.innerHTML = '';
  useMapStore.getState().reset();
});

after(async () => {
  useMapStore.getState().reset();
  if (dom) {
    await dom.teardown();
    dom = null;
  }
});

async function mountTracked(el: ReactNode): Promise<MountedComponentHandle> {
  const h = await mountComponent(el);
  activeMounts.push(h);
  return h;
}

function makeTelemetryFrame(rpm: number, mapKpa: number, afr: number): TelemetryFrame {
  return {
    timestamp_ms: 1000,
    sequence: 1,
    is_simulated: false,
    rpm,
    tps: 20,
    map_kpa: mapKpa,
    ect_c: 85,
    iat_c: 25,
    battery_volts: 13.8,
    ignition_advance_deg: 15,
    injector_pulse_width_ms: 3,
    afr,
    speed_kph: 40,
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

test('Z-histogram unified evaluator calls Rust compute_z_histogram on desktop and surfaces real IPC errors', async () => {
  const seenCalls: Array<{ cmd: string; args: unknown }> = [];
  mockTauri = installMockTauriIpc((cmd, args) => {
    seenCalls.push({ cmd, args });
    if (cmd === 'compute_z_histogram') {
      return {
        row_axis: [1000, 2000],
        col_axis: [40, 80],
        cells: [{ row: 0, col: 0, hits: 2, min: 14.0, max: 14.6, mean: 14.3, delta: null }],
        total_samples: 2,
      };
    }
    return null;
  });

  const state = await computeZHistogramUnified({
    rowAxis: [1000, 2000],
    colAxis: [40, 80],
    frames: [makeTelemetryFrame(1500, 40, 14.0), makeTelemetryFrame(1400, 42, 14.6)],
    rowSelector: (f) => f.rpm,
    colSelector: (f) => f.map_kpa,
    channel: 'afr',
  });
  assert.strictEqual(seenCalls[0].cmd, 'compute_z_histogram');
  assert.strictEqual(state.totalSamples, 2);
  assert.strictEqual(state.maxHits, 2);
  assert.ok(Math.abs((state.grid[0][0]?.mean ?? 0) - 14.3) < 1e-6);

  const converted = zHistogramResultToState(
    {
      row_axis: [1000, 2000],
      col_axis: [40, 80],
      cells: [{ row: 1, col: 1, hits: 1, min: 12.5, max: 12.5, mean: 12.5, delta: null }],
      total_samples: 1,
    },
    2,
    2
  );
  assert.strictEqual(converted.grid[1][1]?.hits, 1);

  mockTauri.restore();
  mockTauri = installMockTauriIpc(() => {
    throw new Error('Backend compute_z_histogram error');
  });
  await assert.rejects(
    () =>
      computeZHistogramUnified({
        rowAxis: [1000, 2000],
        colAxis: [40, 80],
        frames: [makeTelemetryFrame(1500, 40, 14.0)],
        rowSelector: (f) => f.rpm,
        colSelector: (f) => f.map_kpa,
        channel: 'afr',
      }),
    /Backend compute_z_histogram error/
  );
});

test('Masked ?? hex search parses wildcards, rejects all-wildcard queries, and matches slices accurately', async () => {
  assert.strictEqual(hasWildcardHexTokens('DE ?? 10'), true);
  assert.strictEqual(hasWildcardHexTokens('DE AD 10'), false);
  assert.deepStrictEqual(parseHexMaskedSearchQuery('DE ?? 10 ?'), [0xde, null, 0x10, null]);
  assert.strictEqual(parseHexMaskedSearchQuery('?? ?'), null);

  const slice = new Uint8Array([0x00, 0xde, 0x77, 0x10, 0xff, 0xde, 0x99, 0x10]);
  const tokens = parseHexMaskedSearchQuery('DE ?? 10')!;
  const res = await bridgeSearchRomMaskedPattern('DE ?? 10', tokens, 0, 50, slice);
  assert.deepStrictEqual(res.offsets, [1, 5]);
  assert.strictEqual(res.truncated, false);
});

test('merge_partial_read_into_full_bin & exportDefinitions xml behave accurately without mutating active ROM', async () => {
  const base = new Uint8Array(32).fill(0xbb);
  const partial = new Uint8Array([0x12, 0x34, 0x56]);
  const merged = await bridgeMergePartialRead({
    useActiveRomAsBase: true,
    baseRom: base,
    targetRomSize: 32,
    physicalBaseAddress: 0x80000000,
    partialReadAddress: 0x80000008,
    partialData: partial,
  });
  assert.strictEqual(merged[0], 0xbb);
  assert.deepStrictEqual(Array.from(merged.slice(8, 11)), [0x12, 0x34, 0x56]);
  assert.strictEqual(base[8], 0xbb);

  await assert.rejects(
    () =>
      bridgeMergePartialRead({
        useActiveRomAsBase: false,
        targetRomSize: 32,
        physicalBaseAddress: 0x80001000,
        partialReadAddress: 0x80000000,
        partialData: partial,
      }),
    /below physical base/
  );

  const maps: MapDef[] = [
    {
      id: 'map_xml_1',
      name: 'Boost <Target> & "Max"',
      category: 'Boost & Load',
      address: 0x2000,
      rows: 4,
      cols: 4,
      dtype: 'u16',
      endian: 'little',
      scaling: { equation: 'X*0.1', unit: 'kPa', decimals: 1 },
    },
  ];
  const xmlOut = exportDefinitions(maps, 'xml', 0x10000);
  assert.ok(xmlOut.content.includes('&lt;Target&gt; &amp; &quot;Max&quot;'));
  assert.ok(!xmlOut.content.includes('<Target>'));
});

test('runReadLivePids routes multi-PID requests through diag_read_live_pids_batched cleanly', async () => {
  const called: string[] = [];
  mockTauri = installMockTauriIpc((cmd) => {
    called.push(cmd);
    return {
      tx_can_id: 0x7e0,
      readings: [],
      unsupported_pids: [],
    };
  });
  const outcome = await runReadLivePids(0x7e0, [0x0c, 0x0d]);
  assert.strictEqual(outcome.kind, 'ok');
  assert.deepStrictEqual(called, ['diag_read_live_pids_batched']);
});

test('DifferentialFlashPreview: surfaces AMD Am29F400BT 192KiB partition gap, Boot protection, and sector plan without HW TX', async () => {
  assert.strictEqual(parseJedecChipIdHex('0x00012258'), 0x00012258);
  const gapModel = analyzeFlashSiliconGaps({
    jedec_id: 0x00012258,
    model_name: 'AMD Am29F400BT 512KiB Top-Boot',
    total_size_bytes: 524288,
    boot_block_count: 1,
    write_safe_block_count: 6,
    blocks: [
      { start_address: 0x00000, length: 0x10000, block_type: 'OperatingSystem', write_safe: true },
      { start_address: 0x10000, length: 0x10000, block_type: 'OperatingSystem', write_safe: true },
      { start_address: 0x20000, length: 0x10000, block_type: 'OperatingSystem', write_safe: true },
      { start_address: 0x30000, length: 0x10000, block_type: 'Calibration', write_safe: true },
      { start_address: 0x70000, length: 0x08000, block_type: 'Parameter', write_safe: true },
      { start_address: 0x78000, length: 0x04000, block_type: 'Parameter', write_safe: true },
      { start_address: 0x7c000, length: 0x04000, block_type: 'Boot', write_safe: false },
    ],
  });
  assert.strictEqual(gapModel.hasPartitionGap, true);
  assert.strictEqual(gapModel.gaps[0].gapStart, 0x40000);
  assert.strictEqual(gapModel.gaps[0].gapEnd, 0x70000);
  assert.strictEqual(sectorSizesFromFlashBlocks([]).length, 0);

  const baseRom = new Uint8Array(524288).fill(0x11);
  const tunedRom = new Uint8Array(baseRom);
  tunedRom[0x30100] = 0x99;

  await useMapStore.getState().loadRomBuffer(baseRom, undefined, { label: 'stock.bin' });

  const mount = await mountTracked(
    ReactMod.createElement(DifferentialFlashPreview, {
      baseRom,
      tunedRom,
      tunedLabel: 'stage1.bin',
      defaultOpen: true,
    })
  );

  // Switch chip preset to AMD Am29F400BT and trigger lookup
  const chipInput = mount.container.querySelector('[data-testid="input-jedec-chip-id"]') as HTMLInputElement;
  const lookupBtn = mount.container.querySelector('[data-testid="btn-lookup-silicon"]') as HTMLButtonElement;
  await flushAct(async () => {
    chipInput.value = '0x00012258';
    const ev = new window.Event('input', { bubbles: true });
    Object.defineProperty(ev, 'target', { value: chipInput });
    chipInput.dispatchEvent(ev);
  });
  // Click preset directly instead of raw synthetic DOM value quirk by setting preset select
  const presetSel = mount.container.querySelector('[data-testid="select-silicon-preset"]') as HTMLSelectElement;
  await flushAct(async () => {
    presetSel.value = '0x00012258';
    presetSel.dispatchEvent(new window.Event('change', { bubbles: true }));
  });
  assert.ok(lookupBtn);
  assert.ok(
    mount.container
      .querySelector('[data-testid="silicon-partition-gap-warning"]')
      ?.textContent?.includes('0x40000..0x70000')
  );
  assert.ok(mount.container.textContent?.includes('Boot Protected'));

  const planBtn = mount.container.querySelector('[data-testid="btn-run-diff-plan"]') as HTMLButtonElement;
  await flushAct(async () => {
    planBtn.click();
  });

  const planSummary = mount.container.querySelector('[data-testid="diff-plan-summary"]');
  assert.ok(planSummary?.textContent?.includes('Modified Sectors: 1'));
  assert.ok(planSummary?.textContent?.includes('65,536'));
});
