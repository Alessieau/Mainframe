use crate::layout::LayoutTree;
use crate::monitor::enumerate_monitors;
use crate::win32::{
    apply_dwm_focus_style, apply_window_rect, enumerate_user_windows, focus_window,
    get_cursor_pos, get_foreground_hwnd, is_fullscreen_on_monitor, is_valid_hwnd,
    set_window_workspace_visible,
};
use mainframe_core::{
    Direction, LayoutMode, MainframeConfig, ManagedWindow, MonitorId, MonitorInfo,
    MonitorOrientation, Rect, SpaceId, WorkspaceProfile,
};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use tracing::{debug, info};

#[derive(Debug, Clone)]
pub enum WmCommand {
    RefreshMonitors,
    SyncWindows,
    ToggleProfile,
    ToggleLayoutMode,
    ToggleLayoutModeOnMonitor(MonitorId),
    ToggleFocusedFloating,
    ToggleLinkMonitors,
    ExpectWindowOnCursorMonitor,
    Focus(Direction),
    Swap(Direction),
    SwitchSpace(SpaceId),
    SwitchSpaceOnMonitor(MonitorId, SpaceId),
    MoveFocusedToSpace(SpaceId),
    FocusChanged(isize),
}

#[derive(Debug, Clone)]
pub struct MonitorWmState {
    pub info: MonitorInfo,
    pub active_space: SpaceId,
    pub occupied_spaces_mask: u16,
    pub layout_modes: HashMap<(WorkspaceProfile, SpaceId), LayoutMode>,
    pub fullscreen_bypass: bool,
}

#[derive(Debug, Clone)]
pub struct WmSnapshot {
    pub profile: WorkspaceProfile,
    pub link_monitors: bool,
    pub focused_monitor_id: Option<MonitorId>,
    pub focused_hwnd: Option<isize>,
    pub focused_title: String,
    pub monitors: Vec<MonitorWmState>,
    pub window_count: usize,
}

pub struct WindowManager {
    pub config: MainframeConfig,
    pub profile: WorkspaceProfile,
    pub link_monitors: bool,
    pub monitors: Vec<MonitorInfo>,
    pub active_space: HashMap<MonitorId, SpaceId>,
    pub layout_modes: HashMap<(MonitorId, WorkspaceProfile, SpaceId), LayoutMode>,
    pub trees: HashMap<(MonitorId, WorkspaceProfile, SpaceId), LayoutTree>,
    pub windows: HashMap<isize, ManagedWindow>,
    pub fullscreen_monitors: HashSet<MonitorId>,
    pub focused_hwnd: Option<isize>,
    pub ignored_hwnds: Vec<isize>,
    pub pending_spawn: Option<(MonitorId, Instant)>,
}

impl WindowManager {
    pub fn new(config: MainframeConfig) -> Self {
        let monitors = enumerate_monitors();
        let mut active_space = HashMap::new();
        for mon in &monitors {
            active_space.insert(mon.id, 1);
        }
        let link_monitors = config.link_monitors_workspaces;
        Self {
            config,
            profile: WorkspaceProfile::ForgeGaming,
            link_monitors,
            monitors,
            active_space,
            layout_modes: HashMap::new(),
            trees: HashMap::new(),
            windows: HashMap::new(),
            fullscreen_monitors: HashSet::new(),
            focused_hwnd: get_foreground_hwnd(),
            ignored_hwnds: Vec::new(),
            pending_spawn: None,
        }
    }

    pub fn set_ignored_hwnds(&mut self, hwnds: Vec<isize>) {
        self.ignored_hwnds = hwnds;
    }

    /// Detects the monitor currently under the mouse cursor, falling back to focused window monitor.
    pub fn target_monitor_id(&self) -> Option<MonitorId> {
        if let Some((cx, cy)) = get_cursor_pos()
            && let Some(mon) = self.monitors.iter().find(|m| m.bounds.contains(cx, cy))
        {
            return Some(mon.id);
        }
        self.focused_monitor_id()
    }

