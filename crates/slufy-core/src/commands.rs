use nucleo_matcher::{
    Matcher, Utf32Str,
    pattern::{CaseMatching, Normalization, Pattern},
};

/// Numeric identifier compatible with `TOTALCMD.INC` (`cm_*` command table).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CommandId(pub u16);

impl CommandId {
    pub const SRC_THUMBS: Self = Self(269);
    pub const CUSTOM_COLUMNS: Self = Self(270);
    pub const SRC_QUICK_VIEW: Self = Self(304);
    pub const VERTICAL_PANELS: Self = Self(305);
    pub const SRC_BY_NAME: Self = Self(321);
    pub const SRC_BY_EXT: Self = Self(322);
    pub const SRC_BY_SIZE: Self = Self(323);
    pub const SRC_BY_DATETIME: Self = Self(324);
    pub const SRC_NEG_ORDER: Self = Self(330);
    pub const CONFIG_SETTINGS: Self = Self(490);
    pub const SEARCH_FOR: Self = Self(501);
    pub const SET_ATTRIB: Self = Self(502);
    pub const SYSTEM_INFO: Self = Self(506);
    pub const PACK_FILES: Self = Self(508);
    pub const UNPACK_FILES: Self = Self(509);
    pub const EXECUTE_DOS: Self = Self(511);
    pub const TEST_ARCHIVE: Self = Self(518);
    pub const SELECT_ALL: Self = Self(523);
    pub const CLEAR_ALL: Self = Self(524);
    pub const EXCHANGE_SELECTION: Self = Self(525);
    pub const DIRECTORY_HOTLIST: Self = Self(526);
    pub const SELECT_CURRENT_EXT: Self = Self(527);
    pub const EXCHANGE_PANELS: Self = Self(531);
    pub const MATCH_SRC: Self = Self(532);
    pub const REREAD_SOURCE: Self = Self(540);
    pub const FTP_CONNECT: Self = Self(550);
    pub const FTP_DISCONNECT: Self = Self(552);
    pub const TRANSFER_QUEUE: Self = Self(559);
    pub const PLUGIN_MANAGER: Self = Self(560);
    pub const SPLIT_FILE: Self = Self(561);
    pub const ENCODE_DECODE_FILE: Self = Self(562);
    pub const CRC_CREATE: Self = Self(564);
    pub const CRC_VERIFY: Self = Self(565);
    pub const GO_TO_PREV_DIR: Self = Self(570);
    pub const GO_TO_NEXT_DIR: Self = Self(571);
    pub const DIRECTORY_HISTORY: Self = Self(572);
    pub const HELP_INDEX: Self = Self(610);
    pub const LIST_VIEWER: Self = Self(903);
    pub const EDIT_FILE: Self = Self(904);
    pub const COPY_FILES: Self = Self(905);
    pub const MOVE_FILES: Self = Self(906);
    pub const MKDIR: Self = Self(907);
    pub const DELETE_FILES: Self = Self(908);
    pub const RETURN_ACTION: Self = Self(1001);
    pub const RENAME_SINGLE_FILE: Self = Self(1007);
    pub const GO_TO_ROOT: Self = Self(2001);
    pub const GO_TO_PARENT: Self = Self(2002);
    pub const CUT_TO_CLIPBOARD: Self = Self(2007);
    pub const COPY_TO_CLIPBOARD: Self = Self(2008);
    pub const PASTE_FROM_CLIPBOARD: Self = Self(2009);
    pub const SWITCH_HID_SYS: Self = Self(2011);
    pub const COUNT_DIR_CONTENT: Self = Self(2014);
    pub const COPY_NAMES_TO_CLIP: Self = Self(2017);
    pub const COPY_FULL_NAMES_TO_CLIP: Self = Self(2018);
    pub const INSERT_FILENAME_CMDLINE: Self = Self(2019);
    pub const FILE_SYNC: Self = Self(2020);
    pub const INSERT_FULLPATH_CMDLINE: Self = Self(2021);
    pub const COMPARE_FILES_BY_CONTENT: Self = Self(2022);
    pub const DIR_BRANCH: Self = Self(2026);
    pub const PRINT_DIR_HTML: Self = Self(2027);
    pub const MULTI_RENAME_FILES: Self = Self(2400);
    pub const CONTEXT_MENU: Self = Self(2500);
    pub const EDIT_COMMENT: Self = Self(2700);
    pub const EDIT_PATH: Self = Self(2912);
    pub const COMMAND_BROWSER: Self = Self(2924);
    pub const EDIT_NEW_FILE: Self = Self(2931);
    pub const SWITCH_DARK_MODE: Self = Self(2950);
    pub const OPEN_NEW_TAB: Self = Self(3001);
    pub const OPEN_TAB_BACKGROUND: Self = Self(3002);
    pub const OPEN_DIR_IN_NEW_TAB: Self = Self(3003);
    pub const SWITCH_NEXT_TAB: Self = Self(3005);
    pub const SWITCH_PREV_TAB: Self = Self(3006);
    pub const CLOSE_CURRENT_TAB: Self = Self(3007);
    pub const TOGGLE_TAB_LOCK: Self = Self(3010);
    pub const CLOSE_DUPLICATE_TABS: Self = Self(3017);
    pub const QUICK_FILTER: Self = Self(3019);
    pub const SEPARATE_TREE: Self = Self(3200);
    pub const FOCUS_CMDLINE: Self = Self(4003);
    /// Slufy extension ID (>= 9900) for the 100,000-row virtual list benchmark.
    pub const TOGGLE_BENCH_100K: Self = Self(9901);
    /// Slufy extension ID (>= 9900) to reveal entry in Explorer / Finder / File Manager.
    pub const REVEAL_IN_SHELL: Self = Self(9902);
    /// Slufy extension ID (>= 9900) for permanent delete bypassing Recycle Bin / Trash.
    pub const DELETE_PERMANENT: Self = Self(9903);
    /// Slufy extension ID (>= 9900) for duplicate file finder.
    pub const FIND_DUPLICATES: Self = Self(9904);
    /// Slufy extension ID (>= 9900) for TSV/CSV file list export.
    pub const EXPORT_FILE_LIST: Self = Self(9905);
    /// Slufy extension ID (>= 9900) for cross-app external file drag-out handoff.
    pub const DRAG_OUT_EXTERNAL: Self = Self(9906);
    /// Slufy extension ID (>= 9900) for switching UI language (`zh-CN` / `en-US`).
    pub const SWITCH_LANGUAGE: Self = Self(9907);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandCategory {
    Navigation,
    FileOps,
    Selection,
    Sorting,
    Tabs,
    View,
    Tools,
}

impl CommandCategory {
    pub fn label(self) -> &'static str {
        self.label_for(false)
    }

    pub const fn label_en(self) -> &'static str {
        match self {
            Self::Navigation => "Navigation & Panes",
            Self::FileOps => "Files & Viewer",
            Self::Selection => "Selection & Marks",
            Self::Sorting => "Sorting",
            Self::Tabs => "Tabs",
            Self::View => "View & Diagnostics",
            Self::Tools => "Tools & Commands",
        }
    }

    pub const fn label_for(self, is_en: bool) -> &'static str {
        if is_en {
            self.label_en()
        } else {
            match self {
                Self::Navigation => "导航与面板",
                Self::FileOps => "文件与查看",
                Self::Selection => "标记与选择",
                Self::Sorting => "排序",
                Self::Tabs => "标签页",
                Self::View => "视图与诊断",
                Self::Tools => "工具与命令",
            }
        }
    }
}

