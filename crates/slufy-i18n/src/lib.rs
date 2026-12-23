use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Locale {
    #[default]
    ZhCn,
    EnUs,
}

impl Locale {
    pub fn from_code(code: &str) -> Self {
        let lower = code.trim().to_ascii_lowercase();
        if lower.starts_with("en") {
            Self::EnUs
        } else {
            Self::ZhCn
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::ZhCn => "zh-CN",
            Self::EnUs => "en-US",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::ZhCn => "中文",
            Self::EnUs => "EN",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::ZhCn => Self::EnUs,
            Self::EnUs => Self::ZhCn,
        }
    }

    pub const fn is_en(self) -> bool {
        matches!(self, Self::EnUs)
    }
}

/// Zero-allocation bilingual inline text helper.
#[inline]
pub const fn tr(locale: Locale, zh: &'static str, en: &'static str) -> &'static str {
    match locale {
        Locale::ZhCn => zh,
        Locale::EnUs => en,
    }
}

/// Zero-allocation bilingual UI string catalog (Fluent-compatible keys).
#[derive(Debug, Clone, Copy)]
pub struct UiStrings {
    pub subtitle: &'static str,
    pub menu_file: &'static str,
    pub menu_mark: &'static str,
    pub menu_view: &'static str,
    pub menu_tools: &'static str,
    pub menu_net: &'static str,
    pub menu_help: &'static str,
    pub split_horizontal: &'static str,
    pub split_vertical: &'static str,
    pub dir_tree: &'static str,
    pub thumbnails: &'static str,
    pub search: &'static str,
    pub hotlist: &'static str,
    pub bench_100k: &'static str,
    pub exit_bench_100k: &'static str,
    pub quick_view: &'static str,
    pub commands: &'static str,
    pub settings: &'static str,
    pub col_name: &'static str,
    pub col_ext: &'static str,
    pub col_size: &'static str,
    pub col_modified: &'static str,
    pub action_rename: &'static str,
    pub action_view: &'static str,
    pub action_edit: &'static str,
    pub action_copy: &'static str,
    pub action_move: &'static str,
    pub action_mkdir: &'static str,
    pub action_delete: &'static str,
    pub action_preview: &'static str,
    pub action_palette: &'static str,
    pub f2_rename: &'static str,
    pub f3_view: &'static str,
    pub f4_edit: &'static str,
    pub f5_copy: &'static str,
    pub f6_move: &'static str,
    pub f7_mkdir: &'static str,
    pub f8_delete: &'static str,
    pub ctrl_q_preview: &'static str,
    pub ctrl_k_palette: &'static str,
    pub bottom_hint: &'static str,
    pub filter_placeholder: &'static str,
    pub cmdline_placeholder: &'static str,
    pub cmdline_insert: &'static str,
    pub cmdline_run: &'static str,
    pub parent_dir_tag: &'static str,
    pub parent_dir_mod: &'static str,
    pub dir_tag: &'static str,
    pub vol_free: &'static str,
    pub vol_total: &'static str,
    pub read_label: &'static str,
    pub view_label: &'static str,
    pub sidebar: &'static str,
    pub sidebar_favorites: &'static str,
    pub sidebar_drives: &'static str,
    pub sidebar_remote: &'static str,
    pub source_pane_badge: &'static str,
    pub target_pane_badge: &'static str,
    pub command_hub_placeholder: &'static str,
    pub settings_center: &'static str,
    pub settings_autosave_hint: &'static str,
    pub reset_label: &'static str,
    pub collapse_label: &'static str,
    pub cancel_label: &'static str,
}

