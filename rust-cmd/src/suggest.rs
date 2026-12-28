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
    /// Text shown in the left column of the popup menu.
    pub label: String,
    /// Full replacement for the line (up to cursor, plus any trailing text after cursor preserved separately).
    pub replace_prefix: String,
    /// Short localized description shown on the right.
    pub desc: String,
    /// Optional syntax usage hint for this command.
    pub usage: Option<String>,
    pub kind: ItemKind,
    /// Higher = better rank.
    pub score: i32,
}

#[derive(Clone, Debug, Default)]
pub struct SuggestionResult {
    /// Optional top hint line showing required syntax / what to type next.
    pub hint: Option<String>,
    /// Candidate items for the live menu (sorted best-first, capped).
    pub items: Vec<SuggestionItem>,
}

const CATALOG: &[CmdSpec] = &[
    // --- Rust CMD Builtins ---
    CmdSpec {
        name: "dir",
        aliases: &["ls"],
        usage_en: "dir [-s] [path]",
        usage_cz: "dir [-s] [cesta]",
        desc_en: "List files and folders in a directory",
        desc_cz: "Vypise soubory a slozky v adresari",
        desc_ru: "Показывает файлы и папки в каталоге",
        keywords: &[
            "list", "files", "folders", "directory", "contents",
            "seznam", "soubory", "slozky", "obsah", "vypis", "adresar",
            "список", "файлы", "папки", "каталог",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec {
                value: "-s",
                desc_en: "Recursive summary (file count and total size)",
                desc_cz: "Rekurzivni souhrn (pocet souboru a celkova velikost)",
                desc_ru: "Рекурсивная сводка (файлы и общий размер)",
                keywords: &["recursive", "size", "total", "rekurzivni", "velikost", "celkem", "podslozky", "размер"],
            },
            ArgSpec {
                value: "/s",
                desc_en: "Recursive summary (CMD style)",
                desc_cz: "Rekurzivni souhrn (CMD styl)",
                desc_ru: "Рекурсивная сводка (стиль CMD)",
                keywords: &["recursive", "rekurzivni", "podslozky"],
            },
        ],
    },
    CmdSpec {
        name: "cd",
        aliases: &["chdir"],
        usage_en: "cd <folder>  (e.g. cd .. or cd C:\\Users)",
        usage_cz: "cd <adresar>  (napr. cd .. nebo cd C:\\Users)",
        desc_en: "Change the current working directory",
        desc_cz: "Zmeni aktualni pracovni adresar",
        desc_ru: "Меняет текущий рабочий каталог",
        keywords: &[
            "folder", "directory", "path", "open", "back", "goto",
            "prejit", "slozka", "adresar", "cesta", "zpet", "otevrit",
            "папка", "каталог", "перейти", "назад",
        ],
        admin_only: false,
        dirs_only: true,
        args: &[
            ArgSpec {
                value: "..",
                desc_en: "Go up one level (parent folder)",
                desc_cz: "O jednu uroven vyse (nadrazena slozka)",
                desc_ru: "На уровень выше (родительская папка)",
                keywords: &["up", "parent", "back", "zpet", "nahoru", "vyse", "назад", "вверх"],
            },
            ArgSpec {
                value: "\\",
                desc_en: "Root directory of the current drive",
                desc_cz: "Korenovy adresar aktualniho disku",
                desc_ru: "Корневой каталог текущего диска",
                keywords: &["root", "drive", "koren", "disk", "корень"],
            },
            ArgSpec {
                value: "/d",
                desc_en: "Also switch drive letter if needed",
                desc_cz: "Umozni prepnout i pismeno disku",
                desc_ru: "Также переключить букву диска",
                keywords: &["drive", "disk", "jednotka", "диск"],
            },
        ],
    },
    CmdSpec {
        name: "pwd",
        aliases: &[],
        usage_en: "pwd",
        usage_cz: "pwd",
        desc_en: "Show the current working directory path",
        desc_cz: "Ukaze cestu k aktualnimu adresari",
        desc_ru: "Показывает путь к текущему каталогу",
        keywords: &[
            "where", "path", "current", "directory", "folder",
            "kde", "cesta", "adresar", "aktualni", "slozka",
            "где", "путь", "каталог",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "find",
        aliases: &["fd"],
        usage_en: "find <pattern> [path] [--all]",
        usage_cz: "find <vzor> [cesta] [--all]",
        desc_en: "Fast parallel file search by name",
        desc_cz: "Rychle paralelni hledani souboru podle nazvu",
        desc_ru: "Быстрый параллельный поиск файлов по имени",
        keywords: &[
            "search", "locate", "file", "where",
            "najit", "hledat", "vyhledat", "soubor", "kde",
            "найти", "поиск", "файл",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec {
                value: "--all",
                desc_en: "Also search .git, node_modules, and target",
                desc_cz: "Prohledat i .git, node_modules a target",
                desc_ru: "Искать также в .git, node_modules и target",
                keywords: &["all", "hidden", "vse", "vsechny", "skryte", "все"],
            },
        ],
    },
    CmdSpec {
        name: "grep",
        aliases: &["findstr"],
        usage_en: "grep <text> [path] [--all]",
        usage_cz: "grep <text> [cesta] [--all]",
        desc_en: "Fast text search inside files or piped output",
        desc_cz: "Rychle hledani textu uvnitr souboru nebo v roure",
        desc_ru: "Быстрый поиск текста в файлах или потоке",
        keywords: &[
            "search", "text", "content", "inside", "line", "match",
            "hledat", "najit", "text", "obsah", "uvnitr", "radek",
            "поиск", "текст", "строка",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec {
                value: "--all",
                desc_en: "Also search .git, node_modules, and target",
                desc_cz: "Prohledat i .git, node_modules a target",
                desc_ru: "Искать также в .git, node_modules и target",
                keywords: &["all", "vse", "vsechny", "все"],
            },
        ],
    },
    CmdSpec {
        name: "tree",
        aliases: &[],
        usage_en: "tree [path] [depth]",
        usage_cz: "tree [cesta] [hloubka]",
        desc_en: "Display a colored directory and file tree",
        desc_cz: "Zobrazi barevny strom adresaru a souboru",
        desc_ru: "Цветное дерево каталогов и файлов",
        keywords: &[
            "structure", "folders", "hierarchy", "overview",
            "strom", "struktura", "slozky", "prehled", "hierarchie",
            "дерево", "структура", "папки",
        ],
        admin_only: false,
        dirs_only: true,
        args: &[
            ArgSpec {
                value: ". 2",
                desc_en: "Current folder up to depth 2",
                desc_cz: "Aktualni slozka do hloubky 2 urovni",
                desc_ru: "Текущая папка до глубины 2",
                keywords: &["depth", "short", "hloubka", "kratky"],
            },
            ArgSpec {
                value: ". 4",
                desc_en: "Current folder up to depth 4",
                desc_cz: "Aktualni slozka do hloubky 4 urovni",
                desc_ru: "Текущая папка до глубины 4",
                keywords: &["depth", "detail", "hloubka"],
            },
        ],
    },
    CmdSpec {
        name: "type",
        aliases: &["cat"],
        usage_en: "type [-n] <file>",
        usage_cz: "type [-n] <soubor>",
        desc_en: "Print the text contents of a file",
        desc_cz: "Vypise textovy obsah souboru na obrazovku",
        desc_ru: "Выводит текстовое содержимое файла",
        keywords: &[
            "read", "show", "content", "file", "text", "open", "view",
            "precist", "zobrazit", "obsah", "soubor", "cist", "otevrit",
            "читать", "показать", "файл", "текст",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec {
                value: "-n",
                desc_en: "Show line numbers",
                desc_cz: "Zobrazit cisla radku",
                desc_ru: "Показать номера строк",
                keywords: &["lines", "numbers", "cisla", "radky", "строки"],
            },
        ],
    },
    CmdSpec {
        name: "mkdir",
        aliases: &["md"],
        usage_en: "mkdir <folder_name>",
        usage_cz: "mkdir <nazev_slozky>",
        desc_en: "Create a new folder (including nested paths)",
        desc_cz: "Vytvori novou slozku (i vnorene cesty)",
        desc_ru: "Создаёт новую папку (включая вложенные)",
        keywords: &[
            "create", "new", "folder", "directory",
            "vytvorit", "nova", "slozka", "adresar", "zalozit",
            "создать", "папка", "каталог",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "rmdir",
        aliases: &["rd"],
        usage_en: "rmdir [/s] <folder>",
        usage_cz: "rmdir [/s] <slozka>",
        desc_en: "Delete a folder (/s removes non-empty folders)",
        desc_cz: "Smaze slozku (/s smaze i neprazdnou slozku)",
        desc_ru: "Удаляет папку (/s удаляет и непустые)",
        keywords: &[
            "delete", "remove", "folder", "directory",
            "smazat", "odstranit", "slozka", "adresar", "vymazat",
            "удалить", "папка", "каталог",
        ],
        admin_only: false,
        dirs_only: true,
        args: &[
            ArgSpec {
                value: "/s",
                desc_en: "Delete folder including all files and subfolders",
                desc_cz: "Smazat slozku vcetne vsech souboru a podslozek",
                desc_ru: "Удалить папку со всеми файлами и подпапками",
                keywords: &["all", "recursive", "vse", "rekurzivni", "neprazdna", "все"],
            },
            ArgSpec {
                value: "-r",
                desc_en: "Delete recursively including contents",
                desc_cz: "Smazat rekurzivne vcetne obsahu",
                desc_ru: "Удалить рекурсивно вместе с содержимым",
                keywords: &["all", "recursive", "vse", "rekurzivni"],
            },
        ],
    },
    CmdSpec {
        name: "del",
        aliases: &["rm", "erase"],
        usage_en: "del <file> [more_files...]",
        usage_cz: "del <soubor> [dalsi_soubor...]",
        desc_en: "Delete one or more files",
        desc_cz: "Smaze jeden nebo vice souboru",
        desc_ru: "Удаляет один или несколько файлов",
        keywords: &[
            "delete", "remove", "file",
            "smazat", "odstranit", "vymazat", "soubor",
            "удалить", "файл",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "copy",
        aliases: &["cp"],
        usage_en: "copy <source> <destination>",
        usage_cz: "copy <zdroj> <cil>",
        desc_en: "Copy a file to a new location or name",
        desc_cz: "Zkopiruje soubor na nove misto nebo pod novy nazev",
        desc_ru: "Копирует файл в новое место или под новым именем",
        keywords: &[
            "duplicate", "file", "backup",
            "kopirovat", "zkopirovat", "duplikovat", "soubor", "zaloha",
            "копировать", "файл",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "move",
        aliases: &["mv", "ren"],
        usage_en: "move <source> <destination>",
        usage_cz: "move <zdroj> <cil>",
        desc_en: "Move or rename a file or folder",
        desc_cz: "Presune nebo prejmenuje soubor ci slozku",
        desc_ru: "Перемещает или переименовывает файл или папку",
        keywords: &[
            "rename", "file", "folder",
            "presunout", "prejmenovat", "soubor", "slozka",
            "переместить", "переименовать", "файл", "папка",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "echo",
        aliases: &[],
        usage_en: "echo <text>  (supports %VAR% and > file.txt)",
        usage_cz: "echo <text>  (podporuje %PROMENNA% a > soubor.txt)",
        desc_en: "Print text or an environment variable value",
        desc_cz: "Vypise text nebo hodnotu promenne",
        desc_ru: "Выводит текст или значение переменной",
        keywords: &[
            "print", "text", "write", "variable",
            "vypsat", "tisk", "zapsat", "promenna",
            "вывести", "текст", "переменная",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec {
                value: "%PATH%",
                desc_en: "Print the system PATH variable",
                desc_cz: "Vypise systemovou promennou PATH",
                desc_ru: "Вывести системную переменную PATH",
                keywords: &["path", "cesta"],
            },
            ArgSpec {
                value: "%USERNAME%",
                desc_en: "Print the current username",
                desc_cz: "Vypise jmeno prihlaseneho uzivatele",
                desc_ru: "Вывести имя текущего пользователя",
                keywords: &["user", "uzivatel"],
            },
            ArgSpec {
                value: "%ERRORLEVEL%",
                desc_en: "Print the exit code of the last command",
                desc_cz: "Vypise navratovy kod posledniho prikazu",
                desc_ru: "Вывести код возврата последней команды",
                keywords: &["error", "code", "chyba", "kod"],
            },
        ],
    },
    CmdSpec {
        name: "set",
        aliases: &[],
        usage_en: "set [KEY=VALUE]",
        usage_cz: "set [KLIC=HODNOTA]",
        desc_en: "List, set, or remove environment variables",
        desc_cz: "Vypise nebo nastavi promenne prostredi",
        desc_ru: "Показывает или задаёт переменные окружения",
        keywords: &[
            "env", "environment", "variable", "path",
            "promenne", "prostredi", "nastavit",
            "переменные", "окружение",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec {
                value: "PATH",
                desc_en: "Show the current PATH value",
                desc_cz: "Zobrazi aktualni hodnotu PATH",
                desc_ru: "Показать текущее значение PATH",
                keywords: &["path", "cesta"],
            },
            ArgSpec {
                value: "USERPROFILE",
                desc_en: "Show the user home folder path",
                desc_cz: "Zobrazi cestu k uzivatelske slozce",
                desc_ru: "Показать путь к домашней папке",
                keywords: &["home", "user", "uzivatel"],
            },
        ],
    },
    CmdSpec {
        name: "cls",
        aliases: &["clear"],
        usage_en: "cls",
        usage_cz: "cls",
        desc_en: "Clear the terminal screen (shortcut: Ctrl+L)",
        desc_cz: "Vycisti obrazovku terminalu (zkratka: Ctrl+L)",
        desc_ru: "Очищает экран терминала (Ctrl+L)",
        keywords: &[
            "clean", "screen", "clear",
            "vycistit", "smazat", "obrazovka", "uklidit", "cisty",
            "очистить", "экран",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "sys",
        aliases: &["sysinfo"],
        usage_en: "sys",
        desc_en: "Show system overview, privilege mode (Admin/Standard), and uptime",
        usage_cz: "sys",
        desc_cz: "Zobrazi systemovy prehled, prava (Admin/Standard) a cas behu",
        desc_ru: "Сводка системы, права (Admin/Standard) и время работы",
        keywords: &[
            "system", "info", "pc", "status", "admin",
            "informace", "pocitac", "prava", "stav",
            "система", "инфо", "компьютер",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "bench",
        aliases: &[],
        usage_en: "bench [--runs N] [command]",
        usage_cz: "bench [--runs N] [prikaz]",
        desc_en: "Compare Rust CMD speed against classic cmd.exe",
        desc_cz: "Porovna rychlost Rust CMD proti klasickemu cmd.exe",
        desc_ru: "Сравнивает скорость Rust CMD с классическим cmd.exe",
        keywords: &[
            "speed", "test", "benchmark", "performance", "compare",
            "rychlost", "mereni", "porovnani", "vykon",
            "скорость", "тест", "бенчмарк",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec {
                value: "--runs 5",
                desc_en: "Run 5 iterations for a more accurate average",
                desc_cz: "Spustit 5 opakovani pro presnejsi prumer",
                desc_ru: "Выполнить 5 прогонов для точного среднего",
                keywords: &["runs", "count", "opakovani", "pocet"],
            },
            ArgSpec {
                value: "--runs 10",
                desc_en: "Run 10 iterations",
                desc_cz: "Spustit 10 opakovani",
                desc_ru: "Выполнить 10 прогонов",
                keywords: &["runs", "count", "opakovani", "pocet"],
            },
        ],
    },
    CmdSpec {
        name: "theme",
        aliases: &[],
        usage_en: "theme <cyber|amber|matrix|nord>",
        usage_cz: "theme <cyber|amber|matrix|nord>",
        desc_en: "Change the terminal color theme",
        desc_cz: "Zmeni barevne tema terminalu",
        desc_ru: "Меняет цветовую тему терминала",
        keywords: &[
            "color", "colors", "appearance", "style", "look",
            "barva", "barvy", "vzhled", "motiv", "design", "styl",
            "тема", "цвет", "стиль",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec {
                value: "cyber",
                desc_en: "Neon cyan-violet theme (default)",
                desc_cz: "Neonove modro-fialove tema (vychozi)",
                desc_ru: "Неоновая сине-фиолетовая тема (по умолчанию)",
                keywords: &["blue", "violet", "default", "modra", "fialova", "vychozi"],
            },
            ArgSpec {
                value: "amber",
                desc_en: "Warm orange-gold retro theme",
                desc_cz: "Teple oranzovo-zlate retro tema",
                desc_ru: "Тёплая оранжево-золотая ретро-тема",
                keywords: &["orange", "gold", "warm", "oranzova", "zlata", "teple"],
            },
            ArgSpec {
                value: "matrix",
                desc_en: "Green hacker theme",
                desc_cz: "Zelene hackerske tema",
                desc_ru: "Зелёная хакерская тема",
                keywords: &["green", "hacker", "zelena"],
            },
            ArgSpec {
                value: "nord",
                desc_en: "Calm Nordic pastel theme",
                desc_cz: "Klidne severske pastelove tema",
                desc_ru: "Спокойная скандинавская пастельная тема",
                keywords: &["calm", "pastel", "klidne", "pastelove"],
            },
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
            ArgSpec {
                value: "auto",
                desc_en: "Follow Windows system UI language",
                desc_cz: "Podle jazyka systemu Windows",
                desc_ru: "Автоматически по языку Windows",
                keywords: &["system", "default", "systemovy", "vychozi"],
            },
            ArgSpec {
                value: "en",
                desc_en: "English",
                desc_cz: "Anglictina",
                desc_ru: "Английский",
                keywords: &["english", "anglictina"],
            },
            ArgSpec {
                value: "cz",
                desc_en: "Czech (Cestina)",
                desc_cz: "Cestina",
                desc_ru: "Чешский",
                keywords: &["czech", "cestina"],
            },
            ArgSpec {
                value: "ru",
                desc_en: "Russian (Русский)",
                desc_cz: "Rustina",
                desc_ru: "Русский",
                keywords: &["russian", "rustina"],
            },
        ],
    },
    CmdSpec {
        name: "admin",
        aliases: &["sudo", "elevate"],
        usage_en: "admin [command]",
        usage_cz: "admin [prikaz]",
        desc_en: "Open Rust CMD as Administrator or run a command elevated",
        desc_cz: "Otevre Rust CMD jako Administrator nebo spusti prikaz s pravy spravce",
        desc_ru: "Открывает Rust CMD от администратора или запускает команду",
        keywords: &[
            "administrator", "root", "uac", "elevate", "sudo", "privilege",
            "spravce", "prava", "zvysit",
            "админ", "администратор", "права",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "history",
        aliases: &[],
        usage_en: "history",
        usage_cz: "history",
        desc_en: "List previously executed commands",
        desc_cz: "Vypise seznam drive spustenych prikazu",
        desc_ru: "Показывает историю выполненных команд",
        keywords: &[
            "previous", "old", "commands", "log",
            "historie", "predchozi", "stare", "prikazy",
            "история", "команды",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "whoami",
        aliases: &[],
        usage_en: "whoami",
        usage_cz: "whoami",
        desc_en: "Print the current username",
        desc_cz: "Vypise jmeno aktualniho uzivatele",
        desc_ru: "Показывает имя текущего пользователя",
        keywords: &["user", "who", "account", "uzivatel", "kdo", "jmeno", "ucet", "пользователь", "кто"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "ver",
        aliases: &[],
        usage_en: "ver",
        usage_cz: "ver",
        desc_en: "Show Rust CMD version and privilege mode",
        desc_cz: "Zobrazi verzi Rust CMD a rezim opravneni",
        desc_ru: "Показывает версию Rust CMD и режим прав",
        keywords: &["version", "about", "verze", "info", "версия"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "help",
        aliases: &[],
        usage_en: "help",
        usage_cz: "help",
        desc_en: "Show all built-in commands and shortcuts",
        desc_cz: "Zobrazi prehled vsech vestavenych prikazu a zkratek",
        desc_ru: "Показывает все встроенные команды и клавиши",
        keywords: &[
            "manual", "commands", "guide", "shortcuts",
            "napoveda", "pomoc", "prikazy", "jak", "nevim",
            "помощь", "справка", "команды",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "exit",
        aliases: &["quit"],
        usage_en: "exit [code]",
        usage_cz: "exit [kod]",
        desc_en: "Close the Rust CMD window",
        desc_cz: "Zavre okno Rust CMD",
        desc_ru: "Закрывает окно Rust CMD",
        keywords: &[
            "close", "quit", "leave", "stop",
            "ukoncit", "zavrit", "konec", "odejit", "vypnout",
            "выход", "закрыть",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    // --- Admin & Windows Repair / System Commands ---
    CmdSpec {
        name: "sfc",
        aliases: &[],
        usage_en: "sfc /scannow",
        usage_cz: "sfc /scannow",
        desc_en: "Scan and repair corrupted Windows system files",
        desc_cz: "Kontrola a oprava poskozenych systemovych souboru Windows",
        desc_ru: "Проверка и восстановление системных файлов Windows",
        keywords: &[
            "repair", "fix", "scan", "check", "windows", "corrupted", "system",
            "opravit", "oprava", "kontrola", "poskozene", "sken",
            "починить", "исправить", "проверка", "система",
        ],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec {
                value: "/scannow",
                desc_en: "Immediately scan and repair all protected system files",
                desc_cz: "Okamzite zkontroluje a opravi vsechny systemove soubory",
                desc_ru: "Немедленно проверить и исправить системные файлы",
                keywords: &["repair", "fix", "scan", "opravit", "sken", "kontrola"],
            },
            ArgSpec {
                value: "/verifyonly",
                desc_en: "Check integrity without making repairs",
                desc_cz: "Pouze zkontroluje soubory bez provadeni oprav",
                desc_ru: "Только проверить файлы без исправления",
                keywords: &["verify", "check", "overit", "kontrola"],
            },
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
        keywords: &[
            "repair", "fix", "image", "windows", "health", "restore",
            "opravit", "oprava", "obraz", "aktualizace", "zdravi",
            "починить", "образ", "восстановить",
        ],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec {
                value: "/Online /Cleanup-Image /RestoreHealth",
                desc_en: "Repair the Windows image using Windows Update",
                desc_cz: "Opravi poskozeny obraz Windows pres Windows Update",
                desc_ru: "Исправить образ Windows через Центр обновления",
                keywords: &["repair", "restore", "health", "opravit", "obnovit", "zdravi"],
            },
            ArgSpec {
                value: "/Online /Cleanup-Image /CheckHealth",
                desc_en: "Quick check whether the image is flagged as corrupted",
                desc_cz: "Rychla kontrola, zda je system oznacen jako poskozeny",
                desc_ru: "Быстрая проверка повреждений образа",
                keywords: &["quick", "check", "rychla", "kontrola"],
            },
            ArgSpec {
                value: "/Online /Cleanup-Image /ScanHealth",
                desc_en: "Deep scan of the Windows image without changes",
                desc_cz: "Hloubkova kontrola obrazu systemu bez zmen",
                desc_ru: "Глубокое сканирование образа без изменений",
                keywords: &["scan", "deep", "hloubkova", "sken"],
            },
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
        keywords: &[
            "disk", "check", "repair", "errors", "sectors", "ssd", "hdd",
            "kontrola", "opravit", "chyby", "sektory",
            "диск", "ошибки", "проверить",
        ],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec {
                value: "C: /scan",
                desc_en: "Online scan of drive C: without reboot",
                desc_cz: "Online kontrola disku C: bez restartu",
                desc_ru: "Онлайн-проверка диска C: без перезагрузки",
                keywords: &["online", "scan", "rychla", "kontrola"],
            },
            ArgSpec {
                value: "C: /f /r",
                desc_en: "Fix errors and locate bad sectors (requires reboot)",
                desc_cz: "Opravi chyby a najde vadne sektory (vyzaduje restart)",
                desc_ru: "Исправить ошибки и найти сбойные сектора (нужна перезагрузка)",
                keywords: &["fix", "repair", "sectors", "restart", "opravit", "sektory"],
            },
        ],
    },
    CmdSpec {
        name: "netsh",
        aliases: &[],
        usage_en: "netsh <context> <command>  (e.g. netsh wlan show profiles)",
        usage_cz: "netsh <oblast> <prikaz>  (napr. netsh wlan show profiles)",
        desc_en: "Advanced network, Wi-Fi, and firewall configuration",
        desc_cz: "Pokrocila konfigurace site, Wi-Fi a firewallu",
        desc_ru: "Настройка сети, Wi-Fi и брандмауэра",
        keywords: &[
            "network", "wifi", "internet", "reset", "firewall", "adapter",
            "sit", "heslo",
            "сеть", "интернет", "вайфай", "сброс",
        ],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec {
                value: "wlan show profiles",
                desc_en: "List saved Wi-Fi networks",
                desc_cz: "Zobrazi ulozene Wi-Fi site",
                desc_ru: "Показать сохранённые сети Wi-Fi",
                keywords: &["wifi", "saved", "site", "ulozena"],
            },
            ArgSpec {
                value: "winsock reset",
                desc_en: "Reset Winsock catalog (fix internet issues)",
                desc_cz: "Resetuje sitovy katalog Winsock (oprava internetu)",
                desc_ru: "Сбросить каталог Winsock (исправление сети)",
                keywords: &["reset", "fix", "internet", "opravit"],
            },
            ArgSpec {
                value: "int ip reset",
                desc_en: "Reset the TCP/IP stack",
                desc_cz: "Resetuje TCP/IP zasobnik",
                desc_ru: "Сбросить стек TCP/IP",
                keywords: &["reset", "ip", "tcp"],
            },
            ArgSpec {
                value: "advfirewall show allprofiles",
                desc_en: "Show Windows Firewall status",
                desc_cz: "Zobrazi stav Windows Firewallu",
                desc_ru: "Показать состояние брандмауэра Windows",
                keywords: &["firewall", "status", "stav"],
            },
        ],
    },
    CmdSpec {
        name: "sc",
        aliases: &[],
        usage_en: "sc <query|start|stop> [service_name]",
        usage_cz: "sc <query|start|stop> [nazev_sluzby]",
        desc_en: "Manage Windows system services",
        desc_cz: "Sprava systemovych sluzeb Windows",
        desc_ru: "Управление системными службами Windows",
        keywords: &[
            "service", "services", "start", "stop", "restart",
            "sluzba", "sluzby", "spustit", "zastavit",
            "служба", "службы",
        ],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec {
                value: "query",
                desc_en: "List running Windows services",
                desc_cz: "Vypise bezici sluzby Windows",
                desc_ru: "Показать запущенные службы Windows",
                keywords: &["list", "status", "seznam", "stav", "bezici"],
            },
            ArgSpec {
                value: "start",
                desc_en: "Start a service (sc start <name>)",
                desc_cz: "Spusti zadanou sluzbu (sc start <nazev>)",
                desc_ru: "Запустить службу (sc start <имя>)",
                keywords: &["start", "spustit", "zapnout"],
            },
            ArgSpec {
                value: "stop",
                desc_en: "Stop a service (sc stop <name>)",
                desc_cz: "Zastavi zadanou sluzbu (sc stop <nazev>)",
                desc_ru: "Остановить службу (sc stop <имя>)",
                keywords: &["stop", "zastavit", "vypnout"],
            },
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
        keywords: &[
            "battery", "power", "energy", "report",
            "baterie", "napajeni", "energie", "spotreba", "vykon",
            "батарея", "питание",
        ],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec {
                value: "/batteryreport",
                desc_en: "Generate a detailed HTML battery health report",
                desc_cz: "Vygeneruje podrobny HTML report stavu baterie",
                desc_ru: "Создать HTML-отчёт о состоянии батареи",
                keywords: &["battery", "health", "baterie", "stav", "zdravi"],
            },
            ArgSpec {
                value: "/energy",
                desc_en: "60s power efficiency and issue analysis",
                desc_cz: "60s analyza spotreby energie a problemu",
                desc_ru: "60-секундный анализ энергопотребления",
                keywords: &["energy", "energie", "analyza"],
            },
            ArgSpec {
                value: "/list",
                desc_en: "List available power schemes",
                desc_cz: "Vypise dostupne schemata napajeni",
                desc_ru: "Показать доступные схемы питания",
                keywords: &["list", "seznam", "vykon", "rezim"],
            },
        ],
    },
    CmdSpec {
        name: "shutdown",
        aliases: &[],
        usage_en: "shutdown </r|/s|/a> [/t seconds]",
        usage_cz: "shutdown </r|/s|/a> [/t sekundy]",
        desc_en: "Shut down, restart, or abort a scheduled shutdown",
        desc_cz: "Vypnuti, restart nebo zruseni vypnuti pocitace",
        desc_ru: "Выключение, перезагрузка или отмена выключения ПК",
        keywords: &[
            "poweroff", "reboot", "restart", "bios", "uefi",
            "vypnout", "restartovat", "pocitac",
            "выключить", "перезагрузка",
        ],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec {
                value: "/r /t 0",
                desc_en: "Restart computer immediately",
                desc_cz: "Okamzity restart pocitace",
                desc_ru: "Немедленная перезагрузка ПК",
                keywords: &["restart", "reboot", "now", "hned"],
            },
            ArgSpec {
                value: "/s /t 0",
                desc_en: "Shut down computer immediately",
                desc_cz: "Okamzite vypnuti pocitace",
                desc_ru: "Немедленное выключение ПК",
                keywords: &["shutdown", "now", "vypnout", "hned"],
            },
            ArgSpec {
                value: "/r /fw /t 0",
                desc_en: "Reboot directly into BIOS / UEFI",
                desc_cz: "Restart primo do BIOS / UEFI",
                desc_ru: "Перезагрузка прямо в BIOS / UEFI",
                keywords: &["bios", "uefi", "firmware"],
            },
            ArgSpec {
                value: "/a",
                desc_en: "Abort a scheduled shutdown or restart",
                desc_cz: "Zrusi naplanovane vypnuti nebo restart",
                desc_ru: "Отменить запланированное выключение",
                keywords: &["abort", "cancel", "zrusit", "stop"],
            },
        ],
    },
    CmdSpec {
        name: "diskpart",
        aliases: &[],
        usage_en: "diskpart",
        usage_cz: "diskpart",
        desc_en: "Interactive disk and partition management (careful!)",
        desc_cz: "Interaktivni sprava disku a oddilu (opatrne!)",
        desc_ru: "Интерактивное управление дисками и разделами (осторожно!)",
        keywords: &["disk", "partition", "format", "usb", "oddil", "flashka", "диск", "раздел"],
        admin_only: true,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "bcdedit",
        aliases: &[],
        usage_en: "bcdedit [/enum]",
        usage_cz: "bcdedit [/enum]",
        desc_en: "View and edit Windows boot configuration",
        desc_cz: "Zobrazeni a uprava konfigurace spousteni Windows (Boot)",
        desc_ru: "Просмотр и настройка загрузчика Windows (Boot)",
        keywords: &["boot", "start", "windows", "spousteni", "zavadec", "загрузка"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec {
                value: "/enum",
                desc_en: "List current boot entries",
                desc_cz: "Vypise aktualni bootovaci zaznamy",
                desc_ru: "Показать текущие записи загрузки",
                keywords: &["list", "show", "seznam", "zobrazit"],
            },
        ],
    },
    // --- Common Networking, Process & Dev Tools ---
    CmdSpec {
        name: "ipconfig",
        aliases: &[],
        usage_en: "ipconfig [/all|/flushdns|/renew]",
        usage_cz: "ipconfig [/all|/flushdns|/renew]",
        desc_en: "Show IP addresses, gateway, DNS, or flush DNS cache",
        desc_cz: "Zobrazi IP adresy, branu a DNS nebo procisti DNS cache",
        desc_ru: "Показывает IP-адреса, шлюз, DNS и очищает кэш DNS",
        keywords: &[
            "ip", "network", "internet", "dns", "address", "wifi", "mac", "ethernet",
            "sit", "adresa",
            "сеть", "айпи", "интернет",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec {
                value: "/all",
                desc_en: "Detailed info for all network adapters and MAC",
                desc_cz: "Detailni informace o vsech sitovych adapterech a MAC",
                desc_ru: "Подробные сведения обо всех адаптерах и MAC",
                keywords: &["all", "detail", "mac", "dns", "vse"],
            },
            ArgSpec {
                value: "/flushdns",
                desc_en: "Clear DNS cache (helps with website issues)",
                desc_cz: "Vymaze DNS cache (pomaha pri problemech s weby)",
                desc_ru: "Очистить кэш DNS",
                keywords: &["dns", "cache", "flush", "fix", "opravit", "vycistit"],
            },
            ArgSpec {
                value: "/release",
                desc_en: "Release current DHCP IP address",
                desc_cz: "Uvolni aktualni DHCP IP adresu",
                desc_ru: "Освободить текущий IP-адрес DHCP",
                keywords: &["release", "ip", "dhcp", "uvolnit"],
            },
            ArgSpec {
                value: "/renew",
                desc_en: "Request a new IP address from DHCP",
                desc_cz: "Ziska novou IP adresu z DHCP serveru",
                desc_ru: "Получить новый IP-адрес от DHCP",
                keywords: &["renew", "ip", "obnovit", "nova"],
            },
        ],
    },
    CmdSpec {
        name: "ping",
        aliases: &[],
        usage_en: "ping [-t] <host_or_ip>  (e.g. ping 8.8.8.8)",
        usage_cz: "ping [-t] <adresa_nebo_ip>  (napr. ping 8.8.8.8)",
        desc_en: "Test server reachability and measure network latency (ms)",
        desc_cz: "Overi dostupnost serveru a zmeri odezvu site (ms)",
        desc_ru: "Проверяет доступность узла и задержку сети (мс)",
        keywords: &[
            "network", "internet", "latency", "test", "connection",
            "sit", "odezva", "latence", "spojeni", "dostupnost",
            "сеть", "пинг", "задержка",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec {
                value: "8.8.8.8",
                desc_en: "Test connectivity to Google DNS",
                desc_cz: "Test pripojeni k Google DNS",
                desc_ru: "Тест соединения с Google DNS",
                keywords: &["google", "internet", "test"],
            },
            ArgSpec {
                value: "1.1.1.1",
                desc_en: "Test connectivity to Cloudflare DNS",
                desc_cz: "Test pripojeni ke Cloudflare DNS",
                desc_ru: "Тест соединения с Cloudflare DNS",
                keywords: &["cloudflare", "internet"],
            },
            ArgSpec {
                value: "-t",
                desc_en: "Ping continuously until Ctrl+C",
                desc_cz: "Prubezny ping az do preruseni Ctrl+C",
                desc_ru: "Непрерывный пинг до Ctrl+C",
                keywords: &["continuous", "loop", "nekonecny", "prubezny", "stale"],
            },
        ],
    },
    CmdSpec {
        name: "netstat",
        aliases: &[],
        usage_en: "netstat -ano",
        usage_cz: "netstat -ano",
        desc_en: "Show active network connections and listening ports",
        desc_cz: "Zobrazi aktivni sitova pripojeni a otevrene porty",
        desc_ru: "Показывает активные соединения и открытые порты",
        keywords: &[
            "port", "ports", "network", "connections", "tcp", "udp", "pid",
            "porty", "sit", "pripojeni", "spojeni",
            "порт", "порты", "сеть",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec {
                value: "-ano",
                desc_en: "All ports and connections with owning PID",
                desc_cz: "Vsechny porty a spojeni s PID procesu",
                desc_ru: "Все порты и соединения с PID процесса",
                keywords: &["ports", "pid", "process", "porty", "proces"],
            },
            ArgSpec {
                value: "-anob",
                desc_en: "Ports including executable name (requires Admin)",
                desc_cz: "Porty vcetne nazvu EXE souboru (vyzaduje Admin)",
                desc_ru: "Порты с именами EXE-файлов (нужен Admin)",
                keywords: &["exe", "program", "admin"],
            },
        ],
    },
    CmdSpec {
        name: "tracert",
        aliases: &[],
        usage_en: "tracert <domain_or_ip>",
        usage_cz: "tracert <domena_nebo_ip>",
        desc_en: "Trace the network route packets take across routers",
        desc_cz: "Ukazuje trasu sitovych paketu pres jednotlive routery",
        desc_ru: "Показывает маршрут пакетов через маршрутизаторы",
        keywords: &["network", "route", "router", "hop", "sit", "trasa", "internet", "diagnostika", "трасса"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec {
                value: "8.8.8.8",
                desc_en: "Trace route to Google DNS",
                desc_cz: "Trasa ke Google DNS",
                desc_ru: "Маршрут до Google DNS",
                keywords: &["google", "test"],
            },
        ],
    },
    CmdSpec {
        name: "nslookup",
        aliases: &[],
        usage_en: "nslookup <domain>",
        usage_cz: "nslookup <domena>",
        desc_en: "Look up a domain's IP address or test DNS records",
        desc_cz: "Zjisti IP adresu domeny nebo otestuje DNS zaznamy",
        desc_ru: "Узнать IP-адрес домена или проверить DNS",
        keywords: &["dns", "domain", "ip", "network", "domena", "sit", "preklad"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "tasklist",
        aliases: &[],
        usage_en: "tasklist [/fi \"IMAGENAME eq ...\"]",
        usage_cz: "tasklist [/fi \"IMAGENAME eq ...\"]",
        desc_en: "List all running processes with PID and memory usage",
        desc_cz: "Vypise vsechny bezici procesy a jejich PID a pamet",
        desc_ru: "Показывает запущенные процессы, PID и память",
        keywords: &[
            "process", "processes", "apps", "running", "ram", "memory", "pid",
            "proces", "procesy", "programy", "bezici", "pamet",
            "процесс", "процессы", "память",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec {
                value: "/svc",
                desc_en: "Show services hosted in each process",
                desc_cz: "Zobrazi sluzby bezici v jednotlivych procesech",
                desc_ru: "Показать службы внутри каждого процесса",
                keywords: &["services", "sluzby"],
            },
        ],
    },
    CmdSpec {
        name: "taskkill",
        aliases: &[],
        usage_en: "taskkill /F /IM <name.exe>  or  taskkill /F /PID <number>",
        usage_cz: "taskkill /F /IM <nazev.exe>  nebo  taskkill /F /PID <cislo>",
        desc_en: "Terminate a running process by image name or PID",
        desc_cz: "Ukonci bezici proces podle nazvu nebo PID",
        desc_ru: "Завершает процесс по имени или PID",
        keywords: &[
            "kill", "stop", "terminate", "process", "close", "frozen",
            "ukoncit", "zabit", "proces", "zavrit", "zaseknuty", "program",
            "убить", "завершить", "процесс",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec {
                value: "/F /IM",
                desc_en: "Force kill a process by name (e.g. notepad.exe)",
                desc_cz: "Vynucene ukonci proces podle nazvu (napr. notepad.exe)",
                desc_ru: "Принудительно завершить процесс по имени",
                keywords: &["name", "exe", "force", "nazev", "vynutit"],
            },
            ArgSpec {
                value: "/F /PID",
                desc_en: "Force kill a process by PID number",
                desc_cz: "Vynucene ukonci proces podle cisla PID",
                desc_ru: "Принудительно завершить процесс по PID",
                keywords: &["pid", "number", "cislo"],
            },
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
        keywords: &[
            "install", "update", "upgrade", "app", "download", "uninstall",
            "instalovat", "aktualizovat", "program", "aplikace", "stahnout", "odinstalovat",
            "установить", "обновить", "программы",
        ],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec {
                value: "upgrade --all",
                desc_en: "Update all installed applications at once",
                desc_cz: "Aktualizuje vsechny nainstalovane programy najednou",
                desc_ru: "Обновить все установленные приложения",
                keywords: &["update", "all", "aktualizovat", "vse"],
            },
            ArgSpec {
                value: "search",
                desc_en: "Search for a package to install",
                desc_cz: "Vyhleda program k instalaci (winget search <nazev>)",
                desc_ru: "Найти программу для установки",
                keywords: &["search", "find", "hledat", "najit"],
            },
            ArgSpec {
                value: "install",
                desc_en: "Install a package (winget install <id>)",
                desc_cz: "Nainstaluje program (winget install <id>)",
                desc_ru: "Установить программу (winget install <id>)",
                keywords: &["install", "download", "instalovat", "stahnout"],
            },
            ArgSpec {
                value: "list",
                desc_en: "List installed applications",
                desc_cz: "Vypise nainstalovane aplikace",
                desc_ru: "Показать установленные приложения",
                keywords: &["list", "seznam", "nainstalovane"],
            },
            ArgSpec {
                value: "uninstall",
                desc_en: "Uninstall an application",
                desc_cz: "Odinstaluje aplikaci",
                desc_ru: "Удалить приложение",
                keywords: &["uninstall", "remove", "odinstalovat", "smazat"],
            },
        ],
    },
    CmdSpec {
        name: "systeminfo",
        aliases: &[],
        usage_en: "systeminfo",
        usage_cz: "systeminfo",
        desc_en: "Detailed Windows, hardware, RAM, and hotfix information",
        desc_cz: "Podrobne informace o Windows, hardware, RAM a aktualizacich",
        desc_ru: "Подробная информация о Windows, железе, ОЗУ и обновлениях",
        keywords: &["system", "hardware", "windows", "ram", "version", "uptime", "pocitac", "verze", "система"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "robocopy",
        aliases: &[],
        usage_en: "robocopy <src_dir> <dst_dir> [/E] [/MIR]",
        usage_cz: "robocopy <zdroj_slozka> <cil_slozka> [/E] [/MIR]",
        desc_en: "Fast, reliable directory copy and mirroring",
        desc_cz: "Rychle a spolehlive kopirovani/synchronizace celych slozek",
        desc_ru: "Быстрое копирование и зеркалирование папок",
        keywords: &["copy", "folder", "backup", "sync", "mirror", "kopirovat", "slozka", "zaloha", "synchronizace", "zrcadlit"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec {
                value: "/E",
                desc_en: "Copy all subdirectories including empty ones",
                desc_cz: "Zkopiruje vsechny podslozky vcetne prazdnych",
                desc_ru: "Копировать все подпапки включая пустые",
                keywords: &["all", "subfolders", "vse", "podslozky"],
            },
            ArgSpec {
                value: "/MIR",
                desc_en: "Mirror folder (WARNING: deletes extra files at destination)",
                desc_cz: "Zrcadli slozku (POZOR: smaze prebytecne soubory v cili)",
                desc_ru: "Зеркалировать папку (удалит лишние файлы в цели)",
                keywords: &["mirror", "sync", "zrcadlo"],
            },
            ArgSpec {
                value: "/MT:16",
                desc_en: "Multi-threaded copy (16 threads)",
                desc_cz: "Vicevlaknove kopirovani (16 vlaken)",
                desc_ru: "Многопоточное копирование (16 потоков)",
                keywords: &["fast", "threads", "rychle", "vlakna"],
            },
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
        keywords: &["repo", "code", "version", "commit", "push", "pull", "branch", "github", "repozitar", "kod", "verze"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "status", desc_en: "Show modified and untracked files", desc_cz: "Zobrazi upravene a nesledovane soubory", desc_ru: "Показать изменённые и новые файлы", keywords: &["status", "stav", "zmeny"] },
            ArgSpec { value: "add .", desc_en: "Stage all changes for commit", desc_cz: "Prida vsechny zmeny ke commitu", desc_ru: "Добавить все изменения в индекс", keywords: &["add", "stage", "pridat", "vse"] },
            ArgSpec { value: "commit -m \"\"", desc_en: "Commit staged changes with a message", desc_cz: "Ulozi zmeny s popiskem commitu", desc_ru: "Сохранить изменения с сообщением", keywords: &["save", "message", "ulozit", "zprava"] },
            ArgSpec { value: "push", desc_en: "Upload commits to the remote repo", desc_cz: "Nahraje commity na vzdaleny server (GitHub)", desc_ru: "Отправить коммиты на сервер", keywords: &["upload", "nahrat", "odeslat"] },
            ArgSpec { value: "pull", desc_en: "Fetch and merge latest remote changes", desc_cz: "Stahne nejnovejsi zmeny ze serveru", desc_ru: "Скачать последние изменения", keywords: &["download", "update", "stahnout", "aktualizovat"] },
            ArgSpec { value: "log --oneline -n 10", desc_en: "Show the last 10 commits", desc_cz: "Zobrazi poslednich 10 commitu", desc_ru: "Показать последние 10 коммитов", keywords: &["history", "log", "historie"] },
            ArgSpec { value: "diff", desc_en: "Show line-by-line code changes", desc_cz: "Ukaze konkretni radky zmen v kodu", desc_ru: "Показать различия в коде", keywords: &["diff", "changes", "rozdil", "zmeny"] },
            ArgSpec { value: "branch", desc_en: "List or create branches", desc_cz: "Vypise nebo vytvori vetve", desc_ru: "Показать или создать ветки", keywords: &["branch", "vetev", "vetve"] },
            ArgSpec { value: "checkout", desc_en: "Switch branch or restore a file", desc_cz: "Prepne vetev nebo obnovi soubor", desc_ru: "Переключить ветку или восстановить файл", keywords: &["switch", "branch", "prepnout", "vetev"] },
            ArgSpec { value: "clone", desc_en: "Clone a repository from a URL", desc_cz: "Naklonuje repozitar z URL", desc_ru: "Клонировать репозиторий по URL", keywords: &["download", "copy", "stahnout", "kopie"] },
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
            ArgSpec { value: "run", desc_en: "Build and run Rust project (debug)", desc_cz: "Prelozi a spusti Rust projekt (debug)", desc_ru: "Собрать и запустить проект (debug)", keywords: &["run", "start", "spustit"] },
            ArgSpec { value: "build --release", desc_en: "Build optimized release binary", desc_cz: "Vytvori optimalizovany release binarni soubor", desc_ru: "Собрать оптимизированный release-файл", keywords: &["release", "optimize", "prelozit"] },
            ArgSpec { value: "test", desc_en: "Run all unit tests", desc_cz: "Spusti vsechny unit testy", desc_ru: "Запустить все unit-тесты", keywords: &["test", "verify", "testy", "overit"] },
            ArgSpec { value: "check", desc_en: "Fast type/error check without emitting binary", desc_cz: "Rychla kontrola chyb bez generovani .exe", desc_ru: "Быстрая проверка ошибок без сборки .exe", keywords: &["check", "fast", "kontrola", "rychla"] },
            ArgSpec { value: "clippy", desc_en: "Run linter and improvement suggestions", desc_cz: "Spusti linter a navrhy na zlepseni kodu", desc_ru: "Запустить линтер с подсказками", keywords: &["lint", "linter", "kontrola"] },
            ArgSpec { value: "fmt", desc_en: "Auto-format Rust source code", desc_cz: "Automaticky zformatuje zdrojovy kod", desc_ru: "Отформатировать исходный код", keywords: &["format", "upravit"] },
            ArgSpec { value: "install --path .", desc_en: "Install binary into .cargo\\bin", desc_cz: "Nainstaluje binarku do .cargo\\bin", desc_ru: "Установить бинарник в .cargo\\bin", keywords: &["install", "instalovat"] },
        ],
    },
    CmdSpec {
        name: "python",
        aliases: &["py"],
        usage_en: "python [script.py | -m module]",
        usage_cz: "python [skript.py | -m modul]",
        desc_en: "Run a Python script or interactive console",
        desc_cz: "Spusti Python skript nebo interaktivni konzoli",
        desc_ru: "Запускает скрипт Python или консоль",
        keywords: &["script", "py", "code", "skript", "program", "kod"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "--version", desc_en: "Show Python version", desc_cz: "Zobrazi verzi Pythonu", desc_ru: "Показать версию Python", keywords: &["version", "verze"] },
            ArgSpec { value: "-m pip install", desc_en: "Install a Python package", desc_cz: "Nainstaluje Python balicek", desc_ru: "Установить пакет Python", keywords: &["pip", "install", "package", "instalovat", "balicek"] },
            ArgSpec { value: "-m venv .venv", desc_en: "Create a virtual environment in .venv", desc_cz: "Vytvori virtualni prostredi .venv", desc_ru: "Создать виртуальное окружение .venv", keywords: &["venv", "env", "prostredi"] },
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
            ArgSpec { value: "install", desc_en: "Install dependencies from package.json", desc_cz: "Nainstaluje zavislosti z package.json", desc_ru: "Установить зависимости из package.json", keywords: &["install", "deps", "instalovat", "zavislosti"] },
            ArgSpec { value: "run dev", desc_en: "Start the development server", desc_cz: "Spusti vyvojovy server", desc_ru: "Запустить сервер разработки", keywords: &["dev", "server", "spustit"] },
            ArgSpec { value: "run build", desc_en: "Build for production", desc_cz: "Sestavi produkcni build", desc_ru: "Собрать production-сборку", keywords: &["build", "sestavit"] },
        ],
    },
    CmdSpec {
        name: "curl",
        aliases: &[],
        usage_en: "curl [-L -o file] <URL>",
        usage_cz: "curl [-L -o soubor] <URL>",
        desc_en: "Download files or make HTTP/API requests",
        desc_cz: "Stazeni souboru nebo volani HTTP/API z webu",
        desc_ru: "Скачивание файлов и HTTP/API запросы",
        keywords: &["download", "web", "http", "api", "url", "stahnout", "скачать"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-I", desc_en: "Fetch HTTP headers only (quick URL check)", desc_cz: "Stahne jen HTTP hlavicky (rychly test URL)", desc_ru: "Загрузить только заголовки HTTP", keywords: &["headers", "test", "hlavicky"] },
            ArgSpec { value: "-LO", desc_en: "Download file and save with remote name", desc_cz: "Stahne soubor z URL a ulozi pod jeho nazvem", desc_ru: "Скачать файл с исходным именем", keywords: &["download", "save", "stahnout", "ulozit"] },
        ],
    },
    CmdSpec {
        name: "ssh",
        aliases: &[],
        usage_en: "ssh <user>@<server>",
        usage_cz: "ssh <uzivatel>@<server>",
        desc_en: "Secure remote shell connection to a server",
        desc_cz: "Zabezpecene vzdalene pripojeni k serveru",
        desc_ru: "Безопасное удалённое подключение к серверу",
        keywords: &["server", "remote", "linux", "terminal", "vzdalene", "pripojeni"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "code",
        aliases: &[],
        usage_en: "code [file_or_folder]",
        usage_cz: "code [soubor_nebo_slozka]",
        desc_en: "Open a file or folder in VS Code",
        desc_cz: "Otevre soubor nebo aktualni slozku ve VS Code",
        desc_ru: "Открыть файл или папку в VS Code",
        keywords: &["editor", "vscode", "open", "edit", "code", "otevrit", "upravit", "kod"],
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
        keywords: &["explorer", "window", "open", "folder", "windows", "pruzkumnik", "okno", "otevrit", "slozka"],
        admin_only: false,
        dirs_only: true,
        args: &[
            ArgSpec { value: ".", desc_en: "Open current folder in Explorer", desc_cz: "Otevre aktualni slozku v Pruzkumniku", desc_ru: "Открыть текущую папку в Проводнике", keywords: &["current", "here", "aktualni", "tady"] },
        ],
    },
    CmdSpec {
        name: "notepad",
        aliases: &[],
        usage_en: "notepad <file>",
        usage_cz: "notepad <soubor>",
        desc_en: "Open a text file in Notepad",
        desc_cz: "Otevre textovy soubor v Poznamkovem bloku",
        desc_ru: "Открыть текстовый файл в Блокноте",
        keywords: &["editor", "edit", "text", "notes", "open", "upravit", "poznamky", "otevrit"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "rust-ps",
        aliases: &[],
        usage_en: "rust-ps",
        usage_cz: "rust-ps",
        desc_en: "Launch Rust PowerShell",
        desc_cz: "Spusti Rust PowerShell",
        desc_ru: "Запустить Rust PowerShell",
        keywords: &["powershell", "ps", "switch", "shell", "prepnout"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
];

/// Normalizes Czech accents and lowercases (including Cyrillic) for accent/case-insensitive search.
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
        .unwrap_or(&lower);
    CATALOG.iter().find(|spec| {
        spec.name.eq_ignore_ascii_case(stripped)
            || spec.aliases.iter().any(|a| a.eq_ignore_ascii_case(stripped))
    })
}

/// Computes live suggestions and syntax hint for the current line up to `cursor`.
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

    // Find start of current command segment (after last |, &&, ||, ;)
    let seg_start = find_segment_start(&before);
    let prefix_before_seg = &before[..seg_start];
    let segment = &before[seg_start..];
    let leading_ws_len = segment.len() - segment.trim_start().len();
    let seg_prefix = format!("{}{}", prefix_before_seg, &segment[..leading_ws_len]);
    let trimmed_seg = segment.trim_start();

    // 1. Empty command segment
    if trimmed_seg.is_empty() {
        if !force_empty_menu {
            return SuggestionResult::default();
        }
        return build_starter_suggestions(&seg_prefix, is_admin, lang);
    }

    // Determine whether we are in command position or argument position
    let (token_start_in_seg, current_token_raw, cmd_word, in_arg_pos) =
        analyze_segment(trimmed_seg);
    let prefix_before_token = format!("{}{}", seg_prefix, &trimmed_seg[..token_start_in_seg]);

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

fn find_segment_start(before: &str) -> usize {
    let bytes = before.as_bytes();
    let mut in_quotes = false;
    let mut last_sep = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => in_quotes = !in_quotes,
            b'|' | b';' if !in_quotes => {
                last_sep = i + 1;
            }
            b'&' if !in_quotes && i + 1 < bytes.len() && bytes[i + 1] == b'&' => {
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
    let mut in_quotes = false;
    let mut first_word_end: Option<usize> = None;
    let mut token_start = 0usize;

    for (idx, ch) in seg.char_indices() {
        if ch == '"' {
            in_quotes = !in_quotes;
        } else if !in_quotes && ch.is_whitespace() {
            if first_word_end.is_none() {
                first_word_end = Some(idx);
            }
            token_start = idx + ch.len_utf8();
        }
    }

    match first_word_end {
        None => (0, seg, seg.trim_matches('"'), false),
        Some(end) => {
            let cmd = seg[..end].trim_matches('"');
            let tok = &seg[token_start..];
            (token_start, tok, cmd, true)
        }
    }
}

fn usage_prefix(lang: UiLang) -> &'static str {
    match lang {
        UiLang::En => "Usage:",
        UiLang::Cz => "Pouziti:",
        UiLang::Ru => "Использование:",
    }
}

fn build_starter_suggestions(seg_prefix: &str, is_admin: bool, lang: UiLang) -> SuggestionResult {
    let starter_names: &[&str] = if is_admin {
        &["sfc", "dism", "chkdsk", "netsh", "sc", "taskkill", "winget", "dir", "sys", "help"]
    } else {
        &["dir", "cd", "find", "grep", "tree", "winget", "git", "ipconfig", "sys", "admin", "help"]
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
        (true, UiLang::En) => "Admin mode: pick a command or type a keyword (e.g. repair, disk, network, service)",
        (false, UiLang::En) => "Pick a command or type a keyword (e.g. find, delete, network, process, theme)",
        (true, UiLang::Cz) => "Admin rezim: vyber prikaz nebo napis ceske slovo (napr. opravit, disk, sit, sluzby)",
        (false, UiLang::Cz) => "Vyber prikaz nebo napis ceske slovo (napr. najit, smazat, sit, proces, barva)",
        (true, UiLang::Ru) => "Режим Admin: выберите команду или слово (починить, диск, сеть, службы)",
        (false, UiLang::Ru) => "Выберите команду или слово (найти, удалить, сеть, процесс, тема)",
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
    let query = raw_token.trim_start_matches('"');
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

    // 1) History matches (most recent first, max 2)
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

    // 3) PATH executables prefix match (only if user typed at least 2 chars)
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

    // Build top hint line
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
                "Unknown command \"{}\" - try 'help' or a keyword (network, process, delete, repair)",
                query
            ),
            UiLang::Cz => format!(
                "Neznamy prikaz \"{}\" - zkus 'help' nebo ceske slovo (sit, proces, smazat, opravit)",
                query
            ),
            UiLang::Ru => format!(
                "Неизвестная команда \"{}\" - попробуй 'help' или слово (сеть, процесс, удалить, починить)",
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
    let trimmed_tok = raw_token.trim_start_matches('"');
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

    // 2) Environment variables when typing `%VAR`
    if let Some(var_prefix) = trimmed_tok.strip_prefix('%') {
        let low_var = var_prefix.to_ascii_lowercase();
        let mut vars: Vec<(String, String)> = env::vars()
            .filter(|(k, _)| k.to_ascii_lowercase().starts_with(&low_var))
            .collect();
        vars.sort_by_key(|(k, _)| k.to_ascii_lowercase());
        for (k, v) in vars.into_iter().take(7) {
            let formatted = format!("%{}%", k);
            if seen.insert(formatted.to_ascii_lowercase()) {
                let preview = truncate_str(&v, 42);
                let var_label = match lang {
                    UiLang::En => format!("Variable = {}", preview),
                    UiLang::Cz => format!("Promenna = {}", preview),
                    UiLang::Ru => format!("Переменная = {}", preview),
                };
                items.push(SuggestionItem {
                    label: formatted.clone(),
                    replace_prefix: format!("{}{}", prefix_before_token, formatted),
                    desc: var_label,
                    usage: None,
                    kind: ItemKind::EnvVar,
                    score: 850,
                });
            }
        }
        let hint = Some(match lang {
            UiLang::En => "Environment variable %NAME% (insert with Tab)",
            UiLang::Cz => "Promenna prostredi %NAZEV% (vloz pomoci Tab)",
            UiLang::Ru => "Переменная окружения %ИМЯ% (вставка через Tab)",
        }.to_string());
        items.truncate(7);
        return SuggestionResult { hint, items };
    }

    // 3) Command-specific subcommands / flags / templates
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

    // 4) Special case: `admin <cmd>` -> suggest commands after `admin `!
    if matches!(cmd_word.to_ascii_lowercase().as_str(), "admin" | "sudo" | "elevate") {
        let sub = suggest_commands(
            full_before,
            prefix_before_token,
            raw_token,
            &[],
            path_cache,
            true,
            lang,
        );
        for mut it in sub.items {
            if seen.insert(it.label.to_ascii_lowercase()) {
                it.score -= 50;
                items.push(it);
            }
        }
    }

    // 5) Filesystem completions (unless command is strictly non-path like `theme`, `lang`, `bench`, `ping`)
    let skip_fs = matches!(
        cmd_word.to_ascii_lowercase().as_str(),
        "theme" | "lang" | "ping" | "tracert" | "nslookup" | "ipconfig" | "netstat" | "sc" | "shutdown" | "sfc" | "dism" | "winget" | "taskkill"
    ) && !trimmed_tok.contains('\\') && !trimmed_tok.contains('/');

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
    fn test_czech_keyword_search_without_diacritics() {
        let cache = Arc::new(RwLock::new(HashSet::new()));
        let res = compute_suggestions("smazat", 6, &[], &cache, false, false, UiLang::Cz);
        assert!(res.items.iter().any(|i| i.label == "del" || i.label == "rmdir"));
    }

    #[test]
    fn test_czech_keyword_search_with_diacritics() {
        let cache = Arc::new(RwLock::new(HashSet::new()));
        let res = compute_suggestions("síť", 3, &[], &cache, false, false, UiLang::Cz);
        assert!(res.items.iter().any(|i| i.label == "ipconfig" || i.label == "ping"));
    }

    #[test]
    fn test_english_keyword_search_and_hint() {
        let cache = Arc::new(RwLock::new(HashSet::new()));
        let res = compute_suggestions("delete", 6, &[], &cache, false, false, UiLang::En);
        assert!(res.items.iter().any(|i| i.label == "del" || i.label == "rmdir"));
        assert!(res.hint.as_deref().unwrap_or("").starts_with("Usage:"));
    }

    #[test]
    fn test_russian_keyword_search_and_hint() {
        let cache = Arc::new(RwLock::new(HashSet::new()));
        let res = compute_suggestions("удалить", 7, &[], &cache, false, false, UiLang::Ru);
        assert!(res.items.iter().any(|i| i.label == "del" || i.label == "rmdir"));
        assert!(res.hint.as_deref().unwrap_or("").starts_with("Использование:"));
    }

    #[test]
    fn test_argument_usage_hint_and_flags() {
        let cache = Arc::new(RwLock::new(HashSet::new()));
        let res = compute_suggestions("theme ", 6, &[], &cache, false, false, UiLang::En);
        assert!(res.hint.as_deref().unwrap_or("").contains("theme"));
        assert!(res.items.iter().any(|i| i.label == "cyber"));
        assert!(res.items.iter().any(|i| i.label == "matrix"));
    }

    #[test]
    fn test_admin_boosts_repair_commands() {
        let cache = Arc::new(RwLock::new(HashSet::new()));
        let res = compute_suggestions("opravit", 7, &[], &cache, true, false, UiLang::Cz);
        assert!(res.items.iter().any(|i| i.label == "sfc" || i.label == "dism"));
    }
}
