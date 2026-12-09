import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';

import {
  allowsRequirement,
  buildClassificationEpochKey,
  classifyBlindTableLocal,
  isAcceptedClassification,
  isClassificationEpochCurrent,
  isConflictOrAmbiguousClassification,
  matchesMcuArch,
  prepareClassifierLocal,
  projectIdentityContextFromFingerprint,
  detectIdentityIsaContradiction,
  reconcileFingerprintWithIsa,
  expectedCpuArchesForFamily,
  validateClassifierDbLocal,
  validateSignatureSpec,
  validateWildcardSignature,
  type ClassifierIdentityState,
  type EcuFingerprintLike,
  type HardwareMcuArch,
  type IdentityVerificationLike,
  type MapClassifierDb,
  type McuArchVerificationState,
  type SignatureSpec,
  type SpecificityTier,
} from '../../lib/ruleMatchingContract.ts';
import {
  bridgeClassifyBlindTables,
  type BlindTable,
  type MapClassification,
} from '../../lib/workbenchBridge.ts';
import {
  blindTableToMapDef,
  isBlindEpochCurrent,
} from '../../components/modals/calibrationWorkbenchController.ts';

function makeSampleTable(overrides: Partial<BlindTable> = {}): BlindTable {
  return {
    address: 0x4000,
    rows: 16,
    cols: 16,
    cell_bits: 16,
    little_endian: true,
    major_stride_bits: 16,
    minor_stride_bits: 16,
    raw_min: 100,
    raw_max: 450,
    matrix: [
      [100, 200],
      [300, 450],
    ],
    x_axis: {
      address: 0x3e00,
      points: 16,
      is_16bit: true,
      little_endian: true,
      values: [1000, 2000, 3000, 8000],
    },
    y_axis: {
      address: 0x3f00,
      points: 16,
      is_16bit: true,
      little_endian: true,
      values: [10, 40, 70, 100],
    },
    suggested_scaling: {
      equation: 'X',
      unit: '',
      decimals: 0,
      rationale: 'raw',
    },
    label: '16x16 U16 Map (0x4000)',
    is_signed: false,
    is_float: false,
    is_curve: false,
    detector_source: 'window_v2',
    is_flat: false,
    ...overrides,
  };
}

test('validateClassifierDbLocal rejects duplicate IDs, empty any_of, weak signatures, and contradictions', () => {
  assert.notEqual(validateWildcardSignature('*32990*'), null);
  assert.notEqual(validateWildcardSignature('32*'), null);
  assert.notEqual(validateWildcardSignature('32990-**'), null);
  assert.equal(validateWildcardSignature('32990-48L*'), null);

  assert.notEqual(validateSignatureSpec({ mode: 'binary_pattern', pattern: '?? ??' }), null);
  assert.notEqual(validateSignatureSpec({ mode: 'binary_pattern', pattern: '48 ??' }), null);
  assert.equal(validateSignatureSpec({ mode: 'binary_pattern', pattern: '48 89 ?? 24' }), null);

  const invalidDb: MapClassifierDb = {
    schema_version: 1,
    groups: [
      {
        name: 'Custom Group',
        preconditions: [],
        rules: [
          {
            id: 'dup_rule',
            description: 'Valid-looking rule 1',
            condition_groups: [{ any_of: [{ kind: 'IsCurve', value: false }] }],
            proposal: {
              role_name: 'Fuel Base',
              category: 'Fuel',
              unit: 'ms',
              factor: 1,
              offset: 0,
              decimals: 2,
              priority: 200,
            },
          },
          {
            id: 'dup_rule',
            description: 'Duplicate rule ID',
            condition_groups: [{ any_of: [] }],
            proposal: {
              role_name: 'Ignition Base',
              category: 'Ignition',
              unit: 'deg',
              factor: 0.5,
              offset: 0,
              decimals: 1,
              priority: 200,
            },
          },
          {
            id: 'contradictory_tier',
            description: 'ExactVariant without ExactIdentity',
            specificity_tier: 'exact_variant',
            identity_requirement: 'structural_only',
            condition_groups: [
              { any_of: [{ kind: 'IsCurve', value: true }] },
              { any_of: [{ kind: 'IsCurve', value: false }] },
            ],
            proposal: {
              role_name: 'Bad Rule',
              category: 'Fuel',
              unit: 'ms',
              factor: 1,
              offset: 0,
              decimals: 1,
              priority: 210,
            },
          },
        ],
      },
    ],
  };

  const report = validateClassifierDbLocal(invalidDb);
  assert.equal(report.is_valid, false);
  assert.deepEqual(report.duplicate_rule_ids, ['dup_rule']);
  assert.ok(report.rejected_rule_ids.includes('dup_rule'));
  assert.ok(report.rejected_rule_ids.includes('contradictory_tier'));
  assert.ok(report.issues.length >= 2);
});

