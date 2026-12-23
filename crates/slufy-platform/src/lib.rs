pub mod clipboard;
pub mod drag_out;
pub mod fast_index;
pub mod single_instance;
pub mod trash_ops;
pub mod watcher;

use std::{
    io::Read as _,
    process::{Command, Output, Stdio},
    sync::{Mutex, OnceLock, mpsc},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};

pub use clipboard::{
    FileClipboardOp, FileClipboardPayload, read_files_from_clipboard, write_files_to_clipboard,
};
pub use drag_out::{ExternalDragPayload, external_drag_backend_label};
pub use fast_index::{
    ExternalIndexKind, ExternalIndexStatus, detect_external_index, query_external_index,
};
pub use single_instance::{
    DEFAULT_INSTANCE_IPC_PORT, InstanceAcquireResult, InstanceGuard, SingleInstanceGuard,
    try_acquire_or_handoff, try_acquire_or_handoff_authenticated,
};
pub use trash_ops::move_to_trash;
pub use watcher::DirectoryWatcher;

const MAX_BOUNDED_STDERR_BYTES: usize = 256 * 1024;
const DARK_MODE_CACHE_TTL: Duration = Duration::from_secs(5);

/// Hardens the current process's dynamic library and executable search order at startup.
///
/// On Windows:
/// - Restricts implicit DLL loads to `%SystemRoot%\System32` (`LOAD_LIBRARY_SEARCH_SYSTEM32`).
/// - Calls `SetDllDirectoryW("")` to remove the current working directory (CWD) from DLL search order.
/// - Sets `NoDefaultCurrentDirectoryInExePath=1` via Win32 `SetEnvironmentVariableW`.
pub fn harden_process_search_path() {
    #[cfg(target_os = "windows")]
    {
        const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn SetDefaultDllDirectories(directory_flags: u32) -> i32;
            fn SetDllDirectoryW(lp_path_name: *const u16) -> i32;
            fn SetEnvironmentVariableW(lp_name: *const u16, lp_value: *const u16) -> i32;
        }

        let empty_wide: [u16; 1] = [0];
        let env_name: Vec<u16> = "NoDefaultCurrentDirectoryInExePath\0"
            .encode_utf16()
            .collect();
        let env_val: Vec<u16> = "1\0".encode_utf16().collect();

        // SAFETY: All pointers reference valid NUL-terminated UTF-16 buffers outliving each call.
        unsafe {
            let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
            let _ = SetDllDirectoryW(empty_wide.as_ptr());
            let _ = SetEnvironmentVariableW(env_name.as_ptr(), env_val.as_ptr());
        }
    }
}

/// Configures a non-interactive background `Command` so it never flashes a transient
/// console window on Windows GUI builds (`CREATE_NO_WINDOW = 0x08000000`).
pub fn configure_background_command(cmd: &mut Command) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = cmd;
    }
}

/// Spawns `cmd` without a visible console window, drains `stdout` (up to `max_stdout_bytes`)
/// and `stderr` concurrently to prevent pipe buffer deadlocks, and enforces `timeout`
/// (killing and reaping the child process if it exceeds `timeout`).
pub fn run_command_bounded(
    cmd: &mut Command,
    timeout: Duration,
    max_stdout_bytes: usize,
) -> Result<Output> {
    configure_background_command(cmd);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn().context("启动后台子进程失败")?;

    let (tx_out, rx_out) = mpsc::sync_channel::<Vec<u8>>(1);
    if let Some(stdout) = child.stdout.take() {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = stdout.take(max_stdout_bytes as u64).read_to_end(&mut buf);
            let _ = tx_out.send(buf);
        });
    } else {
        let _ = tx_out.send(Vec::new());
    }

    let (tx_err, rx_err) = mpsc::sync_channel::<Vec<u8>>(1);
    if let Some(stderr) = child.stderr.take() {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = stderr
                .take(MAX_BOUNDED_STDERR_BYTES as u64)
                .read_to_end(&mut buf);
            let _ = tx_err.send(buf);
        });
    } else {
        let _ = tx_err.send(Vec::new());
    }

    let start = Instant::now();
    let mut poll_sleep = Duration::from_millis(2);
    let status = loop {
        if let Some(exit_status) = child.try_wait().context("轮询后台子进程状态失败")? {
            break exit_status;
        }
        if start.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            bail!("后台子进程执行超时（超过 {timeout:?}），已强制终止");
        }
        let remaining = timeout.saturating_sub(start.elapsed());
        thread::sleep(poll_sleep.min(remaining));
        poll_sleep = (poll_sleep * 2).min(Duration::from_millis(10));
    };

    let stdout = rx_out
        .recv_timeout(Duration::from_millis(200))
        .unwrap_or_default();
    let stderr = rx_err
        .recv_timeout(Duration::from_millis(200))
        .unwrap_or_default();

    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

/// Detects whether the host OS prefers a dark application appearance, cached with a 5-second TTL
/// so UI rendering frames never block on OS queries.
///
/// - **Windows**: reads `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize`
///   `AppsUseLightTheme` (`0` => dark `true`, `1` => light `false`, fallback `true`).
/// - **macOS**: queries `/usr/bin/defaults read -g AppleInterfaceStyle` with a bounded timeout.
/// - **Linux / other**: inspects `GTK_THEME` and desktop dark environment hints, falling back to `true`.
pub fn detect_system_dark_mode() -> bool {
    static CACHE: OnceLock<Mutex<Option<(Instant, bool)>>> = OnceLock::new();
    let lock = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = lock.lock()
        && let Some((ts, cached)) = *guard
        && ts.elapsed() < DARK_MODE_CACHE_TTL
    {
        return cached;
    }

    let detected = detect_system_dark_mode_uncached();
    if let Ok(mut guard) = lock.lock() {
        *guard = Some((Instant::now(), detected));
    }
    detected
}

