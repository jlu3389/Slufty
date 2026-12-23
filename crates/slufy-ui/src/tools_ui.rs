use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
};

use gpui_kit::{
    AnyElement, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, MouseButton,
    ObjectFit, ParentElement as _, Styled as _, StyledImage as _, UniformListScrollHandle,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputState},
        scroll::Scrollbar,
        v_flex,
    },
    div, img,
    prelude::FluentBuilder as _,
    px, uniform_list,
};
use slufy_core::{DirEntry, EntryKind, FileCategory, PanelSide, format_bytes, format_count};
use slufy_i18n::{Locale, tr};
use slufy_tools::{
    BinaryDiffResult, ChecksumAlgorithm, ChecksumEntry, DiffRowKind, DirTreeState, DuplicateGroup,
    FileAttrSnapshot, SyncAction, SyncItem, SyncStatus, TextDiffResult,
};

use crate::workspace::SlufyWorkspace;

#[path = "settings_ui.rs"]
pub(crate) mod settings_ui;
pub(crate) use settings_ui::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DiffViewMode {
    Text,
    Binary,
}

pub(crate) struct DiffModalState {
    pub left_path: PathBuf,
    pub right_path: PathBuf,
    pub mode: DiffViewMode,
    pub text_diff: TextDiffResult,
    pub binary_diff: BinaryDiffResult,
    pub scroll: UniformListScrollHandle,
    pub focus_handle: FocusHandle,
}

pub(crate) struct SyncModalState {
    pub left_root: PathBuf,
    pub right_root: PathBuf,
    pub recursive: bool,
    pub asymmetric: bool,
    pub only_diffs: bool,
    pub items: Vec<SyncItem>,
    pub scroll: UniformListScrollHandle,
    pub focus_handle: FocusHandle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChecksumModalTab {
    Checksums,
    Duplicates,
}

pub(crate) struct ChecksumDupsModalState {
    pub tab: ChecksumModalTab,
    pub algo: ChecksumAlgorithm,
    pub entries: Vec<ChecksumEntry>,
    pub scan_root: PathBuf,
    pub duplicates: Vec<DuplicateGroup>,
    pub scroll: UniformListScrollHandle,
    pub focus_handle: FocusHandle,
}

pub(crate) struct AttrsCommentModalState {
    pub snapshot: FileAttrSnapshot,
    pub dir: PathBuf,
    pub file_name: String,
    pub readonly: bool,
    pub comment_input: Entity<InputState>,
    pub focus_handle: FocusHandle,
}

/// Dockable left directory tree sidebar.
pub(crate) fn render_dir_tree_panel(
    tree: &DirTreeState,
    active_dir: &Path,
    scroll: &UniformListScrollHandle,
    locale: Locale,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let total = tree.visible_nodes.len();
    let entity = cx.entity();
    let active_dir_owned = active_dir.to_path_buf();
    let scroll_clone = scroll.clone();

    let list = uniform_list("slufy-dir-tree-list", total, move |range, _, cx| {
        let ws = entity.read(cx);
        let theme = cx.theme();
        let Some(tree_state) = ws.dir_tree_ref() else {
            return Vec::new();
        };
        range
            .map(|ix| {
                let node = &tree_state.visible_nodes[ix];
                let is_active = node.path == active_dir_owned;
                let path_toggle = node.path.clone();
                let path_nav = node.path.clone();
                let ent_nav = entity.clone();
                let ent_toggle = entity.clone();
                let indent = (node.depth as f32) * 14.0 + 8.0;

                h_flex()
                    .id(("dir-tree-node", ix))
                    .w_full()
                    .h(px(26.0))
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
                            .id(("dir-tree-chevron", ix))
                            .flex_none()
                            .size(px(16.0))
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
                                        LucideIcon::ArrowDown
                                    } else {
                                        LucideIcon::ChevronRight
                                    })
                                    .xsmall()
                                    .text_color(theme.muted_foreground),
                                )
                            }),
                    )
                    .child(
                        div().flex_none().flex().items_center().child(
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
                        ),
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
    .track_scroll(&scroll_clone);

    v_flex()
        .id("slufy-dir-tree-sidebar")
        .w(px(230.0))
        .flex_none()
        .h_full()
        .bg(theme.background)
        .border_r_1()
        .border_color(theme.border)
        .child(
            h_flex()
                .h(px(32.0))
                .px_2p5()
                .items_center()
                .justify_between()
                .bg(theme.tab_bar)
                .border_b_1()
                .border_color(theme.border)
                .child(
                    h_flex()
                        .items_center()
                        .gap_1p5()
                        .child(
                            Icon::new(LucideIcon::FolderOpen)
                                .xsmall()
                                .text_color(theme.blue),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child(tr(locale, "目录树", "Directory Tree")),
                        ),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new("dir-tree-refresh")
                                .tab_stop(false)
                                .xsmall()
                                .ghost()
                                .icon(LucideIcon::RefreshCw)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.refresh_dir_tree(cx);
                                })),
                        )
                        .child(
                            Button::new("dir-tree-close")
                                .tab_stop(false)
                                .xsmall()
                                .ghost()
                                .icon(LucideIcon::X)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.toggle_dir_tree(window, cx);
                                })),
                        ),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .relative()
                .child(list)
                .child(Scrollbar::vertical(scroll)),
        )
        .child(
            h_flex()
                .h(px(28.0))
                .px_2p5()
                .items_center()
                .bg(theme.status_bar)
                .border_t_1()
                .border_color(theme.border)
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(match locale {
                    Locale::ZhCn => format!("{} 个目录节点", format_count(total)),
                    Locale::EnUs => format!("{} folder(s)", format_count(total)),
                }),
        )
        .into_any_element()
}

