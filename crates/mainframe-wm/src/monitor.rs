use mainframe_core::{MonitorInfo, Rect};
use std::mem::size_of;
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplayMonitors, EnumDisplaySettingsW, GetMonitorInfoW,
    HDC, HMONITOR, MONITORINFOEXW,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
use windows::core::{BOOL, PCWSTR};

/// Enumerates all active physical/virtual monitors in Windows virtual desktop space,
/// preserving negative X/Y offsets, primary flag, orientation, DPI, and refresh rate.
pub fn enumerate_monitors() -> Vec<MonitorInfo> {
    let mut monitors: Vec<MonitorInfo> = Vec::new();
    let ptr = &mut monitors as *mut Vec<MonitorInfo>;

    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(monitor_enum_proc), LPARAM(ptr as isize));
    }

    // Primary first, then left-to-right by X coordinate for deterministic indexing.
    monitors.sort_by(|a, b| {
        b.is_primary
            .cmp(&a.is_primary)
            .then_with(|| a.bounds.x.cmp(&b.bounds.x))
            .then_with(|| a.bounds.y.cmp(&b.bounds.y))
    });

    monitors
}

unsafe extern "system" fn monitor_enum_proc(
    hmon: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let list = unsafe { &mut *(lparam.0 as *mut Vec<MonitorInfo>) };

    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;

    let ok = unsafe { GetMonitorInfoW(hmon, &mut info as *mut MONITORINFOEXW as *mut _) };
    if !ok.as_bool() {
        return BOOL::from(true);
    }

    let r = info.monitorInfo.rcMonitor;
    let w = info.monitorInfo.rcWork;

    let name_len = info
        .szDevice
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(info.szDevice.len());
    let device_name = String::from_utf16_lossy(&info.szDevice[..name_len]);

    let mut dpi_x: u32 = 96;
    let mut dpi_y: u32 = 96;
    unsafe {
        let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
    }

    let refresh_hz = query_refresh_rate(&info.szDevice);

    list.push(MonitorInfo {
        id: hmon.0 as isize,
        device_name,
        is_primary: (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0,
        bounds: Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top),
        work_area: Rect::new(w.left, w.top, w.right - w.left, w.bottom - w.top),
        dpi: dpi_x.max(96),
        refresh_hz,
    });

    BOOL::from(true)
}

fn query_refresh_rate(sz_device: &[u16; 32]) -> u32 {
    let mut dm = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    let ok = unsafe {
        EnumDisplaySettingsW(
            PCWSTR(sz_device.as_ptr()),
            ENUM_CURRENT_SETTINGS,
            &mut dm,
        )
    };
    if ok.as_bool() && dm.dmDisplayFrequency > 0 {
        dm.dmDisplayFrequency
    } else {
        60
    }
}
