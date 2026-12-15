use gpui::{
    ClipboardItem, Context, CursorStyle, FocusHandle, Focusable, KeyDownEvent, MouseButton, Render,
    SharedString, Window, div, prelude::*, px,
};

use crate::ui::responsive::LayoutMetrics;
use crate::ui::theme::ThemePalette;

type OnChangeCallback = Box<dyn Fn(&str, &mut Context<TextInput>)>;

/// Native GPUI text input field with full UTF-8 cursor navigation and clipboard shortcuts.
pub struct TextInput {
    focus_handle: FocusHandle,
    value: String,
    cursor: usize,
    all_selected: bool,
    placeholder: SharedString,
    multiline: bool,
    palette: ThemePalette,
    metrics: LayoutMetrics,
    on_change: Option<OnChangeCallback>,
}

impl TextInput {
    pub fn new(
        cx: &mut Context<Self>,
        initial_value: impl Into<String>,
        placeholder: impl Into<SharedString>,
        multiline: bool,
        palette: ThemePalette,
        metrics: LayoutMetrics,
    ) -> Self {
        let value = initial_value.into();
        let cursor = value.len();
        Self {
            focus_handle: cx.focus_handle(),
            value,
            cursor,
            all_selected: false,
            placeholder: placeholder.into(),
            multiline,
            palette,
            metrics,
            on_change: None,
        }
    }

    pub fn set_on_change(&mut self, callback: impl Fn(&str, &mut Context<Self>) + 'static) {
        self.on_change = Some(Box::new(callback));
    }

