use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, Bounds, Context, CursorStyle, Decorations,
    HitboxBehavior, MouseButton, Pixels, Point, ResizeEdge, Size, Window, WindowControlArea, div,
    point, prelude::*, pulsating_between, px, rgb, transparent_black,
};

use crate::server::ServerStatus;
use crate::ui::components::shadcn_tooltip;
use crate::ui::icons::{LucideIcon, lucide_icon};
use crate::ui::responsive::LayoutMetrics;
use crate::ui::theme::{AppThemeId, ThemePalette};

/// Wraps the application's root UI inside a custom client-side border/resize frame when
/// `window_decorations()` is `Decorations::Client`.
pub fn wrap_client_frame(
    window: &mut Window,
    palette: ThemePalette,
    content: impl IntoElement,
) -> AnyElement {
    let decorations = window.window_decorations();
    let resize_border = px(6.0);
    let rounding = px(10.0);

    match decorations {
        Decorations::Server => div()
            .size_full()
            .bg(palette.bg_gradient())
            .text_color(palette.text)
            .child(content)
            .into_any_element(),
        Decorations::Client { tiling } => {
            window.set_client_inset(px(0.0));
            div()
                .id("client-window-frame")
                .size_full()
                .relative()
                .bg(transparent_black())
                .child(
                    gpui::canvas(
                        |_bounds, window, _cx| {
                            window.insert_hitbox(
                                Bounds::new(
                                    point(px(0.0), px(0.0)),
                                    window.window_bounds().get_bounds().size,
                                ),
                                HitboxBehavior::Normal,
                            )
                        },
                        move |_bounds, hitbox, window, _cx| {
                            let mouse = window.mouse_position();
                            let win_size = window.window_bounds().get_bounds().size;
                            if let Some(edge) = detect_resize_edge(mouse, resize_border, win_size) {
                                window.set_cursor_style(cursor_for_edge(edge), &hitbox);
                            }
                        },
                    )
                    .size_full()
                    .absolute(),
                )
                .on_mouse_move(|_e, window, _cx| window.refresh())
                .on_mouse_down(MouseButton::Left, move |e, window, _cx| {
                    let win_size = window.window_bounds().get_bounds().size;
                    if let Some(edge) = detect_resize_edge(e.position, resize_border, win_size) {
                        window.start_window_resize(edge);
                    }
                })
                .child(
                    div()
                        .size_full()
                        .flex()
                        .flex_col()
                        .overflow_hidden()
                        .cursor(CursorStyle::Arrow)
                        .on_mouse_move(|_e, _, cx| cx.stop_propagation())
                        .bg(palette.bg_gradient())
                        .text_color(palette.text)
                        .border_color(palette.border)
                        .when(!tiling.top, |d| d.border_t_1())
                        .when(!tiling.bottom, |d| d.border_b_1())
                        .when(!tiling.left, |d| d.border_l_1())
                        .when(!tiling.right, |d| d.border_r_1())
                        .when(!(tiling.top || tiling.left), |d| d.rounded_tl(rounding))
                        .when(!(tiling.top || tiling.right), |d| d.rounded_tr(rounding))
                        .when(!(tiling.bottom || tiling.left), |d| d.rounded_bl(rounding))
                        .when(!(tiling.bottom || tiling.right), |d| d.rounded_br(rounding))
                        .child(content),
                )
                .into_any_element()
        }
    }
}

