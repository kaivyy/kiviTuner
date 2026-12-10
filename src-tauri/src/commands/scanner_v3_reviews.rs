//! Pure helpers for binding manual Blind V3 candidate reviews to generated draft maps.
//!
//! Split out of `scanner_v3.rs` to hold every source file inside the project line budget.
//! The rules encoded here are deliberately conservative:
//!
//! * a review only touches a draft when the draft's canonical review identity (or, as a
//!   fallback, its full geometry + dtype + endianness + baseline SHA-256) matches, so a
//!   review for one ROM can never rewrite an unrelated document's draft;
//! * a manual confirmation never promotes a draft whose semantics already recorded a
//!   structural conflict or ambiguity — a human confirm overrides a *rejection*, not a
//!   contradiction the scanner found;
//! * clearing a review demotes the draft only when the rejection was user-driven (no
//!   structural conflict), so a genuine `rejected_or_conflicting` draft is not un-stuck
//!   by a stray click.

use kivi_core::types::{DType, Endian};
use kivi_scanner::blind_v3::{
    blind_candidate_identity_key, BlindCandidateReviewDecision, BlindCandidateReviewRecord,
    BlindV3TableEntry,
};
use kivi_scanner::confidence_provenance::EvidencePolarity;
use kivi_scanner::definition_generator::{
    validate_maturity_transition, DefinitionMaturityState, GeneratedMapDraft,
    KiviNativeDefinitionDocument, MaturityTransitionBasis,
};
use kivi_scanner::map_confirmation::MapConfirmationOutcome;

use super::SetBlindCandidateReviewInput;

/// Element type for a review's `(cell_bits, is_signed, is_float)` triple.
///
/// Returns `None` for widths the editor cannot represent (for example a 12-bit packed
/// cell), which makes the fallback geometry match fail rather than silently guess.
pub(crate) fn review_cell_dtype(cell_bits: u8, is_signed: bool, is_float: bool) -> Option<DType> {
    if is_float {
        return (cell_bits == 32).then_some(DType::F32);
    }
    Some(match (cell_bits, is_signed) {
        (8, false) => DType::U8,
        (8, true) => DType::I8,
        (16, false) => DType::U16,
        (16, true) => DType::I16,
        (32, false) => DType::U32,
        (32, true) => DType::I32,
        _ => return None,
    })
}

fn review_endian(little_endian: bool) -> Endian {
    if little_endian {
        Endian::Little
    } else {
        Endian::Big
    }
}

/// True when `draft` is the map the review describes.
///
/// `review_key` is the canonical key the review was stored under (`input` plus baseline
/// SHA-256); `baseline_sha` is the immutable baseline and `current_sha` is the live
/// edited ROM hash (which matches drafts generated after an in-session ROM edit).
pub(crate) fn draft_matches_review(
    draft: &GeneratedMapDraft,
    input: &SetBlindCandidateReviewInput,
    review_key: &str,
    baseline_sha: &str,
    current_sha: &str,
) -> bool {
    let identity = &draft.canonical_identity;
    let current_key = (!current_sha.trim().is_empty()
        && !current_sha.trim().eq_ignore_ascii_case(baseline_sha.trim()))
    .then(|| {
        blind_candidate_identity_key(
            input.address,
            input.rows,
            input.cols,
            input.cell_bits,
            input.little_endian,
            input.is_signed,
            input.is_float,
            current_sha.trim(),
        )
    });
    let key_matches = |key: Option<&str>| {
        key.is_some_and(|k| {
            let trimmed = k.trim();
            !trimmed.is_empty()
                && ((!review_key.trim().is_empty() && trimmed.eq_ignore_ascii_case(review_key.trim()))
                    || current_key
                        .as_deref()
                        .is_some_and(|ck| trimmed.eq_ignore_ascii_case(ck)))
        })
    };
    if key_matches(identity.extended_review_key.as_deref())
        || key_matches(identity.review_identity_key.as_deref())
    {
        return true;
    }

    // Fallback: full geometry. Never drop dtype/endianness/ROM hash here — that is what
    // let a review stamped for one ROM rewrite a different draft's maturity.
    let Some(dtype) = review_cell_dtype(input.cell_bits, input.is_signed, input.is_float) else {
        return false;
    };
    let draft_sha = identity.rom_sha256.as_deref().unwrap_or_default().trim();
    if draft_sha.is_empty() {
        return false;
    }
    let sha_matches = (!baseline_sha.trim().is_empty()
        && draft_sha.eq_ignore_ascii_case(baseline_sha.trim()))
        || (!current_sha.trim().is_empty()
            && draft_sha.eq_ignore_ascii_case(current_sha.trim()));
    if !sha_matches {
        return false;
    }
    draft.map_def.address == input.address
        && draft.map_def.rows == input.rows
        && draft.map_def.cols == input.cols
        && draft.map_def.dtype == dtype
        && draft.map_def.endian == review_endian(input.little_endian)
}

