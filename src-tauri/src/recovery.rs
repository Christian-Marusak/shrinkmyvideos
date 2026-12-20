//! Recovery after an interrupted run (power cut, disconnected disk, application closed).
//!
//! - `.hevcpart` = unfinished new video → delete it
//! - `.hevcorig` and the file with the original name is missing → restore the original
//! - `.hevcorig` and the file with the original name exists → only report it, delete nothing

use crate::scanner::{ScanResult, ORIG_TAG};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RecoveryKind {
    /// original restored to its original location
    RestoredOriginal,
    /// unfinished file deleted
    DeletedPartial,
    /// both the set-aside original and the file with the original name remain – the user decides
    LeftoverOriginal,
    /// recovery failed (e.g. read-only disk)
    Failed,
}

#[derive(Clone, Debug, Serialize)]
pub struct RecoveryAction {
    pub kind: RecoveryKind,
    pub path: String,
}

/// The path where the original of a set-aside file belongs (`a.hevcorig.mov` → `a.mov`).
pub fn original_path_of(backup: &Path) -> Option<PathBuf> {
    let name = backup.file_name()?.to_str()?;
    let lower = name.to_lowercase();
    let at = lower.find(ORIG_TAG)?;
    // the tag is ASCII, so the position in the lowercased name is valid only if the length did not change
    if lower.len() != name.len() {
        return None;
    }
    let restored = format!("{}{}", &name[..at], &name[at + ORIG_TAG.len()..]);
    Some(backup.with_file_name(restored))
}

pub fn recover(scan: &ScanResult) -> Vec<RecoveryAction> {
    let mut actions = Vec::new();
    for backup in &scan.origs {
        let shown = backup.to_string_lossy().to_string();
        let Some(original) = original_path_of(backup) else {
            actions.push(RecoveryAction { kind: RecoveryKind::LeftoverOriginal, path: shown });
            continue;
        };
        if original.exists() {
            actions.push(RecoveryAction { kind: RecoveryKind::LeftoverOriginal, path: shown });
        } else {
            let kind = match fs::rename(backup, &original) {
                Ok(()) => RecoveryKind::RestoredOriginal,
                Err(_) => RecoveryKind::Failed,
            };
            actions.push(RecoveryAction { kind, path: original.to_string_lossy().to_string() });
        }
    }
    for part in &scan.parts {
        let kind = match fs::remove_file(part) {
            Ok(()) => RecoveryKind::DeletedPartial,
            Err(_) => RecoveryKind::Failed,
        };
        actions.push(RecoveryAction { kind, path: part.to_string_lossy().to_string() });
    }
    actions
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_name_from_backup() {
        assert_eq!(original_path_of(Path::new("d/P100.hevcorig.MOV")).unwrap(), Path::new("d/P100.MOV"));
        assert_eq!(original_path_of(Path::new("d/klip č1.hevcorig.mts")).unwrap(), Path::new("d/klip č1.mts"));
        assert!(original_path_of(Path::new("d/P100.MOV")).is_none());
    }
}
