//! Ported from `ecu_engine_rust::flashing::recovery_journal`.
//!
//! Pure byte-level protocol logic: builders, parsers, encoders, state machines.
//! No I/O, no device access, no `unsafe`. Transport is the caller's concern.
//!
//! Verified by unit tests with hand-derived expectations. **Not** validated
//! against a physical ECU; no such claim is made.

use kivi_checksum::primitives::compute_crc32;

/// Status of the ECU flashing session recorded in journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JournalStage {
    Initialized,
    ErasingSectors,
    WritingBlocks,
    VerifyingChecksum,
    FlashCompleted,
    InterruptedAbnormally,
}

/// Persistent Flashing Recovery Checkpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlashRecoveryCheckpoint {
    pub target_ecm_id: String,
    pub target_rom_crc32: u32,
    pub total_rom_size: usize,
    pub active_sector_index: usize,
    pub bytes_written: usize,
    pub stage: JournalStage,
    pub timestamp_epoch_secs: u64,
}

/// Recovery Journal Manager.
pub struct RecoveryJournalManager {
    pub checkpoint: FlashRecoveryCheckpoint,
    pub is_recovery_mode_active: bool,
}

impl RecoveryJournalManager {
    pub fn new(target_ecm_id: &str, target_rom: &[u8]) -> Self {
        let crc = compute_crc32(target_rom);
        Self {
            checkpoint: FlashRecoveryCheckpoint {
                target_ecm_id: target_ecm_id.to_string(),
                target_rom_crc32: crc,
                total_rom_size: target_rom.len(),
                active_sector_index: 0,
                bytes_written: 0,
                stage: JournalStage::Initialized,
                timestamp_epoch_secs: 0,
            },
            is_recovery_mode_active: false,
        }
    }

    /// Record start of a sector erase.
    pub fn record_sector_erase_start(&mut self, sector_idx: usize, current_time_secs: u64) {
        self.checkpoint.stage = JournalStage::ErasingSectors;
        self.checkpoint.active_sector_index = sector_idx;
        self.checkpoint.timestamp_epoch_secs = current_time_secs;
    }

    /// Record successfully committed block bytes.
    pub fn record_block_written(&mut self, bytes_added: usize, current_time_secs: u64) {
        self.checkpoint.stage = JournalStage::WritingBlocks;
        self.checkpoint.bytes_written += bytes_added;
        self.checkpoint.timestamp_epoch_secs = current_time_secs;
    }

    /// Mark flash complete.
    pub fn mark_completed(&mut self) {
        self.checkpoint.stage = JournalStage::FlashCompleted;
    }

    /// Check if a previous interrupted session exists that needs recovery.
    pub fn is_recovery_required(&self) -> bool {
        match self.checkpoint.stage {
            JournalStage::ErasingSectors | JournalStage::WritingBlocks | JournalStage::InterruptedAbnormally => true,
            _ => false,
        }
    }

    /// Evaluate resume offset: Returns the exact byte position where flash can be safely resumed.
    pub fn compute_resume_offset(&self) -> usize {
        if self.is_recovery_required() {
            // Resume at the start of the interrupted sector or at written byte boundary
            self.checkpoint.bytes_written
        } else {
            0
        }
    }

    const JOURNAL_MAGIC: &'static [u8; 8] = b"KIVIJRN1";

    /// Serialize recovery checkpoint into binary stream for local NVRAM/disk cache.
    pub fn serialize_checkpoint(&self) -> Vec<u8> {
        let id_bytes = self.checkpoint.target_ecm_id.as_bytes();
        let mut buf = Vec::with_capacity(53 + id_bytes.len());
        buf.extend_from_slice(Self::JOURNAL_MAGIC);
        buf.extend_from_slice(&self.checkpoint.target_rom_crc32.to_be_bytes());
        buf.extend_from_slice(&(self.checkpoint.total_rom_size as u64).to_be_bytes());
        buf.extend_from_slice(&(self.checkpoint.active_sector_index as u64).to_be_bytes());
        buf.extend_from_slice(&(self.checkpoint.bytes_written as u64).to_be_bytes());
        buf.push(match self.checkpoint.stage {
            JournalStage::Initialized => 0,
            JournalStage::ErasingSectors => 1,
            JournalStage::WritingBlocks => 2,
            JournalStage::VerifyingChecksum => 3,
            JournalStage::FlashCompleted => 4,
            JournalStage::InterruptedAbnormally => 5,
        });
        buf.extend_from_slice(&self.checkpoint.timestamp_epoch_secs.to_be_bytes());
        let id_len = u32::try_from(id_bytes.len()).unwrap_or(u32::MAX);
        buf.extend_from_slice(&id_len.to_be_bytes());
        buf.extend_from_slice(&id_bytes[..id_len as usize]);
        let trailer_crc = compute_crc32(&buf);
        buf.extend_from_slice(&trailer_crc.to_be_bytes());
        buf
    }

