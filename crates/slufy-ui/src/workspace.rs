use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

use gpui_kit::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Entity, ExternalPaths, FocusHandle,
    Focusable as _, InteractiveElement as _, IntoElement, ListHorizontalSizingBehavior,
    MouseButton, MouseDownEvent, ObjectFit, ParentElement as _, Render, ScrollStrategy,
    SharedString, StatefulInteractiveElement as _, Styled as _, StyledImage as _, Subscription,
    Task, UniformListScrollHandle, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Disableable as _, Icon, Sizable as _, Theme, ThemeMode, TitleBar,
        button::{Button, ButtonVariants as _},
        h_flex, h_resizable,
        input::{Input, InputEvent, InputState},
        kbd::Kbd,
        menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem, ShowContextMenu},
        resizable_panel,
        scroll::{Scrollbar, ScrollbarMode},
        v_flex, v_resizable,
    },
    div, img,
    prelude::FluentBuilder as _,
    px, relative, uniform_list,
};
use nucleo_matcher::{Config, Matcher};
use slufy_archive::{
    ArchiveFormat, detect_archive_format, extract_archive, is_browsable_archive, list_archive_dir,
    pack_files, read_archive_entry_bytes, test_archive_integrity,
};
use slufy_config::{
    HotlistEntry, MacroContext, SavedSortColumn, SavedTab, SlufyConfig, ThemePreference,
    default_config_path, expand_command_macros, import_wincmd_ini, quote_shell_arg,
};
use slufy_core::{
    CommandDef, CommandId, DirEntry, EntryKind, FileCategory, MappedViewer, PanelSide, PanelState,
    SortColumn, TextEncodingChoice, VirtualPaneMode, VolumeInfo, command_shortcut,
    commands::filter_commands, compact_command_shortcut, format_bytes, format_count, list_volumes,
    open_terminal_at, open_with_configured_editor, open_with_default_app, reveal_in_file_manager,
    viewer::ViewerMode,
};
use slufy_i18n::{Locale, strings_for, tr};
use slufy_net::{
    CredentialVault, FtpProfile, FtpVfs, TransferQueueManager, detect_external_archivers,
};
use slufy_ops::{
    ConflictChoice, ConflictReply, ConflictRequest, MrtCaseMode, MrtConfig, MrtPreviewRow,
    MrtUndoRecord, TransferEvent, TransferKind, TransferProgress, TransferSummary,
    execute_batch_rename, preview_batch_rename, spawn_copy, spawn_delete, spawn_dir_size_calc,
    spawn_move, undo_batch_rename,
};
use slufy_platform::{
    DirectoryWatcher, ExternalDragPayload, FileClipboardOp, detect_external_index,
    read_files_from_clipboard, write_files_to_clipboard,
};
use slufy_plugin_sdk::{CustomColumnSet, PluginHost, ViewModeRule};
use slufy_search::{SearchHit, SearchQuery, collect_branch_view_files, run_search};
use slufy_tools::{
    ChecksumAlgorithm, ChecksumEntry, DirTreeState, ExportFormat, SyncAction, SyncOptions,
    apply_file_attrs, combine_files, compare_binary_files, compare_directories, compare_text_files,
    compute_file_checksum, encode_mime_base64, encode_uue, execute_sync, export_entries,
    find_duplicates, format_manifest, inspect_file_attrs, load_descriptions,
    render_printable_html_report_for, set_description, split_file,
};

use crate::{
    actions::*,
    archive_ui::{
        IntegrityModalState, PackDialogState, render_integrity_modal, render_pack_dialog,
    },
    menu_bar::render_menu_toolbar,
    mrt_ui::{MrtModalState, render_mrt_modal},
    nav_ui::{
        NavOverlayKind, NavOverlayState, render_breadcrumb_or_input, render_command_bar,
        render_nav_overlay,
    },
    net_plugin_ui::{
        FtpModalState, PluginModalState, PluginModalTab, QueueModalState, render_ftp_modal,
        render_plugin_modal, render_queue_modal,
    },
    polish_ui::{
        HelpModalState, HelpModalTab, UtilitiesModalState, UtilitiesModalTab, render_help_modal,
        render_utilities_modal,
    },
    search_ui::{SearchModalState, render_search_modal},
    tools_ui::{
        AttrsCommentModalState, ChecksumDupsModalState, ChecksumModalTab, DiffModalState,
        DiffViewMode, SettingsModalState, SettingsTab, SyncModalState, render_attrs_comment_modal,
        render_checksum_dups_modal, render_diff_modal, render_dir_tree_panel,
        render_settings_modal, render_sync_modal, render_thumbnail_grid,
    },
    transfer_ui::{
        ActiveConflict, ActiveTransfer, DragBadge, PaneDragPayload, TransferConfirmDialog,
        render_confirm_dialog, render_conflict_dialog, render_progress_overlay,
    },
};

const ROW_HEIGHT: f32 = 28.0;
const VIEWER_ROW_HEIGHT: f32 = 22.0;
const ROW_PAD_LEFT: f32 = 12.0;
const ROW_PAD_RIGHT: f32 = 16.0;
const COL_ICON_W: f32 = 24.0;
const COL_EXT_W: f32 = 52.0;
const COL_SIZE_W: f32 = 82.0;
const COL_MODIFIED_W: f32 = 130.0;

pub(crate) struct PaneWidgets {
    pub(crate) panel: PanelState,
    list_focus: FocusHandle,
    scroll_handle: UniformListScrollHandle,
    path_input: Entity<InputState>,
    path_editing: bool,
    filter_input: Entity<InputState>,
    descriptions: BTreeMap<String, String>,
}

struct InlineRenameSession {
    side: PanelSide,
    entry_index: u32,
    input: Entity<InputState>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NewEntryKind {
    Directory,
    File,
}

struct NewEntrySession {
    side: PanelSide,
    kind: NewEntryKind,
    input: Entity<InputState>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ContextMenuTarget {
    Entry { side: PanelSide, visible_row: usize },
    Blank { side: PanelSide },
}

pub struct SlufyWorkspace {
    workspace_focus: FocusHandle,
    viewer_focus: FocusHandle,
    left: PaneWidgets,
    right: PaneWidgets,
    active_side: PanelSide,
    volumes: Vec<VolumeInfo>,
    config: SlufyConfig,
    config_path: PathBuf,
    persist_config: bool,
    vertical_split: bool,
    quick_view_open: bool,
    lister_fullscreen: bool,
    viewer: Option<MappedViewer>,
    viewer_error: Option<String>,
    viewer_scroll: UniformListScrollHandle,
    viewer_top_row: usize,
    viewer_zoom: Option<f32>,
    viewer_search_input: Entity<InputState>,
    viewer_search_hits: Vec<usize>,
    viewer_search_cursor: usize,
    palette_open: bool,
    palette_cursor: usize,
    palette_input: Entity<InputState>,
    palette_matcher: Matcher,
    palette_scroll: UniformListScrollHandle,
    nav_overlay: Option<NavOverlayState>,
    cmdline_input: Entity<InputState>,
    watcher: Option<DirectoryWatcher>,
    _watch_task: Option<Task<()>>,
    inline_rename: Option<InlineRenameSession>,
    new_entry: Option<NewEntrySession>,
    transfer_confirm: Option<TransferConfirmDialog>,
    active_transfer: Option<ActiveTransfer>,
    pack_dialog: Option<PackDialogState>,
    integrity_modal: Option<IntegrityModalState>,
    search_modal: Option<SearchModalState>,
    mrt_modal: Option<MrtModalState>,
    last_mrt_undo: Option<MrtUndoRecord>,
    dir_tree_open: bool,
    dir_tree: Option<DirTreeState>,
    dir_tree_scroll: UniformListScrollHandle,
    thumbnail_mode: bool,
    diff_modal: Option<DiffModalState>,
    sync_modal: Option<SyncModalState>,
    checksum_modal: Option<ChecksumDupsModalState>,
    attrs_modal: Option<AttrsCommentModalState>,
    settings_modal: Option<SettingsModalState>,
    ftp_profiles: Vec<FtpProfile>,
    credential_vault: CredentialVault,
    transfer_queue: TransferQueueManager,
    plugin_host: PluginHost,
    view_mode_rules: Vec<ViewModeRule>,
    custom_column_sets: Vec<CustomColumnSet>,
    ftp_modal: Option<FtpModalState>,
    queue_modal: Option<QueueModalState>,
    plugin_modal: Option<PluginModalState>,
    locale: Locale,
    help_modal: Option<HelpModalState>,
    utilities_modal: Option<UtilitiesModalState>,
    dir_size_cancel: Option<Arc<AtomicBool>>,
    _dir_size_task: Option<Task<()>>,
    context_menu_target: Option<ContextMenuTarget>,
    status_notice: Option<String>,
    _subscriptions: Vec<Subscription>,
}

fn saved_sort_to_core(col: SavedSortColumn) -> SortColumn {
    match col {
        SavedSortColumn::Name => SortColumn::Name,
        SavedSortColumn::Ext => SortColumn::Extension,
        SavedSortColumn::Size => SortColumn::Size,
        SavedSortColumn::Modified => SortColumn::Modified,
    }
}

fn core_sort_to_saved(col: SortColumn) -> SavedSortColumn {
    match col {
        SortColumn::Name => SavedSortColumn::Name,
        SortColumn::Extension => SavedSortColumn::Ext,
        SortColumn::Size => SavedSortColumn::Size,
        SortColumn::Modified => SavedSortColumn::Modified,
    }
}

fn restore_panel_from_saved(
    fallback_dir: PathBuf,
    saved_tabs: &[SavedTab],
    saved_active: usize,
    use_saved: bool,
) -> PanelState {
    if !use_saved {
        return PanelState::new(fallback_dir);
    }
    let valid: Vec<&SavedTab> = saved_tabs.iter().filter(|t| t.path.is_dir()).collect();
    if valid.is_empty() {
        return PanelState::new(fallback_dir);
    }
    let mut panel = PanelState::new(valid[0].path.clone());
    for tab in valid.iter().skip(1) {
        panel.open_tab_at(tab.path.clone());
    }
    for (idx, saved) in valid.iter().enumerate() {
        panel.active_tab = idx;
        panel.with_active_tab(|tab, m, s| {
            tab.custom_title = saved.custom_title.clone();
            tab.locked = saved.locked;
            tab.locked_root = saved.locked_root.clone();
            tab.sort_col = saved_sort_to_core(saved.sort_col);
            tab.sort_asc = saved.sort_asc;
            tab.show_hidden = saved.show_hidden;
            tab.rebuild_visible(m, s);
        });
    }
    panel.active_tab = saved_active.min(panel.tabs.len().saturating_sub(1));
    panel
}

impl SlufyWorkspace {
    pub fn new(
        left_dir: PathBuf,
        right_dir: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::new_with_persistence(Some(left_dir), Some(right_dir), false, window, cx)
    }

