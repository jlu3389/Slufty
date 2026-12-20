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
    px, relative,
};
use slufy_core::{CommandId, command_shortcut, format_bytes};
use slufy_i18n::{Locale, tr};
use slufy_net::{
    CredentialVault, ExternalArchiverInfo, FtpProfile, QueueJobStatus, TransferQueueManager,
};
use slufy_plugin_sdk::{CustomColumnSet, PluginHost, PluginKind, ViewModeRule};

use crate::workspace::SlufyWorkspace;

pub(crate) struct FtpModalState {
    pub profiles: Vec<FtpProfile>,
    pub selected_idx: usize,
    pub host_input: Entity<InputState>,
    pub port_input: Entity<InputState>,
    pub user_input: Entity<InputState>,
    pub pass_input: Entity<InputState>,
    pub dir_input: Entity<InputState>,
    pub use_tls: bool,
    pub passive_mode: bool,
    pub status_msg: Option<String>,
    pub focus_handle: FocusHandle,
}

pub(crate) struct QueueModalState {
    pub focus_handle: FocusHandle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PluginModalTab {
    Plugins,
    ViewModes,
}

pub(crate) struct PluginModalState {
    pub tab: PluginModalTab,
    pub ext_archivers: Vec<ExternalArchiverInfo>,
    pub focus_handle: FocusHandle,
}

/// FTP / FTPS Connection Manager Modal (`Ctrl+Shift+F`).
pub(crate) fn render_ftp_modal(
    state: &FtpModalState,
    vault: &CredentialVault,
    locale: Locale,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let mono = cx.theme().mono_font_family.clone();

    let mut profile_list = v_flex().gap_1();
    for (idx, p) in state.profiles.iter().enumerate() {
        let is_sel = idx == state.selected_idx;
        let has_saved_pw = vault.has_secret(&p.id);
        profile_list = profile_list.child(
            v_flex()
                .id(("ftp-prof", idx))
                .px_2p5()
                .py_2()
                .rounded(px(6.0))
                .cursor_pointer()
                .bg(if is_sel {
                    theme.list_active
                } else {
                    theme.secondary
                })
                .border_1()
                .border_color(if is_sel { theme.blue } else { theme.border })
                .hover(|s| s.border_color(theme.blue))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.select_ftp_profile(idx, window, cx);
                    }),
                )
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child(p.display_name(locale.is_en()).to_string()),
                        )
                        .child(
                            div()
                                .flex_none()
                                .px_1p5()
                                .py_0p5()
                                .rounded(px(4.0))
                                .bg(if p.use_tls {
                                    theme.green.alpha(0.18)
                                } else {
                                    theme.blue.alpha(0.16)
                                })
                                .text_xs()
                                .font_family(mono.clone())
                                .text_color(if p.use_tls { theme.green } else { theme.blue })
                                .child(if p.use_tls { "FTPS" } else { "FTP" }),
                        ),
                )
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .gap_1p5()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .font_family(mono.clone())
                                .text_color(theme.muted_foreground)
                                .truncate()
                                .child(format!("{}@{}:{}", p.username, p.host, p.port)),
                        )
                        .when(has_saved_pw, |r| {
                            r.child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(theme.green)
                                    .child(tr(locale, "已存密钥", "Key Saved")),
                            )
                        }),
                ),
        );
    }

    div()
        .id("ftp-modal-backdrop")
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
                this.close_ftp_modal(window, cx);
            }),
        )
        .child(
            v_flex()
                .id("ftp-modal-card")
                .w(px(850.0))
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
                                .child(Icon::new(LucideIcon::Globe).small().text_color(theme.blue))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(theme.foreground)
                                        .child(match locale {
                                            Locale::ZhCn => format!(
                                                "FTP / FTPS 远程连接管理器 ({})",
                                                command_shortcut(CommandId::FTP_CONNECT)
                                                    .unwrap_or("Ctrl+Shift+F")
                                            ),
                                            Locale::EnUs => format!(
                                                "FTP / FTPS Connection Manager ({})",
                                                command_shortcut(CommandId::FTP_CONNECT)
                                                    .unwrap_or("Ctrl+Shift+F")
                                            ),
                                        }),
                                ),
                        )
                        .child(
                            Button::new("ftp-close-x")
                                .tab_stop(false)
                                .xsmall()
                                .ghost()
                                .icon(LucideIcon::X)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_ftp_modal(window, cx);
                                })),
                        ),
                )
                .child(
                    h_flex()
                        .p_4()
                        .gap_4()
                        .items_start()
                        .child(
                            v_flex()
                                .w(px(284.0))
                                .flex_none()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .text_color(theme.secondary_foreground)
                                        .child(tr(locale, "已保存站点配置", "Saved Site Profiles")),
                                )
                                .child(profile_list),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_2p5()
                                .child(
                                    h_flex()
                                        .gap_2()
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
                                                            "服务器地址 (Host)",
                                                            "Server Host",
                                                        )),
                                                )
                                                .child(Input::new(&state.host_input).small()),
                                        )
                                        .child(
                                            v_flex()
                                                .w(px(96.0))
                                                .flex_none()
                                                .gap_1()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(theme.secondary_foreground)
                                                        .child(tr(locale, "端口", "Port")),
                                                )
                                                .child(Input::new(&state.port_input).small()),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .child(
                                            v_flex()
                                                .flex_1()
                                                .gap_1()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(theme.secondary_foreground)
                                                        .child(tr(locale, "用户名", "Username")),
                                                )
                                                .child(Input::new(&state.user_input).small()),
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
                                                            "密码（仅当前会话内存暂存）",
                                                            "Password (session RAM only)",
                                                        )),
                                                )
                                                .child(
                                                    Input::new(&state.pass_input)
                                                        .small()
                                                        .mask_toggle(),
                                                ),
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
                                                    "初始远程目录",
                                                    "Initial Remote Directory",
                                                )),
                                        )
                                        .child(Input::new(&state.dir_input).small()),
                                )
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .items_center()
                                        .child(
                                            Button::new("ftp-opt-tls")
                                                .tab_stop(false)
                                                .xsmall()
                                                .when(state.use_tls, |b| b.primary())
                                                .when(!state.use_tls, |b| b.outline())
                                                .icon(LucideIcon::Lock)
                                                .label(tr(
                                                    locale,
                                                    "显式 FTPS (TLS)",
                                                    "Explicit FTPS (TLS)",
                                                ))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.toggle_ftp_option(0, cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("ftp-opt-pasv")
                                                .tab_stop(false)
                                                .xsmall()
                                                .when(state.passive_mode, |b| b.primary())
                                                .when(!state.passive_mode, |b| b.outline())
                                                .label(tr(
                                                    locale,
                                                    "被动模式 (PASV)",
                                                    "Passive Mode (PASV)",
                                                ))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.toggle_ftp_option(1, cx);
                                                })),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .p_2()
                                        .rounded(px(6.0))
                                        .bg(theme.secondary)
                                        .gap_1p5()
                                        .items_center()
                                        .child(
                                            Icon::new(LucideIcon::Lock)
                                                .xsmall()
                                                .text_color(theme.green),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.muted_foreground)
                                                .child(match locale {
                                                    Locale::ZhCn => format!(
                                                        "密钥策略: {}",
                                                        vault.backend.label_for(false)
                                                    ),
                                                    Locale::EnUs => format!(
                                                        "Credential Policy: {}",
                                                        vault.backend.label_for(true)
                                                    ),
                                                }),
                                        ),
                                )
                                .when_some(state.status_msg.clone(), |el, msg| {
                                    el.child(
                                        div()
                                            .px_2p5()
                                            .py_1p5()
                                            .rounded(px(6.0))
                                            .bg(theme.warning.alpha(0.16))
                                            .text_xs()
                                            .text_color(theme.warning)
                                            .child(msg),
                                    )
                                }),
                        ),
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
                                .child(tr(
                                    locale,
                                    "连接成功后将直接以 VFS 虚拟目录挂载到当前活动面板",
                                    "Mounts directly as a virtual VFS folder in the active pane once connected",
                                )),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    Button::new("ftp-cancel")
                                        .tab_stop(false)
                                        .small()
                                        .ghost()
                                        .label(tr(locale, "取消", "Cancel"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.close_ftp_modal(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("ftp-connect-btn")
                                        .tab_stop(false)
                                        .small()
                                        .primary()
                                        .icon(LucideIcon::Globe)
                                        .label(tr(locale, "连接并挂载面板", "Connect & Mount"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.connect_ftp_modal(window, cx);
                                        })),
                                ),
                        ),
                ),
        )
        .into_any_element()
}

