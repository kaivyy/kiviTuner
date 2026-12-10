/**
 * Offline local rule matching engine and multi-candidate conflict/precedence resolver
 * used to cross-verify strict parity against Rust `kivi-scanner`.
 */

import type { BlindTable, MapClassification } from '../workbenchBridge.ts';
import {
  type AxisDirectionKind,
  type ClassifierIdentityContext,
  type ConditionGroup,
  type ExtremaRegion,
  type MapClassifierDb,
  type MapCondition,
  type MapRule,
  type PreparedLocalClassifier,
  type RomAsciiToken,
  type RomPrintableRun,
  type RuleGroup,
  type SpecificityTier,
  type ClassificationDecision,
} from './classifierSchema.ts';
import {
  allowsRequirement,
  buildIdentityConflictClassification,
  matchesEcuFamily,
  matchesEcuVariant,
  matchesMcuArch,
  projectIdentityContextFromFingerprint,
} from './identityVerification.ts';
import {
  computeGroupRequirement,
  computeRuleRequirement,
  computeRuleSpecificityTier,
  intersectOptionalSets,
  maxTier,
  validateClassifierDbLocal,
} from './rulepackValidation.ts';
import {
  evalLegacyAsciiStrict,
  evalLegacyPatternStrict,
  evalSignatureSpec,
  extractRomAsciiIndex,
} from './signatureMatcher.ts';

const EXTREMA_REGIONS: ExtremaRegion[] = [
  'TopLeft',
  'TopEdge',
  'TopRight',
  'LeftEdge',
  'Inner',
  'RightEdge',
  'BottomLeft',
  'BottomEdge',
  'BottomRight',
];

export function checkAxisDirection(values: number[], direction: AxisDirectionKind): boolean {
  if (!Array.isArray(values) || values.length < 2 || values.some((v) => !Number.isFinite(v))) {
    return false;
  }
  const first = values[0];
  const last = values[values.length - 1];
  if (direction === 'ascending') {
    for (let i = 0; i + 1 < values.length; i++) {
      if (values[i + 1] < values[i]) return false;
    }
    return last - first > 1e-6;
  }
  for (let i = 0; i + 1 < values.length; i++) {
    if (values[i + 1] > values[i]) return false;
  }
  return first - last > 1e-6;
}

function axisBucket(idx: number, len: number): number {
  if (len <= 1) return 1;
  if (idx === 0) return 0;
  if (idx + 1 === len) return 2;
  return 1;
}

export function classifyExtremaRegions(matrix: number[][]): [ExtremaRegion, ExtremaRegion] {
  const rows = matrix.length;
  const cols = matrix[0]?.length ?? 0;
  if (rows === 0 || cols === 0) return ['Inner', 'Inner'];

  let minV = Number.POSITIVE_INFINITY;
  let maxV = Number.NEGATIVE_INFINITY;
  let minPos: [number, number] = [0, 0];
  let maxPos: [number, number] = [0, 0];

  for (let r = 0; r < rows; r++) {
    const row = matrix[r];
    for (let c = 0; c < row.length; c++) {
      const val = row[c];
      if (!Number.isFinite(val)) continue;
      if (val < minV) {
        minV = val;
        minPos = [r, c];
      }
      if (val > maxV) {
        maxV = val;
        maxPos = [r, c];
      }
    }
  }

  const minRegion =
    EXTREMA_REGIONS[axisBucket(minPos[0], rows) * 3 + axisBucket(minPos[1], cols)] ?? 'Inner';
  const maxRegion =
    EXTREMA_REGIONS[axisBucket(maxPos[0], rows) * 3 + axisBucket(maxPos[1], cols)] ?? 'Inner';
  return [minRegion, maxRegion];
}

function checkBound(val: number, lo?: number | null, hi?: number | null): boolean {
  return (lo == null || val >= lo) && (hi == null || val <= hi);
}

interface RomEvalCache {
  rom: Uint8Array | null;
  tokens: RomAsciiToken[];
  runs: RomPrintableRun[];
}

