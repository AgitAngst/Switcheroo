//! Окно выбора браузера (eframe + anvil-ui, акцент BLUE).
//!
//! Экран один: заголовок-ссылка, список браузеров, подсказка внизу. Главное
//! действие — щелчок по строке или Enter; Esc и закрытие окна — отмена без
//! открытия. Тема и язык — из настроек (системные, пока не сохранены); для снимков есть `--screenshot` со
//! сценами на выдуманных браузерах (см. `Shots::from_args`).

use crate::browsers::{Browser, current_env, launch};
use anvil_ui::{Accent, Icon, Lang, Palette, ThemeChoice, Tone, widgets};
use eframe::egui::{
    self, Align, CornerRadius, CursorIcon, Key, Layout, Margin, Rect, RichText, Sense, Vec2,
};
use std::collections::VecDeque;
use std::path::PathBuf;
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
    ("Запоминать для этого сайта", "Remember this site"),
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

/// Значок окна программы: точная дельта-мастера из `assets/icon/icon-512.png`
/// (решение владельца 10.12.2026 вместо процедурного знака кита). Декодируется
/// один раз на запуск; `None` — только при битом вложенном PNG.
pub(crate) fn window_icon_data() -> Option<egui::IconData> {
    static CACHE: std::sync::OnceLock<Option<egui::IconData>> = std::sync::OnceLock::new();
    CACHE
        .get_or_init(|| {
            let img =
                image::load_from_memory(include_bytes!("../assets/icon/icon-512.png")).ok()?;
            let img = img.to_rgba8();
            let (width, height) = img.dimensions();
            Some(egui::IconData {
                rgba: img.into_raw(),
                width,
                height,
            })
        })
        .clone()
}

/// Обрезать строку до `max` символов многоточием (полная — в подсказке).
pub(crate) fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let cut: String = s.chars().take(max.saturating_sub(1)).collect();
    format!("{cut}…")
}

/// Строка «Запоминать для этого сайта» видна, только когда есть браузеры и у ссылки
/// хост из двух и больше меток (localhost и пустой хост не запоминаются; IPv4 — 4 метки).
pub(crate) fn remember_visible(url: &str, rows: usize) -> bool {
    if rows == 0 {
        return false;
    }
    crate::rules::host_of(url)
        .split('.')
        .filter(|label| !label.is_empty())
        .count()
        >= 2
}

/// Высота окна по числу строк списка: шапка и подвал фиксированы, список
/// выше потолка уходит в прокрутку. Видимая строка запоминания добавляет 30 px
/// всегда (отмечена она или нет — превью-подсказки в настоящем окне нет).
fn window_height(rows: usize, remember_row: bool) -> f32 {
    if rows == 0 {
        // Пустое состояние выше формулы списка: заголовок + empty-state набора.
        return 224.0;
    }
    let visible = rows.min(8) as f32;
    let list = visible * ROW_H + (visible - 1.0).max(0.0) * 4.0;
    let remember_extra = if remember_row { 30.0 } else { 0.0 };
    (64.0 + list + 42.0 + remember_extra).clamp(200.0, MAX_WINDOW_H)
}

/// Высота блока ошибки запуска по длине текста: моноширинная строка в окне
/// 440 держит около 48 символов — длинный текст занимает несколько строк,
/// и окно должно вырасти ровно под него, не фиксированно на 132.
fn error_block_height(name: &str, message: &str) -> f32 {
    let chars = name.chars().count() + 2 + message.chars().count();
    let lines = (chars as f32 / 48.0).ceil().max(1.0);
    (96.0 + (lines - 1.0) * 16.0).max(132.0)
}

