use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView, ImageFormat};
use std::fs;
use std::path::{Path, PathBuf};

/// Maximum pixel height for card preview thumbnails (~2.5x of 72px logical height for crisp HiDPI).
pub const THUMB_MAX_HEIGHT: u32 = 200;
/// Maximum pixel width for wide panoramas/ultrawide screenshots.
pub const THUMB_MAX_WIDTH: u32 = 640;

/// Compute deterministic thumbnail path `<data_dir>/thumbs/<key>.png` for an image path.
/// Uses the image hash stem for images inside `<data_dir>/images/`, and a path hash for external files.
pub fn thumb_path_for(data_dir: &Path, image_path: &Path) -> PathBuf {
    let images_dir = data_dir.join("images");
    if image_path.starts_with(&images_dir) {
        let stem = image_path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("img");
        data_dir.join("thumbs").join(format!("{}.png", stem))
    } else {
        let key = crate::models::item::compute_hash_bytes(
            image_path.to_string_lossy().as_bytes(),
        );
        data_dir.join("thumbs").join(format!("ext_{}.png", key))
    }
}

/// Generate a lightweight thumbnail from encoded image bytes (if not already present on disk).
/// Returns the thumbnail path on success.
pub fn ensure_thumb_from_bytes(
    data_dir: &Path,
    image_path: &Path,
    encoded_bytes: &[u8],
) -> Option<PathBuf> {
    let dest = thumb_path_for(data_dir, image_path);
    if dest.is_file() {
        return Some(dest);
    }
    let img = image::load_from_memory(encoded_bytes).ok()?;
    save_resized_thumb(&img, &dest)
}

/// Generate a lightweight thumbnail from an existing image file on disk (if not already present).
pub fn ensure_thumb_from_file(data_dir: &Path, image_path: &Path) -> Option<PathBuf> {
    if !image_path.is_file() {
        return None;
    }
    let dest = thumb_path_for(data_dir, image_path);
    if dest.is_file() {
        return Some(dest);
    }
    let bytes = fs::read(image_path).ok()?;
    let img = image::load_from_memory(&bytes).ok()?;
    save_resized_thumb(&img, &dest)
}

/// Delete the companion thumbnail when an image item is removed.
pub fn remove_thumb_for(data_dir: &Path, image_path: &Path) {
    let dest = thumb_path_for(data_dir, image_path);
    let _ = fs::remove_file(dest);
}

fn save_resized_thumb(img: &DynamicImage, dest: &Path) -> Option<PathBuf> {
    if let Some(parent) = dest.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let (w, h) = img.dimensions();
    let resized = if h > THUMB_MAX_HEIGHT || w > THUMB_MAX_WIDTH {
        img.resize(THUMB_MAX_WIDTH, THUMB_MAX_HEIGHT, FilterType::Triangle)
    } else {
        img.clone()
    };

    // Write atomically via a temporary sibling file so GPUI never reads a half-written PNG
    let tmp = dest.with_extension("png.tmp");
    if resized.save_with_format(&tmp, ImageFormat::Png).is_ok() {
        if fs::rename(&tmp, dest).is_ok() {
            return Some(dest.to_path_buf());
        }
        let _ = fs::remove_file(&tmp);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};
    use std::io::Cursor;

    #[test]
    fn test_thumb_downscales_preserving_aspect_ratio() {
        let tmp_dir = std::env::temp_dir().join(format!("snappaste_thumb_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(tmp_dir.join("images")).unwrap();

        // Create a 1600x800 test PNG
        let src_img = DynamicImage::ImageRgba8(ImageBuffer::from_pixel(
            1600,
            800,
            Rgba([22, 119, 255, 255]),
        ));
        let mut buf = Vec::new();
        src_img
            .write_to(&mut Cursor::new(&mut buf), ImageFormat::Png)
            .unwrap();

        let orig_path = tmp_dir.join("images").join("wide_shot.png");
        fs::write(&orig_path, &buf).unwrap();

        let thumb = ensure_thumb_from_bytes(&tmp_dir, &orig_path, &buf).unwrap();
        assert!(thumb.is_file());

        let decoded = image::open(&thumb).unwrap();
        let (tw, th) = decoded.dimensions();
        assert!(th <= THUMB_MAX_HEIGHT);
        assert!(tw <= THUMB_MAX_WIDTH);
        assert_eq!(tw, 400);
        assert_eq!(th, 200);

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
