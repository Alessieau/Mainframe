use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MainframeConfig {
    /// Hide the native Windows taskbar while Overlay mode runs (restored on exit/crash).
    pub hide_windows_taskbar: bool,
    /// Show the floating top bar on secondary monitors as well (false = primary display only).
    pub show_bar_on_secondary_monitors: bool,
    /// Link workspaces across all monitors so Super+1..9 swaps every display together.
    pub link_monitors_workspaces: bool,
    /// Automatically pause tiling & hide bar on monitors running an exclusive/borderless fullscreen game.
    pub auto_bypass_fullscreen_games: bool,
    /// Outer gap around tiled windows (logical px at 96 DPI).
    pub outer_gap: i32,
    /// Inner gap between adjacent tiled windows (logical px at 96 DPI).
    pub inner_gap: i32,
    /// Logical vertical height reserved at the top of the primary monitor for the floating bar.
    pub top_bar_reserve: i32,
    /// Enable native Windows 11 DWM monochrome focus border around active tiled windows.
    pub active_border_highlight: bool,
    /// Switch Windows Power Plan automatically when swapping ForgeGaming <-> CloudInfra.
    pub sync_power_plan_on_profile_swap: bool,
    /// Optional custom desktop wallpaper path (applied in both Overlay and Shell modes).
    pub wallpaper_path: Option<String>,
    /// Desktop icon visibility toggle controlled from Desktop Context Menu.
    pub show_desktop_icons: bool,
    /// Visual theme tuning (Smoked Graphite Glass + Champagne accents).
    pub theme: ThemeConfig,
    /// Keybindings (Windows / Super key by default via low-level hook).
    pub hotkeys: HotkeyConfig,
    /// Process/class rules that should always float instead of tiling.
    pub floating_rules: Vec<FloatingRule>,
}

