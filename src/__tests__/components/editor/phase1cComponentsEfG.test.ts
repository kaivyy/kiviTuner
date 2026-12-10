// Phase 1C component integration tests — components E–G.
//
// Split out of `phase1cComponents.test.ts` to keep each file inside the project
// line budget. Shared harness lives in `phase1cComponentsHarness.ts`; components
// A–D live in `phase1cComponents.test.ts`.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  assertElementAbsent,
  flushAct,
  flushMicrotasks,
  installMockTauriIpc,
  type MountedComponentHandle,
} from '../../../testUtils/reactDomHarness.ts';
import { computeHashesLocal } from '../../../lib/bridge/windowBridge.ts';
import { resolveEffectiveMapAxes } from '../../../lib/matrixRom.ts';
import { hydrateMapsAxesFromRom } from '../../../lib/xdf/xdfHydrate.ts';
import type { MapDef } from '../../../types/kivi.ts';
import type { HeatmapTableProps } from '../../../components/editor/HeatmapTable.tsx';
import type { ReactNode } from 'react';
import {
  HeatmapTable,
  HeatmapToolbar,
  MultiRomCompareModal,
  ReactMod,
  ScalarFlagEditor,
  Surface3DView,
  WorkspaceTabContent,
  activeMounts,
  buildMapStoreProps,
  makeAsymmetricFixtures,
  mountComponent,
  selectAndExtract,
  setControlValue,
  useMapMatrixHook,
  useMapStore,
} from './phase1cComponentsHarness.ts';

async function mountTracked(element: ReactNode): Promise<MountedComponentHandle> {
  const handle = await mountComponent(element);
  activeMounts.push(handle);
  return handle;
}

