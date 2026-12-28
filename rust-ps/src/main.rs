mod builtins;
mod editor;
mod parser;
mod suggest;
mod term;

use std::collections::HashSet;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::Instant;

use builtins::{is_builtin, run_builtin, BuiltinResult, ShellState};
use editor::ReadResult;
use parser::{
    expand_vars, looks_like_cmdlet, needs_real_powershell, parse_command, parse_env_assignment,
    split_chains, split_pipeline, ChainOp, ParsedCommand, Redirect,
};
use term::{
    format_duration, format_duration_colored, is_stdout_tty, paint, paint_bold, Theme, ThemeName,
    UiLang,
};

const MAX_HISTORY: usize = 500;

struct CliArgs {
    command: Option<String>,
    dir: Option<String>,
    lang: Option<String>,
    hold: bool,
}

fn parse_cli_args() -> CliArgs {
    let mut out = CliArgs {
        command: None,
        dir: None,
        lang: None,
        hold: false,
    };
    let args: Vec<String> = env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let low = args[i].to_ascii_lowercase();
        if (low == "-c" || low == "-command" || low == "--command") && i + 1 < args.len() {
            out.command = Some(args[i + 1..].join(" "));
            break;
        } else if (low == "--dir" || low == "-dir") && i + 1 < args.len() {
            out.dir = Some(args[i + 1].clone());
            i += 2;
        } else if (low == "--lang" || low == "-lang") && i + 1 < args.len() {
            out.lang = Some(args[i + 1].clone());
            i += 2;
        } else if low == "--hold" {
            out.hold = true;
            i += 1;
        } else {
            i += 1;
        }
    }
    out
}

fn main() {
    let startup_start = Instant::now();
    term::init_console();

    let cli = parse_cli_args();
    if let Some(ref dir) = cli.dir {
        let _ = env::set_current_dir(dir);
    }

    let is_admin = term::is_elevated();
    if is_admin {
        term::set_console_title("Rust PowerShell [ADMIN]");
    } else {
        term::set_console_title("Rust PowerShell");
    }

    let path_cache = Arc::new(RwLock::new(HashSet::<String>::new()));
    spawn_path_scanner(Arc::clone(&path_cache));

    let history = load_history();
    let theme = ThemeName::PowerShell.theme();
    let (lang, lang_auto) = UiLang::resolve(cli.lang.as_deref(), "RUST_PS_LANG");
    let interactive = term::is_interactive() && is_stdout_tty();

    let mut state = ShellState {
        theme,
        lang,
        lang_auto,
        history,
        path_cache,
        start_time: startup_start,
        cmd_count: 0,
        last_exit_code: 0,
        last_duration: None,
        is_admin,
        prev_dir: None,
    };

    if let Some(cmd_line) = cli.command {
        let code = run_line(&cmd_line, &mut state, interactive);
        if cli.hold && interactive {
            println!(
                "\n{}",
                match state.lang {
                    UiLang::En => "Press Enter to close window...",
                    UiLang::Cz => "Stiskni Enter pro zavreni okna...",
                    UiLang::Ru => "Нажмите Enter, чтобы закрыть окно...",
                }
            );
            let mut tmp = String::new();
            let _ = io::stdin().lock().read_line(&mut tmp);
        }
        std::process::exit(code);
    }

    let startup_elapsed = startup_start.elapsed();
    print_banner(&state.theme, startup_elapsed, interactive, state.is_admin, state.lang);

    loop {
        let (header, input_prompt) = if interactive {
            build_prompt(&state)
        } else {
            let cwd = env::current_dir()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|_| "?".to_string());
            let prefix = if state.is_admin { "PS [ADMIN] " } else { "PS " };
            (String::new(), format!("{}{}> ", prefix, cwd))
        };

        if !header.is_empty() {
            println!("{}", header);
        }

        let line = match editor::read_line(
            &input_prompt,
            &state.history,
            &state.path_cache,
            &state.theme,
            state.is_admin,
            state.lang,
        ) {
            ReadResult::Line(s) => s,
            ReadResult::Eof => break,
            ReadResult::Interrupted => {
                state.last_exit_code = 130;
                continue;
            }
            ReadResult::ClearScreen => {
                print!("\x1B[2J\x1B[1;1H");
                let _ = io::stdout().flush();
                continue;
            }
        };

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if state.history.last().map(|s| s.as_str()) != Some(trimmed) {
            state.history.push(trimmed.to_string());
            if state.history.len() > MAX_HISTORY {
                state.history.remove(0);
            }
            append_history(trimmed);
        }

        state.cmd_count += 1;
        let cmd_start = Instant::now();
        let exit_code = run_line(trimmed, &mut state, interactive);
        state.last_duration = Some(cmd_start.elapsed());

        if exit_code == EXIT_SENTINEL {
            std::process::exit(state.last_exit_code);
        }
    }
}

