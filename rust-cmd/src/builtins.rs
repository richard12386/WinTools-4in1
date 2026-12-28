use std::collections::{HashSet, VecDeque};
use std::env;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use crate::parser::ParsedCommand;
use crate::term::{
    bold, fg, format_duration, format_duration_colored, format_filetime_local, format_size,
    launch_elevated, paint, paint_bold, reset, save_lang_pref, Theme, ThemeName, UiLang,
};

pub const BUILTIN_NAMES: &[&str] = &[
    "cd", "chdir", "pwd", "dir", "ls", "echo", "echo.", "cls", "clear", "type", "cat", "mkdir",
    "md", "rmdir", "rd", "del", "erase", "rm", "copy", "cp", "move", "mv", "ren", "set", "whoami",
    "ver", "history", "help", "exit", "quit", "find", "fd", "grep", "findstr", "tree", "bench",
    "sys", "sysinfo", "theme", "lang", "admin", "elevate", "sudo",
];

pub fn is_builtin(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    BUILTIN_NAMES.contains(&lower.as_str())
}

pub struct ShellState {
    pub theme: Theme,
    pub lang: UiLang,
    pub lang_auto: bool,
    pub history: Vec<String>,
    pub path_cache: Arc<RwLock<HashSet<String>>>,
    pub start_time: Instant,
    pub cmd_count: usize,
    pub last_exit_code: i32,
    pub last_duration: Option<Duration>,
    pub is_admin: bool,
}

pub enum BuiltinResult {
    Output { code: i32, stdout: String },
    Exit(i32),
}

pub fn run_builtin(
    cmd: &ParsedCommand,
    state: &mut ShellState,
    stdin_data: Option<&str>,
    color: bool,
) -> BuiltinResult {
    let name = cmd.program.to_ascii_lowercase();
    let (code, stdout) = match name.as_str() {
        "exit" | "quit" => {
            let code = cmd
                .args
                .first()
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(0);
            return BuiltinResult::Exit(code);
        }
        "cd" | "chdir" => cmd_cd(&cmd.args, &state.theme, color),
        "pwd" => cmd_pwd(&state.theme, color),
        "dir" | "ls" => cmd_dir(&cmd.args, &state.theme, color),
        "echo" => {
            let out = if cmd.args.is_empty() {
                "\n".to_string()
            } else {
                format!("{}\n", cmd.args.join(" "))
            };
            (0, out)
        }
        "echo." => (0, "\n".to_string()),
        "cls" | "clear" => {
            print!("\x1B[2J\x1B[1;1H");
            let _ = io::Write::flush(&mut io::stdout());
            (0, String::new())
        }
        "type" | "cat" => cmd_type(&cmd.args, &state.theme, color),
        "mkdir" | "md" => cmd_mkdir(&cmd.args),
        "rmdir" | "rd" => cmd_rmdir(&cmd.args),
        "del" | "erase" | "rm" => cmd_del(&cmd.args),
        "copy" | "cp" => cmd_copy(&cmd.args, &state.theme, color),
        "move" | "mv" | "ren" => cmd_move(&cmd.args, &state.theme, color),
        "set" => cmd_set(&cmd.args, &state.theme, color),
        "whoami" => {
            let user = env::var("USERNAME")
                .or_else(|_| env::var("USER"))
                .unwrap_or_else(|_| "unknown".to_string());
            (0, format!("{}\n", user))
        }
        "ver" => (
            0,
            format!(
                "{} [{} 0.2.2 • {} • {} • pure Rust]\n",
                paint_bold("Rust CMD Shell", state.theme.accent, color),
                match state.lang {
                    UiLang::En => "version",
                    UiLang::Cz => "verze",
                    UiLang::Ru => "версия",
                },
                env::consts::ARCH,
                if state.is_admin { "ADMIN" } else { "Standard" }
            ),
        ),
        "history" => cmd_history(&state.history, &state.theme, color),
        "find" | "fd" => cmd_find(&cmd.args, &state.theme, color),
        "grep" | "findstr" => cmd_grep(&cmd.args, stdin_data, &state.theme, color),
        "tree" => cmd_tree(&cmd.args, &state.theme, color),
        "bench" => cmd_bench(&cmd.args, &state.theme, color),
        "sys" | "sysinfo" => cmd_sys(state, color),
        "theme" => cmd_theme(&cmd.args, state, color),
        "lang" => cmd_lang(&cmd.args, state, color),
        "admin" | "elevate" | "sudo" => cmd_admin(&cmd.args, state, color),
        "help" => (0, render_help(&state.theme, state.lang, color)),
        _ => (1, String::new()),
    };
    BuiltinResult::Output { code, stdout }
}

fn cmd_cd(args: &[String], theme: &Theme, color: bool) -> (i32, String) {
    let mut target_args = args;
    if target_args
        .first()
        .map(|s| s.eq_ignore_ascii_case("/d"))
        .unwrap_or(false)
    {
        target_args = &target_args[1..];
    }

    if target_args.is_empty() {
        return cmd_pwd(theme, color);
    }

    let target = target_args.join(" ");
    match env::set_current_dir(&target) {
        Ok(()) => (0, String::new()),
        Err(e) => {
            eprintln!("System nemuze najit uvedenou cestu '{}': {}", target, e);
            (1, String::new())
        }
    }
}

fn cmd_pwd(theme: &Theme, color: bool) -> (i32, String) {
    match env::current_dir() {
        Ok(p) => (
            0,
            format!("{}\n", paint(&p.display().to_string(), theme.accent, color)),
        ),
        Err(e) => {
            eprintln!("Nelze ziskat aktualni adresar: {}", e);
            (1, String::new())
        }
    }
}

fn classify_file(name: &str, theme: &Theme) -> (&'static str, (u8, u8, u8)) {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "exe" | "cmd" | "bat" | "ps1" | "msi" | "com" => ("EXE", theme.exe),
        "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "c" | "cpp" | "h" | "hpp" | "java" | "go"
        | "cs" | "html" | "css" | "sql" | "sh" | "lua" => ("SRC", theme.src),
        "md" | "txt" | "pdf" | "doc" | "docx" | "toml" | "json" | "yaml" | "yml" | "xml"
        | "csv" | "ini" | "cfg" | "log" => ("DOC", theme.doc),
        "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "bz2" => ("ARC", theme.arc),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico" => ("IMG", theme.img),
        _ => ("FILE", theme.text),
    }
}

