use gpui::{
    Background, BoxShadow, ColorSpace, Hsla, Pixels, Rgba, linear_color_stop, linear_gradient, px,
    rgb,
};

/// Six shadcn/ui-inspired themes spanning smoothly from Zinc Dark to Zinc Light.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppThemeId {
    ZincDark,
    MidnightSlate,
    NeutralCharcoal,
    CoolMist,
    WarmStone,
    ZincLight,
}

impl AppThemeId {
    /// Returns all themes ordered strictly from darkest to brightest.
    pub const fn all() -> [Self; 6] {
        [
            Self::ZincDark,
            Self::MidnightSlate,
            Self::NeutralCharcoal,
            Self::CoolMist,
            Self::WarmStone,
            Self::ZincLight,
        ]
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::ZincDark => "Zinc Dark",
            Self::MidnightSlate => "Slate Dark",
            Self::NeutralCharcoal => "Neutral",
            Self::CoolMist => "Slate Mist",
            Self::WarmStone => "Stone Light",
            Self::ZincLight => "Zinc Light",
        }
    }

    pub fn next(self) -> Self {
        let all = Self::all();
        let idx = all.iter().position(|&t| t == self).unwrap_or(0);
        all[(idx + 1) % all.len()]
    }

    /// Primary background RGB hex used for the titlebar swatch and luminance ordering.
    pub const fn bg_hex(self) -> u32 {
        match self {
            Self::ZincDark => 0x09090B,
            Self::MidnightSlate => 0x0B1221,
            Self::NeutralCharcoal => 0x171717,
            Self::CoolMist => 0xE2E8F0,
            Self::WarmStone => 0xF5F5F4,
            Self::ZincLight => 0xFFFFFF,
        }
    }

    pub fn palette(self) -> ThemePalette {
        match self {
            // 1. Authentic shadcn/ui Zinc Dark (zinc-950 / zinc-900 / zinc-800 / zinc-50 primary)
            Self::ZincDark => ThemePalette::build(PaletteSpec {
                bg_grad_start: 0x09090B,
                bg_grad_end: 0x13131A,
                titlebar_start: 0x0C0C0F,
                titlebar_end: 0x121217,
                card: 0x111114,
                card_elevated: 0x18181B,
                muted: 0x18181B,
                border: 0x27272A,
                border_hover: 0x3F3F46,
                ring: 0x71717A,
                text: 0xFAFAFA,
                text_muted: 0xA1A1AA,
                primary: 0xFAFAFA,
                primary_grad_end: 0xE4E4E7,
                primary_fg: 0x09090B,
                primary_hover: 0xE4E4E7,
                secondary: 0x27272A,
                secondary_fg: 0xFAFAFA,
                secondary_hover: 0x323238,
                accent: 0x38BDF8,
                success: 0x34D399,
                warning: 0xFBBF24,
                danger: 0xEF4444,
                danger_fg: 0xFAFAFA,
                is_dark: true,
            }),
            // 2. shadcn/ui Slate Dark
            Self::MidnightSlate => ThemePalette::build(PaletteSpec {
                bg_grad_start: 0x020617,
                bg_grad_end: 0x0F172A,
                titlebar_start: 0x080F20,
                titlebar_end: 0x0F172A,
                card: 0x0F172A,
                card_elevated: 0x1E293B,
                muted: 0x1E293B,
                border: 0x293548,
                border_hover: 0x475569,
                ring: 0x64748B,
                text: 0xF8FAFC,
                text_muted: 0x94A3B8,
                primary: 0xF8FAFC,
                primary_grad_end: 0xE2E8F0,
                primary_fg: 0x0F172A,
                primary_hover: 0xE2E8F0,
                secondary: 0x1E293B,
                secondary_fg: 0xF8FAFC,
                secondary_hover: 0x334155,
                accent: 0x38BDF8,
                success: 0x34D399,
                warning: 0xFBBF24,
                danger: 0xF87171,
                danger_fg: 0x09090B,
                is_dark: true,
            }),
            // 3. shadcn/ui Neutral Charcoal
            Self::NeutralCharcoal => ThemePalette::build(PaletteSpec {
                bg_grad_start: 0x171717,
                bg_grad_end: 0x222229,
                titlebar_start: 0x19191D,
                titlebar_end: 0x202026,
                card: 0x1E1E22,
                card_elevated: 0x27272D,
                muted: 0x26262C,
                border: 0x36363E,
                border_hover: 0x52525C,
                ring: 0x73737D,
                text: 0xF5F5F5,
                text_muted: 0xA3A3AD,
                primary: 0xF5F5F5,
                primary_grad_end: 0xD4D4D8,
                primary_fg: 0x171717,
                primary_hover: 0xE5E5E5,
                secondary: 0x2E2E35,
                secondary_fg: 0xF5F5F5,
                secondary_hover: 0x3C3C45,
                accent: 0xA78BFA,
                success: 0x4ADE80,
                warning: 0xFBBF24,
                danger: 0xF87171,
                danger_fg: 0x171717,
                is_dark: true,
            }),
            // 4. Soft Slate Mist (Cool Light)
            Self::CoolMist => ThemePalette::build(PaletteSpec {
                bg_grad_start: 0xE2E8F0,
                bg_grad_end: 0xF4F7FB,
                titlebar_start: 0xDDE5F0,
                titlebar_end: 0xEBF0F7,
                card: 0xFFFFFF,
                card_elevated: 0xF8FAFC,
                muted: 0xF1F5F9,
                border: 0xCBD5E1,
                border_hover: 0x94A3B8,
                ring: 0x64748B,
                text: 0x0F172A,
                text_muted: 0x475569,
                primary: 0x0F172A,
                primary_grad_end: 0x1E293B,
                primary_fg: 0xF8FAFC,
                primary_hover: 0x1E293B,
                secondary: 0xE8EEF5,
                secondary_fg: 0x0F172A,
                secondary_hover: 0xDCE4EE,
                accent: 0x2563EB,
                success: 0x059669,
                warning: 0xD97706,
                danger: 0xDC2626,
                danger_fg: 0xFFFFFF,
                is_dark: false,
            }),
            // 5. shadcn/ui Stone Light
            Self::WarmStone => ThemePalette::build(PaletteSpec {
                bg_grad_start: 0xF5F5F4,
                bg_grad_end: 0xFDFBF7,
                titlebar_start: 0xEFECE7,
                titlebar_end: 0xF7F4EF,
                card: 0xFFFFFF,
                card_elevated: 0xFAF8F5,
                muted: 0xF3F0EA,
                border: 0xE2DDD5,
                border_hover: 0xC7BFA9,
                ring: 0x78716C,
                text: 0x1C1917,
                text_muted: 0x57534E,
                primary: 0x1C1917,
                primary_grad_end: 0x292524,
                primary_fg: 0xFAFAF9,
                primary_hover: 0x292524,
                secondary: 0xEFECE6,
                secondary_fg: 0x1C1917,
                secondary_hover: 0xE5E0D8,
                accent: 0xD97706,
                success: 0x059669,
                warning: 0xB45309,
                danger: 0xDC2626,
                danger_fg: 0xFFFFFF,
                is_dark: false,
            }),
            // 6. Authentic shadcn/ui Zinc Light (white / zinc-100 / zinc-200 / zinc-900 primary)
            Self::ZincLight => ThemePalette::build(PaletteSpec {
                bg_grad_start: 0xFFFFFF,
                bg_grad_end: 0xF4F4F5,
                titlebar_start: 0xFAFAFA,
                titlebar_end: 0xF4F4F5,
                card: 0xFFFFFF,
                card_elevated: 0xFAFAFA,
                muted: 0xF4F4F5,
                border: 0xE4E4E7,
                border_hover: 0xA1A1AA,
                ring: 0x71717A,
                text: 0x09090B,
                text_muted: 0x71717A,
                primary: 0x18181B,
                primary_grad_end: 0x27272A,
                primary_fg: 0xFAFAFA,
                primary_hover: 0x27272A,
                secondary: 0xF4F4F5,
                secondary_fg: 0x18181B,
                secondary_hover: 0xE4E4E7,
                accent: 0x2563EB,
                success: 0x059669,
                warning: 0xD97706,
                danger: 0xDC2626,
                danger_fg: 0xFFFFFF,
                is_dark: false,
            }),
        }
    }
}

