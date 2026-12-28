# WinTools 4-in-1 Setup

Standalone Windows installer (`hybrid` online + offline mode) for:

1. **rust-cmd** (`v0.2.0`) — Classic shell
2. **rust-cmd (Admin)** (`v0.2.0`) — Always launches elevated as Administrator (UAC)
3. **rust-ps** (`v0.1.0`) — Classic PowerShell-style shell
4. **rust-ps (Admin)** (`v0.1.0`) — Always launches elevated as Administrator (UAC)

## Features

- **Single self-contained `.exe`** (`dist\WinTools-4in1-Setup.exe`) in `hybrid` mode: downloads from GitHub Releases with SHA-256 verification and falls back to the embedded offline bundle when offline.
- **Language switcher**: **EN** (default) / **CZ** / **RU**.
- **Scope selection**: Current user (`%LOCALAPPDATA%\WinToolsSuite`, no UAC) or All users (`C:\Program Files\WinToolsSuite`, auto-elevates via UAC).
- **Windows integration**: updates `PATH` (preserving `REG_EXPAND_SZ`), creates native `.lnk` shortcuts (including `RunAsAdmin` UAC flag and custom admin icons), registers clean uninstaller in Windows Apps.

## Build

```powershell
.\build.ps1
.\build.ps1 -RebuildApps
```

## CLI / Silent Flags

```powershell
.\dist\WinTools-4in1-Setup.exe --silent --scope user --apps rust-cmd,rust-cmd-admin,rust-ps,rust-ps-admin --lang en
.\dist\WinTools-4in1-Setup.exe --silent --uninstall --scope user
```