fn cmd_dir(args: &[String], theme: &Theme, color: bool) -> (i32, String) {
    let start = Instant::now();
    let mut recursive = false;
    let mut target = ".";

    for arg in args {
        if arg.eq_ignore_ascii_case("/s") || arg == "-s" || arg == "-r" {
            recursive = true;
        } else {
            target = arg.as_str();
        }
    }

    let path = Path::new(target);

    if recursive {
        let stats = parallel_walk_stats(path, false);
        let elapsed = start.elapsed();
        let abs = fs::canonicalize(path)
            .map(|p| clean_win_path(&p.display().to_string()))
            .unwrap_or_else(|_| target.to_string());
        let mut out = String::new();
        out.push_str(&format!(
            "\n  {}  {}\n",
            paint_bold("Rekurzivni souhrn:", theme.accent, color),
            paint(&abs, theme.text, color)
        ));
        out.push_str(&format!(
            "  {} souboru  │  {} adresaru  │  {} celkem  │  {}\n\n",
            paint_bold(&stats.files.to_string(), theme.ok, color),
            paint_bold(&stats.dirs.to_string(), theme.dir, color),
            paint_bold(&format_size(stats.bytes), theme.warn, color),
            format_duration_colored(elapsed, theme, color)
        ));
        return (0, out);
    }

    let entries = match fs::read_dir(path) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("Nelze precist adresar '{}': {}", target, e);
            return (1, String::new());
        }
    };

    let mut dirs: Vec<(String, u64)> = Vec::new();
    let mut files: Vec<(String, u64, u64)> = Vec::new();
    let mut total_bytes: u64 = 0;

    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        match entry.metadata() {
            Ok(meta) if meta.is_dir() => {
                dirs.push((name, meta.last_write_time()));
            }
            Ok(meta) => {
                let sz = meta.len();
                total_bytes += sz;
                files.push((name, sz, meta.last_write_time()));
            }
            Err(_) => files.push((name, 0, 0)),
        }
    }

    dirs.sort_by_key(|(a, _)| a.to_ascii_lowercase());
    files.sort_by_key(|(a, _, _)| a.to_ascii_lowercase());

    let elapsed = start.elapsed();
    let abs = fs::canonicalize(path)
        .map(|p| clean_win_path(&p.display().to_string()))
        .unwrap_or_else(|_| target.to_string());

    let mut out = String::new();
    out.push_str(&format!(
        "\n  {} {}\n",
        paint_bold("▸", theme.accent, color),
        paint_bold(&abs, theme.text, color)
    ));
    out.push_str(&format!(
        "  {}\n",
        paint(&"─".repeat(66), theme.border, color)
    ));
    out.push_str(&format!(
        "  {}  {}  {}  {}\n",
        paint("TYP ", theme.muted, color),
        paint(&format!("{:>10}", "VELIKOST"), theme.muted, color),
        paint(&format!("{:<16}", "UPRAVENO"), theme.muted, color),
        paint("NAZEV", theme.muted, color)
    ));
    out.push_str(&format!(
        "  {}\n",
        paint(&"─".repeat(66), theme.border, color)
    ));

    for (name, mtime) in &dirs {
        let badge = paint_bold("DIR ", theme.dir, color);
        let size_col = paint(&format!("{:>10}", "-"), theme.muted, color);
        let time_col = paint(&format_filetime_local(*mtime), theme.muted, color);
        let name_col = paint_bold(&format!("{}\\", name), theme.dir, color);
        out.push_str(&format!("  {}  {}  {}  {}\n", badge, size_col, time_col, name_col));
    }

    for (name, size, mtime) in &files {
        let (kind, col) = classify_file(name, theme);
        let badge = paint(&format!("{:<4}", kind), col, color);
        let size_col = paint(&format!("{:>10}", format_size(*size)), theme.text, color);
        let time_col = paint(&format_filetime_local(*mtime), theme.muted, color);
        let name_col = paint(name, col, color);
        out.push_str(&format!("  {}  {}  {}  {}\n", badge, size_col, time_col, name_col));
    }

    out.push_str(&format!(
        "  {}\n",
        paint(&"─".repeat(66), theme.border, color)
    ));
    out.push_str(&format!(
        "  {} souboru ({})  │  {} adresaru  │  {}\n\n",
        paint_bold(&files.len().to_string(), theme.ok, color),
        paint(&format_size(total_bytes), theme.warn, color),
        paint_bold(&dirs.len().to_string(), theme.dir, color),
        format_duration_colored(elapsed, theme, color)
    ));

    (0, out)
}

fn cmd_type(args: &[String], theme: &Theme, color: bool) -> (i32, String) {
    let mut show_lines = false;
    let mut files = Vec::new();
    for arg in args {
        if arg == "-n" || arg == "--lines" {
            show_lines = true;
        } else {
            files.push(arg);
        }
    }

    if files.is_empty() {
        eprintln!("Pouziti: type [-n] <soubor>");
        return (1, String::new());
    }

    let mut out = String::new();
    let mut code = 0;
    for file in files {
        match fs::read_to_string(file) {
            Ok(content) => {
                if show_lines {
                    for (idx, line) in content.lines().enumerate() {
                        let num = paint(&format!("{:4} │ ", idx + 1), theme.muted, color);
                        out.push_str(&format!("{}{}\n", num, line));
                    }
                } else {
                    out.push_str(&content);
                    if !content.ends_with('\n') {
                        out.push('\n');
                    }
                }
            }
            Err(e) => {
                eprintln!("Nelze precist '{}': {}", file, e);
                code = 1;
            }
        }
    }
    (code, out)
}

fn cmd_mkdir(args: &[String]) -> (i32, String) {
    if args.is_empty() {
        eprintln!("Pouziti: mkdir <adresar>");
        return (1, String::new());
    }
    let mut code = 0;
    for dir in args {
        if let Err(e) = fs::create_dir_all(dir) {
            eprintln!("Nelze vytvorit adresar '{}': {}", dir, e);
            code = 1;
        }
    }
    (code, String::new())
}

fn cmd_rmdir(args: &[String]) -> (i32, String) {
    let mut recursive = false;
    let mut targets = Vec::new();
    for arg in args {
        if arg.eq_ignore_ascii_case("/s") || arg == "-r" {
            recursive = true;
        } else if !arg.eq_ignore_ascii_case("/q") {
            targets.push(arg);
        }
    }
    if targets.is_empty() {
        eprintln!("Pouziti: rmdir [/s] <adresar>");
        return (1, String::new());
    }
    let mut code = 0;
    for dir in targets {
        let res = if recursive {
            fs::remove_dir_all(dir)
        } else {
            fs::remove_dir(dir)
        };
        if let Err(e) = res {
            eprintln!("Nelze smazat adresar '{}': {}", dir, e);
            code = 1;
        }
    }
    (code, String::new())
}

