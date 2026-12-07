//! Real-time WASAPI loopback PCM capture + pure-Rust 1024-point Hann-windowed FFT,
//! plus Windows reduced-motion accessibility query.

use crate::metrics::AudioPeakReader;
use mainframe_core::AudioSpectrum;
use std::f32::consts::TAU;
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
    IAudioCaptureClient, IAudioClient, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
    WAVEFORMATEX, WAVEFORMATEXTENSIBLE, eConsole, eMultimedia, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};

const FFT_SIZE: usize = 1024;
const SILENCE_RMS_GATE: f32 = 0.00022;
const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT: windows::core::GUID =
    windows::core::GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);
const AUDCLNT_E_DEVICE_INVALIDATED_HRESULT: i32 = 0x8889_0004u32 as i32;

/// Queries Windows accessibility (`SPI_GETCLIENTAREAANIMATION`).
/// Returns `true` when client-area animations are disabled (`prefers-reduced-motion`).
pub fn prefers_reduced_motion() -> bool {
    let mut enabled: i32 = 1;
    let res = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut enabled as *mut i32).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    res.is_ok() && enabled == 0
}

#[derive(Debug, Clone, Copy)]
enum SampleFormat {
    Float32,
    Pcm16,
}

#[derive(Debug, Clone, Copy)]
struct StreamFormat {
    sample_rate: u32,
    channels: usize,
    sample_format: SampleFormat,
}

/// Pure-Rust real-to-complex FFT analyzer maintaining a 1024-sample mono ring buffer.
pub struct SpectrumProcessor {
    ring: [f32; FFT_SIZE],
    cursor: usize,
    hann: [f32; FFT_SIZE],
    sample_rate: u32,
    agc_peak: f32,
    smoothed: AudioSpectrum,
}

