import { after, afterEach, before, beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import type { ReactNode } from 'react';
import {
  assertElementAbsent,
  flushAct,
  installMockTauriIpc,
  mountComponent,
  queryText,
  registerTsxLoaderHooks,
  setupDomEnvironment,
  type DomEnvironmentHandle,
  type MockTauriIpcHandle,
  type MountedComponentHandle,
} from '../../../testUtils/reactDomHarness.ts';
import type { BinaryHashes, MapDef, ValueLookupTableDef } from '../../../types/kivi.ts';
import type { MapStoreState } from '../../../stores/mapStoreState.ts';
import type { WorkspaceTabContentProps } from '../../../components/workspace/WorkspaceTabContent.tsx';
import type { Surface3DViewProps } from '../../../components/editor/Surface3DView.tsx';

interface Deferred<T> {
  promise: Promise<T>;
  resolve: (value: T) => void;
  reject: (err: Error) => void;
}

function createDeferred<T>(): Deferred<T> {
  let resolve!: (value: T) => void;
  let reject!: (err: Error) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

interface StructuredSurfaceError {
  code: string;
  detail: string;
  meta: { cell: [number, number]; op: string };
  cause?: Error;
}

let ReactMod: typeof import('react');
let WorkspaceTabContent: React.FC<WorkspaceTabContentProps>;
let Surface3DView: React.FC<Surface3DViewProps>;
let computeHashesLocal: (bytes: Uint8Array) => BinaryHashes;
let extractMatrixWithStatusFromRom: (
  rom: Uint8Array,
  map: MapDef
) => {
  matrix: number[][];
  engineeringMatrix: Array<Array<number | null>>;
  rawMatrix: number[][];
  failedCells: Array<[number, number]>;
  conversionError: string | null;
};
let hydrateMapsAxesFromRom: (maps: MapDef[], rom: Uint8Array) => MapDef[];
let useMapStore: {
  <T>(selector: (state: MapStoreState) => T): T;
  getState: () => MapStoreState;
  setState: (partial: Partial<MapStoreState>) => void;
};

let dom: DomEnvironmentHandle | null = null;
const activeMounts: MountedComponentHandle[] = [];
const activeIpcs: MockTauriIpcHandle[] = [];
let unhandledRejections: unknown[] = [];
const onUnhandledRejection = (reason: unknown) => {
  unhandledRejections.push(reason);
};

async function drainMicrotasks(rounds = 24): Promise<void> {
  for (let i = 0; i < rounds; i++) {
    await Promise.resolve();
  }
}

async function flushMicrotasks(rounds = 24): Promise<void> {
  await flushAct(async () => {
    await drainMicrotasks(rounds);
  });
}

before(async () => {
  dom = setupDomEnvironment();
  registerTsxLoaderHooks();
  process.on('unhandledRejection', onUnhandledRejection);

  const proto = window.HTMLElement.prototype as unknown as {
    setPointerCapture?: (pointerId: number) => void;
    releasePointerCapture?: (pointerId: number) => void;
  };
  if (typeof proto.setPointerCapture !== 'function') {
    proto.setPointerCapture = () => {};
  }
  if (typeof proto.releasePointerCapture !== 'function') {
    proto.releasePointerCapture = () => {};
  }

  ReactMod = await import('react');
  const storeMod = await import('../../../stores/useMapStore.ts');
  useMapStore = storeMod.useMapStore;
  computeHashesLocal = (await import('../../../lib/bridge/windowBridge.ts')).computeHashesLocal;
  extractMatrixWithStatusFromRom = (await import('../../../lib/matrixRom.ts')).extractMatrixWithStatusFromRom;
  hydrateMapsAxesFromRom = (await import('../../../lib/xdfParser.ts')).hydrateMapsAxesFromRom;
  WorkspaceTabContent = (await import('../../../components/workspace/WorkspaceTabContent.tsx')).WorkspaceTabContent;
  Surface3DView = (await import('../../../components/editor/Surface3DView.tsx')).Surface3DView;
});

beforeEach(() => {
  unhandledRejections = [];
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
  while (activeIpcs.length > 0) {
    activeIpcs.pop()?.restore();
  }
  if (typeof document !== 'undefined') {
    document.body.innerHTML = '';
  }
  dom?.canvasLog.clear();
  useMapStore.getState().reset();
  assert.equal(
    unhandledRejections.length,
    0,
    `Expected zero unhandled rejections, observed: ${unhandledRejections.map((r) => String(r)).join('; ')}`
  );
});

after(async () => {
  process.off('unhandledRejection', onUnhandledRejection);
  useMapStore.getState().reset();
  if (dom) {
    await dom.teardown();
    dom = null;
  }
});

async function mountTracked(element: ReactNode): Promise<MountedComponentHandle> {
  const rawHandle = await mountComponent(element);
  const trackedHandle: MountedComponentHandle = {
    container: rawHandle.container,
    rerender: rawHandle.rerender,
    async unmount() {
      const idx = activeMounts.indexOf(trackedHandle);
      if (idx !== -1) {
        activeMounts.splice(idx, 1);
      }
      await rawHandle.unmount();
    },
  };
  activeMounts.push(trackedHandle);
  return trackedHandle;
}

function setInputValue(el: HTMLInputElement, nextVal: string): void {
  const valueSetter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value')?.set;
  if (valueSetter) {
    valueSetter.call(el, nextVal);
  } else {
    el.value = nextVal;
  }
  el.dispatchEvent(new window.Event('input', { bubbles: true }));
  el.dispatchEvent(new window.Event('change', { bubbles: true }));
}

function makeScalarMap(overrides: Partial<MapDef> = {}): MapDef {
  return {
    id: 'scalar_rev',
    name: 'Rev Limiter',
    category: 'Limiters',
    address: 0x10,
    rows: 1,
    cols: 1,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: 'rpm', decimals: 0 },
    ...overrides,
  };
}

function makeSibling2dMap(overrides: Partial<MapDef> = {}): MapDef {
  return {
    id: 'table_fuel_2x2',
    name: 'Fuel 2x2',
    category: 'Fuel',
    address: 0x20,
    rows: 2,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: 'mg', decimals: 0 },
    x_axis: {
      length: 2,
      address: 0x40,
      dtype: 'u8',
      endian: 'little',
      source: 'internal_pure',
      provenance: 'rom_backed',
      values: [10, 20],
      scaling: { equation: 'X', unit: 'rpm', decimals: 0 },
      labels_from_rom: true,
    },
    y_axis: {
      length: 2,
      address: 0x50,
      dtype: 'u8',
      endian: 'little',
      source: 'internal_pure',
      provenance: 'rom_backed',
      values: [30, 40],
      scaling: { equation: 'X', unit: '%', decimals: 0 },
      labels_from_rom: true,
    },
    ...overrides,
  };
}