fn cmd_del(args: &[String]) -> (i32, String) {
    if args.is_empty() {
        eprintln!("Pouziti: del <soubor>");
        return (1, String::new());
    }
    let mut code = 0;
    for file in args {
        if let Err(e) = fs::remove_file(file) {
            eprintln!("Nelze smazat soubor '{}': {}", file, e);
            code = 1;
        }
    }
    (code, String::new())
}

fn cmd_copy(args: &[String], theme: &Theme, color: bool) -> (i32, String) {
    if args.len() != 2 {
        eprintln!("Pouziti: copy <zdroj> <cil>");
        return (1, String::new());
    }
    let start = Instant::now();
    let src = Path::new(&args[0]);
    let mut dst = Path::new(&args[1]).to_path_buf();
    if dst.is_dir() {
        if let Some(name) = src.file_name() {
            dst.push(name);
        }
    }
    match fs::copy(src, &dst) {
        Ok(bytes) => (
            0,
            format!(
                "{} Zkopirovano {} za {}\n",
                paint("✓", theme.ok, color),
                format_size(bytes),
                format_duration_colored(start.elapsed(), theme, color)
            ),
        ),
        Err(e) => {
            eprintln!("Chyba pri kopirovani: {}", e);
            (1, String::new())
        }
    }
}

fn cmd_move(args: &[String], theme: &Theme, color: bool) -> (i32, String) {
    if args.len() != 2 {
        eprintln!("Pouziti: move <zdroj> <cil>");
        return (1, String::new());
    }
    let src = Path::new(&args[0]);
    let mut dst = Path::new(&args[1]).to_path_buf();
    if dst.is_dir() {
        if let Some(name) = src.file_name() {
            dst.push(name);
        }
    }
    match fs::rename(src, &dst) {
        Ok(()) => (0, format!("{} Presunuto.\n", paint("✓", theme.ok, color))),
        Err(e) => {
            eprintln!("Chyba pri presunu: {}", e);
            (1, String::new())
        }
    }
}

fn cmd_set(args: &[String], theme: &Theme, color: bool) -> (i32, String) {
    if args.is_empty() {
        let mut vars: Vec<(String, String)> = env::vars().collect();
        vars.sort_by_key(|(k, _)| k.to_ascii_lowercase());
        let mut out = String::new();
        for (k, v) in vars {
            out.push_str(&format!(
                "{}{}{}\n",
                paint(&k, theme.accent, color),
                paint("=", theme.muted, color),
                v
            ));
        }
        return (0, out);
    }

    let joined = args.join(" ");
    if let Some((key, val)) = joined.split_once('=') {
        if val.is_empty() {
            env::remove_var(key);
        } else {
            env::set_var(key, val);
        }
        (0, String::new())
    } else {
        match env::var(&joined) {
            Ok(val) => (
                0,
                format!(
                    "{}{}{}\n",
                    paint(&joined, theme.accent, color),
                    paint("=", theme.muted, color),
                    val
                ),
            ),
            Err(_) => {
                eprintln!("Promenna prostredi '{}' neni definovana.", joined);
                (1, String::new())
            }
        }
    }
}

fn cmd_history(history: &[String], theme: &Theme, color: bool) -> (i32, String) {
    let mut out = String::new();
    for (idx, item) in history.iter().enumerate() {
        out.push_str(&format!(
            "{}  {}\n",
            paint(&format!("{:4}", idx + 1), theme.muted, color),
            item
        ));
    }
    (0, out)
}

// --- Parallel directory walker ---

struct WalkQueue {
    dirs: VecDeque<PathBuf>,
    active: usize,
    done: bool,
}

#[derive(Default)]
struct WalkStats {
    files: u64,
    dirs: u64,
    bytes: u64,
}

fn worker_count() -> usize {
    thread::available_parallelism()
        .map(|n| n.get().clamp(2, 16))
        .unwrap_or(4)
}

fn should_skip_dir(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        ".git" | "node_modules" | "target" | "$recycle.bin" | "system volume information"
    )
}

fn parallel_walk<F>(root: &Path, skip_heavy: bool, on_file: F) -> WalkStats
where
    F: Fn(&Path, u64) + Sync,
{
    let queue = Mutex::new(WalkQueue {
        dirs: VecDeque::from([root.to_path_buf()]),
        active: 0,
        done: false,
    });
    let cvar = Condvar::new();
    let stats = Mutex::new(WalkStats::default());
    let num_threads = worker_count();

    thread::scope(|s| {
        for _ in 0..num_threads {
            s.spawn(|| {
                let mut local_files = 0u64;
                let mut local_dirs = 0u64;
                let mut local_bytes = 0u64;

                loop {
                    let dir = {
                        let mut q = queue.lock().unwrap();
                        loop {
                            if let Some(d) = q.dirs.pop_front() {
                                q.active += 1;
                                break Some(d);
                            }
                            if q.active == 0 {
                                q.done = true;
                                cvar.notify_all();
                                break None;
                            }
                            q = cvar.wait(q).unwrap();
                            if q.done {
                                break None;
                            }
                        }
                    };

                    let Some(dir) = dir else {
                        break;
                    };

                    let mut new_dirs = Vec::new();
                    if let Ok(entries) = fs::read_dir(&dir) {
                        for entry in entries.flatten() {
                            let path = entry.path();
                            let Ok(ft) = entry.file_type() else {
                                continue;
                            };
                            if ft.is_dir() {
                                if skip_heavy {
                                    let name = entry.file_name().to_string_lossy().to_string();
                                    if should_skip_dir(&name) {
                                        continue;
                                    }
                                }
                                local_dirs += 1;
                                new_dirs.push(path);
                            } else if ft.is_file() {
                                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                                local_files += 1;
                                local_bytes += size;
                                on_file(&path, size);
                            }
                        }
                    }

                    {
                        let mut q = queue.lock().unwrap();
                        q.active -= 1;
                        if !new_dirs.is_empty() {
                            q.dirs.extend(new_dirs);
                            cvar.notify_all();
                        } else if q.dirs.is_empty() && q.active == 0 {
                            q.done = true;
                            cvar.notify_all();
                        }
                    }
                }

                let mut total = stats.lock().unwrap();
                total.files += local_files;
                total.dirs += local_dirs;
                total.bytes += local_bytes;
            });
        }
    });

    stats.into_inner().unwrap()
}

