pub mod qr_canvas;
pub mod responsive;
pub mod text_input;
pub mod theme;
pub mod titlebar;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, ClipboardItem, Context, CursorStyle, Entity, ExternalPaths, FocusHandle, Focusable,
    KeyDownEvent, MouseButton, PathPromptOptions, Render, SharedString, Window, div, prelude::*,
    px,
};

use crate::network;
use crate::qr::{QrEcLevel, QrMatrix};
use crate::server::{ServerController, ServerStatus, ShareState, SharedFileSnapshot};
use crate::ui::qr_canvas::render_qr_canvas;
use crate::ui::responsive::LayoutMetrics;
use crate::ui::text_input::TextInput;
use crate::ui::theme::{AppThemeId, ThemePalette};
use crate::ui::titlebar::{render_custom_titlebar, wrap_client_frame};

/// Active top-level workspace mode inside the native desktop window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppTab {
    LinkAndText,
    FileStream,
}

/// How text/links are delivered when scanned by mobile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextDeliveryMode {
    DirectQr,
    LanPlainText,
}

/// Root native GPUI view coordinating Link/Text QR generation and Axum file streaming.
pub struct QrBridgeApp {
    focus_handle: FocusHandle,
    theme: AppThemeId,
    active_tab: AppTab,
    delivery_mode: TextDeliveryMode,
    ec_level: QrEcLevel,
    text_input: Entity<TextInput>,
    cached_qr: Option<QrMatrix>,
    qr_error: Option<String>,
    selected_file_token: Option<String>,
    default_force_download: bool,
    preferred_port: u16,
    lan_ips: Vec<String>,
    lan_ip_index: usize,
    status_notice: Option<(String, bool)>,
    share_state: Arc<ShareState>,
    server: Arc<ServerController>,
}

impl QrBridgeApp {
    pub fn new(
        cx: &mut Context<Self>,
        share_state: Arc<ShareState>,
        server: Arc<ServerController>,
        preferred_port: u16,
    ) -> Self {
        let initial_text = "https://gpui.rs/docs/".to_string();
        let theme = AppThemeId::Obsidian;
        let palette = theme.palette();
        let default_metrics = LayoutMetrics::from_size(gpui::size(px(1160.0), px(740.0)));
        let lan_ips = network::discover_lan_ips();

        let text_input = cx.new(|cx| {
            TextInput::new(
                cx,
                initial_text.clone(),
                "Paste or type a URL / text to send to mobile...",
                true,
                palette,
                default_metrics,
            )
        });

        let mut app = Self {
            focus_handle: cx.focus_handle(),
            theme,
            active_tab: AppTab::LinkAndText,
            delivery_mode: TextDeliveryMode::DirectQr,
            ec_level: QrEcLevel::Medium,
            text_input: text_input.clone(),
            cached_qr: None,
            qr_error: None,
            selected_file_token: None,
            default_force_download: false,
            preferred_port,
            lan_ips,
            lan_ip_index: 0,
            status_notice: None,
            share_state,
            server,
        };

        // Recompute QR whenever the native TextInput content mutates.
        let app_weak = cx.weak_entity();
        text_input.update(cx, |input, _| {
            input.set_on_change(move |_text, input_cx| {
                if let Some(app) = app_weak.upgrade() {
                    app.update(input_cx, |this, cx| {
                        this.active_tab = AppTab::LinkAndText;
                        this.recompute_qr(cx);
                    });
                }
            });
        });

        app.recompute_qr(cx);
        app.start_telemetry_poller(cx);
        app
    }