class SimulatedG1131Backend {
  public readonly originalRom: Uint8Array;
  public currentRom: Uint8Array;
  public readonly maps: MapDef[];
  public undoStack: Array<{ label: string; writes: Array<{ offset: number; oldByte: number; newByte: number }> }> = [];
  public redoStack: Array<{ label: string; writes: Array<{ offset: number; oldByte: number; newByte: number }> }> = [];
  public nextPatchHandler:
    | ((mapDef: MapDef, edits: Array<{ row: number; col: number; value: number }>) => Promise<boolean> | boolean)
    | null = null;
  public nextExtractForMapId: Map<
    string,
    () => Promise<{
      matrix: number[][];
      engineering_matrix: number[][];
      raw_matrix: number[][];
      failed_cells: Array<[number, number]>;
      conversion_error: string | null;
    }>
  > = new Map();

  constructor(romSize: number, maps: MapDef[], seedBytes: Array<[number, number]>) {
    this.originalRom = new Uint8Array(romSize);
    for (const [offset, byte] of seedBytes) {
      this.originalRom[offset] = byte & 0xff;
    }
    this.currentRom = new Uint8Array(this.originalRom);
    this.maps = hydrateMapsAxesFromRom(maps, this.currentRom);
  }

  undoStatus() {
    const rev = this.undoStack.length + this.redoStack.length + 1;
    return {
      can_undo: this.undoStack.length > 0,
      can_redo: this.redoStack.length > 0,
      undo_count: this.undoStack.length,
      redo_count: this.redoStack.length,
      last_label: this.undoStack.length > 0 ? this.undoStack[this.undoStack.length - 1].label : null,
      revision: rev,
    };
  }

  private extractMatrixFor(auth: MapDef, buf: Uint8Array): number[][] {
    const matrix: number[][] = [];
    for (let r = 0; r < auth.rows; r++) {
      const row: number[] = [];
      for (let c = 0; c < auth.cols; c++) {
        row.push(buf[auth.address + r * auth.cols + c] ?? 0);
      }
      matrix.push(row);
    }
    return matrix;
  }

