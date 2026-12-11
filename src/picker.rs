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

/// Плотность строк окна выбора: высоты строк, слот значка и размеры имён.
/// Compact — прежняя геометрия; Large — браузер 80 / подстрока 56 / слот 44,
/// имя браузера 18px, подстрок 16px; правые зоны и ширина окна те же.
#[derive(Debug, Clone, Copy, PartialEq)]
struct RowDensity {
    browser_h: f32,
    subrow_h: f32,
    icon_slot: f32,
    icon_box: f32,
    browser_name_size: f32,
    profile_name_size: f32,
}

const DENSITY_COMPACT: RowDensity = RowDensity {
    browser_h: 44.0,
    subrow_h: 36.0,
    icon_slot: 28.0,
    icon_box: 24.0,
    browser_name_size: 14.0,
    profile_name_size: 14.0,
};
const DENSITY_LARGE: RowDensity = RowDensity {
    browser_h: 80.0,
    subrow_h: 56.0,
    icon_slot: 44.0,
    icon_box: 38.0,
    browser_name_size: 18.0,
    profile_name_size: 16.0,
};

fn density_of(density: crate::config::PickerDensity) -> RowDensity {
    match density {
        crate::config::PickerDensity::Compact => DENSITY_COMPACT,
        crate::config::PickerDensity::Large => DENSITY_LARGE,
    }
}

/// Ширина окна выбора по плотности: компактно прежние 440, крупно 560 —
/// иначе слот 44 и зоны 290 оставляют именам ~58px («Exa…»); на 560 колонка
/// имени на large — 532 − 290 − 64 = 178px, длинные демо-имена влезают целиком.
/// Окно настроек ширины не меняет (440 всегда, сцена снимков настроек — `WIDTH`).
fn picker_width(density: crate::config::PickerDensity) -> f32 {
    match density {
        crate::config::PickerDensity::Compact => WIDTH,
        crate::config::PickerDensity::Large => WIDTH_LARGE,
    }
}

const WIDTH_LARGE: f32 = 560.0;
/// Полоса скроллбара списка: правый край подстрок не доходит до неё — моноширинная
/// идентичность режется ellipsis по доступной ширине, а не уезжает под скроллбар.
const SCROLLBAR_RESERVE: f32 = 14.0;
/// Фиксированные зоны правого кластера строки (единые для браузера и подстрок,
/// чтобы цифра и моноширинная колонка стояли на одних x во всех строках):
/// шеврон 30 + зазор 2 + счётчик 18 + зазор 6 + бейдж 104 + зазор 8 +
/// подпись клавиши с цифрой 56 + зазор 8. Резерв скроллбара — снаружи зон.
const CHEV_ZONE_W: f32 = 30.0;
const COUNT_ZONE_W: f32 = 18.0;
const BADGE_ZONE_W: f32 = 104.0;
const KEY_LABEL_ZONE_W: f32 = 56.0;
/// Зона кнопки приватного запуска — только на строках браузеров, между бейджем
/// и подписью клавиши (подстроки зон не получают: их моно-колонка прежняя).
const PRIVATE_ZONE_W: f32 = 28.0;
const RIGHT_ZONES_W: f32 = SCROLLBAR_RESERVE
    + CHEV_ZONE_W
    + 2.0
    + COUNT_ZONE_W
    + 6.0
    + BADGE_ZONE_W
    + 8.0
    + KEY_LABEL_ZONE_W
    + 16.0;
/// Правые зоны строки браузера: прежние + кнопка приватного 28 + новый зазор 8
/// (зазор между бейджем и подписью клавиши разделяет зоны: 8 + 28 + 8 вместо 8).
const BROWSER_RIGHT_ZONES_W: f32 = RIGHT_ZONES_W + PRIVATE_ZONE_W + 8.0;
/// Потолок ширины моноширинной колонки подстроки (дальше — ellipsis в колонке).
const MONO_MAX_W: f32 = 150.0;
const MAX_WINDOW_H: f32 = 600.0;

/// Строки окна: ключ — русская строка, значение — английская.
const STRINGS: &[(&str, &str)] = &[
    ("Выберите браузер", "Choose a browser"),
    ("Браузеры не найдены", "No browsers found"),
    (
        "Установите браузер и запустите Switcheroo снова.",
        "Install a browser and run Switcheroo again.",
    ),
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
    ("клавиша", "key"),
    ("Основной", "Default profile"),
    ("Поиск", "Search"),
    ("Ничего не найдено", "Nothing found"),
    ("Попробуйте другой запрос.", "Try a different search."),
    ("Очистить", "Clear"),
    ("Приватный режим", "Private mode"),
];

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

/// Высоты зон окна выбора (css px), направление A: сумма зон + список = высота
/// окна ровно, без пустого зазора. Шапка без поиска (поле 14 + титул + зазор 4 +
/// подпись + зазор 12) и с поиском (поле вместо подписи) замерены по снимкам и
/// подправлены после первого прохода (см. отчёт picker-redesign-impl).
const HEADER_H: f32 = 75.0;
const HEADER_H_SEARCH: f32 = 88.0;
/// Высоты строк — по плотности (`RowDensity`): 44/36 компактно, 80/56 крупно.
/// Зазор внутри группы (браузер→профиль, профиль→профиль, контейнер…).
const LIST_GAP_INNER: f32 = 2.0;
/// Зазор между группами браузеров.
const LIST_GAP_GROUP: f32 = 8.0;
/// Дополнительный сдвиг колонки подстрок раскрытого профиля вправо от колонки
/// браузера (решение владельца 11.12.2026 сверх плана): значок+имя профиля на
/// 8 px правее браузерных, правый кластер (цифра/счётчик/шеврон) не двигается.
const PROFILE_SHIFT: f32 = 8.0;
/// Зона запоминания: зазор 12 + разделитель 1 + зазор 8 + строка галочки
/// (рендер ~28 в шрифтах кита — по снимкам).
const REMEMBER_ZONE_H: f32 = 54.0;
/// Строка предпросмотра правила: зазор 4 + строка 16.
const PREVIEW_ZONE_H: f32 = 24.0;
/// Строка подсказки — чипы `kbd` кита ровно 19 px.
const HINT_ROW_H: f32 = 19.0;
/// Зона подсказок: зазор 8 + строка + зазор 4 + строка (рендер строк ~23
/// в шрифтах кита — по снимкам).
const HINT_ZONE_H: f32 = 59.0;
/// Нижнее поле кадра под подсказками (то же, что поля окна 14).
const BOTTOM_MARGIN_H: f32 = 14.0;
/// Пустое состояние набора (иконка + заголовок + заметка с полями).
const EMPTY_STATE_H: f32 = 135.0;

/// Высота зоны списка по первым 8 видимым выборам: строки по плотности
/// (44/36 компактно, 80/56 крупно), зазоры между строками (8 перед браузером,
/// 2 перед подстрокой), без хвостового зазора.
fn list_zone_height(kinds: &[crate::profiles::ChoiceKind], density: RowDensity) -> f32 {
    use crate::profiles::ChoiceKind;
    let mut h = 0.0;
    for (i, kind) in kinds.iter().take(8).enumerate() {
        if i > 0 {
            h += if *kind == ChoiceKind::Browser {
                LIST_GAP_GROUP
            } else {
                LIST_GAP_INNER
            };
        }
        h += match kind {
            ChoiceKind::Browser => density.browser_h,
            _ => density.subrow_h,
        };
    }
    h
}

/// Цифра видимого порядка строки (только первые 9, плоский отфильтрованный список).
fn visible_digit(position: usize) -> Option<usize> {
    (1..=9).contains(&(position + 1)).then_some(position + 1)
}

/// Высота окна по видимым выборам: браузер 44, подстрока 36, зазоры групп 2/8
/// (`list_zone_height`); список выше 8 строк уходит в прокрутку (окно — по 8).
/// Видимая строка запоминания добавляет `REMEMBER_ZONE_H` всегда; отмеченная —
/// ещё `PREVIEW_ZONE_H`; подсказки — две строки чипов (`HINT_ZONE_H`), язык на
/// высоту не влияет. Поиск занимает слот подписи: шапка `HEADER_H_SEARCH`
/// вместо `HEADER_H`. Пустой показ без поиска — шапка + empty-state + поле.
fn choices_height(
    choices: &[crate::profiles::Choice],
    remember_row: bool,
    preview: bool,
    search_visible: bool,
    density: RowDensity,
) -> f32 {
    let header = if search_visible {
        HEADER_H_SEARCH
    } else {
        HEADER_H
    };
    let remember_extra = if remember_row { REMEMBER_ZONE_H } else { 0.0 };
    let preview_extra = if preview { PREVIEW_ZONE_H } else { 0.0 };
    if choices.is_empty() && !search_visible {
        return HEADER_H + EMPTY_STATE_H + BOTTOM_MARGIN_H;
    }
    let list = if choices.is_empty() {
        EMPTY_STATE_H
    } else {
        let kinds: Vec<crate::profiles::ChoiceKind> =
            choices.iter().take(8).map(|c| c.kind).collect();
        list_zone_height(&kinds, density)
    };
    (header + list + remember_extra + preview_extra + HINT_ZONE_H + BOTTOM_MARGIN_H)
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
        &demo_expanded_profiles(),
    )
}

