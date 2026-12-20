use std::{
    env,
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

/// Opens a file or directory using the operating system's default associated application.
pub fn open_with_default_app(path: &Path) -> Result<()> {
    let clean = normalize_display_path(path);
    if !clean.exists() {
        bail!("目标文件或目录不存在: {}", clean.display());
    }

    #[cfg(windows)]
    {
        let working_dir = clean.parent().unwrap_or(&clean);
        shell_execute_open(&clean, None, Some(working_dir))
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(&clean)
            .spawn()
            .with_context(|| format!("调用系统默认程序打开失败: {}", clean.display()))?;
        Ok(())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(&clean)
            .spawn()
            .with_context(|| format!("调用 xdg-open 打开失败: {}", clean.display()))?;
        Ok(())
    }
}

/// Splits a command string such as `code --wait` or `"C:\Program Files\App\ed.exe" -n`
/// into executable token + arguments without invoking a shell.
pub fn split_command_tokens(raw: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;

    for ch in raw.chars() {
        match quote {
            Some(q) if ch == q => {
                quote = None;
            }
            Some(_) => current.push(ch),
            None if ch == '"' || ch == '\'' => {
                quote = Some(ch);
            }
            None if ch.is_whitespace() => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            None => current.push(ch),
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

/// Opens a file using an explicit configured editor command (from Settings/`config.toml`)
/// when present, otherwise falling back to `SLUFY_EDITOR`/`VISUAL`/`EDITOR` and OS default.
pub fn open_with_configured_editor(path: &Path, configured_cmd: Option<&str>) -> Result<()> {
    let clean = normalize_display_path(path);
    if !clean.exists() {
        bail!("目标文件不存在: {}", clean.display());
    }
    if clean.is_dir() {
        bail!("不能使用文本编辑器直接打开目录: {}", clean.display());
    }
    if let Some(cmd) = configured_cmd.map(str::trim).filter(|s| !s.is_empty()) {
        let tokens = split_command_tokens(cmd);
        if let Some((program, extra_args)) = tokens.split_first() {
            let working_dir = clean.parent().unwrap_or(&clean);
            Command::new(program)
                .args(extra_args)
                .arg(&clean)
                .current_dir(working_dir)
                .spawn()
                .with_context(|| format!("启动已配置的外部编辑器 `{program}` 失败"))?;
            return Ok(());
        }
    }
    open_with_text_editor(&clean)
}

/// Opens a file in the configured external text editor (`SLUFY_EDITOR`, `VISUAL`, `EDITOR`),
/// falling back to the platform default text editor (`notepad.exe` on Windows, `open -t` on macOS).
pub fn open_with_text_editor(path: &Path) -> Result<()> {
    let clean = normalize_display_path(path);
    if !clean.exists() {
        bail!("目标文件不存在: {}", clean.display());
    }
    if clean.is_dir() {
        bail!("不能使用文本编辑器直接打开目录: {}", clean.display());
    }

    let working_dir = clean.parent().unwrap_or(&clean);

    for var in ["SLUFY_EDITOR", "VISUAL", "EDITOR"] {
        if let Ok(editor) = env::var(var) {
            let tokens = split_command_tokens(editor.trim());
            if let Some((program, extra_args)) = tokens.split_first() {
                Command::new(program)
                    .args(extra_args)
                    .arg(&clean)
                    .current_dir(working_dir)
                    .spawn()
                    .with_context(|| format!("启动外部编辑器 `{program}` 失败"))?;
                return Ok(());
            }
        }
    }

    #[cfg(windows)]
    {
        // Launch Windows Notepad directly via CreateProcessW for reliable argv quoting
        // across Windows 10/11 (including MSIX App Execution Alias), falling back to ShellExecuteW.
        match Command::new("notepad.exe")
            .arg(&clean)
            .current_dir(working_dir)
            .spawn()
        {
            Ok(_) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                shell_execute_open(Path::new("notepad.exe"), Some(&clean), Some(working_dir))
            }
            Err(err) => Err(err)
                .with_context(|| format!("启动 Windows 记事本打开失败: {}", clean.display())),
        }
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg("-t")
            .arg(&clean)
            .spawn()
            .with_context(|| format!("启动默认文本编辑器失败: {}", clean.display()))?;
        Ok(())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(&clean)
            .spawn()
            .with_context(|| format!("启动默认文本编辑器失败: {}", clean.display()))?;
        Ok(())
    }
}

/// Reveals and highlights the target file or directory in the native system file manager.
pub fn reveal_in_file_manager(path: &Path) -> Result<()> {
    let clean = normalize_display_path(path);
    if !clean.exists() {
        bail!("目标路径不存在: {}", clean.display());
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Windows Explorer requires `/select,"<path>"` without outer quotes around `/select`.
        let raw_select = format!("/select,\"{}\"", clean.display());
        Command::new("explorer.exe")
            .raw_arg(raw_select)
            .spawn()
            .with_context(|| format!("无法在资源管理器中定位: {}", clean.display()))?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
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
        Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .with_context(|| format!("无法打开所在目录: {}", dir.display()))?;
        Ok(())
    }
}

/// Opens a system terminal window rooted at `dir`.
pub fn open_terminal_at(dir: &Path) -> Result<()> {
    let clean = normalize_display_path(dir);
    if !clean.is_dir() {
        bail!("终端工作目录无效或不存在: {}", clean.display());
    }

    #[cfg(windows)]
    {
        match Command::new("wt.exe").arg("-d").arg(&clean).spawn() {
            Ok(_) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => shell_execute_open(
                Path::new("powershell.exe"),
                Some(Path::new("-NoExit")),
                Some(&clean),
            ),
            Err(err) => Err(err).with_context(|| format!("启动终端失败: {}", clean.display())),
        }
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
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
            match Command::new(bin).current_dir(&clean).spawn() {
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
    use std::{ffi::OsStr, os::windows::ffi::OsStrExt, ptr};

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
}
