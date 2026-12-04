import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import {
  ECU_CAPABILITY_DOMAINS,
  buildFallbackEcuCapabilityMatrix,
  summariseProfileCapabilities,
} from '../../../lib/bridge/ecuCapabilitiesBridge.ts';

describe('ecuCapabilitiesBridge', () => {
  it('declares all 12 compatibility domains and never fakes hardware flash support', () => {
    const matrix = buildFallbackEcuCapabilityMatrix();
    assert.equal(matrix.domain_keys.length, 12);
    assert.equal(ECU_CAPABILITY_DOMAINS.length, 12);
    assert.ok(matrix.profiles.length >= 10);

    for (const profile of matrix.profiles) {
      assert.equal(profile.domains.length, 12, `profile ${profile.family} missing domains`);
      const flashDom = profile.domains.find((d) => d.domain === 'flash_read_write');
      assert.ok(flashDom, `profile ${profile.family} missing flash_read_write`);
      assert.ok(
        flashDom.state === 'blocked_hardware_unavailable' ||
          flashDom.state === 'simulated_only' ||
          flashDom.state === 'unsupported',
        `profile ${profile.family} illegally claims ${flashDom.state} for live flashing`
      );
      const summary = summariseProfileCapabilities(profile);
      assert.equal(
        summary.offlineReady +
          summary.partial +
          summary.simulatedOnly +
          summary.blocked +
          summary.unsupported,
        12
      );
    }

    const edc16 = matrix.profiles.find((p) => p.family.includes('EDC16'));
    assert.ok(edc16);
    assert.ok(edc16.platforms.includes('BMW EDC16C31/35'));
    assert.equal(edc16.domains[0].summary, 'EDC16/MED9 marker + MPC5xx ROM size classification');

    const edc17 = matrix.profiles.find((p) => p.family.includes('EDC17'));
    assert.ok(edc17);
    assert.equal(edc17.domains[0].summary, 'TC17xx signature + flash block layout fingerprint');
    assert.equal(
      edc17.domains[6].summary,
      'CRC-32C & TriCore TPROT block specs (some variants flasher-signed)'
    );

    const siemens = matrix.profiles.find((p) => p.manufacturer === 'Siemens / Continental');
    assert.ok(siemens?.platforms.includes('Opel Simtec56'));

    const legacy = matrix.profiles.find((p) => p.manufacturer === 'Legacy & Embedded MCU');
    assert.ok(legacy);
    assert.equal(
      legacy.domains[10].summary,
      'Ostrich 2.0 protocol codec implemented; socket/USB unverified offline'
    );
  });
});
