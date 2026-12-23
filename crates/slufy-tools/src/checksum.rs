use std::{
    fs::{self, File},
    io::{BufReader, Read},
    path::{Component, Path, PathBuf},
};

use anyhow::{Context, Result, bail};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChecksumAlgorithm {
    Blake3,
    Sha256,
    Sha3_256,
    Md5,
    Crc32,
}

impl ChecksumAlgorithm {
    pub const ALL: &'static [Self] = &[
        Self::Blake3,
        Self::Sha256,
        Self::Sha3_256,
        Self::Md5,
        Self::Crc32,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Blake3 => "BLAKE3",
            Self::Sha256 => "SHA-256",
            Self::Sha3_256 => "SHA3-256",
            Self::Md5 => "MD5",
            Self::Crc32 => "CRC32 (SFV)",
        }
    }

    pub fn file_extension(self) -> &'static str {
        match self {
            Self::Blake3 => "b3",
            Self::Sha256 => "sha256",
            Self::Sha3_256 => "sha3",
            Self::Md5 => "md5",
            Self::Crc32 => "sfv",
        }
    }

    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "b3" | "blake3" => Some(Self::Blake3),
            "sha256" => Some(Self::Sha256),
            "sha3" | "sha3-256" => Some(Self::Sha3_256),
            "md5" => Some(Self::Md5),
            "sfv" | "crc32" => Some(Self::Crc32),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ChecksumEntry {
    pub file_name: String,
    pub path: PathBuf,
    pub size: u64,
    pub digest: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChecksumVerifyStatus {
    Ok,
    Mismatch,
    Missing,
}

#[derive(Debug, Clone)]
pub struct ChecksumVerifyRow {
    pub file_name: String,
    pub expected: String,
    pub actual: Option<String>,
    pub status: ChecksumVerifyStatus,
}

pub fn compute_file_checksum(path: &Path, algo: ChecksumAlgorithm) -> Result<String> {
    let file =
        File::open(path).with_context(|| format!("打开待校验文件失败: {}", path.display()))?;
    let mut reader = BufReader::with_capacity(64 * 1024, file);
    let mut buf = [0u8; 64 * 1024];

    match algo {
        ChecksumAlgorithm::Blake3 => {
            let mut hasher = blake3::Hasher::new();
            loop {
                let n = reader.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            Ok(hasher.finalize().to_hex().to_string())
        }
        ChecksumAlgorithm::Sha256 => {
            use sha2::Digest as _;
            let mut hasher = sha2::Sha256::new();
            loop {
                let n = reader.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            Ok(hex::encode(hasher.finalize()))
        }
        ChecksumAlgorithm::Sha3_256 => {
            use sha3::Digest as _;
            let mut hasher = sha3::Sha3_256::new();
            loop {
                let n = reader.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            Ok(hex::encode(hasher.finalize()))
        }
        ChecksumAlgorithm::Md5 => {
            use md5::Digest as _;
            let mut hasher = md5::Md5::new();
            loop {
                let n = reader.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            Ok(hex::encode(hasher.finalize()))
        }
        ChecksumAlgorithm::Crc32 => {
            let mut hasher = crc32fast::Hasher::new();
            loop {
                let n = reader.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            Ok(format!("{:08x}", hasher.finalize()))
        }
    }
}

pub fn format_manifest(entries: &[ChecksumEntry], algo: ChecksumAlgorithm) -> String {
    let mut out = String::new();
    for entry in entries {
        if algo == ChecksumAlgorithm::Crc32 {
            out.push_str(&format!("{} {}\n", entry.file_name, entry.digest));
        } else {
            out.push_str(&format!("{}  {}\n", entry.digest, entry.file_name));
        }
    }
    out
}

fn validate_manifest_relpath(base_dir: &Path, raw_name: &str) -> Result<PathBuf> {
    if raw_name.is_empty() || raw_name.contains('\0') || raw_name.chars().any(|c| c.is_control()) {
        bail!("校验清单包含空路径或非法控制字符");
    }
    if raw_name.contains(':') {
        bail!("校验清单包含禁止的驱动器前缀或 NTFS 备用数据流路径: {raw_name}");
    }
    if raw_name.starts_with('/') || raw_name.starts_with('\\') {
        bail!("校验清单不允许引用绝对路径: {raw_name}");
    }

    let norm = raw_name.replace('\\', "/");
    for seg in norm.split('/') {
        if seg == ".." {
            bail!("校验清单不允许越界访问上级目录: {raw_name}");
        }
    }

    let mut clean_rel = PathBuf::new();
    for comp in Path::new(&norm).components() {
        match comp {
            Component::Normal(part) => clean_rel.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                bail!("校验清单包含越界路径组件: {raw_name}");
            }
        }
    }
    if clean_rel.as_os_str().is_empty() {
        bail!("校验清单路径无效: {raw_name}");
    }

    let mut cur = base_dir.to_path_buf();
    for comp in clean_rel.components() {
        if let Component::Normal(part) = comp {
            cur.push(part);
            if let Ok(meta) = fs::symlink_metadata(&cur) {
                if meta.file_type().is_symlink() {
                    bail!("校验清单拒绝穿透符号链接: {}", cur.display());
                }
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
                    if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
                        bail!("校验清单拒绝穿透重解析点: {}", cur.display());
                    }
                }
            }
        }
    }

    Ok(base_dir.join(clean_rel))
}

pub fn verify_checksum_manifest(
    manifest_path: &Path,
    fallback_algo: ChecksumAlgorithm,
) -> Result<Vec<ChecksumVerifyRow>> {
    let algo = manifest_path
        .extension()
        .and_then(|e| e.to_str())
        .and_then(ChecksumAlgorithm::from_extension)
        .unwrap_or(fallback_algo);
    let base_dir = manifest_path.parent().unwrap_or_else(|| Path::new("."));
    let content = fs::read_to_string(manifest_path)
        .with_context(|| format!("读取校验清单失败: {}", manifest_path.display()))?;

    let mut rows = Vec::new();
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        let parsed = if algo == ChecksumAlgorithm::Crc32 {
            line.rsplit_once(' ')
                .map(|(name, crc)| (name.trim().to_string(), crc.trim().to_ascii_lowercase()))
        } else {
            line.split_once("  ")
                .or_else(|| line.split_once(' '))
                .map(|(digest, name)| {
                    (
                        name.trim_start_matches('*').trim().to_string(),
                        digest.trim().to_ascii_lowercase(),
                    )
                })
        };
        let Some((file_name, expected)) = parsed else {
            continue;
        };
        let target = validate_manifest_relpath(base_dir, &file_name)?;
        if !target.exists() {
            rows.push(ChecksumVerifyRow {
                file_name,
                expected,
                actual: None,
                status: ChecksumVerifyStatus::Missing,
            });
            continue;
        }
        let actual = compute_file_checksum(&target, algo)?;
        let status = if actual.eq_ignore_ascii_case(&expected) {
            ChecksumVerifyStatus::Ok
        } else {
            ChecksumVerifyStatus::Mismatch
        };
        rows.push(ChecksumVerifyRow {
            file_name,
            expected,
            actual: Some(actual),
            status,
        });
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_five_algorithms_and_manifest_verify() {
        let dir = std::env::temp_dir().join(format!("slufy_hash_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("sample.bin");
        fs::write(&file, b"Slufy Checksum Test Payload").unwrap();

        for algo in ChecksumAlgorithm::ALL {
            let digest = compute_file_checksum(&file, *algo).unwrap();
            assert!(!digest.is_empty());
            let manifest_path = dir.join(format!("check.{}", algo.file_extension()));
            let manifest = format_manifest(
                &[ChecksumEntry {
                    file_name: "sample.bin".to_string(),
                    path: file.clone(),
                    size: 27,
                    digest,
                }],
                *algo,
            );
            fs::write(&manifest_path, manifest).unwrap();
            let verified = verify_checksum_manifest(&manifest_path, *algo).unwrap();
            assert_eq!(verified.len(), 1);
            assert_eq!(verified[0].status, ChecksumVerifyStatus::Ok);
        }

        // Malicious manifest paths (ParentDir, RootDir, Prefix, NTFS ADS) must be rejected.
        for bad_entry in [
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  ../secret.txt\n",
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  sub/../../secret.txt\n",
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  /etc/passwd\n",
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  C:\\Windows\\win.ini\n",
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  sample.bin:Zone.Identifier\n",
        ] {
            let evil_manifest = dir.join("evil.sha256");
            fs::write(&evil_manifest, bad_entry).unwrap();
            assert!(
                verify_checksum_manifest(&evil_manifest, ChecksumAlgorithm::Sha256).is_err(),
                "expected malicious manifest line `{bad_entry}` to fail"
            );
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
