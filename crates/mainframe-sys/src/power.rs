//! Windows session/power actions, active audio output enumeration, and Desktop shell helpers.

use mainframe_core::AudioOutputDevice;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{HWND, PROPERTYKEY};
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender,
};
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToStringAlloc};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, STGM_READ,
};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, IsWindowVisible, SW_HIDE, SW_SHOW, ShowWindow,
};
use windows::core::{GUID, PCWSTR, w};

const PKEY_DEVICE_FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopItemKind {
    Folder,
    TextFile,
    PowerShellScript,
}

pub fn lock_workstation() {
    unsafe {
        let _ = LockWorkStation();
    }
}

pub fn sleep_system() {
    unsafe {
        let _ = SetSuspendState(0, 0, 0);
    }
}

pub fn restart_system() {
    let _ = std::process::Command::new("shutdown.exe")
        .args(["/r", "/t", "0"])
        .spawn();
}

pub fn shutdown_system() {
    let _ = std::process::Command::new("shutdown.exe")
        .args(["/s", "/t", "0"])
        .spawn();
}

pub fn open_windows_uri(uri: &str) {
    let _ = std::process::Command::new("explorer.exe").arg(uri).spawn();
}

pub fn open_task_manager() {
    let _ = std::process::Command::new("taskmgr.exe").spawn();
}

pub fn desktop_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Desktop"))
}

pub fn open_desktop_folder() {
    if let Some(dir) = desktop_dir() {
        let _ = std::process::Command::new("explorer.exe").arg(dir).spawn();
    } else {
        let _ = std::process::Command::new("explorer.exe").spawn();
    }
}

pub fn refresh_desktop() {
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
}

/// Toggles native Explorer Desktop icon visibility (`SHELLDLL_DefView`) safely.
/// Returns the resulting visibility state if Explorer's desktop host was present.
pub fn toggle_desktop_icons() -> Option<bool> {
    unsafe {
        if let Ok(progman) = FindWindowW(w!("Progman"), PCWSTR::null())
            && !progman.0.is_null()
            && let Ok(def_view) =
                FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), PCWSTR::null())
            && !def_view.0.is_null()
        {
            let currently_vis = IsWindowVisible(def_view).as_bool();
            let _ = ShowWindow(def_view, if currently_vis { SW_HIDE } else { SW_SHOW });
            return Some(!currently_vis);
        }

        let mut worker = HWND(std::ptr::null_mut());
        loop {
            match FindWindowExW(None, Some(worker), w!("WorkerW"), PCWSTR::null()) {
                Ok(w) if !w.0.is_null() => {
                    worker = w;
                    if let Ok(def_view) =
                        FindWindowExW(Some(w), None, w!("SHELLDLL_DefView"), PCWSTR::null())
                        && !def_view.0.is_null()
                    {
                        let currently_vis = IsWindowVisible(def_view).as_bool();
                        let _ =
                            ShowWindow(def_view, if currently_vis { SW_HIDE } else { SW_SHOW });
                        return Some(!currently_vis);
                    }
                }
                _ => break,
            }
        }
    }
    None
}

/// Creates a new file or folder on `%USERPROFILE%\Desktop` without overwriting existing entries.
pub fn create_desktop_item(kind: DesktopItemKind) -> std::io::Result<PathBuf> {
    let dir = desktop_dir()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "Missing USERPROFILE"))?;
    let (base, ext) = match kind {
        DesktopItemKind::Folder => ("Nouveau dossier", ""),
        DesktopItemKind::TextFile => ("Nouveau document", ".txt"),
        DesktopItemKind::PowerShellScript => ("Nouveau script", ".ps1"),
    };

    let mut target = dir.join(format!("{base}{ext}"));
    let mut n = 2usize;
    while target.exists() {
        target = dir.join(format!("{base} ({n}){ext}"));
        n += 1;
    }

    match kind {
        DesktopItemKind::Folder => std::fs::create_dir_all(&target)?,
        DesktopItemKind::TextFile => std::fs::write(&target, "")?,
        DesktopItemKind::PowerShellScript => {
            std::fs::write(&target, "# MAINFRAME PowerShell Script\r\n")?
        }
    }
    refresh_desktop();
    Ok(target)
}

/// Launches Windows Terminal (with fallback to `cmd.exe`) displaying the MAINFRAME Star ASCII banner.
pub fn launch_terminal_with_banner(cwd: Option<&Path>, wsl_default: bool) {
    let exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "mainframe.exe".to_string());
    let start_dir = cwd
        .and_then(|p| p.to_str())
        .map(|s| s.to_string())
        .or_else(|| desktop_dir().and_then(|d| d.to_str().map(|s| s.to_string())))
        .unwrap_or_else(|| r"C:\".to_string());

    if wsl_default {
        if std::process::Command::new("wt.exe")
            .args(["-d", &start_dir, "wsl.exe"])
            .spawn()
            .is_ok()
        {
            return;
        }
    }

    let cmd_line = format!("\"{exe}\" banner");
    if std::process::Command::new("wt.exe")
        .args(["-d", &start_dir, "cmd.exe", "/k", &cmd_line])
        .spawn()
        .is_ok()
    {
        return;
    }

    let _ = std::process::Command::new("cmd.exe")
        .current_dir(&start_dir)
        .args(["/k", &cmd_line])
        .spawn();
}

/// Enumerates active audio render endpoints so Control Center displays live outputs.
pub fn enumerate_audio_outputs() -> Vec<AudioOutputDevice> {
    let mut out = Vec::new();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(enumerator): windows::core::Result<IMMDeviceEnumerator> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return out;
        };

        let default_id = enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .ok()
            .and_then(|dev| read_device_id(&dev));

        let Ok(coll) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
            return out;
        };
        let count = coll.GetCount().unwrap_or(0);
        for idx in 0..count.min(6) {
            let Ok(dev) = coll.Item(idx) else {
                continue;
            };
            let Some(id) = read_device_id(&dev) else {
                continue;
            };
            let name = read_device_friendly_name(&dev).unwrap_or_else(|| format!("Audio Output {}", idx + 1));
            let is_default = default_id.as_deref() == Some(id.as_str());
            out.push(AudioOutputDevice {
                id,
                name,
                is_default,
            });
        }
    }
    out
}

unsafe fn read_device_id(dev: &IMMDevice) -> Option<String> {
    unsafe {
        let pwstr = dev.GetId().ok()?;
        let s = pwstr.to_string().ok();
        CoTaskMemFree(Some(pwstr.0.cast()));
        s
    }
}

unsafe fn read_device_friendly_name(dev: &IMMDevice) -> Option<String> {
    unsafe {
        let store = dev.OpenPropertyStore(STGM_READ).ok()?;
        let mut prop = store.GetValue(&PKEY_DEVICE_FRIENDLY_NAME).ok()?;
        let pwstr = PropVariantToStringAlloc(&prop).ok();
        let _ = PropVariantClear(&mut prop);
        let pwstr = pwstr?;
        let s = pwstr.to_string().ok();
        CoTaskMemFree(Some(pwstr.0.cast()));
        s
    }
}