/// Host OS keyboard shortcut profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutPlatform {
    /// macOS (Apple HIG + Finder + dual-pane orthodox conventions).
    MacOs,
    /// Windows & Linux (Total Commander conventions).
    WindowsLinux,
}

impl ShortcutPlatform {
    /// Returns the shortcut profile for the current compilation target OS.
    pub const fn current() -> Self {
        #[cfg(target_os = "macos")]
        {
            Self::MacOs
        }
        #[cfg(not(target_os = "macos"))]
        {
            Self::WindowsLinux
        }
    }

    pub const fn is_macos(self) -> bool {
        matches!(self, Self::MacOs)
    }

    /// Display label for the primary confirm key (`⏎` on macOS, `Enter` on Windows/Linux).
    pub const fn enter_key(self) -> &'static str {
        match self {
            Self::MacOs => "⏎",
            Self::WindowsLinux => "Enter",
        }
    }

    /// Display label for the escape key (`⎋` on macOS, `Esc` on Windows/Linux).
    pub const fn esc_key(self) -> &'static str {
        match self {
            Self::MacOs => "⎋",
            Self::WindowsLinux => "Esc",
        }
    }

    /// Human-readable OS shortcut profile name.
    pub const fn label(self) -> &'static str {
        match self {
            Self::MacOs => "macOS",
            Self::WindowsLinux => "Windows / Linux",
        }
    }
}

#[derive(Debug, Clone)]
pub struct CommandDef {
    pub id: CommandId,
    pub code: &'static str,
    pub title: &'static str,
    pub title_en: &'static str,
    pub category: CommandCategory,
    /// Primary shortcut display string for Windows and Linux.
    pub shortcut: Option<&'static str>,
    /// Primary shortcut display string for macOS (`⌃⌥⇧⌘` Apple HIG notation).
    pub macos_shortcut: Option<&'static str>,
}

impl CommandDef {
    /// Returns the localized command title for English (`is_en = true`) or Chinese (`false`).
    pub const fn title_for(&self, is_en: bool) -> &'static str {
        if is_en { self.title_en } else { self.title }
    }

    /// Returns the shortcut display string for the specified OS profile.
    pub const fn shortcut_for(&self, platform: ShortcutPlatform) -> Option<&'static str> {
        match platform {
            ShortcutPlatform::MacOs => self.macos_shortcut,
            ShortcutPlatform::WindowsLinux => self.shortcut,
        }
    }

    /// Returns the shortcut display string for the current host OS.
    pub const fn display_shortcut(&self) -> Option<&'static str> {
        self.shortcut_for(ShortcutPlatform::current())
    }
}

/// Looks up the display shortcut for a `CommandId` on the specified OS profile.
pub fn command_shortcut_for(id: CommandId, platform: ShortcutPlatform) -> Option<&'static str> {
    if id == CommandId::COMMAND_BROWSER {
        return Some(match platform {
            ShortcutPlatform::MacOs => "⌘K",
            ShortcutPlatform::WindowsLinux => "Ctrl+K",
        });
    }
    builtin_commands()
        .iter()
        .find(|cmd| cmd.id == id)
        .and_then(|cmd| cmd.shortcut_for(platform))
}

/// Looks up the display shortcut for a `CommandId` on the current host OS.
pub fn command_shortcut(id: CommandId) -> Option<&'static str> {
    command_shortcut_for(id, ShortcutPlatform::current())
}

/// Looks up a compact single-key shortcut label suitable for the bottom action bar.
pub fn compact_command_shortcut_for(
    id: CommandId,
    platform: ShortcutPlatform,
) -> Option<&'static str> {
    if id == CommandId::DELETE_FILES {
        return Some(match platform {
            ShortcutPlatform::MacOs => "⌘⌫",
            ShortcutPlatform::WindowsLinux => "F8",
        });
    }
    command_shortcut_for(id, platform)
}

/// Looks up a compact single-key shortcut label for the current host OS.
pub fn compact_command_shortcut(id: CommandId) -> Option<&'static str> {
    compact_command_shortcut_for(id, ShortcutPlatform::current())
}

/// Looks up the effective display shortcut for `id`, taking user `custom` overrides
/// (keyed by `CommandDef::code`, where an empty string `""` means explicitly unbound)
/// into account before falling back to `command_shortcut_for(id, platform)`.
pub fn effective_shortcut_for(
    id: CommandId,
    platform: ShortcutPlatform,
    custom: &std::collections::BTreeMap<String, String>,
) -> Option<String> {
    if let Some(cmd) = builtin_commands().iter().find(|c| c.id == id)
        && let Some(override_chord) = custom.get(cmd.code)
    {
        let trimmed = override_chord.trim();
        return (!trimmed.is_empty()).then(|| trimmed.to_string());
    }
    if id == CommandId::COMMAND_BROWSER
        && let Some(override_chord) = custom.get("cm_CommandBrowser")
    {
        let trimmed = override_chord.trim();
        return (!trimmed.is_empty()).then(|| trimmed.to_string());
    }
    command_shortcut_for(id, platform).map(str::to_string)
}

/// Looks up the effective display shortcut for `id` on the current host OS.
pub fn effective_shortcut(
    id: CommandId,
    custom: &std::collections::BTreeMap<String, String>,
) -> Option<String> {
    effective_shortcut_for(id, ShortcutPlatform::current(), custom)
}

