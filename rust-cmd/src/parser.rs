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

pub fn expand_env_vars(input: &str, last_exit_code: i32) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        if chars[i] == '%' {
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
        out.push(chars[i]);
        i += 1;
    }

    out
}

pub fn split_chains(input: &str) -> Vec<(ChainOp, String)> {
    let mut result = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut pending_op = ChainOp::Always;
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                current.push(ch);
                i += 1;
            }
            '&' if !in_quotes && i + 1 < chars.len() && chars[i + 1] == '&' => {
                let s = current.trim().to_string();
                if !s.is_empty() {
                    result.push((pending_op, s));
                }
                current.clear();
                pending_op = ChainOp::And;
                i += 2;
            }
            '|' if !in_quotes && i + 1 < chars.len() && chars[i + 1] == '|' => {
                let s = current.trim().to_string();
                if !s.is_empty() {
                    result.push((pending_op, s));
                }
                current.clear();
                pending_op = ChainOp::Or;
                i += 2;
            }
            ';' if !in_quotes => {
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
    let mut in_quotes = false;

    for ch in input.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                current.push(ch);
            }
            '|' if !in_quotes => {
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
    let mut in_quotes = false;
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        match ch {
            '"' => {
                in_quotes = !in_quotes;
            }
            ' ' | '\t' if !in_quotes => {
                if !current.is_empty() {
                    tokens.push(current.clone());
                    current.clear();
                }
            }
            '>' if !in_quotes => {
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
            '<' if !in_quotes => {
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
    fn test_split_chains_and_or_semicolon() {
        let res = split_chains("echo a && echo b || echo c; echo \"x && y\"");
        assert_eq!(
            res,
            vec![
                (ChainOp::Always, "echo a".to_string()),
                (ChainOp::And, "echo b".to_string()),
                (ChainOp::Or, "echo c".to_string()),
                (ChainOp::Always, "echo \"x && y\"".to_string()),
            ]
        );
    }

    #[test]
    fn test_split_chains_preserves_single_pipe() {
        let res = split_chains("dir | grep foo && echo done");
        assert_eq!(
            res,
            vec![
                (ChainOp::Always, "dir | grep foo".to_string()),
                (ChainOp::And, "echo done".to_string()),
            ]
        );
    }

    #[test]
    fn test_split_pipeline_respects_quotes() {
        let res = split_pipeline("echo \"a|b\" | grep a");
        assert_eq!(res, vec!["echo \"a|b\"", "grep a"]);
    }

    #[test]
    fn test_parse_command_redirections_and_quotes() {
        let cmd = parse_command("type \"my file.txt\" < in.txt >> out.txt").unwrap();
        assert_eq!(cmd.program, "type");
        assert_eq!(cmd.args, vec!["my file.txt"]);
        assert_eq!(cmd.stdin_file.as_deref(), Some("in.txt"));
        assert_eq!(cmd.stdout, Some(Redirect::Append("out.txt".to_string())));
    }

    #[test]
    fn test_expand_env_vars_errorlevel() {
        assert_eq!(expand_env_vars("code=%ERRORLEVEL%", 42), "code=42");
        assert_eq!(expand_env_vars("100% done", 0), "100% done");
        assert_eq!(expand_env_vars("%%", 0), "%");
    }
}