pub const ZH_CN: UiStrings = UiStrings {
    subtitle: "双面板文件工作台",
    menu_file: "文件",
    menu_mark: "选择",
    menu_view: "视图",
    menu_tools: "工具",
    menu_net: "网络",
    menu_help: "帮助",
    split_horizontal: "分栏",
    split_vertical: "上下分栏",
    dir_tree: "目录树",
    thumbnails: "缩略图",
    search: "搜索",
    hotlist: "收藏",
    bench_100k: "100K 压测",
    exit_bench_100k: "退出 100K",
    quick_view: "预览",
    commands: "命令",
    settings: "设置",
    col_name: "名称",
    col_ext: "扩展名",
    col_size: "大小",
    col_modified: "修改时间",
    action_rename: "重命名",
    action_view: "查看",
    action_edit: "编辑",
    action_copy: "复制",
    action_move: "移动",
    action_mkdir: "新建目录",
    action_delete: "删除",
    action_preview: "预览",
    action_palette: "命令",
    #[cfg(target_os = "macos")]
    f2_rename: "⇧⏎ 重命名",
    #[cfg(not(target_os = "macos"))]
    f2_rename: "F2 重命名",
    #[cfg(target_os = "macos")]
    f3_view: "⌥⌘Y 查看",
    #[cfg(not(target_os = "macos"))]
    f3_view: "F3 查看",
    #[cfg(target_os = "macos")]
    f4_edit: "⌘E 编辑",
    #[cfg(not(target_os = "macos"))]
    f4_edit: "F4 编辑",
    #[cfg(target_os = "macos")]
    f5_copy: "⌃⌘C 复制",
    #[cfg(not(target_os = "macos"))]
    f5_copy: "F5 复制",
    #[cfg(target_os = "macos")]
    f6_move: "⌃⌘M 移动",
    #[cfg(not(target_os = "macos"))]
    f6_move: "F6 移动",
    #[cfg(target_os = "macos")]
    f7_mkdir: "⇧⌘N 新建目录",
    #[cfg(not(target_os = "macos"))]
    f7_mkdir: "F7 新建目录",
    #[cfg(target_os = "macos")]
    f8_delete: "⌘⌫ 删除",
    #[cfg(not(target_os = "macos"))]
    f8_delete: "F8 删除",
    #[cfg(target_os = "macos")]
    ctrl_q_preview: "⌘Y 预览",
    #[cfg(not(target_os = "macos"))]
    ctrl_q_preview: "Ctrl+Q 预览",
    #[cfg(target_os = "macos")]
    ctrl_k_palette: "⌘K 命令",
    #[cfg(not(target_os = "macos"))]
    ctrl_k_palette: "Ctrl+K 命令",
    #[cfg(target_os = "macos")]
    bottom_hint: "⌘? 帮助 · Tab 切面板 · ⇧⌘F 搜索 · ⌘, 设置",
    #[cfg(not(target_os = "macos"))]
    bottom_hint: "F1 帮助 · Tab 切面板 · Alt+F7 搜索 · Ctrl+, 设置",
    filter_placeholder: "过滤 (/)",
    cmdline_placeholder: "输入命令（支持 %P %N %T %S 宏，如 echo %P%N，回车执行）",
    cmdline_insert: "插入文件名",
    cmdline_run: "执行",
    parent_dir_tag: "<上级>",
    parent_dir_mod: "上级目录",
    dir_tag: "<目录>",
    vol_free: "可用",
    vol_total: "共",
    read_label: "读取",
    view_label: "视图",
    sidebar: "侧边栏",
    sidebar_favorites: "收藏目录",
    sidebar_drives: "磁盘设备",
    sidebar_remote: "远程挂载",
    source_pane_badge: "源面板",
    target_pane_badge: "目标面板",
    command_hub_placeholder: "搜索文件、命令或直接切换设置...",
    settings_center: "设置中心",
    settings_autosave_hint: "所有更改即时生效并自动保存至 config.toml",
    reset_label: "重置",
    collapse_label: "收起",
    cancel_label: "取消",
};

pub const EN_US: UiStrings = UiStrings {
    subtitle: "Dual-Pane File Workbench",
    menu_file: "File",
    menu_mark: "Mark",
    menu_view: "View",
    menu_tools: "Tools",
    menu_net: "Net",
    menu_help: "Help",
    split_horizontal: "Split",
    split_vertical: "Vertical",
    dir_tree: "Tree",
    thumbnails: "Grid",
    search: "Search",
    hotlist: "Hotlist",
    bench_100k: "100K Bench",
    exit_bench_100k: "Exit 100K",
    quick_view: "Preview",
    commands: "Commands",
    settings: "Settings",
    col_name: "Name",
    col_ext: "Ext",
    col_size: "Size",
    col_modified: "Modified",
    action_rename: "Rename",
    action_view: "View",
    action_edit: "Edit",
    action_copy: "Copy",
    action_move: "Move",
    action_mkdir: "Mkdir",
    action_delete: "Delete",
    action_preview: "Preview",
    action_palette: "Palette",
    #[cfg(target_os = "macos")]
    f2_rename: "⇧⏎ Rename",
    #[cfg(not(target_os = "macos"))]
    f2_rename: "F2 Rename",
    #[cfg(target_os = "macos")]
    f3_view: "⌥⌘Y View",
    #[cfg(not(target_os = "macos"))]
    f3_view: "F3 View",
    #[cfg(target_os = "macos")]
    f4_edit: "⌘E Edit",
    #[cfg(not(target_os = "macos"))]
    f4_edit: "F4 Edit",
    #[cfg(target_os = "macos")]
    f5_copy: "⌃⌘C Copy",
    #[cfg(not(target_os = "macos"))]
    f5_copy: "F5 Copy",
    #[cfg(target_os = "macos")]
    f6_move: "⌃⌘M Move",
    #[cfg(not(target_os = "macos"))]
    f6_move: "F6 Move",
    #[cfg(target_os = "macos")]
    f7_mkdir: "⇧⌘N Mkdir",
    #[cfg(not(target_os = "macos"))]
    f7_mkdir: "F7 Mkdir",
    #[cfg(target_os = "macos")]
    f8_delete: "⌘⌫ Delete",
    #[cfg(not(target_os = "macos"))]
    f8_delete: "F8 Delete",
    #[cfg(target_os = "macos")]
    ctrl_q_preview: "⌘Y Preview",
    #[cfg(not(target_os = "macos"))]
    ctrl_q_preview: "Ctrl+Q Preview",
    #[cfg(target_os = "macos")]
    ctrl_k_palette: "⌘K Palette",
    #[cfg(not(target_os = "macos"))]
    ctrl_k_palette: "Ctrl+K Palette",
    #[cfg(target_os = "macos")]
    bottom_hint: "⌘? Help · Tab Switch · ⇧⌘F Search · ⌘, Settings",
    #[cfg(not(target_os = "macos"))]
    bottom_hint: "F1 Help · Tab Switch · Alt+F7 Search · Ctrl+, Settings",
    filter_placeholder: "Filter (/)",
    cmdline_placeholder: "Run shell command (%P %N %T %S macros, e.g. echo %P%N)",
    cmdline_insert: "Insert Name",
    cmdline_run: "Run",
    parent_dir_tag: "<UP>",
    parent_dir_mod: "Parent Dir",
    dir_tag: "<DIR>",
    vol_free: "free",
    vol_total: "total",
    read_label: "Read",
    view_label: "View",
    sidebar: "Sidebar",
    sidebar_favorites: "Favorites",
    sidebar_drives: "Drives",
    sidebar_remote: "Remote Sites",
    source_pane_badge: "Source",
    target_pane_badge: "Target",
    command_hub_placeholder: "Search files, commands, or toggle settings...",
    settings_center: "Settings Center",
    settings_autosave_hint: "Changes apply instantly and auto-save to config.toml",
    reset_label: "Reset",
    collapse_label: "Collapse",
    cancel_label: "Cancel",
};

