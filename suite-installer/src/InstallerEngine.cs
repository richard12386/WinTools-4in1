using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.IO.Compression;
using System.Net;
using System.Reflection;
using System.Security.Cryptography;
using System.Security.Principal;
using System.Text;
using System.Web.Script.Serialization;
using Microsoft.Win32;

namespace WinToolsInstaller
{
    public sealed class InstallerEngine
    {
        public const string SuiteId = "WinTools4in1Suite";
        public const string DefaultFolderName = "WinToolsSuite";
        public const string StartMenuFolderName = "WinTools 4-in-1 Suite";
        public const string ReceiptFileName = "install-receipt.json";
        public const string SelfCopyExeName = "WinTools-4in1-Setup.exe";

        public string SuiteName { get; private set; }
        public string SuiteVersion { get; private set; }
        public string Publisher { get; private set; }
        public string GithubRepo { get; private set; }
        public SourceMode DefaultSourceMode { get; private set; }
        public List<AppDescriptor> Apps { get; private set; }

        public InstallerEngine(string externalSourcesPath)
        {
            SuiteName = "WinTools 4-in-1 Suite";
            SuiteVersion = "1.0.0";
            Publisher = "WinTools Suite";
            GithubRepo = "";
            DefaultSourceMode = SourceMode.Offline;

            Apps = new List<AppDescriptor>
            {
                new AppDescriptor
                {
                    Id = "rust-cmd",
                    DisplayName = "rust-cmd",
                    Version = "0.2.0",
                    IconResource = "rust-cmd.ico",
                    AccentColor = Color.FromArgb(245, 158, 11),
                    HasAdminShortcut = true,
                    IsCliApp = true,
                    IsGuiApp = false
                },
                new AppDescriptor
                {
                    Id = "rust-ps",
                    DisplayName = "rust-ps",
                    Version = "0.1.0",
                    IconResource = "rust-ps.ico",
                    AccentColor = Color.FromArgb(56, 189, 248),
                    HasAdminShortcut = true,
                    IsCliApp = true,
                    IsGuiApp = false
                },
                new AppDescriptor
                {
                    Id = "fastlaunch",
                    DisplayName = "fastlaunch",
                    Version = "0.1.0",
                    IconResource = "fastlaunch.ico",
                    AccentColor = Color.FromArgb(52, 211, 153),
                    HasAdminShortcut = false,
                    IsCliApp = true,
                    IsGuiApp = false
                },
                new AppDescriptor
                {
                    Id = "pc-tidy",
                    DisplayName = "PC-Tidy",
                    Version = "1.0.0",
                    IconResource = "pc_tidy.ico",
                    AccentColor = Color.FromArgb(167, 139, 250),
                    HasAdminShortcut = false,
                    IsCliApp = true,
                    IsGuiApp = true
                }
            };

            LoadSourcesMetadata(externalSourcesPath);
            PopulatePayloadSizes();
        }

        public static bool IsAdministrator()
        {
            try
            {
                using (WindowsIdentity id = WindowsIdentity.GetCurrent())
                {
                    WindowsPrincipal principal = new WindowsPrincipal(id);
                    return principal.IsInRole(WindowsBuiltInRole.Administrator);
                }
            }
            catch
            {
                return false;
            }
        }

        public static string GetDefaultInstallDir(InstallScope scope)
        {
            if (scope == InstallScope.AllUsers)
            {
                string pf = Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles);
                return Path.Combine(pf, DefaultFolderName);
            }
            string local = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
            return Path.Combine(local, DefaultFolderName);
        }

