use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PowerProfile {
    #[default]
    Balanced,
    HighPerformance,
    PowerSaver,
    Unknown,
}

impl PowerProfile {
    pub fn label(self) -> &'static str {
        match self {
            Self::Balanced => "BAL",
            Self::HighPerformance => "PERF",
            Self::PowerSaver => "ECO",
            Self::Unknown => "PWR",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PlaybackState {
    #[default]
    Stopped,
    Playing,
    Paused,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MediaArtwork {
    pub id: u64,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// Dominant linear-ready sRGB color [0..1] extracted from the cover/thumbnail.
    pub accent_srgb: [f32; 3],
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MediaSnapshot {
    pub title: String,
    pub artist: String,
    pub app_id: String,
    pub state: PlaybackState,
    pub position_secs: u32,
    pub duration_secs: u32,
    pub artwork: Option<Arc<MediaArtwork>>,
}

impl MediaSnapshot {
    pub fn is_active(&self) -> bool {
        !self.title.is_empty() && self.state != PlaybackState::Stopped
    }

    pub fn progress(&self) -> f32 {
        if self.duration_secs == 0 {
            0.0
        } else {
            (self.position_secs as f32 / self.duration_secs as f32).clamp(0.0, 1.0)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WslSnapshot {
    pub installed: bool,
    pub running_distros: Vec<String>,
    pub docker_containers: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DynamicWidgetKind {
    Timer,
    Media,
    System,
    Tasks,
}

impl DynamicWidgetKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Timer => "Timer",
            Self::Media => "Media",
            Self::System => "System",
            Self::Tasks => "Tasks",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ActiveCallSnapshot {
    pub active: bool,
    pub app_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectTask {
    pub title: String,
    pub done: bool,
}

/// Real-time spectral energy bands extracted from WASAPI loopback PCM + FFT.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AudioSpectrum {
    /// Total normalized RMS loudness in [0.0..1.0].
    pub rms: f32,
    /// Low-frequency energy (20-180 Hz) driving slow viscous displacement.
    pub bass: f32,
    /// Mid-frequency harmonic energy (180-2200 Hz) driving continuous fluid flow.
    pub mids: f32,
    /// High-frequency brilliance (2.2-14 kHz) driving delicate surface tension shimmer.
    pub highs: f32,
}

/// Active Windows audio playback endpoint exposed in Control Center.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AudioOutputDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

/// Primary active network adapter summary for Control Center.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NetworkSummary {
    pub connected: bool,
    pub interface_name: String,
    pub is_wifi: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SystemSnapshot {
    pub cpu_percent: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub ram_percent: f32,
    pub net_down_kbps: f32,
    pub net_up_kbps: f32,
    pub audio_peak: f32,
    pub audio_spectrum: AudioSpectrum,
    pub reduced_motion: bool,
    pub volume_percent: u8,
    pub muted: bool,
    pub battery_percent: Option<u8>,
    pub on_ac_power: bool,
    pub power_profile: PowerProfile,
    pub audio_devices: Vec<AudioOutputDevice>,
    pub network: NetworkSummary,
    pub media: MediaSnapshot,
    pub call: ActiveCallSnapshot,
    pub wsl: WslSnapshot,
    pub local_time_hhmm: String,
    pub local_date_short: String,
    pub local_weekday_short: String,
}

impl Default for SystemSnapshot {
    fn default() -> Self {
        Self {
            cpu_percent: 0.0,
            ram_used_gb: 0.0,
            ram_total_gb: 0.0,
            ram_percent: 0.0,
            net_down_kbps: 0.0,
            net_up_kbps: 0.0,
            audio_peak: 0.0,
            audio_spectrum: AudioSpectrum::default(),
            reduced_motion: false,
            volume_percent: 50,
            muted: false,
            battery_percent: None,
            on_ac_power: true,
            power_profile: PowerProfile::Balanced,
            audio_devices: Vec::new(),
            network: NetworkSummary::default(),
            media: MediaSnapshot::default(),
            call: ActiveCallSnapshot::default(),
            wsl: WslSnapshot::default(),
            local_time_hhmm: "--:--".to_string(),
            local_date_short: "---".to_string(),
            local_weekday_short: "---".to_string(),
        }
    }
}
