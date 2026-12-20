use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        menu::{DropdownMenu as _, PopupMenuItem},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use slufy_core::CommandId;
use slufy_i18n::{strings_for, tr};

use crate::{actions::*, workspace::SlufyWorkspace};

/// Client-area Application Menu Bar + 1-Click Quick Action Toolbar.
///
/// Rendered directly beneath `TitleBar` in the standard client region (`HTCLIENT`),
/// completely outside `WindowControlArea::Drag` (`HTCAPTION`), so every menu trigger
/// and toolbar button responds reliably to left-clicks on Windows, macOS, and Linux.
pub(crate) fn render_menu_toolbar(
    ws: &SlufyWorkspace,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme();
    let is_dark = theme.is_dark();
    let locale = ws.locale_value();
    let i18n = strings_for(locale);
    let is_vertical = ws.is_vertical_split();
    let is_tree = ws.is_dir_tree_open();
    let is_thumbs = ws.is_thumbnail_mode();
    let is_quick_view = ws.is_quick_view_open();
    let is_settings_open = ws.is_settings_modal_open();

    let ws_entity = cx.entity();

    // 1. File menu
    let file_entity = ws_entity.clone();
    let file_menu = Button::new("menu-file")
        .tab_stop(false)
        .xsmall()
        .ghost()
        .label(i18n.menu_file)
        .dropdown_menu(move |menu, _, cx| {
            let state = file_entity.read(cx);
            let loc = state.locale_value();
            let focus = state.active_list_focus();
            menu.action_context(focus)
                .min_w(px(230.0))
                .menu_with_icon(
                    tr(loc, "查看文件 (Lister)", "View File (Lister)"),
                    LucideIcon::Eye,
                    Box::new(OpenLister),
                )
                .menu_with_icon(
                    tr(loc, "外部编辑器打开", "Edit File"),
                    LucideIcon::Pencil,
                    Box::new(EditFile),
                )
                .menu_with_icon(
                    tr(loc, "新建文件", "New File"),
                    LucideIcon::FilePlus,
                    Box::new(OpenNewFile),
                )
                .menu_with_icon(
                    tr(loc, "新建目录", "New Folder"),
                    LucideIcon::FolderPlus,
                    Box::new(OpenNewFolder),
                )
                .menu_with_icon(
                    tr(loc, "重命名", "Rename"),
                    LucideIcon::Pencil,
                    Box::new(StartInlineRename),
                )
                .separator()
                .menu_with_icon(
                    tr(loc, "复制到目标面板", "Copy to Target"),
                    LucideIcon::Copy,
                    Box::new(CopyFiles),
                )
                .menu_with_icon(
                    tr(loc, "移动到目标面板", "Move to Target"),
                    LucideIcon::ArrowRightLeft,
                    Box::new(MoveFiles),
                )
                .menu_with_icon(
                    #[cfg(target_os = "macos")]
                    tr(loc, "移到废纸篓", "Move to Trash"),
                    #[cfg(not(target_os = "macos"))]
                    tr(loc, "移入回收站", "Move to Recycle Bin"),
                    LucideIcon::Trash,
                    Box::new(DeleteFiles),
                )
                .menu_with_icon(
                    tr(loc, "永久删除", "Delete Permanently"),
                    LucideIcon::Trash,
                    Box::new(DeleteFilesPermanent),
                )
                .separator()
                .menu_with_icon(
                    tr(loc, "打包压缩", "Pack Archive"),
                    LucideIcon::Archive,
                    Box::new(PackFiles),
                )
                .menu_with_icon(
                    tr(loc, "解压归档", "Unpack Archive"),
                    LucideIcon::FileArchive,
                    Box::new(UnpackFiles),
                )
                .menu_with_icon(
                    tr(loc, "校验压缩包完整性", "Test Archive Integrity"),
                    LucideIcon::Check,
                    Box::new(TestArchive),
                )
                .separator()
                .menu_with_icon(
                    tr(loc, "属性与文件注释", "Attributes & Comment"),
                    LucideIcon::Tag,
                    Box::new(OpenAttrsComment),
                )
                .menu_with_icon(
                    tr(loc, "导出文件清单 (TSV)", "Export File List (TSV)"),
                    LucideIcon::ClipboardCopy,
                    Box::new(ExportFileList),
                )
                .menu_with_icon(
                    #[cfg(target_os = "macos")]
                    tr(loc, "在 Finder 中显示", "Reveal in Finder"),
                    #[cfg(not(target_os = "macos"))]
                    tr(loc, "在资源管理器中显示", "Reveal in File Manager"),
                    LucideIcon::FolderOpen,
                    Box::new(RevealInExplorer),
                )
                .menu_with_icon(
                    tr(loc, "在此打开系统终端", "Open Terminal Here"),
                    LucideIcon::Terminal,
                    Box::new(OpenTerminalHere),
                )
        });

    // 2. Mark / Selection menu
    let mark_entity = ws_entity.clone();
    let mark_menu = Button::new("menu-mark")
        .tab_stop(false)
        .xsmall()
        .ghost()
        .label(i18n.menu_mark)
        .dropdown_menu(move |menu, _, cx| {
            let state = mark_entity.read(cx);
            let loc = state.locale_value();
            let focus = state.active_list_focus();
            menu.action_context(focus)
                .min_w(px(220.0))
                .menu_with_icon(
                    tr(loc, "全选可见项", "Select All Visible"),
                    LucideIcon::Check,
                    Box::new(SelectAllVisible),
                )
                .menu_with_icon(
                    tr(loc, "反向标记", "Invert Selection"),
                    LucideIcon::ArrowRightLeft,
                    Box::new(InvertMarks),
                )
                .menu_with_icon(
                    tr(loc, "取消全部标记", "Clear All Marks"),
                    LucideIcon::X,
                    Box::new(ClearAllMarks),
                )
                .menu_with_icon(
                    tr(loc, "标记同扩展名文件", "Select Same Extension"),
                    LucideIcon::Layers,
                    Box::new(MarkSameExtension),
                )
                .separator()
                .menu_with_icon(
                    tr(loc, "统计全部子目录大小", "Calculate All Dir Sizes"),
                    LucideIcon::HardDrive,
                    Box::new(CountAllDirSizes),
                )
                .menu_with_icon(
                    tr(loc, "复制完整路径", "Copy Full Paths"),
                    LucideIcon::ClipboardCopy,
                    Box::new(CopyFullPaths),
                )
                .menu_with_icon(
                    tr(loc, "仅复制文件名", "Copy File Names"),
                    LucideIcon::Copy,
                    Box::new(CopyNamesOnly),
                )
        });

    // 3. View menu
    let view_entity = ws_entity.clone();
    let view_menu = Button::new("menu-view")
        .tab_stop(false)
        .xsmall()
        .ghost()
        .label(i18n.menu_view)
        .dropdown_menu(move |menu, _, cx| {
            let state = view_entity.read(cx);
            let loc = state.locale_value();
            let focus = state.active_list_focus();
            let vsplit = state.is_vertical_split();
            let tree = state.is_dir_tree_open();
            let thumbs = state.is_thumbnail_mode();
            let qv = state.is_quick_view_open();
            let branch = state.is_active_branch_view();
            let hidden = state.is_active_show_hidden();
            let cmdbar = state.config_ref().show_command_bar;
            let bench = state.is_active_bench_100k();
            menu.action_context(focus)
                .min_w(px(236.0))
                .menu_with_check(
                    tr(loc, "上下分栏布局", "Vertical Split Layout"),
                    vsplit,
                    Box::new(ToggleVerticalSplit),
                )
                .menu_with_check(
                    tr(loc, "左侧可停靠目录树", "Left Directory Tree"),
                    tree,
                    Box::new(ToggleDirTree),
                )
                .menu_with_check(
                    tr(loc, "缩略图卡片网格", "Thumbnail Grid View"),
                    thumbs,
                    Box::new(ToggleThumbnailMode),
                )
                .menu_with_check(
                    tr(loc, "快速预览面板", "Quick View Panel"),
                    qv,
                    Box::new(ToggleQuickView),
                )
                .menu_with_check(
                    tr(loc, "分支展平视图", "Branch View (Flat)"),
                    branch,
                    Box::new(ToggleBranchView),
                )
                .menu_with_check(
                    tr(loc, "显示隐藏文件", "Show Hidden Files"),
                    hidden,
                    Box::new(ToggleHidden),
                )
                .menu_with_check(
                    tr(loc, "显示底部命令行栏", "Show Command Line Bar"),
                    cmdbar,
                    Box::new(ToggleCommandBar),
                )
                .separator()
                .menu_with_icon(
                    tr(loc, "交换左右面板", "Swap Left / Right Panes"),
                    LucideIcon::ArrowRightLeft,
                    Box::new(SwapPanels),
                )
                .menu_with_icon(
                    tr(loc, "目标同步到源目录", "Match Target to Source"),
                    LucideIcon::Copy,
                    Box::new(MatchTargetToSource),
                )
                .menu_with_icon(
                    tr(loc, "刷新当前目录", "Reload Active Pane"),
                    LucideIcon::RefreshCw,
                    Box::new(ReloadSource),
                )
                .menu_with_check(
                    tr(loc, "100K 虚拟列表性能压测", "100K Virtual List Benchmark"),
                    bench,
                    Box::new(ToggleBench100k),
                )
                .separator()
                .menu_with_icon(
                    tr(loc, "切换深色 / 浅色主题", "Toggle Dark / Light Theme"),
                    if cx.theme().is_dark() {
                        LucideIcon::Sun
                    } else {
                        LucideIcon::Moon
                    },
                    Box::new(ToggleTheme),
                )
                .menu_with_icon(
                    tr(loc, "切换界面语言 (中文/EN)", "Switch Language (中文/EN)"),
                    LucideIcon::Globe,
                    Box::new(SwitchLanguage),
                )
        });

    // 4. Tools menu
    let tools_entity = ws_entity.clone();
    let tools_menu = Button::new("menu-tools")
        .tab_stop(false)
        .xsmall()
        .ghost()
        .label(i18n.menu_tools)
        .dropdown_menu(move |menu, _, cx| {
            let state = tools_entity.read(cx);
            let loc = state.locale_value();
            let focus = state.active_list_focus();
            menu.action_context(focus)
                .min_w(px(240.0))
                .menu_with_icon(
                    tr(loc, "异步全文搜索", "Async File Search"),
                    LucideIcon::Search,
                    Box::new(OpenSearch),
                )
                .menu_with_icon(
                    tr(loc, "多重批量重命名", "Multi-Rename Tool"),
                    LucideIcon::Pencil,
                    Box::new(OpenMultiRename),
                )
                .menu_with_icon(
                    tr(loc, "文件内容对比", "Compare Files by Content"),
                    LucideIcon::FileDiff,
                    Box::new(CompareFiles),
                )
                .menu_with_icon(
                    tr(loc, "双目录同步", "Synchronize Directories"),
                    LucideIcon::RefreshCw,
                    Box::new(OpenSyncDirs),
                )
                .separator()
                .menu_with_icon(
                    tr(loc, "文件哈希校验 (5 算法)", "Checksum Verify / Create"),
                    LucideIcon::Hash,
                    Box::new(OpenChecksums),
                )
                .menu_with_icon(
                    tr(loc, "重复文件查找", "Find Duplicate Files"),
                    LucideIcon::Layers,
                    Box::new(OpenDuplicates),
                )
                .menu_with_icon(
                    tr(
                        loc,
                        "实用工具箱（拆分/编解码/打印）",
                        "Utilities (Split / Encode / Print)",
                    ),
                    LucideIcon::Wrench,
                    Box::new(OpenUtilitiesModal),
                )
                .separator()
                .menu_with_icon(
                    tr(loc, "目录收藏热表", "Directory Hotlist"),
                    LucideIcon::Star,
                    Box::new(OpenHotlist),
                )
                .menu_with_icon(
                    tr(loc, "访问历史记录", "Directory History"),
                    LucideIcon::Clock,
                    Box::new(OpenHistory),
                )
                .menu_with_icon(
                    tr(loc, "插件与自定义视图模式", "Plugins & View Modes"),
                    LucideIcon::Plug,
                    Box::new(OpenPluginManager),
                )
                .menu_with_icon(
                    tr(loc, "命令面板", "Command Palette"),
                    LucideIcon::Terminal,
                    Box::new(ToggleCommandPalette),
                )
                .separator()
                .menu_with_icon(
                    tr(loc, "图形化设置中心", "Settings Center"),
                    LucideIcon::Settings,
                    Box::new(OpenSettings),
                )
        });

    // 5. Network menu
    let net_entity = ws_entity.clone();
    let net_menu = Button::new("menu-net")
        .tab_stop(false)
        .xsmall()
        .ghost()
        .label(i18n.menu_net)
        .dropdown_menu(move |menu, _, cx| {
            let state = net_entity.read(cx);
            let loc = state.locale_value();
            let focus = state.active_list_focus();
            let is_ftp = state.is_active_remote_ftp();
            let disconnect_entity = net_entity.clone();
            menu.action_context(focus)
                .min_w(px(230.0))
                .menu_with_icon(
                    tr(loc, "FTP / FTPS 站点管理", "FTP / FTPS Connections"),
                    LucideIcon::Globe,
                    Box::new(OpenFtpManager),
                )
                .item(
                    PopupMenuItem::new(tr(loc, "断开当前 FTP 连接", "Disconnect Active FTP"))
                        .icon(LucideIcon::X)
                        .disabled(!is_ftp)
                        .on_click(move |_, window, cx| {
                            disconnect_entity.update(cx, |this, cx| {
                                this.execute_command(CommandId::FTP_DISCONNECT, window, cx);
                            });
                        }),
                )
                .separator()
                .menu_with_icon(
                    tr(loc, "后台传输队列", "Background Transfer Queue"),
                    LucideIcon::ArrowRightLeft,
                    Box::new(OpenTransferQueue),
                )
        });

    // 6. Help menu
    let help_entity = ws_entity.clone();
    let help_menu = Button::new("menu-help")
        .tab_stop(false)
        .xsmall()
        .ghost()
        .label(i18n.menu_help)
        .dropdown_menu(move |menu, _, cx| {
            let state = help_entity.read(cx);
            let loc = state.locale_value();
            let focus = state.active_list_focus();
            let sysinfo_entity = help_entity.clone();
            menu.action_context(focus)
                .min_w(px(225.0))
                .menu_with_icon(
                    tr(loc, "快捷键与帮助索引", "Keyboard Shortcuts & Help"),
                    LucideIcon::Info,
                    Box::new(OpenHelpModal),
                )
                .item(
                    PopupMenuItem::new(tr(loc, "系统运行环境信息", "System Runtime Info"))
                        .icon(LucideIcon::Gauge)
                        .on_click(move |_, window, cx| {
                            sysinfo_entity.update(cx, |this, cx| {
                                this.execute_command(CommandId::SYSTEM_INFO, window, cx);
                            });
                        }),
                )
                .separator()
                .menu_with_icon(
                    tr(loc, "打开设置中心", "Open Settings Center"),
                    LucideIcon::Settings,
                    Box::new(OpenSettings),
                )
        });

    let divider = || {
        div()
            .flex_none()
            .w(px(1.0))
            .h(px(14.0))
            .mx_1()
            .bg(theme.border)
    };

    h_flex()
        .id("slufy-menu-toolbar")
        .flex_none()
        .w_full()
        .h(px(34.0))
        .px_2()
        .items_center()
        .justify_between()
        .bg(theme.tab_bar)
        .border_b_1()
        .border_color(theme.border)
        .child(
            h_flex()
                .flex_none()
                .items_center()
                .gap_0p5()
                .child(file_menu)
                .child(mark_menu)
                .child(view_menu)
                .child(tools_menu)
                .child(net_menu)
                .child(help_menu),
        )
        .child(
            h_flex()
                .flex_none()
                .items_center()
                .gap_1()
                .child(
                    Button::new("tb-split")
                        .tab_stop(false)
                        .xsmall()
                        .when(is_vertical, |b| b.primary())
                        .when(!is_vertical, |b| b.ghost())
                        .icon(if is_vertical {
                            LucideIcon::Rows2
                        } else {
                            LucideIcon::Columns2
                        })
                        .label(if is_vertical {
                            i18n.split_vertical
                        } else {
                            i18n.split_horizontal
                        })
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.execute_command(CommandId::VERTICAL_PANELS, window, cx);
                        })),
                )
                .child(
                    Button::new("tb-dir-tree")
                        .tab_stop(false)
                        .xsmall()
                        .when(is_tree, |b| b.primary())
                        .when(!is_tree, |b| b.ghost())
                        .icon(LucideIcon::FolderTree)
                        .label(i18n.dir_tree)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.execute_command(CommandId::SEPARATE_TREE, window, cx);
                        })),
                )
                .child(
                    Button::new("tb-thumbs")
                        .tab_stop(false)
                        .xsmall()
                        .when(is_thumbs, |b| b.primary())
                        .when(!is_thumbs, |b| b.ghost())
                        .icon(LucideIcon::LayoutGrid)
                        .label(i18n.thumbnails)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.execute_command(CommandId::SRC_THUMBS, window, cx);
                        })),
                )
                .child(
                    Button::new("tb-search")
                        .tab_stop(false)
                        .xsmall()
                        .ghost()
                        .icon(LucideIcon::Search)
                        .label(i18n.search)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.execute_command(CommandId::SEARCH_FOR, window, cx);
                        })),
                )
                .child(
                    Button::new("tb-quick-view")
                        .tab_stop(false)
                        .xsmall()
                        .when(is_quick_view, |b| b.primary())
                        .when(!is_quick_view, |b| b.ghost())
                        .icon(LucideIcon::Eye)
                        .label(i18n.quick_view)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.execute_command(CommandId::SRC_QUICK_VIEW, window, cx);
                        })),
                )
                .child(
                    Button::new("tb-cmd-palette")
                        .tab_stop(false)
                        .xsmall()
                        .ghost()
                        .icon(LucideIcon::Terminal)
                        .label(i18n.commands)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.toggle_palette(window, cx);
                        })),
                )
                .child(divider())
                .child(
                    Button::new("tb-settings")
                        .tab_stop(false)
                        .xsmall()
                        .when(is_settings_open, |b| b.primary())
                        .when(!is_settings_open, |b| b.outline())
                        .icon(LucideIcon::Settings)
                        .label(i18n.settings)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.execute_command(CommandId::CONFIG_SETTINGS, window, cx);
                        })),
                )
                .child(
                    Button::new("tb-lang-toggle")
                        .tab_stop(false)
                        .xsmall()
                        .ghost()
                        .icon(LucideIcon::Globe)
                        .label(locale.short_label())
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.execute_command(CommandId::SWITCH_LANGUAGE, window, cx);
                        })),
                )
                .child(
                    Button::new("tb-theme-toggle")
                        .tab_stop(false)
                        .xsmall()
                        .ghost()
                        .icon(if is_dark {
                            LucideIcon::Sun
                        } else {
                            LucideIcon::Moon
                        })
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.execute_command(CommandId::SWITCH_DARK_MODE, window, cx);
                        })),
                ),
        )
        .into_any_element()
}
