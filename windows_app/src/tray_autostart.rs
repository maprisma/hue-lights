use std::sync::OnceLock;

#[cfg(windows)]
static INSTANCE_HANDLES: OnceLock<(isize, isize, [isize; 5])> = OnceLock::new();
#[cfg(windows)]
static WAKEUP_STARTED: OnceLock<()> = OnceLock::new();
#[cfg(windows)]
static SHOW_SIGNALED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(windows)]
static TAB_SIGNALED: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(-1);

/// Splits a Windows command line string respecting double quotes.
pub fn parse_cmdline(cmd: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    for ch in cmd.chars() {
        if ch == '"' {
            in_quotes = !in_quotes;
        } else if ch.is_whitespace() && !in_quotes {
            if !cur.is_empty() {
                args.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        args.push(cur);
    }
    args
}

fn normalize_exe_path(path: &std::path::Path) -> String {
    let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let s = resolved.to_string_lossy();
    let trimmed = s.strip_prefix(r"\\?\").unwrap_or(&s);
    trimmed.to_ascii_lowercase()
}

/// Checks that a Windows `Run` command line launches `expected_exe` with `--tray`.
pub fn cmdline_matches_tray_exe(cmd: &str, expected_exe: &std::path::Path) -> bool {
    let args = parse_cmdline(cmd);
    let Some(arg0) = args.first() else {
        return false;
    };
    if normalize_exe_path(std::path::Path::new(arg0)) != normalize_exe_path(expected_exe) {
        return false;
    }
    args.iter().skip(1).any(|a| a == "--tray")
}

#[cfg(windows)]
fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
pub fn activate_existing_instance(app_id: &str, start_in_tray: bool, requested_tab: Option<usize>) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::{CreateEventW, CreateMutexW, SetEvent};

    let show_name = to_wide(&format!("Local\\Maprisma.Show.{app_id}"));
    let mutex_name = to_wide(&format!("Local\\Maprisma.WinApp.{app_id}"));
    let mut tab_evts = [0isize; 5];
    for idx in 0..5 {
        let tname = to_wide(&format!("Local\\Maprisma.Tab.{app_id}.{idx}"));
        let ev = unsafe { CreateEventW(std::ptr::null(), 0, 0, tname.as_ptr()) };
        tab_evts[idx] = ev as isize;
    }

    unsafe {
        let show_evt = CreateEventW(std::ptr::null(), 0, 0, show_name.as_ptr());
        let mutex = CreateMutexW(std::ptr::null(), 0, mutex_name.as_ptr());
        if mutex.is_null() {
            if !show_evt.is_null() {
                CloseHandle(show_evt);
            }
            for ev in tab_evts {
                if ev != 0 {
                    CloseHandle(ev as _);
                }
            }
            return false;
        }
        if GetLastError() != ERROR_ALREADY_EXISTS {
            let _ = INSTANCE_HANDLES.set((mutex as isize, show_evt as isize, tab_evts));
            return false;
        }
        CloseHandle(mutex);
        if let Some(idx) = requested_tab {
            if idx < 5 && tab_evts[idx] != 0 {
                SetEvent(tab_evts[idx] as _);
            }
        }
        for ev in tab_evts {
            if ev != 0 {
                CloseHandle(ev as _);
            }
        }
        if !show_evt.is_null() {
            if !start_in_tray {
                SetEvent(show_evt);
            }
            CloseHandle(show_evt);
        }
        true
    }
}

#[cfg(not(windows))]
pub fn activate_existing_instance(_app_id: &str, _start_in_tray: bool, _requested_tab: Option<usize>) -> bool {
    false
}

#[cfg(windows)]
pub fn hwnd_is_hidden(hwnd: isize) -> bool {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible};
    if hwnd == 0 {
        return false;
    }
    unsafe {
        let h = hwnd as HWND;
        IsWindowVisible(h) == 0 || IsIconic(h) != 0
    }
}

#[cfg(not(windows))]
pub fn hwnd_is_hidden(_hwnd: isize) -> bool {
    false
}

#[cfg(windows)]
pub fn wake_hwnd_show(hwnd: isize) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsIconic, SetForegroundWindow, SetWindowPos, ShowWindow, HWND_TOP, SWP_NOMOVE,
        SWP_NOSIZE, SWP_SHOWWINDOW, SW_RESTORE, SW_SHOW,
    };
    if hwnd == 0 {
        return;
    }
    unsafe {
        let h = hwnd as HWND;
        if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
        } else {
            ShowWindow(h, SW_SHOW);
        }
        SetWindowPos(
            h,
            HWND_TOP,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        SetForegroundWindow(h);
    }
}