    fn start_telemetry_poller(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let keep_going = this
                    .update(cx, |app, cx| {
                        if app.server.is_running() {
                            cx.notify();
                        }
                    })
                    .is_ok();
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    fn active_lan_ip(&self) -> &str {
        self.lan_ips
            .get(self.lan_ip_index)
            .map(String::as_str)
            .unwrap_or("127.0.0.1")
    }

    fn active_port(&self) -> u16 {
        match self.server.status() {
            ServerStatus::Running { port, .. } => port,
            _ => self.preferred_port,
        }
    }

    fn set_notice(&mut self, msg: impl Into<String>, is_error: bool, cx: &mut Context<Self>) {
        self.status_notice = Some((msg.into(), is_error));
        cx.notify();
    }

    fn active_qr_target(&self, cx: &gpui::App) -> (String, &'static str) {
        match self.active_tab {
            AppTab::LinkAndText => {
                let text = self.text_input.read(cx).value().trim().to_string();
                match self.delivery_mode {
                    TextDeliveryMode::DirectQr => (text, "Direct QR Scan"),
                    TextDeliveryMode::LanPlainText => {
                        if text.is_empty() {
                            (String::new(), "LAN Plain Text (/t/...)")
                        } else if !self.server.is_running() {
                            (String::new(), "Axum Server Offline")
                        } else {
                            let token = self.share_state.upsert_active_text(text);
                            let url = network::text_stream_url(
                                self.active_lan_ip(),
                                self.active_port(),
                                &token,
                            );
                            (url, "Axum Plain Text Stream")
                        }
                    }
                }
            }
            AppTab::FileStream => {
                let files = self.share_state.list_files();
                let chosen = self
                    .selected_file_token
                    .as_ref()
                    .and_then(|tok| files.iter().find(|f| &f.token == tok))
                    .or_else(|| files.first());
                match chosen {
                    Some(file) if self.server.is_running() => {
                        let url = network::file_stream_url(
                            self.active_lan_ip(),
                            self.active_port(),
                            &file.token,
                            &file.file_name,
                            file.force_download,
                        );
                        (
                            url,
                            if file.force_download {
                                "Axum File Download"
                            } else {
                                "Axum Media / File Stream"
                            },
                        )
                    }
                    Some(_) => (String::new(), "Start Axum Server to Stream"),
                    None => (String::new(), "Add a File to Generate Stream QR"),
                }
            }
        }
    }

    fn recompute_qr(&mut self, cx: &mut Context<Self>) {
        let (target, _) = self.active_qr_target(cx);
        if target.is_empty() {
            self.cached_qr = None;
            self.qr_error = None;
            cx.notify();
            return;
        }

        match QrMatrix::generate(&target, self.ec_level) {
            Ok(matrix) => {
                self.cached_qr = Some(matrix);
                self.qr_error = None;
            }
            Err(err) => {
                self.cached_qr = None;
                self.qr_error = Some(err.to_string());
            }
        }
        cx.notify();
    }

    fn toggle_server(&mut self, cx: &mut Context<Self>) {
        if self.server.is_running() {
            self.server.stop();
            self.set_notice("Axum LAN streaming server stopped", false, cx);
        } else {
            match self.server.start(self.preferred_port) {
                Ok(ServerStatus::Running { port, .. }) => {
                    self.set_notice(
                        format!("Axum server live on http://{}:{port}", self.active_lan_ip()),
                        false,
                        cx,
                    );
                }
                Ok(_) => {}
                Err(err) => {
                    self.set_notice(format!("Failed to start Axum server: {err}"), true, cx);
                }
            }
        }
        self.recompute_qr(cx);
    }

    fn cycle_lan_ip(&mut self, cx: &mut Context<Self>) {
        self.lan_ips = network::discover_lan_ips();
        if !self.lan_ips.is_empty() {
            self.lan_ip_index = (self.lan_ip_index + 1) % self.lan_ips.len();
        }
        self.recompute_qr(cx);
        self.set_notice(
            format!("Active LAN interface set to {}", self.active_lan_ip()),
            false,
            cx,
        );
    }

    fn add_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let mut added_count = 0usize;
        let mut last_error = None;

        for path in paths {
            match self.share_state.add_file(path, self.default_force_download) {
                Ok(snap) => {
                    self.selected_file_token = Some(snap.token);
                    added_count += 1;
                }
                Err(err) => {
                    last_error = Some(err.to_string());
                }
            }
        }

        if added_count > 0 {
            self.active_tab = AppTab::FileStream;
            if !self.server.is_running() {
                let _ = self.server.start(self.preferred_port);
            }
            self.recompute_qr(cx);
            self.set_notice(
                format!("Added {added_count} file(s) to Axum LAN stream"),
                false,
                cx,
            );
        } else if let Some(err) = last_error {
            self.set_notice(err, true, cx);
        }
    }

