using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.IO;
using System.Threading;
using System.Windows.Forms;

namespace WinToolsInstaller
{
    public sealed class MainForm : Form
    {
        // Palette — modern dark slate matching PC-Tidy aesthetic
        private static readonly Color BgWindow = Color.FromArgb(15, 23, 42);
        private static readonly Color BgHeader = Color.FromArgb(19, 28, 49);
        private static readonly Color BgCard = Color.FromArgb(30, 41, 59);
        private static readonly Color BgCardHover = Color.FromArgb(37, 50, 71);
        private static readonly Color BgInput = Color.FromArgb(15, 23, 42);
        private static readonly Color BorderSubtle = Color.FromArgb(51, 65, 85);
        private static readonly Color AccentBlue = Color.FromArgb(56, 189, 248);
        private static readonly Color AccentGreen = Color.FromArgb(52, 211, 153);
        private static readonly Color AccentDanger = Color.FromArgb(248, 113, 113);
        private static readonly Color TextPrimary = Color.FromArgb(248, 250, 252);
        private static readonly Color TextMuted = Color.FromArgb(148, 163, 184);

        private readonly InstallerEngine _engine;
        private readonly CliOptions _cli;
        private string _lang;
        private InstallScope _scope;
        private bool _userEditedDir;
        private bool _isBusy;
        private bool _lastInstallIncludedPcTidy;
        private string _lastInstallDir;

        // Header controls
        private PictureBox _pbLogo;
        private Label _lblHeaderTitle;
        private Label _lblHeaderSubtitle;
        private Label _lblSourceBadge;
        private readonly Dictionary<string, Button> _langButtons = new Dictionary<string, Button>();

        // Config view
        private Panel _pnlConfig;
        private Label _lblSectionApps;
        private LinkLabel _lnkToggleAll;
        private readonly Dictionary<string, AppCard> _appCards = new Dictionary<string, AppCard>();

        private Label _lblSectionScope;
        private ScopeCard _cardUser;
        private ScopeCard _cardMachine;
        private Label _lblDir;
        private TextBox _txtDir;
        private Button _btnBrowse;
        private Label _lblExistingHint;

        private Label _lblSectionOptions;
        private CheckBox _chkPath;
        private CheckBox _chkStartMenu;
        private CheckBox _chkAdminShortcuts;
        private CheckBox _chkDesktop;

        // Progress / Done view
        private Panel _pnlProgress;
        private Label _lblProgressTitle;
        private Label _lblProgressStage;
        private ModernProgressBar _progressBar;
        private Label _lblLogTitle;
        private TextBox _txtLog;
        private Label _lblFinishNote;
        private Button _btnOpenFolder;
        private Button _btnLaunchPcTidy;

        // Footer bar
        private Panel _pnlFooter;
        private Label _lblSummary;
        private Button _btnUninstall;
        private Button _btnBack;
        private Button _btnClose;
        private Button _btnPrimary;

        public MainForm(InstallerEngine engine, CliOptions cli)
        {
            _engine = engine;
            _cli = cli ?? new CliOptions();
            _lang = Localization.NormalizeLanguage(_cli.Language ?? "en");
            _scope = string.Equals(_cli.Scope, "machine", StringComparison.OrdinalIgnoreCase)
                ? InstallScope.AllUsers
                : InstallScope.CurrentUser;

            Text = Localization.T(_lang, "window_title");
            ClientSize = new Size(780, 740);
            FormBorderStyle = FormBorderStyle.FixedSingle;
            MaximizeBox = false;
            StartPosition = FormStartPosition.CenterScreen;
            BackColor = BgWindow;
            ForeColor = TextPrimary;
            Font = new Font("Segoe UI", 9.5f, FontStyle.Regular);
            DoubleBuffered = true;

            Icon appIcon = InstallerEngine.LoadEmbeddedIcon("installer.ico", 32, 32);
            if (appIcon != null) Icon = appIcon;

            BuildUi();
            ApplyCliDefaults();
            ApplyLanguage();
            RefreshInstalledBadges();
            UpdateActionButtons();

            Shown += OnFormShown;
        }

