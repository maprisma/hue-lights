//! Python runtime and script discovery + zero-race suspended Job Object management on Windows.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x08000000;
#[cfg(windows)]
const CREATE_SUSPENDED: u32 = 0x00000004;

#[derive(Clone, Debug)]
pub struct RuntimePaths {
    pub python_exe: PathBuf,
    pub scripts_dir: PathBuf,
    pub helper_script: PathBuf,
    pub mcp_script: PathBuf,
    pub capture_exe: Option<PathBuf>,
}

fn is_cargo_target_dir(dir: &Path) -> bool {
    let norm = dir.to_string_lossy().to_ascii_lowercase().replace('/', "\\");
    norm.contains(r"\windows_app\target\")
}

impl RuntimePaths {
    pub fn discover() -> Result<Self, String> {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .ok_or_else(|| "Unable to determine executable directory".to_string())?;

        // Packaged installations live alongside runtime/ or scripts/ next to Maprisma-Lights.exe.
        // Never fall back to arbitrary CWD or dev interpreters in an incomplete packaged install.
        let is_dev_tree = is_cargo_target_dir(&exe_dir) && std::env::var_os("HUE_LIGHTS_PACKAGED").is_none();
        let bundled_runtime = exe_dir.join("runtime");
        let bundled_scripts = exe_dir.join("scripts");
        let is_packaged = !is_dev_tree || bundled_runtime.exists() || bundled_scripts.exists();

        if is_packaged {
            if !bundled_scripts.join("hue-lights.py").is_file()
                || !bundled_scripts.join("hue_platform.py").is_file()
            {
                return Err("Incomplete Windows installation: missing scripts directory next to executable.".to_string());
            }
            let bundled_py = bundled_runtime.join("python").join("python.exe");
            if !bundled_py.is_file() {
                return Err("Incomplete Windows installation: missing runtime\\python\\python.exe.".to_string());
            }
            let capture = exe_dir.join("runtime").join("bin").join("maprisma-lights-capture.exe");
            return Ok(Self {
                python_exe: bundled_py,
                scripts_dir: bundled_scripts.clone(),
                helper_script: bundled_scripts.join("hue-lights.py"),
                mcp_script: bundled_scripts.join("hue-mcp.py"),
                capture_exe: capture.is_file().then_some(capture),
            });
        }

        // Source development inside windows_app/target/...
        let scripts_dir = find_dev_scripts_dir(&exe_dir)?;
        let python_exe = if let Some(custom) = std::env::var_os("MAPRISMA_LIGHTS_PYTHON") {
            let p = PathBuf::from(custom);
            if !p.is_file() {
                return Err(format!("MAPRISMA_LIGHTS_PYTHON does not exist: {}", p.display()));
            }
            p
        } else {
            find_dev_python().ok_or_else(|| {
                "Python 3 development runtime not found (set MAPRISMA_LIGHTS_PYTHON).".to_string()
            })?
        };
        let capture_exe = [
            exe_dir.join("maprisma-lights-capture.exe"),
            scripts_dir
                .parent()
                .map(|r| r.join("windows_app").join("target").join("x86_64-pc-windows-msvc").join("release").join("maprisma-lights-capture.exe"))
                .unwrap_or_default(),
        ]
        .into_iter()
        .find(|p| p.is_file());

        Ok(Self {
            python_exe,
            helper_script: scripts_dir.join("hue-lights.py"),
            mcp_script: scripts_dir.join("hue-mcp.py"),
            scripts_dir,
            capture_exe,
        })
    }

    pub fn spawn_helper(&self) -> Result<(Child, Option<JobGuard>), String> {
        let mut cmd = Command::new(&self.python_exe);
        cmd.arg("-I")
            .arg("-B")
            .arg("-X")
            .arg("utf8")
            .arg(&self.helper_script)
            .env("HUE_LIGHTS_SCRIPTS", &self.scripts_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Some(ref cap) = self.capture_exe {
            cmd.env("MAPRISMA_LIGHTS_CAPTURE", cap);
        }
        spawn_in_kill_job(cmd)
    }

    pub fn run_mcp(&self) -> i32 {
        let mut cmd = Command::new(&self.python_exe);
        cmd.arg("-I")
            .arg("-B")
            .arg("-X")
            .arg("utf8")
            .arg(&self.mcp_script)
            .env("HUE_LIGHTS_SCRIPTS", &self.scripts_dir)
            .stdin(Stdio::inherit())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit());

        match spawn_in_kill_job(cmd) {
            Ok((mut child, _job)) => match child.wait() {
                Ok(status) => status.code().unwrap_or(1),
                Err(_) => 1,
            },
            Err(e) => {
                eprintln!("maprisma-lights --mcp failed: {e}");
                1
            }
        }
    }
}

fn spawn_in_kill_job(mut cmd: Command) -> Result<(Child, Option<JobGuard>), String> {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
        use windows_sys::Win32::System::Threading::{OpenThread, ResumeThread, TerminateProcess, THREAD_SUSPEND_RESUME};

        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
        let child = cmd.spawn().map_err(|e| format!("Failed to start child process: {e}"))?;

        let job = match JobGuard::attach(&child) {
            Some(j) => j,
            None => {
                unsafe {
                    TerminateProcess(child.as_raw_handle() as HANDLE, 1);
                }
                return Err("Failed to assign child process to kill-on-close Job Object".to_string());
            }
        };

        // Resume primary thread via toolhelp/pid or wait: Rust std Child doesn't expose primary thread handle;
        // find thread of `child.id()` cleanly via CreateToolhelp32Snapshot? Even simpler:
        // Or attach JobGuard immediately OR spawn unsuspended ONLY fallback — wait: let's find first thread via Toolhelp32!
        let pid = child.id();
        let tid = find_first_thread_id(pid);
        let mut resumed = false;
        if let Some(tid) = tid {
            unsafe {
                let th = OpenThread(THREAD_SUSPEND_RESUME, 0, tid);
                if !th.is_null() {
                    if ResumeThread(th) != u32::MAX {
                        resumed = true;
                    }
                    CloseHandle(th);
                }
            }
        }
        if !resumed {
            unsafe {
                TerminateProcess(child.as_raw_handle() as HANDLE, 1);
            }
            return Err("Failed to resume child process after attaching Job Object".to_string());
        }
        Ok((child, Some(job)))
    }
    #[cfg(not(windows))]
    {
        let child = cmd.spawn().map_err(|e| format!("Failed to start child process: {e}"))?;
        Ok((child, None))
    }
}

