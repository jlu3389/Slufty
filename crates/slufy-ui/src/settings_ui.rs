use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable as _, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, Keystroke, MouseButton, ParentElement as _,
    ScrollHandle, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputEvent, InputState},
        kbd::Kbd,
        scroll::Scrollbar,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px, transparent_black,
};
use slufy_config::{
    ArchiveDefaultFormat, DateFormat, DefaultConflictPolicy, FilterMatchMode, RowDensity, SizeUnit,
    SlufyConfig, StartupDirPolicy, ThemePreference,
};
use slufy_core::{
    CommandDef, CommandId, ShortcutPlatform, builtin_commands, command_shortcut,
    effective_shortcut_for,
};
use slufy_i18n::{Locale, tr};

use crate::workspace::SlufyWorkspace;

pub(crate) type SettingsDispatchFn =
    fn(&mut SlufyWorkspace, SettingsEvent, &mut Window, &mut Context<SlufyWorkspace>);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum SettingsCategory {
    #[default]
    All,
    General,
    Appearance,
    Panels,
    FileOps,
    ViewerTools,
    NetworkArchive,
    Keymap,
}

impl SettingsCategory {
    const ALL_NAV: [Self; 8] = [
        Self::All,
        Self::General,
        Self::Appearance,
        Self::Panels,
        Self::FileOps,
        Self::ViewerTools,
        Self::NetworkArchive,
        Self::Keymap,
    ];

    const fn icon(self) -> LucideIcon {
        match self {
            Self::All => LucideIcon::Sparkles,
            Self::General => LucideIcon::SlidersHorizontal,
            Self::Appearance => LucideIcon::Palette,
            Self::Panels => LucideIcon::Columns2,
            Self::FileOps => LucideIcon::ShieldCheck,
            Self::ViewerTools => LucideIcon::Terminal,
            Self::NetworkArchive => LucideIcon::Globe,
            Self::Keymap => LucideIcon::Keyboard,
        }
    }

    const fn nav_label(self, locale: Locale) -> &'static str {
        match self {
            Self::All => tr(locale, "全部精选设置", "All Featured"),
            Self::General => tr(locale, "1. 常规与启动", "1. General & Startup"),
            Self::Appearance => tr(locale, "2. 外观与排版", "2. Appearance & UI"),
            Self::Panels => tr(locale, "3. 面板与导航", "3. Panels & Lists"),
            Self::FileOps => tr(locale, "4. 文件操作确认", "4. File Operations"),
            Self::ViewerTools => tr(locale, "5. 查看器与外部工具", "5. Viewer & Tools"),
            Self::NetworkArchive => tr(locale, "6. 网络与归档", "6. Network & Archive"),
            Self::Keymap => tr(locale, "7. 快捷键录制定制", "7. Keymap Recorder"),
        }
    }

    const fn section_title(self, locale: Locale) -> &'static str {
        match self {
            Self::All => tr(locale, "全部精选设置", "Featured & Complete Preferences"),
            Self::General => tr(
                locale,
                "常规、语言与启动策略",
                "General, Language & Startup",
            ),
            Self::Appearance => tr(
                locale,
                "外观主题、行高密度与界面元素",
                "Appearance, Row Density & Chrome",
            ),
            Self::Panels => tr(
                locale,
                "双面板排序、过滤与打开行为",
                "Dual-Pane Sorting, Filtering & Navigation",
            ),
            Self::FileOps => tr(
                locale,
                "文件操作确认、冲突策略与全局忽略",
                "Confirmations, Conflict Policy & Ignore List",
            ),
            Self::ViewerTools => tr(
                locale,
                "内置查看器、外部编辑器 / 终端与文件关联",
                "Viewer, External Tools & File Associations",
            ),
            Self::NetworkArchive => tr(
                locale,
                "远程网络传输队列与归档打包",
                "Network, Transfer Queue & Archives",
            ),
            Self::Keymap => tr(
                locale,
                "交互式快捷键录制与高级性能诊断",
                "Interactive Keymap Recorder & Diagnostics",
            ),
        }
    }

    const fn section_desc(self, locale: Locale) -> &'static str {
        match self {
            Self::All => tr(
                locale,
                "高频核心设置一屏直达，所有更改即时生效并自动写入本地 config.toml",
                "High-frequency preferences at a glance; every change applies live to config.toml",
            ),
            Self::General => tr(
                locale,
                "管理界面语言、启动目录恢复策略、单实例窗口复用与旧版配置迁移",
                "Control UI language, startup folder policy, single-instance reuse, and migration",
            ),
            Self::Appearance => tr(
                locale,
                "定制系统深浅色主题联动、24/30/36px 列表行高、体积日期格式及工作区栏位显隐",
                "Customize OS theme sync, 24/30/36px row density, units, dates, and chrome bars",
            ),
            Self::Panels => tr(
                locale,
                "调整双面板目录置顶、自然数字排序、隐藏文件、单双击激活及快速过滤匹配算法",
                "Configure folders-first, natural sort, hidden files, click policy, and filter mode",
            ),
            Self::FileOps => tr(
                locale,
                "配置复制移动与回收站确认弹窗、默认同名冲突策略、哈希校验及可视化忽略标签",
                "Set copy/trash confirmations, conflict handling, hash check, and ignore tag-chips",
            ),
            Self::ViewerTools => tr(
                locale,
                "配置查看器预览限制与编码回退，定制外部编辑器、终端、差异工具及扩展名关联",
                "Set viewer limits/encoding, external editor/terminal/diff commands, and associations",
            ),
            Self::NetworkArchive => tr(
                locale,
                "设置 FTP 被动模式与超时、后台传输并发度与带宽限速、以及默认压缩归档格式",
                "Configure FTP PASV/timeout, background queue concurrency/bandwidth, and archive format",
            ),
            Self::Keymap => tr(
                locale,
                "点击任意命令即可按键录制自定义快捷键，自动检测冲突并支持单项恢复默认",
                "Click any command to record a custom shortcut chord with live conflict detection",
            ),
        }
    }
}

pub(crate) enum SettingsEvent {
    SelectCategory(SettingsCategory),
    MutateConfig(Box<dyn FnOnce(&mut SlufyConfig) + Send>),
    SyncTextInputs,
    ResetAllDefaults,
    OpenConfigToml,
    OpenConfigDir,
    ImportWincmdIni,
    AddIgnoreFromInput,
    AddIgnorePreset(&'static str),
    RemoveIgnorePattern(String),
    AddFileAssocFromInputs,
    RemoveFileAssoc(String),
    ApplyEditorPreset(&'static str),
    ApplyTerminalPreset(&'static str),
    StartRecordingKey(CommandId),
    CancelRecordingKey,
    CommitRecordedKey { id: CommandId, chord: String },
    ResetKey(CommandId),
    Close,
}

pub(crate) struct SettingsModalState {
    pub search_input: Entity<InputState>,
    pub default_left_input: Entity<InputState>,
    pub default_right_input: Entity<InputState>,
    pub editor_input: Entity<InputState>,
    pub terminal_input: Entity<InputState>,
    pub diff_input: Entity<InputState>,
    pub ignore_tag_input: Entity<InputState>,
    pub assoc_ext_input: Entity<InputState>,
    pub assoc_cmd_input: Entity<InputState>,
    pub viewer_encoding_input: Entity<InputState>,
    pub viewer_max_mb_input: Entity<InputState>,
    pub ftp_timeout_input: Entity<InputState>,
    pub speed_limit_input: Entity<InputState>,
    pub category: SettingsCategory,
    pub recording_cmd: Option<CommandId>,
    pub keymap_feedback: Option<(bool, String)>,
    pub detail_scroll: ScrollHandle,
    pub focus_handle: FocusHandle,
    dispatch_slot: Rc<Cell<Option<SettingsDispatchFn>>>,
    _subscriptions: Vec<Subscription>,
}

impl SettingsModalState {
    pub(crate) fn new(
        config: &SlufyConfig,
        locale: Locale,
        window: &mut Window,
        cx: &mut Context<SlufyWorkspace>,
    ) -> Self {
        let search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(search_placeholder(locale)));
        let default_left_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(opt_path_str(config.default_left_dir.as_deref()))
                .placeholder(default_left_placeholder(locale))
        });
        let default_right_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(opt_path_str(config.default_right_dir.as_deref()))
                .placeholder(default_right_placeholder(locale))
        });
        let editor_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(config.editor_command.clone().unwrap_or_default())
                .placeholder(editor_placeholder(locale))
        });
        let terminal_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(config.terminal_command.clone().unwrap_or_default())
                .placeholder(terminal_placeholder(locale))
        });
        let diff_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(config.diff_command.clone().unwrap_or_default())
                .placeholder(diff_placeholder(locale))
        });
        let ignore_tag_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(ignore_tag_placeholder(locale)));
        let assoc_ext_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr(locale, ".ext（如 pdf）", ".ext (e.g. pdf)"))
        });
        let assoc_cmd_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(assoc_cmd_placeholder(locale)));
        let viewer_encoding_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(config.viewer_encoding_fallback.clone())
                .placeholder("GBK / Shift_JIS / Windows-1252")
        });
        let viewer_max_mb_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(config.viewer_max_preview_mb.to_string())
                .placeholder("64")
        });
        let ftp_timeout_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(config.ftp_timeout_secs.to_string())
                .placeholder("30")
        });
        let speed_limit_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(config.transfer_speed_limit_kbps.to_string())
                .placeholder("0")
        });

        let detail_scroll = ScrollHandle::new();
        let dispatch_slot: Rc<Cell<Option<SettingsDispatchFn>>> = Rc::new(Cell::new(None));
        let mut subs = Vec::new();

        {
            let scroll_for_search = detail_scroll.clone();
            subs.push(cx.subscribe_in(
                &search_input,
                window,
                move |_, _, ev: &InputEvent, _, cx| {
                    if matches!(ev, InputEvent::Change) {
                        scroll_for_search.scroll_to_top_of_item(0);
                        cx.notify();
                    }
                },
            ));
        }

        for inp in [
            &default_left_input,
            &default_right_input,
            &editor_input,
            &terminal_input,
            &diff_input,
            &viewer_encoding_input,
            &viewer_max_mb_input,
            &ftp_timeout_input,
            &speed_limit_input,
        ] {
            let slot = dispatch_slot.clone();
            subs.push(
                cx.subscribe_in(
                    inp,
                    window,
                    move |this, _, ev: &InputEvent, window, cx| match ev {
                        InputEvent::Change => {
                            cx.notify();
                        }
                        InputEvent::Blur | InputEvent::PressEnter { .. } => {
                            if let Some(dispatch_fn) = slot.get() {
                                dispatch_fn(this, SettingsEvent::SyncTextInputs, window, cx);
                            }
                        }
                        _ => {}
                    },
                ),
            );
        }

        {
            let slot = dispatch_slot.clone();
            subs.push(cx.subscribe_in(
                &ignore_tag_input,
                window,
                move |this, _, ev: &InputEvent, window, cx| match ev {
                    InputEvent::Change => cx.notify(),
                    InputEvent::PressEnter { .. } => {
                        if let Some(dispatch_fn) = slot.get() {
                            dispatch_fn(this, SettingsEvent::AddIgnoreFromInput, window, cx);
                        }
                    }
                    _ => {}
                },
            ));
        }

        for inp in [&assoc_ext_input, &assoc_cmd_input] {
            let slot = dispatch_slot.clone();
            subs.push(
                cx.subscribe_in(
                    inp,
                    window,
                    move |this, _, ev: &InputEvent, window, cx| match ev {
                        InputEvent::Change => cx.notify(),
                        InputEvent::PressEnter { .. } => {
                            if let Some(dispatch_fn) = slot.get() {
                                dispatch_fn(
                                    this,
                                    SettingsEvent::AddFileAssocFromInputs,
                                    window,
                                    cx,
                                );
                            }
                        }
                        _ => {}
                    },
                ),
            );
        }

        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        Self {
            search_input,
            default_left_input,
            default_right_input,
            editor_input,
            terminal_input,
            diff_input,
            ignore_tag_input,
            assoc_ext_input,
            assoc_cmd_input,
            viewer_encoding_input,
            viewer_max_mb_input,
            ftp_timeout_input,
            speed_limit_input,
            category: SettingsCategory::All,
            recording_cmd: None,
            keymap_feedback: None,
            detail_scroll,
            focus_handle,
            dispatch_slot,
            _subscriptions: subs,
        }
    }

    pub(crate) fn sync_inputs_into_config(&self, config: &mut SlufyConfig, cx: &App) -> bool {
        let mut changed = false;

        let left_raw = self.default_left_input.read(cx).value().trim().to_string();
        let next_left = (!left_raw.is_empty()).then(|| PathBuf::from(left_raw));
        if config.default_left_dir != next_left {
            config.default_left_dir = next_left;
            changed = true;
        }

        let right_raw = self.default_right_input.read(cx).value().trim().to_string();
        let next_right = (!right_raw.is_empty()).then(|| PathBuf::from(right_raw));
        if config.default_right_dir != next_right {
            config.default_right_dir = next_right;
            changed = true;
        }

        let ed_raw = self.editor_input.read(cx).value().trim().to_string();
        let next_ed = (!ed_raw.is_empty()).then_some(ed_raw);
        if config.editor_command != next_ed {
            config.editor_command = next_ed;
            changed = true;
        }

        let term_raw = self.terminal_input.read(cx).value().trim().to_string();
        let next_term = (!term_raw.is_empty()).then_some(term_raw);
        if config.terminal_command != next_term {
            config.terminal_command = next_term;
            changed = true;
        }

        let diff_raw = self.diff_input.read(cx).value().trim().to_string();
        let next_diff = (!diff_raw.is_empty()).then_some(diff_raw);
        if config.diff_command != next_diff {
            config.diff_command = next_diff;
            changed = true;
        }

        let enc_raw = self
            .viewer_encoding_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let next_enc = if enc_raw.is_empty() {
            "GBK".to_string()
        } else {
            enc_raw
        };
        if config.viewer_encoding_fallback != next_enc {
            config.viewer_encoding_fallback = next_enc;
            changed = true;
        }

        let max_mb_raw = self.viewer_max_mb_input.read(cx).value().trim().to_string();
        if let Ok(parsed) = max_mb_raw.parse::<u32>() {
            let clamped = parsed.clamp(1, 4096);
            if config.viewer_max_preview_mb != clamped {
                config.viewer_max_preview_mb = clamped;
                changed = true;
            }
        }

        let timeout_raw = self.ftp_timeout_input.read(cx).value().trim().to_string();
        if let Ok(parsed) = timeout_raw.parse::<u32>() {
            let clamped = parsed.clamp(1, 600);
            if config.ftp_timeout_secs != clamped {
                config.ftp_timeout_secs = clamped;
                changed = true;
            }
        }

        let speed_raw = self.speed_limit_input.read(cx).value().trim().to_string();
        if let Ok(parsed) = speed_raw.parse::<u32>()
            && config.transfer_speed_limit_kbps != parsed
        {
            config.transfer_speed_limit_kbps = parsed;
            changed = true;
        }

        changed
    }

    pub(crate) fn refresh_inputs_from_config(
        &self,
        config: &SlufyConfig,
        window: &mut Window,
        cx: &mut App,
    ) {
        set_input_if_diff(
            &self.default_left_input,
            opt_path_str(config.default_left_dir.as_deref()),
            window,
            cx,
        );
        set_input_if_diff(
            &self.default_right_input,
            opt_path_str(config.default_right_dir.as_deref()),
            window,
            cx,
        );
        set_input_if_diff(
            &self.editor_input,
            config.editor_command.clone().unwrap_or_default(),
            window,
            cx,
        );
        set_input_if_diff(
            &self.terminal_input,
            config.terminal_command.clone().unwrap_or_default(),
            window,
            cx,
        );
        set_input_if_diff(
            &self.diff_input,
            config.diff_command.clone().unwrap_or_default(),
            window,
            cx,
        );
        set_input_if_diff(
            &self.viewer_encoding_input,
            config.viewer_encoding_fallback.clone(),
            window,
            cx,
        );
        set_input_if_diff(
            &self.viewer_max_mb_input,
            config.viewer_max_preview_mb.to_string(),
            window,
            cx,
        );
        set_input_if_diff(
            &self.ftp_timeout_input,
            config.ftp_timeout_secs.to_string(),
            window,
            cx,
        );
        set_input_if_diff(
            &self.speed_limit_input,
            config.transfer_speed_limit_kbps.to_string(),
            window,
            cx,
        );
    }

    #[allow(dead_code)]
    pub(crate) fn is_any_input_focused(&self, window: &Window, cx: &App) -> bool {
        [
            &self.search_input,
            &self.default_left_input,
            &self.default_right_input,
            &self.editor_input,
            &self.terminal_input,
            &self.diff_input,
            &self.ignore_tag_input,
            &self.assoc_ext_input,
            &self.assoc_cmd_input,
            &self.viewer_encoding_input,
            &self.viewer_max_mb_input,
            &self.ftp_timeout_input,
            &self.speed_limit_input,
        ]
        .into_iter()
        .any(|inp| inp.focus_handle(cx).is_focused(window))
    }

    #[allow(dead_code)]
    pub(crate) fn sync_locale_placeholders(
        &self,
        locale: Locale,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.search_input.update(cx, |inp, cx| {
            inp.set_placeholder(search_placeholder(locale), window, cx)
        });
        self.default_left_input.update(cx, |inp, cx| {
            inp.set_placeholder(default_left_placeholder(locale), window, cx)
        });
        self.default_right_input.update(cx, |inp, cx| {
            inp.set_placeholder(default_right_placeholder(locale), window, cx)
        });
        self.editor_input.update(cx, |inp, cx| {
            inp.set_placeholder(editor_placeholder(locale), window, cx)
        });
        self.terminal_input.update(cx, |inp, cx| {
            inp.set_placeholder(terminal_placeholder(locale), window, cx)
        });
        self.diff_input.update(cx, |inp, cx| {
            inp.set_placeholder(diff_placeholder(locale), window, cx)
        });
        self.ignore_tag_input.update(cx, |inp, cx| {
            inp.set_placeholder(ignore_tag_placeholder(locale), window, cx)
        });
        self.assoc_ext_input.update(cx, |inp, cx| {
            inp.set_placeholder(tr(locale, ".ext（如 pdf）", ".ext (e.g. pdf)"), window, cx)
        });
        self.assoc_cmd_input.update(cx, |inp, cx| {
            inp.set_placeholder(assoc_cmd_placeholder(locale), window, cx)
        });
    }
}

