use std::path::{Path, PathBuf};

use gpui_kit::{
    AnyElement, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Styled as _,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputState},
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use slufy_core::{CommandId, ShortcutPlatform, command_shortcut, format_bytes};
use slufy_i18n::{Locale, tr};
use slufy_platform::{ExternalIndexStatus, external_drag_backend_label};

use crate::workspace::SlufyWorkspace;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HelpModalTab {
    Shortcuts,
    SystemInfo,
}

pub(crate) struct HelpModalState {
    pub tab: HelpModalTab,
    pub index_status: ExternalIndexStatus,
    pub plugin_count: usize,
    pub focus_handle: FocusHandle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UtilitiesModalTab {
    SplitCombine,
    EncodeDecode,
    PrintHtml,
}

pub(crate) struct UtilitiesModalState {
    pub tab: UtilitiesModalTab,
    pub target_file: Option<PathBuf>,
    pub chunk_mb_input: Entity<InputState>,
    pub encode_format_uue: bool,
    pub preview_snippet: String,
    pub report_dir: PathBuf,
    pub report_entries_count: usize,
    pub status_msg: Option<String>,
    pub focus_handle: FocusHandle,
}

/// Built-in Shortcut Cheat Sheet & Runtime System Info modal.
pub(crate) fn render_help_modal(
    state: &HelpModalState,
    locale: Locale,
    config_path: &Path,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let mono = cx.theme().mono_font_family.clone();
    let tab = state.tab;

    let body: AnyElement = match tab {
        HelpModalTab::Shortcuts => {
            let is_mac = ShortcutPlatform::current().is_macos();
            let groups: &[(&str, &[(&str, &str)])] = match (is_mac, locale) {
                (true, Locale::ZhCn) => &[
                    (
                        "导航与标签页（macOS）",
                        &[
                            ("Tab / ⇧Tab", "在左右文件面板间切换焦点"),
                            ("⌘T / ⌘W / ⌃Tab", "新建标签 / 关闭标签 / 切换标签"),
                            ("⌘↑ / ⌘[ / ⌘]", "返回上级目录 / 后退 / 前进"),
                            ("⌘D / ⇧⌘H / ⌥⌘S", "目录收藏热表 / 访问历史 / 目录树"),
                            ("⇧⌘V / ⇧⌘. / ⌘L", "上下分栏 / 隐藏文件 / 编辑路径"),
                        ],
                    ),
                    (
                        "文件操作与剪贴板（macOS）",
                        &[
                            ("⌃⌘C / ⌃⌘M", "复制到目标面板 / 移动到目标面板"),
                            ("⇧⌘N / ⌘N / ⇧⏎", "新建目录 / 新建空白文件 / 行内重命名"),
                            ("⌘⌫ / ⌥⌘⌫", "移到废纸篓 / 立即永久删除"),
                            ("⌘C / ⌘X / ⌘V / ⌥⌘C", "复制 / 剪切 / 粘贴 / 复制完整路径"),
                            ("Space / ⌥⇧⏎ / ⌃⏎", "标记并算大小 / 统计全部 / 上下文菜单"),
                        ],
                    ),
                    (
                        "查看、搜索与批量改名（macOS）",
                        &[
                            ("⌘Y / ⌥⌘Y / ⌘E", "快速预览 / 全屏 Lister / 外部编辑器"),
                            ("⇧⌘F / ⌘B", "异步全文搜索（装入列表）/ 分支展平"),
                            ("⇧⌘R", "多重批量重命名工具（掩码/正则/撤销）"),
                            ("⌥⌘P / ⌥⌘U / ⌥⇧⌘U", "打包压缩 / 解压归档 / 归档完整性校验"),
                            ("⌃⌘1–4", "按名称 / 扩展名 / 修改时间 / 大小排序"),
                        ],
                    ),
                    (
                        "专业工具、网络与系统（macOS）",
                        &[
                            ("⌥⇧⌘C / ⌥⇧⌘S", "双文件差异对比 / 双目录比较与同步"),
                            ("⌥⇧⌘H / ⌘I", "BLAKE3 哈希校验 / 文件属性与注释"),
                            ("⇧⌘K / ⇧⌘J", "FTP/FTPS 连接管理 / 后台传输队列"),
                            ("⇧⌘P / ⇧⌘U / ⌘,", "插件中心 / 实用工具箱 / 设置中心"),
                            ("⌘Q / ⌘H / ⌘M / ⌃`", "退出 / 隐藏 / 最小化 / 聚焦底部命令行"),
                        ],
                    ),
                ],
                (true, Locale::EnUs) => &[
                    (
                        "Navigation & Tabs (macOS)",
                        &[
                            ("Tab / ⇧Tab", "Switch focus between left & right panes"),
                            ("⌘T / ⌘W / ⌃Tab", "New tab / Close tab / Next tab"),
                            ("⌘↑ / ⌘[ / ⌘]", "Parent folder / Back / Forward"),
                            ("⌘D / ⇧⌘H / ⌥⌘S", "Hotlist / History / Directory Tree"),
                            (
                                "⇧⌘V / ⇧⌘. / ⌘L",
                                "Vertical split / Hidden files / Edit path",
                            ),
                        ],
                    ),
                    (
                        "File Operations & Clipboard (macOS)",
                        &[
                            ("⌃⌘C / ⌃⌘M", "Copy to target pane / Move to target pane"),
                            ("⇧⌘N / ⌘N / ⇧⏎", "New folder / New empty file / Rename"),
                            ("⌘⌫ / ⌥⌘⌫", "Move to Trash / Delete permanently"),
                            ("⌘C / ⌘X / ⌘V / ⌥⌘C", "Copy / Cut / Paste / Copy full paths"),
                            (
                                "Space / ⌥⇧⏎ / ⌃⏎",
                                "Mark & size / All dir sizes / Context menu",
                            ),
                        ],
                    ),
                    (
                        "Viewer, Search & Multi-Rename (macOS)",
                        &[
                            ("⌘Y / ⌥⌘Y / ⌘E", "Quick View / Fullscreen Lister / Edit"),
                            ("⇧⌘F / ⌘B", "Async full-text search / Branch view"),
                            ("⇧⌘R", "Multi-Rename Tool (masks / regex / undo)"),
                            ("⌥⌘P / ⌥⌘U / ⌥⇧⌘U", "Pack / Unpack / Test archive integrity"),
                            ("⌃⌘1–4", "Sort by Name / Ext / Modified / Size"),
                        ],
                    ),
                    (
                        "Tools, Network & System (macOS)",
                        &[
                            ("⌥⇧⌘C / ⌥⇧⌘S", "Compare files / Synchronize folders"),
                            ("⌥⇧⌘H / ⌘I", "Checksums & duplicates / Attrs & comment"),
                            ("⇧⌘K / ⇧⌘J", "FTP/FTPS manager / Transfer queue"),
                            ("⇧⌘P / ⇧⌘U / ⌘,", "Plugins / File utilities / Settings"),
                            (
                                "⌘Q / ⌘H / ⌘M / ⌃`",
                                "Quit / Hide / Minimize / Focus cmdline",
                            ),
                        ],
                    ),
                ],
                (false, Locale::ZhCn) => &[
                    (
                        "导航与标签页",
                        &[
                            ("Tab / Shift+Tab", "在左右文件面板间切换焦点"),
                            ("Ctrl+T / Ctrl+W", "新建标签页 / 关闭当前标签页"),
                            ("Ctrl+D / Alt+Down", "打开目录热表收藏 / 访问历史"),
                            ("Ctrl+Shift+V / Alt+F10", "切换上下分栏 / 左侧目录树"),
                        ],
                    ),
                    (
                        "文件操作与剪贴板",
                        &[
                            (
                                "F5 / F6 / F7 / F8",
                                "异步复制 / 移动 / 新建目录 / 回收站删除",
                            ),
                            (
                                "F2 / F4 / Shift+F4",
                                "行内重命名 / 外部编辑器 / 新建空白文件",
                            ),
                            (
                                "Ctrl+C / Ctrl+X / Ctrl+V",
                                "系统文件剪贴板复制 / 剪切 / 粘贴",
                            ),
                            ("Space / Alt+Shift+Enter", "标记当前项并统计目录占用大小"),
                        ],
                    ),
                    (
                        "查看、搜索与批量改名",
                        &[
                            (
                                "F3 / Ctrl+Q",
                                "全屏 Lister 查看 / 三栏快速预览（文本/Hex/图片）",
                            ),
                            (
                                "Alt+F7 / Ctrl+B",
                                "异步全文搜索（装入列表）/ 子目录分支展平",
                            ),
                            ("Ctrl+M", "多重批量重命名工具（掩码/正则/冲突预检/撤销）"),
                            (
                                "Alt+F5 / Alt+Shift+F9",
                                "打包 ZIP/7z/TAR.Zst / 归档流完整性校验",
                            ),
                        ],
                    ),
                    (
                        "专业工具、网络与扩展",
                        &[
                            (
                                "Alt+Shift+C / Alt+Shift+S",
                                "双文件差异对比 / 双目录比较与同步",
                            ),
                            (
                                "Alt+Shift+H / Ctrl+Z",
                                "BLAKE3 等五种哈希校验 / 属性与注释编辑",
                            ),
                            (
                                "Ctrl+Shift+F / Ctrl+Shift+Q",
                                "FTP/FTPS 连接管理 / 后台传输队列",
                            ),
                            (
                                "Ctrl+Shift+P/U · Ctrl+,",
                                "插件中心 / 实用工具箱 / 设置中心",
                            ),
                        ],
                    ),
                ],
                (false, Locale::EnUs) => &[
                    (
                        "Navigation & Tabs",
                        &[
                            ("Tab / Shift+Tab", "Switch focus between left & right panes"),
                            ("Ctrl+T / Ctrl+W", "New tab / Close current tab"),
                            ("Ctrl+D / Alt+Down", "Directory hotlist / Visit history"),
                            (
                                "Ctrl+Shift+V / Alt+F10",
                                "Vertical split / Left directory tree",
                            ),
                        ],
                    ),
                    (
                        "File Operations & Clipboard",
                        &[
                            (
                                "F5 / F6 / F7 / F8",
                                "Copy / Move / New folder / Move to Recycle Bin",
                            ),
                            (
                                "F2 / F4 / Shift+F4",
                                "Inline rename / External editor / New file",
                            ),
                            (
                                "Ctrl+C / Ctrl+X / Ctrl+V",
                                "System file clipboard Copy / Cut / Paste",
                            ),
                            (
                                "Space / Alt+Shift+Enter",
                                "Mark item & calculate folder sizes",
                            ),
                        ],
                    ),
                    (
                        "Viewer, Search & Multi-Rename",
                        &[
                            (
                                "F3 / Ctrl+Q",
                                "Fullscreen Lister / Quick View (Text/Hex/Image)",
                            ),
                            ("Alt+F7 / Ctrl+B", "Async full-text search / Branch view"),
                            ("Ctrl+M", "Multi-Rename Tool (masks / regex / undo)"),
                            (
                                "Alt+F5 / Alt+Shift+F9",
                                "Pack ZIP/7z/TAR.Zst / Verify archive integrity",
                            ),
                        ],
                    ),
                    (
                        "Tools, Network & Plugins",
                        &[
                            (
                                "Alt+Shift+C / Alt+Shift+S",
                                "Compare files / Synchronize folders",
                            ),
                            (
                                "Alt+Shift+H / Ctrl+Z",
                                "Checksums & duplicates / Attrs & comment",
                            ),
                            (
                                "Ctrl+Shift+F / Ctrl+Shift+Q",
                                "FTP/FTPS manager / Background transfer queue",
                            ),
                            (
                                "Ctrl+Shift+P/U · Ctrl+,",
                                "Plugins / File utilities / Settings center",
                            ),
                        ],
                    ),
                ],
            };

            let mut grid = v_flex().p_4().gap_3();
            for pair in groups.chunks(2) {
                let mut row = h_flex().gap_3().items_start();
                for (title, items) in pair {
                    let mut card = v_flex()
                        .flex_1()
                        .min_w_0()
                        .p_3()
                        .gap_1p5()
                        .rounded(px(8.0))
                        .bg(theme.secondary)
                        .border_1()
                        .border_color(theme.border)
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(theme.blue)
                                .child(*title),
                        );
                    for (key, desc) in *items {
                        card = card.child(
                            h_flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_none()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded(px(4.0))
                                        .bg(theme.background)
                                        .border_1()
                                        .border_color(theme.border)
                                        .text_xs()
                                        .font_family(mono.clone())
                                        .text_color(theme.foreground)
                                        .child(*key),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_xs()
                                        .text_color(theme.secondary_foreground)
                                        .truncate()
                                        .child(*desc),
                                ),
                        );
                    }
                    row = row.child(card);
                }
                grid = grid.child(row);
            }
            grid.into_any_element()
        }

