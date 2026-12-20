use std::path::PathBuf;

use gpui_kit::{
    AnyElement, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Styled as _,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputState},
        kbd::Kbd,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use slufy_archive::{ArchiveFormat, IntegrityReport};
use slufy_core::{CommandId, ShortcutPlatform, command_shortcut, format_bytes, format_count};
use slufy_i18n::{Locale, tr};

use crate::workspace::SlufyWorkspace;

pub(crate) struct PackDialogState {
    pub sources: Vec<PathBuf>,
    pub dest_dir: PathBuf,
    pub format: ArchiveFormat,
    pub archive_name_input: Entity<InputState>,
    pub focus_handle: FocusHandle,
}

pub(crate) struct IntegrityModalState {
    pub report: IntegrityReport,
    pub focus_handle: FocusHandle,
}

pub(crate) fn render_pack_dialog(
    dialog: &PackDialogState,
    locale: Locale,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let mono_font = cx.theme().mono_font_family.clone();
    let count = dialog.sources.len();
    let preview_names: Vec<String> = dialog
        .sources
        .iter()
        .take(4)
        .map(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.to_string_lossy().into_owned())
        })
        .collect();
    let more_count = count.saturating_sub(preview_names.len());
    let selected_fmt = dialog.format;

    let mut fmt_row = h_flex().items_center().gap_1p5();
    for (ix, &fmt) in ArchiveFormat::packable_formats().iter().enumerate() {
        let active = fmt == selected_fmt;
        fmt_row = fmt_row.child(
            Button::new(("pack-fmt", ix))
                .tab_stop(false)
                .xsmall()
                .when(active, |b| b.primary())
                .when(!active, |b| b.secondary())
                .label(fmt.label())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_pack_dialog_format(fmt, window, cx);
                })),
        );
    }

    div()
        .id("pack-dialog-backdrop")
        .key_context("SlufyDialog")
        .track_focus(&dialog.focus_handle)
        .absolute()
        .inset_0()
        .bg(theme.overlay)
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, window, cx| {
                this.close_pack_dialog(window, cx);
            }),
        )
        .child(
            v_flex()
                .id("pack-dialog-card")
                .w(px(560.0))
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
                                .child(
                                    Icon::new(LucideIcon::FileArchive)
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
                                                "打包压缩 {} 项文件/目录 ({})",
                                                count,
                                                command_shortcut(CommandId::PACK_FILES)
                                                    .unwrap_or("Alt+F5")
                                            ),
                                            Locale::EnUs => format!(
                                                "Pack {} Item(s) into Archive ({})",
                                                count,
                                                command_shortcut(CommandId::PACK_FILES)
                                                    .unwrap_or("Alt+F5")
                                            ),
                                        }),
                                ),
                        )
                        .child(
                            Button::new("pack-dialog-close")
                                .tab_stop(false)
                                .xsmall()
                                .ghost()
                                .icon(LucideIcon::X)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_pack_dialog(window, cx);
                                })),
                        ),
                )
                .child(
                    v_flex()
                        .p_2p5()
                        .gap_1()
                        .rounded(px(8.0))
                        .bg(theme.background)
                        .border_1()
                        .border_color(theme.border)
                        .children(preview_names.into_iter().map(|n| {
                            div()
                                .text_xs()
                                .font_family(mono_font.clone())
                                .text_color(theme.secondary_foreground)
                                .truncate()
                                .child(format!("• {n}"))
                        }))
                        .when(more_count > 0, |d| {
                            d.child(div().text_xs().text_color(theme.muted_foreground).child(
                                match locale {
                                    Locale::ZhCn => format!("… 以及其余 {more_count} 项"),
                                    Locale::EnUs => format!("… and {more_count} more item(s)"),
                                },
                            ))
                        }),
                )
                .child(
                    v_flex()
                        .gap_1p5()
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.secondary_foreground)
                                .child(tr(
                                    locale,
                                    "归档格式（纯 Rust 内置编码器）：",
                                    "Archive Format (Pure-Rust Built-in Encoder):",
                                )),
                        )
                        .child(fmt_row),
                )
                .child(
                    v_flex()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.secondary_foreground)
                                .child(match locale {
                                    Locale::ZhCn => {
                                        format!("输出到目录：{}", dialog.dest_dir.display())
                                    }
                                    Locale::EnUs => {
                                        format!("Output Directory: {}", dialog.dest_dir.display())
                                    }
                                }),
                        )
                        .child(Input::new(&dialog.archive_name_input).small()),
                )
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .pt_2()
                        .border_t_1()
                        .border_color(theme.border)
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    Kbd::label(ShortcutPlatform::current().enter_key()).outline(),
                                )
                                .child(div().text_xs().text_color(theme.muted_foreground).child(
                                    match locale {
                                        Locale::ZhCn => format!(
                                            "开始打包 · {} 取消",
                                            ShortcutPlatform::current().esc_key()
                                        ),
                                        Locale::EnUs => format!(
                                            "Pack · {} Cancel",
                                            ShortcutPlatform::current().esc_key()
                                        ),
                                    },
                                )),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    Button::new("pack-cancel-btn")
                                        .tab_stop(false)
                                        .small()
                                        .secondary()
                                        .label(tr(locale, "取消", "Cancel"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.close_pack_dialog(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("pack-confirm-btn")
                                        .tab_stop(false)
                                        .small()
                                        .primary()
                                        .icon(LucideIcon::Archive)
                                        .label(tr(locale, "开始打包", "Pack Archive"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.confirm_pack_dialog(window, cx);
                                        })),
                                ),
                        ),
                ),
        )
        .into_any_element()
}