fn opt_path_str(p: Option<&Path>) -> String {
    p.map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn set_input_if_diff(
    input: &Entity<InputState>,
    target: String,
    window: &mut Window,
    cx: &mut App,
) {
    if input.read(cx).value().as_ref() != target {
        input.update(cx, |inp, cx| {
            inp.set_value(target, window, cx);
        });
    }
}

const fn search_placeholder(locale: Locale) -> &'static str {
    tr(
        locale,
        "实时搜索全部设置项（如：行高、隐藏、确认、终端、F5）...",
        "Search all settings live (e.g. density, hidden, confirm, terminal, F5)...",
    )
}

const fn default_left_placeholder(locale: Locale) -> &'static str {
    tr(
        locale,
        "左面板默认目录路径（留空使用用户主目录）",
        "Default left pane folder (empty = Home)",
    )
}

const fn default_right_placeholder(locale: Locale) -> &'static str {
    tr(
        locale,
        "右面板默认目录路径（留空使用用户主目录）",
        "Default right pane folder (empty = Home)",
    )
}

const fn editor_placeholder(locale: Locale) -> &'static str {
    #[cfg(target_os = "macos")]
    {
        tr(
            locale,
            "例如 code --wait、zed 或 open -a TextEdit（留空使用系统默认）",
            "e.g. code --wait, zed, or open -a TextEdit (empty = OS default)",
        )
    }
    #[cfg(not(target_os = "macos"))]
    {
        tr(
            locale,
            "例如 code --wait、zed 或 notepad.exe（留空使用系统默认）",
            "e.g. code --wait, zed, or notepad.exe (empty = OS default)",
        )
    }
}

const fn terminal_placeholder(locale: Locale) -> &'static str {
    tr(
        locale,
        "例如 wt.exe -d %P 或 ghostty（留空自动打开系统终端）",
        "e.g. wt.exe -d %P or ghostty (empty = OS default terminal)",
    )
}

const fn diff_placeholder(locale: Locale) -> &'static str {
    tr(
        locale,
        "例如 code --diff %P%N %T%N（留空使用内置双栏差异对比）",
        "e.g. code --diff %P%N %T%N (empty = built-in diff modal)",
    )
}

const fn ignore_tag_placeholder(locale: Locale) -> &'static str {
    tr(
        locale,
        "输入目录或通配符（如 *.log 或 .cache），回车添加...",
        "Enter folder or glob (e.g. *.log or .cache), press Enter...",
    )
}

const fn assoc_cmd_placeholder(locale: Locale) -> &'static str {
    tr(
        locale,
        "打开命令（支持 %P%N 宏，如 sumatrapdf %P%N）",
        "Open command (supports %P%N, e.g. code %P%N)",
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RecordedKeyOutcome {
    IgnoreModifierOnly,
    Cancel,
    Commit(String),
}

fn classify_recorded_keystroke(ks: &Keystroke, platform: ShortcutPlatform) -> RecordedKeyOutcome {
    let raw = ks.key.trim();
    if raw.is_empty() {
        return RecordedKeyOutcome::IgnoreModifierOnly;
    }
    let lower = raw.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "control"
            | "ctrl"
            | "shift"
            | "alt"
            | "option"
            | "platform"
            | "cmd"
            | "command"
            | "super"
            | "win"
            | "meta"
            | "fn"
            | "function"
            | "capslock"
    ) {
        return RecordedKeyOutcome::IgnoreModifierOnly;
    }

    let has_any_mod =
        ks.modifiers.control || ks.modifiers.alt || ks.modifiers.shift || ks.modifiers.platform;
    if matches!(lower.as_str(), "escape" | "esc") && !has_any_mod {
        return RecordedKeyOutcome::Cancel;
    }

    let canonical_key = match lower.as_str() {
        "delete" | "del" => "Del".to_string(),
        "insert" | "ins" => "Ins".to_string(),
        "backspace" => "Backspace".to_string(),
        "enter" | "return" => "Enter".to_string(),
        "space" => "Space".to_string(),
        "tab" => "Tab".to_string(),
        "escape" | "esc" => "Esc".to_string(),
        "up" => "Up".to_string(),
        "down" => "Down".to_string(),
        "left" => "Left".to_string(),
        "right" => "Right".to_string(),
        "home" => "Home".to_string(),
        "end" => "End".to_string(),
        "pageup" | "pgup" => "PageUp".to_string(),
        "pagedown" | "pgdn" => "PageDown".to_string(),
        s if s.starts_with('f') && s.len() <= 3 && s[1..].chars().all(|c| c.is_ascii_digit()) => {
            s.to_ascii_uppercase()
        }
        s if s.chars().count() == 1 => s.to_ascii_uppercase(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => return RecordedKeyOutcome::IgnoreModifierOnly,
            }
        }
    };

    let mut parts: Vec<&str> = Vec::with_capacity(5);
    if ks.modifiers.control {
        parts.push("Ctrl");
    }
    if ks.modifiers.alt {
        parts.push("Alt");
    }
    if ks.modifiers.platform {
        parts.push(match platform {
            ShortcutPlatform::MacOs => "Cmd",
            ShortcutPlatform::WindowsLinux => "Win",
        });
    }
    if ks.modifiers.shift {
        parts.push("Shift");
    }

    let mut chord = parts.join("+");
    if !chord.is_empty() {
        chord.push('+');
    }
    chord.push_str(&canonical_key);
    RecordedKeyOutcome::Commit(chord)
}

fn matches_query(query: &str, haystacks: &[&str]) -> bool {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return true;
    }
    let lowered_haystacks: Vec<String> = haystacks.iter().map(|s| s.to_lowercase()).collect();
    trimmed
        .split_whitespace()
        .map(str::to_lowercase)
        .all(|token| lowered_haystacks.iter().any(|h| h.contains(&token)))
}

fn category_modified_count(cat: SettingsCategory, cfg: &SlufyConfig, def: &SlufyConfig) -> usize {
    match cat {
        SettingsCategory::All => {
            category_modified_count(SettingsCategory::General, cfg, def)
                + category_modified_count(SettingsCategory::Appearance, cfg, def)
                + category_modified_count(SettingsCategory::Panels, cfg, def)
                + category_modified_count(SettingsCategory::FileOps, cfg, def)
                + category_modified_count(SettingsCategory::ViewerTools, cfg, def)
                + category_modified_count(SettingsCategory::NetworkArchive, cfg, def)
                + category_modified_count(SettingsCategory::Keymap, cfg, def)
        }
        SettingsCategory::General => {
            usize::from(Locale::from_code(&cfg.locale) != Locale::from_code(&def.locale))
                + usize::from(
                    cfg.startup_policy != def.startup_policy
                        || cfg.default_left_dir != def.default_left_dir
                        || cfg.default_right_dir != def.default_right_dir,
                )
                + usize::from(cfg.single_instance_default != def.single_instance_default)
                + usize::from(cfg.auto_save_session != def.auto_save_session)
        }
        SettingsCategory::Appearance => {
            usize::from(cfg.theme != def.theme)
                + usize::from(cfg.row_density != def.row_density)
                + usize::from(cfg.size_unit != def.size_unit)
                + usize::from(cfg.date_format != def.date_format)
                + usize::from(cfg.show_unified_sidebar != def.show_unified_sidebar)
                + usize::from(cfg.hide_single_tab != def.hide_single_tab)
                + usize::from(cfg.show_fn_key_bar != def.show_fn_key_bar)
                + usize::from(cfg.show_command_bar != def.show_command_bar)
        }
        SettingsCategory::Panels => {
            usize::from(cfg.dirs_first != def.dirs_first)
                + usize::from(cfg.natural_sort != def.natural_sort)
                + usize::from(cfg.show_hidden_default != def.show_hidden_default)
                + usize::from(cfg.single_click_open != def.single_click_open)
                + usize::from(cfg.filter_match_mode != def.filter_match_mode)
                + usize::from(cfg.locked_tab_auto_return_root != def.locked_tab_auto_return_root)
        }
        SettingsCategory::FileOps => {
            usize::from(cfg.confirm_copy_move != def.confirm_copy_move)
                + usize::from(cfg.confirm_trash_delete != def.confirm_trash_delete)
                + usize::from(cfg.default_conflict_policy != def.default_conflict_policy)
                + usize::from(cfg.verify_hash_after_copy != def.verify_hash_after_copy)
                + usize::from(cfg.ignore_patterns != def.ignore_patterns)
        }
        SettingsCategory::ViewerTools => {
            usize::from(cfg.viewer_word_wrap != def.viewer_word_wrap)
                + usize::from(cfg.viewer_max_preview_mb != def.viewer_max_preview_mb)
                + usize::from(cfg.viewer_encoding_fallback != def.viewer_encoding_fallback)
                + usize::from(cfg.editor_command != def.editor_command)
                + usize::from(cfg.terminal_command != def.terminal_command)
                + usize::from(cfg.diff_command != def.diff_command)
                + usize::from(cfg.file_associations != def.file_associations)
        }
        SettingsCategory::NetworkArchive => {
            usize::from(cfg.ftp_passive_default != def.ftp_passive_default)
                + usize::from(cfg.ftp_timeout_secs != def.ftp_timeout_secs)
                + usize::from(cfg.transfer_max_concurrent != def.transfer_max_concurrent)
                + usize::from(cfg.transfer_speed_limit_kbps != def.transfer_speed_limit_kbps)
                + usize::from(cfg.archive_default_format != def.archive_default_format)
        }
        SettingsCategory::Keymap => {
            cfg.custom_shortcuts.len() + usize::from(cfg.show_perf_metrics != def.show_perf_metrics)
        }
    }
}

/// Modern 7-domain Master-Detail Settings Center with real-time search, instant persistence,
/// modified accent indicators, per-setting reset, and interactive click-to-record Keymap Editor.
pub(crate) fn render_settings_center(
    state: &SettingsModalState,
    config: &SlufyConfig,
    config_path: &Path,
    locale: Locale,
    dispatch: SettingsDispatchFn,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    state.dispatch_slot.set(Some(dispatch));

    let theme = cx.theme().colors;
    let default_cfg = SlufyConfig::default();
    let query = state.search_input.read(cx).value().trim().to_string();
    let is_searching = !query.is_empty();
    let recording_cmd = state.recording_cmd;

    let header = render_header_bar(state, locale, dispatch, cx);
    let sidebar = render_master_sidebar(
        state,
        config,
        &default_cfg,
        is_searching,
        locale,
        dispatch,
        cx,
    );
    let detail_pane = render_detail_pane(
        state,
        config,
        &default_cfg,
        config_path,
        &query,
        locale,
        dispatch,
        cx,
    );

    div()
        .id("settings-modal-backdrop")
        .key_context("SlufyDialog")
        .track_focus(&state.focus_handle)
        .absolute()
        .inset_0()
        .bg(theme.overlay)
        .flex()
        .items_center()
        .justify_center()
        .when_some(recording_cmd, |el, cmd_id| {
            el.capture_key_down(cx.listener(move |this, ev: &KeyDownEvent, window, cx| {
                cx.stop_propagation();
                match classify_recorded_keystroke(&ev.keystroke, ShortcutPlatform::current()) {
                    RecordedKeyOutcome::IgnoreModifierOnly => {}
                    RecordedKeyOutcome::Cancel => {
                        dispatch(this, SettingsEvent::CancelRecordingKey, window, cx);
                    }
                    RecordedKeyOutcome::Commit(chord) => {
                        dispatch(
                            this,
                            SettingsEvent::CommitRecordedKey { id: cmd_id, chord },
                            window,
                            cx,
                        );
                    }
                }
            }))
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, window, cx| {
                dispatch(this, SettingsEvent::Close, window, cx);
            }),
        )
        .child(
            v_flex()
                .id("settings-center-card")
                .w(px(920.0))
                .h(px(600.0))
                .rounded(px(12.0))
                .bg(theme.popover)
                .border_1()
                .border_color(theme.border)
                .shadow_lg()
                .overflow_hidden()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(header)
                .child(
                    h_flex()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .child(sidebar)
                        .child(detail_pane),
                ),
        )
        .into_any_element()
}

fn render_header_bar(
    state: &SettingsModalState,
    locale: Locale,
    dispatch: SettingsDispatchFn,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let settings_key = command_shortcut(CommandId::CONFIG_SETTINGS).unwrap_or("Ctrl+,");

    h_flex()
        .flex_none()
        .h(px(52.0))
        .w_full()
        .px_4()
        .gap_3()
        .items_center()
        .justify_between()
        .bg(theme.popover)
        .border_b_1()
        .border_color(theme.border)
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .gap_3()
                .items_center()
                .child(
                    h_flex()
                        .flex_none()
                        .gap_2()
                        .items_center()
                        .child(
                            Icon::new(LucideIcon::Settings)
                                .small()
                                .text_color(theme.blue),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.foreground)
                                .child(tr(locale, "设置中心", "Settings")),
                        )
                        .child(Kbd::label(settings_key).outline()),
                )
                .child(
                    div().flex_1().min_w(px(180.0)).max_w(px(310.0)).child(
                        Input::new(&state.search_input)
                            .small()
                            .cleanable(true)
                            .prefix(
                                Icon::new(LucideIcon::Search)
                                    .xsmall()
                                    .text_color(theme.muted_foreground),
                            ),
                    ),
                ),
        )
        .child(
            h_flex()
                .flex_none()
                .gap_1p5()
                .items_center()
                .child(
                    h_flex()
                        .px_2()
                        .py_1()
                        .rounded(px(6.0))
                        .bg(theme.green.alpha(0.10))
                        .border_1()
                        .border_color(theme.green.alpha(0.28))
                        .text_xs()
                        .text_color(theme.green)
                        .child(tr(
                            locale,
                            "✓ 所有更改即时生效并自动保存至 config.toml",
                            "✓ Changes apply instantly and auto-save to config.toml",
                        )),
                )
                .child(
                    Button::new("settings-open-toml")
                        .tab_stop(false)
                        .xsmall()
                        .outline()
                        .icon(LucideIcon::FileCode)
                        .label(tr(locale, "打开 config.toml", "Open config.toml"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            dispatch(this, SettingsEvent::OpenConfigToml, window, cx);
                        })),
                )
                .child(
                    Button::new("settings-open-dir")
                        .tab_stop(false)
                        .xsmall()
                        .outline()
                        .icon(LucideIcon::FolderOpen)
                        .label(tr(locale, "配置目录", "Config Dir"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            dispatch(this, SettingsEvent::OpenConfigDir, window, cx);
                        })),
                )
                .child(
                    Button::new("settings-close-x")
                        .tab_stop(false)
                        .xsmall()
                        .ghost()
                        .icon(LucideIcon::X)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            dispatch(this, SettingsEvent::Close, window, cx);
                        })),
                ),
        )
        .into_any_element()
}

