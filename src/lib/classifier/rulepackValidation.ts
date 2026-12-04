/**
 * Pre-IPC rulepack validation, tier inference, and intra-rule contradiction checks.
 */

import {
  IDENTITY_REQUIREMENT_RANK,
  SPECIFICITY_TIER_RANK,
  SUPPORTED_RULEPACK_SCHEMA_VERSION,
  type AxisDirectionKind,
  type ConditionGroup,
  type HardwareMcuArch,
  type IdentityRequirement,
  type MapClassifierDb,
  type MapCondition,
  type MapRule,
  type RuleGroup,
  type RuleValidationIssue,
  type RulepackValidationReport,
  type SpecificityTier,
} from './classifierSchema.ts';
import {
  parseMaskedHexPattern,
  validateSignatureSpec,
  validateWildcardSignature,
} from './signatureMatcher.ts';

function validateConditionSemantics(cond: MapCondition): string | null {
  switch (cond.kind) {
    case 'Dimensions': {
      const { min_rows, max_rows, min_cols, max_cols } = cond.value;
      if (min_rows != null && max_rows != null && min_rows > max_rows) {
        return `Dimensions min_rows (${min_rows}) > max_rows (${max_rows})`;
      }
      if (min_cols != null && max_cols != null && min_cols > max_cols) {
        return `Dimensions min_cols (${min_cols}) > max_cols (${max_cols})`;
      }
      return null;
    }
    case 'CellBits': {
      const bits = cond.value;
      if (!Array.isArray(bits) || bits.length === 0 || bits.some((b) => b !== 8 && b !== 16 && b !== 32)) {
        return `invalid CellBits specification: ${JSON.stringify(bits)}`;
      }
      return null;
    }
    case 'RawRange': {
      const { min_lo, min_hi, max_lo, max_hi } = cond.value;
      for (const val of [min_lo, min_hi, max_lo, max_hi]) {
        if (val != null && !Number.isFinite(val)) {
          return 'RawRange contains non-finite bound';
        }
      }
      if (min_lo != null && min_hi != null && min_lo > min_hi) {
        return `RawRange min_lo (${min_lo}) > min_hi (${min_hi})`;
      }
      if (max_lo != null && max_hi != null && max_lo > max_hi) {
        return `RawRange max_lo (${max_lo}) > max_hi (${max_hi})`;
      }
      return null;
    }
    case 'AxisBounds': {
      const { first_min, first_max, last_min, last_max } = cond.value;
      for (const val of [first_min, first_max, last_min, last_max]) {
        if (val != null && !Number.isFinite(val)) {
          return 'AxisBounds contains non-finite bound';
        }
      }
      if (first_min != null && first_max != null && first_min > first_max) {
        return `AxisBounds first_min (${first_min}) > first_max (${first_max})`;
      }
      if (last_min != null && last_max != null && last_min > last_max) {
        return `AxisBounds last_min (${last_min}) > last_max (${last_max})`;
      }
      return null;
    }
    case 'MaxPositionMask':
    case 'MinPositionMask':
      if (!Array.isArray(cond.value) || cond.value.length !== 9) {
        return `${cond.kind} must contain exactly 9 boolean cells`;
      }
      return null;
    case 'RomPatternPresent': {
      const parsed = parseMaskedHexPattern(cond.value);
      if (typeof parsed === 'string') {
        return `invalid RomPatternPresent '${cond.value}': ${parsed}`;
      }
      if (parsed.length > 256 || parsed.filter((b) => b !== null).length < 2) {
        return `RomPatternPresent '${cond.value}' must contain at least 2 literal bytes`;
      }
      return null;
    }
    case 'RomAsciiContains':
      if (cond.value.trim().length < 3) {
        return `RomAsciiContains '${cond.value}' must be at least 3 characters`;
      }
      return null;
    case 'Signature':
      return validateSignatureSpec(cond.value);
    case 'EcuFamily':
      if (!Array.isArray(cond.value) || cond.value.length === 0 || cond.value.some((s) => !s.trim())) {
        return 'EcuFamily condition must contain at least one non-empty family name';
      }
      return null;
    case 'EcuVariant': {
      if (!Array.isArray(cond.value) || cond.value.length === 0) {
        return 'EcuVariant condition cannot be empty';
      }
      for (const v of cond.value) {
        const t = v.trim();
        if (t.length < 3) {
          return `EcuVariant token '${v}' is too short`;
        }
        if (t.includes('*') || t.includes('?')) {
          const err = validateWildcardSignature(t);
          if (err) return err;
        }
      }
      return null;
    }
    case 'McuArch':
      if (!Array.isArray(cond.value) || cond.value.length === 0 || cond.value.includes('unknown')) {
        return 'McuArch condition must list concrete MCU architectures';
      }
      return null;
    case 'RomSize': {
      const { min_bytes, max_bytes, exact_bytes } = cond.value;
      const exact = exact_bytes ?? [];
      if (min_bytes != null && max_bytes != null && min_bytes > max_bytes) {
        return `RomSize min_bytes (${min_bytes}) > max_bytes (${max_bytes})`;
      }
      if (exact.includes(0)) {
        return 'RomSize exact_bytes cannot contain 0';
      }
      if (min_bytes == null && max_bytes == null && exact.length === 0) {
        return 'RomSize condition must specify min, max, or exact_bytes';
      }
      return null;
    }
    case 'AddressRange': {
      const { min_addr, max_addr } = cond.value;
      if (min_addr != null && max_addr != null && min_addr > max_addr) {
        return `AddressRange min_addr (0x${min_addr.toString(16).toUpperCase()}) > max_addr (0x${max_addr.toString(16).toUpperCase()})`;
      }
      if (min_addr == null && max_addr == null) {
        return 'AddressRange must specify min_addr or max_addr';
      }
      return null;
    }
    case 'Not':
      return validateConditionSemantics(cond.value);
    case 'IsCurve':
    case 'Endianness':
    case 'Signedness':
    case 'FloatData':
    case 'AxisDirection':
      return null;
    default:
      return `unknown condition kind`;
  }
}

