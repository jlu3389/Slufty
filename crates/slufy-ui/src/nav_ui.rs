use std::path::PathBuf;

use gpui_kit::{
    AnyElement, Context, FocusHandle, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Styled as _, UniformListScrollHandle,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputState},
        kbd::Kbd,
        scroll::Scrollbar,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px, uniform_list,
};
use slufy_config::HotlistEntry;
use slufy_core::{
    CommandId, PanelSide, ShortcutPlatform, VirtualPaneMode, command_shortcut,
    split_path_breadcrumbs,
};
use slufy_i18n::{Locale, tr};

use crate::workspace::SlufyWorkspace;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NavOverlayKind {
    Hotlist,
    History,
}

pub(crate) struct NavOverlayState {
    pub kind: NavOverlayKind,
    pub cursor: usize,
    pub focus_handle: FocusHandle,
    pub scroll_handle: UniformListScrollHandle,
}

/// Renders either the clickable segmented breadcrumb bar or the editable path `Input`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_breadcrumb_or_input(
    side: PanelSide,
    current_dir: &std::path::Path,
    vfs_mode: Option<&VirtualPaneMode>,
    is_synthetic_100k: bool,
    compact_nav: bool,
    editing: bool,
    locale: Locale,
    path_input: &gpui_kit::Entity<InputState>,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let side_ix = if side == PanelSide::Left { 0usize } else { 1 };

    if editing {
        return div()
            .key_context("SlufyPathInput")
            .flex_1()
            .min_w(px(100.0))
            .child(Input::new(path_input).xsmall())
            .into_any_element();
    }

    if let Some(mode) = vfs_mode {
        let (badge_icon, badge_label, detail) = match mode {
            VirtualPaneMode::Archive {
                archive_path,
                inner_dir,
            } => {
                let name = archive_path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "archive".to_string());
                let detail = if inner_dir.is_empty() {
                    "/".to_string()
                } else {
                    format!("/{inner_dir}")
                };
                (
                    LucideIcon::FileArchive,
                    match locale {
                        Locale::ZhCn => format!("归档 {name}"),
                        Locale::EnUs => format!("Archive {name}"),
                    },
                    detail,
                )
            }
            VirtualPaneMode::SearchResults { title, root } => (
                LucideIcon::Search,
                match locale {
                    Locale::ZhCn => format!("搜索 {title}"),
                    Locale::EnUs => format!("Search {title}"),
                },
                root.to_string_lossy().into_owned(),
            ),
            VirtualPaneMode::BranchView { root } => (
                LucideIcon::FolderOpen,
                tr(locale, "分支展平", "Branch View").to_string(),
                root.to_string_lossy().into_owned(),
            ),
            VirtualPaneMode::RemoteFtp {
                host,
                port,
                remote_dir,
                ..
            } => (
                LucideIcon::Globe,
                format!("FTP {host}:{port}"),
                remote_dir.clone(),
            ),
        };

        let combined_label = if detail.is_empty() || detail == "/" {
            badge_label
        } else {
            format!("{badge_label} {detail}")
        };

        return h_flex()
            .id(("vfs-breadcrumb-shell", side_ix))
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .h(px(26.0))
            .px_2()
            .gap_1p5()
            .items_center()
            .rounded(px(6.0))
            .bg(theme.background)
            .border_1()
            .border_color(theme.blue)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .child(Icon::new(badge_icon).xsmall().text_color(theme.blue)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child(combined_label),
            )
            .child(
                div()
                    .id(("vfs-exit-btn", side_ix))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(20.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.secondary_hover))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.exit_virtual_mode_on_side(side, window, cx);
                        }),
                    )
                    .child(Icon::new(LucideIcon::X).xsmall().text_color(theme.blue)),
            )
            .into_any_element();
    }

    let segments: Vec<(String, PathBuf)> = if is_synthetic_100k {
        vec![(
            tr(
                locale,
                "100,000 条内存压测数据集",
                "100,000-Row Virtual Benchmark",
            )
            .to_string(),
            current_dir.to_path_buf(),
        )]
    } else {
        split_path_breadcrumbs(current_dir)
    };
    let seg_count = segments.len();

    let mut crumb_row = h_flex()
        .items_center()
        .gap_0p5()
        .flex_1()
        .min_w_0()
        .overflow_hidden();

    // Keep only the current directory (+ clickable `…` parent) in narrow 3-pane mode.
    let max_visible = if compact_nav { 1 } else { 4 };
    let skip_count = seg_count.saturating_sub(max_visible);
    if skip_count > 0 {
        let parent_target = segments[skip_count - 1].1.clone();
        crumb_row = crumb_row
            .child(
                div()
                    .id(("crumb-ellipsis", side_ix))
                    .flex_none()
                    .px_1()
                    .h(px(20.0))
                    .flex()
                    .items_center()
                    .rounded(px(4.0))
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.secondary_hover).text_color(theme.foreground))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.navigate_side_to(side, parent_target.clone(), window, cx);
                        }),
                    )
                    .child("…"),
            )
            .child(
                div().flex_none().flex().items_center().child(
                    Icon::new(LucideIcon::ChevronRight)
                        .xsmall()
                        .text_color(theme.muted_foreground),
                ),
            );
    }

    let parent_max_w = if compact_nav { px(68.0) } else { px(110.0) };
    for (idx, (label, target_path)) in segments.into_iter().enumerate().skip(skip_count) {
        let is_last = idx + 1 == seg_count;
        let click_path = target_path.clone();
        crumb_row = crumb_row.child(
            div()
                .id((
                    if side == PanelSide::Left {
                        "crumb-l"
                    } else {
                        "crumb-r"
                    },
                    idx,
                ))
                .when(!is_last, |d| d.flex_none())
                .when(is_last, |d| d.min_w_0().flex_shrink(1.0))
                .px_1()
                .h(px(20.0))
                .flex()
                .items_center()
                .rounded(px(4.0))
                .text_xs()
                .cursor_pointer()
                .text_color(if is_last {
                    theme.foreground
                } else {
                    theme.secondary_foreground
                })
                .when(is_last, |d| d.font_weight(gpui_kit::FontWeight::MEDIUM))
                .hover(|s| s.bg(theme.secondary_hover).text_color(theme.foreground))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        if !is_synthetic_100k {
                            this.navigate_side_to(side, click_path.clone(), window, cx);
                        }
                    }),
                )
                .child(
                    div()
                        .min_w_0()
                        .when(!is_last, |d| d.max_w(parent_max_w))
                        .truncate()
                        .child(label),
                ),
        );
        if !is_last {
            crumb_row = crumb_row.child(
                div().flex_none().flex().items_center().child(
                    Icon::new(LucideIcon::ChevronRight)
                        .xsmall()
                        .text_color(theme.muted_foreground),
                ),
            );
        }
    }

    h_flex()
        .id(("breadcrumb-shell", side_ix))
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .h(px(26.0))
        .px_1p5()
        .gap_1()
        .items_center()
        .rounded(px(6.0))
        .bg(theme.background)
        .border_1()
        .border_color(theme.border)
        .cursor_text()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, window, cx| {
                this.begin_path_edit(side, window, cx);
            }),
        )
        .child(crumb_row)
        .child(
            div()
                .id(("breadcrumb-edit-btn", side_ix))
                .flex()
                .items_center()
                .justify_center()
                .size(px(20.0))
                .rounded(px(4.0))
                .cursor_pointer()
                .hover(|s| s.bg(theme.secondary_hover))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.begin_path_edit(side, window, cx);
                    }),
                )
                .child(
                    Icon::new(LucideIcon::Pencil)
                        .xsmall()
                        .text_color(theme.muted_foreground),
                ),
        )
        .into_any_element()
}

