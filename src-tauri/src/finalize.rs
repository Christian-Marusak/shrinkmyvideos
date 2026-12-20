//! Kontrola nového videa a bezpečná výmena za originál.
//!
//! Originál sa zmaže až vtedy, keď nové video prešlo všetkými kontrolami a leží na svojom mieste.
//! Pri akejkoľvek chybe ostane originál nedotknutý.

use crate::encoder::output_ext;
use crate::probe::{probe, VideoInfo};
use crate::scanner::{ORIG_TAG, PART_TAG};
use crate::sys;
use crate::tools::Tools;
use std::fs;
use std::path::{Path, PathBuf};

/// Nové video musí mať najviac 90 % veľkosti originálu, inak sa zahodí.
pub const MAX_SIZE_RATIO: f64 = 0.9;
/// Najväčší dovolený rozdiel dĺžky nového videa a originálu (sekundy).
pub const MAX_DURATION_DIFF: f64 = 1.5;

/// Kde budú ležať súbory jedného videa.
#[derive(Clone, Debug)]
pub struct Plan {
    pub src: PathBuf,
    /// rozpracované nové video: `názov.hevcpart.mov`
    pub tmp: PathBuf,
    /// konečné miesto nového videa
    pub final_path: PathBuf,
    /// originál odložený počas výmeny: `názov.hevcorig.mov`
    pub backup: PathBuf,
    pub delete_original: bool,
}

impl Plan {
    pub fn new(src: &Path, delete_original: bool) -> Plan {
        let stem = src.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let src_ext = src.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default();
        let out_ext = output_ext(src);
        let final_name = if delete_original {
            format!("{stem}.{out_ext}")
        } else {
            format!("{stem}_HEVC.{out_ext}")
        };
        Plan {
            src: src.to_path_buf(),
            tmp: src.with_file_name(format!("{stem}{PART_TAG}.{out_ext}")),
            final_path: src.with_file_name(final_name),
            backup: src.with_file_name(format!("{stem}{ORIG_TAG}.{src_ext}")),
            delete_original,
        }
    }