/// Renders the shadcn-inspired custom frameless titlebar with Oklab gradient,
/// hand drag cursors, live pulsating Axum beacon, Dark->White swatches, and window controls.
#[allow(clippy::too_many_arguments)]
pub fn render_custom_titlebar<V: 'static>(
    window: &mut Window,
    cx: &mut Context<V>,
    palette: ThemePalette,
    metrics: LayoutMetrics,
    current_theme: AppThemeId,
    server_status: &ServerStatus,
    on_select_theme: impl Fn(&mut V, AppThemeId, &mut Window, &mut Context<V>) + Copy + 'static,
    on_toggle_server: impl Fn(&mut V, &mut Window, &mut Context<V>) + Copy + 'static,
) -> AnyElement {
    let is_maximized = window.is_maximized();
    let (server_tooltip, server_online) = match server_status {
        ServerStatus::Running { port, .. } => (
            format!("Axum LAN server live on :{port} — click to stop"),
            true,
        ),
        ServerStatus::Stopped => (
            "Axum LAN server offline — click to start".to_string(),
            false,
        ),
        ServerStatus::Error(_) => (
            "Axum server error — click to start / restart".to_string(),
            false,
        ),
    };

    let swatch_size = px((15.0 * metrics.scale).round().clamp(13.0, 26.0));
    let btn_w = px((32.0 * metrics.scale).round());
    let btn_h = px((26.0 * metrics.scale).round());
    let dot_sz = px((7.0 * metrics.scale).round());
    let window_icon_size = px((14.0 * metrics.scale).round().clamp(12.0, 28.0));

    let beacon_dot: AnyElement = if server_online {
        div()
            .id("titlebar-axum-dot-live")
            .w(dot_sz)
            .h(dot_sz)
            .rounded_full()
            .bg(palette.success)
            .with_animation(
                "titlebar-axum-pulse",
                Animation::new(Duration::from_millis(1600))
                    .repeat()
                    .with_easing(pulsating_between(0.42, 1.0)),
                |el, delta| el.opacity(delta),
            )
            .into_any_element()
    } else {
        div()
            .w(dot_sz)
            .h(dot_sz)
            .rounded_full()
            .bg(palette.text_muted)
            .into_any_element()
    };

    div()
        .id("custom-titlebar")
        .w_full()
        .h(metrics.titlebar_height)
        .px(px((12.0 * metrics.scale).round()))
        .bg(palette.titlebar_gradient())
        .border_b_1()
        .border_color(palette.border)
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px((8.0 * metrics.scale).round()))
        // Web/desktop drag affordance on titlebar whitespace.
        .cursor(CursorStyle::OpenHand)
        .active(|s| s.cursor(CursorStyle::ClosedHand))
        .window_control_area(WindowControlArea::Drag)
        .on_mouse_down(MouseButton::Left, |e, window, _cx| {
            if e.click_count >= 2 {
                window.zoom_window();
            } else {
                window.start_window_move();
            }
        })
        .on_mouse_down(MouseButton::Right, |e, window, _cx| {
            window.show_window_menu(e.position);
        })
        // Left cluster: Brand emblem + Title + Responsive tier + Pulsating Axum pill
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px((8.0 * metrics.scale).round()))
                .child(render_brand_emblem(palette, metrics.scale))
                .child(
                    div()
                        .text_size(metrics.text_sm)
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(palette.text)
                        .child("QRGenerator"),
                )
                .when(!metrics.compact_titlebar, |el| {
                    el.child(
                        div()
                            .px(px((7.0 * metrics.scale).round()))
                            .py(px((2.0 * metrics.scale).round()))
                            .rounded_full()
                            .bg(palette.muted)
                            .border_1()
                            .border_color(palette.border)
                            .text_size(metrics.text_xs)
                            .text_color(palette.text_muted)
                            .child(metrics.viewport_class.label()),
                    )
                })
                .child(
                    div()
                        .id("titlebar-axum-pill")
                        .cursor_pointer()
                        .px(px((9.0 * metrics.scale).round()))
                        .py(px((3.5 * metrics.scale).round()))
                        .rounded_full()
                        .border_1()
                        .border_color(if server_online {
                            palette.success
                        } else {
                            palette.border
                        })
                        .bg(if server_online {
                            palette.success_soft()
                        } else {
                            palette.muted.into()
                        })
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .text_color(if server_online {
                            palette.success
                        } else {
                            palette.text_muted
                        })
                        .hover(|s| {
                            if server_online {
                                s.opacity(0.88)
                            } else {
                                s.bg(palette.secondary_hover)
                                    .border_color(palette.border_hover)
                            }
                        })
                        .active(|s| s.opacity(0.75))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation();
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            on_toggle_server(this, window, cx);
                        }))
                        .tooltip(shadcn_tooltip(server_tooltip, None, palette, metrics))
                        .child(beacon_dot)
                        .child(lucide_icon(
                            LucideIcon::Power,
                            px((13.0 * metrics.scale).round().clamp(12.0, 24.0)),
                            if server_online {
                                palette.success
                            } else {
                                palette.text_muted
                            },
                        )),
                ),
        )
        // Center drag spacer
        .child(div().flex_1().h_full())
        // Right cluster: Dark->White 6-swatch theme strip + Window controls
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px((8.0 * metrics.scale).round()))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px((4.0 * metrics.scale).round()))
                        .px(px((6.0 * metrics.scale).round()))
                        .py(px((3.0 * metrics.scale).round()))
                        .rounded_full()
                        .bg(palette.card)
                        .border_1()
                        .border_color(palette.border)
                        .shadow(palette.button_shadow())
                        .children(
                            AppThemeId::all()
                                .into_iter()
                                .enumerate()
                                .map(|(idx, theme)| {
                                    let is_active = theme == current_theme;
                                    div()
                                        .id(("theme-swatch", idx))
                                        .cursor_pointer()
                                        .w(swatch_size)
                                        .h(swatch_size)
                                        .rounded_full()
                                        .bg(rgb(theme.bg_hex()))
                                        .border_2()
                                        .border_color(if is_active {
                                            palette.accent
                                        } else {
                                            palette.border
                                        })
                                        .hover(|s| s.border_color(palette.text))
                                        .active(|s| s.opacity(0.75))
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation();
                                        })
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            on_select_theme(this, theme, window, cx);
                                        }))
                                        .tooltip(shadcn_tooltip(
                                            format!("Switch to {} theme", theme.name()),
                                            Some("Ctrl+T"),
                                            palette,
                                            metrics,
                                        ))
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            div()
                                .id("win-btn-min")
                                .cursor_pointer()
                                .w(btn_w)
                                .h(btn_h)
                                .rounded(px(6.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_color(palette.text_muted)
                                .hover(|s| s.bg(palette.muted).text_color(palette.text))
                                .active(|s| s.opacity(0.75))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .on_click(|_, window, _| {
                                    window.minimize_window();
                                })
                                .tooltip(shadcn_tooltip("Minimize window", None, palette, metrics))
                                .child(
                                    lucide_icon(
                                        LucideIcon::Minus,
                                        window_icon_size,
                                        palette.text_muted,
                                    )
                                    .hover(|s| s.text_color(palette.text)),
                                ),
                        )
                        .child(
                            div()
                                .id("win-btn-max")
                                .cursor_pointer()
                                .w(btn_w)
                                .h(btn_h)
                                .rounded(px(6.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_color(palette.text_muted)
                                .hover(|s| s.bg(palette.muted).text_color(palette.text))
                                .active(|s| s.opacity(0.75))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .on_click(|_, window, _| {
                                    window.zoom_window();
                                })
                                .tooltip(shadcn_tooltip(
                                    if is_maximized {
                                        "Restore window size"
                                    } else {
                                        "Maximize window"
                                    },
                                    None,
                                    palette,
                                    metrics,
                                ))
                                .child(
                                    lucide_icon(
                                        if is_maximized {
                                            LucideIcon::Minimize2
                                        } else {
                                            LucideIcon::Maximize2
                                        },
                                        window_icon_size,
                                        palette.text_muted,
                                    )
                                    .hover(|s| s.text_color(palette.text)),
                                ),
                        )
                        .child(
                            div()
                                .id("win-btn-close")
                                .cursor_pointer()
                                .w(btn_w)
                                .h(btn_h)
                                .rounded(px(6.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_color(palette.text_muted)
                                .hover(|s| s.bg(palette.danger).text_color(palette.danger_fg))
                                .active(|s| s.opacity(0.80))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .on_click(|_, window, _| {
                                    window.remove_window();
                                })
                                .tooltip(shadcn_tooltip(
                                    "Close QRGenerator",
                                    None,
                                    palette,
                                    metrics,
                                ))
                                .child(
                                    lucide_icon(
                                        LucideIcon::X,
                                        px((15.0 * metrics.scale).round().clamp(13.0, 30.0)),
                                        palette.text_muted,
                                    )
                                    .hover(|s| s.text_color(palette.danger_fg)),
                                ),
                        ),
                ),
        )
        .into_any_element()
}

fn render_brand_emblem(palette: ThemePalette, scale: f32) -> AnyElement {
    let box_sz = px((20.0 * scale).round());

    div()
        .w(box_sz)
        .h(box_sz)
        .rounded(px(6.0))
        .bg(palette.primary_gradient())
        .border_1()
        .border_color(palette.border)
        .text_color(palette.primary_fg)
        .flex()
        .items_center()
        .justify_center()
        .child(lucide_icon(
            LucideIcon::QrCode,
            px((14.0 * scale).round()),
            palette.primary_fg,
        ))
        .into_any_element()
}

fn detect_resize_edge(
    pos: Point<Pixels>,
    border: Pixels,
    win_size: Size<Pixels>,
) -> Option<ResizeEdge> {
    if pos.y < border && pos.x < border {
        Some(ResizeEdge::TopLeft)
    } else if pos.y < border && pos.x > win_size.width - border {
        Some(ResizeEdge::TopRight)
    } else if pos.y < border {
        Some(ResizeEdge::Top)
    } else if pos.y > win_size.height - border && pos.x < border {
        Some(ResizeEdge::BottomLeft)
    } else if pos.y > win_size.height - border && pos.x > win_size.width - border {
        Some(ResizeEdge::BottomRight)
    } else if pos.y > win_size.height - border {
        Some(ResizeEdge::Bottom)
    } else if pos.x < border {
        Some(ResizeEdge::Left)
    } else if pos.x > win_size.width - border {
        Some(ResizeEdge::Right)
    } else {
        None
    }
}

fn cursor_for_edge(edge: ResizeEdge) -> CursorStyle {
    match edge {
        ResizeEdge::Top | ResizeEdge::Bottom => CursorStyle::ResizeUpDown,
        ResizeEdge::Left | ResizeEdge::Right => CursorStyle::ResizeLeftRight,
        ResizeEdge::TopLeft | ResizeEdge::BottomRight => CursorStyle::ResizeUpLeftDownRight,
        ResizeEdge::TopRight | ResizeEdge::BottomLeft => CursorStyle::ResizeUpRightDownLeft,
    }
}
