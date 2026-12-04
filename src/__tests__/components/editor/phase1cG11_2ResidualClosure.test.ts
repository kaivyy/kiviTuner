import { after, afterEach, before, beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import type { ReactNode } from 'react';
import {
  assertElementAbsent,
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
let MAX_REVERT_CELLS: number;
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
  MAX_REVERT_CELLS = mrom.MAX_REVERT_CELLS;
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

class SimulatedG112Backend {
  public readonly originalRom: Uint8Array;
  public currentRom: Uint8Array;
  public readonly maps: MapDef[];
  public undoStack: Array<{ label: string; offset: number; oldByte: number; newByte: number }> = [];
  public redoStack: Array<{ label: string; offset: number; oldByte: number; newByte: number }> = [];
  public nextPatchHandler:
    | ((mapDef: MapDef, edits: Array<{ row: number; col: number; value: number }>) => Promise<boolean> | boolean)
    | null = null;
  public nextExtractHandler:
    | ((
        mapDef: MapDef
      ) => Promise<{
        matrix: number[][];
        engineering_matrix: number[][];
        raw_matrix: number[][];
        failed_cells: Array<[number, number]>;
        conversion_error: string | null;
      }>)
    | null = null;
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
        if (this.nextExtractHandler) {
          const h = this.nextExtractHandler;
          this.nextExtractHandler = null;
          return await h(targetMap);
        }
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
        const edits = (args.edits as Array<{ row: number; col: number; value: number }>) ?? [];
        const custom = this.nextPatchHandler;
        this.nextPatchHandler = null;
        if (custom) {
          const allow = await custom(targetMap, edits);
          if (!allow) throw new Error('Rejected patch_map_cells');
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
      if (cmd === 'patch_map_axis_and_resample' && targetMap) {
        const axisKind = (args.axisKind as 'x' | 'y') ?? 'x';
        const nextVals = (args.newBreakpoints as number[]) ?? [];
        const custom = this.nextPatchAxisHandler;
        this.nextPatchAxisHandler = null;
        if (custom) {
          const allow = await custom(axisKind, nextVals);
          if (!allow) throw new Error('Rejected axis patch');
        }
        const auth = this.maps.find((m) => m.id === targetMap.id) ?? targetMap;
        const axis = axisKind === 'x' ? auth.x_axis : auth.y_axis;
        if (!axis || axis.address <= 0) {
          throw new Error(`${axisKind.toUpperCase()} axis is not ROM-backed`);
        }
        let changed = 0;
        for (let i = 0; i < nextVals.length; i++) {
          const off = axis.address + i;
          const oldByte = this.currentRom[off];
          const newByte = Math.max(0, Math.min(255, Math.round(nextVals[i]))) & 0xff;
          if (oldByte !== newByte) {
            this.currentRom[off] = newByte;
            changed += 1;
            this.undoStack.push({ label: 'Edit axis', offset: off, oldByte, newByte });
            this.redoStack.length = 0;
          }
        }
        return {
          hashes: computeHashesLocal(this.currentRom),
          applied_cells: nextVals.length,
          changed_bytes: changed,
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
      return null;
    });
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

function getErrorBannerText(container: HTMLElement): string | null {
  return container.querySelector('[data-testid="scalar-write-error"]')?.textContent?.trim() ?? null;
}

function getHeatmapToastText(container: HTMLElement): string | null {
  return container.querySelector('[data-testid="heatmap-toast"]')?.textContent?.trim() ?? null;
}

function getAxisRescaleErrorText(container: HTMLElement): string | null {
  return container.querySelector('[data-testid="axis-rescale-error"]')?.textContent?.trim() ?? null;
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

test('G11.2-A [Pure unit]: Error sanitizer closes all P2 bypasses and combinations while preserving technical prose', () => {
  const leakCases: Array<{ name: string; input: unknown; forbidden: string[]; mustKeep: string[] }> = [
    {
      name: 'uppercase POSIX extension',
      input: 'Failed to open /root/firmware/FIRMWARE.BIN at 0x163594',
      forbidden: ['/root', 'firmware', 'FIRMWARE.BIN'],
      mustKeep: ['Failed to open [path] at 0x163594'],
    },
    {
      name: 'uppercase relative + 2-segment POSIX uppercase',
      input: 'Failed opening builds/release/FIRMWARE.BIN at 0x10 and /ecu/TEST.BIN',
      forbidden: ['builds/', 'FIRMWARE.BIN', '/ecu', 'TEST.BIN'],
      mustKeep: ['Failed opening [path] at 0x10 and [path]'],
    },
    {
      name: '2-segment non-allowlisted & home POSIX paths',
      input: 'Missing /ecus/secret.bin, /home/user.bin, and /tmp/firmware.hex',
      forbidden: ['/ecus', 'secret.bin', '/home', 'user.bin', '/tmp', 'firmware.hex'],
      mustKeep: ['Missing [path], [path], and [path]'],
    },
    {
      name: 'multi-space double-slash network path',
      input: 'Read error on //server/share folder/firmware image.bin at 0x163594',
      forbidden: ['//server', 'share folder', 'firmware image.bin'],
      mustKeep: ['Read error on [path] at 0x163594'],
    },
    {
      name: 'multi-space tilde & POSIX folders',
      input: 'Locked ~/ecu backups/firmware.bin and /home/user/ECU files/firmware.bin',
      forbidden: ['~/', 'ecu backups', 'ECU files', 'firmware.bin'],
      mustKeep: ['Locked [path] and [path]'],
    },
    {
      name: 'multi-space Apple Library path',
      input: 'Cannot write /Library/Application Support/kiviTuner/ecu.bin (E_PERM)',
      forbidden: ['/Library', 'Application Support', 'kiviTuner', 'ecu.bin'],
      mustKeep: ['Cannot write [path] (E_PERM)'],
    },
    {
      name: 'UNC paths single and multi-space',
      input: 'Denied \\\\server\\share\\firmware.bin and \\\\server\\share folder\\firmware.bin',
      forbidden: ['\\\\server', 'share folder', 'firmware.bin'],
      mustKeep: ['Denied [path] and [path]'],
    },
    {
      name: 'all file:// URI variants including spaces',
      input:
        'Open fail file:///home/user/firmware.bin, file:///C:/Users/User/firmware.bin, file://server/share/firmware.bin',
      forbidden: ['file://', '/home', 'Users', 'firmware.bin', 'server'],
      mustKeep: ['Open fail [path], [path], [path]'],
    },
    {
      name: 'file URI embedded in longer error with ECU addr',
      input: 'Failed saving map at file:///Users/John Doe/ECU Backup/test.bin offset=0x163594',
      forbidden: ['file://', 'John Doe', 'ECU Backup', 'test.bin'],
      mustKeep: ['Failed saving map at [path] offset=0x163594'],
    },
    {
      name: 'Windows drive paths with uppercase extension & spaces',
      input: 'Write blocked C:\\Users\\User\\firmware.bin and D:\\ECU Projects\\backup file.BIN (0x163594)',
      forbidden: ['C:\\', 'D:\\', 'ECU Projects', 'backup file.BIN', 'firmware.bin'],
      mustKeep: ['Write blocked [path] and [path] (0x163594)'],
    },
    {
      name: 'Windows forward-slash & spaced filename',
      input: 'Denied C:/Users/John Doe/My Tunes/ecu.bin and C:\\Users\\Alice\\Desktop\\my tune.bin',
      forbidden: ['John Doe', 'My Tunes', 'my tune.bin', 'Alice'],
      mustKeep: ['Denied [path] and [path]'],
    },
    {
      name: 'repository-relative paths (crates, src-tauri, target, docs)',
      input:
        'Rejected in crates/kivi-scanner/src/parser.rs, src-tauri/src/commands/patching.rs, target/debug/kivituner, docs/reports/private_report.md',
      forbidden: ['crates/', 'src-tauri/', 'target/debug', 'docs/reports', 'private_report.md'],
      mustKeep: ['Rejected in [path], [path], [path], [path]'],
    },
    {
      name: 'quoted UNC path inside nested Error.cause + stack',
      input: Object.assign(new Error('Commit rejected at 0x163594'), {
        cause: new Error(
          'Access denied on "\\\\fileserver\\My Tuning\\backup file.BIN"\n    at fsOpen (node:fs:42:5)'
        ),
      }),
      forbidden: ['fileserver', 'My Tuning', 'backup file.BIN', 'at fsOpen'],
      mustKeep: ['Commit rejected at 0x163594: Access denied on "[path]"'],
    },
    {
      name: 'relative source path inside structured error object',
      input: { code: 'E_PARSE', detail: 'Invalid equation in src-tauri/src/commands/patching.rs at 0x163594' },
      forbidden: ['src-tauri', 'patching.rs'],
      mustKeep: ['E_PARSE: Invalid equation in [path] at 0x163594'],
    },
  ];

  for (const tc of leakCases) {
    const out = formatScalarWriteErrorMessage(tc.input);
    for (const bad of tc.forbidden) {
      assert.equal(out.includes(bad), false, `[${tc.name}] leaked "${bad}" in "${out}"`);
    }
    for (const good of tc.mustKeep) {
      assert.ok(out.includes(good), `[${tc.name}] lost context "${good}" in "${out}"`);
    }
  }

  // Technical expressions & ordinary prose must remain verbatim (never over-sanitized)
  const preservedCases = [
    'Mismatch target/actual and target/actual/delta in map_id=fuel_main at 0x163594',
    'Buffer src/dest and src/dest/len exceeded min/max (ERR_BOUNDS_07)',
    'Eq X/2 and 100 / X at 120 km/h (bad /rev/min, ratio 1/2:4)',
    'Out of range for map_id=rev_limit at 0x0010..0x0012 (offset=0x40, u16/little, unit km/h, eq X / 2, raw 0x10/0x20, ERR_CLAMP_99)',
  ];
  for (const msg of preservedCases) {
    assert.equal(formatScalarWriteErrorMessage(msg), msg);
  }
  assert.equal(formatWriteErrorMessage('   ', 'Axis write fallback.'), 'Axis write fallback.');
  assert.equal(
    formatWriteErrorMessage('Denied /root/secret.bin at 0x10', 'Axis write fallback.'),
    'Denied [path] at 0x10'
  );
});

test('G11.2-B [Browser Store Parity]: revertMapToOriginal enforces 65,536/65,537 contract cleanly without ROM/undo corruption', async () => {
  assert.equal(MAX_REVERT_CELLS, 65_536);
  const romSize = 66_000;
  const stock = new Uint8Array(romSize);
  for (let i = 0; i < romSize; i++) {
    stock[i] = (i * 7 + 3) & 0xff;
  }
  await useMapStore.getState().loadRomBuffer(stock, undefined, { label: 'boundary-parity.bin' });

  const exactMap: MapDef = {
    id: 'full_256x256',
    name: 'Full 256x256',
    category: 'Fuel',
    address: 0,
    rows: 256,
    cols: 256,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: '', decimals: 0 },
  };
  const oversizeMap: MapDef = {
    ...exactMap,
    id: 'over_65537',
    name: 'Over 65537',
    rows: 1,
    cols: 65_537,
  };
  const oversizeSelectionMap: MapDef = {
    ...exactMap,
    id: 'over_sel_257x257',
    name: 'Over 257x257',
    rows: 257,
    cols: 257,
  };
  useMapStore.getState().setMaps([exactMap, oversizeMap, oversizeSelectionMap]);

  // Modify several bytes across the 65,536-cell map via patchRomBytes so undo stack has 1 edit
  await useMapStore.getState().patchRomBytes(
    [
      { offset: 0, bytes: [stock[0] ^ 0xff] },
      { offset: 65_535, bytes: [stock[65_535] ^ 0xff] },
    ],
    'Modify boundary corners'
  );
  const modifiedSnap = new Uint8Array(useMapStore.getState().romData!);
  const modifiedHash = useMapStore.getState().hashes!.sha256;
  const undoBefore = useMapStore.getState().undoStatus.undo_count;

  // 1. 65,537 full-map & 65,537+ selection reject before mutating ROM or undo stack
  await assert.rejects(
    () => useMapStore.getState().revertMapToOriginal(oversizeMap, null),
    /exceeds maximum supported revert limit/i
  );
  await assert.rejects(
    () =>
      useMapStore.getState().revertMapToOriginal(oversizeSelectionMap, {
        minR: 0,
        maxR: 256,
        minC: 0,
        maxC: 256,
      }),
    /exceeds maximum supported limit/i
  );
  assert.deepEqual(useMapStore.getState().romData, modifiedSnap);
  assert.equal(useMapStore.getState().hashes?.sha256, modifiedHash);
  assert.equal(useMapStore.getState().undoStatus.undo_count, undoBefore);

  // 2. Retry exact 65,536 full-map revert succeeds cleanly and round-trips through undo/redo
  const reverted = await useMapStore.getState().revertMapToOriginal(exactMap, null);
  assert.equal(reverted, true);
  assert.equal(useMapStore.getState().romData![0], stock[0]);
  assert.equal(useMapStore.getState().romData![65_535], stock[65_535]);
  assert.equal(useMapStore.getState().undoStatus.undo_count, undoBefore + 1);

  await useMapStore.getState().undoEdit();
  assert.deepEqual(useMapStore.getState().romData, modifiedSnap);
  await useMapStore.getState().redoEdit();
  assert.equal(useMapStore.getState().romData![0], stock[0]);
  assert.equal(useMapStore.getState().romData![65_535], stock[65_535]);
});

test('G11.2-C [Mounted Secondary WorkspaceTabContent & DetachedWorkspaceWindow]: Concurrency Scenarios 1-4 & Map Properties metadata lifecycle', async () => {
  const scalar = makeScalarMap({ id: 'sec_scalar', name: 'Sec Scalar', address: 0x10 });
  const sibling = make2dMapWithRomAxes({ id: 'sib_2d', name: 'Sibling 2D', address: 0x20 });
  const backend = new SimulatedG112Backend(
    256,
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
  backend.seedStore(sibling.id); // secondary pane is !isPrimarySelected

  const mount = await mountTracked(
    ReactMod.createElement(WorkspaceTabContent, {
      tab: { id: 'tab-c', kind: 'map-table', title: scalar.name, mapId: scalar.id },
      mapDef: scalar,
    })
  );
  await flushMicrotasks();
  assert.equal(getScalarInput(mount.container).value, '60');

  // Scenario 1: Write A (70) succeeds, Write B (80) fails BEFORE Write A's slow extract settles ->
  // slow extract updates rawHex -> sibling map edit occurs -> Write B's error MUST stay visible!
  const writeADef = createDeferred<boolean>();
  const writeBDef = createDeferred<boolean>();
  const slowExtractAfterA = createDeferred<{
    matrix: number[][];
    engineering_matrix: number[][];
    raw_matrix: number[][];
    failed_cells: Array<[number, number]>;
    conversion_error: string | null;
  }>();
  let callNum = 0;
  backend.nextPatchHandler = () => {
    callNum += 1;
    if (callNum === 1) {
      backend.nextPatchHandler = () => writeBDef.promise;
      backend.nextExtractHandler = () => slowExtractAfterA.promise;
      return writeADef.promise;
    }
    return writeBDef.promise;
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

  // A settles first, B rejects before slowExtractAfterA settles
  await flushAct(async () => {
    writeADef.resolve(true);
    writeBDef.reject(new Error('Write B failed'));
    await drainMicrotasks();
  });
  assert.equal(getScalarInput(mount.container).value, '70');
  assert.match(getErrorBannerText(mount.container) ?? '', /Write B failed/);

  // Slow extract from Write A settles now (updating rawMatrix 60 -> 70 at same romRevision)
  await flushAct(async () => {
    slowExtractAfterA.resolve({
      matrix: [[70]],
      engineering_matrix: [[70]],
      raw_matrix: [[70]],
      failed_cells: [],
      conversion_error: null,
    });
    await drainMicrotasks();
  });
  assert.match(getErrorBannerText(mount.container) ?? '', /Write B failed/);

  // Sibling map edit bumps romRevision while scalar stayed 70 -> Write B error MUST NOT clear
  await flushAct(async () => {
    await useMapStore.getState().patchActiveMapCells(sibling, [{ row: 0, col: 0, value: 99 }]);
    await drainMicrotasks();
  });
  assert.match(
    getErrorBannerText(mount.container) ?? '',
    /Write B failed/,
    'Scenario 1: sibling map edit after delayed secondary extract must NOT clear Write B error'
  );

  // Scenario 3: Map Properties metadata/scaling edits vs non-material metadata/sibling edits
  // Non-material description change on this scalar must NOT clear error
  await flushAct(async () => {
    await useMapStore.getState().updateMapDef({ ...scalar, description: 'Updated doc only' });
    await drainMicrotasks();
  });
  assert.match(getErrorBannerText(mount.container) ?? '', /Write B failed/);

  // Unrelated sibling Map Properties change must NOT clear this scalar's error
  await flushAct(async () => {
    await useMapStore.getState().updateMapDef({
      ...sibling,
      scaling: { ...sibling.scaling, equation: 'X * 2' },
    });
    await drainMicrotasks();
  });
  assert.match(getErrorBannerText(mount.container) ?? '', /Write B failed/);

  // Material scaling equation edit on THIS scalar MUST clear stale error and update rendered value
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
      tab: { id: 'tab-c', kind: 'map-table', title: rescaledScalar.name, mapId: rescaledScalar.id },
      mapDef: rescaledScalar,
    })
  );
  await flushMicrotasks();
  assert.equal(getErrorBannerText(mount.container), null, 'material Map Properties scaling edit clears error');

  // Restore identity scalar on mount for Scenario 2 & Scenario 4
  await flushAct(async () => {
    await useMapStore.getState().updateMapDef(scalar);
    await drainMicrotasks();
  });
  await mount.rerender(
    ReactMod.createElement(WorkspaceTabContent, {
      tab: { id: 'tab-c', kind: 'map-table', title: scalar.name, mapId: scalar.id },
      mapDef: scalar,
    })
  );
  await flushMicrotasks();
  assert.equal(getScalarInput(mount.container).value, '70');

  // Scenario 2: Re-extraction overlapping in-flight write (maxOpSeq === writeSeqAtStart)
  // Start Write 1 (70 -> 75, held pending); while pending, sibling edit bumps romRevision so
  // useMapMatrix starts background extraction with writeSeqAtStart === maxOpSeq.
  const pendingInFlight = createDeferred<boolean>();
  const overlapExtract = createDeferred<{
    matrix: number[][];
    engineering_matrix: number[][];
    raw_matrix: number[][];
    failed_cells: Array<[number, number]>;
    conversion_error: string | null;
  }>();
  backend.nextPatchHandler = () => pendingInFlight.promise;
  await flushAct(async () => {
    setControlValue(getScalarInput(mount.container), '75');
  });
  await flushAct(async () => {
    getApplyButton(mount.container).click();
    await Promise.resolve();
  });
  assert.equal(getScalarInput(mount.container).value, '75', 'optimistic 75 visible while Write 1 pending');

  // Trigger unrelated romRevision bump while Write 1 is still in-flight (with nextExtractHandler intercepted)
  backend.nextExtractHandler = () => overlapExtract.promise;
  await flushAct(async () => {
    useMapStore.setState({ romRevision: useMapStore.getState().romRevision + 1 });
    await drainMicrotasks();
  });
  await flushAct(async () => {
    overlapExtract.resolve({
      matrix: [[70]],
      engineering_matrix: [[70]],
      raw_matrix: [[70]],
      failed_cells: [],
      conversion_error: null,
    });
    await drainMicrotasks();
  });
  assert.equal(
    getScalarInput(mount.container).value,
    '75',
    'Scenario 2: overlapping extraction must NOT clobber in-flight optimistic UI'
  );

  // Now reject Write 1 -> must roll back cleanly to authoritative 70 from overlapExtract
  await flushAct(async () => {
    pendingInFlight.reject(new Error('Write 1 rejected after overlap extract'));
    await drainMicrotasks();
  });
  assert.equal(getScalarInput(mount.container).value, '70');
  assert.match(getErrorBannerText(mount.container) ?? '', /Write 1 rejected after overlap extract/);

  // Scenario 4: Pending write during document switch (doc-1 -> doc-2) + detached window unmount
  const docSwitchDeferred = createDeferred<boolean>();
  backend.nextPatchHandler = () => docSwitchDeferred.promise;
  await flushAct(async () => {
    getIncrementButton(mount.container).click();
    await Promise.resolve();
  });

  // Switch activeDocId to doc-2 while doc-1 write is still pending
  await flushAct(async () => {
    backend.currentRom[0x10] = 44;
    useMapStore.setState({
      activeDocId: 'doc-2',
      romRevision: 50,
    });
    await drainMicrotasks();
  });
  assert.equal(getScalarInput(mount.container).value, '44');
  assert.equal(getErrorBannerText(mount.container), null);

  await flushAct(async () => {
    docSwitchDeferred.reject(new Error('Stale doc-1 error after doc-2 switch'));
    await drainMicrotasks();
  });
  assert.equal(getScalarInput(mount.container).value, '44');
  assert.equal(getErrorBannerText(mount.container), null, 'stale doc-1 rejection must not pollute doc-2');
  assert.equal(backend.currentRom[0x10], 44);
  await mount.unmount();

  // DetachedWorkspaceWindow pending write unmount safety
  const consoleErrors: unknown[][] = [];
  const origConsoleError = console.error;
  console.error = (...args: unknown[]) => {
    consoleErrors.push(args);
  };
  try {
    const detachedDeferred = createDeferred<boolean>();
    backend.nextPatchHandler = () => detachedDeferred.promise;
    const detachedMount = await mountTracked(
      ReactMod.createElement(DetachedWorkspaceWindow, {
        tab: { id: 'float-c4', kind: 'map-table', title: scalar.name, mapId: scalar.id },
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
        onRevertToOriginal: async (m, sel) => {
          await useMapStore.getState().revertMapToOriginal(m, sel ?? null);
        },
        onEditMapProperties: () => {},
        onSetKind: () => {},
        onDock: () => {},
        onClose: () => {},
      })
    );
    await flushMicrotasks();
    await flushAct(async () => {
      getIncrementButton(detachedMount.container).click();
      await Promise.resolve();
    });
    await detachedMount.unmount();
    await flushAct(async () => {
      detachedDeferred.resolve(true);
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

test('G11.2-D [Mounted Secondary WorkspaceTabContent, Primary WorkspaceViewport, & Browser Mode]: onPatchAxis failures surface sanitized errors with zero duplicate banners', async () => {
  const scalar = makeScalarMap({ id: 'other_scalar', address: 0x10 });
  const map2d = make2dMapWithRomAxes({ id: 'axis_2d', address: 0x20 });
  const backend = new SimulatedG112Backend(
    256,
    [scalar, map2d],
    [
      [0x10, 50],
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
  backend.seedStore(scalar.id); // secondary WorkspaceTabContent uses useMapMatrix().onPatchAxis

  const romBefore = new Uint8Array(backend.currentRom);
  const undoBefore = useMapStore.getState().undoStatus.undo_count;

  // 1. Secondary WorkspaceTabContent inline header edit rejection -> sanitized toast visible, ROM/undo untouched
  const secMount = await mountTracked(
    ReactMod.createElement(WorkspaceTabContent, {
      tab: { id: 'axis-sec-tab', kind: 'map-table', title: map2d.name, mapId: map2d.id },
      mapDef: backend.maps[1],
    })
  );
  await flushMicrotasks();

  backend.nextPatchAxisHandler = async () => {
    throw new Error('Axis write denied at "/root/secret/ecu.bin" (0x0040)');
  };
  const xCol0 = secMount.container.querySelectorAll('thead th')[1];
  assert.ok(xCol0, 'expected X axis header cell');
  await flushAct(async () => {
    xCol0.dispatchEvent(new window.MouseEvent('dblclick', { bubbles: true }));
  });
  const hdrInput = secMount.container.querySelector(
    'input[aria-label="Edit X axis breakpoint 0"]'
  ) as HTMLInputElement | null;
  assert.ok(hdrInput, 'expected inline X axis header input');
  await flushAct(async () => {
    setControlValue(hdrInput, '15');
  });
  await flushAct(async () => {
    hdrInput.dispatchEvent(new window.KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await drainMicrotasks();
  });
  const toastAfterReject = getHeatmapToastText(secMount.container) ?? '';
  assert.match(toastAfterReject, /Axis write denied at "\[path\]" \(0x0040\)/);
  assert.equal(toastAfterReject.includes('/root/secret'), false);
  assert.deepEqual(backend.currentRom, romBefore);
  assert.equal(useMapStore.getState().undoStatus.undo_count, undoBefore);

  // 2. Secondary AxisRescaleDialog rejection -> single inline [data-testid="axis-rescale-error"], ZERO duplicate heatmap-toast!
  const rescaleBtn = secMount.container.querySelector('[data-testid="btn-rescale-axis"]') as HTMLButtonElement | null;
  assert.ok(rescaleBtn, 'expected Rescale Axis button');
  await flushAct(async () => {
    rescaleBtn.click();
  });
  backend.nextPatchAxisHandler = async () => {
    throw new Error('Rescale locked at C:\\Users\\Tuner\\bin.bin (ERR_AXIS_LOCK)');
  };
  const modalSubmitBtn = secMount.container.querySelector('[data-testid="axis-rescale-apply"]') as HTMLButtonElement | null;
  assert.ok(modalSubmitBtn, 'expected AxisRescaleDialog submit button');
  await flushAct(async () => {
    modalSubmitBtn.click();
    await drainMicrotasks();
  });
  const modalErr = getAxisRescaleErrorText(secMount.container) ?? '';
  assert.match(modalErr, /Rescale locked at \[path\] \(ERR_AXIS_LOCK\)/);
  assert.equal(modalErr.includes('C:\\Users'), false);
  // Zero duplicate toast while AxisRescaleDialog renders inline error (toast still holds prior header message? Clear by retry!)
  assert.doesNotMatch(
    getHeatmapToastText(secMount.container) ?? '',
    /Rescale locked/i,
    'modal error must not also duplicate into heatmap-toast'
  );
  assert.deepEqual(backend.currentRom, romBefore);
  assert.equal(useMapStore.getState().undoStatus.undo_count, undoBefore);

  // Retry succeeds -> modal closes, toast confirms update, ROM byte & undo stack updated
  const retryBp1 = secMount.container.querySelector('[data-testid="axis-bp-input-1"]') as HTMLInputElement | null;
  assert.ok(retryBp1, 'expected AxisRescaleDialog breakpoint 1 input for retry edit');
  await flushAct(async () => {
    setControlValue(retryBp1, '45');
  });
  await flushAct(async () => {
    (secMount.container.querySelector('[data-testid="axis-rescale-apply"]') as HTMLButtonElement).click();
    await drainMicrotasks();
  });
  assert.equal(getAxisRescaleErrorText(secMount.container), null);
  assertElementAbsent(secMount.container, '[data-testid="axis-rescale-dialog"]');
  assert.match(getHeatmapToastText(secMount.container) ?? '', /Rescaled Y axis & resampled Z|Updated Y axis breakpoints/);
  assert.equal(backend.currentRom[0x51], 45);
  assert.equal(useMapStore.getState().undoStatus.undo_count, undoBefore + 1);
  await secMount.unmount();

  // 3. Primary WorkspaceViewport AxisRescaleDialog rejection preserves sanitization & zero duplicate toast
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
        [1, 2],
        [3, 4],
      ],
      engineeringMatrix: [
        [1, 2],
        [3, 4],
      ],
      baseMatrix: [
        [1, 2],
        [3, 4],
      ],
      rawMatrix: [
        [1, 2],
        [3, 4],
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
      onPatchCells: () => true,
      onPatchAxis: (axisKind, vals, resampleZ, label) =>
        useMapStore.getState().patchMapAxis(authMap, axisKind, vals, resampleZ, label),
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

  await flushAct(async () => {
    (primMount.container.querySelector('[data-testid="btn-rescale-axis"]') as HTMLButtonElement).click();
  });
  backend.nextPatchAxisHandler = async () => {
    throw new Error('Primary axis blocked on "/opt/ecu/lock.bin"');
  };
  await flushAct(async () => {
    (primMount.container.querySelector('[data-testid="axis-rescale-apply"]') as HTMLButtonElement).click();
    await drainMicrotasks();
  });
  assert.match(getAxisRescaleErrorText(primMount.container) ?? '', /Primary axis blocked on "\[path\]"/);
  assert.equal(getHeatmapToastText(primMount.container), null, 'primary modal failure must show single alert');
  await primMount.unmount();

  // 4. Browser-mode axis rejection via AxisRescaleDialog preserves ROM bytes & undo count
  while (activeIpcs.length > 0) {
    activeIpcs.pop()?.restore();
  }
  useMapStore.getState().reset();
  const browserRom = new Uint8Array(128);
  browserRom[0x20] = 1;
  browserRom[0x21] = 2;
  browserRom[0x22] = 3;
  browserRom[0x23] = 4;
  browserRom[0x40] = 10;
  browserRom[0x41] = 20;
  browserRom[0x50] = 30;
  browserRom[0x51] = 30; // non-monotonic ROM-stored Y axis [30, 30]
  await useMapStore.getState().loadRomBuffer(browserRom, undefined, { label: 'axis-browser.bin' });
  const [browserMap] = hydrateMapsAxesFromRom([map2d], browserRom);
  useMapStore.getState().setMaps([browserMap]);
  const browserSnap = new Uint8Array(useMapStore.getState().romData!);
  const browserUndo = useMapStore.getState().undoStatus.undo_count;

  const browserMount = await mountTracked(
    ReactMod.createElement(WorkspaceTabContent, {
      tab: { id: 'axis-browser-tab', kind: 'map-table', title: browserMap.name, mapId: browserMap.id },
      mapDef: browserMap,
    })
  );
  await flushMicrotasks();

  await flushAct(async () => {
    (browserMount.container.querySelector('[data-testid="btn-rescale-axis"]') as HTMLButtonElement).click();
  });
  // Prove assertElementAbsent throws immediately with primitive `actual` string (zero DOM OOM)
  assert.throws(
    () => assertElementAbsent(browserMount.container, '[data-testid="axis-rescale-dialog"]'),
    (err: unknown) =>
      err instanceof assert.AssertionError &&
      typeof err.actual === 'string' &&
      /axis-rescale-dialog/i.test(err.message)
  );
  // Enable Z resampling on non-monotonic stored Y axis [30, 30] -> writeAxisAndResampleToRom throws cleanly
  const resampleCb = browserMount.container.querySelector(
    '[data-testid="axis-resample-z-checkbox"]'
  ) as HTMLInputElement | null;
  assert.ok(resampleCb, 'expected AxisRescaleDialog resample Z checkbox');
  await flushAct(async () => {
    resampleCb.click();
  });
  assert.equal(resampleCb.checked, true);
  await flushAct(async () => {
    (browserMount.container.querySelector('[data-testid="axis-rescale-apply"]') as HTMLButtonElement).click();
    await drainMicrotasks();
  });
  assert.match(
    getAxisRescaleErrorText(browserMount.container) ?? '',
    /strictly monotonic/i
  );
  assert.equal(
    getHeatmapToastText(browserMount.container),
    null,
    'browser modal rejection must not duplicate heatmap-toast'
  );
  assert.deepEqual(useMapStore.getState().romData, browserSnap);
  assert.equal(useMapStore.getState().undoStatus.undo_count, browserUndo);
});
