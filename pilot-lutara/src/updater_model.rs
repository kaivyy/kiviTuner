//! Pure-Rust offline update-manifest validator with real Ed25519 Minisign verification (`PAR-32`).
//!
//! Performs zero network requests. Live GitHub downloads and automatic installation
//! remain disabled until production release-signing infrastructure is approved.
//!
//! The embedded public key below is a TEST-ONLY SYNTHETIC key generated solely for
//! offline verification testing. Never use it to trust production binaries.

use kivi_core::hash::compute_hashes;
use minisign_verify::{PublicKey, Signature};
use serde::Deserialize;

pub const CURRENT_APP_VERSION: &str = "0.1.16";
pub const DEFAULT_PREVIEW_CHANNEL: &str = "offline-preview";
pub const MAX_SUPPORTED_PROJECT_SCHEMA: u32 = 1;
pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;

/// TEST-ONLY SYNTHETIC PUBLIC KEY - NOT FOR PRODUCTION.
pub const TEST_ONLY_SYNTHETIC_PUBKEY_B64: &str =
    "RWRQL7n+st276tOI2Vgrygko4+6F3SbksOKV8GPSnsT+0Swb2T+xtPHj";

const TEST_ONLY_SIG_UP_TO_DATE: &str = "\
untrusted comment: signature from TEST-ONLY synthetic key\n\
RURQL7n+st276pcr6il+vBZn97cmkvtU3tE01X3Rgq0PFKdwyAn9eyryX7thzxx4lUzHD7fKSgvX9yQe6R/WLI9rK2Zm+MMH5Q4=\n\
trusted comment: synthetic:v0.1.16;channel:offline-preview;schema:1;test-only\n\
3usZu7hTtythl2feKz/nk63dY0aXYuCkvvYZAlMUWNBI2WMTI2HqBYjLhezbBbbiHmqrkPl9DY4W4kcG7XRTDg==";

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct UpdateManifest {
    pub version: String,
    pub channel: String,
    pub sha256: String,
    pub minisig: String,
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

/// Canonical domain-separated message signed by Minisign so tampering any manifest
/// field (version, channel, schema, or payload digest) fails cryptographic verification.
pub fn canonical_manifest_message(manifest: &UpdateManifest) -> Vec<u8> {
    format!(
        "kivituner-update-v1\nversion={}\nchannel={}\nmin_project_schema={}\nsha256={}\n",
        manifest.version.trim(),
        manifest.channel.trim(),
        manifest.min_project_schema,
        manifest.sha256.trim().to_ascii_lowercase()
    )
    .into_bytes()
}

/// Validates a locally staged manifest plus payload bytes using `kivi_core::hash::compute_hashes`
/// for SHA-256 verification and `minisign_verify` for real Ed25519 signature verification
/// against `pinned_pubkey_b64`. Fails closed on any missing/malformed/wrong key or signature.
pub fn validate_local_manifest_and_payload(
    json_bytes: &[u8],
    payload_bytes: &[u8],
    current_version: &str,
    expected_channel: &str,
    max_supported_project_schema: u32,
    pinned_pubkey_b64: &str,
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
    if manifest.channel.trim() != expected_channel.trim() {
        return UpdateCheckOutcome::InvalidManifest(format!(
            "Channel mismatch: expected '{expected_channel}', got '{}'",
            manifest.channel
        ));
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
    let actual_sha = compute_hashes(payload_bytes).sha256;
    if !actual_sha.eq_ignore_ascii_case(&manifest.sha256) {
        return UpdateCheckOutcome::InvalidManifest(
            "Payload SHA-256 mismatch against manifest".to_owned(),
        );
    }
    if pinned_pubkey_b64.trim().is_empty() {
        return UpdateCheckOutcome::InvalidManifest(
            "Missing pinned Ed25519 Minisign public key".to_owned(),
        );
    }
    let public_key = match PublicKey::from_base64(pinned_pubkey_b64.trim()) {
        Ok(pk) => pk,
        Err(e) => {
            return UpdateCheckOutcome::InvalidManifest(format!(
                "Invalid pinned Minisign public key: {e}"
            ));
        }
    };
    let signature = match Signature::decode(&manifest.minisig) {
        Ok(sig) => sig,
        Err(e) => {
            return UpdateCheckOutcome::InvalidManifest(format!(
                "Malformed Minisign signature: {e}"
            ));
        }
    };
    let canonical = canonical_manifest_message(&manifest);
    if let Err(e) = public_key.verify(&canonical, &signature, false) {
        return UpdateCheckOutcome::InvalidManifest(format!(
            "Ed25519 Minisign verification failed: {e}"
        ));
    }
    if offered < cur {
        UpdateCheckOutcome::RejectedDowngrade {
            current: current_version.to_owned(),
            offered: manifest.version,
        }
    } else if offered == cur {
        UpdateCheckOutcome::UpToDate {
            current: current_version.to_owned(),
            signature_crypto_verified: true,
        }
    } else {
        UpdateCheckOutcome::UpdateAvailable {
            version: manifest.version,
            channel: manifest.channel,
            signature_crypto_verified: true,
        }
    }
}

/// Deterministic local synthetic payload bytes for offline updater verification.
pub fn synthetic_payload_bytes() -> &'static [u8] {
    b"kivituner-offline-preview-synthetic-payload-v0.1.16"
}

/// Deterministic local synthetic manifest fixture signed with the TEST-ONLY synthetic Ed25519 key.
pub fn synthetic_up_to_date_manifest() -> String {
    let sha = compute_hashes(synthetic_payload_bytes()).sha256;
    serde_json::json!({
        "version": CURRENT_APP_VERSION,
        "channel": DEFAULT_PREVIEW_CHANNEL,
        "sha256": sha,
        "minisig": TEST_ONLY_SIG_UP_TO_DATE,
        "min_project_schema": MAX_SUPPORTED_PROJECT_SCHEMA,
        "notes": "Synthetic local Ed25519 Minisign verification manifest (test-only key)"
    })
    .to_string()
}

pub fn format_outcome(outcome: &UpdateCheckOutcome) -> String {
    match outcome {
        UpdateCheckOutcome::UpToDate {
            current,
            signature_crypto_verified: true,
        } => {
            format!(
                "Ed25519 Minisign verified (v{current}; synthetic test key; live updates disabled)"
            )
        }
        UpdateCheckOutcome::UpToDate {
            current,
            signature_crypto_verified: false,
        } => {
            format!(
                "Structure + SHA-256 valid (v{current}; signature NOT verified; live updates disabled)"
            )
        }
        UpdateCheckOutcome::UpdateAvailable {
            version,
            channel,
            signature_crypto_verified: true,
        } => {
            format!(
                "Ed25519 Minisign verified for v{version} ({channel}; synthetic test key; live updates disabled)"
            )
        }
        UpdateCheckOutcome::UpdateAvailable {
            version,
            channel,
            signature_crypto_verified: false,
        } => {
            format!(
                "Structure + SHA-256 valid for v{version} ({channel}; signature NOT verified; live updates disabled)"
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

    const WRONG_TEST_PUBKEY_B64: &str = "RWR/S70Hs+zV4qpSXp7k3tKPEltIryATiY+y0jTdnILb8uyd/b9zC/mO";

    const TEST_ONLY_SIG_UPDATE_AVAILABLE: &str = "\
untrusted comment: signature from TEST-ONLY synthetic key\n\
RURQL7n+st276nkWvg4PxYbVfzC1KUKs5wgB5wGs34LtxM6+ap0h5RbQbwbeUKwZr/2Y6axkso4+sNip5pLuKzI8KmUEU74VBwk=\n\
trusted comment: synthetic:v0.2.0;channel:stable;schema:1;test-only\n\
ITvgTWwpxMOJhyYZgjACwaZkXstDmyQ3VUHHkVWNCCMAUgklJXVq3OVkzDf3QVTbY3cF6obciknbAYQ779zNAA==";

    fn manifest_json(
        version: &str,
        channel: &str,
        sha256: &str,
        minisig: &str,
        schema: u32,
    ) -> String {
        serde_json::json!({
            "version": version,
            "channel": channel,
            "sha256": sha256,
            "minisig": minisig,
            "min_project_schema": schema,
            "notes": "synthetic"
        })
        .to_string()
    }

    #[test]
    fn manifest_validator_verifies_ed25519_minisig_and_fails_closed() {
        let payload = synthetic_payload_bytes();
        let sha = compute_hashes(payload).sha256;

        let up = validate_local_manifest_and_payload(
            synthetic_up_to_date_manifest().as_bytes(),
            payload,
            CURRENT_APP_VERSION,
            DEFAULT_PREVIEW_CHANNEL,
            MAX_SUPPORTED_PROJECT_SCHEMA,
            TEST_ONLY_SYNTHETIC_PUBKEY_B64,
        );
        assert_eq!(
            up,
            UpdateCheckOutcome::UpToDate {
                current: CURRENT_APP_VERSION.to_owned(),
                signature_crypto_verified: true,
            }
        );
        assert!(format_outcome(&up).contains("Ed25519 Minisign verified"));

        let newer = manifest_json("0.2.0", "stable", &sha, TEST_ONLY_SIG_UPDATE_AVAILABLE, 1);
        assert_eq!(
            validate_local_manifest_and_payload(
                newer.as_bytes(),
                payload,
                CURRENT_APP_VERSION,
                "stable",
                1,
                TEST_ONLY_SYNTHETIC_PUBKEY_B64,
            ),
            UpdateCheckOutcome::UpdateAvailable {
                version: "0.2.0".to_owned(),
                channel: "stable".to_owned(),
                signature_crypto_verified: true,
            }
        );

        // 1. Wrong public key fails closed.
        assert!(matches!(
            validate_local_manifest_and_payload(
                newer.as_bytes(),
                payload,
                CURRENT_APP_VERSION,
                "stable",
                1,
                WRONG_TEST_PUBKEY_B64,
            ),
            UpdateCheckOutcome::InvalidManifest(_)
        ));

        // 2. Missing / malformed public key fails closed.
        assert!(matches!(
            validate_local_manifest_and_payload(
                newer.as_bytes(),
                payload,
                CURRENT_APP_VERSION,
                "stable",
                1,
                "",
            ),
            UpdateCheckOutcome::InvalidManifest(_)
        ));
        assert!(matches!(
            validate_local_manifest_and_payload(
                newer.as_bytes(),
                payload,
                CURRENT_APP_VERSION,
                "stable",
                1,
                "not-a-valid-key",
            ),
            UpdateCheckOutcome::InvalidManifest(_)
        ));

        // 3. Tampered manifest signature fails closed.
        let tampered_sig = TEST_ONLY_SIG_UPDATE_AVAILABLE.replace("nkWvg4Px", "nkWvg4Py");
        let bad_sig_manifest = manifest_json("0.2.0", "stable", &sha, &tampered_sig, 1);
        assert!(matches!(
            validate_local_manifest_and_payload(
                bad_sig_manifest.as_bytes(),
                payload,
                CURRENT_APP_VERSION,
                "stable",
                1,
                TEST_ONLY_SYNTHETIC_PUBKEY_B64,
            ),
            UpdateCheckOutcome::InvalidManifest(_)
        ));

        // 4. Tampered manifest metadata (version bump without re-signing) fails closed.
        let tampered_ver =
            manifest_json("0.2.1", "stable", &sha, TEST_ONLY_SIG_UPDATE_AVAILABLE, 1);
        assert!(matches!(
            validate_local_manifest_and_payload(
                tampered_ver.as_bytes(),
                payload,
                CURRENT_APP_VERSION,
                "stable",
                1,
                TEST_ONLY_SYNTHETIC_PUBKEY_B64,
            ),
            UpdateCheckOutcome::InvalidManifest(_)
        ));

        // 5. Tampered payload bytes against valid manifest fail SHA-256 check.
        let mut bad_payload = payload.to_vec();
        bad_payload[0] ^= 0x01;
        assert!(matches!(
            validate_local_manifest_and_payload(
                newer.as_bytes(),
                &bad_payload,
                CURRENT_APP_VERSION,
                "stable",
                1,
                TEST_ONLY_SYNTHETIC_PUBKEY_B64,
            ),
            UpdateCheckOutcome::InvalidManifest(_)
        ));

        // 6. Channel mismatch rejected.
        assert!(matches!(
            validate_local_manifest_and_payload(
                newer.as_bytes(),
                payload,
                CURRENT_APP_VERSION,
                "beta",
                1,
                TEST_ONLY_SYNTHETIC_PUBKEY_B64,
            ),
            UpdateCheckOutcome::InvalidManifest(_)
        ));

        // 7. Downgrade rejection (even when validly signed for v0.1.16 against installed v0.2.0).
        assert!(matches!(
            validate_local_manifest_and_payload(
                synthetic_up_to_date_manifest().as_bytes(),
                payload,
                "0.2.0",
                DEFAULT_PREVIEW_CHANNEL,
                1,
                TEST_ONLY_SYNTHETIC_PUBKEY_B64,
            ),
            UpdateCheckOutcome::RejectedDowngrade { .. }
        ));

        // 8. Unsupported project schema rejected.
        let future_schema =
            manifest_json("0.2.0", "stable", &sha, TEST_ONLY_SIG_UPDATE_AVAILABLE, 99);
        assert!(matches!(
            validate_local_manifest_and_payload(
                future_schema.as_bytes(),
                payload,
                CURRENT_APP_VERSION,
                "stable",
                1,
                TEST_ONLY_SYNTHETIC_PUBKEY_B64,
            ),
            UpdateCheckOutcome::InvalidManifest(_)
        ));

        // 9. Oversized and malformed manifests rejected.
        let huge = vec![b' '; MAX_MANIFEST_BYTES + 1];
        assert!(matches!(
            validate_local_manifest_and_payload(
                &huge,
                payload,
                CURRENT_APP_VERSION,
                "stable",
                1,
                TEST_ONLY_SYNTHETIC_PUBKEY_B64,
            ),
            UpdateCheckOutcome::InvalidManifest(_)
        ));
        assert!(matches!(
            validate_local_manifest_and_payload(
                b"{broken",
                payload,
                CURRENT_APP_VERSION,
                "stable",
                1,
                TEST_ONLY_SYNTHETIC_PUBKEY_B64,
            ),
            UpdateCheckOutcome::InvalidManifest(_)
        ));
    }
}
