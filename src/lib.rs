//! Ядро Switcheroo без UI: браузеры, профили, правила, маршрутизация,
//! конфиг, журнал, иконки и системные помощники. Библиотека нужна тестам
//! основного (GPUI) пути сборки по умолчанию; бинарники подключают те же
//! файлы модулей напрямую (`src/main.rs` — egui-линия за фичей `egui-ui`,
//! `src/bin/switcheroo-gpui/` — GPUI), поэтому здесь только ядро.

#![allow(dead_code)]

pub mod browsers;
pub mod config;
pub mod cursor_placement;
pub mod doctor;
pub mod exe_icons;
pub mod favicon;
pub mod file_link;
pub mod hotkey_shortcut;
pub mod journal;
pub mod link_unwrap;
pub mod mru;
pub mod no_match;
pub mod profile_icons;
pub mod profiles;
pub mod registry;
pub mod rules;
pub mod running;
pub mod shift_key;
pub mod source_app;
pub mod updater;
pub mod updates_core;
pub mod url_clean;
pub mod url_rewrite;
pub mod winhttp;