  install(): MockTauriIpcHandle {
    const handle = installMockTauriIpc(async (cmd, args) => {
      if (cmd === 'plugin:event|listen' || cmd === 'plugin:event|unlisten' || cmd === 'plugin:event|emit') {
        return null;
      }
      if (cmd === 'sync_workspace_maps') {
        return null;
      }
      if (cmd === 'hydrate_workspace_axes') {
        const incoming = (args.maps as MapDef[]) ?? this.maps;
        return hydrateMapsAxesFromRom(incoming, this.currentRom);
      }
      const targetMap = (args.mapDef ?? args.map_def) as MapDef | undefined;
      if (cmd === 'extract_map_matrix_with_status' && targetMap) {
        const custom = this.nextExtractForMapId.get(targetMap.id);
        if (custom) {
          this.nextExtractForMapId.delete(targetMap.id);
          return await custom();
        }
        const extracted = extractMatrixWithStatusFromRom(this.currentRom, targetMap);
        return {
          matrix: extracted.matrix,
          engineering_matrix: extracted.engineeringMatrix,
          raw_matrix: extracted.rawMatrix,
          failed_cells: extracted.failedCells,
          conversion_error: extracted.conversionError,
        };
      }
      if (cmd === 'extract_original_map_matrix' && targetMap) {
        const auth = this.maps.find((m) => m.id === targetMap.id) ?? targetMap;
        return this.extractMatrixFor(auth, this.originalRom);
      }
      if (cmd === 'patch_map_cells' && targetMap) {
        const edits = (args.edits as Array<{ row: number; col: number; value: number }>) ?? [];
        const custom = this.nextPatchHandler;
        this.nextPatchHandler = null;
        if (custom) {
          const allow = await custom(targetMap, edits);
          if (!allow) throw new Error(`Rejected ${cmd}`);
        }
        const auth = this.maps.find((m) => m.id === targetMap.id) ?? targetMap;
        const writes: Array<{ offset: number; oldByte: number; newByte: number }> = [];
        for (const edit of edits) {
          const off = auth.address + edit.row * auth.cols + edit.col;
          const oldByte = this.currentRom[off];
          const nextByte = Math.max(0, Math.min(255, Math.round(edit.value))) & 0xff;
          if (oldByte !== nextByte) {
            this.currentRom[off] = nextByte;
            writes.push({ offset: off, oldByte, newByte: nextByte });
          }
        }
        if (writes.length > 0) {
          this.undoStack.push({
            label: (args.label as string | undefined) ?? `Edit ${auth.name}`,
            writes,
          });
          this.redoStack.length = 0;
        }
        return {
          hashes: computeHashesLocal(this.currentRom),
          applied_cells: edits.length,
          changed_bytes: writes.length,
          undo: this.undoStatus(),
        };
      }
      if (cmd === 'undo_rom_edit') {
        const tx = this.undoStack.pop();
        if (!tx) {
          return { applied: false, hashes: computeHashesLocal(this.currentRom), undo: this.undoStatus() };
        }
        for (const w of tx.writes) {
          this.currentRom[w.offset] = w.oldByte;
        }
        this.redoStack.push(tx);
        return { applied: true, hashes: computeHashesLocal(this.currentRom), undo: this.undoStatus() };
      }
      return null;
    });
    activeIpcs.push(handle);
    return handle;
  }

  seedStore(
    selectedMapId: string | null,
    lookupTables: ValueLookupTableDef[] = []
  ): void {
    const first = selectedMapId ? this.maps.find((m) => m.id === selectedMapId) ?? null : null;
    const mat = first ? this.extractMatrixFor(first, this.currentRom) : null;
    const stockMat = first ? this.extractMatrixFor(first, this.originalRom) : null;
    const hashes = computeHashesLocal(this.currentRom);
    useMapStore.setState({
      isDesktop: true,
      romLoaded: true,
      romSize: this.currentRom.length,
      romData: null,
      originalRomData: null,
      hashes,
      activeDocId: 'doc-1',
      romDocuments: [
        {
          id: 'doc-1',
          label: 'TestECU.bin',
          file_path: null,
          loaded: true,
          size: this.currentRom.length,
          sha256: hashes.sha256,
          md5: hashes.md5,
          base_address: null,
          map_count: this.maps.length,
          is_active: true,
          undo: this.undoStatus(),
        },
      ],
      romRevision: 1,
      workspaceRevision: 1,
      mapsRevision: 1,
      maps: this.maps,
      xdfLookupTables: lookupTables,
      selectedMapId,
      activeMatrix: mat,
      engineeringMatrix: mat ? mat.map((r) => [...r]) : null,
      baseMatrix: stockMat,
      rawMatrix: mat ? mat.map((r) => [...r]) : null,
      matrixConversionError: null,
      undoStatus: this.undoStatus(),
    });
  }
}

function getScalarInput(container: HTMLElement): HTMLInputElement {
  const el = container.querySelector('input[aria-label="Scalar parameter value"]') as HTMLInputElement | null;
  assert.ok(el, 'expected scalar value input inside ScalarFlagEditor');
  return el;
}

function getApplyButton(container: HTMLElement): HTMLButtonElement {
  const btn = container.querySelector('button[type="submit"]') as HTMLButtonElement | null;
  assert.ok(btn, 'expected Apply submit button');
  return btn;
}

function getIncrementButton(container: HTMLElement): HTMLButtonElement {
  const btn = container.querySelector('button[aria-label="Increment scalar value"]') as HTMLButtonElement | null;
  assert.ok(btn, 'expected Increment scalar button');
  return btn;
}

function renderSecondaryTab(mapDef: MapDef) {
  return ReactMod.createElement(WorkspaceTabContent, {
    tab: { id: 'tab-scalar', kind: 'map-table', title: mapDef.name, mapId: mapDef.id },
    mapDef,
  });
}