/// Background Transfer Queue Manager Modal (`Ctrl+Shift+Q`).
pub(crate) fn render_queue_modal(
    state: &QueueModalState,
    queue: &TransferQueueManager,
    locale: Locale,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let mono = cx.theme().mono_font_family.clone();

    let mut rows = v_flex().p_3().gap_2();
    for job in &queue.jobs {
        let frac = job.progress_fraction();
        let pct = (frac * 100.0).round() as u32;
        let (status_col, bar_col) = match job.status {
            QueueJobStatus::Running => (theme.blue, theme.blue),
            QueueJobStatus::Paused => (theme.warning, theme.warning),
            QueueJobStatus::Completed => (theme.green, theme.green),
            QueueJobStatus::Failed | QueueJobStatus::Cancelled => (theme.danger, theme.danger),
            QueueJobStatus::Pending => (theme.muted_foreground, theme.muted_foreground),
        };
        let job_id = job.id;
        let can_pause = matches!(
            job.status,
            QueueJobStatus::Running | QueueJobStatus::Paused | QueueJobStatus::Pending
        );
        let speed_lbl = if job.speed_bps > 0 {
            format!(" · {}/s", format_bytes(job.speed_bps))
        } else {
            String::new()
        };
        let resume_lbl = if job.resume_offset > 0 {
            match locale {
                Locale::ZhCn => format!(" · 断点续传起点 {}", format_bytes(job.resume_offset)),
                Locale::EnUs => format!(" · Resume at {}", format_bytes(job.resume_offset)),
            }
        } else {
            String::new()
        };

        rows = rows.child(
            v_flex()
                .p_2p5()
                .gap_1p5()
                .rounded(px(8.0))
                .bg(theme.secondary)
                .border_1()
                .border_color(theme.border)
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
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
                                        .text_color(theme.secondary_foreground)
                                        .child(job.kind.label_for(locale.is_en())),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_xs()
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .text_color(theme.foreground)
                                        .child(job.display_title(locale.is_en()).to_string()),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_none()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    div()
                                        .px_2()
                                        .py_0p5()
                                        .rounded(px(4.0))
                                        .bg(status_col.alpha(0.18))
                                        .text_xs()
                                        .text_color(status_col)
                                        .child(job.status.label_for(locale.is_en())),
                                )
                                .when(can_pause, |r| {
                                    r.child(
                                        Button::new(("q-pause", job_id as usize))
                                            .tab_stop(false)
                                            .xsmall()
                                            .outline()
                                            .label(if job.status == QueueJobStatus::Paused {
                                                tr(locale, "继续", "Resume")
                                            } else {
                                                tr(locale, "暂停", "Pause")
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.toggle_queue_job_pause(job_id, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new(("q-cancel", job_id as usize))
                                            .tab_stop(false)
                                            .xsmall()
                                            .ghost()
                                            .icon(LucideIcon::X)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.cancel_queue_job(job_id, cx);
                                            })),
                                    )
                                }),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family(mono.clone())
                        .text_color(theme.muted_foreground)
                        .truncate()
                        .child(format!("{}  →  {}", job.source, job.destination)),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .flex_1()
                                .h(px(6.0))
                                .rounded(px(3.0))
                                .bg(theme.background)
                                .overflow_hidden()
                                .child(div().h_full().w(relative(frac)).bg(bar_col)),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_xs()
                                .font_family(mono.clone())
                                .text_color(theme.secondary_foreground)
                                .child(format!(
                                    "{pct}% · {} / {}{speed_lbl}{resume_lbl}",
                                    format_bytes(job.done_bytes),
                                    format_bytes(job.total_bytes)
                                )),
                        ),
                ),
        );
    }

    let limit_opts: &[(Option<u64>, &str)] = &[
        (None, tr(locale, "不限速", "Unlimited")),
        (Some(5_120), "5 MB/s"),
        (Some(20_480), "20 MB/s"),
        (Some(51_200), "50 MB/s"),
    ];

    div()
        .id("queue-modal-backdrop")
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
                this.close_queue_modal(window, cx);
            }),
        )
        .child(
            v_flex()
                .id("queue-modal-card")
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
                                        .child(match locale {
                                            Locale::ZhCn => format!(
                                                "后台传输队列管理器 ({}) · {} 项任务",
                                                command_shortcut(CommandId::TRANSFER_QUEUE)
                                                    .unwrap_or("Ctrl+Shift+Q"),
                                                queue.jobs.len()
                                            ),
                                            Locale::EnUs => format!(
                                                "Background Transfer Queue ({}) · {} job(s)",
                                                command_shortcut(CommandId::TRANSFER_QUEUE)
                                                    .unwrap_or("Ctrl+Shift+Q"),
                                                queue.jobs.len()
                                            ),
                                        }),
                                ),
                        )
                        .child(
                            Button::new("queue-close-x")
                                .tab_stop(false)
                                .xsmall()
                                .ghost()
                                .icon(LucideIcon::X)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_queue_modal(window, cx);
                                })),
                        ),
                )
                .child(
                    h_flex()
                        .px_4()
                        .py_2()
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
                                    div().text_xs().text_color(theme.muted_foreground).child(tr(
                                        locale,
                                        "带宽上限:",
                                        "Speed Limit:",
                                    )),
                                )
                                .children(limit_opts.iter().enumerate().map(|(i, (val, lbl))| {
                                    let target = *val;
                                    let active = queue.speed_limit_kbps == target;
                                    Button::new(("q-limit", i))
                                        .tab_stop(false)
                                        .xsmall()
                                        .when(active, |b| b.primary())
                                        .when(!active, |b| b.outline())
                                        .label(*lbl)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.set_queue_speed_limit(target, cx);
                                        }))
                                })),
                        )
                        .child(div().text_xs().text_color(theme.muted_foreground).child(tr(
                            locale,
                            "支持 FTP REST 断点续传与串行限速",
                            "Supports FTP REST resume & serial bandwidth throttling",
                        ))),
                )
                .child(
                    div()
                        .min_h(px(300.0))
                        .max_h(px(540.0))
                        .overflow_hidden()
                        .bg(theme.background)
                        .when(queue.jobs.is_empty(), |d| {
                            d.flex().items_center().justify_center().child(
                                div().text_sm().text_color(theme.muted_foreground).child(tr(
                                    locale,
                                    "当前后台传输队列为空",
                                    "Background transfer queue is empty",
                                )),
                            )
                        })
                        .when(!queue.jobs.is_empty(), |d| d.child(rows)),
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
                            Button::new("queue-clear-done")
                                .tab_stop(false)
                                .small()
                                .ghost()
                                .icon(LucideIcon::Trash)
                                .label(tr(
                                    locale,
                                    "清理已完成/已取消项",
                                    "Clear Finished / Cancelled",
                                ))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.clear_finished_queue_jobs(cx);
                                })),
                        )
                        .child(
                            Button::new("queue-close-btn")
                                .tab_stop(false)
                                .small()
                                .primary()
                                .label(tr(locale, "关闭 (Esc)", "Close (Esc)"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_queue_modal(window, cx);
                                })),
                        ),
                ),
        )
        .into_any_element()
}

