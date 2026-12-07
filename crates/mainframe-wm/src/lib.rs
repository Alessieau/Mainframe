//! Win32 multi-monitor window manager with orientation-aware BSP tiling,
//! per-monitor & linked virtual workspaces (1..=9), WH_KEYBOARD_LL Super shortcuts,
//! fullscreen game bypass, and DWM monochrome styling.

pub mod hotkeys;
pub mod layout;
pub mod ll_hook;
pub mod manager;
pub mod monitor;
pub mod win32;

pub use hotkeys::{HotkeyAction, HotkeyBinding, parse_hotkey};
pub use layout::{LayoutTree, SplitDirection};
pub use ll_hook::{GlobalKeyHook, MouseHookEvent, set_popup_menu_active};
pub use manager::{MonitorWmState, WmCommand, WmSnapshot, WindowManager};
pub use monitor::enumerate_monitors;
