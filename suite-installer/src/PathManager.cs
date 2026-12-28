using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using Microsoft.Win32;

namespace WinToolsInstaller
{
    /// <summary>
    /// Safely adds/removes entries in User or Machine PATH while preserving REG_EXPAND_SZ
    /// and broadcasting WM_SETTINGCHANGE so new shells immediately see the update.
    /// </summary>
    public static class PathManager
    {
        private static readonly IntPtr HWND_BROADCAST = new IntPtr(0xFFFF);
        private const uint WM_SETTINGCHANGE = 0x001A;
        private const uint SMTO_ABORTIFHUNG = 0x0002;

        [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        private static extern IntPtr SendMessageTimeoutW(
            IntPtr hWnd,
            uint msg,
            UIntPtr wParam,
            string lParam,
            uint fuFlags,
            uint uTimeout,
            out UIntPtr lpdwResult);

        private static string NormalizeEntry(string entry)
        {
            if (string.IsNullOrWhiteSpace(entry)) return string.Empty;
            return entry.Trim().Trim('"').TrimEnd('\\', '/');
        }

        private static RegistryKey OpenEnvKey(InstallScope scope, bool writable)
        {
            if (scope == InstallScope.AllUsers)
            {
                return Registry.LocalMachine.OpenSubKey(
                    @"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
                    writable);
            }
            return Registry.CurrentUser.OpenSubKey(@"Environment", writable);
        }

        public static bool AddToPath(InstallScope scope, string directory)
        {
            string normTarget = NormalizeEntry(directory);
            if (string.IsNullOrEmpty(normTarget)) return false;

            using (RegistryKey key = OpenEnvKey(scope, true))
            {
                if (key == null) return false;

                object rawObj = key.GetValue("Path", "", RegistryValueOptions.DoNotExpandEnvironmentNames);
                string raw = rawObj as string ?? "";
                RegistryValueKind kind = RegistryValueKind.ExpandString;
                try
                {
                    if (key.GetValue("Path", null, RegistryValueOptions.DoNotExpandEnvironmentNames) != null)
                    {
                        kind = key.GetValueKind("Path");
                    }
                }
                catch { }

                List<string> parts = SplitPath(raw);
                foreach (string p in parts)
                {
                    if (string.Equals(NormalizeEntry(p), normTarget, StringComparison.OrdinalIgnoreCase))
                    {
                        return false; // Already present
                    }
                }

                parts.Add(normTarget);
                string updated = string.Join(";", parts.ToArray());
                key.SetValue("Path", updated, kind);
            }

            BroadcastEnvironmentChange();
            return true;
        }

        public static bool RemoveFromPath(InstallScope scope, string directory)
        {
            string normTarget = NormalizeEntry(directory);
            if (string.IsNullOrEmpty(normTarget)) return false;

            bool changed = false;
            using (RegistryKey key = OpenEnvKey(scope, true))
            {
                if (key == null) return false;

                object rawObj = key.GetValue("Path", null, RegistryValueOptions.DoNotExpandEnvironmentNames);
                if (rawObj == null) return false;

                string raw = rawObj as string ?? "";
                RegistryValueKind kind = RegistryValueKind.ExpandString;
                try { kind = key.GetValueKind("Path"); } catch { }

                List<string> parts = SplitPath(raw);
                List<string> kept = new List<string>(parts.Count);
                foreach (string p in parts)
                {
                    if (string.Equals(NormalizeEntry(p), normTarget, StringComparison.OrdinalIgnoreCase))
                    {
                        changed = true;
                    }
                    else
                    {
                        kept.Add(p);
                    }
                }

                if (changed)
                {
                    key.SetValue("Path", string.Join(";", kept.ToArray()), kind);
                }
            }

            if (changed)
            {
                BroadcastEnvironmentChange();
            }
            return changed;
        }

        private static List<string> SplitPath(string raw)
        {
            List<string> result = new List<string>();
            if (string.IsNullOrEmpty(raw)) return result;
            string[] split = raw.Split(new char[] { ';' }, StringSplitOptions.RemoveEmptyEntries);
            foreach (string s in split)
            {
                string trimmed = s.Trim();
                if (trimmed.Length > 0) result.Add(trimmed);
            }
            return result;
        }

        public static void BroadcastEnvironmentChange()
        {
            try
            {
                UIntPtr result;
                SendMessageTimeoutW(
                    HWND_BROADCAST,
                    WM_SETTINGCHANGE,
                    UIntPtr.Zero,
                    "Environment",
                    SMTO_ABORTIFHUNG,
                    3000,
                    out result);
            }
            catch { }
        }
    }
}
