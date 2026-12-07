use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, w};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteTarget {
    ShellPath(PathBuf),
    SystemUri(String),
    Command(BuiltInCommand),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltInCommand {
    ToggleProfile,
    ToggleLayoutMode,
    ToggleFocusedFloating,
    ToggleFullscreen,
    LaunchTerminal,
    PowerHighPerformance,
    PowerBalanced,
    PowerSaver,
    RestoreExplorerAndExit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteEntry {
    pub name: String,
    pub category: String,
    pub target: PaletteTarget,
}

/// Indexes Windows Start Menu shortcuts + Mainframe built-in actions without spawning shells.
pub fn index_palette_entries() -> Vec<PaletteEntry> {
    let mut entries = builtin_entries();
    let mut seen: BTreeMap<String, PathBuf> = BTreeMap::new();

    if let Ok(program_data) = std::env::var("ProgramData") {
        let p = PathBuf::from(program_data)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs");
        scan_dir_shortcuts(&p, 0, &mut seen);
    }

    if let Ok(appdata) = std::env::var("APPDATA") {
        let p = PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs");
        scan_dir_shortcuts(&p, 0, &mut seen);
    }

    for (name, path) in seen {
        entries.push(PaletteEntry {
            name,
            category: "APP".to_string(),
            target: PaletteTarget::ShellPath(path),
        });
    }

    entries
}

pub fn filter_entries<'a>(entries: &'a [PaletteEntry], query: &str, limit: usize) -> Vec<&'a PaletteEntry> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return entries.iter().take(limit).collect();
    }

    let mut prefix = Vec::new();
    let mut contains = Vec::new();
    for entry in entries {
        let lower = entry.name.to_ascii_lowercase();
        if lower.starts_with(&q) {
            prefix.push(entry);
        } else if lower.contains(&q) || entry.category.to_ascii_lowercase().contains(&q) {
            contains.push(entry);
        }
    }
    prefix.extend(contains);
    prefix.truncate(limit);
    prefix
}

pub fn launch_shell_target(path_or_uri: &str) {
    let target = HSTRING::from(path_or_uri);
    unsafe {
        let _ = ShellExecuteW(None, w!("open"), &target, None, None, SW_SHOWNORMAL);
    }
}

fn builtin_entries() -> Vec<PaletteEntry> {
    vec![
        PaletteEntry {
            name: "Switch Workspace: FORGE / CLOUD".into(),
            category: "SYS".into(),
            target: PaletteTarget::Command(BuiltInCommand::ToggleProfile),
        },
        PaletteEntry {
            name: "Toggle Layout: TILING / FLOAT".into(),
            category: "WM".into(),
            target: PaletteTarget::Command(BuiltInCommand::ToggleLayoutMode),
        },
        PaletteEntry {
            name: "Toggle Active Window Floating".into(),
            category: "WM".into(),
            target: PaletteTarget::Command(BuiltInCommand::ToggleFocusedFloating),
        },
        PaletteEntry {
            name: "Toggle True Fullscreen (Win+Shift+F)".into(),
            category: "WM".into(),
            target: PaletteTarget::Command(BuiltInCommand::ToggleFullscreen),
        },
        PaletteEntry {
            name: "Launch Terminal / WSL2".into(),
            category: "DEV".into(),
            target: PaletteTarget::Command(BuiltInCommand::LaunchTerminal),
        },
        PaletteEntry {
            name: "Power Plan: High Performance".into(),
            category: "PWR".into(),
            target: PaletteTarget::Command(BuiltInCommand::PowerHighPerformance),
        },
        PaletteEntry {
            name: "Power Plan: Balanced".into(),
            category: "PWR".into(),
            target: PaletteTarget::Command(BuiltInCommand::PowerBalanced),
        },
        PaletteEntry {
            name: "Power Plan: Eco Saver".into(),
            category: "PWR".into(),
            target: PaletteTarget::Command(BuiltInCommand::PowerSaver),
        },
        PaletteEntry {
            name: "Task Manager".into(),
            category: "SYS".into(),
            target: PaletteTarget::SystemUri("taskmgr.exe".into()),
        },
        PaletteEntry {
            name: "Windows Settings".into(),
            category: "SYS".into(),
            target: PaletteTarget::SystemUri("ms-settings:".into()),
        },
        PaletteEntry {
            name: "Restore Windows Explorer & Exit".into(),
            category: "SYS".into(),
            target: PaletteTarget::Command(BuiltInCommand::RestoreExplorerAndExit),
        },
    ]
}

fn scan_dir_shortcuts(dir: &Path, depth: usize, out: &mut BTreeMap<String, PathBuf>) {
    if depth > 4 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan_dir_shortcuts(&path, depth + 1, out);
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if ext != "lnk" && ext != "url" {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let lower = stem.to_ascii_lowercase();
        if lower.contains("uninstall") || lower.contains("désinstaller") || lower.contains("readme") {
            continue;
        }
        out.entry(stem.to_string()).or_insert(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_builtin_commands_with_prefix_priority() {
        let entries = builtin_entries();
        let hits = filter_entries(&entries, "power", 6);
        assert_eq!(hits.len(), 3);
        assert!(hits[0].name.starts_with("Power Plan:"));
    }
}
