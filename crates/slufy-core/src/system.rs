use std::{
    env,
    ffi::OsStr,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result, bail};

/// Strips Windows verbatim (`\\?\`) device prefixes produced by `fs::canonicalize`
/// so paths remain human-readable and compatible with Explorer / external tools.
pub fn normalize_display_path(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(unc_tail) = raw.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{unc_tail}"));
    }
    if let Some(drive_tail) = raw.strip_prefix(r"\\?\") {
        return PathBuf::from(drive_tail);
    }
    path.to_path_buf()
}

fn windows_system_root() -> PathBuf {
    for key in ["SystemRoot", "SYSTEMROOT", "WINDIR", "windir"] {
        if let Some(val) = env::var_os(key) {
            let p = PathBuf::from(val);
            if !p.as_os_str().is_empty() && (p.is_absolute() || p.to_string_lossy().contains(":\\"))
            {
                return p;
            }
        }
    }
    PathBuf::from(r"C:\Windows")
}

/// Resolves an executable relative to `%SystemRoot%\System32` (e.g. `"cmd.exe"`,
/// `"notepad.exe"`, `"tar.exe"`, `r"WindowsPowerShell\v1.0\powershell.exe"`),
/// avoiding CWD and browsed-directory binary planting on Windows.
pub fn resolve_windows_system_exe(exe_rel_to_sys32: &str) -> PathBuf {
    let rel = exe_rel_to_sys32.trim_start_matches(['/', '\\']);
    windows_system_root().join("System32").join(rel)
}

/// Resolves Windows Explorer strictly under `%SystemRoot%\explorer.exe`.
pub fn resolve_windows_explorer_exe() -> PathBuf {
    windows_system_root().join("explorer.exe")
}

fn is_executable_candidate(path: &Path, is_windows_semantics: bool) -> bool {
    if is_windows_semantics {
        // Support both regular executables and Windows 10/11 App Execution Aliases
        // (`WindowsApps\wt.exe` reparse points where `fs::metadata` may report error 1920).
        if path.is_file() {
            return true;
        }
        std::fs::symlink_metadata(path).is_ok_and(|m| !m.is_dir())
    } else {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::metadata(path)
                .is_ok_and(|m| m.is_file() && (m.permissions().mode() & 0o111) != 0)
        }
        #[cfg(not(unix))]
        {
            path.is_file()
        }
    }
}

fn parse_windows_pathext(pathext_os: Option<&OsStr>) -> Vec<String> {
    let raw = pathext_os
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| ".COM;.EXE;.BAT;.CMD".to_string());
    let mut exts: Vec<String> = raw
        .split(';')
        .map(str::trim)
        .filter(|e| e.starts_with('.') && e.len() > 1)
        .map(|e| e.to_ascii_lowercase())
        .collect();
    for fallback in [".exe", ".cmd", ".bat", ".com"] {
        if !exts.iter().any(|e| e.eq_ignore_ascii_case(fallback)) {
            exts.push(fallback.to_string());
        }
    }
    exts
}

fn paths_refer_to_same_dir(a: &Path, b: &Path, is_windows_semantics: bool) -> bool {
    if a == b {
        return true;
    }
    if is_windows_semantics {
        let sa = normalize_display_path(a)
            .to_string_lossy()
            .trim_end_matches(['/', '\\'])
            .to_ascii_lowercase();
        let sb = normalize_display_path(b)
            .to_string_lossy()
            .trim_end_matches(['/', '\\'])
            .to_ascii_lowercase();
        if sa == sb {
            return true;
        }
    }
    if let (Ok(ca), Ok(cb)) = (std::fs::canonicalize(a), std::fs::canonicalize(b))
        && ca == cb
    {
        return true;
    }
    false
}