test('Component E: mounted HeatmapAnalysisBar enables valid interpolation and blocks invalid axes with zero Tauri IPC requests', async () => {
  const { rom, map3x4 } = makeAsymmetricFixtures();
  const [hydratedValid] = hydrateMapsAxesFromRom([map3x4], rom);
  const matrix = [
    [10, 20, 30, 40],
    [50, 60, 70, 80],
    [90, 100, 110, 120],
  ];

  // Valid strictly ascending 3x4 axes -> Query enabled and computes exact interpolated value
  const validAxes = resolveEffectiveMapAxes(hydratedValid);
  const mount = await mountTracked(
    ReactMod.createElement(HeatmapTable, {
      title: hydratedValid.name,
      tableId: hydratedValid.id,
      matrix,
      romSize: rom.length,
      xLabels: validAxes.xLabels,
      yLabels: validAxes.yLabels,
      xAxisDef: hydratedValid.x_axis ?? null,
      yAxisDef: hydratedValid.y_axis ?? null,
      interpolationAxes: validAxes.interpolationAxes,
      onChangeMatrix: () => {},
    })
  );

  const interpToggle = Array.from(mount.container.querySelectorAll('button')).find((b) =>
    b.textContent?.includes('Interpolate')
  )!;
  await flushAct(() => {
    interpToggle.click();
  });
  const xInput = mount.container.querySelector('input[aria-label="Interpolation X"]') as HTMLInputElement;
  const yInput = mount.container.querySelector('input[aria-label="Interpolation Y"]') as HTMLInputElement;
  await flushAct(() => {
    setControlValue(xInput, '250');
    setControlValue(yInput, '15');
  });
  const queryBtn = mount.container.querySelector('[data-testid="analysis-query-btn"]') as HTMLButtonElement;
  const unsupportedBefore = mount.container.querySelector('[data-testid="analysis-interp-unsupported"]')?.textContent;
  assert.strictEqual(
    queryBtn.disabled,
    false,
    `Query button remained disabled (x=${xInput.value}, y=${yInput.value}, unsupported=${unsupportedBefore ?? 'none'})`
  );
  await flushAct(async () => {
    queryBtn.click();
    await flushMicrotasks();
  });
  const outEl = mount.container.querySelector('[data-testid="analysis-interp-output"]');
  assert.match(outEl?.textContent ?? '', /45\.0/);

  // Invalid axis states under active mocked desktop Tauri bridge -> 0 interpolate_map_at IPC calls
  const tauriSpy = installMockTauriIpc(async () => {
    throw new Error('Backend must not be called for unsupported interpolation');
  });
  try {
    const invalidVariants: Array<{ name: string; map: MapDef; convErr?: string | null }> = [
      {
        name: 'decreasing',
        map: { ...hydratedValid, x_axis: { ...hydratedValid.x_axis!, provenance: 'fixed', values: [400, 300, 200, 100] } },
      },
      {
        name: 'repeated',
        map: { ...hydratedValid, x_axis: { ...hydratedValid.x_axis!, provenance: 'fixed', values: [100, 200, 200, 400] } },
      },
      {
        name: 'constant',
        map: { ...hydratedValid, y_axis: { ...hydratedValid.y_axis!, provenance: 'fixed', values: [20, 20, 20] } },
      },
      {
        name: 'non_monotonic',
        map: { ...hydratedValid, x_axis: { ...hydratedValid.x_axis!, provenance: 'fixed', values: [100, 300, 200, 400] } },
      },
      {
        name: 'missing',
        map: { ...hydratedValid, y_axis: null },
      },
      {
        name: 'virtual',
        map: { ...hydratedValid, y_axis: { ...hydratedValid.y_axis!, provenance: 'virtual', values: [], state_reason: 'virtual index axis' } },
      },
      {
        name: 'conversion_failed',
        map: hydratedValid,
        convErr: 'Cell (0,0): Division by zero',
      },
    ];

    for (const v of invalidVariants) {
      const eff = resolveEffectiveMapAxes(v.map);
      await mount.rerender(
        ReactMod.createElement(HeatmapTable, {
          title: v.map.name,
          tableId: v.map.id,
          matrix,
          romSize: rom.length,
          xLabels: eff.xLabels,
          yLabels: eff.yLabels,
          xAxisDef: v.map.x_axis ?? null,
          yAxisDef: v.map.y_axis ?? null,
          interpolationAxes: eff.interpolationAxes,
          conversionError: v.convErr ?? null,
          onChangeMatrix: () => {},
        })
      );
      const qBtn = mount.container.querySelector('[data-testid="analysis-query-btn"]') as HTMLButtonElement;
      assert.strictEqual(qBtn.disabled, true, `${v.name} query button must be disabled`);
      const unsupported = mount.container.querySelector('[data-testid="analysis-interp-unsupported"]');
      assert.ok(unsupported?.textContent && unsupported.textContent.length > 0, `${v.name} diagnostic must render`);
      qBtn.click();
    }

    assert.strictEqual(
      tauriSpy.calls.filter((c) => c.cmd === 'interpolate_map_at').length,
      0,
      'Zero Tauri interpolate_map_at calls permitted on unsupported physical axes'
    );
  } finally {
    tauriSpy.restore();
  }
});

