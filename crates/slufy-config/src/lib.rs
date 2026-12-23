pub mod macros;
pub mod wincmd_import;

use std::{
    collections::BTreeMap,
    fs,
    io::Write as _,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

pub use macros::{MacroContext, expand_command_argv, expand_command_macros, quote_shell_arg};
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RowDensity {
    Compact,
    #[default]
    Standard,
    Relaxed,
}

impl RowDensity {
    pub const fn row_height_px(self) -> f32 {
        match self {
            Self::Compact => 24.0,
            Self::Standard => 30.0,
            Self::Relaxed => 36.0,
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Compact => Self::Standard,
            Self::Standard => Self::Relaxed,
            Self::Relaxed => Self::Compact,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SizeUnit {
    #[default]
    Binary,
    Decimal,
    ExactBytes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DateFormat {
    #[default]
    Relative,
    Iso,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupDirPolicy {
    #[default]
    RestoreSession,
    FixedDirs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DefaultConflictPolicy {
    #[default]
    Ask,
    Skip,
    OverwriteOlder,
    AutoRename,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterMatchMode {
    #[default]
    Fuzzy,
    Substring,
    Wildcard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchiveDefaultFormat {
    #[default]
    Zip,
    SevenZ,
    TarZst,
}

impl ArchiveDefaultFormat {
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Zip => "zip",
            Self::SevenZ => "7z",
            Self::TarZst => "tar.zst",
        }
    }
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
    #[serde(default)]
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
    #[serde(default)]
    pub startup_policy: StartupDirPolicy,
    #[serde(default)]
    pub default_left_dir: Option<PathBuf>,
    #[serde(default)]
    pub default_right_dir: Option<PathBuf>,
    #[serde(default)]
    pub single_instance_default: bool,
    #[serde(default = "default_true")]
    pub auto_save_session: bool,
    #[serde(default)]
    pub row_density: RowDensity,
    #[serde(default)]
    pub size_unit: SizeUnit,
    #[serde(default)]
    pub date_format: DateFormat,
    #[serde(default = "default_true")]
    pub show_unified_sidebar: bool,
    #[serde(default)]
    pub hide_single_tab: bool,
    #[serde(default = "default_true")]
    pub show_fn_key_bar: bool,
    #[serde(default)]
    pub show_perf_metrics: bool,
    #[serde(default = "default_true")]
    pub dirs_first: bool,
    #[serde(default = "default_true")]
    pub natural_sort: bool,
    #[serde(default)]
    pub single_click_open: bool,
    #[serde(default)]
    pub filter_match_mode: FilterMatchMode,
    #[serde(default = "default_true")]
    pub locked_tab_auto_return_root: bool,
    #[serde(default = "default_true")]
    pub confirm_copy_move: bool,
    #[serde(default = "default_true")]
    pub confirm_trash_delete: bool,
    #[serde(default)]
    pub default_conflict_policy: DefaultConflictPolicy,
    #[serde(default)]
    pub verify_hash_after_copy: bool,
    #[serde(default = "default_true")]
    pub viewer_word_wrap: bool,
    #[serde(default = "default_viewer_max_preview_mb")]
    pub viewer_max_preview_mb: u32,
    #[serde(default = "default_viewer_encoding_fallback")]
    pub viewer_encoding_fallback: String,
    #[serde(default)]
    pub terminal_command: Option<String>,
    #[serde(default)]
    pub diff_command: Option<String>,
    #[serde(default = "default_true")]
    pub ftp_passive_default: bool,
    #[serde(default = "default_ftp_timeout_secs")]
    pub ftp_timeout_secs: u32,
    #[serde(default = "default_transfer_max_concurrent")]
    pub transfer_max_concurrent: u8,
    #[serde(default)]
    pub transfer_speed_limit_kbps: u32,
    #[serde(default)]
    pub archive_default_format: ArchiveDefaultFormat,
}

impl Default for SlufyConfig {
    fn default() -> Self {
        Self {
            theme: ThemePreference::Dark,
            vertical_split: false,
            split_ratio: default_split_ratio(),
            show_hidden_default: true,
            show_command_bar: false,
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
            startup_policy: StartupDirPolicy::RestoreSession,
            default_left_dir: None,
            default_right_dir: None,
            single_instance_default: false,
            auto_save_session: true,
            row_density: RowDensity::Standard,
            size_unit: SizeUnit::Binary,
            date_format: DateFormat::Relative,
            show_unified_sidebar: true,
            hide_single_tab: false,
            show_fn_key_bar: true,
            show_perf_metrics: false,
            dirs_first: true,
            natural_sort: true,
            single_click_open: false,
            filter_match_mode: FilterMatchMode::Fuzzy,
            locked_tab_auto_return_root: true,
            confirm_copy_move: true,
            confirm_trash_delete: true,
            default_conflict_policy: DefaultConflictPolicy::Ask,
            verify_hash_after_copy: false,
            viewer_word_wrap: true,
            viewer_max_preview_mb: default_viewer_max_preview_mb(),
            viewer_encoding_fallback: default_viewer_encoding_fallback(),
            terminal_command: None,
            diff_command: None,
            ftp_passive_default: true,
            ftp_timeout_secs: default_ftp_timeout_secs(),
            transfer_max_concurrent: default_transfer_max_concurrent(),
            transfer_speed_limit_kbps: 0,
            archive_default_format: ArchiveDefaultFormat::Zip,
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_viewer_max_preview_mb() -> u32 {
    64
}

fn default_viewer_encoding_fallback() -> String {
    "GBK".to_string()
}

fn default_ftp_timeout_secs() -> u32 {
    30
}

fn default_transfer_max_concurrent() -> u8 {
    2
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
    std::env::temp_dir().join("slufy").join("config.toml")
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
    /// Clamps numeric settings to safe operational ranges and resets any non-finite
    /// (`NaN`, `inf`, `-inf`) floating-point geometry fields to defaults.
    pub fn sanitize(&mut self) {
        if !self.window.width.is_finite() {
            self.window.width = default_win_w();
        }
        self.window.width = self.window.width.clamp(640.0, 7680.0);

        if !self.window.height.is_finite() {
            self.window.height = default_win_h();
        }
        self.window.height = self.window.height.clamp(480.0, 4320.0);

        self.window.x = self
            .window
            .x
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(-16_000.0, 16_000.0));
        self.window.y = self
            .window
            .y
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(-16_000.0, 16_000.0));

        if !self.split_ratio.is_finite() {
            self.split_ratio = default_split_ratio();
        }
        self.split_ratio = self.split_ratio.clamp(0.15, 0.85);

        self.viewer_max_preview_mb = self.viewer_max_preview_mb.clamp(1, 512);
        self.ftp_timeout_secs = self.ftp_timeout_secs.clamp(1, 300);
        self.transfer_max_concurrent = self.transfer_max_concurrent.clamp(1, 16);
        self.transfer_speed_limit_kbps = self.transfer_speed_limit_kbps.clamp(0, 10_000_000);

        if self.left_tabs.is_empty() {
            self.left_active_tab = 0;
        } else if self.left_active_tab >= self.left_tabs.len() {
            self.left_active_tab = self.left_tabs.len() - 1;
        }
        if self.right_tabs.is_empty() {
            self.right_active_tab = 0;
        } else if self.right_active_tab >= self.right_tabs.len() {
            self.right_active_tab = self.right_tabs.len() - 1;
        }
    }

    pub fn load_or_default(path: &Path) -> Self {
        let mut cfg = Self::load_from_path(path).unwrap_or_default();
        cfg.sanitize();
        cfg
    }

    pub fn load_from_path(path: &Path) -> Result<Self> {
        let content = fs::read_to_string(path)
            .with_context(|| format!("读取配置文件失败: {}", path.display()))?;
        let mut cfg: Self = toml::from_str(&content)
            .with_context(|| format!("解析 TOML 配置失败: {}", path.display()))?;
        if cfg.hotlist.is_empty() {
            cfg.hotlist = default_hotlist();
        }
        cfg.sanitize();
        Ok(cfg)
    }

    /// Saves atomically via `create_new` (`0o600` on Unix) temporary file + `sync_all` + `rename`
    /// so partial writes never corrupt config and world-readable / symlink race windows cannot occur.
    pub fn save_to_path(&self, path: &Path) -> Result<()> {
        static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)
                .with_context(|| format!("创建配置目录失败: {}", parent.display()))?;
        }
        let mut clean = self.clone();
        clean.sanitize();
        let body = toml::to_string_pretty(&clean).context("序列化配置为 TOML 失败")?;
        let base_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("config.toml");

        let mut tmp_file_and_path = None;
        let mut last_open_err = None;
        for _ in 0..8 {
            let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let tmp_name = format!(".{base_name}.tmp.{}.{seq}", std::process::id());
            let candidate = path.with_file_name(tmp_name);
            let mut opts = fs::OpenOptions::new();
            opts.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt as _;
                opts.mode(0o600);
            }
            match opts.open(&candidate) {
                Ok(file) => {
                    tmp_file_and_path = Some((file, candidate));
                    break;
                }
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                    last_open_err = Some(err);
                }
                Err(err) => {
                    return Err(err)
                        .with_context(|| format!("创建临时配置文件失败: {}", candidate.display()));
                }
            }
        }

        let (mut file, tmp_path) = match tmp_file_and_path {
            Some(pair) => pair,
            None => {
                return Err(anyhow::Error::new(
                    last_open_err.unwrap_or_else(|| std::io::Error::other("tmp path collision")),
                )
                .context("创建唯一临时配置文件失败"));
            }
        };

        let write_res = (|| -> Result<()> {
            file.write_all(body.as_bytes())
                .with_context(|| format!("写入临时配置文件失败: {}", tmp_path.display()))?;
            file.sync_all()
                .with_context(|| format!("同步临时配置文件失败: {}", tmp_path.display()))?;
            drop(file);
            fs::rename(&tmp_path, path)
                .with_context(|| format!("原子替换配置文件失败: {}", path.display()))?;
            Ok(())
        })();

        if write_res.is_err() {
            let _ = fs::remove_file(&tmp_path);
        }
        write_res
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

    /// Normalizes a file extension key by trimming whitespace, stripping leading `.`,
    /// and converting to lowercase (e.g. `".PDF"` -> `"pdf"`).
    pub fn normalize_ext(ext: &str) -> String {
        ext.trim().trim_start_matches('.').to_ascii_lowercase()
    }

    /// Looks up a configured external command for `ext` (case-insensitive, ignoring leading `.`).
    pub fn file_association_for_ext(&self, ext: &str) -> Option<&str> {
        let needle = Self::normalize_ext(ext);
        if needle.is_empty() {
            return None;
        }
        if let Some(cmd) = self.file_associations.get(&needle) {
            let trimmed = cmd.trim();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
        self.file_associations.iter().find_map(|(k, v)| {
            let trimmed = v.trim();
            (!trimmed.is_empty() && Self::normalize_ext(k) == needle).then_some(trimmed)
        })
    }

    /// Looks up a configured external command for `path`'s file extension.
    pub fn file_association_for_path(&self, path: &Path) -> Option<&str> {
        let ext = path.extension()?.to_str()?;
        self.file_association_for_ext(ext)
    }

    /// Inserts or updates a file extension association (stored normalized without leading `.`).
    /// Returns `false` if `ext` or `command` is empty after trimming.
    pub fn set_file_association(&mut self, ext: &str, command: impl Into<String>) -> bool {
        let key = Self::normalize_ext(ext);
        let cmd = command.into().trim().to_string();
        if key.is_empty() || cmd.is_empty() {
            return false;
        }
        self.file_associations
            .retain(|existing, _| Self::normalize_ext(existing) != key);
        self.file_associations.insert(key, cmd);
        true
    }

    /// Removes any file extension association matching `ext` (case-insensitive, ignoring leading `.`).
    pub fn remove_file_association(&mut self, ext: &str) -> bool {
        let needle = Self::normalize_ext(ext);
        if needle.is_empty() {
            return false;
        }
        let before = self.file_associations.len();
        self.file_associations
            .retain(|existing, _| Self::normalize_ext(existing) != needle);
        self.file_associations.len() != before
    }

    /// Gets the custom shortcut override for a command `code` (e.g. `"cm_Copy"`).
    /// Note: `Some("")` indicates an explicitly unbound command.
    pub fn custom_shortcut(&self, code: &str) -> Option<&str> {
        self.custom_shortcuts.get(code.trim()).map(String::as_str)
    }

    /// Sets a custom shortcut override for a command `code` (pass `""` to unbind).
    pub fn set_custom_shortcut(&mut self, code: &str, chord: impl Into<String>) {
        let key = code.trim();
        if key.is_empty() {
            return;
        }
        let val = chord.into().trim().to_string();
        self.custom_shortcuts.insert(key.to_string(), val);
    }

    /// Removes any custom shortcut override for a command `code`, restoring its default shortcut.
    pub fn remove_custom_shortcut(&mut self, code: &str) -> Option<String> {
        self.custom_shortcuts.remove(code.trim())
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
        assert!(!loaded.show_command_bar);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_minimal_toml_deserializes_with_modern_defaults() {
        let minimal = r#"theme = "system""#;
        let cfg: SlufyConfig = toml::from_str(minimal).expect("parse minimal toml");
        assert_eq!(cfg.theme, ThemePreference::System);
        assert!(!cfg.show_command_bar);
        assert_eq!(cfg.startup_policy, StartupDirPolicy::RestoreSession);
        assert_eq!(cfg.default_left_dir, None);
        assert_eq!(cfg.default_right_dir, None);
        assert!(!cfg.single_instance_default);
        assert!(cfg.auto_save_session);
        assert_eq!(cfg.row_density, RowDensity::Standard);
        assert_eq!(cfg.row_density.row_height_px(), 30.0);
        assert_eq!(RowDensity::Compact.row_height_px(), 24.0);
        assert_eq!(RowDensity::Relaxed.row_height_px(), 36.0);
        assert_eq!(cfg.size_unit, SizeUnit::Binary);
        assert_eq!(cfg.date_format, DateFormat::Relative);
        assert!(cfg.show_unified_sidebar);
        assert!(!cfg.hide_single_tab);
        assert!(cfg.show_fn_key_bar);
        assert!(!cfg.show_perf_metrics);
        assert!(cfg.dirs_first);
        assert!(cfg.natural_sort);
        assert!(!cfg.single_click_open);
        assert_eq!(cfg.filter_match_mode, FilterMatchMode::Fuzzy);
        assert!(cfg.locked_tab_auto_return_root);
        assert!(cfg.confirm_copy_move);
        assert!(cfg.confirm_trash_delete);
        assert_eq!(cfg.default_conflict_policy, DefaultConflictPolicy::Ask);
        assert!(!cfg.verify_hash_after_copy);
        assert!(cfg.viewer_word_wrap);
        assert_eq!(cfg.viewer_max_preview_mb, 64);
        assert_eq!(cfg.viewer_encoding_fallback, "GBK");
        assert_eq!(cfg.terminal_command, None);
        assert_eq!(cfg.diff_command, None);
        assert!(cfg.ftp_passive_default);
        assert_eq!(cfg.ftp_timeout_secs, 30);
        assert_eq!(cfg.transfer_max_concurrent, 2);
        assert_eq!(cfg.transfer_speed_limit_kbps, 0);
        assert_eq!(cfg.archive_default_format, ArchiveDefaultFormat::Zip);
    }

    #[test]
    fn snake_case_enums_and_association_and_shortcut_helpers_work() {
        let mut cfg = SlufyConfig {
            row_density: RowDensity::Compact,
            size_unit: SizeUnit::ExactBytes,
            date_format: DateFormat::Iso,
            startup_policy: StartupDirPolicy::FixedDirs,
            default_conflict_policy: DefaultConflictPolicy::OverwriteOlder,
            filter_match_mode: FilterMatchMode::Wildcard,
            archive_default_format: ArchiveDefaultFormat::TarZst,
            ..Default::default()
        };

        assert!(cfg.set_file_association(".PDF", "sumatrapdf %P%N"));
        assert_eq!(cfg.file_association_for_ext("pdf"), Some("sumatrapdf %P%N"));
        assert_eq!(
            cfg.file_association_for_ext(".Pdf"),
            Some("sumatrapdf %P%N")
        );
        assert_eq!(
            cfg.file_association_for_path(Path::new("report.PDF")),
            Some("sumatrapdf %P%N")
        );
        assert!(cfg.remove_file_association(".pdf"));
        assert_eq!(cfg.file_association_for_ext("pdf"), None);

        cfg.set_custom_shortcut("cm_Copy", "Ctrl+Shift+Y");
        assert_eq!(cfg.custom_shortcut("cm_Copy"), Some("Ctrl+Shift+Y"));
        cfg.set_custom_shortcut("cm_Copy", "");
        assert_eq!(cfg.custom_shortcut("cm_Copy"), Some(""));
        assert_eq!(cfg.remove_custom_shortcut("cm_Copy"), Some(String::new()));
        assert_eq!(cfg.custom_shortcut("cm_Copy"), None);

        let encoded = toml::to_string(&cfg).expect("serialize toml");
        assert!(encoded.contains("row_density = \"compact\""));
        assert!(encoded.contains("size_unit = \"exact_bytes\""));
        assert!(encoded.contains("date_format = \"iso\""));
        assert!(encoded.contains("startup_policy = \"fixed_dirs\""));
        assert!(encoded.contains("default_conflict_policy = \"overwrite_older\""));
        assert!(encoded.contains("filter_match_mode = \"wildcard\""));
        assert!(encoded.contains("archive_default_format = \"tar_zst\""));
    }

    #[test]
    fn sanitize_resets_nan_inf_and_clamps_out_of_range_values() {
        let malicious_toml = r#"
split_ratio = nan
viewer_max_preview_mb = 999999
ftp_timeout_secs = 0
transfer_max_concurrent = 250
transfer_speed_limit_kbps = 999999999
left_active_tab = 42

[window]
width = nan
height = inf
x = -inf
y = 999999.0
"#;
        let dir =
            std::env::temp_dir().join(format!("slufy_cfg_sanitize_test_{}", std::process::id()));
        let cfg_path = dir.join("config.toml");
        fs::create_dir_all(&dir).unwrap();
        fs::write(&cfg_path, malicious_toml).unwrap();

        let loaded = SlufyConfig::load_from_path(&cfg_path).expect("load and sanitize config");
        assert_eq!(loaded.window.width, 1360.0);
        assert_eq!(loaded.window.height, 840.0);
        assert_eq!(loaded.window.x, None);
        assert_eq!(loaded.window.y, Some(16_000.0));
        assert_eq!(loaded.split_ratio, 0.5);
        assert_eq!(loaded.viewer_max_preview_mb, 512);
        assert_eq!(loaded.ftp_timeout_secs, 1);
        assert_eq!(loaded.transfer_max_concurrent, 16);
        assert_eq!(loaded.transfer_speed_limit_kbps, 10_000_000);
        assert_eq!(loaded.left_active_tab, 0);

        // Also test extreme small finite numbers clamping up to minimums.
        let mut low = SlufyConfig {
            split_ratio: -5.0,
            viewer_max_preview_mb: 0,
            ftp_timeout_secs: 99_999,
            transfer_max_concurrent: 0,
            window: WindowGeometry {
                width: 10.0,
                height: 20.0,
                x: Some(-50_000.0),
                y: Some(f32::NAN),
                maximized: false,
            },
            ..Default::default()
        };
        low.sanitize();
        assert_eq!(low.window.width, 640.0);
        assert_eq!(low.window.height, 480.0);
        assert_eq!(low.window.x, Some(-16_000.0));
        assert_eq!(low.window.y, None);
        assert_eq!(low.split_ratio, 0.15);
        assert_eq!(low.viewer_max_preview_mb, 1);
        assert_eq!(low.ftp_timeout_secs, 300);
        assert_eq!(low.transfer_max_concurrent, 1);

        // Ensure default_config_path never points to a relative CWD path unless explicitly overridden.
        if std::env::var_os("SLUFY_CONFIG_PATH").is_none() {
            assert!(default_config_path().is_absolute());
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
