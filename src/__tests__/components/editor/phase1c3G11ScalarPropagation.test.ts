import { after, afterEach, before, beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import type { ReactNode } from 'react';
import {
  flushAct,
  installMockTauriIpc,
  mountComponent,
  registerTsxLoaderHooks,
  setupDomEnvironment,
  type DomEnvironmentHandle,
  type MockTauriIpcHandle,
  type MountedComponentHandle,
} from '../../../testUtils/reactDomHarness.ts';
import type { BinaryHashes, MapDef } from '../../../types/kivi.ts';
import type { MapStoreState } from '../../../stores/mapStoreState.ts';
import type { WorkspaceTabsState } from '../../../stores/useWorkspaceTabsStore.ts';
import type { App as AppComponentType } from '../../../App.tsx';
import type { WorkspaceViewportProps } from '../../../components/workspace/WorkspaceViewport.tsx';
import type { WorkspaceTabContentProps } from '../../../components/workspace/WorkspaceTabContent.tsx';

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

let ReactMod: typeof import('react');
let AppComponent: typeof AppComponentType;
let WorkspaceViewport: React.FC<WorkspaceViewportProps>;
let WorkspaceTabContent: React.FC<WorkspaceTabContentProps>;
let computeHashesLocal: (bytes: Uint8Array) => BinaryHashes;
let formatScalarWriteErrorMessage: (raw: unknown) => string;
let useMapStore: {
  <T>(selector: (state: MapStoreState) => T): T;
  getState: () => MapStoreState;
  setState: (partial: Partial<MapStoreState>) => void;
};
let useWorkspaceTabsStore: {
  getState: () => WorkspaceTabsState;
};

let dom: DomEnvironmentHandle | null = null;
const activeMounts: MountedComponentHandle[] = [];
const activeIpcs: MockTauriIpcHandle[] = [];
let unhandledRejections: unknown[] = [];
const onUnhandledRejection = (reason: unknown) => {
  unhandledRejections.push(reason);
};

async function flushMicrotasks(rounds = 24): Promise<void> {
  await flushAct(async () => {
    for (let i = 0; i < rounds; i++) {
      await Promise.resolve();
    }
  });
}

async function drainMicrotasks(rounds = 24): Promise<void> {
  for (let i = 0; i < rounds; i++) {
    await Promise.resolve();
  }
}

function installMissingDomShims(win: DomEnvironmentHandle['window']): void {
  const w = win as unknown as Record<string, unknown>;
  if (typeof w.matchMedia !== 'function') {
    const matchMedia = (query: string) => ({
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
    });
    w.matchMedia = matchMedia;
    (globalThis as Record<string, unknown>).matchMedia = matchMedia;
  }
  if (!win.HTMLElement.prototype.scrollTo) {
    win.HTMLElement.prototype.scrollTo = () => {};
  }
}

before(async () => {
  dom = setupDomEnvironment();
  installMissingDomShims(dom.window);
  registerTsxLoaderHooks();
  process.on('unhandledRejection', onUnhandledRejection);

  ReactMod = await import('react');
  const storeMod = await import('../../../stores/useMapStore.ts');
  useMapStore = storeMod.useMapStore;
  const tabsMod = await import('../../../stores/useWorkspaceTabsStore.ts');
  useWorkspaceTabsStore = tabsMod.useWorkspaceTabsStore;
  computeHashesLocal = (await import('../../../lib/bridge/windowBridge.ts')).computeHashesLocal;
  formatScalarWriteErrorMessage = (await import('../../../components/editor/scalarFlagModel.ts')).formatScalarWriteErrorMessage;
  AppComponent = (await import('../../../App.tsx')).App;
  WorkspaceViewport = (await import('../../../components/workspace/WorkspaceViewport.tsx')).WorkspaceViewport;
  WorkspaceTabContent = (await import('../../../components/workspace/WorkspaceTabContent.tsx')).WorkspaceTabContent;
});

beforeEach(() => {
  unhandledRejections = [];
  if (typeof document !== 'undefined') {
    document.body.innerHTML = '';
  }
  dom?.canvasLog.clear();
  useWorkspaceTabsStore.getState().reset();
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
  useWorkspaceTabsStore.getState().reset();
  useMapStore.getState().reset();
  assert.equal(
    unhandledRejections.length,
    0,
    `Expected zero unhandled rejections, observed: ${unhandledRejections.map((r) => String(r)).join('; ')}`
  );
});

after(async () => {
  process.off('unhandledRejection', onUnhandledRejection);
  useWorkspaceTabsStore.getState().reset();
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

function setControlValue(el: HTMLInputElement, nextVal: string): void {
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
    id: 'scalar_rev_limit',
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

function make2dMap(overrides: Partial<MapDef> = {}): MapDef {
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
    ...overrides,
  };
}

interface SimUndoEntry {
  label: string;
  offset: number;
  oldByte: number;
  newByte: number;
}

class SimulatedDesktopRomBackend {
  public readonly originalRom: Uint8Array;
  public currentRom: Uint8Array;
  public readonly maps: MapDef[];
  public readonly undoStack: SimUndoEntry[] = [];
  public readonly redoStack: SimUndoEntry[] = [];
  public patchCellCalls = 0;
  public patchRawCalls = 0;
  public revertCalls = 0;
  public nextPatchHandler:
    | ((mapDef: MapDef, edits: Array<{ row: number; col: number; value: number }>) => Promise<boolean> | boolean)
    | null = null;
  public nextPatchRawHandler:
    | ((mapDef: MapDef, edits: Array<{ row: number; col: number; value: number }>) => Promise<boolean> | boolean)
    | null = null;
  public nextRevertHandler:
    | ((mapDef: MapDef) => Promise<boolean> | boolean)
    | null = null;

  constructor(romSize: number, maps: MapDef[], seedBytes: Array<[number, number]>) {
    this.originalRom = new Uint8Array(romSize);
    for (const [offset, byte] of seedBytes) {
      this.originalRom[offset] = byte & 0xff;
    }
    this.currentRom = new Uint8Array(this.originalRom);
    this.maps = maps;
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

  install(): MockTauriIpcHandle {
    let nextEventId = 1;
    const handle = installMockTauriIpc(async (cmd, args) => {
      if (cmd === 'plugin:event|listen') {
        return nextEventId++;
      }
      if (cmd === 'plugin:event|unlisten') {
        return null;
      }
      const targetMap = (args.mapDef ?? args.map_def) as MapDef | undefined;
      if (cmd === 'plugin:window|is_maximized' || cmd === 'is_maximized') {
        return false;
      }
      if (cmd === 'get_workspace_maps') {
        return this.maps;
      }
      if (cmd === 'get_rom_session_summary') {
        return {
          active_doc_id: 'doc-1',
          loaded: true,
          size: this.currentRom.length,
          hashes: computeHashesLocal(this.currentRom),
          base_address: null,
          map_count: this.maps.length,
          undo: this.undoStatus(),
          documents: [
            {
              id: 'doc-1',
              label: 'TestECU.bin',
              size: this.currentRom.length,
              hashes: computeHashesLocal(this.currentRom),
              base_address: null,
              is_active: true,
              undo: this.undoStatus(),
              revision: this.undoStatus().revision,
            },
          ],
        };
      }
      if (cmd === 'get_memory_map') {
        return {
          rom_size: this.currentRom.length,
          blocks: [],
          mapped_bytes: 0,
          unmapped_bytes: this.currentRom.length,
          overlap_bytes: 0,
          collision_count: 0,
          collisions: [],
        };
      }
      if (cmd === 'extract_map_matrix_with_status' && targetMap) {
        const auth = this.maps.find((m) => m.id === targetMap.id) ?? targetMap;
        const matrix: number[][] = [];
        for (let r = 0; r < auth.rows; r++) {
          const row: number[] = [];
          for (let c = 0; c < auth.cols; c++) {
            row.push(this.currentRom[auth.address + r * auth.cols + c] ?? 0);
          }
          matrix.push(row);
        }
        return {
          matrix,
          engineering_matrix: matrix.map((r) => [...r]),
          raw_matrix: matrix.map((r) => [...r]),
          failed_cells: [],
          conversion_error: null,
        };
      }
      if ((cmd === 'extract_map_matrix' || cmd === 'extract_map_raw_matrix') && targetMap) {
        const auth = this.maps.find((m) => m.id === targetMap.id) ?? targetMap;
        const matrix: number[][] = [];
        for (let r = 0; r < auth.rows; r++) {
          const row: number[] = [];
          for (let c = 0; c < auth.cols; c++) {
            row.push(this.currentRom[auth.address + r * auth.cols + c] ?? 0);
          }
          matrix.push(row);
        }
        return matrix;
      }
      if (cmd === 'extract_original_map_matrix' && targetMap) {
        const auth = this.maps.find((m) => m.id === targetMap.id) ?? targetMap;
        const matrix: number[][] = [];
        for (let r = 0; r < auth.rows; r++) {
          const row: number[] = [];
          for (let c = 0; c < auth.cols; c++) {
            row.push(this.originalRom[auth.address + r * auth.cols + c] ?? 0);
          }
          matrix.push(row);
        }
        return matrix;
      }
      if (cmd === 'patch_map_cells' && targetMap) {
        this.patchCellCalls += 1;
        const edits = (args.edits as Array<{ row: number; col: number; value: number }>) ?? [];
        const custom = this.nextPatchHandler;
        this.nextPatchHandler = null;
        if (custom) {
          const allow = await custom(targetMap, edits);
          if (!allow) {
            throw new Error('Rejected patch_map_cells');
          }
        }
        const auth = this.maps.find((m) => m.id === targetMap.id) ?? targetMap;
        const off = auth.address + edits[0].row * auth.cols + edits[0].col;
        const oldByte = this.currentRom[off];
        const nextByte = Math.max(0, Math.min(255, Math.round(edits[0].value))) & 0xff;
        if (oldByte !== nextByte) {
          this.currentRom[off] = nextByte;
          this.undoStack.push({
            label: (args.label as string | undefined) ?? `Edit ${auth.name}`,
            offset: off,
            oldByte,
            newByte: nextByte,
          });
          this.redoStack.length = 0;
        }
        return {
          hashes: computeHashesLocal(this.currentRom),
          applied_cells: edits.length,
          changed_bytes: oldByte === nextByte ? 0 : 1,
          undo: this.undoStatus(),
        };
      }
      if (cmd === 'patch_map_raw_cells' && targetMap) {
        this.patchRawCalls += 1;
        const edits = (args.edits as Array<{ row: number; col: number; value: number }>) ?? [];
        const custom = this.nextPatchRawHandler;
        this.nextPatchRawHandler = null;
        if (custom) {
          const allow = await custom(targetMap, edits);
          if (!allow) {
            throw new Error('Rejected patch_map_raw_cells');
          }
        }
        const auth = this.maps.find((m) => m.id === targetMap.id) ?? targetMap;
        const off = auth.address + edits[0].row * auth.cols + edits[0].col;
        const oldByte = this.currentRom[off];
        const nextByte = Math.max(0, Math.min(255, Math.round(edits[0].value))) & 0xff;
        if (oldByte !== nextByte) {
          this.currentRom[off] = nextByte;
          this.undoStack.push({
            label: (args.label as string | undefined) ?? `Raw edit ${auth.name}`,
            offset: off,
            oldByte,
            newByte: nextByte,
          });
          this.redoStack.length = 0;
        }
        return {
          hashes: computeHashesLocal(this.currentRom),
          applied_cells: edits.length,
          changed_bytes: oldByte === nextByte ? 0 : 1,
          undo: this.undoStatus(),
        };
      }
      if (cmd === 'revert_map_cells_to_original' && targetMap) {
        this.revertCalls += 1;
        const custom = this.nextRevertHandler;
        this.nextRevertHandler = null;
        if (custom) {
          const allow = await custom(targetMap);
          if (!allow) {
            throw new Error('Rejected revert_map_cells_to_original');
          }
        }
        const auth = this.maps.find((m) => m.id === targetMap.id) ?? targetMap;
        const off = auth.address;
        const oldByte = this.currentRom[off];
        const stockByte = this.originalRom[off];
        if (oldByte !== stockByte) {
          this.currentRom[off] = stockByte;
          this.undoStack.push({
            label: (args.label as string | undefined) ?? `Revert ${auth.name}`,
            offset: off,
            oldByte,
            newByte: stockByte,
          });
          this.redoStack.length = 0;
        }
        return {
          hashes: computeHashesLocal(this.currentRom),
          applied_cells: 1,
          changed_bytes: oldByte === stockByte ? 0 : 1,
          undo: this.undoStatus(),
        };
      }
      if (cmd === 'undo_rom_edit') {
        const tx = this.undoStack.pop();
        if (!tx) {
          return { applied: false, hashes: computeHashesLocal(this.currentRom), undo: this.undoStatus() };
        }
        this.currentRom[tx.offset] = tx.oldByte;
        this.redoStack.push(tx);
        return { applied: true, hashes: computeHashesLocal(this.currentRom), undo: this.undoStatus() };
      }
      if (cmd === 'redo_rom_edit') {
        const tx = this.redoStack.pop();
        if (!tx) {
          return { applied: false, hashes: computeHashesLocal(this.currentRom), undo: this.undoStatus() };
        }
        this.currentRom[tx.offset] = tx.newByte;
        this.undoStack.push(tx);
        return { applied: true, hashes: computeHashesLocal(this.currentRom), undo: this.undoStatus() };
      }
      return null;
    });
    const winRecord = window as unknown as Record<string, unknown>;
    const winInternals = winRecord.__TAURI_INTERNALS__ as Record<string, unknown> | undefined;
    const prevEventPluginInternals = winRecord.__TAURI_EVENT_PLUGIN_INTERNALS__;
    const hadEventPluginInternals = Object.prototype.hasOwnProperty.call(
      winRecord,
      '__TAURI_EVENT_PLUGIN_INTERNALS__'
    );
    if (winInternals) {
      let cbSeq = 1;
      const callbacks = new Map<number, unknown>();
      winInternals.transformCallback = (cb: unknown) => {
        const id = cbSeq++;
        callbacks.set(id, cb);
        return id;
      };
      winInternals.unregisterCallback = (id: number) => {
        callbacks.delete(id);
      };
      winInternals.metadata = {
        currentWindow: { label: 'main' },
        currentWebview: { windowLabel: 'main', label: 'main' },
      };
    }
    winRecord.__TAURI_EVENT_PLUGIN_INTERNALS__ = {
      unregisterListener: () => {},
    };
    const origRestore = handle.restore.bind(handle);
    handle.restore = () => {
      if (!hadEventPluginInternals) {
        Reflect.deleteProperty(winRecord, '__TAURI_EVENT_PLUGIN_INTERNALS__');
      } else {
        winRecord.__TAURI_EVENT_PLUGIN_INTERNALS__ = prevEventPluginInternals;
      }
      origRestore();
    };
    activeIpcs.push(handle);
    return handle;
  }

  async seedStore(selectedMapId: string, activeDocId = 'doc-1'): Promise<void> {
    const first = this.maps.find((m) => m.id === selectedMapId) ?? this.maps[0];
    const val = this.currentRom[first.address] ?? 0;
    const stock = this.originalRom[first.address] ?? 0;
    const hashes = computeHashesLocal(this.currentRom);
    useMapStore.setState({
      isDesktop: true,
      romLoaded: true,
      romSize: this.currentRom.length,
      romData: null,
      originalRomData: null,
      hashes,
      activeDocId,
      romDocuments: [
        {
          id: activeDocId,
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
      selectedMapId,
      activeMatrix: [[val]],
      engineeringMatrix: [[val]],
      baseMatrix: [[stock]],
      rawMatrix: [[val]],
      matrixConversionError: null,
      undoStatus: this.undoStatus(),
    });
  }
}

async function mountPrimaryApp(backend: SimulatedDesktopRomBackend, selectedMapId: string) {
  backend.install();
  await backend.seedStore(selectedMapId);
  const mount = await mountTracked(ReactMod.createElement(AppComponent));
  await flushMicrotasks();
  return mount;
}

function getScalarInput(container: HTMLElement): HTMLInputElement {
  const el = container.querySelector('input[aria-label="Scalar parameter value"]') as HTMLInputElement | null;
  assert.ok(el, 'expected scalar value input inside ScalarFlagEditor');
  return el;
}

function getScalarRawHexInput(container: HTMLElement): HTMLInputElement {
  const el = container.querySelector('input[aria-label="Raw hex byte value"]') as HTMLInputElement | null;
  assert.ok(el, 'expected Raw Hex input inside ScalarFlagEditor');
  return el;
}

function getErrorBanner(container: HTMLElement): HTMLElement | null {
  return container.querySelector('[data-testid="scalar-write-error"]');
}

function getRevertButton(container: HTMLElement): HTMLButtonElement {
  const btn = Array.from(container.querySelectorAll('button')).find((b) =>
    b.textContent?.includes('Revert Stock')
  ) as HTMLButtonElement | undefined;
  assert.ok(btn, 'expected Revert Stock button inside ScalarFlagEditor');
  return btn;
}

function getApplyButton(container: HTMLElement): HTMLButtonElement {
  const btn = container.querySelector('button[type="submit"]') as HTMLButtonElement | null;
  assert.ok(btn, 'expected Apply submit button inside ScalarFlagEditor');
  return btn;
}

test('[Pure unit] formatScalarWriteErrorMessage strips JS stack traces, Rust panics, and paths cleanly', () => {
  assert.equal(
    formatScalarWriteErrorMessage(''),
    'Failed to apply scalar change. ROM was not modified.'
  );
  assert.equal(
    formatScalarWriteErrorMessage(
      new Error("thread 'tokio-runtime-worker' panicked at src-tauri/src/commands/rom.rs:142:9:\nexplicit unwrap failed\nstack backtrace:")
    ),
    'Internal backend error prevented scalar update. ROM was not modified.'
  );
  const sanitized = formatScalarWriteErrorMessage(
    new Error(
      'ROM write failed at /home/tuner/kiviTuner/src-tauri/rom.bin and C:\\Users\\tuner\\rom.bin\n    at patch_map_cells (file:///app/romBridge.ts:183:20)'
    )
  );
  assert.ok(sanitized.includes('ROM write failed'));
  assert.ok(!sanitized.includes('/home/tuner/kiviTuner'));
  assert.ok(!sanitized.includes('C:\\Users\\tuner'));
  assert.ok(!sanitized.includes('romBridge.ts:183'));
});

test('G11-T01: [Mounted App + Mocked Tauri IPC] Primary scalar commit succeeds cleanly', async () => {
  const scalar = makeScalarMap();
  const backend = new SimulatedDesktopRomBackend(256, [scalar], [[0x10, 100]]);
  const mount = await mountPrimaryApp(backend, scalar.id);

  assert.equal(getScalarInput(mount.container).value, '100');
  const incBtn = mount.container.querySelector('button[aria-label="Increment scalar value"]') as HTMLButtonElement;
  assert.ok(incBtn);

  await flushAct(async () => {
    incBtn.click();
    await drainMicrotasks();
  });

  assert.equal(backend.patchCellCalls, 1);
  assert.equal(backend.currentRom[0x10], 101);
  assert.equal(getScalarInput(mount.container).value, '101');
  assert.equal(useMapStore.getState().activeMatrix?.[0]?.[0], 101);
  assert.equal(getErrorBanner(mount.container)?.textContent?.trim() ?? null, null);
});

test('G11-T02 & G11-T03 & G11-T14: [Mounted App + Mocked Tauri IPC] Primary scalar commit failure surfaces sanitized error and retry clears it', async () => {
  const scalar = makeScalarMap();
  const backend = new SimulatedDesktopRomBackend(256, [scalar], [[0x10, 100]]);
  const mount = await mountPrimaryApp(backend, scalar.id);

  backend.nextPatchHandler = async () => {
    throw new Error('Read-only region at /root/secret/ecu.bin rejected\n    at invoke (file:///src/bridge.ts:12:3)');
  };

  const incBtn = mount.container.querySelector('button[aria-label="Increment scalar value"]') as HTMLButtonElement;
  await flushAct(async () => {
    incBtn.click();
    await drainMicrotasks();
  });

  const banner = getErrorBanner(mount.container);
  assert.ok(banner, 'G11-T02: primary UI must show [data-testid="scalar-write-error"]');
  assert.match(banner.textContent ?? '', /Read-only region.*\[path\] rejected/);
  assert.ok(!(banner.textContent ?? '').includes('/root/secret'));
  assert.ok(!(banner.textContent ?? '').includes('at invoke'));
  assert.equal(backend.currentRom[0x10], 100);
  assert.equal(getScalarInput(mount.container).value, '100');

  // G11-T03 / G11-T14: successful retry invokes backend independently and clears error
  await flushAct(async () => {
    incBtn.click();
    await drainMicrotasks();
  });

  assert.equal(backend.patchCellCalls, 2);
  assert.equal(backend.currentRom[0x10], 101);
  assert.equal(getScalarInput(mount.container).value, '101');
  assert.equal(getErrorBanner(mount.container)?.textContent?.trim() ?? null, null, 'G11-T03: retry success must clear writeError');
});

test('G11-T04: [Mounted App + Mocked Tauri IPC] Two consecutive commit failures replace error with latest and preserve authoritative state', async () => {
  const scalar = makeScalarMap();
  const backend = new SimulatedDesktopRomBackend(256, [scalar], [[0x10, 100]]);
  const mount = await mountPrimaryApp(backend, scalar.id);

  backend.nextPatchHandler = async () => {
    throw new Error('First backend fault');
  };
  const incBtn = mount.container.querySelector('button[aria-label="Increment scalar value"]') as HTMLButtonElement;

  await flushAct(async () => {
    incBtn.click();
    await drainMicrotasks();
  });
  assert.match(getErrorBanner(mount.container)?.textContent ?? '', /First backend fault/);

  backend.nextPatchHandler = async () => {
    throw new Error('Second backend fault');
  };
  await flushAct(async () => {
    incBtn.click();
    await drainMicrotasks();
  });

  assert.equal(backend.patchCellCalls, 2);
  assert.match(getErrorBanner(mount.container)?.textContent ?? '', /Second backend fault/);
  assert.doesNotMatch(getErrorBanner(mount.container)?.textContent ?? '', /First backend fault/);
  assert.equal(useMapStore.getState().activeMatrix?.[0]?.[0], 100);
  assert.equal(backend.currentRom[0x10], 100);
});

test('G11-T05 & G11-T06 & G11-T07: [Mounted App + Mocked Tauri IPC] Primary revert failure propagates error, prevents false revert, and retry restores stock', async () => {
  const scalar = makeScalarMap();
  const backend = new SimulatedDesktopRomBackend(256, [scalar], [[0x10, 80]]);
  // First simulate an edited value (120 vs stock 80)
  backend.currentRom[0x10] = 120;
  backend.undoStack.push({ label: 'Initial edit', offset: 0x10, oldByte: 80, newByte: 120 });

  const mount = await mountPrimaryApp(backend, scalar.id);
  assert.equal(getScalarInput(mount.container).value, '120');

  backend.nextRevertHandler = async () => {
    throw new Error('Authoritative revert lock error');
  };
  const revertBtn = getRevertButton(mount.container);

  await flushAct(async () => {
    revertBtn.click();
    await drainMicrotasks();
  });

  assert.equal(backend.revertCalls, 1);
  assert.match(
    getErrorBanner(mount.container)?.textContent ?? '',
    /Authoritative revert lock error/,
    'G11-T06: primary Revert Stock must propagate rejection to scalar-write-error'
  );
  assert.equal(backend.currentRom[0x10], 120, 'G11-T06: ROM byte must not revert on error');
  assert.equal(useMapStore.getState().activeMatrix?.[0]?.[0], 120);
  assert.equal(getScalarInput(mount.container).value, '120');

  // G11-T07 & G11-T05: retry revert succeeds, restores 80, clears error
  await flushAct(async () => {
    revertBtn.click();
    await drainMicrotasks();
  });

  assert.equal(backend.revertCalls, 2);
  assert.equal(backend.currentRom[0x10], 80);
  assert.equal(useMapStore.getState().activeMatrix?.[0]?.[0], 80);
  assert.equal(getScalarInput(mount.container).value, '80');
  assert.equal(getErrorBanner(mount.container)?.textContent?.trim() ?? null, null);

  // Clicking Revert Stock when already at stock (changed_bytes === 0 -> false) must NOT show a false error!
  await flushAct(async () => {
    revertBtn.click();
    await drainMicrotasks();
  });
  assert.equal(backend.revertCalls, 3);
  assert.equal(getErrorBanner(mount.container)?.textContent?.trim() ?? null, null);
});

test('G11-T08 & G11-T09: [Mounted App + Mocked Tauri IPC] Failed commit & revert roll back optimistic store & typed draft/raw inputs', async () => {
  const scalar = makeScalarMap();
  const backend = new SimulatedDesktopRomBackend(256, [scalar], [[0x10, 50]]);
  backend.currentRom[0x10] = 90;
  const mount = await mountPrimaryApp(backend, scalar.id);

  // Case A: engineeringMatrix === null so optimistic activeMatrix visibly updates scalar value while pending
  await flushAct(async () => {
    useMapStore.setState({ engineeringMatrix: null });
    await drainMicrotasks();
  });

  const d1 = createDeferred<boolean>();
  backend.nextPatchHandler = () => d1.promise;
  const input = getScalarInput(mount.container);
  await flushAct(async () => {
    setControlValue(input, '180');
  });
  await flushAct(async () => {
    getApplyButton(mount.container).click();
    await Promise.resolve();
    await Promise.resolve();
  });
  assert.equal(useMapStore.getState().activeMatrix?.[0]?.[0], 180, 'optimistic activeMatrix updates in-flight');
  assert.equal(getScalarInput(mount.container).value, '180');

  await flushAct(async () => {
    d1.reject(new Error('ECU range check failed'));
    await drainMicrotasks();
  });
  assert.equal(useMapStore.getState().activeMatrix?.[0]?.[0], 90, 'G11-T08: store rolled back to 90');
  assert.equal(getScalarInput(mount.container).value, '90', 'G11-T08: UI input rolled back to 90');
  assert.match(getErrorBanner(mount.container)?.textContent ?? '', /ECU range check failed/);

  // Case B: two queued concurrent optimistic commits where both fail must still roll back to 90 (not first optimistic value)
  const q1 = createDeferred<boolean>();
  const q2 = createDeferred<boolean>();
  let callIndex = 0;
  await flushAct(async () => {
    useMapStore.setState({ engineeringMatrix: [[90]] });
  });
  backend.nextPatchHandler = () => {
    callIndex += 1;
    if (callIndex === 1) {
      backend.nextPatchHandler = () => q2.promise;
      return q1.promise;
    }
    return q2.promise;
  };
  await flushAct(async () => {
    setControlValue(getScalarInput(mount.container), '200');
  });
  await flushAct(async () => {
    getApplyButton(mount.container).click();
    await Promise.resolve();
  });
  await flushAct(async () => {
    setControlValue(getScalarInput(mount.container), '210');
  });
  await flushAct(async () => {
    getApplyButton(mount.container).click();
    await Promise.resolve();
  });
  await flushAct(async () => {
    q1.reject(new Error('Queue fail 1'));
    q2.reject(new Error('Queue fail 2'));
    await drainMicrotasks();
  });
  assert.equal(useMapStore.getState().activeMatrix?.[0]?.[0], 90, 'G11-T04/T08: queued failure rollback preserves 90');
  assert.equal(getScalarInput(mount.container).value, '90');
  assert.match(getErrorBanner(mount.container)?.textContent ?? '', /Queue fail 2/);

  // Case C: raw hex commit rejection snaps rawMatrix and rawHexDraft back to 0x5A (90)
  const rawInput = getScalarRawHexInput(mount.container);
  assert.equal(rawInput.value, '0x5A');
  backend.nextPatchRawHandler = async () => {
    throw new Error('Raw hex write refused');
  };
  const setRawBtn = Array.from(mount.container.querySelectorAll('button')).find(
    (b) => b.textContent?.trim() === 'Set'
  ) as HTMLButtonElement;
  assert.ok(setRawBtn);
  await flushAct(async () => {
    setControlValue(rawInput, '0x7F');
  });
  await flushAct(async () => {
    setRawBtn.click();
    await drainMicrotasks();
  });
  assert.equal(useMapStore.getState().rawMatrix?.[0]?.[0], 90);
  assert.equal(getScalarRawHexInput(mount.container).value, '0x5A');
  assert.match(getErrorBanner(mount.container)?.textContent ?? '', /Raw hex write refused/);

  // Case D: G11-T09 Revert failure when user also edited draft keeps modified 90 & snaps draft to 90
  backend.nextRevertHandler = async () => {
    throw new Error('Revert denied');
  };
  await flushAct(async () => {
    setControlValue(getScalarInput(mount.container), '155');
  });
  await flushAct(async () => {
    getRevertButton(mount.container).click();
    await drainMicrotasks();
  });
  assert.equal(useMapStore.getState().activeMatrix?.[0]?.[0], 90);
  assert.equal(getScalarInput(mount.container).value, '90', 'G11-T09: draft snaps back to authoritative 90');
  assert.equal(backend.currentRom[0x10], 90);
  assert.match(getErrorBanner(mount.container)?.textContent ?? '', /Revert denied/);
});

test('G11-T10 & G11-T11: [Mounted App + Mocked Tauri IPC] Failed scalar write never leaks stale error across 2D map, another scalar, or another ROM tab', async () => {
  const scalarA = makeScalarMap({ id: 'scalar_a', name: 'Scalar A', address: 0x10 });
  const scalarB = makeScalarMap({ id: 'scalar_b', name: 'Scalar B', address: 0x12 });
  const table2D = make2dMap({ id: 'table_2d', name: 'Fuel 2D', address: 0x20 });
  const backend = new SimulatedDesktopRomBackend(
    256,
    [scalarA, scalarB, table2D],
    [
      [0x10, 42],
      [0x12, 77],
      [0x20, 1],
      [0x21, 2],
      [0x22, 3],
      [0x23, 4],
    ]
  );
  const mount = await mountPrimaryApp(backend, scalarA.id);

  const pendingReject = createDeferred<boolean>();
  backend.nextPatchHandler = () => pendingReject.promise;
  const incBtn = mount.container.querySelector('button[aria-label="Increment scalar value"]') as HTMLButtonElement;
  await flushAct(async () => {
    incBtn.click();
    await Promise.resolve();
  });

  // Switch to Scalar B while Scalar A write is still pending (G11-T11)
  await flushAct(async () => {
    useMapStore.getState().selectMap(scalarB.id);
    await useMapStore.getState().extractMatrix(scalarB);
    pendingReject.reject(new Error('Scalar A late rejection'));
    await drainMicrotasks();
  });

  assert.equal(getScalarInput(mount.container).value, '77');
  assert.equal(getErrorBanner(mount.container)?.textContent?.trim() ?? null, null, 'G11-T11: late Scalar A error must not leak into Scalar B');

  // Produce visible failure on Scalar B, switch to 2D map and back (G11-T10)
  backend.nextPatchHandler = async () => {
    throw new Error('Scalar B error');
  };
  await flushAct(async () => {
    (mount.container.querySelector('button[aria-label="Increment scalar value"]') as HTMLButtonElement).click();
    await drainMicrotasks();
  });
  assert.match(getErrorBanner(mount.container)?.textContent ?? '', /Scalar B error/);

  await flushAct(async () => {
    useMapStore.getState().selectMap(table2D.id);
    await useMapStore.getState().extractMatrix(table2D);
    await drainMicrotasks();
  });
  assert.equal(getErrorBanner(mount.container)?.textContent?.trim() ?? null, null, 'G11-T10: 2D map view has no scalar error');

  // Switch back to Scalar B -> previous error was reset on map switch
  await flushAct(async () => {
    useMapStore.getState().selectMap(scalarB.id);
    await useMapStore.getState().extractMatrix(scalarB);
    await drainMicrotasks();
  });
  assert.equal(getErrorBanner(mount.container)?.textContent?.trim() ?? null, null, 'G11-T10: returning to scalar starts clean');

  // Same mapDef.id across ROM tab switch must also clear scalar error
  backend.nextPatchHandler = async () => {
    throw new Error('Doc 1 scalar error');
  };
  await flushAct(async () => {
    (mount.container.querySelector('button[aria-label="Increment scalar value"]') as HTMLButtonElement).click();
    await drainMicrotasks();
  });
  assert.match(getErrorBanner(mount.container)?.textContent ?? '', /Doc 1 scalar error/);

  await flushAct(async () => {
    useMapStore.setState({
      activeDocId: 'doc-2',
      activeMatrix: [[88]],
      engineeringMatrix: [[88]],
      rawMatrix: [[88]],
    });
    await flushMicrotasks();
  });
  assert.equal(getErrorBanner(mount.container)?.textContent?.trim() ?? null, null, 'activeDocId switch must reset scalar write error');
});

test('G11-T12: [Mounted App + Mocked Tauri IPC] Pending commit and revert settling after unmount cause zero unsafe state updates or unhandled rejections', async () => {
  const scalar = makeScalarMap();
  const backend = new SimulatedDesktopRomBackend(256, [scalar], [[0x10, 60]]);
  backend.currentRom[0x10] = 65;
  const mount = await mountPrimaryApp(backend, scalar.id);

  const pendingCommit = createDeferred<boolean>();
  backend.nextPatchHandler = () => pendingCommit.promise;

  const consoleErrors: unknown[][] = [];
  const origConsoleError = console.error;
  console.error = (...args: unknown[]) => {
    consoleErrors.push(args);
  };
  try {
    await flushAct(async () => {
      (mount.container.querySelector('button[aria-label="Increment scalar value"]') as HTMLButtonElement).click();
      await Promise.resolve();
    });
    await mount.unmount();

    await flushAct(async () => {
      pendingCommit.reject(new Error('Settled after unmount'));
      await drainMicrotasks(32);
    });
    while (activeIpcs.length > 0) {
      activeIpcs.pop()?.restore();
    }

    // Also test pending revert settling post-unmount on a second mount
    const backend2 = new SimulatedDesktopRomBackend(256, [scalar], [[0x10, 60]]);
    backend2.currentRom[0x10] = 75;
    const mount2 = await mountPrimaryApp(backend2, scalar.id);
    const pendingRevert = createDeferred<boolean>();
    backend2.nextRevertHandler = () => pendingRevert.promise;
    await flushAct(async () => {
      getRevertButton(mount2.container).click();
      await Promise.resolve();
    });
    await mount2.unmount();
    await flushAct(async () => {
      pendingRevert.resolve(true);
      await drainMicrotasks(32);
    });

    const reactUnmountWarnings = consoleErrors.filter((args) =>
      args.some((a) => /unmounted component|Can't perform a React state update/i.test(String(a)))
    );
    assert.equal(reactUnmountWarnings.length, 0);
  } finally {
    console.error = origConsoleError;
  }
});

test('G11-T13: [Mounted WorkspaceViewport] Out-of-order async settlements never overwrite newer state or clear newer errors', async () => {
  const scalar = makeScalarMap();
  const commits: Array<{ nextVal: number; deferred: Deferred<boolean> }> = [];
  let reverts: Deferred<boolean>[] = [];

  const mount = await mountTracked(
    ReactMod.createElement(WorkspaceViewport, {
      layoutPreset: 'standard',
      setLayoutPreset: () => {},
      maps: [scalar],
      selectedMap: scalar,
      activeMatrix: [[100]],
      engineeringMatrix: [[100]],
      baseMatrix: [[90]],
      rawMatrix: [[100]],
      displayMode: 'engineering',
      setDisplayMode: () => {},
      palette: 'classic',
      setPalette: () => {},
      xLabels: [],
      yLabels: [],
      xAxisName: 'X',
      yAxisName: 'Y',
      interpolationAxes: { x: null, y: null },
      tableSelection: null,
      setTableSelection: () => {},
      onChangeMatrix: () => true,
      onPatchCells: (edits) => {
        const d = createDeferred<boolean>();
        commits.push({ nextVal: edits[0].value, deferred: d });
        return d.promise;
      },
      onRevertToOriginal: () => {
        const d = createDeferred<boolean>();
        reverts.push(d);
        return d.promise;
      },
      romData: new Uint8Array(64),
      romLoaded: true,
      romSize: 64,
      waveformPitch: 16,
      setWaveformPitch: () => {},
      waveformIs16Bit: false,
      waveformIsBigEndian: false,
      diffRegions: [],
      detectedCandidates: [],
      selectedRange: null,
      onSelectRange: () => {},
      onJumpToWaveform: () => {},
      onExtractMap: () => {},
      onOpenToolkit: () => {},
      onRunScanner: () => {},
    })
  );

  const incBtn = mount.container.querySelector('button[aria-label="Increment scalar value"]') as HTMLButtonElement;
  await flushAct(async () => {
    incBtn.click(); // Req 1
  });
  await flushAct(async () => {
    incBtn.click(); // Req 2
  });
  assert.equal(commits.length, 2);

  // Req 2 succeeds FIRST -> no error; then Req 1 (stale) rejects AFTER -> must NOT surface stale error
  await flushAct(async () => {
    commits[1].deferred.resolve(true);
    await drainMicrotasks();
  });
  assert.equal(getErrorBanner(mount.container)?.textContent?.trim() ?? null, null);

  await flushAct(async () => {
    commits[0].deferred.reject(new Error('Stale Req 1 error'));
    await drainMicrotasks();
  });
  assert.equal(
    getErrorBanner(mount.container)?.textContent?.trim() ?? null,
    null,
    'G11-T13: stale older rejection settling after newer success must be ignored'
  );

  // Opposite race: Req 3 succeeds slowly, Req 4 (newer revert) fails FIRST, then Req 3 resolves AFTER -> must NOT clear newer error!
  reverts = [];
  await flushAct(async () => {
    incBtn.click(); // Req 3 (index 2)
  });
  await flushAct(async () => {
    getRevertButton(mount.container).click(); // Req 4 (reverts[0])
  });
  await flushAct(async () => {
    reverts[0].reject(new Error('Newer revert failed'));
    await drainMicrotasks();
  });
  assert.match(getErrorBanner(mount.container)?.textContent ?? '', /Newer revert failed/);

  await flushAct(async () => {
    commits[2].deferred.resolve(true);
    await drainMicrotasks();
  });
  assert.match(
    getErrorBanner(mount.container)?.textContent ?? '',
    /Newer revert failed/,
    'G11-T13: stale older success settling after newer failure must not clear newer error'
  );
});

test('G11-T15 & G11-T16: [Mounted App + Mocked IPC & Browser ROM + Detached Pane] Undo/redo history, ROM bytes/hashes, and detached scalar revert integrity', async () => {
  const scalar = makeScalarMap();
  const backend = new SimulatedDesktopRomBackend(256, [scalar], [[0x10, 50]]);
  const stockSnapshot = new Uint8Array(backend.currentRom);
  const stockHash = computeHashesLocal(stockSnapshot).sha256;

  const mount = await mountPrimaryApp(backend, scalar.id);
  const incBtn = mount.container.querySelector('button[aria-label="Increment scalar value"]') as HTMLButtonElement;

  // Valid edit: 50 -> 51
  await flushAct(async () => {
    incBtn.click();
    await drainMicrotasks();
  });
  assert.equal(useMapStore.getState().undoStatus.undo_count, 1);
  const editedSnapshot = new Uint8Array(backend.currentRom);
  const editedHash = computeHashesLocal(editedSnapshot).sha256;

  // Failed commit + failed revert must leave ROM bytes, SHA-256 hash, and undo/redo counts untouched
  backend.nextPatchHandler = async () => {
    throw new Error('Blocked commit');
  };
  await flushAct(async () => {
    incBtn.click();
    await drainMicrotasks();
  });
  backend.nextRevertHandler = async () => {
    throw new Error('Blocked revert');
  };
  await flushAct(async () => {
    getRevertButton(mount.container).click();
    await drainMicrotasks();
  });

  assert.deepEqual(backend.currentRom, editedSnapshot, 'G11-T16: failed writes preserve exact ROM bytes');
  assert.equal(computeHashesLocal(backend.currentRom).sha256, editedHash);
  assert.equal(useMapStore.getState().undoStatus.undo_count, 1, 'G11-T15: undo stack unpolluted');
  assert.equal(useMapStore.getState().undoStatus.redo_count, 0);

  // Undo restores exact stock ROM bytes & hash; Redo restores 51 cleanly
  await flushAct(async () => {
    await useMapStore.getState().undoEdit();
    await drainMicrotasks();
  });
  assert.deepEqual(backend.currentRom, stockSnapshot);
  assert.equal(computeHashesLocal(backend.currentRom).sha256, stockHash);
  assert.equal(useMapStore.getState().undoStatus.can_redo, true);

  await flushAct(async () => {
    await useMapStore.getState().redoEdit();
    await drainMicrotasks();
  });
  assert.deepEqual(backend.currentRom, editedSnapshot);
  assert.equal(useMapStore.getState().undoStatus.undo_count, 1);

  await mount.unmount();
  while (activeIpcs.length > 0) {
    activeIpcs.pop()?.restore();
  }

  // Verify Browser-mode ROM rollback & detached WorkspaceTabContent revert propagation without false error on stock
  useMapStore.getState().reset();
  const browserRom = new Uint8Array(128);
  browserRom[0x10] = 40;
  await useMapStore.getState().loadRomBuffer(browserRom, undefined, { label: 'browser.bin' });
  const oobScalar = makeScalarMap({ id: 'oob_scalar', address: 999 });
  const okScalar = makeScalarMap({ id: 'ok_scalar', address: 0x10 });
  useMapStore.getState().setMaps([okScalar, oobScalar]);

  const tabMount = await mountTracked(
    ReactMod.createElement(WorkspaceTabContent, {
      tab: { id: 'tab-scalar', kind: 'map-table', title: 'Scalar Detached', mapId: okScalar.id },
      mapDef: okScalar,
      onRevertToOriginal: async (m, sel) => {
        await useMapStore.getState().revertMapToOriginal(m, sel ?? null);
      },
    })
  );
  await flushMicrotasks();
  assert.equal(getScalarInput(tabMount.container).value, '40');
  // Clicking Revert Stock when already stock in detached pane must NOT show false error
  await flushAct(async () => {
    getRevertButton(tabMount.container).click();
    await drainMicrotasks();
  });
  assert.equal(getErrorBanner(tabMount.container)?.textContent?.trim() ?? null, null);

  // Browser-mode OOB scalar commit rejects without modifying ROM bytes or SHA-256 hash
  await assert.rejects(
    () => useMapStore.getState().patchActiveMapCells(oobScalar, [{ row: 0, col: 0, value: 99 }]),
    /outside ROM bounds|out of bounds|exceeds|range/i
  );
  assert.deepEqual(useMapStore.getState().romData, browserRom, 'G11-T16: Browser ROM bytes untouched on OOB error');
  assert.equal(
    computeHashesLocal(useMapStore.getState().romData!).sha256,
    computeHashesLocal(browserRom).sha256
  );

  await tabMount.unmount();

  // Detached WorkspaceTabContent desktop revert rejection surfaces error and preserves ROM bytes
  useMapStore.getState().reset();
  const detachedBackend = new SimulatedDesktopRomBackend(256, [okScalar], [[0x10, 40]]);
  detachedBackend.currentRom[0x10] = 65;
  const detachedSnapshot = new Uint8Array(detachedBackend.currentRom);
  detachedBackend.install();
  await detachedBackend.seedStore(okScalar.id);
  detachedBackend.nextRevertHandler = async () => {
    throw new Error('Detached pane revert rejected');
  };
  const detachedMount = await mountTracked(
    ReactMod.createElement(WorkspaceTabContent, {
      tab: { id: 'tab-detached-err', kind: 'map-table', title: 'Scalar Detached Err', mapId: okScalar.id },
      mapDef: okScalar,
      onRevertToOriginal: async (m, sel) => {
        await useMapStore.getState().revertMapToOriginal(m, sel ?? null);
      },
    })
  );
  await flushMicrotasks();
  await flushAct(async () => {
    getRevertButton(detachedMount.container).click();
    await drainMicrotasks();
  });
  assert.match(
    getErrorBanner(detachedMount.container)?.textContent ?? '',
    /Detached pane revert rejected/,
    'Detached WorkspaceTabContent revert rejection must display scalar-write-error'
  );
  assert.deepEqual(detachedBackend.currentRom, detachedSnapshot);
});
