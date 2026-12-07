//! Native Windows desktop wallpaper picker, SPI setter, and lightweight bottom-most
//! `WallpaperHost` canvas when running in `--shell` mode (without `explorer.exe`).

use mainframe_core::MonitorInfo;
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, CreateSolidBrush, DIB_RGB_COLORS, EndPaint,
    FillRect, InvalidateRect, PAINTSTRUCT, StretchDIBits,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_BOTTOM,
    RegisterClassExW, SPI_GETDESKWALLPAPER, SPI_SETDESKWALLPAPER, SPIF_SENDCHANGE,
    SPIF_UPDATEINIFILE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
    ShowWindow, SystemParametersInfoW, WM_ERASEBKGND, WM_PAINT, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{PCWSTR, PWSTR, w};

const WALLPAPER_CLASS: PCWSTR = w!("MainframeWallpaperHost");
static CLASS_REGISTERED: std::sync::Once = std::sync::Once::new();

pub fn query_windows_wallpaper() -> Option<PathBuf> {
    let mut buf = [0u16; 520];
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buf.len() as u32,
            Some(buf.as_mut_ptr().cast()),
            Default::default(),
        )
    };
    if ok.is_ok() {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        if len > 0 {
            let p = PathBuf::from(String::from_utf16_lossy(&buf[..len]));
            if p.exists() {
                return Some(p);
            }
        }
    }
    None
}

pub fn apply_wallpaper(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("Wallpaper file not found: {}", path.display()));
    }
    let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    // `canonicalize` on Windows adds `\\?\` prefix which SystemParametersInfoW dislikes on some builds.
    let clean = abs.to_string_lossy();
    let trimmed = clean.strip_prefix(r"\\?\").unwrap_or(&clean);
    let mut wide: Vec<u16> = trimmed.encode_utf16().collect();
    wide.push(0);

    unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            Some(wide.as_ptr().cast_mut().cast()),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
        .map_err(|e| format!("SPI_SETDESKWALLPAPER failed: {e}"))?;
    }
    Ok(())
}

/// Opens a native Windows File Open dialog filtered cleanly to image formats.
pub fn pick_wallpaper_dialog() -> Option<PathBuf> {
    let mut file_buf = [0u16; 1024];
    let filter: Vec<u16> = "Images (*.png;*.jpg;*.jpeg;*.webp;*.bmp)\0*.png;*.jpg;*.jpeg;*.webp;*.bmp\0All Files\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "MAINFRAME — Choisir un fond d'écran\0"
        .encode_utf16()
        .collect();

    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: HWND::default(),
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(file_buf.as_mut_ptr()),
        nMaxFile: file_buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };

    let ok = unsafe { GetOpenFileNameW(&mut ofn).as_bool() };
    if !ok {
        return None;
    }
    let len = file_buf
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(file_buf.len());
    if len == 0 {
        None
    } else {
        Some(PathBuf::from(String::from_utf16_lossy(&file_buf[..len])))
    }
}

struct CachedWallpaperDib {
    width: i32,
    height: i32,
    /// Top-down BGRA bytes.
    bgra: Vec<u8>,
}

std::thread_local! {
    static HOST_DIBS: std::cell::RefCell<HashMap<isize, CachedWallpaperDib>> =
        std::cell::RefCell::new(HashMap::new());
}

/// Lightweight bottommost Win32 desktop backdrop used in `--shell` mode (zero idle GPU burn).
pub struct WallpaperHost {
    windows: Vec<(HWND, i32, i32)>,
}

