//! Dedicated low-level keyboard hook (`WH_KEYBOARD_LL`) so `Win` (Super) shortcuts
//! like `Win+1..9`, `Win+Space`, and `Win+Arrows` work seamlessly even in Overlay mode
//! while leaving lone `Win` Start Menu taps and `Win+L` lock screen intact.

use crate::hotkeys::{HotkeyAction, HotkeyBinding};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, MOD_ALT,
    MOD_CONTROL, MOD_SHIFT, MOD_WIN, SendInput, VIRTUAL_KEY, VK_CONTROL, VK_LCONTROL, VK_LMENU,
    VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GA_ROOT, GetAncestor, GetClassNameW, GetMessageW, HHOOK,
    KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT, PostThreadMessageW, SetWindowsHookExW, TranslateMessage,
    UnhookWindowsHookEx, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN,
    WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WindowFromPoint,
};

#[derive(Debug, Clone, Copy)]
pub enum MouseHookEvent {
    DesktopRightClick { x: i32, y: i32 },
    GlobalMouseDown { x: i32, y: i32 },
}

static POPUP_MENU_ACTIVE: AtomicBool = AtomicBool::new(false);
static SWALLOW_NEXT_RBUTTONUP: AtomicBool = AtomicBool::new(false);

pub fn set_popup_menu_active(active: bool) {
    POPUP_MENU_ACTIVE.store(active, Ordering::Relaxed);
}

struct HookRuntime {
    bindings: Vec<HotkeyBinding>,
    tx: mpsc::Sender<HotkeyAction>,
    mouse_tx: mpsc::Sender<MouseHookEvent>,
    win_down: bool,
    win_combo_consumed: bool,
}

static HOOK_STATE: OnceLock<Mutex<HookRuntime>> = OnceLock::new();

pub struct GlobalKeyHook {
    thread_id: u32,
    join: Option<std::thread::JoinHandle<()>>,
}

impl GlobalKeyHook {
    pub fn start(
        bindings: Vec<HotkeyBinding>,
    ) -> (Self, mpsc::Receiver<HotkeyAction>, mpsc::Receiver<MouseHookEvent>) {
        let (tx, rx) = mpsc::channel();
        let (mouse_tx, mouse_rx) = mpsc::channel();
        if let Some(lock) = HOOK_STATE.get() {
            if let Ok(mut guard) = lock.lock() {
                guard.bindings = bindings;
                guard.tx = tx;
                guard.mouse_tx = mouse_tx;
                guard.win_down = false;
                guard.win_combo_consumed = false;
            }
        } else {
            let _ = HOOK_STATE.set(Mutex::new(HookRuntime {
                bindings,
                tx,
                mouse_tx,
                win_down: false,
                win_combo_consumed: false,
            }));
        }

        let (tid_tx, tid_rx) = mpsc::channel();
        let join = std::thread::spawn(move || unsafe {
            let tid = GetCurrentThreadId();
            let _ = tid_tx.send(tid);
            let kb_hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll_keyboard_proc), None, 0);
            let mouse_hook = SetWindowsHookExW(WH_MOUSE_LL, Some(ll_mouse_proc), None, 0);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                let _ = DispatchMessageW(&msg);
            }
            if let Ok(hh) = kb_hook {
                let _ = UnhookWindowsHookEx(hh);
            }
            if let Ok(mh) = mouse_hook {
                let _ = UnhookWindowsHookEx(mh);
            }
        });

        let thread_id = tid_rx.recv().unwrap_or(0);
        (
            Self {
                thread_id,
                join: Some(join),
            },
            rx,
            mouse_rx,
        )
    }
}

impl Drop for GlobalKeyHook {
    fn drop(&mut self) {
        if self.thread_id != 0 {
            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

fn is_vk_down(vk: VIRTUAL_KEY) -> bool {
    unsafe { (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0 }
}

/// Sends an unassigned virtual key pulse (`0xE8`) so releasing `LWin` after a consumed
/// `Win+<key>` combo does NOT pop open the Windows Start Menu.
fn mask_win_menu() {
    let inputs = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0xE8),
                    ..Default::default()
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0xE8),
                    dwFlags: KEYEVENTF_KEYUP,
                    ..Default::default()
                },
            },
        },
    ];
    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