    pub fn update_appearance(&mut self, palette: ThemePalette, metrics: LayoutMetrics) {
        self.palette = palette;
        self.metrics = metrics;
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn set_value(&mut self, next: String, cx: &mut Context<Self>) {
        if self.value == next {
            return;
        }
        self.value = next;
        self.cursor = self.value.len();
        self.all_selected = false;
        self.emit_change(cx);
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.set_value(String::new(), cx);
    }

    fn emit_change(&mut self, cx: &mut Context<Self>) {
        let snapshot = self.value.clone();
        if let Some(ref cb) = self.on_change {
            cb(&snapshot, cx);
        }
        cx.notify();
    }

    fn insert_text(&mut self, text: &str, cx: &mut Context<Self>) {
        if text.is_empty() {
            return;
        }
        let cleaned = if self.multiline {
            text.replace("\r\n", "\n")
        } else {
            text.replace(['\r', '\n'], " ")
        };

        if self.all_selected {
            self.value.clear();
            self.cursor = 0;
            self.all_selected = false;
        }
        let idx = clamp_char_boundary(&self.value, self.cursor);
        self.value.insert_str(idx, &cleaned);
        self.cursor = idx + cleaned.len();
        self.emit_change(cx);
    }

    fn backspace(&mut self, cx: &mut Context<Self>) {
        if self.all_selected {
            self.clear(cx);
            return;
        }
        if self.cursor == 0 || self.value.is_empty() {
            return;
        }
        let end = clamp_char_boundary(&self.value, self.cursor);
        let start = prev_char_boundary(&self.value, end);
        self.value.replace_range(start..end, "");
        self.cursor = start;
        self.emit_change(cx);
    }

    fn delete_forward(&mut self, cx: &mut Context<Self>) {
        if self.all_selected {
            self.clear(cx);
            return;
        }
        let start = clamp_char_boundary(&self.value, self.cursor);
        if start >= self.value.len() {
            return;
        }
        let end = next_char_boundary(&self.value, start);
        self.value.replace_range(start..end, "");
        self.cursor = start;
        self.emit_change(cx);
    }

    fn move_left(&mut self, cx: &mut Context<Self>) {
        if self.all_selected {
            self.cursor = 0;
            self.all_selected = false;
        } else {
            self.cursor = prev_char_boundary(&self.value, self.cursor);
        }
        cx.notify();
    }

    fn move_right(&mut self, cx: &mut Context<Self>) {
        if self.all_selected {
            self.cursor = self.value.len();
            self.all_selected = false;
        } else {
            self.cursor = next_char_boundary(&self.value, self.cursor);
        }
        cx.notify();
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &event.keystroke;
        let cmd_or_ctrl = ks.modifiers.control || ks.modifiers.platform;

        if cmd_or_ctrl {
            match ks.key.as_str() {
                "a" | "A" => {
                    self.all_selected = !self.value.is_empty();
                    self.cursor = self.value.len();
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
                "c" | "C" => {
                    if !self.value.is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(self.value.clone()));
                    }
                    cx.stop_propagation();
                    return;
                }
                "x" | "X" => {
                    if !self.value.is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(self.value.clone()));
                        self.clear(cx);
                    }
                    cx.stop_propagation();
                    return;
                }
                "v" | "V" => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        self.insert_text(&text, cx);
                    }
                    cx.stop_propagation();
                    return;
                }
                _ => {}
            }
            return;
        }

        match ks.key.as_str() {
            "backspace" => {
                self.backspace(cx);
                cx.stop_propagation();
            }
            "delete" => {
                self.delete_forward(cx);
                cx.stop_propagation();
            }
            "left" => {
                self.move_left(cx);
                cx.stop_propagation();
            }
            "right" => {
                self.move_right(cx);
                cx.stop_propagation();
            }
            "home" => {
                self.cursor = 0;
                self.all_selected = false;
                cx.notify();
                cx.stop_propagation();
            }
            "end" => {
                self.cursor = self.value.len();
                self.all_selected = false;
                cx.notify();
                cx.stop_propagation();
            }
            "enter" if self.multiline => {
                self.insert_text("\n", cx);
                cx.stop_propagation();
            }
            "space" => {
                self.insert_text(" ", cx);
                cx.stop_propagation();
            }
            _ => {
                if !ks.modifiers.alt
                    && let Some(ref ch) = ks.key_char
                    && !ch.chars().any(|c| c.is_control())
                {
                    self.insert_text(ch, cx);
                    cx.stop_propagation();
                } else if !ks.modifiers.alt && ks.key.chars().count() == 1 {
                    let ch = ks.key.as_str();
                    if !ch.chars().any(|c| c.is_control()) {
                        self.insert_text(ch, cx);
                        cx.stop_propagation();
                    }
                }
            }
        }
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_focused = self.focus_handle.is_focused(window);
        let p = self.palette;
        let m = self.metrics;

        let border_color = if is_focused { p.ring } else { p.border };
        let bg_color = if self.all_selected && is_focused {
            p.accent_soft()
        } else {
            p.muted.into()
        };

        let display_content = if self.value.is_empty() {
            if is_focused {
                "|".to_string()
            } else {
                self.placeholder.to_string()
            }
        } else if is_focused {
            let idx = clamp_char_boundary(&self.value, self.cursor);
            format!("{}|{}", &self.value[..idx], &self.value[idx..])
        } else {
            self.value.clone()
        };

        let text_color = if self.value.is_empty() && !is_focused {
            p.text_muted
        } else {
            p.text
        };

        div()
            .id("qr-text-input")
            .track_focus(&self.focus_handle)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event, window, cx| {
                    this.all_selected = false;
                    window.focus(&this.focus_handle, cx);
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(Self::handle_key_down))
            .cursor(CursorStyle::IBeam)
            .w_full()
            .min_h(if self.multiline {
                px((108.0 * m.scale).round())
            } else {
                px((40.0 * m.scale).round())
            })
            .max_h(px((190.0 * m.scale).round()))
            .overflow_y_scroll()
            .px(px((12.0 * m.scale).round()))
            .py(px((10.0 * m.scale).round()))
            .rounded(px((8.0 * m.scale).round()))
            .border_1()
            .border_color(border_color)
            .bg(bg_color)
            .when(is_focused, |d| d.shadow(p.focus_ring_shadow()))
            .hover(|s| {
                if is_focused {
                    s
                } else {
                    s.border_color(p.border_hover)
                }
            })
            .text_size(m.text_base)
            .text_color(text_color)
            .child(display_content)
    }
}

pub fn clamp_char_boundary(s: &str, idx: usize) -> usize {
    let mut pos = idx.min(s.len());
    while pos > 0 && !s.is_char_boundary(pos) {
        pos -= 1;
    }
    pos
}

pub fn prev_char_boundary(s: &str, idx: usize) -> usize {
    let pos = clamp_char_boundary(s, idx);
    if pos == 0 {
        return 0;
    }
    s[..pos]
        .char_indices()
        .next_back()
        .map(|(i, _)| i)
        .unwrap_or(0)
}

pub fn next_char_boundary(s: &str, idx: usize) -> usize {
    let pos = clamp_char_boundary(s, idx);
    if pos >= s.len() {
        return s.len();
    }
    let ch_len = s[pos..].chars().next().map(|c| c.len_utf8()).unwrap_or(0);
    pos + ch_len
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_cursor_boundaries_never_split_multibyte_chars() {
        let text = "aবা🚀z";
        assert_eq!(clamp_char_boundary(text, 2), 1);
        assert_eq!(next_char_boundary(text, 0), 1);
        let after_ba = next_char_boundary(text, 1);
        assert_eq!(&text[1..after_ba], "ব");
        assert_eq!(prev_char_boundary(text, text.len()), text.len() - 1);
    }
}
