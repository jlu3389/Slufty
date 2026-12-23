use std::{collections::BTreeMap, path::PathBuf};

use crate::{HotlistEntry, SavedTab, SlufyConfig, ThemePreference};

#[derive(Debug, Clone, Default)]
pub struct WincmdImportReport {
    pub left_tabs_imported: usize,
    pub right_tabs_imported: usize,
    pub hotlist_imported: usize,
    pub editor_imported: bool,
    pub ignored_external_editor: Option<String>,
    pub theme_imported: bool,
}

/// Losslessly imports common paths, tabs, Directory Hotlist (`[DirMenu]`), editor,
/// hidden-file flag, and dark-mode setting from a Total Commander `wincmd.ini` file.
pub fn import_wincmd_ini(ini_content: &str, cfg: &mut SlufyConfig) -> WincmdImportReport {
    let mut report = WincmdImportReport::default();
    let mut section = String::new();
    let mut dir_menus: BTreeMap<usize, String> = BTreeMap::new();
    let mut dir_cmds: BTreeMap<usize, String> = BTreeMap::new();
    let mut dir_paths: BTreeMap<usize, String> = BTreeMap::new();
    let mut left_tab_map: BTreeMap<usize, SavedTab> = BTreeMap::new();
    let mut right_tab_map: BTreeMap<usize, SavedTab> = BTreeMap::new();

    for raw_line in ini_content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim();

        match section.as_str() {
            "configuration" => match key.as_str() {
                "editor" if !val.is_empty() => {
                    // Never silently overwrite `cfg.editor_command` from external INI files;
                    // surface it on the report so the caller/UI can notify the user safely.
                    report.ignored_external_editor = Some(val.to_string());
                }
                "showhiddensystem" => {
                    cfg.show_hidden_default = val == "1" || val.eq_ignore_ascii_case("true");
                }
                "darkmode" => {
                    cfg.theme = match val {
                        "1" => ThemePreference::System,
                        "2" => ThemePreference::Dark,
                        "0" => ThemePreference::Light,
                        _ => cfg.theme,
                    };
                    report.theme_imported = true;
                }
                _ => {}
            },
            "left" if key == "path" && !val.is_empty() => {
                if cfg.left_tabs.is_empty() {
                    cfg.left_tabs.push(SavedTab::simple(PathBuf::from(val)));
                    report.left_tabs_imported += 1;
                }
            }
            "right" if key == "path" && !val.is_empty() => {
                if cfg.right_tabs.is_empty() {
                    cfg.right_tabs.push(SavedTab::simple(PathBuf::from(val)));
                    report.right_tabs_imported += 1;
                }
            }
            "dirmenu" => {
                if let Some(num) = key
                    .strip_prefix("menu")
                    .and_then(|s| s.parse::<usize>().ok())
                {
                    dir_menus.insert(num, val.to_string());
                } else if let Some(num) = key
                    .strip_prefix("cmd")
                    .and_then(|s| s.parse::<usize>().ok())
                {
                    dir_cmds.insert(num, val.to_string());
                } else if let Some(num) = key
                    .strip_prefix("path")
                    .and_then(|s| s.parse::<usize>().ok())
                {
                    dir_paths.insert(num, val.to_string());
                }
            }
            "lefttabs" | "righttabs" => {
                let target_map = if section == "lefttabs" {
                    &mut left_tab_map
                } else {
                    &mut right_tab_map
                };
                if let Some((idx_str, field)) = key.split_once('_')
                    && let Ok(idx) = idx_str.parse::<usize>()
                {
                    let entry = target_map
                        .entry(idx)
                        .or_insert_with(|| SavedTab::simple(PathBuf::new()));
                    match field {
                        "path" => entry.path = PathBuf::from(val),
                        "caption" if !val.is_empty() => entry.custom_title = Some(val.to_string()),
                        "options" => {
                            // In wincmd.ini, options pipe segments end with lock flags (1 = locked, 2 = locked with dir changes).
                            let parts: Vec<&str> = val.split('|').collect();
                            if parts.last().is_some_and(|p| *p == "1" || *p == "2") {
                                entry.locked = true;
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    for (idx, title) in dir_menus {
        if title == "-" || title.starts_with('-') {
            continue;
        }
        let Some(cmd) = dir_cmds.get(&idx) else {
            continue;
        };
        let path_str = cmd
            .strip_prefix("cd ")
            .or_else(|| cmd.strip_prefix("CD "))
            .map(str::trim)
            .unwrap_or("");
        if path_str.is_empty() {
            continue;
        }
        let clean_path = PathBuf::from(path_str.trim_matches('"'));
        let target_path = dir_paths
            .get(&idx)
            .map(|p| PathBuf::from(p.trim_matches('"')));
        if !cfg.hotlist.iter().any(|h| h.path == clean_path) {
            cfg.hotlist.push(HotlistEntry {
                label: title,
                path: clean_path,
                target_path,
            });
            report.hotlist_imported += 1;
        }
    }

    let extra_left: Vec<SavedTab> = left_tab_map
        .into_values()
        .filter(|t| !t.path.as_os_str().is_empty())
        .map(|mut t| {
            if t.locked {
                t.locked_root = Some(t.path.clone());
            }
            t
        })
        .collect();
    if !extra_left.is_empty() {
        report.left_tabs_imported = extra_left.len();
        cfg.left_tabs = extra_left;
    }

    let extra_right: Vec<SavedTab> = right_tab_map
        .into_values()
        .filter(|t| !t.path.as_os_str().is_empty())
        .map(|mut t| {
            if t.locked {
                t.locked_root = Some(t.path.clone());
            }
            t
        })
        .collect();
    if !extra_right.is_empty() {
        report.right_tabs_imported = extra_right.len();
        cfg.right_tabs = extra_right;
    }

    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_wincmd_ini_hotlist_tabs_and_editor() {
        let sample = r#"
[Configuration]
Editor=code --wait
ShowHiddenSystem=1
DarkMode=2

[left]
path=C:\Projects\

[right]
path=D:\Releases\

[DirMenu]
menu1=Rust Workspace
cmd1=cd C:\Workspace\Rust
path1=D:\Builds
menu2=-
menu3=Docs
cmd3=cd "C:\My Docs"

[lefttabs]
0_path=C:\Workspace\Slufy
0_caption=Slufy
0_options=1|0|0|0|0|0|1
1_path=C:\Workspace\Scratch
1_options=1|0|0|0|0|0|0
"#;
        let mut cfg = SlufyConfig {
            hotlist: Vec::new(),
            ..Default::default()
        };
        let report = import_wincmd_ini(sample, &mut cfg);
        assert!(!report.editor_imported);
        assert_eq!(
            report.ignored_external_editor.as_deref(),
            Some("code --wait")
        );
        assert_eq!(cfg.editor_command, None);
        assert!(report.theme_imported);
        assert_eq!(cfg.theme, ThemePreference::Dark);
        assert_eq!(report.hotlist_imported, 2);
        assert_eq!(cfg.hotlist[0].label, "Rust Workspace");
        assert_eq!(cfg.hotlist[0].path, PathBuf::from("C:\\Workspace\\Rust"));
        assert_eq!(
            cfg.hotlist[0].target_path,
            Some(PathBuf::from("D:\\Builds"))
        );
        assert_eq!(cfg.hotlist[1].path, PathBuf::from("C:\\My Docs"));
        assert_eq!(report.left_tabs_imported, 2);
        assert!(cfg.left_tabs[0].locked);
        assert_eq!(cfg.left_tabs[0].custom_title.as_deref(), Some("Slufy"));
        assert!(!cfg.left_tabs[1].locked);
    }
}
