use std::{
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
};

use gpui_kit::{
    AnyElement, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Styled as _, Task, UniformListScrollHandle,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Disableable as _, Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputState},
        scroll::Scrollbar,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px, uniform_list,
};
use slufy_core::{CommandId, command_shortcut, format_bytes, format_count};
use slufy_i18n::{Locale, tr};
use slufy_search::SearchHit;

use crate::workspace::SlufyWorkspace;

pub(crate) struct SearchModalState {
    pub root: PathBuf,
    pub name_input: Entity<InputState>,
    pub content_input: Entity<InputState>,
    pub use_regex: bool,
    pub respect_gitignore: bool,
    pub running: bool,
    pub cancel: Arc<AtomicBool>,
    pub hits: Vec<SearchHit>,
    pub cursor: usize,
    pub scroll_handle: UniformListScrollHandle,
    pub focus_handle: FocusHandle,
    pub _task: Option<Task<()>>,
}

pub(crate) fn render_search_modal(
    state: &SearchModalState,
    locale: Locale,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let mono_font = cx.theme().mono_font_family.clone();
    let hit_count = state.hits.len();
    let cursor = state.cursor;
    let scroll = state.scroll_handle.clone();
    let running = state.running;
    let use_regex = state.use_regex;
    let respect_gitignore = state.respect_gitignore;
    let entity = cx.entity();

    let list_body: AnyElement = if hit_count == 0 {
        div()
            .h(px(280.0))
            .flex()
            .items_center()
            .justify_center()
            .text_xs()
            .text_color(theme.muted_foreground)
            .child(if running {
                tr(
                    locale,
                    "正在后台递归扫描文件与内容…",
                    "Scanning files and content in background…",
                )
            } else {
                tr(
                    locale,
                    "输入文件名通配符（如 *.rs）或全文关键字并点击“开始搜索”",
                    "Enter a filename pattern (e.g. *.rs) or text keyword and click Search",
                )
            })
            .into_any_element()
    } else {
        let list =
            uniform_list("search-hits-list", hit_count, move |range, _, cx| {
                let theme = cx.theme().colors;
                let mono = cx.theme().mono_font_family.clone();
                let ws = entity.read(cx);
                let hits_snap = ws.search_hits_snapshot();

                range
                    .filter_map(|ix| {
                        let hit = hits_snap.get(ix)?;
                        let is_sel = ix == cursor;
                        let click_ent = entity.clone();
                        let snippet = hit
                            .matched_line
                            .as_ref()
                            .map(|(ln, txt)| format!("L{ln}: {txt}"));
                        let size_lbl = if hit.is_dir {
                            tr(locale, "<目录>", "<DIR>").to_string()
                        } else {
                            format_bytes(hit.size)
                        };
                        Some(
                            div()
                                .id(("search-hit-row", ix))
                                .w_full()
                                .flex()
                                .items_center()
                                .justify_between()
                                .h(px(44.0))
                                .px_3()
                                .gap_2()
                                .rounded(px(6.0))
                                .bg(if is_sel {
                                    theme.selection
                                } else {
                                    gpui_kit::transparent_black()
                                })
                                .hover(|s| s.bg(theme.table_hover))
                                .cursor_pointer()
                                .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
                                    click_ent.update(cx, |ws, cx| {
                                        ws.select_search_hit(ix, ev.click_count >= 2, window, cx);
                                    });
                                })
                                .child(
                                    h_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            Icon::new(if hit.is_dir {
                                                LucideIcon::Folder
                                            } else {
                                                LucideIcon::FileText
                                            })
                                            .small()
                                            .text_color(if hit.is_dir {
                                                theme.blue
                                            } else {
                                                theme.secondary_foreground
                                            }),
                                        )
                                        .child(
                                            v_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .gap_0p5()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_family(mono.clone())
                                                        .text_color(theme.foreground)
                                                        .truncate()
                                                        .child(hit.rel_path.clone()),
                                                )
                                                .when_some(snippet, |el, s| {
                                                    el.child(
                                                        div()
                                                            .text_xs()
                                                            .font_family(mono.clone())
                                                            .text_color(theme.blue)
                                                            .truncate()
                                                            .child(s),
                                                    )
                                                }),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .text_xs()
                                        .font_family(mono.clone())
                                        .text_color(theme.muted_foreground)
                                        .child(size_lbl),
                                ),
                        )
                    })
                    .collect()
            })
            .size_full()
            .track_scroll(&scroll);

        div()
            .h(px(280.0))
            .w_full()
            .relative()
            .rounded(px(8.0))
            .bg(theme.background)
            .border_1()
            .border_color(theme.border)
            .child(list)
            .child(Scrollbar::vertical(&scroll))
            .into_any_element()
    };

    div()
        .id("search-modal-backdrop")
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
                this.close_search_modal(window, cx);
            }),
        )
        .child(
            v_flex()
                .id("search-modal-card")
                .w(px(760.0))
                .p_4()
                .gap_3()
                .rounded(px(12.0))
                .bg(theme.popover)
                .border_1()
                .border_color(theme.border)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .min_w_0()
                                .child(Icon::new(LucideIcon::Search).small().text_color(theme.blue))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(theme.foreground)
                                        .flex_none()
                                        .child(match locale {
                                            Locale::ZhCn => format!(
                                                "异步高级文件与全文搜索 ({})",
                                                command_shortcut(CommandId::SEARCH_FOR)
                                                    .unwrap_or("Alt+F7")
                                            ),
                                            Locale::EnUs => format!(
                                                "Async File & Content Search ({})",
                                                command_shortcut(CommandId::SEARCH_FOR)
                                                    .unwrap_or("Alt+F7")
                                            ),
                                        }),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_family(mono_font.clone())
                                        .text_color(theme.muted_foreground)
                                        .truncate()
                                        .child(match locale {
                                            Locale::ZhCn => {
                                                format!("范围：{}", state.root.display())
                                            }
                                            Locale::EnUs => {
                                                format!("Root: {}", state.root.display())
                                            }
                                        }),
                                ),
                        )
                        .child(
                            Button::new("search-close-x")
                                .tab_stop(false)
                                .xsmall()
                                .ghost()
                                .icon(LucideIcon::X)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_search_modal(window, cx);
                                })),
                        ),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(
                            v_flex()
                                .flex_1()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.secondary_foreground)
                                        .child(tr(
                                            locale,
                                            "文件名 / 通配符 / 正则",
                                            "Filename / Wildcard / Regex",
                                        )),
                                )
                                .child(Input::new(&state.name_input).small()),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.secondary_foreground)
                                        .child(tr(
                                            locale,
                                            "全文内容搜索（支持 UTF-8 / GBK）",
                                            "Full-Text Content Search (UTF-8 / GBK)",
                                        )),
                                )
                                .child(Input::new(&state.content_input).small()),
                        ),
                )
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    Button::new("search-toggle-regex")
                                        .tab_stop(false)
                                        .xsmall()
                                        .when(use_regex, |b| b.primary())
                                        .when(!use_regex, |b| b.secondary())
                                        .label(tr(locale, "正则表达式", "Regex"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.toggle_search_regex(cx);
                                        })),
                                )
                                .child(
                                    Button::new("search-toggle-gitignore")
                                        .tab_stop(false)
                                        .xsmall()
                                        .when(respect_gitignore, |b| b.primary())
                                        .when(!respect_gitignore, |b| b.secondary())
                                        .label(tr(locale, "遵循 .gitignore", "Respect .gitignore"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.toggle_search_gitignore(cx);
                                        })),
                                ),
                        )
                        .child(
                            Button::new("search-run-btn")
                                .tab_stop(false)
                                .small()
                                .primary()
                                .icon(LucideIcon::Search)
                                .label(if running {
                                    tr(locale, "搜索中…", "Searching…")
                                } else {
                                    tr(locale, "开始搜索", "Start Search")
                                })
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.execute_search_modal(window, cx);
                                })),
                        ),
                )
                .child(list_body)
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .pt_2()
                        .border_t_1()
                        .border_color(theme.border)
                        .child(
                            div()
                                .text_xs()
                                .font_family(mono_font)
                                .text_color(theme.muted_foreground)
                                .child(if running {
                                    tr(locale, "正在扫描目录树…", "Scanning directory tree…")
                                        .to_string()
                                } else {
                                    match locale {
                                        Locale::ZhCn => {
                                            format!("共命中 {} 项结果", format_count(hit_count))
                                        }
                                        Locale::EnUs => {
                                            format!("{} match(es) found", format_count(hit_count))
                                        }
                                    }
                                }),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    Button::new("search-jump-btn")
                                        .tab_stop(false)
                                        .small()
                                        .secondary()
                                        .disabled(hit_count == 0)
                                        .label(tr(locale, "定位选中文件", "Go to File"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.jump_to_selected_search_hit(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("search-feed-btn")
                                        .tab_stop(false)
                                        .small()
                                        .primary()
                                        .disabled(hit_count == 0)
                                        .icon(LucideIcon::FolderInput)
                                        .label(tr(
                                            locale,
                                            "装入面板列表 (Feed to listbox)",
                                            "Feed to Listbox",
                                        ))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.feed_search_hits_to_active_pane(window, cx);
                                        })),
                                ),
                        ),
                ),
        )
        .into_any_element()
}
