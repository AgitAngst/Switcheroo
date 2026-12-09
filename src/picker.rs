//! Окно выбора браузера (eframe + anvil-ui, акцент BLUE).
//!
//! Экран один: заголовок-ссылка, список браузеров, подсказка внизу. Главное
//! действие — щелчок по строке или Enter; Esc и закрытие окна — отмена без
//! открытия. Тема и язык — системные; для снимков есть `--screenshot` со
//! сценами на выдуманных браузерах (см. `Shots::from_args`).

use crate::browsers::{Browser, current_env, launch};
use anvil_ui::{Accent, Icon, Lang, Palette, ThemeChoice, Tone, widgets};
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Key, Layout, Margin, Rect,
    RichText, Sense, Vec2,
};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const WIDTH: f32 = 440.0;
const ROW_H: f32 = 54.0;
const MAX_WINDOW_H: f32 = 600.0;

/// Строки окна: ключ — русская строка, значение — английская.
const STRINGS: &[(&str, &str)] = &[
    ("Выберите браузер", "Choose a browser"),
    ("Браузеры не найдены", "No browsers found"),
    (
        "Установите браузер и запустите Switcheroo снова.",
        "Install a browser and run Switcheroo again.",
    ),
    ("Доступен", "Available"),
    ("Путь не найден", "Path not found"),
    ("По умолчанию", "Default"),
    ("Не удалось открыть ссылку", "Could not open the link"),
    ("Повторить", "Retry"),
    ("Выбрать другой", "Choose another"),
    (
        "Стрелки — выбор, Enter — открыть, Esc — отмена",
        "Arrow keys to choose, Enter to open, Esc to cancel",
    ),
];

fn text(lang: Lang, key: &str) -> &str {
    match lang {
        Lang::Ru => key,
        Lang::En => STRINGS
            .iter()
            .find(|(ru, _)| *ru == key)
            .map_or(key, |(_, en)| en),
    }
}

/// Обрезать строку до `max` символов многоточием (полная — в подсказке).
fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let cut: String = s.chars().take(max.saturating_sub(1)).collect();
    format!("{cut}…")
}

/// Высота окна по числу строк списка: шапка и подвал фиксированы, список
/// выше потолка уходит в прокрутку.
fn window_height(rows: usize) -> f32 {
    let visible = rows.min(8) as f32;
    let list = visible * ROW_H + (visible - 1.0).max(0.0) * 4.0;
    (64.0 + list + 42.0).clamp(200.0, MAX_WINDOW_H)
}

