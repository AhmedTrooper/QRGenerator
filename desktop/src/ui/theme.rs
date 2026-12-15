use gpui::{Hsla, Rgba, rgb};

/// Six curated themes spanning smoothly from deep OLED dark to pure white.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppThemeId {
    Obsidian,
    Midnight,
    Graphite,
    Mist,
    Sand,
    PureWhite,
}

impl AppThemeId {
    /// Returns all themes ordered strictly from darkest to brightest.
    pub const fn all() -> [Self; 6] {
        [
            Self::Obsidian,
            Self::Midnight,
            Self::Graphite,
            Self::Mist,
            Self::Sand,
            Self::PureWhite,
        ]
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Obsidian => "Obsidian",
            Self::Midnight => "Midnight",
            Self::Graphite => "Graphite",
            Self::Mist => "Mist",
            Self::Sand => "Sand",
            Self::PureWhite => "Pure White",
        }
    }

    pub fn next(self) -> Self {
        let all = Self::all();
        let idx = all.iter().position(|&t| t == self).unwrap_or(0);
        all[(idx + 1) % all.len()]
    }

    /// Returns the background RGB hex used for the theme swatch and luminance ordering.
    pub const fn bg_hex(self) -> u32 {
        match self {
            Self::Obsidian => 0x09090B,
            Self::Midnight => 0x0F172A,
            Self::Graphite => 0x1C1D22,
            Self::Mist => 0xE2E8F0,
            Self::Sand => 0xF7F3EB,
            Self::PureWhite => 0xFFFFFF,
        }
    }

    pub fn palette(self) -> ThemePalette {
        match self {
            Self::Obsidian => ThemePalette::from_hex(
                0x09090B, 0x121218, 0x1A1A23, 0x0E0E13, 0x272734, 0xF4F4F5, 0x9CA3AF, 0x22D3EE,
                0x041318, 0x34D399, 0xFBBF24, 0xF87171, 0x22222E, true,
            ),
            Self::Midnight => ThemePalette::from_hex(
                0x0F172A, 0x162033, 0x1E293B, 0x131C2E, 0x334155, 0xF8FAFC, 0x94A3B8, 0x38BDF8,
                0x061926, 0x34D399, 0xFBBF24, 0xF87171, 0x263449, true,
            ),
            Self::Graphite => ThemePalette::from_hex(
                0x1C1D22, 0x252730, 0x2F323D, 0x20222A, 0x3F4352, 0xF3F4F6, 0xA1A7B5, 0xA78BFA,
                0x140E26, 0x4ADE80, 0xFBBF24, 0xF87171, 0x373B48, true,
            ),
            Self::Mist => ThemePalette::from_hex(
                0xE2E8F0, 0xF1F5F9, 0xFFFFFF, 0xDCE4EE, 0xCBD5E1, 0x0F172A, 0x475569, 0x2563EB,
                0xFFFFFF, 0x059669, 0xD97706, 0xDC2626, 0xE7EDF5, false,
            ),
            Self::Sand => ThemePalette::from_hex(
                0xF7F3EB, 0xFFFDF9, 0xEFE8DC, 0xEFE9DD, 0xDDD4C4, 0x1C1917, 0x57534E, 0xD97706,
                0xFFFFFF, 0x059669, 0xB45309, 0xDC2626, 0xEAE1D2, false,
            ),
            Self::PureWhite => ThemePalette::from_hex(
                0xFFFFFF, 0xF8FAFC, 0xF1F5F9, 0xF8FAFC, 0xE2E8F0, 0x09090B, 0x52525B, 0x2563EB,
                0xFFFFFF, 0x059669, 0xD97706, 0xDC2626, 0xEAEFF5, false,
            ),
        }
    }
}

/// Complete GPUI color palette for a theme.
#[derive(Clone, Copy, Debug)]
pub struct ThemePalette {
    pub bg: Rgba,
    pub surface: Rgba,
    pub surface_alt: Rgba,
    pub titlebar: Rgba,
    pub border: Rgba,
    pub text: Rgba,
    pub text_muted: Rgba,
    pub accent: Rgba,
    pub accent_fg: Rgba,
    pub success: Rgba,
    pub warning: Rgba,
    pub danger: Rgba,
    pub hover: Rgba,
    pub is_dark: bool,
    pub qr_plate: Rgba,
    pub qr_module: Rgba,
}

impl ThemePalette {
    #[allow(clippy::too_many_arguments)]
    fn from_hex(
        bg: u32,
        surface: u32,
        surface_alt: u32,
        titlebar: u32,
        border: u32,
        text: u32,
        text_muted: u32,
        accent: u32,
        accent_fg: u32,
        success: u32,
        warning: u32,
        danger: u32,
        hover: u32,
        is_dark: bool,
    ) -> Self {
        Self {
            bg: rgb(bg),
            surface: rgb(surface),
            surface_alt: rgb(surface_alt),
            titlebar: rgb(titlebar),
            border: rgb(border),
            text: rgb(text),
            text_muted: rgb(text_muted),
            accent: rgb(accent),
            accent_fg: rgb(accent_fg),
            success: rgb(success),
            warning: rgb(warning),
            danger: rgb(danger),
            hover: rgb(hover),
            is_dark,
            // QR plates always remain crisp white + black for 100% camera readability.
            qr_plate: rgb(0xFFFFFF),
            qr_module: rgb(0x000000),
        }
    }

    pub fn accent_soft(&self) -> Hsla {
        let mut c: Hsla = self.accent.into();
        c.a = if self.is_dark { 0.16 } else { 0.12 };
        c
    }

    pub fn success_soft(&self) -> Hsla {
        let mut c: Hsla = self.success.into();
        c.a = if self.is_dark { 0.16 } else { 0.12 };
        c
    }

    pub fn danger_soft(&self) -> Hsla {
        let mut c: Hsla = self.danger.into();
        c.a = if self.is_dark { 0.18 } else { 0.12 };
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Computes perceptual relative luminance (0.0 .. 1.0) for a 24-bit RGB hex color.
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
        let mut current = AppThemeId::Obsidian;
        for _ in 0..6 {
            current = current.next();
        }
        assert_eq!(current, AppThemeId::Obsidian);
    }
}
