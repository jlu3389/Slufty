use std::collections::BTreeMap;

use gpui_kit::{App, KeyBinding, Keystroke, component::menu::ShowContextMenu};
use slufy_core::{
    CommandId, ShortcutPlatform, commands::builtin_commands, normalize_gpui_keystroke_for_bind,
};
#[cfg(target_os = "macos")]
use slufy_i18n::{Locale, tr};

gpui_kit::actions!(
    slufy,
    [
        QuitApp,
        HideApp,
        HideOtherApps,
        ShowAllApps,
        MinimizeWindow,
        ToggleCommandPalette,
        ToggleQuickView,
        OpenLister,
        EditFile,
        OpenNewFile,
        CopyFiles,
        MoveFiles,
        DeleteFiles,
        DeleteFilesPermanent,
        PackFiles,
        UnpackFiles,
        TestArchive,
        OpenSearch,
        ToggleBranchView,
        OpenMultiRename,
        CompareFiles,
        OpenSyncDirs,
        OpenChecksums,
        OpenDuplicates,
        OpenAttrsComment,
        ToggleUnifiedSidebar,
        ToggleFnKeyBar,
        CycleRowDensity,
        ToggleDirTree,
        ToggleThumbnailMode,
        OpenSettings,
        ExportFileList,
        OpenFtpManager,
        OpenTransferQueue,
        OpenPluginManager,
        OpenHelpModal,
        OpenUtilitiesModal,
        SwitchLanguage,
        ClipboardCopyFiles,
        ClipboardCutFiles,
        ClipboardPasteFiles,
        CountAllDirSizes,
        OpenHotlist,
        OpenHistory,
        ToggleVerticalSplit,
        ToggleTabLock,
        OpenTabBackground,
        CloseDuplicateTabs,
        FocusCmdLine,
        InsertFilenameCmdLine,
        InsertFullPathCmdLine,
        NavOverlayUp,
        NavOverlayDown,
        NavOverlayConfirm,
        DialogConfirm,
        SwapPanels,
        MatchTargetToSource,
        SwitchActivePane,
        ReloadSource,
        FocusPathBar,
        FocusQuickFilter,
        FocusActiveFileList,
        ToggleHidden,
        ToggleCommandBar,
        ToggleTheme,
        ToggleBench100k,
        NewTab,
        OpenDirInNewTab,
        CloseTab,
        NextTab,
        PrevTab,
        HistoryBack,
        HistoryForward,
        GoParent,
        GoRoot,
        CursorUp,
        CursorDown,
        CursorPageUp,
        CursorPageDown,
        CursorHome,
        CursorEnd,
        ActivateEntry,
        MarkAndAdvance,
        MarkAndMoveUp,
        MarkAndMoveDown,
        SelectAllVisible,
        ClearAllMarks,
        InvertMarks,
        MarkSameExtension,
        StartInlineRename,
        OpenNewFolder,
        CopyFullPaths,
        CopyNamesOnly,
        RevealInExplorer,
        RevealCurrentDirInExplorer,
        OpenTerminalHere,
        SortByName,
        SortByExt,
        SortByModified,
        SortBySize,
        ViewerScrollUp,
        ViewerScrollDown,
        ViewerPageUp,
        ViewerPageDown,
        ViewerHome,
        ViewerEnd,
        ViewerModeText,
        ViewerModeHex,
        PaletteUp,
        PaletteDown,
        PaletteConfirm,
        CancelOrClose,
    ]
);

const FN_KEY_CTX: &str = "SlufyWorkspace && !PopupMenu && !SlufyPalette && !SlufyModalInput && !SlufyLister && !SlufyDialog && !SlufyNavOverlay";
const FILE_LIST_CTX: &str = "SlufyFileList && !SlufyModalInput && !Input";

/// Base fallback bindings registered BEFORE `gpui_kit::init(cx)` so they match even when
/// `window.focused(cx)` is `None` (`context_stack == []`), while yielding to component
/// layers (`PopupMenu`, `Dialog`) registered during `gpui_kit::init(cx)`.
pub fn pre_init_key_bindings() -> Vec<KeyBinding> {
    vec![KeyBinding::new("escape", CancelOrClose, None)]
}

/// Returns the complete keybinding table for the current host OS.
pub fn all_key_bindings() -> Vec<KeyBinding> {
    all_key_bindings_for(ShortcutPlatform::current())
}

/// Returns the complete keybinding table for the specified OS profile.
///
/// Note on binding precedence in GPUI: when an action has multiple bindings in the same
/// context, GPUI displays the **last** registered binding in menus (`Kbd::binding_for_action`),
/// so secondary/orthodox aliases are registered before primary platform shortcuts.
pub fn all_key_bindings_for(platform: ShortcutPlatform) -> Vec<KeyBinding> {
    let mut bindings = match platform {
        ShortcutPlatform::MacOs => macos_key_bindings(),
        ShortcutPlatform::WindowsLinux => windows_linux_key_bindings(),
    };
    bindings.extend(shared_overlay_key_bindings(platform));
    bindings
}