        private void BuildUi()
        {
            // === HEADER ===
            Panel header = new Panel
            {
                Dock = DockStyle.Top,
                Height = 92,
                BackColor = BgHeader
            };
            header.Paint += (s, e) =>
            {
                using (Pen p = new Pen(BorderSubtle, 1))
                {
                    e.Graphics.DrawLine(p, 0, header.Height - 1, header.Width, header.Height - 1);
                }
            };

            _pbLogo = new PictureBox
            {
                Location = new Point(22, 20),
                Size = new Size(50, 50),
                SizeMode = PictureBoxSizeMode.Zoom,
                BackColor = Color.Transparent
            };
            Icon bigIcon = InstallerEngine.LoadEmbeddedIcon("installer.ico", 64, 64);
            if (bigIcon != null) _pbLogo.Image = bigIcon.ToBitmap();

            _lblHeaderTitle = new Label
            {
                Location = new Point(84, 16),
                Size = new Size(440, 28),
                Font = new Font("Segoe UI", 15f, FontStyle.Bold),
                ForeColor = TextPrimary,
                BackColor = Color.Transparent
            };

            _lblHeaderSubtitle = new Label
            {
                Location = new Point(86, 45),
                Size = new Size(460, 20),
                Font = new Font("Segoe UI", 9f, FontStyle.Regular),
                ForeColor = TextMuted,
                BackColor = Color.Transparent
            };

            _lblSourceBadge = new Label
            {
                Location = new Point(86, 66),
                AutoSize = true,
                Font = new Font("Segoe UI", 8f, FontStyle.Bold),
                ForeColor = AccentBlue,
                BackColor = Color.Transparent
            };

            // Language switcher (EN | CZ | RU)
            int langX = 610;
            string[] langs = { "en", "cz", "ru" };
            string[] labels = { "EN", "CZ", "RU" };
            for (int i = 0; i < langs.Length; i++)
            {
                string code = langs[i];
                Button b = new Button
                {
                    Text = labels[i],
                    Location = new Point(langX + i * 48, 28),
                    Size = new Size(44, 28),
                    FlatStyle = FlatStyle.Flat,
                    Font = new Font("Segoe UI", 8.5f, FontStyle.Bold),
                    Cursor = Cursors.Hand,
                    TabStop = false
                };
                b.FlatAppearance.BorderSize = 1;
                b.Click += (s, e) =>
                {
                    if (_isBusy) return;
                    _lang = code;
                    ApplyLanguage();
                    UpdateActionButtons();
                };
                _langButtons[code] = b;
                header.Controls.Add(b);
            }

            header.Controls.Add(_pbLogo);
            header.Controls.Add(_lblHeaderTitle);
            header.Controls.Add(_lblHeaderSubtitle);
            header.Controls.Add(_lblSourceBadge);

            // === FOOTER ===
            _pnlFooter = new Panel
            {
                Dock = DockStyle.Bottom,
                Height = 68,
                BackColor = BgHeader
            };
            _pnlFooter.Paint += (s, e) =>
            {
                using (Pen p = new Pen(BorderSubtle, 1))
                {
                    e.Graphics.DrawLine(p, 0, 0, _pnlFooter.Width, 0);
                }
            };

            _lblSummary = new Label
            {
                Location = new Point(24, 24),
                Size = new Size(340, 22),
                Font = new Font("Segoe UI", 9f, FontStyle.Regular),
                ForeColor = TextMuted
            };

            _btnUninstall = CreateButton(365, 16, 128, 36, BgCard, AccentDanger, BorderSubtle);
            _btnUninstall.Visible = false;
            _btnUninstall.Click += OnUninstallClick;

            _btnBack = CreateButton(490, 16, 92, 36, BgCard, TextPrimary, BorderSubtle);
            _btnBack.Visible = false;
            _btnBack.Click += (s, e) => ShowConfigView();

            _btnClose = CreateButton(502, 16, 96, 36, BgCard, TextPrimary, BorderSubtle);
            _btnClose.Click += (s, e) => Close();

            _btnPrimary = CreateButton(608, 16, 148, 36, AccentBlue, Color.FromArgb(15, 23, 42), AccentBlue);
            _btnPrimary.Font = new Font("Segoe UI", 9.5f, FontStyle.Bold);
            _btnPrimary.Click += OnPrimaryClick;

            _pnlFooter.Controls.Add(_lblSummary);
            _pnlFooter.Controls.Add(_btnUninstall);
            _pnlFooter.Controls.Add(_btnBack);
            _pnlFooter.Controls.Add(_btnClose);
            _pnlFooter.Controls.Add(_btnPrimary);

            // === CONFIG PANEL ===
            _pnlConfig = new Panel
            {
                Location = new Point(0, 92),
                Size = new Size(780, 580),
                BackColor = BgWindow
            };

            // Section 1: Apps
            _lblSectionApps = new Label
            {
                Location = new Point(24, 14),
                Size = new Size(400, 18),
                Font = new Font("Segoe UI", 8.5f, FontStyle.Bold),
                ForeColor = TextMuted
            };

            _lnkToggleAll = new LinkLabel
            {
                Location = new Point(620, 14),
                Size = new Size(136, 18),
                TextAlign = ContentAlignment.MiddleRight,
                LinkColor = AccentBlue,
                ActiveLinkColor = TextPrimary,
                Font = new Font("Segoe UI", 8.5f, FontStyle.Regular),
                LinkBehavior = LinkBehavior.HoverUnderline
            };
            _lnkToggleAll.Click += OnToggleAllClick;

            int cardW = 358;
            int cardH = 98;
            int gapX = 16;
            int gapY = 12;
            int startX = 24;
            int startY = 38;

            for (int i = 0; i < _engine.Apps.Count; i++)
            {
                AppDescriptor app = _engine.Apps[i];
                int col = i % 2;
                int row = i / 2;
                AppCard card = new AppCard(app)
                {
                    Location = new Point(startX + col * (cardW + gapX), startY + row * (cardH + gapY)),
                    Size = new Size(cardW, cardH),
                    Selected = true
                };
                card.SelectionChanged += (s, e) => UpdateActionButtons();
                _appCards[app.Id] = card;
                _pnlConfig.Controls.Add(card);
            }

            // Section 2: Scope & Location
            _lblSectionScope = new Label
            {
                Location = new Point(24, 260),
                Size = new Size(500, 18),
                Font = new Font("Segoe UI", 8.5f, FontStyle.Bold),
                ForeColor = TextMuted
            };

            _cardUser = new ScopeCard
            {
                Location = new Point(24, 284),
                Size = new Size(358, 66),
                Selected = (_scope == InstallScope.CurrentUser),
                AccentColor = AccentBlue
            };
            _cardUser.Click += (s, e) => SetScope(InstallScope.CurrentUser);

            _cardMachine = new ScopeCard
            {
                Location = new Point(398, 284),
                Size = new Size(358, 66),
                Selected = (_scope == InstallScope.AllUsers),
                AccentColor = Color.FromArgb(245, 158, 11)
            };
            _cardMachine.Click += (s, e) => SetScope(InstallScope.AllUsers);

            _lblDir = new Label
            {
                Location = new Point(24, 364),
                Size = new Size(120, 24),
                TextAlign = ContentAlignment.MiddleLeft,
                ForeColor = TextMuted,
                Font = new Font("Segoe UI", 9f, FontStyle.Regular)
            };

            _txtDir = new TextBox
            {
                Location = new Point(146, 362),
                Size = new Size(504, 26),
                BackColor = BgInput,
                ForeColor = TextPrimary,
                BorderStyle = BorderStyle.FixedSingle,
                Font = new Font("Consolas", 9.5f, FontStyle.Regular),
                Text = InstallerEngine.GetDefaultInstallDir(_scope)
            };
            _txtDir.TextChanged += (s, e) =>
            {
                if (_txtDir.Focused) _userEditedDir = true;
                RefreshInstalledBadges();
                UpdateActionButtons();
            };

            _btnBrowse = CreateButton(658, 360, 98, 28, BgCard, TextPrimary, BorderSubtle);
            _btnBrowse.Font = new Font("Segoe UI", 8.5f, FontStyle.Regular);
            _btnBrowse.Click += OnBrowseClick;

            _lblExistingHint = new Label
            {
                Location = new Point(146, 392),
                Size = new Size(610, 18),
                Font = new Font("Segoe UI", 8.2f, FontStyle.Italic),
                ForeColor = AccentGreen,
                Visible = false
            };

            // Section 3: Options
            _lblSectionOptions = new Label
            {
                Location = new Point(24, 422),
                Size = new Size(500, 18),
                Font = new Font("Segoe UI", 8.5f, FontStyle.Bold),
                ForeColor = TextMuted
            };

            Panel optBox = new Panel
            {
                Location = new Point(24, 446),
                Size = new Size(732, 114),
                BackColor = BgCard
            };
            optBox.Paint += (s, e) =>
            {
                using (Pen p = new Pen(BorderSubtle, 1))
                {
                    e.Graphics.DrawRectangle(p, 0, 0, optBox.Width - 1, optBox.Height - 1);
                }
            };

            _chkPath = CreateCheckBox(16, 12, 700, true);
            _chkStartMenu = CreateCheckBox(16, 38, 700, true);
            _chkAdminShortcuts = CreateCheckBox(36, 62, 680, true);
            _chkDesktop = CreateCheckBox(16, 86, 700, false);

            _chkStartMenu.CheckedChanged += (s, e) =>
            {
                _chkAdminShortcuts.Enabled = _chkStartMenu.Checked;
            };

            optBox.Controls.Add(_chkPath);
            optBox.Controls.Add(_chkStartMenu);
            optBox.Controls.Add(_chkAdminShortcuts);
            optBox.Controls.Add(_chkDesktop);

            _pnlConfig.Controls.Add(_lblSectionApps);
            _pnlConfig.Controls.Add(_lnkToggleAll);
            _pnlConfig.Controls.Add(_lblSectionScope);
            _pnlConfig.Controls.Add(_cardUser);
            _pnlConfig.Controls.Add(_cardMachine);
            _pnlConfig.Controls.Add(_lblDir);
            _pnlConfig.Controls.Add(_txtDir);
            _pnlConfig.Controls.Add(_btnBrowse);
            _pnlConfig.Controls.Add(_lblExistingHint);
            _pnlConfig.Controls.Add(_lblSectionOptions);
            _pnlConfig.Controls.Add(optBox);

            // === PROGRESS PANEL ===
            _pnlProgress = new Panel
            {
                Location = new Point(0, 92),
                Size = new Size(780, 580),
                BackColor = BgWindow,
                Visible = false
            };

            _lblProgressTitle = new Label
            {
                Location = new Point(28, 26),
                Size = new Size(724, 30),
                Font = new Font("Segoe UI", 13.5f, FontStyle.Bold),
                ForeColor = TextPrimary
            };

            _lblProgressStage = new Label
            {
                Location = new Point(28, 60),
                Size = new Size(724, 22),
                Font = new Font("Segoe UI", 9.5f, FontStyle.Regular),
                ForeColor = AccentBlue
            };

            _progressBar = new ModernProgressBar
            {
                Location = new Point(28, 92),
                Size = new Size(724, 16)
            };

            _lblLogTitle = new Label
            {
                Location = new Point(28, 124),
                Size = new Size(400, 18),
                Font = new Font("Segoe UI", 8.5f, FontStyle.Bold),
                ForeColor = TextMuted
            };

            _txtLog = new TextBox
            {
                Location = new Point(28, 148),
                Size = new Size(724, 310),
                Multiline = true,
                ReadOnly = true,
                ScrollBars = ScrollBars.Vertical,
                BackColor = Color.FromArgb(11, 17, 32),
                ForeColor = Color.FromArgb(203, 213, 225),
                BorderStyle = BorderStyle.FixedSingle,
                Font = new Font("Consolas", 9f, FontStyle.Regular)
            };

            _lblFinishNote = new Label
            {
                Location = new Point(28, 472),
                Size = new Size(724, 24),
                Font = new Font("Segoe UI", 9f, FontStyle.Regular),
                ForeColor = AccentGreen,
                Visible = false
            };

            _btnOpenFolder = CreateButton(28, 508, 190, 36, BgCard, TextPrimary, BorderSubtle);
            _btnOpenFolder.Visible = false;
            _btnOpenFolder.Click += (s, e) =>
            {
                if (!string.IsNullOrEmpty(_lastInstallDir) && Directory.Exists(_lastInstallDir))
                {
                    Process.Start(new ProcessStartInfo("explorer.exe", "\"" + _lastInstallDir + "\"") { UseShellExecute = true });
                }
            };

            _btnLaunchPcTidy = CreateButton(230, 508, 190, 36, AccentGreen, Color.FromArgb(15, 23, 42), AccentGreen);
            _btnLaunchPcTidy.Font = new Font("Segoe UI", 9.5f, FontStyle.Bold);
            _btnLaunchPcTidy.Visible = false;
            _btnLaunchPcTidy.Click += (s, e) =>
            {
                string exe = Path.Combine(_lastInstallDir ?? "", "pc-tidy", "PC-Tidy.exe");
                if (File.Exists(exe))
                {
                    Process.Start(new ProcessStartInfo(exe) { UseShellExecute = true });
                }
            };

            _pnlProgress.Controls.Add(_lblProgressTitle);
            _pnlProgress.Controls.Add(_lblProgressStage);
            _pnlProgress.Controls.Add(_progressBar);
            _pnlProgress.Controls.Add(_lblLogTitle);
            _pnlProgress.Controls.Add(_txtLog);
            _pnlProgress.Controls.Add(_lblFinishNote);
            _pnlProgress.Controls.Add(_btnOpenFolder);
            _pnlProgress.Controls.Add(_btnLaunchPcTidy);

            Controls.Add(_pnlProgress);
            Controls.Add(_pnlConfig);
            Controls.Add(_pnlFooter);
            Controls.Add(header);
        }