/// Свёрнутые демо-выборы для сцены `collapsed` (размер окна и снимок без подстрок).
pub(crate) fn demo_choices_collapsed() -> Vec<crate::profiles::Choice> {
    crate::profiles::build_choices(
        &demo_browsers(),
        &demo_discovered(),
        &demo_picker_config(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    )
}

pub(crate) fn demo_expanded_browsers() -> std::collections::HashSet<String> {
    // Оба многопрофильных демо-браузера развёрнуты: смешанные аватары под первым,
    // длинные моно-пути Firefox и прокручиваемый случай — на снимках сцен.
    [
        crate::browsers::normalize_exe(&demo_browsers()[0].exe),
        crate::browsers::normalize_exe(&demo_browsers()[1].exe),
    ]
    .into_iter()
    .collect()
}

pub(crate) fn demo_expanded_profiles() -> std::collections::HashSet<String> {
    [format!(
        "{}|{}",
        crate::browsers::normalize_exe(&demo_browsers()[1].exe),
        normalize_path_for_demo(r"c:\fake\firefox\main.default-release")
    )]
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
        Browser {
            name: "Trial Browser".to_string(),
            exe: r"C:\Program Files\Trial\trial.exe".to_string(),
            arg_template: vec!["%1".to_string()],
            is_default: false,
            exists: true,
        },
        Browser {
            name: "North Browser".to_string(),
            exe: r"C:\Program Files\North\north.exe".to_string(),
            arg_template: vec!["%1".to_string()],
            is_default: false,
            exists: true,
        },
        Browser {
            name: "Zebra Browser".to_string(),
            exe: r"C:\Program Files\Zebra\zebra.exe".to_string(),
            arg_template: vec!["%1".to_string()],
            is_default: false,
            exists: false,
        },
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scene {
    List,
    Collapsed,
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
            "collapsed" => Scene::Collapsed,
            _ => Scene::List,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Scene::List => "list",
            Scene::Collapsed => "collapsed",
            Scene::Empty => "empty",
            Scene::Error => "error",
            Scene::Settings => "settings",
            Scene::Search => "search",
        }
    }
}

/// Тема снимка: светлая, тёмная или высокий контраст (`--theme hc` —
/// палитра из системных цветов машины, как в живом окне с темой HC).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShotTheme {
    Light,
    Dark,
    Hc,
}

impl ShotTheme {
    fn name(self) -> &'static str {
        match self {
            ShotTheme::Light => "light",
            ShotTheme::Dark => "dark",
            ShotTheme::Hc => "hc",
        }
    }

    /// Тема снимка как `ThemeCfg` программы (HC — системные цвета).
    pub(crate) fn theme_cfg(self) -> crate::config::ThemeCfg {
        match self {
            ShotTheme::Light => crate::config::ThemeCfg::Light,
            ShotTheme::Dark => crate::config::ThemeCfg::Dark,
            ShotTheme::Hc => crate::config::ThemeCfg::HighContrastSystem,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ShotItem {
    pub(crate) scene: Scene,
    pub(crate) lang: Lang,
    pub(crate) theme: ShotTheme,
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
    /// `--favicon`: снимок picker с выдуманной иконкой сайта у домена (только сцены).
    pub(crate) favicon: bool,
    /// `--density large|compact`: плотность строк снимков picker (по умолчанию компактно).
    pub(crate) density: crate::config::PickerDensity,
    /// `--scale 1.0|1.25|1.5`: масштаб текста снимков (зум egui); размер
    /// окна снимков умножен на него в `from_args` (окно создаётся при
    /// факторе 1.0, см. `accent::builder_size`), поэтому в точках макет
    /// тот же, что при 100%, а PNG крупнее пропорционально масштабу.
    /// С плотностью компонуется: база — ширина/высоты плотности, поверх ×масштаб.
    pub(crate) scale: f32,
}

impl Shots {
    pub(crate) fn scene(&self) -> Scene {
        self.queue.front().map_or(Scene::List, |item| item.scene)
    }
}

impl Shots {
    /// `--screenshot <png|папка> [--theme light|dark|hc] [--lang ru|en]
    /// [--scene list|collapsed|empty|error|settings|search] [--tab browsers|rules|program]
    /// [--dialog editor|rule|about] [--remember] [--favicon] [--scale 1.0|1.25|1.5]
    /// [--density large|compact]`.
    /// Для файла тема и язык по умолчанию одни (dark, ru); для папки — все
    /// четыре сочетания светлой/тёмной темы с обоими языками (явный `--theme`
    /// — только он, с `--theme hc` имена файлов получают суффикс `-hc-`).
    /// `--scale` задаёт масштаб текста всех снимков запуска (1.0 по
    /// умолчанию; проценты 100/125/150 понимаются так же). `--tab` задаёт
    /// начальную вкладку сцены настроек, `--dialog` открывает поверх неё
    /// редактор браузера, правила или About (пустой).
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
        let themes: Vec<ShotTheme> = match value("--theme").as_deref() {
            Some("light") => vec![ShotTheme::Light],
            Some("dark") => vec![ShotTheme::Dark],
            Some("hc") => vec![ShotTheme::Hc],
            _ if single_file => vec![ShotTheme::Dark],
            _ => vec![ShotTheme::Light, ShotTheme::Dark],
        };
        let langs: Vec<Lang> = match value("--lang").as_deref() {
            Some("en") => vec![Lang::En],
            Some("ru") => vec![Lang::Ru],
            _ if single_file => vec![Lang::Ru],
            _ => vec![Lang::Ru, Lang::En],
        };
        // Масштаб снимков: 1.0/1.25/1.5 (или проценты 100/125/150); прочее — 1.0,
        // как прочие значения вне разбора не ломают старые запуски.
        let scale = parse_shot_scale(value("--scale").as_deref());
        let mut queue = VecDeque::new();
        for &theme in &themes {
            for &lang in &langs {
                let path = if single_file {
                    out.clone()
                } else {
                    let lang_name = if lang == Lang::Ru { "ru" } else { "en" };
                    out.join(format!("{}-{}-{lang_name}.png", scene.name(), theme.name()))
                };
                queue.push_back(ShotItem {
                    scene,
                    lang,
                    theme,
                    path,
                    tab,
                    dialog,
                });
            }
        }
        // Высота снимков — по формуле зон (язык на высоту не влияет: подсказки
        // двумя фиксированными строками); --remember добавляет предпросмотр.
        // Базовый размер — в точках при 100%; ниже умножается на масштаб:
        // снимковое окно создаётся при факторе 1.0 (см. `accent::builder_size`).
        let remember_shot = args.iter().skip(1).any(|a| a == "--remember");
        let favicon_shot = args.iter().skip(1).any(|a| a == "--favicon");
        let density_cfg = match value("--density").as_deref() {
            Some("large") => crate::config::PickerDensity::Large,
            _ => crate::config::PickerDensity::Compact,
        };
        let density = density_of(density_cfg);
        // Ширина снимков picker — по плотности; сцена настроек остаётся 440.
        // База (ширина плотности × высоты плотности) ниже умножается на `--scale`.
        let width = picker_width(density_cfg);
        let shots_list_h = choices_height(&demo_choices(), true, remember_shot, false, density);
        let base_size = match scene {
            Scene::Empty => [width, choices_height(&[], false, false, false, density)],
            // Демо-ссылка снимков — example.com: строка запоминания видима, Example развёрнут.
            Scene::List => [width, shots_list_h],
            Scene::Collapsed => [
                width,
                choices_height(
                    &demo_choices_collapsed(),
                    true,
                    remember_shot,
                    false,
                    density,
                ),
            ],
            Scene::Error => [width, shots_list_h + 132.0],
            Scene::Settings => [WIDTH, 420.0],
            // Поиск «exa» по демо-выборам: один отфильтрованный браузер + строка поиска.
            Scene::Search => {
                let demo = demo_choices();
                let filtered: Vec<crate::profiles::Choice> =
                    filtered_indices(&demo, &demo_browsers(), &demo_discovered(), "exa")
                        .into_iter()
                        .map(|i| demo[i].clone())
                        .collect();
                let search_h = choices_height(&filtered, true, remember_shot, true, density);
                [width, search_h]
            }
        };
        let size = crate::accent::builder_size(base_size, scale);
        Some(Shots {
            size,
            persist_path: std::env::temp_dir().join("switcheroo-screenshots.ron"),
            queue,
            frame: 0,
            asked: false,
            failed: Default::default(),
            remember: remember_shot,
            favicon: favicon_shot,
            density: density_cfg,
            scale,
        })
    }
}

/// `--scale` снимков: фактор зума из значения флага. Понимаются факторы
/// 1.0/1.25/1.5 и те же числа процентами (100/125/150); отсутствие флага,
/// мусор и прочие значения — 1.0 (снимки как прежде).
fn parse_shot_scale(value: Option<&str>) -> f32 {
    let Some(raw) = value else {
        return 1.0;
    };
    let Ok(mut factor) = raw.trim().parse::<f32>() else {
        return 1.0;
    };
    if factor > 10.0 {
        factor /= 100.0;
    }
    for offered in [1.0_f32, 1.25, 1.5] {
        if (factor - offered).abs() < 0.001 {
            return offered;
        }
    }
    1.0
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
    /// MRU по хосту: состояние для отметки успешного запуска и порядка;
    /// снимки держат пустое (детерминированы, файл не читается и не пишется).
    mru: crate::mru::MruState,
    /// Порядок/предвыбор MRU активны на текущий адрес (нет предвыбора правила).
    mru_active: bool,
}

/// Одна строка списка выбора: браузер и его извлечённый значок (если есть).
struct PickerRow<'a> {
    browser: &'a Browser,
    icon: Option<&'a egui::TextureHandle>,
}