        public static string GetStartMenuRoot(InstallScope scope)
        {
            if (scope == InstallScope.AllUsers)
            {
                return Path.Combine(
                    Environment.GetFolderPath(Environment.SpecialFolder.CommonPrograms),
                    StartMenuFolderName);
            }
            return Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.Programs),
                StartMenuFolderName);
        }

        public static string GetDesktopDir(InstallScope scope)
        {
            if (scope == InstallScope.AllUsers)
            {
                return Environment.GetFolderPath(Environment.SpecialFolder.CommonDesktopDirectory);
            }
            return Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory);
        }

        public static Icon LoadEmbeddedIcon(string resourceName, int width, int height)
        {
            try
            {
                Assembly asm = Assembly.GetExecutingAssembly();
                using (Stream s = asm.GetManifestResourceStream(resourceName))
                {
                    if (s == null) return null;
                    using (Icon raw = new Icon(s))
                    {
                        return new Icon(raw, new Size(width, height));
                    }
                }
            }
            catch
            {
                return null;
            }
        }

        private void LoadSourcesMetadata(string externalSourcesPath)
        {
            string json = null;

            // 1) Explicit --sources path
            if (!string.IsNullOrEmpty(externalSourcesPath) && File.Exists(externalSourcesPath))
            {
                json = File.ReadAllText(externalSourcesPath, Encoding.UTF8);
            }
            else
            {
                // 2) Optional side-by-side sources.json next to setup exe (enables online GitHub mode without rebuilding)
                string besideExe = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "sources.json");
                if (File.Exists(besideExe))
                {
                    try { json = File.ReadAllText(besideExe, Encoding.UTF8); } catch { }
                }
            }

            // 3) Embedded sources.json resource
            if (string.IsNullOrEmpty(json))
            {
                Assembly asm = Assembly.GetExecutingAssembly();
                using (Stream s = asm.GetManifestResourceStream("sources.json"))
                {
                    if (s != null)
                    {
                        using (StreamReader sr = new StreamReader(s, Encoding.UTF8))
                        {
                            json = sr.ReadToEnd();
                        }
                    }
                }
            }

            if (string.IsNullOrEmpty(json)) return;

            try
            {
                JavaScriptSerializer ser = new JavaScriptSerializer();
                Dictionary<string, object> root = ser.Deserialize<Dictionary<string, object>>(json);
                if (root == null) return;

                string val;
                if (TryGetString(root, "suiteName", out val) && val.Length > 0) SuiteName = val;
                if (TryGetString(root, "suiteVersion", out val) && val.Length > 0) SuiteVersion = val;
                if (TryGetString(root, "publisher", out val) && val.Length > 0) Publisher = val;
                if (TryGetString(root, "githubRepo", out val)) GithubRepo = val;
                if (TryGetString(root, "mode", out val))
                {
                    DefaultSourceMode = ParseSourceMode(val);
                }

                object appsObj;
                if (root.TryGetValue("apps", out appsObj) && appsObj is Dictionary<string, object>)
                {
                    Dictionary<string, object> appsMap = (Dictionary<string, object>)appsObj;
                    foreach (AppDescriptor app in Apps)
                    {
                        object entryObj;
                        if (appsMap.TryGetValue(app.Id, out entryObj) && entryObj is Dictionary<string, object>)
                        {
                            Dictionary<string, object> entry = (Dictionary<string, object>)entryObj;
                            string v;
                            if (TryGetString(entry, "version", out v) && v.Length > 0) app.Version = v;
                            if (TryGetString(entry, "downloadUrl", out v)) app.DownloadUrl = v;
                            if (TryGetString(entry, "sha256", out v)) app.Sha256 = v;
                        }
                    }
                }
            }
            catch { }
        }

        private void PopulatePayloadSizes()
        {
            try
            {
                Assembly asm = Assembly.GetExecutingAssembly();
                using (Stream s = asm.GetManifestResourceStream("payload.zip"))
                {
                    if (s == null) return;
                    using (ZipArchive zip = new ZipArchive(s, ZipArchiveMode.Read, true))
                    {
                        foreach (AppDescriptor app in Apps)
                        {
                            string prefix = "apps/" + app.Id + "/";
                            long total = 0;
                            foreach (ZipArchiveEntry e in zip.Entries)
                            {
                                string normName = e.FullName.Replace('\\', '/');
                                if (normName.StartsWith(prefix, StringComparison.OrdinalIgnoreCase))
                                {
                                    total += e.Length;
                                }
                            }
                            app.PayloadBytes = total;
                        }
                    }
                }
            }
            catch { }
        }

        public static SourceMode ParseSourceMode(string s)
        {
            if (string.IsNullOrWhiteSpace(s)) return SourceMode.Offline;
            switch (s.Trim().ToLowerInvariant())
            {
                case "online": return SourceMode.Online;
                case "hybrid": return SourceMode.Hybrid;
                default: return SourceMode.Offline;
            }
        }

        public static string FormatBytes(long bytes)
        {
            if (bytes <= 0) return "—";
            if (bytes < 1024) return bytes + " B";
            double kb = bytes / 1024.0;
            if (kb < 1024.0) return kb.ToString("0") + " KB";
            double mb = kb / 1024.0;
            return mb.ToString("0.00") + " MB";
        }

        public InstalledReceipt ReadReceipt(string installDir)
        {
            if (string.IsNullOrWhiteSpace(installDir)) return null;
            try
            {
                string path = Path.Combine(installDir, ReceiptFileName);
                if (!File.Exists(path)) return null;
                string json = File.ReadAllText(path, Encoding.UTF8);
                JavaScriptSerializer ser = new JavaScriptSerializer();
                return ser.Deserialize<InstalledReceipt>(json);
            }
            catch
            {
                return null;
            }
        }

        public HashSet<string> DetectInstalledApps(string installDir)
        {
            HashSet<string> found = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            if (string.IsNullOrWhiteSpace(installDir) || !Directory.Exists(installDir))
                return found;

            if (File.Exists(Path.Combine(installDir, "bin", "rust-cmd.exe"))) found.Add("rust-cmd");
            if (File.Exists(Path.Combine(installDir, "bin", "rust-ps.exe"))) found.Add("rust-ps");
            if (File.Exists(Path.Combine(installDir, "bin", "fastlaunch.exe"))) found.Add("fastlaunch");
            if (File.Exists(Path.Combine(installDir, "pc-tidy", "PC-Tidy.exe"))) found.Add("pc-tidy");

            return found;
        }

        public InstalledReceipt Install(
            InstallOptions opts,
            bool skipRegistry,
            Action<ProgressInfo> progress,
            Action<string> log)
        {
            string lang = Localization.NormalizeLanguage(opts.Language);
            string installDir = Path.GetFullPath(opts.InstallDir.Trim());
            string binDir = Path.Combine(installDir, "bin");
            string iconsDir = Path.Combine(installDir, "icons");

            Report(progress, log, 5, Localization.T(lang, "stage_prepare"), installDir);

            Directory.CreateDirectory(installDir);
            Directory.CreateDirectory(binDir);
            Directory.CreateDirectory(iconsDir);

            // Preserve any existing receipt state so updating/adding apps keeps track of everything
            InstalledReceipt existing = ReadReceipt(installDir);
            InstalledReceipt receipt = existing ?? new InstalledReceipt();
            receipt.SuiteVersion = SuiteVersion;
            receipt.Scope = opts.Scope == InstallScope.AllUsers ? "machine" : "user";
            receipt.InstallDir = installDir;
            receipt.Language = lang;
            receipt.InstalledAtUtc = DateTime.UtcNow.ToString("o");

            // Extract shared icons (admin icons + installer icon)
            ExtractSharedIcons(iconsDir, log);

            int totalApps = opts.SelectedApps.Count;
            int idx = 0;

            foreach (string appId in opts.SelectedApps)
            {
                idx++;
                AppDescriptor app = FindApp(appId);
                if (app == null) continue;

                int pct = 10 + (int)((idx - 1) * 60.0 / Math.Max(1, totalApps));
                bool installedOnline = false;

                if ((opts.SourceMode == SourceMode.Online || opts.SourceMode == SourceMode.Hybrid) &&
                    !string.IsNullOrWhiteSpace(app.DownloadUrl))
                {
                    try
                    {
                        Report(progress, log, pct, Localization.T(lang, "stage_download", app.DisplayName), app.DownloadUrl);
                        DownloadAndInstallApp(app, installDir, binDir, lang, progress, log);
                        installedOnline = true;
                    }
                    catch (Exception ex)
                    {
                        if (opts.SourceMode == SourceMode.Online)
                        {
                            throw new InvalidOperationException("Online download failed for " + app.DisplayName + ": " + ex.Message, ex);
                        }
                        if (log != null) log("  [fallback] Online download unavailable (" + ex.Message + "), using offline bundle.");
                    }
                }

                if (!installedOnline)
                {
                    Report(progress, log, pct, Localization.T(lang, "stage_extract", app.DisplayName), app.Version);
                    ExtractAppFromPayload(app, installDir, binDir, log);
                }

                if (!receipt.InstalledApps.Contains(app.Id))
                {
                    receipt.InstalledApps.Add(app.Id);
                }
            }

            // Copy self as uninstaller/modifier inside installDir
            string selfCopyPath = Path.Combine(installDir, SelfCopyExeName);
            try
            {
                string currentExe = Process.GetCurrentProcess().MainModule.FileName;
                if (!string.Equals(Path.GetFullPath(currentExe), Path.GetFullPath(selfCopyPath), StringComparison.OrdinalIgnoreCase))
                {
                    File.Copy(currentExe, selfCopyPath, true);
                    if (log != null) log("Copied setup/uninstaller -> " + selfCopyPath);
                }
            }
            catch (Exception ex)
            {
                if (log != null) log("Warning: could not copy uninstaller exe: " + ex.Message);
            }

            // Shortcuts
            if (opts.CreateStartMenuShortcuts || opts.CreateDesktopShortcuts)
            {
                Report(progress, log, 78, Localization.T(lang, "stage_shortcuts"), "");
                CreateShortcuts(opts, installDir, binDir, iconsDir, selfCopyPath, receipt, log);
            }

            // PATH
            if (opts.AddToPath)
            {
                Report(progress, log, 86, Localization.T(lang, "stage_path"), binDir);
                bool added = PathManager.AddToPath(opts.Scope, binDir);
                if (!receipt.PathEntries.Contains(binDir))
                {
                    receipt.PathEntries.Add(binDir);
                }
                if (log != null) log(added ? "Added to PATH: " + binDir : "Already in PATH: " + binDir);
            }

            // Register Add/Remove Programs
            if (!skipRegistry)
            {
                Report(progress, log, 93, Localization.T(lang, "stage_register"), "");
                RegisterUninstallEntry(opts.Scope, installDir, selfCopyPath, iconsDir, lang, log);
                receipt.RegistryWritten = true;
            }

            // Write receipt
            WriteReceipt(installDir, receipt);

            Report(progress, log, 100, Localization.T(lang, "stage_done"), "");
            return receipt;
        }

        public void Uninstall(
            InstallScope scope,
            string installDir,
            string language,
            bool skipRegistry,
            bool scheduleSelfDelete,
            Action<ProgressInfo> progress,
            Action<string> log)
        {
            string lang = Localization.NormalizeLanguage(language);
            string fullDir = Path.GetFullPath(installDir.Trim());
            InstalledReceipt receipt = ReadReceipt(fullDir);

            if (receipt != null && !string.IsNullOrEmpty(receipt.Scope))
            {
                scope = string.Equals(receipt.Scope, "machine", StringComparison.OrdinalIgnoreCase)
                    ? InstallScope.AllUsers
                    : InstallScope.CurrentUser;
            }

            // 1) Remove shortcuts
            Report(progress, log, 20, Localization.T(lang, "stage_un_shortcuts"), "");
            if (receipt != null && receipt.CreatedShortcuts != null)
            {
                foreach (string sc in receipt.CreatedShortcuts)
                {
                    TryDeleteFile(sc, log);
                }
            }
            string smDir = (receipt != null && !string.IsNullOrEmpty(receipt.StartMenuFolder))
                ? receipt.StartMenuFolder
                : GetStartMenuRoot(scope);
            if (!string.IsNullOrEmpty(smDir) && Directory.Exists(smDir))
            {
                TryDeleteDirectory(smDir, log);
            }

            // 2) Clean PATH
            Report(progress, log, 45, Localization.T(lang, "stage_un_path"), "");
            HashSet<string> pathEntries = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            pathEntries.Add(Path.Combine(fullDir, "bin"));
            if (receipt != null && receipt.PathEntries != null)
            {
                foreach (string pe in receipt.PathEntries) pathEntries.Add(pe);
            }
            foreach (string pe in pathEntries)
            {
                try
                {
                    if (PathManager.RemoveFromPath(scope, pe))
                    {
                        if (log != null) log("Removed from PATH: " + pe);
                    }
                }
                catch (Exception ex)
                {
                    if (log != null) log("Warning removing PATH entry: " + ex.Message);
                }
            }

            // 3) Remove registry entry
            if (!skipRegistry)
            {
                Report(progress, log, 65, Localization.T(lang, "stage_un_reg"), "");
                UnregisterUninstallEntry(scope, log);
            }

            // 4) Delete installed files
            Report(progress, log, 82, Localization.T(lang, "stage_un_files"), fullDir);
            string currentExe = Path.GetFullPath(Process.GetCurrentProcess().MainModule.FileName);
            bool runningInsideInstallDir = currentExe.StartsWith(
                fullDir.TrimEnd('\\') + "\\",
                StringComparison.OrdinalIgnoreCase);

            TryDeleteDirectory(Path.Combine(fullDir, "bin"), log);
            TryDeleteDirectory(Path.Combine(fullDir, "pc-tidy"), log);
            TryDeleteDirectory(Path.Combine(fullDir, "icons"), log);
            TryDeleteFile(Path.Combine(fullDir, ReceiptFileName), log);

            if (!runningInsideInstallDir)
            {
                TryDeleteFile(Path.Combine(fullDir, SelfCopyExeName), log);
                TryDeleteDirectory(fullDir, log);
            }
            else if (scheduleSelfDelete)
            {
                ScheduleDeferredDirectoryDelete(fullDir);
                if (log != null) log("Scheduled cleanup of " + fullDir + " after exit.");
            }

            Report(progress, log, 100, Localization.T(lang, "stage_done"), "");
        }

        private void ExtractSharedIcons(string iconsDir, Action<string> log)
        {
            Assembly asm = Assembly.GetExecutingAssembly();
            using (Stream s = asm.GetManifestResourceStream("payload.zip"))
            {
                if (s == null) return;
                using (ZipArchive zip = new ZipArchive(s, ZipArchiveMode.Read, true))
                {
                    foreach (ZipArchiveEntry entry in zip.Entries)
                    {
                        string normName = entry.FullName.Replace('\\', '/');
                        if (!normName.StartsWith("icons/", StringComparison.OrdinalIgnoreCase)) continue;
                        string fileName = Path.GetFileName(normName);
                        if (string.IsNullOrEmpty(fileName)) continue;
                        string dest = Path.Combine(iconsDir, fileName);
                        ExtractEntrySafe(entry, dest);
                    }
                }
            }
            if (log != null) log("Extracted suite icons -> " + iconsDir);
        }

        private void ExtractAppFromPayload(AppDescriptor app, string installDir, string binDir, Action<string> log)
        {
            Assembly asm = Assembly.GetExecutingAssembly();
            using (Stream s = asm.GetManifestResourceStream("payload.zip"))
            {
                if (s == null)
                {
                    throw new InvalidOperationException("Embedded offline payload.zip is missing from installer.");
                }

                string prefix = "apps/" + app.Id + "/";
                int extractedCount = 0;

                using (ZipArchive zip = new ZipArchive(s, ZipArchiveMode.Read, true))
                {
                    foreach (ZipArchiveEntry entry in zip.Entries)
                    {
                        string normName = entry.FullName.Replace('\\', '/');
                        if (!normName.StartsWith(prefix, StringComparison.OrdinalIgnoreCase)) continue;
                        string rel = normName.Substring(prefix.Length).Replace('/', '\\');
                        if (string.IsNullOrEmpty(rel) || rel.EndsWith("\\")) continue;

                        string dest;
                        if (app.Id == "pc-tidy")
                        {
                            dest = Path.Combine(installDir, "pc-tidy", rel);
                        }
                        else
                        {
                            dest = Path.Combine(binDir, rel);
                        }

                        ExtractEntrySafe(entry, dest);
                        extractedCount++;
                    }
                }

                if (extractedCount == 0)
                {
                    throw new InvalidOperationException("No files found in payload.zip for " + app.Id);
                }

                if (app.Id == "pc-tidy")
                {
                    WritePcTidyBinWrappers(binDir);
                }

                if (log != null) log("Installed " + app.DisplayName + " (" + extractedCount + " files)");
            }
        }

        private void DownloadAndInstallApp(
            AppDescriptor app,
            string installDir,
            string binDir,
            string lang,
            Action<ProgressInfo> progress,
            Action<string> log)
        {
            ServicePointManager.SecurityProtocol |= SecurityProtocolType.Tls12;
            string tempFile = Path.Combine(Path.GetTempPath(), "wintools-" + app.Id + "-" + Guid.NewGuid().ToString("N"));

            try
            {
                using (WebClient wc = new WebClient())
                {
                    wc.Headers[HttpRequestHeader.UserAgent] = "WinTools-4in1-Setup/" + SuiteVersion;
                    wc.DownloadFile(app.DownloadUrl, tempFile);
                }

                if (!string.IsNullOrWhiteSpace(app.Sha256))
                {
                    if (log != null) log(Localization.T(lang, "stage_verify", app.DisplayName));
                    string actual = ComputeSha256(tempFile);
                    if (!string.Equals(actual, app.Sha256.Trim(), StringComparison.OrdinalIgnoreCase))
                    {
                        throw new InvalidOperationException("SHA-256 mismatch for " + app.DisplayName);
                    }
                }

                if (app.DownloadUrl.EndsWith(".zip", StringComparison.OrdinalIgnoreCase))
                {
                    string targetDir = app.Id == "pc-tidy" ? Path.Combine(installDir, "pc-tidy") : binDir;
                    string fullTargetRoot = Path.GetFullPath(targetDir).TrimEnd('\\') + "\\";
                    using (ZipArchive zip = ZipFile.OpenRead(tempFile))
                    {
                        foreach (ZipArchiveEntry entry in zip.Entries)
                        {
                            string normName = entry.FullName.Replace('\\', '/');
                            if (string.IsNullOrEmpty(normName) || normName.EndsWith("/")) continue;
                            string rel = normName.Replace('/', '\\');
                            string dest = Path.GetFullPath(Path.Combine(targetDir, rel));
                            if (!dest.StartsWith(fullTargetRoot, StringComparison.OrdinalIgnoreCase))
                            {
                                throw new InvalidOperationException("Blocked unsafe archive entry: " + entry.FullName);
                            }
                            ExtractEntrySafe(entry, dest);
                        }
                    }
                }
                else
                {
                    string fileName = app.Id + ".exe";
                    string dest = Path.Combine(binDir, fileName);
                    File.Copy(tempFile, dest, true);
                }

                if (app.Id == "pc-tidy")
                {
                    WritePcTidyBinWrappers(binDir);
                }
                if (log != null) log("Downloaded & installed " + app.DisplayName + " from " + app.DownloadUrl);
            }
            finally
            {
                TryDeleteFile(tempFile, null);
            }
        }

        private static void WritePcTidyBinWrappers(string binDir)
        {
            string cmdWrapper =
                "@echo off\r\n" +
                "setlocal\r\n" +
                "call \"%~dp0..\\pc-tidy\\pc-tidy.cmd\" %*\r\n";
            File.WriteAllText(Path.Combine(binDir, "pc-tidy.cmd"), cmdWrapper, new UTF8Encoding(false));

            string psWrapper =
                "$target = Join-Path (Split-Path -Parent $MyInvocation.MyCommand.Path) '..\\pc-tidy\\pc-tidy.ps1'\r\n" +
                "& $target @args\r\n" +
                "exit $LASTEXITCODE\r\n";
            File.WriteAllText(Path.Combine(binDir, "pc-tidy.ps1"), psWrapper, new UTF8Encoding(false));
        }

        private void CreateShortcuts(
            InstallOptions opts,
            string installDir,
            string binDir,
            string iconsDir,
            string selfCopyPath,
            InstalledReceipt receipt,
            Action<string> log)
        {
            string userHome = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
            string smDir = GetStartMenuRoot(opts.Scope);
            string deskDir = GetDesktopDir(opts.Scope);

            if (opts.CreateStartMenuShortcuts)
            {
                Directory.CreateDirectory(smDir);
                receipt.StartMenuFolder = smDir;
            }

            foreach (string appId in opts.SelectedApps)
            {
                if (appId == "rust-cmd")
                {
                    string exe = Path.Combine(binDir, "rust-cmd.exe");
                    string adminIco = Path.Combine(iconsDir, "rust-cmd-admin.ico");
                    if (!File.Exists(adminIco)) adminIco = exe;

                    if (opts.CreateStartMenuShortcuts)
                    {
                        AddShortcut(receipt, Path.Combine(smDir, "rust-cmd.lnk"), exe, "", userHome, "rust-cmd Shell", exe, 0, false, log);
                        if (opts.CreateAdminShortcuts)
                        {
                            AddShortcut(receipt, Path.Combine(smDir, "rust-cmd (Admin).lnk"), exe, "", userHome, "rust-cmd Shell (Administrator)", adminIco, 0, true, log);
                        }
                    }
                    if (opts.CreateDesktopShortcuts)
                    {
                        AddShortcut(receipt, Path.Combine(deskDir, "rust-cmd.lnk"), exe, "", userHome, "rust-cmd Shell", exe, 0, false, log);
                    }
                }
                else if (appId == "rust-ps")
                {
                    string exe = Path.Combine(binDir, "rust-ps.exe");
                    string adminIco = Path.Combine(iconsDir, "rust-ps-admin.ico");
                    if (!File.Exists(adminIco)) adminIco = exe;

                    if (opts.CreateStartMenuShortcuts)
                    {
                        AddShortcut(receipt, Path.Combine(smDir, "rust-ps.lnk"), exe, "", userHome, "rust-ps Shell", exe, 0, false, log);
                        if (opts.CreateAdminShortcuts)
                        {
                            AddShortcut(receipt, Path.Combine(smDir, "rust-ps (Admin).lnk"), exe, "", userHome, "rust-ps Shell (Administrator)", adminIco, 0, true, log);
                        }
                    }
                    if (opts.CreateDesktopShortcuts)
                    {
                        AddShortcut(receipt, Path.Combine(deskDir, "rust-ps.lnk"), exe, "", userHome, "rust-ps Shell", exe, 0, false, log);
                    }
                }
                else if (appId == "fastlaunch")
                {
                    string exe = Path.Combine(binDir, "fastlaunch.exe");
                    if (opts.CreateStartMenuShortcuts)
                    {
                        AddShortcut(receipt, Path.Combine(smDir, "fastlaunch.lnk"), exe, "", userHome, "fastlaunch App Launcher", exe, 0, false, log);
                    }
                    if (opts.CreateDesktopShortcuts)
                    {
                        AddShortcut(receipt, Path.Combine(deskDir, "fastlaunch.lnk"), exe, "", userHome, "fastlaunch App Launcher", exe, 0, false, log);
                    }
                }
                else if (appId == "pc-tidy")
                {
                    string pcTidyDir = Path.Combine(installDir, "pc-tidy");
                    string exe = Path.Combine(pcTidyDir, "PC-Tidy.exe");
                    if (opts.CreateStartMenuShortcuts)
                    {
                        AddShortcut(receipt, Path.Combine(smDir, "PC-Tidy.lnk"), exe, "", pcTidyDir, "PC-Tidy Disk Analyzer & File Organizer", exe, 0, false, log);
                    }
                    if (opts.CreateDesktopShortcuts)
                    {
                        AddShortcut(receipt, Path.Combine(deskDir, "PC-Tidy.lnk"), exe, "", pcTidyDir, "PC-Tidy Disk Analyzer & File Organizer", exe, 0, false, log);
                    }
                }
            }

            if (opts.CreateStartMenuShortcuts && File.Exists(selfCopyPath))
            {
                string setupIcon = Path.Combine(iconsDir, "installer.ico");
                if (!File.Exists(setupIcon)) setupIcon = selfCopyPath;
                string args = "--uninstall --scope " + (opts.Scope == InstallScope.AllUsers ? "machine" : "user") +
                              " --dir \"" + installDir + "\" --lang " + Localization.NormalizeLanguage(opts.Language);
                AddShortcut(
                    receipt,
                    Path.Combine(smDir, "Uninstall WinTools 4-in-1 Suite.lnk"),
                    selfCopyPath,
                    args,
                    installDir,
                    "Modify or Uninstall WinTools 4-in-1 Suite",
                    setupIcon,
                    0,
                    opts.Scope == InstallScope.AllUsers,
                    log);
            }
        }

        private static void AddShortcut(
            InstalledReceipt receipt,
            string lnkPath,
            string target,
            string args,
            string workDir,
            string desc,
            string iconPath,
            int iconIndex,
            bool runAsAdmin,
            Action<string> log)
        {
            ShellLink.Create(lnkPath, target, args, workDir, desc, iconPath, iconIndex, runAsAdmin);
            if (!receipt.CreatedShortcuts.Contains(lnkPath))
            {
                receipt.CreatedShortcuts.Add(lnkPath);
            }
            if (log != null) log("Created shortcut -> " + lnkPath);
        }

        private void RegisterUninstallEntry(
            InstallScope scope,
            string installDir,
            string selfCopyPath,
            string iconsDir,
            string lang,
            Action<string> log)
        {
            RegistryKey root = scope == InstallScope.AllUsers ? Registry.LocalMachine : Registry.CurrentUser;
            string subKey = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\" + SuiteId;

            long totalBytes = ComputeDirectorySize(installDir);
            int estimatedKb = (int)Math.Max(1, totalBytes / 1024);
            string scopeArg = scope == InstallScope.AllUsers ? "machine" : "user";
            string uninstallCmd = "\"" + selfCopyPath + "\" --uninstall --scope " + scopeArg +
                                  " --dir \"" + installDir + "\" --lang " + lang;
            string modifyCmd = "\"" + selfCopyPath + "\" --scope " + scopeArg +
                               " --dir \"" + installDir + "\" --lang " + lang;
            string iconFile = Path.Combine(iconsDir, "installer.ico");
            if (!File.Exists(iconFile)) iconFile = selfCopyPath;

            using (RegistryKey key = root.CreateSubKey(subKey))
            {
                if (key == null) return;
                key.SetValue("DisplayName", SuiteName);
                key.SetValue("DisplayVersion", SuiteVersion);
                key.SetValue("Publisher", Publisher);
                key.SetValue("InstallLocation", installDir);
                key.SetValue("DisplayIcon", iconFile);
                key.SetValue("UninstallString", uninstallCmd);
                key.SetValue("ModifyPath", modifyCmd);
                key.SetValue("InstallDate", DateTime.Now.ToString("yyyyMMdd"));
                key.SetValue("EstimatedSize", estimatedKb, RegistryValueKind.DWord);
                key.SetValue("NoRepair", 0, RegistryValueKind.DWord);
                key.SetValue("NoModify", 0, RegistryValueKind.DWord);
            }

            if (log != null) log("Registered in Windows Apps (" + (scope == InstallScope.AllUsers ? "HKLM" : "HKCU") + ")");
        }

        private static void UnregisterUninstallEntry(InstallScope scope, Action<string> log)
        {
            RegistryKey root = scope == InstallScope.AllUsers ? Registry.LocalMachine : Registry.CurrentUser;
            string subKey = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\" + SuiteId;
            try
            {
                root.DeleteSubKeyTree(subKey, false);
                if (log != null) log("Removed registry key: " + subKey);
            }
            catch (Exception ex)
            {
                if (log != null) log("Warning removing registry key: " + ex.Message);
            }
        }

        private static void WriteReceipt(string installDir, InstalledReceipt receipt)
        {
            JavaScriptSerializer ser = new JavaScriptSerializer();
            string json = ser.Serialize(receipt);
            File.WriteAllText(Path.Combine(installDir, ReceiptFileName), json, new UTF8Encoding(false));
        }

        private AppDescriptor FindApp(string id)
        {
            foreach (AppDescriptor a in Apps)
            {
                if (string.Equals(a.Id, id, StringComparison.OrdinalIgnoreCase)) return a;
            }
            return null;
        }

        private static void ExtractEntrySafe(ZipArchiveEntry entry, string destPath)
        {
            string fullDest = Path.GetFullPath(destPath);
            string dir = Path.GetDirectoryName(fullDest);
            if (!string.IsNullOrEmpty(dir))
            {
                Directory.CreateDirectory(dir);
            }
            using (Stream src = entry.Open())
            using (FileStream dst = new FileStream(fullDest, FileMode.Create, FileAccess.Write, FileShare.None))
            {
                src.CopyTo(dst);
            }
        }

        private static string ComputeSha256(string filePath)
        {
            using (SHA256 sha = SHA256.Create())
            using (FileStream fs = File.OpenRead(filePath))
            {
                byte[] hash = sha.ComputeHash(fs);
                StringBuilder sb = new StringBuilder(hash.Length * 2);
                foreach (byte b in hash) sb.Append(b.ToString("x2"));
                return sb.ToString();
            }
        }

        private static long ComputeDirectorySize(string dir)
        {
            long sum = 0;
            try
            {
                foreach (string f in Directory.GetFiles(dir, "*", SearchOption.AllDirectories))
                {
                    try { sum += new FileInfo(f).Length; } catch { }
                }
            }
            catch { }
            return sum;
        }

        private static void TryDeleteFile(string path, Action<string> log)
        {
            if (string.IsNullOrEmpty(path)) return;
            try
            {
                if (File.Exists(path))
                {
                    File.Delete(path);
                    if (log != null) log("Deleted: " + path);
                }
            }
            catch (Exception ex)
            {
                if (log != null) log("Could not delete " + path + ": " + ex.Message);
            }
        }

        private static void TryDeleteDirectory(string path, Action<string> log)
        {
            if (string.IsNullOrEmpty(path)) return;
            try
            {
                if (Directory.Exists(path))
                {
                    Directory.Delete(path, true);
                    if (log != null) log("Removed folder: " + path);
                }
            }
            catch (Exception ex)
            {
                if (log != null) log("Could not remove folder " + path + ": " + ex.Message);
            }
        }

        private static void ScheduleDeferredDirectoryDelete(string dir)
        {
            try
            {
                string escaped = dir.Replace("\"", "");
                ProcessStartInfo psi = new ProcessStartInfo();
                psi.FileName = "cmd.exe";
                psi.Arguments = "/c ping 127.0.0.1 -n 3 >nul & rd /s /q \"" + escaped + "\"";
                psi.CreateNoWindow = true;
                psi.UseShellExecute = false;
                psi.WindowStyle = ProcessWindowStyle.Hidden;
                Process.Start(psi);
            }
            catch { }
        }

        private static bool TryGetString(Dictionary<string, object> dict, string key, out string val)
        {
            object obj;
            if (dict.TryGetValue(key, out obj) && obj != null)
            {
                val = obj.ToString();
                return true;
            }
            val = "";
            return false;
        }

        private static void Report(Action<ProgressInfo> progress, Action<string> log, int pct, string stage, string detail)
        {
            if (progress != null)
            {
                progress(new ProgressInfo { Percent = pct, Stage = stage, Detail = detail });
            }
            if (log != null)
            {
                string line = string.IsNullOrEmpty(detail) ? stage : (stage + " (" + detail + ")");
                log(line);
            }
        }
    }
}