        private void ApplyCliDefaults()
        {
            if (!string.IsNullOrWhiteSpace(_cli.InstallDir))
            {
                _txtDir.Text = _cli.InstallDir;
                _userEditedDir = true;
            }
            if (!string.IsNullOrWhiteSpace(_cli.AppsCsv))
            {
                HashSet<string> wanted = new HashSet<string>(
                    _cli.AppsCsv.Split(new char[] { ',' }, StringSplitOptions.RemoveEmptyEntries),
                    StringComparer.OrdinalIgnoreCase);
                foreach (KeyValuePair<string, AppCard> kv in _appCards)
                {
                    kv.Value.Selected = wanted.Contains(kv.Key);
                }
            }
            if (_cli.NoPath) _chkPath.Checked = false;
            if (_cli.NoStartMenu) _chkStartMenu.Checked = false;
            if (_cli.Desktop) _chkDesktop.Checked = true;
            if (_cli.NoAdminShortcuts) _chkAdminShortcuts.Checked = false;
        }

        private void OnFormShown(object sender, EventArgs e)
        {
            if (_cli.AutoStart)
            {
                if (_cli.Uninstall)
                {
                    RunUninstallAsync();
                }
                else
                {
                    RunInstallAsync();
                }
            }
            else if (_cli.Uninstall)
            {
                OnUninstallClick(this, EventArgs.Empty);
            }
        }

