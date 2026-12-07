use mainframe_core::Rect;
use std::ffi::c_void;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, DeleteObject, HRGN, RGN_OR, SetWindowRgn};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, GWL_EXSTYLE,
    GetCursorPos, GetForegroundWindow, GetWindowLongPtrW, HWND_TOPMOST, IDC_ARROW, IsWindow,
    LoadCursorW, RegisterClassExW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, WM_CHAR, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEWHEEL, WM_NCHITTEST, WM_RBUTTONDOWN, WM_RBUTTONUP, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{Interface, PCWSTR, w};

const OVERLAY_CLASS: PCWSTR = w!("MainframeOverlayBar");
const CONTEXT_CLASS: PCWSTR = w!("MainframeContextMenu");
static CLASS_REGISTERED: std::sync::Once = std::sync::Once::new();
static CONTEXT_CLASS_REGISTERED: std::sync::Once = std::sync::Once::new();

#[derive(Debug, Clone)]
pub enum RawOverlayEvent {
    LeftClick { hwnd: isize, x: f32, y: f32 },
    LeftRelease { hwnd: isize },
    RightClick { hwnd: isize, x: f32, y: f32 },
    Wheel { hwnd: isize, x: f32, y: f32, delta: i16 },
    KeyDown { vk: u16 },
    CharInput { ch: char },
    FocusLost,
}

pub struct DCompWindow {
    pub monitor_id: isize,
    pub hwnd: HWND,
    pub bounds: Rect,
    pub scale: f32,
    pub dcomp_device: IDCompositionDevice,
    pub dcomp_target: IDCompositionTarget,
    pub dcomp_visual: IDCompositionVisual,
    interactive_focus: bool,
    prev_foreground: Option<HWND>,
    visible: bool,
    last_rgn_rects: Vec<Rect>,
    rgn_full_window: bool,
}

impl DCompWindow {
    pub fn create(
        monitor_id: isize,
        monitor_bounds: Rect,
        scale: f32,
        envelope_logical_h: i32,
    ) -> Result<Self, String> {
        let envelope_h = ((envelope_logical_h as f32) * scale).round() as i32;
        let bounds = Rect::new(
            monitor_bounds.x,
            monitor_bounds.y,
            monitor_bounds.width,
            envelope_h,
        );
        Self::create_with_class(monitor_id, bounds, scale, false, true)
    }

    pub fn create_popup(bounds: Rect, scale: f32) -> Result<Self, String> {
        Self::create_with_class(0, bounds, scale, true, false)
    }