    pub fn focused_monitor_id(&self) -> Option<MonitorId> {
        if let Some(hwnd) = self.focused_hwnd
            && let Some(win) = self.windows.get(&hwnd)
        {
            return Some(win.monitor_id);
        }
        self.monitors
            .iter()
            .find(|m| m.is_primary)
            .or_else(|| self.monitors.first())
            .map(|m| m.id)
    }

    pub fn current_layout_mode(&self, monitor_id: MonitorId) -> LayoutMode {
        let space = self.active_space.get(&monitor_id).copied().unwrap_or(1);
        self.layout_modes
            .get(&(monitor_id, self.profile, space))
            .copied()
            .unwrap_or(LayoutMode::Tiling)
    }

    pub fn handle(&mut self, cmd: WmCommand) -> bool {
        match cmd {
            WmCommand::RefreshMonitors => {
                self.monitors = enumerate_monitors();
                for mon in &self.monitors {
                    self.active_space.entry(mon.id).or_insert(1);
                }
                self.retile_all();
                true
            }
            WmCommand::SyncWindows => self.sync_windows(),
            WmCommand::ToggleProfile => {
                self.profile = self.profile.toggle();
                info!(profile = ?self.profile, "Swapped Dual-Workspace profile");
                self.apply_workspace_visibility();
                self.retile_all();
                true
            }
            WmCommand::ToggleLayoutMode => {
                if let Some(mid) = self.target_monitor_id() {
                    return self.toggle_layout_for_monitor(mid);
                }
                false
            }
            WmCommand::ToggleLayoutModeOnMonitor(mid) => self.toggle_layout_for_monitor(mid),
            WmCommand::ExpectWindowOnCursorMonitor => {
                if let Some(mid) = self.target_monitor_id() {
                    self.pending_spawn = Some((mid, Instant::now() + Duration::from_secs(5)));
                }
                false
            }
            WmCommand::ToggleLinkMonitors => {
                self.link_monitors = !self.link_monitors;
                if self.link_monitors {
                    let primary_space = self
                        .monitors
                        .iter()
                        .find(|m| m.is_primary)
                        .and_then(|m| self.active_space.get(&m.id).copied())
                        .unwrap_or(1);
                    for mon in &self.monitors {
                        self.active_space.insert(mon.id, primary_space);
                    }
                    self.apply_workspace_visibility();
                }
                self.retile_all();
                info!(linked = self.link_monitors, "Toggled dual-screen workspace link");
                true
            }
            WmCommand::ToggleFocusedFloating => {
                let Some(hwnd) = self.focused_hwnd else {
                    return false;
                };
                let Some(win) = self.windows.get_mut(&hwnd) else {
                    return false;
                };
                win.floating = !win.floating;
                let mid = win.monitor_id;
                let key = (win.monitor_id, win.profile, win.space);
                let floating = win.floating;
                let orient = self.monitor_orientation(mid);
                let tree = self.trees.entry(key).or_insert_with(|| LayoutTree::new(orient));
                if floating {
                    tree.remove(hwnd);
                } else {
                    tree.insert(hwnd, orient);
                }
                self.retile_monitor(mid);
                true
            }
            WmCommand::Focus(dir) => self.focus_neighbor(dir),
            WmCommand::Swap(dir) => self.swap_neighbor(dir),
            WmCommand::SwitchSpace(space) => {
                let space = space.clamp(1, 9);
                if self.link_monitors {
                    for mon in &self.monitors {
                        self.active_space.insert(mon.id, space);
                    }
                    self.apply_workspace_visibility();
                    self.retile_all();
                    true
                } else {
                    let Some(mid) = self.target_monitor_id() else {
                        return false;
                    };
                    self.active_space.insert(mid, space);
                    self.apply_workspace_visibility();
                    self.retile_monitor(mid);
                    true
                }
            }
            WmCommand::SwitchSpaceOnMonitor(mid, space) => {
                let space = space.clamp(1, 9);
                if self.link_monitors {
                    for mon in &self.monitors {
                        self.active_space.insert(mon.id, space);
                    }
                    self.apply_workspace_visibility();
                    self.retile_all();
                } else {
                    self.active_space.insert(mid, space);
                    self.apply_workspace_visibility();
                    self.retile_monitor(mid);
                }
                true
            }
            WmCommand::MoveFocusedToSpace(space) => {
                let Some(hwnd) = self.focused_hwnd else {
                    return false;
                };
                let space = space.clamp(1, 9);
                let dest_mid_opt = if self.link_monitors {
                    None
                } else {
                    self.target_monitor_id()
                };
                let Some(win) = self.windows.get_mut(&hwnd) else {
                    return false;
                };
                let old_mid = win.monitor_id;
                let dest_mid = dest_mid_opt.unwrap_or(old_mid);
                let old_key = (old_mid, win.profile, win.space);
                let new_key = (dest_mid, self.profile, space);
                let floating = win.floating;
                win.monitor_id = dest_mid;
                win.space = space;
                win.profile = self.profile;

                if let Some(tree) = self.trees.get_mut(&old_key) {
                    tree.remove(hwnd);
                }
                if !floating {
                    let orient = self.monitor_orientation(dest_mid);
                    self.trees
                        .entry(new_key)
                        .or_insert_with(|| LayoutTree::new(orient))
                        .insert(hwnd, orient);
                }
                self.apply_workspace_visibility();
                self.retile_monitor(old_mid);
                if dest_mid != old_mid {
                    self.retile_monitor(dest_mid);
                }
                true
            }
            WmCommand::FocusChanged(hwnd) => {
                if self.ignored_hwnds.contains(&hwnd) {
                    return false;
                }
                let prev = self.focused_hwnd;
                self.focused_hwnd = Some(hwnd);
                if let Some(old) = prev
                    && old != hwnd
                {
                    apply_dwm_focus_style(
                        old,
                        false,
                        self.profile,
                        self.config.active_border_highlight,
                    );
                }
                apply_dwm_focus_style(
                    hwnd,
                    true,
                    self.profile,
                    self.config.active_border_highlight,
                );
                true
            }
        }
    }

