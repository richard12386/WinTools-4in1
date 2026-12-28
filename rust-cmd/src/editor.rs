use std::collections::HashSet;
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::sync::{Arc, RwLock};

use crate::builtins::BUILTIN_NAMES;
use crate::suggest::{compute_suggestions, ItemKind, SuggestionItem, SuggestionResult};
use crate::term::{self, bg, bold, fg, reset, Theme};

const KEY_EVENT: u16 = 0x0001;

const ENABLE_PROCESSED_INPUT: u32 = 0x0001;
const ENABLE_LINE_INPUT: u32 = 0x0002;
const ENABLE_ECHO_INPUT: u32 = 0x0004;

const RIGHT_ALT_PRESSED: u32 = 0x0001;
const RIGHT_CTRL_PRESSED: u32 = 0x0004;
const LEFT_CTRL_PRESSED: u32 = 0x0008;
const SHIFT_PRESSED: u32 = 0x0010;

const VK_BACK: u16 = 0x08;
const VK_TAB: u16 = 0x09;
const VK_RETURN: u16 = 0x0D;
const VK_ESCAPE: u16 = 0x1B;
const VK_SPACE: u16 = 0x20;
const VK_END: u16 = 0x23;
const VK_HOME: u16 = 0x24;
const VK_LEFT: u16 = 0x25;
const VK_UP: u16 = 0x26;
const VK_RIGHT: u16 = 0x27;
const VK_DOWN: u16 = 0x28;
const VK_DELETE: u16 = 0x2E;

#[repr(C)]
#[derive(Clone, Copy)]
struct KeyEventRecord {
    key_down: i32,
    repeat_count: u16,
    virtual_key_code: u16,
    virtual_scan_code: u16,
    unicode_char: u16,
    control_key_state: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct InputRecord {
    event_type: u16,
    _pad: u16,
    event: [u32; 4], // KEY_EVENT_RECORD is 16 bytes
}

#[link(name = "kernel32")]
extern "system" {
    fn ReadConsoleInputW(
        h_console_input: *mut core::ffi::c_void,
        lp_buffer: *mut InputRecord,
        n_length: u32,
        lp_number_of_events_read: *mut u32,
    ) -> i32;
}

impl InputRecord {
    fn as_key_event(&self) -> Option<KeyEventRecord> {
        if self.event_type != KEY_EVENT {
            return None;
        }
        unsafe {
            let ptr = self.event.as_ptr() as *const KeyEventRecord;
            Some(*ptr)
        }
    }
}

struct ConsoleModeGuard {
    handle: *mut core::ffi::c_void,
    original_mode: u32,
}

impl ConsoleModeGuard {
    fn enter_raw() -> Option<Self> {
        unsafe {
            let handle = term::GetStdHandle(term::STD_INPUT_HANDLE);
            if handle.is_null() {
                return None;
            }
            let mut mode: u32 = 0;
            if term::GetConsoleMode(handle, &mut mode) == 0 {
                return None;
            }
            let raw = mode & !(ENABLE_LINE_INPUT | ENABLE_ECHO_INPUT | ENABLE_PROCESSED_INPUT);
            let _ = term::SetConsoleMode(handle, raw);
            Some(Self {
                handle,
                original_mode: mode,
            })
        }
    }
}

impl Drop for ConsoleModeGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = term::SetConsoleMode(self.handle, self.original_mode);
        }
    }
}

pub enum ReadResult {
    Line(String),
    Eof,
    Interrupted,
    ClearScreen,
}

