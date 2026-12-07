//! Crisp 4-point Star ASCII + ANSI banner for `mainframe banner`, `doctor`, and Terminal sessions.

use mainframe_sys::{TelemetryCollector, prefers_reduced_motion, query_shell_status};
use mainframe_core::SystemSnapshot;
use windows::Win32::System::Console::{
    ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode, GetStdHandle, STD_OUTPUT_HANDLE,
    SetConsoleMode,
};

fn enable_vt_console() {
    unsafe {
        if let Ok(handle) = GetStdHandle(STD_OUTPUT_HANDLE) {
            let mut mode = Default::default();
            if GetConsoleMode(handle, &mut mode).is_ok() {
                let _ = SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
            }
        }
    }
}

pub fn print_star_banner() {
    enable_vt_console();
    let mut tel = TelemetryCollector::new();
    let mut snap = SystemSnapshot::default();
    tel.sample(&mut snap);
    let shell = query_shell_status();

    // Exact palette in ANSI truecolor: Off-White #F5F5F7, Secondary #A1A1AA, Champagne #D2A373
    let w = "\x1b[38;2;245;245;247m";
    let g = "\x1b[38;2;161;161;170m";
    let c = "\x1b[38;2;210;163;115m";
    let b = "\x1b[1m";
    let r = "\x1b[0m";

    let host = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "MAINFRAME".to_string());
    let user = std::env::var("USERNAME").unwrap_or_else(|_| "user".to_string());
    let net_str = if snap.network.connected {
        format!(
            "{} ({})",
            snap.network.interface_name,
            if snap.network.is_wifi { "Wi-Fi" } else { "Ethernet" }
        )
    } else {
        "Offline".to_string()
    };

    let art = [
        format!("         {c}.{r}         "),
        format!("        {w}/ \\{r}        "),
        format!("       {w}/   \\{r}       "),
        format!("  {g}.--''{w}     {g}''--.{r}  "),
        format!(" {c}*{w}   {g}-{w}   {c}+{w}   {g}-{w}   {c}*{r} "),
        format!("  {g}'--..{w}     {g}..--'{r}  "),
        format!("       {w}\\   /{r}       "),
        format!("        {w}\\ /{r}        "),
        format!("         {c}'{r}         "),
    ];

    let info = [
        format!("{b}{w}{user}{c}@{w}{host}{r}"),
        format!("{g}──────────────────────────────{r}"),
        format!("{c}Shell{r}   {w}{}{r}", shell.mode_label),
        format!("{c}Power{r}   {w}{:?}  {}%{r}", snap.power_profile, snap.volume_percent),
        format!("{c}Memory{r}  {w}{:.1} / {:.1} GB ({:.0}%){r}", snap.ram_used_gb, snap.ram_total_gb, snap.ram_percent),
        format!("{c}Network{r} {w}{net_str}{r}"),
        format!("{c}Motion{r}  {w}{}{r}", if prefers_reduced_motion() { "Reduced" } else { "Spring 240Hz" }),
        format!("{c}Theme{r}   {w}Smoked Graphite #101114{r}"),
        format!("{g}Win+Space: Spotlight  |  Ctrl+Alt+Shift+Del: Emergency Explorer{r}"),
    ];

    println!();
    for (left, right) in art.iter().zip(info.iter()) {
        println!("  {left}   {right}");
    }
    println!();
}