/// macOS-idiomatic keymap conforming to Apple HIG, Finder conventions, and dual-pane ergonomics:
/// - Reserves `⌘Q` (Quit), `⌘H` (Hide), `⌥⌘H` (Hide Others), `⌘M` (Minimize), `⌘,` (Settings),
///   `⌘?` (Help), and avoids macOS system-reserved chords (`⌃↑/↓/←/→` Mission Control,
///   `⌘\`` window cycling, `⇧⌘Q` Log Out, `⌥⌘D` Dock, `⌃F2–F8` keyboard navigation).
/// - Uses `⌘` as primary modifier (`⌘C/X/V/A`, `⌘T/W`, `⌘L`, `⌘F`, `⌘R`, `⌘Y` Quick Look,
///   `⌥⌘Y` Fullscreen Lister, `⌘E` Edit, `⌃⌘C` Copy to Target, `⌃⌘M` Move to Target,
///   `⌘⌫` Trash, `⌥⌘⌫` Delete Immediately, `⇧⌘.` Hidden Files, `⌘I` Attributes/Info,
///   `⌘[/]` Back/Forward, `⌘↑/↓` Parent/Open, `⇧⌘N` New Folder, `⌘N` New File,
///   `⌥⌘C` Copy Pathname, `⌃⌘1–4` Sort, `⌥⌘S` Sidebar Tree, `⌃\`` CmdLine).
/// - Strictly separated from Windows/Linux keybindings: no Windows `F1–F10` function keys,
///   `Insert`, or `Ctrl+`/`Alt+` Windows-only chords are bound on macOS.
fn macos_key_bindings() -> Vec<KeyBinding> {
    vec![
        // Tier 0: Native macOS application & window lifecycle shortcuts.
        KeyBinding::new("cmd-q", QuitApp, None),
        KeyBinding::new("cmd-h", HideApp, None),
        KeyBinding::new("alt-cmd-h", HideOtherApps, None),
        KeyBinding::new("cmd-m", MinimizeWindow, None),
        // Tier 1: Global window-wide shortcuts (`None` context).
        KeyBinding::new("cmd-k", ToggleCommandPalette, None),
        KeyBinding::new("cmd-y", ToggleQuickView, None),
        KeyBinding::new("cmd-u", SwapPanels, None),
        KeyBinding::new("alt-cmd-=", MatchTargetToSource, None),
        KeyBinding::new("cmd-r", ReloadSource, None),
        KeyBinding::new("cmd-shift-g", FocusPathBar, None),
        KeyBinding::new("cmd-l", FocusPathBar, None),
        KeyBinding::new("cmd-f", FocusQuickFilter, None),
        // On macOS US keyboards, GPUI delivers `Cmd+Shift+.` as `cmd->` (shift folded into `>`),
        // while `cmd-shift-.` is registered last so menus display the standard Apple `⇧⌘.` glyph.
        KeyBinding::new("cmd->", ToggleHidden, None),
        KeyBinding::new("cmd-shift-.", ToggleHidden, None),
        KeyBinding::new("cmd-shift-d", ToggleTheme, None),
        KeyBinding::new("cmd-shift-b", ToggleBench100k, None),
        KeyBinding::new("cmd-shift-c", CopyFullPaths, None),
        KeyBinding::new("alt-cmd-c", CopyFullPaths, None),
        KeyBinding::new("cmd-shift-t", OpenTerminalHere, None),
        KeyBinding::new("cmd-t", NewTab, None),
        KeyBinding::new("cmd-w", CloseTab, None),
        KeyBinding::new("cmd-}", NextTab, None),
        KeyBinding::new("cmd-shift-]", NextTab, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("cmd-{", PrevTab, None),
        KeyBinding::new("cmd-shift-[", PrevTab, None),
        KeyBinding::new("ctrl-shift-tab", PrevTab, None),
        KeyBinding::new("cmd-[", HistoryBack, None),
        KeyBinding::new("cmd-]", HistoryForward, None),
        KeyBinding::new("cmd-shift-up", GoRoot, Some(FILE_LIST_CTX)),
        KeyBinding::new("cmd-\\", GoRoot, None),
        KeyBinding::new("cmd-d", OpenHotlist, None),
        KeyBinding::new("cmd-shift-h", OpenHistory, None),
        KeyBinding::new("cmd-shift-v", ToggleVerticalSplit, None),
        KeyBinding::new("alt-cmd-t", OpenTabBackground, None),
        // Keep `⌃\`` (VS Code macOS standard) so `⌘\`` stays free for macOS window cycling.
        KeyBinding::new("ctrl-`", FocusCmdLine, None),
        KeyBinding::new("alt-shift-enter", CountAllDirSizes, Some(FN_KEY_CTX)),
        KeyBinding::new("escape", CancelOrClose, Some("!PopupMenu")),
        // Workspace file-operation shortcuts (pure macOS native chords; no Windows F1–F10 keys).
        KeyBinding::new("shift-enter", StartInlineRename, Some(FILE_LIST_CTX)),
        KeyBinding::new("alt-cmd-y", OpenLister, Some(FN_KEY_CTX)),
        KeyBinding::new("cmd-e", EditFile, Some(FN_KEY_CTX)),
        KeyBinding::new("cmd-n", OpenNewFile, Some(FN_KEY_CTX)),
        KeyBinding::new("ctrl-cmd-c", CopyFiles, Some(FN_KEY_CTX)),
        KeyBinding::new("ctrl-cmd-m", MoveFiles, Some(FN_KEY_CTX)),
        KeyBinding::new("cmd-shift-n", OpenNewFolder, Some(FN_KEY_CTX)),
        KeyBinding::new("cmd-backspace", DeleteFiles, Some(FILE_LIST_CTX)),
        KeyBinding::new(
            "alt-cmd-backspace",
            DeleteFilesPermanent,
            Some(FILE_LIST_CTX),
        ),
        KeyBinding::new("alt-cmd-p", PackFiles, Some(FN_KEY_CTX)),
        KeyBinding::new("cmd-shift-f", OpenSearch, None),
        KeyBinding::new("alt-cmd-u", UnpackFiles, Some(FN_KEY_CTX)),
        KeyBinding::new("alt-shift-cmd-u", TestArchive, Some(FN_KEY_CTX)),
        KeyBinding::new("cmd-b", ToggleBranchView, None),
        KeyBinding::new("cmd-shift-r", OpenMultiRename, None),
        KeyBinding::new("alt-shift-cmd-c", CompareFiles, None),
        KeyBinding::new("alt-shift-cmd-s", OpenSyncDirs, None),
        KeyBinding::new("alt-shift-cmd-h", OpenChecksums, None),
        KeyBinding::new("cmd-i", OpenAttrsComment, Some(FN_KEY_CTX)),
        KeyBinding::new("alt-cmd-s", ToggleDirTree, None),
        KeyBinding::new("alt-cmd-g", ToggleThumbnailMode, None),
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-shift-k", OpenFtpManager, None),
        KeyBinding::new("cmd-shift-j", OpenTransferQueue, None),
        KeyBinding::new("cmd-shift-p", OpenPluginManager, None),
        KeyBinding::new("cmd-shift-/", OpenHelpModal, None),
        KeyBinding::new("cmd-?", OpenHelpModal, None),
        KeyBinding::new("cmd-shift-u", OpenUtilitiesModal, None),
        // Tier 2: File-list scoped shortcuts (isolated from text Input / IME composition).
        KeyBinding::new("tab", SwitchActivePane, Some(FILE_LIST_CTX)),
        KeyBinding::new("shift-tab", SwitchActivePane, Some(FILE_LIST_CTX)),
        KeyBinding::new("up", CursorUp, Some(FILE_LIST_CTX)),
        KeyBinding::new("down", CursorDown, Some(FILE_LIST_CTX)),
        KeyBinding::new("pageup", CursorPageUp, Some(FILE_LIST_CTX)),
        KeyBinding::new("pagedown", CursorPageDown, Some(FILE_LIST_CTX)),
        KeyBinding::new("alt-up", CursorHome, Some(FILE_LIST_CTX)),
        KeyBinding::new("home", CursorHome, Some(FILE_LIST_CTX)),
        KeyBinding::new("alt-down", CursorEnd, Some(FILE_LIST_CTX)),
        KeyBinding::new("end", CursorEnd, Some(FILE_LIST_CTX)),
        KeyBinding::new("shift-up", MarkAndMoveUp, Some(FILE_LIST_CTX)),
        KeyBinding::new("shift-down", MarkAndMoveDown, Some(FILE_LIST_CTX)),
        KeyBinding::new("cmd-o", ActivateEntry, Some(FILE_LIST_CTX)),
        KeyBinding::new("cmd-down", ActivateEntry, Some(FILE_LIST_CTX)),
        KeyBinding::new("enter", ActivateEntry, Some(FILE_LIST_CTX)),
        KeyBinding::new("cmd-enter", InsertFilenameCmdLine, Some(FILE_LIST_CTX)),
        KeyBinding::new(
            "cmd-shift-enter",
            InsertFullPathCmdLine,
            Some(FILE_LIST_CTX),
        ),
        KeyBinding::new("cmd-shift-o", OpenDirInNewTab, Some(FILE_LIST_CTX)),
        KeyBinding::new("alt-cmd-down", OpenDirInNewTab, Some(FILE_LIST_CTX)),
        KeyBinding::new("backspace", GoParent, Some(FILE_LIST_CTX)),
        KeyBinding::new("cmd-up", GoParent, Some(FILE_LIST_CTX)),
        KeyBinding::new("space", MarkAndAdvance, Some(FILE_LIST_CTX)),
        KeyBinding::new("cmd-a", SelectAllVisible, Some(FILE_LIST_CTX)),
        KeyBinding::new("cmd-c", ClipboardCopyFiles, Some(FILE_LIST_CTX)),
        KeyBinding::new("cmd-x", ClipboardCutFiles, Some(FILE_LIST_CTX)),
        KeyBinding::new("cmd-v", ClipboardPasteFiles, Some(FILE_LIST_CTX)),
        KeyBinding::new("*", InvertMarks, Some(FILE_LIST_CTX)),
        KeyBinding::new("alt-cmd-+", MarkSameExtension, Some(FILE_LIST_CTX)),
        KeyBinding::new("alt-+", MarkSameExtension, Some(FILE_LIST_CTX)),
        KeyBinding::new("/", FocusQuickFilter, Some(FILE_LIST_CTX)),
        // macOS Sequoia standard context menu shortcut (`⌃⏎`).
        KeyBinding::new("ctrl-enter", ShowContextMenu, Some(FILE_LIST_CTX)),
        // macOS Finder standard Sort By shortcuts (`⌃⌘1`–`⌃⌘4`), avoiding macOS `⌃F3–F6`.
        KeyBinding::new("ctrl-cmd-1", SortByName, Some(FILE_LIST_CTX)),
        KeyBinding::new("ctrl-cmd-2", SortByExt, Some(FILE_LIST_CTX)),
        KeyBinding::new("ctrl-cmd-3", SortByModified, Some(FILE_LIST_CTX)),
        KeyBinding::new("ctrl-cmd-4", SortBySize, Some(FILE_LIST_CTX)),
        // Allow escalating from Quick Filter input directly to Full Search (`⇧⌘F`).
        KeyBinding::new("cmd-shift-f", OpenSearch, Some("SlufyFilterInput > Input")),
    ]
}

/// Windows & Linux keymap preserving classic dual-pane file manager conventions.
fn windows_linux_key_bindings() -> Vec<KeyBinding> {
    vec![
        // Tier 1: Global window-wide shortcuts (`None` context) so they remain
        // responsive even before initial focus paint or after clicking non-list chrome.
        KeyBinding::new("ctrl-k", ToggleCommandPalette, None),
        KeyBinding::new("ctrl-q", ToggleQuickView, None),
        KeyBinding::new("ctrl-u", SwapPanels, None),
        KeyBinding::new("alt-=", MatchTargetToSource, None),
        KeyBinding::new("ctrl-r", ReloadSource, None),
        KeyBinding::new("ctrl-l", FocusPathBar, None),
        KeyBinding::new("ctrl-f", FocusQuickFilter, None),
        KeyBinding::new("ctrl-h", ToggleHidden, None),
        KeyBinding::new("ctrl-shift-d", ToggleTheme, None),
        KeyBinding::new("ctrl-shift-b", ToggleBench100k, None),
        KeyBinding::new("ctrl-shift-c", CopyFullPaths, None),
        KeyBinding::new("ctrl-shift-t", OpenTerminalHere, None),
        KeyBinding::new("ctrl-t", NewTab, None),
        KeyBinding::new("ctrl-w", CloseTab, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PrevTab, None),
        KeyBinding::new("alt-left", HistoryBack, None),
        KeyBinding::new("alt-right", HistoryForward, None),
        KeyBinding::new("ctrl-\\", GoRoot, None),
        KeyBinding::new("ctrl-d", OpenHotlist, None),
        KeyBinding::new("alt-down", OpenHistory, None),
        KeyBinding::new("ctrl-shift-v", ToggleVerticalSplit, None),
        KeyBinding::new("ctrl-shift-n", OpenTabBackground, None),
        KeyBinding::new("ctrl-`", FocusCmdLine, None),
        KeyBinding::new("alt-shift-enter", CountAllDirSizes, None),
        KeyBinding::new("escape", CancelOrClose, Some("!PopupMenu")),
        // Workspace function keys (`F2`–`F8`): active across file list, Quick View,
        // quick filter, and path bar, while safely suppressed inside modals/menus/Lister.
        KeyBinding::new("shift-f6", StartInlineRename, Some(FN_KEY_CTX)),
        KeyBinding::new("f2", StartInlineRename, Some(FN_KEY_CTX)),
        KeyBinding::new("f3", OpenLister, Some(FN_KEY_CTX)),
        KeyBinding::new("f4", EditFile, Some(FN_KEY_CTX)),
        KeyBinding::new("shift-f4", OpenNewFile, Some(FN_KEY_CTX)),
        KeyBinding::new("f5", CopyFiles, Some(FN_KEY_CTX)),
        KeyBinding::new("f6", MoveFiles, Some(FN_KEY_CTX)),
        KeyBinding::new("f7", OpenNewFolder, Some(FN_KEY_CTX)),
        KeyBinding::new("f8", DeleteFiles, Some(FN_KEY_CTX)),
        KeyBinding::new("shift-f8", DeleteFilesPermanent, Some(FN_KEY_CTX)),
        KeyBinding::new("alt-f5", PackFiles, Some(FN_KEY_CTX)),
        KeyBinding::new("alt-f7", OpenSearch, Some(FN_KEY_CTX)),
        KeyBinding::new("alt-f9", UnpackFiles, Some(FN_KEY_CTX)),
        KeyBinding::new("alt-shift-f9", TestArchive, Some(FN_KEY_CTX)),
        KeyBinding::new("ctrl-b", ToggleBranchView, None),
        KeyBinding::new("ctrl-m", OpenMultiRename, None),
        KeyBinding::new("alt-shift-c", CompareFiles, None),
        KeyBinding::new("alt-shift-s", OpenSyncDirs, None),
        KeyBinding::new("alt-shift-h", OpenChecksums, None),
        KeyBinding::new("ctrl-z", OpenAttrsComment, Some(FN_KEY_CTX)),
        KeyBinding::new("alt-f10", ToggleDirTree, None),
        KeyBinding::new("ctrl-shift-f1", ToggleThumbnailMode, None),
        KeyBinding::new("ctrl-,", OpenSettings, None),
        KeyBinding::new("ctrl-shift-f", OpenFtpManager, None),
        KeyBinding::new("ctrl-shift-q", OpenTransferQueue, None),
        KeyBinding::new("ctrl-shift-p", OpenPluginManager, None),
        KeyBinding::new("f1", OpenHelpModal, Some(FN_KEY_CTX)),
        KeyBinding::new("ctrl-shift-u", OpenUtilitiesModal, None),
        // Tier 2: File-list scoped shortcuts: isolated from text Input / IME composition.
        KeyBinding::new("tab", SwitchActivePane, Some(FILE_LIST_CTX)),
        KeyBinding::new("shift-tab", SwitchActivePane, Some(FILE_LIST_CTX)),
        KeyBinding::new("up", CursorUp, Some(FILE_LIST_CTX)),
        KeyBinding::new("down", CursorDown, Some(FILE_LIST_CTX)),
        KeyBinding::new("pageup", CursorPageUp, Some(FILE_LIST_CTX)),
        KeyBinding::new("pagedown", CursorPageDown, Some(FILE_LIST_CTX)),
        KeyBinding::new("home", CursorHome, Some(FILE_LIST_CTX)),
        KeyBinding::new("end", CursorEnd, Some(FILE_LIST_CTX)),
        KeyBinding::new("shift-up", MarkAndMoveUp, Some(FILE_LIST_CTX)),
        KeyBinding::new("shift-down", MarkAndMoveDown, Some(FILE_LIST_CTX)),
        KeyBinding::new("enter", ActivateEntry, Some(FILE_LIST_CTX)),
        KeyBinding::new("ctrl-enter", InsertFilenameCmdLine, Some(FILE_LIST_CTX)),
        KeyBinding::new(
            "ctrl-shift-enter",
            InsertFullPathCmdLine,
            Some(FILE_LIST_CTX),
        ),
        KeyBinding::new("ctrl-up", OpenDirInNewTab, Some(FILE_LIST_CTX)),
        KeyBinding::new("backspace", GoParent, Some(FILE_LIST_CTX)),
        KeyBinding::new("insert", MarkAndAdvance, Some(FILE_LIST_CTX)),
        KeyBinding::new("space", MarkAndAdvance, Some(FILE_LIST_CTX)),
        KeyBinding::new("ctrl-a", SelectAllVisible, Some(FILE_LIST_CTX)),
        KeyBinding::new("ctrl-c", ClipboardCopyFiles, Some(FILE_LIST_CTX)),
        KeyBinding::new("ctrl-x", ClipboardCutFiles, Some(FILE_LIST_CTX)),
        KeyBinding::new("ctrl-v", ClipboardPasteFiles, Some(FILE_LIST_CTX)),
        KeyBinding::new("*", InvertMarks, Some(FILE_LIST_CTX)),
        KeyBinding::new("alt-+", MarkSameExtension, Some(FILE_LIST_CTX)),
        KeyBinding::new("/", FocusQuickFilter, Some(FILE_LIST_CTX)),
        KeyBinding::new("delete", DeleteFiles, Some(FILE_LIST_CTX)),
        KeyBinding::new("shift-delete", DeleteFilesPermanent, Some(FILE_LIST_CTX)),
        KeyBinding::new("ctrl-f3", SortByName, Some(FILE_LIST_CTX)),
        KeyBinding::new("ctrl-f4", SortByExt, Some(FILE_LIST_CTX)),
        KeyBinding::new("ctrl-f5", SortByModified, Some(FILE_LIST_CTX)),
        KeyBinding::new("ctrl-f6", SortBySize, Some(FILE_LIST_CTX)),
    ]
}

/// Tier 3: Descendant overrides for overlays, dialogs, inputs, and Lister/Quick View.
fn shared_overlay_key_bindings(platform: ShortcutPlatform) -> Vec<KeyBinding> {
    let mut bindings = vec![
        KeyBinding::new("up", PaletteUp, Some("SlufyPalette")),
        KeyBinding::new("down", PaletteDown, Some("SlufyPalette")),
        KeyBinding::new("enter", PaletteConfirm, Some("SlufyPalette")),
        KeyBinding::new("escape", CancelOrClose, Some("SlufyPalette")),
        KeyBinding::new("up", PaletteUp, Some("SlufyPalette > Input")),
        KeyBinding::new("down", PaletteDown, Some("SlufyPalette > Input")),
        KeyBinding::new("enter", PaletteConfirm, Some("SlufyPalette > Input")),
        KeyBinding::new("escape", CancelOrClose, Some("SlufyPalette > Input")),
        KeyBinding::new("enter", DialogConfirm, Some("SlufyDialog")),
        KeyBinding::new("escape", CancelOrClose, Some("SlufyDialog")),
        KeyBinding::new("escape", CancelOrClose, Some("SlufyDialog > Input")),
        KeyBinding::new("escape", CancelOrClose, Some("SlufyModalInput > Input")),
        KeyBinding::new("escape", CancelOrClose, Some("SlufyFilterInput > Input")),
        KeyBinding::new(
            "down",
            FocusActiveFileList,
            Some("SlufyFilterInput > Input"),
        ),
        KeyBinding::new("escape", CancelOrClose, Some("SlufyPathInput > Input")),
        KeyBinding::new("escape", CancelOrClose, Some("SlufyCmdLine > Input")),
        KeyBinding::new("up", NavOverlayUp, Some("SlufyNavOverlay")),
        KeyBinding::new("down", NavOverlayDown, Some("SlufyNavOverlay")),
        KeyBinding::new("enter", NavOverlayConfirm, Some("SlufyNavOverlay")),
        KeyBinding::new("escape", CancelOrClose, Some("SlufyNavOverlay")),
        // Fullscreen Lister keyboard controls (`SlufyLister` only)
        KeyBinding::new("q", CancelOrClose, Some("SlufyLister")),
        KeyBinding::new("escape", CancelOrClose, Some("SlufyLister")),
        KeyBinding::new("up", ViewerScrollUp, Some("SlufyLister")),
        KeyBinding::new("down", ViewerScrollDown, Some("SlufyLister")),
        KeyBinding::new("pageup", ViewerPageUp, Some("SlufyLister")),
        KeyBinding::new("pagedown", ViewerPageDown, Some("SlufyLister")),
        KeyBinding::new("home", ViewerHome, Some("SlufyLister")),
        KeyBinding::new("end", ViewerEnd, Some("SlufyLister")),
        KeyBinding::new("1", ViewerModeText, Some("SlufyLister")),
        KeyBinding::new("3", ViewerModeHex, Some("SlufyLister")),
        // Quick View scrolling & mode switching
        KeyBinding::new("up", ViewerScrollUp, Some("SlufyQuickView")),
        KeyBinding::new("down", ViewerScrollDown, Some("SlufyQuickView")),
        KeyBinding::new("pageup", ViewerPageUp, Some("SlufyQuickView")),
        KeyBinding::new("pagedown", ViewerPageDown, Some("SlufyQuickView")),
        KeyBinding::new("1", ViewerModeText, Some("SlufyQuickView")),
        KeyBinding::new("3", ViewerModeHex, Some("SlufyQuickView")),
    ];

    if platform.is_macos() {
        bindings.extend([
            KeyBinding::new("alt-cmd-y", CancelOrClose, Some("SlufyLister")),
            KeyBinding::new("cmd-w", CancelOrClose, Some("SlufyLister")),
            KeyBinding::new("cmd-up", ViewerHome, Some("SlufyLister")),
            KeyBinding::new("cmd-down", ViewerEnd, Some("SlufyLister")),
            KeyBinding::new("cmd-up", ViewerHome, Some("SlufyQuickView")),
            KeyBinding::new("cmd-down", ViewerEnd, Some("SlufyQuickView")),
        ]);
    } else {
        bindings.push(KeyBinding::new("f3", CancelOrClose, Some("SlufyLister")));
    }

    bindings
}

#[cfg(target_os = "macos")]
pub(crate) fn sync_macos_menus(locale: Locale, cx: &mut App) {
    use gpui_kit::{Menu, MenuItem, SystemMenuType};

    cx.set_menus(vec![
        Menu::new("Slufy").items([
            MenuItem::action(tr(locale, "设置…", "Settings…"), OpenSettings),
            MenuItem::separator(),
            MenuItem::os_submenu(tr(locale, "服务", "Services"), SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action(tr(locale, "隐藏 Slufy", "Hide Slufy"), HideApp),
            MenuItem::action(tr(locale, "隐藏其他", "Hide Others"), HideOtherApps),
            MenuItem::action(tr(locale, "全部显示", "Show All"), ShowAllApps),
            MenuItem::separator(),
            MenuItem::action(tr(locale, "退出 Slufy", "Quit Slufy"), QuitApp),
        ]),
        Menu::new(tr(locale, "窗口", "Window")).items([
            MenuItem::action(tr(locale, "最小化", "Minimize"), MinimizeWindow),
            MenuItem::separator(),
            MenuItem::action(tr(locale, "关闭标签页", "Close Tab"), CloseTab),
        ]),
        Menu::new(tr(locale, "帮助", "Help")).items([MenuItem::action(
            tr(locale, "快捷键与帮助", "Keyboard Shortcuts & Help"),
            OpenHelpModal,
        )]),
    ]);
}

#[cfg(target_os = "macos")]
fn init_macos_app_lifecycle(cx: &mut App) {
    cx.on_action(|_: &QuitApp, cx| cx.quit());
    cx.on_action(|_: &HideApp, cx| cx.hide());
    cx.on_action(|_: &HideOtherApps, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAllApps, cx| cx.unhide_other_apps());

    sync_macos_menus(Locale::ZhCn, cx);
}

pub fn init_ui(cx: &mut App) {
    cx.bind_keys(pre_init_key_bindings());
    gpui_kit::init(cx);
    cx.bind_keys(all_key_bindings());
    #[cfg(target_os = "macos")]
    init_macos_app_lifecycle(cx);
}

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys(all_key_bindings());
}

fn intern_chord_str(s: &str) -> &'static str {
    static POOL: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<&'static str>>> =
        std::sync::OnceLock::new();
    let pool = POOL.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()));
    let mut guard = pool.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(&existing) = guard.get(s) {
        return existing;
    }
    let leaked: &'static str = Box::leak(s.to_string().into_boxed_str());
    guard.insert(leaked);
    leaked
}

