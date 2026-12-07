use mainframe_core::{MonitorInfo, Rect, WorkspaceProfile};
use std::ffi::c_void;
use std::mem::size_of;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_CLOAK, DWMWA_CLOAKED, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_DONOTROUND, DWMWCP_ROUND, DwmGetWindowAttribute, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GA_ROOT, GWL_EXSTYLE, GWL_STYLE, GW_OWNER, GetAncestor, GetClassNameW,
    GetCursorPos, GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowRect,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, HWND_TOP, IsHungAppWindow,
    IsIconic, IsWindow, IsWindowVisible, IsZoomed, SW_HIDE, SW_MAXIMIZE, SW_RESTORE,
    SW_SHOWNOACTIVATE, SWP_ASYNCWINDOWPOS, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOOWNERZORDER,
    SWP_NOZORDER, SWP_SHOWWINDOW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, ShowWindowAsync, WindowFromPoint, WS_CAPTION, WS_EX_CLIENTEDGE,
    WS_EX_DLGMODALFRAME, WS_EX_NOACTIVATE, WS_EX_STATICEDGE, WS_EX_TOOLWINDOW, WS_EX_WINDOWEDGE,
    WS_MAXIMIZE, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
};
use windows::core::{BOOL, PWSTR};

#[derive(Debug, Clone)]
pub struct DiscoveredWindow {
    pub hwnd: isize,
    pub title: String,
    pub class_name: String,
    pub process_name: String,
    pub rect: Rect,
    pub is_popup_or_dialog: bool,
}

/// Enumerates real top-level user windows using strict DWM & Win32 visibility filters.
pub fn enumerate_user_windows(ignore_hwnds: &[isize]) -> Vec<DiscoveredWindow> {
    struct Ctx<'a> {
        ignore: &'a [isize],
        out: Vec<DiscoveredWindow>,
    }

    let mut ctx = Ctx {
        ignore: ignore_hwnds,
        out: Vec::new(),
    };

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = unsafe { &mut *(lparam.0 as *mut Ctx<'_>) };
        let raw = hwnd.0 as isize;
        if ctx.ignore.contains(&raw) {
            return BOOL::from(true);
        }
        if let Some(win) = inspect_manageable_window(hwnd) {
            ctx.out.push(win);
        }
        BOOL::from(true)
    }

    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut ctx as *mut Ctx<'_> as isize));
    }

    ctx.out
}

pub fn inspect_manageable_window(hwnd: HWND) -> Option<DiscoveredWindow> {
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() || !IsWindowVisible(hwnd).as_bool() {
            return None;
        }
        if IsIconic(hwnd).as_bool() {
            return None;
        }

        // Exclude owned windows (child dialogs/toolbars)
        if let Ok(owner) = GetWindow(hwnd, GW_OWNER)
            && !owner.0.is_null()
        {
            return None;
        }

        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        if (ex_style & WS_EX_TOOLWINDOW.0) != 0 || (ex_style & WS_EX_NOACTIVATE.0) != 0 {
            return None;
        }

        // Skip DWM-cloaked system/suspended UWP windows
        let mut cloaked: u32 = 0;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut c_void,
            size_of::<u32>() as u32,
        );
        if cloaked != 0 {
            return None;
        }

        let class_name = get_class_name(hwnd);
        if matches!(
            class_name.as_str(),
            "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Progman"
                | "WorkerW"
                | "Windows.UI.Core.CoreWindow"
                | "MainframeOverlayBar"
        ) {
            return None;
        }

        let title = get_window_title(hwnd);
        if title.is_empty() {
            return None;
        }

        let mut rc = RECT::default();
        if GetWindowRect(hwnd, &mut rc).is_err() {
            return None;
        }
        let rect = Rect::new(rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top);
        if rect.width <= 40 || rect.height <= 40 {
            return None;
        }

        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let is_popup_or_dialog =
            (style & WS_POPUP.0) != 0 && (style & WS_THICKFRAME.0) == 0;
        let has_caption_or_frame = (style & (WS_CAPTION.0 | WS_THICKFRAME.0)) != 0;
        if !has_caption_or_frame && (style & WS_POPUP.0) != 0 {
            // Allow borderless fullscreen games to be detected separately, ignore tiny popups
            if rect.width < 640 || rect.height < 480 {
                return None;
            }
        }

        let process_name = get_process_name(hwnd);

        Some(DiscoveredWindow {
            hwnd: hwnd.0 as isize,
            title,
            class_name,
            process_name,
            rect,
            is_popup_or_dialog,
        })
    }
}

