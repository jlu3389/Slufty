use std::{path::PathBuf, sync::mpsc};

use gpui_kit::{
    AnyElement, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Render, SharedString, Styled as _, Task, Window,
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
use jiff::{Timestamp, tz::TimeZone};
use slufy_core::{PanelSide, ShortcutPlatform, format_bytes, format_count};
use slufy_i18n::{Locale, tr};
use slufy_ops::{
    ConflictChoice, ConflictReply, ConflictRequest, TransferHandle, TransferKind, TransferProgress,
};

use crate::workspace::SlufyWorkspace;

#[derive(Debug, Clone)]
pub(crate) struct PaneDragPayload {
    pub source_side: PanelSide,
    pub paths: Vec<PathBuf>,
}

pub(crate) struct DragBadge {
    pub label: SharedString,
}

impl Render for DragBadge {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .items_center()
            .gap_1p5()
            .px_2p5()
            .py_1()
            .rounded(px(6.0))
            .bg(theme.popover)
            .border_1()
            .border_color(theme.blue)
            .text_xs()
            .text_color(theme.foreground)
            .child(Icon::new(LucideIcon::Copy).xsmall().text_color(theme.blue))
            .child(self.label.clone())
    }
}

pub(crate) struct TransferConfirmDialog {
    pub kind: TransferKind,
    pub sources: Vec<PathBuf>,
    pub dest_input: Option<Entity<InputState>>,
    pub focus_handle: FocusHandle,
}

pub(crate) struct ActiveConflict {
    pub req: ConflictRequest,
    pub reply_tx: Option<mpsc::Sender<ConflictReply>>,
    pub apply_to_all: bool,
    pub focus_handle: FocusHandle,
}

pub(crate) struct ActiveTransfer {
    pub progress: TransferProgress,
    pub handle: Option<TransferHandle>,
    pub conflict: Option<ActiveConflict>,
    pub collapsed: bool,
    pub _task: Option<Task<()>>,
}

pub(crate) fn format_epoch_display(epoch_secs: i64) -> String {
    if epoch_secs <= 0 {
        return "—".to_string();
    }
    match Timestamp::from_second(epoch_secs) {
        Ok(ts) => {
            let zoned = ts.to_zoned_datetime(TimeZone::system());
            format!(
                "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
                zoned.year(),
                zoned.month(),
                zoned.day(),
                zoned.hour(),
                zoned.minute(),
                zoned.second()
            )
        }
        Err(_) => "—".to_string(),
    }
}