pub(crate) fn render_integrity_modal(
    state: &IntegrityModalState,
    locale: Locale,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let mono_font = cx.theme().mono_font_family.clone();
    let r = &state.report;
    let passed = r.is_ok();
    let accent = if passed { theme.green } else { theme.danger };
    let status_label = if passed {
        tr(
            locale,
            "完整性校验通过：所有归档流与校验和均正常",
            "Integrity check passed: all archive streams and checksums are valid",
        )
    } else {
        tr(
            locale,
            "完整性校验失败：发现损坏或无法解压的条目",
            "Integrity check failed: corrupted or unreadable archive entries found",
        )
    };

    div()
        .id("integrity-modal-backdrop")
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
                this.close_integrity_modal(window, cx);
            }),
        )
        .child(
            v_flex()
                .id("integrity-modal-card")
                .w(px(540.0))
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
                                .child(
                                    Icon::new(if passed {
                                        LucideIcon::Check
                                    } else {
                                        LucideIcon::TriangleAlert
                                    })
                                    .small()
                                    .text_color(accent),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(theme.foreground)
                                        .child(match locale {
                                            Locale::ZhCn => format!(
                                                "归档完整性测试报告 ({})",
                                                command_shortcut(CommandId::TEST_ARCHIVE)
                                                    .unwrap_or("Alt+Shift+F9")
                                            ),
                                            Locale::EnUs => format!(
                                                "Archive Integrity Report ({})",
                                                command_shortcut(CommandId::TEST_ARCHIVE)
                                                    .unwrap_or("Alt+Shift+F9")
                                            ),
                                        }),
                                ),
                        )
                        .child(
                            Button::new("integrity-close-x")
                                .tab_stop(false)
                                .xsmall()
                                .ghost()
                                .icon(LucideIcon::X)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_integrity_modal(window, cx);
                                })),
                        ),
                )
                .child(
                    div()
                        .p_2p5()
                        .rounded(px(8.0))
                        .bg(theme.background)
                        .border_1()
                        .border_color(accent)
                        .text_xs()
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(accent)
                        .child(status_label),
                )
                .child(
                    v_flex()
                        .p_3()
                        .gap_1p5()
                        .rounded(px(8.0))
                        .bg(theme.background)
                        .border_1()
                        .border_color(theme.border)
                        .text_xs()
                        .child(
                            div()
                                .font_family(mono_font.clone())
                                .text_color(theme.foreground)
                                .truncate()
                                .child(match locale {
                                    Locale::ZhCn => {
                                        format!("归档路径：{}", r.archive_path.display())
                                    }
                                    Locale::EnUs => {
                                        format!("Archive Path: {}", r.archive_path.display())
                                    }
                                }),
                        )
                        .child(
                            div()
                                .font_family(mono_font.clone())
                                .text_color(theme.secondary_foreground)
                                .child(match locale {
                                    Locale::ZhCn => format!(
                                        "归档格式：{} · 已校验条目：{} / {} · 解压总计：{}",
                                        r.format.label(),
                                        format_count(r.ok_entries),
                                        format_count(r.total_entries),
                                        format_bytes(r.total_uncompressed_bytes)
                                    ),
                                    Locale::EnUs => format!(
                                        "Format: {} · Verified: {} / {} · Uncompressed: {}",
                                        r.format.label(),
                                        format_count(r.ok_entries),
                                        format_count(r.total_entries),
                                        format_bytes(r.total_uncompressed_bytes)
                                    ),
                                }),
                        ),
                )
                .when(!r.failed_entries.is_empty(), |d| {
                    d.child(
                        v_flex()
                            .p_2p5()
                            .gap_1()
                            .rounded(px(8.0))
                            .bg(theme.background)
                            .border_1()
                            .border_color(theme.danger)
                            .children(r.failed_entries.iter().take(6).map(|(name, err)| {
                                div()
                                    .text_xs()
                                    .font_family(mono_font.clone())
                                    .text_color(theme.danger)
                                    .truncate()
                                    .child(format!("× {name}: {err}"))
                            })),
                    )
                })
                .child(
                    h_flex()
                        .justify_end()
                        .pt_2()
                        .border_t_1()
                        .border_color(theme.border)
                        .child(
                            Button::new("integrity-ok-btn")
                                .tab_stop(false)
                                .small()
                                .primary()
                                .label(tr(locale, "确定", "OK"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_integrity_modal(window, cx);
                                })),
                        ),
                ),
        )
        .into_any_element()
}
