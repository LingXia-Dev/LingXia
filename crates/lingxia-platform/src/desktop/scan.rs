use crate::traits::media_interaction::{ScanCodeRequest, ScanType};
use lingxia_error::Error;
use rxing::{BarcodeFormat, DecodeHints};

/// Desktop implementation of scan_code: opens a file dialog to pick an image, then scans it.
pub async fn scan_code_desktop(request: ScanCodeRequest) -> Result<String, Error> {
    let scan_types = request.scan_types.clone();
    let result = crate::rt::blocking(move || pick_and_scan(&scan_types)).await?;
    let (scan_result, scan_type) = result.ok_or_else(|| Error::business(2000, "scan canceled"))?;
    Ok(format!(
        r#"{{"scanResult":"{}","scanType":"{}"}}"#,
        escape_json(&scan_result),
        escape_json(&scan_type)
    ))
}

fn pick_and_scan(scan_types: &[ScanType]) -> Result<Option<(String, String)>, Error> {
    let file = rfd::FileDialog::new()
        .add_filter(
            "Images",
            &["png", "jpg", "jpeg", "bmp", "gif", "webp", "tiff", "tif"],
        )
        .set_title("Select image to scan")
        .pick_file();

    let path = match file {
        Some(p) => p,
        None => return Ok(None),
    };

    let image = image::open(&path)
        .map_err(|e| Error::internal(format!("Failed to open image: {}", e)))?
        .to_luma8();
    scan_luma(image.as_raw(), image.width(), image.height(), scan_types).map(Some)
}

fn scan_luma(
    luma: &[u8],
    width: u32,
    height: u32,
    scan_types: &[ScanType],
) -> Result<(String, String), Error> {
    let formats = build_hints(scan_types);
    let unfiltered = formats.is_empty();
    let mut hints = DecodeHints::default();
    if !unfiltered {
        hints.PossibleFormats = Some(formats.into_iter().collect());
    }
    match rxing::helpers::detect_in_luma_slice_with_hints(luma, width, height, None, &mut hints) {
        Ok(result) => Ok((
            result.getText().to_string(),
            format_to_type_string(result.getBarcodeFormat()),
        )),
        Err(_) if unfiltered => Err(Error::internal(
            "No barcode or QR code found in image".to_string(),
        )),
        Err(_) => Err(Error::internal(
            "No code matching requested scan types found in image".to_string(),
        )),
    }
}

fn build_hints(scan_types: &[ScanType]) -> Vec<BarcodeFormat> {
    let mut formats = Vec::new();
    for t in scan_types {
        match t {
            ScanType::Aztec => formats.push(BarcodeFormat::AZTEC),
            ScanType::Code128 => formats.push(BarcodeFormat::CODE_128),
            ScanType::Code39 => formats.push(BarcodeFormat::CODE_39),
            ScanType::Code93 => formats.push(BarcodeFormat::CODE_93),
            ScanType::Codabar => formats.push(BarcodeFormat::CODABAR),
            ScanType::DataMatrix => formats.push(BarcodeFormat::DATA_MATRIX),
            ScanType::Ean13 => formats.push(BarcodeFormat::EAN_13),
            ScanType::Ean8 => formats.push(BarcodeFormat::EAN_8),
            ScanType::Itf => formats.push(BarcodeFormat::ITF),
            ScanType::Pdf417 => formats.push(BarcodeFormat::PDF_417),
            ScanType::QrCode => formats.push(BarcodeFormat::QR_CODE),
            ScanType::UpcA => formats.push(BarcodeFormat::UPC_A),
            ScanType::UpcE => formats.push(BarcodeFormat::UPC_E),
        }
    }
    formats
}

fn format_to_type_string(format: &BarcodeFormat) -> String {
    match format {
        BarcodeFormat::AZTEC => "aztec",
        BarcodeFormat::CODE_128 => "code_128",
        BarcodeFormat::CODE_39 => "code_39",
        BarcodeFormat::CODE_93 => "code_93",
        BarcodeFormat::CODABAR => "codabar",
        BarcodeFormat::DATA_MATRIX => "data_matrix",
        BarcodeFormat::EAN_13 => "ean_13",
        BarcodeFormat::EAN_8 => "ean_8",
        BarcodeFormat::ITF => "itf",
        BarcodeFormat::PDF_417 => "pdf417",
        BarcodeFormat::QR_CODE => "qr_code",
        BarcodeFormat::UPC_A => "upc_a",
        BarcodeFormat::UPC_E => "upc_e",
        _ => "unknown",
    }
    .to_string()
}

fn escape_json(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A QR code on a wide canvas, so a width/height mix-up cannot decode.
    fn wide_qr(text: &str) -> (Vec<u8>, u32, u32) {
        let code = qrcode::QrCode::new(text).unwrap();
        let modules = code.width();
        let colors = code.to_colors();
        let (scale, quiet) = (8, 4);
        let side = (modules + 2 * quiet) * scale;
        let (width, height) = (side * 3, side);
        let mut luma = vec![255u8; width * height];
        for y in 0..modules {
            for x in 0..modules {
                if colors[y * modules + x] == qrcode::Color::Dark {
                    for dy in 0..scale {
                        let row = (y + quiet) * scale + dy;
                        let col = side + (x + quiet) * scale;
                        luma[row * width + col..row * width + col + scale].fill(0);
                    }
                }
            }
        }
        (luma, width as u32, height as u32)
    }

    #[test]
    fn decodes_a_qr_code_off_a_non_square_image() {
        let (luma, width, height) = wide_qr("lingxia://scan");
        let hit = scan_luma(&luma, width, height, &[]).unwrap();
        assert_eq!(hit, ("lingxia://scan".to_string(), "qr_code".to_string()));
        let hit = scan_luma(&luma, width, height, &[ScanType::Ean13, ScanType::QrCode]).unwrap();
        assert_eq!(hit.1, "qr_code");
    }

    #[test]
    fn requested_types_exclude_other_codes() {
        let (luma, width, height) = wide_qr("lingxia://scan");
        let err = scan_luma(&luma, width, height, &[ScanType::Ean13]).unwrap_err();
        assert!(err.to_string().contains("matching requested scan types"));
    }
}