    pub fn new_with_persistence(
        left_override: Option<PathBuf>,
        right_override: Option<PathBuf>,
        persist_config: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let config_path = default_config_path();
        let config = if persist_config {
            SlufyConfig::load_or_default(&config_path)
        } else {
            SlufyConfig::default()
        };

        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let default_right = {
            let core_src = cwd.join("crates").join("slufy-core").join("src");
            if core_src.is_dir() {
                core_src
            } else {
                cwd.clone()
            }
        };

        let left_panel = restore_panel_from_saved(
            left_override.clone().unwrap_or_else(|| cwd.clone()),
            &config.left_tabs,
            config.left_active_tab,
            persist_config && left_override.is_none(),
        );
        let right_panel = restore_panel_from_saved(
            right_override.clone().unwrap_or(default_right),
            &config.right_tabs,
            config.right_active_tab,
            persist_config && right_override.is_none(),
        );

        let locale = Locale::from_code(&config.locale);
        let i18n = strings_for(locale);
        let left_path_str = left_panel.tab().current_dir.to_string_lossy().into_owned();
        let right_path_str = right_panel.tab().current_dir.to_string_lossy().into_owned();

        let path_placeholder = tr(locale, "输入路径并按回车跳转", "Enter path and press Enter");
        let left_path_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(left_path_str)
                .placeholder(path_placeholder)
        });
        let right_path_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(right_path_str)
                .placeholder(path_placeholder)
        });
        let left_filter_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(i18n.filter_placeholder));
        let right_filter_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(i18n.filter_placeholder));
        let palette_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr(
                locale,
                "搜索命令名称、cm_* 编号或快捷键…",
                "Search commands, cm_* IDs, or shortcuts…",
            ))
        });
        let cmdline_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(i18n.cmdline_placeholder));
        let viewer_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr(locale, "查看器内查找…", "Find in viewer…"))
        });

        let workspace_focus = cx.focus_handle();
        let viewer_focus = cx.focus_handle();
        let left_focus = cx.focus_handle();
        let right_focus = cx.focus_handle();

        let mut subs = Vec::new();

        subs.push(cx.subscribe_in(
            &left_path_input,
            window,
            |this, state, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => {
                    let text = state.read(cx).value().trim().to_string();
                    this.left.path_editing = false;
                    this.navigate_side_to(PanelSide::Left, PathBuf::from(text), window, cx);
                }
                InputEvent::Blur => {
                    this.left.path_editing = false;
                    cx.notify();
                }
                _ => {}
            },
        ));
        subs.push(cx.subscribe_in(
            &right_path_input,
            window,
            |this, state, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => {
                    let text = state.read(cx).value().trim().to_string();
                    this.right.path_editing = false;
                    this.navigate_side_to(PanelSide::Right, PathBuf::from(text), window, cx);
                }
                InputEvent::Blur => {
                    this.right.path_editing = false;
                    cx.notify();
                }
                _ => {}
            },
        ));
        subs.push(cx.subscribe_in(
            &left_filter_input,
            window,
            |this, state, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    let q = state.read(cx).value().to_string();
                    this.left
                        .panel
                        .with_active_tab(|tab, m, s| tab.set_filter(q, m, s));
                    this.left
                        .scroll_handle
                        .scroll_to_item(this.left.panel.tab().cursor, ScrollStrategy::Nearest);
                    this.refresh_preview_if_needed(PanelSide::Left);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    this.focus_pane(PanelSide::Left, window, cx);
                }
                _ => {}
            },
        ));
        subs.push(cx.subscribe_in(
            &right_filter_input,
            window,
            |this, state, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    let q = state.read(cx).value().to_string();
                    this.right
                        .panel
                        .with_active_tab(|tab, m, s| tab.set_filter(q, m, s));
                    this.right
                        .scroll_handle
                        .scroll_to_item(this.right.panel.tab().cursor, ScrollStrategy::Nearest);
                    this.refresh_preview_if_needed(PanelSide::Right);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    this.focus_pane(PanelSide::Right, window, cx);
                }
                _ => {}
            },
        ));
        subs.push(cx.subscribe_in(
            &palette_input,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.palette_cursor = 0;
                    this.palette_scroll.scroll_to_item(0, ScrollStrategy::Top);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    this.confirm_palette_selection(window, cx);
                }
                _ => {}
            },
        ));
        subs.push(cx.subscribe_in(
            &cmdline_input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.run_cmdline_input(window, cx);
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &viewer_search_input,
            window,
            |this, _, event: &InputEvent, _, cx| match event {
                InputEvent::Change => {
                    this.refresh_viewer_search(cx);
                }
                InputEvent::PressEnter { .. } => {
                    this.step_viewer_search(1, cx);
                }
                _ => {}
            },
        ));

        let mut watcher = DirectoryWatcher::new().ok();
        if let Some(w) = &mut watcher {
            w.sync_paths(&[
                left_panel.tab().current_dir.clone(),
                right_panel.tab().current_dir.clone(),
            ]);
        }

        let watch_task = cx.spawn_in(window, async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(450))
                    .await;
                let keep_going = cx
                    .update(|window, cx| {
                        weak.update(cx, |this, cx| {
                            this.poll_directory_watcher(window, cx);
                        })
                        .is_ok()
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        });

        let vertical_split = config.vertical_split;
        let show_dir_tree = config.show_dir_tree;
        let thumbnail_mode = config.thumbnail_mode;
        #[cfg(target_os = "macos")]
        sync_macos_menus(locale, cx);
        let left_descs = load_descriptions(&left_panel.tab().current_dir);
        let right_descs = load_descriptions(&right_panel.tab().current_dir);
        let dir_tree =
            show_dir_tree.then(|| DirTreeState::from_active_dir(&left_panel.tab().current_dir));
        left_focus.focus(window, cx);

        Self {
            workspace_focus,
            viewer_focus,
            left: PaneWidgets {
                panel: left_panel,
                list_focus: left_focus,
                scroll_handle: UniformListScrollHandle::default(),
                path_input: left_path_input,
                path_editing: false,
                filter_input: left_filter_input,
                descriptions: left_descs,
            },
            right: PaneWidgets {
                panel: right_panel,
                list_focus: right_focus,
                scroll_handle: UniformListScrollHandle::default(),
                path_input: right_path_input,
                path_editing: false,
                filter_input: right_filter_input,
                descriptions: right_descs,
            },
            active_side: PanelSide::Left,
            volumes: list_volumes(),
            config,
            config_path,
            persist_config,
            vertical_split,
            quick_view_open: false,
            lister_fullscreen: false,
            viewer: None,
            viewer_error: None,
            viewer_scroll: UniformListScrollHandle::default(),
            viewer_top_row: 0,
            viewer_zoom: None,
            viewer_search_input,
            viewer_search_hits: Vec::new(),
            viewer_search_cursor: 0,
            palette_open: false,
            palette_cursor: 0,
            palette_input,
            palette_matcher: Matcher::new(Config::DEFAULT),
            palette_scroll: UniformListScrollHandle::default(),
            nav_overlay: None,
            cmdline_input,
            watcher,
            _watch_task: Some(watch_task),
            inline_rename: None,
            new_entry: None,
            transfer_confirm: None,
            active_transfer: None,
            pack_dialog: None,
            integrity_modal: None,
            search_modal: None,
            mrt_modal: None,
            last_mrt_undo: None,
            dir_tree_open: show_dir_tree,
            dir_tree,
            dir_tree_scroll: UniformListScrollHandle::default(),
            thumbnail_mode,
            diff_modal: None,
            sync_modal: None,
            checksum_modal: None,
            attrs_modal: None,
            settings_modal: None,
            ftp_profiles: FtpProfile::sample_profiles(),
            credential_vault: CredentialVault::new(),
            transfer_queue: TransferQueueManager::new(),
            plugin_host: PluginHost::with_builtin_plugins(),
            view_mode_rules: ViewModeRule::default_rules(),
            custom_column_sets: CustomColumnSet::default_sets(),
            ftp_modal: None,
            queue_modal: None,
            plugin_modal: None,
            locale,
            help_modal: None,
            utilities_modal: None,
            dir_size_cancel: None,
            _dir_size_task: None,
            context_menu_target: None,
            status_notice: None,
            _subscriptions: subs,
        }
    }

    fn pane(&self, side: PanelSide) -> &PaneWidgets {
        match side {
            PanelSide::Left => &self.left,
            PanelSide::Right => &self.right,
        }
    }

    fn pane_mut(&mut self, side: PanelSide) -> &mut PaneWidgets {
        match side {
            PanelSide::Left => &mut self.left,
            PanelSide::Right => &mut self.right,
        }
    }

    fn active_pane(&self) -> &PaneWidgets {
        self.pane(self.active_side)
    }

    fn active_pane_mut(&mut self) -> &mut PaneWidgets {
        self.pane_mut(self.active_side)
    }

    fn focus_pane(&mut self, side: PanelSide, window: &mut Window, cx: &mut Context<Self>) {
        self.active_side = side;
        let handle = self.pane(side).list_focus.clone();
        handle.focus(window, cx);
        self.refresh_preview_if_needed(side);
        cx.notify();
    }

    fn is_any_text_input_focused(&self, window: &Window, cx: &App) -> bool {
        self.palette_input.focus_handle(cx).is_focused(window)
            || self.cmdline_input.focus_handle(cx).is_focused(window)
            || self.viewer_search_input.focus_handle(cx).is_focused(window)
            || self.left.path_input.focus_handle(cx).is_focused(window)
            || self.right.path_input.focus_handle(cx).is_focused(window)
            || self.left.filter_input.focus_handle(cx).is_focused(window)
            || self.right.filter_input.focus_handle(cx).is_focused(window)
            || self
                .inline_rename
                .as_ref()
                .is_some_and(|s| s.input.focus_handle(cx).is_focused(window))
            || self
                .new_entry
                .as_ref()
                .is_some_and(|s| s.input.focus_handle(cx).is_focused(window))
            || self.transfer_confirm.as_ref().is_some_and(|d| {
                d.dest_input
                    .as_ref()
                    .is_some_and(|inp| inp.focus_handle(cx).is_focused(window))
            })
            || self
                .pack_dialog
                .as_ref()
                .is_some_and(|d| d.archive_name_input.focus_handle(cx).is_focused(window))
            || self.search_modal.as_ref().is_some_and(|s| {
                s.name_input.focus_handle(cx).is_focused(window)
                    || s.content_input.focus_handle(cx).is_focused(window)
            })
            || self.mrt_modal.as_ref().is_some_and(|m| {
                m.name_mask_input.focus_handle(cx).is_focused(window)
                    || m.ext_mask_input.focus_handle(cx).is_focused(window)
                    || m.search_input.focus_handle(cx).is_focused(window)
                    || m.replace_input.focus_handle(cx).is_focused(window)
            })
            || self
                .attrs_modal
                .as_ref()
                .is_some_and(|a| a.comment_input.focus_handle(cx).is_focused(window))
            || self.settings_modal.as_ref().is_some_and(|s| {
                s.editor_input.focus_handle(cx).is_focused(window)
                    || s.ignore_input.focus_handle(cx).is_focused(window)
            })
            || self.ftp_modal.as_ref().is_some_and(|f| {
                f.host_input.focus_handle(cx).is_focused(window)
                    || f.port_input.focus_handle(cx).is_focused(window)
                    || f.user_input.focus_handle(cx).is_focused(window)
                    || f.pass_input.focus_handle(cx).is_focused(window)
                    || f.dir_input.focus_handle(cx).is_focused(window)
            })
            || self
                .utilities_modal
                .as_ref()
                .is_some_and(|u| u.chunk_mb_input.focus_handle(cx).is_focused(window))
    }

    fn has_blocking_modal(&self) -> bool {
        self.palette_open
            || self.nav_overlay.is_some()
            || self.inline_rename.is_some()
            || self.new_entry.is_some()
            || self.transfer_confirm.is_some()
            || self.pack_dialog.is_some()
            || self.integrity_modal.is_some()
            || self.search_modal.is_some()
            || self.mrt_modal.is_some()
            || self.diff_modal.is_some()
            || self.sync_modal.is_some()
            || self.checksum_modal.is_some()
            || self.attrs_modal.is_some()
            || self.settings_modal.is_some()
            || self.ftp_modal.is_some()
            || self.queue_modal.is_some()
            || self.plugin_modal.is_some()
            || self.help_modal.is_some()
            || self.utilities_modal.is_some()
            || self
                .active_transfer
                .as_ref()
                .is_some_and(|t| t.conflict.is_some())
    }

    fn restore_list_focus_if_idle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_blocking_modal() {
            return;
        }
        if self.lister_fullscreen {
            self.viewer_focus.focus(window, cx);
            return;
        }
        if !self.is_any_text_input_focused(window, cx) {
            let handle = self.active_pane().list_focus.clone();
            handle.focus(window, cx);
        }
    }

    fn sync_pane_inputs(&mut self, side: PanelSide, window: &mut Window, cx: &mut Context<Self>) {
        let (path_str, filter_str) = {
            let tab = self.pane(side).panel.tab();
            let path_str = if tab.is_synthetic_100k {
                format!("bench://100k ({})", tab.current_dir.display())
            } else {
                tab.current_dir.to_string_lossy().into_owned()
            };
            (path_str, tab.filter_query.clone())
        };
        let path_input = self.pane(side).path_input.clone();
        let filter_input = self.pane(side).filter_input.clone();
        path_input.update(cx, |s, cx| s.set_value(path_str, window, cx));
        filter_input.update(cx, |s, cx| s.set_value(filter_str, window, cx));
    }

    pub(crate) fn navigate_side_to(
        &mut self,
        side: PanelSide,
        target: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.inline_rename = None;
        self.new_entry = None;
        let (nav_err, navigated_dir) = {
            let pane = self.pane_mut(side);
            pane.path_editing = false;
            pane.panel
                .with_active_tab(|tab, m, s| tab.navigate_to(target, m, s));
            pane.scroll_handle.scroll_to_item(0, ScrollStrategy::Top);
            let err = pane.panel.tab().last_error.clone();
            let dir = err.is_none().then(|| pane.panel.tab().current_dir.clone());
            (err, dir)
        };
        self.status_notice = nav_err;
        if let Some(dir) = navigated_dir {
            self.pane_mut(side).descriptions = load_descriptions(&dir);
            if let Some(tree) = &mut self.dir_tree {
                tree.sync_active_dir(&dir);
            }
            self.config.push_recent_dir(dir);
            self.sync_watched_dirs();
            self.save_config_if_enabled(cx);
        }
        self.sync_pane_inputs(side, window, cx);
        self.focus_pane(side, window, cx);
    }

    fn sync_watched_dirs(&mut self) {
        let Some(w) = &mut self.watcher else {
            return;
        };
        let mut paths = Vec::new();
        if !self.left.panel.tab().is_synthetic_100k {
            paths.push(self.left.panel.tab().current_dir.clone());
        }
        if !self.right.panel.tab().is_synthetic_100k {
            paths.push(self.right.panel.tab().current_dir.clone());
        }
        w.sync_paths(&paths);
    }

    fn poll_directory_watcher(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.active_transfer.is_some() {
            return;
        }
        let Some(watcher) = &self.watcher else {
            return;
        };
        let dirty = watcher.take_dirty_dirs();
        if dirty.is_empty() {
            return;
        }
        let mut reloaded = false;
        for side in [PanelSide::Left, PanelSide::Right] {
            let tab = self.pane(side).panel.tab();
            if tab.is_synthetic_100k {
                continue;
            }
            let dir = tab.current_dir.clone();
            if DirectoryWatcher::matches_dir(&dirty, &dir) {
                let prev_focus = tab.focused_entry().map(|e| e.name.clone());
                self.pane_mut(side).panel.with_active_tab(|t, m, s| {
                    t.reload(m, s);
                    if let Some(name) = prev_focus {
                        t.focus_entry_by_name(&name);
                    }
                });
                reloaded = true;
            }
        }
        if reloaded {
            self.refresh_preview_if_needed(self.active_side);
            cx.notify();
        }
    }

    fn save_config_if_enabled(&mut self, cx: &App) {
        if !self.persist_config {
            return;
        }
        self.config.theme = if cx.theme().is_dark() {
            ThemePreference::Dark
        } else {
            ThemePreference::Light
        };
        self.config.vertical_split = self.vertical_split;
        self.config.left_tabs = self
            .left
            .panel
            .tabs
            .iter()
            .map(|t| SavedTab {
                path: t.current_dir.clone(),
                custom_title: t.custom_title.clone(),
                locked: t.locked,
                locked_root: t.locked_root.clone(),
                sort_col: core_sort_to_saved(t.sort_col),
                sort_asc: t.sort_asc,
                show_hidden: t.show_hidden,
            })
            .collect();
        self.config.left_active_tab = self.left.panel.active_tab;
        self.config.right_tabs = self
            .right
            .panel
            .tabs
            .iter()
            .map(|t| SavedTab {
                path: t.current_dir.clone(),
                custom_title: t.custom_title.clone(),
                locked: t.locked,
                locked_root: t.locked_root.clone(),
                sort_col: core_sort_to_saved(t.sort_col),
                sort_asc: t.sort_asc,
                show_hidden: t.show_hidden,
            })
            .collect();
        self.config.right_active_tab = self.right.panel.active_tab;
        let _ = self.config.save_to_path(&self.config_path);
    }

    pub(crate) fn begin_path_edit(
        &mut self,
        side: PanelSide,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.active_side = side;
        self.pane_mut(side).path_editing = true;
        let input = self.pane(side).path_input.clone();
        let path_str = self
            .pane(side)
            .panel
            .tab()
            .current_dir
            .to_string_lossy()
            .into_owned();
        input.update(cx, |s, cx| s.set_value(path_str, window, cx));
        input.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    pub(crate) fn hotlist_entries(&self) -> Vec<HotlistEntry> {
        self.config.hotlist.clone()
    }

    pub(crate) fn active_history_entries(&self) -> Vec<PathBuf> {
        let mut list = self.active_pane().panel.tab().recent_history_paths();
        for p in &self.config.recent_dirs {
            if !list.contains(p) {
                list.push(p.clone());
            }
        }
        list
    }

    pub(crate) fn open_nav_overlay(
        &mut self,
        kind: NavOverlayKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.palette_open = false;
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        self.nav_overlay = Some(NavOverlayState {
            kind,
            cursor: 0,
            focus_handle,
            scroll_handle: UniformListScrollHandle::default(),
        });
        cx.notify();
    }

    pub(crate) fn close_nav_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.nav_overlay = None;
        self.focus_pane(self.active_side, window, cx);
    }

    pub(crate) fn move_nav_overlay_cursor(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(kind) = self.nav_overlay.as_ref().map(|o| o.kind) else {
            return;
        };
        let len = match kind {
            NavOverlayKind::Hotlist => self.config.hotlist.len(),
            NavOverlayKind::History => self.active_history_entries().len(),
        };
        if len == 0 {
            return;
        }
        if let Some(overlay) = &mut self.nav_overlay {
            let next = (overlay.cursor as isize + delta).clamp(0, len as isize - 1) as usize;
            overlay.cursor = next;
            overlay
                .scroll_handle
                .scroll_to_item(next, ScrollStrategy::Nearest);
        }
        cx.notify();
    }

    pub(crate) fn activate_nav_overlay_index(
        &mut self,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(kind) = self.nav_overlay.as_ref().map(|o| o.kind) else {
            return;
        };
        let side = self.active_side;
        match kind {
            NavOverlayKind::Hotlist => {
                if let Some(entry) = self.config.hotlist.get(ix).cloned() {
                    self.nav_overlay = None;
                    self.navigate_side_to(side, entry.path, window, cx);
                    if let Some(target) = entry.target_path
                        && target.is_dir()
                    {
                        self.navigate_side_to(side.opposite(), target, window, cx);
                        self.focus_pane(side, window, cx);
                    }
                }
            }
            NavOverlayKind::History => {
                let hist = self.active_history_entries();
                if let Some(path) = hist.get(ix).cloned() {
                    self.nav_overlay = None;
                    self.navigate_side_to(side, path, window, cx);
                }
            }
        }
    }

    pub(crate) fn add_active_dir_to_hotlist(&mut self, cx: &mut Context<Self>) {
        let tab = self.active_pane().panel.tab();
        if tab.is_synthetic_100k {
            self.status_notice = Some(
                tr(
                    self.locale,
                    "100K 压测虚拟视图不可加入目录热表",
                    "Cannot add 100K benchmark virtual view to Hotlist",
                )
                .to_string(),
            );
            cx.notify();
            return;
        }
        let dir = tab.current_dir.clone();
        let label = tab.title();
        if self.config.add_hotlist_entry(label.clone(), dir) {
            self.save_config_if_enabled(cx);
            self.status_notice = Some(if self.locale.is_en() {
                format!("Added \"{label}\" to Directory Hotlist")
            } else {
                format!("已将“{label}”添加到目录收藏热表")
            });
        } else {
            self.status_notice = Some(
                tr(
                    self.locale,
                    "该目录已在收藏热表中",
                    "Directory is already in the Hotlist",
                )
                .to_string(),
            );
        }
        cx.notify();
    }

    pub(crate) fn remove_hotlist_index(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.config.remove_hotlist_at(ix);
        if let Some(overlay) = &mut self.nav_overlay {
            let max_ix = self.config.hotlist.len().saturating_sub(1);
            overlay.cursor = overlay.cursor.min(max_ix);
        }
        self.save_config_if_enabled(cx);
        cx.notify();
    }

    pub(crate) fn import_default_wincmd_ini(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Ok(env_path) = std::env::var("SLUFY_WINCMD_INI") {
            candidates.push(PathBuf::from(env_path));
        }
        if let Ok(appdata) = std::env::var("APPDATA") {
            candidates.push(PathBuf::from(appdata).join("GHISLER").join("wincmd.ini"));
        }
        if let Ok(windir) = std::env::var("WINDIR") {
            candidates.push(PathBuf::from(windir).join("wincmd.ini"));
        }

        let Some(found) = candidates.into_iter().find(|p| p.is_file()) else {
            self.status_notice = Some(
                tr(
                    self.locale,
                    "未在本机发现 wincmd.ini（可通过环境变量 SLUFY_WINCMD_INI 指定路径）",
                    "wincmd.ini not found (set SLUFY_WINCMD_INI to specify its path)",
                )
                .to_string(),
            );
            cx.notify();
            return;
        };
        match std::fs::read_to_string(&found) {
            Ok(content) => {
                let report = import_wincmd_ini(&content, &mut self.config);
                self.save_config_if_enabled(cx);
                let tabs_imported = report.left_tabs_imported + report.right_tabs_imported;
                self.status_notice = Some(if self.locale.is_en() {
                    format!(
                        "Imported {} hotlist items and {} tabs from {}",
                        report.hotlist_imported,
                        tabs_imported,
                        found.display()
                    )
                } else {
                    format!(
                        "已从 {} 导入 {} 项收藏热表、{} 个标签页配置",
                        found.display(),
                        report.hotlist_imported,
                        tabs_imported
                    )
                });
            }
            Err(err) => {
                self.status_notice = Some(if self.locale.is_en() {
                    format!("Failed to read wincmd.ini: {err}")
                } else {
                    format!("读取 wincmd.ini 失败: {err}")
                });
            }
        }
        cx.notify();
    }

    fn insert_into_cmdline(
        &mut self,
        full_path: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab = self.active_pane().panel.tab();
        let Some(entry) = tab
            .focused_entry()
            .filter(|e| e.kind != EntryKind::ParentDir)
        else {
            return;
        };
        let token = if full_path {
            quote_shell_arg(&entry.full_path.to_string_lossy())
        } else {
            quote_shell_arg(&entry.name)
        };
        self.cmdline_input.update(cx, |inp, cx| {
            let mut cur = inp.value().to_string();
            if !cur.is_empty() && !cur.ends_with(' ') {
                cur.push(' ');
            }
            cur.push_str(&token);
            cur.push(' ');
            inp.set_value(cur, window, cx);
        });
        self.cmdline_input.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    pub(crate) fn run_cmdline_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.cmdline_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            self.focus_pane(self.active_side, window, cx);
            return;
        }
        let side = self.active_side;
        let src_tab = self.pane(side).panel.tab();
        let dst_tab = self.pane(side.opposite()).panel.tab();
        let macro_ctx = MacroContext {
            source_dir: src_tab.current_dir.clone(),
            target_dir: dst_tab.current_dir.clone(),
            focused_name: src_tab
                .focused_entry()
                .filter(|e| e.kind != EntryKind::ParentDir)
                .map(|e| e.name.clone()),
            selected_names: src_tab
                .selected_or_focused_paths()
                .into_iter()
                .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                .collect(),
        };
        let expanded = expand_command_macros(&raw, &macro_ctx);
        self.config.push_command_history(raw);
        self.save_config_if_enabled(cx);
        self.cmdline_input
            .update(cx, |inp, cx| inp.set_value(String::new(), window, cx));

        // Built-in `cd <dir>` navigates the active pane directly.
        if let Some(rest) = expanded
            .strip_prefix("cd ")
            .or_else(|| expanded.strip_prefix("CD "))
        {
            let trimmed = rest.trim().trim_matches('"');
            let target = if PathBuf::from(trimmed).is_absolute() {
                PathBuf::from(trimmed)
            } else {
                macro_ctx.source_dir.join(trimmed)
            };
            self.navigate_side_to(side, target, window, cx);
            return;
        }

        let work_dir = macro_ctx.source_dir;
        let cmd_for_ui = expanded.clone();
        self.status_notice = Some(if self.locale.is_en() {
            format!("Running command: {cmd_for_ui}")
        } else {
            format!("正在执行命令: {cmd_for_ui}")
        });
        self.focus_pane(side, window, cx);

        cx.spawn_in(window, async move |weak, cx| {
            let output = cx
                .background_executor()
                .spawn(async move {
                    #[cfg(target_os = "windows")]
                    let res = std::process::Command::new("cmd")
                        .args(["/C", &expanded])
                        .current_dir(&work_dir)
                        .output();
                    #[cfg(not(target_os = "windows"))]
                    let res = std::process::Command::new("sh")
                        .args(["-c", &expanded])
                        .current_dir(&work_dir)
                        .output();
                    res
                })
                .await;

            let _ = cx.update(|_window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    let is_en = this.locale.is_en();
                    match output {
                        Ok(out) => {
                            let stdout = String::from_utf8_lossy(&out.stdout);
                            let stderr = String::from_utf8_lossy(&out.stderr);
                            let first_line = stdout
                                .lines()
                                .chain(stderr.lines())
                                .find(|l| !l.trim().is_empty())
                                .map(|l| l.trim().chars().take(80).collect::<String>());
                            let code = out.status.code().unwrap_or(-1);
                            this.status_notice = Some(match first_line {
                                Some(line) if out.status.success() => {
                                    if is_en {
                                        format!("Command completed: {line}")
                                    } else {
                                        format!("命令完成: {line}")
                                    }
                                }
                                Some(line) => {
                                    if is_en {
                                        format!("Command exited with code {code}: {line}")
                                    } else {
                                        format!("命令退出码 {code}: {line}")
                                    }
                                }
                                None if out.status.success() => {
                                    if is_en {
                                        format!("Command succeeded: {cmd_for_ui}")
                                    } else {
                                        format!("命令执行成功: {cmd_for_ui}")
                                    }
                                }
                                None => {
                                    if is_en {
                                        format!("Command failed (exit code {code}): {cmd_for_ui}")
                                    } else {
                                        format!("命令执行失败（退出码 {code}）: {cmd_for_ui}")
                                    }
                                }
                            });
                            this.pane_mut(side)
                                .panel
                                .with_active_tab(|t, m, s| t.reload(m, s));
                        }
                        Err(err) => {
                            this.status_notice = Some(if is_en {
                                format!("Failed to launch command: {err}")
                            } else {
                                format!("启动命令失败: {err}")
                            });
                        }
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    pub(crate) fn exit_virtual_mode_on_side(
        &mut self,
        side: PanelSide,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let prev_archive_name = self.pane(side).panel.tab().vfs_mode.as_ref().and_then(|m| {
            if let VirtualPaneMode::Archive { archive_path, .. } = m {
                archive_path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
            } else {
                None
            }
        });
        self.pane_mut(side).panel.with_active_tab(|tab, m, s| {
            tab.exit_virtual_mode(m, s);
            if let Some(name) = prev_archive_name {
                tab.focus_entry_by_name(&name);
            }
        });
        self.sync_pane_inputs(side, window, cx);
        self.focus_pane(side, window, cx);
    }

    pub(crate) fn enter_archive_on_side(
        &mut self,
        side: PanelSide,
        archive_path: PathBuf,
        inner_dir: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match list_archive_dir(&archive_path, &inner_dir) {
            Ok(vfs_entries) => {
                let dir_entries: Vec<DirEntry> = vfs_entries
                    .into_iter()
                    .map(|e| {
                        DirEntry::from_virtual(
                            e.name,
                            PathBuf::from(e.inner_path),
                            e.is_dir,
                            e.size,
                            e.modified_epoch,
                        )
                    })
                    .collect();
                let count = dir_entries.len();
                let archive_name = archive_path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let mode = VirtualPaneMode::Archive {
                    archive_path,
                    inner_dir,
                };
                self.pane_mut(side)
                    .panel
                    .with_active_tab(|tab, m, s| tab.load_virtual_entries(mode, dir_entries, m, s));
                self.pane(side)
                    .scroll_handle
                    .scroll_to_item(0, ScrollStrategy::Top);
                let view_key = command_shortcut(CommandId::LIST_VIEWER).unwrap_or("F3");
                let copy_key = command_shortcut(CommandId::COPY_FILES).unwrap_or("F5");
                let parent_key = command_shortcut(CommandId::GO_TO_PARENT).unwrap_or("Backspace");
                self.status_notice = Some(if self.locale.is_en() {
                    format!(
                        "Opened archive {archive_name} as virtual folder ({count} items · {view_key} preview, {copy_key} extract, {parent_key} back)"
                    )
                } else {
                    format!(
                        "已作为虚拟目录进入归档 {archive_name}（{count} 项，按 {view_key} 预览、{copy_key} 解压、{parent_key} 返回）"
                    )
                });
                self.sync_pane_inputs(side, window, cx);
                self.focus_pane(side, window, cx);
            }
            Err(err) => {
                self.status_notice = Some(if self.locale.is_en() {
                    format!("Failed to open archive: {err}")
                } else {
                    format!("打开压缩包失败: {err}")
                });
                cx.notify();
            }
        }
    }

    pub(crate) fn open_pack_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let side = self.active_side;
        let src_tab = self.pane(side).panel.tab();
        if src_tab.is_synthetic_100k || src_tab.vfs_mode.is_some() {
            self.status_notice = Some(
                tr(
                    self.locale,
                    "请先在真实本地目录中选择待打包的文件或目录",
                    "Select files or folders in a real local directory before packing",
                )
                .to_string(),
            );
            cx.notify();
            return;
        }
        let sources = src_tab.selected_or_focused_paths();
        if sources.is_empty() {
            let pack_key = command_shortcut(CommandId::PACK_FILES).unwrap_or("Alt+F5");
            self.status_notice = Some(if self.locale.is_en() {
                format!("Select at least one file or folder, then press {pack_key} to pack")
            } else {
                format!("请先选中至少一个文件或目录再按 {pack_key} 打包")
            });
            cx.notify();
            return;
        }
        let dest_dir = self.pane(side.opposite()).panel.tab().current_dir.clone();
        let default_stem = if sources.len() == 1 {
            sources[0]
                .file_stem()
                .or_else(|| sources[0].file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "archive".to_string())
        } else {
            src_tab.title()
        };
        let format = ArchiveFormat::Zip;
        let initial_name = format!("{default_stem}.{}", format.default_extension());
        let locale = self.locale;
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(initial_name)
                .placeholder(tr(
                    locale,
                    "输入输出压缩包文件名…",
                    "Output archive filename…",
                ))
        });
        let focus_handle = cx.focus_handle();
        input.focus_handle(cx).focus(window, cx);
        self.pack_dialog = Some(PackDialogState {
            sources,
            dest_dir,
            format,
            archive_name_input: input,
            focus_handle,
        });
        cx.notify();
    }

    pub(crate) fn set_pack_dialog_format(
        &mut self,
        format: ArchiveFormat,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(dialog) = &mut self.pack_dialog {
            dialog.format = format;
            let current = dialog.archive_name_input.read(cx).value().to_string();
            let stem = current
                .strip_suffix(".tar.gz")
                .or_else(|| current.strip_suffix(".tar.zst"))
                .or_else(|| current.strip_suffix(".tar.xz"))
                .or_else(|| current.strip_suffix(".zip"))
                .or_else(|| current.strip_suffix(".7z"))
                .or_else(|| current.strip_suffix(".tar"))
                .unwrap_or(&current);
            let next_name = format!("{stem}.{}", format.default_extension());
            dialog
                .archive_name_input
                .update(cx, |inp, cx| inp.set_value(next_name, window, cx));
            cx.notify();
        }
    }

    pub(crate) fn close_pack_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pack_dialog = None;
        self.focus_pane(self.active_side, window, cx);
    }

    pub(crate) fn confirm_pack_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.pack_dialog.take() else {
            return;
        };
        let raw_name = dialog
            .archive_name_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if raw_name.is_empty() {
            self.status_notice = Some(
                tr(
                    self.locale,
                    "压缩包文件名不能为空",
                    "Archive filename cannot be empty",
                )
                .to_string(),
            );
            self.focus_pane(self.active_side, window, cx);
            return;
        }
        let dest_archive = dialog.dest_dir.join(&raw_name);
        let sources = dialog.sources;
        let format = dialog.format;
        let side = self.active_side;
        self.status_notice = Some(if self.locale.is_en() {
            format!("Packing {} ({}) in background…", raw_name, format.label())
        } else {
            format!("正在后台打包为 {} ({})…", raw_name, format.label())
        });
        self.focus_pane(side, window, cx);

        cx.spawn_in(window, async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { pack_files(&sources, &dest_archive, format) })
                .await;
            let _ = cx.update(|_window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    let is_en = this.locale.is_en();
                    match result {
                        Ok((count, bytes)) => {
                            this.status_notice = Some(if is_en {
                                format!(
                                    "Packed {raw_name} ({count} items, {} raw)",
                                    format_bytes(bytes)
                                )
                            } else {
                                format!(
                                    "打包完成：{raw_name}（{count} 项，原始 {}）",
                                    format_bytes(bytes)
                                )
                            });
                            this.pane_mut(side.opposite())
                                .panel
                                .with_active_tab(|t, m, s| t.reload(m, s));
                        }
                        Err(err) => {
                            this.status_notice = Some(if is_en {
                                format!("Pack failed: {err}")
                            } else {
                                format!("打包失败: {err}")
                            });
                        }
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    pub(crate) fn unpack_active_archive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let side = self.active_side;
        let dest_dir = self.pane(side.opposite()).panel.tab().current_dir.clone();
        let tab = self.pane(side).panel.tab();

        let (archive_path, inner_prefixes) = match &tab.vfs_mode {
            Some(VirtualPaneMode::Archive { archive_path, .. }) => {
                let selected: Vec<String> = tab
                    .selected_or_focused_paths()
                    .into_iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect();
                (archive_path.clone(), selected)
            }
            _ => {
                let Some(entry) = tab.focused_entry() else {
                    return;
                };
                if !is_browsable_archive(&entry.full_path) {
                    let unpack_key = command_shortcut(CommandId::UNPACK_FILES).unwrap_or("Alt+F9");
                    self.status_notice = Some(if self.locale.is_en() {
                        format!(
                            "Select an archive or enter one first, then press {unpack_key} to extract"
                        )
                    } else {
                        format!("请将光标移动到压缩包上或进入压缩包后再按 {unpack_key} 解压")
                    });
                    cx.notify();
                    return;
                }
                (entry.full_path.clone(), Vec::new())
            }
        };

        let archive_name = archive_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.status_notice = Some(if self.locale.is_en() {
            format!("Extracting {archive_name} in background…")
        } else {
            format!("正在后台解压 {archive_name}…")
        });
        self.focus_pane(side, window, cx);

        cx.spawn_in(window, async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { extract_archive(&archive_path, &inner_prefixes, &dest_dir) })
                .await;
            let _ = cx.update(|_window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    let is_en = this.locale.is_en();
                    match result {
                        Ok((count, bytes)) => {
                            this.status_notice = Some(if is_en {
                                format!(
                                    "Extracted {archive_name} -> {count} files ({})",
                                    format_bytes(bytes)
                                )
                            } else {
                                format!(
                                    "解压完成：{archive_name} -> {count} 个文件 ({})",
                                    format_bytes(bytes)
                                )
                            });
                            this.pane_mut(side.opposite())
                                .panel
                                .with_active_tab(|t, m, s| t.reload(m, s));
                        }
                        Err(err) => {
                            this.status_notice = Some(if is_en {
                                format!("Extract failed: {err}")
                            } else {
                                format!("解压失败: {err}")
                            });
                        }
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    pub(crate) fn test_active_archive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let side = self.active_side;
        let tab = self.pane(side).panel.tab();
        let archive_path = match &tab.vfs_mode {
            Some(VirtualPaneMode::Archive { archive_path, .. }) => archive_path.clone(),
            _ => {
                let Some(entry) = tab
                    .focused_entry()
                    .filter(|e| is_browsable_archive(&e.full_path))
                else {
                    self.status_notice = Some(
                        tr(
                            self.locale,
                            "请先将光标移动到压缩包文件上再校验完整性",
                            "Select an archive file first to test integrity",
                        )
                        .to_string(),
                    );
                    cx.notify();
                    return;
                };
                entry.full_path.clone()
            }
        };
        self.status_notice = Some(if self.locale.is_en() {
            format!("Testing archive integrity: {}…", archive_path.display())
        } else {
            format!("正在校验归档完整性: {}…", archive_path.display())
        });
        cx.notify();

        cx.spawn_in(window, async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { test_archive_integrity(&archive_path) })
                .await;
            let _ = cx.update(|window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    let is_en = this.locale.is_en();
                    match res {
                        Ok(report) => {
                            let focus_handle = cx.focus_handle();
                            focus_handle.focus(window, cx);
                            this.status_notice = Some(if report.is_ok() {
                                if is_en {
                                    format!(
                                        "Integrity passed: all {} entries OK",
                                        report.ok_entries
                                    )
                                } else {
                                    format!("归档校验通过：共 {} 个条目完好", report.ok_entries)
                                }
                            } else if is_en {
                                format!(
                                    "Integrity check found {} corrupted entries",
                                    report.failed_entries.len()
                                )
                            } else {
                                format!("归档校验发现 {} 个损坏条目", report.failed_entries.len())
                            });
                            this.integrity_modal = Some(IntegrityModalState {
                                report,
                                focus_handle,
                            });
                        }
                        Err(err) => {
                            this.status_notice = Some(if is_en {
                                format!("Archive integrity test failed: {err}")
                            } else {
                                format!("校验归档失败: {err}")
                            });
                        }
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    pub(crate) fn close_integrity_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.integrity_modal = None;
        self.focus_pane(self.active_side, window, cx);
    }

    fn refresh_viewer_search(&mut self, cx: &mut Context<Self>) {
        let q = self.viewer_search_input.read(cx).value().to_string();
        if let Some(v) = &self.viewer {
            self.viewer_search_hits = v.find_matching_rows(&q, 5000);
        } else {
            self.viewer_search_hits.clear();
        }
        self.viewer_search_cursor = 0;
        if let Some(&first_row) = self.viewer_search_hits.first() {
            self.viewer_top_row = first_row;
            self.viewer_scroll
                .scroll_to_item(first_row, ScrollStrategy::Center);
        }
        cx.notify();
    }

    fn step_viewer_search(&mut self, delta: isize, cx: &mut Context<Self>) {
        let len = self.viewer_search_hits.len();
        if len == 0 {
            return;
        }
        self.viewer_search_cursor =
            (self.viewer_search_cursor as isize + delta).rem_euclid(len as isize) as usize;
        let row = self.viewer_search_hits[self.viewer_search_cursor];
        self.viewer_top_row = row;
        self.viewer_scroll
            .scroll_to_item(row, ScrollStrategy::Center);
        cx.notify();
    }

    pub(crate) fn open_search_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.active_pane().panel.tab().current_dir.clone();
        let locale = self.locale;
        let name_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value("*".to_string())
                .placeholder(tr(
                    locale,
                    "例如：*.rs、Cargo.* 或正则",
                    "e.g. *.rs, Cargo.*, or regex",
                ))
        });
        let content_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr(
                locale,
                "可选：搜索文件正文关键字…",
                "Optional: search text inside files…",
            ))
        });
        let focus_handle = cx.focus_handle();
        let s1 = cx.subscribe_in(
            &name_input,
            window,
            |this, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.execute_search_modal(window, cx);
                }
            },
        );
        let s2 = cx.subscribe_in(
            &content_input,
            window,
            |this, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.execute_search_modal(window, cx);
                }
            },
        );
        self._subscriptions.push(s1);
        self._subscriptions.push(s2);
        name_input.focus_handle(cx).focus(window, cx);

        self.search_modal = Some(SearchModalState {
            root,
            name_input,
            content_input,
            use_regex: false,
            respect_gitignore: true,
            running: false,
            cancel: Arc::new(AtomicBool::new(false)),
            hits: Vec::new(),
            cursor: 0,
            scroll_handle: UniformListScrollHandle::default(),
            focus_handle,
            _task: None,
        });
        cx.notify();
    }

    pub(crate) fn close_search_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(m) = self.search_modal.take() {
            m.cancel.store(true, Ordering::Relaxed);
        }
        self.focus_pane(self.active_side, window, cx);
    }

    pub(crate) fn toggle_search_regex(&mut self, cx: &mut Context<Self>) {
        if let Some(m) = &mut self.search_modal {
            m.use_regex = !m.use_regex;
            cx.notify();
        }
    }

    pub(crate) fn toggle_search_gitignore(&mut self, cx: &mut Context<Self>) {
        if let Some(m) = &mut self.search_modal {
            m.respect_gitignore = !m.respect_gitignore;
            cx.notify();
        }
    }

    pub(crate) fn search_hits_snapshot(&self) -> Vec<SearchHit> {
        self.search_modal
            .as_ref()
            .map(|m| m.hits.clone())
            .unwrap_or_default()
    }

    pub(crate) fn execute_search_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = &mut self.search_modal else {
            return;
        };
        m.cancel.store(true, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        m.cancel = Arc::clone(&cancel);
        m.running = true;
        m.hits.clear();
        m.cursor = 0;

        let mut query = SearchQuery::for_root(m.root.clone());
        query.name_pattern = m.name_input.read(cx).value().to_string();
        let content_raw = m.content_input.read(cx).value().trim().to_string();
        query.content_query = (!content_raw.is_empty()).then_some(content_raw);
        query.use_regex = m.use_regex;
        query.respect_gitignore = m.respect_gitignore;

        let task = cx.spawn_in(window, async move |weak, cx| {
            let hits = cx
                .background_executor()
                .spawn(async move { run_search(&query, &cancel) })
                .await;
            let _ = cx.update(|_window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    if let Some(modal) = &mut this.search_modal {
                        modal.hits = hits;
                        modal.running = false;
                        modal.cursor = 0;
                        modal.scroll_handle.scroll_to_item(0, ScrollStrategy::Top);
                    }
                    cx.notify();
                });
            });
        });
        if let Some(modal) = &mut self.search_modal {
            modal._task = Some(task);
        }
        cx.notify();
    }

    pub(crate) fn select_search_hit(
        &mut self,
        ix: usize,
        activate: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(m) = &mut self.search_modal {
            m.cursor = ix;
        }
        if activate {
            self.jump_to_selected_search_hit(window, cx);
        } else {
            cx.notify();
        }
    }

    pub(crate) fn jump_to_selected_search_hit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = self
            .search_modal
            .as_ref()
            .and_then(|m| m.hits.get(m.cursor))
            .cloned();
        let Some(hit) = target else {
            return;
        };
        self.search_modal = None;
        let side = self.active_side;
        if hit.is_dir {
            self.navigate_side_to(side, hit.path, window, cx);
        } else if let Some(parent) = hit.path.parent() {
            self.navigate_side_to(side, parent.to_path_buf(), window, cx);
            self.pane_mut(side)
                .panel
                .with_active_tab(|tab, _, _| tab.focus_entry_by_name(&hit.name));
            let cur = self.pane(side).panel.tab().cursor;
            self.pane(side)
                .scroll_handle
                .scroll_to_item(cur, ScrollStrategy::Center);
            cx.notify();
        }
    }

    pub(crate) fn feed_search_hits_to_active_pane(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(modal) = self.search_modal.take() else {
            return;
        };
        let side = self.active_side;
        let count = modal.hits.len();
        let title = modal.name_input.read(cx).value().trim().to_string();
        let label = if title.is_empty() {
            tr(self.locale, "全部匹配", "All Matches").to_string()
        } else {
            title
        };
        let entries: Vec<DirEntry> = modal
            .hits
            .into_iter()
            .map(|h| DirEntry::from_virtual(h.rel_path, h.path, h.is_dir, h.size, h.modified_epoch))
            .collect();
        let mode = VirtualPaneMode::SearchResults {
            title: label,
            root: modal.root,
        };
        self.pane_mut(side)
            .panel
            .with_active_tab(|tab, m, s| tab.load_virtual_entries(mode, entries, m, s));
        self.pane(side)
            .scroll_handle
            .scroll_to_item(0, ScrollStrategy::Top);
        let view_key = command_shortcut(CommandId::LIST_VIEWER).unwrap_or("F3");
        let copy_key = command_shortcut(CommandId::COPY_FILES).unwrap_or("F5");
        let mrt_key = command_shortcut(CommandId::MULTI_RENAME_FILES).unwrap_or("Ctrl+M");
        self.status_notice = Some(if self.locale.is_en() {
            format!(
                "Fed {count} search results to active pane ({view_key} preview, {copy_key} copy, {mrt_key} batch rename)"
            )
        } else {
            format!(
                "已将 {count} 条搜索结果装入当前面板（可直接 {view_key} 预览、{copy_key} 复制或 {mrt_key} 批量重命名）"
            )
        });
        self.sync_pane_inputs(side, window, cx);
        self.focus_pane(side, window, cx);
    }

    pub(crate) fn toggle_branch_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let side = self.active_side;
        if matches!(
            self.pane(side).panel.tab().vfs_mode,
            Some(VirtualPaneMode::BranchView { .. })
        ) {
            self.exit_virtual_mode_on_side(side, window, cx);
            self.status_notice =
                Some(tr(self.locale, "已退出子目录展平视图", "Exited Branch View").to_string());
            cx.notify();
            return;
        }
        let root = self.pane(side).panel.tab().current_dir.clone();
        self.status_notice = Some(if self.locale.is_en() {
            format!(
                "Flattening subdirectories in background: {}…",
                root.display()
            )
        } else {
            format!("正在后台展平所有子目录文件：{}…", root.display())
        });
        cx.notify();

        cx.spawn_in(window, async move |weak, cx| {
            let root_bg = root.clone();
            let files = cx
                .background_executor()
                .spawn(async move { collect_branch_view_files(&root_bg, 25_000) })
                .await;
            let _ = cx.update(|window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    let count = files.len();
                    let entries: Vec<DirEntry> = files
                        .into_iter()
                        .map(|h| {
                            DirEntry::from_virtual(
                                h.rel_path,
                                h.path,
                                false,
                                h.size,
                                h.modified_epoch,
                            )
                        })
                        .collect();
                    let mode = VirtualPaneMode::BranchView { root };
                    this.pane_mut(side).panel.with_active_tab(|tab, m, s| {
                        tab.load_virtual_entries(mode, entries, m, s);
                    });
                    this.pane(side)
                        .scroll_handle
                        .scroll_to_item(0, ScrollStrategy::Top);
                    let branch_key = command_shortcut(CommandId::DIR_BRANCH).unwrap_or("Ctrl+B");
                    let parent_key =
                        command_shortcut(CommandId::GO_TO_PARENT).unwrap_or("Backspace");
                    this.status_notice = Some(if this.locale.is_en() {
                        format!(
                            "Branch view ready: {count} files ({branch_key} or {parent_key} to exit)"
                        )
                    } else {
                        format!(
                            "子目录展平视图已就绪：共 {count} 个文件（按 {branch_key} 或 {parent_key} 返回）"
                        )
                    });
                    this.sync_pane_inputs(side, window, cx);
                    this.focus_pane(side, window, cx);
                });
            });
        })
        .detach();
    }

    pub(crate) fn open_mrt_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let side = self.active_side;
        let tab = self.pane(side).panel.tab();
        if tab.is_synthetic_100k || matches!(tab.vfs_mode, Some(VirtualPaneMode::Archive { .. })) {
            self.status_notice = Some(
                tr(
                    self.locale,
                    "请在真实本地目录或搜索/展平视图中使用批量重命名",
                    "Multi-Rename is available in real local directories or Search/Branch views",
                )
                .to_string(),
            );
            cx.notify();
            return;
        }
        let mut sources = tab.selected_or_focused_paths();
        if sources.len() <= 1 {
            // If user didn't explicitly mark multiple rows, load all visible non-parent entries for instant MRT!
            let all_visible: Vec<PathBuf> = tab
                .visible_indices
                .iter()
                .filter_map(|&ix| {
                    let e = &tab.entries[ix as usize];
                    (e.kind != EntryKind::ParentDir).then(|| e.full_path.clone())
                })
                .collect();
            if !all_visible.is_empty() {
                sources = all_visible;
            }
        }
        if sources.is_empty() {
            self.status_notice = Some(
                tr(
                    self.locale,
                    "当前面板没有可批量重命名的条目",
                    "No items available for Multi-Rename in the active pane",
                )
                .to_string(),
            );
            cx.notify();
            return;
        }

        let locale = self.locale;
        let name_mask_input = cx.new(|cx| InputState::new(window, cx).default_value("[N]"));
        let ext_mask_input = cx.new(|cx| InputState::new(window, cx).default_value("[E]"));
        let search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr(
                locale,
                "查找字符或正则…",
                "Search text or regex…",
            ))
        });
        let replace_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr(locale, "替换为…", "Replace with…"))
        });

        for inp in [
            &name_mask_input,
            &ext_mask_input,
            &search_input,
            &replace_input,
        ] {
            let sub = cx.subscribe_in(inp, window, |this, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.recompute_mrt_preview(cx);
                }
            });
            self._subscriptions.push(sub);
        }

        let focus_handle = cx.focus_handle();
        name_mask_input.focus_handle(cx).focus(window, cx);
        let initial_preview = preview_batch_rename(&sources, &MrtConfig::default());

        self.mrt_modal = Some(MrtModalState {
            sources,
            name_mask_input,
            ext_mask_input,
            search_input,
            replace_input,
            use_regex: false,
            case_mode: MrtCaseMode::Unchanged,
            counter_start: 1,
            counter_step: 1,
            counter_digits: 2,
            preview: initial_preview,
            scroll_handle: UniformListScrollHandle::default(),
            focus_handle,
        });
        cx.notify();
    }

    fn current_mrt_config(&self, cx: &App) -> Option<MrtConfig> {
        let m = self.mrt_modal.as_ref()?;
        Some(MrtConfig {
            name_mask: m.name_mask_input.read(cx).value().to_string(),
            ext_mask: m.ext_mask_input.read(cx).value().to_string(),
            search_text: m.search_input.read(cx).value().to_string(),
            replace_text: m.replace_input.read(cx).value().to_string(),
            use_regex: m.use_regex,
            case_sensitive: false,
            case_mode: m.case_mode,
            counter_start: m.counter_start,
            counter_step: m.counter_step,
            counter_digits: m.counter_digits,
        })
    }

    pub(crate) fn recompute_mrt_preview(&mut self, cx: &mut Context<Self>) {
        let Some(cfg) = self.current_mrt_config(cx) else {
            return;
        };
        if let Some(m) = &mut self.mrt_modal {
            m.preview = preview_batch_rename(&m.sources, &cfg);
        }
        cx.notify();
    }

    pub(crate) fn mrt_preview_snapshot(&self) -> Vec<MrtPreviewRow> {
        self.mrt_modal
            .as_ref()
            .map(|m| m.preview.clone())
            .unwrap_or_default()
    }

    pub(crate) fn set_mrt_case_mode(&mut self, mode: MrtCaseMode, cx: &mut Context<Self>) {
        if let Some(m) = &mut self.mrt_modal {
            m.case_mode = mode;
        }
        self.recompute_mrt_preview(cx);
    }

    pub(crate) fn toggle_mrt_regex(&mut self, cx: &mut Context<Self>) {
        if let Some(m) = &mut self.mrt_modal {
            m.use_regex = !m.use_regex;
        }
        self.recompute_mrt_preview(cx);
    }

    pub(crate) fn append_mrt_token(
        &mut self,
        tok: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(m) = &self.mrt_modal {
            let cur = m.name_mask_input.read(cx).value().to_string();
            let next = format!("{tok}{cur}");
            m.name_mask_input
                .update(cx, |inp, cx| inp.set_value(next, window, cx));
        }
        self.recompute_mrt_preview(cx);
    }

    pub(crate) fn close_mrt_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mrt_modal = None;
        self.focus_pane(self.active_side, window, cx);
    }

    pub(crate) fn execute_mrt_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(modal) = self.mrt_modal.take() else {
            return;
        };
        let side = self.active_side;
        match execute_batch_rename(&modal.preview) {
            Ok(undo) => {
                let count = undo.pairs.len();
                self.last_mrt_undo = Some(undo);
                let mrt_key = command_shortcut(CommandId::MULTI_RENAME_FILES).unwrap_or("Ctrl+M");
                self.status_notice = Some(if self.locale.is_en() {
                    format!(
                        "Batch rename completed: renamed {count} items (undo anytime in {mrt_key})"
                    )
                } else {
                    format!(
                        "批量重命名完成：已安全重命名 {count} 项（可随时在 {mrt_key} 中一键撤销）"
                    )
                });
                self.pane_mut(side)
                    .panel
                    .with_active_tab(|t, m, s| t.reload(m, s));
            }
            Err(err) => {
                self.status_notice = Some(if self.locale.is_en() {
                    format!("Batch rename failed: {err}")
                } else {
                    format!("批量重命名失败: {err}")
                });
            }
        }
        self.focus_pane(side, window, cx);
    }

    pub(crate) fn undo_last_mrt_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(record) = self.last_mrt_undo.take() else {
            return;
        };
        let side = self.active_side;
        match undo_batch_rename(&record) {
            Ok(restored) => {
                self.status_notice = Some(if self.locale.is_en() {
                    format!("Undid last batch rename: restored {restored} items")
                } else {
                    format!("已撤销上次批量重命名，恢复 {restored} 项原名")
                });
                self.mrt_modal = None;
                self.pane_mut(side)
                    .panel
                    .with_active_tab(|t, m, s| t.reload(m, s));
            }
            Err(err) => {
                self.status_notice = Some(if self.locale.is_en() {
                    format!("Undo rename failed: {err}")
                } else {
                    format!("撤销重命名失败: {err}")
                });
            }
        }
        self.focus_pane(side, window, cx);
    }

    fn load_focused_file_into_viewer(&mut self) {
        let (is_bench, archive_ctx, focused_info) = {
            let tab = self.active_pane().panel.tab();
            let info = tab
                .focused_entry()
                .map(|e| (e.kind, e.name.clone(), e.full_path.clone()));
            let archive_ctx = match &tab.vfs_mode {
                Some(VirtualPaneMode::Archive { archive_path, .. }) => Some(archive_path.clone()),
                _ => None,
            };
            (tab.is_synthetic_100k, archive_ctx, info)
        };
        if is_bench {
            self.viewer = None;
            self.viewer_error = Some(
                tr(
                    self.locale,
                    "当前处于 100,000 条内存压测数据集，切回真实目录后可映射预览文件",
                    "Currently in the 100,000-row benchmark view. Switch to a real directory to preview files.",
                )
                .to_string(),
            );
            return;
        }
        let Some((kind, name, target_path)) = focused_info else {
            self.viewer = None;
            self.viewer_error = None;
            return;
        };
        if kind != EntryKind::File {
            self.viewer = None;
            self.viewer_error = Some(if self.locale.is_en() {
                format!("Folder `{name}` cannot be previewed as a file. Move cursor to a file.")
            } else {
                format!("目录项 `{name}` 不可作为文件预览，请将光标移动到文件上")
            });
            return;
        }
        let effective_path = if let Some(archive_path) = archive_ctx {
            let inner = target_path.to_string_lossy().into_owned();
            match read_archive_entry_bytes(&archive_path, &inner, 16 * 1024 * 1024) {
                Ok(bytes) => {
                    let preview_dir = std::env::temp_dir().join("slufy_archive_preview");
                    let _ = std::fs::create_dir_all(&preview_dir);
                    let safe_name =
                        name.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_");
                    let cached = preview_dir.join(safe_name);
                    if let Err(err) = std::fs::write(&cached, bytes) {
                        self.viewer = None;
                        self.viewer_error = Some(if self.locale.is_en() {
                            format!("Failed to write temp archive preview: {err}")
                        } else {
                            format!("写入归档临时预览文件失败: {err}")
                        });
                        return;
                    }
                    cached
                }
                Err(err) => {
                    self.viewer = None;
                    self.viewer_error = Some(if self.locale.is_en() {
                        format!("Failed to read archive entry: {err}")
                    } else {
                        format!("读取归档内文件失败: {err}")
                    });
                    return;
                }
            }
        } else {
            target_path
        };

        if self
            .viewer
            .as_ref()
            .is_some_and(|v| v.path == effective_path)
        {
            return;
        }
        match MappedViewer::open(&effective_path) {
            Ok(mapped) => {
                self.viewer = Some(mapped);
                self.viewer_error = None;
                self.viewer_top_row = 0;
                self.viewer_scroll.scroll_to_item(0, ScrollStrategy::Top);
            }
            Err(err) => {
                self.viewer = None;
                self.viewer_error = Some(err.to_string());
            }
        }
    }

    fn refresh_preview_if_needed(&mut self, side: PanelSide) {
        if side != self.active_side || (!self.quick_view_open && !self.lister_fullscreen) {
            return;
        }
        self.load_focused_file_into_viewer();
    }

    pub fn execute_command(&mut self, id: CommandId, window: &mut Window, cx: &mut Context<Self>) {
        let side = self.active_side;
        match id {
            CommandId::COMMAND_BROWSER => self.toggle_palette(window, cx),
            CommandId::RETURN_ACTION => self.activate_focused_entry(window, cx),
            CommandId::CONTEXT_MENU => {
                self.restore_list_focus_if_idle(window, cx);
                window.dispatch_action(Box::new(ShowContextMenu), cx);
            }
            CommandId::SRC_QUICK_VIEW => {
                self.quick_view_open = !self.quick_view_open;
                if self.quick_view_open {
                    self.refresh_preview_if_needed(side);
                }
                self.restore_list_focus_if_idle(window, cx);
                cx.notify();
            }
            CommandId::LIST_VIEWER => {
                if self.lister_fullscreen {
                    self.lister_fullscreen = false;
                    self.focus_pane(side, window, cx);
                } else {
                    self.load_focused_file_into_viewer();
                    if self.viewer.is_some() {
                        self.lister_fullscreen = true;
                        self.status_notice = None;
                        self.viewer_focus.focus(window, cx);
                    } else {
                        let reason = self.viewer_error.clone().unwrap_or_else(|| {
                            tr(
                                self.locale,
                                "请先将光标移动到真实磁盘文件上再打开 Lister 查看器",
                                "Move cursor to a real file on disk to open Lister viewer",
                            )
                            .to_string()
                        });
                        self.status_notice = Some(reason);
                        self.restore_list_focus_if_idle(window, cx);
                    }
                }
                cx.notify();
            }
            CommandId::EDIT_FILE => self.edit_focused_file(window, cx),
            CommandId::EDIT_NEW_FILE => self.begin_new_entry(NewEntryKind::File, window, cx),
            CommandId::RENAME_SINGLE_FILE => self.begin_inline_rename(window, cx),
            CommandId::MKDIR => self.begin_new_entry(NewEntryKind::Directory, window, cx),
            CommandId::COPY_FILES => {
                if matches!(
                    self.active_pane().panel.tab().vfs_mode,
                    Some(VirtualPaneMode::Archive { .. })
                ) {
                    self.unpack_active_archive(window, cx);
                } else {
                    self.open_transfer_confirm_from_active(TransferKind::Copy, window, cx);
                }
            }
            CommandId::PACK_FILES => {
                self.open_pack_dialog(window, cx);
            }
            CommandId::UNPACK_FILES => {
                self.unpack_active_archive(window, cx);
            }
            CommandId::TEST_ARCHIVE => {
                self.test_active_archive(window, cx);
            }
            CommandId::SEARCH_FOR => {
                self.open_search_modal(window, cx);
            }
            CommandId::DIR_BRANCH => {
                self.toggle_branch_view(window, cx);
            }
            CommandId::MULTI_RENAME_FILES => {
                self.open_mrt_modal(window, cx);
            }
            CommandId::COMPARE_FILES_BY_CONTENT => {
                self.open_diff_modal(window, cx);
            }
            CommandId::FILE_SYNC => {
                self.open_sync_modal(window, cx);
            }
            CommandId::CRC_CREATE | CommandId::CRC_VERIFY => {
                self.open_checksum_modal(ChecksumModalTab::Checksums, window, cx);
            }
            CommandId::FIND_DUPLICATES => {
                self.open_checksum_modal(ChecksumModalTab::Duplicates, window, cx);
            }
            CommandId::SET_ATTRIB | CommandId::EDIT_COMMENT => {
                self.open_attrs_modal(window, cx);
            }
            CommandId::SEPARATE_TREE => {
                self.toggle_dir_tree(window, cx);
            }
            CommandId::SRC_THUMBS => {
                self.toggle_thumbnail_mode(window, cx);
            }
            CommandId::CONFIG_SETTINGS => {
                self.open_settings_modal(window, cx);
            }
            CommandId::EXPORT_FILE_LIST => {
                let entries = &self.active_pane().panel.tab().entries;
                let tsv = export_entries(entries, ExportFormat::Tsv);
                cx.write_to_clipboard(ClipboardItem::new_string(tsv));
                self.status_notice = Some(
                    tr(
                        self.locale,
                        "已将当前面板文件清单（TSV 格式）复制到系统剪贴板",
                        "Copied active pane file list (TSV) to clipboard",
                    )
                    .to_string(),
                );
                cx.notify();
            }
            CommandId::FTP_CONNECT => {
                self.open_ftp_modal(window, cx);
            }
            CommandId::FTP_DISCONNECT => {
                let side = self.active_side;
                self.exit_virtual_mode_on_side(side, window, cx);
            }
            CommandId::TRANSFER_QUEUE => {
                self.open_queue_modal(window, cx);
            }
            CommandId::PLUGIN_MANAGER => {
                self.open_plugin_modal(PluginModalTab::Plugins, window, cx);
            }
            CommandId::CUSTOM_COLUMNS => {
                self.open_plugin_modal(PluginModalTab::ViewModes, window, cx);
            }
            CommandId::DRAG_OUT_EXTERNAL => {
                let paths: Vec<PathBuf> = {
                    let t = self.active_pane().panel.tab();
                    let marked: Vec<PathBuf> = t
                        .marked
                        .iter()
                        .filter_map(|&ix| t.entries.get(ix as usize))
                        .filter(|e| e.kind != EntryKind::ParentDir)
                        .map(|e| e.full_path.clone())
                        .collect();
                    if !marked.is_empty() {
                        marked
                    } else {
                        t.focused_entry()
                            .filter(|e| e.kind != EntryKind::ParentDir)
                            .map(|e| vec![e.full_path.clone()])
                            .unwrap_or_default()
                    }
                };
                match ExternalDragPayload::new(paths) {
                    Ok(payload) => {
                        let uri_list = payload.to_uri_list();
                        cx.write_to_clipboard(ClipboardItem::new_string(uri_list));
                        self.status_notice = Some(if self.locale.is_en() {
                            format!(
                                "Prepared {} external drag payload ({} items, URI list copied to clipboard)",
                                payload.backend_label,
                                payload.paths.len()
                            )
                        } else {
                            format!(
                                "已生成 {} 跨应用拖出载荷（{} 项，URI 清单已同步剪贴板）",
                                payload.backend_label,
                                payload.paths.len()
                            )
                        });
                    }
                    Err(e) => {
                        self.status_notice = Some(if self.locale.is_en() {
                            format!("External drag preparation failed: {e}")
                        } else {
                            format!("跨应用拖出准备失败: {e}")
                        });
                    }
                }
                cx.notify();
            }
            CommandId::HELP_INDEX => {
                self.open_help_modal(HelpModalTab::Shortcuts, window, cx);
            }
            CommandId::SYSTEM_INFO => {
                self.open_help_modal(HelpModalTab::SystemInfo, window, cx);
            }
            CommandId::SPLIT_FILE => {
                self.open_utilities_modal(UtilitiesModalTab::SplitCombine, window, cx);
            }
            CommandId::ENCODE_DECODE_FILE => {
                self.open_utilities_modal(UtilitiesModalTab::EncodeDecode, window, cx);
            }
            CommandId::PRINT_DIR_HTML => {
                self.open_utilities_modal(UtilitiesModalTab::PrintHtml, window, cx);
            }
            CommandId::SWITCH_LANGUAGE => {
                self.locale = self.locale.toggle();
                self.config.locale = self.locale.code().to_string();
                self.sync_locale_placeholders(window, cx);
                self.save_config_if_enabled(cx);
                self.status_notice = Some(match self.locale {
                    Locale::ZhCn => "已切换界面语言为简体中文 (zh-CN)".to_string(),
                    Locale::EnUs => "Switched UI language to English (en-US)".to_string(),
                });
                cx.notify();
            }
            CommandId::MOVE_FILES => {
                self.open_transfer_confirm_from_active(TransferKind::Move, window, cx);
            }
            CommandId::DELETE_FILES => {
                self.open_transfer_confirm_from_active(TransferKind::DeleteTrash, window, cx);
            }
            CommandId::DELETE_PERMANENT => {
                self.open_transfer_confirm_from_active(TransferKind::DeletePermanent, window, cx);
            }
            CommandId::COPY_TO_CLIPBOARD => {
                self.write_active_files_to_clipboard(FileClipboardOp::Copy, window, cx);
            }
            CommandId::CUT_TO_CLIPBOARD => {
                self.write_active_files_to_clipboard(FileClipboardOp::Cut, window, cx);
            }
            CommandId::PASTE_FROM_CLIPBOARD => {
                self.paste_files_from_clipboard(window, cx);
            }
            CommandId::COUNT_DIR_CONTENT => {
                let dirs = self.active_pane().panel.tab().visible_directory_paths();
                if dirs.is_empty() {
                    self.status_notice = Some(
                        tr(
                            self.locale,
                            "当前面板没有可统计的子目录",
                            "No subdirectories to calculate in active pane",
                        )
                        .to_string(),
                    );
                    self.restore_list_focus_if_idle(window, cx);
                    cx.notify();
                } else {
                    self.status_notice = Some(if self.locale.is_en() {
                        format!(
                            "Calculating size of {} subdirectories in background…",
                            dirs.len()
                        )
                    } else {
                        format!("正在后台统计 {} 个子目录占用空间…", dirs.len())
                    });
                    self.spawn_dir_size_for_paths(side, dirs, window, cx);
                    self.restore_list_focus_if_idle(window, cx);
                    cx.notify();
                }
            }
            CommandId::REVEAL_IN_SHELL => {
                let tab = self.active_pane().panel.tab();
                if tab.is_synthetic_100k {
                    self.status_notice = Some(
                        tr(
                            self.locale,
                            "100K 内存压测虚拟条目不在磁盘上，请返回真实目录后定位",
                            "100K benchmark virtual entries are not on disk; return to a real folder first",
                        )
                        .to_string(),
                    );
                } else {
                    let target = tab
                        .focused_entry()
                        .filter(|e| e.kind != EntryKind::ParentDir)
                        .map(|e| e.full_path.clone())
                        .unwrap_or_else(|| tab.current_dir.clone());
                    match reveal_in_file_manager(&target) {
                        Ok(()) => {
                            #[cfg(target_os = "macos")]
                            let prefix =
                                tr(self.locale, "已在 Finder 中定位", "Revealed in Finder");
                            #[cfg(not(target_os = "macos"))]
                            let prefix = tr(
                                self.locale,
                                "已在资源管理器中定位",
                                "Revealed in File Manager",
                            );
                            self.status_notice = Some(format!("{prefix}: {}", target.display()));
                        }
                        Err(err) => {
                            self.status_notice = Some(err.to_string());
                        }
                    }
                }
                self.restore_list_focus_if_idle(window, cx);
                cx.notify();
            }
            CommandId::EXECUTE_DOS => {
                let dir = self.active_pane().panel.tab().current_dir.clone();
                match open_terminal_at(&dir) {
                    Ok(()) => {
                        self.status_notice = Some(if self.locale.is_en() {
                            format!("Opened terminal at: {}", dir.display())
                        } else {
                            format!("已在终端打开目录: {}", dir.display())
                        });
                    }
                    Err(err) => {
                        self.status_notice = Some(err.to_string());
                    }
                }
                self.restore_list_focus_if_idle(window, cx);
                cx.notify();
            }
            CommandId::COPY_FULL_NAMES_TO_CLIP | CommandId::COPY_NAMES_TO_CLIP => {
                let paths = self.active_pane().panel.tab().selected_or_focused_paths();
                if paths.is_empty() {
                    self.status_notice = Some(
                        tr(
                            self.locale,
                            "没有可复制的文件或目录",
                            "No files or folders to copy",
                        )
                        .to_string(),
                    );
                } else {
                    let full = id == CommandId::COPY_FULL_NAMES_TO_CLIP;
                    let text = paths
                        .iter()
                        .map(|p| {
                            if full {
                                p.to_string_lossy().into_owned()
                            } else {
                                p.file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .into_owned()
                            }
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    self.status_notice = Some(if self.locale.is_en() {
                        format!("Copied {} path(s) to clipboard", paths.len())
                    } else {
                        format!("已复制 {} 项路径到剪贴板", paths.len())
                    });
                }
                self.restore_list_focus_if_idle(window, cx);
                cx.notify();
            }
            CommandId::QUICK_FILTER => {
                let input = self.active_pane().filter_input.clone();
                input.focus_handle(cx).focus(window, cx);
                cx.notify();
            }
            CommandId::EDIT_PATH => {
                self.begin_path_edit(side, window, cx);
            }
            CommandId::DIRECTORY_HOTLIST => {
                self.open_nav_overlay(NavOverlayKind::Hotlist, window, cx);
            }
            CommandId::DIRECTORY_HISTORY => {
                self.open_nav_overlay(NavOverlayKind::History, window, cx);
            }
            CommandId::VERTICAL_PANELS => {
                self.vertical_split = !self.vertical_split;
                self.save_config_if_enabled(cx);
                self.status_notice = Some(
                    if self.vertical_split {
                        tr(
                            self.locale,
                            "已切换为上下并排面板布局",
                            "Switched to vertical (top/bottom) split layout",
                        )
                    } else {
                        tr(
                            self.locale,
                            "已切换为左右并排面板布局",
                            "Switched to horizontal (left/right) split layout",
                        )
                    }
                    .to_string(),
                );
                self.restore_list_focus_if_idle(window, cx);
                cx.notify();
            }
            CommandId::FOCUS_CMDLINE => {
                self.cmdline_input.focus_handle(cx).focus(window, cx);
                cx.notify();
            }
            CommandId::INSERT_FILENAME_CMDLINE => {
                self.insert_into_cmdline(false, window, cx);
            }
            CommandId::INSERT_FULLPATH_CMDLINE => {
                self.insert_into_cmdline(true, window, cx);
            }
            CommandId::EXCHANGE_PANELS => {
                std::mem::swap(&mut self.left.panel, &mut self.right.panel);
                self.sync_pane_inputs(PanelSide::Left, window, cx);
                self.sync_pane_inputs(PanelSide::Right, window, cx);
                self.refresh_preview_if_needed(side);
                self.restore_list_focus_if_idle(window, cx);
                cx.notify();
            }
            CommandId::MATCH_SRC => {
                let src_dir = self.active_pane().panel.tab().current_dir.clone();
                let dst = side.opposite();
                self.navigate_side_to(dst, src_dir, window, cx);
                self.focus_pane(side, window, cx);
            }
            CommandId::REREAD_SOURCE => {
                self.volumes = list_volumes();
                self.active_pane_mut()
                    .panel
                    .with_active_tab(|tab, m, s| tab.reload(m, s));
                self.sync_pane_inputs(side, window, cx);
                self.refresh_preview_if_needed(side);
                self.restore_list_focus_if_idle(window, cx);
                cx.notify();
            }
            CommandId::GO_TO_PARENT => {
                let vfs_mode = self.active_pane().panel.tab().vfs_mode.clone();
                if let Some(mode) = vfs_mode {
                    match mode {
                        VirtualPaneMode::Archive {
                            archive_path,
                            inner_dir,
                        } => {
                            let trimmed = inner_dir.trim_matches('/');
                            if trimmed.is_empty() {
                                self.exit_virtual_mode_on_side(side, window, cx);
                            } else {
                                let parent_inner = trimmed
                                    .rsplit_once('/')
                                    .map(|(p, _)| p.to_string())
                                    .unwrap_or_default();
                                self.enter_archive_on_side(
                                    side,
                                    archive_path,
                                    parent_inner,
                                    window,
                                    cx,
                                );
                            }
                            return;
                        }
                        _ => {
                            self.exit_virtual_mode_on_side(side, window, cx);
                            return;
                        }
                    }
                }
                let cursor = {
                    let pane = self.active_pane_mut();
                    pane.panel.with_active_tab(|tab, m, s| tab.go_parent(m, s));
                    pane.panel.tab().cursor
                };
                self.active_pane()
                    .scroll_handle
                    .scroll_to_item(cursor, ScrollStrategy::Nearest);
                self.sync_pane_inputs(side, window, cx);
                self.refresh_preview_if_needed(side);
                self.restore_list_focus_if_idle(window, cx);
                cx.notify();
            }
            CommandId::GO_TO_ROOT => {
                self.active_pane_mut()
                    .panel
                    .with_active_tab(|tab, m, s| tab.go_root(m, s));
                self.active_pane()
                    .scroll_handle
                    .scroll_to_item(0, ScrollStrategy::Top);
                self.sync_pane_inputs(side, window, cx);
                self.refresh_preview_if_needed(side);
                self.restore_list_focus_if_idle(window, cx);
                cx.notify();
            }
            CommandId::GO_TO_PREV_DIR => {
                self.active_pane_mut()
                    .panel
                    .with_active_tab(|tab, m, s| tab.go_back(m, s));
                self.sync_pane_inputs(side, window, cx);
                self.refresh_preview_if_needed(side);
                self.restore_list_focus_if_idle(window, cx);
                cx.notify();
            }
            CommandId::GO_TO_NEXT_DIR => {
                self.active_pane_mut()
                    .panel
                    .with_active_tab(|tab, m, s| tab.go_forward(m, s));
                self.sync_pane_inputs(side, window, cx);
                self.refresh_preview_if_needed(side);
                self.restore_list_focus_if_idle(window, cx);
                cx.notify();
            }
            CommandId::OPEN_NEW_TAB => {
                self.active_pane_mut().panel.open_new_tab();
                self.sync_watched_dirs();
                self.save_config_if_enabled(cx);
                self.sync_pane_inputs(side, window, cx);
                self.focus_pane(side, window, cx);
            }
            CommandId::OPEN_TAB_BACKGROUND => {
                let dir = self.active_pane().panel.tab().current_dir.clone();
                self.active_pane_mut().panel.open_tab_in_background(dir);
                self.save_config_if_enabled(cx);
                self.status_notice = Some(
                    tr(
                        self.locale,
                        "已在后台新建当前目录标签页",
                        "Opened current folder in a new background tab",
                    )
                    .to_string(),
                );
                self.focus_pane(side, window, cx);
            }
            CommandId::OPEN_DIR_IN_NEW_TAB => {
                let target_dir = {
                    let tab = self.active_pane().panel.tab();
                    if tab.is_synthetic_100k {
                        None
                    } else {
                        tab.focused_entry()
                            .filter(|e| e.kind.is_dir_like())
                            .map(|e| e.full_path.clone())
                    }
                };
                if let Some(dir) = target_dir {
                    self.active_pane_mut().panel.open_tab_at(dir);
                } else {
                    self.active_pane_mut().panel.open_new_tab();
                }
                self.sync_watched_dirs();
                self.save_config_if_enabled(cx);
                self.sync_pane_inputs(side, window, cx);
                self.focus_pane(side, window, cx);
            }
            CommandId::CLOSE_CURRENT_TAB => {
                let closed = self.active_pane_mut().panel.close_active_tab();
                if !closed && self.active_pane().panel.tab().locked {
                    self.status_notice = Some(
                        tr(
                            self.locale,
                            "当前标签页已锁定，请先在标签右键菜单解锁后再关闭",
                            "Current tab is locked; unlock it from the tab menu before closing",
                        )
                        .to_string(),
                    );
                } else {
                    self.sync_watched_dirs();
                    self.save_config_if_enabled(cx);
                }
                self.sync_pane_inputs(side, window, cx);
                self.focus_pane(side, window, cx);
            }
            CommandId::TOGGLE_TAB_LOCK => {
                let active_ix = self.active_pane().panel.active_tab;
                let locked = self.active_pane_mut().panel.toggle_lock_tab(active_ix);
                self.save_config_if_enabled(cx);
                self.status_notice = Some(
                    if locked {
                        tr(
                            self.locale,
                            "已锁定当前标签页（防止误关）",
                            "Locked current tab (protected from closing)",
                        )
                    } else {
                        tr(self.locale, "已解锁当前标签页", "Unlocked current tab")
                    }
                    .to_string(),
                );
                self.focus_pane(side, window, cx);
            }
            CommandId::CLOSE_DUPLICATE_TABS => {
                let removed = self.active_pane_mut().panel.close_duplicate_tabs();
                self.save_config_if_enabled(cx);
                self.status_notice = Some(if removed > 0 {
                    if self.locale.is_en() {
                        format!("Closed {removed} duplicate folder tab(s)")
                    } else {
                        format!("已关闭 {removed} 个重复目录标签页")
                    }
                } else {
                    tr(
                        self.locale,
                        "当前面板没有可关闭的重复标签页",
                        "No duplicate tabs to close in active pane",
                    )
                    .to_string()
                });
                self.sync_pane_inputs(side, window, cx);
                self.focus_pane(side, window, cx);
            }
            CommandId::SWITCH_NEXT_TAB => {
                self.active_pane_mut().panel.switch_tab_offset(1);
                self.sync_pane_inputs(side, window, cx);
                self.focus_pane(side, window, cx);
            }
            CommandId::SWITCH_PREV_TAB => {
                self.active_pane_mut().panel.switch_tab_offset(-1);
                self.sync_pane_inputs(side, window, cx);
                self.focus_pane(side, window, cx);
            }
            CommandId::SELECT_ALL => {
                self.active_pane_mut()
                    .panel
                    .with_active_tab(|tab, _, _| tab.select_all_visible());
                self.restore_list_focus_if_idle(window, cx);
                cx.notify();
            }
            CommandId::CLEAR_ALL => {
                self.active_pane_mut()
                    .panel
                    .with_active_tab(|tab, _, _| tab.clear_marks());
                self.restore_list_focus_if_idle(window, cx);
                cx.notify();
            }
            CommandId::EXCHANGE_SELECTION => {
                self.active_pane_mut()
                    .panel
                    .with_active_tab(|tab, _, _| tab.invert_visible_marks());
                self.restore_list_focus_if_idle(window, cx);
                cx.notify();
            }
            CommandId::SELECT_CURRENT_EXT => {
                self.active_pane_mut()
                    .panel
                    .with_active_tab(|tab, _, _| tab.mark_same_extension());
                self.restore_list_focus_if_idle(window, cx);
                cx.notify();
            }
            CommandId::SRC_BY_NAME => {
                self.sort_active_by(SortColumn::Name, cx);
                self.restore_list_focus_if_idle(window, cx);
            }
            CommandId::SRC_BY_EXT => {
                self.sort_active_by(SortColumn::Extension, cx);
                self.restore_list_focus_if_idle(window, cx);
            }
            CommandId::SRC_BY_DATETIME => {
                self.sort_active_by(SortColumn::Modified, cx);
                self.restore_list_focus_if_idle(window, cx);
            }
            CommandId::SRC_BY_SIZE => {
                self.sort_active_by(SortColumn::Size, cx);
                self.restore_list_focus_if_idle(window, cx);
            }
            CommandId::SRC_NEG_ORDER => {
                let col = self.active_pane().panel.tab().sort_col;
                self.sort_active_by(col, cx);
                self.restore_list_focus_if_idle(window, cx);
            }
            CommandId::SWITCH_HID_SYS => {
                self.active_pane_mut().panel.with_active_tab(|tab, m, s| {
                    tab.show_hidden = !tab.show_hidden;
                    tab.rebuild_visible(m, s);
                });
                self.restore_list_focus_if_idle(window, cx);
                cx.notify();
            }
            CommandId::SWITCH_DARK_MODE => {
                let next = if cx.theme().is_dark() {
                    ThemeMode::Light
                } else {
                    ThemeMode::Dark
                };
                self.config.theme = if next == ThemeMode::Light {
                    ThemePreference::Light
                } else {
                    ThemePreference::Dark
                };
                Theme::change(next, Some(window), cx);
                Theme::set_scrollbar_mode(ScrollbarMode::Always, cx);
                self.save_config_if_enabled(cx);
                self.restore_list_focus_if_idle(window, cx);
                cx.notify();
            }
            CommandId::TOGGLE_BENCH_100K => {
                let is_bench = self.active_pane().panel.tab().is_synthetic_100k;
                self.active_pane_mut().panel.with_active_tab(|tab, m, s| {
                    if is_bench {
                        tab.is_synthetic_100k = false;
                        tab.reload(m, s);
                    } else {
                        tab.load_synthetic_100k(m, s);
                    }
                });
                let load_ms = self.active_pane().panel.tab().last_load_ms;
                let filter_ms = self.active_pane().panel.tab().last_filter_ms;
                self.status_notice = if is_bench {
                    Some(
                        tr(
                            self.locale,
                            "已退出 100K 压测数据集，返回真实磁盘目录",
                            "Exited 100K benchmark view, returned to local directory",
                        )
                        .to_string(),
                    )
                } else {
                    Some(if self.locale.is_en() {
                        format!(
                            "Loaded 100,000 virtual entries (generate + natural sort key {:.1} ms, view {:.1} ms)",
                            load_ms, filter_ms
                        )
                    } else {
                        format!(
                            "已载入 100,000 条虚拟目录条目（生成+自然排序键 {:.1} ms，排序视图 {:.1} ms）",
                            load_ms, filter_ms
                        )
                    })
                };
                self.active_pane()
                    .scroll_handle
                    .scroll_to_item(0, ScrollStrategy::Top);
                self.sync_pane_inputs(side, window, cx);
                self.focus_pane(side, window, cx);
            }
            _ => {}
        }
    }

    fn sort_active_by(&mut self, col: SortColumn, cx: &mut Context<Self>) {
        let cursor = {
            let pane = self.active_pane_mut();
            pane.panel
                .with_active_tab(|tab, m, s| tab.set_sort(col, m, s));
            pane.panel.tab().cursor
        };
        self.active_pane()
            .scroll_handle
            .scroll_to_item(cursor, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn move_active_cursor(&mut self, delta: isize, cx: &mut Context<Self>) {
        let side = self.active_side;
        let cursor = {
            let pane = self.active_pane_mut();
            pane.panel
                .with_active_tab(|tab, _, _| tab.move_cursor(delta));
            pane.panel.tab().cursor
        };
        self.active_pane()
            .scroll_handle
            .scroll_to_item(cursor, ScrollStrategy::Nearest);
        self.refresh_preview_if_needed(side);
        cx.notify();
    }

    pub(crate) fn activate_focused_entry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let side = self.active_side;
        let Some(entry) = self.active_pane().panel.tab().focused_entry().cloned() else {
            return;
        };
        match entry.kind {
            EntryKind::ParentDir => {
                self.execute_command(CommandId::GO_TO_PARENT, window, cx);
            }
            EntryKind::Directory => {
                let vfs_mode = self.active_pane().panel.tab().vfs_mode.clone();
                if let Some(VirtualPaneMode::Archive { archive_path, .. }) = vfs_mode {
                    let inner = entry.full_path.to_string_lossy().into_owned();
                    self.enter_archive_on_side(side, archive_path, inner, window, cx);
                } else if self.active_pane().panel.tab().is_synthetic_100k {
                    let parent_key =
                        command_shortcut(CommandId::GO_TO_PARENT).unwrap_or("Backspace");
                    self.status_notice = Some(if self.locale.is_en() {
                        format!(
                            "Benchmark virtual folder `{}` (press {parent_key} to return to real folder)",
                            entry.name
                        )
                    } else {
                        format!(
                            "压测虚拟目录项 `{}`（按 {parent_key} 返回真实目录）",
                            entry.name
                        )
                    });
                    cx.notify();
                } else {
                    self.navigate_side_to(side, entry.full_path, window, cx);
                }
            }
            EntryKind::File | EntryKind::Symlink => {
                let vfs_mode = self.active_pane().panel.tab().vfs_mode.clone();
                if matches!(vfs_mode, Some(VirtualPaneMode::Archive { .. })) {
                    self.execute_command(CommandId::LIST_VIEWER, window, cx);
                    return;
                }
                if self.active_pane().panel.tab().is_synthetic_100k {
                    self.status_notice = Some(if self.locale.is_en() {
                        format!(
                            "Benchmark virtual file `{}` is not on disk; switch to a real folder to open",
                            entry.name
                        )
                    } else {
                        format!(
                            "压测虚拟文件 `{}` 不在磁盘上，切回真实目录后可调用系统程序打开",
                            entry.name
                        )
                    });
                } else if is_browsable_archive(&entry.full_path) {
                    self.enter_archive_on_side(side, entry.full_path, String::new(), window, cx);
                    return;
                } else {
                    match open_with_default_app(&entry.full_path) {
                        Ok(()) => {
                            self.status_notice = Some(if self.locale.is_en() {
                                format!("Opened with default app: {}", entry.name)
                            } else {
                                format!("已调用系统默认程序打开: {}", entry.name)
                            });
                        }
                        Err(err) => {
                            self.status_notice = Some(err.to_string());
                        }
                    }
                }
                self.restore_list_focus_if_idle(window, cx);
                cx.notify();
            }
        }
    }

    fn edit_focused_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.active_pane().panel.tab();
        if tab.is_synthetic_100k {
            self.status_notice = Some(
                tr(
                    self.locale,
                    "100K 内存压测虚拟文件无法用外部编辑器打开，请先返回真实目录",
                    "Cannot open 100K benchmark virtual files in an external editor; return to a real folder first",
                )
                .to_string(),
            );
            self.restore_list_focus_if_idle(window, cx);
            cx.notify();
            return;
        }
        let Some(entry) = tab.focused_entry().cloned() else {
            return;
        };
        if entry.kind.is_dir_like() {
            let edit_key = command_shortcut(CommandId::EDIT_FILE).unwrap_or("F4");
            self.status_notice = Some(if self.locale.is_en() {
                format!("Move cursor to a file and press {edit_key} to launch the text editor")
            } else {
                format!("请将光标移动到文件上再按 {edit_key} 启动文本编辑器")
            });
            self.restore_list_focus_if_idle(window, cx);
            cx.notify();
            return;
        }
        match open_with_configured_editor(&entry.full_path, self.config.editor_command.as_deref()) {
            Ok(()) => {
                self.status_notice = Some(if self.locale.is_en() {
                    format!("Opened in text editor: {}", entry.name)
                } else {
                    format!("已调用文本编辑器打开: {}", entry.name)
                });
            }
            Err(err) => {
                self.status_notice = Some(err.to_string());
            }
        }
        self.restore_list_focus_if_idle(window, cx);
        cx.notify();
    }

    fn mark_active_and_move(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let side = self.active_side;
        // Pressing Space on a real directory marks it AND calculates its size.
        let dir_to_measure = {
            let tab = self.active_pane().panel.tab();
            if tab.is_synthetic_100k {
                None
            } else {
                tab.focused_entry()
                    .filter(|e| e.kind == EntryKind::Directory && !e.dir_size_calculated)
                    .map(|e| e.full_path.clone())
            }
        };
        let cursor = {
            let pane = self.active_pane_mut();
            pane.panel
                .with_active_tab(|tab, _, _| tab.toggle_mark_and_move(delta));
            pane.panel.tab().cursor
        };
        self.active_pane()
            .scroll_handle
            .scroll_to_item(cursor, ScrollStrategy::Nearest);
        self.refresh_preview_if_needed(side);
        if let Some(dir_path) = dir_to_measure {
            self.spawn_dir_size_for_paths(side, vec![dir_path], window, cx);
        }
        cx.notify();
    }

    fn spawn_dir_size_for_paths(
        &mut self,
        side: PanelSide,
        dirs: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if dirs.is_empty() {
            return;
        }
        if let Some(prev) = self.dir_size_cancel.take() {
            prev.store(true, Ordering::Relaxed);
        }
        let (rx, cancel) = spawn_dir_size_calc(dirs);
        self.dir_size_cancel = Some(cancel);
        self._dir_size_task = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                let mut batch = Vec::new();
                let mut disconnected = false;
                loop {
                    match rx.try_recv() {
                        Ok(res) => batch.push(res),
                        Err(mpsc::TryRecvError::Empty) => break,
                        Err(mpsc::TryRecvError::Disconnected) => {
                            disconnected = true;
                            break;
                        }
                    }
                }
                if !batch.is_empty() {
                    let ok = this.update(cx, |ws, cx| {
                        let mut changed = false;
                        for res in batch {
                            if ws.pane_mut(side).panel.with_active_tab(|tab, _, _| {
                                tab.set_dir_computed_size(&res.path, res.total_bytes)
                            }) {
                                changed = true;
                            }
                        }
                        if changed {
                            cx.notify();
                        }
                    });
                    if ok.is_err() {
                        break;
                    }
                }
                if disconnected {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(25))
                    .await;
            }
        }));
    }

    fn write_active_files_to_clipboard(
        &mut self,
        op: FileClipboardOp,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.active_pane().panel.tab().is_synthetic_100k {
            self.status_notice = Some(
                tr(
                    self.locale,
                    "100K 压测虚拟条目无法写入系统文件剪贴板",
                    "Cannot copy 100K benchmark virtual entries to system file clipboard",
                )
                .to_string(),
            );
            self.restore_list_focus_if_idle(window, cx);
            cx.notify();
            return;
        }
        let paths = self.active_pane().panel.tab().selected_or_focused_paths();
        if paths.is_empty() {
            self.status_notice = Some(
                tr(
                    self.locale,
                    "没有可操作的文件或目录",
                    "No files or folders selected",
                )
                .to_string(),
            );
        } else {
            match write_files_to_clipboard(&paths, op) {
                Ok(()) => {
                    self.status_notice = Some(if self.locale.is_en() {
                        let verb = match op {
                            FileClipboardOp::Copy => "Copied",
                            FileClipboardOp::Cut => "Cut",
                        };
                        format!("{verb} {} file item(s) to system clipboard", paths.len())
                    } else {
                        let verb = match op {
                            FileClipboardOp::Copy => "复制",
                            FileClipboardOp::Cut => "剪切",
                        };
                        format!("已{verb} {} 项文件对象到系统剪贴板", paths.len())
                    });
                }
                Err(err) => {
                    self.status_notice = Some(err.to_string());
                }
            }
        }
        self.restore_list_focus_if_idle(window, cx);
        cx.notify();
    }

    fn paste_files_from_clipboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_pane().panel.tab().is_synthetic_100k {
            self.status_notice = Some(
                tr(
                    self.locale,
                    "100K 压测视图下不支持粘贴文件，请返回真实目录",
                    "Pasting files is not supported in 100K benchmark view; return to a real folder",
                )
                .to_string(),
            );
            self.restore_list_focus_if_idle(window, cx);
            cx.notify();
            return;
        }
        let target_dir = self.active_pane().panel.tab().current_dir.clone();
        match read_files_from_clipboard() {
            Ok(Some(payload)) => {
                let kind = match payload.op {
                    FileClipboardOp::Copy => TransferKind::Copy,
                    FileClipboardOp::Cut => TransferKind::Move,
                };
                self.start_background_transfer(kind, payload.paths, Some(target_dir), window, cx);
            }
            Ok(None) => {
                self.status_notice = Some(
                    tr(
                        self.locale,
                        "系统剪贴板中当前没有可粘贴的文件对象",
                        "No files available to paste in system clipboard",
                    )
                    .to_string(),
                );
                self.restore_list_focus_if_idle(window, cx);
                cx.notify();
            }
            Err(err) => {
                self.status_notice = Some(err.to_string());
                self.restore_list_focus_if_idle(window, cx);
                cx.notify();
            }
        }
    }

    fn open_transfer_confirm_from_active(
        &mut self,
        kind: TransferKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.active_pane().panel.tab().is_synthetic_100k {
            self.status_notice = Some(
                tr(
                    self.locale,
                    "100K 内存压测视图下不执行磁盘文件操作，请先返回真实目录",
                    "Disk file operations are disabled in 100K benchmark view; return to a real folder first",
                )
                .to_string(),
            );
            self.restore_list_focus_if_idle(window, cx);
            cx.notify();
            return;
        }
        let sources = self.active_pane().panel.tab().selected_or_focused_paths();
        if sources.is_empty() {
            let op_label = kind.label_for(self.locale.is_en());
            self.status_notice = Some(if self.locale.is_en() {
                format!("Select files or folders first to {op_label}")
            } else {
                format!("请先选择要{op_label}的文件或目录")
            });
            self.restore_list_focus_if_idle(window, cx);
            cx.notify();
            return;
        }
        let default_dest = matches!(kind, TransferKind::Copy | TransferKind::Move).then(|| {
            self.pane(self.active_side.opposite())
                .panel
                .tab()
                .current_dir
                .clone()
        });
        self.open_transfer_confirm(kind, sources, default_dest, window, cx);
    }

    fn open_transfer_confirm(
        &mut self,
        kind: TransferKind,
        sources: Vec<PathBuf>,
        default_dest: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.active_transfer.is_some() {
            self.status_notice = Some(
                tr(
                    self.locale,
                    "已有后台文件传输任务正在执行，请等待完成或先取消当前任务",
                    "A background file transfer is already running; wait for it or cancel it first",
                )
                .to_string(),
            );
            cx.notify();
            return;
        }
        self.inline_rename = None;
        self.new_entry = None;
        self.palette_open = false;

        let focus_handle = cx.focus_handle();
        let locale = self.locale;
        let dest_input = if matches!(kind, TransferKind::Copy | TransferKind::Move) {
            let initial = default_dest
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(initial)
                    .placeholder(tr(
                        locale,
                        "输入目标目录路径…",
                        "Enter destination directory path…",
                    ))
            });
            let sub = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.confirm_active_transfer_dialog(window, cx);
                }
            });
            self._subscriptions.push(sub);
            input.focus_handle(cx).focus(window, cx);
            Some(input)
        } else {
            focus_handle.focus(window, cx);
            None
        };

        self.transfer_confirm = Some(TransferConfirmDialog {
            kind,
            sources,
            dest_input,
            focus_handle,
        });
        cx.notify();
    }

    pub(crate) fn cancel_confirm_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.transfer_confirm = None;
        self.focus_pane(self.active_side, window, cx);
    }

    pub(crate) fn confirm_active_transfer_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dialog) = self.transfer_confirm.take() else {
            return;
        };
        let dest = dialog.dest_input.as_ref().map(|inp| {
            let raw = inp.read(cx).value().trim().to_string();
            if raw.is_empty() {
                self.pane(self.active_side.opposite())
                    .panel
                    .tab()
                    .current_dir
                    .clone()
            } else {
                PathBuf::from(raw)
            }
        });
        self.focus_pane(self.active_side, window, cx);
        self.start_background_transfer(dialog.kind, dialog.sources, dest, window, cx);
    }

    fn start_background_transfer(
        &mut self,
        kind: TransferKind,
        sources: Vec<PathBuf>,
        dest_dir: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.active_transfer.is_some() {
            self.status_notice = Some(
                tr(
                    self.locale,
                    "已有后台文件传输任务正在执行，请稍候",
                    "A background file transfer is already running; please wait",
                )
                .to_string(),
            );
            cx.notify();
            return;
        }
        let handle = match kind {
            TransferKind::Copy => {
                let Some(dest) = dest_dir else {
                    return;
                };
                spawn_copy(sources, dest)
            }
            TransferKind::Move => {
                let Some(dest) = dest_dir else {
                    return;
                };
                spawn_move(sources, dest)
            }
            TransferKind::DeleteTrash => spawn_delete(sources, false),
            TransferKind::DeletePermanent => spawn_delete(sources, true),
        };

        let initial_progress = TransferProgress {
            kind,
            total_items: 0,
            done_items: 0,
            total_bytes: 0,
            done_bytes: 0,
            bytes_per_sec: 0,
            current_file: tr(self.locale, "正在扫描文件…", "Scanning files…").to_string(),
        };

        let poll_task = cx.spawn_in(window, async move |this, cx| {
            loop {
                let mut finished_summary: Option<TransferSummary> = None;
                let mut should_stop = false;
                let res = this.update_in(cx, |ws, window, cx| {
                    let mut got_update = false;
                    let mut incoming_conflict: Option<(
                        ConflictRequest,
                        mpsc::Sender<ConflictReply>,
                    )> = None;
                    if let Some(active) = ws.active_transfer.as_mut() {
                        if let Some(handle) = active.handle.as_ref() {
                            loop {
                                match handle.rx.try_recv() {
                                    Ok(TransferEvent::Progress(prog)) => {
                                        active.progress = prog;
                                        got_update = true;
                                    }
                                    Ok(TransferEvent::Conflict { req, reply_tx }) => {
                                        incoming_conflict = Some((req, reply_tx));
                                        got_update = true;
                                        break;
                                    }
                                    Ok(TransferEvent::Finished(summary)) => {
                                        finished_summary = Some(summary);
                                        got_update = true;
                                        break;
                                    }
                                    Err(mpsc::TryRecvError::Empty) => break,
                                    Err(mpsc::TryRecvError::Disconnected) => {
                                        should_stop = true;
                                        break;
                                    }
                                }
                            }
                        } else {
                            should_stop = true;
                        }
                    } else {
                        should_stop = true;
                    }

                    if let Some((req, reply_tx)) = incoming_conflict {
                        let focus_handle = cx.focus_handle();
                        focus_handle.focus(window, cx);
                        if let Some(active) = ws.active_transfer.as_mut() {
                            active.conflict = Some(ActiveConflict {
                                req,
                                reply_tx: Some(reply_tx),
                                apply_to_all: false,
                                focus_handle,
                            });
                        }
                    }

                    if let Some(summary) = finished_summary.take() {
                        ws.finish_active_transfer(summary, window, cx);
                        should_stop = true;
                    } else if got_update {
                        cx.notify();
                    }
                });
                if res.is_err() || should_stop {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(25))
                    .await;
            }
        });

        self.active_transfer = Some(ActiveTransfer {
            progress: initial_progress,
            handle: Some(handle),
            conflict: None,
            _task: Some(poll_task),
        });
        cx.notify();
    }

    fn finish_active_transfer(
        &mut self,
        summary: TransferSummary,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.active_transfer = None;
        self.volumes = list_volumes();
        for side in [PanelSide::Left, PanelSide::Right] {
            if !self.pane(side).panel.tab().is_synthetic_100k {
                self.pane_mut(side)
                    .panel
                    .with_active_tab(|tab, m, s| tab.reload(m, s));
                self.sync_pane_inputs(side, window, cx);
            }
        }
        self.refresh_preview_if_needed(self.active_side);

        let is_en = self.locale.is_en();
        let op = summary.kind.label_for(is_en);
        let bytes_part = if summary.transferred_bytes > 0 {
            format!(" ({})", format_bytes(summary.transferred_bytes))
        } else {
            String::new()
        };
        let skip_part = if summary.skipped_items > 0 {
            if is_en {
                format!(", skipped {}", summary.skipped_items)
            } else {
                format!("，跳过 {} 项", summary.skipped_items)
            }
        } else {
            String::new()
        };
        self.status_notice = if summary.cancelled {
            Some(if is_en {
                format!(
                    "{op} cancelled ({} completed{bytes_part}{skip_part})",
                    summary.completed_items
                )
            } else {
                format!(
                    "已取消{op}（已完成 {} 项{bytes_part}{skip_part}）",
                    summary.completed_items
                )
            })
        } else if !summary.errors.is_empty() {
            Some(if is_en {
                format!(
                    "{op} finished ({} succeeded, {} failed: {})",
                    summary.completed_items,
                    summary.errors.len(),
                    summary.errors[0]
                )
            } else {
                format!(
                    "{op}完成（成功 {} 项，{} 项失败：{}）",
                    summary.completed_items,
                    summary.errors.len(),
                    summary.errors[0]
                )
            })
        } else {
            Some(if is_en {
                format!(
                    "{op} completed: {} item(s){bytes_part}{skip_part}",
                    summary.completed_items
                )
            } else {
                format!(
                    "{op}完成：{} 项{bytes_part}{skip_part}",
                    summary.completed_items
                )
            })
        };
        self.focus_pane(self.active_side, window, cx);
    }

    pub(crate) fn cancel_active_transfer(&mut self, cx: &mut Context<Self>) {
        if let Some(active) = self.active_transfer.as_mut() {
            if let Some(conflict) = active.conflict.take()
                && let Some(tx) = conflict.reply_tx
            {
                let _ = tx.send(ConflictReply {
                    choice: ConflictChoice::Abort,
                    apply_to_all: false,
                });
            }
            if let Some(handle) = active.handle.as_ref() {
                handle.cancel();
            } else {
                self.active_transfer = None;
            }
            self.status_notice = Some(
                tr(
                    self.locale,
                    "正在取消当前文件传输任务…",
                    "Cancelling active file transfer…",
                )
                .to_string(),
            );
            cx.notify();
        }
    }

    pub(crate) fn toggle_conflict_apply_all(&mut self, cx: &mut Context<Self>) {
        if let Some(active) = self.active_transfer.as_mut()
            && let Some(conflict) = active.conflict.as_mut()
        {
            conflict.apply_to_all = !conflict.apply_to_all;
            cx.notify();
        }
    }

    pub(crate) fn answer_active_conflict(
        &mut self,
        choice: ConflictChoice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut clear_demo_transfer = false;
        if let Some(active) = self.active_transfer.as_mut()
            && let Some(conflict) = active.conflict.take()
        {
            if let Some(tx) = conflict.reply_tx {
                let _ = tx.send(ConflictReply {
                    choice,
                    apply_to_all: conflict.apply_to_all,
                });
            } else {
                clear_demo_transfer = true;
            }
            if choice == ConflictChoice::Abort
                && let Some(handle) = active.handle.as_ref()
            {
                handle.cancel();
            }
        }
        if clear_demo_transfer {
            self.active_transfer = None;
        }
        self.focus_pane(self.active_side, window, cx);
    }

    fn scroll_viewer_by(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(total) = self.viewer.as_ref().map(|v| v.row_count()) else {
            return;
        };
        if total == 0 {
            return;
        }
        let max_ix = (total - 1) as isize;
        self.viewer_top_row = (self.viewer_top_row as isize + delta).clamp(0, max_ix) as usize;
        self.viewer_scroll
            .scroll_to_item(self.viewer_top_row, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn begin_inline_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let side = self.active_side;
        let tab = self.active_pane().panel.tab();
        if tab.is_synthetic_100k {
            self.status_notice = Some(
                tr(
                    self.locale,
                    "100K 内存压测视图下不修改磁盘文件名，请先返回真实目录",
                    "Cannot rename files in 100K benchmark view; return to a real folder first",
                )
                .to_string(),
            );
            cx.notify();
            return;
        }
        let Some(entry_ix) = tab.focused_entry_index() else {
            return;
        };
        let entry = &tab.entries[entry_ix as usize];
        if entry.kind == EntryKind::ParentDir {
            return;
        }
        let current_name = entry.name.clone();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(current_name));
        let sub = cx.subscribe_in(
            &input,
            window,
            |this, state, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => {
                    let new_name = state.read(cx).value().to_string();
                    this.commit_inline_rename(new_name, window, cx);
                }
                InputEvent::Blur if this.inline_rename.is_some() => {
                    this.inline_rename = None;
                    cx.notify();
                }
                _ => {}
            },
        );
        self._subscriptions.push(sub);
        input.focus_handle(cx).focus(window, cx);
        self.inline_rename = Some(InlineRenameSession {
            side,
            entry_index: entry_ix,
            input,
        });
        cx.notify();
    }

    fn commit_inline_rename(
        &mut self,
        new_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.inline_rename.take() else {
            return;
        };
        let result = self
            .pane_mut(session.side)
            .panel
            .with_active_tab(|tab, m, s| tab.rename_focused_entry(&new_name, m, s));
        match result {
            Ok(dst) => {
                let renamed = dst.file_name().unwrap_or_default().to_string_lossy();
                self.status_notice = Some(if self.locale.is_en() {
                    format!("Renamed to {renamed}")
                } else {
                    format!("已重命名为 {renamed}")
                });
            }
            Err(err) => {
                self.status_notice = Some(err.to_string());
            }
        }
        self.focus_pane(session.side, window, cx);
    }

    fn begin_new_entry(&mut self, kind: NewEntryKind, window: &mut Window, cx: &mut Context<Self>) {
        let side = self.active_side;
        if self.active_pane().panel.tab().is_synthetic_100k {
            self.status_notice = Some(
                tr(
                    self.locale,
                    "100K 内存压测视图下不创建磁盘条目，请先返回真实目录",
                    "Cannot create files or folders in 100K benchmark view; return to a real folder first",
                )
                .to_string(),
            );
            cx.notify();
            return;
        }
        self.inline_rename = None;
        let placeholder = match kind {
            NewEntryKind::Directory => tr(
                self.locale,
                "输入新目录名称并按回车…",
                "Enter new folder name and press Enter…",
            ),
            NewEntryKind::File => tr(
                self.locale,
                "输入新文件名称（如 notes.md）并按回车…",
                "Enter new filename (e.g. notes.md) and press Enter…",
            ),
        };
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let sub = cx.subscribe_in(
            &input,
            window,
            |this, state, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    let raw_name = state.read(cx).value().to_string();
                    this.commit_new_entry(raw_name, window, cx);
                }
            },
        );
        self._subscriptions.push(sub);
        input.focus_handle(cx).focus(window, cx);
        self.new_entry = Some(NewEntrySession { side, kind, input });
        cx.notify();
    }

    fn commit_new_entry(&mut self, raw_name: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.new_entry.take() else {
            return;
        };
        let result = self
            .pane_mut(session.side)
            .panel
            .with_active_tab(|tab, m, s| match session.kind {
                NewEntryKind::Directory => tab.create_directory(&raw_name, m, s),
                NewEntryKind::File => tab.create_empty_file(&raw_name, m, s),
            });
        match result {
            Ok(created) => {
                let cursor = self.pane(session.side).panel.tab().cursor;
                self.pane(session.side)
                    .scroll_handle
                    .scroll_to_item(cursor, ScrollStrategy::Nearest);
                let label = match session.kind {
                    NewEntryKind::Directory => tr(self.locale, "已新建目录", "Created folder"),
                    NewEntryKind::File => tr(self.locale, "已新建文件", "Created file"),
                };
                self.status_notice = Some(format!("{label}: {}", created.display()));
            }
            Err(err) => {
                self.status_notice = Some(err.to_string());
            }
        }
        self.focus_pane(session.side, window, cx);
    }

    pub(crate) fn toggle_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette_open = !self.palette_open;
        if self.palette_open {
            self.palette_cursor = 0;
            let input = self.palette_input.clone();
            input.update(cx, |s, cx| s.set_value("", window, cx));
            input.focus_handle(cx).focus(window, cx);
        } else {
            self.focus_pane(self.active_side, window, cx);
        }
        cx.notify();
    }

    fn filtered_palette_commands(&mut self, cx: &App) -> Vec<&'static CommandDef> {
        let q = self.palette_input.read(cx).value().to_string();
        filter_commands(&q, &mut self.palette_matcher)
    }

    fn confirm_palette_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cmds = self.filtered_palette_commands(cx);
        let chosen = cmds.get(self.palette_cursor).map(|c| c.id);
        self.palette_open = false;
        self.focus_pane(self.active_side, window, cx);
        if let Some(id) = chosen {
            self.execute_command(id, window, cx);
        }
    }

    pub fn apply_demo_mode(&mut self, mode: &str, window: &mut Window, cx: &mut Context<Self>) {
        match mode {
            "bench-100k" => {
                self.execute_command(CommandId::TOGGLE_BENCH_100K, window, cx);
                self.active_pane_mut().panel.with_active_tab(|tab, _, _| {
                    tab.cursor = 4;
                    tab.toggle_mark_row(2);
                    tab.toggle_mark_row(3);
                });
                cx.notify();
            }
            "quick-view" => {
                self.focus_pane(PanelSide::Right, window, cx);
                self.active_pane_mut().panel.with_active_tab(|tab, _, _| {
                    if tab.visible_indices.len() > 1 {
                        tab.cursor = 1;
                    }
                });
                self.execute_command(CommandId::SRC_QUICK_VIEW, window, cx);
            }
            "palette" => {
                self.toggle_palette(window, cx);
            }
            "light" => {
                Theme::change(ThemeMode::Light, Some(window), cx);
                Theme::set_scrollbar_mode(ScrollbarMode::Always, cx);
                cx.notify();
            }
            "context-menu" => {
                let target_row = {
                    let tab = self.left.panel.tab();
                    tab.visible_indices
                        .iter()
                        .position(|&ix| tab.entries[ix as usize].kind == EntryKind::File)
                        .unwrap_or(0)
                };
                self.left.panel.with_active_tab(|t, _, _| {
                    t.cursor = target_row;
                });
                self.context_menu_target = Some(ContextMenuTarget::Entry {
                    side: PanelSide::Left,
                    visible_row: target_row,
                });
                self.focus_pane(PanelSide::Left, window, cx);
            }
            "lister" => {
                self.focus_pane(PanelSide::Right, window, cx);
                let target_row = {
                    let tab = self.right.panel.tab();
                    tab.visible_indices
                        .iter()
                        .position(|&ix| tab.entries[ix as usize].kind == EntryKind::File)
                        .unwrap_or(0)
                };
                self.right.panel.with_active_tab(|t, _, _| {
                    t.cursor = target_row;
                });
                self.execute_command(CommandId::LIST_VIEWER, window, cx);
            }
            "confirm-copy" => {
                let files: Vec<PathBuf> = self
                    .left
                    .panel
                    .tab()
                    .entries
                    .iter()
                    .filter(|e| e.kind == EntryKind::File)
                    .take(3)
                    .map(|e| e.full_path.clone())
                    .collect();
                let dst = self.right.panel.tab().current_dir.clone();
                if !files.is_empty() {
                    self.open_transfer_confirm(TransferKind::Copy, files, Some(dst), window, cx);
                }
            }
            "confirm-delete" => {
                let files: Vec<PathBuf> = self
                    .left
                    .panel
                    .tab()
                    .entries
                    .iter()
                    .filter(|e| e.kind == EntryKind::File)
                    .take(2)
                    .map(|e| e.full_path.clone())
                    .collect();
                if !files.is_empty() {
                    self.open_transfer_confirm(
                        TransferKind::DeletePermanent,
                        files,
                        None,
                        window,
                        cx,
                    );
                }
            }
            "conflict" => {
                let focus_handle = cx.focus_handle();
                focus_handle.focus(window, cx);
                let src_base = self.left.panel.tab().current_dir.clone();
                let dst_base = self.right.panel.tab().current_dir.clone();
                self.active_transfer = Some(ActiveTransfer {
                    progress: TransferProgress {
                        kind: TransferKind::Copy,
                        total_items: 8,
                        done_items: 3,
                        total_bytes: 50_331_648,
                        done_bytes: 21_495_808,
                        bytes_per_sec: 155_713_536,
                        current_file: "README.md".to_string(),
                    },
                    handle: None,
                    conflict: Some(ActiveConflict {
                        req: ConflictRequest {
                            src: src_base.join("README.md"),
                            dst: dst_base.join("README.md"),
                            src_size: 4_812,
                            dst_size: 3_640,
                            src_modified_secs: 1_797_513_000,
                            dst_modified_secs: 1_797_435_000,
                            is_dir: false,
                        },
                        reply_tx: None,
                        apply_to_all: false,
                        focus_handle,
                    }),
                    _task: None,
                });
                cx.notify();
            }
            "progress" => {
                self.active_transfer = Some(ActiveTransfer {
                    progress: TransferProgress {
                        kind: TransferKind::Copy,
                        total_items: 24,
                        done_items: 15,
                        total_bytes: 828_974_848,
                        done_bytes: 530_543_902,
                        bytes_per_sec: 155_713_536,
                        current_file: "release_archive_2026_x64.tar.zst".to_string(),
                    },
                    handle: None,
                    conflict: None,
                    _task: None,
                });
                cx.notify();
            }
            "hotlist" => {
                let left_dir = self.left.panel.tab().current_dir.clone();
                let right_dir = self.right.panel.tab().current_dir.clone();
                self.config.add_hotlist_entry(
                    tr(self.locale, "Slufy 工程根目录", "Slufy Project Root").to_string(),
                    left_dir,
                );
                self.config.add_hotlist_entry(
                    tr(self.locale, "slufy-core 源码目录", "slufy-core Source").to_string(),
                    right_dir,
                );
                self.open_nav_overlay(NavOverlayKind::Hotlist, window, cx);
            }
            "history" => {
                let left_dir = self.left.panel.tab().current_dir.clone();
                let right_dir = self.right.panel.tab().current_dir.clone();
                self.config.push_recent_dir(left_dir.join("crates"));
                self.config.push_recent_dir(right_dir);
                self.config.push_recent_dir(left_dir);
                self.open_nav_overlay(NavOverlayKind::History, window, cx);
            }
            "vertical" => {
                self.vertical_split = true;
                let left_dir = self.left.panel.tab().current_dir.clone();
                self.left
                    .panel
                    .open_tab_in_background(left_dir.join("crates"));
                self.left.panel.toggle_lock_tab(0);
                self.cmdline_input.update(cx, |inp, cx| {
                    inp.set_value(
                        "cargo check --manifest-path \"%P%N\"".to_string(),
                        window,
                        cx,
                    );
                });
                self.status_notice = Some(
                    tr(
                        self.locale,
                        "上下并排布局 · 首标签已锁定 · 命令行支持 %P %N %T 宏",
                        "Vertical split · First tab locked · Command bar supports %P %N %T macros",
                    )
                    .to_string(),
                );
                cx.notify();
            }
            "archive-browse" => {
                let left_dir = self.left.panel.tab().current_dir.clone();
                let demo_zip = std::env::temp_dir().join("slufy_demo_bundle.zip");
                let mut srcs = Vec::new();
                for name in ["README.md", "Cargo.toml", "LICENSE"] {
                    let p = left_dir.join(name);
                    if p.is_file() {
                        srcs.push(p);
                    }
                }
                let src_sub = left_dir.join("crates").join("slufy-core").join("src");
                if src_sub.is_dir() {
                    srcs.push(src_sub);
                }
                if !srcs.is_empty() && pack_files(&srcs, &demo_zip, ArchiveFormat::Zip).is_ok() {
                    self.enter_archive_on_side(
                        PanelSide::Left,
                        demo_zip,
                        String::new(),
                        window,
                        cx,
                    );
                    self.left.panel.with_active_tab(|tab, _, _| {
                        if let Some(pos) = tab
                            .visible_indices
                            .iter()
                            .position(|&ix| tab.entries[ix as usize].name == "README.md")
                        {
                            tab.cursor = pos;
                        }
                    });
                    self.quick_view_open = true;
                    self.load_focused_file_into_viewer();
                    cx.notify();
                }
            }
            "pack-dialog" => {
                self.left.panel.with_active_tab(|tab, _, _| {
                    for &ix in tab.visible_indices.iter().skip(1).take(3) {
                        tab.marked.insert(ix);
                    }
                });
                self.open_pack_dialog(window, cx);
            }
            "archive-test" => {
                let left_dir = self.left.panel.tab().current_dir.clone();
                let demo_zip = std::env::temp_dir().join("slufy_demo_integrity.zip");
                let srcs: Vec<PathBuf> = ["README.md", "Cargo.toml", "LICENSE"]
                    .into_iter()
                    .map(|n| left_dir.join(n))
                    .filter(|p| p.is_file())
                    .collect();
                if !srcs.is_empty()
                    && pack_files(&srcs, &demo_zip, ArchiveFormat::Zip).is_ok()
                    && let Ok(report) = test_archive_integrity(&demo_zip)
                {
                    let focus_handle = cx.focus_handle();
                    focus_handle.focus(window, cx);
                    self.integrity_modal = Some(IntegrityModalState {
                        report,
                        focus_handle,
                    });
                    cx.notify();
                }
            }
            "image-viewer" => {
                // Generate a crisp demo PNG graphic in temp dir and open it in Lister Image Preview!
                let demo_dir = std::env::temp_dir().join("slufy_demo_img_dir");
                let _ = std::fs::create_dir_all(&demo_dir);
                let png_path = demo_dir.join("slufy_architecture_preview.png");
                let mut img_buf = image::RgbaImage::new(640, 360);
                for y in 0..360u32 {
                    for x in 0..640u32 {
                        let r = (18 + (x * 42 / 640)) as u8;
                        let g = (24 + (y * 78 / 360)) as u8;
                        let b = (48 + ((x + y) * 145 / 1000)) as u8;
                        let border = !(4..636).contains(&x) || !(4..356).contains(&y);
                        let grid = (x % 64 == 0) || (y % 64 == 0);
                        let px_rgba = if border {
                            image::Rgba([96, 165, 250, 255])
                        } else if grid {
                            image::Rgba([55, 85, 130, 255])
                        } else {
                            image::Rgba([r, g, b, 255])
                        };
                        img_buf.put_pixel(x, y, px_rgba);
                    }
                }
                // Draw a bright accent card inside the generated preview image
                for y in 110..250u32 {
                    for x in 140..500u32 {
                        let edge = !(143..497).contains(&x) || !(113..247).contains(&y);
                        img_buf.put_pixel(
                            x,
                            y,
                            if edge {
                                image::Rgba([96, 165, 250, 255])
                            } else {
                                image::Rgba([22, 33, 62, 255])
                            },
                        );
                    }
                }
                let _ = img_buf.save(&png_path);
                if let Ok(mapped) = MappedViewer::open(&png_path) {
                    self.viewer = Some(mapped);
                    self.viewer_error = None;
                    self.quick_view_open = true;
                    cx.notify();
                }
            }
            "search" => {
                self.open_search_modal(window, cx);
                if let Some(m) = &mut self.search_modal {
                    m.name_input
                        .update(cx, |inp, cx| inp.set_value("*.rs".to_string(), window, cx));
                    m.content_input.update(cx, |inp, cx| {
                        inp.set_value("NaturalSortKey".to_string(), window, cx)
                    });
                    let mut q = SearchQuery::for_root(m.root.clone());
                    q.name_pattern = "*.rs".to_string();
                    q.content_query = Some("NaturalSortKey".to_string());
                    let cancel = Arc::new(AtomicBool::new(false));
                    m.hits = run_search(&q, &cancel);
                    m.running = false;
                }
                cx.notify();
            }
            "mrt" => {
                self.focus_pane(PanelSide::Right, window, cx);
                self.open_mrt_modal(window, cx);
                if let Some(m) = &mut self.mrt_modal {
                    m.name_mask_input.update(cx, |inp, cx| {
                        inp.set_value("[C]_[N]".to_string(), window, cx);
                    });
                    m.case_mode = MrtCaseMode::Lowercase;
                }
                self.recompute_mrt_preview(cx);
            }
            "diff" => {
                let demo_dir = std::env::temp_dir().join("slufy_demo_diff");
                let _ = std::fs::create_dir_all(&demo_dir);
                let left_f = demo_dir.join("config_v1.toml");
                let right_f = demo_dir.join("config_v2.toml");
                let _ = std::fs::write(
                    &left_f,
                    "[workspace]\ntheme = \"dark\"\nsplit_ratio = 0.5\nshow_hidden = false\nmax_workers = 4\n\n[viewer]\nencoding = \"utf-8\"\nsoft_wrap = false\n",
                );
                let _ = std::fs::write(
                    &right_f,
                    "[workspace]\ntheme = \"dark\"\nsplit_ratio = 0.5\nshow_hidden = true\nmax_workers = 8\ndir_tree = true\n\n[viewer]\nencoding = \"auto\"\nsoft_wrap = true\nimage_preview = true\n",
                );
                self.open_diff_for_paths(left_f, right_f, window, cx);
            }
            "sync" => {
                let demo_dir = std::env::temp_dir().join("slufy_demo_sync");
                let _ = std::fs::remove_dir_all(&demo_dir);
                let l_dir = demo_dir.join("local_release");
                let r_dir = demo_dir.join("backup_mirror");
                let _ = std::fs::create_dir_all(l_dir.join("assets"));
                let _ = std::fs::create_dir_all(r_dir.join("assets"));
                let _ = std::fs::write(
                    l_dir.join("README.md"),
                    b"# Slufy Release Notes v0.1\nUpdated!",
                );
                let _ = std::fs::write(r_dir.join("README.md"), b"# Slufy Release Notes v0.1");
                let _ = std::fs::write(l_dir.join("slufy.exe"), vec![0x55u8; 4096]);
                let _ = std::fs::write(l_dir.join("assets/icon.svg"), b"<svg/>");
                let _ = std::fs::write(r_dir.join("assets/icon.svg"), b"<svg/>");
                let _ = std::fs::write(r_dir.join("old_backup.log"), b"legacy log data");
                self.open_sync_for_dirs(l_dir, r_dir, window, cx);
            }
            "checksum" => {
                self.focus_pane(PanelSide::Right, window, cx);
                self.open_checksum_modal(ChecksumModalTab::Checksums, window, cx);
            }
            "tree" => {
                self.dir_tree_open = true;
                let active_dir = self.active_pane().panel.tab().current_dir.clone();
                self.dir_tree = Some(DirTreeState::from_active_dir(&active_dir));
                cx.notify();
            }
            "thumbs" => {
                let demo_dir = std::env::temp_dir().join("slufy_demo_thumbs");
                let _ = std::fs::create_dir_all(&demo_dir);
                let _ = std::fs::create_dir_all(demo_dir.join("design_assets"));
                let _ = std::fs::write(demo_dir.join("README.md"), b"# Slufy Thumbnails");
                let _ = std::fs::write(demo_dir.join("workspace.rs"), b"fn main() {}");
                let _ = std::fs::write(demo_dir.join("release.zip"), b"PK\x03\x04");
                // Create 2 vibrant sample PNG thumbnails
                for (fname, base_rgb) in [
                    ("banner_dark.png", [30u8, 64, 175]),
                    ("accent_card.png", [16u8, 128, 110]),
                ] {
                    let mut buf = image::RgbaImage::new(240, 140);
                    for y in 0..140u32 {
                        for x in 0..240u32 {
                            let r = base_rgb[0].saturating_add((x / 4) as u8);
                            let g = base_rgb[1].saturating_add((y / 3) as u8);
                            let b = base_rgb[2];
                            let border = !(3..237).contains(&x) || !(3..137).contains(&y);
                            buf.put_pixel(
                                x,
                                y,
                                if border {
                                    image::Rgba([147, 197, 253, 255])
                                } else {
                                    image::Rgba([r, g, b, 255])
                                },
                            );
                        }
                    }
                    let _ = buf.save(demo_dir.join(fname));
                }
                let _ = set_description(
                    &demo_dir,
                    "banner_dark.png",
                    tr(
                        self.locale,
                        "深色主题横幅预览图",
                        "Dark theme banner preview",
                    ),
                );
                let _ = set_description(
                    &demo_dir,
                    "workspace.rs",
                    tr(
                        self.locale,
                        "双面板主工作区源码",
                        "Dual-pane workspace source",
                    ),
                );
                self.navigate_side_to(PanelSide::Left, demo_dir, window, cx);
                self.thumbnail_mode = true;
                cx.notify();
            }
            "settings" => {
                self.open_settings_modal(window, cx);
            }
            "ftp" => {
                self.credential_vault
                    .store_secret("prod-cdn", "sample-session-placeholder".to_string());
                self.open_ftp_modal(window, cx);
            }
            "queue" => {
                self.transfer_queue = TransferQueueManager::sample_demo_queue();
                self.open_queue_modal(window, cx);
            }
            "plugins" => {
                self.open_plugin_modal(PluginModalTab::Plugins, window, cx);
            }
            "help" => {
                self.open_help_modal(HelpModalTab::Shortcuts, window, cx);
            }
            "utilities" => {
                self.focus_pane(PanelSide::Right, window, cx);
                self.open_utilities_modal(UtilitiesModalTab::SplitCombine, window, cx);
            }
            "english" => {
                self.locale = Locale::EnUs;
                self.sync_locale_placeholders(window, cx);
                let help_key = command_shortcut(CommandId::HELP_INDEX).unwrap_or("F1");
                self.status_notice = Some(format!(
                    "Switched UI language to English (en-US) · Press {help_key} for Help"
                ));
                cx.notify();
            }
            _ => {}
        }
    }

    fn sync_locale_placeholders(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let locale = self.locale;
        let i18n = strings_for(locale);
        let path_ph = tr(locale, "输入路径并按回车跳转", "Enter path and press Enter");
        self.left
            .path_input
            .update(cx, |inp, cx| inp.set_placeholder(path_ph, window, cx));
        self.right
            .path_input
            .update(cx, |inp, cx| inp.set_placeholder(path_ph, window, cx));
        self.left.filter_input.update(cx, |inp, cx| {
            inp.set_placeholder(i18n.filter_placeholder, window, cx)
        });
        self.right.filter_input.update(cx, |inp, cx| {
            inp.set_placeholder(i18n.filter_placeholder, window, cx)
        });
        self.palette_input.update(cx, |inp, cx| {
            inp.set_placeholder(
                tr(
                    locale,
                    "搜索命令名称、cm_* 编号或快捷键…",
                    "Search commands, cm_* IDs, or shortcuts…",
                ),
                window,
                cx,
            )
        });
        self.cmdline_input.update(cx, |inp, cx| {
            inp.set_placeholder(i18n.cmdline_placeholder, window, cx)
        });
        self.viewer_search_input.update(cx, |inp, cx| {
            inp.set_placeholder(tr(locale, "查看器内查找…", "Find in viewer…"), window, cx)
        });
        if let Some(m) = &self.settings_modal {
            #[cfg(target_os = "macos")]
            let editor_ph = tr(
                locale,
                "例如 code、zed 或 open -a TextEdit（留空使用系统默认）",
                "e.g. code, zed, or open -a TextEdit (empty = system default)",
            );
            #[cfg(not(target_os = "macos"))]
            let editor_ph = tr(
                locale,
                "例如 code、zed 或 notepad（留空使用系统默认）",
                "e.g. code, zed, or notepad (empty = system default)",
            );
            m.editor_input
                .update(cx, |inp, cx| inp.set_placeholder(editor_ph, window, cx));
        }
        #[cfg(target_os = "macos")]
        sync_macos_menus(locale, cx);
    }

    pub(crate) fn open_help_modal(
        &mut self,
        tab: HelpModalTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        self.help_modal = Some(HelpModalState {
            tab,
            index_status: detect_external_index(),
            plugin_count: self.plugin_host.plugins.len(),
            focus_handle,
        });
        cx.notify();
    }

    pub(crate) fn set_help_tab(&mut self, tab: HelpModalTab, cx: &mut Context<Self>) {
        if let Some(m) = &mut self.help_modal {
            m.tab = tab;
            cx.notify();
        }
    }

    pub(crate) fn close_help_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.help_modal = None;
        self.focus_pane(self.active_side, window, cx);
    }

    pub(crate) fn open_utilities_modal(
        &mut self,
        tab: UtilitiesModalTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target_file = self
            .active_pane()
            .panel
            .tab()
            .focused_entry()
            .filter(|e| e.kind == EntryKind::File && e.full_path.is_file())
            .map(|e| e.full_path.clone())
            .or_else(|| {
                self.active_pane()
                    .panel
                    .tab()
                    .entries
                    .iter()
                    .find(|e| e.kind == EntryKind::File && e.full_path.is_file())
                    .map(|e| e.full_path.clone())
            });
        let locale = self.locale;
        let preview_snippet = build_encode_preview(target_file.as_deref(), false, locale);
        let report_dir = self.active_pane().panel.tab().current_dir.clone();
        let report_entries_count = self
            .active_pane()
            .panel
            .tab()
            .entries
            .iter()
            .filter(|e| e.kind != EntryKind::ParentDir)
            .count();
        let chunk_mb_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value("1024".to_string())
                .placeholder(tr(locale, "分卷大小（KB）", "Part size (KB)"))
        });
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        self.utilities_modal = Some(UtilitiesModalState {
            tab,
            target_file,
            chunk_mb_input,
            encode_format_uue: false,
            preview_snippet,
            report_dir,
            report_entries_count,
            status_msg: None,
            focus_handle,
        });
        cx.notify();
    }

    pub(crate) fn set_utilities_tab(&mut self, tab: UtilitiesModalTab, cx: &mut Context<Self>) {
        if let Some(m) = &mut self.utilities_modal {
            m.tab = tab;
            m.status_msg = None;
            cx.notify();
        }
    }

    pub(crate) fn set_encode_format_uue(&mut self, uue: bool, cx: &mut Context<Self>) {
        let locale = self.locale;
        if let Some(m) = &mut self.utilities_modal {
            m.encode_format_uue = uue;
            m.preview_snippet = build_encode_preview(m.target_file.as_deref(), uue, locale);
            cx.notify();
        }
    }

    pub(crate) fn run_split_utility(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let locale = self.locale;
        let Some(m) = &mut self.utilities_modal else {
            return;
        };
        let Some(src) = m.target_file.clone() else {
            m.status_msg = Some(
                tr(
                    locale,
                    "请先选中一个普通本地文件",
                    "Select a regular local file first",
                )
                .to_string(),
            );
            cx.notify();
            return;
        };
        let kb = m
            .chunk_mb_input
            .read(cx)
            .value()
            .trim()
            .parse::<usize>()
            .unwrap_or(1024)
            .max(1);
        let out_dir = src
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join("split_parts");
        match split_file(&src, &out_dir, kb * 1024) {
            Ok(res) => {
                m.status_msg = Some(if locale.is_en() {
                    format!(
                        "Split into {} parts and created {} (CRC32: {})",
                        res.part_paths.len(),
                        res.crc_manifest.display(),
                        res.crc32_hex
                    )
                } else {
                    format!(
                        "已拆分为 {} 个分卷并生成 {} (CRC32: {})",
                        res.part_paths.len(),
                        res.crc_manifest.display(),
                        res.crc32_hex
                    )
                });
            }
            Err(e) => {
                m.status_msg = Some(if locale.is_en() {
                    format!("Split failed: {e}")
                } else {
                    format!("拆分失败: {e}")
                });
            }
        }
        cx.notify();
    }

    pub(crate) fn run_combine_utility(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let locale = self.locale;
        let Some(m) = &mut self.utilities_modal else {
            return;
        };
        let Some(src) = m.target_file.clone() else {
            m.status_msg = Some(
                tr(
                    locale,
                    "请先选中 .001 或 .crc 文件",
                    "Select a .001 or .crc file first",
                )
                .to_string(),
            );
            cx.notify();
            return;
        };
        let out_path = src.with_extension("combined");
        match combine_files(&src, &out_path) {
            Ok((bytes, crc_ok)) => {
                m.status_msg = Some(if locale.is_en() {
                    format!(
                        "Combined: {} ({}) · CRC32 {}",
                        out_path.display(),
                        format_bytes(bytes),
                        if crc_ok { "OK" } else { "MISMATCH" }
                    )
                } else {
                    format!(
                        "合并完成：{} ({})，CRC32 校验{}",
                        out_path.display(),
                        format_bytes(bytes),
                        if crc_ok { "通过" } else { "不匹配" }
                    )
                });
            }
            Err(e) => {
                m.status_msg = Some(if locale.is_en() {
                    format!("Combine failed: {e}")
                } else {
                    format!("合并失败: {e}")
                });
            }
        }
        cx.notify();
    }

    pub(crate) fn run_encode_utility(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let locale = self.locale;
        let Some(m) = &mut self.utilities_modal else {
            return;
        };
        let Some(src) = m.target_file.clone() else {
            m.status_msg = Some(
                tr(
                    locale,
                    "请先选中一个普通文件",
                    "Select a regular file first",
                )
                .to_string(),
            );
            cx.notify();
            return;
        };
        let Ok(bytes) = std::fs::read(&src) else {
            m.status_msg =
                Some(tr(locale, "读取源文件失败", "Failed to read source file").to_string());
            cx.notify();
            return;
        };
        let fname = src
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "file.bin".to_string());
        let (encoded, ext) = if m.encode_format_uue {
            (encode_uue(&fname, &bytes), "uue")
        } else {
            (encode_mime_base64(&fname, &bytes), "b64")
        };
        let out = src.with_extension(ext);
        match std::fs::write(&out, encoded) {
            Ok(()) => {
                m.status_msg = Some(if locale.is_en() {
                    format!("Encoded and saved to {}", out.display())
                } else {
                    format!("已编码保存至 {}", out.display())
                });
            }
            Err(e) => {
                m.status_msg = Some(if locale.is_en() {
                    format!("Failed to write encoded file: {e}")
                } else {
                    format!("写入编码文件失败: {e}")
                });
            }
        }
        cx.notify();
    }

    pub(crate) fn run_print_html_utility(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let locale = self.locale;
        let title = self
            .active_pane()
            .panel
            .tab()
            .current_dir
            .display()
            .to_string();
        let html = render_printable_html_report_for(
            &title,
            &self.active_pane().panel.tab().entries,
            locale.is_en(),
        );
        let out = std::env::temp_dir().join("slufy_directory_report.html");
        match std::fs::write(&out, html) {
            Ok(()) => {
                let _ = open_with_default_app(&out);
                if let Some(m) = &mut self.utilities_modal {
                    m.status_msg = Some(if locale.is_en() {
                        format!("Generated printable HTML report: {}", out.display())
                    } else {
                        format!("已生成可打印 HTML 报告: {}", out.display())
                    });
                }
            }
            Err(e) => {
                if let Some(m) = &mut self.utilities_modal {
                    m.status_msg = Some(if locale.is_en() {
                        format!("Failed to generate report: {e}")
                    } else {
                        format!("生成报告失败: {e}")
                    });
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn close_utilities_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.utilities_modal = None;
        self.focus_pane(self.active_side, window, cx);
    }

    pub(crate) fn open_ftp_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let first = self
            .ftp_profiles
            .first()
            .cloned()
            .unwrap_or_else(|| FtpProfile::sample_profiles().remove(0));
        let locale = self.locale;
        let host_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(first.host.clone())
                .placeholder(tr(
                    locale,
                    "例如 files.example.org",
                    "e.g. files.example.org",
                ))
        });
        let port_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(first.port.to_string())
                .placeholder("21")
        });
        let user_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(first.username.clone())
                .placeholder("anonymous")
        });
        let pass_input = cx.new(|cx| {
            InputState::new(window, cx).masked(true).placeholder(tr(
                locale,
                "输入密码（仅当前会话内存暂存）",
                "Enter password (kept in memory for current session only)",
            ))
        });
        let dir_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(first.initial_dir.clone())
                .placeholder("/")
        });
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        self.ftp_modal = Some(FtpModalState {
            profiles: self.ftp_profiles.clone(),
            selected_idx: 0,
            host_input,
            port_input,
            user_input,
            pass_input,
            dir_input,
            use_tls: first.use_tls,
            passive_mode: first.passive_mode,
            status_msg: None,
            focus_handle,
        });
        cx.notify();
    }

    pub(crate) fn select_ftp_profile(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(m) = &mut self.ftp_modal
            && let Some(p) = m.profiles.get(idx).cloned()
        {
            m.selected_idx = idx;
            m.use_tls = p.use_tls;
            m.passive_mode = p.passive_mode;
            m.status_msg = None;
            m.host_input
                .update(cx, |inp, cx| inp.set_value(p.host, window, cx));
            m.port_input
                .update(cx, |inp, cx| inp.set_value(p.port.to_string(), window, cx));
            m.user_input
                .update(cx, |inp, cx| inp.set_value(p.username, window, cx));
            m.dir_input
                .update(cx, |inp, cx| inp.set_value(p.initial_dir, window, cx));
            cx.notify();
        }
    }

    pub(crate) fn toggle_ftp_option(&mut self, opt: usize, cx: &mut Context<Self>) {
        if let Some(m) = &mut self.ftp_modal {
            match opt {
                0 => m.use_tls = !m.use_tls,
                1 => m.passive_mode = !m.passive_mode,
                _ => {}
            }
            cx.notify();
        }
    }

    pub(crate) fn connect_ftp_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = &mut self.ftp_modal else {
            return;
        };
        let host = m.host_input.read(cx).value().trim().to_string();
        let port = m
            .port_input
            .read(cx)
            .value()
            .trim()
            .parse::<u16>()
            .unwrap_or(21);
        let username = m.user_input.read(cx).value().trim().to_string();
        let password = m.pass_input.read(cx).value().to_string();
        let remote_dir = m.dir_input.read(cx).value().trim().to_string();
        let remote_dir = if remote_dir.is_empty() {
            "/".to_string()
        } else {
            remote_dir
        };
        let profile = FtpProfile {
            id: format!("ftp-{host}-{port}"),
            name: format!("{host}:{port}"),
            host: host.clone(),
            port,
            username: username.clone(),
            use_tls: m.use_tls,
            passive_mode: m.passive_mode,
            initial_dir: remote_dir.clone(),
        };
        if !password.is_empty() {
            self.credential_vault
                .store_secret(&profile.id, password.clone());
            m.pass_input
                .update(cx, |inp, cx| inp.set_value(String::new(), window, cx));
        }
        let secret = self
            .credential_vault
            .get_secret(&profile.id)
            .unwrap_or(&password)
            .to_string();
        let vfs = FtpVfs::new(profile, secret);
        let loc = slufy_vfs::VfsLocation::RemoteFtp {
            host: host.clone(),
            port,
            remote_dir: remote_dir.clone(),
        };
        use slufy_vfs::VirtualFileSystem as _;
        match vfs.list_dir(&loc) {
            Ok(vfs_entries) => {
                let entries: Vec<DirEntry> = vfs_entries
                    .into_iter()
                    .map(|e| {
                        DirEntry::from_virtual(
                            e.name,
                            e.full_path,
                            e.is_dir,
                            e.size,
                            e.modified_epoch,
                        )
                    })
                    .collect();
                let side = self.active_side;
                let mode = VirtualPaneMode::RemoteFtp {
                    label: format!("{host}:{port}"),
                    host: host.clone(),
                    port,
                    remote_dir,
                };
                self.pane_mut(side)
                    .panel
                    .with_active_tab(|tab, matcher, sc| {
                        tab.load_virtual_entries(mode, entries, matcher, sc)
                    });
                self.ftp_modal = None;
                self.status_notice = Some(if self.locale.is_en() {
                    format!("Connected to FTP site {host}:{port}")
                } else {
                    format!("已连接 FTP 站点 {host}:{port}")
                });
                self.focus_pane(side, window, cx);
            }
            Err(err) => {
                let is_en = self.locale.is_en();
                if let Some(m) = &mut self.ftp_modal {
                    m.status_msg = Some(if is_en {
                        format!("Connection failed: {err}")
                    } else {
                        format!("连接失败: {err}")
                    });
                }
                cx.notify();
            }
        }
    }

    pub(crate) fn close_ftp_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(m) = self.ftp_modal.take() {
            m.pass_input
                .update(cx, |inp, cx| inp.set_value(String::new(), window, cx));
        }
        self.focus_pane(self.active_side, window, cx);
    }

    pub(crate) fn open_queue_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        self.queue_modal = Some(QueueModalState { focus_handle });
        cx.notify();
    }

    pub(crate) fn toggle_queue_job_pause(&mut self, job_id: u64, cx: &mut Context<Self>) {
        self.transfer_queue.toggle_pause(job_id);
        cx.notify();
    }

    pub(crate) fn cancel_queue_job(&mut self, job_id: u64, cx: &mut Context<Self>) {
        self.transfer_queue.cancel(job_id);
        cx.notify();
    }

    pub(crate) fn set_queue_speed_limit(&mut self, limit: Option<u64>, cx: &mut Context<Self>) {
        self.transfer_queue.speed_limit_kbps = limit;
        cx.notify();
    }

    pub(crate) fn clear_finished_queue_jobs(&mut self, cx: &mut Context<Self>) {
        self.transfer_queue.clear_finished();
        cx.notify();
    }

    pub(crate) fn close_queue_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.queue_modal = None;
        self.focus_pane(self.active_side, window, cx);
    }

    pub(crate) fn open_plugin_modal(
        &mut self,
        tab: PluginModalTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        let ext_archivers = detect_external_archivers();
        self.plugin_modal = Some(PluginModalState {
            tab,
            ext_archivers,
            focus_handle,
        });
        cx.notify();
    }

    pub(crate) fn set_plugin_modal_tab(&mut self, tab: PluginModalTab, cx: &mut Context<Self>) {
        if let Some(m) = &mut self.plugin_modal {
            m.tab = tab;
            cx.notify();
        }
    }

    pub(crate) fn toggle_plugin_enabled(&mut self, id: &str, cx: &mut Context<Self>) {
        self.plugin_host.toggle_enabled(id);
        cx.notify();
    }

    pub(crate) fn toggle_view_mode_rule(&mut self, idx: usize, cx: &mut Context<Self>) {
        if let Some(r) = self.view_mode_rules.get_mut(idx) {
            r.enabled = !r.enabled;
            cx.notify();
        }
    }

    pub(crate) fn close_plugin_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.plugin_modal = None;
        self.focus_pane(self.active_side, window, cx);
    }

    pub fn open_standalone_lister(
        &mut self,
        path: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Ok(mapped) = MappedViewer::open(path) {
            self.viewer = Some(mapped);
            self.viewer_error = None;
            self.lister_fullscreen = true;
            self.viewer_focus.focus(window, cx);
            cx.notify();
        }
    }

    pub(crate) fn pane_ref(&self, side: PanelSide) -> &PaneWidgets {
        self.pane(side)
    }

    pub(crate) fn descriptions_for(&self, side: PanelSide) -> &BTreeMap<String, String> {
        &self.pane(side).descriptions
    }

    pub(crate) fn dir_tree_ref(&self) -> Option<&DirTreeState> {
        self.dir_tree.as_ref()
    }

    pub(crate) fn diff_modal_ref(&self) -> Option<&DiffModalState> {
        self.diff_modal.as_ref()
    }

    pub(crate) fn sync_modal_ref(&self) -> Option<&SyncModalState> {
        self.sync_modal.as_ref()
    }

    pub(crate) fn checksum_modal_ref(&self) -> Option<&ChecksumDupsModalState> {
        self.checksum_modal.as_ref()
    }

    pub(crate) fn select_visible_row_on_side(
        &mut self,
        side: PanelSide,
        vis_ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pane_mut(side).panel.with_active_tab(|tab, _, _| {
            if !tab.visible_indices.is_empty() {
                tab.cursor = vis_ix.min(tab.visible_indices.len() - 1);
            }
        });
        self.focus_pane(side, window, cx);
    }

    pub(crate) fn toggle_dir_tree(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dir_tree_open = !self.dir_tree_open;
        self.config.show_dir_tree = self.dir_tree_open;
        if self.dir_tree_open {
            let active_dir = self.active_pane().panel.tab().current_dir.clone();
            self.dir_tree = Some(DirTreeState::from_active_dir(&active_dir));
        }
        self.save_config_if_enabled(cx);
        self.restore_list_focus_if_idle(window, cx);
        cx.notify();
    }

    pub(crate) fn toggle_dir_tree_node(&mut self, path: &std::path::Path, cx: &mut Context<Self>) {
        if let Some(tree) = &mut self.dir_tree {
            tree.toggle_expand(path);
            cx.notify();
        }
    }

    pub(crate) fn refresh_dir_tree(&mut self, cx: &mut Context<Self>) {
        let active_dir = self.active_pane().panel.tab().current_dir.clone();
        self.dir_tree = Some(DirTreeState::from_active_dir(&active_dir));
        cx.notify();
    }

    pub(crate) fn navigate_from_dir_tree(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let side = self.active_side;
        self.navigate_side_to(side, path.clone(), window, cx);
        if let Some(tree) = &mut self.dir_tree {
            tree.sync_active_dir(&path);
        }
        cx.notify();
    }

    pub(crate) fn toggle_thumbnail_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.thumbnail_mode = !self.thumbnail_mode;
        self.config.thumbnail_mode = self.thumbnail_mode;
        self.left.descriptions = load_descriptions(&self.left.panel.tab().current_dir);
        self.right.descriptions = load_descriptions(&self.right.panel.tab().current_dir);
        self.save_config_if_enabled(cx);
        self.status_notice = Some(if self.thumbnail_mode {
            let thumb_key = command_shortcut(CommandId::SRC_THUMBS).unwrap_or("Ctrl+Shift+F1");
            if self.locale.is_en() {
                format!("Switched to thumbnail grid view ({thumb_key} to return to table)")
            } else {
                format!("已切换到缩略图卡片网格视图（{thumb_key} 可切回表格）")
            }
        } else {
            tr(
                self.locale,
                "已切回详细四列文件表格视图",
                "Switched back to detailed 4-column table view",
            )
            .to_string()
        });
        self.restore_list_focus_if_idle(window, cx);
        cx.notify();
    }

    pub(crate) fn open_diff_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let left_file = self
            .left
            .panel
            .tab()
            .focused_entry()
            .filter(|e| e.kind == EntryKind::File && e.full_path.is_file())
            .map(|e| e.full_path.clone());
        let right_file = self
            .right
            .panel
            .tab()
            .focused_entry()
            .filter(|e| e.kind == EntryKind::File && e.full_path.is_file())
            .map(|e| e.full_path.clone());

        match (left_file, right_file) {
            (Some(l), Some(r)) => self.open_diff_for_paths(l, r, window, cx),
            _ => {
                self.status_notice = Some(
                    tr(
                        self.locale,
                        "请在左右两个面板中各选中一个普通文件后再执行内容比较",
                        "Select one regular file in each pane before comparing by content",
                    )
                    .to_string(),
                );
                cx.notify();
            }
        }
    }

    fn open_diff_for_paths(
        &mut self,
        left_path: PathBuf,
        right_path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text_diff = match compare_text_files(&left_path, &right_path) {
            Ok(d) => d,
            Err(err) => {
                self.status_notice = Some(if self.locale.is_en() {
                    format!("Failed to compare files: {err}")
                } else {
                    format!("比较文件失败: {err}")
                });
                cx.notify();
                return;
            }
        };
        let binary_diff = compare_binary_files(&left_path, &right_path, 512).unwrap_or(
            slufy_tools::BinaryDiffResult {
                left_len: 0,
                right_len: 0,
                diffs: Vec::new(),
                total_diffs: 0,
                identical: true,
            },
        );
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        self.diff_modal = Some(DiffModalState {
            left_path,
            right_path,
            mode: DiffViewMode::Text,
            text_diff,
            binary_diff,
            scroll: UniformListScrollHandle::default(),
            focus_handle,
        });
        cx.notify();
    }

    pub(crate) fn set_diff_mode(&mut self, mode: DiffViewMode, cx: &mut Context<Self>) {
        if let Some(m) = &mut self.diff_modal {
            m.mode = mode;
            m.scroll.scroll_to_item(0, ScrollStrategy::Top);
            cx.notify();
        }
    }

    pub(crate) fn close_diff_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.diff_modal = None;
        self.focus_pane(self.active_side, window, cx);
    }

    pub(crate) fn open_sync_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let left_root = self.left.panel.tab().current_dir.clone();
        let right_root = self.right.panel.tab().current_dir.clone();
        self.open_sync_for_dirs(left_root, right_root, window, cx);
    }

    fn open_sync_for_dirs(
        &mut self,
        left_root: PathBuf,
        right_root: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let opts = SyncOptions {
            recursive: true,
            asymmetric: false,
            ignore_names: self.config.ignore_patterns.clone(),
        };
        let items = compare_directories(&left_root, &right_root, &opts).unwrap_or_default();
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        self.sync_modal = Some(SyncModalState {
            left_root,
            right_root,
            recursive: true,
            asymmetric: false,
            only_diffs: false,
            items,
            scroll: UniformListScrollHandle::default(),
            focus_handle,
        });
        cx.notify();
    }

    pub(crate) fn toggle_sync_option(&mut self, opt: usize, cx: &mut Context<Self>) {
        let ignore = self.config.ignore_patterns.clone();
        if let Some(m) = &mut self.sync_modal {
            match opt {
                0 => m.recursive = !m.recursive,
                1 => m.asymmetric = !m.asymmetric,
                2 => m.only_diffs = !m.only_diffs,
                _ => {}
            }
            if opt <= 1 {
                let opts = SyncOptions {
                    recursive: m.recursive,
                    asymmetric: m.asymmetric,
                    ignore_names: ignore,
                };
                m.items =
                    compare_directories(&m.left_root, &m.right_root, &opts).unwrap_or_default();
            }
            cx.notify();
        }
    }

    pub(crate) fn cycle_sync_item_action(&mut self, idx: usize, cx: &mut Context<Self>) {
        if let Some(m) = &mut self.sync_modal
            && let Some(item) = m.items.get_mut(idx)
        {
            item.action = match item.action {
                SyncAction::CopyToRight => {
                    if item.right_size.is_some() {
                        SyncAction::CopyToLeft
                    } else {
                        SyncAction::Skip
                    }
                }
                SyncAction::CopyToLeft => SyncAction::Skip,
                SyncAction::Skip => {
                    if item.left_size.is_some() {
                        SyncAction::CopyToRight
                    } else if item.right_size.is_some() {
                        SyncAction::CopyToLeft
                    } else {
                        SyncAction::Skip
                    }
                }
            };
            cx.notify();
        }
    }

    pub(crate) fn execute_sync_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.sync_modal.take() else {
            return;
        };
        match execute_sync(&m.items, &m.left_root, &m.right_root) {
            Ok(summary) => {
                self.status_notice = Some(if self.locale.is_en() {
                    format!(
                        "Sync completed: → right {}, ← left {}, transferred {}",
                        summary.copied_to_right,
                        summary.copied_to_left,
                        format_bytes(summary.bytes_transferred)
                    )
                } else {
                    format!(
                        "目录同步完成：→右侧 {} 项，←左侧 {} 项，共传输 {}",
                        summary.copied_to_right,
                        summary.copied_to_left,
                        format_bytes(summary.bytes_transferred)
                    )
                });
                self.left
                    .panel
                    .with_active_tab(|tab, matcher, sc| tab.reload(matcher, sc));
                self.right
                    .panel
                    .with_active_tab(|tab, matcher, sc| tab.reload(matcher, sc));
            }
            Err(err) => {
                self.status_notice = Some(if self.locale.is_en() {
                    format!("Directory sync failed: {err}")
                } else {
                    format!("目录同步失败: {err}")
                });
            }
        }
        self.focus_pane(self.active_side, window, cx);
    }

    pub(crate) fn close_sync_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_modal = None;
        self.focus_pane(self.active_side, window, cx);
    }

    pub(crate) fn open_checksum_modal(
        &mut self,
        tab: ChecksumModalTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let algo = ChecksumAlgorithm::Blake3;
        let scan_root = self.active_pane().panel.tab().current_dir.clone();
        let target_files: Vec<PathBuf> = {
            let t = self.active_pane().panel.tab();
            let marked: Vec<PathBuf> = t
                .marked
                .iter()
                .filter_map(|&ix| t.entries.get(ix as usize))
                .filter(|e| e.kind == EntryKind::File && e.full_path.is_file())
                .map(|e| e.full_path.clone())
                .collect();
            if !marked.is_empty() {
                marked
            } else {
                t.entries
                    .iter()
                    .filter(|e| e.kind == EntryKind::File && e.full_path.is_file())
                    .take(24)
                    .map(|e| e.full_path.clone())
                    .collect()
            }
        };
        let entries = compute_checksum_entries(&target_files, algo);
        let duplicates = find_duplicates(&scan_root, 2_000);
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        self.checksum_modal = Some(ChecksumDupsModalState {
            tab,
            algo,
            entries,
            scan_root,
            duplicates,
            scroll: UniformListScrollHandle::default(),
            focus_handle,
        });
        cx.notify();
    }

    pub(crate) fn set_checksum_tab(&mut self, tab: ChecksumModalTab, cx: &mut Context<Self>) {
        if let Some(m) = &mut self.checksum_modal {
            m.tab = tab;
            m.scroll.scroll_to_item(0, ScrollStrategy::Top);
            cx.notify();
        }
    }

    pub(crate) fn recompute_checksums(&mut self, algo: ChecksumAlgorithm, cx: &mut Context<Self>) {
        if let Some(m) = &mut self.checksum_modal {
            let paths: Vec<PathBuf> = m.entries.iter().map(|e| e.path.clone()).collect();
            m.algo = algo;
            m.entries = compute_checksum_entries(&paths, algo);
            cx.notify();
        }
    }

    pub(crate) fn rescan_duplicates(&mut self, cx: &mut Context<Self>) {
        if let Some(m) = &mut self.checksum_modal {
            m.duplicates = find_duplicates(&m.scan_root, 2_000);
            cx.notify();
        }
    }

    pub(crate) fn copy_checksum_manifest(&mut self, cx: &mut Context<Self>) {
        if let Some(m) = &self.checksum_modal {
            let text = format_manifest(&m.entries, m.algo);
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.status_notice = Some(if self.locale.is_en() {
                format!("Copied {} checksum manifest to clipboard", m.algo.label())
            } else {
                format!("已复制 {} 校验清单到系统剪贴板", m.algo.label())
            });
            cx.notify();
        }
    }

    pub(crate) fn save_checksum_manifest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.checksum_modal.take() else {
            return;
        };
        let out_path = m
            .scan_root
            .join(format!("checksums.{}", m.algo.file_extension()));
        let text = format_manifest(&m.entries, m.algo);
        match std::fs::write(&out_path, text) {
            Ok(_) => {
                self.status_notice = Some(if self.locale.is_en() {
                    format!("Exported checksum file: {}", out_path.display())
                } else {
                    format!("已导出校验文件: {}", out_path.display())
                });
                self.active_pane_mut()
                    .panel
                    .with_active_tab(|tab, matcher, sc| tab.reload(matcher, sc));
            }
            Err(err) => {
                self.status_notice = Some(if self.locale.is_en() {
                    format!("Failed to save checksum file: {err}")
                } else {
                    format!("保存校验文件失败: {err}")
                });
            }
        }
        self.focus_pane(self.active_side, window, cx);
    }

    pub(crate) fn close_checksum_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.checksum_modal = None;
        self.focus_pane(self.active_side, window, cx);
    }

    pub(crate) fn open_attrs_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.active_pane().panel.tab().focused_entry().cloned() else {
            return;
        };
        if entry.kind == EntryKind::ParentDir || !entry.full_path.exists() {
            self.status_notice = Some(
                tr(
                    self.locale,
                    "请选择一个真实的本地文件或目录",
                    "Select a real local file or folder",
                )
                .to_string(),
            );
            cx.notify();
            return;
        }
        let Ok(snapshot) = inspect_file_attrs(&entry.full_path) else {
            return;
        };
        let dir = self.active_pane().panel.tab().current_dir.clone();
        let existing_comment = load_descriptions(&dir)
            .get(&entry.name)
            .cloned()
            .unwrap_or_default();
        let locale = self.locale;
        let comment_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(existing_comment)
                .placeholder(tr(
                    locale,
                    "输入该文件的 descript.ion 注释内容…",
                    "Enter descript.ion comment for this file…",
                ))
        });
        let focus_handle = cx.focus_handle();
        comment_input.focus_handle(cx).focus(window, cx);
        let readonly = snapshot.readonly;
        self.attrs_modal = Some(AttrsCommentModalState {
            snapshot,
            dir,
            file_name: entry.name,
            readonly,
            comment_input,
            focus_handle,
        });
        cx.notify();
    }

    pub(crate) fn toggle_attrs_readonly(&mut self, cx: &mut Context<Self>) {
        if let Some(m) = &mut self.attrs_modal {
            m.readonly = !m.readonly;
            cx.notify();
        }
    }

    pub(crate) fn save_attrs_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.attrs_modal.take() else {
            return;
        };
        let comment = m.comment_input.read(cx).value().to_string();
        let attr_res = apply_file_attrs(&m.snapshot.path, m.readonly, None, None);
        let desc_res = set_description(&m.dir, &m.file_name, &comment);
        match (attr_res, desc_res) {
            (Ok(()), Ok(())) => {
                let side = self.active_side;
                self.pane_mut(side).descriptions = load_descriptions(&m.dir);
                self.status_notice = Some(if self.locale.is_en() {
                    format!("Saved attributes & comment for {}", m.file_name)
                } else {
                    format!("已保存 {} 的属性与注释", m.file_name)
                });
            }
            (Err(e), _) | (_, Err(e)) => {
                self.status_notice = Some(if self.locale.is_en() {
                    format!("Failed to save attributes or comment: {e}")
                } else {
                    format!("保存属性或注释失败: {e}")
                });
            }
        }
        self.focus_pane(self.active_side, window, cx);
    }

    pub(crate) fn close_attrs_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.attrs_modal = None;
        self.focus_pane(self.active_side, window, cx);
    }

    pub(crate) fn open_settings_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ed_val = self.config.editor_command.clone().unwrap_or_default();
        let ig_val = self.config.ignore_patterns.join(", ");
        let locale = self.locale;
        #[cfg(target_os = "macos")]
        let editor_ph = tr(
            locale,
            "例如 code、zed 或 open -a TextEdit（留空使用系统默认）",
            "e.g. code, zed, or open -a TextEdit (empty = system default)",
        );
        #[cfg(not(target_os = "macos"))]
        let editor_ph = tr(
            locale,
            "例如 code、zed 或 notepad（留空使用系统默认）",
            "e.g. code, zed, or notepad (empty = system default)",
        );
        let editor_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(ed_val)
                .placeholder(editor_ph)
        });
        let ignore_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(ig_val)
                .placeholder(".git, target, node_modules")
        });
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        self.settings_modal = Some(SettingsModalState {
            tab: SettingsTab::Appearance,
            editor_input,
            ignore_input,
            shortcuts_scroll: UniformListScrollHandle::default(),
            focus_handle,
        });
        cx.notify();
    }

    pub(crate) fn set_settings_tab(&mut self, tab: SettingsTab, cx: &mut Context<Self>) {
        if let Some(m) = &mut self.settings_modal {
            m.tab = tab;
            cx.notify();
        }
    }

    pub(crate) fn set_theme_preference(
        &mut self,
        pref: ThemePreference,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.config.theme = pref;
        let mode = match pref {
            ThemePreference::Light => ThemeMode::Light,
            ThemePreference::Dark | ThemePreference::System => ThemeMode::Dark,
        };
        Theme::change(mode, Some(window), cx);
        Theme::set_scrollbar_mode(ScrollbarMode::Always, cx);
        self.save_config_if_enabled(cx);
        cx.notify();
    }

    pub(crate) fn set_locale_preference(
        &mut self,
        locale: Locale,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.locale = locale;
        self.config.locale = locale.code().to_string();
        self.sync_locale_placeholders(window, cx);
        self.save_config_if_enabled(cx);
        self.status_notice = Some(match locale {
            Locale::ZhCn => "已切换界面语言为简体中文 (zh-CN)".to_string(),
            Locale::EnUs => "Switched UI language to English (en-US)".to_string(),
        });
        cx.notify();
    }

    pub(crate) fn toggle_command_bar(&mut self, cx: &mut Context<Self>) {
        self.config.show_command_bar = !self.config.show_command_bar;
        self.save_config_if_enabled(cx);
        cx.notify();
    }

    pub(crate) fn toggle_show_hidden_default(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let next = !self.config.show_hidden_default;
        self.config.show_hidden_default = next;
        for pane in [&mut self.left, &mut self.right] {
            pane.panel.with_active_tab(|tab, m, s| {
                tab.show_hidden = next;
                tab.rebuild_visible(m, s);
            });
        }
        self.save_config_if_enabled(cx);
        cx.notify();
    }

    pub(crate) fn apply_editor_preset(
        &mut self,
        cmd: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(m) = &self.settings_modal {
            let value = cmd.to_string();
            m.editor_input.update(cx, |inp, cx| {
                inp.set_value(value, window, cx);
            });
        }
        self.config.editor_command = if cmd.trim().is_empty() {
            None
        } else {
            Some(cmd.trim().to_string())
        };
        self.save_config_if_enabled(cx);
        cx.notify();
    }

    pub(crate) fn append_ignore_pattern_preset(
        &mut self,
        pattern: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(m) = &self.settings_modal else {
            return;
        };
        let mut items: Vec<String> = m
            .ignore_input
            .read(cx)
            .value()
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if !items.iter().any(|existing| existing == pattern) {
            items.push(pattern.to_string());
        }
        let joined = items.join(", ");
        m.ignore_input.update(cx, |inp, cx| {
            inp.set_value(joined, window, cx);
        });
        self.config.ignore_patterns = items;
        self.save_config_if_enabled(cx);
        cx.notify();
    }

    pub(crate) fn open_config_directory(&mut self, cx: &mut Context<Self>) {
        let target = self
            .config_path
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| self.config_path.clone());
        let _ = std::fs::create_dir_all(&target);
        match reveal_in_file_manager(&target) {
            Ok(()) => {
                self.status_notice = Some(if self.locale.is_en() {
                    format!("Opened config directory: {}", target.display())
                } else {
                    format!("已打开配置目录: {}", target.display())
                });
            }
            Err(err) => {
                self.status_notice = Some(if self.locale.is_en() {
                    format!("Failed to open config directory: {err}")
                } else {
                    format!("打开配置目录失败: {err}")
                });
            }
        }
        cx.notify();
    }

    pub(crate) fn active_list_focus(&self) -> FocusHandle {
        self.active_pane().list_focus.clone()
    }

    pub(crate) fn config_ref(&self) -> &SlufyConfig {
        &self.config
    }

    pub(crate) fn locale_value(&self) -> Locale {
        self.locale
    }

    pub(crate) fn is_vertical_split(&self) -> bool {
        self.vertical_split
    }

    pub(crate) fn is_dir_tree_open(&self) -> bool {
        self.dir_tree_open
    }

    pub(crate) fn is_thumbnail_mode(&self) -> bool {
        self.thumbnail_mode
    }

    pub(crate) fn is_quick_view_open(&self) -> bool {
        self.quick_view_open
    }

    pub(crate) fn is_settings_modal_open(&self) -> bool {
        self.settings_modal.is_some()
    }

    pub(crate) fn is_active_branch_view(&self) -> bool {
        matches!(
            self.active_pane().panel.tab().vfs_mode,
            Some(VirtualPaneMode::BranchView { .. })
        )
    }

    pub(crate) fn is_active_show_hidden(&self) -> bool {
        self.active_pane().panel.tab().show_hidden
    }

    pub(crate) fn is_active_bench_100k(&self) -> bool {
        self.active_pane().panel.tab().is_synthetic_100k
    }

    pub(crate) fn is_active_remote_ftp(&self) -> bool {
        matches!(
            self.active_pane().panel.tab().vfs_mode,
            Some(VirtualPaneMode::RemoteFtp { .. })
        )
    }

    pub(crate) fn save_settings_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.settings_modal.take() else {
            return;
        };
        let ed = m.editor_input.read(cx).value().trim().to_string();
        self.config.editor_command = if ed.is_empty() { None } else { Some(ed) };
        let ig_raw = m.ignore_input.read(cx).value().to_string();
        self.config.ignore_patterns = ig_raw
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        self.save_config_if_enabled(cx);
        self.status_notice = Some(
            tr(
                self.locale,
                "设置已保存至本地配置文件",
                "Settings saved to local config file",
            )
            .to_string(),
        );
        self.focus_pane(self.active_side, window, cx);
    }

    pub(crate) fn close_settings_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_modal = None;
        self.focus_pane(self.active_side, window, cx);
    }

    /// Clean, 100% draggable window title bar (`WindowControlArea::Drag`).
    ///
    /// Interactive menus and toolbar controls intentionally live in `render_menu_toolbar`
    /// directly beneath this bar (standard client area `HTCLIENT`), preventing Windows
    /// `WM_NCHITTEST` -> `HTCAPTION` from intercepting mouse clicks as window drags.
    fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let i18n = strings_for(self.locale);
        let tab = self.active_pane().panel.tab();
        let active_label = if tab.is_synthetic_100k {
            tr(self.locale, "100K 压测", "100K Benchmark").to_string()
        } else {
            tab.current_dir.to_string_lossy().into_owned()
        };

        TitleBar::new().child(
            h_flex()
                .w_full()
                .min_w_0()
                .items_center()
                .justify_between()
                .gap_4()
                .pr_3()
                .child(
                    h_flex()
                        .flex_none()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(18.0))
                                .rounded(px(4.0))
                                .bg(theme.blue.alpha(0.18))
                                .child(
                                    Icon::new(LucideIcon::Layers)
                                        .xsmall()
                                        .text_color(theme.blue),
                                ),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(theme.foreground)
                                .child("Slufy"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(i18n.subtitle),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_right()
                        .text_xs()
                        .font_family(theme.mono_font_family.clone())
                        .text_color(theme.muted_foreground)
                        .truncate()
                        .child(active_label),
                ),
        )
    }

    fn render_volume_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().colors;
        let mono_font = cx.theme().mono_font_family.clone();
        let active_dir = &self.active_pane().panel.tab().current_dir;

        let mut active_vol_summary: Option<String> = None;
        let mut volume_strip = h_flex()
            .flex_1()
            .items_center()
            .gap_1p5()
            .min_w_0()
            .overflow_x_hidden();

        for (ix, vol) in self.volumes.iter().enumerate() {
            let is_current = active_dir.starts_with(&vol.mount_point);
            if is_current {
                let i18n = strings_for(self.locale);
                active_vol_summary = Some(match self.locale {
                    Locale::ZhCn => format!(
                        "{} · {} {} / {} {}",
                        vol.display_name,
                        i18n.vol_free,
                        format_bytes(vol.available_bytes),
                        i18n.vol_total,
                        format_bytes(vol.total_bytes)
                    ),
                    Locale::EnUs => format!(
                        "{} · {} {} / {} {}",
                        vol.display_name,
                        format_bytes(vol.available_bytes),
                        i18n.vol_free,
                        format_bytes(vol.total_bytes),
                        i18n.vol_total
                    ),
                });
            }
            let mount_target = vol.mount_point.clone();
            let ratio = vol.used_ratio();
            let fill_px = (28.0 * ratio).round().clamp(2.0, 28.0);
            let bar_color = if ratio > 0.9 {
                theme.warning
            } else if is_current {
                theme.blue
            } else {
                theme.secondary_foreground.alpha(0.65)
            };

            volume_strip = volume_strip.child(
                div()
                    .id(("vol-chip", ix))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .h(px(24.0))
                    .px_2()
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(if is_current {
                        theme.blue.alpha(0.65)
                    } else {
                        theme.border
                    })
                    .bg(if is_current {
                        theme.list_active
                    } else {
                        theme.background
                    })
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.secondary_hover))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.navigate_side_to(
                                this.active_side,
                                mount_target.clone(),
                                window,
                                cx,
                            );
                        }),
                    )
                    .child(
                        Icon::new(LucideIcon::HardDrive)
                            .xsmall()
                            .text_color(if is_current {
                                theme.blue
                            } else {
                                theme.muted_foreground
                            }),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(if is_current {
                                gpui_kit::FontWeight::MEDIUM
                            } else {
                                gpui_kit::FontWeight::NORMAL
                            })
                            .text_color(if is_current {
                                theme.foreground
                            } else {
                                theme.secondary_foreground
                            })
                            .child(vol.short_name.clone()),
                    )
                    .child(
                        div()
                            .w(px(28.0))
                            .h(px(4.0))
                            .rounded(px(2.0))
                            .bg(theme.muted)
                            .child(div().w(px(fill_px)).h_full().rounded(px(2.0)).bg(bar_color)),
                    ),
            );
        }

        h_flex()
            .w_full()
            .h(px(32.0))
            .px_3()
            .gap_3()
            .items_center()
            .justify_between()
            .bg(theme.status_bar)
            .border_b_1()
            .border_color(theme.border)
            .child(volume_strip)
            .children(active_vol_summary.map(|summary| {
                div()
                    .flex_none()
                    .text_xs()
                    .font_family(mono_font)
                    .text_color(theme.muted_foreground)
                    .child(summary)
            }))
    }

    fn render_file_pane(&self, side: PanelSide, cx: &mut Context<Self>) -> AnyElement {
        let is_active_side = self.active_side == side;
        let pane = self.pane(side);
        let tab = pane.panel.tab();
        let row_count = tab.visible_indices.len();
        let sort_col = tab.sort_col;
        let sort_asc = tab.sort_asc;
        let active_tab_ix = pane.panel.active_tab;
        let tab_count = pane.panel.tabs.len();
        let (marked_items, total_items, marked_bytes, total_bytes) = tab.stats();
        let load_ms = tab.last_load_ms;
        let filter_ms = tab.last_filter_ms;

        let can_go_back = !tab.history_back.is_empty();
        let can_go_fwd = !tab.history_fwd.is_empty();
        let can_go_up = tab.is_synthetic_100k || tab.current_dir.parent().is_some();

        let theme = cx.theme().colors;
        let mono_font = cx.theme().mono_font_family.clone();
        let top_accent = if is_active_side {
            theme.blue
        } else {
            theme.border
        };

        // Tab strip (32px on 4px scale)
        let mut tabs_row = h_flex()
            .h(px(32.0))
            .px_2()
            .gap_1()
            .items_center()
            .bg(theme.tab_bar)
            .border_b_1()
            .border_color(theme.border);

        for (t_ix, t_session) in pane.panel.tabs.iter().enumerate() {
            let is_tab_active = t_ix == active_tab_ix;
            let is_locked = t_session.locked;
            let title = t_session.title_for(self.locale.is_en());
            let tab_menu_entity = cx.entity();
            let tab_focus_for_menu = pane.list_focus.clone();
            tabs_row = tabs_row.child(
                div()
                    .id((
                        if side == PanelSide::Left {
                            "left-tab"
                        } else {
                            "right-tab"
                        },
                        t_ix,
                    ))
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .h(px(24.0))
                    .px_2p5()
                    .rounded(px(6.0))
                    .bg(if is_tab_active {
                        theme.tab_active
                    } else {
                        theme.tab
                    })
                    .border_1()
                    .border_color(if is_tab_active {
                        theme.border
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.pane_mut(side).panel.active_tab = t_ix;
                            this.sync_watched_dirs();
                            this.sync_pane_inputs(side, window, cx);
                            this.focus_pane(side, window, cx);
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, window, cx| {
                            this.pane_mut(side).panel.active_tab = t_ix;
                            this.active_side = side;
                            this.sync_pane_inputs(side, window, cx);
                            cx.notify();
                        }),
                    )
                    .context_menu(move |menu, _, cx| {
                        let ws = tab_menu_entity.read(cx);
                        let locked = ws.pane(side).panel.tabs[t_ix].locked;
                        let loc = ws.locale;
                        menu.action_context(tab_focus_for_menu.clone())
                            .min_w(px(210.0))
                            .menu_with_icon(
                                if locked {
                                    tr(loc, "解锁此标签页", "Unlock Tab")
                                } else {
                                    tr(loc, "锁定此标签页", "Lock Tab")
                                },
                                if locked {
                                    LucideIcon::LockOpen
                                } else {
                                    LucideIcon::Lock
                                },
                                Box::new(ToggleTabLock),
                            )
                            .menu_with_icon(
                                tr(loc, "在后台复制标签页", "Duplicate Tab in Background"),
                                LucideIcon::Plus,
                                Box::new(OpenTabBackground),
                            )
                            .menu_with_icon(
                                tr(loc, "关闭重复目录标签页", "Close Duplicate Tabs"),
                                LucideIcon::Copy,
                                Box::new(CloseDuplicateTabs),
                            )
                            .separator()
                            .menu_with_icon_and_disabled(
                                tr(loc, "关闭当前标签页", "Close Current Tab"),
                                LucideIcon::X,
                                Box::new(CloseTab),
                                locked || tab_count <= 1,
                            )
                    })
                    .child(
                        Icon::new(if is_locked {
                            LucideIcon::Lock
                        } else {
                            LucideIcon::Folder
                        })
                        .xsmall()
                        .text_color(if is_locked {
                            theme.warning
                        } else if is_tab_active && is_active_side {
                            theme.blue
                        } else {
                            theme.muted_foreground
                        }),
                    )
                    .child(
                        div()
                            .text_xs()
                            .max_w(px(140.0))
                            .truncate()
                            .text_color(if is_tab_active {
                                theme.tab_active_foreground
                            } else {
                                theme.tab_foreground
                            })
                            .child(title),
                    )
                    .when(tab_count > 1 && is_tab_active && !is_locked, |el| {
                        el.child(
                            div()
                                .id(("close-tab", t_ix))
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(16.0))
                                .rounded(px(4.0))
                                .hover(|s| s.bg(theme.secondary_hover))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.active_side = side;
                                        this.execute_command(
                                            CommandId::CLOSE_CURRENT_TAB,
                                            window,
                                            cx,
                                        );
                                    }),
                                )
                                .child(
                                    Icon::new(LucideIcon::X)
                                        .xsmall()
                                        .text_color(theme.muted_foreground),
                                ),
                        )
                    }),
            );
        }

        tabs_row = tabs_row.child(
            Button::new(if side == PanelSide::Left {
                "left-new-tab"
            } else {
                "right-new-tab"
            })
            .tab_stop(false)
            .xsmall()
            .ghost()
            .icon(LucideIcon::Plus)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.active_side = side;
                this.execute_command(CommandId::OPEN_NEW_TAB, window, cx);
            })),
        );

        // Navigation + Path Input + Quick Filter bar (36px on 4px scale)
        let nav_bar = h_flex()
            .h(px(36.0))
            .px_2()
            .gap_1p5()
            .items_center()
            .bg(theme.tab_bar)
            .border_b_1()
            .border_color(theme.border)
            .child(
                Button::new(("nav-back", if side == PanelSide::Left { 0usize } else { 1 }))
                    .tab_stop(false)
                    .xsmall()
                    .ghost()
                    .disabled(!can_go_back)
                    .icon(LucideIcon::ChevronLeft)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.active_side = side;
                        this.execute_command(CommandId::GO_TO_PREV_DIR, window, cx);
                    })),
            )
            .child(
                Button::new(("nav-fwd", if side == PanelSide::Left { 0usize } else { 1 }))
                    .tab_stop(false)
                    .xsmall()
                    .ghost()
                    .disabled(!can_go_fwd)
                    .icon(LucideIcon::ChevronRight)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.active_side = side;
                        this.execute_command(CommandId::GO_TO_NEXT_DIR, window, cx);
                    })),
            )
            .child(
                Button::new(("nav-up", if side == PanelSide::Left { 0usize } else { 1 }))
                    .tab_stop(false)
                    .xsmall()
                    .ghost()
                    .disabled(!can_go_up)
                    .icon(LucideIcon::CornerLeftUp)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.active_side = side;
                        this.execute_command(CommandId::GO_TO_PARENT, window, cx);
                    })),
            )
            .child(
                Button::new((
                    "nav-reload",
                    if side == PanelSide::Left { 0usize } else { 1 },
                ))
                .tab_stop(false)
                .xsmall()
                .ghost()
                .icon(LucideIcon::RefreshCw)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.active_side = side;
                    this.execute_command(CommandId::REREAD_SOURCE, window, cx);
                })),
            )
            .child(render_breadcrumb_or_input(
                side,
                &tab.current_dir,
                tab.vfs_mode.as_ref(),
                tab.is_synthetic_100k,
                (self.quick_view_open || self.dir_tree_open) && !self.vertical_split,
                pane.path_editing,
                self.locale,
                &pane.path_input,
                cx,
            ))
            .child(
                Button::new((
                    "nav-history",
                    if side == PanelSide::Left { 0usize } else { 1 },
                ))
                .tab_stop(false)
                .xsmall()
                .ghost()
                .icon(LucideIcon::Clock)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.active_side = side;
                    this.execute_command(CommandId::DIRECTORY_HISTORY, window, cx);
                })),
            )
            .child(
                Button::new((
                    "nav-hotlist",
                    if side == PanelSide::Left { 0usize } else { 1 },
                ))
                .tab_stop(false)
                .xsmall()
                .ghost()
                .icon(LucideIcon::Star)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.active_side = side;
                    this.execute_command(CommandId::DIRECTORY_HOTLIST, window, cx);
                })),
            )
            .child(
                div()
                    .key_context("SlufyFilterInput")
                    .w(px(
                        if (self.quick_view_open || self.dir_tree_open) && !self.vertical_split {
                            96.0
                        } else {
                            136.0
                        },
                    ))
                    .max_w(relative(0.34))
                    .child(
                        Input::new(&pane.filter_input)
                            .xsmall()
                            .cleanable(true)
                            .prefix(
                                Icon::new(LucideIcon::Search)
                                    .xsmall()
                                    .text_color(theme.muted_foreground),
                            ),
                    ),
            );

        // Optional F7 New Folder / Shift+F4 New File inline bar
        let new_entry_bar = self
            .new_entry
            .as_ref()
            .filter(|ne| ne.side == side)
            .map(|ne| {
                let ne_input = ne.input.clone();
                let ne_input_for_btn = ne.input.clone();
                let (icon, label) = match ne.kind {
                    NewEntryKind::Directory => (
                        LucideIcon::FolderPlus,
                        tr(self.locale, "新建目录", "New Folder"),
                    ),
                    NewEntryKind::File => (
                        LucideIcon::FilePlus,
                        tr(self.locale, "新建文件", "New File"),
                    ),
                };
                h_flex()
                    .key_context("SlufyModalInput")
                    .h(px(36.0))
                    .px_3()
                    .gap_2()
                    .items_center()
                    .bg(theme.secondary)
                    .border_b_1()
                    .border_color(theme.border)
                    .child(Icon::new(icon).small().text_color(theme.primary))
                    .child(div().text_xs().text_color(theme.foreground).child(label))
                    .child(div().flex_1().child(Input::new(&ne_input).xsmall()))
                    .child(
                        Button::new("create-entry-ok")
                            .tab_stop(false)
                            .xsmall()
                            .primary()
                            .label(tr(self.locale, "创建", "Create"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let name = ne_input_for_btn.read(cx).value().to_string();
                                this.commit_new_entry(name, window, cx);
                            })),
                    )
                    .child(
                        Button::new("create-entry-cancel")
                            .tab_stop(false)
                            .xsmall()
                            .ghost()
                            .label(tr(self.locale, "取消", "Cancel"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.new_entry = None;
                                this.focus_pane(this.active_side, window, cx);
                            })),
                    )
            });

        let i18n = strings_for(self.locale);
        // Column header (28px height on 4px grid, exact same pixel widths & padding as rows)
        let header = h_flex()
            .w_full()
            .h(px(28.0))
            .pl(px(ROW_PAD_LEFT))
            .pr(px(ROW_PAD_RIGHT))
            .items_center()
            .bg(theme.table_head)
            .border_b_1()
            .border_color(theme.border)
            .text_xs()
            .text_color(theme.table_head_foreground)
            .child(div().w(px(COL_ICON_W)).flex_none())
            .child(self.render_sort_header(
                side,
                SortColumn::Name,
                i18n.col_name,
                sort_col,
                sort_asc,
                None,
                false,
                cx,
            ))
            .child(self.render_sort_header(
                side,
                SortColumn::Extension,
                i18n.col_ext,
                sort_col,
                sort_asc,
                Some(COL_EXT_W),
                false,
                cx,
            ))
            .child(self.render_sort_header(
                side,
                SortColumn::Size,
                i18n.col_size,
                sort_col,
                sort_asc,
                Some(COL_SIZE_W),
                true,
                cx,
            ))
            .child(self.render_sort_header(
                side,
                SortColumn::Modified,
                i18n.col_modified,
                sort_col,
                sort_asc,
                Some(COL_MODIFIED_W),
                true,
                cx,
            ));

        let scroll_handle = pane.scroll_handle.clone();
        let list_focus = pane.list_focus.clone();
        let list_id = if side == PanelSide::Left {
            "left-file-list"
        } else {
            "right-file-list"
        };

        let entity = cx.entity();
        let list = uniform_list(list_id, row_count, move |range, _window, cx| {
            let ws = entity.read(cx);
            let pane = ws.pane(side);
            let tab = pane.panel.tab();
            let is_active_pane = ws.active_side == side;
            let theme = cx.theme();
            let rename_for_side = ws
                .inline_rename
                .as_ref()
                .filter(|r| r.side == side)
                .map(|r| (r.entry_index, r.input.clone()));

            range
                .map(|vis_ix| {
                    let entry_ix = tab.visible_indices[vis_ix];
                    let entry = &tab.entries[entry_ix as usize];
                    let is_cursor = vis_ix == tab.cursor;
                    let is_marked = tab.marked.contains(&entry_ix);
                    let is_renaming = rename_for_side
                        .as_ref()
                        .is_some_and(|(r_ix, _)| *r_ix == entry_ix);

                    let mark_color = theme.warning;
                    let row_bg = if is_cursor && is_active_pane {
                        theme.list_active
                    } else if is_marked {
                        mark_color.alpha(0.16)
                    } else if is_cursor {
                        theme.secondary
                    } else {
                        theme.table
                    };

                    let row_border = if is_cursor && is_active_pane {
                        theme.list_active_border
                    } else {
                        theme.transparent
                    };

                    let name_color = if is_marked {
                        mark_color
                    } else if entry.is_hidden {
                        theme.muted_foreground
                    } else {
                        theme.foreground
                    };

                    let icon_glyph = match entry.category {
                        FileCategory::Directory => LucideIcon::Folder,
                        FileCategory::Code => LucideIcon::FileCode,
                        FileCategory::Archive => LucideIcon::FileArchive,
                        FileCategory::Document => LucideIcon::FileText,
                        FileCategory::Image => LucideIcon::Image,
                        FileCategory::Media | FileCategory::Executable => LucideIcon::Binary,
                        FileCategory::Generic => LucideIcon::File,
                    };
                    let icon_color = if is_marked {
                        mark_color
                    } else if entry.kind.is_dir_like() {
                        theme.blue
                    } else {
                        theme.secondary_foreground
                    };

                    let row_i18n = strings_for(ws.locale);
                    let size_text: SharedString = match entry.kind {
                        EntryKind::ParentDir => row_i18n.parent_dir_tag.into(),
                        EntryKind::Directory if entry.dir_size_calculated => {
                            format_bytes(entry.size).into()
                        }
                        EntryKind::Directory => row_i18n.dir_tag.into(),
                        EntryKind::File | EntryKind::Symlink => format_bytes(entry.size).into(),
                    };
                    let mod_text: SharedString = if entry.kind == EntryKind::ParentDir {
                        row_i18n.parent_dir_mod.into()
                    } else {
                        entry.modified_display.clone().into()
                    };

                    let name_cell: AnyElement =
                        if is_renaming && let Some((_, input_entity)) = rename_for_side.as_ref() {
                            let input_entity = input_entity.clone();
                            div()
                                .key_context("SlufyModalInput")
                                .flex_1()
                                .min_w_0()
                                .pr(px(12.0))
                                .child(Input::new(&input_entity).xsmall())
                                .into_any_element()
                        } else {
                            div()
                                .flex_1()
                                .min_w_0()
                                .pr(px(12.0))
                                .truncate()
                                .text_xs()
                                .font_weight(if entry.kind.is_dir_like() {
                                    gpui_kit::FontWeight::MEDIUM
                                } else {
                                    gpui_kit::FontWeight::NORMAL
                                })
                                .text_color(name_color)
                                .child(entry.display_stem.clone())
                                .into_any_element()
                        };

                    let click_entity = entity.clone();
                    let right_click_entity = entity.clone();
                    let drag_paths: Option<Vec<PathBuf>> =
                        (!tab.is_synthetic_100k && entry.kind != EntryKind::ParentDir).then(|| {
                            if is_marked && !tab.marked.is_empty() {
                                tab.selected_or_focused_paths()
                            } else {
                                vec![entry.full_path.clone()]
                            }
                        });
                    let drag_label: SharedString = match &drag_paths {
                        Some(paths) if paths.len() > 1 => {
                            if ws.locale.is_en() {
                                format!("Dragging {} items", paths.len()).into()
                            } else {
                                format!("拖动 {} 项", paths.len()).into()
                            }
                        }
                        _ => entry.name.clone().into(),
                    };

                    div()
                        .id((list_id, vis_ix))
                        .w_full()
                        .relative()
                        .flex()
                        .flex_row()
                        .items_center()
                        .h(px(ROW_HEIGHT))
                        .pl(px(ROW_PAD_LEFT))
                        .pr(px(ROW_PAD_RIGHT))
                        .bg(row_bg)
                        .border_y_1()
                        .border_color(row_border)
                        .when_some(drag_paths, move |el, paths| {
                            let label = drag_label.clone();
                            el.on_drag(
                                PaneDragPayload {
                                    source_side: side,
                                    paths,
                                },
                                move |_, _, _, cx| {
                                    let label = label.clone();
                                    cx.new(|_| DragBadge { label })
                                },
                            )
                        })
                        .when(is_marked, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .top(px(3.0))
                                    .bottom(px(3.0))
                                    .w(px(3.0))
                                    .rounded_r(px(2.0))
                                    .bg(mark_color),
                            )
                        })
                        .hover(|s| {
                            if is_cursor && is_active_pane {
                                s
                            } else {
                                s.bg(theme.table_hover)
                            }
                        })
                        .on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, window, cx| {
                            click_entity.update(cx, |this, cx| {
                                this.pane_mut(side).panel.with_active_tab(|t, _, _| {
                                    t.cursor = vis_ix;
                                });
                                this.focus_pane(side, window, cx);
                                if ev.click_count >= 2 {
                                    this.activate_focused_entry(window, cx);
                                }
                            });
                        })
                        .on_mouse_down(MouseButton::Right, move |_, window, cx| {
                            // Do not stop propagation: allow pane-list-host's ContextMenu to open.
                            right_click_entity.update(cx, |this, cx| {
                                this.pane_mut(side).panel.with_active_tab(|t, _, _| {
                                    t.cursor = vis_ix;
                                });
                                this.context_menu_target = Some(ContextMenuTarget::Entry {
                                    side,
                                    visible_row: vis_ix,
                                });
                                this.focus_pane(side, window, cx);
                            });
                        })
                        .child(
                            div()
                                .w(px(COL_ICON_W))
                                .flex_none()
                                .flex()
                                .items_center()
                                .child(Icon::new(icon_glyph).small().text_color(icon_color)),
                        )
                        .child(name_cell)
                        .child(
                            div()
                                .w(px(COL_EXT_W))
                                .flex_none()
                                .truncate()
                                .text_xs()
                                .text_color(theme.secondary_foreground)
                                .child(entry.ext.clone()),
                        )
                        .child(
                            div()
                                .w(px(COL_SIZE_W))
                                .flex_none()
                                .text_right()
                                .text_xs()
                                .font_family(theme.mono_font_family.clone())
                                .text_color(theme.secondary_foreground)
                                .child(size_text),
                        )
                        .child(
                            div()
                                .w(px(COL_MODIFIED_W))
                                .flex_none()
                                .pl(px(12.0))
                                .text_right()
                                .text_xs()
                                .font_family(theme.mono_font_family.clone())
                                .text_color(theme.muted_foreground)
                                .child(mod_text),
                        )
                })
                .collect()
        })
        .size_full()
        .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::FitList)
        .track_scroll(&scroll_handle);

        let footer_summary = match self.locale {
            Locale::ZhCn => {
                if marked_items > 0 {
                    format!(
                        "已标记 {} / {} 项 ({})",
                        format_count(marked_items),
                        format_count(total_items),
                        format_bytes(marked_bytes)
                    )
                } else {
                    format!(
                        "共 {} 项 ({})",
                        format_count(total_items),
                        format_bytes(total_bytes)
                    )
                }
            }
            Locale::EnUs => {
                if marked_items > 0 {
                    format!(
                        "Marked {} / {} ({})",
                        format_count(marked_items),
                        format_count(total_items),
                        format_bytes(marked_bytes)
                    )
                } else {
                    format!(
                        "{} items ({})",
                        format_count(total_items),
                        format_bytes(total_bytes)
                    )
                }
            }
        };
        let perf_text = format!(
            "{} {load_ms:.1}ms · {} {filter_ms:.1}ms",
            i18n.read_label, i18n.view_label
        );

        let menu_entity = cx.entity();
        let menu_list_focus = list_focus.clone();

        let content_body: AnyElement = if self.thumbnail_mode {
            render_thumbnail_grid(
                side,
                self.active_side == side,
                row_count,
                &scroll_handle,
                cx,
            )
        } else {
            list.into_any_element()
        };

        v_flex()
            .size_full()
            .bg(theme.table)
            .child(div().h(px(2.0)).w_full().bg(top_accent))
            .child(tabs_row)
            .child(nav_bar)
            .children(new_entry_bar)
            .when(!self.thumbnail_mode, |d| d.child(header))
            .child(
                div()
                    .id((
                        "pane-list-host",
                        if side == PanelSide::Left { 0usize } else { 1 },
                    ))
                    .key_context("SlufyFileList")
                    .track_focus(&list_focus)
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .capture_any_mouse_down(cx.listener(
                        move |this, ev: &MouseDownEvent, window, cx| {
                            if ev.button == MouseButton::Right {
                                this.context_menu_target = Some(ContextMenuTarget::Blank { side });
                                if this.active_side != side {
                                    this.focus_pane(side, window, cx);
                                }
                            }
                        },
                    ))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.focus_pane(side, window, cx);
                        }),
                    )
                    .drag_over::<ExternalPaths>(|style, _, _, cx| {
                        style.border_2().border_color(cx.theme().blue)
                    })
                    .on_drop::<ExternalPaths>(cx.listener(
                        move |this, external: &ExternalPaths, window, cx| {
                            let paths = external.paths().to_vec();
                            if paths.is_empty() {
                                return;
                            }
                            if this.pane(side).panel.tab().is_synthetic_100k {
                                this.status_notice = Some(
                                    tr(
                                        this.locale,
                                        "100K 压测视图不支持外部文件拖入，请切回真实目录",
                                        "External file drop is not supported in 100K benchmark view; switch to a real folder",
                                    )
                                    .to_string(),
                                );
                                cx.notify();
                                return;
                            }
                            let dst = this.pane(side).panel.tab().current_dir.clone();
                            this.focus_pane(side, window, cx);
                            this.open_transfer_confirm(
                                TransferKind::Copy,
                                paths,
                                Some(dst),
                                window,
                                cx,
                            );
                        },
                    ))
                    .drag_over::<PaneDragPayload>(|style, _, _, cx| {
                        style.border_2().border_color(cx.theme().blue)
                    })
                    .on_drop::<PaneDragPayload>(cx.listener(
                        move |this, payload: &PaneDragPayload, window, cx| {
                            if payload.source_side == side || payload.paths.is_empty() {
                                return;
                            }
                            if this.pane(side).panel.tab().is_synthetic_100k {
                                this.status_notice = Some(
                                    tr(
                                        this.locale,
                                        "100K 压测视图不支持面板拖放，请切回真实目录",
                                        "Pane drag-and-drop is not supported in 100K benchmark view; switch to a real folder",
                                    )
                                    .to_string(),
                                );
                                cx.notify();
                                return;
                            }
                            let dst = this.pane(side).panel.tab().current_dir.clone();
                            this.open_transfer_confirm(
                                TransferKind::Copy,
                                payload.paths.clone(),
                                Some(dst),
                                window,
                                cx,
                            );
                        },
                    ))
                    .context_menu(move |menu, _window, cx| {
                        menu_entity.update(cx, |ws, _cx| {
                            ws.build_pane_context_menu(side, menu_list_focus.clone(), menu)
                        })
                    })
                    .child(content_body)
                    .child(Scrollbar::vertical(&scroll_handle)),
            )
            .child(
                h_flex()
                    .h(px(28.0))
                    .px_3()
                    .items_center()
                    .justify_between()
                    .bg(theme.status_bar)
                    .border_t_1()
                    .border_color(theme.border)
                    .text_xs()
                    .child(
                        div()
                            .font_family(mono_font.clone())
                            .text_color(if marked_items > 0 {
                                theme.warning
                            } else {
                                theme.secondary_foreground
                            })
                            .child(footer_summary),
                    )
                    .child(
                        div()
                            .font_family(mono_font)
                            .text_color(theme.muted_foreground)
                            .child(perf_text),
                    ),
            )
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_sort_header(
        &self,
        side: PanelSide,
        col: SortColumn,
        label: &'static str,
        active_col: SortColumn,
        sort_asc: bool,
        fixed_width: Option<f32>,
        align_right: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let is_sorted = col == active_col;
        let sort_icon = is_sorted.then(|| {
            Icon::new(if sort_asc {
                LucideIcon::ArrowUp
            } else {
                LucideIcon::ArrowDown
            })
            .xsmall()
            .text_color(theme.blue)
        });

        let base = h_flex()
            .id((label, if side == PanelSide::Left { 0usize } else { 1 }))
            .h_full()
            .items_center()
            .gap_1()
            .cursor_pointer()
            .when(align_right, |d| d.justify_end())
            .map(|d| match fixed_width {
                Some(w) => d.w(px(w)).flex_none(),
                None => d.flex_1().min_w_0().pr(px(12.0)),
            })
            .text_color(if is_sorted {
                theme.foreground
            } else {
                theme.muted_foreground
            })
            .hover(|s| s.text_color(theme.foreground))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    this.active_side = side;
                    this.sort_active_by(col, cx);
                    this.focus_pane(side, window, cx);
                }),
            )
            .when(align_right, |d| d.children(sort_icon.clone()))
            .child(label)
            .when(!align_right, |d| d.children(sort_icon));

        base.into_any_element()
    }

    fn build_pane_context_menu(
        &mut self,
        side: PanelSide,
        list_focus: FocusHandle,
        menu: PopupMenu,
    ) -> PopupMenu {
        let target =
            self.context_menu_target
                .take()
                .filter(|t| match t {
                    ContextMenuTarget::Entry { side: s, .. }
                    | ContextMenuTarget::Blank { side: s } => *s == side,
                })
                .unwrap_or_else(|| {
                    let tab = self.pane(side).panel.tab();
                    if tab.visible_indices.is_empty() {
                        ContextMenuTarget::Blank { side }
                    } else {
                        ContextMenuTarget::Entry {
                            side,
                            visible_row: tab.cursor,
                        }
                    }
                });

        let tab = self.pane(side).panel.tab();
        let sort_col = tab.sort_col;
        let show_hidden = tab.show_hidden;
        let is_bench = tab.is_synthetic_100k;
        let loc = self.locale;
        #[cfg(target_os = "macos")]
        let reveal_dir_label = tr(loc, "在 Finder 中打开目录", "Open Folder in Finder");
        #[cfg(not(target_os = "macos"))]
        let reveal_dir_label = tr(loc, "在资源管理器中打开目录", "Open Folder in File Manager");
        #[cfg(target_os = "macos")]
        let reveal_item_label = tr(loc, "在 Finder 中显示", "Reveal in Finder");
        #[cfg(not(target_os = "macos"))]
        let reveal_item_label = tr(loc, "在资源管理器中定位", "Reveal in File Manager");
        #[cfg(target_os = "macos")]
        let trash_label = tr(loc, "移到废纸篓", "Move to Trash");
        #[cfg(not(target_os = "macos"))]
        let trash_label = tr(loc, "移入回收站", "Move to Trash");
        let menu = menu
            .action_context(list_focus)
            .min_w(px(256.0))
            .max_h(px(620.0));

        match target {
            ContextMenuTarget::Blank { .. } => menu
                .menu_with_icon_and_disabled(
                    tr(loc, "新建目录", "New Folder"),
                    LucideIcon::FolderPlus,
                    Box::new(OpenNewFolder),
                    is_bench,
                )
                .menu_with_icon_and_disabled(
                    tr(loc, "新建空白文件", "New Blank File"),
                    LucideIcon::FilePlus,
                    Box::new(OpenNewFile),
                    is_bench,
                )
                .menu_with_icon_and_disabled(
                    tr(loc, "粘贴文件", "Paste Files"),
                    LucideIcon::ClipboardPaste,
                    Box::new(ClipboardPasteFiles),
                    is_bench,
                )
                .menu_with_icon(
                    tr(loc, "刷新当前目录", "Refresh Folder"),
                    LucideIcon::RefreshCw,
                    Box::new(ReloadSource),
                )
                .menu_with_icon_and_disabled(
                    tr(loc, "统计全部目录大小", "Calculate All Folder Sizes"),
                    LucideIcon::Calculator,
                    Box::new(CountAllDirSizes),
                    is_bench,
                )
                .separator()
                .menu_with_icon(
                    tr(loc, "全选可见项", "Select All Visible"),
                    LucideIcon::SquareCheck,
                    Box::new(SelectAllVisible),
                )
                .menu_with_icon(
                    tr(loc, "反向标记", "Invert Selection"),
                    LucideIcon::ArrowLeftRight,
                    Box::new(InvertMarks),
                )
                .menu_with_icon(
                    tr(loc, "取消全部标记", "Unselect All"),
                    LucideIcon::X,
                    Box::new(ClearAllMarks),
                )
                .separator()
                .menu_with_check(
                    tr(loc, "按名称排序", "Sort by Name"),
                    sort_col == SortColumn::Name,
                    Box::new(SortByName),
                )
                .menu_with_check(
                    tr(loc, "按扩展名排序", "Sort by Extension"),
                    sort_col == SortColumn::Extension,
                    Box::new(SortByExt),
                )
                .menu_with_check(
                    tr(loc, "按大小排序", "Sort by Size"),
                    sort_col == SortColumn::Size,
                    Box::new(SortBySize),
                )
                .menu_with_check(
                    tr(loc, "按修改时间排序", "Sort by Modified Date"),
                    sort_col == SortColumn::Modified,
                    Box::new(SortByModified),
                )
                .menu_with_check(
                    tr(loc, "显示隐藏文件", "Show Hidden Files"),
                    show_hidden,
                    Box::new(ToggleHidden),
                )
                .separator()
                .menu_with_icon(
                    reveal_dir_label,
                    LucideIcon::FolderOpen,
                    Box::new(RevealCurrentDirInExplorer),
                )
                .menu_with_icon(
                    tr(loc, "在此处打开终端", "Open Terminal Here"),
                    LucideIcon::Terminal,
                    Box::new(OpenTerminalHere),
                ),

            ContextMenuTarget::Entry { visible_row, .. } => {
                let entry_kind = tab
                    .visible_indices
                    .get(visible_row)
                    .map(|&ix| tab.entries[ix as usize].kind)
                    .unwrap_or(EntryKind::ParentDir);

                match entry_kind {
                    EntryKind::ParentDir => menu
                        .menu_with_icon(
                            tr(loc, "返回上级目录", "Go to Parent Folder"),
                            LucideIcon::CornerLeftUp,
                            Box::new(GoParent),
                        )
                        .menu_with_icon(
                            tr(loc, "刷新当前目录", "Refresh Folder"),
                            LucideIcon::RefreshCw,
                            Box::new(ReloadSource),
                        )
                        .separator()
                        .menu_with_icon_and_disabled(
                            tr(loc, "新建目录", "New Folder"),
                            LucideIcon::FolderPlus,
                            Box::new(OpenNewFolder),
                            is_bench,
                        )
                        .menu_with_icon_and_disabled(
                            tr(loc, "新建空白文件", "New Blank File"),
                            LucideIcon::FilePlus,
                            Box::new(OpenNewFile),
                            is_bench,
                        )
                        .separator()
                        .menu_with_icon(
                            reveal_dir_label,
                            LucideIcon::FolderOpen,
                            Box::new(RevealCurrentDirInExplorer),
                        )
                        .menu_with_icon(
                            tr(loc, "在此处打开终端", "Open Terminal Here"),
                            LucideIcon::Terminal,
                            Box::new(OpenTerminalHere),
                        ),

                    EntryKind::Directory => menu
                        .menu_with_icon(
                            tr(loc, "进入目录", "Open Folder"),
                            LucideIcon::FolderOpen,
                            Box::new(ActivateEntry),
                        )
                        .menu_with_icon_and_disabled(
                            tr(loc, "在新标签页中打开", "Open in New Tab"),
                            LucideIcon::Plus,
                            Box::new(OpenDirInNewTab),
                            is_bench,
                        )
                        .separator()
                        .menu_with_icon_and_disabled(
                            tr(loc, "重命名", "Rename"),
                            LucideIcon::Pencil,
                            Box::new(StartInlineRename),
                            is_bench,
                        )
                        .menu_with_icon(
                            tr(loc, "切换标记", "Toggle Mark"),
                            LucideIcon::SquareCheck,
                            Box::new(MarkAndAdvance),
                        )
                        .separator()
                        .menu_with_icon_and_disabled(
                            tr(loc, "复制文件到剪贴板", "Copy to Clipboard"),
                            LucideIcon::Copy,
                            Box::new(ClipboardCopyFiles),
                            is_bench,
                        )
                        .menu_with_icon_and_disabled(
                            tr(loc, "剪切文件到剪贴板", "Cut to Clipboard"),
                            LucideIcon::Scissors,
                            Box::new(ClipboardCutFiles),
                            is_bench,
                        )
                        .menu_with_icon_and_disabled(
                            tr(loc, "复制到目标面板", "Copy to Target Pane"),
                            LucideIcon::FolderInput,
                            Box::new(CopyFiles),
                            is_bench,
                        )
                        .menu_with_icon_and_disabled(
                            tr(loc, "移动到目标面板", "Move to Target Pane"),
                            LucideIcon::ArrowRightLeft,
                            Box::new(MoveFiles),
                            is_bench,
                        )
                        .item(
                            PopupMenuItem::new(trash_label)
                                .icon(LucideIcon::Trash)
                                .danger()
                                .disabled(is_bench)
                                .action(Box::new(DeleteFiles)),
                        )
                        .item(
                            PopupMenuItem::new(tr(loc, "永久删除", "Delete Permanently"))
                                .icon(LucideIcon::TriangleAlert)
                                .danger()
                                .disabled(is_bench)
                                .action(Box::new(DeleteFilesPermanent)),
                        )
                        .separator()
                        .menu_with_icon(
                            tr(loc, "复制完整路径", "Copy Full Path"),
                            LucideIcon::Clipboard,
                            Box::new(CopyFullPaths),
                        )
                        .menu_with_icon(
                            tr(loc, "仅复制目录名", "Copy Folder Name"),
                            LucideIcon::Copy,
                            Box::new(CopyNamesOnly),
                        )
                        .separator()
                        .menu_with_icon_and_disabled(
                            reveal_item_label,
                            LucideIcon::ExternalLink,
                            Box::new(RevealInExplorer),
                            is_bench,
                        )
                        .menu_with_icon(
                            tr(
                                loc,
                                "在当前面板目录打开终端",
                                "Open Terminal in Active Folder",
                            ),
                            LucideIcon::Terminal,
                            Box::new(OpenTerminalHere),
                        ),

                    EntryKind::File | EntryKind::Symlink => {
                        let is_archive_file = tab
                            .visible_indices
                            .get(visible_row)
                            .map(|&ix| {
                                detect_archive_format(&tab.entries[ix as usize].full_path).is_some()
                            })
                            .unwrap_or(false);
                        menu.menu_with_icon_and_disabled(
                            if is_archive_file {
                                tr(loc, "进入压缩包浏览", "Browse Archive")
                            } else {
                                tr(loc, "打开（系统默认程序）", "Open (Default App)")
                            },
                            if is_archive_file {
                                LucideIcon::FileArchive
                            } else {
                                LucideIcon::ExternalLink
                            },
                            Box::new(ActivateEntry),
                            is_bench,
                        )
                        .when(is_archive_file, |m| {
                            m.menu_with_icon(
                                tr(loc, "解压到目标面板", "Extract to Target Pane"),
                                LucideIcon::Archive,
                                Box::new(UnpackFiles),
                            )
                            .menu_with_icon(
                                tr(loc, "校验归档完整性", "Test Archive Integrity"),
                                LucideIcon::Check,
                                Box::new(TestArchive),
                            )
                        })
                        .menu_with_icon_and_disabled(
                            tr(loc, "Lister 查看", "View in Lister"),
                            LucideIcon::Eye,
                            Box::new(OpenLister),
                            is_bench,
                        )
                        .menu_with_icon_and_disabled(
                            tr(loc, "文本编辑器打开", "Open in Text Editor"),
                            LucideIcon::FileCode,
                            Box::new(EditFile),
                            is_bench,
                        )
                        .menu_with_icon(
                            tr(loc, "快速预览窗格", "Quick View Pane"),
                            LucideIcon::FileText,
                            Box::new(ToggleQuickView),
                        )
                        .separator()
                        .menu_with_icon_and_disabled(
                            tr(loc, "打包压缩选中项", "Pack Selected Items"),
                            LucideIcon::Archive,
                            Box::new(PackFiles),
                            is_bench,
                        )
                        .menu_with_icon_and_disabled(
                            tr(loc, "重命名", "Rename"),
                            LucideIcon::Pencil,
                            Box::new(StartInlineRename),
                            is_bench,
                        )
                        .menu_with_icon(
                            tr(loc, "切换标记", "Toggle Mark"),
                            LucideIcon::SquareCheck,
                            Box::new(MarkAndAdvance),
                        )
                        .menu_with_icon(
                            tr(loc, "标记同扩展名文件", "Select Same Extension"),
                            LucideIcon::Check,
                            Box::new(MarkSameExtension),
                        )
                        .separator()
                        .menu_with_icon_and_disabled(
                            tr(loc, "复制文件到剪贴板", "Copy to Clipboard"),
                            LucideIcon::Copy,
                            Box::new(ClipboardCopyFiles),
                            is_bench,
                        )
                        .menu_with_icon_and_disabled(
                            tr(loc, "剪切文件到剪贴板", "Cut to Clipboard"),
                            LucideIcon::Scissors,
                            Box::new(ClipboardCutFiles),
                            is_bench,
                        )
                        .menu_with_icon_and_disabled(
                            tr(loc, "复制到目标面板", "Copy to Target Pane"),
                            LucideIcon::FolderInput,
                            Box::new(CopyFiles),
                            is_bench,
                        )
                        .menu_with_icon_and_disabled(
                            tr(loc, "移动到目标面板", "Move to Target Pane"),
                            LucideIcon::ArrowRightLeft,
                            Box::new(MoveFiles),
                            is_bench,
                        )
                        .item(
                            PopupMenuItem::new(trash_label)
                                .icon(LucideIcon::Trash)
                                .danger()
                                .disabled(is_bench)
                                .action(Box::new(DeleteFiles)),
                        )
                        .item(
                            PopupMenuItem::new(tr(loc, "永久删除", "Delete Permanently"))
                                .icon(LucideIcon::TriangleAlert)
                                .danger()
                                .disabled(is_bench)
                                .action(Box::new(DeleteFilesPermanent)),
                        )
                        .separator()
                        .menu_with_icon(
                            tr(loc, "复制完整路径", "Copy Full Path"),
                            LucideIcon::Clipboard,
                            Box::new(CopyFullPaths),
                        )
                        .menu_with_icon(
                            tr(loc, "仅复制文件名", "Copy Filename Only"),
                            LucideIcon::Copy,
                            Box::new(CopyNamesOnly),
                        )
                        .separator()
                        .menu_with_icon_and_disabled(
                            reveal_item_label,
                            LucideIcon::FolderOpen,
                            Box::new(RevealInExplorer),
                            is_bench,
                        )
                        .menu_with_icon(
                            tr(loc, "在所在目录打开终端", "Open Terminal in Folder"),
                            LucideIcon::Terminal,
                            Box::new(OpenTerminalHere),
                        )
                    }
                }
            }
        }
    }

    fn render_viewer_panel(&self, fullscreen: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let loc = self.locale;
        let is_en = loc.is_en();
        let title = self
            .viewer
            .as_ref()
            .and_then(|v| v.path.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| tr(loc, "快速预览 (Quick View)", "Quick View").to_string());

        let meta_info = self.viewer.as_ref().map(|v| {
            let mode_str = match v.mode {
                ViewerMode::Text => {
                    let enc_label = v.detected_encoding_label_for(is_en);
                    if is_en {
                        format!("{enc_label} Text")
                    } else {
                        format!("{enc_label} 文本")
                    }
                }
                ViewerMode::Hex => tr(loc, "十六进制 (Hex)", "Hex").to_string(),
                ViewerMode::Image => tr(loc, "图片预览", "Image Preview").to_string(),
            };
            let cap_note = if v.line_index_capped && v.mode == ViewerMode::Text {
                tr(loc, " · 首段 16MB", " · First 16MB")
            } else {
                ""
            };
            format!("{} · {mode_str}{cap_note}", format_bytes(v.file_size))
        });

        let current_mode = self.viewer.as_ref().map(|v| v.mode);
        let viewer_is_image = self.viewer.as_ref().is_some_and(|v| v.is_image);
        let active_enc = self.viewer.as_ref().map(|v| v.encoding_choice);
        let wrap_on = self.viewer.as_ref().is_some_and(|v| v.wrap_enabled);
        let search_hit_total = self.viewer_search_hits.len();
        let search_hit_idx = if search_hit_total > 0 {
            self.viewer_search_cursor + 1
        } else {
            0
        };
        let footer_status = self
            .viewer
            .as_ref()
            .map(|v| match v.mode {
                ViewerMode::Image => {
                    if is_en {
                        format!("Image View · {}", v.path.display())
                    } else {
                        format!("图像视图 · {}", v.path.display())
                    }
                }
                _ => {
                    if is_en {
                        format!(
                            "{} lines · {}",
                            format_count(v.row_count()),
                            v.path.display()
                        )
                    } else {
                        format!(
                            "共 {} 行 · {}",
                            format_count(v.row_count()),
                            v.path.display()
                        )
                    }
                }
            })
            .unwrap_or_else(|| {
                tr(loc, "未选择可预览文件", "No previewable file selected").to_string()
            });

        // 32px top header aligns continuously with adjacent file panes' 32px tab strip
        let header = h_flex()
            .h(px(32.0))
            .px_3()
            .gap_2()
            .items_center()
            .justify_between()
            .bg(theme.tab_bar)
            .border_b_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .flex_1()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .overflow_hidden()
                    .child(
                        div().flex_none().flex().items_center().child(
                            Icon::new(if viewer_is_image {
                                LucideIcon::Image
                            } else {
                                LucideIcon::Eye
                            })
                            .small()
                            .text_color(theme.blue),
                        ),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex_shrink(1.0)
                            .text_xs()
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .truncate()
                            .text_color(theme.foreground)
                            .child(title),
                    )
                    .children(meta_info.map(|info| {
                        div()
                            .flex_none()
                            .text_xs()
                            .font_family(theme.mono_font_family.clone())
                            .text_color(theme.muted_foreground)
                            .child(info)
                    })),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap_1()
                    .flex_none()
                    .when(current_mode.is_some(), |bar| {
                        let is_img = current_mode == Some(ViewerMode::Image);
                        let is_hex = current_mode == Some(ViewerMode::Hex);
                        let is_txt = current_mode == Some(ViewerMode::Text);
                        bar.when(viewer_is_image, |b| {
                            b.child(
                                Button::new("viewer-mode-img")
                                    .tab_stop(false)
                                    .xsmall()
                                    .when(is_img, |btn| btn.primary())
                                    .when(!is_img, |btn| btn.ghost())
                                    .label(tr(loc, "图片", "Image"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if let Some(v) = &mut this.viewer {
                                            v.mode = ViewerMode::Image;
                                            this.restore_list_focus_if_idle(window, cx);
                                            cx.notify();
                                        }
                                    })),
                            )
                        })
                        .child(
                            Button::new("viewer-mode-text")
                                .tab_stop(false)
                                .xsmall()
                                .when(is_txt, |b| b.primary())
                                .when(!is_txt, |b| b.ghost())
                                .label(tr(loc, "文本", "Text"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if let Some(v) = &mut this.viewer {
                                        v.mode = ViewerMode::Text;
                                        this.viewer_top_row = 0;
                                        this.viewer_scroll.scroll_to_item(0, ScrollStrategy::Top);
                                        this.restore_list_focus_if_idle(window, cx);
                                        cx.notify();
                                    }
                                })),
                        )
                        .child(
                            Button::new("viewer-mode-hex")
                                .tab_stop(false)
                                .xsmall()
                                .when(is_hex, |b| b.primary())
                                .when(!is_hex, |b| b.ghost())
                                .label("Hex")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if let Some(v) = &mut this.viewer {
                                        v.mode = ViewerMode::Hex;
                                        this.viewer_top_row = 0;
                                        this.viewer_scroll.scroll_to_item(0, ScrollStrategy::Top);
                                        this.restore_list_focus_if_idle(window, cx);
                                        cx.notify();
                                    }
                                })),
                        )
                    })
                    .child(
                        Button::new("viewer-close")
                            .tab_stop(false)
                            .xsmall()
                            .ghost()
                            .icon(LucideIcon::X)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if fullscreen {
                                    this.lister_fullscreen = false;
                                } else {
                                    this.quick_view_open = false;
                                }
                                this.focus_pane(this.active_side, window, cx);
                            })),
                    ),
            );

        // Secondary 36px toolbar aligned with adjacent panes' 36px nav_bar (zoom / encoding / search).
        let sub_toolbar: Option<AnyElement> = self.viewer.as_ref().map(|v| match v.mode {
            ViewerMode::Image => {
                let cur_zoom = self.viewer_zoom;
                let zoom_opts: &[(Option<f32>, &str)] = &[
                    (None, tr(loc, "自适应", "Fit")),
                    (Some(0.5), "50%"),
                    (Some(1.0), "100%"),
                    (Some(1.5), "150%"),
                    (Some(2.0), "200%"),
                ];
                let mut bar = h_flex()
                    .h(px(36.0))
                    .px_3()
                    .gap_1p5()
                    .items_center()
                    .justify_between()
                    .bg(theme.tab_bar)
                    .border_b_1()
                    .border_color(theme.border);
                let mut pills = h_flex().items_center().gap_1();
                for (ix, &(z, lbl)) in zoom_opts.iter().enumerate() {
                    let active = cur_zoom == z;
                    pills = pills.child(
                        Button::new(("img-zoom", ix))
                            .tab_stop(false)
                            .xsmall()
                            .when(active, |b| b.primary())
                            .when(!active, |b| b.ghost())
                            .label(lbl)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.viewer_zoom = z;
                                cx.notify();
                            })),
                    );
                }
                bar = bar.child(pills).child(
                    div()
                        .text_xs()
                        .font_family(theme.mono_font_family.clone())
                        .text_color(theme.muted_foreground)
                        .child(
                            v.image_dimensions
                                .map(|(w, h)| format!("{w} × {h} px"))
                                .unwrap_or_else(|| {
                                    tr(loc, "原生图像渲染", "Native Image").to_string()
                                }),
                        ),
                );
                bar.into_any_element()
            }
            ViewerMode::Text | ViewerMode::Hex => {
                let mut enc_bar = h_flex().items_center().gap_1();
                for (ix, &enc) in [
                    TextEncodingChoice::Auto,
                    TextEncodingChoice::Utf8,
                    TextEncodingChoice::Gbk,
                    TextEncodingChoice::Utf16Le,
                ]
                .iter()
                .enumerate()
                {
                    let active = active_enc == Some(enc);
                    enc_bar = enc_bar.child(
                        Button::new(("viewer-enc", ix))
                            .tab_stop(false)
                            .xsmall()
                            .when(active, |b| b.secondary())
                            .when(!active, |b| b.ghost())
                            .label(enc.label_for(is_en))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(v) = &mut this.viewer {
                                    v.set_encoding(enc);
                                    this.refresh_viewer_search(cx);
                                }
                            })),
                    );
                }
                h_flex()
                    .h(px(36.0))
                    .px_2()
                    .gap_1p5()
                    .items_center()
                    .justify_between()
                    .bg(theme.tab_bar)
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .child(enc_bar)
                            .child(
                                Button::new("viewer-wrap-toggle")
                                    .tab_stop(false)
                                    .xsmall()
                                    .when(wrap_on, |b| b.primary())
                                    .when(!wrap_on, |b| b.ghost())
                                    .label(tr(loc, "换行", "Wrap"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(v) = &mut this.viewer {
                                            v.wrap_enabled = !v.wrap_enabled;
                                            cx.notify();
                                        }
                                    })),
                            )
                            .child(
                                Button::new("viewer-copy-text")
                                    .tab_stop(false)
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIcon::Copy)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(v) = &this.viewer {
                                            let snippet = v.extract_text_snippet(256 * 1024);
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                snippet,
                                            ));
                                            this.status_notice = Some(
                                                tr(
                                                    this.locale,
                                                    "已复制当前预览文本到剪贴板",
                                                    "Copied preview text to clipboard",
                                                )
                                                .to_string(),
                                            );
                                            cx.notify();
                                        }
                                    })),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .w(px(130.0))
                                    .child(Input::new(&self.viewer_search_input).xsmall()),
                            )
                            .when(search_hit_total > 0, |el| {
                                el.child(
                                    div()
                                        .text_xs()
                                        .font_family(theme.mono_font_family.clone())
                                        .text_color(theme.blue)
                                        .child(format!("{search_hit_idx}/{search_hit_total}")),
                                )
                                .child(
                                    Button::new("viewer-find-prev")
                                        .tab_stop(false)
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIcon::ArrowUp)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.step_viewer_search(-1, cx);
                                        })),
                                )
                                .child(
                                    Button::new("viewer-find-next")
                                        .tab_stop(false)
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIcon::ArrowDown)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.step_viewer_search(1, cx);
                                        })),
                                )
                            }),
                    )
                    .into_any_element()
            }
        });

        let body: AnyElement = if let Some(viewer) = &self.viewer {
            if viewer.mode == ViewerMode::Image {
                let img_path = viewer.path.clone();
                let img_el = match (self.viewer_zoom, viewer.image_dimensions) {
                    (Some(scale), Some((w, h))) => img(img_path)
                        .w(px((w as f32) * scale))
                        .h(px((h as f32) * scale))
                        .object_fit(ObjectFit::Contain)
                        .into_any_element(),
                    _ => img(img_path)
                        .max_w_full()
                        .max_h_full()
                        .object_fit(ObjectFit::Contain)
                        .into_any_element(),
                };
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .bg(theme.background)
                    .flex()
                    .items_center()
                    .justify_center()
                    .p_4()
                    .child(img_el)
                    .into_any_element()
            } else {
                let total_rows = viewer.row_count();
                let scroll = self.viewer_scroll.clone();
                let entity = cx.entity();
                let list = uniform_list("mmap-viewer-list", total_rows, move |range, _, cx| {
                    let ws = entity.read(cx);
                    let theme = cx.theme();
                    let Some(v) = &ws.viewer else {
                        return Vec::new();
                    };
                    let is_text = v.mode == ViewerMode::Text;
                    let wrap_enabled = v.wrap_enabled;
                    let hits = &ws.viewer_search_hits;
                    let active_hit_row = hits.get(ws.viewer_search_cursor).copied();
                    range
                        .map(|row_ix| {
                            let line_str = v.render_row(row_ix);
                            let trimmed = line_str.trim_start();
                            let is_active_hit = active_hit_row == Some(row_ix);
                            let is_any_hit =
                                !hits.is_empty() && hits.binary_search(&row_ix).is_ok();
                            let row_bg = if is_active_hit {
                                theme.selection
                            } else if is_any_hit {
                                theme.table_hover
                            } else {
                                gpui_kit::transparent_black()
                            };
                            let line_color = if !is_text {
                                theme.foreground
                            } else if trimmed.starts_with('#') {
                                theme.blue
                            } else if trimmed.starts_with("```") || trimmed.starts_with('|') {
                                theme.secondary_foreground
                            } else {
                                theme.foreground
                            };
                            div()
                                .w_full()
                                .flex()
                                .flex_row()
                                .items_center()
                                .h(px(VIEWER_ROW_HEIGHT))
                                .pl(px(ROW_PAD_LEFT))
                                .pr(px(18.0))
                                .bg(row_bg)
                                .font_family(theme.mono_font_family.clone())
                                .text_xs()
                                .when(is_text, |d| {
                                    d.child(
                                        div()
                                            .w(px(44.0))
                                            .flex_none()
                                            .pr_3()
                                            .text_right()
                                            .text_color(theme.muted_foreground)
                                            .child(format!("{}", row_ix + 1)),
                                    )
                                })
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .when(!wrap_enabled, |d| d.truncate())
                                        .text_color(line_color)
                                        .child(line_str),
                                )
                        })
                        .collect()
                })
                .size_full()
                .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::FitList)
                .track_scroll(&scroll);

                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .bg(theme.table)
                    .child(list)
                    .child(Scrollbar::vertical(&scroll))
                    .into_any_element()
            }
        } else {
            let msg = self.viewer_error.clone().unwrap_or_else(|| {
                tr(
                    loc,
                    "移动光标到任意文件即可实时内存映射预览",
                    "Select any file to preview via zero-copy memory mapping",
                )
                .to_string()
            });
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .p_6()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(msg)
                .into_any_element()
        };

        let footer = h_flex()
            .h(px(28.0))
            .px_3()
            .items_center()
            .bg(theme.status_bar)
            .border_t_1()
            .border_color(theme.border)
            .text_xs()
            .font_family(theme.mono_font_family.clone())
            .text_color(theme.muted_foreground)
            .child(div().truncate().child(footer_status));

        v_flex()
            .id(if fullscreen {
                "lister-fullscreen-host"
            } else {
                "quick-view-host"
            })
            .key_context(if fullscreen {
                "SlufyLister"
            } else {
                "SlufyQuickView"
            })
            .track_focus(&self.viewer_focus)
            .size_full()
            .bg(theme.table)
            .child(div().h(px(2.0)).w_full().bg(theme.border))
            .child(header)
            .children(sub_toolbar)
            .child(body)
            .child(footer)
            .into_any_element()
    }

    fn render_bottom_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let i18n = strings_for(self.locale);
        let keys: &[(&str, &str, CommandId)] = &[
            (
                compact_command_shortcut(CommandId::RENAME_SINGLE_FILE).unwrap_or("F2"),
                i18n.action_rename,
                CommandId::RENAME_SINGLE_FILE,
            ),
            (
                compact_command_shortcut(CommandId::LIST_VIEWER).unwrap_or("F3"),
                i18n.action_view,
                CommandId::LIST_VIEWER,
            ),
            (
                compact_command_shortcut(CommandId::EDIT_FILE).unwrap_or("F4"),
                i18n.action_edit,
                CommandId::EDIT_FILE,
            ),
            (
                compact_command_shortcut(CommandId::COPY_FILES).unwrap_or("F5"),
                i18n.action_copy,
                CommandId::COPY_FILES,
            ),
            (
                compact_command_shortcut(CommandId::MOVE_FILES).unwrap_or("F6"),
                i18n.action_move,
                CommandId::MOVE_FILES,
            ),
            (
                compact_command_shortcut(CommandId::MKDIR).unwrap_or("F7"),
                i18n.action_mkdir,
                CommandId::MKDIR,
            ),
            (
                compact_command_shortcut(CommandId::DELETE_FILES).unwrap_or("F8"),
                i18n.action_delete,
                CommandId::DELETE_FILES,
            ),
            (
                compact_command_shortcut(CommandId::SRC_QUICK_VIEW).unwrap_or("Ctrl+Q"),
                i18n.action_preview,
                CommandId::SRC_QUICK_VIEW,
            ),
            (
                compact_command_shortcut(CommandId::COMMAND_BROWSER).unwrap_or("Ctrl+K"),
                i18n.action_palette,
                CommandId::COMMAND_BROWSER,
            ),
        ];

        let mut key_deck = h_flex().items_center().gap_1p5();
        for (ix, &(k, label, cmd_id)) in keys.iter().enumerate() {
            key_deck = key_deck.child(
                div()
                    .id(("fn-key", ix))
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_1p5()
                    .h(px(24.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.secondary_hover))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.execute_command(cmd_id, window, cx);
                        }),
                    )
                    .child(Kbd::label(k).outline())
                    .child(div().text_xs().text_color(theme.foreground).child(label)),
            );
        }

        let has_notice = self.status_notice.is_some();
        let notice = self
            .status_notice
            .clone()
            .unwrap_or_else(|| i18n.bottom_hint.to_string());
        let notice_color = if has_notice {
            let lower = notice.to_ascii_lowercase();
            if notice.contains("失败")
                || notice.contains("不能")
                || notice.contains("错误")
                || notice.contains("无法")
                || lower.contains("failed")
                || lower.contains("cannot")
                || lower.contains("error")
                || lower.contains("unable")
                || lower.contains("invalid")
            {
                theme.warning
            } else {
                theme.foreground
            }
        } else {
            theme.secondary_foreground
        };

        h_flex()
            .h(px(32.0))
            .px_3()
            .items_center()
            .justify_between()
            .bg(theme.status_bar)
            .border_t_1()
            .border_color(theme.status_bar_border)
            .child(div().flex_none().child(key_deck))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pl_4()
                    .text_right()
                    .text_xs()
                    .truncate()
                    .text_color(notice_color)
                    .child(notice),
            )
    }

    fn render_command_palette(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let cmds = self.filtered_palette_commands(cx);
        if !cmds.is_empty() && self.palette_cursor >= cmds.len() {
            self.palette_cursor = cmds.len() - 1;
        }
        let cursor = self.palette_cursor;
        let palette_input = self.palette_input.clone();
        let scroll = self.palette_scroll.clone();
        let theme = cx.theme();
        let backdrop = theme.overlay;
        let card_bg = theme.popover;
        let border_col = theme.border;

        let count = cmds.len();
        let entity = cx.entity();
        let list = uniform_list("cmd-palette-list", count, move |range, _, cx| {
            let (cmds_snapshot, is_en) = {
                let mut matcher = Matcher::new(Config::DEFAULT);
                let ws = entity.read(cx);
                let q = ws.palette_input.read(cx).value().to_string();
                (filter_commands(&q, &mut matcher), ws.locale.is_en())
            };
            let theme = cx.theme();
            range
                .filter_map(|ix| {
                    let cmd = *cmds_snapshot.get(ix)?;
                    let is_sel = ix == cursor;
                    let click_entity = entity.clone();
                    let cmd_id = cmd.id;
                    Some(
                        div()
                            .id(("palette-item", ix))
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .h(px(36.0))
                            .px_3()
                            .rounded(px(6.0))
                            .bg(if is_sel {
                                theme.list_active
                            } else {
                                theme.transparent
                            })
                            .cursor_pointer()
                            .hover(|s| if is_sel { s } else { s.bg(theme.list_hover) })
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                click_entity.update(cx, |this, cx| {
                                    this.palette_open = false;
                                    this.focus_pane(this.active_side, window, cx);
                                    this.execute_command(cmd_id, window, cx);
                                });
                            })
                            .child(
                                h_flex()
                                    .flex_1()
                                    .items_center()
                                    .gap_2()
                                    .min_w_0()
                                    .pr_3()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.foreground)
                                            .truncate()
                                            .child(cmd.title_for(is_en)),
                                    )
                                    .child(
                                        div()
                                            .flex_none()
                                            .text_xs()
                                            .font_family(theme.mono_font_family.clone())
                                            .text_color(theme.muted_foreground)
                                            .child(format!("{} (#{})", cmd.code, cmd.id.0)),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .flex_none()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.muted_foreground)
                                            .child(cmd.category.label_for(is_en)),
                                    )
                                    .children(
                                        cmd.display_shortcut().map(|s| Kbd::label(s).outline()),
                                    ),
                            ),
                    )
                })
                .collect()
        })
        .size_full()
        .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::FitList)
        .track_scroll(&scroll);

        div()
            .id("palette-backdrop")
            .key_context("SlufyPalette")
            .absolute()
            .inset_0()
            .bg(backdrop)
            .flex()
            .justify_center()
            .pt(px(64.0))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.palette_open = false;
                    this.focus_pane(this.active_side, window, cx);
                }),
            )
            .child(
                v_flex()
                    .id("palette-card")
                    .w(px(640.0))
                    .h(px(400.0))
                    .bg(card_bg)
                    .border_1()
                    .border_color(border_col)
                    .rounded(px(12.0))
                    .overflow_hidden()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div().p_3().border_b_1().border_color(border_col).child(
                            Input::new(&palette_input)
                                .small()
                                .cleanable(true)
                                .prefix(Icon::new(LucideIcon::Search).small()),
                        ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .p_2()
                            .relative()
                            .child(list)
                            .child(Scrollbar::vertical(&scroll)),
                    ),
            )
            .into_any_element()
    }
}

