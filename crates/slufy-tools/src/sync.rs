use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use anyhow::{Context, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncStatus {
    OnlyLeft,
    OnlyRight,
    LeftNewer,
    RightNewer,
    DifferentSize,
    Equal,
}

impl SyncStatus {
    pub fn label(self) -> &'static str {
        self.label_for(false)
    }

    pub const fn label_for(self, is_en: bool) -> &'static str {
        match (self, is_en) {
            (Self::OnlyLeft, false) => "仅左侧",
            (Self::OnlyLeft, true) => "Left Only",
            (Self::OnlyRight, false) => "仅右侧",
            (Self::OnlyRight, true) => "Right Only",
            (Self::LeftNewer, false) => "左侧较新",
            (Self::LeftNewer, true) => "Left Newer",
            (Self::RightNewer, false) => "右侧较新",
            (Self::RightNewer, true) => "Right Newer",
            (Self::DifferentSize, false) => "大小不同",
            (Self::DifferentSize, true) => "Diff Size",
            (Self::Equal, false) => "完全一致",
            (Self::Equal, true) => "Identical",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncAction {
    CopyToRight,
    CopyToLeft,
    Skip,
}

#[derive(Debug, Clone)]
pub struct SyncOptions {
    pub recursive: bool,
    pub asymmetric: bool,
    pub ignore_names: Vec<String>,
}

impl Default for SyncOptions {
    fn default() -> Self {
        Self {
            recursive: true,
            asymmetric: false,
            ignore_names: vec![".git".to_string(), "target".to_string()],
        }
    }
}

#[derive(Debug, Clone)]
pub struct SyncItem {
    pub rel_path: String,
    pub left_size: Option<u64>,
    pub right_size: Option<u64>,
    pub left_mtime_secs: Option<i64>,
    pub right_mtime_secs: Option<i64>,
    pub status: SyncStatus,
    pub action: SyncAction,
}

#[derive(Debug, Clone, Default)]
pub struct SyncSummary {
    pub copied_to_right: usize,
    pub copied_to_left: usize,
    pub skipped: usize,
    pub bytes_transferred: u64,
}

#[derive(Debug, Clone)]
struct FileSnap {
    size: u64,
    mtime_secs: i64,
}

fn collect_files(
    root: &Path,
    dir: &Path,
    opts: &SyncOptions,
    out: &mut BTreeMap<String, FileSnap>,
    limit: usize,
) -> Result<()> {
    if out.len() >= limit {
        return Ok(());
    }
    let rd = match fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(_) => return Ok(()),
    };
    for entry in rd.flatten() {
        if out.len() >= limit {
            break;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if opts.ignore_names.iter().any(|ig| ig == &name) {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            if opts.recursive {
                collect_files(root, &path, opts, out, limit)?;
            }
        } else if meta.is_file() {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let mtime_secs = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            out.insert(
                rel,
                FileSnap {
                    size: meta.len(),
                    mtime_secs,
                },
            );
        }
    }
    Ok(())
}

pub fn compare_directories(
    left_root: &Path,
    right_root: &Path,
    opts: &SyncOptions,
) -> Result<Vec<SyncItem>> {
    const MAX_SCAN_FILES: usize = 8_000;
    let mut left_map = BTreeMap::new();
    let mut right_map = BTreeMap::new();
    collect_files(left_root, left_root, opts, &mut left_map, MAX_SCAN_FILES)?;
    collect_files(right_root, right_root, opts, &mut right_map, MAX_SCAN_FILES)?;

    let mut all_keys: Vec<String> = left_map.keys().chain(right_map.keys()).cloned().collect();
    all_keys.sort();
    all_keys.dedup();

    let mut items = Vec::with_capacity(all_keys.len());
    for rel in all_keys {
        let l = left_map.get(&rel);
        let r = right_map.get(&rel);
        let (status, action) = match (l, r) {
            (Some(_), None) => (SyncStatus::OnlyLeft, SyncAction::CopyToRight),
            (None, Some(_)) => (
                SyncStatus::OnlyRight,
                if opts.asymmetric {
                    SyncAction::Skip
                } else {
                    SyncAction::CopyToLeft
                },
            ),
            (Some(ls), Some(rs)) => {
                if ls.size == rs.size && (ls.mtime_secs - rs.mtime_secs).abs() <= 2 {
                    (SyncStatus::Equal, SyncAction::Skip)
                } else if ls.mtime_secs > rs.mtime_secs + 2 {
                    (SyncStatus::LeftNewer, SyncAction::CopyToRight)
                } else if rs.mtime_secs > ls.mtime_secs + 2 {
                    (
                        SyncStatus::RightNewer,
                        if opts.asymmetric {
                            SyncAction::Skip
                        } else {
                            SyncAction::CopyToLeft
                        },
                    )
                } else {
                    (SyncStatus::DifferentSize, SyncAction::CopyToRight)
                }
            }
            (None, None) => continue,
        };
        items.push(SyncItem {
            rel_path: rel,
            left_size: l.map(|v| v.size),
            right_size: r.map(|v| v.size),
            left_mtime_secs: l.map(|v| v.mtime_secs),
            right_mtime_secs: r.map(|v| v.mtime_secs),
            status,
            action,
        });
    }
    Ok(items)
}

pub fn execute_sync(
    items: &[SyncItem],
    left_root: &Path,
    right_root: &Path,
) -> Result<SyncSummary> {
    let mut summary = SyncSummary::default();
    for item in items {
        let rel_path = PathBuf::from(&item.rel_path);
        match item.action {
            SyncAction::CopyToRight => {
                let src = left_root.join(&rel_path);
                let dst = right_root.join(&rel_path);
                if let Some(parent) = dst.parent() {
                    fs::create_dir_all(parent)?;
                }
                let bytes = fs::copy(&src, &dst).with_context(|| {
                    format!("同步复制到右侧失败: {} -> {}", src.display(), dst.display())
                })?;
                summary.copied_to_right += 1;
                summary.bytes_transferred += bytes;
            }
            SyncAction::CopyToLeft => {
                let src = right_root.join(&rel_path);
                let dst = left_root.join(&rel_path);
                if let Some(parent) = dst.parent() {
                    fs::create_dir_all(parent)?;
                }
                let bytes = fs::copy(&src, &dst).with_context(|| {
                    format!("同步复制到左侧失败: {} -> {}", src.display(), dst.display())
                })?;
                summary.copied_to_left += 1;
                summary.bytes_transferred += bytes;
            }
            SyncAction::Skip => {
                summary.skipped += 1;
            }
        }
    }
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_and_execute_sync_roundtrip() {
        let base = std::env::temp_dir().join(format!("slufy_sync_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let left = base.join("left");
        let right = base.join("right");
        fs::create_dir_all(&left).unwrap();
        fs::create_dir_all(&right).unwrap();

        fs::write(left.join("only_left.txt"), b"hello").unwrap();
        fs::write(right.join("only_right.txt"), b"world").unwrap();
        fs::write(left.join("same.txt"), b"same").unwrap();
        fs::write(right.join("same.txt"), b"same").unwrap();

        let items = compare_directories(&left, &right, &SyncOptions::default()).unwrap();
        assert_eq!(items.len(), 3);
        assert!(
            items
                .iter()
                .any(|i| i.rel_path == "only_left.txt" && i.status == SyncStatus::OnlyLeft)
        );
        assert!(
            items
                .iter()
                .any(|i| i.rel_path == "only_right.txt" && i.status == SyncStatus::OnlyRight)
        );

        let summary = execute_sync(&items, &left, &right).unwrap();
        assert_eq!(summary.copied_to_right, 1);
        assert_eq!(summary.copied_to_left, 1);
        assert!(right.join("only_left.txt").exists());
        assert!(left.join("only_right.txt").exists());

        let _ = fs::remove_dir_all(&base);
    }
}