/// Выдуманные браузеры для сцен снимков: никаких настоящих имён и путей.
fn demo_browsers() -> Vec<Browser> {
    vec![
        Browser {
            name: "Example Browser".to_string(),
            exe: r"C:\Program Files\Example\example.exe".to_string(),
            arg_template: vec!["--single-argument".to_string(), "%1".to_string()],
            is_default: true,
            exists: true,
        },
        Browser {
            name: "Demo Browser".to_string(),
            exe: r"C:\Program Files\Demo\demo.exe".to_string(),
            arg_template: vec!["%1".to_string()],
            is_default: false,
            exists: false,
        },
        Browser {
            name: "Sample Browser".to_string(),
            exe: r"C:\Program Files\Sample\sample.exe".to_string(),
            arg_template: vec!["%1".to_string()],
            is_default: false,
            exists: true,
        },
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scene {
    List,
    Empty,
    Error,
}

impl Scene {
    fn parse(s: &str) -> Scene {
        match s {
            "empty" => Scene::Empty,
            "error" => Scene::Error,
            _ => Scene::List,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Scene::List => "list",
            Scene::Empty => "empty",
            Scene::Error => "error",
        }
    }
}

#[derive(Debug, Clone)]
struct ShotItem {
    scene: Scene,
    lang: Lang,
    dark: bool,
    path: PathBuf,
}

/// Очередь снимков `--screenshot`: сцена, язык, тёмная ли тема, куда сохранить.
pub struct Shots {
    size: [f32; 2],
    persist_path: PathBuf,
    queue: VecDeque<ShotItem>,
    frame: u32,
    asked: bool,
}

impl Shots {
    /// `--screenshot <png|папка> [--theme light|dark] [--lang ru|en] [--scene list|empty|error]`.
    /// Для файла тема и язык по умолчанию одни (dark, ru); для папки — все
    /// четыре сочетания.
    pub fn from_args(args: &[String]) -> Option<Shots> {
        let value = |name: &str| {
            args.iter()
                .position(|a| a == name)
                .and_then(|i| args.get(i + 1))
                .cloned()
        };
        let out = PathBuf::from(value("--screenshot")?);
        let scene = Scene::parse(value("--scene").as_deref().unwrap_or("list"));
        let single_file = out.extension().is_some();
        let themes: Vec<bool> = match value("--theme").as_deref() {
            Some("light") => vec![false],
            Some("dark") => vec![true],
            _ if single_file => vec![true],
            _ => vec![false, true],
        };
        let langs: Vec<Lang> = match value("--lang").as_deref() {
            Some("en") => vec![Lang::En],
            Some("ru") => vec![Lang::Ru],
            _ if single_file => vec![Lang::Ru],
            _ => vec![Lang::Ru, Lang::En],
        };
        let mut queue = VecDeque::new();
        for &dark in &themes {
            for &lang in &langs {
                let path = if single_file {
                    out.clone()
                } else {
                    let theme = if dark { "dark" } else { "light" };
                    let lang_name = if lang == Lang::Ru { "ru" } else { "en" };
                    out.join(format!("{}-{theme}-{lang_name}.png", scene.name()))
                };
                queue.push_back(ShotItem {
                    scene,
                    lang,
                    dark,
                    path,
                });
            }
        }
        let size = match scene {
            Scene::Empty => [WIDTH, 260.0],
            Scene::List => [WIDTH, window_height(3)],
            Scene::Error => [WIDTH, window_height(3) + 132.0],
        };
        let persist_base = if single_file {
            out.parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map_or_else(std::env::temp_dir, Path::to_path_buf)
        } else {
            out.clone()
        };
        Some(Shots {
            size,
            persist_path: persist_base.join("switcheroo-screenshots.ron"),
            queue,
            frame: 0,
            asked: false,
        })
    }
}

struct PickerApp {
    url: String,
    browsers: Vec<Browser>,
    selected: usize,
    lang: Lang,
    /// Ошибка запуска: имя браузера и текст ошибки из ОС.
    error: Option<(String, String)>,
    shots: Option<Shots>,
}

enum UiAction {
    Confirm(usize),
    Retry,
    ChooseOther,
}

impl PickerApp {
    fn new(cc: &eframe::CreationContext<'_>, url: String, browsers: Vec<Browser>) -> PickerApp {
        let lang = anvil_ui::lang::system_language();
        anvil_ui::install(&cc.egui_ctx, Accent::BLUE, ThemeChoice::System);
        anvil_ui::lang::set_language(&cc.egui_ctx, lang);
        PickerApp {
            url,
            browsers,
            selected: 0,
            lang,
            error: None,
            shots: None,
        }
    }

    /// Окно для снимков: выдуманные браузеры, тема и язык — из очереди.
    fn shots(cc: &eframe::CreationContext<'_>, shots: Shots) -> PickerApp {
        anvil_ui::install(&cc.egui_ctx, Accent::BLUE, ThemeChoice::Dark);
        anvil_ui::motion::set_reduced(&cc.egui_ctx, true);
        PickerApp {
            url: "https://example.com/some/long/path?query=1".to_string(),
            browsers: demo_browsers(),
            selected: 0,
            lang: Lang::Ru,
            error: None,
            shots: Some(shots),
        }
    }

    fn confirm(&mut self, ctx: &egui::Context, idx: usize) {
        let Some(browser) = self.browsers.get(idx).cloned() else {
            return;
        };
        self.selected = idx;
        match launch(&browser, &self.url, &current_env()) {
            Ok(_child) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(e) => {
                self.error = Some((browser.name.clone(), e.to_string()));
                // Окно растёт под блок ошибки, а не сжимает список.
                let h = (window_height(self.browsers.len()) + 132.0).min(720.0);
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(WIDTH, h)));
            }
        }
    }

    /// Шаг снимков: поставить сцену, дать кадрам устояться, снять, сохранить.
    fn shoot_step(&mut self, ctx: &egui::Context) -> bool {
        let Some(shots) = &mut self.shots else {
            return true;
        };
        let saved = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = saved
            && let Some(item) = shots.queue.pop_front()
        {
            let [w, h] = image.size;
            let bytes: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
            if let Some(dir) = item.path.parent()
                && !dir.as_os_str().is_empty()
            {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(err) = image::save_buffer(
                &item.path,
                &bytes,
                w as u32,
                h as u32,
                image::ExtendedColorType::Rgba8,
            ) {
                eprintln!("{}: {err}", item.path.display());
            }
            shots.frame = 0;
            shots.asked = false;
        }
        let Some(item) = shots.queue.front().cloned() else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return false;
        };
        if shots.frame == 0 {
            match item.scene {
                Scene::List => {
                    self.browsers = demo_browsers();
                    self.error = None;
                }
                Scene::Empty => {
                    self.browsers = Vec::new();
                    self.error = None;
                }
                Scene::Error => {
                    self.browsers = demo_browsers();
                    self.error = Some((
                        "Example Browser".to_string(),
                        "The system cannot find the file specified. (os error 2)".to_string(),
                    ));
                }
            }
            self.selected = 0;
            self.lang = item.lang;
            ctx.set_theme(if item.dark {
                egui::Theme::Dark
            } else {
                egui::Theme::Light
            });
            anvil_ui::lang::set_language(ctx, item.lang);
        }
        shots.frame += 1;
        if shots.frame >= 4 && !shots.asked {
            shots.asked = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        ctx.request_repaint();
        true
    }

    fn handle_keys(&mut self, ctx: &egui::Context) {
        let (escape, down, up, enter) = ctx.input(|i| {
            let shift_tab = i.key_pressed(Key::Tab) && i.modifiers.shift;
            (
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::ArrowDown) || (i.key_pressed(Key::Tab) && !i.modifiers.shift),
                i.key_pressed(Key::ArrowUp) || shift_tab,
                i.key_pressed(Key::Enter),
            )
        });
        if escape {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if self.browsers.is_empty() {
            return;
        }
        if down {
            self.selected = (self.selected + 1).min(self.browsers.len() - 1);
        }
        if up {
            self.selected = self.selected.saturating_sub(1);
        }
        if enter {
            self.confirm(ctx, self.selected);
        }
    }

    fn status(browser: &Browser, lang: Lang) -> (&'static str, Tone) {
        if !browser.exists {
            (text(lang, "Путь не найден"), Tone::Warning)
        } else if browser.is_default {
            (text(lang, "По умолчанию"), Tone::Accent)
        } else {
            (text(lang, "Доступен"), Tone::Success)
        }
    }

    fn browser_row(
        ui: &mut egui::Ui,
        p: &Palette,
        browser: &Browser,
        selected: bool,
        lang: Lang,
    ) -> bool {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_H), Sense::click());
        let hovered = response.hovered();
        let painter = ui.painter();
        let fill = if selected {
            p.soft(p.accent)
        } else if hovered {
            p.hover
        } else {
            Color32::TRANSPARENT
        };
        painter.rect_filled(
            rect,
            CornerRadius::same(anvil_ui::theme::radius::CONTROL),
            fill,
        );
        if selected {
            let strip = Rect::from_min_max(
                egui::pos2(rect.min.x + 1.0, rect.min.y + 6.0),
                egui::pos2(rect.min.x + 4.0, rect.max.y - 6.0),
            );
            painter.rect_filled(strip, CornerRadius::same(2), p.accent);
        }
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                anvil_ui::icons::paint(
                    ui.painter(),
                    icon_rect,
                    Icon::Window,
                    if selected { p.accent_text } else { p.weak },
                );
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    let name_label = if selected {
                        RichText::new(truncate(&browser.name, 24)).font(anvil_ui::semibold(14.0))
                    } else {
                        RichText::new(truncate(&browser.name, 24)).size(14.0)
                    };
                    ui.label(name_label.color(p.text))
                        .on_hover_text(browser.name.clone());
                    let exe_label = RichText::new(truncate(&browser.exe, 36))
                        .font(FontId::new(12.5, FontFamily::Monospace))
                        .color(p.weak);
                    ui.label(exe_label).on_hover_text(browser.exe.clone());
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (label, tone) = Self::status(browser, lang);
                    widgets::badge(ui, label, tone);
                    ui.add_space(10.0);
                });
            });
        });
        response.clicked()
    }
}

