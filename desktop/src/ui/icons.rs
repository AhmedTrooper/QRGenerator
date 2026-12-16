//! Inline Lucide SVG icons rendered natively by GPUI via alpha-mask tinting.
//!
//! Icon assets are from `lucide-static` v1.92.0 (ISC, with MIT-derived icons;
//! see `desktop/assets/lucide/LICENSE`).

use gpui::{Hsla, Pixels, Svg, prelude::*, svg};

/// Lucide icons embedded in the desktop binary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LucideIcon {
    QrCode,
    Link2,
    Radio,
    UploadCloud,
    ClipboardPaste,
    Copy,
    Download,
    Play,
    Trash2,
    Wifi,
    Power,
    Palette,
    Minus,
    Maximize2,
    Minimize2,
    X,
    FilePlus,
    Squircle,
}

impl LucideIcon {
    /// Raw Lucide SVG bytes used by GPUI's hash-cached SVG renderer.
    pub const fn data(self) -> &'static [u8] {
        match self {
            Self::QrCode => include_bytes!("../../assets/lucide/qr-code.svg"),
            Self::Link2 => include_bytes!("../../assets/lucide/link-2.svg"),
            Self::Radio => include_bytes!("../../assets/lucide/radio.svg"),
            Self::UploadCloud => include_bytes!("../../assets/lucide/upload-cloud.svg"),
            Self::ClipboardPaste => include_bytes!("../../assets/lucide/clipboard-paste.svg"),
            Self::Copy => include_bytes!("../../assets/lucide/copy.svg"),
            Self::Download => include_bytes!("../../assets/lucide/download.svg"),
            Self::Play => include_bytes!("../../assets/lucide/play.svg"),
            Self::Trash2 => include_bytes!("../../assets/lucide/trash-2.svg"),
            Self::Wifi => include_bytes!("../../assets/lucide/wifi.svg"),
            Self::Power => include_bytes!("../../assets/lucide/power.svg"),
            Self::Palette => include_bytes!("../../assets/lucide/palette.svg"),
            Self::Minus => include_bytes!("../../assets/lucide/minus.svg"),
            Self::Maximize2 => include_bytes!("../../assets/lucide/maximize-2.svg"),
            Self::Minimize2 => include_bytes!("../../assets/lucide/minimize-2.svg"),
            Self::X => include_bytes!("../../assets/lucide/x.svg"),
            Self::FilePlus => include_bytes!("../../assets/lucide/file-plus.svg"),
            Self::Squircle => include_bytes!("../../assets/lucide/squircle.svg"),
        }
    }
}

/// Build a non-shrinking Lucide SVG icon tinted with the active theme color.
pub fn lucide_icon(icon: LucideIcon, size: Pixels, color: impl Into<Hsla>) -> Svg {
    svg()
        .data(icon.data())
        .size(size)
        .flex_none()
        .text_color(color)
}