fn detect_system_dark_mode_uncached() -> bool {
    #[cfg(target_os = "windows")]
    {
        detect_windows_dark_mode().unwrap_or(true)
    }
    #[cfg(target_os = "macos")]
    {
        detect_macos_dark_mode()
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        detect_linux_dark_mode()
    }
}

#[cfg(target_os = "windows")]
fn detect_windows_dark_mode() -> Option<bool> {
    use std::{ffi::OsStr, os::windows::ffi::OsStrExt, ptr};

    type Hkey = isize;
    const HKEY_CURRENT_USER: Hkey = 0x8000_0001u32 as i32 as isize;
    const RRF_RT_REG_DWORD: u32 = 0x0000_0010;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(
            hkey: Hkey,
            lp_sub_key: *const u16,
            lp_value: *const u16,
            dw_flags: u32,
            pdw_type: *mut u32,
            pv_data: *mut core::ffi::c_void,
            pcb_data: *mut u32,
        ) -> i32;
    }

    let subkey: Vec<u16> =
        OsStr::new(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
    let value_name: Vec<u16> = OsStr::new("AppsUseLightTheme")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut data: u32 = 0;
    let mut data_len: u32 = std::mem::size_of::<u32>() as u32;
    // SAFETY: `subkey` and `value_name` are NUL-terminated UTF-16 buffers, and `data` is a valid 4-byte `u32`.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value_name.as_ptr(),
            RRF_RT_REG_DWORD,
            ptr::null_mut(),
            (&raw mut data).cast(),
            &raw mut data_len,
        )
    };
    if status == 0 { Some(data == 0) } else { None }
}

#[cfg(target_os = "macos")]
fn detect_macos_dark_mode() -> bool {
    let mut cmd = Command::new("/usr/bin/defaults");
    cmd.args(["read", "-g", "AppleInterfaceStyle"]);
    run_command_bounded(&mut cmd, Duration::from_millis(500), 4096)
        .ok()
        .is_some_and(|out| {
            out.status.success()
                && String::from_utf8_lossy(&out.stdout)
                    .trim()
                    .eq_ignore_ascii_case("dark")
        })
}

#[cfg(any(test, all(not(target_os = "windows"), not(target_os = "macos"))))]
fn parse_linux_dark_env_hints(gtk_theme: Option<&str>, color_scheme: Option<&str>) -> Option<bool> {
    for val in [gtk_theme, color_scheme].into_iter().flatten() {
        let lower = val.trim().to_ascii_lowercase();
        if lower.is_empty() {
            continue;
        }
        if lower.contains("dark") {
            return Some(true);
        }
        if lower.contains("light") {
            return Some(false);
        }
    }
    None
}

#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
fn detect_linux_dark_mode() -> bool {
    let gtk = std::env::var("GTK_THEME").ok();
    let scheme = std::env::var("COLOR_SCHEME")
        .or_else(|_| std::env::var("ADW_DEBUG_COLOR_SCHEME"))
        .ok();
    parse_linux_dark_env_hints(gtk.as_deref(), scheme.as_deref()).unwrap_or(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_system_dark_mode_runs_safely() {
        harden_process_search_path();
        let is_dark = detect_system_dark_mode();
        assert_eq!(is_dark, detect_system_dark_mode());
        assert_eq!(
            parse_linux_dark_env_hints(Some("Adwaita:dark"), None),
            Some(true)
        );
        assert_eq!(
            parse_linux_dark_env_hints(Some("Adwaita:light"), None),
            Some(false)
        );
        assert_eq!(parse_linux_dark_env_hints(None, None), None);
    }

    #[test]
    fn run_command_bounded_caps_output_and_kills_timed_out_child() {
        #[cfg(target_os = "windows")]
        {
            let cmd_exe = slufy_core::resolve_windows_system_exe("cmd.exe");
            let mut fast = Command::new(&cmd_exe);
            fast.args(["/C", "echo", "SLUFY_BOUNDED_OK"]);
            let out = run_command_bounded(&mut fast, Duration::from_secs(2), 8).unwrap();
            assert!(out.status.success());
            assert_eq!(out.stdout.len(), 8);

            let mut slow = Command::new(&cmd_exe);
            slow.args(["/C", "ping", "-n", "5", "127.0.0.1"]);
            let err = run_command_bounded(&mut slow, Duration::from_millis(150), 1024);
            assert!(err.is_err());
        }
        #[cfg(not(target_os = "windows"))]
        {
            let mut fast = Command::new("/bin/echo");
            fast.arg("SLUFY_BOUNDED_OK");
            let out = run_command_bounded(&mut fast, Duration::from_secs(2), 8).unwrap();
            assert!(out.status.success());
            assert_eq!(out.stdout.len(), 8);

            let mut slow = Command::new("/bin/sleep");
            slow.arg("5");
            let err = run_command_bounded(&mut slow, Duration::from_millis(150), 1024);
            assert!(err.is_err());
        }
    }
}