pub fn strings_for(locale: Locale) -> &'static UiStrings {
    match locale {
        Locale::ZhCn => &ZH_CN,
        Locale::EnUs => &EN_US,
    }
}

/// Parsed legacy `wcmd_*.lng` language pack.
#[derive(Debug, Clone, Default)]
pub struct WcmdLngPack {
    pub title: String,
    pub codepage: Option<u32>,
    pub entries: BTreeMap<u32, String>,
}

/// Imports a legacy `wcmd_*.lng` file (`<id>="Translated Text"`).
pub fn import_wcmd_lng(content: &str) -> WcmdLngPack {
    let mut pack = WcmdLngPack::default();
    let mut lines = content.lines();
    if let Some(first) = lines.next() {
        pack.title = first.trim().to_string();
    }
    for raw in lines {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim();
            if key.eq_ignore_ascii_case("codepage") {
                pack.codepage = v.trim().parse::<u32>().ok();
                continue;
            }
            if let Ok(id) = key.parse::<u32>() {
                let text = v
                    .trim()
                    .trim_matches('"')
                    .replace("\\n", "\n")
                    .replace("\\t", "\t");
                pack.entries.insert(id, text);
            }
        }
    }
    pack
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bilingual_lookup_and_wcmd_lng_import_work() {
        assert_eq!(strings_for(Locale::ZhCn).col_name, "名称");
        assert_eq!(strings_for(Locale::EnUs).col_name, "Name");
        assert_eq!(Locale::from_code("en-US"), Locale::EnUs);
        assert_eq!(Locale::from_code("zh-CN"), Locale::ZhCn);

        let sample = "Chinese (Simplified)\ncodepage=936\n1072=\"F3 查看\"\n1073=\"F4 编辑\"\n";
        let pack = import_wcmd_lng(sample);
        assert_eq!(pack.title, "Chinese (Simplified)");
        assert_eq!(pack.codepage, Some(936));
        assert_eq!(pack.entries.get(&1072).map(String::as_str), Some("F3 查看"));
        assert_eq!(pack.entries.get(&1073).map(String::as_str), Some("F4 编辑"));
    }

    #[test]
    fn shortcut_labels_match_host_platform() {
        for loc in [Locale::ZhCn, Locale::EnUs] {
            let s = strings_for(loc);
            let fields = [
                s.f2_rename,
                s.f3_view,
                s.f4_edit,
                s.f5_copy,
                s.f6_move,
                s.f7_mkdir,
                s.f8_delete,
                s.ctrl_q_preview,
                s.ctrl_k_palette,
                s.bottom_hint,
            ];
            #[cfg(target_os = "macos")]
            {
                for text in fields {
                    assert!(
                        !text.contains("Ctrl+") && !text.contains("Alt+"),
                        "macOS i18n label must not contain Windows modifiers: {text}"
                    );
                    for fk in ["F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8"] {
                        assert!(
                            !text.contains(fk),
                            "macOS i18n label must not contain Windows function key {fk}: {text}"
                        );
                    }
                }
            }
            #[cfg(not(target_os = "macos"))]
            {
                assert!(s.f5_copy.starts_with("F5 "));
                assert!(s.f6_move.starts_with("F6 "));
                assert!(s.bottom_hint.contains("F1"));
                for text in fields {
                    assert!(
                        !text
                            .chars()
                            .any(|c| matches!(c, '⌘' | '⌃' | '⌥' | '⇧' | '⌫' | '⏎')),
                        "Windows/Linux i18n label must not contain macOS glyphs: {text}"
                    );
                }
            }
        }
    }
}
