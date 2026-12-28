using System;
using System.Collections.Generic;

namespace WinToolsInstaller
{
    public static class Localization
    {
        private static readonly Dictionary<string, Dictionary<string, string>> Strings =
            new Dictionary<string, Dictionary<string, string>>(StringComparer.OrdinalIgnoreCase)
            {
                {
                    "en", new Dictionary<string, string>
                    {
                        { "window_title", "WinTools 4-in-1 Setup" },
                        { "header_title", "WinTools 4-in-1 Suite" },
                        { "header_subtitle", "Choose the tools, scope, and destination folder to install." },
                        { "source_offline", "Source: Offline Bundle" },
                        { "source_hybrid", "Source: GitHub Online + Offline Fallback" },
                        { "source_online", "Source: GitHub Online" },
                        { "section_apps", "SELECT APPLICATIONS" },
                        { "select_all", "Select all" },
                        { "select_none", "Deselect all" },
                        { "badge_installed", "Installed" },
                        { "badge_cli", "CLI" },
                        { "badge_gui_cli", "GUI + CLI" },
                        { "app_rust_cmd_desc", "Fast Rust replacement for cmd.exe with themes, history, and suggestions." },
                        { "app_rust_ps_desc", "Fast Rust shell with PowerShell syntax and instant command startup." },
                        { "app_fastlaunch_desc", "Instant Start Menu / desktop app launcher and startup benchmarker." },
                        { "app_pc_tidy_desc", "Local disk analyzer, duplicate finder, and safe file organizer (uses Python 3.10+)." },
                        { "section_scope", "INSTALL SCOPE & LOCATION" },
                        { "scope_user_title", "Current user only" },
                        { "scope_user_desc", "No administrator rights needed. Installs to LocalAppData." },
                        { "scope_machine_title", "All users (system-wide)" },
                        { "scope_machine_desc", "Installs to Program Files. Requires Administrator (UAC)." },
                        { "lbl_install_dir", "Install folder:" },
                        { "btn_browse", "Browse..." },
                        { "browse_desc", "Select the installation folder for WinTools 4-in-1 Suite" },
                        { "section_options", "INTEGRATION OPTIONS" },
                        { "opt_path", "Add CLI tools to PATH (rust-cmd, rust-ps, fastlaunch, pc-tidy)" },
                        { "opt_startmenu", "Create Start Menu shortcuts" },
                        { "opt_admin_shortcuts", "Include Administrator shortcuts for rust-cmd & rust-ps" },
                        { "opt_desktop", "Create Desktop shortcuts" },
                        { "btn_install", "Install" },
                        { "btn_install_uac", "Install (Admin)" },
                        { "btn_uninstall", "Uninstall" },
                        { "btn_uninstall_uac", "Uninstall (Admin)" },
                        { "btn_close", "Close" },
                        { "btn_finish", "Finish" },
                        { "btn_open_folder", "Open install folder" },
                        { "btn_launch_pctidy", "Launch PC-Tidy" },
                        { "btn_back", "Back" },
                        { "summary_selected", "{0} of 4 apps selected" },
                        { "summary_none", "Select at least one application to install." },
                        { "err_no_apps", "Please select at least one application to install." },
                        { "err_bad_dir", "Please specify a valid installation folder." },
                        { "progress_title_install", "Installing WinTools 4-in-1 Suite..." },
                        { "progress_title_uninstall", "Uninstalling WinTools 4-in-1 Suite..." },
                        { "progress_done_install", "Installation completed successfully!" },
                        { "progress_done_uninstall", "Uninstall completed successfully!" },
                        { "progress_failed", "Operation failed" },
                        { "stage_prepare", "Preparing installation folder..." },
                        { "stage_extract", "Extracting {0}..." },
                        { "stage_download", "Downloading {0}..." },
                        { "stage_verify", "Verifying {0}..." },
                        { "stage_shortcuts", "Creating Windows shortcuts..." },
                        { "stage_path", "Updating PATH environment variable..." },
                        { "stage_register", "Registering uninstaller in Windows Apps..." },
                        { "stage_done", "All tasks completed." },
                        { "stage_un_shortcuts", "Removing shortcuts..." },
                        { "stage_un_path", "Cleaning PATH environment variable..." },
                        { "stage_un_files", "Removing installed files..." },
                        { "stage_un_reg", "Removing registry entry..." },
                        { "confirm_uninstall_title", "Confirm Uninstall" },
                        { "confirm_uninstall_msg", "Remove WinTools 4-in-1 Suite from:\n{0}\n\nShortcuts, PATH entries, and installed binaries will be removed." },
                        { "uac_cancelled", "Administrator elevation was cancelled by the user." },
                        { "note_restart_shell", "Tip: Open a new terminal window to use the newly added PATH commands." },
                        { "existing_detected", "Existing installation detected in this folder. Installing will update selected apps." },
                        { "lbl_status_ready", "Ready" },
                        { "lbl_log", "Activity log:" }
                    }
                },
                {
                    "cz", new Dictionary<string, string>
                    {
                        { "window_title", "WinTools 4v1 Instalátor" },
                        { "header_title", "WinTools 4v1 Balík" },
                        { "header_subtitle", "Vyber aplikace, rozsah instalace a cílovou složku." },
                        { "source_offline", "Zdroj: Offline balík" },
                        { "source_hybrid", "Zdroj: GitHub online + offline záloha" },
                        { "source_online", "Zdroj: GitHub online" },
                        { "section_apps", "VÝBĚR APLIKACÍ" },
                        { "select_all", "Vybrat vše" },
                        { "select_none", "Zrušit výběr" },
                        { "badge_installed", "Nainstalováno" },
                        { "badge_cli", "CLI" },
                        { "badge_gui_cli", "GUI + CLI" },
                        { "app_rust_cmd_desc", "Rychlá Rust náhrada za cmd.exe s motivy, historií a našeptáváním." },
                        { "app_rust_ps_desc", "Rychlý Rust shell se syntaxí PowerShellu a okamžitým startem." },
                        { "app_fastlaunch_desc", "Okamžitý spouštěč aplikací ze Start Menu a benchmark jejich startu." },
                        { "app_pc_tidy_desc", "Lokální analyzátor disku, hledač duplicit a třídič souborů (vyžaduje Python 3.10+)." },
                        { "section_scope", "ROZSAH A UMÍSTĚNÍ INSTALACE" },
                        { "scope_user_title", "Jen pro aktuálního uživatele" },
                        { "scope_user_desc", "Bez práv správce. Instaluje se do LocalAppData." },
                        { "scope_machine_title", "Pro všechny uživatele (celý systém)" },
                        { "scope_machine_desc", "Instaluje se do Program Files. Vyžaduje správce (UAC)." },
                        { "lbl_install_dir", "Cílová složka:" },
                        { "btn_browse", "Procházet..." },
                        { "browse_desc", "Vyber cílovou složku pro WinTools 4v1 Balík" },
                        { "section_options", "INTEGRACE DO WINDOWS" },
                        { "opt_path", "Přidat CLI nástroje do PATH (rust-cmd, rust-ps, fastlaunch, pc-tidy)" },
                        { "opt_startmenu", "Vytvořit zástupce v nabídce Start" },
                        { "opt_admin_shortcuts", "Přidat zástupce [Admin] pro rust-cmd a rust-ps" },
                        { "opt_desktop", "Vytvořit zástupce na ploše" },
                        { "btn_install", "Nainstalovat" },
                        { "btn_install_uac", "Nainstalovat (Správce)" },
                        { "btn_uninstall", "Odinstalovat" },
                        { "btn_uninstall_uac", "Odinstalovat (Správce)" },
                        { "btn_close", "Zavřít" },
                        { "btn_finish", "Dokončit" },
                        { "btn_open_folder", "Otevřít složku" },
                        { "btn_launch_pctidy", "Spustit PC-Tidy" },
                        { "btn_back", "Zpět" },
                        { "summary_selected", "Vybráno {0} ze 4 aplikací" },
                        { "summary_none", "Vyber alespoň jednu aplikaci k instalaci." },
                        { "err_no_apps", "Vyber prosím alespoň jednu aplikaci k instalaci." },
                        { "err_bad_dir", "Zadej prosím platnou cílovou složku." },
                        { "progress_title_install", "Instaluji WinTools 4v1 Balík..." },
                        { "progress_title_uninstall", "Odinstalovávám WinTools 4v1 Balík..." },
                        { "progress_done_install", "Instalace úspěšně dokončena!" },
                        { "progress_done_uninstall", "Odinstalace úspěšně dokončena!" },
                        { "progress_failed", "Operace selhala" },
                        { "stage_prepare", "Příprava cílové složky..." },
                        { "stage_extract", "Rozbaluji {0}..." },
                        { "stage_download", "Stahuji {0}..." },
                        { "stage_verify", "Ověřuji {0}..." },
                        { "stage_shortcuts", "Vytvářím zástupce ve Windows..." },
                        { "stage_path", "Aktualizuji proměnnou PATH..." },
                        { "stage_register", "Registruji odinstalátor v Nastavení Windows..." },
                        { "stage_done", "Vše hotovo." },
                        { "stage_un_shortcuts", "Odstraňuji zástupce..." },
                        { "stage_un_path", "Čistím proměnnou PATH..." },
                        { "stage_un_files", "Mažu nainstalované soubory..." },
                        { "stage_un_reg", "Odstraňuji záznam z registru..." },
                        { "confirm_uninstall_title", "Potvrdit odinstalaci" },
                        { "confirm_uninstall_msg", "Odstranit WinTools 4v1 Balík ze složky:\n{0}\n\nZástupci, záznamy v PATH a nainstalované soubory budou odstraněny." },
                        { "uac_cancelled", "Spuštění s právy správce bylo zrušeno." },
                        { "note_restart_shell", "Tip: Pro použití nově přidaných příkazů v PATH otevři nové okno terminálu." },
                        { "existing_detected", "V této složce už je balík nainstalován. Instalace aktualizuje vybrané aplikace." },
                        { "lbl_status_ready", "Připraveno" },
                        { "lbl_log", "Průběh instalace:" }
                    }
                },
                {
                    "ru", new Dictionary<string, string>
                    {
                        { "window_title", "Установщик WinTools 4-в-1" },
                        { "header_title", "Набор WinTools 4-в-1" },
                        { "header_subtitle", "Выберите приложения, режим установки и целевую папку." },
                        { "source_offline", "Источник: офлайн-пакет" },
                        { "source_hybrid", "Источник: GitHub онлайн + офлайн-резерв" },
                        { "source_online", "Источник: GitHub онлайн" },
                        { "section_apps", "ВЫБОР ПРИЛОЖЕНИЙ" },
                        { "select_all", "Выбрать все" },
                        { "select_none", "Снять выбор" },
                        { "badge_installed", "Установлено" },
                        { "badge_cli", "CLI" },
                        { "badge_gui_cli", "GUI + CLI" },
                        { "app_rust_cmd_desc", "Быстрая замена cmd.exe на Rust с темами, историей и подсказками." },
                        { "app_rust_ps_desc", "Быстрая оболочка на Rust с синтаксисом PowerShell и мгновенным запуском." },
                        { "app_fastlaunch_desc", "Мгновенный запуск приложений из меню «Пуск» и замер времени старта." },
                        { "app_pc_tidy_desc", "Локальный анализатор диска, поиск дубликатов и сортировка файлов (нужен Python 3.10+)." },
                        { "section_scope", "РЕЖИМ И ПАПКА УСТАНОВКИ" },
                        { "scope_user_title", "Только для текущего пользователя" },
                        { "scope_user_desc", "Без прав администратора. Установка в LocalAppData." },
                        { "scope_machine_title", "Для всех пользователей (вся система)" },
                        { "scope_machine_desc", "Установка в Program Files. Требуются права администратора (UAC)." },
                        { "lbl_install_dir", "Папка установки:" },
                        { "btn_browse", "Обзор..." },
                        { "browse_desc", "Выберите папку установки для WinTools 4-в-1" },
                        { "section_options", "ИНТЕГРАЦИЯ С WINDOWS" },
                        { "opt_path", "Добавить CLI-утилиты в PATH (rust-cmd, rust-ps, fastlaunch, pc-tidy)" },
                        { "opt_startmenu", "Создать ярлыки в меню «Пуск»" },
                        { "opt_admin_shortcuts", "Добавить ярлыки [Admin] для rust-cmd и rust-ps" },
                        { "opt_desktop", "Создать ярлыки на рабочем столе" },
                        { "btn_install", "Установить" },
                        { "btn_install_uac", "Установить (Админ)" },
                        { "btn_uninstall", "Удалить" },
                        { "btn_uninstall_uac", "Удалить (Админ)" },
                        { "btn_close", "Закрыть" },
                        { "btn_finish", "Готово" },
                        { "btn_open_folder", "Открыть папку" },
                        { "btn_launch_pctidy", "Запустить PC-Tidy" },
                        { "btn_back", "Назад" },
                        { "summary_selected", "Выбрано {0} из 4 приложений" },
                        { "summary_none", "Выберите хотя бы одно приложение для установки." },
                        { "err_no_apps", "Пожалуйста, выберите хотя бы одно приложение." },
                        { "err_bad_dir", "Укажите корректную папку установки." },
                        { "progress_title_install", "Установка WinTools 4-в-1..." },
                        { "progress_title_uninstall", "Удаление WinTools 4-в-1..." },
                        { "progress_done_install", "Установка успешно завершена!" },
                        { "progress_done_uninstall", "Удаление успешно завершено!" },
                        { "progress_failed", "Ошибка выполнения" },
                        { "stage_prepare", "Подготовка папки установки..." },
                        { "stage_extract", "Распаковка {0}..." },
                        { "stage_download", "Загрузка {0}..." },
                        { "stage_verify", "Проверка {0}..." },
                        { "stage_shortcuts", "Создание ярлыков Windows..." },
                        { "stage_path", "Обновление переменной PATH..." },
                        { "stage_register", "Регистрация деинсталлятора в приложениях Windows..." },
                        { "stage_done", "Все задачи выполнены." },
                        { "stage_un_shortcuts", "Удаление ярлыков..." },
                        { "stage_un_path", "Очистка переменной PATH..." },
                        { "stage_un_files", "Удаление установленных файлов..." },
                        { "stage_un_reg", "Удаление записи из реестра..." },
                        { "confirm_uninstall_title", "Подтверждение удаления" },
                        { "confirm_uninstall_msg", "Удалить набор WinTools 4-в-1 из папки:\n{0}\n\nБудут удалены ярлыки, записи в PATH и установленные файлы." },
                        { "uac_cancelled", "Запрос прав администратора отменён пользователем." },
                        { "note_restart_shell", "Совет: откройте новое окно терминала, чтобы заработали новые команды из PATH." },
                        { "existing_detected", "В этой папке уже найдена установка. Выбранные приложения будут обновлены." },
                        { "lbl_status_ready", "Готово" },
                        { "lbl_log", "Журнал действий:" }
                    }
                }
            };

        public static string NormalizeLanguage(string lang)
        {
            if (string.IsNullOrWhiteSpace(lang)) return "en";
            string s = lang.Trim().ToLowerInvariant();
            if (s == "cs" || s == "cz" || s == "czech") return "cz";
            if (s == "ru" || s == "russian") return "ru";
            return "en";
        }

        public static string T(string lang, string key, params object[] args)
        {
            string norm = NormalizeLanguage(lang);
            Dictionary<string, string> dict;
            if (!Strings.TryGetValue(norm, out dict))
            {
                dict = Strings["en"];
            }
            string val;
            if (!dict.TryGetValue(key, out val))
            {
                if (!Strings["en"].TryGetValue(key, out val))
                {
                    val = key;
                }
            }
            if (args != null && args.Length > 0)
            {
                return string.Format(val, args);
            }
            return val;
        }
    }
}
