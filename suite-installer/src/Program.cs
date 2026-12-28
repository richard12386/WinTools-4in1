using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace WinToolsInstaller
{
    static class Program
    {
        [DllImport("user32.dll")]
        private static extern bool SetProcessDPIAware();

        [DllImport("kernel32.dll")]
        private static extern bool AttachConsole(int dwProcessId);

        [STAThread]
        static int Main(string[] args)
        {
            try { SetProcessDPIAware(); } catch { }

            CliOptions cli = ParseArgs(args);

            if (cli.ShowHelp)
            {
                AttachConsole(-1);
                PrintHelp();
                return 0;
            }

            InstallerEngine engine = new InstallerEngine(cli.SourcesFile);

            if (cli.Silent)
            {
                AttachConsole(-1);
                return RunSilent(engine, cli);
            }

            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            using (MainForm form = new MainForm(engine, cli))
            {
                Application.Run(form);
            }
            return 0;
        }

        private static int RunSilent(InstallerEngine engine, CliOptions cli)
        {
            try
            {
                string lang = Localization.NormalizeLanguage(cli.Language ?? "en");
                InstallScope scope = string.Equals(cli.Scope, "machine", StringComparison.OrdinalIgnoreCase)
                    ? InstallScope.AllUsers
                    : InstallScope.CurrentUser;
                string dir = string.IsNullOrWhiteSpace(cli.InstallDir)
                    ? InstallerEngine.GetDefaultInstallDir(scope)
                    : cli.InstallDir;

                if (cli.Uninstall)
                {
                    engine.Uninstall(
                        scope,
                        dir,
                        lang,
                        cli.SkipRegistry,
                        false,
                        null,
                        msg => Console.WriteLine(msg));
                    Console.WriteLine("UNINSTALL_OK");
                    return 0;
                }

                InstallOptions opts = new InstallOptions
                {
                    Scope = scope,
                    InstallDir = dir,
                    AddToPath = !cli.NoPath,
                    CreateStartMenuShortcuts = !cli.NoStartMenu,
                    CreateAdminShortcuts = !cli.NoStartMenu && !cli.NoAdminShortcuts,
                    CreateDesktopShortcuts = cli.Desktop,
                    SourceMode = string.IsNullOrWhiteSpace(cli.SourceMode)
                        ? engine.DefaultSourceMode
                        : InstallerEngine.ParseSourceMode(cli.SourceMode),
                    Language = lang
                };

                if (!string.IsNullOrWhiteSpace(cli.AppsCsv))
                {
                    opts.SelectedApps = new List<string>(
                        cli.AppsCsv.Split(new char[] { ',' }, StringSplitOptions.RemoveEmptyEntries));
                }

                engine.Install(opts, cli.SkipRegistry, null, msg => Console.WriteLine(msg));
                Console.WriteLine("INSTALL_OK");
                return 0;
            }
            catch (Exception ex)
            {
                Console.Error.WriteLine("ERROR: " + ex.Message);
                return 1;
            }
        }

        private static CliOptions ParseArgs(string[] args)
        {
            CliOptions o = new CliOptions();
            if (args == null) return o;

            for (int i = 0; i < args.Length; i++)
            {
                string a = args[i].Trim();
                string low = a.ToLowerInvariant();
                if (low == "-h" || low == "--help" || low == "/?")
                {
                    o.ShowHelp = true;
                }
                else if (low == "--silent" || low == "/s")
                {
                    o.Silent = true;
                }
                else if (low == "--uninstall")
                {
                    o.Uninstall = true;
                }
                else if (low == "--auto")
                {
                    o.AutoStart = true;
                }
                else if (low == "--no-path")
                {
                    o.NoPath = true;
                }
                else if (low == "--no-startmenu")
                {
                    o.NoStartMenu = true;
                }
                else if (low == "--desktop")
                {
                    o.Desktop = true;
                }
                else if (low == "--no-admin-shortcuts")
                {
                    o.NoAdminShortcuts = true;
                }
                else if (low == "--skip-registry")
                {
                    o.SkipRegistry = true;
                }
                else if (low == "--scope" && i + 1 < args.Length)
                {
                    o.Scope = args[++i];
                }
                else if ((low == "--dir" || low == "-d") && i + 1 < args.Length)
                {
                    o.InstallDir = args[++i];
                }
                else if (low == "--apps" && i + 1 < args.Length)
                {
                    o.AppsCsv = args[++i];
                }
                else if (low == "--lang" && i + 1 < args.Length)
                {
                    o.Language = args[++i];
                }
                else if (low == "--source" && i + 1 < args.Length)
                {
                    o.SourceMode = args[++i];
                }
                else if (low == "--sources" && i + 1 < args.Length)
                {
                    o.SourcesFile = args[++i];
                }
            }
            return o;
        }

        private static void PrintHelp()
        {
            Console.WriteLine("WinTools 4-in-1 Suite Installer");
            Console.WriteLine("Usage: WinTools-4in1-Setup.exe [options]");
            Console.WriteLine();
            Console.WriteLine("  --silent                Run unattended without GUI");
            Console.WriteLine("  --uninstall             Uninstall existing installation");
            Console.WriteLine("  --scope user|machine    Install for current user or all users");
            Console.WriteLine("  --dir <path>            Custom installation directory");
            Console.WriteLine("  --apps <csv>            Comma-separated apps: rust-cmd,rust-ps,fastlaunch,pc-tidy");
            Console.WriteLine("  --lang en|cz|ru         UI language (default: en)");
            Console.WriteLine("  --no-path               Do not modify PATH");
            Console.WriteLine("  --no-startmenu          Do not create Start Menu shortcuts");
            Console.WriteLine("  --no-admin-shortcuts    Do not create Admin shortcuts for rust-cmd/rust-ps");
            Console.WriteLine("  --desktop               Create Desktop shortcuts");
            Console.WriteLine("  --source offline|hybrid|online   Payload source mode");
            Console.WriteLine("  --sources <json>        Custom sources.json (e.g. GitHub Releases URLs)");
        }
    }
}