fn render_master_sidebar(
    state: &SettingsModalState,
    config: &SlufyConfig,
    default_cfg: &SlufyConfig,
    is_searching: bool,
    locale: Locale,
    dispatch: SettingsDispatchFn,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let total_modified = category_modified_count(SettingsCategory::All, config, default_cfg);

    let nav_items = SettingsCategory::ALL_NAV
        .into_iter()
        .enumerate()
        .map(|(ix, cat)| {
            let is_active = !is_searching && state.category == cat;
            let mod_count = category_modified_count(cat, config, default_cfg);
            let search_input = state.search_input.clone();
            let detail_scroll = state.detail_scroll.clone();

            h_flex()
                .id(("settings-nav-cat", ix))
                .w_full()
                .h(px(32.0))
                .px_2p5()
                .gap_2()
                .items_center()
                .justify_between()
                .rounded(px(6.0))
                .cursor_pointer()
                .border_1()
                .bg(if is_active {
                    theme.background
                } else {
                    transparent_black()
                })
                .border_color(if is_active {
                    theme.blue
                } else {
                    transparent_black()
                })
                .hover(|s| {
                    if is_active {
                        s.bg(theme.background)
                    } else {
                        s.bg(theme.list_hover)
                    }
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        if !search_input.read(cx).value().is_empty() {
                            search_input.update(cx, |inp, cx| {
                                inp.set_value(String::new(), window, cx);
                            });
                        }
                        detail_scroll.scroll_to_top_of_item(0);
                        dispatch(this, SettingsEvent::SelectCategory(cat), window, cx);
                    }),
                )
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_2()
                        .items_center()
                        .child(Icon::new(cat.icon()).xsmall().text_color(if is_active {
                            theme.blue
                        } else {
                            theme.muted_foreground
                        }))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .font_weight(if is_active {
                                    FontWeight::MEDIUM
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(if is_active {
                                    theme.blue
                                } else {
                                    theme.foreground
                                })
                                .child(cat.nav_label(locale)),
                        ),
                )
                .when(mod_count > 0 && cat != SettingsCategory::All, |el| {
                    el.child(
                        div()
                            .flex_none()
                            .px_1p5()
                            .py(px(1.0))
                            .rounded(px(10.0))
                            .bg(theme.blue.alpha(0.14))
                            .text_xs()
                            .text_color(theme.blue)
                            .child(mod_count.to_string()),
                    )
                })
        });

    v_flex()
        .flex_none()
        .w(px(204.0))
        .h_full()
        .p_2()
        .justify_between()
        .bg(theme.tab_bar)
        .border_r_1()
        .border_color(theme.border)
        .child(v_flex().w_full().gap_1().children(nav_items))
        .child(
            v_flex()
                .w_full()
                .pt_2()
                .gap_1p5()
                .border_t_1()
                .border_color(theme.border)
                .child(
                    div()
                        .px_1()
                        .text_xs()
                        .text_color(if total_modified > 0 {
                            theme.blue
                        } else {
                            theme.muted_foreground
                        })
                        .child(if total_modified > 0 {
                            match locale {
                                Locale::ZhCn => format!("已自定义 {total_modified} 项配置"),
                                Locale::EnUs => format!("{total_modified} customized settings"),
                            }
                        } else {
                            tr(locale, "当前均为默认配置", "All settings at defaults").to_string()
                        }),
                )
                .when(total_modified > 0, |el| {
                    el.child(
                        Button::new("settings-sidebar-reset-all")
                            .tab_stop(false)
                            .xsmall()
                            .outline()
                            .icon(LucideIcon::RotateCcw)
                            .label(tr(locale, "恢复全部默认", "Reset All Defaults"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                dispatch(this, SettingsEvent::ResetAllDefaults, window, cx);
                            })),
                    )
                }),
        )
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn render_detail_pane(
    state: &SettingsModalState,
    config: &SlufyConfig,
    default_cfg: &SlufyConfig,
    config_path: &Path,
    query: &str,
    locale: Locale,
    dispatch: SettingsDispatchFn,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let is_searching = !query.is_empty();
    let active_cat = state.category;

    let mut sections: Vec<AnyElement> = Vec::new();
    let mut matched_cards = 0usize;

    if is_searching {
        // Global real-time search filters across ALL 7 categories simultaneously.
        let ordered_cats = [
            SettingsCategory::General,
            SettingsCategory::Appearance,
            SettingsCategory::Panels,
            SettingsCategory::FileOps,
            SettingsCategory::ViewerTools,
            SettingsCategory::NetworkArchive,
            SettingsCategory::Keymap,
        ];
        for cat in ordered_cats {
            let cards = build_domain_cards(
                cat,
                state,
                config,
                default_cfg,
                config_path,
                query,
                locale,
                dispatch,
                cx,
            );
            if !cards.is_empty() {
                matched_cards += cards.len();
                sections.push(render_domain_group_header(cat, locale, cx));
                sections.extend(cards);
            }
        }
    } else if active_cat == SettingsCategory::All {
        // Curated Featured & Complete view: leads with Appearance, Row Density & Chrome,
        // followed by FileOps (Confirmations & Ignore Tag-Chips), Panels, Viewer & Tools,
        // General & Startup, Network & Archive, and Keymap quick jump + Developer card.
        sections.push(render_page_banner(SettingsCategory::All, locale, cx));
        for cat in [
            SettingsCategory::Appearance,
            SettingsCategory::FileOps,
            SettingsCategory::Panels,
            SettingsCategory::ViewerTools,
            SettingsCategory::General,
            SettingsCategory::NetworkArchive,
        ] {
            let cards = build_domain_cards(
                cat,
                state,
                config,
                default_cfg,
                config_path,
                "",
                locale,
                dispatch,
                cx,
            );
            if !cards.is_empty() {
                matched_cards += cards.len();
                sections.push(render_domain_group_header(cat, locale, cx));
                sections.extend(cards);
            }
        }
        sections.push(render_domain_group_header(
            SettingsCategory::Keymap,
            locale,
            cx,
        ));
        sections.push(render_keymap_jump_card(state, config, locale, dispatch, cx));
        sections.push(render_developer_perf_card(
            config,
            default_cfg,
            locale,
            dispatch,
            cx,
        ));
        matched_cards += 2;
    } else {
        sections.push(render_page_banner(active_cat, locale, cx));
        let cards = build_domain_cards(
            active_cat,
            state,
            config,
            default_cfg,
            config_path,
            "",
            locale,
            dispatch,
            cx,
        );
        matched_cards += cards.len();
        sections.extend(cards);
    }

    let mut content = v_flex().w_full().p_4().pr_5().gap_2p5();
    if is_searching {
        content = content.child(render_search_status_banner(
            query,
            matched_cards,
            &state.search_input,
            locale,
            cx,
        ));
    }
    if matched_cards == 0 {
        content = content.child(render_empty_search_state(
            query,
            &state.search_input,
            locale,
            cx,
        ));
    } else {
        content = content.children(sections);
    }

    div()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .h_full()
        .bg(theme.popover)
        .relative()
        .child(
            div()
                .id("settings-detail-scroll-area")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&state.detail_scroll)
                .child(content),
        )
        .child(Scrollbar::vertical(&state.detail_scroll))
        .into_any_element()
}

fn render_page_banner(
    cat: SettingsCategory,
    locale: Locale,
    cx: &Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    v_flex()
        .w_full()
        .pb_1()
        .gap_0p5()
        .child(
            h_flex()
                .gap_2()
                .items_center()
                .child(Icon::new(cat.icon()).small().text_color(theme.blue))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.foreground)
                        .child(cat.section_title(locale)),
                ),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(cat.section_desc(locale)),
        )
        .into_any_element()
}

fn render_domain_group_header(
    cat: SettingsCategory,
    locale: Locale,
    cx: &Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    h_flex()
        .w_full()
        .pt_2()
        .pb_0p5()
        .gap_1p5()
        .items_center()
        .border_b_1()
        .border_color(theme.border.alpha(0.6))
        .child(Icon::new(cat.icon()).xsmall().text_color(theme.blue))
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.blue)
                .child(cat.nav_label(locale)),
        )
        .into_any_element()
}

fn render_search_status_banner(
    query: &str,
    count: usize,
    search_input: &Entity<InputState>,
    locale: Locale,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let search_handle = search_input.clone();

    h_flex()
        .w_full()
        .px_3()
        .py_2()
        .rounded(px(8.0))
        .bg(theme.blue.alpha(0.10))
        .border_1()
        .border_color(theme.blue.alpha(0.30))
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            h_flex()
                .gap_2()
                .items_center()
                .child(Icon::new(LucideIcon::Search).xsmall().text_color(theme.blue))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.foreground)
                        .child(match locale {
                            Locale::ZhCn => {
                                format!("跨 7 大分类实时检索 “{query}”：匹配 {count} 项")
                            }
                            Locale::EnUs => {
                                format!("Global search for \"{query}\": {count} matches across 7 categories")
                            }
                        }),
                ),
        )
        .child(
            Button::new("settings-clear-search-banner")
                .tab_stop(false)
                .xsmall()
                .ghost()
                .label(tr(locale, "清除过滤", "Clear"))
                .on_click(cx.listener(move |_, _, window, cx| {
                    search_handle.update(cx, |inp, cx| {
                        inp.set_value(String::new(), window, cx);
                    });
                })),
        )
        .into_any_element()
}

fn render_empty_search_state(
    query: &str,
    search_input: &Entity<InputState>,
    locale: Locale,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let search_handle = search_input.clone();

    v_flex()
        .w_full()
        .py_8()
        .px_4()
        .gap_2p5()
        .items_center()
        .justify_center()
        .rounded(px(8.0))
        .bg(theme.background)
        .border_1()
        .border_color(theme.border)
        .child(
            Icon::new(LucideIcon::SearchX)
                .large()
                .text_color(theme.muted_foreground),
        )
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.foreground)
                .child(match locale {
                    Locale::ZhCn => format!("未找到与 “{query}” 匹配的设置项或快捷键"),
                    Locale::EnUs => format!("No settings or shortcuts matched \"{query}\""),
                }),
        )
        .child(
            Button::new("settings-empty-clear-search")
                .tab_stop(false)
                .xsmall()
                .outline()
                .label(tr(locale, "清空搜索关键词", "Clear Search Query"))
                .on_click(cx.listener(move |_, _, window, cx| {
                    search_handle.update(cx, |inp, cx| {
                        inp.set_value(String::new(), window, cx);
                    });
                })),
        )
        .into_any_element()
}

/// Standard inline row setting card with 3px primary left modified indicator & single-item reset.
#[allow(clippy::too_many_arguments)]
fn render_row_card(
    id: &'static str,
    title: String,
    desc: String,
    modified: bool,
    locale: Locale,
    on_reset: impl Fn(&mut SlufyWorkspace, &mut Window, &mut Context<SlufyWorkspace>) + 'static,
    control: AnyElement,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;

    div()
        .w_full()
        .rounded(px(8.0))
        .bg(theme.background)
        .border_1()
        .border_color(if modified {
            theme.blue.alpha(0.45)
        } else {
            theme.border
        })
        .overflow_hidden()
        .relative()
        .when(modified, |d| {
            d.child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(3.0))
                    .bg(theme.blue),
            )
        })
        .child(
            h_flex()
                .w_full()
                .px_3p5()
                .py_2p5()
                .gap_3()
                .items_center()
                .justify_between()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(desc),
                        ),
                )
                .child(
                    h_flex()
                        .flex_none()
                        .gap_2()
                        .items_center()
                        .when(modified, |row| {
                            row.child(
                                Button::new((gpui_kit::ElementId::from("reset-row"), id))
                                    .tab_stop(false)
                                    .xsmall()
                                    .outline()
                                    .label(tr(locale, "↺ 重置", "↺ Reset"))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        on_reset(this, window, cx);
                                    })),
                            )
                        })
                        .child(control),
                ),
        )
        .into_any_element()
}

/// Multi-row block setting card (for text inputs, presets, tag-chips, or associations)
/// with 3px primary left modified indicator & single-item reset.
#[allow(clippy::too_many_arguments)]
fn render_block_card(
    id: &'static str,
    title: String,
    desc: String,
    modified: bool,
    locale: Locale,
    on_reset: impl Fn(&mut SlufyWorkspace, &mut Window, &mut Context<SlufyWorkspace>) + 'static,
    header_right: Option<AnyElement>,
    body: AnyElement,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;

    div()
        .w_full()
        .rounded(px(8.0))
        .bg(theme.background)
        .border_1()
        .border_color(if modified {
            theme.blue.alpha(0.45)
        } else {
            theme.border
        })
        .overflow_hidden()
        .relative()
        .when(modified, |d| {
            d.child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(3.0))
                    .bg(theme.blue),
            )
        })
        .child(
            v_flex()
                .w_full()
                .px_3p5()
                .py_3()
                .gap_2p5()
                .child(
                    h_flex()
                        .w_full()
                        .gap_3()
                        .items_start()
                        .justify_between()
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(theme.foreground)
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child(desc),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_none()
                                .gap_2()
                                .items_center()
                                .when(modified, |row| {
                                    row.child(
                                        Button::new((gpui_kit::ElementId::from("reset-block"), id))
                                            .tab_stop(false)
                                            .xsmall()
                                            .outline()
                                            .label(tr(locale, "↺ 重置", "↺ Reset"))
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                on_reset(this, window, cx);
                                            })),
                                    )
                                })
                                .children(header_right),
                        ),
                )
                .child(body),
        )
        .into_any_element()
}