fn resolve_program_with_env(
    program: &str,
    path_os: Option<&OsStr>,
    pathext_os: Option<&OsStr>,
    cwd: Option<&Path>,
    is_windows_semantics: bool,
) -> Option<PathBuf> {
    let trimmed = program.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return None;
    }

    let exts = if is_windows_semantics {
        parse_windows_pathext(pathext_os)
    } else {
        Vec::new()
    };

    // If `program` specifies any path separator or drive prefix, strictly require an absolute path
    // so relative CWD paths (`./evil`, `.\evil.exe`, `sub\evil.exe`, `C:evil.exe`) are rejected.
    if trimmed.contains(['/', '\\']) || (is_windows_semantics && trimmed.contains(':')) {
        let p = Path::new(trimmed);
        if !p.is_absolute() {
            return None;
        }
        if let Some(c) = cwd
            && let Some(parent) = p.parent()
            && paths_refer_to_same_dir(parent, c, is_windows_semantics)
        {
            // Explicit absolute paths chosen by the user/system (e.g. `%SystemRoot%\System32\cmd.exe`)
            // are permitted even if CWD happens to be System32; keep `p` check below.
            let _ = parent;
        }
        if is_windows_semantics {
            let lower = trimmed.to_ascii_lowercase();
            let has_known_ext = exts.iter().any(|ext| lower.ends_with(ext));
            if has_known_ext && is_executable_candidate(p, true) {
                return Some(p.to_path_buf());
            }
            for ext in &exts {
                let with_ext = PathBuf::from(format!("{trimmed}{ext}"));
                if is_executable_candidate(&with_ext, true) {
                    return Some(with_ext);
                }
            }
            if p.extension().is_some() && is_executable_candidate(p, true) {
                return Some(p.to_path_buf());
            }
            return None;
        }
        return is_executable_candidate(p, false).then(|| p.to_path_buf());
    }

    let path_val = path_os?;
    let lower_prog = trimmed.to_ascii_lowercase();
    let has_known_win_ext =
        is_windows_semantics && exts.iter().any(|ext| lower_prog.ends_with(ext));

    for dir in env::split_paths(path_val) {
        // Explicitly skip empty segments, `.`, any relative PATH segment, and CWD!
        if dir.as_os_str().is_empty() || dir == Path::new(".") || !dir.is_absolute() {
            continue;
        }
        if let Some(current) = cwd
            && paths_refer_to_same_dir(&dir, current, is_windows_semantics)
        {
            continue;
        }

        if is_windows_semantics {
            if has_known_win_ext {
                let direct = dir.join(trimmed);
                if is_executable_candidate(&direct, true) {
                    return Some(direct);
                }
            }
            for ext in &exts {
                let candidate = dir.join(format!("{trimmed}{ext}"));
                if is_executable_candidate(&candidate, true) {
                    return Some(candidate);
                }
            }
            if !has_known_win_ext
                && Path::new(trimmed).extension().is_some()
                && let direct = dir.join(trimmed)
                && is_executable_candidate(&direct, true)
            {
                return Some(direct);
            }
        } else {
            let candidate = dir.join(trimmed);
            if is_executable_candidate(&candidate, false) {
                return Some(candidate);
            }
        }
    }

    None
}

/// Resolves an executable program path without ever searching the current working directory (CWD).
///
/// - Rejects relative paths containing separators (e.g. `./tool`, `.\tool.exe`).
/// - Accepts existing absolute executable paths.
/// - Searches `PATH` while explicitly skipping empty segments, `.`, relative segments, and `current_dir()`.
pub fn resolve_program_no_cwd(program: &str) -> Option<PathBuf> {
    let path_os = env::var_os("PATH");
    let pathext_os = env::var_os("PATHEXT");
    let cwd = env::current_dir().ok();
    resolve_program_with_env(
        program,
        path_os.as_deref(),
        pathext_os.as_deref(),
        cwd.as_deref(),
        cfg!(windows),
    )
}

