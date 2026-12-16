use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, AnyView, Context, CursorStyle, Div, ElementId,
    MouseButton, Render, SharedString, Stateful, Window, div, ease_in_out, prelude::*, px,
};

use crate::ui::icons::{LucideIcon, lucide_icon};
use crate::ui::responsive::LayoutMetrics;
use crate::ui::theme::{ButtonRadius, ThemePalette};

/// Visual variant following shadcn/ui button conventions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Outline,
    Ghost,
    Destructive,
}

/// Compactness tier for buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonSize {
    Sm,
    Default,
}

fn apply_button_style(
    mut el: Stateful<Div>,
    variant: ButtonVariant,
    disabled: bool,
    palette: ThemePalette,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    el = match variant {
        ButtonVariant::Primary => el
            .bg(palette.primary_gradient())
            .text_color(palette.primary_fg)
            .border_1()
            .border_color(palette.primary)
            .shadow(palette.button_shadow()),
        ButtonVariant::Secondary => el
            .bg(palette.secondary)
            .text_color(palette.secondary_fg)
            .border_1()
            .border_color(palette.border)
            .shadow(palette.button_shadow()),
        ButtonVariant::Outline => el
            .bg(palette.card)
            .text_color(palette.text)
            .border_1()
            .border_color(palette.border)
            .shadow(palette.button_shadow()),
        ButtonVariant::Ghost => el
            .bg(gpui::transparent_black())
            .text_color(palette.text_muted),
        ButtonVariant::Destructive => el
            .bg(palette.danger)
            .text_color(palette.danger_fg)
            .border_1()
            .border_color(palette.danger)
            .shadow(palette.button_shadow()),
    };

    if disabled {
        return el
            .cursor(CursorStyle::OperationNotAllowed)
            .opacity(0.45)
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            });
    }

    el = el
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .on_click(on_click)
        .active(|s| s.opacity(0.84));

    match variant {
        ButtonVariant::Primary => el.hover(|s| s.bg(palette.primary_hover)),
        ButtonVariant::Secondary => el.hover(|s| {
            s.bg(palette.secondary_hover)
                .border_color(palette.border_hover)
        }),
        ButtonVariant::Outline => {
            el.hover(|s| s.bg(palette.muted).border_color(palette.border_hover))
        }
        ButtonVariant::Ghost => el.hover(|s| s.bg(palette.muted).text_color(palette.text)),
        ButtonVariant::Destructive => el.hover(|s| s.opacity(0.90)),
    }
}

/// Renders a square shadcn/ui icon button; pair with a tooltip for its label.
#[allow(clippy::too_many_arguments)]
pub fn shadcn_icon_button(
    id: impl Into<ElementId>,
    icon: LucideIcon,
    variant: ButtonVariant,
    size: ButtonSize,
    radius: ButtonRadius,
    disabled: bool,
    palette: ThemePalette,
    metrics: LayoutMetrics,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    let height = match size {
        ButtonSize::Sm => px((28.0 * metrics.scale).round()),
        ButtonSize::Default => metrics.button_height,
    };
    let icon_size = match size {
        ButtonSize::Sm => px((14.0 * metrics.scale).round()),
        ButtonSize::Default => px((16.0 * metrics.scale).round()),
    };
    let corner = radius.button_px(metrics.scale);
    let icon_color = match variant {
        ButtonVariant::Primary => palette.primary_fg,
        ButtonVariant::Secondary => palette.secondary_fg,
        ButtonVariant::Outline | ButtonVariant::Ghost => palette.text,
        ButtonVariant::Destructive => palette.danger_fg,
    };

    let el = div()
        .id(id)
        .w(height)
        .h(height)
        .rounded(corner)
        .flex()
        .items_center()
        .justify_center()
        .child(lucide_icon(icon, icon_size, icon_color));

    apply_button_style(el, variant, disabled, palette, on_click)
}