impl eframe::App for PickerApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.shots.is_some() {
            let _ = self.shoot_step(ctx);
        } else {
            self.handle_keys(ctx);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let p = Palette::of_ctx(&ctx);
        ui.painter()
            .rect_filled(ui.max_rect(), CornerRadius::ZERO, p.bg);
        let lang = self.lang;
        let mut action: Option<UiAction> = None;
        egui::Frame::new()
            .fill(p.bg)
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                let header = RichText::new(truncate(&self.url, 42))
                    .font(anvil_ui::semibold(15.0))
                    .color(p.text);
                ui.label(header).on_hover_text(self.url.clone());
                ui.add_space(2.0);
                ui.label(
                    RichText::new(text(lang, "Выберите браузер"))
                        .size(13.0)
                        .color(p.weak),
                );
                ui.add_space(10.0);

                if self.browsers.is_empty() {
                    widgets::empty_state(
                        ui,
                        Icon::Window,
                        text(lang, "Браузеры не найдены"),
                        text(lang, "Установите браузер и запустите Switcheroo снова."),
                    );
                } else {
                    let reserve = if self.error.is_some() { 140.0 } else { 36.0 };
                    let show_height = (ui.available_height() - reserve).max(60.0);
                    egui::ScrollArea::vertical()
                        .max_height(show_height)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for (idx, browser) in self.browsers.iter().enumerate() {
                                if Self::browser_row(ui, &p, browser, idx == self.selected, lang) {
                                    action = Some(UiAction::Confirm(idx));
                                }
                                ui.add_space(4.0);
                            }
                        });
                }

                if let Some((name, message)) = &self.error.clone() {
                    ui.add_space(6.0);
                    egui::Frame::new()
                        .fill(p.soft(p.danger))
                        .corner_radius(anvil_ui::theme::radius::CARD)
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (icon_rect, _) =
                                    ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                                anvil_ui::icons::paint(
                                    ui.painter(),
                                    icon_rect,
                                    Icon::Warning,
                                    p.danger,
                                );
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(text(lang, "Не удалось открыть ссылку"))
                                        .font(anvil_ui::semibold(14.0))
                                        .color(p.text),
                                );
                            });
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(format!("{name}: {message}"))
                                    .font(FontId::new(12.5, FontFamily::Monospace))
                                    .color(p.weak),
                            );
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                if widgets::button(
                                    ui,
                                    widgets::Kind::Primary,
                                    None,
                                    text(lang, "Повторить"),
                                )
                                .clicked()
                                {
                                    action = Some(UiAction::Retry);
                                }
                                if widgets::button(
                                    ui,
                                    widgets::Kind::Secondary,
                                    None,
                                    text(lang, "Выбрать другой"),
                                )
                                .clicked()
                                {
                                    action = Some(UiAction::ChooseOther);
                                }
                            });
                        });
                } else if !self.browsers.is_empty() {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(text(lang, "Стрелки — выбор, Enter — открыть, Esc — отмена"))
                            .size(12.5)
                            .color(p.weak),
                    );
                }
            });

        match action {
            Some(UiAction::Confirm(idx)) => self.confirm(&ctx, idx),
            Some(UiAction::Retry) => self.confirm(&ctx, self.selected),
            Some(UiAction::ChooseOther) => {
                self.error = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
                    WIDTH,
                    window_height(self.browsers.len()),
                )));
            }
            None => {}
        }
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        anvil_ui::chrome::clear_color(visuals, Accent::BLUE)
    }
}

