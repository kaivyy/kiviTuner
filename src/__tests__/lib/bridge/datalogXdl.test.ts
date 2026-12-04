import { test } from 'node:test';
import assert from 'node:assert/strict';
import { parseDatalogSessionFromXdl, serializeDatalogSessionToXdl } from '../../../lib/bridge/datalogXdl.ts';
import type { SessionMetadata, TelemetryFrame } from '../../../types/telemetry.ts';

test('datalogXdl round-trips session metadata, ECU header, escaped notes, and frames', () => {
  const metadata: SessionMetadata = {
    session_id: 'ses-ts-xdl',
    schema_version: 1,
    started_at_iso: '2026-11-29T12:00:00Z',
    ended_at_iso: null,
    ecu_identity: {
      ecu_id: 'MED17',
      vin: 'WVWZZZ1KZDW000001',
      software_version: '0261S07001',
      hardware_version: '06J906027',
      protocol_name: 'ISO-TP / UDS',
      is_simulated: false,
    },
    sample_rate_hz: 20,
    total_samples_recorded: 1,
    dropped_samples_count: 0,
    notes: 'Dyno run <3> & boost',
  };

  const frames: TelemetryFrame[] = [
    {
      timestamp_ms: 250,
      sequence: 5,
      is_simulated: false,
      rpm: 4100,
      tps: 99.5,
      map_kpa: 210.5,
      ect_c: 88,
      iat_c: 31,
      battery_volts: 13.9,
      ignition_advance_deg: 12.5,
      injector_pulse_width_ms: 14.25,
      afr: 11.4,
      speed_kph: 112.5,
      gear: 3,
      status_flags: {
        check_engine_light: true,
        limp_mode: false,
        low_voltage: false,
        overheating: false,
        stale_sample: false,
        communication_fault: false,
      },
    },
  ];

  const xdl = serializeDatalogSessionToXdl({ metadata, frames });
  assert.ok(xdl.includes('<XDLFORMAT'));
  assert.ok(xdl.includes('&lt;3&gt; &amp; boost'));

  const parsed = parseDatalogSessionFromXdl(xdl);
  assert.strictEqual(parsed.metadata.session_id, 'ses-ts-xdl');
  assert.strictEqual(parsed.metadata.notes, 'Dyno run <3> & boost');
  assert.strictEqual(parsed.frames.length, 1);
  assert.strictEqual(parsed.frames[0].rpm, 4100);
  assert.strictEqual(parsed.frames[0].status_flags.check_engine_light, true);
  assert.throws(() => parseDatalogSessionFromXdl('<CSV>nope</CSV>'));
});
