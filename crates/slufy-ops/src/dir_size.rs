use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirSizeResult {
    pub path: PathBuf,
    pub total_bytes: u64,
    pub file_count: usize,
    pub dir_count: usize,
}

/// Synchronously walks `dir` (skipping symlinks to avoid cycles) while respecting `cancel`.
pub fn calculate_dir_size_sync(dir: &Path, cancel: &AtomicBool) -> Option<DirSizeResult> {
    let mut total_bytes = 0u64;
    let mut file_count = 0usize;
    let mut dir_count = 0usize;
    let mut stack = vec![dir.to_path_buf()];

    while let Some(current) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let Ok(read_dir) = fs::read_dir(&current) else {
            continue;
        };
        for entry in read_dir.flatten() {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                dir_count += 1;
                stack.push(path);
            } else {
                file_count += 1;
                total_bytes = total_bytes.saturating_add(meta.len());
            }
        }
    }

    Some(DirSizeResult {
        path: dir.to_path_buf(),
        total_bytes,
        file_count,
        dir_count,
    })
}

/// Spawns a background worker thread calculating total bytes for each requested directory.
pub fn spawn_dir_size_calc(
    paths: Vec<PathBuf>,
) -> (mpsc::Receiver<DirSizeResult>, Arc<AtomicBool>) {
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let worker_cancel = cancel.clone();

    thread::spawn(move || {
        for dir in paths {
            if worker_cancel.load(Ordering::Relaxed) {
                break;
            }
            if let Some(res) = calculate_dir_size_sync(&dir, &worker_cancel)
                && tx.send(res).is_err()
            {
                break;
            }
        }
    });

    (rx, cancel)
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    #[test]
    fn dir_size_calculator_sums_nested_trees_accurately() {
        let unique = format!(
            "slufy_dirsize_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let root = std::env::temp_dir().join(unique);
        let nested = root.join("sub_a").join("sub_b");
        fs::create_dir_all(&nested).unwrap();
        fs::write(root.join("a.bin"), vec![1u8; 1024]).unwrap();
        fs::write(nested.join("b.bin"), vec![2u8; 2500]).unwrap();

        let (rx, _cancel) = spawn_dir_size_calc(vec![root.clone()]);
        let res = rx.recv().expect("receive dir size");
        assert_eq!(res.path, root);
        assert_eq!(res.total_bytes, 3524);
        assert_eq!(res.file_count, 2);
        assert_eq!(res.dir_count, 2);

        let _ = fs::remove_dir_all(&root);
    }
}