pub(crate) fn render_confirm_dialog(
    dialog: &TransferConfirmDialog,
    locale: Locale,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let mono_font = cx.theme().mono_font_family.clone();
    let is_permanent = dialog.kind == TransferKind::DeletePermanent;
    let is_delete = matches!(
        dialog.kind,
        TransferKind::DeleteTrash | TransferKind::DeletePermanent
    );

    let (title, icon, accent_color, confirm_label) = match dialog.kind {
        TransferKind::Copy => (
            match locale {
                Locale::ZhCn => format!("复制 {} 项到目标目录", dialog.sources.len()),
                Locale::EnUs => format!("Copy {} Item(s) to Target", dialog.sources.len()),
            },
            LucideIcon::Copy,
            theme.blue,
            tr(locale, "开始复制", "Copy"),
        ),
        TransferKind::Move => (
            match locale {
                Locale::ZhCn => format!("移动 {} 项到目标目录", dialog.sources.len()),
                Locale::EnUs => format!("Move {} Item(s) to Target", dialog.sources.len()),
            },
            LucideIcon::ArrowRightLeft,
            theme.blue,
            tr(locale, "开始移动", "Move"),
        ),
        TransferKind::DeleteTrash => (
            match locale {
                Locale::ZhCn => {
                    #[cfg(target_os = "macos")]
                    {
                        format!("移到废纸篓（共 {} 项）", dialog.sources.len())
                    }
                    #[cfg(not(target_os = "macos"))]
                    {
                        format!("移入系统回收站（共 {} 项）", dialog.sources.len())
                    }
                }
                Locale::EnUs => format!("Move {} Item(s) to Trash", dialog.sources.len()),
            },
            LucideIcon::Trash,
            theme.warning,
            #[cfg(target_os = "macos")]
            tr(locale, "移到废纸篓", "Move to Trash"),
            #[cfg(not(target_os = "macos"))]
            tr(locale, "移入回收站", "Move to Recycle Bin"),
        ),
        TransferKind::DeletePermanent => (
            match locale {
                Locale::ZhCn => format!("永久删除 {} 项（不可恢复）", dialog.sources.len()),
                Locale::EnUs => format!(
                    "Permanently Delete {} Item(s) (Irreversible)",
                    dialog.sources.len()
                ),
            },
            LucideIcon::TriangleAlert,
            theme.danger,
            tr(locale, "永久删除", "Delete Permanently"),
        ),
    };

    let preview_items: Vec<String> = dialog
        .sources
        .iter()
        .take(5)
        .map(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.display().to_string())
        })
        .collect();
    let remaining = dialog.sources.len().saturating_sub(preview_items.len());

    let mut list_box = v_flex()
        .gap_1()
        .p_2p5()
        .rounded(px(8.0))
        .bg(theme.secondary)
        .border_1()
        .border_color(theme.border);
    for name in preview_items {
        list_box = list_box.child(
            div()
                .text_xs()
                .font_family(mono_font.clone())
                .text_color(theme.foreground)
                .truncate()
                .child(name),
        );
    }
    if remaining > 0 {
        list_box = list_box.child(div().text_xs().text_color(theme.muted_foreground).child(
            match locale {
                Locale::ZhCn => format!("以及另外 {remaining} 项…"),
                Locale::EnUs => format!("and {remaining} more item(s)…"),
            },
        ));
    }

    let dest_section = dialog.dest_input.as_ref().map(|input| {
        v_flex()
            .gap_1p5()
            .child(
                div()
                    .text_xs()
                    .text_color(theme.secondary_foreground)
                    .child(tr(
                        locale,
                        "目标路径（留空默认对侧面板目录，不存在时自动创建）：",
                        "Destination path (defaults to opposite pane; created if missing):",
                    )),
            )
            .child(Input::new(input).small())
    });

    let danger_note = is_permanent.then(|| {
        h_flex()
            .items_center()
            .gap_2()
            .p_2p5()
            .rounded(px(8.0))
            .bg(theme.danger.alpha(0.14))
            .border_1()
            .border_color(theme.danger.alpha(0.5))
            .child(
                Icon::new(LucideIcon::TriangleAlert)
                    .small()
                    .text_color(theme.danger),
            )
            .child(div().text_xs().text_color(theme.danger).child(tr(
                locale,
                "此操作将跳过系统回收站直接从磁盘彻底清除数据，执行后无法撤销。",
                "This bypasses Trash and permanently erases data from disk. It cannot be undone.",
            )))
    });

    let trash_note = (dialog.kind == TransferKind::DeleteTrash).then(|| {
        div().text_xs().text_color(theme.muted_foreground).child(tr(
            locale,
            "文件将被安全移入操作系统回收站 / 废纸篓，必要时可从回收站还原。",
            "Items will be safely moved to the system Trash and can be restored later.",
        ))
    });

    div()
        .id("transfer-confirm-backdrop")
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
                this.cancel_confirm_dialog(window, cx);
            }),
        )
        .child(
            v_flex()
                .id("transfer-confirm-card")
                .w(px(520.0))
                .p_4()
                .gap_3()
                .rounded(px(12.0))
                .bg(theme.popover)
                .border_1()
                .border_color(if is_permanent {
                    theme.danger.alpha(0.65)
                } else {
                    theme.border
                })
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .child(Icon::new(icon).small().text_color(accent_color))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(theme.foreground)
                                        .child(title),
                                ),
                        )
                        .child(
                            Button::new("confirm-dialog-close")
                                .tab_stop(false)
                                .xsmall()
                                .ghost()
                                .icon(LucideIcon::X)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.cancel_confirm_dialog(window, cx);
                                })),
                        ),
                )
                .child(list_box)
                .children(dest_section)
                .children(danger_note)
                .children(trash_note)
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .pt_1()
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1p5()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(
                                    Kbd::label(ShortcutPlatform::current().enter_key()).outline(),
                                )
                                .child(tr(locale, "确认", "Confirm"))
                                .child(Kbd::label(ShortcutPlatform::current().esc_key()).outline())
                                .child(tr(locale, "取消", "Cancel")),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    Button::new("transfer-confirm-cancel")
                                        .tab_stop(false)
                                        .small()
                                        .ghost()
                                        .label(tr(locale, "取消", "Cancel"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.cancel_confirm_dialog(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("transfer-confirm-ok")
                                        .tab_stop(false)
                                        .small()
                                        .when(is_permanent, |b| b.danger())
                                        .when(!is_permanent && is_delete, |b| b.warning())
                                        .when(!is_delete, |b| b.primary())
                                        .label(confirm_label)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.confirm_active_transfer_dialog(window, cx);
                                        })),
                                ),
                        ),
                ),
        )
        .into_any_element()
}

