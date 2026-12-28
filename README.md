# WinTools 4-in-1 Suite

A collection of 4 lightweight Windows utilities packaged with a single standalone **4-in-1 installer** (`EN` / `CZ` / `RU`, hybrid online + offline mode).

## Included Tools

| Tool | Version | Description |
|------|---------|-------------|
| **rust-cmd** | `0.2.0` | Fast Rust replacement for `cmd.exe` with themes, history, and suggestions. |
| **rust-ps** | `0.1.0` | Fast Rust shell with PowerShell-style syntax and instant startup. |
| **fastlaunch** | `0.1.0` | Instant Start Menu / desktop app launcher and startup benchmarker. |
| **PC-Tidy** | `1.0.0` | Local disk analyzer, duplicate finder, and safe file organizer (GUI + CLI, requires Python 3.10+). |

## Download

Get the latest installer from [**Releases**](https://github.com/richard12386/WinTools-4in1/releases/latest):

- **`WinTools-4in1-Setup.exe`** — 4-in-1 setup (`hybrid` mode: checks GitHub Releases with SHA-256 verification and falls back to the embedded offline bundle).

## Build from Source

Prerequisites: Rust (`cargo`), Windows SDK (`rc.exe`), .NET Framework 4.x (`csc.exe`, built into Windows), Python 3.10+.

```powershell
# Rebuild all 4 apps and package WinTools-4in1-Setup.exe
powershell -ExecutionPolicy Bypass -File .\suite-installer\build.ps1 -RebuildApps
```

## Installer CLI Options

```powershell
# Unattended install (current user)
.\WinTools-4in1-Setup.exe --silent --scope user --apps rust-cmd,rust-ps,fastlaunch,pc-tidy --lang en

# Unattended uninstall
.\WinTools-4in1-Setup.exe --silent --uninstall --scope user
```
