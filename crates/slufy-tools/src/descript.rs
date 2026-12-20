use std::{collections::BTreeMap, fs, path::Path};

use anyhow::{Context, Result};

const DESCRIPT_FILE: &str = "descript.ion";

/// Loads `descript.ion` comments for files inside `dir`.
pub fn load_descriptions(dir: &Path) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let path = dir.join(DESCRIPT_FILE);
    let Ok(text) = fs::read_to_string(&path) else {
        return map;
    };
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let parsed = if let Some(rest) = line.strip_prefix('"') {
            rest.split_once("\" ")
                .map(|(name, desc)| (name.to_string(), desc.trim().to_string()))
        } else {
            line.split_once(' ')
                .map(|(name, desc)| (name.to_string(), desc.trim().to_string()))
        };
        if let Some((name, desc)) = parsed
            && !name.is_empty()
            && !desc.is_empty()
        {
            map.insert(name, desc);
        }
    }
    map
}

/// Inserts, updates, or clears a comment in `descript.ion`.
pub fn set_description(dir: &Path, file_name: &str, comment: &str) -> Result<()> {
    let mut map = load_descriptions(dir);
    let clean = comment.replace(['\r', '\n'], " ").trim().to_string();
    if clean.is_empty() {
        map.remove(file_name);
    } else {
        map.insert(file_name.to_string(), clean);
    }

    let path = dir.join(DESCRIPT_FILE);
    if map.is_empty() {
        if path.exists() {
            let _ = fs::remove_file(&path);
        }
        return Ok(());
    }

    let mut out = String::new();
    for (name, desc) in &map {
        if name.contains(' ') {
            out.push_str(&format!("\"{name}\" {desc}\n"));
        } else {
            out.push_str(&format!("{name} {desc}\n"));
        }
    }
    fs::write(&path, out).with_context(|| format!("写入 descript.ion 失败: {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descript_ion_roundtrip_with_spaces() {
        let dir = std::env::temp_dir().join(format!("slufy_desc_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        set_description(&dir, "report.pdf", "季度架构评审报告").unwrap();
        set_description(&dir, "my notes.txt", "包含空格的文件注释").unwrap();

        let loaded = load_descriptions(&dir);
        assert_eq!(
            loaded.get("report.pdf").map(String::as_str),
            Some("季度架构评审报告")
        );
        assert_eq!(
            loaded.get("my notes.txt").map(String::as_str),
            Some("包含空格的文件注释")
        );

        set_description(&dir, "report.pdf", "").unwrap();
        let after = load_descriptions(&dir);
        assert!(!after.contains_key("report.pdf"));
        assert!(after.contains_key("my notes.txt"));

        let _ = fs::remove_dir_all(&dir);
    }
}
