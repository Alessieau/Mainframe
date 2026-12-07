use mainframe_core::ActiveCallSnapshot;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW,
};
use windows::core::{PCWSTR, PWSTR, w};

const MIC_CONSENT_ROOT: PCWSTR =
    w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone");
const MIC_CONSENT_NONPACKAGED: PCWSTR =
    w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone\NonPackaged");

/// Detects active calls (Discord, Teams, Zoom, Meet/Browser, etc.) by checking Windows 11's
/// live microphone ConsentStore (`LastUsedTimeStop == 0` when an app holds a live capture stream).
pub fn detect_active_call() -> ActiveCallSnapshot {
    if let Some(app) = scan_mic_subkeys(MIC_CONSENT_NONPACKAGED) {
        return ActiveCallSnapshot {
            active: true,
            app_name: app,
        };
    }
    if let Some(app) = scan_mic_subkeys(MIC_CONSENT_ROOT) {
        return ActiveCallSnapshot {
            active: true,
            app_name: app,
        };
    }
    ActiveCallSnapshot::default()
}

fn scan_mic_subkeys(root_path: PCWSTR) -> Option<String> {
    unsafe {
        let mut hroot = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, root_path, Some(0), KEY_READ, &mut hroot).is_err() {
            return None;
        }

        let mut idx = 0u32;
        let mut name_buf = [0u16; 512];
        let mut found: Option<String> = None;

        loop {
            let mut name_len = name_buf.len() as u32;
            let res = RegEnumKeyExW(
                hroot,
                idx,
                Some(PWSTR(name_buf.as_mut_ptr())),
                &mut name_len,
                None,
                None,
                None,
                None,
            );
            if res.is_err() {
                break;
            }
            idx += 1;

            let sub_name_slice = &name_buf[..name_len as usize];
            let sub_name = String::from_utf16_lossy(sub_name_slice);
            if sub_name.eq_ignore_ascii_case("NonPackaged") {
                continue;
            }

            let mut sub_wide: Vec<u16> = sub_name_slice.to_vec();
            sub_wide.push(0);

            let mut hsub = HKEY::default();
            if RegOpenKeyExW(
                hroot,
                PCWSTR(sub_wide.as_ptr()),
                Some(0),
                KEY_READ,
                &mut hsub,
            )
            .is_ok()
            {
                let start = read_reg_u64(hsub, w!("LastUsedTimeStart")).unwrap_or(0);
                let stop = read_reg_u64(hsub, w!("LastUsedTimeStop"));
                let _ = RegCloseKey(hsub);

                if start > 0 && stop == Some(0) {
                    found = Some(prettify_call_app(&sub_name));
                    break;
                }
            }
        }

        let _ = RegCloseKey(hroot);
        found
    }
}

fn read_reg_u64(hkey: HKEY, value_name: PCWSTR) -> Option<u64> {
    unsafe {
        let mut val: u64 = 0;
        let mut size = std::mem::size_of::<u64>() as u32;
        let res = RegQueryValueExW(
            hkey,
            value_name,
            None,
            None,
            Some(&mut val as *mut u64 as *mut u8),
            Some(&mut size),
        );
        if res.is_ok() && size == 8 {
            Some(val)
        } else {
            None
        }
    }
}

fn prettify_call_app(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("discord") {
        "Discord".into()
    } else if lower.contains("teams") {
        "Teams".into()
    } else if lower.contains("zoom") {
        "Zoom".into()
    } else if lower.contains("slack") {
        "Slack".into()
    } else if lower.contains("whatsapp") {
        "WhatsApp".into()
    } else if lower.contains("chrome") || lower.contains("msedge") || lower.contains("firefox") || lower.contains("brave") {
        "Web Call".into()
    } else {
        let leaf = raw.rsplit('#').next().unwrap_or(raw);
        let stem = leaf.split('_').next().unwrap_or(leaf);
        stem.trim_end_matches(".exe").to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prettifies_call_names() {
        assert_eq!(prettify_call_app("C:#Users#u#AppData#Local#Discord#app#Discord.exe"), "Discord");
        assert_eq!(prettify_call_app("MSTeams_8wekyb3d8bbwe"), "Teams");
    }
}