test('G11.3.1-A [Mounted ScalarFlagEditor]: definition identity invalidates all material flag/lookup/range changes without breaking unchanged, value-only, or pending-write isolation', async () => {
  const lookupTables: ValueLookupTableDef[] = [
    { id: 'lk_a', title: 'Mode A', entries: [{ input: '60', output: 'Off' }, { input: '70', output: 'On' }] },
    { id: 'lk_b', title: 'Mode B', entries: [{ input: '60', output: 'Eco' }, { input: '80', output: 'Sport' }] },
    { id: 'a|b', title: 'Delim', entries: [{ input: '60', output: 'Delim' }] },
    { id: 'a', title: 'Short', entries: [{ input: '60', output: 'Short' }] },
  ];
  let currentDef = makeScalarMap({
    id: 'sec_scalar',
    name: 'Sec Scalar',
    address: 0x10,
    min_val: 0,
    max_val: 200,
    use_low_range: true,
    use_high_range: true,
    lookup_ref_id: 'lk_a',
    disable_arbitrary_input: false,
  });
  const sibling = makeSibling2dMap({ id: 'sib_2d', name: 'Sibling 2D', address: 0x20 });
  const backend = new SimulatedG1131Backend(
    256,
    [sibling, currentDef],
    [
      [0x10, 60],
      [0x20, 1],
      [0x21, 2],
      [0x22, 3],
      [0x23, 4],
      [0x40, 10],
      [0x41, 20],
      [0x50, 30],
      [0x51, 40],
    ]
  );
  backend.install();
  backend.seedStore(sibling.id, lookupTables);

  const mount = await mountTracked(renderSecondaryTab(currentDef));
  await flushMicrotasks();
  assert.equal(getScalarInput(mount.container).value, '60');

  const triggerFailedScalarWrite = async (targetVal: string, errorMessage: string) => {
    backend.nextPatchHandler = async () => {
      throw new Error(errorMessage);
    };
    await flushAct(async () => {
      setInputValue(getScalarInput(mount.container), targetVal);
    });
    await flushAct(async () => {
      getApplyButton(mount.container).click();
      await drainMicrotasks();
    });
    assert.match(
      queryText(mount.container, '[data-testid="scalar-write-error"]') ?? '',
      /\[path\]|Rejected|blocked/i
    );
  };

  const applyDefAndRerender = async (nextDef: MapDef) => {
    currentDef = nextDef;
    await flushAct(async () => {
      await useMapStore.getState().updateMapDef(nextDef);
      await drainMicrotasks();
    });
    await mount.rerender(renderSecondaryTab(nextDef));
    await flushMicrotasks();
  };

  // 1. All 6 material property transitions must invalidate an active write error banner
  const materialTransitions: Array<{ label: string; mutate: (d: MapDef) => MapDef }> = [
    {
      label: 'disable_arbitrary_input: false -> true',
      mutate: (d) => ({ ...d, disable_arbitrary_input: true }),
    },
    {
      label: 'disable_arbitrary_input: true -> false',
      mutate: (d) => ({ ...d, disable_arbitrary_input: false }),
    },
    {
      label: 'lookup_ref_id: lk_a -> lk_b',
      mutate: (d) => ({ ...d, lookup_ref_id: 'lk_b' }),
    },
    {
      label: 'lookup_ref_id: lk_b -> null',
      mutate: (d) => ({ ...d, lookup_ref_id: null }),
    },
    {
      label: 'lookup_ref_id: null -> a|b',
      mutate: (d) => ({ ...d, lookup_ref_id: 'a|b' }),
    },
    {
      label: 'lookup_ref_id delimiter isolation: a|b -> a',
      mutate: (d) => ({ ...d, lookup_ref_id: 'a' }),
    },
    {
      label: 'min_val: 0 -> null (must distinguish zero from null)',
      mutate: (d) => ({ ...d, min_val: null }),
    },
    {
      label: 'min_val: null -> 10',
      mutate: (d) => ({ ...d, min_val: 10 }),
    },
    {
      label: 'min_val: 10 -> 0',
      mutate: (d) => ({ ...d, min_val: 0 }),
    },
    {
      label: 'max_val: 200 -> 0',
      mutate: (d) => ({ ...d, max_val: 0 }),
    },
    {
      label: 'max_val: 0 -> null (must distinguish zero from null)',
      mutate: (d) => ({ ...d, max_val: null }),
    },
    {
      label: 'max_val: null -> 200',
      mutate: (d) => ({ ...d, max_val: 200 }),
    },
    {
      label: 'use_low_range: true -> false',
      mutate: (d) => ({ ...d, use_low_range: false }),
    },
    {
      label: 'use_low_range: false -> undefined',
      mutate: (d) => {
        const copy = { ...d };
        delete copy.use_low_range;
        return copy;
      },
    },
    {
      label: 'use_low_range: undefined -> true',
      mutate: (d) => ({ ...d, use_low_range: true }),
    },
    {
      label: 'use_high_range: true -> false',
      mutate: (d) => ({ ...d, use_high_range: false }),
    },
    {
      label: 'use_high_range: false -> true',
      mutate: (d) => ({ ...d, use_high_range: true }),
    },
  ];

  // Clear lookup_ref_id so freeform input stays editable throughout range checks except after disable_arbitrary_input -> true
  for (const step of materialTransitions) {
    // Wait: while disable_arbitrary_input is true and lookup_ref_id is set, freeform input is locked,
    // so use Increment button instead when freeform Apply is locked, or test disable_arbitrary_input via Increment?
    // Even cleaner: when freeform input is disabled (after false -> true), Revert or direct Apply would be locked,
    // so if lookup_ref_id is cleared before disable_arbitrary_input check or if we trigger write via store/select?
    // Let's check: when disable_arbitrary_input is true AND lookupTable is present, ScalarLookupSelect IS enabled!
    // Changing lookup select to '70' triggers commitScaledGuarded -> runObservedWrite cleanly!
    const lookupSelect = mount.container.querySelector('[data-testid="scalar-lookup-select"]') as HTMLSelectElement | null;
    if (getApplyButton(mount.container).disabled && lookupSelect) {
      backend.nextPatchHandler = async () => {
        throw new Error('Write blocked at /root/secret/ecu.bin');
      };
      await flushAct(async () => {
        const setter = Object.getOwnPropertyDescriptor(window.HTMLSelectElement.prototype, 'value')?.set;
        setter?.call(lookupSelect, '70');
        lookupSelect.dispatchEvent(new window.Event('change', { bubbles: true }));
        await drainMicrotasks();
      });
      assert.match(
        queryText(mount.container, '[data-testid="scalar-write-error"]') ?? '',
        /Write blocked at \[path\]/,
        `Expected error banner before [${step.label}]`
      );
    } else {
      await triggerFailedScalarWrite('65', 'Write blocked at /root/secret/ecu.bin');
    }

    const next = step.mutate(currentDef);
    await applyDefAndRerender(next);
    assertElementAbsent(
      mount.container,
      '[data-testid="scalar-write-error"]',
      `Material transition [${step.label}] must clear stale write error banner`
    );
  }

  // 2. Unchanged / normalized non-material updates MUST NOT clear active error
  const undefBaselineDef = makeScalarMap({
    id: 'sec_scalar',
    name: 'Sec Scalar',
    address: 0x10,
    scaling: { equation: 'X', unit: 'rpm', decimals: 0 },
  });
  await applyDefAndRerender(undefBaselineDef);
  await triggerFailedScalarWrite('66', 'Unchanged def error at /tmp/ecu.bin');

  // 2a. Identical rerender
  await mount.rerender(renderSecondaryTab({ ...undefBaselineDef }));
  await flushMicrotasks();
  assert.match(
    queryText(mount.container, '[data-testid="scalar-write-error"]') ?? '',
    /Unchanged def error at \[path\]/,
    'Identical definition rerender must keep active error'
  );

  // 2b. MapPropertiesModal-normalized undefined -> null / false / '' on description edit
  await applyDefAndRerender({
    ...undefBaselineDef,
    name: 'Sec Scalar Renamed',
    description: 'Note updated only',
    lookup_ref_id: null,
    disable_arbitrary_input: false,
    min_val: null,
    max_val: null,
  });
  assert.match(
    queryText(mount.container, '[data-testid="scalar-write-error"]') ?? '',
    /Unchanged def error at \[path\]/,
    'Normalized description-only edit must keep active error'
  );

  // 2c. Sibling map updateMapDef
  await flushAct(async () => {
    await useMapStore.getState().updateMapDef({
      ...sibling,
      scaling: { ...sibling.scaling, equation: 'X * 2' },
    });
    await drainMicrotasks();
  });
  assert.match(
    queryText(mount.container, '[data-testid="scalar-write-error"]') ?? '',
    /Unchanged def error at \[path\]/,
    'Sibling map definition update must keep active error'
  );

  // 3. Genuine value-only update lifecycle (same definition):
  // Sibling ROM edit preserves error; real scalar Undo clears error; cancelled extract(N) preserves Write B error
  await flushAct(async () => {
    await useMapStore.getState().patchActiveMapCells(sibling, [{ row: 0, col: 0, value: 99 }]);
    await drainMicrotasks();
  });
  assert.match(
    queryText(mount.container, '[data-testid="scalar-write-error"]') ?? '',
    /Unchanged def error at \[path\]/,
    'Sibling ROM edit must keep active error'
  );

  // Genuine Write A -> Write B fail with cancelled extract(N) under unchanged definition -> preserves error -> Undo clears it
  const writeADef = createDeferred<boolean>();
  const writeBDef = createDeferred<boolean>();
  const cancelledExtractN = createDeferred<{
    matrix: number[][];
    engineering_matrix: number[][];
    raw_matrix: number[][];
    failed_cells: Array<[number, number]>;
    conversion_error: string | null;
  }>();
  const extractNPlus1 = createDeferred<{
    matrix: number[][];
    engineering_matrix: number[][];
    raw_matrix: number[][];
    failed_cells: Array<[number, number]>;
    conversion_error: string | null;
  }>();
  let patchNum = 0;
  backend.nextPatchHandler = (_m, edits) => {
    patchNum += 1;
    if (patchNum === 1) {
      backend.nextPatchHandler = () => writeBDef.promise;
      backend.nextExtractForMapId.set(currentDef.id, () => cancelledExtractN.promise);
      void edits;
      return writeADef.promise;
    }
    return writeBDef.promise;
  };
  await flushAct(async () => {
    setInputValue(getScalarInput(mount.container), '75');
  });
  await flushAct(async () => {
    getApplyButton(mount.container).click();
    await Promise.resolve();
  });
  await flushAct(async () => {
    setInputValue(getScalarInput(mount.container), '85');
  });
  await flushAct(async () => {
    getApplyButton(mount.container).click();
    await Promise.resolve();
  });
  await flushAct(async () => {
    writeADef.resolve(true);
    writeBDef.reject(new Error('Write B failed at /tmp/race.bin'));
    await drainMicrotasks();
  });
  assert.match(queryText(mount.container, '[data-testid="scalar-write-error"]') ?? '', /Write B failed at \[path\]/);

  backend.nextExtractForMapId.set(currentDef.id, () => extractNPlus1.promise);
  await flushAct(async () => {
    await useMapStore.getState().patchActiveMapCells(sibling, [{ row: 0, col: 0, value: 88 }]);
    await drainMicrotasks();
  });
  await flushAct(async () => {
    extractNPlus1.resolve({
      matrix: [[75]],
      engineering_matrix: [[75]],
      raw_matrix: [[75]],
      failed_cells: [],
      conversion_error: null,
    });
    await drainMicrotasks();
  });
  assert.match(
    queryText(mount.container, '[data-testid="scalar-write-error"]') ?? '',
    /Write B failed at \[path\]/,
    'Value-only deferred extraction sync under same definition must keep Write B error'
  );

  // First Undo reverts sibling edit (value of scalar remains 75, so Write B error remains visible)
  await flushAct(async () => {
    await useMapStore.getState().undoEdit();
    await drainMicrotasks();
  });
  assert.equal(getScalarInput(mount.container).value, '75');
  assert.match(queryText(mount.container, '[data-testid="scalar-write-error"]') ?? '', /Write B failed at \[path\]/);

  // Second Undo reverts the scalar itself (75 -> 60), clearing the error
  await flushAct(async () => {
    await useMapStore.getState().undoEdit();
    await drainMicrotasks();
  });
  assert.equal(getScalarInput(mount.container).value, '60');
  assertElementAbsent(mount.container, '[data-testid="scalar-write-error"]');

  // 4. Pending write from old definition D1 settling AFTER D1 -> D2 transition MUST NOT resurrect old D1 error
  const d1PendingWrite = createDeferred<boolean>();
  backend.nextPatchHandler = () => d1PendingWrite.promise;
  await flushAct(async () => {
    getIncrementButton(mount.container).click();
    await Promise.resolve();
  });
  // Before D1 write settles, change definition D1 -> D2 (min_val: null -> 15)
  await applyDefAndRerender({ ...currentDef, min_val: 15 });
  await flushAct(async () => {
    d1PendingWrite.reject(new Error('Stale D1 error from /root/d1.bin'));
    await drainMicrotasks();
  });
  assertElementAbsent(
    mount.container,
    '[data-testid="scalar-write-error"]',
    'Pending write rejection from superseded definition D1 must NOT resurrect error on D2'
  );

  // 5. Deferred sync settling AFTER D2 -> D3 transition MUST NOT resurrect an error from D2
  const d2WriteA = createDeferred<boolean>();
  const d2WriteB = createDeferred<boolean>();
  const d2StaleExtract = createDeferred<{
    matrix: number[][];
    engineering_matrix: number[][];
    raw_matrix: number[][];
    failed_cells: Array<[number, number]>;
    conversion_error: string | null;
  }>();
  let d2Count = 0;
  backend.nextPatchHandler = () => {
    d2Count += 1;
    if (d2Count === 1) {
      backend.nextPatchHandler = () => d2WriteB.promise;
      backend.nextExtractForMapId.set(currentDef.id, () => d2StaleExtract.promise);
      return d2WriteA.promise;
    }
    return d2WriteB.promise;
  };
  await flushAct(async () => {
    setInputValue(getScalarInput(mount.container), '72');
  });
  await flushAct(async () => {
    getApplyButton(mount.container).click();
    await Promise.resolve();
  });
  await flushAct(async () => {
    setInputValue(getScalarInput(mount.container), '79');
  });
  await flushAct(async () => {
    getApplyButton(mount.container).click();
    await Promise.resolve();
  });
  await flushAct(async () => {
    d2WriteA.resolve(true);
    d2WriteB.reject(new Error('D2 error at /root/d2.bin'));
    await drainMicrotasks();
  });
  assert.match(queryText(mount.container, '[data-testid="scalar-write-error"]') ?? '', /D2 error at \[path\]/);

  // Update definition D2 -> D3 (lookup_ref_id: null -> 'lk_b') before deferred extract resolves
  await applyDefAndRerender({ ...currentDef, lookup_ref_id: 'lk_b' });
  assertElementAbsent(mount.container, '[data-testid="scalar-write-error"]');
  await flushAct(async () => {
    d2StaleExtract.resolve({
      matrix: [[72]],
      engineering_matrix: [[72]],
      raw_matrix: [[72]],
      failed_cells: [],
      conversion_error: null,
    });
    await drainMicrotasks();
  });
  assertElementAbsent(
    mount.container,
    '[data-testid="scalar-write-error"]',
    'Deferred extraction settling after D2 -> D3 transition must NOT resurrect D2 error'
  );

  // Fresh write failure under D3 still surfaces cleanly
  await triggerFailedScalarWrite('82', 'Fresh D3 failure at C:\\Users\\Tuner\\d3.bin');
  assert.equal(
    queryText(mount.container, '[data-testid="scalar-write-error"]'),
    'Fresh D3 failure at [path]'
  );
});

