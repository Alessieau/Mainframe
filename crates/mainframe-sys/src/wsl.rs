use mainframe_core::WslSnapshot;
use std::os::windows::process::CommandExt;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Probes WSL2 running distros & optional Docker containers without flashing any console window.
pub fn probe_wsl() -> WslSnapshot {
    let mut snap = WslSnapshot::default();

    let output = Command::new("wsl.exe")
        .args(["--list", "--running", "--quiet"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    if let Ok(out) = output
        && out.status.success()
    {
        snap.installed = true;
        let text = decode_wsl_output(&out.stdout);
        snap.running_distros = text
            .lines()
            .map(|l| l.trim().trim_matches('\0'))
            .filter(|l| !l.is_empty())
            .map(ToString::to_string)
            .collect();
    } else if let Ok(check) = Command::new("wsl.exe")
        .args(["--status"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        && check.status.success()
    {
        snap.installed = true;
    }

    if let Ok(docker) = Command::new("docker")
        .args(["ps", "-q"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        && docker.status.success()
    {
        snap.docker_containers = String::from_utf8_lossy(&docker.stdout)
            .lines()
            .filter(|l| !l.trim().is_empty())
            .count();
    }

    snap
}

fn decode_wsl_output(bytes: &[u8]) -> String {
    // wsl.exe outputs UTF-16LE on Windows unless WSL_UTF8=1 is set.
    if bytes.len() >= 2 && bytes.len() % 2 == 0 && bytes.contains(&0) {
        let u16s: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&u16s)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_utf16le_wsl_output() {
        let mut bytes = Vec::new();
        for ch in "Ubuntu-24.04\r\n".encode_utf16() {
            bytes.extend_from_slice(&ch.to_le_bytes());
        }
        assert_eq!(decode_wsl_output(&bytes).trim(), "Ubuntu-24.04");
    }
}
