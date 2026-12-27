//! Interactive cloud-browser screen geometry.
//!
//! The PWA measures its visible stage and asks the control plane for an exact
//! remote viewport. Desktop keeps the 1080p fallback. Keeping the parser in
//! one place means the X server and the Chromium launch flags can never
//! disagree about the screen they are filling.

pub const DEFAULT_DESKTOP_SCREEN: (u32, u32) = (1920, 1080);
pub const DEFAULT_MOBILE_SCREEN: (u32, u32) = (414, 896);

const MIN_WIDTH: u32 = 320;
const MAX_WIDTH: u32 = 2560;
const MIN_HEIGHT: u32 = 360;
const MAX_HEIGHT: u32 = 1600;

/// Parses a `WIDTHxHEIGHT` value and clamps it to the supported interactive
/// range. Invalid input is `None`, never a silent zero-sized screen.
pub fn parse_screen_size(raw: &str) -> Option<(u32, u32)> {
    let (width, height) = raw.trim().split_once(['x', 'X'])?;
    let width = width.trim().parse::<u32>().ok()?;
    let height = height.trim().parse::<u32>().ok()?;
    if width == 0 || height == 0 {
        return None;
    }
    Some((
        width.clamp(MIN_WIDTH, MAX_WIDTH),
        height.clamp(MIN_HEIGHT, MAX_HEIGHT),
    ))
}

/// The screen the interactive runner should create.
///
/// `KERES_INTERACTIVE_SCREEN` wins when present (PWA sends the measured stage).
/// Older machines without it retain the previous mobile/desktop defaults.
pub fn interactive_screen_size() -> (u32, u32) {
    if let Ok(raw) = std::env::var("KERES_INTERACTIVE_SCREEN") {
        if let Some(size) = parse_screen_size(&raw) {
            return size;
        }
    }
    if std::env::var("KERES_INTERACTIVE_MOBILE").as_deref() == Ok("1") {
        DEFAULT_MOBILE_SCREEN
    } else {
        DEFAULT_DESKTOP_SCREEN
    }
}

/// Maximum Xvfb framebuffer edge used by the interactive runner.
pub const MAX_INTERACTIVE_FRAMEBUFFER: u32 = 4096;

/// Resolves the effective mobile device scale factor. Desktop remains at 1.
pub fn effective_interactive_scale(mobile: bool, requested: f64, css_size: (u32, u32)) -> f64 {
    if !mobile || !requested.is_finite() {
        return 1.0;
    }
    let requested = requested.clamp(1.0, 4.0);
    let max_width_scale = MAX_INTERACTIVE_FRAMEBUFFER as f64 / css_size.0.max(1) as f64;
    let max_height_scale = MAX_INTERACTIVE_FRAMEBUFFER as f64 / css_size.1.max(1) as f64;
    requested
        .min(max_width_scale)
        .min(max_height_scale)
        .max(1.0)
}

pub fn interactive_device_scale_factor() -> f64 {
    let mobile = std::env::var("KERES_INTERACTIVE_MOBILE").as_deref() == Ok("1");
    let requested = std::env::var("KERES_INTERACTIVE_DPR")
        .ok()
        .and_then(|value| value.trim().parse::<f64>().ok())
        .unwrap_or(1.0);
    effective_interactive_scale(mobile, requested, interactive_screen_size())
}

#[cfg(target_os = "linux")]
pub fn interactive_physical_screen_size() -> (u32, u32) {
    let (width, height) = interactive_screen_size();
    let scale = interactive_device_scale_factor();
    (
        ((width as f64 * scale).round() as u32).max(1),
        ((height as f64 * scale).round() as u32).max(1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_mobile_physical_size_but_not_desktop() {
        assert_eq!(effective_interactive_scale(false, 2.75, (393, 792)), 1.0);
        assert_eq!(effective_interactive_scale(true, 2.75, (393, 792)), 2.75);
        assert_eq!(
            effective_interactive_scale(true, 4.0, (1200, 1200)),
            4096.0 / 1200.0
        );
    }

    #[test]
    fn parses_common_viewports() {
        assert_eq!(parse_screen_size("430x792"), Some((430, 792)));
        assert_eq!(parse_screen_size(" 1920X1080 "), Some((1920, 1080)));
    }

    #[test]
    fn rejects_invalid_values() {
        assert_eq!(parse_screen_size(""), None);
        assert_eq!(parse_screen_size("430"), None);
        assert_eq!(parse_screen_size("0x792"), None);
        assert_eq!(parse_screen_size("430x0"), None);
        assert_eq!(parse_screen_size("widex792"), None);
    }

    #[test]
    fn clamps_out_of_range_values() {
        assert_eq!(parse_screen_size("100x100"), Some((320, 360)));
        assert_eq!(parse_screen_size("9999x9999"), Some((2560, 1600)));
    }
}
