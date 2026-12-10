//! Окно выбора браузера (eframe + anvil-ui, акцент MAGENTA).
//!
//! Экран один: заголовок-ссылка, список браузеров, подсказка внизу. Главное
//! действие — щелчок по строке или Enter; Esc и закрытие окна — отмена без
//! открытия. Тема и язык — из настроек (системные, пока не сохранены); для снимков есть `--screenshot` со
//! сценами на выдуманных браузерах (см. `Shots::from_args`).

use crate::browsers::{Browser, current_env};
use anvil_ui::{Icon, Lang, Palette, ThemeChoice, Tone, widgets};
use eframe::egui::{
    self, Align, CornerRadius, CursorIcon, Key, Layout, Margin, Rect, RichText, Sense, Vec2,
};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::process::ExitCode;

const WIDTH: f32 = 440.0;
const ROW_H: f32 = 54.0;
/// Полоса скроллбара списка: правый край подстрок не доходит до неё — моноширинная
/// идентичность режется ellipsis по доступной ширине, а не уезжает под скроллбар.
const SCROLLBAR_RESERVE: f32 = 14.0;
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
    ("выбор", "choose"),
    ("открыть", "open"),
    ("приватно", "private"),
    ("копировать", "copy"),
    ("закрепить", "pin"),
    ("отмена", "cancel"),
    (
        "Создастся правило: {} → {}",
        "Rule will be created: {} → {}",
    ),
    ("Запоминать для этого сайта", "Remember this site"),
    ("Профили", "Profiles"),
    ("Основной", "Default profile"),
    ("Поиск", "Search"),
    ("Ничего не найдено", "Nothing found"),
    ("Попробуйте другой запрос.", "Try a different search."),
    ("Очистить", "Clear"),
];

/// Добавка высоты окна на строку поиска: поле 30 + зазор 6 после него.
const SEARCH_ROW_H: f32 = 36.0;

/// Id поля поиска picker — по нему Ctrl+F/Ctrl+K передают фокус полю.
fn search_id() -> egui::Id {
    egui::Id::new("switcheroo-picker-search")
}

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

/// Высоты зон окна выбора (css px): сумма зон + список = высота окна ровно,
/// без пустого зазора. Шапка до списка (поле 14 + заголовок + заметка + зазор 10)
/// замерена по снимку: первая строка начинается на 75 px от верха окна.
const HEADER_H: f32 = 75.0;
/// Зазор между соседними строками списка; после последней строки зазора нет.
const LIST_GAP: f32 = 4.0;
/// Зона запоминания: зазор 6 + разделитель 1 + зазор 2 + строка галочки 20.
const REMEMBER_ZONE_H: f32 = 29.0;
/// Строка предпросмотра правила: зазор 2 + строка 16.
const PREVIEW_ZONE_H: f32 = 18.0;
/// Строка подсказки — чипы `kbd` кита ровно 19 px.
const HINT_ROW_H: f32 = 19.0;
/// Зона подсказок: зазор 6 + строка 19 + зазор 2 + строка 19.
const HINT_ZONE_H: f32 = 46.0;
/// Нижнее поле кадра под подсказками (то же, что поля окна 14).
const BOTTOM_MARGIN_H: f32 = 14.0;
/// Пустое состояние набора (иконка + заголовок + заметка с полями).
const EMPTY_STATE_H: f32 = 135.0;

/// Высота окна по видимым выборам: браузер 54, подстрока профиля/контейнера 40,
/// зазор между строками 4; список выше 8 строк уходит в прокрутку (окно — по 8).
/// Видимая строка запоминания добавляет `REMEMBER_ZONE_H` всегда; отмеченная —
/// ещё `PREVIEW_ZONE_H` (строка предпросмотра правила); подсказки — две строки
/// чипов `kbd` (`HINT_ZONE_H`), язык на высоту не влияет. Видимая строка поиска
/// добавляет `SEARCH_ROW_H`. Пустой показ без поиска — 224.
fn choices_height(
    choices: &[crate::profiles::Choice],
    remember_row: bool,
    preview: bool,
    search_visible: bool,
) -> f32 {
    let search_extra = if search_visible { SEARCH_ROW_H } else { 0.0 };
    let remember_extra = if remember_row { REMEMBER_ZONE_H } else { 0.0 };
    let preview_extra = if preview { PREVIEW_ZONE_H } else { 0.0 };
    if choices.is_empty() && !search_visible {
        return 224.0;
    }
    let list = if choices.is_empty() {
        EMPTY_STATE_H
    } else {
        choices
            .iter()
            .take(8)
            .map(|c| match c.kind {
                crate::profiles::ChoiceKind::Browser => ROW_H,
                _ => 40.0,
            })
            .sum::<f32>()
            + ((choices.len().min(8) - 1) as f32 * LIST_GAP)
    };
    (HEADER_H
        + list
        + remember_extra
        + preview_extra
        + HINT_ZONE_H
        + BOTTOM_MARGIN_H
        + search_extra)
        .clamp(200.0, MAX_WINDOW_H)
}

/// Цифры 1–9 главного ряда: N запускает N-й видимый выбор плоского списка.
const DIGIT_KEYS: [(Key, usize); 9] = [
    (Key::Num1, 1),
    (Key::Num2, 2),
    (Key::Num3, 3),
    (Key::Num4, 4),
    (Key::Num5, 5),
    (Key::Num6, 6),
    (Key::Num7, 7),
    (Key::Num8, 8),
    (Key::Num9, 9),
];

fn key_digit(key: Key) -> Option<usize> {
    DIGIT_KEYS.iter().find(|(k, _)| *k == key).map(|(_, d)| *d)
}

/// Индекс выбора для цифры 1–9: только существующие видимые выборы (первых 9).
fn digit_choice_index(digit: usize, choices_len: usize) -> Option<usize> {
    if !(1..=9).contains(&digit) {
        return None;
    }
    let idx = digit - 1;
    (idx < choices_len).then_some(idx)
}

/// Текст поиска одного выбора одной строкой в нижнем регистре: имя браузера,
/// путь exe, имя и папка/путь профиля, имя контейнера — что есть у выбора.
pub(crate) fn choice_haystack(
    choice: &crate::profiles::Choice,
    browsers: &[Browser],
    discovered: &std::collections::HashMap<String, crate::profiles::Discovered>,
) -> String {
    let Some(browser) = browsers.get(choice.browser) else {
        return String::new();
    };
    let mut parts: Vec<String> = vec![browser.name.clone(), browser.exe.clone()];
    let norm = crate::browsers::normalize_exe(&browser.exe);
    if let Some(disc) = discovered.get(&norm) {
        if let Some(pid) = &choice.profile {
            if let Some(profile) = disc.profile_by_id(pid) {
                parts.push(profile.name.clone());
                parts.push(profile.id.clone());
                parts.push(profile.path.clone());
            } else {
                parts.push(pid.clone());
            }
        }
        if let (Some(pid), Some(cid)) = (&choice.profile, &choice.container)
            && let Some(cont) = disc.container_by_id(pid, cid)
        {
            parts.push(cont.name.clone());
            parts.push(cid.clone());
        }
    }
    parts.join(" ").to_lowercase()
}

/// Индексы выборов, проходящих фильтр поиска: подстрока без учёта регистра
/// по [`choice_haystack`]; пустой запрос — все выборы.
pub(crate) fn filtered_indices(
    choices: &[crate::profiles::Choice],
    browsers: &[Browser],
    discovered: &std::collections::HashMap<String, crate::profiles::Discovered>,
    query: &str,
) -> Vec<usize> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return (0..choices.len()).collect();
    }
    choices
        .iter()
        .enumerate()
        .filter(|(_, choice)| choice_haystack(choice, browsers, discovered).contains(&needle))
        .map(|(idx, _)| idx)
        .collect()
}

/// Следующий/предыдущий выбор внутри отфильтрованного списка; вне списка
/// направление от ближайшего края, пустой список выбор не меняет.
fn move_filtered_selection(selected: usize, filtered: &[usize], down: bool) -> usize {
    let Some(pos) = filtered.iter().position(|idx| *idx == selected) else {
        return filtered.first().copied().unwrap_or(selected);
    };
    let next = if down {
        (pos + 1).min(filtered.len() - 1)
    } else {
        pos.saturating_sub(1)
    };
    filtered[next]
}

