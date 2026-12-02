#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

use futures::StreamExt;
use gpui_kit::assets::AllAssets;
use gpui_kit::component::{Root, TitleBar};
use gpui_kit::{
    AppContext, AssetSource, Bounds, QuitMode, SharedString, WindowBounds, WindowOptions, px, size,
};
use rust_embed::RustEmbed;
use scribolt::scribolt::i18n;
use scribolt::scribolt::settings::Settings;
use scribolt::scribolt::single_instance::{InstanceAcquisition, acquire_or_forward};
use scribolt::scribolt::ui::actions::{QuitApp, init_menus, register_keybindings};
use scribolt::scribolt::ui::themes::init_themes;
use scribolt::scribolt::{LaunchOptions, Scribolt};
use std::borrow::Cow;
use std::path::PathBuf;

/// Embedded Scribolt brand assets (`icon.png`, `icon.svg`, `logo_banner.png`)
/// layered in front of `gpui_kit`'s built-in Lucide icon library (`AllAssets`).
#[derive(RustEmbed)]
#[folder = "./assets"]
#[include = "icon.png"]
#[include = "icon.svg"]
#[include = "logo_banner.png"]
struct ScriboltAssets;

impl AssetSource for ScriboltAssets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        if path.is_empty() {
            return Ok(None);
        }
        if let Some(data) = Self::get(path) {
            return Ok(Some(data.data));
        }
        if let Some(stripped) = path.strip_prefix("assets/") {
            if let Some(data) = Self::get(stripped) {
                return Ok(Some(data.data));
            }
        }
        AllAssets.load(path)
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        let mut items: Vec<SharedString> = Self::iter()
            .filter_map(|p| p.starts_with(path).then(|| p.into()))
            .collect();
        if let Ok(mut kit_items) = AllAssets.list(path) {
            items.append(&mut kit_items);
        }
        Ok(items)
    }
}

fn parse_cli_args() -> LaunchOptions {
    let mut opts = LaunchOptions::default();
    for arg in std::env::args().skip(1) {
        if arg == "--read-only" || arg == "-r" {
            opts.read_only = true;
        } else if arg == "--new-window" || arg == "-n" {
            opts.new_window = true;
        } else if !arg.starts_with('-') {
            let raw = PathBuf::from(&arg);
            let resolved = std::fs::canonicalize(&raw).unwrap_or_else(|_| {
                if raw.is_absolute() {
                    raw
                } else {
                    std::env::current_dir()
                        .map(|cwd| cwd.join(&raw))
                        .unwrap_or(raw)
                }
            });
            if resolved.is_file() {
                opts.files.push(resolved);
            }
        }
    }
    opts
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let launch_opts = parse_cli_args();

    // Reuse an already-running Scribolt window when opening files from Explorer / CLI,
    // unless the user explicitly passed `--new-window`.
    let (instance_guard, mut external_rx) = if launch_opts.new_window {
        (None, None)
    } else {
        match acquire_or_forward(&launch_opts.files, launch_opts.read_only) {
            InstanceAcquisition::ForwardedToExisting => return,
            InstanceAcquisition::Primary { guard, rx } => (Some(guard), Some(rx)),
        }
    };

    let settings = Settings::load();
    i18n::set_locale(settings.app.locale);

    gpui_kit::application()
        .with_assets(ScriboltAssets)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            cx.set_app_identity("app.scribolt.scribolt", "闪墨");
            gpui_kit::init(cx);
            // Re-apply locale after gpui_kit::init so built-in widget menus use zh-CN
            i18n::set_locale(settings.app.locale);
            register_keybindings(cx);
            init_menus(cx);
            init_themes(settings.app.appearance, &settings.app.theme, cx);

            cx.on_action(|_: &QuitApp, cx| cx.quit());

            let bounds = Bounds::centered(None, size(px(1220.0), px(780.0)), cx);
            let window_options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..TitleBar::window_options()
            };

            let settings_for_win = settings.clone();
            let launch_for_win = launch_opts.clone();
            let incoming_rx = external_rx.take();
            let live_guard = instance_guard;
            cx.spawn(async move |cx| {
                // Keep single-instance lock & IPC listener alive for the full window lifetime.
                let _guard = live_guard;
                let mut main_view = None;
                let window = cx.open_window(window_options, |window, cx| {
                    window.set_window_title(i18n::tr().app_name);
                    let view = Scribolt::new(settings_for_win, launch_for_win, window, cx);
                    main_view = Some(view.clone());
                    let close_view = view.clone();
                    window.on_window_should_close(cx, move |_window, cx| {
                        close_view.read(cx).on_window_close(cx)
                    });
                    cx.new(|cx| Root::new(view, window, cx))
                });
                if let Ok(win) = window {
                    let _ = win.update(cx, |_, window, _| window.activate_window());

                    if let (Some(view), Some(mut rx)) = (main_view, incoming_rx) {
                        while let Some(req) = rx.next().await {
                            let ok = win
                                .update(cx, |_, window, cx| {
                                    window.activate_window();
                                    view.update(cx, |this, cx| {
                                        this.handle_external_open_request(
                                            req.files,
                                            req.read_only,
                                            window,
                                            cx,
                                        );
                                    });
                                })
                                .is_ok();
                            if !ok {
                                break;
                            }
                        }
                    }
                }
            })
            .detach();
        });
}