/// True when the scanner or structural verifier has flagged a conflict, ambiguity, or
/// contradiction on `draft`. A human review cannot override these gates.
pub(crate) fn has_scanner_or_structural_contradiction(draft: &GeneratedMapDraft) -> bool {
    draft.semantic_hypothesis.has_conflict
        || draft.semantic_hypothesis.is_ambiguous
        || draft.evidence_records.iter().any(|r| {
            matches!(r.polarity, EvidencePolarity::Contradicts) || !r.contradictions.is_empty()
        })
        || (draft.maturity == DefinitionMaturityState::RejectedOrConflicting && !draft.user_edited)
}

/// A manual confirmation may promote only drafts with no recorded structural contradiction.
pub(crate) fn confirmation_promotion_allowed(draft: &GeneratedMapDraft) -> bool {
    !has_scanner_or_structural_contradiction(draft)
}

/// Applies a confirmed review to `draft`, refusing promotion when a scanner or structural
/// contradiction is present (and preserving `user_edited = false` so a subsequent Clear
/// cannot mistake a scanner rejection for a user rejection).
pub(crate) fn apply_confirmation(draft: &mut GeneratedMapDraft, note: Option<String>) {
    draft.user_notes = note;
    if !confirmation_promotion_allowed(draft) {
        return;
    }
    draft.user_edited = true;
    if let Ok(next) = validate_maturity_transition(
        draft.maturity,
        DefinitionMaturityState::UserReviewedDraft,
        MaturityTransitionBasis::ManualUserReview,
    ) {
        draft.maturity = next;
    }
}

/// Applies a rejected review to `draft`.
pub(crate) fn apply_rejection(draft: &mut GeneratedMapDraft, note: Option<String>) {
    draft.user_notes = note;
    if !has_scanner_or_structural_contradiction(draft) {
        draft.user_edited = true;
    }
    match validate_maturity_transition(
        draft.maturity,
        DefinitionMaturityState::RejectedOrConflicting,
        MaturityTransitionBasis::ManualUserReview,
    ) {
        Ok(next) => draft.maturity = next,
        Err(_) => draft.maturity = DefinitionMaturityState::RejectedOrConflicting,
    }
}

/// Applies a cleared review to `draft`.
///
/// A rejection the user made is withdrawn; a conflict or structural contradiction recorded
/// by the scanner/verifier stands.
pub(crate) fn apply_clear(draft: &mut GeneratedMapDraft) {
    draft.user_notes = None;
    if has_scanner_or_structural_contradiction(draft) {
        return;
    }
    draft.user_edited = false;
    if !matches!(
        draft.maturity,
        DefinitionMaturityState::UserReviewedDraft | DefinitionMaturityState::RejectedOrConflicting
    ) {
        return;
    }
    if let Ok(next) = validate_maturity_transition(
        draft.maturity,
        DefinitionMaturityState::UnverifiedDraft,
        MaturityTransitionBasis::ManualUserReview,
    ) {
        draft.maturity = next;
    }
}

/// Applies `input.decision` with the sanitized note to every draft in `doc` that the review describes.
pub(crate) fn apply_review_to_document(
    doc: &mut KiviNativeDefinitionDocument,
    input: &SetBlindCandidateReviewInput,
    sanitized_note: Option<&str>,
    review_key: &str,
    baseline_sha: &str,
    current_sha: &str,
) {
    let note = sanitized_note.map(str::to_string);
    for draft in doc.maps.iter_mut() {
        if !draft_matches_review(draft, input, review_key, baseline_sha, current_sha) {
            continue;
        }
        match input.decision {
            Some(BlindCandidateReviewDecision::Confirmed) => {
                apply_confirmation(draft, note.clone())
            }
            Some(BlindCandidateReviewDecision::Rejected) => {
                apply_rejection(draft, note.clone())
            }
            None => apply_clear(draft),
        }
    }
}