function evaluateCondition(
  cond: MapCondition,
  table: BlindTable,
  romCache: RomEvalCache,
  ctx: ClassifierIdentityContext,
  minReg: ExtremaRegion,
  maxReg: ExtremaRegion
): boolean {
  switch (cond.kind) {
    case 'Dimensions':
      return (
        checkBound(table.rows, cond.value.min_rows, cond.value.max_rows) &&
        checkBound(table.cols, cond.value.min_cols, cond.value.max_cols)
      );
    case 'CellBits':
      return cond.value.includes(table.cell_bits);
    case 'RawRange':
      return (
        checkBound(table.raw_min, cond.value.min_lo, cond.value.min_hi) &&
        checkBound(table.raw_max, cond.value.max_lo, cond.value.max_hi)
      );
    case 'AxisBounds': {
      const ax = cond.value.axis === 'X' ? table.x_axis : table.y_axis;
      if (!ax || ax.values.length === 0) return false;
      const first = ax.values[0];
      const last = ax.values[ax.values.length - 1];
      return (
        checkBound(first, cond.value.first_min, cond.value.first_max) &&
        checkBound(last, cond.value.last_min, cond.value.last_max)
      );
    }
    case 'MaxPositionMask':
      return Boolean(cond.value[EXTREMA_REGIONS.indexOf(maxReg)]);
    case 'MinPositionMask':
      return Boolean(cond.value[EXTREMA_REGIONS.indexOf(minReg)]);
    case 'RomPatternPresent':
      return romCache.rom ? evalLegacyPatternStrict(romCache.rom, cond.value) : false;
    case 'RomAsciiContains':
      return romCache.rom
        ? evalLegacyAsciiStrict(romCache.rom, romCache.tokens, cond.value)
        : false;
    case 'Signature':
      return romCache.rom
        ? evalSignatureSpec(romCache.rom, romCache.tokens, romCache.runs, cond.value)
        : false;
    case 'EcuFamily':
      return matchesEcuFamily(ctx, cond.value);
    case 'EcuVariant':
      return matchesEcuVariant(ctx, cond.value);
    case 'McuArch':
      return matchesMcuArch(ctx, cond.value);
    case 'RomSize': {
      const len = ctx.rom_len ?? romCache.rom?.length ?? null;
      if (len == null) return false;
      const exact = cond.value.exact_bytes ?? [];
      return (
        checkBound(len, cond.value.min_bytes, cond.value.max_bytes) &&
        (exact.length === 0 || exact.includes(len))
      );
    }
    case 'AddressRange': {
      const { min_addr, max_addr } = cond.value;
      if (min_addr != null && max_addr != null && min_addr > max_addr) return false;
      const span = Math.max(1, table.rows) * Math.max(1, table.cols) * Math.max(1, Math.floor(table.cell_bits / 8));
      const endAddr = table.address + Math.max(0, span - 1);
      return (min_addr == null || table.address >= min_addr) && (max_addr == null || endAddr <= max_addr);
    }
    case 'Endianness':
      return table.little_endian === cond.value.little_endian;
    case 'Signedness':
      return Boolean(table.is_signed) === cond.value.is_signed;
    case 'FloatData':
      return Boolean(table.is_float) === cond.value.is_float;
    case 'AxisDirection': {
      const ax = cond.value.axis === 'X' ? table.x_axis : table.y_axis;
      return Boolean(ax && checkAxisDirection(ax.values, cond.value.direction));
    }
    case 'IsCurve': {
      const isCurve = table.rows <= 1 && table.cols >= 2;
      return isCurve === cond.value;
    }
    case 'Not':
      return !evaluateCondition(cond.value, table, romCache, ctx, minReg, maxReg);
  }
}

function evaluateGroups(
  groups: ConditionGroup[],
  table: BlindTable,
  romCache: RomEvalCache,
  ctx: ClassifierIdentityContext,
  minReg: ExtremaRegion,
  maxReg: ExtremaRegion
): boolean {
  return groups.every(
    (g) =>
      g.any_of.length > 0 &&
      g.any_of.some((c) => evaluateCondition(c, table, romCache, ctx, minReg, maxReg))
  );
}

function evaluateAnyExclusion(
  exclusions: ConditionGroup[],
  table: BlindTable,
  romCache: RomEvalCache,
  ctx: ClassifierIdentityContext,
  minReg: ExtremaRegion,
  maxReg: ExtremaRegion
): boolean {
  return exclusions.some(
    (g) =>
      g.any_of.length > 0 &&
      g.any_of.some((c) => evaluateCondition(c, table, romCache, ctx, minReg, maxReg))
  );
}

interface MatchedCandidate {
  group_name: string;
  group: RuleGroup;
  rule: MapRule;
  tier: SpecificityTier;
  supporting_hits: number;
}