fn parallel_walk_stats(root: &Path, skip_heavy: bool) -> WalkStats {
    parallel_walk(root, skip_heavy, |_, _| {})
}

fn matches_pattern(text: &str, pattern: &str) -> bool {
    let t = text.to_ascii_lowercase();
    let p = pattern.to_ascii_lowercase();
    if !p.contains('*') {
        return t.contains(&p);
    }
    let parts: Vec<&str> = p.split('*').collect();
    let mut pos = 0usize;
    for (idx, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        if idx == 0 {
            if !t.starts_with(part) {
                return false;
            }
            pos = part.len();
        } else if idx == parts.len() - 1 {
            if !t[pos..].ends_with(part) {
                return false;
            }
            return true;
        } else if let Some(found) = t[pos..].find(part) {
            pos += found + part.len();
        } else {
            return false;
        }
    }
    true
}

fn highlight_match(text: &str, needle: &str, color_match: (u8, u8, u8), color: bool) -> String {
    if !color || needle.is_empty() || needle.contains('*') {
        return text.to_string();
    }
    let lower_text = text.to_ascii_lowercase();
    let lower_needle = needle.to_ascii_lowercase();
    if lower_text.len() != text.len() {
        return text.to_string();
    }

    let mut out = String::new();
    let mut last = 0usize;
    while let Some(rel) = lower_text[last..].find(&lower_needle) {
        let start = last + rel;
        let end = start + lower_needle.len();
        out.push_str(&text[last..start]);
        out.push_str(bold());
        out.push_str(&fg(color_match));
        out.push_str(&text[start..end]);
        out.push_str(reset());
        last = end;
    }
    out.push_str(&text[last..]);
    out
}

fn cmd_find(args: &[String], theme: &Theme, color: bool) -> (i32, String) {
    let mut skip_heavy = true;
    let mut positional = Vec::new();
    for arg in args {
        if arg == "--all" {
            skip_heavy = false;
        } else {
            positional.push(arg);
        }
    }

    if positional.is_empty() {
        eprintln!("Pouziti: find <vzor> [cesta] [--all]");
        return (1, String::new());
    }

    let pattern = positional[0];
    let root = positional.get(1).map(|s| Path::new(s.as_str())).unwrap_or(Path::new("."));
    let start = Instant::now();
    let matches = Mutex::new(Vec::<String>::new());

    let stats = parallel_walk(root, skip_heavy, |path, _| {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        if matches_pattern(name, pattern) {
            let mut m = matches.lock().unwrap();
            if m.len() < 500 {
                m.push(path.display().to_string());
            }
        }
    });

    let mut found = matches.into_inner().unwrap();
    found.sort_by_key(|a| a.to_ascii_lowercase());
    let elapsed = start.elapsed();

    let mut out = String::new();
    for p in &found {
        out.push_str(&format!(
            "  {}\n",
            highlight_match(p, pattern, theme.warn, color)
        ));
    }
    out.push_str(&format!(
        "\n  {} nalezeno  │  {} souboru prohledano  │  {} vlaken  │  {}\n",
        paint_bold(&found.len().to_string(), theme.ok, color),
        paint(&stats.files.to_string(), theme.muted, color),
        paint(&worker_count().to_string(), theme.secondary, color),
        format_duration_colored(elapsed, theme, color)
    ));
    (0, out)
}

fn cmd_grep(
    args: &[String],
    stdin_data: Option<&str>,
    theme: &Theme,
    color: bool,
) -> (i32, String) {
    let mut skip_heavy = true;
    let mut positional = Vec::new();
    for arg in args {
        if arg == "--all" {
            skip_heavy = false;
        } else {
            positional.push(arg);
        }
    }

    if positional.is_empty() {
        eprintln!("Pouziti: grep <text> [cesta] [--all]");
        return (1, String::new());
    }

    let needle = positional[0];
    let lower_needle = needle.to_ascii_lowercase();
    let start = Instant::now();

    // If piped stdin is provided and no explicit path argument was given, search stdin.
    if positional.len() == 1 {
        if let Some(data) = stdin_data {
            let mut out = String::new();
            let mut hits = 0usize;
            for line in data.lines() {
                if line.to_ascii_lowercase().contains(&lower_needle) {
                    hits += 1;
                    out.push_str(&format!(
                        "{}\n",
                        highlight_match(line, needle, theme.warn, color)
                    ));
                }
            }
            let code = if hits > 0 { 0 } else { 1 };
            return (code, out);
        }
    }

    let root = positional
        .get(1)
        .map(|s| Path::new(s.as_str()))
        .unwrap_or(Path::new("."));

    let hits = Mutex::new(Vec::<(String, usize, String)>::new());

    let search_file = |path: &Path| {
        let Ok(mut f) = File::open(path) else {
            return;
        };
        let mut buf = Vec::new();
        if f.read_to_end(&mut buf).is_err() {
            return;
        }
        // Skip likely binary files
        if buf.iter().take(1024).any(|&b| b == 0) {
            return;
        }
        let Ok(text) = String::from_utf8(buf) else {
            return;
        };
        let mut local = Vec::new();
        for (idx, line) in text.lines().enumerate() {
            if line.to_ascii_lowercase().contains(&lower_needle) {
                local.push((path.display().to_string(), idx + 1, line.to_string()));
                if local.len() >= 100 {
                    break;
                }
            }
        }
        if !local.is_empty() {
            let mut all = hits.lock().unwrap();
            if all.len() < 500 {
                let remain = 500 - all.len();
                all.extend(local.into_iter().take(remain));
            }
        }
    };

    let files_scanned = if root.is_file() {
        search_file(root);
        1u64
    } else {
        parallel_walk(root, skip_heavy, |path, size| {
            if size <= 4 * 1024 * 1024 {
                search_file(path);
            }
        })
        .files
    };

    let mut found = hits.into_inner().unwrap();
    found.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    let elapsed = start.elapsed();

    let mut out = String::new();
    for (path, line_no, line) in &found {
        let head = format!(
            "{}{}{}:",
            paint(path, theme.accent, color),
            paint(":", theme.muted, color),
            paint(&line_no.to_string(), theme.ok, color)
        );
        out.push_str(&format!(
            "  {} {}\n",
            head,
            highlight_match(line.trim_end(), needle, theme.warn, color)
        ));
    }
    out.push_str(&format!(
        "\n  {} shod  │  {} souboru  │  {} vlaken  │  {}\n",
        paint_bold(&found.len().to_string(), theme.ok, color),
        paint(&files_scanned.to_string(), theme.muted, color),
        paint(&worker_count().to_string(), theme.secondary, color),
        format_duration_colored(elapsed, theme, color)
    ));
    (if found.is_empty() { 1 } else { 0 }, out)
}

