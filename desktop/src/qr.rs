use anyhow::{Context, bail};
use qrcode::{Color, EcLevel, QrCode};

/// Error correction level for generated QR codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QrEcLevel {
    Low,
    Medium,
    Quartile,
    High,
}

impl QrEcLevel {
    /// Returns all supported error correction levels in ascending order.
    pub const fn all() -> [Self; 4] {
        [Self::Low, Self::Medium, Self::Quartile, Self::High]
    }

    /// Short single-letter label used in compact UI controls.
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Low => "L",
            Self::Medium => "M",
            Self::Quartile => "Q",
            Self::High => "H",
        }
    }

    /// Descriptive label showing approximate recovery capacity.
    pub const fn description(self) -> &'static str {
        match self {
            Self::Low => "L (7%)",
            Self::Medium => "M (15%)",
            Self::Quartile => "Q (25%)",
            Self::High => "H (30%)",
        }
    }

    const fn to_qrcode(self) -> EcLevel {
        match self {
            Self::Low => EcLevel::L,
            Self::Medium => EcLevel::M,
            Self::Quartile => EcLevel::Q,
            Self::High => EcLevel::H,
        }
    }
}

/// Rasterized boolean QR matrix ready for GPU rendering or SVG export.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QrMatrix {
    pub width: usize,
    pub modules: Vec<bool>,
    pub payload: String,
    pub ec_level: QrEcLevel,
}

impl QrMatrix {
    /// Generates a QR matrix for `payload` with the requested error correction level.
    pub fn generate(payload: &str, ec_level: QrEcLevel) -> anyhow::Result<Self> {
        if payload.is_empty() {
            bail!("QR payload cannot be empty");
        }

        let code = QrCode::with_error_correction_level(payload.as_bytes(), ec_level.to_qrcode())
            .context("Failed to encode payload as QR code (text may exceed QR capacity)")?;

        let width = code.width();
        let modules = code
            .to_colors()
            .into_iter()
            .map(|c| matches!(c, Color::Dark))
            .collect();

        Ok(Self {
            width,
            modules,
            payload: payload.to_string(),
            ec_level,
        })
    }

    /// Returns true when the module at `(x, y)` is dark.
    pub fn is_dark(&self, x: usize, y: usize) -> bool {
        if x >= self.width || y >= self.width {
            return false;
        }
        self.modules
            .get(y * self.width + x)
            .copied()
            .unwrap_or(false)
    }

    /// Exports the QR code as a crisp, self-contained SVG document.
    pub fn to_svg(&self, quiet_zone: usize) -> String {
        let total = self.width + quiet_zone * 2;
        let mut svg = String::with_capacity(self.modules.len() * 12 + 256);
        svg.push_str(&format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {total} {total}" shape-rendering="crispEdges"><rect width="{total}" height="{total}" fill="#ffffff"/>"##
        ));

        for y in 0..self.width {
            let mut x = 0;
            while x < self.width {
                if !self.is_dark(x, y) {
                    x += 1;
                    continue;
                }
                // Merge horizontal dark runs to keep exported SVG compact.
                let start_x = x;
                while x < self.width && self.is_dark(x, y) {
                    x += 1;
                }
                let run_len = x - start_x;
                svg.push_str(&format!(
                    r##"<rect x="{}" y="{}" width="{run_len}" height="1" fill="#000000"/>"##,
                    start_x + quiet_zone,
                    y + quiet_zone
                ));
            }
        }

        svg.push_str("</svg>");
        svg
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_payload() {
        let err = QrMatrix::generate("", QrEcLevel::Medium).unwrap_err();
        assert!(err.to_string().contains("empty"));
    }

    #[test]
    fn generates_matrix_across_all_ec_levels() {
        let url = "https://gpui.rs/docs/";
        for level in QrEcLevel::all() {
            let matrix = QrMatrix::generate(url, level).expect("should encode URL");
            assert!(matrix.width >= 21);
            assert_eq!(matrix.modules.len(), matrix.width * matrix.width);
            assert_eq!(matrix.payload, url);
            assert_eq!(matrix.ec_level, level);
            // Top-left finder corner module must always be dark.
            assert!(matrix.is_dark(0, 0));
            assert!(!matrix.is_dark(matrix.width, 0));
        }
    }

    #[test]
    fn supports_unicode_and_multiline_text() {
        let payload = "Hello mobile!\nLine 2: বাংলা + 🚀";
        let matrix = QrMatrix::generate(payload, QrEcLevel::Quartile).expect("unicode QR");
        assert!(matrix.width >= 25);
        assert_eq!(matrix.payload, payload);
    }

    #[test]
    fn exports_valid_crisp_svg() {
        let matrix = QrMatrix::generate("http://192.168.1.42:7878/f/abc", QrEcLevel::Medium)
            .expect("should encode");
        let svg = matrix.to_svg(2);
        let expected_vb = format!("viewBox=\"0 0 {} {}\"", matrix.width + 4, matrix.width + 4);
        assert!(svg.starts_with("<svg "));
        assert!(svg.contains(&expected_vb));
        assert!(svg.contains("shape-rendering=\"crispEdges\""));
        assert!(svg.ends_with("</svg>"));
    }
}