/// Converts a human-readable display chord (such as `"Ctrl+Shift+T"`, `"F5"`, `"Shift+Del"`,
/// `"Alt++"`, or `"⇧⌘F"`) into GPUI's keybinding string format (such as `"ctrl-shift-t"`,
/// `"f5"`, `"shift-delete"`, `"alt-+"`, or `"shift-cmd-f"`).
pub fn normalize_gpui_keystroke_for_bind(chord: &str) -> String {
    let primary = chord.split(" / ").next().unwrap_or(chord).trim();
    if primary.is_empty() {
        return String::new();
    }

    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut cmd = false;
    let mut rest = primary;

    loop {
        rest = rest.trim_start();
        if let Some(after) = rest.strip_prefix('⌃') {
            ctrl = true;
            rest = after;
            continue;
        }
        if let Some(after) = rest.strip_prefix('⌥') {
            alt = true;
            rest = after;
            continue;
        }
        if let Some(after) = rest.strip_prefix('⇧') {
            shift = true;
            rest = after;
            continue;
        }
        if let Some(after) = rest.strip_prefix('⌘') {
            cmd = true;
            rest = after;
            continue;
        }

        let mut matched_prefix = false;
        for (prefix, flag) in [
            ("control", 0u8),
            ("ctrl", 0),
            ("option", 1),
            ("opt", 1),
            ("alt", 1),
            ("shift", 2),
            ("command", 3),
            ("super", 3),
            ("meta", 3),
            ("cmd", 3),
            ("win", 3),
        ] {
            if rest.len() > prefix.len() && rest.is_char_boundary(prefix.len()) {
                let head = &rest[..prefix.len()];
                let tail = &rest[prefix.len()..];
                if head.eq_ignore_ascii_case(prefix)
                    && let Some(after_sep) =
                        tail.strip_prefix('+').or_else(|| tail.strip_prefix('-'))
                    && !after_sep.trim().is_empty()
                {
                    match flag {
                        0 => ctrl = true,
                        1 => alt = true,
                        2 => shift = true,
                        _ => cmd = true,
                    }
                    rest = after_sep;
                    matched_prefix = true;
                    break;
                }
            }
        }
        if !matched_prefix {
            break;
        }
    }

    let raw_key = rest.trim();
    if raw_key.is_empty() {
        return String::new();
    }

    let key = match raw_key.to_ascii_lowercase().as_str() {
        "del" | "delete" | "⌦" => "delete".to_string(),
        "esc" | "escape" | "⎋" => "escape".to_string(),
        "enter" | "return" | "⏎" | "↩" => "enter".to_string(),
        "bksp" | "backspace" | "⌫" => "backspace".to_string(),
        "ins" | "insert" => "insert".to_string(),
        "pgup" | "pageup" => "pageup".to_string(),
        "pgdn" | "pagedown" => "pagedown".to_string(),
        "space" | "␣" => "space".to_string(),
        "tab" | "⇥" => "tab".to_string(),
        "↑" => "up".to_string(),
        "↓" => "down".to_string(),
        "←" => "left".to_string(),
        "→" => "right".to_string(),
        "plus" => "+".to_string(),
        "minus" => "-".to_string(),
        "comma" => ",".to_string(),
        "period" => ".".to_string(),
        "slash" => "/".to_string(),
        "backslash" => "\\".to_string(),
        "backtick" | "grave" => "`".to_string(),
        other => other.to_string(),
    };

    let mut out = String::new();
    if ctrl {
        out.push_str("ctrl-");
    }
    if alt {
        out.push_str("alt-");
    }
    if shift {
        out.push_str("shift-");
    }
    if cmd {
        out.push_str("cmd-");
    }
    out.push_str(&key);
    out
}

/// Checks whether `chord` conflicts with any other command's effective shortcut
/// (ignoring `ignore_id`, comparing normalized keystrokes case-insensitively).
pub fn find_shortcut_conflict(
    ignore_id: CommandId,
    chord: &str,
    platform: ShortcutPlatform,
    custom: &std::collections::BTreeMap<String, String>,
) -> Option<&'static CommandDef> {
    let needle = normalize_gpui_keystroke_for_bind(chord);
    if needle.is_empty() {
        return None;
    }
    builtin_commands().iter().find(|cmd| {
        if cmd.id == ignore_id {
            return false;
        }
        let Some(effective) = effective_shortcut_for(cmd.id, platform, custom) else {
            return false;
        };
        effective
            .split(" / ")
            .any(|part| normalize_gpui_keystroke_for_bind(part) == needle)
    })
}