/// Crisp GPU-rendered pill toggle switch with high contrast in both dark and light themes.
fn render_toggle_switch(
    id: &'static str,
    checked: bool,
    on_toggle: impl Fn(&mut SlufyWorkspace, &mut Window, &mut Context<SlufyWorkspace>) + 'static,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;

    h_flex()
        .id((gpui_kit::ElementId::from("toggle-switch"), id))
        .w(px(38.0))
        .h(px(20.0))
        .px(px(2.0))
        .rounded(px(10.0))
        .cursor_pointer()
        .items_center()
        .when(checked, |d| {
            d.justify_end()
                .bg(theme.blue)
                .border_1()
                .border_color(theme.blue)
        })
        .when(!checked, |d| {
            d.justify_start()
                .bg(theme.secondary)
                .border_1()
                .border_color(theme.border)
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, window, cx| {
                on_toggle(this, window, cx);
            }),
        )
        .child(div().size(px(14.0)).rounded(px(7.0)).bg(if checked {
            theme.primary_foreground
        } else {
            theme.muted_foreground
        }))
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn render_bool_toggle_card(
    id: &'static str,
    title_zh: &'static str,
    title_en: &'static str,
    desc_zh: &'static str,
    desc_en: &'static str,
    current: bool,
    default_val: bool,
    locale: Locale,
    set_field: fn(&mut SlufyConfig, bool),
    dispatch: SettingsDispatchFn,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let modified = current != default_val;
    let next_val = !current;
    let toggle = render_toggle_switch(
        id,
        current,
        move |this, window, cx| {
            dispatch(
                this,
                SettingsEvent::MutateConfig(Box::new(move |cfg| set_field(cfg, next_val))),
                window,
                cx,
            );
        },
        cx,
    );

    render_row_card(
        id,
        tr(locale, title_zh, title_en).to_string(),
        tr(locale, desc_zh, desc_en).to_string(),
        modified,
        locale,
        move |this, window, cx| {
            dispatch(
                this,
                SettingsEvent::MutateConfig(Box::new(move |cfg| set_field(cfg, default_val))),
                window,
                cx,
            );
        },
        toggle,
        cx,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_domain_cards(
    cat: SettingsCategory,
    state: &SettingsModalState,
    config: &SlufyConfig,
    default_cfg: &SlufyConfig,
    config_path: &Path,
    query: &str,
    locale: Locale,
    dispatch: SettingsDispatchFn,
    cx: &mut Context<SlufyWorkspace>,
) -> Vec<AnyElement> {
    match cat {
        SettingsCategory::All => Vec::new(),
        SettingsCategory::General => build_general_cards(
            state,
            config,
            default_cfg,
            config_path,
            query,
            locale,
            dispatch,
            cx,
        ),
        SettingsCategory::Appearance => {
            build_appearance_cards(config, default_cfg, query, locale, dispatch, cx)
        }
        SettingsCategory::Panels => {
            build_panels_cards(config, default_cfg, query, locale, dispatch, cx)
        }
        SettingsCategory::FileOps => {
            build_file_ops_cards(state, config, default_cfg, query, locale, dispatch, cx)
        }
        SettingsCategory::ViewerTools => {
            build_viewer_tools_cards(state, config, default_cfg, query, locale, dispatch, cx)
        }
        SettingsCategory::NetworkArchive => {
            build_network_archive_cards(state, config, default_cfg, query, locale, dispatch, cx)
        }
        SettingsCategory::Keymap => {
            build_keymap_cards(state, config, default_cfg, query, locale, dispatch, cx)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_general_cards(
    state: &SettingsModalState,
    config: &SlufyConfig,
    default_cfg: &SlufyConfig,
    config_path: &Path,
    query: &str,
    locale: Locale,
    dispatch: SettingsDispatchFn,
    cx: &mut Context<SlufyWorkspace>,
) -> Vec<AnyElement> {
    let theme = cx.theme().colors;
    let mono = cx.theme().mono_font_family.clone();
    let mut out = Vec::new();

    // 1. Interface Language
    if matches_query(
        query,
        &[
            "界面语言",
            "Interface Language",
            "简体中文 English locale zh-CN en-US 多语言 翻译",
        ],
    ) {
        let current_locale = Locale::from_code(&config.locale);
        let default_locale = Locale::from_code(&default_cfg.locale);
        let modified = current_locale != default_locale;
        let control = h_flex()
            .gap_1()
            .child(
                Button::new("set-lang-zh")
                    .tab_stop(false)
                    .xsmall()
                    .when(current_locale == Locale::ZhCn, |b| b.primary())
                    .when(current_locale != Locale::ZhCn, |b| b.outline())
                    .label("简体中文")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(|cfg| {
                                cfg.locale = "zh-CN".to_string();
                            })),
                            window,
                            cx,
                        );
                    })),
            )
            .child(
                Button::new("set-lang-en")
                    .tab_stop(false)
                    .xsmall()
                    .when(current_locale == Locale::EnUs, |b| b.primary())
                    .when(current_locale != Locale::EnUs, |b| b.outline())
                    .label("English")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(|cfg| {
                                cfg.locale = "en-US".to_string();
                            })),
                            window,
                            cx,
                        );
                    })),
            )
            .into_any_element();

        out.push(render_row_card(
            "general-locale",
            tr(locale, "界面语言", "Interface Language").to_string(),
            tr(
                locale,
                "实时切换简体中文与 English 界面文案，无需重启应用",
                "Switch Simplified Chinese and English UI live without restart",
            )
            .to_string(),
            modified,
            locale,
            move |this, window, cx| {
                let def_code = default_locale.code().to_string();
                dispatch(
                    this,
                    SettingsEvent::MutateConfig(Box::new(move |cfg| cfg.locale = def_code)),
                    window,
                    cx,
                );
            },
            control,
            cx,
        ));
    }

    // 2. Startup Directory Policy + conditional default_left_dir / default_right_dir
    if matches_query(
        query,
        &[
            "启动目录策略",
            "Startup Directory Policy",
            "恢复上次会话标签页 固定默认目录 restore session fixed default folder dir",
        ],
    ) {
        let modified = config.startup_policy != default_cfg.startup_policy
            || config.default_left_dir != default_cfg.default_left_dir
            || config.default_right_dir != default_cfg.default_right_dir;
        let policy = config.startup_policy;
        let left_pending = state.default_left_input.read(cx).value().trim()
            != opt_path_str(config.default_left_dir.as_deref());
        let right_pending = state.default_right_input.read(cx).value().trim()
            != opt_path_str(config.default_right_dir.as_deref());
        let any_pending = left_pending || right_pending;

        let seg = h_flex()
            .gap_1()
            .child(
                Button::new("set-startup-restore")
                    .tab_stop(false)
                    .xsmall()
                    .when(policy == StartupDirPolicy::RestoreSession, |b| b.primary())
                    .when(policy != StartupDirPolicy::RestoreSession, |b| b.outline())
                    .label(tr(locale, "恢复上次会话标签页", "Restore Session Tabs"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(|cfg| {
                                cfg.startup_policy = StartupDirPolicy::RestoreSession;
                            })),
                            window,
                            cx,
                        );
                    })),
            )
            .child(
                Button::new("set-startup-fixed")
                    .tab_stop(false)
                    .xsmall()
                    .when(policy == StartupDirPolicy::FixedDirs, |b| b.primary())
                    .when(policy != StartupDirPolicy::FixedDirs, |b| b.outline())
                    .label(tr(locale, "固定默认目录", "Fixed Directories"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(|cfg| {
                                cfg.startup_policy = StartupDirPolicy::FixedDirs;
                            })),
                            window,
                            cx,
                        );
                    })),
            )
            .into_any_element();

        let left_inp = state.default_left_input.clone();
        let right_inp = state.default_right_input.clone();

        if policy == StartupDirPolicy::FixedDirs
            || config.default_left_dir.is_some()
            || config.default_right_dir.is_some()
        {
            let body = v_flex()
                .w_full()
                .gap_2()
                .child(
                    h_flex()
                        .w_full()
                        .gap_2()
                        .items_center()
                        .child(
                            div()
                                .w(px(72.0))
                                .flex_none()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(tr(locale, "左面板目录", "Left Pane")),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(&state.default_left_input).small()),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .gap_2()
                        .items_center()
                        .child(
                            div()
                                .w(px(72.0))
                                .flex_none()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(tr(locale, "右面板目录", "Right Pane")),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(&state.default_right_input).small()),
                        )
                        .child(
                            Button::new("set-apply-startup-dirs")
                                .tab_stop(false)
                                .xsmall()
                                .when(any_pending, |b| b.primary())
                                .when(!any_pending, |b| b.outline())
                                .label(tr(locale, "应用", "Apply"))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    dispatch(this, SettingsEvent::SyncTextInputs, window, cx);
                                })),
                        ),
                )
                .into_any_element();

            out.push(render_block_card(
                "general-startup",
                tr(locale, "启动目录策略", "Startup Directory Policy").to_string(),
                tr(
                    locale,
                    "启动时自动恢复上次退出时的全部左右标签页，或始终打开指定的固定工作目录",
                    "Restore previous dual-pane tabs on launch, or open fixed startup folders",
                )
                .to_string(),
                modified,
                locale,
                move |this, window, cx| {
                    left_inp.update(cx, |inp, cx| inp.set_value(String::new(), window, cx));
                    right_inp.update(cx, |inp, cx| inp.set_value(String::new(), window, cx));
                    dispatch(
                        this,
                        SettingsEvent::MutateConfig(Box::new(|cfg| {
                            cfg.startup_policy = StartupDirPolicy::RestoreSession;
                            cfg.default_left_dir = None;
                            cfg.default_right_dir = None;
                        })),
                        window,
                        cx,
                    );
                },
                Some(seg),
                body,
                cx,
            ));
        } else {
            out.push(render_row_card(
                "general-startup",
                tr(locale, "启动目录策略", "Startup Directory Policy").to_string(),
                tr(
                    locale,
                    "启动时自动恢复上次退出时的全部左右标签页，或始终打开指定的固定工作目录",
                    "Restore previous dual-pane tabs on launch, or open fixed startup folders",
                )
                .to_string(),
                modified,
                locale,
                move |this, window, cx| {
                    left_inp.update(cx, |inp, cx| inp.set_value(String::new(), window, cx));
                    right_inp.update(cx, |inp, cx| inp.set_value(String::new(), window, cx));
                    dispatch(
                        this,
                        SettingsEvent::MutateConfig(Box::new(|cfg| {
                            cfg.startup_policy = StartupDirPolicy::RestoreSession;
                            cfg.default_left_dir = None;
                            cfg.default_right_dir = None;
                        })),
                        window,
                        cx,
                    );
                },
                seg,
                cx,
            ));
        }
    }

    // 3. Single-Instance Window Reuse
    if matches_query(
        query,
        &[
            "单实例窗口复用",
            "Single-Instance Window Reuse",
            "single instance ipc 进程 窗口 唤醒 复用",
        ],
    ) {
        out.push(render_bool_toggle_card(
            "general-single-instance",
            "默认启用单实例窗口复用",
            "Single-Instance Window Reuse by Default",
            "再次启动 Slufy 时自动激活已有主窗口并传递目标目录，避免开启多个重复窗口",
            "Focus existing Slufy window and hand off directory arguments on subsequent launches",
            config.single_instance_default,
            default_cfg.single_instance_default,
            locale,
            |cfg, v| cfg.single_instance_default = v,
            dispatch,
            cx,
        ));
    }

    // 4. Auto-Save Session
    if matches_query(
        query,
        &[
            "自动保存工作区会话",
            "Auto-Save Workspace Session",
            "auto save session tabs geometry 标签 会话 窗口尺寸",
        ],
    ) {
        out.push(render_bool_toggle_card(
            "general-autosave-session",
            "自动保存工作区标签与窗口状态",
            "Auto-Save Tabs & Window Session",
            "目录切换与退出时自动将左右标签页、分栏比例与窗口位置保存至 config.toml",
            "Automatically persist open tabs, split ratio, and window bounds to config.toml",
            config.auto_save_session,
            default_cfg.auto_save_session,
            locale,
            |cfg, v| cfg.auto_save_session = v,
            dispatch,
            cx,
        ));
    }

    // 5. Import wincmd.ini & Reset All Defaults
    if matches_query(
        query,
        &[
            "配置迁移与全局重置",
            "Migration & Reset",
            "wincmd.ini classic config import reset default 导入 恢复默认 config.toml",
        ],
    ) {
        let body = h_flex()
            .w_full()
            .gap_2()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .font_family(mono)
                    .text_color(theme.muted_foreground)
                    .child(format!(
                        "{}: {}",
                        tr(locale, "当前配置文件", "Config Path"),
                        config_path.display()
                    )),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap_1p5()
                    .child(
                        Button::new("set-import-wincmd")
                            .tab_stop(false)
                            .xsmall()
                            .outline()
                            .icon(LucideIcon::FolderOpen)
                            .label(tr(locale, "导入 wincmd.ini", "Import wincmd.ini"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                dispatch(this, SettingsEvent::ImportWincmdIni, window, cx);
                            })),
                    )
                    .child(
                        Button::new("set-reset-all-defaults")
                            .tab_stop(false)
                            .xsmall()
                            .outline()
                            .icon(LucideIcon::RotateCcw)
                            .label(tr(locale, "恢复全部默认设置", "Reset All Defaults"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                dispatch(this, SettingsEvent::ResetAllDefaults, window, cx);
                            })),
                    ),
            )
            .into_any_element();

        out.push(render_block_card(
            "general-migration-reset",
            tr(
                locale,
                "配置迁移与全局重置",
                "Config Migration & Global Reset",
            )
            .to_string(),
            tr(
                locale,
                "一键导入本机经典 wincmd.ini 收藏与标签页设置，或将所有选项恢复为出厂默认值",
                "Import classic wincmd.ini bookmarks & tab options, or restore factory defaults",
            )
            .to_string(),
            false,
            locale,
            |_, _, _| {},
            None,
            body,
            cx,
        ));
    }

    out
}

