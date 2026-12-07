use serde::{Deserialize, Serialize};

/// Logical or physical screen rectangle (supports negative coordinates for multi-monitor setups).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub const fn right(&self) -> i32 {
        self.x + self.width
    }

    pub const fn bottom(&self) -> i32 {
        self.y + self.height
    }

    pub const fn center(&self) -> (i32, i32) {
        (self.x + self.width / 2, self.y + self.height / 2)
    }

    pub const fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }

    pub fn inset(&self, left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            x: self.x + left,
            y: self.y + top,
            width: (self.width - left - right).max(0),
            height: (self.height - top - bottom).max(0),
        }
    }

    pub fn intersection_area(&self, other: &Self) -> i64 {
        let ix1 = self.x.max(other.x);
        let iy1 = self.y.max(other.y);
        let ix2 = self.right().min(other.right());
        let iy2 = self.bottom().min(other.bottom());
        let w = (ix2 - ix1).max(0) as i64;
        let h = (iy2 - iy1).max(0) as i64;
        w * h
    }
}

/// Unique monitor identifier derived from Win32 HMONITOR or device name index.
pub type MonitorId = isize;

/// Workspace slot index on a given monitor (1..=9).
pub type SpaceId = u8;

/// Monitor orientation drives the default BSP split direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MonitorOrientation {
    Landscape,
    Portrait,
}

/// Physical monitor metadata discovered via Win32 + DPI + DisplayConfig.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MonitorInfo {
    pub id: MonitorId,
    pub device_name: String,
    pub is_primary: bool,
    pub bounds: Rect,
    pub work_area: Rect,
    pub dpi: u32,
    pub refresh_hz: u32,
}

impl MonitorInfo {
    pub fn orientation(&self) -> MonitorOrientation {
        if self.bounds.height > self.bounds.width {
            MonitorOrientation::Portrait
        } else {
            MonitorOrientation::Landscape
        }
    }

    pub fn scale_factor(&self) -> f32 {
        (self.dpi as f32 / 96.0).max(1.0)
    }

    /// Available tiling area after reserving space for the floating liquid top bar and outer gaps.
    pub fn tiling_area(&self, top_bar_reserve_px: i32, outer_gap_px: i32) -> Rect {
        let scaled_reserve = (top_bar_reserve_px as f32 * self.scale_factor()).round() as i32;
        let scaled_gap = (outer_gap_px as f32 * self.scale_factor()).round() as i32;
        self.bounds.inset(
            scaled_gap,
            scaled_reserve + scaled_gap,
            scaled_gap,
            scaled_gap,
        )
    }
}

/// Dual-Workspace macro context profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum WorkspaceProfile {
    /// Bare-metal gaming, 3D, audio/ASIO creation.
    #[default]
    ForgeGaming,
    /// Linux WSL2 mirrored + containers + infra engineering.
    CloudInfra,
}

impl WorkspaceProfile {
    pub fn toggle(self) -> Self {
        match self {
            Self::ForgeGaming => Self::CloudInfra,
            Self::CloudInfra => Self::ForgeGaming,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ForgeGaming => "FORGE",
            Self::CloudInfra => "CLOUD",
        }
    }
}

/// Window manager layout mode per monitor/space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum LayoutMode {
    #[default]
    Tiling,
    Floating,
}

impl LayoutMode {
    pub fn toggle(self) -> Self {
        match self {
            Self::Tiling => Self::Floating,
            Self::Floating => Self::Tiling,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Tiling => "TILING",
            Self::Floating => "FLOAT",
        }
    }
}

/// Directional focus/swap navigation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

/// Lightweight managed window descriptor passed across crates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagedWindow {
    pub hwnd: isize,
    pub title: String,
    pub process_name: String,
    pub class_name: String,
    pub monitor_id: MonitorId,
    pub profile: WorkspaceProfile,
    pub space: SpaceId,
    pub floating: bool,
    pub rect: Rect,
}

/// Visual state of the central Dynamic Island.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IslandMode {
    #[default]
    Compact,
    MediaActive,
    Expanded,
    Notification,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_negative_portrait_secondary_monitor() {
        let secondary = MonitorInfo {
            id: 2,
            device_name: r"\\.\DISPLAY2".to_string(),
            is_primary: false,
            bounds: Rect::new(1920, -567, 1080, 1920),
            work_area: Rect::new(1920, -567, 1080, 1872),
            dpi: 96,
            refresh_hz: 60,
        };
        assert_eq!(secondary.orientation(), MonitorOrientation::Portrait);
        let area = secondary.tiling_area(52, 10);
        assert_eq!(area, Rect::new(1930, -505, 1060, 1848));
    }

    #[test]
    fn landscape_primary_monitor_tiling_area() {
        let primary = MonitorInfo {
            id: 1,
            device_name: r"\\.\DISPLAY1".to_string(),
            is_primary: true,
            bounds: Rect::new(0, 0, 1920, 1080),
            work_area: Rect::new(0, 0, 1920, 1032),
            dpi: 96,
            refresh_hz: 240,
        };
        assert_eq!(primary.orientation(), MonitorOrientation::Landscape);
        assert_eq!(primary.tiling_area(52, 10), Rect::new(10, 62, 1900, 1008));
    }
}