/// Развёрнутость под предвыбор правила: профиль/контейнер виден, только если
/// его браузер (и профиль для контейнера) развёрнут на этот показ.
fn preselect_expansions(
    browsers: &[Browser],
    preselect: Option<&crate::profiles::Choice>,
) -> (
    std::collections::HashSet<String>,
    std::collections::HashSet<String>,
) {
    let mut expanded_browsers = std::collections::HashSet::new();
    let mut expanded_profiles = std::collections::HashSet::new();
    if let Some(choice) = preselect
        && choice.kind != crate::profiles::ChoiceKind::Browser
        && let Some(browser) = browsers.get(choice.browser)
    {
        let norm = crate::browsers::normalize_exe(&browser.exe);
        expanded_browsers.insert(norm.clone());
        if choice.kind == crate::profiles::ChoiceKind::Container
            && let Some(pid) = &choice.profile
        {
            expanded_profiles.insert(format!("{norm}|{pid}"));
        }
    }
    (expanded_browsers, expanded_profiles)
}

/// Демо-обнаружение профилей для снимков: выдуманные Example (Chromium, 3 профиля)
/// и Demo (Firefox, 2 профиля с контейнерами), ключи — нормализованные exe демо-браузеров.
pub(crate) fn demo_discovered() -> std::collections::HashMap<String, crate::profiles::Discovered> {
    use crate::profiles::{Discovered, DiscoveredContainer, DiscoveredProfile, Family};
    let demos = demo_browsers();
    let mut map = std::collections::HashMap::new();
    map.insert(
        crate::browsers::normalize_exe(&demos[0].exe),
        Discovered {
            family: Some(Family::Chromium),
            profiles: vec![
                DiscoveredProfile {
                    id: "Default".into(),
                    name: "Work".into(),
                    path: "Default".into(),
                    native_default: true,
                },
                DiscoveredProfile {
                    id: "Profile 2".into(),
                    name: "Personal".into(),
                    path: "Profile 2".into(),
                    native_default: false,
                },
                DiscoveredProfile {
                    id: "Profile 3".into(),
                    name: "Shopping".into(),
                    path: "Profile 3".into(),
                    native_default: false,
                },
            ],
            single_profile: None,
            containers: Vec::new(),
        },
    );
    let ff_main = r"c:\fake\firefox\main.default-release".to_string();
    let ff_alt = r"c:\fake\firefox\alt.default".to_string();
    map.insert(
        crate::browsers::normalize_exe(&demos[2].exe),
        Discovered {
            family: Some(Family::Chromium),
            profiles: vec![DiscoveredProfile {
                id: "Default".into(),
                name: "Main".into(),
                path: "Default".into(),
                native_default: true,
            }],
            single_profile: None,
            containers: Vec::new(),
        },
    );
    map.insert(
        crate::browsers::normalize_exe(&demos[1].exe),
        Discovered {
            family: Some(Family::Firefox),
            profiles: vec![
                DiscoveredProfile {
                    id: normalize_path_for_demo(&ff_main),
                    name: "Main".into(),
                    path: ff_main.clone(),
                    native_default: true,
                },
                DiscoveredProfile {
                    id: normalize_path_for_demo(&ff_alt),
                    name: "Archive".into(),
                    path: ff_alt.clone(),
                    native_default: false,
                },
            ],
            single_profile: None,
            containers: vec![(
                normalize_path_for_demo(&ff_main),
                vec![
                    DiscoveredContainer {
                        id: "1".into(),
                        name: "Finance".into(),
                        color: Some("blue".into()),
                    },
                    DiscoveredContainer {
                        id: "2".into(),
                        name: "Craft".into(),
                        color: Some("purple".into()),
                    },
                ],
            )],
        },
    );
    map
}