    /// Deserialize recovery checkpoint from stream verifying an exact `target_ecm_id`.
    pub fn deserialize_checkpoint(bytes: &[u8], target_ecm_id: &str) -> Result<Self, &'static str> {
        Self::deserialize_checkpoint_any(bytes, Some(target_ecm_id))
    }

    /// Deserialize recovery checkpoint from stream with optional ECM ID check.
    pub fn deserialize_checkpoint_any(
        bytes: &[u8],
        expected_ecm_id: Option<&str>,
    ) -> Result<Self, &'static str> {
        if bytes.len() < 53 {
            return Err("Checkpoint buffer too short");
        }
        if &bytes[0..8] != Self::JOURNAL_MAGIC {
            return Err("Invalid recovery journal magic header");
        }
        let payload_end = bytes.len() - 4;
        let expected_crc = u32::from_be_bytes([
            bytes[payload_end],
            bytes[payload_end + 1],
            bytes[payload_end + 2],
            bytes[payload_end + 3],
        ]);
        if compute_crc32(&bytes[..payload_end]) != expected_crc {
            return Err("Recovery journal CRC32 verification failed");
        }

        let crc = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
        let rom_size = usize::try_from(u64::from_be_bytes([
            bytes[12], bytes[13], bytes[14], bytes[15], bytes[16], bytes[17], bytes[18], bytes[19],
        ]))
        .map_err(|_| "Checkpoint total_rom_size overflows platform usize")?;
        let sector_idx = usize::try_from(u64::from_be_bytes([
            bytes[20], bytes[21], bytes[22], bytes[23], bytes[24], bytes[25], bytes[26], bytes[27],
        ]))
        .map_err(|_| "Checkpoint active_sector_index overflows platform usize")?;
        let bytes_written = usize::try_from(u64::from_be_bytes([
            bytes[28], bytes[29], bytes[30], bytes[31], bytes[32], bytes[33], bytes[34], bytes[35],
        ]))
        .map_err(|_| "Checkpoint bytes_written overflows platform usize")?;
        if bytes_written > rom_size {
            return Err("Checkpoint bytes_written exceeds total_rom_size");
        }
        let stage = match bytes[36] {
            0 => JournalStage::Initialized,
            1 => JournalStage::ErasingSectors,
            2 => JournalStage::WritingBlocks,
            3 => JournalStage::VerifyingChecksum,
            4 => JournalStage::FlashCompleted,
            5 => JournalStage::InterruptedAbnormally,
            _ => return Err("Invalid recovery journal stage byte"),
        };
        let timestamp_epoch_secs = u64::from_be_bytes([
            bytes[37], bytes[38], bytes[39], bytes[40], bytes[41], bytes[42], bytes[43], bytes[44],
        ]);
        let id_len = u32::from_be_bytes([bytes[45], bytes[46], bytes[47], bytes[48]]) as usize;
        let id_end = 49usize
            .checked_add(id_len)
            .ok_or("Recovery journal ECM ID length overflow")?;
        if id_end != payload_end {
            return Err("Recovery journal ECM ID length mismatch");
        }
        let stored_ecm_id = std::str::from_utf8(&bytes[49..id_end])
            .map_err(|_| "Invalid UTF-8 in recovery journal ECM ID")?;
        if let Some(target_ecm_id) = expected_ecm_id {
            if stored_ecm_id != target_ecm_id {
                return Err("Recovery journal target_ecm_id mismatch");
            }
        }

        let mut mgr = Self {
            checkpoint: FlashRecoveryCheckpoint {
                target_ecm_id: stored_ecm_id.to_string(),
                target_rom_crc32: crc,
                total_rom_size: rom_size,
                active_sector_index: sector_idx,
                bytes_written,
                stage,
                timestamp_epoch_secs,
            },
            is_recovery_mode_active: false,
        };
        mgr.is_recovery_mode_active = mgr.is_recovery_required();
        Ok(mgr)
    }
}

impl RecoveryJournalManager {
    /// Atomically persists the binary recovery checkpoint with `sync_all` durability guarantees.
    pub fn save_to_path(&self, path: &std::path::Path) -> Result<(), String> {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| std::path::Path::new("."));
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create recovery journal directory {}: {e}", parent.display()))?;

        let bytes = self.serialize_checkpoint();
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("flash_recovery.journal");
        let tmp_path = parent.join(format!(".{file_name}.tmp.{}", std::process::id()));

        let write_result = (|| -> std::io::Result<()> {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(&tmp_path)?;
            f.write_all(&bytes)?;
            f.sync_all()?;
            drop(f);
            std::fs::rename(&tmp_path, path)?;
            if let Ok(dir_handle) = std::fs::File::open(parent) {
                let _ = dir_handle.sync_all();
            }
            Ok(())
        })();