test('bridgeClassifyBlindTables fails closed before IPC on invalid custom rulepacks', async () => {
  await assert.rejects(
    () => bridgeClassifyBlindTables([makeSampleTable()], null, '{invalid json'),
    /Invalid map classifier rules JSON/
  );

  const dupJson = JSON.stringify({
    schema_version: 1,
    groups: [
      {
        name: 'Custom',
        preconditions: [],
        rules: [
          {
            id: 'r1',
            description: 'first',
            condition_groups: [{ any_of: [{ kind: 'IsCurve', value: false }] }],
            proposal: {
              role_name: 'Fuel',
              category: 'Fuel',
              unit: 'ms',
              factor: 1,
              offset: 0,
              decimals: 1,
              priority: 100,
            },
          },
          {
            id: 'r1',
            description: 'second',
            condition_groups: [{ any_of: [{ kind: 'IsCurve', value: false }] }],
            proposal: {
              role_name: 'Spark',
              category: 'Ignition',
              unit: 'deg',
              factor: 1,
              offset: 0,
              decimals: 1,
              priority: 100,
            },
          },
        ],
      },
    ],
  });

  await assert.rejects(
    () => bridgeClassifyBlindTables([makeSampleTable()], null, dupJson),
    /Invalid map classifier rulepack/
  );

  const validJson = JSON.stringify({
    schema_version: 1,
    groups: [
      {
        name: 'Custom',
        preconditions: [],
        rules: [
          {
            id: 'r_valid',
            description: 'valid',
            condition_groups: [{ any_of: [{ kind: 'IsCurve', value: false }] }],
            proposal: {
              role_name: 'Fuel Base',
              category: 'Fuel',
              unit: 'ms',
              factor: 1,
              offset: 0,
              decimals: 1,
              priority: 100,
            },
          },
        ],
      },
    ],
  });

  // In Node/browser without Tauri IPC, valid custom rules return null after passing validation
  const res = await bridgeClassifyBlindTables([makeSampleTable()], null, validJson);
  assert.equal(res, null);

  // Unsupported and missing schema_version must fail closed before IPC
  await assert.rejects(
    () => bridgeClassifyBlindTables([makeSampleTable()], null, JSON.stringify({ groups: [] })),
    /schema_version/
  );
  await assert.rejects(
    () =>
      bridgeClassifyBlindTables(
        [makeSampleTable()],
        null,
        JSON.stringify({ schema_version: 2, groups: [] })
      ),
    /schema_version/
  );
});

