# WinTools 4-in-1 Setup

Standalone Windows 4-in-1 offline installer (ready for GitHub Releases online mode) for:

1. **rust-cmd** (`v0.2.0`) — Fast Rust replacement for `cmd.exe`
2. **rust-ps** (`v0.1.0`) — Fast Rust PowerShell-style shell
3. **fastlaunch** (`v0.1.0`) — Instant app launcher & startup benchmarker
4. **PC-Tidy** (`v1.0.0`) — Local disk analyzer, duplicate finder & file organizer (GUI + CLI)

## Features

- **Single self-contained `.exe`** (`dist\WinTools-4in1-Setup.exe`) with all 4 apps compressed inside — works 100% offline.
- **Language switcher** in the header: **EN** (default) / **CZ** / **RU**.
- **Scope selection**:
  - **Current user only** (`%LOCALAPPDATA%\WinToolsSuite`) — User `PATH`, Start Menu, Windows Apps uninstaller, no UAC needed.
  - **All users / system-wide** (`C:\Program Files\WinToolsSuite`) — Machine `PATH`, Common Start Menu, HKLM uninstaller, auto-elevates via UAC.
- **Native Windows integration**:
  - Preserves `REG_EXPAND_SZ` in `PATH` and broadcasts `WM_SETTINGCHANGE`.
  - Native `.lnk` shortcuts including `[Admin]` elevated shortcuts with custom admin icons for `rust-cmd` and `rust-ps`.
  - Clean uninstaller registered in Windows Settings → Apps & Features.
- **GitHub Releases online-ready**: Drop a configured `sources.json` next to the `.exe` (or rebuild after editing `sources.json`) to switch from `offline` to `hybrid` or `online` downloading with SHA-256 verification.

## Build

```powershell
# Package current release binaries into dist\WinTools-4in1-Setup.exe
.\build.ps1

# Rebuild all 4 apps first, then package
.\build.ps1 -RebuildApps
```

## Enabling GitHub Online Mode Later

Edit `sources.json` (either before running `.\build.ps1` or by placing `sources.json` next to `WinTools-4in1-Setup.exe`):

```json
{
  "mode": "hybrid",
  "githubRepo": "your-user/your-repo",
  "apps": {
    "rust-cmd": {
      "version": "0.2.0",
      "downloadUrl": "https://github.com/your-user/your-repo/releases/latest/download/rust-cmd.exe",
      "sha256": ""
    }
  }
}
```

- `"mode": "offline"` — always extracts from the embedded 4-in-1 bundle (default).
- `"mode": "hybrid"` — tries `downloadUrl` first and automatically falls back to the embedded offline bundle if offline.
- `"mode": "online"` — downloads from `downloadUrl` only.

## CLI / Silent Flags

```powershell
.\dist\WinTools-4in1-Setup.exe --silent --scope user --dir "C:\Tools\WinTools" --apps rust-cmd,rust-ps,fastlaunch,pc-tidy --lang en
.\dist\WinTools-4in1-Setup.exe --silent --uninstall --scope user --dir "C:\Tools\WinTools"
```
