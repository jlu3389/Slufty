use std::path::PathBuf;

use gpui_kit::{
    AnyElement, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Styled as _, UniformListScrollHandle,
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
use slufy_core::{CommandId, command_shortcut, format_count};
use slufy_i18n::{Locale, tr};
use slufy_ops::{MrtCaseMode, MrtPreviewRow};

use crate::workspace::SlufyWorkspace;

pub(crate) struct MrtModalState {
    pub sources: Vec<PathBuf>,
    pub name_mask_input: Entity<InputState>,
    pub ext_mask_input: Entity<InputState>,
    pub search_input: Entity<InputState>,
    pub replace_input: Entity<InputState>,
    pub use_regex: bool,
    pub case_mode: MrtCaseMode,
    pub counter_start: i64,
    pub counter_step: i64,
    pub counter_digits: usize,
    pub preview: Vec<MrtPreviewRow>,
    pub scroll_handle: UniformListScrollHandle,
    pub focus_handle: FocusHandle,
}

pub(crate) fn render_mrt_modal(
    state: &MrtModalState,
    has_undo: bool,
    locale: Locale,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let mono_font = cx.theme().mono_font_family.clone();
    let row_count = state.preview.len();
    let changed_count = state.preview.iter().filter(|r| r.changed).count();
    let error_count = state
        .preview
        .iter()
        .filter(|r| r.collision || r.error.is_some())
        .count();
    let use_regex = state.use_regex;
    let active_case = state.case_mode;
    let scroll = state.scroll_handle.clone();
    let entity = cx.entity();

    let mut case_row = h_flex().items_center().gap_1();
    for (ix, &mode) in MrtCaseMode::all().iter().enumerate() {
        let selected = mode == active_case;
        case_row = case_row.child(
            Button::new(("mrt-case", ix))
                .tab_stop(false)
                .xsmall()
                .when(selected, |b| b.primary())
                .when(!selected, |b| b.secondary())
                .label(mode.label_for(locale.is_en()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_mrt_case_mode(mode, cx);
                })),
        );
    }

    let preview_list = uniform_list("mrt-preview-list", row_count, move |range, _, cx| {
        let theme = cx.theme().colors;
        let mono = cx.theme().mono_font_family.clone();
        let ws = entity.read(cx);
        let rows = ws.mrt_preview_snapshot();

        range
            .filter_map(|ix| {
                let row = rows.get(ix)?;
                let has_err = row.collision || row.error.is_some();
                let new_color = if has_err {
                    theme.danger
                } else if row.changed {
                    theme.blue
                } else {
                    theme.muted_foreground
                };
                let status_text = if let Some(e) = row.error_for(locale.is_en()) {
                    e.to_string()
                } else if row.changed {
                    tr(locale, "将重命名", "Rename").to_string()
                } else {
                    tr(locale, "未变更", "Unchanged").to_string()
                };
                Some(
                    h_flex()
                        .w_full()
                        .h(px(30.0))
                        .px_3()
                        .gap_3()
                        .items_center()
                        .border_b_1()
                        .border_color(theme.border)
                        .text_xs()
                        .font_family(mono.clone())
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(theme.secondary_foreground)
                                .child(row.old_name.clone()),
                        )
                        .child(
                            Icon::new(LucideIcon::ArrowRight)
                                .xsmall()
                                .text_color(theme.muted_foreground),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_weight(if row.changed {
                                    gpui_kit::FontWeight::MEDIUM
                                } else {
                                    gpui_kit::FontWeight::NORMAL
                                })
                                .text_color(new_color)
                                .child(row.new_name.clone()),
                        )
                        .child(
                            div()
                                .w(px(110.0))
                                .flex_none()
                                .text_right()
                                .truncate()
                                .text_color(if has_err {
                                    theme.danger
                                } else if row.changed {
                                    theme.green
                                } else {
                                    theme.muted_foreground
                                })
                                .child(status_text),
                        ),
                )
            })
            .collect()
    })
    .size_full()
    .track_scroll(&scroll);

    div()
        .id("mrt-modal-backdrop")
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
                this.close_mrt_modal(window, cx);
            }),
        )
        .child(
            v_flex()
                .id("mrt-modal-card")
                .w(px(820.0))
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
                                .child(Icon::new(LucideIcon::Pencil).small().text_color(theme.blue))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(theme.foreground)
                                        .child(match locale {
                                            Locale::ZhCn => format!(
                                                "多重批量重命名工具 ({}) · {} 项",
                                                command_shortcut(CommandId::MULTI_RENAME_FILES)
                                                    .unwrap_or("Ctrl+M"),
                                                format_count(row_count)
                                            ),
                                            Locale::EnUs => format!(
                                                "Multi-Rename Tool ({}) · {} items",
                                                command_shortcut(CommandId::MULTI_RENAME_FILES)
                                                    .unwrap_or("Ctrl+M"),
                                                format_count(row_count)
                                            ),
                                        }),
                                ),
                        )
                        .child(
                            Button::new("mrt-close-x")
                                .tab_stop(false)
                                .xsmall()
                                .ghost()
                                .icon(LucideIcon::X)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_mrt_modal(window, cx);
                                })),
                        ),
                )
                .child(
                    h_flex()
                        .gap_2p5()
                        .child(
                            v_flex()
                                .flex_1()
                                .gap_1()
                                .child(
                                    h_flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.secondary_foreground)
                                                .child(tr(
                                                    locale,
                                                    "文件名掩码（支持 [N] [C] [P] [N1-5]）",
                                                    "Filename Mask ([N] [C] [P] [N1-5])",
                                                )),
                                        )
                                        .child(
                                            h_flex()
                                                .gap_1()
                                                .child(
                                                    Button::new("mrt-tok-c")
                                                        .tab_stop(false)
                                                        .xsmall()
                                                        .ghost()
                                                        .label("+[C]")
                                                        .on_click(cx.listener(
                                                            |this, _, window, cx| {
                                                                this.append_mrt_token(
                                                                    "[C]_", window, cx,
                                                                );
                                                            },
                                                        )),
                                                )
                                                .child(
                                                    Button::new("mrt-tok-p")
                                                        .tab_stop(false)
                                                        .xsmall()
                                                        .ghost()
                                                        .label("+[P]")
                                                        .on_click(cx.listener(
                                                            |this, _, window, cx| {
                                                                this.append_mrt_token(
                                                                    "[P]_", window, cx,
                                                                );
                                                            },
                                                        )),
                                                ),
                                        ),
                                )
                                .child(Input::new(&state.name_mask_input).small()),
                        )
                        .child(
                            v_flex()
                                .w(px(150.0))
                                .flex_none()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.secondary_foreground)
                                        .child(tr(locale, "扩展名掩码", "Extension Mask")),
                                )
                                .child(Input::new(&state.ext_mask_input).small()),
                        ),
                )
                .child(
                    h_flex()
                        .gap_2p5()
                        .items_end()
                        .child(
                            v_flex()
                                .flex_1()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.secondary_foreground)
                                        .child(tr(locale, "查找内容", "Search For")),
                                )
                                .child(Input::new(&state.search_input).small()),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.secondary_foreground)
                                        .child(tr(locale, "替换为", "Replace With")),
                                )
                                .child(Input::new(&state.replace_input).small()),
                        )
                        .child(
                            Button::new("mrt-toggle-regex")
                                .tab_stop(false)
                                .small()
                                .when(use_regex, |b| b.primary())
                                .when(!use_regex, |b| b.secondary())
                                .label(tr(locale, "正则", "Regex"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_mrt_regex(cx);
                                })),
                        ),
                )
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .child(case_row)
                        .child(
                            div()
                                .text_xs()
                                .font_family(mono_font.clone())
                                .text_color(theme.muted_foreground)
                                .child(match locale {
                                    Locale::ZhCn => format!(
                                        "计数器 [C]：起始 {} · 步长 {} · {} 位补零",
                                        state.counter_start,
                                        state.counter_step,
                                        state.counter_digits
                                    ),
                                    Locale::EnUs => format!(
                                        "Counter [C]: start {} · step {} · {} digits",
                                        state.counter_start,
                                        state.counter_step,
                                        state.counter_digits
                                    ),
                                }),
                        ),
                )
                .child(
                    v_flex()
                        .rounded(px(8.0))
                        .bg(theme.background)
                        .border_1()
                        .border_color(theme.border)
                        .overflow_hidden()
                        .child(
                            h_flex()
                                .h(px(28.0))
                                .px_3()
                                .gap_3()
                                .items_center()
                                .bg(theme.tab_bar)
                                .border_b_1()
                                .border_color(theme.border)
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(div().flex_1().child(tr(locale, "原文件名", "Original Name")))
                                .child(div().w(px(14.0)))
                                .child(div().flex_1().child(tr(
                                    locale,
                                    "实时预览新文件名",
                                    "New Name Preview",
                                )))
                                .child(
                                    div()
                                        .w(px(110.0))
                                        .text_right()
                                        .child(tr(locale, "冲突预检", "Status")),
                                ),
                        )
                        .child(
                            div()
                                .h(px(230.0))
                                .w_full()
                                .relative()
                                .child(preview_list)
                                .child(Scrollbar::vertical(&scroll)),
                        ),
                )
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
                                .text_color(if error_count > 0 {
                                    theme.danger
                                } else {
                                    theme.secondary_foreground
                                })
                                .child(if error_count > 0 {
                                    match locale {
                                        Locale::ZhCn => format!(
                                            "发现 {error_count} 处冲突或非法名称，请先调整规则"
                                        ),
                                        Locale::EnUs => format!(
                                            "{error_count} collision(s) or invalid name(s); adjust rules first"
                                        ),
                                    }
                                } else {
                                    match locale {
                                        Locale::ZhCn => format!(
                                            "预计修改 {changed_count} / {row_count} 项（安全两阶段改名）"
                                        ),
                                        Locale::EnUs => format!(
                                            "Will rename {changed_count} / {row_count} item(s) (safe 2-phase)"
                                        ),
                                    }
                                }),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    Button::new("mrt-undo-btn")
                                        .tab_stop(false)
                                        .small()
                                        .secondary()
                                        .disabled(!has_undo)
                                        .label(tr(locale, "撤销上次重命名", "Undo Last Batch"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.undo_last_mrt_rename(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("mrt-cancel-btn")
                                        .tab_stop(false)
                                        .small()
                                        .secondary()
                                        .label(tr(locale, "取消", "Cancel"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.close_mrt_modal(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("mrt-exec-btn")
                                        .tab_stop(false)
                                        .small()
                                        .primary()
                                        .disabled(changed_count == 0 || error_count > 0)
                                        .icon(LucideIcon::Check)
                                        .label(tr(locale, "执行重命名", "Start Rename"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.execute_mrt_modal(window, cx);
                                        })),
                                ),
                        ),
                ),
        )
        .into_any_element()
}