fn build_appearance_cards(
    config: &SlufyConfig,
    default_cfg: &SlufyConfig,
    query: &str,
    locale: Locale,
    dispatch: SettingsDispatchFn,
    cx: &mut Context<SlufyWorkspace>,
) -> Vec<AnyElement> {
    let mut out = Vec::new();

    // 1. Theme Mode (System / Dark / Light — 3-way segmented buttons)
    if matches_query(
        query,
        &[
            "界面主题模式",
            "Theme Mode",
            "跟随系统 深色 浅色 system dark light theme color 配色 暗色 亮色",
        ],
    ) {
        let modified = config.theme != default_cfg.theme;
        let cur = config.theme;
        let def_theme = default_cfg.theme;
        let control = h_flex()
            .gap_1()
            .child(
                Button::new("set-theme-system")
                    .tab_stop(false)
                    .xsmall()
                    .when(cur == ThemePreference::System, |b| b.primary())
                    .when(cur != ThemePreference::System, |b| b.outline())
                    .icon(LucideIcon::Monitor)
                    .label(tr(locale, "跟随系统", "System"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(|cfg| {
                                cfg.theme = ThemePreference::System;
                            })),
                            window,
                            cx,
                        );
                    })),
            )
            .child(
                Button::new("set-theme-dark")
                    .tab_stop(false)
                    .xsmall()
                    .when(cur == ThemePreference::Dark, |b| b.primary())
                    .when(cur != ThemePreference::Dark, |b| b.outline())
                    .icon(LucideIcon::Moon)
                    .label(tr(locale, "深色", "Dark"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(|cfg| {
                                cfg.theme = ThemePreference::Dark;
                            })),
                            window,
                            cx,
                        );
                    })),
            )
            .child(
                Button::new("set-theme-light")
                    .tab_stop(false)
                    .xsmall()
                    .when(cur == ThemePreference::Light, |b| b.primary())
                    .when(cur != ThemePreference::Light, |b| b.outline())
                    .icon(LucideIcon::Sun)
                    .label(tr(locale, "浅色", "Light"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(|cfg| {
                                cfg.theme = ThemePreference::Light;
                            })),
                            window,
                            cx,
                        );
                    })),
            )
            .into_any_element();

        out.push(render_row_card(
            "appearance-theme",
            tr(locale, "界面主题模式", "Theme Mode").to_string(),
            tr(
                locale,
                "支持自动检测操作系统深浅色外观，或固定高对比度深色 / 浅色 GPU 原生主题",
                "Sync automatically with OS appearance, or pin high-contrast Dark / Light GPU theme",
            )
            .to_string(),
            modified,
            locale,
            move |this, window, cx| {
                dispatch(
                    this,
                    SettingsEvent::MutateConfig(Box::new(move |cfg| cfg.theme = def_theme)),
                    window,
                    cx,
                );
            },
            control,
            cx,
        ));
    }

    // 2. File List Row Density (24px / 30px / 36px)
    if matches_query(
        query,
        &[
            "文件列表行高密度",
            "File List Row Density",
            "行高 密度 紧凑 标准 舒适 row height density compact standard relaxed 24px 30px 36px",
        ],
    ) {
        let modified = config.row_density != default_cfg.row_density;
        let cur = config.row_density;
        let def_density = default_cfg.row_density;
        let control = h_flex()
            .gap_1()
            .child(
                Button::new("set-density-compact")
                    .tab_stop(false)
                    .xsmall()
                    .when(cur == RowDensity::Compact, |b| b.primary())
                    .when(cur != RowDensity::Compact, |b| b.outline())
                    .label(tr(locale, "紧凑 24px", "Compact 24px"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(|cfg| {
                                cfg.row_density = RowDensity::Compact;
                            })),
                            window,
                            cx,
                        );
                    })),
            )
            .child(
                Button::new("set-density-standard")
                    .tab_stop(false)
                    .xsmall()
                    .when(cur == RowDensity::Standard, |b| b.primary())
                    .when(cur != RowDensity::Standard, |b| b.outline())
                    .label(tr(locale, "标准 30px", "Standard 30px"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(|cfg| {
                                cfg.row_density = RowDensity::Standard;
                            })),
                            window,
                            cx,
                        );
                    })),
            )
            .child(
                Button::new("set-density-relaxed")
                    .tab_stop(false)
                    .xsmall()
                    .when(cur == RowDensity::Relaxed, |b| b.primary())
                    .when(cur != RowDensity::Relaxed, |b| b.outline())
                    .label(tr(locale, "舒适 36px", "Relaxed 36px"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(|cfg| {
                                cfg.row_density = RowDensity::Relaxed;
                            })),
                            window,
                            cx,
                        );
                    })),
            )
            .into_any_element();

        out.push(render_row_card(
            "appearance-density",
            tr(locale, "文件列表行高密度", "File List Row Density").to_string(),
            tr(
                locale,
                "实时调整双面板虚拟文件列表行高，兼顾海量文件高密度浏览与现代宽敞触控感",
                "Adjust dual-pane file list row height live between high-density and spacious layout",
            )
            .to_string(),
            modified,
            locale,
            move |this, window, cx| {
                dispatch(
                    this,
                    SettingsEvent::MutateConfig(Box::new(move |cfg| {
                        cfg.row_density = def_density;
                    })),
                    window,
                    cx,
                );
            },
            control,
            cx,
        ));
    }

    // 3. Size Unit (Binary KiB/MiB / Decimal KB/MB / Exact Bytes)
    if matches_query(
        query,
        &[
            "文件大小单位",
            "File Size Unit",
            "二进制 十进制 精确字节 size unit binary kib mib decimal kb mb exact bytes",
        ],
    ) {
        let modified = config.size_unit != default_cfg.size_unit;
        let cur = config.size_unit;
        let def_unit = default_cfg.size_unit;
        let control = h_flex()
            .gap_1()
            .child(
                Button::new("set-unit-binary")
                    .tab_stop(false)
                    .xsmall()
                    .when(cur == SizeUnit::Binary, |b| b.primary())
                    .when(cur != SizeUnit::Binary, |b| b.outline())
                    .label(tr(locale, "二进制 KiB/MiB", "Binary KiB/MiB"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(|cfg| {
                                cfg.size_unit = SizeUnit::Binary;
                            })),
                            window,
                            cx,
                        );
                    })),
            )
            .child(
                Button::new("set-unit-decimal")
                    .tab_stop(false)
                    .xsmall()
                    .when(cur == SizeUnit::Decimal, |b| b.primary())
                    .when(cur != SizeUnit::Decimal, |b| b.outline())
                    .label(tr(locale, "十进制 KB/MB", "Decimal KB/MB"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(|cfg| {
                                cfg.size_unit = SizeUnit::Decimal;
                            })),
                            window,
                            cx,
                        );
                    })),
            )
            .child(
                Button::new("set-unit-exact")
                    .tab_stop(false)
                    .xsmall()
                    .when(cur == SizeUnit::ExactBytes, |b| b.primary())
                    .when(cur != SizeUnit::ExactBytes, |b| b.outline())
                    .label(tr(locale, "精确字节", "Exact Bytes"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(|cfg| {
                                cfg.size_unit = SizeUnit::ExactBytes;
                            })),
                            window,
                            cx,
                        );
                    })),
            )
            .into_any_element();

        out.push(render_row_card(
            "appearance-size-unit",
            tr(locale, "文件大小单位制式", "File Size Unit Format").to_string(),
            tr(
                locale,
                "选择 1024 进制 (KiB/MiB)、1000 进制 (KB/MB) 或千分位精确字节数展示",
                "Format sizes using base-1024 (KiB/MiB), base-1000 (KB/MB), or comma-grouped bytes",
            )
            .to_string(),
            modified,
            locale,
            move |this, window, cx| {
                dispatch(
                    this,
                    SettingsEvent::MutateConfig(Box::new(move |cfg| cfg.size_unit = def_unit)),
                    window,
                    cx,
                );
            },
            control,
            cx,
        ));
    }

    // 4. Date Format (Relative / ISO)
    if matches_query(
        query,
        &[
            "修改时间显示格式",
            "Date Format",
            "相对时间 ISO 日期 时间戳 date time timestamp relative iso",
        ],
    ) {
        let modified = config.date_format != default_cfg.date_format;
        let cur = config.date_format;
        let def_fmt = default_cfg.date_format;
        let control = h_flex()
            .gap_1()
            .child(
                Button::new("set-date-rel")
                    .tab_stop(false)
                    .xsmall()
                    .when(cur == DateFormat::Relative, |b| b.primary())
                    .when(cur != DateFormat::Relative, |b| b.outline())
                    .label(tr(locale, "相对时间", "Relative"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(|cfg| {
                                cfg.date_format = DateFormat::Relative;
                            })),
                            window,
                            cx,
                        );
                    })),
            )
            .child(
                Button::new("set-date-iso")
                    .tab_stop(false)
                    .xsmall()
                    .when(cur == DateFormat::Iso, |b| b.primary())
                    .when(cur != DateFormat::Iso, |b| b.outline())
                    .label(tr(locale, "ISO 日期", "ISO Date"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(|cfg| {
                                cfg.date_format = DateFormat::Iso;
                            })),
                            window,
                            cx,
                        );
                    })),
            )
            .into_any_element();

        out.push(render_row_card(
            "appearance-date-format",
            tr(locale, "修改时间显示格式", "Modified Timestamp Format").to_string(),
            tr(
                locale,
                "支持易读的“今天 11:20 / 3 天前”相对时间或精确对齐的 YYYY-MM-DD HH:MM 格式",
                "Display friendly relative timestamps (Today / 3d ago) or aligned YYYY-MM-DD HH:MM",
            )
            .to_string(),
            modified,
            locale,
            move |this, window, cx| {
                dispatch(
                    this,
                    SettingsEvent::MutateConfig(Box::new(move |cfg| cfg.date_format = def_fmt)),
                    window,
                    cx,
                );
            },
            control,
            cx,
        ));
    }

    // 5. Chrome Visibility toggles (4 granular items)
    if matches_query(
        query,
        &[
            "显示左侧统一导航栏",
            "Unified Left Sidebar",
            "侧边栏 收藏 磁盘 目录树 sidebar favorites drives tree",
        ],
    ) {
        out.push(render_bool_toggle_card(
            "appearance-sidebar",
            "显示左侧统一导航栏",
            "Show Unified Left Sidebar",
            "在工作区左侧聚合展示收藏目录、磁盘容量条、远程 FTP 站点与可折叠目录树",
            "Display Favorites, Drives with capacity meters, Remote Sites, and Directory Tree",
            config.show_unified_sidebar,
            default_cfg.show_unified_sidebar,
            locale,
            |cfg, v| cfg.show_unified_sidebar = v,
            dispatch,
            cx,
        ));
    }

    if matches_query(
        query,
        &[
            "单标签自动隐藏标签栏",
            "Auto-Hide Single Tab Bar",
            "标签栏 隐藏 单标签 hide single tab bar clean",
        ],
    ) {
        out.push(render_bool_toggle_card(
            "appearance-hide-single-tab",
            "单标签自动隐藏标签栏",
            "Auto-Hide Tab Bar When Single Tab",
            "当面板仅有一个标签页时收起顶部标签行（地址栏保留 + 按钮以便随时新建标签）",
            "Collapse the pane tab strip when only one tab is open (keeps + button in nav bar)",
            config.hide_single_tab,
            default_cfg.hide_single_tab,
            locale,
            |cfg, v| cfg.hide_single_tab = v,
            dispatch,
            cx,
        ));
    }

    if matches_query(
        query,
        &[
            "显示底部功能键提示条",
            "Show Bottom Function Key Bar",
            "底部 功能键 F2 F3 F4 F5 F6 F7 F8 fn key deck bottom bar",
        ],
    ) {
        out.push(render_bool_toggle_card(
            "appearance-fn-bar",
            "显示底部功能键提示条",
            "Show Bottom Function Key Bar",
            "在窗口底栏展示 F2–F8 经典快捷操作按钮组；关闭后底栏仅呈现精简状态摘要",
            "Show clickable F2–F8 function key deck in bottom bar; hide for minimal footer",
            config.show_fn_key_bar,
            default_cfg.show_fn_key_bar,
            locale,
            |cfg, v| cfg.show_fn_key_bar = v,
            dispatch,
            cx,
        ));
    }

    if matches_query(
        query,
        &[
            "常驻显示底部命令行栏",
            "Always Show Bottom Command Bar",
            "命令行 终端栏 Ctrl+` command bar shell cmdline",
        ],
    ) {
        out.push(render_bool_toggle_card(
            "appearance-cmd-bar",
            "常驻显示底部命令行栏",
            "Always Show Bottom Command Bar",
            "关闭时默认隐藏底部命令行栏，需要时可随时按 Ctrl+` 按需唤出并在 Esc 后自动收起",
            "Keep shell command bar pinned; when off, summon on demand via Ctrl+`",
            config.show_command_bar,
            default_cfg.show_command_bar,
            locale,
            |cfg, v| cfg.show_command_bar = v,
            dispatch,
            cx,
        ));
    }

    out
}

fn build_panels_cards(
    config: &SlufyConfig,
    default_cfg: &SlufyConfig,
    query: &str,
    locale: Locale,
    dispatch: SettingsDispatchFn,
    cx: &mut Context<SlufyWorkspace>,
) -> Vec<AnyElement> {
    let mut out = Vec::new();

    if matches_query(
        query,
        &[
            "目录始终排在文件之前",
            "Keep Directories Before Files",
            "文件夹置顶 排序 dirs folders first sort",
        ],
    ) {
        out.push(render_bool_toggle_card(
            "panels-dirs-first",
            "目录始终排在文件之前",
            "Keep Directories Before Files",
            "无论按名称、大小或修改时间排序，子目录始终分组置顶于普通文件上方",
            "Group subdirectories above regular files regardless of active sort column",
            config.dirs_first,
            default_cfg.dirs_first,
            locale,
            |cfg, v| cfg.dirs_first = v,
            dispatch,
            cx,
        ));
    }

    if matches_query(
        query,
        &[
            "自然数字排序",
            "Natural Numeric Sorting",
            "自然排序 数字 编号 natural numeric sort file2 file10",
        ],
    ) {
        out.push(render_bool_toggle_card(
            "panels-natural-sort",
            "自然数字排序",
            "Natural Numeric Sorting",
            "按人类直觉将 file2.txt 排在 file10.txt 之前，而非纯字典序比较",
            "Order numbered filenames intuitively (file2.txt before file10.txt)",
            config.natural_sort,
            default_cfg.natural_sort,
            locale,
            |cfg, v| cfg.natural_sort = v,
            dispatch,
            cx,
        ));
    }

    if matches_query(
        query,
        &[
            "默认显示隐藏与系统文件",
            "Show Hidden & System Files",
            "隐藏文件 点文件 系统文件 hidden dotfiles system files",
        ],
    ) {
        out.push(render_bool_toggle_card(
            "panels-show-hidden",
            "默认显示隐藏与系统文件",
            "Show Hidden & System Files by Default",
            "新建标签页时默认展示以 . 开头的文件及系统隐藏属性条目",
            "Display dotfiles and OS hidden/system entries in newly opened tabs",
            config.show_hidden_default,
            default_cfg.show_hidden_default,
            locale,
            |cfg, v| cfg.show_hidden_default = v,
            dispatch,
            cx,
        ));
    }

    // Open Mode (Double-click / Single-click)
    if matches_query(
        query,
        &[
            "打开方式 双击 单击",
            "Open Mode Double-Click Single-Click",
            "激活 鼠标 点击 single double click open activate",
        ],
    ) {
        let modified = config.single_click_open != default_cfg.single_click_open;
        let single = config.single_click_open;
        let def_single = default_cfg.single_click_open;
        let control = h_flex()
            .gap_1()
            .child(
                Button::new("set-open-double")
                    .tab_stop(false)
                    .xsmall()
                    .when(!single, |b| b.primary())
                    .when(single, |b| b.outline())
                    .label(tr(locale, "双击打开", "Double-Click"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(|cfg| {
                                cfg.single_click_open = false;
                            })),
                            window,
                            cx,
                        );
                    })),
            )
            .child(
                Button::new("set-open-single")
                    .tab_stop(false)
                    .xsmall()
                    .when(single, |b| b.primary())
                    .when(!single, |b| b.outline())
                    .label(tr(locale, "单击打开", "Single-Click"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(|cfg| {
                                cfg.single_click_open = true;
                            })),
                            window,
                            cx,
                        );
                    })),
            )
            .into_any_element();

        out.push(render_row_card(
            "panels-click-mode",
            tr(locale, "文件与目录鼠标打开方式", "Mouse Open Activation").to_string(),
            tr(
                locale,
                "选择传统的“单击选中、双击打开”或现代快速浏览的“单击直接进入目录 / 打开文件”",
                "Choose classic double-click activation or instant single-click navigation",
            )
            .to_string(),
            modified,
            locale,
            move |this, window, cx| {
                dispatch(
                    this,
                    SettingsEvent::MutateConfig(Box::new(move |cfg| {
                        cfg.single_click_open = def_single;
                    })),
                    window,
                    cx,
                );
            },
            control,
            cx,
        ));
    }

    // Quick Filter Match Mode (Fuzzy / Substring / Wildcard)
    if matches_query(
        query,
        &[
            "快速过滤模式",
            "Quick Filter Match Mode",
            "模糊 子串 通配符 filter fuzzy substring wildcardCtrl+S /",
        ],
    ) {
        let modified = config.filter_match_mode != default_cfg.filter_match_mode;
        let cur = config.filter_match_mode;
        let def_mode = default_cfg.filter_match_mode;
        let control = h_flex()
            .gap_1()
            .child(
                Button::new("set-filter-fuzzy")
                    .tab_stop(false)
                    .xsmall()
                    .when(cur == FilterMatchMode::Fuzzy, |b| b.primary())
                    .when(cur != FilterMatchMode::Fuzzy, |b| b.outline())
                    .label(tr(locale, "模糊", "Fuzzy"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(|cfg| {
                                cfg.filter_match_mode = FilterMatchMode::Fuzzy;
                            })),
                            window,
                            cx,
                        );
                    })),
            )
            .child(
                Button::new("set-filter-sub")
                    .tab_stop(false)
                    .xsmall()
                    .when(cur == FilterMatchMode::Substring, |b| b.primary())
                    .when(cur != FilterMatchMode::Substring, |b| b.outline())
                    .label(tr(locale, "子串", "Substring"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(|cfg| {
                                cfg.filter_match_mode = FilterMatchMode::Substring;
                            })),
                            window,
                            cx,
                        );
                    })),
            )
            .child(
                Button::new("set-filter-wild")
                    .tab_stop(false)
                    .xsmall()
                    .when(cur == FilterMatchMode::Wildcard, |b| b.primary())
                    .when(cur != FilterMatchMode::Wildcard, |b| b.outline())
                    .label(tr(locale, "通配符", "Wildcard"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(|cfg| {
                                cfg.filter_match_mode = FilterMatchMode::Wildcard;
                            })),
                            window,
                            cx,
                        );
                    })),
            )
            .into_any_element();

        out.push(render_row_card(
            "panels-filter-mode",
            tr(locale, "面板快速过滤匹配算法", "Quick Filter Match Mode").to_string(),
            tr(
                locale,
                "面板内按 / 实时过滤时，使用 Nucleo 智能模糊跳字、精确连续子串或 *.rs 通配符",
                "Filter panel rows with Nucleo fuzzy matching, exact substring, or */? wildcards",
            )
            .to_string(),
            modified,
            locale,
            move |this, window, cx| {
                dispatch(
                    this,
                    SettingsEvent::MutateConfig(Box::new(move |cfg| {
                        cfg.filter_match_mode = def_mode;
                    })),
                    window,
                    cx,
                );
            },
            control,
            cx,
        ));
    }

    if matches_query(
        query,
        &[
            "锁定标签页自动回根",
            "Locked Tab Auto-Return to Root",
            "锁定 标签 根目录 locked tab root return",
        ],
    ) {
        out.push(render_bool_toggle_card(
            "panels-locked-return-root",
            "锁定标签页切换时自动回根",
            "Auto-Return Locked Tabs to Locked Root",
            "当离开并重新切回已锁定的目录标签页时，自动归位到锁定时的初始根目录",
            "Automatically reset locked tabs back to their pinned root directory when reactivated",
            config.locked_tab_auto_return_root,
            default_cfg.locked_tab_auto_return_root,
            locale,
            |cfg, v| cfg.locked_tab_auto_return_root = v,
            dispatch,
            cx,
        ));
    }

    out
}