    pub fn sync_windows(&mut self) -> bool {
        let discovered = enumerate_user_windows(&self.ignored_hwnds);
        let seen: HashSet<isize> = discovered.iter().map(|w| w.hwnd).collect();

        // Remove closed windows (active visible windows missing from EnumWindows + destroyed inactive handles)
        let to_remove: Vec<isize> = self
            .windows
            .iter()
            .filter(|(hwnd, win)| {
                let active = self.active_space.get(&win.monitor_id).copied().unwrap_or(1);
                let gone_from_active =
                    win.profile == self.profile && win.space == active && !seen.contains(hwnd);
                gone_from_active || !is_valid_hwnd(**hwnd)
            })
            .map(|(h, _)| *h)
            .collect();

        let mut changed = !to_remove.is_empty();
        for hwnd in to_remove {
            if let Some(win) = self.windows.remove(&hwnd) {
                let key = (win.monitor_id, win.profile, win.space);
                if let Some(tree) = self.trees.get_mut(&key) {
                    tree.remove(hwnd);
                }
            }
        }

        if self.pending_spawn.is_some_and(|(_, exp)| Instant::now() > exp) {
            self.pending_spawn = None;
        }

        for w in discovered {
            let mut mon_id = self.monitor_for_rect(&w.rect);

            if let Some(existing) = self.windows.get_mut(&w.hwnd) {
                if existing.title != w.title {
                    existing.title = w.title;
                    changed = true;
                }
                existing.rect = w.rect;
                continue;
            }

            let mut routed_to_cursor_mon = false;
            if let Some((target_mid, _)) = self.pending_spawn.take() {
                mon_id = target_mid;
                routed_to_cursor_mon = true;
            }
            let active = self.active_space.get(&mon_id).copied().unwrap_or(1);

            let auto_float = w.is_popup_or_dialog
                || self
                    .config
                    .should_auto_float(&w.process_name, &w.class_name, &w.title);

            let mut final_rect = w.rect;
            if routed_to_cursor_mon && auto_float
                && let Some(mon) = self.monitors.iter().find(|m| m.id == mon_id)
            {
                let (mcx, mcy) = mon.bounds.center();
                final_rect = Rect::new(
                    mcx - w.rect.width / 2,
                    mcy - w.rect.height / 2,
                    w.rect.width,
                    w.rect.height,
                );
                apply_window_rect(w.hwnd, final_rect);
            }

            let managed = ManagedWindow {
                hwnd: w.hwnd,
                title: w.title,
                process_name: w.process_name,
                class_name: w.class_name,
                monitor_id: mon_id,
                profile: self.profile,
                space: active,
                floating: auto_float,
                rect: final_rect,
            };

            if !auto_float {
                let orient = self.monitor_orientation(mon_id);
                let key = (mon_id, self.profile, active);
                self.trees
                    .entry(key)
                    .or_insert_with(|| LayoutTree::new(orient))
                    .insert(w.hwnd, orient);
            }
            debug!(hwnd = w.hwnd, title = %managed.title, auto_float, mon_id, "Managed new window");
            self.windows.insert(w.hwnd, managed);
            changed = true;
        }

        self.refresh_fullscreen_states();

        if changed {
            self.retile_all();
        }
        changed
    }

