use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::Path;
use std::sync::{Arc, RwLock};

use crate::term::format_size;

#[derive(Clone, Copy)]
pub struct ArgSpec {
    pub value: &'static str,
    pub desc: &'static str,
    pub keywords: &'static [&'static str],
}

#[derive(Clone, Copy)]
pub struct CmdSpec {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub usage: &'static str,
    pub desc: &'static str,
    pub keywords: &'static [&'static str],
    pub admin_only: bool,
    pub dirs_only: bool,
    pub args: &'static [ArgSpec],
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
    /// Short Czech description shown on the right.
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
        usage: "dir [-s] [cesta]",
        desc: "Vypise soubory a slozky v adresari",
        keywords: &["seznam", "soubory", "slozky", "obsah", "vypis", "list", "adresar"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-s", desc: "Rekurzivni souhrn (pocet souboru a celkova velikost)", keywords: &["rekurzivni", "velikost", "celkem", "podslozky"] },
            ArgSpec { value: "/s", desc: "Rekurzivni souhrn (CMD styl)", keywords: &["rekurzivni", "podslozky"] },
        ],
    },
    CmdSpec {
        name: "cd",
        aliases: &["chdir"],
        usage: "cd <adresar>  (napr. cd .. nebo cd C:\\Users)",
        desc: "Zmeni aktualni pracovni adresar",
        keywords: &["prejit", "slozka", "adresar", "cesta", "zpet", "otevrit", "folder"],
        admin_only: false,
        dirs_only: true,
        args: &[
            ArgSpec { value: "..", desc: "O jednu uroven vyse (nadrazena slozka)", keywords: &["zpet", "nahoru", "vyse"] },
            ArgSpec { value: "\\", desc: "Korenovy adresar aktualniho disku", keywords: &["koren", "disk", "root"] },
            ArgSpec { value: "/d", desc: "Umozni prepnout i pismeno disku", keywords: &["disk", "jednotka"] },
        ],
    },
    CmdSpec {
        name: "pwd",
        aliases: &[],
        usage: "pwd",
        desc: "Ukaze cestu k aktualnimu adresari",
        keywords: &["kde", "cesta", "adresar", "aktualni", "slozka"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "find",
        aliases: &["fd"],
        usage: "find <vzor> [cesta] [--all]",
        desc: "Rychle paralelni hledani souboru podle nazvu",
        keywords: &["najit", "hledat", "vyhledat", "soubor", "search", "kde"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "--all", desc: "Prohledat i .git, node_modules a target", keywords: &["vse", "vsechny", "skryte"] },
        ],
    },
    CmdSpec {
        name: "grep",
        aliases: &["findstr"],
        usage: "grep <text> [cesta] [--all]",
        desc: "Rychle hledani textu uvnitr souboru nebo v roure",
        keywords: &["hledat", "najit", "text", "obsah", "uvnitr", "radek", "search"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "--all", desc: "Prohledat i .git, node_modules a target", keywords: &["vse", "vsechny"] },
        ],
    },
    CmdSpec {
        name: "tree",
        aliases: &[],
        usage: "tree [cesta] [hloubka]",
        desc: "Zobrazi barevny strom adresaru a souboru",
        keywords: &["strom", "struktura", "slozky", "prehled", "hierarchie"],
        admin_only: false,
        dirs_only: true,
        args: &[
            ArgSpec { value: ". 2", desc: "Aktualni slozka do hloubky 2 urovni", keywords: &["hloubka", "kratky"] },
            ArgSpec { value: ". 4", desc: "Aktualni slozka do hloubky 4 urovni", keywords: &["hloubka", "detail"] },
        ],
    },
    CmdSpec {
        name: "type",
        aliases: &["cat"],
        usage: "type [-n] <soubor>",
        desc: "Vypise textovy obsah souboru na obrazovku",
        keywords: &["precist", "zobrazit", "obsah", "soubor", "text", "cist", "otevrit"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-n", desc: "Zobrazit cisla radku", keywords: &["cisla", "radky", "lines"] },
        ],
    },
    CmdSpec {
        name: "mkdir",
        aliases: &["md"],
        usage: "mkdir <nazev_slozky>",
        desc: "Vytvori novou slozku (i vnorene cesty)",
        keywords: &["vytvorit", "nova", "slozka", "adresar", "zalozit"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "rmdir",
        aliases: &["rd"],
        usage: "rmdir [/s] <slozka>",
        desc: "Smaze slozku (/s smaze i neprazdnou slozku)",
        keywords: &["smazat", "odstranit", "slozka", "adresar", "vymazat"],
        admin_only: false,
        dirs_only: true,
        args: &[
            ArgSpec { value: "/s", desc: "Smazat slozku vcetne vsech souboru a podslozek", keywords: &["vse", "rekurzivni", "neprazdna"] },
            ArgSpec { value: "-r", desc: "Smazat rekurzivne vcetne obsahu", keywords: &["vse", "rekurzivni"] },
        ],
    },
    CmdSpec {
        name: "del",
        aliases: &["rm", "erase"],
        usage: "del <soubor> [dalsi_soubor...]",
        desc: "Smaze jeden nebo vice souboru",
        keywords: &["smazat", "odstranit", "vymazat", "soubor", "delete"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "copy",
        aliases: &["cp"],
        usage: "copy <zdroj> <cil>",
        desc: "Zkopiruje soubor na nove misto nebo pod novy nazev",
        keywords: &["kopirovat", "zkopirovat", "duplikovat", "soubor", "zaloha"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "move",
        aliases: &["mv", "ren"],
        usage: "move <zdroj> <cil>",
        desc: "Presune nebo prejmenuje soubor ci slozku",
        keywords: &["presunout", "prejmenovat", "rename", "soubor", "slozka"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "echo",
        aliases: &[],
        usage: "echo <text>  (podporuje %PROMENNA% a > soubor.txt)",
        desc: "Vypise text nebo hodnotu promenne",
        keywords: &["vypsat", "text", "tisk", "zapsat", "promenna"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "%PATH%", desc: "Vypise systemovou promennou PATH", keywords: &["cesta", "path"] },
            ArgSpec { value: "%USERNAME%", desc: "Vypise jmeno prihlaseneho uzivatele", keywords: &["uzivatel"] },
            ArgSpec { value: "%ERRORLEVEL%", desc: "Vypise navratovy kod posledniho prikazu", keywords: &["chyba", "kod"] },
        ],
    },
    CmdSpec {
        name: "set",
        aliases: &[],
        usage: "set [KLIC=HODNOTA]",
        desc: "Vypise nebo nastavi promenne prostredi",
        keywords: &["promenne", "prostredi", "env", "nastavit", "path"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "PATH", desc: "Zobrazi aktualni hodnotu PATH", keywords: &["path", "cesta"] },
            ArgSpec { value: "USERPROFILE", desc: "Zobrazi cestu k uzivatelske slozce", keywords: &["uzivatel", "home"] },
        ],
    },
    CmdSpec {
        name: "cls",
        aliases: &["clear"],
        usage: "cls",
        desc: "Vycisti obrazovku terminalu (zkratka: Ctrl+L)",
        keywords: &["vycistit", "smazat", "obrazovka", "uklidit", "cisty"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "sys",
        aliases: &["sysinfo"],
        usage: "sys",
        desc: "Zobrazi systemovy prehled, prava (Admin/Standard) a cas behu",
        keywords: &["system", "info", "informace", "pc", "pocitac", "prava", "stav"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "bench",
        aliases: &[],
        usage: "bench [--runs N] [prikaz]",
        desc: "Porovna rychlost Rust CMD proti klasickemu cmd.exe",
        keywords: &["rychlost", "test", "benchmark", "mereni", "porovnani", "vykon"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "--runs 5", desc: "Spustit 5 opakovani pro presnejsi prumer", keywords: &["opakovani", "pocet"] },
            ArgSpec { value: "--runs 10", desc: "Spustit 10 opakovani", keywords: &["opakovani", "pocet"] },
        ],
    },
    CmdSpec {
        name: "theme",
        aliases: &[],
        usage: "theme <cyber|amber|matrix|nord>",
        desc: "Zmeni barevne tema terminalu",
        keywords: &["barva", "barvy", "vzhled", "motiv", "design", "styl"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "cyber", desc: "Neonove modro-fialove tema (vychozi)", keywords: &["modra", "fialova", "vychozi"] },
            ArgSpec { value: "amber", desc: "Teple oranzovo-zlate retro tema", keywords: &["oranzova", "zlata", "teple"] },
            ArgSpec { value: "matrix", desc: "Zelene hackerske tema", keywords: &["zelena", "hacker"] },
            ArgSpec { value: "nord", desc: "Klidne severske pastelove tema", keywords: &["klidne", "pastelove"] },
        ],
    },
    CmdSpec {
        name: "admin",
        aliases: &["sudo", "elevate"],
        usage: "admin [prikaz]",
        desc: "Otevre Rust CMD jako Administrator nebo spusti prikaz s pravy spravce",
        keywords: &["spravce", "administrator", "prava", "zvysit", "root", "uac"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "history",
        aliases: &[],
        usage: "history",
        desc: "Vypise seznam drive spustenych prikazu",
        keywords: &["historie", "predchozi", "stare", "prikazy", "log"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "whoami",
        aliases: &[],
        usage: "whoami",
        desc: "Vypise jmeno aktualniho uzivatele",
        keywords: &["uzivatel", "kdo", "jmeno", "ucet"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "ver",
        aliases: &[],
        usage: "ver",
        desc: "Zobrazi verzi Rust CMD a rezim opravneni",
        keywords: &["verze", "info", "o programu"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "help",
        aliases: &[],
        usage: "help",
        desc: "Zobrazi prehled vsech vestavenych prikazu a zkratek",
        keywords: &["napoveda", "pomoc", "prikazy", "jak", "nevim", "manual"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "exit",
        aliases: &["quit"],
        usage: "exit [kod]",
        desc: "Zavre okno Rust CMD",
        keywords: &["ukoncit", "zavrit", "konec", "odejit", "vypnout"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    // --- Admin & Windows Repair / System Commands ---
    CmdSpec {
        name: "sfc",
        aliases: &[],
        usage: "sfc /scannow",
        desc: "Kontrola a oprava poskozenych systemovych souboru Windows",
        keywords: &["opravit", "oprava", "kontrola", "windows", "poskozene", "system", "sken"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "/scannow", desc: "Okamzite zkontroluje a opravi vsechny systemove soubory", keywords: &["opravit", "sken", "kontrola"] },
            ArgSpec { value: "/verifyonly", desc: "Pouze zkontroluje soubory bez provadeni oprav", keywords: &["overit", "kontrola"] },
        ],
    },
    CmdSpec {
        name: "dism",
        aliases: &[],
        usage: "dism /Online /Cleanup-Image /RestoreHealth",
        desc: "Oprava obrazu systemu Windows (Component Store)",
        keywords: &["opravit", "oprava", "windows", "obraz", "system", "aktualizace", "zdravi"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "/Online /Cleanup-Image /RestoreHealth", desc: "Opravi poskozeny obraz Windows pres Windows Update", keywords: &["opravit", "obnovit", "zdravi"] },
            ArgSpec { value: "/Online /Cleanup-Image /CheckHealth", desc: "Rychla kontrola, zda je system oznacen jako poskozeny", keywords: &["rychla", "kontrola"] },
            ArgSpec { value: "/Online /Cleanup-Image /ScanHealth", desc: "Hloubkova kontrola obrazu systemu bez zmen", keywords: &["hloubkova", "sken"] },
        ],
    },
    CmdSpec {
        name: "chkdsk",
        aliases: &[],
        usage: "chkdsk C: [/f] [/r]",
        desc: "Kontrola a oprava chyb na disku",
        keywords: &["disk", "kontrola", "opravit", "chyby", "sektory", "ssd", "hdd"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "C: /scan", desc: "Online kontrola disku C: bez restartu", keywords: &["rychla", "online", "sken"] },
            ArgSpec { value: "C: /f /r", desc: "Opravi chyby a najde vadne sektory (vyzaduje restart)", keywords: &["opravit", "sektory", "restart"] },
        ],
    },
    CmdSpec {
        name: "netsh",
        aliases: &[],
        usage: "netsh <oblast> <prikaz>  (napr. netsh wlan show profiles)",
        desc: "Pokrocila konfigurace site, Wi-Fi a firewallu",
        keywords: &["sit", "wifi", "internet", "reset", "firewall", "heslo", "adapter"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "wlan show profiles", desc: "Zobrazi ulozene Wi-Fi site", keywords: &["wifi", "site", "ulozena"] },
            ArgSpec { value: "winsock reset", desc: "Resetuje sitovy katalog Winsock (oprava internetu)", keywords: &["reset", "opravit", "internet"] },
            ArgSpec { value: "int ip reset", desc: "Resetuje TCP/IP zasobnik", keywords: &["reset", "ip", "tcp"] },
            ArgSpec { value: "advfirewall show allprofiles", desc: "Zobrazi stav Windows Firewallu", keywords: &["firewall", "stav"] },
        ],
    },
    CmdSpec {
        name: "sc",
        aliases: &[],
        usage: "sc <query|start|stop> [nazev_sluzby]",
        desc: "Sprava systemovych sluzeb Windows",
        keywords: &["sluzba", "sluzby", "service", "spustit", "zastavit", "restart"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "query", desc: "Vypise bezici sluzby Windows", keywords: &["seznam", "stav", "bezici"] },
            ArgSpec { value: "start", desc: "Spusti zadanou sluzbu (sc start <nazev>)", keywords: &["spustit", "zapnout"] },
            ArgSpec { value: "stop", desc: "Zastavi zadanou sluzbu (sc stop <nazev>)", keywords: &["zastavit", "vypnout"] },
        ],
    },
    CmdSpec {
        name: "powercfg",
        aliases: &[],
        usage: "powercfg </batteryreport|/energy|/list>",
        desc: "Nastaveni napajeni a diagnostika baterie",
        keywords: &["baterie", "napajeni", "energie", "spotreba", "vykon", "report"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "/batteryreport", desc: "Vygeneruje podrobny HTML report stavu baterie", keywords: &["baterie", "stav", "zdravi"] },
            ArgSpec { value: "/energy", desc: "60s analyza spotreby energie a problemu", keywords: &["energie", "analyza"] },
            ArgSpec { value: "/list", desc: "Vypise dostupne schemata napajeni", keywords: &["seznam", "vykon", "rezim"] },
        ],
    },
    CmdSpec {
        name: "shutdown",
        aliases: &[],
        usage: "shutdown </r|/s|/a> [/t sekundy]",
        desc: "Vypnuti, restart nebo zruseni vypnuti pocitace",
        keywords: &["vypnout", "restart", "restartovat", "pocitac", "bios", "uefi"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "/r /t 0", desc: "Okamzity restart pocitace", keywords: &["restart", "hned"] },
            ArgSpec { value: "/s /t 0", desc: "Okamzite vypnuti pocitace", keywords: &["vypnout", "hned"] },
            ArgSpec { value: "/r /fw /t 0", desc: "Restart primo do BIOS / UEFI", keywords: &["bios", "uefi", "firmware"] },
            ArgSpec { value: "/a", desc: "Zrusi naplanovane vypnuti nebo restart", keywords: &["zrusit", "stop"] },
        ],
    },
    CmdSpec {
        name: "diskpart",
        aliases: &[],
        usage: "diskpart",
        desc: "Interaktivni sprava disku a oddilu (opatrne!)",
        keywords: &["disk", "oddil", "format", "usb", "flashka", "partition"],
        admin_only: true,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "bcdedit",
        aliases: &[],
        usage: "bcdedit [/enum]",
        desc: "Zobrazeni a uprava konfigurace spousteni Windows (Boot)",
        keywords: &["boot", "start", "spousteni", "windows", "zavadec"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "/enum", desc: "Vypise aktualni bootovaci zaznamy", keywords: &["seznam", "zobrazit"] },
        ],
    },
    // --- Common Networking, Process & Dev Tools ---
    CmdSpec {
        name: "ipconfig",
        aliases: &[],
        usage: "ipconfig [/all|/flushdns|/renew]",
        desc: "Zobrazi IP adresy, branu a DNS nebo procisti DNS cache",
        keywords: &["ip", "sit", "internet", "dns", "adresa", "wifi", "mac", "ethernet"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "/all", desc: "Detailni informace o vsech sitovych adapterech a MAC", keywords: &["vse", "detail", "mac", "dns"] },
            ArgSpec { value: "/flushdns", desc: "Vymaze DNS cache (pomaha pri problemech s weby)", keywords: &["dns", "cache", "opravit", "vycistit"] },
            ArgSpec { value: "/release", desc: "Uvolni aktualni DHCP IP adresu", keywords: &["uvolnit", "ip", "dhcp"] },
            ArgSpec { value: "/renew", desc: "Ziska novou IP adresu z DHCP serveru", keywords: &["obnovit", "nova", "ip"] },
        ],
    },
    CmdSpec {
        name: "ping",
        aliases: &[],
        usage: "ping [-t] <adresa_nebo_ip>  (napr. ping 8.8.8.8)",
        desc: "Overi dostupnost serveru a zmeri odezvu site (ms)",
        keywords: &["sit", "internet", "odezva", "latence", "test", "spojeni", "dostupnost"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "8.8.8.8", desc: "Test pripojeni k Google DNS", keywords: &["google", "internet", "test"] },
            ArgSpec { value: "1.1.1.1", desc: "Test pripojeni ke Cloudflare DNS", keywords: &["cloudflare", "internet"] },
            ArgSpec { value: "-t", desc: "Prubezny ping az do preruseni Ctrl+C", keywords: &["nekonecny", "prubezny", "stale"] },
        ],
    },
    CmdSpec {
        name: "netstat",
        aliases: &[],
        usage: "netstat -ano",
        desc: "Zobrazi aktivni sitova pripojeni a otevrene porty",
        keywords: &["port", "porty", "sit", "pripojeni", "spojeni", "tcp", "udp", "pid"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-ano", desc: "Vsechny porty a spojeni s PID procesu", keywords: &["porty", "pid", "proces"] },
            ArgSpec { value: "-anob", desc: "Porty vcetne nazvu EXE souboru (vyzaduje Admin)", keywords: &["exe", "program", "admin"] },
        ],
    },
    CmdSpec {
        name: "tracert",
        aliases: &[],
        usage: "tracert <domena_nebo_ip>",
        desc: "Ukazuje trasu sitovych paketu pres jednotlive routery",
        keywords: &["sit", "trasa", "router", "hop", "internet", "diagnostika"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "8.8.8.8", desc: "Trasa ke Google DNS", keywords: &["google", "test"] },
        ],
    },
    CmdSpec {
        name: "nslookup",
        aliases: &[],
        usage: "nslookup <domena>",
        desc: "Zjisti IP adresu domeny nebo otestuje DNS zaznamy",
        keywords: &["dns", "domena", "ip", "sit", "preklad"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "tasklist",
        aliases: &[],
        usage: "tasklist [/fi \"IMAGENAME eq ...\"]",
        desc: "Vypise vsechny bezici procesy a jejich PID a pamet",
        keywords: &["proces", "procesy", "programy", "bezici", "ram", "pamet", "pid"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "/svc", desc: "Zobrazi sluzby bezici v jednotlivych procesech", keywords: &["sluzby"] },
        ],
    },
    CmdSpec {
        name: "taskkill",
        aliases: &[],
        usage: "taskkill /F /IM <nazev.exe>  nebo  taskkill /F /PID <cislo>",
        desc: "Ukonci bezici proces podle nazvu nebo PID",
        keywords: &["ukoncit", "zabit", "kill", "proces", "zavrit", "zaseknuty", "program"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "/F /IM", desc: "Vynucene ukonci proces podle nazvu (napr. notepad.exe)", keywords: &["nazev", "exe", "vynutit"] },
            ArgSpec { value: "/F /PID", desc: "Vynucene ukonci proces podle cisla PID", keywords: &["pid", "cislo"] },
        ],
    },
    CmdSpec {
        name: "winget",
        aliases: &[],
        usage: "winget <search|install|upgrade|list|uninstall> [nazev]",
        desc: "Spravce balicku Windows - instalace a aktualizace programu",
        keywords: &["instalovat", "aktualizovat", "update", "program", "aplikace", "stahnout", "odinstalovat"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "upgrade --all", desc: "Aktualizuje vsechny nainstalovane programy najednou", keywords: &["aktualizovat", "vse", "update"] },
            ArgSpec { value: "search", desc: "Vyhleda program k instalaci (winget search <nazev>)", keywords: &["hledat", "najit"] },
            ArgSpec { value: "install", desc: "Nainstaluje program (winget install <id>)", keywords: &["instalovat", "stahnout"] },
            ArgSpec { value: "list", desc: "Vypise nainstalovane aplikace", keywords: &["seznam", "nainstalovane"] },
            ArgSpec { value: "uninstall", desc: "Odinstaluje aplikaci", keywords: &["odinstalovat", "smazat"] },
        ],
    },
    CmdSpec {
        name: "systeminfo",
        aliases: &[],
        usage: "systeminfo",
        desc: "Podrobne informace o Windows, hardware, RAM a aktualizacich",
        keywords: &["system", "hardware", "windows", "ram", "pocitac", "verze", "uptime"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "robocopy",
        aliases: &[],
        usage: "robocopy <zdroj_slozka> <cil_slozka> [/E] [/MIR]",
        desc: "Rychle a spolehlive kopirovani/synchronizace celych slozek",
        keywords: &["kopirovat", "slozka", "zaloha", "backup", "synchronizace", "zrcadlit"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "/E", desc: "Zkopiruje vsechny podslozky vcetne prazdnych", keywords: &["vse", "podslozky"] },
            ArgSpec { value: "/MIR", desc: "Zrcadli slozku (POZOR: smaze prebytecne soubory v cili)", keywords: &["zrcadlo", "sync"] },
            ArgSpec { value: "/MT:16", desc: "Vicevlaknove kopirovani (16 vlaken)", keywords: &["rychle", "vlakna"] },
        ],
    },
    CmdSpec {
        name: "git",
        aliases: &[],
        usage: "git <prikaz> [argumenty]",
        desc: "Sprava verzi kodu (status, commit, push, pull...)",
        keywords: &["repozitar", "kod", "verze", "commit", "push", "pull", "branch", "github"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "status", desc: "Zobrazi upravene a nesledovane soubory", keywords: &["stav", "zmeny"] },
            ArgSpec { value: "add .", desc: "Prida vsechny zmeny ke commitu", keywords: &["pridat", "vse", "stage"] },
            ArgSpec { value: "commit -m \"\"", desc: "Ulozi zmeny s popiskem commitu", keywords: &["ulozit", "zprava"] },
            ArgSpec { value: "push", desc: "Nahraje commity na vzdaleny server (GitHub)", keywords: &["nahrat", "odeslat", "upload"] },
            ArgSpec { value: "pull", desc: "Stahne nejnovejsi zmeny ze serveru", keywords: &["stahnout", "aktualizovat"] },
            ArgSpec { value: "log --oneline -n 10", desc: "Zobrazi poslednich 10 commitu", keywords: &["historie", "log"] },
            ArgSpec { value: "diff", desc: "Ukaze konkretni radky zmen v kodu", keywords: &["rozdil", "zmeny"] },
            ArgSpec { value: "branch", desc: "Vypise nebo vytvori vetve", keywords: &["vetev", "vetve"] },
            ArgSpec { value: "checkout", desc: "Prepne vetev nebo obnovi soubor", keywords: &["prepnout", "vetev"] },
            ArgSpec { value: "clone", desc: "Naklonuje repozitar z URL", keywords: &["stahnout", "kopie"] },
        ],
    },
    CmdSpec {
        name: "cargo",
        aliases: &[],
        usage: "cargo <run|build|test|check> [argumenty]",
        desc: "Spravce a prekladac projektu v jazyce Rust",
        keywords: &["rust", "prelozit", "kompilace", "build", "spustit", "test"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "run", desc: "Prelozi a spusti Rust projekt (debug)", keywords: &["spustit", "start"] },
            ArgSpec { value: "build --release", desc: "Vytvori optimalizovany release binarni soubor", keywords: &["prelozit", "release", "optimalizace"] },
            ArgSpec { value: "test", desc: "Spusti vsechny unit testy", keywords: &["testy", "overit"] },
            ArgSpec { value: "check", desc: "Rychla kontrola chyb bez generovani .exe", keywords: &["kontrola", "rychla"] },
            ArgSpec { value: "clippy", desc: "Spusti linter a navrhy na zlepseni kodu", keywords: &["linter", "kontrola"] },
            ArgSpec { value: "fmt", desc: "Automaticky zformatuje zdrojovy kod", keywords: &["format", "upravit"] },
            ArgSpec { value: "install --path .", desc: "Nainstaluje binarku do .cargo\\bin", keywords: &["instalovat"] },
        ],
    },
    CmdSpec {
        name: "python",
        aliases: &["py"],
        usage: "python [skript.py | -m modul]",
        desc: "Spusti Python skript nebo interaktivni konzoli",
        keywords: &["skript", "py", "program", "kod"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "--version", desc: "Zobrazi verzi Pythonu", keywords: &["verze"] },
            ArgSpec { value: "-m pip install", desc: "Nainstaluje Python balicek", keywords: &["pip", "instalovat", "balicek"] },
            ArgSpec { value: "-m venv .venv", desc: "Vytvori virtualni prostredi .venv", keywords: &["venv", "prostredi"] },
        ],
    },
    CmdSpec {
        name: "npm",
        aliases: &[],
        usage: "npm <install|run|test> [balicek]",
        desc: "Spravce balicku pro Node.js / JavaScript",
        keywords: &["node", "javascript", "balicky", "instalovat", "web"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "install", desc: "Nainstaluje zavislosti z package.json", keywords: &["instalovat", "zavislosti"] },
            ArgSpec { value: "run dev", desc: "Spusti vyvojovy server", keywords: &["server", "spustit", "dev"] },
            ArgSpec { value: "run build", desc: "Sestavi produkcni build", keywords: &["build", "sestavit"] },
        ],
    },
    CmdSpec {
        name: "curl",
        aliases: &[],
        usage: "curl [-L -o soubor] <URL>",
        desc: "Stazeni souboru nebo volani HTTP/API z webu",
        keywords: &["stahnout", "web", "http", "api", "url", "download"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-I", desc: "Stahne jen HTTP hlavicky (rychly test URL)", keywords: &["hlavicky", "test"] },
            ArgSpec { value: "-LO", desc: "Stahne soubor z URL a ulozi pod jeho nazvem", keywords: &["stahnout", "ulozit"] },
        ],
    },
    CmdSpec {
        name: "ssh",
        aliases: &[],
        usage: "ssh <uzivatel>@<server>",
        desc: "Zabezpecene vzdalene pripojeni k serveru",
        keywords: &["server", "vzdalene", "pripojeni", "linux", "terminal"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "code",
        aliases: &[],
        usage: "code [soubor_nebo_slozka]",
        desc: "Otevre soubor nebo aktualni slozku ve VS Code",
        keywords: &["editor", "vscode", "otevrit", "upravit", "kod"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: ".", desc: "Otevre aktualni slozku ve VS Code", keywords: &["aktualni", "slozka"] },
        ],
    },
    CmdSpec {
        name: "explorer",
        aliases: &[],
        usage: "explorer [cesta]",
        desc: "Otevre Pruzkumnik souboru Windows v dane slozce",
        keywords: &["pruzkumnik", "okno", "otevrit", "slozka", "windows"],
        admin_only: false,
        dirs_only: true,
        args: &[
            ArgSpec { value: ".", desc: "Otevre aktualni slozku v Pruzkumniku", keywords: &["aktualni", "tady"] },
        ],
    },
    CmdSpec {
        name: "notepad",
        aliases: &[],
        usage: "notepad <soubor>",
        desc: "Otevre textovy soubor v Poznamkovem bloku",
        keywords: &["editor", "upravit", "text", "poznamky", "otevrit"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "rust-ps",
        aliases: &[],
        usage: "rust-ps",
        desc: "Spusti Rust PowerShell",
        keywords: &["powershell", "ps", "prepnout", "shell"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
];

/// Normalizes Czech accents and lowercases for accent-insensitive search.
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
            other => other.to_ascii_lowercase(),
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
        return build_starter_suggestions(&seg_prefix, is_admin);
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

fn build_starter_suggestions(seg_prefix: &str, is_admin: bool) -> SuggestionResult {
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
                desc: spec.desc.to_string(),
                usage: Some(spec.usage.to_string()),
                kind,
                score: 100 - idx as i32,
            });
        }
    }

    let hint = if is_admin {
        Some("Admin rezim: vyber prikaz nebo napis ceske slovo (napr. opravit, disk, sit, sluzby)".to_string())
    } else {
        Some("Vyber prikaz nebo napis ceske slovo (napr. najit, smazat, sit, proces, barva)".to_string())
    };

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
) -> SuggestionResult {
    let query = raw_token.trim_start_matches('"');
    let lower_q = query.to_ascii_lowercase();
    let folded_q = fold_czech(query);
    let lower_full = full_before.to_ascii_lowercase();

    let mut items: Vec<SuggestionItem> = Vec::new();
    let mut seen_labels: HashSet<String> = HashSet::new();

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
                    desc: "Z historie prikazu".to_string(),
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

    // 2) Catalog matches (exact prefix on name/alias, substring, or Czech keyword/description)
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
        } else if folded_q.len() >= 2 {
            // Czech keyword & description search!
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
                && fold_czech(spec.desc).contains(&folded_q);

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
                    desc: spec.desc.to_string(),
                    usage: Some(spec.usage.to_string()),
                    kind,
                    score: s,
                });
            }
        }
    }

    // 3) PATH executables prefix match (only if user typed at least 2 chars)
    if lower_q.len() >= 2 {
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
                        desc: "Program v PATH".to_string(),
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
            Some(format!("Pouziti: {}  -  {}", usage, first.desc))
        } else if any_keyword_only {
            Some(format!("Navrhy pro \"{}\" (vyber sipkami a stiskni Tab):", query))
        } else {
            None
        }
    } else if query.len() >= 2 {
        Some(format!(
            "Neznamy prikaz \"{}\" - zkus 'help' nebo ceske slovo (sit, proces, smazat, opravit)",
            query
        ))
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
) -> SuggestionResult {
    let spec = find_cmd_spec(cmd_word);
    let trimmed_tok = raw_token.trim_start_matches('"');
    let lower_tok = trimmed_tok.to_ascii_lowercase();
    let folded_tok = fold_czech(trimmed_tok);
    let lower_full = full_before.to_ascii_lowercase();

    let mut items: Vec<SuggestionItem> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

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
                    desc: "Z historie prikazu".to_string(),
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
                items.push(SuggestionItem {
                    label: formatted.clone(),
                    replace_prefix: format!("{}{}", prefix_before_token, formatted),
                    desc: format!("Promenna = {}", preview),
                    usage: None,
                    kind: ItemKind::EnvVar,
                    score: 850,
                });
            }
        }
        let hint = Some("Promenna prostredi %NAZEV% (vloz pomoci Tab)".to_string());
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
                || (folded_tok.len() >= 2
                    && (arg.keywords.iter().any(|k| fold_czech(k).contains(&folded_tok))
                        || fold_czech(arg.desc).contains(&folded_tok)));
            if matches_arg && seen.insert(val_low) {
                items.push(SuggestionItem {
                    label: arg.value.to_string(),
                    replace_prefix: format!("{}{}", prefix_before_token, arg.value),
                    desc: arg.desc.to_string(),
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
        );
        for mut it in sub.items {
            if seen.insert(it.label.to_ascii_lowercase()) {
                it.score -= 50;
                items.push(it);
            }
        }
    }

    // 5) Filesystem completions (unless command is strictly non-path like `theme`, `bench`, `ping`)
    let skip_fs = matches!(
        cmd_word.to_ascii_lowercase().as_str(),
        "theme" | "ping" | "tracert" | "nslookup" | "ipconfig" | "netstat" | "sc" | "shutdown" | "sfc" | "dism" | "winget" | "taskkill"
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
                        desc: "Slozka".to_string(),
                        usage: None,
                        kind: ItemKind::Dir,
                        score: 720,
                    });
                }
            }
            for (_, full, size) in fs_files.into_iter().take(6) {
                let formatted = quote_if_spaces(&full);
                if seen.insert(full.to_ascii_lowercase()) {
                    items.push(SuggestionItem {
                        label: full,
                        replace_prefix: format!("{}{}", prefix_before_token, formatted),
                        desc: format!("Soubor ({})", format_size(size)),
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
            "  [vyzaduje Admin - zkus: admin ...]"
        } else {
            ""
        };
        Some(format!("Pouziti: {}  -  {}{}", cmd_spec.usage, cmd_spec.desc, admin_note))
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
        let res = compute_suggestions("smazat", 6, &[], &cache, false, false);
        assert!(res.items.iter().any(|i| i.label == "del" || i.label == "rmdir"));
    }

    #[test]
    fn test_czech_keyword_search_with_diacritics() {
        let cache = Arc::new(RwLock::new(HashSet::new()));
        let res = compute_suggestions("síť", 3, &[], &cache, false, false);
        assert!(res.items.iter().any(|i| i.label == "ipconfig" || i.label == "ping"));
    }

    #[test]
    fn test_argument_usage_hint_and_flags() {
        let cache = Arc::new(RwLock::new(HashSet::new()));
        let res = compute_suggestions("theme ", 6, &[], &cache, false, false);
        assert!(res.hint.as_deref().unwrap_or("").contains("theme"));
        assert!(res.items.iter().any(|i| i.label == "cyber"));
        assert!(res.items.iter().any(|i| i.label == "matrix"));
    }

    #[test]
    fn test_admin_boosts_repair_commands() {
        let cache = Arc::new(RwLock::new(HashSet::new()));
        let res = compute_suggestions("opravit", 7, &[], &cache, true, false);
        assert!(res.items.iter().any(|i| i.label == "sfc" || i.label == "dism"));
    }
}