/// Detects exclusive or borderless fullscreen apps/games on a monitor so we can yield 240Hz VRR cleanly.
pub fn is_fullscreen_on_monitor(hwnd: HWND, monitor: &MonitorInfo) -> bool {
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() || !IsWindowVisible(hwnd).as_bool() {
            return false;
        }
        let mut rc = RECT::default();
        if GetWindowRect(hwnd, &mut rc).is_err() {
            return false;
        }
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let has_thick_frame = (style & WS_THICKFRAME.0) != 0;
        let maximized = (style & WS_MAXIMIZE.0) != 0;

        let covers_monitor = rc.left <= monitor.bounds.x
            && rc.top <= monitor.bounds.y
            && rc.right >= monitor.bounds.right()
            && rc.bottom >= monitor.bounds.bottom();

        covers_monitor && (!has_thick_frame || !maximized)
    }
}

pub fn get_cursor_pos() -> Option<(i32, i32)> {
    let mut pt = POINT::default();
    unsafe {
        if GetCursorPos(&mut pt).is_ok() {
            Some((pt.x, pt.y))
        } else {
            None
        }
    }
}

/// Returns the authoritative Win32 `HMONITOR` handle at physical screen point `(x, y)`.
pub fn get_monitor_id_at_point(x: i32, y: i32) -> Option<isize> {
    let hmon = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
    if hmon.0.is_null() {
        None
    } else {
        Some(hmon.0 as isize)
    }
}

/// Resolves the top-level owner window directly beneath `(x, y)`, skipping overlay handles.
pub fn get_root_window_at_point(x: i32, y: i32, ignore_hwnds: &[isize]) -> Option<isize> {
    unsafe {
        let child = WindowFromPoint(POINT { x, y });
        if child.0.is_null() {
            return None;
        }
        let root = GetAncestor(child, GA_ROOT);
        let hwnd = if root.0.is_null() { child } else { root };
        let raw = hwnd.0 as isize;
        if ignore_hwnds.contains(&raw) || !IsWindow(Some(hwnd)).as_bool() {
            None
        } else {
            Some(raw)
        }
    }
}

pub fn is_valid_hwnd(hwnd_raw: isize) -> bool {
    let hwnd = HWND(hwnd_raw as *mut c_void);
    unsafe { IsWindow(Some(hwnd)).as_bool() }
}

pub fn get_foreground_hwnd() -> Option<isize> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        None
    } else {
        Some(hwnd.0 as isize)
    }
}

pub fn focus_window(hwnd_raw: isize) {
    let hwnd = HWND(hwnd_raw as *mut c_void);
    unsafe {
        if IsWindow(Some(hwnd)).as_bool() {
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

#[derive(Debug, Clone)]
pub struct SavedFullscreenState {
    pub style: isize,
    pub ex_style: isize,
    pub rect: Rect,
    pub was_maximized: bool,
}

/// Forces a window into true edge-to-edge borderless fullscreen across `mon_bounds`.
pub fn enter_true_fullscreen(hwnd_raw: isize, mon_bounds: Rect) -> Option<SavedFullscreenState> {
    let hwnd = HWND(hwnd_raw as *mut c_void);
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() || IsHungAppWindow(hwnd).as_bool() {
            return None;
        }
        let was_maximized = IsZoomed(hwnd).as_bool();
        if was_maximized {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let mut rc = RECT::default();
        let rect = if GetWindowRect(hwnd, &mut rc).is_ok() {
            Rect::new(rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top)
        } else {
            mon_bounds
        };

        let strip_style =
            (WS_CAPTION.0 | WS_THICKFRAME.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0 | WS_SYSMENU.0)
                as isize;
        let strip_ex = (WS_EX_DLGMODALFRAME.0
            | WS_EX_WINDOWEDGE.0
            | WS_EX_CLIENTEDGE.0
            | WS_EX_STATICEDGE.0) as isize;

        let _ = SetWindowLongPtrW(hwnd, GWL_STYLE, style & !strip_style);
        let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex_style & !strip_ex);

        let no_round = DWMWCP_DONOTROUND.0 as u32;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &no_round as *const u32 as *const c_void,
            size_of::<u32>() as u32,
        );
        let no_border = COLORREF(0xFFFFFFFE);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &no_border as *const COLORREF as *const c_void,
            size_of::<COLORREF>() as u32,
        );

        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOP),
            mon_bounds.x,
            mon_bounds.y,
            mon_bounds.width,
            mon_bounds.height,
            SWP_FRAMECHANGED | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
        );
        let _ = SetForegroundWindow(hwnd);

        Some(SavedFullscreenState {
            style,
            ex_style,
            rect,
            was_maximized,
        })
    }
}