function detectCrossCandidateDomainConflicts(candidates: MatchedCandidate[]): string[] {
  const conflicts: string[] = [];
  let famIntersection: Set<string> | null = null;
  let archIntersection: Set<string> | null = null;
  let minRom = 0;
  let maxRom = Number.MAX_SAFE_INTEGER;
  let exactRom: Set<number> | null = null;

  for (const cand of candidates) {
    const combined = [...(cand.group.preconditions ?? []), ...(cand.rule.condition_groups ?? [])];
    for (const cg of combined) {
      if (cg.any_of.length !== 1) continue;
      const cond = cg.any_of[0];
      if (cond.kind === 'EcuFamily') {
        const cur = new Set(cond.value.map((s) => s.trim().toLowerCase()));
        famIntersection = intersectOptionalSets(famIntersection, cur);
      } else if (cond.kind === 'McuArch') {
        const cur = new Set<string>(cond.value);
        archIntersection = intersectOptionalSets(archIntersection, cur);
      } else if (cond.kind === 'RomSize') {
        minRom = Math.max(minRom, cond.value.min_bytes ?? 0);
        maxRom = Math.min(maxRom, cond.value.max_bytes ?? Number.MAX_SAFE_INTEGER);
        const ex = cond.value.exact_bytes ?? [];
        if (ex.length > 0) {
          exactRom = intersectOptionalSets(exactRom, new Set(ex));
        }
      }
    }
  }

  if (famIntersection !== null && famIntersection.size === 0) {
    conflicts.push('Contradictory ECU family requirements across matched rules');
  }
  if (archIntersection !== null && archIntersection.size === 0) {
    conflicts.push('Contradictory MCU architecture requirements across matched rules');
  }
  if (
    minRom > maxRom ||
    (exactRom !== null && exactRom.size === 0) ||
    (exactRom !== null && ![...exactRom].some((v) => v >= minRom && v <= maxRom))
  ) {
    conflicts.push('Contradictory ROM size constraints across matched rules');
  }
  return conflicts;
}

function formatProposalEquationStrict(factor: number, offset: number): string {
  if (Math.abs(factor - 1.0) < 1e-12 && Math.abs(offset) < 1e-12) return 'X';
  if (Math.abs(offset) < 1e-12) return `X * ${factor}`;
  if (offset > 0) return `X * ${factor} + ${offset}`;
  return `X * ${factor} - ${-offset}`;
}

