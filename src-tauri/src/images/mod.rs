//! Sandbox-agnostic image operations used by Script steps and screenshot
//! tooling.
//!
//! This module never decides which paths are allowed: callers resolve paths
//! through their own sandbox first (the Script engine uses the workspace
//! resolver). It does enforce decode limits so a crafted image cannot exhaust
//! memory, and it never logs pixels or metadata.

use std::path::Path;

use image::{DynamicImage, GenericImageView, ImageFormat, Rgba, RgbaImage};

/// Input-file cap. Real screenshots are far smaller; this only stops a saved
/// file from turning a script step into an unbounded read.
pub const MAX_IMAGE_BYTES: u64 = 25 * 1024 * 1024;
/// Decoded-pixel cap (40 MP is larger than a 6K screenshot).
pub const MAX_IMAGE_PIXELS: u64 = 40_000_000;
/// Largest single dimension accepted.
pub const MAX_IMAGE_DIMENSION: u32 = 16_384;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageInfo {
    pub width: u32,
    pub height: u32,
    pub format: String,
}

/// A word/line box returned by the platform OCR engine. Coordinates are
/// pixels in the source image; the caller may pass them directly to `blur` or
/// `redact`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextBox {
    pub text: String,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Local OCR. Windows uses the built-in WinRT OCR engine; other platforms
/// return an explicit unsupported error instead of pretending.
#[cfg(windows)]
pub fn text_boxes(path: &Path) -> Result<Vec<TextBox>, String> {
    use windows::core::HSTRING;
    use windows::Graphics::Imaging::BitmapDecoder;
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::FileAccessMode;
    use windows::Storage::StorageFile;

    check_file(path)?;
    let source = path
        .to_str()
        .ok_or_else(|| error("image path is not valid UTF-8"))?
        .replace('/', "\\");
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(source))
        .map_err(|e| error(format!("unable to open image for OCR: {e}")))?
        .get()
        .map_err(|e| error(format!("unable to open image for OCR: {e}")))?;
    let stream = file
        .OpenAsync(FileAccessMode::Read)
        .map_err(|e| error(format!("unable to read image for OCR: {e}")))?
        .get()
        .map_err(|e| error(format!("unable to read image for OCR: {e}")))?;
    let decoder = BitmapDecoder::CreateAsync(&stream)
        .map_err(|e| error(format!("unable to decode image for OCR: {e}")))?
        .get()
        .map_err(|e| error(format!("unable to decode image for OCR: {e}")))?;
    let bitmap = decoder
        .GetSoftwareBitmapAsync()
        .map_err(|e| error(format!("unable to prepare image for OCR: {e}")))?
        .get()
        .map_err(|e| error(format!("unable to prepare image for OCR: {e}")))?;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .map_err(|e| error(format!("local OCR is unavailable: {e}")))?;
    let result = engine
        .RecognizeAsync(&bitmap)
        .map_err(|e| error(format!("OCR failed: {e}")))?
        .get()
        .map_err(|e| error(format!("OCR failed: {e}")))?;
    let lines = result
        .Lines()
        .map_err(|e| error(format!("OCR result unreadable: {e}")))?;
    let mut boxes = Vec::new();
    for line in lines {
        let words = line
            .Words()
            .map_err(|e| error(format!("OCR words unreadable: {e}")))?;
        for word in words {
            let text = word
                .Text()
                .map_err(|e| error(format!("OCR text unreadable: {e}")))?
                .to_string();
            if text.trim().is_empty() {
                continue;
            }
            let rect = word
                .BoundingRect()
                .map_err(|e| error(format!("OCR bounds unreadable: {e}")))?;
            let x = rect.X.max(0.0).round() as u32;
            let y = rect.Y.max(0.0).round() as u32;
            let width = rect.Width.max(1.0).round() as u32;
            let height = rect.Height.max(1.0).round() as u32;
            boxes.push(TextBox {
                text,
                x,
                y,
                width,
                height,
            });
        }
    }
    Ok(boxes)
}

#[cfg(not(windows))]
pub fn text_boxes(_path: &Path) -> Result<Vec<TextBox>, String> {
    Err(error(
        "local image text detection (OCR) is only available on Windows",
    ))
}

