use std::collections::HashSet;
use std::env;
use std::ffi::{c_void, OsStr};
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr;
use std::time::Instant;

const SW_SHOWNORMAL: i32 = 1;
const WAIT_OBJECT_0: u32 = 0;
const WAIT_TIMEOUT: u32 = 0x0000_0102;
const WAIT_FAILED: u32 = 0xFFFF_FFFF;

#[link(name = "user32")]
extern "system" {
    #[allow(non_snake_case)]
    fn WaitForInputIdle(hProcess: *mut c_void, dwMilliseconds: u32) -> u32;
}

#[link(name = "shell32")]
extern "system" {
    #[allow(non_snake_case)]
    fn ShellExecuteW(
        hwnd: *mut c_void,
        lpOperation: *const u16,
        lpFile: *const u16,
        lpParameters: *const u16,
        lpDirectory: *const u16,
        nShowCmd: i32,
    ) -> isize;
}

#[derive(Debug, Clone)]
struct AppEntry {
    name: String,
    path: PathBuf,
}

#[derive(Debug, PartialEq)]
struct Stats {
    min: f64,
    median: f64,
    avg: f64,
    max: f64,
}

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn collect_dir(dir: &Path, seen: &mut HashSet<String>, out: &mut Vec<AppEntry>) {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_dir(&path, seen, out);
            continue;
        }

        let ext = match path.extension().and_then(|e| e.to_str()) {
            Some(e) => e.to_ascii_lowercase(),
            None => continue,
        };
        if ext != "lnk" && ext != "exe" {
            continue;
        }

        let stem = match path.file_stem().and_then(|s| s.to_str()) {
            Some(s) if !s.trim().is_empty() => s.trim().to_string(),
            _ => continue,
        };

        let key = stem.to_lowercase();
        if seen.insert(key) {
            out.push(AppEntry { name: stem, path });
        }
    }
}

fn index_apps() -> (Vec<AppEntry>, f64) {
    let start = Instant::now();
    let mut dirs = Vec::new();

    if let Ok(appdata) = env::var("APPDATA") {
        dirs.push(PathBuf::from(appdata).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    dirs.push(PathBuf::from("C:\\ProgramData\\Microsoft\\Windows\\Start Menu\\Programs"));
    if let Ok(profile) = env::var("USERPROFILE") {
        dirs.push(PathBuf::from(profile).join("Desktop"));
    }

    let mut seen = HashSet::new();
    let mut apps = Vec::new();
    for dir in &dirs {
        collect_dir(dir, &mut seen, &mut apps);
    }

    apps.sort_by_key(|a| a.name.to_lowercase());
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    (apps, elapsed_ms)
}

fn score_match(name: &str, query: &str) -> Option<i32> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Some(0);
    }
    let n = name.to_lowercase();
    let extra = n.len().saturating_sub(q.len()).min(100) as i32;

    if n == q {
        return Some(1000);
    }
    if n.starts_with(&q) {
        return Some(800 - extra);
    }
    if let Some(pos) = n.find(&q) {
        let pos_pen = (pos.min(100)) as i32;
        return Some(600 - pos_pen - extra);
    }

    // Ordered subsequence match
    let q_chars: Vec<char> = q.chars().collect();
    let mut qi = 0usize;
    let mut first_pos: Option<usize> = None;
    let mut last_pos = 0usize;

    for (ni, ch) in n.chars().enumerate() {
        if qi < q_chars.len() && ch == q_chars[qi] {
            if first_pos.is_none() {
                first_pos = Some(ni);
            }
            last_pos = ni;
            qi += 1;
        }
    }

    if qi == q_chars.len() {
        let span = last_pos.saturating_sub(first_pos.unwrap_or(0)).min(100) as i32;
        Some(400 - span - extra)
    } else {
        None
    }
}

fn rank_apps<'a>(apps: &'a [AppEntry], query: &str) -> Vec<(i32, &'a AppEntry)> {
    let mut matches: Vec<(i32, &'a AppEntry)> = apps
        .iter()
        .filter_map(|app| score_match(&app.name, query).map(|s| (s, app)))
        .collect();
    matches.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.to_lowercase().cmp(&b.1.name.to_lowercase())));
    matches
}

fn compute_stats(values: &[f64]) -> Option<Stats> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let len = sorted.len();
    let median = if len % 2 == 1 {
        sorted[len / 2]
    } else {
        (sorted[len / 2 - 1] + sorted[len / 2]) / 2.0
    };
    let avg = sorted.iter().sum::<f64>() / len as f64;
    Some(Stats {
        min: sorted[0],
        median,
        avg,
        max: sorted[len - 1],
    })
}

fn launch_via_shell(path: &Path) -> Result<f64, isize> {
    let op = to_wide("open");
    let file = to_wide(&path.to_string_lossy());
    let start = Instant::now();
    let result = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            ptr::null(),
            ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    if result > 32 {
        Ok(elapsed_ms)
    } else {
        Err(result)
    }
}

