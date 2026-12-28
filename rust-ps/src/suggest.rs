use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::Path;
use std::sync::{Arc, RwLock};

use crate::term::{format_size, UiLang};

#[derive(Clone, Copy)]
pub struct ArgSpec {
    pub value: &'static str,
    pub desc_en: &'static str,
    pub desc_cz: &'static str,
    pub desc_ru: &'static str,
    pub keywords: &'static [&'static str],
}

impl ArgSpec {
    pub fn desc(&self, lang: UiLang) -> &'static str {
        match lang {
            UiLang::En => self.desc_en,
            UiLang::Cz => self.desc_cz,
            UiLang::Ru => self.desc_ru,
        }
    }
}

#[derive(Clone, Copy)]
pub struct CmdSpec {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub usage_en: &'static str,
    pub usage_cz: &'static str,
    pub desc_en: &'static str,
    pub desc_cz: &'static str,
    pub desc_ru: &'static str,
    pub keywords: &'static [&'static str],
    pub admin_only: bool,
    pub dirs_only: bool,
    pub args: &'static [ArgSpec],
}

impl CmdSpec {
    pub fn desc(&self, lang: UiLang) -> &'static str {
        match lang {
            UiLang::En => self.desc_en,
            UiLang::Cz => self.desc_cz,
            UiLang::Ru => self.desc_ru,
        }
    }

    pub fn usage(&self, lang: UiLang) -> &'static str {
        match lang {
            UiLang::Cz => self.usage_cz,
            UiLang::En | UiLang::Ru => self.usage_en,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ItemKind {
    History,
    Builtin,
    Admin,
    External,
    Arg,
    Dir,
    File,
    EnvVar,
}

#[derive(Clone, Debug)]
pub struct SuggestionItem {
    pub label: String,
    pub replace_prefix: String,
    pub desc: String,
    pub usage: Option<String>,
    pub kind: ItemKind,
    pub score: i32,
}

#[derive(Clone, Debug, Default)]
pub struct SuggestionResult {
    pub hint: Option<String>,
    pub items: Vec<SuggestionItem>,
}

const CATALOG: &[CmdSpec] = &[
    // --- Native Rust PowerShell Cmdlets & Aliases ---
    CmdSpec {
        name: "Get-ChildItem",
        aliases: &["gci", "ls", "dir"],
        usage_en: "Get-ChildItem [path] [-Recurse] [-Force] [-Filter *.rs]",
        usage_cz: "Get-ChildItem [cesta] [-Recurse] [-Force] [-Filter *.rs]",
        desc_en: "Fast listing of files and folders in a directory",
        desc_cz: "Rychly vypis souboru a slozek v adresari",
        desc_ru: "Быстрый список файлов и папок в каталоге",
        keywords: &[
            "list", "files", "folders", "directory", "contents",
            "seznam", "soubory", "slozky", "obsah", "vypis", "adresar",
            "список", "файлы", "папки",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Recurse", desc_en: "Recursive summary of all subfolders and sizes", desc_cz: "Rekurzivni souhrn vsech podslozek a velikosti", desc_ru: "Рекурсивная сводка всех подпапок и размеров", keywords: &["recursive", "size", "rekurzivni", "velikost", "podslozky", "vse"] },
            ArgSpec { value: "-Force", desc_en: "Also show hidden files and folders", desc_cz: "Zobrazit i skryte soubory a slozky", desc_ru: "Показать скрытые файлы и папки", keywords: &["hidden", "all", "skryte", "vse"] },
            ArgSpec { value: "-Directory", desc_en: "List folders only", desc_cz: "Vypsat pouze slozky", desc_ru: "Показать только папки", keywords: &["folders", "dirs", "slozky", "adresare"] },
            ArgSpec { value: "-File", desc_en: "List files only", desc_cz: "Vypsat pouze soubory", desc_ru: "Показать только файлы", keywords: &["files", "soubory"] },
            ArgSpec { value: "-Filter", desc_en: "Filter by pattern (e.g. -Filter *.txt)", desc_cz: "Filtrovat podle vzoru (napr. -Filter *.txt)", desc_ru: "Фильтр по шаблону (напр. -Filter *.txt)", keywords: &["filter", "ext", "filtr", "pripona", "vzor"] },
        ],
    },
    CmdSpec {
        name: "Set-Location",
        aliases: &["sl", "cd", "chdir"],
        usage_en: "Set-Location <folder|-|~>  (cd .. up one level, cd - back)",
        usage_cz: "Set-Location <adresar|-|~>  (cd .. o uroven vyse, cd - zpet)",
        desc_en: "Change the current working directory",
        desc_cz: "Zmeni aktualni pracovni adresar",
        desc_ru: "Меняет текущий рабочий каталог",
        keywords: &[
            "folder", "directory", "path", "open", "back", "home",
            "prejit", "slozka", "adresar", "cesta", "zpet", "otevrit", "domu",
            "папка", "каталог", "перейти",
        ],
        admin_only: false,
        dirs_only: true,
        args: &[
            ArgSpec { value: "..", desc_en: "Go up one level (parent folder)", desc_cz: "O jednu uroven vyse (nadrazena slozka)", desc_ru: "На уровень выше (родительская папка)", keywords: &["up", "parent", "nahoru", "vyse", "zpet"] },
            ArgSpec { value: "-", desc_en: "Return to the previous folder", desc_cz: "Vratit se do predchozi slozky", desc_ru: "Вернуться в предыдущую папку", keywords: &["previous", "back", "predchozi", "zpet"] },
            ArgSpec { value: "~", desc_en: "Go to the user home directory", desc_cz: "Prejit do domovskeho adresare uzivatele", desc_ru: "Перейти в домашнюю папку пользователя", keywords: &["home", "user", "domu", "uzivatel"] },
        ],
    },
    CmdSpec {
        name: "Get-Location",
        aliases: &["gl", "pwd"],
        usage_en: "Get-Location",
        usage_cz: "Get-Location",
        desc_en: "Show the current working directory path",
        desc_cz: "Zobrazi cestu k aktualnimu adresari",
        desc_ru: "Показывает путь к текущему каталогу",
        keywords: &["where", "path", "current", "kde", "cesta", "adresar", "aktualni", "slozka", "путь", "где"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Get-Content",
        aliases: &["gc", "cat", "type"],
        usage_en: "Get-Content <file> [-Head N] [-Tail N] [-n]",
        usage_cz: "Get-Content <soubor> [-Head N] [-Tail N] [-n]",
        desc_en: "Print the contents of a text file",
        desc_cz: "Vypise obsah textoveho souboru",
        desc_ru: "Выводит содержимое текстового файла",
        keywords: &["read", "show", "content", "file", "text", "open", "precist", "zobrazit", "obsah", "soubor", "cist", "otevrit", "читать", "файл"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Head 20", desc_en: "Show only the first 20 lines", desc_cz: "Zobrazit jen prvnich 20 radku souboru", desc_ru: "Показать только первые 20 строк", keywords: &["head", "first", "zacatek", "prvni", "radky"] },
            ArgSpec { value: "-Tail 20", desc_en: "Show only the last 20 lines (great for logs)", desc_cz: "Zobrazit jen poslednich 20 radku (skvele pro logy)", desc_ru: "Показать только последние 20 строк (удобно для логов)", keywords: &["tail", "last", "log", "konec", "posledni"] },
            ArgSpec { value: "-n", desc_en: "Show line numbers", desc_cz: "Zobrazit cisla radku", desc_ru: "Показать номера строк", keywords: &["lines", "numbers", "cisla", "radky"] },
        ],
    },
    CmdSpec {
        name: "Set-Content",
        aliases: &["sc"],
        usage_en: "Set-Content <file> <text>",
        usage_cz: "Set-Content <soubor> <text>",
        desc_en: "Write text to a file (overwrites existing content)",
        desc_cz: "Zapise text do souboru (prepise puvodni obsah)",
        desc_ru: "Записывает текст в файл (перезаписывает содержимое)",
        keywords: &["write", "save", "overwrite", "file", "text", "zapsat", "ulozit", "prepsat", "soubor"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Add-Content",
        aliases: &["ac"],
        usage_en: "Add-Content <file> <text>",
        usage_cz: "Add-Content <soubor> <text>",
        desc_en: "Append a new line to the end of a file",
        desc_cz: "Pripoji novy radek na konec souboru",
        desc_ru: "Добавляет новую строку в конец файла",
        keywords: &["append", "add", "file", "text", "pripojit", "pridat", "dopsat", "soubor"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Select-String",
        aliases: &["sls", "grep", "findstr"],
        usage_en: "Select-String <text> [path] [--all]",
        usage_cz: "Select-String <text> [cesta] [--all]",
        desc_en: "Fast parallel text search in files or piped output",
        desc_cz: "Rychle paralelni hledani textu v souborech nebo v roure",
        desc_ru: "Быстрый параллельный поиск текста в файлах или потоке",
        keywords: &["search", "find", "text", "content", "line", "hledat", "najit", "obsah", "uvnitr", "radek", "поиск", "текст"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "--all", desc_en: "Also search .git, node_modules, and target", desc_cz: "Prohledat i .git, node_modules a target", desc_ru: "Искать также в .git, node_modules и target", keywords: &["all", "vse", "vsechny"] },
            ArgSpec { value: "-Pattern", desc_en: "Specify search text pattern", desc_cz: "Zadani hledaneho textu", desc_ru: "Шаблон искомого текста", keywords: &["pattern", "text", "vzor"] },
        ],
    },
    CmdSpec {
        name: "Find-File",
        aliases: &["find", "fd"],
        usage_en: "Find-File <pattern> [path] [--all]",
        usage_cz: "Find-File <vzor> [cesta] [--all]",
        desc_en: "Fast parallel file search by name",
        desc_cz: "Rychle paralelni vyhledavani souboru podle nazvu",
        desc_ru: "Быстрый параллельный поиск файлов по имени",
        keywords: &["search", "locate", "file", "where", "najit", "hledat", "vyhledat", "soubor", "kde", "найти", "файл"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "--all", desc_en: "Also search .git, node_modules, and target", desc_cz: "Prohledat i .git, node_modules a target", desc_ru: "Искать также в .git, node_modules и target", keywords: &["all", "vse", "vsechny"] },
        ],
    },
    CmdSpec {
        name: "tree",
        aliases: &[],
        usage_en: "tree [path] [depth]",
        usage_cz: "tree [cesta] [hloubka]",
        desc_en: "Colored directory and file tree",
        desc_cz: "Barevny strom adresaru a souboru",
        desc_ru: "Цветное дерево каталогов и файлов",
        keywords: &["structure", "folders", "hierarchy", "strom", "struktura", "slozky", "prehled", "hierarchie", "дерево"],
        admin_only: false,
        dirs_only: true,
        args: &[
            ArgSpec { value: ". 2", desc_en: "Current folder up to depth 2", desc_cz: "Aktualni slozka do hloubky 2 urovni", desc_ru: "Текущая папка до глубины 2", keywords: &["depth", "hloubka"] },
            ArgSpec { value: ". 4", desc_en: "Current folder up to depth 4", desc_cz: "Aktualni slozka do hloubky 4 urovni", desc_ru: "Текущая папка до глубины 4", keywords: &["depth", "detail"] },
        ],
    },
    CmdSpec {
        name: "New-Item",
        aliases: &["ni", "mkdir", "md", "touch"],
        usage_en: "New-Item <path> [-ItemType File|Directory]",
        usage_cz: "New-Item <cesta> [-ItemType File|Directory]",
        desc_en: "Create a new file or folder",
        desc_cz: "Vytvori novy soubor nebo slozku",
        desc_ru: "Создаёт новый файл или папку",
        keywords: &["create", "new", "file", "folder", "vytvorit", "novy", "nova", "soubor", "slozka", "adresar", "zalozit", "создать"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-ItemType Directory", desc_en: "Create a new folder", desc_cz: "Vytvori novou slozku", desc_ru: "Создать новую папку", keywords: &["folder", "dir", "slozka", "adresar"] },
            ArgSpec { value: "-ItemType File", desc_en: "Create an empty file", desc_cz: "Vytvori prazdny soubor", desc_ru: "Создать пустой файл", keywords: &["file", "soubor"] },
        ],
    },
    CmdSpec {
        name: "Remove-Item",
        aliases: &["ri", "rm", "del", "erase", "rmdir", "rd"],
        usage_en: "Remove-Item [-Recurse] [-Force] <path>",
        usage_cz: "Remove-Item [-Recurse] [-Force] <cesta>",
        desc_en: "Delete a file or folder (-Recurse for non-empty)",
        desc_cz: "Smaze soubor nebo slozku (-Recurse i neprazdnou)",
        desc_ru: "Удаляет файл или папку (-Recurse для непустых)",
        keywords: &["delete", "remove", "file", "folder", "smazat", "odstranit", "vymazat", "soubor", "slozka", "удалить"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Recurse", desc_en: "Delete folder including all subfolders and files", desc_cz: "Smaze slozku vcetne vsech podslozek a souboru", desc_ru: "Удалить папку со всеми подпапками и файлами", keywords: &["all", "recursive", "vse", "rekurzivni", "slozka"] },
            ArgSpec { value: "-Force", desc_en: "Force deletion without confirmation", desc_cz: "Vynuti smazani bez potvrzeni", desc_ru: "Принудительное удаление без подтверждения", keywords: &["force", "vynutit", "silou"] },
        ],
    },
    CmdSpec {
        name: "Copy-Item",
        aliases: &["cpi", "cp", "copy"],
        usage_en: "Copy-Item <source> <destination>",
        usage_cz: "Copy-Item <zdroj> <cil>",
        desc_en: "Copy a file to a new location",
        desc_cz: "Zkopiruje soubor na nove misto",
        desc_ru: "Копирует файл в новое место",
        keywords: &["copy", "duplicate", "file", "backup", "kopirovat", "zkopirovat", "duplikovat", "soubor", "zaloha", "копировать"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Move-Item",
        aliases: &["mi", "mv", "move", "Rename-Item", "rni", "ren"],
        usage_en: "Move-Item <source> <destination>",
        usage_cz: "Move-Item <zdroj> <cil>",
        desc_en: "Move or rename a file or folder",
        desc_cz: "Presune nebo prejmenuje soubor ci slozku",
        desc_ru: "Перемещает или переименовывает файл или папку",
        keywords: &["move", "rename", "file", "folder", "presunout", "prejmenovat", "soubor", "slozka", "переместить"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Test-Path",
        aliases: &["tp"],
        usage_en: "Test-Path <path>",
        usage_cz: "Test-Path <cesta>",
        desc_en: "Check whether a file or folder exists (True / False)",
        desc_cz: "Overi, zda soubor nebo slozka existuje (True / False)",
        desc_ru: "Проверяет существование файла или папки (True / False)",
        keywords: &["exists", "verify", "check", "path", "existuje", "overit", "kontrola", "cesta", "soubor"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Get-Item",
        aliases: &["gi"],
        usage_en: "Get-Item <path>",
        usage_cz: "Get-Item <cesta>",
        desc_en: "Show detailed metadata for a file or folder",
        desc_cz: "Zobrazi detailni metadata souboru nebo slozky",
        desc_ru: "Показывает подробные метаданные файла или папки",
        keywords: &["detail", "size", "properties", "info", "velikost", "vlastnosti", "soubor"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Get-Process",
        aliases: &["gps", "ps"],
        usage_en: "Get-Process [filter] [-Top N] [-Mem]",
        usage_cz: "Get-Process [filtr] [-Top N] [-Mem]",
        desc_en: "Ultra-fast native process list (PID, RAM, threads)",
        desc_cz: "Nativni ultra-rychly vypis bezicich procesu (PID, RAM, vlakna)",
        desc_ru: "Быстрый нативный список процессов (PID, ОЗУ, потоки)",
        keywords: &["process", "processes", "apps", "running", "ram", "memory", "pid", "tasklist", "proces", "procesy", "programy", "bezici", "pamet", "процесс", "процессы"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Mem -Top 15", desc_en: "Top 15 processes by RAM usage", desc_cz: "Top 15 procesu podle spotreby pameti RAM", desc_ru: "Топ-15 процессов по потреблению ОЗУ", keywords: &["ram", "memory", "top", "pamet", "nejvic"] },
            ArgSpec { value: "-Top 20", desc_en: "Show the first 20 processes", desc_cz: "Zobrazit prvnich 20 procesu", desc_ru: "Показать первые 20 процессов", keywords: &["top", "limit"] },
            ArgSpec { value: "-Mem", desc_en: "Sort by RAM memory usage", desc_cz: "Seradit podle vyuziti pameti RAM", desc_ru: "Сортировать по использованию ОЗУ", keywords: &["ram", "memory", "sort", "pamet", "seradit"] },
        ],
    },
    CmdSpec {
        name: "Stop-Process",
        aliases: &["spps", "kill"],
        usage_en: "Stop-Process -Id <PID>  or  Stop-Process -Name <name>",
        usage_cz: "Stop-Process -Id <PID>  nebo  Stop-Process -Name <nazev>",
        desc_en: "Terminate a running process by PID or name",
        desc_cz: "Ukonci bezici proces podle PID nebo nazvu",
        desc_ru: "Завершает процесс по PID или имени",
        keywords: &["kill", "stop", "terminate", "process", "close", "taskkill", "ukoncit", "zabit", "proces", "zavrit", "zaseknuty", "program", "убить", "процесс"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Name", desc_en: "Stop process by name (e.g. -Name notepad)", desc_cz: "Ukonci proces podle nazvu (napr. -Name notepad)", desc_ru: "Завершить процесс по имени", keywords: &["name", "program", "nazev"] },
            ArgSpec { value: "-Id", desc_en: "Stop process by PID (e.g. -Id 1234)", desc_cz: "Ukonci proces podle cisla PID (napr. -Id 1234)", desc_ru: "Завершить процесс по PID", keywords: &["pid", "number", "cislo"] },
        ],
    },
    CmdSpec {
        name: "Get-Date",
        aliases: &["date"],
        usage_en: "Get-Date",
        usage_cz: "Get-Date",
        desc_en: "Show the current date and time",
        desc_cz: "Zobrazi aktualni datum a cas",
        desc_ru: "Показывает текущую дату и время",
        keywords: &["date", "time", "clock", "today", "datum", "cas", "hodiny", "dnes", "kalendar", "дата", "время"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Get-Env",
        aliases: &["env", "set"],
        usage_en: "Get-Env [NAME]  (set: $env:VAR = 'value')",
        usage_cz: "Get-Env [NAZEV]  (nastaveni: $env:VAR = 'hodnota')",
        desc_en: "List or modify environment variables",
        desc_cz: "Vypise nebo upravi promenne prostredi",
        desc_ru: "Показывает или изменяет переменные окружения",
        keywords: &["env", "environment", "variable", "path", "promenne", "prostredi", "nastavit"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "PATH", desc_en: "Show the current PATH variable", desc_cz: "Zobrazi aktualni promennou PATH", desc_ru: "Показать текущую переменную PATH", keywords: &["path", "cesta"] },
            ArgSpec { value: "USERNAME", desc_en: "Show the current username", desc_cz: "Zobrazi jmeno uzivatele", desc_ru: "Показать имя пользователя", keywords: &["user", "uzivatel"] },
        ],
    },
    CmdSpec {
        name: "Get-Command",
        aliases: &["gcm", "which"],
        usage_en: "Get-Command <command_name>",
        usage_cz: "Get-Command <nazev_prikazu>",
        desc_en: "Find where a command is executed from (builtin / .exe path)",
        desc_cz: "Zjisti, odkud se prikaz spousti (vestaveny / cesta k .exe)",
        desc_ru: "Показывает, откуда запускается команда (встроенная / .exe)",
        keywords: &["where", "command", "path", "exe", "find", "kde", "prikaz", "cesta", "najit"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Measure-Command",
        aliases: &[],
        usage_en: "Measure-Command <command>",
        usage_cz: "Measure-Command <prikaz>",
        desc_en: "Measure the exact execution time of a command",
        desc_cz: "Zmeri presnou dobu behu zadaneho prikazu",
        desc_ru: "Измеряет точное время выполнения команды",
        keywords: &["time", "measure", "speed", "duration", "benchmark", "cas", "zmerit", "rychlost", "doba"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Get-SystemInfo",
        aliases: &["sys", "sysinfo"],
        usage_en: "Get-SystemInfo",
        usage_cz: "Get-SystemInfo",
        desc_en: "System overview, privilege mode (Admin/Standard), and uptime",
        desc_cz: "Systemovy prehled, rezim opravneni (Admin/Standard) a cas behu",
        desc_ru: "Сводка системы, права (Admin/Standard) и время работы",
        keywords: &["system", "info", "pc", "status", "admin", "informace", "pocitac", "prava", "stav", "система"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "bench",
        aliases: &[],
        usage_en: "bench [-Runs N] [command]",
        usage_cz: "bench [-Runs N] [prikaz]",
        desc_en: "Compare Rust PowerShell speed vs Windows powershell.exe",
        desc_cz: "Porovna rychlost Rust PowerShell vs Windows powershell.exe",
        desc_ru: "Сравнивает скорость Rust PowerShell с powershell.exe",
        keywords: &["speed", "test", "benchmark", "performance", "rychlost", "mereni", "porovnani", "vykon", "скорость"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Runs 5", desc_en: "Run 5 iterations for a more accurate average", desc_cz: "Spustit 5 opakovani pro presnejsi prumer", desc_ru: "Выполнить 5 прогонов для точного среднего", keywords: &["runs", "count", "opakovani", "pocet"] },
        ],
    },
    CmdSpec {
        name: "theme",
        aliases: &[],
        usage_en: "theme <powershell|cyber|amber|matrix|nord>",
        usage_cz: "theme <powershell|cyber|amber|matrix|nord>",
        desc_en: "Change the terminal color theme",
        desc_cz: "Zmeni barevne tema terminalu",
        desc_ru: "Меняет цветовую тему терминала",
        keywords: &["color", "colors", "appearance", "style", "barva", "barvy", "vzhled", "motiv", "design", "styl", "тема", "цвет"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "powershell", desc_en: "Blue-orange Rust PowerShell theme (default)", desc_cz: "Modro-oranzove tema Rust PowerShell (vychozi)", desc_ru: "Сине-оранжевая тема Rust PowerShell (по умолчанию)", keywords: &["blue", "default", "modra", "vychozi"] },
            ArgSpec { value: "cyber", desc_en: "Neon cyan-violet theme", desc_cz: "Neonove modro-fialove tema", desc_ru: "Неоновая сине-фиолетовая тема", keywords: &["violet", "neon", "fialova"] },
            ArgSpec { value: "amber", desc_en: "Warm orange-gold retro theme", desc_cz: "Teple oranzovo-zlate retro tema", desc_ru: "Тёплая оранжево-золотая ретро-тема", keywords: &["orange", "gold", "oranzova", "zlata"] },
            ArgSpec { value: "matrix", desc_en: "Green hacker theme", desc_cz: "Zelene hackerske tema", desc_ru: "Зелёная хакерская тема", keywords: &["green", "hacker", "zelena"] },
            ArgSpec { value: "nord", desc_en: "Calm Nordic pastel theme", desc_cz: "Klidne severske pastelove tema", desc_ru: "Спокойная скандинавская пастельная тема", keywords: &["calm", "pastel", "klidne", "pastelove"] },
        ],
    },
    CmdSpec {
        name: "lang",
        aliases: &[],
        usage_en: "lang <auto|en|cz|ru>",
        usage_cz: "lang <auto|en|cz|ru>",
        desc_en: "Switch UI & suggestion language (auto follows Windows language)",
        desc_cz: "Prepne jazyk rozhrani a napovedy (auto podle Windows)",
        desc_ru: "Меняет язык интерфейса и подсказок (auto по Windows)",
        keywords: &[
            "language", "locale", "english", "czech", "russian", "translate",
            "jazyk", "anglictina", "cestina", "rustina",
            "язык", "английский", "чешский", "русский",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "auto", desc_en: "Follow Windows system UI language", desc_cz: "Podle jazyka systemu Windows", desc_ru: "Автоматически по языку Windows", keywords: &["system", "default", "systemovy", "vychozi"] },
            ArgSpec { value: "en", desc_en: "English", desc_cz: "Anglictina", desc_ru: "Английский", keywords: &["english", "anglictina"] },
            ArgSpec { value: "cz", desc_en: "Czech (Cestina)", desc_cz: "Cestina", desc_ru: "Чешский", keywords: &["czech", "cestina"] },
            ArgSpec { value: "ru", desc_en: "Russian (Русский)", desc_cz: "Rustina", desc_ru: "Русский", keywords: &["russian", "rustina"] },
        ],
    },
    CmdSpec {
        name: "admin",
        aliases: &["sudo", "elevate"],
        usage_en: "admin [command]",
        usage_cz: "admin [prikaz]",
        desc_en: "Open Rust PowerShell as Administrator or run a command elevated",
        desc_cz: "Otevre Rust PowerShell jako Administrator nebo spusti prikaz s pravy spravce",
        desc_ru: "Открывает Rust PowerShell от администратора или запускает команду",
        keywords: &["administrator", "root", "uac", "elevate", "sudo", "spravce", "prava", "zvysit", "админ", "права"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "ps-exec",
        aliases: &["pwsh-raw"],
        usage_en: "ps-exec <powershell_command>",
        usage_cz: "ps-exec <powershell_prikaz>",
        desc_en: "Force execution inside classic Windows powershell.exe",
        desc_cz: "Vynuti spusteni prikazu primo v klasickem Windows powershell.exe",
        desc_ru: "Принудительно выполнить в классическом powershell.exe",
        keywords: &["powershell", "classic", "force", "script", "klasicky", "vynutit", "skript"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Clear-Host",
        aliases: &["cls", "clear"],
        usage_en: "Clear-Host",
        usage_cz: "Clear-Host",
        desc_en: "Clear the terminal screen (shortcut: Ctrl+L)",
        desc_cz: "Vycisti obrazovku terminalu (zkratka: Ctrl+L)",
        desc_ru: "Очищает экран терминала (Ctrl+L)",
        keywords: &["clear", "clean", "screen", "vycistit", "smazat", "obrazovka", "uklidit", "очистить"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Write-Output",
        aliases: &["Write-Host", "echo"],
        usage_en: "Write-Output <text>  (supports $env:VAR, $PWD, $HOME)",
        usage_cz: "Write-Output <text>  (podporuje $env:VAR, $PWD, $HOME)",
        desc_en: "Print text or a variable value",
        desc_cz: "Vypise text nebo hodnotu promenne",
        desc_ru: "Выводит текст или значение переменной",
        keywords: &["print", "text", "output", "variable", "vypsat", "tisk", "promenna"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "$PWD", desc_en: "Current working directory", desc_cz: "Aktualni pracovni adresar", desc_ru: "Текущий рабочий каталог", keywords: &["path", "dir", "cesta", "adresar"] },
            ArgSpec { value: "$HOME", desc_en: "User home directory", desc_cz: "Domovska slozka uzivatele", desc_ru: "Домашняя папка пользователя", keywords: &["home", "user", "domu", "uzivatel"] },
            ArgSpec { value: "$env:PATH", desc_en: "Value of system PATH variable", desc_cz: "Hodnota systemove promenne PATH", desc_ru: "Значение системной переменной PATH", keywords: &["path"] },
        ],
    },
    CmdSpec {
        name: "Get-History",
        aliases: &["history", "h"],
        usage_en: "Get-History",
        usage_cz: "Get-History",
        desc_en: "Show history of previously executed commands",
        desc_cz: "Zobrazi historii drive spustenych prikazu",
        desc_ru: "Показывает историю выполненных команд",
        keywords: &["history", "previous", "commands", "historie", "predchozi", "stare", "prikazy", "история"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "whoami",
        aliases: &[],
        usage_en: "whoami",
        usage_cz: "whoami",
        desc_en: "Print the current user and computer name",
        desc_cz: "Vypise aktualniho uzivatele a nazev pocitace",
        desc_ru: "Показывает текущего пользователя и имя ПК",
        keywords: &["user", "who", "account", "uzivatel", "kdo", "jmeno", "ucet"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "hostname",
        aliases: &[],
        usage_en: "hostname",
        usage_cz: "hostname",
        desc_en: "Print the network name of this computer",
        desc_cz: "Vypise sitovy nazev tohoto pocitace",
        desc_ru: "Показывает сетевое имя этого компьютера",
        keywords: &["computer", "host", "name", "pocitac", "nazev", "jmeno"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Get-Help",
        aliases: &["help"],
        usage_en: "Get-Help",
        usage_cz: "Get-Help",
        desc_en: "Show all built-in commands and shortcuts",
        desc_cz: "Zobrazi prehled vsech vestavenych prikazu a zkratek",
        desc_ru: "Показывает все встроенные команды и клавиши",
        keywords: &["help", "manual", "commands", "napoveda", "pomoc", "prikazy", "jak", "nevim", "помощь", "справка"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "exit",
        aliases: &["quit"],
        usage_en: "exit [code]",
        usage_cz: "exit [kod]",
        desc_en: "Close the Rust PowerShell window",
        desc_cz: "Zavre okno Rust PowerShell",
        desc_ru: "Закрывает окно Rust PowerShell",
        keywords: &["close", "quit", "leave", "ukoncit", "zavrit", "konec", "odejit", "выход"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    // --- Full PowerShell Cmdlets (delegated automatically to powershell.exe) ---
    CmdSpec {
        name: "Get-Service",
        aliases: &["gsv"],
        usage_en: "Get-Service [name]",
        usage_cz: "Get-Service [nazev]",
        desc_en: "List Windows system services and status (Running/Stopped)",
        desc_cz: "Vypise systemove sluzby Windows a jejich stav (Running/Stopped)",
        desc_ru: "Показывает службы Windows и их статус (Running/Stopped)",
        keywords: &["service", "services", "status", "windows", "sluzba", "sluzby", "stav", "службы", "служба"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "| Where-Object { $_.Status -eq 'Running' }", desc_en: "Show currently running services only", desc_cz: "Jen aktualne bezici sluzby", desc_ru: "Только запущенные службы", keywords: &["running", "active", "bezici", "aktivni"] },
        ],
    },
    CmdSpec {
        name: "Restart-Service",
        aliases: &[],
        usage_en: "Restart-Service -Name <service_name>",
        usage_cz: "Restart-Service -Name <nazev_sluzby>",
        desc_en: "Restart a Windows system service",
        desc_cz: "Restartuje systemovou sluzbu Windows",
        desc_ru: "Перезапускает системную службу Windows",
        keywords: &["service", "services", "restart", "sluzba", "sluzby", "restartovat", "службы"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Name", desc_en: "Name of the service to restart", desc_cz: "Nazev sluzby k restartovani", desc_ru: "Имя службы для перезапуска", keywords: &["name", "nazev"] },
        ],
    },
    CmdSpec {
        name: "Start-Service",
        aliases: &[],
        usage_en: "Start-Service -Name <service_name>",
        usage_cz: "Start-Service -Name <nazev_sluzby>",
        desc_en: "Start a stopped Windows service",
        desc_cz: "Spusti zastavenou systemovou sluzbu",
        desc_ru: "Запускает остановленную службу Windows",
        keywords: &["service", "start", "sluzba", "spustit", "zapnout", "службы"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Name", desc_en: "Name of the service to start", desc_cz: "Nazev sluzby ke spusteni", desc_ru: "Имя службы для запуска", keywords: &["name", "nazev"] },
        ],
    },
    CmdSpec {
        name: "Stop-Service",
        aliases: &[],
        usage_en: "Stop-Service -Name <service_name>",
        usage_cz: "Stop-Service -Name <nazev_sluzby>",
        desc_en: "Stop a running Windows service",
        desc_cz: "Zastavi bezici systemovou sluzbu",
        desc_ru: "Останавливает запущенную службу Windows",
        keywords: &["service", "stop", "sluzba", "zastavit", "vypnout", "службы"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Name", desc_en: "Name of the service to stop", desc_cz: "Nazev sluzby k zastaveni", desc_ru: "Имя службы для остановки", keywords: &["name", "nazev"] },
        ],
    },
    CmdSpec {
        name: "Get-NetIPAddress",
        aliases: &[],
        usage_en: "Get-NetIPAddress [-AddressFamily IPv4]",
        usage_cz: "Get-NetIPAddress [-AddressFamily IPv4]",
        desc_en: "Show IP addresses for all network interfaces",
        desc_cz: "Zobrazi IP adresy vsech sitovych rozhrani",
        desc_ru: "Показывает IP-адреса всех сетевых интерфейсов",
        keywords: &["ip", "network", "address", "internet", "wifi", "ethernet", "sit", "adresa", "сеть"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-AddressFamily IPv4", desc_en: "IPv4 addresses only", desc_cz: "Pouze IPv4 adresy", desc_ru: "Только адреса IPv4", keywords: &["ipv4"] },
        ],
    },
    CmdSpec {
        name: "Get-NetAdapter",
        aliases: &[],
        usage_en: "Get-NetAdapter",
        usage_cz: "Get-NetAdapter",
        desc_en: "Show network adapters (Wi-Fi, Ethernet), speed, and status",
        desc_cz: "Zobrazi sitove karty (Wi-Fi, Ethernet), rychlost a stav",
        desc_ru: "Показывает сетевые адаптеры, скорость и статус",
        keywords: &["network", "wifi", "ethernet", "adapter", "mac", "sit", "karta", "сеть"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Test-NetConnection",
        aliases: &["tnc"],
        usage_en: "Test-NetConnection <server> [-Port 443]",
        usage_cz: "Test-NetConnection <server> [-Port 443]",
        desc_en: "Test server reachability and a specific TCP port",
        desc_cz: "Otestuje dostupnost serveru a konkretniho TCP portu",
        desc_ru: "Проверяет доступность сервера и TCP-порта",
        keywords: &["network", "port", "test", "ping", "internet", "sit", "spojeni", "diagnostika", "сеть", "порт"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "8.8.8.8", desc_en: "Test connectivity to Google DNS", desc_cz: "Test spojeni na Google DNS", desc_ru: "Тест соединения с Google DNS", keywords: &["google", "internet"] },
            ArgSpec { value: "google.com -Port 443", desc_en: "Test HTTPS port 443", desc_cz: "Test HTTPS portu 443", desc_ru: "Тест HTTPS-порта 443", keywords: &["https", "port", "web"] },
        ],
    },
    CmdSpec {
        name: "Get-NetTCPConnection",
        aliases: &[],
        usage_en: "Get-NetTCPConnection [-State Listen]",
        usage_cz: "Get-NetTCPConnection [-State Listen]",
        desc_en: "List open TCP ports and active connections (PS netstat)",
        desc_cz: "Vypise otevrene TCP porty a aktivni pripojeni (PowerShell netstat)",
        desc_ru: "Показывает открытые TCP-порты и соединения",
        keywords: &["port", "ports", "tcp", "network", "netstat", "porty", "sit", "pripojeni", "порт"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-State Listen", desc_en: "Show listening (open) ports only", desc_cz: "Zobrazi jen naslouchajici (otevrene) porty", desc_ru: "Только прослушиваемые (открытые) порты", keywords: &["open", "listen", "otevrene"] },
        ],
    },
    CmdSpec {
        name: "Get-Volume",
        aliases: &[],
        usage_en: "Get-Volume",
        usage_cz: "Get-Volume",
        desc_en: "Show drives, letters, free space, and health",
        desc_cz: "Zobrazi disky, pismena jednotek, volne misto a zdravi",
        desc_ru: "Показывает диски, буквы, свободное место и здоровье",
        keywords: &["disk", "drives", "space", "free", "ssd", "hdd", "disky", "misto", "volne", "kapacita", "velikost", "диск"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Get-Disk",
        aliases: &[],
        usage_en: "Get-Disk",
        usage_cz: "Get-Disk",
        desc_en: "Show physical disks, size, and health status",
        desc_cz: "Zobrazi fyzicke disky, velikost a jejich stav",
        desc_ru: "Показывает физические диски, размер и статус",
        keywords: &["disk", "drives", "ssd", "hdd", "hardware", "health", "disky", "zdravi", "диск"],
        admin_only: true,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Get-ExecutionPolicy",
        aliases: &[],
        usage_en: "Get-ExecutionPolicy [-List]",
        usage_cz: "Get-ExecutionPolicy [-List]",
        desc_en: "Show current PowerShell script execution policy",
        desc_cz: "Zobrazi aktualni politiku spousteni PowerShell skriptu",
        desc_ru: "Показывает политику выполнения скриптов PowerShell",
        keywords: &["policy", "script", "ps1", "politika", "skript", "opravneni", "povolit"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-List", desc_en: "Show policy for all scopes", desc_cz: "Zobrazi politiku pro vsechny urovne", desc_ru: "Показать политику для всех уровней", keywords: &["list", "all", "seznam", "vse"] },
        ],
    },
    CmdSpec {
        name: "Set-ExecutionPolicy",
        aliases: &[],
        usage_en: "Set-ExecutionPolicy RemoteSigned -Scope CurrentUser",
        usage_cz: "Set-ExecutionPolicy RemoteSigned -Scope CurrentUser",
        desc_en: "Allow or restrict running .ps1 scripts",
        desc_cz: "Povoli nebo omezi spousteni .ps1 skriptu",
        desc_ru: "Разрешить или ограничить запуск .ps1 скриптов",
        keywords: &["allow", "script", "ps1", "policy", "povolit", "skript", "politika", "nastavit"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "RemoteSigned -Scope CurrentUser", desc_en: "Safely allow local scripts for the current user", desc_cz: "Bezpecne povoli lokalni skripty pro aktualniho uzivatele", desc_ru: "Безопасно разрешить локальные скрипты для пользователя", keywords: &["allow", "safe", "povolit", "bezpecne", "uzivatel"] },
            ArgSpec { value: "Restricted", desc_en: "Disallow running scripts", desc_cz: "Zakaze spousteni skriptu", desc_ru: "Запретить запуск скриптов", keywords: &["block", "zakazat"] },
        ],
    },
    CmdSpec {
        name: "Invoke-WebRequest",
        aliases: &["iwr"],
        usage_en: "Invoke-WebRequest -Uri <URL> [-OutFile file]",
        usage_cz: "Invoke-WebRequest -Uri <URL> [-OutFile soubor]",
        desc_en: "Download a web page or file from the internet",
        desc_cz: "Stahne webovou stranku nebo soubor z internetu",
        desc_ru: "Скачивает веб-страницу или файл из интернета",
        keywords: &["download", "web", "http", "url", "api", "stahnout", "скачать"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Uri", desc_en: "Target URL address", desc_cz: "Cilova URL adresa", desc_ru: "Целевой URL-адрес", keywords: &["url", "address", "adresa"] },
            ArgSpec { value: "-OutFile", desc_en: "Destination path for downloaded file", desc_cz: "Cesta, kam ulozit stazeny soubor", desc_ru: "Путь для сохранения файла", keywords: &["save", "file", "ulozit", "soubor"] },
        ],
    },
    CmdSpec {
        name: "Get-FileHash",
        aliases: &[],
        usage_en: "Get-FileHash <file> [-Algorithm SHA256]",
        usage_cz: "Get-FileHash <soubor> [-Algorithm SHA256]",
        desc_en: "Compute a file checksum hash to verify integrity",
        desc_cz: "Spocita kontrolni soucet (hash) souboru pro overeni integrity",
        desc_ru: "Вычисляет контрольную сумму (хеш) файла",
        keywords: &["hash", "sha256", "md5", "checksum", "verify", "overit", "soucet", "kontrola"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Algorithm SHA256", desc_en: "Default secure SHA256 hash", desc_cz: "Vychozi bezpecny hash SHA256", desc_ru: "Безопасный хеш SHA256 по умолчанию", keywords: &["sha256"] },
            ArgSpec { value: "-Algorithm MD5", desc_en: "Legacy MD5 hash", desc_cz: "Klasicky hash MD5", desc_ru: "Классический хеш MD5", keywords: &["md5"] },
        ],
    },
    CmdSpec {
        name: "Compress-Archive",
        aliases: &[],
        usage_en: "Compress-Archive -Path <source> -DestinationPath <archive.zip>",
        usage_cz: "Compress-Archive -Path <zdroj> -DestinationPath <archiv.zip>",
        desc_en: "Pack files or folders into a ZIP archive",
        desc_cz: "Zabali soubory nebo slozku do ZIP archivu",
        desc_ru: "Упаковывает файлы или папку в ZIP-архив",
        keywords: &["zip", "archive", "compress", "zabalit", "archiv", "komprese", "komprimovat"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Path", desc_en: "Source files or folder to pack", desc_cz: "Co se ma zabalit", desc_ru: "Файлы или папка для упаковки", keywords: &["source", "zdroj"] },
            ArgSpec { value: "-DestinationPath", desc_en: "Output .zip file path", desc_cz: "Nazev vysledneho .zip souboru", desc_ru: "Имя выходного .zip файла", keywords: &["zip", "dest", "cil"] },
        ],
    },
    CmdSpec {
        name: "Expand-Archive",
        aliases: &[],
        usage_en: "Expand-Archive -Path <archive.zip> -DestinationPath <folder>",
        usage_cz: "Expand-Archive -Path <archiv.zip> -DestinationPath <slozka>",
        desc_en: "Extract a ZIP archive into a folder",
        desc_cz: "Rozbali ZIP archiv do zvolene slozky",
        desc_ru: "Распаковывает ZIP-архив в указанную папку",
        keywords: &["zip", "unzip", "extract", "archive", "rozbalit", "archiv", "extrahovat"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Path", desc_en: "Path to the .zip archive", desc_cz: "Cesta k .zip archivu", desc_ru: "Путь к .zip архиву", keywords: &["source", "zip", "zdroj"] },
            ArgSpec { value: "-DestinationPath", desc_en: "Target folder for extraction", desc_cz: "Cilova slozka pro rozbaleni", desc_ru: "Целевая папка для распаковки", keywords: &["dest", "folder", "cil", "slozka"] },
        ],
    },
    CmdSpec {
        name: "Get-WinEvent",
        aliases: &[],
        usage_en: "Get-WinEvent -LogName System -MaxEvents 20",
        usage_cz: "Get-WinEvent -LogName System -MaxEvents 20",
        desc_en: "Read Windows Event Logs (errors, warnings)",
        desc_cz: "Cte systemove protokoly udalosti Windows (chyby, varovani)",
        desc_ru: "Читает журналы событий Windows (ошибки, предупреждения)",
        keywords: &["log", "logs", "events", "errors", "windows", "logy", "chyby", "udalosti", "diagnostika"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-LogName System -MaxEvents 20", desc_en: "Last 20 events from the System log", desc_cz: "Poslednich 20 udalosti ze systemoveho logu", desc_ru: "Последние 20 событий системного журнала", keywords: &["system", "posledni"] },
            ArgSpec { value: "-LogName Application -MaxEvents 20", desc_en: "Last 20 events from the Application log", desc_cz: "Poslednich 20 udalosti z aplikacniho logu", desc_ru: "Последние 20 событий журнала приложений", keywords: &["app", "aplikace"] },
        ],
    },
    CmdSpec {
        name: "Get-HotFix",
        aliases: &[],
        usage_en: "Get-HotFix",
        usage_cz: "Get-HotFix",
        desc_en: "List installed Windows updates (KB)",
        desc_cz: "Vypise nainstalovane aktualizace Windows (KB)",
        desc_ru: "Показывает установленные обновления Windows (KB)",
        keywords: &["update", "updates", "windows", "kb", "patch", "aktualizace", "zaplaty"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Restart-Computer",
        aliases: &[],
        usage_en: "Restart-Computer [-Force]",
        usage_cz: "Restart-Computer [-Force]",
        desc_en: "Restart this computer",
        desc_cz: "Restartuje pocitac",
        desc_ru: "Перезагружает компьютер",
        keywords: &["restart", "reboot", "computer", "restartovat", "pocitac", "znovu", "перезагрузка"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Force", desc_en: "Force immediate restart", desc_cz: "Okamzity vynuceny restart", desc_ru: "Принудительная перезагрузка", keywords: &["force", "now", "hned", "vynutit"] },
        ],
    },
    CmdSpec {
        name: "Stop-Computer",
        aliases: &[],
        usage_en: "Stop-Computer [-Force]",
        usage_cz: "Stop-Computer [-Force]",
        desc_en: "Shut down this computer",
        desc_cz: "Vypne pocitac",
        desc_ru: "Выключает компьютер",
        keywords: &["shutdown", "poweroff", "computer", "vypnout", "pocitac", "выключить"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Force", desc_en: "Force immediate shutdown", desc_cz: "Okamzite vynucene vypnuti", desc_ru: "Принудительное выключение", keywords: &["force", "now", "hned", "vynutit"] },
        ],
    },
    // --- Classic Admin & Dev Tools ---
    CmdSpec {
        name: "sfc",
        aliases: &[],
        usage_en: "sfc /scannow",
        usage_cz: "sfc /scannow",
        desc_en: "Scan and repair corrupted Windows system files",
        desc_cz: "Kontrola a oprava poskozenych systemovych souboru Windows",
        desc_ru: "Проверка и восстановление системных файлов Windows",
        keywords: &["repair", "fix", "scan", "windows", "system", "opravit", "oprava", "kontrola", "poskozene", "sken", "починить"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "/scannow", desc_en: "Immediately scan and repair system files", desc_cz: "Okamzite zkontroluje a opravi systemove soubory", desc_ru: "Немедленно проверить и исправить файлы", keywords: &["repair", "scan", "opravit", "sken"] },
            ArgSpec { value: "/verifyonly", desc_en: "Verify only without making repairs", desc_cz: "Pouze zkontroluje bez uprav", desc_ru: "Только проверить без изменений", keywords: &["verify", "overit"] },
        ],
    },
    CmdSpec {
        name: "dism",
        aliases: &[],
        usage_en: "dism /Online /Cleanup-Image /RestoreHealth",
        usage_cz: "dism /Online /Cleanup-Image /RestoreHealth",
        desc_en: "Repair the Windows system image (Component Store)",
        desc_cz: "Oprava obrazu systemu Windows (Component Store)",
        desc_ru: "Восстановление образа системы Windows (Component Store)",
        keywords: &["repair", "fix", "image", "windows", "health", "opravit", "oprava", "obraz", "system", "zdravi", "починить"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "/Online /Cleanup-Image /RestoreHealth", desc_en: "Repair Windows image via Windows Update", desc_cz: "Opravi obraz Windows pres Windows Update", desc_ru: "Исправить образ через Центр обновления", keywords: &["repair", "restore", "opravit", "obnovit"] },
            ArgSpec { value: "/Online /Cleanup-Image /CheckHealth", desc_en: "Quick check of Windows image health", desc_cz: "Rychla kontrola zdravi systemu", desc_ru: "Быстрая проверка состояния образа", keywords: &["check", "kontrola"] },
        ],
    },
    CmdSpec {
        name: "chkdsk",
        aliases: &[],
        usage_en: "chkdsk C: [/f] [/r]",
        usage_cz: "chkdsk C: [/f] [/r]",
        desc_en: "Check and repair disk filesystem errors",
        desc_cz: "Kontrola a oprava chyb na disku",
        desc_ru: "Проверка и исправление ошибок на диске",
        keywords: &["disk", "check", "repair", "errors", "sectors", "kontrola", "opravit", "chyby", "sektory", "диск"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "C: /scan", desc_en: "Online scan of drive C: without reboot", desc_cz: "Online kontrola disku C: bez restartu", desc_ru: "Онлайн-проверка диска C: без перезагрузки", keywords: &["online", "scan", "rychla"] },
            ArgSpec { value: "C: /f /r", desc_en: "Fix errors and bad sectors (requires reboot)", desc_cz: "Opravi chyby a vadne sektory (vyzaduje restart)", desc_ru: "Исправить ошибки и сектора (нужна перезагрузка)", keywords: &["fix", "repair", "restart", "opravit"] },
        ],
    },
    CmdSpec {
        name: "netsh",
        aliases: &[],
        usage_en: "netsh <context> <command>  (e.g. netsh wlan show profiles)",
        usage_cz: "netsh <oblast> <prikaz>  (napr. netsh wlan show profiles)",
        desc_en: "Configure network, Wi-Fi, and Windows Firewall",
        desc_cz: "Konfigurace site, Wi-Fi a Windows Firewallu",
        desc_ru: "Настройка сети, Wi-Fi и брандмауэра Windows",
        keywords: &["network", "wifi", "internet", "reset", "firewall", "sit", "сеть"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "wlan show profiles", desc_en: "List saved Wi-Fi networks", desc_cz: "Zobrazi ulozene Wi-Fi site", desc_ru: "Показать сохранённые сети Wi-Fi", keywords: &["wifi"] },
            ArgSpec { value: "winsock reset", desc_en: "Reset the Winsock network catalog", desc_cz: "Resetuje sitovy katalog Winsock", desc_ru: "Сбросить сетевой каталог Winsock", keywords: &["reset", "fix", "opravit"] },
            ArgSpec { value: "int ip reset", desc_en: "Reset the TCP/IP stack", desc_cz: "Resetuje TCP/IP zasobnik", desc_ru: "Сбросить стек TCP/IP", keywords: &["reset", "ip"] },
        ],
    },
    CmdSpec {
        name: "powercfg",
        aliases: &[],
        usage_en: "powercfg </batteryreport|/energy|/list>",
        usage_cz: "powercfg </batteryreport|/energy|/list>",
        desc_en: "Power settings and battery diagnostics",
        desc_cz: "Nastaveni napajeni a diagnostika baterie",
        desc_ru: "Настройки питания и диагностика батареи",
        keywords: &["battery", "power", "energy", "baterie", "napajeni", "energie", "spotreba", "батарея"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "/batteryreport", desc_en: "Generate HTML battery health report", desc_cz: "Vygeneruje HTML report stavu baterie", desc_ru: "Создать HTML-отчёт о состоянии батареи", keywords: &["battery", "baterie"] },
            ArgSpec { value: "/list", desc_en: "List power schemes", desc_cz: "Vypise schemata napajeni", desc_ru: "Показать схемы питания", keywords: &["list", "seznam"] },
        ],
    },
    CmdSpec {
        name: "winget",
        aliases: &[],
        usage_en: "winget <search|install|upgrade|list|uninstall> [name]",
        usage_cz: "winget <search|install|upgrade|list|uninstall> [nazev]",
        desc_en: "Windows package manager - install and update apps",
        desc_cz: "Spravce balicku Windows - instalace a aktualizace programu",
        desc_ru: "Менеджер пакетов Windows — установка и обновление программ",
        keywords: &["install", "update", "upgrade", "app", "download", "instalovat", "aktualizovat", "program", "aplikace", "stahnout", "установить"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "upgrade --all", desc_en: "Update all installed programs", desc_cz: "Aktualizuje vsechny nainstalovane programy", desc_ru: "Обновить все установленные программы", keywords: &["update", "all", "aktualizovat", "vse"] },
            ArgSpec { value: "search", desc_en: "Search for a program to install", desc_cz: "Vyhleda program k instalaci", desc_ru: "Найти программу для установки", keywords: &["search", "hledat"] },
            ArgSpec { value: "install", desc_en: "Install a program", desc_cz: "Nainstaluje program", desc_ru: "Установить программу", keywords: &["install", "instalovat"] },
            ArgSpec { value: "list", desc_en: "List installed applications", desc_cz: "Vypise nainstalovane aplikace", desc_ru: "Показать установленные приложения", keywords: &["list", "seznam"] },
            ArgSpec { value: "uninstall", desc_en: "Uninstall an application", desc_cz: "Odinstaluje aplikaci", desc_ru: "Удалить приложение", keywords: &["uninstall", "odinstalovat", "smazat"] },
        ],
    },
    CmdSpec {
        name: "ipconfig",
        aliases: &[],
        usage_en: "ipconfig [/all|/flushdns|/renew]",
        usage_cz: "ipconfig [/all|/flushdns|/renew]",
        desc_en: "Show IP addresses or flush the DNS cache",
        desc_cz: "Rychly vypis IP adres nebo vycisteni DNS cache",
        desc_ru: "Показывает IP-адреса или очищает кэш DNS",
        keywords: &["ip", "network", "internet", "dns", "wifi", "mac", "sit", "сеть"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "/all", desc_en: "Detailed network adapter info", desc_cz: "Detailni informace o sitovych adapterech", desc_ru: "Подробные сведения о сетевых адаптерах", keywords: &["all", "detail", "vse"] },
            ArgSpec { value: "/flushdns", desc_en: "Clear the DNS cache", desc_cz: "Vymaze DNS cache", desc_ru: "Очистить кэш DNS", keywords: &["dns", "flush", "vycistit"] },
        ],
    },
    CmdSpec {
        name: "ping",
        aliases: &[],
        usage_en: "ping [-t] <host_or_ip>",
        usage_cz: "ping [-t] <adresa_nebo_ip>",
        desc_en: "Test host reachability and measure latency (ms)",
        desc_cz: "Overi dostupnost serveru a zmeri odezvu (ms)",
        desc_ru: "Проверяет доступность узла и задержку (мс)",
        keywords: &["network", "internet", "latency", "test", "sit", "odezva", "latence", "сеть"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "8.8.8.8", desc_en: "Test connectivity to Google DNS", desc_cz: "Test pripojeni k Google DNS", desc_ru: "Тест соединения с Google DNS", keywords: &["google", "test"] },
            ArgSpec { value: "1.1.1.1", desc_en: "Test connectivity to Cloudflare DNS", desc_cz: "Test pripojeni ke Cloudflare DNS", desc_ru: "Тест соединения с Cloudflare DNS", keywords: &["cloudflare"] },
            ArgSpec { value: "-t", desc_en: "Ping continuously until Ctrl+C", desc_cz: "Prubezny ping az do Ctrl+C", desc_ru: "Непрерывный пинг до Ctrl+C", keywords: &["continuous", "prubezny"] },
        ],
    },
    CmdSpec {
        name: "git",
        aliases: &[],
        usage_en: "git <command> [args]",
        usage_cz: "git <prikaz> [argumenty]",
        desc_en: "Version control (status, commit, push, pull...)",
        desc_cz: "Sprava verzi kodu (status, commit, push, pull...)",
        desc_ru: "Система контроля версий (status, commit, push, pull...)",
        keywords: &["repo", "code", "version", "commit", "push", "pull", "github", "repozitar", "kod", "verze"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "status", desc_en: "Show modified and untracked files", desc_cz: "Zobrazi upravene a nesledovane soubory", desc_ru: "Показать изменённые и новые файлы", keywords: &["status", "stav", "zmeny"] },
            ArgSpec { value: "add .", desc_en: "Stage all changes for commit", desc_cz: "Prida vsechny zmeny ke commitu", desc_ru: "Добавить все изменения в индекс", keywords: &["add", "pridat", "vse"] },
            ArgSpec { value: "commit -m \"\"", desc_en: "Commit staged changes with a message", desc_cz: "Ulozi zmeny s popiskem commitu", desc_ru: "Сохранить изменения с сообщением", keywords: &["save", "ulozit", "zprava"] },
            ArgSpec { value: "push", desc_en: "Upload commits to the remote server", desc_cz: "Nahraje commity na server", desc_ru: "Отправить коммиты на сервер", keywords: &["upload", "nahrat", "odeslat"] },
            ArgSpec { value: "pull", desc_en: "Fetch latest changes from server", desc_cz: "Stahne nejnovejsi zmeny ze serveru", desc_ru: "Скачать последние изменения", keywords: &["download", "stahnout"] },
            ArgSpec { value: "log --oneline -n 10", desc_en: "Last 10 commits", desc_cz: "Poslednich 10 commitu", desc_ru: "Последние 10 коммитов", keywords: &["history", "log", "historie"] },
            ArgSpec { value: "diff", desc_en: "Show line-by-line code changes", desc_cz: "Ukaze konkretni zmeny v kodu", desc_ru: "Показать различия в коде", keywords: &["diff", "rozdil"] },
            ArgSpec { value: "branch", desc_en: "List or create branches", desc_cz: "Vypise nebo vytvori vetve", desc_ru: "Показать или создать ветки", keywords: &["branch", "vetev"] },
            ArgSpec { value: "checkout", desc_en: "Switch branch", desc_cz: "Prepne vetev", desc_ru: "Переключить ветку", keywords: &["switch", "prepnout"] },
            ArgSpec { value: "clone", desc_en: "Clone a repository from URL", desc_cz: "Naklonuje repozitar z URL", desc_ru: "Клонировать репозиторий по URL", keywords: &["download", "stahnout"] },
        ],
    },
    CmdSpec {
        name: "cargo",
        aliases: &[],
        usage_en: "cargo <run|build|test|check> [args]",
        usage_cz: "cargo <run|build|test|check> [argumenty]",
        desc_en: "Rust package manager and build tool",
        desc_cz: "Spravce a prekladac projektu v jazyce Rust",
        desc_ru: "Менеджер пакетов и сборщик проектов Rust",
        keywords: &["rust", "compile", "build", "run", "test", "prelozit", "kompilace", "spustit"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "run", desc_en: "Build and run Rust project", desc_cz: "Prelozi a spusti Rust projekt", desc_ru: "Собрать и запустить проект", keywords: &["run", "spustit"] },
            ArgSpec { value: "build --release", desc_en: "Optimized release build", desc_cz: "Optimalizovany release build", desc_ru: "Оптимизированная release-сборка", keywords: &["release", "prelozit"] },
            ArgSpec { value: "test", desc_en: "Run all unit tests", desc_cz: "Spusti vsechny unit testy", desc_ru: "Запустить все unit-тесты", keywords: &["test", "testy"] },
            ArgSpec { value: "check", desc_en: "Fast check without generating .exe", desc_cz: "Rychla kontrola bez generovani .exe", desc_ru: "Быстрая проверка без сборки .exe", keywords: &["check", "kontrola"] },
            ArgSpec { value: "clippy", desc_en: "Linter and improvement suggestions", desc_cz: "Linter a navrhy na zlepseni kodu", desc_ru: "Линтер с подсказками", keywords: &["lint", "linter"] },
            ArgSpec { value: "fmt", desc_en: "Format source code", desc_cz: "Zformatuje zdrojovy kod", desc_ru: "Отформатировать код", keywords: &["format"] },
            ArgSpec { value: "install --path .", desc_en: "Install binary into .cargo\\bin", desc_cz: "Nainstaluje binarku do .cargo\\bin", desc_ru: "Установить бинарник в .cargo\\bin", keywords: &["install", "instalovat"] },
        ],
    },
    CmdSpec {
        name: "python",
        aliases: &["py"],
        usage_en: "python [script.py | -m module]",
        usage_cz: "python [skript.py | -m modul]",
        desc_en: "Run a Python script or console",
        desc_cz: "Spusti Python skript nebo konzoli",
        desc_ru: "Запускает скрипт Python или консоль",
        keywords: &["script", "py", "code", "skript", "program", "kod"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "--version", desc_en: "Show Python version", desc_cz: "Zobrazi verzi Pythonu", desc_ru: "Показать версию Python", keywords: &["version", "verze"] },
            ArgSpec { value: "-m pip install", desc_en: "Install a Python package", desc_cz: "Nainstaluje Python balicek", desc_ru: "Установить пакет Python", keywords: &["pip", "install", "instalovat"] },
            ArgSpec { value: "-m venv .venv", desc_en: "Create virtual environment .venv", desc_cz: "Vytvori virtualni prostredi .venv", desc_ru: "Создать виртуальное окружение .venv", keywords: &["venv"] },
        ],
    },
    CmdSpec {
        name: "npm",
        aliases: &[],
        usage_en: "npm <install|run|test> [package]",
        usage_cz: "npm <install|run|test> [balicek]",
        desc_en: "Node.js / JavaScript package manager",
        desc_cz: "Spravce balicku pro Node.js / JavaScript",
        desc_ru: "Менеджер пакетов для Node.js / JavaScript",
        keywords: &["node", "javascript", "packages", "install", "web", "balicky", "instalovat"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "install", desc_en: "Install dependencies from package.json", desc_cz: "Nainstaluje zavislosti z package.json", desc_ru: "Установить зависимости из package.json", keywords: &["install", "instalovat"] },
            ArgSpec { value: "run dev", desc_en: "Start development server", desc_cz: "Spusti vyvojovy server", desc_ru: "Запустить сервер разработки", keywords: &["dev", "server"] },
            ArgSpec { value: "run build", desc_en: "Build for production", desc_cz: "Sestavi produkcni build", desc_ru: "Собрать production-сборку", keywords: &["build"] },
        ],
    },
    CmdSpec {
        name: "code",
        aliases: &[],
        usage_en: "code [file_or_folder]",
        usage_cz: "code [soubor_nebo_slozka]",
        desc_en: "Open a file or folder in VS Code",
        desc_cz: "Otevre soubor nebo aktualni slozku ve VS Code",
        desc_ru: "Открыть файл или папку в VS Code",
        keywords: &["editor", "vscode", "open", "edit", "otevrit", "upravit", "kod"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: ".", desc_en: "Open current folder in VS Code", desc_cz: "Otevre aktualni slozku ve VS Code", desc_ru: "Открыть текущую папку в VS Code", keywords: &["current", "folder", "aktualni", "slozka"] },
        ],
    },
    CmdSpec {
        name: "explorer",
        aliases: &[],
        usage_en: "explorer [path]",
        usage_cz: "explorer [cesta]",
        desc_en: "Open Windows File Explorer at the given path",
        desc_cz: "Otevre Pruzkumnik souboru Windows v dane slozce",
        desc_ru: "Открыть Проводник Windows в указанной папке",
        keywords: &["explorer", "window", "open", "folder", "pruzkumnik", "okno", "otevrit", "slozka"],
        admin_only: false,
        dirs_only: true,
        args: &[
            ArgSpec { value: ".", desc_en: "Open current folder in Explorer", desc_cz: "Otevre aktualni slozku v Pruzkumniku", desc_ru: "Открыть текущую папку в Проводнике", keywords: &["current", "here", "aktualni", "tady"] },
        ],
    },
    CmdSpec {
        name: "rust-cmd",
        aliases: &[],
        usage_en: "rust-cmd",
        usage_cz: "rust-cmd",
        desc_en: "Launch Rust CMD",
        desc_cz: "Spusti Rust CMD",
        desc_ru: "Запустить Rust CMD",
        keywords: &["cmd", "switch", "shell", "prepnout"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
];

pub fn fold_czech(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        let mapped = match ch {
            'á' | 'Á' => 'a',
            'č' | 'Č' => 'c',
            'ď' | 'Ď' => 'd',
            'é' | 'É' | 'ě' | 'Ě' => 'e',
            'í' | 'Í' => 'i',
            'ň' | 'Ň' => 'n',
            'ó' | 'Ó' => 'o',
            'ř' | 'Ř' => 'r',
            'š' | 'Š' => 's',
            'ť' | 'Ť' => 't',
            'ú' | 'Ú' | 'ů' | 'Ů' => 'u',
            'ý' | 'Ý' => 'y',
            'ž' | 'Ž' => 'z',
            other => {
                for lc in other.to_lowercase() {
                    out.push(lc);
                }
                continue;
            }
        };
        out.push(mapped);
    }
    out
}

fn find_cmd_spec(name: &str) -> Option<&'static CmdSpec> {
    let lower = name.to_ascii_lowercase();
    let stripped = lower
        .strip_suffix(".exe")
        .or_else(|| lower.strip_suffix(".cmd"))
        .or_else(|| lower.strip_suffix(".bat"))
        .or_else(|| lower.strip_suffix(".ps1"))
        .unwrap_or(&lower);
    CATALOG.iter().find(|spec| {
        spec.name.eq_ignore_ascii_case(stripped)
            || spec.aliases.iter().any(|a| a.eq_ignore_ascii_case(stripped))
    })
}

fn usage_prefix(lang: UiLang) -> &'static str {
    match lang {
        UiLang::En => "Usage:",
        UiLang::Cz => "Pouziti:",
        UiLang::Ru => "Использование:",
    }
}

pub fn compute_suggestions(
    line: &str,
    cursor: usize,
    history: &[String],
    path_cache: &Arc<RwLock<HashSet<String>>>,
    is_admin: bool,
    force_empty_menu: bool,
    lang: UiLang,
) -> SuggestionResult {
    let chars: Vec<char> = line.chars().collect();
    let cursor = cursor.min(chars.len());
    let before: String = chars[..cursor].iter().collect();

    let seg_start = find_segment_start(&before);
    let prefix_before_seg = &before[..seg_start];
    let segment = &before[seg_start..];
    let leading_ws_len = segment.len() - segment.trim_start().len();
    let seg_prefix = format!("{}{}", prefix_before_seg, &segment[..leading_ws_len]);
    let trimmed_seg = segment.trim_start();

    if trimmed_seg.is_empty() {
        if !force_empty_menu {
            return SuggestionResult::default();
        }
        return build_starter_suggestions(&seg_prefix, is_admin, lang);
    }

    let (token_start_in_seg, current_token_raw, cmd_word, in_arg_pos) =
        analyze_segment(trimmed_seg);
    let prefix_before_token = format!("{}{}", seg_prefix, &trimmed_seg[..token_start_in_seg]);

    // PowerShell variable completion even in command position (`$env:...`, `$PWD`, etc.)
    if current_token_raw.starts_with('$') {
        return suggest_ps_vars(&prefix_before_token, current_token_raw, lang);
    }

    if !in_arg_pos && !current_token_raw.contains('\\') && !current_token_raw.contains('/') {
        return suggest_commands(
            &before,
            &prefix_before_token,
            current_token_raw,
            history,
            path_cache,
            is_admin,
            lang,
        );
    }

    suggest_arguments(
        &before,
        &prefix_before_token,
        cmd_word,
        current_token_raw,
        history,
        path_cache,
        is_admin,
        lang,
    )
}

fn suggest_ps_vars(prefix_before_token: &str, raw_token: &str, lang: UiLang) -> SuggestionResult {
    let lower = raw_token.to_ascii_lowercase();
    let mut items = Vec::new();

    if lower.starts_with("$env:") {
        let var_prefix = &lower[5..];
        let mut vars: Vec<(String, String)> = env::vars()
            .filter(|(k, _)| k.to_ascii_lowercase().starts_with(var_prefix))
            .collect();
        vars.sort_by_key(|(k, _)| k.to_ascii_lowercase());
        for (k, v) in vars.into_iter().take(7) {
            let label = format!("$env:{}", k);
            items.push(SuggestionItem {
                label: label.clone(),
                replace_prefix: format!("{}{}", prefix_before_token, label),
                desc: format!("= {}", truncate_str(&v, 44)),
                usage: None,
                kind: ItemKind::EnvVar,
                score: 900,
            });
        }
        return SuggestionResult {
            hint: Some(match lang {
                UiLang::En => "Environment variable: read `$env:VAR` or set `$env:VAR = 'value'`",
                UiLang::Cz => "Promenna prostredi: cteni `$env:VAR` nebo zapis `$env:VAR = 'hodnota'`",
                UiLang::Ru => "Переменная окружения: чтение `$env:VAR` или запись `$env:VAR = 'значение'`",
            }.to_string()),
            items,
        };
    }

    let builtins: &[(&str, &str, &str, &str)] = &[
        ("$env:", "Access environment variables (e.g. $env:PATH)", "Pristup k promennym prostredi (napr. $env:PATH)", "Доступ к переменным окружения (напр. $env:PATH)"),
        ("$PWD", "Current working directory path", "Cesta k aktualnimu pracovnimu adresari", "Путь к текущему рабочему каталогу"),
        ("$HOME", "Current user's home folder", "Domovska slozka aktualniho uzivatele", "Домашняя папка текущего пользователя"),
        ("$LASTEXITCODE", "Exit code of the last command (0 = OK)", "Navratovy kod posledniho prikazu (0 = OK)", "Код возврата последней команды (0 = OK)"),
        ("$?", "True if the last command succeeded, else False", "True pokud posledni prikaz uspel, jinak False", "True если последняя команда успешна, иначе False"),
    ];
    for (idx, &(name, desc_en, desc_cz, desc_ru)) in builtins.iter().enumerate() {
        if name.to_ascii_lowercase().starts_with(&lower) {
            let desc = match lang {
                UiLang::En => desc_en,
                UiLang::Cz => desc_cz,
                UiLang::Ru => desc_ru,
            };
            items.push(SuggestionItem {
                label: name.to_string(),
                replace_prefix: format!("{}{}", prefix_before_token, name),
                desc: desc.to_string(),
                usage: None,
                kind: ItemKind::EnvVar,
                score: 900 - idx as i32,
            });
        }
    }

    SuggestionResult {
        hint: Some(match lang {
            UiLang::En => "PowerShell variables ($env:VAR, $PWD, $HOME, $LASTEXITCODE, $?)",
            UiLang::Cz => "PowerShell promenne ($env:VAR, $PWD, $HOME, $LASTEXITCODE, $?)",
            UiLang::Ru => "Переменные PowerShell ($env:VAR, $PWD, $HOME, $LASTEXITCODE, $?)",
        }.to_string()),
        items,
    }
}

fn find_segment_start(before: &str) -> usize {
    let bytes = before.as_bytes();
    let mut quote: Option<u8> = None;
    let mut last_sep = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        match b {
            b'"' | b'\'' => {
                if quote == Some(b) {
                    quote = None;
                } else if quote.is_none() {
                    quote = Some(b);
                }
            }
            b'|' | b';' if quote.is_none() => {
                last_sep = i + 1;
            }
            b'&' if quote.is_none() && i + 1 < bytes.len() && bytes[i + 1] == b'&' => {
                last_sep = i + 2;
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }
    last_sep
}

fn analyze_segment(seg: &str) -> (usize, &str, &str, bool) {
    let mut quote: Option<char> = None;
    let mut first_word_end: Option<usize> = None;
    let mut token_start = 0usize;

    for (idx, ch) in seg.char_indices() {
        if ch == '"' || ch == '\'' {
            if quote == Some(ch) {
                quote = None;
            } else if quote.is_none() {
                quote = Some(ch);
            }
        } else if quote.is_none() && ch.is_whitespace() {
            if first_word_end.is_none() {
                first_word_end = Some(idx);
            }
            token_start = idx + ch.len_utf8();
        }
    }

    match first_word_end {
        None => (0, seg, seg.trim_matches('"').trim_matches('\''), false),
        Some(end) => {
            let cmd = seg[..end].trim_matches('"').trim_matches('\'');
            let tok = &seg[token_start..];
            (token_start, tok, cmd, true)
        }
    }
}

fn build_starter_suggestions(seg_prefix: &str, is_admin: bool, lang: UiLang) -> SuggestionResult {
    let starter_names: &[&str] = if is_admin {
        &[
            "sfc",
            "dism",
            "Get-Service",
            "Restart-Service",
            "Get-Disk",
            "Get-Process",
            "Stop-Process",
            "winget",
            "Get-SystemInfo",
            "Get-Help",
        ]
    } else {
        &[
            "Get-ChildItem",
            "Set-Location",
            "Get-Process",
            "Find-File",
            "Select-String",
            "Get-Volume",
            "Get-NetIPAddress",
            "winget",
            "git",
            "admin",
            "Get-Help",
        ]
    };

    let mut items = Vec::new();
    for (idx, &name) in starter_names.iter().enumerate() {
        if let Some(spec) = find_cmd_spec(name) {
            let kind = if spec.admin_only {
                ItemKind::Admin
            } else if is_builtin_spec(spec.name) {
                ItemKind::Builtin
            } else {
                ItemKind::External
            };
            items.push(SuggestionItem {
                label: spec.name.to_string(),
                replace_prefix: format!("{}{}", seg_prefix, spec.name),
                desc: spec.desc(lang).to_string(),
                usage: Some(spec.usage(lang).to_string()),
                kind,
                score: 100 - idx as i32,
            });
        }
    }

    let hint = Some(match (is_admin, lang) {
        (true, UiLang::En) => "Admin mode: pick a command or type a keyword (repair, service, disk, process)",
        (false, UiLang::En) => "Pick a command or type a keyword (find, delete, process, network, disk, theme)",
        (true, UiLang::Cz) => "Admin rezim: vyber prikaz nebo napis ceske slovo (opravit, sluzby, disk, proces)",
        (false, UiLang::Cz) => "Vyber prikaz nebo napis ceske slovo (najit, smazat, proces, sit, disk, barva)",
        (true, UiLang::Ru) => "Режим Admin: выберите команду или слово (починить, службы, диск, процесс)",
        (false, UiLang::Ru) => "Выберите команду или слово (найти, удалить, процесс, сеть, диск, тема)",
    }.to_string());

    SuggestionResult { hint, items }
}

fn is_builtin_spec(name: &str) -> bool {
    crate::builtins::BUILTIN_NAMES
        .iter()
        .any(|b| b.eq_ignore_ascii_case(name))
}

fn suggest_commands(
    full_before: &str,
    prefix_before_token: &str,
    raw_token: &str,
    history: &[String],
    path_cache: &Arc<RwLock<HashSet<String>>>,
    is_admin: bool,
    lang: UiLang,
) -> SuggestionResult {
    let query = raw_token.trim_start_matches('"').trim_start_matches('\'');
    let lower_q = query.to_ascii_lowercase();
    let folded_q = fold_czech(query);
    let lower_full = full_before.to_ascii_lowercase();

    let mut items: Vec<SuggestionItem> = Vec::new();
    let mut seen_labels: HashSet<String> = HashSet::new();

    let hist_desc = match lang {
        UiLang::En => "From command history",
        UiLang::Cz => "Z historie prikazu",
        UiLang::Ru => "Из истории команд",
    };

    // 1) History matches (max 2)
    let mut hist_added = 0usize;
    for entry in history.iter().rev() {
        if entry.len() > full_before.len()
            && entry.to_ascii_lowercase().starts_with(&lower_full)
        {
            let key = entry.to_ascii_lowercase();
            if seen_labels.insert(key) {
                items.push(SuggestionItem {
                    label: entry.clone(),
                    replace_prefix: entry.clone(),
                    desc: hist_desc.to_string(),
                    usage: None,
                    kind: ItemKind::History,
                    score: 1000 - hist_added as i32,
                });
                hist_added += 1;
                if hist_added >= 2 {
                    break;
                }
            }
        }
    }

    // 2) Catalog matches (exact prefix on name/alias, substring, or multilingual keyword/description)
    let mut any_keyword_only = false;
    for spec in CATALOG {
        let name_low = spec.name.to_ascii_lowercase();
        let mut score: Option<i32> = None;
        let mut matched_label = spec.name.to_string();

        if name_low == lower_q {
            score = Some(920);
        } else if name_low.starts_with(&lower_q) {
            score = Some(860 - (name_low.len() as i32).min(40));
        } else if let Some(&alias) = spec
            .aliases
            .iter()
            .find(|a| a.to_ascii_lowercase().starts_with(&lower_q))
        {
            matched_label = alias.to_string();
            score = Some(830 - (alias.len() as i32).min(40));
        } else if lower_q.len() >= 2 && name_low.contains(&lower_q) {
            score = Some(620);
        } else if folded_q.chars().count() >= 2 {
            let kw_prefix = spec
                .keywords
                .iter()
                .any(|kw| fold_czech(kw).starts_with(&folded_q));
            let kw_contains = !kw_prefix
                && spec
                    .keywords
                    .iter()
                    .any(|kw| fold_czech(kw).contains(&folded_q));
            let desc_contains = !kw_prefix
                && !kw_contains
                && (fold_czech(spec.desc_en).contains(&folded_q)
                    || fold_czech(spec.desc_cz).contains(&folded_q)
                    || fold_czech(spec.desc_ru).contains(&folded_q));

            if kw_prefix {
                score = Some(700);
                any_keyword_only = true;
            } else if kw_contains {
                score = Some(580);
                any_keyword_only = true;
            } else if desc_contains {
                score = Some(500);
                any_keyword_only = true;
            }
        }

        if let Some(mut s) = score {
            if spec.admin_only {
                s += if is_admin { 45 } else { -15 };
            }
            if is_builtin_spec(spec.name) {
                s += 15;
            }
            let key = matched_label.to_ascii_lowercase();
            if seen_labels.insert(key) {
                let kind = if spec.admin_only {
                    ItemKind::Admin
                } else if is_builtin_spec(spec.name) {
                    ItemKind::Builtin
                } else {
                    ItemKind::External
                };
                items.push(SuggestionItem {
                    label: matched_label.clone(),
                    replace_prefix: format!("{}{}", prefix_before_token, matched_label),
                    desc: spec.desc(lang).to_string(),
                    usage: Some(spec.usage(lang).to_string()),
                    kind,
                    score: s,
                });
            }
        }
    }

    // 3) PATH executables prefix match
    if lower_q.len() >= 2 {
        let path_desc = match lang {
            UiLang::En => "Program in PATH",
            UiLang::Cz => "Program v PATH",
            UiLang::Ru => "Программа в PATH",
        };
        if let Ok(cache) = path_cache.read() {
            let mut path_hits: Vec<String> = cache
                .iter()
                .filter(|c| c.starts_with(&lower_q))
                .cloned()
                .collect();
            path_hits.sort();
            for cmd in path_hits.into_iter().take(12) {
                if seen_labels.insert(cmd.to_ascii_lowercase()) {
                    items.push(SuggestionItem {
                        label: cmd.clone(),
                        replace_prefix: format!("{}{}", prefix_before_token, cmd),
                        desc: path_desc.to_string(),
                        usage: None,
                        kind: ItemKind::External,
                        score: 420 - (cmd.len() as i32).min(40),
                    });
                }
            }
        }
    }

    items.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.label.cmp(&b.label)));
    items.truncate(7);

    let hint = if let Some(first) = items.first() {
        if let Some(ref usage) = first.usage {
            Some(format!("{} {}  -  {}", usage_prefix(lang), usage, first.desc))
        } else if any_keyword_only {
            Some(match lang {
                UiLang::En => format!("Suggestions for \"{}\" (use arrows and press Tab):", query),
                UiLang::Cz => format!("Navrhy pro \"{}\" (vyber sipkami a stiskni Tab):", query),
                UiLang::Ru => format!("Подсказки для \"{}\" (выберите стрелками и нажмите Tab):", query),
            })
        } else {
            None
        }
    } else if query.chars().count() >= 2 {
        Some(match lang {
            UiLang::En => format!(
                "Unknown command \"{}\" - try 'help' or a keyword (network, process, disk, service)",
                query
            ),
            UiLang::Cz => format!(
                "Neznamy prikaz \"{}\" - zkus 'help' nebo ceske slovo (sit, proces, disk, sluzby)",
                query
            ),
            UiLang::Ru => format!(
                "Неизвестная команда \"{}\" - попробуй 'help' или слово (сеть, процесс, диск, службы)",
                query
            ),
        })
    } else {
        None
    };

    SuggestionResult { hint, items }
}

