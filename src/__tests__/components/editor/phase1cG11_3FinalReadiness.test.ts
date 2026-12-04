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
import type { BinaryHashes, MapDef } from '../../../types/kivi.ts';
import type { MapStoreState } from '../../../stores/mapStoreState.ts';
import type { WorkspaceTabContentProps } from '../../../components/workspace/WorkspaceTabContent.tsx';
import type { DetachedWorkspaceWindowProps } from '../../../components/workspace/DetachedWorkspaceWindow.tsx';
import type { WorkspaceViewportProps } from '../../../components/workspace/WorkspaceViewport.tsx';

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
let WorkspaceTabContent: React.FC<WorkspaceTabContentProps>;
let DetachedWorkspaceWindow: React.FC<DetachedWorkspaceWindowProps>;
let WorkspaceViewport: React.FC<WorkspaceViewportProps>;
let computeHashesLocal: (bytes: Uint8Array) => BinaryHashes;
let formatScalarWriteErrorMessage: (raw: unknown) => string;
let formatWriteErrorMessage: (raw: unknown, fallback?: string) => string;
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
let resolveEffectiveMapAxes: (
  map: MapDef | undefined,
  romSize?: number
) => {
  xLabels: (string | number)[];
  yLabels: (string | number)[];
  xAxisName: string;
  yAxisName: string;
  interpolationAxes: { x: number[] | null; y: number[] | null };
};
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

  ReactMod = await import('react');
  const storeMod = await import('../../../stores/useMapStore.ts');
  useMapStore = storeMod.useMapStore;
  computeHashesLocal = (await import('../../../lib/bridge/windowBridge.ts')).computeHashesLocal;
  const sfm = await import('../../../components/editor/scalarFlagModel.ts');
  formatScalarWriteErrorMessage = sfm.formatScalarWriteErrorMessage;
  formatWriteErrorMessage = sfm.formatWriteErrorMessage;
  const mrom = await import('../../../lib/matrixRom.ts');
  extractMatrixWithStatusFromRom = mrom.extractMatrixWithStatusFromRom;
  resolveEffectiveMapAxes = mrom.resolveEffectiveMapAxes;
  hydrateMapsAxesFromRom = (await import('../../../lib/xdfParser.ts')).hydrateMapsAxesFromRom;
  WorkspaceTabContent = (await import('../../../components/workspace/WorkspaceTabContent.tsx')).WorkspaceTabContent;
  DetachedWorkspaceWindow = (await import('../../../components/workspace/DetachedWorkspaceWindow.tsx')).DetachedWorkspaceWindow;
  WorkspaceViewport = (await import('../../../components/workspace/WorkspaceViewport.tsx')).WorkspaceViewport;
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

