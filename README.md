# MAINFRAME

A hybrid **Windows 11 desktop shell & native GPU compositor** written in pure Rust (`wgpu` DX12 + DirectComposition + custom WGSL SDF shaders). It combines Hyprland-style multi-monitor tiling with an Apple-inspired smoked-glass interface and spring-driven motion — plus a portable Overlay mode so anyone can test it safely without modifying Windows.

> Architecture details: [ARCHITECTURE.md](ARCHITECTURE.md) · Windows 11 IoT LTSC Neo-ISO kit: [iso/README.md](iso/README.md)

## Highlights

- **Dual Mode (Portable Overlay or Full Shell):** Launch over standard Windows (`mainframe run`) with automatic taskbar restore on exit, or replace `explorer.exe` cleanly per-user (`mainframe shell install` / `--shell`) with instant recovery (`Ctrl+Alt+Shift+Backspace`).
- **Smoked-Glass GPU Compositor & Dynamic Island:** Anti-aliased WGSL SDF capsules (`240 Hz` damped springs when animating, `0%` GPU at rest), boot/exit cursive script (`hello` / `goodbye`), WASAPI audio-reactive island, modular widgets (`Timer`, `Media`, `System`, `Tasks`), Apple-style Star Menu (`✦`), Control Center, and Desktop right-click menu (`Shift+RightClick` keeps the native menu; zero DLL injection).
- **Multi-Monitor Workspaces & Hyprland Tiling:** Per-monitor independent spaces (`1..9`) with quick monitor link/unlink, orientation-aware BSP tiling (Landscape & Portrait), automatic fullscreen game bypass, custom wallpaper host (`--shell` + Overlay), and built-in Spotlight launcher (`Win+Space`).
- **Neo-ISO & VM Ready:** DISM pipeline in [`iso/`](iso/README.md) for **Windows 11 IoT Enterprise LTSC** (debloated provisioning, WSL2 `mirrored` config) and automatic DX12 WARP fallback in virtual machines.

## Quick Start

```powershell
# Build release binary
cargo build --release --bin mainframe

# Inspect displays, DPI, audio FFT, and DirectComposition + DX12 pipeline
.\target\release\mainframe.exe doctor --gpu

# Launch safe portable Overlay mode (no registry changes)
.\target\release\mainframe.exe run

# Optional CLI tools
.\target\release\mainframe.exe banner      # Star ASCII art + live system fetch
.\target\release\mainframe.exe wallpaper   # Pick & apply desktop wallpaper
```

## Shell Replacement Mode

```powershell
.\target\release\mainframe.exe shell install   # Sets HKCU Winlogon\Shell
.\target\release\mainframe.exe shell restore   # Reverts to explorer.exe
```

## Default Shortcuts

| Shortcut | Action |
|---|---|
| `Win + Space` | Open **Spotlight** app & command launcher |
| `Win + 1..9` | Switch workspace (`1–9`) on active/linked displays |
| `Win + Shift + 1..9` | Move focused window to workspace `1–9` |
| `Win + Shift + Space` / `Win + F` | Toggle Tiling/Floating layout / focused window |
| `Win + Shift + F` | Toggle true borderless fullscreen on active/cursor display |
| `Win + Arrows` / `Win + Shift + Arrows` | Focus / swap tiled windows |
| `Win + Shift + M` | Link / unlink multi-monitor workspaces |
| `Win + Shift + W` | Toggle **FORGE** / **CLOUD (WSL2)** profile |
| `Win + I` | Pin / collapse the Dynamic Island |
| `Win + Return` | Open Terminal with MAINFRAME banner |
| `Ctrl + Alt + Shift + Q` | Exit cleanly (`goodbye`) and restore Windows UI |
| `Ctrl + Alt + Shift + Backspace` | Emergency `explorer.exe` recovery |

## Workspace Layout

- `crates/mainframe-core` — Config (`config.toml`), monitor/telemetry types, spring physics
- `crates/mainframe-wm` — Orientation-aware BSP tiling, low-level Win hooks, `DWMWA_CLOAK` spaces
- `crates/mainframe-sys` — System metrics, WASAPI loopback FFT, SMTC media, wallpaper, power & shell management
- `crates/mainframe-render` — `wgpu` DX12 + DirectComposition renderer, WGSL SDF shaders (`liquid.wgsl`, `menu.wgsl`), `glyphon` text
- `src/` — CLI & lifecycle (`main.rs`, `banner.rs`)
- `iso/` — Windows 11 IoT LTSC Neo-ISO builder & unattended provisioning scripts