impl WallpaperHost {
    pub fn start(monitors: &[MonitorInfo], initial_path: Option<&Path>) -> Self {
        let mut windows = Vec::new();
        if ensure_wallpaper_class().is_err() {
            return Self { windows };
        }

        let resolved = initial_path
            .filter(|p| p.exists())
            .map(Path::to_path_buf)
            .or_else(query_windows_wallpaper);

        for mon in monitors {
            let ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let hwnd = unsafe {
                let Ok(hinstance) = GetModuleHandleW(None) else {
                    continue;
                };
                CreateWindowExW(
                    ex,
                    WALLPAPER_CLASS,
                    w!("MAINFRAME Wallpaper"),
                    WS_POPUP,
                    mon.bounds.x,
                    mon.bounds.y,
                    mon.bounds.width,
                    mon.bounds.height,
                    None,
                    None,
                    Some(hinstance.into()),
                    None,
                )
            };
            if let Ok(hwnd) = hwnd {
                unsafe {
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    let _ = SetWindowPos(
                        hwnd,
                        Some(HWND_BOTTOM),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
                windows.push((hwnd, mon.bounds.width, mon.bounds.height));
            }
        }

        let host = Self { windows };
        if let Some(p) = resolved {
            host.set_wallpaper(&p);
        }
        host
    }

    pub fn hwnds(&self) -> Vec<isize> {
        self.windows.iter().map(|(h, _, _)| h.0 as isize).collect()
    }

    pub fn set_wallpaper(&self, path: &Path) {
        let Ok(img) = image::open(path) else {
            return;
        };
        for &(hwnd, mon_w, mon_h) in &self.windows {
            if mon_w <= 0 || mon_h <= 0 {
                continue;
            }
            let resized = img.resize_to_fill(
                mon_w as u32,
                mon_h as u32,
                image::imageops::FilterType::Triangle,
            );
            let rgba = resized.to_rgba8();
            let mut bgra = Vec::with_capacity((mon_w * mon_h * 4) as usize);
            for px in rgba.chunks_exact(4) {
                bgra.extend_from_slice(&[px[2], px[1], px[0], 255]);
            }
            HOST_DIBS.with(|map| {
                map.borrow_mut().insert(
                    hwnd.0 as isize,
                    CachedWallpaperDib {
                        width: mon_w,
                        height: mon_h,
                        bgra,
                    },
                );
            });
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, true);
            }
        }
    }
}

impl Drop for WallpaperHost {
    fn drop(&mut self) {
        for (hwnd, _, _) in self.windows.drain(..) {
            HOST_DIBS.with(|map| {
                map.borrow_mut().remove(&(hwnd.0 as isize));
            });
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }
}

fn ensure_wallpaper_class() -> Result<(), String> {
    let mut err: Option<String> = None;
    CLASS_REGISTERED.call_once(|| unsafe {
        let Ok(hinstance) = GetModuleHandleW(None) else {
            err = Some("GetModuleHandleW failed".to_string());
            return;
        };
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wallpaper_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: WALLPAPER_CLASS,
            ..Default::default()
        };
        if RegisterClassExW(&wc) == 0 {
            err = Some("RegisterClassExW wallpaper failed".to_string());
        }
    });
    err.map_or(Ok(()), Err)
}

unsafe extern "system" fn wallpaper_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            let painted = HOST_DIBS.with(|map| {
                let guard = map.borrow();
                let Some(dib) = guard.get(&(hwnd.0 as isize)) else {
                    return false;
                };
                let bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: dib.width,
                        biHeight: -dib.height,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                unsafe {
                    StretchDIBits(
                        hdc,
                        0,
                        0,
                        dib.width,
                        dib.height,
                        0,
                        0,
                        dib.width,
                        dib.height,
                        Some(dib.bgra.as_ptr() as *const c_void),
                        &bmi,
                        DIB_RGB_COLORS,
                        windows::Win32::Graphics::Gdi::SRCCOPY,
                    );
                }
                true
            });
            if !painted {
                unsafe {
                    let brush = CreateSolidBrush(windows::Win32::Foundation::COLORREF(0x00141110));
                    let _ = FillRect(hdc, &ps.rcPaint, brush);
                    let _ = windows::Win32::Graphics::Gdi::DeleteObject(brush.into());
                }
            }
            unsafe {
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
