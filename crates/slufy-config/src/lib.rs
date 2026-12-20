pub mod macros;
pub mod wincmd_import;

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

pub use macros::{MacroContext, expand_command_macros, quote_shell_arg};
pub use wincmd_import::{WincmdImportReport, import_wincmd_ini};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SavedSortColumn {
    #[default]
    Name,
    Ext,
    Size,
    Modified,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedTab {
    pub path: PathBuf,
    #[serde(default)]
    pub custom_title: Option<String>,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub locked_root: Option<PathBuf>,
    #[serde(default)]
    pub sort_col: SavedSortColumn,
    #[serde(default = "default_true")]
    pub sort_asc: bool,
    #[serde(default = "default_true")]
    pub show_hidden: bool,
}

impl SavedTab {
    pub fn simple(path: PathBuf) -> Self {
        Self {
            path,
            custom_title: None,
            locked: false,
            locked_root: None,
            sort_col: SavedSortColumn::Name,
            sort_asc: true,
            show_hidden: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotlistEntry {
    pub label: String,
    pub path: PathBuf,
    #[serde(default)]
    pub target_path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowGeometry {
    #[serde(default = "default_win_w")]
    pub width: f32,
    #[serde(default = "default_win_h")]
    pub height: f32,
    #[serde(default)]
    pub x: Option<f32>,
    #[serde(default)]
    pub y: Option<f32>,
    #[serde(default)]
    pub maximized: bool,
}

impl Default for WindowGeometry {
    fn default() -> Self {
        Self {
            width: default_win_w(),
            height: default_win_h(),
            x: None,
            y: None,
            maximized: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SlufyConfig {
    #[serde(default)]
    pub theme: ThemePreference,
    #[serde(default)]
    pub vertical_split: bool,
    #[serde(default = "default_split_ratio")]
    pub split_ratio: f32,
    #[serde(default = "default_true")]
    pub show_hidden_default: bool,
    #[serde(default = "default_true")]
    pub show_command_bar: bool,
    #[serde(default)]
    pub editor_command: Option<String>,
    #[serde(default)]
    pub window: WindowGeometry,
    #[serde(default)]
    pub left_tabs: Vec<SavedTab>,
    #[serde(default)]
    pub left_active_tab: usize,
    #[serde(default)]
    pub right_tabs: Vec<SavedTab>,
    #[serde(default)]
    pub right_active_tab: usize,
    #[serde(default)]
    pub hotlist: Vec<HotlistEntry>,
    #[serde(default)]
    pub command_history: Vec<String>,
    #[serde(default)]
    pub recent_dirs: Vec<PathBuf>,
    #[serde(default)]
    pub ignore_patterns: Vec<String>,
    #[serde(default)]
    pub show_dir_tree: bool,
    #[serde(default)]
    pub thumbnail_mode: bool,
    #[serde(default)]
    pub custom_shortcuts: BTreeMap<String, String>,
    #[serde(default)]
    pub file_associations: BTreeMap<String, String>,
    #[serde(default = "default_locale")]
    pub locale: String,
}

impl Default for SlufyConfig {
    fn default() -> Self {
        Self {
            theme: ThemePreference::Dark,
            vertical_split: false,
            split_ratio: default_split_ratio(),
            show_hidden_default: true,
            show_command_bar: true,
            editor_command: None,
            window: WindowGeometry::default(),
            left_tabs: Vec::new(),
            left_active_tab: 0,
            right_tabs: Vec::new(),
            right_active_tab: 0,
            hotlist: default_hotlist(),
            command_history: Vec::new(),
            recent_dirs: Vec::new(),
            ignore_patterns: vec![
                ".git".to_string(),
                "target".to_string(),
                "node_modules".to_string(),
            ],
            show_dir_tree: false,
            thumbnail_mode: false,
            custom_shortcuts: BTreeMap::new(),
            file_associations: BTreeMap::new(),
            locale: default_locale(),
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_win_w() -> f32 {
    1360.0
}

fn default_win_h() -> f32 {
    840.0
}

fn default_split_ratio() -> f32 {
    0.5
}

fn default_locale() -> String {
    "zh-CN".to_string()
}

pub fn default_config_path() -> PathBuf {
    if let Ok(custom) = std::env::var("SLUFY_CONFIG_PATH") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("Slufy").join("config.toml");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("Slufy")
                .join("config.toml");
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            return PathBuf::from(xdg).join("slufy").join("config.toml");
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join(".config")
                .join("slufy")
                .join("config.toml");
        }
    }
    PathBuf::from("slufy-config.toml")
}

pub fn user_home_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("USERPROFILE").map(PathBuf::from)
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::env::var_os("HOME").map(PathBuf::from)
    }
}

pub fn default_hotlist() -> Vec<HotlistEntry> {
    let mut entries = Vec::new();
    if let Some(home) = user_home_dir() {
        entries.push(HotlistEntry {
            label: "用户主目录 (Home)".to_string(),
            path: home.clone(),
            target_path: None,
        });
        for (label, sub) in [
            ("桌面 (Desktop)", "Desktop"),
            ("下载 (Downloads)", "Downloads"),
            ("文档 (Documents)", "Documents"),
        ] {
            let p = home.join(sub);
            if p.is_dir() {
                entries.push(HotlistEntry {
                    label: label.to_string(),
                    path: p,
                    target_path: None,
                });
            }
        }
    }
    entries
}

impl SlufyConfig {
    pub fn load_or_default(path: &Path) -> Self {
        Self::load_from_path(path).unwrap_or_default()
    }

    pub fn load_from_path(path: &Path) -> Result<Self> {
        let content = fs::read_to_string(path)
            .with_context(|| format!("读取配置文件失败: {}", path.display()))?;
        let mut cfg: Self = toml::from_str(&content)
            .with_context(|| format!("解析 TOML 配置失败: {}", path.display()))?;
        if cfg.hotlist.is_empty() {
            cfg.hotlist = default_hotlist();
        }
        Ok(cfg)
    }

    /// Saves atomically via temporary file + rename so partial writes never corrupt config.
    pub fn save_to_path(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("创建配置目录失败: {}", parent.display()))?;
        }
        let body = toml::to_string_pretty(self).context("序列化配置为 TOML 失败")?;
        let tmp_name = format!(
            ".{}.tmp.{}",
            path.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("config.toml"),
            std::process::id()
        );
        let tmp_path = path.with_file_name(tmp_name);
        fs::write(&tmp_path, body)
            .with_context(|| format!("写入临时配置文件失败: {}", tmp_path.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let _ = fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600));
        }
        if path.exists() {
            let _ = fs::remove_file(path);
        }
        fs::rename(&tmp_path, path)
            .with_context(|| format!("保存配置文件失败: {}", path.display()))?;
        Ok(())
    }

    pub fn push_recent_dir(&mut self, dir: PathBuf) {
        self.recent_dirs.retain(|p| p != &dir);
        self.recent_dirs.insert(0, dir);
        self.recent_dirs.truncate(32);
    }

    pub fn push_command_history(&mut self, cmd: String) {
        let trimmed = cmd.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        self.command_history.retain(|c| c != &trimmed);
        self.command_history.insert(0, trimmed);
        self.command_history.truncate(50);
    }

    pub fn add_hotlist_entry(&mut self, label: String, path: PathBuf) -> bool {
        if self.hotlist.iter().any(|e| e.path == path) {
            return false;
        }
        self.hotlist.push(HotlistEntry {
            label,
            path,
            target_path: None,
        });
        true
    }

    pub fn remove_hotlist_at(&mut self, index: usize) {
        if index < self.hotlist.len() {
            self.hotlist.remove(index);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_config_atomically() {
        let dir = std::env::temp_dir().join(format!("slufy_cfg_test_{}", std::process::id()));
        let cfg_path = dir.join("config.toml");

        let mut cfg = SlufyConfig {
            theme: ThemePreference::Light,
            vertical_split: true,
            editor_command: Some("code --wait".to_string()),
            left_tabs: vec![SavedTab {
                path: PathBuf::from("C:\\Workspace\\Project"),
                custom_title: Some("工程根目录".to_string()),
                locked: true,
                locked_root: Some(PathBuf::from("C:\\Workspace\\Project")),
                sort_col: SavedSortColumn::Modified,
                sort_asc: false,
                show_hidden: true,
            }],
            ..Default::default()
        };
        cfg.push_recent_dir(PathBuf::from("C:\\Workspace\\Alpha"));
        cfg.push_recent_dir(PathBuf::from("C:\\Workspace\\Beta"));
        cfg.push_command_history("git status".to_string());

        cfg.save_to_path(&cfg_path).expect("save config");
        let loaded = SlufyConfig::load_from_path(&cfg_path).expect("load config");
        assert_eq!(loaded.theme, ThemePreference::Light);
        assert!(loaded.vertical_split);
        assert_eq!(loaded.editor_command.as_deref(), Some("code --wait"));
        assert_eq!(loaded.left_tabs.len(), 1);
        assert!(loaded.left_tabs[0].locked);
        assert_eq!(
            loaded.left_tabs[0].custom_title.as_deref(),
            Some("工程根目录")
        );
        assert_eq!(loaded.recent_dirs[0], PathBuf::from("C:\\Workspace\\Beta"));
        assert_eq!(loaded.command_history[0], "git status");

        let _ = fs::remove_dir_all(&dir);
    }
}
