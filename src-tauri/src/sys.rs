//! Operating-system-specific things: spawning processes without a window, terminating processes
//! together with the application, preventing sleep, free disk space, file dates.

use std::fs::{FileTimes, OpenOptions};
use std::io;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::SystemTime;

/// A command for ffmpeg/ffprobe: no console window and no keyboard input.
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

/// Makes sure the process does not outlive the application, so that no ffmpeg is left running
/// behind it. Windows: a job object the system terminates with the application, even after a crash.
/// macOS and Linux: the process is remembered and `kill_adopted` ends it when the application quits;
/// after a crash ffmpeg finishes its temporary file, which the next scan deletes.
pub fn adopt(child: &Child) {
    #[cfg(windows)]
    win::adopt(child);
    #[cfg(unix)]
    unix::adopt(child.id());
    #[cfg(not(any(windows, unix)))]
    let _ = child;
}

/// The process has ended (and was waited for): forget it.
pub fn release(child: &Child) {
    #[cfg(unix)]
    unix::release(child.id());
    #[cfg(not(unix))]
    let _ = child;
}

/// Ends every adopted process that is still running. Called when the application quits.
pub fn kill_adopted() {
    #[cfg(unix)]
    unix::kill_adopted();
}

/// While it exists, the computer will not sleep. Must be created and dropped on the same thread.
pub struct KeepAwake {
    /// macOS: the `caffeinate` helper that holds the system awake
    #[cfg(target_os = "macos")]
    helper: Option<Child>,
}

impl KeepAwake {
    pub fn new() -> Self {
        #[cfg(windows)]
        win::keep_awake(true);
        KeepAwake {
            // -i: no idle sleep; -w: the helper quits by itself when this application ends
            #[cfg(target_os = "macos")]
            helper: Command::new("/usr/bin/caffeinate")
                .args(["-i", "-w", &std::process::id().to_string()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .ok(),
        }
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
        #[cfg(target_os = "macos")]
        if let Some(mut helper) = self.helper.take() {
            let _ = helper.kill();
            let _ = helper.wait();
        }
    }
}

/// Free space (in bytes) on the disk that holds `path`. `None` if it cannot be determined.
pub fn free_bytes(path: &Path) -> Option<u64> {
    #[cfg(windows)]
    {
        win::free_bytes(path)
    }
    #[cfg(unix)]
    {
        unix::free_bytes(path)
    }
    #[cfg(not(any(windows, unix)))]
    {
        let _ = path;
        None
    }
}

/// Sets the file's creation date (where the system allows it: Windows and macOS) and modification date.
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
    #[cfg(target_os = "macos")]
    if let Some(c) = created {
        use std::os::macos::fs::FileTimesExt;
        times = times.set_created(c);
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = created;
    file.set_times(times)
}

#[cfg(unix)]
mod unix {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;
    use std::sync::Mutex;

    static ADOPTED: Mutex<Vec<u32>> = Mutex::new(Vec::new());

    pub fn adopt(pid: u32) {
        ADOPTED.lock().unwrap().push(pid);
    }

    pub fn release(pid: u32) {
        ADOPTED.lock().unwrap().retain(|p| *p != pid);
    }

    pub fn kill_adopted() {
        for pid in ADOPTED.lock().unwrap().drain(..) {
            unsafe {
                libc::kill(pid as libc::pid_t, libc::SIGKILL);
            }
        }
    }

    pub fn free_bytes(path: &Path) -> Option<u64> {
        let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
        let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) } != 0 {
            return None;
        }
        // space available to an ordinary user, in bytes
        Some((stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64))
    }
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