fn canonical_safe_target_path(path: &Path) -> Result<PathBuf> {
    let clean = normalize_display_path(path);
    if !clean.exists() {
        bail!("目标文件或目录不存在: {}", clean.display());
    }
    let abs = match std::fs::canonicalize(&clean) {
        Ok(canon) => normalize_display_path(&canon),
        Err(_) if clean.is_absolute() => clean,
        Err(_) => env::current_dir()
            .context("无法读取当前工作目录以规范化路径")?
            .join(&clean),
    };
    if abs.to_string_lossy().starts_with('-') {
        Ok(PathBuf::from(format!(
            ".{}{}",
            std::path::MAIN_SEPARATOR,
            abs.display()
        )))
    } else {
        Ok(abs)
    }
}

/// Opens a file or directory using the operating system's default associated application.
pub fn open_with_default_app(path: &Path) -> Result<()> {
    let clean = canonical_safe_target_path(path)?;

    #[cfg(windows)]
    {
        let working_dir = clean.parent().unwrap_or(&clean);
        shell_execute_open(&clean, None, Some(working_dir))
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("/usr/bin/open")
            .arg(&clean)
            .spawn()
            .with_context(|| format!("调用系统默认程序打开失败: {}", clean.display()))?;
        Ok(())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let xdg = resolve_program_no_cwd("xdg-open")
            .ok_or_else(|| anyhow::anyhow!("未在安全 PATH 中找到 xdg-open"))?;
        Command::new(xdg)
            .arg(&clean)
            .spawn()
            .with_context(|| format!("调用 xdg-open 打开失败: {}", clean.display()))?;
        Ok(())
    }
}

/// Splits a command string such as `code --wait` or `"C:\Program Files\App\ed.exe" -n`
/// into executable token + arguments without invoking a shell, respecting `'...'`, `"..."`, and `\"`.
pub fn split_command_tokens(raw: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut had_quotes = false;
    let mut quote: Option<char> = None;
    let mut chars = raw.chars().peekable();

    while let Some(ch) = chars.next() {
        match quote {
            Some('"') => {
                if ch == '\\' && chars.peek() == Some(&'"') {
                    current.push('"');
                    let _ = chars.next();
                } else if ch == '"' {
                    quote = None;
                } else {
                    current.push(ch);
                }
            }
            Some('\'') => {
                if ch == '\'' {
                    quote = None;
                } else {
                    current.push(ch);
                }
            }
            Some(_) => current.push(ch),
            None => {
                if ch == '\\' && chars.peek() == Some(&'"') {
                    current.push('"');
                    let _ = chars.next();
                } else if ch == '"' || ch == '\'' {
                    quote = Some(ch);
                    had_quotes = true;
                } else if ch.is_whitespace() {
                    if !current.is_empty() || had_quotes {
                        tokens.push(std::mem::take(&mut current));
                        had_quotes = false;
                    }
                } else {
                    current.push(ch);
                }
            }
        }
    }
    if !current.is_empty() || had_quotes {
        tokens.push(current);
    }
    tokens
}

/// Opens a file using an explicit configured editor command (from Settings/`config.toml`)
/// when present, otherwise falling back to `SLUFY_EDITOR`/`VISUAL`/`EDITOR` and OS default.
pub fn open_with_configured_editor(path: &Path, configured_cmd: Option<&str>) -> Result<()> {
    let clean = canonical_safe_target_path(path)?;
    if clean.is_dir() {
        bail!("不能使用文本编辑器直接打开目录: {}", clean.display());
    }
    if let Some(cmd) = configured_cmd.map(str::trim).filter(|s| !s.is_empty()) {
        let tokens = split_command_tokens(cmd);
        if let Some((program, extra_args)) = tokens.split_first() {
            let resolved = resolve_program_no_cwd(program).ok_or_else(|| {
                anyhow::anyhow!("未在安全 PATH 中找到已配置的外部编辑器 `{program}`")
            })?;
            let working_dir = clean.parent().unwrap_or(&clean);
            Command::new(&resolved)
                .args(extra_args)
                .arg(&clean)
                .current_dir(working_dir)
                .spawn()
                .with_context(|| format!("启动已配置的外部编辑器 `{}` 失败", resolved.display()))?;
            return Ok(());
        }
    }
    open_with_text_editor(&clean)
}

