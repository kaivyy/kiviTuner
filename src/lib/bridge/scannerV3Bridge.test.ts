import assert from 'node:assert/strict';
import test from 'node:test';
import {
  blindExportToDownloadSpec,
  bridgeBlindV3ScanWorkspaceStream,
  bridgeClearCustomBlindRules,
  bridgeExportBlindV3Definition,
  bridgeGetBlindRulepackSummary,
  bridgeLoadBlindV3IntoWorkspace,
  bridgeTrainBlindRulesFromDefs,
  recommendedBlindV3MaxTables,
  type BlindAutoWorkspaceReport,
} from './scannerV3Bridge.ts';

const sampleReport = (): BlindAutoWorkspaceReport => ({
  rom_revision: 1,
  is_stale: false,
  core: {
    priors: {
      fingerprint: {
        manufacturer: 'Denso',
        family: 'Suzuki Denso RH850',
        variant: '2048 KiB',
        cal_ids: [],
        hw_numbers: [],
        sw_numbers: [],
        part_numbers: ['32990-48L00'],
        confidence: 0.95,
        evidence: ['32990-48L00'],
      },
      arch: 'Rh850V850',
      inferred_flash_base: 0,
      code_xref_count: 120,
      is_bike: true,
      prefer_little_endian: true,
      preferred_include_8bit: true,
      preferred_include_32bit: true,
      preferred_shapes: [],
    },
    tables: [],
    classified_count: 0,
    limiters: [],
    dtc_tables: [],
    rulepack: {
      total_groups: 2,
      total_rules: 42,
      bundled_v3_rules: 30,
      custom_rules: 0,
      starter_rules: 12,
      group_names: ['Distilled ECU Rulepack V3', 'Builtin Generic ECU Heuristics'],
    },
  },
  checksum_summary: {
    oem_reports: [],
    sweep_matches: [],
    rsa_tprot_warning: false,
    tprot_zones: [],
    status_label: 'No Verified OEM Checksum Match',
  },
});

test('Blind V3 bridge calls resolve cleanly to null outside desktop backend', async () => {
  const events: string[] = [];
  assert.equal(
    await bridgeBlindV3ScanWorkspaceStream({}, (ev) => events.push(ev.stage)),
    null
  );
  assert.equal(events.length, 0);
  assert.equal(await bridgeExportBlindV3Definition(sampleReport(), 'xdf'), null);
  assert.equal(await bridgeLoadBlindV3IntoWorkspace(sampleReport(), true), null);
  assert.equal(await bridgeTrainBlindRulesFromDefs([], true), null);
  assert.equal(await bridgeGetBlindRulepackSummary(), null);
  assert.equal(await bridgeClearCustomBlindRules(), null);
});

test('blindExportToDownloadSpec builds text XDF and binary OLS payloads', () => {
  const xdfSpec = blindExportToDownloadSpec({
    format: 'xdf',
    filename_hint: 'test.xdf',
    text_payload: '<XDFFORMAT />',
    bytes: null,
  });
  assert.ok(xdfSpec);
  assert.equal(xdfSpec.kind, 'text');
  assert.equal(xdfSpec.mime, 'application/xml');

  const olsSpec = blindExportToDownloadSpec({
    format: 'ols',
    filename_hint: 'test.ols',
    text_payload: null,
    bytes: [0x0b, 0x00, 0x00, 0x00],
  });
  assert.ok(olsSpec);
  assert.equal(olsSpec.kind, 'binary');
  assert.deepEqual(Array.from(olsSpec.bytes), [0x0b, 0x00, 0x00, 0x00]);
});

test('recommendedBlindV3MaxTables scales cap for larger modern automotive ROMs', () => {
  assert.equal(recommendedBlindV3MaxTables(512 * 1024, 'balanced'), 250);
  assert.equal(recommendedBlindV3MaxTables(2 * 1024 * 1024, 'balanced'), 600);
  assert.equal(recommendedBlindV3MaxTables(4 * 1024 * 1024, 'balanced'), 1200);
  assert.equal(recommendedBlindV3MaxTables(8 * 1024 * 1024, 'balanced'), 2000);
  assert.equal(recommendedBlindV3MaxTables(8 * 1024 * 1024, 'aggressive'), 3500);
});
