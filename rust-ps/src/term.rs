use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub static CHILD_RUNNING: AtomicBool = AtomicBool::new(false);

pub const STD_INPUT_HANDLE: u32 = (-10i32) as u32;
pub const STD_OUTPUT_HANDLE: u32 = (-11i32) as u32;
pub const STD_ERROR_HANDLE: u32 = (-12i32) as u32;

const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;
const CTRL_C_EVENT: u32 = 0;
const CTRL_BREAK_EVENT: u32 = 1;
const SW_SHOWNORMAL: i32 = 1;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FileTime {
    pub low_date_time: u32,
    pub high_date_time: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SystemTime {
    pub year: u16,
    pub month: u16,
    pub day_of_week: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub milliseconds: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Coord {
    x: i16,
    y: i16,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct SmallRect {
    left: i16,
    top: i16,
    right: i16,
    bottom: i16,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ConsoleScreenBufferInfo {
    dw_size: Coord,
    dw_cursor_position: Coord,
    w_attributes: u16,
    sr_window: SmallRect,
    dw_maximum_window_size: Coord,
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GetStdHandle(n_std_handle: u32) -> *mut core::ffi::c_void;
    pub fn GetConsoleMode(h_console_handle: *mut core::ffi::c_void, lp_mode: *mut u32) -> i32;
    pub fn SetConsoleMode(h_console_handle: *mut core::ffi::c_void, dw_mode: u32) -> i32;
    fn GetConsoleScreenBufferInfo(
        h_console_output: *mut core::ffi::c_void,
        lp_console_screen_buffer_info: *mut ConsoleScreenBufferInfo,
    ) -> i32;
    fn SetConsoleOutputCP(w_code_page_id: u32) -> i32;
    fn SetConsoleCP(w_code_page_id: u32) -> i32;
    fn SetConsoleTitleW(lp_console_title: *const u16) -> i32;
    fn SetConsoleCtrlHandler(
        handler: Option<unsafe extern "system" fn(u32) -> i32>,
        add: i32,
    ) -> i32;
    fn FileTimeToLocalFileTime(
        lp_file_time: *const FileTime,
        lp_local_file_time: *mut FileTime,
    ) -> i32;
    fn FileTimeToSystemTime(
        lp_file_time: *const FileTime,
        lp_system_time: *mut SystemTime,
    ) -> i32;
    fn GetLocalTime(lp_system_time: *mut SystemTime);
    fn GetUserDefaultUILanguage() -> u16;
}

#[link(name = "shell32")]
extern "system" {
    fn IsUserAnAdmin() -> i32;
    fn ShellExecuteW(
        hwnd: *mut core::ffi::c_void,
        lp_operation: *const u16,
        lp_file: *const u16,
        lp_parameters: *const u16,
        lp_directory: *const u16,
        n_show_cmd: i32,
    ) -> isize;
}

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

pub fn is_elevated() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

pub fn set_console_title(title: &str) {
    let wide = to_wide(title);
    unsafe {
        let _ = SetConsoleTitleW(wide.as_ptr());
    }
}

pub fn launch_elevated(file: &str, params: &str, dir: &str) -> Result<(), String> {
    let op_w = to_wide("runas");
    let file_w = to_wide(file);
    let params_w = to_wide(params);
    let dir_w = to_wide(dir);
    let res = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op_w.as_ptr(),
            file_w.as_ptr(),
            if params.is_empty() {
                std::ptr::null()
            } else {
                params_w.as_ptr()
            },
            if dir.is_empty() {
                std::ptr::null()
            } else {
                dir_w.as_ptr()
            },
            SW_SHOWNORMAL,
        )
    };
    if res > 32 {
        Ok(())
    } else if res == 5 {
        Err("Pristup odepren nebo UAC zruseno uzivatelem.".to_string())
    } else {
        Err(format!("ShellExecuteW selhal (kod {}).", res))
    }
}

pub fn local_system_time() -> SystemTime {
    let mut st = SystemTime::default();
    unsafe {
        GetLocalTime(&mut st);
    }
    st
}

unsafe extern "system" fn ctrl_handler(ctrl_type: u32) -> i32 {
    if ctrl_type == CTRL_C_EVENT || ctrl_type == CTRL_BREAK_EVENT {
        if CHILD_RUNNING.load(Ordering::Relaxed) {
            return 1;
        }
        return 1;
    }
    0
}

pub fn init_console() {
    unsafe {
        let _ = SetConsoleOutputCP(65001);
        let _ = SetConsoleCP(65001);
        enable_vt(STD_OUTPUT_HANDLE);
        enable_vt(STD_ERROR_HANDLE);
        if is_interactive() {
            let _ = SetConsoleCtrlHandler(Some(ctrl_handler), 1);
        }
    }
}

unsafe fn enable_vt(handle_id: u32) {
    let handle = GetStdHandle(handle_id);
    if handle.is_null() {
        return;
    }
    let mut mode: u32 = 0;
    if GetConsoleMode(handle, &mut mode) != 0 {
        let _ = SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
    }
}

pub fn is_interactive() -> bool {
    unsafe {
        let handle = GetStdHandle(STD_INPUT_HANDLE);
        if handle.is_null() {
            return false;
        }
        let mut mode: u32 = 0;
        GetConsoleMode(handle, &mut mode) != 0
    }
}

pub fn is_stdout_tty() -> bool {
    unsafe {
        let handle = GetStdHandle(STD_OUTPUT_HANDLE);
        if handle.is_null() {
            return false;
        }
        let mut mode: u32 = 0;
        GetConsoleMode(handle, &mut mode) != 0
    }
}

pub fn terminal_size() -> (usize, usize) {
    unsafe {
        let handle = GetStdHandle(STD_OUTPUT_HANDLE);
        if handle.is_null() {
            return (100, 30);
        }
        let mut info = ConsoleScreenBufferInfo::default();
        if GetConsoleScreenBufferInfo(handle, &mut info) != 0 {
            let cols = (info.sr_window.right - info.sr_window.left + 1).max(40) as usize;
            let rows = (info.sr_window.bottom - info.sr_window.top + 1).max(10) as usize;
            return (cols, rows);
        }
    }
    (100, 30)
}

pub fn format_filetime_local(ft_u64: u64) -> String {
    let ft = FileTime {
        low_date_time: (ft_u64 & 0xFFFF_FFFF) as u32,
        high_date_time: (ft_u64 >> 32) as u32,
    };
    let mut local = FileTime::default();
    let mut sys = SystemTime::default();
    unsafe {
        if FileTimeToLocalFileTime(&ft, &mut local) == 0 {
            return "---- -- -- --:--".to_string();
        }
        if FileTimeToSystemTime(&local, &mut sys) == 0 {
            return "---- -- -- --:--".to_string();
        }
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        sys.year, sys.month, sys.day, sys.hour, sys.minute
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeName {
    PowerShell,
    Cyber,
    Amber,
    Matrix,
    Nord,
}

impl ThemeName {
    pub fn as_str(self) -> &'static str {
        match self {
            ThemeName::PowerShell => "powershell",
            ThemeName::Cyber => "cyber",
            ThemeName::Amber => "amber",
            ThemeName::Matrix => "matrix",
            ThemeName::Nord => "nord",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "powershell" | "ps" | "blue" => Some(ThemeName::PowerShell),
            "cyber" => Some(ThemeName::Cyber),
            "amber" => Some(ThemeName::Amber),
            "matrix" => Some(ThemeName::Matrix),
            "nord" => Some(ThemeName::Nord),
            _ => None,
        }
    }

    pub fn all() -> &'static [ThemeName] {
        &[
            ThemeName::PowerShell,
            ThemeName::Cyber,
            ThemeName::Amber,
            ThemeName::Matrix,
            ThemeName::Nord,
        ]
    }

    pub fn theme(self) -> Theme {
        match self {
            ThemeName::PowerShell => Theme {
                name: self,
                accent: (56, 189, 248),     // electric PowerShell sky blue
                secondary: (249, 115, 22),  // Rust orange accent
                ok: (52, 211, 153),         // emerald
                warn: (251, 191, 36),       // amber
                err: (248, 113, 113),       // crimson red
                muted: (125, 145, 175),     // cool slate
                border: (59, 91, 138),      // deep sapphire border
                text: (232, 240, 254),      // crisp ice white
                dir: (96, 165, 250),        // royal sky blue
                exe: (74, 222, 128),        // bright green
                src: (167, 139, 250),       // soft violet
                doc: (253, 224, 71),        // light yellow
                arc: (251, 146, 60),        // orange
                img: (244, 114, 182),       // pink
            },
            ThemeName::Cyber => Theme {
                name: self,
                accent: (0, 229, 255),
                secondary: (167, 139, 250),
                ok: (52, 211, 153),
                warn: (251, 191, 36),
                err: (251, 113, 133),
                muted: (113, 128, 150),
                border: (71, 85, 105),
                text: (226, 232, 240),
                dir: (56, 189, 248),
                exe: (74, 222, 128),
                src: (192, 132, 252),
                doc: (250, 204, 21),
                arc: (251, 146, 60),
                img: (244, 114, 182),
            },
            ThemeName::Amber => Theme {
                name: self,
                accent: (255, 179, 71),
                secondary: (255, 126, 95),
                ok: (163, 230, 53),
                warn: (253, 224, 71),
                err: (248, 113, 113),
                muted: (168, 132, 102),
                border: (120, 82, 50),
                text: (254, 243, 199),
                dir: (251, 191, 36),
                exe: (163, 230, 53),
                src: (253, 186, 116),
                doc: (254, 240, 138),
                arc: (251, 113, 133),
                img: (244, 114, 182),
            },
            ThemeName::Matrix => Theme {
                name: self,
                accent: (0, 255, 128),
                secondary: (0, 200, 100),
                ok: (74, 222, 128),
                warn: (190, 242, 100),
                err: (248, 113, 113),
                muted: (60, 110, 75),
                border: (34, 84, 52),
                text: (200, 255, 215),
                dir: (0, 255, 170),
                exe: (134, 239, 172),
                src: (52, 211, 153),
                doc: (190, 242, 100),
                arc: (250, 204, 21),
                img: (45, 212, 191),
            },
            ThemeName::Nord => Theme {
                name: self,
                accent: (136, 192, 208),
                secondary: (180, 142, 173),
                ok: (163, 190, 140),
                warn: (235, 203, 139),
                err: (191, 97, 106),
                muted: (108, 122, 144),
                border: (76, 86, 106),
                text: (229, 233, 240),
                dir: (129, 161, 193),
                exe: (163, 190, 140),
                src: (180, 142, 173),
                doc: (235, 203, 139),
                arc: (208, 135, 112),
                img: (136, 192, 208),
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub name: ThemeName,
    pub accent: (u8, u8, u8),
    pub secondary: (u8, u8, u8),
    pub ok: (u8, u8, u8),
    pub warn: (u8, u8, u8),
    pub err: (u8, u8, u8),
    pub muted: (u8, u8, u8),
    pub border: (u8, u8, u8),
    pub text: (u8, u8, u8),
    pub dir: (u8, u8, u8),
    pub exe: (u8, u8, u8),
    pub src: (u8, u8, u8),
    pub doc: (u8, u8, u8),
    pub arc: (u8, u8, u8),
    pub img: (u8, u8, u8),
}

pub fn fg(rgb: (u8, u8, u8)) -> String {
    format!("\x1B[38;2;{};{};{}m", rgb.0, rgb.1, rgb.2)
}

pub fn bg(rgb: (u8, u8, u8)) -> String {
    format!("\x1B[48;2;{};{};{}m", rgb.0, rgb.1, rgb.2)
}

pub fn bold() -> &'static str {
    "\x1B[1m"
}

pub fn reset() -> &'static str {
    "\x1B[0m"
}

pub fn paint(text: &str, rgb: (u8, u8, u8), color: bool) -> String {
    if color {
        format!("{}{}{}", fg(rgb), text, reset())
    } else {
        text.to_string()
    }
}

pub fn paint_bold(text: &str, rgb: (u8, u8, u8), color: bool) -> String {
    if color {
        format!("{}{}{}{}", bold(), fg(rgb), text, reset())
    } else {
        text.to_string()
    }
}

pub fn format_duration(d: Duration) -> String {
    let us = d.as_micros();
    if us < 1_000 {
        format!("{} us", us)
    } else if us < 1_000_000 {
        format!("{:.2} ms", us as f64 / 1_000.0)
    } else {
        format!("{:.2} s", d.as_secs_f64())
    }
}

pub fn format_duration_colored(d: Duration, theme: &Theme, color: bool) -> String {
    let txt = format_duration(d);
    if !color {
        return txt;
    }
    let ms = d.as_secs_f64() * 1_000.0;
    let c = if ms < 10.0 {
        theme.ok
    } else if ms < 100.0 {
        theme.accent
    } else if ms < 1_000.0 {
        theme.warn
    } else {
        theme.err
    };
    paint(&txt, c, true)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiLang {
    En,
    Cz,
    Ru,
}

impl UiLang {
    pub fn detect_system() -> Self {
        let lang_id = unsafe { GetUserDefaultUILanguage() };
        match lang_id & 0x03FF {
            0x05 | 0x1B => UiLang::Cz, // Czech / Slovak
            0x19 => UiLang::Ru,        // Russian
            _ => UiLang::En,           // English & all other languages
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "en" | "eng" | "english" => Some(UiLang::En),
            "cz" | "cs" | "czech" => Some(UiLang::Cz),
            "ru" | "rus" | "russian" => Some(UiLang::Ru),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            UiLang::En => "en",
            UiLang::Cz => "cz",
            UiLang::Ru => "ru",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            UiLang::En => "English",
            UiLang::Cz => "Cestina",
            UiLang::Ru => "Русский",
        }
    }

    pub fn resolve(cli_override: Option<&str>, app_env_var: &str) -> (Self, bool) {
        if let Some(raw) = cli_override {
            if raw.trim().eq_ignore_ascii_case("auto") {
                return (Self::detect_system(), true);
            }
            if let Some(l) = Self::parse(raw) {
                return (l, false);
            }
        }
        for var in [app_env_var, "WINTOOLS_LANG"] {
            if let Ok(raw) = std::env::var(var) {
                if raw.trim().eq_ignore_ascii_case("auto") {
                    return (Self::detect_system(), true);
                }
                if let Some(l) = Self::parse(&raw) {
                    return (l, false);
                }
            }
        }
        if let Some(path) = lang_pref_path() {
            if let Ok(content) = std::fs::read_to_string(path) {
                if let Some(l) = Self::parse(&content) {
                    return (l, false);
                }
            }
        }
        (Self::detect_system(), true)
    }
}

fn lang_pref_path() -> Option<std::path::PathBuf> {
    std::env::var_os("USERPROFILE").map(|p| std::path::PathBuf::from(p).join(".wintools_lang"))
}

pub fn save_lang_pref(pref: Option<UiLang>) {
    let Some(path) = lang_pref_path() else {
        return;
    };
    match pref {
        Some(l) => {
            let _ = std::fs::write(path, l.code());
        }
        None => {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{} B", bytes)
    } else if b < MB {
        format!("{:.1} KB", b / KB)
    } else if b < GB {
        format!("{:.2} MB", b / MB)
    } else {
        format!("{:.2} GB", b / GB)
    }
}