/// Renders the Directory Hotlist or Directory History modal.
pub(crate) fn render_nav_overlay(
    overlay: &NavOverlayState,
    hotlist: &[HotlistEntry],
    history: &[PathBuf],
    locale: Locale,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let mono_font = cx.theme().mono_font_family.clone();
    let kind = overlay.kind;
    let cursor = overlay.cursor;
    let scroll = overlay.scroll_handle.clone();
    let entity = cx.entity();

    let (title, icon, count) = match kind {
        NavOverlayKind::Hotlist => (
            match locale {
                Locale::ZhCn => format!(
                    "目录收藏热表 ({})",
                    command_shortcut(CommandId::DIRECTORY_HOTLIST).unwrap_or("Ctrl+D")
                ),
                Locale::EnUs => format!(
                    "Directory Hotlist ({})",
                    command_shortcut(CommandId::DIRECTORY_HOTLIST).unwrap_or("Ctrl+D")
                ),
            },
            LucideIcon::Star,
            hotlist.len(),
        ),
        NavOverlayKind::History => (
            match locale {
                Locale::ZhCn => format!(
                    "访问历史记录 ({})",
                    command_shortcut(CommandId::DIRECTORY_HISTORY).unwrap_or("Alt+Down")
                ),
                Locale::EnUs => format!(
                    "Directory History ({})",
                    command_shortcut(CommandId::DIRECTORY_HISTORY).unwrap_or("Alt+Down")
                ),
            },
            LucideIcon::Clock,
            history.len(),
        ),
    };

    let list_body: AnyElement = if count == 0 {
        div()
            .h(px(140.0))
            .flex()
            .items_center()
            .justify_center()
            .text_xs()
            .text_color(theme.muted_foreground)
            .child(match kind {
                NavOverlayKind::Hotlist => tr(
                    locale,
                    "暂无收藏目录，可点击右上角“添加当前目录”",
                    "No favorite folders yet — click \"Add Current Dir\" above",
                ),
                NavOverlayKind::History => tr(
                    locale,
                    "当前尚无历史跳转记录",
                    "No visited folder history yet",
                ),
            })
            .into_any_element()
    } else {
        let list = uniform_list("nav-overlay-list", count, move |range, _, cx| {
            let theme = cx.theme().colors;
            let mono = cx.theme().mono_font_family.clone();
            let ws = entity.read(cx);
            let hotlist_snap = ws.hotlist_entries();
            let history_snap = ws.active_history_entries();

            range
                .filter_map(|ix| {
                    let is_sel = ix == cursor;
                    let click_ent = entity.clone();
                    let del_ent = entity.clone();

                    let (primary, secondary, is_hotlist) = match kind {
                        NavOverlayKind::Hotlist => {
                            let item = hotlist_snap.get(ix)?;
                            let display_label = match (item.label.as_str(), locale) {
                                ("用户主目录 (Home)", Locale::ZhCn) => {
                                    "用户主目录".to_string()
                                }
                                ("用户主目录 (Home)", Locale::EnUs) => "Home".to_string(),
                                ("桌面 (Desktop)", Locale::ZhCn) => "桌面".to_string(),
                                ("桌面 (Desktop)", Locale::EnUs) => "Desktop".to_string(),
                                ("下载 (Downloads)", Locale::ZhCn) => "下载".to_string(),
                                ("下载 (Downloads)", Locale::EnUs) => "Downloads".to_string(),
                                ("文档 (Documents)", Locale::ZhCn) => "文档".to_string(),
                                ("文档 (Documents)", Locale::EnUs) => "Documents".to_string(),
                                _ => item.label.clone(),
                            };
                            (
                                display_label,
                                item.path.to_string_lossy().into_owned(),
                                true,
                            )
                        }
                        NavOverlayKind::History => {
                            let p = history_snap.get(ix)?;
                            let title = p
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .filter(|s| !s.is_empty())
                                .unwrap_or_else(|| p.to_string_lossy().into_owned());
                            (title, p.to_string_lossy().into_owned(), false)
                        }
                    };

                    Some(
                        div()
                            .id(("nav-overlay-row", ix))
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .h(px(42.0))
                            .px_3()
                            .rounded(px(6.0))
                            .bg(if is_sel {
                                theme.selection
                            } else {
                                gpui_kit::transparent_black()
                            })
                            .hover(|s| s.bg(theme.table_hover))
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                click_ent.update(cx, |ws, cx| {
                                    ws.activate_nav_overlay_index(ix, window, cx);
                                });
                            })
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                                            .text_color(theme.foreground)
                                            .truncate()
                                            .child(primary),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_family(mono.clone())
                                            .text_color(theme.muted_foreground)
                                            .truncate()
                                            .child(secondary),
                                    ),
                            )
                            .when(is_hotlist, |el| {
                                el.child(
                                    div()
                                        .id(("hotlist-del", ix))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .size(px(22.0))
                                        .rounded(px(4.0))
                                        .hover(|s| s.bg(theme.secondary_hover))
                                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                            cx.stop_propagation();
                                            del_ent.update(cx, |ws, cx| {
                                                ws.remove_hotlist_index(ix, cx);
                                            });
                                        })
                                        .child(
                                            Icon::new(LucideIcon::Trash)
                                                .xsmall()
                                                .text_color(theme.muted_foreground),
                                        ),
                                )
                            }),
                    )
                })
                .collect()
        })
        .size_full()
        .track_scroll(&scroll);

        div()
            .h(px(300.0))
            .w_full()
            .relative()
            .child(list)
            .child(Scrollbar::vertical(&scroll))
            .into_any_element()
    };

    div()
        .id("nav-overlay-backdrop")
        .key_context("SlufyNavOverlay")
        .track_focus(&overlay.focus_handle)
        .absolute()
        .inset_0()
        .bg(theme.overlay)
        .flex()
        .items_start()
        .justify_center()
        .pt(px(84.0))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, window, cx| {
                this.close_nav_overlay(window, cx);
            }),
        )
        .child(
            v_flex()
                .id("nav-overlay-card")
                .w(px(580.0))
                .p_3()
                .gap_2p5()
                .rounded(px(12.0))
                .bg(theme.popover)
                .border_1()
                .border_color(theme.border)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .pb_2()
                        .border_b_1()
                        .border_color(theme.border)
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .child(Icon::new(icon).small().text_color(theme.blue))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(theme.foreground)
                                        .child(title),
                                ),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1p5()
                                .when(kind == NavOverlayKind::Hotlist, |el| {
                                    el.child(
                                        Button::new("hotlist-add-cur")
                                            .tab_stop(false)
                                            .xsmall()
                                            .primary()
                                            .icon(LucideIcon::Plus)
                                            .label(tr(locale, "添加当前目录", "Add Current Dir"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.add_active_dir_to_hotlist(cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("hotlist-import-ini")
                                            .tab_stop(false)
                                            .xsmall()
                                            .secondary()
                                            .label(tr(
                                                locale,
                                                "导入 wincmd.ini",
                                                "Import wincmd.ini",
                                            ))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.import_default_wincmd_ini(window, cx);
                                            })),
                                    )
                                })
                                .child(
                                    Button::new("nav-overlay-close")
                                        .tab_stop(false)
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIcon::X)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.close_nav_overlay(window, cx);
                                        })),
                                ),
                        ),
                )
                .child(list_body)
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .pt_1p5()
                        .border_t_1()
                        .border_color(theme.border)
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(match locale {
                            Locale::ZhCn => format!("共 {count} 条目录记录"),
                            Locale::EnUs => format!("{count} folder entry(ies)"),
                        })
                        .child(div().font_family(mono_font).child(match locale {
                            Locale::ZhCn => format!(
                                "↑/↓ 选择 · {} 跳转 · {} 关闭",
                                ShortcutPlatform::current().enter_key(),
                                ShortcutPlatform::current().esc_key()
                            ),
                            Locale::EnUs => format!(
                                "↑/↓ Select · {} Open · {} Close",
                                ShortcutPlatform::current().enter_key(),
                                ShortcutPlatform::current().esc_key()
                            ),
                        })),
                ),
        )
        .into_any_element()
}

