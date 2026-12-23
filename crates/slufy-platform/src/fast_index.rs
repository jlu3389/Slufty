use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

use slufy_core::resolve_program_no_cwd;

use crate::{configure_background_command, run_command_bounded};

const INDEX_PROBE_CACHE_TTL: Duration = Duration::from_secs(10);
const INDEX_PROBE_TIMEOUT: Duration = Duration::from_millis(800);
const INDEX_QUERY_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_INDEX_STDOUT_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternalIndexKind {
    EverythingCli,
    MacOsSpotlight,
    LinuxRecoll,
    BuiltinScanner,
}

impl ExternalIndexKind {
    pub fn label(self) -> &'static str {
        self.label_for(false)
    }

    pub const fn label_for(self, is_en: bool) -> &'static str {
        match (self, is_en) {
            (Self::EverythingCli, _) => "Windows Everything CLI (es.exe)",
            (Self::MacOsSpotlight, _) => "macOS Spotlight (mdfind)",
            (Self::LinuxRecoll, _) => "Linux Recoll (recollq)",
            (Self::BuiltinScanner, false) => "Slufy 内置并行扫描引擎 (slufy-search)",
            (Self::BuiltinScanner, true) => "Slufy Built-in Parallel Scanner (slufy-search)",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExternalIndexStatus {
    pub kind: ExternalIndexKind,
    pub available: bool,
    pub binary: Option<&'static str>,
}

fn probe_resolved_indexer(bin_name: &str, arg: &str) -> Option<PathBuf> {
    let resolved = if cfg!(target_os = "macos") && bin_name == "mdfind" {
        let sys = PathBuf::from("/usr/bin/mdfind");
        if sys.is_file() {
            sys
        } else {
            resolve_program_no_cwd(bin_name)?
        }
    } else {
        resolve_program_no_cwd(bin_name)?
    };

    let mut cmd = Command::new(&resolved);
    configure_background_command(&mut cmd);
    cmd.arg(arg);
    run_command_bounded(&mut cmd, INDEX_PROBE_TIMEOUT, 16 * 1024)
        .is_ok()
        .then_some(resolved)
}

fn detect_external_index_uncached() -> (ExternalIndexStatus, Option<PathBuf>) {
    #[cfg(target_os = "windows")]
    {
        if let Some(path) = probe_resolved_indexer("es", "-version") {
            return (
                ExternalIndexStatus {
                    kind: ExternalIndexKind::EverythingCli,
                    available: true,
                    binary: Some("es"),
                },
                Some(path),
            );
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(path) = probe_resolved_indexer("mdfind", "-h") {
            return (
                ExternalIndexStatus {
                    kind: ExternalIndexKind::MacOsSpotlight,
                    available: true,
                    binary: Some("mdfind"),
                },
                Some(path),
            );
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(path) = probe_resolved_indexer("recollq", "-h") {
            return (
                ExternalIndexStatus {
                    kind: ExternalIndexKind::LinuxRecoll,
                    available: true,
                    binary: Some("recollq"),
                },
                Some(path),
            );
        }
    }
    (
        ExternalIndexStatus {
            kind: ExternalIndexKind::BuiltinScanner,
            available: true,
            binary: None,
        },
        None,
    )
}

fn detect_external_index_with_path() -> (ExternalIndexStatus, Option<PathBuf>) {
    type CachedProbe = Option<(Instant, ExternalIndexStatus, Option<PathBuf>)>;
    static CACHE: OnceLock<Mutex<CachedProbe>> = OnceLock::new();
    let lock = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = lock.lock()
        && let Some((ts, ref status, ref path)) = *guard
        && ts.elapsed() < INDEX_PROBE_CACHE_TTL
    {
        return (status.clone(), path.clone());
    }
    let (status, resolved) = detect_external_index_uncached();
    if let Ok(mut guard) = lock.lock() {
        *guard = Some((Instant::now(), status.clone(), resolved.clone()));
    }
    (status, resolved)
}

/// Detects optional OS-level instant filename indexers (excluding CWD) with graceful built-in fallback.
pub fn detect_external_index() -> ExternalIndexStatus {
    detect_external_index_with_path().0
}

/// Queries the detected OS external fast index when available; returns `None` to fall back to `slufy-search`.
pub fn query_external_index(query: &str, root: &Path, max_results: usize) -> Option<Vec<PathBuf>> {
    let trimmed = query.trim();
    // Reject empty or leading-`-` queries so user search terms cannot inject CLI switches
    // (such as `es.exe -export-txt ...`), gracefully falling back to `slufy-search`.
    if trimmed.is_empty() || trimmed.starts_with('-') {
        return None;
    }

    let (status, resolved_bin) = detect_external_index_with_path();
    let bin_path = resolved_bin?;

    let mut cmd = Command::new(&bin_path);
    configure_background_command(&mut cmd);
    match status.kind {
        ExternalIndexKind::EverythingCli => {
            cmd.args(["-n", &max_results.to_string(), "-path"])
                .arg(root)
                .arg(trimmed);
        }
        ExternalIndexKind::MacOsSpotlight => {
            cmd.arg("-onlyin").arg(root).args(["-name", trimmed]);
        }
        ExternalIndexKind::LinuxRecoll => {
            cmd.args(["-b", "-n", &max_results.to_string(), trimmed]);
        }
        ExternalIndexKind::BuiltinScanner => return None,
    }

    let output = run_command_bounded(&mut cmd, INDEX_QUERY_TIMEOUT, MAX_INDEX_STDOUT_BYTES).ok()?;
    if !output.status.success() {
        return None;
    }
    let hits: Vec<PathBuf> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(max_results)
        .map(PathBuf::from)
        .collect();
    Some(hits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_external_index_always_returns_valid_backend() {
        let status = detect_external_index();
        assert!(status.available);
        assert!(!status.kind.label().is_empty());
        // Leading `-` queries always safely decline external CLI invocation.
        assert!(query_external_index("-export-txt", Path::new("."), 10).is_none());
    }
}