fn normalize_path_for_demo(path: &str) -> String {
    path.replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

/// Демо-выборы окна выбора для размеров снимков: первый браузер развёрнут,
/// чтобы снимок показывал подстроки профилей (размер окна — по тем же выборам).
pub(crate) fn demo_choices() -> Vec<crate::profiles::Choice> {
    crate::profiles::build_choices(
        &demo_browsers(),
        &demo_discovered(),
        &demo_picker_config(),
        &demo_expanded_browsers(),
        &std::collections::HashSet::new(),
    )
}

pub(crate) fn demo_expanded_browsers() -> std::collections::HashSet<String> {
    [crate::browsers::normalize_exe(&demo_browsers()[0].exe)]
        .into_iter()
        .collect()
}

pub(crate) fn demo_picker_config() -> crate::config::Settings {
    crate::config::Settings {
        language: crate::config::LangCfg::Ru,
        ..crate::config::Settings::default()
    }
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
    Search,
}

impl Scene {
    fn parse(s: &str) -> Scene {
        match s {
            "empty" => Scene::Empty,
            "error" => Scene::Error,
            "settings" => Scene::Settings,
            "search" => Scene::Search,
            _ => Scene::List,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Scene::List => "list",
            Scene::Empty => "empty",
            Scene::Error => "error",
            Scene::Settings => "settings",
            Scene::Search => "search",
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
    /// `--remember`: снимок picker с отмеченной галочкой запоминания (только сцены).
    pub(crate) remember: bool,
}

impl Shots {
    pub(crate) fn scene(&self) -> Scene {
        self.queue.front().map_or(Scene::List, |item| item.scene)
    }
}

impl Shots {
    /// `--screenshot <png|папка> [--theme light|dark] [--lang ru|en]
    /// [--scene list|empty|error|settings|search] [--tab browsers|rules|program]
    /// [--dialog editor|rule|about] [--remember]`.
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
        // Высота снимков — по формуле зон (язык на высоту не влияет: подсказки
        // двумя фиксированными строками); --remember добавляет предпросмотр.
        let remember_shot = args.iter().skip(1).any(|a| a == "--remember");
        let shots_list_h = choices_height(&demo_choices(), true, remember_shot, false);
        let size = match scene {
            Scene::Empty => [WIDTH, choices_height(&[], false, false, false)],
            // Демо-ссылка снимков — example.com: строка запоминания видима, Example развёрнут.
            Scene::List => [WIDTH, shots_list_h],
            Scene::Error => [WIDTH, shots_list_h + 132.0],
            Scene::Settings => [WIDTH, 420.0],
            // Поиск «exa» по демо-выборам: один отфильтрованный браузер + строка поиска.
            Scene::Search => {
                let demo = demo_choices();
                let filtered: Vec<crate::profiles::Choice> =
                    filtered_indices(&demo, &demo_browsers(), &demo_discovered(), "exa")
                        .into_iter()
                        .map(|i| demo[i].clone())
                        .collect();
                let search_h = choices_height(&filtered, true, remember_shot, true);
                [WIDTH, search_h]
            }
        };
        Some(Shots {
            size,
            persist_path: std::env::temp_dir().join("switcheroo-screenshots.ron"),
            queue,
            frame: 0,
            asked: false,
            failed: Default::default(),
            remember: remember_shot,
        })
    }
}

struct PickerApp {
    url: String,
    browsers: Vec<Browser>,
    choices: Vec<crate::profiles::Choice>,
    discovered: std::collections::HashMap<String, crate::profiles::Discovered>,
    selected: usize,
    lang: Lang,
    /// Ошибка запуска: имя браузера и текст ошибки из ОС.
    error: Option<(String, String)>,
    /// Выбор двигали клавишами: выбранную строку нужно прокрутить в экран.
    pending_scroll: bool,
    shots: Option<Shots>,
    icons: crate::exe_icons::IconCache,
    /// Кэш картинок профилей Chromium (аватар по идентичности, один декод за запуск).
    avatars: crate::profile_icons::AvatarCache,
    config: crate::config::Settings,
    remember: bool,
    remember_visible_flag: bool,
    /// Сессионная развёрнутость: picker всегда стартует свёрнутым (решение владельца 10.12.2026),
    /// кроме развёрнутости под предвыбор профиля/контейнера правила «Показать выбор».
    expanded_browsers: std::collections::HashSet<String>,
    expanded_profiles: std::collections::HashSet<String>,
    /// Запущен ли браузер (один снимок процессов на показ); кадр не переснимает.
    running: Vec<bool>,
    /// Закреплено поверх всех окон (F1); только сессия показа, старт — не закреплено.
    pinned: bool,
    /// Текст поиска по видимым выборам; поле видно при `search_active` или непустом тексте.
    search_query: String,
    search_active: bool,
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
    ToggleExpand(String),
}

impl PickerApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        url: String,
        browsers: Vec<Browser>,
        config: crate::config::Settings,
        selected: usize,
        discovered: std::collections::HashMap<String, crate::profiles::Discovered>,
        preselect: Option<crate::profiles::Choice>,
    ) -> PickerApp {
        let lang = config.language.to_kit();
        crate::accent::install_with_appearance(&cc.egui_ctx, config.theme, config.font_scale_pct());
        anvil_ui::lang::set_language(&cc.egui_ctx, lang);
        let remember_visible_flag = remember_visible(&url, browsers.len());
        let (expanded_browsers, expanded_profiles) =
            preselect_expansions(&browsers, preselect.as_ref());
        let choices = crate::profiles::build_choices(
            &browsers,
            &discovered,
            &config,
            &expanded_browsers,
            &expanded_profiles,
        );
        // Предвыбор правила — точный выбор; недоступен — строка его браузера.
        let selected = preselect
            .as_ref()
            .and_then(|want| {
                choices.iter().position(|c| {
                    c.browser == want.browser
                        && c.kind == want.kind
                        && c.profile == want.profile
                        && c.container == want.container
                })
            })
            .unwrap_or_else(|| {
                choices
                    .iter()
                    .position(|c| {
                        c.browser == selected && c.kind == crate::profiles::ChoiceKind::Browser
                    })
                    .unwrap_or(0)
            });
        // Один снимок процессов на показ окна (не на кадр): как кэш значков.
        let running_names = crate::running::snapshot_running_names();
        let running = crate::running::running_flags(
            &browsers.iter().map(|b| b.exe.clone()).collect::<Vec<_>>(),
            &running_names,
        );
        PickerApp {
            url,
            browsers,
            choices,
            discovered,
            selected,
            lang,
            error: None,
            pending_scroll: false,
            shots: None,
            icons: crate::exe_icons::IconCache::default(),
            avatars: crate::profile_icons::AvatarCache::default(),
            config,
            remember: false,
            remember_visible_flag,
            expanded_browsers,
            expanded_profiles,
            running,
            pinned: false,
            search_query: String::new(),
            search_active: false,
        }
    }

    fn rebuild_choices(&mut self) {
        self.choices = crate::profiles::build_choices(
            &self.browsers,
            &self.discovered,
            &self.config,
            &self.expanded_browsers,
            &self.expanded_profiles,
        );
        if self.selected >= self.choices.len() {
            self.selected = self.choices.len().saturating_sub(1);
        }
        self.clamp_selected_to_filter();
    }

    /// Строка поиска показывается, только когда есть браузеры и поиск активен
    /// (Ctrl+F/Ctrl+K, фокус) или текст ещё не очищен.
    fn search_visible(&self) -> bool {
        !self.browsers.is_empty() && (self.search_active || !self.search_query.is_empty())
    }

    fn filtered(&self) -> Vec<usize> {
        filtered_indices(
            &self.choices,
            &self.browsers,
            &self.discovered,
            &self.search_query,
        )
    }

    /// Выбор после смены фильтра/развёрнутости: прежний, если проходит фильтр,
    /// иначе первый отфильтрованный; пустой фильтр выбор не трогает.
    fn clamp_selected_to_filter(&mut self) {
        let filtered = self.filtered();
        if !filtered.is_empty() && !filtered.contains(&self.selected) {
            self.selected = filtered[0];
        }
    }

    /// Высота окна сейчас: по отфильтрованным выборам и видимому поиску,
    /// плюс блок ошибки запуска, когда он показан.
    fn window_height(&self, search_visible: bool) -> f32 {
        let displayed: Vec<crate::profiles::Choice> = self
            .filtered()
            .into_iter()
            .map(|i| self.choices[i].clone())
            .collect();
        let mut h = choices_height(
            &displayed,
            self.remember_visible_flag,
            self.remember && self.remember_visible_flag,
            search_visible,
        );
        if let Some((name, message)) = &self.error {
            h = (h + error_block_height(name, message)).min(720.0);
        }
        h
    }

    fn apply_height(&self, ctx: &egui::Context, search_visible: bool) {
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
            WIDTH,
            self.window_height(search_visible),
        )));
    }

    /// Окно для снимков: выдуманные браузеры, тема и язык — из очереди.
    fn shots(cc: &eframe::CreationContext<'_>, shots: Shots) -> PickerApp {
        crate::accent::install(&cc.egui_ctx, ThemeChoice::Dark);
        anvil_ui::motion::set_reduced(&cc.egui_ctx, true);
        let demo_url = "https://example.com/some/long/path?query=1";
        let remember_visible_flag = remember_visible(demo_url, 3);
        let discovered = demo_discovered();
        let config = demo_picker_config();
        let demo_list = demo_browsers();
        let choices = crate::profiles::build_choices(
            &demo_list,
            &discovered,
            &config,
            &demo_expanded_browsers(),
            &std::collections::HashSet::new(),
        );
        // Снимки детерминированы: живой снимок процессов там не нужен.
        let running = vec![false; demo_list.len()];
        PickerApp {
            config,
            remember: shots.remember,
            remember_visible_flag,
            expanded_browsers: demo_expanded_browsers(),
            expanded_profiles: std::collections::HashSet::new(),
            icons: crate::exe_icons::IconCache::default(),
            avatars: crate::profile_icons::AvatarCache::default(),
            url: demo_url.to_string(),
            browsers: demo_list,
            choices,
            discovered,
            selected: 0,
            lang: Lang::Ru,
            error: None,
            pending_scroll: false,
            shots: Some(shots),
            running,
            pinned: false,
            search_query: String::new(),
            search_active: false,
        }
    }

    fn confirm(&mut self, ctx: &egui::Context, idx: usize) {
        self.confirm_with(ctx, idx, false);
    }

    fn confirm_with(&mut self, ctx: &egui::Context, idx: usize, privacy: bool) {
        let Some(choice) = self.choices.get(idx).cloned() else {
            return;
        };
        let Some(browser) = self.browsers.get(choice.browser).cloned() else {
            return;
        };
        self.selected = idx;
        let norm = crate::browsers::normalize_exe(&browser.exe);
        let disc = self.discovered.get(&norm).cloned().unwrap_or_default();
        // Приватность Alt+цифра: аргументы профиля и приватный флаг — оба перед ссылкой;
        // у неизвестного/`своего` браузера приватного флага нет, запуск обычный.
        let is_custom = self
            .config
            .custom
            .iter()
            .any(|c| crate::browsers::normalize_exe(&c.command) == norm);
        let resolved = crate::profiles::resolve_choice_privacy(
            &choice,
            &disc,
            &browser.exe,
            is_custom,
            privacy,
        );
        let transformed = resolved
            .container_name
            .as_ref()
            .map(|name| crate::profiles::container_url(&self.url, name));
        match crate::browsers::launch_choice(
            &browser,
            &self.url,
            &resolved.args,
            transformed.as_deref(),
            &current_env(),
        ) {
            Ok(_child) => {
                // Запоминаем только после успешного запуска; ошибка сохранения
                // не отменяет уже открытый браузер — только журнал в stderr.
                if self.remember && self.remember_visible_flag {
                    let host = crate::rules::host_of(&self.url);
                    let prefs = self.config.profiles_for(&norm).cloned();
                    let stored =
                        crate::profiles::stored_profile_ref(&choice, &disc, prefs.as_ref());
                    crate::config::upsert_rule(&mut self.config, &host, &browser.exe, stored);
                    if let Err(err) = self.config.save() {
                        eprintln!("switcheroo: could not save remembered rule: {err}");
                    }
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close)
            }
            Err(e) => {
                let message = e.to_string();
                // Окно растёт под блок ошибки, а не сжимает список.

                self.error = Some((browser.name.clone(), message));
                let search_visible = self.search_visible();
                self.apply_height(ctx, search_visible);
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
                Scene::Search => {
                    self.browsers = demo_browsers();
                    self.error = None;
                }
            }
            self.discovered = demo_discovered();
            self.config = demo_picker_config();
            self.remember = shots.remember;
            self.remember_visible_flag = remember_visible(&self.url, self.browsers.len());
            self.choices = crate::profiles::build_choices(
                &self.browsers,
                &self.discovered,
                &self.config,
                &self.expanded_browsers,
                &self.expanded_profiles,
            );
            self.selected = 0;
            self.running = vec![false; self.browsers.len()];
            self.search_query = String::new();
            self.search_active = false;
            if item.scene == Scene::Search {
                self.search_query = "exa".to_string();
                self.search_active = true;
                let filtered = filtered_indices(
                    &self.choices,
                    &self.browsers,
                    &self.discovered,
                    &self.search_query,
                );
                if let Some(first) = filtered.first() {
                    self.selected = *first;
                }
                ctx.memory_mut(|m| m.request_focus(search_id()));
            }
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
        // Печатные клавиши в фокусе поля поиска не перехватываем: их забирает
        // само поле (egui) как текст. Цифры, Alt+цифры (приватно) и Ctrl+C
        // (копирование текста поля) работают только без фокуса поля; стрелки
        // и Enter по-прежнему наши и ходят по отфильтрованным выборам.
        let search_focused = ctx.memory(|m| m.has_focus(search_id()));
        // Alt+цифры съедаем раньше голых цифр, чтобы Alt-вариант не ушёл обычным.
        let (escape, down, up, enter, f1, copy, search_shortcut, digit, alt_digit) =
            ctx.input_mut(|i| {
                let escape = i.consume_key(egui::Modifiers::NONE, Key::Escape);
                let down = i.consume_key(egui::Modifiers::NONE, Key::ArrowDown)
                    || i.consume_key(egui::Modifiers::NONE, Key::Tab);
                let up = i.consume_key(egui::Modifiers::NONE, Key::ArrowUp)
                    || i.consume_key(egui::Modifiers::SHIFT, Key::Tab);
                let enter = i.consume_key(egui::Modifiers::NONE, Key::Enter);
                // F1 потребляем: иначе egui покажет свою справку.
                let f1 = i.consume_key(egui::Modifiers::NONE, Key::F1);
                let copy = !search_focused
                    && (i.consume_key(egui::Modifiers::CTRL, Key::C)
                        || i.consume_key(egui::Modifiers::COMMAND, Key::C));
                let search_shortcut = i.consume_key(egui::Modifiers::CTRL, Key::F)
                    || i.consume_key(egui::Modifiers::CTRL, Key::K);
                let mut alt_digit = None;
                if !search_focused {
                    for (key, _) in DIGIT_KEYS {
                        if i.consume_key(egui::Modifiers::ALT, key) {
                            alt_digit = key_digit(key);
                            break;
                        }
                    }
                }
                let mut digit = None;
                if !search_focused && alt_digit.is_none() {
                    for (key, _) in DIGIT_KEYS {
                        if i.consume_key(egui::Modifiers::NONE, key) {
                            digit = key_digit(key);
                            break;
                        }
                    }
                }
                (
                    escape,
                    down,
                    up,
                    enter,
                    f1,
                    copy,
                    search_shortcut,
                    digit,
                    alt_digit,
                )
            });
        if search_shortcut && !self.browsers.is_empty() {
            self.search_active = true;
            ctx.memory_mut(|m| m.request_focus(search_id()));
            self.apply_height(ctx, true);
            return;
        }
        if escape {
            // Первый Esc по активному поиску очищает его и уводит фокус;
            // отменяет окно только второй Esc без поиска.
            if self.search_visible() {
                let was_selected = self.selected;
                self.search_query.clear();
                self.search_active = false;
                self.selected = was_selected.min(self.choices.len().saturating_sub(1));
                ctx.memory_mut(|m| m.surrender_focus(search_id()));
                self.apply_height(ctx, false);
                return;
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if f1 {
            // Закрепление только на сессию показа; старт окна — не закреплено.
            self.pinned = !self.pinned;
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if self.pinned {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            }));
            return;
        }
        if copy {
            // Молча, без визуального подтверждения (как mortenn CopyUrl).
            ctx.copy_text(self.url.clone());
            return;
        }
        if self.choices.is_empty() {
            return;
        }
        let filtered = self.filtered();
        if filtered.is_empty() {
            return;
        }
        if down {
            self.selected = move_filtered_selection(self.selected, &filtered, true);
            self.pending_scroll = true;
        }
        if up {
            self.selected = move_filtered_selection(self.selected, &filtered, false);
            self.pending_scroll = true;
        }
        if enter {
            self.confirm(ctx, self.selected);
            return;
        }
        // Цифры не зависят от стрелочного выбора: N — N-й видимый выбор
        // (при поиске — N-й отфильтрованный).
        if let Some(digit) = digit
            && let Some(pos) = digit_choice_index(digit, filtered.len())
        {
            self.confirm(ctx, filtered[pos]);
            return;
        }
        if let Some(digit) = alt_digit
            && let Some(pos) = digit_choice_index(digit, filtered.len())
        {
            self.confirm_with(ctx, filtered[pos], true);
        }
    }

    /// Поле поиска по образцу `search_field` набора: лупа, рамка `field`,
    /// в фокусе — акцент; пустое поле показывает подсказку Ctrl+F, непустое —
    /// кнопку очистки. Возвращает ответ поля и нажата ли очистка.
    fn search_field(
        ui: &mut egui::Ui,
        p: &Palette,
        lang: Lang,
        value: &mut String,
    ) -> (egui::Response, bool) {
        let id = search_id();
        let focused = ui.memory(|m| m.has_focus(id));
        let border = if focused { p.accent } else { p.border };
        let total_w = ui.available_width();
        let mut cleared = false;
        let response = egui::Frame::new()
            .fill(p.field)
            .stroke(egui::Stroke::new(1.0, border))
            .corner_radius(anvil_ui::theme::radius::CONTROL)
            .inner_margin(Margin {
                left: 8,
                right: 6,
                top: 0,
                bottom: 0,
            })
            .show(ui, |ui| {
                ui.set_width((total_w - 16.0).max(40.0));
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    anvil_ui::icons::paint(ui.painter(), rect, Icon::Search, p.faint);
                    let reserve = if value.is_empty() { 64.0 } else { 26.0 };
                    let edit = egui::TextEdit::singleline(value)
                        .id(id)
                        .margin(Margin::ZERO)
                        .font(egui::FontId::proportional(14.0))
                        .hint_text(RichText::new(text(lang, "Поиск")).color(p.faint))
                        .frame(egui::Frame::NONE)
                        .desired_width((ui.available_width() - reserve).max(40.0));
                    let r = ui.add(edit);
                    if value.is_empty() {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            for key in ["Ctrl", "F"] {
                                let _ = widgets::kbd(ui, key);
                            }
                        });
                    } else {
                        // Маленькая кнопка очистки в той же строке поля (22 px,
                        // высота поля от текста не растёт).
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                        let color = if resp.hovered() { p.text } else { p.weak };
                        anvil_ui::icons::paint(
                            ui.painter(),
                            Rect::from_center_size(rect.center(), Vec2::splat(14.0)),
                            Icon::Close,
                            color,
                        );
                        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                        if resp.clicked() {
                            cleared = true;
                        }
                        resp.on_hover_text(text(lang, "Очистить"));
                    }
                    r
                })
                .inner
            })
            .inner;
        (response, cleared)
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

    /// Строка галочки запоминания: коробка 18px в колонке значков браузеров
    /// (отступ 12, как у значков строк), подпись основным текстом 14px. Клик
    /// по всей строке переключает; возвращает `true`, если переключила.
    fn remember_checkbox_row(
        ui: &mut egui::Ui,
        p: &Palette,
        lang: Lang,
        remember: &mut bool,
    ) -> bool {
        let row_top = ui.cursor().top();
        let row_left = ui.cursor().min.x;
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            let (box_area, _) = ui.allocate_exact_size(Vec2::splat(20.0), egui::Sense::hover());
            let inner = box_area.shrink(1.0);
            if *remember {
                ui.painter()
                    .rect_filled(inner, CornerRadius::same(4), p.accent);
                let check = vec![
                    egui::pos2(inner.left() + 4.5, inner.top() + 9.5),
                    egui::pos2(inner.left() + 8.0, inner.top() + 13.5),
                    egui::pos2(inner.left() + 13.5, inner.top() + 5.0),
                ];
                ui.painter().add(egui::Shape::line(
                    check,
                    egui::Stroke::new(2.0, p.on_accent),
                ));
            } else {
                ui.painter()
                    .rect_filled(inner, CornerRadius::same(4), p.raised);
                ui.painter().rect_stroke(
                    inner,
                    CornerRadius::same(4),
                    egui::Stroke::new(1.0, p.border_strong),
                    egui::StrokeKind::Inside,
                );
            }
            ui.add_space(8.0);
            ui.label(
                RichText::new(text(lang, "Запоминать для этого сайта"))
                    .size(14.0)
                    .color(p.text),
            );
        });
        let right = ui.cursor().max.x;
        let rect = Rect::from_min_max(
            egui::pos2(row_left, row_top),
            egui::pos2(right, row_top + 20.0),
        );
        let resp = ui.interact(
            rect,
            ui.make_persistent_id("picker-remember-row"),
            Sense::click(),
        );
        let clicked = resp.clicked();
        resp.on_hover_cursor(CursorIcon::PointingHand);
        if clicked {
            *remember = !*remember;
            true
        } else {
            false
        }
    }

    /// Строка предпросмотра правила под галочкой: шаблон с {} хоста и браузера.
    fn preview_line(lang: Lang, host: &str, browser: &str) -> String {
        text(lang, "Создастся правило: {} → {}")
            .replacen("{}", host, 1)
            .replacen("{}", browser, 1)
    }

    /// Одна строка подсказки клавиш: группы чипов `kbd` с короткими подписями.
    /// Высота строки фиксирована (`HINT_ROW_H`), переноса нет.
    fn hint_row(ui: &mut egui::Ui, p: &Palette, lang: Lang, groups: &[(&[&str], &str)]) {
        ui.horizontal(|ui| {
            ui.set_min_height(HINT_ROW_H);
            ui.spacing_mut().item_spacing.x = 0.0;
            for (gi, (keys, label)) in groups.iter().enumerate() {
                if gi > 0 {
                    ui.add_space(8.0);
                }
                for (ki, key) in keys.iter().enumerate() {
                    if ki > 0 {
                        ui.add_space(2.0);
                    }
                    widgets::kbd(ui, key);
                }
                ui.add_space(4.0);
                ui.label(RichText::new(text(lang, label)).size(12.0).color(p.weak));
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn browser_row(
        ui: &mut egui::Ui,
        p: &Palette,
        row: PickerRow<'_>,
        idx: usize,
        selected: bool,
        running: bool,
        lang: Lang,
        scroll_into_view: bool,
        action: &mut Option<UiAction>,
        has_expand: bool,
        expanded: bool,
        expand_key: &str,
    ) {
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
                // Правый щелчок по значку — папка браузера (строку не запускает).
                let icon_resp = match icon {
                    Some(handle) => {
                        ui.add(egui::Image::new(handle).fit_to_exact_size(Vec2::splat(28.0)))
                    }
                    None => widgets::item_mark(ui, None, Icon::Window, 28.0),
                };
                let icon_resp = ui.interact(
                    icon_resp.rect,
                    ui.make_persistent_id(("picker-browser-icon", idx)),
                    Sense::click(),
                );
                if icon_resp.secondary_clicked() {
                    crate::browsers::open_browser_folder(&browser.exe, browser.exists);
                }
                ui.add_space(8.0);
                // Путь к exe в picker не показывается (только в настройках): имя
                // одно, горизонтальная вёрстка центрирует его по высоте строки 54.
                // Полужирное имя — выбранная строка и запущенный браузер (невыбранный
                // запущенный тоже): running пришёл из одного снимка на показ.
                let name_label = if selected || running {
                    RichText::new(truncate(&browser.name, 24)).font(anvil_ui::semibold(14.0))
                } else {
                    RichText::new(truncate(&browser.name, 24)).size(14.0)
                };
                ui.label(name_label.color(p.text))
                    .on_hover_text(browser.name.clone());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if has_expand {
                        let chevron = if expanded {
                            Icon::ChevronUp
                        } else {
                            Icon::ArrowDown
                        };
                        if widgets::icon_button(ui, chevron, text(lang, "Профили")).clicked()
                        {
                            *action = Some(UiAction::ToggleExpand(expand_key.to_string()));
                        }
                        ui.add_space(2.0);
                    }
                    let (label, tone) = Self::status(browser, lang);
                    widgets::badge(ui, label, tone);
                    ui.add_space(10.0);
                });
            });
        });
        if action.is_none() && response.clicked() {
            *action = Some(UiAction::Confirm(idx));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn sub_row(
        ui: &mut egui::Ui,
        p: &Palette,
        idx: usize,
        selected: bool,
        lang: Lang,
        scroll_into_view: bool,
        action: &mut Option<UiAction>,
        indent: f32,
        name: &str,
        mono_right: &str,
        default_badge: bool,
        has_expand: bool,
        expanded: bool,
        expand_key: &str,
        avatar: Option<&egui::TextureHandle>,
        dot: Option<egui::Color32>,
    ) {
        let response = widgets::list_row(
            ui,
            ui.make_persistent_id(("switcheroo-profile-row", idx)),
            selected,
            40.0,
            name,
        );
        if selected && scroll_into_view {
            response.scroll_to_me(Some(Align::Center));
        }
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        ui.scope_builder(egui::UiBuilder::new().max_rect(response.rect), |ui| {
            ui.horizontal(|ui| {
                // Слот 24px перед именем: картинка аватара профиля или точка
                // контейнера; без них слот пуст — позиция имени та же, что была
                // до картинок (12 + indent + 24 знака + 8), и строка читается
                // ребёнком строки браузера напрямую выше.
                ui.add_space(12.0 + indent);
                if let Some(tex) = avatar {
                    // Скругление 6, как у знака-подстроки макета, вместо острой фотографии.
                    ui.add(
                        egui::Image::new(tex)
                            .fit_to_exact_size(Vec2::splat(24.0))
                            .corner_radius(6.0),
                    );
                } else if let Some(color) = dot {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::hover());
                    ui.painter().circle_filled(rect.center(), 5.5, color);
                } else {
                    ui.add_space(24.0);
                }
                ui.add_space(8.0);
                let name_label = if selected {
                    RichText::new(truncate(name, 28)).font(anvil_ui::semibold(14.0))
                } else {
                    RichText::new(truncate(name, 28)).size(14.0)
                };
                ui.label(name_label.color(p.text))
                    .on_hover_text(name.to_string());
                if default_badge {
                    widgets::badge(ui, text(lang, "Основной"), Tone::Accent);
                }
                // Моноширинная идентичность справа обрезается по фактически
                // доступной ширине (с запасом под скроллбар списка), а не по
                // числу символов: иначе длинный путь уезжает под край окна.
                let mono_max = if mono_right.is_empty() {
                    0.0
                } else {
                    let reserve = SCROLLBAR_RESERVE + if has_expand { 30.0 } else { 0.0 };
                    (ui.available_width() - reserve - 10.0).max(0.0)
                };
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(SCROLLBAR_RESERVE);
                    if has_expand {
                        let chevron = if expanded {
                            Icon::ChevronUp
                        } else {
                            Icon::ArrowDown
                        };
                        if widgets::icon_button(ui, chevron, text(lang, "Профили")).clicked()
                        {
                            *action = Some(UiAction::ToggleExpand(expand_key.to_string()));
                        }
                        ui.add_space(2.0);
                    }
                    if mono_max >= 20.0 {
                        let fitted = crate::settings::fit_to_width(
                            ui,
                            mono_right,
                            egui::FontId::monospace(12.5),
                            mono_max,
                        );
                        widgets::mono(ui, &fitted, None).on_hover_text(mono_right.to_string());
                        ui.add_space(10.0);
                    }
                });
            });
        });
        if action.is_none() && response.clicked() {
            *action = Some(UiAction::Confirm(idx));
        }
    }
}