    pub fn snapshot(&self) -> WmSnapshot {
        let focused_title = self
            .focused_hwnd
            .and_then(|h| self.windows.get(&h))
            .map(|w| w.title.clone())
            .unwrap_or_else(|| "Desktop".to_string());

        let monitors = self
            .monitors
            .iter()
            .map(|mon| {
                let active_space = self.active_space.get(&mon.id).copied().unwrap_or(1);
                let mut layout_modes = HashMap::new();
                let mut occupied_spaces_mask = 0u16;
                for s in 1..=9u8 {
                    let mode = self
                        .layout_modes
                        .get(&(mon.id, self.profile, s))
                        .copied()
                        .unwrap_or(LayoutMode::Tiling);
                    layout_modes.insert((self.profile, s), mode);
                }
                for win in self.windows.values() {
                    if win.monitor_id == mon.id && win.profile == self.profile && (1..=9).contains(&win.space) {
                        occupied_spaces_mask |= 1u16 << win.space;
                    }
                }
                MonitorWmState {
                    info: mon.clone(),
                    active_space,
                    occupied_spaces_mask,
                    layout_modes,
                    fullscreen_bypass: self.fullscreen_monitors.contains(&mon.id),
                }
            })
            .collect();

        WmSnapshot {
            profile: self.profile,
            link_monitors: self.link_monitors,
            focused_monitor_id: self.focused_monitor_id(),
            focused_hwnd: self.focused_hwnd,
            focused_title,
            monitors,
            window_count: self.windows.len(),
        }
    }

    pub fn restore_all_cloaked(&self) {
        for &hwnd in self.windows.keys() {
            set_window_workspace_visible(hwnd, true);
        }
    }

    fn refresh_fullscreen_states(&mut self) {
        self.fullscreen_monitors.clear();
        if !self.config.auto_bypass_fullscreen_games {
            return;
        }
        for mon in &self.monitors {
            for (&hwnd, win) in &self.windows {
                if win.monitor_id == mon.id
                    && win.profile == self.profile
                    && is_fullscreen_on_monitor(
                        windows::Win32::Foundation::HWND(hwnd as *mut std::ffi::c_void),
                        mon,
                    )
                {
                    self.fullscreen_monitors.insert(mon.id);
                    break;
                }
            }
        }
    }

    fn apply_workspace_visibility(&self) {
        for (&hwnd, win) in &self.windows {
            let active_space = self.active_space.get(&win.monitor_id).copied().unwrap_or(1);
            let should_show = win.profile == self.profile && win.space == active_space;
            set_window_workspace_visible(hwnd, should_show);
        }
    }

    fn retile_all(&self) {
        for mon in &self.monitors {
            self.retile_monitor(mon.id);
        }
    }