impl Render for SlufyWorkspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Focus guard: never leave the window with `None` focus or focus stranded on an
        // unmounted pane when Lister fullscreen is active, while preserving focus on any
        // open PopupMenu, Transfer/Conflict modal, or text Input.
        if !self.has_blocking_modal() {
            if self.lister_fullscreen {
                if window.focused(cx).is_none()
                    || self.left.list_focus.is_focused(window)
                    || self.right.list_focus.is_focused(window)
                    || self.workspace_focus.is_focused(window)
                {
                    self.viewer_focus.focus(window, cx);
                }
            } else if window.focused(cx).is_none()
                || self.workspace_focus.is_focused(window)
                || (!self.quick_view_open && self.viewer_focus.is_focused(window))
            {
                self.active_pane().list_focus.focus(window, cx);
            }
        }

        let bg = cx.theme().background;

        let main_area: AnyElement = if self.lister_fullscreen {
            self.render_viewer_panel(true, cx)
        } else {
            let left_el = self.render_file_pane(PanelSide::Left, cx);
            let right_el = self.render_file_pane(PanelSide::Right, cx);
            let panes_area: AnyElement = if self.vertical_split {
                let mut vgroup = v_resizable("slufy-main-vsplit")
                    .child(resizable_panel().child(left_el))
                    .child(resizable_panel().child(right_el));
                if self.quick_view_open {
                    let qv_el = self.render_viewer_panel(false, cx);
                    vgroup = vgroup.child(resizable_panel().child(qv_el));
                }
                vgroup.into_any_element()
            } else {
                let mut group = h_resizable("slufy-main-split")
                    .child(resizable_panel().child(left_el))
                    .child(resizable_panel().child(right_el));
                if self.quick_view_open {
                    let qv_el = self.render_viewer_panel(false, cx);
                    group = group.child(resizable_panel().child(qv_el));
                }
                group.into_any_element()
            };

            if self.dir_tree_open
                && let Some(tree) = &self.dir_tree
            {
                let active_dir = self.active_pane().panel.tab().current_dir.clone();
                let tree_el = render_dir_tree_panel(
                    tree,
                    &active_dir,
                    &self.dir_tree_scroll,
                    self.locale,
                    cx,
                );
                h_flex()
                    .size_full()
                    .min_w_0()
                    .child(tree_el)
                    .child(div().flex_1().min_w_0().h_full().child(panes_area))
                    .into_any_element()
            } else {
                panes_area
            }
        };

        let palette_overlay = self.palette_open.then(|| self.render_command_palette(cx));
        let nav_overlay_el = self.nav_overlay.as_ref().map(|overlay| {
            let hist = self.active_history_entries();
            render_nav_overlay(overlay, &self.config.hotlist, &hist, self.locale, cx)
        });
        let confirm_overlay = self
            .transfer_confirm
            .as_ref()
            .map(|dialog| render_confirm_dialog(dialog, self.locale, cx));
        let pack_overlay = self
            .pack_dialog
            .as_ref()
            .map(|dialog| render_pack_dialog(dialog, self.locale, cx));
        let integrity_overlay = self
            .integrity_modal
            .as_ref()
            .map(|state| render_integrity_modal(state, self.locale, cx));
        let search_overlay = self
            .search_modal
            .as_ref()
            .map(|state| render_search_modal(state, self.locale, cx));
        let mrt_overlay = self
            .mrt_modal
            .as_ref()
            .map(|state| render_mrt_modal(state, self.last_mrt_undo.is_some(), self.locale, cx));
        let diff_overlay = self
            .diff_modal
            .as_ref()
            .map(|state| render_diff_modal(state, self.locale, cx));
        let sync_overlay = self
            .sync_modal
            .as_ref()
            .map(|state| render_sync_modal(state, self.locale, cx));
        let checksum_overlay = self
            .checksum_modal
            .as_ref()
            .map(|state| render_checksum_dups_modal(state, self.locale, cx));
        let attrs_overlay = self
            .attrs_modal
            .as_ref()
            .map(|state| render_attrs_comment_modal(state, self.locale, cx));
        let settings_overlay = self.settings_modal.as_ref().map(|state| {
            render_settings_modal(
                state,
                &self.config,
                &self.config_path,
                self.locale,
                self.dir_tree_open,
                self.thumbnail_mode,
                cx,
            )
        });
        let ftp_overlay = self
            .ftp_modal
            .as_ref()
            .map(|state| render_ftp_modal(state, &self.credential_vault, self.locale, cx));
        let queue_overlay = self
            .queue_modal
            .as_ref()
            .map(|state| render_queue_modal(state, &self.transfer_queue, self.locale, cx));
        let plugin_overlay = self.plugin_modal.as_ref().map(|state| {
            render_plugin_modal(
                state,
                &self.plugin_host,
                &self.view_mode_rules,
                &self.custom_column_sets,
                self.locale,
                cx,
            )
        });
        let help_overlay = self
            .help_modal
            .as_ref()
            .map(|state| render_help_modal(state, self.locale, &self.config_path, cx));
        let utilities_overlay = self
            .utilities_modal
            .as_ref()
            .map(|state| render_utilities_modal(state, self.locale, cx));
        let conflict_overlay = self
            .active_transfer
            .as_ref()
            .and_then(|t| t.conflict.as_ref())
            .map(|conflict| render_conflict_dialog(conflict, self.locale, cx));
        let progress_overlay = self
            .active_transfer
            .as_ref()
            .filter(|t| t.conflict.is_none())
            .map(|transfer| render_progress_overlay(transfer, self.locale, cx));
        let active_dir_for_cmd = self.active_pane().panel.tab().current_dir.clone();
        let cmd_i18n = strings_for(self.locale);
        let command_bar = self.config.show_command_bar.then(|| {
            render_command_bar(
                &active_dir_for_cmd,
                &self.cmdline_input,
                cmd_i18n.cmdline_insert,
                cmd_i18n.cmdline_run,
                cx,
            )
        });

        v_flex()
            .id("slufy-workspace-root")
            .key_context("SlufyWorkspace")
            .track_focus(&self.workspace_focus)
            .size_full()
            .bg(bg)
            .relative()
            .on_action(cx.listener(|_, _: &MinimizeWindow, window, _| {
                window.minimize_window();
            }))
            .on_action(cx.listener(|this, _: &ToggleCommandPalette, window, cx| {
                this.toggle_palette(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleQuickView, window, cx| {
                this.execute_command(CommandId::SRC_QUICK_VIEW, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenLister, window, cx| {
                this.execute_command(CommandId::LIST_VIEWER, window, cx);
            }))
            .on_action(cx.listener(|this, _: &EditFile, window, cx| {
                this.execute_command(CommandId::EDIT_FILE, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenNewFile, window, cx| {
                this.execute_command(CommandId::EDIT_NEW_FILE, window, cx);
            }))
            .on_action(cx.listener(|this, _: &CopyFiles, window, cx| {
                this.execute_command(CommandId::COPY_FILES, window, cx);
            }))
            .on_action(cx.listener(|this, _: &MoveFiles, window, cx| {
                this.execute_command(CommandId::MOVE_FILES, window, cx);
            }))
            .on_action(cx.listener(|this, _: &DeleteFiles, window, cx| {
                this.execute_command(CommandId::DELETE_FILES, window, cx);
            }))
            .on_action(cx.listener(|this, _: &DeleteFilesPermanent, window, cx| {
                this.execute_command(CommandId::DELETE_PERMANENT, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PackFiles, window, cx| {
                this.execute_command(CommandId::PACK_FILES, window, cx);
            }))
            .on_action(cx.listener(|this, _: &UnpackFiles, window, cx| {
                this.execute_command(CommandId::UNPACK_FILES, window, cx);
            }))
            .on_action(cx.listener(|this, _: &TestArchive, window, cx| {
                this.execute_command(CommandId::TEST_ARCHIVE, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenSearch, window, cx| {
                this.execute_command(CommandId::SEARCH_FOR, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleBranchView, window, cx| {
                this.execute_command(CommandId::DIR_BRANCH, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenMultiRename, window, cx| {
                this.execute_command(CommandId::MULTI_RENAME_FILES, window, cx);
            }))
            .on_action(cx.listener(|this, _: &CompareFiles, window, cx| {
                this.execute_command(CommandId::COMPARE_FILES_BY_CONTENT, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenSyncDirs, window, cx| {
                this.execute_command(CommandId::FILE_SYNC, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenChecksums, window, cx| {
                this.execute_command(CommandId::CRC_CREATE, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenDuplicates, window, cx| {
                this.execute_command(CommandId::FIND_DUPLICATES, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenAttrsComment, window, cx| {
                this.execute_command(CommandId::SET_ATTRIB, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleDirTree, window, cx| {
                this.execute_command(CommandId::SEPARATE_TREE, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleThumbnailMode, window, cx| {
                this.execute_command(CommandId::SRC_THUMBS, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| {
                this.execute_command(CommandId::CONFIG_SETTINGS, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ExportFileList, window, cx| {
                this.execute_command(CommandId::EXPORT_FILE_LIST, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenFtpManager, window, cx| {
                this.execute_command(CommandId::FTP_CONNECT, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenTransferQueue, window, cx| {
                this.execute_command(CommandId::TRANSFER_QUEUE, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenPluginManager, window, cx| {
                this.execute_command(CommandId::PLUGIN_MANAGER, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenHelpModal, window, cx| {
                this.execute_command(CommandId::HELP_INDEX, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenUtilitiesModal, window, cx| {
                this.execute_command(CommandId::SPLIT_FILE, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SwitchLanguage, window, cx| {
                this.execute_command(CommandId::SWITCH_LANGUAGE, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ClipboardCopyFiles, window, cx| {
                this.execute_command(CommandId::COPY_TO_CLIPBOARD, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ClipboardCutFiles, window, cx| {
                this.execute_command(CommandId::CUT_TO_CLIPBOARD, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ClipboardPasteFiles, window, cx| {
                this.execute_command(CommandId::PASTE_FROM_CLIPBOARD, window, cx);
            }))
            .on_action(cx.listener(|this, _: &CountAllDirSizes, window, cx| {
                this.execute_command(CommandId::COUNT_DIR_CONTENT, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenHotlist, window, cx| {
                this.execute_command(CommandId::DIRECTORY_HOTLIST, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenHistory, window, cx| {
                this.execute_command(CommandId::DIRECTORY_HISTORY, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleVerticalSplit, window, cx| {
                this.execute_command(CommandId::VERTICAL_PANELS, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleTabLock, window, cx| {
                this.execute_command(CommandId::TOGGLE_TAB_LOCK, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenTabBackground, window, cx| {
                this.execute_command(CommandId::OPEN_TAB_BACKGROUND, window, cx);
            }))
            .on_action(cx.listener(|this, _: &CloseDuplicateTabs, window, cx| {
                this.execute_command(CommandId::CLOSE_DUPLICATE_TABS, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusCmdLine, window, cx| {
                this.execute_command(CommandId::FOCUS_CMDLINE, window, cx);
            }))
            .on_action(cx.listener(|this, _: &InsertFilenameCmdLine, window, cx| {
                this.execute_command(CommandId::INSERT_FILENAME_CMDLINE, window, cx);
            }))
            .on_action(cx.listener(|this, _: &InsertFullPathCmdLine, window, cx| {
                this.execute_command(CommandId::INSERT_FULLPATH_CMDLINE, window, cx);
            }))
            .on_action(cx.listener(|this, _: &NavOverlayUp, _, cx| {
                this.move_nav_overlay_cursor(-1, cx);
            }))
            .on_action(cx.listener(|this, _: &NavOverlayDown, _, cx| {
                this.move_nav_overlay_cursor(1, cx);
            }))
            .on_action(cx.listener(|this, _: &NavOverlayConfirm, window, cx| {
                if let Some(ix) = this.nav_overlay.as_ref().map(|o| o.cursor) {
                    this.activate_nav_overlay_index(ix, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &DialogConfirm, window, cx| {
                if this.transfer_confirm.is_some() {
                    this.confirm_active_transfer_dialog(window, cx);
                } else if this.pack_dialog.is_some() {
                    this.confirm_pack_dialog(window, cx);
                } else if this.integrity_modal.is_some() {
                    this.close_integrity_modal(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SwapPanels, window, cx| {
                this.execute_command(CommandId::EXCHANGE_PANELS, window, cx);
            }))
            .on_action(cx.listener(|this, _: &MatchTargetToSource, window, cx| {
                this.execute_command(CommandId::MATCH_SRC, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SwitchActivePane, window, cx| {
                this.focus_pane(this.active_side.opposite(), window, cx);
            }))
            .on_action(cx.listener(|this, _: &ReloadSource, window, cx| {
                this.execute_command(CommandId::REREAD_SOURCE, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusPathBar, window, cx| {
                this.execute_command(CommandId::EDIT_PATH, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusQuickFilter, window, cx| {
                this.execute_command(CommandId::QUICK_FILTER, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusActiveFileList, window, cx| {
                this.focus_pane(this.active_side, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleHidden, window, cx| {
                this.execute_command(CommandId::SWITCH_HID_SYS, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleCommandBar, _, cx| {
                this.toggle_command_bar(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleTheme, window, cx| {
                this.execute_command(CommandId::SWITCH_DARK_MODE, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleBench100k, window, cx| {
                this.execute_command(CommandId::TOGGLE_BENCH_100K, window, cx);
            }))
            .on_action(cx.listener(|this, _: &CopyFullPaths, window, cx| {
                this.execute_command(CommandId::COPY_FULL_NAMES_TO_CLIP, window, cx);
            }))
            .on_action(cx.listener(|this, _: &CopyNamesOnly, window, cx| {
                this.execute_command(CommandId::COPY_NAMES_TO_CLIP, window, cx);
            }))
            .on_action(cx.listener(|this, _: &RevealInExplorer, window, cx| {
                this.execute_command(CommandId::REVEAL_IN_SHELL, window, cx);
            }))
            .on_action(
                cx.listener(|this, _: &RevealCurrentDirInExplorer, window, cx| {
                    let dir = this.active_pane().panel.tab().current_dir.clone();
                    match reveal_in_file_manager(&dir) {
                        Ok(()) => {
                            #[cfg(target_os = "macos")]
                            let prefix = tr(this.locale, "已在 Finder 中打开", "Opened in Finder");
                            #[cfg(not(target_os = "macos"))]
                            let prefix = tr(
                                this.locale,
                                "已在资源管理器中打开",
                                "Opened in File Manager",
                            );
                            this.status_notice = Some(format!("{prefix}: {}", dir.display()));
                        }
                        Err(err) => {
                            this.status_notice = Some(err.to_string());
                        }
                    }
                    this.restore_list_focus_if_idle(window, cx);
                    cx.notify();
                }),
            )
            .on_action(cx.listener(|this, _: &OpenTerminalHere, window, cx| {
                this.execute_command(CommandId::EXECUTE_DOS, window, cx);
            }))
            .on_action(cx.listener(|this, _: &NewTab, window, cx| {
                this.execute_command(CommandId::OPEN_NEW_TAB, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenDirInNewTab, window, cx| {
                this.execute_command(CommandId::OPEN_DIR_IN_NEW_TAB, window, cx);
            }))
            .on_action(cx.listener(|this, _: &CloseTab, window, cx| {
                this.execute_command(CommandId::CLOSE_CURRENT_TAB, window, cx);
            }))
            .on_action(cx.listener(|this, _: &NextTab, window, cx| {
                this.execute_command(CommandId::SWITCH_NEXT_TAB, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PrevTab, window, cx| {
                this.execute_command(CommandId::SWITCH_PREV_TAB, window, cx);
            }))
            .on_action(cx.listener(|this, _: &HistoryBack, window, cx| {
                this.execute_command(CommandId::GO_TO_PREV_DIR, window, cx);
            }))
            .on_action(cx.listener(|this, _: &HistoryForward, window, cx| {
                this.execute_command(CommandId::GO_TO_NEXT_DIR, window, cx);
            }))
            .on_action(cx.listener(|this, _: &GoParent, window, cx| {
                this.execute_command(CommandId::GO_TO_PARENT, window, cx);
            }))
            .on_action(cx.listener(|this, _: &GoRoot, window, cx| {
                this.execute_command(CommandId::GO_TO_ROOT, window, cx);
            }))
            .on_action(cx.listener(|this, _: &CursorUp, _, cx| {
                this.move_active_cursor(-1, cx);
            }))
            .on_action(cx.listener(|this, _: &CursorDown, _, cx| {
                this.move_active_cursor(1, cx);
            }))
            .on_action(cx.listener(|this, _: &CursorPageUp, _, cx| {
                this.move_active_cursor(-20, cx);
            }))
            .on_action(cx.listener(|this, _: &CursorPageDown, _, cx| {
                this.move_active_cursor(20, cx);
            }))
            .on_action(cx.listener(|this, _: &CursorHome, _, cx| {
                let len = this.active_pane().panel.tab().visible_indices.len() as isize;
                this.move_active_cursor(-len, cx);
            }))
            .on_action(cx.listener(|this, _: &CursorEnd, _, cx| {
                let len = this.active_pane().panel.tab().visible_indices.len() as isize;
                this.move_active_cursor(len, cx);
            }))
            .on_action(cx.listener(|this, _: &ActivateEntry, window, cx| {
                this.activate_focused_entry(window, cx);
            }))
            .on_action(cx.listener(|this, _: &MarkAndAdvance, window, cx| {
                this.mark_active_and_move(1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &MarkAndMoveUp, window, cx| {
                this.mark_active_and_move(-1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &MarkAndMoveDown, window, cx| {
                this.mark_active_and_move(1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectAllVisible, window, cx| {
                this.execute_command(CommandId::SELECT_ALL, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ClearAllMarks, window, cx| {
                this.execute_command(CommandId::CLEAR_ALL, window, cx);
            }))
            .on_action(cx.listener(|this, _: &InvertMarks, window, cx| {
                this.execute_command(CommandId::EXCHANGE_SELECTION, window, cx);
            }))
            .on_action(cx.listener(|this, _: &MarkSameExtension, window, cx| {
                this.execute_command(CommandId::SELECT_CURRENT_EXT, window, cx);
            }))
            .on_action(cx.listener(|this, _: &StartInlineRename, window, cx| {
                this.begin_inline_rename(window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenNewFolder, window, cx| {
                this.begin_new_entry(NewEntryKind::Directory, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ViewerScrollUp, _, cx| {
                this.scroll_viewer_by(-1, cx);
            }))
            .on_action(cx.listener(|this, _: &ViewerScrollDown, _, cx| {
                this.scroll_viewer_by(1, cx);
            }))
            .on_action(cx.listener(|this, _: &ViewerPageUp, _, cx| {
                this.scroll_viewer_by(-24, cx);
            }))
            .on_action(cx.listener(|this, _: &ViewerPageDown, _, cx| {
                this.scroll_viewer_by(24, cx);
            }))
            .on_action(cx.listener(|this, _: &ViewerHome, _, cx| {
                let total = this.viewer.as_ref().map_or(0, |v| v.row_count()) as isize;
                this.scroll_viewer_by(-total, cx);
            }))
            .on_action(cx.listener(|this, _: &ViewerEnd, _, cx| {
                let total = this.viewer.as_ref().map_or(0, |v| v.row_count()) as isize;
                this.scroll_viewer_by(total, cx);
            }))
            .on_action(cx.listener(|this, _: &ViewerModeText, _, cx| {
                if let Some(v) = &mut this.viewer {
                    v.mode = ViewerMode::Text;
                    this.viewer_top_row = 0;
                    this.viewer_scroll.scroll_to_item(0, ScrollStrategy::Top);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &ViewerModeHex, _, cx| {
                if let Some(v) = &mut this.viewer {
                    v.mode = ViewerMode::Hex;
                    this.viewer_top_row = 0;
                    this.viewer_scroll.scroll_to_item(0, ScrollStrategy::Top);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &SortByName, window, cx| {
                this.execute_command(CommandId::SRC_BY_NAME, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SortByExt, window, cx| {
                this.execute_command(CommandId::SRC_BY_EXT, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SortByModified, window, cx| {
                this.execute_command(CommandId::SRC_BY_DATETIME, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SortBySize, window, cx| {
                this.execute_command(CommandId::SRC_BY_SIZE, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PaletteUp, _, cx| {
                if this.palette_cursor > 0 {
                    this.palette_cursor -= 1;
                    this.palette_scroll
                        .scroll_to_item(this.palette_cursor, ScrollStrategy::Nearest);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &PaletteDown, _, cx| {
                let count = this.filtered_palette_commands(cx).len();
                if this.palette_cursor + 1 < count {
                    this.palette_cursor += 1;
                    this.palette_scroll
                        .scroll_to_item(this.palette_cursor, ScrollStrategy::Nearest);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &PaletteConfirm, window, cx| {
                this.confirm_palette_selection(window, cx);
            }))
            .on_action(cx.listener(|this, _: &CancelOrClose, window, cx| {
                let side = this.active_side;
                if this
                    .active_transfer
                    .as_ref()
                    .is_some_and(|t| t.conflict.is_some())
                {
                    this.answer_active_conflict(ConflictChoice::Abort, window, cx);
                    return;
                }
                if this.transfer_confirm.is_some() {
                    this.cancel_confirm_dialog(window, cx);
                    return;
                }
                if this.pack_dialog.is_some() {
                    this.close_pack_dialog(window, cx);
                    return;
                }
                if this.integrity_modal.is_some() {
                    this.close_integrity_modal(window, cx);
                    return;
                }
                if this.search_modal.is_some() {
                    this.close_search_modal(window, cx);
                    return;
                }
                if this.mrt_modal.is_some() {
                    this.close_mrt_modal(window, cx);
                    return;
                }
                if this.diff_modal.is_some() {
                    this.close_diff_modal(window, cx);
                    return;
                }
                if this.sync_modal.is_some() {
                    this.close_sync_modal(window, cx);
                    return;
                }
                if this.checksum_modal.is_some() {
                    this.close_checksum_modal(window, cx);
                    return;
                }
                if this.attrs_modal.is_some() {
                    this.close_attrs_modal(window, cx);
                    return;
                }
                if this.settings_modal.is_some() {
                    this.close_settings_modal(window, cx);
                    return;
                }
                if this.ftp_modal.is_some() {
                    this.close_ftp_modal(window, cx);
                    return;
                }
                if this.queue_modal.is_some() {
                    this.close_queue_modal(window, cx);
                    return;
                }
                if this.plugin_modal.is_some() {
                    this.close_plugin_modal(window, cx);
                    return;
                }
                if this.help_modal.is_some() {
                    this.close_help_modal(window, cx);
                    return;
                }
                if this.utilities_modal.is_some() {
                    this.close_utilities_modal(window, cx);
                    return;
                }
                if this.active_transfer.is_some() {
                    this.cancel_active_transfer(cx);
                    return;
                }
                if this.palette_open {
                    this.palette_open = false;
                } else if this.nav_overlay.is_some() {
                    this.nav_overlay = None;
                } else if this.left.path_editing || this.right.path_editing {
                    this.left.path_editing = false;
                    this.right.path_editing = false;
                    this.sync_pane_inputs(side, window, cx);
                } else if this.lister_fullscreen {
                    this.lister_fullscreen = false;
                } else if this.inline_rename.is_some() {
                    this.inline_rename = None;
                } else if this.new_entry.is_some() {
                    this.new_entry = None;
                } else if !this.active_pane().panel.tab().filter_query.is_empty() {
                    this.active_pane_mut()
                        .panel
                        .with_active_tab(|tab, m, s| tab.set_filter(String::new(), m, s));
                    this.sync_pane_inputs(side, window, cx);
                } else {
                    // Sync path input back to canonical current_dir if user pressed Esc while editing path bar.
                    this.sync_pane_inputs(side, window, cx);
                }
                this.focus_pane(side, window, cx);
            }))
            .child(self.render_title_bar(cx))
            .child(render_menu_toolbar(self, cx))
            .child(self.render_volume_bar(cx))
            .child(div().flex_1().min_h_0().w_full().child(main_area))
            .children(command_bar)
            .child(self.render_bottom_bar(cx))
            .children(progress_overlay)
            .children(nav_overlay_el)
            .children(palette_overlay)
            .children(confirm_overlay)
            .children(pack_overlay)
            .children(integrity_overlay)
            .children(search_overlay)
            .children(mrt_overlay)
            .children(diff_overlay)
            .children(sync_overlay)
            .children(checksum_overlay)
            .children(attrs_overlay)
            .children(settings_overlay)
            .children(ftp_overlay)
            .children(queue_overlay)
            .children(plugin_overlay)
            .children(help_overlay)
            .children(utilities_overlay)
            .children(conflict_overlay)
    }
}

fn build_encode_preview(path: Option<&std::path::Path>, uue: bool, locale: Locale) -> String {
    let Some(p) = path else {
        return tr(
            locale,
            "（尚未选择可编码文件）",
            "(No encodable file selected)",
        )
        .to_string();
    };
    let Ok(raw) = std::fs::read(p) else {
        return tr(
            locale,
            "（无法读取文件预览）",
            "(Unable to read file preview)",
        )
        .to_string();
    };
    let slice = &raw[..raw.len().min(180)];
    let fname = p
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file.bin".to_string());
    let text = if uue {
        encode_uue(&fname, slice)
    } else {
        encode_mime_base64(&fname, slice)
    };
    text.lines().take(6).collect::<Vec<_>>().join("\n")
}

fn compute_checksum_entries(paths: &[PathBuf], algo: ChecksumAlgorithm) -> Vec<ChecksumEntry> {
    paths
        .iter()
        .filter_map(|p| {
            let meta = std::fs::metadata(p).ok()?;
            let digest = compute_file_checksum(p, algo).ok()?;
            let file_name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.display().to_string());
            Some(ChecksumEntry {
                file_name,
                path: p.clone(),
                size: meta.len(),
                digest,
            })
        })
        .collect()
}