#[allow(clippy::too_many_arguments)]
fn build_file_ops_cards(
    state: &SettingsModalState,
    config: &SlufyConfig,
    default_cfg: &SlufyConfig,
    query: &str,
    locale: Locale,
    dispatch: SettingsDispatchFn,
    cx: &mut Context<SlufyWorkspace>,
) -> Vec<AnyElement> {
    let theme = cx.theme().colors;
    let mono = cx.theme().mono_font_family.clone();
    let mut out = Vec::new();

    if matches_query(
        query,
        &[
            "复制 / 移动前弹出确认对话框",
            "Confirm Before Copy or Move",
            "确认 弹窗 复制 移动 F5 F6 confirm copy move dialog",
        ],
    ) {
        out.push(render_bool_toggle_card(
            "fileops-confirm-copy-move",
            "复制 / 移动前弹出确认对话框",
            "Confirm Before Copy or Move",
            "关闭后按 F5 / F6 或拖拽文件将直接按默认冲突策略启动后台非阻塞传输",
            "Show confirmation before F5/F6 transfers; when off, starts background transfer immediately",
            config.confirm_copy_move,
            default_cfg.confirm_copy_move,
            locale,
            |cfg, v| cfg.confirm_copy_move = v,
            dispatch,
            cx,
        ));
    }

    if matches_query(
        query,
        &[
            "移入回收站前弹出确认对话框",
            "Confirm Before Moving to Trash",
            "确认 删除 回收站 废纸篓 F8 Del confirm trash recycle bin delete",
        ],
    ) {
        out.push(render_bool_toggle_card(
            "fileops-confirm-trash",
            "移入回收站前弹出确认对话框",
            "Confirm Before Moving to Trash",
            "按 F8 / Del 将文件移入系统回收站（废纸篓）前进行二次安全确认",
            "Prompt for confirmation before moving selected items to system Recycle Bin / Trash",
            config.confirm_trash_delete,
            default_cfg.confirm_trash_delete,
            locale,
            |cfg, v| cfg.confirm_trash_delete = v,
            dispatch,
            cx,
        ));
    }

    // Default Conflict Policy (Ask / Skip / OverwriteOlder / AutoRename)
    if matches_query(
        query,
        &[
            "默认同名冲突处理策略",
            "Default Conflict Policy",
            "冲突 同名 询问 跳过 覆盖较旧 自动重命名 conflict ask skip overwrite older autorename",
        ],
    ) {
        let modified = config.default_conflict_policy != default_cfg.default_conflict_policy;
        let cur = config.default_conflict_policy;
        let def_pol = default_cfg.default_conflict_policy;
        let control = h_flex()
            .gap_1()
            .child(
                Button::new("set-conflict-ask")
                    .tab_stop(false)
                    .xsmall()
                    .when(cur == DefaultConflictPolicy::Ask, |b| b.primary())
                    .when(cur != DefaultConflictPolicy::Ask, |b| b.outline())
                    .label(tr(locale, "询问", "Ask"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(|cfg| {
                                cfg.default_conflict_policy = DefaultConflictPolicy::Ask;
                            })),
                            window,
                            cx,
                        );
                    })),
            )
            .child(
                Button::new("set-conflict-skip")
                    .tab_stop(false)
                    .xsmall()
                    .when(cur == DefaultConflictPolicy::Skip, |b| b.primary())
                    .when(cur != DefaultConflictPolicy::Skip, |b| b.outline())
                    .label(tr(locale, "跳过", "Skip"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(|cfg| {
                                cfg.default_conflict_policy = DefaultConflictPolicy::Skip;
                            })),
                            window,
                            cx,
                        );
                    })),
            )
            .child(
                Button::new("set-conflict-older")
                    .tab_stop(false)
                    .xsmall()
                    .when(cur == DefaultConflictPolicy::OverwriteOlder, |b| {
                        b.primary()
                    })
                    .when(cur != DefaultConflictPolicy::OverwriteOlder, |b| {
                        b.outline()
                    })
                    .label(tr(locale, "覆盖较旧", "Overwrite Older"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(|cfg| {
                                cfg.default_conflict_policy = DefaultConflictPolicy::OverwriteOlder;
                            })),
                            window,
                            cx,
                        );
                    })),
            )
            .child(
                Button::new("set-conflict-rename")
                    .tab_stop(false)
                    .xsmall()
                    .when(cur == DefaultConflictPolicy::AutoRename, |b| b.primary())
                    .when(cur != DefaultConflictPolicy::AutoRename, |b| b.outline())
                    .label(tr(locale, "自动重命名", "Auto-Rename"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(|cfg| {
                                cfg.default_conflict_policy = DefaultConflictPolicy::AutoRename;
                            })),
                            window,
                            cx,
                        );
                    })),
            )
            .into_any_element();

        out.push(render_row_card(
            "fileops-conflict-policy",
            tr(
                locale,
                "默认同名冲突处理策略",
                "Default Name Conflict Policy",
            )
            .to_string(),
            tr(
                locale,
                "目标目录存在同名文件时的预设处理方式，静默复制与后台队列会自动采用此策略",
                "Default action when destination already contains a file with the same name",
            )
            .to_string(),
            modified,
            locale,
            move |this, window, cx| {
                dispatch(
                    this,
                    SettingsEvent::MutateConfig(Box::new(move |cfg| {
                        cfg.default_conflict_policy = def_pol;
                    })),
                    window,
                    cx,
                );
            },
            control,
            cx,
        ));
    }

    if matches_query(
        query,
        &[
            "复制后自动校验哈希",
            "Verify Hash After Copy",
            "校验 完整性 BLAKE3 checksum verify hash copy",
        ],
    ) {
        out.push(render_bool_toggle_card(
            "fileops-verify-hash",
            "复制后自动校验 BLAKE3 哈希",
            "Verify BLAKE3 Hash After Copy",
            "文件复制写入完成后自动计算源与目标 BLAKE3 摘要，确保跨盘传输零比特损坏",
            "Verify source and destination BLAKE3 digests after copying for bit-exact integrity",
            config.verify_hash_after_copy,
            default_cfg.verify_hash_after_copy,
            locale,
            |cfg, v| cfg.verify_hash_after_copy = v,
            dispatch,
            cx,
        ));
    }

    // Visual Tag-Chip Global Ignore List
    if matches_query(
        query,
        &[
            "全局忽略列表",
            "Global Ignore List",
            "忽略 排除 目录 同步 搜索 ignore patterns .git target node_modules dist __pycache__",
        ],
    ) {
        let modified = config.ignore_patterns != default_cfg.ignore_patterns;
        let def_patterns = default_cfg.ignore_patterns.clone();

        let chips = h_flex()
            .w_full()
            .flex_wrap()
            .gap_1p5()
            .when(config.ignore_patterns.is_empty(), |d| {
                d.child(div().text_xs().text_color(theme.muted_foreground).child(tr(
                    locale,
                    "暂无忽略规则",
                    "No ignore patterns configured",
                )))
            })
            .children(config.ignore_patterns.iter().enumerate().map(|(ix, pat)| {
                let pat_for_rm = pat.clone();
                let mono_chip = mono.clone();
                h_flex()
                    .id(("ignore-chip", ix))
                    .pl_2p5()
                    .pr_1()
                    .py_0p5()
                    .gap_1()
                    .items_center()
                    .rounded(px(12.0))
                    .bg(theme.secondary)
                    .border_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .text_xs()
                            .font_family(mono_chip)
                            .text_color(theme.foreground)
                            .child(pat.clone()),
                    )
                    .child(
                        div()
                            .id(("ignore-chip-rm", ix))
                            .size(px(16.0))
                            .rounded(px(8.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.danger.alpha(0.18)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, window, cx| {
                                    dispatch(
                                        this,
                                        SettingsEvent::RemoveIgnorePattern(pat_for_rm.clone()),
                                        window,
                                        cx,
                                    );
                                }),
                            )
                            .child(
                                Icon::new(LucideIcon::X)
                                    .xsmall()
                                    .text_color(theme.muted_foreground),
                            ),
                    )
            }));

        let input_row = h_flex()
            .w_full()
            .gap_2()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(&state.ignore_tag_input).small()),
            )
            .child(
                Button::new("set-ignore-add-btn")
                    .tab_stop(false)
                    .xsmall()
                    .primary()
                    .icon(LucideIcon::Plus)
                    .label(tr(locale, "+ 添加", "+ Add"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(this, SettingsEvent::AddIgnoreFromInput, window, cx);
                    })),
            );

        let presets_row = h_flex()
            .w_full()
            .flex_wrap()
            .gap_1p5()
            .items_center()
            .child(div().text_xs().text_color(theme.muted_foreground).child(tr(
                locale,
                "快速预设：",
                "Quick Presets:",
            )))
            .children(
                [".git", "target", "node_modules", "dist", "__pycache__"]
                    .into_iter()
                    .enumerate()
                    .map(|(ix, preset)| {
                        let exists = config.ignore_patterns.iter().any(|p| p == preset);
                        Button::new(("set-ignore-preset", ix))
                            .tab_stop(false)
                            .xsmall()
                            .when(exists, |b| b.ghost())
                            .when(!exists, |b| b.outline())
                            .label(if exists {
                                format!("✓ {preset}")
                            } else {
                                format!("+ {preset}")
                            })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                dispatch(this, SettingsEvent::AddIgnorePreset(preset), window, cx);
                            }))
                    }),
            );

        let body = v_flex()
            .w_full()
            .gap_2()
            .child(chips)
            .child(input_row)
            .child(presets_row)
            .into_any_element();

        out.push(render_block_card(
            "fileops-ignore-list",
            tr(
                locale,
                "全局目录与文件忽略标签（搜索与目录同步生效）",
                "Global Ignore Patterns (Search & Folder Sync)",
            )
            .to_string(),
            tr(
                locale,
                "点击标签右侧 × 可立即移除规则，支持精确目录名或通配符模式",
                "Click × on any tag chip to remove it; applies to full-text search and folder sync",
            )
            .to_string(),
            modified,
            locale,
            move |this, window, cx| {
                let restored = def_patterns.clone();
                dispatch(
                    this,
                    SettingsEvent::MutateConfig(Box::new(move |cfg| {
                        cfg.ignore_patterns = restored;
                    })),
                    window,
                    cx,
                );
            },
            None,
            body,
            cx,
        ));
    }

    out
}