#[cfg(windows)]
fn find_first_thread_id(pid: u32) -> Option<u32> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
    };

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snap == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut te: THREADENTRY32 = std::mem::zeroed();
        te.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
        let mut found = None;
        if Thread32First(snap, &mut te) != 0 {
            loop {
                if te.th32OwnerProcessID == pid {
                    found = Some(te.th32ThreadID);
                    break;
                }
                if Thread32Next(snap, &mut te) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        found
    }
}

fn find_dev_scripts_dir(exe_dir: &Path) -> Result<PathBuf, String> {
    if let Some(dir) = std::env::var_os("HUE_LIGHTS_SCRIPTS") {
        let p = PathBuf::from(dir);
        if p.join("hue-lights.py").is_file() && p.join("hue_platform.py").is_file() {
            return Ok(p);
        }
    }
    let mut cur = Some(exe_dir);
    for _ in 0..5 {
        if let Some(c) = cur {
            let cand = c.join("scripts");
            if cand.join("hue-lights.py").is_file() && cand.join("hue_platform.py").is_file() {
                return Ok(cand);
            }
            cur = c.parent();
        }
    }
    Err("Development scripts/hue-lights.py directory not found".to_string())
}

fn find_dev_python() -> Option<PathBuf> {
    let explicit = PathBuf::from(r"D:\DevTools\python-tools\tools\python.exe");
    if explicit.is_file() {
        return Some(explicit);
    }
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            for name in ["python.exe", "python3.exe"] {
                let cand = dir.join(name);
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }
    None
}

/// Non-inheritable Win32 Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
pub struct JobGuard {
    #[cfg(windows)]
    handle: isize,
}

impl JobGuard {
    #[cfg(windows)]
    pub fn attach(child: &Child) -> Option<Self> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };

        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return None;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            ) == 0
            {
                CloseHandle(job);
                return None;
            }
            if AssignProcessToJobObject(job, child.as_raw_handle() as HANDLE) == 0 {
                CloseHandle(job);
                return None;
            }
            Some(Self {
                handle: job as isize,
            })
        }
    }
}

#[cfg(windows)]
impl Drop for JobGuard {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
        if self.handle != 0 {
            unsafe {
                CloseHandle(self.handle as HANDLE);
            }
        }
    }
}
