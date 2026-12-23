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

use crate::{sidebar_ui::localize_hotlist_label, workspace::SlufyWorkspace};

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

/// Compact Drive Switcher Pill (`C: ▾` / `I: ▾` / `/ ▾`) placed at the left of each pane's
/// path/breadcrumb bar. Clicking opens the lightweight anchored Drive Popover below.
pub(crate) fn render_drive_pill(
    side: PanelSide,
    short_label: &str,
    is_open: bool,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let side_ix = if side == PanelSide::Left { 0usize } else { 1 };

    h_flex()
        .id(("drive-pill", side_ix))
        .flex_none()
        .h(px(26.0))
        .px_2()
        .gap_1()
        .items_center()
        .rounded(px(6.0))
        .bg(theme.background)
        .border_1()
        .border_color(if is_open { theme.blue } else { theme.border })
        .cursor_pointer()
        .hover(|s| s.border_color(theme.blue).bg(theme.secondary_hover))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.toggle_drive_popover(side, window, cx);
            }),
        )
        .child(
            Icon::new(LucideIcon::HardDrive)
                .xsmall()
                .text_color(if is_open {
                    theme.blue
                } else {
                    theme.muted_foreground
                }),
        )
        .child(
            div()
                .text_xs()
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .text_color(theme.foreground)
                .child(short_label.to_string()),
        )
        .child(
            Icon::new(LucideIcon::ChevronDown)
                .xsmall()
                .text_color(theme.muted_foreground),
        )
        .into_any_element()
}

/// Anchored Drive Switcher Popover rendered directly below the target pane's navigation bar,
/// using a transparent click-away catcher instead of a dark full-window backdrop.
pub(crate) fn render_drive_popover(
    ws: &SlufyWorkspace,
    side: PanelSide,
    top_px: f32,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let mono_font = cx.theme().mono_font_family.clone();
    let locale = ws.locale_value();
    let pane_dir = ws.pane_current_dir(side);
    let active_mount = ws
        .volumes_ref()
        .iter()
        .filter(|v| pane_dir.starts_with(&v.mount_point))
        .max_by_key(|v| v.mount_point.as_os_str().len())
        .map(|v| v.mount_point.clone());

    let mut rows = v_flex().gap_1();
    let track_w: f32 = 240.0;
    for (ix, vol) in ws.volumes_ref().iter().enumerate() {
        let is_current = active_mount.as_ref().is_some_and(|m| m == &vol.mount_point);
        let mount_target = vol.mount_point.clone();
        let ratio = vol.used_ratio();
        let fill_w = (track_w * ratio).round().clamp(3.0, track_w);
        let bar_color = if ratio > 0.90 {
            theme.warning
        } else if is_current {
            theme.blue
        } else {
            theme.secondary_foreground.alpha(0.55)
        };
        let cap_text = match locale {
            Locale::ZhCn => format!(
                "{} 可用 / {}",
                ws.format_size_bytes(vol.available_bytes),
                ws.format_size_bytes(vol.total_bytes)
            ),
            Locale::EnUs => format!(
                "{} free / {}",
                ws.format_size_bytes(vol.available_bytes),
                ws.format_size_bytes(vol.total_bytes)
            ),
        };

        rows = rows.child(
            v_flex()
                .id(("drive-pop-item", ix))
                .w_full()
                .px_2p5()
                .py_1p5()
                .gap_1()
                .rounded(px(6.0))
                .cursor_pointer()
                .bg(if is_current {
                    theme.list_active
                } else {
                    gpui_kit::transparent_black()
                })
                .hover(|s| {
                    if is_current {
                        s
                    } else {
                        s.bg(theme.list_hover)
                    }
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.close_drive_popover(window, cx);
                        this.navigate_side_to(side, mount_target.clone(), window, cx);
                    }),
                )
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1p5()
                                .min_w_0()
                                .child(Icon::new(LucideIcon::HardDrive).xsmall().text_color(
                                    if is_current {
                                        theme.blue
                                    } else {
                                        theme.muted_foreground
                                    },
                                ))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(theme.foreground)
                                        .truncate()
                                        .child(vol.display_name.clone()),
                                ),
                        )
                        .when(is_current, |d| {
                            d.child(Icon::new(LucideIcon::Check).xsmall().text_color(theme.blue))
                        }),
                )
                .child(
                    div()
                        .w(px(track_w))
                        .h(px(4.0))
                        .rounded(px(2.0))
                        .bg(theme.muted)
                        .child(div().w(px(fill_w)).h_full().rounded(px(2.0)).bg(bar_color)),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family(mono_font.clone())
                        .text_color(theme.muted_foreground)
                        .child(cap_text),
                ),
        );
    }

    let card = v_flex()
        .id("drive-popover-card")
        .w(px(268.0))
        .p_2()
        .gap_1p5()
        .rounded(px(10.0))
        .bg(theme.popover)
        .border_1()
        .border_color(theme.blue.alpha(0.55))
        .shadow_lg()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            h_flex()
                .px_1p5()
                .pb_1()
                .items_center()
                .justify_between()
                .border_b_1()
                .border_color(theme.border)
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(theme.muted_foreground)
                        .child(tr(locale, "切换磁盘卷", "Switch Drive / Volume")),
                ),
        )
        .child(rows);

    render_anchored_pane_layer(
        "drive-popover-catcher",
        ws.is_unified_sidebar_open(),
        ws.is_vertical_split(),
        side,
        top_px,
        card.into_any_element(),
        cx.listener(|this, _, window, cx| {
            this.close_drive_popover(window, cx);
        }),
    )
}

