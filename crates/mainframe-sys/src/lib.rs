//! Windows system integration: telemetry, WASAPI audio + peak meter, acoustic feedback,
//! WinRT SMTC media + cover art, active call detector, WSL2 bridge, tasks & widgets store, and Shell mode.

pub mod apps;
pub mod audio_fft;
pub mod calls;
pub mod media;
pub mod metrics;
pub mod power;
pub mod shell;
pub mod sound;
pub mod tasks;
pub mod wallpaper;
pub mod widgets;
pub mod wsl;

pub use apps::{
    BuiltInCommand, PaletteEntry, PaletteTarget, filter_entries, index_palette_entries,
    launch_shell_target,
};
pub use audio_fft::{AudioSpectrumAnalyzer, SpectrumProcessor, prefers_reduced_motion};
pub use calls::detect_active_call;
pub use media::{MediaCommand, MediaMonitor};
pub use metrics::{
    AudioPeakReader, TelemetryCollector, read_master_audio_peak, read_network_summary,
    set_power_profile, step_master_volume, toggle_mute,
};
pub use power::{
    DesktopItemKind, create_desktop_item, enumerate_audio_outputs, launch_terminal_with_banner,
    lock_workstation, open_desktop_folder, open_task_manager, open_windows_uri, refresh_desktop,
    restart_system, shutdown_system, sleep_system, toggle_desktop_icons,
};
pub use shell::{ShellStatus, TaskbarGuard, install_user_shell, query_shell_status, restore_user_shell};
pub use sound::play_volume_feedback;
pub use tasks::{load_tasks, save_tasks};
pub use wallpaper::{WallpaperHost, apply_wallpaper, pick_wallpaper_dialog, query_windows_wallpaper};
pub use widgets::{load_widgets, save_widgets};
pub use wsl::probe_wsl;