test('classifyBlindTableLocal mirrors all 6 signature modes, identity gates, conflict/ambiguity, and 6-tier precedence', () => {
  const romText = '   32990-48L20   DENSO RH850  ABC  ';
  const rom = new TextEncoder().encode(
    `${romText}\x00\x00\xa5\x5a\x77\x12`
  );
  const tbl = makeSampleTable();

  const ctxUnverified = projectIdentityContextFromFingerprint(
    {
      manufacturer: 'Suzuki / Denso',
      family: 'Suzuki Denso RH850',
      variant: '48L20',
      cal_ids: [],
      hw_numbers: [],
      sw_numbers: [],
      part_numbers: [],
      identity_status: 'confirmed',
    },
    'rh850',
    rom.length
  );
  assert.equal(ctxUnverified.identity_state, 'family_match_unverified');

  const ctxConfirmed = projectIdentityContextFromFingerprint(
    {
      manufacturer: 'Suzuki / Denso',
      family: 'Suzuki Denso RH850',
      variant: '32990-48L20',
      cal_ids: [],
      hw_numbers: [],
      sw_numbers: [],
      part_numbers: ['32990-48L20'],
      identity_status: 'confirmed',
    },
    'rh850',
    rom.length
  );
  assert.equal(ctxConfirmed.identity_state, 'confirmed');

  const ctxConflict = projectIdentityContextFromFingerprint(
    {
      manufacturer: 'Suzuki',
      family: 'Suzuki Denso RH850',
      cal_ids: [],
      hw_numbers: [],
      sw_numbers: [],
      part_numbers: ['32990-48L20'],
      identity_status: 'conflict',
      conflicts: ['Conflicting 32920 and 32990 markers'],
    },
    'rh850',
    rom.length
  );
  assert.equal(ctxConflict.identity_state, 'conflict');

  const db6Modes: MapClassifierDb = {
    schema_version: 1,
    groups: [
      {
        name: 'Fallback',
        preconditions: [],
        identity_requirement: 'structural_only',
        specificity_tier: 'generic_fallback',
        rules: [
          {
            id: 'fallback_high_prio',
            description: 'High numeric priority generic fallback',
            condition_groups: [{ any_of: [{ kind: 'IsCurve', value: false }] }],
            proposal: {
              role_name: 'Generic 2D Table',
              category: 'Generic',
              unit: 'raw',
              factor: 1,
              offset: 0,
              decimals: 0,
              priority: 999,
            },
          },
        ],
      },
      {
        name: 'RH850 Exact',
        preconditions: [
          { any_of: [{ kind: 'EcuFamily', value: ['Suzuki Denso RH850'] }] },
          { any_of: [{ kind: 'McuArch', value: ['rh850'] }] },
        ],
        rules: [
          {
            id: 'rh850_exact_variant_fuel',
            description: 'Confirmed exact variant TPS fuel',
            identity_requirement: 'exact_identity',
            specificity_tier: 'exact_ecu_identity',
            condition_groups: [
              { any_of: [{ kind: 'EcuVariant', value: ['32990-48L*'] }] },
              { any_of: [{ kind: 'Signature', value: { mode: 'exact_token', pattern: '32990-48L20' } }] },
              { any_of: [{ kind: 'Signature', value: { mode: 'anchored_prefix', pattern: '32990-' } }] },
              { any_of: [{ kind: 'Signature', value: { mode: 'anchored_suffix', pattern: '-48L20' } }] },
              { any_of: [{ kind: 'Signature', value: { mode: 'explicit_wildcard', pattern: '32990-48L??' } }] },
              { any_of: [{ kind: 'Signature', value: { mode: 'binary_pattern', pattern: 'A5 5A ?? 12' } }] },
              {
                any_of: [
                  {
                    kind: 'Signature',
                    value: {
                      mode: 'contextual',
                      primary_mode: 'exact_token',
                      pattern: '32990-48L20',
                      context_window_bytes: 32,
                      context_patterns: [{ mode: 'exact_token', pattern: 'RH850' }],
                    },
                  },
                ],
              },
            ],
            proposal: {
              role_name: 'Fuel Main (TPS)',
              category: 'Fuel',
              unit: 'ms',
              factor: 0.01,
              offset: 0,
              decimals: 2,
              priority: 120,
            },
          },
        ],
      },
    ],
  };

  // ExactEcuIdentity beats GenericFallback even though fallback priority is 999 > 120
  const matched = classifyBlindTableLocal(tbl, rom, db6Modes, ctxConfirmed);
  assert.equal(matched?.status, 'matched');
  assert.equal(matched?.is_proposal, true);
  assert.equal(matched?.rule_id, 'rh850_exact_variant_fuel');
  assert.equal(matched?.specificity_tier, 'exact_ecu_identity');

  // Unverified identity blocks exact_identity rule and leaves fallback only
  const unverifiedRes = classifyBlindTableLocal(tbl, rom, db6Modes, ctxUnverified);
  assert.equal(unverifiedRes?.rule_id, 'fallback_high_prio');

  // Identity conflict never hides behind fallback
  const conflictRes = classifyBlindTableLocal(tbl, rom, db6Modes, ctxConflict);
  assert.equal(conflictRes?.status, 'conflict');
  assert.equal(conflictRes?.is_proposal, false);
  assert.equal(isAcceptedClassification(conflictRes), false);
  assert.equal(isConflictOrAmbiguousClassification(conflictRes), true);

  // Ambiguous tie between differing roles
  const ambigDb: MapClassifierDb = {
    schema_version: 1,
    groups: [
      {
        name: 'Ties',
        preconditions: [],
        rules: [
          {
            id: 'tie_tps',
            description: 'TPS',
            condition_groups: [{ any_of: [{ kind: 'IsCurve', value: false }] }],
            proposal: {
              role_name: 'Fuel TPS',
              category: 'Fuel',
              unit: 'ms',
              factor: 1,
              offset: 0,
              decimals: 1,
              priority: 180,
            },
          },
          {
            id: 'tie_iap',
            description: 'IAP',
            condition_groups: [{ any_of: [{ kind: 'IsCurve', value: false }] }],
            proposal: {
              role_name: 'Fuel IAP',
              category: 'Load',
              unit: 'ms',
              factor: 1,
              offset: 0,
              decimals: 1,
              priority: 180,
            },
          },
        ],
      },
    ],
  };
  const ambigDec = prepareClassifierLocal(rom, ambigDb).classifyDetailed(tbl);
  assert.equal(ambigDec.outcome, 'ambiguous');
  assert.equal(ambigDec.data.status, 'ambiguous');
  assert.equal(ambigDec.data.is_proposal, false);
  assert.deepEqual(ambigDec.data.competing_rule_ids, ['tie_iap', 'tie_tps']);
});