fn push_custom_binding_for_cmd(out: &mut Vec<KeyBinding>, id: CommandId, chord: &'static str) {
    macro_rules! bind_both {
        ($action:expr) => {{
            out.push(KeyBinding::new(chord, $action, Some(FN_KEY_CTX)));
            out.push(KeyBinding::new(chord, $action, Some(FILE_LIST_CTX)));
        }};
    }

    match id {
        CommandId::COMMAND_BROWSER => bind_both!(ToggleCommandPalette),
        CommandId::SRC_QUICK_VIEW => bind_both!(ToggleQuickView),
        CommandId::LIST_VIEWER => bind_both!(OpenLister),
        CommandId::EDIT_FILE => bind_both!(EditFile),
        CommandId::EDIT_NEW_FILE => bind_both!(OpenNewFile),
        CommandId::COPY_FILES => bind_both!(CopyFiles),
        CommandId::MOVE_FILES => bind_both!(MoveFiles),
        CommandId::DELETE_FILES => bind_both!(DeleteFiles),
        CommandId::DELETE_PERMANENT => bind_both!(DeleteFilesPermanent),
        CommandId::PACK_FILES => bind_both!(PackFiles),
        CommandId::UNPACK_FILES => bind_both!(UnpackFiles),
        CommandId::TEST_ARCHIVE => bind_both!(TestArchive),
        CommandId::SEARCH_FOR => bind_both!(OpenSearch),
        CommandId::DIR_BRANCH => bind_both!(ToggleBranchView),
        CommandId::MULTI_RENAME_FILES => bind_both!(OpenMultiRename),
        CommandId::COMPARE_FILES_BY_CONTENT => bind_both!(CompareFiles),
        CommandId::FILE_SYNC => bind_both!(OpenSyncDirs),
        CommandId::CRC_CREATE | CommandId::CRC_VERIFY => bind_both!(OpenChecksums),
        CommandId::FIND_DUPLICATES => bind_both!(OpenDuplicates),
        CommandId::SET_ATTRIB | CommandId::EDIT_COMMENT => bind_both!(OpenAttrsComment),
        CommandId::SEPARATE_TREE => bind_both!(ToggleDirTree),
        CommandId::SRC_THUMBS => bind_both!(ToggleThumbnailMode),
        CommandId::CONFIG_SETTINGS => bind_both!(OpenSettings),
        CommandId::EXPORT_FILE_LIST => bind_both!(ExportFileList),
        CommandId::FTP_CONNECT => bind_both!(OpenFtpManager),
        CommandId::TRANSFER_QUEUE => bind_both!(OpenTransferQueue),
        CommandId::PLUGIN_MANAGER => bind_both!(OpenPluginManager),
        CommandId::HELP_INDEX => bind_both!(OpenHelpModal),
        CommandId::SPLIT_FILE => bind_both!(OpenUtilitiesModal),
        CommandId::SWITCH_LANGUAGE => bind_both!(SwitchLanguage),
        CommandId::COPY_TO_CLIPBOARD => bind_both!(ClipboardCopyFiles),
        CommandId::CUT_TO_CLIPBOARD => bind_both!(ClipboardCutFiles),
        CommandId::PASTE_FROM_CLIPBOARD => bind_both!(ClipboardPasteFiles),
        CommandId::COUNT_DIR_CONTENT => bind_both!(CountAllDirSizes),
        CommandId::DIRECTORY_HOTLIST => bind_both!(OpenHotlist),
        CommandId::DIRECTORY_HISTORY => bind_both!(OpenHistory),
        CommandId::VERTICAL_PANELS => bind_both!(ToggleVerticalSplit),
        CommandId::TOGGLE_TAB_LOCK => bind_both!(ToggleTabLock),
        CommandId::OPEN_TAB_BACKGROUND => bind_both!(OpenTabBackground),
        CommandId::CLOSE_DUPLICATE_TABS => bind_both!(CloseDuplicateTabs),
        CommandId::FOCUS_CMDLINE => bind_both!(FocusCmdLine),
        CommandId::INSERT_FILENAME_CMDLINE => bind_both!(InsertFilenameCmdLine),
        CommandId::INSERT_FULLPATH_CMDLINE => bind_both!(InsertFullPathCmdLine),
        CommandId::EXCHANGE_PANELS => bind_both!(SwapPanels),
        CommandId::MATCH_SRC => bind_both!(MatchTargetToSource),
        CommandId::REREAD_SOURCE => bind_both!(ReloadSource),
        CommandId::EDIT_PATH => bind_both!(FocusPathBar),
        CommandId::QUICK_FILTER => bind_both!(FocusQuickFilter),
        CommandId::SWITCH_HID_SYS => bind_both!(ToggleHidden),
        CommandId::SWITCH_DARK_MODE => bind_both!(ToggleTheme),
        CommandId::TOGGLE_BENCH_100K => bind_both!(ToggleBench100k),
        CommandId::OPEN_NEW_TAB => bind_both!(NewTab),
        CommandId::OPEN_DIR_IN_NEW_TAB => bind_both!(OpenDirInNewTab),
        CommandId::CLOSE_CURRENT_TAB => bind_both!(CloseTab),
        CommandId::SWITCH_NEXT_TAB => bind_both!(NextTab),
        CommandId::SWITCH_PREV_TAB => bind_both!(PrevTab),
        CommandId::GO_TO_PREV_DIR => bind_both!(HistoryBack),
        CommandId::GO_TO_NEXT_DIR => bind_both!(HistoryForward),
        CommandId::GO_TO_PARENT => bind_both!(GoParent),
        CommandId::GO_TO_ROOT => bind_both!(GoRoot),
        CommandId::RETURN_ACTION => bind_both!(ActivateEntry),
        CommandId::SELECT_ALL => bind_both!(SelectAllVisible),
        CommandId::CLEAR_ALL => bind_both!(ClearAllMarks),
        CommandId::EXCHANGE_SELECTION => bind_both!(InvertMarks),
        CommandId::SELECT_CURRENT_EXT => bind_both!(MarkSameExtension),
        CommandId::RENAME_SINGLE_FILE => bind_both!(StartInlineRename),
        CommandId::MKDIR => bind_both!(OpenNewFolder),
        CommandId::COPY_FULL_NAMES_TO_CLIP => bind_both!(CopyFullPaths),
        CommandId::COPY_NAMES_TO_CLIP => bind_both!(CopyNamesOnly),
        CommandId::REVEAL_IN_SHELL => bind_both!(RevealInExplorer),
        CommandId::EXECUTE_DOS => bind_both!(OpenTerminalHere),
        CommandId::SRC_BY_NAME => bind_both!(SortByName),
        CommandId::SRC_BY_EXT => bind_both!(SortByExt),
        CommandId::SRC_BY_DATETIME => bind_both!(SortByModified),
        CommandId::SRC_BY_SIZE => bind_both!(SortBySize),
        CommandId::CONTEXT_MENU => bind_both!(ShowContextMenu),
        _ => {}
    }
}

