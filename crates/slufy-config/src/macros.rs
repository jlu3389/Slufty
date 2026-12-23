use std::path::{Path, PathBuf};

/// Context values available for command-line macro expansion.
#[derive(Debug, Clone, Default)]
pub struct MacroContext {
    pub source_dir: PathBuf,
    pub target_dir: PathBuf,
    pub focused_name: Option<String>,
    pub selected_names: Vec<String>,
}

const SHELL_META_CHARS: &[char] = &[
    ' ', '\t', '"', '\'', '&', '|', ';', '(', ')', '<', '>', '^', '%', '$', '`', '!', '*', '?',
    '\r', '\n',
];

#[cfg(any(test, target_os = "windows"))]
fn sanitize_inside_double_quotes_windows(raw: &str) -> String {
    // In `cmd.exe /C`, `\"` does not reliably escape `"` for `cmd.exe`'s own quote parser
    // and `%%` still expands `%VAR%` environment variables outside batch scripts.
    // Strip control bytes, `"`, and `%` (plus illegal NTFS redirection chars `< > |`)
    // so an expanded value can never close surrounding double quotes or expand `%VAR%`.
    raw.chars()
        .filter(|c| !matches!(c, '\r' | '\n' | '\0' | '"' | '%' | '<' | '>' | '|'))
        .collect()
}

#[cfg(any(test, not(target_os = "windows")))]
fn sanitize_inside_double_quotes_posix(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !matches!(c, '\r' | '\n' | '\0'))
        .collect();
    cleaned
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('$', "\\$")
        .replace('`', "\\`")
}

#[cfg(any(test, target_os = "windows"))]
fn sanitize_inside_single_quotes_windows(raw: &str) -> String {
    // `cmd.exe /C` does not treat `'...'` as a literal quoting boundary, so all `cmd.exe`
    // metacharacters and `%` expansion triggers must be stripped when a template uses `'...'`.
    raw.chars()
        .filter(|c| {
            !matches!(
                c,
                '\r' | '\n' | '\0' | '"' | '\'' | '%' | '&' | '|' | '<' | '>' | '^'
            )
        })
        .collect()
}

#[cfg(any(test, not(target_os = "windows")))]
fn sanitize_inside_single_quotes_posix(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !matches!(c, '\r' | '\n' | '\0'))
        .collect();
    cleaned.replace('\'', "'\\''")
}

/// Sanitizes an expanded path/filename fragment when it is already surrounded by `"..."` in the template.
fn sanitize_inside_quotes(raw: &str) -> String {
    #[cfg(target_os = "windows")]
    {
        sanitize_inside_double_quotes_windows(raw)
    }
    #[cfg(not(target_os = "windows"))]
    {
        sanitize_inside_double_quotes_posix(raw)
    }
}

fn sanitize_inside_single_quotes(raw: &str) -> String {
    #[cfg(target_os = "windows")]
    {
        sanitize_inside_single_quotes_windows(raw)
    }
    #[cfg(not(target_os = "windows"))]
    {
        sanitize_inside_single_quotes_posix(raw)
    }
}

/// Quotes a shell token safely if it contains whitespace or shell metacharacters.
pub fn quote_shell_arg(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !matches!(c, '\r' | '\n' | '\0'))
        .collect();
    if cleaned.is_empty() {
        return "\"\"".to_string();
    }
    if cleaned.contains(SHELL_META_CHARS) {
        #[cfg(target_os = "windows")]
        {
            format!("\"{}\"", sanitize_inside_quotes(&cleaned))
        }
        #[cfg(not(target_os = "windows"))]
        {
            // POSIX single-quote escaping prevents $, `, \, and ! expansion entirely.
            format!("'{}'", sanitize_inside_single_quotes_posix(&cleaned))
        }
    } else {
        cleaned
    }
}

fn dir_with_trailing_sep(path: &Path) -> String {
    let mut s = path.to_string_lossy().into_owned();
    let sep = std::path::MAIN_SEPARATOR;
    if !s.ends_with('/') && !s.ends_with('\\') {
        s.push(sep);
    }
    s
}

