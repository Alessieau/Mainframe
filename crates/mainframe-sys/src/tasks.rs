use mainframe_core::ProjectTask;
use std::path::PathBuf;

pub fn tasks_file_path() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        PathBuf::from(appdata).join("Mainframe").join("tasks.json")
    } else {
        PathBuf::from("mainframe-tasks.json")
    }
}

pub fn load_tasks() -> Vec<ProjectTask> {
    let path = tasks_file_path();
    if let Ok(raw) = std::fs::read_to_string(&path)
        && let Ok(list) = serde_json::from_str::<Vec<ProjectTask>>(&raw)
        && !list.is_empty()
    {
        return list;
    }
    default_tasks()
}

pub fn save_tasks(tasks: &[ProjectTask]) {
    let path = tasks_file_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(body) = serde_json::to_string_pretty(tasks) {
        let _ = std::fs::write(path, body);
    }
}

pub fn default_tasks() -> Vec<ProjectTask> {
    vec![
        ProjectTask {
            title: "Build Neo-ISO Win11 IoT".into(),
            done: false,
        },
        ProjectTask {
            title: "Configure WSL2 mirrored".into(),
            done: false,
        },
        ProjectTask {
            title: "Tune GPU Liquid Glass".into(),
            done: true,
        },
        ProjectTask {
            title: "Test dual screen tiling".into(),
            done: false,
        },
    ]
}
