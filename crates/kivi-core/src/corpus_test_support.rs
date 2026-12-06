use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Explicit execution state reported by corpus-dependent tests so neither
/// unconfigured environments nor broken paths can masquerade as passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorpusTestState {
    Pass,
    Fail,
    BlockedEnvironment,
    NotRunExternalCorpus,
    InvalidFixture,
}

impl CorpusTestState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Fail => "FAIL",
            Self::BlockedEnvironment => "BLOCKED_ENVIRONMENT",
            Self::NotRunExternalCorpus => "NOT_RUN_EXTERNAL_CORPUS",
            Self::InvalidFixture => "INVALID_FIXTURE",
        }
    }
}

/// Resolution result for an external corpus directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CorpusResolution {
    Available(PathBuf),
    NotConfigured,
}

/// Machine- and human-readable summary accounting emitted by corpus tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CorpusRunSummary {
    pub state: CorpusTestState,
    pub expected: usize,
    pub discovered: usize,
    pub valid: usize,
    pub executed: usize,
    pub skipped: usize,
    pub failed: usize,
    pub missing: usize,
    pub duplicate_rows_skipped: usize,
}

impl CorpusRunSummary {
    pub fn format_line(&self, suite: &str) -> String {
        format!(
            "[CORPUS_RESULT] suite={suite} state={} expected={} discovered={} valid={} executed={} skipped={} failed={} missing={} duplicate_rows_skipped={}",
            self.state.as_str(),
            self.expected,
            self.discovered,
            self.valid,
            self.executed,
            self.skipped,
            self.failed,
            self.missing,
            self.duplicate_rows_skipped
        )
    }
}

/// Resolve `ECU_MASTER_DB` strictly:
/// - If set and non-empty, the directory MUST exist (else panics with `BLOCKED_ENVIRONMENT`).
/// - If unset or empty, returns `CorpusResolution::NotConfigured`.
pub fn resolve_ecu_master_db_strict() -> CorpusResolution {
    let raw = std::env::var_os("ECU_MASTER_DB");
    resolve_ecu_master_db_from_raw(raw.as_deref(), None)
}

/// Resolve `ECU_MASTER_DB`, falling back to `fallback_dir` only when `ECU_MASTER_DB`
/// is unset or empty.
/// - If `ECU_MASTER_DB` is set and non-empty, its directory MUST exist (else panics
///   with `BLOCKED_ENVIRONMENT` — never falls back silently to another directory).
/// - If unset or empty and `fallback_dir` exists as a directory, returns `Available`.
/// - Otherwise returns `NotConfigured`.
pub fn resolve_ecu_master_db_with_fallback(fallback_dir: &Path) -> CorpusResolution {
    let raw = std::env::var_os("ECU_MASTER_DB");
    resolve_ecu_master_db_from_raw(raw.as_deref(), Some(fallback_dir))
}

/// Resolve `ECU_MASTER_DB` strictly from the environment with no hardcoded
/// local host fallback path.
pub fn resolve_ecu_master_db_or_local() -> CorpusResolution {
    resolve_ecu_master_db_strict()
}

/// Pure helper allowing unit tests to verify strict `ECU_MASTER_DB` resolution
/// without mutating process-wide environment variables.
pub fn resolve_ecu_master_db_from_raw(
    raw_env: Option<&OsStr>,
    fallback_dir: Option<&Path>,
) -> CorpusResolution {
    if let Some(raw) = raw_env {
        let trimmed = raw.to_string_lossy();
        let trimmed = trimmed.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if !p.is_dir() {
                panic!(
                    "BLOCKED_ENVIRONMENT: ECU_MASTER_DB is set to '{}' which does not exist or is not a directory",
                    p.display()
                );
            }
            return CorpusResolution::Available(p);
        }
    }
    if let Some(fb) = fallback_dir {
        if fb.is_dir() {
            return CorpusResolution::Available(fb.to_path_buf());
        }
    }
    CorpusResolution::NotConfigured
}

