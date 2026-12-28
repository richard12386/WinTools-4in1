use std::collections::{HashSet, VecDeque};
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use crate::parser::ParsedCommand;
use crate::term::{
    bold, fg, format_duration, format_duration_colored, format_filetime_local, format_size,
    launch_elevated, local_system_time, paint, paint_bold, reset, save_lang_pref, Theme,
    ThemeName, UiLang,
};

pub const BUILTIN_NAMES: &[&str] = &[
    // Navigation
    "set-location", "sl", "cd", "chdir",
    "get-location", "gl", "pwd",
    // Listing & items
    "get-childitem", "gci", "ls", "dir",
    "get-item", "gi",
    "new-item", "ni", "mkdir", "md", "touch",
    "remove-item", "ri", "rm", "del", "erase", "rmdir", "rd",
    "copy-item", "cpi", "cp", "copy",
    "move-item", "mi", "mv", "move", "ren", "rename-item", "rni",
    "test-path", "tp",
    // Content & output
    "get-content", "gc", "cat", "type",
    "set-content", "sc",
    "add-content", "ac",
    "write-output", "write-host", "echo", "echo.",
    // Search & tree
    "select-string", "sls", "grep", "findstr",
    "find-file", "find", "fd",
    "tree",
    // Processes & system
    "get-process", "gps", "ps",
    "stop-process", "spps", "kill",
    "get-date", "date",
    "get-env", "env", "set",
    "get-command", "gcm", "which",
    "get-history", "h", "history",
    "clear-host", "cls", "clear",
    "measure-command",
    "whoami", "hostname", "ver",
    "sys", "sysinfo", "get-systeminfo",
    // Rust-PS extras & admin
    "bench", "theme", "lang",
    "admin", "elevate", "sudo",
    "ps-exec", "pwsh-raw",
    "help", "get-help",
    "exit", "quit",
];

/// Pretty-cased list for Tab completion.
#[allow(dead_code)]
pub const BUILTIN_COMPLETIONS: &[&str] = &[
    "Get-ChildItem", "gci", "ls", "dir",
    "Get-Location", "gl", "pwd",
    "Set-Location", "sl", "cd",
    "Get-Content", "gc", "cat", "type",
    "Set-Content", "Add-Content",
    "Get-Item", "New-Item", "Remove-Item", "Copy-Item", "Move-Item", "Rename-Item",
    "Test-Path", "mkdir", "rmdir", "rm", "cp", "mv", "touch",
    "Select-String", "sls", "grep",
    "Find-File", "find", "fd", "tree",
    "Get-Process", "gps", "ps", "Stop-Process", "kill",
    "Get-Date", "Get-Env", "env", "set",
    "Get-Command", "gcm", "which",
    "Get-History", "history",
    "Write-Output", "Write-Host", "echo",
    "Clear-Host", "cls", "clear",
    "Measure-Command",
    "Get-SystemInfo", "sys",
    "whoami", "hostname", "ver",
    "bench", "theme", "lang",
    "admin", "elevate", "sudo",
    "ps-exec", "Get-Help", "help", "exit", "quit",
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
    pub prev_dir: Option<PathBuf>,
}

pub enum BuiltinResult {
    Output { code: i32, stdout: String },
    Exit(i32),
}

// --- Win32 Process APIs for native Get-Process / Stop-Process ---

const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const PROCESS_VM_READ: u32 = 0x0010;
const PROCESS_TERMINATE: u32 = 0x0001;
const INVALID_HANDLE_VALUE: *mut core::ffi::c_void = (-1isize) as *mut core::ffi::c_void;

#[repr(C)]
struct ProcessEntry32W {
    dw_size: u32,
    cnt_usage: u32,
    th32_process_id: u32,
    th32_default_heap_id: usize,
    th32_module_id: u32,
    cnt_threads: u32,
    th32_parent_process_id: u32,
    pc_pri_class_base: i32,
    dw_flags: u32,
    sz_exe_file: [u16; 260],
}

#[repr(C)]
#[derive(Default)]
struct ProcessMemoryCounters {
    cb: u32,
    page_fault_count: u32,
    peak_working_set_size: usize,
    working_set_size: usize,
    quota_peak_paged_pool_usage: usize,
    quota_paged_pool_usage: usize,
    quota_peak_non_paged_pool_usage: usize,
    quota_non_paged_pool_usage: usize,
    pagefile_usage: usize,
    peak_pagefile_usage: usize,
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateToolhelp32Snapshot(dw_flags: u32, th32_process_id: u32) -> *mut core::ffi::c_void;
    fn Process32FirstW(h_snapshot: *mut core::ffi::c_void, lppe: *mut ProcessEntry32W) -> i32;
    fn Process32NextW(h_snapshot: *mut core::ffi::c_void, lppe: *mut ProcessEntry32W) -> i32;
    fn OpenProcess(
        dw_desired_access: u32,
        b_inherit_handle: i32,
        dw_process_id: u32,
    ) -> *mut core::ffi::c_void;
    fn TerminateProcess(h_process: *mut core::ffi::c_void, u_exit_code: u32) -> i32;
    fn CloseHandle(h_object: *mut core::ffi::c_void) -> i32;
    fn K32GetProcessMemoryInfo(
        process: *mut core::ffi::c_void,
        ppsmem_counters: *mut ProcessMemoryCounters,
        cb: u32,
    ) -> i32;
}

struct ProcInfo {
    pid: u32,
    threads: u32,
    ws_bytes: u64,
    name: String,
}

