// Phase 1C component integration tests — components A–D.
//
// Split out of `phase1cComponents.test.ts` to keep each file inside the project
// line budget. Shared harness lives in `phase1cComponentsHarness.ts`; components
// E–G live in `phase1cComponentsEfG.test.ts`.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { assertElementAbsent, flushAct, flushMicrotasks, type MountedComponentHandle } from '../../../testUtils/reactDomHarness.ts';
import { formatMapDiagnosticNotice, resolveEffectiveMapAxes } from '../../../lib/matrixRom.ts';
import { hydrateMapsAxesFromRom } from '../../../lib/xdf/xdfHydrate.ts';
import type { MapDef } from '../../../types/kivi.ts';
import type { ReactNode } from 'react';
import {
  HeatmapTable,
  ReactMod,
  ScalarFlagEditor,
  Surface3DView,
  activeMounts,
  buildMapStoreProps,
  dom,
  makeAsymmetricFixtures,
  mountComponent,
  selectAndExtract,
  setControlValue,
  useMapStore,
} from './phase1cComponentsHarness.ts';

async function mountTracked(element: ReactNode): Promise<MountedComponentHandle> {
  const handle = await mountComponent(element);
  activeMounts.push(handle);
  return handle;
}

test('Component A: HeatmapTable and Surface3DView render asymmetric 3x4 row-major & 3x5 column-major dimensions without silent transpose', async () => {
  const { rom, map3x4, map3x5 } = makeAsymmetricFixtures();
  const store = useMapStore.getState();
  store.setMaps([map3x4, map3x5]);
  await store.loadRomBuffer(rom, undefined, { label: 'asym.bin' });
  await selectAndExtract('asym_3x4');

  const liveMap3x4 = useMapStore.getState().maps[0];
  const mat3x4 = useMapStore.getState().activeMatrix!;
  const eng3x4 = useMapStore.getState().engineeringMatrix;
  const raw3x4 = useMapStore.getState().rawMatrix!;
  const { axes: ax3x4, diagnosticNotice: diag3x4 } = buildMapStoreProps(liveMap3x4, rom.length);

  const tableMount = await mountTracked(
    ReactMod.createElement(HeatmapTable, {
      title: liveMap3x4.name,
      tableId: liveMap3x4.id,
      matrix: mat3x4,
      engineeringMatrix: eng3x4,
      rawMatrix: raw3x4,
      dtype: liveMap3x4.dtype,
      romSize: rom.length,
      xLabels: ax3x4.xLabels,
      yLabels: ax3x4.yLabels,
      xAxisName: ax3x4.xAxisName,
      yAxisName: ax3x4.yAxisName,
      unit: liveMap3x4.scaling.unit,
      decimals: liveMap3x4.scaling.decimals,
      interpolationAxes: ax3x4.interpolationAxes,
      xAxisDef: liveMap3x4.x_axis ?? null,
      yAxisDef: liveMap3x4.y_axis ?? null,
      diagnosticNotice: diag3x4,
      onChangeMatrix: () => {},
    })
  );

  // Canonical 3x4 assertion
  assert.ok(tableMount.container.textContent?.includes('3 × 4'));
  const colHeaders = Array.from(tableMount.container.querySelectorAll('thead th')).slice(1);
  assert.deepStrictEqual(
    colHeaders.map((th) => th.textContent?.trim()),
    ['100', '200', '300', '400']
  );
  const rows = Array.from(tableMount.container.querySelectorAll('tbody tr'));
  assert.strictEqual(rows.length, 3);
  assert.strictEqual(rows[1].querySelector('th')?.textContent?.trim(), '20');
  const row1Cells = Array.from(rows[1].querySelectorAll('td'));
  assert.strictEqual(row1Cells.length, 4);
  assert.strictEqual(row1Cells[2].textContent?.trim(), '7');

  // Swap X/Y button transposes display intentionally to 4x3 while keeping logical data intact
  const swapBtn = tableMount.container.querySelector('[data-testid="btn-swap-xy"]') as HTMLButtonElement;
  assert.ok(swapBtn);
  await flushAct(() => {
    swapBtn.click();
  });
  assert.ok(tableMount.container.textContent?.includes('4 × 3'));
  const swappedRows = Array.from(tableMount.container.querySelectorAll('tbody tr'));
  assert.strictEqual(swappedRows.length, 4);
  assert.strictEqual(swappedRows[2].querySelector('th')?.textContent?.trim(), '300');
  assert.strictEqual(swappedRows[2].querySelectorAll('td')[1].textContent?.trim(), '7');

  // Toggle back and verify 3x5 column-major in HeatmapTable + Surface3DView
  await selectAndExtract('asym_3x5');
  const liveMap3x5 = useMapStore.getState().maps[1];
  const mat3x5 = useMapStore.getState().activeMatrix!;
  const eng3x5 = useMapStore.getState().engineeringMatrix;
  const raw3x5 = useMapStore.getState().rawMatrix!;
  const { axes: ax3x5 } = buildMapStoreProps(liveMap3x5, rom.length);

  await tableMount.rerender(
    ReactMod.createElement(HeatmapTable, {
      title: liveMap3x5.name,
      tableId: liveMap3x5.id,
      matrix: mat3x5,
      engineeringMatrix: eng3x5,
      rawMatrix: raw3x5,
      dtype: liveMap3x5.dtype,
      romSize: rom.length,
      xLabels: ax3x5.xLabels,
      yLabels: ax3x5.yLabels,
      xAxisName: ax3x5.xAxisName,
      yAxisName: ax3x5.yAxisName,
      unit: liveMap3x5.scaling.unit,
      decimals: liveMap3x5.scaling.decimals,
      interpolationAxes: ax3x5.interpolationAxes,
      xAxisDef: liveMap3x5.x_axis ?? null,
      yAxisDef: liveMap3x5.y_axis ?? null,
      onChangeMatrix: () => {},
    })
  );

  assert.ok(tableMount.container.textContent?.includes('3 × 5'));
  const rows3x5 = Array.from(tableMount.container.querySelectorAll('tbody tr'));
  assert.strictEqual(rows3x5.length, 3);
  assert.strictEqual(rows3x5[1].querySelectorAll('td')[4].textContent?.trim(), '25');

  const surfaceMount = await mountTracked(
    ReactMod.createElement(Surface3DView, {
      title: liveMap3x5.name,
      tableId: liveMap3x5.id,
      matrix: mat3x5,
      engineeringMatrix: eng3x5,
      rawMatrix: raw3x5,
      xLabels: ax3x5.xLabels,
      yLabels: ax3x5.yLabels,
      xAxisName: ax3x5.xAxisName,
      yAxisName: ax3x5.yAxisName,
      unit: liveMap3x5.scaling.unit,
      decimals: 0,
      selectedRange: { minR: 1, maxR: 1, minC: 4, maxC: 4 },
    })
  );
  const titlebar = surfaceMount.container.querySelector('[data-testid="panel-titlebar-surface3d"]');
  assert.ok(titlebar?.textContent?.includes('3×5'));
  const hudPill = surfaceMount.container.querySelector('[data-testid="surface3d-cell-pill"]');
  assert.ok(hudPill?.textContent?.includes('[1,4]'));
  assert.ok(hudPill?.textContent?.includes('25'));
  assert.ok(dom!.canvasLog.getContextCalls >= 1);
});