/// Opens a file in the configured external text editor (`SLUFY_EDITOR`, `VISUAL`, `EDITOR`),
/// falling back to the platform default text editor (`%SystemRoot%\System32\notepad.exe` on Windows,
/// `/usr/bin/open -t` on macOS).
pub fn open_with_text_editor(path: &Path) -> Result<()> {
    let clean = canonical_safe_target_path(path)?;
    if clean.is_dir() {
        bail!("不能使用文本编辑器直接打开目录: {}", clean.display());
    }

    let working_dir = clean.parent().unwrap_or(&clean);

    for var in ["SLUFY_EDITOR", "VISUAL", "EDITOR"] {
        if let Ok(editor) = env::var(var) {
            let tokens = split_command_tokens(editor.trim());
            if let Some((program, extra_args)) = tokens.split_first()
                && let Some(resolved) = resolve_program_no_cwd(program)
            {
                Command::new(&resolved)
                    .args(extra_args)
                    .arg(&clean)
                    .current_dir(working_dir)
                    .spawn()
                    .with_context(|| format!("启动外部编辑器 `{}` 失败", resolved.display()))?;
                return Ok(());
            }
        }
    }

    #[cfg(windows)]
    {
        let notepad = resolve_windows_system_exe("notepad.exe");
        match Command::new(&notepad)
            .arg(&clean)
            .current_dir(working_dir)
            .spawn()
        {
            Ok(_) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                let fallback = windows_system_root().join("notepad.exe");
                if fallback.is_file() {
                    Command::new(&fallback)
                        .arg(&clean)
                        .current_dir(working_dir)
                        .spawn()
                        .with_context(|| {
                            format!("启动 Windows 记事本打开失败: {}", clean.display())
                        })?;
                    Ok(())
                } else {
                    shell_execute_open(&notepad, Some(&clean), Some(working_dir))
                }
            }
            Err(err) => Err(err)
                .with_context(|| format!("启动 Windows 记事本打开失败: {}", clean.display())),
        }
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("/usr/bin/open")
            .arg("-t")
            .arg(&clean)
            .spawn()
            .with_context(|| format!("启动默认文本编辑器失败: {}", clean.display()))?;
        Ok(())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let xdg = resolve_program_no_cwd("xdg-open")
            .ok_or_else(|| anyhow::anyhow!("未在安全 PATH 中找到 xdg-open"))?;
        Command::new(xdg)
            .arg(&clean)
            .spawn()
            .with_context(|| format!("启动默认文本编辑器失败: {}", clean.display()))?;
        Ok(())
    }
}

/// Reveals and highlights the target file or directory in the native system file manager.
pub fn reveal_in_file_manager(path: &Path) -> Result<()> {
    let clean = canonical_safe_target_path(path)?;

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let explorer = resolve_windows_explorer_exe();
        // Windows Explorer requires `/select,"<path>"` without outer quotes around `/select`.
        let raw_select = format!("/select,\"{}\"", clean.display());
        Command::new(&explorer)
            .raw_arg(raw_select)
            .spawn()
            .with_context(|| format!("无法在资源管理器中定位: {}", clean.display()))?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("/usr/bin/open")
            .arg("-R")
            .arg(&clean)
            .spawn()
            .with_context(|| format!("无法在 Finder 中定位: {}", clean.display()))?;
        Ok(())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let dir = if clean.is_dir() {
            clean.as_path()
        } else {
            clean.parent().unwrap_or(clean.as_path())
        };
        let xdg = resolve_program_no_cwd("xdg-open")
            .ok_or_else(|| anyhow::anyhow!("未在安全 PATH 中找到 xdg-open"))?;
        Command::new(xdg)
            .arg(dir)
            .spawn()
            .with_context(|| format!("无法打开所在目录: {}", dir.display()))?;
        Ok(())
    }
}

