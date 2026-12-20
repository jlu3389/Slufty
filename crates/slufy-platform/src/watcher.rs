use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use anyhow::Result;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

/// Non-recursive filesystem watcher tracking currently visible pane directories.
/// Coalesces rapid OS notifications into a deduplicated set of dirty directories so the
/// UI can debounce reloads without churn.
pub struct DirectoryWatcher {
    watcher: RecommendedWatcher,
    watched: HashSet<PathBuf>,
    dirty: Arc<Mutex<HashSet<PathBuf>>>,
}

impl DirectoryWatcher {
    pub fn new() -> Result<Self> {
        let dirty = Arc::new(Mutex::new(HashSet::new()));
        let dirty_tx = Arc::clone(&dirty);
        let watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            let Ok(event) = res else {
                return;
            };
            if matches!(event.kind, EventKind::Access(_)) {
                return;
            }
            if let Ok(mut set) = dirty_tx.lock() {
                for p in event.paths {
                    if let Some(parent) = p.parent() {
                        set.insert(parent.to_path_buf());
                    }
                    set.insert(p);
                }
            }
        })?;

        Ok(Self {
            watcher,
            watched: HashSet::new(),
            dirty,
        })
    }

    /// Reconciles the set of watched directories against the active pane paths.
    pub fn sync_paths(&mut self, desired: &[PathBuf]) {
        let next: HashSet<PathBuf> = desired.iter().filter(|p| p.is_dir()).cloned().collect();

        let to_remove: Vec<PathBuf> = self.watched.difference(&next).cloned().collect();
        for old in to_remove {
            let _ = self.watcher.unwatch(&old);
            self.watched.remove(&old);
        }

        let to_add: Vec<PathBuf> = next.difference(&self.watched).cloned().collect();
        for added in to_add {
            if self
                .watcher
                .watch(&added, RecursiveMode::NonRecursive)
                .is_ok()
            {
                self.watched.insert(added);
            }
        }
    }

    /// Drains all dirty directory paths observed since the last poll.
    pub fn take_dirty_dirs(&self) -> Vec<PathBuf> {
        let Ok(mut guard) = self.dirty.lock() else {
            return Vec::new();
        };
        guard.drain().collect()
    }

    pub fn matches_dir(dirty_paths: &[PathBuf], dir: &Path) -> bool {
        dirty_paths.iter().any(|p| p == dir || p.starts_with(dir))
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, time::Duration};

    use super::*;

    #[test]
    fn detects_new_file_in_watched_directory() {
        let dir = std::env::temp_dir().join(format!("slufy_watch_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create watch temp dir");
        let canonical = fs::canonicalize(&dir).unwrap_or(dir.clone());

        let mut watcher = DirectoryWatcher::new().expect("create watcher");
        watcher.sync_paths(std::slice::from_ref(&canonical));

        let marker = canonical.join("watched_event.txt");
        fs::write(&marker, b"hello notify").expect("write file");

        let mut saw_dirty = false;
        for _ in 0..30 {
            let dirty = watcher.take_dirty_dirs();
            if DirectoryWatcher::matches_dir(&dirty, &canonical) {
                saw_dirty = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }

        let _ = fs::remove_dir_all(&dir);
        assert!(
            saw_dirty,
            "watcher should report dirty dir after file write"
        );
    }
}
