//! egui-обёртка favicon: текстуры кэша `favicon.rs` (egui-бинарник).
//! Чистые функции (origin, загрузка, декод, общий кэш RGBA) — в `favicon.rs`.

use crate::favicon::{FaviconLookup, favicon_lookup, fetch_favicon, seed_favicon, store_favicon};
use eframe::egui;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// Текстуры одного запуска по ключу host:port (`favicon-{key}`).
static TEXTURES: OnceLock<Mutex<HashMap<String, Option<egui::TextureHandle>>>> = OnceLock::new();

fn textures() -> &'static Mutex<HashMap<String, Option<egui::TextureHandle>>> {
    TEXTURES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Текстура favicon для URL (клон хэндла), если уже загружена.
/// Первый запрос на host ставит фоновую загрузку и возвращает `None`;
/// поток по готовности кладёт результат в общий кэш и просит repaint —
/// picker дорисует иконку в ближайшем кадре, если всё ещё открыт с тем
/// же адресом. Неудача кэшируется как `None`: повторных запросов на
/// каждое открытие нет. Текстуры создаются только в UI-потоке.
pub(crate) fn favicon_texture(ctx: &egui::Context, url: &str) -> Option<egui::TextureHandle> {
    match favicon_lookup(url) {
        FaviconLookup::Unsupported => None,
        FaviconLookup::Loading => None,
        FaviconLookup::Ready(rgba) => {
            let key = crate::favicon::favicon_origin(url)?.key;
            let mut map = textures().lock().ok()?;
            if let Some(cached) = map.get(&key) {
                return cached.clone();
            }
            let tex = rgba.map(|rgba| {
                let pixels: Vec<egui::Color32> = rgba
                    .chunks(4)
                    .map(|px| egui::Color32::from_rgba_unmultiplied(px[0], px[1], px[2], px[3]))
                    .collect();
                ctx.load_texture(
                    format!("favicon-{key}"),
                    egui::ColorImage::new([32, 32], pixels),
                    egui::TextureOptions::default(),
                )
            });
            map.insert(key, tex.clone());
            tex
        }
        FaviconLookup::Start { key, candidates } => {
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let rgba = fetch_favicon(&candidates);
                store_favicon(&key, rgba);
                ctx.request_repaint();
            });
            None
        }
    }
}

/// Снимки `--favicon`: готовая текстура в кэш для host демо-URL (только сцены).
pub(crate) fn seed_shot_texture(ctx: &egui::Context, url: &str, rgba: Vec<u8>) {
    let Some(origin) = crate::favicon::favicon_origin(url) else {
        return;
    };
    let pixels: Vec<egui::Color32> = rgba
        .chunks(4)
        .map(|px| egui::Color32::from_rgba_unmultiplied(px[0], px[1], px[2], px[3]))
        .collect();
    let tex = ctx.load_texture(
        format!("favicon-shot-{}", origin.key),
        egui::ColorImage::new([32, 32], pixels),
        egui::TextureOptions::default(),
    );
    seed_favicon(url, rgba);
    if let Ok(mut map) = textures().lock() {
        map.insert(origin.key, Some(tex));
    }
}
