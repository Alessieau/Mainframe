use mainframe_core::{NetworkSummary, PowerProfile, SystemSnapshot};
use std::mem::size_of;
use std::time::Instant;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::{
    IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender,
};
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetIfTable2, MIB_IF_ROW2, MIB_IF_TABLE2, MIB_IF_TYPE_LOOPBACK,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::Power::{
    GetSystemPowerStatus, PowerGetActiveScheme, PowerSetActiveScheme, SYSTEM_POWER_STATUS,
};
use windows::Win32::System::SystemInformation::{
    GetLocalTime, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::core::GUID;

const GUID_HIGH_PERF: GUID = GUID::from_u128(0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c);
const GUID_BALANCED: GUID = GUID::from_u128(0x381b4222_f694_41f0_9685_ff5bb260df2e);
const GUID_POWER_SAVER: GUID = GUID::from_u128(0xa1841308_3541_4fab_bc81_f71556f20b4a);

pub struct TelemetryCollector {
    prev_idle: u64,
    prev_kernel: u64,
    prev_user: u64,
    prev_net_rx: u64,
    prev_net_tx: u64,
    prev_net_at: Instant,
    com_ready: bool,
}

impl Default for TelemetryCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl TelemetryCollector {
    pub fn new() -> Self {
        let com_ready = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
        let (idle, kernel, user) = read_system_times();
        let (rx, tx) = read_network_octets();
        Self {
            prev_idle: idle,
            prev_kernel: kernel,
            prev_user: user,
            prev_net_rx: rx,
            prev_net_tx: tx,
            prev_net_at: Instant::now(),
            com_ready,
        }
    }

    pub fn sample(&mut self, snap: &mut SystemSnapshot) {
        snap.cpu_percent = self.sample_cpu();

        let (used_gb, total_gb, pct) = read_memory();
        snap.ram_used_gb = used_gb;
        snap.ram_total_gb = total_gb;
        snap.ram_percent = pct;

        let (down_kbps, up_kbps) = self.sample_network_kbps();
        snap.net_down_kbps = down_kbps;
        snap.net_up_kbps = up_kbps;
        snap.network = read_network_summary();

        let (battery, ac) = read_power_status();
        snap.battery_percent = battery;
        snap.on_ac_power = ac;
        snap.power_profile = read_active_power_profile();

        if self.com_ready
            && let Some((vol, muted)) = read_master_volume()
        {
            snap.volume_percent = vol;
            snap.muted = muted;
        }

        if self.com_ready {
            snap.audio_peak = read_master_audio_peak();
        }

        let (hhmm, date_short, weekday_short) = read_local_clock();
        snap.local_time_hhmm = hhmm;
        snap.local_date_short = date_short;
        snap.local_weekday_short = weekday_short;
    }

    fn sample_cpu(&mut self) -> f32 {
        let (idle, kernel, user) = read_system_times();
        let d_idle = idle.saturating_sub(self.prev_idle);
        let d_kernel = kernel.saturating_sub(self.prev_kernel);
        let d_user = user.saturating_sub(self.prev_user);
        self.prev_idle = idle;
        self.prev_kernel = kernel;
        self.prev_user = user;

        let total = d_kernel + d_user;
        if total == 0 {
            return 0.0;
        }
        let busy = total.saturating_sub(d_idle);
        ((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
    }

    fn sample_network_kbps(&mut self) -> (f32, f32) {
        let now = Instant::now();
        let dt = (now - self.prev_net_at).as_secs_f64();
        let (rx, tx) = read_network_octets();
        if dt < 0.05 {
            return (0.0, 0.0);
        }
        let d_rx = rx.saturating_sub(self.prev_net_rx);
        let d_tx = tx.saturating_sub(self.prev_net_tx);
        self.prev_net_rx = rx;
        self.prev_net_tx = tx;
        self.prev_net_at = now;

        let down = (d_rx as f64 / 1024.0 / dt) as f32;
        let up = (d_tx as f64 / 1024.0 / dt) as f32;
        (down, up)
    }
}

fn read_network_octets() -> (u64, u64) {
    unsafe {
        let mut table_ptr: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table_ptr).0 != 0 || table_ptr.is_null() {
            return (0, 0);
        }
        let count = (*table_ptr).NumEntries as usize;
        let rows_ptr = (*table_ptr).Table.as_ptr();
        let rows: &[MIB_IF_ROW2] = std::slice::from_raw_parts(rows_ptr, count);

        let mut rx_total = 0u64;
        let mut tx_total = 0u64;
        for row in rows {
            // Skip loopback & down interfaces, count physical/active NICs
            if row.Type == MIB_IF_TYPE_LOOPBACK || row.OperStatus.0 != 1 {
                continue;
            }
            if row.InterfaceAndOperStatusFlags._bitfield & 0x01 == 0 {
                continue;
            }
            rx_total = rx_total.saturating_add(row.InOctets);
            tx_total = tx_total.saturating_add(row.OutOctets);
        }
        FreeMibTable(table_ptr as *const _);
        (rx_total, tx_total)
    }
}

pub fn read_network_summary() -> NetworkSummary {
    unsafe {
        let mut table_ptr: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table_ptr).0 != 0 || table_ptr.is_null() {
            return NetworkSummary::default();
        }
        let count = (*table_ptr).NumEntries as usize;
        let rows_ptr = (*table_ptr).Table.as_ptr();
        let rows: &[MIB_IF_ROW2] = std::slice::from_raw_parts(rows_ptr, count);

        let mut best: Option<NetworkSummary> = None;
        for row in rows {
            if row.Type == MIB_IF_TYPE_LOOPBACK || row.OperStatus.0 != 1 {
                continue;
            }
            if row.InterfaceAndOperStatusFlags._bitfield & 0x01 == 0 {
                continue;
            }
            let end = row.Alias.iter().position(|&c| c == 0).unwrap_or(row.Alias.len());
            let alias = String::from_utf16_lossy(&row.Alias[..end]);
            let is_wifi = row.Type == 71; // IF_TYPE_IEEE80211
            let candidate = NetworkSummary {
                connected: true,
                interface_name: if alias.is_empty() {
                    if is_wifi { "Wi-Fi".to_string() } else { "Ethernet".to_string() }
                } else {
                    alias
                },
                is_wifi,
            };
            if !is_wifi {
                // Prefer wired Ethernet when both are active
                best = Some(candidate);
                break;
            }
            if best.is_none() {
                best = Some(candidate);
            }
        }
        FreeMibTable(table_ptr as *const _);
        best.unwrap_or_default()
    }
}

fn ft_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

fn read_system_times() -> (u64, u64, u64) {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    unsafe {
        if GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_ok() {
            return (ft_to_u64(idle), ft_to_u64(kernel), ft_to_u64(user));
        }
    }
    (0, 0, 0)
}

fn read_memory() -> (f32, f32, f32) {
    let mut mem = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe {
        if GlobalMemoryStatusEx(&mut mem).is_ok() && mem.ullTotalPhys > 0 {
            let gb = 1024.0 * 1024.0 * 1024.0;
            let total = (mem.ullTotalPhys as f64 / gb) as f32;
            let used = ((mem.ullTotalPhys - mem.ullAvailPhys) as f64 / gb) as f32;
            return (used, total, mem.dwMemoryLoad as f32);
        }
    }
    (0.0, 0.0, 0.0)
}

fn read_power_status() -> (Option<u8>, bool) {
    let mut ps = SYSTEM_POWER_STATUS::default();
    unsafe {
        if GetSystemPowerStatus(&mut ps).is_ok() {
            let ac = ps.ACLineStatus == 1;
            let batt = if ps.BatteryLifePercent <= 100 && ps.BatteryFlag != 128 {
                Some(ps.BatteryLifePercent)
            } else {
                None
            };
            return (batt, ac);
        }
    }
    (None, true)
}

fn read_active_power_profile() -> PowerProfile {
    unsafe {
        let mut ptr: *mut GUID = std::ptr::null_mut();
        if PowerGetActiveScheme(None, &mut ptr).is_err() || ptr.is_null() {
            return PowerProfile::Unknown;
        }
        let active = *ptr;
        let _ = windows::Win32::Foundation::LocalFree(Some(
            windows::Win32::Foundation::HLOCAL(ptr as *mut _),
        ));
        if active == GUID_HIGH_PERF {
            PowerProfile::HighPerformance
        } else if active == GUID_BALANCED {
            PowerProfile::Balanced
        } else if active == GUID_POWER_SAVER {
            PowerProfile::PowerSaver
        } else {
            PowerProfile::Unknown
        }
    }
}

pub fn set_power_profile(profile: PowerProfile) -> bool {
    let guid = match profile {
        PowerProfile::HighPerformance => GUID_HIGH_PERF,
        PowerProfile::Balanced => GUID_BALANCED,
        PowerProfile::PowerSaver => GUID_POWER_SAVER,
        PowerProfile::Unknown => return false,
    };
    unsafe { PowerSetActiveScheme(None, Some(&guid)).is_ok() }
}

fn read_local_clock() -> (String, String, String) {
    let st = unsafe { GetLocalTime() };
    let hhmm = format!("{:02}:{:02}", st.wHour, st.wMinute);
    let date_short = format!("{:02}/{:02}", st.wDay, st.wMonth);
    let weekday = match st.wDayOfWeek {
        0 => "Dim",
        1 => "Lun",
        2 => "Mar",
        3 => "Mer",
        4 => "Jeu",
        5 => "Ven",
        6 => "Sam",
        _ => "---",
    }
    .to_string();
    (hhmm, date_short, weekday)
}

fn default_endpoint_volume() -> Option<IAudioEndpointVolume> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .ok()?;
        device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()
    }
}

