use mainframe_core::DynamicWidgetKind;
use std::path::PathBuf;

pub fn widgets_file_path() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        PathBuf::from(appdata).join("Mainframe").join("widgets.json")
    } else {
        PathBuf::from("mainframe-widgets.json")
    }
}

/// Loads user-pinned Dynamic Island widgets. Starts EMPTY by default as requested.
pub fn load_widgets() -> Vec<DynamicWidgetKind> {
    let path = widgets_file_path();
    if let Ok(raw) = std::fs::read_to_string(&path)
        && let Ok(list) = serde_json::from_str::<Vec<DynamicWidgetKind>>(&raw)
    {
        return list;
    }
    Vec::new()
}

pub fn save_widgets(widgets: &[DynamicWidgetKind]) {
    let path = widgets_file_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(body) = serde_json::to_string_pretty(widgets) {
        let _ = std::fs::write(path, body);
    }
}