    fn create_with_class(
        monitor_id: isize,
        bounds: Rect,
        scale: f32,
        is_context_popup: bool,
        initially_visible: bool,
    ) -> Result<Self, String> {
        let class = if is_context_popup {
            ensure_context_class()?;
            CONTEXT_CLASS
        } else {
            ensure_window_class()?;
            OVERLAY_CLASS
        };

        let ex_style = WS_EX_NOREDIRECTIONBITMAP
            | WS_EX_TOOLWINDOW
            | WS_EX_TOPMOST
            | WS_EX_NOACTIVATE;

        let hwnd = unsafe {
            let hinstance =
                GetModuleHandleW(None).map_err(|e| format!("GetModuleHandleW: {e}"))?;
            CreateWindowExW(
                ex_style,
                class,
                w!("Mainframe Liquid Layer"),
                WS_POPUP,
                bounds.x,
                bounds.y,
                bounds.width,
                bounds.height,
                None,
                None,
                Some(hinstance.into()),
                None,
            )
            .map_err(|e| format!("CreateWindowExW: {e}"))?
        };

        // Start with an empty click-through HRGN so transparent gaps never eat browser clicks at startup.
        unsafe {
            let empty = CreateRectRgn(0, 0, 0, 0);
            if !empty.0.is_null() {
                let _ = SetWindowRgn(hwnd, Some(empty), false);
            }
        }

        let dcomp_device: IDCompositionDevice = unsafe {
            DCompositionCreateDevice(None).map_err(|e| format!("DCompositionCreateDevice: {e}"))?
        };
        let dcomp_target = unsafe {
            dcomp_device
                .CreateTargetForHwnd(hwnd, true)
                .map_err(|e| format!("CreateTargetForHwnd: {e}"))?
        };
        let dcomp_visual = unsafe {
            dcomp_device
                .CreateVisual()
                .map_err(|e| format!("CreateVisual: {e}"))?
        };

        unsafe {
            dcomp_target
                .SetRoot(&dcomp_visual)
                .map_err(|e| format!("SetRoot: {e}"))?;
            dcomp_device
                .Commit()
                .map_err(|e| format!("Commit: {e}"))?;
            if initially_visible {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }

        Ok(Self {
            monitor_id,
            hwnd,
            bounds,
            scale,
            dcomp_device,
            dcomp_target,
            dcomp_visual,
            interactive_focus: false,
            prev_foreground: None,
            visible: initially_visible,
            last_rgn_rects: Vec::new(),
            rgn_full_window: false,
        })
    }

    pub fn move_to(&mut self, x: i32, y: i32) {
        if self.bounds.x == x && self.bounds.y == y {
            return;
        }
        self.bounds.x = x;
        self.bounds.y = y;
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    pub fn visual_raw(&self) -> *mut c_void {
        self.dcomp_visual.as_raw()
    }

    pub fn commit(&self) {
        unsafe {
            let _ = self.dcomp_device.Commit();
        }
    }

    pub fn set_visible(&mut self, visible: bool) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        unsafe {
            let _ = ShowWindow(self.hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }

    /// Enables or disables keyboard focus for the Spotlight Command Palette.
    pub fn set_interactive_focus(&mut self, active: bool) {
        if self.interactive_focus == active {
            return;
        }
        self.interactive_focus = active;
        unsafe {
            let cur = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            if active {
                let fg = GetForegroundWindow();
                if !fg.0.is_null() && fg != self.hwnd {
                    self.prev_foreground = Some(fg);
                }
                let next = cur & !(WS_EX_NOACTIVATE.0 as isize);
                let _ = SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, next);
                let _ = SetWindowPos(
                    self.hwnd,
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
                let _ = SetWindowRgn(self.hwnd, None, false);
                self.rgn_full_window = true;
                self.last_rgn_rects.clear();
                let _ = SetForegroundWindow(self.hwnd);
            } else {
                let next = cur | (WS_EX_NOACTIVATE.0 as isize);
                let _ = SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, next);
                let _ = SetWindowPos(
                    self.hwnd,
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
                self.rgn_full_window = false;
                self.sync_window_region(&[], 0);
                if let Some(prev) = self.prev_foreground.take()
                    && IsWindow(Some(prev)).as_bool()
                {
                    let _ = SetForegroundWindow(prev);
                }
            }
        }
    }

    /// Updates exact Win32 `HRGN` masks around floating capsules/menus so all gaps & areas
    /// beneath the top bars pass clicks straight through at kernel speed (even without WS_EX_LAYERED).
    pub fn update_hit_test(&mut self, hit_rects: &[Rect]) -> Option<(f32, f32)> {
        if !self.visible {
            return None;
        }
        let shadow_pad = (5.0 * self.scale).round() as i32;
        self.sync_window_region(hit_rects, shadow_pad);

        let mut pt = POINT::default();
        unsafe {
            if GetCursorPos(&mut pt).is_err() {
                return None;
            }
        }
        if !self.bounds.contains(pt.x, pt.y) {
            return None;
        }

        let lx = (pt.x - self.bounds.x) as f32;
        let ly = (pt.y - self.bounds.y) as f32;
        if self.interactive_focus || hit_rects.iter().any(|r| r.contains(lx as i32, ly as i32)) {
            Some((lx, ly))
        } else {
            None
        }
    }

    fn sync_window_region(&mut self, rects: &[Rect], pad_px: i32) {
        if self.interactive_focus {
            if !self.rgn_full_window {
                unsafe {
                    let _ = SetWindowRgn(self.hwnd, None, false);
                }
                self.rgn_full_window = true;
                self.last_rgn_rects.clear();
            }
            return;
        }

        let mut padded: Vec<Rect> = rects
            .iter()
            .filter(|r| r.width > 0 && r.height > 0)
            .map(|r| {
                let x0 = (r.x - pad_px).clamp(0, self.bounds.width);
                let y0 = (r.y - pad_px).clamp(0, self.bounds.height);
                let x1 = (r.right() + pad_px).clamp(0, self.bounds.width);
                let y1 = (r.bottom() + pad_px).clamp(0, self.bounds.height);
                Rect::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0))
            })
            .filter(|r| r.width > 0 && r.height > 0)
            .collect();

        if padded.is_empty() {
            padded.clear();
        }
        if !self.rgn_full_window && self.last_rgn_rects == padded {
            return;
        }

        unsafe {
            let accum: HRGN = CreateRectRgn(0, 0, 0, 0);
            if !accum.0.is_null() {
                for r in &padded {
                    let piece = CreateRectRgn(r.x, r.y, r.right(), r.bottom());
                    if !piece.0.is_null() {
                        let _ = CombineRgn(Some(accum), Some(accum), Some(piece), RGN_OR);
                        let _ = DeleteObject(piece.into());
                    }
                }
                // Win32 takes ownership of `accum` upon success.
                if SetWindowRgn(self.hwnd, Some(accum), false) == 0 {
                    let _ = DeleteObject(accum.into());
                }
            }
        }
        self.last_rgn_rects = padded;
        self.rgn_full_window = false;
    }
}

impl Drop for DCompWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn ensure_window_class() -> Result<(), String> {
    register_class(&CLASS_REGISTERED, OVERLAY_CLASS)
}

fn ensure_context_class() -> Result<(), String> {
    register_class(&CONTEXT_CLASS_REGISTERED, CONTEXT_CLASS)
}

fn register_class(once: &std::sync::Once, class_name: PCWSTR) -> Result<(), String> {
    let mut reg_err: Option<String> = None;
    once.call_once(|| unsafe {
        let Ok(hinstance) = GetModuleHandleW(None) else {
            reg_err = Some("GetModuleHandleW failed".to_string());
            return;
        };
        let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(overlay_wnd_proc),
            hInstance: hinstance.into(),
            hCursor: cursor,
            lpszClassName: class_name,
            ..Default::default()
        };
        if RegisterClassExW(&wc) == 0 {
            reg_err = Some("RegisterClassExW failed".to_string());
        }
    });
    if let Some(err) = reg_err {
        Err(err)
    } else {
        Ok(())
    }
}