impl SpectrumProcessor {
    pub fn new(sample_rate: u32) -> Self {
        let mut hann = [0.0f32; FFT_SIZE];
        let denom = (FFT_SIZE - 1) as f32;
        for (i, w) in hann.iter_mut().enumerate() {
            *w = 0.5 * (1.0 - (TAU * i as f32 / denom).cos());
        }
        Self {
            ring: [0.0; FFT_SIZE],
            cursor: 0,
            hann,
            sample_rate: sample_rate.max(8_000),
            agc_peak: 0.12,
            smoothed: AudioSpectrum::default(),
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        self.sample_rate = sample_rate.max(8_000);
    }

    pub fn push_mono(&mut self, samples: &[f32]) {
        for &s in samples {
            self.ring[self.cursor] = s.clamp(-1.0, 1.0);
            self.cursor = (self.cursor + 1) % FFT_SIZE;
        }
    }

    pub fn push_silence(&mut self, count: usize) {
        let n = count.min(FFT_SIZE);
        for _ in 0..n {
            self.ring[self.cursor] = 0.0;
            self.cursor = (self.cursor + 1) % FFT_SIZE;
        }
    }

    /// Computes instantaneous + lightly stabilized spectral energy bands (`bass`, `mids`, `highs`, `rms`).
    pub fn compute_spectrum(&mut self) -> AudioSpectrum {
        let mut re = [0.0f32; FFT_SIZE];
        let mut im = [0.0f32; FFT_SIZE];

        let mut sum_sq = 0.0f32;
        for i in 0..FFT_SIZE {
            let s = self.ring[(self.cursor + i) % FFT_SIZE];
            sum_sq += s * s;
            re[i] = s * self.hann[i];
        }

        let raw_rms = (sum_sq / FFT_SIZE as f32).sqrt();
        if raw_rms < SILENCE_RMS_GATE {
            // Fast clean decay to exact zero when silent so ambient glass rests undisturbed.
            let decay = 0.70;
            self.agc_peak = (self.agc_peak * 0.992).max(0.08);
            self.smoothed.rms = zero_snap(self.smoothed.rms * decay);
            self.smoothed.bass = zero_snap(self.smoothed.bass * decay);
            self.smoothed.mids = zero_snap(self.smoothed.mids * decay);
            self.smoothed.highs = zero_snap(self.smoothed.highs * decay);
            return self.smoothed;
        }

        fft_in_place(&mut re, &mut im);

        let bin_hz = self.sample_rate as f32 / FFT_SIZE as f32;
        let nyquist_bins = FFT_SIZE / 2;
        // Coherent gain of Hann window is 0.5; single-sided magnitude normalization = 2 / (N * 0.5) = 4 / N.
        let norm = 4.0 / FFT_SIZE as f32;

        let mut bass_energy = 0.0f32;
        let mut bass_peak = 0.0f32;
        let mut bass_count = 0usize;

        let mut mid_energy = 0.0f32;
        let mut mid_peak = 0.0f32;
        let mut mid_count = 0usize;

        let mut high_energy = 0.0f32;
        let mut high_peak = 0.0f32;
        let mut high_count = 0usize;

        for bin in 1..nyquist_bins {
            let freq = bin as f32 * bin_hz;
            if freq > 14_000.0 {
                break;
            }
            let mag = (re[bin] * re[bin] + im[bin] * im[bin]).sqrt() * norm;
            if (20.0..180.0).contains(&freq) {
                bass_energy += mag * mag;
                bass_peak = bass_peak.max(mag);
                bass_count += 1;
            } else if (180.0..2_200.0).contains(&freq) {
                mid_energy += mag * mag;
                mid_peak = mid_peak.max(mag);
                mid_count += 1;
            } else if (2_200.0..=14_000.0).contains(&freq) {
                high_energy += mag * mag;
                high_peak = high_peak.max(mag);
                high_count += 1;
            }
        }

        let bass_raw = if bass_count > 0 {
            let band_rms = (bass_energy / bass_count as f32).sqrt();
            0.66 * bass_peak + 0.34 * band_rms
        } else {
            0.0
        };
        let mids_raw = if mid_count > 0 {
            let band_rms = (mid_energy / mid_count as f32).sqrt();
            0.55 * mid_peak + 0.45 * band_rms
        } else {
            0.0
        };
        let highs_raw = if high_count > 0 {
            let band_rms = (high_energy / high_count as f32).sqrt();
            0.50 * high_peak + 0.50 * band_rms
        } else {
            0.0
        };

        // Adaptive envelope normalization + perceptual dBFS compression so music at ANY
        // Windows listening volume reacts richly while true silence remains cleanly 0.0.
        let env = (raw_rms * 1.45).max(bass_raw).max(mids_raw);
        if env > self.agc_peak {
            self.agc_peak += (env - self.agc_peak) * 0.45;
        } else {
            self.agc_peak = (self.agc_peak * 0.996).max(0.028);
        }
        let ref_peak = self.agc_peak.clamp(0.028, 0.85);

        let target = AudioSpectrum {
            rms: db_map((raw_rms * 1.35) / ref_peak, -36.0, -1.0),
            bass: db_map(bass_raw / ref_peak, -32.0, -0.5),
            mids: db_map((mids_raw * 1.40) / ref_peak, -38.0, -1.5),
            highs: db_map((highs_raw * 2.40) / ref_peak, -40.0, -2.5),
        };

        self.smoothed.rms = attack_release(self.smoothed.rms, target.rms, 0.65, 0.22);
        self.smoothed.bass = attack_release(self.smoothed.bass, target.bass, 0.72, 0.20);
        self.smoothed.mids = attack_release(self.smoothed.mids, target.mids, 0.70, 0.24);
        self.smoothed.highs = attack_release(self.smoothed.highs, target.highs, 0.74, 0.26);
        self.smoothed
    }
}

#[inline]
fn db_map(norm_level: f32, floor_db: f32, ceil_db: f32) -> f32 {
    if norm_level <= 1e-5 {
        return 0.0;
    }
    let db = 20.0 * norm_level.log10();
    ((db - floor_db) / (ceil_db - floor_db)).clamp(0.0, 1.0)
}

#[inline]
fn zero_snap(v: f32) -> f32 {
    if v < 0.002 { 0.0 } else { v }
}

#[inline]
fn attack_release(current: f32, target: f32, attack: f32, release: f32) -> f32 {
    let alpha = if target > current { attack } else { release };
    zero_snap(current + (target - current) * alpha)
}

/// Iterative in-place Radix-2 Cooley-Tukey FFT (`re.len() == im.len() == FFT_SIZE`).
fn fft_in_place(re: &mut [f32; FFT_SIZE], im: &mut [f32; FFT_SIZE]) {
    // Bit-reversal permutation
    let mut j = 0usize;
    for i in 1..FFT_SIZE {
        let mut bit = FFT_SIZE >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    let mut len = 2usize;
    while len <= FFT_SIZE {
        let half = len >> 1;
        let angle = -TAU / len as f32;
        let wlen_re = angle.cos();
        let wlen_im = angle.sin();

        let mut i = 0usize;
        while i < FFT_SIZE {
            let mut w_re = 1.0f32;
            let mut w_im = 0.0f32;
            for k in 0..half {
                let even = i + k;
                let odd = even + half;
                let t_re = re[odd] * w_re - im[odd] * w_im;
                let t_im = re[odd] * w_im + im[odd] * w_re;
                re[odd] = re[even] - t_re;
                im[odd] = im[even] - t_im;
                re[even] += t_re;
                im[even] += t_im;

                let next_re = w_re * wlen_re - w_im * wlen_im;
                w_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_re;
            }
            i += len;
        }
        len <<= 1;
    }
}

struct LoopbackCapture {
    _client: IAudioClient,
    capture: IAudioCaptureClient,
    format: StreamFormat,
    endpoint_id: Option<String>,
}

fn device_endpoint_id(device: &IMMDevice) -> Option<String> {
    unsafe {
        let pwstr = device.GetId().ok()?;
        let s = pwstr.to_string().ok();
        CoTaskMemFree(Some(pwstr.0.cast()));
        s
    }
}

fn default_render_endpoint_id(enumerator: &IMMDeviceEnumerator) -> Option<String> {
    unsafe {
        let dev = enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .or_else(|_| enumerator.GetDefaultAudioEndpoint(eRender, eConsole))
            .ok()?;
        device_endpoint_id(&dev)
    }
}

impl LoopbackCapture {
    fn open() -> Option<Self> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let device = enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .or_else(|_| enumerator.GetDefaultAudioEndpoint(eRender, eConsole))
                .ok()?;
            let endpoint_id = device_endpoint_id(&device);
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None).ok()?;
            let mix_ptr = client.GetMixFormat().ok()?;
            if mix_ptr.is_null() {
                return None;
            }

            let parsed = parse_wave_format(mix_ptr);
            // 40ms shared loopback buffer (400_000 * 100ns units).
            let init_res = client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                400_000,
                0,
                mix_ptr,
                None,
            );
            CoTaskMemFree(Some(mix_ptr.cast()));