fn normalized_word(value: &str) -> String {
    value
        .trim()
        .trim_matches(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_' && ch != '-')
        .to_ascii_lowercase()
}

/// Find the first OCR word matching the requested word (case-insensitive,
/// punctuation-insensitive). Empty means no match.
pub fn find_text(path: &Path, needle: &str) -> Result<Option<TextBox>, String> {
    let needle = normalized_word(needle);
    if needle.is_empty() {
        return Err(error("image text search needs a non-empty word"));
    }
    Ok(text_boxes(path)?
        .into_iter()
        .find(|item| normalized_word(&item.text) == needle))
}

fn matching_boxes(path: &Path, needle: &str) -> Result<Vec<TextBox>, String> {
    let needle = normalized_word(needle);
    if needle.is_empty() {
        return Err(error("image text search needs a non-empty word"));
    }
    let boxes: Vec<TextBox> = text_boxes(path)?
        .into_iter()
        .filter(|item| normalized_word(&item.text) == needle)
        .collect();
    if boxes.is_empty() {
        return Err(error(format!(
            "no text matching \"{needle}\" was found in the image"
        )));
    }
    Ok(boxes)
}

/// Apply one operation to every matching OCR box, then save once. Blurring
/// each region separately would repeatedly re-read/re-encode the source and
/// lose earlier regions.
fn apply_text_regions(
    source: &Path,
    dest: &Path,
    needle: &str,
    sigma: Option<f32>,
    opaque: bool,
) -> Result<ImageInfo, String> {
    let boxes = matching_boxes(source, needle)?;
    let image = open(source)?;
    let (image_width, image_height) = image.dimensions();
    let mut base = image.to_rgba8();
    for item in boxes {
        let (x, y, width, height) = region(
            image_width,
            image_height,
            i64::from(item.x),
            i64::from(item.y),
            item.width,
            item.height,
        )?;
        if opaque {
            let fill = RgbaImage::from_pixel(width, height, Rgba([0, 0, 0, 255]));
            image::imageops::replace(&mut base, &fill, i64::from(x), i64::from(y));
        } else {
            let sub = image::imageops::crop_imm(&base, x, y, width, height).to_image();
            let blurred = image::imageops::blur(&sub, sigma.unwrap_or(8.0));
            image::imageops::replace(&mut base, &blurred, i64::from(x), i64::from(y));
        }
    }
    save(&DynamicImage::ImageRgba8(base), source, dest)?;
    Ok(ImageInfo {
        width: image_width,
        height: image_height,
        format: format_name(dest),
    })
}

pub fn blur_text(
    source: &Path,
    dest: &Path,
    needle: &str,
    sigma: f32,
) -> Result<ImageInfo, String> {
    if !sigma.is_finite() || sigma <= 0.0 || sigma > 100.0 {
        return Err(error("image blur sigma must be between 0 and 100"));
    }
    apply_text_regions(source, dest, needle, Some(sigma), false)
}

pub fn redact_text(source: &Path, dest: &Path, needle: &str) -> Result<ImageInfo, String> {
    apply_text_regions(source, dest, needle, None, true)
}

fn error(message: impl Into<String>) -> String {
    message.into()
}

fn check_file(path: &Path) -> Result<(), String> {
    let metadata =
        std::fs::metadata(path).map_err(|e| error(format!("unable to read image: {e}")))?;
    if !metadata.is_file() {
        return Err(error("image path is not a file"));
    }
    if metadata.len() > MAX_IMAGE_BYTES {
        return Err(error(format!(
            "image is larger than the {} MB limit",
            MAX_IMAGE_BYTES / 1024 / 1024
        )));
    }
    Ok(())
}

fn check_dimensions(width: u32, height: u32) -> Result<(), String> {
    if width == 0 || height == 0 {
        return Err(error("image has no pixels"));
    }
    if width > MAX_IMAGE_DIMENSION || height > MAX_IMAGE_DIMENSION {
        return Err(error(format!(
            "image dimensions exceed the {MAX_IMAGE_DIMENSION}px limit"
        )));
    }
    if u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS {
        return Err(error(format!(
            "image exceeds the {} megapixel limit",
            MAX_IMAGE_PIXELS / 1_000_000
        )));
    }
    Ok(())
}

fn dimensions(path: &Path) -> Result<(u32, u32), String> {
    check_file(path)?;
    let (width, height) = image::image_dimensions(path)
        .map_err(|e| error(format!("unable to read image dimensions: {e}")))?;
    check_dimensions(width, height)?;
    Ok((width, height))
}

fn format_name(path: &Path) -> String {
    ImageFormat::from_path(path)
        .map(|format| format!("{format:?}").to_ascii_lowercase())
        .unwrap_or_else(|_| "unknown".to_string())
}

pub fn info(path: &Path) -> Result<ImageInfo, String> {
    let (width, height) = dimensions(path)?;
    Ok(ImageInfo {
        width,
        height,
        format: format_name(path),
    })
}

fn open(path: &Path) -> Result<DynamicImage, String> {
    dimensions(path)?;
    image::open(path).map_err(|e| error(format!("unable to decode image: {e}")))
}

fn save(image: &DynamicImage, source: &Path, dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| error(format!("unable to create image folder: {e}")))?;
    }
    let format = ImageFormat::from_path(dest)
        .or_else(|_| ImageFormat::from_path(source))
        .map_err(|_| error("unable to choose an image output format"))?;
    image
        .save_with_format(dest, format)
        .map_err(|e| error(format!("unable to write image: {e}")))
}