pub fn builtin_commands() -> &'static [CommandDef] {
    const COMMANDS: &[CommandDef] = &[
        CommandDef {
            id: CommandId::RETURN_ACTION,
            code: "cm_Return",
            title: "打开光标所在项（进入目录或调用系统默认程序打开文件）",
            title_en: "Open focused item (enter folder or open file with default app)",
            category: CommandCategory::FileOps,
            shortcut: Some("Enter"),
            macos_shortcut: Some("⏎ / ⌘↓"),
        },
        CommandDef {
            id: CommandId::LIST_VIEWER,
            code: "cm_List",
            title: "使用 Lister 查看当前文件（文本 / 十六进制内存映射）",
            title_en: "View focused file in Lister (text / hex mmap viewer)",
            category: CommandCategory::FileOps,
            shortcut: Some("F3"),
            macos_shortcut: Some("⌥⌘Y"),
        },
        CommandDef {
            id: CommandId::EDIT_FILE,
            code: "cm_Edit",
            title: "使用外部文本编辑器打开当前文件",
            title_en: "Open focused file in external text editor",
            category: CommandCategory::FileOps,
            shortcut: Some("F4"),
            macos_shortcut: Some("⌘E"),
        },
        CommandDef {
            id: CommandId::EDIT_NEW_FILE,
            code: "cm_EditNewFile",
            title: "在当前活动面板新建空白文件",
            title_en: "Create new empty file in active pane",
            category: CommandCategory::FileOps,
            shortcut: Some("Shift+F4"),
            macos_shortcut: Some("⌘N"),
        },
        CommandDef {
            id: CommandId::COPY_FILES,
            code: "cm_Copy",
            title: "复制选中项到目标面板（后台异步流式复制）",
            title_en: "Copy selected items to target pane (async streaming)",
            category: CommandCategory::FileOps,
            shortcut: Some("F5"),
            macos_shortcut: Some("⌃⌘C"),
        },
        CommandDef {
            id: CommandId::MOVE_FILES,
            code: "cm_RenMov",
            title: "移动选中项到目标面板（同卷原子重命名 / 跨卷流式移动）",
            title_en: "Move selected items to target pane (atomic rename / streaming)",
            category: CommandCategory::FileOps,
            shortcut: Some("F6"),
            macos_shortcut: Some("⌃⌘M"),
        },
        CommandDef {
            id: CommandId::DELETE_FILES,
            code: "cm_Delete",
            title: "将选中项移入系统回收站 / 废纸篓",
            title_en: "Move selected items to Trash / Recycle Bin",
            category: CommandCategory::FileOps,
            shortcut: Some("F8 / Del"),
            macos_shortcut: Some("⌘⌫"),
        },
        CommandDef {
            id: CommandId::DELETE_PERMANENT,
            code: "cm_DeletePermanent",
            title: "永久删除选中项（跳过系统回收站，不可恢复）",
            title_en: "Delete selected items permanently (bypass Trash, irreversible)",
            category: CommandCategory::FileOps,
            shortcut: Some("Shift+Del"),
            macos_shortcut: Some("⌥⌘⌫"),
        },
        CommandDef {
            id: CommandId::COPY_TO_CLIPBOARD,
            code: "cm_CopyToClipboard",
            title: "复制选中文件对象到系统剪贴板",
            title_en: "Copy selected files to system clipboard",
            category: CommandCategory::FileOps,
            shortcut: Some("Ctrl+C"),
            macos_shortcut: Some("⌘C"),
        },
        CommandDef {
            id: CommandId::CUT_TO_CLIPBOARD,
            code: "cm_CutToClipboard",
            title: "剪切选中文件对象到系统剪贴板",
            title_en: "Cut selected files to system clipboard",
            category: CommandCategory::FileOps,
            shortcut: Some("Ctrl+X"),
            macos_shortcut: Some("⌘X"),
        },
        CommandDef {
            id: CommandId::PASTE_FROM_CLIPBOARD,
            code: "cm_PasteFromClipboard",
            title: "从系统剪贴板粘贴文件到当前活动面板",
            title_en: "Paste files from system clipboard into active pane",
            category: CommandCategory::FileOps,
            shortcut: Some("Ctrl+V"),
            macos_shortcut: Some("⌘V"),
        },
        CommandDef {
            id: CommandId::COUNT_DIR_CONTENT,
            code: "cm_CountDirContent",
            title: "异步计算当前面板所有子目录占用空间",
            title_en: "Calculate disk usage of all subdirectories in active pane",
            category: CommandCategory::FileOps,
            shortcut: Some("Alt+Shift+Enter"),
            macos_shortcut: Some("⌥⇧⏎"),
        },
        CommandDef {
            id: CommandId::CONTEXT_MENU,
            code: "cm_ContextMenu",
            title: "打开当前项上下文右键菜单",
            title_en: "Open context menu for focused item",
            category: CommandCategory::FileOps,
            shortcut: Some("Shift+F10"),
            macos_shortcut: Some("⌃⏎"),
        },
        CommandDef {
            id: CommandId::REVEAL_IN_SHELL,
            code: "cm_RevealInShell",
            title: "在系统资源管理器 / Finder 中定位当前文件或目录",
            title_en: "Reveal focused file or folder in Finder / File Manager",
            category: CommandCategory::FileOps,
            shortcut: None,
            macos_shortcut: None,
        },
        CommandDef {
            id: CommandId::EXECUTE_DOS,
            code: "cm_ExecuteDOS",
            title: "在当前面板目录打开系统终端窗口",
            title_en: "Open system terminal in active pane directory",
            category: CommandCategory::Navigation,
            shortcut: Some("Ctrl+Shift+T"),
            macos_shortcut: Some("⇧⌘T"),
        },
        CommandDef {
            id: CommandId::SRC_QUICK_VIEW,
            code: "cm_SrcQuickView",
            title: "切换内嵌快速预览窗格（Quick View）",
            title_en: "Toggle inline Quick View preview pane",
            category: CommandCategory::View,
            shortcut: Some("Ctrl+Q"),
            macos_shortcut: Some("⌘Y"),
        },
        CommandDef {
            id: CommandId::RENAME_SINGLE_FILE,
            code: "cm_RenameSingleFile",
            title: "行内重命名光标所在文件或目录",
            title_en: "Inline rename focused file or folder",
            category: CommandCategory::FileOps,
            shortcut: Some("F2"),
            macos_shortcut: Some("⇧⏎"),
        },
        CommandDef {
            id: CommandId::MKDIR,
            code: "cm_MkDir",
            title: "在当前活动面板新建目录",
            title_en: "Create new folder in active pane",
            category: CommandCategory::FileOps,
            shortcut: Some("F7"),
            macos_shortcut: Some("⇧⌘N"),
        },
        CommandDef {
            id: CommandId::COPY_FULL_NAMES_TO_CLIP,
            code: "cm_CopyFullNamesToClip",
            title: "复制选中项（或光标项）完整路径到剪贴板",
            title_en: "Copy full paths of selected (or focused) items to clipboard",
            category: CommandCategory::FileOps,
            shortcut: Some("Ctrl+Shift+C"),
            macos_shortcut: Some("⌥⌘C"),
        },
        CommandDef {
            id: CommandId::COPY_NAMES_TO_CLIP,
            code: "cm_CopyNamesToClip",
            title: "仅复制文件名到剪贴板",
            title_en: "Copy file names only to clipboard",
            category: CommandCategory::FileOps,
            shortcut: None,
            macos_shortcut: None,
        },
        CommandDef {
            id: CommandId::QUICK_FILTER,
            code: "cm_QuickFilter",
            title: "聚焦当前面板即时模糊过滤框（Nucleo）",
            title_en: "Focus instant fuzzy filter input in active pane (Nucleo)",
            category: CommandCategory::Navigation,
            shortcut: Some("Ctrl+F"),
            macos_shortcut: Some("⌘F"),
        },
        CommandDef {
            id: CommandId::EDIT_PATH,
            code: "cm_EditPath",
            title: "编辑活动面板当前目录路径",
            title_en: "Edit current directory path in active pane",
            category: CommandCategory::Navigation,
            shortcut: Some("Ctrl+L"),
            macos_shortcut: Some("⌘L"),
        },
        CommandDef {
            id: CommandId::EXCHANGE_PANELS,
            code: "cm_Exchange",
            title: "交换左右两个文件面板",
            title_en: "Swap left and right file panes",
            category: CommandCategory::Navigation,
            shortcut: Some("Ctrl+U"),
            macos_shortcut: Some("⌘U"),
        },
        CommandDef {
            id: CommandId::MATCH_SRC,
            code: "cm_MatchSrc",
            title: "将目标面板同步为当前源面板路径",
            title_en: "Sync target pane to active source directory",
            category: CommandCategory::Navigation,
            shortcut: Some("Alt+="),
            macos_shortcut: Some("⌥⌘="),
        },
        CommandDef {
            id: CommandId::REREAD_SOURCE,
            code: "cm_RereadSource",
            title: "重新读取并刷新活动面板目录",
            title_en: "Reload and refresh active pane directory",
            category: CommandCategory::Navigation,
            shortcut: Some("Ctrl+R"),
            macos_shortcut: Some("⌘R"),
        },
        CommandDef {
            id: CommandId::GO_TO_PARENT,
            code: "cm_GoToParent",
            title: "返回上级目录",
            title_en: "Go to parent directory",
            category: CommandCategory::Navigation,
            shortcut: Some("Backspace"),
            macos_shortcut: Some("⌘↑ / ⌫"),
        },
        CommandDef {
            id: CommandId::GO_TO_ROOT,
            code: "cm_GoToRoot",
            title: "跳转到当前卷根目录",
            title_en: "Go to root directory of current volume",
            category: CommandCategory::Navigation,
            shortcut: Some("Ctrl+\\"),
            macos_shortcut: Some("⌘\\"),
        },
        CommandDef {
            id: CommandId::GO_TO_PREV_DIR,
            code: "cm_GoToPreviousDir",
            title: "后退到上一个访问目录",
            title_en: "Navigate back to previous directory",
            category: CommandCategory::Navigation,
            shortcut: Some("Alt+Left"),
            macos_shortcut: Some("⌘["),
        },
        CommandDef {
            id: CommandId::GO_TO_NEXT_DIR,
            code: "cm_GoToNextDir",
            title: "前进到下一个访问目录",
            title_en: "Navigate forward to next directory",
            category: CommandCategory::Navigation,
            shortcut: Some("Alt+Right"),
            macos_shortcut: Some("⌘]"),
        },
        CommandDef {
            id: CommandId::OPEN_NEW_TAB,
            code: "cm_OpenNewTab",
            title: "在当前活动面板新建标签页",
            title_en: "Open new tab in active pane",
            category: CommandCategory::Tabs,
            shortcut: Some("Ctrl+T"),
            macos_shortcut: Some("⌘T"),
        },
        CommandDef {
            id: CommandId::OPEN_DIR_IN_NEW_TAB,
            code: "cm_OpenDirInNewTab",
            title: "在新标签页中打开光标所在目录",
            title_en: "Open focused folder in a new tab",
            category: CommandCategory::Tabs,
            shortcut: Some("Ctrl+Up"),
            macos_shortcut: Some("⌥⌘↓"),
        },
        CommandDef {
            id: CommandId::CLOSE_CURRENT_TAB,
            code: "cm_CloseCurrentTab",
            title: "关闭当前活动面板标签页",
            title_en: "Close current tab in active pane",
            category: CommandCategory::Tabs,
            shortcut: Some("Ctrl+W"),
            macos_shortcut: Some("⌘W"),
        },
        CommandDef {
            id: CommandId::SWITCH_NEXT_TAB,
            code: "cm_SwitchToNextTab",
            title: "切换到下一个标签页",
            title_en: "Switch to next tab",
            category: CommandCategory::Tabs,
            shortcut: Some("Ctrl+Tab"),
            macos_shortcut: Some("⌃Tab"),
        },
        CommandDef {
            id: CommandId::SWITCH_PREV_TAB,
            code: "cm_SwitchToPreviousTab",
            title: "切换到上一个标签页",
            title_en: "Switch to previous tab",
            category: CommandCategory::Tabs,
            shortcut: Some("Ctrl+Shift+Tab"),
            macos_shortcut: Some("⌃⇧Tab"),
        },
        CommandDef {
            id: CommandId::SELECT_ALL,
            code: "cm_SelectAll",
            title: "标记全部可见文件与目录",
            title_en: "Select all visible files and folders",
            category: CommandCategory::Selection,
            shortcut: Some("Ctrl+A"),
            macos_shortcut: Some("⌘A"),
        },
        CommandDef {
            id: CommandId::CLEAR_ALL,
            code: "cm_ClearAll",
            title: "取消全部标记",
            title_en: "Clear all selection marks",
            category: CommandCategory::Selection,
            shortcut: None,
            macos_shortcut: None,
        },
        CommandDef {
            id: CommandId::EXCHANGE_SELECTION,
            code: "cm_ExchangeSelection",
            title: "反向标记当前列表项",
            title_en: "Invert selection in active pane",
            category: CommandCategory::Selection,
            shortcut: Some("*"),
            macos_shortcut: Some("*"),
        },
        CommandDef {
            id: CommandId::SELECT_CURRENT_EXT,
            code: "cm_SelectCurrentExtension",
            title: "标记与光标文件相同扩展名的所有文件",
            title_en: "Select all files with the same extension as focused item",
            category: CommandCategory::Selection,
            shortcut: Some("Alt++"),
            macos_shortcut: Some("⌥+"),
        },
        CommandDef {
            id: CommandId::SRC_BY_NAME,
            code: "cm_SrcByName",
            title: "按名称自然排序",
            title_en: "Sort by name (natural order)",
            category: CommandCategory::Sorting,
            shortcut: Some("Ctrl+F3"),
            macos_shortcut: Some("⌃⌘1"),
        },
        CommandDef {
            id: CommandId::SRC_BY_EXT,
            code: "cm_SrcByExt",
            title: "按扩展名排序",
            title_en: "Sort by file extension",
            category: CommandCategory::Sorting,
            shortcut: Some("Ctrl+F4"),
            macos_shortcut: Some("⌃⌘2"),
        },
        CommandDef {
            id: CommandId::SRC_BY_DATETIME,
            code: "cm_SrcByDateTime",
            title: "按修改时间排序",
            title_en: "Sort by modification time",
            category: CommandCategory::Sorting,
            shortcut: Some("Ctrl+F5"),
            macos_shortcut: Some("⌃⌘3"),
        },
        CommandDef {
            id: CommandId::SRC_BY_SIZE,
            code: "cm_SrcBySize",
            title: "按文件大小排序",
            title_en: "Sort by file size",
            category: CommandCategory::Sorting,
            shortcut: Some("Ctrl+F6"),
            macos_shortcut: Some("⌃⌘4"),
        },
        CommandDef {
            id: CommandId::SRC_NEG_ORDER,
            code: "cm_SrcNegOrder",
            title: "反转当前排序方向",
            title_en: "Reverse current sort direction",
            category: CommandCategory::Sorting,
            shortcut: None,
            macos_shortcut: None,
        },
        CommandDef {
            id: CommandId::SWITCH_HID_SYS,
            code: "cm_SwitchHidSys",
            title: "显示或隐藏隐藏文件 / 点文件",
            title_en: "Show or hide hidden files / dotfiles",
            category: CommandCategory::View,
            shortcut: Some("Ctrl+H"),
            macos_shortcut: Some("⇧⌘."),
        },
        CommandDef {
            id: CommandId::SWITCH_DARK_MODE,
            code: "cm_SwitchDarkMode",
            title: "切换深色 / 浅色界面主题",
            title_en: "Toggle Dark / Light UI theme",
            category: CommandCategory::View,
            shortcut: Some("Ctrl+Shift+D"),
            macos_shortcut: Some("⇧⌘D"),
        },
        CommandDef {
            id: CommandId::TOGGLE_BENCH_100K,
            code: "cm_ToggleBench100k",
            title: "切换 100,000 条虚拟目录压测数据集（基准测试）",
            title_en: "Toggle 100,000-row virtual list benchmark dataset",
            category: CommandCategory::View,
            shortcut: Some("Ctrl+Shift+B"),
            macos_shortcut: Some("⇧⌘B"),
        },
        CommandDef {
            id: CommandId::DIRECTORY_HOTLIST,
            code: "cm_DirectoryHotlist",
            title: "打开目录收藏热表（快速跳转常用目录）",
            title_en: "Open Directory Hotlist (favorite folders)",
            category: CommandCategory::Navigation,
            shortcut: Some("Ctrl+D"),
            macos_shortcut: Some("⌘D"),
        },
        CommandDef {
            id: CommandId::DIRECTORY_HISTORY,
            code: "cm_DirectoryHistory",
            title: "打开当前面板访问历史列表",
            title_en: "Open Directory History for active pane",
            category: CommandCategory::Navigation,
            shortcut: Some("Alt+Down"),
            macos_shortcut: Some("⇧⌘H"),
        },
        CommandDef {
            id: CommandId::VERTICAL_PANELS,
            code: "cm_VerticalPanels",
            title: "切换左右并排 / 上下并排面板布局",
            title_en: "Toggle horizontal / vertical split pane layout",
            category: CommandCategory::View,
            shortcut: Some("Ctrl+Shift+V"),
            macos_shortcut: Some("⇧⌘V"),
        },
        CommandDef {
            id: CommandId::TOGGLE_TAB_LOCK,
            code: "cm_ToggleLockCurrentTab",
            title: "锁定或解锁当前文件夹标签页",
            title_en: "Lock or unlock current folder tab",
            category: CommandCategory::Tabs,
            shortcut: None,
            macos_shortcut: None,
        },
        CommandDef {
            id: CommandId::OPEN_TAB_BACKGROUND,
            code: "cm_OpenNewTabBg",
            title: "在后台复制打开当前目录标签页",
            title_en: "Duplicate current folder tab in background",
            category: CommandCategory::Tabs,
            shortcut: Some("Ctrl+Shift+N"),
            macos_shortcut: Some("⌥⌘T"),
        },
        CommandDef {
            id: CommandId::CLOSE_DUPLICATE_TABS,
            code: "cm_CloseDuplicateTabs",
            title: "关闭当前面板中未锁定的重复目录标签页",
            title_en: "Close unlocked duplicate folder tabs in active pane",
            category: CommandCategory::Tabs,
            shortcut: None,
            macos_shortcut: None,
        },
        CommandDef {
            id: CommandId::FOCUS_CMDLINE,
            code: "cm_FocusCmdLine",
            title: "聚焦底部命令行输入框（支持 %P %N %T 宏参数）",
            title_en: "Focus bottom command line input (%P %N %T macros)",
            category: CommandCategory::Tools,
            shortcut: Some("Ctrl+`"),
            macos_shortcut: Some("⌃`"),
        },
        CommandDef {
            id: CommandId::INSERT_FILENAME_CMDLINE,
            code: "cm_AddFileNameToCmdline",
            title: "将当前光标文件名插入底部命令行",
            title_en: "Insert focused filename into command line",
            category: CommandCategory::Tools,
            shortcut: Some("Ctrl+Enter"),
            macos_shortcut: Some("⌘⏎"),
        },
        CommandDef {
            id: CommandId::INSERT_FULLPATH_CMDLINE,
            code: "cm_AddPathAndFileNameToCmdline",
            title: "将当前光标完整路径插入底部命令行",
            title_en: "Insert full path of focused item into command line",
            category: CommandCategory::Tools,
            shortcut: Some("Ctrl+Shift+Enter"),
            macos_shortcut: Some("⇧⌘⏎"),
        },
        CommandDef {
            id: CommandId::PACK_FILES,
            code: "cm_PackFiles",
            title: "将选中项打包压缩为 ZIP / 7z / TAR.GZ / TAR.ZST 归档",
            title_en: "Pack selected items into ZIP / 7z / TAR.GZ / TAR.ZST archive",
            category: CommandCategory::FileOps,
            shortcut: Some("Alt+F5"),
            macos_shortcut: Some("⌥⌘P"),
        },
        CommandDef {
            id: CommandId::UNPACK_FILES,
            code: "cm_UnpackFiles",
            title: "将当前选中的压缩包解压到目标面板",
            title_en: "Extract selected archive to target pane",
            category: CommandCategory::FileOps,
            shortcut: Some("Alt+F9"),
            macos_shortcut: Some("⌥⌘U"),
        },
        CommandDef {
            id: CommandId::TEST_ARCHIVE,
            code: "cm_TestArchive",
            title: "校验当前压缩包全部条目的流完整性",
            title_en: "Verify stream integrity of all entries in archive",
            category: CommandCategory::Tools,
            shortcut: Some("Alt+Shift+F9"),
            macos_shortcut: Some("⌥⇧⌘U"),
        },
        CommandDef {
            id: CommandId::SEARCH_FOR,
            code: "cm_SearchFor",
            title: "异步高级文件与全文内容搜索（支持装入面板列表）",
            title_en: "Async file and full-text search (Feed to listbox)",
            category: CommandCategory::Navigation,
            shortcut: Some("Alt+F7"),
            macos_shortcut: Some("⇧⌘F"),
        },
        CommandDef {
            id: CommandId::DIR_BRANCH,
            code: "cm_DirBranch",
            title: "子目录展平视图（Branch View，列出所有嵌套子文件）",
            title_en: "Branch View (flatten all nested files in subdirectories)",
            category: CommandCategory::View,
            shortcut: Some("Ctrl+B"),
            macos_shortcut: Some("⌘B"),
        },
        CommandDef {
            id: CommandId::MULTI_RENAME_FILES,
            code: "cm_MultiRenameFiles",
            title: "打开多重批量重命名工具（掩码 / 正则 / 预览 / 撤销）",
            title_en: "Open Multi-Rename Tool (masks / regex / live preview / undo)",
            category: CommandCategory::FileOps,
            shortcut: Some("Ctrl+M"),
            macos_shortcut: Some("⇧⌘R"),
        },
        CommandDef {
            id: CommandId::COMPARE_FILES_BY_CONTENT,
            code: "cm_CompareFilesByContent",
            title: "并排比较左右面板光标文件内容（文本差异 / 二进制字节对比）",
            title_en: "Compare focused files side by side (text diff / binary bytes)",
            category: CommandCategory::Tools,
            shortcut: Some("Alt+Shift+C"),
            macos_shortcut: Some("⌥⇧⌘C"),
        },
        CommandDef {
            id: CommandId::FILE_SYNC,
            code: "cm_FileSync",
            title: "比较并同步左右面板目录内容（支持双向与单向镜像）",
            title_en: "Compare and synchronize left & right directories",
            category: CommandCategory::Tools,
            shortcut: Some("Alt+Shift+S"),
            macos_shortcut: Some("⌥⇧⌘S"),
        },
        CommandDef {
            id: CommandId::CRC_CREATE,
            code: "cm_CRCcreate",
            title: "计算并导出文件哈希校验值（BLAKE3 / SHA256 / SHA3 / MD5 / CRC32）",
            title_en: "Compute & export file checksums (BLAKE3 / SHA256 / SHA3 / MD5 / CRC32)",
            category: CommandCategory::Tools,
            shortcut: Some("Alt+Shift+H"),
            macos_shortcut: Some("⌥⇧⌘H"),
        },
        CommandDef {
            id: CommandId::CRC_VERIFY,
            code: "cm_CRCcheck",
            title: "校验当前目录或选中清单文件的完整性",
            title_en: "Verify checksum manifest integrity",
            category: CommandCategory::Tools,
            shortcut: None,
            macos_shortcut: None,
        },
        CommandDef {
            id: CommandId::FIND_DUPLICATES,
            code: "cm_FindDuplicates",
            title: "三阶段快速扫描当前目录重复文件（大小 + 部分哈希 + BLAKE3）",
            title_en: "Scan active folder for duplicate files (size + partial hash + BLAKE3)",
            category: CommandCategory::Tools,
            shortcut: None,
            macos_shortcut: None,
        },
        CommandDef {
            id: CommandId::SET_ATTRIB,
            code: "cm_SetAttrib",
            title: "修改文件只读属性、修改时间与 descript.ion 文件注释",
            title_en: "Edit file read-only attributes, timestamps & descript.ion comment",
            category: CommandCategory::FileOps,
            shortcut: Some("Ctrl+Z"),
            macos_shortcut: Some("⌘I"),
        },
        CommandDef {
            id: CommandId::EDIT_COMMENT,
            code: "cm_EditComment",
            title: "编辑当前文件 descript.ion 注释",
            title_en: "Edit descript.ion comment for focused file",
            category: CommandCategory::FileOps,
            shortcut: None,
            macos_shortcut: None,
        },
        CommandDef {
            id: CommandId::SEPARATE_TREE,
            code: "cm_ToggleSeparateTree1",
            title: "切换左侧可停靠目录树导航面板",
            title_en: "Toggle dockable left directory tree sidebar",
            category: CommandCategory::View,
            shortcut: Some("Alt+F10"),
            macos_shortcut: Some("⌥⌘S"),
        },
        CommandDef {
            id: CommandId::SRC_THUMBS,
            code: "cm_SrcThumbs",
            title: "切换缩略图卡片网格视图与详细表格视图",
            title_en: "Toggle thumbnail card grid / detail table view",
            category: CommandCategory::View,
            shortcut: Some("Ctrl+Shift+F1"),
            macos_shortcut: Some("⌥⌘G"),
        },
        CommandDef {
            id: CommandId::CONFIG_SETTINGS,
            code: "cm_Config",
            title: "打开图形化设置中心（主题、外部编辑器、忽略列表与快捷键）",
            title_en: "Open Settings Center (theme, editor, ignore patterns & shortcuts)",
            category: CommandCategory::Tools,
            shortcut: Some("Ctrl+,"),
            macos_shortcut: Some("⌘,"),
        },
        CommandDef {
            id: CommandId::EXPORT_FILE_LIST,
            code: "cm_ExportFileList",
            title: "复制/导出当前面板文件清单为 CSV / TSV 表格",
            title_en: "Copy / export active pane file list as TSV / CSV",
            category: CommandCategory::Tools,
            shortcut: None,
            macos_shortcut: None,
        },
        CommandDef {
            id: CommandId::FTP_CONNECT,
            code: "cm_FtpConnect",
            title: "打开 FTP / FTPS 远程连接管理器（VFS 挂载）",
            title_en: "Open FTP / FTPS Connection Manager (VFS mount)",
            category: CommandCategory::Navigation,
            shortcut: Some("Ctrl+Shift+F"),
            macos_shortcut: Some("⇧⌘K"),
        },
        CommandDef {
            id: CommandId::FTP_DISCONNECT,
            code: "cm_FtpDisconnect",
            title: "断开当前面板 FTP 远程会话并返回本地目录",
            title_en: "Disconnect active FTP session and return to local folder",
            category: CommandCategory::Navigation,
            shortcut: None,
            macos_shortcut: None,
        },
        CommandDef {
            id: CommandId::TRANSFER_QUEUE,
            code: "cm_OpenTransferManager",
            title: "打开后台传输队列管理器（暂停 / 断点续传 / 限速）",
            title_en: "Open Background Transfer Queue (pause / resume / speed limit)",
            category: CommandCategory::FileOps,
            shortcut: Some("Ctrl+Shift+Q"),
            macos_shortcut: Some("⇧⌘J"),
        },
        CommandDef {
            id: CommandId::PLUGIN_MANAGER,
            code: "cm_PluginManager",
            title: "打开插件宿主管理器（WDX/WCX/WFX/WLX 与自定义视图模式）",
            title_en: "Open Plugin Host & View Mode Auto-Switch Manager",
            category: CommandCategory::Tools,
            shortcut: Some("Ctrl+Shift+P"),
            macos_shortcut: Some("⇧⌘P"),
        },
        CommandDef {
            id: CommandId::CUSTOM_COLUMNS,
            code: "cm_SrcCustomView1",
            title: "切换 WDX 自定义扩展列与目录自动视图规则",
            title_en: "Toggle WDX custom columns & directory auto-view rules",
            category: CommandCategory::View,
            shortcut: None,
            macos_shortcut: None,
        },
        CommandDef {
            id: CommandId::DRAG_OUT_EXTERNAL,
            code: "cm_ExternalDragOut",
            title: "准备选中文件的跨应用系统级拖出载荷 (CF_HDROP / URI List)",
            title_en: "Prepare cross-app drag-out payload for selected files",
            category: CommandCategory::FileOps,
            shortcut: None,
            macos_shortcut: None,
        },
        CommandDef {
            id: CommandId::HELP_INDEX,
            code: "cm_HelpIndex",
            title: "打开内置快捷键速查表与系统运行时诊断信息",
            title_en: "Open Keyboard Shortcuts Cheat Sheet & System Info",
            category: CommandCategory::Tools,
            shortcut: Some("F1"),
            macos_shortcut: Some("⌘?"),
        },
        CommandDef {
            id: CommandId::SYSTEM_INFO,
            code: "cm_SysInfo",
            title: "查看系统环境、GPU 后端、单实例锁与外部索引状态",
            title_en: "View System Runtime Info, GPU backend, IPC lock & index status",
            category: CommandCategory::Tools,
            shortcut: None,
            macos_shortcut: None,
        },
        CommandDef {
            id: CommandId::SPLIT_FILE,
            code: "cm_Split",
            title: "打开文件实用工具箱（拆分合并 / Base64 编解码 / HTML 打印报告）",
            title_en: "Open File Utilities (Split/Combine, Base64/UUE, HTML Report)",
            category: CommandCategory::Tools,
            shortcut: Some("Ctrl+Shift+U"),
            macos_shortcut: Some("⇧⌘U"),
        },
        CommandDef {
            id: CommandId::ENCODE_DECODE_FILE,
            code: "cm_Encode",
            title: "文件 Base64 / MIME / UUE 编码与解码",
            title_en: "Encode / decode files with Base64 / MIME / UUE",
            category: CommandCategory::Tools,
            shortcut: None,
            macos_shortcut: None,
        },
        CommandDef {
            id: CommandId::PRINT_DIR_HTML,
            code: "cm_PrintDir",
            title: "导出当前目录的可打印 HTML / PDF 清单报告",
            title_en: "Export printable HTML / PDF directory listing report",
            category: CommandCategory::Tools,
            shortcut: None,
            macos_shortcut: None,
        },
        CommandDef {
            id: CommandId::SWITCH_LANGUAGE,
            code: "cm_SwitchLanguage",
            title: "实时切换界面语言（简体中文 / English）",
            title_en: "Switch UI language live (简体中文 / English)",
            category: CommandCategory::View,
            shortcut: None,
            macos_shortcut: None,
        },
    ];
    COMMANDS
}

