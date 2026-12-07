use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows::core::PCWSTR;

static VOLUME_WAVS: OnceLock<[Vec<u8>; 5]> = OnceLock::new();
static LAST_PLAYED: OnceLock<Mutex<Instant>> = OnceLock::new();

/// Plays a subtle macOS-inspired soft acoustic pop scaled smoothly to the volume level.
/// Uses static in-memory RIFF WAV buffers with `SND_ASYNC | SND_MEMORY` (zero disk IO, zero blocking).
pub fn play_volume_feedback(volume_percent: u8) {
    let lock = LAST_PLAYED.get_or_init(|| Mutex::new(Instant::now() - Duration::from_secs(1)));
    if let Ok(mut guard) = lock.lock() {
        if guard.elapsed() < Duration::from_millis(42) {
            return;
        }
        *guard = Instant::now();
    }

    let wavs = VOLUME_WAVS.get_or_init(|| {
        [
            synth_soft_pop_wav(520.0, 0.20),
            synth_soft_pop_wav(600.0, 0.24),
            synth_soft_pop_wav(700.0, 0.28),
            synth_soft_pop_wav(810.0, 0.32),
            synth_soft_pop_wav(930.0, 0.36),
        ]
    });

    let bucket = ((volume_percent as usize) * 4 / 100).min(4);
    let wav = &wavs[bucket];
    unsafe {
        let _ = PlaySoundW(
            PCWSTR(wav.as_ptr() as *const u16),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
    }
}

fn synth_soft_pop_wav(freq_hz: f32, amp: f32) -> Vec<u8> {
    let sample_rate = 44_100u32;
    let num_samples = 960usize; // ~21.7ms silky percussive marimba-pop
    let data_bytes = (num_samples * 2) as u32;
    let riff_size = 36 + data_bytes;

    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // Mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());

    for i in 0..num_samples {
        let t = i as f32 / sample_rate as f32;
        let u = i as f32 / num_samples as f32;
        // Fast smooth attack + warm exponential decay
        let attack = (u / 0.08).min(1.0);
        let decay = (-u * 6.5).exp();
        let env = attack * decay;
        let phase = 2.0 * std::f32::consts::PI * (freq_hz * t + 140.0 * t * (1.0 - u));
        let wave = phase.sin() + 0.25 * (phase * 2.0).sin();
        let sample = (wave * env * amp * i16::MAX as f32).clamp(-32767.0, 32767.0) as i16;
        out.extend_from_slice(&sample.to_le_bytes());
    }
    // Pad trailing 2 zero bytes for safe PCWSTR alignment
    out.extend_from_slice(&[0u8; 2]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_pcm_wav_header() {
        let wav = synth_soft_pop_wav(680.0, 0.25);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert!(wav.len() > 1000);
    }
}