    fn open_file_picker(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(SharedString::from("Select files to stream via Axum")),
        });

        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let _ = this.update(cx, |app, cx| {
                    app.add_paths(paths, cx);
                });
            }
        })
        .detach();
    }

    fn export_qr_svg(&mut self, cx: &mut Context<Self>) {
        let Some(matrix) = self.cached_qr.clone() else {
            self.set_notice("Nothing to export — generate a QR code first", true, cx);
            return;
        };
        let svg = matrix.to_svg(2);
        let dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let rx = cx.prompt_for_new_path(&dir, Some("qrcode.svg"));

        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(dest))) = rx.await {
                let write_res = std::fs::write(&dest, svg.as_bytes());
                let _ = this.update(cx, |app, cx| match write_res {
                    Ok(()) => app.set_notice(format!("Saved SVG to {}", dest.display()), false, cx),
                    Err(err) => app.set_notice(format!("Failed to save SVG: {err}"), true, cx),
                });
            }
        })
        .detach();
    }

    fn paste_from_clipboard(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
            self.text_input.update(cx, |input, cx| {
                input.set_value(text, cx);
            });
            self.active_tab = AppTab::LinkAndText;
            self.recompute_qr(cx);
            self.set_notice("Pasted clipboard into QR composer", false, cx);
        } else {
            self.set_notice("Clipboard does not contain plain text", true, cx);
        }
    }

    fn copy_qr_target(&mut self, cx: &mut Context<Self>) {
        let (target, _) = self.active_qr_target(cx);
        if target.is_empty() {
            self.set_notice("No active QR target to copy", true, cx);
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(target));
        self.set_notice("Copied QR target to desktop clipboard", false, cx);
    }

    fn handle_root_key_down(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &event.keystroke;
        if (ks.modifiers.control || ks.modifiers.platform) && ks.key.eq_ignore_ascii_case("t") {
            self.theme = self.theme.next();
            self.set_notice(format!("Theme: {}", self.theme.name()), false, cx);
            cx.stop_propagation();
        }
    }

    fn render_left_pane(&mut self, metrics: LayoutMetrics, cx: &mut Context<Self>) -> AnyElement {
        let p = self.theme.palette();

        div()
            .flex()
            .flex_col()
            .gap(metrics.gap)
            .when(!metrics.is_stacked, |el| el.flex_1().min_w(px(0.0)))
            // Mode Switcher Bar
            .child(
                div()
                    .w_full()
                    .p(px((4.0 * metrics.scale).round()))
                    .rounded(px(10.0))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .flex()
                    .flex_row()
                    .gap(px((4.0 * metrics.scale).round()))
                    .child(self.mode_tab_button(
                        "tab-link",
                        "Link & Text QR",
                        AppTab::LinkAndText,
                        metrics,
                        cx,
                    ))
                    .child(self.mode_tab_button(
                        "tab-files",
                        "File Stream (Axum)",
                        AppTab::FileStream,
                        metrics,
                        cx,
                    )),
            )
            // Active Mode Card
            .child(match self.active_tab {
                AppTab::LinkAndText => self.render_text_panel(metrics, cx),
                AppTab::FileStream => self.render_file_stream_panel(metrics, cx),
            })
            .into_any_element()
    }

    fn mode_tab_button(
        &self,
        id: &'static str,
        label: &'static str,
        tab: AppTab,
        metrics: LayoutMetrics,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.theme.palette();
        let active = self.active_tab == tab;
        div()
            .id(id)
            .flex_1()
            .cursor_pointer()
            .h(metrics.button_height)
            .rounded(px(7.0))
            .flex()
            .items_center()
            .justify_center()
            .bg(if active { p.accent } else { p.surface })
            .text_size(metrics.text_sm)
            .font_weight(if active {
                gpui::FontWeight::SEMIBOLD
            } else {
                gpui::FontWeight::MEDIUM
            })
            .text_color(if active { p.accent_fg } else { p.text_muted })
            .hover(|s| {
                if active {
                    s
                } else {
                    s.bg(p.hover).text_color(p.text)
                }
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.active_tab = tab;
                this.recompute_qr(cx);
            }))
            .child(label)
            .into_any_element()
    }

    fn render_text_panel(&mut self, metrics: LayoutMetrics, cx: &mut Context<Self>) -> AnyElement {
        let p = self.theme.palette();
        let char_count = self.text_input.read(cx).value().chars().count();
        let is_long = char_count > 240;

        div()
            .w_full()
            .p(metrics.card_pad)
            .rounded(px(12.0))
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .flex()
            .flex_col()
            .gap(metrics.gap)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(metrics.text_lg)
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(p.text)
                            .child("Link or Text to Copy on Mobile"),
                    )
                    .child(
                        div()
                            .text_size(metrics.text_xs)
                            .text_color(if is_long { p.warning } else { p.text_muted })
                            .child(format!("{char_count} chars")),
                    ),
            )
            .child(self.text_input.clone())
            // Action Row
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px((8.0 * metrics.scale).round()))
                    .child(action_pill(
                        "btn-paste",
                        "Paste Clipboard",
                        false,
                        p,
                        metrics,
                        cx.listener(|this, _, _, cx| this.paste_from_clipboard(cx)),
                    ))
                    .child(action_pill(
                        "btn-clear",
                        "Clear",
                        false,
                        p,
                        metrics,
                        cx.listener(|this, _, _, cx| {
                            this.text_input.update(cx, |input, cx| input.clear(cx));
                            this.recompute_qr(cx);
                        }),
                    ))
                    .child(action_pill(
                        "btn-export-svg",
                        "Export SVG",
                        false,
                        p,
                        metrics,
                        cx.listener(|this, _, _, cx| this.export_qr_svg(cx)),
                    )),
            )
            // Delivery Mode & EC Level
            .child(
                div()
                    .pt(px((6.0 * metrics.scale).round()))
                    .border_t_1()
                    .border_color(p.border)
                    .flex()
                    .flex_col()
                    .gap(px((10.0 * metrics.scale).round()))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(metrics.text_sm)
                                    .text_color(p.text_muted)
                                    .child("QR Delivery"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .gap(px(6.0))
                                    .child(action_pill(
                                        "delivery-direct",
                                        "Direct QR",
                                        self.delivery_mode == TextDeliveryMode::DirectQr,
                                        p,
                                        metrics,
                                        cx.listener(|this, _, _, cx| {
                                            this.delivery_mode = TextDeliveryMode::DirectQr;
                                            this.recompute_qr(cx);
                                        }),
                                    ))
                                    .child(action_pill(
                                        "delivery-lan",
                                        "Axum /t/ Stream",
                                        self.delivery_mode == TextDeliveryMode::LanPlainText,
                                        p,
                                        metrics,
                                        cx.listener(|this, _, _, cx| {
                                            this.delivery_mode = TextDeliveryMode::LanPlainText;
                                            if !this.server.is_running() {
                                                let _ = this.server.start(this.preferred_port);
                                            }
                                            this.recompute_qr(cx);
                                        }),
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(metrics.text_sm)
                                    .text_color(p.text_muted)
                                    .child("Error Correction"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .gap(px(6.0))
                                    .children(QrEcLevel::all().into_iter().enumerate().map(
                                        |(idx, ec)| {
                                            let selected = ec == self.ec_level;
                                            div()
                                                .id(("ec-btn", idx))
                                                .cursor_pointer()
                                                .px(px((10.0 * metrics.scale).round()))
                                                .h(px((30.0 * metrics.scale).round()))
                                                .rounded(px(7.0))
                                                .border_1()
                                                .border_color(if selected {
                                                    p.accent
                                                } else {
                                                    p.border
                                                })
                                                .bg(if selected {
                                                    p.accent
                                                } else {
                                                    p.surface_alt
                                                })
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .text_size(metrics.text_xs)
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(if selected {
                                                    p.accent_fg
                                                } else {
                                                    p.text
                                                })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.ec_level = ec;
                                                    this.recompute_qr(cx);
                                                }))
                                                .child(ec.short_label())
                                        },
                                    )),
                            ),
                    ),
            )
            .when(
                is_long && self.delivery_mode == TextDeliveryMode::DirectQr,
                |el| {
                    el.child(
                        div()
                            .p(px((10.0 * metrics.scale).round()))
                            .rounded(px(8.0))
                            .bg(p.surface_alt)
                            .border_1()
                            .border_color(p.warning)
                            .text_size(metrics.text_xs)
                            .text_color(p.warning)
                            .child("Long text makes a dense QR. Tip: switch to 'Axum /t/ Stream' for an ultra-fast tiny QR."),
                    )
                },
            )
            .into_any_element()
    }

    fn render_file_stream_panel(
        &mut self,
        metrics: LayoutMetrics,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.theme.palette();
        let files = self.share_state.list_files();
        let stats = self.share_state.stats();
        let events = self.share_state.recent_events();
        let server_running = self.server.is_running();
        let active_ip = self.active_lan_ip().to_string();
        let port = self.active_port();

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(metrics.gap)
            // Axum Server Control Card
            .child(
                div()
                    .w_full()
                    .p(metrics.card_pad)
                    .rounded(px(12.0))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .flex()
                    .flex_col()
                    .gap(px((10.0 * metrics.scale).round()))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(metrics.text_lg)
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(p.text)
                                            .child("Axum + Tokio Streaming Server"),
                                    )
                                    .child(
                                        div()
                                            .text_size(metrics.text_xs)
                                            .text_color(p.text_muted)
                                            .child(if server_running {
                                                format!(
                                                    "Listening: {}",
                                                    network::server_base_url(&active_ip, port)
                                                )
                                            } else {
                                                "Server stopped — click Start Server".to_string()
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .flex_wrap()
                                    .gap(px(6.0))
                                    .child(action_pill(
                                        "btn-toggle-server",
                                        if server_running {
                                            "Stop Server"
                                        } else {
                                            "Start Server"
                                        },
                                        server_running,
                                        p,
                                        metrics,
                                        cx.listener(|this, _, _, cx| this.toggle_server(cx)),
                                    ))
                                    .child(action_pill(
                                        "btn-cycle-ip",
                                        &format!("IP: {active_ip}"),
                                        false,
                                        p,
                                        metrics,
                                        cx.listener(|this, _, _, cx| this.cycle_lan_ip(cx)),
                                    )),
                            ),
                    )
                    // Telemetry Badges
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap(px(8.0))
                            .child(stat_chip(
                                "Active Streams",
                                &stats.active_streams.to_string(),
                                p,
                                metrics,
                            ))
                            .child(stat_chip(
                                "Downloads",
                                &stats.total_downloads.to_string(),
                                p,
                                metrics,
                            ))
                            .child(stat_chip(
                                "Streamed",
                                &network::format_bytes(stats.total_bytes_streamed),
                                p,
                                metrics,
                            )),
                    ),
            )
            // File Drop + Picker + Shared Files List
            .child(
                div()
                    .w_full()
                    .p(metrics.card_pad)
                    .rounded(px(12.0))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .flex()
                    .flex_col()
                    .gap(px((10.0 * metrics.scale).round()))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(metrics.text_base)
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(p.text)
                                    .child(format!("Shared Files ({})", files.len())),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .gap(px(6.0))
                                    .child(action_pill(
                                        "btn-default-disp",
                                        if self.default_force_download {
                                            "Default: Download"
                                        } else {
                                            "Default: Stream"
                                        },
                                        false,
                                        p,
                                        metrics,
                                        cx.listener(|this, _, _, cx| {
                                            this.default_force_download =
                                                !this.default_force_download;
                                            cx.notify();
                                        }),
                                    ))
                                    .child(action_pill(
                                        "btn-add-files",
                                        "+ Add Files",
                                        true,
                                        p,
                                        metrics,
                                        cx.listener(|this, _, _, cx| this.open_file_picker(cx)),
                                    )),
                            ),
                    )
                    // Drag & drop target
                    .child(
                        div()
                            .id("file-drop-zone")
                            .cursor_pointer()
                            .w_full()
                            .py(px((14.0 * metrics.scale).round()))
                            .px(px((12.0 * metrics.scale).round()))
                            .rounded(px(9.0))
                            .bg(p.surface_alt)
                            .border_1()
                            .border_dashed()
                            .border_color(p.accent)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(metrics.text_sm)
                            .text_color(p.text_muted)
                            .hover(|s| s.bg(p.hover).text_color(p.text))
                            .on_click(cx.listener(|this, _, _, cx| this.open_file_picker(cx)))
                            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                                this.add_paths(paths.paths().to_vec(), cx);
                            }))
                            .child(
                                "Drop files here or click to pick files for HTTP range streaming",
                            ),
                    )
                    .child(self.render_files_list(&files, &active_ip, port, metrics, cx)),
            )
            // Recent Transfer Activity Feed
            .when(!events.is_empty(), |el| {
                el.child(
                    div()
                        .w_full()
                        .p(metrics.card_pad)
                        .rounded(px(12.0))
                        .bg(p.surface)
                        .border_1()
                        .border_color(p.border)
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(metrics.text_sm)
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(p.text)
                                .child("Live Axum Activity"),
                        )
                        .children(events.into_iter().take(4).enumerate().map(|(i, ev)| {
                            div()
                                .id(("ev-row", i))
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap(px(8.0))
                                .text_size(metrics.text_xs)
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(p.accent)
                                                .child(ev.kind),
                                        )
                                        .child(div().text_color(p.text).child(ev.target)),
                                )
                                .child(div().text_color(p.text_muted).child(ev.detail))
                        })),
                )
            })
            .into_any_element()
    }

    fn render_files_list(
        &self,
        files: &[SharedFileSnapshot],
        active_ip: &str,
        port: u16,
        metrics: LayoutMetrics,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.theme.palette();
        if files.is_empty() {
            return div()
                .py(px((12.0 * metrics.scale).round()))
                .text_size(metrics.text_sm)
                .text_color(p.text_muted)
                .child("No files shared yet. Add any video, PDF, APK, archive, or image.")
                .into_any_element();
        }

        let selected_tok = self
            .selected_file_token
            .as_deref()
            .or_else(|| files.first().map(|f| f.token.as_str()));

        div()
            .id("shared-files-scroll")
            .w_full()
            .max_h(px((260.0 * metrics.scale).round()))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px((8.0 * metrics.scale).round()))
            .children(files.iter().enumerate().map(|(idx, file)| {
                let is_selected = Some(file.token.as_str()) == selected_tok;
                let tok_select = file.token.clone();
                let tok_disp = file.token.clone();
                let tok_remove = file.token.clone();
                let url = network::file_stream_url(
                    active_ip,
                    port,
                    &file.token,
                    &file.file_name,
                    file.force_download,
                );

                div()
                    .id(("file-card", idx))
                    .cursor_pointer()
                    .w_full()
                    .p(px((10.0 * metrics.scale).round()))
                    .rounded(px(9.0))
                    .bg(if is_selected {
                        p.accent_soft()
                    } else {
                        p.surface_alt.into()
                    })
                    .border_1()
                    .border_color(if is_selected { p.accent } else { p.border })
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_file_token = Some(tok_select.clone());
                        this.recompute_qr(cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .text_size(metrics.text_sm)
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(p.text)
                                    .child(file.file_name.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(small_badge_btn(
                                        ("file-disp", idx),
                                        if file.force_download { "DL" } else { "Stream" },
                                        p,
                                        metrics,
                                        cx.listener(move |this, _, _, cx| {
                                            this.share_state.toggle_file_disposition(&tok_disp);
                                            this.recompute_qr(cx);
                                        }),
                                    ))
                                    .child(small_badge_btn(
                                        ("file-copy", idx),
                                        "Copy",
                                        p,
                                        metrics,
                                        cx.listener(move |this, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                url.clone(),
                                            ));
                                            this.set_notice(
                                                "Copied Axum file stream URL",
                                                false,
                                                cx,
                                            );
                                        }),
                                    ))
                                    .child(
                                        div()
                                            .id(("file-revoke", idx))
                                            .cursor_pointer()
                                            .px(px(7.0))
                                            .py(px(3.0))
                                            .rounded(px(5.0))
                                            .bg(p.danger_soft())
                                            .text_size(metrics.text_xs)
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(p.danger)
                                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                cx.stop_propagation();
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.share_state.remove_file(&tok_remove);
                                                if this.selected_file_token.as_deref()
                                                    == Some(tok_remove.as_str())
                                                {
                                                    this.selected_file_token = None;
                                                }
                                                this.recompute_qr(cx);
                                            }))
                                            .child("×"),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap(px(10.0))
                            .text_size(metrics.text_xs)
                            .text_color(p.text_muted)
                            .child(network::format_bytes(file.size_bytes))
                            .child(file.mime_type.clone())
                            .child(format!("{} fetches", file.downloads))
                            .child(format!(
                                "{} sent",
                                network::format_bytes(file.bytes_streamed)
                            ))
                            .when(file.active_streams > 0, |el| {
                                el.child(
                                    div()
                                        .text_color(p.success)
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .child(format!("{} live", file.active_streams)),
                                )
                            }),
                    )
            }))
            .into_any_element()
    }

    fn render_qr_stage(&self, metrics: LayoutMetrics, cx: &mut Context<Self>) -> AnyElement {
        let p = self.theme.palette();
        let (target, badge_label) = self.active_qr_target(cx);
        let stage_width = if metrics.is_stacked {
            None
        } else {
            let qr_f: f32 = metrics.qr_size.into();
            let pad_f: f32 = metrics.card_pad.into();
            Some(px(qr_f + pad_f * 2.0 + 36.0))
        };

        div()
            .when_some(stage_width, |el, w| el.w(w))
            .when(metrics.is_stacked, |el| el.w_full())
            .p(metrics.card_pad)
            .rounded(px(12.0))
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .flex()
            .flex_col()
            .items_center()
            .gap(metrics.gap)
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .px(px((9.0 * metrics.scale).round()))
                            .py(px((4.0 * metrics.scale).round()))
                            .rounded(px(999.0))
                            .bg(p.accent_soft())
                            .text_size(metrics.text_xs)
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(p.accent)
                            .child(badge_label),
                    )
                    .child(
                        div()
                            .text_size(metrics.text_xs)
                            .text_color(p.text_muted)
                            .child(self.cached_qr.as_ref().map_or_else(
                                || "No QR".to_string(),
                                |m| {
                                    format!(
                                        "{}x{} · EC {}",
                                        m.width,
                                        m.width,
                                        m.ec_level.description()
                                    )
                                },
                            )),
                    ),
            )
            .child(
                div()
                    .p(px((10.0 * metrics.scale).round()))
                    .rounded(px(12.0))
                    .bg(p.qr_plate)
                    .border_1()
                    .border_color(p.border)
                    .child(render_qr_canvas(self.cached_qr.clone(), metrics.qr_size, p)),
            )
            .when_some(self.qr_error.clone(), |el, err| {
                el.child(
                    div()
                        .w_full()
                        .p(px(8.0))
                        .rounded(px(8.0))
                        .bg(p.danger_soft())
                        .text_size(metrics.text_xs)
                        .text_color(p.danger)
                        .child(err),
                )
            })
            .child(
                div()
                    .w_full()
                    .p(px((10.0 * metrics.scale).round()))
                    .rounded(px(8.0))
                    .bg(p.surface_alt)
                    .border_1()
                    .border_color(p.border)
                    .text_size(metrics.text_xs)
                    .text_color(if target.is_empty() {
                        p.text_muted
                    } else {
                        p.text
                    })
                    .child(if target.is_empty() {
                        "Enter a link/text or share a file to generate a scannable QR code"
                            .to_string()
                    } else {
                        target
                    }),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id("btn-copy-qr-target")
                            .flex_1()
                            .cursor_pointer()
                            .h(metrics.button_height)
                            .rounded(px(8.0))
                            .bg(p.accent)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(metrics.text_sm)
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(p.accent_fg)
                            .on_click(cx.listener(|this, _, _, cx| this.copy_qr_target(cx)))
                            .child("Copy Target"),
                    )
                    .child(action_pill(
                        "btn-theme-next",
                        self.theme.name(),
                        false,
                        p,
                        metrics,
                        cx.listener(|this, _, _, cx| {
                            this.theme = this.theme.next();
                            this.set_notice(format!("Theme: {}", this.theme.name()), false, cx);
                        }),
                    )),
            )
            .into_any_element()
    }
}