function validateConditionGroupsList(groups: ConditionGroup[], ctxLabel: string): string | null {
  for (let idx = 0; idx < groups.length; idx++) {
    const cg = groups[idx];
    if (!cg || !Array.isArray(cg.any_of) || cg.any_of.length === 0) {
      return `${ctxLabel} group #${idx} has empty any_of`;
    }
    for (const cond of cg.any_of) {
      const err = validateConditionSemantics(cond);
      if (err) return err;
    }
  }
  return null;
}

function maxIdentityReq(a: IdentityRequirement, b: IdentityRequirement): IdentityRequirement {
  return IDENTITY_REQUIREMENT_RANK[a] >= IDENTITY_REQUIREMENT_RANK[b] ? a : b;
}

export function maxTier(a: SpecificityTier, b: SpecificityTier): SpecificityTier {
  return SPECIFICITY_TIER_RANK[a] >= SPECIFICITY_TIER_RANK[b] ? a : b;
}

function conditionRequiredIdentity(cond: MapCondition): IdentityRequirement {
  switch (cond.kind) {
    case 'EcuVariant':
      return 'exact_identity';
    case 'EcuFamily':
      return 'family_level';
    case 'Not':
      return conditionRequiredIdentity(cond.value);
    default:
      return 'structural_only';
  }
}

function groupsRequiredIdentity(groups: ConditionGroup[]): IdentityRequirement {
  let req: IdentityRequirement = 'structural_only';
  for (const cg of groups) {
    for (const cond of cg.any_of) {
      req = maxIdentityReq(req, conditionRequiredIdentity(cond));
    }
  }
  return req;
}

export function computeGroupRequirement(group: RuleGroup): IdentityRequirement {
  return maxIdentityReq(
    group.identity_requirement ?? 'structural_only',
    groupsRequiredIdentity(group.preconditions ?? [])
  );
}

export function computeRuleRequirement(group: RuleGroup, rule: MapRule): IdentityRequirement {
  let req = maxIdentityReq(
    computeGroupRequirement(group),
    rule.identity_requirement ?? 'structural_only'
  );
  req = maxIdentityReq(req, groupsRequiredIdentity(rule.condition_groups ?? []));
  for (const path of rule.any_of_paths ?? []) {
    req = maxIdentityReq(req, groupsRequiredIdentity(path));
  }
  return req;
}

function conditionImpliesTier(cond: MapCondition): SpecificityTier {
  switch (cond.kind) {
    case 'EcuVariant':
      return 'exact_variant';
    case 'EcuFamily':
      return 'ecu_family';
    case 'McuArch':
      return 'mcu_architecture';
    case 'Signature':
    case 'RomPatternPresent':
    case 'RomAsciiContains':
    case 'RomSize':
    case 'AddressRange':
      return 'rom_structural';
    case 'Not':
      return conditionImpliesTier(cond.value);
    default:
      return 'generic_fallback';
  }
}

