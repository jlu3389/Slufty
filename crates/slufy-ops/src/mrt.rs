use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use regex::{Regex, RegexBuilder};

const MAX_MRT_REGEX_BYTES: usize = 2 * 1024 * 1024;

fn build_bounded_mrt_regex(
    pattern: &str,
    case_sensitive: bool,
) -> std::result::Result<Regex, regex::Error> {
    RegexBuilder::new(pattern)
        .case_insensitive(!case_sensitive)
        .size_limit(MAX_MRT_REGEX_BYTES)
        .dfa_size_limit(MAX_MRT_REGEX_BYTES)
        .build()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MrtCaseMode {
    #[default]
    Unchanged,
    Lowercase,
    Uppercase,
    FirstUpper,
    TitleCase,
}

impl MrtCaseMode {
    pub fn label(self) -> &'static str {
        self.label_for(false)
    }

    pub const fn label_for(self, is_en: bool) -> &'static str {
        match (self, is_en) {
            (Self::Unchanged, false) => "保持原样",
            (Self::Unchanged, true) => "Unchanged",
            (Self::Lowercase, false) => "全部小写",
            (Self::Lowercase, true) => "lowercase",
            (Self::Uppercase, false) => "全部大写",
            (Self::Uppercase, true) => "UPPERCASE",
            (Self::FirstUpper, false) => "首字母大写",
            (Self::FirstUpper, true) => "First upper",
            (Self::TitleCase, false) => "词首大写",
            (Self::TitleCase, true) => "Title Case",
        }
    }

    pub fn all() -> &'static [Self] {
        &[
            Self::Unchanged,
            Self::Lowercase,
            Self::Uppercase,
            Self::FirstUpper,
            Self::TitleCase,
        ]
    }
}

#[derive(Debug, Clone)]
pub struct MrtConfig {
    pub name_mask: String,
    pub ext_mask: String,
    pub search_text: String,
    pub replace_text: String,
    pub use_regex: bool,
    pub case_sensitive: bool,
    pub case_mode: MrtCaseMode,
    pub counter_start: i64,
    pub counter_step: i64,
    pub counter_digits: usize,
}