impl Default for MainframeConfig {
    fn default() -> Self {
        Self {
            hide_windows_taskbar: true,
            show_bar_on_secondary_monitors: false,
            link_monitors_workspaces: true,
            auto_bypass_fullscreen_games: true,
            outer_gap: 10,
            inner_gap: 8,
            top_bar_reserve: 52,
            active_border_highlight: true,
            sync_power_plan_on_profile_swap: true,
            wallpaper_path: None,
            show_desktop_icons: true,
            theme: ThemeConfig::default(),
            hotkeys: HotkeyConfig::default(),
            floating_rules: default_floating_rules(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeConfig {
    /// Background glass opacity (0.0 .. 1.0).
    pub glass_opacity: f32,
    /// Corner radius of floating islands in logical px.
    pub island_radius: f32,
    /// Monochrome primary highlight RGB hex.
    pub forge_accent_hex: String,
    /// Monochrome secondary highlight RGB hex.
    pub cloud_accent_hex: String,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            glass_opacity: 0.95,
            island_radius: 17.0,
            forge_accent_hex: "#FFFFFF".to_string(),
            cloud_accent_hex: "#E2E6EE".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeyConfig {
    pub toggle_launcher: String,
    pub toggle_profile: String,
    pub toggle_layout_mode: String,
    pub toggle_window_floating: String,
    pub toggle_fullscreen: String,
    pub toggle_link_monitors: String,
    pub focus_left: String,
    pub focus_right: String,
    pub focus_up: String,
    pub focus_down: String,
    pub swap_left: String,
    pub swap_right: String,
    pub toggle_island: String,
    pub space_1: String,
    pub space_2: String,
    pub space_3: String,
    pub space_4: String,
    pub space_5: String,
    pub space_6: String,
    pub space_7: String,
    pub space_8: String,
    pub space_9: String,
    pub move_space_1: String,
    pub move_space_2: String,
    pub move_space_3: String,
    pub move_space_4: String,
    pub move_space_5: String,
    pub move_space_6: String,
    pub move_space_7: String,
    pub move_space_8: String,
    pub move_space_9: String,
    pub launch_terminal: String,
    pub quit: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            toggle_launcher: "Win+Space".to_string(),
            toggle_profile: "Win+Shift+W".to_string(),
            toggle_layout_mode: "Win+Shift+Space".to_string(),
            toggle_window_floating: "Win+F".to_string(),
            toggle_fullscreen: "Win+Shift+F".to_string(),
            toggle_link_monitors: "Win+Shift+M".to_string(),
            focus_left: "Win+Left".to_string(),
            focus_right: "Win+Right".to_string(),
            focus_up: "Win+Up".to_string(),
            focus_down: "Win+Down".to_string(),
            swap_left: "Win+Shift+Left".to_string(),
            swap_right: "Win+Shift+Right".to_string(),
            toggle_island: "Win+I".to_string(),
            space_1: "Win+1".to_string(),
            space_2: "Win+2".to_string(),
            space_3: "Win+3".to_string(),
            space_4: "Win+4".to_string(),
            space_5: "Win+5".to_string(),
            space_6: "Win+6".to_string(),
            space_7: "Win+7".to_string(),
            space_8: "Win+8".to_string(),
            space_9: "Win+9".to_string(),
            move_space_1: "Win+Shift+1".to_string(),
            move_space_2: "Win+Shift+2".to_string(),
            move_space_3: "Win+Shift+3".to_string(),
            move_space_4: "Win+Shift+4".to_string(),
            move_space_5: "Win+Shift+5".to_string(),
            move_space_6: "Win+Shift+6".to_string(),
            move_space_7: "Win+Shift+7".to_string(),
            move_space_8: "Win+Shift+8".to_string(),
            move_space_9: "Win+Shift+9".to_string(),
            launch_terminal: "Win+Return".to_string(),
            quit: "Ctrl+Alt+Shift+Q".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FloatingRule {
    pub process_contains: Option<String>,
    pub class_contains: Option<String>,
    pub title_contains: Option<String>,
}

impl FloatingRule {
    pub fn matches(&self, process: &str, class: &str, title: &str) -> bool {
        let p_ok = self
            .process_contains
            .as_ref()
            .is_none_or(|p| process.to_ascii_lowercase().contains(&p.to_ascii_lowercase()));
        let c_ok = self
            .class_contains
            .as_ref()
            .is_none_or(|c| class.to_ascii_lowercase().contains(&c.to_ascii_lowercase()));
        let t_ok = self
            .title_contains
            .as_ref()
            .is_none_or(|t| title.to_ascii_lowercase().contains(&t.to_ascii_lowercase()));
        (self.process_contains.is_some()
            || self.class_contains.is_some()
            || self.title_contains.is_some())
            && p_ok
            && c_ok
            && t_ok
    }
}

fn default_floating_rules() -> Vec<FloatingRule> {
    vec![
        FloatingRule {
            process_contains: Some("taskmgr.exe".into()),
            class_contains: None,
            title_contains: None,
        },
        FloatingRule {
            process_contains: Some("calculatorapp.exe".into()),
            class_contains: None,
            title_contains: None,
        },
        FloatingRule {
            process_contains: Some("snippingtool.exe".into()),
            class_contains: None,
            title_contains: None,
        },
        FloatingRule {
            process_contains: Some("steamwebhelper.exe".into()),
            class_contains: None,
            title_contains: Some("Friends".into()),
        },
        FloatingRule {
            process_contains: None,
            class_contains: Some("#32770".into()),
            title_contains: None,
        },
    ]
}

impl MainframeConfig {
    pub fn default_config_path() -> PathBuf {
        if let Ok(appdata) = std::env::var("APPDATA") {
            PathBuf::from(appdata).join("Mainframe").join("config.toml")
        } else {
            PathBuf::from("mainframe.toml")
        }
    }

    pub fn load_or_default(path: Option<&Path>) -> Self {
        let target = path
            .map(PathBuf::from)
            .unwrap_or_else(Self::default_config_path);
        match std::fs::read_to_string(&target) {
            Ok(raw) => toml::from_str(&raw).unwrap_or_else(|err| {
                tracing::warn!(?err, path = %target.display(), "Invalid config.toml, using defaults");
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let body = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(path, body)
    }

    pub fn should_auto_float(&self, process: &str, class: &str, title: &str) -> bool {
        self.floating_rules
            .iter()
            .any(|rule| rule.matches(process, class, title))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toml_roundtrip_preserves_defaults() {
        let cfg = MainframeConfig::default();
        let raw = toml::to_string_pretty(&cfg).unwrap();
        let parsed: MainframeConfig = toml::from_str(&raw).unwrap();
        assert_eq!(parsed.outer_gap, cfg.outer_gap);
        assert_eq!(parsed.hotkeys.toggle_launcher, "Win+Space");
        assert_eq!(parsed.hotkeys.toggle_fullscreen, "Win+Shift+F");
        assert!(parsed.link_monitors_workspaces);
    }

    #[test]
    fn floating_rules_match_case_insensitively() {
        let cfg = MainframeConfig::default();
        assert!(cfg.should_auto_float("TaskMgr.exe", "TaskManagerWindow", "Task Manager"));
        assert!(cfg.should_auto_float("ableton.exe", "#32770", "Open Project"));
        assert!(!cfg.should_auto_float("WindowsTerminal.exe", "CASCADIA_HOSTING_WINDOW_CLASS", "pwsh"));
    }
}