/// Reconciles baseline-keyed manual reviews onto a generated draft when the live ROM
/// has been edited in-session (`baseline_sha != doc.rom_sha256`).
pub(crate) fn reconcile_baseline_reviews_onto_draft(
    doc: &mut KiviNativeDefinitionDocument,
    tables: &[BlindV3TableEntry],
    reviews: &[BlindCandidateReviewRecord],
    baseline_sha: &str,
) {
    let base = baseline_sha.trim();
    if base.is_empty() || base.eq_ignore_ascii_case(doc.rom_sha256.trim()) || reviews.is_empty() {
        return;
    }
    for (draft, entry) in doc.maps.iter_mut().zip(tables.iter()) {
        let t = &entry.table;
        let key = blind_candidate_identity_key(
            t.address,
            t.rows,
            t.cols,
            (t.cell_bits.min(32)) as u8,
            t.little_endian,
            t.is_signed,
            t.is_float,
            base,
        );
        if let Some(rev) = reviews.iter().find(|r| r.key == key) {
            draft.user_notes = rev.note.clone();
            let structural_contradiction = entry.confirmation.as_ref().is_some_and(|c| {
                !c.layer2_structural_gate_ok || c.outcome == MapConfirmationOutcome::Contradicted
            }) || has_scanner_or_structural_contradiction(draft);
            if !structural_contradiction {
                match rev.decision {
                    BlindCandidateReviewDecision::Confirmed => {
                        draft.user_edited = true;
                        draft.maturity = validate_maturity_transition(
                            draft.maturity,
                            DefinitionMaturityState::UserReviewedDraft,
                            MaturityTransitionBasis::ManualUserReview,
                        )
                        .unwrap_or(DefinitionMaturityState::UserReviewedDraft);
                    }
                    BlindCandidateReviewDecision::Rejected => {
                        draft.user_edited = true;
                        draft.maturity = DefinitionMaturityState::RejectedOrConflicting;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kivi_scanner::blind_v3::BlindCandidateReviewDecision;

    fn synth_draft(sha: &str) -> (KiviNativeDefinitionDocument, GeneratedMapDraft) {
        // Build a real draft through the production generator so field defaults and the
        // semantic report are exactly what the app ships, then clone it for assertions.
        let mut rom = vec![0xFFu8; 0x1_0000];
        rom[0x90..0x98].copy_from_slice(b"TPROT_V8");
        for r in 0..16usize {
            for c in 0..16usize {
                let off = 0x1000 + (r * 16 + c) * 2;
                let v = 100u16 + (r * 8 + c * 3) as u16;
                rom[off..off + 2].copy_from_slice(&v.to_le_bytes());
            }
        }
        let opts = kivi_scanner::blind_v3::BlindV3ScanOptions {
            include_curves: false,
            include_8bit: Some(false),
            include_32bit: Some(false),
            include_flat: false,
            max_tables: Some(8),
            ..Default::default()
        };
        let report = kivi_scanner::blind_v3::discover_blind_v3(&rom, &opts);
        let doc = kivi_scanner::definition_generator::generate_definition_draft_from_blind_v3(
            &report, &rom, &[], Some("test"),
        );
        assert_eq!(doc.rom_sha256, kivi_scanner::confidence_provenance::sha256_hex(&rom));
        let _ = sha;
        let first = doc.maps.first().cloned().expect("at least one draft map");
        (doc, first)
    }

    fn input_for(draft: &GeneratedMapDraft, decision: Option<BlindCandidateReviewDecision>) -> SetBlindCandidateReviewInput {
        let bits = (draft.map_def.dtype.byte_size() * 8) as u8;
        SetBlindCandidateReviewInput {
            address: draft.map_def.address,
            rows: draft.map_def.rows,
            cols: draft.map_def.cols,
            cell_bits: bits,
            little_endian: draft.map_def.endian == Endian::Little,
            is_signed: matches!(draft.map_def.dtype, DType::I8 | DType::I16 | DType::I32),
            is_float: matches!(draft.map_def.dtype, DType::F32),
            decision,
            note: Some("manual".to_string()),
            expected_rom_sha256: None,
        }
    }

    #[test]
    fn clear_withdraws_user_rejection_but_keeps_scanner_conflict_and_structural_contradiction() {
        let (_doc, mut draft) = synth_draft("deadbeef");
        draft.semantic_hypothesis.has_conflict = false;
        draft.semantic_hypothesis.is_ambiguous = false;
        draft.evidence_records.clear();
        draft.maturity = DefinitionMaturityState::UnverifiedDraft;
        draft.user_edited = false;

        // User rejects, then clears: rejection must withdraw back to UnverifiedDraft.
        apply_rejection(&mut draft, Some("false positive".to_string()));
        assert_eq!(draft.maturity, DefinitionMaturityState::RejectedOrConflicting);
        assert!(draft.user_edited);
        apply_clear(&mut draft);
        assert_eq!(draft.maturity, DefinitionMaturityState::UnverifiedDraft);
        assert!(!draft.user_edited);

        // Scanner/verifier structural rejection (RejectedOrConflicting with user_edited == false)
        // must survive both confirmation and clear.
        draft.maturity = DefinitionMaturityState::RejectedOrConflicting;
        draft.user_edited = false;
        apply_confirmation(&mut draft, Some("override?".to_string()));
        assert_eq!(
            draft.maturity,
            DefinitionMaturityState::RejectedOrConflicting,
            "structural rejection must not be promoted by manual confirmation"
        );
        assert!(!draft.user_edited);
        apply_clear(&mut draft);
        assert_eq!(
            draft.maturity,
            DefinitionMaturityState::RejectedOrConflicting,
            "structural rejection must survive clearing a review"
        );

        // Semantic conflict recorded by scanner also survives clearing.
        draft.maturity = DefinitionMaturityState::RejectedOrConflicting;
        draft.semantic_hypothesis.has_conflict = true;
        apply_clear(&mut draft);
        assert_eq!(
            draft.maturity,
            DefinitionMaturityState::RejectedOrConflicting,
            "scanner-recorded conflict must survive clearing a review"
        );
    }

    #[test]
    fn confirmation_never_promotes_a_contradicted_draft() {
        let (_doc, mut draft) = synth_draft("cafebabe");
        draft.semantic_hypothesis.has_conflict = true;
        draft.maturity = DefinitionMaturityState::RejectedOrConflicting;
        draft.user_edited = false;
        apply_confirmation(&mut draft, Some("looks fine".to_string()));
        assert_eq!(draft.maturity, DefinitionMaturityState::RejectedOrConflicting);
        assert!(!draft.user_edited);
    }

    #[test]
    fn review_binding_requires_full_geometry_and_matches_baseline_or_current_sha() {
        let (doc, draft) = synth_draft("aa11");
        let current_sha = draft.canonical_identity.rom_sha256.clone().unwrap_or_default();
        let baseline_sha = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let mut input = input_for(&draft, Some(BlindCandidateReviewDecision::Confirmed));
        let base_key = format!("stale-key:{baseline_sha}");

        // Post-edit draft (stamped with current_sha) must still bind when baseline_sha != current_sha.
        assert!(
            draft_matches_review(&doc.maps[0], &input, &base_key, baseline_sha, &current_sha),
            "post-edit draft must bind via current_sha"
        );
        // Unrelated ROM hash must not bind.
        assert!(
            !draft_matches_review(&doc.maps[0], &input, &base_key, baseline_sha, baseline_sha),
            "unrelated ROM hash must not bind"
        );
        // Empty SHA must never match.
        let mut empty_sha_draft = doc.maps[0].clone();
        empty_sha_draft.canonical_identity.rom_sha256 = Some(String::new());
        empty_sha_draft.canonical_identity.review_identity_key = None;
        empty_sha_draft.canonical_identity.extended_review_key = None;
        assert!(
            !draft_matches_review(&empty_sha_draft, &input, "", "", ""),
            "empty SHA must never match"
        );
        input.cell_bits = 8;
        assert!(
            !draft_matches_review(&doc.maps[0], &input, &base_key, baseline_sha, &current_sha),
            "a dtype mismatch must not bind"
        );
    }

    #[test]
    fn unsupported_cell_width_never_binds_by_geometry() {
        let (doc, _draft) = synth_draft("bb22");
        let sha = doc.maps[0].canonical_identity.rom_sha256.clone().unwrap_or_default();
        let mut input = input_for(&doc.maps[0], Some(BlindCandidateReviewDecision::Rejected));
        input.cell_bits = 12;
        assert!(!draft_matches_review(&doc.maps[0], &input, "no-key", &sha, &sha));
    }
}