        private void ApplyLanguage()
        {
            Text = Localization.T(_lang, "window_title");
            _lblHeaderTitle.Text = Localization.T(_lang, "header_title") + "  v" + _engine.SuiteVersion;
            _lblHeaderSubtitle.Text = Localization.T(_lang, "header_subtitle");

            SourceMode effectiveMode = GetEffectiveSourceMode();
            string srcKey = effectiveMode == SourceMode.Online
                ? "source_online"
                : (effectiveMode == SourceMode.Hybrid ? "source_hybrid" : "source_offline");
            _lblSourceBadge.Text = Localization.T(_lang, srcKey);

            foreach (KeyValuePair<string, Button> kv in _langButtons)
            {
                bool active = string.Equals(kv.Key, _lang, StringComparison.OrdinalIgnoreCase);
                kv.Value.BackColor = active ? AccentBlue : BgCard;
                kv.Value.ForeColor = active ? Color.FromArgb(15, 23, 42) : TextMuted;
                kv.Value.FlatAppearance.BorderColor = active ? AccentBlue : BorderSubtle;
            }

            _lblSectionApps.Text = Localization.T(_lang, "section_apps");
            _lblSectionScope.Text = Localization.T(_lang, "section_scope");
            _lblDir.Text = Localization.T(_lang, "lbl_install_dir");
            _btnBrowse.Text = Localization.T(_lang, "btn_browse");
            _lblExistingHint.Text = Localization.T(_lang, "existing_detected");
            _lblSectionOptions.Text = Localization.T(_lang, "section_options");

            _cardUser.TitleText = Localization.T(_lang, "scope_user_title");
            _cardUser.DescText = Localization.T(_lang, "scope_user_desc");
            _cardMachine.TitleText = Localization.T(_lang, "scope_machine_title");
            _cardMachine.DescText = Localization.T(_lang, "scope_machine_desc");

            _chkPath.Text = Localization.T(_lang, "opt_path");
            _chkStartMenu.Text = Localization.T(_lang, "opt_startmenu");
            _chkAdminShortcuts.Text = Localization.T(_lang, "opt_admin_shortcuts");
            _chkDesktop.Text = Localization.T(_lang, "opt_desktop");

            _lblLogTitle.Text = Localization.T(_lang, "lbl_log");
            _btnOpenFolder.Text = Localization.T(_lang, "btn_open_folder");
            _btnLaunchPcTidy.Text = Localization.T(_lang, "btn_launch_pctidy");
            _btnBack.Text = Localization.T(_lang, "btn_back");
            _btnClose.Text = Localization.T(_lang, "btn_close");

            foreach (KeyValuePair<string, AppCard> kv in _appCards)
            {
                string descKey = "app_" + kv.Key.Replace('-', '_') + "_desc";
                kv.Value.DescriptionText = Localization.T(_lang, descKey);
                kv.Value.TypeBadgeText = kv.Value.Descriptor.IsGuiApp
                    ? Localization.T(_lang, "badge_gui_cli")
                    : Localization.T(_lang, "badge_cli");
                kv.Value.InstalledBadgeText = Localization.T(_lang, "badge_installed");
                kv.Value.Invalidate();
            }

            _cardUser.Invalidate();
            _cardMachine.Invalidate();
        }

        private SourceMode GetEffectiveSourceMode()
        {
            if (!string.IsNullOrWhiteSpace(_cli.SourceMode))
                return InstallerEngine.ParseSourceMode(_cli.SourceMode);
            return _engine.DefaultSourceMode;
        }

        private void SetScope(InstallScope newScope)
        {
            if (_scope == newScope) return;
            _scope = newScope;
            _cardUser.Selected = (_scope == InstallScope.CurrentUser);
            _cardMachine.Selected = (_scope == InstallScope.AllUsers);
            if (!_userEditedDir)
            {
                _txtDir.Text = InstallerEngine.GetDefaultInstallDir(_scope);
            }
            RefreshInstalledBadges();
            UpdateActionButtons();
        }

