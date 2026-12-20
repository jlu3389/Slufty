use std::{fs, path::Path};

use anyhow::{Context, Result};
use similar::{ChangeTag, TextDiff};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffRowKind {
    Equal,
    Delete,
    Insert,
    Modify,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SideBySideRow {
    pub kind: DiffRowKind,
    pub left_line: Option<usize>,
    pub left_text: String,
    pub right_line: Option<usize>,
    pub right_text: String,
}

#[derive(Debug, Clone)]
pub struct TextDiffResult {
    pub rows: Vec<SideBySideRow>,
    pub added: usize,
    pub removed: usize,
    pub modified: usize,
    pub equal: usize,
    pub truncated: bool,
}

impl TextDiffResult {
    pub fn is_identical(&self) -> bool {
        self.added == 0 && self.removed == 0 && self.modified == 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinaryDiffByte {
    pub offset: usize,
    pub left: Option<u8>,
    pub right: Option<u8>,
}

#[derive(Debug, Clone)]
pub struct BinaryDiffResult {
    pub left_len: usize,
    pub right_len: usize,
    pub diffs: Vec<BinaryDiffByte>,
    pub total_diffs: usize,
    pub identical: bool,
}

const MAX_TEXT_DIFF_BYTES: usize = 2 * 1024 * 1024;
const MAX_BINARY_DIFF_BYTES: usize = 4 * 1024 * 1024;

pub fn compare_text_files(left_path: &Path, right_path: &Path) -> Result<TextDiffResult> {
    let left_raw = fs::read(left_path)
        .with_context(|| format!("读取左侧文件失败: {}", left_path.display()))?;
    let right_raw = fs::read(right_path)
        .with_context(|| format!("读取右侧文件失败: {}", right_path.display()))?;

    let truncated = left_raw.len() > MAX_TEXT_DIFF_BYTES || right_raw.len() > MAX_TEXT_DIFF_BYTES;
    let left_slice = &left_raw[..left_raw.len().min(MAX_TEXT_DIFF_BYTES)];
    let right_slice = &right_raw[..right_raw.len().min(MAX_TEXT_DIFF_BYTES)];

    let left_str = String::from_utf8_lossy(left_slice);
    let right_str = String::from_utf8_lossy(right_slice);

    let diff = TextDiff::from_lines(left_str.as_ref(), right_str.as_ref());
    let mut rows = Vec::new();
    let mut added = 0usize;
    let mut removed = 0usize;
    let mut modified = 0usize;
    let mut equal = 0usize;

    let mut pending_deletes: Vec<(usize, String)> = Vec::new();
    let mut pending_inserts: Vec<(usize, String)> = Vec::new();

    let flush_pending = |deletes: &mut Vec<(usize, String)>,
                         inserts: &mut Vec<(usize, String)>,
                         out: &mut Vec<SideBySideRow>,
                         added: &mut usize,
                         removed: &mut usize,
                         modified: &mut usize| {
        let pair_count = deletes.len().min(inserts.len());
        for idx in 0..pair_count {
            let (l_no, l_txt) = &deletes[idx];
            let (r_no, r_txt) = &inserts[idx];
            out.push(SideBySideRow {
                kind: DiffRowKind::Modify,
                left_line: Some(*l_no),
                left_text: l_txt.clone(),
                right_line: Some(*r_no),
                right_text: r_txt.clone(),
            });
            *modified += 1;
        }
        for (l_no, l_txt) in deletes.drain(..).skip(pair_count) {
            out.push(SideBySideRow {
                kind: DiffRowKind::Delete,
                left_line: Some(l_no),
                left_text: l_txt,
                right_line: None,
                right_text: String::new(),
            });
            *removed += 1;
        }
        for (r_no, r_txt) in inserts.drain(..).skip(pair_count) {
            out.push(SideBySideRow {
                kind: DiffRowKind::Insert,
                left_line: None,
                left_text: String::new(),
                right_line: Some(r_no),
                right_text: r_txt,
            });
            *added += 1;
        }
    };

    for change in diff.iter_all_changes() {
        let clean = change
            .value()
            .trim_end_matches(&['\r', '\n'][..])
            .to_string();
        match change.tag() {
            ChangeTag::Delete => {
                let ln = change.old_index().map(|i| i + 1).unwrap_or(0);
                pending_deletes.push((ln, clean));
            }
            ChangeTag::Insert => {
                let ln = change.new_index().map(|i| i + 1).unwrap_or(0);
                pending_inserts.push((ln, clean));
            }
            ChangeTag::Equal => {
                flush_pending(
                    &mut pending_deletes,
                    &mut pending_inserts,
                    &mut rows,
                    &mut added,
                    &mut removed,
                    &mut modified,
                );
                let l_no = change.old_index().map(|i| i + 1);
                let r_no = change.new_index().map(|i| i + 1);
                rows.push(SideBySideRow {
                    kind: DiffRowKind::Equal,
                    left_line: l_no,
                    left_text: clean.clone(),
                    right_line: r_no,
                    right_text: clean,
                });
                equal += 1;
            }
        }
    }
    flush_pending(
        &mut pending_deletes,
        &mut pending_inserts,
        &mut rows,
        &mut added,
        &mut removed,
        &mut modified,
    );

    Ok(TextDiffResult {
        rows,
        added,
        removed,
        modified,
        equal,
        truncated,
    })
}

pub fn compare_binary_files(
    left_path: &Path,
    right_path: &Path,
    max_diffs: usize,
) -> Result<BinaryDiffResult> {
    let left_raw = fs::read(left_path)
        .with_context(|| format!("读取左侧文件失败: {}", left_path.display()))?;
    let right_raw = fs::read(right_path)
        .with_context(|| format!("读取右侧文件失败: {}", right_path.display()))?;

    let left_len = left_raw.len();
    let right_len = right_raw.len();
    let scan_len = left_len.max(right_len).min(MAX_BINARY_DIFF_BYTES);
    let mut diffs = Vec::new();
    let mut total_diffs = 0usize;

    for offset in 0..scan_len {
        let lb = left_raw.get(offset).copied();
        let rb = right_raw.get(offset).copied();
        if lb != rb {
            total_diffs += 1;
            if diffs.len() < max_diffs {
                diffs.push(BinaryDiffByte {
                    offset,
                    left: lb,
                    right: rb,
                });
            }
        }
    }

    let identical = total_diffs == 0 && left_len == right_len;
    Ok(BinaryDiffResult {
        left_len,
        right_len,
        diffs,
        total_diffs,
        identical,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_and_binary_diff_detect_changes() {
        let dir = std::env::temp_dir().join(format!("slufy_diff_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.txt");
        let b = dir.join("b.txt");
        fs::write(&a, "line1\nold_val\nline3\n").unwrap();
        fs::write(&b, "line1\nnew_val\nline3\nextra\n").unwrap();

        let td = compare_text_files(&a, &b).unwrap();
        assert!(!td.is_identical());
        assert_eq!(td.modified, 1);
        assert_eq!(td.added, 1);
        assert_eq!(td.equal, 2);

        let bd = compare_binary_files(&a, &b, 16).unwrap();
        assert!(!bd.identical);
        assert!(bd.total_diffs >= 3);

        let _ = fs::remove_dir_all(&dir);
    }
}
