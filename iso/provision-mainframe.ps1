# Provisionnement post-installation MAINFRAME (Windows 11 IoT Enterprise LTSC)
$ErrorActionPreference = 'Continue'

Write-Host "[MAINFRAME] Applying low-latency & privacy registry baseline..."

# Telemetry & Consumer features off
New-Item -Path "HKLM:\SOFTWARE\Policies\Microsoft\Windows\DataCollection" -Force | Out-Null
Set-ItemProperty -Path "HKLM:\SOFTWARE\Policies\Microsoft\Windows\DataCollection" -Name "AllowTelemetry" -Type DWord -Value 0

New-Item -Path "HKLM:\SOFTWARE\Policies\Microsoft\Windows\CloudContent" -Force | Out-Null
Set-ItemProperty -Path "HKLM:\SOFTWARE\Policies\Microsoft\Windows\CloudContent" -Name "DisableWindowsConsumerFeatures" -Type DWord -Value 1

# Dark mode & disable GameDVR background capture overhead
New-Item -Path "HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize" -Name "AppsUseLightTheme" -Type DWord -Value 0
Set-ItemProperty -Path "HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize" -Name "SystemUsesLightTheme" -Type DWord -Value 0

New-Item -Path "HKCU:\System\GameConfigStore" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\System\GameConfigStore" -Name "GameDVR_Enabled" -Type DWord -Value 0

# Disable startup delay & power throttling for real-time audio/gaming
New-Item -Path "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Serialize" -Force | Out-Null
Set-ItemProperty -Path "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Serialize" -Name "StartupDelayInMSec" -Type DWord -Value 0

# Deploy WSL2 mirrored .wslconfig
$wslTemplate = "C:\Mainframe\wslconfig.template"
$wslTarget = Join-Path $env:USERPROFILE ".wslconfig"
if ((Test-Path $wslTemplate) -and -not (Test-Path $wslTarget)) {
    Copy-Item $wslTemplate $wslTarget -Force
}

# Enable WSL2 & VirtualMachinePlatform features offline-safe (no reboot forced here)
dism.exe /online /enable-feature /featurename:Microsoft-Windows-Subsystem-Linux /all /norestart | Out-Null
dism.exe /online /enable-feature /featurename:VirtualMachinePlatform /all /norestart | Out-Null

# Set MAINFRAME as HKCU user Shell (recoverable anytime via `mainframe shell restore`)
$exe = "C:\Mainframe\mainframe.exe"
if (Test-Path $exe) {
    & $exe config init | Out-Null
    & $exe shell install
}

Write-Host "[MAINFRAME] Provisioning complete."