            let format = parsed?;
            init_res.ok()?;
            let capture: IAudioCaptureClient = client.GetService().ok()?;
            client.Start().ok()?;

            Some(Self {
                _client: client,
                capture,
                format,
                endpoint_id,
            })
        }
    }

    /// Drains all queued packets into `processor`. Returns `Err(true)` when endpoint invalidated.
    fn drain(&self, processor: &mut SpectrumProcessor) -> Result<bool, bool> {
        let mut received_packets = false;
        let mut mono_scratch = Vec::with_capacity(512);
        unsafe {
            loop {
                let next_frames = match self.capture.GetNextPacketSize() {
                    Ok(n) => n,
                    Err(e) => {
                        return Err(e.code().0 == AUDCLNT_E_DEVICE_INVALIDATED_HRESULT);
                    }
                };
                if next_frames == 0 {
                    break;
                }

                let mut data_ptr = std::ptr::null_mut();
                let mut frames_read = 0u32;
                let mut flags = 0u32;
                if let Err(e) = self.capture.GetBuffer(
                    &mut data_ptr,
                    &mut frames_read,
                    &mut flags,
                    None,
                    None,
                ) {
                    return Err(e.code().0 == AUDCLNT_E_DEVICE_INVALIDATED_HRESULT);
                }

                received_packets = true;
                let frame_count = frames_read as usize;
                let is_silent = (flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)) != 0;

                if frame_count > 0 {
                    if is_silent || data_ptr.is_null() {
                        processor.push_silence(frame_count);
                    } else {
                        mono_scratch.clear();
                        let ch = self.format.channels;
                        match self.format.sample_format {
                            SampleFormat::Float32 => {
                                let total = frame_count * ch;
                                let floats =
                                    std::slice::from_raw_parts(data_ptr as *const f32, total);
                                let inv_power = 1.0 / (ch as f32).sqrt();
                                for frame in floats.chunks_exact(ch) {
                                    let sum: f32 = frame.iter().copied().sum();
                                    mono_scratch.push((sum * inv_power).clamp(-1.0, 1.0));
                                }
                            }
                            SampleFormat::Pcm16 => {
                                let total = frame_count * ch;
                                let ints =
                                    std::slice::from_raw_parts(data_ptr as *const i16, total);
                                let inv_scale = 1.0 / ((ch as f32).sqrt() * 32768.0);
                                for frame in ints.chunks_exact(ch) {
                                    let sum: i32 = frame.iter().map(|&s| s as i32).sum();
                                    mono_scratch.push((sum as f32 * inv_scale).clamp(-1.0, 1.0));
                                }
                            }
                        }
                        processor.push_mono(&mono_scratch);
                    }
                }

                let _ = self.capture.ReleaseBuffer(frames_read);
            }
        }
        Ok(received_packets)
    }
}