        if let Err(err) = write_result {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(format!(
                "Failed to atomically write recovery journal {}: {err}",
                path.display()
            ));
        }
        Ok(())
    }

    /// Loads and strictly validates a persisted recovery checkpoint.
    ///
    /// Returns `Ok(None)` only when the file does not exist. Any corrupt header, CRC mismatch,
    /// truncated payload, or ECM ID mismatch hard-fails with `Err`.
    pub fn load_from_path(
        path: &std::path::Path,
        expected_ecm_id: Option<&str>,
    ) -> Result<Option<Self>, String> {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => {
                return Err(format!(
                    "Failed to read recovery journal {}: {e}",
                    path.display()
                ));
            }
        };
        Self::deserialize_checkpoint_any(&bytes, expected_ecm_id)
            .map(Some)
            .map_err(str::to_string)
    }

    /// Removes the persisted recovery journal file if present.
    pub fn remove_at_path(path: &std::path::Path) -> Result<(), String> {
        match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!(
                "Failed to remove recovery journal {}: {e}",
                path.display()
            )),
        }
    }

    /// Stores a unique, non-overwriting ROM backup in the vault using atomic `create_new` semantics.
    pub fn save_unique_backup_to_vault(
        dir: &std::path::Path,
        stem: &str,
        bytes: &[u8],
    ) -> Result<std::path::PathBuf, String> {
        use std::io::Write;
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("Failed to create backup vault {}: {e}", dir.display()))?;
        let sanitized: String = stem
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let base = if sanitized.is_empty() {
            "ecu_backup"
        } else {
            sanitized.as_str()
        };

        for idx in 1usize..=10_000 {
            let file_name = if idx == 1 {
                format!("{base}.bin")
            } else {
                format!("{base}_{idx}.bin")
            };
            let candidate = dir.join(file_name);
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&candidate)
            {
                Ok(mut f) => {
                    let write_res = f
                        .write_all(bytes)
                        .map_err(|e| {
                            format!("Failed writing backup vault file {}: {e}", candidate.display())
                        })
                        .and_then(|()| {
                            f.sync_all().map_err(|e| {
                                format!("Failed syncing backup vault file {}: {e}", candidate.display())
                            })
                        });
                    if let Err(err) = write_res {
                        drop(f);
                        let _ = std::fs::remove_file(&candidate);
                        return Err(err);
                    }
                    if let Ok(dir_handle) = std::fs::File::open(dir) {
                        let _ = dir_handle.sync_all();
                    }
                    return Ok(candidate);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => {
                    return Err(format!(
                        "Failed creating backup vault file {}: {e}",
                        candidate.display()
                    ));
                }
            }
        }

        Err(format!(
            "Exhausted unique backup filename attempts in {}",
            dir.display()
        ))
    }
}

#[cfg(test)]
mod io_tests {
    use super::*;

    fn temp_test_dir(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "kivi_recovery_journal_{tag}_{}_{}",
            std::process::id(),
            nanos
        ))
    }

    #[test]
    fn journal_save_load_roundtrip_and_corrupt_rejection() {
        let dir = temp_test_dir("roundtrip");
        let path = dir.join("active.journal");
        let rom = b"SIMOS18_TEST_ROM";
        let expected_crc = compute_crc32(rom);
        let mut mgr = RecoveryJournalManager::new("SIMOS18", rom);
        mgr.record_sector_erase_start(0, 1_700_000_000);
        mgr.save_to_path(&path).expect("save_to_path");

        let loaded = RecoveryJournalManager::load_from_path(&path, Some("SIMOS18"))
            .expect("load_from_path")
            .expect("journal present");
        assert!(loaded.is_recovery_mode_active);
        assert_eq!(loaded.checkpoint.target_rom_crc32, expected_crc);

        let mismatch = RecoveryJournalManager::load_from_path(&path, Some("MED17"));
        assert!(mismatch.is_err());

        let mut corrupt = std::fs::read(&path).expect("read journal");
        let last_idx = corrupt.len() - 1;
        corrupt[last_idx] ^= 0xFF;
        std::fs::write(&path, &corrupt).expect("write corrupt");
        assert!(RecoveryJournalManager::load_from_path(&path, Some("SIMOS18")).is_err());

        RecoveryJournalManager::remove_at_path(&path).expect("remove_at_path");
        assert!(
            RecoveryJournalManager::load_from_path(&path, None)
                .expect("missing returns None")
                .is_none()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_vault_never_overwrites_existing_files() {
        let dir = temp_test_dir("vault");
        let p1 = RecoveryJournalManager::save_unique_backup_to_vault(&dir, "MS41_01/test", b"STOCK1")
            .expect("backup 1");
        let p2 = RecoveryJournalManager::save_unique_backup_to_vault(&dir, "MS41_01/test", b"STOCK2")
            .expect("backup 2");
        let p3 = RecoveryJournalManager::save_unique_backup_to_vault(&dir, "MS41_01/test", b"STOCK3")
            .expect("backup 3");

        assert_ne!(p1, p2);
        assert_ne!(p2, p3);
        assert_eq!(std::fs::read(&p1).unwrap(), b"STOCK1");
        assert_eq!(std::fs::read(&p2).unwrap(), b"STOCK2");
        assert_eq!(std::fs::read(&p3).unwrap(), b"STOCK3");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