/// Builds validated GPUI `KeyBinding`s for user-configured custom shortcuts in both
/// `"SlufyWorkspace"` (`FN_KEY_CTX`) and `"SlufyFileList"` (`FILE_LIST_CTX`) contexts.
/// Invalid or empty chords are safely ignored without panicking.
pub fn custom_key_bindings_for(custom: &BTreeMap<String, String>) -> Vec<KeyBinding> {
    let mut bindings = Vec::new();
    if custom.is_empty() {
        return bindings;
    }
    for (code, raw_chord) in custom {
        let normalized = normalize_gpui_keystroke_for_bind(raw_chord);
        if normalized.is_empty() || normalized.len() > 64 {
            continue;
        }
        let static_chord = intern_chord_str(&normalized);
        if Keystroke::parse(static_chord).is_err() {
            continue;
        }
        if code.eq_ignore_ascii_case("cm_CommandBrowser") {
            push_custom_binding_for_cmd(&mut bindings, CommandId::COMMAND_BROWSER, static_chord);
            continue;
        }
        if let Some(cmd) = builtin_commands()
            .iter()
            .find(|c| c.code.eq_ignore_ascii_case(code))
        {
            push_custom_binding_for_cmd(&mut bindings, cmd.id, static_chord);
        }
    }
    bindings
}

