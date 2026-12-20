use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, UNIX_EPOCH},
};

use anyhow::{Context, Result};

#[derive(Debug, Clone)]
pub struct FileAttrSnapshot {
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
    pub readonly: bool,
    pub modified_epoch_secs: i64,
    pub unix_mode: Option<u32>,
}

pub fn inspect_file_attrs(path: &Path) -> Result<FileAttrSnapshot> {
    let meta =
        fs::metadata(path).with_context(|| format!("读取文件属性失败: {}", path.display()))?;
    let modified_epoch_secs = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    #[cfg(unix)]
    let unix_mode = {
        use std::os::unix::fs::PermissionsExt;
        Some(meta.permissions().mode() & 0o7777)
    };
    #[cfg(not(unix))]
    let unix_mode = None;

    Ok(FileAttrSnapshot {
        path: path.to_path_buf(),
        is_dir: meta.is_dir(),
        size: meta.len(),
        readonly: meta.permissions().readonly(),
        modified_epoch_secs,
        unix_mode,
    })
}

pub fn apply_file_attrs(
    path: &Path,
    readonly: bool,
    modified_epoch_secs: Option<i64>,
    unix_mode: Option<u32>,
) -> Result<()> {
    let meta =
        fs::metadata(path).with_context(|| format!("读取目标文件失败: {}", path.display()))?;
    let mut perms = meta.permissions();

    // Temporarily restore owner-write permission before updating mtime if needed
    if perms.readonly() && modified_epoch_secs.is_some() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            perms.set_mode(perms.mode() | 0o200);
        }
        #[cfg(not(unix))]
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        let _ = fs::set_permissions(path, perms.clone());
    }

    if let Some(secs) = modified_epoch_secs
        && secs >= 0
        && !meta.is_dir()
    {
        let target_time = UNIX_EPOCH + Duration::from_secs(secs as u64);
        if let Ok(file) = fs::OpenOptions::new().write(true).open(path) {
            let _ = file.set_modified(target_time);
        }
    }

    #[cfg(unix)]
    if let Some(mode) = unix_mode {
        use std::os::unix::fs::PermissionsExt;
        perms.set_mode(mode);
    }
    #[cfg(not(unix))]
    let _ = unix_mode;

    perms.set_readonly(readonly);
    fs::set_permissions(path, perms)
        .with_context(|| format!("更新文件权限失败: {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_readonly_and_mtime() {
        let dir = std::env::temp_dir().join(format!("slufy_attr_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("attr.txt");
        fs::write(&file, b"abc").unwrap();

        apply_file_attrs(&file, true, Some(1_700_000_000), None).unwrap();
        let snap = inspect_file_attrs(&file).unwrap();
        assert!(snap.readonly);
        assert_eq!(snap.modified_epoch_secs, 1_700_000_000);

        // Restore writable so cleanup succeeds cleanly on Windows
        apply_file_attrs(&file, false, None, None).unwrap();
        let snap2 = inspect_file_attrs(&file).unwrap();
        assert!(!snap2.readonly);

        let _ = fs::remove_dir_all(&dir);
    }
}