fn cmd_tree(args: &[String], theme: &Theme, color: bool) -> (i32, String) {
    let start = Instant::now();
    let root = args.first().map(|s| Path::new(s.as_str())).unwrap_or(Path::new("."));
    let max_depth = args
        .get(1)
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(3);

    let abs = fs::canonicalize(root)
        .map(|p| clean_win_path(&p.display().to_string()))
        .unwrap_or_else(|_| root.display().to_string());

    let mut out = format!("\n  {}\n", paint_bold(&abs, theme.dir, color));
    let mut file_count = 0usize;
    let mut dir_count = 0usize;

    render_tree_dir(
        root,
        "  ",
        0,
        max_depth,
        theme,
        color,
        &mut out,
        &mut file_count,
        &mut dir_count,
    );

    out.push_str(&format!(
        "\n  {} adresaru  │  {} souboru  │  {}\n\n",
        paint_bold(&dir_count.to_string(), theme.dir, color),
        paint_bold(&file_count.to_string(), theme.ok, color),
        format_duration_colored(start.elapsed(), theme, color)
    ));
    (0, out)
}

#[allow(clippy::too_many_arguments)]
fn render_tree_dir(
    dir: &Path,
    prefix: &str,
    depth: usize,
    max_depth: usize,
    theme: &Theme,
    color: bool,
    out: &mut String,
    file_count: &mut usize,
    dir_count: &mut usize,
) {
    if depth >= max_depth {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut items: Vec<(String, PathBuf, bool)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if is_dir && should_skip_dir(&name) {
                return None;
            }
            Some((name, e.path(), is_dir))
        })
        .collect();

    items.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.to_ascii_lowercase().cmp(&b.0.to_ascii_lowercase())));

    let total = items.len();
    for (idx, (name, path, is_dir)) in items.into_iter().enumerate() {
        let is_last = idx + 1 == total;
        let branch = if is_last { "└── " } else { "├── " };
        let branch_col = paint(branch, theme.border, color);

        if is_dir {
            *dir_count += 1;
            out.push_str(&format!(
                "{}{}{}\n",
                prefix,
                branch_col,
                paint_bold(&format!("{}\\", name), theme.dir, color)
            ));
            let next_prefix = format!("{}{}", prefix, if is_last { "    " } else { "│   " });
            render_tree_dir(
                &path,
                &next_prefix,
                depth + 1,
                max_depth,
                theme,
                color,
                out,
                file_count,
                dir_count,
            );
        } else {
            *file_count += 1;
            let (_, col) = classify_file(&name, theme);
            out.push_str(&format!("{}{}{}\n", prefix, branch_col, paint(&name, col, color)));
        }
    }
}

fn avg_duration(samples: &[Duration]) -> Duration {
    if samples.is_empty() {
        return Duration::ZERO;
    }
    let total: Duration = samples.iter().copied().sum();
    total / samples.len() as u32
}

fn format_bar(ratio: f64, width: usize, rgb: (u8, u8, u8), color: bool) -> String {
    let filled = ((ratio.clamp(0.0, 1.0) * width as f64).round() as usize).max(1);
    let empty = width.saturating_sub(filled);
    let f = "█".repeat(filled);
    let e = "░".repeat(empty);
    if color {
        format!("{}{}{}\x1B[2m{}\x1B[0m", fg(rgb), f, reset(), e)
    } else {
        format!("{}{}", f, e)
    }
}