/// Registers user-configured custom shortcuts in `"SlufyWorkspace"` and `"SlufyFileList"` contexts.
pub fn apply_custom_key_bindings(custom: &BTreeMap<String, String>, cx: &mut App) {
    // Re-bind platform base bindings first so reset keys fall back cleanly, then layer custom chords.
    cx.bind_keys(all_key_bindings());
    let custom_bindings = custom_key_bindings_for(custom);
    if !custom_bindings.is_empty() {
        cx.bind_keys(custom_bindings);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use gpui_kit::{KeyContext, Keymap, Keystroke};

    use super::*;

    gpui_kit::actions!(
        mock_host,
        [
            RootTab,
            RootTabPrev,
            RootCopy,
            InputCopy,
            InputCut,
            InputPaste,
            InputSelectAll,
            InputUndo,
            InputEscape,
            InputUp,
            InputDown,
            InputBackspace,
            InputDeleteToLineStart,
            InputDeleteToLineEnd,
            InputMoveWordLeft,
            InputMoveWordRight,
            PopupCancel
        ]
    );

    fn build_test_keymap_for(platform: ShortcutPlatform) -> Keymap {
        let mut keymap = Keymap::default();
        keymap.add_bindings(pre_init_key_bindings());
        // Simulate gpui-kit's base Root, Input, and PopupMenu bindings registered during `gpui_kit::init`.
        keymap.add_bindings([
            KeyBinding::new("tab", RootTab, Some("Root")),
            KeyBinding::new("shift-tab", RootTabPrev, Some("Root")),
            KeyBinding::new("escape", InputEscape, Some("Input")),
            KeyBinding::new("up", InputUp, Some("Input")),
            KeyBinding::new("down", InputDown, Some("Input")),
            KeyBinding::new("backspace", InputBackspace, Some("Input")),
            KeyBinding::new("escape", PopupCancel, Some("PopupMenu")),
        ]);
        if platform.is_macos() {
            keymap.add_bindings([
                KeyBinding::new("cmd-c", RootCopy, Some("Root")),
                KeyBinding::new("cmd-c", InputCopy, Some("Input")),
                KeyBinding::new("cmd-x", InputCut, Some("Input")),
                KeyBinding::new("cmd-v", InputPaste, Some("Input")),
                KeyBinding::new("cmd-a", InputSelectAll, Some("Input")),
                KeyBinding::new("cmd-z", InputUndo, Some("Input")),
                KeyBinding::new("cmd-backspace", InputDeleteToLineStart, Some("Input")),
                KeyBinding::new("ctrl-k", InputDeleteToLineEnd, Some("Input")),
                KeyBinding::new("ctrl-h", InputBackspace, Some("Input")),
                KeyBinding::new("alt-left", InputMoveWordLeft, Some("Input")),
                KeyBinding::new("alt-right", InputMoveWordRight, Some("Input")),
            ]);
        } else {
            keymap.add_bindings([
                KeyBinding::new("ctrl-c", RootCopy, Some("Root")),
                KeyBinding::new("ctrl-c", InputCopy, Some("Input")),
                KeyBinding::new("ctrl-x", InputCut, Some("Input")),
                KeyBinding::new("ctrl-v", InputPaste, Some("Input")),
                KeyBinding::new("ctrl-a", InputSelectAll, Some("Input")),
                KeyBinding::new("ctrl-z", InputUndo, Some("Input")),
            ]);
        }
        keymap.add_bindings(all_key_bindings_for(platform));
        keymap
    }

    fn top_action_name(keymap: &Keymap, key: &'static str, stack: &[&str]) -> Option<String> {
        let ks = Keystroke::parse(key).expect("valid keystroke");
        let ctx: Vec<KeyContext> = stack
            .iter()
            .map(|s| KeyContext::parse(s).expect("valid key context"))
            .collect();
        let (bindings, _) = keymap.bindings_for_input(&[ks], &ctx);
        bindings.first().map(|b| b.action().name().to_string())
    }

    #[test]
    fn windows_unfocused_window_still_dispatches_global_shortcuts() {
        let keymap = build_test_keymap_for(ShortcutPlatform::WindowsLinux);
        assert_eq!(
            top_action_name(&keymap, "ctrl-k", &[]).as_deref(),
            Some("slufy::ToggleCommandPalette")
        );
        assert_eq!(
            top_action_name(&keymap, "ctrl-q", &[]).as_deref(),
            Some("slufy::ToggleQuickView")
        );
        assert_eq!(
            top_action_name(&keymap, "ctrl-u", &[]).as_deref(),
            Some("slufy::SwapPanels")
        );
        assert_eq!(
            top_action_name(&keymap, "escape", &[]).as_deref(),
            Some("slufy::CancelOrClose")
        );
    }

    #[test]
    fn windows_file_list_shortcuts_override_root_tab_and_bind_all_fn_keys() {
        let keymap = build_test_keymap_for(ShortcutPlatform::WindowsLinux);
        let list_ctx = ["Root", "SlufyWorkspace", "SlufyFileList"];

        assert_eq!(
            top_action_name(&keymap, "tab", &list_ctx).as_deref(),
            Some("slufy::SwitchActivePane")
        );
        assert_eq!(
            top_action_name(&keymap, "shift-tab", &list_ctx).as_deref(),
            Some("slufy::SwitchActivePane")
        );
        assert_eq!(
            top_action_name(&keymap, "shift-down", &list_ctx).as_deref(),
            Some("slufy::MarkAndMoveDown")
        );
        assert_eq!(
            top_action_name(&keymap, "shift-up", &list_ctx).as_deref(),
            Some("slufy::MarkAndMoveUp")
        );
        assert_eq!(
            top_action_name(&keymap, "f4", &list_ctx).as_deref(),
            Some("slufy::EditFile")
        );
        assert_eq!(
            top_action_name(&keymap, "shift-f4", &list_ctx).as_deref(),
            Some("slufy::OpenNewFile")
        );
        assert_eq!(
            top_action_name(&keymap, "f5", &list_ctx).as_deref(),
            Some("slufy::CopyFiles")
        );
        assert_eq!(
            top_action_name(&keymap, "f6", &list_ctx).as_deref(),
            Some("slufy::MoveFiles")
        );
        assert_eq!(
            top_action_name(&keymap, "f8", &list_ctx).as_deref(),
            Some("slufy::DeleteFiles")
        );
        assert_eq!(
            top_action_name(&keymap, "delete", &list_ctx).as_deref(),
            Some("slufy::DeleteFiles")
        );
        assert_eq!(
            top_action_name(&keymap, "shift-delete", &list_ctx).as_deref(),
            Some("slufy::DeleteFilesPermanent")
        );
        assert_eq!(
            top_action_name(&keymap, "ctrl-c", &list_ctx).as_deref(),
            Some("slufy::ClipboardCopyFiles")
        );
        assert_eq!(
            top_action_name(&keymap, "ctrl-x", &list_ctx).as_deref(),
            Some("slufy::ClipboardCutFiles")
        );
        assert_eq!(
            top_action_name(&keymap, "ctrl-v", &list_ctx).as_deref(),
            Some("slufy::ClipboardPasteFiles")
        );
        assert_eq!(
            top_action_name(&keymap, "alt-shift-enter", &list_ctx).as_deref(),
            Some("slufy::CountAllDirSizes")
        );

        let qv_ctx = ["Root", "SlufyWorkspace", "SlufyQuickView"];
        assert_eq!(
            top_action_name(&keymap, "f3", &qv_ctx).as_deref(),
            Some("slufy::OpenLister")
        );
        assert_eq!(
            top_action_name(&keymap, "f4", &qv_ctx).as_deref(),
            Some("slufy::EditFile")
        );

        let filter_ctx = ["Root", "SlufyWorkspace", "SlufyFilterInput", "Input"];
        assert_eq!(
            top_action_name(&keymap, "f3", &filter_ctx).as_deref(),
            Some("slufy::OpenLister")
        );
        assert_eq!(
            top_action_name(&keymap, "f4", &filter_ctx).as_deref(),
            Some("slufy::EditFile")
        );
        assert_eq!(
            top_action_name(&keymap, "ctrl-c", &filter_ctx).as_deref(),
            Some("mock_host::InputCopy")
        );

        let lister_ctx = ["Root", "SlufyWorkspace", "SlufyLister"];
        assert_eq!(
            top_action_name(&keymap, "f3", &lister_ctx).as_deref(),
            Some("slufy::CancelOrClose")
        );
    }

    #[test]
    fn macos_shortcuts_follow_apple_hig_and_finder_conventions() {
        let keymap = build_test_keymap_for(ShortcutPlatform::MacOs);
        let list_ctx = ["Root", "SlufyWorkspace", "SlufyFileList"];

        // Standard macOS application lifecycle shortcuts must work globally.
        assert_eq!(
            top_action_name(&keymap, "cmd-q", &[]).as_deref(),
            Some("slufy::QuitApp")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-h", &[]).as_deref(),
            Some("slufy::HideApp")
        );
        assert_eq!(
            top_action_name(&keymap, "alt-cmd-h", &[]).as_deref(),
            Some("slufy::HideOtherApps")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-m", &[]).as_deref(),
            Some("slufy::MinimizeWindow")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-,", &[]).as_deref(),
            Some("slufy::OpenSettings")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-?", &[]).as_deref(),
            Some("slufy::OpenHelpModal")
        );

        // macOS system-reserved chords must remain completely unbound.
        assert_eq!(top_action_name(&keymap, "ctrl-up", &list_ctx), None);
        assert_eq!(top_action_name(&keymap, "cmd-`", &list_ctx), None);
        assert_eq!(top_action_name(&keymap, "cmd-shift-q", &list_ctx), None);
        assert_eq!(top_action_name(&keymap, "alt-cmd-d", &list_ctx), None);
        assert_eq!(top_action_name(&keymap, "ctrl-cmd-f", &list_ctx), None);
        assert_eq!(top_action_name(&keymap, "ctrl-cmd-q", &list_ctx), None);

        // Core macOS file-list & Finder-aligned shortcuts.
        assert_eq!(
            top_action_name(&keymap, "cmd-k", &list_ctx).as_deref(),
            Some("slufy::ToggleCommandPalette")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-y", &list_ctx).as_deref(),
            Some("slufy::ToggleQuickView")
        );
        assert_eq!(
            top_action_name(&keymap, "alt-cmd-y", &list_ctx).as_deref(),
            Some("slufy::OpenLister")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-e", &list_ctx).as_deref(),
            Some("slufy::EditFile")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-n", &list_ctx).as_deref(),
            Some("slufy::OpenNewFile")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-shift-n", &list_ctx).as_deref(),
            Some("slufy::OpenNewFolder")
        );
        assert_eq!(
            top_action_name(&keymap, "shift-enter", &list_ctx).as_deref(),
            Some("slufy::StartInlineRename")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-backspace", &list_ctx).as_deref(),
            Some("slufy::DeleteFiles")
        );
        assert_eq!(
            top_action_name(&keymap, "alt-cmd-backspace", &list_ctx).as_deref(),
            Some("slufy::DeleteFilesPermanent")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-c", &list_ctx).as_deref(),
            Some("slufy::ClipboardCopyFiles")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-x", &list_ctx).as_deref(),
            Some("slufy::ClipboardCutFiles")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-v", &list_ctx).as_deref(),
            Some("slufy::ClipboardPasteFiles")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-a", &list_ctx).as_deref(),
            Some("slufy::SelectAllVisible")
        );
        assert_eq!(
            top_action_name(&keymap, "alt-cmd-c", &list_ctx).as_deref(),
            Some("slufy::CopyFullPaths")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-up", &list_ctx).as_deref(),
            Some("slufy::GoParent")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-down", &list_ctx).as_deref(),
            Some("slufy::ActivateEntry")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-o", &list_ctx).as_deref(),
            Some("slufy::ActivateEntry")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-[", &list_ctx).as_deref(),
            Some("slufy::HistoryBack")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-]", &list_ctx).as_deref(),
            Some("slufy::HistoryForward")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd->", &list_ctx).as_deref(),
            Some("slufy::ToggleHidden")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-shift-.", &list_ctx).as_deref(),
            Some("slufy::ToggleHidden")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-i", &list_ctx).as_deref(),
            Some("slufy::OpenAttrsComment")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-shift-f", &list_ctx).as_deref(),
            Some("slufy::OpenSearch")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-shift-r", &list_ctx).as_deref(),
            Some("slufy::OpenMultiRename")
        );
        assert_eq!(
            top_action_name(&keymap, "alt-cmd-s", &list_ctx).as_deref(),
            Some("slufy::ToggleDirTree")
        );
        assert_eq!(
            top_action_name(&keymap, "ctrl-cmd-1", &list_ctx).as_deref(),
            Some("slufy::SortByName")
        );
        assert_eq!(
            top_action_name(&keymap, "ctrl-cmd-4", &list_ctx).as_deref(),
            Some("slufy::SortBySize")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-shift-k", &list_ctx).as_deref(),
            Some("slufy::OpenFtpManager")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-shift-j", &list_ctx).as_deref(),
            Some("slufy::OpenTransferQueue")
        );
        assert_eq!(
            top_action_name(&keymap, "ctrl-`", &list_ctx).as_deref(),
            Some("slufy::FocusCmdLine")
        );
        assert_eq!(
            top_action_name(&keymap, "ctrl-cmd-c", &list_ctx).as_deref(),
            Some("slufy::CopyFiles")
        );
        assert_eq!(
            top_action_name(&keymap, "ctrl-cmd-m", &list_ctx).as_deref(),
            Some("slufy::MoveFiles")
        );

        // Windows function keys & Windows-only chords must NOT leak onto macOS.
        for win_key in [
            "f1",
            "f2",
            "f3",
            "f4",
            "shift-f4",
            "f5",
            "f6",
            "shift-f6",
            "f7",
            "f8",
            "shift-f8",
            "alt-f5",
            "alt-f7",
            "alt-f9",
            "alt-shift-f9",
            "alt-f10",
            "ctrl-shift-f1",
            "ctrl-f3",
            "ctrl-f4",
            "ctrl-f5",
            "ctrl-f6",
            "ctrl-u",
            "alt-=",
            "alt-shift-c",
            "alt-shift-s",
            "alt-shift-h",
            "delete",
            "shift-delete",
            "insert",
        ] {
            assert_eq!(
                top_action_name(&keymap, win_key, &list_ctx),
                None,
                "Windows key `{win_key}` must not be bound on macOS"
            );
        }

        // Fullscreen Lister supports macOS `⌘W` and `⌥⌘Y` to close without closing the tab,
        // and does not bind Windows `F3`.
        let lister_ctx = ["Root", "SlufyWorkspace", "SlufyLister"];
        assert_eq!(
            top_action_name(&keymap, "cmd-w", &lister_ctx).as_deref(),
            Some("slufy::CancelOrClose")
        );
        assert_eq!(
            top_action_name(&keymap, "alt-cmd-y", &lister_ctx).as_deref(),
            Some("slufy::CancelOrClose")
        );
        assert_eq!(top_action_name(&keymap, "f3", &lister_ctx), None);
    }

    #[test]
    fn platform_keymaps_are_strictly_isolated() {
        for binding in all_key_bindings_for(ShortcutPlatform::MacOs) {
            for ks in binding.keystrokes() {
                let key = ks.key();
                assert!(
                    !matches!(
                        key,
                        "f1" | "f2"
                            | "f3"
                            | "f4"
                            | "f5"
                            | "f6"
                            | "f7"
                            | "f8"
                            | "f9"
                            | "f10"
                            | "f11"
                            | "f12"
                            | "insert"
                            | "delete"
                    ),
                    "macOS keymap must not register Windows key `{key}` for {}",
                    binding.action().name()
                );
            }
        }
        for binding in all_key_bindings_for(ShortcutPlatform::WindowsLinux) {
            for ks in binding.keystrokes() {
                assert!(
                    !ks.modifiers().platform,
                    "Windows/Linux keymap must not register macOS Cmd modifier for {}",
                    binding.action().name()
                );
            }
        }
    }

    #[test]
    fn macos_text_inputs_retain_native_editing_and_word_navigation() {
        let keymap = build_test_keymap_for(ShortcutPlatform::MacOs);
        let modal_input_ctx = [
            "Root",
            "SlufyWorkspace",
            "SlufyFileList",
            "SlufyModalInput",
            "Input",
        ];

        assert_eq!(
            top_action_name(&keymap, "cmd-c", &modal_input_ctx).as_deref(),
            Some("mock_host::InputCopy")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-x", &modal_input_ctx).as_deref(),
            Some("mock_host::InputCut")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-v", &modal_input_ctx).as_deref(),
            Some("mock_host::InputPaste")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-a", &modal_input_ctx).as_deref(),
            Some("mock_host::InputSelectAll")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-z", &modal_input_ctx).as_deref(),
            Some("mock_host::InputUndo")
        );
        assert_eq!(
            top_action_name(&keymap, "cmd-backspace", &modal_input_ctx).as_deref(),
            Some("mock_host::InputDeleteToLineStart")
        );
        assert_eq!(
            top_action_name(&keymap, "alt-cmd-backspace", &modal_input_ctx),
            None
        );
        assert_eq!(
            top_action_name(&keymap, "ctrl-k", &modal_input_ctx).as_deref(),
            Some("mock_host::InputDeleteToLineEnd")
        );
        assert_eq!(
            top_action_name(&keymap, "ctrl-h", &modal_input_ctx).as_deref(),
            Some("mock_host::InputBackspace")
        );
        assert_eq!(
            top_action_name(&keymap, "alt-left", &modal_input_ctx).as_deref(),
            Some("mock_host::InputMoveWordLeft")
        );
        assert_eq!(
            top_action_name(&keymap, "alt-right", &modal_input_ctx).as_deref(),
            Some("mock_host::InputMoveWordRight")
        );
        assert_eq!(
            top_action_name(&keymap, "escape", &modal_input_ctx).as_deref(),
            Some("slufy::CancelOrClose")
        );
    }

    #[test]
    fn macos_primary_menu_display_precedence_picks_native_chords() {
        let keymap = build_test_keymap_for(ShortcutPlatform::MacOs);
        let list_ctx: Vec<KeyContext> = ["Root", "SlufyWorkspace", "SlufyFileList"]
            .iter()
            .map(|s| KeyContext::parse(s).expect("valid key context"))
            .collect();

        let primary_key = |action: &dyn gpui_kit::Action| -> Option<String> {
            keymap
                .bindings_for_action(action)
                .rev()
                .find(|binding| {
                    let (matched, _) = keymap.bindings_for_input(binding.keystrokes(), &list_ctx);
                    matched
                        .first()
                        .is_some_and(|found| found.action().partial_eq(binding.action()))
                })
                .and_then(|binding| binding.keystrokes().first())
                .map(|ks| ks.unparse(gpui_kit::OperatingSystem::Mac))
        };

        assert_eq!(primary_key(&ToggleHidden).as_deref(), Some("cmd-shift-."));
        assert_eq!(primary_key(&OpenHelpModal).as_deref(), Some("cmd-?"));
        assert_eq!(primary_key(&DeleteFiles).as_deref(), Some("cmd-backspace"));
        assert_eq!(
            primary_key(&DeleteFilesPermanent).as_deref(),
            Some("alt-cmd-backspace")
        );
        assert_eq!(primary_key(&OpenNewFolder).as_deref(), Some("cmd-shift-n"));
        assert_eq!(primary_key(&OpenNewFile).as_deref(), Some("cmd-n"));
        assert_eq!(
            primary_key(&StartInlineRename).as_deref(),
            Some("shift-enter")
        );
        assert_eq!(primary_key(&OpenLister).as_deref(), Some("alt-cmd-y"));
        assert_eq!(primary_key(&ToggleQuickView).as_deref(), Some("cmd-y"));
        assert_eq!(primary_key(&EditFile).as_deref(), Some("cmd-e"));
        assert_eq!(primary_key(&CopyFiles).as_deref(), Some("ctrl-cmd-c"));
        assert_eq!(primary_key(&MoveFiles).as_deref(), Some("ctrl-cmd-m"));
        assert_eq!(primary_key(&OpenSearch).as_deref(), Some("cmd-shift-f"));
        assert_eq!(primary_key(&CopyFullPaths).as_deref(), Some("alt-cmd-c"));
        assert_eq!(primary_key(&GoParent).as_deref(), Some("cmd-up"));
        assert_eq!(
            primary_key(&OpenDirInNewTab).as_deref(),
            Some("alt-cmd-down")
        );
        assert_eq!(primary_key(&ToggleDirTree).as_deref(), Some("alt-cmd-s"));
        assert_eq!(primary_key(&PackFiles).as_deref(), Some("alt-cmd-p"));
        assert_eq!(primary_key(&UnpackFiles).as_deref(), Some("alt-cmd-u"));
        assert_eq!(
            primary_key(&TestArchive).as_deref(),
            Some("alt-cmd-shift-u")
        );
        assert_eq!(primary_key(&SwapPanels).as_deref(), Some("cmd-u"));
        assert_eq!(
            primary_key(&MatchTargetToSource).as_deref(),
            Some("alt-cmd-=")
        );
    }

    #[test]
    fn windows_primary_menu_display_precedence_picks_totalcmd_chords() {
        let keymap = build_test_keymap_for(ShortcutPlatform::WindowsLinux);
        let list_ctx: Vec<KeyContext> = ["Root", "SlufyWorkspace", "SlufyFileList"]
            .iter()
            .map(|s| KeyContext::parse(s).expect("valid key context"))
            .collect();

        let primary_key = |action: &dyn gpui_kit::Action| -> Option<String> {
            keymap
                .bindings_for_action(action)
                .rev()
                .find(|binding| {
                    let (matched, _) = keymap.bindings_for_input(binding.keystrokes(), &list_ctx);
                    matched
                        .first()
                        .is_some_and(|found| found.action().partial_eq(binding.action()))
                })
                .and_then(|binding| binding.keystrokes().first())
                .map(|ks| ks.unparse(gpui_kit::OperatingSystem::Windows))
        };

        assert_eq!(primary_key(&StartInlineRename).as_deref(), Some("f2"));
        assert_eq!(primary_key(&OpenLister).as_deref(), Some("f3"));
        assert_eq!(primary_key(&EditFile).as_deref(), Some("f4"));
        assert_eq!(primary_key(&OpenNewFile).as_deref(), Some("shift-f4"));
        assert_eq!(primary_key(&CopyFiles).as_deref(), Some("f5"));
        assert_eq!(primary_key(&MoveFiles).as_deref(), Some("f6"));
        assert_eq!(primary_key(&OpenNewFolder).as_deref(), Some("f7"));
        assert_eq!(primary_key(&DeleteFiles).as_deref(), Some("delete"));
        assert_eq!(
            primary_key(&DeleteFilesPermanent).as_deref(),
            Some("shift-delete")
        );
        assert_eq!(primary_key(&OpenHelpModal).as_deref(), Some("f1"));
        assert_eq!(primary_key(&ToggleQuickView).as_deref(), Some("ctrl-q"));
        assert_eq!(primary_key(&OpenSearch).as_deref(), Some("alt-f7"));
        assert_eq!(primary_key(&PackFiles).as_deref(), Some("alt-f5"));
        assert_eq!(primary_key(&UnpackFiles).as_deref(), Some("alt-f9"));
        assert_eq!(primary_key(&ToggleDirTree).as_deref(), Some("alt-f10"));
    }

    #[test]
    fn no_duplicate_keystrokes_in_same_context_for_any_platform() {
        for platform in [ShortcutPlatform::MacOs, ShortcutPlatform::WindowsLinux] {
            let mut seen: HashMap<(String, String), String> = HashMap::new();
            for binding in all_key_bindings_for(platform) {
                let ctx = binding
                    .predicate()
                    .map(|p| p.to_string())
                    .unwrap_or_default();
                let chord: String = binding
                    .keystrokes()
                    .iter()
                    .map(|k| format!("{:?}:{}", k.modifiers(), k.key()))
                    .collect::<Vec<_>>()
                    .join(" ");
                let action_name = binding.action().name().to_string();
                if let Some(prev) = seen.insert((ctx.clone(), chord.clone()), action_name.clone()) {
                    panic!(
                        "Duplicate binding on {platform:?} in context `{ctx}` for `{chord}`: `{prev}` vs `{action_name}`"
                    );
                }
            }
        }
    }

    #[test]
    fn palette_and_modal_inputs_override_escape_and_arrows_without_breaking_text_editing() {
        for platform in [ShortcutPlatform::MacOs, ShortcutPlatform::WindowsLinux] {
            let keymap = build_test_keymap_for(platform);
            let palette_input_ctx = ["Root", "SlufyWorkspace", "SlufyPalette", "Input"];
            assert_eq!(
                top_action_name(&keymap, "up", &palette_input_ctx).as_deref(),
                Some("slufy::PaletteUp")
            );
            assert_eq!(
                top_action_name(&keymap, "down", &palette_input_ctx).as_deref(),
                Some("slufy::PaletteDown")
            );
            assert_eq!(
                top_action_name(&keymap, "enter", &palette_input_ctx).as_deref(),
                Some("slufy::PaletteConfirm")
            );
            assert_eq!(
                top_action_name(&keymap, "escape", &palette_input_ctx).as_deref(),
                Some("slufy::CancelOrClose")
            );
            assert_eq!(
                top_action_name(&keymap, "backspace", &palette_input_ctx).as_deref(),
                Some("mock_host::InputBackspace")
            );

            // Inline rename / new folder Input sits inside SlufyFileList -> SlufyModalInput -> Input:
            // `escape` must cancel in one press, while `backspace` must edit text instead of `GoParent`!
            let modal_input_ctx = [
                "Root",
                "SlufyWorkspace",
                "SlufyFileList",
                "SlufyModalInput",
                "Input",
            ];
            assert_eq!(
                top_action_name(&keymap, "escape", &modal_input_ctx).as_deref(),
                Some("slufy::CancelOrClose")
            );
            assert_eq!(
                top_action_name(&keymap, "backspace", &modal_input_ctx).as_deref(),
                Some("mock_host::InputBackspace")
            );

            // Open PopupMenu must retain highest priority for `escape` so Esc closes only the menu.
            let popup_ctx = ["Root", "SlufyWorkspace", "SlufyFileList", "PopupMenu"];
            assert_eq!(
                top_action_name(&keymap, "escape", &popup_ctx).as_deref(),
                Some("mock_host::PopupCancel")
            );
        }
    }

    #[test]
    fn custom_key_bindings_override_workspace_and_filelist_and_ignore_invalid_chords() {
        let mut keymap = build_test_keymap_for(ShortcutPlatform::WindowsLinux);
        let mut custom = BTreeMap::new();
        custom.insert("cm_Config".to_string(), "Ctrl+Shift+S".to_string());
        custom.insert("cm_Copy".to_string(), "not_a_real_key_chord!!!".to_string());
        custom.insert("cm_Edit".to_string(), String::new());
        keymap.add_bindings(custom_key_bindings_for(&custom));

        let list_ctx = ["Root", "SlufyWorkspace", "SlufyFileList"];
        assert_eq!(
            top_action_name(&keymap, "ctrl-shift-s", &list_ctx).as_deref(),
            Some("slufy::OpenSettings")
        );
        let ws_ctx = ["Root", "SlufyWorkspace"];
        assert_eq!(
            top_action_name(&keymap, "ctrl-shift-s", &ws_ctx).as_deref(),
            Some("slufy::OpenSettings")
        );
    }
}
