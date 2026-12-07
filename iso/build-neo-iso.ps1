<#
.SYNOPSIS
  Builds a bootable MAINFRAME Neo-ISO from an official Windows 11 IoT Enterprise LTSC ISO.
.EXAMPLE
  .\iso\build-neo-iso.ps1 -SourceIso "D:\ISOs\Win11_IoT_LTSC.iso" -OutputIso "D:\ISOs\MAINFRAME-Neo.iso"
#>
param(
    [Parameter(Mandatory = $true)]
    [string]$SourceIso,

    [Parameter(Mandatory = $true)]
    [string]$OutputIso,

    [string]$WorkDir = "$env:TEMP\MainframeNeoIso",
    [int]$ImageIndex = 1
)

$ErrorActionPreference = 'Stop'

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    throw "Please run this script in an elevated Administrator PowerShell session (required for DISM mount/unmount)."
}

$repoRoot = Split-Path -Parent $PSScriptRoot
$mainframeExe = Join-Path $repoRoot "target\release\mainframe.exe"
if (-not (Test-Path $mainframeExe)) {
    throw "Missing $mainframeExe. Build it first with: cargo build --release --bin mainframe"
}

$oscdimgCandidates = @(
    "${env:ProgramFiles(x86)}\Windows Kits\10\Assessment and Deployment Kit\Deployment Tools\amd64\Oscdimg\oscdimg.exe",
    "C:\Program Files (x86)\Windows Kits\10\Assessment and Deployment Kit\Deployment Tools\amd64\Oscdimg\oscdimg.exe"
)
$oscdimg = $oscdimgCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $oscdimg) {
    throw "Windows ADK oscdimg.exe not found. Install Windows ADK Deployment Tools."
}

$isoRoot = Join-Path $WorkDir "iso"
$wimMount = Join-Path $WorkDir "mount"
if (Test-Path $WorkDir) { Remove-Item $WorkDir -Recurse -Force }
New-Item -ItemType Directory -Path $isoRoot, $wimMount -Force | Out-Null

Write-Host "[1/5] Mounting source Windows 11 IoT Enterprise LTSC ISO..."
$mountRes = Mount-DiskImage -ImagePath (Resolve-Path $SourceIso) -PassThru
try {
    $driveLetter = ($mountRes | Get-Volume).DriveLetter
    $srcDrive = "${driveLetter}:\"
    Write-Host "[2/5] Copying ISO payload from $srcDrive to $isoRoot..."
    robocopy $srcDrive $isoRoot /E /NFL /NDL /NJH /NJS | Out-Null
    if ($LASTEXITCODE -ge 8) { throw "robocopy failed with exit code $LASTEXITCODE" }
} finally {
    Dismount-DiskImage -ImagePath (Resolve-Path $SourceIso) | Out-Null
}

# Remove read-only attributes from copied WIM
$installWim = Join-Path $isoRoot "sources\install.wim"
if (-not (Test-Path $installWim)) {
    throw "Expected $installWim (ESD images must be exported to WIM first via dism /Export-Image)."
}
Set-ItemProperty -Path $installWim -Name IsReadOnly -Value $false

Write-Host "[3/5] Mounting install.wim (index $ImageIndex) & injecting MAINFRAME..."
Mount-WindowsImage -ImagePath $installWim -Index $ImageIndex -Path $wimMount | Out-Null
try {
    # Stage MAINFRAME binary & provisioning kit inside C:\Mainframe
    $targetDir = Join-Path $wimMount "Mainframe"
    New-Item -ItemType Directory -Path $targetDir -Force | Out-Null
    Copy-Item $mainframeExe (Join-Path $targetDir "mainframe.exe") -Force
    Copy-Item (Join-Path $PSScriptRoot "provision-mainframe.ps1") (Join-Path $targetDir "provision-mainframe.ps1") -Force
    Copy-Item (Join-Path $PSScriptRoot "wslconfig.template") (Join-Path $targetDir "wslconfig.template") -Force

    # Strip residual telemetry / consumer bloat packages if present in LTSC
    $bloatPatterns = @("*OneDrive*", "*Bing*", "*Clipchamp*", "*Teams*", "*Xbox*", "*Zune*")
    $pkgs = Get-AppxProvisionedPackage -Path $wimMount
    foreach ($pkg in $pkgs) {
        foreach ($pat in $bloatPatterns) {
            if ($pkg.DisplayName -like $pat) {
                Write-Host "  Removing provisioned Appx: $($pkg.DisplayName)"
                Remove-AppxProvisionedPackage -Path $wimMount -PackageName $pkg.PackageName | Out-Null
                break
            }
        }
    }

    Dismount-WindowsImage -Path $wimMount -Save | Out-Null
} catch {
    Dismount-WindowsImage -Path $wimMount -Discard -ErrorAction SilentlyContinue | Out-Null
    throw
}

Write-Host "[4/5] Injecting autounattend.xml..."
Copy-Item (Join-Path $PSScriptRoot "autounattend.xml") (Join-Path $isoRoot "autounattend.xml") -Force

Write-Host "[5/5] Building bootable Neo-ISO -> $OutputIso ..."
$etfs = Join-Path $isoRoot "boot\etfsboot.com"
$efisys = Join-Path $isoRoot "efi\microsoft\boot\efisys.bin"
& $oscdimg -m -o -u2 -udfver102 -bootdata:"2#p0,e,b$etfs#pEF,e,b$efisys" $isoRoot $OutputIso
if ($LASTEXITCODE -ne 0) {
    throw "oscdimg failed with exit code $LASTEXITCODE"
}

Write-Host "Done! Bootable Neo-ISO created at: $OutputIso"
