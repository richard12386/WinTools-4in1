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
        usage: "Get-ChildItem [cesta] [-Recurse] [-Force] [-Filter *.rs]",
        desc: "Rychly vypis souboru a slozek v adresari",
        keywords: &["seznam", "soubory", "slozky", "obsah", "vypis", "adresar", "list"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Recurse", desc: "Rekurzivni souhrn vsech podslozek a velikosti", keywords: &["rekurzivni", "velikost", "podslozky", "vse"] },
            ArgSpec { value: "-Force", desc: "Zobrazit i skryte soubory a slozky", keywords: &["skryte", "vse", "hidden"] },
            ArgSpec { value: "-Directory", desc: "Vypsat pouze slozky", keywords: &["slozky", "adresare"] },
            ArgSpec { value: "-File", desc: "Vypsat pouze soubory", keywords: &["soubory"] },
            ArgSpec { value: "-Filter", desc: "Filtrovat podle vzoru (napr. -Filter *.txt)", keywords: &["filtr", "pripona", "vzor"] },
        ],
    },
    CmdSpec {
        name: "Set-Location",
        aliases: &["sl", "cd", "chdir"],
        usage: "Set-Location <adresar|-|~>  (cd .. o uroven vyse, cd - zpet)",
        desc: "Zmeni aktualni pracovni adresar",
        keywords: &["prejit", "slozka", "adresar", "cesta", "zpet", "otevrit", "domu"],
        admin_only: false,
        dirs_only: true,
        args: &[
            ArgSpec { value: "..", desc: "O jednu uroven vyse (nadrazena slozka)", keywords: &["nahoru", "vyse", "zpet"] },
            ArgSpec { value: "-", desc: "Vratit se do predchozi slozky", keywords: &["predchozi", "zpet"] },
            ArgSpec { value: "~", desc: "Prejit do domovskeho adresare uzivatele", keywords: &["domu", "home", "uzivatel"] },
        ],
    },
    CmdSpec {
        name: "Get-Location",
        aliases: &["gl", "pwd"],
        usage: "Get-Location",
        desc: "Zobrazi cestu k aktualnimu adresari",
        keywords: &["kde", "cesta", "adresar", "aktualni", "slozka"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Get-Content",
        aliases: &["gc", "cat", "type"],
        usage: "Get-Content <soubor> [-Head N] [-Tail N] [-n]",
        desc: "Vypise obsah textoveho souboru",
        keywords: &["precist", "zobrazit", "obsah", "soubor", "text", "cist", "otevrit"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Head 20", desc: "Zobrazit jen prvnich 20 radku souboru", keywords: &["zacatek", "prvni", "radky"] },
            ArgSpec { value: "-Tail 20", desc: "Zobrazit jen poslednich 20 radku (skvele pro logy)", keywords: &["konec", "posledni", "log"] },
            ArgSpec { value: "-n", desc: "Zobrazit cisla radku", keywords: &["cisla", "radky"] },
        ],
    },
    CmdSpec {
        name: "Set-Content",
        aliases: &["sc"],
        usage: "Set-Content <soubor> <text>",
        desc: "Zapise text do souboru (prepise puvodni obsah)",
        keywords: &["zapsat", "ulozit", "prepsat", "soubor", "text"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Add-Content",
        aliases: &["ac"],
        usage: "Add-Content <soubor> <text>",
        desc: "Pripoji novy radek na konec souboru",
        keywords: &["pripojit", "pridat", "dopsat", "soubor", "text"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Select-String",
        aliases: &["sls", "grep", "findstr"],
        usage: "Select-String <text> [cesta] [--all]",
        desc: "Rychle paralelni hledani textu v souborech nebo v roure",
        keywords: &["hledat", "najit", "text", "obsah", "uvnitr", "radek", "search"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "--all", desc: "Prohledat i .git, node_modules a target", keywords: &["vse", "vsechny"] },
            ArgSpec { value: "-Pattern", desc: "Zadani hledaneho textu", keywords: &["vzor", "text"] },
        ],
    },
    CmdSpec {
        name: "Find-File",
        aliases: &["find", "fd"],
        usage: "Find-File <vzor> [cesta] [--all]",
        desc: "Rychle paralelni vyhledavani souboru podle nazvu",
        keywords: &["najit", "hledat", "vyhledat", "soubor", "kde", "search"],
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
        desc: "Barevny strom adresaru a souboru",
        keywords: &["strom", "struktura", "slozky", "prehled", "hierarchie"],
        admin_only: false,
        dirs_only: true,
        args: &[
            ArgSpec { value: ". 2", desc: "Aktualni slozka do hloubky 2 urovni", keywords: &["hloubka"] },
            ArgSpec { value: ". 4", desc: "Aktualni slozka do hloubky 4 urovni", keywords: &["detail"] },
        ],
    },
    CmdSpec {
        name: "New-Item",
        aliases: &["ni", "mkdir", "md", "touch"],
        usage: "New-Item <cesta> [-ItemType File|Directory]",
        desc: "Vytvori novy soubor nebo slozku",
        keywords: &["vytvorit", "novy", "nova", "soubor", "slozka", "adresar", "zalozit"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-ItemType Directory", desc: "Vytvori novou slozku", keywords: &["slozka", "adresar"] },
            ArgSpec { value: "-ItemType File", desc: "Vytvori prazdny soubor", keywords: &["soubor"] },
        ],
    },
    CmdSpec {
        name: "Remove-Item",
        aliases: &["ri", "rm", "del", "erase", "rmdir", "rd"],
        usage: "Remove-Item [-Recurse] [-Force] <cesta>",
        desc: "Smaze soubor nebo slozku (-Recurse i neprazdnou)",
        keywords: &["smazat", "odstranit", "vymazat", "soubor", "slozka", "delete"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Recurse", desc: "Smaze slozku vcetne vsech podslozek a souboru", keywords: &["vse", "rekurzivni", "slozka"] },
            ArgSpec { value: "-Force", desc: "Vynuti smazani bez potvrzeni", keywords: &["vynutit", "silou"] },
        ],
    },
    CmdSpec {
        name: "Copy-Item",
        aliases: &["cpi", "cp", "copy"],
        usage: "Copy-Item <zdroj> <cil>",
        desc: "Zkopiruje soubor na nove misto",
        keywords: &["kopirovat", "zkopirovat", "duplikovat", "soubor", "zaloha"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Move-Item",
        aliases: &["mi", "mv", "move", "Rename-Item", "rni", "ren"],
        usage: "Move-Item <zdroj> <cil>",
        desc: "Presune nebo prejmenuje soubor ci slozku",
        keywords: &["presunout", "prejmenovat", "rename", "soubor", "slozka"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Test-Path",
        aliases: &["tp"],
        usage: "Test-Path <cesta>",
        desc: "Overi, zda soubor nebo slozka existuje (True / False)",
        keywords: &["existuje", "overit", "kontrola", "cesta", "soubor"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Get-Item",
        aliases: &["gi"],
        usage: "Get-Item <cesta>",
        desc: "Zobrazi detailni metadata souboru nebo slozky",
        keywords: &["detail", "velikost", "vlastnosti", "info", "soubor"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Get-Process",
        aliases: &["gps", "ps"],
        usage: "Get-Process [filtr] [-Top N] [-Mem]",
        desc: "Nativni ultra-rychly vypis bezicich procesu (PID, RAM, vlakna)",
        keywords: &["proces", "procesy", "programy", "bezici", "ram", "pamet", "pid", "tasklist"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Mem -Top 15", desc: "Top 15 procesu podle spotreby pameti RAM", keywords: &["ram", "pamet", "nejvic", "top"] },
            ArgSpec { value: "-Top 20", desc: "Zobrazit prvnich 20 procesu", keywords: &["top", "limit"] },
            ArgSpec { value: "-Mem", desc: "Seradit podle vyuziti pameti RAM", keywords: &["pamet", "ram", "seradit"] },
        ],
    },
    CmdSpec {
        name: "Stop-Process",
        aliases: &["spps", "kill"],
        usage: "Stop-Process -Id <PID>  nebo  Stop-Process -Name <nazev>",
        desc: "Ukonci bezici proces podle PID nebo nazvu",
        keywords: &["ukoncit", "zabit", "proces", "zavrit", "zaseknuty", "program", "taskkill"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Name", desc: "Ukonci proces podle nazvu (napr. -Name notepad)", keywords: &["nazev", "program"] },
            ArgSpec { value: "-Id", desc: "Ukonci proces podle cisla PID (napr. -Id 1234)", keywords: &["pid", "cislo"] },
        ],
    },
    CmdSpec {
        name: "Get-Date",
        aliases: &["date"],
        usage: "Get-Date",
        desc: "Zobrazi aktualni datum a cas",
        keywords: &["datum", "cas", "hodiny", "dnes", "kalendar"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Get-Env",
        aliases: &["env", "set"],
        usage: "Get-Env [NAZEV]  (nastaveni: $env:VAR = 'hodnota')",
        desc: "Vypise nebo upravi promenne prostredi",
        keywords: &["promenne", "prostredi", "path", "nastavit"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "PATH", desc: "Zobrazi aktualni promennou PATH", keywords: &["path", "cesta"] },
            ArgSpec { value: "USERNAME", desc: "Zobrazi jmeno uzivatele", keywords: &["uzivatel"] },
        ],
    },
    CmdSpec {
        name: "Get-Command",
        aliases: &["gcm", "which"],
        usage: "Get-Command <nazev_prikazu>",
        desc: "Zjisti, odkud se prikaz spousti (vestaveny / cesta k .exe)",
        keywords: &["kde", "prikaz", "cesta", "exe", "najit"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Measure-Command",
        aliases: &[],
        usage: "Measure-Command <prikaz>",
        desc: "Zmeri presnou dobu behu zadaneho prikazu",
        keywords: &["cas", "zmerit", "rychlost", "doba", "benchmark"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Get-SystemInfo",
        aliases: &["sys", "sysinfo"],
        usage: "Get-SystemInfo",
        desc: "Systemovy prehled, rezim opravneni (Admin/Standard) a cas behu",
        keywords: &["system", "info", "informace", "pc", "pocitac", "prava", "stav"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "bench",
        aliases: &[],
        usage: "bench [-Runs N] [prikaz]",
        desc: "Porovna rychlost Rust PowerShell vs Windows powershell.exe",
        keywords: &["rychlost", "test", "benchmark", "mereni", "porovnani", "vykon"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Runs 5", desc: "Spustit 5 opakovani pro presnejsi prumer", keywords: &["opakovani", "pocet"] },
        ],
    },
    CmdSpec {
        name: "theme",
        aliases: &[],
        usage: "theme <powershell|cyber|amber|matrix|nord>",
        desc: "Zmeni barevne tema terminalu",
        keywords: &["barva", "barvy", "vzhled", "motiv", "design", "styl"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "powershell", desc: "Modro-oranzove tema Rust PowerShell (vychozi)", keywords: &["modra", "vychozi"] },
            ArgSpec { value: "cyber", desc: "Neonove modro-fialove tema", keywords: &["fialova", "neon"] },
            ArgSpec { value: "amber", desc: "Teple oranzovo-zlate retro tema", keywords: &["oranzova", "zlata"] },
            ArgSpec { value: "matrix", desc: "Zelene hackerske tema", keywords: &["zelena", "hacker"] },
            ArgSpec { value: "nord", desc: "Klidne severske pastelove tema", keywords: &["klidne", "pastelove"] },
        ],
    },
    CmdSpec {
        name: "admin",
        aliases: &["sudo", "elevate"],
        usage: "admin [prikaz]",
        desc: "Otevre Rust PowerShell jako Administrator nebo spusti prikaz s pravy spravce",
        keywords: &["spravce", "administrator", "prava", "zvysit", "root", "uac"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "ps-exec",
        aliases: &["pwsh-raw"],
        usage: "ps-exec <powershell_prikaz>",
        desc: "Vynuti spusteni prikazu primo v klasickem Windows powershell.exe",
        keywords: &["powershell", "klasicky", "vynutit", "skript"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Clear-Host",
        aliases: &["cls", "clear"],
        usage: "Clear-Host",
        desc: "Vycisti obrazovku terminalu (zkratka: Ctrl+L)",
        keywords: &["vycistit", "smazat", "obrazovka", "uklidit"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Write-Output",
        aliases: &["Write-Host", "echo"],
        usage: "Write-Output <text>  (podporuje $env:VAR, $PWD, $HOME)",
        desc: "Vypise text nebo hodnotu promenne",
        keywords: &["vypsat", "text", "tisk", "promenna"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "$PWD", desc: "Aktualni pracovni adresar", keywords: &["cesta", "adresar"] },
            ArgSpec { value: "$HOME", desc: "Domovska slozka uzivatele", keywords: &["domu", "uzivatel"] },
            ArgSpec { value: "$env:PATH", desc: "Hodnota systemove promenne PATH", keywords: &["path"] },
        ],
    },
    CmdSpec {
        name: "Get-History",
        aliases: &["history", "h"],
        usage: "Get-History",
        desc: "Zobrazi historii drive spustenych prikazu",
        keywords: &["historie", "predchozi", "stare", "prikazy"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "whoami",
        aliases: &[],
        usage: "whoami",
        desc: "Vypise aktualniho uzivatele a nazev pocitace",
        keywords: &["uzivatel", "kdo", "jmeno", "ucet"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "hostname",
        aliases: &[],
        usage: "hostname",
        desc: "Vypise sitovy nazev tohoto pocitace",
        keywords: &["pocitac", "nazev", "host", "jmeno"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Get-Help",
        aliases: &["help"],
        usage: "Get-Help",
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
        desc: "Zavre okno Rust PowerShell",
        keywords: &["ukoncit", "zavrit", "konec", "odejit"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    // --- Full PowerShell Cmdlets (delegated automatically to powershell.exe) ---
    CmdSpec {
        name: "Get-Service",
        aliases: &["gsv"],
        usage: "Get-Service [nazev]",
        desc: "Vypise systemove sluzby Windows a jejich stav (Running/Stopped)",
        keywords: &["sluzba", "sluzby", "service", "stav", "windows"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "| Where-Object { $_.Status -eq 'Running' }", desc: "Jen aktualne bezici sluzby", keywords: &["bezici", "aktivni"] },
        ],
    },
    CmdSpec {
        name: "Restart-Service",
        aliases: &[],
        usage: "Restart-Service -Name <nazev_sluzby>",
        desc: "Restartuje systemovou sluzbu Windows",
        keywords: &["sluzba", "sluzby", "restart", "restartovat", "service"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Name", desc: "Nazev sluzby k restartovani", keywords: &["nazev"] },
        ],
    },
    CmdSpec {
        name: "Start-Service",
        aliases: &[],
        usage: "Start-Service -Name <nazev_sluzby>",
        desc: "Spusti zastavenou systemovou sluzbu",
        keywords: &["sluzba", "spustit", "zapnout", "service"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Name", desc: "Nazev sluzby ke spusteni", keywords: &["nazev"] },
        ],
    },
    CmdSpec {
        name: "Stop-Service",
        aliases: &[],
        usage: "Stop-Service -Name <nazev_sluzby>",
        desc: "Zastavi bezici systemovou sluzbu",
        keywords: &["sluzba", "zastavit", "vypnout", "service"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Name", desc: "Nazev sluzby k zastaveni", keywords: &["nazev"] },
        ],
    },
    CmdSpec {
        name: "Get-NetIPAddress",
        aliases: &[],
        usage: "Get-NetIPAddress [-AddressFamily IPv4]",
        desc: "Zobrazi IP adresy vsech sitovych rozhrani",
        keywords: &["ip", "sit", "adresa", "internet", "wifi", "ethernet"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-AddressFamily IPv4", desc: "Pouze IPv4 adresy", keywords: &["ipv4"] },
        ],
    },
    CmdSpec {
        name: "Get-NetAdapter",
        aliases: &[],
        usage: "Get-NetAdapter",
        desc: "Zobrazi sitove karty (Wi-Fi, Ethernet), rychlost a stav",
        keywords: &["sit", "karta", "wifi", "ethernet", "adapter", "mac"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Test-NetConnection",
        aliases: &["tnc"],
        usage: "Test-NetConnection <server> [-Port 443]",
        desc: "Otestuje dostupnost serveru a konkretniho TCP portu",
        keywords: &["sit", "port", "test", "spojeni", "ping", "internet", "diagnostika"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "8.8.8.8", desc: "Test spojeni na Google DNS", keywords: &["google", "internet"] },
            ArgSpec { value: "google.com -Port 443", desc: "Test HTTPS portu 443", keywords: &["https", "port", "web"] },
        ],
    },
    CmdSpec {
        name: "Get-NetTCPConnection",
        aliases: &[],
        usage: "Get-NetTCPConnection [-State Listen]",
        desc: "Vypise otevrene TCP porty a aktivni pripojeni (PowerShell netstat)",
        keywords: &["port", "porty", "tcp", "sit", "pripojeni", "netstat"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-State Listen", desc: "Zobrazi jen naslouchajici (otevrene) porty", keywords: &["otevrene", "listen"] },
        ],
    },
    CmdSpec {
        name: "Get-Volume",
        aliases: &[],
        usage: "Get-Volume",
        desc: "Zobrazi disky, pismena jednotek, volne misto a zdravi",
        keywords: &["disk", "disky", "misto", "volne", "kapacita", "ssd", "hdd", "velikost"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Get-Disk",
        aliases: &[],
        usage: "Get-Disk",
        desc: "Zobrazi fyzicke disky, velikost a jejich stav",
        keywords: &["disk", "disky", "ssd", "hdd", "hardware", "zdravi"],
        admin_only: true,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Get-ExecutionPolicy",
        aliases: &[],
        usage: "Get-ExecutionPolicy [-List]",
        desc: "Zobrazi aktualni politiku spousteni PowerShell skriptu",
        keywords: &["politika", "skript", "ps1", "opravneni", "povolit"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-List", desc: "Zobrazi politiku pro vsechny urovne", keywords: &["seznam", "vse"] },
        ],
    },
    CmdSpec {
        name: "Set-ExecutionPolicy",
        aliases: &[],
        usage: "Set-ExecutionPolicy RemoteSigned -Scope CurrentUser",
        desc: "Povoli nebo omezi spousteni .ps1 skriptu",
        keywords: &["povolit", "skript", "ps1", "politika", "nastavit"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "RemoteSigned -Scope CurrentUser", desc: "Bezpecne povoli lokalni skripty pro aktualniho uzivatele", keywords: &["povolit", "bezpecne", "uzivatel"] },
            ArgSpec { value: "Restricted", desc: "Zakaze spousteni skriptu", keywords: &["zakazat"] },
        ],
    },
    CmdSpec {
        name: "Invoke-WebRequest",
        aliases: &["iwr"],
        usage: "Invoke-WebRequest -Uri <URL> [-OutFile soubor]",
        desc: "Stahne webovou stranku nebo soubor z internetu",
        keywords: &["stahnout", "web", "http", "url", "download", "api"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Uri", desc: "Cilova URL adresa", keywords: &["url", "adresa"] },
            ArgSpec { value: "-OutFile", desc: "Cesta, kam ulozit stazeny soubor", keywords: &["ulozit", "soubor"] },
        ],
    },
    CmdSpec {
        name: "Get-FileHash",
        aliases: &[],
        usage: "Get-FileHash <soubor> [-Algorithm SHA256]",
        desc: "Spocita kontrolni soucet (hash) souboru pro overeni integrity",
        keywords: &["hash", "sha256", "md5", "overit", "soucet", "kontrola"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Algorithm SHA256", desc: "Vychozi bezpecny hash SHA256", keywords: &["sha256"] },
            ArgSpec { value: "-Algorithm MD5", desc: "Klasicky hash MD5", keywords: &["md5"] },
        ],
    },
    CmdSpec {
        name: "Compress-Archive",
        aliases: &[],
        usage: "Compress-Archive -Path <zdroj> -DestinationPath <archiv.zip>",
        desc: "Zabali soubory nebo slozku do ZIP archivu",
        keywords: &["zip", "zabalit", "archiv", "komprese", "komprimovat"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Path", desc: "Co se ma zabalit", keywords: &["zdroj"] },
            ArgSpec { value: "-DestinationPath", desc: "Nazev vysledneho .zip souboru", keywords: &["cil", "zip"] },
        ],
    },
    CmdSpec {
        name: "Expand-Archive",
        aliases: &[],
        usage: "Expand-Archive -Path <archiv.zip> -DestinationPath <slozka>",
        desc: "Rozbali ZIP archiv do zvolene slozky",
        keywords: &["zip", "rozbalit", "archiv", "extrahovat", "unzip"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Path", desc: "Cesta k .zip archivu", keywords: &["zdroj", "zip"] },
            ArgSpec { value: "-DestinationPath", desc: "Cilova slozka pro rozbaleni", keywords: &["cil", "slozka"] },
        ],
    },
    CmdSpec {
        name: "Get-WinEvent",
        aliases: &[],
        usage: "Get-WinEvent -LogName System -MaxEvents 20",
        desc: "Cte systemove protokoly udalosti Windows (chyby, varovani)",
        keywords: &["log", "logy", "chyby", "udalosti", "diagnostika", "windows"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-LogName System -MaxEvents 20", desc: "Poslednich 20 udalosti ze systemoveho logu", keywords: &["system", "posledni"] },
            ArgSpec { value: "-LogName Application -MaxEvents 20", desc: "Poslednich 20 udalosti z aplikacniho logu", keywords: &["aplikace"] },
        ],
    },
    CmdSpec {
        name: "Get-HotFix",
        aliases: &[],
        usage: "Get-HotFix",
        desc: "Vypise nainstalovane aktualizace Windows (KB)",
        keywords: &["aktualizace", "update", "windows", "kb", "zaplaty"],
        admin_only: false,
        dirs_only: false,
        args: &[],
    },
    CmdSpec {
        name: "Restart-Computer",
        aliases: &[],
        usage: "Restart-Computer [-Force]",
        desc: "Restartuje pocitac",
        keywords: &["restart", "restartovat", "pocitac", "znovu"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Force", desc: "Okamzity vynuceny restart", keywords: &["hned", "vynutit"] },
        ],
    },
    CmdSpec {
        name: "Stop-Computer",
        aliases: &[],
        usage: "Stop-Computer [-Force]",
        desc: "Vypne pocitac",
        keywords: &["vypnout", "pocitac", "shutdown"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "-Force", desc: "Okamzite vynucene vypnuti", keywords: &["hned", "vynutit"] },
        ],
    },
    // --- Classic Admin & Dev Tools ---
    CmdSpec {
        name: "sfc",
        aliases: &[],
        usage: "sfc /scannow",
        desc: "Kontrola a oprava poskozenych systemovych souboru Windows",
        keywords: &["opravit", "oprava", "kontrola", "windows", "poskozene", "system", "sken"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "/scannow", desc: "Okamzite zkontroluje a opravi systemove soubory", keywords: &["opravit", "sken"] },
            ArgSpec { value: "/verifyonly", desc: "Pouze zkontroluje bez uprav", keywords: &["overit"] },
        ],
    },
    CmdSpec {
        name: "dism",
        aliases: &[],
        usage: "dism /Online /Cleanup-Image /RestoreHealth",
        desc: "Oprava obrazu systemu Windows (Component Store)",
        keywords: &["opravit", "oprava", "windows", "obraz", "system", "zdravi"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "/Online /Cleanup-Image /RestoreHealth", desc: "Opravi obraz Windows pres Windows Update", keywords: &["opravit", "obnovit"] },
            ArgSpec { value: "/Online /Cleanup-Image /CheckHealth", desc: "Rychla kontrola zdravi systemu", keywords: &["kontrola"] },
        ],
    },
    CmdSpec {
        name: "chkdsk",
        aliases: &[],
        usage: "chkdsk C: [/f] [/r]",
        desc: "Kontrola a oprava chyb na disku",
        keywords: &["disk", "kontrola", "opravit", "chyby", "sektory"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "C: /scan", desc: "Online kontrola disku C: bez restartu", keywords: &["online", "rychla"] },
            ArgSpec { value: "C: /f /r", desc: "Opravi chyby a vadne sektory (vyzaduje restart)", keywords: &["opravit", "restart"] },
        ],
    },
    CmdSpec {
        name: "netsh",
        aliases: &[],
        usage: "netsh <oblast> <prikaz>  (napr. netsh wlan show profiles)",
        desc: "Konfigurace site, Wi-Fi a Windows Firewallu",
        keywords: &["sit", "wifi", "internet", "reset", "firewall"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "wlan show profiles", desc: "Zobrazi ulozene Wi-Fi site", keywords: &["wifi"] },
            ArgSpec { value: "winsock reset", desc: "Resetuje sitovy katalog Winsock", keywords: &["reset", "opravit"] },
            ArgSpec { value: "int ip reset", desc: "Resetuje TCP/IP zasobnik", keywords: &["reset", "ip"] },
        ],
    },
    CmdSpec {
        name: "powercfg",
        aliases: &[],
        usage: "powercfg </batteryreport|/energy|/list>",
        desc: "Nastaveni napajeni a diagnostika baterie",
        keywords: &["baterie", "napajeni", "energie", "spotreba"],
        admin_only: true,
        dirs_only: false,
        args: &[
            ArgSpec { value: "/batteryreport", desc: "Vygeneruje HTML report stavu baterie", keywords: &["baterie"] },
            ArgSpec { value: "/list", desc: "Vypise schemata napajeni", keywords: &["seznam"] },
        ],
    },
    CmdSpec {
        name: "winget",
        aliases: &[],
        usage: "winget <search|install|upgrade|list|uninstall> [nazev]",
        desc: "Spravce balicku Windows - instalace a aktualizace programu",
        keywords: &["instalovat", "aktualizovat", "update", "program", "aplikace", "stahnout"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "upgrade --all", desc: "Aktualizuje vsechny nainstalovane programy", keywords: &["aktualizovat", "vse"] },
            ArgSpec { value: "search", desc: "Vyhleda program k instalaci", keywords: &["hledat"] },
            ArgSpec { value: "install", desc: "Nainstaluje program", keywords: &["instalovat"] },
            ArgSpec { value: "list", desc: "Vypise nainstalovane aplikace", keywords: &["seznam"] },
            ArgSpec { value: "uninstall", desc: "Odinstaluje aplikaci", keywords: &["odinstalovat", "smazat"] },
        ],
    },
    CmdSpec {
        name: "ipconfig",
        aliases: &[],
        usage: "ipconfig [/all|/flushdns|/renew]",
        desc: "Rychly vypis IP adres nebo vycisteni DNS cache",
        keywords: &["ip", "sit", "internet", "dns", "wifi", "mac"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "/all", desc: "Detailni informace o sitovych adapterech", keywords: &["vse", "detail"] },
            ArgSpec { value: "/flushdns", desc: "Vymaze DNS cache", keywords: &["dns", "vycistit"] },
        ],
    },
    CmdSpec {
        name: "ping",
        aliases: &[],
        usage: "ping [-t] <adresa_nebo_ip>",
        desc: "Overi dostupnost serveru a zmeri odezvu (ms)",
        keywords: &["sit", "internet", "odezva", "latence", "test"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "8.8.8.8", desc: "Test pripojeni k Google DNS", keywords: &["google", "test"] },
            ArgSpec { value: "1.1.1.1", desc: "Test pripojeni ke Cloudflare DNS", keywords: &["cloudflare"] },
            ArgSpec { value: "-t", desc: "Prubezny ping az do Ctrl+C", keywords: &["prubezny"] },
        ],
    },
    CmdSpec {
        name: "git",
        aliases: &[],
        usage: "git <prikaz> [argumenty]",
        desc: "Sprava verzi kodu (status, commit, push, pull...)",
        keywords: &["repozitar", "kod", "verze", "commit", "push", "pull", "github"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "status", desc: "Zobrazi upravene a nesledovane soubory", keywords: &["stav", "zmeny"] },
            ArgSpec { value: "add .", desc: "Prida vsechny zmeny ke commitu", keywords: &["pridat", "vse"] },
            ArgSpec { value: "commit -m \"\"", desc: "Ulozi zmeny s popiskem commitu", keywords: &["ulozit", "zprava"] },
            ArgSpec { value: "push", desc: "Nahraje commity na server", keywords: &["nahrat", "odeslat"] },
            ArgSpec { value: "pull", desc: "Stahne nejnovejsi zmeny ze serveru", keywords: &["stahnout"] },
            ArgSpec { value: "log --oneline -n 10", desc: "Poslednich 10 commitu", keywords: &["historie", "log"] },
            ArgSpec { value: "diff", desc: "Ukaze konkretni zmeny v kodu", keywords: &["rozdil"] },
            ArgSpec { value: "branch", desc: "Vypise nebo vytvori vetve", keywords: &["vetev"] },
            ArgSpec { value: "checkout", desc: "Prepne vetev", keywords: &["prepnout"] },
            ArgSpec { value: "clone", desc: "Naklonuje repozitar z URL", keywords: &["stahnout"] },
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
            ArgSpec { value: "run", desc: "Prelozi a spusti Rust projekt", keywords: &["spustit"] },
            ArgSpec { value: "build --release", desc: "Optimalizovany release build", keywords: &["prelozit", "release"] },
            ArgSpec { value: "test", desc: "Spusti vsechny unit testy", keywords: &["testy"] },
            ArgSpec { value: "check", desc: "Rychla kontrola bez generovani .exe", keywords: &["kontrola"] },
            ArgSpec { value: "clippy", desc: "Linter a navrhy na zlepseni kodu", keywords: &["linter"] },
            ArgSpec { value: "fmt", desc: "Zformatuje zdrojovy kod", keywords: &["format"] },
            ArgSpec { value: "install --path .", desc: "Nainstaluje binarku do .cargo\\bin", keywords: &["instalovat"] },
        ],
    },
    CmdSpec {
        name: "python",
        aliases: &["py"],
        usage: "python [skript.py | -m modul]",
        desc: "Spusti Python skript nebo konzoli",
        keywords: &["skript", "py", "program", "kod"],
        admin_only: false,
        dirs_only: false,
        args: &[
            ArgSpec { value: "--version", desc: "Zobrazi verzi Pythonu", keywords: &["verze"] },
            ArgSpec { value: "-m pip install", desc: "Nainstaluje Python balicek", keywords: &["pip", "instalovat"] },
            ArgSpec { value: "-m venv .venv", desc: "Vytvori virtualni prostredi .venv", keywords: &["venv"] },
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
            ArgSpec { value: "install", desc: "Nainstaluje zavislosti z package.json", keywords: &["instalovat"] },
            ArgSpec { value: "run dev", desc: "Spusti vyvojovy server", keywords: &["server", "dev"] },
            ArgSpec { value: "run build", desc: "Sestavi produkcni build", keywords: &["build"] },
        ],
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
        keywords: &["pruzkumnik", "okno", "otevrit", "slozka"],
        admin_only: false,
        dirs_only: true,
        args: &[
            ArgSpec { value: ".", desc: "Otevre aktualni slozku v Pruzkumniku", keywords: &["aktualni", "tady"] },
        ],
    },
    CmdSpec {
        name: "rust-cmd",
        aliases: &[],
        usage: "rust-cmd",
        desc: "Spusti Rust CMD",
        keywords: &["cmd", "prepnout", "shell"],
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
        .or_else(|| lower.strip_suffix(".ps1"))
        .unwrap_or(&lower);
    CATALOG.iter().find(|spec| {
        spec.name.eq_ignore_ascii_case(stripped)
            || spec.aliases.iter().any(|a| a.eq_ignore_ascii_case(stripped))
    })
}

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
        return build_starter_suggestions(&seg_prefix, is_admin);
    }

    let (token_start_in_seg, current_token_raw, cmd_word, in_arg_pos) =
        analyze_segment(trimmed_seg);
    let prefix_before_token = format!("{}{}", seg_prefix, &trimmed_seg[..token_start_in_seg]);

    // PowerShell variable completion even in command position (`$env:...`, `$PWD`, etc.)
    if current_token_raw.starts_with('$') {
        return suggest_ps_vars(&prefix_before_token, current_token_raw);
    }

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

fn suggest_ps_vars(prefix_before_token: &str, raw_token: &str) -> SuggestionResult {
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
            hint: Some("Promenna prostredi: cteni `$env:VAR` nebo zapis `$env:VAR = 'hodnota'`".to_string()),
            items,
        };
    }

    let builtins: &[(&str, &str)] = &[
        ("$env:", "Pristup k promennym prostredi (napr. $env:PATH)"),
        ("$PWD", "Cesta k aktualnimu pracovnimu adresari"),
        ("$HOME", "Domovska slozka aktualniho uzivatele"),
        ("$LASTEXITCODE", "Navratovy kod posledniho prikazu (0 = OK)"),
        ("$?", "True pokud posledni prikaz uspel, jinak False"),
    ];
    for (idx, &(name, desc)) in builtins.iter().enumerate() {
        if name.to_ascii_lowercase().starts_with(&lower) {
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
        hint: Some("PowerShell promenne ($env:VAR, $PWD, $HOME, $LASTEXITCODE, $?)".to_string()),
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

fn build_starter_suggestions(seg_prefix: &str, is_admin: bool) -> SuggestionResult {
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
                desc: spec.desc.to_string(),
                usage: Some(spec.usage.to_string()),
                kind,
                score: 100 - idx as i32,
            });
        }
    }

    let hint = if is_admin {
        Some("Admin rezim: vyber prikaz nebo napis ceske slovo (opravit, sluzby, disk, proces)".to_string())
    } else {
        Some("Vyber prikaz nebo napis ceske slovo (najit, smazat, proces, sit, disk, barva)".to_string())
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
    let query = raw_token.trim_start_matches('"').trim_start_matches('\'');
    let lower_q = query.to_ascii_lowercase();
    let folded_q = fold_czech(query);
    let lower_full = full_before.to_ascii_lowercase();

    let mut items: Vec<SuggestionItem> = Vec::new();
    let mut seen_labels: HashSet<String> = HashSet::new();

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

    // 3) PATH executables prefix match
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
            "Neznamy prikaz \"{}\" - zkus 'help' nebo ceske slovo (sit, proces, disk, sluzby)",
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
    let trimmed_tok = raw_token.trim_start_matches('"').trim_start_matches('\'');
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

    // 2) Command-specific subcommands / flags / templates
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
    fn test_czech_keyword_suggests_ps_cmdlets() {
        let cache = Arc::new(RwLock::new(HashSet::new()));
        let res = compute_suggestions("proces", 6, &[], &cache, false, false);
        assert!(res.items.iter().any(|i| i.label == "Get-Process"));
    }

    #[test]
    fn test_ps_var_suggestions() {
        let cache = Arc::new(RwLock::new(HashSet::new()));
        let res = compute_suggestions("$env:P", 6, &[], &cache, false, false);
        assert!(res.items.iter().any(|i| i.label.eq_ignore_ascii_case("$env:PATH")));
    }

    #[test]
    fn test_admin_boosts_ps_admin_cmdlets() {
        let cache = Arc::new(RwLock::new(HashSet::new()));
        let res = compute_suggestions("sluzb", 5, &[], &cache, true, false);
        assert!(res.items.iter().any(|i| i.label == "Restart-Service" || i.label == "Get-Service"));
    }

    #[test]
    fn test_theme_includes_powershell() {
        let cache = Arc::new(RwLock::new(HashSet::new()));
        let res = compute_suggestions("theme ", 6, &[], &cache, false, false);
        assert!(res.items.iter().any(|i| i.label == "powershell"));
    }
}
