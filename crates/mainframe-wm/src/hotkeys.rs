use mainframe_core::{Direction, SpaceId};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, VIRTUAL_KEY,
    VK_1, VK_2, VK_3, VK_4, VK_5, VK_6, VK_7, VK_8, VK_9, VK_BACK, VK_DOWN, VK_ESCAPE, VK_LEFT,
    VK_RETURN, VK_RIGHT, VK_SPACE, VK_TAB, VK_UP,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HotkeyAction {
    ToggleLauncher,
    ToggleProfile,
    ToggleLayoutMode,
    ToggleWindowFloating,
    ToggleFullscreen,
    ToggleLinkMonitors,
    Focus(Direction),
    Swap(Direction),
    ToggleIsland,
    SwitchSpace(SpaceId),
    MoveToSpace(SpaceId),
    LaunchTerminal,
    EmergencyRestoreShell,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HotkeyBinding {
    pub id: i32,
    pub modifiers: HOT_KEY_MODIFIERS,
    pub vk: VIRTUAL_KEY,
    pub action: HotkeyAction,
}

/// Parses human-readable bindings like `"Win+Space"`, `"Win+Shift+1"`, `"Ctrl+Alt+Shift+Q"`.
pub fn parse_hotkey(spec: &str) -> Option<(HOT_KEY_MODIFIERS, VIRTUAL_KEY)> {
    let mut mods = MOD_NOREPEAT;
    let mut key_token: Option<&str> = None;

    for part in spec.split('+').map(str::trim).filter(|s| !s.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "alt" => mods |= MOD_ALT,
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "shift" => mods |= MOD_SHIFT,
            "win" | "super" | "meta" => mods |= MOD_WIN,
            _ => key_token = Some(part),
        }
    }

    let token = key_token?;
    let vk = match token.to_ascii_lowercase().as_str() {
        "return" | "enter" => VK_RETURN,
        "space" => VK_SPACE,
        "tab" => VK_TAB,
        "escape" | "esc" => VK_ESCAPE,
        "backspace" | "back" => VK_BACK,
        "left" => VK_LEFT,
        "right" => VK_RIGHT,
        "up" => VK_UP,
        "down" => VK_DOWN,
        "1" => VK_1,
        "2" => VK_2,
        "3" => VK_3,
        "4" => VK_4,
        "5" => VK_5,
        "6" => VK_6,
        "7" => VK_7,
        "8" => VK_8,
        "9" => VK_9,
        s if s.len() == 1 => {
            let b = s.as_bytes()[0].to_ascii_uppercase();
            if b.is_ascii_alphabetic() {
                VIRTUAL_KEY(b as u16)
            } else {
                return None;
            }
        }
        _ => return None,
    };

    Some((mods, vk))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_super_and_arrow_hotkeys() {
        let (m, k) = parse_hotkey("Win+Space").unwrap();
        assert!(m.contains(MOD_WIN));
        assert_eq!(k, VK_SPACE);

        let (m2, k2) = parse_hotkey("Win+Shift+Left").unwrap();
        assert!(m2.contains(MOD_WIN));
        assert!(m2.contains(MOD_SHIFT));
        assert_eq!(k2, VK_LEFT);

        let (m3, k3) = parse_hotkey("Win+Shift+F").unwrap();
        assert!(m3.contains(MOD_WIN));
        assert!(m3.contains(MOD_SHIFT));
        assert_eq!(k3, VIRTUAL_KEY(b'F' as u16));
    }
}