test('Component B: shared useMapStore synchronizes cell edits across HeatmapTable, Surface3DView, and ScalarFlagEditor', async () => {
  const { rom, map3x4 } = makeAsymmetricFixtures();
  // Also define a 1x1 scalar map at 0xD0 with raw=25 -> eq X*2 = 50
  rom[0xd0] = 25;
  const scalarMap: MapDef = {
    id: 'scalar_1x1',
    name: 'Rev Limit',
    category: 'Limits',
    address: 0xd0,
    rows: 1,
    cols: 1,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X * 2', unit: 'RPM', decimals: 1 },
  };

  useMapStore.getState().setMaps([map3x4, scalarMap]);
  await useMapStore.getState().loadRomBuffer(rom, undefined, { label: 'multi.bin' });
  await selectAndExtract('asym_3x4');

  const MultiView2D3D: React.FC = () => {
    const maps = useMapStore((s) => s.maps);
    const selectedMapId = useMapStore((s) => s.selectedMapId);
    const activeMatrix = useMapStore((s) => s.activeMatrix);
    const engineeringMatrix = useMapStore((s) => s.engineeringMatrix);
    const baseMatrix = useMapStore((s) => s.baseMatrix);
    const rawMatrix = useMapStore((s) => s.rawMatrix);
    const convErr = useMapStore((s) => s.matrixConversionError);
    const selected = maps.find((m) => m.id === selectedMapId);
    if (!selected || !activeMatrix) return null;
    const axes = resolveEffectiveMapAxes(selected);
    return ReactMod.createElement(
      'div',
      null,
      ReactMod.createElement(HeatmapTable, {
        title: selected.name,
        tableId: selected.id,
        matrix: activeMatrix,
        engineeringMatrix,
        baseMatrix: baseMatrix ?? undefined,
        rawMatrix: rawMatrix ?? undefined,
        dtype: selected.dtype,
        xLabels: axes.xLabels,
        yLabels: axes.yLabels,
        decimals: selected.scaling.decimals,
        unit: selected.scaling.unit,
        conversionError: convErr,
        selectedRange: { minR: 1, maxR: 1, minC: 2, maxC: 2 },
        onChangeMatrix: (next) => useMapStore.getState().updateMatrix(selected, next),
        onPatchCells: (edits, label) =>
          useMapStore.getState().patchActiveMapCells(selected, edits, label),
      }),
      ReactMod.createElement(Surface3DView, {
        title: selected.name,
        tableId: selected.id,
        matrix: activeMatrix,
        engineeringMatrix,
        baseMatrix: baseMatrix ?? undefined,
        rawMatrix: rawMatrix ?? undefined,
        xLabels: axes.xLabels,
        yLabels: axes.yLabels,
        decimals: selected.scaling.decimals,
        unit: selected.scaling.unit,
        conversionError: convErr,
        selectedRange: { minR: 1, maxR: 1, minC: 2, maxC: 2 },
      })
    );
  };

  const multiMount = await mountTracked(ReactMod.createElement(MultiView2D3D));
  const row1CellsBefore = multiMount.container.querySelectorAll('tbody tr')[1].querySelectorAll('td');
  assert.strictEqual(row1CellsBefore[2].textContent?.trim(), '7');
  assert.ok(
    multiMount.container
      .querySelector('[data-testid="surface3d-cell-pill"]')
      ?.textContent?.includes('7')
  );

  // Double-click cell (1, 2) in HeatmapTable and commit 99
  await flushAct(() => {
    row1CellsBefore[2].dispatchEvent(new window.MouseEvent('dblclick', { bubbles: true }));
  });
  const editorInput = multiMount.container.querySelector('input[data-cell-editor="true"]') as HTMLInputElement;
  assert.ok(editorInput, 'cell editor input should appear on double-click');
  await flushAct(() => {
    editorInput.focus();
    setControlValue(editorInput, '99');
  });
  await flushAct(async () => {
    editorInput.blur();
    editorInput.dispatchEvent(new window.FocusEvent('focusout', { bubbles: true }));
    await flushMicrotasks();
  });

  const row1CellsAfter = multiMount.container.querySelectorAll('tbody tr')[1].querySelectorAll('td');
  assert.strictEqual(row1CellsAfter[2].textContent?.trim(), '99');
  assert.ok(
    multiMount.container
      .querySelector('[data-testid="surface3d-cell-pill"]')
      ?.textContent?.includes('99'),
    'Surface3DView HUD must reflect HeatmapTable cell edit'
  );

  // Mount ScalarFlagEditor + HeatmapTable sharing 1x1 scalarMap
  await selectAndExtract('scalar_1x1');

  const ScalarAndGridHarness: React.FC = () => {
    const maps = useMapStore((s) => s.maps);
    const selectedMapId = useMapStore((s) => s.selectedMapId);
    const activeMatrix = useMapStore((s) => s.activeMatrix);
    const engineeringMatrix = useMapStore((s) => s.engineeringMatrix);
    const rawMatrix = useMapStore((s) => s.rawMatrix);
    const convErr = useMapStore((s) => s.matrixConversionError);
    const selected = maps.find((m) => m.id === selectedMapId);
    if (!selected || !activeMatrix) return null;
    return ReactMod.createElement(
      'div',
      null,
      ReactMod.createElement(ScalarFlagEditor, {
        mapDef: selected,
        value: engineeringMatrix?.[0]?.[0] ?? activeMatrix[0][0],
        rawValue: rawMatrix?.[0]?.[0] ?? null,
        conversionError: convErr,
        onCommitValue: (nextVal) =>
          void useMapStore.getState().patchActiveMapCells(selected, [{ row: 0, col: 0, value: nextVal }]),
        onCommitRawValue: (nextRaw) =>
          void useMapStore.getState().patchActiveMapRawCells(selected, [{ row: 0, col: 0, value: nextRaw }]),
        onSwitchToGrid: () => {},
      }),
      ReactMod.createElement(HeatmapTable, {
        title: selected.name,
        tableId: selected.id,
        matrix: activeMatrix,
        engineeringMatrix,
        rawMatrix: rawMatrix ?? undefined,
        dtype: selected.dtype,
        decimals: selected.scaling.decimals,
        conversionError: convErr,
        onChangeMatrix: (next) => useMapStore.getState().updateMatrix(selected, next),
      })
    );
  };

  await multiMount.rerender(ReactMod.createElement(ScalarAndGridHarness));
  const scalarInput = multiMount.container.querySelector(
    'input[aria-label="Scalar parameter value"]'
  ) as HTMLInputElement;
  assert.ok(scalarInput);
  await flushAct(() => {
    setControlValue(scalarInput, '80');
  });
  await flushAct(async () => {
    scalarInput.form!.dispatchEvent(new window.Event('submit', { bubbles: true, cancelable: true }));
    await flushMicrotasks();
  });
  assert.strictEqual(
    multiMount.container.querySelector('tbody tr td')?.textContent?.trim(),
    '80.0'
  );
  assert.strictEqual(useMapStore.getState().rawMatrix?.[0]?.[0], 40);
});

