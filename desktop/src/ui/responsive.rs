use gpui::{Pixels, Size, px};

/// Responsive display tiers from narrow mobile windows up to 8K monitors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewportClass {
    Mobile,
    Tablet,
    Pc,
    TwoK,
    FourK,
    EightK,
}

impl ViewportClass {
    pub fn from_width(width_px: f32) -> Self {
        if width_px < 640.0 {
            Self::Mobile
        } else if width_px < 1024.0 {
            Self::Tablet
        } else if width_px < 1920.0 {
            Self::Pc
        } else if width_px < 2880.0 {
            Self::TwoK
        } else if width_px < 5120.0 {
            Self::FourK
        } else {
            Self::EightK
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Mobile => "Mobile",
            Self::Tablet => "Tablet",
            Self::Pc => "PC",
            Self::TwoK => "2K",
            Self::FourK => "4K",
            Self::EightK => "8K",
        }
    }
}

/// Fluid layout geometry derived from the current GPUI window viewport size.
#[derive(Clone, Copy, Debug)]
pub struct LayoutMetrics {
    pub viewport_class: ViewportClass,
    pub is_stacked: bool,
    pub compact_titlebar: bool,
    pub scale: f32,
    pub titlebar_height: Pixels,
    pub outer_pad: Pixels,
    pub card_pad: Pixels,
    pub gap: Pixels,
    pub text_xs: Pixels,
    pub text_sm: Pixels,
    pub text_base: Pixels,
    pub text_lg: Pixels,
    pub qr_size: Pixels,
    pub max_content_width: Pixels,
    pub button_height: Pixels,
}

impl LayoutMetrics {
    pub fn from_size(size: Size<Pixels>) -> Self {
        let width_f32: f32 = size.width.into();
        let height_f32: f32 = size.height.into();
        let viewport_class = ViewportClass::from_width(width_f32);

        let scale = match viewport_class {
            ViewportClass::Mobile => 0.90,
            ViewportClass::Tablet => 0.96,
            ViewportClass::Pc => 1.00,
            ViewportClass::TwoK => 1.18,
            ViewportClass::FourK => 1.48,
            ViewportClass::EightK => 2.15,
        };

        let is_stacked = matches!(
            viewport_class,
            ViewportClass::Mobile | ViewportClass::Tablet
        );
        let compact_titlebar = matches!(viewport_class, ViewportClass::Mobile);

        // Keep the QR code large and crisp while guaranteeing it fits within shorter heights.
        let ideal_qr = match viewport_class {
            ViewportClass::Mobile => (width_f32 - 76.0).clamp(180.0, 260.0),
            ViewportClass::Tablet => (width_f32 * 0.42).clamp(240.0, 310.0),
            ViewportClass::Pc => 310.0,
            ViewportClass::TwoK => 390.0,
            ViewportClass::FourK => 520.0,
            ViewportClass::EightK => 780.0,
        };
        let max_qr_for_height = (height_f32 * 0.56).max(170.0);
        let qr_size = px(ideal_qr.min(max_qr_for_height));

        let max_content_width = match viewport_class {
            ViewportClass::Mobile => px(640.0),
            ViewportClass::Tablet => px(960.0),
            ViewportClass::Pc => px(1480.0),
            ViewportClass::TwoK => px(2040.0),
            ViewportClass::FourK => px(3100.0),
            ViewportClass::EightK => px(5600.0),
        };

        Self {
            viewport_class,
            is_stacked,
            compact_titlebar,
            scale,
            titlebar_height: px((40.0 * scale).round()),
            outer_pad: px((16.0 * scale).round()),
            card_pad: px((16.0 * scale).round()),
            gap: px((14.0 * scale).round()),
            text_xs: px((11.5 * scale).round()),
            text_sm: px((13.0 * scale).round()),
            text_base: px((14.5 * scale).round()),
            text_lg: px((17.0 * scale).round()),
            qr_size,
            max_content_width,
            button_height: px((34.0 * scale).round()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    #[test]
    fn classifies_all_six_breakpoints() {
        assert_eq!(ViewportClass::from_width(375.0), ViewportClass::Mobile);
        assert_eq!(ViewportClass::from_width(768.0), ViewportClass::Tablet);
        assert_eq!(ViewportClass::from_width(1440.0), ViewportClass::Pc);
        assert_eq!(ViewportClass::from_width(2560.0), ViewportClass::TwoK);
        assert_eq!(ViewportClass::from_width(3840.0), ViewportClass::FourK);
        assert_eq!(ViewportClass::from_width(7680.0), ViewportClass::EightK);
    }

    #[test]
    fn metrics_scale_monotonically_from_mobile_to_8k() {
        let viewports = [
            size(px(375.0), px(812.0)),
            size(px(768.0), px(1024.0)),
            size(px(1440.0), px(900.0)),
            size(px(2560.0), px(1440.0)),
            size(px(3840.0), px(2160.0)),
            size(px(7680.0), px(4320.0)),
        ];

        let metrics: Vec<LayoutMetrics> = viewports
            .into_iter()
            .map(LayoutMetrics::from_size)
            .collect();

        assert!(metrics[0].is_stacked);
        assert!(metrics[1].is_stacked);
        assert!(!metrics[2].is_stacked);

        for pair in metrics.windows(2) {
            let a_font: f32 = pair[0].text_base.into();
            let b_font: f32 = pair[1].text_base.into();
            let a_qr: f32 = pair[0].qr_size.into();
            let b_qr: f32 = pair[1].qr_size.into();
            assert!(a_font < b_font, "expected {a_font} < {b_font}");
            assert!(a_qr <= b_qr, "expected {a_qr} <= {b_qr}");
        }
    }
}
