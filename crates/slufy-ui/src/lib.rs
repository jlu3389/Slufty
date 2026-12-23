pub mod actions;
pub mod archive_ui;
pub mod menu_bar;
pub mod mrt_ui;
pub mod nav_ui;
pub mod net_plugin_ui;
pub mod polish_ui;
pub mod search_ui;
pub mod sidebar_ui;
pub mod tools_ui;
pub mod transfer_ui;
pub mod workspace;

pub use actions::{apply_custom_key_bindings, bind_keys, init_ui};
pub use workspace::SlufyWorkspace;

#[cfg(test)]
mod tests {
    use gpui_kit::{
        AssetSource as _,
        assets::{AllAssets, IconName},
    };

    #[test]
    fn all_workspace_icons_exist_in_bundled_all_assets() {
        let used_icons = [
            IconName::Archive,
            IconName::ArrowDown,
            IconName::ArrowLeftRight,
            IconName::ArrowRight,
            IconName::ArrowRightLeft,
            IconName::ArrowUp,
            IconName::Ban,
            IconName::Binary,
            IconName::Calculator,
            IconName::Check,
            IconName::ChevronDown,
            IconName::ChevronLeft,
            IconName::ChevronRight,
            IconName::Clipboard,
            IconName::ClipboardPaste,
            IconName::Clock,
            IconName::Columns2,
            IconName::Copy,
            IconName::CornerLeftUp,
            IconName::ExternalLink,
            IconName::Eye,
            IconName::File,
            IconName::FileArchive,
            IconName::FileCode,
            IconName::FilePlus,
            IconName::FileText,
            IconName::Folder,
            IconName::FolderInput,
            IconName::FolderOpen,
            IconName::FolderPlus,
            IconName::FolderTree,
            IconName::Gauge,
            IconName::Globe,
            IconName::HardDrive,
            IconName::Image,
            IconName::LayoutGrid,
            IconName::Lock,
            IconName::LockOpen,
            IconName::Minimize2,
            IconName::Moon,
            IconName::PanelLeft,
            IconName::Pencil,
            IconName::Play,
            IconName::Plus,
            IconName::RefreshCw,
            IconName::Replace,
            IconName::Rows2,
            IconName::Scissors,
            IconName::Search,
            IconName::Settings,
            IconName::SkipForward,
            IconName::SquareCheck,
            IconName::Star,
            IconName::Sun,
            IconName::Terminal,
            IconName::Trash,
            IconName::TriangleAlert,
            IconName::X,
        ];

        for icon in used_icons {
            let path = icon.path();
            let bytes = AllAssets
                .load(&path)
                .unwrap_or_else(|e| panic!("failed loading icon `{path}`: {e}"));
            assert!(
                bytes.as_ref().is_some_and(|b| !b.is_empty()),
                "icon `{path}` is missing or empty in AllAssets"
            );
        }
    }
}