const EXIT_SENTINEL: i32 = i32::MIN;

fn run_line(trimmed: &str, state: &mut ShellState, interactive: bool) -> i32 {
    // 1) Native `$env:VAR = value`
    if let Some((key, val)) = parse_env_assignment(trimmed) {
        if val.is_empty() {
            env::remove_var(&key);
        } else {
            env::set_var(&key, &val);
        }
        state.last_exit_code = 0;
        return 0;
    }

    // 2) Native bare `$env:VAR`
    if trimmed.len() > 5
        && trimmed[..5].eq_ignore_ascii_case("$env:")
        && trimmed[5..]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        let key = &trimmed[5..];
        if let Ok(val) = env::var(key) {
            println!("{}", val);
        }
        state.last_exit_code = 0;
        return 0;
    }

    // 3) Complex PowerShell syntax / .ps1 scripts -> delegate cleanly to powershell.exe -NoProfile
    if needs_real_powershell(trimmed) {
        let code = run_powershell_fallback(trimmed);
        state.last_exit_code = code;
        return code;
    }

    let expanded = expand_vars(trimmed, state.last_exit_code);
    let chains = split_chains(&expanded);

    for (op, segment) in chains {
        let run = match op {
            ChainOp::Always => true,
            ChainOp::And => state.last_exit_code == 0,
            ChainOp::Or => state.last_exit_code != 0,
        };
        if !run {
            continue;
        }

        let stages = split_pipeline(&segment);
        if stages.is_empty() {
            continue;
        }

        // If any stage in a pipeline is an unknown Verb-Noun PowerShell cmdlet, run the whole segment in powershell.exe
        let any_ps_cmdlet = stages.iter().any(|st| {
            parse_command(st)
                .map(|c| !is_builtin(&c.program) && looks_like_cmdlet(&c.program))
                .unwrap_or(false)
        });
        if any_ps_cmdlet {
            state.last_exit_code = run_powershell_fallback(&segment);
            continue;
        }

        if stages.len() == 1 {
            let Some(cmd) = parse_command(&stages[0]) else {
                state.last_exit_code = 1;
                continue;
            };
            match execute_single(&cmd, &stages[0], state, interactive) {
                ExecOutcome::Code(c) => state.last_exit_code = c,
                ExecOutcome::Exit(c) => {
                    state.last_exit_code = c;
                    return EXIT_SENTINEL;
                }
            }
        } else {
            match execute_pipeline(&stages, state, interactive) {
                ExecOutcome::Code(c) => state.last_exit_code = c,
                ExecOutcome::Exit(c) => {
                    state.last_exit_code = c;
                    return EXIT_SENTINEL;
                }
            }
        }
    }

    state.last_exit_code
}

enum ExecOutcome {
    Code(i32),
    Exit(i32),
}