fn enumerate_processes() -> Vec<ProcInfo> {
    let mut procs = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap == INVALID_HANDLE_VALUE {
            return procs;
        }
        let mut entry: ProcessEntry32W = std::mem::zeroed();
        entry.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;

        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let len = entry
                    .sz_exe_file
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.sz_exe_file.len());
                let name = String::from_utf16_lossy(&entry.sz_exe_file[..len]);
                let mut ws_bytes = 0u64;
                if entry.th32_process_id != 0 {
                    let h = OpenProcess(
                        PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ,
                        0,
                        entry.th32_process_id,
                    );
                    if !h.is_null() {
                        let mut pmc = ProcessMemoryCounters {
                            cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
                            ..Default::default()
                        };
                        if K32GetProcessMemoryInfo(h, &mut pmc, pmc.cb) != 0 {
                            ws_bytes = pmc.working_set_size as u64;
                        }
                        let _ = CloseHandle(h);
                    }
                }
                procs.push(ProcInfo {
                    pid: entry.th32_process_id,
                    threads: entry.cnt_threads,
                    ws_bytes,
                    name,
                });

                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    procs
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
        "set-location" | "sl" | "cd" | "chdir" => cmd_cd(&cmd.args, state, color),
        "get-location" | "gl" | "pwd" => cmd_pwd(&state.theme, color),
        "get-childitem" | "gci" | "ls" | "dir" => cmd_dir(&cmd.args, &state.theme, color),
        "get-item" | "gi" => cmd_get_item(&cmd.args, &state.theme, color),
        "new-item" | "ni" => cmd_new_item(&cmd.args, &state.theme, color),
        "mkdir" | "md" => cmd_mkdir(&cmd.args),
        "touch" => cmd_touch(&cmd.args),
        "remove-item" | "ri" | "rm" | "del" | "erase" | "rmdir" | "rd" => {
            cmd_remove(&name, &cmd.args)
        }
        "copy-item" | "cpi" | "cp" | "copy" => cmd_copy(&cmd.args, &state.theme, color),
        "move-item" | "mi" | "mv" | "move" | "ren" | "rename-item" | "rni" => {
            cmd_move(&cmd.args, &state.theme, color)
        }
        "test-path" | "tp" => cmd_test_path(&cmd.args, &state.theme, color),
        "get-content" | "gc" | "cat" | "type" => cmd_get_content(&cmd.args, &state.theme, color),
        "set-content" | "sc" => cmd_write_content(&cmd.args, false),
        "add-content" | "ac" => cmd_write_content(&cmd.args, true),
        "write-output" | "write-host" | "echo" => {
            let filtered: Vec<&str> = cmd
                .args
                .iter()
                .filter(|a| !a.eq_ignore_ascii_case("-NoNewline"))
                .map(|s| s.as_str())
                .collect();
            let no_nl = cmd.args.iter().any(|a| a.eq_ignore_ascii_case("-NoNewline"));
            let body = filtered.join(" ");
            if no_nl {
                (0, body)
            } else {
                (0, format!("{}\n", body))
            }
        }
        "echo." => (0, "\n".to_string()),
        "clear-host" | "cls" | "clear" => {
            print!("\x1B[2J\x1B[1;1H");
            let _ = io::Write::flush(&mut io::stdout());
            (0, String::new())
        }
        "select-string" | "sls" | "grep" | "findstr" => {
            cmd_grep(&cmd.args, stdin_data, &state.theme, color)
        }
        "find-file" | "find" | "fd" => cmd_find(&cmd.args, &state.theme, color),
        "tree" => cmd_tree(&cmd.args, &state.theme, color),
        "get-process" | "gps" | "ps" => cmd_get_process(&cmd.args, &state.theme, color),
        "stop-process" | "spps" | "kill" => cmd_stop_process(&cmd.args, &state.theme, color),
        "get-date" | "date" => cmd_get_date(&state.theme, color),
        "get-env" | "env" | "set" => cmd_set(&cmd.args, &state.theme, color),
        "get-command" | "gcm" | "which" => cmd_get_command(&cmd.args, state, color),
        "get-history" | "h" | "history" => cmd_history(&state.history, &state.theme, color),
        "measure-command" => cmd_measure(&cmd.args, &state.theme, color),
        "whoami" => {
            let user = env::var("USERNAME")
                .or_else(|_| env::var("USER"))
                .unwrap_or_else(|_| "unknown".to_string());
            let host = env::var("COMPUTERNAME").unwrap_or_else(|_| "localhost".to_string());
            (0, format!("{}\\{}\n", host.to_ascii_lowercase(), user))
        }
        "hostname" => {
            let host = env::var("COMPUTERNAME").unwrap_or_else(|_| "localhost".to_string());
            (0, format!("{}\n", host))
        }
        "ver" => (
            0,
            format!(
                "{} [{} 0.1.2 | {} | {} | pure Rust]\n",
                paint_bold("Rust PowerShell", state.theme.accent, color),
                match state.lang {
                    UiLang::En => "version",
                    UiLang::Cz => "verze",
                    UiLang::Ru => "версия",
                },
                env::consts::ARCH,
                if state.is_admin { "ADMIN" } else { "Standard" }
            ),
        ),
        "sys" | "sysinfo" | "get-systeminfo" => cmd_sys(state, color),
        "bench" => cmd_bench(&cmd.args, &state.theme, color),
        "theme" => cmd_theme(&cmd.args, state, color),
        "lang" => cmd_lang(&cmd.args, state, color),
        "admin" | "elevate" | "sudo" => cmd_admin(&cmd.args, state, color),
        "ps-exec" | "pwsh-raw" => cmd_ps_exec(&cmd.args),
        "help" | "get-help" => (0, render_help(&state.theme, state.lang, color)),
        _ => (1, String::new()),
    };
    BuiltinResult::Output { code, stdout }
}