#[cfg(not(windows))]
pub fn wake_hwnd_show(_hwnd: isize) {}

#[cfg(windows)]
pub fn wake_hwnd_quit(hwnd: isize) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOWNA};
    if hwnd != 0 {
        unsafe {
            ShowWindow(hwnd as HWND, SW_SHOWNA);
        }
    }
}

#[cfg(not(windows))]
pub fn wake_hwnd_quit(_hwnd: isize) {}

#[cfg(windows)]
pub fn post_hwnd_close(hwnd: isize) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
    if hwnd != 0 {
        unsafe {
            PostMessageW(hwnd as HWND, WM_CLOSE, 0, 0);
        }
    }
}

#[cfg(not(windows))]
pub fn post_hwnd_close(_hwnd: isize) {}

#[cfg(windows)]
pub fn start_instance_wakeup_thread(hwnd: isize, ctx: egui::Context) {
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{WaitForMultipleObjects, INFINITE};

    if hwnd == 0 || WAKEUP_STARTED.set(()).is_err() {
        return;
    }
    let Some(&(_, show_evt, tab_evts)) = INSTANCE_HANDLES.get() else {
        return;
    };
    let _ = std::thread::Builder::new()
        .name("win-instance-wake".to_string())
        .spawn(move || {
            let mut handles: Vec<HANDLE> = Vec::with_capacity(6);
            let mut kinds: Vec<Option<usize>> = Vec::with_capacity(6);
            if show_evt != 0 {
                handles.push(show_evt as HANDLE);
                kinds.push(None);
            }
            for (idx, &ev) in tab_evts.iter().enumerate() {
                if ev != 0 {
                    handles.push(ev as HANDLE);
                    kinds.push(Some(idx));
                }
            }
            if handles.is_empty() {
                return;
            }
            loop {
                let rc = unsafe {
                    WaitForMultipleObjects(handles.len() as u32, handles.as_ptr(), 0, INFINITE)
                };
                if rc >= WAIT_OBJECT_0 && ((rc - WAIT_OBJECT_0) as usize) < handles.len() {
                    let slot = (rc - WAIT_OBJECT_0) as usize;
                    if let Some(tab_idx) = kinds[slot] {
                        TAB_SIGNALED.store(tab_idx as isize, Ordering::SeqCst);
                    } else {
                        SHOW_SIGNALED.store(true, Ordering::SeqCst);
                        wake_hwnd_show(hwnd);
                    }
                    ctx.request_repaint();
                } else {
                    break;
                }
            }
        });
}

#[cfg(not(windows))]
pub fn start_instance_wakeup_thread(_hwnd: isize, _ctx: egui::Context) {}

#[cfg(windows)]
pub fn poll_show_requested() -> (bool, Option<usize>) {
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::WaitForSingleObject;

    let mut show = SHOW_SIGNALED.swap(false, Ordering::SeqCst);
    let raw_tab = TAB_SIGNALED.swap(-1, Ordering::SeqCst);
    let mut tab = if raw_tab >= 0 { Some(raw_tab as usize) } else { None };

    if let Some(&(_, show_evt, tab_evts)) = INSTANCE_HANDLES.get() {
        for (idx, &ev) in tab_evts.iter().enumerate() {
            if ev != 0 && unsafe { WaitForSingleObject(ev as HANDLE, 0) } == WAIT_OBJECT_0 {
                tab = Some(idx);
            }
        }
        if show_evt != 0 && unsafe { WaitForSingleObject(show_evt as HANDLE, 0) } == WAIT_OBJECT_0 {
            show = true;
        }
    }
    (show, tab)
}