#[allow(clippy::too_many_arguments)]
fn build_viewer_tools_cards(
    state: &SettingsModalState,
    config: &SlufyConfig,
    default_cfg: &SlufyConfig,
    query: &str,
    locale: Locale,
    dispatch: SettingsDispatchFn,
    cx: &mut Context<SlufyWorkspace>,
) -> Vec<AnyElement> {
    let theme = cx.theme().colors;
    let mono = cx.theme().mono_font_family.clone();
    let mut out = Vec::new();

    // 1. Viewer Word Wrap
    if matches_query(
        query,
        &[
            "查看器默认自动换行",
            "Viewer Default Word Wrap",
            "Lister F3 Ctrl+Q 预览 自动换行 viewer word wrap",
        ],
    ) {
        out.push(render_bool_toggle_card(
            "viewer-word-wrap",
            "查看器默认自动换行",
            "Viewer Default Word Wrap",
            "在快速预览 (Ctrl+Q) 与全屏 Lister (F3) 文本模式下默认折行显示超长行",
            "Wrap long lines by default in Quick View (Ctrl+Q) and fullscreen Lister (F3)",
            config.viewer_word_wrap,
            default_cfg.viewer_word_wrap,
            locale,
            |cfg, v| cfg.viewer_word_wrap = v,
            dispatch,
            cx,
        ));
    }

    // 2. Max Auto-Preview MB
    if matches_query(
        query,
        &[
            "最大自动预览体积",
            "Max Auto-Preview Size MB",
            "预览 大小 限制 MB viewer max preview size",
        ],
    ) {
        let modified = config.viewer_max_preview_mb != default_cfg.viewer_max_preview_mb;
        let def_mb = default_cfg.viewer_max_preview_mb;
        let mb_inp = state.viewer_max_mb_input.clone();
        let pending = state.viewer_max_mb_input.read(cx).value().trim()
            != config.viewer_max_preview_mb.to_string();

        let control = h_flex()
            .gap_1p5()
            .items_center()
            .child(
                div()
                    .w(px(84.0))
                    .child(Input::new(&state.viewer_max_mb_input).small()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child("MB"),
            )
            .child(
                Button::new("set-apply-max-mb")
                    .tab_stop(false)
                    .xsmall()
                    .when(pending, |b| b.primary())
                    .when(!pending, |b| b.outline())
                    .label(tr(locale, "应用", "Apply"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(this, SettingsEvent::SyncTextInputs, window, cx);
                    })),
            )
            .into_any_element();

        out.push(render_row_card(
            "viewer-max-mb",
            tr(
                locale,
                "最大自动预览体积 (MB)",
                "Max Auto-Preview Size (MB)",
            )
            .to_string(),
            tr(
                locale,
                "快速预览面板自动载入的最大文件体积上限，超大文件按需使用内存映射打开",
                "Maximum file size automatically loaded in Quick View pane before manual mmap load",
            )
            .to_string(),
            modified,
            locale,
            move |this, window, cx| {
                mb_inp.update(cx, |inp, cx| inp.set_value(def_mb.to_string(), window, cx));
                dispatch(
                    this,
                    SettingsEvent::MutateConfig(Box::new(move |cfg| {
                        cfg.viewer_max_preview_mb = def_mb;
                    })),
                    window,
                    cx,
                );
            },
            control,
            cx,
        ));
    }

    // 3. Viewer Encoding Fallback
    if matches_query(
        query,
        &[
            "编码回退",
            "Viewer Encoding Fallback",
            "字符集 GBK UTF-8 Shift_JIS Windows-1252 encoding charset",
        ],
    ) {
        let modified = config.viewer_encoding_fallback != default_cfg.viewer_encoding_fallback;
        let def_enc = default_cfg.viewer_encoding_fallback.clone();
        let enc_inp = state.viewer_encoding_input.clone();
        let pending =
            state.viewer_encoding_input.read(cx).value().trim() != config.viewer_encoding_fallback;

        let body = v_flex()
            .w_full()
            .gap_2()
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .w(px(180.0))
                            .child(Input::new(&state.viewer_encoding_input).small()),
                    )
                    .child(
                        Button::new("set-apply-encoding")
                            .tab_stop(false)
                            .xsmall()
                            .when(pending, |b| b.primary())
                            .when(!pending, |b| b.outline())
                            .label(tr(locale, "应用", "Apply"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                dispatch(this, SettingsEvent::SyncTextInputs, window, cx);
                            })),
                    )
                    .children(
                        ["GBK", "Shift_JIS", "Windows-1252", "Big5"]
                            .into_iter()
                            .enumerate()
                            .map(|(ix, enc)| {
                                let is_cur =
                                    config.viewer_encoding_fallback.eq_ignore_ascii_case(enc);
                                let enc_input_clone = state.viewer_encoding_input.clone();
                                Button::new(("set-enc-preset", ix))
                                    .tab_stop(false)
                                    .xsmall()
                                    .when(is_cur, |b| b.primary())
                                    .when(!is_cur, |b| b.outline())
                                    .label(enc)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        enc_input_clone.update(cx, |inp, cx| {
                                            inp.set_value(enc.to_string(), window, cx);
                                        });
                                        dispatch(
                                            this,
                                            SettingsEvent::MutateConfig(Box::new(move |cfg| {
                                                cfg.viewer_encoding_fallback = enc.to_string();
                                            })),
                                            window,
                                            cx,
                                        );
                                    }))
                            }),
                    ),
            )
            .into_any_element();

        out.push(render_block_card(
            "viewer-encoding",
            tr(
                locale,
                "非 UTF-8 文本编码回退",
                "Non-UTF-8 Fallback Encoding",
            )
            .to_string(),
            tr(
                locale,
                "当查看器检测到文件并非有效 UTF-8 时自动采用的备选解码字符集",
                "Fallback character encoding used by Lister when a text file is not valid UTF-8",
            )
            .to_string(),
            modified,
            locale,
            move |this, window, cx| {
                let restored = def_enc.clone();
                enc_inp.update(cx, |inp, cx| inp.set_value(restored.clone(), window, cx));
                dispatch(
                    this,
                    SettingsEvent::MutateConfig(Box::new(move |cfg| {
                        cfg.viewer_encoding_fallback = restored;
                    })),
                    window,
                    cx,
                );
            },
            None,
            body,
            cx,
        ));
    }

    // 4. External Editor Command + Presets
    if matches_query(
        query,
        &[
            "外部编辑器命令",
            "External Editor Command",
            "编辑器 F4 code vscode zed notepad TextEdit editor",
        ],
    ) {
        let modified = config.editor_command != default_cfg.editor_command;
        let ed_inp = state.editor_input.clone();
        let cur_ed = config.editor_command.as_deref().unwrap_or("");
        let pending = state.editor_input.read(cx).value().trim() != cur_ed;
        let edit_key = command_shortcut(CommandId::EDIT_FILE).unwrap_or("F4");

        #[cfg(target_os = "macos")]
        let native_editor = "open -a TextEdit";
        #[cfg(not(target_os = "macos"))]
        let native_editor = "notepad.exe";

        let body = v_flex()
            .w_full()
            .gap_2()
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&state.editor_input).small()),
                    )
                    .child(
                        Button::new("set-apply-editor")
                            .tab_stop(false)
                            .xsmall()
                            .when(pending, |b| b.primary())
                            .when(!pending, |b| b.outline())
                            .label(tr(locale, "应用", "Apply"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                dispatch(this, SettingsEvent::SyncTextInputs, window, cx);
                            })),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .gap_1p5()
                    .items_center()
                    .child(div().text_xs().text_color(theme.muted_foreground).child(tr(
                        locale,
                        "快速预设：",
                        "Presets:",
                    )))
                    .children(
                        [
                            (tr(locale, "系统默认", "System Default"), ""),
                            ("code --wait", "code --wait"),
                            ("zed", "zed"),
                            (native_editor, native_editor),
                        ]
                        .into_iter()
                        .enumerate()
                        .map(|(ix, (label, preset))| {
                            let active = cur_ed == preset;
                            Button::new(("set-ed-preset", ix))
                                .tab_stop(false)
                                .xsmall()
                                .when(active, |b| b.primary())
                                .when(!active, |b| b.outline())
                                .label(label)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    dispatch(
                                        this,
                                        SettingsEvent::ApplyEditorPreset(preset),
                                        window,
                                        cx,
                                    );
                                }))
                        }),
                    ),
            )
            .into_any_element();

        out.push(render_block_card(
            "tools-editor",
            match locale {
                Locale::ZhCn => format!("外部编辑器命令 ({edit_key})"),
                Locale::EnUs => format!("External Editor Command ({edit_key})"),
            },
            tr(
                locale,
                "留空时调用系统默认文本编辑器；支持 %P%N 宏传入当前光标文件完整路径",
                "Leave empty for OS default text editor; supports %P%N macro expansion",
            )
            .to_string(),
            modified,
            locale,
            move |this, window, cx| {
                ed_inp.update(cx, |inp, cx| inp.set_value(String::new(), window, cx));
                dispatch(this, SettingsEvent::ApplyEditorPreset(""), window, cx);
            },
            None,
            body,
            cx,
        ));
    }

    // 5. External Terminal Command + Presets
    if matches_query(
        query,
        &[
            "外部终端命令",
            "External Terminal Command",
            "终端 命令行 shell wt.exe pwsh powershell ghostty terminal %P",
        ],
    ) {
        let modified = config.terminal_command != default_cfg.terminal_command;
        let term_inp = state.terminal_input.clone();
        let cur_term = config.terminal_command.as_deref().unwrap_or("");
        let pending = state.terminal_input.read(cx).value().trim() != cur_term;

        let body = v_flex()
            .w_full()
            .gap_2()
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&state.terminal_input).small()),
                    )
                    .child(
                        Button::new("set-apply-terminal")
                            .tab_stop(false)
                            .xsmall()
                            .when(pending, |b| b.primary())
                            .when(!pending, |b| b.outline())
                            .label(tr(locale, "应用", "Apply"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                dispatch(this, SettingsEvent::SyncTextInputs, window, cx);
                            })),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .gap_1p5()
                    .items_center()
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(tr(locale, "快速预设：", "Presets:")),
                    )
                    .children(
                        [
                            (tr(locale, "系统默认", "System Default"), ""),
                            ("wt.exe -d %P", "wt.exe -d %P"),
                            (
                                "pwsh -NoExit -WorkingDirectory %P",
                                "pwsh -NoExit -WorkingDirectory %P",
                            ),
                            ("ghostty", "ghostty"),
                        ]
                        .into_iter()
                        .enumerate()
                        .map(|(ix, (label, preset))| {
                            let active = cur_term == preset;
                            Button::new(("set-term-preset", ix))
                                .tab_stop(false)
                                .xsmall()
                                .when(active, |b| b.primary())
                                .when(!active, |b| b.outline())
                                .label(label)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    dispatch(
                                        this,
                                        SettingsEvent::ApplyTerminalPreset(preset),
                                        window,
                                        cx,
                                    );
                                }))
                        }),
                    ),
            )
            .child(
                div()
                    .px_2p5()
                    .py_1p5()
                    .rounded(px(6.0))
                    .bg(theme.secondary)
                    .text_xs()
                    .text_color(theme.secondary_foreground)
                    .child(tr(
                        locale,
                        "支持命令行宏：%P 当前目录、%N 光标文件名、%T 目标面板目录、%S 选中文件列表",
                        "Supported macros: %P active dir, %N focused filename, %T target dir, %S selected items",
                    )),
            )
            .into_any_element();

        out.push(render_block_card(
            "tools-terminal",
            tr(locale, "外部终端命令", "External Terminal Command").to_string(),
            tr(
                locale,
                "在当前活动目录启动外部终端模拟器时使用的自定义命令（留空使用系统原生终端）",
                "Custom terminal command launched at active pane directory (empty = OS terminal)",
            )
            .to_string(),
            modified,
            locale,
            move |this, window, cx| {
                term_inp.update(cx, |inp, cx| inp.set_value(String::new(), window, cx));
                dispatch(this, SettingsEvent::ApplyTerminalPreset(""), window, cx);
            },
            None,
            body,
            cx,
        ));
    }

    // 6. External Diff Command
    if matches_query(
        query,
        &[
            "外部差异比较工具命令",
            "External Diff Command",
            "差异 对比 比较 Beyond Compare WinMerge VS Code diff compare",
        ],
    ) {
        let modified = config.diff_command != default_cfg.diff_command;
        let diff_inp = state.diff_input.clone();
        let cur_diff = config.diff_command.as_deref().unwrap_or("");
        let pending = state.diff_input.read(cx).value().trim() != cur_diff;

        let body = h_flex()
            .w_full()
            .gap_2()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(&state.diff_input).small()),
            )
            .child(
                Button::new("set-apply-diff")
                    .tab_stop(false)
                    .xsmall()
                    .when(pending, |b| b.primary())
                    .when(!pending, |b| b.outline())
                    .label(tr(locale, "应用", "Apply"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(this, SettingsEvent::SyncTextInputs, window, cx);
                    })),
            )
            .into_any_element();

        out.push(render_block_card(
            "tools-diff",
            tr(locale, "外部差异比较工具命令", "External Diff Tool Command").to_string(),
            tr(
                locale,
                "配置后执行“按内容比较文件”将优先调用外部工具，留空则使用内置双栏差异对比视图",
                "Launch external diff tool when comparing files; leave blank for built-in diff viewer",
            )
            .to_string(),
            modified,
            locale,
            move |this, window, cx| {
                diff_inp.update(cx, |inp, cx| inp.set_value(String::new(), window, cx));
                dispatch(
                    this,
                    SettingsEvent::MutateConfig(Box::new(|cfg| cfg.diff_command = None)),
                    window,
                    cx,
                );
            },
            None,
            body,
            cx,
        ));
    }

    // 7. File Extension Associations
    if matches_query(
        query,
        &[
            "文件扩展名打开关联",
            "File Extension Associations",
            "扩展名 后缀 打开程序 关联 file associations ext open with",
        ],
    ) {
        let modified = config.file_associations != default_cfg.file_associations;

        let list =
            v_flex()
                .w_full()
                .gap_1p5()
                .when(config.file_associations.is_empty(), |d| {
                    d.child(div().text_xs().text_color(theme.muted_foreground).child(tr(
                    locale,
                    "暂未配置自定义扩展名关联（默认按操作系统文件关联打开）",
                    "No custom extension overrides configured (uses OS default file associations)",
                )))
                })
                .children(config.file_associations.iter().enumerate().map(
                    |(ix, (ext, cmd_str))| {
                        let ext_for_rm = ext.clone();
                        let mono_ext = mono.clone();
                        let mono_cmd = mono.clone();
                        h_flex()
                            .id(("assoc-row", ix))
                            .w_full()
                            .px_2p5()
                            .py_1p5()
                            .gap_2()
                            .items_center()
                            .justify_between()
                            .rounded(px(6.0))
                            .bg(theme.secondary)
                            .border_1()
                            .border_color(theme.border)
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_2()
                                    .items_center()
                                    .child(
                                        div()
                                            .flex_none()
                                            .px_2()
                                            .py_0p5()
                                            .rounded(px(4.0))
                                            .bg(theme.blue.alpha(0.14))
                                            .text_xs()
                                            .font_family(mono_ext)
                                            .text_color(theme.blue)
                                            .child(format!(".{}", SlufyConfig::normalize_ext(ext))),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_xs()
                                            .font_family(mono_cmd)
                                            .text_color(theme.foreground)
                                            .child(cmd_str.clone()),
                                    ),
                            )
                            .child(
                                Button::new(("assoc-rm", ix))
                                    .tab_stop(false)
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIcon::X)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        dispatch(
                                            this,
                                            SettingsEvent::RemoveFileAssoc(ext_for_rm.clone()),
                                            window,
                                            cx,
                                        );
                                    })),
                            )
                    },
                ));

        let add_row = h_flex()
            .w_full()
            .gap_2()
            .items_center()
            .child(
                div()
                    .w(px(120.0))
                    .flex_none()
                    .child(Input::new(&state.assoc_ext_input).small()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(&state.assoc_cmd_input).small()),
            )
            .child(
                Button::new("set-assoc-add-btn")
                    .tab_stop(false)
                    .xsmall()
                    .primary()
                    .icon(LucideIcon::Plus)
                    .label(tr(locale, "+ 添加关联", "+ Add Assoc"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(this, SettingsEvent::AddFileAssocFromInputs, window, cx);
                    })),
            );

        let body = v_flex()
            .w_full()
            .gap_2()
            .child(list)
            .child(add_row)
            .into_any_element();

        out.push(render_block_card(
            "tools-file-assoc",
            tr(locale, "文件扩展名打开关联", "File Extension Associations").to_string(),
            tr(
                locale,
                "为指定后缀绑定专属外部打开命令（优先级高于系统默认打开程序）",
                "Override OS default app for specific file extensions when activated in file panes",
            )
            .to_string(),
            modified,
            locale,
            move |this, window, cx| {
                dispatch(
                    this,
                    SettingsEvent::MutateConfig(Box::new(|cfg| cfg.file_associations.clear())),
                    window,
                    cx,
                );
            },
            None,
            body,
            cx,
        ));
    }

    out
}

#[allow(clippy::too_many_arguments)]
fn build_network_archive_cards(
    state: &SettingsModalState,
    config: &SlufyConfig,
    default_cfg: &SlufyConfig,
    query: &str,
    locale: Locale,
    dispatch: SettingsDispatchFn,
    cx: &mut Context<SlufyWorkspace>,
) -> Vec<AnyElement> {
    let theme = cx.theme().colors;
    let mut out = Vec::new();

    // 1. FTP Passive Mode (PASV)
    if matches_query(
        query,
        &[
            "FTP 默认被动模式 (PASV)",
            "FTP Passive Mode PASV",
            "网络 远程 防火墙 ftp ftps passive pasv",
        ],
    ) {
        out.push(render_bool_toggle_card(
            "net-ftp-pasv",
            "FTP 默认被动模式 (PASV)",
            "FTP Passive Mode (PASV) by Default",
            "新建 FTP / FTPS 远程连接时默认使用被动数据通道，兼容绝大多数 NAT 与防火墙环境",
            "Use PASV data connections by default for reliable traversal across NAT and firewalls",
            config.ftp_passive_default,
            default_cfg.ftp_passive_default,
            locale,
            |cfg, v| cfg.ftp_passive_default = v,
            dispatch,
            cx,
        ));
    }

    // 2. FTP Timeout (secs)
    if matches_query(
        query,
        &[
            "FTP 连接超时",
            "FTP Connection Timeout",
            "超时 秒 网络 ftp timeout seconds",
        ],
    ) {
        let modified = config.ftp_timeout_secs != default_cfg.ftp_timeout_secs;
        let def_secs = default_cfg.ftp_timeout_secs;
        let timeout_inp = state.ftp_timeout_input.clone();
        let pending =
            state.ftp_timeout_input.read(cx).value().trim() != config.ftp_timeout_secs.to_string();

        let control = h_flex()
            .gap_1p5()
            .items_center()
            .child(
                div()
                    .w(px(84.0))
                    .child(Input::new(&state.ftp_timeout_input).small()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(tr(locale, "秒", "sec")),
            )
            .child(
                Button::new("set-apply-ftp-timeout")
                    .tab_stop(false)
                    .xsmall()
                    .when(pending, |b| b.primary())
                    .when(!pending, |b| b.outline())
                    .label(tr(locale, "应用", "Apply"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(this, SettingsEvent::SyncTextInputs, window, cx);
                    })),
            )
            .into_any_element();

        out.push(render_row_card(
            "net-ftp-timeout",
            tr(locale, "FTP 连接超时 (秒)", "FTP Connection Timeout (secs)").to_string(),
            tr(
                locale,
                "远程控制连接握手与目录读取响应的最大等待秒数 (1–600)",
                "Maximum seconds to wait for remote FTP handshake and directory listing (1–600)",
            )
            .to_string(),
            modified,
            locale,
            move |this, window, cx| {
                timeout_inp.update(cx, |inp, cx| {
                    inp.set_value(def_secs.to_string(), window, cx)
                });
                dispatch(
                    this,
                    SettingsEvent::MutateConfig(Box::new(move |cfg| {
                        cfg.ftp_timeout_secs = def_secs;
                    })),
                    window,
                    cx,
                );
            },
            control,
            cx,
        ));
    }

    // 3. Background Queue Max Concurrency (1 / 2 / 4)
    if matches_query(
        query,
        &[
            "后台队列最大并发数",
            "Transfer Queue Max Concurrency",
            "并发 线程 队列 传输 queue concurrent workers 1 2 4",
        ],
    ) {
        let modified = config.transfer_max_concurrent != default_cfg.transfer_max_concurrent;
        let cur = config.transfer_max_concurrent;
        let def_conc = default_cfg.transfer_max_concurrent;

        let control = h_flex()
            .gap_1()
            .children([1u8, 2, 4].into_iter().map(|n| {
                Button::new(("set-conc", n as usize))
                    .tab_stop(false)
                    .xsmall()
                    .when(cur == n, |b| b.primary())
                    .when(cur != n, |b| b.outline())
                    .label(n.to_string())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(
                            this,
                            SettingsEvent::MutateConfig(Box::new(move |cfg| {
                                cfg.transfer_max_concurrent = n;
                            })),
                            window,
                            cx,
                        );
                    }))
            }))
            .into_any_element();

        out.push(render_row_card(
            "net-max-concurrent",
            tr(locale, "后台队列最大并发数", "Background Queue Max Concurrency").to_string(),
            tr(
                locale,
                "后台传输队列同时并行执行的文件传输任务数量（机械硬盘建议 1，NVMe / 网络建议 2–4）",
                "Number of parallel transfer workers in background queue (1 for HDD, 2–4 for SSD/Net)",
            )
            .to_string(),
            modified,
            locale,
            move |this, window, cx| {
                dispatch(
                    this,
                    SettingsEvent::MutateConfig(Box::new(move |cfg| {
                        cfg.transfer_max_concurrent = def_conc;
                    })),
                    window,
                    cx,
                );
            },
            control,
            cx,
        ));
    }

    // 4. Default Transfer Speed Limit (KB/s, 0 = Unlimited)
    if matches_query(
        query,
        &[
            "默认传输限速",
            "Default Transfer Speed Limit",
            "限速 带宽 KB/s speed limit throttle bandwidth",
        ],
    ) {
        let modified = config.transfer_speed_limit_kbps != default_cfg.transfer_speed_limit_kbps;
        let def_spd = default_cfg.transfer_speed_limit_kbps;
        let spd_inp = state.speed_limit_input.clone();
        let pending = state.speed_limit_input.read(cx).value().trim()
            != config.transfer_speed_limit_kbps.to_string();

        let control = h_flex()
            .gap_1p5()
            .items_center()
            .child(
                div()
                    .w(px(92.0))
                    .child(Input::new(&state.speed_limit_input).small()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child("KB/s"),
            )
            .child(
                Button::new("set-apply-speed-limit")
                    .tab_stop(false)
                    .xsmall()
                    .when(pending, |b| b.primary())
                    .when(!pending, |b| b.outline())
                    .label(tr(locale, "应用", "Apply"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        dispatch(this, SettingsEvent::SyncTextInputs, window, cx);
                    })),
            )
            .into_any_element();

        out.push(render_row_card(
            "net-speed-limit",
            tr(
                locale,
                "默认传输限速 (KB/s, 0=不限)",
                "Default Speed Limit (KB/s, 0 = Unlimited)",
            )
            .to_string(),
            tr(
                locale,
                "限制后台队列流式传输带宽上限，填 0 表示跑满磁盘与网络全速吞吐",
                "Throttle background queue bandwidth in KB/s; set 0 for full unthrottled throughput",
            )
            .to_string(),
            modified,
            locale,
            move |this, window, cx| {
                spd_inp.update(cx, |inp, cx| inp.set_value(def_spd.to_string(), window, cx));
                dispatch(
                    this,
                    SettingsEvent::MutateConfig(Box::new(move |cfg| {
                        cfg.transfer_speed_limit_kbps = def_spd;
                    })),
                    window,
                    cx,
                );
            },
            control,
            cx,
        ));
    }

    // 5. Default Archive Format (ZIP / 7z / TAR.ZST)
    if matches_query(
        query,
        &[
            "默认打包归档格式",
            "Default Archive Format",
            "压缩 打包 归档 Alt+F5 zip 7z tar.zst zstd archive pack",
        ],
    ) {
        let modified = config.archive_default_format != default_cfg.archive_default_format;
        let cur = config.archive_default_format;
        let def_arch = default_cfg.archive_default_format;

        let control = h_flex()
            .gap_1()
            .children(
                [
                    ("ZIP", ArchiveDefaultFormat::Zip),
                    ("7z", ArchiveDefaultFormat::SevenZ),
                    ("TAR.ZST", ArchiveDefaultFormat::TarZst),
                ]
                .into_iter()
                .enumerate()
                .map(|(ix, (label, fmt))| {
                    Button::new(("set-arch-fmt", ix))
                        .tab_stop(false)
                        .xsmall()
                        .when(cur == fmt, |b| b.primary())
                        .when(cur != fmt, |b| b.outline())
                        .label(label)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            dispatch(
                                this,
                                SettingsEvent::MutateConfig(Box::new(move |cfg| {
                                    cfg.archive_default_format = fmt;
                                })),
                                window,
                                cx,
                            );
                        }))
                }),
            )
            .into_any_element();

        out.push(render_row_card(
            "archive-default-fmt",
            tr(locale, "默认打包归档格式", "Default Pack Archive Format").to_string(),
            tr(
                locale,
                "打开打包压缩对话框时默认预选的归档格式（ZIP 通用性最佳，TAR.ZST 高速高压缩比）",
                "Preselected archive format when opening the Pack Files dialog",
            )
            .to_string(),
            modified,
            locale,
            move |this, window, cx| {
                dispatch(
                    this,
                    SettingsEvent::MutateConfig(Box::new(move |cfg| {
                        cfg.archive_default_format = def_arch;
                    })),
                    window,
                    cx,
                );
            },
            control,
            cx,
        ));
    }

    out
}

