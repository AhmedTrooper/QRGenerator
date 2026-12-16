pub mod components;
pub mod icons;
pub mod qr_canvas;
pub mod responsive;
pub mod text_input;
pub mod theme;
pub mod titlebar;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, ClipboardItem, Context, CursorStyle, ElementId,
    Entity, ExternalPaths, FocusHandle, Focusable, KeyDownEvent, MouseButton, PathPromptOptions,
    Render, SharedString, Subscription, Window, div, ease_in_out, prelude::*, pulsating_between,
    px,
};

use crate::network;
use crate::qr::{QrEcLevel, QrMatrix};
use crate::server::{ServerController, ServerStatus, ShareState, SharedFileSnapshot};
use crate::ui::components::{
    ButtonSize, ButtonVariant, shadcn_badge, shadcn_card, shadcn_icon_button,
    shadcn_icon_label_button, shadcn_tooltip,
};
use crate::ui::icons::{LucideIcon, lucide_icon};
use crate::ui::qr_canvas::render_qr_canvas;
use crate::ui::responsive::LayoutMetrics;
use crate::ui::text_input::{TextInput, TextInputEvent};
use crate::ui::theme::{AppThemeId, ButtonRadius, ThemePalette};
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
    button_radius: ButtonRadius,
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
    tab_anim_seq: u64,
    qr_anim_seq: u64,
    notice_anim_seq: u64,
    _subscriptions: Vec<Subscription>,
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
        let theme = AppThemeId::ZincDark;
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
            button_radius: ButtonRadius::Rounded,
            active_tab: AppTab::LinkAndText,
            delivery_mode: TextDeliveryMode::DirectQr,
            ec_level: QrEcLevel::Medium,
            text_input: text_input.clone(),
            cached_qr: None,
            qr_error: None,
            selected_file_token: None,
            default_force_download: true,
            preferred_port,
            lan_ips,
            lan_ip_index: 0,
            status_notice: None,
            tab_anim_seq: 1,
            qr_anim_seq: 1,
            notice_anim_seq: 0,
            _subscriptions: Vec::new(),
            share_state,
            server,
        };

        // Subscribe via GPUI's deferred EventEmitter queue so TextInput never re-enters itself.
        let text_sub = cx.subscribe(&text_input, |this, _input, event: &TextInputEvent, cx| {
            let TextInputEvent::Changed = event;
            this.active_tab = AppTab::LinkAndText;
            this.recompute_qr(cx);
        });
        app._subscriptions.push(text_sub);

        app.recompute_qr(cx);
        app.start_telemetry_poller(cx);
        app
    }

    pub fn smoke_mutate_text(&mut self, next: &str, cx: &mut Context<Self>) {
        self.text_input.update(cx, |input, cx| {
            input.set_value(next.to_string(), cx);
        });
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
        self.notice_anim_seq = self.notice_anim_seq.wrapping_add(1);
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
        let prev_payload = self
            .cached_qr
            .as_ref()
            .map(|m| (m.payload.clone(), m.ec_level));

        if target.is_empty() {
            self.cached_qr = None;
            self.qr_error = None;
            cx.notify();
            return;
        }

        match QrMatrix::generate(&target, self.ec_level) {
            Ok(matrix) => {
                let changed =
                    prev_payload.as_ref() != Some(&(matrix.payload.clone(), matrix.ec_level));
                self.cached_qr = Some(matrix);
                self.qr_error = None;
                if changed {
                    self.qr_anim_seq = self.qr_anim_seq.wrapping_add(1);
                }
            }
            Err(err) => {
                self.cached_qr = None;
                self.qr_error = Some(err.to_string());
            }
        }
        cx.notify();
    }

    fn switch_tab(&mut self, tab: AppTab, cx: &mut Context<Self>) {
        if self.active_tab != tab {
            self.active_tab = tab;
            self.tab_anim_seq = self.tab_anim_seq.wrapping_add(1);
            self.recompute_qr(cx);
        }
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
            match self.share_state.add_path(path, self.default_force_download) {
                Ok(snaps) => {
                    if let Some(last) = snaps.last() {
                        self.selected_file_token = Some(last.token.clone());
                    }
                    added_count += snaps.len();
                }
                Err(err) => {
                    last_error = Some(err.to_string());
                }
            }
        }

        if added_count > 0 {
            if self.active_tab != AppTab::FileStream {
                self.active_tab = AppTab::FileStream;
                self.tab_anim_seq = self.tab_anim_seq.wrapping_add(1);
            }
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

    fn paste_file_paths_from_clipboard(&mut self, cx: &mut Context<Self>) {
        let Some(raw) = cx.read_from_clipboard().and_then(|c| c.text()) else {
            self.set_notice("Clipboard has no file path or file:// URI", true, cx);
            return;
        };
        let paths = network::parse_clipboard_paths(&raw);
        if paths.is_empty() {
            self.set_notice(
                "No existing file or folder found in clipboard text",
                true,
                cx,
            );
            return;
        }
        self.add_paths(paths, cx);
    }

    fn open_file_picker(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(SharedString::from("Share")),
        });

        cx.spawn(async move |this, cx| match rx.await {
            Ok(Ok(Some(paths))) => {
                let _ = this.update(cx, |app, cx| {
                    app.add_paths(paths, cx);
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |app, cx| {
                    app.set_notice(
                        format!("File picker error: {err} (try Drag & Drop or Paste Path)"),
                        true,
                        cx,
                    );
                });
            }
            Ok(Ok(None)) | Err(_) => {}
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
            self.switch_tab(AppTab::LinkAndText, cx);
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
        let r = self.button_radius;

        let active_panel = match self.active_tab {
            AppTab::LinkAndText => self.render_text_panel(metrics, cx),
            AppTab::FileStream => self.render_file_stream_panel(metrics, cx),
        };

        let animated_panel = div()
            .id(ElementId::NamedInteger(
                SharedString::from("tab-panel-motion"),
                self.tab_anim_seq,
            ))
            .w_full()
            .child(active_panel)
            .with_animation(
                ElementId::NamedInteger(SharedString::from("tab-panel-anim"), self.tab_anim_seq),
                Animation::new(Duration::from_millis(190)).with_easing(ease_in_out),
                |el, delta| el.opacity(0.55 + 0.45 * delta).mt(px((1.0 - delta) * 7.0)),
            );

        div()
            .flex()
            .flex_col()
            .gap(metrics.gap)
            .when(!metrics.is_stacked, |el| el.flex_1().min_w(px(0.0)))
            // shadcn <TabsList> segmented switcher
            .child(
                div()
                    .w_full()
                    .p(px((4.0 * metrics.scale).round()))
                    .rounded(r.card_px(metrics.scale))
                    .bg(p.muted)
                    .border_1()
                    .border_color(p.border)
                    .flex()
                    .flex_row()
                    .gap(px((4.0 * metrics.scale).round()))
                    .child(self.mode_tab_button(
                        "tab-link",
                        LucideIcon::Link2,
                        AppTab::LinkAndText,
                        metrics,
                        cx,
                    ))
                    .child(self.mode_tab_button(
                        "tab-files",
                        LucideIcon::Radio,
                        AppTab::FileStream,
                        metrics,
                        cx,
                    )),
            )
            // Animated Active Panel
            .child(animated_panel)
            .into_any_element()
    }

    fn mode_tab_button(
        &self,
        id: &'static str,
        icon: LucideIcon,
        tab: AppTab,
        metrics: LayoutMetrics,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.theme.palette();
        let active = self.active_tab == tab;
        let radius = self.button_radius.button_px(metrics.scale);

        div()
            .id(id)
            .flex_1()
            .cursor_pointer()
            .h(metrics.button_height)
            .rounded(radius)
            .flex()
            .items_center()
            .justify_center()
            .bg(if active {
                p.card
            } else {
                gpui::transparent_black().into()
            })
            .when(active, |el| {
                el.border_1()
                    .border_color(p.border)
                    .shadow(p.button_shadow())
            })
            .text_color(if active { p.text } else { p.text_muted })
            .hover(|s| {
                if active {
                    s
                } else {
                    s.bg(p.secondary_hover).text_color(p.text)
                }
            })
            .active(|s| s.opacity(0.82))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.switch_tab(tab, cx);
            }))
            .tooltip(shadcn_tooltip(
                match tab {
                    AppTab::LinkAndText => "Link & Text QR — generate QR codes for URLs and text",
                    AppTab::FileStream => "File Stream (Axum) — share local files over Wi-Fi",
                },
                None,
                p,
                metrics,
            ))
            .child(lucide_icon(
                icon,
                px((17.0 * metrics.scale).round()),
                if active { p.text } else { p.text_muted },
            ))
            .into_any_element()
    }

    fn render_text_panel(&mut self, metrics: LayoutMetrics, cx: &mut Context<Self>) -> AnyElement {
        let p = self.theme.palette();
        let r = self.button_radius;
        let char_count = self.text_input.read(cx).value().chars().count();
        let is_empty = char_count == 0;
        let is_long = char_count > 240;
        let has_qr = self.cached_qr.is_some();

        shadcn_card(p, metrics, r)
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
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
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
                                    .text_color(p.text_muted)
                                    .child("Type or paste any URL or snippet to encode instantly"),
                            ),
                    )
                    .child(shadcn_badge(
                        format!("{char_count} chars"),
                        p,
                        metrics,
                        is_long,
                    )),
            )
            .child(self.text_input.clone())
            // Action Row with shadcn Button variants + disabled not-allowed cursors
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px((8.0 * metrics.scale).round()))
                    .child(
                        shadcn_icon_button(
                            "btn-paste",
                            LucideIcon::ClipboardPaste,
                            ButtonVariant::Secondary,
                            ButtonSize::Default,
                            r,
                            false,
                            p,
                            metrics,
                            cx.listener(|this, _, _, cx| this.paste_from_clipboard(cx)),
                        )
                        .tooltip(shadcn_tooltip(
                            "Paste clipboard — replace input with clipboard text",
                            None,
                            p,
                            metrics,
                        )),
                    )
                    .child(
                        shadcn_icon_button(
                            "btn-clear",
                            LucideIcon::X,
                            ButtonVariant::Ghost,
                            ButtonSize::Default,
                            r,
                            is_empty,
                            p,
                            metrics,
                            cx.listener(|this, _, _, cx| {
                                this.text_input.update(cx, |input, cx| input.clear(cx));
                                this.recompute_qr(cx);
                            }),
                        )
                        .tooltip(shadcn_tooltip(
                            if is_empty {
                                "Input is already empty"
                            } else {
                                "Clear text composer"
                            },
                            None,
                            p,
                            metrics,
                        )),
                    )
                    .child(
                        shadcn_icon_button(
                            "btn-export-svg",
                            LucideIcon::Download,
                            ButtonVariant::Outline,
                            ButtonSize::Default,
                            r,
                            !has_qr,
                            p,
                            metrics,
                            cx.listener(|this, _, _, cx| this.export_qr_svg(cx)),
                        )
                        .tooltip(shadcn_tooltip(
                            if !has_qr {
                                "Generate a QR code first"
                            } else {
                                "Export SVG — save crisp vector QR code as .svg"
                            },
                            None,
                            p,
                            metrics,
                        )),
                    ),
            )
            // Delivery Mode & EC Level
            .child(
                div()
                    .pt(px((10.0 * metrics.scale).round()))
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
                                    .child(
                                        shadcn_icon_button(
                                            "delivery-direct",
                                            LucideIcon::QrCode,
                                            if self.delivery_mode == TextDeliveryMode::DirectQr {
                                                ButtonVariant::Primary
                                            } else {
                                                ButtonVariant::Outline
                                            },
                                            ButtonSize::Sm,
                                            r,
                                            false,
                                            p,
                                            metrics,
                                            cx.listener(|this, _, _, cx| {
                                                this.delivery_mode = TextDeliveryMode::DirectQr;
                                                this.recompute_qr(cx);
                                            }),
                                        )
                                        .tooltip(shadcn_tooltip(
                                            "Direct QR — encode text directly inside the QR code (works offline)",
                                            None,
                                            p,
                                            metrics,
                                        )),
                                    )
                                    .child(
                                        shadcn_icon_button(
                                            "delivery-lan",
                                            LucideIcon::Radio,
                                            if self.delivery_mode == TextDeliveryMode::LanPlainText {
                                                ButtonVariant::Primary
                                            } else {
                                                ButtonVariant::Outline
                                            },
                                            ButtonSize::Sm,
                                            r,
                                            false,
                                            p,
                                            metrics,
                                            cx.listener(|this, _, _, cx| {
                                                this.delivery_mode = TextDeliveryMode::LanPlainText;
                                                if !this.server.is_running() {
                                                    let _ = this.server.start(this.preferred_port);
                                                }
                                                this.recompute_qr(cx);
                                            }),
                                        )
                                        .tooltip(shadcn_tooltip(
                                            "Axum /t/ Stream — host long text at HTTP /t/{token} for a compact QR",
                                            None,
                                            p,
                                            metrics,
                                        )),
                                    ),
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
                                                .px(px((11.0 * metrics.scale).round()))
                                                .h(px((28.0 * metrics.scale).round()))
                                                .rounded(r.button_px(metrics.scale))
                                                .border_1()
                                                .border_color(if selected {
                                                    p.primary
                                                } else {
                                                    p.border
                                                })
                                                .bg(if selected {
                                                    p.primary_gradient()
                                                } else {
                                                    p.card.into()
                                                })
                                                .shadow(p.button_shadow())
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .text_size(metrics.text_xs)
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(if selected {
                                                    p.primary_fg
                                                } else {
                                                    p.text
                                                })
                                                .hover(|s| {
                                                    if selected {
                                                        s.bg(p.primary_hover)
                                                    } else {
                                                        s.bg(p.muted)
                                                            .border_color(p.border_hover)
                                                    }
                                                })
                                                .active(|s| s.opacity(0.82))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.ec_level = ec;
                                                    this.recompute_qr(cx);
                                                }))
                                                .tooltip(shadcn_tooltip(
                                                    format!(
                                                        "Error correction {} — higher tolerates damage",
                                                        ec.description()
                                                    ),
                                                    None,
                                                    p,
                                                    metrics,
                                                ))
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
                            .rounded(r.button_px(metrics.scale))
                            .bg(p.muted)
                            .border_1()
                            .border_color(p.warning)
                            .text_size(metrics.text_xs)
                            .text_color(p.warning)
                            .child("Long text makes a dense QR. Tip: switch to 'Axum /t/ Stream' for an ultra-fast compact QR."),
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
        let r = self.button_radius;
        let files = self.share_state.list_files();
        let stats = self.share_state.stats();
        let events = self.share_state.recent_events();
        let server_running = self.server.is_running();
        let active_ip = self.active_lan_ip().to_string();
        let port = self.active_port();

        let live_beacon: AnyElement = if server_running {
            div()
                .id("server-card-pulse-dot")
                .w(px((8.0 * metrics.scale).round()))
                .h(px((8.0 * metrics.scale).round()))
                .rounded_full()
                .bg(p.success)
                .with_animation(
                    "server-card-pulse",
                    Animation::new(Duration::from_millis(1600))
                        .repeat()
                        .with_easing(pulsating_between(0.40, 1.0)),
                    |el, delta| el.opacity(delta),
                )
                .into_any_element()
        } else {
            div()
                .w(px((8.0 * metrics.scale).round()))
                .h(px((8.0 * metrics.scale).round()))
                .rounded_full()
                .bg(p.text_muted)
                .into_any_element()
        };

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(metrics.gap)
            // Axum Server Control Card
            .child(
                shadcn_card(p, metrics, r)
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
                                    .gap(px(3.0))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(7.0))
                                            .child(live_beacon)
                                            .child(
                                                div()
                                                    .text_size(metrics.text_lg)
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(p.text)
                                                    .child("Axum + Tokio Streaming Server"),
                                            ),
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
                                    )
                                    .when(server_running && active_ip != "127.0.0.1", |el| {
                                        el.child(
                                            div()
                                                .text_size(metrics.text_xs)
                                                .text_color(p.text_muted)
                                                .child(format!(
                                                    "Phone must be on the same Wi-Fi/LAN • allow TCP port {port} if a firewall (e.g. ufw) is active"
                                                )),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .flex_wrap()
                                    .gap(px(6.0))
                                    .child(
                                        shadcn_icon_button(
                                            "btn-toggle-server",
                                            LucideIcon::Power,
                                            if server_running {
                                                ButtonVariant::Destructive
                                            } else {
                                                ButtonVariant::Primary
                                            },
                                            ButtonSize::Sm,
                                            r,
                                            false,
                                            p,
                                            metrics,
                                            cx.listener(|this, _, _, cx| this.toggle_server(cx)),
                                        )
                                        .tooltip(shadcn_tooltip(
                                            if server_running {
                                                "Stop Server — stop Axum immediately (aborts active downloads)"
                                            } else {
                                                "Start Server — start Axum HTTP file server on LAN"
                                            },
                                            None,
                                            p,
                                            metrics,
                                        )),
                                    )
                                    .child(
                                        shadcn_icon_button(
                                            "btn-cycle-ip",
                                            LucideIcon::Wifi,
                                            ButtonVariant::Outline,
                                            ButtonSize::Sm,
                                            r,
                                            false,
                                            p,
                                            metrics,
                                            cx.listener(|this, _, _, cx| this.cycle_lan_ip(cx)),
                                        )
                                        .tooltip(shadcn_tooltip(
                                            format!(
                                                "Switch active LAN interface (current IP: {active_ip})"
                                            ),
                                            None,
                                            p,
                                            metrics,
                                        )),
                                    ),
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
                                "stat-active-streams",
                                LucideIcon::Radio,
                                "Active Streams — files currently streaming to devices",
                                &stats.active_streams.to_string(),
                                p,
                                metrics,
                                r,
                            ))
                            .child(stat_chip(
                                "stat-downloads",
                                LucideIcon::Download,
                                "Downloads — completed file fetches",
                                &stats.total_downloads.to_string(),
                                p,
                                metrics,
                                r,
                            ))
                            .child(stat_chip(
                                "stat-streamed",
                                LucideIcon::UploadCloud,
                                "Streamed — total bytes sent over Axum LAN",
                                &network::format_bytes(stats.total_bytes_streamed),
                                p,
                                metrics,
                                r,
                            )),
                    )
                    .when(active_ip == "127.0.0.1", |el| {
                        el.child(
                            div()
                                .p(px((10.0 * metrics.scale).round()))
                                .rounded(r.button_px(metrics.scale))
                                .bg(p.muted)
                                .border_1()
                                .border_color(p.warning)
                                .text_size(metrics.text_xs)
                                .text_color(p.warning)
                                .child("127.0.0.1 is reachable on this PC only. Connect to Wi-Fi/LAN or click 'IP: ...' so your phone can reach the server."),
                        )
                    }),
            )
            // File Drop + Picker + Shared Files List
            .child(
                shadcn_card(p, metrics, r)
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
                                    .child(
                                        shadcn_icon_button(
                                            "btn-default-disp",
                                            if self.default_force_download {
                                                LucideIcon::Download
                                            } else {
                                                LucideIcon::Play
                                            },
                                            ButtonVariant::Outline,
                                            ButtonSize::Sm,
                                            r,
                                            false,
                                            p,
                                            metrics,
                                            cx.listener(|this, _, _, cx| {
                                                this.default_force_download =
                                                    !this.default_force_download;
                                                cx.notify();
                                            }),
                                        )
                                        .tooltip(shadcn_tooltip(
                                            if self.default_force_download {
                                                "Default: Download — new files download directly to phone (?download=1); click to switch to inline stream"
                                            } else {
                                                "Default: Stream — new files open inline for media streaming; click to switch to download"
                                            },
                                            None,
                                            p,
                                            metrics,
                                        )),
                                    )
                                    .child(
                                        shadcn_icon_button(
                                            "btn-paste-paths",
                                            LucideIcon::ClipboardPaste,
                                            ButtonVariant::Secondary,
                                            ButtonSize::Sm,
                                            r,
                                            false,
                                            p,
                                            metrics,
                                            cx.listener(|this, _, _, cx| {
                                                this.paste_file_paths_from_clipboard(cx);
                                            }),
                                        )
                                        .tooltip(shadcn_tooltip(
                                            "Paste Path — share copied file paths or file:// URIs from clipboard",
                                            None,
                                            p,
                                            metrics,
                                        )),
                                    )
                                    .child(
                                        shadcn_icon_button(
                                            "btn-add-files",
                                            LucideIcon::FilePlus,
                                            ButtonVariant::Primary,
                                            ButtonSize::Sm,
                                            r,
                                            false,
                                            p,
                                            metrics,
                                            cx.listener(|this, _, _, cx| this.open_file_picker(cx)),
                                        )
                                        .tooltip(shadcn_tooltip(
                                            "Add Files — browse and select local files to share",
                                            None,
                                            p,
                                            metrics,
                                        )),
                                    ),
                            ),
                    )
                    // Drag & drop target with pointer + active press feel (drop handled window-wide)
                    .child(
                        div()
                            .id("file-drop-zone")
                            .cursor_pointer()
                            .w_full()
                            .py(px((14.0 * metrics.scale).round()))
                            .px(px((12.0 * metrics.scale).round()))
                            .rounded(r.button_px(metrics.scale))
                            .bg(p.muted)
                            .border_1()
                            .border_dashed()
                            .border_color(p.border_hover)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(metrics.text_sm)
                            .text_color(p.text_muted)
                            .hover(|s| {
                                s.bg(p.secondary_hover)
                                    .border_color(p.accent)
                                    .text_color(p.text)
                            })
                            .active(|s| s.opacity(0.84))
                            .on_click(cx.listener(|this, _, _, cx| this.open_file_picker(cx)))
                            .tooltip(shadcn_tooltip(
                                "Drop files or folders anywhere in this window, paste paths, or click to pick files",
                                None,
                                p,
                                metrics,
                            ))
                            .child(
                                lucide_icon(
                                    LucideIcon::UploadCloud,
                                    px((24.0 * metrics.scale).round()),
                                    p.text_muted,
                                )
                                .hover(|s| s.text_color(p.text)),
                            ),
                    )
                    .child(self.render_files_list(&files, &active_ip, port, metrics, cx)),
            )
            // Recent Transfer Activity Feed
            .when(!events.is_empty(), |el| {
                el.child(
                    shadcn_card(p, metrics, r)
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
        let r = self.button_radius;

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
                    .rounded(r.button_px(metrics.scale))
                    .bg(if is_selected {
                        p.accent_soft()
                    } else {
                        p.muted.into()
                    })
                    .border_1()
                    .border_color(if is_selected { p.accent } else { p.border })
                    .hover(|s| {
                        if is_selected {
                            s
                        } else {
                            s.bg(p.secondary_hover).border_color(p.border_hover)
                        }
                    })
                    .active(|s| s.opacity(0.88))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_file_token = Some(tok_select.clone());
                        this.recompute_qr(cx);
                    }))
                    .tooltip(shadcn_tooltip(
                        "Display scannable QR code for this file",
                        None,
                        p,
                        metrics,
                    ))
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
                                        if file.force_download {
                                            LucideIcon::Download
                                        } else {
                                            LucideIcon::Play
                                        },
                                        if file.force_download {
                                            "Direct download mode — click to switch to inline stream"
                                        } else {
                                            "Inline stream mode — click to switch to direct download"
                                        },
                                        p,
                                        metrics,
                                        r,
                                        cx.listener(move |this, _, _, cx| {
                                            this.share_state.toggle_file_disposition(&tok_disp);
                                            this.recompute_qr(cx);
                                        }),
                                    ))
                                    .child(small_badge_btn(
                                        ("file-copy", idx),
                                        LucideIcon::Copy,
                                        "Copy file download URL to clipboard",
                                        p,
                                        metrics,
                                        r,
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
                                            .px(px((6.0 * metrics.scale).round()))
                                            .py(px((4.0 * metrics.scale).round()))
                                            .rounded(r.button_px(metrics.scale))
                                            .bg(p.danger_soft())
                                            .border_1()
                                            .border_color(p.danger)
                                            .text_color(p.danger)
                                            .hover(|s| s.bg(p.danger).text_color(p.danger_fg))
                                            .active(|s| s.opacity(0.80))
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
                                            .tooltip(shadcn_tooltip(
                                                "Stop sharing this file and revoke its QR link",
                                                None,
                                                p,
                                                metrics,
                                            ))
                                            .child(
                                                lucide_icon(
                                                    LucideIcon::Trash2,
                                                    px((13.0 * metrics.scale).round()),
                                                    p.danger,
                                                )
                                                .hover(|s| s.text_color(p.danger_fg)),
                                            ),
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
        let r = self.button_radius;
        let (target, badge_label) = self.active_qr_target(cx);
        let has_target = !target.is_empty();
        let stage_width = if metrics.is_stacked {
            None
        } else {
            let qr_f: f32 = metrics.qr_size.into();
            let pad_f: f32 = metrics.card_pad.into();
            Some(px(qr_f + pad_f * 2.0 + 36.0))
        };

        let animated_plate = div()
            .id(ElementId::NamedInteger(
                SharedString::from("qr-plate-wrap"),
                self.qr_anim_seq,
            ))
            .p(px((10.0 * metrics.scale).round()))
            .rounded(r.card_px(metrics.scale))
            .bg(p.qr_plate)
            .border_1()
            .border_color(p.border)
            .shadow(p.card_shadow())
            .child(render_qr_canvas(self.cached_qr.clone(), metrics.qr_size, p))
            .with_animation(
                ElementId::NamedInteger(SharedString::from("qr-plate-anim"), self.qr_anim_seq),
                Animation::new(Duration::from_millis(220)).with_easing(ease_in_out),
                |el, delta| el.opacity(0.60 + 0.40 * delta).mt(px((1.0 - delta) * 6.0)),
            );

        shadcn_card(p, metrics, r)
            .when_some(stage_width, |el, w| el.w(w))
            .when(metrics.is_stacked, |el| el.w_full())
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
                    .child(shadcn_badge(badge_label, p, metrics, true))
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
            .child(animated_plate)
            .when_some(self.qr_error.clone(), |el, err| {
                el.child(
                    div()
                        .w_full()
                        .p(px(8.0))
                        .rounded(r.button_px(metrics.scale))
                        .bg(p.danger_soft())
                        .border_1()
                        .border_color(p.danger)
                        .text_size(metrics.text_xs)
                        .text_color(p.danger)
                        .child(err),
                )
            })
            // 1-click copyable payload readout box
            .child(
                div()
                    .id("qr-target-preview")
                    .w_full()
                    .p(px((10.0 * metrics.scale).round()))
                    .rounded(r.button_px(metrics.scale))
                    .bg(p.muted)
                    .border_1()
                    .border_color(p.border)
                    .when(has_target, |el| {
                        el.cursor_pointer()
                            .hover(|s| s.bg(p.secondary_hover).border_color(p.border_hover))
                            .active(|s| s.opacity(0.84))
                            .on_click(cx.listener(|this, _, _, cx| this.copy_qr_target(cx)))
                            .tooltip(shadcn_tooltip(
                                "Click to copy active QR target to clipboard",
                                None,
                                p,
                                metrics,
                            ))
                    })
                    .when(!has_target, |el| el.cursor(CursorStyle::Arrow))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_size(metrics.text_xs)
                            .text_color(if has_target { p.text } else { p.text_muted })
                            .child(if !has_target {
                                "Enter a link/text or share a file to generate a scannable QR code"
                                    .to_string()
                            } else {
                                target
                            }),
                    )
                    .when(has_target, |el| {
                        el.child(lucide_icon(
                            LucideIcon::Copy,
                            px((13.0 * metrics.scale).round()),
                            p.text_muted,
                        ))
                    }),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(
                        shadcn_icon_label_button(
                            "btn-copy-qr-target",
                            LucideIcon::Copy,
                            "Copy Target",
                            ButtonVariant::Primary,
                            ButtonSize::Default,
                            r,
                            !has_target,
                            p,
                            metrics,
                            cx.listener(|this, _, _, cx| this.copy_qr_target(cx)),
                        )
                        .flex_1()
                        .tooltip(shadcn_tooltip(
                            if has_target {
                                "Copy active QR URL or text to clipboard"
                            } else {
                                "No active QR target to copy"
                            },
                            None,
                            p,
                            metrics,
                        )),
                    )
                    .child(
                        shadcn_icon_button(
                            "btn-radius-cycle",
                            LucideIcon::Squircle,
                            ButtonVariant::Outline,
                            ButtonSize::Default,
                            r,
                            false,
                            p,
                            metrics,
                            cx.listener(|this, _, _, cx| {
                                this.button_radius = this.button_radius.next();
                                this.set_notice(this.button_radius.label(), false, cx);
                            }),
                        )
                        .tooltip(shadcn_tooltip(
                            format!(
                                "{} — click to cycle corner roundness (Soft / Rounded / Pill)",
                                r.label()
                            ),
                            None,
                            p,
                            metrics,
                        )),
                    )
                    .child(
                        shadcn_icon_button(
                            "btn-theme-next",
                            LucideIcon::Palette,
                            ButtonVariant::Secondary,
                            ButtonSize::Default,
                            r,
                            false,
                            p,
                            metrics,
                            cx.listener(|this, _, _, cx| {
                                this.theme = this.theme.next();
                                this.set_notice(format!("Theme: {}", this.theme.name()), false, cx);
                            }),
                        )
                        .tooltip(shadcn_tooltip(
                            format!(
                                "Theme: {} — click to cycle color theme (Dark → Light)",
                                self.theme.name()
                            ),
                            Some("Ctrl+T"),
                            p,
                            metrics,
                        )),
                    ),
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
        let r = self.button_radius;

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
                let toast_id = ElementId::NamedInteger(
                    SharedString::from("status-toast"),
                    self.notice_anim_seq,
                );
                el.child(
                    div()
                        .id(toast_id.clone())
                        .cursor_pointer()
                        .w_full()
                        .max_w(metrics.max_content_width)
                        .px(px((14.0 * metrics.scale).round()))
                        .py(px((9.0 * metrics.scale).round()))
                        .rounded(r.button_px(metrics.scale))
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
                        .shadow(palette.button_shadow())
                        .hover(|s| s.opacity(0.90))
                        .active(|s| s.opacity(0.75))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.status_notice = None;
                            cx.notify();
                        }))
                        .tooltip(shadcn_tooltip(
                            "Click to dismiss notification",
                            None,
                            palette,
                            metrics,
                        ))
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .text_size(metrics.text_xs)
                        .text_color(if is_err {
                            palette.danger
                        } else {
                            palette.success
                        })
                        .child(msg)
                        .child(lucide_icon(
                            LucideIcon::X,
                            px((13.0 * metrics.scale).round()),
                            if is_err {
                                palette.danger
                            } else {
                                palette.success
                            },
                        ))
                        .with_animation(
                            ElementId::NamedInteger(
                                SharedString::from("toast-enter"),
                                self.notice_anim_seq,
                            ),
                            Animation::new(Duration::from_millis(200)).with_easing(ease_in_out),
                            |el, delta| el.opacity(delta).mt(px((1.0 - delta) * 8.0)),
                        ),
                )
            });

        let root_content = div()
            .id("qr-bridge-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_root_key_down))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.add_paths(paths.paths().to_vec(), cx);
            }))
            .size_full()
            .flex()
            .flex_col()
            .child(titlebar)
            .child(workspace);

        wrap_client_frame(window, palette, root_content)
    }
}