function resolveMatchedCandidates(
  candidates: MatchedCandidate[],
  minRegion: ExtremaRegion,
  maxRegion: ExtremaRegion
): ClassificationDecision {
  const allIds = [...new Set(candidates.map((c) => c.rule.id))].sort();

  const domainConflicts = detectCrossCandidateDomainConflicts(candidates);
  if (domainConflicts.length > 0) {
    let highestTier: SpecificityTier = 'generic_fallback';
    for (const c of candidates) highestTier = maxTier(highestTier, c.tier);
    return {
      outcome: 'conflict',
      data: {
        rule_id: 'rule_domain_conflict',
        group_name: 'Conflict Detection',
        role_name: 'Conflicting Classification Rules',
        category: 'Classification Conflict',
        unit: '',
        equation: 'X',
        factor: 1.0,
        offset: 0.0,
        decimals: 0,
        min_region: minRegion,
        max_region: maxRegion,
        is_proposal: false,
        rationale: `Contradictory rule domains matched (${allIds.join(', ')}): ${domainConflicts.join('; ')}`,
        status: 'conflict',
        specificity_tier: highestTier,
        conflicts: domainConflicts,
        competing_rule_ids: allIds,
      },
    };
  }

  let topTier: SpecificityTier = 'generic_fallback';
  for (const c of candidates) topTier = maxTier(topTier, c.tier);
  const tierCands = candidates.filter((c) => c.tier === topTier);

  const tierIdSet = new Set(tierCands.map((c) => c.rule.id));
  const mutexPairs = new Set<string>();
  const mutexIds = new Set<string>();
  for (const c of tierCands) {
    for (const excl of c.rule.mutually_exclusive_with ?? []) {
      if (tierIdSet.has(excl) && excl !== c.rule.id) {
        const [a, b] = c.rule.id < excl ? [c.rule.id, excl] : [excl, c.rule.id];
        mutexPairs.add(`Mutually exclusive rules matched: ${a} vs ${b}`);
        mutexIds.add(a);
        mutexIds.add(b);
      }
    }
  }
  if (mutexPairs.size > 0) {
    const conflicts = [...mutexPairs].sort();
    const competing_rule_ids = [...mutexIds].sort();
    return {
      outcome: 'conflict',
      data: {
        rule_id: 'rule_mutual_exclusion_conflict',
        group_name: 'Conflict Detection',
        role_name: 'Mutually Exclusive Rule Conflict',
        category: 'Classification Conflict',
        unit: '',
        equation: 'X',
        factor: 1.0,
        offset: 0.0,
        decimals: 0,
        min_region: minRegion,
        max_region: maxRegion,
        is_proposal: false,
        rationale: conflicts.join('; '),
        status: 'conflict',
        specificity_tier: topTier,
        conflicts,
        competing_rule_ids,
      },
    };
  }

  const topPrio = Math.max(...tierCands.map((c) => c.rule.proposal.priority));
  const tied = tierCands
    .filter((c) => c.rule.proposal.priority === topPrio)
    .sort((a, b) => (a.rule.id < b.rule.id ? -1 : a.rule.id > b.rule.id ? 1 : 0));

  const distinctSemantics = new Set(
    tied.map(
      (c) =>
        `${c.rule.proposal.role_name.trim().toLowerCase()}|${c.rule.proposal.category.trim().toLowerCase()}`
    )
  );
  const tiedIds = tied.map((c) => c.rule.id);
  const conflictDescriptions = tied.map(
    (c) => `${c.rule.id} -> ${c.rule.proposal.role_name} [${c.rule.proposal.category}]`
  );

  if (distinctSemantics.size > 1) {
    return {
      outcome: 'ambiguous',
      data: {
        rule_id: 'ambiguous_rule_tie',
        group_name: 'Ambiguity Gate',
        role_name: 'Ambiguous Classification',
        category: 'Ambiguous Match',
        unit: '',
        equation: 'X',
        factor: 1.0,
        offset: 0.0,
        decimals: 0,
        min_region: minRegion,
        max_region: maxRegion,
        is_proposal: false,
        rationale: `Ambiguous tie at tier ${topTier}, priority ${topPrio}: ${conflictDescriptions.join('; ')}`,
        status: 'ambiguous',
        specificity_tier: topTier,
        conflicts: conflictDescriptions,
        competing_rule_ids: tiedIds,
      },
    };
  }

  const winner = tied[0];
  const p = winner.rule.proposal;
  const supportingNote =
    winner.supporting_hits > 0
      ? `; ${winner.supporting_hits} supporting evidence group(s) satisfied`
      : '';
  return {
    outcome: 'matched',
    data: {
      rule_id: winner.rule.id,
      group_name: winner.group_name,
      role_name: p.role_name,
      category: p.category,
      unit: p.unit,
      equation: formatProposalEquationStrict(p.factor, p.offset),
      factor: p.factor,
      offset: p.offset,
      decimals: p.decimals,
      min_region: minRegion,
      max_region: maxRegion,
      is_proposal: true,
      rationale: `${winner.rule.description} (matched rule '${winner.rule.id}' in '${winner.group_name}' at ${winner.tier}${supportingNote})`,
      status: 'matched',
      specificity_tier: winner.tier,
      conflicts: [],
      competing_rule_ids: tiedIds.length > 1 ? tiedIds : [],
    },
  };
}

/** True for either boost-category spelling used in the rule packs. */
function isBoostCategory(category: string): boolean {
  const c = category.trim().toLowerCase();
  return c === 'boost & turbo' || c === 'boost & torque' || c.startsWith('boost');
}

function isNaturallyAspiratedMotoFamily(ctx: ClassifierIdentityContext): boolean {
  if (
    (ctx.identity_state !== 'confirmed' && ctx.identity_state !== 'family_match_unverified') ||
    !ctx.fingerprint?.family
  ) {
    return false;
  }
  const f = ctx.fingerprint.family.toLowerCase();
  return (
    !f.includes('turbo') &&
    (f.includes('honda pgm-fi') || f.includes('suzuki denso') || f.startsWith('yamaha'))
  );
}