unsafe fn parse_wave_format(mix_ptr: *const WAVEFORMATEX) -> Option<StreamFormat> {
    let wfx = unsafe { std::ptr::read_unaligned(mix_ptr) };
    let channels = (wfx.nChannels as usize).max(1);
    let sample_rate = wfx.nSamplesPerSec.max(8_000);
    let bits = wfx.wBitsPerSample;
    let tag = wfx.wFormatTag;

    let sample_format = if tag == 3 && bits == 32 {
        SampleFormat::Float32
    } else if tag == 1 && bits == 16 {
        SampleFormat::Pcm16
    } else if tag == 0xFFFE {
        let ext_ptr = mix_ptr as *const WAVEFORMATEXTENSIBLE;
        let subformat = unsafe { std::ptr::addr_of!((*ext_ptr).SubFormat).read_unaligned() };
        if subformat == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT && bits == 32 {
            SampleFormat::Float32
        } else if bits == 16 {
            SampleFormat::Pcm16
        } else {
            return None;
        }
    } else {
        return None;
    };

    Some(StreamFormat {
        sample_rate,
        channels,
        sample_format,
    })
}

/// Real-time WASAPI loopback FFT analyzer with automatic device rebind and peak fallback.
pub struct AudioSpectrumAnalyzer {
    enumerator: Option<IMMDeviceEnumerator>,
    loopback: Option<LoopbackCapture>,
    processor: SpectrumProcessor,
    fallback_peak: Option<AudioPeakReader>,
    last_reinit: Instant,
    last_device_check: Instant,
    idle_packets_since_audio: u32,
}

impl AudioSpectrumAnalyzer {
    pub fn new() -> Self {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let enumerator: Option<IMMDeviceEnumerator> = unsafe {
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()
        };
        let loopback = LoopbackCapture::open();
        let sr = loopback
            .as_ref()
            .map(|l| l.format.sample_rate)
            .unwrap_or(48_000);
        let fallback_peak = AudioPeakReader::new();
        let now = Instant::now();
        Self {
            enumerator,
            loopback,
            processor: SpectrumProcessor::new(sr),
            fallback_peak: Some(fallback_peak),
            last_reinit: now - Duration::from_secs(5),
            last_device_check: now,
            idle_packets_since_audio: 0,
        }
    }