fn build_keymap_cards(
    state: &SettingsModalState,
    config: &SlufyConfig,
    default_cfg: &SlufyConfig,
    query: &str,
    locale: Locale,
    dispatch: SettingsDispatchFn,
    cx: &mut Context<SlufyWorkspace>,
) -> Vec<AnyElement> {
    let theme = cx.theme().colors;
    let mono = cx.theme().mono_font_family.clone();
    let platform = ShortcutPlatform::current();
    let mut out = Vec::new();

    let matching_cmds: Vec<&'static CommandDef> = builtin_commands()
        .iter()
        .filter(|cmd| {
            let eff = effective_shortcut_for(cmd.id, platform, &config.custom_shortcuts);
            matches_query(
                query,
                &[
                    cmd.title,
                    cmd.title_en,
                    cmd.code,
                    cmd.category.label(),
                    cmd.category.label_en(),
                    eff.as_deref().unwrap_or(""),
                    "快捷键 键位 录制 keymap shortcut bind",
                ],
            )
        })
        .collect();

    if !matching_cmds.is_empty() {
        let profile_text = match (platform, locale) {
            (ShortcutPlatform::MacOs, Locale::ZhCn) => {
                "当前平台键位基线：macOS 原生方案（点击右侧“录制”后按下新组合键即可绑定，Esc 取消）"
            }
            (ShortcutPlatform::MacOs, Locale::EnUs) => {
                "Active Profile: macOS Native (Click Record and press a key combination, Esc to cancel)"
            }
            (ShortcutPlatform::WindowsLinux, Locale::ZhCn) => {
                "当前平台键位基线：Windows / Linux 经典双面板方案（点击“录制”后按下组合键即可重绑，Esc 取消）"
            }
            (ShortcutPlatform::WindowsLinux, Locale::EnUs) => {
                "Active Profile: Windows / Linux (Click Record and press a key chord, Esc to cancel)"
            }
        };

        let mut header_stack = v_flex().w_full().gap_2();
        header_stack = header_stack.child(
            h_flex()
                .w_full()
                .px_3()
                .py_2()
                .rounded(px(8.0))
                .bg(theme.secondary)
                .border_1()
                .border_color(theme.border)
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .text_color(theme.secondary_foreground)
                        .child(profile_text),
                )
                .when(!config.custom_shortcuts.is_empty(), |row| {
                    row.child(
                        Button::new("set-reset-all-keys")
                            .tab_stop(false)
                            .xsmall()
                            .outline()
                            .label(tr(locale, "↺ 恢复全部默认键位", "↺ Reset All Keys"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                dispatch(
                                    this,
                                    SettingsEvent::MutateConfig(Box::new(|cfg| {
                                        cfg.custom_shortcuts.clear();
                                    })),
                                    window,
                                    cx,
                                );
                            })),
                    )
                }),
        );

        if let Some(rec_id) = state.recording_cmd {
            let rec_name = builtin_commands()
                .iter()
                .find(|c| c.id == rec_id)
                .map(|c| c.title_for(locale.is_en()))
                .unwrap_or("");
            header_stack = header_stack.child(
                h_flex()
                    .w_full()
                    .px_3()
                    .py_2()
                    .rounded(px(8.0))
                    .bg(theme.blue.alpha(0.12))
                    .border_1()
                    .border_color(theme.blue)
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_2()
                            .items_center()
                            .child(Icon::new(LucideIcon::Keyboard).xsmall().text_color(theme.blue))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.blue)
                                    .child(match locale {
                                        Locale::ZhCn => format!(
                                            "正在为「{rec_name}」录制快捷键：请直接按下组合键（如 Ctrl+Shift+T 或 F9），按 Esc 取消"
                                        ),
                                        Locale::EnUs => format!(
                                            "Recording for \"{rec_name}\": press desired key chord now, or Esc to cancel"
                                        ),
                                    }),
                            ),
                    )
                    .child(
                        Button::new("set-cancel-recording-banner")
                            .tab_stop(false)
                            .xsmall()
                            .outline()
                            .label(tr(locale, "取消录制 (Esc)", "Cancel (Esc)"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                dispatch(this, SettingsEvent::CancelRecordingKey, window, cx);
                            })),
                    ),
            );
        }

        if let Some((is_warning, msg)) = &state.keymap_feedback {
            let accent = if *is_warning {
                theme.warning
            } else {
                theme.green
            };
            let icon = if *is_warning {
                LucideIcon::TriangleAlert
            } else {
                LucideIcon::Check
            };
            header_stack = header_stack.child(
                h_flex()
                    .w_full()
                    .px_3()
                    .py_2()
                    .rounded(px(8.0))
                    .bg(accent.alpha(0.12))
                    .border_1()
                    .border_color(accent.alpha(0.40))
                    .gap_2()
                    .items_center()
                    .child(Icon::new(icon).xsmall().text_color(accent))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(accent)
                            .child(msg.clone()),
                    ),
            );
        }

        out.push(header_stack.into_any_element());

        let mut list_card = v_flex()
            .w_full()
            .rounded(px(8.0))
            .bg(theme.background)
            .border_1()
            .border_color(theme.border)
            .overflow_hidden();

        let total_rows = matching_cmds.len();
        for (ix, cmd) in matching_cmds.into_iter().enumerate() {
            let is_overridden = config.custom_shortcuts.contains_key(cmd.code);
            let is_recording = state.recording_cmd == Some(cmd.id);
            let effective = effective_shortcut_for(cmd.id, platform, &config.custom_shortcuts);
            let cmd_id = cmd.id;
            let focus_for_rec = state.focus_handle.clone();
            let mono_row = mono.clone();

            list_card = list_card.child(
                div()
                    .id(("keymap-cmd-row", ix))
                    .w_full()
                    .relative()
                    .when(ix + 1 < total_rows, |d| {
                        d.border_b_1().border_color(theme.border.alpha(0.45))
                    })
                    .when(is_recording, |d| d.bg(theme.blue.alpha(0.08)))
                    .when(is_overridden, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left_0()
                                .top_0()
                                .bottom_0()
                                .w(px(3.0))
                                .bg(theme.blue),
                        )
                    })
                    .child(
                        h_flex()
                            .w_full()
                            .px_3p5()
                            .py_2()
                            .gap_3()
                            .items_center()
                            .justify_between()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(theme.foreground)
                                            .truncate()
                                            .child(cmd.title_for(locale.is_en())),
                                    )
                                    .child(
                                        h_flex()
                                            .gap_2()
                                            .items_center()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_family(mono_row)
                                                    .text_color(theme.blue)
                                                    .child(cmd.code),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme.muted_foreground)
                                                    .child(cmd.category.label_for(locale.is_en())),
                                            ),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .flex_none()
                                    .gap_1p5()
                                    .items_center()
                                    .child(match effective {
                                        Some(sc) => Kbd::label(sc).outline().into_any_element(),
                                        None => div()
                                            .px_2()
                                            .py_0p5()
                                            .rounded(px(4.0))
                                            .bg(theme.secondary)
                                            .text_xs()
                                            .text_color(theme.muted_foreground)
                                            .child(tr(locale, "未绑定", "Unbound"))
                                            .into_any_element(),
                                    })
                                    .when(is_overridden, |row| {
                                        row.child(
                                            Button::new(("keymap-reset", ix))
                                                .tab_stop(false)
                                                .xsmall()
                                                .outline()
                                                .label(tr(locale, "↺ 恢复", "↺ Reset"))
                                                .on_click(cx.listener(
                                                    move |this, _, window, cx| {
                                                        dispatch(
                                                            this,
                                                            SettingsEvent::ResetKey(cmd_id),
                                                            window,
                                                            cx,
                                                        );
                                                    },
                                                )),
                                        )
                                    })
                                    .child(
                                        Button::new(("keymap-record", ix))
                                            .tab_stop(false)
                                            .xsmall()
                                            .when(is_recording, |b| b.primary())
                                            .when(!is_recording, |b| b.outline())
                                            .icon(LucideIcon::Keyboard)
                                            .label(if is_recording {
                                                tr(locale, "请按键…", "Press key…")
                                            } else {
                                                tr(locale, "录制", "Record")
                                            })
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                if is_recording {
                                                    dispatch(
                                                        this,
                                                        SettingsEvent::CancelRecordingKey,
                                                        window,
                                                        cx,
                                                    );
                                                } else {
                                                    focus_for_rec.focus(window, cx);
                                                    dispatch(
                                                        this,
                                                        SettingsEvent::StartRecordingKey(cmd_id),
                                                        window,
                                                        cx,
                                                    );
                                                }
                                            })),
                                    ),
                            ),
                    ),
            );
        }

        out.push(list_card.into_any_element());
    }

    // Developer diagnostics card at bottom of Keymap & Advanced
    if matches_query(
        query,
        &[
            "显示面板毫秒级性能耗时与 100K 压测入口",
            "Show Millisecond Timings & 100K Benchmark",
            "开发者 性能 毫秒 耗时 100K 压测 developer perf metrics benchmark ms",
        ],
    ) {
        out.push(render_developer_perf_card(
            config,
            default_cfg,
            locale,
            dispatch,
            cx,
        ));
    }

    out
}

fn render_keymap_jump_card(
    state: &SettingsModalState,
    config: &SlufyConfig,
    locale: Locale,
    dispatch: SettingsDispatchFn,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let custom_count = config.custom_shortcuts.len();
    let modified = custom_count > 0;
    let scroll = state.detail_scroll.clone();

    let control = Button::new("set-jump-keymap-recorder")
        .tab_stop(false)
        .xsmall()
        .primary()
        .icon(LucideIcon::Keyboard)
        .label(tr(locale, "打开快捷键录制器", "Open Keymap Recorder"))
        .on_click(cx.listener(move |this, _, window, cx| {
            scroll.scroll_to_top_of_item(0);
            dispatch(
                this,
                SettingsEvent::SelectCategory(SettingsCategory::Keymap),
                window,
                cx,
            );
        }))
        .into_any_element();

    let desc = if custom_count > 0 {
        match locale {
            Locale::ZhCn => format!(
                "当前已自定义覆盖 {custom_count} 项快捷键；支持点击录制新组合键与实时冲突检测"
            ),
            Locale::EnUs => format!(
                "{custom_count} custom shortcut overrides active; click to record chords with conflict checks"
            ),
        }
    } else {
        tr(
            locale,
            "为全部内置命令提供点击按键录制、实时冲突检测与单项恢复默认能力",
            "Interactive click-to-record shortcut customization with live conflict detection",
        )
        .to_string()
    };

    render_row_card(
        "all-jump-keymap",
        tr(
            locale,
            "交互式快捷键录制定制",
            "Interactive Keymap Recorder",
        )
        .to_string(),
        desc,
        modified,
        locale,
        move |this, window, cx| {
            dispatch(
                this,
                SettingsEvent::MutateConfig(Box::new(|cfg| cfg.custom_shortcuts.clear())),
                window,
                cx,
            );
        },
        control,
        cx,
    )
}

fn render_developer_perf_card(
    config: &SlufyConfig,
    default_cfg: &SlufyConfig,
    locale: Locale,
    dispatch: SettingsDispatchFn,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    render_bool_toggle_card(
        "dev-perf-metrics",
        "显示面板毫秒级性能耗时与 100K 压测入口",
        "Show Pane Millisecond Timings & 100K Benchmark Entry",
        "在面板底栏显示目录读取/视图毫秒级耗时，并在顶部“视图”菜单开放 100,000 行虚拟列表压测入口",
        "Display sub-millisecond read/render timings in pane footers and expose 100K row benchmark in View menu",
        config.show_perf_metrics,
        default_cfg.show_perf_metrics,
        locale,
        |cfg, v| cfg.show_perf_metrics = v,
        dispatch,
        cx,
    )
}

#[cfg(test)]
mod tests {
    use gpui_kit::Modifiers;

    use super::*;

    #[test]
    fn classifies_recorded_keystrokes_cleanly() {
        let bare_ctrl = Keystroke {
            modifiers: Modifiers {
                control: true,
                ..Default::default()
            },
            key: "control".to_string(),
            key_char: None,
        };
        assert_eq!(
            classify_recorded_keystroke(&bare_ctrl, ShortcutPlatform::WindowsLinux),
            RecordedKeyOutcome::IgnoreModifierOnly
        );

        let esc = Keystroke {
            modifiers: Modifiers::default(),
            key: "escape".to_string(),
            key_char: None,
        };
        assert_eq!(
            classify_recorded_keystroke(&esc, ShortcutPlatform::WindowsLinux),
            RecordedKeyOutcome::Cancel
        );

        let chord = Keystroke {
            modifiers: Modifiers {
                control: true,
                shift: true,
                ..Default::default()
            },
            key: "t".to_string(),
            key_char: None,
        };
        assert_eq!(
            classify_recorded_keystroke(&chord, ShortcutPlatform::WindowsLinux),
            RecordedKeyOutcome::Commit("Ctrl+Shift+T".to_string())
        );

        let fn_key = Keystroke {
            modifiers: Modifiers::default(),
            key: "f5".to_string(),
            key_char: None,
        };
        assert_eq!(
            classify_recorded_keystroke(&fn_key, ShortcutPlatform::WindowsLinux),
            RecordedKeyOutcome::Commit("F5".to_string())
        );
    }

    #[test]
    fn global_search_query_matches_bilingual_tokens_and_counts_modifications() {
        assert!(matches_query(
            "行高 24px",
            &["文件列表行高密度", "紧凑 24px 标准 30px"]
        ));
        assert!(!matches_query(
            "行高 ftp",
            &["文件列表行高密度", "紧凑 24px 标准 30px"]
        ));

        let def = SlufyConfig::default();
        let mut custom = def.clone();
        assert_eq!(
            category_modified_count(SettingsCategory::All, &custom, &def),
            0
        );
        custom.row_density = RowDensity::Compact;
        custom.confirm_copy_move = false;
        custom
            .custom_shortcuts
            .insert("cm_Copy".to_string(), "Ctrl+Shift+C".to_string());
        assert_eq!(
            category_modified_count(SettingsCategory::Appearance, &custom, &def),
            1
        );
        assert_eq!(
            category_modified_count(SettingsCategory::FileOps, &custom, &def),
            1
        );
        assert_eq!(
            category_modified_count(SettingsCategory::Keymap, &custom, &def),
            1
        );
        assert_eq!(
            category_modified_count(SettingsCategory::All, &custom, &def),
            3
        );
    }
}