/// Plugin Host (WDX / WCX / WFX / WLX) & View Mode Auto-Switch Manager Modal (`Ctrl+Shift+P`).
pub(crate) fn render_plugin_modal(
    state: &PluginModalState,
    host: &PluginHost,
    rules: &[ViewModeRule],
    custom_sets: &[CustomColumnSet],
    locale: Locale,
    cx: &mut Context<SlufyWorkspace>,
) -> AnyElement {
    let theme = cx.theme().colors;
    let mono = cx.theme().mono_font_family.clone();
    let tab = state.tab;

    let body: AnyElement = match tab {
        PluginModalTab::Plugins => {
            let mut list = v_flex().p_3().gap_2();
            for (idx, p) in host.plugins.iter().enumerate() {
                let kind_col = match p.kind {
                    PluginKind::WdxContent => theme.blue,
                    PluginKind::WcxPacker => theme.magenta,
                    PluginKind::WfxVirtualFs => theme.green,
                    PluginKind::WlxOutOfProcViewer => theme.warning,
                };
                let pid = p.id.clone();
                list = list.child(
                    h_flex()
                        .p_2p5()
                        .gap_3()
                        .items_center()
                        .justify_between()
                        .rounded(px(8.0))
                        .bg(theme.secondary)
                        .border_1()
                        .border_color(theme.border)
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .gap_2p5()
                                .child(
                                    div()
                                        .w(px(46.0))
                                        .flex_none()
                                        .py_1()
                                        .rounded(px(5.0))
                                        .bg(kind_col.alpha(0.18))
                                        .flex()
                                        .justify_center()
                                        .text_xs()
                                        .font_family(mono.clone())
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(kind_col)
                                        .child(p.kind.short_code()),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap_0p5()
                                        .child(
                                            h_flex()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                        .text_color(theme.foreground)
                                                        .child(
                                                            p.display_name(locale.is_en())
                                                                .to_string(),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_family(mono.clone())
                                                        .text_color(theme.muted_foreground)
                                                        .child(format!(
                                                            "v{} · ABI v{} · {}",
                                                            p.version,
                                                            p.abi_version,
                                                            p.origin.label_for(locale.is_en())
                                                        )),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.muted_foreground)
                                                .truncate()
                                                .child(p.display_description(locale.is_en())),
                                        ),
                                ),
                        )
                        .child(
                            Button::new(("plg-toggle", idx))
                                .tab_stop(false)
                                .xsmall()
                                .when(p.enabled, |b| b.primary())
                                .when(!p.enabled, |b| b.outline())
                                .label(if p.enabled {
                                    tr(locale, "已启用", "Enabled")
                                } else {
                                    tr(locale, "已停用", "Disabled")
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.toggle_plugin_enabled(&pid, cx);
                                })),
                        ),
                );
            }

            // External CLI Archiver / RAR isolated fallback probe strip
            let mut ext_row = h_flex().gap_2().flex_wrap();
            for tool in &state.ext_archivers {
                ext_row = ext_row.child(
                    h_flex()
                        .px_2p5()
                        .py_1()
                        .gap_1p5()
                        .items_center()
                        .rounded(px(6.0))
                        .bg(theme.background)
                        .border_1()
                        .border_color(theme.border)
                        .text_xs()
                        .child(div().size(px(7.0)).rounded(px(4.0)).bg(if tool.available {
                            theme.green
                        } else {
                            theme.muted_foreground
                        }))
                        .child(div().text_color(theme.foreground).child(tool.kind.label()))
                        .child(
                            div()
                                .text_color(if tool.available {
                                    theme.green
                                } else {
                                    theme.muted_foreground
                                })
                                .child(if tool.available {
                                    tr(locale, "已就绪", "Ready")
                                } else {
                                    tr(locale, "未安装", "Not Installed")
                                }),
                        ),
                );
            }

            list = list.child(
                v_flex()
                    .mt_1()
                    .p_2p5()
                    .gap_1p5()
                    .rounded(px(8.0))
                    .bg(theme.secondary)
                    .border_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(theme.secondary_foreground)
                            .child(tr(
                                locale,
                                "外部隔离解包器探测（RAR / 分卷压缩 CLI 子进程兜底）",
                                "External CLI Archiver Probe (Isolated RAR / Multi-Volume Fallback)",
                            )),
                    )
                    .child(ext_row),
            );
            list.into_any_element()
        }

        PluginModalTab::ViewModes => {
            let mut box_v = v_flex().p_3().gap_2p5();
            box_v = box_v.child(
                div()
                    .text_xs()
                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                    .text_color(theme.secondary_foreground)
                    .child(tr(
                        locale,
                        "目录视图模式自动切换规则",
                        "Directory View Mode Auto-Switch Rules",
                    )),
            );
            for (idx, rule) in rules.iter().enumerate() {
                box_v = box_v.child(
                    h_flex()
                        .p_2p5()
                        .rounded(px(8.0))
                        .bg(theme.secondary)
                        .border_1()
                        .border_color(theme.border)
                        .items_center()
                        .justify_between()
                        .gap_2()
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
                                        .child(rule.display_name(locale.is_en()).to_string()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_family(mono.clone())
                                        .text_color(theme.muted_foreground)
                                        .child(match locale {
                                            Locale::ZhCn => format!(
                                                "匹配关键词: {}  →  {}",
                                                rule.path_pattern,
                                                rule.mode.label_for(false)
                                            ),
                                            Locale::EnUs => format!(
                                                "Match Keywords: {}  →  {}",
                                                rule.path_pattern,
                                                rule.mode.label_for(true)
                                            ),
                                        }),
                                ),
                        )
                        .child(
                            Button::new(("vm-rule-toggle", idx))
                                .tab_stop(false)
                                .xsmall()
                                .when(rule.enabled, |b| b.primary())
                                .when(!rule.enabled, |b| b.outline())
                                .label(if rule.enabled {
                                    tr(locale, "生效中", "Active")
                                } else {
                                    tr(locale, "已关闭", "Off")
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.toggle_view_mode_rule(idx, cx);
                                })),
                        ),
                );
            }
            if let Some(set) = custom_sets.first() {
                let cols_str = set
                    .columns
                    .iter()
                    .map(|c| {
                        format!(
                            "{} {}",
                            CustomColumnSet::display_column_title(c, locale.is_en()),
                            c.field_expr
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("  |  ");
                box_v = box_v.child(
                    v_flex()
                        .p_2p5()
                        .gap_1()
                        .rounded(px(8.0))
                        .bg(theme.background)
                        .border_1()
                        .border_color(theme.border)
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(theme.blue)
                                .child(match locale {
                                    Locale::ZhCn => {
                                        format!("自定义列模板: {}", set.display_name(false))
                                    }
                                    Locale::EnUs => {
                                        format!("Custom Column Set: {}", set.display_name(true))
                                    }
                                }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_family(mono)
                                .text_color(theme.muted_foreground)
                                .child(cols_str),
                        ),
                );
            }
            box_v.into_any_element()
        }
    };

    div()
        .id("plugin-modal-backdrop")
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
                this.close_plugin_modal(window, cx);
            }),
        )
        .child(
            v_flex()
                .id("plugin-modal-card")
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
                                .child(Icon::new(LucideIcon::Archive).small().text_color(theme.blue))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(theme.foreground)
                                        .child(match locale {
                                            Locale::ZhCn => format!(
                                                "跨平台插件宿主与自定义视图中心 ({})",
                                                command_shortcut(CommandId::PLUGIN_MANAGER)
                                                    .unwrap_or("Ctrl+Shift+P")
                                            ),
                                            Locale::EnUs => format!(
                                                "Plugin Host & Custom View Center ({})",
                                                command_shortcut(CommandId::PLUGIN_MANAGER)
                                                    .unwrap_or("Ctrl+Shift+P")
                                            ),
                                        }),
                                ),
                        )
                        .child(
                            Button::new("plugin-close-x")
                                .tab_stop(false)
                                .xsmall()
                                .ghost()
                                .icon(LucideIcon::X)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_plugin_modal(window, cx);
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
                            Button::new("plg-tab-list")
                                .tab_stop(false)
                                .xsmall()
                                .when(tab == PluginModalTab::Plugins, |b| b.primary())
                                .when(tab != PluginModalTab::Plugins, |b| b.ghost())
                                .label(tr(
                                    locale,
                                    "四类插件宿主 (WDX/WCX/WFX/WLX)",
                                    "Plugin Host (WDX/WCX/WFX/WLX)",
                                ))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.set_plugin_modal_tab(PluginModalTab::Plugins, cx);
                                })),
                        )
                        .child(
                            Button::new("plg-tab-views")
                                .tab_stop(false)
                                .xsmall()
                                .when(tab == PluginModalTab::ViewModes, |b| b.primary())
                                .when(tab != PluginModalTab::ViewModes, |b| b.ghost())
                                .label(tr(
                                    locale,
                                    "自定义列与视图自动切换",
                                    "Custom Columns & Auto-Switch",
                                ))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.set_plugin_modal_tab(PluginModalTab::ViewModes, cx);
                                })),
                        ),
                )
                .child(div().min_h(px(340.0)).bg(theme.background).child(body))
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
                                .child(tr(
                                    locale,
                                    "遵循稳定 C ABI v1 规范：WDX/WCX/WFX 进程内加载，WLX 共享内存纹理帧隔离",
                                    "Stable C ABI v1: WDX/WCX/WFX loaded in-proc; WLX isolated via shared-memory RGBA frames",
                                )),
                        )
                        .child(
                            Button::new("plugin-close-btn")
                                .tab_stop(false)
                                .small()
                                .primary()
                                .label(tr(locale, "关闭 (Esc)", "Close (Esc)"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_plugin_modal(window, cx);
                                })),
                        ),
                ),
        )
        .into_any_element()
}
