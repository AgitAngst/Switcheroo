//! Картинки профилей Chromium: декод файла аватара в RGBA 32×32 и кэш
//! текстур одного запуска окна — тот же паттерн, что у `exe_icons`.
//! Путь даёт `profiles::avatar_path_for` (GAIA-фото из папки профиля);
//! встроенные аватары файлов не имеют, Firefox картинок не даёт — везде
//! `None`, и вызывающий оставляет строку без слота, как было.

use crate::browsers::normalize_exe;
use crate::profiles::DiscoveredProfile;
use eframe::egui;
use std::collections::HashMap;
use std::path::Path;

/// Декодировать картинку (PNG/JPEG) и уменьшить до 32×32 RGBA.
/// Любой сбой декодера — `None`.
pub(crate) fn decode_avatar_rgba(bytes: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory(bytes).ok()?;
    let small = img.resize(32, 32, image::imageops::FilterType::Triangle);
    Some(small.to_rgba8().into_raw())
}

fn decode_avatar_file(path: &Path) -> Option<Vec<u8>> {
    if std::fs::metadata(path).ok()?.len() > 16 * 1024 * 1024 {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    decode_avatar_rgba(&bytes)
}

/// Кэш текстур одного запуска по паре (браузер, идентичность профиля):
/// файл читается и декодируется один раз, неудача кэшируется как `None`.
#[derive(Default)]
pub(crate) struct AvatarCache {
    map: HashMap<String, Option<egui::TextureHandle>>,
}

impl AvatarCache {
    /// Снимки `--screenshot`: синтетическая текстура аватара в кэш по ключу
    /// профиля (демо-данные; реальный путь файла не читается).
    pub(crate) fn seed_synthetic(
        &mut self,
        ctx: &egui::Context,
        exe: &str,
        profile_id: &str,
        rgba: [u8; 4],
    ) {
        let key = format!("{}|{}", normalize_exe(exe), profile_id);
        let dark = [rgba[0] / 2, rgba[1] / 2, rgba[2] / 2, 255];
        let pixels: Vec<egui::Color32> = (0..32 * 32)
            .map(|i| {
                let (x, y) = (i % 32, i / 32);
                let c = if x < 2 || y < 2 || x >= 30 || y >= 30 {
                    dark
                } else {
                    rgba
                };
                egui::Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
            })
            .collect();
        let tex = ctx.load_texture(
            format!("profile-avatar-seed-{key}"),
            egui::ColorImage::new([32, 32], pixels),
            egui::TextureOptions::default(),
        );
        self.map.insert(key, Some(tex));
    }

    pub(crate) fn texture_for_profile(
        &mut self,
        ctx: &egui::Context,
        exe: &str,
        profile: &DiscoveredProfile,
    ) -> Option<egui::TextureHandle> {
        let key = format!("{}|{}", normalize_exe(exe), profile.id);
        if let Some(cached) = self.map.get(&key) {
            return cached.clone();
        }
        let texture = crate::profiles::avatar_path_for(exe, &profile.id).and_then(|path| {
            decode_avatar_file(&path).map(|rgba| {
                let pixels: Vec<egui::Color32> = rgba
                    .chunks(4)
                    .map(|px| egui::Color32::from_rgba_unmultiplied(px[0], px[1], px[2], px[3]))
                    .collect();
                let image = egui::ColorImage::new([32, 32], pixels);
                ctx.load_texture(
                    format!("profile-avatar-{key}"),
                    image,
                    egui::TextureOptions::default(),
                )
            })
        });
        self.map.insert(key, texture.clone());
        texture
    }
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

    #[test]
    fn unknown_profile_is_none_and_cached() {
        // exe с хромовым стеблем, но профиля нет ни в Local State, ни на диске.
        let profile = DiscoveredProfile {
            id: "Profile 9999".into(),
            name: "Ghost".into(),
            path: "Profile 9999".into(),
            native_default: false,
        };
        let ctx = egui::Context::default();
        let mut cache = AvatarCache::default();
        assert!(
            cache
                .texture_for_profile(&ctx, r"C:\X\chrome.exe", &profile)
                .is_none()
        );
        assert!(
            cache
                .texture_for_profile(&ctx, r"C:\X\chrome.exe", &profile)
                .is_none(),
            "повторный вызов идёт из кэша"
        );
    }
}