fn print_banner(
    theme: &Theme,
    startup: std::time::Duration,
    color: bool,
    is_admin: bool,
    lang: UiLang,
) {
    let sep = paint(&"-".repeat(62), theme.border, color);
    let mode_badge = if is_admin {
        format!(" {}", paint_bold("[ADMIN]", theme.err, color))
    } else {
        String::new()
    };
    let (theme_lbl, cmds_line, hint_line) = match lang {
        UiLang::En => (
            format!("theme: {}", theme.name.as_str()),
            "Commands: help | bench (vs powershell.exe) | admin | lang | theme | exit",
            "Hints: type a command or keyword (process, network, disk) | Tab/Arrows | Esc",
        ),
        UiLang::Cz => (
            format!("tema: {}", theme.name.as_str()),
            "Prikazy: help | bench (vs powershell.exe) | admin | lang | theme | exit",
            "Naseptavani: pis prikaz nebo ceske slovo (proces, sit, disk) | Tab/Sipky | Esc",
        ),
        UiLang::Ru => (
            format!("тема: {}", theme.name.as_str()),
            "Команды: help | bench (vs powershell.exe) | admin | lang | theme | exit",
            "Подсказки: команда или слово (процесс, сеть, диск) | Tab/Стрелки | Esc",
        ),
    };
    println!("{}", sep);
    println!(
        "  {} {}{}  |  {}  |  {} {}",
        paint_bold("RUST POWERSHELL", theme.accent, color),
        paint("v0.1.2", theme.secondary, color),
        mode_badge,
        paint(&theme_lbl, theme.muted, color),
        paint("start:", theme.muted, color),
        format_duration_colored(startup, theme, color)
    );
    println!("  {}", paint(cmds_line, theme.muted, color));
    println!("  {}", paint(hint_line, theme.muted, color));
    println!("{}\n", sep);
}

fn build_prompt(state: &ShellState) -> (String, String) {
    let theme = &state.theme;
    let user = env::var("USERNAME")
        .or_else(|_| env::var("USER"))
        .unwrap_or_else(|_| "user".to_string());
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let short_cwd = shorten_cwd(&cwd);

    let title_part = if state.is_admin {
        format!(
            "{} {}",
            paint_bold("PS", theme.accent, true),
            paint_bold("[ADMIN]", theme.err, true)
        )
    } else {
        paint_bold("PS", theme.accent, true)
    };

    let mut header = format!(
        "{} {} {} {} {} {}",
        paint("╭─", theme.border, true),
        title_part,
        paint("│", theme.border, true),
        paint(&user, theme.secondary, true),
        paint("│", theme.border, true),
        paint_bold(&short_cwd, theme.dir, true)
    );

    if let Some(branch) = detect_git_branch(&cwd) {
        header.push_str(&format!(
            " {} {}",
            paint("│", theme.border, true),
            paint(&format!("git:{}", branch), theme.ok, true)
        ));
    }

    if let Some(dur) = state.last_duration {
        header.push_str(&format!(
            " {} {}",
            paint("│", theme.border, true),
            paint(&format_duration(dur), duration_color(dur, theme), true)
        ));
    }

    let arrow = if state.last_exit_code == 0 {
        let prompt_col = if state.is_admin { theme.err } else { theme.ok };
        format!("{} ", paint_bold("╰─>", prompt_col, true))
    } else {
        format!(
            "{} {} ",
            paint("╰─", theme.err, true),
            paint_bold(&format!("[err {}] >", state.last_exit_code), theme.err, true)
        )
    };

    (header, arrow)
}

fn duration_color(d: std::time::Duration, theme: &Theme) -> (u8, u8, u8) {
    let ms = d.as_secs_f64() * 1_000.0;
    if ms < 10.0 {
        theme.ok
    } else if ms < 100.0 {
        theme.accent
    } else if ms < 1_000.0 {
        theme.warn
    } else {
        theme.err
    }
}

fn shorten_cwd(cwd: &Path) -> String {
    let full = cwd.display().to_string();
    if let Ok(home) = env::var("USERPROFILE") {
        if full.len() >= home.len() && full[..home.len()].eq_ignore_ascii_case(&home) {
            let rest = &full[home.len()..];
            if rest.is_empty() || rest.starts_with('\\') || rest.starts_with('/') {
                return format!("~{}", rest);
            }
        }
    }
    full
}

fn detect_git_branch(start: &Path) -> Option<String> {
    let mut cur = start;
    loop {
        let head_path = cur.join(".git").join("HEAD");
        if head_path.is_file() {
            let content = fs::read_to_string(head_path).ok()?;
            let trimmed = content.trim();
            if let Some(branch) = trimmed.strip_prefix("ref: refs/heads/") {
                return Some(branch.to_string());
            }
            if trimmed.len() >= 7 {
                return Some(trimmed[..7].to_string());
            }
            return None;
        }
        cur = cur.parent()?;
    }
}