impl PickerApp {
    /// Принятый по IPC адрес: сброс запоминания и поиска, правило решает как
    /// в run_url — совпало и доступно → прямой запуск и закрытие (`true`),
    /// иначе новый URL с предвыбором браузера правила и пересчётом высоты.
    fn apply_incoming_url(&mut self, ctx: &egui::Context, url: String) -> bool {
        self.url = url.clone();
        self.remember = false;
        self.remember_visible_flag = remember_visible(&url, self.browsers.len());
        self.error = None;
        self.search_query.clear();
        self.search_active = false;
        ctx.memory_mut(|m| m.surrender_focus(search_id()));
        let host = crate::rules::host_of(&url);
        let mut preselect_browser: Option<usize> = None;
        if let Some(hit) = crate::rules::best_rule(&host, &self.config.rules)
            && let Some(bi) = self
                .browsers
                .iter()
                .position(|b| crate::browsers::normalize_exe(&b.exe) == hit.rule.target)
        {
            preselect_browser = Some(bi);
            let browser = self.browsers[bi].clone();
            if browser.exists {
                let norm = crate::browsers::normalize_exe(&browser.exe);
                let disc = self.discovered.get(&norm).cloned().unwrap_or_default();
                let prefs = self.config.profiles_for(&norm).cloned();
                let (status, resolved) =
                    crate::profiles::resolve_rule(hit.rule, &disc, prefs.as_ref());
                if status == crate::profiles::RuleResolve::Launch {
                    let transformed = resolved
                        .container_name
                        .as_ref()
                        .map(|name| crate::profiles::container_url(&url, name));
                    match crate::browsers::launch_choice(
                        &browser,
                        &url,
                        &resolved.args,
                        transformed.as_deref(),
                        &current_env(),
                    ) {
                        Ok(_child) => {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            return true;
                        }
                        Err(err) => {
                            eprintln!("switcheroo: rule launch failed: {err}");
                        }
                    }
                }
            }
        }
        self.selected = preselect_browser
            .and_then(|bi| {
                self.choices
                    .iter()
                    .position(|c| c.browser == bi && c.kind == crate::profiles::ChoiceKind::Browser)
            })
            .unwrap_or(0);
        self.apply_height(ctx, false);
        false
    }
}