        private void RefreshInstalledBadges()
        {
            HashSet<string> installed = _engine.DetectInstalledApps(_txtDir.Text);
            foreach (KeyValuePair<string, AppCard> kv in _appCards)
            {
                kv.Value.IsInstalled = installed.Contains(kv.Key);
            }
            bool anyInstalled = installed.Count > 0 || _engine.ReadReceipt(_txtDir.Text) != null;
            _lblExistingHint.Visible = anyInstalled;
            _btnUninstall.Visible = anyInstalled && _pnlConfig.Visible;
        }

        private List<string> GetSelectedAppIds()
        {
            List<string> list = new List<string>();
            foreach (AppDescriptor app in _engine.Apps)
            {
                AppCard card;
                if (_appCards.TryGetValue(app.Id, out card) && card.Selected)
                {
                    list.Add(app.Id);
                }
            }
            return list;
        }

        private void UpdateActionButtons()
        {
            if (_pnlProgress.Visible) return;

            List<string> selected = GetSelectedAppIds();
            bool allSelected = selected.Count == _engine.Apps.Count;
            _lnkToggleAll.Text = Localization.T(_lang, allSelected ? "select_none" : "select_all");

            if (selected.Count == 0)
            {
                _lblSummary.Text = Localization.T(_lang, "summary_none");
                _lblSummary.ForeColor = AccentDanger;
                _btnPrimary.Enabled = false;
            }
            else
            {
                _lblSummary.Text = Localization.T(_lang, "summary_selected", selected.Count);
                _lblSummary.ForeColor = TextMuted;
                _btnPrimary.Enabled = true;
            }

            bool needsUac = (_scope == InstallScope.AllUsers) && !InstallerEngine.IsAdministrator();
            _btnPrimary.Text = Localization.T(_lang, needsUac ? "btn_install_uac" : "btn_install");
            _btnUninstall.Text = Localization.T(_lang, needsUac ? "btn_uninstall_uac" : "btn_uninstall");
        }

        private void OnToggleAllClick(object sender, EventArgs e)
        {
            List<string> selected = GetSelectedAppIds();
            bool target = selected.Count < _engine.Apps.Count;
            foreach (AppCard card in _appCards.Values)
            {
                card.Selected = target;
            }
            UpdateActionButtons();
        }

        private void OnBrowseClick(object sender, EventArgs e)
        {
            using (FolderBrowserDialog dlg = new FolderBrowserDialog())
            {
                dlg.Description = Localization.T(_lang, "browse_desc");
                dlg.ShowNewFolderButton = true;
                if (Directory.Exists(_txtDir.Text))
                {
                    dlg.SelectedPath = _txtDir.Text;
                }
                if (dlg.ShowDialog(this) == DialogResult.OK)
                {
                    _userEditedDir = true;
                    _txtDir.Text = dlg.SelectedPath;
                }
            }
        }

        private void OnPrimaryClick(object sender, EventArgs e)
        {
            if (_isBusy) return;

            if (_pnlProgress.Visible)
            {
                Close();
                return;
            }

            List<string> selected = GetSelectedAppIds();
            if (selected.Count == 0)
            {
                MessageBox.Show(this, Localization.T(_lang, "err_no_apps"), Text, MessageBoxButtons.OK, MessageBoxIcon.Warning);
                return;
            }
            if (string.IsNullOrWhiteSpace(_txtDir.Text))
            {
                MessageBox.Show(this, Localization.T(_lang, "err_bad_dir"), Text, MessageBoxButtons.OK, MessageBoxIcon.Warning);
                return;
            }

            if (_scope == InstallScope.AllUsers && !InstallerEngine.IsAdministrator())
            {
                if (RelaunchElevated(false))
                {
                    Close();
                }
                return;
            }

            RunInstallAsync();
        }

        private void OnUninstallClick(object sender, EventArgs e)
        {
            if (_isBusy) return;

            string dir = _txtDir.Text.Trim();
            DialogResult res = MessageBox.Show(
                this,
                Localization.T(_lang, "confirm_uninstall_msg", dir),
                Localization.T(_lang, "confirm_uninstall_title"),
                MessageBoxButtons.YesNo,
                MessageBoxIcon.Warning);

            if (res != DialogResult.Yes) return;

            InstalledReceipt receipt = _engine.ReadReceipt(dir);
            InstallScope effectiveScope = _scope;
            if (receipt != null && string.Equals(receipt.Scope, "machine", StringComparison.OrdinalIgnoreCase))
            {
                effectiveScope = InstallScope.AllUsers;
            }

            if (effectiveScope == InstallScope.AllUsers && !InstallerEngine.IsAdministrator())
            {
                if (RelaunchElevated(true))
                {
                    Close();
                }
                return;
            }

            RunUninstallAsync();
        }

        private bool RelaunchElevated(bool uninstall)
        {
            List<string> args = new List<string>();
            args.Add("--auto");
            if (uninstall) args.Add("--uninstall");
            args.Add("--scope");
            args.Add(_scope == InstallScope.AllUsers ? "machine" : "user");
            args.Add("--dir");
            args.Add("\"" + _txtDir.Text.Trim() + "\"");
            args.Add("--lang");
            args.Add(_lang);

            if (!uninstall)
            {
                args.Add("--apps");
                args.Add(string.Join(",", GetSelectedAppIds().ToArray()));
                if (!_chkPath.Checked) args.Add("--no-path");
                if (!_chkStartMenu.Checked) args.Add("--no-startmenu");
                if (_chkDesktop.Checked) args.Add("--desktop");
                if (!_chkAdminShortcuts.Checked) args.Add("--no-admin-shortcuts");
            }
            if (!string.IsNullOrWhiteSpace(_cli.SourceMode))
            {
                args.Add("--source");
                args.Add(_cli.SourceMode);
            }
            if (!string.IsNullOrWhiteSpace(_cli.SourcesFile))
            {
                args.Add("--sources");
                args.Add("\"" + _cli.SourcesFile + "\"");
            }

            try
            {
                ProcessStartInfo psi = new ProcessStartInfo();
                psi.FileName = Process.GetCurrentProcess().MainModule.FileName;
                psi.Arguments = string.Join(" ", args.ToArray());
                psi.Verb = "runas";
                psi.UseShellExecute = true;
                Process.Start(psi);
                return true;
            }
            catch (System.ComponentModel.Win32Exception)
            {
                MessageBox.Show(this, Localization.T(_lang, "uac_cancelled"), Text, MessageBoxButtons.OK, MessageBoxIcon.Information);
                return false;
            }
        }

