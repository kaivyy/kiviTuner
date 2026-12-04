/**
 * Smoothing & activeMatrix synchronization verification against the REAL
 * `useMapStore` and `computeSmoothingPreview` controller (replaces the earlier
 * simulated probe).
 */

import test from 'node:test';
import assert from 'node:assert/strict';
import type { MapDef } from '../../../types/kivi.ts';
import { useMapStore } from '../../../stores/useMapStore.ts';
import { computeSmoothingPreview } from '../../../components/editor/smoothingPreview.ts';
import { withMockTauriDesktop } from '../../../testUtils/tauriTestHelpers.ts';

const TEST_MAP: MapDef = {
  id: 'smooth_sync_map',
  name: 'Smooth Sync Map',
  category: 'Fuel',
  address: 0x10,
  rows: 2,
  cols: 2,
  dtype: 'u8',
  endian: 'little',
  scaling: { equation: 'X', unit: 'raw', decimals: 0 },
};

test('useMapStore.updateMatrix keeps activeMatrix synchronized with computeSmoothingPreview on success', async () => {
  useMapStore.getState().reset();
  let backendMatrix: number[][] = [
    [10, 20],
    [30, 40],
  ];

  await withMockTauriDesktop(
    async (cmd, args) => {
      if (cmd === 'update_map_matrix') {
        backendMatrix = (args.matrix as number[][]).map((row) => [...row]);
        return null;
      }
      if (cmd === 'get_undo_status') {
        return {
          can_undo: true,
          can_redo: false,
          undo_count: 1,
          redo_count: 0,
          last_label: 'Edit',
          revision: 2,
        };
      }
      if (cmd === 'extract_map_matrix_with_status') {
        return {
          matrix: backendMatrix,
          engineering_matrix: backendMatrix,
          raw_matrix: backendMatrix,
          failed_cells: [],
          conversion_error: null,
        };
      }
      if (cmd === 'analyze_map_smoothing') {
        return {
          original: backendMatrix,
          smoothed: backendMatrix,
          delta: [
            [0, 0],
            [0, 0],
          ],
          alpha: args.alpha,
          changed_cells: 0,
          max_abs_delta: 0,
          max_abs_curvature: 0.1,
        };
      }
      throw new Error(`Command ${cmd} not found`);
    },
    async () => {
      useMapStore.setState({
        romLoaded: true,
        activeDocId: 'rom-smooth',
        maps: [TEST_MAP],
        selectedMapId: TEST_MAP.id,
        activeMatrix: backendMatrix,
      });

      const edited = [
        [12, 24],
        [36, 48],
      ];
      await useMapStore.getState().updateMatrix(TEST_MAP, edited);
      assert.deepStrictEqual(useMapStore.getState().activeMatrix, edited);

      const preview = await computeSmoothingPreview(
        TEST_MAP.id,
        useMapStore.getState().activeMatrix,
        0.5
      );
      assert.strictEqual(preview.kind, 'ok');
      assert.deepStrictEqual(preview.report.original, edited);
    }
  );
  useMapStore.getState().reset();
});

test('desktop updateMatrix failure rolls back activeMatrix so preview never diverges from backend state', async () => {
  useMapStore.getState().reset();
  const baseline = [
    [10, 20],
    [30, 40],
  ];

  await withMockTauriDesktop(
    async (cmd, args) => {
      if (cmd === 'update_map_matrix') {
        throw new Error('Write protected region');
      }
      if (cmd === 'analyze_map_smoothing') {
        return {
          original: baseline,
          smoothed: baseline,
          delta: [
            [0, 0],
            [0, 0],
          ],
          alpha: args.alpha,
          changed_cells: 0,
          max_abs_delta: 0,
          max_abs_curvature: 0.05,
        };
      }
      throw new Error(`Command ${cmd} not found`);
    },
    async () => {
      useMapStore.setState({
        romLoaded: true,
        activeDocId: 'rom-rollback',
        maps: [TEST_MAP],
        selectedMapId: TEST_MAP.id,
        activeMatrix: baseline,
      });

      await assert.rejects(
        () =>
          useMapStore.getState().updateMatrix(TEST_MAP, [
            [99, 99],
            [99, 99],
          ]),
        /Write protected region/
      );

      assert.deepStrictEqual(useMapStore.getState().activeMatrix, baseline);
      const preview = await computeSmoothingPreview(
        TEST_MAP.id,
        useMapStore.getState().activeMatrix,
        0.5
      );
      assert.strictEqual(preview.kind, 'ok');
      assert.deepStrictEqual(preview.report.original, baseline);
    }
  );
  useMapStore.getState().reset();
});
