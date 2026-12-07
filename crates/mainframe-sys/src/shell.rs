use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use tracing::{info, warn};
use windows::Win32::Foundation::{HWND, ERROR_FILE_NOT_FOUND};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, SW_HIDE, SW_SHOWNA, ShowWindow,
};
use windows::core::{PCWSTR, w};

static TASKBAR_HIDDEN_BY_US: AtomicBool = AtomicBool::new(false);

const WINLOGON_SUBKEY: PCWSTR = w!(r"Software\Microsoft\Windows NT\CurrentVersion\Winlogon");
const SHELL_VALUE: PCWSTR = w!("Shell");

#[derive(Debug, Clone)]
pub struct ShellStatus {
    pub custom_shell_configured: Option<String>,
    pub mode_label: &'static str,
}

/// RAII guard that hides the native Windows Taskbar on primary & secondary displays
/// and guarantees restoration on drop, panic, or termination.
pub struct TaskbarGuard {
    active: bool,
}

impl TaskbarGuard {
    pub fn acquire(hide_taskbar: bool) -> Self {
        if !hide_taskbar {
            return Self { active: false };
        }
        install_panic_restore_hook();
        set_taskbars_visible(false);
        TASKBAR_HIDDEN_BY_US.store(true, Ordering::SeqCst);
        info!("Hid Windows taskbars (crash-safe RAII guard armed)");
        Self { active: true }
    }

    pub fn restore_now() {
        if TASKBAR_HIDDEN_BY_US.swap(false, Ordering::SeqCst) {
            set_taskbars_visible(true);
            info!("Restored Windows taskbars");
        }
    }
}

impl Drop for TaskbarGuard {
    fn drop(&mut self) {
        if self.active {
            Self::restore_now();
        }
    }
}

fn install_panic_restore_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        TaskbarGuard::restore_now();
        prev(info);
    }));
}

fn set_taskbars_visible(visible: bool) {
    let cmd = if visible { SW_SHOWNA } else { SW_HIDE };
    unsafe {
        if let Ok(primary) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null())
            && !primary.0.is_null()
        {
            let _ = ShowWindow(primary, cmd);
        }
        let mut sec = HWND(std::ptr::null_mut());
        loop {
            match FindWindowExW(None, Some(sec), w!("Shell_SecondaryTrayWnd"), PCWSTR::null()) {
                Ok(found) if !found.0.is_null() => {
                    let _ = ShowWindow(found, cmd);
                    sec = found;
                }
                _ => break,
            }
        }
    }
}

pub fn query_shell_status() -> ShellStatus {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, WINLOGON_SUBKEY, Some(0), KEY_READ, &mut hkey).is_err() {
            return ShellStatus {
                custom_shell_configured: None,
                mode_label: "Default (explorer.exe)",
            };
        }
        let mut buf = vec![0u16; 512];
        let mut byte_len = (buf.len() * 2) as u32;
        let res = RegQueryValueExW(
            hkey,
            SHELL_VALUE,
            None,
            None,
            Some(buf.as_mut_ptr() as *mut u8),
            Some(&mut byte_len),
        );
        let _ = RegCloseKey(hkey);

        if res.is_err() || byte_len < 2 {
            return ShellStatus {
                custom_shell_configured: None,
                mode_label: "Default (explorer.exe)",
            };
        }
        let u16_len = (byte_len as usize / 2).saturating_sub(1);
        let val = String::from_utf16_lossy(&buf[..u16_len]);
        let is_mainframe = val.to_ascii_lowercase().contains("mainframe");
        ShellStatus {
            custom_shell_configured: Some(val),
            mode_label: if is_mainframe {
                "Mainframe User Shell"
            } else {
                "Custom User Shell"
            },
        }
    }
}

/// Safely configures HKCU Winlogon\Shell (user-scoped only) to launch Mainframe in Shell mode.
pub fn install_user_shell(exe_path: &Path) -> Result<(), String> {
    let cmd = format!("\"{}\" run --shell", exe_path.display());
    let mut wide: Vec<u16> = cmd.encode_utf16().collect();
    wide.push(0);

    unsafe {
        let mut hkey = HKEY::default();
        let res = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            WINLOGON_SUBKEY,
            Some(0),
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        );
        if res.is_err() {
            return Err(format!("RegCreateKeyExW failed: {:?}", res));
        }
        let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
        let set_res = RegSetValueExW(hkey, SHELL_VALUE, Some(0), REG_SZ, Some(bytes));
        let _ = RegCloseKey(hkey);
        if set_res.is_err() {
            return Err(format!("RegSetValueExW failed: {:?}", set_res));
        }
    }
    info!(%cmd, "Configured HKCU Winlogon\\Shell");
    Ok(())
}

/// Removes HKCU Winlogon\Shell override so Windows immediately falls back to explorer.exe.
pub fn restore_user_shell() -> Result<(), String> {
    unsafe {
        let mut hkey = HKEY::default();
        let res = RegOpenKeyExW(HKEY_CURRENT_USER, WINLOGON_SUBKEY, Some(0), KEY_WRITE, &mut hkey);
        if res.is_err() {
            return Ok(());
        }
        let del = RegDeleteValueW(hkey, SHELL_VALUE);
        let _ = RegCloseKey(hkey);
        if del.is_err() && del != ERROR_FILE_NOT_FOUND {
            warn!(?del, "RegDeleteValueW returned error");
            return Err(format!("RegDeleteValueW failed: {:?}", del));
        }
    }
    TaskbarGuard::restore_now();
    info!("Restored default explorer.exe shell");
    Ok(())
}

/// Launches explorer.exe on emergency recovery when running in Shell mode.
pub fn emergency_launch_explorer() {
    TaskbarGuard::restore_now();
    if let Err(err) = std::process::Command::new("explorer.exe").spawn() {
        warn!(?err, "Failed to spawn explorer.exe during emergency recovery");
    }
    let _ = restore_user_shell();
    let _ = std::mem::size_of::<*mut c_void>();
}
