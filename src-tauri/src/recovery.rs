//! Obnova po prerušenom behu (výpadok prúdu, odpojený disk, zatvorená aplikácia).
//!
//! - `.hevcpart` = nedokončené nové video → zmazať
//! - `.hevcorig` a súbor s pôvodným názvom chýba → vrátiť originál
//! - `.hevcorig` a súbor s pôvodným názvom existuje → iba nahlásiť, nič nemazať

use crate::scanner::{ScanResult, ORIG_TAG};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RecoveryKind {
    /// originál vrátený na pôvodné miesto
    RestoredOriginal,
    /// nedokončený súbor zmazaný
    DeletedPartial,
    /// ostal odložený originál aj súbor s pôvodným názvom – rozhodne používateľ
    LeftoverOriginal,
    /// obnova sa nepodarila (napr. disk iba na čítanie)
    Failed,
}

#[derive(Clone, Debug, Serialize)]
pub struct RecoveryAction {
    pub kind: RecoveryKind,
    pub path: String,
}

/// Cesta, na ktorej má ležať originál odloženého súboru (`a.hevcorig.mov` → `a.mov`).
pub fn original_path_of(backup: &Path) -> Option<PathBuf> {
    let name = backup.file_name()?.to_str()?;
    let lower = name.to_lowercase();
    let at = lower.find(ORIG_TAG)?;
    // značka je ASCII, takže pozícia v malých písmenách sedí len vtedy, keď sa dĺžka nezmenila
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