        HelpModalTab::SystemInfo => {
            let rows: Vec<(&str, String)> = vec![
                (
                    tr(locale, "版本与架构", "Version & Arch"),
                    format!(
                        "Slufy v0.1.0 ({} / {})",
                        std::env::consts::OS,
                        std::env::consts::ARCH
                    ),
                ),
                (
                    tr(locale, "渲染引擎", "Render Engine"),
                    tr(
                        locale,
                        "GPUI 硬件加速 GPU 矢量渲染 (Direct3D 11 / Metal / Vulkan)",
                        "GPUI Hardware-Accelerated GPU Vector Renderer (Direct3D 11 / Metal / Vulkan)",
                    )
                    .to_string(),
                ),
                (
                    tr(locale, "当前界面语言", "UI Language"),
                    match locale {
                        Locale::ZhCn => format!(
                            "{} ({}) · 支持 wcmd_*.lng 导入",
                            locale.short_label(),
                            locale.code()
                        ),
                        Locale::EnUs => format!(
                            "{} ({}) · Supports wcmd_*.lng import",
                            locale.short_label(),
                            locale.code()
                        ),
                    },
                ),
                (
                    tr(locale, "单实例 IPC 锁", "Single-Instance IPC"),
                    tr(
                        locale,
                        "已启用本机环回 /O 会话移交协议 (slufy-platform)",
                        "Loopback /O session handoff enabled (slufy-platform)",
                    )
                    .to_string(),
                ),
                (
                    tr(locale, "外部快速索引桥接", "Fast Index Bridge"),
                    state.index_status.kind.label_for(locale.is_en()).to_string(),
                ),
                (
                    tr(locale, "跨应用拖出后端", "External Drag Backend"),
                    external_drag_backend_label().to_string(),
                ),
                (
                    tr(locale, "已加载插件宿主", "Loaded Plugin Host"),
                    match locale {
                        Locale::ZhCn => format!(
                            "{} 个核心插件就绪 (WDX/WCX/WFX/WLX · C ABI v1)",
                            state.plugin_count
                        ),
                        Locale::EnUs => format!(
                            "{} core plugins ready (WDX/WCX/WFX/WLX · C ABI v1)",
                            state.plugin_count
                        ),
                    },
                ),
                (
                    tr(locale, "配置文件路径", "Config Path"),
                    config_path.display().to_string(),
                ),
            ];

            let mut col = v_flex().p_4().gap_2();
            for (k, v) in rows {
                col = col.child(
                    h_flex()
                        .px_3()
                        .py_2()
                        .rounded(px(6.0))
                        .bg(theme.secondary)
                        .border_1()
                        .border_color(theme.border)
                        .gap_3()
                        .items_center()
                        .child(
                            div()
                                .w(px(140.0))
                                .flex_none()
                                .text_xs()
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(theme.secondary_foreground)
                                .child(k),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .font_family(mono.clone())
                                .text_color(theme.foreground)
                                .child(v),
                        ),
                );
            }
            col.into_any_element()
        }
    };

    div()
        .id("help-modal-backdrop")
        .key_context("SlufyDialog")
        .track_focus(&state.focus_handle)
        .absolute()
        .inset_0()
        .bg(theme.overlay)
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, window, cx| {
                this.close_help_modal(window, cx);
            }),
        )
        .child(
            v_flex()
                .id("help-modal-card")
                .w(px(1020.0))
                .rounded(px(10.0))
                .bg(theme.popover)
                .border_1()
                .border_color(theme.border)
                .shadow_lg()
                .overflow_hidden()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    h_flex()
                        .px_4()
                        .py_3()
                        .items_center()
                        .justify_between()
                        .border_b_1()
                        .border_color(theme.border)
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    Icon::new(LucideIcon::Terminal)
                                        .small()
                                        .text_color(theme.blue),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(theme.foreground)
                                        .child(match locale {
                                            Locale::ZhCn => format!(
                                                "Slufy 快捷键速查与系统信息 ({})",
                                                command_shortcut(CommandId::HELP_INDEX)
                                                    .unwrap_or("F1")
                                            ),
                                            Locale::EnUs => format!(
                                                "Slufy Shortcuts & System Info ({})",
                                                command_shortcut(CommandId::HELP_INDEX)
                                                    .unwrap_or("F1")
                                            ),
                                        }),
                                ),
                        )
                        .child(
                            Button::new("help-close-x")
                                .tab_stop(false)
                                .xsmall()
                                .ghost()
                                .icon(LucideIcon::X)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_help_modal(window, cx);
                                })),
                        ),
                )
                .child(
                    h_flex()
                        .px_4()
                        .py_2()
                        .gap_1p5()
                        .bg(theme.tab_bar)
                        .border_b_1()
                        .border_color(theme.border)
                        .child(
                            Button::new("help-tab-sc")
                                .tab_stop(false)
                                .xsmall()
                                .when(tab == HelpModalTab::Shortcuts, |b| b.primary())
                                .when(tab != HelpModalTab::Shortcuts, |b| b.ghost())
                                .label(tr(locale, "快捷键速查表", "Keyboard Shortcuts"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.set_help_tab(HelpModalTab::Shortcuts, cx);
                                })),
                        )
                        .child(
                            Button::new("help-tab-sys")
                                .tab_stop(false)
                                .xsmall()
                                .when(tab == HelpModalTab::SystemInfo, |b| b.primary())
                                .when(tab != HelpModalTab::SystemInfo, |b| b.ghost())
                                .label(tr(locale, "系统运行时信息", "System Runtime Info"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.set_help_tab(HelpModalTab::SystemInfo, cx);
                                })),
                        ),
                )
                .child(div().bg(theme.background).child(body))
                .child(
                    h_flex()
                        .px_4()
                        .py_3()
                        .items_center()
                        .justify_between()
                        .bg(theme.tab_bar)
                        .border_t_1()
                        .border_color(theme.border)
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(match locale {
                                    Locale::ZhCn => format!(
                                        "按 {} 可随时打开模糊命令面板搜索全部 65+ 条 cm_* 内部命令 · 当前方案：{}",
                                        command_shortcut(CommandId::COMMAND_BROWSER)
                                            .unwrap_or("Ctrl+K"),
                                        ShortcutPlatform::current().label()
                                    ),
                                    Locale::EnUs => format!(
                                        "Press {} anytime to search all 65+ cm_* commands · Active Profile: {}",
                                        command_shortcut(CommandId::COMMAND_BROWSER)
                                            .unwrap_or("Ctrl+K"),
                                        ShortcutPlatform::current().label()
                                    ),
                                }),
                        )
                        .child(
                            Button::new("help-close-btn")
                                .tab_stop(false)
                                .small()
                                .primary()
                                .label(tr(locale, "关闭 (Esc)", "Close (Esc)"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_help_modal(window, cx);
                                })),
                        ),
                ),
        )
        .into_any_element()
}