/// Выдуманные браузеры для сцен снимков: никаких настоящих имён и путей.
pub(crate) fn demo_browsers() -> Vec<Browser> {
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
pub(crate) enum Scene {
    List,
    Empty,
    Error,
    Settings,
}

impl Scene {
    fn parse(s: &str) -> Scene {
        match s {
            "empty" => Scene::Empty,
            "error" => Scene::Error,
            "settings" => Scene::Settings,
            _ => Scene::List,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Scene::List => "list",
            Scene::Empty => "empty",
            Scene::Error => "error",
            Scene::Settings => "settings",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ShotItem {
    pub(crate) scene: Scene,
    pub(crate) lang: Lang,
    pub(crate) dark: bool,
    pub(crate) path: PathBuf,
    /// Начальная вкладка сцены настроек: 0 — браузеры, 1 — правила, 2 — настройки.
    pub(crate) tab: usize,
    /// Открытый диалог сцены настроек: 0 — нет, 1 — редактор браузера, 2 — редактор правила, 3 — «О программе».
    pub(crate) dialog: u8,
}

/// Очередь снимков `--screenshot`: сцена, язык, тёмная ли тема, куда сохранить.
pub struct Shots {
    pub(crate) size: [f32; 2],
    pub(crate) persist_path: PathBuf,
    pub(crate) queue: VecDeque<ShotItem>,
    pub(crate) frame: u32,
    pub(crate) asked: bool,
    /// Хоть один снимок не записался — код выхода снимков будет 1.
    pub(crate) failed: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl Shots {
    pub(crate) fn scene(&self) -> Scene {
        self.queue.front().map_or(Scene::List, |item| item.scene)
    }
}

impl Shots {
    /// `--screenshot <png|папка> [--theme light|dark] [--lang ru|en]
    /// [--scene list|empty|error|settings] [--tab browsers|rules|program]
    /// [--dialog editor|rule|about]`.
    /// Для файла тема и язык по умолчанию одни (dark, ru); для папки — все
    /// четыре сочетания. `--tab` задаёт начальную вкладку сцены настроек,
    /// `--dialog` открывает поверх неё редактор браузера, правила или About (пустой).
    pub fn from_args(args: &[String]) -> Option<Shots> {
        let value = |name: &str| {
            args.iter()
                .position(|a| a == name)
                .and_then(|i| args.get(i + 1))
                // `--screenshot --theme dark`: следующее слово — флаг, а не путь.
                .filter(|v| !v.starts_with("--"))
                .cloned()
        };
        let out = PathBuf::from(value("--screenshot")?);
        let scene = Scene::parse(value("--scene").as_deref().unwrap_or("list"));
        let tab = match value("--tab").as_deref() {
            Some("rules") => 1,
            Some("program") => 2,
            _ => 0,
        };
        let dialog = match value("--dialog").as_deref() {
            Some("editor") => 1,
            Some("rule") => 2,
            Some("about") => 3,
            _ => 0,
        };
        let single_file = out
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("png"));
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
                    tab,
                    dialog,
                });
            }
        }
        let size = match scene {
            Scene::Empty => [WIDTH, window_height(0, false)],
            // Демо-ссылка снимков — example.com: строка запоминания видима.
            Scene::List => [WIDTH, window_height(3, true)],
            Scene::Error => [WIDTH, window_height(3, true) + 132.0],
            Scene::Settings => [WIDTH, 420.0],
        };
        Some(Shots {
            size,
            persist_path: std::env::temp_dir().join("switcheroo-screenshots.ron"),
            queue,
            frame: 0,
            asked: false,
            failed: Default::default(),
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
    /// Выбор двигали клавишами: выбранную строку нужно прокрутить в экран.
    pending_scroll: bool,
    shots: Option<Shots>,
    icons: crate::exe_icons::IconCache,
    config: crate::config::Settings,
    remember: bool,
    remember_visible_flag: bool,
}

/// Одна строка списка выбора: браузер и его извлечённый значок (если есть).
struct PickerRow<'a> {
    browser: &'a Browser,
    icon: Option<&'a egui::TextureHandle>,
}

enum UiAction {
    Confirm(usize),
    Retry,
    ChooseOther,
}

impl PickerApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        url: String,
        browsers: Vec<Browser>,
        config: crate::config::Settings,
        selected: usize,
    ) -> PickerApp {
        let lang = config.language.to_kit();
        anvil_ui::install(&cc.egui_ctx, Accent::BLUE, config.theme.to_kit());
        anvil_ui::lang::set_language(&cc.egui_ctx, lang);
        let remember_visible_flag = remember_visible(&url, browsers.len());
        let selected = if browsers.is_empty() {
            0
        } else {
            selected.min(browsers.len() - 1)
        };
        PickerApp {
            url,
            browsers,
            selected,
            lang,
            error: None,
            pending_scroll: false,
            shots: None,
            icons: crate::exe_icons::IconCache::default(),
            config,
            remember: false,
            remember_visible_flag,
        }
    }

    /// Окно для снимков: выдуманные браузеры, тема и язык — из очереди.
    fn shots(cc: &eframe::CreationContext<'_>, shots: Shots) -> PickerApp {
        anvil_ui::install(&cc.egui_ctx, Accent::BLUE, ThemeChoice::Dark);
        anvil_ui::motion::set_reduced(&cc.egui_ctx, true);
        let demo_url = "https://example.com/some/long/path?query=1";
        let remember_visible_flag = remember_visible(demo_url, 3);
        PickerApp {
            config: crate::config::Settings {
                language: crate::config::LangCfg::Ru,
                ..crate::config::Settings::default()
            },
            remember: false,
            remember_visible_flag,
            icons: crate::exe_icons::IconCache::default(),
            url: "https://example.com/some/long/path?query=1".to_string(),
            browsers: demo_browsers(),
            selected: 0,
            lang: Lang::Ru,
            error: None,
            pending_scroll: false,
            shots: Some(shots),
        }
    }

    fn confirm(&mut self, ctx: &egui::Context, idx: usize) {
        let Some(browser) = self.browsers.get(idx).cloned() else {
            return;
        };
        self.selected = idx;
        match launch(&browser, &self.url, &current_env()) {
            Ok(_child) => {
                // Запоминаем только после успешного запуска; ошибка сохранения
                // не отменяет уже открытый браузер — только журнал в stderr.
                if self.remember && self.remember_visible_flag {
                    let host = crate::rules::host_of(&self.url);
                    crate::config::upsert_rule(&mut self.config, &host, &browser.exe);
                    if let Err(err) = self.config.save() {
                        eprintln!("switcheroo: could not save remembered rule: {err}");
                    }
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close)
            }
            Err(e) => {
                let message = e.to_string();
                // Окно растёт под блок ошибки, а не сжимает список.
                let h = (window_height(self.browsers.len(), self.remember_visible_flag)
                    + error_block_height(&browser.name, &message))
                .min(720.0);
                self.error = Some((browser.name.clone(), message));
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
                shots
                    .failed
                    .store(true, std::sync::atomic::Ordering::Relaxed);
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
                // Сцена настроек сюда не попадает: её обслуживает модуль настроек.
                Scene::Settings => {
                    self.browsers = demo_browsers();
                    self.error = None;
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
        // consume_key: клавиши не доходят до фокуса egui — Tab не уводит фокус
        // на кнопки мимо нашего выбора, а Enter не срабатывает и у нас, и на
        // сфокусированной кнопке «Повторить»/«Выбрать другой» (двойной запуск).
        let (escape, down, up, enter) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, Key::Escape),
                i.consume_key(egui::Modifiers::NONE, Key::ArrowDown)
                    || i.consume_key(egui::Modifiers::NONE, Key::Tab),
                i.consume_key(egui::Modifiers::NONE, Key::ArrowUp)
                    || i.consume_key(egui::Modifiers::SHIFT, Key::Tab),
                i.consume_key(egui::Modifiers::NONE, Key::Enter),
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
            self.pending_scroll = true;
        }
        if up {
            self.selected = self.selected.saturating_sub(1);
            self.pending_scroll = true;
        }
        if enter {
            self.confirm(ctx, self.selected);
        }
    }

    fn status(browser: &Browser, lang: Lang) -> (&'static str, Tone) {
        if browser.is_default {
            // Метка по умолчанию сохраняется и для отсутствующего файла;
            // тревогу тогда несёт тон предупреждения.
            let tone = if browser.exists {
                Tone::Accent
            } else {
                Tone::Warning
            };
            (text(lang, "По умолчанию"), tone)
        } else if !browser.exists {
            (text(lang, "Путь не найден"), Tone::Warning)
        } else {
            (text(lang, "Доступен"), Tone::Success)
        }
    }

    fn browser_row(
        ui: &mut egui::Ui,
        p: &Palette,
        row: PickerRow<'_>,
        idx: usize,
        selected: bool,
        lang: Lang,
        scroll_into_view: bool,
    ) -> bool {
        let browser = row.browser;
        let icon = row.icon;
        // Фон строки — widgets::list_row набора: выбранная — raised с полоской акцента
        // 3x28 у левого края, под курсором — hover. Колонки рисуем в response.rect ниже.
        let response = widgets::list_row(
            ui,
            ui.make_persistent_id(("switcheroo-browser-row", idx)),
            selected,
            ROW_H,
            &browser.name,
        );
        if selected && scroll_into_view {
            response.scroll_to_me(Some(Align::Center));
        }
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        ui.scope_builder(egui::UiBuilder::new().max_rect(response.rect), |ui| {
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                // Знак строки — настоящий значок exe (тот же слот 28); не извлёкся — нейтральный item_mark.
                match icon {
                    Some(handle) => {
                        ui.add(egui::Image::new(handle).fit_to_exact_size(Vec2::splat(28.0)));
                    }
                    None => {
                        widgets::item_mark(ui, None, Icon::Window, 28.0);
                    }
                }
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
                    widgets::mono(ui, &truncate(&browser.exe, 36), None)
                        .on_hover_text(browser.exe.clone());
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
                // widgets::title не возвращает Response: полную ссылку в подсказку вешаем
                // hover-прямоугольником поверх только что нарисованной строки заголовка.
                let line_top = ui.cursor().top();
                widgets::title(ui, &truncate(&self.url, 42), 15.0);
                let line = Rect::from_min_max(
                    egui::pos2(ui.cursor().min.x, line_top),
                    egui::pos2(ui.cursor().max.x, ui.cursor().min.y),
                );
                ui.interact(line, ui.id().with("picker-url"), Sense::hover())
                    .on_hover_text(self.url.clone());
                ui.add_space(2.0);
                widgets::note(ui, text(lang, "Выберите браузер"));
                ui.add_space(10.0);

                if self.browsers.is_empty() {
                    widgets::empty_state(
                        ui,
                        Icon::Window,
                        text(lang, "Браузеры не найдены"),
                        text(lang, "Установите браузер и запустите Switcheroo снова."),
                    );
                } else {
                    let remember_reserve = if self.remember_visible_flag {
                        30.0
                    } else {
                        0.0
                    };
                    let reserve = remember_reserve
                        + self.error.as_ref().map_or(36.0, |(name, message)| {
                            error_block_height(name, message) + 16.0
                        });
                    let show_height = (ui.available_height() - reserve).max(60.0);
                    let row_icons: Vec<Option<egui::TextureHandle>> = self
                        .browsers
                        .iter()
                        .map(|b| b.exe.clone())
                        .collect::<Vec<_>>()
                        .into_iter()
                        .map(|exe| self.icons.texture_for(&ctx, &exe))
                        .collect();
                    egui::ScrollArea::vertical()
                        .max_height(show_height)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for ((idx, browser), icon) in
                                self.browsers.iter().enumerate().zip(row_icons.iter())
                            {
                                if Self::browser_row(
                                    ui,
                                    &p,
                                    PickerRow {
                                        browser,
                                        icon: icon.as_ref(),
                                    },
                                    idx,
                                    idx == self.selected,
                                    lang,
                                    self.pending_scroll,
                                ) {
                                    action = Some(UiAction::Confirm(idx));
                                }
                                ui.add_space(4.0);
                            }
                        });
                }

                if self.remember_visible_flag && !self.browsers.is_empty() {
                    ui.add_space(6.0);
                    ui.add(egui::Checkbox::new(
                        &mut self.remember,
                        RichText::new(text(lang, "Запоминать для этого сайта"))
                            .size(14.0)
                            .color(p.text),
                    ));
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
                            widgets::mono(ui, &format!("{name}: {message}"), None);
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

        self.pending_scroll = false;
        match action {
            Some(UiAction::Confirm(idx)) => self.confirm(&ctx, idx),
            Some(UiAction::Retry) => self.confirm(&ctx, self.selected),
            Some(UiAction::ChooseOther) => {
                self.error = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
                    WIDTH,
                    window_height(self.browsers.len(), self.remember_visible_flag),
                )));
            }
            None => {}
        }
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        anvil_ui::chrome::clear_color(visuals, Accent::BLUE)
    }
}

