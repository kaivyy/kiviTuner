import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import {
  ECU_CAPABILITY_DOMAINS,
  buildFallbackEcuCapabilityMatrix,
  summariseProfileCapabilities,
} from './ecuCapabilitiesBridge.ts';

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
  });
});