pub fn read_line(
    prompt: &str,
    history: &[String],
    path_cache: &Arc<RwLock<HashSet<String>>>,
    theme: &Theme,
    is_admin: bool,
) -> ReadResult {
    if !term::is_interactive() {
        print!("{}", prompt);
        let _ = io::stdout().flush();
        let mut line = String::new();
        return match io::stdin().lock().read_line(&mut line) {
            Ok(0) => ReadResult::Eof,
            Ok(_) => ReadResult::Line(line.trim_end_matches(&['\r', '\n'][..]).to_string()),
            Err(_) => ReadResult::Eof,
        };
    }

    let Some(guard) = ConsoleModeGuard::enter_raw() else {
        print!("{}", prompt);
        let _ = io::stdout().flush();
        let mut line = String::new();
        return match io::stdin().lock().read_line(&mut line) {
            Ok(0) => ReadResult::Eof,
            Ok(_) => ReadResult::Line(line.trim_end_matches(&['\r', '\n'][..]).to_string()),
            Err(_) => ReadResult::Eof,
        };
    };

    let mut buf: Vec<char> = Vec::new();
    let mut cursor: usize = 0;
    let mut hist_idx: Option<usize> = None;
    let mut draft = String::new();
    let mut pending_high_surrogate: Option<u16> = None;
    let mut menu_dismissed = false;
    let mut force_empty_menu = false;
    let mut selected: Option<usize> = None;

    let mut current_sugg = compute_current_sugg(
        &buf,
        cursor,
        history,
        path_cache,
        is_admin,
        menu_dismissed,
        force_empty_menu,
    );

    render_frame(
        prompt,
        &buf,
        cursor,
        history,
        path_cache,
        theme,
        is_admin,
        &current_sugg,
        selected,
        menu_dismissed,
        force_empty_menu,
    );

    loop {
        let mut record = InputRecord {
            event_type: 0,
            _pad: 0,
            event: [0; 4],
        };
        let mut read_count: u32 = 0;
        let ok = unsafe { ReadConsoleInputW(guard.handle, &mut record, 1, &mut read_count) };
        if ok == 0 || read_count == 0 {
            continue;
        }

        let Some(key) = record.as_key_event() else {
            continue;
        };
        if key.key_down == 0 {
            continue;
        }

        // CRITICAL Czech keyboard guard: AltGr sets RIGHT_ALT_PRESSED | LEFT_CTRL_PRESSED.
        let ctrl_state = key.control_key_state;
        let is_ctrl = (ctrl_state & (LEFT_CTRL_PRESSED | RIGHT_CTRL_PRESSED)) != 0
            && (ctrl_state & RIGHT_ALT_PRESSED) == 0;
        let is_shift = (ctrl_state & SHIFT_PRESSED) != 0;

        let vk = key.virtual_key_code;
        let u = key.unicode_char;

        if is_ctrl {
            match vk {
                0x43 => {
                    // Ctrl+C
                    print!("\x1B[J\n");
                    let _ = io::stdout().flush();
                    return ReadResult::Interrupted;
                }
                0x44 => {
                    // Ctrl+D
                    if buf.is_empty() {
                        print!("\x1B[J\n");
                        let _ = io::stdout().flush();
                        return ReadResult::Eof;
                    }
                }
                0x55 => {
                    // Ctrl+U: clear line
                    buf.clear();
                    cursor = 0;
                    hist_idx = None;
                    menu_dismissed = false;
                    force_empty_menu = false;
                    selected = None;
                    current_sugg = compute_current_sugg(
                        &buf,
                        cursor,
                        history,
                        path_cache,
                        is_admin,
                        menu_dismissed,
                        force_empty_menu,
                    );
                    render_frame(
                        prompt,
                        &buf,
                        cursor,
                        history,
                        path_cache,
                        theme,
                        is_admin,
                        &current_sugg,
                        selected,
                        menu_dismissed,
                        force_empty_menu,
                    );
                    continue;
                }
                0x4C => {
                    // Ctrl+L: clear screen
                    return ReadResult::ClearScreen;
                }
                VK_SPACE => {
                    // Ctrl+Space: toggle / force open suggestions menu
                    if !menu_dismissed && (force_empty_menu || !current_sugg.items.is_empty()) {
                        menu_dismissed = true;
                        force_empty_menu = false;
                        selected = None;
                    } else {
                        menu_dismissed = false;
                        force_empty_menu = true;
                        selected = None;
                    }
                    current_sugg = compute_current_sugg(
                        &buf,
                        cursor,
                        history,
                        path_cache,
                        is_admin,
                        menu_dismissed,
                        force_empty_menu,
                    );
                    render_frame(
                        prompt,
                        &buf,
                        cursor,
                        history,
                        path_cache,
                        theme,
                        is_admin,
                        &current_sugg,
                        selected,
                        menu_dismissed,
                        force_empty_menu,
                    );
                    continue;
                }
                _ => {}
            }
        }

        match vk {
            VK_ESCAPE => {
                menu_dismissed = true;
                force_empty_menu = false;
                selected = None;
                current_sugg = SuggestionResult::default();
                render_frame(
                    prompt,
                    &buf,
                    cursor,
                    history,
                    path_cache,
                    theme,
                    is_admin,
                    &current_sugg,
                    selected,
                    menu_dismissed,
                    force_empty_menu,
                );
            }
            VK_RETURN => {
                // If user actively picked an item from the menu with arrows, insert it safely first.
                if !menu_dismissed {
                    if let Some(idx) = selected {
                        if let Some(item) = current_sugg.items.get(idx).cloned() {
                            apply_item(&mut buf, &mut cursor, &item);
                            hist_idx = None;
                            selected = None;
                            force_empty_menu = false;
                            current_sugg = compute_current_sugg(
                                &buf,
                                cursor,
                                history,
                                path_cache,
                                is_admin,
                                menu_dismissed,
                                force_empty_menu,
                            );
                            render_frame(
                                prompt,
                                &buf,
                                cursor,
                                history,
                                path_cache,
                                theme,
                                is_admin,
                                &current_sugg,
                                selected,
                                menu_dismissed,
                                force_empty_menu,
                            );
                            continue;
                        }
                    }
                }

                // Clear popup menu cleanly before running command
                let line: String = buf.iter().collect();
                let highlighted = highlight_line(&line, path_cache, theme);
                print!("\r\x1B[2K{}{}\x1B[J\n", prompt, highlighted);
                let _ = io::stdout().flush();
                return ReadResult::Line(line);
            }
            VK_BACK => {
                if cursor > 0 {
                    buf.remove(cursor - 1);
                    cursor -= 1;
                    hist_idx = None;
                    menu_dismissed = false;
                    force_empty_menu = false;
                    selected = None;
                    current_sugg = compute_current_sugg(
                        &buf,
                        cursor,
                        history,
                        path_cache,
                        is_admin,
                        menu_dismissed,
                        force_empty_menu,
                    );
                    render_frame(
                        prompt,
                        &buf,
                        cursor,
                        history,
                        path_cache,
                        theme,
                        is_admin,
                        &current_sugg,
                        selected,
                        menu_dismissed,
                        force_empty_menu,
                    );
                }
            }
            VK_DELETE => {
                if cursor < buf.len() {
                    buf.remove(cursor);
                    hist_idx = None;
                    menu_dismissed = false;
                    force_empty_menu = false;
                    selected = None;
                    current_sugg = compute_current_sugg(
                        &buf,
                        cursor,
                        history,
                        path_cache,
                        is_admin,
                        menu_dismissed,
                        force_empty_menu,
                    );
                    render_frame(
                        prompt,
                        &buf,
                        cursor,
                        history,
                        path_cache,
                        theme,
                        is_admin,
                        &current_sugg,
                        selected,
                        menu_dismissed,
                        force_empty_menu,
                    );
                }
            }
            VK_LEFT => {
                if cursor > 0 {
                    cursor -= 1;
                    selected = None;
                    current_sugg = compute_current_sugg(
                        &buf,
                        cursor,
                        history,
                        path_cache,
                        is_admin,
                        menu_dismissed,
                        force_empty_menu,
                    );
                    render_frame(
                        prompt,
                        &buf,
                        cursor,
                        history,
                        path_cache,
                        theme,
                        is_admin,
                        &current_sugg,
                        selected,
                        menu_dismissed,
                        force_empty_menu,
                    );
                }
            }
            VK_RIGHT => {
                if cursor < buf.len() {
                    cursor += 1;
                    selected = None;
                    current_sugg = compute_current_sugg(
                        &buf,
                        cursor,
                        history,
                        path_cache,
                        is_admin,
                        menu_dismissed,
                        force_empty_menu,
                    );
                    render_frame(
                        prompt,
                        &buf,
                        cursor,
                        history,
                        path_cache,
                        theme,
                        is_admin,
                        &current_sugg,
                        selected,
                        menu_dismissed,
                        force_empty_menu,
                    );
                } else if !menu_dismissed {
                    if let Some(idx) = selected {
                        if let Some(item) = current_sugg.items.get(idx).cloned() {
                            apply_item(&mut buf, &mut cursor, &item);
                            selected = None;
                            force_empty_menu = false;
                            current_sugg = compute_current_sugg(
                                &buf,
                                cursor,
                                history,
                                path_cache,
                                is_admin,
                                menu_dismissed,
                                force_empty_menu,
                            );
                            render_frame(
                                prompt,
                                &buf,
                                cursor,
                                history,
                                path_cache,
                                theme,
                                is_admin,
                                &current_sugg,
                                selected,
                                menu_dismissed,
                                force_empty_menu,
                            );
                            continue;
                        }
                    }
                    if let Some(ghost) =
                        compute_ghost_suffix(&buf, cursor, history, &current_sugg, selected)
                    {
                        buf.extend(ghost.chars());
                        cursor = buf.len();
                        selected = None;
                        current_sugg = compute_current_sugg(
                            &buf,
                            cursor,
                            history,
                            path_cache,
                            is_admin,
                            menu_dismissed,
                            force_empty_menu,
                        );
                        render_frame(
                            prompt,
                            &buf,
                            cursor,
                            history,
                            path_cache,
                            theme,
                            is_admin,
                            &current_sugg,
                            selected,
                            menu_dismissed,
                            force_empty_menu,
                        );
                    }
                }
            }
            VK_HOME => {
                cursor = 0;
                selected = None;
                current_sugg = compute_current_sugg(
                    &buf,
                    cursor,
                    history,
                    path_cache,
                    is_admin,
                    menu_dismissed,
                    force_empty_menu,
                );
                render_frame(
                    prompt,
                    &buf,
                    cursor,
                    history,
                    path_cache,
                    theme,
                    is_admin,
                    &current_sugg,
                    selected,
                    menu_dismissed,
                    force_empty_menu,
                );
            }
            VK_END => {
                if cursor < buf.len() {
                    cursor = buf.len();
                    selected = None;
                } else if !menu_dismissed {
                    if let Some(ghost) =
                        compute_ghost_suffix(&buf, cursor, history, &current_sugg, selected)
                    {
                        buf.extend(ghost.chars());
                        cursor = buf.len();
                        selected = None;
                    }
                }
                current_sugg = compute_current_sugg(
                    &buf,
                    cursor,
                    history,
                    path_cache,
                    is_admin,
                    menu_dismissed,
                    force_empty_menu,
                );
                render_frame(
                    prompt,
                    &buf,
                    cursor,
                    history,
                    path_cache,
                    theme,
                    is_admin,
                    &current_sugg,
                    selected,
                    menu_dismissed,
                    force_empty_menu,
                );
            }
            VK_UP => {
                // If navigating inside the live suggestion dropdown, move selection up
                if !menu_dismissed && selected.is_some() {
                    selected = match selected {
                        Some(0) => None,
                        Some(i) => Some(i - 1),
                        None => None,
                    };
                    render_frame(
                        prompt,
                        &buf,
                        cursor,
                        history,
                        path_cache,
                        theme,
                        is_admin,
                        &current_sugg,
                        selected,
                        menu_dismissed,
                        force_empty_menu,
                    );
                    continue;
                }

                // Otherwise browse command history backwards
                if history.is_empty() {
                    continue;
                }
                match hist_idx {
                    None => {
                        draft = buf.iter().collect();
                        let idx = history.len() - 1;
                        hist_idx = Some(idx);
                        buf = history[idx].chars().collect();
                        cursor = buf.len();
                    }
                    Some(0) => {}
                    Some(idx) => {
                        let next = idx - 1;
                        hist_idx = Some(next);
                        buf = history[next].chars().collect();
                        cursor = buf.len();
                    }
                }
                menu_dismissed = true;
                force_empty_menu = false;
                selected = None;
                current_sugg = SuggestionResult::default();
                render_frame(
                    prompt,
                    &buf,
                    cursor,
                    history,
                    path_cache,
                    theme,
                    is_admin,
                    &current_sugg,
                    selected,
                    menu_dismissed,
                    force_empty_menu,
                );
            }
            VK_DOWN => {
                // If browsing history, step forward in history
                if let Some(idx) = hist_idx {
                    if idx + 1 < history.len() {
                        let next = idx + 1;
                        hist_idx = Some(next);
                        buf = history[next].chars().collect();
                        cursor = buf.len();
                    } else {
                        hist_idx = None;
                        buf = draft.chars().collect();
                        cursor = buf.len();
                    }
                    menu_dismissed = true;
                    selected = None;
                    current_sugg = SuggestionResult::default();
                    render_frame(
                        prompt,
                        &buf,
                        cursor,
                        history,
                        path_cache,
                        theme,
                        is_admin,
                        &current_sugg,
                        selected,
                        menu_dismissed,
                        force_empty_menu,
                    );
                    continue;
                }

                // Otherwise move selection down in the live suggestion menu
                if !menu_dismissed && !current_sugg.items.is_empty() {
                    let count = current_sugg.items.len();
                    selected = match selected {
                        None => Some(0),
                        Some(i) => Some((i + 1) % count),
                    };
                    render_frame(
                        prompt,
                        &buf,
                        cursor,
                        history,
                        path_cache,
                        theme,
                        is_admin,
                        &current_sugg,
                        selected,
                        menu_dismissed,
                        force_empty_menu,
                    );
                }
            }
            VK_TAB => {
                if buf.is_empty() && (!force_empty_menu || menu_dismissed) {
                    menu_dismissed = false;
                    force_empty_menu = true;
                    selected = Some(0);
                    current_sugg = compute_current_sugg(
                        &buf,
                        cursor,
                        history,
                        path_cache,
                        is_admin,
                        menu_dismissed,
                        force_empty_menu,
                    );
                    render_frame(
                        prompt,
                        &buf,
                        cursor,
                        history,
                        path_cache,
                        theme,
                        is_admin,
                        &current_sugg,
                        selected,
                        menu_dismissed,
                        force_empty_menu,
                    );
                    continue;
                }

                if menu_dismissed {
                    menu_dismissed = false;
                    selected = None;
                    current_sugg = compute_current_sugg(
                        &buf,
                        cursor,
                        history,
                        path_cache,
                        is_admin,
                        menu_dismissed,
                        force_empty_menu,
                    );
                    render_frame(
                        prompt,
                        &buf,
                        cursor,
                        history,
                        path_cache,
                        theme,
                        is_admin,
                        &current_sugg,
                        selected,
                        menu_dismissed,
                        force_empty_menu,
                    );
                    continue;
                }

                if !current_sugg.items.is_empty() {
                    if is_shift {
                        let count = current_sugg.items.len();
                        selected = match selected {
                            None | Some(0) => Some(count - 1),
                            Some(i) => Some(i - 1),
                        };
                        render_frame(
                            prompt,
                            &buf,
                            cursor,
                            history,
                            path_cache,
                            theme,
                            is_admin,
                            &current_sugg,
                            selected,
                            menu_dismissed,
                            force_empty_menu,
                        );
                    } else {
                        let idx = selected.unwrap_or(0).min(current_sugg.items.len() - 1);
                        let item = current_sugg.items[idx].clone();
                        apply_item(&mut buf, &mut cursor, &item);
                        hist_idx = None;
                        selected = None;
                        force_empty_menu = false;
                        current_sugg = compute_current_sugg(
                            &buf,
                            cursor,
                            history,
                            path_cache,
                            is_admin,
                            menu_dismissed,
                            force_empty_menu,
                        );
                        render_frame(
                            prompt,
                            &buf,
                            cursor,
                            history,
                            path_cache,
                            theme,
                            is_admin,
                            &current_sugg,
                            selected,
                            menu_dismissed,
                            force_empty_menu,
                        );
                    }
                }
            }
            _ => {
                if u == 0 || is_ctrl {
                    continue;
                }
                // Decode UTF-16 surrogates for emoji / non-BMP chars
                let ch = if (0xD800..=0xDBFF).contains(&u) {
                    pending_high_surrogate = Some(u);
                    continue;
                } else if (0xDC00..=0xDFFF).contains(&u) {
                    if let Some(high) = pending_high_surrogate.take() {
                        let code =
                            0x10000 + (((high - 0xD800) as u32) << 10) + ((u - 0xDC00) as u32);
                        match char::from_u32(code) {
                            Some(c) => c,
                            None => continue,
                        }
                    } else {
                        continue;
                    }
                } else {
                    pending_high_surrogate = None;
                    match char::from_u32(u as u32) {
                        Some(c) if !c.is_control() => c,
                        _ => continue,
                    }
                };

                let repeat = key.repeat_count.max(1) as usize;
                for _ in 0..repeat {
                    buf.insert(cursor, ch);
                    cursor += 1;
                }
                hist_idx = None;
                menu_dismissed = false;
                force_empty_menu = false;
                selected = None;
                current_sugg = compute_current_sugg(
                    &buf,
                    cursor,
                    history,
                    path_cache,
                    is_admin,
                    menu_dismissed,
                    force_empty_menu,
                );
                render_frame(
                    prompt,
                    &buf,
                    cursor,
                    history,
                    path_cache,
                    theme,
                    is_admin,
                    &current_sugg,
                    selected,
                    menu_dismissed,
                    force_empty_menu,
                );
            }
        }
    }
}