std::thread_local! {
    static PENDING_EVENTS: std::cell::RefCell<Vec<RawOverlayEvent>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

pub fn drain_raw_overlay_events() -> Vec<RawOverlayEvent> {
    PENDING_EVENTS.with(|q| std::mem::take(&mut *q.borrow_mut()))
}

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            PENDING_EVENTS.with(|q| {
                q.borrow_mut().push(RawOverlayEvent::LeftClick {
                    hwnd: hwnd.0 as isize,
                    x,
                    y,
                });
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            PENDING_EVENTS.with(|q| {
                q.borrow_mut().push(RawOverlayEvent::LeftRelease {
                    hwnd: hwnd.0 as isize,
                });
            });
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            PENDING_EVENTS.with(|q| {
                q.borrow_mut().push(RawOverlayEvent::RightClick {
                    hwnd: hwnd.0 as isize,
                    x,
                    y,
                });
            });
            LRESULT(0)
        }
        WM_RBUTTONUP => LRESULT(0),
        WM_MOUSEWHEEL => {
            let mut pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            unsafe {
                let _ = windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt);
            }
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
            PENDING_EVENTS.with(|q| {
                q.borrow_mut().push(RawOverlayEvent::Wheel {
                    hwnd: hwnd.0 as isize,
                    x: pt.x as f32,
                    y: pt.y as f32,
                    delta,
                });
            });
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = (wparam.0 & 0xFFFF) as u16;
            PENDING_EVENTS.with(|q| {
                q.borrow_mut().push(RawOverlayEvent::KeyDown { vk });
            });
            LRESULT(0)
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32((wparam.0 & 0xFFFF) as u32)
                && !ch.is_control()
            {
                PENDING_EVENTS.with(|q| {
                    q.borrow_mut().push(RawOverlayEvent::CharInput { ch });
                });
            }
            LRESULT(0)
        }
        WM_KILLFOCUS => {
            PENDING_EVENTS.with(|q| {
                q.borrow_mut().push(RawOverlayEvent::FocusLost);
            });
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => {
            let ex = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
            if (ex & (WS_EX_NOACTIVATE.0 as isize)) != 0 {
                LRESULT(3) // MA_NOACTIVATE
            } else {
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
        WM_NCHITTEST => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::GetWindowRgnBox;

    #[test]
    fn hidden_overlay_restricts_win32_region_to_capsules() {
        let mut popup = DCompWindow::create_popup(Rect::new(0, 0, 800, 420), 1.0)
            .expect("create hidden popup");
        let mut box_rc = RECT::default();
        let kind = unsafe { GetWindowRgnBox(popup.hwnd, &mut box_rc) };
        assert_eq!(box_rc.right - box_rc.left, 0);
        assert_eq!(box_rc.bottom - box_rc.top, 0);
        assert_ne!(kind.0, 0);

        popup.sync_window_region(&[Rect::new(14, 9, 200, 34), Rect::new(550, 9, 230, 34)], 5);
        unsafe {
            let _ = GetWindowRgnBox(popup.hwnd, &mut box_rc);
        }
        assert_eq!(box_rc.left, 9);
        assert_eq!(box_rc.top, 4);
        assert_eq!(box_rc.right, 785);
        assert_eq!(box_rc.bottom, 48);
    }
}