test('blindTableToMapDef refuses to promote conflict/ambiguous classifications and epoch helper catches drift', () => {
  const table = makeSampleTable();
  const conflictCls: MapClassification = {
    rule_id: 'ecu_identity_conflict',
    group_name: 'Identity Conflict Gate',
    role_name: 'Conflicting ECU Identity',
    category: 'Identity Conflict',
    unit: 'BAD',
    equation: 'X * 99',
    factor: 99,
    offset: 0,
    decimals: 0,
    min_region: 'TopLeft',
    max_region: 'BottomRight',
    is_proposal: false,
    rationale: 'Conflicting signatures',
    status: 'conflict',
    conflicts: ['Honda vs Suzuki conflict'],
    competing_rule_ids: ['a', 'b'],
  };

  const ambiguousCls: MapClassification = {
    ...conflictCls,
    rule_id: 'ambiguous_rule_tie',
    role_name: 'Ambiguous Classification',
    category: 'Ambiguous Match',
    status: 'ambiguous',
  };

  const defFromConflict = blindTableToMapDef({ table, classification: conflictCls }, 0);
  assert.equal(defFromConflict.name, '16x16 U16 Map (0x004000)');
  assert.equal(defFromConflict.category, 'Auto-Detected / Unclassified / 2D Tables');
  assert.equal(defFromConflict.scaling.equation, 'X');
  assert.equal(defFromConflict.scaling.unit, '');

  const defFromAmbig = blindTableToMapDef({ table, classification: ambiguousCls }, 0);
  assert.equal(defFromAmbig.name, '16x16 U16 Map (0x004000)');
  assert.equal(defFromAmbig.scaling.equation, 'X');

  const epochA = { activeDocId: 'rom-1', romRevision: 3, effectiveRomSize: 2048, hasRom: true };
  assert.equal(isBlindEpochCurrent(epochA, { ...epochA }), true);
  assert.equal(isClassificationEpochCurrent(epochA, { ...epochA, romRevision: 4 }), false);
  assert.equal(isClassificationEpochCurrent(epochA, { ...epochA, activeDocId: 'rom-2' }), false);
  assert.equal(isClassificationEpochCurrent(epochA, { ...epochA, effectiveRomSize: 4096 }), false);
  assert.equal(isClassificationEpochCurrent(epochA, { ...epochA, hasRom: false }), false);
  assert.notEqual(
    buildClassificationEpochKey(epochA),
    buildClassificationEpochKey({ ...epochA, romRevision: 4 })
  );
});

