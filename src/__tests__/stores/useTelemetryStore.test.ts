import test from 'node:test';
import assert from 'node:assert/strict';
import { flushMicrotasks } from '../../testUtils/tauriTestHelpers.ts';
import { useTelemetryStore } from '../../stores/useTelemetryStore.ts';
import {
  bridgeSubscribeDatalogStatus,
  bridgeSubscribePlaybackStatus,
  resetLocalDatalogState,
} from '../../lib/tauriBridge.ts';
import type { DatalogRecorderStatus, EcuIdentity, PlaybackStatus, SessionMetadata } from '../../types/telemetry.ts';

interface TauriHarness {
  emitEvent: (eventName: string, payload: unknown) => void;
  listenerCount: (eventName: string) => number;
}

async function withMockTauriDesktop(
  invokeImpl: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>,
  run: (harness: TauriHarness) => Promise<void>
): Promise<void> {
  const g = globalThis as unknown as { isTauri?: boolean; window?: Record<string, unknown> };
  const prevIsTauri = g.isTauri;
  const prevWindow = g.window;

  let nextHandlerId = 1;
  let nextEventId = 1;
  const callbacks = new Map<number, (event: { event: string; id: number; payload: unknown }) => void>();
  const listenersByEvent = new Map<string, Map<number, number>>();

  g.isTauri = true;
  g.window = {
    __TAURI_INTERNALS__: {
      transformCallback: (
        cb: (event: { event: string; id: number; payload: unknown }) => void
      ): number => {
        const id = nextHandlerId++;
        callbacks.set(id, cb);
        return id;
      },
      invoke: async (cmd: string, args: Record<string, unknown> = {}): Promise<unknown> => {
        if (cmd === 'plugin:event|listen') {
          const eventName = String(args.event);
          const handlerId = Number(args.handler);
          const eventId = nextEventId++;
          const map = listenersByEvent.get(eventName) ?? new Map<number, number>();
          map.set(eventId, handlerId);
          listenersByEvent.set(eventName, map);
          const result = await invokeImpl(cmd, args);
          return result ?? eventId;
        }
        if (cmd === 'plugin:event|unlisten') {
          const eventName = String(args.event);
          const eventId = Number(args.eventId);
          listenersByEvent.get(eventName)?.delete(eventId);
          return undefined;
        }
        return await invokeImpl(cmd, args);
      },
    },
    __TAURI_EVENT_PLUGIN_INTERNALS__: {
      unregisterListener: (eventName: string, eventId: number) => {
        listenersByEvent.get(eventName)?.delete(eventId);
      },
    },
  };

  try {
    await run({
      emitEvent: (eventName, payload) => {
        const map = listenersByEvent.get(eventName);
        if (!map) return;
        for (const [eventId, handlerId] of map.entries()) {
          callbacks.get(handlerId)?.({ event: eventName, id: eventId, payload });
        }
      },
      listenerCount: (eventName) => listenersByEvent.get(eventName)?.size ?? 0,
    });
  } finally {
    useTelemetryStore.getState().reset();
    await flushMicrotasks();
    if (prevIsTauri === undefined) delete g.isTauri;
    else g.isTauri = prevIsTauri;
    if (prevWindow === undefined) delete g.window;
    else g.window = prevWindow;
  }
}

test.beforeEach(() => {
  resetLocalDatalogState();
  useTelemetryStore.getState().reset();
});

test('useTelemetryStore: browser mode reports zero simulated drivers', async () => {
  const store = useTelemetryStore.getState();
  const drivers = await store.fetchDrivers();
  assert.strictEqual(drivers.length, 0);
  assert.strictEqual(useTelemetryStore.getState().availableDrivers.length, 0);
  assert.strictEqual(useTelemetryStore.getState().selectedDriverId, '');
});

test('useTelemetryStore: panel toggle switches visibility state', () => {
  const store = useTelemetryStore.getState();
  assert.strictEqual(store.isPanelOpen, false);

  store.togglePanel();
  assert.strictEqual(useTelemetryStore.getState().isPanelOpen, true);

  store.togglePanel(false);
  assert.strictEqual(useTelemetryStore.getState().isPanelOpen, false);

  store.togglePanel(true);
  assert.strictEqual(useTelemetryStore.getState().isPanelOpen, true);
});

