import assert from 'node:assert/strict';
import { after, afterEach, before, beforeEach, test } from 'node:test';
import type { ReactNode } from 'react';
import {
  parseDatalogSessionFromCsv,
  serializeDatalogSessionToCsv,
} from '../../../lib/bridge/datalogCsv.ts';
import {
  getTelemetrySafetyBanner,
  isVirtualSimulatorStreamActive,
} from '../../../components/telemetry/telemetryPanelModel.ts';
import type { SessionMetadata, TelemetryFrame } from '../../../types/telemetry.ts';
import {
  flushAct,
  mountComponent,
  registerTsxLoaderHooks,
  setupDomEnvironment,
  type DomEnvironmentHandle,
  type MountedComponentHandle,
} from '../../../testUtils/reactDomHarness.ts';
import type { TelemetryState } from '../../../stores/useTelemetryStore.ts';
import type { TelemetryDevPanelProps } from '../../../components/telemetry/TelemetryDevPanel.tsx';
import type { FlashPanelProps } from '../../../components/toolkit/FlashPanel.tsx';

let ReactMod: typeof import('react');
let TelemetryDevPanel: React.FC<TelemetryDevPanelProps>;
let FlashPanel: React.FC<FlashPanelProps>;
let useTelemetryStore: {
  <T>(selector: (state: TelemetryState) => T): T;
  getState: () => TelemetryState;
  setState: (partial: Partial<TelemetryState>) => void;
};

let dom: DomEnvironmentHandle | null = null;
const activeMounts: MountedComponentHandle[] = [];

before(async () => {
  dom = setupDomEnvironment();
  registerTsxLoaderHooks();
  ReactMod = await import('react');
  useTelemetryStore = (await import('../../../stores/useTelemetryStore.ts')).useTelemetryStore;
  TelemetryDevPanel = (await import('../../../components/telemetry/TelemetryDevPanel.tsx'))
    .TelemetryDevPanel;
  FlashPanel = (await import('../../../components/toolkit/FlashPanel.tsx')).FlashPanel;
});

beforeEach(() => {
  if (typeof document !== 'undefined') {
    document.body.innerHTML = '';
  }
  useTelemetryStore.getState().reset();
});

afterEach(async () => {
  while (activeMounts.length > 0) {
    const h = activeMounts.pop();
    if (h) await h.unmount();
  }
  if (typeof document !== 'undefined') {
    document.body.innerHTML = '';
  }
  useTelemetryStore.getState().reset();
});

