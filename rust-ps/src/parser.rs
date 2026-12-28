use std::env;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChainOp {
    Always,
    And,
    Or,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Redirect {
    Overwrite(String),
    Append(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCommand {
    pub program: String,
    pub args: Vec<String>,
    pub stdin_file: Option<String>,
    pub stdout: Option<Redirect>,
}

/// Detects `$env:NAME = value` assignment. Returns `(key, value)`.
pub fn parse_env_assignment(input: &str) -> Option<(String, String)> {
    let trimmed = input.trim();
    if trimmed.len() < 6 || !trimmed[..5].eq_ignore_ascii_case("$env:") {
        return None;
    }
    let rest = &trimmed[5..];
    let eq_pos = rest.find('=')?;
    let key = rest[..eq_pos].trim();
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    let raw_val = rest[eq_pos + 1..].trim();
    let val = if (raw_val.starts_with('"') && raw_val.ends_with('"') && raw_val.len() >= 2)
        || (raw_val.starts_with('\'') && raw_val.ends_with('\'') && raw_val.len() >= 2)
    {
        raw_val[1..raw_val.len() - 1].to_string()
    } else {
        raw_val.to_string()
    };
    Some((key.to_string(), val))
}

/// Returns true if the input uses full PowerShell expressions/syntax
/// that should be delegated directly to `powershell.exe -NoLogo -NoProfile`.
pub fn needs_real_powershell(input: &str) -> bool {
    let t = input.trim();
    if t.is_empty() {
        return false;
    }
    // `$env:VAR = ...` is handled natively
    if parse_env_assignment(t).is_some() {
        return false;
    }
    // Pure `$env:VAR` lookup is handled natively
    if t.len() > 5
        && t[..5].eq_ignore_ascii_case("$env:")
        && t[5..].chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return false;
    }
    // Script blocks, subexpressions, .NET static calls, PowerShell pipeline vars
    if t.contains("$(")
        || t.contains("$_")
        || t.contains("$PSItem")
        || t.contains("::")
        || (t.contains('{') && t.contains('}'))
    {
        return true;
    }
    // PowerShell variable assignment like `$x = 1`
    if t.starts_with('$') && t.contains('=') {
        return true;
    }
    // Running a .ps1 script directly
    let first_tok = t
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches('"')
        .trim_matches('\'');
    if first_tok.to_ascii_lowercase().ends_with(".ps1") {
        return true;
    }
    false
}

/// Returns true if a word looks like a PowerShell Verb-Noun cmdlet name.
pub fn looks_like_cmdlet(word: &str) -> bool {
    let Some((verb, noun)) = word.split_once('-') else {
        return false;
    };
    !verb.is_empty()
        && !noun.is_empty()
        && verb.chars().all(|c| c.is_ascii_alphabetic())
        && noun.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Expands PowerShell `$env:VAR`, `$LASTEXITCODE`, `$?`, `$PWD`, `$HOME`
/// and legacy `%VAR%` / `%ERRORLEVEL%` outside single quotes.
pub fn expand_vars(input: &str, last_exit_code: i32) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    let mut in_single = false;

    while i < chars.len() {
        let ch = chars[i];
        if ch == '\'' {
            in_single = !in_single;
            out.push(ch);
            i += 1;
            continue;
        }

        if !in_single && ch == '$' {
            // `$?`
            if i + 1 < chars.len() && chars[i + 1] == '?' {
                out.push_str(if last_exit_code == 0 { "True" } else { "False" });
                i += 2;
                continue;
            }

            // Read identifier (including `env:VAR`)
            let start = i + 1;
            let mut end = start;
            while end < chars.len()
                && (chars[end].is_ascii_alphanumeric() || chars[end] == '_' || chars[end] == ':')
            {
                end += 1;
            }
            if end > start {
                let ident: String = chars[start..end].iter().collect();
                if ident.len() > 4 && ident[..4].eq_ignore_ascii_case("env:") {
                    let var_name = &ident[4..];
                    if let Ok(val) = env::var(var_name) {
                        out.push_str(&val);
                    }
                    i = end;
                    continue;
                } else if ident.eq_ignore_ascii_case("LASTEXITCODE") {
                    out.push_str(&last_exit_code.to_string());
                    i = end;
                    continue;
                } else if ident.eq_ignore_ascii_case("PWD") {
                    if let Ok(p) = env::current_dir() {
                        out.push_str(&p.display().to_string());
                    }
                    i = end;
                    continue;
                } else if ident.eq_ignore_ascii_case("HOME") {
                    if let Ok(h) = env::var("USERPROFILE") {
                        out.push_str(&h);
                    }
                    i = end;
                    continue;
                }
            }
        }

        if !in_single && ch == '%' {
            if let Some(end_rel) = chars[i + 1..].iter().position(|&c| c == '%') {
                let end = i + 1 + end_rel;
                let name: String = chars[i + 1..end].iter().collect();
                if name.is_empty() {
                    out.push('%');
                    i = end + 1;
                    continue;
                }
                if name.eq_ignore_ascii_case("ERRORLEVEL") {
                    out.push_str(&last_exit_code.to_string());
                    i = end + 1;
                    continue;
                }
                if let Ok(val) = env::var(&name) {
                    out.push_str(&val);
                    i = end + 1;
                    continue;
                }
                out.push('%');
                out.push_str(&name);
                out.push('%');
                i = end + 1;
                continue;
            }
        }

        out.push(ch);
        i += 1;
    }

    out
}

pub fn split_chains(input: &str) -> Vec<(ChainOp, String)> {
    let mut result = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut pending_op = ChainOp::Always;
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        match ch {
            '"' | '\'' => {
                if quote == Some(ch) {
                    quote = None;
                } else if quote.is_none() {
                    quote = Some(ch);
                }
                current.push(ch);
                i += 1;
            }
            '&' if quote.is_none() && i + 1 < chars.len() && chars[i + 1] == '&' => {
                let s = current.trim().to_string();
                if !s.is_empty() {
                    result.push((pending_op, s));
                }
                current.clear();
                pending_op = ChainOp::And;
                i += 2;
            }
            '|' if quote.is_none() && i + 1 < chars.len() && chars[i + 1] == '|' => {
                let s = current.trim().to_string();
                if !s.is_empty() {
                    result.push((pending_op, s));
                }
                current.clear();
                pending_op = ChainOp::Or;
                i += 2;
            }
            ';' if quote.is_none() => {
                let s = current.trim().to_string();
                if !s.is_empty() {
                    result.push((pending_op, s));
                }
                current.clear();
                pending_op = ChainOp::Always;
                i += 1;
            }
            _ => {
                current.push(ch);
                i += 1;
            }
        }
    }

    let s = current.trim().to_string();
    if !s.is_empty() {
        result.push((pending_op, s));
    }

    result
}

pub fn split_pipeline(input: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;

    for ch in input.chars() {
        match ch {
            '"' | '\'' => {
                if quote == Some(ch) {
                    quote = None;
                } else if quote.is_none() {
                    quote = Some(ch);
                }
                current.push(ch);
            }
            '|' if quote.is_none() => {
                let s = current.trim().to_string();
                if !s.is_empty() {
                    parts.push(s);
                }
                current.clear();
            }
            _ => current.push(ch),
        }
    }

    let s = current.trim().to_string();
    if !s.is_empty() {
        parts.push(s);
    }
    parts
}

pub fn tokenize(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        match ch {
            '"' | '\'' => {
                if quote == Some(ch) {
                    quote = None;
                } else if quote.is_none() {
                    quote = Some(ch);
                } else {
                    current.push(ch);
                }
            }
            ' ' | '\t' if quote.is_none() => {
                if !current.is_empty() {
                    tokens.push(current.clone());
                    current.clear();
                }
            }
            '>' if quote.is_none() => {
                if !current.is_empty() {
                    tokens.push(current.clone());
                    current.clear();
                }
                if i + 1 < chars.len() && chars[i + 1] == '>' {
                    tokens.push(">>".to_string());
                    i += 1;
                } else {
                    tokens.push(">".to_string());
                }
            }
            '<' if quote.is_none() => {
                if !current.is_empty() {
                    tokens.push(current.clone());
                    current.clear();
                }
                tokens.push("<".to_string());
            }
            _ => current.push(ch),
        }
        i += 1;
    }

    if !current.is_empty() {
        tokens.push(current);
    }

    tokens
}