function setSelectValue(el: HTMLSelectElement, nextVal: string): void {
  const valueSetter = Object.getOwnPropertyDescriptor(window.HTMLSelectElement.prototype, 'value')?.set;
  if (valueSetter) {
    valueSetter.call(el, nextVal);
  } else {
    el.value = nextVal;
  }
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

function make2dMapWithRomAxes(overrides: Partial<MapDef> = {}): MapDef {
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

class SimulatedG113Backend {
  public readonly originalRom: Uint8Array;
  public currentRom: Uint8Array;
  public readonly maps: MapDef[];
  public undoStack: Array<{ label: string; writes: Array<{ offset: number; oldByte: number; newByte: number }> }> = [];
  public redoStack: Array<{ label: string; writes: Array<{ offset: number; oldByte: number; newByte: number }> }> = [];
  public nextPatchHandler:
    | ((mapDef: MapDef, edits: Array<{ row: number; col: number; value: number }>) => Promise<boolean> | boolean)
    | null = null;
  public nextRawPatchHandler:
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
  public nextPatchAxisHandler:
    | ((axisKind: 'x' | 'y', nextVals: number[]) => Promise<boolean> | boolean)
    | null = null;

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
      if ((cmd === 'patch_map_cells' || cmd === 'patch_map_raw_cells') && targetMap) {
        const edits = (args.edits as Array<{ row: number; col: number; value: number }>) ?? [];
        const custom = cmd === 'patch_map_raw_cells' ? this.nextRawPatchHandler : this.nextPatchHandler;
        if (cmd === 'patch_map_raw_cells') {
          this.nextRawPatchHandler = null;
        } else {
          this.nextPatchHandler = null;
        }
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
      if (cmd === 'revert_map_cells_to_original' && targetMap) {
        const auth = this.maps.find((m) => m.id === targetMap.id) ?? targetMap;
        const cells = (args.cells as Array<[number, number]> | null | undefined) ?? null;
        const coords: Array<[number, number]> =
          cells ??
          Array.from({ length: auth.rows }, (_, r) =>
            Array.from({ length: auth.cols }, (_, c): [number, number] => [r, c])
          ).flat();
        const writes: Array<{ offset: number; oldByte: number; newByte: number }> = [];
        for (const [r, c] of coords) {
          const off = auth.address + r * auth.cols + c;
          const oldByte = this.currentRom[off];
          const newByte = this.originalRom[off];
          if (oldByte !== newByte) {
            this.currentRom[off] = newByte;
            writes.push({ offset: off, oldByte, newByte });
          }
        }
        if (writes.length > 0) {
          this.undoStack.push({ label: `Revert ${auth.name}`, writes });
          this.redoStack.length = 0;
        }
        return {
          hashes: computeHashesLocal(this.currentRom),
          applied_cells: coords.length,
          changed_bytes: writes.length,
          undo: this.undoStatus(),
        };
      }
      if (cmd === 'patch_map_axis_and_resample' && targetMap) {
        const axisKind = (args.axisKind as 'x' | 'y') ?? 'x';
        const nextVals = (args.newBreakpoints as number[]) ?? [];
        const custom = this.nextPatchAxisHandler;
        this.nextPatchAxisHandler = null;
        if (custom) {
          const allow = await custom(axisKind, nextVals);
          if (!allow) throw new Error('Rejected axis patch');
        }
        return {
          hashes: computeHashesLocal(this.currentRom),
          applied_cells: nextVals.length,
          changed_bytes: 0,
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

  seedStore(selectedMapId: string | null, activeDocId = 'doc-1'): void {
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

function getRawHexInput(container: HTMLElement): HTMLInputElement {
  const el = container.querySelector('input[aria-label="Raw hex byte value"]') as HTMLInputElement | null;
  assert.ok(el, 'expected Raw Hex input inside ScalarFlagEditor');
  return el;
}

function getApplyButton(container: HTMLElement): HTMLButtonElement {
  const btn = container.querySelector('button[type="submit"]') as HTMLButtonElement | null;
  assert.ok(btn, 'expected Apply submit button');
  return btn;
}

test('G11.3-A [Pure unit]: Sanitizer closes all residual unquoted P3 bypasses without corrupting technical prose or ReDoS stalls', () => {
  const leakCases: Array<{ name: string; input: unknown; exact: string; forbidden: string[] }> = [
    // Windows single-folder, multi-folder, spaced, mixed separator, JSON-escaped, tilde-backslash
    {
      name: 'Windows single-folder spaced filename',
      input: 'Failed at D:\\backup file.BIN offset 0x10',
      exact: 'Failed at [path] offset 0x10',
      forbidden: ['D:', 'backup file', '.BIN'],
    },
    {
      name: 'Windows forward-slash single-folder spaced',
      input: 'Failed at D:/backup file.BIN offset 0x10',
      exact: 'Failed at [path] offset 0x10',
      forbidden: ['D:', 'backup file', '.BIN'],
    },
    {
      name: 'Windows ECU Projects spaced',
      input: 'Write blocked D:\\ECU Projects\\backup file.BIN (0x163594)',
      exact: 'Write blocked [path] (0x163594)',
      forbidden: ['D:', 'ECU Projects', 'backup file'],
    },
    {
      name: 'Windows deeply nested multi-space .hex',
      input: 'Denied C:\\Users\\User\\My ECU Backups\\firmware.hex at 0x10',
      exact: 'Denied [path] at 0x10',
      forbidden: ['C:', 'Users', 'My ECU Backups', 'firmware.hex'],
    },
    {
      name: 'tilde-backslash Windows home relative spaced',
      input: 'Failed at ~\\ECU Backup\\firmware.bin offset 0x10',
      exact: 'Failed at [path] offset 0x10',
      forbidden: ['~', 'ECU Backup', 'firmware.bin'],
    },
    {
      name: 'JSON-escaped Windows backslashes',
      input: 'C:\\\\Users\\\\John Doe\\\\ecu.bin',
      exact: '[path]',
      forbidden: ['C:', 'Users', 'John Doe', 'ecu.bin'],
    },
    {
      name: 'mixed slash & backslash Windows path',
      input: 'C:/Users\\John Doe/ECU Backup\\firmware.BIN',
      exact: '[path]',
      forbidden: ['Users', 'John Doe', 'ECU Backup', 'firmware.BIN'],
    },
    {
      name: 'Windows folder containing extension token & ampersand',
      input: 'Failed C:\\Users\\R&D Team\\backup.bin files\\ecu.bin at 0x163594',
      exact: 'Failed [path] at 0x163594',
      forbidden: ['R&D', 'Team', 'backup.bin', 'files', 'ecu.bin'],
    },
    // POSIX single-folder, non-allowlisted spaced, ampersand, stopwords, dotted folders, >4 spaces
    {
      name: 'POSIX single-folder spaced (/tmp/my ecu.bin)',
      input: 'Failed at /tmp/my ecu.bin offset 0x10',
      exact: 'Failed at [path] offset 0x10',
      forbidden: ['/tmp', 'my ecu.bin'],
    },
    {
      name: 'POSIX non-allowlisted spaced (/my ecus/secret.bin)',
      input: 'Failed at /my ecus/secret.bin offset 0x10',
      exact: 'Failed at [path] offset 0x10',
      forbidden: ['my ecus', 'secret.bin'],
    },
    {
      name: 'POSIX folder with ampersand',
      input: 'Denied /home/user/ECU & Tuning/firmware.bin (0x163594)',
      exact: 'Denied [path] (0x163594)',
      forbidden: ['/home', 'ECU & Tuning', 'firmware.bin'],
    },
    {
      name: 'POSIX folder containing prose stopword "and"',
      input: 'Denied /home/user/ECU and Tuning/firmware.bin (0x163594)',
      exact: 'Denied [path] (0x163594)',
      forbidden: ['/home', 'ECU and Tuning', 'firmware.bin'],
    },
    {
      name: 'POSIX folder containing dotted version segment',
      input: 'Denied /home/user/ECU.v2/firmware.bin (0x163594)',
      exact: 'Denied [path] (0x163594)',
      forbidden: ['/home', 'ECU.v2', 'firmware.bin'],
    },
    {
      name: 'POSIX filename with 4+ spaces',
      input: 'Denied /home/user/ECU Backup/firmware with multiple spaces.bin at 0x163594',
      exact: 'Denied [path] at 0x163594',
      forbidden: ['/home', 'ECU Backup', 'multiple spaces.bin', 'firmware'],
    },
    {
      name: 'POSIX >4 spaces folder segment',
      input: 'Denied /Users/a b c d e f/ecu.bin',
      exact: 'Denied [path]',
      forbidden: ['/Users', 'a b c', 'ecu.bin'],
    },
    {
      name: 'POSIX home forward-slash spaced',
      input: 'Denied ~/ECU Backup/firmware.bin',
      exact: 'Denied [path]',
      forbidden: ['~/', 'ECU Backup', 'firmware.bin'],
    },
    // Repo & arbitrary relative spaced paths + contraction-preceded quoted relative paths
    {
      name: 'docs relative spaced path',
      input: 'Missing docs/private backup/report.md',
      exact: 'Missing [path]',
      forbidden: ['docs/', 'private backup', 'report.md'],
    },
    {
      name: 'crates relative spaced filename',
      input: 'Missing crates/kivi-scanner/backup firmware.bin',
      exact: 'Missing [path]',
      forbidden: ['crates/', 'kivi-scanner', 'backup firmware.bin'],
    },
    {
      name: 'build relative spaced uppercase extension',
      input: 'Missing build/release backup/FIRMWARE.BIN',
      exact: 'Missing [path]',
      forbidden: ['build/', 'release backup', 'FIRMWARE.BIN'],
    },
    {
      name: 'apostrophe contraction preceding single-quoted relative path',
      input: "Can't open 'builds/My Release/ecu.bin' at 0x10",
      exact: "Can't open '[path]' at 0x10",
      forbidden: ['builds/', 'My Release', 'ecu.bin'],
    },
    {
      name: 'multiple distinct paths preserved separately without bridging',
      input:
        'Failed reading target/actual from D:\\backup file.BIN, /tmp/my ecu.bin, ~\\ECU Backup\\firmware.bin, and docs/private backup/report.md at 0x163594',
      exact: 'Failed reading target/actual from [path], [path], [path], and [path] at 0x163594',
      forbidden: ['D:', 'backup file', '/tmp', 'my ecu.bin', 'ECU Backup', 'docs/', 'report.md'],
    },
    {
      name: 'nested Error.cause and structured object combine cleanly',
      input: Object.assign(
        {
          code: 'E_IO',
          detail: 'Denied /my ecus/secret.bin at 0x163594',
        },
        {
          cause: new Error('Backing file D:\\backup file.BIN locked'),
        }
      ),
      exact: 'E_IO: Denied [path] at 0x163594: Backing file [path] locked',
      forbidden: ['my ecus', 'secret.bin', 'D:', 'backup file.BIN'],
    },
  ];

  for (const tc of leakCases) {
    const out = formatScalarWriteErrorMessage(tc.input);
    assert.equal(out, tc.exact, `[${tc.name}] mismatch`);
    for (const bad of tc.forbidden) {
      assert.equal(out.includes(bad), false, `[${tc.name}] leaked "${bad}" in "${out}"`);
    }
  }

  // Technical ECU prose must remain verbatim (false-positive resistance)
  const technicalMessages = [
    'Mismatch target/actual and target/actual/delta in map_id=fuel_main at 0x163594',
    'Buffer src/dest and src/dest/len exceeded min/max (u16/little, ERR_CLAMP_99)',
    'Eq X/2 and 100 / X at 120 km/h (/rev/min, Ratio 1/2:4)',
    "Can't apply Ratio 1/2:4 because target/actual exceeds min/max in map_id=ign_base",
  ];
  for (const msg of technicalMessages) {
    assert.equal(formatScalarWriteErrorMessage(msg), msg);
    assert.equal(formatWriteErrorMessage(msg, 'Fallback'), msg);
  }

  // Bounded execution on long non-matching inputs (no catastrophic backtracking)
  const t0 = performance.now();
  for (const stress of [
    `/home/${'word '.repeat(80)}end`,
    `C:\\${'folder '.repeat(80)}end`,
    `docs/${'segment '.repeat(80)}end`,
    `/my ${'alpha beta '.repeat(40)}tail`,
    `relative/${'a b c '.repeat(40)}noext`,
  ]) {
    formatWriteErrorMessage(stress, 'Fallback');
  }
  const elapsedMs = performance.now() - t0;
  assert.ok(elapsedMs < 50, `Expected linear-time scrubbing (< 50ms), took ${elapsedMs.toFixed(2)}ms`);
});

test('G11.3-B [Mounted Secondary WorkspaceTabContent & DetachedWorkspaceWindow]: Reproduced cancellation race & lifecycle Scenarios A-E', async () => {
  const scalar = makeScalarMap({ id: 'scalar_b', name: 'Rev Limiter', address: 0x10 });
  const sibling = make2dMapWithRomAxes({ id: 'sib_2d', name: 'Sibling 2D', address: 0x20 });
  const backend = new SimulatedG113Backend(
    128,
    [sibling, scalar],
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
  backend.seedStore(sibling.id);

  const mount = await mountTracked(
    ReactMod.createElement(WorkspaceTabContent, {
      tab: { id: 'tab-b', kind: 'map-table', title: scalar.name, mapId: scalar.id },
      mapDef: scalar,
    })
  );
  await flushMicrotasks();
  assert.equal(getScalarInput(mount.container).value, '60');

  // Scenario A (exact reproduced bug):
  // Write A (60 -> 70) succeeds, Write B (70 -> 80) rejects while extract(N) is pending ->
  // sibling edit bumps romRevision to N+1 cancelling extract(N) -> extract(N+1) settles with rawMatrix=[[70]].
  // Write B's error MUST stay visible!
  const writeADef = createDeferred<boolean>();
  const writeBDef = createDeferred<boolean>();
  const extractN = createDeferred<{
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

  backend.nextPatchHandler = () => {
    backend.nextPatchHandler = () => writeBDef.promise;
    backend.nextExtractForMapId.set(scalar.id, () => extractN.promise);
    return writeADef.promise;
  };

  await flushAct(async () => {
    setInputValue(getScalarInput(mount.container), '70');
  });
  await flushAct(async () => {
    getApplyButton(mount.container).click();
    await Promise.resolve();
  });
  await flushAct(async () => {
    setInputValue(getScalarInput(mount.container), '80');
  });
  await flushAct(async () => {
    getApplyButton(mount.container).click();
    await Promise.resolve();
  });

  await flushAct(async () => {
    writeADef.resolve(true);
    writeBDef.reject(new Error('Write B failed at /tmp/my ecu.bin'));
    await drainMicrotasks();
  });
  assert.equal(getScalarInput(mount.container).value, '70');
  assert.equal(queryText(mount.container, '[data-testid="scalar-write-error"]'), 'Write B failed at [path]');

  // Sibling edit before extractN settles cancels extractN and starts extractNPlus1
  backend.nextExtractForMapId.set(scalar.id, () => extractNPlus1.promise);
  await flushAct(async () => {
    await useMapStore.getState().patchActiveMapCells(sibling, [{ row: 0, col: 0, value: 99 }]);
    await drainMicrotasks();
  });
  assert.equal(queryText(mount.container, '[data-testid="scalar-write-error"]'), 'Write B failed at [path]');

  await flushAct(async () => {
    extractNPlus1.resolve({
      matrix: [[70]],
      engineering_matrix: [[70]],
      raw_matrix: [[70]],
      failed_cells: [],
      conversion_error: null,
    });
    extractN.resolve({
      matrix: [[70]],
      engineering_matrix: [[70]],
      raw_matrix: [[70]],
      failed_cells: [],
      conversion_error: null,
    });
    await drainMicrotasks();
  });

  assert.equal(
    queryText(mount.container, '[data-testid="scalar-write-error"]'),
    'Write B failed at [path]',
    'Scenario A: cancelled extract(N) superseded by sibling extract(N+1) must NOT clear Write B error'
  );
  assert.equal(getRawHexInput(mount.container).value, '0x46');

  // Scenario C: Non-material description change must NOT clear active write error
  await flushAct(async () => {
    await useMapStore.getState().updateMapDef({ ...scalar, description: 'Harmless note' });
    await drainMicrotasks();
  });
  assert.equal(queryText(mount.container, '[data-testid="scalar-write-error"]'), 'Write B failed at [path]');

  // Real Undo changing this scalar (70 -> 60 at N+2) MUST now clear the error!
  await flushAct(async () => {
    await useMapStore.getState().undoEdit(); // undo sibling
    await drainMicrotasks();
  });
  assert.equal(queryText(mount.container, '[data-testid="scalar-write-error"]'), 'Write B failed at [path]');
  await flushAct(async () => {
    await useMapStore.getState().undoEdit(); // undo Write A (70 -> 60)
    await drainMicrotasks();
  });
  assert.equal(getScalarInput(mount.container).value, '60');
  assert.equal(queryText(mount.container, '[data-testid="scalar-write-error"]'), null);

  // Scenario A-mirror: Raw hex write race (Write A raw 0x3C -> 0x46 succeeds, Write B raw fails while extractN pending -> sibling cancels extractN)
  const rawADef = createDeferred<boolean>();
  const rawBDef = createDeferred<boolean>();
  const rawExtN = createDeferred<{
    matrix: number[][];
    engineering_matrix: number[][];
    raw_matrix: number[][];
    failed_cells: Array<[number, number]>;
    conversion_error: string | null;
  }>();
  const rawExtNPlus1 = createDeferred<{
    matrix: number[][];
    engineering_matrix: number[][];
    raw_matrix: number[][];
    failed_cells: Array<[number, number]>;
    conversion_error: string | null;
  }>();
  backend.nextRawPatchHandler = () => {
    backend.nextRawPatchHandler = () => rawBDef.promise;
    backend.nextExtractForMapId.set(scalar.id, () => rawExtN.promise);
    return rawADef.promise;
  };
  await flushAct(async () => {
    setInputValue(getRawHexInput(mount.container), '0x46');
  });
  const applyRawBtn = getRawHexInput(mount.container)
    .closest('form')
    ?.querySelector('button[type="submit"]') as HTMLButtonElement | null;
  assert.ok(applyRawBtn, 'expected Raw Hex Set submit button');
  await flushAct(async () => {
    applyRawBtn.click();
    await Promise.resolve();
  });
  await flushAct(async () => {
    setInputValue(getRawHexInput(mount.container), '0x50');
  });
  await flushAct(async () => {
    applyRawBtn.click();
    await Promise.resolve();
  });
  await flushAct(async () => {
    rawADef.resolve(true);
    rawBDef.reject(new Error('Raw Write B denied on D:\\backup file.BIN'));
    await drainMicrotasks();
  });
  assert.equal(getRawHexInput(mount.container).value, '0x46');
  assert.equal(queryText(mount.container, '[data-testid="scalar-write-error"]'), 'Raw Write B denied on [path]');

  backend.nextExtractForMapId.set(scalar.id, () => rawExtNPlus1.promise);
  await flushAct(async () => {
    await useMapStore.getState().patchActiveMapCells(sibling, [{ row: 0, col: 0, value: 88 }]);
    await drainMicrotasks();
  });
  await flushAct(async () => {
    rawExtNPlus1.resolve({
      matrix: [[70]],
      engineering_matrix: [[70]],
      raw_matrix: [[70]],
      failed_cells: [],
      conversion_error: null,
    });
    rawExtN.resolve({
      matrix: [[70]],
      engineering_matrix: [[70]],
      raw_matrix: [[70]],
      failed_cells: [],
      conversion_error: null,
    });
    await drainMicrotasks();
  });
  assert.equal(
    queryText(mount.container, '[data-testid="scalar-write-error"]'),
    'Raw Write B denied on [path]',
    'Scenario A-mirror: cancelled extract(N) after raw write must NOT clear Raw Write B error'
  );

  // Scenario B: Material scaling change clears stale error and updates rendered engineering value
  const rescaledScalar: MapDef = {
    ...scalar,
    scaling: { equation: 'X * 2', unit: 'rpm', decimals: 0 },
  };
  await flushAct(async () => {
    await useMapStore.getState().updateMapDef(rescaledScalar);
    await drainMicrotasks();
  });
  await mount.rerender(
    ReactMod.createElement(WorkspaceTabContent, {
      tab: { id: 'tab-b', kind: 'map-table', title: rescaledScalar.name, mapId: rescaledScalar.id },
      mapDef: rescaledScalar,
    })
  );
  await flushMicrotasks();
  assert.equal(getScalarInput(mount.container).value, '140');
  assert.equal(queryText(mount.container, '[data-testid="scalar-write-error"]'), null);

  // Scenario D: Document switch during pending extraction (old extract settles after doc switch -> no overwrite)
  const slowDoc1Extract = createDeferred<{
    matrix: number[][];
    engineering_matrix: number[][];
    raw_matrix: number[][];
    failed_cells: Array<[number, number]>;
    conversion_error: string | null;
  }>();
  backend.nextExtractForMapId.set(rescaledScalar.id, () => slowDoc1Extract.promise);
  await flushAct(async () => {
    useMapStore.setState({ romRevision: useMapStore.getState().romRevision + 1 });
    await Promise.resolve();
  });
  // Switch to doc-2 while doc-1 extraction is in flight
  backend.currentRom[0x10] = 25;
  await flushAct(async () => {
    useMapStore.setState({ activeDocId: 'doc-2', romRevision: 100 });
    await drainMicrotasks();
  });
  assert.equal(getScalarInput(mount.container).value, '50');
  await flushAct(async () => {
    slowDoc1Extract.resolve({
      matrix: [[140]],
      engineering_matrix: [[140]],
      raw_matrix: [[70]],
      failed_cells: [],
      conversion_error: null,
    });
    await drainMicrotasks();
  });
  assert.equal(getScalarInput(mount.container).value, '50', 'stale doc-1 extract must not overwrite doc-2');
  assert.equal(queryText(mount.container, '[data-testid="scalar-write-error"]'), null);
  await mount.unmount();

  // Scenario E: Detached workspace unmount during pending extraction -> 0 warnings & 0 unhandled rejections
  const consoleErrors: unknown[][] = [];
  const origConsoleError = console.error;
  console.error = (...args: unknown[]) => {
    consoleErrors.push(args);
  };
  try {
    const detachedSlowExtract = createDeferred<{
      matrix: number[][];
      engineering_matrix: number[][];
      raw_matrix: number[][];
      failed_cells: Array<[number, number]>;
      conversion_error: string | null;
    }>();
    backend.seedStore(sibling.id, 'doc-detach');
    backend.nextExtractForMapId.set(scalar.id, () => detachedSlowExtract.promise);
    const detachedMount = await mountTracked(
      ReactMod.createElement(DetachedWorkspaceWindow, {
        tab: { id: 'float-e', kind: 'map-table', title: scalar.name, mapId: scalar.id },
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
        onRevertToOriginal: (m, sel) => useMapStore.getState().revertMapToOriginal(m, sel ?? null),
        onEditMapProperties: () => {},
        onSetKind: () => {},
        onDock: () => {},
        onClose: () => {},
      })
    );
    await detachedMount.unmount();
    await flushAct(async () => {
      detachedSlowExtract.resolve({
        matrix: [[25]],
        engineering_matrix: [[25]],
        raw_matrix: [[25]],
        failed_cells: [],
        conversion_error: null,
      });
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

test('G11.3-C & G11.3-D [Primary, Secondary, Detached & Browser Mode]: Heatmap non-axis error toasts are sanitized, single-alert, and atomic on rollback', async () => {
  const scalar = makeScalarMap({ id: 'hm_other_scalar', address: 0x10 });
  const map2d = make2dMapWithRomAxes({ id: 'hm_2x2', name: 'Fuel 2x2', address: 0x20 });
  const backend = new SimulatedG113Backend(
    128,
    [scalar, map2d],
    [
      [0x10, 50],
      [0x20, 10],
      [0x21, 20],
      [0x22, 30],
      [0x23, 40],
      [0x40, 10],
      [0x41, 20],
      [0x50, 30],
      [0x51, 40],
    ]
  );
  // Make [0x20] modified relative to stock (original 0 -> current 10) for revert check too
  backend.originalRom[0x20] = 0;
  backend.install();

  const initialRomSnap = new Uint8Array(backend.currentRom);
  const undoInitial = useMapStore.getState().undoStatus.undo_count;

  // 1. Primary WorkspaceViewport: inline cell edit rejection with POSIX absolute path -> sanitized toast & retry
  backend.seedStore(map2d.id);
  const authMap = backend.maps[1];
  const axes = resolveEffectiveMapAxes(authMap, backend.currentRom.length);
  const primMount = await mountTracked(
    ReactMod.createElement(WorkspaceViewport, {
      layoutPreset: 'standard',
      setLayoutPreset: () => {},
      maps: backend.maps,
      selectedMap: authMap,
      activeMatrix: [
        [10, 20],
        [30, 40],
      ],
      engineeringMatrix: [
        [10, 20],
        [30, 40],
      ],
      baseMatrix: [
        [0, 20],
        [30, 40],
      ],
      rawMatrix: [
        [10, 20],
        [30, 40],
      ],
      displayMode: 'engineering',
      setDisplayMode: () => {},
      palette: 'classic',
      setPalette: () => {},
      xLabels: axes.xLabels,
      yLabels: axes.yLabels,
      xAxisName: axes.xAxisName,
      yAxisName: axes.yAxisName,
      interpolationAxes: axes.interpolationAxes,
      tableSelection: null,
      setTableSelection: () => {},
      onChangeMatrix: () => true,
      onPatchCells: (edits, label) => useMapStore.getState().patchActiveMapCells(authMap, edits, label),
      onPatchRawCells: (edits, label) => useMapStore.getState().patchActiveMapRawCells(authMap, edits, label),
      onPatchAxis: (k, v, r, l) => useMapStore.getState().patchMapAxis(authMap, k, v, r, l),
      romData: null,
      romLoaded: true,
      romSize: backend.currentRom.length,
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
  await flushMicrotasks();

  backend.nextPatchHandler = async () => {
    throw new Error('Cell write refused in /root/secret/ecu.bin at 0x0020');
  };
  const firstTd = primMount.container.querySelector('tbody tr td') as HTMLElement | null;
  assert.ok(firstTd, 'expected primary Heatmap cell');
  await flushAct(async () => {
    firstTd.dispatchEvent(new window.MouseEvent('dblclick', { bubbles: true }));
  });
  const cellEditor = primMount.container.querySelector('input[data-cell-editor="true"]') as HTMLInputElement | null;
  assert.ok(cellEditor, 'expected primary cell editor input');
  await flushAct(async () => {
    setInputValue(cellEditor, '55');
  });
  await flushAct(async () => {
    cellEditor.blur();
    await drainMicrotasks();
  });
  assert.equal(primMount.container.querySelectorAll('[data-testid="heatmap-toast"]').length, 1);
  assert.equal(
    queryText(primMount.container, '[data-testid="heatmap-toast"]'),
    'Cell write refused in [path] at 0x0020'
  );
  assert.deepEqual(backend.currentRom, initialRomSnap);
  assert.equal(useMapStore.getState().undoStatus.undo_count, undoInitial);

  // Retry primary cell edit -> succeeds, updates ROM & undo stack
  const firstTdRetry = primMount.container.querySelector('tbody tr td') as HTMLElement;
  await flushAct(async () => {
    firstTdRetry.dispatchEvent(new window.MouseEvent('dblclick', { bubbles: true }));
  });
  const cellEditorRetry = primMount.container.querySelector('input[data-cell-editor="true"]') as HTMLInputElement;
  await flushAct(async () => {
    setInputValue(cellEditorRetry, '55');
  });
  await flushAct(async () => {
    cellEditorRetry.blur();
    await drainMicrotasks();
  });
  assert.equal(backend.currentRom[0x20], 55);
  assert.equal(useMapStore.getState().undoStatus.undo_count, undoInitial + 1);
  await primMount.unmount();

  // 2. Secondary WorkspaceTabContent: Region edit (Windows path), Structured IPC object, Revert & Retry
  backend.seedStore(scalar.id);
  const romBeforeSec = new Uint8Array(backend.currentRom);
  const undoBeforeSec = useMapStore.getState().undoStatus.undo_count;

  const secMount = await mountTracked(
    ReactMod.createElement(WorkspaceTabContent, {
      tab: { id: 'sec-hm-tab', kind: 'map-table', title: authMap.name, mapId: authMap.id },
      mapDef: authMap,
    })
  );
  await flushMicrotasks();

  // Select all cells in 2x2 table
  const selectAllTh = secMount.container.querySelector('thead th') as HTMLElement | null;
  assert.ok(selectAllTh, 'expected select-all header');
  await flushAct(async () => {
    selectAllTh.click();
  });

  // Trigger Flip H region edit -> fails with Windows path -> sanitized toast & atomic ROM/undo
  const flipHBtn = Array.from(secMount.container.querySelectorAll('button')).find((b) =>
    b.textContent?.includes('Flip H')
  ) as HTMLButtonElement | undefined;
  assert.ok(flipHBtn, 'expected Flip H button');
  backend.nextPatchHandler = async () => {
    throw new Error('Region write blocked at D:\\ECU Projects\\backup file.BIN (0x0021)');
  };
  await flushAct(async () => {
    flipHBtn.click();
    await drainMicrotasks();
  });
  assert.equal(secMount.container.querySelectorAll('[data-testid="heatmap-toast"]').length, 1);
  assert.equal(
    queryText(secMount.container, '[data-testid="heatmap-toast"]'),
    'Region write blocked at [path] (0x0021)'
  );
  assert.deepEqual(backend.currentRom, romBeforeSec);
  assert.equal(useMapStore.getState().undoStatus.undo_count, undoBeforeSec);

  // Trigger Flip H again -> structured IPC error object (non-Error) formats cleanly (never "[object Object]")
  backend.nextPatchHandler = async () => {
    throw { code: 'E_ROM_LOCK', detail: 'Region locked in ~/ECU Backup/firmware.bin at 0x0022' };
  };
  await flushAct(async () => {
    flipHBtn.click();
    await drainMicrotasks();
  });
  assert.equal(secMount.container.querySelectorAll('[data-testid="heatmap-toast"]').length, 1);
  assert.equal(
    queryText(secMount.container, '[data-testid="heatmap-toast"]'),
    'E_ROM_LOCK: Region locked in [path] at 0x0022'
  );
  assert.deepEqual(backend.currentRom, romBeforeSec);
  assert.equal(useMapStore.getState().undoStatus.undo_count, undoBeforeSec);

  // Retry Flip H -> succeeds cleanly & pushes 1 atomic undo entry
  await flushAct(async () => {
    flipHBtn.click();
    await drainMicrotasks();
  });
  assert.equal(queryText(secMount.container, '[data-testid="heatmap-toast"]'), 'Flip Horizontal applied');
  assert.equal(backend.currentRom[0x20], 20);
  assert.equal(backend.currentRom[0x21], 55);
  assert.equal(useMapStore.getState().undoStatus.undo_count, undoBeforeSec + 1);
  await secMount.unmount();

  // 3. DetachedWorkspaceWindow: non-axis revert & cell edit error toast sanitization + ROM/undo preservation
  backend.seedStore(scalar.id);
  const romBeforeDet = new Uint8Array(backend.currentRom);
  const undoBeforeDet = useMapStore.getState().undoStatus.undo_count;

  const detMount = await mountTracked(
    ReactMod.createElement(DetachedWorkspaceWindow, {
      tab: { id: 'det-hm-tab', kind: 'map-table', title: authMap.name, mapId: authMap.id },
      cascadeIndex: 0,
      mapDef: authMap,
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
      onRevertToOriginal: async () => {
        throw new Error('Revert denied at /tmp/my ecu.bin (0x0020)');
      },
      onEditMapProperties: () => {},
      onSetKind: () => {},
      onDock: () => {},
      onClose: () => {},
    })
  );
  await flushMicrotasks();

  const revertBtn = Array.from(detMount.container.querySelectorAll('button')).find((b) =>
    b.textContent?.trim() === 'Revert'
  ) as HTMLButtonElement | undefined;
  assert.ok(revertBtn, 'expected Revert toolbar button inside DetachedWorkspaceWindow');
  await flushAct(async () => {
    revertBtn.click();
    await drainMicrotasks();
  });
  assert.equal(detMount.container.querySelectorAll('[data-testid="heatmap-toast"]').length, 1);
  assert.equal(
    queryText(detMount.container, '[data-testid="heatmap-toast"]'),
    'Revert denied at [path] (0x0020)'
  );
  assert.deepEqual(backend.currentRom, romBeforeDet);
  assert.equal(useMapStore.getState().undoStatus.undo_count, undoBeforeDet);
  await detMount.unmount();

  // 4. Browser mode (no Tauri IPC): real bounds failure in raw cell edit + axis rescale preserve ROM & undo cleanly
  while (activeIpcs.length > 0) {
    activeIpcs.pop()?.restore();
  }
  useMapStore.getState().reset();
  const browserRom = new Uint8Array(128);
  browserRom[127] = 42;
  browserRom[0x50] = 30;
  browserRom[0x51] = 30; // non-monotonic Y axis for AxisRescaleDialog check
  await useMapStore.getState().loadRomBuffer(browserRom, undefined, { label: 'browser-hm.bin' });

  const oobPartialMap: MapDef = {
    id: 'browser_oob_raw',
    name: 'OOB Raw Cell Test',
    category: 'Fuel',
    address: 127,
    rows: 1,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: '', decimals: 0 },
  };
  useMapStore.getState().setMaps([oobPartialMap]);
  const browserRomSnap = new Uint8Array(useMapStore.getState().romData!);
  const browserUndoBefore = useMapStore.getState().undoStatus.undo_count;

  const browserMount = await mountTracked(
    ReactMod.createElement(WorkspaceTabContent, {
      tab: { id: 'br-hm', kind: 'map-table', title: oobPartialMap.name, mapId: oobPartialMap.id },
      mapDef: oobPartialMap,
    })
  );
  await flushMicrotasks();

  const modeSelect = browserMount.container.querySelector(
    'select[aria-label="Cell Display Mode"]'
  ) as HTMLSelectElement | null;
  assert.ok(modeSelect, 'expected Cell Display Mode select');
  await flushAct(async () => {
    setSelectValue(modeSelect, 'raw_dec');
  });

  const oobCellTd = browserMount.container.querySelectorAll('tbody tr td')[1] as HTMLElement | undefined;
  assert.ok(oobCellTd, 'expected second cell column (OOB at offset 128)');
  await flushAct(async () => {
    oobCellTd.dispatchEvent(new window.MouseEvent('dblclick', { bubbles: true }));
  });
  const rawEditor = browserMount.container.querySelector('input[data-cell-editor="true"]') as HTMLInputElement | null;
  assert.ok(rawEditor, 'expected Raw Dec cell editor input');
  await flushAct(async () => {
    setInputValue(rawEditor, '77');
  });
  await flushAct(async () => {
    rawEditor.blur();
    await drainMicrotasks();
  });
  assertElementAbsent(browserMount.container, 'input[data-cell-editor="true"]');
  assert.equal(browserMount.container.querySelectorAll('[data-testid="heatmap-toast"]').length, 1);
  assert.match(
    queryText(browserMount.container, '[data-testid="heatmap-toast"]') ?? '',
    /outside ROM bounds \(128 B\)/i
  );
  assert.deepEqual(useMapStore.getState().romData, browserRomSnap);
  assert.equal(useMapStore.getState().undoStatus.undo_count, browserUndoBefore);
});