/// Opens a system terminal window rooted at `dir`.
pub fn open_terminal_at(dir: &Path) -> Result<()> {
    let clean = canonical_safe_target_path(dir)?;
    if !clean.is_dir() {
        bail!("终端工作目录无效或不存在: {}", clean.display());
    }

    #[cfg(windows)]
    {
        if let Some(wt_exe) = resolve_program_no_cwd("wt.exe") {
            match Command::new(&wt_exe).arg("-d").arg(&clean).spawn() {
                Ok(_) => return Ok(()),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => {
                    return Err(err).with_context(|| format!("启动终端失败: {}", clean.display()));
                }
            }
        }
        let ps_exe = resolve_windows_system_exe(r"WindowsPowerShell\v1.0\powershell.exe");
        shell_execute_open(&ps_exe, Some(Path::new("-NoExit")), Some(&clean))
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("/usr/bin/open")
            .arg("-a")
            .arg("Terminal")
            .arg(&clean)
            .spawn()
            .with_context(|| format!("启动 Terminal.app 失败: {}", clean.display()))?;
        Ok(())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        const CANDIDATES: &[&str] = &[
            "x-terminal-emulator",
            "gnome-terminal",
            "konsole",
            "xfce4-terminal",
            "alacritty",
            "kitty",
            "xterm",
        ];
        for bin in CANDIDATES {
            let Some(resolved) = resolve_program_no_cwd(bin) else {
                continue;
            };
            match Command::new(&resolved).current_dir(&clean).spawn() {
                Ok(_) => return Ok(()),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
                Err(err) => {
                    return Err(err)
                        .with_context(|| format!("启动终端 `{bin}` 失败: {}", clean.display()));
                }
            }
        }
        bail!("未找到可用的系统终端程序（已尝试常见桌面终端模拟器）")
    }
}