/// Thumbnail Card Grid view for a file pane.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_thumbnail_grid(
    side: PanelSide,
    is_active_pane: bool,
    visible_len: usize,
    scroll_handle: &UniformListScrollHandle,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    const COLS: usize = 3;
    let row_count = visible_len.div_ceil(COLS);
    let entity = cx.entity();
    let scroll_clone = scroll_handle.clone();
    let list_id = if side == PanelSide::Left {
        "left-thumb-grid"
    } else {
        "right-thumb-grid"
    };

    let list = uniform_list(list_id, row_count, move |range, _, cx| {
        let ws = entity.read(cx);
        let theme = cx.theme();
        let mono = theme.mono_font_family.clone();
        let pane = ws.pane_ref(side);
        let tab = pane.panel.tab();
        let cursor = tab.cursor;
        let marked: &HashSet<u32> = &tab.marked;
        let descs: &BTreeMap<String, String> = ws.descriptions_for(side);

        range
            .map(|row_ix| {
                let mut row = h_flex().w_full().h(px(136.0)).px_2().py_1p5().gap_2();
                for col in 0..COLS {
                    let vis_ix = row_ix * COLS + col;
                    if let Some(&entry_ix) = tab.visible_indices.get(vis_ix) {
                        let entry: &DirEntry = &tab.entries[entry_ix as usize];
                        let is_cursor = vis_ix == cursor;
                        let is_marked = marked.contains(&entry_ix);
                        let is_img = entry.category == FileCategory::Image
                            && entry.kind == EntryKind::File
                            && entry.full_path.is_file();
                        let ext_badge = if entry.kind.is_dir_like() {
                            tr(ws.locale_value(), "目录", "DIR").to_string()
                        } else if entry.ext.is_empty() {
                            tr(ws.locale_value(), "文件", "FILE").to_string()
                        } else {
                            entry.ext.to_ascii_uppercase()
                        };
                        let icon = match entry.category {
                            FileCategory::Directory => LucideIcon::Folder,
                            FileCategory::Code => LucideIcon::FileCode,
                            FileCategory::Archive => LucideIcon::FileArchive,
                            FileCategory::Document => LucideIcon::FileText,
                            FileCategory::Image => LucideIcon::Image,
                            FileCategory::Media => LucideIcon::Play,
                            FileCategory::Executable => LucideIcon::Terminal,
                            FileCategory::Generic => LucideIcon::File,
                        };
                        let icon_color = match entry.category {
                            FileCategory::Directory => theme.yellow,
                            FileCategory::Code => theme.blue,
                            FileCategory::Archive => theme.magenta,
                            FileCategory::Image => theme.green,
                            _ => theme.muted_foreground,
                        };
                        let sub_text = if let Some(comment) = descs.get(&entry.name) {
                            comment.clone()
                        } else if entry.kind == EntryKind::ParentDir {
                            tr(ws.locale_value(), "返回上级目录", "Parent Folder").to_string()
                        } else if entry.kind.is_dir_like() {
                            tr(ws.locale_value(), "<目录>", "<DIR>").to_string()
                        } else {
                            format_bytes(entry.size)
                        };

                        let preview: AnyElement = if is_img {
                            img(entry.full_path.clone())
                                .max_w_full()
                                .max_h_full()
                                .object_fit(ObjectFit::Contain)
                                .into_any_element()
                        } else {
                            v_flex()
                                .items_center()
                                .justify_center()
                                .gap_1()
                                .child(Icon::new(icon).large().text_color(icon_color))
                                .child(
                                    div()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded(px(4.0))
                                        .bg(theme.secondary)
                                        .text_xs()
                                        .font_family(mono.clone())
                                        .text_color(theme.muted_foreground)
                                        .child(ext_badge),
                                )
                                .into_any_element()
                        };

                        let border_col = if is_cursor && is_active_pane {
                            theme.blue
                        } else if is_marked {
                            theme.warning
                        } else {
                            theme.border
                        };
                        let card_bg = if is_cursor && is_active_pane {
                            theme.list_active
                        } else {
                            theme.secondary
                        };

                        row = row.child(
                            v_flex()
                                .id((
                                    if side == PanelSide::Left {
                                        "thumb-l"
                                    } else {
                                        "thumb-r"
                                    },
                                    vis_ix,
                                ))
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .rounded(px(8.0))
                                .bg(card_bg)
                                .border_1()
                                .border_color(border_col)
                                .overflow_hidden()
                                .cursor_pointer()
                                .hover(|s| s.border_color(theme.blue))
                                .on_mouse_down(MouseButton::Left, {
                                    let ent = entity.clone();
                                    move |ev: &gpui_kit::MouseDownEvent, window, cx| {
                                        let dbl = ev.click_count >= 2;
                                        ent.update(cx, |this, cx| {
                                            this.select_visible_row_on_side(
                                                side, vis_ix, window, cx,
                                            );
                                            if dbl {
                                                this.activate_focused_entry(window, cx);
                                            }
                                        });
                                    }
                                })
                                .child(
                                    div()
                                        .h(px(74.0))
                                        .w_full()
                                        .bg(theme.background)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .p_1()
                                        .overflow_hidden()
                                        .child(preview),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .px_2()
                                        .py_1()
                                        .justify_center()
                                        .gap_0p5()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                .text_color(if is_marked {
                                                    theme.warning
                                                } else {
                                                    theme.foreground
                                                })
                                                .truncate()
                                                .child(entry.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_family(mono.clone())
                                                .text_color(theme.muted_foreground)
                                                .truncate()
                                                .child(sub_text),
                                        ),
                                ),
                        );
                    } else {
                        row = row.child(div().flex_1().min_w_0());
                    }
                }
                row
            })
            .collect()
    })
    .size_full()
    .track_scroll(&scroll_clone);

    list.into_any_element()
}

