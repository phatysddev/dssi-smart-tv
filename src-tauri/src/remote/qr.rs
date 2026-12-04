use crate::error::{AppError, AppResult};
use qrcode::render::svg;
use qrcode::{EcLevel, QrCode};

/// Generates a crisp offline SVG QR code without calling any external network API (FR-4.1).
pub fn generate_qr_svg(content: &str) -> AppResult<String> {
    let code = QrCode::with_error_correction_level(content.as_bytes(), EcLevel::L).map_err(
        |err| {
            eprintln!("[remote] QR code generation failed: {err}");
            AppError::Remote("ไม่สามารถสร้าง QR Code สำหรับจับคู่รีโมทได้".to_string())
        },
    )?;

    let svg_markup = code
        .render::<svg::Color<'_>>()
        .quiet_zone(true)
        .dark_color(svg::Color("#09090b"))
        .light_color(svg::Color("#ffffff"))
        .build();

    Ok(svg_markup)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_offline_svg_qr_code() {
        let svg = generate_qr_svg("http://192.168.1.45:8765/?t=A7K9M2P4Q8").unwrap();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("</svg>"));
        assert!(svg.contains("viewBox="));
        assert!(svg.contains("#09090b"));
    }
}