/// Обычный запуск окна выбора по ссылке. Тема, язык и запоминание — из настроек
/// (по умолчанию системные из `Settings::default`), `selected` — preselect
/// строки правила при fallback после ошибки прямого запуска.
pub fn run_picker(
    url: String,
    browsers: Vec<Browser>,
    config: crate::config::Settings,
    selected: usize,
) -> ExitCode {
    let remember_row = remember_visible(&url, browsers.len());
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Switcheroo")
            .with_inner_size([WIDTH, window_height(browsers.len(), remember_row)])
            .with_min_inner_size([WIDTH, 180.0])
            .with_max_inner_size([WIDTH, 720.0])
            .with_resizable(true),
        centered: true,
        persist_window: false,
        ..Default::default()
    };
    if let Some(icon) = window_icon_data() {
        options.viewport = options.viewport.with_icon(icon);
    }
    match eframe::run_native(
        "Switcheroo",
        options,
        Box::new(move |cc| {
            Ok(Box::new(PickerApp::new(
                cc, url, browsers, config, selected,
            )))
        }),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("switcheroo: {err}");
            ExitCode::from(1)
        }
    }
}

/// Запуск окна для снимков `--screenshot` (выдуманные браузеры).
/// Сцена настроек уходит в модуль настроек с той же очередью.
pub fn run_screenshots(shots: Shots) -> ExitCode {
    if shots.scene() == Scene::Settings {
        return crate::settings::run_screenshots(shots);
    }
    let mut options = eframe::NativeOptions {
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
    if let Some(icon) = window_icon_data() {
        options.viewport = options.viewport.with_icon(icon);
    }
    let failed = shots.failed.clone();
    match eframe::run_native(
        "Switcheroo screenshots",
        options,
        Box::new(move |cc| Ok(Box::new(PickerApp::shots(cc, shots)))),
    ) {
        Ok(()) if failed.load(std::sync::atomic::Ordering::Relaxed) => {
            eprintln!("switcheroo: a screenshot could not be written");
            ExitCode::from(1)
        }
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

    /// Каждый литеральный ключ `text(lang, "…")` в продуктовом коде есть в
    /// таблице: новый ключ без английского перевода тест ловит, а не молчаливый фолбэк.
    #[test]
    fn every_used_string_key_is_translated() {
        let source = include_str!("picker.rs");
        let head = source.split("\n#[cfg(test)]").next().unwrap_or(source);
        let mut used: Vec<&str> = Vec::new();
        for (start, _) in head.match_indices("text(") {
            let rest = &head[start + "text(".len()..];
            let Some(quote) = rest.find('"') else {
                continue;
            };
            let prefix = rest[..quote].trim();
            if prefix != "lang," && prefix != "self.lang," {
                continue;
            }
            let literal = &rest[quote + 1..];
            let Some(end) = literal.find('"') else {
                continue;
            };
            used.push(&literal[..end]);
        }
        assert!(
            !used.is_empty(),
            "сканер ключей ничего не нашёл — он сломан"
        );
        for key in used {
            assert!(
                STRINGS.iter().any(|(ru, _)| *ru == key),
                "нет перевода для «{key}»"
            );
        }
    }

    #[test]
    fn remember_row_adds_thirty_px_when_visible() {
        assert_eq!(window_height(3, false), 276.0);
        assert_eq!(window_height(3, true), 306.0);
        assert_eq!(window_height(0, true), 224.0);
    }

    #[test]
    fn remember_visible_needs_domain_host_and_browsers() {
        assert!(remember_visible("https://example.com/page", 3));
        assert!(remember_visible("https://ru.youtube.com/watch", 1));
        assert!(remember_visible("http://127.0.0.1:8080/", 2));
        assert!(!remember_visible("http://localhost:3000/", 3));
        assert!(!remember_visible("https://example.com/", 0));
    }

    #[test]
    fn long_error_message_grows_the_block() {
        let short = error_block_height(
            "Example Browser",
            "The system cannot find the file specified. (os error 2)",
        );
        assert_eq!(short, 132.0);
        let long = error_block_height("Example Browser", &"ошибка ".repeat(30));
        assert!(long > short, "длинная ошибка: {long} > {short}");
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