test('useTelemetryStore: connecting without desktop hardware backend faults honestly', async () => {
  const store = useTelemetryStore.getState();
  assert.strictEqual(store.connectionState.state, 'Disconnected');

  await assert.rejects(async () => {
    await store.connect('obd2:/dev/ttyUSB0');
  }, /desktop application/);

  const state = useTelemetryStore.getState();
  assert.strictEqual(state.connectionState.state, 'Faulted');
  assert.strictEqual(state.identity, null);

  await store.disconnect();
  assert.strictEqual(useTelemetryStore.getState().connectionState.state, 'Disconnected');
});

test('useTelemetryStore: datalog CSV import and playback transport actions', async () => {
  const sampleCsv = [
    '# kiviTuner Datalog Session v1.0',
    '# session_id: ses-store-playback-01',
    '# started_at: 2026-10-24T12:00:00.000Z',
    '# ended_at: 2026-10-24T12:00:00.150Z',
    '# ecu_id: KEIHIN-K56',
    '# protocol: OBD2-Serial',
    '# sample_rate_hz: 20.0',
    '# total_samples: 4',
    '# dropped_samples: 0',
    '# notes: Store Playback Test',
    'timestamp_ms,sequence,rpm,tps,map_kpa,ect_c,iat_c,battery_volts,ignition_advance_deg,injector_pulse_width_ms,afr,speed_kph,gear,status_flags',
    '5000,0,1000.0,0.0,30.0,80.0,20.0,14.00,10.0,2.00,14.70,0.0,0,0x00',
    '5050,1,2000.0,20.0,50.0,80.0,20.0,14.00,15.0,3.00,14.00,15.0,1,0x00',
    '5100,2,3000.0,40.0,70.0,81.0,21.0,14.00,20.0,4.50,13.20,35.0,2,0x00',
    '5150,3,4000.0,80.0,90.0,81.0,21.0,14.00,25.0,6.00,12.80,60.0,3,0x00',
  ].join('\n');

  const store = useTelemetryStore.getState();
  const session = await store.importDatalogCsv(sampleCsv);

  assert.strictEqual(session.session_id, 'ses-store-playback-01');
  assert.strictEqual(session.ecu_identity?.is_simulated, false);

  const loadedState = useTelemetryStore.getState();
  assert.strictEqual(loadedState.telemetrySource, 'playback');
  assert.ok(loadedState.playbackSession !== null);
  assert.strictEqual(loadedState.playbackStatus?.state, 'Stopped');

  await store.startPlayback();
  assert.strictEqual(useTelemetryStore.getState().isPlaybackActive, true);
  assert.strictEqual(useTelemetryStore.getState().playbackStatus?.state, 'Playing');

  await store.pausePlayback();
  assert.strictEqual(useTelemetryStore.getState().isPlaybackActive, false);
  assert.strictEqual(useTelemetryStore.getState().playbackStatus?.state, 'Paused');

  await store.seekPlayback(5100);
  assert.strictEqual(useTelemetryStore.getState().playbackStatus?.current_time_ms, 5100);
  assert.strictEqual(useTelemetryStore.getState().playbackStatus?.current_index, 2);

  await store.setPlaybackSpeed(1.5);
  assert.strictEqual(useTelemetryStore.getState().playbackStatus?.speed, 1.5);

  await store.setPlaybackLoop(true);
  assert.strictEqual(useTelemetryStore.getState().playbackStatus?.loop_playback, true);

  await store.stopPlayback();
  assert.strictEqual(useTelemetryStore.getState().playbackStatus?.state, 'Stopped');
  assert.strictEqual(useTelemetryStore.getState().playbackStatus?.current_index, 0);

  await store.unloadPlayback();
  const unloaded = useTelemetryStore.getState();
  assert.strictEqual(unloaded.playbackStatus, null);
  assert.strictEqual(unloaded.playbackSession, null);
  assert.strictEqual(unloaded.telemetrySource, 'none');
});

test('useTelemetryStore: datalog CSV import rejects invalid non-numeric column data', async () => {
  const store = useTelemetryStore.getState();
  const invalidCsv = [
    '# kiviTuner Datalog Session v1.0',
    '# session_id: ses-invalid-numeric',
    'timestamp_ms,sequence,rpm,tps,map_kpa,ect_c,iat_c,battery_volts,ignition_advance_deg,injector_pulse_width_ms,afr,speed_kph,gear,status_flags',
    '5000,0,1000.0,BAD_TPS,30.0,80.0,20.0,14.00,10.0,2.00,14.70,0.0,0,0x00',
  ].join('\n');

  await assert.rejects(async () => {
    await store.importDatalogCsv(invalidCsv);
  }, /invalid numeric data for tps/);
});