test('Component F: undo and redo synchronize mounted HeatmapTable & Surface3DView across Browser mode and mocked Desktop Tauri IPC mode', async () => {
  const { rom, map3x4 } = makeAsymmetricFixtures();

  const SharedDualViews: React.FC = () => {
    const maps = useMapStore((s) => s.maps);
    const activeMatrix = useMapStore((s) => s.activeMatrix);
    const engineeringMatrix = useMapStore((s) => s.engineeringMatrix);
    const rawMatrix = useMapStore((s) => s.rawMatrix);
    const selected = maps[0];
    if (!selected || !activeMatrix) return null;
    return ReactMod.createElement(
      'div',
      null,
      ReactMod.createElement(HeatmapTable, {
        title: selected.name,
        tableId: selected.id,
        matrix: activeMatrix,
        engineeringMatrix,
        rawMatrix: rawMatrix ?? undefined,
        decimals: 0,
        selectedRange: { minR: 0, maxR: 0, minC: 1, maxC: 1 },
        onChangeMatrix: (next) => useMapStore.getState().updateMatrix(selected, next),
        onPatchCells: (edits, label) =>
          useMapStore.getState().patchActiveMapCells(selected, edits, label),
      }),
      ReactMod.createElement(Surface3DView, {
        title: selected.name,
        tableId: selected.id,
        matrix: activeMatrix,
        engineeringMatrix,
        decimals: 0,
        selectedRange: { minR: 0, maxR: 0, minC: 1, maxC: 1 },
      })
    );
  };

  // F.1: Browser mode
  await useMapStore.getState().loadRomBuffer(rom, undefined, { label: 'undo_browser.bin' });
  await useMapStore.getState().setMaps([map3x4]);
  await selectAndExtract('asym_3x4');

  const browserMount = await mountTracked(ReactMod.createElement(SharedDualViews));
  assert.strictEqual(browserMount.container.querySelectorAll('tbody tr')[0].querySelectorAll('td')[1].textContent?.trim(), '2');

  await flushAct(async () => {
    await useMapStore.getState().patchActiveMapCells(useMapStore.getState().maps[0], [{ row: 0, col: 1, value: 99 }]);
  });
  assert.strictEqual(browserMount.container.querySelectorAll('tbody tr')[0].querySelectorAll('td')[1].textContent?.trim(), '99');
  assert.ok(browserMount.container.querySelector('[data-testid="surface3d-cell-pill"]')?.textContent?.includes('99'));

  await flushAct(async () => {
    await useMapStore.getState().undoEdit();
  });
  assert.strictEqual(browserMount.container.querySelectorAll('tbody tr')[0].querySelectorAll('td')[1].textContent?.trim(), '2');
  assert.ok(browserMount.container.querySelector('[data-testid="surface3d-cell-pill"]')?.textContent?.includes('2'));

  await flushAct(async () => {
    await useMapStore.getState().redoEdit();
  });
  assert.strictEqual(browserMount.container.querySelectorAll('tbody tr')[0].querySelectorAll('td')[1].textContent?.trim(), '99');
  assert.ok(browserMount.container.querySelector('[data-testid="surface3d-cell-pill"]')?.textContent?.includes('99'));
  await browserMount.unmount();
  activeMounts.pop();

  // F.2: Desktop mode via mocked Tauri IPC
  useMapStore.getState().reset();
  const ipcRom = new Uint8Array(rom);
  const ipcUndo: Array<{ off: number; prev: number; next: number }> = [];
  let undoIdx = 0;

  const extractIpcMatrix = (m: MapDef): number[][] =>
    Array.from({ length: m.rows }, (_, r) =>
      Array.from({ length: m.cols }, (_, c) => ipcRom[m.address + r * m.cols + c])
    );

  let ipcRev = 1;
  const makeUndo = (lastLabel: string | null) => ({
    can_undo: undoIdx > 0,
    can_redo: undoIdx < ipcUndo.length,
    undo_count: undoIdx,
    redo_count: ipcUndo.length - undoIdx,
    last_label: lastLabel,
    revision: ipcRev,
  });
  const makeSummary = (lastLabel: string | null) => {
    const h = computeHashesLocal(ipcRom);
    const u = makeUndo(lastLabel);
    return {
      active_doc_id: 'ipc_doc',
      loaded: true,
      size: ipcRom.length,
      hashes: h,
      base_address: 0,
      map_count: 1,
      undo: u,
      workspace_revision: ipcRev,
      rom_revision: ipcRev,
      maps_revision: 1,
      documents: [
        {
          id: 'ipc_doc',
          label: 'desktop.bin',
          file_path: null,
          loaded: true,
          size: ipcRom.length,
          sha256: h.sha256,
          md5: h.md5,
          base_address: 0,
          map_count: 1,
          undo: u,
          is_active: true,
        },
      ],
    };
  };

  const tauriMock = installMockTauriIpc((cmd, args) => {
    switch (cmd) {
      case 'load_bin_raw':
        return computeHashesLocal(ipcRom);
      case 'get_rom_session_summary':
        return makeSummary(null);
      case 'hydrate_workspace_axes':
        return hydrateMapsAxesFromRom(args.maps as MapDef[], ipcRom);
      case 'sync_workspace_maps':
        return (args.maps as MapDef[]).length;
      case 'extract_map_matrix_with_status': {
        const m = args.mapDef as MapDef;
        const mat = extractIpcMatrix(m);
        return {
          matrix: mat,
          engineering_matrix: mat,
          raw_matrix: mat,
          failed_cells: [],
          conversion_error: null,
        };
      }
      case 'extract_map_raw_matrix':
      case 'extract_original_map_matrix':
        return extractIpcMatrix(args.mapDef as MapDef);
      case 'patch_map_cells': {
        const m = args.mapDef as MapDef;
        const edits = args.edits as Array<{ row: number; col: number; value: number }>;
        for (const ed of edits) {
          const off = m.address + ed.row * m.cols + ed.col;
          const prev = ipcRom[off];
          const next = Math.round(ed.value);
          ipcRom[off] = next;
          ipcUndo.splice(undoIdx);
          ipcUndo.push({ off, prev, next });
          undoIdx += 1;
        }
        ipcRev += 1;
        return {
          hashes: computeHashesLocal(ipcRom),
          applied_cells: edits.length,
          changed_bytes: edits.length,
          undo: makeUndo('edit'),
        };
      }
      case 'undo_rom_edit': {
        let changedOff = 0;
        if (undoIdx > 0) {
          undoIdx -= 1;
          const e = ipcUndo[undoIdx];
          changedOff = e.off;
          ipcRom[e.off] = e.prev;
        }
        ipcRev += 1;
        return {
          applied: true,
          description: 'edit',
          changed_offsets: [changedOff],
          hashes: computeHashesLocal(ipcRom),
          undo: makeUndo(null),
        };
      }
      case 'redo_rom_edit': {
        let changedOff = 0;
        if (undoIdx < ipcUndo.length) {
          const e = ipcUndo[undoIdx];
          changedOff = e.off;
          ipcRom[e.off] = e.next;
          undoIdx += 1;
        }
        ipcRev += 1;
        return {
          applied: true,
          description: 'edit',
          changed_offsets: [changedOff],
          hashes: computeHashesLocal(ipcRom),
          undo: makeUndo('edit'),
        };
      }
      case 'get_undo_status':
        return makeUndo(null);
      case 'get_memory_map':
        return { regions: [], overlaps: [] };
      case 'verify_checksum_keihin':
        return false;
      case 'get_rom_delta_ledger':
        return { total_changed_bytes: 0, total_cluster_count: 0, clusters: [], truncated: false };
      default:
        return null;
    }
  });

  try {
    await useMapStore.getState().loadRomBuffer(rom, undefined, { label: 'desktop.bin' });
    await useMapStore.getState().setMaps([map3x4]);
    await selectAndExtract('asym_3x4');

    const dskMount = await mountTracked(ReactMod.createElement(SharedDualViews));
    assert.strictEqual(dskMount.container.querySelectorAll('tbody tr')[0].querySelectorAll('td')[1].textContent?.trim(), '2');

    await flushAct(async () => {
      await useMapStore.getState().patchActiveMapCells(useMapStore.getState().maps[0], [{ row: 0, col: 1, value: 88 }]);
    });
    assert.strictEqual(dskMount.container.querySelectorAll('tbody tr')[0].querySelectorAll('td')[1].textContent?.trim(), '88');
    assert.ok(dskMount.container.querySelector('[data-testid="surface3d-cell-pill"]')?.textContent?.includes('88'));

    await flushAct(async () => {
      await useMapStore.getState().undoEdit();
    });
    assert.strictEqual(dskMount.container.querySelectorAll('tbody tr')[0].querySelectorAll('td')[1].textContent?.trim(), '2');
    assert.ok(dskMount.container.querySelector('[data-testid="surface3d-cell-pill"]')?.textContent?.includes('2'));

    await flushAct(async () => {
      await useMapStore.getState().redoEdit();
    });
    assert.strictEqual(dskMount.container.querySelectorAll('tbody tr')[0].querySelectorAll('td')[1].textContent?.trim(), '88');
    assert.ok(dskMount.container.querySelector('[data-testid="surface3d-cell-pill"]')?.textContent?.includes('88'));

    const invoked = tauriMock.calls.map((c) => c.cmd);
    assert.ok(invoked.includes('load_bin_raw'));
    assert.ok(invoked.includes('patch_map_cells'));
    assert.ok(invoked.includes('undo_rom_edit'));
    assert.ok(invoked.includes('redo_rom_edit'));
  } finally {
    tauriMock.restore();
  }
});