pub(crate) fn render_conflict_dialog(
    conflict: &ActiveConflict,
    locale: Locale,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let mono_font = cx.theme().mono_font_family.clone();
    let req = &conflict.req;
    let file_name = req
        .dst
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| req.dst.display().to_string());
    let src_newer = req.src_modified_secs > req.dst_modified_secs;
    let dst_newer = req.dst_modified_secs > req.src_modified_secs;
    let apply_all = conflict.apply_to_all;

    let compare_card =
        |heading: &'static str, path: String, size_bytes: u64, mtime_secs: i64, is_newer: bool| {
            v_flex()
                .flex_1()
                .min_w_0()
                .p_3()
                .gap_1p5()
                .rounded(px(8.0))
                .bg(theme.secondary)
                .border_1()
                .border_color(if is_newer {
                    theme.blue.alpha(0.65)
                } else {
                    theme.border
                })
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(theme.foreground)
                                .child(heading),
                        )
                        .when(is_newer, |el| {
                            el.child(
                                div()
                                    .px_1p5()
                                    .py_0p5()
                                    .rounded(px(4.0))
                                    .bg(theme.blue.alpha(0.18))
                                    .text_xs()
                                    .text_color(theme.blue)
                                    .child(tr(locale, "较新", "Newer")),
                            )
                        }),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family(mono_font.clone())
                        .text_color(theme.muted_foreground)
                        .truncate()
                        .child(path),
                )
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .pt_1()
                        .text_xs()
                        .font_family(mono_font.clone())
                        .child(
                            div()
                                .text_color(theme.foreground)
                                .child(format_bytes(size_bytes)),
                        )
                        .child(
                            div()
                                .text_color(theme.secondary_foreground)
                                .child(format_epoch_display(mtime_secs)),
                        ),
                )
        };

    div()
        .id("conflict-dialog-backdrop")
        .key_context("SlufyDialog")
        .track_focus(&conflict.focus_handle)
        .absolute()
        .inset_0()
        .bg(theme.overlay)
        .flex()
        .items_center()
        .justify_center()
        .child(
            v_flex()
                .id("conflict-dialog-card")
                .w(px(620.0))
                .p_4()
                .gap_3()
                .rounded(px(12.0))
                .bg(theme.popover)
                .border_1()
                .border_color(theme.border)
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .child(
                    h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Icon::new(LucideIcon::TriangleAlert)
                                .small()
                                .text_color(theme.warning),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(theme.foreground)
                                .truncate()
                                .child(match locale {
                                    Locale::ZhCn => format!("目标位置已存在同名项：{file_name}"),
                                    Locale::EnUs => {
                                        format!("Destination already exists: {file_name}")
                                    }
                                }),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .gap_2p5()
                        .child(compare_card(
                            tr(locale, "源文件（待写入）", "Source File (Incoming)"),
                            req.src.display().to_string(),
                            req.src_size,
                            req.src_modified_secs,
                            src_newer,
                        ))
                        .child(compare_card(
                            tr(locale, "目标现有文件", "Existing Target File"),
                            req.dst.display().to_string(),
                            req.dst_size,
                            req.dst_modified_secs,
                            dst_newer,
                        )),
                )
                .child(
                    div()
                        .id("conflict-apply-all-toggle")
                        .flex()
                        .items_center()
                        .gap_2()
                        .py_1()
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.toggle_conflict_apply_all(cx);
                            }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(16.0))
                                .rounded(px(4.0))
                                .border_1()
                                .border_color(if apply_all { theme.blue } else { theme.border })
                                .bg(if apply_all {
                                    theme.blue
                                } else {
                                    theme.background
                                })
                                .when(apply_all, |el| {
                                    el.child(
                                        Icon::new(LucideIcon::Check)
                                            .xsmall()
                                            .text_color(theme.primary_foreground),
                                    )
                                }),
                        )
                        .child(div().text_xs().text_color(theme.foreground).child(tr(
                            locale,
                            "将此处理策略应用到本次任务的后续全部同名冲突",
                            "Apply this action to all remaining conflicts in this transfer",
                        ))),
                )
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .gap_1p5()
                        .pt_1()
                        .child(
                            Button::new("conflict-abort")
                                .tab_stop(false)
                                .small()
                                .danger()
                                .icon(LucideIcon::Ban)
                                .label(tr(locale, "中止任务", "Abort"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.answer_active_conflict(ConflictChoice::Abort, window, cx);
                                })),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    Button::new("conflict-skip")
                                        .tab_stop(false)
                                        .small()
                                        .secondary()
                                        .icon(LucideIcon::SkipForward)
                                        .label(tr(locale, "跳过", "Skip"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.answer_active_conflict(
                                                ConflictChoice::Skip,
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    Button::new("conflict-rename")
                                        .tab_stop(false)
                                        .small()
                                        .secondary()
                                        .label(tr(locale, "自动重命名副本", "Auto-Rename"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.answer_active_conflict(
                                                ConflictChoice::AutoRename,
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    Button::new("conflict-newer")
                                        .tab_stop(false)
                                        .small()
                                        .secondary()
                                        .label(tr(locale, "仅覆盖较旧", "Overwrite Older"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.answer_active_conflict(
                                                ConflictChoice::OverwriteIfNewer,
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    Button::new("conflict-overwrite")
                                        .tab_stop(false)
                                        .small()
                                        .primary()
                                        .icon(LucideIcon::Replace)
                                        .label(tr(locale, "覆盖", "Overwrite"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.answer_active_conflict(
                                                ConflictChoice::Overwrite,
                                                window,
                                                cx,
                                            );
                                        })),
                                ),
                        ),
                ),
        )
        .into_any_element()
}

fn format_eta(remaining_bytes: u64, bytes_per_sec: u64, locale: Locale) -> Option<String> {
    if remaining_bytes == 0 || bytes_per_sec == 0 {
        return None;
    }
    let secs = remaining_bytes.div_ceil(bytes_per_sec);
    let prefix = tr(locale, "剩余 ", "ETA ");
    if secs < 60 {
        Some(format!("{prefix}{secs}s"))
    } else if secs < 3600 {
        Some(format!("{prefix}{}m {:02}s", secs / 60, secs % 60))
    } else {
        Some(format!(
            "{prefix}{}h {:02}m",
            secs / 3600,
            (secs % 3600) / 60
        ))
    }
}

pub(crate) fn render_progress_overlay(
    transfer: &ActiveTransfer,
    locale: Locale,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let mono_font = cx.theme().mono_font_family.clone();
    let p = &transfer.progress;
    let frac = p.fraction();
    let pct = (frac * 100.0).round() as u32;
    let bar_track_w: f32 = 286.0;
    let bar_fill_w = (bar_track_w * frac).round().clamp(4.0, bar_track_w);

    let (icon, accent) = match p.kind {
        TransferKind::Copy => (LucideIcon::Copy, theme.blue),
        TransferKind::Move => (LucideIcon::ArrowRightLeft, theme.blue),
        TransferKind::DeleteTrash => (LucideIcon::Trash, theme.warning),
        TransferKind::DeletePermanent => (LucideIcon::TriangleAlert, theme.danger),
    };

    let speed_text = if p.bytes_per_sec > 0 {
        format!("{}/s", format_bytes(p.bytes_per_sec))
    } else {
        "—".to_string()
    };
    let eta_text = format_eta(
        p.total_bytes.saturating_sub(p.done_bytes),
        p.bytes_per_sec,
        locale,
    );
    let item_unit = tr(locale, " 项", " items");
    let right_metrics = match eta_text {
        Some(eta) => format!("{speed_text} · {eta}"),
        None => format!(
            "{speed_text} · {}/{}{item_unit}",
            format_count(p.done_items),
            format_count(p.total_items)
        ),
    };
    let bytes_text = if p.total_bytes > 0 {
        format!(
            "{} / {}",
            format_bytes(p.done_bytes),
            format_bytes(p.total_bytes)
        )
    } else {
        format!(
            "{} / {}{item_unit}",
            format_count(p.done_items),
            format_count(p.total_items)
        )
    };

    div()
        .id("transfer-progress-floating")
        .absolute()
        .right(px(16.0))
        .bottom(px(42.0))
        .w(px(312.0))
        .p_3()
        .rounded(px(10.0))
        .bg(theme.popover)
        .border_1()
        .border_color(theme.blue)
        .shadow_lg()
        .on_mouse_down(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .child(
            v_flex()
                .gap_2()
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .gap_1p5()
                                .child(Icon::new(icon).small().text_color(accent))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(theme.foreground)
                                        .truncate()
                                        .child(match locale {
                                            Locale::ZhCn => {
                                                format!("正在{}…", p.kind.label_for(false))
                                            }
                                            Locale::EnUs => {
                                                format!("{}…", p.kind.label_for(true))
                                            }
                                        }),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_none()
                                .items_center()
                                .gap_0p5()
                                .child(
                                    Button::new("transfer-collapse-btn")
                                        .tab_stop(false)
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIcon::Minimize2)
                                        .label(tr(locale, "收起", "Hide"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.set_active_transfer_collapsed(true, cx);
                                        })),
                                )
                                .child(
                                    Button::new("transfer-cancel-btn")
                                        .tab_stop(false)
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIcon::X)
                                        .label(tr(locale, "取消", "Cancel"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.cancel_active_transfer(cx);
                                        })),
                                ),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family(mono_font.clone())
                        .text_color(theme.secondary_foreground)
                        .truncate()
                        .child(if locale.is_en() && p.current_file == "准备执行任务…" {
                            "Preparing transfer…".to_string()
                        } else {
                            p.current_file.clone()
                        }),
                )
                .child(
                    div()
                        .w(px(bar_track_w))
                        .h(px(6.0))
                        .rounded(px(3.0))
                        .bg(theme.muted)
                        .child(div().w(px(bar_fill_w)).h_full().rounded(px(3.0)).bg(accent)),
                )
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .text_xs()
                        .font_family(mono_font)
                        .child(
                            div()
                                .flex_none()
                                .text_color(theme.foreground)
                                .child(format!("{pct}% · {bytes_text}")),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_color(theme.muted_foreground)
                                .child(right_metrics),
                        ),
                ),
        )
        .into_any_element()
}