export function prepareClassifierLocal(
  rom: Uint8Array | null,
  db: MapClassifierDb,
  identityContext?: ClassifierIdentityContext
): PreparedLocalClassifier {
  const ctx =
    identityContext ?? projectIdentityContextFromFingerprint(null, 'unknown', rom?.length ?? null, null);
  const validation = validateClassifierDbLocal(db);
  const rejectedSet = new Set(validation.rejected_rule_ids);
  const isBuiltinDb = (db.groups ?? []).some((g) => g.name === 'Builtin Generic ECU Heuristics');
  const { tokens, runs } = rom ? extractRomAsciiIndex(rom) : { tokens: [], runs: [] };
  const romCache: RomEvalCache = { rom, tokens, runs };

  const classifyDetailed = (table: BlindTable): ClassificationDecision => {
    const [minReg, maxReg] = classifyExtremaRegions(table.matrix ?? []);
    if (ctx.identity_state === 'conflict') {
      return {
        outcome: 'conflict',
        data: buildIdentityConflictClassification(ctx, minReg, maxReg),
      };
    }
    if (isBuiltinDb && (Boolean(table.is_flat) || Math.abs(table.raw_max - table.raw_min) < 1e-9)) {
      return {
        outcome: 'matched',
        data: {
          rule_id: 'flat_unused_table',
          group_name: 'Structural Filter',
          role_name: 'Flat / Unused Table',
          category: 'Unused & Flat',
          unit: '',
          equation: 'X',
          factor: 1.0,
          offset: 0.0,
          decimals: 0,
          min_region: minReg,
          max_region: maxReg,
          is_proposal: true,
          rationale: 'Constant cell matrix; excluded from Fuel/Ignition tuning suggestions',
          status: 'matched',
          specificity_tier: 'rom_structural',
          conflicts: [],
          competing_rule_ids: [],
        },
      };
    }

    const blockedReasons: string[] = [];
    if (!validation.is_valid && rejectedSet.size === 0) {
      blockedReasons.push('rulepack validation failed');
    }

    const matched: MatchedCandidate[] = [];
    for (const group of db.groups ?? []) {
      const groupReq = computeGroupRequirement(group);
      const reqErr = allowsRequirement(ctx, groupReq);
      if (reqErr) {
        blockedReasons.push(`${group.name}: ${reqErr}`);
        continue;
      }
      if (!evaluateGroups(group.preconditions ?? [], table, romCache, ctx, minReg, maxReg)) {
        continue;
      }
      if (evaluateAnyExclusion(group.exclusions ?? [], table, romCache, ctx, minReg, maxReg)) {
        blockedReasons.push(`${group.name}: excluded by group exclusion condition`);
        continue;
      }

      for (const rule of group.rules ?? []) {
        const rid = (rule.id ?? '').trim();
        if (!rid || rejectedSet.has(rid)) {
          blockedReasons.push(`${rid || '<empty>'}: rejected invalid or duplicate rule`);
          continue;
        }
        const ruleReq = computeRuleRequirement(group, rule);
        const tier = computeRuleSpecificityTier(group, rule);
        if (
          tier === 'generic_fallback' &&
          isBoostCategory(rule.proposal.category) &&
          isNaturallyAspiratedMotoFamily(ctx)
        ) {
          continue;
        }
        const rErr = allowsRequirement(ctx, ruleReq);
        if (rErr) {
          blockedReasons.push(`${rule.id}: ${rErr}`);
          continue;
        }
        if (!evaluateGroups(rule.condition_groups ?? [], table, romCache, ctx, minReg, maxReg)) {
          continue;
        }
        const paths = rule.any_of_paths ?? [];
        if (
          paths.length > 0 &&
          !paths.some((p) => p.length > 0 && evaluateGroups(p, table, romCache, ctx, minReg, maxReg))
        ) {
          continue;
        }
        if (evaluateAnyExclusion(rule.exclusions ?? [], table, romCache, ctx, minReg, maxReg)) {
          blockedReasons.push(`${rule.id}: excluded by rule exclusion condition`);
          continue;
        }

        const supportingHits = (rule.supporting_conditions ?? []).filter(
          (cg) =>
            cg.any_of.length > 0 &&
            cg.any_of.some((c) => evaluateCondition(c, table, romCache, ctx, minReg, maxReg))
        ).length;

        matched.push({
          group_name: group.name,
          group,
          rule,
          tier,
          supporting_hits: supportingHits,
        });
      }
    }

    if (matched.length === 0) {
      const sortedUnique = [...new Set(blockedReasons)].sort((a, b) =>
        a < b ? -1 : a > b ? 1 : 0
      );
      return { outcome: 'unmatched', data: { blocked_reasons: sortedUnique } };
    }
    return resolveMatchedCandidates(matched, minReg, maxReg);
  };

  return {
    validation,
    identityContext: ctx,
    classifyDetailed,
    classify(table: BlindTable): MapClassification | null {
      const dec = classifyDetailed(table);
      if (dec.outcome === 'unmatched') return null;
      return dec.data;
    },
  };
}

export function classifyBlindTableLocal(
  table: BlindTable,
  rom: Uint8Array | null,
  db: MapClassifierDb,
  identityContext?: ClassifierIdentityContext
): MapClassification | null {
  return prepareClassifierLocal(rom, db, identityContext).classify(table);
}