fn small_badge_btn(
    id: (&'static str, usize),
    icon: LucideIcon,
    tooltip_text: &'static str,
    palette: ThemePalette,
    metrics: LayoutMetrics,
    radius: ButtonRadius,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .cursor_pointer()
        .px(px((6.0 * metrics.scale).round()))
        .py(px((4.0 * metrics.scale).round()))
        .rounded(radius.button_px(metrics.scale))
        .bg(palette.card)
        .border_1()
        .border_color(palette.border)
        .shadow(palette.button_shadow())
        .text_color(palette.text)
        .hover(|s| {
            s.bg(palette.secondary_hover)
                .border_color(palette.border_hover)
        })
        .active(|s| s.opacity(0.80))
        .on_mouse_down(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .on_click(on_click)
        .tooltip(shadcn_tooltip(tooltip_text, None, palette, metrics))
        .child(lucide_icon(
            icon,
            px((13.0 * metrics.scale).round()),
            palette.text,
        ))
        .into_any_element()
}

fn stat_chip(
    id: &'static str,
    icon: LucideIcon,
    tooltip_text: &'static str,
    value: &str,
    palette: ThemePalette,
    metrics: LayoutMetrics,
    radius: ButtonRadius,
) -> AnyElement {
    div()
        .id(id)
        .px(px((10.0 * metrics.scale).round()))
        .py(px((6.0 * metrics.scale).round()))
        .rounded(radius.button_px(metrics.scale))
        .bg(palette.muted)
        .border_1()
        .border_color(palette.border)
        .text_color(palette.text_muted)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(lucide_icon(
            icon,
            px((13.0 * metrics.scale).round()),
            palette.text_muted,
        ))
        .child(
            div()
                .text_size(metrics.text_xs)
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(palette.text)
                .child(value.to_string()),
        )
        .tooltip(shadcn_tooltip(tooltip_text, None, palette, metrics))
        .into_any_element()
}