    fn retile_monitor(&self, monitor_id: MonitorId) {
        if self.fullscreen_monitors.contains(&monitor_id) {
            return;
        }
        let Some(mon) = self.monitors.iter().find(|m| m.id == monitor_id) else {
            return;
        };
        let space = self.active_space.get(&monitor_id).copied().unwrap_or(1);
        let key = (monitor_id, self.profile, space);
        if self.layout_modes.get(&key).copied().unwrap_or(LayoutMode::Tiling) != LayoutMode::Tiling
        {
            return;
        }
        let Some(tree) = self.trees.get(&key) else {
            return;
        };
        let area = mon.tiling_area(self.reserve_for_monitor(mon), self.config.outer_gap);
        let scaled_inner = (self.config.inner_gap as f32 * mon.scale_factor()).round() as i32;
        for (hwnd, rect) in tree.compute_rects(area, scaled_inner) {
            apply_window_rect(hwnd, rect);
            let focused = self.focused_hwnd == Some(hwnd);
            apply_dwm_focus_style(
                hwnd,
                focused,
                self.profile,
                self.config.active_border_highlight,
            );
        }
    }

    fn focus_neighbor(&mut self, dir: Direction) -> bool {
        let Some(hwnd) = self.focused_hwnd else {
            return false;
        };
        let Some(win) = self.windows.get(&hwnd) else {
            return false;
        };
        let mid = win.monitor_id;
        let space = win.space;
        let Some(mon) = self.monitors.iter().find(|m| m.id == mid) else {
            return false;
        };
        let Some(tree) = self.trees.get(&(mid, self.profile, space)) else {
            return false;
        };
        let area = mon.tiling_area(self.reserve_for_monitor(mon), self.config.outer_gap);
        let scaled_inner = (self.config.inner_gap as f32 * mon.scale_factor()).round() as i32;
        if let Some(target) = tree.neighbor_in_direction(area, scaled_inner, hwnd, dir) {
            focus_window(target);
            self.focused_hwnd = Some(target);
            return true;
        }
        false
    }

    fn swap_neighbor(&mut self, dir: Direction) -> bool {
        let Some(hwnd) = self.focused_hwnd else {
            return false;
        };
        let Some(win) = self.windows.get(&hwnd) else {
            return false;
        };
        let mid = win.monitor_id;
        let space = win.space;
        let Some(mon) = self.monitors.iter().find(|m| m.id == mid) else {
            return false;
        };
        let area = mon.tiling_area(self.reserve_for_monitor(mon), self.config.outer_gap);
        let scaled_inner = (self.config.inner_gap as f32 * mon.scale_factor()).round() as i32;
        let target = self
            .trees
            .get(&(mid, self.profile, space))
            .and_then(|t| t.neighbor_in_direction(area, scaled_inner, hwnd, dir));

        if let Some(other) = target
            && let Some(tree) = self.trees.get_mut(&(mid, self.profile, space))
            && tree.swap(hwnd, other)
        {
            self.retile_monitor(mid);
            return true;
        }
        false
    }

    fn monitor_for_rect(&self, rect: &Rect) -> MonitorId {
        self.monitors
            .iter()
            .max_by_key(|m| m.bounds.intersection_area(rect))
            .map(|m| m.id)
            .unwrap_or(0)
    }

    fn monitor_orientation(&self, monitor_id: MonitorId) -> MonitorOrientation {
        self.monitors
            .iter()
            .find(|m| m.id == monitor_id)
            .map(MonitorInfo::orientation)
            .unwrap_or(MonitorOrientation::Landscape)
    }

    fn toggle_layout_for_monitor(&mut self, mid: MonitorId) -> bool {
        let space = self.active_space.get(&mid).copied().unwrap_or(1);
        let key = (mid, self.profile, space);
        let next = self
            .layout_modes
            .get(&key)
            .copied()
            .unwrap_or(LayoutMode::Tiling)
            .toggle();
        self.layout_modes.insert(key, next);
        info!(monitor = mid, ?next, "Toggled monitor layout mode");
        if next == LayoutMode::Tiling {
            self.retile_monitor(mid);
        }
        true
    }

    fn reserve_for_monitor(&self, mon: &MonitorInfo) -> i32 {
        if mon.is_primary || !self.link_monitors || self.config.show_bar_on_secondary_monitors {
            self.config.top_bar_reserve
        } else {
            0
        }
    }
}
