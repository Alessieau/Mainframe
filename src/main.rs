mod banner;

use clap::{Parser, Subcommand};
use mainframe_core::{
    AudioSpectrum, Direction, DynamicWidgetKind, LayoutMode, MainframeConfig, PowerProfile,
    SystemSnapshot, WorkspaceProfile,
};
use mainframe_render::{
    BarAction, ContextAction, GpuOverlaySystem, GreetingKind, GreetingState, LauncherInput,
    PaletteRenderItem, PaletteState, PomodoroState, RenderState, renderer::MonitorBarState,
};
use mainframe_sys::{
    AudioSpectrumAnalyzer, BuiltInCommand, DesktopItemKind, MediaCommand, MediaMonitor,
    PaletteEntry, PaletteTarget, TaskbarGuard, TelemetryCollector, WallpaperHost,
    apply_wallpaper, create_desktop_item, detect_active_call, enumerate_audio_outputs,
    filter_entries, index_palette_entries, install_user_shell, launch_shell_target,
    launch_terminal_with_banner, load_tasks, load_widgets, lock_workstation, open_desktop_folder,
    open_task_manager, open_windows_uri, pick_wallpaper_dialog, play_volume_feedback,
    prefers_reduced_motion, probe_wsl, query_shell_status, refresh_desktop, restart_system,
    restore_user_shell, save_tasks, save_widgets, set_power_profile,
    shell::emergency_launch_explorer, shutdown_system, sleep_system, step_master_volume,
    toggle_desktop_icons, toggle_mute,
};
use mainframe_wm::{
    GlobalKeyHook, HotkeyAction, HotkeyBinding, MouseHookEvent, WindowManager, WmCommand,
    enumerate_monitors, parse_hotkey, set_popup_menu_active,
};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};
use tracing::{error, info, warn};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Console::SetConsoleCtrlHandler;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_CREATE, EVENT_OBJECT_HIDE, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MOVESIZEEND,
    MSG, PM_REMOVE, PeekMessageW, WINEVENT_OUTOFCONTEXT, WM_QUIT,
};
use windows::core::BOOL;

static SHOULD_EXIT: AtomicBool = AtomicBool::new(false);
static LIVE_AUDIO_SPECTRUM_PACKED: AtomicU64 = AtomicU64::new(0);
static WALLPAPER_PICKER_OPEN: AtomicBool = AtomicBool::new(false);
static PENDING_WALLPAPER: Mutex<Option<std::path::PathBuf>> = Mutex::new(None);

#[inline]
fn pack_spectrum(s: AudioSpectrum) -> u64 {
    let q = |v: f32| -> u64 { (v.clamp(0.0, 1.0) * 65535.0).round() as u64 };
    q(s.rms) | (q(s.bass) << 16) | (q(s.mids) << 32) | (q(s.highs) << 48)
}

#[inline]
fn unpack_spectrum(v: u64) -> AudioSpectrum {
    let inv = 1.0 / 65535.0;
    AudioSpectrum {
        rms: (v & 0xFFFF) as f32 * inv,
        bass: ((v >> 16) & 0xFFFF) as f32 * inv,
        mids: ((v >> 32) & 0xFFFF) as f32 * inv,
        highs: ((v >> 48) & 0xFFFF) as f32 * inv,
    }
}

#[derive(Parser)]
#[command(
    name = "mainframe",
    version,
    about = "MAINFRAME — Hybrid Windows 11 IoT Desktop Shell & Monochrome Liquid Compositor"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Start MAINFRAME desktop environment (defaults to safe portable Overlay mode)
    Run {
        /// Run as full Windows Shell replacement (bootstraps sihost if missing)
        #[arg(long)]
        shell: bool,
        /// Optional path to config.toml
        #[arg(long)]
        config: Option<std::path::PathBuf>,
    },
    /// Inspect dual monitors, DPI, refresh rates, GPU, WSL2, and Shell state
    Doctor {
        /// Also initialize wgpu DirectX 12 + DirectComposition surfaces and render 3 smoke frames
        #[arg(long)]
        gpu: bool,
    },
    /// Manage HKCU Winlogon\Shell replacement safely
    Shell {
        #[command(subcommand)]
        action: ShellCmd,
    },
    /// Initialize or display config.toml path
    Config {
        #[command(subcommand)]
        action: ConfigCmd,
    },
    /// Print the MAINFRAME 4-point Star ASCII art + live system telemetry
    Banner,
    /// Set or pick the active Desktop wallpaper (saved in config.toml & applied to Shell)
    Wallpaper {
        /// Optional image path; opens native file picker if omitted
        path: Option<std::path::PathBuf>,
    },
}

#[derive(Subcommand)]
enum ShellCmd {
    Status,
    Install,
    Restore,
}

#[derive(Subcommand)]
enum ConfigCmd {
    Path,
    Init,
}

std::thread_local! {
    static PENDING_WM_EVENTS: std::cell::RefCell<Vec<WmCommand>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if id_object != 0 || hwnd.0.is_null() {
        return;
    }
    let cmd = match event {
        EVENT_SYSTEM_FOREGROUND => WmCommand::FocusChanged(hwnd.0 as isize),
        _ => WmCommand::SyncWindows,
    };
    PENDING_WM_EVENTS.with(|q| q.borrow_mut().push(cmd));
}