#[allow(clippy::too_many_arguments)]
fn render_anchored_pane_layer(
    catcher_id: &'static str,
    sidebar_open: bool,
    vertical_split: bool,
    target_side: PanelSide,
    top_px: f32,
    card: AnyElement,
    on_dismiss: impl Fn(&gpui_kit::MouseDownEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    let mut row = h_flex().w_full().items_start().pt(px(top_px));
    if sidebar_open {
        row = row.child(div().w(px(212.0)).flex_none());
    }
    if vertical_split || target_side == PanelSide::Left {
        row = row
            .child(div().flex_1().min_w_0().pl_3().child(card))
            .child(div().flex_1().min_w_0());
    } else {
        row = row
            .child(div().flex_1().min_w_0())
            .child(div().flex_1().min_w_0().pl_3().child(card));
    }

    div()
        .id(catcher_id)
        .absolute()
        .inset_0()
        .bg(gpui_kit::transparent_black())
        .on_mouse_down(MouseButton::Left, on_dismiss)
        .child(row)
        .into_any_element()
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

    let max_visible = if compact_nav { 1 } else { 3 };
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

    let parent_max_w = if compact_nav { px(64.0) } else { px(100.0) };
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

/// Renders the Directory Hotlist (`Ctrl+D`) or Directory History (`Alt+Down`) as an anchored
/// popover card positioned directly below the active pane's top header, with a transparent
/// click-away catcher instead of a full-window dark modal backdrop.
pub(crate) fn render_nav_overlay(
    ws: &SlufyWorkspace,
    overlay: &NavOverlayState,
    hotlist: &[HotlistEntry],
    history: &[PathBuf],
    top_px: f32,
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
        NavOverlayKind::Hotlist => {
            let key = ws
                .effective_shortcut_label(CommandId::DIRECTORY_HOTLIST)
                .unwrap_or_else(|| "Ctrl+D".to_string());
            (
                match locale {
                    Locale::ZhCn => format!("目录收藏热表 ({key})"),
                    Locale::EnUs => format!("Directory Hotlist ({key})"),
                },
                LucideIcon::Star,
                hotlist.len(),
            )
        }
        NavOverlayKind::History => {
            let key = ws
                .effective_shortcut_label(CommandId::DIRECTORY_HISTORY)
                .unwrap_or_else(|| "Alt+Down".to_string());
            (
                match locale {
                    Locale::ZhCn => format!("访问历史记录 ({key})"),
                    Locale::EnUs => format!("Directory History ({key})"),
                },
                LucideIcon::Clock,
                history.len(),
            )
        }
    };

    let list_body: AnyElement = if count == 0 {
        div()
            .h(px(120.0))
            .flex()
            .items_center()
            .justify_center()
            .text_xs()
            .text_color(theme.muted_foreground)
            .child(match kind {
                NavOverlayKind::Hotlist => tr(
                    locale,
                    "暂无收藏目录，可点击右上角“收藏当前”",
                    "No favorite folders yet — click \"Bookmark\" above",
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
                            (
                                localize_hotlist_label(item, locale),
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
                            .h(px(38.0))
                            .px_2p5()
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
            .h(px(248.0))
            .w_full()
            .relative()
            .child(list)
            .child(Scrollbar::vertical(&scroll))
            .into_any_element()
    };

    let card = v_flex()
        .id("nav-overlay-card")
        .key_context("SlufyNavOverlay")
        .track_focus(&overlay.focus_handle)
        .w(px(440.0))
        .max_w_full()
        .p_2p5()
        .gap_2()
        .rounded(px(10.0))
        .bg(theme.popover)
        .border_1()
        .border_color(theme.blue.alpha(0.55))
        .shadow_lg()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            h_flex()
                .items_center()
                .justify_between()
                .pb_1p5()
                .border_b_1()
                .border_color(theme.border)
                .child(
                    h_flex()
                        .items_center()
                        .gap_1p5()
                        .min_w_0()
                        .child(Icon::new(icon).xsmall().text_color(theme.blue))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(theme.foreground)
                                .truncate()
                                .child(title),
                        ),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap_1()
                        .when(kind == NavOverlayKind::Hotlist, |el| {
                            el.child(
                                Button::new("hotlist-add-cur")
                                    .tab_stop(false)
                                    .xsmall()
                                    .primary()
                                    .icon(LucideIcon::Plus)
                                    .label(tr(locale, "收藏当前", "Bookmark"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.add_active_dir_to_hotlist(cx);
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
                .pt_1()
                .border_t_1()
                .border_color(theme.border)
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(match locale {
                    Locale::ZhCn => format!("共 {count} 项"),
                    Locale::EnUs => format!("{count} item(s)"),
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
        );

    render_anchored_pane_layer(
        "nav-overlay-backdrop",
        ws.is_unified_sidebar_open(),
        ws.is_vertical_split(),
        ws.active_side_value(),
        top_px,
        card.into_any_element(),
        cx.listener(|this, _, window, cx| {
            this.close_nav_overlay(window, cx);
        }),
    )
}

/// Renders the compact on-demand bottom shell command bar (`Ctrl+\``) with macro expansion.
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
        .id("slufy-command-bar")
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
        .child(
            Button::new("cmdline-close-btn")
                .tab_stop(false)
                .xsmall()
                .ghost()
                .icon(LucideIcon::X)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.close_transient_cmdline(window, cx);
                })),
        )
        .into_any_element()
}