        private void ShowConfigView()
        {
            _pnlProgress.Visible = false;
            _pnlConfig.Visible = true;
            _btnBack.Visible = false;
            _btnClose.Visible = true;
            _btnOpenFolder.Visible = false;
            _btnLaunchPcTidy.Visible = false;
            _lblFinishNote.Visible = false;
            RefreshInstalledBadges();
            UpdateActionButtons();
        }

        private void ShowProgressView(string title)
        {
            _pnlConfig.Visible = false;
            _pnlProgress.Visible = true;
            _btnUninstall.Visible = false;
            _btnBack.Visible = false;
            _btnOpenFolder.Visible = false;
            _btnLaunchPcTidy.Visible = false;
            _lblFinishNote.Visible = false;
            _btnClose.Visible = false;
            _btnPrimary.Enabled = false;
            _btnPrimary.Text = Localization.T(_lang, "btn_finish");
            _lblSummary.Text = "";

            _lblProgressTitle.Text = title;
            _lblProgressTitle.ForeColor = TextPrimary;
            _lblProgressStage.Text = "";
            _progressBar.Value = 0;
            _txtLog.Clear();
        }

        private void RunInstallAsync()
        {
            _isBusy = true;
            InstallOptions opts = new InstallOptions
            {
                Scope = _scope,
                InstallDir = _txtDir.Text.Trim(),
                SelectedApps = GetSelectedAppIds(),
                AddToPath = _chkPath.Checked,
                CreateStartMenuShortcuts = _chkStartMenu.Checked,
                CreateAdminShortcuts = _chkStartMenu.Checked && _chkAdminShortcuts.Checked,
                CreateDesktopShortcuts = _chkDesktop.Checked,
                SourceMode = GetEffectiveSourceMode(),
                Language = _lang
            };

            _lastInstallDir = opts.InstallDir;
            _lastInstallIncludedPcTidy = opts.SelectedApps.Contains("pc-tidy");

            ShowProgressView(Localization.T(_lang, "progress_title_install"));

            ThreadPool.QueueUserWorkItem(_ =>
            {
                try
                {
                    _engine.Install(
                        opts,
                        _cli.SkipRegistry,
                        p => UiInvoke(() =>
                        {
                            _progressBar.Value = p.Percent;
                            _lblProgressStage.Text = p.Stage;
                        }),
                        msg => UiInvoke(() => AppendLog(msg)));

                    UiInvoke(() =>
                    {
                        _isBusy = false;
                        _progressBar.Value = 100;
                        _lblProgressTitle.Text = Localization.T(_lang, "progress_done_install");
                        _lblProgressTitle.ForeColor = AccentGreen;
                        _lblFinishNote.Text = Localization.T(_lang, "note_restart_shell");
                        _lblFinishNote.Visible = opts.AddToPath;
                        _btnOpenFolder.Visible = true;
                        _btnLaunchPcTidy.Visible = _lastInstallIncludedPcTidy;
                        _btnBack.Visible = true;
                        _btnPrimary.Enabled = true;
                        _btnPrimary.Text = Localization.T(_lang, "btn_finish");
                    });
                }
                catch (Exception ex)
                {
                    UiInvoke(() =>
                    {
                        _isBusy = false;
                        _lblProgressTitle.Text = Localization.T(_lang, "progress_failed");
                        _lblProgressTitle.ForeColor = AccentDanger;
                        AppendLog("ERROR: " + ex.Message);
                        _btnBack.Visible = true;
                        _btnPrimary.Enabled = true;
                        _btnPrimary.Text = Localization.T(_lang, "btn_close");
                    });
                }
            });
        }

        private void RunUninstallAsync()
        {
            _isBusy = true;
            string targetDir = _txtDir.Text.Trim();
            InstallScope scope = _scope;
            string lang = _lang;

            ShowProgressView(Localization.T(_lang, "progress_title_uninstall"));

            ThreadPool.QueueUserWorkItem(_ =>
            {
                try
                {
                    _engine.Uninstall(
                        scope,
                        targetDir,
                        lang,
                        _cli.SkipRegistry,
                        true,
                        p => UiInvoke(() =>
                        {
                            _progressBar.Value = p.Percent;
                            _lblProgressStage.Text = p.Stage;
                        }),
                        msg => UiInvoke(() => AppendLog(msg)));

                    UiInvoke(() =>
                    {
                        _isBusy = false;
                        _progressBar.Value = 100;
                        _lblProgressTitle.Text = Localization.T(_lang, "progress_done_uninstall");
                        _lblProgressTitle.ForeColor = AccentGreen;
                        _btnBack.Visible = true;
                        _btnPrimary.Enabled = true;
                        _btnPrimary.Text = Localization.T(_lang, "btn_finish");
                    });
                }
                catch (Exception ex)
                {
                    UiInvoke(() =>
                    {
                        _isBusy = false;
                        _lblProgressTitle.Text = Localization.T(_lang, "progress_failed");
                        _lblProgressTitle.ForeColor = AccentDanger;
                        AppendLog("ERROR: " + ex.Message);
                        _btnBack.Visible = true;
                        _btnPrimary.Enabled = true;
                        _btnPrimary.Text = Localization.T(_lang, "btn_close");
                    });
                }
            });
        }