fn spawn_path_scanner(cache: Arc<RwLock<HashSet<String>>>) {
    thread::spawn(move || {
        let mut found = HashSet::new();
        let exts: Vec<String> = env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD;.PS1".to_string())
            .split(';')
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_lowercase())
            .collect();

        if let Some(path_var) = env::var_os("PATH") {
            for dir in env::split_paths(&path_var) {
                let Ok(entries) = fs::read_dir(dir) else {
                    continue;
                };
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                    for ext in &exts {
                        if let Some(stem) = name.strip_suffix(ext.as_str()) {
                            found.insert(stem.to_string());
                            break;
                        }
                    }
                }
            }
        }

        if let Ok(mut w) = cache.write() {
            *w = found;
        }
    });
}

fn history_file_path() -> Option<PathBuf> {
    env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join(".rust_ps_history"))
}

fn load_history() -> Vec<String> {
    let Some(path) = history_file_path() else {
        return Vec::new();
    };
    let Ok(content) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut lines: Vec<String> = content
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    if lines.len() > MAX_HISTORY {
        let drop = lines.len() - MAX_HISTORY;
        lines.drain(0..drop);
    }
    lines
}

fn append_history(line: &str) {
    let Some(path) = history_file_path() else {
        return;
    };
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{}", line);
    }
}

fn open_stdout_redirect(redirect: &Redirect) -> io::Result<File> {
    match redirect {
        Redirect::Overwrite(path) => File::create(path),
        Redirect::Append(path) => OpenOptions::new().create(true).append(true).open(path),
    }
}

fn run_powershell_fallback(raw_cmd: &str) -> i32 {
    term::CHILD_RUNNING.store(true, Ordering::Relaxed);
    let result = Command::new("powershell.exe")
        .args(["-NoLogo", "-NoProfile", "-Command", raw_cmd])
        .status();
    term::CHILD_RUNNING.store(false, Ordering::Relaxed);
    match result {
        Ok(status) => status.code().unwrap_or(1),
        Err(e) => {
            eprintln!("Chyba pri spousteni powershell.exe: {}", e);
            1
        }
    }
}

fn execute_single(
    cmd: &ParsedCommand,
    raw_segment: &str,
    state: &mut ShellState,
    color_tty: bool,
) -> ExecOutcome {
    if is_builtin(&cmd.program) {
        let stdin_data = cmd
            .stdin_file
            .as_ref()
            .and_then(|p| fs::read_to_string(p).ok());
        let use_color = color_tty && cmd.stdout.is_none();
        return match run_builtin(cmd, state, stdin_data.as_deref(), use_color) {
            BuiltinResult::Exit(code) => ExecOutcome::Exit(code),
            BuiltinResult::Output { code, stdout } => {
                if !stdout.is_empty() {
                    if let Some(ref redir) = cmd.stdout {
                        if let Err(e) = open_stdout_redirect(redir)
                            .and_then(|mut f| f.write_all(stdout.as_bytes()))
                        {
                            eprintln!("Chyba zapisu: {}", e);
                            return ExecOutcome::Code(1);
                        }
                    } else {
                        print!("{}", stdout);
                        let _ = io::stdout().flush();
                    }
                }
                ExecOutcome::Code(code)
            }
        };
    }

    ExecOutcome::Code(run_external_single(cmd, raw_segment))
}

fn run_external_single(cmd: &ParsedCommand, raw_segment: &str) -> i32 {
    let mut process = Command::new(&cmd.program);
    process.args(&cmd.args);

    if let Some(ref in_path) = cmd.stdin_file {
        match File::open(in_path) {
            Ok(f) => {
                process.stdin(Stdio::from(f));
            }
            Err(e) => {
                eprintln!("Nelze otevrit vstupni soubor '{}': {}", in_path, e);
                return 1;
            }
        }
    }

    if let Some(ref out_redir) = cmd.stdout {
        match open_stdout_redirect(out_redir) {
            Ok(f) => {
                process.stdout(Stdio::from(f));
            }
            Err(e) => {
                eprintln!("Nelze otevrit vystupni soubor: {}", e);
                return 1;
            }
        }
    }

    term::CHILD_RUNNING.store(true, Ordering::Relaxed);
    let result = process.status();
    term::CHILD_RUNNING.store(false, Ordering::Relaxed);

    match result {
        Ok(status) => status.code().unwrap_or(1),
        Err(e) => {
            if e.kind() == io::ErrorKind::NotFound {
                // Fallback to powershell.exe for built-in PS aliases/cmdlets/functions
                return run_powershell_fallback(raw_segment);
            }
            eprintln!("Chyba pri spousteni '{}': {}", cmd.program, e);
            1
        }
    }
}