/// Обычный запуск окна выбора по ссылке.
pub fn run_picker(url: String, browsers: Vec<Browser>) -> ExitCode {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Switcheroo")
            .with_inner_size([WIDTH, window_height(browsers.len())])
            .with_min_inner_size([360.0, 180.0])
            .with_max_inner_size([WIDTH, 720.0])
            .with_resizable(false),
        centered: true,
        persist_window: false,
        ..Default::default()
    };
    match eframe::run_native(
        "Switcheroo",
        options,
        Box::new(move |cc| Ok(Box::new(PickerApp::new(cc, url, browsers)))),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("switcheroo: {err}");
            ExitCode::from(1)
        }
    }
}

/// Запуск окна для снимков `--screenshot` (выдуманные браузеры).
pub fn run_screenshots(shots: Shots) -> ExitCode {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Switcheroo screenshots")
            .with_inner_size(shots.size)
            .with_position([-4000.0, -4000.0])
            .with_taskbar(false)
            .with_resizable(false),
        persist_window: false,
        persistence_path: Some(shots.persist_path.clone()),
        ..Default::default()
    };
    match eframe::run_native(
        "Switcheroo screenshots",
        options,
        Box::new(move |cc| Ok(Box::new(PickerApp::shots(cc, shots)))),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("switcheroo: {err}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_string_has_english_translation() {
        for (ru, en) in STRINGS {
            assert!(!en.is_empty(), "нет перевода: {ru}");
            assert_ne!(ru, en, "перевод совпадает с ключом: {ru}");
            assert_eq!(text(Lang::Ru, ru), *ru);
            assert_eq!(text(Lang::En, ru), *en);
        }
    }

    #[test]
    fn unknown_string_falls_back_to_key() {
        assert_eq!(text(Lang::En, "нет такой строки"), "нет такой строки");
    }

    #[test]
    fn truncate_keeps_short_and_cuts_long() {
        assert_eq!(truncate("коротко", 42), "коротко");
        let long = "x".repeat(50);
        let cut = truncate(&long, 42);
        assert_eq!(cut.chars().count(), 42);
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn demo_browsers_are_invented() {
        for browser in demo_browsers() {
            assert!(
                browser.exe.starts_with(r"C:\Program Files\"),
                "{}",
                browser.exe
            );
            assert!(
                ["example", "demo", "sample"]
                    .iter()
                    .any(|w| browser.exe.to_lowercase().contains(w)),
                "{}",
                browser.exe
            );
        }
    }

    #[test]
    fn screenshots_single_file_defaults_to_one_shot() {
        let args: Vec<String> = ["switcheroo", "--screenshot", "out.png"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let shots = Shots::from_args(&args).unwrap();
        assert_eq!(shots.queue.len(), 1);
        let item = shots.queue.front().unwrap();
        assert!(item.dark);
        assert_eq!(item.lang, Lang::Ru);
        assert_eq!(item.scene, Scene::List);
    }

    #[test]
    fn screenshots_directory_defaults_to_four_combinations() {
        let args: Vec<String> = ["switcheroo", "--screenshot", "shots", "--scene", "empty"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let shots = Shots::from_args(&args).unwrap();
        assert_eq!(shots.queue.len(), 4);
        let names: Vec<String> = shots
            .queue
            .iter()
            .map(|i| i.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            [
                "empty-light-ru.png",
                "empty-light-en.png",
                "empty-dark-ru.png",
                "empty-dark-en.png"
            ]
        );
    }
}