/// Side-by-side Text & Binary File Compare modal.
pub(crate) fn render_diff_modal(
    state: &DiffModalState,
    locale: Locale,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let mono = cx.theme().mono_font_family.clone();
    let left_name = state
        .left_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| state.left_path.display().to_string());
    let right_name = state
        .right_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| state.right_path.display().to_string());

    let summary_text = match (state.mode, locale) {
        (DiffViewMode::Text, Locale::ZhCn) => format!(
            "相同 {} 行 · 修改 {} 行 · 新增 +{} · 删除 -{}",
            state.text_diff.equal,
            state.text_diff.modified,
            state.text_diff.added,
            state.text_diff.removed
        ),
        (DiffViewMode::Text, Locale::EnUs) => format!(
            "Equal {} · Modified {} · Added +{} · Deleted -{}",
            state.text_diff.equal,
            state.text_diff.modified,
            state.text_diff.added,
            state.text_diff.removed
        ),
        (DiffViewMode::Binary, Locale::ZhCn) => format!(
            "左侧 {} · 右侧 {} · 差异字节 {} 处",
            format_bytes(state.binary_diff.left_len as u64),
            format_bytes(state.binary_diff.right_len as u64),
            format_count(state.binary_diff.total_diffs)
        ),
        (DiffViewMode::Binary, Locale::EnUs) => format!(
            "Left {} · Right {} · {} byte diff(s)",
            format_bytes(state.binary_diff.left_len as u64),
            format_bytes(state.binary_diff.right_len as u64),
            format_count(state.binary_diff.total_diffs)
        ),
    };

    let row_count = match state.mode {
        DiffViewMode::Text => state.text_diff.rows.len(),
        DiffViewMode::Binary => state.binary_diff.diffs.len(),
    };
    let scroll = state.scroll.clone();
    let entity = cx.entity();
    let mode = state.mode;

    let body_list = uniform_list("diff-modal-rows", row_count, move |range, _, cx| {
        let ws = entity.read(cx);
        let theme = cx.theme();
        let mono = theme.mono_font_family.clone();
        let Some(diff_state) = ws.diff_modal_ref() else {
            return Vec::new();
        };
        match mode {
            DiffViewMode::Text => range
                .map(|ix| {
                    let r = &diff_state.text_diff.rows[ix];
                    let (l_bg, r_bg, marker_col, marker) = match r.kind {
                        DiffRowKind::Equal => (
                            theme.transparent,
                            theme.transparent,
                            theme.muted_foreground,
                            " ",
                        ),
                        DiffRowKind::Delete => (
                            theme.danger.alpha(0.16),
                            theme.transparent,
                            theme.danger,
                            "-",
                        ),
                        DiffRowKind::Insert => {
                            (theme.transparent, theme.green.alpha(0.16), theme.green, "+")
                        }
                        DiffRowKind::Modify => (
                            theme.warning.alpha(0.14),
                            theme.blue.alpha(0.16),
                            theme.warning,
                            "~",
                        ),
                    };
                    let l_no = r
                        .left_line
                        .map(|n| format!("{n:>4}"))
                        .unwrap_or_else(|| "    ".to_string());
                    let r_no = r
                        .right_line
                        .map(|n| format!("{n:>4}"))
                        .unwrap_or_else(|| "    ".to_string());

                    h_flex()
                        .id(("diff-row", ix))
                        .w_full()
                        .h(px(22.0))
                        .font_family(mono.clone())
                        .text_xs()
                        .border_b_1()
                        .border_color(theme.border.alpha(0.35))
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .px_2()
                                .gap_2()
                                .items_center()
                                .bg(l_bg)
                                .border_r_1()
                                .border_color(theme.border)
                                .child(
                                    div()
                                        .w(px(34.0))
                                        .flex_none()
                                        .text_color(theme.muted_foreground)
                                        .child(l_no),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_color(theme.foreground)
                                        .child(r.left_text.clone()),
                                ),
                        )
                        .child(
                            div()
                                .w(px(20.0))
                                .flex_none()
                                .h_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_color(marker_col)
                                .child(marker),
                        )
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .px_2()
                                .gap_2()
                                .items_center()
                                .bg(r_bg)
                                .border_l_1()
                                .border_color(theme.border)
                                .child(
                                    div()
                                        .w(px(34.0))
                                        .flex_none()
                                        .text_color(theme.muted_foreground)
                                        .child(r_no),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_color(theme.foreground)
                                        .child(r.right_text.clone()),
                                ),
                        )
                })
                .collect(),
            DiffViewMode::Binary => range
                .map(|ix| {
                    let b = &diff_state.binary_diff.diffs[ix];
                    let lv = b
                        .left
                        .map(|v| format!("0x{v:02X}"))
                        .unwrap_or_else(|| "EOF".to_string());
                    let rv = b
                        .right
                        .map(|v| format!("0x{v:02X}"))
                        .unwrap_or_else(|| "EOF".to_string());
                    h_flex()
                        .id(("bdiff-row", ix))
                        .w_full()
                        .h(px(24.0))
                        .px_3()
                        .gap_4()
                        .items_center()
                        .font_family(mono.clone())
                        .text_xs()
                        .border_b_1()
                        .border_color(theme.border.alpha(0.35))
                        .child(
                            div()
                                .w(px(120.0))
                                .text_color(theme.blue)
                                .child(format!("0x{:08X}", b.offset)),
                        )
                        .child(
                            div()
                                .w(px(120.0))
                                .text_color(theme.danger)
                                .child(format!("{}: {lv}", tr(locale, "左侧", "Left"))),
                        )
                        .child(
                            div()
                                .w(px(120.0))
                                .text_color(theme.green)
                                .child(format!("{}: {rv}", tr(locale, "右侧", "Right"))),
                        )
                })
                .collect(),
        }
    })
    .size_full()
    .track_scroll(&scroll);

    div()
        .id("diff-modal-backdrop")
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
                this.close_diff_modal(window, cx);
            }),
        )
        .child(
            v_flex()
                .id("diff-modal-card")
                .w(px(940.0))
                .max_w(px(1080.0))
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
                                    Icon::new(LucideIcon::ArrowLeftRight)
                                        .small()
                                        .text_color(theme.blue),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(theme.foreground)
                                        .child(format!(
                                            "{} · {left_name} ↔ {right_name}",
                                            tr(locale, "文件内容比较", "Compare Files")
                                        )),
                                ),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("diff-mode-text")
                                        .tab_stop(false)
                                        .xsmall()
                                        .when(state.mode == DiffViewMode::Text, |b| b.primary())
                                        .when(state.mode != DiffViewMode::Text, |b| b.ghost())
                                        .label(tr(locale, "文本差异", "Text Diff"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.set_diff_mode(DiffViewMode::Text, cx);
                                        })),
                                )
                                .child(
                                    Button::new("diff-mode-bin")
                                        .tab_stop(false)
                                        .xsmall()
                                        .when(state.mode == DiffViewMode::Binary, |b| b.primary())
                                        .when(state.mode != DiffViewMode::Binary, |b| b.ghost())
                                        .label(tr(locale, "二进制字节", "Binary Bytes"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.set_diff_mode(DiffViewMode::Binary, cx);
                                        })),
                                )
                                .child(
                                    Button::new("diff-close-x")
                                        .tab_stop(false)
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIcon::X)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.close_diff_modal(window, cx);
                                        })),
                                ),
                        ),
                )
                .child(
                    h_flex()
                        .px_4()
                        .py_2()
                        .bg(theme.tab_bar)
                        .border_b_1()
                        .border_color(theme.border)
                        .justify_between()
                        .items_center()
                        .text_xs()
                        .child(
                            div()
                                .font_family(mono.clone())
                                .text_color(theme.secondary_foreground)
                                .child(summary_text),
                        )
                        .child(
                            div()
                                .text_color(if state.text_diff.is_identical() {
                                    theme.green
                                } else {
                                    theme.warning
                                })
                                .child(if state.text_diff.is_identical() {
                                    tr(locale, "两文件内容完全一致", "Files are identical")
                                } else {
                                    tr(locale, "检测到差异内容", "Differences detected")
                                }),
                        ),
                )
                .child(
                    div()
                        .h(px(400.0))
                        .w_full()
                        .relative()
                        .bg(theme.background)
                        .child(body_list)
                        .child(Scrollbar::vertical(&state.scroll)),
                )
                .child(
                    h_flex()
                        .px_4()
                        .py_2p5()
                        .items_center()
                        .justify_between()
                        .bg(theme.tab_bar)
                        .border_t_1()
                        .border_color(theme.border)
                        .child(
                            div()
                                .text_xs()
                                .font_family(mono)
                                .text_color(theme.muted_foreground)
                                .truncate()
                                .child(format!(
                                    "{}: {}  |  {}: {}",
                                    tr(locale, "左", "L"),
                                    state.left_path.display(),
                                    tr(locale, "右", "R"),
                                    state.right_path.display()
                                )),
                        )
                        .child(
                            Button::new("diff-close-btn")
                                .tab_stop(false)
                                .small()
                                .primary()
                                .label(tr(locale, "关闭 (Esc)", "Close (Esc)"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_diff_modal(window, cx);
                                })),
                        ),
                ),
        )
        .into_any_element()
}

