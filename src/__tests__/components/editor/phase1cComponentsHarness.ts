// Shared fixture/harness context for the Phase 1C component suite.
//
// The suite is split across `phase1cComponents.test.ts` (A–D) and
// `phase1cComponentsEfG.test.ts` (E–G) to hold each file inside the project
// line budget. Both files import from here, so the lazy component bindings,
// DOM environment, store reset hooks and fixture builders are defined once.

import { after, afterEach, before, beforeEach } from 'node:test';
import {
  flushAct,
  flushMicrotasks,
  mountComponent,
  registerTsxLoaderHooks,
  setupDomEnvironment,
  type DomEnvironmentHandle,
  type MountedComponentHandle,
} from '../../../testUtils/reactDomHarness.ts';
import { type MapStoreState } from '../../../stores/mapStoreState.ts';
import { formatMapDiagnosticNotice, resolveEffectiveMapAxes } from '../../../lib/matrixRom.ts';
import type { MapDef } from '../../../types/kivi.ts';
import type { HeatmapTableProps } from '../../../components/editor/HeatmapTable.tsx';
import type { HeatmapToolbarProps } from '../../../components/editor/heatmap/HeatmapToolbar.tsx';
import type { Surface3DViewProps } from '../../../components/editor/Surface3DView.tsx';
import type { ScalarFlagEditorProps } from '../../../components/editor/ScalarFlagEditor.tsx';
import type { WorkspaceTabContentProps } from '../../../components/workspace/WorkspaceTabContent.tsx';
import type { MultiRomCompareModalProps } from '../../../components/modals/MultiRomCompareModal.tsx';
import type { UseMapMatrixResult } from '../../../hooks/useMapMatrix.ts';

export let ReactMod: typeof import('react');
export let HeatmapTable: React.FC<HeatmapTableProps>;
export let HeatmapToolbar: React.FC<HeatmapToolbarProps>;
export let Surface3DView: React.FC<Surface3DViewProps>;
export let ScalarFlagEditor: React.FC<ScalarFlagEditorProps>;
export let WorkspaceTabContent: React.FC<WorkspaceTabContentProps>;
export let MultiRomCompareModal: React.FC<MultiRomCompareModalProps>;
export let useMapMatrixHook: (mapDef?: MapDef) => UseMapMatrixResult;
export let useMapStore: {
  <T>(selector: (state: MapStoreState) => T): T;
  getState: () => MapStoreState;
  setState: (partial: Partial<MapStoreState>) => void;
  subscribe: (listener: () => void) => () => void;
};

export let dom: DomEnvironmentHandle | null = null;
export const activeMounts: MountedComponentHandle[] = [];
/** Exported `mountComponent`; a tracked wrapper lives in each test file. */
export { mountComponent };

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

export async function selectAndExtract(id: string): Promise<void> {
  await flushAct(async () => {
    await flushMicrotasks();
    const st = useMapStore.getState();
    st.selectMap(id);
    const m = useMapStore.getState().maps.find((x) => x.id === id);
    if (m) await useMapStore.getState().extractMatrix(m);
  });
}

export function setControlValue(el: HTMLInputElement | HTMLSelectElement, nextVal: string): void {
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

export function buildMapStoreProps(mapDef: MapDef, romLength: number) {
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

export function makeAsymmetricFixtures() {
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
