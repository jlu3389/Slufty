use std::{
    path::{Path, PathBuf},
    process::Command,
};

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

fn cmd_exists(bin: &str, arg: &str) -> bool {
    Command::new(bin).arg(arg).output().is_ok()
}

/// Detects optional OS-level instant filename indexers with graceful built-in fallback.
pub fn detect_external_index() -> ExternalIndexStatus {
    #[cfg(target_os = "windows")]
    {
        if cmd_exists("es", "-version") {
            return ExternalIndexStatus {
                kind: ExternalIndexKind::EverythingCli,
                available: true,
                binary: Some("es"),
            };
        }
    }
    #[cfg(target_os = "macos")]
    {
        if cmd_exists("mdfind", "-h") {
            return ExternalIndexStatus {
                kind: ExternalIndexKind::MacOsSpotlight,
                available: true,
                binary: Some("mdfind"),
            };
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if cmd_exists("recollq", "-h") {
            return ExternalIndexStatus {
                kind: ExternalIndexKind::LinuxRecoll,
                available: true,
                binary: Some("recollq"),
            };
        }
    }
    ExternalIndexStatus {
        kind: ExternalIndexKind::BuiltinScanner,
        available: true,
        binary: None,
    }
}

/// Queries the detected OS external fast index when available; returns `None` to fall back to `slufy-search`.
pub fn query_external_index(query: &str, root: &Path, max_results: usize) -> Option<Vec<PathBuf>> {
    let status = detect_external_index();
    let bin = status.binary?;
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return None;
    }

    let output = match status.kind {
        ExternalIndexKind::EverythingCli => Command::new(bin)
            .args(["-n", &max_results.to_string(), "-path"])
            .arg(root)
            .arg(trimmed)
            .output()
            .ok()?,
        ExternalIndexKind::MacOsSpotlight => Command::new(bin)
            .arg("-onlyin")
            .arg(root)
            .args(["-name", trimmed])
            .output()
            .ok()?,
        ExternalIndexKind::LinuxRecoll => Command::new(bin)
            .args(["-b", "-n", &max_results.to_string(), trimmed])
            .output()
            .ok()?,
        ExternalIndexKind::BuiltinScanner => return None,
    };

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
    }
}
