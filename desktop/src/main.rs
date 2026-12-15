#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod network;
mod qr;
mod server;
mod ui;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, bail};
use gpui::{
    App, AppContext, Bounds, QuitMode, TaskExt, WindowBackgroundAppearance, WindowBounds,
    WindowDecorations, WindowOptions, px, size,
};

use crate::server::{ServerController, ServerStatus, ShareState};
use crate::ui::QrBridgeApp;

const APP_ID: &str = "com.ahmedtrooper.qrgenerator";
const EMBEDDED_ICON_PNG: &[u8] = include_bytes!("../assets/icons/qrgenerator-256.png");

fn load_window_icon() -> Option<Arc<image::RgbaImage>> {
    image::load_from_memory_with_format(EMBEDDED_ICON_PNG, image::ImageFormat::Png)
        .ok()
        .map(|img| Arc::new(img.into_rgba8()))
}

struct CliOptions {
    headless: bool,
    smoke_test: bool,
    port: u16,
    share_files: Vec<PathBuf>,
    share_texts: Vec<String>,
}

fn parse_cli_args() -> anyhow::Result<CliOptions> {
    let mut opts = CliOptions {
        headless: false,
        smoke_test: false,
        port: 7878,
        share_files: Vec::new(),
        share_texts: Vec::new(),
    };

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--headless" => opts.headless = true,
            "--smoke-test" => opts.smoke_test = true,
            "--port" => {
                let raw = args.next().context("--port requires a numeric port")?;
                opts.port = raw.parse().context("Invalid --port value")?;
            }
            "--share-file" => {
                let raw = args.next().context("--share-file requires a file path")?;
                opts.share_files.push(PathBuf::from(raw));
            }
            "--share-text" => {
                let raw = args.next().context("--share-text requires text")?;
                opts.share_texts.push(raw);
            }
            "--help" | "-h" => {
                println!(
                    "QRGenerator — Native GPUI Desktop + Axum LAN File Streamer\n\
                     Usage:\n  qrgenerator [--port PORT]\n  qrgenerator --headless [--port PORT] [--share-file PATH] [--share-text TEXT]\n  qrgenerator --smoke-test"
                );
                std::process::exit(0);
            }
            other => bail!("Unknown argument: {other}"),
        }
    }

    Ok(opts)
}

fn run_headless(opts: &CliOptions) -> anyhow::Result<()> {
    let state = Arc::new(ShareState::new());
    let controller = ServerController::new(Arc::clone(&state));
    let status = controller.start(opts.port)?;
    let port = match status {
        ServerStatus::Running { port, .. } => port,
        other => bail!("Unexpected server status: {other:?}"),
    };
    let lan_ip = network::primary_lan_ip();
    println!("AXUM_BASE_URL={}", network::server_base_url(&lan_ip, port));
    println!(
        "AXUM_LOCAL_URL={}",
        network::server_base_url("127.0.0.1", port)
    );

    for path in &opts.share_files {
        let snap = state.add_file(path.clone(), false)?;
        println!(
            "FILE_TOKEN={} FILE_URL={}",
            snap.token,
            network::file_stream_url(&lan_ip, port, &snap.token, &snap.file_name, false)
        );
    }
    for text in &opts.share_texts {
        let token = state.upsert_active_text(text.clone());
        println!(
            "TEXT_TOKEN={} TEXT_URL={}",
            token,
            network::text_stream_url(&lan_ip, port, &token)
        );
    }

    let stop = Arc::new(AtomicBool::new(false));
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    rt.block_on(async {
        let _ = tokio::signal::ctrl_c().await;
        stop.store(true, Ordering::SeqCst);
    });

    controller.stop();
    Ok(())
}

fn run_smoke_test() -> anyhow::Result<()> {
    let state = Arc::new(ShareState::new());
    let server = Arc::new(ServerController::new(Arc::clone(&state)));
    let outcome: Rc<RefCell<Option<anyhow::Result<()>>>> = Rc::new(RefCell::new(None));

    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run({
            let outcome = outcome.clone();
            let state = Arc::clone(&state);
            let server = Arc::clone(&server);
            move |cx: &mut App| {
                let bounds = Bounds::centered(None, size(px(960.0), px(640.0)), cx);
                let frame_outcome = outcome.clone();
                let opening = cx.open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        titlebar: None,
                        app_owns_titlebar_drag: true,
                        app_id: Some(APP_ID.to_string()),
                        icon: load_window_icon(),
                        window_decorations: Some(WindowDecorations::Client),
                        window_background: WindowBackgroundAppearance::Opaque,
                        ..Default::default()
                    },
                    move |window, cx| {
                        let view = cx.new(|cx| {
                            QrBridgeApp::new(cx, Arc::clone(&state), Arc::clone(&server), 0)
                        });
                        let view_for_frame = view.clone();
                        window.on_next_frame(move |window, cx| {
                            // Exercise TextInput -> EventEmitter -> recompute_qr during live frame loop.
                            view_for_frame.update(cx, |app, cx| {
                                app.smoke_mutate_text("https://gpui.rs/docs/updated", cx);
                            });
                            window.on_next_frame(move |window, _| {
                                *frame_outcome.borrow_mut() = Some(Ok(()));
                                window.remove_window();
                            });
                        });
                        view
                    },
                );

                cx.spawn(async move |cx| {
                    if let Err(err) = opening.await.context("Failed to open GPUI smoke window") {
                        *outcome.borrow_mut() = Some(Err(err));
                        cx.update(|cx| cx.quit());
                    }
                })
                .detach();
            }
        });

    server.stop();
    outcome
        .borrow_mut()
        .take()
        .context("GPUI smoke test exited before painting two frames")??;
    println!("GPUI frameless window smoke test passed (2 frames rendered cleanly)");
    Ok(())
}

fn run_desktop(opts: CliOptions) -> anyhow::Result<()> {
    let share_state = Arc::new(ShareState::new());
    for path in opts.share_files {
        let _ = share_state.add_file(path, false);
    }

    let server = Arc::new(ServerController::new(Arc::clone(&share_state)));
    let _ = server.start(opts.port);

    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run({
            let share_state = Arc::clone(&share_state);
            let server = Arc::clone(&server);
            let preferred_port = opts.port;
            move |cx: &mut App| {
                let bounds = Bounds::centered(None, size(px(1160.0), px(740.0)), cx);
                let options = WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(360.0), px(520.0))),
                    titlebar: None,
                    app_owns_titlebar_drag: true,
                    app_id: Some(APP_ID.to_string()),
                    icon: load_window_icon(),
                    window_decorations: Some(WindowDecorations::Client),
                    window_background: WindowBackgroundAppearance::Opaque,
                    ..Default::default()
                };

                cx.open_window(options, move |_window, cx| {
                    cx.new(|cx| {
                        QrBridgeApp::new(
                            cx,
                            Arc::clone(&share_state),
                            Arc::clone(&server),
                            preferred_port,
                        )
                    })
                })
                .detach_and_log_err(cx);
            }
        });

    server.stop();
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let opts = parse_cli_args()?;
    if opts.smoke_test {
        run_smoke_test()
    } else if opts.headless {
        run_headless(&opts)
    } else {
        run_desktop(opts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_icon_decodes_as_256x256_rgba() {
        let icon = load_window_icon().expect("embedded icon PNG should decode");
        assert_eq!(icon.width(), 256);
        assert_eq!(icon.height(), 256);
    }
}