test('datalogBridge: unsubscribe before listen resolves drops incoming datalog and playback events', async () => {
  let resolveListen: (() => void) | null = null;
  const listenGate = new Promise<void>((resolve) => {
    resolveListen = resolve;
  });
  const receivedDatalog: DatalogRecorderStatus[] = [];
  const receivedPlayback: PlaybackStatus[] = [];

  await withMockTauriDesktop(
    async (cmd) => {
      if (cmd === 'plugin:event|listen') {
        await listenGate;
        return undefined;
      }
      return undefined;
    },
    async (harness) => {
      const unsubDatalog = bridgeSubscribeDatalogStatus((s) => receivedDatalog.push(s));
      const unsubPlayback = bridgeSubscribePlaybackStatus((s) => receivedPlayback.push(s));

      unsubDatalog();
      unsubPlayback();

      harness.emitEvent('kivi://datalog-status', {
        state: { state: 'Recording' },
        elapsed_ms: 100,
        sample_count: 5,
        dropped_count: 0,
      } satisfies DatalogRecorderStatus);
      harness.emitEvent('kivi://playback-status', {
        state: 'Playing',
        current_time_ms: 50,
        total_duration_ms: 1000,
        current_index: 1,
        total_samples: 20,
        speed: 1,
        loop_playback: false,
      } satisfies PlaybackStatus);

      assert.strictEqual(receivedDatalog.length, 0);
      assert.strictEqual(receivedPlayback.length, 0);

      resolveListen?.();
      await flushMicrotasks();
      assert.strictEqual(harness.listenerCount('kivi://datalog-status'), 0);
      assert.strictEqual(harness.listenerCount('kivi://playback-status'), 0);
    }
  );
});

test('useTelemetryStore: stale connect failure and callbacks after epoch change do not clobber newer connection', async () => {
  let rejectFirstConnect: ((err: Error) => void) | null = null;
  let connectCall = 0;

  const ecuB: EcuIdentity = {
    ecu_id: 'ECU-B',
    software_version: '1.0',
    hardware_version: 'rev2',
    protocol_name: 'OBD2',
    is_simulated: false,
  };

  await withMockTauriDesktop(
    async (cmd) => {
      if (cmd === 'connect_ecu') {
        connectCall += 1;
        if (connectCall === 1) {
          return await new Promise<EcuIdentity>((_, reject) => {
            rejectFirstConnect = reject;
          });
        }
        return ecuB;
      }
      return undefined;
    },
    async (harness) => {
      const firstConnect = useTelemetryStore.getState().connect('obd2:/dev/ttyUSB0');
      await Promise.resolve();

      await useTelemetryStore.getState().connect('obd2:/dev/ttyUSB1');
      assert.strictEqual(useTelemetryStore.getState().connectionState.state, 'Connected');
      assert.strictEqual(useTelemetryStore.getState().identity?.ecu_id, 'ECU-B');

      rejectFirstConnect?.(new Error('port timeout'));
      await assert.rejects(() => firstConnect, /port timeout/);

      // Stale connect catch must NOT wipe the newer connection or subscriptions
      const afterStaleReject = useTelemetryStore.getState();
      assert.strictEqual(afterStaleReject.telemetrySource, 'live');
      assert.strictEqual(afterStaleReject.connectionState.state, 'Connected');
      assert.strictEqual(afterStaleReject.identity?.ecu_id, 'ECU-B');

      // Newer connection's datalog status listener must still be active
      harness.emitEvent('kivi://datalog-status', {
        state: { state: 'Recording' },
        elapsed_ms: 250,
        sample_count: 10,
        dropped_count: 0,
      } satisfies DatalogRecorderStatus);
      assert.strictEqual(useTelemetryStore.getState().isRecording, true);
    }
  );
});

