#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

use gpui_kit::{
    AppContext as _, Bounds, TaskExt as _, WindowBounds, WindowOptions,
    component::{Theme, ThemeMode, TitleBar, scroll::ScrollbarMode},
    px, size,
};
use slufy_config::{SlufyConfig, ThemePreference, default_config_path};
use slufy_core::CommandId;
use slufy_platform::{
    InstanceAcquireResult, detect_system_dark_mode, harden_process_search_path,
    try_acquire_or_handoff_authenticated,
};
use slufy_ui::{SlufyWorkspace, apply_custom_key_bindings, init_ui};

#[derive(Debug, Default)]
struct CliOptions {
    left_dir: Option<PathBuf>,
    right_dir: Option<PathBuf>,
    config_override: Option<PathBuf>,
    demo_mode: Option<String>,
    open_new_tab: bool,
    single_instance: bool,
    standalone_lister: Option<PathBuf>,
    standalone_search: bool,
}

fn parse_cli_args<I: IntoIterator<Item = String>>(iter: I) -> CliOptions {
    let mut opts = CliOptions::default();
    let mut args = iter.into_iter().peekable();
    let mut positional: Vec<PathBuf> = Vec::new();

    while let Some(arg) = args.next() {
        let lower = arg.to_ascii_lowercase();
        if arg == "--demo" {
            opts.demo_mode = args.next();
        } else if let Some(rest) = arg.strip_prefix("/L=").or_else(|| arg.strip_prefix("/l=")) {
            opts.left_dir = Some(PathBuf::from(rest.trim_matches('"')));
        } else if let Some(rest) = arg.strip_prefix("/R=").or_else(|| arg.strip_prefix("/r=")) {
            opts.right_dir = Some(PathBuf::from(rest.trim_matches('"')));
        } else if let Some(rest) = arg.strip_prefix("/i=").or_else(|| arg.strip_prefix("/I=")) {
            opts.config_override = Some(PathBuf::from(rest.trim_matches('"')));
        } else if lower == "/t" || lower == "--new-tab" {
            opts.open_new_tab = true;
        } else if lower == "/o" || lower == "--single-instance" {
            opts.single_instance = true;
        } else if lower == "/s=l" {
            if let Some(file_arg) = args.next() {
                opts.standalone_lister = Some(PathBuf::from(file_arg.trim_matches('"')));
            }
        } else if lower == "/s=f" {
            opts.standalone_search = true;
        } else if !arg.starts_with('-') {
            positional.push(PathBuf::from(arg));
        }
    }

    if opts.left_dir.is_none() {
        opts.left_dir = positional.first().cloned().filter(|p| p.is_dir());
    }
    if opts.right_dir.is_none() {
        opts.right_dir = positional.get(1).cloned().filter(|p| p.is_dir());
    }
    opts
}

fn main() {
    harden_process_search_path();
    let cli = parse_cli_args(std::env::args().skip(1));
    let persist_config =
        cli.demo_mode.is_none() && cli.left_dir.is_none() && cli.right_dir.is_none();
    let cfg_path = cli
        .config_override
        .clone()
        .unwrap_or_else(default_config_path);
    let initial_cfg = if persist_config || cli.config_override.is_some() {
        SlufyConfig::load_or_default(&cfg_path)
    } else {
        SlufyConfig::default()
    };

    let use_single_instance =
        (cli.single_instance || initial_cfg.single_instance_default) && cli.demo_mode.is_none();
    let _instance_guard = if use_single_instance {
        let payload = cli
            .left_dir
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "focus".to_string());
        let lock_path = cfg_path.with_file_name("instance.lock");
        match try_acquire_or_handoff_authenticated(&lock_path, &payload) {
            Ok(InstanceAcquireResult::HandedOffToPrimary) => return,
            Ok(InstanceAcquireResult::Primary(guard)) => Some(guard),
            Err(_) => None,
        }
    } else {
        None
    };

    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            init_ui(cx);
            apply_custom_key_bindings(&initial_cfg.custom_shortcuts, cx);
            let initial_theme = match initial_cfg.theme {
                ThemePreference::Light => ThemeMode::Light,
                ThemePreference::Dark => ThemeMode::Dark,
                ThemePreference::System => {
                    if detect_system_dark_mode() {
                        ThemeMode::Dark
                    } else {
                        ThemeMode::Light
                    }
                }
            };
            Theme::change(initial_theme, None, cx);
            Theme::set_scrollbar_mode(ScrollbarMode::Always, cx);

            let win_w = initial_cfg.window.width.clamp(960.0, 2560.0);
            let win_h = initial_cfg.window.height.clamp(600.0, 1600.0);
            let bounds = Bounds::centered(None, size(px(win_w), px(win_h)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(960.0), px(600.0))),
                ..TitleBar::window_options()
            };

            let left = cli.left_dir.clone();
            let right = cli.right_dir.clone();
            let demo = cli.demo_mode.clone();
            let open_new_tab = cli.open_new_tab;
            let standalone_lister = cli.standalone_lister.clone();
            let standalone_search = cli.standalone_search;
            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| {
                    let mut ws = SlufyWorkspace::new_with_persistence(
                        left,
                        right,
                        persist_config,
                        window,
                        cx,
                    );
                    if open_new_tab {
                        ws.execute_command(CommandId::OPEN_NEW_TAB, window, cx);
                    }
                    if standalone_search {
                        ws.execute_command(CommandId::SEARCH_FOR, window, cx);
                    }
                    if let Some(lister_file) = standalone_lister.as_deref() {
                        ws.open_standalone_lister(lister_file, window, cx);
                    }
                    if let Some(mode) = demo.as_deref() {
                        ws.apply_demo_mode(mode, window, cx);
                    }
                    ws
                })
            })
            .detach_and_log_err(cx);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_totalcmd_compatible_cli_switches() {
        let opts = parse_cli_args([
            "/L=C:\\Windows".to_string(),
            "/R=D:\\Projects".to_string(),
            "/T".to_string(),
            "/i=custom.toml".to_string(),
            "/S=F".to_string(),
        ]);
        assert_eq!(opts.left_dir, Some(PathBuf::from("C:\\Windows")));
        assert_eq!(opts.right_dir, Some(PathBuf::from("D:\\Projects")));
        assert_eq!(opts.config_override, Some(PathBuf::from("custom.toml")));
        assert!(opts.open_new_tab);
        assert!(opts.standalone_search);
    }
}