fn read_master_volume() -> Option<(u8, bool)> {
    let ep = default_endpoint_volume()?;
    unsafe {
        let scalar = ep.GetMasterVolumeLevelScalar().ok()?;
        let muted = ep.GetMute().ok()?.as_bool();
        Some(((scalar * 100.0).round().clamp(0.0, 100.0) as u8, muted))
    }
}

pub fn step_master_volume(delta_percent: i8) -> Option<(u8, bool)> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        if let Some(ep) = default_endpoint_volume()
            && let Ok(cur) = ep.GetMasterVolumeLevelScalar()
        {
            let next = (cur + (delta_percent as f32 / 100.0)).clamp(0.0, 1.0);
            let _ = ep.SetMasterVolumeLevelScalar(next, std::ptr::null());
            if delta_percent > 0 {
                let _ = ep.SetMute(false, std::ptr::null());
            }
            let muted = ep.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            return Some(((next * 100.0).round().clamp(0.0, 100.0) as u8, muted));
        }
    }
    None
}

pub fn toggle_mute() -> Option<(u8, bool)> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        if let Some(ep) = default_endpoint_volume()
            && let Ok(muted) = ep.GetMute()
        {
            let next_mute = !muted.as_bool();
            let _ = ep.SetMute(next_mute, std::ptr::null());
            let vol = ep
                .GetMasterVolumeLevelScalar()
                .map(|v| (v * 100.0).round().clamp(0.0, 100.0) as u8)
                .unwrap_or(50);
            return Some((vol, next_mute));
        }
    }
    None
}

/// Lock-free WASAPI master peak meter reader (`0.0 .. 1.0`) for continuous liquid audio motion.
pub fn read_master_audio_peak() -> f32 {
    unsafe {
        let Ok(enumerator) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else {
            return 0.0;
        };
        let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) else {
            return 0.0;
        };
        let Ok(meter) = device.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None) else {
            return 0.0;
        };
        meter.GetPeakValue().unwrap_or(0.0).clamp(0.0, 1.0)
    }
}

pub struct AudioPeakReader {
    meter: Option<IAudioMeterInformation>,
}

impl Default for AudioPeakReader {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioPeakReader {
    pub fn new() -> Self {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        Self { meter: Self::acquire() }
    }

    fn acquire() -> Option<IAudioMeterInformation> {
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let device = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?;
            device.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None).ok()
        }
    }

    pub fn peak(&mut self) -> f32 {
        if self.meter.is_none() {
            self.meter = Self::acquire();
        }
        let Some(m) = &self.meter else {
            return 0.0;
        };
        match unsafe { m.GetPeakValue() } {
            Ok(v) => v.clamp(0.0, 1.0),
            Err(_) => {
                self.meter = None;
                0.0
            }
        }
    }
}
