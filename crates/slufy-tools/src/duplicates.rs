use std::{
    collections::HashMap,
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

use anyhow::Result;

#[derive(Debug, Clone)]
pub struct DuplicateGroup {
    pub file_size: u64,
    pub blake3_hex: String,
    pub paths: Vec<PathBuf>,
}

impl DuplicateGroup {
    pub fn wasted_bytes(&self) -> u64 {
        self.file_size
            .saturating_mul(self.paths.len().saturating_sub(1) as u64)
    }
}

fn partial_blake3(path: &Path, len: u64) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = [0u8; 8192];
    let n1 = file.read(&mut buf)?;
    hasher.update(&buf[..n1]);
    if len > 16384 {
        file.seek(SeekFrom::End(-8192))?;
        let n2 = file.read(&mut buf)?;
        hasher.update(&buf[..n2]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

fn full_blake3(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

fn walk_files(dir: &Path, by_size: &mut HashMap<u64, Vec<PathBuf>>, max_files: &mut usize) {
    if *max_files == 0 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        if *max_files == 0 {
            break;
        }
        let name = entry.file_name();
        if name == ".git" || name == "target" || name == "node_modules" {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            walk_files(&path, by_size, max_files);
        } else if meta.is_file() && meta.len() > 0 {
            *max_files -= 1;
            by_size.entry(meta.len()).or_default().push(path);
        }
    }
}

/// Three-stage fast duplicate file finder:
/// 1) Group by exact byte size
/// 2) Group by 8KB head+tail BLAKE3 fingerprint
/// 3) Confirm with full-file BLAKE3 digest
pub fn find_duplicates(root: &Path, max_scan_files: usize) -> Vec<DuplicateGroup> {
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    let mut budget = max_scan_files;
    walk_files(root, &mut by_size, &mut budget);

    let mut groups = Vec::new();
    for (size, candidates) in by_size {
        if candidates.len() < 2 {
            continue;
        }
        let mut by_partial: HashMap<String, Vec<PathBuf>> = HashMap::new();
        for p in candidates {
            if let Ok(sig) = partial_blake3(&p, size) {
                by_partial.entry(sig).or_default().push(p);
            }
        }
        for (_, partial_matches) in by_partial {
            if partial_matches.len() < 2 {
                continue;
            }
            let mut by_full: HashMap<String, Vec<PathBuf>> = HashMap::new();
            for p in partial_matches {
                if let Ok(full) = full_blake3(&p) {
                    by_full.entry(full).or_default().push(p);
                }
            }
            for (hash, mut paths) in by_full {
                if paths.len() >= 2 {
                    paths.sort();
                    groups.push(DuplicateGroup {
                        file_size: size,
                        blake3_hex: hash,
                        paths,
                    });
                }
            }
        }
    }

    groups.sort_by_key(|a| std::cmp::Reverse(a.wasted_bytes()));
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_exact_duplicates_only() {
        let dir = std::env::temp_dir().join(format!("slufy_dups_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("a.txt"), b"identical content 12345").unwrap();
        fs::write(dir.join("sub/b.txt"), b"identical content 12345").unwrap();
        fs::write(dir.join("c.txt"), b"different content 12345").unwrap();

        let groups = find_duplicates(&dir, 1000);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].paths.len(), 2);
        assert_eq!(groups[0].wasted_bytes(), 23);

        let _ = fs::remove_dir_all(&dir);
    }
}
