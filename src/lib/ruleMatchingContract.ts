/**
 * Phase 1D.2 — Frontend Strict Rule Matching, Validation & Epoch Contract
 *
 * Mirrors the exact JSON serde schema, identity precondition rules,
 * 6-mode signature matching, rulepack validation, conflict/ambiguity gates,
 * and 6-tier specificity precedence from `kivi-scanner` (`map_classifier.rs`
 * and `map_classifier_strict.rs`).
 */

export type {
  ClassifierIdentityState,
  IdentityRequirement,
  SpecificityTier,
  ClassificationStatus,
  AxisDirectionKind,
  SignatureMatchMode,
  HardwareMcuArch,
  ExtremaRegion,
  AxisSelector,
  SignatureSpec,
  MapCondition,
  ConditionGroup,
  ClassificationProposal,
  MapRule,
  RuleGroup,
  MapClassifierDb,
  EcuIdentityStatus,
  EcuFingerprintLike,
  IdentityStatusLike,
  IdentityVerificationLike,
  McuArchVerificationState,
  CodeXrefCpuArch,
  CodeXrefArchSummary,
  ClassifierIdentityContext,
  RomAsciiToken,
  RomPrintableRun,
  RuleValidationSeverity,
  RuleValidationIssue,
  RulepackValidationReport,
  ClassificationDecision,
  ClassificationEpoch,
  PreparedLocalClassifier,
} from './classifier/classifierSchema.ts';

export {
  SPECIFICITY_TIER_RANK,
  SUPPORTED_RULEPACK_SCHEMA_VERSION,
  IDENTITY_REQUIREMENT_RANK,
} from './classifier/classifierSchema.ts';

export {
  isAcceptedClassification,
  isConflictOrAmbiguousClassification,
  buildClassificationEpochKey,
  isClassificationEpochCurrent,
} from './classifier/classificationDecisions.ts';

export {
  normaliseToken,
  parseMaskedHexPattern,
  validateWildcardSignature,
  validateSignatureSpec,
  extractRomAsciiIndex,
  evalSignatureSpec,
  evalLegacyAsciiStrict,
  evalLegacyPatternStrict,
} from './classifier/signatureMatcher.ts';

export {
  mcuArchIsFamilyDerivedOnly,
  mcuArchMatchesCodeXref,
  classifyMcuArchVerificationWithXref,
  classifyMcuArchVerification,
  matchesMcuArch,
  expectedCpuArchesForFamily,
  detectIdentityIsaContradiction,
  reconcileFingerprintWithIsa,
  projectIdentityContextFromFingerprint,
  allowsRequirement,
  buildIdentityConflictClassification,
  matchesEcuFamily,
  matchesEcuVariant,
} from './classifier/identityVerification.ts';

export { validateClassifierDbLocal } from './classifier/rulepackValidation.ts';

export {
  checkAxisDirection,
  classifyExtremaRegions,
  prepareClassifierLocal,
  classifyBlindTableLocal,
} from './classifier/localRuleEvaluator.ts';