pub fn filter_commands(query: &str, matcher: &mut Matcher) -> Vec<&'static CommandDef> {
    let all = builtin_commands();
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return all.iter().collect();
    }

    let pattern = Pattern::parse(trimmed, CaseMatching::Ignore, Normalization::Smart);
    let mut char_buf = Vec::new();
    let mut scored: Vec<(&'static CommandDef, u32)> = all
        .iter()
        .filter_map(|cmd| {
            let haystack = format!(
                "{} {} {} {} {} {}",
                cmd.title,
                cmd.title_en,
                cmd.code,
                cmd.category.label(),
                cmd.category.label_en(),
                cmd.display_shortcut().unwrap_or("")
            );
            pattern
                .score(Utf32Str::new(&haystack, &mut char_buf), matcher)
                .map(|score| (cmd, score))
        })
        .collect();
    scored.sort_by_key(|a| std::cmp::Reverse(a.1));
    scored.into_iter().map(|(cmd, _)| cmd).collect()
}

/// Parses lines of `TOTALCMD.INC` formatted as `cm_Name=123;Description`.
pub fn parse_totalcmd_inc_line(line: &str) -> Option<(&str, u16, &str)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with(';') || line.starts_with('[') {
        return None;
    }
    let (lhs, desc) = line.split_once(';').unwrap_or((line, ""));
    let (name, id_str) = lhs.split_once('=')?;
    let id = id_str.trim().parse::<u16>().ok()?;
    Some((name.trim(), id, desc.trim()))
}