    /// Cieľ už existuje a nie je to samotný originál – video sa preskočí.
    pub fn target_taken(&self) -> bool {
        self.final_path != self.src && self.final_path.exists()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Ok { in_bytes: u64, out_bytes: u64, deleted: bool },
    /// nové video nie je aspoň o 10 % menšie – zahodené, originál ostal
    NotSmaller { in_bytes: u64, out_bytes: u64 },
    /// `code`: ffmpeg_failed | verify_failed | source_missing | target_exists | swap_failed
    Error { code: &'static str, detail: String },
}

/// Iba pre testy: napodobní pád aplikácie v danom bode výmeny (bez upratania).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrashPoint {
    /// originál je už odložený, nové video ešte nie je na mieste
    AfterBackupRename,
    /// nové video je na mieste, odložený originál ešte nie je zmazaný
    AfterMove,
}

fn discard(tmp: &Path) {
    // Windows uvoľní súbor chvíľu po skončení ffmpeg
    for _ in 0..20 {
        if !tmp.exists() || fs::remove_file(tmp).is_ok() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Zmaže rozpracovaný súbor (po chybe alebo zastavení).
pub fn discard_partial(plan: &Plan) {
    discard(&plan.tmp);
}

enum SwapError {
    Io(std::io::Error),
    TargetExists,
    SimulatedCrash,
}

impl From<std::io::Error> for SwapError {
    fn from(e: std::io::Error) -> Self {
        SwapError::Io(e)
    }
}

fn swap(plan: &Plan, moved: &mut bool, crash: Option<CrashPoint>) -> Result<(), SwapError> {
    if plan.delete_original {
        // bezpečné poradie: originál odložiť -> nové video na jeho miesto -> až potom originál zmazať
        fs::rename(&plan.src, &plan.backup)?;
        if crash == Some(CrashPoint::AfterBackupRename) {
            return Err(SwapError::SimulatedCrash);
        }
        if plan.final_path.exists() {
            return Err(SwapError::TargetExists);
        }
        fs::rename(&plan.tmp, &plan.final_path)?;
        *moved = true;
        if crash == Some(CrashPoint::AfterMove) {
            return Err(SwapError::SimulatedCrash);
        }
        fs::remove_file(&plan.backup)?;
    } else {
        if plan.final_path.exists() {
            return Err(SwapError::TargetExists);
        }
        fs::rename(&plan.tmp, &plan.final_path)?;
        *moved = true;
    }
    Ok(())
}

/// Vráti originál na miesto, ak výmena zlyhala uprostred.
fn roll_back(plan: &Plan, moved: bool) {
    if plan.backup.exists() && !plan.src.exists() {
        let _ = fs::rename(&plan.backup, &plan.src);
    } else if plan.backup.exists() && moved && plan.final_path == plan.src {
        // nové video už leží na mieste originálu, ale odložený originál sa nepodarilo zmazať:
        // nové zahodíme a originál vrátime
        if fs::remove_file(&plan.final_path).is_ok() {
            let _ = fs::rename(&plan.backup, &plan.src);
        }
    }
    discard(&plan.tmp);
}

/// Skontroluje nové video a vymení ho za originál (alebo ho uloží vedľa ako `_HEVC`).
pub fn finalize(
    tools: &Tools,
    plan: &Plan,
    src_info: &VideoInfo,
    ffmpeg_ok: bool,
    stderr_tail: &str,
    crash: Option<CrashPoint>,
) -> Outcome {
    // 1. ffmpeg skončil bez chyby a súbor existuje
    if !ffmpeg_ok || !plan.tmp.exists() {
        discard(&plan.tmp);
        return Outcome::Error { code: "ffmpeg_failed", detail: stderr_tail.to_string() };
    }
    // 2. nový súbor sa dá prečítať, je v HEVC a sedí dĺžka
    let verified = match probe(tools, &plan.tmp) {
        Some(new) => new.codec == "hevc" && (new.duration - src_info.duration).abs() <= MAX_DURATION_DIFF,
        None => false,
    };
    if !verified {
        discard(&plan.tmp);
        return Outcome::Error { code: "verify_failed", detail: String::new() };
    }
    let Ok(src_meta) = fs::metadata(&plan.src) else {
        discard(&plan.tmp);
        return Outcome::Error { code: "source_missing", detail: String::new() };
    };
    let in_bytes = src_meta.len();
    let created = src_meta.created().ok();
    let modified = src_meta.modified().ok();
    let out_bytes = fs::metadata(&plan.tmp).map(|m| m.len()).unwrap_or(0);
    // 3. aspoň o 10 % menšie (už skomprimované videá z internetu sa prekódovaním zväčšujú)
    if out_bytes == 0 || out_bytes as f64 >= in_bytes as f64 * MAX_SIZE_RATIO {
        discard(&plan.tmp);
        return Outcome::NotSmaller { in_bytes, out_bytes };
    }
    // 4. výmena
    let mut moved = false;
    match swap(plan, &mut moved, crash) {
        Ok(()) => {}
        Err(SwapError::SimulatedCrash) => {
            return Outcome::Error { code: "simulated_crash", detail: String::new() };
        }
        Err(SwapError::TargetExists) => {
            roll_back(plan, moved);
            return Outcome::Error { code: "target_exists", detail: plan.final_path.to_string_lossy().to_string() };
        }
        Err(SwapError::Io(e)) => {
            roll_back(plan, moved);
            return Outcome::Error { code: "swap_failed", detail: e.to_string() };
        }
    }
    // 5. pôvodný dátum vytvorenia aj zmeny (nedá sa vrátiť späť, preto chyba tu nie je dôvod na zlyhanie)
    let _ = sys::set_times(&plan.final_path, created, modified);
    Outcome::Ok { in_bytes, out_bytes, deleted: plan.delete_original }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_names() {
        let p = Plan::new(Path::new("D:/a/P1000123.MOV"), true);
        assert_eq!(p.tmp, Path::new("D:/a/P1000123.hevcpart.MOV"));
        assert_eq!(p.final_path, Path::new("D:/a/P1000123.MOV"));
        assert_eq!(p.backup, Path::new("D:/a/P1000123.hevcorig.MOV"));

        let p = Plan::new(Path::new("D:/a/P1000123.MOV"), false);
        assert_eq!(p.final_path, Path::new("D:/a/P1000123_HEVC.MOV"));

        let p = Plan::new(Path::new("D:/a/00012.MTS"), true);
        assert_eq!(p.tmp, Path::new("D:/a/00012.hevcpart.mp4"));
        assert_eq!(p.final_path, Path::new("D:/a/00012.mp4"));
        assert_eq!(p.backup, Path::new("D:/a/00012.hevcorig.MTS"));

        let p = Plan::new(Path::new("D:/a/klip č1 (2).v2.mp4"), false);
        assert_eq!(p.final_path, Path::new("D:/a/klip č1 (2).v2_HEVC.mp4"));
    }
}