unsafe extern "system" fn console_ctrl_handler(_ctrl_type: u32) -> BOOL {
    SHOULD_EXIT.store(true, Ordering::SeqCst);
    TaskbarGuard::restore_now();
    BOOL::from(true)
}

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = SetConsoleCtrlHandler(Some(console_ctrl_handler), true);
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    match cli.command {
        None => run_desktop(false, None),
        Some(Commands::Run { shell, config }) => run_desktop(shell, config),
        Some(Commands::Doctor { gpu }) => run_doctor(gpu),
        Some(Commands::Shell { action }) => match action {
            ShellCmd::Status => {
                let st = query_shell_status();
                println!("Shell mode : {}", st.mode_label);
                println!(
                    "Registry   : {}",
                    st.custom_shell_configured
                        .as_deref()
                        .unwrap_or("<default explorer.exe>")
                );
            }
            ShellCmd::Install => {
                let exe = std::env::current_exe().expect("Failed to locate current exe");
                match install_user_shell(&exe) {
                    Ok(()) => println!(
                        "Installed MAINFRAME user shell in HKCU Winlogon\\Shell.\n\
                         Emergency recovery hotkey: Ctrl+Alt+Shift+Backspace\n\
                         To revert anytime: mainframe shell restore"
                    ),
                    Err(e) => eprintln!("Error installing user shell: {e}"),
                }
            }
            ShellCmd::Restore => match restore_user_shell() {
                Ok(()) => println!("Restored default Windows explorer.exe shell."),
                Err(e) => eprintln!("Error restoring shell: {e}"),
            },
        },
        Some(Commands::Config { action }) => match action {
            ConfigCmd::Path => println!("{}", MainframeConfig::default_config_path().display()),
            ConfigCmd::Init => {
                let path = MainframeConfig::default_config_path();
                let cfg = MainframeConfig::default();
                match cfg.save(&path) {
                    Ok(()) => println!("Wrote default config to {}", path.display()),
                    Err(e) => eprintln!("Failed writing config: {e}"),
                }
            }
        },
        Some(Commands::Banner) => banner::print_star_banner(),
        Some(Commands::Wallpaper { path }) => {
            let chosen = path.or_else(pick_wallpaper_dialog);
            if let Some(p) = chosen {
                match apply_wallpaper(&p) {
                    Ok(()) => {
                        let cfg_path = MainframeConfig::default_config_path();
                        let mut cfg = MainframeConfig::load_or_default(None);
                        cfg.wallpaper_path = Some(p.display().to_string());
                        let _ = cfg.save(&cfg_path);
                        println!("Wallpaper set to {}", p.display());
                    }
                    Err(e) => eprintln!("Failed setting wallpaper: {e}"),
                }
            }
        }
    }
}

fn run_doctor(gpu_smoke: bool) {
    banner::print_star_banner();
    println!("=== MAINFRAME System Doctor ===");
    let monitors = enumerate_monitors();
    println!("Monitors detected: {}", monitors.len());
    for (idx, mon) in monitors.iter().enumerate() {
        println!(
            "  [{idx}] {} | {} | {:?} | bounds=({}, {}, {}x{}) | work=({}, {}, {}x{}) | {} DPI ({:.0}%) | {} Hz",
            mon.device_name,
            if mon.is_primary { "PRIMARY" } else { "SECONDARY (no bar)" },
            mon.orientation(),
            mon.bounds.x,
            mon.bounds.y,
            mon.bounds.width,
            mon.bounds.height,
            mon.work_area.x,
            mon.work_area.y,
            mon.work_area.width,
            mon.work_area.height,
            mon.dpi,
            mon.scale_factor() * 100.0,
            mon.refresh_hz
        );
    }

    let shell = query_shell_status();
    println!(
        "Shell status: {} ({:?})",
        shell.mode_label, shell.custom_shell_configured
    );

    let wsl = probe_wsl();
    println!(
        "WSL2 installed: {} | running distros: {:?} | docker containers: {}",
        wsl.installed, wsl.running_distros, wsl.docker_containers
    );

    let call = detect_active_call();
    println!("Active call: {} ({})", call.active, call.app_name);

    let entries = index_palette_entries();
    println!("Indexed Start Menu & Command entries: {}", entries.len());

    let mut tel = TelemetryCollector::new();
    let mut snap = SystemSnapshot::default();
    let mut fft = AudioSpectrumAnalyzer::new();
    std::thread::sleep(Duration::from_millis(100));
    tel.sample(&mut snap);
    snap.audio_spectrum = fft.sample();
    snap.audio_peak = snap.audio_spectrum.rms;
    snap.reduced_motion = prefers_reduced_motion();
    println!(
        "Telemetry: CPU {:.1}% | RAM {:.1}/{:.1} GB ({:.0}%) | Vol {}% (muted={}) | Power {:?}",
        snap.cpu_percent,
        snap.ram_used_gb,
        snap.ram_total_gb,
        snap.ram_percent,
        snap.volume_percent,
        snap.muted,
        snap.power_profile
    );
    println!(
        "Audio Loopback FFT: rms={:.3} bass={:.3} mids={:.3} highs={:.3} | reduced_motion={}",
        snap.audio_spectrum.rms,
        snap.audio_spectrum.bass,
        snap.audio_spectrum.mids,
        snap.audio_spectrum.highs,
        snap.reduced_motion
    );

    if gpu_smoke {
        let cfg = MainframeConfig::default();
        let mut gpu = GpuOverlaySystem::new(&monitors, cfg).expect("GPU overlay init failed");
        let state = RenderState {
            profile: WorkspaceProfile::ForgeGaming,
            link_monitors: true,
            is_loading: false,
            monitors: monitors
                .iter()
                .map(|m| MonitorBarState {
                    monitor: m.clone(),
                    active_space: 1,
                    occupied_spaces_mask: 0b10,
                    layout_mode: LayoutMode::Tiling,
                    fullscreen_bypass: false,
                })
                .collect(),
            system: snap,
            island_expanded_pinned: false,
            widget_picker_open: false,
            active_widgets: Vec::new(),
            pomodoro: PomodoroState::default(),
            tasks: Vec::new(),
            palette: PaletteState::default(),
            star_menu_open: false,
            ctrl_center_open: false,
            greeting: GreetingState::default(),
        };
        for _ in 0..3 {
            let _ = gpu.tick_and_render(&state);
            std::thread::sleep(Duration::from_millis(16));
        }
        println!("GPU DirectComposition smoke test PASSED (3 frames rendered)");
    }
}

struct LauncherModel {
    open: bool,
    query: String,
    selected_idx: usize,
    all_entries: Vec<PaletteEntry>,
}

impl LauncherModel {
    fn new() -> Self {
        Self {
            open: false,
            query: String::new(),
            selected_idx: 0,
            all_entries: index_palette_entries(),
        }
    }

    fn filtered(&self) -> Vec<&PaletteEntry> {
        filter_entries(&self.all_entries, &self.query, 6)
    }

    fn set_open(&mut self, open: bool, overlay: &mut GpuOverlaySystem) {
        if self.open == open {
            return;
        }
        self.open = open;
        if open {
            self.all_entries = index_palette_entries();
            self.query.clear();
            self.selected_idx = 0;
        }
        overlay.set_palette_focus(open);
    }