/// Customizable border-radius preset inspired by shadcn/ui `--radius`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonRadius {
    Soft,
    Rounded,
    Pill,
}

impl ButtonRadius {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Soft => "Radius: Soft",
            Self::Rounded => "Radius: Rounded",
            Self::Pill => "Radius: Pill",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Soft => Self::Rounded,
            Self::Rounded => Self::Pill,
            Self::Pill => Self::Soft,
        }
    }

    pub fn button_px(self, scale: f32) -> Pixels {
        match self {
            Self::Soft => px((6.0 * scale).round()),
            Self::Rounded => px((10.0 * scale).round()),
            Self::Pill => px(999.0),
        }
    }

    pub fn card_px(self, scale: f32) -> Pixels {
        match self {
            Self::Soft => px((8.0 * scale).round()),
            Self::Rounded => px((12.0 * scale).round()),
            Self::Pill => px((16.0 * scale).round()),
        }
    }
}

struct PaletteSpec {
    bg_grad_start: u32,
    bg_grad_end: u32,
    titlebar_start: u32,
    titlebar_end: u32,
    card: u32,
    card_elevated: u32,
    muted: u32,
    border: u32,
    border_hover: u32,
    ring: u32,
    text: u32,
    text_muted: u32,
    primary: u32,
    primary_grad_end: u32,
    primary_fg: u32,
    primary_hover: u32,
    secondary: u32,
    secondary_fg: u32,
    secondary_hover: u32,
    accent: u32,
    success: u32,
    warning: u32,
    danger: u32,
    danger_fg: u32,
    is_dark: bool,
}

