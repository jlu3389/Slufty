use std::path::PathBuf;

use anyhow::{Context, Result, bail};

/// Moves one or more files/directories into the operating system Recycle Bin / Trash.
pub fn move_to_trash(paths: &[PathBuf]) -> Result<()> {
    if paths.is_empty() {
        return Ok(());
    }
    for path in paths {
        if !path.exists() && path.symlink_metadata().is_err() {
            bail!("待删除目标不存在: {}", path.display());
        }
    }
    trash::delete_all(paths).with_context(|| {
        if paths.len() == 1 {
            format!("移入系统回收站失败: {}", paths[0].display())
        } else {
            format!("移入系统回收站失败（共 {} 项）", paths.len())
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_nonexistent_path_without_calling_os_trash() {
        let missing = PathBuf::from("__slufy_nonexistent_trash_target_94812__.tmp");
        assert!(move_to_trash(&[missing]).is_err());
        assert!(move_to_trash(&[]).is_ok());
    }
}