        private void AppendLog(string line)
        {
            string stamp = DateTime.Now.ToString("HH:mm:ss");
            _txtLog.AppendText("[" + stamp + "] " + line + Environment.NewLine);
        }

        private void UiInvoke(Action action)
        {
            if (IsDisposed) return;
            if (InvokeRequired)
            {
                try { BeginInvoke(action); } catch { }
            }
            else
            {
                action();
            }
        }

        private static Button CreateButton(int x, int y, int w, int h, Color bg, Color fg, Color border)
        {
            Button b = new Button
            {
                Location = new Point(x, y),
                Size = new Size(w, h),
                FlatStyle = FlatStyle.Flat,
                BackColor = bg,
                ForeColor = fg,
                Cursor = Cursors.Hand
            };
            b.FlatAppearance.BorderColor = border;
            b.FlatAppearance.BorderSize = 1;
            return b;
        }

        private static CheckBox CreateCheckBox(int x, int y, int w, bool isChecked)
        {
            return new CheckBox
            {
                Location = new Point(x, y),
                Size = new Size(w, 22),
                Checked = isChecked,
                ForeColor = TextPrimary,
                BackColor = Color.Transparent,
                Font = new Font("Segoe UI", 9f, FontStyle.Regular),
                Cursor = Cursors.Hand
            };
        }

        // === CUSTOM CONTROLS ===

        private sealed class AppCard : Control
        {
            private readonly AppDescriptor _app;
            private readonly Image _iconImg;
            private bool _selected;
            private bool _hovered;
            private bool _isInstalled;

            public AppDescriptor Descriptor { get { return _app; } }
            public string DescriptionText { get; set; }
            public string TypeBadgeText { get; set; }
            public string InstalledBadgeText { get; set; }

            public bool Selected
            {
                get { return _selected; }
                set
                {
                    if (_selected != value)
                    {
                        _selected = value;
                        Invalidate();
                    }
                }
            }

            public bool IsInstalled
            {
                get { return _isInstalled; }
                set
                {
                    if (_isInstalled != value)
                    {
                        _isInstalled = value;
                        Invalidate();
                    }
                }
            }

            public event EventHandler SelectionChanged;

            public AppCard(AppDescriptor app)
            {
                _app = app;
                DoubleBuffered = true;
                Cursor = Cursors.Hand;
                Icon ico = InstallerEngine.LoadEmbeddedIcon(app.IconResource, 32, 32);
                if (ico != null) _iconImg = ico.ToBitmap();
            }

            protected override void OnMouseEnter(EventArgs e)
            {
                _hovered = true;
                Invalidate();
                base.OnMouseEnter(e);
            }

            protected override void OnMouseLeave(EventArgs e)
            {
                _hovered = false;
                Invalidate();
                base.OnMouseLeave(e);
            }

            protected override void OnClick(EventArgs e)
            {
                _selected = !_selected;
                Invalidate();
                EventHandler h = SelectionChanged;
                if (h != null) h(this, EventArgs.Empty);
                base.OnClick(e);
            }

            protected override void OnPaint(PaintEventArgs e)
            {
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;

                Rectangle rect = new Rectangle(0, 0, Width - 1, Height - 1);
                Color fill = _hovered ? BgCardHover : BgCard;
                Color border = _selected ? _app.AccentColor : BorderSubtle;

                using (GraphicsPath path = RoundedRect(rect, 8))
                using (SolidBrush br = new SolidBrush(fill))
                using (Pen pen = new Pen(border, _selected ? 1.8f : 1f))
                {
                    g.FillPath(br, path);
                    g.DrawPath(pen, path);
                }

                // Checkbox indicator top-right
                Rectangle cb = new Rectangle(Width - 30, 12, 18, 18);
                using (GraphicsPath cbPath = RoundedRect(cb, 4))
                {
                    if (_selected)
                    {
                        using (SolidBrush br = new SolidBrush(_app.AccentColor))
                            g.FillPath(br, cbPath);
                        using (Pen ck = new Pen(Color.FromArgb(15, 23, 42), 2.2f))
                        {
                            g.DrawLine(ck, cb.X + 4, cb.Y + 9, cb.X + 8, cb.Y + 13);
                            g.DrawLine(ck, cb.X + 8, cb.Y + 13, cb.X + 14, cb.Y + 5);
                        }
                    }
                    else
                    {
                        using (Pen pen = new Pen(TextMuted, 1.4f))
                            g.DrawPath(pen, cbPath);
                    }
                }

                // Icon
                if (_iconImg != null)
                {
                    g.DrawImage(_iconImg, new Rectangle(14, 14, 34, 34));
                }
                else
                {
                    using (SolidBrush br = new SolidBrush(_app.AccentColor))
                        g.FillEllipse(br, 14, 14, 34, 34);
                }

                // Title & Version
                using (Font fTitle = new Font("Segoe UI", 10.5f, FontStyle.Bold))
                using (SolidBrush brTitle = new SolidBrush(TextPrimary))
                {
                    g.DrawString(_app.DisplayName, fTitle, brTitle, 58, 12);
                    SizeF titleSize = g.MeasureString(_app.DisplayName, fTitle);

                    using (Font fVer = new Font("Segoe UI", 8f, FontStyle.Regular))
                    using (SolidBrush brVer = new SolidBrush(TextMuted))
                    {
                        string meta = "v" + _app.Version + "  •  " + InstallerEngine.FormatBytes(_app.PayloadBytes);
                        g.DrawString(meta, fVer, brVer, 58 + titleSize.Width + 2, 15);
                    }
                }

                // Badges row
                int badgeX = 58;
                int badgeY = 34;
                if (!string.IsNullOrEmpty(TypeBadgeText))
                {
                    badgeX += DrawPill(g, badgeX, badgeY, TypeBadgeText, Color.FromArgb(45, 58, 82), TextMuted) + 6;
                }
                if (_isInstalled && !string.IsNullOrEmpty(InstalledBadgeText))
                {
                    DrawPill(g, badgeX, badgeY, InstalledBadgeText, Color.FromArgb(20, 66, 56), AccentGreen);
                }

                // Description
                using (Font fDesc = new Font("Segoe UI", 8.3f, FontStyle.Regular))
                using (SolidBrush brDesc = new SolidBrush(TextMuted))
                {
                    RectangleF descRect = new RectangleF(14, 56, Width - 28, 36);
                    g.DrawString(DescriptionText ?? "", fDesc, brDesc, descRect);
                }
            }
        }