function groupsMaxImpliedTier(groups: ConditionGroup[]): SpecificityTier {
  let tier: SpecificityTier = 'generic_fallback';
  for (const cg of groups) {
    for (const cond of cg.any_of) {
      tier = maxTier(tier, conditionImpliesTier(cond));
    }
  }
  return tier;
}

export function computeRuleSpecificityTier(group: RuleGroup, rule: MapRule): SpecificityTier {
  const req = computeRuleRequirement(group, rule);
  const declared = rule.specificity_tier ?? group.specificity_tier;
  if (declared) {
    return declared;
  }
  let implied = maxTier(
    groupsMaxImpliedTier(group.preconditions ?? []),
    groupsMaxImpliedTier(rule.condition_groups ?? [])
  );
  for (const path of rule.any_of_paths ?? []) {
    implied = maxTier(implied, groupsMaxImpliedTier(path));
  }
  if (req === 'exact_identity') {
    return maxTier('exact_variant', implied);
  }
  if (req === 'family_level') {
    return maxTier('ecu_family', implied);
  }
  if (group.name === 'Builtin Generic ECU Heuristics') {
    return 'generic_fallback';
  }
  return maxTier('rom_structural', implied);
}

export function intersectOptionalSets<T>(prev: Set<T> | null, cur: Set<T>): Set<T> {
  if (prev === null) return cur;
  const out = new Set<T>();
  for (const item of prev) {
    if (cur.has(item)) out.add(item);
  }
  return out;
}

function checkRuleContradictions(group: RuleGroup, rule: MapRule): string | null {
  let isCurveReq: boolean | null = null;
  let leReq: boolean | null = null;
  let signedReq: boolean | null = null;
  let floatReq: boolean | null = null;
  let xDir: AxisDirectionKind | null = null;
  let yDir: AxisDirectionKind | null = null;
  let cellBitsIntersection: Set<number> | null = null;
  let minRows = 0;
  let maxRows = Number.MAX_SAFE_INTEGER;
  let minCols = 0;
  let maxCols = Number.MAX_SAFE_INTEGER;
  let minRom = 0;
  let maxRom = Number.MAX_SAFE_INTEGER;
  let exactRom: Set<number> | null = null;
  let minAddr = 0;
  let maxAddr = Number.MAX_SAFE_INTEGER;
  let requiredFamilies: string[] = [];
  let requiredArches: HardwareMcuArch[] | null = null;

  const combined = [...(group.preconditions ?? []), ...(rule.condition_groups ?? [])];
  for (const cg of combined) {
    if (cg.any_of.length !== 1) continue;
    const cond = cg.any_of[0];
    switch (cond.kind) {
      case 'IsCurve':
        if (isCurveReq !== null && isCurveReq !== cond.value) {
          return 'contradictory IsCurve(true) and IsCurve(false)';
        }
        isCurveReq = cond.value;
        break;
      case 'Endianness':
        if (leReq !== null && leReq !== cond.value.little_endian) {
          return 'contradictory Endianness requirements';
        }
        leReq = cond.value.little_endian;
        break;
      case 'Signedness':
        if (signedReq !== null && signedReq !== cond.value.is_signed) {
          return 'contradictory Signedness requirements';
        }
        signedReq = cond.value.is_signed;
        break;
      case 'FloatData':
        if (floatReq !== null && floatReq !== cond.value.is_float) {
          return 'contradictory FloatData requirements';
        }
        floatReq = cond.value.is_float;
        break;
      case 'AxisDirection': {
        if (cond.value.axis === 'X') {
          if (xDir !== null && xDir !== cond.value.direction) {
            return 'contradictory AxisDirection requirements on same axis';
          }
          xDir = cond.value.direction;
        } else {
          if (yDir !== null && yDir !== cond.value.direction) {
            return 'contradictory AxisDirection requirements on same axis';
          }
          yDir = cond.value.direction;
        }
        break;
      }
      case 'CellBits': {
        cellBitsIntersection = intersectOptionalSets(cellBitsIntersection, new Set(cond.value));
        if (cellBitsIntersection.size === 0) {
          return 'contradictory CellBits requirements with empty intersection';
        }
        break;
      }
      case 'Dimensions': {
        minRows = Math.max(minRows, cond.value.min_rows ?? 0);
        maxRows = Math.min(maxRows, cond.value.max_rows ?? Number.MAX_SAFE_INTEGER);
        minCols = Math.max(minCols, cond.value.min_cols ?? 0);
        maxCols = Math.min(maxCols, cond.value.max_cols ?? Number.MAX_SAFE_INTEGER);
        if (minRows > maxRows || minCols > maxCols) {
          return 'contradictory Dimensions bounds';
        }
        break;
      }
      case 'RomSize': {
        minRom = Math.max(minRom, cond.value.min_bytes ?? 0);
        maxRom = Math.min(maxRom, cond.value.max_bytes ?? Number.MAX_SAFE_INTEGER);
        if (minRom > maxRom) {
          return 'contradictory RomSize min/max bounds';
        }
        const ex = cond.value.exact_bytes ?? [];
        if (ex.length > 0) {
          exactRom = intersectOptionalSets(exactRom, new Set(ex));
          if (exactRom.size === 0) {
            return 'contradictory RomSize exact_bytes';
          }
        }
        break;
      }
      case 'AddressRange': {
        minAddr = Math.max(minAddr, cond.value.min_addr ?? 0);
        maxAddr = Math.min(maxAddr, cond.value.max_addr ?? Number.MAX_SAFE_INTEGER);
        if (minAddr > maxAddr) {
          return 'contradictory AddressRange bounds';
        }
        break;
      }
      case 'EcuFamily': {
        const fams = cond.value.map((s) => s.trim().toLowerCase());
        if (requiredFamilies.length === 0) {
          requiredFamilies = fams;
        } else {
          const cur = new Set(fams);
          requiredFamilies = requiredFamilies.filter((f) => cur.has(f));
          if (requiredFamilies.length === 0) {
            return 'contradictory EcuFamily requirements with empty intersection';
          }
        }
        break;
      }
      case 'McuArch': {
        if (requiredArches === null) {
          requiredArches = [...cond.value];
        } else {
          const cur = new Set(cond.value);
          requiredArches = requiredArches.filter((a) => cur.has(a));
          if (requiredArches.length === 0) {
            return 'contradictory McuArch requirements with empty intersection';
          }
        }
        break;
      }
      default:
        break;
    }
  }

  if (floatReq === true && cellBitsIntersection !== null && !cellBitsIntersection.has(32)) {
    return 'contradictory FloatData(true) without 32-bit CellBits';
  }
  if (exactRom !== null && ![...exactRom].some((b) => b >= minRom && b <= maxRom)) {
    return 'contradictory RomSize exact_bytes outside min..=max bounds';
  }
  if (requiredFamilies.length > 0) {
    const allExcl = [...(group.exclusions ?? []), ...(rule.exclusions ?? [])];
    for (const exCg of allExcl) {
      if (exCg.any_of.length === 1 && exCg.any_of[0].kind === 'EcuFamily') {
        const exSet = new Set(exCg.any_of[0].value.map((s) => s.trim().toLowerCase()));
        if (requiredFamilies.every((req) => exSet.has(req))) {
          return 'required EcuFamily is completely excluded by rule/group exclusions';
        }
      }
    }
  }
  return null;
}