    /// Samples queued loopback PCM into the FFT and returns real-time `AudioSpectrum`.
    pub fn sample(&mut self) -> AudioSpectrum {
        if let Some(capture) = &self.loopback {
            match capture.drain(&mut self.processor) {
                Ok(true) => {
                    self.idle_packets_since_audio = 0;
                    let spec = self.processor.compute_spectrum();
                    // Periodically verify the default endpoint didn't switch silently while returning zeros
                    if spec.rms < 0.005 {
                        if self.last_device_check.elapsed() >= Duration::from_secs(2) {
                            self.last_device_check = Instant::now();
                            if let Some(enumr) = &self.enumerator
                                && let Some(cur_id) = default_render_endpoint_id(enumr)
                                && capture.endpoint_id.as_deref() != Some(cur_id.as_str())
                            {
                                self.loopback = None;
                            }
                        }
                        if self.loopback.is_some() {
                            if let Some(reader) = &mut self.fallback_peak {
                                let peak = reader.peak();
                                if peak > 0.02 {
                                    return AudioSpectrum {
                                        rms: peak,
                                        bass: peak * 0.72,
                                        mids: peak * 0.60,
                                        highs: peak * 0.38,
                                    };
                                }
                            }
                            return spec;
                        }
                    } else {
                        return spec;
                    }
                }
                Ok(false) => {
                    // WASAPI loopback emits 0 packets when no audio endpoint stream is active;
                    // gradually feed silence so previous music energy decays smoothly to zero.
                    self.idle_packets_since_audio = self.idle_packets_since_audio.saturating_add(1);
                    if self.idle_packets_since_audio >= 3 {
                        self.processor.push_silence(256);
                    }
                    if self.last_device_check.elapsed() >= Duration::from_millis(1500) {
                        self.last_device_check = Instant::now();
                        if let Some(enumr) = &self.enumerator
                            && let Some(cur_id) = default_render_endpoint_id(enumr)
                            && capture.endpoint_id.as_deref() != Some(cur_id.as_str())
                        {
                            self.loopback = None;
                        }
                    }
                    if self.loopback.is_some() {
                        return self.processor.compute_spectrum();
                    }
                }
                Err(invalidated) => {
                    if invalidated {
                        self.loopback = None;
                    }
                }
            }
        }

        // Re-try opening loopback on device change/cooldown.
        if self.loopback.is_none() && self.last_reinit.elapsed() >= Duration::from_millis(1500) {
            self.last_reinit = Instant::now();
            self.loopback = LoopbackCapture::open();
            if let Some(capture) = &self.loopback {
                self.processor.set_sample_rate(capture.format.sample_rate);
            }
        }

        // Honest peak fallback only when loopback stream is unavailable on the endpoint.
        let peak = self
            .fallback_peak
            .as_mut()
            .map(AudioPeakReader::peak)
            .unwrap_or(0.0);
        if peak < 0.002 {
            AudioSpectrum::default()
        } else {
            AudioSpectrum {
                rms: peak,
                bass: peak * 0.65,
                mids: peak * 0.55,
                highs: peak * 0.30,
            }
        }
    }
}

impl Default for AudioSpectrumAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synth_sine(freq_hz: f32, amp: f32, sample_rate: u32, len: usize) -> Vec<f32> {
        (0..len)
            .map(|i| amp * (TAU * freq_hz * i as f32 / sample_rate as f32).sin())
            .collect()
    }

    #[test]
    fn fft_isolates_bass_mids_and_highs() {
        // Bass tone @ 70 Hz should dominate bass band over mids & highs
        let mut bass_proc = SpectrumProcessor::new(48_000);
        let bass_wave = synth_sine(70.0, 0.55, 48_000, FFT_SIZE);
        bass_proc.push_mono(&bass_wave);
        let s_bass = bass_proc.compute_spectrum();
        assert!(
            s_bass.bass > s_bass.mids * 2.5 && s_bass.bass > s_bass.highs * 3.0,
            "expected bass dominance, got {s_bass:?}"
        );

        // Mid tone @ 900 Hz should dominate mids band
        let mut mid_proc = SpectrumProcessor::new(48_000);
        let mid_wave = synth_sine(900.0, 0.50, 48_000, FFT_SIZE);
        mid_proc.push_mono(&mid_wave);
        let s_mid = mid_proc.compute_spectrum();
        assert!(
            s_mid.mids > s_mid.bass * 2.5 && s_mid.mids > s_mid.highs * 2.5,
            "expected mid dominance, got {s_mid:?}"
        );

        // High tone @ 6500 Hz should dominate highs band
        let mut high_proc = SpectrumProcessor::new(48_000);
        let high_wave = synth_sine(6_500.0, 0.35, 48_000, FFT_SIZE);
        high_proc.push_mono(&high_wave);
        let s_high = high_proc.compute_spectrum();
        assert!(
            s_high.highs > s_high.bass * 3.0 && s_high.highs > s_high.mids * 3.0,
            "expected high dominance, got {s_high:?}"
        );
    }

    #[test]
    fn silence_decays_to_exact_zero() {
        let mut proc = SpectrumProcessor::new(48_000);
        proc.push_mono(&synth_sine(80.0, 0.6, 48_000, FFT_SIZE));
        let active = proc.compute_spectrum();
        assert!(active.bass > 0.2);

        for _ in 0..40 {
            proc.push_silence(FFT_SIZE);
            proc.compute_spectrum();
        }
        let silent = proc.compute_spectrum();
        assert_eq!(silent, AudioSpectrum::default());
    }
}
