//! Кэш текстур egui аватаров профилей Chromium (egui-бинарник). Декод — в
//! `profile_icons.rs`; модуль подключает только egui-бинарник.

use crate::browsers::normalize_exe;
use crate::profile_icons::decode_avatar_file;
use crate::profiles::DiscoveredProfile;
use eframe::egui;
use std::collections::HashMap;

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
