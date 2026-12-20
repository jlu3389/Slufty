use std::{
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use anyhow::{Context, Result};

/// Unified address model shared across local directories, archive virtual directories,
/// search results, branch views, and remote backends.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum VfsLocation {
    Local(PathBuf),
    Archive {
        archive_path: PathBuf,
        /// Forward-slash relative directory inside the archive (`""` for archive root).
        inner_dir: String,
    },
    SearchResults {
        title: String,
        root: PathBuf,
    },
    BranchView {
        root: PathBuf,
    },
    RemoteFtp {
        host: String,
        port: u16,
        remote_dir: String,
    },
}

impl VfsLocation {
    pub fn display_path(&self) -> String {
        match self {
            Self::Local(p) => p.to_string_lossy().into_owned(),
            Self::Archive {
                archive_path,
                inner_dir,
            } => {
                if inner_dir.is_empty() {
                    format!("{}::/", archive_path.display())
                } else {
                    format!("{}::/{}", archive_path.display(), inner_dir)
                }
            }
            Self::SearchResults { title, root } => {
                format!("搜索结果: {title} ({})", root.display())
            }
            Self::BranchView { root } => format!("分支展平: {}", root.display()),
            Self::RemoteFtp {
                host,
                port,
                remote_dir,
            } => format!("ftp://{host}:{port}{remote_dir}"),
        }
    }

    pub fn parent(&self) -> Option<Self> {
        match self {
            Self::Local(p) => p.parent().map(|par| Self::Local(par.to_path_buf())),
            Self::Archive {
                archive_path,
                inner_dir,
            } => {
                let trimmed = inner_dir.trim_matches('/');
                if trimmed.is_empty() {
                    archive_path
                        .parent()
                        .map(|par| Self::Local(par.to_path_buf()))
                } else if let Some((parent_inner, _)) = trimmed.rsplit_once('/') {
                    Some(Self::Archive {
                        archive_path: archive_path.clone(),
                        inner_dir: parent_inner.to_string(),
                    })
                } else {
                    Some(Self::Archive {
                        archive_path: archive_path.clone(),
                        inner_dir: String::new(),
                    })
                }
            }
            Self::SearchResults { root, .. } | Self::BranchView { root } => {
                Some(Self::Local(root.clone()))
            }
            Self::RemoteFtp {
                host,
                port,
                remote_dir,
            } => {
                let trimmed = remote_dir.trim_end_matches('/');
                if trimmed.is_empty() {
                    return None;
                }
                let parent = trimmed
                    .rsplit_once('/')
                    .map(|(p, _)| if p.is_empty() { "/" } else { p })
                    .unwrap_or("/");
                Some(Self::RemoteFtp {
                    host: host.clone(),
                    port: *port,
                    remote_dir: parent.to_string(),
                })
            }
        }
    }
}

/// Normalized entry yielded by any `VirtualFileSystem` backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VfsEntry {
    pub name: String,
    /// Relative forward-slash path inside a virtual container, or full path on local FS.
    pub inner_path: String,
    pub full_path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
    pub compressed_size: Option<u64>,
    pub modified_epoch: i64,
    pub readonly: bool,
}

/// Unified read/browse contract for local, archive, search, and remote backends.
pub trait VirtualFileSystem: Send + Sync {
    fn scheme(&self) -> &'static str;
    fn is_writable(&self) -> bool;
    fn list_dir(&self, location: &VfsLocation) -> Result<Vec<VfsEntry>>;
    fn read_bytes(
        &self,
        location: &VfsLocation,
        entry_name: &str,
        max_bytes: usize,
    ) -> Result<Vec<u8>>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct LocalVfs;

impl LocalVfs {
    pub fn list_local_path(dir: &Path) -> Result<Vec<VfsEntry>> {
        let mut out = Vec::new();
        for entry in fs::read_dir(dir)
            .with_context(|| format!("读取本地目录失败: {}", dir.display()))?
            .flatten()
        {
            let full_path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let meta = entry.metadata().ok();
            let is_dir = meta.as_ref().is_some_and(|m| m.is_dir());
            let size = if is_dir {
                0
            } else {
                meta.as_ref().map_or(0, |m| m.len())
            };
            let modified_epoch = meta
                .as_ref()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs() as i64);
            let readonly = meta.as_ref().is_some_and(|m| m.permissions().readonly());
            out.push(VfsEntry {
                inner_path: full_path.to_string_lossy().into_owned(),
                name,
                full_path,
                is_dir,
                size,
                compressed_size: None,
                modified_epoch,
                readonly,
            });
        }
        Ok(out)
    }
}

impl VirtualFileSystem for LocalVfs {
    fn scheme(&self) -> &'static str {
        "file"
    }

    fn is_writable(&self) -> bool {
        true
    }

    fn list_dir(&self, location: &VfsLocation) -> Result<Vec<VfsEntry>> {
        let VfsLocation::Local(dir) = location else {
            anyhow::bail!("LocalVfs 仅支持本地路径");
        };
        Self::list_local_path(dir)
    }

    fn read_bytes(
        &self,
        location: &VfsLocation,
        entry_name: &str,
        max_bytes: usize,
    ) -> Result<Vec<u8>> {
        use std::io::Read as _;
        let VfsLocation::Local(dir) = location else {
            anyhow::bail!("LocalVfs 仅支持本地路径");
        };
        let path = dir.join(entry_name);
        let mut file =
            fs::File::open(&path).with_context(|| format!("打开文件失败: {}", path.display()))?;
        let mut buf = Vec::with_capacity(max_bytes.min(65536));
        file.by_ref().take(max_bytes as u64).read_to_end(&mut buf)?;
        Ok(buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_location_walks_parent_chain_back_to_local_dir() {
        let loc = VfsLocation::Archive {
            archive_path: PathBuf::from("C:\\Work\\pkg.zip"),
            inner_dir: "src/core".to_string(),
        };
        let p1 = loc.parent().expect("parent inside archive");
        assert_eq!(
            p1,
            VfsLocation::Archive {
                archive_path: PathBuf::from("C:\\Work\\pkg.zip"),
                inner_dir: "src".to_string(),
            }
        );
        let p2 = p1.parent().expect("archive root");
        assert_eq!(
            p2,
            VfsLocation::Archive {
                archive_path: PathBuf::from("C:\\Work\\pkg.zip"),
                inner_dir: String::new(),
            }
        );
        let p3 = p2.parent().expect("exit archive to local parent");
        assert_eq!(p3, VfsLocation::Local(PathBuf::from("C:\\Work")));
    }

    #[test]
    fn local_vfs_lists_and_reads_temp_file() {
        let dir = std::env::temp_dir().join(format!("slufy_vfs_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("sample.txt"), b"hello vfs").unwrap();

        let vfs = LocalVfs;
        let loc = VfsLocation::Local(dir.clone());
        let list = vfs.list_dir(&loc).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "sample.txt");

        let bytes = vfs.read_bytes(&loc, "sample.txt", 1024).unwrap();
        assert_eq!(bytes, b"hello vfs");

        let _ = fs::remove_dir_all(&dir);
    }
}