impl eframe::App for PickerApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.shots.is_some() {
            let _ = self.shoot_step(ctx);
        } else {
            // Принятые по каналу адреса обрабатываются по очереди; последний
            // определяет финальное состояние, прямой запуск закрывает окно.
            for url in crate::ipc::drain_incoming() {
                if self.apply_incoming_url(ctx, url) {
                    break;
                }
            }
            if crate::ipc::server_alive() {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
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
        let mut search_dirty = false;
        let mut remember_changed = false;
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
                // С поиском зазоры теснее на 12 суммарно (здесь 6, ниже ещё 2+4):
                // высота окна растёт ровно на 36, а подвал не должен вылезать.
                ui.add_space(if self.search_visible() { 4.0 } else { 10.0 });

                // Поиск под шапкой: поле 30 + зазор 6 = строка +36 к высоте окна.
                // Печать правит список ниже в этом же кадре; выбор уходит на
                // первый отфильтрованный, окно переразмеряется после кадра.
                if self.search_visible() {
                    let (resp, cleared) = Self::search_field(ui, &p, lang, &mut self.search_query);
                    // Зазор 6 перед списком даёт сама область прокрутки (замерено
                    // на снимке), итого строка поиска ровно +36 к высоте окна.
                    if cleared {
                        self.search_query.clear();
                        ctx.memory_mut(|m| m.request_focus(search_id()));
                    }
                    if resp.changed() || cleared {
                        search_dirty = true;
                        self.clamp_selected_to_filter();
                    }
                }

                if self.browsers.is_empty() {
                    widgets::empty_state(
                        ui,
                        Icon::Window,
                        text(lang, "Браузеры не найдены"),
                        text(lang, "Установите браузер и запустите Switcheroo снова."),
                    );
                } else {
                    let filtered = self.filtered();
                    // Резерв под зоны под списком — те же константы, что в формуле
                    // высоты: иначе вьюпорт области прокрутки оставляет мёртвый
                    // зазор между последним рядом и зоной запоминания/подсказок.
                    let preview_on = self.remember && self.remember_visible_flag;
                    let below = (if self.remember_visible_flag {
                        REMEMBER_ZONE_H
                    } else {
                        0.0
                    }) + (if preview_on { PREVIEW_ZONE_H } else { 0.0 })
                        + self.error.as_ref().map_or(HINT_ZONE_H, |(name, message)| {
                            error_block_height(name, message) + 16.0
                        });
                    // Высота контента списка (до 8 строк в окне, дальше прокрутка):
                    // вьюпорт равен ей точно — пустого места под последним рядом нет.
                    let content_h = if filtered.is_empty() {
                        EMPTY_STATE_H
                    } else {
                        let shown = filtered.len().min(8);
                        filtered[..shown]
                            .iter()
                            .map(|&i| match self.choices[i].kind {
                                crate::profiles::ChoiceKind::Browser => ROW_H,
                                _ => 40.0,
                            })
                            .sum::<f32>()
                            + ((shown - 1) as f32 * LIST_GAP)
                    };
                    let show_height = (ui.available_height() - below).min(content_h).max(60.0);
                    let row_icons: Vec<Option<egui::TextureHandle>> = self
                        .browsers
                        .iter()
                        .map(|b| b.exe.clone())
                        .collect::<Vec<_>>()
                        .into_iter()
                        .map(|exe| self.icons.texture_for(&ctx, &exe))
                        .collect();
                    // Область сжимается до контента: с коротким отфильтрованным
                    // списком иначе отдаёт лишнюю высоту и выталкивает подвал.
                    egui::ScrollArea::vertical()
                        .max_height(show_height)
                        .min_scrolled_height(0.0)
                        .auto_shrink([true, true])
                        .show(ui, |ui| {
                            if filtered.is_empty() {
                                widgets::empty_state(
                                    ui,
                                    Icon::Search,
                                    text(lang, "Ничего не найдено"),
                                    text(lang, "Попробуйте другой запрос."),
                                );
                            }
                            let mut first_row = true;
                            for idx in &filtered {
                                // Зазор — только между строками: хвостовой после
                                // последней строки в высоту контента не входит.
                                if first_row {
                                    first_row = false;
                                } else {
                                    ui.add_space(LIST_GAP);
                                }
                                let idx = *idx;
                                let choice = &self.choices[idx];
                                let browser = &self.browsers[choice.browser];
                                let norm = crate::browsers::normalize_exe(&browser.exe);
                                let disc = self.discovered.get(&norm);
                                let prefs = self.config.profiles_for(&norm);
                                let icon = row_icons[choice.browser].as_ref();
                                match choice.kind {
                                    crate::profiles::ChoiceKind::Browser => {
                                        let visible_containers_single = disc
                                            .and_then(|d| {
                                                d.single_profile.as_deref().map(|single| {
                                                    d.containers_of(single)
                                                        .iter()
                                                        .filter(|c| {
                                                            !prefs.is_some_and(|pr| {
                                                                pr.hidden_containers.iter().any(
                                                                    |(prof, cont)| {
                                                                        prof == single
                                                                            && cont == &c.id
                                                                    },
                                                                )
                                                            })
                                                        })
                                                        .count()
                                                })
                                            })
                                            .unwrap_or(0);
                                        let has_expand = disc.is_some_and(|d| {
                                            d.profiles.len() > 1 || visible_containers_single > 0
                                        });
                                        Self::browser_row(
                                            ui,
                                            &p,
                                            PickerRow { browser, icon },
                                            idx,
                                            idx == self.selected,
                                            self.running
                                                .get(choice.browser)
                                                .copied()
                                                .unwrap_or(false),
                                            lang,
                                            self.pending_scroll,
                                            &mut action,
                                            has_expand,
                                            self.expanded_browsers.contains(&norm),
                                            &norm,
                                        );
                                    }
                                    crate::profiles::ChoiceKind::Profile => {
                                        let pid = choice.profile.as_deref().unwrap_or("");
                                        let profile = disc.and_then(|d| d.profile_by_id(pid));
                                        let (name, mono) = match profile {
                                            Some(prof) => (prof.name.clone(), prof.id.clone()),
                                            None => (pid.to_string(), String::new()),
                                        };
                                        let eff_id = prefs
                                            .and_then(|pr| pr.default.clone())
                                            .filter(|id| {
                                                disc.is_some_and(|d| d.profile_by_id(id).is_some())
                                            })
                                            .or_else(|| {
                                                disc.and_then(|d| {
                                                    d.profiles
                                                        .iter()
                                                        .find(|x| x.native_default)
                                                        .map(|x| x.id.clone())
                                                })
                                            })
                                            .or_else(|| {
                                                disc.and_then(|d| {
                                                    d.profiles.first().map(|x| x.id.clone())
                                                })
                                            });
                                        let is_default = eff_id.as_deref() == Some(pid);
                                        let cont_count = disc.map_or(0, |d| {
                                            d.containers_of(pid)
                                                .iter()
                                                .filter(|c| {
                                                    !prefs.is_some_and(|pr| {
                                                        pr.hidden_containers.iter().any(
                                                            |(prof, cont)| {
                                                                prof == pid && cont == &c.id
                                                            },
                                                        )
                                                    })
                                                })
                                                .count()
                                        });
                                        let avatar = profile.and_then(|prof| {
                                            self.avatars.texture_for_profile(
                                                &ctx,
                                                &browser.exe,
                                                prof,
                                            )
                                        });
                                        Self::sub_row(
                                            ui,
                                            &p,
                                            idx,
                                            idx == self.selected,
                                            lang,
                                            self.pending_scroll,
                                            &mut action,
                                            36.0,
                                            &name,
                                            &mono,
                                            is_default,
                                            cont_count > 0,
                                            self.expanded_profiles
                                                .contains(&format!("{norm}|{pid}")),
                                            &format!("{norm}|{pid}"),
                                            avatar.as_ref(),
                                            None,
                                        );
                                    }
                                    crate::profiles::ChoiceKind::Container => {
                                        let pid = choice.profile.as_deref().unwrap_or("");
                                        let cid = choice.container.as_deref().unwrap_or("");
                                        let cname = disc
                                            .and_then(|d| d.container_by_id(pid, cid))
                                            .map(|c| c.name.clone())
                                            .unwrap_or_else(|| cid.to_string());
                                        let dot = disc
                                            .and_then(|d| d.container_by_id(pid, cid))
                                            .and_then(|c| c.color.as_deref())
                                            .and_then(crate::profiles::container_color_hex)
                                            .map(|(r, g, b)| egui::Color32::from_rgb(r, g, b));
                                        Self::sub_row(
                                            ui,
                                            &p,
                                            idx,
                                            idx == self.selected,
                                            lang,
                                            self.pending_scroll,
                                            &mut action,
                                            72.0,
                                            &cname,
                                            "",
                                            false,
                                            false,
                                            false,
                                            "",
                                            None,
                                            dot,
                                        );
                                    }
                                }
                            }
                        });
                }

                if self.remember_visible_flag && !self.browsers.is_empty() {
                    // Футер-зона: разделитель во всю внутреннюю ширину над галочкой.
                    ui.add_space(6.0);
                    let (div_rect, _) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                    ui.painter().hline(
                        div_rect.x_range(),
                        div_rect.center().y,
                        egui::Stroke::new(1.0, p.border),
                    );
                    ui.add_space(2.0);
                    if Self::remember_checkbox_row(ui, &p, lang, &mut self.remember) {
                        remember_changed = true;
                    }
                    if self.remember {
                        // Предпросмотр правила: хост ссылки → выбранный браузер.
                        ui.add_space(2.0);
                        if let Some(choice) = self.choices.get(self.selected)
                            && let Some(browser) = self.browsers.get(choice.browser)
                        {
                            let host = crate::rules::host_of(&self.url);
                            let preview = Self::preview_line(lang, &host, &browser.name);
                            ui.allocate_ui_with_layout(
                                Vec2::new(ui.available_width(), 16.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.label(
                                        RichText::new(preview).size(12.5).color(p.accent_text),
                                    );
                                },
                            );
                        }
                    }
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
                    // Подсказки клавиш: две детерминированные строки чипов `kbd`.
                    ui.add_space(6.0);
                    Self::hint_row(
                        ui,
                        &p,
                        lang,
                        &[
                            (&["↑", "↓"], "выбор"),
                            (&["Enter"], "открыть"),
                            (&["1–9"], "открыть"),
                        ],
                    );
                    ui.add_space(2.0);
                    Self::hint_row(
                        ui,
                        &p,
                        lang,
                        &[
                            (&["Alt+1–9"], "приватно"),
                            (&["Ctrl+C"], "копировать"),
                            (&["F1"], "закрепить"),
                            (&["Esc"], "отмена"),
                        ],
                    );
                }
            });

        self.pending_scroll = false;
        if remember_changed && self.shots.is_none() {
            // Галочка меняет высоту (предпросмотр правила): окно следует за ней.
            let search_visible = self.search_visible();
            self.apply_height(&ctx, search_visible);
        }
        if search_dirty && self.shots.is_none() {
            let search_visible = self.search_visible();
            self.apply_height(&ctx, search_visible);
        }
        match action {
            Some(UiAction::Confirm(idx)) => self.confirm(&ctx, idx),
            Some(UiAction::Retry) => self.confirm(&ctx, self.selected),
            Some(UiAction::ToggleExpand(key)) => {
                // Развёрнутость — только сессия показа (решение владельца 10.12.2026):
                // в конфиг не пишется, следующий показ снова свёрнут.
                if key.contains('|') {
                    if !self.expanded_profiles.remove(&key) {
                        self.expanded_profiles.insert(key);
                    }
                } else if !self.expanded_browsers.remove(&key) {
                    self.expanded_browsers.insert(key);
                }
                self.rebuild_choices();
                let search_visible = self.search_visible();
                self.apply_height(&ctx, search_visible);
            }
            Some(UiAction::ChooseOther) => {
                self.error = None;
                let search_visible = self.search_visible();
                self.apply_height(&ctx, search_visible);
            }
            None => {}
        }
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        anvil_ui::chrome::clear_color(visuals, crate::accent::MAGENTA)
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
    run_picker_with_preselect(url, browsers, config, selected, None)
}