fn compute_current_sugg(
    buf: &[char],
    cursor: usize,
    history: &[String],
    path_cache: &Arc<RwLock<HashSet<String>>>,
    is_admin: bool,
    menu_dismissed: bool,
    force_empty_menu: bool,
) -> SuggestionResult {
    if menu_dismissed {
        return SuggestionResult::default();
    }
    let line: String = buf.iter().collect();
    compute_suggestions(&line, cursor, history, path_cache, is_admin, force_empty_menu)
}

fn apply_item(buf: &mut Vec<char>, cursor: &mut usize, item: &SuggestionItem) {
    let after: String = buf[*cursor..].iter().collect();
    let mut replacement = item.replace_prefix.clone();

    // Place cursor inside empty quotes like `commit -m ""`
    let mut cursor_back = 0usize;
    if replacement.ends_with("\"\"") {
        cursor_back = 1;
    } else if after.is_empty() {
        let should_add_space = match item.kind {
            ItemKind::Builtin | ItemKind::Admin | ItemKind::External => {
                !matches!(
                    item.label.to_ascii_lowercase().as_str(),
                    "cls" | "clear" | "pwd" | "sys" | "sysinfo" | "whoami" | "ver" | "history" | "help" | "exit" | "quit" | "systeminfo" | "diskpart"
                )
            }
            ItemKind::Arg | ItemKind::File => !replacement.ends_with('\\') && !replacement.ends_with('/'),
            ItemKind::Dir | ItemKind::History | ItemKind::EnvVar => false,
        };
        if should_add_space && !replacement.ends_with(' ') {
            replacement.push(' ');
        }
    }

    let rep_chars: Vec<char> = replacement.chars().collect();
    let new_cursor = rep_chars.len().saturating_sub(cursor_back);
    let mut new_buf = rep_chars;
    new_buf.extend(after.chars());
    *buf = new_buf;
    *cursor = new_cursor;
}