fn suggest_arguments(
    full_before: &str,
    prefix_before_token: &str,
    cmd_word: &str,
    raw_token: &str,
    history: &[String],
    path_cache: &Arc<RwLock<HashSet<String>>>,
    is_admin: bool,
    lang: UiLang,
) -> SuggestionResult {
    let spec = find_cmd_spec(cmd_word);
    let trimmed_tok = raw_token.trim_start_matches('"').trim_start_matches('\'');
    let lower_tok = trimmed_tok.to_ascii_lowercase();
    let folded_tok = fold_czech(trimmed_tok);
    let lower_full = full_before.to_ascii_lowercase();

    let mut items: Vec<SuggestionItem> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    let hist_desc = match lang {
        UiLang::En => "From command history",
        UiLang::Cz => "Z historie prikazu",
        UiLang::Ru => "Из истории команд",
    };

    // 1) History matches for the full line (max 2)
    let mut hist_added = 0usize;
    for entry in history.iter().rev() {
        if entry.len() > full_before.len()
            && entry.to_ascii_lowercase().starts_with(&lower_full)
        {
            let rest = &entry[prefix_before_token.len()..];
            if !rest.is_empty() && seen.insert(entry.to_ascii_lowercase()) {
                items.push(SuggestionItem {
                    label: rest.to_string(),
                    replace_prefix: entry.clone(),
                    desc: hist_desc.to_string(),
                    usage: None,
                    kind: ItemKind::History,
                    score: 1000 - hist_added as i32,
                });
                hist_added += 1;
                if hist_added >= 2 {
                    break;
                }
            }
        }
    }

    // 2) Command-specific subcommands / flags / templates
    if let Some(cmd_spec) = spec {
        for (idx, arg) in cmd_spec.args.iter().enumerate() {
            let val_low = arg.value.to_ascii_lowercase();
            let matches_arg = lower_tok.is_empty()
                || val_low.starts_with(&lower_tok)
                || (lower_tok.len() >= 2 && val_low.contains(&lower_tok))
                || (folded_tok.chars().count() >= 2
                    && (arg.keywords.iter().any(|k| fold_czech(k).contains(&folded_tok))
                        || fold_czech(arg.desc_en).contains(&folded_tok)
                        || fold_czech(arg.desc_cz).contains(&folded_tok)
                        || fold_czech(arg.desc_ru).contains(&folded_tok)));
            if matches_arg && seen.insert(val_low) {
                items.push(SuggestionItem {
                    label: arg.value.to_string(),
                    replace_prefix: format!("{}{}", prefix_before_token, arg.value),
                    desc: arg.desc(lang).to_string(),
                    usage: None,
                    kind: ItemKind::Arg,
                    score: 880 - idx as i32,
                });
            }
        }
    }

    // 3) Special case: `admin <cmd>` or `ps-exec <cmd>` or `Measure-Command <cmd>`
    if matches!(
        cmd_word.to_ascii_lowercase().as_str(),
        "admin" | "sudo" | "elevate" | "ps-exec" | "pwsh-raw" | "measure-command"
    ) {
        let boost_admin = matches!(cmd_word.to_ascii_lowercase().as_str(), "admin" | "sudo" | "elevate");
        let sub = suggest_commands(
            full_before,
            prefix_before_token,
            raw_token,
            &[],
            path_cache,
            is_admin || boost_admin,
            lang,
        );
        for mut it in sub.items {
            if seen.insert(it.label.to_ascii_lowercase()) {
                it.score -= 50;
                items.push(it);
            }
        }
    }

    // 4) Filesystem completions
    let skip_fs = matches!(
        cmd_word.to_ascii_lowercase().as_str(),
        "theme"
            | "lang"
            | "ping"
            | "ipconfig"
            | "sfc"
            | "dism"
            | "winget"
            | "get-process"
            | "gps"
            | "ps"
            | "stop-process"
            | "spps"
            | "kill"
            | "get-service"
            | "start-service"
            | "stop-service"
            | "restart-service"
            | "set-executionpolicy"
            | "test-netconnection"
    ) && !trimmed_tok.contains('\\')
        && !trimmed_tok.contains('/');

    if !skip_fs {
        let dirs_only = spec.map(|s| s.dirs_only).unwrap_or(false);
        let (dir_prefix, file_prefix) = match trimmed_tok.rfind(|c| c == '\\' || c == '/') {
            Some(pos) => (&trimmed_tok[..=pos], &trimmed_tok[pos + 1..]),
            None => ("", trimmed_tok),
        };
        let search_dir = if dir_prefix.is_empty() {
            Path::new(".")
        } else {
            Path::new(dir_prefix)
        };
        let lower_file = file_prefix.to_ascii_lowercase();

        let dir_desc = match lang {
            UiLang::En => "Folder",
            UiLang::Cz => "Slozka",
            UiLang::Ru => "Папка",
        };

        if let Ok(entries) = fs::read_dir(search_dir) {
            let mut fs_dirs: Vec<(String, String)> = Vec::new();
            let mut fs_files: Vec<(String, String, u64)> = Vec::new();

            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if !name.to_ascii_lowercase().starts_with(&lower_file) {
                    continue;
                }
                let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
                if is_dir {
                    let full = format!("{}{}\\", dir_prefix, name);
                    fs_dirs.push((name, full));
                } else if !dirs_only {
                    let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                    let full = format!("{}{}", dir_prefix, name);
                    fs_files.push((name, full, size));
                }
            }

            fs_dirs.sort_by_key(|(n, _)| n.to_ascii_lowercase());
            fs_files.sort_by_key(|(n, _, _)| n.to_ascii_lowercase());

            for (_, full) in fs_dirs.into_iter().take(6) {
                let formatted = quote_if_spaces(&full);
                if seen.insert(full.to_ascii_lowercase()) {
                    items.push(SuggestionItem {
                        label: full,
                        replace_prefix: format!("{}{}", prefix_before_token, formatted),
                        desc: dir_desc.to_string(),
                        usage: None,
                        kind: ItemKind::Dir,
                        score: 720,
                    });
                }
            }
            for (_, full, size) in fs_files.into_iter().take(6) {
                let formatted = quote_if_spaces(&full);
                if seen.insert(full.to_ascii_lowercase()) {
                    let file_desc = match lang {
                        UiLang::En => format!("File ({})", format_size(size)),
                        UiLang::Cz => format!("Soubor ({})", format_size(size)),
                        UiLang::Ru => format!("Файл ({})", format_size(size)),
                    };
                    items.push(SuggestionItem {
                        label: full,
                        replace_prefix: format!("{}{}", prefix_before_token, formatted),
                        desc: file_desc,
                        usage: None,
                        kind: ItemKind::File,
                        score: 680,
                    });
                }
            }
        }
    }

    items.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.label.cmp(&b.label)));
    items.truncate(7);

    let hint = if let Some(cmd_spec) = spec {
        let admin_note = if cmd_spec.admin_only && !is_admin {
            match lang {
                UiLang::En => "  [requires Admin - try: admin ...]",
                UiLang::Cz => "  [vyzaduje Admin - zkus: admin ...]",
                UiLang::Ru => "  [нужен Admin - попробуй: admin ...]",
            }
        } else {
            ""
        };
        Some(format!(
            "{} {}  -  {}{}",
            usage_prefix(lang),
            cmd_spec.usage(lang),
            cmd_spec.desc(lang),
            admin_note
        ))
    } else {
        None
    };

    SuggestionResult { hint, items }
}

