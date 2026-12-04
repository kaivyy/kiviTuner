//! Deterministic multi-factor ROM <-> Definition Compatibility Engine (Phase 1D.3 Slice 3).
//!
//! Replaces heuristic smooth-fraction defaults (`axes_checked == 0 => 1.0`, header `<REGION>`
//! blindness, binary `has_signatures && !matched` flags, and unpartitioned scalar/RAM counts)
//! with 6 explicit compatibility grades, 8 exact metrics, explicit `AxisEvaluationState` and
//! `SignatureRequirement x SignatureEvaluation` separation, strict `P0 -> P5b` priority
//! precedence, `force_apply` Diagnostic Inspection isolation, and unconditional Auto-Tune Apply blocking.

#[path = "definition_compatibility_schema.rs"]
mod schema;
#[path = "definition_compatibility_safety_matrix.rs"]
mod safety_matrix;
#[path = "definition_compatibility_rom_helpers.rs"]
mod rom_helpers;
#[path = "definition_compatibility_axis.rs"]
mod axis;
#[path = "definition_compatibility_precedence.rs"]
mod precedence;
#[path = "definition_compatibility_rom_eval.rs"]
mod rom_eval;
#[path = "definition_compatibility_adapters.rs"]
mod adapters;

pub use adapters::{
    evaluate_a2l_compatibility, evaluate_damos_compatibility, evaluate_xdf_compatibility,
};
pub use precedence::evaluate_compatibility_from_snapshot;
pub use rom_eval::evaluate_definition_compatibility;
pub(crate) use rom_helpers::{check_scaling_validity, dominant_region_overlap};
pub use rom_helpers::detect_revision_delta_from_identity;
pub use safety_matrix::build_safety_action_matrix;
pub use schema::{
    AxisEvaluationState, AxisEvaluationSummary, AxisOriginClass, CompatAxisInput,
    CompatItemAssessment, CompatItemInput, CompatibilityEvaluationInput, CompatibilityItemBucket,
    CompatibilityMetricsSnapshot, DefinitionCompatibilityGrade, DefinitionCompatibilityReport,
    EditPolicy, FlashPolicy, ItemAxisOutcome, SafetyGateActionMatrix,
};
