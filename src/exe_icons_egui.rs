//! Кэш текстур egui значков exe браузеров (egui-бинарник). Чистое извлечение
//! пикселей — в `exe_icons.rs`; этот модуль подключает только egui-бинарник,
//! GPUI-бинарник берёт `extract_icon_rgba` напрямую.

use crate::browsers::normalize_exe;
use crate::exe_icons::extract_icon_rgba;
use eframe::egui;
use std::collections::HashMap;

/// Кэш текстур одного запуска окна по нормализованному exe: повторное извлечение
/// не происходит, неудача кэшируется как `None` (нейтральный знак).
#[derive(Default)]
pub(crate) struct IconCache {
    map: HashMap<String, Option<egui::TextureHandle>>,
}

impl IconCache {
    pub(crate) fn texture_for(
        &mut self,
        ctx: &egui::Context,
        exe: &str,
    ) -> Option<egui::TextureHandle> {
        let key = normalize_exe(exe);
        if let Some(cached) = self.map.get(&key) {
            return cached.clone();
        }
        let texture = extract_icon_rgba(exe).map(|rgba| {
            let pixels: Vec<egui::Color32> = rgba
                .chunks(4)
                .map(|px| egui::Color32::from_rgba_unmultiplied(px[0], px[1], px[2], px[3]))
                .collect();
            let image = egui::ColorImage::new([32, 32], pixels);
            ctx.load_texture(
                format!("browser-icon-{key}"),
                image,
                egui::TextureOptions::default(),
            )
        });
        self.map.insert(key, texture.clone());
        texture
    }
}