fn quote_if_spaces(s: &str) -> String {
    if s.contains(' ') {
        format!("\"{}\"", s)
    } else {
        s.to_string()
    }
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (idx, ch) in s.chars().enumerate() {
        if idx >= max_chars {
            out.push_str("...");
            break;
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_czech_keyword_suggests_ps_cmdlets() {
        let cache = Arc::new(RwLock::new(HashSet::new()));
        let res = compute_suggestions("proces", 6, &[], &cache, false, false, UiLang::Cz);
        assert!(res.items.iter().any(|i| i.label == "Get-Process"));
    }

    #[test]
    fn test_english_keyword_search_and_hint() {
        let cache = Arc::new(RwLock::new(HashSet::new()));
        let res = compute_suggestions("process", 7, &[], &cache, false, false, UiLang::En);
        assert!(res.items.iter().any(|i| i.label == "Get-Process"));
        assert!(res.hint.as_deref().unwrap_or("").starts_with("Usage:"));
    }

    #[test]
    fn test_russian_keyword_search_and_hint() {
        let cache = Arc::new(RwLock::new(HashSet::new()));
        let res = compute_suggestions("службы", 6, &[], &cache, true, false, UiLang::Ru);
        assert!(res.items.iter().any(|i| i.label == "Get-Service" || i.label == "Restart-Service"));
        assert!(res.hint.as_deref().unwrap_or("").starts_with("Использование:"));
    }

    #[test]
    fn test_ps_var_suggestions() {
        let cache = Arc::new(RwLock::new(HashSet::new()));
        let res = compute_suggestions("$env:P", 6, &[], &cache, false, false, UiLang::En);
        assert!(res.items.iter().any(|i| i.label.eq_ignore_ascii_case("$env:PATH")));
    }

    #[test]
    fn test_admin_boosts_ps_admin_cmdlets() {
        let cache = Arc::new(RwLock::new(HashSet::new()));
        let res = compute_suggestions("sluzb", 5, &[], &cache, true, false, UiLang::Cz);
        assert!(res.items.iter().any(|i| i.label == "Restart-Service" || i.label == "Get-Service"));
    }

    #[test]
    fn test_theme_includes_powershell() {
        let cache = Arc::new(RwLock::new(HashSet::new()));
        let res = compute_suggestions("theme ", 6, &[], &cache, false, false, UiLang::En);
        assert!(res.items.iter().any(|i| i.label == "powershell"));
    }
}