export function validateClassifierDbLocal(db: MapClassifierDb): RulepackValidationReport {
  if (!db || !Array.isArray(db.groups)) {
    return {
      is_valid: false,
      duplicate_rule_ids: [],
      rejected_rule_ids: [],
      issues: [
        {
          severity: 'error',
          group_name: '',
          rule_id: null,
          message: 'Rulepack must contain a groups array',
        },
      ],
    };
  }

  const idCounts = new Map<string, number>();
  for (const group of db.groups) {
    for (const rule of group.rules ?? []) {
      const trimmed = (rule?.id ?? '').trim();
      if (trimmed) {
        idCounts.set(trimmed, (idCounts.get(trimmed) ?? 0) + 1);
      }
    }
  }

  const duplicate_rule_ids = [...idCounts.entries()]
    .filter(([, count]) => count > 1)
    .map(([id]) => id)
    .sort();
  const dupSet = new Set(duplicate_rule_ids);

  const issues: RuleValidationIssue[] = [];
  const rejectedSet = new Set<string>();

  if (!Number.isInteger(db.schema_version) || db.schema_version !== SUPPORTED_RULEPACK_SCHEMA_VERSION) {
    const schemaMsg =
      db.schema_version === undefined || db.schema_version === null
        ? `Missing rulepack schema_version (expected ${SUPPORTED_RULEPACK_SCHEMA_VERSION})`
        : `Unsupported rulepack schema_version ${String(db.schema_version)} (expected ${SUPPORTED_RULEPACK_SCHEMA_VERSION})`;
    issues.push({
      severity: 'error',
      group_name: '',
      rule_id: null,
      message: schemaMsg,
    });
    for (const group of db.groups) {
      for (const rule of group.rules ?? []) {
        const rid = (rule?.id ?? '').trim();
        if (rid) rejectedSet.add(rid);
      }
    }
    return {
      is_valid: false,
      duplicate_rule_ids,
      rejected_rule_ids: [...rejectedSet].sort(),
      issues,
    };
  }

  for (const group of db.groups) {
    const preErr = validateConditionGroupsList(group.preconditions ?? [], 'group precondition');
    const exclErr = preErr
      ? null
      : validateConditionGroupsList(group.exclusions ?? [], 'group exclusion');
    const groupErr = preErr ?? exclErr;
    if (groupErr) {
      issues.push({
        severity: 'error',
        group_name: group.name,
        rule_id: null,
        message: groupErr,
      });
    }

    for (const rule of group.rules ?? []) {
      const rid = (rule.id ?? '').trim();
      if (groupErr) {
        if (rid) rejectedSet.add(rid);
        issues.push({
          severity: 'error',
          group_name: group.name,
          rule_id: rid || null,
          message: `rejected by invalid group condition: ${groupErr}`,
        });
        continue;
      }
      if (!rid) {
        issues.push({
          severity: 'error',
          group_name: group.name,
          rule_id: null,
          message: 'rule ID cannot be empty',
        });
        continue;
      }
      if (dupSet.has(rid)) {
        rejectedSet.add(rid);
        issues.push({
          severity: 'error',
          group_name: group.name,
          rule_id: rid,
          message: `duplicate rule ID '${rid}' across rulepack`,
        });
        continue;
      }
      if (!rule.proposal?.role_name?.trim()) {
        rejectedSet.add(rid);
        issues.push({
          severity: 'error',
          group_name: group.name,
          rule_id: rid,
          message: 'proposal role_name cannot be empty',
        });
        continue;
      }
      if (!Number.isFinite(rule.proposal.factor) || !Number.isFinite(rule.proposal.offset)) {
        rejectedSet.add(rid);
        issues.push({
          severity: 'error',
          group_name: group.name,
          rule_id: rid,
          message: 'proposal factor/offset must be finite',
        });
        continue;
      }

      const condGroups = rule.condition_groups ?? [];
      const anyOfPaths = rule.any_of_paths ?? [];
      const hasValidPath = condGroups.length > 0 || anyOfPaths.some((p) => p.length > 0);
      if (!hasValidPath) {
        rejectedSet.add(rid);
        issues.push({
          severity: 'error',
          group_name: group.name,
          rule_id: rid,
          message: 'rule must specify at least one condition group or alternative path',
        });
        continue;
      }

      let ruleErr =
        validateConditionGroupsList(condGroups, 'condition_groups') ??
        validateConditionGroupsList(rule.exclusions ?? [], 'exclusions') ??
        validateConditionGroupsList(rule.supporting_conditions ?? [], 'supporting_conditions');

      if (!ruleErr) {
        for (let pi = 0; pi < anyOfPaths.length; pi++) {
          const path = anyOfPaths[pi];
          if (!Array.isArray(path) || path.length === 0) {
            ruleErr = `any_of_paths[${pi}] cannot be empty`;
            break;
          }
          ruleErr = validateConditionGroupsList(path, `any_of_paths[${pi}]`);
          if (ruleErr) break;
        }
      }
      if (!ruleErr) {
        ruleErr = checkRuleContradictions(group, rule);
      }
      if (!ruleErr) {
        const req = computeRuleRequirement(group, rule);
        const tier = rule.specificity_tier ?? group.specificity_tier;
        if (
          (tier === 'exact_variant' || tier === 'exact_ecu_identity') &&
          IDENTITY_REQUIREMENT_RANK[req] < IDENTITY_REQUIREMENT_RANK.exact_identity
        ) {
          ruleErr = `specificity tier ${tier} requires ExactIdentity requirement`;
        } else if (
          tier === 'ecu_family' &&
          IDENTITY_REQUIREMENT_RANK[req] < IDENTITY_REQUIREMENT_RANK.family_level
        ) {
          ruleErr = 'specificity tier EcuFamily requires at least FamilyLevel requirement';
        }
      }

      if (ruleErr) {
        rejectedSet.add(rid);
        issues.push({
          severity: 'error',
          group_name: group.name,
          rule_id: rid,
          message: ruleErr,
        });
      }
    }
  }

  return {
    is_valid: issues.length === 0,
    duplicate_rule_ids,
    rejected_rule_ids: [...rejectedSet].sort(),
    issues,
  };
}
