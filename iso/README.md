# MAINFRAME Neo-ISO Builder (Windows 11 IoT Enterprise LTSC)

Ce pipeline transforme une image officielle **Windows 11 IoT Enterprise LTSC** en une **Neo-ISO MAINFRAME** prête à l'emploi :

- **Socle IoT LTSC décapé :** OOBE automatisé (`autounattend.xml`) sans compte Microsoft forcé, télémétrie coupée au niveau registre/services, thème sombre activé.
- **Shell MAINFRAME intégré :** Copie `mainframe.exe` dans `C:\Mainframe\`, configure l'utilisateur sur `HKCU\...\Winlogon\Shell` (`mainframe.exe run --shell`) et conserve `mainframe shell restore` pour revenir à `explorer.exe` en 1 commande.
- **Profil Cloud & WSL2 pré-câblé :** Active `VirtualMachinePlatform` & `Microsoft-Windows-Subsystem-Linux`, déploie `%USERPROFILE%\.wslconfig` avec `networkingMode=mirrored` et `guiApplications=true`.
- **Optimisation Gaming / Audio Bare-Metal :** Désactive GameDVR / MPO / Nagle / Power Throttling inutile.

## Prérequis

1. Une ISO officielle **Windows 11 IoT Enterprise LTSC** (Microsoft Evaluation / Volume Licensing).
2. **Windows ADK** (Deployment Tools, pour `oscdimg.exe`).
3. Compiler `mainframe.exe` en release :
   ```powershell
   cargo build --release --bin mainframe
   ```

## Générer l'ISO (en Administrateur)

```powershell
.\iso\build-neo-iso.ps1 `
  -SourceIso "D:\ISOs\Win11_IoT_Enterprise_LTSC.iso" `
  -OutputIso "D:\ISOs\MAINFRAME-Win11-IoT-Neo.iso"
```