fn cmd_bench(args: &[String], theme: &Theme, color: bool) -> (i32, String) {
    let mut runs = 5usize;
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--runs" && i + 1 < args.len() {
            if let Ok(n) = args[i + 1].parse::<usize>() {
                runs = n.clamp(1, 50);
            }
            i += 2;
        } else {
            rest.push(args[i].clone());
            i += 1;
        }
    }

    if !rest.is_empty() {
        let cmd_str = rest.join(" ");
        let mut samples = Vec::with_capacity(runs);
        for _ in 0..runs {
            let t = Instant::now();
            let _ = Command::new("cmd")
                .args(["/c", &cmd_str])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            samples.push(t.elapsed());
        }
        let min = samples.iter().min().copied().unwrap_or_default();
        let max = samples.iter().max().copied().unwrap_or_default();
        let avg = avg_duration(&samples);
        let mut out = String::new();
        out.push_str(&format!(
            "\n  {} {} ({} behu)\n",
            paint_bold("Benchmark:", theme.accent, color),
            cmd_str,
            runs
        ));
        out.push_str(&format!(
            "  min: {}  │  avg: {}  │  max: {}\n\n",
            format_duration_colored(min, theme, color),
            format_duration_colored(avg, theme, color),
            format_duration_colored(max, theme, color)
        ));
        return (0, out);
    }

    // Head-to-head: rust-cmd vs cmd.exe in current directory
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut out = String::new();
    out.push_str(&format!(
        "\n  {}\n",
        paint_bold("RUST-CMD vs WINDOWS CMD.EXE (head-to-head)", theme.accent, color)
    ));
    out.push_str(&format!(
        "  {}\n",
        paint(&"─".repeat(62), theme.border, color)
    ));

    // 1) Single directory listing
    let mut rust_dir_times = Vec::with_capacity(runs);
    for _ in 0..runs {
        let t = Instant::now();
        let _ = cmd_dir(&[], theme, false);
        rust_dir_times.push(t.elapsed());
    }
    let mut cmd_dir_times = Vec::with_capacity(runs);
    for _ in 0..runs {
        let t = Instant::now();
        let _ = Command::new("cmd")
            .args(["/c", "dir"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        cmd_dir_times.push(t.elapsed());
    }
    let rust_dir_avg = avg_duration(&rust_dir_times);
    let cmd_dir_avg = avg_duration(&cmd_dir_times);
    let max_dir = rust_dir_avg.max(cmd_dir_avg).as_secs_f64().max(1e-9);
    let dir_speedup = cmd_dir_avg.as_secs_f64() / rust_dir_avg.as_secs_f64().max(1e-9);

    out.push_str(&format!(
        "\n  {}\n",
        paint_bold(&format!("1. Vypis adresare 'dir' ({}x prumer)", runs), theme.text, color)
    ));
    out.push_str(&format!(
        "     rust-cmd  {}  {}\n",
        format_bar(rust_dir_avg.as_secs_f64() / max_dir, 24, theme.ok, color),
        format_duration_colored(rust_dir_avg, theme, color)
    ));
    out.push_str(&format!(
        "     cmd.exe   {}  {}\n",
        format_bar(cmd_dir_avg.as_secs_f64() / max_dir, 24, theme.err, color),
        format_duration_colored(cmd_dir_avg, theme, color)
    ));
    out.push_str(&format!(
        "     → {}\n",
        paint_bold(&format!("{:.1}x rychlejsi!", dir_speedup), theme.ok, color)
    ));

    // 2) Parallel recursive walk vs cmd.exe /c dir /s /b (safe 3 runs)
    let walk_runs = runs.min(3);
    let mut rust_walk_times = Vec::with_capacity(walk_runs);
    let mut total_files = 0u64;
    for _ in 0..walk_runs {
        let t = Instant::now();
        let stats = parallel_walk_stats(&cwd, true);
        total_files = stats.files;
        rust_walk_times.push(t.elapsed());
    }
    let mut cmd_walk_times = Vec::with_capacity(walk_runs);
    for _ in 0..walk_runs {
        let t = Instant::now();
        let _ = Command::new("cmd")
            .args(["/c", "dir", "/s", "/b"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        cmd_walk_times.push(t.elapsed());
    }
    let rust_walk_avg = avg_duration(&rust_walk_times);
    let cmd_walk_avg = avg_duration(&cmd_walk_times);
    let max_walk = rust_walk_avg.max(cmd_walk_avg).as_secs_f64().max(1e-9);
    let walk_speedup = cmd_walk_avg.as_secs_f64() / rust_walk_avg.as_secs_f64().max(1e-9);

    out.push_str(&format!(
        "\n  {}\n",
        paint_bold(
            &format!(
                "2. Rekurzivni pruchod ({} souboru, {} vlaken, {}x prumer)",
                total_files,
                worker_count(),
                walk_runs
            ),
            theme.text,
            color
        )
    ));
    out.push_str(&format!(
        "     rust-cmd  {}  {}\n",
        format_bar(rust_walk_avg.as_secs_f64() / max_walk, 24, theme.ok, color),
        format_duration_colored(rust_walk_avg, theme, color)
    ));
    out.push_str(&format!(
        "     cmd.exe   {}  {}\n",
        format_bar(cmd_walk_avg.as_secs_f64() / max_walk, 24, theme.err, color),
        format_duration_colored(cmd_walk_avg, theme, color)
    ));
    out.push_str(&format!(
        "     → {}\n\n",
        paint_bold(&format!("{:.1}x rychlejsi!", walk_speedup), theme.ok, color)
    ));

    (0, out)
}

fn cmd_sys(state: &ShellState, color: bool) -> (i32, String) {
    let theme = &state.theme;
    let user = env::var("USERNAME").unwrap_or_else(|_| "unknown".to_string());
    let host = env::var("COMPUTERNAME").unwrap_or_else(|_| "localhost".to_string());
    let cwd = env::current_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "?".to_string());
    let cached_cmds = state.path_cache.read().map(|c| c.len()).unwrap_or(0);
    let uptime = format_duration(state.start_time.elapsed());
    let priv_label = if state.is_admin {
        paint_bold("Administrator (Elevated)", theme.err, color)
    } else {
        paint("Standardni uzivatel", theme.ok, color)
    };

    let border = paint(&"─".repeat(52), theme.border, color);
    let row = |label: &str, val: &str| {
        format!(
            "  {}  {}\n",
            paint(&format!("{:<16}", label), theme.accent, color),
            paint(val, theme.text, color)
        )
    };

    let mut out = String::new();
    out.push_str(&format!(
        "\n  {} {}\n",
        paint_bold("RUST-CMD", theme.accent, color),
        paint("v0.2.0 • Systemovy prehled", theme.muted, color)
    ));
    out.push_str(&format!("  {}\n", border));
    out.push_str(&row("Uzivatel:", &format!("{}@{}", user, host)));
    out.push_str(&format!(
        "  {}  {}\n",
        paint(&format!("{:<16}", "Opravneni:"), theme.accent, color),
        priv_label
    ));
    out.push_str(&row("System:", &format!("{} ({})", env::consts::OS, env::consts::ARCH)));
    out.push_str(&row("CPU vlakna:", &worker_count().to_string()));
    out.push_str(&row("Adresar:", &cwd));
    out.push_str(&row("Tema:", theme.name.as_str()));
    out.push_str(&row("Cache prikazu:", &format!("{} v PATH", cached_cmds)));
    out.push_str(&row("Beh relace:", &uptime));
    out.push_str(&row("Prikazu:", &state.cmd_count.to_string()));
    out.push_str(&format!("  {}\n\n", border));
    (0, out)
}

fn cmd_admin(args: &[String], state: &ShellState, color: bool) -> (i32, String) {
    let exe = env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "rust-cmd.exe".to_string());
    let cwd = env::current_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| ".".to_string());

    if args.is_empty() {
        if state.is_admin {
            return (
                0,
                format!(
                    "{} Uz bezis v rezimu Administrator.\n",
                    paint("[ADMIN]", state.theme.ok, color)
                ),
            );
        }
        let params = format!("--dir \"{}\"", cwd);
        return match launch_elevated(&exe, &params, &cwd) {
            Ok(()) => (
                0,
                format!(
                    "{} Otevreno nove okno Rust CMD v rezimu Administrator.\n",
                    paint("[ADMIN]", state.theme.ok, color)
                ),
            ),
            Err(e) => {
                eprintln!("{}", e);
                (1, String::new())
            }
        };
    }

    let cmd_line = args.join(" ");
    let escaped = cmd_line.replace('"', "\\\"");
    let params = format!("--dir \"{}\" --hold -c \"{}\"", cwd, escaped);
    match launch_elevated(&exe, &params, &cwd) {
        Ok(()) => (
            0,
            format!(
                "{} Prikaz spusten v rezimu Administrator.\n",
                paint("[ADMIN]", state.theme.ok, color)
            ),
        ),
        Err(e) => {
            eprintln!("{}", e);
            (1, String::new())
        }
    }
}