    fn render_state(&self) -> PaletteState {
        if !self.open {
            return PaletteState::default();
        }
        let filtered = self.filtered();
        let count = filtered.len();
        PaletteState {
            open: true,
            query: self.query.clone(),
            selected_idx: self.selected_idx.min(count.saturating_sub(1)),
            items: filtered
                .into_iter()
                .map(|e| PaletteRenderItem {
                    category: e.category.clone(),
                    name: e.name.clone(),
                })
                .collect(),
        }
    }
}

fn run_desktop(shell_mode: bool, config_path: Option<std::path::PathBuf>) {
    let mut config = MainframeConfig::load_or_default(config_path.as_deref());
    info!(shell_mode, "Starting MAINFRAME desktop shell");

    if shell_mode {
        let _ = std::process::Command::new("sihost.exe").spawn();
    }

    let _taskbar_guard = TaskbarGuard::acquire(!shell_mode && config.hide_windows_taskbar);

    let mut wm = WindowManager::new(config.clone());
    let wallpaper_host = if shell_mode {
        let host = WallpaperHost::start(
            &wm.monitors,
            config.wallpaper_path.as_deref().map(std::path::Path::new),
        );
        Some(host)
    } else {
        if let Some(wp) = &config.wallpaper_path {
            let _ = apply_wallpaper(std::path::Path::new(wp));
        }
        None
    };
    let mut overlay = match GpuOverlaySystem::new(&wm.monitors, config.clone()) {
        Ok(sys) => sys,
        Err(err) => {
            error!(%err, "Failed to initialize wgpu/DirectComposition Liquid Renderer");
            return;
        }
    };
    let mut ignored = overlay.overlay_hwnds();
    if let Some(wh) = &wallpaper_host {
        ignored.extend(wh.hwnds());
    }
    wm.set_ignored_hwnds(ignored);
    wm.sync_windows();

    let max_hz = wm
        .monitors
        .iter()
        .map(|m| m.refresh_hz)
        .max()
        .unwrap_or(60)
        .clamp(60, 360);
    let active_frame_dt = Duration::from_secs_f64(1.0 / max_hz as f64);

    let shared_sys = Arc::new(Mutex::new(SystemSnapshot::default()));
    let (media_tx, media_rx) = mpsc::channel::<MediaCommand>();
    spawn_sys_worker(Arc::clone(&shared_sys), media_rx);
    spawn_audio_peak_worker();

    // Global low-level Win (Super) + shortcut + Desktop right-click hook
    let bindings = build_hotkey_bindings(&config);
    let (_key_hook, hotkey_rx, mouse_rx) = GlobalKeyHook::start(bindings);

    let hook_sys = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_MOVESIZEEND,
            None,
            Some(win_event_proc),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    };
    let hook_obj = unsafe {
        SetWinEventHook(
            EVENT_OBJECT_CREATE,
            EVENT_OBJECT_HIDE,
            None,
            Some(win_event_proc),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    };

    let mut island_expanded_pinned = false;
    let mut widget_picker_open = false;
    let mut star_menu_open = false;
    let mut ctrl_center_open = false;
    let mut active_widgets = load_widgets();
    let mut power_cycle_idx = 0usize;
    let mut launcher = LauncherModel::new();
    let mut pomodoro = PomodoroState::default();
    let mut last_pomodoro_tick = Instant::now();
    let mut tasks = load_tasks();
    let mut busy_until = Instant::now() + Duration::from_millis(1200);
    let mut volume_override: Option<(u8, bool, Instant)> = None;
    let hello_start = Instant::now();
    let mut hello_dismissed = false;
    let mut pending_exit: Option<(Instant, PendingExitAction)> = None;
    let mut deferred_sys_action: Option<PendingExitAction> = None;

    info!(
        monitors = wm.monitors.len(),
        max_hz,
        "MAINFRAME live — {} launcher | {} spaces | {} link screens | {} exit",
        config.hotkeys.toggle_launcher,
        "Win+1..9",
        config.hotkeys.toggle_link_monitors,
        config.hotkeys.quit
    );

    let mut last_sync = Instant::now();

    while !SHOULD_EXIT.load(Ordering::SeqCst) {
        let loop_start = Instant::now();

        let mut msg = MSG::default();
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    SHOULD_EXIT.store(true, Ordering::SeqCst);
                } else {
                    let _ = windows::Win32::UI::WindowsAndMessaging::TranslateMessage(&msg);
                    let _ = windows::Win32::UI::WindowsAndMessaging::DispatchMessageW(&msg);
                }
            }
        }

        while let Ok(action) = hotkey_rx.try_recv() {
            handle_hotkey_action(
                action,
                &mut wm,
                &config,
                &mut island_expanded_pinned,
                &mut launcher,
                &mut overlay,
                &mut busy_until,
                &mut pending_exit,
            );
        }

        let pending: Vec<WmCommand> =
            PENDING_WM_EVENTS.with(|q| std::mem::take(&mut *q.borrow_mut()));
        for cmd in pending {
            wm.handle(cmd);
        }

        while let Ok(ev) = mouse_rx.try_recv() {
            match ev {
                MouseHookEvent::DesktopRightClick { x, y } => {
                    star_menu_open = false;
                    ctrl_center_open = false;
                    launcher.set_open(false, &mut overlay);
                    overlay.open_desktop_context_menu(x, y, &wm.monitors);
                }
                MouseHookEvent::GlobalMouseDown { x, y } => {
                    let inside = overlay
                        .popup_screen_rects()
                        .iter()
                        .any(|r| r.contains(x, y));
                    if !inside {
                        star_menu_open = false;
                        ctrl_center_open = false;
                        launcher.set_open(false, &mut overlay);
                        overlay.close_desktop_context_menu();
                    }
                }
            }
        }

        if let Some(chosen_wp) = PENDING_WALLPAPER
            .lock()
            .ok()
            .and_then(|mut g| g.take())
        {
            if let Err(err) = apply_wallpaper(&chosen_wp) {
                warn!(%err, "apply_wallpaper failed");
            } else {
                config.wallpaper_path = Some(chosen_wp.display().to_string());
                let save_path = config_path
                    .clone()
                    .unwrap_or_else(MainframeConfig::default_config_path);
                let _ = config.save(&save_path);
                if let Some(wh) = &wallpaper_host {
                    wh.set_wallpaper(&chosen_wp);
                }
            }
        }

        let (actions, key_inputs, ctx_action) = overlay.poll_inputs();
        if let Some(ctx_act) = ctx_action {
            execute_context_action(
                ctx_act,
                &mut wm,
                &config,
                &mut launcher,
                &mut overlay,
                &mut busy_until,
                &mut pending_exit,
            );
        }
        for action in actions {
            match action {
                BarAction::ToggleLauncher => {
                    star_menu_open = false;
                    ctrl_center_open = false;
                    overlay.close_desktop_context_menu();
                    let next = !launcher.open;
                    launcher.set_open(next, &mut overlay);
                    if next {
                        hello_dismissed = true;
                    }
                }
                BarAction::CloseLauncher => {
                    launcher.set_open(false, &mut overlay);
                }
                BarAction::ToggleStarMenu => {
                    ctrl_center_open = false;
                    overlay.close_desktop_context_menu();
                    launcher.set_open(false, &mut overlay);
                    star_menu_open = !star_menu_open;
                    if star_menu_open {
                        hello_dismissed = true;
                    }
                }
                BarAction::CloseStarMenu => {
                    star_menu_open = false;
                }
                BarAction::ExecStarMenuRow(idx) => {
                    star_menu_open = false;
                    execute_star_menu_row(
                        idx,
                        &mut wm,
                        &mut launcher,
                        &mut overlay,
                        &mut busy_until,
                        &mut pending_exit,
                    );
                }
                BarAction::ToggleControlCenter => {
                    star_menu_open = false;
                    overlay.close_desktop_context_menu();
                    launcher.set_open(false, &mut overlay);
                    ctrl_center_open = !ctrl_center_open;
                    if ctrl_center_open {
                        hello_dismissed = true;
                    }
                }
                BarAction::CloseControlCenter => {
                    ctrl_center_open = false;
                }
                BarAction::OpenNetSettings => {
                    ctrl_center_open = false;
                    open_windows_uri("ms-settings:network-status");
                }
                BarAction::OpenBluetoothSettings => {
                    ctrl_center_open = false;
                    open_windows_uri("ms-settings:bluetooth");
                }
                BarAction::SetPowerProfile(prof) => {
                    set_power_profile(prof);
                }
                BarAction::PickWallpaper => {
                    ctrl_center_open = false;
                    spawn_wallpaper_picker();
                }
                BarAction::OpenDisplaySettings => {
                    ctrl_center_open = false;
                    open_windows_uri("ms-settings:display");
                }
                BarAction::OpenSoundSettings => {
                    open_windows_uri("ms-settings:sound");
                }
                BarAction::ExecutePaletteRow(idx) => {
                    execute_palette_selection(
                        idx,
                        &mut launcher,
                        &mut overlay,
                        &mut wm,
                        &config,
                        &mut busy_until,
                    );
                }
                BarAction::ToggleLinkMonitors => {
                    wm.handle(WmCommand::ToggleLinkMonitors);
                }
                BarAction::ToggleProfile => {
                    wm.handle(WmCommand::ToggleProfile);
                    sync_power_plan_if_enabled(&config, wm.profile);
                    busy_until = Instant::now() + Duration::from_millis(850);
                }
                BarAction::ToggleLayoutModeOnMonitor(mid) => {
                    wm.handle(WmCommand::ToggleLayoutModeOnMonitor(mid));
                }
                BarAction::SwitchSpaceOnMonitor(mid, s) => {
                    wm.handle(WmCommand::SwitchSpaceOnMonitor(mid, s));
                }
                BarAction::ToggleIslandCollapseOrPin => {
                    if island_expanded_pinned || overlay.is_center_expanded() {
                        island_expanded_pinned = false;
                        widget_picker_open = false;
                        overlay.force_collapse_island();
                    } else {
                        island_expanded_pinned = true;
                    }
                }
                BarAction::CloseIsland => {
                    island_expanded_pinned = false;
                    widget_picker_open = false;
                    overlay.force_collapse_island();
                }
                BarAction::ToggleWidgetPicker => {
                    widget_picker_open = !widget_picker_open;
                }
                BarAction::AddWidget(kind) => {
                    if !active_widgets.contains(&kind) && active_widgets.len() < 4 {
                        active_widgets.push(kind);
                        save_widgets(&active_widgets);
                    }
                    widget_picker_open = false;
                }
                BarAction::RemoveWidget(idx) => {
                    if idx < active_widgets.len() {
                        active_widgets.remove(idx);
                        save_widgets(&active_widgets);
                    }
                }
                BarAction::TimerToggle => {
                    pomodoro.running = !pomodoro.running;
                    last_pomodoro_tick = Instant::now();
                }
                BarAction::TimerReset => {
                    pomodoro.running = false;
                    pomodoro.remaining_secs = 25 * 60;
                }
                BarAction::TimerAdd5Min => {
                    pomodoro.remaining_secs = (pomodoro.remaining_secs + 5 * 60).min(99 * 60);
                }
                BarAction::MediaPrev => {
                    let _ = media_tx.send(MediaCommand::PreviousTrack);
                }
                BarAction::MediaPlayPause => {
                    let _ = media_tx.send(MediaCommand::TogglePlayPause);
                }
                BarAction::MediaNext => {
                    let _ = media_tx.send(MediaCommand::NextTrack);
                }
                BarAction::ToggleTask(idx) => {
                    if let Some(t) = tasks.get_mut(idx) {
                        t.done = !t.done;
                        save_tasks(&tasks);
                    }
                }
                BarAction::ToggleSystemWidget => {
                    if !active_widgets.contains(&DynamicWidgetKind::System)
                        && active_widgets.len() < 4
                    {
                        active_widgets.push(DynamicWidgetKind::System);
                        save_widgets(&active_widgets);
                        island_expanded_pinned = true;
                    } else {
                        island_expanded_pinned = !island_expanded_pinned;
                        if !island_expanded_pinned {
                            widget_picker_open = false;
                            overlay.force_collapse_island();
                        }
                    }
                }
                BarAction::CyclePowerProfile => {
                    power_cycle_idx = (power_cycle_idx + 1) % 3;
                    let target = match power_cycle_idx {
                        0 => PowerProfile::Balanced,
                        1 => PowerProfile::HighPerformance,
                        _ => PowerProfile::PowerSaver,
                    };
                    set_power_profile(target);
                }
                BarAction::ToggleMute => {
                    if let Some((vol, muted)) = toggle_mute() {
                        volume_override = Some((vol, muted, Instant::now() + Duration::from_millis(700)));
                        if !muted {
                            play_volume_feedback(vol);
                        }
                    }
                }
                BarAction::VolumeStep(delta) => {
                    if let Some((vol, muted)) = step_master_volume(delta) {
                        volume_override = Some((vol, muted, Instant::now() + Duration::from_millis(700)));
                        play_volume_feedback(vol);
                    }
                }
            }
        }

        if pomodoro.running && last_pomodoro_tick.elapsed() >= Duration::from_secs(1) {
            last_pomodoro_tick += Duration::from_secs(1);
            if pomodoro.remaining_secs > 0 {
                pomodoro.remaining_secs -= 1;
            } else {
                pomodoro.running = false;
            }
        }

        if launcher.open {
            for key in key_inputs {
                match key {
                    LauncherInput::Char(ch) => {
                        launcher.query.push(ch);
                        launcher.selected_idx = 0;
                    }
                    LauncherInput::Backspace => {
                        launcher.query.pop();
                        launcher.selected_idx = 0;
                    }
                    LauncherInput::MoveUp => {
                        launcher.selected_idx = launcher.selected_idx.saturating_sub(1);
                    }
                    LauncherInput::MoveDown => {
                        let max_idx = launcher.filtered().len().saturating_sub(1);
                        launcher.selected_idx = (launcher.selected_idx + 1).min(max_idx);
                    }
                    LauncherInput::Confirm => {
                        let sel = launcher.selected_idx;
                        execute_palette_selection(
                            sel,
                            &mut launcher,
                            &mut overlay,
                            &mut wm,
                            &config,
                            &mut busy_until,
                        );
                    }
                    LauncherInput::Close => {
                        launcher.set_open(false, &mut overlay);
                    }
                }
            }
        }

        if last_sync.elapsed() >= Duration::from_millis(750) {
            wm.sync_windows();
            last_sync = Instant::now();
        }

        let wm_snap = wm.snapshot();
        let mut sys_snap = shared_sys.lock().map(|g| g.clone()).unwrap_or_default();
        let live_spec = unpack_spectrum(LIVE_AUDIO_SPECTRUM_PACKED.load(Ordering::Relaxed));
        sys_snap.audio_spectrum = live_spec;
        sys_snap.audio_peak = live_spec.rms;
        if let Some((v, m, exp)) = volume_override {
            if Instant::now() < exp {
                sys_snap.volume_percent = v;
                sys_snap.muted = m;
            } else {
                volume_override = None;
            }
        }

        if pending_exit.is_some() {
            star_menu_open = false;
            ctrl_center_open = false;
            island_expanded_pinned = false;
            launcher.set_open(false, &mut overlay);
            overlay.close_desktop_context_menu();
            overlay.force_collapse_island();
        } else if island_expanded_pinned || launcher.open || star_menu_open || ctrl_center_open {
            hello_dismissed = true;
        }

        set_popup_menu_active(
            launcher.open || star_menu_open || ctrl_center_open || overlay.is_context_menu_open(),
        );

        let (greeting, finished_exit) = compute_greeting_state(
            hello_start,
            &pending_exit,
            hello_dismissed,
            sys_snap.reduced_motion,
        );
        if let Some(exit_act) = finished_exit {
            deferred_sys_action = Some(exit_act);
            SHOULD_EXIT.store(true, Ordering::SeqCst);
            break;
        }

        let is_loading = Instant::now() < busy_until;
        let render_state = RenderState {
            profile: wm_snap.profile,
            link_monitors: wm_snap.link_monitors,
            is_loading,
            monitors: wm_snap
                .monitors
                .into_iter()
                .map(|m| {
                    let mode = m
                        .layout_modes
                        .get(&(wm_snap.profile, m.active_space))
                        .copied()
                        .unwrap_or(LayoutMode::Tiling);
                    MonitorBarState {
                        monitor: m.info,
                        active_space: m.active_space,
                        occupied_spaces_mask: m.occupied_spaces_mask,
                        layout_mode: mode,
                        fullscreen_bypass: m.fullscreen_bypass,
                    }
                })
                .collect(),
            system: sys_snap,
            island_expanded_pinned,
            widget_picker_open,
            active_widgets: active_widgets.clone(),
            pomodoro: pomodoro.clone(),
            tasks: tasks.clone(),
            palette: launcher.render_state(),
            star_menu_open,
            ctrl_center_open,
            greeting,
        };

        let animating = overlay.tick_and_render(&render_state);

        let budget = if animating || launcher.open || greeting.alpha > 0.005 {
            active_frame_dt
        } else {
            Duration::from_millis(24)
        };
        let elapsed = loop_start.elapsed();
        if elapsed < budget {
            std::thread::sleep(budget - elapsed);
        }
    }

    launcher.set_open(false, &mut overlay);
    wm.restore_all_cloaked();
    unsafe {
        if !hook_sys.0.is_null() {
            let _ = UnhookWinEvent(hook_sys);
        }
        if !hook_obj.0.is_null() {
            let _ = UnhookWinEvent(hook_obj);
        }
    }
    match deferred_sys_action {
        Some(PendingExitAction::RestartWindows) => restart_system(),
        Some(PendingExitAction::ShutdownWindows) => shutdown_system(),
        Some(PendingExitAction::QuitOnly) | None => {}
    }
    info!("MAINFRAME exited cleanly");
}

