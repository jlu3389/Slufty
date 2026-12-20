use std::{path::Path, process::Command};

use anyhow::{Context, Result, bail};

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

fn probe_command(bin: &str) -> bool {
    Command::new(bin)
        .arg("--version")
        .output()
        .or_else(|_| Command::new(bin).arg("-h").output())
        .is_ok()
}

/// Probes optional external CLI unpackers (RAR, multi-volume archives, external tools)
/// isolated in child processes to avoid unsafe in-process C decoders.
pub fn detect_external_archivers() -> Vec<ExternalArchiverInfo> {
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
            .find(|bin| probe_command(bin))
            .map(|s| (*s).to_string());
        ExternalArchiverInfo {
            kind,
            available: found.is_some(),
            binary: found,
            formats,
        }
    })
    .collect()
}

pub fn is_external_only_archive(path: &Path) -> bool {
    let lower = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    lower.ends_with(".rar") || lower.ends_with(".cab") || lower.ends_with(".001")
}

/// Lists entries of an external-only archive (e.g., `.rar`) via isolated child process.
pub fn list_external_archive(path: &Path) -> Result<Vec<String>> {
    let tools = detect_external_archivers();
    if let Some(unrar) = tools
        .iter()
        .find(|t| t.kind == ExternalArchiverKind::Unrar && t.available)
        && let Some(bin) = &unrar.binary
    {
        let out = Command::new(bin)
            .args(["lb", "--"])
            .arg(path)
            .output()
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
    {
        let out = Command::new(bin)
            .args(["l", "-ba"])
            .arg(path)
            .output()
            .with_context(|| format!("调用外部 {bin} 失败"))?;
        if out.status.success() {
            return Ok(String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect());
        }
    }
    bail!("未在 PATH 中检测到 unrar 或 7z，无法解析外部专有归档格式")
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
}