after(async () => {
  useTelemetryStore.getState().reset();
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

function makeFrame(isSimulated: boolean): TelemetryFrame {
  return {
    timestamp_ms: 1000,
    sequence: 1,
    is_simulated: isSimulated,
    rpm: 2400,
    tps: 15,
    map_kpa: 55,
    ect_c: 82,
    iat_c: 28,
    battery_volts: 13.8,
    ignition_advance_deg: 18,
    injector_pulse_width_ms: 3.2,
    afr: 14.3,
    speed_kph: 45,
    gear: 3,
    status_flags: {
      check_engine_light: false,
      limp_mode: false,
      low_voltage: false,
      overheating: false,
      stale_sample: false,
      communication_fault: false,
    },
  };
}

test('datalogCsv: serializes and restores # simulated: true|false cleanly', () => {
  const simMetadata: SessionMetadata = {
    session_id: 'sim-01',
    schema_version: 1,
    started_at_iso: '2026-12-04T00:00:00.000Z',
    ended_at_iso: '2026-12-04T00:00:01.000Z',
    ecu_identity: {
      ecu_id: 'VIRTUAL-SIM-BENCH',
      vin: null,
      software_version: 'SIM-1',
      hardware_version: 'BENCH',
      protocol_name: 'VirtualSimulator',
      is_simulated: true,
    },
    sample_rate_hz: 20,
    total_samples_recorded: 1,
    dropped_samples_count: 0,
    notes: '',
  };

  const csvSim = serializeDatalogSessionToCsv({
    metadata: simMetadata,
    frames: [makeFrame(true)],
  });
  assert.ok(csvSim.includes('# simulated: true'));
  const parsedSim = parseDatalogSessionFromCsv(csvSim);
  assert.strictEqual(parsedSim.metadata.ecu_identity?.is_simulated, true);
  assert.strictEqual(parsedSim.frames[0].is_simulated, true);

  const realMetadata: SessionMetadata = {
    ...simMetadata,
    ecu_identity: {
      ...simMetadata.ecu_identity!,
      ecu_id: 'KEIHIN-38770',
      protocol_name: 'Honda K-Line',
      is_simulated: false,
    },
  };
  const csvReal = serializeDatalogSessionToCsv({
    metadata: realMetadata,
    frames: [makeFrame(false)],
  });
  assert.ok(csvReal.includes('# simulated: false'));
  const parsedReal = parseDatalogSessionFromCsv(csvReal);
  assert.strictEqual(parsedReal.metadata.ecu_identity?.is_simulated, false);
  assert.strictEqual(parsedReal.frames[0].is_simulated, false);
});

test('telemetryPanelModel: [SIMULATED] banner shows only for simulator live or simulated playback', () => {
  assert.strictEqual(
    getTelemetrySafetyBanner({
      telemetrySource: 'none',
      connectionState: 'Disconnected',
      selectedDriverId: 'virtual_simulator',
      identity: null,
      latestFrame: null,
      playbackSession: null,
    }).kind,
    'none'
  );

  assert.strictEqual(
    getTelemetrySafetyBanner({
      telemetrySource: 'live',
      connectionState: 'Connected',
      selectedDriverId: 'elm327:/dev/ttyUSB0',
      identity: { is_simulated: false },
      latestFrame: makeFrame(false),
      playbackSession: null,
    }).kind,
    'physical'
  );

  const simBanner = getTelemetrySafetyBanner({
    telemetrySource: 'live',
    connectionState: 'Connected',
    selectedDriverId: 'virtual_simulator:dyno',
    identity: { is_simulated: true },
    latestFrame: makeFrame(true),
    playbackSession: null,
  });
  assert.strictEqual(simBanner.kind, 'simulated');
  assert.strictEqual(simBanner.title, 'SIMULATED BENCH DATA — NO PHYSICAL ECU');

  assert.strictEqual(
    getTelemetrySafetyBanner({
      telemetrySource: 'playback',
      connectionState: 'Disconnected',
      selectedDriverId: '',
      identity: null,
      latestFrame: makeFrame(false),
      playbackSession: { ecu_identity: { ecu_id: 'REAL', vin: null, software_version: '', hardware_version: '', protocol_name: 'KWP', is_simulated: false } },
    }).kind,
    'none'
  );

  assert.strictEqual(
    getTelemetrySafetyBanner({
      telemetrySource: 'playback',
      connectionState: 'Disconnected',
      selectedDriverId: '',
      identity: null,
      latestFrame: makeFrame(true),
      playbackSession: { ecu_identity: { ecu_id: 'SIM', vin: null, software_version: '', hardware_version: '', protocol_name: 'VirtualSimulator', is_simulated: true } },
    }).kind,
    'simulated'
  );
});

test('TelemetryDevPanel + FlashPanel: conditional [SIMULATED] banner and Flash Read/Write isolation gate', async () => {
  const telemetryMount = await mountTracked(
    ReactMod.createElement(TelemetryDevPanel, { standalone: true })
  );
  assert.strictEqual(
    telemetryMount.container.querySelector('[data-testid="telemetry-simulated-banner"]'),
    null
  );

  await flushAct(async () => {
    useTelemetryStore.setState({
      telemetrySource: 'live',
      selectedDriverId: 'virtual_simulator',
      connectionState: {
        state: 'Connected',
        details: {
          identity: {
            ecu_id: 'VIRTUAL-SIM-BENCH',
            vin: null,
            software_version: 'SIM',
            hardware_version: 'BENCH',
            protocol_name: 'VirtualSimulator',
            is_simulated: true,
          },
        },
      },
      identity: {
        ecu_id: 'VIRTUAL-SIM-BENCH',
        vin: null,
        software_version: 'SIM',
        hardware_version: 'BENCH',
        protocol_name: 'VirtualSimulator',
        is_simulated: true,
      },
      latestFrame: makeFrame(true),
    });
  });

  const simBanner = telemetryMount.container.querySelector(
    '[data-testid="telemetry-simulated-banner"]'
  );
  assert.ok(simBanner?.textContent?.includes('SIMULATED BENCH DATA — NO PHYSICAL ECU'));

  const flashMount = await mountTracked(
    ReactMod.createElement(FlashPanel, {
      isOpen: true,
      onClose: () => {},
      rom: new Uint8Array(64),
      onDumped: () => {},
      standalone: true,
    })
  );
  assert.ok(
    flashMount.container.querySelector('[data-testid="flash-simulator-blocked-banner"]') !== null
  );
  assert.strictEqual(
    isVirtualSimulatorStreamActive({
      telemetrySource: 'live',
      connectionState: 'Connected',
      selectedDriverId: 'virtual_simulator',
      identity: { is_simulated: true },
      latestFrame: makeFrame(true),
    }),
    true
  );

  const buttons = Array.from(flashMount.container.querySelectorAll('button'));
  const readBtn = buttons.find((b) => b.textContent?.includes('Read into editor'));
  const udsBtn = buttons.find((b) => b.textContent?.includes('Read via UDS 0x23'));
  const writeBtn = buttons.find((b) => b.textContent?.includes('Write and verify'));
  assert.strictEqual(readBtn?.disabled, true);
  assert.strictEqual(udsBtn?.disabled, true);
  assert.strictEqual(writeBtn?.disabled, true);

  await flushAct(async () => {
    useTelemetryStore.setState({
      telemetrySource: 'live',
      selectedDriverId: 'elm327:/dev/ttyUSB0',
      connectionState: {
        state: 'Connected',
        details: {
          identity: {
            ecu_id: 'KEIHIN-38770',
            vin: null,
            software_version: '1.0',
            hardware_version: 'HW1',
            protocol_name: 'OBD2',
            is_simulated: false,
          },
        },
      },
      identity: {
        ecu_id: 'KEIHIN-38770',
        vin: null,
        software_version: '1.0',
        hardware_version: 'HW1',
        protocol_name: 'OBD2',
        is_simulated: false,
      },
      latestFrame: makeFrame(false),
    });
  });

  assert.strictEqual(
    telemetryMount.container.querySelector('[data-testid="telemetry-simulated-banner"]'),
    null
  );
  assert.strictEqual(
    flashMount.container.querySelector('[data-testid="flash-simulator-blocked-banner"]'),
    null
  );
});