fn execute_palette_selection(
    idx: usize,
    launcher: &mut LauncherModel,
    overlay: &mut GpuOverlaySystem,
    wm: &mut WindowManager,
    config: &MainframeConfig,
    busy_until: &mut Instant,
) {
    let target = launcher.filtered().get(idx).map(|e| e.target.clone());
    launcher.set_open(false, overlay);

    let Some(target) = target else {
        return;
    };
    match target {
        PaletteTarget::ShellPath(path) => {
            wm.handle(WmCommand::ExpectWindowOnCursorMonitor);
            launch_shell_target(&path.to_string_lossy());
            *busy_until = Instant::now() + Duration::from_millis(1200);
        }
        PaletteTarget::SystemUri(uri) => {
            wm.handle(WmCommand::ExpectWindowOnCursorMonitor);
            launch_shell_target(&uri);
            *busy_until = Instant::now() + Duration::from_millis(1200);
        }
        PaletteTarget::Command(cmd) => match cmd {
            BuiltInCommand::ToggleProfile => {
                wm.handle(WmCommand::ToggleProfile);
                sync_power_plan_if_enabled(config, wm.profile);
                *busy_until = Instant::now() + Duration::from_millis(850);
            }
            BuiltInCommand::ToggleLayoutMode => {
                wm.handle(WmCommand::ToggleLayoutMode);
            }
            BuiltInCommand::ToggleFocusedFloating => {
                wm.handle(WmCommand::ToggleFocusedFloating);
            }
            BuiltInCommand::ToggleFullscreen => {
                wm.handle(WmCommand::ToggleFullscreen);
            }
            BuiltInCommand::LaunchTerminal => {
                wm.handle(WmCommand::ExpectWindowOnCursorMonitor);
                launch_terminal_for_profile(wm.profile);
                *busy_until = Instant::now() + Duration::from_millis(1000);
            }
            BuiltInCommand::PowerHighPerformance => {
                set_power_profile(PowerProfile::HighPerformance);
            }
            BuiltInCommand::PowerBalanced => {
                set_power_profile(PowerProfile::Balanced);
            }
            BuiltInCommand::PowerSaver => {
                set_power_profile(PowerProfile::PowerSaver);
            }
            BuiltInCommand::RestoreExplorerAndExit => {
                emergency_launch_explorer();
                SHOULD_EXIT.store(true, Ordering::SeqCst);
            }
        },
    }
}