impl Default for MrtConfig {
    fn default() -> Self {
        Self {
            name_mask: "[N]".to_string(),
            ext_mask: "[E]".to_string(),
            search_text: String::new(),
            replace_text: String::new(),
            use_regex: false,
            case_sensitive: false,
            case_mode: MrtCaseMode::Unchanged,
            counter_start: 1,
            counter_step: 1,
            counter_digits: 2,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MrtPreviewRow {
    pub source_path: PathBuf,
    pub old_name: String,
    pub new_name: String,
    pub changed: bool,
    pub collision: bool,
    pub error: Option<String>,
}

impl MrtPreviewRow {
    pub fn error_for(&self, is_en: bool) -> Option<&str> {
        let raw = self.error.as_deref()?;
        if !is_en {
            return Some(raw);
        }
        Some(match raw {
            "正则表达式语法无效" => "Invalid regex syntax",
            "目标文件名无效" => "Invalid target filename",
            "包含非法路径字符" => "Illegal path characters",
            "批次内目标重名冲突" => "Duplicate target in batch",
            "磁盘已存在同名文件" => "Target already exists",
            other => other,
        })
    }
}

#[derive(Debug, Clone)]
pub struct MrtUndoRecord {
    /// Pairs of `(current_path_after_rename, original_path_before_rename)`.
    pub pairs: Vec<(PathBuf, PathBuf)>,
}

fn split_stem_ext_for_mrt(path: &Path) -> (String, String) {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if path.is_dir() {
        return (name, String::new());
    }
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => {
            (stem.to_string(), ext.to_string())
        }
        _ => (name, String::new()),
    }
}

fn slice_chars_1based(s: &str, start_1: usize, end_1: usize) -> String {
    if start_1 == 0 || end_1 < start_1 {
        return String::new();
    }
    s.chars()
        .skip(start_1 - 1)
        .take(end_1 - start_1 + 1)
        .collect()
}

fn expand_mask(mask: &str, stem: &str, ext: &str, parent_name: &str, counter: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = mask.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        if chars[i] == '['
            && let Some(close_rel) = chars[i + 1..].iter().position(|&c| c == ']')
        {
            let token: String = chars[i + 1..i + 1 + close_rel].iter().collect();
            let upper = token.to_ascii_uppercase();
            let replaced = if upper == "N" {
                Some(stem.to_string())
            } else if upper == "E" {
                Some(ext.to_string())
            } else if upper == "C" {
                Some(counter.to_string())
            } else if upper == "P" {
                Some(parent_name.to_string())
            } else if let Some(range) = upper.strip_prefix('N')
                && let Some((a, b)) = range.split_once('-')
                && let (Ok(s), Ok(e)) = (a.parse::<usize>(), b.parse::<usize>())
            {
                Some(slice_chars_1based(stem, s, e))
            } else {
                None
            };
            if let Some(val) = replaced {
                out.push_str(&val);
                i += close_rel + 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn apply_case(text: &str, mode: MrtCaseMode) -> String {
    match mode {
        MrtCaseMode::Unchanged => text.to_string(),
        MrtCaseMode::Lowercase => text.to_lowercase(),
        MrtCaseMode::Uppercase => text.to_uppercase(),
        MrtCaseMode::FirstUpper => {
            let mut chars = text.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str().to_lowercase()),
                None => String::new(),
            }
        }
        MrtCaseMode::TitleCase => {
            let mut out = String::with_capacity(text.len());
            let mut new_word = true;
            for ch in text.chars() {
                if ch.is_alphanumeric() {
                    if new_word {
                        for u in ch.to_uppercase() {
                            out.push(u);
                        }
                        new_word = false;
                    } else {
                        for l in ch.to_lowercase() {
                            out.push(l);
                        }
                    }
                } else {
                    new_word = true;
                    out.push(ch);
                }
            }
            out
        }
    }
}

/// Computes live Multi-Rename Tool preview with collision and illegal-character checks.
pub fn preview_batch_rename(sources: &[PathBuf], cfg: &MrtConfig) -> Vec<MrtPreviewRow> {
    let search_re = if !cfg.search_text.is_empty() && cfg.use_regex {
        build_bounded_mrt_regex(&cfg.search_text, cfg.case_sensitive).ok()
    } else {
        None
    };
    let literal_ci_re = if !cfg.search_text.is_empty() && !cfg.use_regex && !cfg.case_sensitive {
        build_bounded_mrt_regex(&regex::escape(&cfg.search_text), false).ok()
    } else {
        None
    };
    let regex_err = !cfg.search_text.is_empty() && cfg.use_regex && search_re.is_none();

    let mut rows: Vec<MrtPreviewRow> = Vec::with_capacity(sources.len());
    let mut target_counts: HashMap<(PathBuf, String), usize> = HashMap::new();
    let source_set: HashSet<(PathBuf, String)> = sources
        .iter()
        .map(|p| {
            let parent = p.parent().unwrap_or_else(|| Path::new("")).to_path_buf();
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            (parent, name)
        })
        .collect();

    for (idx, src) in sources.iter().enumerate() {
        let old_name = src
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (stem, ext) = split_stem_ext_for_mrt(src);
        let parent_name = src
            .parent()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let counter_val = cfg.counter_start + (idx as i64) * cfg.counter_step;
        let digits = cfg.counter_digits.clamp(1, 8);
        let counter_str = format!("{counter_val:0digits$}");

        let new_stem = expand_mask(&cfg.name_mask, &stem, &ext, &parent_name, &counter_str);
        let new_ext = expand_mask(&cfg.ext_mask, &stem, &ext, &parent_name, &counter_str);
        let mut combined = if new_ext.is_empty() {
            new_stem
        } else {
            format!("{new_stem}.{new_ext}")
        };

        if !cfg.search_text.is_empty() {
            if let Some(re) = &search_re {
                combined = re
                    .replace_all(&combined, cfg.replace_text.as_str())
                    .into_owned();
            } else if !cfg.use_regex {
                if cfg.case_sensitive {
                    combined = combined.replace(&cfg.search_text, &cfg.replace_text);
                } else if let Some(re) = &literal_ci_re {
                    combined = re
                        .replace_all(&combined, cfg.replace_text.as_str())
                        .into_owned();
                }
            }
        }

        combined = apply_case(&combined, cfg.case_mode);
        let error = if regex_err {
            Some("正则表达式语法无效".to_string())
        } else if combined.is_empty() || combined == "." || combined == ".." {
            Some("目标文件名无效".to_string())
        } else if combined.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) {
            Some("包含非法路径字符".to_string())
        } else {
            None
        };

        let parent = src.parent().unwrap_or_else(|| Path::new("")).to_path_buf();
        *target_counts
            .entry((parent, combined.to_ascii_lowercase()))
            .or_insert(0) += 1;

        let changed = combined != old_name;
        rows.push(MrtPreviewRow {
            source_path: src.clone(),
            old_name,
            new_name: combined,
            changed,
            collision: false,
            error,
        });
    }

    for row in &mut rows {
        if row.error.is_some() {
            continue;
        }
        let parent = row
            .source_path
            .parent()
            .unwrap_or_else(|| Path::new(""))
            .to_path_buf();
        let key = (parent.clone(), row.new_name.to_ascii_lowercase());
        let dup_in_batch = target_counts.get(&key).copied().unwrap_or(0) > 1;
        let dst_path = parent.join(&row.new_name);
        let exists_outside_batch = row.changed && dst_path.exists() && !source_set.contains(&key);
        if dup_in_batch || exists_outside_batch {
            row.collision = true;
            row.error = Some(if dup_in_batch {
                "批次内目标重名冲突".to_string()
            } else {
                "磁盘已存在同名文件".to_string()
            });
        }
    }

    rows
}

/// Executes a validated batch rename safely using two-phase temporary staging so swaps/cycles succeed.
pub fn execute_batch_rename(rows: &[MrtPreviewRow]) -> Result<MrtUndoRecord> {
    if let Some(bad) = rows.iter().find(|r| r.collision || r.error.is_some()) {
        anyhow::bail!(
            "重命名预检未通过（{}）：{}",
            bad.old_name,
            bad.error.as_deref().unwrap_or("重名冲突")
        );
    }

    let pending: Vec<&MrtPreviewRow> = rows.iter().filter(|r| r.changed).collect();
    if pending.is_empty() {
        return Ok(MrtUndoRecord { pairs: Vec::new() });
    }

    let pid = std::process::id();
    let mut staged: Vec<(PathBuf, PathBuf, PathBuf)> = Vec::with_capacity(pending.len());
    for (idx, row) in pending.iter().enumerate() {
        let parent = row
            .source_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let tmp = parent.join(format!(".slufy_mrt_tmp_{pid}_{idx}"));
        let final_dst = parent.join(&row.new_name);
        fs::rename(&row.source_path, &tmp)
            .with_context(|| format!("暂存重命名失败: {}", row.source_path.display()))?;
        staged.push((row.source_path.clone(), tmp, final_dst));
    }

    let mut undo_pairs = Vec::with_capacity(staged.len());
    for (orig, tmp, final_dst) in staged {
        fs::rename(&tmp, &final_dst)
            .with_context(|| format!("写入最终文件名失败: {}", final_dst.display()))?;
        undo_pairs.push((final_dst, orig));
    }

    Ok(MrtUndoRecord { pairs: undo_pairs })
}

/// Undoes the last completed Multi-Rename batch safely using two-phase staging.
pub fn undo_batch_rename(record: &MrtUndoRecord) -> Result<usize> {
    if record.pairs.is_empty() {
        return Ok(0);
    }
    let pid = std::process::id();
    let mut staged = Vec::with_capacity(record.pairs.len());
    for (idx, (cur, orig)) in record.pairs.iter().enumerate() {
        if !cur.exists() {
            continue;
        }
        let parent = cur.parent().unwrap_or_else(|| Path::new("."));
        let tmp = parent.join(format!(".slufy_mrt_undo_{pid}_{idx}"));
        fs::rename(cur, &tmp)?;
        staged.push((tmp, orig.clone()));
    }
    let count = staged.len();
    for (tmp, orig) in staged {
        fs::rename(&tmp, &orig)?;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previews_executes_and_undoes_mrt_with_masks_and_regex() {
        let dir = std::env::temp_dir().join(format!("slufy_mrt_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let a = dir.join("photo one.JPG");
        let b = dir.join("photo two.JPG");
        fs::write(&a, b"a").unwrap();
        fs::write(&b, b"b").unwrap();

        let cfg = MrtConfig {
            name_mask: "[C]_[N]".to_string(),
            ext_mask: "[E]".to_string(),
            search_text: " ".to_string(),
            replace_text: "_".to_string(),
            case_mode: MrtCaseMode::Lowercase,
            counter_start: 1,
            counter_step: 1,
            counter_digits: 2,
            ..Default::default()
        };

        let rows = preview_batch_rename(&[a.clone(), b.clone()], &cfg);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].new_name, "01_photo_one.jpg");
        assert_eq!(rows[1].new_name, "02_photo_two.jpg");
        assert!(!rows[0].collision);

        let undo = execute_batch_rename(&rows).expect("execute rename");
        assert!(dir.join("01_photo_one.jpg").is_file());
        assert!(dir.join("02_photo_two.jpg").is_file());

        let restored = undo_batch_rename(&undo).expect("undo rename");
        assert_eq!(restored, 2);
        assert!(a.is_file());
        assert!(b.is_file());

        // Oversized regexes exceeding the 2 MiB size_limit must fail preview cleanly.
        let huge_cfg = MrtConfig {
            search_text: "x{200000}".to_string(),
            replace_text: "y".to_string(),
            use_regex: true,
            ..Default::default()
        };
        let huge_rows = preview_batch_rename(std::slice::from_ref(&a), &huge_cfg);
        assert!(huge_rows[0].error.is_some());
        assert!(execute_batch_rename(&huge_rows).is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
