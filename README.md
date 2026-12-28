# WinTools 4-in-1 Suite

Windows installer for **rust-cmd** and **rust-ps** — both **Classic** and **Administrator (UAC)** modes (`EN` / `CZ` / `RU`, hybrid online + offline mode).

## Included

| Item | Version | Description |
|------|---------|-------------|
| **rust-cmd** | `0.2.1` | Fast Rust replacement for `cmd.exe` with themes, history, and suggestions. |
| **rust-cmd (Admin)** | `0.2.1` | Elevated `rust-cmd` shortcut (always launches as Administrator / UAC). |
| **rust-ps** | `0.1.1` | Fast Rust shell with PowerShell-style syntax and instant startup. |
| **rust-ps (Admin)** | `0.1.1` | Elevated `rust-ps` shortcut (always launches as Administrator / UAC). |

## Download

Get the latest installer from [**Releases**](https://github.com/richard12386/WinTools-4in1/releases/latest):

- **`WinTools-4in1-Setup.exe`** — hybrid mode (downloads from GitHub Releases with SHA-256 verification and falls back to the embedded offline bundle).

## Build from Source

Prerequisites: Rust (`cargo`), Windows SDK (`rc.exe`), .NET Framework 4.x (`csc.exe`, built into Windows), Python 3.10+.

```powershell
powershell -ExecutionPolicy Bypass -File .\suite-installer\build.ps1 -RebuildApps
```

## Installer CLI Options

```powershell
.\WinTools-4in1-Setup.exe --silent --scope user --apps rust-cmd,rust-cmd-admin,rust-ps,rust-ps-admin --lang en
.\WinTools-4in1-Setup.exe --silent --uninstall --scope user
```