fn dir_without_trailing_sep(path: &Path) -> String {
    let s = path.to_string_lossy().into_owned();
    if s.len() <= 3 && s.ends_with(":\\") {
        return s;
    }
    if s == "/" {
        return s;
    }
    s.trim_end_matches(['/', '\\']).to_string()
}

fn split_name_ext(name: &str) -> (&str, &str) {
    if let Some(dot) = name.rfind('.')
        && dot > 0
        && dot + 1 < name.len()
    {
        return (&name[..dot], &name[dot + 1..]);
    }
    (name, "")
}

fn selected_entries(ctx: &MacroContext) -> Vec<&str> {
    if !ctx.selected_names.is_empty() {
        ctx.selected_names.iter().map(String::as_str).collect()
    } else if let Some(name) = ctx.focused_name.as_deref() {
        vec![name]
    } else {
        Vec::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShellQuoteState {
    None,
    Double,
    Single,
}

/// Expands `%P`, `%p`, `%T`, `%t`, `%N`, `%O`, `%E`, `%S`, and `%%` in interactive shell
/// command-bar templates, tracking single quotes, double quotes, and `\` escapes so expanded
/// filenames cannot break out of surrounding quotes or inject shell commands.
pub fn expand_command_macros(template: &str, ctx: &MacroContext) -> String {
    let mut out = String::with_capacity(template.len() + 32);
    let chars: Vec<char> = template.chars().collect();
    let mut i = 0;
    let mut quote_state = ShellQuoteState::None;

    let push_macro_value = |out: &mut String, val: &str, state: ShellQuoteState| match state {
        ShellQuoteState::None => out.push_str(&quote_shell_arg(val)),
        ShellQuoteState::Double => out.push_str(&sanitize_inside_quotes(val)),
        ShellQuoteState::Single => out.push_str(&sanitize_inside_single_quotes(val)),
    };

    while i < chars.len() {
        match quote_state {
            ShellQuoteState::None => {
                if chars[i] == '\\'
                    && i + 1 < chars.len()
                    && matches!(chars[i + 1], '"' | '\'' | '\\')
                {
                    out.push(chars[i]);
                    out.push(chars[i + 1]);
                    i += 2;
                    continue;
                }
                if chars[i] == '"' {
                    quote_state = ShellQuoteState::Double;
                    out.push('"');
                    i += 1;
                    continue;
                }
                if chars[i] == '\'' {
                    quote_state = ShellQuoteState::Single;
                    out.push('\'');
                    i += 1;
                    continue;
                }
            }
            ShellQuoteState::Double => {
                if chars[i] == '\\' && i + 1 < chars.len() && matches!(chars[i + 1], '"' | '\\') {
                    out.push(chars[i]);
                    out.push(chars[i + 1]);
                    i += 2;
                    continue;
                }
                if chars[i] == '"' {
                    quote_state = ShellQuoteState::None;
                    out.push('"');
                    i += 1;
                    continue;
                }
            }
            ShellQuoteState::Single => {
                // In POSIX single quotes, backslashes are literal and only `'` ends the quote.
                if chars[i] == '\'' {
                    quote_state = ShellQuoteState::None;
                    out.push('\'');
                    i += 1;
                    continue;
                }
            }
        }

        if chars[i] == '%' && i + 1 < chars.len() {
            let next = chars[i + 1];
            match next {
                '%' => {
                    out.push('%');
                    i += 2;
                    continue;
                }
                'P' => {
                    push_macro_value(
                        &mut out,
                        &dir_with_trailing_sep(&ctx.source_dir),
                        quote_state,
                    );
                    i += 2;
                    continue;
                }
                'p' => {
                    push_macro_value(
                        &mut out,
                        &dir_without_trailing_sep(&ctx.source_dir),
                        quote_state,
                    );
                    i += 2;
                    continue;
                }
                'T' => {
                    push_macro_value(
                        &mut out,
                        &dir_with_trailing_sep(&ctx.target_dir),
                        quote_state,
                    );
                    i += 2;
                    continue;
                }
                't' => {
                    push_macro_value(
                        &mut out,
                        &dir_without_trailing_sep(&ctx.target_dir),
                        quote_state,
                    );
                    i += 2;
                    continue;
                }
                'N' => {
                    if let Some(name) = &ctx.focused_name {
                        let at_standalone_arg = !out.ends_with(['/', '\\']);
                        let safe_name = if at_standalone_arg && name.starts_with('-') {
                            format!("./{name}")
                        } else {
                            name.clone()
                        };
                        push_macro_value(&mut out, &safe_name, quote_state);
                    }
                    i += 2;
                    continue;
                }
                'O' => {
                    if let Some(name) = &ctx.focused_name {
                        let (stem, _) = split_name_ext(name);
                        push_macro_value(&mut out, stem, quote_state);
                    }
                    i += 2;
                    continue;
                }
                'E' => {
                    if let Some(name) = &ctx.focused_name {
                        let (_, ext) = split_name_ext(name);
                        push_macro_value(&mut out, ext, quote_state);
                    }
                    i += 2;
                    continue;
                }
                'S' => {
                    let entries = selected_entries(ctx);
                    let formatted: Vec<String> = entries
                        .into_iter()
                        .map(|n| {
                            let guarded = if n.starts_with('-') {
                                format!("./{n}")
                            } else {
                                n.to_string()
                            };
                            match quote_state {
                                ShellQuoteState::None => quote_shell_arg(&guarded),
                                ShellQuoteState::Double => sanitize_inside_quotes(&guarded),
                                ShellQuoteState::Single => sanitize_inside_single_quotes(&guarded),
                            }
                        })
                        .collect();
                    out.push_str(&formatted.join(" "));
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        out.push(chars[i]);
        i += 1;
    }

    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ArgSegment {
    Literal(String),
    Macro(char),
}

#[derive(Debug, Clone, Default)]
struct RawArgToken {
    segments: Vec<ArgSegment>,
    had_quotes: bool,
}

impl RawArgToken {
    fn push_char(&mut self, ch: char) {
        if let Some(ArgSegment::Literal(last)) = self.segments.last_mut() {
            last.push(ch);
        } else {
            self.segments.push(ArgSegment::Literal(ch.to_string()));
        }
    }
}

fn is_macro_letter(ch: char) -> bool {
    matches!(ch, 'P' | 'p' | 'T' | 't' | 'N' | 'O' | 'E' | 'S')
}

fn tokenize_raw_argv_template(template: &str) -> Vec<RawArgToken> {
    let chars: Vec<char> = template.chars().collect();
    let mut tokens = Vec::new();
    let mut cur = RawArgToken::default();
    let mut in_double = false;
    let mut in_single = false;
    let mut i = 0;

    while i < chars.len() {
        if in_single {
            if chars[i] == '\'' {
                in_single = false;
                i += 1;
                continue;
            }
        } else if in_double {
            if chars[i] == '\\' && i + 1 < chars.len() && chars[i + 1] == '"' {
                cur.push_char('"');
                i += 2;
                continue;
            }
            if chars[i] == '"' {
                in_double = false;
                i += 1;
                continue;
            }
        } else {
            if chars[i].is_whitespace() {
                if !cur.segments.is_empty() || cur.had_quotes {
                    tokens.push(std::mem::take(&mut cur));
                }
                i += 1;
                continue;
            }
            if chars[i] == '\\' && i + 1 < chars.len() && chars[i + 1] == '"' {
                cur.push_char('"');
                i += 2;
                continue;
            }
            if chars[i] == '"' {
                in_double = true;
                cur.had_quotes = true;
                i += 1;
                continue;
            }
            if chars[i] == '\'' {
                in_single = true;
                cur.had_quotes = true;
                i += 1;
                continue;
            }
        }

        if chars[i] == '%' && i + 1 < chars.len() {
            let next = chars[i + 1];
            if next == '%' {
                cur.push_char('%');
                i += 2;
                continue;
            }
            if is_macro_letter(next) {
                cur.segments.push(ArgSegment::Macro(next));
                i += 2;
                continue;
            }
        }

        cur.push_char(chars[i]);
        i += 1;
    }

    if !cur.segments.is_empty() || cur.had_quotes {
        tokens.push(cur);
    }
    tokens
}

fn clean_argv_fragment(s: &str) -> String {
    s.chars().filter(|&c| c != '\0').collect()
}

fn guard_leading_dash_entry(name: &str, active_dir: &Path) -> String {
    let cleaned = clean_argv_fragment(name);
    if cleaned.starts_with('-') {
        if !active_dir.as_os_str().is_empty() {
            let joined = active_dir.join(&cleaned).to_string_lossy().into_owned();
            if joined.starts_with('-') {
                format!("./{joined}")
            } else {
                joined
            }
        } else {
            format!("./{cleaned}")
        }
    } else {
        cleaned
    }
}

fn guard_leading_dash_path(val: String) -> String {
    if val.starts_with('-') {
        format!("./{val}")
    } else {
        val
    }
}

/// Tokenizes `template` into discrete `argv` elements (`[program, arg1, arg2, ...]`)
/// BEFORE expanding macros, completely avoiding shell quoting/splitting mismatches,
/// `%` mangling, and leading-`-` CLI option injection.
pub fn expand_command_argv(template: &str, ctx: &MacroContext) -> Vec<String> {
    let raw_tokens = tokenize_raw_argv_template(template);
    let mut argv = Vec::with_capacity(raw_tokens.len() + ctx.selected_names.len());

    for tok in raw_tokens {
        // Standalone unquoted `%S` expands each selected entry into its own discrete argument.
        if !tok.had_quotes && tok.segments.len() == 1 && tok.segments[0] == ArgSegment::Macro('S') {
            for entry in selected_entries(ctx) {
                if !entry.is_empty() {
                    argv.push(guard_leading_dash_entry(entry, &ctx.source_dir));
                }
            }
            continue;
        }

        let mut acc = String::new();
        let mut has_any_macro = false;

        for (idx, seg) in tok.segments.iter().enumerate() {
            match seg {
                ArgSegment::Literal(lit) => acc.push_str(&clean_argv_fragment(lit)),
                ArgSegment::Macro(m) => {
                    has_any_macro = true;
                    let at_start = idx == 0 && acc.is_empty();
                    match *m {
                        'P' => {
                            let v = clean_argv_fragment(&dir_with_trailing_sep(&ctx.source_dir));
                            acc.push_str(&if at_start {
                                guard_leading_dash_path(v)
                            } else {
                                v
                            });
                        }
                        'p' => {
                            let v = clean_argv_fragment(&dir_without_trailing_sep(&ctx.source_dir));
                            acc.push_str(&if at_start {
                                guard_leading_dash_path(v)
                            } else {
                                v
                            });
                        }
                        'T' => {
                            let v = clean_argv_fragment(&dir_with_trailing_sep(&ctx.target_dir));
                            acc.push_str(&if at_start {
                                guard_leading_dash_path(v)
                            } else {
                                v
                            });
                        }
                        't' => {
                            let v = clean_argv_fragment(&dir_without_trailing_sep(&ctx.target_dir));
                            acc.push_str(&if at_start {
                                guard_leading_dash_path(v)
                            } else {
                                v
                            });
                        }
                        'N' => {
                            if let Some(name) = &ctx.focused_name {
                                let v = if at_start {
                                    guard_leading_dash_entry(name, &ctx.source_dir)
                                } else {
                                    clean_argv_fragment(name)
                                };
                                acc.push_str(&v);
                            }
                        }
                        'O' => {
                            if let Some(name) = &ctx.focused_name {
                                let (stem, _) = split_name_ext(name);
                                let v = if at_start {
                                    guard_leading_dash_entry(stem, &ctx.source_dir)
                                } else {
                                    clean_argv_fragment(stem)
                                };
                                acc.push_str(&v);
                            }
                        }
                        'E' => {
                            if let Some(name) = &ctx.focused_name {
                                let (_, ext) = split_name_ext(name);
                                let v = clean_argv_fragment(ext);
                                acc.push_str(&if at_start {
                                    guard_leading_dash_path(v)
                                } else {
                                    v
                                });
                            }
                        }
                        'S' => {
                            let items: Vec<String> = selected_entries(ctx)
                                .into_iter()
                                .enumerate()
                                .map(|(item_idx, item)| {
                                    if at_start && item_idx == 0 {
                                        guard_leading_dash_entry(item, &ctx.source_dir)
                                    } else {
                                        clean_argv_fragment(item)
                                    }
                                })
                                .collect();
                            acc.push_str(&items.join(" "));
                        }
                        _ => {}
                    }
                }
            }
        }

        if !acc.is_empty() || (tok.had_quotes && !has_any_macro) {
            argv.push(acc);
        }
    }

    argv
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_tc_command_macros_accurately_and_neutralizes_metachars() {
        let ctx = MacroContext {
            source_dir: PathBuf::from("C:\\Work\\Src"),
            target_dir: PathBuf::from("C:\\Work\\Dst"),
            focused_name: Some("report final.md".to_string()),
            selected_names: vec!["a.txt".to_string(), "my notes.md".to_string()],
        };

        let expanded = expand_command_macros("diff \"%P%N\" \"%T%O.%E\" -- %S 100%%", &ctx);
        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(
            expanded,
            format!(
                "diff \"C:\\Work\\Src{sep}report final.md\" \"C:\\Work\\Dst{sep}report final.md\" -- a.txt {} 100%",
                quote_shell_arg("my notes.md")
            )
        );
        assert_eq!(
            expand_command_macros("%p -> %t", &ctx),
            "C:\\Work\\Src -> C:\\Work\\Dst"
        );

        // Filename containing shell command-chaining metacharacters must be safely quoted.
        let evil_ctx = MacroContext {
            source_dir: PathBuf::from("C:\\Work"),
            target_dir: PathBuf::from("C:\\Work"),
            focused_name: Some("a&calc.exe&.txt".to_string()),
            selected_names: Vec::new(),
        };
        let safe = expand_command_macros("echo %N", &evil_ctx);
        assert_ne!(safe, "echo a&calc.exe&.txt");
        assert!(safe.starts_with("echo \"") || safe.starts_with("echo '"));
    }

    #[test]
    fn shell_macro_expansion_tracks_quotes_escapes_and_blocks_env_breakout() {
        let ctx = MacroContext {
            source_dir: PathBuf::from("C:\\Work"),
            target_dir: PathBuf::from("C:\\Work"),
            focused_name: Some("evil%USERNAME%&calc.txt".to_string()),
            selected_names: vec![
                "first\"&calc.txt".to_string(),
                "second %PATH% file.txt".to_string(),
            ],
        };

        // `%S` inside `"..."` must NOT emit inner unescaped `"` that closes the outer quotes.
        let in_quotes = expand_command_macros("echo \"%S\"", &ctx);
        let inner = &in_quotes["echo \"".len()..in_quotes.len() - 1];
        #[cfg(target_os = "windows")]
        {
            assert!(
                !inner.contains('"'),
                "inner quote leaked on Windows: {in_quotes}"
            );
            assert!(
                !inner.contains('%'),
                "percent env var leaked on Windows: {in_quotes}"
            );
        }
        #[cfg(not(target_os = "windows"))]
        {
            assert!(
                !inner.contains(" \"") && !inner.contains("'"),
                "unescaped quote leaked on POSIX: {in_quotes}"
            );
        }

        // `'\"' %N` must recognize that `"` was inside single quotes, so `%N` is outside quotes!
        let tricky = expand_command_macros("echo '\\\"' %N", &ctx);
        assert_ne!(tricky, "echo '\\\"' evil%USERNAME%&calc.txt");
        assert!(
            tricky.contains("\"evil") || tricky.contains("'evil"),
            "expected %N after '\"' to remain outside double quotes: {tricky}"
        );

        // Windows and POSIX sanitizer unit assertions (tested deterministically on all platforms).
        assert_eq!(
            sanitize_inside_double_quotes_windows("a\"&%USERNAME%|b\r\nc"),
            "a&USERNAMEbc"
        );
        assert_eq!(
            sanitize_inside_single_quotes_windows("a'&calc|<b>^%PATH%"),
            "acalcbPATH"
        );
        assert_eq!(
            sanitize_inside_double_quotes_posix("a\"$(id)`uname`\\b\nc"),
            "a\\\"\\$(id)\\`uname\\`\\\\bc"
        );
        assert_eq!(
            sanitize_inside_single_quotes_posix("o'reilly\n$(id)"),
            "o'\\''reilly$(id)"
        );
    }

    #[test]
    fn expand_command_argv_preserves_discrete_tokens_and_blocks_option_injection() {
        let evil_dir = PathBuf::from("C:\\Work\\dir; calc.exe; $(whoami) 100%");
        let ctx = MacroContext {
            source_dir: evil_dir.clone(),
            target_dir: PathBuf::from("-target-dash"),
            focused_name: Some("--remote-debugging-port=9222".to_string()),
            selected_names: vec![
                "report 100%.pdf".to_string(),
                "-rf".to_string(),
                "semi;colon $(id) \"quoted\".txt".to_string(),
            ],
        };

        // Built-in pwsh preset with `-WorkingDirectory %P` keeps all `;`, `$(...)`, `%`, spaces in one argv slot.
        let pwsh_argv = expand_command_argv("pwsh -NoExit -WorkingDirectory %P", &ctx);
        assert_eq!(pwsh_argv.len(), 4);
        assert_eq!(pwsh_argv[0], "pwsh");
        assert_eq!(pwsh_argv[1], "-NoExit");
        assert_eq!(pwsh_argv[2], "-WorkingDirectory");
        assert_eq!(pwsh_argv[3], dir_with_trailing_sep(&evil_dir));
        assert!(pwsh_argv[3].contains("100%"));
        assert!(!pwsh_argv[3].contains("100%%"));

        // Standalone `%S` expands to discrete arguments and neutralizes leading `-` filenames.
        let tool_argv = expand_command_argv(
            r#""C:\Program Files\App\tool.exe" --flag 'literal single' "esc \"quote\"" %N %T %S 100%%"#,
            &ctx,
        );
        assert_eq!(tool_argv[0], r"C:\Program Files\App\tool.exe");
        assert_eq!(tool_argv[1], "--flag");
        assert_eq!(tool_argv[2], "literal single");
        assert_eq!(tool_argv[3], r#"esc "quote""#);
        assert!(
            !tool_argv[4].starts_with('-'),
            "%N leading dash must be resolved against source_dir: {}",
            tool_argv[4]
        );
        assert!(tool_argv[4].ends_with("--remote-debugging-port=9222"));
        assert!(
            tool_argv[5].starts_with("./-target-dash"),
            "%T leading dash must be dot-prefixed: {}",
            tool_argv[5]
        );
        assert_eq!(tool_argv[6], "report 100%.pdf");
        assert!(
            !tool_argv[7].starts_with('-'),
            "%S leading dash item must be resolved: {}",
            tool_argv[7]
        );
        assert!(tool_argv[7].ends_with("-rf"));
        assert_eq!(tool_argv[8], "semi;colon $(id) \"quoted\".txt");
        assert_eq!(tool_argv[9], "100%");
    }
}
