//! The size a page may be drawn at.

/// Device pixels a side.
pub(crate) const MAX_SIDE: u16 = 8192;

pub(crate) fn dimensions(code: &str, width: u32, height: u32) -> Result<(), String> {
    within(
        format_args!("{code}: a page"),
        width,
        height,
        u32::from(MAX_SIDE),
    )
}

pub(crate) fn within(
    code: impl std::fmt::Display,
    width: u32,
    height: u32,
    limit: u32,
) -> Result<(), String> {
    if width == 0 || height == 0 || width.max(height) > limit {
        return Err(format!(
            "{code} is 1 to {limit} pixels a side, not {width}x{height}"
        ));
    }
    Ok(())
}

pub(crate) fn validate(width: u16, height: u16, scale: f32) -> Result<(), String> {
    dimensions("VIEW_VIEWPORT", width.into(), height.into())?;
    if !scale.is_finite() || scale <= 0.0 {
        return Err(format!(
            "VIEW_VIEWPORT: {width}x{height} needs a finite positive scale, got {scale}"
        ));
    }
    Ok(())
}