unsafe extern "system" fn ll_keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code < 0 {
        return unsafe { CallNextHookEx(Some(HHOOK::default()), code, wparam, lparam) };
    }

    let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
    let msg = wparam.0 as u32;
    let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
    let vk = kb.vkCode as u16;

    // Ignore our own synthetic menu-mask key
    if vk == 0xE8 {
        return unsafe { CallNextHookEx(Some(HHOOK::default()), code, wparam, lparam) };
    }

    if let Some(lock) = HOOK_STATE.get()
        && let Ok(mut state) = lock.try_lock()
    {
        if vk == VK_LWIN.0 || vk == VK_RWIN.0 {
            if is_down {
                state.win_down = true;
            } else if is_up {
                if state.win_combo_consumed {
                    mask_win_menu();
                }
                state.win_down = false;
                state.win_combo_consumed = false;
            }
            return unsafe { CallNextHookEx(Some(HHOOK::default()), code, wparam, lparam) };
        }

        if is_down {
            let phys_win = is_vk_down(VK_LWIN) || is_vk_down(VK_RWIN);
            if !phys_win {
                state.win_down = false;
                state.win_combo_consumed = false;
            }
            let win_held = phys_win;
            let ctrl_held =
                is_vk_down(VK_CONTROL) || is_vk_down(VK_LCONTROL) || is_vk_down(VK_RCONTROL);
            let alt_held = is_vk_down(VK_MENU) || is_vk_down(VK_LMENU) || is_vk_down(VK_RMENU);
            let shift_held =
                is_vk_down(VK_SHIFT) || is_vk_down(VK_LSHIFT) || is_vk_down(VK_RSHIFT);

            // Never attempt to intercept Win+L (hardware lock screen)
            if win_held && !ctrl_held && !alt_held && !shift_held && vk == b'L' as u16 {
                return unsafe { CallNextHookEx(Some(HHOOK::default()), code, wparam, lparam) };
            }

            let matched = state
                .bindings
                .iter()
                .find(|b| {
                    b.vk.0 == vk
                        && win_held == b.modifiers.contains(MOD_WIN)
                        && ctrl_held == b.modifiers.contains(MOD_CONTROL)
                        && alt_held == b.modifiers.contains(MOD_ALT)
                        && shift_held == b.modifiers.contains(MOD_SHIFT)
                })
                .map(|b| b.action);

            if let Some(action) = matched {
                if win_held {
                    state.win_combo_consumed = true;
                }
                let _ = state.tx.send(action);
                return LRESULT(1);
            }
        }
    }

    unsafe { CallNextHookEx(Some(HHOOK::default()), code, wparam, lparam) }
}

fn class_name_of(hwnd: HWND) -> String {
    if hwnd.0.is_null() {
        return String::new();
    }
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buf[..len as usize])
    }
}

fn is_mainframe_overlay_hwnd(hwnd: HWND) -> bool {
    let cls = class_name_of(hwnd);
    cls == "MainframeOverlayBar" || cls == "MainframeContextMenu"
}

fn is_desktop_hwnd(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    let cls = class_name_of(hwnd);
    if cls == "MainframeWallpaperHost" {
        return true;
    }
    if !matches!(
        cls.as_str(),
        "SysListView32" | "SHELLDLL_DefView" | "Progman" | "WorkerW"
    ) {
        return false;
    }
    let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
    let root_cls = class_name_of(root);
    matches!(root_cls.as_str(), "Progman" | "WorkerW")
}

unsafe extern "system" fn ll_mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code < 0 {
        return unsafe { CallNextHookEx(Some(HHOOK::default()), code, wparam, lparam) };
    }

    let msg = wparam.0 as u32;
    if msg != WM_RBUTTONDOWN && msg != WM_RBUTTONUP && msg != WM_LBUTTONDOWN {
        return unsafe { CallNextHookEx(Some(HHOOK::default()), code, wparam, lparam) };
    }

    let ms = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
    let pt: POINT = ms.pt;

    if msg == WM_LBUTTONDOWN {
        if POPUP_MENU_ACTIVE.load(Ordering::Relaxed) {
            let hwnd = unsafe { WindowFromPoint(pt) };
            if !is_mainframe_overlay_hwnd(hwnd)
                && let Some(lock) = HOOK_STATE.get()
                && let Ok(state) = lock.try_lock()
            {
                let _ = state.mouse_tx.send(MouseHookEvent::GlobalMouseDown {
                    x: pt.x,
                    y: pt.y,
                });
            }
        }
        return unsafe { CallNextHookEx(Some(HHOOK::default()), code, wparam, lparam) };
    }

    if msg == WM_RBUTTONDOWN {
        let shift_held = is_vk_down(VK_SHIFT) || is_vk_down(VK_LSHIFT) || is_vk_down(VK_RSHIFT);
        let hwnd = unsafe { WindowFromPoint(pt) };
        if !shift_held && is_desktop_hwnd(hwnd) {
            SWALLOW_NEXT_RBUTTONUP.store(true, Ordering::Relaxed);
            return LRESULT(1);
        }
        if POPUP_MENU_ACTIVE.load(Ordering::Relaxed)
            && !is_mainframe_overlay_hwnd(hwnd)
            && let Some(lock) = HOOK_STATE.get()
            && let Ok(state) = lock.try_lock()
        {
            let _ = state.mouse_tx.send(MouseHookEvent::GlobalMouseDown {
                x: pt.x,
                y: pt.y,
            });
        }
        return unsafe { CallNextHookEx(Some(HHOOK::default()), code, wparam, lparam) };
    }

    // WM_RBUTTONUP
    if SWALLOW_NEXT_RBUTTONUP.swap(false, Ordering::Relaxed) {
        if let Some(lock) = HOOK_STATE.get()
            && let Ok(state) = lock.try_lock()
        {
            let _ = state.mouse_tx.send(MouseHookEvent::DesktopRightClick {
                x: pt.x,
                y: pt.y,
            });
        }
        return LRESULT(1);
    }

    unsafe { CallNextHookEx(Some(HHOOK::default()), code, wparam, lparam) }
}
