use std::{
    cmp::Ordering,
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    time::{Instant, UNIX_EPOCH},
};

use anyhow::{Context, Result, bail};
use jiff::{Timestamp, tz::TimeZone};
use nucleo_matcher::{
    Config, Matcher, Utf32Str,
    pattern::{CaseMatching, Normalization, Pattern},
};
use sysinfo::Disks;

use crate::{natural_sort::NaturalSortKey, system::normalize_display_path};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelSide {
    Left,
    Right,
}

impl PanelSide {
    pub fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    ParentDir,
    Directory,
    File,
    Symlink,
}

impl EntryKind {
    pub fn is_dir_like(self) -> bool {
        matches!(self, Self::ParentDir | Self::Directory)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileCategory {
    Directory,
    Code,
    Archive,
    Document,
    Image,
    Media,
    Executable,
    Generic,
}

impl FileCategory {
    pub fn from_ext(ext_lower: &str, is_dir: bool) -> Self {
        if is_dir {
            return Self::Directory;
        }
        match ext_lower {
            "rs" | "toml" | "json" | "yaml" | "yml" | "ts" | "tsx" | "js" | "py" | "go" | "c"
            | "cpp" | "h" | "hpp" | "cs" | "java" | "lua" | "sh" | "ps1" | "sql" | "html"
            | "css" => Self::Code,
            "zip" | "7z" | "rar" | "tar" | "gz" | "zst" | "xz" | "bz2" | "cab" => Self::Archive,
            "md" | "txt" | "pdf" | "doc" | "docx" | "xls" | "xlsx" | "csv" | "log" | "ini"
            | "inc" => Self::Document,
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "ico" | "bmp" | "tiff" => Self::Image,
            "mp4" | "mkv" | "mov" | "mp3" | "wav" | "flac" | "ogg" => Self::Media,
            "exe" | "msi" | "bat" | "cmd" | "dll" | "so" | "dylib" => Self::Executable,
            _ => Self::Generic,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DirEntry {
    pub name: String,
    pub display_stem: String,
    pub ext: String,
    pub full_path: PathBuf,
    pub kind: EntryKind,
    pub category: FileCategory,
    pub size: u64,
    pub dir_size_calculated: bool,
    pub modified_epoch_secs: i64,
    pub modified_display: String,
    pub is_hidden: bool,
    pub sort_name: NaturalSortKey,
    pub sort_ext: NaturalSortKey,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    Extension,
    Size,
    Modified,
}

#[derive(Debug, Clone)]
pub struct VolumeInfo {
    pub mount_point: PathBuf,
    pub short_name: String,
    pub display_name: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
}

impl VolumeInfo {
    pub fn used_ratio(&self) -> f32 {
        if self.total_bytes == 0 {
            return 0.0;
        }
        let used = self.total_bytes.saturating_sub(self.available_bytes);
        (used as f64 / self.total_bytes as f64).clamp(0.0, 1.0) as f32
    }
}

pub fn list_volumes() -> Vec<VolumeInfo> {
    let Ok(disks) = Disks::new_with_refreshed_list() else {
        return Vec::new();
    };
    let mut vols: Vec<VolumeInfo> = disks
        .iter()
        .map(|disk| {
            let mount = disk.mount_point().to_path_buf();
            let mount_str = mount.to_string_lossy().trim_end_matches('\\').to_string();
            let short_name = if mount_str.is_empty() {
                "/".to_string()
            } else {
                mount_str.clone()
            };
            let name = disk.name().to_string_lossy();
            let display_name = if name.is_empty() {
                short_name.clone()
            } else if mount_str.is_empty() {
                format!("/ ({name})")
            } else {
                format!("{mount_str} {name}")
            };
            VolumeInfo {
                mount_point: mount,
                short_name,
                display_name,
                total_bytes: disk.total_space(),
                available_bytes: disk.available_space(),
            }
        })
        .collect();
    vols.sort_by(|a, b| a.mount_point.cmp(&b.mount_point));
    vols.dedup_by(|a, b| a.mount_point == b.mount_point);
    vols
}

pub fn format_count(n: usize) -> String {
    format_u64_commas(n as u64)
}

fn format_u64_commas(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (ix, ch) in s.chars().enumerate() {
        if ix > 0 && (s.len() - ix).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ByteFormatMode {
    #[default]
    Binary,
    Decimal,
    Exact,
}

pub fn format_bytes_mode(bytes: u64, mode: ByteFormatMode) -> String {
    match mode {
        ByteFormatMode::Binary => {
            const UNITS: &[&str] = &["B", "KiB", "MiB", "GiB", "TiB"];
            if bytes < 1024 {
                return format!("{bytes} B");
            }
            let mut value = bytes as f64;
            let mut unit_ix = 0;
            while value >= 1024.0 && unit_ix + 1 < UNITS.len() {
                value /= 1024.0;
                unit_ix += 1;
            }
            if value >= 100.0 {
                format!("{value:.0} {}", UNITS[unit_ix])
            } else {
                format!("{value:.1} {}", UNITS[unit_ix])
            }
        }
        ByteFormatMode::Decimal => {
            const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
            if bytes < 1000 {
                return format!("{bytes} B");
            }
            let mut value = bytes as f64;
            let mut unit_ix = 0;
            while value >= 1000.0 && unit_ix + 1 < UNITS.len() {
                value /= 1000.0;
                unit_ix += 1;
            }
            if value >= 100.0 {
                format!("{value:.0} {}", UNITS[unit_ix])
            } else {
                format!("{value:.1} {}", UNITS[unit_ix])
            }
        }
        ByteFormatMode::Exact => format!("{} B", format_u64_commas(bytes)),
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit_ix = 0;
    while value >= 1024.0 && unit_ix + 1 < UNITS.len() {
        value /= 1024.0;
        unit_ix += 1;
    }
    if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit_ix])
    } else {
        format!("{value:.1} {}", UNITS[unit_ix])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TimeFormatMode {
    #[default]
    Relative,
    Iso,
}

fn civil_days_from_ymd(year: i16, month: i8, day: i8) -> i64 {
    let y = i64::from(year) - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn format_timestamp_mode_at(
    epoch_secs: i64,
    now_epoch_secs: i64,
    tz: TimeZone,
    mode: TimeFormatMode,
    is_en: bool,
) -> String {
    if epoch_secs <= 0 {
        return "—".to_string();
    }
    let Ok(ts) = Timestamp::from_second(epoch_secs) else {
        return "—".to_string();
    };
    let zoned = ts.to_zoned_datetime(tz.clone());
    match mode {
        TimeFormatMode::Iso => format!(
            "{:04}-{:02}-{:02} {:02}:{:02}",
            zoned.year(),
            zoned.month(),
            zoned.day(),
            zoned.hour(),
            zoned.minute()
        ),
        TimeFormatMode::Relative => {
            let diff_secs = now_epoch_secs - epoch_secs;
            if (-60..60).contains(&diff_secs) {
                return if is_en {
                    "Just now".to_string()
                } else {
                    "刚刚".to_string()
                };
            }
            if (60..3600).contains(&diff_secs) {
                let mins = diff_secs / 60;
                return if is_en {
                    format!("{mins}m ago")
                } else {
                    format!("{mins} 分钟前")
                };
            }
            if diff_secs >= 3600
                && let Ok(now_ts) = Timestamp::from_second(now_epoch_secs)
            {
                let now_zoned = now_ts.to_zoned_datetime(tz);
                let today_days =
                    civil_days_from_ymd(now_zoned.year(), now_zoned.month(), now_zoned.day());
                let entry_days = civil_days_from_ymd(zoned.year(), zoned.month(), zoned.day());
                let day_diff = today_days - entry_days;
                if day_diff == 0 {
                    return if is_en {
                        format!("Today {:02}:{:02}", zoned.hour(), zoned.minute())
                    } else {
                        format!("今天 {:02}:{:02}", zoned.hour(), zoned.minute())
                    };
                }
                if day_diff == 1 {
                    return if is_en {
                        "Yesterday".to_string()
                    } else {
                        "昨天".to_string()
                    };
                }
                if (2..=6).contains(&day_diff) {
                    return if is_en {
                        format!("{day_diff}d ago")
                    } else {
                        format!("{day_diff} 天前")
                    };
                }
            }
            format!(
                "{:04}-{:02}-{:02}",
                zoned.year(),
                zoned.month(),
                zoned.day()
            )
        }
    }
}

pub fn format_timestamp_mode(epoch_secs: i64, mode: TimeFormatMode, is_en: bool) -> String {
    let now_epoch_secs = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    format_timestamp_mode_at(epoch_secs, now_epoch_secs, TimeZone::system(), mode, is_en)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PanelFilterMode {
    #[default]
    Fuzzy,
    Substring,
    Wildcard,
}

fn contains_case_insensitive(haystack: &str, needle_lower: &str) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    if haystack.is_ascii() && needle_lower.is_ascii() {
        let h = haystack.as_bytes();
        let n = needle_lower.as_bytes();
        if n.len() > h.len() {
            return false;
        }
        return h.windows(n.len()).any(|w| {
            w.iter()
                .zip(n)
                .all(|(hc, &nc)| hc.to_ascii_lowercase() == nc)
        });
    }
    haystack.to_lowercase().contains(needle_lower)
}

fn wildcard_match_chars(pattern: &[char], text: &[char]) -> bool {
    let mut p_ix = 0usize;
    let mut t_ix = 0usize;
    let mut star_ix: Option<usize> = None;
    let mut match_t_ix = 0usize;

    while t_ix < text.len() {
        if p_ix < pattern.len() && (pattern[p_ix] == '?' || pattern[p_ix] == text[t_ix]) {
            p_ix += 1;
            t_ix += 1;
        } else if p_ix < pattern.len() && pattern[p_ix] == '*' {
            star_ix = Some(p_ix);
            p_ix += 1;
            match_t_ix = t_ix;
        } else if let Some(s_ix) = star_ix {
            p_ix = s_ix + 1;
            match_t_ix += 1;
            t_ix = match_t_ix;
        } else {
            return false;
        }
    }

    while p_ix < pattern.len() && pattern[p_ix] == '*' {
        p_ix += 1;
    }
    p_ix == pattern.len()
}

fn cmp_str_lex_ci(a: &str, b: &str) -> Ordering {
    if a.is_ascii() && b.is_ascii() {
        return a
            .bytes()
            .map(|c| c.to_ascii_lowercase())
            .cmp(b.bytes().map(|c| c.to_ascii_lowercase()))
            .then_with(|| a.cmp(b));
    }
    a.chars()
        .flat_map(char::to_lowercase)
        .cmp(b.chars().flat_map(char::to_lowercase))
        .then_with(|| a.cmp(b))
}

fn format_timestamp(epoch_secs: i64) -> String {
    if epoch_secs <= 0 {
        return "—".to_string();
    }
    match Timestamp::from_second(epoch_secs) {
        Ok(ts) => {
            let zoned = ts.to_zoned_datetime(TimeZone::system());
            format!(
                "{:04}-{:02}-{:02} {:02}:{:02}",
                zoned.year(),
                zoned.month(),
                zoned.day(),
                zoned.hour(),
                zoned.minute()
            )
        }
        Err(_) => "—".to_string(),
    }
}

fn split_stem_ext(name: &str, is_dir: bool) -> (String, String) {
    if is_dir {
        return (name.to_string(), String::new());
    }
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => {
            (stem.to_string(), ext.to_string())
        }
        _ => (name.to_string(), String::new()),
    }
}

#[cfg(windows)]
fn is_hidden_entry(name: &str, metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    name.starts_with('.') || (metadata.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0)
}

#[cfg(not(windows))]
fn is_hidden_entry(name: &str, _metadata: &fs::Metadata) -> bool {
    name.starts_with('.')
}

fn is_windows_reserved_device_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end_matches(' ');
    matches!(
        stem.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Validates a single filename/directory component at the trust boundary to block
/// path traversal (`..`, `/`, `\`), reserved control chars, trailing dots/spaces,
/// Windows reserved device names, and empty names.
pub fn validate_single_component_name(raw: &str) -> Result<&str> {
    if raw.trim().is_empty() {
        bail!("名称不能为空");
    }
    let candidate = raw.trim_start_matches(' ');
    if candidate == "." || candidate == ".." {
        bail!("不能使用保留目录名 '.' 或 '..'");
    }
    if candidate.ends_with(' ') || candidate.ends_with('.') {
        bail!("名称不能以空格或句点结尾");
    }
    if candidate.contains(['/', '\\', '\0']) {
        bail!("名称中不能包含路径分隔符");
    }
    if candidate
        .chars()
        .any(|c| matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') || c.is_control())
    {
        bail!("名称包含操作系统禁止的特殊字符");
    }
    if is_windows_reserved_device_name(candidate) {
        bail!("不能使用系统保留设备名称");
    }
    Ok(candidate)
}

/// Splits a directory path into clickable breadcrumb `(label, target_path)` segments.
pub fn split_path_breadcrumbs(path: &Path) -> Vec<(String, PathBuf)> {
    let clean = normalize_display_path(path);
    let mut segments: Vec<(String, PathBuf)> = Vec::new();
    let mut accum = PathBuf::new();

    for comp in clean.components() {
        match comp {
            std::path::Component::Prefix(prefix) => {
                accum.push(prefix.as_os_str());
            }
            std::path::Component::RootDir => {
                accum.push(comp.as_os_str());
                let label = accum.to_string_lossy().into_owned();
                segments.push((label, accum.clone()));
            }
            std::path::Component::Normal(part) => {
                accum.push(part);
                segments.push((part.to_string_lossy().into_owned(), accum.clone()));
            }
            _ => {}
        }
    }

    if segments.is_empty() {
        segments.push((clean.to_string_lossy().into_owned(), clean));
    }
    segments
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VirtualPaneMode {
    Archive {
        archive_path: PathBuf,
        inner_dir: String,
    },
    SearchResults {
        title: String,
        root: PathBuf,
    },
    BranchView {
        root: PathBuf,
    },
    RemoteFtp {
        label: String,
        host: String,
        port: u16,
        remote_dir: String,
    },
}

impl DirEntry {
    pub fn from_virtual(
        name: String,
        full_path: PathBuf,
        is_dir: bool,
        size: u64,
        modified_epoch_secs: i64,
    ) -> Self {
        let kind = if is_dir {
            EntryKind::Directory
        } else {
            EntryKind::File
        };
        let (display_stem, ext) = split_stem_ext(&name, is_dir);
        let category = FileCategory::from_ext(&ext.to_ascii_lowercase(), is_dir);
        let modified_display = if modified_epoch_secs > 0 {
            format_timestamp(modified_epoch_secs)
        } else {
            "—".to_string()
        };
        let sort_name = NaturalSortKey::new(&name);
        let sort_ext = NaturalSortKey::new(&ext);
        Self {
            name,
            display_stem,
            ext,
            full_path,
            kind,
            category,
            size: if is_dir { 0 } else { size },
            dir_size_calculated: false,
            modified_epoch_secs,
            modified_display,
            is_hidden: false,
            sort_name,
            sort_ext,
        }
    }
}

pub struct TabSession {
    pub current_dir: PathBuf,
    pub custom_title: Option<String>,
    pub locked: bool,
    pub locked_root: Option<PathBuf>,
    pub vfs_mode: Option<VirtualPaneMode>,
    pub is_synthetic_100k: bool,
    pub entries: Vec<DirEntry>,
    pub visible_indices: Vec<u32>,
    pub marked: HashSet<u32>,
    pub cursor: usize,
    pub filter_query: String,
    pub sort_col: SortColumn,
    pub sort_asc: bool,
    pub show_hidden: bool,
    pub dirs_first: bool,
    pub natural_sort: bool,
    pub filter_mode: PanelFilterMode,
    pub history_back: Vec<PathBuf>,
    pub history_fwd: Vec<PathBuf>,
    pub last_load_ms: f64,
    pub last_filter_ms: f64,
    pub last_error: Option<String>,
}

impl TabSession {
    pub fn new(initial_dir: PathBuf, matcher: &mut Matcher, scratch: &mut Vec<char>) -> Self {
        let clean_initial = fs::canonicalize(&initial_dir)
            .map(|p| normalize_display_path(&p))
            .unwrap_or_else(|_| normalize_display_path(&initial_dir));
        let mut tab = Self {
            current_dir: clean_initial,
            custom_title: None,
            locked: false,
            locked_root: None,
            vfs_mode: None,
            is_synthetic_100k: false,
            entries: Vec::new(),
            visible_indices: Vec::new(),
            marked: HashSet::new(),
            cursor: 0,
            filter_query: String::new(),
            sort_col: SortColumn::Name,
            sort_asc: true,
            show_hidden: true,
            dirs_first: true,
            natural_sort: true,
            filter_mode: PanelFilterMode::Fuzzy,
            history_back: Vec::new(),
            history_fwd: Vec::new(),
            last_load_ms: 0.0,
            last_filter_ms: 0.0,
            last_error: None,
        };
        tab.reload(matcher, scratch);
        tab
    }

    pub fn title(&self) -> String {
        self.title_for(false)
    }

    pub fn title_for(&self, is_en: bool) -> String {
        if self.is_synthetic_100k {
            return if is_en { "100K Bench" } else { "压测 100K" }.to_string();
        }
        if let Some(mode) = &self.vfs_mode {
            return match mode {
                VirtualPaneMode::Archive {
                    archive_path,
                    inner_dir,
                } => {
                    let base = archive_path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| if is_en { "Archive" } else { "归档" }.to_string());
                    if inner_dir.is_empty() {
                        base
                    } else {
                        format!("{base}/{inner_dir}")
                    }
                }
                VirtualPaneMode::SearchResults { title, .. } => {
                    if is_en {
                        format!("Search: {title}")
                    } else {
                        format!("搜索: {title}")
                    }
                }
                VirtualPaneMode::BranchView { root } => {
                    let name = root
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    if is_en {
                        format!("Branch: {name}")
                    } else {
                        format!("展平: {name}")
                    }
                }
                VirtualPaneMode::RemoteFtp { label, .. } => format!("FTP: {label}"),
            };
        }
        if let Some(custom) = &self.custom_title
            && !custom.trim().is_empty()
        {
            return custom.clone();
        }
        self.current_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| self.current_dir.to_string_lossy().into_owned())
    }

    pub fn load_virtual_entries(
        &mut self,
        mode: VirtualPaneMode,
        mut items: Vec<DirEntry>,
        matcher: &mut Matcher,
        scratch: &mut Vec<char>,
    ) {
        let start = Instant::now();
        self.is_synthetic_100k = false;
        self.vfs_mode = Some(mode);
        self.filter_query.clear();
        self.marked.clear();
        self.cursor = 0;
        self.last_error = None;

        let mut entries = Vec::with_capacity(items.len() + 1);
        entries.push(DirEntry {
            name: "..".to_string(),
            display_stem: "..".to_string(),
            ext: String::new(),
            full_path: self.current_dir.clone(),
            kind: EntryKind::ParentDir,
            category: FileCategory::Directory,
            size: 0,
            dir_size_calculated: false,
            modified_epoch_secs: 0,
            modified_display: "返回上级".to_string(),
            is_hidden: false,
            sort_name: NaturalSortKey::new(".."),
            sort_ext: NaturalSortKey::new(""),
        });
        entries.append(&mut items);
        self.entries = entries;
        self.last_load_ms = start.elapsed().as_secs_f64() * 1000.0;
        self.rebuild_visible(matcher, scratch);
    }

    pub fn exit_virtual_mode(&mut self, matcher: &mut Matcher, scratch: &mut Vec<char>) {
        self.vfs_mode = None;
        self.reload(matcher, scratch);
    }

    /// Returns deduplicated directory history paths (most recent first) for `Alt+Down`.
    pub fn recent_history_paths(&self) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = Vec::new();
        for p in self
            .history_fwd
            .iter()
            .rev()
            .chain(std::iter::once(&self.current_dir))
            .chain(self.history_back.iter().rev())
        {
            if !out.contains(p) {
                out.push(p.clone());
            }
        }
        out
    }

    pub fn navigate_to(&mut self, target: PathBuf, matcher: &mut Matcher, scratch: &mut Vec<char>) {
        let canonical = fs::canonicalize(&target)
            .map(|p| normalize_display_path(&p))
            .unwrap_or_else(|_| normalize_display_path(&target));
        if !canonical.is_dir() {
            self.last_error = Some(format!("目录不存在或无法访问: {}", canonical.display()));
            return;
        }
        if self.current_dir != canonical || self.is_synthetic_100k {
            self.history_back.push(self.current_dir.clone());
            self.history_fwd.clear();
        }
        self.is_synthetic_100k = false;
        self.vfs_mode = None;
        self.current_dir = canonical;
        self.filter_query.clear();
        self.cursor = 0;
        self.reload(matcher, scratch);
    }

    pub fn go_parent(&mut self, matcher: &mut Matcher, scratch: &mut Vec<char>) {
        if self.is_synthetic_100k {
            self.is_synthetic_100k = false;
            self.reload(matcher, scratch);
            return;
        }
        if let Some(parent) = self.current_dir.parent().map(Path::to_path_buf) {
            let prev_name = self
                .current_dir
                .file_name()
                .map(|s| s.to_string_lossy().into_owned());
            self.navigate_to(parent, matcher, scratch);
            if let Some(prev) = prev_name {
                self.focus_entry_by_name(&prev);
            }
        }
    }

    pub fn go_root(&mut self, matcher: &mut Matcher, scratch: &mut Vec<char>) {
        if let Some(anc) = self.current_dir.ancestors().last() {
            self.navigate_to(anc.to_path_buf(), matcher, scratch);
        }
    }

    pub fn go_back(&mut self, matcher: &mut Matcher, scratch: &mut Vec<char>) {
        if let Some(prev) = self.history_back.pop() {
            self.history_fwd.push(self.current_dir.clone());
            self.is_synthetic_100k = false;
            self.current_dir = prev;
            self.filter_query.clear();
            self.cursor = 0;
            self.reload(matcher, scratch);
        }
    }

    pub fn go_forward(&mut self, matcher: &mut Matcher, scratch: &mut Vec<char>) {
        if let Some(next) = self.history_fwd.pop() {
            self.history_back.push(self.current_dir.clone());
            self.is_synthetic_100k = false;
            self.current_dir = next;
            self.filter_query.clear();
            self.cursor = 0;
            self.reload(matcher, scratch);
        }
    }

    pub fn reload(&mut self, matcher: &mut Matcher, scratch: &mut Vec<char>) {
        if self.is_synthetic_100k {
            self.load_synthetic_100k(matcher, scratch);
            return;
        }

        let started = Instant::now();
        let mut entries = Vec::new();
        self.marked.clear();
        self.last_error = None;

        if let Some(parent) = self.current_dir.parent() {
            entries.push(DirEntry {
                name: "..".to_string(),
                display_stem: "..".to_string(),
                ext: String::new(),
                full_path: parent.to_path_buf(),
                kind: EntryKind::ParentDir,
                category: FileCategory::Directory,
                size: 0,
                dir_size_calculated: false,
                modified_epoch_secs: 0,
                modified_display: "上级目录".to_string(),
                is_hidden: false,
                sort_name: NaturalSortKey::new(""),
                sort_ext: NaturalSortKey::new(""),
            });
        }

        match fs::read_dir(&self.current_dir) {
            Ok(read_dir) => {
                for item in read_dir.flatten() {
                    let name = item.file_name().to_string_lossy().into_owned();
                    let full_path = item.path();
                    let Ok(meta) = item.metadata() else {
                        continue;
                    };
                    let file_type = item.file_type().ok();
                    let is_symlink = file_type.as_ref().is_some_and(|ft| ft.is_symlink());
                    let is_dir = meta.is_dir();
                    let kind = if is_dir {
                        EntryKind::Directory
                    } else if is_symlink {
                        EntryKind::Symlink
                    } else {
                        EntryKind::File
                    };
                    let (display_stem, ext) = split_stem_ext(&name, is_dir);
                    let ext_lower = ext.to_ascii_lowercase();
                    let category = FileCategory::from_ext(&ext_lower, is_dir);
                    let modified_epoch_secs = meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_secs() as i64)
                        .unwrap_or(0);
                    let is_hidden = is_hidden_entry(&name, &meta);

                    entries.push(DirEntry {
                        sort_name: NaturalSortKey::new(&name),
                        sort_ext: NaturalSortKey::new(&ext_lower),
                        name,
                        display_stem,
                        ext,
                        full_path,
                        kind,
                        category,
                        size: if is_dir { 0 } else { meta.len() },
                        dir_size_calculated: false,
                        modified_epoch_secs,
                        modified_display: format_timestamp(modified_epoch_secs),
                        is_hidden,
                    });
                }
            }
            Err(err) => {
                self.last_error = Some(format!("读取目录失败: {err}"));
            }
        }

        self.entries = entries;
        self.last_load_ms = started.elapsed().as_secs_f64() * 1000.0;
        self.rebuild_visible(matcher, scratch);
    }

    /// Generates a realistic 100,000-entry dataset in memory to benchmark
    /// virtualized table rendering and `nucleo` sub-millisecond filtering.
    pub fn load_synthetic_100k(&mut self, matcher: &mut Matcher, scratch: &mut Vec<char>) {
        let started = Instant::now();
        self.is_synthetic_100k = true;
        self.marked.clear();
        self.last_error = None;

        let mut entries = Vec::with_capacity(100_001);
        entries.push(DirEntry {
            name: "..".to_string(),
            display_stem: "..".to_string(),
            ext: String::new(),
            full_path: self.current_dir.clone(),
            kind: EntryKind::ParentDir,
            category: FileCategory::Directory,
            size: 0,
            dir_size_calculated: false,
            modified_epoch_secs: 0,
            modified_display: "返回真实目录".to_string(),
            is_hidden: false,
            sort_name: NaturalSortKey::new(""),
            sort_ext: NaturalSortKey::new(""),
        });

        const EXTS: &[(&str, FileCategory)] = &[
            ("rs", FileCategory::Code),
            ("toml", FileCategory::Code),
            ("md", FileCategory::Document),
            ("7z", FileCategory::Archive),
            ("png", FileCategory::Image),
            ("log", FileCategory::Document),
            ("json", FileCategory::Code),
            ("zst", FileCategory::Archive),
        ];
        const PREFIXES: &[&str] = &[
            "workspace_module",
            "archive_bundle",
            "render_pipeline",
            "索引快照",
            "系统日志",
            "plugin_host",
            "vfs_driver",
            "benchmark_trace",
        ];

        for i in 0..100_000usize {
            let is_dir = i < 1_200;
            if is_dir {
                let name = format!("{}_{:04}", PREFIXES[i % PREFIXES.len()], i + 1);
                entries.push(DirEntry {
                    sort_name: NaturalSortKey::new(&name),
                    sort_ext: NaturalSortKey::new(""),
                    full_path: self.current_dir.join(&name),
                    display_stem: name.clone(),
                    name,
                    ext: String::new(),
                    kind: EntryKind::Directory,
                    category: FileCategory::Directory,
                    size: 0,
                    dir_size_calculated: false,
                    modified_epoch_secs: 1_765_000_000 + (i as i64 * 37),
                    modified_display: "2026-12-16 14:20".to_string(),
                    is_hidden: false,
                });
            } else {
                let (ext, category) = EXTS[(i * 5 + 1) % EXTS.len()];
                let stem = format!("{}_{}", PREFIXES[i % PREFIXES.len()], i + 1);
                let name = format!("{stem}.{ext}");
                let size = ((i as u64 * 7_919) % 48_000_000) + 512;
                entries.push(DirEntry {
                    sort_name: NaturalSortKey::new(&name),
                    sort_ext: NaturalSortKey::new(ext),
                    full_path: self.current_dir.join(&name),
                    display_stem: stem,
                    ext: ext.to_string(),
                    name,
                    kind: EntryKind::File,
                    category,
                    size,
                    dir_size_calculated: false,
                    modified_epoch_secs: 1_760_000_000 + (i as i64 * 13),
                    modified_display: "2026-12-17 09:45".to_string(),
                    is_hidden: i % 97 == 0,
                });
            }
        }

        self.entries = entries;
        self.last_load_ms = started.elapsed().as_secs_f64() * 1000.0;
        self.cursor = 0;
        self.rebuild_visible(matcher, scratch);
    }

    pub fn set_filter(&mut self, query: String, matcher: &mut Matcher, scratch: &mut Vec<char>) {
        if self.filter_query == query {
            return;
        }
        let focused_entry_ix = self.focused_entry_index();
        self.filter_query = query;
        self.rebuild_visible(matcher, scratch);
        if let Some(target_ix) = focused_entry_ix
            && let Some(pos) = self.visible_indices.iter().position(|&ix| ix == target_ix)
        {
            self.cursor = pos;
        }
    }

    pub fn set_sort(&mut self, col: SortColumn, matcher: &mut Matcher, scratch: &mut Vec<char>) {
        if self.sort_col == col {
            self.sort_asc = !self.sort_asc;
        } else {
            self.sort_col = col;
            self.sort_asc = !matches!(col, SortColumn::Size | SortColumn::Modified);
        }
        let focused_entry_ix = self.focused_entry_index();
        self.rebuild_visible(matcher, scratch);
        if let Some(target_ix) = focused_entry_ix
            && let Some(pos) = self.visible_indices.iter().position(|&ix| ix == target_ix)
        {
            self.cursor = pos;
        }
    }

    pub fn set_dirs_first(
        &mut self,
        dirs_first: bool,
        matcher: &mut Matcher,
        scratch: &mut Vec<char>,
    ) {
        if self.dirs_first == dirs_first {
            return;
        }
        let focused_entry_ix = self.focused_entry_index();
        self.dirs_first = dirs_first;
        self.rebuild_visible(matcher, scratch);
        if let Some(target_ix) = focused_entry_ix
            && let Some(pos) = self.visible_indices.iter().position(|&ix| ix == target_ix)
        {
            self.cursor = pos;
        }
    }

    pub fn set_natural_sort(
        &mut self,
        natural_sort: bool,
        matcher: &mut Matcher,
        scratch: &mut Vec<char>,
    ) {
        if self.natural_sort == natural_sort {
            return;
        }
        let focused_entry_ix = self.focused_entry_index();
        self.natural_sort = natural_sort;
        self.rebuild_visible(matcher, scratch);
        if let Some(target_ix) = focused_entry_ix
            && let Some(pos) = self.visible_indices.iter().position(|&ix| ix == target_ix)
        {
            self.cursor = pos;
        }
    }

    pub fn set_filter_mode(
        &mut self,
        filter_mode: PanelFilterMode,
        matcher: &mut Matcher,
        scratch: &mut Vec<char>,
    ) {
        if self.filter_mode == filter_mode {
            return;
        }
        let focused_entry_ix = self.focused_entry_index();
        self.filter_mode = filter_mode;
        self.rebuild_visible(matcher, scratch);
        if let Some(target_ix) = focused_entry_ix
            && let Some(pos) = self.visible_indices.iter().position(|&ix| ix == target_ix)
        {
            self.cursor = pos;
        }
    }

    pub fn set_list_options(
        &mut self,
        dirs_first: bool,
        natural_sort: bool,
        filter_mode: PanelFilterMode,
        matcher: &mut Matcher,
        scratch: &mut Vec<char>,
    ) {
        if self.dirs_first == dirs_first
            && self.natural_sort == natural_sort
            && self.filter_mode == filter_mode
        {
            return;
        }
        let focused_entry_ix = self.focused_entry_index();
        self.dirs_first = dirs_first;
        self.natural_sort = natural_sort;
        self.filter_mode = filter_mode;
        self.rebuild_visible(matcher, scratch);
        if let Some(target_ix) = focused_entry_ix
            && let Some(pos) = self.visible_indices.iter().position(|&ix| ix == target_ix)
        {
            self.cursor = pos;
        }
    }

    pub fn rebuild_visible(&mut self, matcher: &mut Matcher, scratch: &mut Vec<char>) {
        let started = Instant::now();
        let trimmed = self.filter_query.trim();
        let filter_mode = self.filter_mode;
        let fuzzy_pattern = (!trimmed.is_empty() && filter_mode == PanelFilterMode::Fuzzy)
            .then(|| Pattern::parse(trimmed, CaseMatching::Ignore, Normalization::Smart));
        let needle_lower = (!trimmed.is_empty() && filter_mode != PanelFilterMode::Fuzzy)
            .then(|| trimmed.to_lowercase());
        let wildcard_chars: Option<Vec<char>> = needle_lower.as_ref().and_then(|lower| {
            (filter_mode == PanelFilterMode::Wildcard
                && (lower.contains('*') || lower.contains('?')))
            .then(|| lower.chars().collect())
        });

        let mut indices: Vec<u32> = Vec::with_capacity(self.entries.len());
        for (ix, entry) in self.entries.iter().enumerate() {
            if entry.kind == EntryKind::ParentDir {
                indices.push(ix as u32);
                continue;
            }
            if !self.show_hidden && entry.is_hidden {
                continue;
            }
            if !trimmed.is_empty() {
                let matched = match filter_mode {
                    PanelFilterMode::Fuzzy => fuzzy_pattern.as_ref().is_none_or(|pat| {
                        pat.score(Utf32Str::new(&entry.name, scratch), matcher)
                            .is_some()
                    }),
                    PanelFilterMode::Substring => needle_lower
                        .as_deref()
                        .is_none_or(|needle| contains_case_insensitive(&entry.name, needle)),
                    PanelFilterMode::Wildcard => {
                        if let Some(pat_chars) = &wildcard_chars {
                            scratch.clear();
                            scratch.extend(entry.name.chars().flat_map(char::to_lowercase));
                            wildcard_match_chars(pat_chars, scratch)
                        } else {
                            needle_lower
                                .as_deref()
                                .is_none_or(|needle| contains_case_insensitive(&entry.name, needle))
                        }
                    }
                };
                if !matched {
                    continue;
                }
            }
            indices.push(ix as u32);
        }

        let sort_col = self.sort_col;
        let sort_asc = self.sort_asc;
        let dirs_first = self.dirs_first;
        let natural_sort = self.natural_sort;
        let entries = &self.entries;

        let cmp_name = |a: &DirEntry, b: &DirEntry| -> Ordering {
            if natural_sort {
                a.sort_name.cmp(&b.sort_name)
            } else {
                cmp_str_lex_ci(&a.name, &b.name)
            }
        };
        let cmp_ext = |a: &DirEntry, b: &DirEntry| -> Ordering {
            if natural_sort {
                a.sort_ext.cmp(&b.sort_ext)
            } else {
                cmp_str_lex_ci(&a.ext, &b.ext)
            }
        };

        indices.sort_by(|&a_ix, &b_ix| {
            let a = &entries[a_ix as usize];
            let b = &entries[b_ix as usize];

            if a.kind == EntryKind::ParentDir {
                return Ordering::Less;
            }
            if b.kind == EntryKind::ParentDir {
                return Ordering::Greater;
            }

            if dirs_first {
                match (a.kind.is_dir_like(), b.kind.is_dir_like()) {
                    (true, false) => return Ordering::Less,
                    (false, true) => return Ordering::Greater,
                    _ => {}
                }
            }

            let ord = match sort_col {
                SortColumn::Name => cmp_name(a, b),
                SortColumn::Extension => cmp_ext(a, b).then_with(|| cmp_name(a, b)),
                SortColumn::Size => a.size.cmp(&b.size).then_with(|| cmp_name(a, b)),
                SortColumn::Modified => a
                    .modified_epoch_secs
                    .cmp(&b.modified_epoch_secs)
                    .then_with(|| cmp_name(a, b)),
            };

            if sort_asc { ord } else { ord.reverse() }
        });

        self.visible_indices = indices;
        if self.visible_indices.is_empty() {
            self.cursor = 0;
        } else if self.cursor >= self.visible_indices.len() {
            self.cursor = self.visible_indices.len() - 1;
        }
        self.last_filter_ms = started.elapsed().as_secs_f64() * 1000.0;
    }

    pub fn focused_entry_index(&self) -> Option<u32> {
        self.visible_indices.get(self.cursor).copied()
    }

    pub fn focused_entry(&self) -> Option<&DirEntry> {
        let ix = self.focused_entry_index()? as usize;
        self.entries.get(ix)
    }

    pub fn focus_entry_by_name(&mut self, name: &str) {
        if let Some(pos) = self
            .visible_indices
            .iter()
            .position(|&ix| self.entries[ix as usize].name == name)
        {
            self.cursor = pos;
        }
    }

    pub fn move_cursor(&mut self, delta: isize) {
        if self.visible_indices.is_empty() {
            self.cursor = 0;
            return;
        }
        let max_ix = (self.visible_indices.len() - 1) as isize;
        self.cursor = (self.cursor as isize + delta).clamp(0, max_ix) as usize;
    }

    pub fn toggle_mark_at_cursor(&mut self, advance: bool) {
        self.toggle_mark_and_move(if advance { 1 } else { 0 });
    }

    pub fn toggle_mark_and_move(&mut self, delta: isize) {
        if let Some(ix) = self.focused_entry_index()
            && self.entries[ix as usize].kind != EntryKind::ParentDir
            && !self.marked.remove(&ix)
        {
            self.marked.insert(ix);
        }
        if delta != 0 {
            self.move_cursor(delta);
        }
    }

    pub fn toggle_mark_row(&mut self, visible_row: usize) {
        if let Some(&ix) = self.visible_indices.get(visible_row)
            && self.entries[ix as usize].kind != EntryKind::ParentDir
            && !self.marked.remove(&ix)
        {
            self.marked.insert(ix);
        }
    }

    pub fn select_all_visible(&mut self) {
        for &ix in &self.visible_indices {
            if self.entries[ix as usize].kind != EntryKind::ParentDir {
                self.marked.insert(ix);
            }
        }
    }

    pub fn clear_marks(&mut self) {
        self.marked.clear();
    }

    pub fn invert_visible_marks(&mut self) {
        for &ix in &self.visible_indices {
            if self.entries[ix as usize].kind == EntryKind::ParentDir {
                continue;
            }
            if !self.marked.remove(&ix) {
                self.marked.insert(ix);
            }
        }
    }

    pub fn mark_same_extension(&mut self) {
        let Some(ext) = self.focused_entry().map(|e| e.ext.to_ascii_lowercase()) else {
            return;
        };
        if ext.is_empty() {
            return;
        }
        for &ix in &self.visible_indices {
            let entry = &self.entries[ix as usize];
            if entry.kind == EntryKind::File && entry.ext.eq_ignore_ascii_case(&ext) {
                self.marked.insert(ix);
            }
        }
    }

    pub fn set_dir_computed_size(&mut self, dir_path: &Path, bytes: u64) -> bool {
        let mut updated = false;
        for entry in &mut self.entries {
            if entry.kind == EntryKind::Directory && entry.full_path == dir_path {
                entry.size = bytes;
                entry.dir_size_calculated = true;
                updated = true;
            }
        }
        updated
    }

    pub fn visible_directory_paths(&self) -> Vec<PathBuf> {
        if self.is_synthetic_100k {
            return Vec::new();
        }
        self.visible_indices
            .iter()
            .filter_map(|&ix| {
                let entry = &self.entries[ix as usize];
                (entry.kind == EntryKind::Directory).then(|| entry.full_path.clone())
            })
            .collect()
    }

    pub fn stats(&self) -> (usize, usize, u64, u64) {
        let mut total_items = 0usize;
        let mut total_bytes = 0u64;
        let mut marked_items = 0usize;
        let mut marked_bytes = 0u64;

        for &ix in &self.visible_indices {
            let entry = &self.entries[ix as usize];
            if entry.kind == EntryKind::ParentDir {
                continue;
            }
            total_items += 1;
            total_bytes = total_bytes.saturating_add(entry.size);
            if self.marked.contains(&ix) {
                marked_items += 1;
                marked_bytes = marked_bytes.saturating_add(entry.size);
            }
        }
        (marked_items, total_items, marked_bytes, total_bytes)
    }

    pub fn selected_or_focused_paths(&self) -> Vec<PathBuf> {
        if !self.marked.is_empty() {
            return self
                .visible_indices
                .iter()
                .filter(|ix| self.marked.contains(ix))
                .map(|&ix| self.entries[ix as usize].full_path.clone())
                .collect();
        }
        self.focused_entry()
            .filter(|e| e.kind != EntryKind::ParentDir)
            .map(|e| vec![e.full_path.clone()])
            .unwrap_or_default()
    }

    pub fn create_directory(
        &mut self,
        raw_name: &str,
        matcher: &mut Matcher,
        scratch: &mut Vec<char>,
    ) -> Result<PathBuf> {
        if self.is_synthetic_100k {
            bail!("当前处于 100K 内存压测视图，请先返回真实目录再新建文件夹");
        }
        let valid_name = validate_single_component_name(raw_name)?;
        let target = self.current_dir.join(valid_name);
        if target.exists() {
            bail!("目标已存在: {}", valid_name);
        }
        fs::create_dir(&target).with_context(|| format!("创建目录失败: {}", target.display()))?;
        self.reload(matcher, scratch);
        self.focus_entry_by_name(valid_name);
        Ok(target)
    }

    pub fn create_empty_file(
        &mut self,
        raw_name: &str,
        matcher: &mut Matcher,
        scratch: &mut Vec<char>,
    ) -> Result<PathBuf> {
        if self.is_synthetic_100k {
            bail!("当前处于 100K 内存压测视图，请先返回真实目录再新建文件");
        }
        let valid_name = validate_single_component_name(raw_name)?;
        let target = self.current_dir.join(valid_name);
        if target.exists() {
            bail!("目标已存在: {}", valid_name);
        }
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .with_context(|| format!("创建文件失败: {}", target.display()))?;
        self.reload(matcher, scratch);
        self.focus_entry_by_name(valid_name);
        Ok(target)
    }

    pub fn rename_focused_entry(
        &mut self,
        raw_new_name: &str,
        matcher: &mut Matcher,
        scratch: &mut Vec<char>,
    ) -> Result<PathBuf> {
        if self.is_synthetic_100k {
            bail!("当前处于 100K 内存压测视图，不支持修改磁盘文件名");
        }
        let valid_name = validate_single_component_name(raw_new_name)?;
        let Some(entry) = self.focused_entry() else {
            bail!("当前没有选中的文件或目录");
        };
        if entry.kind == EntryKind::ParentDir {
            bail!("不能重命名上级目录项 '..'");
        }
        if entry.name == valid_name {
            return Ok(entry.full_path.clone());
        }
        let dst = self.current_dir.join(valid_name);
        if dst.exists() {
            bail!("同名文件或目录已存在: {}", valid_name);
        }
        let src = entry.full_path.clone();
        fs::rename(&src, &dst)
            .with_context(|| format!("重命名失败: {} -> {}", src.display(), dst.display()))?;
        self.reload(matcher, scratch);
        self.focus_entry_by_name(valid_name);
        Ok(dst)
    }
}

pub struct PanelState {
    pub tabs: Vec<TabSession>,
    pub active_tab: usize,
    pub dirs_first: bool,
    pub natural_sort: bool,
    pub filter_mode: PanelFilterMode,
    matcher: Matcher,
    scratch: Vec<char>,
}

impl PanelState {
    pub fn new(initial_dir: PathBuf) -> Self {
        let mut matcher = Matcher::new(Config::DEFAULT.match_paths());
        let mut scratch = Vec::with_capacity(128);
        let first_tab = TabSession::new(initial_dir, &mut matcher, &mut scratch);
        Self {
            tabs: vec![first_tab],
            active_tab: 0,
            dirs_first: true,
            natural_sort: true,
            filter_mode: PanelFilterMode::Fuzzy,
            matcher,
            scratch,
        }
    }

    pub fn tab(&self) -> &TabSession {
        &self.tabs[self.active_tab]
    }

    pub fn with_active_tab<R>(
        &mut self,
        f: impl FnOnce(&mut TabSession, &mut Matcher, &mut Vec<char>) -> R,
    ) -> R {
        let tab = &mut self.tabs[self.active_tab];
        f(tab, &mut self.matcher, &mut self.scratch)
    }

    pub fn set_dirs_first(&mut self, dirs_first: bool) {
        self.dirs_first = dirs_first;
        for tab in &mut self.tabs {
            tab.set_dirs_first(dirs_first, &mut self.matcher, &mut self.scratch);
        }
    }

    pub fn set_natural_sort(&mut self, natural_sort: bool) {
        self.natural_sort = natural_sort;
        for tab in &mut self.tabs {
            tab.set_natural_sort(natural_sort, &mut self.matcher, &mut self.scratch);
        }
    }

    pub fn set_filter_mode(&mut self, filter_mode: PanelFilterMode) {
        self.filter_mode = filter_mode;
        for tab in &mut self.tabs {
            tab.set_filter_mode(filter_mode, &mut self.matcher, &mut self.scratch);
        }
    }

    pub fn set_list_options(
        &mut self,
        dirs_first: bool,
        natural_sort: bool,
        filter_mode: PanelFilterMode,
    ) {
        self.dirs_first = dirs_first;
        self.natural_sort = natural_sort;
        self.filter_mode = filter_mode;
        for tab in &mut self.tabs {
            tab.set_list_options(
                dirs_first,
                natural_sort,
                filter_mode,
                &mut self.matcher,
                &mut self.scratch,
            );
        }
    }

    pub fn open_new_tab(&mut self) {
        let dir = self.tab().current_dir.clone();
        self.open_tab_at(dir);
    }

    pub fn open_tab_at(&mut self, dir: PathBuf) {
        let mut new_tab = TabSession::new(dir, &mut self.matcher, &mut self.scratch);
        new_tab.set_list_options(
            self.dirs_first,
            self.natural_sort,
            self.filter_mode,
            &mut self.matcher,
            &mut self.scratch,
        );
        self.tabs.push(new_tab);
        self.active_tab = self.tabs.len() - 1;
    }

    pub fn open_tab_in_background(&mut self, dir: PathBuf) {
        let mut new_tab = TabSession::new(dir, &mut self.matcher, &mut self.scratch);
        new_tab.set_list_options(
            self.dirs_first,
            self.natural_sort,
            self.filter_mode,
            &mut self.matcher,
            &mut self.scratch,
        );
        self.tabs.push(new_tab);
    }

    pub fn close_active_tab(&mut self) -> bool {
        if self.tabs.len() <= 1 || self.tabs[self.active_tab].locked {
            return false;
        }
        self.tabs.remove(self.active_tab);
        if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len() - 1;
        }
        true
    }

    pub fn close_tab_at(&mut self, index: usize) -> bool {
        if self.tabs.len() <= 1 || index >= self.tabs.len() || self.tabs[index].locked {
            return false;
        }
        self.tabs.remove(index);
        if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len() - 1;
        } else if index < self.active_tab {
            self.active_tab -= 1;
        }
        true
    }

    pub fn toggle_lock_tab(&mut self, index: usize) -> bool {
        let Some(tab) = self.tabs.get_mut(index) else {
            return false;
        };
        tab.locked = !tab.locked;
        if tab.locked {
            tab.locked_root = Some(tab.current_dir.clone());
        } else {
            tab.locked_root = None;
        }
        tab.locked
    }

    pub fn close_duplicate_tabs(&mut self) -> usize {
        let mut seen = HashSet::new();
        let active_ptr = self.active_tab;
        let mut removed = 0usize;
        let mut kept = Vec::with_capacity(self.tabs.len());
        let mut new_active = 0usize;
        for (ix, tab) in self.tabs.drain(..).enumerate() {
            let is_dup = !seen.insert(tab.current_dir.clone());
            if is_dup && !tab.locked && ix != active_ptr {
                removed += 1;
                continue;
            }
            if ix == active_ptr {
                new_active = kept.len();
            }
            kept.push(tab);
        }
        if kept.is_empty() {
            return 0;
        }
        self.tabs = kept;
        self.active_tab = new_active.min(self.tabs.len() - 1);
        removed
    }

    pub fn switch_tab_offset(&mut self, delta: isize) {
        if self.tabs.len() <= 1 {
            return;
        }
        let len = self.tabs.len() as isize;
        self.active_tab = (self.active_tab as isize + delta).rem_euclid(len) as usize;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_breadcrumbs_and_manages_locked_and_duplicate_tabs() {
        let crumbs = split_path_breadcrumbs(Path::new(if cfg!(windows) {
            r"\\?\C:\Workspace\Slufy\crates"
        } else {
            "/workspace/slufy/crates"
        }));
        assert!(crumbs.len() >= 4);
        assert_eq!(crumbs.last().unwrap().0, "crates");

        let tmp = std::env::temp_dir();
        let mut panel = PanelState::new(tmp.clone());
        panel.open_tab_in_background(tmp.clone());
        assert_eq!(panel.tabs.len(), 2);
        assert_eq!(panel.active_tab, 0);

        assert!(panel.toggle_lock_tab(0));
        assert!(!panel.close_active_tab(), "locked tab must resist closing");
        assert_eq!(panel.close_duplicate_tabs(), 1);
        assert_eq!(panel.tabs.len(), 1);
    }

    #[test]
    fn validates_single_component_names_against_traversal() {
        assert!(validate_single_component_name("report_2026.md").is_ok());
        assert!(validate_single_component_name(".gitignore").is_ok());
        assert!(validate_single_component_name("..").is_err());
        assert!(validate_single_component_name(".").is_err());
        assert!(validate_single_component_name("../secret").is_err());
        assert!(validate_single_component_name("sub\\dir").is_err());
        assert!(validate_single_component_name("bad:name").is_err());
        // Trailing dots and trailing spaces
        assert!(validate_single_component_name("trailing_dot.").is_err());
        assert!(validate_single_component_name("trailing_dots...").is_err());
        assert!(validate_single_component_name("trailing_space ").is_err());
        assert!(validate_single_component_name("both. ").is_err());
        // Windows reserved device names (case-insensitive, bare or with extensions)
        for reserved in [
            "CON",
            "con",
            "PRN",
            "aux.txt",
            "NUL.tar.gz",
            "com1",
            "COM9.log",
            "lpt1.doc",
            "LPT9",
        ] {
            assert!(
                validate_single_component_name(reserved).is_err(),
                "expected reserved name `{reserved}` to be rejected"
            );
        }
        assert!(validate_single_component_name("CONSOLE.txt").is_ok());
        assert!(validate_single_component_name("COM10.txt").is_ok());
    }

    #[test]
    fn synthetic_100k_loads_and_filters_quickly() {
        let cwd = std::env::current_dir().unwrap();
        let mut panel = PanelState::new(cwd);
        panel.with_active_tab(|tab, matcher, scratch| {
            tab.load_synthetic_100k(matcher, scratch);
            assert_eq!(tab.visible_indices.len(), 100_001);

            tab.set_filter("索引快照 rs".to_string(), matcher, scratch);
            assert!(tab.visible_indices.len() > 1);
            assert!(tab.visible_indices.len() < 20_000);
        });
    }

    #[test]
    fn shift_up_and_down_range_marking_moves_cursor_and_skips_parent_dir() {
        let cwd = std::env::current_dir().unwrap();
        let mut panel = PanelState::new(cwd);
        panel.with_active_tab(|tab, matcher, scratch| {
            tab.load_synthetic_100k(matcher, scratch);
            // Row 0 is `..` (ParentDir): Shift+Down must not mark `..` and must advance to row 1.
            tab.cursor = 0;
            tab.toggle_mark_and_move(1);
            assert_eq!(tab.cursor, 1);
            assert!(tab.marked.is_empty());

            // Shift+Down on rows 1 and 2 marks both and lands on row 3.
            tab.toggle_mark_and_move(1);
            tab.toggle_mark_and_move(1);
            assert_eq!(tab.cursor, 3);
            assert_eq!(tab.marked.len(), 2);

            // Shift+Up on row 3 marks row 3 and moves cursor back to row 2.
            tab.toggle_mark_and_move(-1);
            assert_eq!(tab.cursor, 2);
            assert_eq!(tab.marked.len(), 3);
        });
    }

    #[test]
    fn create_empty_file_and_open_tab_at_work_on_temp_dir() {
        let unique = format!(
            "slufy_m1_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let temp_root = std::env::temp_dir().join(unique);
        fs::create_dir_all(&temp_root).unwrap();

        let mut panel = PanelState::new(temp_root.clone());
        let sub_dir = panel
            .with_active_tab(|tab, m, s| tab.create_directory("subdir_alpha", m, s))
            .unwrap();
        let created_file = panel
            .with_active_tab(|tab, m, s| tab.create_empty_file("notes.md", m, s))
            .unwrap();
        assert!(created_file.is_file());
        assert_eq!(
            panel.tab().focused_entry().map(|e| e.name.as_str()),
            Some("notes.md")
        );

        panel.open_tab_at(sub_dir.clone());
        assert_eq!(panel.tabs.len(), 2);
        assert_eq!(panel.active_tab, 1);
        assert_eq!(panel.tab().title(), "subdir_alpha");

        // Switch back to root tab and verify computed directory size updates `stats()`.
        panel.switch_tab_offset(-1);
        let updated = panel.with_active_tab(|tab, _, _| {
            let ok = tab.set_dir_computed_size(&sub_dir, 4096);
            tab.focus_entry_by_name("subdir_alpha");
            tab.toggle_mark_at_cursor(false);
            ok
        });
        assert!(updated);
        let (marked_items, _, marked_bytes, total_bytes) = panel.tab().stats();
        assert_eq!(marked_items, 1);
        assert_eq!(marked_bytes, 4096);
        assert!(total_bytes >= 4096);

        let _ = fs::remove_dir_all(&temp_root);
    }

    #[test]
    fn byte_and_timestamp_format_modes_work() {
        assert_eq!(format_bytes_mode(512, ByteFormatMode::Binary), "512 B");
        assert_eq!(format_bytes_mode(2048, ByteFormatMode::Binary), "2.0 KiB");
        assert_eq!(
            format_bytes_mode(1_048_576, ByteFormatMode::Binary),
            "1.0 MiB"
        );
        assert_eq!(
            format_bytes_mode(1_500_000, ByteFormatMode::Decimal),
            "1.5 MB"
        );
        assert_eq!(format_bytes_mode(12_345, ByteFormatMode::Exact), "12,345 B");

        let tz = TimeZone::UTC;
        // 2026-12-23 15:30:00 UTC
        let now = 1_798_039_800i64;
        assert_eq!(
            format_timestamp_mode_at(0, now, tz.clone(), TimeFormatMode::Relative, false),
            "—"
        );
        assert_eq!(
            format_timestamp_mode_at(now - 10, now, tz.clone(), TimeFormatMode::Relative, false),
            "刚刚"
        );
        assert_eq!(
            format_timestamp_mode_at(now - 10, now, tz.clone(), TimeFormatMode::Relative, true),
            "Just now"
        );
        assert_eq!(
            format_timestamp_mode_at(
                now - 14 * 60,
                now,
                tz.clone(),
                TimeFormatMode::Relative,
                false
            ),
            "14 分钟前"
        );
        assert_eq!(
            format_timestamp_mode_at(
                now - 14 * 60,
                now,
                tz.clone(),
                TimeFormatMode::Relative,
                true
            ),
            "14m ago"
        );
        // 4 hours 10 mins earlier same day -> 11:20
        assert_eq!(
            format_timestamp_mode_at(
                now - (4 * 3600 + 10 * 60),
                now,
                tz.clone(),
                TimeFormatMode::Relative,
                false
            ),
            "今天 11:20"
        );
        assert_eq!(
            format_timestamp_mode_at(
                now - (4 * 3600 + 10 * 60),
                now,
                tz.clone(),
                TimeFormatMode::Relative,
                true
            ),
            "Today 11:20"
        );
        assert_eq!(
            format_timestamp_mode_at(
                now - 86_400,
                now,
                tz.clone(),
                TimeFormatMode::Relative,
                false
            ),
            "昨天"
        );
        assert_eq!(
            format_timestamp_mode_at(
                now - 86_400,
                now,
                tz.clone(),
                TimeFormatMode::Relative,
                true
            ),
            "Yesterday"
        );
        assert_eq!(
            format_timestamp_mode_at(
                now - 3 * 86_400,
                now,
                tz.clone(),
                TimeFormatMode::Relative,
                false
            ),
            "3 天前"
        );
        assert_eq!(
            format_timestamp_mode_at(
                now - 3 * 86_400,
                now,
                tz.clone(),
                TimeFormatMode::Relative,
                true
            ),
            "3d ago"
        );
        assert_eq!(
            format_timestamp_mode_at(
                now - 10 * 86_400,
                now,
                tz.clone(),
                TimeFormatMode::Relative,
                false
            ),
            "2026-12-13"
        );
        assert_eq!(
            format_timestamp_mode_at(now, now, tz, TimeFormatMode::Iso, false),
            "2026-12-23 15:30"
        );
    }

    #[test]
    fn panel_dirs_first_natural_sort_and_filter_modes_work() {
        let cwd = std::env::current_dir().unwrap();
        let mut panel = PanelState::new(cwd);
        panel.with_active_tab(|tab, m, s| {
            let items = vec![
                DirEntry::from_virtual("file10.rs".into(), "file10.rs".into(), false, 10, 100),
                DirEntry::from_virtual("file2.rs".into(), "file2.rs".into(), false, 20, 100),
                DirEntry::from_virtual("zeta_dir".into(), "zeta_dir".into(), true, 0, 100),
                DirEntry::from_virtual("alpha.toml".into(), "alpha.toml".into(), false, 30, 100),
            ];
            tab.load_virtual_entries(
                VirtualPaneMode::BranchView {
                    root: PathBuf::from("."),
                },
                items,
                m,
                s,
            );
        });

        let visible_names = |p: &PanelState| -> Vec<String> {
            let t = p.tab();
            t.visible_indices
                .iter()
                .map(|&ix| t.entries[ix as usize].name.clone())
                .collect()
        };

        // Default: dirs_first=true, natural_sort=true -> `..`, `zeta_dir`, `alpha.toml`, `file2.rs`, `file10.rs`
        assert_eq!(
            visible_names(&panel),
            vec!["..", "zeta_dir", "alpha.toml", "file2.rs", "file10.rs"]
        );

        // Disable natural_sort -> `file10.rs` comes before `file2.rs`
        panel.set_natural_sort(false);
        assert_eq!(
            visible_names(&panel),
            vec!["..", "zeta_dir", "alpha.toml", "file10.rs", "file2.rs"]
        );

        // Disable dirs_first -> `zeta_dir` sorts alphabetically after `file2.rs`
        panel.set_dirs_first(false);
        assert_eq!(
            visible_names(&panel),
            vec!["..", "alpha.toml", "file10.rs", "file2.rs", "zeta_dir"]
        );

        // Restore natural sort + dirs_first and test Fuzzy vs Substring vs Wildcard
        panel.set_list_options(true, true, PanelFilterMode::Fuzzy);
        panel.with_active_tab(|tab, m, s| tab.set_filter("f10rs".to_string(), m, s));
        assert_eq!(visible_names(&panel), vec!["..", "file10.rs"]);

        panel.set_filter_mode(PanelFilterMode::Substring);
        assert_eq!(visible_names(&panel), vec![".."]);
        panel.with_active_tab(|tab, m, s| tab.set_filter("ILE10".to_string(), m, s));
        assert_eq!(visible_names(&panel), vec!["..", "file10.rs"]);

        panel.set_filter_mode(PanelFilterMode::Wildcard);
        panel.with_active_tab(|tab, m, s| tab.set_filter("*.rs".to_string(), m, s));
        assert_eq!(visible_names(&panel), vec!["..", "file2.rs", "file10.rs"]);
        panel.with_active_tab(|tab, m, s| tab.set_filter("file?.rs".to_string(), m, s));
        assert_eq!(visible_names(&panel), vec!["..", "file2.rs"]);
    }
}