fn cmd_cd(args: &[String], state: &mut ShellState, color: bool) -> (i32, String) {
    let mut target_args = args;
    if target_args
        .first()
        .map(|s| s.eq_ignore_ascii_case("/d") || s.eq_ignore_ascii_case("-Path"))
        .unwrap_or(false)
    {
        target_args = &target_args[1..];
    }

    if target_args.is_empty() {
        if let Ok(home) = env::var("USERPROFILE") {
            let cur = env::current_dir().ok();
            if env::set_current_dir(&home).is_ok() {
                state.prev_dir = cur;
                return (0, String::new());
            }
        }
        return cmd_pwd(&state.theme, color);
    }

    let raw = target_args.join(" ");
    let resolved = if raw == "-" {
        match state.prev_dir.clone() {
            Some(p) => p,
            None => {
                eprintln!("Zadny predchozi adresar.");
                return (1, String::new());
            }
        }
    } else if raw == "~" || raw.starts_with("~/") || raw.starts_with("~\\") {
        let home = env::var("USERPROFILE").unwrap_or_else(|_| ".".to_string());
        if raw.len() == 1 {
            PathBuf::from(home)
        } else {
            PathBuf::from(home).join(&raw[2..])
        }
    } else {
        PathBuf::from(&raw)
    };

    let prev = env::current_dir().ok();
    match env::set_current_dir(&resolved) {
        Ok(()) => {
            state.prev_dir = prev;
            (0, String::new())
        }
        Err(e) => {
            eprintln!("Nelze prejit do '{}': {}", resolved.display(), e);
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
        "exe" | "cmd" | "bat" | "ps1" | "psm1" | "msi" | "com" => ("EXE", theme.exe),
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
    let mut show_hidden = false;
    let mut only_dirs = false;
    let mut only_files = false;
    let mut filter: Option<String> = None;
    let mut target = ".".to_string();

    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let low = a.to_ascii_lowercase();
        if low == "-recurse" || low == "-r" || low == "/s" || low == "-s" {
            recursive = true;
        } else if low == "-force" || low == "-a" || low == "-hidden" {
            show_hidden = true;
        } else if low == "-directory" || low == "-ad" {
            only_dirs = true;
        } else if low == "-file" || low == "-af" {
            only_files = true;
        } else if (low == "-filter" || low == "-name") && i + 1 < args.len() {
            filter = Some(args[i + 1].clone());
            i += 1;
        } else if low == "-path" && i + 1 < args.len() {
            target = args[i + 1].clone();
            i += 1;
        } else if !a.starts_with('-') {
            target = a.clone();
        }
        i += 1;
    }

    let path = Path::new(&target);

    if recursive {
        let stats = parallel_walk_stats(path, false);
        let elapsed = start.elapsed();
        let abs = fs::canonicalize(path)
            .map(|p| clean_win_path(&p.display().to_string()))
            .unwrap_or_else(|_| target.clone());
        let mut out = String::new();
        out.push_str(&format!(
            "\n  {}  {}\n",
            paint_bold("Rekurzivni souhrn:", theme.accent, color),
            paint(&abs, theme.text, color)
        ));
        out.push_str(&format!(
            "  {} souboru  |  {} adresaru  |  {} celkem  |  {}\n\n",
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
        if let Some(ref pat) = filter {
            if !matches_pattern(&name, pat) {
                continue;
            }
        }
        match entry.metadata() {
            Ok(meta) => {
                let hidden = (meta.file_attributes() & 0x2) != 0;
                if hidden && !show_hidden {
                    continue;
                }
                if meta.is_dir() {
                    if !only_files {
                        dirs.push((name, meta.last_write_time()));
                    }
                } else if !only_dirs {
                    let sz = meta.len();
                    total_bytes += sz;
                    files.push((name, sz, meta.last_write_time()));
                }
            }
            Err(_) => {
                if !only_dirs {
                    files.push((name, 0, 0));
                }
            }
        }
    }

    dirs.sort_by_key(|(a, _)| a.to_ascii_lowercase());
    files.sort_by_key(|(a, _, _)| a.to_ascii_lowercase());

    let elapsed = start.elapsed();
    let abs = fs::canonicalize(path)
        .map(|p| clean_win_path(&p.display().to_string()))
        .unwrap_or(target);

    let mut out = String::new();
    out.push_str(&format!(
        "\n  {} {}\n",
        paint_bold(">", theme.accent, color),
        paint_bold(&abs, theme.text, color)
    ));
    out.push_str(&format!(
        "  {}\n",
        paint(&"-".repeat(66), theme.border, color)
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
        paint(&"-".repeat(66), theme.border, color)
    ));

    for (name, mtime) in &dirs {
        let badge = paint_bold("DIR ", theme.dir, color);
        let size_col = paint(&format!("{:>10}", "-"), theme.muted, color);
        let time_col = paint(&format_filetime_local(*mtime), theme.muted, color);
        let name_col = paint_bold(&format!("{}\\", name), theme.dir, color);
        out.push_str(&format!(
            "  {}  {}  {}  {}\n",
            badge, size_col, time_col, name_col
        ));
    }

    for (name, size, mtime) in &files {
        let (kind, col) = classify_file(name, theme);
        let badge = paint(&format!("{:<4}", kind), col, color);
        let size_col = paint(&format!("{:>10}", format_size(*size)), theme.text, color);
        let time_col = paint(&format_filetime_local(*mtime), theme.muted, color);
        let name_col = paint(name, col, color);
        out.push_str(&format!(
            "  {}  {}  {}  {}\n",
            badge, size_col, time_col, name_col
        ));
    }

    out.push_str(&format!(
        "  {}\n",
        paint(&"-".repeat(66), theme.border, color)
    ));
    out.push_str(&format!(
        "  {} souboru ({})  |  {} adresaru  |  {}\n\n",
        paint_bold(&files.len().to_string(), theme.ok, color),
        paint(&format_size(total_bytes), theme.warn, color),
        paint_bold(&dirs.len().to_string(), theme.dir, color),
        format_duration_colored(elapsed, theme, color)
    ));

    (0, out)
}

fn cmd_get_item(args: &[String], theme: &Theme, color: bool) -> (i32, String) {
    let target = args.first().map(|s| s.as_str()).unwrap_or(".");
    let p = Path::new(target);
    match fs::metadata(p) {
        Ok(meta) => {
            let abs = fs::canonicalize(p)
                .map(|c| clean_win_path(&c.display().to_string()))
                .unwrap_or_else(|_| target.to_string());
            let kind = if meta.is_dir() { "Directory" } else { "File" };
            let mut out = String::new();
            out.push_str(&format!("  {:<12} {}\n", paint("Cesta:", theme.accent, color), abs));
            out.push_str(&format!("  {:<12} {}\n", paint("Typ:", theme.accent, color), kind));
            out.push_str(&format!(
                "  {:<12} {}\n",
                paint("Velikost:", theme.accent, color),
                format_size(meta.len())
            ));
            out.push_str(&format!(
                "  {:<12} {}\n",
                paint("Upraveno:", theme.accent, color),
                format_filetime_local(meta.last_write_time())
            ));
            (0, out)
        }
        Err(e) => {
            eprintln!("Polozka '{}' nenalezena: {}", target, e);
            (1, String::new())
        }
    }
}

fn cmd_new_item(args: &[String], theme: &Theme, color: bool) -> (i32, String) {
    let mut is_dir = false;
    let mut path_arg: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let low = args[i].to_ascii_lowercase();
        if (low == "-itemtype" || low == "-type") && i + 1 < args.len() {
            let t = args[i + 1].to_ascii_lowercase();
            is_dir = t.starts_with("dir");
            i += 2;
        } else if (low == "-path" || low == "-name") && i + 1 < args.len() {
            path_arg = Some(args[i + 1].clone());
            i += 2;
        } else if !args[i].starts_with('-') && path_arg.is_none() {
            path_arg = Some(args[i].clone());
            i += 1;
        } else {
            i += 1;
        }
    }
    let Some(target) = path_arg else {
        eprintln!("Pouziti: New-Item <cesta> [-ItemType File|Directory]");
        return (1, String::new());
    };

    let res = if is_dir {
        fs::create_dir_all(&target)
    } else {
        OpenOptions::new()
            .create(true)
            .write(true)
            .open(&target)
            .map(|_| ())
    };
    match res {
        Ok(()) => (
            0,
            format!(
                "{} Vytvoreno: {}\n",
                paint("[OK]", theme.ok, color),
                target
            ),
        ),
        Err(e) => {
            eprintln!("Nelze vytvorit '{}': {}", target, e);
            (1, String::new())
        }
    }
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

fn cmd_touch(args: &[String]) -> (i32, String) {
    if args.is_empty() {
        eprintln!("Pouziti: touch <soubor>");
        return (1, String::new());
    }
    let mut code = 0;
    for f in args {
        if let Err(e) = OpenOptions::new().create(true).append(true).open(f) {
            eprintln!("Nelze vytvorit soubor '{}': {}", f, e);
            code = 1;
        }
    }
    (code, String::new())
}

fn cmd_remove(invoked: &str, args: &[String]) -> (i32, String) {
    let mut recursive = false;
    let mut targets = Vec::new();
    for arg in args {
        let low = arg.to_ascii_lowercase();
        if low == "-recurse" || low == "-r" || low == "/s" || low == "-rf" {
            recursive = true;
        } else if low == "-force" || low == "-f" || low == "/q" {
            // accepted flag
        } else if !arg.starts_with('-') {
            targets.push(arg);
        }
    }
    if targets.is_empty() {
        eprintln!("Pouziti: Remove-Item [-Recurse] <cesta>");
        return (1, String::new());
    }
    let mut code = 0;
    for t in targets {
        let p = Path::new(t);
        let res = if p.is_dir() || invoked == "rmdir" || invoked == "rd" {
            if recursive {
                fs::remove_dir_all(p)
            } else {
                fs::remove_dir(p)
            }
        } else {
            fs::remove_file(p)
        };
        if let Err(e) = res {
            eprintln!("Nelze smazat '{}': {}", t, e);
            code = 1;
        }
    }
    (code, String::new())
}

fn cmd_copy(args: &[String], theme: &Theme, color: bool) -> (i32, String) {
    let pos: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();
    if pos.len() != 2 {
        eprintln!("Pouziti: Copy-Item <zdroj> <cil>");
        return (1, String::new());
    }
    let start = Instant::now();
    let src = Path::new(pos[0]);
    let mut dst = Path::new(pos[1]).to_path_buf();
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
                paint("[OK]", theme.ok, color),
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
    let pos: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();
    if pos.len() != 2 {
        eprintln!("Pouziti: Move-Item <zdroj> <cil>");
        return (1, String::new());
    }
    let src = Path::new(pos[0]);
    let mut dst = Path::new(pos[1]).to_path_buf();
    if dst.is_dir() {
        if let Some(name) = src.file_name() {
            dst.push(name);
        }
    }
    match fs::rename(src, &dst) {
        Ok(()) => (0, format!("{} Presunuto.\n", paint("[OK]", theme.ok, color))),
        Err(e) => {
            eprintln!("Chyba pri presunu: {}", e);
            (1, String::new())
        }
    }
}

fn cmd_test_path(args: &[String], theme: &Theme, color: bool) -> (i32, String) {
    let Some(target) = args.iter().find(|a| !a.starts_with('-')) else {
        eprintln!("Pouziti: Test-Path <cesta>");
        return (1, String::new());
    };
    let exists = Path::new(target).exists();
    let label = if exists {
        paint_bold("True", theme.ok, color)
    } else {
        paint_bold("False", theme.err, color)
    };
    (if exists { 0 } else { 1 }, format!("{}\n", label))
}

fn cmd_get_content(args: &[String], theme: &Theme, color: bool) -> (i32, String) {
    let mut show_lines = false;
    let mut head: Option<usize> = None;
    let mut tail: Option<usize> = None;
    let mut files = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let low = args[i].to_ascii_lowercase();
        if low == "-n" || low == "--lines" {
            show_lines = true;
            i += 1;
        } else if (low == "-totalcount" || low == "-head" || low == "-first") && i + 1 < args.len() {
            head = args[i + 1].parse::<usize>().ok();
            i += 2;
        } else if (low == "-tail" || low == "-last") && i + 1 < args.len() {
            tail = args[i + 1].parse::<usize>().ok();
            i += 2;
        } else if low == "-path" && i + 1 < args.len() {
            files.push(&args[i + 1]);
            i += 2;
        } else if !args[i].starts_with('-') {
            files.push(&args[i]);
            i += 1;
        } else {
            i += 1;
        }
    }

    if files.is_empty() {
        eprintln!("Pouziti: Get-Content [-TotalCount N] [-Tail N] [-n] <soubor>");
        return (1, String::new());
    }

    let mut out = String::new();
    let mut code = 0;
    for file in files {
        match fs::read_to_string(file) {
            Ok(content) => {
                let all_lines: Vec<&str> = content.lines().collect();
                let slice: Vec<(usize, &str)> = if let Some(n) = tail {
                    let start = all_lines.len().saturating_sub(n);
                    all_lines
                        .iter()
                        .enumerate()
                        .skip(start)
                        .map(|(idx, &l)| (idx + 1, l))
                        .collect()
                } else if let Some(n) = head {
                    all_lines
                        .iter()
                        .enumerate()
                        .take(n)
                        .map(|(idx, &l)| (idx + 1, l))
                        .collect()
                } else {
                    all_lines
                        .iter()
                        .enumerate()
                        .map(|(idx, &l)| (idx + 1, l))
                        .collect()
                };

                for (num, line) in slice {
                    if show_lines {
                        out.push_str(&format!(
                            "{}{}\n",
                            paint(&format!("{:4} | ", num), theme.muted, color),
                            line
                        ));
                    } else {
                        out.push_str(line);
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

fn cmd_write_content(args: &[String], append: bool) -> (i32, String) {
    let pos: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();
    if pos.len() < 2 {
        eprintln!(
            "Pouziti: {} <soubor> <text>",
            if append { "Add-Content" } else { "Set-Content" }
        );
        return (1, String::new());
    }
    let path = pos[0];
    let text = pos[1..]
        .iter()
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let mut opts = OpenOptions::new();
    opts.create(true).write(true);
    if append {
        opts.append(true);
    } else {
        opts.truncate(true);
    }
    match opts.open(path).and_then(|mut f| writeln!(f, "{}", text)) {
        Ok(()) => (0, String::new()),
        Err(e) => {
            eprintln!("Chyba zapisu do '{}': {}", path, e);
            (1, String::new())
        }
    }
}

fn cmd_get_process(args: &[String], theme: &Theme, color: bool) -> (i32, String) {
    let start = Instant::now();
    let mut filter: Option<String> = None;
    let mut top: Option<usize> = None;
    let mut sort_mem = false;

    let mut i = 0;
    while i < args.len() {
        let low = args[i].to_ascii_lowercase();
        if (low == "-top" || low == "-first") && i + 1 < args.len() {
            top = args[i + 1].parse::<usize>().ok();
            i += 2;
        } else if low == "-mem" || low == "-sortmem" {
            sort_mem = true;
            i += 1;
        } else if low == "-name" && i + 1 < args.len() {
            filter = Some(args[i + 1].clone());
            i += 2;
        } else if !args[i].starts_with('-') && filter.is_none() {
            filter = Some(args[i].clone());
            i += 1;
        } else {
            i += 1;
        }
    }

    let mut procs = enumerate_processes();
    if let Some(ref pat) = filter {
        procs.retain(|p| matches_pattern(&p.name, pat));
    }

    if sort_mem || top.is_some() {
        procs.sort_by(|a, b| b.ws_bytes.cmp(&a.ws_bytes));
    } else {
        procs.sort_by_key(|p| p.name.to_ascii_lowercase());
    }

    let total_found = procs.len();
    if let Some(n) = top {
        procs.truncate(n);
    }

    let elapsed = start.elapsed();
    let mut out = String::new();
    out.push_str(&format!(
        "\n  {}  {}  {}  {}\n",
        paint(&format!("{:>7}", "PID"), theme.muted, color),
        paint(&format!("{:>7}", "VLAKNA"), theme.muted, color),
        paint(&format!("{:>10}", "PAMET"), theme.muted, color),
        paint("PROCES", theme.muted, color)
    ));
    out.push_str(&format!(
        "  {}\n",
        paint(&"-".repeat(62), theme.border, color)
    ));

    for p in &procs {
        let mem_str = if p.ws_bytes > 0 {
            format_size(p.ws_bytes)
        } else {
            "-".to_string()
        };
        let mem_col = if p.ws_bytes >= 500 * 1024 * 1024 {
            theme.err
        } else if p.ws_bytes >= 150 * 1024 * 1024 {
            theme.warn
        } else {
            theme.text
        };
        out.push_str(&format!(
            "  {}  {}  {}  {}\n",
            paint(&format!("{:>7}", p.pid), theme.accent, color),
            paint(&format!("{:>7}", p.threads), theme.muted, color),
            paint(&format!("{:>10}", mem_str), mem_col, color),
            paint(&p.name, theme.text, color)
        ));
    }

    out.push_str(&format!(
        "  {}\n  {} procesu  |  {}\n\n",
        paint(&"-".repeat(62), theme.border, color),
        paint_bold(&total_found.to_string(), theme.ok, color),
        format_duration_colored(elapsed, theme, color)
    ));
    (0, out)
}

fn cmd_stop_process(args: &[String], theme: &Theme, color: bool) -> (i32, String) {
    let mut pid: Option<u32> = None;
    let mut name: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let low = args[i].to_ascii_lowercase();
        if (low == "-id" || low == "-pid") && i + 1 < args.len() {
            pid = args[i + 1].parse::<u32>().ok();
            i += 2;
        } else if low == "-name" && i + 1 < args.len() {
            name = Some(args[i + 1].clone());
            i += 2;
        } else if !args[i].starts_with('-') {
            if let Ok(p) = args[i].parse::<u32>() {
                pid = Some(p);
            } else {
                name = Some(args[i].clone());
            }
            i += 1;
        } else {
            i += 1;
        }
    }

    let targets: Vec<u32> = if let Some(p) = pid {
        vec![p]
    } else if let Some(ref n) = name {
        let low_n = n.to_ascii_lowercase();
        let with_exe = if low_n.ends_with(".exe") {
            low_n.clone()
        } else {
            format!("{}.exe", low_n)
        };
        enumerate_processes()
            .into_iter()
            .filter(|p| {
                let pn = p.name.to_ascii_lowercase();
                pn == low_n || pn == with_exe
            })
            .map(|p| p.pid)
            .collect()
    } else {
        eprintln!("Pouziti: Stop-Process -Id <PID> | -Name <nazev>");
        return (1, String::new());
    };

    if targets.is_empty() {
        eprintln!("Zadne odpovidajici procesy nenalezeny.");
        return (1, String::new());
    }

    let mut killed = 0usize;
    let mut code = 0;
    for target_pid in targets {
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE, 0, target_pid);
            if h.is_null() {
                eprintln!(
                    "Nelze otevrit proces PID {} (zkus rezim Administrator).",
                    target_pid
                );
                code = 1;
                continue;
            }
            if TerminateProcess(h, 1) != 0 {
                killed += 1;
            } else {
                eprintln!("Nelze ukoncit proces PID {}.", target_pid);
                code = 1;
            }
            let _ = CloseHandle(h);
        }
    }

    if killed > 0 {
        (
            code,
            format!(
                "{} Ukonceno procesu: {}\n",
                paint("[OK]", theme.ok, color),
                killed
            ),
        )
    } else {
        (code, String::new())
    }
}

fn cmd_get_date(theme: &Theme, color: bool) -> (i32, String) {
    let st = local_system_time();
    let dow = match st.day_of_week {
        0 => "Ne",
        1 => "Po",
        2 => "Ut",
        3 => "St",
        4 => "Ct",
        5 => "Pa",
        6 => "So",
        _ => "",
    };
    let s = format!(
        "{} {:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        dow, st.year, st.month, st.day, st.hour, st.minute, st.second
    );
    (0, format!("{}\n", paint_bold(&s, theme.accent, color)))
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
            env::remove_var(key.trim());
        } else {
            env::set_var(key.trim(), val.trim());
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

fn cmd_get_command(args: &[String], state: &ShellState, color: bool) -> (i32, String) {
    let Some(name) = args.first() else {
        let mut out = String::new();
        out.push_str(&format!(
            "  {} ({} nativnich prikazu)\n",
            paint_bold("Rust-PS vestavene prikazy:", state.theme.accent, color),
            BUILTIN_COMPLETIONS.len()
        ));
        for chunk in BUILTIN_COMPLETIONS.chunks(5) {
            out.push_str("  ");
            for item in chunk {
                out.push_str(&format!("{:<18}", item));
            }
            out.push('\n');
        }
        return (0, out);
    };

    let low = name.to_ascii_lowercase();
    if BUILTIN_NAMES.contains(&low.as_str()) {
        return (
            0,
            format!(
                "{} -> {}\n",
                paint_bold(name, state.theme.ok, color),
                paint("Native Rust-PS Cmdlet/Alias", state.theme.accent, color)
            ),
        );
    }
    if let Some(path_var) = env::var_os("PATH") {
        let exts: Vec<String> = env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD;.PS1".to_string())
            .split(';')
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_lowercase())
            .collect();
        for dir in env::split_paths(&path_var) {
            let direct = dir.join(name);
            if direct.is_file() {
                return (0, format!("{}\n", direct.display()));
            }
            for ext in &exts {
                let candidate = dir.join(format!("{}{}", name, ext));
                if candidate.is_file() {
                    return (0, format!("{}\n", candidate.display()));
                }
            }
        }
    }
    eprintln!("Prikaz '{}' nenalezen (pri spusteni se zkusi powershell.exe).", name);
    (1, String::new())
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

fn cmd_measure(args: &[String], theme: &Theme, color: bool) -> (i32, String) {
    if args.is_empty() {
        eprintln!("Pouziti: Measure-Command <prikaz>");
        return (1, String::new());
    }
    let cmd_str = args.join(" ");
    let t = Instant::now();
    let status = Command::new("powershell.exe")
        .args(["-NoLogo", "-NoProfile", "-Command", &cmd_str])
        .status();
    let elapsed = t.elapsed();
    let code = status.ok().and_then(|s| s.code()).unwrap_or(1);
    (
        code,
        format!(
            "{} {}\n",
            paint("Trvani:", theme.muted, color),
            format_duration_colored(elapsed, theme, color)
        ),
    )
}

fn cmd_admin(args: &[String], state: &ShellState, color: bool) -> (i32, String) {
    let exe = env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "rust-ps.exe".to_string());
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
                    "{} Otevreno nove okno Rust PowerShell v rezimu Administrator.\n",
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
    if state.is_admin {
        return cmd_ps_exec(args);
    }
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

fn cmd_ps_exec(args: &[String]) -> (i32, String) {
    if args.is_empty() {
        eprintln!("Pouziti: ps-exec <PowerShell prikaz>");
        return (1, String::new());
    }
    let joined = args.join(" ");
    let status = Command::new("powershell.exe")
        .args(["-NoLogo", "-NoProfile", "-Command", &joined])
        .status();
    match status {
        Ok(s) => (s.code().unwrap_or(1), String::new()),
        Err(e) => {
            eprintln!("Nelze spustit powershell.exe: {}", e);
            (1, String::new())
        }
    }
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
        if arg == "--all" || arg.eq_ignore_ascii_case("-Force") {
            skip_heavy = false;
        } else {
            positional.push(arg);
        }
    }

    if positional.is_empty() {
        eprintln!("Pouziti: Find-File <vzor> [cesta] [--all]");
        return (1, String::new());
    }

    let pattern = positional[0];
    let root = positional
        .get(1)
        .map(|s| Path::new(s.as_str()))
        .unwrap_or(Path::new("."));
    let start = Instant::now();
    let matches = Mutex::new(Vec::<String>::new());

    let stats = parallel_walk(root, skip_heavy, |path, _| {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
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
        "\n  {} nalezeno  |  {} souboru prohledano  |  {} vlaken  |  {}\n",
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
    let mut i = 0;
    while i < args.len() {
        let low = args[i].to_ascii_lowercase();
        if low == "--all" || low == "-force" {
            skip_heavy = false;
            i += 1;
        } else if (low == "-pattern" || low == "-path") && i + 1 < args.len() {
            positional.push(&args[i + 1]);
            i += 2;
        } else {
            positional.push(&args[i]);
            i += 1;
        }
    }

    if positional.is_empty() {
        eprintln!("Pouziti: Select-String <text> [cesta] [--all]");
        return (1, String::new());
    }

    let needle = positional[0];
    let lower_needle = needle.to_ascii_lowercase();
    let start = Instant::now();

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
        "\n  {} shod  |  {} souboru  |  {} vlaken  |  {}\n",
        paint_bold(&found.len().to_string(), theme.ok, color),
        paint(&files_scanned.to_string(), theme.muted, color),
        paint(&worker_count().to_string(), theme.secondary, color),
        format_duration_colored(elapsed, theme, color)
    ));
    (if found.is_empty() { 1 } else { 0 }, out)
}

fn cmd_tree(args: &[String], theme: &Theme, color: bool) -> (i32, String) {
    let start = Instant::now();
    let root = args
        .first()
        .map(|s| Path::new(s.as_str()))
        .unwrap_or(Path::new("."));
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
        "\n  {} adresaru  |  {} souboru  |  {}\n\n",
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

    items.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| a.0.to_ascii_lowercase().cmp(&b.0.to_ascii_lowercase()))
    });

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
    let mut runs = 3usize;
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if (args[i] == "--runs" || args[i].eq_ignore_ascii_case("-Runs")) && i + 1 < args.len() {
            if let Ok(n) = args[i + 1].parse::<usize>() {
                runs = n.clamp(1, 20);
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
            let _ = Command::new("powershell.exe")
                .args(["-NoLogo", "-NoProfile", "-Command", &cmd_str])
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
            "  min: {}  |  avg: {}  |  max: {}\n\n",
            format_duration_colored(min, theme, color),
            format_duration_colored(avg, theme, color),
            format_duration_colored(max, theme, color)
        ));
        return (0, out);
    }

    let mut out = String::new();
    out.push_str(&format!(
        "\n  {}\n",
        paint_bold("RUST-PS vs WINDOWS POWERSHELL (head-to-head)", theme.accent, color)
    ));
    out.push_str(&format!(
        "  {}\n",
        paint(&"-".repeat(62), theme.border, color)
    ));

    // 1) Get-ChildItem
    let mut rust_gci = Vec::with_capacity(runs);
    for _ in 0..runs {
        let t = Instant::now();
        let _ = cmd_dir(&[], theme, false);
        rust_gci.push(t.elapsed());
    }
    let mut ps_gci = Vec::with_capacity(runs);
    for _ in 0..runs {
        let t = Instant::now();
        let _ = Command::new("powershell.exe")
            .args(["-NoLogo", "-NoProfile", "-Command", "Get-ChildItem | Out-Null"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        ps_gci.push(t.elapsed());
    }
    let r1 = avg_duration(&rust_gci);
    let p1 = avg_duration(&ps_gci);
    let m1 = r1.max(p1).as_secs_f64().max(1e-9);
    let s1 = p1.as_secs_f64() / r1.as_secs_f64().max(1e-9);

    out.push_str(&format!(
        "\n  {}\n",
        paint_bold(&format!("1. Get-ChildItem ({}x prumer)", runs), theme.text, color)
    ));
    out.push_str(&format!(
        "     rust-ps         {}  {}\n",
        format_bar(r1.as_secs_f64() / m1, 24, theme.ok, color),
        format_duration_colored(r1, theme, color)
    ));
    out.push_str(&format!(
        "     powershell.exe  {}  {}\n",
        format_bar(p1.as_secs_f64() / m1, 24, theme.err, color),
        format_duration_colored(p1, theme, color)
    ));
    out.push_str(&format!(
        "     -> {}\n",
        paint_bold(&format!("{:.1}x rychlejsi", s1), theme.ok, color)
    ));

    // 2) Get-Process
    let mut rust_ps = Vec::with_capacity(runs);
    for _ in 0..runs {
        let t = Instant::now();
        let _ = enumerate_processes();
        rust_ps.push(t.elapsed());
    }
    let mut ps_proc = Vec::with_capacity(runs);
    for _ in 0..runs {
        let t = Instant::now();
        let _ = Command::new("powershell.exe")
            .args(["-NoLogo", "-NoProfile", "-Command", "Get-Process | Out-Null"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        ps_proc.push(t.elapsed());
    }
    let r2 = avg_duration(&rust_ps);
    let p2 = avg_duration(&ps_proc);
    let m2 = r2.max(p2).as_secs_f64().max(1e-9);
    let s2 = p2.as_secs_f64() / r2.as_secs_f64().max(1e-9);

    out.push_str(&format!(
        "\n  {}\n",
        paint_bold(&format!("2. Get-Process ({}x prumer)", runs), theme.text, color)
    ));
    out.push_str(&format!(
        "     rust-ps         {}  {}\n",
        format_bar(r2.as_secs_f64() / m2, 24, theme.ok, color),
        format_duration_colored(r2, theme, color)
    ));
    out.push_str(&format!(
        "     powershell.exe  {}  {}\n",
        format_bar(p2.as_secs_f64() / m2, 24, theme.err, color),
        format_duration_colored(p2, theme, color)
    ));
    out.push_str(&format!(
        "     -> {}\n\n",
        paint_bold(&format!("{:.1}x rychlejsi", s2), theme.ok, color)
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

    let border = paint(&"-".repeat(54), theme.border, color);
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
        paint_bold("RUST POWERSHELL", theme.accent, color),
        paint(
            match state.lang {
                UiLang::En => "v0.1.2 | System overview",
                UiLang::Cz => "v0.1.2 | Systemovy prehled",
                UiLang::Ru => "v0.1.2 | Сводка системы",
            },
            theme.muted,
            color
        )
    ));
    out.push_str(&format!("  {}\n", border));
    out.push_str(&row("Uzivatel:", &format!("{}@{}", user, host)));
    out.push_str(&format!(
        "  {}  {}\n",
        paint(&format!("{:<16}", "Opravneni:"), theme.accent, color),
        priv_label
    ));
    out.push_str(&row(
        "System:",
        &format!("{} ({})", env::consts::OS, env::consts::ARCH),
    ));
    out.push_str(&row("CPU vlakna:", &worker_count().to_string()));
    out.push_str(&row("Adresar:", &cwd));
    out.push_str(&row("Tema:", theme.name.as_str()));
    out.push_str(&row("Cache prikazu:", &format!("{} v PATH", cached_cmds)));
    out.push_str(&row("Beh relace:", &uptime));
    out.push_str(&row("Prikazu:", &state.cmd_count.to_string()));
    out.push_str(&format!("  {}\n\n", border));
    (0, out)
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
        out.push_str("\n  Pouziti: theme <powershell|cyber|amber|matrix|nord>\n\n");
        return (0, out);
    }

    match ThemeName::parse(&args[0]) {
        Some(name) => {
            state.theme = name.theme();
            (
                0,
                format!(
                    "{} Tema prepnuto na '{}'.\n",
                    paint("[OK]", state.theme.ok, color),
                    paint_bold(name.as_str(), state.theme.accent, color)
                ),
            )
        }
        None => {
            eprintln!(
                "Nezname tema '{}'. Pouzij: powershell, cyber, amber, matrix, nord.",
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
        return (0, format!("{} {}\n", paint("[OK]", state.theme.ok, color), msg));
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
            (0, format!("{} {}\n", paint("[OK]", state.theme.ok, color), msg))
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
    let cmd = |name: &str| paint(&format!("  {:<26}", name), theme.ok, color);

    match lang {
        UiLang::En => format!(
            "\n{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n\n{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n\n{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n\n{}\n  {}\n\n",
            sec("> SPEED & SYSTEM"),
            cmd("bench [-Runs N]"),
            "Head-to-head test rust-ps vs Windows powershell.exe",
            cmd("Get-Process [-Top N] [-Mem]"),
            "Native Win32 process list in ~1 ms (alias: gps, ps)",
            cmd("Stop-Process -Id|-Name"),
            "Stop process by PID or name (alias: spps, kill)",
            cmd("admin / sudo [command]"),
            "Open Administrator window or run command elevated",
            cmd("Get-SystemInfo / sys"),
            "System overview and privilege mode (Admin / Standard)",
            cmd("theme [name]"),
            "Switch theme (powershell, cyber, amber, matrix, nord)",
            cmd("lang [auto|en|cz|ru]"),
            "Switch UI/suggestion language (auto = Windows language)",
            cmd("Measure-Command <command>"),
            "Measure command execution time",
            sec("> FILES & SEARCH"),
            cmd("Get-ChildItem [-Recurse]"),
            "Fast directory listing (gci, ls, dir; -Force, -Filter)",
            cmd("Set-Location [path|-|~]"),
            "Change directory (alias: sl, cd)",
            cmd("Get-Content [-Head|-Tail]"),
            "Print file contents (gc, cat, type; -n line numbers)",
            cmd("Select-String <text> [path]"),
            "Parallel text search including pipes (alias: sls, grep)",
            cmd("Find-File <pattern> [path]"),
            "Parallel file search (alias: find, fd)",
            cmd("New-Item / Remove-Item"),
            "Create / remove file or folder (ni, ri, cp, mv, touch)",
            cmd("Test-Path / Get-Item / tree"),
            "Check path, item details, and directory tree",
            sec("> VARIABLES & CONTROLS"),
            cmd("$env:VAR = 'value'"),
            "Set and read variables ($env:VAR, $PWD, $HOME, $?)",
            cmd("Get-Date / Get-Command"),
            "Current time / locate command (alias: gcm, which)",
            cmd("Get-History / Clear-Host"),
            "Command history / clear screen (Ctrl+L)",
            cmd("ps-exec <command>"),
            "Force execution in classic powershell.exe",
            cmd("Tab / Arrows / Esc"),
            "Live suggestions (EN/CZ/RU keywords), arrows, Ctrl+Space",
            cmd("AltGr + |\\@#{}[]"),
            "Full Czech keyboard support",
            cmd("exit / quit"),
            "Exit shell",
            sec("> POWERSHELL COMPATIBILITY"),
            "Unknown cmdlets (Verb-Noun), .ps1 scripts, and { ... } blocks run automatically via powershell.exe -NoProfile.",
        ),
        UiLang::Cz => format!(
            "\n{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n\n{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n\n{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n\n{}\n  {}\n\n",
            sec("> RYCHLOST & SYSTEM"),
            cmd("bench [-Runs N]"),
            "Head-to-head test rust-ps vs Windows powershell.exe",
            cmd("Get-Process [-Top N] [-Mem]"),
            "Nativni Win32 vypis procesu za ~1 ms (alias: gps, ps)",
            cmd("Stop-Process -Id|-Name"),
            "Ukonci proces podle PID nebo nazvu (alias: spps, kill)",
            cmd("admin / sudo [prikaz]"),
            "Otevre Administrator okno nebo spusti prikaz jako Admin",
            cmd("Get-SystemInfo / sys"),
            "Prehled systemu a stavu opravneni (Admin / Standard)",
            cmd("theme [nazev]"),
            "Zmeni tema (powershell, cyber, amber, matrix, nord)",
            cmd("lang [auto|en|cz|ru]"),
            "Zmeni jazyk rozhrani a napovedy (auto = jazyk Windows)",
            cmd("Measure-Command <prikaz>"),
            "Zmeri dobu behu prikazu",
            sec("> SOUBORY A HLEDANI"),
            cmd("Get-ChildItem [-Recurse]"),
            "Rychly vypis adresare (alias: gci, ls, dir; -Force, -Filter)",
            cmd("Set-Location [cesta|-|~]"),
            "Zmeni adresar (alias: sl, cd)",
            cmd("Get-Content [-Head|-Tail]"),
            "Vypise obsah souboru (alias: gc, cat, type; -n cisla radku)",
            cmd("Select-String <text> [cesta]"),
            "Paralelni hledani textu i z roury (alias: sls, grep)",
            cmd("Find-File <vzor> [cesta]"),
            "Paralelni hledani souboru (alias: find, fd)",
            cmd("New-Item / Remove-Item"),
            "Vytvori / smaze soubor nebo slozku (ni, ri, cp, mv, touch)",
            cmd("Test-Path / Get-Item / tree"),
            "Kontrola cesty, detail polozky a strom adresaru",
            sec("> PROMENNE A OVLADANI"),
            cmd("$env:VAR = 'hodnota'"),
            "Nastaveni a cteni promennych ($env:VAR, $PWD, $HOME, $?)",
            cmd("Get-Date / Get-Command"),
            "Aktualni cas / vyhledani prikazu (alias: gcm, which)",
            cmd("Get-History / Clear-Host"),
            "Historie prikazu / vymazani obrazovky (Ctrl+L)",
            cmd("ps-exec <prikaz>"),
            "Vynuti spusteni v klasickem powershell.exe",
            cmd("Tab / Sipky / Esc"),
            "Zive naseptavani (EN/CZ/RU slova), vyber sipkami, Ctrl+Space",
            cmd("AltGr + |\\@#{}[]"),
            "Plna podpora ceske klavesnice",
            cmd("exit / quit"),
            "Ukonci shell",
            sec("> KOMPATIBILITA S POWERSHELL"),
            "Nezname cmdlety (Verb-Noun), .ps1 skripty a { ... } bloky se automaticky spusti pres powershell.exe -NoProfile.",
        ),
        UiLang::Ru => format!(
            "\n{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n\n{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n\n{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n{}{}\n\n{}\n  {}\n\n",
            sec("> СКОРОСТЬ И СИСТЕМА"),
            cmd("bench [-Runs N]"),
            "Сравнение rust-ps vs Windows powershell.exe",
            cmd("Get-Process [-Top N] [-Mem]"),
            "Нативный список процессов Win32 за ~1 мс (gps, ps)",
            cmd("Stop-Process -Id|-Name"),
            "Завершить процесс по PID или имени (spps, kill)",
            cmd("admin / sudo [команда]"),
            "Открыть окно Admin или запустить команду от админа",
            cmd("Get-SystemInfo / sys"),
            "Сводка системы и прав (Admin / Standard)",
            cmd("theme [имя]"),
            "Смена темы (powershell, cyber, amber, matrix, nord)",
            cmd("lang [auto|en|cz|ru]"),
            "Смена языка интерфейса и подсказок (auto = язык Windows)",
            cmd("Measure-Command <команда>"),
            "Измерить время выполнения команды",
            sec("> ФАЙЛЫ И ПОИСК"),
            cmd("Get-ChildItem [-Recurse]"),
            "Быстрый список каталога (gci, ls, dir; -Force, -Filter)",
            cmd("Set-Location [путь|-|~]"),
            "Сменить каталог (alias: sl, cd)",
            cmd("Get-Content [-Head|-Tail]"),
            "Показать файл (gc, cat, type; -n номера строк)",
            cmd("Select-String <текст> [путь]"),
            "Параллельный поиск текста и в потоке (sls, grep)",
            cmd("Find-File <шаблон> [путь]"),
            "Параллельный поиск файлов (find, fd)",
            cmd("New-Item / Remove-Item"),
            "Создать / удалить файл или папку (ni, ri, cp, mv, touch)",
            cmd("Test-Path / Get-Item / tree"),
            "Проверка пути, свойства и дерево каталогов",
            sec("> ПЕРЕМЕННЫЕ И УПРАВЛЕНИЕ"),
            cmd("$env:VAR = 'значение'"),
            "Установка и чтение переменных ($env:VAR, $PWD, $HOME, $?)",
            cmd("Get-Date / Get-Command"),
            "Текущее время / поиск команды (gcm, which)",
            cmd("Get-History / Clear-Host"),
            "История команд / очистка экрана (Ctrl+L)",
            cmd("ps-exec <команда>"),
            "Выполнить в классическом powershell.exe",
            cmd("Tab / Стрелки / Esc"),
            "Живые подсказки (EN/CZ/RU), стрелки, Ctrl+Space",
            cmd("AltGr + |\\@#{}[]"),
            "Полная поддержка чешской раскладки",
            cmd("exit / quit"),
            "Выйти из оболочки",
            sec("> СОВМЕСТИМОСТЬ С POWERSHELL"),
            "Неизвестные командлеты (Verb-Noun), скрипты .ps1 и блоки { ... } автоматически запускаются через powershell.exe -NoProfile.",
        ),
    }
}

fn clean_win_path(p: &str) -> String {
    p.strip_prefix(r"\\?\").unwrap_or(p).to_string()
}