fn cmd_theme(args: &[String], state: &mut ShellState, color: bool) -> (i32, String) {
    if args.is_empty() {
        let mut out = format!(
            "\n  {} {}\n  Dostupna temata: ",
            paint_bold("Aktivni tema:", state.theme.accent, color),
            paint_bold(state.theme.name.as_str(), state.theme.ok, color)
        );
        let names: Vec<String> = ThemeName::all()
            .iter()
            .map(|t| {
                if *t == state.theme.name {
                    paint_bold(&format!("[{}]", t.as_str()), t.theme().accent, color)
                } else {
                    paint(t.as_str(), t.theme().accent, color)
                }
            })
            .collect();
        out.push_str(&names.join("  "));
        out.push_str("\n  Pouziti: theme <cyber|amber|matrix|nord>\n\n");
        return (0, out);
    }

    match ThemeName::parse(&args[0]) {
        Some(name) => {
            state.theme = name.theme();
            (
                0,
                format!(
                    "{} Tema prepnuto na '{}'.\n",
                    paint("✓", state.theme.ok, color),
                    paint_bold(name.as_str(), state.theme.accent, color)
                ),
            )
        }
        None => {
            eprintln!(
                "Nezname tema '{}'. Pouzij: cyber, amber, matrix, nord.",
                args[0]
            );
            (1, String::new())
        }
    }
}

fn cmd_lang(args: &[String], state: &mut ShellState, color: bool) -> (i32, String) {
    if args.is_empty() {
        let mode_str = if state.lang_auto { " (auto)" } else { "" };
        let sys_lang = UiLang::detect_system();
        let (lbl_active, lbl_sys, lbl_usage) = match state.lang {
            UiLang::En => ("Active language:", "System language:", "Usage: lang <auto|en|cz|ru>"),
            UiLang::Cz => ("Aktivni jazyk:", "Jazyk systemu:", "Pouziti: lang <auto|en|cz|ru>"),
            UiLang::Ru => ("Активный язык:", "Язык системы:", "Использование: lang <auto|en|cz|ru>"),
        };
        let out = format!(
            "\n  {} {}{}\n  {} {}\n  {}\n\n",
            paint_bold(lbl_active, state.theme.accent, color),
            paint_bold(state.lang.display_name(), state.theme.ok, color),
            mode_str,
            paint(lbl_sys, state.theme.muted, color),
            sys_lang.display_name(),
            lbl_usage
        );
        return (0, out);
    }

    let raw = args[0].trim();
    if raw.eq_ignore_ascii_case("auto") {
        let sys_lang = UiLang::detect_system();
        state.lang = sys_lang;
        state.lang_auto = true;
        save_lang_pref(None);
        let msg = match sys_lang {
            UiLang::En => format!("Language set to auto ({}).", sys_lang.display_name()),
            UiLang::Cz => format!("Jazyk nastaven na auto ({}).", sys_lang.display_name()),
            UiLang::Ru => format!("Язык установлен на auto ({}).", sys_lang.display_name()),
        };
        return (0, format!("{} {}\n", paint("✓", state.theme.ok, color), msg));
    }

    match UiLang::parse(raw) {
        Some(l) => {
            state.lang = l;
            state.lang_auto = false;
            save_lang_pref(Some(l));
            let msg = match l {
                UiLang::En => format!("Language switched to {}.", l.display_name()),
                UiLang::Cz => format!("Jazyk prepnut na {}.", l.display_name()),
                UiLang::Ru => format!("Язык переключён на {}.", l.display_name()),
            };
            (0, format!("{} {}\n", paint("✓", state.theme.ok, color), msg))
        }
        None => {
            let err = match state.lang {
                UiLang::En => format!("Unknown language '{}'. Use: auto, en, cz, ru.", raw),
                UiLang::Cz => format!("Neznamy jazyk '{}'. Pouzij: auto, en, cz, ru.", raw),
                UiLang::Ru => format!("Неизвестный язык '{}'. Используйте: auto, en, cz, ru.", raw),
            };
            eprintln!("{}", err);
            (1, String::new())
        }
    }
}