fn region(
    width: u32,
    height: u32,
    x: i64,
    y: i64,
    w: u32,
    h: u32,
) -> Result<(u32, u32, u32, u32), String> {
    if w == 0 || h == 0 {
        return Err(error(
            "image crop width and height must be greater than zero",
        ));
    }
    if x < 0 || y < 0 {
        return Err(error("image crop coordinates must not be negative"));
    }
    let x = x as u32;
    let y = y as u32;
    if x >= width || y >= height {
        return Err(error("image crop starts outside the image"));
    }
    Ok((x, y, w.min(width - x), h.min(height - y)))
}

pub fn crop(
    source: &Path,
    dest: &Path,
    x: i64,
    y: i64,
    width: u32,
    height: u32,
) -> Result<ImageInfo, String> {
    let image = open(source)?;
    let (image_width, image_height) = image.dimensions();
    let (x, y, width, height) = region(image_width, image_height, x, y, width, height)?;
    let cropped = image.crop_imm(x, y, width, height);
    save(&cropped, source, dest)?;
    Ok(ImageInfo {
        width,
        height,
        format: format_name(dest),
    })
}

pub fn resize(source: &Path, dest: &Path, width: u32, height: u32) -> Result<ImageInfo, String> {
    check_dimensions(width, height)?;
    let image = open(source)?;
    let resized = image.resize_exact(width, height, image::imageops::FilterType::Lanczos3);
    save(&resized, source, dest)?;
    Ok(ImageInfo {
        width,
        height,
        format: format_name(dest),
    })
}

/// Blur one rectangular region, leaving the rest of the image untouched.
pub fn blur(
    source: &Path,
    dest: &Path,
    x: i64,
    y: i64,
    width: u32,
    height: u32,
    sigma: f32,
) -> Result<ImageInfo, String> {
    if !sigma.is_finite() || sigma <= 0.0 || sigma > 100.0 {
        return Err(error("image blur sigma must be between 0 and 100"));
    }
    let image = open(source)?;
    let (image_width, image_height) = image.dimensions();
    let (x, y, width, height) = region(image_width, image_height, x, y, width, height)?;
    let mut base = image.to_rgba8();
    let sub = image::imageops::crop_imm(&base, x, y, width, height).to_image();
    let blurred = image::imageops::blur(&sub, sigma);
    image::imageops::replace(&mut base, &blurred, i64::from(x), i64::from(y));
    save(&DynamicImage::ImageRgba8(base), source, dest)?;
    Ok(ImageInfo {
        width: image_width,
        height: image_height,
        format: format_name(dest),
    })
}

/// Opaque redaction (solid black). Blur alone can be reversed enough to leak
/// text; redaction is the privacy-safe option.
pub fn redact(
    source: &Path,
    dest: &Path,
    x: i64,
    y: i64,
    width: u32,
    height: u32,
) -> Result<ImageInfo, String> {
    let image = open(source)?;
    let (image_width, image_height) = image.dimensions();
    let (x, y, width, height) = region(image_width, image_height, x, y, width, height)?;
    let mut base = image.to_rgba8();
    let fill = RgbaImage::from_pixel(width, height, Rgba([0, 0, 0, 255]));
    image::imageops::replace(&mut base, &fill, i64::from(x), i64::from(y));
    save(&DynamicImage::ImageRgba8(base), source, dest)?;
    Ok(ImageInfo {
        width: image_width,
        height: image_height,
        format: format_name(dest),
    })
}