fn cmd_list(args: &[String]) {
    let mut show_all = false;
    let mut filter_parts = Vec::new();
    for arg in args {
        if arg == "--all" {
            show_all = true;
        } else {
            filter_parts.push(arg.as_str());
        }
    }
    let filter = filter_parts.join(" ");

    let (apps, scan_ms) = index_apps();
    println!("Naindexováno {} položek za {:.2} ms", apps.len(), scan_ms);

    let matches = if filter.is_empty() {
        apps.iter().map(|a| (0, a)).collect::<Vec<_>>()
    } else {
        rank_apps(&apps, &filter)
    };

    if matches.is_empty() {
        println!("Žádná shoda pro '{}'.", filter);
        return;
    }

    let limit = if show_all { matches.len() } else { 40.min(matches.len()) };
    for (_, app) in matches.iter().take(limit) {
        println!("  {}  ->  {}", app.name, app.path.display());
    }
    if matches.len() > limit {
        println!("... zobrazeno {} z {} (použij --all pro celý seznam)", limit, matches.len());
    }
}

fn cmd_run(args: &[String]) -> i32 {
    let mut dry_run = false;
    let mut query_parts = Vec::new();
    for arg in args {
        if arg == "--dry-run" {
            dry_run = true;
        } else {
            query_parts.push(arg.as_str());
        }
    }
    let query = query_parts.join(" ");
    if query.is_empty() {
        eprintln!("Chybí dotaz. Použití: fastlaunch run <nazev> [--dry-run]");
        return 1;
    }

    let (apps, scan_ms) = index_apps();
    let matches = rank_apps(&apps, &query);
    if matches.is_empty() {
        eprintln!("Žádná aplikace nenalezena pro '{}' (index {:.2} ms).", query, scan_ms);
        return 1;
    }

    if dry_run {
        println!("Top kandidáti pro '{}' (index {:.2} ms, {} položek):", query, scan_ms, apps.len());
        for (score, app) in matches.iter().take(5) {
            println!("  [{:>4}] {}  ->  {}", score, app.name, app.path.display());
        }
        return 0;
    }

    let (score, best) = matches[0];
    match launch_via_shell(&best.path) {
        Ok(dispatch_ms) => {
            println!(
                "Spuštěno: {} [skóre {}] -> {} (index {:.2} ms, dispatch {:.2} ms)",
                best.name,
                score,
                best.path.display(),
                scan_ms,
                dispatch_ms
            );
            0
        }
        Err(code) => {
            eprintln!("ShellExecuteW selhalo s kódem {} pro {}", code, best.path.display());
            1
        }
    }
}

