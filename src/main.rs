//! Native Linux ThinkPad utility. The window is drawn by GPUI, not a webview.
mod actions;
mod desktop;
mod input;
mod theme;
mod tray;
mod ui;
mod widgets;

use gpui::{
    prelude::*, px, size, AppContext, Bounds, QuitMode, TitlebarOptions, WindowBounds,
    WindowOptions,
};
use gpui_platform::application;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("thinkutils {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("ThinkUtils {} — native ThinkPad system utility for Linux\nUSAGE: thinkutils [--view home|fan|battery|performance|monitor|system|security|mcp|sync] [--version]\nBinds: Alt+1–9 view, Alt+Left/Right adjacent view, Escape closes dialogs, Ctrl+Q quits.", env!("CARGO_PKG_VERSION"));
        return;
    }
    if !desktop::claim_primary(&args) {
        return;
    }
    let initial_view = args
        .iter()
        .position(|a| a == "--view")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| actions::ViewId::ALL.into_iter().find(|v| v.slug() == s))
        .unwrap_or(actions::ViewId::Home);
    let (settings, settings_error) = match thinkutils_lib::settings::AppSettings::load() {
        Ok(v) => (v, None),
        Err(e) => {
            eprintln!("[ThinkUtils] Settings unavailable: {e}. The existing file was not changed.");
            (
                thinkutils_lib::settings::AppSettings::default(),
                Some(e.to_string()),
            )
        }
    };
    let runtime = actions::service();
    let fan = thinkutils_lib::fan_curve::FanController::default();
    let fan_bg = fan.clone();
    runtime.spawn(async move { fan_bg.run().await });
    let mcp_state = std::sync::Arc::new(tokio::sync::Mutex::new(
        thinkutils_lib::mcp::McpServerState::default(),
    ));
    let mcp_service = mcp_state.clone();
    application()
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx| {
            ui::bindings(cx);
            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("ThinkUtils".into()),
                    appears_transparent: true,
                    traffic_light_position: None,
                }),
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1200.), px(720.)),
                    cx,
                ))),
                app_id: Some(thinkutils_lib::settings::APP_ID.into()),
                window_decorations: Some(
                    if std::env::var_os("WAYLAND_DISPLAY").is_some()
                        && std::env::var_os("DISPLAY").is_none()
                    {
                        gpui::WindowDecorations::Client
                    } else {
                        gpui::WindowDecorations::Server
                    },
                ),
                focus: true,
                ..Default::default()
            };
            cx.spawn(async move |cx| {
                cx.open_window(options, move |window, cx| {
                    cx.new(|cx| {
                        ui::ThinkUtils::new(
                            window,
                            cx,
                            settings,
                            settings_error,
                            initial_view,
                            fan,
                            mcp_service,
                        )
                    })
                })
                .await
            })
            .detach_and_log_err(cx);
            ui::Track::global(cx);
            let _tray = tray::start(cx);
            cx.activate(true);
        });
}