test('useTelemetryStore: stale importDatalogCsv resolving after epoch change does not overwrite live source', async () => {
  let resolveLoadPlayback: ((meta: SessionMetadata) => void) | null = null;
  const ecuB: EcuIdentity = {
    ecu_id: 'ECU-LIVE',
    software_version: '2.0',
    hardware_version: 'rev3',
    protocol_name: 'OBD2',
    is_simulated: false,
  };
  const staleMetadata: SessionMetadata = {
    session_id: 'stale-csv-session',
    schema_version: 1,
    started_at_iso: '2026-11-29T00:00:00.000Z',
    sample_rate_hz: 20,
    total_samples_recorded: 2,
    dropped_samples_count: 0,
    notes: '',
  };
  const playbackStatus: PlaybackStatus = {
    state: 'Stopped',
    current_time_ms: 0,
    total_duration_ms: 100,
    current_index: 0,
    total_samples: 2,
    speed: 1,
    loop_playback: false,
  };

  await withMockTauriDesktop(
    async (cmd) => {
      if (cmd === 'load_datalog_playback') {
        return await new Promise<SessionMetadata>((resolve) => {
          resolveLoadPlayback = resolve;
        });
      }
      if (cmd === 'get_playback_status') {
        return playbackStatus;
      }
      if (cmd === 'connect_ecu') {
        return ecuB;
      }
      return undefined;
    },
    async () => {
      const staleImport = useTelemetryStore.getState().importDatalogCsv('csv');
      await Promise.resolve();

      await useTelemetryStore.getState().connect('obd2:/dev/ttyUSB0');
      assert.strictEqual(useTelemetryStore.getState().telemetrySource, 'live');
      assert.strictEqual(useTelemetryStore.getState().connectionState.state, 'Connected');

      resolveLoadPlayback?.(staleMetadata);
      const returnedMeta = await staleImport;
      assert.strictEqual(returnedMeta.session_id, 'stale-csv-session');

      const state = useTelemetryStore.getState();
      assert.strictEqual(state.telemetrySource, 'live');
      assert.strictEqual(state.playbackSession, null);
      assert.strictEqual(state.playbackStatus, null);
      assert.strictEqual(state.connectionState.state, 'Connected');
    }
  );
});

test('useTelemetryStore: connectionEpoch stays isolated across playback import and unloadPlayback restores live mode when connected', async () => {
  const ecuLive: EcuIdentity = {
    ecu_id: 'ECU-EPOCH',
    software_version: '1.0',
    hardware_version: 'rev1',
    protocol_name: 'OBD2',
    is_simulated: false,
  };
  const meta: SessionMetadata = {
    session_id: 'pb-session',
    schema_version: 1,
    started_at_iso: '2026-12-07T00:00:00.000Z',
    sample_rate_hz: 20,
    total_samples_recorded: 1,
    dropped_samples_count: 0,
    notes: '',
  };
  const status: PlaybackStatus = {
    state: 'Stopped',
    current_time_ms: 0,
    total_duration_ms: 50,
    current_index: 0,
    total_samples: 1,
    speed: 1,
    loop_playback: false,
  };

  await withMockTauriDesktop(
    async (cmd) => {
      if (cmd === 'connect_ecu') return ecuLive;
      if (cmd === 'load_datalog_playback') return meta;
      if (cmd === 'get_playback_status') return status;
      if (cmd === 'unload_datalog_playback') return undefined;
      return undefined;
    },
    async (harness) => {
      await useTelemetryStore.getState().connect('obd2:/dev/ttyUSB0');
      await useTelemetryStore.getState().importDatalogCsv('timestamp_ms,rpm\n0,1500\n');
      assert.strictEqual(useTelemetryStore.getState().telemetrySource, 'playback');

      // Playback import must NOT silence live ECU status listener (`connectionEpoch` stayed untouched).
      harness.emitEvent('kivi://ecu-status', { state: 'Disconnected' });
      assert.strictEqual(useTelemetryStore.getState().connectionState.state, 'Disconnected');

      harness.emitEvent('kivi://ecu-status', {
        state: 'Connected',
        details: { identity: ecuLive },
      });
      assert.strictEqual(useTelemetryStore.getState().connectionState.state, 'Connected');

      await useTelemetryStore.getState().unloadPlayback();
      const afterUnload = useTelemetryStore.getState();
      assert.strictEqual(afterUnload.telemetrySource, 'live');
      assert.strictEqual(afterUnload.playbackSession, null);
      assert.strictEqual(afterUnload.playbackStatus, null);
      assert.strictEqual(afterUnload.isPlaybackActive, false);
    }
  );
});
