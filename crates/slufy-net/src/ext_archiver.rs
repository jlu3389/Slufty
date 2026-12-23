use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use slufy_core::{resolve_program_no_cwd, resolve_windows_system_exe};
use slufy_platform::{configure_background_command, run_command_bounded};

const ARCHIVER_PROBE_CACHE_TTL: Duration = Duration::from_secs(10);
const ARCHIVER_PROBE_TIMEOUT: Duration = Duration::from_millis(1500);
const ARCHIVER_LIST_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_ARCHIVER_LIST_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternalArchiverKind {
    SevenZip,
    Unrar,
    SystemTar,
}

impl ExternalArchiverKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::SevenZip => "7-Zip CLI (7z)",
            Self::Unrar => "UnRAR CLI (unrar)",
            Self::SystemTar => "System TAR (tar)",
        }
    }

    pub fn binary_candidates(self) -> &'static [&'static str] {
        match self {
            Self::SevenZip => &["7z", "7zz"],
            Self::Unrar => &["unrar"],
            Self::SystemTar => &["tar"],
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExternalArchiverInfo {
    pub kind: ExternalArchiverKind,
    pub binary: Option<String>,
    pub available: bool,
    pub formats: &'static str,
}

fn resolve_archiver_candidate(kind: ExternalArchiverKind, candidate: &str) -> Option<PathBuf> {
    if kind == ExternalArchiverKind::SystemTar {
        #[cfg(target_os = "windows")]
        {
            let sys_tar = resolve_windows_system_exe("tar.exe");
            if sys_tar.is_file() {
                return Some(sys_tar);
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            for sys_path in ["/usr/bin/tar", "/bin/tar"] {
                let p = PathBuf::from(sys_path);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    resolve_program_no_cwd(candidate)
}

fn probe_resolved_archiver(bin_path: &Path) -> bool {
    for flag in ["--version", "-h"] {
        let mut cmd = Command::new(bin_path);
        configure_background_command(&mut cmd);
        cmd.arg(flag);
        if run_command_bounded(&mut cmd, ARCHIVER_PROBE_TIMEOUT, 16 * 1024).is_ok() {
            return true;
        }
    }
    false
}

fn detect_external_archivers_uncached() -> Vec<ExternalArchiverInfo> {
    [
        (ExternalArchiverKind::SevenZip, "RAR / 7z 分卷 / CAB / ISO"),
        (ExternalArchiverKind::Unrar, "RAR4 / RAR5 只读解包"),
        (ExternalArchiverKind::SystemTar, "TAR / GZ / BZ2 / XZ 兜底"),
    ]
    .into_iter()
    .map(|(kind, formats)| {
        let found = kind
            .binary_candidates()
            .iter()
            .filter_map(|bin| resolve_archiver_candidate(kind, bin))
            .find(|resolved| probe_resolved_archiver(resolved))
            .map(|p| p.to_string_lossy().into_owned());
        ExternalArchiverInfo {
            kind,
            available: found.is_some(),
            binary: found,
            formats,
        }
    })
    .collect()
}

/// Probes optional external CLI unpackers (RAR, multi-volume archives, external tools)
/// resolved strictly without CWD binary planting, isolated in child processes with
/// `CREATE_NO_WINDOW` and bounded probe timeouts, and cached briefly to avoid UI stalls.
pub fn detect_external_archivers() -> Vec<ExternalArchiverInfo> {
    type CachedArchiverProbe = Option<(Instant, Vec<ExternalArchiverInfo>)>;
    static CACHE: OnceLock<Mutex<CachedArchiverProbe>> = OnceLock::new();
    let lock = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = lock.lock()
        && let Some((ts, ref cached)) = *guard
        && ts.elapsed() < ARCHIVER_PROBE_CACHE_TTL
    {
        return cached.clone();
    }
    let detected = detect_external_archivers_uncached();
    if let Ok(mut guard) = lock.lock() {
        *guard = Some((Instant::now(), detected.clone()));
    }
    detected
}

pub fn is_external_only_archive(path: &Path) -> bool {
    let lower = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    lower.ends_with(".rar") || lower.ends_with(".cab") || lower.ends_with(".001")
}

fn safe_archive_arg_path(path: &Path) -> PathBuf {
    if let Ok(canon) = std::fs::canonicalize(path) {
        let clean = slufy_core::normalize_display_path(&canon);
        if !clean.to_string_lossy().starts_with('-') {
            return clean;
        }
    }
    if path.to_string_lossy().starts_with('-') {
        PathBuf::from(format!("./{}", path.display()))
    } else {
        path.to_path_buf()
    }
}

/// Lists entries of an external-only archive (e.g., `.rar`) via isolated child process.
pub fn list_external_archive(path: &Path) -> Result<Vec<String>> {
    let safe_path = safe_archive_arg_path(path);
    let tools = detect_external_archivers();
    if let Some(unrar) = tools
        .iter()
        .find(|t| t.kind == ExternalArchiverKind::Unrar && t.available)
        && let Some(bin) = &unrar.binary
        && Path::new(bin).is_absolute()
    {
        let mut cmd = Command::new(bin);
        configure_background_command(&mut cmd);
        cmd.args(["lb", "-p-", "--"]).arg(&safe_path);
        let out = run_command_bounded(&mut cmd, ARCHIVER_LIST_TIMEOUT, MAX_ARCHIVER_LIST_BYTES)
            .with_context(|| format!("调用外部 {bin} 失败"))?;
        if out.status.success() {
            return Ok(String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect());
        }
    }
    if let Some(sz) = tools
        .iter()
        .find(|t| t.kind == ExternalArchiverKind::SevenZip && t.available)
        && let Some(bin) = &sz.binary
        && Path::new(bin).is_absolute()
    {
        let mut cmd = Command::new(bin);
        configure_background_command(&mut cmd);
        cmd.args(["l", "-ba", "-y", "--"]).arg(&safe_path);
        let out = run_command_bounded(&mut cmd, ARCHIVER_LIST_TIMEOUT, MAX_ARCHIVER_LIST_BYTES)
            .with_context(|| format!("调用外部 {bin} 失败"))?;
        if out.status.success() {
            return Ok(String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect());
        }
    }
    bail!("未在安全 PATH 中检测到 unrar 或 7z，无法解析外部专有归档格式")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_rar_and_multivolume_extensions() {
        assert!(is_external_only_archive(Path::new("backup.rar")));
        assert!(is_external_only_archive(Path::new("archive.part1.rar")));
        assert!(is_external_only_archive(Path::new("split.7z.001")));
        assert!(!is_external_only_archive(Path::new("normal.zip")));
    }

    #[test]
    fn detected_external_archivers_only_expose_absolute_paths_and_guard_dash_paths() {
        for info in detect_external_archivers() {
            if let Some(bin) = &info.binary {
                assert!(
                    Path::new(bin).is_absolute(),
                    "external archiver binary must be resolved to an absolute path: {bin}"
                );
            }
        }
        let guarded = safe_archive_arg_path(Path::new("-injected-switch.rar"));
        assert!(!guarded.to_string_lossy().starts_with('-'));
    }
}
