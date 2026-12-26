//! Pure-Rust offline update-manifest validator for packaging and updater readiness (`PAR-32`).
//!
//! Performs zero network requests. Live GitHub downloads and automatic installation stay
//! disabled until Phase 6C distribution approval and signature infrastructure are finalized.

use serde::Deserialize;

pub const CURRENT_APP_VERSION: &str = "0.1.16";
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
    UpToDate { current: String },
    UpdateAvailable { version: String, channel: String },
    RejectedDowngrade { current: String, offered: String },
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

/// Validates a synthetic or locally staged JSON update manifest with strict integrity checks.
/// Rejects oversized payloads, malformed JSON, invalid semver, missing/bad SHA-256 digests,
/// missing signature metadata, and downgrades.
pub fn validate_local_manifest(json_bytes: &[u8], current_version: &str) -> UpdateCheckOutcome {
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
    if !is_valid_hex(&manifest.sha256, 64) {
        return UpdateCheckOutcome::InvalidManifest(
            "SHA-256 digest must be 64 hex characters".to_owned(),
        );
    }
    if !is_valid_hex(&manifest.signature_hex, 128) {
        return UpdateCheckOutcome::InvalidManifest(
            "Detached Ed25519 signature metadata must be 128 hex characters".to_owned(),
        );
    }
    if offered < cur {
        UpdateCheckOutcome::RejectedDowngrade {
            current: current_version.to_owned(),
            offered: manifest.version,
        }
    } else if offered == cur {
        UpdateCheckOutcome::UpToDate {
            current: current_version.to_owned(),
        }
    } else {
        UpdateCheckOutcome::UpdateAvailable {
            version: manifest.version,
            channel: manifest.channel,
        }
    }
}

/// Deterministic local synthetic manifest fixture for offline updater UX qualification.
pub fn synthetic_up_to_date_manifest() -> String {
    let sig = "ab".repeat(64);
    let sha = "cd".repeat(32);
    format!(
        r#"{{"version":"{CURRENT_APP_VERSION}","channel":"offline-preview","sha256":"{sha}","signature_hex":"{sig}","min_project_schema":1,"notes":"Synthetic local verification manifest"}}"#
    )
}

pub fn format_outcome(outcome: &UpdateCheckOutcome) -> String {
    match outcome {
        UpdateCheckOutcome::UpToDate { current } => {
            format!("Synthetic check OK: v{current} up to date (offline, no network)")
        }
        UpdateCheckOutcome::UpdateAvailable { version, channel } => {
            format!("Synthetic manifest valid: v{version} ({channel}) staged (download disabled)")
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

    #[test]
    fn manifest_validator_handles_valid_uptodate_downgrade_and_corruption() {
        let up = validate_local_manifest(
            synthetic_up_to_date_manifest().as_bytes(),
            CURRENT_APP_VERSION,
        );
        assert_eq!(
            up,
            UpdateCheckOutcome::UpToDate {
                current: CURRENT_APP_VERSION.to_owned()
            }
        );

        let sha = "12".repeat(32);
        let sig = "34".repeat(64);
        let newer = format!(
            r#"{{"version":"0.2.0","channel":"stable","sha256":"{sha}","signature_hex":"{sig}","min_project_schema":1,"notes":"n"}}"#
        );
        assert_eq!(
            validate_local_manifest(newer.as_bytes(), CURRENT_APP_VERSION),
            UpdateCheckOutcome::UpdateAvailable {
                version: "0.2.0".to_owned(),
                channel: "stable".to_owned()
            }
        );

        let older = format!(
            r#"{{"version":"0.1.10","channel":"stable","sha256":"{sha}","signature_hex":"{sig}","min_project_schema":1,"notes":"n"}}"#
        );
        assert!(matches!(
            validate_local_manifest(older.as_bytes(), CURRENT_APP_VERSION),
            UpdateCheckOutcome::RejectedDowngrade { .. }
        ));

        let bad_sha = format!(
            r#"{{"version":"0.2.0","channel":"stable","sha256":"deadbeef","signature_hex":"{sig}","min_project_schema":1,"notes":"n"}}"#
        );
        assert!(matches!(
            validate_local_manifest(bad_sha.as_bytes(), CURRENT_APP_VERSION),
            UpdateCheckOutcome::InvalidManifest(_)
        ));
        assert!(matches!(
            validate_local_manifest(b"{broken", CURRENT_APP_VERSION),
            UpdateCheckOutcome::InvalidManifest(_)
        ));
    }
}