#[cfg(not(windows))]
pub fn poll_show_requested() -> (bool, Option<usize>) {
    (false, None)
}

/// Returns whether Task Manager's StartupApproved flag marks `bytes` as disabled.
pub fn is_startup_approved_bytes(bytes: &[u8]) -> bool {
    bytes.first().map(|b| (b & 0x01) == 0).unwrap_or(true)
}

#[cfg(windows)]
fn is_startup_approved(run_value: &str) -> bool {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
        REG_BINARY,
    };

    let subkey =
        to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
    let name = to_wide(run_value);
    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey)
            != ERROR_SUCCESS
        {
            return true;
        }
        let mut kind: u32 = 0;
        let mut bytes: u32 = 0;
        let rc = RegQueryValueExW(
            hkey,
            name.as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            std::ptr::null_mut(),
            &mut bytes,
        );
        if rc != ERROR_SUCCESS || kind != REG_BINARY || bytes == 0 {
            RegCloseKey(hkey);
            return true;
        }
        let mut buf = vec![0u8; bytes as usize];
        let mut out_bytes = bytes;
        let rc2 = RegQueryValueExW(
            hkey,
            name.as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            buf.as_mut_ptr(),
            &mut out_bytes,
        );
        RegCloseKey(hkey);
        if rc2 != ERROR_SUCCESS {
            return true;
        }
        is_startup_approved_bytes(&buf[..out_bytes as usize])
    }
}

#[cfg(windows)]
fn clear_startup_disabled(run_value: &str) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
    };

    if is_startup_approved(run_value) {
        return Ok(());
    }
    let subkey =
        to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
    let name = to_wide(run_value);
    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        let rc = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        );
        if rc != ERROR_SUCCESS {
            return Err(format!("RegOpenKeyExW failed: {rc}"));
        }
        let d_rc = RegDeleteValueW(hkey, name.as_ptr());
        RegCloseKey(hkey);
        if d_rc == ERROR_SUCCESS || d_rc == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(format!("RegDeleteValueW failed: {d_rc}"))
        }
    }
}

#[cfg(windows)]
pub fn has_run_entry(run_value: &str) -> bool {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_SZ,
    };

    let subkey = to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let name = to_wide(run_value);
    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey)
            != ERROR_SUCCESS
        {
            return false;
        }
        let mut kind: u32 = 0;
        let rc = RegQueryValueExW(
            hkey,
            name.as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        RegCloseKey(hkey);
        rc == ERROR_SUCCESS && kind == REG_SZ
    }
}

#[cfg(not(windows))]
pub fn has_run_entry(_run_value: &str) -> bool {
    false
}

#[cfg(windows)]
pub fn is_autostart_enabled(run_value: &str) -> bool {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_SZ,
    };

    if !is_startup_approved(run_value) {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let subkey = to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let name = to_wide(run_value);
    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey)
            != ERROR_SUCCESS
        {
            return false;
        }
        let mut kind: u32 = 0;
        let mut bytes: u32 = 0;
        let rc = RegQueryValueExW(
            hkey,
            name.as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            std::ptr::null_mut(),
            &mut bytes,
        );
        if rc != ERROR_SUCCESS || kind != REG_SZ || bytes < 2 {
            RegCloseKey(hkey);
            return false;
        }
        let mut buf = vec![0u16; (bytes as usize + 1) / 2];
        let mut out_bytes = bytes;
        let rc2 = RegQueryValueExW(
            hkey,
            name.as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            buf.as_mut_ptr() as *mut u8,
            &mut out_bytes,
        );
        RegCloseKey(hkey);
        if rc2 != ERROR_SUCCESS || kind != REG_SZ {
            return false;
        }
        let len = (out_bytes as usize / 2).min(buf.len());
        let nul = buf[..len].iter().position(|&c| c == 0).unwrap_or(len);
        let cmd = String::from_utf16_lossy(&buf[..nul]);
        cmdline_matches_tray_exe(&cmd, &exe)
    }
}