/// Complete shadcn/ui semantic palette + gradient & shadow helpers for GPUI.
#[derive(Clone, Copy, Debug)]
pub struct ThemePalette {
    pub bg_grad_start: Rgba,
    pub bg_grad_end: Rgba,
    pub titlebar_start: Rgba,
    pub titlebar_end: Rgba,
    pub card: Rgba,
    pub card_elevated: Rgba,
    pub muted: Rgba,
    pub border: Rgba,
    pub border_hover: Rgba,
    pub ring: Rgba,
    pub text: Rgba,
    pub text_muted: Rgba,
    pub primary: Rgba,
    pub primary_grad_end: Rgba,
    pub primary_fg: Rgba,
    pub primary_hover: Rgba,
    pub secondary: Rgba,
    pub secondary_fg: Rgba,
    pub secondary_hover: Rgba,
    pub accent: Rgba,
    pub success: Rgba,
    pub warning: Rgba,
    pub danger: Rgba,
    pub danger_fg: Rgba,
    pub is_dark: bool,
    pub qr_plate: Rgba,
    pub qr_module: Rgba,
}

impl ThemePalette {
    fn build(spec: PaletteSpec) -> Self {
        Self {
            bg_grad_start: rgb(spec.bg_grad_start),
            bg_grad_end: rgb(spec.bg_grad_end),
            titlebar_start: rgb(spec.titlebar_start),
            titlebar_end: rgb(spec.titlebar_end),
            card: rgb(spec.card),
            card_elevated: rgb(spec.card_elevated),
            muted: rgb(spec.muted),
            border: rgb(spec.border),
            border_hover: rgb(spec.border_hover),
            ring: rgb(spec.ring),
            text: rgb(spec.text),
            text_muted: rgb(spec.text_muted),
            primary: rgb(spec.primary),
            primary_grad_end: rgb(spec.primary_grad_end),
            primary_fg: rgb(spec.primary_fg),
            primary_hover: rgb(spec.primary_hover),
            secondary: rgb(spec.secondary),
            secondary_fg: rgb(spec.secondary_fg),
            secondary_hover: rgb(spec.secondary_hover),
            accent: rgb(spec.accent),
            success: rgb(spec.success),
            warning: rgb(spec.warning),
            danger: rgb(spec.danger),
            danger_fg: rgb(spec.danger_fg),
            is_dark: spec.is_dark,
            // QR plates always remain crisp white + black for 100% camera readability.
            qr_plate: rgb(0xFFFFFF),
            qr_module: rgb(0x000000),
        }
    }