impl Focusable for QrBridgeApp {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for QrBridgeApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let metrics = LayoutMetrics::from_size(window.viewport_size());
        let palette = self.theme.palette();

        // Keep child TextInput synced with the active theme & display scale.
        self.text_input.update(cx, |input, _| {
            input.update_appearance(palette, metrics);
        });

        let server_status = self.server.status();
        let titlebar = render_custom_titlebar(
            window,
            cx,
            palette,
            metrics,
            self.theme,
            &server_status,
            |this, next_theme, _, cx| {
                this.theme = next_theme;
                this.set_notice(format!("Theme: {}", next_theme.name()), false, cx);
            },
            |this, _, cx| {
                this.toggle_server(cx);
            },
        );

        let left_pane = self.render_left_pane(metrics, cx);
        let qr_stage = self.render_qr_stage(metrics, cx);
        let notice = self.status_notice.clone();

        let workspace = div()
            .id("workspace-scroll")
            .flex_1()
            .w_full()
            .overflow_y_scroll()
            .cursor(CursorStyle::Arrow)
            .p(metrics.outer_pad)
            .flex()
            .flex_col()
            .items_center()
            .gap(metrics.gap)
            .child(
                div()
                    .w_full()
                    .max_w(metrics.max_content_width)
                    .flex()
                    .when(metrics.is_stacked, |el| el.flex_col())
                    .when(!metrics.is_stacked, |el| el.flex_row().items_start())
                    .gap(metrics.gap)
                    .child(left_pane)
                    .child(qr_stage),
            )
            .when_some(notice, |el, (msg, is_err)| {
                el.child(
                    div()
                        .w_full()
                        .max_w(metrics.max_content_width)
                        .px(px((12.0 * metrics.scale).round()))
                        .py(px((8.0 * metrics.scale).round()))
                        .rounded(px(8.0))
                        .bg(if is_err {
                            palette.danger_soft()
                        } else {
                            palette.success_soft()
                        })
                        .border_1()
                        .border_color(if is_err {
                            palette.danger
                        } else {
                            palette.success
                        })
                        .text_size(metrics.text_xs)
                        .text_color(if is_err {
                            palette.danger
                        } else {
                            palette.success
                        })
                        .child(msg),
                )
            });