/// Renders the compact bottom shell command bar with macro expansion support.
pub(crate) fn render_command_bar(
    active_dir: &std::path::Path,
    cmdline_input: &gpui_kit::Entity<InputState>,
    insert_label: &'static str,
    run_label: &'static str,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let mono_font = cx.theme().mono_font_family.clone();
    let prompt_label = format!(
        "{}>",
        active_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| active_dir.to_string_lossy().into_owned())
    );

    h_flex()
        .h(px(32.0))
        .px_3()
        .gap_2()
        .items_center()
        .bg(theme.tab_bar)
        .border_t_1()
        .border_color(theme.border)
        .child(
            h_flex()
                .items_center()
                .gap_1p5()
                .flex_none()
                .max_w(px(200.0))
                .child(
                    Icon::new(LucideIcon::Terminal)
                        .xsmall()
                        .text_color(theme.blue),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family(mono_font)
                        .text_color(theme.secondary_foreground)
                        .truncate()
                        .child(prompt_label),
                ),
        )
        .child(
            div()
                .key_context("SlufyCmdLine")
                .flex_1()
                .min_w(px(160.0))
                .child(Input::new(cmdline_input).xsmall()),
        )
        .child(
            Button::new("cmdline-insert-name")
                .tab_stop(false)
                .xsmall()
                .ghost()
                .label(insert_label)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.execute_command(CommandId::INSERT_FILENAME_CMDLINE, window, cx);
                })),
        )
        .child(
            Kbd::label(
                command_shortcut(CommandId::INSERT_FILENAME_CMDLINE).unwrap_or("Ctrl+Enter"),
            )
            .outline(),
        )
        .child(
            Button::new("cmdline-run-btn")
                .tab_stop(false)
                .xsmall()
                .secondary()
                .icon(LucideIcon::Play)
                .label(run_label)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.run_cmdline_input(window, cx);
                })),
        )
        .into_any_element()
}
