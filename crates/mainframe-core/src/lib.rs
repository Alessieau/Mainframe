//! Core domain types, physics springs, configuration, and telemetry snapshots for Mainframe.

pub mod config;
pub mod spring;
pub mod telemetry;
pub mod types;

pub use config::{FloatingRule, HotkeyConfig, MainframeConfig};
pub use spring::{Spring, SpringConfig, SpringRect};
pub use telemetry::{
    ActiveCallSnapshot, AudioOutputDevice, AudioSpectrum, DynamicWidgetKind, MediaArtwork,
    MediaSnapshot, NetworkSummary, PlaybackState, PowerProfile, ProjectTask, SystemSnapshot,
    WslSnapshot,
};
pub use types::{
    Direction, IslandMode, LayoutMode, ManagedWindow, MonitorId, MonitorInfo, MonitorOrientation,
    Rect, SpaceId, WorkspaceProfile,
};