    pub fn bg_gradient(&self) -> Background {
        linear_gradient(
            145.0,
            linear_color_stop(self.bg_grad_start, 0.0),
            linear_color_stop(self.bg_grad_end, 1.0),
        )
        .color_space(ColorSpace::Oklab)
    }

    pub fn titlebar_gradient(&self) -> Background {
        linear_gradient(
            180.0,
            linear_color_stop(self.titlebar_start, 0.0),
            linear_color_stop(self.titlebar_end, 1.0),
        )
        .color_space(ColorSpace::Oklab)
    }

    pub fn primary_gradient(&self) -> Background {
        linear_gradient(
            135.0,
            linear_color_stop(self.primary, 0.0),
            linear_color_stop(self.primary_grad_end, 1.0),
        )
        .color_space(ColorSpace::Oklab)
    }

    pub fn card_shadow(&self) -> Vec<BoxShadow> {
        let alpha = if self.is_dark { 0.36 } else { 0.08 };
        vec![
            BoxShadow::new(
                px(0.0),
                px(4.0),
                Hsla {
                    h: 0.0,
                    s: 0.0,
                    l: 0.0,
                    a: alpha,
                },
            )
            .blur_radius(px(14.0)),
        ]
    }

    pub fn button_shadow(&self) -> Vec<BoxShadow> {
        let alpha = if self.is_dark { 0.25 } else { 0.06 };
        vec![
            BoxShadow::new(
                px(0.0),
                px(1.0),
                Hsla {
                    h: 0.0,
                    s: 0.0,
                    l: 0.0,
                    a: alpha,
                },
            )
            .blur_radius(px(3.0)),
        ]
    }

    pub fn focus_ring_shadow(&self) -> Vec<BoxShadow> {
        let mut ring: Hsla = self.ring.into();
        ring.a = if self.is_dark { 0.45 } else { 0.35 };
        vec![BoxShadow::new(px(0.0), px(0.0), ring).spread_radius(px(2.0))]
    }

    pub fn accent_soft(&self) -> Hsla {
        let mut c: Hsla = self.accent.into();
        c.a = if self.is_dark { 0.16 } else { 0.11 };
        c
    }

    pub fn success_soft(&self) -> Hsla {
        let mut c: Hsla = self.success.into();
        c.a = if self.is_dark { 0.16 } else { 0.11 };
        c
    }

    pub fn danger_soft(&self) -> Hsla {
        let mut c: Hsla = self.danger.into();
        c.a = if self.is_dark { 0.18 } else { 0.10 };
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn relative_luminance(hex: u32) -> f32 {
        let r = ((hex >> 16) & 0xFF) as f32 / 255.0;
        let g = ((hex >> 8) & 0xFF) as f32 / 255.0;
        let b = (hex & 0xFF) as f32 / 255.0;
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    #[test]
    fn themes_progress_monotonically_from_dark_to_white() {
        let themes = AppThemeId::all();
        assert_eq!(themes.len(), 6);
        for pair in themes.windows(2) {
            let left_lum = relative_luminance(pair[0].bg_hex());
            let right_lum = relative_luminance(pair[1].bg_hex());
            assert!(
                left_lum < right_lum,
                "Expected {:?} ({left_lum}) < {:?} ({right_lum})",
                pair[0],
                pair[1]
            );
        }
    }

    #[test]
    fn theme_cycle_wraps_around() {
        let mut current = AppThemeId::ZincDark;
        for _ in 0..6 {
            current = current.next();
        }
        assert_eq!(current, AppThemeId::ZincDark);
    }

    #[test]
    fn button_radius_cycle_covers_all_presets() {
        let r = ButtonRadius::Soft;
        assert_eq!(r.next(), ButtonRadius::Rounded);
        assert_eq!(r.next().next(), ButtonRadius::Pill);
        assert_eq!(r.next().next().next(), ButtonRadius::Soft);
        assert!(f32::from(ButtonRadius::Pill.button_px(1.0)) > 100.0);
    }
}