pub fn parse_command(segment: &str) -> Option<ParsedCommand> {
    let tokens = tokenize(segment);
    if tokens.is_empty() {
        return None;
    }

    let mut args = Vec::new();
    let mut stdin_file = None;
    let mut stdout = None;
    let mut i = 0;

    while i < tokens.len() {
        match tokens[i].as_str() {
            ">" => {
                if i + 1 >= tokens.len() {
                    eprintln!("Chyba syntaxe: chybi nazev souboru po '>'");
                    return None;
                }
                stdout = Some(Redirect::Overwrite(tokens[i + 1].clone()));
                i += 2;
            }
            ">>" => {
                if i + 1 >= tokens.len() {
                    eprintln!("Chyba syntaxe: chybi nazev souboru po '>>'");
                    return None;
                }
                stdout = Some(Redirect::Append(tokens[i + 1].clone()));
                i += 2;
            }
            "<" => {
                if i + 1 >= tokens.len() {
                    eprintln!("Chyba syntaxe: chybi nazev souboru po '<'");
                    return None;
                }
                stdin_file = Some(tokens[i + 1].clone());
                i += 2;
            }
            tok => {
                args.push(tok.to_string());
                i += 1;
            }
        }
    }

    if args.is_empty() {
        return None;
    }

    let program = args.remove(0);
    Some(ParsedCommand {
        program,
        args,
        stdin_file,
        stdout,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_env_assignment() {
        assert_eq!(
            parse_env_assignment("$env:FOO = \"bar baz\""),
            Some(("FOO".to_string(), "bar baz".to_string()))
        );
        assert_eq!(parse_env_assignment("$env:FOO"), None);
    }

    #[test]
    fn test_expand_ps_vars() {
        assert_eq!(expand_vars("ok=$? code=$LASTEXITCODE", 0), "ok=True code=0");
        assert_eq!(expand_vars("ok=$? code=$LASTEXITCODE", 1), "ok=False code=1");
        assert_eq!(expand_vars("'$LASTEXITCODE'", 5), "'$LASTEXITCODE'");
    }

    #[test]
    fn test_needs_real_powershell() {
        assert!(needs_real_powershell("Get-Process | Where-Object { $_.CPU -gt 1 }"));
        assert!(needs_real_powershell(".\\setup.ps1"));
        assert!(needs_real_powershell("[Math]::Sqrt(16)"));
        assert!(!needs_real_powershell("Get-ChildItem -Recurse"));
        assert!(!needs_real_powershell("$env:MY_VAR = 'hello'"));
    }

    #[test]
    fn test_looks_like_cmdlet() {
        assert!(looks_like_cmdlet("Get-NetAdapter"));
        assert!(looks_like_cmdlet("Invoke-WebRequest"));
        assert!(!looks_like_cmdlet("cargo"));
        assert!(!looks_like_cmdlet("rust-cmd.exe"));
    }
}
