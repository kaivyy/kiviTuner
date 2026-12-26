//! Pure-Rust offline update-manifest validator for packaging and updater readiness (`PAR-32`).
//!
//! Performs zero network requests. Live GitHub downloads, cryptographic signature
//! verification (no Ed25519 crate in the current dependency set), and automatic installation
//! remain disabled until distribution signing infrastructure is approved.

use kivi_core::hash::compute_hashes;
use serde::Deserialize;

pub const CURRENT_APP_VERSION: &str = "0.1.16";
pub const DEFAULT_PREVIEW_CHANNEL: &str = "offline-preview";
pub const MAX_SUPPORTED_PROJECT_SCHEMA: u32 = 1;
pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct UpdateManifest {
    pub version: String,
    pub channel: String,
    pub sha256: String,
    pub signature_hex: String,
    pub min_project_schema: u32,
    pub notes: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateCheckOutcome {
    UpToDate {
        current: String,
        signature_crypto_verified: bool,
    },
    UpdateAvailable {
        version: String,
        channel: String,
        signature_crypto_verified: bool,
    },
    RejectedDowngrade {
        current: String,
        offered: String,
    },
    InvalidManifest(String),
}

fn parse_semver(s: &str) -> Option<(u64, u64, u64)> {
    let clean = s.trim().strip_prefix('v').unwrap_or(s.trim());
    let core = clean.split('-').next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn is_valid_hex(s: &str, expected_len: usize) -> bool {
    s.len() == expected_len && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Validates a locally staged manifest plus payload bytes using vetted `kivi_core::hash::compute_hashes`
/// for SHA-256 verification, while enforcing channel, downgrade, and project schema checks.
/// Always reports `signature_crypto_verified: false` because no Ed25519 verifier is compiled in.
pub fn validate_local_manifest_and_payload(
    json_bytes: &[u8],
    payload_bytes: &[u8],
    current_version: &str,
    expected_channel: &str,
    max_supported_project_schema: u32,
) -> UpdateCheckOutcome {
    validate_manifest_common(
        json_bytes,
        Some(payload_bytes),
        current_version,
        Some(expected_channel),
        max_supported_project_schema,
    )
}

fn validate_manifest_common(
    json_bytes: &[u8],
    payload_bytes: Option<&[u8]>,
    current_version: &str,
    expected_channel: Option<&str>,
    max_supported_project_schema: u32,
) -> UpdateCheckOutcome {
    if json_bytes.is_empty() || json_bytes.len() > MAX_MANIFEST_BYTES {
        return UpdateCheckOutcome::InvalidManifest("Manifest size out of bounds".to_owned());
    }
    let manifest: UpdateManifest = match serde_json::from_slice(json_bytes) {
        Ok(m) => m,
        Err(e) => return UpdateCheckOutcome::InvalidManifest(format!("Malformed JSON: {e}")),
    };
    let Some(cur) = parse_semver(current_version) else {
        return UpdateCheckOutcome::InvalidManifest("Invalid current version".to_owned());
    };
    let Some(offered) = parse_semver(&manifest.version) else {
        return UpdateCheckOutcome::InvalidManifest(format!(
            "Invalid manifest version '{}'",
            manifest.version
        ));
    };
    if manifest.channel.trim().is_empty() {
        return UpdateCheckOutcome::InvalidManifest("Missing release channel".to_owned());
    }
    if let Some(exp) = expected_channel {
        if manifest.channel.trim() != exp.trim() {
            return UpdateCheckOutcome::InvalidManifest(format!(
                "Channel mismatch: expected '{exp}', got '{}'",
                manifest.channel
            ));
        }
    }
    if manifest.min_project_schema > max_supported_project_schema {
        return UpdateCheckOutcome::InvalidManifest(format!(
            "Unsupported project schema {} (max {})",
            manifest.min_project_schema, max_supported_project_schema
        ));
    }
    if !is_valid_hex(&manifest.sha256, 64) {
        return UpdateCheckOutcome::InvalidManifest(
            "SHA-256 digest must be 64 hex characters".to_owned(),
        );
    }
    if !is_valid_hex(&manifest.signature_hex, 128) {
        return UpdateCheckOutcome::InvalidManifest(
            "Detached signature field must be 128 hex characters".to_owned(),
        );
    }
    if let Some(payload) = payload_bytes {
        let actual_sha = compute_hashes(payload).sha256;
        if !actual_sha.eq_ignore_ascii_case(&manifest.sha256) {
            return UpdateCheckOutcome::InvalidManifest(
                "Payload SHA-256 mismatch against manifest".to_owned(),
            );
        }
    }
    if offered < cur {
        UpdateCheckOutcome::RejectedDowngrade {
            current: current_version.to_owned(),
            offered: manifest.version,
        }
    } else if offered == cur {
        UpdateCheckOutcome::UpToDate {
            current: current_version.to_owned(),
            signature_crypto_verified: false,
        }
    } else {
        UpdateCheckOutcome::UpdateAvailable {
            version: manifest.version,
            channel: manifest.channel,
            signature_crypto_verified: false,
        }
    }
}

/// Deterministic local synthetic payload bytes for offline updater verification.
pub fn synthetic_payload_bytes() -> &'static [u8] {
    b"kivituner-offline-preview-synthetic-payload-v0.1.16"
}

/// Deterministic local synthetic manifest fixture whose SHA-256 matches
/// [`synthetic_payload_bytes`] via `kivi_core::hash::compute_hashes`.
pub fn synthetic_up_to_date_manifest() -> String {
    let sig = "ab".repeat(64);
    let sha = compute_hashes(synthetic_payload_bytes()).sha256;
    format!(
        r#"{{"version":"{CURRENT_APP_VERSION}","channel":"{DEFAULT_PREVIEW_CHANNEL}","sha256":"{sha}","signature_hex":"{sig}","min_project_schema":1,"notes":"Synthetic local verification manifest"}}"#
    )
}

pub fn format_outcome(outcome: &UpdateCheckOutcome) -> String {
    match outcome {
        UpdateCheckOutcome::UpToDate {
            current,
            signature_crypto_verified: _,
        } => {
            format!(
                "Structure + SHA-256 valid (v{current}; signature NOT cryptographically verified offline; live updates disabled)"
            )
        }
        UpdateCheckOutcome::UpdateAvailable {
            version,
            channel,
            signature_crypto_verified: _,
        } => {
            format!(
                "Structure + SHA-256 valid for v{version} ({channel}; signature NOT cryptographically verified offline; live updates disabled)"
            )
        }
        UpdateCheckOutcome::RejectedDowngrade { current, offered } => {
            format!("Rejected downgrade: v{offered} < installed v{current}")
        }
        UpdateCheckOutcome::InvalidManifest(msg) => format!("Invalid manifest: {msg}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest_json(version: &str, channel: &str, sha256: &str, sig: &str, schema: u32) -> String {
        format!(
            r#"{{"version":"{version}","channel":"{channel}","sha256":"{sha256}","signature_hex":"{sig}","min_project_schema":{schema},"notes":"n"}}"#
        )
    }

    #[test]
    fn manifest_validator_handles_valid_uptodate_downgrade_and_corruption() {
        let payload = synthetic_payload_bytes();
        let sha = compute_hashes(payload).sha256;
        let sig = "34".repeat(64);

        let up = validate_local_manifest_and_payload(
            synthetic_up_to_date_manifest().as_bytes(),
            payload,
            CURRENT_APP_VERSION,
            DEFAULT_PREVIEW_CHANNEL,
            MAX_SUPPORTED_PROJECT_SCHEMA,
        );
        assert_eq!(
            up,
            UpdateCheckOutcome::UpToDate {
                current: CURRENT_APP_VERSION.to_owned(),
                signature_crypto_verified: false,
            }
        );
        assert!(format_outcome(&up).contains("NOT cryptographically verified"));

        let newer = manifest_json("0.2.0", "stable", &sha, &sig, 1);
        assert_eq!(
            validate_local_manifest_and_payload(
                newer.as_bytes(),
                payload,
                CURRENT_APP_VERSION,
                "stable",
                1
            ),
            UpdateCheckOutcome::UpdateAvailable {
                version: "0.2.0".to_owned(),
                channel: "stable".to_owned(),
                signature_crypto_verified: false,
            }
        );

        // 1. Tampered manifest SHA-256 against valid payload
        let tampered_manifest = manifest_json("0.2.0", "stable", &"12".repeat(32), &sig, 1);
        assert!(matches!(
            validate_local_manifest_and_payload(
                tampered_manifest.as_bytes(),
                payload,
                CURRENT_APP_VERSION,
                "stable",
                1
            ),
            UpdateCheckOutcome::InvalidManifest(_)
        ));

        // 2. Tampered payload bytes against valid manifest
        let mut bad_payload = payload.to_vec();
        bad_payload[0] ^= 0x01;
        assert!(matches!(
            validate_local_manifest_and_payload(
                newer.as_bytes(),
                &bad_payload,
                CURRENT_APP_VERSION,
                "stable",
                1
            ),
            UpdateCheckOutcome::InvalidManifest(_)
        ));

        // 3. Invalid signature format (wrong length / non-hex)
        let bad_sig = manifest_json("0.2.0", "stable", &sha, "zzzz", 1);
        assert!(matches!(
            validate_local_manifest_and_payload(
                bad_sig.as_bytes(),
                payload,
                CURRENT_APP_VERSION,
                "stable",
                1
            ),
            UpdateCheckOutcome::InvalidManifest(_)
        ));

        // 4. Channel mismatch
        assert!(matches!(
            validate_local_manifest_and_payload(
                newer.as_bytes(),
                payload,
                CURRENT_APP_VERSION,
                "beta",
                1
            ),
            UpdateCheckOutcome::InvalidManifest(_)
        ));

        // 5. Downgrade rejection
        let older = manifest_json("0.1.10", "stable", &sha, &sig, 1);
        assert!(matches!(
            validate_local_manifest_and_payload(
                older.as_bytes(),
                payload,
                CURRENT_APP_VERSION,
                "stable",
                1
            ),
            UpdateCheckOutcome::RejectedDowngrade { .. }
        ));

        // 6. Unsupported project schema
        let future_schema = manifest_json("0.2.0", "stable", &sha, &sig, 99);
        assert!(matches!(
            validate_local_manifest_and_payload(
                future_schema.as_bytes(),
                payload,
                CURRENT_APP_VERSION,
                "stable",
                1
            ),
            UpdateCheckOutcome::InvalidManifest(_)
        ));

        // 7. Oversized manifest
        let huge = vec![b' '; MAX_MANIFEST_BYTES + 1];
        assert!(matches!(
            validate_local_manifest_and_payload(&huge, payload, CURRENT_APP_VERSION, "stable", 1),
            UpdateCheckOutcome::InvalidManifest(_)
        ));

        // 8. Malformed JSON
        assert!(matches!(
            validate_local_manifest_and_payload(
                b"{broken",
                payload,
                CURRENT_APP_VERSION,
                "stable",
                1
            ),
            UpdateCheckOutcome::InvalidManifest(_)
        ));
    }
}