/// Normalize a test path (relative or `$ECU_MASTER_DB/...`) against `root`.
pub fn resolve_corpus_rel_path(root: &Path, path_or_rel: &str) -> PathBuf {
    let rel = path_or_rel
        .strip_prefix("$ECU_MASTER_DB/")
        .unwrap_or(path_or_rel);
    assert!(
        !rel.starts_with('/'),
        "INVALID_FIXTURE: non-corpus absolute path passed to resolve_corpus_rel_path: {path_or_rel}"
    );
    root.join(rel)
}

/// Require that a corpus file exists under `root`, panicking with `INVALID_FIXTURE`
/// instead of silently skipping when a mounted corpus is incomplete or stale.
pub fn require_corpus_file(root: &Path, path_or_rel: &str) -> PathBuf {
    let full = resolve_corpus_rel_path(root, path_or_rel);
    if !full.is_file() {
        panic!(
            "INVALID_FIXTURE: required corpus file is missing under '{}': {}",
            root.display(),
            full.display()
        );
    }
    full
}

/// Require that a repository fixture file (e.g. `manifest.json`) exists.
pub fn require_repo_fixture_file(path: &Path) -> &Path {
    if !path.is_file() {
        panic!(
            "INVALID_FIXTURE: required repository corpus fixture missing: {}",
            path.display()
        );
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn unset_or_empty_env_without_fallback_returns_not_configured() {
        assert_eq!(
            resolve_ecu_master_db_from_raw(None, None),
            CorpusResolution::NotConfigured
        );
        assert_eq!(
            resolve_ecu_master_db_from_raw(Some(OsStr::new("   ")), None),
            CorpusResolution::NotConfigured
        );
    }

    #[test]
    #[should_panic(expected = "BLOCKED_ENVIRONMENT")]
    fn explicit_missing_env_panics_blocked_environment_even_with_fallback() {
        let missing = Path::new("/tmp/kivituner_missing_corpus_999999");
        let existing_fallback = Path::new(env!("CARGO_MANIFEST_DIR"));
        let _ = resolve_ecu_master_db_from_raw(
            Some(missing.as_os_str()),
            Some(existing_fallback),
        );
    }

    #[test]
    fn existing_env_dir_takes_precedence_over_fallback() {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let src_dir = manifest_dir.join("src");
        let resolved =
            resolve_ecu_master_db_from_raw(Some(src_dir.as_os_str()), Some(manifest_dir));
        assert_eq!(resolved, CorpusResolution::Available(src_dir));
    }

    #[test]
    #[should_panic(expected = "INVALID_FIXTURE")]
    fn require_corpus_file_missing_panics_invalid_fixture() {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let _ = require_corpus_file(manifest_dir, "definitely_missing_rom_file.bin");
    }

    #[test]
    fn resolve_corpus_rel_path_normalizes_env_placeholder_prefix() {
        let root = Path::new("/mnt/custom_corpus");
        assert_eq!(
            resolve_corpus_rel_path(root, "$ECU_MASTER_DB/01_MOTO/test.bin"),
            PathBuf::from("/mnt/custom_corpus/01_MOTO/test.bin")
        );
        assert_eq!(
            resolve_corpus_rel_path(root, "02_CARS/test.ori"),
            PathBuf::from("/mnt/custom_corpus/02_CARS/test.ori")
        );
    }

    #[test]
    #[should_panic(expected = "INVALID_FIXTURE")]
    fn resolve_corpus_rel_path_rejects_foreign_absolute_paths() {
        let root = Path::new("/mnt/custom_corpus");
        let _ = resolve_corpus_rel_path(root, "/opt/foreign_corpus/other.s19");
    }

    #[test]
    fn summary_format_includes_all_accounting_counters() {
        let line = CorpusRunSummary {
            state: CorpusTestState::Pass,
            expected: 10,
            discovered: 10,
            valid: 10,
            executed: 10,
            skipped: 0,
            failed: 0,
            missing: 0,
            duplicate_rows_skipped: 2,
        }
        .format_line("demo_suite");
        assert!(line.contains("[CORPUS_RESULT]"));
        assert!(line.contains("suite=demo_suite"));
        assert!(line.contains("state=PASS"));
        assert!(line.contains("duplicate_rows_skipped=2"));
    }
}