enum UiAction {
    Confirm(usize),
    /// Кнопка приватного запуска на строке браузера: тот же путь, что Alt+цифра.
    ConfirmPrivate(usize),
    Retry,
    ChooseOther,
    ToggleExpand(String),
}

impl PickerApp {
    #[allow(clippy::too_many_arguments)]
    fn new(
        cc: &eframe::CreationContext<'_>,
        url: String,
        browsers: Vec<Browser>,
        config: crate::config::Settings,
        selected: usize,
        discovered: std::collections::HashMap<String, crate::profiles::Discovered>,
        preselect: Option<crate::profiles::Choice>,
        mru: crate::mru::MruState,
    ) -> PickerApp {
        let lang = config.language.to_kit();
        crate::accent::install_with_appearance(&cc.egui_ctx, config.theme, config.font_scale_pct());
        anvil_ui::lang::set_language(&cc.egui_ctx, lang);
        let remember_visible_flag = remember_visible(&url, browsers.len());
        // MRU по хосту ссылки: предвыбор правила («Показать выбор») сильнее и
        // порядок не трогает; без него недавний выбор разворачивает свою
        // группу, уходит первым и выбирается сам (см. mru.rs).
        let mru_entry = if preselect.is_none() {
            mru.entry_for_host(&crate::rules::host_of(&url)).cloned()
        } else {
            None
        };
        let mru_active = mru_entry.is_some();
        let (mut expanded_browsers, mut expanded_profiles) =
            preselect_expansions(&browsers, preselect.as_ref());
        if let Some(synth) = mru_entry
            .as_ref()
            .and_then(|entry| crate::mru::synthetic_choice(entry, &browsers))
        {
            let (extra_browsers, extra_profiles) = preselect_expansions(&browsers, Some(&synth));
            expanded_browsers.extend(extra_browsers);
            expanded_profiles.extend(extra_profiles);
        }
        let built = crate::profiles::build_choices(
            &browsers,
            &discovered,
            &config,
            &expanded_browsers,
            &expanded_profiles,
        );
        let (choices, mru_selected) = match &mru_entry {
            Some(entry) => crate::mru::reorder_for_mru(&built, &browsers, entry),
            None => (built, None),
        };
        // Предвыбор правила — точный выбор; недоступен — строка его браузера.
        // Без правила — выбор MRU; нет и его — строка `selected` вызывающего.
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
            .or(mru_selected)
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
            mru,
            mru_active,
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
        // Перестройка по развёрнутости не должна терять порядок MRU:
        // группа недавнего браузера снова первая (выбор не трогаем —
        // прежняя числовая позиция клампится ниже, как у остальных).
        if self.mru_active
            && let Some(entry) = self
                .mru
                .entry_for_host(&crate::rules::host_of(&self.url))
                .cloned()
        {
            let (reordered, _) = crate::mru::reorder_for_mru(&self.choices, &self.browsers, &entry);
            self.choices = reordered;
        }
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
            density_of(self.config.picker_density),
        );
        if let Some((name, message)) = &self.error {
            h = (h + error_block_height(name, message)).min(720.0);
        }
        h
    }

    fn apply_height(&self, ctx: &egui::Context, search_visible: bool) {
        // Размеры — в базовых точках (без умножения на зум): зум уже активен,
        // бэкенд умножит команду на текущие `pixels_per_point` (зум × native),
        // физический размер вырастет пропорционально зуму, а точек в окне
        // останется ровно столько, сколько в базе. Умножение здесь дало бы
        // квадрат масштаба (см. `accent::builder_size`). Ширина — по плотности
        // создания (440 компактно / 560 крупно); плотность в открытом picker
        // не меняется, но каждый apply_height (поиск, ошибка, раскрытие)
        // шлёт обе стороны заново.
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
            picker_width(self.config.picker_density),
            self.window_height(search_visible),
        )));
    }

    /// Окно для снимков: выдуманные браузеры, тема и язык — из очереди.
    /// Масштаб — `--scale` запуска (размер снимкового окна в `from_args`
    /// уже умножен на него, окно создаётся при факторе 1.0); реальные
    /// поверхности снимков не касаются (голый `install`, не appearance).
    fn shots(cc: &eframe::CreationContext<'_>, shots: Shots) -> PickerApp {
        crate::accent::install(&cc.egui_ctx, ThemeChoice::Dark);
        cc.egui_ctx.set_zoom_factor(shots.scale);
        anvil_ui::motion::set_reduced(&cc.egui_ctx, true);
        let demo_url = "https://example.com/some/long/path?query=1";
        let demo_list = demo_browsers();
        let remember_visible_flag = remember_visible(demo_url, demo_list.len());
        let discovered = demo_discovered();
        let mut config = demo_picker_config();
        config.picker_density = shots.density;
        let choices = crate::profiles::build_choices(
            &demo_list,
            &discovered,
            &config,
            &demo_expanded_browsers(),
            &demo_expanded_profiles(),
        );
        // Снимки детерминированы: живой снимок процессов там не нужен.
        let running = vec![false; demo_list.len()];
        // Демо-аватар у первого профиля Example: смешанный слот (фото/инициалы) на снимках.
        let mut avatars = crate::profile_icons::AvatarCache::default();
        avatars.seed_synthetic(
            &cc.egui_ctx,
            &demo_list[0].exe,
            "Default",
            [64, 140, 220, 255],
        );
        if shots.favicon {
            // `--favicon`: выдуманная иконка сайта в кэш (без сети на снимках).
            let mut rgba = vec![0u8; 32 * 32 * 4];
            for i in 0..32 * 32 {
                let (x, y) = (i % 32, i / 32);
                let c = if (10..22).contains(&x) && (10..22).contains(&y) {
                    [255, 255, 255, 255]
                } else {
                    [209, 26, 142, 255]
                };
                rgba[i * 4..i * 4 + 4].copy_from_slice(&c);
            }
            crate::favicon::seed_shot_texture(&cc.egui_ctx, demo_url, rgba);
        }
        PickerApp {
            config,
            remember: shots.remember,
            remember_visible_flag,
            expanded_browsers: demo_expanded_browsers(),
            expanded_profiles: demo_expanded_profiles(),
            icons: crate::exe_icons::IconCache::default(),
            avatars,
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
            mru: crate::mru::MruState::default(),
            mru_active: false,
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
                // MRU: успешный запуск — недавний выбор хоста, по любому пути
                // сюда (клик/Enter/цифра/Alt+цифра/повтор; приватный запуск
                // отмечает тот же базовый выбор). Снимки сюда не доходят,
                // но флаг страхует: демо-окно реальный файл не трогает.
                if self.shots.is_none() {
                    self.mru.mark(&self.url, &norm, &choice);
                    if let Err(err) = self.mru.save() {
                        eprintln!("switcheroo: could not save recent choice: {err}");
                    }
                }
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
                Scene::Collapsed => {
                    self.browsers = demo_browsers();
                    self.error = None;
                    self.expanded_browsers.clear();
                    self.expanded_profiles.clear();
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
            self.config.picker_density = shots.density;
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
            // Тема снимка тем же путём, что живое окно: HC — палитра из
            // системных цветов (`apply_theme`), остальные — выбор темы кита
            // с явным снятием override (очередь может смешивать темы).
            crate::accent::apply_theme(ctx, item.theme.theme_cfg());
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

    /// Бейдж строки: только исключения («По умолчанию», «Путь не найден»);
    /// доступный браузер — норма и бейджа не получает.
    fn status(browser: &Browser, lang: Lang) -> Option<(&'static str, Tone)> {
        if browser.is_default {
            // Метка по умолчанию сохраняется и для отсутствующего файла;
            // тревогу тогда несёт тон предупреждения.
            let tone = if browser.exists {
                Tone::Accent
            } else {
                Tone::Warning
            };
            Some((text(lang, "По умолчанию"), tone))
        } else if !browser.exists {
            Some((text(lang, "Путь не найден"), Tone::Warning))
        } else {
            None
        }
    }

    /// Разбить ссылку на хост (полужирный) и остаток пути (моноширинный тихий).
    fn split_host_path(url: &str) -> (String, String) {
        let host = crate::rules::host_of(url);
        if host.is_empty() {
            return (url.to_string(), String::new());
        }
        let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
        if rest.len() >= host.len() && rest[..host.len()].eq_ignore_ascii_case(&host) {
            let path = rest[host.len()..].to_string();
            // Одинокий слэш в конце домена не показываем: висячий разделитель.
            let path = if path == "/" { String::new() } else { path };
            (host, path)
        } else {
            (host, String::new())
        }
    }

    /// Титул шапки: слот favicon 16px (всегда зарезервирован — хост не прыгает,
    /// когда иконка приходит позже или не приходит), хост полужирным 16, путь
    /// следом моноширинным faint 12,5 (на ступень тише weak); обрезка по ширине
    /// (хост целиком важнее хвоста пути).
    fn header_title(ui: &mut egui::Ui, p: &Palette, url: &str) {
        let (host, path) = Self::split_host_path(url);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let avail = ui.available_width() - 22.0;
            // Слот favicon: текстура, если уже загружена (фон — модуль favicon).
            let (slot, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
            if let Some(tex) = crate::favicon::favicon_texture(ui.ctx(), url) {
                ui.painter().image(
                    tex.id(),
                    slot,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            }
            ui.add_space(6.0);
            let host_font = anvil_ui::semibold(16.0);
            let host_fit = crate::settings::fit_to_width(ui, &host, host_font.clone(), avail);
            let host_w = ui
                .painter()
                .layout_no_wrap(host_fit.clone(), host_font.clone(), p.text)
                .size()
                .x;
            ui.label(RichText::new(host_fit).font(host_font).color(p.text));
            if !path.is_empty() {
                let path_max = (avail - host_w - 6.0).max(0.0);
                if path_max >= 20.0 {
                    ui.add_space(6.0);
                    let fitted = crate::settings::fit_to_width(
                        ui,
                        &path,
                        egui::FontId::monospace(12.5),
                        path_max,
                    );
                    ui.label(
                        RichText::new(fitted)
                            .font(egui::FontId::monospace(12.5))
                            .color(p.faint),
                    );
                }
            }
        });
    }

    /// Глаз с диагональю («приватно») по центру прямоугольника: контур глаза,
    /// зрачок и черта поперёк — своим painter-кодом в сетке 24 (набора eye-off нет).
    fn paint_eye_off(ui: &egui::Ui, centre: egui::Pos2, size: f32, color: egui::Color32) {
        let (hw, hh) = (size / 2.0, size * 0.31);
        let mut pts: Vec<egui::Pos2> = Vec::with_capacity(25);
        for i in 0..=24 {
            let a = i as f32 / 24.0 * std::f32::consts::TAU;
            pts.push(egui::pos2(centre.x + a.cos() * hw, centre.y + a.sin() * hh));
        }
        let stroke = egui::Stroke::new(1.5, color);
        ui.painter().add(egui::Shape::line_segment(
            [
                egui::pos2(centre.x - hw * 1.15, centre.y - hh * 1.45),
                egui::pos2(centre.x + hw * 1.15, centre.y + hh * 1.45),
            ],
            egui::Stroke::new(1.6, color),
        ));
        pts.push(pts[0]);
        ui.painter().add(egui::Shape::line(pts, stroke));
        ui.painter().circle_filled(centre, size * 0.13, color);
    }

    /// Правый кластер строки аналитическими зонами от правого края: шеврон 30,
    /// счётчик 18, бейдж 104, подпись клавиши с цифрой 56 (с зазорами 2/6/8 и
    /// резервом скроллбара снаружи) — слоты занимают свои места всегда, пустые
    /// тоже, поэтому цифра и моно стоят на одних x в каждой строке. На строках
    /// браузеров (`show_private`) между бейджем и подписью клавиши — зона 28
    /// кнопки приватного запуска; подстроки её не получают (моно-колонка прежняя).
    /// Возвращает правый край моно-колонки, клик шеврона и клик приватной кнопки.
    #[allow(clippy::too_many_arguments)]
    fn right_cluster(
        ui: &mut egui::Ui,
        p: &Palette,
        lang: Lang,
        row_rect: Rect,
        digit: Option<usize>,
        count: Option<usize>,
        badge: Option<(&str, Tone)>,
        chevron: Option<bool>,
        show_private: bool,
        row_idx: usize,
    ) -> (f32, bool, bool) {
        let right = row_rect.right() - SCROLLBAR_RESERVE;
        let chev_rect = Rect::from_min_size(
            egui::pos2(right - CHEV_ZONE_W, row_rect.top()),
            Vec2::new(CHEV_ZONE_W, row_rect.height()),
        );
        let count_rect = Rect::from_min_size(
            egui::pos2(chev_rect.left() - 2.0 - COUNT_ZONE_W, row_rect.top()),
            Vec2::new(COUNT_ZONE_W, row_rect.height()),
        );
        let badge_rect = Rect::from_min_size(
            egui::pos2(count_rect.left() - 6.0 - BADGE_ZONE_W, row_rect.top()),
            Vec2::new(BADGE_ZONE_W, row_rect.height()),
        );
        // Кнопка приватного (только браузер): зазор 8 + зона 28 + зазор 8 между
        // бейджем и подписью клавиши; без неё подпись стоит на прежней x.
        let private_rect = show_private.then(|| {
            Rect::from_min_size(
                egui::pos2(badge_rect.left() - 8.0 - PRIVATE_ZONE_W, row_rect.top()),
                Vec2::new(PRIVATE_ZONE_W, row_rect.height()),
            )
        });
        let digit_left = match &private_rect {
            Some(r) => r.left() - 8.0 - KEY_LABEL_ZONE_W,
            None => badge_rect.left() - 8.0 - KEY_LABEL_ZONE_W,
        };
        let digit_rect = Rect::from_min_size(
            egui::pos2(digit_left, row_rect.top()),
            Vec2::new(KEY_LABEL_ZONE_W, row_rect.height()),
        );
        let zone = |ui: &mut egui::Ui, rect: Rect, f: &dyn Fn(&mut egui::Ui)| {
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(Layout::right_to_left(Align::Center)),
                f,
            );
        };
        let chevron_clicked = if let Some(is_expanded) = chevron {
            let icon = if is_expanded {
                Icon::ChevronUp
            } else {
                Icon::ArrowDown
            };
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(chev_rect)
                    .layout(Layout::right_to_left(Align::Center)),
                |ui| widgets::icon_button(ui, icon, "").clicked(),
            )
            .inner
        } else {
            false
        };
        zone(ui, count_rect, &|ui| {
            if let Some(count) = count {
                ui.label(
                    RichText::new(count.to_string())
                        .font(egui::FontId::monospace(12.0))
                        .color(p.faint),
                );
            }
        });
        zone(ui, badge_rect, &|ui| {
            if let Some((label, tone)) = badge {
                widgets::badge(ui, label, tone);
            }
        });
        // Кнопка приватного запуска: хит-зона 28×28 по центру строки по вертикали;
        // клик поглощается здесь и строку не выбирает (действие — раньше клика строки).
        let private_clicked = if let Some(rect) = private_rect {
            let hit = Rect::from_center_size(rect.center(), Vec2::splat(PRIVATE_ZONE_W));
            let resp = ui.interact(
                hit,
                ui.make_persistent_id(("switcheroo-private-btn", row_idx)),
                Sense::click(),
            );
            let color = if resp.hovered() { p.text } else { p.weak };
            Self::paint_eye_off(ui, hit.center(), 18.0, color);
            resp.on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(text(lang, "Приватный режим"))
                .clicked()
        } else {
            false
        };
        zone(ui, digit_rect, &|ui| {
            // Подпись клавиши: цифра моноширинная, слово перед ней приглушённое.
            if let Some(d) = digit {
                ui.label(
                    RichText::new(d.to_string())
                        .font(egui::FontId::monospace(11.0))
                        .color(p.faint),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(text(lang, "клавиша"))
                        .font(egui::FontId::proportional(12.5))
                        .color(p.faint),
                );
            }
        });
        (digit_rect.left() - 16.0, chevron_clicked, private_clicked)
    }

    /// Значок exe по центру слота 28 в боксе 24px с сохранением пропорций:
    /// оптический размер разных exe-иконок не «прыгает» от строки к строке.
    fn paint_icon_centred(ui: &egui::Ui, slot: Rect, tex: &egui::TextureHandle, max_box: f32) {
        let ts = tex.size();
        let ts = Vec2::new(ts[0] as f32, ts[1] as f32);
        let scale = (max_box / ts.x.max(1.0)).min(max_box / ts.y.max(1.0));
        let rect = Rect::from_center_size(slot.center(), ts * scale);
        ui.painter().image(
            tex.id(),
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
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
            // Подпись — галереей в точной высоте строки 20: лейбл egui в шрифтах
            // кита выше аллокации и уводил футер за окно.
            let galley = ui.painter().layout_no_wrap(
                text(lang, "Запоминать для этого сайта").to_string(),
                egui::FontId::proportional(14.0),
                p.text,
            );
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(galley.size().x, 20.0), Sense::hover());
            ui.painter().galley(
                egui::pos2(rect.min.x, rect.min.y + (20.0 - galley.size().y) / 2.0),
                galley,
                p.text,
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
    #[cfg(test)]
    fn preview_line(lang: Lang, host: &str, browser: &str) -> String {
        text(lang, "Создастся правило: {} → {}")
            .replacen("{}", host, 1)
            .replacen("{}", browser, 1)
    }

    /// Одна строка подсказки клавиш: группы чипов с короткими подписями.
    /// Высота строки фиксирована (`HINT_ROW_H`), переноса нет. Редкая строка
    /// (`rare`) — прозрачные faint-чипы и faint-текст, как в макете.
    fn hint_row(
        ui: &mut egui::Ui,
        p: &Palette,
        lang: Lang,
        groups: &[(&[&str], &str)],
        rare: bool,
    ) {
        // Ширина строки замеряется заранее: не влезает — межгрупповые зазоры
        // сжимаются 6→2 (строка никогда не уезжает под правый край окна).
        let chip_w = |key: &str| {
            ui.painter()
                .layout_no_wrap(key.to_string(), egui::FontId::monospace(11.5), p.weak)
                .size()
                .x
                + if rare { 8.0 } else { 10.0 }
        };
        let label_font = if rare {
            egui::FontId::proportional(11.5)
        } else {
            egui::FontId::proportional(12.0)
        };
        let groups_w: f32 = groups
            .iter()
            .map(|(keys, label)| {
                let keys_w: f32 = keys.iter().map(|k| chip_w(k)).sum::<f32>()
                    + 3.0 * (keys.len().saturating_sub(1) as f32);
                let label_w = ui
                    .painter()
                    .layout_no_wrap(text(lang, label).to_string(), label_font.clone(), p.weak)
                    .size()
                    .x;
                keys_w + 3.0 + label_w
            })
            .sum();
        let group_gap = if groups_w + 6.0 * (groups.len().saturating_sub(1) as f32)
            <= ui.available_width() - 2.0
        {
            6.0
        } else {
            2.0
        };
        ui.horizontal(|ui| {
            ui.set_min_height(HINT_ROW_H);
            ui.spacing_mut().item_spacing.x = 0.0;
            for (gi, (keys, label)) in groups.iter().enumerate() {
                if gi > 0 {
                    ui.add_space(group_gap);
                }
                for (ki, key) in keys.iter().enumerate() {
                    if ki > 0 {
                        ui.add_space(3.0);
                    }
                    if rare {
                        let galley = ui.painter().layout_no_wrap(
                            key.to_string(),
                            egui::FontId::monospace(11.5),
                            p.faint,
                        );
                        let size = Vec2::new(galley.size().x + 8.0, HINT_ROW_H);
                        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                        ui.painter().rect_stroke(
                            rect,
                            anvil_ui::theme::radius::SMALL,
                            egui::Stroke::new(1.0, p.border_strong),
                            egui::StrokeKind::Inside,
                        );
                        ui.painter()
                            .galley(rect.center() - galley.size() / 2.0, galley, p.faint);
                    } else {
                        widgets::kbd(ui, key);
                    }
                }
                ui.add_space(3.0);
                // Подпись — галереей в точной высоте строки 19 (лейбл egui выше).
                let (font, color) = if rare {
                    (egui::FontId::proportional(11.5), p.faint)
                } else {
                    (egui::FontId::proportional(12.0), p.weak)
                };
                let galley =
                    ui.painter()
                        .layout_no_wrap(text(lang, label).to_string(), font, color);
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(galley.size().x, HINT_ROW_H), Sense::hover());
                ui.painter().galley(
                    egui::pos2(
                        rect.min.x,
                        rect.min.y + (HINT_ROW_H - galley.size().y) / 2.0,
                    ),
                    galley,
                    color,
                );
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
        digit: Option<usize>,
        profile_count: Option<usize>,
        density: RowDensity,
    ) {
        let browser = row.browser;
        let icon = row.icon;
        // Фон строки — widgets::list_row набора: выбранная — raised с полоской акцента
        // 3x28 у левого края, под курсором — hover; picker дорисовывает рамку
        // border_strong выбранной строке (в светлой теме подложка одна не читается).
        let response = widgets::list_row(
            ui,
            ui.make_persistent_id(("switcheroo-browser-row", idx)),
            selected,
            density.browser_h,
            &browser.name,
        );
        if selected {
            // Рамка строго внутри rect строки: низ рамки не выходит за нижний
            // край строки браузера в первую подстроку.
            ui.painter().rect_stroke(
                response.rect.shrink(0.5),
                anvil_ui::theme::radius::CONTROL,
                egui::Stroke::new(1.0, p.border_strong),
                egui::StrokeKind::Inside,
            );
        }
        if selected && scroll_into_view {
            response.scroll_to_me(Some(Align::Center));
        }
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        ui.scope_builder(egui::UiBuilder::new().max_rect(response.rect), |ui| {
            let rect = response.rect;
            let cy = rect.center().y;
            // Слот значка по центру строки: центр слота = центр rect по вертикали.
            // Слот от левого поля 12: центр = 12 + половина слота (26 при 28).
            let slot = Rect::from_center_size(
                egui::pos2(rect.left() + 12.0 + density.icon_slot / 2.0, cy),
                Vec2::splat(density.icon_slot),
            );
            match icon {
                Some(tex) => Self::paint_icon_centred(ui, slot, tex, density.icon_box),
                None => {
                    ui.scope_builder(egui::UiBuilder::new().max_rect(slot), |ui| {
                        widgets::item_mark(ui, None, Icon::Window, density.icon_slot);
                    });
                }
            }
            let icon_resp = ui.interact(
                slot,
                ui.make_persistent_id(("picker-browser-icon", idx)),
                Sense::click(),
            );
            if icon_resp.secondary_clicked() {
                crate::browsers::open_browser_folder(&browser.exe, browser.exists);
            }
            // Запущенный браузер: точка success после слота, на центре строки.
            if running {
                ui.painter().circle_filled(
                    egui::pos2(rect.left() + 12.0 + density.icon_slot + 11.5, cy),
                    3.5,
                    p.success,
                );
            }
            // Имя — галереей, центр её высоты на центре строки; ширина — до правых зон
            // браузера (с кнопкой приватного). Имя после слота с зазором 8.
            let name_font = if selected || running {
                anvil_ui::semibold(density.browser_name_size)
            } else {
                egui::FontId::proportional(density.browser_name_size)
            };
            let name_x =
                rect.left() + 12.0 + density.icon_slot + 8.0 + if running { 14.0 } else { 0.0 };
            let name_max = (rect.right() - BROWSER_RIGHT_ZONES_W - name_x).max(40.0);
            let fitted_name =
                crate::settings::fit_to_width(ui, &browser.name, name_font.clone(), name_max);
            let galley = ui
                .painter()
                .layout_no_wrap(fitted_name, name_font.clone(), p.text);
            let gy = cy - galley.size().y / 2.0;
            ui.painter()
                .galley(egui::pos2(name_x, gy), galley.clone(), p.text);
            let name_rect = Rect::from_min_size(egui::pos2(name_x, gy), galley.size());
            ui.interact(
                name_rect,
                ui.make_persistent_id(("picker-browser-name", idx)),
                Sense::hover(),
            )
            .on_hover_text(browser.name.clone());
            let (_, chev_clicked, private_clicked) = Self::right_cluster(
                ui,
                p,
                lang,
                rect,
                digit,
                profile_count,
                Self::status(browser, lang),
                has_expand.then_some(expanded),
                true,
                idx,
            );
            // Приватная кнопка поглощает клик: строка не выбирается и не раскрывается.
            if private_clicked {
                *action = Some(UiAction::ConfirmPrivate(idx));
            } else if chev_clicked {
                *action = Some(UiAction::ToggleExpand(expand_key.to_string()));
            }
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
        digit: Option<usize>,
        container_count: Option<usize>,
        density: RowDensity,
    ) {
        let response = widgets::list_row(
            ui,
            ui.make_persistent_id(("switcheroo-profile-row", idx)),
            selected,
            density.subrow_h,
            name,
        );
        if selected {
            ui.painter().rect_stroke(
                response.rect.shrink(0.5),
                anvil_ui::theme::radius::CONTROL,
                egui::Stroke::new(1.0, p.border_strong),
                egui::StrokeKind::Inside,
            );
        }
        if selected && scroll_into_view {
            response.scroll_to_me(Some(Align::Center));
        }
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        ui.scope_builder(egui::UiBuilder::new().max_rect(response.rect), |ui| {
            ui.horizontal(|ui| {
                // Слот-бокс по плотности у каждой подстроки (колонка браузера + indent:
                // профиль +PROFILE_SHIFT, контейнер ещё слот+8): бокс raised/card —
                // аватар внутри со скруглением, инициал имени без фото, точка
                // контейнера по центру бокса; имя всегда с одной x.
                // Слот-бокс по центру строки (центр слота = центр rect по вертикали).
                let cy = response.rect.center().y;
                let slot = Rect::from_center_size(
                    egui::pos2(
                        response.rect.left() + 12.0 + indent + density.icon_slot / 2.0,
                        cy,
                    ),
                    Vec2::splat(density.icon_slot),
                );
                {
                    let fill = if selected { p.card } else { p.raised };
                    ui.painter().rect_filled(slot, CornerRadius::same(7), fill);
                    ui.painter().rect_stroke(
                        slot,
                        CornerRadius::same(7),
                        egui::Stroke::new(1.0, p.border),
                        egui::StrokeKind::Inside,
                    );
                    if let Some(tex) = avatar {
                        ui.painter().image(
                            tex.id(),
                            slot.shrink(2.0),
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                    } else if let Some(color) = dot {
                        let r = if density.icon_slot > 28.0 { 7.0 } else { 5.5 };
                        ui.painter().circle_filled(slot.center(), r, color);
                    } else if let Some(initial) =
                        name.chars().next().map(|c| c.to_uppercase().to_string())
                    {
                        let galley = ui.painter().layout_no_wrap(
                            initial,
                            anvil_ui::semibold(density.profile_name_size - 3.0),
                            p.weak,
                        );
                        ui.painter()
                            .galley(slot.center() - galley.size() / 2.0, galley, p.weak);
                    }
                }
                ui.add_space(8.0);
                // Ширины имени и моно по фиксированным правым зонам: моно — в колонке
                // не шире MONO_MAX_W с фиксированным правым краем (у цифры), имя — что осталось.
                let row_w = response.rect.width();
                let name_x = 12.0 + indent + density.icon_slot + 8.0;
                let mono_font = egui::FontId::monospace(12.5);
                let mono_full_w = if mono_right.is_empty() {
                    0.0
                } else {
                    ui.painter()
                        .layout_no_wrap(mono_right.to_string(), mono_font.clone(), p.weak)
                        .size()
                        .x
                };
                let mut mono_w = mono_full_w.min(MONO_MAX_W);
                let name_font = if selected {
                    anvil_ui::semibold(density.profile_name_size)
                } else {
                    egui::FontId::proportional(density.profile_name_size)
                };
                let name_wanted_w = ui
                    .painter()
                    .layout_no_wrap(name.to_string(), name_font.clone(), p.text)
                    .size()
                    .x;
                let avail_for_name_and_mono = row_w - name_x - RIGHT_ZONES_W;
                // Зазор 16 между именем и моно — часть занятой ширины: без него
                // на крупной плотности имя впритык налезает на моно (снимок search).
                if name_wanted_w + mono_w + 16.0 > avail_for_name_and_mono {
                    mono_w = (avail_for_name_and_mono - name_wanted_w.min(90.0) - 16.0).max(0.0);
                }
                if mono_w < 20.0 {
                    mono_w = 0.0;
                }
                let name_gap = if mono_w > 0.0 { 16.0 } else { 0.0 };
                let name_max = (avail_for_name_and_mono - mono_w - name_gap).max(40.0);
                let fitted_name =
                    crate::settings::fit_to_width(ui, name, name_font.clone(), name_max);
                let name_abs_x = response.rect.left() + name_x;
                let name_galley =
                    ui.painter()
                        .layout_no_wrap(fitted_name, name_font.clone(), p.text);
                let name_gy = cy - name_galley.size().y / 2.0;
                ui.painter()
                    .galley(egui::pos2(name_abs_x, name_gy), name_galley.clone(), p.text);
                let name_rect =
                    Rect::from_min_size(egui::pos2(name_abs_x, name_gy), name_galley.size());
                ui.interact(
                    name_rect,
                    ui.make_persistent_id(("picker-sub-name", idx)),
                    Sense::hover(),
                )
                .on_hover_text(name.to_string());
                let badge = default_badge.then_some((text(lang, "Основной"), Tone::Accent));
                let (mono_right_x, chev_clicked, _) = Self::right_cluster(
                    ui,
                    p,
                    lang,
                    response.rect,
                    digit,
                    container_count,
                    badge,
                    has_expand.then_some(expanded),
                    false,
                    idx,
                );
                if chev_clicked {
                    *action = Some(UiAction::ToggleExpand(expand_key.to_string()));
                }
                if mono_w >= 20.0 {
                    let fitted =
                        crate::settings::fit_to_width(ui, mono_right, mono_font.clone(), mono_w);
                    let mono_rect = Rect::from_min_max(
                        egui::pos2(mono_right_x - mono_w, response.rect.top()),
                        egui::pos2(mono_right_x, response.rect.bottom()),
                    );
                    ui.scope_builder(
                        egui::UiBuilder::new()
                            .max_rect(mono_rect)
                            .layout(Layout::right_to_left(Align::Center)),
                        |ui| {
                            widgets::mono(ui, &fitted, None).on_hover_text(mono_right.to_string());
                        },
                    );
                }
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
        // MRU нового адреса — как при открытии: правило сильнее, без него
        // недавний выбор этого хоста разворачивается, уходит первым и
        // выбирается сам.
        if preselect_browser.is_some() {
            self.mru_active = false;
        } else {
            let entry = self
                .mru
                .entry_for_host(&crate::rules::host_of(&self.url))
                .cloned();
            self.mru_active = entry.is_some();
            if let Some(entry) = entry {
                if let Some(synth) = crate::mru::synthetic_choice(&entry, &self.browsers) {
                    let (extra_browsers, extra_profiles) =
                        preselect_expansions(&self.browsers, Some(&synth));
                    self.expanded_browsers.extend(extra_browsers);
                    self.expanded_profiles.extend(extra_profiles);
                }
                self.rebuild_choices();
                let (_, selected) =
                    crate::mru::reorder_for_mru(&self.choices, &self.browsers, &entry);
                if let Some(selected) = selected {
                    self.selected = selected;
                }
            }
        }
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
                // item_spacing вертикальной вёрстки обнуляется: все зазоры — только
                // явные add_space констант зон, иначе футер уезжает ниже формулы
                // высоты и нижнее поле сжимается (замер: было 4.8px вместо 14).
                ui.spacing_mut().item_spacing.y = 0.0;
                // Титул: хост полужирным, путь моноширинным следом; полную ссылку
                // в подсказку вешаем hover-прямоугольником поверх строки заголовка.
                let line_top = ui.cursor().top();
                Self::header_title(ui, &p, &self.url);
                let line = Rect::from_min_max(
                    egui::pos2(ui.cursor().min.x, line_top),
                    egui::pos2(ui.cursor().max.x, ui.cursor().min.y),
                );
                ui.interact(line, ui.id().with("picker-url"), Sense::hover())
                    .on_hover_text(self.url.clone());
                ui.add_space(4.0);
                // Слот под титулом: подпись или активное поле поиска (не поверх неё).
                if self.search_visible() {
                    let (resp, cleared) = Self::search_field(ui, &p, lang, &mut self.search_query);
                    if cleared {
                        self.search_query.clear();
                        ctx.memory_mut(|m| m.request_focus(search_id()));
                    }
                    if resp.changed() || cleared {
                        search_dirty = true;
                        self.clamp_selected_to_filter();
                    }
                } else {
                    widgets::note(ui, text(lang, "Выберите браузер"));
                }
                ui.add_space(12.0);

                if self.browsers.is_empty() {
                    widgets::empty_state(
                        ui,
                        Icon::Window,
                        text(lang, "Браузеры не найдены"),
                        text(lang, "Установите браузер и запустите Switcheroo снова."),
                    );
                } else {
                    let density = density_of(self.config.picker_density);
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
                        let kinds: Vec<crate::profiles::ChoiceKind> = filtered
                            .iter()
                            .take(8)
                            .map(|&i| self.choices[i].kind)
                            .collect();
                        list_zone_height(&kinds, density)
                    };
                    // Пол 0, а не 60: при окне меньше формулы вьюпорт сжимается до
                    // нуля и режется по rect, а не залезает в футер (половинка строки
                    // поверх разделителя — дефект живого снимка владельца).
                    let show_height = (ui.available_height() - below).min(content_h).max(0.0);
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
                            // Без item_spacing вертикальной вёрстки: зазоры строк —
                            // только наши (2/8), иначе список растёт сверх формулы
                            // высоты и последняя строка режется вьюпортом.
                            ui.spacing_mut().item_spacing.y = 0.0;
                            if filtered.is_empty() {
                                widgets::empty_state(
                                    ui,
                                    Icon::Search,
                                    text(lang, "Ничего не найдено"),
                                    text(lang, "Попробуйте другой запрос."),
                                );
                            }
                            // Рельсы групп: вертикали по центрам слотов профилей
                            // (12 + сдвиг + полслота) и контейнеров (ещё слот+8) — от строки
                            // родителя к центру последнего ребёнка; подложки строк
                            // рисуются поверх, рельса видна в зазорах и за прозрачными
                            // строками, как в макете.
                            {
                                use crate::profiles::ChoiceKind as CK;
                                let list_left = ui.cursor().min.x;
                                let mut y = ui.cursor().top();
                                let mut tops: Vec<f32> = Vec::with_capacity(filtered.len());
                                for (pos_i, &fi) in filtered.iter().enumerate() {
                                    let c = &self.choices[fi];
                                    if pos_i > 0 {
                                        y += if c.kind == CK::Browser {
                                            LIST_GAP_GROUP
                                        } else {
                                            LIST_GAP_INNER
                                        };
                                    }
                                    tops.push(y);
                                    y += if c.kind == CK::Browser {
                                        density.browser_h
                                    } else {
                                        density.subrow_h
                                    };
                                }
                                let rail_x =
                                    list_left + 12.0 + PROFILE_SHIFT + density.icon_slot / 2.0;
                                let rail_x_cont = rail_x + density.icon_slot + 8.0;
                                for (pi, &fi) in filtered.iter().enumerate() {
                                    let c = &self.choices[fi];
                                    let norm = crate::browsers::normalize_exe(
                                        &self.browsers[c.browser].exe,
                                    );
                                    if c.kind == CK::Browser
                                        && self.expanded_browsers.contains(&norm)
                                        && let Some(last) = filtered[pi + 1..]
                                            .iter()
                                            .enumerate()
                                            .rev()
                                            .find_map(|(off, &ci)| {
                                                let cc = &self.choices[ci];
                                                (cc.browser == c.browser && cc.kind == CK::Profile)
                                                    .then_some(tops[pi + 1 + off])
                                            })
                                    {
                                        ui.painter().vline(
                                            rail_x,
                                            egui::Rangef::new(
                                                tops[pi] + density.browser_h,
                                                last + density.subrow_h / 2.0,
                                            ),
                                            egui::Stroke::new(1.0, p.border_strong),
                                        );
                                    }
                                    if c.kind == CK::Profile
                                        && let Some(pid) = c.profile.as_deref()
                                        && self.expanded_profiles.contains(&format!("{norm}|{pid}"))
                                        && let Some(last) =
                                            filtered[pi + 1..].iter().enumerate().rev().find_map(
                                                |(off, &ci)| {
                                                    let cc = &self.choices[ci];
                                                    (cc.browser == c.browser
                                                        && cc.profile.as_deref() == Some(pid)
                                                        && cc.kind == CK::Container)
                                                        .then_some(tops[pi + 1 + off])
                                                },
                                            )
                                    {
                                        ui.painter().vline(
                                            rail_x_cont,
                                            egui::Rangef::new(
                                                tops[pi] + density.subrow_h,
                                                last + density.subrow_h / 2.0,
                                            ),
                                            egui::Stroke::new(1.0, p.border_strong),
                                        );
                                    }
                                }
                            }
                            for (pos, idx) in filtered.iter().enumerate() {
                                let idx = *idx;
                                let choice = &self.choices[idx];
                                // Зазор только между строками: 8 между группами
                                // браузеров, 2 внутри группы; хвостового нет.
                                if pos > 0 {
                                    ui.add_space(
                                        if choice.kind == crate::profiles::ChoiceKind::Browser {
                                            LIST_GAP_GROUP
                                        } else {
                                            LIST_GAP_INNER
                                        },
                                    );
                                }
                                let digit = visible_digit(pos);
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
                                        let profile_count = if has_expand {
                                            Some(if disc.is_some_and(|d| d.profiles.len() > 1) {
                                                disc.map(|d| {
                                                    d.profiles
                                                        .iter()
                                                        .filter(|pr| {
                                                            !prefs.is_some_and(|prefs| {
                                                                prefs.hidden.contains(&pr.id)
                                                            })
                                                        })
                                                        .count()
                                                })
                                                .unwrap_or(0)
                                            } else {
                                                visible_containers_single
                                            })
                                        } else {
                                            None
                                        };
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
                                            digit,
                                            profile_count,
                                            density,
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
                                            PROFILE_SHIFT,
                                            &name,
                                            &mono,
                                            is_default,
                                            cont_count > 0,
                                            self.expanded_profiles
                                                .contains(&format!("{norm}|{pid}")),
                                            &format!("{norm}|{pid}"),
                                            avatar.as_ref(),
                                            None,
                                            digit,
                                            (cont_count > 0).then_some(cont_count),
                                            density,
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
                                            PROFILE_SHIFT + density.icon_slot + 8.0,
                                            &cname,
                                            "",
                                            false,
                                            false,
                                            false,
                                            "",
                                            None,
                                            dot,
                                            digit,
                                            None,
                                            density,
                                        );
                                    }
                                }
                            }
                        });
                }

                if self.remember_visible_flag && !self.browsers.is_empty() {
                    // Футер-зона: зазор 12, разделитель во всю внутреннюю ширину,
                    // зазор 8, строка галочки (сумма — REMEMBER_ZONE_H).
                    ui.add_space(12.0);
                    let (div_rect, _) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                    ui.painter().hline(
                        div_rect.x_range(),
                        div_rect.center().y,
                        egui::Stroke::new(1.0, p.border),
                    );
                    ui.add_space(8.0);
                    if Self::remember_checkbox_row(ui, &p, lang, &mut self.remember) {
                        remember_changed = true;
                    }
                    if self.remember {
                        // Предпросмотр правила приглушён: weak-текст, акцентом
                        // только хост (моно) и браузер; отступ — под подписью галочки.
                        ui.add_space(4.0);
                        if let Some(choice) = self.choices.get(self.selected)
                            && let Some(browser) = self.browsers.get(choice.browser)
                        {
                            let host = crate::rules::host_of(&self.url);
                            let tmpl = text(lang, "Создастся правило: {} → {}");
                            let mut parts = tmpl.split("{}");
                            let prefix = parts.next().unwrap_or("").to_string();
                            let mid = parts.next().unwrap_or(" → ").to_string();
                            // Галереи в точной высоте 16 (лейблы egui выше аллокации).
                            let (rect, _) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 16.0),
                                Sense::hover(),
                            );
                            let mut x = rect.min.x + 40.0;
                            let segs = [
                                (prefix.as_str(), egui::FontId::proportional(12.5), p.weak),
                                (host.as_str(), egui::FontId::monospace(12.5), p.accent_text),
                                (mid.as_str(), egui::FontId::proportional(12.5), p.weak),
                                (
                                    browser.name.as_str(),
                                    anvil_ui::semibold(12.5),
                                    p.accent_text,
                                ),
                            ];
                            for (txt, font, color) in segs {
                                let galley =
                                    ui.painter().layout_no_wrap(txt.to_string(), font, color);
                                ui.painter().galley(
                                    egui::pos2(x, rect.min.y + (16.0 - galley.size().y) / 2.0),
                                    galley.clone(),
                                    color,
                                );
                                x += galley.size().x;
                            }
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
                            // Кнопки по киту: главная справа, отмена левее.
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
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
                                ui.add_space(8.0);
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
                    // Подсказки клавиш: две детерминированные строки чипов; вторая — rare/faint.
                    ui.add_space(8.0);
                    Self::hint_row(
                        ui,
                        &p,
                        lang,
                        &[
                            (&["↑", "↓"], "выбор"),
                            (&["Enter"], "открыть"),
                            (&["1–9"], "открыть"),
                        ],
                        false,
                    );
                    ui.add_space(4.0);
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
                        true,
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
            Some(UiAction::ConfirmPrivate(idx)) => self.confirm_with(&ctx, idx, true),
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
    // MRU хоста ссылки считается до первого кадра — тем же путём, что в
    // PickerApp::new: развёрнутость и порядок влияют на начальную высоту.
    let mru_state = crate::mru::MruState::load();
    let mru_entry = if preselect.is_none() {
        mru_state
            .entry_for_host(&crate::rules::host_of(&url))
            .cloned()
    } else {
        None
    };
    let (mut expanded_browsers, mut expanded_profiles) =
        preselect_expansions(&browsers, preselect.as_ref());
    if let Some(synth) = mru_entry
        .as_ref()
        .and_then(|entry| crate::mru::synthetic_choice(entry, &browsers))
    {
        let (extra_browsers, extra_profiles) = preselect_expansions(&browsers, Some(&synth));
        expanded_browsers.extend(extra_browsers);
        expanded_profiles.extend(extra_profiles);
    }
    let built_choices = crate::profiles::build_choices(
        &browsers,
        &discovered,
        &config,
        &expanded_browsers,
        &expanded_profiles,
    );
    let (initial_choices, _) = match &mru_entry {
        Some(entry) => crate::mru::reorder_for_mru(&built_choices, &browsers, entry),
        None => (built_choices, None),
    };
    let width = picker_width(config.picker_density);
    let initial_height = choices_height(
        &initial_choices,
        remember_row,
        false,
        false,
        density_of(config.picker_density),
    );
    let zoom = crate::accent::zoom_factor(config.font_scale_pct());
    // Окно у курсора на его мониторе (решение владельца 11.12.2026); курсор
    // недоступен — прежний центр экрана. Позиция считается по выросшему
    // размеру (база по плотности × zoom, как `builder_size` ниже): окно
    // создаётся при факторе 1.0 и вырастает на зум, а зум окно не двигает —
    // кламп по базе при 125/150% у края уводил окно за рабочую область (J1).
    let position = crate::cursor_placement::picker_position(width, initial_height, zoom);
    // Стартовый размер и границы — базовые точки × зум из настроек: окно
    // создаётся при факторе 1.0, зум ставится в конструкторе приложения
    // (см. `accent::builder_size`); после зума в окне те же точки, что при
    // 100%, только пиксели крупнее (дефект D-A аудита HC/масштаба). База —
    // ширина по плотности (440/560) × высота плотности.
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Switcheroo")
            .with_inner_size(crate::accent::builder_size([width, initial_height], zoom))
            .with_min_inner_size(crate::accent::builder_size([width, 180.0], zoom))
            .with_max_inner_size(crate::accent::builder_size([width, 720.0], zoom))
            .with_resizable(true),
        centered: position.is_none(),
        persist_window: false,
        ..Default::default()
    };
    if let Some(position) = position {
        options.viewport = options.viewport.with_position(position);
    }
    if let Some(icon) = window_icon_data() {
        options.viewport = options.viewport.with_icon(icon);
    }
    match eframe::run_native(
        "Switcheroo",
        options,
        Box::new(move |cc| {
            Ok(Box::new(PickerApp::new(
                cc, url, browsers, config, selected, discovered, preselect, mru_state,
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
        // Зоны A: шапка 75 (домен 16px, замер по снимку после обнуления item_spacing;
        // с поиском 88 — поле в слоте подписи) + список + запоминание 41
        // (+предпросмотр 20) + подсказки 50 + поле 14.
        assert_eq!(HINT_ZONE_H, 59.0);
        assert_eq!(REMEMBER_ZONE_H, 54.0);
        assert_eq!(PREVIEW_ZONE_H, 24.0);
        assert_eq!(HEADER_H_SEARCH - HEADER_H, 13.0);
        // 3 браузера, список 44*3 + 2*8 = 148: без запоминания 75+148+50+14 = 287.
        assert_eq!(
            choices_height(&browsers_only(3), false, false, false, DENSITY_COMPACT),
            296.0
        );
        assert_eq!(
            choices_height(&browsers_only(3), true, false, false, DENSITY_COMPACT),
            350.0
        );
        assert_eq!(
            choices_height(&browsers_only(3), true, true, false, DENSITY_COMPACT),
            374.0
        );
        // 4 браузера свёрнуты (цель плана §5 ≈372 при шапке 67; замер шапки 87).
        assert_eq!(
            choices_height(&browsers_only(4), true, false, false, DENSITY_COMPACT),
            402.0
        );
        assert_eq!(
            choices_height(&browsers_only(4), true, true, false, DENSITY_COMPACT),
            426.0
        );
        // 6 свёрнутых браузеров (сцена-фиксация дефекта): список 6*44 + 5*8 = 304.
        assert_eq!(
            choices_height(&browsers_only(6), true, false, false, DENSITY_COMPACT),
            506.0
        );
        assert_eq!(
            choices_height(&browsers_only(6), true, true, false, DENSITY_COMPACT),
            530.0
        );
        assert_eq!(
            choices_height(&browsers_only(6), false, false, false, DENSITY_COMPACT),
            452.0
        );
        // Зоны правого кластера: подпись клавиши с цифрой — шире только вширь.
        assert_eq!(KEY_LABEL_ZONE_W, 56.0);
        assert_eq!(RIGHT_ZONES_W, 254.0);
        // Строка браузера: + кнопка приватного 28 + новый зазор 8.
        assert_eq!(PRIVATE_ZONE_W, 28.0);
        assert_eq!(BROWSER_RIGHT_ZONES_W, 290.0);
        assert_eq!(
            choices_height(&[], true, false, false, DENSITY_COMPACT),
            224.0
        );
        // Поиск: шапка 88 вместо 75 (+13 к базе; поле в слоте подписи).
        assert_eq!(
            choices_height(&browsers_only(3), true, false, true, DENSITY_COMPACT),
            363.0
        );
        assert_eq!(
            choices_height(&browsers_only(3), true, true, true, DENSITY_COMPACT),
            387.0
        );
        assert_eq!(
            choices_height(&browsers_only(3), false, false, true, DENSITY_COMPACT),
            309.0
        );
        // Пустой отфильтрованный список: шапка поиска + empty-state + зоны футера.
        assert_eq!(
            choices_height(&[], true, false, true, DENSITY_COMPACT),
            350.0
        );
        assert_eq!(
            choices_height(&[], true, true, true, DENSITY_COMPACT),
            374.0
        );
        assert_eq!(
            choices_height(&[], false, false, true, DENSITY_COMPACT),
            296.0
        );
        // Ошибка запуска поверх поиска: блок ошибки добавляется к той же базе.
        assert_eq!(
            choices_height(&browsers_only(3), true, false, true, DENSITY_COMPACT)
                + error_block_height("Example Browser", "The system cannot find x"),
            363.0 + 132.0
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
        // Список: 44+36+36+44+44 + зазоры 2+2+8+8 = 224; окно 75+224+59+14 (+54)(+24)(поиск +13).
        assert_eq!(
            choices_height(&expanded, false, false, false, DENSITY_COMPACT),
            372.0
        );
        assert_eq!(
            choices_height(&expanded, true, false, false, DENSITY_COMPACT),
            426.0
        );
        assert_eq!(
            choices_height(&expanded, true, true, false, DENSITY_COMPACT),
            450.0
        );
        assert_eq!(
            choices_height(&expanded, false, false, true, DENSITY_COMPACT),
            385.0
        );
        assert_eq!(
            choices_height(&expanded, true, false, true, DENSITY_COMPACT),
            439.0
        );
        // Цифры видимого порядка — плоский список с раскрытыми профилями:
        // второй браузер после двух профилей — позиция 4 (цифра 5, не 2).
        assert_eq!(visible_digit(0), Some(1));
        assert_eq!(visible_digit(1), Some(2));
        assert_eq!(visible_digit(4), Some(5));
        assert_eq!(visible_digit(8), Some(9));
        assert_eq!(visible_digit(9), None);
    }

    #[test]
    fn large_density_heights_and_adders() {
        // Метрики крупной плотности: браузер 80, подстрока 56, слот 44, имена 18/16.
        assert_eq!(DENSITY_LARGE.browser_h, 80.0);
        assert_eq!(DENSITY_LARGE.subrow_h, 56.0);
        assert_eq!(DENSITY_LARGE.icon_slot, 44.0);
        assert_eq!(DENSITY_LARGE.browser_name_size, 18.0);
        assert_eq!(DENSITY_LARGE.profile_name_size, 16.0);
        assert_eq!(
            density_of(crate::config::PickerDensity::Large),
            DENSITY_LARGE
        );
        assert_eq!(
            density_of(crate::config::PickerDensity::Compact),
            DENSITY_COMPACT
        );
        // Ширина окна по плотности; колонка имени браузера на large:
        // (560 − поля 28) − зоны браузера 290 − слот с отступами (12+44+8) = 178px.
        assert_eq!(picker_width(crate::config::PickerDensity::Compact), 440.0);
        assert_eq!(picker_width(crate::config::PickerDensity::Large), 560.0);
        let large_name_budget = (picker_width(crate::config::PickerDensity::Large) - 28.0)
            - BROWSER_RIGHT_ZONES_W
            - (12.0 + DENSITY_LARGE.icon_slot + 8.0);
        assert_eq!(large_name_budget, 178.0);
        let compact_name_budget = (picker_width(crate::config::PickerDensity::Compact) - 28.0)
            - BROWSER_RIGHT_ZONES_W
            - (12.0 + DENSITY_COMPACT.icon_slot + 8.0);
        assert_eq!(compact_name_budget, 74.0);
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
        // 3 браузера крупно: список 80*3 + 2*8 = 256; окно 75+256+59+14 = 404,
        // с запоминанием +54 = 458, с предпросмотром +24 = 482 (зоны even-polish).
        assert_eq!(
            choices_height(&browsers_only(3), false, false, false, DENSITY_LARGE),
            404.0
        );
        assert_eq!(
            choices_height(&browsers_only(3), true, false, false, DENSITY_LARGE),
            458.0
        );
        assert_eq!(
            choices_height(&browsers_only(3), true, true, false, DENSITY_LARGE),
            482.0
        );
        // Поиск (+13) и ошибка запуска (+132 и высота блока по длине) — те же прибавки.
        assert_eq!(
            choices_height(&browsers_only(3), true, false, true, DENSITY_LARGE),
            471.0
        );
        assert_eq!(
            choices_height(&browsers_only(3), true, false, true, DENSITY_LARGE)
                + error_block_height("Example Browser", "The system cannot find x"),
            471.0 + 132.0
        );
        // Развёрнуто крупно: 80+56+56+80+80 + зазоры 2+2+8+8 = 372; окно 75+372+59+14 = 520.
        use crate::profiles::ChoiceKind;
        let choice = |browser, kind| crate::profiles::Choice {
            browser,
            kind,
            profile: None,
            container: None,
            explicit: false,
        };
        let expanded = vec![
            choice(0, ChoiceKind::Browser),
            choice(0, ChoiceKind::Profile),
            choice(0, ChoiceKind::Profile),
            choice(1, ChoiceKind::Browser),
            choice(2, ChoiceKind::Browser),
        ];
        assert_eq!(
            choices_height(&expanded, false, false, false, DENSITY_LARGE),
            520.0
        );
        assert_eq!(
            choices_height(&expanded, false, false, true, DENSITY_LARGE),
            533.0
        );
        // Пустой показ от плотности не зависит.
        assert_eq!(
            choices_height(&[], true, false, false, DENSITY_LARGE),
            224.0
        );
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
                ["example", "demo", "sample", "trial", "north", "zebra"]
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
        assert_eq!(item.theme, ShotTheme::Dark);
        assert_eq!(item.lang, Lang::Ru);
        assert_eq!(item.scene, Scene::List);
        assert_eq!(shots.scale, 1.0);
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

    #[test]
    fn screenshots_theme_hc_names_and_theme_cfg() {
        let args: Vec<String> = [
            "switcheroo",
            "--screenshot",
            "shots",
            "--scene",
            "collapsed",
            "--theme",
            "hc",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let shots = Shots::from_args(&args).unwrap();
        assert_eq!(shots.queue.len(), 2);
        let names: Vec<String> = shots
            .queue
            .iter()
            .map(|i| i.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["collapsed-hc-ru.png", "collapsed-hc-en.png"]);
        assert!(shots.queue.iter().all(|i| i.theme == ShotTheme::Hc));
        assert_eq!(
            ShotTheme::Hc.theme_cfg(),
            crate::config::ThemeCfg::HighContrastSystem
        );
        assert_eq!(ShotTheme::Light.theme_cfg(), crate::config::ThemeCfg::Light);
        assert_eq!(ShotTheme::Dark.theme_cfg(), crate::config::ThemeCfg::Dark);
    }

    #[test]
    fn screenshots_scale_parses_offered_values_and_sizes_window() {
        assert_eq!(parse_shot_scale(Some("1.0")), 1.0);
        assert_eq!(parse_shot_scale(Some("1.25")), 1.25);
        assert_eq!(parse_shot_scale(Some("1.5")), 1.5);
        assert_eq!(parse_shot_scale(Some("125")), 1.25);
        assert_eq!(parse_shot_scale(Some("150")), 1.5);
        assert_eq!(parse_shot_scale(Some("2.0")), 1.0);
        assert_eq!(parse_shot_scale(Some("мусор")), 1.0);
        assert_eq!(parse_shot_scale(None), 1.0);

        let args: Vec<String> = [
            "switcheroo",
            "--screenshot",
            "out.png",
            "--scene",
            "collapsed",
            "--scale",
            "1.5",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let shots = Shots::from_args(&args).unwrap();
        let base_h = choices_height(
            &demo_choices_collapsed(),
            true,
            false,
            false,
            DENSITY_COMPACT,
        );
        assert_eq!(shots.scale, 1.5);
        assert_eq!(
            shots.size,
            crate::accent::builder_size([WIDTH, base_h], 1.5)
        );
        assert_eq!(shots.size[0], WIDTH * 1.5);
        // Плотность × масштаб в одной сцене: база — ширина/высоты large, поверх ×1.5.
        let args: Vec<String> = [
            "switcheroo",
            "--screenshot",
            "out.png",
            "--scene",
            "collapsed",
            "--density",
            "large",
            "--scale",
            "1.5",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let shots = Shots::from_args(&args).unwrap();
        let base_h_large =
            choices_height(&demo_choices_collapsed(), true, false, false, DENSITY_LARGE);
        assert_eq!(shots.density, crate::config::PickerDensity::Large);
        assert_eq!(shots.scale, 1.5);
        assert_eq!(
            shots.size,
            crate::accent::builder_size([WIDTH_LARGE, base_h_large], 1.5)
        );
        assert_eq!(shots.size[0], WIDTH_LARGE * 1.5);
    }
}
