use std::path::PathBuf;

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

/// Sanitizes an expanded path/filename fragment when it is already surrounded by `"..."` in the template.
fn sanitize_inside_quotes(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !matches!(c, '\r' | '\n' | '\0'))
        .collect();
    #[cfg(target_os = "windows")]
    {
        cleaned.replace('"', "\\\"").replace('%', "%%")
    }
    #[cfg(not(target_os = "windows"))]
    {
        cleaned
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('$', "\\$")
            .replace('`', "\\`")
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
            format!("'{}'", cleaned.replace('\'', "'\\''"))
        }
    } else {
        cleaned
    }
}

fn dir_with_trailing_sep(path: &std::path::Path) -> String {
    let mut s = path.to_string_lossy().into_owned();
    let sep = std::path::MAIN_SEPARATOR;
    if !s.ends_with('/') && !s.ends_with('\\') {
        s.push(sep);
    }
    s
}

fn dir_without_trailing_sep(path: &std::path::Path) -> String {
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

/// Expands `%P`, `%p`, `%T`, `%t`, `%N`, `%O`, `%E`, `%S`, and `%%` in command templates,
/// quoting or escaping shell metacharacters to prevent unintended command injection.
pub fn expand_command_macros(template: &str, ctx: &MacroContext) -> String {
    let mut out = String::with_capacity(template.len() + 32);
    let chars: Vec<char> = template.chars().collect();
    let mut i = 0;
    let mut in_double_quotes = false;

    let push_macro_value = |out: &mut String, val: &str, inside_quotes: bool| {
        if inside_quotes {
            out.push_str(&sanitize_inside_quotes(val));
        } else {
            out.push_str(&quote_shell_arg(val));
        }
    };

    while i < chars.len() {
        if chars[i] == '"' {
            in_double_quotes = !in_double_quotes;
            out.push('"');
            i += 1;
            continue;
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
                        in_double_quotes,
                    );
                    i += 2;
                    continue;
                }
                'p' => {
                    push_macro_value(
                        &mut out,
                        &dir_without_trailing_sep(&ctx.source_dir),
                        in_double_quotes,
                    );
                    i += 2;
                    continue;
                }
                'T' => {
                    push_macro_value(
                        &mut out,
                        &dir_with_trailing_sep(&ctx.target_dir),
                        in_double_quotes,
                    );
                    i += 2;
                    continue;
                }
                't' => {
                    push_macro_value(
                        &mut out,
                        &dir_without_trailing_sep(&ctx.target_dir),
                        in_double_quotes,
                    );
                    i += 2;
                    continue;
                }
                'N' => {
                    if let Some(name) = &ctx.focused_name {
                        push_macro_value(&mut out, name, in_double_quotes);
                    }
                    i += 2;
                    continue;
                }
                'O' => {
                    if let Some(name) = &ctx.focused_name {
                        let (stem, _) = split_name_ext(name);
                        push_macro_value(&mut out, stem, in_double_quotes);
                    }
                    i += 2;
                    continue;
                }
                'E' => {
                    if let Some(name) = &ctx.focused_name {
                        let (_, ext) = split_name_ext(name);
                        push_macro_value(&mut out, ext, in_double_quotes);
                    }
                    i += 2;
                    continue;
                }
                'S' => {
                    let names: Vec<String> = if !ctx.selected_names.is_empty() {
                        ctx.selected_names
                            .iter()
                            .map(|n| quote_shell_arg(n))
                            .collect()
                    } else if let Some(name) = &ctx.focused_name {
                        vec![quote_shell_arg(name)]
                    } else {
                        Vec::new()
                    };
                    out.push_str(&names.join(" "));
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
}
