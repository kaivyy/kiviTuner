import { after, afterEach, before, beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import type { ReactNode } from 'react';
import {
  flushAct,
  flushMicrotasks,
  installMockTauriIpc,
  mountComponent,
  registerTsxLoaderHooks,
  setupDomEnvironment,
  type DomEnvironmentHandle,
  type MockTauriIpcHandle,
  type MountedComponentHandle,
} from '../../../../testUtils/reactDomHarness.ts';
import type { MapStoreState } from '../../../../stores/mapStoreState.ts';
import type { EcuToolsTabProps } from '../../../../components/modals/workbench/EcuToolsTab.tsx';
import type { FlashSafetyFlightCardProps } from '../../../../components/toolkit/FlashSafetyFlightCard.tsx';
import type { SeedKeyEngineInfo } from '../../../../lib/bridge/ecuToolsBridge.ts';

let ReactMod: typeof import('react');
let EcuToolsTab: React.FC<EcuToolsTabProps>;
let FlashSafetyFlightCard: React.FC<FlashSafetyFlightCardProps>;
let useMapStore: {
  <T>(selector: (state: MapStoreState) => T): T;
  getState: () => MapStoreState;
  setState: (partial: Partial<MapStoreState>) => void;
};

let dom: DomEnvironmentHandle | null = null;
let ipc: MockTauriIpcHandle | null = null;
const activeMounts: MountedComponentHandle[] = [];

const SAMPLE_ENGINES: SeedKeyEngineInfo[] = [
  {
    id: 'gm_vpw',
    name: 'GM Delco Class-2 VPW (256 bytecode algos)',
    family: 'GM Delco',
    key_bits: 16,
    verified_for_live_hardware: false,
    requires_rom: false,
    notes: 'Pass 16-bit seed hex + algo_index (0..255)',
  },
  {
    id: 'honda_shindengen_rom',
    name: 'Honda Shindengen Write Key (from ROM signature)',
    family: 'Honda Moto',
    key_bits: 16,
    verified_for_live_hardware: false,
    requires_rom: true,
    notes: 'Uses active loaded workspace ROM on backend',
  },
  {
    id: 'saab_trionic8',
    name: 'Saab Trionic 8 SecurityAccess (0x01 / 0xFB / 0xFD)',
    family: 'Saab Trionic',
    key_bits: 16,
    verified_for_live_hardware: false,
    requires_rom: false,
    notes: 'Pass level 1, 251=0xFB, or 253=0xFD',
  },
];

before(async () => {
  dom = setupDomEnvironment();
  registerTsxLoaderHooks();
  ReactMod = await import('react');
  useMapStore = (await import('../../../../stores/useMapStore.ts')).useMapStore;
  EcuToolsTab = (await import('../../../../components/modals/workbench/EcuToolsTab.tsx')).EcuToolsTab;
  FlashSafetyFlightCard = (await import('../../../../components/toolkit/FlashSafetyFlightCard.tsx')).FlashSafetyFlightCard;
});

beforeEach(() => {
  if (typeof document !== 'undefined') document.body.innerHTML = '';
  useMapStore.getState().reset();
});

afterEach(async () => {
  while (activeMounts.length > 0) {
    const h = activeMounts.pop();
    if (h) await h.unmount();
  }
  if (ipc) {
    ipc.restore();
    ipc = null;
  }
  if (typeof document !== 'undefined') document.body.innerHTML = '';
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
  const h = await mountComponent(element);
  activeMounts.push(h);
  return h;
}

function setControlValue(el: HTMLInputElement | HTMLSelectElement, nextVal: string): void {
  const proto =
    el instanceof window.HTMLSelectElement
      ? window.HTMLSelectElement.prototype
      : window.HTMLInputElement.prototype;
  const setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set;
  if (setter) setter.call(el, nextVal);
  else el.value = nextVal;
  const evName = el instanceof window.HTMLSelectElement ? 'change' : 'input';
  el.dispatchEvent(new window.Event(evName, { bubbles: true }));
  if (evName === 'input') {
    el.dispatchEvent(new window.Event('change', { bubbles: true }));
  }
}

test('EcuToolsTab validates inputs strictly, binds active workspace ROM, and blocks stale responses', async () => {
  const infoMsgs: string[] = [];
  let resolveDeferredCompute: ((v: unknown) => void) | null = null;

  ipc = installMockTauriIpc((cmd, args) => {
    if (cmd === 'list_seed_key_algorithms_cmd') return SAMPLE_ENGINES;
    if (cmd === 'list_moto_ecu_profiles_cmd') return [];
    if (cmd === 'compute_oem_seed_key_cmd') {
      if (args.seedHex === '9999') {
        return new Promise((resolve) => {
          resolveDeferredCompute = resolve;
        });
      }
      return {
        algorithm_id: args.algorithmId,
        key_hex: args.algorithmId === 'honda_shindengen_rom' ? 'CAFE' : 'BEEF',
        key_bytes: args.algorithmId === 'honda_shindengen_rom' ? [0xca, 0xfe] : [0xbe, 0xef],
      };
    }
    return null;
  });

  const handle = await mountTracked(
    ReactMod.createElement(EcuToolsTab, {
      rom: null,
      onInfo: (msg) => infoMsgs.push(msg),
    })
  );
  await flushAct(async () => {
    await flushMicrotasks();
  });

  // Unverified bench warning renders immediately.
  assert.match(handle.container.textContent ?? '', /\[Bench\/Simulated Only - Blocked on Live ECU\]/);

  const select = handle.container.querySelector('select[aria-label="Seed-Key algorithm"]') as HTMLSelectElement;
  const seedInput = handle.container.querySelector('input[aria-label="Seed hex"]') as HTMLInputElement;
  const algoIdxInput = handle.container.querySelector('input[aria-label="Algorithm index"]') as HTMLInputElement;
  const computeBtn = Array.from(handle.container.querySelectorAll('button')).find(
    (b) => b.textContent?.trim() === 'Compute Key'
  ) as HTMLButtonElement;
  assert.ok(select && seedInput && algoIdxInput && computeBtn);

  // 1. Selecting honda_shindengen_rom with no ROM loaded refuses client-side before IPC.
  await flushAct(() => {
    setControlValue(select, 'honda_shindengen_rom');
  });
  await flushAct(async () => {
    computeBtn.click();
    await flushMicrotasks();
  });
  assert.match(handle.container.textContent ?? '', /requires a loaded workspace ROM/i);
  assert.equal(ipc.calls.filter((c) => c.cmd === 'compute_oem_seed_key_cmd').length, 0);

  // 2. Loading active workspace ROM lets Shindengen compute via backend without shipping raw ROM bytes.
  await flushAct(() => {
    useMapStore.setState({ romLoaded: true, activeDocId: 'rom-1', romRevision: 4 });
  });
  await handle.rerender(
    ReactMod.createElement(EcuToolsTab, {
      rom: new Uint8Array(64),
      onInfo: (msg) => infoMsgs.push(msg),
    })
  );
  await flushAct(async () => {
    computeBtn.click();
    await flushMicrotasks();
  });
  const shCalls = ipc.calls.filter((c) => c.cmd === 'compute_oem_seed_key_cmd');
  assert.equal(shCalls.length, 1);
  assert.deepEqual(shCalls[0].args, {
    algorithmId: 'honda_shindengen_rom',
    seedHex: '1234',
    algoIndex: 0,
    extraHex: null,
    expectedDocId: 'rom-1',
    expectedRomRevision: 4,
  });
  assert.match(handle.container.textContent ?? '', /Key: 0xCAFE \(2 bytes\)/);

  // 3. Switching to saab_trionic8 passes 0xFB -> 251, while garbage algoIndex blocks IPC.
  await flushAct(() => {
    setControlValue(select, 'saab_trionic8');
  });
  await flushAct(async () => {
    computeBtn.click();
    await flushMicrotasks();
  });
  const t8Calls = ipc.calls.filter((c) => c.cmd === 'compute_oem_seed_key_cmd');
  const t8Call = t8Calls[t8Calls.length - 1];
  assert.equal(t8Call?.args.algoIndex, 251);

  const countBeforeInvalid = ipc.calls.filter((c) => c.cmd === 'compute_oem_seed_key_cmd').length;
  await flushAct(() => {
    setControlValue(algoIdxInput, '12abc');
  });
  await flushAct(async () => {
    computeBtn.click();
    await flushMicrotasks();
  });
  assert.equal(ipc.calls.filter((c) => c.cmd === 'compute_oem_seed_key_cmd').length, countBeforeInvalid);
  assert.match(handle.container.textContent ?? '', /Invalid algorithm index/);

  // 4. Stale in-flight compute response is discarded if activeDocId changes mid-flight.
  await flushAct(() => {
    setControlValue(algoIdxInput, '0xFB');
    setControlValue(seedInput, '9999');
  });
  await flushAct(async () => {
    computeBtn.click();
    await flushMicrotasks();
  });
  assert.ok(resolveDeferredCompute, 'deferred compute promise should be pending');
  await flushAct(() => {
    useMapStore.setState({ activeDocId: 'rom-2', romRevision: 5 });
  });
  await flushAct(async () => {
    resolveDeferredCompute?.({
      algorithm_id: 'saab_trionic8',
      key_hex: 'DEAD',
      key_bytes: [0xde, 0xad],
    });
    await flushMicrotasks();
  });
  assert.doesNotMatch(handle.container.textContent ?? '', /Key: 0xDEAD/);
  assert.ok(infoMsgs.length >= 2);
});

test('FlashSafetyFlightCard renders locked default state, toggles write lock via IPC, and omits Seed-Key unlock controls', async () => {
  const logs: string[] = [];
  let unlocked = false;

  ipc = installMockTauriIpc((cmd, args) => {
    if (cmd === 'list_hardware_verification_matrix') {
      return [
        {
          id: 'proto_uds',
          name: 'ISO 14229 UDS Standard',
          tier: 'ExperimentalUntested',
          supports_read: true,
          supports_write: true,
          evidence_note: 'Mock-tested; live ECU requires physical bench verification.',
        },
      ];
    }
    if (cmd === 'get_experimental_write_unlock') return unlocked;
    if (cmd === 'set_experimental_write_unlock') {
      unlocked = Boolean(args.enabled);
      return unlocked;
    }
    if (cmd === 'get_bus_flight_log') return [];
    return null;
  });

  const handle = await mountTracked(
    ReactMod.createElement(FlashSafetyFlightCard, {
      onLog: (level, text) => logs.push(`${level}:${text}`),
    })
  );
  await flushAct(async () => {
    await flushMicrotasks();
  });

  assert.match(handle.container.textContent ?? '', /Live Write Locked/);
  const checkbox = handle.container.querySelector('input[type="checkbox"]') as HTMLInputElement;
  assert.ok(checkbox);
  assert.equal(checkbox.checked, false);

  // Expand Hardware Safety Matrix and inspect tier label.
  const toggleMatrixBtn = Array.from(handle.container.querySelectorAll('button')).find((b) =>
    b.textContent?.includes('Hardware Safety Matrix')
  ) as HTMLButtonElement;
  assert.ok(toggleMatrixBtn);
  await flushAct(() => {
    toggleMatrixBtn.click();
  });
  assert.match(handle.container.textContent ?? '', /Experimental \(Untested\)/);

  // Confirm no Seed-Key selector or unlock input leaked into FlashSafetyFlightCard.
  assert.equal(handle.container.querySelector('select[aria-label="Seed-Key algorithm"]'), null);
  assert.equal(handle.container.querySelector('input[aria-label="Seed hex"]'), null);

  // Toggling Bench/Expert unlock invokes backend command cleanly.
  await flushAct(async () => {
    checkbox.click();
    await flushMicrotasks();
  });
  const setCalls = ipc.calls.filter((c) => c.cmd === 'set_experimental_write_unlock');
  assert.equal(setCalls.length, 1);
  assert.match(handle.container.textContent ?? '', /Write Unlocked \(Expert\)/);
  assert.ok(logs.some((l) => l.startsWith('warn:')));
});

test('EcuToolsTab distinguishes Reconciled Conflict and Unknown without displaying raw ME9 as confirmed identity', async () => {
  let mode: 'conflict' | 'unknown' = 'conflict';
  ipc = installMockTauriIpc((cmd) => {
    if (cmd === 'list_seed_key_algorithms_cmd') return [];
    if (cmd === 'list_moto_ecu_profiles_cmd') return [];
    if (cmd === 'fingerprint_ecu_rom') {
      if (mode === 'conflict') {
        return {
          manufacturer: 'Bosch',
          family: 'EDC16 / MED9 / ME9',
          variant: '8192 KiB',
          cal_ids: [],
          hw_numbers: ['0261S19000'],
          sw_numbers: ['10SW002412'],
          part_numbers: [],
          confidence: 0.35,
          evidence: [],
          identity_status: 'conflict',
          conflicts: ["ISA/size contradiction: fingerprint 'EDC16 / MED9 / ME9' is inconsistent with TriCore/8MiB"],
        };
      }
      return {
        manufacturer: 'Unknown',
        family: 'Unclassified Binary',
        variant: '2048 KiB',
        cal_ids: [],
        hw_numbers: [],
        sw_numbers: [],
        part_numbers: [],
        confidence: 0.1,
        evidence: [],
        identity_status: 'unknown',
        conflicts: [],
      };
    }
    if (cmd === 'check_ecu_coherence_cmd') {
      return {
        status: mode === 'conflict' ? 'conflict' : 'gap',
        conflict: mode === 'conflict',
        expected_arch: null,
        detected_arch: mode === 'conflict' ? 'TriCore' : 'Unknown',
        checks: [],
        verification_state: mode === 'conflict' ? 'contradicts_family' : 'unknown',
        mcu_assessment: null,
      };
    }
    if (cmd === 'discover_workspace_twin_maps_cmd') return [];
    if (cmd === 'verify_oem_checksum_by_id') return null;
    return null;
  });

  useMapStore.setState({ romLoaded: true, activeDocId: 'rom-mg1', romRevision: 1 });
  const handle = await mountTracked(
    ReactMod.createElement(EcuToolsTab, {
      rom: new Uint8Array(64),
      onInfo: () => {},
    })
  );
  const idBtn = Array.from(handle.container.querySelectorAll('button')).find(
    (b) => b.textContent?.trim() === 'Identify ROM'
  ) as HTMLButtonElement;
  assert.ok(idBtn);

  await flushAct(async () => {
    idBtn.click();
    await flushMicrotasks();
  });

  const badge1 = handle.container.querySelector('[data-testid="ecu-identity-status-badge"]')?.textContent;
  const label1 = handle.container.querySelector('[data-testid="ecu-reconciled-identity-label"]')?.textContent;
  const raw1 = handle.container.querySelector('[data-testid="ecu-raw-candidate-line"]')?.textContent;
  const conflict1 = handle.container.querySelector('[data-testid="ecu-identity-conflict-banner"]')?.textContent;
  assert.equal(badge1, 'Conflict (Contradicted)');
  assert.ok(label1?.includes('Conflict'));
  assert.ok(!label1?.includes('ME9'));
  assert.ok(raw1?.includes('Raw candidate (contradicted / withheld): Bosch EDC16 / MED9 / ME9'));
  assert.ok(conflict1?.includes('TriCore/8MiB'));

  mode = 'unknown';
  await flushAct(async () => {
    idBtn.click();
    await flushMicrotasks();
  });
  const badge2 = handle.container.querySelector('[data-testid="ecu-identity-status-badge"]')?.textContent;
  const label2 = handle.container.querySelector('[data-testid="ecu-reconciled-identity-label"]')?.textContent;
  assert.equal(badge2, 'Unknown');
  assert.ok(label2?.includes('Unknown'));

  // Switching to another ROM document clears stale identity state immediately.
  await flushAct(async () => {
    useMapStore.setState({ activeDocId: 'rom-other', romRevision: 1 });
    await flushMicrotasks();
  });
  assert.equal(handle.container.querySelector('[data-testid="ecu-identity-status-badge"]'), null);
});