fn cmd_bench(args: &[String]) -> i32 {
    let mut runs: usize = 3;
    let mut close_after = false;
    let mut timeout_ms: u32 = 15_000;
    let mut target: Option<String> = None;
    let mut target_args: Vec<String> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--" => {
                target_args.extend(args[i + 1..].iter().cloned());
                break;
            }
            "--runs" => {
                i += 1;
                match args.get(i).and_then(|v| v.parse::<usize>().ok()) {
                    Some(n) if n > 0 => runs = n,
                    _ => {
                        eprintln!("Neplatná hodnota pro --runs (zadej kladné číslo).");
                        return 1;
                    }
                }
            }
            "--timeout" => {
                i += 1;
                match args.get(i).and_then(|v| v.parse::<u32>().ok()) {
                    Some(t) => timeout_ms = t,
                    None => {
                        eprintln!("Neplatná hodnota pro --timeout (ms).");
                        return 1;
                    }
                }
            }
            "--close" => {
                close_after = true;
            }
            other if target.is_none() => {
                target = Some(other.to_string());
            }
            other => {
                target_args.push(other.to_string());
            }
        }
        i += 1;
    }

    let target = match target {
        Some(t) => t,
        None => {
            eprintln!("Chybí cíl. Použití: fastlaunch bench <cesta> [--runs N] [--close] [--timeout MS] [-- <args>...]");
            return 1;
        }
    };

    println!("Benchmark: {} (běhy: {}, timeout: {} ms)", target, runs, timeout_ms);
    let mut spawn_times = Vec::new();
    let mut ready_times = Vec::new();
    let mut exit_times = Vec::new();

    for run in 1..=runs {
        let start = Instant::now();
        let mut child = match Command::new(&target).args(&target_args).spawn() {
            Ok(c) => c,
            Err(e) => {
                eprintln!("  běh {}/{}: chyba spuštění: {}", run, runs, e);
                return 1;
            }
        };
        let spawn_ms = start.elapsed().as_secs_f64() * 1000.0;
        spawn_times.push(spawn_ms);

        let wait_res = unsafe { WaitForInputIdle(child.as_raw_handle() as *mut c_void, timeout_ms) };
        match wait_res {
            WAIT_OBJECT_0 => {
                let ready_ms = start.elapsed().as_secs_f64() * 1000.0;
                ready_times.push(ready_ms);
                println!("  běh {}/{}: spawn {:.2} ms | ready (GUI idle) {:.2} ms", run, runs, spawn_ms, ready_ms);
            }
            WAIT_TIMEOUT => {
                println!("  běh {}/{}: spawn {:.2} ms | timeout po {} ms", run, runs, spawn_ms, timeout_ms);
            }
            WAIT_FAILED => {
                match child.try_wait() {
                    Ok(Some(_)) => {
                        let exit_ms = start.elapsed().as_secs_f64() * 1000.0;
                        exit_times.push(exit_ms);
                        println!("  běh {}/{}: spawn {:.2} ms | ukončeno (non-GUI) {:.2} ms", run, runs, spawn_ms, exit_ms);
                    }
                    Ok(None) => {
                        let _ = child.wait();
                        let exit_ms = start.elapsed().as_secs_f64() * 1000.0;
                        exit_times.push(exit_ms);
                        println!("  běh {}/{}: spawn {:.2} ms | exit (non-GUI) {:.2} ms", run, runs, spawn_ms, exit_ms);
                    }
                    Err(e) => {
                        println!("  běh {}/{}: spawn {:.2} ms | chyba wait: {}", run, runs, spawn_ms, e);
                    }
                }
            }
            code => {
                println!("  běh {}/{}: spawn {:.2} ms | WaitForInputIdle kód {}", run, runs, spawn_ms, code);
            }
        }

        if close_after {
            if let Ok(None) = child.try_wait() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    if let Some(s) = compute_stats(&spawn_times) {
        println!(
            "Souhrn spawn:  min {:.2} ms | median {:.2} ms | avg {:.2} ms | max {:.2} ms",
            s.min, s.median, s.avg, s.max
        );
    }
    if let Some(s) = compute_stats(&ready_times) {
        println!(
            "Souhrn ready:  min {:.2} ms | median {:.2} ms | avg {:.2} ms | max {:.2} ms",
            s.min, s.median, s.avg, s.max
        );
    }
    if let Some(s) = compute_stats(&exit_times) {
        println!(
            "Souhrn exit:   min {:.2} ms | median {:.2} ms | avg {:.2} ms | max {:.2} ms",
            s.min, s.median, s.avg, s.max
        );
    }
    0
}

fn print_help() {
    println!(
        "fastlaunch 0.1.0 — rychlý Rust spouštěč a benchmarker startu aplikací

Použití:
  fastlaunch list [filtr] [--all]
      Naindexuje zástupce ze Start Menu a Plochy (max 40 výsledků bez --all).

  fastlaunch run <dotaz> [--dry-run]
      Najde nejlepší shodu a spustí ji přes Win32 ShellExecuteW.
      S --dry-run vypíše top 5 kandidátů bez spuštění.

  fastlaunch bench <cesta> [--runs N] [--close] [--timeout MS] [-- <args>...]
      Změří čas spuštění (spawn) a u GUI aplikací i WaitForInputIdle (ready).
      Výchozí: --runs 3, --timeout 15000."
    );
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        print_help();
        return;
    }

    let code = match args[0].as_str() {
        "list" => {
            cmd_list(&args[1..]);
            0
        }
        "run" => cmd_run(&args[1..]),
        "bench" => cmd_bench(&args[1..]),
        other => {
            eprintln!("Neznámý příkaz: '{}'\n", other);
            print_help();
            1
        }
    };

    if code != 0 {
        std::process::exit(code);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_match_ordering() {
        let exact = score_match("Chrome", "chrome").unwrap();
        let prefix = score_match("Chrome Canary", "chrome").unwrap();
        let substring = score_match("Google Chrome", "chrome").unwrap();
        let subseq = score_match("C_h_r_o_m_e", "chrome").unwrap();
        let none = score_match("Firefox", "chrome");

        assert!(exact > prefix, "exact ({exact}) should beat prefix ({prefix})");
        assert!(prefix > substring, "prefix ({prefix}) should beat substring ({substring})");
        assert!(substring > subseq, "substring ({substring}) should beat subseq ({subseq})");
        assert!(none.is_none());
    }

    #[test]
    fn compute_stats_odd_and_even() {
        assert_eq!(compute_stats(&[]), None);

        let odd = compute_stats(&[30.0, 10.0, 20.0]).unwrap();
        assert_eq!(odd.min, 10.0);
        assert_eq!(odd.median, 20.0);
        assert_eq!(odd.avg, 20.0);
        assert_eq!(odd.max, 30.0);

        let even = compute_stats(&[40.0, 10.0, 30.0, 20.0]).unwrap();
        assert_eq!(even.min, 10.0);
        assert_eq!(even.median, 25.0);
        assert_eq!(even.avg, 25.0);
        assert_eq!(even.max, 40.0);
    }
}