fn spawn_wallpaper_picker() {
    if WALLPAPER_PICKER_OPEN.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let picked = pick_wallpaper_dialog();
        if let Some(p) = picked
            && let Ok(mut guard) = PENDING_WALLPAPER.lock()
        {
            *guard = Some(p);
        }
        WALLPAPER_PICKER_OPEN.store(false, Ordering::SeqCst);
    });
}

fn execute_star_menu_row(
    idx: usize,
    wm: &mut WindowManager,
    launcher: &mut LauncherModel,
    overlay: &mut GpuOverlaySystem,
    busy_until: &mut Instant,
    pending_exit: &mut Option<(Instant, PendingExitAction)>,
) {
    match idx {
        0 => open_windows_uri("ms-settings:about"),
        1 => launcher.set_open(true, overlay),
        2 => open_windows_uri("ms-settings:"),
        3 => {
            wm.handle(WmCommand::ExpectWindowOnCursorMonitor);
            open_desktop_folder();
            *busy_until = Instant::now() + Duration::from_millis(850);
        }
        4 => {
            wm.handle(WmCommand::ExpectWindowOnCursorMonitor);
            launch_terminal_for_profile(wm.profile);
            *busy_until = Instant::now() + Duration::from_millis(850);
        }
        5 => spawn_wallpaper_picker(),
        6 => lock_workstation(),
        7 => sleep_system(),
        8 => *pending_exit = Some((Instant::now(), PendingExitAction::RestartWindows)),
        9 => *pending_exit = Some((Instant::now(), PendingExitAction::ShutdownWindows)),
        _ => {}
    }
}