        private sealed class ScopeCard : Control
        {
            private bool _selected;
            private bool _hovered;

            public string TitleText { get; set; }
            public string DescText { get; set; }
            public Color AccentColor { get; set; }

            public bool Selected
            {
                get { return _selected; }
                set
                {
                    if (_selected != value)
                    {
                        _selected = value;
                        Invalidate();
                    }
                }
            }

            public ScopeCard()
            {
                DoubleBuffered = true;
                Cursor = Cursors.Hand;
                AccentColor = AccentBlue;
            }

            protected override void OnMouseEnter(EventArgs e)
            {
                _hovered = true;
                Invalidate();
                base.OnMouseEnter(e);
            }

            protected override void OnMouseLeave(EventArgs e)
            {
                _hovered = false;
                Invalidate();
                base.OnMouseLeave(e);
            }

            protected override void OnPaint(PaintEventArgs e)
            {
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;

                Rectangle rect = new Rectangle(0, 0, Width - 1, Height - 1);
                using (GraphicsPath path = RoundedRect(rect, 8))
                using (SolidBrush br = new SolidBrush(_hovered ? BgCardHover : BgCard))
                using (Pen pen = new Pen(_selected ? AccentColor : BorderSubtle, _selected ? 1.8f : 1f))
                {
                    g.FillPath(br, path);
                    g.DrawPath(pen, path);
                }

                // Radio dot
                Rectangle outer = new Rectangle(14, 24, 18, 18);
                using (Pen pen = new Pen(_selected ? AccentColor : TextMuted, 1.8f))
                    g.DrawEllipse(pen, outer);
                if (_selected)
                {
                    using (SolidBrush br = new SolidBrush(AccentColor))
                        g.FillEllipse(br, outer.X + 4, outer.Y + 4, 10, 10);
                }

                using (Font fTitle = new Font("Segoe UI", 9.5f, FontStyle.Bold))
                using (SolidBrush brTitle = new SolidBrush(TextPrimary))
                {
                    g.DrawString(TitleText ?? "", fTitle, brTitle, 42, 12);
                }

                using (Font fDesc = new Font("Segoe UI", 8.2f, FontStyle.Regular))
                using (SolidBrush brDesc = new SolidBrush(TextMuted))
                {
                    RectangleF r = new RectangleF(42, 33, Width - 52, 28);
                    g.DrawString(DescText ?? "", fDesc, brDesc, r);
                }
            }
        }

        private sealed class ModernProgressBar : Control
        {
            private int _value;
            public int Value
            {
                get { return _value; }
                set
                {
                    int clamped = Math.Max(0, Math.Min(100, value));
                    if (_value != clamped)
                    {
                        _value = clamped;
                        Invalidate();
                    }
                }
            }

            public ModernProgressBar()
            {
                DoubleBuffered = true;
            }

            protected override void OnPaint(PaintEventArgs e)
            {
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.AntiAlias;

                Rectangle bg = new Rectangle(0, 0, Width - 1, Height - 1);
                using (GraphicsPath path = RoundedRect(bg, Height / 2))
                using (SolidBrush br = new SolidBrush(BgCard))
                {
                    g.FillPath(br, path);
                }

                if (_value > 0)
                {
                    int fillW = Math.Max(Height, (int)((Width - 1) * (_value / 100.0)));
                    Rectangle fg = new Rectangle(0, 0, fillW, Height - 1);
                    using (GraphicsPath path = RoundedRect(fg, Height / 2))
                    using (LinearGradientBrush br = new LinearGradientBrush(
                        fg, AccentBlue, AccentGreen, LinearGradientMode.Horizontal))
                    {
                        g.FillPath(br, path);
                    }
                }
            }
        }

        private static int DrawPill(Graphics g, int x, int y, string text, Color bg, Color fg)
        {
            using (Font f = new Font("Segoe UI", 7.4f, FontStyle.Bold))
            {
                SizeF sz = g.MeasureString(text, f);
                int w = (int)Math.Ceiling(sz.Width) + 10;
                int h = 17;
                Rectangle r = new Rectangle(x, y, w, h);
                using (GraphicsPath p = RoundedRect(r, 4))
                using (SolidBrush b = new SolidBrush(bg))
                using (SolidBrush t = new SolidBrush(fg))
                {
                    g.FillPath(b, p);
                    g.DrawString(text, f, t, x + 5, y + 1);
                }
                return w;
            }
        }

        private static GraphicsPath RoundedRect(Rectangle bounds, int radius)
        {
            int d = radius * 2;
            GraphicsPath path = new GraphicsPath();
            if (d <= 0)
            {
                path.AddRectangle(bounds);
                return path;
            }
            path.AddArc(bounds.X, bounds.Y, d, d, 180, 90);
            path.AddArc(bounds.Right - d, bounds.Y, d, d, 270, 90);
            path.AddArc(bounds.Right - d, bounds.Bottom - d, d, d, 0, 90);
            path.AddArc(bounds.X, bounds.Bottom - d, d, d, 90, 90);
            path.CloseFigure();
            return path;
        }
    }
}