/// Restores original Win32 chrome, placement, and DWM corner/border styling after forced fullscreen.
pub fn exit_true_fullscreen(
    hwnd_raw: isize,
    saved: &SavedFullscreenState,
    profile: WorkspaceProfile,
    active_border_highlight: bool,
    focused: bool,
) {
    let hwnd = HWND(hwnd_raw as *mut c_void);
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() || IsHungAppWindow(hwnd).as_bool() {
            return;
        }
        let _ = SetWindowLongPtrW(hwnd, GWL_STYLE, saved.style);
        let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, saved.ex_style);
        let _ = SetWindowPos(
            hwnd,
            None,
            saved.rect.x,
            saved.rect.y,
            saved.rect.width,
            saved.rect.height,
            SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        if saved.was_maximized {
            let _ = ShowWindow(hwnd, SW_MAXIMIZE);
        }
        apply_dwm_focus_style(hwnd_raw, focused, profile, active_border_highlight);
    }
}

/// Safely moves/resizes a window asynchronously, restoring maximized windows cleanly
/// (so Chromium/Electron tab hit-testing stays aligned) and skipping hung/already-placed windows.
pub fn apply_window_rect(hwnd_raw: isize, rect: Rect) {
    let hwnd = HWND(hwnd_raw as *mut c_void);
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() || IsHungAppWindow(hwnd).as_bool() {
            return;
        }
        let zoomed = IsZoomed(hwnd).as_bool();
        if zoomed {
            let _ = ShowWindowAsync(hwnd, SW_RESTORE);
        } else {
            let mut rc = RECT::default();
            if GetWindowRect(hwnd, &mut rc).is_ok() {
                let cw = rc.right - rc.left;
                let ch = rc.bottom - rc.top;
                if (rc.left - rect.x).abs() <= 1
                    && (rc.top - rect.y).abs() <= 1
                    && (cw - rect.width).abs() <= 1
                    && (ch - rect.height).abs() <= 1
                {
                    return;
                }
            }
        }
        let _ = SetWindowPos(
            hwnd,
            None,
            rect.x,
            rect.y,
            rect.width,
            rect.height,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        );
    }
}

/// Hides or shows windows across virtual workspaces.
/// Tries `DWMWA_CLOAK` first (zero minimize / GPU state preserved), falling back to `ShowWindowAsync`.
pub fn set_window_workspace_visible(hwnd_raw: isize, visible: bool) {
    let hwnd = HWND(hwnd_raw as *mut c_void);
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return;
        }
        let cloak_val: u32 = if visible { 0 } else { 1 };
        let res = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CLOAK,
            &cloak_val as *const u32 as *const c_void,
            size_of::<u32>() as u32,
        );
        if res.is_err() {
            let cmd = if visible { SW_SHOWNOACTIVATE } else { SW_HIDE };
            let _ = ShowWindowAsync(hwnd, cmd);
        }
    }
}

/// Applies native Windows 11 DWM rounded corners + focus border tint (0 overlay overhead).
pub fn apply_dwm_focus_style(hwnd_raw: isize, focused: bool, profile: WorkspaceProfile, enabled: bool) {
    if !enabled {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut c_void);
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return;
        }
        let pref = DWMWCP_ROUND.0 as u32;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const u32 as *const c_void,
            size_of::<u32>() as u32,
        );

        // Smoked Graphite / Subtle Champagne COLORREF (0x00BBGGRR)
        let color = if focused {
            match profile {
                WorkspaceProfile::ForgeGaming => COLORREF(0x0073A3D2), // #D2A373 subtle champagne
                WorkspaceProfile::CloudInfra => COLORREF(0x00F7F5F5),  // #F5F5F7 cool off-white
            }
        } else {
            COLORREF(0x001D1817) // #17181D smoked graphite
        };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &color as *const COLORREF as *const c_void,
            size_of::<COLORREF>() as u32,
        );
    }
}

pub fn get_window_title(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len as usize) + 1];
        let written = GetWindowTextW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..written as usize])
    }
}

pub fn get_class_name(hwnd: HWND) -> String {
    unsafe {
        let mut buf = [0u16; 256];
        let written = GetClassNameW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..written as usize])
    }
}

pub fn get_process_name(hwnd: HWND) -> String {
    unsafe {
        let mut pid: u32 = 0;
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return String::new();
        }
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut buf = [0u16; 260];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        );
        let _ = windows::Win32::Foundation::CloseHandle(handle);
        if ok.is_ok() {
            let full = String::from_utf16_lossy(&buf[..size as usize]);
            full.rsplit('\\').next().unwrap_or(&full).to_string()
        } else {
            String::new()
        }
    }
}
