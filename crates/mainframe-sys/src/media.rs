use image::imageops::FilterType;
use mainframe_core::{MediaArtwork, MediaSnapshot, PlaybackState};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};

#[derive(Debug, Clone, Copy)]
pub enum MediaCommand {
    TogglePlayPause,
    NextTrack,
    PreviousTrack,
}

pub struct MediaMonitor {
    manager: Option<GlobalSystemMediaTransportControlsSessionManager>,
    cached_track_key: String,
    cached_artwork: Option<Arc<MediaArtwork>>,
    next_art_id: u64,
}

impl Default for MediaMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl MediaMonitor {
    pub fn new() -> Self {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .ok()
            .and_then(|op| op.join().ok());
        Self {
            manager,
            cached_track_key: String::new(),
            cached_artwork: None,
            next_art_id: 1,
        }
    }

    pub fn poll(&mut self) -> MediaSnapshot {
        if self.manager.is_none() {
            self.manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                .ok()
                .and_then(|op| op.join().ok());
        }
        let Some(mgr) = &self.manager else {
            return MediaSnapshot::default();
        };
        let Ok(session) = mgr.GetCurrentSession() else {
            return MediaSnapshot::default();
        };

        let app_id = session
            .SourceAppUserModelId()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default();

        let state = session
            .GetPlaybackInfo()
            .ok()
            .and_then(|info| info.PlaybackStatus().ok())
            .map(|st| match st {
                GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing => {
                    PlaybackState::Playing
                }
                GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused => {
                    PlaybackState::Paused
                }
                _ => PlaybackState::Stopped,
            })
            .unwrap_or(PlaybackState::Stopped);

        let (position_secs, duration_secs) = session
            .GetTimelineProperties()
            .ok()
            .map(|tl| {
                let pos = tl.Position().map(|t| (t.duration / 10_000_000).max(0) as u32).unwrap_or(0);
                let end = tl.EndTime().map(|t| (t.duration / 10_000_000).max(0) as u32).unwrap_or(0);
                (pos.min(end.max(pos)), end)
            })
            .unwrap_or((0, 0));

        let Ok(props) = session
            .TryGetMediaPropertiesAsync()
            .ok()
            .and_then(|op| op.join().ok())
            .ok_or(())
        else {
            return MediaSnapshot {
                app_id,
                state,
                position_secs,
                duration_secs,
                ..Default::default()
            };
        };

        let title = props.Title().map(|s| s.to_string_lossy()).unwrap_or_default();
        let artist = props.Artist().map(|s| s.to_string_lossy()).unwrap_or_default();

        let track_key = format!("{title}||{artist}");
        if track_key != self.cached_track_key {
            self.cached_track_key = track_key;
            self.cached_artwork = props
                .Thumbnail()
                .ok()
                .and_then(|thumb| decode_thumbnail(&thumb, &mut self.next_art_id));
        }

        MediaSnapshot {
            title,
            artist,
            app_id,
            state,
            position_secs,
            duration_secs,
            artwork: self.cached_artwork.clone(),
        }
    }

    pub fn send_command(&self, cmd: MediaCommand) {
        let Some(mgr) = &self.manager else {
            return;
        };
        let Ok(session) = mgr.GetCurrentSession() else {
            return;
        };
        match cmd {
            MediaCommand::TogglePlayPause => {
                if let Ok(op) = session.TryTogglePlayPauseAsync() {
                    let _ = op.join();
                }
            }
            MediaCommand::NextTrack => {
                if let Ok(op) = session.TrySkipNextAsync() {
                    let _ = op.join();
                }
            }
            MediaCommand::PreviousTrack => {
                if let Ok(op) = session.TrySkipPreviousAsync() {
                    let _ = op.join();
                }
            }
        }
    }
}

fn decode_thumbnail(
    thumb_ref: &IRandomAccessStreamReference,
    next_id: &mut u64,
) -> Option<Arc<MediaArtwork>> {
    let stream = thumb_ref.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > 8 * 1024 * 1024 {
        return None;
    }
    let input = stream.GetInputStreamAt(0).ok()?;
    let reader = DataReader::CreateDataReader(&input).ok()?;
    let loaded = reader.LoadAsync(size as u32).ok()?.join().ok()?;
    if loaded == 0 {
        return None;
    }
    let mut bytes = vec![0u8; loaded as usize];
    reader.ReadBytes(&mut bytes).ok()?;

    let dyn_img = image::load_from_memory(&bytes).ok()?;
    let resized = dyn_img.resize_to_fill(96, 96, FilterType::Triangle).to_rgba8();
    let accent_srgb = extract_vibrant_accent(resized.as_raw());

    let mut hasher = DefaultHasher::new();
    bytes.len().hash(&mut hasher);
    resized.as_raw()[..64.min(resized.as_raw().len())].hash(&mut hasher);
    *next_id += 1;
    let id = (*next_id << 32) ^ (hasher.finish() & 0xFFFF_FFFF);

    Some(Arc::new(MediaArtwork {
        id,
        width: resized.width(),
        height: resized.height(),
        rgba: resized.into_raw(),
        accent_srgb,
    }))
}

fn extract_vibrant_accent(rgba: &[u8]) -> [f32; 3] {
    let mut best_score = 0.0f32;
    let mut best_rgb = [0.42, 0.56, 0.96];
    for px in rgba.chunks_exact(4).step_by(4) {
        let r = px[0] as f32 / 255.0;
        let g = px[1] as f32 / 255.0;
        let b = px[2] as f32 / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let sat = if max > 0.05 { (max - min) / max } else { 0.0 };
        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
        // Prefer rich saturated mid-bright tones, avoid crushed black or pure white
        let score = sat * (1.0 - (luma - 0.55).abs());
        if score > best_score && luma > 0.18 && luma < 0.88 {
            best_score = score;
            best_rgb = [r, g, b];
        }
    }
    best_rgb
}