#[cfg(not(windows))]
pub fn is_autostart_enabled(_run_value: &str) -> bool {
    false
}

#[cfg(windows)]
pub fn set_autostart_enabled(run_value: &str, enabled: bool) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY,
        HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
    };

    let subkey = to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let name = to_wide(run_value);

    if enabled {
        let exe = std::env::current_exe().map_err(|e| format!("current_exe failed: {e}"))?;
        let cmd = format!("\"{}\" --tray", exe.display());
        if cmd.encode_utf16().count() >= 260 {
            return Err("autostart command exceeds 260 characters".to_string());
        }
        let wide = to_wide(&cmd);
        unsafe {
            let mut hkey: HKEY = std::ptr::null_mut();
            let rc = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                std::ptr::null(),
                &mut hkey,
                std::ptr::null_mut(),
            );
            if rc != ERROR_SUCCESS {
                return Err(format!("RegCreateKeyExW failed: {rc}"));
            }
            let rc2 = RegSetValueExW(
                hkey,
                name.as_ptr(),
                0,
                REG_SZ,
                wide.as_ptr() as *const u8,
                (wide.len() * 2) as u32,
            );
            RegCloseKey(hkey);
            if rc2 != ERROR_SUCCESS {
                return Err(format!("RegSetValueExW failed: {rc2}"));
            }
        }
        clear_startup_disabled(run_value)
    } else {
        unsafe {
            let mut hkey: HKEY = std::ptr::null_mut();
            let rc = RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_SET_VALUE,
                &mut hkey,
            );
            if rc == ERROR_FILE_NOT_FOUND {
                return Ok(());
            }
            if rc != ERROR_SUCCESS {
                return Err(format!("RegOpenKeyExW failed: {rc}"));
            }
            let rc2 = RegDeleteValueW(hkey, name.as_ptr());
            RegCloseKey(hkey);
            if rc2 == ERROR_SUCCESS || rc2 == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                Err(format!("RegDeleteValueW failed: {rc2}"))
            }
        }
    }
}

#[cfg(not(windows))]
pub fn set_autostart_enabled(_run_value: &str, _enabled: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn parse_cmdline_handles_quotes_and_spaces() {
        assert_eq!(
            parse_cmdline(r#""C:\Program Files\Lights\Maprisma-Lights.exe" --tray"#),
            vec![r"C:\Program Files\Lights\Maprisma-Lights.exe", "--tray"]
        );
    }

    #[test]
    fn cmdline_matches_tray_exe_checks_exe_and_flag() {
        let exe = Path::new(r"C:\Apps\Maprisma-Lights.exe");
        assert!(cmdline_matches_tray_exe(r#""C:\Apps\Maprisma-Lights.exe" --tray"#, exe));
        assert!(cmdline_matches_tray_exe(r#""c:\apps\maprisma-lights.exe" --tray"#, exe));
        assert!(!cmdline_matches_tray_exe(r#""C:\Other\Maprisma-Lights.exe" --tray"#, exe));
        assert!(!cmdline_matches_tray_exe(r#""C:\Apps\example--tray\Maprisma-Lights.exe""#, exe));
    }

    #[test]
    fn startup_approved_flags() {
        assert!(is_startup_approved_bytes(&[0x02, 0x00]));
        assert!(!is_startup_approved_bytes(&[0x03, 0x00]));
    }
}
