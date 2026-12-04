import test from 'node:test';
import assert from 'node:assert/strict';
import {
  bridgeDescribeFlashTarget,
  bridgeGetRomBaseAddress,
  bridgePlanDifferentialFlash,
  bridgeSetRomBaseAddress,
  bridgeVerifyRomAgainstReference,
  isMissingTauriHandlerError,
} from '../../lib/bridge/romBridge.ts';
import {
  bridgeCompareRomBinaries,
  bridgeConvertDiffToMap,
  bridgeScanRomHeuristics,
} from '../../lib/bridge/diffScanBridge.ts';
import {
  bridgeGetRomDeltaLedger,
  bridgeGetWaveformBuckets,
  bridgeReadOriginalRomWindow,
  bridgeReadRomWindow,
  bridgeSearchRomPattern,
} from '../../lib/bridge/windowBridge.ts';
import { bridgeInterpolateMapRegion } from '../../lib/workbenchBridge.ts';
import type { DiffRegion } from '../../types/kivi.ts';

function installMockTauriInternals(
  handler: (cmd: string, args: Record<string, unknown>) => unknown
): () => void {
  const g = globalThis as unknown as {
    window?: Record<string, unknown>;
    isTauri?: boolean;
  };
  const prevWindow = g.window;
  const prevIsTauri = g.isTauri;
  g.isTauri = true;
  g.window = {
    ...(prevWindow ?? {}),
    isTauri: true,
    __TAURI_INTERNALS__: {
      invoke: (cmd: string, args: Record<string, unknown> = {}) =>
        Promise.resolve(handler(cmd, args)),
      transformCallback: () => 0,
      unregisterCallback: () => undefined,
      convertFileSrc: (s: string) => s,
    },
  };
  return () => {
    if (prevWindow === undefined) delete g.window;
    else g.window = prevWindow;
    if (prevIsTauri === undefined) delete g.isTauri;
    else g.isTauri = prevIsTauri;
  };
}

test('isMissingTauriHandlerError distinguishes missing IPC handlers from domain not-found errors', () => {
  assert.strictEqual(isMissingTauriHandlerError(new Error('Command extract_map_matrix not found')), true);
  assert.strictEqual(isMissingTauriHandlerError('unknown command verify_rom_against_reference'), true);
  assert.strictEqual(isMissingTauriHandlerError('unhandled command foo'), true);
  assert.strictEqual(isMissingTauriHandlerError(new Error('Map main_fuel not found')), false);
  assert.strictEqual(isMissingTauriHandlerError(new Error('ROM document not found')), false);
  assert.strictEqual(isMissingTauriHandlerError(new Error('Database lock poisoned')), false);
});

test('ARCH-F04: all 14 desktop bridges propagate real backend errors without silent JS fallback', async () => {
  const rom = new Uint8Array(64).fill(0x11);
  const region: DiffRegion = {
    id: 'diff_1',
    start_addr: 0,
    end_addr: 16,
    byte_len: 16,
    changed_byte_count: 16,
    max_abs_delta: 1,
    mean_delta: 1,
    inferred_dtype: 'u8',
    inferred_endian: 'little',
    classification: { type: 'Axis1D', data: { length: 16 } },
  };
  const matrix = [
    [10, 20, 30],
    [40, 50, 60],
  ];

  const cleanup = installMockTauriInternals((cmd) => {
    throw new Error(`Backend authority error for ${cmd}: target not found`);
  });

  try {
    await assert.rejects(() => bridgeVerifyRomAgainstReference(rom, rom, 8), /Backend authority error/);
    await assert.rejects(() => bridgePlanDifferentialFlash(rom, rom, [32, 32]), /Backend authority error/);
    await assert.rejects(() => bridgeDescribeFlashTarget(0x00894471), /Backend authority error/);
    await assert.rejects(() => bridgeGetRomBaseAddress(), /Backend authority error/);
    await assert.rejects(() => bridgeSetRomBaseAddress(0x10000), /Backend authority error/);
    await assert.rejects(() => bridgeCompareRomBinaries(rom, rom, 4), /Backend authority error/);
    await assert.rejects(() => bridgeScanRomHeuristics(rom, 70), /Backend authority error/);
    await assert.rejects(() => bridgeConvertDiffToMap(region), /Backend authority error/);
    await assert.rejects(() => bridgeReadRomWindow(0, 16, rom), /Backend authority error/);
    await assert.rejects(() => bridgeReadOriginalRomWindow(0, 16, rom), /Backend authority error/);
    await assert.rejects(() => bridgeGetRomDeltaLedger(12, rom, rom), /Backend authority error/);
    await assert.rejects(() => bridgeGetWaveformBuckets(0, 64, 16, rom), /Backend authority error/);
    await assert.rejects(() => bridgeSearchRomPattern(new Uint8Array([0x11]), 0, 10, rom), /Backend authority error/);
    await assert.rejects(
      () =>
        bridgeInterpolateMapRegion(
          matrix,
          { row_start: 0, row_end: 1, col_start: 0, col_end: 2 },
          { mode: 'Linear', axes: 'AllFourSides', allow_extrapolation: true, fallback_all_sides: true }
        ),
      /Backend authority error/
    );
  } finally {
    cleanup();
  }
});

test('ARCH-F04: bridgeGetRomDeltaLedger enforces Rust IPC on desktop even when fallback buffers exist', async () => {
  const romA = new Uint8Array(32).fill(0x11);
  const romB = new Uint8Array(32).fill(0x11);
  let calledCmd = '';

  const cleanup = installMockTauriInternals((cmd) => {
    calledCmd = cmd;
    return {
      total_changed_bytes: 2,
      total_cluster_count: 1,
      clusters: [{ start: 4, end: 6, changed_bytes: 2, first_old: 1, first_new: 2 }],
      truncated: false,
    };
  });

  try {
    const ledger = await bridgeGetRomDeltaLedger(12, romA, romB);
    assert.strictEqual(calledCmd, 'get_rom_delta_ledger');
    assert.strictEqual(ledger.totalChangedBytes, 2);
    assert.strictEqual(ledger.clusters[0].start, 4);
  } finally {
    cleanup();
  }
});

test('ARCH-F04: explicit missing-handler mock triggers identical local parity fallback', async () => {
  const base = new Uint8Array(64).fill(0x10);
  const target = new Uint8Array(64).fill(0x10);
  target[10] = 0x22;

  const cleanup = installMockTauriInternals((cmd) => {
    throw new Error(`Command ${cmd} not found`);
  });

  try {
    const regions = await bridgeCompareRomBinaries(base, target, 4);
    assert.strictEqual(regions.length, 1);
    assert.strictEqual(regions[0].start_addr, 10);
    const plan = await bridgePlanDifferentialFlash(target, base, [32, 32]);
    assert.ok(plan && plan.modified_sector_count === 1);
  } finally {
    cleanup();
  }
});