/// Dual-directory Comparison & Sync modal.
pub(crate) fn render_sync_modal(
    state: &SyncModalState,
    locale: Locale,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let mono = cx.theme().mono_font_family.clone();
    let visible_indices: Vec<usize> = state
        .items
        .iter()
        .enumerate()
        .filter(|(_, item)| !state.only_diffs || item.status != SyncStatus::Equal)
        .map(|(ix, _)| ix)
        .collect();
    let to_right = state
        .items
        .iter()
        .filter(|i| i.action == SyncAction::CopyToRight)
        .count();
    let to_left = state
        .items
        .iter()
        .filter(|i| i.action == SyncAction::CopyToLeft)
        .count();
    let visible_count = visible_indices.len();
    let scroll = state.scroll.clone();
    let entity = cx.entity();

    let list = uniform_list("sync-modal-list", visible_count, move |range, _, cx| {
        let ws = entity.read(cx);
        let theme = cx.theme();
        let mono = theme.mono_font_family.clone();
        let Some(s) = ws.sync_modal_ref() else {
            return Vec::new();
        };
        range
            .map(|row_ix| {
                let real_ix = visible_indices[row_ix];
                let item = &s.items[real_ix];
                let (badge_col, arrow) = match item.action {
                    SyncAction::CopyToRight => {
                        (theme.green, tr(locale, "→ 复制到右侧", "→ Copy Right"))
                    }
                    SyncAction::CopyToLeft => {
                        (theme.blue, tr(locale, "← 复制到左侧", "← Copy Left"))
                    }
                    SyncAction::Skip => (theme.muted_foreground, tr(locale, "· 跳过", "· Skip")),
                };
                let l_sz = item
                    .left_size
                    .map(format_bytes)
                    .unwrap_or_else(|| "—".to_string());
                let r_sz = item
                    .right_size
                    .map(format_bytes)
                    .unwrap_or_else(|| "—".to_string());

                h_flex()
                    .id(("sync-item-row", row_ix))
                    .w_full()
                    .h(px(28.0))
                    .px_3()
                    .gap_2()
                    .items_center()
                    .text_xs()
                    .border_b_1()
                    .border_color(theme.border.alpha(0.35))
                    .cursor_pointer()
                    .hover(|st| st.bg(theme.list_hover))
                    .on_mouse_down(MouseButton::Left, {
                        let ent = entity.clone();
                        move |_, _, cx| {
                            ent.update(cx, |this, cx| {
                                this.cycle_sync_item_action(real_ix, cx);
                            });
                        }
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(theme.foreground)
                            .child(item.rel_path.clone()),
                    )
                    .child(
                        div()
                            .w(px(76.0))
                            .flex_none()
                            .font_family(mono.clone())
                            .text_color(theme.secondary_foreground)
                            .child(l_sz),
                    )
                    .child(
                        div()
                            .w(px(74.0))
                            .flex_none()
                            .text_color(theme.muted_foreground)
                            .child(item.status.label_for(locale.is_en())),
                    )
                    .child(
                        div()
                            .w(px(76.0))
                            .flex_none()
                            .font_family(mono.clone())
                            .text_color(theme.secondary_foreground)
                            .child(r_sz),
                    )
                    .child(
                        div()
                            .w(px(110.0))
                            .flex_none()
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(badge_col)
                            .child(arrow),
                    )
            })
            .collect()
    })
    .size_full()
    .track_scroll(&scroll);

    div()
        .id("sync-modal-backdrop")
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
                this.close_sync_modal(window, cx);
            }),
        )
        .child(
            v_flex()
                .id("sync-modal-card")
                .w(px(860.0))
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
                                    Icon::new(LucideIcon::ArrowRightLeft)
                                        .small()
                                        .text_color(theme.blue),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(theme.foreground)
                                        .child(tr(
                                            locale,
                                            "双目录比较与同步 (cm_FileSync)",
                                            "Compare & Synchronize Directories (cm_FileSync)",
                                        )),
                                ),
                        )
                        .child(
                            Button::new("sync-close-x")
                                .tab_stop(false)
                                .xsmall()
                                .ghost()
                                .icon(LucideIcon::X)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_sync_modal(window, cx);
                                })),
                        ),
                )
                .child(
                    h_flex()
                        .px_4()
                        .py_2()
                        .gap_2()
                        .items_center()
                        .justify_between()
                        .bg(theme.tab_bar)
                        .border_b_1()
                        .border_color(theme.border)
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    Button::new("sync-opt-rec")
                                        .tab_stop(false)
                                        .xsmall()
                                        .when(state.recursive, |b| b.primary())
                                        .when(!state.recursive, |b| b.ghost())
                                        .label(tr(locale, "递归子目录", "Subdirs"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.toggle_sync_option(0, cx);
                                        })),
                                )
                                .child(
                                    Button::new("sync-opt-asym")
                                        .tab_stop(false)
                                        .xsmall()
                                        .when(state.asymmetric, |b| b.primary())
                                        .when(!state.asymmetric, |b| b.ghost())
                                        .label(tr(locale, "单向镜像 (左→右)", "Mirror (L→R)"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.toggle_sync_option(1, cx);
                                        })),
                                )
                                .child(
                                    Button::new("sync-opt-diff")
                                        .tab_stop(false)
                                        .xsmall()
                                        .when(state.only_diffs, |b| b.primary())
                                        .when(!state.only_diffs, |b| b.ghost())
                                        .label(tr(locale, "仅看差异", "Diffs Only"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.toggle_sync_option(2, cx);
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_family(mono)
                                .text_color(theme.muted_foreground)
                                .child(match locale {
                                    Locale::ZhCn => format!(
                                        "共 {} 项 · →右侧 {} · ←左侧 {}",
                                        state.items.len(),
                                        to_right,
                                        to_left
                                    ),
                                    Locale::EnUs => format!(
                                        "{} items · →Right {} · ←Left {}",
                                        state.items.len(),
                                        to_right,
                                        to_left
                                    ),
                                }),
                        ),
                )
                .child(
                    h_flex()
                        .px_3()
                        .h(px(26.0))
                        .gap_2()
                        .items_center()
                        .bg(theme.table_head)
                        .border_b_1()
                        .border_color(theme.border)
                        .text_xs()
                        .text_color(theme.secondary_foreground)
                        .child(div().flex_1().child(tr(
                            locale,
                            "相对路径（点击行可切换同步方向）",
                            "Relative Path (Click row to cycle action)",
                        )))
                        .child(div().w(px(76.0)).flex_none().child(tr(
                            locale,
                            "左侧大小",
                            "Left Size",
                        )))
                        .child(
                            div()
                                .w(px(74.0))
                                .flex_none()
                                .child(tr(locale, "状态", "Status")),
                        )
                        .child(div().w(px(76.0)).flex_none().child(tr(
                            locale,
                            "右侧大小",
                            "Right Size",
                        )))
                        .child(div().w(px(110.0)).flex_none().child(tr(
                            locale,
                            "计划动作",
                            "Action",
                        ))),
                )
                .child(
                    div()
                        .h(px(330.0))
                        .w_full()
                        .relative()
                        .bg(theme.background)
                        .child(list)
                        .child(Scrollbar::vertical(&state.scroll)),
                )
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
                                .truncate()
                                .child(format!(
                                    "{}  ↔  {}",
                                    state.left_root.display(),
                                    state.right_root.display()
                                )),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    Button::new("sync-cancel")
                                        .tab_stop(false)
                                        .small()
                                        .ghost()
                                        .label(tr(locale, "取消", "Cancel"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.close_sync_modal(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("sync-execute")
                                        .tab_stop(false)
                                        .small()
                                        .primary()
                                        .icon(LucideIcon::Check)
                                        .label(tr(locale, "执行同步", "Synchronize"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.execute_sync_modal(window, cx);
                                        })),
                                ),
                        ),
                ),
        )
        .into_any_element()
}

