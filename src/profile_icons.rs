//! Картинки профилей Chromium: декод файла аватара в RGBA 32×32 без UI.
//! Путь даёт `profiles::avatar_path_for` (GAIA-фото из папки профиля);
//! встроенные аватары файлов не имеют, Firefox картинок не даёт — везде
//! `None`, и вызывающий оставляет строку без слота, как было. Кэш текстур
//! egui живёт отдельно (`profile_icons_egui.rs`).

use std::path::Path;

/// Декодировать картинку (PNG/JPEG) и уменьшить до 32×32 RGBA.
/// Любой сбой декодера — `None`.
pub(crate) fn decode_avatar_rgba(bytes: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory(bytes).ok()?;
    let small = img.resize(32, 32, image::imageops::FilterType::Triangle);
    Some(small.to_rgba8().into_raw())
}

pub(crate) fn decode_avatar_file(path: &Path) -> Option<Vec<u8>> {
    if std::fs::metadata(path).ok()?.len() > 16 * 1024 * 1024 {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    decode_avatar_rgba(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn png_bytes(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba(rgba));
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
            .expect("encode png fixture");
        bytes
    }

    #[test]
    fn decodes_png_and_downscales_to_32() {
        let bytes = png_bytes(8, 8, [200, 30, 60, 255]);
        let out = decode_avatar_rgba(&bytes).expect("fixture must decode");
        assert_eq!(out.len(), 32 * 32 * 4);
        assert_eq!(&out[0..4], &[200, 30, 60, 255]);
        let last = ((31 * 32 + 31) * 4) as usize;
        assert_eq!(&out[last..last + 4], &[200, 30, 60, 255]);
    }

    #[test]
    fn garbage_bytes_decode_to_none() {
        assert!(decode_avatar_rgba(b"not an image").is_none());
        assert!(decode_avatar_rgba(&[]).is_none());
    }
}