fn compute_ghost_suffix(
    buf: &[char],
    cursor: usize,
    history: &[String],
    sugg: &SuggestionResult,
    selected: Option<usize>,
) -> Option<String> {
    if buf.is_empty() || cursor != buf.len() {
        return None;
    }
    let prefix: String = buf.iter().collect();
    let lower_prefix = prefix.to_ascii_lowercase();

    // 1) Prefer actively selected or top suggestion if it strictly extends current line
    let target_item = selected
        .and_then(|i| sugg.items.get(i))
        .or_else(|| sugg.items.first());
    if let Some(item) = target_item {
        if item.replace_prefix.chars().count() > buf.len()
            && item
                .replace_prefix
                .to_ascii_lowercase()
                .starts_with(&lower_prefix)
        {
            let suffix: String = item.replace_prefix.chars().skip(buf.len()).collect();
            if !suffix.is_empty() {
                return Some(suffix);
            }
        }
    }

    // 2) Fallback to history prefix match
    for entry in history.iter().rev() {
        if entry.chars().count() > buf.len()
            && entry.to_ascii_lowercase().starts_with(&lower_prefix)
        {
            let suffix: String = entry.chars().skip(buf.len()).collect();
            if !suffix.is_empty() {
                return Some(suffix);
            }
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn render_frame(
    prompt: &str,
    buf: &[char],
    cursor: usize,
    history: &[String],
    path_cache: &Arc<RwLock<HashSet<String>>>,
    theme: &Theme,
    is_admin: bool,
    sugg: &SuggestionResult,
    selected: Option<usize>,
    menu_dismissed: bool,
    force_empty_menu: bool,
) {
    let (term_cols, _) = term::terminal_size();
    let prompt_width = visual_width(prompt);
    let line: String = buf.iter().collect();
    let highlighted = highlight_line(&line, path_cache, theme);

    let ghost = if menu_dismissed {
        None
    } else {
        compute_ghost_suffix(buf, cursor, history, sugg, selected)
    };

    let empty_placeholder: Option<&str> = if buf.is_empty() && !force_empty_menu && !menu_dismissed {
        if is_admin {
            Some("[ADMIN] napis prikaz, ceske slovo (opravit, disk, sluzby) nebo Tab...")
        } else {
            Some("napis prikaz, ceske slovo (najit, smazat, sit, proces) nebo Tab...")
        }
    } else {
        None
    };

    let avail_after_buf = term_cols.saturating_sub(prompt_width + buf.len() + 1);
    let visible_ghost: Option<String> = ghost
        .or_else(|| empty_placeholder.map(|s| s.to_string()))
        .map(|g| truncate_chars(&g, avail_after_buf))
        .filter(|g| !g.is_empty());

    let mut out = String::with_capacity(512);
    // Hide cursor during frame update to prevent flicker
    out.push_str("\x1B[?25l");
    out.push_str("\r\x1B[2K");
    out.push_str(prompt);
    out.push_str(&highlighted);

    if let Some(ref g) = visible_ghost {
        out.push_str(&fg(theme.muted));
        out.push_str(g);
        out.push_str(reset());
    }

    // Clear everything below the input line
    out.push_str("\x1B[J");

    // Only draw popup menu if input fits on a single terminal line (prevents wrap desync)
    let mut drawn_rows = 0usize;
    let can_draw_menu = !menu_dismissed
        && (prompt_width + buf.len() + 1 < term_cols)
        && (sugg.hint.is_some() || !sugg.items.is_empty());

    if can_draw_menu {
        let max_row_width = term_cols.saturating_sub(2).max(20);

        // If an item is actively selected and has its own usage, show that usage on the hint bar
        let active_hint: Option<String> = selected
            .and_then(|i| sugg.items.get(i))
            .and_then(|it| {
                it.usage
                    .as_ref()
                    .map(|u| format!("Pouziti: {}  -  {}", u, it.desc))
            })
            .or_else(|| sugg.hint.clone());

        if let Some(ref hint_text) = active_hint {
            let truncated = truncate_chars(hint_text, max_row_width.saturating_sub(4));
            out.push_str("\r\n");
            out.push_str("  ");
            out.push_str(&fg(theme.accent));
            out.push_str("i ");
            out.push_str(reset());
            out.push_str(&fg(theme.text));
            out.push_str(&truncated);
            out.push_str(reset());
            drawn_rows += 1;
        }

        if !sugg.items.is_empty() {
            let max_label_len = sugg
                .items
                .iter()
                .map(|i| i.label.chars().count())
                .max()
                .unwrap_or(8)
                .clamp(8, 26);

            let sel_bg = (
                theme.border.0 / 2,
                theme.border.1 / 2,
                theme.border.2 / 2,
            );

            for (idx, item) in sugg.items.iter().enumerate() {
                let is_sel = selected == Some(idx);
                let (badge, badge_col) = kind_badge(item.kind, theme);
                let label_disp = truncate_chars(&item.label, max_label_len);
                let label_pad = max_label_len.saturating_sub(label_disp.chars().count());

                // Layout: "  > [cmd] label...  desc"
                // Prefix cols: 4 ("  ▸ ") + 5 ("[cmd]") + 1 (" ") + max_label_len + 2 ("  ")
                let fixed_cols = 4 + 5 + 1 + max_label_len + 2;
                let desc_budget = max_row_width.saturating_sub(fixed_cols);
                let desc_disp = truncate_chars(&item.desc, desc_budget);

                out.push_str("\r\n");
                if is_sel {
                    out.push_str(&bg(sel_bg));
                    out.push_str(&fg(theme.accent));
                    out.push_str(bold());
                    out.push_str("  > ");
                    out.push_str(reset());
                    out.push_str(&bg(sel_bg));
                    out.push_str(&fg(badge_col));
                    out.push_str(badge);
                    out.push(' ');
                    out.push_str(&fg(theme.text));
                    out.push_str(bold());
                    out.push_str(&label_disp);
                    for _ in 0..label_pad {
                        out.push(' ');
                    }
                    out.push_str(reset());
                    out.push_str(&bg(sel_bg));
                    out.push_str("  ");
                    out.push_str(&fg(theme.text));
                    out.push_str(&desc_disp);
                    out.push_str(reset());
                } else {
                    out.push_str("    ");
                    out.push_str(&fg(badge_col));
                    out.push_str(badge);
                    out.push(' ');
                    out.push_str(&fg(theme.text));
                    out.push_str(&label_disp);
                    for _ in 0..label_pad {
                        out.push(' ');
                    }
                    out.push_str("  ");
                    out.push_str(&fg(theme.muted));
                    out.push_str(&desc_disp);
                    out.push_str(reset());
                }
                drawn_rows += 1;
            }

            let footer = truncate_chars(
                "Sipky vybrat  |  Tab/Right doplnit  |  Enter vlozit/spustit  |  Esc skryt",
                max_row_width.saturating_sub(2),
            );
            out.push_str("\r\n  ");
            out.push_str(&fg(theme.muted));
            out.push_str(&footer);
            out.push_str(reset());
            drawn_rows += 1;
        }
    }

    // Move cursor back up to the input line and exact column
    if drawn_rows > 0 {
        out.push_str(&format!("\x1B[{}A", drawn_rows));
    }
    let target_col = prompt_width + cursor;
    out.push('\r');
    if target_col > 0 {
        out.push_str(&format!("\x1B[{}C", target_col));
    }

    // Show cursor again
    out.push_str("\x1B[?25h");

    let mut stdout = io::stdout().lock();
    let _ = stdout.write_all(out.as_bytes());
    let _ = stdout.flush();
}

fn kind_badge(kind: ItemKind, theme: &Theme) -> (&'static str, (u8, u8, u8)) {
    match kind {
        ItemKind::History => ("[hst]", theme.secondary),
        ItemKind::Admin => ("[ADM]", theme.err),
        ItemKind::Builtin => ("[cmd]", theme.ok),
        ItemKind::External => ("[app]", theme.accent),
        ItemKind::Arg => ("[arg]", theme.warn),
        ItemKind::Dir => ("[dir]", theme.dir),
        ItemKind::File => ("[fil]", theme.doc),
        ItemKind::EnvVar => ("[env]", theme.warn),
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let count = s.chars().count();
    if count <= max_chars {
        return s.to_string();
    }
    if max_chars <= 3 {
        return s.chars().take(max_chars).collect();
    }
    let mut out: String = s.chars().take(max_chars - 3).collect();
    out.push_str("...");
    out
}

fn visual_width(s: &str) -> usize {
    let mut width = 0usize;
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1B' && chars.peek() == Some(&'[') {
            chars.next();
            for c in chars.by_ref() {
                if ('@'..='~').contains(&c) {
                    break;
                }
            }
        } else {
            width += 1;
        }
    }
    width
}

pub fn highlight_line(
    line: &str,
    path_cache: &Arc<RwLock<HashSet<String>>>,
    theme: &Theme,
) -> String {
    let mut out = String::with_capacity(line.len() + 32);
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    let mut expecting_cmd = true;
    let rst = reset();

    while i < chars.len() {
        let ch = chars[i];

        if ch.is_whitespace() {
            out.push(ch);
            i += 1;
            continue;
        }

        if (ch == '&' && i + 1 < chars.len() && chars[i + 1] == '&')
            || (ch == '|' && i + 1 < chars.len() && chars[i + 1] == '|')
        {
            out.push_str(&fg(theme.secondary));
            out.push(ch);
            out.push(chars[i + 1]);
            out.push_str(rst);
            expecting_cmd = true;
            i += 2;
            continue;
        }
        if ch == '|' || ch == ';' {
            out.push_str(&fg(theme.secondary));
            out.push(ch);
            out.push_str(rst);
            expecting_cmd = true;
            i += 1;
            continue;
        }
        if ch == '>' && i + 1 < chars.len() && chars[i + 1] == '>' {
            out.push_str(&fg(theme.secondary));
            out.push_str(">>");
            out.push_str(rst);
            i += 2;
            continue;
        }
        if ch == '>' || ch == '<' {
            out.push_str(&fg(theme.secondary));
            out.push(ch);
            out.push_str(rst);
            i += 1;
            continue;
        }

        if ch == '"' {
            let start = i;
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                i += 1;
            }
            if i < chars.len() {
                i += 1;
            }
            let seg: String = chars[start..i].iter().collect();
            out.push_str(&fg(theme.warn));
            out.push_str(&seg);
            out.push_str(rst);
            expecting_cmd = false;
            continue;
        }

        let start = i;
        while i < chars.len()
            && !chars[i].is_whitespace()
            && !matches!(chars[i], '|' | ';' | '>' | '<' | '"')
            && !(chars[i] == '&' && i + 1 < chars.len() && chars[i + 1] == '&')
        {
            i += 1;
        }
        let word: String = chars[start..i].iter().collect();

        if expecting_cmd {
            let valid = is_known_command(&word, path_cache);
            let color = if valid { theme.ok } else { theme.err };
            out.push_str(&fg(color));
            out.push_str(&word);
            out.push_str(rst);
            expecting_cmd = false;
        } else if word.starts_with('-')
            || (word.starts_with('/') && word.len() <= 4 && !word.contains('\\'))
        {
            out.push_str(&fg(theme.accent));
            out.push_str(&word);
            out.push_str(rst);
        } else if word.contains('%') {
            out.push_str(&highlight_env_in_word(&word, theme));
        } else {
            out.push_str(&fg(theme.text));
            out.push_str(&word);
            out.push_str(rst);
        }
    }

    out
}

fn highlight_env_in_word(word: &str, theme: &Theme) -> String {
    let mut out = String::new();
    let chars: Vec<char> = word.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' {
            if let Some(end_rel) = chars[i + 1..].iter().position(|&c| c == '%') {
                let end = i + 1 + end_rel;
                let seg: String = chars[i..=end].iter().collect();
                out.push_str(&fg(theme.warn));
                out.push_str(&seg);
                out.push_str(reset());
                i = end + 1;
                continue;
            }
        }
        out.push_str(&fg(theme.text));
        out.push(chars[i]);
        out.push_str(reset());
        i += 1;
    }
    out
}

fn is_known_command(word: &str, path_cache: &Arc<RwLock<HashSet<String>>>) -> bool {
    let lower = word.to_ascii_lowercase();
    if BUILTIN_NAMES.contains(&lower.as_str()) {
        return true;
    }
    if let Ok(cache) = path_cache.read() {
        if cache.contains(&lower) {
            return true;
        }
        if let Some(stem) = lower
            .strip_suffix(".exe")
            .or_else(|| lower.strip_suffix(".cmd"))
            .or_else(|| lower.strip_suffix(".bat"))
        {
            if cache.contains(stem) {
                return true;
            }
        }
    }
    if word.contains('\\') || word.contains('/') || word.starts_with('.') {
        return Path::new(word).exists();
    }
    false
}