test('Component C: conversion failure renders "--", disables engineering controls with zero false toast, and permits safe Raw Dec/Hex + LSB editing across Table, 3D, and Scalar', async () => {
  const rom = new Uint8Array(128);
  rom.set([10, 20, 30, 40], 0x30);
  rom[0x50] = 20; // scalar 1x1 failing at 100 / (X - 20)

  const badTableMap: MapDef = {
    id: 'bad_eq_tbl',
    name: 'DivZero 2D',
    category: 'Fuel',
    address: 0x30,
    rows: 2,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: '100 / (X - 20)', unit: '%', decimals: 1 },
  };
  const badScalarMap: MapDef = {
    id: 'bad_eq_scalar',
    name: 'DivZero Scalar',
    category: 'Limits',
    address: 0x50,
    rows: 1,
    cols: 1,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: '100 / (X - 20)', unit: '%', decimals: 2 },
  };

  await useMapStore.getState().loadRomBuffer(rom, undefined, { label: 'conv_fail.bin' });
  await useMapStore.getState().setMaps([badTableMap, badScalarMap]);
  await selectAndExtract('bad_eq_tbl');

  const BadTableHarness: React.FC = () => {
    const mapDef = useMapStore((s) => s.maps.find((m) => m.id === 'bad_eq_tbl'))!;
    const activeMatrix = useMapStore((s) => s.activeMatrix)!;
    const engineeringMatrix = useMapStore((s) => s.engineeringMatrix);
    const rawMatrix = useMapStore((s) => s.rawMatrix);
    const convErr = useMapStore((s) => s.matrixConversionError);
    const notice = formatMapDiagnosticNotice(convErr, null, null);
    return ReactMod.createElement(HeatmapTable, {
      title: mapDef.name,
      tableId: mapDef.id,
      matrix: activeMatrix,
      engineeringMatrix,
      rawMatrix: rawMatrix ?? undefined,
      dtype: mapDef.dtype,
      romSize: rom.length,
      unit: mapDef.scaling.unit,
      decimals: mapDef.scaling.decimals,
      conversionError: convErr,
      diagnosticNotice: notice,
      selectedRange: { minR: 0, maxR: 0, minC: 1, maxC: 1 },
      onChangeMatrix: (next) => useMapStore.getState().updateMatrix(mapDef, next),
      onPatchCells: (edits, label) =>
        useMapStore.getState().patchActiveMapCells(mapDef, edits, label),
      onPatchRawCells: (edits, label) =>
        useMapStore.getState().patchActiveMapRawCells(mapDef, edits, label),
    });
  };

  const tblMount = await mountTracked(ReactMod.createElement(BadTableHarness));

  // Failed cell (0, 1) with nonzero raw=20 displays "--" in engineering mode; healthy cell (0, 0) displays -10.0.
  const firstRowTds = tblMount.container.querySelectorAll('tbody tr')[0].querySelectorAll('td');
  assert.strictEqual(firstRowTds[0].textContent?.trim(), '-10.0');
  assert.strictEqual(firstRowTds[1].textContent?.trim(), '--');
  const diag = tblMount.container.querySelector('[data-testid="heatmap-diagnostic-notice"]');
  assert.ok(diag?.textContent && /Matrix scaling failed/i.test(diag.textContent));

  // Engineering buttons disabled
  const stepInc = tblMount.container.querySelector('[data-testid="btn-step-inc"]') as HTMLButtonElement;
  const smoothBtn = Array.from(tblMount.container.querySelectorAll('button')).find((b) =>
    b.textContent?.includes('Smooth 3x3')
  ) as HTMLButtonElement;
  const bilinearBtn = Array.from(tblMount.container.querySelectorAll('button')).find((b) =>
    b.textContent?.includes('Bilinear')
  ) as HTMLButtonElement;
  const pctBtn = Array.from(tblMount.container.querySelectorAll('button')).find((b) =>
    b.textContent?.includes('% Adjust')
  ) as HTMLButtonElement;
  assert.strictEqual(stepInc.disabled, true);
  assert.strictEqual(smoothBtn.disabled, true);
  assert.strictEqual(bilinearBtn.disabled, true);
  assert.strictEqual(pctBtn.disabled, true);

  // Trigger blocked engineering double-click on failed cell & keyboard 'i': NO false success toast and ROM unchanged
  await flushAct(() => {
    firstRowTds[1].dispatchEvent(new window.MouseEvent('dblclick', { bubbles: true }));
  });
  assertElementAbsent(tblMount.container, 'input[data-cell-editor="true"]');
  const toastEl = tblMount.container.querySelector('[data-testid="heatmap-toast"]');
  assert.match(toastEl?.textContent ?? '', /Engineering editing is disabled/i);
  assert.strictEqual(useMapStore.getState().romData?.[0x31], 20);

  // Switch display mode to Raw Dec -> shows true byte 20
  const modeSelect = tblMount.container.querySelector('select[aria-label="Cell Display Mode"]') as HTMLSelectElement;
  await flushAct(() => {
    setControlValue(modeSelect, 'raw_dec');
  });
  assert.strictEqual(
    tblMount.container.querySelectorAll('tbody tr')[0].querySelectorAll('td')[1].textContent?.trim(),
    '20'
  );

  // Toggle LSB stepping and step raw byte up by +1 (20 -> 21 -> eq=100/1=100.0)
  const lsbBtn = tblMount.container.querySelector('[data-testid="btn-step-lsb"]') as HTMLButtonElement;
  await flushAct(() => {
    lsbBtn.click();
  });
  assert.strictEqual(stepInc.disabled, false);
  await flushAct(async () => {
    stepInc.click();
    await flushMicrotasks();
  });
  assert.strictEqual(useMapStore.getState().romData?.[0x31], 21);
  assert.strictEqual(useMapStore.getState().matrixConversionError, null);
  await flushAct(() => {
    setControlValue(modeSelect, 'engineering');
  });
  assert.strictEqual(
    tblMount.container.querySelectorAll('tbody tr')[0].querySelectorAll('td')[1].textContent?.trim(),
    '100.0'
  );

  // Revert back to failing state and verify Surface3DView + ScalarFlagEditor
  await tblMount.unmount();
  activeMounts.pop();
  await flushAct(async () => {
    await useMapStore.getState().undoEdit();
  });
  assert.ok(useMapStore.getState().matrixConversionError);

  const surfaceMount = await mountTracked(
    ReactMod.createElement(Surface3DView, {
      title: badTableMap.name,
      tableId: badTableMap.id,
      matrix: useMapStore.getState().activeMatrix!,
      engineeringMatrix: useMapStore.getState().engineeringMatrix,
      rawMatrix: useMapStore.getState().rawMatrix ?? undefined,
      conversionError: useMapStore.getState().matrixConversionError,
      diagnosticNotice: formatMapDiagnosticNotice(
        useMapStore.getState().matrixConversionError,
        null,
        null
      ),
      selectedRange: { minR: 0, maxR: 0, minC: 1, maxC: 1 },
    })
  );
  assert.ok(surfaceMount.container.querySelector('[data-testid="surface3d-diagnostic-notice"]'));
  assert.strictEqual(
    (surfaceMount.container.querySelector('[data-testid="surface3d-drag-toggle"]') as HTMLButtonElement)
      .disabled,
    true
  );
  const s3dPill = surfaceMount.container.querySelector('[data-testid="surface3d-cell-pill"]');
  assert.ok(s3dPill?.textContent?.includes('--'));
  assert.ok(!s3dPill?.textContent?.includes('NaN'));

  await surfaceMount.unmount();
  activeMounts.pop();
  await selectAndExtract('bad_eq_scalar');
  const scalarMount = await mountTracked(
    ReactMod.createElement(ScalarFlagEditor, {
      mapDef: badScalarMap,
      value: useMapStore.getState().engineeringMatrix?.[0]?.[0] ?? Number.NaN,
      rawValue: useMapStore.getState().rawMatrix?.[0]?.[0] ?? null,
      conversionError: useMapStore.getState().matrixConversionError,
      diagnosticNotice: formatMapDiagnosticNotice(
        useMapStore.getState().matrixConversionError,
        null,
        null
      ),
      onCommitValue: (v) =>
        void useMapStore.getState().patchActiveMapCells(badScalarMap, [{ row: 0, col: 0, value: v }]),
      onCommitRawValue: (r) =>
        void useMapStore.getState().patchActiveMapRawCells(badScalarMap, [{ row: 0, col: 0, value: r }]),
      onSwitchToGrid: () => {},
    })
  );
  assert.ok(scalarMount.container.querySelector('[data-testid="scalar-diagnostic-notice"]'));
  assert.ok(scalarMount.container.querySelector('[data-testid="scalar-conversion-error-badge"]'));
  const sEngInput = scalarMount.container.querySelector(
    'input[aria-label="Scalar parameter value"]'
  ) as HTMLInputElement;
  const sRawHexInput = scalarMount.container.querySelector(
    'input[aria-label="Raw hex byte value"]'
  ) as HTMLInputElement;
  assert.strictEqual(sEngInput.disabled, true);
  assert.strictEqual(sRawHexInput.disabled, false);
  assert.strictEqual(sRawHexInput.value, '0x14');

  // Edit raw hex byte 0x19 (=25) cleanly while scaling fails
  await flushAct(() => {
    setControlValue(sRawHexInput, '0x19');
  });
  await flushAct(async () => {
    sRawHexInput.form!.dispatchEvent(new window.Event('submit', { bubbles: true, cancelable: true }));
    await flushMicrotasks();
  });
  assert.strictEqual(useMapStore.getState().romData?.[0x50], 25);
});