test('Component G: split-pane WorkspaceTabContent + useMapMatrix stays mounted cleanly across edits to another map without flashing empty loading state', async () => {
  const rom = new Uint8Array(256);
  rom.set([10, 11, 12, 13], 0x20);
  rom.set([50, 51, 52, 53], 0x60);

  const mapA: MapDef = {
    id: 'map_a',
    name: 'Primary A',
    category: 'Fuel',
    address: 0x20,
    rows: 2,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: 'mg', decimals: 1 },
  };
  const mapB: MapDef = {
    id: 'map_b',
    name: 'Split Pane B',
    category: 'Ignition',
    address: 0x60,
    rows: 2,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: 'deg', decimals: 1 },
  };

  await useMapStore.getState().loadRomBuffer(rom, undefined, { label: 'split_pane.bin' });
  await useMapStore.getState().setMaps([mapA, mapB]);
  await selectAndExtract('map_a');

  const paneMount = await mountTracked(
    ReactMod.createElement(WorkspaceTabContent, {
      tab: { id: 'tab_b', kind: 'map-table', title: mapB.name, mapId: mapB.id, pinned: false },
      mapDef: mapB,
    })
  );
  await flushAct(async () => {
    await flushMicrotasks();
  });

  const initialTableEl = paneMount.container.querySelector('table');
  assert.ok(initialTableEl, 'Split pane Map B table should be mounted');
  assert.strictEqual(initialTableEl.querySelector('tbody tr td')?.textContent?.trim(), '50.0');

  // Observe every state change during primary map A edit: sibling pane B must NEVER flash "Extracting map data..." or unmount its <table>.
  let flashedLoading = false;
  let tableDetached = false;
  const unsub = useMapStore.subscribe(() => {
    if (paneMount.container.textContent?.includes('Extracting map data...')) {
      flashedLoading = true;
    }
    if (paneMount.container.querySelector('table') !== initialTableEl) {
      tableDetached = true;
    }
  });

  try {
    await flushAct(async () => {
      await useMapStore.getState().patchActiveMapCells(mapA, [{ row: 0, col: 0, value: 99 }], 'Edit A');
      await flushMicrotasks();
    });
    assert.strictEqual(flashedLoading, false, 'Split pane must not flash empty loading state on sibling edit');
    assert.strictEqual(tableDetached, false, 'Split pane table DOM node must remain mounted across sibling edit');

    // Editing sibling Map B itself updates Map B cells in-place cleanly without unmounting.
    await flushAct(async () => {
      await useMapStore.getState().patchActiveMapCells(mapB, [{ row: 0, col: 0, value: 77 }], 'Edit B');
      await flushMicrotasks();
    });
    assert.strictEqual(
      paneMount.container.querySelector('tbody tr td')?.textContent?.trim(),
      '77.0'
    );
  } finally {
    unsub();
  }
});