test('G11.3.1-B [Mounted Surface3DView]: Synchronous & asynchronous error paths sanitize consistently across keyboard & drag while preserving structured error logging', async () => {
  const capturedConsoleErrors: unknown[][] = [];
  const origConsoleError = console.error;
  console.error = (...args: unknown[]) => {
    capturedConsoleErrors.push(args);
  };

  try {
    const baseMatrix = [
      [10, 20],
      [30, 40],
    ];
    let patchMode: 'sync-posix' | 'sync-win' | 'sync-actionable' | 'sync-struct' | 'sync-false' | 'async-posix' | 'async-struct' | 'ok' =
      'ok';

    const makeProps = (usePatchCells: boolean): Surface3DViewProps => ({
      title: 'Fuel Surface 3D',
      tableId: usePatchCells ? 'surf_patch' : 'surf_matrix',
      matrix: baseMatrix,
      selectedRange: { minR: 0, maxR: 0, minC: 0, maxC: 0 },
      ...(usePatchCells
        ? {
            onPatchCells: () => {
              if (patchMode === 'sync-posix') {
                throw new Error('Write denied at /root/secret/ecu.bin offset 0x163594');
              }
              if (patchMode === 'sync-win') {
                throw new Error('Blocked C:\\Users\\Admin\\ECU Backups\\tune.BIN at 0x40');
              }
              if (patchMode === 'sync-actionable') {
                throw new Error('Cell range 0x10..0x18 exceeds ROM bounds (min/max clamp)');
              }
              if (patchMode === 'sync-struct') {
                const err: StructuredSurfaceError = {
                  code: 'E_SURF_RO',
                  detail: 'Blocked /home/dev/private/rom.bin at 0x20',
                  meta: { cell: [0, 0], op: '3D Scale +5%' },
                  cause: new Error('Backing D:\\ecu\\stock.bin locked'),
                };
                throw err;
              }
              if (patchMode === 'sync-false') {
                return false;
              }
              if (patchMode === 'async-posix') {
                const e = new Error(
                  'Async write failed for /root/secret/ecu.bin at 0x163594\n    at bridge (file:///src/bridge.ts:14:2)'
                );
                return Promise.reject(e);
              }
              if (patchMode === 'async-struct') {
                const err: StructuredSurfaceError = {
                  code: 'E_SURF_RO',
                  detail: 'Blocked /home/dev/private/rom.bin at 0x20',
                  meta: { cell: [0, 0], op: '3D Async' },
                  cause: new Error('Backing D:\\ecu\\stock.bin locked'),
                };
                return Promise.reject(err);
              }
              return Promise.resolve(true);
            },
          }
        : {
            onChangeMatrix: () => {
              if (patchMode === 'sync-posix') {
                throw new Error('Matrix sync denied at /tmp/secret/rom.bin offset 0x20');
              }
              if (patchMode === 'sync-win') {
                throw new Error('Matrix blocked D:\\ECU Backups\\my ecu.bin at 0x80');
              }
              if (patchMode === 'async-posix') {
                return Promise.reject(
                  new Error('Matrix async failed at C:\\Users\\Admin\\ECU Backups\\tune.BIN')
                );
              }
              return Promise.resolve(true);
            },
          }),
    });

    const mount = await mountTracked(ReactMod.createElement(Surface3DView, makeProps(true)));
    await flushMicrotasks();

    const triggerKeyOp = async (key = '%') => {
      const rootDiv = mount.container.firstElementChild as HTMLElement;
      await flushAct(async () => {
        rootDiv.dispatchEvent(new window.KeyboardEvent('keydown', { key, bubbles: true }));
        await drainMicrotasks();
      });
    };

    const triggerVertexDrag = async () => {
      const canvas = mount.container.querySelector('canvas') as HTMLCanvasElement;
      assert.ok(canvas, 'expected Surface3DView canvas element');
      await flushAct(async () => {
        canvas.dispatchEvent(
          new window.PointerEvent('pointerdown', {
            bubbles: true,
            button: 0,
            altKey: true,
            pointerId: 1,
            clientX: 110,
            clientY: 69,
          })
        );
      });
      await flushAct(async () => {
        canvas.dispatchEvent(
          new window.PointerEvent('pointermove', {
            bubbles: true,
            button: 0,
            altKey: true,
            pointerId: 1,
            clientX: 110,
            clientY: 20,
          })
        );
      });
      await flushAct(async () => {
        canvas.dispatchEvent(
          new window.PointerEvent('pointerup', {
            bubbles: true,
            button: 0,
            altKey: true,
            pointerId: 1,
            clientX: 110,
            clientY: 20,
          })
        );
        await drainMicrotasks();
      });
    };

    // 1. Sync throw with POSIX path (keyboard & vertex drag)
    patchMode = 'sync-posix';
    await triggerKeyOp('%');
    const syncPosixText = queryText(mount.container, '[data-testid="surface3d-write-error"]');
    assert.equal(syncPosixText, 'Write denied at [path] offset 0x163594');
    assert.equal(syncPosixText?.includes('/root/secret/ecu.bin'), false);

    // Clear error on successful op
    patchMode = 'ok';
    await triggerKeyOp('+');
    assertElementAbsent(mount.container, '[data-testid="surface3d-write-error"]');

    // Vertex drag sync POSIX failure
    patchMode = 'sync-posix';
    await triggerVertexDrag();
    assert.equal(
      queryText(mount.container, '[data-testid="surface3d-write-error"]'),
      'Write denied at [path] offset 0x163594'
    );

    // 2. Sync throw with Windows path
    patchMode = 'sync-win';
    await triggerKeyOp('%');
    const syncWinText = queryText(mount.container, '[data-testid="surface3d-write-error"]');
    assert.equal(syncWinText, 'Blocked [path] at 0x40');
    assert.equal(syncWinText?.includes('C:\\Users'), false);
    assert.equal(syncWinText?.includes('tune.BIN'), false);

    // 3. Normal actionable error message preserved
    patchMode = 'sync-actionable';
    await triggerKeyOp('%');
    assert.equal(
      queryText(mount.container, '[data-testid="surface3d-write-error"]'),
      'Cell range 0x10..0x18 exceeds ROM bounds (min/max clamp)'
    );

    // 4. Synchronous false return never swallowed as success
    patchMode = 'sync-false';
    await triggerKeyOp('%');
    assert.equal(
      queryText(mount.container, '[data-testid="surface3d-write-error"]'),
      'Operation was rejected and did not modify the ROM'
    );

    // 5. Async rejection obeys identical sanitization contract (paths + JS stack trace removed)
    patchMode = 'async-posix';
    await triggerKeyOp('%');
    const asyncPosixText = queryText(mount.container, '[data-testid="surface3d-write-error"]');
    assert.equal(asyncPosixText, 'Async write failed for [path] at 0x163594');
    assert.equal(asyncPosixText?.includes('bridge.ts'), false);

    // 6. Structured write error on BOTH sync throw & async rejection preserves raw object in console.error while sanitizing UI
    capturedConsoleErrors.length = 0;
    patchMode = 'sync-struct';
    await triggerVertexDrag();
    assert.equal(
      queryText(mount.container, '[data-testid="surface3d-write-error"]'),
      'E_SURF_RO: Blocked [path] at 0x20: Backing [path] locked'
    );
    const syncLogged = capturedConsoleErrors[capturedConsoleErrors.length - 1]?.[1] as StructuredSurfaceError;
    assert.equal(syncLogged?.code, 'E_SURF_RO');
    assert.deepEqual(syncLogged?.meta, { cell: [0, 0], op: '3D Scale +5%' });
    assert.match(syncLogged?.cause?.message ?? '', /stock\.bin locked/);

    capturedConsoleErrors.length = 0;
    patchMode = 'async-struct';
    await triggerKeyOp('%');
    assert.equal(
      queryText(mount.container, '[data-testid="surface3d-write-error"]'),
      'E_SURF_RO: Blocked [path] at 0x20: Backing [path] locked'
    );
    const asyncLogged = capturedConsoleErrors[capturedConsoleErrors.length - 1]?.[1] as StructuredSurfaceError;
    assert.equal(asyncLogged?.code, 'E_SURF_RO');
    assert.deepEqual(asyncLogged?.meta, { cell: [0, 0], op: '3D Async' });
    assert.match(asyncLogged?.cause?.message ?? '', /stock\.bin locked/);

    // 7. onChangeMatrix fallback sync POSIX + Windows + async + recovery
    await mount.rerender(ReactMod.createElement(Surface3DView, makeProps(false)));
    await flushMicrotasks();

    patchMode = 'sync-posix';
    await triggerKeyOp('%');
    assert.equal(
      queryText(mount.container, '[data-testid="surface3d-write-error"]'),
      'Matrix sync denied at [path] offset 0x20'
    );

    patchMode = 'sync-win';
    await triggerVertexDrag();
    assert.equal(
      queryText(mount.container, '[data-testid="surface3d-write-error"]'),
      'Matrix blocked [path] at 0x80'
    );

    patchMode = 'async-posix';
    await triggerKeyOp('%');
    assert.equal(
      queryText(mount.container, '[data-testid="surface3d-write-error"]'),
      'Matrix async failed at [path]'
    );

    patchMode = 'ok';
    await triggerVertexDrag();
    assertElementAbsent(mount.container, '[data-testid="surface3d-write-error"]');
  } finally {
    console.error = origConsoleError;
  }
});