#[cfg(windows)]
fn shell_execute_open(
    file: &Path,
    params: Option<&Path>,
    working_dir: Option<&Path>,
) -> Result<()> {
    use std::{os::windows::ffi::OsStrExt, ptr};

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            hwnd: *mut core::ffi::c_void,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
    }

    const SW_SHOWNORMAL: i32 = 1;

    fn to_wide_null(s: &OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    let verb_w = to_wide_null(OsStr::new("open"));
    let file_w = to_wide_null(file.as_os_str());
    let params_w = params.map(|p| {
        let s = p.to_string_lossy();
        if s.contains(' ') && !s.starts_with('"') {
            to_wide_null(OsStr::new(&format!("\"{s}\"")))
        } else {
            to_wide_null(p.as_os_str())
        }
    });
    let dir_w = working_dir.map(|d| to_wide_null(d.as_os_str()));

    // SAFETY: All wide string buffers remain alive across the synchronous Win32 call
    // and are NUL-terminated UTF-16 slices.
    let code = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            verb_w.as_ptr(),
            file_w.as_ptr(),
            params_w.as_ref().map_or(ptr::null(), |v| v.as_ptr()),
            dir_w.as_ref().map_or(ptr::null(), |v| v.as_ptr()),
            SW_SHOWNORMAL,
        )
    };
    if code <= 32 {
        bail!("系统 Shell 打开失败（错误码 {code}）: {}", file.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_windows_verbatim_unc_prefixes_cleanly() {
        assert_eq!(
            normalize_display_path(Path::new(r"\\?\C:\Workspace\Slufy\Cargo.toml")),
            PathBuf::from(r"C:\Workspace\Slufy\Cargo.toml")
        );
        assert_eq!(
            normalize_display_path(Path::new(r"\\?\UNC\nas\share\archive.7z")),
            PathBuf::from(r"\\nas\share\archive.7z")
        );
        assert_eq!(
            normalize_display_path(Path::new(r"C:\Workspace\Slufy")),
            PathBuf::from(r"C:\Workspace\Slufy")
        );
    }

    #[test]
    fn splits_quoted_editor_command_lines_without_shell() {
        assert_eq!(
            split_command_tokens(r#""C:\Program Files\VS Code\Code.exe" --reuse-window --wait"#),
            vec![
                r"C:\Program Files\VS Code\Code.exe",
                "--reuse-window",
                "--wait"
            ]
        );
        assert_eq!(
            split_command_tokens(r#"editor 'arg one' "arg \"two\"""#),
            vec!["editor", "arg one", r#"arg "two""#]
        );
        assert_eq!(split_command_tokens("code -r"), vec!["code", "-r"]);
        assert!(split_command_tokens("   ").is_empty());
    }

    #[test]
    fn rejects_missing_paths_before_spawning_os_commands() {
        let missing = Path::new("__slufy_nonexistent_test_target_99481__.txt");
        assert!(open_with_default_app(missing).is_err());
        assert!(open_with_text_editor(missing).is_err());
        assert!(reveal_in_file_manager(missing).is_err());
        assert!(open_terminal_at(missing).is_err());

        let cwd = std::env::current_dir().unwrap();
        assert!(open_with_text_editor(&cwd).is_err());
    }

    #[test]
    fn resolve_program_no_cwd_ignores_cwd_dot_and_relative_path_entries() {
        let base = std::env::temp_dir().join(format!("slufy_no_cwd_test_{}", std::process::id()));
        let fake_cwd = base.join("untrusted_cwd");
        let safe_bin = base.join("trusted_bin");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&fake_cwd).unwrap();
        std::fs::create_dir_all(&safe_bin).unwrap();

        // Plant a decoy executable in `fake_cwd` AND a legitimate executable in `safe_bin`.
        let planted_cwd_exe = fake_cwd.join("mytool.exe");
        let trusted_exe = safe_bin.join("mytool.exe");
        let cwd_only_exe = fake_cwd.join("cwdonly.exe");
        std::fs::write(&planted_cwd_exe, b"planted").unwrap();
        std::fs::write(&trusted_exe, b"trusted").unwrap();
        std::fs::write(&cwd_only_exe, b"planted_only").unwrap();

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            for p in [&planted_cwd_exe, &trusted_exe, &cwd_only_exe] {
                std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
        }

        // Poison PATH with empty segment, `.`, relative `sub`, and `fake_cwd` BEFORE `safe_bin`!
        let poisoned_path = env::join_paths([
            Path::new(""),
            Path::new("."),
            Path::new("relative_bin"),
            fake_cwd.as_path(),
            safe_bin.as_path(),
        ])
        .unwrap();

        // `mytool` MUST resolve to `safe_bin/mytool.exe`, completely skipping `fake_cwd/mytool.exe`!
        let resolved = resolve_program_with_env(
            "mytool",
            Some(&poisoned_path),
            Some(OsStr::new(".EXE;.CMD;.BAT;.COM")),
            Some(&fake_cwd),
            true,
        );
        assert_eq!(resolved.as_deref(), Some(trusted_exe.as_path()));

        // A binary existing ONLY in CWD must return `None`.
        let rejected_cwd_only = resolve_program_with_env(
            "cwdonly",
            Some(&poisoned_path),
            Some(OsStr::new(".EXE;.CMD")),
            Some(&fake_cwd),
            true,
        );
        assert_eq!(rejected_cwd_only, None);

        // Relative paths with separators (`./mytool.exe`, `.\mytool.exe`) must always be rejected.
        assert_eq!(resolve_program_no_cwd("./mytool.exe"), None);
        assert_eq!(resolve_program_no_cwd(r".\mytool.exe"), None);
        assert_eq!(resolve_program_no_cwd(r"sub\mytool.exe"), None);

        // Windows system exe helpers always return absolute paths under SystemRoot.
        let cmd_exe = resolve_windows_system_exe("cmd.exe");
        assert!(
            cmd_exe.to_string_lossy().ends_with(r"System32\cmd.exe")
                || cmd_exe.to_string_lossy().ends_with("System32/cmd.exe")
        );
        let explorer_exe = resolve_windows_explorer_exe();
        assert!(explorer_exe.to_string_lossy().ends_with("explorer.exe"));

        let _ = std::fs::remove_dir_all(&base);
    }
}