#[cfg(test)]
mod tests {
    use nucleo_matcher::Config;

    use super::*;

    #[test]
    fn parses_totalcmd_inc_entries_and_filters_commands() {
        assert_eq!(
            parse_totalcmd_inc_line("cm_SrcQuickView=304;Source: Quick view panel"),
            Some(("cm_SrcQuickView", 304, "Source: Quick view panel"))
        );
        assert_eq!(
            parse_totalcmd_inc_line("[________________Source________________]"),
            None
        );

        let mut matcher = Matcher::new(Config::DEFAULT);
        let hits = filter_commands("100,000", &mut matcher);
        assert_eq!(
            hits.first().map(|c| c.id),
            Some(CommandId::TOGGLE_BENCH_100K)
        );
    }

    #[test]
    fn every_shortcut_command_has_idiomatic_macos_and_windows_labels() {
        for cmd in builtin_commands() {
            assert_eq!(
                cmd.shortcut.is_some(),
                cmd.macos_shortcut.is_some(),
                "command {} must declare both Windows and macOS shortcuts together",
                cmd.code
            );
            if let Some(win) = cmd.shortcut {
                assert!(
                    !win.chars()
                        .any(|c| matches!(c, '⌘' | '⌃' | '⌥' | '⇧' | '⌫' | '⏎' | '⎋')),
                    "Windows/Linux shortcut for {} must not use macOS glyphs: {win}",
                    cmd.code
                );
            }
            if let Some(mac) = cmd.macos_shortcut {
                assert!(
                    !mac.contains("Ctrl+")
                        && !mac.contains("Alt+")
                        && !mac.contains("Shift+")
                        && !mac.contains("Win+")
                        && !mac.contains("Enter")
                        && !mac.contains("Backspace")
                        && !mac.contains("Del")
                        && !mac.contains("Insert"),
                    "macOS shortcut for {} should use macOS glyphs instead of Windows notation: {mac}",
                    cmd.code
                );
                for fn_key in [
                    "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
                ] {
                    assert!(
                        !mac.contains(fn_key),
                        "macOS shortcut for {} must not contain Windows function key {fn_key}: {mac}",
                        cmd.code
                    );
                }
                // Ensure macOS system-reserved chords are never assigned to unrelated commands.
                assert!(
                    !matches!(mac, "⌘Q" | "⌘H" | "⌥⌘H" | "⌘M" | "⇧⌘Q" | "⌘`" | "⌥⌘D"),
                    "macOS shortcut for {} conflicts with reserved macOS system chord: {mac}",
                    cmd.code
                );
            }
        }
        assert_eq!(
            command_shortcut_for(CommandId::COMMAND_BROWSER, ShortcutPlatform::MacOs),
            Some("⌘K")
        );
        assert_eq!(
            command_shortcut_for(CommandId::COMMAND_BROWSER, ShortcutPlatform::WindowsLinux),
            Some("Ctrl+K")
        );
        assert_eq!(
            compact_command_shortcut_for(CommandId::COPY_FILES, ShortcutPlatform::MacOs),
            Some("⌃⌘C")
        );
        assert_eq!(
            compact_command_shortcut_for(CommandId::COPY_FILES, ShortcutPlatform::WindowsLinux),
            Some("F5")
        );
        assert_eq!(
            compact_command_shortcut_for(CommandId::MOVE_FILES, ShortcutPlatform::MacOs),
            Some("⌃⌘M")
        );
        assert_eq!(
            compact_command_shortcut_for(CommandId::MOVE_FILES, ShortcutPlatform::WindowsLinux),
            Some("F6")
        );
        assert_eq!(
            compact_command_shortcut_for(CommandId::DELETE_FILES, ShortcutPlatform::MacOs),
            Some("⌘⌫")
        );
        assert_eq!(
            compact_command_shortcut_for(CommandId::DELETE_FILES, ShortcutPlatform::WindowsLinux),
            Some("F8")
        );
        for cmd in builtin_commands() {
            assert!(
                !cmd.title_en.is_empty(),
                "command {} must have non-empty title_en",
                cmd.code
            );
            if cmd.id != CommandId::SWITCH_LANGUAGE {
                assert!(
                    !cmd.title_en
                        .chars()
                        .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)),
                    "command {} title_en must not contain CJK: {}",
                    cmd.code,
                    cmd.title_en
                );
            }
        }
    }

    #[test]
    fn custom_shortcut_override_conflict_and_gpui_normalization_work() {
        use std::collections::BTreeMap;

        assert_eq!(
            normalize_gpui_keystroke_for_bind("Ctrl+Shift+T"),
            "ctrl-shift-t"
        );
        assert_eq!(normalize_gpui_keystroke_for_bind("F5"), "f5");
        assert_eq!(
            normalize_gpui_keystroke_for_bind("Shift+Del"),
            "shift-delete"
        );
        assert_eq!(normalize_gpui_keystroke_for_bind("Alt++"), "alt-+");
        assert_eq!(normalize_gpui_keystroke_for_bind("Ctrl+`"), "ctrl-`");
        assert_eq!(normalize_gpui_keystroke_for_bind("⇧⌘F"), "shift-cmd-f");

        let mut custom = BTreeMap::new();
        assert_eq!(
            effective_shortcut_for(
                CommandId::COPY_FILES,
                ShortcutPlatform::WindowsLinux,
                &custom
            ),
            Some("F5".to_string())
        );

        // Conflict against built-in F5 (`cm_Copy`) when editing `cm_RenMov`
        let hit = find_shortcut_conflict(
            CommandId::MOVE_FILES,
            "f5",
            ShortcutPlatform::WindowsLinux,
            &custom,
        );
        assert_eq!(hit.map(|c| c.id), Some(CommandId::COPY_FILES));

        // Conflict against multi-chord built-in `"F8 / Del"` (`cm_Delete`)
        let del_hit = find_shortcut_conflict(
            CommandId::MOVE_FILES,
            "Delete",
            ShortcutPlatform::WindowsLinux,
            &custom,
        );
        assert_eq!(del_hit.map(|c| c.id), Some(CommandId::DELETE_FILES));

        // Unbinding `cm_Copy` via empty string clears effective shortcut and removes F5 conflict
        custom.insert("cm_Copy".to_string(), String::new());
        assert_eq!(
            effective_shortcut_for(
                CommandId::COPY_FILES,
                ShortcutPlatform::WindowsLinux,
                &custom
            ),
            None
        );
        assert!(
            find_shortcut_conflict(
                CommandId::MOVE_FILES,
                "F5",
                ShortcutPlatform::WindowsLinux,
                &custom
            )
            .is_none()
        );

        // Overriding `cm_Copy` to `Ctrl+Shift+Y` updates effective shortcut and conflict detection
        custom.insert("cm_Copy".to_string(), "Ctrl+Shift+Y".to_string());
        assert_eq!(
            effective_shortcut_for(
                CommandId::COPY_FILES,
                ShortcutPlatform::WindowsLinux,
                &custom
            ),
            Some("Ctrl+Shift+Y".to_string())
        );
        assert_eq!(
            find_shortcut_conflict(
                CommandId::MOVE_FILES,
                "shift+ctrl+y",
                ShortcutPlatform::WindowsLinux,
                &custom
            )
            .map(|c| c.id),
            Some(CommandId::COPY_FILES)
        );
    }
}