test('MCU architecture verification contains false positives and never upgrades unknown identity', () => {
  const unverified = projectIdentityContextFromFingerprint(null, 'tri_core', 0x4_0000, null);
  assert.equal(unverified.mcu_arch, 'tri_core');
  assert.equal(unverified.mcu_arch_verified, 'unverified_raw');
  assert.equal(unverified.identity_state, 'unknown');
  assert.notEqual(allowsRequirement(unverified, 'family_level'), null);
  assert.notEqual(allowsRequirement(unverified, 'exact_identity'), null);
  assert.equal(matchesMcuArch(unverified, ['tri_core']), true);

  const contradicted = projectIdentityContextFromFingerprint(
    {
      manufacturer: 'Keihin',
      family: 'Honda PGM-FI / Keihin',
      variant: '256 KiB',
      cal_ids: ['K61A601'],
      hw_numbers: [],
      sw_numbers: [],
      part_numbers: [],
      identity_status: 'confirmed',
    },
    'tri_core',
    0x4_0000,
    null
  );
  assert.equal(contradicted.mcu_arch, 'tri_core');
  assert.equal(contradicted.mcu_arch_verified, 'contradicts_family');
  assert.equal(contradicted.identity_state, 'confirmed');
  assert.equal(matchesMcuArch(contradicted, ['tri_core']), false);

  const verified = projectIdentityContextFromFingerprint(
    {
      manufacturer: 'Bosch',
      family: 'Bosch EDC17',
      variant: '2048 KiB TriCore',
      cal_ids: [],
      hw_numbers: ['0281016000'],
      sw_numbers: [],
      part_numbers: [],
      identity_status: 'confirmed',
    },
    'tri_core',
    0x20_0000,
    null
  );
  assert.equal(verified.mcu_arch_verified, 'independently_corroborated');
  assert.equal(matchesMcuArch(verified, ['tri_core']), true);

  const rh850Fp = {
    manufacturer: 'Denso',
    family: 'Suzuki Denso RH850',
    variant: '2048 KiB',
    cal_ids: [],
    hw_numbers: [],
    sw_numbers: [],
    part_numbers: ['32990-48L20'],
    identity_status: 'confirmed' as const,
  };
  const derivedRh850 = projectIdentityContextFromFingerprint(rh850Fp, 'rh850', 0x20_0000, null);
  assert.equal(derivedRh850.mcu_arch_verified, 'derived_from_same_signal');
  assert.equal(matchesMcuArch(derivedRh850, ['rh850']), true);
});

interface SharedParityFixture {
  schema_version: number;
  wildcard_vectors: { pattern: string; expected_valid: boolean }[];
  signature_vectors: { spec: SignatureSpec; expected_valid: boolean }[];
  validation_vectors: {
    name: string;
    db: MapClassifierDb;
    expected: {
      is_valid: boolean;
      duplicate_rule_ids: string[];
      rejected_rule_ids: string[];
      issue_count: number;
    };
  }[];
  evaluation_vectors: {
    name: string;
    rom_hex: string | null;
    fingerprint: EcuFingerprintLike | null;
    mcu_arch: HardwareMcuArch;
    rom_len: number | null;
    identity_verification: IdentityVerificationLike | null;
    db: MapClassifierDb;
    table: BlindTable;
    expected: {
      identity_state: ClassifierIdentityState;
      mcu_arch_verified: McuArchVerificationState;
      validation_is_valid: boolean;
      outcome: 'matched' | 'conflict' | 'ambiguous' | 'unmatched';
      rule_id?: string;
      specificity_tier?: SpecificityTier;
      is_proposal?: boolean;
      is_accepted?: boolean;
      conflicts?: string[];
      competing_rule_ids?: string[];
      rationale?: string;
      blocked_reasons?: string[];
    };
  }[];
}

function decodeHexBytes(hex: string): Uint8Array {
  assert.equal(hex.length % 2, 0);
  const out = new Uint8Array(hex.length / 2);
  for (let i = 0; i < out.length; i++) {
    out[i] = Number.parseInt(hex.slice(i * 2, i * 2 + 2), 16);
  }
  return out;
}