        let root_content = div()
            .id("qr-bridge-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_root_key_down))
            .size_full()
            .flex()
            .flex_col()
            .child(titlebar)
            .child(workspace);

        wrap_client_frame(window, palette, root_content)
    }
}

fn action_pill(
    id: &'static str,
    label: &str,
    primary: bool,
    palette: ThemePalette,
    metrics: LayoutMetrics,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .cursor_pointer()
        .h(metrics.button_height)
        .px(px((12.0 * metrics.scale).round()))
        .rounded(px(8.0))
        .border_1()
        .border_color(if primary {
            palette.accent
        } else {
            palette.border
        })
        .bg(if primary {
            palette.accent
        } else {
            palette.surface_alt
        })
        .flex()
        .items_center()
        .justify_center()
        .text_size(metrics.text_xs)
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(if primary {
            palette.accent_fg
        } else {
            palette.text
        })
        .hover(|s| if primary { s } else { s.bg(palette.hover) })
        .on_click(on_click)
        .child(label.to_string())
        .into_any_element()
}

fn small_badge_btn(
    id: (&'static str, usize),
    label: &'static str,
    palette: ThemePalette,
    metrics: LayoutMetrics,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .cursor_pointer()
        .px(px((8.0 * metrics.scale).round()))
        .py(px((3.0 * metrics.scale).round()))
        .rounded(px(5.0))
        .bg(palette.surface)
        .border_1()
        .border_color(palette.border)
        .text_size(metrics.text_xs)
        .text_color(palette.text)
        .hover(|s| s.bg(palette.hover))
        .on_mouse_down(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .on_click(on_click)
        .child(label)
        .into_any_element()
}

fn stat_chip(
    label: &'static str,
    value: &str,
    palette: ThemePalette,
    metrics: LayoutMetrics,
) -> AnyElement {
    div()
        .px(px((10.0 * metrics.scale).round()))
        .py(px((6.0 * metrics.scale).round()))
        .rounded(px(8.0))
        .bg(palette.surface_alt)
        .border_1()
        .border_color(palette.border)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(
            div()
                .text_size(metrics.text_xs)
                .text_color(palette.text_muted)
                .child(label),
        )
        .child(
            div()
                .text_size(metrics.text_xs)
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(palette.text)
                .child(value.to_string()),
        )
        .into_any_element()
}
