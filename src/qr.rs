//! Render a string as a QR code SVG for display in the popup.

use qrcode::QrCode;
use qrcode::render::svg;

pub fn svg_bytes(data: &str) -> Option<Vec<u8>> {
    let code = QrCode::new(data.as_bytes()).ok()?;
    let image = code
        .render::<svg::Color>()
        .min_dimensions(240, 240)
        // Fixed colors (not theme-aware) on purpose: QR codes need strong
        // contrast, and phone cameras prefer dark-on-light.
        .dark_color(svg::Color("#000000"))
        .light_color(svg::Color("#ffffff"))
        .build();
    Some(image.into_bytes())
}