test('Phase 1C.7 UI Consistency: HeatmapToolbar tableId badge isolation, table-switch resets, conversionError shortcuts, rejected write errors, unverified notice, and MultiRomCompareModal OOB label scrubbing', async () => {
  // 1. HeatmapToolbar honors `tableId` over store `selectedMapId`.
  await flushAct(async () => {
    useMapStore.setState({
      selectedMapId: 'map_verified',
      verificationVerdict: {
        match_level: 'warning',
        tables_total: 2,
        tables_in_rom: 2,
        tables_varying: 1,
        tables_smooth: 1,
        tables_flat_constant: 0,
        tables_flat_erasure: 0,
        tables_noisy: 0,
        tables_axis_invalid: 0,
        tables_out_of_range: 1,
        axes_checked: 2,
        axes_valid: 1,
        smooth_fraction: 0.5,
        axis_valid_fraction: 0.5,
        confidence_score: 0.5,
        conclusive: true,
        summary: 'Mixed',
        per_table: [
          {
            id: 'map_verified',
            name: 'Verified Map',
            address: 0x20,
            rows: 2,
            cols: 2,
            status: 'smooth',
            roughness: 0.1,
            axes_checked: 2,
            axes_valid: 2,
            reason: 'Smooth calibration',
          },
          {
            id: 'map_bad_offset',
            name: 'Bad Offset Map',
            address: 0x40,
            rows: 2,
            cols: 2,
            status: 'out_of_range',
            roughness: null,
            axes_checked: 0,
            axes_valid: 0,
            reason: 'Offset looks misaligned',
          },
        ],
      },
    });
  });
  const toolbarMount = await mountTracked(
    ReactMod.createElement(HeatmapToolbar, {
      title: 'Bad Offset Map',
      tableId: 'map_bad_offset',
      unit: 'deg',
      numRows: 2,
      numCols: 2,
      stepSize: 1,
      displayMode: 'engineering',
      palette: 'classic',
      onStepAdjust: () => {},
      onInterpolate2D: () => {},
      onInterpolateHorizontal: () => {},
      onInterpolateVertical: () => {},
      onSmooth3x3: () => {},
      onOpenPercentModal: () => {},
      onCopyTSV: () => {},
      onPasteTSV: () => {},
      onOpenPasteSpecial: () => {},
      onChangeDisplayMode: () => {},
      onChangePalette: () => {},
    })
  );
  assert.strictEqual(
    toolbarMount.container.querySelector('[data-testid="toolbar-verify-badge"]')?.textContent?.trim(),
    'Check Offset',
    'HeatmapToolbar must display verification badge for its own tableId rather than global selectedMapId'
  );

  // 2. HeatmapTable tableId switch clears in-progress editing/interp state, surfaces rejected write errors,
  //    blocks `=` / `*` / Ctrl+Shift+V shortcuts under conversionError, and shows provenance_unverified notice.
  let rejectWrites = true;
  const legacyMap: MapDef = {
    id: 'tbl_1',
    name: 'Legacy Table 1',
    category: 'Fuel',
    address: 0x20,
    rows: 2,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: 'AFR', decimals: 1 },
    x_axis: {
      address: 0x40,
      length: 2,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
      values: [1000, 2000],
      labels: ['1000', '2000'],
      source: 'internal_pure',
      provenance: 'rom_backed',
      provenance_unverified: true,
    },
  };
  const legacyProps = buildMapStoreProps(legacyMap, 256);
  assert.match(legacyProps.diagnosticNotice ?? '', /legacy XDF/i);

  const tableEl = (overrideProps: Partial<HeatmapTableProps>) =>
    ReactMod.createElement(HeatmapTable, {
      title: 'Legacy Table 1',
      tableId: 'tbl_1',
      matrix: [
        [10, 20],
        [30, 40],
      ],
      rawMatrix: [
        [10, 20],
        [30, 40],
      ],
      romSize: 256,
      xLabels: legacyProps.axes.xLabels,
      yLabels: legacyProps.axes.yLabels,
      xAxisName: legacyProps.axes.xAxisName,
      yAxisName: legacyProps.axes.yAxisName,
      xAxisDef: legacyMap.x_axis,
      yAxisDef: legacyMap.y_axis,
      interpolationAxes: legacyProps.axes.interpolationAxes,
      diagnosticNotice: legacyProps.diagnosticNotice,
      unit: 'AFR',
      decimals: 1,
      onChangeMatrix: async () => {},
      onPatchCells: async () => {
        if (rejectWrites) {
          throw new Error('Write rejected by backend boundary');
        }
        return true;
      },
      onPatchAxis: async () => false,
      ...overrideProps,
    });

  const hmMount = await mountTracked(tableEl({}));
  assert.match(
    hmMount.container.querySelector('[data-testid="heatmap-diagnostic-notice"]')?.textContent ?? '',
    /legacy XDF/i
  );

  // Double-click cell (0,0) and press Enter -> rejected write surfaces error toast instead of swallowing.
  const firstTd = hmMount.container.querySelector('tbody tr td') as HTMLElement;
  await flushAct(async () => {
    firstTd.dispatchEvent(new window.MouseEvent('mousedown', { bubbles: true }));
    firstTd.dispatchEvent(new window.MouseEvent('dblclick', { bubbles: true }));
  });
  const cellInput = hmMount.container.querySelector('tbody input') as HTMLInputElement;
  assert.ok(cellInput, 'expected active cell editor input');
  await flushAct(async () => {
    setControlValue(cellInput, '55.5');
    cellInput.dispatchEvent(new window.KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await Promise.resolve();
  });
  assert.match(hmMount.container.textContent ?? '', /Write rejected by backend boundary/i);

  // Open editor on tbl_1, then switch to tbl_2 -> editor input must clear cleanly.
  await flushAct(async () => {
    (hmMount.container.querySelector('tbody tr td') as HTMLElement).dispatchEvent(
      new window.MouseEvent('dblclick', { bubbles: true })
    );
  });
  assert.ok(hmMount.container.querySelector('tbody input'), 'input should be active before switch');
  await flushAct(async () => {
    hmMount.rerender(tableEl({ tableId: 'tbl_2', title: 'Table 2' }));
  });
  assert.strictEqual(
    hmMount.container.querySelector('tbody input'),
    null,
    'active cell editor must reset when tableId changes'
  );

  // conversionError blocks '=', '*', and Ctrl+Shift+V engineering modals.
  rejectWrites = false;
  const errHmMount = await mountTracked(
    tableEl({
      tableId: 'tbl_err',
      conversionError: 'Division by zero',
    })
  );
  const rootDiv = errHmMount.container.firstElementChild as HTMLElement;
  for (const evInit of [
    { key: '=' },
    { key: '*' },
    { key: 'v', ctrlKey: true, shiftKey: true },
  ]) {
    await flushAct(async () => {
      rootDiv.dispatchEvent(new window.KeyboardEvent('keydown', { ...evInit, bubbles: true }));
    });
    assertElementAbsent(errHmMount.container, 'input[type="text"]');
  }
  assert.match(errHmMount.container.textContent ?? '', /Engineering editing is disabled/i);

  // 3. Surface3DView uses neutral default names ('X'/'Y', never 'TPS / Load'/'RPM') and surfaces write errors.
  let surfaceErrorSrc = '';
  const origFillText = window.CanvasRenderingContext2D?.prototype?.fillText;
  void origFillText;
  const surfaceMount = await mountTracked(
    ReactMod.createElement(Surface3DView, {
      title: 'Surface Error Test',
      tableId: 'surf_1',
      matrix: [
        [10, 20],
        [30, 40],
      ],
      selectedRange: { minR: 0, maxR: 0, minC: 0, maxC: 0 },
      onChangeMatrix: async () => {
        throw new Error('Surface write denied');
      },
    })
  );
  const surfRoot = surfaceMount.container.firstElementChild as HTMLElement;
  assert.ok(!surfaceMount.container.textContent?.includes('TPS / Load'));
  await flushAct(async () => {
    surfRoot.dispatchEvent(new window.KeyboardEvent('keydown', { key: '%', bubbles: true }));
    await Promise.resolve();
  });
  surfaceErrorSrc =
    surfaceMount.container.querySelector('[data-testid="surface3d-write-error"]')?.textContent ?? '';
  assert.match(surfaceErrorSrc, /Surface write denied/i);

  // 4. MultiRomCompareModal scrubs stale OOB axis labels via resolveDisplayAxisLabels.
  const romA = new Uint8Array(64).fill(10);
  const romB = new Uint8Array(64).fill(20);
  await flushAct(async () => {
    useMapStore.getState().reset();
    await useMapStore.getState().openRomDocument(romA, { docId: 'cmp_a', label: 'A.bin' });
    await useMapStore.getState().openRomDocument(romB, { docId: 'cmp_b', label: 'B.bin' });
  });
  const oobCompareMap: MapDef = {
    id: 'cmp_oob',
    name: 'Compare OOB',
    category: 'Fuel',
    address: 0x10,
    rows: 2,
    cols: 3,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: 'mg', decimals: 1 },
    x_axis: {
      address: 0x200, // OOB for 64B ROM!
      length: 3,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
      source: 'internal_pure',
      provenance: 'rom_backed',
      labels_from_rom: true,
      labels: ['999', '1999', '2999'],
      values: [],
    },
  };
  const cmpMount = await mountTracked(
    ReactMod.createElement(MultiRomCompareModal, {
      isOpen: true,
      onClose: () => {},
      selectedMap: oobCompareMap,
    })
  );
  await flushAct(async () => {
    await flushMicrotasks();
  });
  const cmpText = cmpMount.container.textContent ?? '';
  assert.ok(!cmpText.includes('999') && !cmpText.includes('2999'), 'MultiRomCompareModal must scrub OOB stale axis labels');
  assert.ok(cmpText.includes('0') && cmpText.includes('1') && cmpText.includes('2'));

  // 5. ScalarFlagEditor surfaces rejected async writes via observeWriteOutcome and clears on recovery.
  let shouldRejectScalar = true;
  const scalarMap: MapDef = {
    id: 'scalar_err_test',
    name: 'Scalar Write Test',
    category: 'Limiters',
    address: 0x10,
    rows: 1,
    cols: 1,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: 'rpm', decimals: 0 },
  };
  const scalarMount = await mountTracked(
    ReactMod.createElement(ScalarFlagEditor, {
      mapDef: scalarMap,
      value: 100,
      rawValue: 100,
      onCommitValue: async () => {
        if (shouldRejectScalar) {
          throw new Error('Scalar backend write rejected');
        }
        return true;
      },
      onSwitchToGrid: () => {},
    })
  );
  const decBtn = scalarMount.container.querySelector('button[aria-label="Decrement scalar value"]') as HTMLButtonElement;
  assert.ok(decBtn, 'expected decrement button on ScalarFlagEditor');
  await flushAct(async () => {
    decBtn.click();
    await Promise.resolve();
  });
  assert.match(
    scalarMount.container.querySelector('[data-testid="scalar-write-error"]')?.textContent ?? '',
    /Scalar backend write rejected/i
  );
  shouldRejectScalar = false;
  await flushAct(async () => {
    decBtn.click();
    await Promise.resolve();
  });
  assert.strictEqual(
    scalarMount.container.querySelector('[data-testid="scalar-write-error"]'),
    null,
    'ScalarFlagEditor write error alert must clear after subsequent successful write'
  );

  // 6. useMapMatrix clears stale matrixError when a retry extraction succeeds.
  let failDesktopExtract = true;
  const desktopIpc = installMockTauriIpc(async (cmd) => {
    if (cmd === 'extract_map_matrix_with_status') {
      return {
        matrix: [[11, 22]],
        engineering_matrix: [[11, 22]],
        raw_matrix: [[11, 22]],
        failed_cells: [],
        conversion_error: null,
      };
    }
    if (cmd === 'extract_original_map_matrix') {
      if (failDesktopExtract) {
        throw new Error('Transient extract failure');
      }
      return [[11, 22]];
    }
    return null;
  });
  try {
    const extractMap: MapDef = {
      id: 'hook_recover_map',
      name: 'Hook Recover Map',
      category: 'Fuel',
      address: 0x00,
      rows: 1,
      cols: 2,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: 'X', unit: 'raw', decimals: 0 },
    };
    const HookProbe: React.FC<{ def: MapDef }> = ({ def }) => {
      const res = useMapMatrixHook(def);
      return ReactMod.createElement(
        'div',
        null,
        ReactMod.createElement('span', { 'data-testid': 'hook-err' }, res.error ?? ''),
        ReactMod.createElement('span', { 'data-testid': 'hook-val' }, String(res.matrix?.[0]?.[0] ?? ''))
      );
    };
    await flushAct(async () => {
      useMapStore.setState({
        isDesktop: true,
        romLoaded: true,
        romSize: 128,
        romRevision: 1,
        workspaceRevision: 1,
        maps: [extractMap],
        mapsRevision: 1,
        selectedMapId: extractMap.id,
      });
    });
    const probeMount = await mountTracked(ReactMod.createElement(HookProbe, { def: extractMap }));
    await flushAct(async () => {
      await Promise.resolve();
      await Promise.resolve();
    });
    assert.match(
      probeMount.container.querySelector('[data-testid="hook-err"]')?.textContent ?? '',
      /Transient extract failure/i
    );
    failDesktopExtract = false;
    await flushAct(async () => {
      useMapStore.setState({ romRevision: 2, workspaceRevision: 2 });
      await Promise.resolve();
      await Promise.resolve();
    });
    assert.strictEqual(
      probeMount.container.querySelector('[data-testid="hook-err"]')?.textContent,
      '',
      'useMapMatrix must clear stale error once retry extraction succeeds'
    );
    assert.strictEqual(probeMount.container.querySelector('[data-testid="hook-val"]')?.textContent, '11');
  } finally {
    desktopIpc.restore();
  }
});
