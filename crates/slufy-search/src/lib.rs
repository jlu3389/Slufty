use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::UNIX_EPOCH,
};

use encoding_rs::GB18030;
use ignore::WalkBuilder;
use regex::{Regex, RegexBuilder};

const MAX_SEARCH_REGEX_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct SearchQuery {
    pub root: PathBuf,
    pub name_pattern: String,
    pub use_regex: bool,
    pub content_query: Option<String>,
    pub content_case_sensitive: bool,
    pub min_size: Option<u64>,
    pub max_size: Option<u64>,
    pub include_hidden: bool,
    pub respect_gitignore: bool,
    pub max_results: usize,
}

impl SearchQuery {
    pub fn for_root(root: PathBuf) -> Self {
        Self {
            root,
            name_pattern: String::new(),
            use_regex: false,
            content_query: None,
            content_case_sensitive: false,
            min_size: None,
            max_size: None,
            include_hidden: true,
            respect_gitignore: true,
            max_results: 2000,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SearchHit {
    pub path: PathBuf,
    pub name: String,
    pub rel_path: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified_epoch: i64,
    pub matched_line: Option<(usize, String)>,
}

fn build_bounded_regex(pattern: &str, case_insensitive: bool) -> Result<Regex, regex::Error> {
    RegexBuilder::new(pattern)
        .case_insensitive(case_insensitive)
        .size_limit(MAX_SEARCH_REGEX_BYTES)
        .dfa_size_limit(MAX_SEARCH_REGEX_BYTES)
        .build()
}

fn glob_to_regex(glob: &str) -> Result<Regex, regex::Error> {
    let mut pat = String::from("^");
    for ch in glob.chars() {
        match ch {
            '*' => pat.push_str(".*"),
            '?' => pat.push('.'),
            other => pat.push_str(&regex::escape(&other.to_string())),
        }
    }
    pat.push('$');
    build_bounded_regex(&pat, true)
}

enum NameMatcher {
    MatchAll,
    Compiled(Regex),
    Invalid,
}

fn compile_name_matcher(pattern: &str, use_regex: bool) -> NameMatcher {
    let trimmed = pattern.trim();
    if trimmed.is_empty() || trimmed == "*" || trimmed == "*.*" {
        return NameMatcher::MatchAll;
    }
    let res = if use_regex {
        build_bounded_regex(trimmed, true)
    } else if trimmed.contains('*') || trimmed.contains('?') {
        glob_to_regex(trimmed)
    } else {
        build_bounded_regex(&regex::escape(trimmed), true)
    };
    match res {
        Ok(re) => NameMatcher::Compiled(re),
        Err(_) => NameMatcher::Invalid,
    }
}

/// Scans a single file (UTF-8 or GBK fallback, bounded to 8 MiB) for `needle`.
fn search_file_content(
    path: &Path,
    needle: &str,
    case_sensitive: bool,
    regex: Option<&Regex>,
) -> Option<(usize, String)> {
    const MAX_SCAN: u64 = 8 * 1024 * 1024;
    let meta = fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() || meta.len() == 0 || meta.len() > MAX_SCAN {
        return None;
    }
    let mut f = File::open(path).ok()?;
    let mut buf = Vec::with_capacity(meta.len().min(65536) as usize);
    f.by_ref().take(MAX_SCAN).read_to_end(&mut buf).ok()?;
    // Skip obvious binary files
    if buf[..buf.len().min(4096)].contains(&0) {
        return None;
    }

    let text_cow = match std::str::from_utf8(&buf) {
        Ok(s) => std::borrow::Cow::Borrowed(s),
        Err(_) => GB18030.decode(&buf).0,
    };

    let needle_lower = needle.to_lowercase();
    for (idx, line) in text_cow.lines().enumerate() {
        let matched = if let Some(re) = regex {
            re.is_match(line)
        } else if case_sensitive {
            line.contains(needle)
        } else {
            line.to_lowercase().contains(&needle_lower)
        };
        if matched {
            let snippet: String = line.trim().chars().take(120).collect();
            return Some((idx + 1, snippet));
        }
    }
    None
}

/// Runs asynchronous-friendly file & content search.
pub fn run_search(query: &SearchQuery, cancel: &Arc<AtomicBool>) -> Vec<SearchHit> {
    let name_re = match compile_name_matcher(&query.name_pattern, query.use_regex) {
        NameMatcher::MatchAll => None,
        NameMatcher::Compiled(re) => Some(re),
        NameMatcher::Invalid => return Vec::new(),
    };
    let content_needle = query
        .content_query
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let content_re = match content_needle {
        Some(pat) if query.use_regex => {
            match build_bounded_regex(pat, !query.content_case_sensitive) {
                Ok(re) => Some(re),
                Err(_) => return Vec::new(),
            }
        }
        _ => None,
    };

    let mut builder = WalkBuilder::new(&query.root);
    builder
        .hidden(!query.include_hidden)
        .git_ignore(query.respect_gitignore)
        .git_global(query.respect_gitignore)
        .git_exclude(query.respect_gitignore)
        .ignore(query.respect_gitignore);

    let mut hits = Vec::new();
    for entry in builder.build().flatten() {
        if cancel.load(Ordering::Relaxed) || hits.len() >= query.max_results {
            break;
        }
        let path = entry.path();
        if path == query.root {
            continue;
        }
        let Some(name_os) = path.file_name() else {
            continue;
        };
        let name = name_os.to_string_lossy().into_owned();
        if let Some(re) = &name_re
            && !re.is_match(&name)
        {
            continue;
        }

        let meta = entry.metadata().ok();
        let is_dir = meta.as_ref().is_some_and(|m| m.is_dir());
        let size = if is_dir {
            0
        } else {
            meta.as_ref().map_or(0, |m| m.len())
        };

        if content_needle.is_some() && is_dir {
            continue;
        }
        if let Some(min) = query.min_size
            && (is_dir || size < min)
        {
            continue;
        }
        if let Some(max) = query.max_size
            && (is_dir || size > max)
        {
            continue;
        }

        let matched_line = if let Some(needle) = content_needle {
            match search_file_content(
                path,
                needle,
                query.content_case_sensitive,
                content_re.as_ref(),
            ) {
                Some(hit) => Some(hit),
                None => continue,
            }
        } else {
            None
        };

        let modified_epoch = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs() as i64);

        let rel_path = path
            .strip_prefix(&query.root)
            .unwrap_or(path)
            .to_string_lossy()
            .into_owned();

        hits.push(SearchHit {
            path: path.to_path_buf(),
            name,
            rel_path,
            is_dir,
            size,
            modified_epoch,
            matched_line,
        });
    }

    hits
}

/// Flattens all nested files under `root` for Branch View.
pub fn collect_branch_view_files(root: &Path, max_files: usize) -> Vec<SearchHit> {
    let mut builder = WalkBuilder::new(root);
    builder
        .hidden(false)
        .git_ignore(false)
        .git_global(false)
        .git_exclude(false)
        .ignore(false);

    let mut out = Vec::new();
    for entry in builder.build().flatten() {
        if out.len() >= max_files {
            break;
        }
        let path = entry.path();
        if path == root {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            continue;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let rel_path = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .into_owned();
        let modified_epoch = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs() as i64);
        out.push(SearchHit {
            path: path.to_path_buf(),
            name,
            rel_path,
            is_dir: false,
            size: meta.len(),
            modified_epoch,
            matched_line: None,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn searches_by_glob_content_and_collects_branch_view() {
        let root = std::env::temp_dir().join(format!("slufy_search_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let sub = root.join("alpha").join("beta");
        fs::create_dir_all(&sub).unwrap();
        fs::write(
            root.join("notes.rs"),
            "fn main() { println!(\"SlufyFast\"); }\n",
        )
        .unwrap();
        fs::write(sub.join("deep.txt"), "hello nested branch\n").unwrap();

        let cancel = Arc::new(AtomicBool::new(false));
        let mut q = SearchQuery::for_root(root.clone());
        q.name_pattern = "*.rs".to_string();
        q.content_query = Some("slufyfast".to_string());
        q.respect_gitignore = false;

        let hits = run_search(&q, &cancel);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "notes.rs");
        assert_eq!(hits[0].matched_line.as_ref().map(|(l, _)| *l), Some(1));

        let branch = collect_branch_view_files(&root, 100);
        assert_eq!(branch.len(), 2);

        // Oversized user regexes (> 2 MiB compiled automaton) must be rejected cleanly.
        let mut huge_q = SearchQuery::for_root(root.clone());
        huge_q.use_regex = true;
        huge_q.name_pattern = "a{200000}".to_string();
        huge_q.respect_gitignore = false;
        assert!(run_search(&huge_q, &cancel).is_empty());

        let _ = fs::remove_dir_all(&root);
    }
}