fn execute_context_action(
    action: ContextAction,
    wm: &mut WindowManager,
    _config: &MainframeConfig,
    launcher: &mut LauncherModel,
    overlay: &mut GpuOverlaySystem,
    busy_until: &mut Instant,
    pending_exit: &mut Option<(Instant, PendingExitAction)>,
) {
    match action {
        ContextAction::NewFolder => {
            let _ = create_desktop_item(DesktopItemKind::Folder);
        }
        ContextAction::NewTextFile => {
            let _ = create_desktop_item(DesktopItemKind::TextFile);
        }
        ContextAction::NewPowerShell => {
            let _ = create_desktop_item(DesktopItemKind::PowerShellScript);
        }
        ContextAction::OpenTerminalHere => {
            wm.handle(WmCommand::ExpectWindowOnCursorMonitor);
            let desktop = std::env::var_os("USERPROFILE")
                .map(|p| std::path::PathBuf::from(p).join("Desktop"));
            launch_terminal_with_banner(
                desktop.as_deref(),
                wm.profile == WorkspaceProfile::CloudInfra,
            );
            *busy_until = Instant::now() + Duration::from_millis(850);
        }
        ContextAction::RefreshDesktop => {
            refresh_desktop();
            wm.sync_windows();
        }
        ContextAction::ToggleDesktopIcons => {
            let _ = toggle_desktop_icons();
        }
        ContextAction::OpenDesktopInExplorer => {
            wm.handle(WmCommand::ExpectWindowOnCursorMonitor);
            open_desktop_folder();
            *busy_until = Instant::now() + Duration::from_millis(850);
        }
        ContextAction::ToggleLayoutMode => {
            wm.handle(WmCommand::ToggleLayoutMode);
        }
        ContextAction::PickWallpaper => spawn_wallpaper_picker(),
        ContextAction::OpenDisplaySettings => open_windows_uri("ms-settings:display"),
        ContextAction::OpenPersonalization => {
            open_windows_uri("ms-settings:personalization-background")
        }
        ContextAction::OpenTaskManager => open_task_manager(),
        ContextAction::OpenSpotlight => launcher.set_open(true, overlay),
        ContextAction::LockScreen => lock_workstation(),
        ContextAction::SleepSystem => sleep_system(),
        ContextAction::RestartSystem => {
            *pending_exit = Some((Instant::now(), PendingExitAction::RestartWindows));
        }
        ContextAction::ShutdownSystem => {
            *pending_exit = Some((Instant::now(), PendingExitAction::ShutdownWindows));
        }
    }
}

fn launch_terminal_for_profile(profile: WorkspaceProfile) {
    launch_terminal_with_banner(None, profile == WorkspaceProfile::CloudInfra);
}