/// Checksum + Duplicate Finder combined modal.
pub(crate) fn render_checksum_dups_modal(
    state: &ChecksumDupsModalState,
    locale: Locale,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let scroll = state.scroll.clone();
    let entity = cx.entity();
    let tab = state.tab;

    let total_wasted: u64 = state.duplicates.iter().map(|g| g.wasted_bytes()).sum();
    let row_count = match tab {
        ChecksumModalTab::Checksums => state.entries.len(),
        ChecksumModalTab::Duplicates => state.duplicates.len(),
    };

    let list = uniform_list("checksum-dups-list", row_count, move |range, _, cx| {
        let ws = entity.read(cx);
        let theme = cx.theme();
        let mono = theme.mono_font_family.clone();
        let Some(m) = ws.checksum_modal_ref() else {
            return Vec::new();
        };
        match tab {
            ChecksumModalTab::Checksums => range
                .map(|ix| {
                    let e = &m.entries[ix];
                    h_flex()
                        .id(("hash-row", ix))
                        .w_full()
                        .h(px(30.0))
                        .px_3()
                        .gap_3()
                        .items_center()
                        .text_xs()
                        .border_b_1()
                        .border_color(theme.border.alpha(0.35))
                        .child(
                            div()
                                .w(px(190.0))
                                .flex_none()
                                .truncate()
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child(e.file_name.clone()),
                        )
                        .child(
                            div()
                                .w(px(72.0))
                                .flex_none()
                                .font_family(mono.clone())
                                .text_color(theme.muted_foreground)
                                .child(format_bytes(e.size)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_family(mono.clone())
                                .text_color(theme.blue)
                                .child(e.digest.clone()),
                        )
                })
                .collect(),
            ChecksumModalTab::Duplicates => range
                .map(|ix| {
                    let g = &m.duplicates[ix];
                    let paths_preview = g
                        .paths
                        .iter()
                        .take(3)
                        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                        .collect::<Vec<_>>()
                        .join(" · ");
                    h_flex()
                        .id(("dup-group-row", ix))
                        .w_full()
                        .h(px(40.0))
                        .px_3()
                        .gap_3()
                        .items_center()
                        .border_b_1()
                        .border_color(theme.border.alpha(0.35))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .text_color(theme.foreground)
                                        .truncate()
                                        .child(match locale {
                                            Locale::ZhCn => {
                                                format!(
                                                    "{} 份重复 · {paths_preview}",
                                                    g.paths.len()
                                                )
                                            }
                                            Locale::EnUs => {
                                                format!(
                                                    "{} copies · {paths_preview}",
                                                    g.paths.len()
                                                )
                                            }
                                        }),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_family(mono.clone())
                                        .text_color(theme.muted_foreground)
                                        .truncate()
                                        .child(format!(
                                            "BLAKE3: {}",
                                            &g.blake3_hex[..g.blake3_hex.len().min(32)]
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .flex_none()
                                .px_2()
                                .py_0p5()
                                .rounded(px(4.0))
                                .bg(theme.warning.alpha(0.18))
                                .text_xs()
                                .font_family(mono.clone())
                                .text_color(theme.warning)
                                .child(match locale {
                                    Locale::ZhCn => {
                                        format!("可省 {}", format_bytes(g.wasted_bytes()))
                                    }
                                    Locale::EnUs => {
                                        format!("Save {}", format_bytes(g.wasted_bytes()))
                                    }
                                }),
                        )
                })
                .collect(),
        }
    })
    .size_full()
    .track_scroll(&scroll);

    div()
        .id("checksum-modal-backdrop")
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
                this.close_checksum_modal(window, cx);
            }),
        )
        .child(
            v_flex()
                .id("checksum-modal-card")
                .w(px(840.0))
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
                                .child(Icon::new(LucideIcon::Binary).small().text_color(theme.blue))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(theme.foreground)
                                        .child(tr(
                                            locale,
                                            "文件哈希校验与重复文件扫描",
                                            "File Checksums & Duplicate Finder",
                                        )),
                                ),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("chk-tab-hash")
                                        .tab_stop(false)
                                        .xsmall()
                                        .when(tab == ChecksumModalTab::Checksums, |b| b.primary())
                                        .when(tab != ChecksumModalTab::Checksums, |b| b.ghost())
                                        .label(tr(locale, "哈希校验", "Checksums"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.set_checksum_tab(ChecksumModalTab::Checksums, cx);
                                        })),
                                )
                                .child(
                                    Button::new("chk-tab-dups")
                                        .tab_stop(false)
                                        .xsmall()
                                        .when(tab == ChecksumModalTab::Duplicates, |b| b.primary())
                                        .when(tab != ChecksumModalTab::Duplicates, |b| b.ghost())
                                        .label(tr(locale, "重复文件查找", "Duplicates"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.set_checksum_tab(ChecksumModalTab::Duplicates, cx);
                                        })),
                                )
                                .child(
                                    Button::new("chk-close-x")
                                        .tab_stop(false)
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIcon::X)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.close_checksum_modal(window, cx);
                                        })),
                                ),
                        ),
                )
                .child(
                    h_flex()
                        .px_4()
                        .py_2()
                        .gap_1p5()
                        .items_center()
                        .justify_between()
                        .bg(theme.tab_bar)
                        .border_b_1()
                        .border_color(theme.border)
                        .child(if tab == ChecksumModalTab::Checksums {
                            let mut row = h_flex().items_center().gap_1();
                            for (i, algo) in ChecksumAlgorithm::ALL.iter().enumerate() {
                                let a = *algo;
                                row = row.child(
                                    Button::new(("chk-algo", i))
                                        .tab_stop(false)
                                        .xsmall()
                                        .when(state.algo == a, |b| b.primary())
                                        .when(state.algo != a, |b| b.ghost())
                                        .label(a.label())
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.recompute_checksums(a, cx);
                                        })),
                                );
                            }
                            row.into_any_element()
                        } else {
                            div()
                                .text_xs()
                                .text_color(theme.secondary_foreground)
                                .child(match locale {
                                    Locale::ZhCn => format!(
                                        "扫描目录: {} · 发现 {} 组重复 · 可释放 {}",
                                        state.scan_root.display(),
                                        state.duplicates.len(),
                                        format_bytes(total_wasted)
                                    ),
                                    Locale::EnUs => format!(
                                        "Folder: {} · {} group(s) · {} reclaimable",
                                        state.scan_root.display(),
                                        state.duplicates.len(),
                                        format_bytes(total_wasted)
                                    ),
                                })
                                .into_any_element()
                        })
                        .child(if tab == ChecksumModalTab::Checksums {
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(match locale {
                                    Locale::ZhCn => {
                                        format!("已计算 {} 个文件", state.entries.len())
                                    }
                                    Locale::EnUs => {
                                        format!("{} file(s) hashed", state.entries.len())
                                    }
                                })
                                .into_any_element()
                        } else {
                            Button::new("chk-rescan-dups")
                                .tab_stop(false)
                                .xsmall()
                                .ghost()
                                .icon(LucideIcon::RefreshCw)
                                .label(tr(locale, "重新扫描", "Rescan"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.rescan_duplicates(cx);
                                }))
                                .into_any_element()
                        }),
                )
                .child(
                    div()
                        .h(px(330.0))
                        .w_full()
                        .relative()
                        .bg(theme.background)
                        .when(row_count == 0, |d| {
                            d.flex().items_center().justify_center().child(
                                div().text_sm().text_color(theme.muted_foreground).child(
                                    if tab == ChecksumModalTab::Checksums {
                                        tr(
                                            locale,
                                            "当前目录没有可校验的文件",
                                            "No files to hash in this folder",
                                        )
                                    } else {
                                        tr(
                                            locale,
                                            "未发现完全相同的重复文件",
                                            "No exact duplicate files found",
                                        )
                                    },
                                ),
                            )
                        })
                        .when(row_count > 0, |d| {
                            d.child(list).child(Scrollbar::vertical(&state.scroll))
                        }),
                )
                .child(
                    h_flex()
                        .px_4()
                        .py_3()
                        .items_center()
                        .justify_between()
                        .bg(theme.tab_bar)
                        .border_t_1()
                        .border_color(theme.border)
                        .child(div().text_xs().text_color(theme.muted_foreground).child(tr(
                            locale,
                            "算法均由纯 Rust 原生流式计算，支持导出标准校验清单",
                            "Native streaming Rust hashing with standard checksum manifest export",
                        )))
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .when(tab == ChecksumModalTab::Checksums, |r| {
                                    r.child(
                                        Button::new("chk-copy-manifest")
                                            .tab_stop(false)
                                            .small()
                                            .ghost()
                                            .icon(LucideIcon::Copy)
                                            .label(tr(locale, "复制校验清单", "Copy Manifest"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.copy_checksum_manifest(cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("chk-save-manifest")
                                            .tab_stop(false)
                                            .small()
                                            .primary()
                                            .icon(LucideIcon::Check)
                                            .label(format!(
                                                "{} .{}",
                                                tr(locale, "导出", "Export"),
                                                state.algo.file_extension()
                                            ))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.save_checksum_manifest(window, cx);
                                            })),
                                    )
                                })
                                .child(
                                    Button::new("chk-close-btn")
                                        .tab_stop(false)
                                        .small()
                                        .ghost()
                                        .label(tr(locale, "关闭", "Close"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.close_checksum_modal(window, cx);
                                        })),
                                ),
                        ),
                ),
        )
        .into_any_element()
}

