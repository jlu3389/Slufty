use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone)]
pub struct DirTreeNode {
    pub path: PathBuf,
    pub name: String,
    pub depth: usize,
    pub expanded: bool,
    pub has_children: bool,
}

#[derive(Debug, Clone)]
pub struct DirTreeState {
    pub root: PathBuf,
    pub expanded: BTreeSet<PathBuf>,
    pub visible_nodes: Vec<DirTreeNode>,
}

impl DirTreeState {
    pub fn from_active_dir(active_dir: &Path) -> Self {
        let root = active_dir
            .parent()
            .filter(|p| p.exists())
            .unwrap_or(active_dir)
            .to_path_buf();

        let mut expanded = BTreeSet::new();
        expanded.insert(root.clone());
        let mut cursor = active_dir.to_path_buf();
        while cursor.starts_with(&root) {
            expanded.insert(cursor.clone());
            if cursor == root {
                break;
            }
            match cursor.parent() {
                Some(p) => cursor = p.to_path_buf(),
                None => break,
            }
        }

        let mut state = Self {
            root,
            expanded,
            visible_nodes: Vec::new(),
        };
        state.rebuild();
        state
    }

    pub fn sync_active_dir(&mut self, active_dir: &Path) {
        if !active_dir.starts_with(&self.root) {
            *self = Self::from_active_dir(active_dir);
            return;
        }
        let mut cursor = active_dir.to_path_buf();
        while cursor.starts_with(&self.root) {
            self.expanded.insert(cursor.clone());
            if cursor == self.root {
                break;
            }
            match cursor.parent() {
                Some(p) => cursor = p.to_path_buf(),
                None => break,
            }
        }
        self.rebuild();
    }

    pub fn toggle_expand(&mut self, path: &Path) {
        if self.expanded.contains(path) {
            self.expanded.remove(path);
        } else {
            self.expanded.insert(path.to_path_buf());
        }
        self.rebuild();
    }

    pub fn rebuild(&mut self) {
        self.visible_nodes.clear();
        const MAX_NODES: usize = 400;
        self.push_subtree(&self.root.clone(), 0, MAX_NODES);
    }

    fn push_subtree(&mut self, dir: &Path, depth: usize, limit: usize) {
        if self.visible_nodes.len() >= limit {
            return;
        }
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| dir.to_string_lossy().into_owned());
        let expanded = self.expanded.contains(dir);
        let children = list_child_dirs(dir, &self.expanded);
        let has_children = !children.is_empty();

        self.visible_nodes.push(DirTreeNode {
            path: dir.to_path_buf(),
            name,
            depth,
            expanded,
            has_children,
        });

        if expanded && depth < 8 {
            for child in children {
                if self.visible_nodes.len() >= limit {
                    break;
                }
                self.push_subtree(&child, depth + 1, limit);
            }
        }
    }
}

fn list_child_dirs(dir: &Path, expanded: &BTreeSet<PathBuf>) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if name == ".git" || name == "target" || name == "node_modules" {
                return None;
            }
            let ft = e.file_type().ok()?;
            if ft.is_dir() { Some(e.path()) } else { None }
        })
        .collect();
    dirs.sort_by_key(|p| {
        p.file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default()
    });
    if dirs.len() > 64 {
        let must_keep: Vec<PathBuf> = dirs
            .iter()
            .filter(|p| expanded.contains(*p))
            .cloned()
            .collect();
        dirs.truncate(64);
        for p in must_keep {
            if !dirs.contains(&p) {
                dirs.push(p);
            }
        }
    }
    dirs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_expands_and_toggles() {
        let base = std::env::temp_dir().join(format!("slufy_tree_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("alpha/sub1")).unwrap();
        fs::create_dir_all(base.join("beta")).unwrap();

        let mut tree = DirTreeState::from_active_dir(&base.join("alpha"));
        assert!(!tree.visible_nodes.is_empty());
        assert!(tree.visible_nodes.iter().any(|n| n.name == "alpha"));

        let alpha = base.join("alpha");
        let before = tree.visible_nodes.len();
        tree.toggle_expand(&alpha);
        let after = tree.visible_nodes.len();
        assert_ne!(before, after);

        let _ = fs::remove_dir_all(&base);
    }
}