fn execute_pipeline(stages: &[String], state: &mut ShellState, color_tty: bool) -> ExecOutcome {
    let mut parsed_stages = Vec::with_capacity(stages.len());
    for s in stages {
        let Some(cmd) = parse_command(s) else {
            return ExecOutcome::Code(1);
        };
        parsed_stages.push(cmd);
    }

    let mut carry_bytes: Option<Vec<u8>> = None;
    let mut last_code = 0i32;

    for (idx, cmd) in parsed_stages.iter().enumerate() {
        let is_last = idx + 1 == parsed_stages.len();

        if is_builtin(&cmd.program) {
            let stdin_owned = if let Some(bytes) = carry_bytes.take() {
                Some(String::from_utf8_lossy(&bytes).into_owned())
            } else {
                cmd.stdin_file
                    .as_ref()
                    .and_then(|p| fs::read_to_string(p).ok())
            };
            let use_color = is_last && color_tty && cmd.stdout.is_none();
            match run_builtin(cmd, state, stdin_owned.as_deref(), use_color) {
                BuiltinResult::Exit(code) => return ExecOutcome::Exit(code),
                BuiltinResult::Output { code, stdout } => {
                    last_code = code;
                    if !is_last {
                        carry_bytes = Some(stdout.into_bytes());
                    } else if !stdout.is_empty() {
                        if let Some(ref redir) = cmd.stdout {
                            if let Err(e) = open_stdout_redirect(redir)
                                .and_then(|mut f| f.write_all(stdout.as_bytes()))
                            {
                                eprintln!("Chyba zapisu: {}", e);
                                return ExecOutcome::Code(1);
                            }
                        } else {
                            print!("{}", stdout);
                            let _ = io::stdout().flush();
                        }
                    }
                }
            }
        } else {
            let mut process = Command::new(&cmd.program);
            process.args(&cmd.args);

            let input_data = carry_bytes.take();
            if input_data.is_some() {
                process.stdin(Stdio::piped());
            } else if let Some(ref in_path) = cmd.stdin_file {
                match File::open(in_path) {
                    Ok(f) => {
                        process.stdin(Stdio::from(f));
                    }
                    Err(e) => {
                        eprintln!("Nelze otevrit vstupni soubor '{}': {}", in_path, e);
                        return ExecOutcome::Code(1);
                    }
                }
            }

            if !is_last {
                process.stdout(Stdio::piped());
            } else if let Some(ref out_redir) = cmd.stdout {
                match open_stdout_redirect(out_redir) {
                    Ok(f) => {
                        process.stdout(Stdio::from(f));
                    }
                    Err(e) => {
                        eprintln!("Nelze otevrit vystupni soubor: {}", e);
                        return ExecOutcome::Code(1);
                    }
                }
            }

            term::CHILD_RUNNING.store(true, Ordering::Relaxed);
            let mut child = match process.spawn() {
                Ok(c) => c,
                Err(e) => {
                    term::CHILD_RUNNING.store(false, Ordering::Relaxed);
                    eprintln!("Chyba pri spousteni '{}': {}", cmd.program, e);
                    return ExecOutcome::Code(1);
                }
            };

            if let Some(bytes) = input_data {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(&bytes);
                }
            }

            if !is_last {
                let mut buf = Vec::new();
                if let Some(mut out) = child.stdout.take() {
                    let _ = out.read_to_end(&mut buf);
                }
                carry_bytes = Some(buf);
            }

            if let Ok(status) = child.wait() {
                last_code = status.code().unwrap_or(1);
            }
            term::CHILD_RUNNING.store(false, Ordering::Relaxed);
        }
    }

    ExecOutcome::Code(last_code)
}
