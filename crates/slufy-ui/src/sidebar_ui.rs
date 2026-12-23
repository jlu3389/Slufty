use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    Styled as _,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        scroll::Scrollbar,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px, uniform_list,
};
use slufy_config::HotlistEntry;
use slufy_core::format_count;
use slufy_i18n::{Locale, tr};

use crate::workspace::SlufyWorkspace;

pub(crate) fn localize_hotlist_label(item: &HotlistEntry, locale: Locale) -> String {
    match (item.label.as_str(), locale) {
        ("用户主目录 (Home)", Locale::ZhCn) => "用户主目录".to_string(),
        ("用户主目录 (Home)", Locale::EnUs) => "Home".to_string(),
        ("桌面 (Desktop)", Locale::ZhCn) => "桌面".to_string(),
        ("桌面 (Desktop)", Locale::EnUs) => "Desktop".to_string(),
        ("下载 (Downloads)", Locale::ZhCn) => "下载".to_string(),
        ("下载 (Downloads)", Locale::EnUs) => "Downloads".to_string(),
        ("文档 (Documents)", Locale::ZhCn) => "文档".to_string(),
        ("文档 (Documents)", Locale::EnUs) => "Documents".to_string(),
        _ => item.label.clone(),
    }
}

/// Layer 2: Collapsible Unified Left Sidebar (`w(px(212.0))`), replacing the old
/// full-width volume bar and consolidating Favorites, Drives & Volumes, Remote Sites,
/// and the optional Directory Tree into a single quiet navigation rail.
pub(crate) fn render_unified_sidebar(
    ws: &SlufyWorkspace,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let mono_font = cx.theme().mono_font_family.clone();
    let locale = ws.locale_value();
    let active_dir = ws.active_dir_path().to_path_buf();
    let tree_open = ws.is_dir_tree_open();

    // 1. Favorites (收藏目录)
    let fav_header = h_flex()
        .h(px(28.0))
        .px_2p5()
        .items_center()
        .justify_between()
        .child(
            h_flex()
                .items_center()
                .gap_1p5()
                .child(Icon::new(LucideIcon::Star).xsmall().text_color(theme.blue))
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(theme.muted_foreground)
                        .child(tr(locale, "收藏目录", "Favorites")),
                ),
        )
        .child(
            Button::new("sidebar-fav-add")
                .tab_stop(false)
                .xsmall()
                .ghost()
                .icon(LucideIcon::Plus)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.add_active_dir_to_hotlist(cx);
                })),
        );

    let mut fav_list = v_flex().px_1p5().pb_1p5().gap_0p5();
    let hotlist = &ws.config_ref().hotlist;
    let max_favs = if tree_open { 5 } else { 8 };
    if hotlist.is_empty() {
        fav_list = fav_list.child(
            div()
                .px_2()
                .py_1()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(tr(locale, "点击 + 收藏当前目录", "Click + to bookmark")),
        );
    } else {
        for (ix, item) in hotlist.iter().take(max_favs).enumerate() {
            let is_current = active_dir == item.path;
            let target_path = item.path.clone();
            let target_opp = item.target_path.clone();
            let label = localize_hotlist_label(item, locale);
            fav_list = fav_list.child(
                h_flex()
                    .id(("sidebar-fav", ix))
                    .relative()
                    .w_full()
                    .h(px(24.0))
                    .px_2()
                    .gap_1p5()
                    .items_center()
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
                            let side = this.active_side_value();
                            this.navigate_side_to(side, target_path.clone(), window, cx);
                            if let Some(opp_dir) = target_opp.as_ref().filter(|p| p.is_dir()) {
                                this.navigate_side_to(side.opposite(), opp_dir.clone(), window, cx);
                                this.select_side_focus(side, window, cx);
                            }
                        }),
                    )
                    .when(is_current, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left_0()
                                .top(px(4.0))
                                .bottom(px(4.0))
                                .w(px(3.0))
                                .rounded_r(px(2.0))
                                .bg(theme.blue),
                        )
                    })
                    .child(
                        Icon::new(if is_current {
                            LucideIcon::FolderOpen
                        } else {
                            LucideIcon::Folder
                        })
                        .xsmall()
                        .text_color(if is_current {
                            theme.blue
                        } else {
                            theme.muted_foreground
                        }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(if is_current {
                                theme.foreground
                            } else {
                                theme.secondary_foreground
                            })
                            .when(is_current, |d| d.font_weight(gpui_kit::FontWeight::MEDIUM))
                            .child(label),
                    ),
            );
        }
    }

    // 2. Drives & Volumes (磁盘设备)
    let drives_header = h_flex()
        .h(px(28.0))
        .px_2p5()
        .items_center()
        .justify_between()
        .border_t_1()
        .border_color(theme.border)
        .child(
            h_flex()
                .items_center()
                .gap_1p5()
                .child(
                    Icon::new(LucideIcon::HardDrive)
                        .xsmall()
                        .text_color(theme.blue),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(theme.muted_foreground)
                        .child(tr(locale, "磁盘设备", "Drives & Volumes")),
                ),
        );

    let active_mount = ws
        .volumes_ref()
        .iter()
        .filter(|v| active_dir.starts_with(&v.mount_point))
        .max_by_key(|v| v.mount_point.as_os_str().len())
        .map(|v| v.mount_point.clone());

    let mut drives_list = v_flex().px_1p5().pb_1p5().gap_1();
    let track_w: f32 = 176.0;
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
        let free_label = match locale {
            Locale::ZhCn => format!("{} 可用", ws.format_size_bytes(vol.available_bytes)),
            Locale::EnUs => format!("{} free", ws.format_size_bytes(vol.available_bytes)),
        };

        drives_list = drives_list.child(
            v_flex()
                .id(("sidebar-vol", ix))
                .w_full()
                .px_2()
                .py_1()
                .gap_1()
                .rounded(px(6.0))
                .cursor_pointer()
                .border_1()
                .border_color(if is_current {
                    theme.blue.alpha(0.55)
                } else {
                    gpui_kit::transparent_black()
                })
                .bg(if is_current {
                    theme.background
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
                        let side = this.active_side_value();
                        this.navigate_side_to(side, mount_target.clone(), window, cx);
                    }),
                )
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap_1()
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
                                        .font_weight(if is_current {
                                            gpui_kit::FontWeight::SEMIBOLD
                                        } else {
                                            gpui_kit::FontWeight::MEDIUM
                                        })
                                        .text_color(if is_current {
                                            theme.foreground
                                        } else {
                                            theme.secondary_foreground
                                        })
                                        .truncate()
                                        .child(vol.short_name.clone()),
                                ),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_xs()
                                .font_family(mono_font.clone())
                                .text_color(theme.muted_foreground)
                                .child(free_label),
                        ),
                )
                .child(
                    div()
                        .w(px(track_w))
                        .h(px(4.0))
                        .rounded(px(2.0))
                        .bg(theme.muted)
                        .child(div().w(px(fill_w)).h_full().rounded(px(2.0)).bg(bar_color)),
                ),
        );
    }

    // 3. Remote Sites (远程挂载)
    let active_ftp = ws.active_remote_ftp_host();
    let remote_header = h_flex()
        .h(px(28.0))
        .px_2p5()
        .items_center()
        .justify_between()
        .border_t_1()
        .border_color(theme.border)
        .child(
            h_flex()
                .items_center()
                .gap_1p5()
                .child(Icon::new(LucideIcon::Globe).xsmall().text_color(theme.blue))
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(theme.muted_foreground)
                        .child(tr(locale, "远程挂载", "Remote Sites")),
                ),
        )
        .child(
            Button::new("sidebar-ftp-open")
                .tab_stop(false)
                .xsmall()
                .ghost()
                .icon(LucideIcon::Plus)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_ftp_modal(window, cx);
                })),
        );

    let mut remote_list = v_flex().px_1p5().pb_1p5().gap_0p5();
    let max_remotes = if tree_open { 2 } else { 4 };
    if ws.ftp_profiles_ref().is_empty() && active_ftp.is_none() {
        remote_list = remote_list.child(
            div()
                .px_2()
                .py_1()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(tr(locale, "暂无远程站点", "No remote sites")),
        );
    }
    if let Some((connected_host, connected_port)) = &active_ftp {
        let matched_known = ws
            .ftp_profiles_ref()
            .iter()
            .any(|p| p.host == *connected_host && p.port == *connected_port);
        if !matched_known {
            remote_list = remote_list.child(
                h_flex()
                    .w_full()
                    .h(px(24.0))
                    .px_2()
                    .gap_1p5()
                    .items_center()
                    .rounded(px(6.0))
                    .bg(theme.list_active)
                    .child(div().size(px(6.0)).rounded(px(3.0)).bg(theme.success))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child(format!("{connected_host}:{connected_port}")),
                    ),
            );
        }
    }
    for (ix, profile) in ws.ftp_profiles_ref().iter().take(max_remotes).enumerate() {
        let is_connected = active_ftp
            .as_ref()
            .is_some_and(|(h, p)| *h == profile.host && *p == profile.port);
        let title = profile.display_name(locale.is_en()).to_string();
        remote_list = remote_list.child(
            h_flex()
                .id(("sidebar-ftp-item", ix))
                .w_full()
                .h(px(24.0))
                .px_2()
                .gap_1p5()
                .items_center()
                .rounded(px(6.0))
                .cursor_pointer()
                .bg(if is_connected {
                    theme.list_active
                } else {
                    gpui_kit::transparent_black()
                })
                .hover(|s| {
                    if is_connected {
                        s
                    } else {
                        s.bg(theme.list_hover)
                    }
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.open_ftp_modal_for_profile(ix, window, cx);
                    }),
                )
                .child(
                    div()
                        .flex_none()
                        .size(px(6.0))
                        .rounded(px(3.0))
                        .bg(if is_connected {
                            theme.success
                        } else {
                            theme.muted_foreground.alpha(0.45)
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .text_color(if is_connected {
                            theme.foreground
                        } else {
                            theme.secondary_foreground
                        })
                        .when(is_connected, |d| {
                            d.font_weight(gpui_kit::FontWeight::MEDIUM)
                        })
                        .child(title),
                ),
        );
    }

    // 4. Integrated Directory Tree (目录树)
    let tree_header = h_flex()
        .h(px(28.0))
        .px_2p5()
        .items_center()
        .justify_between()
        .border_t_1()
        .border_color(theme.border)
        .child(
            h_flex()
                .id("sidebar-tree-toggle")
                .flex_1()
                .min_w_0()
                .items_center()
                .gap_1()
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.toggle_dir_tree(window, cx);
                    }),
                )
                .child(
                    Icon::new(if tree_open {
                        LucideIcon::ChevronDown
                    } else {
                        LucideIcon::ChevronRight
                    })
                    .xsmall()
                    .text_color(theme.muted_foreground),
                )
                .child(
                    Icon::new(LucideIcon::FolderTree)
                        .xsmall()
                        .text_color(theme.blue),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(theme.muted_foreground)
                        .truncate()
                        .child(tr(locale, "目录树", "Directory Tree")),
                ),
        )
        .when(tree_open, |el| {
            el.child(
                Button::new("sidebar-tree-refresh")
                    .tab_stop(false)
                    .xsmall()
                    .ghost()
                    .icon(LucideIcon::RefreshCw)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.refresh_dir_tree(cx);
                    })),
            )
        });

    let tree_region: Option<AnyElement> = if tree_open && let Some(tree) = ws.dir_tree_ref() {
        let total = tree.visible_nodes.len();
        let entity = cx.entity();
        let active_dir_for_tree = active_dir.clone();
        let scroll = ws.dir_tree_scroll_ref().clone();
        let list = uniform_list("slufy-sidebar-dir-tree", total, move |range, _, cx| {
            let ws = entity.read(cx);
            let theme = cx.theme();
            let Some(tree_state) = ws.dir_tree_ref() else {
                return Vec::new();
            };
            range
                .map(|ix| {
                    let node = &tree_state.visible_nodes[ix];
                    let is_active = node.path == active_dir_for_tree;
                    let path_toggle = node.path.clone();
                    let path_nav = node.path.clone();
                    let ent_nav = entity.clone();
                    let ent_toggle = entity.clone();
                    let indent = (node.depth as f32) * 12.0 + 8.0;

                    h_flex()
                        .id(("sidebar-tree-node", ix))
                        .w_full()
                        .h(px(24.0))
                        .pl(px(indent))
                        .pr_2()
                        .gap_1()
                        .items_center()
                        .cursor_pointer()
                        .bg(if is_active {
                            theme.list_active
                        } else {
                            theme.transparent
                        })
                        .hover(|s| {
                            s.bg(if is_active {
                                theme.list_active
                            } else {
                                theme.list_hover
                            })
                        })
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            let p = path_nav.clone();
                            ent_nav.update(cx, |this, cx| {
                                this.navigate_from_dir_tree(p, window, cx);
                            });
                        })
                        .child(
                            div()
                                .id(("sidebar-tree-chevron", ix))
                                .flex_none()
                                .size(px(14.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(3.0))
                                .hover(|s| s.bg(theme.secondary_hover))
                                .when(node.has_children, |d| {
                                    d.on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                        cx.stop_propagation();
                                        let p = path_toggle.clone();
                                        ent_toggle.update(cx, |this, cx| {
                                            this.toggle_dir_tree_node(&p, cx);
                                        });
                                    })
                                    .child(
                                        Icon::new(if node.expanded {
                                            LucideIcon::ChevronDown
                                        } else {
                                            LucideIcon::ChevronRight
                                        })
                                        .xsmall()
                                        .text_color(theme.muted_foreground),
                                    )
                                }),
                        )
                        .child(
                            Icon::new(if node.expanded || is_active {
                                LucideIcon::FolderOpen
                            } else {
                                LucideIcon::Folder
                            })
                            .xsmall()
                            .text_color(if is_active {
                                theme.blue
                            } else {
                                theme.yellow
                            }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .text_color(if is_active {
                                    theme.foreground
                                } else {
                                    theme.secondary_foreground
                                })
                                .when(is_active, |d| d.font_weight(gpui_kit::FontWeight::MEDIUM))
                                .child(node.name.clone()),
                        )
                })
                .collect()
        })
        .size_full()
        .track_scroll(&scroll);

        Some(
            v_flex()
                .flex_1()
                .min_h(px(100.0))
                .w_full()
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .relative()
                        .child(list)
                        .child(Scrollbar::vertical(ws.dir_tree_scroll_ref())),
                )
                .child(
                    h_flex()
                        .h(px(22.0))
                        .px_2p5()
                        .items_center()
                        .border_t_1()
                        .border_color(theme.border)
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(match locale {
                            Locale::ZhCn => format!("{} 个目录节点", format_count(total)),
                            Locale::EnUs => format!("{} folder(s)", format_count(total)),
                        }),
                )
                .into_any_element(),
        )
    } else {
        None
    };

    v_flex()
        .id("slufy-unified-sidebar")
        .w(px(212.0))
        .flex_none()
        .h_full()
        .overflow_hidden()
        .bg(theme.tab_bar)
        .border_r_1()
        .border_color(theme.border)
        .child(
            v_flex()
                .when(!tree_open, |d| d.flex_1())
                .when(tree_open, |d| d.flex_none())
                .min_h_0()
                .overflow_hidden()
                .child(fav_header)
                .child(fav_list)
                .child(drives_header)
                .child(drives_list)
                .child(remote_header)
                .child(remote_list),
        )
        .child(tree_header)
        .children(tree_region)
        .into_any_element()
}