test('TypeScript passes all shared Phase 1D.2 Rust/TS golden parity vectors', () => {
  const fixturePath = new URL('../../../tests/fixtures/phase1d2_parity_vectors.json', import.meta.url);
  const fixture = JSON.parse(fs.readFileSync(fixturePath, 'utf8')) as SharedParityFixture;
  assert.equal(fixture.schema_version, 1);

  for (let i = 0; i < fixture.wildcard_vectors.length; i++) {
    const wv = fixture.wildcard_vectors[i];
    assert.equal(
      validateWildcardSignature(wv.pattern) === null,
      wv.expected_valid,
      `wildcard[${i}] ${wv.pattern}`
    );
  }

  for (let i = 0; i < fixture.signature_vectors.length; i++) {
    const sv = fixture.signature_vectors[i];
    assert.equal(
      validateSignatureSpec(sv.spec) === null,
      sv.expected_valid,
      `signature[${i}] ${sv.spec.pattern}`
    );
  }

  for (const vv of fixture.validation_vectors) {
    const rep = validateClassifierDbLocal(vv.db);
    assert.equal(rep.is_valid, vv.expected.is_valid, `validation '${vv.name}' is_valid`);
    assert.deepEqual(
      rep.duplicate_rule_ids,
      vv.expected.duplicate_rule_ids,
      `validation '${vv.name}' duplicates`
    );
    assert.deepEqual(
      rep.rejected_rule_ids,
      vv.expected.rejected_rule_ids,
      `validation '${vv.name}' rejected`
    );
    assert.equal(rep.issues.length, vv.expected.issue_count, `validation '${vv.name}' issue_count`);
  }

  const missingSchemaDb = { groups: [] } as unknown as MapClassifierDb;
  const missingSchemaRep = validateClassifierDbLocal(missingSchemaDb);
  assert.equal(missingSchemaRep.is_valid, false);
  assert.ok(missingSchemaRep.issues.some((iss) => /schema_version/i.test(iss.message)));

  for (const ev of fixture.evaluation_vectors) {
    const rom = ev.rom_hex ? decodeHexBytes(ev.rom_hex) : null;
    const ctx = projectIdentityContextFromFingerprint(
      ev.fingerprint,
      ev.mcu_arch,
      ev.rom_len ?? (rom ? rom.length : null),
      ev.identity_verification
    );
    assert.equal(ctx.identity_state, ev.expected.identity_state, `eval '${ev.name}' identity_state`);
    assert.equal(
      ctx.mcu_arch_verified,
      ev.expected.mcu_arch_verified,
      `eval '${ev.name}' mcu_arch_verified`
    );

    const prep = prepareClassifierLocal(rom, ev.db, ctx);
    assert.equal(
      prep.validation.is_valid,
      ev.expected.validation_is_valid,
      `eval '${ev.name}' validation_is_valid`
    );

    const dec = prep.classifyDetailed(ev.table);
    assert.equal(dec.outcome, ev.expected.outcome, `eval '${ev.name}' outcome`);
    if (dec.outcome === 'unmatched') {
      if (ev.expected.blocked_reasons !== undefined) {
        assert.deepEqual(
          dec.data.blocked_reasons,
          ev.expected.blocked_reasons,
          `eval '${ev.name}' blocked_reasons`
        );
      }
    } else {
      if (ev.expected.rule_id !== undefined) {
        assert.equal(dec.data.rule_id, ev.expected.rule_id, `eval '${ev.name}' rule_id`);
      }
      if (ev.expected.specificity_tier !== undefined) {
        assert.equal(
          dec.data.specificity_tier,
          ev.expected.specificity_tier,
          `eval '${ev.name}' specificity_tier`
        );
      }
      if (ev.expected.is_proposal !== undefined) {
        assert.equal(dec.data.is_proposal, ev.expected.is_proposal, `eval '${ev.name}' is_proposal`);
      }
      if (ev.expected.is_accepted !== undefined) {
        assert.equal(
          isAcceptedClassification(dec.data),
          ev.expected.is_accepted,
          `eval '${ev.name}' is_accepted`
        );
      }
      if (ev.expected.conflicts !== undefined) {
        assert.deepEqual(dec.data.conflicts, ev.expected.conflicts, `eval '${ev.name}' conflicts`);
      }
      if (ev.expected.competing_rule_ids !== undefined) {
        assert.deepEqual(
          dec.data.competing_rule_ids,
          ev.expected.competing_rule_ids,
          `eval '${ev.name}' competing_rule_ids`
        );
      }
      if (ev.expected.rationale !== undefined) {
        assert.equal(dec.data.rationale, ev.expected.rationale, `eval '${ev.name}' rationale`);
      }
    }
  }
});