test('Component D: all 7 axis provenance states strictly control Rescale Axis and header editability in mounted HeatmapTable', async () => {
  const rom = new Uint8Array(128);
  rom.set([0xde, 0xad, 0xbe, 0xef], 0);
  rom.set([10, 20, 30, 40], 0x40);
  const zMat = [
    [1, 2, 3, 4],
    [5, 6, 7, 8],
  ];

  const baseAxis = {
    address: 0x40,
    length: 4,
    dtype: 'u8' as const,
    endian: 'little' as const,
    scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
    source: 'internal_pure' as const,
    provenance: 'rom_backed' as const,
  };

  const scenarios: Array<{ name: string; map: MapDef; expectEditable: boolean; expectNoticeRe?: RegExp }> = [
    {
      name: 'valid_nonzero_rom_backed',
      map: {
        id: 'ax_valid',
        name: 'Valid',
        category: 'T',
        address: 0x10,
        rows: 2,
        cols: 4,
        dtype: 'u8',
        endian: 'little',
        scaling: { equation: 'X', unit: '', decimals: 0 },
        x_axis: { ...baseAxis, address: 0x40, provenance: 'rom_backed' },
      },
      expectEditable: true,
    },
    {
      name: 'addr0_internal_pure_rom_backed',
      map: {
        id: 'ax_addr0',
        name: 'Addr0',
        category: 'T',
        address: 0x10,
        rows: 2,
        cols: 4,
        dtype: 'u8',
        endian: 'little',
        scaling: { equation: 'X', unit: '', decimals: 0 },
        x_axis: { ...baseAxis, address: 0, source: 'internal_pure', provenance: 'rom_backed' },
      },
      expectEditable: false,
      expectNoticeRe: /offset 0x00/i,
    },
    {
      name: 'oob_rom_backed',
      map: {
        id: 'ax_oob',
        name: 'OOB',
        category: 'T',
        address: 0x10,
        rows: 2,
        cols: 4,
        dtype: 'u8',
        endian: 'little',
        scaling: { equation: 'X', unit: '', decimals: 0 },
        x_axis: { ...baseAxis, address: 0x300, provenance: 'rom_backed' },
      },
      expectEditable: false,
      expectNoticeRe: /exceeds ROM bounds/i,
    },
    {
      name: 'virtual',
      map: {
        id: 'ax_virt',
        name: 'Virtual',
        category: 'T',
        address: 0x10,
        rows: 2,
        cols: 4,
        dtype: 'u8',
        endian: 'little',
        scaling: { equation: 'X', unit: '', decimals: 0 },
        x_axis: {
          ...baseAxis,
          address: 0,
          source: 'external',
          provenance: 'virtual',
          state_reason: 'virtual index axis',
        },
      },
      expectEditable: false,
      expectNoticeRe: /virtual/i,
    },
    {
      name: 'missing',
      map: {
        id: 'ax_miss',
        name: 'Missing',
        category: 'T',
        address: 0x10,
        rows: 2,
        cols: 4,
        dtype: 'u8',
        endian: 'little',
        scaling: { equation: 'X', unit: '', decimals: 0 },
        x_axis: {
          ...baseAxis,
          address: 0,
          source: 'external',
          provenance: 'missing',
          state_reason: 'unresolved linked axis',
        },
      },
      expectEditable: false,
      expectNoticeRe: /unresolved/i,
    },
    {
      name: 'fixed',
      map: {
        id: 'ax_fixed',
        name: 'Fixed',
        category: 'T',
        address: 0x10,
        rows: 2,
        cols: 4,
        dtype: 'u8',
        endian: 'little',
        scaling: { equation: 'X', unit: '', decimals: 0 },
        x_axis: {
          ...baseAxis,
          address: 0,
          source: 'external',
          provenance: 'fixed',
          values: [100, 200, 300, 400],
          labels: ['100', '200', '300', '400'],
        },
      },
      expectEditable: false,
    },
    {
      name: 'inferred',
      map: {
        id: 'ax_inf',
        name: 'Inferred',
        category: 'T',
        address: 0x10,
        rows: 2,
        cols: 4,
        dtype: 'u8',
        endian: 'little',
        scaling: { equation: 'X', unit: '', decimals: 0 },
        x_axis: {
          ...baseAxis,
          address: 0,
          source: 'external',
          provenance: 'inferred',
          values: [10, 40, 25, 60],
          labels: ['10', '40', '25', '60'],
        },
      },
      expectEditable: false,
      expectNoticeRe: /inferred/i,
    },
  ];

  let nextPatchResult = true;
  const patchCalls: Array<{ axis: string; vals: number[] }> = [];
  const hydratedMaps = hydrateMapsAxesFromRom(
    scenarios.map((s) => s.map),
    rom
  );

  for (let i = 0; i < scenarios.length; i++) {
    const sc = scenarios[i];
    const m = hydratedMaps[i];
    const { axes, diagnosticNotice } = buildMapStoreProps(m, rom.length);
    const mount = await mountTracked(
      ReactMod.createElement(HeatmapTable, {
        title: m.name,
        tableId: m.id,
        matrix: zMat,
        romSize: rom.length,
        xLabels: axes.xLabels,
        yLabels: axes.yLabels,
        xAxisDef: m.x_axis ?? null,
        yAxisDef: m.y_axis ?? null,
        interpolationAxes: axes.interpolationAxes,
        diagnosticNotice,
        onChangeMatrix: () => {},
        onPatchAxis: async (axis, vals) => {
          patchCalls.push({ axis, vals });
          return nextPatchResult;
        },
      })
    );

    const rescaleBtn = mount.container.querySelector('[data-testid="btn-rescale-axis"]');
    assert.strictEqual(Boolean(rescaleBtn), sc.expectEditable, `${sc.name} Rescale Axis presence`);

    const xCol0 = mount.container.querySelectorAll('thead th')[1];
    await flushAct(() => {
      xCol0.dispatchEvent(new window.MouseEvent('dblclick', { bubbles: true }));
    });
    const hdrInput = mount.container.querySelector('input[aria-label="Edit X axis breakpoint 0"]');
    assert.strictEqual(Boolean(hdrInput), sc.expectEditable, `${sc.name} header editor presence`);

    if (sc.expectNoticeRe) {
      const diag = mount.container.querySelector('[data-testid="heatmap-diagnostic-notice"]');
      assert.match(diag?.textContent ?? '', sc.expectNoticeRe, `${sc.name} diagnostic notice`);
    }

    if (sc.expectEditable && hdrInput) {
      nextPatchResult = false;
      await flushAct(() => {
        setControlValue(hdrInput as HTMLInputElement, '15');
      });
      await flushAct(async () => {
        (hdrInput as HTMLInputElement).blur();
        await flushMicrotasks();
      });
      const toast = mount.container.querySelector('[data-testid="heatmap-toast"]');
      assert.match(toast?.textContent ?? '', /rejected/i);
      assert.doesNotMatch(toast?.textContent ?? '', /Updated X axis/i);
      nextPatchResult = true;
    }

    await mount.unmount();
    activeMounts.pop();
  }

  // Offset 0 bytes never touched
  assert.deepStrictEqual(Array.from(rom.slice(0, 4)), [0xde, 0xad, 0xbe, 0xef]);
});