/// То же с предвыбором точного выбора правила («Показать выбор»): профиль/
/// контейнер разворачивается на показ, недоступный выбор откатывается к
/// строке браузера (`selected` — индекс браузера в `browsers`).
pub fn run_picker_with_preselect(
    url: String,
    browsers: Vec<Browser>,
    config: crate::config::Settings,
    selected: usize,
    preselect: Option<crate::profiles::Choice>,
) -> ExitCode {
    crate::ipc::start_server_once();
    let remember_row = remember_visible(&url, browsers.len());
    let custom_norms: std::collections::HashSet<String> = config
        .custom
        .iter()
        .map(|c| crate::browsers::normalize_exe(&c.command))
        .collect();
    let discovered: std::collections::HashMap<String, crate::profiles::Discovered> = browsers
        .iter()
        .map(|b| {
            let norm = crate::browsers::normalize_exe(&b.exe);
            // Свои записи профилей не имеют (P5), даже с известным именем exe.
            let disc = if custom_norms.contains(&norm) {
                crate::profiles::Discovered::default()
            } else {
                crate::profiles::discover(b)
            };
            (norm, disc)
        })
        .collect();
    let (expanded_browsers, expanded_profiles) =
        preselect_expansions(&browsers, preselect.as_ref());
    let initial_choices = crate::profiles::build_choices(
        &browsers,
        &discovered,
        &config,
        &expanded_browsers,
        &expanded_profiles,
    );
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Switcheroo")
            .with_inner_size([
                WIDTH,
                choices_height(&initial_choices, remember_row, false, false),
            ])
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
                cc, url, browsers, config, selected, discovered, preselect,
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
    fn footer_zones_and_preview_heights() {
        let browsers_only = |n: usize| {
            (0..n)
                .map(|i| crate::profiles::Choice {
                    browser: i,
                    kind: crate::profiles::ChoiceKind::Browser,
                    profile: None,
                    container: None,
                    explicit: false,
                })
                .collect::<Vec<_>>()
        };
        // Зоны: шапка 75 + список + запоминание 29 (+предпросмотр 18) + подсказки 46
        // (две строки чипов по 19 + зазоры) + нижнее поле 14. Язык высоты не меняет.
        assert_eq!(HINT_ZONE_H, 46.0);
        assert_eq!(REMEMBER_ZONE_H, 29.0);
        assert_eq!(PREVIEW_ZONE_H, 18.0);
        // 3 браузера, список 170: без запоминания 75+170+46+14 = 305.
        assert_eq!(
            choices_height(&browsers_only(3), false, false, false),
            305.0
        );
        assert_eq!(choices_height(&browsers_only(3), true, false, false), 334.0);
        assert_eq!(choices_height(&browsers_only(3), true, true, false), 352.0);
        assert_eq!(choices_height(&[], true, false, false), 224.0);
        // Строка поиска: +36 всегда (поле 30 + зазор 6) к той же базе.
        assert_eq!(SEARCH_ROW_H, 36.0);
        assert_eq!(choices_height(&browsers_only(3), true, false, true), 370.0);
        assert_eq!(choices_height(&browsers_only(3), true, true, true), 388.0);
        assert_eq!(choices_height(&browsers_only(3), false, false, true), 341.0);
        // Пустой отфильтрованный список: шапка + поиск + empty-state + зоны футера.
        assert_eq!(choices_height(&[], true, false, true), 335.0);
        assert_eq!(choices_height(&[], true, true, true), 353.0);
        assert_eq!(choices_height(&[], false, false, true), 306.0);
        // Ошибка запуска поверх поиска: блок ошибки добавляется к той же базе.
        assert_eq!(
            choices_height(&browsers_only(3), true, false, true)
                + error_block_height("Example Browser", "The system cannot find x"),
            370.0 + 132.0
        );
    }

    #[test]
    fn preview_line_template_formats_host_and_browser() {
        assert_eq!(
            PickerApp::preview_line(Lang::Ru, "example.com", "Example Browser"),
            "Создастся правило: example.com → Example Browser"
        );
        assert_eq!(
            PickerApp::preview_line(Lang::En, "example.com", "Example Browser"),
            "Rule will be created: example.com → Example Browser"
        );
    }

    #[test]
    fn expanded_choices_height_is_exact() {
        // Развёрнутый вид: браузер + 2 профиля под ним + ещё 2 браузера.
        let choice = |browser, kind| crate::profiles::Choice {
            browser,
            kind,
            profile: None,
            container: None,
            explicit: false,
        };
        use crate::profiles::ChoiceKind;
        let expanded = vec![
            choice(0, ChoiceKind::Browser),
            choice(0, ChoiceKind::Profile),
            choice(0, ChoiceKind::Profile),
            choice(1, ChoiceKind::Browser),
            choice(2, ChoiceKind::Browser),
        ];
        // Список: 54+40+40+54+54 + 4×4 зазора = 258; окно 75+258+46+14 (+29)(+18)(+36 поиск).
        assert_eq!(choices_height(&expanded, false, false, false), 393.0);
        assert_eq!(choices_height(&expanded, true, false, false), 422.0);
        assert_eq!(choices_height(&expanded, true, true, false), 440.0);
        assert_eq!(choices_height(&expanded, false, false, true), 429.0);
        assert_eq!(choices_height(&expanded, true, false, true), 458.0);
    }

    #[test]
    fn digit_keys_map_to_visible_choices_capped_at_nine() {
        assert_eq!(key_digit(Key::Num1), Some(1));
        assert_eq!(key_digit(Key::Num5), Some(5));
        assert_eq!(key_digit(Key::Num9), Some(9));
        assert_eq!(key_digit(Key::Enter), None);
        // Плоский список из 12 выборов (браузеры+профили): цифра 9 — девятый.
        let flat: Vec<crate::profiles::Choice> = (0..12)
            .map(|i| crate::profiles::Choice {
                browser: i % 3,
                kind: if i % 3 == 0 {
                    crate::profiles::ChoiceKind::Browser
                } else {
                    crate::profiles::ChoiceKind::Profile
                },
                profile: None,
                container: None,
                explicit: false,
            })
            .collect();
        assert_eq!(digit_choice_index(1, flat.len()), Some(0));
        assert_eq!(digit_choice_index(9, flat.len()), Some(8));
        assert_eq!(
            flat[digit_choice_index(9, flat.len()).unwrap()].browser,
            8 % 3
        );
        // За пределами видимых и вне 1..=9 — ничего.
        assert_eq!(digit_choice_index(4, 3), None);
        assert_eq!(digit_choice_index(0, 12), None);
        assert_eq!(digit_choice_index(10, 12), None);
    }

    #[test]
    fn search_filter_matches_name_exe_profile_and_container() {
        let browsers = demo_browsers();
        let discovered = demo_discovered();
        let mut expanded_browsers = std::collections::HashSet::new();
        expanded_browsers.insert(crate::browsers::normalize_exe(&browsers[0].exe));
        expanded_browsers.insert(crate::browsers::normalize_exe(&browsers[1].exe));
        // Контейнеры в выборах — только при сессионно развёрнутом профиле (D4):
        // основной профиль Firefox развёрнут, чтобы поиск нашёл его контейнер.
        let mut expanded_profiles = std::collections::HashSet::new();
        expanded_profiles.insert(format!(
            "{}|{}",
            crate::browsers::normalize_exe(&browsers[1].exe),
            normalize_path_for_demo(r"c:\fake\firefox\main.default-release")
        ));
        let choices = crate::profiles::build_choices(
            &browsers,
            &discovered,
            &demo_picker_config(),
            &expanded_browsers,
            &expanded_profiles,
        );
        let kinds = |q: &str| {
            filtered_indices(&choices, &browsers, &discovered, q)
                .into_iter()
                .map(|i| choices[i].kind)
                .collect::<Vec<_>>()
        };
        // Имя браузера и путь exe, без учёта регистра: совпадают строка
        // браузера и все его подстроки (в стоге каждого выбора — его браузер).
        let exa = filtered_indices(&choices, &browsers, &discovered, "EXA");
        assert!(!exa.is_empty());
        assert!(exa.iter().all(|&i| choices[i].browser == 0));
        assert_eq!(
            kinds("sample.exe"),
            vec![crate::profiles::ChoiceKind::Browser]
        );
        // Имя профиля и его папка (Chromium id = папка).
        assert!(kinds("work").contains(&crate::profiles::ChoiceKind::Profile));
        assert!(kinds("profile 2").contains(&crate::profiles::ChoiceKind::Profile));
        // Имя контейнера Firefox.
        assert!(kinds("Finance").contains(&crate::profiles::ChoiceKind::Container));
        // Пустой запрос — все выборы; мусор — никого.
        assert_eq!(kinds("").len(), choices.len());
        assert!(kinds("zzz-no-such").is_empty());
    }

    #[test]
    fn filtered_selection_moves_and_clamps() {
        let filtered = [2usize, 5, 7];
        assert_eq!(move_filtered_selection(2, &filtered, true), 5);
        assert_eq!(move_filtered_selection(7, &filtered, true), 7);
        assert_eq!(move_filtered_selection(7, &filtered, false), 5);
        assert_eq!(move_filtered_selection(2, &filtered, false), 2);
        // Текущий выбор вне фильтра — первый отфильтрованный.
        assert_eq!(move_filtered_selection(0, &filtered, true), 2);
        assert_eq!(move_filtered_selection(4, &[], true), 4);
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
