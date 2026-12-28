using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Net;
using System.Text;
using System.Threading;
using System.Windows.Forms;

namespace PCTidyLauncher
{
    static class Program
    {
        private const string ReadyPrefix = "PC_TIDY_READY ";
        private const string SingleInstanceMutexName = @"Local\PC-Tidy-Launcher";

        [STAThread]
        static void Main()
        {
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);

            string appDataDir = Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "PC-Tidy"
            );
            string profileDir = Path.Combine(appDataDir, "desktop-profile");
            string instanceUrlFile = Path.Combine(appDataDir, "instance.url");
            Directory.CreateDirectory(profileDir);

            bool ownsMutex = false;
            Mutex instanceMutex = new Mutex(false, SingleInstanceMutexName);
            try
            {
                try
                {
                    ownsMutex = instanceMutex.WaitOne(0, false);
                }
                catch (AbandonedMutexException)
                {
                    // Предыдущий экземпляр завершился аварийно — забираем мьютекс себе.
                    ownsMutex = true;
                }

                if (!ownsMutex)
                {
                    string existingUrl = WaitForExistingInstanceUrl(instanceUrlFile, 8000);
                    if (!string.IsNullOrEmpty(existingUrl))
                    {
                        OpenExistingInstanceWindow(profileDir, existingUrl);
                        return;
                    }
                    MessageBox.Show(
                        "Другой экземпляр PC Tidy уже запускается или завис.\nЗакройте его в Диспетчере задач и повторите запуск.",
                        "PC Tidy — уже запущен",
                        MessageBoxButtons.OK,
                        MessageBoxIcon.Information
                    );
                    return;
                }

                string projectDir = FindProjectDirectory();
                if (projectDir == null)
                {
                    MessageBox.Show(
                        "Не найдена папка проекта PC Tidy (pc_tidy\\__init__.py).\n" +
                        "Убедитесь, что PC-Tidy.exe находится в C:\\Users\\richa\\Projects\\pc-tidy.",
                        "PC Tidy — ошибка запуска",
                        MessageBoxButtons.OK,
                        MessageBoxIcon.Error
                    );
                    return;
                }

                string pythonPath = FindPythonExecutable();
                if (pythonPath == null)
                {
                    MessageBox.Show(
                        "Python не найден в системе.\nУстановите Python 3.10+ и добавьте его в PATH.",
                        "PC Tidy — ошибка запуска",
                        MessageBoxButtons.OK,
                        MessageBoxIcon.Error
                    );
                    return;
                }

                RunPrimaryInstance(projectDir, pythonPath, profileDir, instanceUrlFile);
            }
            catch (Exception ex)
            {
                MessageBox.Show(
                    "Не удалось запустить PC Tidy:\n" + ex.Message,
                    "PC Tidy — ошибка запуска",
                    MessageBoxButtons.OK,
                    MessageBoxIcon.Error
                );
            }
            finally
            {
                if (ownsMutex)
                {
                    try { instanceMutex.ReleaseMutex(); } catch { }
                }
                try { instanceMutex.Dispose(); } catch { }
            }
        }

        private static void RunPrimaryInstance(
            string projectDir,
            string pythonPath,
            string profileDir,
            string instanceUrlFile
        )
        {
            Process pyProc = null;
            try
            {
                string readyUrl = null;
                StringBuilder stderrBuf = new StringBuilder();
                ManualResetEventSlim readyEvent = new ManualResetEventSlim(false);
                object errLock = new object();

                ProcessStartInfo pyInfo = new ProcessStartInfo();
                pyInfo.FileName = pythonPath;
                pyInfo.Arguments = "-u -m pc_tidy serve --port 0 --no-open --desktop";
                pyInfo.WorkingDirectory = projectDir;
                pyInfo.UseShellExecute = false;
                pyInfo.CreateNoWindow = true;
                pyInfo.RedirectStandardOutput = true;
                pyInfo.RedirectStandardError = true;
                pyInfo.RedirectStandardInput = true;
                pyInfo.StandardOutputEncoding = Encoding.UTF8;
                pyInfo.StandardErrorEncoding = Encoding.UTF8;

                string existingPyPath = Environment.GetEnvironmentVariable("PYTHONPATH");
                if (string.IsNullOrEmpty(existingPyPath))
                {
                    pyInfo.EnvironmentVariables["PYTHONPATH"] = projectDir;
                }
                else
                {
                    pyInfo.EnvironmentVariables["PYTHONPATH"] = projectDir + ";" + existingPyPath;
                }
                pyInfo.EnvironmentVariables["PYTHONUTF8"] = "1";

                pyProc = new Process();
                pyProc.StartInfo = pyInfo;
                pyProc.EnableRaisingEvents = true;

                pyProc.OutputDataReceived += delegate(object sender, DataReceivedEventArgs e)
                {
                    if (e.Data == null) return;
                    if (e.Data.StartsWith(ReadyPrefix))
                    {
                        readyUrl = e.Data.Substring(ReadyPrefix.Length).Trim();
                        readyEvent.Set();
                    }
                };

                pyProc.ErrorDataReceived += delegate(object sender, DataReceivedEventArgs e)
                {
                    if (e.Data == null) return;
                    lock (errLock)
                    {
                        if (stderrBuf.Length < 4000)
                        {
                            stderrBuf.AppendLine(e.Data);
                        }
                    }
                };

                pyProc.Exited += delegate(object sender, EventArgs e)
                {
                    readyEvent.Set();
                };

                pyProc.Start();
                pyProc.BeginOutputReadLine();
                pyProc.BeginErrorReadLine();

                bool signaled = readyEvent.Wait(15000);
                if (!signaled || string.IsNullOrEmpty(readyUrl))
                {
                    string errText;
                    lock (errLock)
                    {
                        errText = stderrBuf.ToString().Trim();
                    }
                    string msg = string.IsNullOrEmpty(errText)
                        ? "Сервер PC Tidy не успел запуститься за 15 секунд."
                        : "Сервер PC Tidy завершился с ошибкой:\n\n" + errText;
                    MessageBox.Show(msg, "PC Tidy — ошибка запуска", MessageBoxButtons.OK, MessageBoxIcon.Error);
                    return;
                }

                if (!WaitForHttpReady(readyUrl, 5000))
                {
                    MessageBox.Show(
                        "Сервер PC Tidy запустился, но не отвечает по адресу " + readyUrl + ".",
                        "PC Tidy — ошибка запуска",
                        MessageBoxButtons.OK,
                        MessageBoxIcon.Error
                    );
                    return;
                }

                try
                {
                    File.WriteAllText(instanceUrlFile, readyUrl, new UTF8Encoding(false));
                }
                catch { }

                string appHost = FindDesktopAppHost();
                if (appHost != null)
                {
                    LaunchDesktopWindow(appHost, profileDir, readyUrl);
                }
                else
                {
                    RunFallbackControlWindow(readyUrl);
                }
            }
            finally
            {
                try
                {
                    if (File.Exists(instanceUrlFile)) File.Delete(instanceUrlFile);
                }
                catch { }
                ShutdownBackend(pyProc);
            }
        }

        private static string FindProjectDirectory()
        {
            string baseDir = AppDomain.CurrentDomain.BaseDirectory;
            if (IsProjectDir(baseDir)) return baseDir.TrimEnd('\\', '/');

            string fallback = @"C:\Users\richa\Projects\pc-tidy";
            if (IsProjectDir(fallback)) return fallback;

            return null;
        }

        private static bool IsProjectDir(string dir)
        {
            if (string.IsNullOrEmpty(dir)) return false;
            return File.Exists(Path.Combine(dir, "pc_tidy", "__init__.py"));
        }

        private static string FindPythonExecutable()
        {
            string pathEnv = Environment.GetEnvironmentVariable("PATH") ?? "";
            string[] dirs = pathEnv.Split(new char[] { ';' }, StringSplitOptions.RemoveEmptyEntries);
            foreach (string rawDir in dirs)
            {
                string dir = rawDir.Trim().Trim('"');
                if (string.IsNullOrEmpty(dir)) continue;
                try
                {
                    string cand = Path.Combine(dir, "python.exe");
                    if (File.Exists(cand) && cand.IndexOf(@"\WindowsApps\", StringComparison.OrdinalIgnoreCase) < 0)
                    {
                        return cand;
                    }
                }
                catch { }
            }

            string[] fallbacks = new string[]
            {
                @"C:\Python315\python.exe",
                @"C:\Python314\python.exe",
                @"C:\Python313\python.exe",
                @"C:\Python312\python.exe",
                @"C:\Windows\py.exe"
            };
            foreach (string cand in fallbacks)
            {
                if (File.Exists(cand)) return cand;
            }
            return null;
        }

        private static string FindDesktopAppHost()
        {
            string pf86 = Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86);
            string pf = Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles);
            string localApp = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);

            string[] candidates = new string[]
            {
                Path.Combine(pf86, @"Microsoft\Edge\Application\msedge.exe"),
                Path.Combine(pf, @"Microsoft\Edge\Application\msedge.exe"),
                Path.Combine(localApp, @"Microsoft\Edge\Application\msedge.exe"),
                Path.Combine(pf, @"Google\Chrome\Application\chrome.exe"),
                Path.Combine(pf86, @"Google\Chrome\Application\chrome.exe"),
                Path.Combine(localApp, @"Google\Chrome\Application\chrome.exe")
            };
            foreach (string cand in candidates)
            {
                if (!string.IsNullOrEmpty(cand) && File.Exists(cand))
                {
                    return cand;
                }
            }
            return null;
        }

        private static string BuildAppArgs(string profileDir, string url)
        {
            return "--app=" + url +
                " --user-data-dir=\"" + profileDir + "\"" +
                " --window-size=1380,860" +
                " --no-first-run" +
                " --no-default-browser-check" +
                " --disable-background-mode" +
                " --disable-sync" +
                " --disable-session-crashed-bubble" +
                " --new-window";
        }

        private static bool IsHttpReady(string url, int timeoutMs)
        {
            try
            {
                HttpWebRequest req = (HttpWebRequest)WebRequest.Create(url.TrimEnd('/') + "/api/config");
                req.Method = "GET";
                req.Timeout = timeoutMs;
                req.ReadWriteTimeout = timeoutMs;
                req.Proxy = null;
                using (HttpWebResponse resp = (HttpWebResponse)req.GetResponse())
                {
                    return resp.StatusCode == HttpStatusCode.OK;
                }
            }
            catch
            {
                return false;
            }
        }

        private static bool WaitForHttpReady(string url, int maxWaitMs)
        {
            Stopwatch sw = Stopwatch.StartNew();
            while (sw.ElapsedMilliseconds < maxWaitMs)
            {
                if (IsHttpReady(url, 800)) return true;
                Thread.Sleep(100);
            }
            return false;
        }

        private static string WaitForExistingInstanceUrl(string instanceUrlFile, int maxWaitMs)
        {
            Stopwatch sw = Stopwatch.StartNew();
            while (sw.ElapsedMilliseconds < maxWaitMs)
            {
                try
                {
                    if (File.Exists(instanceUrlFile))
                    {
                        string url = File.ReadAllText(instanceUrlFile, Encoding.UTF8).Trim().TrimStart('\uFEFF');
                        if (url.StartsWith("http://127.0.0.1:", StringComparison.OrdinalIgnoreCase) &&
                            IsHttpReady(url, 1000))
                        {
                            return url;
                        }
                    }
                }
                catch { }
                Thread.Sleep(150);
            }
            return null;
        }

        private static void OpenExistingInstanceWindow(string profileDir, string url)
        {
            string appHost = FindDesktopAppHost();
            if (appHost != null)
            {
                ProcessStartInfo appInfo = new ProcessStartInfo();
                appInfo.FileName = appHost;
                appInfo.Arguments = BuildAppArgs(profileDir, url);
                appInfo.UseShellExecute = false;
                try
                {
                    using (Process p = Process.Start(appInfo)) { }
                    return;
                }
                catch { }
            }
            try
            {
                Process.Start(new ProcessStartInfo(url) { UseShellExecute = true });
            }
            catch { }
        }

        private static bool IsProfileLocked(string profileDir)
        {
            string lockFile = Path.Combine(profileDir, "lockfile");
            if (!File.Exists(lockFile)) return false;
            try
            {
                using (FileStream fs = new FileStream(lockFile, FileMode.Open, FileAccess.ReadWrite, FileShare.None))
                {
                    return false;
                }
            }
            catch (IOException)
            {
                return true;
            }
            catch (UnauthorizedAccessException)
            {
                return true;
            }
        }

        private static void ClearStaleSessions(string profileDir)
        {
            string sessionsDir = Path.Combine(profileDir, "Default", "Sessions");
            if (!Directory.Exists(sessionsDir)) return;
            try
            {
                foreach (string file in Directory.GetFiles(sessionsDir))
                {
                    try { File.Delete(file); } catch { }
                }
            }
            catch { }
        }

        private static void LaunchDesktopWindow(string hostExe, string profileDir, string url)
        {
            Directory.CreateDirectory(profileDir);
            if (!IsProfileLocked(profileDir))
            {
                ClearStaleSessions(profileDir);
            }

            ProcessStartInfo appInfo = new ProcessStartInfo();
            appInfo.FileName = hostExe;
            appInfo.Arguments = BuildAppArgs(profileDir, url);
            appInfo.UseShellExecute = false;

            Stopwatch runTimer = Stopwatch.StartNew();
            using (Process appProc = Process.Start(appInfo))
            {
                if (appProc == null)
                {
                    RunFallbackControlWindow(url);
                    return;
                }
                appProc.WaitForExit();
            }

            // Если Edge уже держал профиль (например, оставшийся фоновый процесс),
            // новый процесс передаёт URL существующему и сразу выходит.
            // Не выключаем backend, пока профиль остаётся занят окном Edge.
            if (runTimer.ElapsedMilliseconds < 3000)
            {
                Stopwatch grace = Stopwatch.StartNew();
                while (!IsProfileLocked(profileDir) && grace.ElapsedMilliseconds < 1200)
                {
                    Thread.Sleep(150);
                }
            }

            while (IsProfileLocked(profileDir))
            {
                Thread.Sleep(400);
            }
        }

        private static void RunFallbackControlWindow(string url)
        {
            try
            {
                Process.Start(new ProcessStartInfo(url) { UseShellExecute = true });
            }
            catch { }

            Form form = new Form();
            form.Text = "PC Tidy";
            form.Width = 360;
            form.Height = 150;
            form.FormBorderStyle = FormBorderStyle.FixedDialog;
            form.MaximizeBox = false;
            form.StartPosition = FormStartPosition.CenterScreen;
            form.BackColor = Color.FromArgb(15, 23, 42);
            form.ForeColor = Color.FromArgb(241, 245, 249);

            Label label = new Label();
            label.Text = "PC Tidy запущен: " + url + "\nЗакройте это окно, чтобы остановить сервер.";
            label.AutoSize = false;
            label.Left = 16;
            label.Top = 18;
            label.Width = 315;
            label.Height = 46;

            Button btn = new Button();
            btn.Text = "Остановить сервер и выйти";
            btn.Left = 16;
            btn.Top = 70;
            btn.Width = 310;
            btn.Height = 32;
            btn.FlatStyle = FlatStyle.Flat;
            btn.BackColor = Color.FromArgb(56, 189, 248);
            btn.ForeColor = Color.FromArgb(15, 23, 42);
            btn.Click += delegate(object sender, EventArgs e) { form.Close(); };

            form.Controls.Add(label);
            form.Controls.Add(btn);
            Application.Run(form);
        }

        private static void ShutdownBackend(Process pyProc)
        {
            if (pyProc == null) return;
            try
            {
                if (!pyProc.HasExited)
                {
                    try
                    {
                        pyProc.StandardInput.Close();
                    }
                    catch { }

                    if (!pyProc.WaitForExit(2000))
                    {
                        try
                        {
                            pyProc.Kill();
                        }
                        catch { }
                    }
                }
            }
            catch { }
            finally
            {
                try { pyProc.Dispose(); } catch { }
            }
        }
    }
}