fn spawn_audio_peak_worker() {
    std::thread::spawn(move || {
        let mut analyzer = AudioSpectrumAnalyzer::new();
        while !SHOULD_EXIT.load(Ordering::SeqCst) {
            let spec = analyzer.sample();
            LIVE_AUDIO_SPECTRUM_PACKED.store(pack_spectrum(spec), Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(16));
        }
    });
}

fn spawn_sys_worker(shared: Arc<Mutex<SystemSnapshot>>, media_rx: mpsc::Receiver<MediaCommand>) {
    std::thread::spawn(move || {
        let mut collector = TelemetryCollector::new();
        let mut media = MediaMonitor::new();
        let mut last_wsl = Instant::now() - Duration::from_secs(10);
        let mut last_call = Instant::now() - Duration::from_secs(10);
        let mut last_audio_list = Instant::now() - Duration::from_secs(10);
        let mut cached_wsl = probe_wsl();
        let mut cached_call = detect_active_call();
        let mut cached_audio_devs = enumerate_audio_outputs();

        while !SHOULD_EXIT.load(Ordering::SeqCst) {
            while let Ok(cmd) = media_rx.try_recv() {
                media.send_command(cmd);
            }

            let mut next = SystemSnapshot::default();
            collector.sample(&mut next);
            next.media = media.poll();
            next.reduced_motion = prefers_reduced_motion();

            if last_wsl.elapsed() >= Duration::from_secs(4) {
                cached_wsl = probe_wsl();
                last_wsl = Instant::now();
            }
            if last_call.elapsed() >= Duration::from_secs(2) {
                cached_call = detect_active_call();
                last_call = Instant::now();
            }
            if last_audio_list.elapsed() >= Duration::from_secs(3) {
                cached_audio_devs = enumerate_audio_outputs();
                last_audio_list = Instant::now();
            }
            next.wsl = cached_wsl.clone();
            next.call = cached_call.clone();
            next.audio_devices = cached_audio_devs.clone();

            if let Ok(mut guard) = shared.lock() {
                *guard = next;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

fn build_hotkey_bindings(config: &MainframeConfig) -> Vec<HotkeyBinding> {
    let specs: &[(&str, HotkeyAction)] = &[
        (&config.hotkeys.toggle_launcher, HotkeyAction::ToggleLauncher),
        (&config.hotkeys.toggle_profile, HotkeyAction::ToggleProfile),
        (&config.hotkeys.toggle_layout_mode, HotkeyAction::ToggleLayoutMode),
        (&config.hotkeys.toggle_window_floating, HotkeyAction::ToggleWindowFloating),
        (&config.hotkeys.toggle_fullscreen, HotkeyAction::ToggleFullscreen),
        (&config.hotkeys.toggle_link_monitors, HotkeyAction::ToggleLinkMonitors),
        (&config.hotkeys.focus_left, HotkeyAction::Focus(Direction::Left)),
        (&config.hotkeys.focus_right, HotkeyAction::Focus(Direction::Right)),
        (&config.hotkeys.focus_up, HotkeyAction::Focus(Direction::Up)),
        (&config.hotkeys.focus_down, HotkeyAction::Focus(Direction::Down)),
        (&config.hotkeys.swap_left, HotkeyAction::Swap(Direction::Left)),
        (&config.hotkeys.swap_right, HotkeyAction::Swap(Direction::Right)),
        (&config.hotkeys.toggle_island, HotkeyAction::ToggleIsland),
        (&config.hotkeys.space_1, HotkeyAction::SwitchSpace(1)),
        (&config.hotkeys.space_2, HotkeyAction::SwitchSpace(2)),
        (&config.hotkeys.space_3, HotkeyAction::SwitchSpace(3)),
        (&config.hotkeys.space_4, HotkeyAction::SwitchSpace(4)),
        (&config.hotkeys.space_5, HotkeyAction::SwitchSpace(5)),
        (&config.hotkeys.space_6, HotkeyAction::SwitchSpace(6)),
        (&config.hotkeys.space_7, HotkeyAction::SwitchSpace(7)),
        (&config.hotkeys.space_8, HotkeyAction::SwitchSpace(8)),
        (&config.hotkeys.space_9, HotkeyAction::SwitchSpace(9)),
        (&config.hotkeys.move_space_1, HotkeyAction::MoveToSpace(1)),
        (&config.hotkeys.move_space_2, HotkeyAction::MoveToSpace(2)),
        (&config.hotkeys.move_space_3, HotkeyAction::MoveToSpace(3)),
        (&config.hotkeys.move_space_4, HotkeyAction::MoveToSpace(4)),
        (&config.hotkeys.move_space_5, HotkeyAction::MoveToSpace(5)),
        (&config.hotkeys.move_space_6, HotkeyAction::MoveToSpace(6)),
        (&config.hotkeys.move_space_7, HotkeyAction::MoveToSpace(7)),
        (&config.hotkeys.move_space_8, HotkeyAction::MoveToSpace(8)),
        (&config.hotkeys.move_space_9, HotkeyAction::MoveToSpace(9)),
        (&config.hotkeys.launch_terminal, HotkeyAction::LaunchTerminal),
        (&config.hotkeys.quit, HotkeyAction::Quit),
        ("Ctrl+Alt+Shift+Backspace", HotkeyAction::EmergencyRestoreShell),
    ];

    let mut out = Vec::new();
    for (idx, (spec, action)) in specs.iter().enumerate() {
        let Some((mods, vk)) = parse_hotkey(spec) else {
            warn!(%spec, "Invalid hotkey syntax");
            continue;
        };
        out.push(HotkeyBinding {
            id: (idx + 1) as i32,
            modifiers: mods,
            vk,
            action: *action,
        });
    }
    out
}

fn handle_hotkey_action(
    action: HotkeyAction,
    wm: &mut WindowManager,
    config: &MainframeConfig,
    island_expanded_pinned: &mut bool,
    launcher: &mut LauncherModel,
    overlay: &mut GpuOverlaySystem,
    busy_until: &mut Instant,
    pending_exit: &mut Option<(Instant, PendingExitAction)>,
) {
    match action {
        HotkeyAction::ToggleLauncher => {
            let next = !launcher.open;
            launcher.set_open(next, overlay);
        }
        HotkeyAction::ToggleProfile => {
            wm.handle(WmCommand::ToggleProfile);
            sync_power_plan_if_enabled(config, wm.profile);
            *busy_until = Instant::now() + Duration::from_millis(850);
        }
        HotkeyAction::ToggleLayoutMode => {
            wm.handle(WmCommand::ToggleLayoutMode);
        }
        HotkeyAction::ToggleWindowFloating => {
            wm.handle(WmCommand::ToggleFocusedFloating);
        }
        HotkeyAction::ToggleFullscreen => {
            wm.handle(WmCommand::ToggleFullscreen);
        }
        HotkeyAction::ToggleLinkMonitors => {
            wm.handle(WmCommand::ToggleLinkMonitors);
        }
        HotkeyAction::Focus(dir) => {
            wm.handle(WmCommand::Focus(dir));
        }
        HotkeyAction::Swap(dir) => {
            wm.handle(WmCommand::Swap(dir));
        }
        HotkeyAction::ToggleIsland => {
            *island_expanded_pinned = !*island_expanded_pinned;
            if !*island_expanded_pinned {
                overlay.force_collapse_island();
            }
        }
        HotkeyAction::SwitchSpace(s) => {
            wm.handle(WmCommand::SwitchSpace(s));
        }
        HotkeyAction::MoveToSpace(s) => {
            wm.handle(WmCommand::MoveFocusedToSpace(s));
        }
        HotkeyAction::LaunchTerminal => {
            wm.handle(WmCommand::ExpectWindowOnCursorMonitor);
            launch_terminal_for_profile(wm.profile);
            *busy_until = Instant::now() + Duration::from_millis(1000);
        }
        HotkeyAction::EmergencyRestoreShell => {
            emergency_launch_explorer();
            SHOULD_EXIT.store(true, Ordering::SeqCst);
        }
        HotkeyAction::Quit => {
            if pending_exit.is_some() {
                SHOULD_EXIT.store(true, Ordering::SeqCst);
            } else {
                *pending_exit = Some((Instant::now(), PendingExitAction::QuitOnly));
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingExitAction {
    QuitOnly,
    RestartWindows,
    ShutdownWindows,
}

fn smoothstep01(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span = (edge1 - edge0).max(1e-5);
    let t = ((x - edge0) / span).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn compute_greeting_state(
    hello_start: Instant,
    pending_exit: &Option<(Instant, PendingExitAction)>,
    interacted: bool,
    reduced_motion: bool,
) -> (GreetingState, Option<PendingExitAction>) {
    if let Some((exit_started, exit_kind)) = pending_exit {
        let e = exit_started.elapsed().as_secs_f32();
        let total = if reduced_motion { 0.45 } else { 1.65 };
        if e >= total {
            return (GreetingState::default(), Some(*exit_kind));
        }
        let alpha = if reduced_motion {
            smoothstep01(0.0, 0.08, e) * (1.0 - smoothstep01(0.30, 0.45, e))
        } else {
            smoothstep01(0.0, 0.16, e) * (1.0 - smoothstep01(1.38, 1.65, e))
        };
        let progress = if reduced_motion {
            1.0
        } else {
            smoothstep01(0.08, 1.05, e)
        };
        let glow = if reduced_motion {
            0.0
        } else {
            1.0 - smoothstep01(0.95, 1.45, e)
        };
        return (
            GreetingState {
                kind: GreetingKind::Goodbye,
                progress,
                alpha,
                glow,
            },
            None,
        );
    }

    if interacted {
        return (GreetingState::default(), None);
    }

    let h = hello_start.elapsed().as_secs_f32();
    let total_h = if reduced_motion { 1.60 } else { 3.15 };
    if h >= total_h {
        return (GreetingState::default(), None);
    }
    let alpha = if reduced_motion {
        smoothstep01(0.0, 0.15, h) * (1.0 - smoothstep01(1.30, 1.60, h))
    } else {
        smoothstep01(0.0, 0.24, h) * (1.0 - smoothstep01(2.58, 3.15, h))
    };
    let progress = if reduced_motion {
        1.0
    } else {
        smoothstep01(0.14, 1.55, h)
    };
    let glow = if reduced_motion {
        0.0
    } else {
        1.0 - smoothstep01(1.45, 2.30, h)
    };
    (
        GreetingState {
            kind: GreetingKind::Hello,
            progress,
            alpha,
            glow,
        },
        None,
    )
}

fn sync_power_plan_if_enabled(config: &MainframeConfig, profile: WorkspaceProfile) {
    if !config.sync_power_plan_on_profile_swap {
        return;
    }
    match profile {
        WorkspaceProfile::ForgeGaming => {
            set_power_profile(PowerProfile::HighPerformance);
        }
        WorkspaceProfile::CloudInfra => {
            set_power_profile(PowerProfile::Balanced);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greeting_sequence_transitions_hello_and_goodbye() {
        let now = Instant::now();
        let (mid_hello, exit_none) =
            compute_greeting_state(now - Duration::from_millis(850), &None, false, false);
        assert_eq!(mid_hello.kind, GreetingKind::Hello);
        assert!(mid_hello.progress > 0.3 && mid_hello.progress < 0.75);
        assert!(mid_hello.alpha > 0.9);
        assert!(exit_none.is_none());

        let (done_hello, _) =
            compute_greeting_state(now - Duration::from_secs(4), &None, false, false);
        assert_eq!(done_hello.kind, GreetingKind::None);

        let (dismissed, _) =
            compute_greeting_state(now - Duration::from_millis(400), &None, true, false);
        assert_eq!(dismissed.kind, GreetingKind::None);

        let exit_pending = Some((now - Duration::from_millis(600), PendingExitAction::QuitOnly));
        let (mid_bye, done_now) = compute_greeting_state(now, &exit_pending, true, false);
        assert_eq!(mid_bye.kind, GreetingKind::Goodbye);
        assert!(mid_bye.progress > 0.3 && mid_bye.alpha > 0.9);
        assert!(done_now.is_none());

        let exit_done = Some((
            now - Duration::from_millis(1800),
            PendingExitAction::QuitOnly,
        ));
        let (_, ready) = compute_greeting_state(now, &exit_done, true, false);
        assert_eq!(ready, Some(PendingExitAction::QuitOnly));
    }
}