fn render_help(theme: &Theme, lang: UiLang, color: bool) -> String {
    let sec = |title: &str| paint_bold(title, theme.accent, color);
    let cmd = |name: &str| paint(&format!("  {:<22}", name), theme.ok, color);

    match lang {
        UiLang::En => format!(
            "\n{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n\n{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n\n{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n\n{}\n  {}  redirect stdout (overwrite / append)\n  {}  input from file\n  {}  pipe (works with built-ins too!)\n  {}  command chaining (on success / on error / always)\n\n",
            sec("▸ SPEED & VISUALS"),
            cmd("bench [--runs N]"),
            "Head-to-head test rust-cmd vs cmd.exe",
            cmd("find <pattern> [path]"),
            "Parallel file search (alias: fd)",
            cmd("grep <text> [path]"),
            "Parallel text search including piped input (alias: findstr)",
            cmd("tree [path] [depth]"),
            "Colored directory tree",
            cmd("dir [-s] [path]"),
            "Styled file table / recursive summary (alias: ls)",
            cmd("theme [name]"),
            "Switch theme (cyber, amber, matrix, nord)",
            cmd("lang [auto|en|cz|ru]"),
            "Switch UI/suggestion language (auto = Windows language)",
            cmd("sys"),
            "System overview (alias: sysinfo)",
            sec("▸ FILES & DIRECTORIES"),
            cmd("cd [path]"),
            "Change or print directory (supports /d)",
            cmd("pwd"),
            "Current working directory",
            cmd("type [-n] <file>"),
            "Print file contents, optionally numbered (alias: cat)",
            cmd("mkdir / rmdir [/s]"),
            "Create / remove directory (alias: md, rd)",
            cmd("del / copy / move"),
            "Delete / copy / move files",
            cmd("echo <text>"),
            "Print text (supports %VAR% and %ERRORLEVEL%)",
            sec("▸ SYSTEM & SESSION"),
            cmd("set [KEY=VALUE]"),
            "List, set, or remove environment variable",
            cmd("whoami / ver"),
            "Current user / shell version",
            cmd("history"),
            "Command history (persisted across sessions)",
            cmd("cls / clear"),
            "Clear screen (shortcut: Ctrl+L)",
            cmd("exit [code]"),
            "Exit shell (alias: quit)",
            cmd("Tab / Arrows / Esc"),
            "Live suggestions (EN/CZ/RU keywords), arrows, Ctrl+Space",
            cmd("Ctrl+C / Ctrl+D"),
            "Interrupt line / end of input",
            cmd("AltGr + |\\@#{}[]"),
            "Full Czech keyboard support",
            cmd("help"),
            "Show this help",
            sec("▸ OPERATORS"),
            paint(">  /  >>", theme.secondary, color),
            paint("<", theme.secondary, color),
            paint("p1 | p2", theme.secondary, color),
            paint("&&  /  ||  /  ;", theme.secondary, color),
        ),
        UiLang::Cz => format!(
            "\n{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n\n{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n\n{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n\n{}\n  {}  presmerovani stdout (prepis / pripojeni)\n  {}  vstup ze souboru\n  {}  roura (funguje i pro vestavene prikazy!)\n  {}  zretezeni prikazu (uspech / chyba / vzdy)\n\n",
            sec("▸ RYCHLOST & VIZUAL"),
            cmd("bench [--runs N]"),
            "Head-to-head test rust-cmd vs cmd.exe",
            cmd("find <vzor> [cesta]"),
            "Paralelni vyhledavani souboru (alias: fd)",
            cmd("grep <text> [cesta]"),
            "Paralelni hledani textu i z roury (alias: findstr)",
            cmd("tree [cesta] [hloubka]"),
            "Barevny strom adresaru",
            cmd("dir [-s] [cesta]"),
            "Stylova tabulka souboru / rekurzivni souhrn (alias: ls)",
            cmd("theme [nazev]"),
            "Zmeni tema (cyber, amber, matrix, nord)",
            cmd("lang [auto|en|cz|ru]"),
            "Zmeni jazyk rozhrani a napovedy (auto = jazyk Windows)",
            cmd("sys"),
            "Systemovy prehled (alias: sysinfo)",
            sec("▸ SOUBORY A ADRESARE"),
            cmd("cd [cesta]"),
            "Zmeni nebo vypise adresar (podporuje /d)",
            cmd("pwd"),
            "Aktualni pracovni adresar",
            cmd("type [-n] <soubor>"),
            "Vypise soubor, volitelne s cisly radku (alias: cat)",
            cmd("mkdir / rmdir [/s]"),
            "Vytvori / smaze adresar (alias: md, rd)",
            cmd("del / copy / move"),
            "Smaze / zkopiruje / presune soubory",
            cmd("echo <text>"),
            "Vypise text (podporuje %PROMENNA% a %ERRORLEVEL%)",
            sec("▸ SYSTEM A SESSION"),
            cmd("set [KLIC=HODNOTA]"),
            "Vypise, nastavi nebo smaze promennou",
            cmd("whoami / ver"),
            "Aktualni uzivatel / verze shellu",
            cmd("history"),
            "Historie prikazu (ulozena i mezi spustenimi)",
            cmd("cls / clear"),
            "Vycisti obrazovku (zkratka: Ctrl+L)",
            cmd("exit [kod]"),
            "Ukonci shell (alias: quit)",
            cmd("Tab / Sipky / Esc"),
            "Zive naseptavani (EN/CZ/RU slova), vyber sipkami, Ctrl+Space",
            cmd("Ctrl+C / Ctrl+D"),
            "Preruseni radku / konec vstupu",
            cmd("AltGr + |\\@#{}[]"),
            "Plna podpora ceske klavesnice",
            cmd("help"),
            "Zobrazi tuto napovedu",
            sec("▸ OPERATORI"),
            paint(">  /  >>", theme.secondary, color),
            paint("<", theme.secondary, color),
            paint("p1 | p2", theme.secondary, color),
            paint("&&  /  ||  /  ;", theme.secondary, color),
        ),
        UiLang::Ru => format!(
            "\n{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n\n{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n\n{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n\n{}\n  {}  перенаправление stdout (перезапись / дозапись)\n  {}  ввод из файла\n  {}  конвейер (работает и со встроенными командами!)\n  {}  цепочка команд (успех / ошибка / всегда)\n\n",
            sec("▸ СКОРОСТЬ И ВИД"),
            cmd("bench [--runs N]"),
            "Сравнение rust-cmd vs cmd.exe",
            cmd("find <шаблон> [путь]"),
            "Параллельный поиск файлов (алиас: fd)",
            cmd("grep <текст> [путь]"),
            "Параллельный поиск текста и в потоке (алиас: findstr)",
            cmd("tree [путь] [глубина]"),
            "Цветное дерево каталогов",
            cmd("dir [-s] [путь]"),
            "Таблица файлов / рекурсивная сводка (алиас: ls)",
            cmd("theme [имя]"),
            "Смена темы (cyber, amber, matrix, nord)",
            cmd("lang [auto|en|cz|ru]"),
            "Смена языка интерфейса и подсказок (auto = язык Windows)",
            cmd("sys"),
            "Сводка системы (алиас: sysinfo)",
            sec("▸ ФАЙЛЫ И КАТАЛОГИ"),
            cmd("cd [путь]"),
            "Сменить или показать каталог (поддержка /d)",
            cmd("pwd"),
            "Текущий рабочий каталог",
            cmd("type [-n] <файл>"),
            "Показать файл, опционально с номерами строк (cat)",
            cmd("mkdir / rmdir [/s]"),
            "Создать / удалить каталог (md, rd)",
            cmd("del / copy / move"),
            "Удалить / копировать / переместить файлы",
            cmd("echo <текст>"),
            "Вывести текст (%ПЕРЕМЕННАЯ% и %ERRORLEVEL%)",
            sec("▸ СИСТЕМА И СЕССИЯ"),
            cmd("set [КЛЮЧ=ЗНАЧЕНИЕ]"),
            "Показать, задать или удалить переменную",
            cmd("whoami / ver"),
            "Текущий пользователь / версия оболочки",
            cmd("history"),
            "История команд (сохраняется между запусками)",
            cmd("cls / clear"),
            "Очистить экран (Ctrl+L)",
            cmd("exit [код]"),
            "Выйти из оболочки (алиас: quit)",
            cmd("Tab / Стрелки / Esc"),
            "Живые подсказки (EN/CZ/RU), стрелки, Ctrl+Space",
            cmd("Ctrl+C / Ctrl+D"),
            "Прервать строку / конец ввода",
            cmd("AltGr + |\\@#{}[]"),
            "Полная поддержка чешской раскладки",
            cmd("help"),
            "Показать эту справку",
            sec("▸ ОПЕРАТОРЫ"),
            paint(">  /  >>", theme.secondary, color),
            paint("<", theme.secondary, color),
            paint("p1 | p2", theme.secondary, color),
            paint("&&  /  ||  /  ;", theme.secondary, color),
        ),
    }
}

fn clean_win_path(p: &str) -> String {
    p.strip_prefix(r"\\?\").unwrap_or(p).to_string()
}
