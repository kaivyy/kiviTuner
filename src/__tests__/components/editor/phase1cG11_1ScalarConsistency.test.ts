import { after, afterEach, before, beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { inspect } from 'node:util';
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
import type { WorkspaceTabContentProps } from '../../../components/workspace/WorkspaceTabContent.tsx';
import type { DetachedWorkspaceWindowProps } from '../../../components/workspace/DetachedWorkspaceWindow.tsx';
import type { StandaloneWindowHostProps } from '../../../components/layout/StandaloneWindowHost.tsx';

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
let WorkspaceTabContent: React.FC<WorkspaceTabContentProps>;
let DetachedWorkspaceWindow: React.FC<DetachedWorkspaceWindowProps>;
let StandaloneWindowHost: React.FC<StandaloneWindowHostProps>;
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
const eventListeners = new Map<string, Array<(ev: { payload: unknown }) => void>>();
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

function installMissingDomShims(win: DomEnvironmentHandle['window']): void {
  const w = win as unknown as Record<string, unknown>;
  if (typeof w.matchMedia !== 'function') {
    const matchMedia = (query: string) => ({
      matches: /prefers-reduced-motion/i.test(query),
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
  WorkspaceTabContent = (await import('../../../components/workspace/WorkspaceTabContent.tsx')).WorkspaceTabContent;
  DetachedWorkspaceWindow = (await import('../../../components/workspace/DetachedWorkspaceWindow.tsx')).DetachedWorkspaceWindow;
  StandaloneWindowHost = (await import('../../../components/layout/StandaloneWindowHost.tsx')).StandaloneWindowHost;
});

beforeEach(() => {
  unhandledRejections = [];
  eventListeners.clear();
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
  eventListeners.clear();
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
  public nextRevertHandler: ((mapDef: MapDef) => Promise<boolean> | boolean) | null = null;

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
    const cbRegistry = new Map<number, (ev: { payload: unknown }) => void>();
    const eventById = new Map<number, { eventName: string; cb: (ev: { payload: unknown }) => void }>();
    const handle = installMockTauriIpc(async (cmd, args) => {
      if (cmd === 'plugin:event|listen') {
        const eventName = String(args.event ?? '');
        const cbId = Number(args.handler ?? 0);
        const cb = cbRegistry.get(cbId);
        const eventId = nextEventId++;
        if (cb) {
          const list = eventListeners.get(eventName) ?? [];
          list.push(cb);
          eventListeners.set(eventName, list);
          eventById.set(eventId, { eventName, cb });
        }
        return eventId;
      }
      if (cmd === 'plugin:event|unlisten') {
        const eventId = Number(args.eventId ?? args.id ?? 0);
        const entry = eventById.get(eventId);
        if (entry) {
          eventById.delete(eventId);
          const list = eventListeners.get(entry.eventName);
          if (list) {
            const nextList = list.filter((item) => item !== entry.cb);
            if (nextList.length === 0) {
              eventListeners.delete(entry.eventName);
            } else {
              eventListeners.set(entry.eventName, nextList);
            }
          }
        }
        return null;
      }
      if (cmd === 'plugin:event|emit') {
        return null;
      }
      if (cmd === 'plugin:window|is_maximized' || cmd === 'is_maximized') {
        return false;
      }
      const targetMap = (args.mapDef ?? args.map_def) as MapDef | undefined;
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
              file_path: null,
              loaded: true,
              size: this.currentRom.length,
              sha256: computeHashesLocal(this.currentRom).sha256,
              md5: computeHashesLocal(this.currentRom).md5,
              base_address: null,
              map_count: this.maps.length,
              is_active: true,
              undo: this.undoStatus(),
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
        for (const edit of edits) {
          const off = auth.address + edit.row * auth.cols + edit.col;
          const oldByte = this.currentRom[off];
          const nextByte = Math.max(0, Math.min(255, Math.round(edit.value))) & 0xff;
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
        }
        return {
          hashes: computeHashesLocal(this.currentRom),
          applied_cells: edits.length,
          changed_bytes: 1,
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
      if (cmd === 'patch_rom_bytes') {
        const writes = (args.writes as Array<{ offset: number; bytes: number[] }>) ?? [];
        let changed = 0;
        for (const w of writes) {
          for (let i = 0; i < w.bytes.length; i++) {
            const off = w.offset + i;
            const oldByte = this.currentRom[off];
            const newByte = w.bytes[i] & 0xff;
            if (oldByte !== newByte) {
              this.currentRom[off] = newByte;
              changed += 1;
              this.undoStack.push({ label: 'Hex Edit', offset: off, oldByte, newByte });
              this.redoStack.length = 0;
            }
          }
        }
        return {
          hashes: computeHashesLocal(this.currentRom),
          applied_cells: writes.length,
          changed_bytes: changed,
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
      winInternals.transformCallback = (cb: (ev: { payload: unknown }) => void) => {
        const id = cbSeq++;
        cbRegistry.set(id, cb);
        return id;
      };
      winInternals.unregisterCallback = (id: number) => {
        cbRegistry.delete(id);
      };
      winInternals.metadata = {
        currentWindow: { label: 'main' },
        currentWebview: { windowLabel: 'main', label: 'main' },
      };
    }
    winRecord.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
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

  seedStore(selectedMapId: string | null, activeDocId = 'doc-1'): void {
    const first = selectedMapId ? this.maps.find((m) => m.id === selectedMapId) ?? null : null;
    const mat: number[][] | null = first ? [] : null;
    const stockMat: number[][] | null = first ? [] : null;
    if (first && mat && stockMat) {
      for (let r = 0; r < first.rows; r++) {
        const row: number[] = [];
        const sRow: number[] = [];
        for (let c = 0; c < first.cols; c++) {
          row.push(this.currentRom[first.address + r * first.cols + c] ?? 0);
          sRow.push(this.originalRom[first.address + r * first.cols + c] ?? 0);
        }
        mat.push(row);
        stockMat.push(sRow);
      }
    }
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

function getScalarRawHexInput(container: HTMLElement): HTMLInputElement {
  const el = container.querySelector('input[aria-label="Raw hex byte value"]') as HTMLInputElement | null;
  assert.ok(el, 'expected Raw Hex input inside ScalarFlagEditor');
  return el;
}

function getErrorBannerText(container: HTMLElement): string | null {
  return container.querySelector('[data-testid="scalar-write-error"]')?.textContent?.trim() ?? null;
}

function getIncrementButton(container: HTMLElement): HTMLButtonElement {
  const btn = container.querySelector('button[aria-label="Increment scalar value"]') as HTMLButtonElement | null;
  assert.ok(btn, 'expected Increment scalar value button');
  return btn;
}

function getApplyButton(container: HTMLElement): HTMLButtonElement {
  const btn = container.querySelector('button[type="submit"]') as HTMLButtonElement | null;
  assert.ok(btn, 'expected Apply submit button');
  return btn;
}

function getSetRawButton(container: HTMLElement): HTMLButtonElement {
  const btn = Array.from(container.querySelectorAll('button')).find(
    (b) => b.textContent?.trim() === 'Set'
  ) as HTMLButtonElement | undefined;
  assert.ok(btn, 'expected Set button for Raw Hex');
  return btn;
}

function getRevertButton(container: HTMLElement): HTMLButtonElement {
  const btn = Array.from(container.querySelectorAll('button')).find((b) =>
    b.textContent?.includes('Revert Stock')
  ) as HTMLButtonElement | undefined;
  assert.ok(btn, 'expected Revert Stock button');
  return btn;
}

test('G11.1-A [Pure unit]: formatScalarWriteErrorMessage scrubs all POSIX/Windows/relative/quoted/nested paths while preserving technical context', () => {
  const leakCases: Array<{ name: string; input: unknown; forbidden: string[]; mustKeep: string[] }> = [
    {
      name: 'bare POSIX path',
      input: 'Cannot open /root/ecu.bin at 0x0010 (ERR_IO_01)',
      forbidden: ['/root/ecu.bin', '/root'],
      mustKeep: ['[path]', '0x0010', 'ERR_IO_01'],
    },
    {
      name: 'single-quoted POSIX path',
      input: "Failed opening '/root/ecu.bin' for map_id=rev_limit",
      forbidden: ['/root/ecu.bin', '/root'],
      mustKeep: ["'[path]'", 'map_id=rev_limit'],
    },
    {
      name: 'key=value POSIX path',
      input: 'Write rejected: path=/tmp/a.bin offset=0x40 ERR_BOUNDS_42',
      forbidden: ['/tmp/a.bin', '/tmp'],
      mustKeep: ['path=[path]', 'offset=0x40', 'ERR_BOUNDS_42'],
    },
    {
      name: 'key=quoted POSIX path',
      input: 'file="/home/user/project/firmware.bin" write rejected at 0x1000',
      forbidden: ['/home/user/project/firmware.bin', '/home/user'],
      mustKeep: ['file="[path]"', '0x1000'],
    },
    {
      name: 'relative crates path with line/col',
      input: 'Parser rejected cell in crates/kivi-scanner/src/parser.rs:88:12 for map FUEL_MAIN',
      forbidden: ['crates/kivi-scanner', 'parser.rs'],
      mustKeep: ['[path]', 'FUEL_MAIN'],
    },
    {
      name: 'unquoted Windows path',
      input: 'ROM lock denied at C:\\Users\\User\\firmware.bin offset=0x20',
      forbidden: ['C:\\Users\\User', 'firmware.bin'],
      mustKeep: ['[path]', 'offset=0x20'],
    },
    {
      name: 'quoted Windows path with spaces',
      input: 'Cannot write "C:\\Users\\John Doe\\Desktop\\my ecu.bin" (0xDEAD)',
      forbidden: ['John Doe', 'my ecu.bin'],
      mustKeep: ['"[path]"', '0xDEAD'],
    },
    {
      name: 'parenthesized POSIX path with line:col',
      input: 'Write refused (/var/data/a.bin:12:4) code=E_RDONLY',
      forbidden: ['/var/data/a.bin', 'a.bin'],
      mustKeep: ['([path])', 'code=E_RDONLY'],
    },
    {
      name: 'UNC share path',
      input: 'Network error \\\\fileserver\\tuning\\rom.bin at 0x0200',
      forbidden: ['fileserver', 'rom.bin'],
      mustKeep: ['[path]', '0x0200'],
    },
    {
      name: 'file URI and JS stack frames',
      input: new Error(
        'Checksum mismatch at 0x03FC file:///root/secret/ecu.bin\n    at patchMap (file:///app/src/romBridge.ts:12:3)'
      ),
      forbidden: ['/root/secret', 'romBridge.ts', 'at patchMap'],
      mustKeep: ['0x03FC', '[path]'],
    },
    {
      name: 'nested Error cause chain',
      input: Object.assign(new Error('Scalar write blocked at 0x0010'), {
        cause: new Error('Permission denied on "/opt/ecu/bins/stock.bin"\n    at fsWrite (node:fs:1:1)'),
      }),
      forbidden: ['/opt/ecu', 'stock.bin', 'fsWrite'],
      mustKeep: ['Scalar write blocked at 0x0010', 'Permission denied on "[path]"'],
    },
    {
      name: 'quoted file URI containing spaces',
      input: 'Failed opening "file:///Users/John Doe/ecu.bin" at 0x10',
      forbidden: ['Users', 'John Doe', 'ecu.bin'],
      mustKeep: ['Failed opening "[path]" at 0x10'],
    },
    {
      name: 'escaped quotes inside quoted POSIX path',
      input: 'Failed opening "/root/foo\\"bar/ecu.bin" at 0x10',
      forbidden: ['/root', 'foo', 'bar', 'ecu.bin'],
      mustKeep: ['Failed opening "[path]" at 0x10'],
    },
    {
      name: 'home-relative tilde path',
      input: 'Failed opening ~/secret/ecu.bin',
      forbidden: ['~/', 'secret', 'ecu.bin'],
      mustKeep: ['Failed opening [path]'],
    },
    {
      name: 'non-allowlisted relative path with ext and line:col',
      input: 'Failed in builds/release/firmware.bin:12:4 at 0x20',
      forbidden: ['builds/', 'release', 'firmware.bin'],
      mustKeep: ['Failed in [path] at 0x20'],
    },
    {
      name: 'JSON escaped forward slashes in path',
      input: '{"path":"\\/root\\/secret\\/ecu.bin"}',
      forbidden: ['/root', 'secret', 'ecu.bin'],
      mustKeep: ['"[path]"'],
    },
    {
      name: 'unquoted POSIX path with spaces before filename slash',
      input: 'Cannot open /root/My ECU Files/test.bin at 0x10',
      forbidden: ['/root', 'My ECU Files', 'test.bin'],
      mustKeep: ['Cannot open [path] at 0x10'],
    },
    {
      name: 'two POSIX paths separated by prose and hex address',
      input: 'Cannot open /root/ecu.bin at 0x0010 and /tmp/other.bin (ERR_IO_01)',
      forbidden: ['/root', 'ecu.bin', '/tmp', 'other.bin'],
      mustKeep: ['[path] at 0x0010 and [path] (ERR_IO_01)'],
    },
    {
      name: 'unquoted Windows Program Files path with spaces',
      input: 'Cannot open C:\\Program Files (x86)\\ECU\\rom.bin (E_PERM)',
      forbidden: ['Program Files', 'ECU', 'rom.bin'],
      mustKeep: ['Cannot open [path] (E_PERM)'],
    },
  ];

  for (const tc of leakCases) {
    const out = formatScalarWriteErrorMessage(tc.input);
    for (const bad of tc.forbidden) {
      assert.equal(out.includes(bad), false, `[${tc.name}] leaked "${bad}" in "${out}"`);
    }
    for (const good of tc.mustKeep) {
      assert.ok(out.includes(good), `[${tc.name}] over-sanitized "${good}" from "${out}"`);
    }
  }

  assert.equal(
    formatScalarWriteErrorMessage({ code: 'E_LOCKED', detail: 'Read only' }),
    'E_LOCKED: Read only'
  );
  assert.equal(
    formatScalarWriteErrorMessage({ unknown: 123 }),
    'Failed to apply scalar change. ROM was not modified.'
  );

  // Legitimate ECU units, prose slashes, hex values, map IDs, addresses, and expressions must remain verbatim
  const safeMessages = [
    'Out of range for map_id=rev_limit at 0x0010..0x0012 (offset=0x40, u16/little, unit km/h, eq X / 2, raw 0x10/0x20, ERR_CLAMP_99)',
    'Cannot apply: target/actual value mismatch',
    'Unit error: src/dest buffer size',
    'Bad unit /rev/min at 0x10',
    'Out of range X/2, A/B, km/h, 0x10/0x20, X * 0.5 - 40',
  ];
  for (const msg of safeMessages) {
    assert.equal(formatScalarWriteErrorMessage(msg), msg);
  }
});

test('G11.1-B & G11.1-E [Mounted WorkspaceTabContent + DetachedWorkspaceWindow + StandaloneWindowHost]: Secondary & detached commits surface exact sanitized backend error, roll back UI/draft/ROM, and handle stock no-op', async () => {
  const table2D = make2dMap({ id: 'primary_2d', address: 0x30 });
  const scalar = makeScalarMap({ id: 'sec_scalar', name: 'Sec Scalar', address: 0x10 });
  const backend = new SimulatedDesktopRomBackend(
    256,
    [table2D, scalar],
    [
      [0x10, 50],
      [0x30, 1],
      [0x31, 2],
      [0x32, 3],
      [0x33, 4],
    ]
  );
  backend.currentRom[0x10] = 90; // Modified relative to stock 50
  backend.install();
  backend.seedStore(table2D.id); // Primary selected is 2D table -> secondary pane is !isPrimarySelected!

  // 1. Secondary WorkspaceTabContent (!isPrimarySelected): scaled commit & raw hex commit preserve specific error
  const tabMount = await mountTracked(
    ReactMod.createElement(WorkspaceTabContent, {
      tab: { id: 'sec-tab', kind: 'map-table', title: scalar.name, mapId: scalar.id },
      mapDef: scalar,
      onRevertToOriginal: async (m, sel) => {
        await useMapStore.getState().revertMapToOriginal(m, sel ?? null);
      },
    })
  );
  await flushMicrotasks();
  assert.equal(getScalarInput(tabMount.container).value, '90');
  // Verify bounded DOM inspection so failing DOM assertions can never traverse React Fiber graphs into OOM.
  const inspectedContainer = inspect(tabMount.container, { depth: 5 });
  assert.ok(inspectedContainer.length < 200, `expected bounded DOM inspect string, got len=${inspectedContainer.length}`);

  backend.nextPatchHandler = async () => {
    throw new Error('Custom EEPROM block locked at "/root/ecus/me7.bin" (0x0010)');
  };
  await flushAct(async () => {
    setControlValue(getScalarInput(tabMount.container), '145');
  });
  await flushAct(async () => {
    getApplyButton(tabMount.container).click();
    await drainMicrotasks();
  });
  const secErr = getErrorBannerText(tabMount.container) ?? '';
  assert.match(secErr, /Custom EEPROM block locked at "\[path\]" \(0x0010\)/);
  assert.doesNotMatch(secErr, /Operation was rejected and did not modify the ROM/i);
  assert.equal(getScalarInput(tabMount.container).value, '90', 'secondary scalar draft rolled back');
  assert.equal(backend.currentRom[0x10], 90);

  // Raw hex commit rejection on secondary WorkspaceTabContent preserves specific backend message & rolls back raw hex draft
  backend.nextPatchRawHandler = async () => {
    throw new Error('Raw hex write prohibited at path=/tmp/locked.bin (0x5A)');
  };
  await flushAct(async () => {
    setControlValue(getScalarRawHexInput(tabMount.container), '0x7F');
  });
  await flushAct(async () => {
    getSetRawButton(tabMount.container).click();
    await drainMicrotasks();
  });
  assert.match(
    getErrorBannerText(tabMount.container) ?? '',
    /Raw hex write prohibited at path=\[path\] \(0x5A\)/
  );
  assert.equal(getScalarRawHexInput(tabMount.container).value, '0x5A');
  assert.equal(backend.currentRom[0x10], 90);

  // Retry succeeds and clears error
  await flushAct(async () => {
    getIncrementButton(tabMount.container).click();
    await drainMicrotasks();
  });
  assert.equal(getErrorBannerText(tabMount.container), null);
  assert.equal(backend.currentRom[0x10], 91);
  assert.equal(getScalarInput(tabMount.container).value, '91');
  await tabMount.unmount();

  // 2. Mounted DetachedWorkspaceWindow: scaled commit fail, revert fail, stock no-op, retry, unmount while pending
  const detachedMount = await mountTracked(
    ReactMod.createElement(DetachedWorkspaceWindow, {
      tab: { id: 'float-1', kind: 'map-table', title: scalar.name, mapId: scalar.id },
      cascadeIndex: 0,
      mapDef: scalar,
      displayMode: 'engineering',
      onCellDisplayModeChange: () => {},
      palette: 'classic',
      onPaletteChange: () => {},
      hexMarks: [],
      hexJumpAddress: null,
      onCreateMapFromHex: () => {},
      onPatchByte: () => true,
      waveformPitch: 16,
      onWaveformPitchChange: () => {},
      waveformIs16Bit: false,
      waveformIsBigEndian: false,
      diffRegions: [],
      detectedCandidates: [],
      onSelectWaveformRange: () => {},
      onJumpToWaveform: () => {},
      onRevertToOriginal: async (targetMap, sel) => {
        await useMapStore.getState().revertMapToOriginal(targetMap, sel ?? null);
      },
      onEditMapProperties: () => {},
      onSetKind: () => {},
      onDock: () => {},
      onClose: () => {},
    })
  );
  await flushMicrotasks();

  backend.nextPatchHandler = async () => {
    throw new Error('Detached commit blocked at C:\\Users\\Tuner\\bin.bin');
  };
  await flushAct(async () => {
    getIncrementButton(detachedMount.container).click();
    await drainMicrotasks();
  });
  assert.match(
    getErrorBannerText(detachedMount.container) ?? '',
    /Detached commit blocked at \[path\]/
  );
  assert.equal(backend.currentRom[0x10], 91);

  backend.nextRevertHandler = async () => {
    throw new Error('Detached revert refused by guard');
  };
  await flushAct(async () => {
    getRevertButton(detachedMount.container).click();
    await drainMicrotasks();
  });
  assert.match(
    getErrorBannerText(detachedMount.container) ?? '',
    /Detached revert refused by guard/
  );
  assert.equal(backend.currentRom[0x10], 91);

  // Revert succeeds -> restores stock 50, clears error; second Revert when already stock shows NO false error
  await flushAct(async () => {
    getRevertButton(detachedMount.container).click();
    await drainMicrotasks();
  });
  assert.equal(backend.currentRom[0x10], 50);
  assert.equal(getErrorBannerText(detachedMount.container), null);
  await flushAct(async () => {
    getRevertButton(detachedMount.container).click();
    await drainMicrotasks();
  });
  assert.equal(getErrorBannerText(detachedMount.container), null, 'already-at-stock revert must not show false error');

  // Unmount DetachedWorkspaceWindow while commit is pending
  const pendingDetached = createDeferred<boolean>();
  backend.nextPatchHandler = () => pendingDetached.promise;
  await flushAct(async () => {
    getIncrementButton(detachedMount.container).click();
    await Promise.resolve();
  });
  await detachedMount.unmount();
  await flushAct(async () => {
    pendingDetached.reject(new Error('Settled after detached unmount'));
    await drainMicrotasks();
  });

  // 3. Mounted StandaloneWindowHost popout tab: authentic !isPrimarySelected state (selectedMapId: null),
  // commit fail + revert fail + rom-updated sync clearing error
  backend.currentRom[0x10] = 65;
  backend.seedStore(null);
  const standaloneMount = await mountTracked(
    ReactMod.createElement(StandaloneWindowHost, {
      tabParams: { tabId: 'popout-1', kind: 'map-table', title: scalar.name, mapId: scalar.id },
    })
  );
  await flushMicrotasks();
  assert.equal(getScalarInput(standaloneMount.container).value, '65');

  backend.nextPatchHandler = async () => {
    throw new Error('Standalone popout write denied');
  };
  await flushAct(async () => {
    getIncrementButton(standaloneMount.container).click();
    await drainMicrotasks();
  });
  assert.match(getErrorBannerText(standaloneMount.container) ?? '', /Standalone popout write denied/);

  backend.nextRevertHandler = async () => {
    throw new Error('Standalone popout revert denied');
  };
  await flushAct(async () => {
    getRevertButton(standaloneMount.container).click();
    await drainMicrotasks();
  });
  assert.match(getErrorBannerText(standaloneMount.container) ?? '', /Standalone popout revert denied/);

  // Simulate another window mutating ROM and emitting workspace sync event -> clears stale standalone error
  backend.currentRom[0x10] = 72;
  const syncListeners = eventListeners.get('kivituner:workspace-sync') ?? [];
  assert.ok(syncListeners.length > 0, 'expected StandaloneWindowHost to subscribe to workspace sync events');
  await flushAct(async () => {
    for (const listener of syncListeners) {
      listener({
        payload: {
          senderId: 'other-window',
          payload: {
            type: 'rom-updated',
            activeDocId: 'doc-1',
            revision: 99,
            sourceWindowId: 'other-window',
          },
        },
      });
    }
    await drainMicrotasks();
  });
  assert.equal(getErrorBannerText(standaloneMount.container), null);
  assert.equal(getScalarInput(standaloneMount.container).value, '72');
});

test('G11.1-C [Mounted Secondary WorkspaceTabContent + useMapMatrix]: All 6 concurrent & optimistic rollback scenarios preserve authoritative state and UI', async () => {
  const table2D = make2dMap({ id: 'primary_2d', address: 0x30 });
  const scalarA = makeScalarMap({ id: 'scalar_a', name: 'Scalar A', address: 0x10 });
  const scalarB = makeScalarMap({ id: 'scalar_b', name: 'Scalar B', address: 0x12 });
  const backend = new SimulatedDesktopRomBackend(
    256,
    [table2D, scalarA, scalarB],
    [
      [0x10, 50],
      [0x12, 33],
      [0x30, 1],
      [0x31, 2],
      [0x32, 3],
      [0x33, 4],
    ]
  );
  backend.install();
  backend.seedStore(table2D.id); // Keep secondary scalar in !isPrimarySelected mode

  const mount = await mountTracked(
    ReactMod.createElement(WorkspaceTabContent, {
      tab: { id: 'conc-tab', kind: 'map-table', title: scalarA.name, mapId: scalarA.id },
      mapDef: scalarA,
    })
  );
  await flushMicrotasks();
  assert.equal(getScalarInput(mount.container).value, '50');

  // Case 1: Write A fails, Write B succeeds -> UI displays B (60), error cleared
  const c1A = createDeferred<boolean>();
  const c1B = createDeferred<boolean>();
  let c1Count = 0;
  backend.nextPatchHandler = () => {
    c1Count += 1;
    if (c1Count === 1) {
      backend.nextPatchHandler = () => c1B.promise;
      return c1A.promise;
    }
    return c1B.promise;
  };
  await flushAct(async () => {
    setControlValue(getScalarInput(mount.container), '55');
  });
  await flushAct(async () => {
    getApplyButton(mount.container).click();
    await Promise.resolve();
  });
  await flushAct(async () => {
    setControlValue(getScalarInput(mount.container), '60');
  });
  await flushAct(async () => {
    getApplyButton(mount.container).click();
    await Promise.resolve();
  });
  await flushAct(async () => {
    c1A.reject(new Error('Write A rejected'));
    c1B.resolve(true);
    await drainMicrotasks();
  });
  assert.equal(backend.currentRom[0x10], 60);
  assert.equal(getScalarInput(mount.container).value, '60');
  assert.equal(getErrorBannerText(mount.container), null);

  // Case 2: Write A succeeds (70), Write B fails (80) -> UI rolls back to A (70, NEVER 60!), B error shown
  const c2A = createDeferred<boolean>();
  const c2B = createDeferred<boolean>();
  let c2Count = 0;
  backend.nextPatchHandler = () => {
    c2Count += 1;
    if (c2Count === 1) {
      backend.nextPatchHandler = () => c2B.promise;
      return c2A.promise;
    }
    return c2B.promise;
  };
  await flushAct(async () => {
    setControlValue(getScalarInput(mount.container), '70');
  });
  await flushAct(async () => {
    getApplyButton(mount.container).click();
    await Promise.resolve();
  });
  await flushAct(async () => {
    setControlValue(getScalarInput(mount.container), '80');
  });
  await flushAct(async () => {
    getApplyButton(mount.container).click();
    await Promise.resolve();
  });
  await flushAct(async () => {
    c2A.resolve(true);
    c2B.reject(new Error('Write B failed'));
    await drainMicrotasks();
  });
  assert.equal(backend.currentRom[0x10], 70);
  assert.equal(getScalarInput(mount.container).value, '70', 'must roll back to Write A committed value (70), not initial or B');
  assert.match(getErrorBannerText(mount.container) ?? '', /Write B failed/);

  // Case 3: Two consecutive overlapping writes BOTH fail -> UI rolls back to 70 (NOT Write 1's 75), latest error shown
  const c3A = createDeferred<boolean>();
  const c3B = createDeferred<boolean>();
  let c3Count = 0;
  backend.nextPatchHandler = () => {
    c3Count += 1;
    if (c3Count === 1) {
      backend.nextPatchHandler = () => c3B.promise;
      return c3A.promise;
    }
    return c3B.promise;
  };
  await flushAct(async () => {
    setControlValue(getScalarInput(mount.container), '75');
  });
  await flushAct(async () => {
    getApplyButton(mount.container).click();
    await Promise.resolve();
  });
  await flushAct(async () => {
    setControlValue(getScalarInput(mount.container), '85');
  });
  await flushAct(async () => {
    getApplyButton(mount.container).click();
    await Promise.resolve();
  });
  await flushAct(async () => {
    c3A.reject(new Error('Double fail 1'));
    c3B.reject(new Error('Double fail 2'));
    await drainMicrotasks();
  });
  assert.equal(backend.currentRom[0x10], 70);
  assert.equal(getScalarInput(mount.container).value, '70');
  assert.match(getErrorBannerText(mount.container) ?? '', /Double fail 2/);

  // Case 4: Two writes overlap & resolve in reverse order (2 settles before 1) -> stale error from 1 cannot overwrite 2
  const origPatch = useMapStore.getState().patchActiveMapCells;
  const r1 = createDeferred<void>();
  const r2 = createDeferred<void>();
  let rCall = 0;
  useMapStore.setState({
    patchActiveMapCells: (async () => {
      rCall += 1;
      return rCall === 1 ? r1.promise : r2.promise;
    }) as typeof origPatch,
  });
  try {
    await flushAct(async () => {
      getIncrementButton(mount.container).click();
    });
    await flushAct(async () => {
      getIncrementButton(mount.container).click();
    });
    await flushAct(async () => {
      r2.resolve();
      await drainMicrotasks();
    });
    assert.equal(getErrorBannerText(mount.container), null);
    await flushAct(async () => {
      r1.reject(new Error('Reverse-order stale error'));
      await drainMicrotasks();
    });
    assert.equal(getErrorBannerText(mount.container), null, 'reverse-order older failure must not surface');
  } finally {
    useMapStore.setState({ patchActiveMapCells: origPatch });
  }

  // Case 5: Map & document switches while write is pending -> stale failure never leaks into new map/doc
  const pendingMapSwitch = createDeferred<boolean>();
  backend.nextPatchHandler = () => pendingMapSwitch.promise;
  await flushAct(async () => {
    getIncrementButton(mount.container).click();
    await Promise.resolve();
  });
  await mount.rerender(
    ReactMod.createElement(WorkspaceTabContent, {
      tab: { id: 'conc-tab-b', kind: 'map-table', title: scalarB.name, mapId: scalarB.id },
      mapDef: scalarB,
    })
  );
  await flushAct(async () => {
    pendingMapSwitch.reject(new Error('Late error after mapDef switch'));
    await drainMicrotasks();
  });
  assert.equal(getScalarInput(mount.container).value, '33');
  assert.equal(getErrorBannerText(mount.container), null);

  // Case 5b: isPrimarySelected transition (false -> true -> primary edit -> false) never flashes stale data or rolls back to stale state
  await flushAct(async () => {
    useMapStore.getState().selectMap(scalarB.id);
    await useMapStore.getState().extractMatrix(scalarB);
    await useMapStore.getState().patchActiveMapCells(scalarB, [{ row: 0, col: 0, value: 77 }]);
    await drainMicrotasks();
  });
  assert.equal(backend.currentRom[0x12], 77);
  assert.equal(getScalarInput(mount.container).value, '77');

  // Switch primary away from scalarB while extract_map_matrix_with_status is held in-flight
  const slowExtract = createDeferred<{
    matrix: number[][];
    engineering_matrix: number[][];
    raw_matrix: number[][];
    failed_cells: Array<[number, number]>;
    conversion_error: string | null;
  }>();
  const origInvoke = (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: Record<string, unknown>) => Promise<unknown> } }).__TAURI_INTERNALS__.invoke;
  let holdScalarBExtract = true;
  (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: Record<string, unknown>) => Promise<unknown> } }).__TAURI_INTERNALS__.invoke = async (
    cmd: string,
    args: Record<string, unknown>
  ) => {
    if (
      holdScalarBExtract &&
      cmd === 'extract_map_matrix_with_status' &&
      (args.mapDef as MapDef | undefined)?.id === scalarB.id
    ) {
      holdScalarBExtract = false;
      return slowExtract.promise;
    }
    return origInvoke(cmd, args);
  };
  try {
    await flushAct(async () => {
      useMapStore.getState().selectMap(table2D.id);
      await useMapStore.getState().extractMatrix(table2D);
      await drainMicrotasks();
    });
    // Immediately after flipping isPrimarySelected false, secondary MUST show 77 (never stale 33)
    assert.equal(getScalarInput(mount.container).value, '77');
    backend.nextPatchHandler = async () => {
      throw new Error('Failed before slow extract');
    };
    await flushAct(async () => {
      getIncrementButton(mount.container).click();
      await drainMicrotasks();
    });
    assert.equal(getScalarInput(mount.container).value, '77', 'must roll back to 77, never stale pre-primary 33');
    assert.match(getErrorBannerText(mount.container) ?? '', /Failed before slow extract/);
    await flushAct(async () => {
      slowExtract.resolve({
        matrix: [[77]],
        engineering_matrix: [[77]],
        raw_matrix: [[77]],
        failed_cells: [],
        conversion_error: null,
      });
      await drainMicrotasks();
    });
    assert.equal(getScalarInput(mount.container).value, '77');
  } finally {
    (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: Record<string, unknown>) => Promise<unknown> } }).__TAURI_INTERNALS__.invoke = origInvoke;
  }

  // Case 6: Unmount while write is pending -> zero React warnings & zero unhandled rejections
  const consoleErrors: unknown[][] = [];
  const origConsoleError = console.error;
  console.error = (...args: unknown[]) => {
    consoleErrors.push(args);
  };
  try {
    const pendingUnmount = createDeferred<boolean>();
    backend.nextPatchHandler = () => pendingUnmount.promise;
    await flushAct(async () => {
      getIncrementButton(mount.container).click();
      await Promise.resolve();
    });
    await mount.unmount();
    await flushAct(async () => {
      pendingUnmount.reject(new Error('Settled after unmount'));
      await drainMicrotasks();
    });
    const unmountWarnings = consoleErrors.filter((a) =>
      a.some((item) => /unmounted component|Can't perform a React state update/i.test(String(item)))
    );
    assert.equal(unmountWarnings.length, 0);
  } finally {
    console.error = origConsoleError;
  }
});

test('G11.1-D [Mounted App + Mocked Tauri IPC]: Stale error auto-clears across Undo, Redo, Revert, Hex edit, Grid edit, and stays isolated from unrelated rerenders or sibling map edits', async () => {
  const scalar = makeScalarMap({ id: 'life_scalar', name: 'Lifecycle Scalar', address: 0x10 });
  const sibling = make2dMap({ id: 'sibling_map', name: 'Sibling Map', address: 0x30 });
  const backend = new SimulatedDesktopRomBackend(
    256,
    [scalar, sibling],
    [
      [0x10, 50],
      [0x30, 10],
      [0x31, 20],
      [0x32, 30],
      [0x33, 40],
    ]
  );
  backend.install();
  backend.seedStore(scalar.id);
  const mount = await mountTracked(ReactMod.createElement(AppComponent));
  await flushMicrotasks();

  const induceFailure = async (msg: string) => {
    backend.nextPatchHandler = async () => {
      throw new Error(msg);
    };
    await flushAct(async () => {
      getIncrementButton(mount.container).click();
      await drainMicrotasks();
    });
    assert.match(getErrorBannerText(mount.container) ?? '', new RegExp(msg));
  };

  // Seed 1 valid edit (50 -> 55) so Undo has a real delta
  await flushAct(async () => {
    setControlValue(getScalarInput(mount.container), '55');
  });
  await flushAct(async () => {
    getApplyButton(mount.container).click();
    await drainMicrotasks();
  });
  assert.equal(backend.currentRom[0x10], 55);

  // 1. Unrelated store rerender & sibling map edit MUST NOT clear active error on this scalar!
  await induceFailure('Active fault 1');
  await flushAct(async () => {
    useMapStore.setState({ visFilterMode: 'max' });
    await drainMicrotasks();
  });
  assert.match(getErrorBannerText(mount.container) ?? '', /Active fault 1/, 'unrelated rerender must preserve error');

  await flushAct(async () => {
    await useMapStore.getState().patchActiveMapCells(sibling, [{ row: 0, col: 0, value: 99 }]);
    await drainMicrotasks();
  });
  assert.match(getErrorBannerText(mount.container) ?? '', /Active fault 1/, 'sibling map edit must NOT clear scalar error');

  // 2. Undo changing scalar (55 -> 50) MUST clear stale error
  await flushAct(async () => {
    await useMapStore.getState().undoEdit(); // undo sibling 0x30 edit first
    await useMapStore.getState().undoEdit(); // undo scalar 55 -> 50
    await drainMicrotasks();
  });
  assert.equal(getScalarInput(mount.container).value, '50');
  assert.equal(getErrorBannerText(mount.container), null, 'Undo updating scalar must clear stale error');

  // 3. Redo changing scalar (50 -> 55) MUST clear stale error
  await induceFailure('Active fault 2');
  await flushAct(async () => {
    await useMapStore.getState().redoEdit();
    await drainMicrotasks();
  });
  assert.equal(getScalarInput(mount.container).value, '55');
  assert.equal(getErrorBannerText(mount.container), null, 'Redo updating scalar must clear stale error');

  // 4. External Hex editor mutation at scalar offset (55 -> 77) MUST clear stale error
  await induceFailure('Active fault 3');
  await flushAct(async () => {
    await useMapStore.getState().patchRomBytes([{ offset: 0x10, bytes: [77] }], 'Hex edit scalar');
    await drainMicrotasks();
  });
  assert.equal(getScalarInput(mount.container).value, '77');
  assert.equal(getErrorBannerText(mount.container), null, 'Hex edit updating scalar must clear stale error');

  // 5. Grid/store patchActiveMapCells targeting scalar (77 -> 88) MUST clear stale error
  await induceFailure('Active fault 4');
  await flushAct(async () => {
    await useMapStore.getState().patchActiveMapCells(scalar, [{ row: 0, col: 0, value: 88 }], 'Grid edit');
    await drainMicrotasks();
  });
  assert.equal(getScalarInput(mount.container).value, '88');
  assert.equal(getErrorBannerText(mount.container), null, 'Store/grid edit updating scalar must clear stale error');

  // 6. Store revertMapToOriginal restoring stock (88 -> 50) MUST clear stale error
  await induceFailure('Active fault 5');
  await flushAct(async () => {
    await useMapStore.getState().revertMapToOriginal(scalar);
    await drainMicrotasks();
  });
  assert.equal(getScalarInput(mount.container).value, '50');
  assert.equal(getErrorBannerText(mount.container), null, 'Menu/store revert restoring scalar must clear stale error');

  // 7. Regression checks for optimistic Raw Hex & Bitmask failures + consecutive identical failures:
  // unrelated sibling map edit MUST NOT clear active error, whereas external scalar mutation MUST clear it.
  backend.nextPatchRawHandler = async () => {
    throw new Error('Raw hex locked cell');
  };
  await flushAct(async () => {
    setControlValue(getScalarRawHexInput(mount.container), '0x7F');
  });
  await flushAct(async () => {
    getSetRawButton(mount.container).click();
    await drainMicrotasks();
  });
  assert.match(getErrorBannerText(mount.container) ?? '', /Raw hex locked cell/);
  await flushAct(async () => {
    await useMapStore.getState().patchActiveMapCells(sibling, [{ row: 0, col: 0, value: 111 }]);
    await drainMicrotasks();
  });
  assert.match(
    getErrorBannerText(mount.container) ?? '',
    /Raw hex locked cell/,
    'sibling edit after optimistic Raw Hex failure must NOT clear scalar error'
  );

  const bit0Btn = mount.container.querySelector('button[aria-label^="Bit 0 "]') as HTMLButtonElement | null;
  assert.ok(bit0Btn, 'expected Bit 0 bitmask button');
  backend.nextPatchRawHandler = async () => {
    throw new Error('Bitmask locked cell');
  };
  await flushAct(async () => {
    bit0Btn.click();
    await drainMicrotasks();
  });
  assert.match(getErrorBannerText(mount.container) ?? '', /Bitmask locked cell/);
  // Consecutive identical error message must re-arm baseline properly
  backend.nextPatchRawHandler = async () => {
    throw new Error('Bitmask locked cell');
  };
  await flushAct(async () => {
    bit0Btn.click();
    await drainMicrotasks();
  });
  await flushAct(async () => {
    await useMapStore.getState().patchActiveMapCells(sibling, [{ row: 0, col: 0, value: 112 }]);
    await drainMicrotasks();
  });
  assert.match(
    getErrorBannerText(mount.container) ?? '',
    /Bitmask locked cell/,
    'sibling edit after optimistic Bitmask failure must NOT clear scalar error'
  );

  await flushAct(async () => {
    await useMapStore.getState().patchRomBytes([{ offset: 0x10, bytes: [61] }], 'Hex clear after bitmask');
    await drainMicrotasks();
  });
  assert.equal(getScalarInput(mount.container).value, '61');
  assert.equal(getErrorBannerText(mount.container), null);
  await mount.unmount();

  // 8. Secondary WorkspaceTabContent optimistic increment failure + sibling map edit keeps error;
  // external scalar hex mutation clears it
  backend.seedStore(sibling.id);
  const secMount = await mountTracked(
    ReactMod.createElement(WorkspaceTabContent, {
      tab: { id: 'sec-lifecycle', kind: 'map-table', title: scalar.name, mapId: scalar.id },
      mapDef: scalar,
      onRevertToOriginal: async (m, sel) => {
        await useMapStore.getState().revertMapToOriginal(m, sel ?? null);
      },
    })
  );
  await flushMicrotasks();
  assert.equal(getScalarInput(secMount.container).value, '61');

  backend.nextPatchHandler = async () => {
    throw new Error('Secondary locked cell');
  };
  await flushAct(async () => {
    getIncrementButton(secMount.container).click();
    await drainMicrotasks();
  });
  assert.match(getErrorBannerText(secMount.container) ?? '', /Secondary locked cell/);

  await flushAct(async () => {
    await useMapStore.getState().patchActiveMapCells(sibling, [{ row: 0, col: 0, value: 115 }]);
    await drainMicrotasks();
  });
  assert.match(
    getErrorBannerText(secMount.container) ?? '',
    /Secondary locked cell/,
    'sibling edit after secondary optimistic failure must NOT clear scalar error'
  );

  await flushAct(async () => {
    await useMapStore.getState().patchRomBytes([{ offset: 0x10, bytes: [62] }], 'Hex edit clearing secondary');
    await drainMicrotasks();
  });
  assert.equal(getScalarInput(secMount.container).value, '62');
  assert.equal(getErrorBannerText(secMount.container), null);
});

test('G11.1 Section 4 [Browser Store]: revertMapToOriginal rejects invalid selections and mixed OOB maps while preserving ROM bytes and undo stack', async () => {
  const stock = new Uint8Array([10, 20, 30, 40, 50, 60, 70, 80]);
  await useMapStore.getState().loadRomBuffer(stock, undefined, { label: 'browser-parity.bin' });

  const rwMap = makeScalarMap({ id: 'rw_1', address: 2 });
  const partialOob = make2dMap({ id: 'partial_oob_2x2', address: 6 }); // only 2 bytes left -> (1,0) & (1,1) OOB
  useMapStore.getState().setMaps([rwMap, partialOob]);
  await useMapStore.getState().patchActiveMapRawCells(rwMap, [{ row: 0, col: 0, value: 99 }]);

  const modifiedSnap = new Uint8Array(useMapStore.getState().romData!);
  const modifiedHash = useMapStore.getState().hashes!.sha256;
  const undoBefore = useMapStore.getState().undoStatus.undo_count;

  await assert.rejects(
    () => useMapStore.getState().revertMapToOriginal(rwMap, { minR: 0, maxR: 2, minC: 0, maxC: 0 }),
    /outside .* map bounds/i
  );
  await assert.rejects(
    () => useMapStore.getState().revertMapToOriginal(partialOob, null),
    /outside ROM bounds/i
  );

  assert.deepEqual(useMapStore.getState().romData, modifiedSnap);
  assert.equal(useMapStore.getState().hashes?.sha256, modifiedHash);
  assert.equal(useMapStore.getState().undoStatus.undo_count, undoBefore);
});