/// File Attributes & `descript.ion` Comment modal.
pub(crate) fn render_attrs_comment_modal(
    state: &AttrsCommentModalState,
    locale: Locale,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let mono = cx.theme().mono_font_family.clone();

    div()
        .id("attrs-modal-backdrop")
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
                this.close_attrs_modal(window, cx);
            }),
        )
        .child(
            v_flex()
                .id("attrs-modal-card")
                .w(px(540.0))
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
                                .child(Icon::new(LucideIcon::Pencil).small().text_color(theme.blue))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(theme.foreground)
                                        .child(format!(
                                            "{} · {}",
                                            tr(locale, "文件属性与注释", "Attributes & Comment"),
                                            state.file_name
                                        )),
                                ),
                        )
                        .child(
                            Button::new("attrs-close-x")
                                .tab_stop(false)
                                .xsmall()
                                .ghost()
                                .icon(LucideIcon::X)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_attrs_modal(window, cx);
                                })),
                        ),
                )
                .child(
                    v_flex()
                        .p_4()
                        .gap_3()
                        .child(
                            div()
                                .text_xs()
                                .font_family(mono)
                                .text_color(theme.muted_foreground)
                                .truncate()
                                .child(format!(
                                    "{} · {}",
                                    format_bytes(state.snapshot.size),
                                    state.snapshot.path.display()
                                )),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .justify_between()
                                .p_2p5()
                                .rounded(px(6.0))
                                .bg(theme.secondary)
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.foreground)
                                        .child(tr(
                                            locale,
                                            "只读属性 (Read-Only)",
                                            "Read-Only Attribute",
                                        )),
                                )
                                .child(
                                    Button::new("attrs-toggle-ro")
                                        .tab_stop(false)
                                        .xsmall()
                                        .when(state.readonly, |b| b.primary())
                                        .when(!state.readonly, |b| b.ghost())
                                        .label(if state.readonly {
                                            tr(locale, "已启用只读", "Read-Only")
                                        } else {
                                            tr(locale, "可读写", "Writable")
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.toggle_attrs_readonly(cx);
                                        })),
                                ),
                        )
                        .child(
                            v_flex()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.secondary_foreground)
                                        .child(tr(
                                            locale,
                                            "descript.ion 文件注释（自动兼容标准目录注释格式）",
                                            "descript.ion File Comment (standard directory comment format)",
                                        )),
                                )
                                .child(Input::new(&state.comment_input).small()),
                        ),
                )
                .child(
                    h_flex()
                        .px_4()
                        .py_3()
                        .items_center()
                        .justify_end()
                        .gap_2()
                        .bg(theme.tab_bar)
                        .border_t_1()
                        .border_color(theme.border)
                        .child(
                            Button::new("attrs-cancel")
                                .tab_stop(false)
                                .small()
                                .ghost()
                                .label(tr(locale, "取消", "Cancel"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_attrs_modal(window, cx);
                                })),
                        )
                        .child(
                            Button::new("attrs-save")
                                .tab_stop(false)
                                .small()
                                .primary()
                                .icon(LucideIcon::Check)
                                .label(tr(locale, "保存更改", "Save Changes"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.save_attrs_modal(window, cx);
                                })),
                        ),
                ),
        )
        .into_any_element()
}
