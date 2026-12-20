//! Veci závislé od operačného systému: spúšťanie procesov bez okna, ukončenie procesov
//! spolu s aplikáciou, zabránenie spánku, voľné miesto na disku, dátumy súborov.

use std::fs::{FileTimes, OpenOptions};
use std::io;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::SystemTime;

/// Príkaz pre ffmpeg/ffprobe: bez konzolového okna a bez vstupu z klávesnice.
pub fn command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Zaradí proces do skupiny, ktorú systém ukončí spolu s aplikáciou (aj pri jej páde),
/// aby po nej neostal bežať ffmpeg.
pub fn adopt(child: &Child) {
    #[cfg(windows)]
    win::adopt(child);
    #[cfg(not(windows))]
    let _ = child;
}

/// Kým existuje, počítač nezaspí. Musí vzniknúť aj zaniknúť v tom istom vlákne.
pub struct KeepAwake(());

impl KeepAwake {
    pub fn new() -> Self {
        #[cfg(windows)]
        win::keep_awake(true);
        KeepAwake(())
    }
}

impl Default for KeepAwake {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for KeepAwake {
    fn drop(&mut self) {
        #[cfg(windows)]
        win::keep_awake(false);
    }
}

/// Voľné miesto (v bajtoch) na disku, kde leží `path`. `None`, ak sa nedá zistiť.
pub fn free_bytes(path: &Path) -> Option<u64> {
    #[cfg(windows)]
    {
        win::free_bytes(path)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}

/// Nastaví súboru dátum vytvorenia (kde to systém umožňuje) a dátum zmeny.
pub fn set_times(path: &Path, created: Option<SystemTime>, modified: Option<SystemTime>) -> io::Result<()> {
    let file = OpenOptions::new().write(true).open(path)?;
    let mut times = FileTimes::new();
    if let Some(m) = modified {
        times = times.set_modified(m);
    }
    #[cfg(windows)]
    if let Some(c) = created {
        use std::os::windows::fs::FileTimesExt;
        times = times.set_created(c);
    }
    #[cfg(not(windows))]
    let _ = created;
    file.set_times(times)
}

#[cfg(windows)]
mod win {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::AsRawHandle;
    use std::path::Path;
    use std::process::Child;
    use std::sync::OnceLock;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::Power::{
        SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED,
    };

    fn job() -> usize {
        static JOB: OnceLock<usize> = OnceLock::new();
        *JOB.get_or_init(|| unsafe {
            let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if handle.is_null() {
                return 0;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const core::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            handle as usize
        })
    }

    pub fn adopt(child: &Child) {
        let job = job();
        if job != 0 {
            unsafe {
                AssignProcessToJobObject(job as _, child.as_raw_handle() as _);
            }
        }
    }

    pub fn keep_awake(on: bool) {
        unsafe {
            if on {
                SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
            } else {
                SetThreadExecutionState(ES_CONTINUOUS);
            }
        }
    }

    pub fn free_bytes(path: &Path) -> Option<u64> {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let mut free: u64 = 0;
        let ok = unsafe {
            GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut())
        };
        if ok != 0 {
            Some(free)
        } else {
            None
        }
    }
}
