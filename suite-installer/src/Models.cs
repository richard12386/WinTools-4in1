using System;
using System.Collections.Generic;
using System.Drawing;

namespace WinToolsInstaller
{
    public enum InstallScope
    {
        CurrentUser = 0,
        AllUsers = 1
    }

    public enum SourceMode
    {
        Offline = 0,
        Hybrid = 1,
        Online = 2
    }

    public sealed class AppDescriptor
    {
        public string Id { get; set; }
        public string DisplayName { get; set; }
        public string Version { get; set; }
        public string IconResource { get; set; }
        public Color AccentColor { get; set; }
        public long PayloadBytes { get; set; }
        public string DownloadUrl { get; set; }
        public string Sha256 { get; set; }
        public bool HasAdminShortcut { get; set; }
        public bool IsGuiApp { get; set; }
        public bool IsCliApp { get; set; }
    }

    public sealed class InstallOptions
    {
        public InstallScope Scope { get; set; }
        public string InstallDir { get; set; }
        public List<string> SelectedApps { get; set; }
        public bool AddToPath { get; set; }
        public bool CreateStartMenuShortcuts { get; set; }
        public bool CreateDesktopShortcuts { get; set; }
        public bool CreateAdminShortcuts { get; set; }
        public SourceMode SourceMode { get; set; }
        public string Language { get; set; }

        public InstallOptions()
        {
            Scope = InstallScope.CurrentUser;
            SelectedApps = new List<string> { "rust-cmd", "rust-ps", "fastlaunch", "pc-tidy" };
            AddToPath = true;
            CreateStartMenuShortcuts = true;
            CreateDesktopShortcuts = false;
            CreateAdminShortcuts = true;
            SourceMode = SourceMode.Offline;
            Language = "en";
        }
    }

    public sealed class InstalledReceipt
    {
        public string SuiteVersion { get; set; }
        public string Scope { get; set; }
        public string InstallDir { get; set; }
        public string Language { get; set; }
        public string InstalledAtUtc { get; set; }
        public List<string> InstalledApps { get; set; }
        public List<string> PathEntries { get; set; }
        public List<string> CreatedShortcuts { get; set; }
        public string StartMenuFolder { get; set; }
        public bool RegistryWritten { get; set; }

        public InstalledReceipt()
        {
            InstalledApps = new List<string>();
            PathEntries = new List<string>();
            CreatedShortcuts = new List<string>();
        }
    }

    public sealed class ProgressInfo
    {
        public int Percent { get; set; }
        public string Stage { get; set; }
        public string Detail { get; set; }
    }

    public sealed class CliOptions
    {
        public bool ShowHelp { get; set; }
        public bool Silent { get; set; }
        public bool Uninstall { get; set; }
        public bool AutoStart { get; set; }
        public bool NoPath { get; set; }
        public bool NoStartMenu { get; set; }
        public bool Desktop { get; set; }
        public bool NoAdminShortcuts { get; set; }
        public bool SkipRegistry { get; set; }
        public string Scope { get; set; }
        public string InstallDir { get; set; }
        public string AppsCsv { get; set; }
        public string Language { get; set; }
        public string SourceMode { get; set; }
        public string SourcesFile { get; set; }
    }
}