/// File Utilities Modal (`Ctrl+Shift+U`: Split/Combine, Base64/UUE Encode/Decode, Printable HTML Report).
pub(crate) fn render_utilities_modal(
    state: &UtilitiesModalState,
    locale: Locale,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let mono = cx.theme().mono_font_family.clone();
    let tab = state.tab;
    let file_label = state
        .target_file
        .as_ref()
        .map(|p| {
            let sz = std::fs::metadata(p)
                .map(|m| format_bytes(m.len()))
                .unwrap_or_default();
            format!("{} ({sz})", p.display())
        })
        .unwrap_or_else(|| {
            tr(
                locale,
                "未选中普通文件（请先在活动面板选中文件）",
                "No regular file selected (select a file in the active pane first)",
            )
            .to_string()
        });

    let body: AnyElement = match tab {
        UtilitiesModalTab::SplitCombine => v_flex()
            .p_4()
            .gap_3()
            .child(
                v_flex()
                    .p_3()
                    .gap_1()
                    .rounded(px(8.0))
                    .bg(theme.secondary)
                    .border_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child(tr(locale, "目标文件", "Target File")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_family(mono.clone())
                            .text_color(theme.blue)
                            .truncate()
                            .child(file_label),
                    ),
            )
            .child(
                h_flex()
                    .gap_3()
                    .items_end()
                    .child(
                        v_flex()
                            .w(px(220.0))
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.secondary_foreground)
                                    .child(tr(locale, "单卷分块大小 (KB)", "Chunk Size (KB)")),
                            )
                            .child(Input::new(&state.chunk_mb_input).small()),
                    )
                    .child(
                        Button::new("util-run-split")
                            .tab_stop(false)
                            .small()
                            .primary()
                            .icon(LucideIcon::Scissors)
                            .label(tr(
                                locale,
                                "拆分并生成 .crc 校验清单",
                                "Split & Create .crc",
                            ))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.run_split_utility(window, cx);
                            })),
                    )
                    .child(
                        Button::new("util-run-combine")
                            .tab_stop(false)
                            .small()
                            .outline()
                            .icon(LucideIcon::Check)
                            .label(tr(
                                locale,
                                "合并分卷并校验 CRC32",
                                "Combine & Verify CRC32",
                            ))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.run_combine_utility(window, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .p_3()
                    .rounded(px(8.0))
                    .bg(theme.background)
                    .border_1()
                    .border_color(theme.border)
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(tr(
                        locale,
                        "分卷输出格式兼容 Total Commander 标准（.001/.002/... + .crc 校验文件），合并时自动逐字节核对 CRC32。",
                        "Split parts follow the Total Commander format (.001/.002/... + .crc manifest) with automatic CRC32 verification on combine.",
                    )),
            )
            .into_any_element(),

        UtilitiesModalTab::EncodeDecode => v_flex()
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .gap_1p5()
                            .child(
                                Button::new("util-fmt-b64")
                                    .tab_stop(false)
                                    .xsmall()
                                    .when(!state.encode_format_uue, |b| b.primary())
                                    .when(state.encode_format_uue, |b| b.outline())
                                    .label("MIME Base64 (.b64)")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.set_encode_format_uue(false, cx);
                                    })),
                            )
                            .child(
                                Button::new("util-fmt-uue")
                                    .tab_stop(false)
                                    .xsmall()
                                    .when(state.encode_format_uue, |b| b.primary())
                                    .when(!state.encode_format_uue, |b| b.outline())
                                    .label(tr(locale, "经典 UUEncode (.uue)", "Classic UUEncode (.uue)"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.set_encode_format_uue(true, cx);
                                    })),
                            ),
                    )
                    .child(
                        Button::new("util-run-encode")
                            .tab_stop(false)
                            .small()
                            .primary()
                            .icon(LucideIcon::Binary)
                            .label(tr(locale, "编码选中文件并保存", "Encode & Save File"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.run_encode_utility(window, cx);
                            })),
                    ),
            )
            .child(
                v_flex()
                    .p_3()
                    .gap_1()
                    .rounded(px(8.0))
                    .bg(theme.background)
                    .border_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.secondary_foreground)
                            .child(tr(
                                locale,
                                "编码输出预览（前 6 行）",
                                "Encoded Output Preview (First 6 Lines)",
                            )),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_family(mono.clone())
                            .text_color(theme.blue)
                            .child(state.preview_snippet.clone()),
                    ),
            )
            .into_any_element(),

        UtilitiesModalTab::PrintHtml => v_flex()
            .p_4()
            .gap_3()
            .child(
                v_flex()
                    .p_3()
                    .gap_1p5()
                    .rounded(px(8.0))
                    .bg(theme.secondary)
                    .border_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child(tr(
                                locale,
                                "导出可打印 HTML / PDF 目录清单报告",
                                "Export Printable HTML / PDF Directory Report",
                            )),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_family(mono)
                            .text_color(theme.muted_foreground)
                            .child(match locale {
                                Locale::ZhCn => format!(
                                    "目标目录: {} · 共 {} 条记录",
                                    state.report_dir.display(),
                                    state.report_entries_count
                                ),
                                Locale::EnUs => format!(
                                    "Target Folder: {} · {} entries",
                                    state.report_dir.display(),
                                    state.report_entries_count
                                ),
                            }),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("util-export-html")
                            .tab_stop(false)
                            .small()
                            .primary()
                            .icon(LucideIcon::ExternalLink)
                            .label(tr(
                                locale,
                                "生成 HTML 报告并在浏览器中打开打印",
                                "Generate HTML Report & Open in Browser",
                            ))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.run_print_html_utility(window, cx);
                            })),
                    ),
            )
            .into_any_element(),
    };

    div()
        .id("utilities-modal-backdrop")
        .key_context("SlufyDialog")
        .track_focus(&state.focus_handle)
        .absolute()
        .inset_0()
        .bg(theme.overlay)
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, window, cx| {
                this.close_utilities_modal(window, cx);
            }),
        )
        .child(
            v_flex()
                .id("utilities-modal-card")
                .w(px(780.0))
                .rounded(px(10.0))
                .bg(theme.popover)
                .border_1()
                .border_color(theme.border)
                .shadow_lg()
                .overflow_hidden()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    h_flex()
                        .px_4()
                        .py_3()
                        .items_center()
                        .justify_between()
                        .border_b_1()
                        .border_color(theme.border)
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    Icon::new(LucideIcon::Scissors)
                                        .small()
                                        .text_color(theme.blue),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(theme.foreground)
                                        .child(match locale {
                                            Locale::ZhCn => format!(
                                                "文件实用工具箱 ({})",
                                                command_shortcut(CommandId::SPLIT_FILE)
                                                    .unwrap_or("Ctrl+Shift+U")
                                            ),
                                            Locale::EnUs => format!(
                                                "File Utilities ({})",
                                                command_shortcut(CommandId::SPLIT_FILE)
                                                    .unwrap_or("Ctrl+Shift+U")
                                            ),
                                        }),
                                ),
                        )
                        .child(
                            Button::new("util-close-x")
                                .tab_stop(false)
                                .xsmall()
                                .ghost()
                                .icon(LucideIcon::X)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_utilities_modal(window, cx);
                                })),
                        ),
                )
                .child(
                    h_flex()
                        .px_4()
                        .py_2()
                        .gap_1p5()
                        .bg(theme.tab_bar)
                        .border_b_1()
                        .border_color(theme.border)
                        .child(
                            Button::new("util-tab-split")
                                .tab_stop(false)
                                .xsmall()
                                .when(tab == UtilitiesModalTab::SplitCombine, |b| b.primary())
                                .when(tab != UtilitiesModalTab::SplitCombine, |b| b.ghost())
                                .label(tr(locale, "大文件拆分 / 合并", "Split / Combine"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.set_utilities_tab(UtilitiesModalTab::SplitCombine, cx);
                                })),
                        )
                        .child(
                            Button::new("util-tab-encode")
                                .tab_stop(false)
                                .xsmall()
                                .when(tab == UtilitiesModalTab::EncodeDecode, |b| b.primary())
                                .when(tab != UtilitiesModalTab::EncodeDecode, |b| b.ghost())
                                .label(tr(
                                    locale,
                                    "Base64 / MIME / UUE 编解码",
                                    "Base64 / MIME / UUE",
                                ))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.set_utilities_tab(UtilitiesModalTab::EncodeDecode, cx);
                                })),
                        )
                        .child(
                            Button::new("util-tab-html")
                                .tab_stop(false)
                                .xsmall()
                                .when(tab == UtilitiesModalTab::PrintHtml, |b| b.primary())
                                .when(tab != UtilitiesModalTab::PrintHtml, |b| b.ghost())
                                .label(tr(
                                    locale,
                                    "目录清单打印导出 (HTML/PDF)",
                                    "Directory Report (HTML/PDF)",
                                ))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.set_utilities_tab(UtilitiesModalTab::PrintHtml, cx);
                                })),
                        ),
                )
                .child(
                    v_flex()
                        .min_h(px(260.0))
                        .bg(theme.background)
                        .child(body)
                        .when_some(state.status_msg.clone(), |el, msg| {
                            el.child(
                                div()
                                    .mx_4()
                                    .mb_3()
                                    .px_3()
                                    .py_2()
                                    .rounded(px(6.0))
                                    .bg(theme.green.alpha(0.16))
                                    .text_xs()
                                    .text_color(theme.green)
                                    .child(msg),
                            )
                        }),
                )
                .child(
                    h_flex()
                        .px_4()
                        .py_3()
                        .items_center()
                        .justify_end()
                        .bg(theme.tab_bar)
                        .border_t_1()
                        .border_color(theme.border)
                        .child(
                            Button::new("util-close-btn")
                                .tab_stop(false)
                                .small()
                                .primary()
                                .label(tr(locale, "关闭 (Esc)", "Close (Esc)"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_utilities_modal(window, cx);
                                })),
                        ),
                ),
        )
        .into_any_element()
}