test('Phase 2A expectedMcuArchesForFamily parity matches Rust across keihin, mevd17, mss54, and GM P01/P59', () => {
  const cases: Array<[string, HardwareMcuArch, McuArchVerificationState]> = [
    ['Honda Keihin PGM-FI', 'super_h', 'independently_corroborated'],
    ['Honda Keihin PGM-FI', 'tri_core', 'contradicts_family'],
    ['BMW MEVD17', 'tri_core', 'independently_corroborated'],
    ['BMW MEVD17', 'c166', 'contradicts_family'],
    ['BMW MSS54', 'm68k', 'independently_corroborated'],
    ['BMW MSS54', 'c166', 'contradicts_family'],
    ['GM P01 / LS1B', 'm68k', 'independently_corroborated'],
    ['GM P59', 'm68k', 'independently_corroborated'],
  ];
  for (const [family, mcuArch, expected] of cases) {
    const fp: EcuFingerprintLike = {
      manufacturer: 'Test',
      family,
      cal_ids: [],
      hw_numbers: [],
      sw_numbers: [],
      part_numbers: [],
      identity_status: 'confirmed',
      conflicts: [],
    };
    const ctx = projectIdentityContextFromFingerprint(fp, mcuArch, 0x80000);
    assert.equal(ctx.mcu_arch_verified, expected, `${family} vs ${mcuArch}`);
  }
});

test('Wave 1 TS identity reconciliation catches MG1CS002 ME9 and GM PowerPC Denso SuperH contradictions', () => {
  const mg1Raw: EcuFingerprintLike = {
    manufacturer: 'Bosch',
    family: 'EDC16 / MED9 / ME9',
    variant: 'MPC55x',
    cal_ids: [],
    hw_numbers: ['0261S19000'],
    sw_numbers: ['10SW002412'],
    part_numbers: [],
    confidence: 0.9,
    identity_status: 'confirmed',
    conflicts: [],
  };
  const mg1Rec = reconcileFingerprintWithIsa(
    mg1Raw,
    'tri_core',
    { arch: 'tricore', confidence_pairs: 240 },
    8 * 1024 * 1024
  );
  assert.equal(mg1Rec.identity_status, 'conflict');
  assert.ok((mg1Rec.conflicts?.length ?? 0) > 0);
  assert.ok((mg1Rec.confidence ?? 1) <= 0.35);

  const mg1Ctx = projectIdentityContextFromFingerprint(
    mg1Raw,
    'tri_core',
    8 * 1024 * 1024,
    null,
    { arch: 'tricore', confidence_pairs: 240 }
  );
  assert.equal(mg1Ctx.identity_state, 'conflict');
  assert.equal(mg1Ctx.mcu_arch_verified, 'contradicts_family');

  const gmE92Raw: EcuFingerprintLike = {
    manufacturer: 'Denso',
    family: 'Denso SuperH SH705x/SH725xx',
    variant: '4096 KiB',
    cal_ids: [],
    hw_numbers: [],
    sw_numbers: [],
    part_numbers: [],
    confidence: 0.91,
    identity_status: 'confirmed',
    conflicts: [],
  };
  assert.ok(
    detectIdentityIsaContradiction(
      gmE92Raw,
      'unknown',
      { arch: 'power_pc_vle', confidence_pairs: 320 },
      4 * 1024 * 1024
    )
  );
  const gmCtx = projectIdentityContextFromFingerprint(
    gmE92Raw,
    'unknown',
    4 * 1024 * 1024,
    null,
    { arch: 'power_pc_vle', confidence_pairs: 320 }
  );
  assert.equal(gmCtx.identity_state, 'conflict');
  assert.equal(gmCtx.mcu_arch_verified, 'contradicts_family');
  assert.ok(expectedCpuArchesForFamily('GM E92A')?.includes('power_pc_vle'));
});