/// Renders a shadcn/ui button with a leading Lucide icon and text label.
#[allow(clippy::too_many_arguments)]
pub fn shadcn_icon_label_button(
    id: impl Into<ElementId>,
    icon: LucideIcon,
    label: impl Into<String>,
    variant: ButtonVariant,
    size: ButtonSize,
    radius: ButtonRadius,
    disabled: bool,
    palette: ThemePalette,
    metrics: LayoutMetrics,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    let height = match size {
        ButtonSize::Sm => px((28.0 * metrics.scale).round()),
        ButtonSize::Default => metrics.button_height,
    };
    let pad_x = match size {
        ButtonSize::Sm => px((10.0 * metrics.scale).round()),
        ButtonSize::Default => px((14.0 * metrics.scale).round()),
    };
    let text_size = match size {
        ButtonSize::Sm => metrics.text_xs,
        ButtonSize::Default => metrics.text_sm,
    };
    let icon_size = match size {
        ButtonSize::Sm => px((14.0 * metrics.scale).round()),
        ButtonSize::Default => px((16.0 * metrics.scale).round()),
    };
    let corner = radius.button_px(metrics.scale);
    let icon_color = match variant {
        ButtonVariant::Primary => palette.primary_fg,
        ButtonVariant::Secondary => palette.secondary_fg,
        ButtonVariant::Outline | ButtonVariant::Ghost => palette.text,
        ButtonVariant::Destructive => palette.danger_fg,
    };

    let el = div()
        .id(id)
        .h(height)
        .px(pad_x)
        .rounded(corner)
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px((6.0 * metrics.scale).round()))
        .text_size(text_size)
        .font_weight(gpui::FontWeight::MEDIUM)
        .child(lucide_icon(icon, icon_size, icon_color))
        .child(label.into());

    apply_button_style(el, variant, disabled, palette, on_click)
}

/// Elevated shadcn/ui Card container with crisp border and drop shadow.
pub fn shadcn_card(palette: ThemePalette, metrics: LayoutMetrics, radius: ButtonRadius) -> Div {
    div()
        .w_full()
        .p(metrics.card_pad)
        .rounded(radius.card_px(metrics.scale))
        .bg(palette.card_elevated)
        .border_1()
        .border_color(palette.border)
        .shadow(palette.card_shadow())
}

/// Compact pill badge following shadcn/ui `<Badge variant="secondary|accent|success">` style.
pub fn shadcn_badge(
    label: impl Into<String>,
    palette: ThemePalette,
    metrics: LayoutMetrics,
    accented: bool,
) -> AnyElement {
    div()
        .px(px((9.0 * metrics.scale).round()))
        .py(px((3.5 * metrics.scale).round()))
        .rounded_full()
        .border_1()
        .border_color(if accented {
            palette.accent
        } else {
            palette.border
        })
        .bg(if accented {
            palette.accent_soft()
        } else {
            palette.muted.into()
        })
        .text_size(metrics.text_xs)
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(if accented {
            palette.accent
        } else {
            palette.text_muted
        })
        .child(label.into())
        .into_any_element()
}

/// Native shadcn/ui-styled floating tooltip with optional keyboard shortcut badge.
pub struct ShadcnTooltip {
    text: SharedString,
    shortcut: Option<&'static str>,
    palette: ThemePalette,
    metrics: LayoutMetrics,
}

impl Render for ShadcnTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let m = self.metrics;
        let radius = px((7.0 * m.scale).round());

        div()
            .id("shadcn-tooltip-surface")
            .px(px((10.0 * m.scale).round()))
            .py(px((5.0 * m.scale).round()))
            .rounded(radius)
            .bg(p.card_elevated)
            .border_1()
            .border_color(p.border_hover)
            .shadow(p.card_shadow())
            .flex()
            .flex_row()
            .items_center()
            .gap(px((6.0 * m.scale).round()))
            .text_size(m.text_xs)
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(p.text)
            .child(self.text.clone())
            .when_some(self.shortcut, |el, kbd| {
                el.child(
                    div()
                        .px(px((5.0 * m.scale).round()))
                        .py(px((1.5 * m.scale).round()))
                        .rounded(px((4.0 * m.scale).round()))
                        .bg(p.muted)
                        .border_1()
                        .border_color(p.border)
                        .text_size(m.text_xs)
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(p.text_muted)
                        .child(kbd),
                )
            })
            .with_animation(
                "tooltip-fade",
                Animation::new(Duration::from_millis(130)).with_easing(ease_in_out),
                |el, delta| el.opacity(0.45 + 0.55 * delta),
            )
    }
}

/// Builder helper passed to GPUI `.tooltip(...)` across buttons, tabs, and controls.
pub fn shadcn_tooltip(
    text: impl Into<SharedString>,
    shortcut: Option<&'static str>,
    palette: ThemePalette,
    metrics: LayoutMetrics,
) -> impl Fn(&mut Window, &mut gpui::App) -> AnyView + 'static {
    let text: SharedString = text.into();
    move |_window, cx| {
        let text = text.clone();
        cx.new(move |_| ShadcnTooltip {
            text,
            shortcut,
            palette,
            metrics,
        })
        .into()
    }
}