/// Re-encode the image. Metadata (EXIF, text chunks, ICC profiles) is not
/// carried by the decoder's pixel buffer, so this is the explicit strip
/// operation. The image is decoded and checked first, so a bomb is refused
/// before it reaches the encoder.
pub fn strip_metadata(source: &Path, dest: &Path) -> Result<ImageInfo, String> {
    let image = open(source)?;
    let (width, height) = image.dimensions();
    save(&image, source, dest)?;
    Ok(ImageInfo {
        width,
        height,
        format: format_name(dest),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn temp_png(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("keres-image-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    fn sample(path: &Path) {
        let mut image = RgbaImage::new(20, 10);
        for (x, y, pixel) in image.enumerate_pixels_mut() {
            *pixel = Rgba([x as u8, y as u8, 40, 255]);
        }
        image.save(path).unwrap();
    }

    #[test]
    fn crop_resize_and_info_use_real_pixels() {
        let source = temp_png("crop-source.png");
        sample(&source);
        let cropped = temp_png("crop-out.png");
        let info = crop(&source, &cropped, 2, 3, 5, 4).unwrap();
        assert_eq!((info.width, info.height), (5, 4));
        let image = image::open(&cropped).unwrap();
        assert_eq!(image.dimensions(), (5, 4));
        let resized = temp_png("resize-out.png");
        let info = resize(&source, &resized, 8, 8).unwrap();
        assert_eq!((info.width, info.height), (8, 8));
    }

    #[test]
    fn redact_is_opaque_black_and_blur_changes_only_the_region() {
        let source = temp_png("redact-source.png");
        sample(&source);
        let redacted = temp_png("redact-out.png");
        redact(&source, &redacted, 0, 0, 5, 5).unwrap();
        let image = image::open(&redacted).unwrap().to_rgba8();
        assert_eq!(image.get_pixel(0, 0), &Rgba([0, 0, 0, 255]));
        assert_eq!(image.get_pixel(19, 9), &Rgba([19, 9, 40, 255]));

        let blurred = temp_png("blur-out.png");
        blur(&source, &blurred, 0, 0, 5, 5, 2.0).unwrap();
        let image = image::open(&blurred).unwrap().to_rgba8();
        assert_eq!(image.get_pixel(19, 9), &Rgba([19, 9, 40, 255]));
    }

    #[test]
    fn bounds_are_clamped_and_impossible_regions_refused() {
        let source = temp_png("bounds-source.png");
        sample(&source);
        let dest = temp_png("bounds-out.png");
        let info = crop(&source, &dest, 15, 5, 100, 100).unwrap();
        assert_eq!((info.width, info.height), (5, 5));
        assert!(crop(&source, &dest, 50, 0, 1, 1).is_err());
        assert!(crop(&source, &dest, 0, 0, 0, 1).is_err());
    }

    #[test]
    fn local_ocr_finds_a_word_when_a_fixture_is_supplied() {
        let Some(path) = std::env::var_os("KERES_IMAGE_OCR_TEST").map(std::path::PathBuf::from)
        else {
            return;
        };
        let boxes = match text_boxes(&path) {
            Ok(boxes) => boxes,
            Err(error) if error.contains("only available on Windows") => return,
            Err(error) => panic!("OCR failed: {error}"),
        };
        assert!(
            boxes
                .iter()
                .any(|item| normalized_word(&item.text) == "politics"),
            "OCR did not find politics in {path:?}: {:?}",
            boxes.iter().map(|item| &item.text).collect::<Vec<_>>()
        );
        let found = find_text(&path, "Politics!")
            .expect("find_text")
            .expect("politics");
        assert!(found.width > 0 && found.height > 0);
    }

    #[test]
    fn oversized_files_are_refused_before_decoding() {
        let path = temp_png("too-big.png");
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(MAX_IMAGE_BYTES + 1).unwrap();
        assert!(info(&path).is_err());
    }
}
