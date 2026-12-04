import { after, afterEach, before, beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import {
  assertElementAbsent,
  flushAct,
  flushMicrotasks,
  installMockTauriIpc,
  mountComponent,
  registerTsxLoaderHooks,
  setupDomEnvironment,
  type DomEnvironmentHandle,
  type MountedComponentHandle,
} from '../../../testUtils/reactDomHarness.ts';
import { type MapStoreState } from '../../../stores/mapStoreState.ts';
import { computeHashesLocal } from '../../../lib/bridge/windowBridge.ts';
import { formatMapDiagnosticNotice, resolveEffectiveMapAxes } from '../../../lib/matrixRom.ts';
import { hydrateMapsAxesFromRom } from '../../../lib/xdf/xdfHydrate.ts';
import type { MapDef } from '../../../types/kivi.ts';
import type { ReactNode } from 'react';
import type { HeatmapTableProps } from '../../../components/editor/HeatmapTable.tsx';
import type { HeatmapToolbarProps } from '../../../components/editor/heatmap/HeatmapToolbar.tsx';
import type { Surface3DViewProps } from '../../../components/editor/Surface3DView.tsx';
import type { ScalarFlagEditorProps } from '../../../components/editor/ScalarFlagEditor.tsx';
import type { WorkspaceTabContentProps } from '../../../components/workspace/WorkspaceTabContent.tsx';
import type { MultiRomCompareModalProps } from '../../../components/modals/MultiRomCompareModal.tsx';
import type { UseMapMatrixResult } from '../../../hooks/useMapMatrix.ts';

let ReactMod: typeof import('react');
let HeatmapTable: React.FC<HeatmapTableProps>;
let HeatmapToolbar: React.FC<HeatmapToolbarProps>;
let Surface3DView: React.FC<Surface3DViewProps>;
let ScalarFlagEditor: React.FC<ScalarFlagEditorProps>;
let WorkspaceTabContent: React.FC<WorkspaceTabContentProps>;
let MultiRomCompareModal: React.FC<MultiRomCompareModalProps>;
let useMapMatrixHook: (mapDef?: MapDef) => UseMapMatrixResult;
let useMapStore: {
  <T>(selector: (state: MapStoreState) => T): T;
  getState: () => MapStoreState;
  setState: (partial: Partial<MapStoreState>) => void;
  subscribe: (listener: () => void) => () => void;
};

let dom: DomEnvironmentHandle | null = null;
const activeMounts: MountedComponentHandle[] = [];

before(async () => {
  dom = setupDomEnvironment();
  registerTsxLoaderHooks();
  ReactMod = await import('react');
  const storeMod = await import('../../../stores/useMapStore.ts');
  useMapStore = storeMod.useMapStore;
  HeatmapTable = (await import('../../../components/editor/HeatmapTable.tsx')).HeatmapTable;
  HeatmapToolbar = (await import('../../../components/editor/heatmap/HeatmapToolbar.tsx')).HeatmapToolbar;
  Surface3DView = (await import('../../../components/editor/Surface3DView.tsx')).Surface3DView;
  ScalarFlagEditor = (await import('../../../components/editor/ScalarFlagEditor.tsx')).ScalarFlagEditor;
  WorkspaceTabContent = (await import('../../../components/workspace/WorkspaceTabContent.tsx')).WorkspaceTabContent;
  MultiRomCompareModal = (await import('../../../components/modals/MultiRomCompareModal.tsx')).MultiRomCompareModal;
  useMapMatrixHook = (await import('../../../hooks/useMapMatrix.ts')).useMapMatrix;
});

beforeEach(() => {
  if (typeof document !== 'undefined') {
    document.body.innerHTML = '';
  }
  dom?.canvasLog.clear();
  useMapStore.getState().reset();
});

afterEach(async () => {
  while (activeMounts.length > 0) {
    const handle = activeMounts.pop();
    if (handle) {
      await handle.unmount();
    }
  }
  if (typeof document !== 'undefined') {
    document.body.innerHTML = '';
  }
  dom?.canvasLog.clear();
  useMapStore.getState().reset();
});

after(async () => {
  useMapStore.getState().reset();
  if (dom) {
    await dom.teardown();
    dom = null;
  }
});

async function mountTracked(element: ReactNode): Promise<MountedComponentHandle> {
  const handle = await mountComponent(element);
  activeMounts.push(handle);
  return handle;
}

async function selectAndExtract(id: string): Promise<void> {
  await flushAct(async () => {
    await flushMicrotasks();
    const st = useMapStore.getState();
    st.selectMap(id);
    const m = useMapStore.getState().maps.find((x) => x.id === id);
    if (m) await useMapStore.getState().extractMatrix(m);
  });
}

function setControlValue(el: HTMLInputElement | HTMLSelectElement, nextVal: string): void {
  const proto =
    el instanceof window.HTMLSelectElement
      ? window.HTMLSelectElement.prototype
      : window.HTMLInputElement.prototype;
  const valueSetter = Object.getOwnPropertyDescriptor(proto, 'value')?.set;
  if (valueSetter) {
    valueSetter.call(el, nextVal);
  } else {
    el.value = nextVal;
  }
  const evName = el instanceof window.HTMLSelectElement ? 'change' : 'input';
  el.dispatchEvent(new window.Event(evName, { bubbles: true }));
  if (evName === 'input') {
    el.dispatchEvent(new window.Event('change', { bubbles: true }));
  }
}

function buildMapStoreProps(mapDef: MapDef, romLength: number) {
  const state = useMapStore.getState();
  const axes = resolveEffectiveMapAxes(mapDef, romLength);
  const diagnosticNotice = formatMapDiagnosticNotice(
    state.matrixConversionError,
    axes.xAxisNotice,
    axes.yAxisNotice
  );
  return {
    axes,
    diagnosticNotice,
    romSize: romLength,
  };
}

function makeAsymmetricFixtures() {
  const rom = new Uint8Array(256);
  // X_3x4 at 0x80: [100, 200, 300, 400] (u16 LE)
  for (const [i, val] of [100, 200, 300, 400].entries()) {
    rom[0x80 + i * 2] = val & 0xff;
    rom[0x80 + i * 2 + 1] = (val >> 8) & 0xff;
  }
  // Y_3x4 at 0x90: [10, 20, 30] (u8)
  rom.set([10, 20, 30], 0x90);
  // Z_3x4 row-major at 0x20
  const rm3x4 = [
    [1, 2, 3, 4],
    [5, 6, 7, 8],
    [9, 10, 11, 12],
  ];
  for (let r = 0; r < 3; r++) {
    for (let c = 0; c < 4; c++) {
      rom[0x20 + r * 4 + c] = rm3x4[r][c];
    }
  }
  // X_3x5 at 0xA0: [10, 20, 30, 40, 50] (u8)
  rom.set([10, 20, 30, 40, 50], 0xa0);
  // Y_3x5 at 0xB0: [1000, 2000, 3000] (u16 BE)
  for (const [i, val] of [1000, 2000, 3000].entries()) {
    rom[0xb0 + i * 2] = (val >> 8) & 0xff;
    rom[0xb0 + i * 2 + 1] = val & 0xff;
  }
  // Z_3x5 column-major at 0x40
  const cm3x5 = [
    [11, 12, 13, 14, 15],
    [21, 22, 23, 24, 25],
    [31, 32, 33, 34, 35],
  ];
  for (let r = 0; r < 3; r++) {
    for (let c = 0; c < 5; c++) {
      rom[0x40 + c * 3 + r] = cm3x5[r][c];
    }
  }

  const map3x4: MapDef = {
    id: 'asym_3x4',
    name: 'Fuel 3x4',
    category: 'Fuel',
    address: 0x20,
    rows: 3,
    cols: 4,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: 'mg', decimals: 0 },
    x_axis: {
      address: 0x80,
      length: 4,
      dtype: 'u16',
      endian: 'little',
      scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
      source: 'internal_pure',
      provenance: 'rom_backed',
    },
    y_axis: {
      address: 0x90,
      length: 3,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: 'X', unit: '%', decimals: 0 },
      source: 'internal_pure',
      provenance: 'rom_backed',
    },
  };

  const map3x5: MapDef = {
    id: 'asym_3x5',
    name: 'Spark 3x5 CM',
    category: 'Ignition',
    address: 0x40,
    rows: 3,
    cols: 5,
    dtype: 'u8',
    endian: 'big',
    column_major: true,
    scaling: { equation: 'X', unit: 'deg', decimals: 0 },
    x_axis: {
      address: 0xa0,
      length: 5,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: 'X', unit: '%', decimals: 0 },
      source: 'internal_pure',
      provenance: 'rom_backed',
    },
    y_axis: {
      address: 0xb0,
      length: 3,
      dtype: 'u16',
      endian: 'big',
      scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
      source: 'internal_pure',
      provenance: 'rom_backed',
    },
  };

  return { rom, map3x4, map3x5 };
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
