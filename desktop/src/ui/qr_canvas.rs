use gpui::{Bounds, IntoElement, Pixels, Styled, canvas, fill, point, px, size};

use crate::qr::QrMatrix;
use crate::ui::theme::ThemePalette;

/// Renders a pixel-snapped QR code onto a crisp white quiet-zone plate using GPUI quads.
pub fn render_qr_canvas(
    matrix: Option<QrMatrix>,
    target_size: Pixels,
    palette: ThemePalette,
) -> impl IntoElement {
    let quiet_zone = 2usize;

    canvas(
        |_bounds, _window, _cx| {},
        move |bounds, _prepaint, window, _cx| {
            // Paint crisp high-contrast white quiet-zone plate first.
            window.paint_quad(fill(bounds, palette.qr_plate));

            let Some(ref qr) = matrix else {
                return;
            };

            let total_modules = qr.width + quiet_zone * 2;
            if total_modules == 0 {
                return;
            }

            let avail_w: f32 = bounds.size.width.into();
            let avail_h: f32 = bounds.size.height.into();
            let min_side = avail_w.min(avail_h);

            // Snap each module to whole logical pixels so modules align without hairlines.
            let module_px = (min_side / total_modules as f32).floor().max(1.0);
            let drawn_side = module_px * total_modules as f32;
            let offset_x = f32::from(bounds.origin.x) + ((avail_w - drawn_side) * 0.5).floor();
            let offset_y = f32::from(bounds.origin.y) + ((avail_h - drawn_side) * 0.5).floor();

            for y in 0..qr.width {
                let mut x = 0;
                while x < qr.width {
                    if !qr.is_dark(x, y) {
                        x += 1;
                        continue;
                    }
                    // Batch adjacent dark modules on the same row into one quad for speed.
                    let start_x = x;
                    while x < qr.width && qr.is_dark(x, y) {
                        x += 1;
                    }
                    let run = (x - start_x) as f32;
                    let quad_bounds = Bounds::new(
                        point(
                            px(offset_x + (start_x + quiet_zone) as f32 * module_px),
                            px(offset_y + (y + quiet_zone) as f32 * module_px),
                        ),
                        size(px(run * module_px), px(module_px)),
                    );
                    window.paint_quad(fill(quad_bounds, palette.qr_module));
                }
            }
        },
    )
    .w(target_size)
    .h(target_size)
}
