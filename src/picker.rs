//! Окно выбора браузера (Windows — anvil-d3d, иначе eframe; anvil-ui, акцент MAGENTA).
//!
//! Экран один: заголовок-ссылка, список браузеров, подсказка внизу. Главное
//! действие — щелчок по строке или Enter; Esc и закрытие окна — отмена без
//! открытия. Тема и язык — из настроек (системные, пока не сохранены); для снимков есть `--screenshot` со
//! сценами на выдуманных браузерах (см. `Shots::from_args`).

use crate::browsers::{Browser, current_env};
use crate::config::PickerEmptyReason;
use anvil_ui::{Icon, Lang, Palette, ThemeChoice, Tone, widgets};
use eframe::egui::{
    self, Align, Align2, CornerRadius, CursorIcon, FontId, Key, Layout, Margin, Rect, RichText,
    Sense, Vec2,
};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::process::ExitCode;

const WIDTH: f32 = 440.0;

/// Плотность строк окна выбора: высоты строк, слот значка и размеры имён.
/// Compact — прежняя геометрия; Large — браузер 80 / подстрока 56 / слот 44,
/// имя браузера 18px, подстрок 16px; правые зоны и ширина окна те же.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RowDensity {
    pub(crate) browser_h: f32,
    pub(crate) subrow_h: f32,
    pub(crate) icon_slot: f32,
    pub(crate) icon_box: f32,
    pub(crate) browser_name_size: f32,
    pub(crate) profile_name_size: f32,
}

const DENSITY_COMPACT: RowDensity = RowDensity {
    browser_h: 65.0,
    subrow_h: 44.0,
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
pub(crate) const SCROLLBAR_RESERVE: f32 = 14.0;
/// Сетка строки по утверждённому макету 12.12: от правого края — слот шеврона
/// 28 (занят по ширине всегда), кнопка маски 32, колонка цифры 20, зазор 4
/// между ними и 8 до текста. Резерв скроллбара — снаружи.
pub(crate) const CHEV_ZONE_W: f32 = 28.0;
pub(crate) const MASK_ZONE_W: f32 = 32.0;
pub(crate) const DIGIT_ZONE_W: f32 = 20.0;
pub(crate) const RAIL_GAP: f32 = 4.0;
#[cfg(test)]
pub(crate) const RIGHT_ZONES_W: f32 =
    SCROLLBAR_RESERVE + CHEV_ZONE_W + RAIL_GAP + MASK_ZONE_W + RAIL_GAP + DIGIT_ZONE_W + 8.0;
/// У строк браузеров и подстрок сетка одна: кнопка маски занимает свою зону
/// и на подстроках (рабочая на профилях, приглушённая на контейнерах),
/// поэтому цифра и шеврон стоят на одних x.
#[cfg(test)]
pub(crate) const BROWSER_RIGHT_ZONES_W: f32 = RIGHT_ZONES_W;
const MAX_WINDOW_H: f32 = 720.0;

/// Строки окна: ключ — русская строка, значение — английская.
const STRINGS: &[(&str, &str)] = &[
    ("Выберите браузер", "Choose a browser"),
    (
        "Выберите браузер — из приложения {}",
        "Choose a browser — from {}",
    ),
    ("Браузеры не найдены", "No browsers found"),
    (
        "Установите браузер и запустите Switcheroo снова.",
        "Install a browser and run Switcheroo again.",
    ),
    (
        "Все браузеры скрыты или удалены",
        "All browsers are hidden or removed",
    ),
    (
        "Покажите скрытый браузер в настройках или обновите список.",
        "Show a hidden browser in Settings or refresh the list.",
    ),
    ("Открыть настройки", "Open Settings"),
    ("Настройки", "Settings"),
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
    (
        "Не применится — правило {} → {}",
        "Will not apply — rule {} → {}",
    ),
    (
        "Браузер открыт, но правило не сохранено",
        "Browser opened, but the rule was not saved",
    ),
    ("Повторить сохранение", "Retry saving"),
    ("Запоминать для этого сайта", "Remember this site"),
    (
        "Ваш выбор будет запомнен для следующих визитов",
        "Your choice will be remembered for future visits",
    ),
    ("Запоминать для этой папки", "Remember this folder"),
    (
        "Ваш выбор будет запомнен для файлов из этой папки и подпапок",
        "Your choice will be remembered for files in this folder and its subfolders",
    ),
    ("Профили", "Profiles"),
    ("клавиша", "key"),
    ("Основной", "Default profile"),
    ("Поиск", "Search"),
    ("Ничего не найдено", "Nothing found"),
    ("Попробуйте другой запрос.", "Try a different search."),
    ("Очистить", "Clear"),
    ("Приватный режим", "Private mode"),
    ("Все клавиши", "All shortcuts"),
    ("Клавиши", "Shortcuts"),
    ("Закрыть помощь", "Close help"),
    ("Открыть приватно в {}", "Open privately in {}"),
    ("Клавиша {} — {}", "Key {} — {}"),
    ("Запущен", "Running"),
    ("Выбор", "Choose"),
    ("Открыть", "Open"),
    ("Открыть по номеру", "Open by number"),
    ("Открыть приватно", "Open privately"),
    ("Копировать ссылку", "Copy link"),
    ("Изменить адрес", "Edit address"),
    ("Введите адрес", "Enter an address"),
    ("Неверный адрес", "Invalid address"),
    (
        "Enter — подтвердить, Esc — отмена",
        "Enter to confirm, Esc to cancel",
    ),
    ("Подтвердить", "Confirm"),
    ("Отмена", "Cancel"),
    ("Закрепить / открепить", "Pin / unpin"),
    ("Закрыть", "Close"),
    ("Показать выбор при открытии", "Show picker on open"),
    ("Перейти к кнопкам", "Move to buttons"),
    ("Esc — закрыть помощь", "Esc closes help"),
    ("Контейнеры", "Containers"),
    ("профиль", "profile"),
    ("профиля", "profiles"),
    ("профилей", "profiles"),
    ("контейнер", "container"),
    ("контейнера", "containers"),
    ("контейнеров", "containers"),
    ("Нужно расширение", "Extension required"),
    (
        "Для открытия ссылки в контейнере нужно расширение «Open external links in a container» — оно обрабатывает ext+container:; без него Firefox такой адрес не откроет.",
        "Opening a link in a container requires the “Open external links in a container” extension — it handles ext+container:; without it Firefox will not open such an address.",
    ),
    (
        "Приватно в контейнере не открывается: приватное окно не поддерживает контейнеры",
        "Cannot open privately in a container: a private window does not support containers",
    ),
    (
        "Приватный контейнер недоступен: приватное окно не поддерживает контейнеры; ссылка не открыта.",
        "Private container unavailable: a private window does not support containers; the link was not opened.",
    ),
    (
        "Приватно не открывается: нет известного флага приватного запуска",
        "Cannot open privately: no known private-launch flag",
    ),
    (
        "Приватный запуск недоступен: нет известного флага приватного запуска для этого браузера; ссылка не открыта. Откройте ссылку обычным выбором строки.",
        "Private launch unavailable: there is no known private-launch flag for this browser; the link was not opened. Open the link with a normal row choice.",
    ),
    (
        "Окно приложения в контейнере недоступно: окно приложения не поддерживает контейнеры; ссылка не открыта.",
        "App window in a container unavailable: an app window does not support containers; the link was not opened.",
    ),
    (
        "Окно приложения недоступно: этот браузер не поддерживает запуск отдельным окном приложения; ссылка не открыта. Откройте ссылку обычным выбором строки.",
        "App window unavailable: this browser does not support opening in a separate app window; the link was not opened. Open the link with a normal row choice.",
    ),
    (
        "Приватно в отдельном окне приложения не открывается: совместный запуск окна приложения с приватным флагом не подтверждён; ссылка не открыта. Чтобы открыть приватно без окна приложения, повторите это действие (Alt+цифра или маску) — браузер откроется приватно обычным окном.",
        "Cannot open privately in a separate app window: combining an app window with a private flag is not confirmed; the link was not opened. To open privately without an app window, repeat this action (Alt+digit or the mask) — the browser will open privately in a normal window.",
    ),
    ("Очищены параметры: {}", "Removed parameters: {}"),
    ("Показана исходная ссылка", "Showing the original link"),
    ("Оригинал", "Original"),
    ("Очищенная", "Cleaned"),
    ("Показать исходную ссылку", "Show the original link"),
    ("Показать очищенную ссылку", "Show the cleaned link"),
    ("Исходная ссылка: {}", "Original link: {}"),
    ("Оригинал: {}", "Original: {}"),
    ("Откроется через Safe Links", "Opens via Safe Links"),
    ("Откроется напрямую", "Opens directly"),
    ("Откроется через оригинал", "Opens via the original link"),
    ("Открыть напрямую", "Open directly"),
    ("Открыть через Safe Links", "Open via Safe Links"),
    ("Открыть оригинал", "Open the original link"),
    ("Оригинал / напрямую", "Original / directly"),
    (
        "Несколько правил совпало одинаково точно — показаны только их варианты",
        "Several rules match equally precisely — showing only their options",
    ),
    (
        "Несколько правил совпало одинаково точно — показаны все браузеры",
        "Several rules match equally precisely — showing all browsers",
    ),
    ("Показать все", "Show all"),
    ("Только совпавшие", "Only the tied rules"),
    (
        "Показаны только совпавшие правила",
        "Showing only tied rules",
    ),
    ("Показаны все браузеры", "Showing all browsers"),
    (
        "Адрес изменится по правилу",
        "The address will be changed by a rule",
    ),
    ("Открыть исходный адрес", "Open the original address"),
    ("После правила: {}", "After the rule: {}"),
];

/// Id поля поиска picker — по нему Ctrl+F/Ctrl+K передают фокус полю.
fn search_id() -> egui::Id {
    egui::Id::new("switcheroo-picker-search")
}

/// Id поля правки адреса picker — по нему F2/карандаш передают фокус полю.
fn url_edit_id() -> egui::Id {
    egui::Id::new("switcheroo-picker-url-edit")
}

/// Ошибка подтверждения правки адреса: пустой текст — «Введите адрес»,
/// остальное негодное — «Неверный адрес» (те же формулировки, что у
/// проверки ссылки в настройках).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UrlEditError {
    Empty,
    Invalid,
}

/// Строгая проверка правки полного URL по существующему http(s) входу
/// (`rules::valid_http_url` — та же проверка, что у IPC кадра): явная
/// схема http/https и непустой хост, текст без пробелов внутри.
/// Внешние пробелы отрезаются; годный результат — обрезанный текст как
/// набран (регистр схемы/пути не трогаем).
fn validate_url_edit(raw: &str) -> Result<String, UrlEditError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(UrlEditError::Empty);
    }
    if crate::rules::valid_http_url(trimmed) {
        Ok(trimmed.to_string())
    } else {
        Err(UrlEditError::Invalid)
    }
}

impl UrlEditError {
    fn message(self, lang: Lang) -> String {
        match self {
            UrlEditError::Empty => text(lang, "Введите адрес").to_string(),
            UrlEditError::Invalid => text(lang, "Неверный адрес").to_string(),
        }
    }
}

pub(crate) fn text(lang: Lang, key: &str) -> &str {
    match lang {
        Lang::Ru => key,
        Lang::En => STRINGS
            .iter()
            .find(|(ru, _)| *ru == key)
            .map_or(key, |(_, en)| en),
    }
}

/// Подпись слота под титулом picker: известный источник входа назван только
/// именем файла exe (полный путь — подсказка по подписи), неизвестный —
/// прежняя подпись без изменений.
fn picker_caption(lang: Lang, source_exe: Option<&str>) -> String {
    match source_exe {
        Some(source) if !source.is_empty() => {
            let file = source.rsplit('\\').next().unwrap_or(source);
            text(lang, "Выберите браузер — из приложения {}").replacen("{}", file, 1)
        }
        _ => text(lang, "Выберите браузер").to_string(),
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

/// Строка «Запоминать для этого сайта» видна, только когда есть браузеры и у ссылки
/// хост из двух и больше меток (localhost и пустой хост не запоминаются; IPv4 — 4 метки).
/// У локального файла та же строка — про папку файла: видна при любом пути с
/// браузерами (в показ с файлом программа приходит только признанной формой
/// гейта `file_link`, так что синтаксический разбор здесь достаточен).
pub(crate) fn remember_visible(url: &str, rows: usize) -> bool {
    if rows == 0 {
        return false;
    }
    if crate::file_link::parse_file_input(url, None).is_some() {
        return true;
    }
    crate::rules::host_of(url)
        .split('.')
        .filter(|label| !label.is_empty())
        .count()
        >= 2
}

/// Папка в превью правила не шире карточки: длинные пути режутся серединой
/// (полная папка — в шапке и в правиле как сохранено). Потолок — по символам.
fn elide_preview_folder(folder: &str) -> String {
    let chars: Vec<char> = folder.chars().collect();
    if chars.len() <= 30 {
        folder.to_string()
    } else {
        format!(
            "{}…{}",
            chars[..15].iter().collect::<String>(),
            chars[chars.len() - 14..].iter().collect::<String>()
        )
    }
}

/// Текст строки индикатора очистки: в очищенном виде — что удалено, в
/// исходном — что показана исходная ссылка.
fn cleaned_indicator_text(lang: Lang, removed: &[String], use_original: bool) -> String {
    if use_original {
        text(lang, "Показана исходная ссылка").to_string()
    } else {
        text(lang, "Очищены параметры: {}").replacen("{}", &removed.join(", "), 1)
    }
}

/// Тексты пустого состояния без доступных браузеров по причине: нет
/// установленных — прежний совет; все скрыты/удалены — про настройки.
/// Поиск без результатов сюда не попадает (там «Ничего не найдено»).
fn empty_state_texts(
    lang: Lang,
    reason: Option<PickerEmptyReason>,
) -> (&'static str, &'static str) {
    match reason {
        Some(PickerEmptyReason::AllHiddenOrRemoved) => (
            text(lang, "Все браузеры скрыты или удалены"),
            text(
                lang,
                "Покажите скрытый браузер в настройках или обновите список.",
            ),
        ),
        _ => (
            text(lang, "Браузеры не найдены"),
            text(lang, "Установите браузер и запустите Switcheroo снова."),
        ),
    }
}

/// Высоты зон окна выбора (css px), направление A: сумма зон + список = высота
/// окна ровно, без пустого зазора. Шапка без поиска (поле 14 + титул + зазор 4 +
/// подпись + зазор 12) и с поиском (поле вместо подписи) замерены по снимкам и
/// подправлены после первого прохода (см. отчёт picker-redesign-impl).
const HEADER_H: f32 = 81.0;
const HEADER_H_SEARCH: f32 = 94.0;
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
const REMEMBER_ZONE_H: f32 = 102.0;
/// Строка предпросмотра правила: зазор 4 + строка 16.
const PREVIEW_ZONE_H: f32 = 20.0;
/// Предупреждение о побеждающем существующем правиле под превью: зазор 2 +
/// две строки по 16 (длинное предупреждение переносится в карточке; окно
/// следует за высотой точно так же, как за превью).
const WARNING_ZONE_H: f32 = 34.0;
/// Строка ошибки подтверждения правки адреса под полем: зазор 2 + строка
/// текста 16. Окно вырастает на неё, пока ошибка показана, и возвращается
/// при подтверждении/отмене правки.
const URL_EDIT_ERROR_H: f32 = 18.0;
/// Строка индикатора очистки трекинг-параметров под шапкой: зазор 4 +
/// строка 20 (подпись и текстовое действие переключения на оригинал);
/// видна, только когда очистка действительно что-то удалила.
const CLEANED_ZONE_H: f32 = 24.0;
/// Строка ничьей правил под подписью группы: зазор 4 + строка 20
/// (объяснение и текстовое действие «Показать все»/«Только совпавшие»);
/// видна, только когда активна ничья разных целей при спрашивающей
/// настройке и список отфильтрован до соперничающих вариантов (или
/// развёрнут пользователем обратно ко всем — действие переключает).
/// Одна строка — короткое объяснение, «·» и действие (суд 96707e1:
/// длинная строка у кромки резалась многоточием посреди слова);
/// длинная локаль переносится целиком, действие — отдельной строкой
/// справа с полем 8 (высота по `tie_zone_height`).
const TIE_ZONE_H: f32 = 24.0;
/// Потолок суммарной длины короткого объяснения с разделителем и
/// действием в одну строку (символы, точки окна 440 при 12,5pt):
/// обе локали и оба режима нынешних текстов влезают с запасом.
const TIE_LINE_MAX_CHARS: usize = 56;
/// Символов объяснения на строку в переносе длинной локали (оценка
/// высоты без painter: окно скорее выше на строку, чем режет текст).
const TIE_WRAP_CHARS: f32 = 48.0;
/// Высота одной перенесённой строки объяснения (12,5pt с запасом).
const TIE_WRAP_LINE_H: f32 = 16.0;
/// Выдуманный текст отказа сохранения для снимков `--save-error` и сцены
/// `save-error` (только демо-окно; реальный файл снимками не трогается).
pub(crate) const SHOT_SAVE_ERROR: &str = "The system cannot find the path specified. (os error 3)";
/// Нижняя строка подсказок: одна строка 28 px с полями 8 сверху и 4 снизу.
const HINT_ZONE_H: f32 = 40.0;
/// Нижнее поле кадра под подсказками (то же, что поля окна 14).
const BOTTOM_MARGIN_H: f32 = 14.0;
/// Пустое состояние набора (иконка + заголовок + заметка с полями).
const EMPTY_STATE_H: f32 = 135.0;
/// Кнопка «Открыть настройки» в пустом состоянии без доступных браузеров:
/// зазор 12 под заметкой + кнопка набора высотой 30.
const EMPTY_SETTINGS_ZONE_H: f32 = 42.0;
/// Внутреннее поле от низа кнопки настроек до нижней кромки групповой
/// поверхности в пустом состоянии. Гарантируется замером реально
/// отрендеренного низа контента (`empty_needed_height`): константные зоны
/// формулы высоты расходятся с фактическими высотой шапки/empty-state
/// на единицы точек, и без замера кнопка у кромки или ниже её.
const EMPTY_BOTTOM_PAD: f32 = 14.0;

/// Нужная высота окна пустого состояния от реального низа контента:
/// низ кнопки, внутреннее поле `EMPTY_BOTTOM_PAD` до кромки поверхности
/// и нижнее поле кадра. Абсолютная величина (курсор от верха окна), поэтому
/// не зависит от текущей высоты и не колеблется после ресайза.
fn empty_needed_height(content_bottom: f32) -> f32 {
    content_bottom + EMPTY_BOTTOM_PAD + BOTTOM_MARGIN_H
}

/// Высота зоны списка по первым 8 видимым выборам: строки по плотности,
/// зазоры 2 внутри группы / 8 между браузерами, панель группы: зазор 8 +
/// отступ панели 6 сверху (браузер→первая подстрока) и 6 снизу
/// (последняя подстрока→следующий браузер); список выше 8 — прокрутка.
fn list_zone_height(kinds: &[crate::profiles::ChoiceKind], density: RowDensity) -> f32 {
    use crate::profiles::ChoiceKind;
    let mut h = 0.0;
    let mut prev: Option<ChoiceKind> = None;
    for (i, kind) in kinds.iter().take(8).enumerate() {
        if i > 0 {
            h += match (prev, kind) {
                (Some(ChoiceKind::Browser), k) if *k != ChoiceKind::Browser => {
                    LIST_GAP_GROUP + PANEL_PAD
                }
                (Some(k), ChoiceKind::Browser) if k != ChoiceKind::Browser => {
                    PANEL_PAD + LIST_GAP_GROUP
                }
                (_, ChoiceKind::Browser) => LIST_GAP_GROUP,
                _ => LIST_GAP_INNER,
            };
        }
        h += match kind {
            ChoiceKind::Browser => density.browser_h,
            _ => density.subrow_h,
        };
        prev = Some(*kind);
    }
    // Панель закончилась внутри среза — её нижний отступ входит в высоту.
    if kinds.len() <= 8 && matches!(prev, Some(k) if k != ChoiceKind::Browser) {
        h += PANEL_PAD;
    }
    h
}

/// Отступ панели группы сверху/снизу (Margin::symmetric(10, 6) в модуле).
const PANEL_PAD: f32 = 6.0;

/// Цифра видимого порядка строки (только первые 9, плоский отфильтрованный список).
fn visible_digit(position: usize) -> Option<usize> {
    (1..=9).contains(&(position + 1)).then_some(position + 1)
}

/// Высота окна по видимым выборам: браузер 44, подстрока 36, зазоры групп 2/8
/// (`list_zone_height`); список выше 8 строк уходит в прокрутку (окно — по 8).
/// Видимая строка запоминания добавляет `REMEMBER_ZONE_H` всегда; отмеченная —
/// ещё `PREVIEW_ZONE_H`; подсказки — две строки чипов (`HINT_ZONE_H`), язык на
/// высоту не влияет. Поиск занимает слот подписи: шапка `HEADER_H_SEARCH`
/// вместо `HEADER_H`. Пустой показ без поиска (нет доступных браузеров) —
/// шапка + empty-state + кнопка настроек + поле.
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
        return HEADER_H + EMPTY_STATE_H + EMPTY_SETTINGS_ZONE_H + BOTTOM_MARGIN_H;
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

/// Один соперничающий вариант ничьей правил: браузер списка picker и
/// профиль/контейнер его правила (`None` — правило без профиля, вариант
/// целиком браузерный; его подстроки при раскрытии тоже варианты).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TieTarget {
    /// Индекс браузера в списке picker этого показа.
    pub browser: usize,
    /// Профиль правила; `None` — строка браузера целиком.
    pub profile: Option<String>,
    /// Контейнер правила при заданном профиле.
    pub container: Option<String>,
    /// Вариант запускается отдельным окном приложения при подтверждении
    /// точно этого выбора (пересечение ничьи с окном приложения #9):
    /// флаг правила без «Не открывать» и без контейнера в профиле —
    /// как предвыбор окна приложения у `main::app_preselect_for`;
    /// неподдерживаемый браузер по-прежнему отсекает гейт подтверждения.
    pub app_window: bool,
}

impl TieTarget {
    /// Видимый выбор принадлежит этому варианту: строка браузера — родитель
    /// любого варианта своего браузера; подстрока профиля — при том же
    /// профиле (контейнеры этого профиля при правиле без контейнера —
    /// его же группа); подстрока контейнера при заданном контейнере
    /// правила — только он сам. Одинаковый профиль/контейнер у нескольких
    /// правил даёт один вариант ещё на входе (дедуп в
    /// `rules::RuleResolution::Tie`), а здесь строки не повторяются по построению.
    fn matches(&self, choice: &crate::profiles::Choice) -> bool {
        if choice.browser != self.browser {
            return false;
        }
        if choice.kind == crate::profiles::ChoiceKind::Browser {
            return true;
        }
        let Some(pid) = &self.profile else {
            return true;
        };
        if choice.profile.as_deref() != Some(pid.as_str()) {
            return false;
        }
        if choice.kind == crate::profiles::ChoiceKind::Profile {
            return true;
        }
        match &self.container {
            None => true,
            Some(cid) => choice.container.as_deref() == Some(cid.as_str()),
        }
    }
}

/// Варианты ничьей для показа: единый резолвер (`rules` — общий расчёт
/// ранга) по адресу и источнику этого показа; пусто, когда ничьей нет,
/// спрашивающая настройка выключена (старое поведение по порядку) или
/// ни один соперничающий браузер не виден в списке picker (скрыт,
/// удалён, не найден) — тогда окно показывает всё без фильтра, как раньше.
/// Представители ничьи уже без дублей по цели; недоступный профиль
/// правила вариантом не становится, но его строка браузера остаётся
/// родителем варианта и видна фильтрации.
pub(crate) fn tie_target_keys(
    browsers: &[Browser],
    config: &crate::config::Settings,
    url: &str,
    source_exe: Option<&str>,
) -> Vec<TieTarget> {
    if !config.ask_on_rule_tie {
        return Vec::new();
    }
    let resolution = crate::rules::resolution_for_url_source(url, &config.rules, source_exe);
    let mut keys: Vec<TieTarget> = Vec::new();
    for hit in resolution.tied_rules() {
        let Some(browser) = browsers
            .iter()
            .position(|b| crate::browsers::normalize_exe(&b.exe) == hit.rule.target)
        else {
            continue;
        };
        let key = TieTarget {
            browser,
            profile: hit.rule.profile.as_ref().map(|p| p.profile.clone()),
            container: hit.rule.profile.as_ref().and_then(|p| p.container.clone()),
            app_window: hit.rule.app_window
                && hit.rule.action != crate::rules::RuleAction::DoNothing
                && hit
                    .rule
                    .profile
                    .as_ref()
                    .is_none_or(|pr| pr.container.is_none()),
        };
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys
}

/// Индексы выборов, принадлежащих хотя бы одному варианту ничьи.
pub(crate) fn tie_filtered_indices(
    choices: &[crate::profiles::Choice],
    keys: &[TieTarget],
) -> Vec<usize> {
    choices
        .iter()
        .enumerate()
        .filter(|(_, choice)| keys.iter().any(|key| key.matches(choice)))
        .map(|(idx, _)| idx)
        .collect()
}

/// Тексты строки ничьи: короткое объяснение видимой строки (целиком в
/// одну строку с действием обеими локалями), подпись действия и полный
/// текст причины для подсказки по строке (прежняя длинная формулировка
/// «Несколько правил совпало одинаково точно — …» из 96707e1 целиком
/// ушла в подсказку, а не режется посреди слова на экране).
pub(crate) fn tie_banner_texts(
    lang: Lang,
    show_all: bool,
) -> (&'static str, &'static str, &'static str) {
    if show_all {
        (
            text(lang, "Показаны все браузеры"),
            text(lang, "Только совпавшие"),
            text(
                lang,
                "Несколько правил совпало одинаково точно — показаны все браузеры",
            ),
        )
    } else {
        (
            text(lang, "Показаны только совпавшие правила"),
            text(lang, "Показать все"),
            text(
                lang,
                "Несколько правил совпало одинаково точно — показаны только их варианты",
            ),
        )
    }
}

/// Высота зоны строки ничьи по текстам: одна строка (`TIE_ZONE_H`), пока
/// объяснение с «·» и действием влезает в `TIE_LINE_MAX_CHARS`; длиннее —
/// перенос объяснения целиком (`TIE_WRAP_CHARS` на строку) плюс строка
/// действия 20 (прежняя строка 20 зоны 24 минус зазор 4).
pub(crate) fn tie_zone_height(explain: &str, action: &str) -> f32 {
    let total = explain.chars().count() + 3 + action.chars().count();
    if total <= TIE_LINE_MAX_CHARS {
        TIE_ZONE_H
    } else {
        4.0 + 20.0 + (explain.chars().count() as f32 / TIE_WRAP_CHARS).ceil() * TIE_WRAP_LINE_H
    }
}

/// Демо-варианты сцены `tie`: профиль Default у первого демо-браузера и
/// второй браузер целиком — фильтр показывает строку и подстроку первого
/// и строку третьего, остальные демо-браузеры скрыты до «Показать все».
pub(crate) fn tie_demo_keys() -> Vec<TieTarget> {
    vec![
        TieTarget {
            browser: 0,
            profile: Some("Default".to_string()),
            container: None,
            app_window: false,
        },
        TieTarget {
            browser: 2,
            profile: None,
            container: None,
            app_window: false,
        },
    ]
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

/// Выдуманная корпоративная ссылка сцены `wrapped`: настоящий адрес внутри
/// — тот же демо-`example.com`, что у остальных сцен снимков.
#[allow(dead_code)] // демо-фикстура тестов обёрток; сцена wrapped использует DEMO_WRAPPED_LONG_URL
pub(crate) const DEMO_WRAPPED_URL: &str = "https://nam04.safelinks.protection.outlook.com/?url=https%3A%2F%2Fexample.com%2Fsome%2Flong%2Fpath%3Fquery%3D1&data=demo";

/// Сцена `wrapped` одновременно: источник входа, длинный внутренний адрес,
/// обёртка Safe Links и трекинг-метка внутри (очистка включена сценой).
pub(crate) const DEMO_WRAPPED_LONG_URL: &str = "https://nam04.safelinks.protection.outlook.com/?url=https%3A%2F%2Fexample.com%2Fsome%2Flong%2Fpath%2Fwith%2Fmore%2Fsegments%3Fquery%3D1%26utm_source%3Ddemo%26id%3D42&data=demo";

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
    // Замер по снимку: заголовок + строки по 16 + кнопки ≈ 126px на 2 строки;
    // прежняя формула (168+24*строки) оставляла ~50px мёртвого низа в блоке.
    (120.0 + lines * 16.0).max(152.0)
}

/// Высота блока ошибки сохранения запомненного правила: та же геометрия,
/// что у блока ошибки запуска (заголовок + моно-текст + кнопки).
fn save_error_block_height(message: &str) -> f32 {
    error_block_height("", message)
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
    EmptyHidden,
    SearchEmpty,
    Error,
    Settings,
    Search,
    Help,
    HelpSmall,
    HelpMin,
    /// Браузер уже открыт успешно, но запись запомненного правила отказала:
    /// блок ошибки сохранения с повтором только сохранения и закрытием без
    /// повторного запуска.
    SaveError,
    /// Отмеченное запоминание, но существующее точное правило реально
    /// побеждает новое: предупреждение в карточке запоминания.
    RememberWarning,
    /// Правка полного адреса: поле вместо титула, под ним ошибка
    /// подтверждения негодного черновика.
    UrlEdit,
    /// Очистка трекинг-параметров применилась: строка индикатора под шапкой
    /// с удалёнными именами и доступом к исходной ссылке (только снимок).
    Cleaned,
    /// Корпоративная ссылка Safe Links: шапка показывает настоящий адрес,
    /// рядом с подписью — режим запуска «Откроется через Safe Links».
    Wrapped,
    /// Ничья правил разных целей: список отфильтрован до соперничающих
    /// вариантов, строка объяснения с действием «Показать все».
    Tie,
    /// Локальный файл: имя файла и папка в шапке, карточка запоминания
    /// папки, без карандаша правки и индикаторов очистки/обёртки.
    LocalFile,
    /// Очень длинный адрес: хост и хвост пути режутся по ширине строки
    /// раньше правого кластера шапки (карандаш и шестерёнка на месте).
    LongLink,
}

impl Scene {
    fn parse(s: &str) -> Scene {
        match s {
            "empty" => Scene::Empty,
            "empty-hidden" => Scene::EmptyHidden,
            "search-empty" => Scene::SearchEmpty,
            "error" => Scene::Error,
            "settings" => Scene::Settings,
            "search" => Scene::Search,
            "collapsed" => Scene::Collapsed,
            "help" => Scene::Help,
            "help-small" => Scene::HelpSmall,
            "help-min" => Scene::HelpMin,
            "save-error" => Scene::SaveError,
            "remember-warning" => Scene::RememberWarning,
            "url-edit" => Scene::UrlEdit,
            "cleaned" => Scene::Cleaned,
            "wrapped" => Scene::Wrapped,
            "tie" => Scene::Tie,
            "local-file" => Scene::LocalFile,
            "long-link" => Scene::LongLink,
            _ => Scene::List,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Scene::List => "list",
            Scene::Collapsed => "collapsed",
            Scene::Empty => "empty",
            Scene::EmptyHidden => "empty-hidden",
            Scene::SearchEmpty => "search-empty",
            Scene::Error => "error",
            Scene::Settings => "settings",
            Scene::Search => "search",
            Scene::Help => "help",
            Scene::HelpSmall => "help-small",
            Scene::HelpMin => "help-min",
            Scene::SaveError => "save-error",
            Scene::RememberWarning => "remember-warning",
            Scene::UrlEdit => "url-edit",
            Scene::Cleaned => "cleaned",
            Scene::Wrapped => "wrapped",
            Scene::Tie => "tie",
            Scene::LocalFile => "local-file",
            Scene::LongLink => "long-link",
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
    /// Начальная вкладка сцены настроек: 0 — браузеры, 1 — правила,
    /// 2 — настройки.
    pub(crate) tab: usize,
    /// Открытый диалог сцены настроек: 0 — нет, 1 — редактор браузера, 2 — редактор правила, 3 — «О программе».
    pub(crate) dialog: u8,
    /// Доля прокрутки тела сцены настроек снимков (`--scroll-frac 0..1`,
    /// `--scroll-bottom` — доля 1): 0 — верх вкладки; доля подбирается так,
    /// чтобы нужная группа (например, «Горячая клавиша») попала в кадр
    /// целиком по частям. Только снимки, на вид не влияет.
    pub(crate) scroll_frac: f32,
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
    /// `--save-error`: снимок окна настроек с выдуманной ошибкой сохранения
    /// (только сцена настроек; picker ошибку показывает сценой `save-error`).
    pub(crate) save_error: bool,
    /// `--test-details`: снимок настроек с раскрытыми подробностями проверки
    /// ссылки (только сцена настроек, вкладка «Правила»).
    pub(crate) test_details: bool,
    /// `--journal-empty`: снимок настроек с пустым журналом открытий
    /// (только сцена настроек; без флага группа показывает демо-записи).
    pub(crate) journal_empty: bool,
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
    /// [--scene list|collapsed|empty|empty-hidden|search-empty|error|settings|search|help|help-small|help-min|save-error|remember-warning|url-edit|cleaned|wrapped|tie|local-file] [--tab browsers|rules|program] [--scroll-bottom] [--scroll-frac 0..1] [--min-height] [--height N] [--journal-empty]
    /// [--dialog editor|rule|about|rule-protocol|rule-nothing|rule-custom] [--remember] [--favicon] [--test-details] [--scale 1.0|1.25|1.5]
    /// [--density large|compact]`.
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
            // Секции этапа после правила (#13): протокол с заменой и живым
            // тестом, «Не открывать» с недоступным этапом, свой протокол с
            // ошибкой валидации — все выдуманные демо-данные сцен.
            Some("rule-protocol") => 4,
            Some("rule-nothing") => 5,
            Some("rule-custom") => 6,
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
        // Доля прокрутки сцены настроек: `--scroll-bottom` — прежний синоним
        // доли 1; `--scroll-frac` вне 0..1 и мусор — 0 (верх вкладки).
        let scroll_frac = if args.iter().skip(1).any(|a| a == "--scroll-bottom") {
            1.0
        } else {
            value("--scroll-frac")
                .and_then(|v| v.parse::<f32>().ok())
                .filter(|f| f.is_finite() && (0.0..=1.0).contains(f))
                .unwrap_or(0.0)
        };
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
                    scroll_frac,
                });
            }
        }
        // Высота снимков — по формуле зон (язык на высоту не влияет: подсказки
        // двумя фиксированными строками); --remember добавляет предпросмотр.
        // Базовый размер — в точках при 100%; ниже умножается на масштаб:
        // снимковое окно создаётся при факторе 1.0 (см. `accent::builder_size`).
        let remember_shot = args.iter().skip(1).any(|a| a == "--remember");
        let favicon_shot = args.iter().skip(1).any(|a| a == "--favicon");
        let save_error_shot = args.iter().skip(1).any(|a| a == "--save-error");
        let test_details_shot = args.iter().skip(1).any(|a| a == "--test-details");
        let journal_empty_shot = args.iter().skip(1).any(|a| a == "--journal-empty");
        // Высота сцены настроек (`--height N`, в пределах окна настроек):
        // без флага — прежняя логика сцены (420 / максимум программной).
        let height_arg = value("--height")
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|h| h.is_finite());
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
            Scene::Empty | Scene::EmptyHidden => {
                [width, choices_height(&[], false, false, false, density)]
            }
            // Поиск без результатов: пустой фильтр при видимом поиске и строке
            // запоминания (демо-ссылка с хостом из двух меток, браузеры есть).
            Scene::SearchEmpty => [
                width,
                choices_height(&[], true, remember_shot, true, density),
            ],
            // Демо-ссылка снимков — example.com: строка запоминания видима, Example развёрнут.
            Scene::List | Scene::Help | Scene::Wrapped | Scene::LocalFile | Scene::LongLink => {
                [width, shots_list_h]
            }
            Scene::HelpSmall => [width, 240.0],
            // Минимальная высота окна выбора (180, как в `run_picker`).
            Scene::HelpMin => [width, 180.0],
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
            // Браузер открыт и отмечено запоминание: превью + блок ошибки
            // сохранения (минимум 152, как блок ошибки запуска).
            Scene::SaveError => [
                width,
                choices_height(&demo_choices(), true, true, false, density) + 152.0,
            ],
            // Превью правила + строка предупреждения в карточке.
            Scene::RememberWarning => [
                width,
                choices_height(&demo_choices(), true, true, false, density) + WARNING_ZONE_H,
            ],
            // Поле правки адреса + строка ошибки подтверждения под ним.
            Scene::UrlEdit => [width, shots_list_h + URL_EDIT_ERROR_H],
            // Как список, плюс строка индикатора очистки под шапкой.
            Scene::Cleaned => [width, shots_list_h + CLEANED_ZONE_H],
            // Только соперничающие демо-варианты плюс строка ничьей под подписью.
            Scene::Tie => {
                let demo = demo_choices();
                let kept: Vec<crate::profiles::Choice> =
                    tie_filtered_indices(&demo, &tie_demo_keys())
                        .into_iter()
                        .map(|i| demo[i].clone())
                        .collect();
                [
                    width,
                    choices_height(&kept, true, remember_shot, false, density) + TIE_ZONE_H,
                ]
            }
            // Снимок программной вкладки — высотой окна в максимуме: иначе
            // секция «Данные» уезжает под сгиб прокрутки и в снимок не попадает.
            Scene::Settings => [
                WIDTH,
                if let Some(h) = height_arg {
                    h.clamp(
                        crate::config::WINDOW_MIN_HEIGHT,
                        crate::config::WINDOW_MAX_HEIGHT,
                    )
                } else if args.iter().skip(1).any(|a| a == "--min-height") {
                    // Снимок на минимальной высоте окна (программная вкладка,
                    // вкладка правил и редакторы): диалог/группа видны только
                    // частями по прокрутке — проверка, что ничего не обрезано жёстко.
                    crate::config::WINDOW_MIN_HEIGHT
                } else if tab == 2 || test_details_shot {
                    // Программная вкладка и подробности проверки — высотой
                    // окна в максимуме, иначе низ группы уходит под сгиб.
                    crate::config::WINDOW_MAX_HEIGHT
                } else {
                    420.0
                },
            ],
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
            save_error: save_error_shot,
            test_details: test_details_shot,
            journal_empty: journal_empty_shot,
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

/// Подготовленный адрес показа: единый путь подготовки URL для всех входов
/// (CLI-маршрут main, принятое по IPC сообщение, тестер настроек, повтор
/// после настроек). Порядок один: известная обёртка сначала распутывается
/// локально (`link_unwrap`: Safe Links/Facebook, вложенность — в пределах
/// модуля), трекинг-параметры чистятся уже из настоящего внутреннего адреса
/// (`url_clean`), резолвер решает по очищенному внутреннему адресу с
/// источником входа. По умолчанию запускается исходная обёртка побайтно
/// (корпоративная цепочка с Safe Links — всегда, даже при вложении и
/// включённой очистке; прямо на настоящий адрес — только явной настройкой
/// или явным переключением в picker, Ctrl+O). `cleaned` — пара
/// очищенного/до-очистного внутреннего адреса (переключатель «Оригинал»
/// #3); `wrapper_raw` — входной адрес целиком побайтно; `open_wrapper` —
/// политика запуска по умолчанию из настроек распаковки.
#[derive(Debug, Clone)]
pub(crate) struct PreparedUrl {
    /// Пара внутреннего адреса: `url` — очищенный, `original` — до очистки.
    pub cleaned: crate::url_clean::CleanedUrl,
    /// Распознанная цепочка обёрток от внешнего слоя к внутреннему.
    pub wrapped: Option<crate::link_unwrap::Unwrapped>,
    /// Входной адрес целиком побайтно (исходная обёртка, когда распознана).
    pub wrapper_raw: String,
    /// По умолчанию открывать исходную обёртку, а не настоящий адрес:
    /// корпоративная цепочка с Outlook Safe Links при выключенном прямом
    /// переходе; Facebook-only — сразу настоящий.
    pub open_wrapper: bool,
    pub source_exe: Option<String>,
    pub force_picker: bool,
    /// Этап после выбора правила (`url_rewrite`): http-адрес запуска после
    /// замены совпавшего правила. Ставит вызывающий (маршрут main, приём
    /// по IPC) после резолвера; `prepare` сам этап не применяет — правило
    /// выбирается по `cleaned`, этап идёт после выбора. Заданный этап
    /// старше политики обёртки и переключателя очистки при запуске;
    /// правка F2 и переключения в окне его снимают (явный выбор в окне
    /// побеждает). Протокольный этап сюда не кладётся: окно выбора
    /// запускает только браузеры, протокол открывается прямым путём.
    pub staged_launch: Option<String>,
    /// Локальный файл этого показа (`Some` — вход признан файлом гейтом
    /// `file_link` при включённой настройке): распаковка и очистка к нему
    /// не применялись, `cleaned` держит собранный/входной `file://`-адрес,
    /// правила — папок, а не доменов; правка адреса (F2) отключена.
    pub file: Option<crate::file_link::FileLink>,
}

impl PreparedUrl {
    /// Единая подготовка сырого адреса входа с настройками показа:
    /// распаковка обёртки ПЕРЕД очисткой, очистка — только внутреннего
    /// адреса. Источник нормализуется тем же `source_app`, что относит
    /// его резолвер.
    pub fn prepare(
        raw: &str,
        config: &crate::config::Settings,
        source_exe: Option<String>,
        force_picker: bool,
    ) -> Self {
        // Локальный файл — первым: признанный гейтом `file_link` (настройка
        // включена, файл существует) вход обёрток и очистки не проходит —
        // Safe Links и трекинг-параметры к файлам не применяются; адрес
        // запуска — собранный `file://` голого пути либо вход побайтно.
        let file = if config.local_files {
            let cwd = std::env::current_dir().ok();
            match crate::file_link::gate(raw, true, cwd.as_deref()) {
                crate::file_link::FileGate::Ready(link) => Some(link),
                _ => None,
            }
        } else {
            None
        };
        if let Some(link) = &file {
            let launch = link.launch_url.clone();
            return PreparedUrl {
                cleaned: crate::url_clean::CleanedUrl {
                    url: launch.clone(),
                    original: launch.clone(),
                    removed: Vec::new(),
                    signed: false,
                },
                wrapped: None,
                wrapper_raw: launch,
                open_wrapper: false,
                source_exe: source_exe
                    .as_deref()
                    .and_then(crate::source_app::clean_source_exe),
                force_picker,
                staged_launch: None,
                file: Some(link.clone()),
            };
        }
        let resolved = crate::link_unwrap::ResolvedLink::resolve(
            raw,
            config.unwrap_known_links,
            config.open_safelinks_directly,
        );
        let cleaned =
            crate::url_clean::clean_if_enabled(&resolved.effective, config.clean_tracking);
        PreparedUrl {
            cleaned,
            wrapped: resolved.wrapped,
            wrapper_raw: raw.to_string(),
            open_wrapper: resolved.open_original,
            source_exe: source_exe
                .as_deref()
                .and_then(crate::source_app::clean_source_exe),
            force_picker,
            staged_launch: None,
            file: None,
        }
    }

    /// Сообщение входа до подготовки (IPC-канал или исход тестера):
    /// тот же `prepare` с контекстом сообщения.
    pub fn from_message(message: &crate::ipc::Incoming, config: &crate::config::Settings) -> Self {
        Self::prepare(
            &message.url,
            config,
            message.source_exe.clone(),
            message.force_picker,
        )
    }

    /// Адрес запуска по политике по умолчанию (без пользовательских
    /// переключений показа): исходная обёртка побайтно, когда открыта
    /// обёртка, иначе очищенный настоящий адрес.
    pub fn launch_url(&self) -> &str {
        if let Some(staged) = &self.staged_launch {
            staged
        } else if self.open_wrapper && self.wrapped.is_some() {
            &self.wrapper_raw
        } else {
            &self.cleaned.url
        }
    }

    /// Есть ли в цепочке слой Outlook Safe Links.
    pub fn wrapped_outlook(&self) -> bool {
        self.wrapped.as_ref().is_some_and(|w| w.contains_outlook())
    }
}

/// Цель правила с включённым окном приложения, предвыбранная в этом показе:
/// браузер правила и его профиль из правила (`None` — строка браузера).
/// Подтверждение выбора, совпадающего с целью, запускается отдельным окном
/// приложения; любой другой выбор — обычным путём этого выбора.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AppPreselect {
    pub browser: usize,
    pub profile: Option<crate::rules::ProfileRef>,
}

impl AppPreselect {
    /// Совпадает ли выбор picker с целью окна приложения правила: тот же
    /// браузер и — при профиле правила — тот же профиль/контейнер выбора;
    /// без профиля правила окну приложения соответствует только строка
    /// браузера (подстрока чужого профиля — обычный запуск этого выбора).
    pub fn matches(&self, choice: &crate::profiles::Choice) -> bool {
        if choice.browser != self.browser {
            return false;
        }
        match &self.profile {
            None => choice.kind == crate::profiles::ChoiceKind::Browser,
            Some(pr) => {
                choice.profile.as_deref() == Some(pr.profile.as_str())
                    && choice.container == pr.container
            }
        }
    }
}

/// Совпадение выборов picker по составу (браузер, род, профиль, контейнер) —
/// для отказа сочетания app+приватность и его явного повтора: смена строки
/// выбора тем же браузером повтором не считается.
fn same_choice(a: &crate::profiles::Choice, b: &crate::profiles::Choice) -> bool {
    a.browser == b.browser
        && a.kind == b.kind
        && a.profile == b.profile
        && a.container == b.container
}

struct PickerApp {
    /// Внутренний адрес запуска по умолчанию: очищенный настоящий адрес
    /// распутанной цепочки (или сам вход без обёртки). Оригинал до очистки
    /// внутреннего — `original_url`; исходная обёртка побайтно — `wrapper_url`.
    url: String,
    /// Внутренний адрес до очистки; `Some`, только когда очистка что-то
    /// удалила (индикатор «Оригинал» #3 — по этому признаку).
    original_url: Option<String>,
    /// Имена удалённых трекинг-параметров в порядке следования в адресе.
    removed_params: Vec<String>,
    /// Пользователь переключился на до-очистный внутренний адрес: он
    /// запускается и копируется, шапка показывает его путь; строка
    /// индикатора остаётся на месте.
    use_original: bool,
    /// Исходная обёртка целиком побайтно, когда вход распознан
    /// (`link_unwrap`); доступна переключением запуска и подсказкой у шапки.
    wrapper_url: Option<String>,
    /// В цепочке есть слой Outlook Safe Links (подпись режима запуска).
    wrapped_outlook: bool,
    /// Открывать исходную обёртку, а не настоящий адрес: по умолчанию —
    /// политика настроек для корпоративных ссылок; переключение здесь
    /// (подпись у шапки или Ctrl+O) — только текущий показ. Прямо на
    /// настоящий адрес уходят только явной настройкой/переключением.
    open_wrapper: bool,
    /// Http-результат этапа правила (`PreparedUrl::staged_launch`):
    /// запуск идёт по нему вместо обёртки/очищенного переключателя,
    /// пока пользователь явным действием в окне (подпись режима, Ctrl+O,
    /// переключатель «Оригинал», подтверждение F2) этап не снимет.
    staged_launch: Option<String>,
    /// Исходное приложение этого показа (нормализованный exe переднего окна
    /// при входе; оценка, заголовки не хранятся); `None` — неизвестно.
    /// Подпись слота называет его именем файла, резолвер — тем же единым
    /// путём, что CLI и IPC.
    source_exe: Option<String>,
    /// Контекст #5: при `true` (Shift у отправителя) принятый по правилу
    /// адрес не запускается напрямую, а показывает окно с предвыбором
    /// (см. `apply_incoming_message`).
    force_picker: bool,
    /// Откуда адрес текущего показа для журнала решений (#14): первичный
    /// маршрут задаёт свой источник, принятый по IPC адрес перекрывает
    /// его на `ipc` целиком (как контекст source/Shift).
    journal_origin: crate::journal::Source,
    /// Цель правила с окном приложения в этом показе (`None` — запуск
    /// целиком обычный). Задаётся маршрутом предвыбора («Показать выбор»,
    /// Shift поверх прямого правила, принятый по IPC адрес) только для
    /// поддерживаемой комбинации; при замене адреса целиком заменяется.
    app_preselect: Option<AppPreselect>,
    /// Выбор, которому уже показали отказ сочетания «окно приложения +
    /// приватность» в этом показе: явный повтор приватного действия по нему
    /// (кнопка «Повторить», Alt+цифра, маска) открывает приватно без окна
    /// приложения. Сбрасывается сменой адреса, обычным запуском и отказом
    /// от попытки («Выбрать другой»).
    app_privacy_declined: Option<crate::profiles::Choice>,
    browsers: Vec<Browser>,
    /// Полный список на момент показа (включая скрытые из окна выбора,
    /// без удалённых): явная цель принятого по IPC адреса — правило или
    /// запасной браузер — ищется в нём целиком, как полный список
    /// первичного запуска; строки показа строятся только по `browsers`.
    all_browsers: Vec<Browser>,
    choices: Vec<crate::profiles::Choice>,
    discovered: std::collections::HashMap<String, crate::profiles::Discovered>,
    selected: usize,
    lang: Lang,
    /// Ошибка запуска: имя браузера и текст ошибки из ОС.
    error: Option<(String, String)>,
    /// Показанный блок ошибки — отказ приватного гейта (контейнер или нет
    /// известного флага): «Повторить» повторяет приватную попытку и снова
    /// показывает отказ, а не запускает обычным способом молча. Ошибки
    /// самого запуска флаг не ставят (прежний «Повторить»).
    error_retry_privacy: bool,
    /// Выбор двигали клавишами: выбранную строку нужно прокрутить в экран.
    pending_scroll: bool,
    shots: Option<Shots>,
    icons: crate::exe_icons::IconCache,
    /// Кэш картинок профилей Chromium (аватар по идентичности, один декод за запуск).
    avatars: crate::profile_icons::AvatarCache,
    config: crate::config::Settings,
    /// Локальный файл показа (см. `PreparedUrl::file`): `Some` — папка
    /// правила вместо хоста, правка адреса и очистка недоступны, MRU по
    /// пустому хосту молчит сам. Заменяется целиком с адресом по IPC.
    file_link: Option<crate::file_link::FileLink>,
    remember: bool,
    remember_visible_flag: bool,
    /// Сессионная развёрнутость: picker всегда стартует свёрнутым (решение владельца 10.12.2026),
    /// кроме развёрнутости под предвыбор профиля/контейнера правила «Показать выбор».
    expanded_browsers: std::collections::HashSet<String>,
    expanded_profiles: std::collections::HashSet<String>,
    /// Запущен ли браузер (один снимок процессов на показ; принятый по IPC
    /// адрес освежает снимок на новый запрос тем же решением, что первичный
    /// запуск); кадр не переснимает.
    running: Vec<bool>,
    /// Закреплено поверх всех окон (F1); только сессия показа, старт — не закреплено.
    pinned: bool,
    /// Окно D3D (только Windows): размер и закрепление идут прямыми вызовами
    /// `crate::d3d::Window` вместо `ViewportCommand`, который оболочка
    /// anvil-d3d игнорирует (кроме Close/Screenshot, те остаются через egui).
    /// Ставится запуском после конструктора; в тестах — `None`.
    #[cfg(windows)]
    window: Option<crate::d3d::Window>,
    /// Текст поиска по видимым выборам; поле видно при `search_active` или непустом тексте.
    search_query: String,
    search_active: bool,
    /// Идёт правка полного URL (карандаш у адреса или F2): вместо шапки —
    /// поле с черновиком. Enter в правке только подтверждает адрес (браузер
    /// не запускает), Esc отменяет только правку; подтверждённый адрес
    /// заменяет `url` целиком — запуск, Ctrl+C, MRU, favicon и превью
    /// правила дальше читают только его. Черновик в `url` не попадает до
    /// подтверждения (или явного запуска кликом, что подтверждает сперва).
    editing_url: bool,
    /// Черновик адреса в поле правки; стартует полным текущим URL.
    url_edit_text: String,
    /// Ошибка последнего подтверждения в правке; поле остаётся открытым
    /// с этим текстом, `url` не тронут.
    url_edit_error: Option<UrlEditError>,
    /// Фокус полю правки ещё не отдан (запросить в кадре отрисовки поля).
    url_edit_focus_pending: bool,
    /// Панель «Все клавиши» открыта; Esc закрывает её и возвращает фокус.
    help_open: bool,
    /// Фокус в панели: 0 — крестик, 1.. — пункты списка (Tab/стрелки).
    help_focus: usize,
    /// Прокрутить список к текущему фокусу в этом кадре (после Tab/стрелок).
    help_scroll_focus: bool,
    /// Id кнопки «Все клавиши» (возврат фокуса после Esc).
    help_button_id: Option<egui::Id>,
    /// MRU по хосту: состояние для отметки успешного запуска и порядка;
    /// снимки держат пустое (детерминированы, файл не читается и не пишется).
    mru: crate::mru::MruState,
    /// Порядок/предвыбор MRU активны на текущий адрес (нет предвыбора правила).
    mru_active: bool,
    /// Последняя виденная внешняя позиция окна в физических px (кадр за
    /// кадром только в памяти; на диск — один раз при выходе (`run_exit`;
    /// Windows — через `Drop`) и только в режиме «Последнее положение»,
    /// снимки сюда не пишут).
    last_outer_physical: Option<[i32; 2]>,
    /// Причина пустого списка без доступных браузеров (нет установленных /
    /// все скрыты или удалены); тексты пустого состояния — по ней.
    empty_reason: Option<PickerEmptyReason>,
    /// Исход наружу при «Открыть настройки» в пустом состоянии: сообщение
    /// для повторного выбора после настроек целиком (main ведёт его заново
    /// тем же маршрутом в этом же процессе — singleton/IPC переход не
    /// блокируют; источник и `force_picker` сохраняются).
    outcome: std::sync::Arc<std::sync::Mutex<Option<crate::ipc::Incoming>>>,
    /// Фокус кнопке настроек в пустом состоянии уже отдан (один раз на показ).
    empty_settings_focused: bool,
    /// Замеренная нужная высота окна пустого состояния (низ реального
    /// контента + поле до кромки + нижнее поле кадра; 0 — ещё не меряли).
    /// `window_height` берёт максимум с формулой: окно растёт ровно до
    /// поля `EMPTY_BOTTOM_PAD` от кнопки до кромки, а не упирается в неё.
    empty_needed_h: f32,
    /// Высота окна ещё не дошла до `empty_needed_h` (ресайз в пути):
    /// снимкам пустого состояния кадр раньше этого не снимать.
    empty_height_pending: bool,
    /// Браузер уже успешно запущен в этом показе: повторный выбор строки,
    /// Enter, цифры и «Повторить» браузер второй раз не запускают — только
    /// повтор сохранения правила или закрытие без него.
    launched: bool,
    /// Отказ сохранения запомненного правила после успешного запуска:
    /// текст ошибки ОС; окно остаётся открыто с блоком рядом с карточкой
    /// запоминания, а не закрывается молча в stderr.
    save_error: Option<String>,
    /// Предупреждение о реально побеждающем существующем правиле было
    /// показано в прошлом кадре (высота окна следует за появлением/уходом).
    warning_on: bool,
    /// Путь записи настроек вместо обычного (только тесты; `None` — обычный
    /// `config.save()`), чтобы фактический сбой и повтор гонялись временными
    /// файлами без касания настоящих настроек.
    persist_path: Option<PathBuf>,
    /// Соперничающие варианты ничьей правил этого показа (пусто — ничьей
    /// нет или ни один вариант не виден в списке): видимый список
    /// пересекается с ними, пока не нажато «Показать все». Пересчитывается
    /// единым резолвером при старте, принятом по IPC адресе и подтверждении
    /// правки адреса (F2); поиск пересекается с фильтром, а не заменяет его.
    tie_targets: Vec<TieTarget>,
    /// Пользователь развернул список обратно ко всем браузерам действием
    /// строки ничьи: фильтр снят на этот показ, варианты ничьи сохранены
    /// для возврата «Только совпавшие».
    tie_show_all: bool,
}

/// Предсобранные данные одной подстроки (профиль/контейнер) для панельного
/// и плоского рендера: подготовка данных одна, отрисовка одна (paint_sub).
struct SubPaint {
    idx: usize,
    indent: f32,
    name: String,
    mono: String,
    default_badge: bool,
    has_expand: bool,
    expanded: bool,
    expand_key: String,
    avatar: Option<egui::TextureHandle>,
    dot: Option<egui::Color32>,
    digit: Option<usize>,
    container_count: Option<usize>,
    selected: bool,
    is_profile: bool,
    is_container: bool,
    profile_id: String,
    mask: crate::switcheroo_ui::MaskKind,
    mask_tip: String,
}

/// Одна строка списка выбора: браузер и его извлечённый значок (если есть).
struct PickerRow<'a> {
    browser: &'a Browser,
    icon: Option<&'a egui::TextureHandle>,
}

enum UiAction {
    Confirm(usize),
    /// Кнопка приватного запуска на строке браузера/профиля: тот же путь, что Alt+цифра.
    ConfirmPrivate(usize),
    Retry,
    ChooseOther,
    /// Повтор только сохранения запомненного правила (браузер уже открыт).
    RetrySave,
    /// Закрыть окно после успешного запуска без повторного сохранения.
    CloseLaunched,
    ToggleExpand(String),
    /// Открыть настройки штатным путём (кнопка пустого состояния или
    /// шестерёнка шапки): текущий запрос уходит исходом для повторного
    /// маршрута после настроек, ссылка кликом не запускается.
    OpenSettings,
}

/// Куда уходит Esc по приоритету: правка адреса → помощь → поиск →
/// закрытие окна. Правка старше всех: Esc в поле отменяет только правку,
/// не помощь, не поиск и не окно.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EscapeAction {
    CancelUrlEdit,
    CloseHelp,
    ClearSearch,
    CloseWindow,
}

fn escape_action(editing_url: bool, help_open: bool, search_visible: bool) -> EscapeAction {
    if editing_url {
        EscapeAction::CancelUrlEdit
    } else if help_open {
        EscapeAction::CloseHelp
    } else if search_visible {
        EscapeAction::ClearSearch
    } else {
        EscapeAction::CloseWindow
    }
}

impl PickerApp {
    #[allow(clippy::too_many_arguments)]
    fn new(
        ctx: &egui::Context,
        prepared: PreparedUrl,
        browsers: Vec<Browser>,
        all_browsers: Vec<Browser>,
        config: crate::config::Settings,
        selected: usize,
        discovered: std::collections::HashMap<String, crate::profiles::Discovered>,
        preselect: Option<crate::profiles::Choice>,
        app_preselect: Option<AppPreselect>,
        mru: crate::mru::MruState,
        empty_reason: Option<PickerEmptyReason>,
        outcome: std::sync::Arc<std::sync::Mutex<Option<crate::ipc::Incoming>>>,
        journal_origin: crate::journal::Source,
    ) -> PickerApp {
        let lang = config.language.to_kit();
        crate::accent::install_with_appearance(ctx, config.theme, config.font_scale_pct());
        anvil_ui::lang::set_language(ctx, lang);
        // Подготовка уже применена вызывающим единым путём (main или IPC-приём
        // ниже): распознавание обёртки, затем очистка внутреннего адреса; здесь
        // только раскладываем итог: внутренний адрес запуска, оригинал и имена.
        let PreparedUrl {
            cleaned,
            wrapped,
            wrapper_raw,
            open_wrapper,
            source_exe,
            force_picker,
            staged_launch,
            file: file_link,
        } = prepared;
        let url = cleaned.url.clone();
        let original_url = cleaned.changed().then(|| cleaned.original.clone());
        let removed_params = cleaned.removed.clone();
        let wrapped_outlook = wrapped.as_ref().is_some_and(|w| w.contains_outlook());
        let wrapper_url = wrapped.is_some().then_some(wrapper_raw);
        let remember_visible_flag = remember_visible(&url, browsers.len());
        // MRU по хосту ссылки: предвыбор правила («Показать выбор») сильнее и
        // порядок не трогает; без него недавний выбор разворачивает свою
        // группу, уходит первым и выбирается сам (см. mru.rs).
        // Ничья равной наивысшей специфичности с разными целями (общий
        // резолвер адреса+источника): варианты ничьи видны отфильтрованно,
        // правило сильнее MRU, как предвыбор правила.
        let tie_targets = tie_target_keys(&browsers, &config, &url, source_exe.as_deref());
        let mru_entry = if preselect.is_none() && tie_targets.is_empty() {
            mru.entry_for_host(&crate::rules::host_of(&url)).cloned()
        } else {
            None
        };
        let mru_active = mru_entry.is_some();
        let (mut expanded_browsers, mut expanded_profiles) =
            preselect_expansions(&browsers, preselect.as_ref());
        // Профиль/контейнер соперничающего варианта разворачивается на показ,
        // как предвыбор правила, — иначе вариант спрятан в свёрнутой группе.
        for key in &tie_targets {
            if let (Some(pid), Some(browser)) = (&key.profile, browsers.get(key.browser)) {
                let norm = crate::browsers::normalize_exe(&browser.exe);
                expanded_browsers.insert(norm.clone());
                if key.container.is_some() {
                    expanded_profiles.insert(format!("{norm}|{pid}"));
                }
            }
        }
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
        // Ничья сильнее MRU и запасного порядка: выбран обязан быть
        // соперничающий вариант (предвыбор первого сохраняет, если попал).
        let selected = if tie_targets.is_empty()
            || choices
                .get(selected)
                .is_some_and(|c| tie_targets.iter().any(|key| key.matches(c)))
        {
            selected
        } else {
            choices
                .iter()
                .position(|c| tie_targets.iter().any(|key| key.matches(c)))
                .unwrap_or(selected)
        };
        // Один снимок процессов на показ окна (не на кадр): как кэш значков.
        let running_names = crate::running::snapshot_running_names();
        let running = crate::running::running_flags(
            &browsers.iter().map(|b| b.exe.clone()).collect::<Vec<_>>(),
            &running_names,
        );
        PickerApp {
            url_edit_text: url.clone(),
            url,
            original_url,
            removed_params,
            use_original: false,
            wrapper_url,
            wrapped_outlook,
            open_wrapper,
            staged_launch,
            source_exe,
            force_picker,
            journal_origin,
            app_preselect,
            app_privacy_declined: None,
            browsers,
            all_browsers,
            choices,
            discovered,
            selected,
            lang,
            error: None,
            error_retry_privacy: false,
            pending_scroll: false,
            shots: None,
            icons: crate::exe_icons::IconCache::default(),
            avatars: crate::profile_icons::AvatarCache::default(),
            config,
            file_link,
            remember: false,
            remember_visible_flag,
            expanded_browsers,
            expanded_profiles,
            running,
            pinned: false,
            #[cfg(windows)]
            window: None,
            editing_url: false,
            url_edit_error: None,
            url_edit_focus_pending: false,
            search_query: String::new(),
            search_active: false,
            help_open: false,
            help_focus: 0,
            help_scroll_focus: false,
            help_button_id: None,
            mru,
            mru_active,
            last_outer_physical: None,
            empty_reason,
            outcome,
            empty_settings_focused: false,
            empty_needed_h: 0.0,
            empty_height_pending: false,
            launched: false,
            save_error: None,
            warning_on: false,
            persist_path: None,
            tie_targets,
            tie_show_all: false,
        }
    }

    /// Применить входящий адрес единым путём подготовки: известная обёртка
    /// распутывается, внутренний адрес чистится, источник и Shift текущего
    /// показа сохраняются; режимы переключателей сбрасываются политикой
    /// настроек для этого показа.
    #[allow(dead_code)] // входная точка тестов единого пути; живой вход идёт через PreparedUrl в new/apply_incoming_message
    fn apply_link(&mut self, original: &str) {
        let prepared = PreparedUrl::prepare(
            original,
            &self.config,
            self.source_exe.clone(),
            self.force_picker,
        );
        self.url = prepared.cleaned.url.clone();
        self.original_url = prepared
            .cleaned
            .changed()
            .then(|| prepared.cleaned.original.clone());
        self.removed_params = prepared.cleaned.removed.clone();
        self.use_original = false;
        self.wrapper_url = prepared
            .wrapped
            .is_some()
            .then_some(prepared.wrapper_raw.clone());
        self.wrapped_outlook = prepared.wrapped_outlook();
        self.open_wrapper = prepared.open_wrapper;
        self.staged_launch = prepared.staged_launch.clone();
    }

    /// Адрес фактического запуска: исходная обёртка побайтно в режиме
    /// «через обёртку», иначе эффективный внутренний (очищенный или
    /// до-очистный по «Оригиналу»). Прямо на настоящий адрес уходят только
    /// явной настройкой/переключением показа.
    fn launch_url(&self) -> &str {
        if let Some(staged) = &self.staged_launch {
            staged
        } else if self.open_wrapper {
            self.wrapper_url
                .as_deref()
                .unwrap_or_else(|| self.effective_url())
        } else {
            self.effective_url()
        }
    }

    /// Переключить адрес запуска между настоящим и исходной обёрткой
    /// (только текущий показ; без обёртки — без действия).
    fn toggle_open_wrapper(&mut self) {
        // Этап правила снимается явным переключением первым: подпись
        // режима сообщает про этап, клик/Ctrl+O возвращает запуск к
        // исходному адресу показа (следующий клик переключает обёртку).
        if self.staged_launch.is_some() {
            self.staged_launch = None;
            return;
        }
        if self.wrapper_url.is_some() {
            self.open_wrapper = !self.open_wrapper;
        }
    }

    /// Подпись текущего режима запуска у шапки.
    fn open_mode_label(&self, lang: Lang) -> String {
        if self.staged_launch.is_some() {
            text(lang, "Адрес изменится по правилу").to_string()
        } else if !self.open_wrapper {
            text(lang, "Откроется напрямую").to_string()
        } else if self.wrapped_outlook {
            text(lang, "Откроется через Safe Links").to_string()
        } else {
            text(lang, "Откроется через оригинал").to_string()
        }
    }

    /// Подпись противоположного действия (подсказка переключателя).
    fn toggle_action_label(&self, lang: Lang) -> String {
        if self.staged_launch.is_some() {
            text(lang, "Открыть исходный адрес").to_string()
        } else if self.open_wrapper {
            text(lang, "Открыть напрямую").to_string()
        } else if self.wrapped_outlook {
            text(lang, "Открыть через Safe Links").to_string()
        } else {
            text(lang, "Открыть оригинал").to_string()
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

    /// Войти в правку полного URL (карандаш у адреса или F2): черновик —
    /// текущий адрес целиком, фокус полю отдаёт кадр отрисовки. Уже
    /// запущенный браузер переоткрывать нечем — правка не начинается
    /// (иначе черновик расходился бы с уже открытым адресом).
    fn start_url_edit(&mut self, ctx: &egui::Context) {
        // Локальный файл правки не имеет: F2/карандаш к файлам не применяются
        // (проверка черновика остаётся строгой http(s) — см. `validate_url_edit`).
        if self.editing_url || self.launched || self.file_link.is_some() {
            return;
        }
        self.editing_url = true;
        // Черновик — адрес, который сейчас выбран к запуску (очищенный или
        // исходный по переключателю «Оригинал»), а не всегда базовый.
        self.url_edit_text = self.effective_url().to_owned();
        self.url_edit_error = None;
        self.url_edit_focus_pending = true;
        // Помощь поверх окна и правка адреса не живут вместе: панель
        // закрываем без возврата фокуса её кнопке (фокус уходит полю).
        self.help_open = false;
        self.help_focus = 0;
        self.help_scroll_focus = false;
        // Индикатор очистки на время правки скрыт — высота окна следует.
        let search_visible = self.search_visible();
        self.apply_height(ctx, search_visible);
    }

    /// Черновик изменился — устаревшая ошибка подтверждения описывала прежний
    /// текст и снимается сразу; возвращает, что ошибка действительно была
    /// снята (вызывающий пересчитывает высоту окна без строки ошибки).
    fn clear_url_edit_error_if_changed(&mut self, changed: bool) -> bool {
        if changed && self.url_edit_error.is_some() {
            self.url_edit_error = None;
            true
        } else {
            false
        }
    }

    /// Отменить только правку: черновик и ошибка подтверждения выбрасываются,
    /// подтверждённый `url` не тронут, окно и поиск правка не трогает.
    /// Фокус из поля убран вовсе (не кнопке): Enter после отмены снова
    /// открывает выбранный браузер, а не переоткрывает правку.
    fn cancel_url_edit(&mut self, ctx: &egui::Context) {
        self.editing_url = false;
        self.url_edit_error = None;
        // Отмена не меняет ничего: черновик сброшен к тому же эффективному
        // адресу, очищенный/исходный режим переключателя не тронут.
        self.url_edit_text = self.effective_url().to_owned();
        self.url_edit_focus_pending = false;
        ctx.memory_mut(|m| m.surrender_focus(url_edit_id()));
        let search_visible = self.search_visible();
        self.apply_height(ctx, search_visible);
    }

    /// MRU подтверждённого адреса — как при открытии окна для этого хоста:
    /// недавний выбор разворачивает свою группу, уходит первым и выбирается
    /// сам; записи нет — прежний MRU-порядок старого адреса откатывается
    /// перестройкой в исходный порядок. Правило нового хоста здесь не
    /// применяется: правка живёт внутри уже открытого выбора, а не новым
    /// маршрутом (автоматического запуска по Enter нет вовсе). Ничья
    /// нового адреса — не запуск, а фильтр вариантов: её пересчитывает
    /// вызывающий (`sync_tie_for_url` поверх MRU-синхронизации).
    fn sync_mru_for_url(&mut self) {
        // Выбор до перестройки списков: без MRU-записи нового хоста тот же
        // выбор (по составу) остаётся выбранным и после отката порядка —
        // числовой индекс после перестройки указывал бы уже другую строку,
        // а предвыбор старого адреса не должен молча становиться другим.
        let before = self.choices.get(self.selected).cloned();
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
            let (_, selected) = crate::mru::reorder_for_mru(&self.choices, &self.browsers, &entry);
            if let Some(selected) = selected {
                self.selected = selected;
            }
            self.clamp_selected_to_filter();
        } else {
            self.rebuild_choices();
            if let Some(was) = before
                && let Some(pos) = self.choices.iter().position(|c| {
                    c.browser == was.browser
                        && c.kind == was.kind
                        && c.profile == was.profile
                        && c.container == was.container
                })
            {
                self.selected = pos;
            }
            self.clamp_selected_to_filter();
        }
    }

    /// Пересчитать ничью правил текущего адреса (`self.url` +
    /// `source_exe` показа) тем же единым резолвером, что старт и IPC:
    /// варианты равной наивысшей специфичности с разными целями
    /// разворачиваются и отфильтровывают список, без ничьи фильтр снят
    /// (полный список). `preselect_first` — выбрать первый видимый
    /// вариант ничьи (подтверждение F2 и принятый адрес), иначе выбор
    /// только клампится в фильтр.
    fn sync_tie_for_url(&mut self, preselect_first: bool) {
        self.tie_targets = tie_target_keys(
            &self.browsers,
            &self.config,
            &self.url,
            self.source_exe.as_deref(),
        );
        self.tie_show_all = false;
        if self.tie_targets.is_empty() {
            self.clamp_selected_to_filter();
            return;
        }
        for key in self.tie_targets.clone() {
            if let (Some(pid), Some(browser)) =
                (key.profile.as_ref(), self.browsers.get(key.browser))
            {
                let norm = crate::browsers::normalize_exe(&browser.exe);
                self.expanded_browsers.insert(norm.clone());
                if key.container.is_some() {
                    self.expanded_profiles.insert(format!("{norm}|{pid}"));
                }
            }
        }
        self.rebuild_choices();
        if preselect_first {
            let filtered = self.filtered();
            if let Some(first) = filtered.first() {
                self.selected = *first;
            }
        } else {
            self.clamp_selected_to_filter();
        }
    }

    /// Сообщение для повторного маршрута после настроек (штатный переход
    /// из picker в настройки и обратно): адрес — исходная обёртка целиком,
    /// иначе до-очистный внутренний, иначе текущий; источник и
    /// `force_picker` входа сохраняются. Повторный маршрут чистит заново,
    /// поэтому терять оригинал в переходе нельзя; после подтверждения
    /// правки оригинала уже нет — уходит новый адрес.
    fn settings_handoff(&self) -> crate::ipc::Incoming {
        crate::ipc::Incoming {
            url: self
                .wrapper_url
                .clone()
                .or_else(|| self.original_url.clone())
                .unwrap_or_else(|| self.url.clone()),
            source_exe: self.source_exe.clone(),
            force_picker: self.force_picker,
        }
    }

    /// Подтвердить правку адреса: строгая проверка черновика; негодный —
    /// ошибка под полем, правка остаётся открытой, `url` не тронут, браузер
    /// не запускается (возврат `false`). Годный заменяет `url` целиком —
    /// шапка (домен/путь), Ctrl+C, MRU, favicon (origin нового адреса),
    /// превью правила и сам запуск дальше читают только новый адрес;
    /// файл правил при этом не меняется (правило пишется лишь при явном
    /// запуске отмеченного запоминания, как раньше). Сброс запоминания и
    /// ошибки запуска — новый адрес, как при принятом по IPC.
    fn commit_url_edit(&mut self, ctx: &egui::Context) -> bool {
        if !self.editing_url {
            return true;
        }
        match validate_url_edit(&self.url_edit_text) {
            Err(err) => {
                self.url_edit_error = Some(err);
                let search_visible = self.search_visible();
                self.apply_height(ctx, search_visible);
                false
            }
            Ok(new_url) => {
                // Смена адреса черновиком: намерение окна приложения и отказ
                // сочетания app+приватность относились к прежнему адресу и
                // правилу — не переносятся на новый целиком. Подтверждение
                // того же эффективного адреса режим предвыбора сохраняет.
                let url_changed = new_url != self.effective_url();
                self.url = new_url;
                // Подтверждённый адрес — явный выбор целиком: очищенное
                // состояние сброшено, переключатель «Оригинал» больше не
                // возвращает адрес, каким он был до правки.
                self.original_url = None;
                self.removed_params.clear();
                self.use_original = false;
                // Ручная правка F2 — явный адрес целиком: этап прежнего
                // правила на новый адрес не переносится и повторно не
                // применяется (конфликт F2×этап разрешён в пользу правки).
                self.staged_launch = None;
                self.wrapper_url = None;
                self.wrapped_outlook = false;
                self.open_wrapper = false;
                self.editing_url = false;
                self.url_edit_error = None;
                self.url_edit_text = self.url.clone();
                self.url_edit_focus_pending = false;
                self.error = None;
                self.error_retry_privacy = false;
                self.app_privacy_declined = None;
                if url_changed {
                    self.app_preselect = None;
                }
                self.remember = false;
                self.remember_visible_flag = remember_visible(&self.url, self.browsers.len());
                self.warning_on = false;
                self.sync_mru_for_url();
                // Ничья нового адреса — фильтр вариантов этого показа:
                // пересчитана поверх MRU тем же резолвером (без ничьи
                // прежний фильтр старого адреса снят, список полон).
                self.sync_tie_for_url(true);
                ctx.memory_mut(|m| m.surrender_focus(url_edit_id()));
                let search_visible = self.search_visible();
                self.apply_height(ctx, search_visible);
                true
            }
        }
    }

    /// Показанный внутренний адрес сейчас: до-очистный, если пользователь
    /// переключился на него в строке индикатора, иначе очищенный (или
    /// исходный, когда удалять было нечего). Шапка, Ctrl+C и черновик F2
    /// идут по нему; запуск — по `launch_url` (может быть обёртка).
    fn effective_url(&self) -> &str {
        if self.use_original {
            self.original_url.as_deref().unwrap_or(&self.url)
        } else {
            &self.url
        }
    }

    /// Строка индикатора очистки видна, только когда очистка что-то удалила
    /// И запускается внутренний адрес: в режиме исходной обёртки очистка
    /// к фактически уходящему адресу не применяется и не обещается.
    fn cleaned_indicator_visible(&self) -> bool {
        self.original_url.is_some() && !self.open_wrapper
    }

    /// Строка поиска показывается, только когда есть браузеры и поиск активен
    /// (Ctrl+F/Ctrl+K, фокус) или текст ещё не очищен.
    fn search_visible(&self) -> bool {
        !self.browsers.is_empty() && (self.search_active || !self.search_query.is_empty())
    }

    fn filtered(&self) -> Vec<usize> {
        let found = filtered_indices(
            &self.choices,
            &self.browsers,
            &self.discovered,
            &self.search_query,
        );
        // Фильтр ничьи пересекается с поиском, а не заменяется им: запрос
        // по несоперничающему браузеру даёт пустой результат, по
        // соперничающему — его варианты. «Показать все» фильтр снимает,
        // поиск при этом продолжает работать как раньше.
        if self.tie_targets.is_empty() || self.tie_show_all {
            found
        } else {
            found
                .into_iter()
                .filter(|&idx| {
                    self.tie_targets
                        .iter()
                        .any(|key| key.matches(&self.choices[idx]))
                })
                .collect()
        }
    }

    /// Строка ничьи видна, только когда ничья активна, есть браузеры и
    /// не идёт правка адреса (на время F2 скрыта вместе с индикатором
    /// очистки; после подтверждения пересчитывается по новому адресу).
    fn tie_banner_visible(&self) -> bool {
        !self.tie_targets.is_empty() && !self.browsers.is_empty() && !self.editing_url
    }

    /// Высота зоны строки ничьи сейчас (язык и режим показа — из состояния):
    /// одна строка либо перенос длинной локали (`tie_zone_height`).
    fn tie_banner_height(&self) -> f32 {
        let (explain, action, _tip) = tie_banner_texts(self.lang, self.tie_show_all);
        tie_zone_height(explain, action)
    }

    /// Действие строки ничьи («Показать все»/«Только совпавшие» кликом или
    /// с клавиатуры при фокусе): переключает фильтр этого показа, выбор
    /// клампится в новый фильтр, окно следует за высотой списка.
    /// Тот же обработчик, что у клика в кадре (тест гоняет его напрямую).
    fn on_tie_toggle_clicked(&mut self, ctx: &egui::Context) {
        self.tie_show_all = !self.tie_show_all;
        self.clamp_selected_to_filter();
        let search_visible = self.search_visible();
        self.apply_height(ctx, search_visible);
    }

    /// Текстовое действие строки ничьи акцентом (тот же приём, что у
    /// индикатора очистки): хит-зона по измеренной ширине подписи,
    /// доступное имя — подпись действия. `true` — клик/клавиатура в этом кадре.
    fn tie_action(ui: &mut egui::Ui, p: &Palette, label: &str) -> bool {
        let galley =
            ui.painter()
                .layout_no_wrap(label.to_string(), anvil_ui::semibold(12.5), p.accent_text);
        let w = galley.size().x.max(20.0);
        let (rect, response) = ui.allocate_exact_size(Vec2::new(w, 20.0), Sense::click());
        ui.painter().galley(
            egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
            galley,
            p.accent_text,
        );
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label.to_string())
        });
        response.clicked() || crate::switcheroo_ui::keyboard_activated(ui, &response)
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
    /// плюс блок ошибки запуска, когда он показан; в пустом состоянии без
    /// доступных браузеров — не ниже замеренной нужной высоты контента
    /// (см. кадр пустого состояния: поле от кнопки до кромки — из замера).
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
        if self.browsers.is_empty() {
            h = h.max(self.empty_needed_h).min(MAX_WINDOW_H);
        }
        if self.remember_warning_text().is_some() {
            h += WARNING_ZONE_H;
        }
        if self.editing_url && self.url_edit_error.is_some() {
            h += URL_EDIT_ERROR_H;
        }
        if self.cleaned_indicator_visible() && !self.editing_url {
            h += CLEANED_ZONE_H;
        }
        if self.tie_banner_visible() {
            h += self.tie_banner_height();
        }
        if let Some(message) = &self.save_error {
            h += save_error_block_height(message);
        }
        if let Some((name, message)) = &self.error {
            h += error_block_height(name, message);
        }
        h.min(MAX_WINDOW_H)
    }

    /// Предупреждение карточки запоминания: существующее включённое правило
    /// реально победит то, что создастся для выбранного сейчас браузера
    /// (симуляция `config::remember_competitor_for_url_source` тем же единым
    /// резолвером адреса+источника, что маршрутизация). Профиль выбранного
    /// учитывается; прежние правила не двигаются и не удаляются —
    /// конкуренту просто сообщают.
    fn remember_warning_text(&self) -> Option<String> {
        if !(self.remember && self.remember_visible_flag) {
            return None;
        }
        // У запоминания папки предупреждения о побеждающем доменном правиле
        // нет: конкуренция папок — длина папки (`file_rule_match`), а диалог
        // запоминания для файла показывает превью без строки предупреждения.
        if self.file_link.is_some() {
            return None;
        }
        let choice = self.choices.get(self.selected)?;
        let browser = self.browsers.get(choice.browser)?;
        let norm = crate::browsers::normalize_exe(&browser.exe);
        let disc = self.discovered.get(&norm).cloned().unwrap_or_default();
        let prefs = self.config.profiles_for(&norm).cloned();
        let stored = crate::profiles::stored_profile_ref(choice, &disc, prefs.as_ref());
        let winner = crate::config::remember_competitor_for_url_source(
            &self.config,
            &self.url,
            &browser.exe,
            stored,
            self.source_exe.as_deref(),
        )?;
        let target_name = self
            .browsers
            .iter()
            .find(|b| crate::browsers::normalize_exe(&b.exe) == winner.target)
            .map(|b| b.name.clone())
            .unwrap_or_else(|| winner.target.clone());
        Some(
            text(self.lang, "Не применится — правило {} → {}")
                .replacen("{}", &winner.pattern, 1)
                .replacen("{}", &target_name, 1),
        )
    }

    /// Запись настроек тем путём, что задан окну (`persist_path` — только
    /// тесты с временными файлами; обычное окно пишет `config.save()`).
    fn persist_config(&self) -> Result<(), String> {
        match &self.persist_path {
            Some(path) => self.config.save_to(path),
            None => self.config.save(),
        }
    }

    /// Повтор сохранения запомненного правила после успешного запуска:
    /// браузер второй раз не запускается, запоминание не применяется заново
    /// (правило уже в конфиге в памяти) — только запись на диск. Успех
    /// закрывает окно; отказ остаётся блоком ошибки рядом с карточкой.
    fn retry_pending_save(&mut self, ctx: &egui::Context) {
        if !self.launched {
            return;
        }
        match self.persist_config() {
            Ok(()) => {
                self.save_error = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(err) => {
                eprintln!("switcheroo: could not save remembered rule: {err}");
                self.save_error = Some(err);
            }
        }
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
        let size = Vec2::new(
            picker_width(self.config.picker_density),
            self.window_height(search_visible),
        );
        // Windows (anvil-d3d): команда InnerSize оболочкой игнорируется —
        // размер ставится прямым вызовом сохранённого окна. Границы окна
        // (min/max) заданы один раз при создании через `crate::d3d::Options`,
        // эта высота всегда внутри них. Окна нет (тесты) — прежняя команда.
        #[cfg(windows)]
        if let Some(window) = &self.window {
            window.set_inner_size(size, ctx.pixels_per_point());
            return;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
    }

    /// Уровень окна по текущему `pinned` (F1): на Windows — прямой `set_topmost`
    /// сохранённого окна (команду `WindowLevel` оболочка anvil-d3d
    /// игнорирует), иначе прежняя команда viewport.
    fn apply_window_level(&self, ctx: &egui::Context) {
        #[cfg(windows)]
        if let Some(window) = &self.window {
            window.set_topmost(self.pinned);
            return;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if self.pinned {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        }));
    }

    /// Запомнить фактическую внешнюю позицию окна (физические px) на этот
    /// показ: только поле в памяти, без записи на диск — запись один раз
    /// при выходе (`run_exit`; Windows — через `Drop`). Снимки реальные
    /// настройки не трогают.
    fn capture_outer_position(&mut self, ctx: &egui::Context) {
        if self.shots.is_some() {
            return;
        }
        let outer = ctx.input(|i| i.viewport().outer_rect);
        if let Some(rect) = outer
            && let Some(physical) = crate::cursor_placement::outer_to_physical(
                (rect.min.x, rect.min.y),
                ctx.pixels_per_point(),
            )
        {
            self.last_outer_physical = Some(physical);
        }
    }

    /// Окно для снимков: выдуманные браузеры, тема и язык — из очереди.
    /// Масштаб — `--scale` запуска (размер снимкового окна в `from_args`
    /// уже умножен на него, окно создаётся при факторе 1.0); реальные
    /// поверхности снимков не касаются (голый `install`, не appearance).
    fn shots(ctx: &egui::Context, shots: Shots) -> PickerApp {
        crate::accent::install(ctx, ThemeChoice::Dark);
        ctx.set_zoom_factor(shots.scale);
        anvil_ui::motion::set_reduced(ctx, true);
        let help_open = matches!(
            shots.scene(),
            Scene::Help | Scene::HelpSmall | Scene::HelpMin
        );
        let help_focus = if matches!(shots.scene(), Scene::HelpSmall | Scene::HelpMin) {
            PickerApp::help_items().len()
        } else {
            0
        };
        let help_scroll_focus = matches!(shots.scene(), Scene::HelpSmall | Scene::HelpMin);
        let demo_url = "https://example.com/some/long/path?query=1";
        let demo_list = demo_browsers();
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
        avatars.seed_synthetic(ctx, &demo_list[0].exe, "Default", [64, 140, 220, 255]);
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
            crate::favicon::seed_shot_texture(ctx, demo_url, rgba);
        }
        // Сцена `cleaned`: выдуманный очищенный адрес с оригиналом и именами —
        // строка индикатора под шапкой как в живом окне после очистки.
        let (shot_url, shot_original, shot_removed, shot_file) = if shots.scene() == Scene::Cleaned
        {
            (
                    "https://example.com/some/long/path?id=42#section".to_string(),
                    Some(
                        "https://example.com/some/long/path?utm_source=demo&fbclid=demo123&id=42#section"
                            .to_string(),
                    ),
                    vec!["utm_source".to_string(), "fbclid".to_string()],
                    None,
                )
        } else if shots.scene() == Scene::LocalFile {
            // Демо локального файла: выдуманный путь, файл на диске снимку не нужен —
            // разбор только синтаксический, показ тот же, что у признанного гейтом входа.
            let link = crate::file_link::parse_file_input(
                "file:///C:/Example%20Docs/reports/page.html",
                None,
            )
            .expect("demo local file parses");
            let url = link.launch_url.clone();
            config.local_files = true;
            (url, None, Vec::new(), Some(link))
        } else if shots.scene() == Scene::LongLink {
            // Выдуманный очень длинный адрес: хост режется многоточием,
            // хвост пути по ширине всё равно не помещается — кнопки
            // правого кластера шапки остаются на месте.
            (
                "https://very-long-subdomain-for-picker.example.com/some/really/long/path/that/keeps/going/and/going?query=1&other=2#section"
                    .to_string(),
                None,
                Vec::new(),
                None,
            )
        } else {
            (demo_url.to_string(), None, Vec::new(), None)
        };
        let remember_visible_flag = remember_visible(&shot_url, demo_list.len());
        PickerApp {
            config,
            file_link: shot_file,
            remember: shots.remember,
            remember_visible_flag,
            expanded_browsers: demo_expanded_browsers(),
            expanded_profiles: demo_expanded_profiles(),
            icons: crate::exe_icons::IconCache::default(),
            avatars,
            url: shot_url,
            original_url: shot_original,
            removed_params: shot_removed,
            use_original: false,
            wrapper_url: None,
            wrapped_outlook: false,
            open_wrapper: false,
            staged_launch: None,
            source_exe: None,
            force_picker: false,
            journal_origin: crate::journal::Source::Cli,
            all_browsers: demo_list.clone(),
            app_preselect: None,
            app_privacy_declined: None,
            browsers: demo_list,
            choices,
            discovered,
            selected: 0,
            lang: Lang::Ru,
            error: None,
            error_retry_privacy: false,
            pending_scroll: false,
            shots: Some(shots),
            running,
            pinned: false,
            #[cfg(windows)]
            window: None,
            search_query: String::new(),
            search_active: false,
            editing_url: false,
            url_edit_text: demo_url.to_string(),
            url_edit_error: None,
            url_edit_focus_pending: false,
            help_open,
            help_focus,
            help_scroll_focus,
            help_button_id: None,
            mru: crate::mru::MruState::default(),
            mru_active: false,
            last_outer_physical: None,
            empty_reason: None,
            outcome: std::sync::Arc::new(std::sync::Mutex::new(None)),
            empty_settings_focused: false,
            empty_needed_h: 0.0,
            empty_height_pending: false,
            launched: false,
            save_error: None,
            warning_on: false,
            persist_path: None,
            tie_targets: Vec::new(),
            tie_show_all: false,
        }
    }

    /// Своя ли запись браузера (по нормализованному exe из настроек):
    /// приватного флага у своих записей нет ни при известном stem.
    fn choice_is_custom(&self, norm: &str) -> bool {
        self.config
            .custom
            .iter()
            .any(|c| crate::config::custom_norm(&c.command) == norm)
    }

    /// Вид маски строки по гейту приватного запуска этого выбора: рабочая,
    /// когда приватно открыть можно; приглушённая с подсказкой-причиной —
    /// для контейнера и для браузера без известного флага. Клик по любой
    /// маске уходит тем же приватным путём в гейт `confirm_with`.
    fn privacy_mask(
        &self,
        choice: &crate::profiles::Choice,
    ) -> (crate::switcheroo_ui::MaskKind, String) {
        let Some(browser) = self.browsers.get(choice.browser) else {
            return (crate::switcheroo_ui::MaskKind::Blocked, String::new());
        };
        let norm = crate::browsers::normalize_exe(&browser.exe);
        let disc = self.discovered.get(&norm).cloned().unwrap_or_default();
        let is_custom = self.choice_is_custom(&norm);
        match crate::profiles::privacy_gate(choice, &disc, &browser.exe, is_custom, true) {
            crate::profiles::PrivacyGate::Allowed => {
                (crate::switcheroo_ui::MaskKind::Active, String::new())
            }
            crate::profiles::PrivacyGate::BlockedByContainer => (
                crate::switcheroo_ui::MaskKind::Blocked,
                text(
                    self.lang,
                    "Приватно в контейнере не открывается: приватное окно не поддерживает контейнеры",
                )
                .to_string(),
            ),
            crate::profiles::PrivacyGate::BlockedUnknownFlag => (
                crate::switcheroo_ui::MaskKind::Blocked,
                text(
                    self.lang,
                    "Приватно не открывается: нет известного флага приватного запуска",
                )
                .to_string(),
            ),
        }
    }

    /// Запись журнала решения этого показа (#14): только при включённом
    /// журнале и не в снимках; адреса уже санитизируются в `journal`
    /// (`scheme://host` до/после подготовки). Приватные и оконные запуски
    /// вызывающие сюда не передают вовсе.
    fn journal_record(
        &self,
        url_before_raw: &str,
        decision: &str,
        rule_pattern: Option<&str>,
        target_exe: Option<&str>,
        result: &str,
    ) {
        if !self.config.journal_enabled || self.shots.is_some() {
            return;
        }
        crate::journal::record(&crate::journal::JournalEntry::now(
            self.journal_origin,
            url_before_raw,
            &self.url,
            decision,
            rule_pattern,
            target_exe,
            result,
        ));
    }

    /// Запись выбора пользователя (`confirm_with`): до подготовки — обёртка
    /// либо до-очистный внутренний адрес этого показа; после правки адреса
    /// (F2) до-значение уже новый адрес (прежний показ не хранится).
    fn journal_user_record(&self, target_exe: &str, result: &str) {
        let before = self
            .wrapper_url
            .clone()
            .or_else(|| self.original_url.clone())
            .unwrap_or_else(|| self.url.clone());
        self.journal_record(
            &before,
            crate::journal::DECISION_USER,
            None,
            Some(target_exe),
            result,
        );
    }

    fn confirm(&mut self, ctx: &egui::Context, idx: usize) {
        self.confirm_with(ctx, idx, false);
    }

    /// Намерение окна приложения у подтверждения выбора: предвыбор
    /// совпавшего правила (`app_preselect`, #9) или точный app-вариант
    /// ничьи (`TieTarget::app_window`, #12×#9) — профиль/контейнер варианта
    /// обязан совпасть с выбором целиком, как у `AppPreselect::matches`.
    fn app_intent_for(&self, choice: &crate::profiles::Choice) -> bool {
        if self
            .app_preselect
            .as_ref()
            .is_some_and(|target| target.matches(choice))
        {
            return true;
        }
        self.tie_targets.iter().any(|target| {
            target.app_window
                && AppPreselect {
                    browser: target.browser,
                    profile: target
                        .profile
                        .as_ref()
                        .map(|profile| crate::rules::ProfileRef {
                            profile: profile.clone(),
                            container: target.container.clone(),
                        }),
                }
                .matches(choice)
        })
    }

    fn confirm_with(&mut self, ctx: &egui::Context, idx: usize, privacy: bool) {
        // Браузер уже открыт успешно (в т.ч. сохранение правила после этого
        // отказало): второй запуск выбором строки/Enter/цифрой не делается.
        if self.launched {
            return;
        }
        // Явный запуск кликом по строке/маске во время правки: старый URL
        // молча не запускается. Годный черновик подтверждается сперва
        // (запуск идёт уже по новому адресу, а индекс кликнутого выбора
        // перепроверяется по составу после возможной MRU-перестановки);
        // негодный — подтверждение отказывает, запуск не делается, правка
        // остаётся открытой с ошибкой под полем.
        let mut idx = idx;
        if self.editing_url {
            let clicked = self.choices.get(idx).cloned();
            if !self.commit_url_edit(ctx) {
                return;
            }
            if let Some(clicked) = clicked
                && let Some(pos) = self.choices.iter().position(|c| {
                    c.browser == clicked.browser
                        && c.kind == clicked.kind
                        && c.profile == clicked.profile
                        && c.container == clicked.container
                })
            {
                idx = pos;
            }
        }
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
        let is_custom = self.choice_is_custom(&norm);
        // Приватный гейт до любого запуска — единственный путь приватности
        // (мышь по маске, Alt+цифра и Tab-активация маски все сюда сходятся):
        // контейнер приватное окно не поддерживает, а без достоверно
        // известного флага этого браузера приватности не обещаем. В обоих
        // случаях ничего не запускаем — ни URL, ни MRU, ни правило; обычный
        // запуск того же выбора остаётся явным отдельным выбором строки.
        match crate::profiles::privacy_gate(&choice, &disc, &browser.exe, is_custom, privacy) {
            crate::profiles::PrivacyGate::BlockedByContainer => {
                self.error = Some((
                    browser.name.clone(),
                    text(
                        self.lang,
                        "Приватный контейнер недоступен: приватное окно не поддерживает контейнеры; ссылка не открыта.",
                    )
                    .to_string(),
                ));
                self.error_retry_privacy = true;
                let search_visible = self.search_visible();
                self.apply_height(ctx, search_visible);
                return;
            }
            crate::profiles::PrivacyGate::BlockedUnknownFlag => {
                self.error = Some((
                    browser.name.clone(),
                    text(
                        self.lang,
                        "Приватный запуск недоступен: нет известного флага приватного запуска для этого браузера; ссылка не открыта. Откройте ссылку обычным выбором строки.",
                    )
                    .to_string(),
                ));
                self.error_retry_privacy = true;
                let search_visible = self.search_visible();
                self.apply_height(ctx, search_visible);
                return;
            }
            crate::profiles::PrivacyGate::Allowed => {}
        }
        // Окно приложения по предвыбору правила: только выбор, совпадающий с
        // целью правила (см. `AppPreselect::matches`), и только после гейта
        // окна приложения — неподдерживаемую комбинацию обычным запуском не
        // подставляем и ссылку не открываем вовсе (ни URL, ни MRU, ни правило).
        // Приватность с окном приложения не совмещаем, пока совместный запуск
        // (`--app=` + приватный флаг) не подтверждён вживую: первая приватная
        // попытка по app-цели — отказ без запуска с причиной; явный повтор
        // того же приватного действия по тому же выбору после этого отказа
        // открывает приватно обычным окном без окна приложения (см.
        // `app_privacy_declined`). Обычный запуск отказ не наследует.
        let app_intent = self.app_intent_for(&choice);
        if !privacy {
            self.app_privacy_declined = None;
        }
        let app_privacy_repeat = privacy
            && self
                .app_privacy_declined
                .as_ref()
                .is_some_and(|declined| same_choice(declined, &choice));
        let mut launched_app = false;
        if app_intent {
            match crate::profiles::app_gate(&choice, &disc, &browser.exe, is_custom, true) {
                crate::profiles::AppGate::Allowed => {
                    if privacy && !app_privacy_repeat {
                        self.app_privacy_declined = Some(choice.clone());
                        self.error = Some((
                            browser.name.clone(),
                            text(
                                self.lang,
                                "Приватно в отдельном окне приложения не открывается: совместный запуск окна приложения с приватным флагом не подтверждён; ссылка не открыта. Чтобы открыть приватно без окна приложения, повторите это действие (Alt+цифра или маску) — браузер откроется приватно обычным окном.",
                            )
                            .to_string(),
                        ));
                        self.error_retry_privacy = true;
                        let search_visible = self.search_visible();
                        self.apply_height(ctx, search_visible);
                        return;
                    }
                    if app_privacy_repeat {
                        // Явный повтор после отказа: приватно, но без окна
                        // приложения — обычный приватный путь ниже.
                        self.app_privacy_declined = None;
                    } else {
                        launched_app = true;
                    }
                }
                crate::profiles::AppGate::BlockedByContainer => {
                    self.error = Some((
                        browser.name.clone(),
                        text(
                            self.lang,
                            "Окно приложения в контейнере недоступно: окно приложения не поддерживает контейнеры; ссылка не открыта.",
                        )
                        .to_string(),
                    ));
                    self.error_retry_privacy = privacy;
                    let search_visible = self.search_visible();
                    self.apply_height(ctx, search_visible);
                    return;
                }
                crate::profiles::AppGate::BlockedUnknownBrowser => {
                    self.error = Some((
                        browser.name.clone(),
                        text(
                            self.lang,
                            "Окно приложения недоступно: этот браузер не поддерживает запуск отдельным окном приложения; ссылка не открыта. Откройте ссылку обычным выбором строки.",
                        )
                        .to_string(),
                    ));
                    self.error_retry_privacy = privacy;
                    let search_visible = self.search_visible();
                    self.apply_height(ctx, search_visible);
                    return;
                }
            }
        }
        let resolved = crate::profiles::resolve_choice_privacy(
            &choice,
            &disc,
            &browser.exe,
            is_custom,
            privacy,
        );
        // Запуск — по адресу запуска: исходная обёртка побайтно, пока не
        // переключено на настоящий; иначе эффективный внутренний (очищенный
        // или до-очистный по «Оригиналу»). Хост/MRU/правило — по внутреннему.
        let launch_url = self.launch_url().to_string();
        let transformed = resolved
            .container_name
            .as_ref()
            .map(|name| crate::profiles::container_url(&launch_url, name));
        // Окно приложения: адрес — один раз значением `--app=`; аргумент
        // профиля уже стоит перед ним в `resolved.args` (приватного флага
        // здесь нет — сочетание выше отказано до запуска). Обычный путь
        // (включая контейнерный трансформ) — как раньше.
        let launch_result = if launched_app {
            crate::browsers::launch_app_choice(
                &browser,
                &launch_url,
                &resolved.args,
                &current_env(),
            )
        } else {
            crate::browsers::launch_choice(
                &browser,
                &launch_url,
                &resolved.args,
                transformed.as_deref(),
                &current_env(),
            )
        };
        match launch_result {
            Ok(_child) => {
                // Приватный и оконный запуски в журнал не пишем (#14).
                if !privacy && !launched_app {
                    self.journal_user_record(&browser.exe, crate::journal::RESULT_LAUNCHED);
                }
                // Браузер открыт: дальше в этом показе запуска не будет
                // (см. guard в начале `confirm_with`), что бы ни отказало
                // в сохранении ниже.
                self.launched = true;
                // MRU необязателен и отделён от правила: его отказ записи —
                // только журнал; он не блокирует сохранение правила и не
                // показывает ошибку пользователю (история недавнего выбора,
                // не настройка). Снимки сюда не доходят, но флаг страхует:
                // демо-окно реальный файл не трогает.
                if self.shots.is_none() {
                    self.mru.mark(&self.url, &norm, &choice);
                    if let Err(err) = self.mru.save() {
                        eprintln!("switcheroo: could not save recent choice: {err}");
                    }
                }
                // Запоминание — только после успешного запуска. Отказ записи
                // отрезает от успешности запуска: браузер уже открыт, окно
                // не закрывается, а показывает блок ошибки сохранения рядом
                // с карточкой запоминания; повтор — только запись на диск
                // (`retry_pending_save`), запуск не дублируется.
                if self.remember && self.remember_visible_flag {
                    let prefs = self.config.profiles_for(&norm).cloned();
                    let stored =
                        crate::profiles::stored_profile_ref(&choice, &disc, prefs.as_ref());
                    if let Some(file) = &self.file_link {
                        // Файл: запоминается папка файла (подпапки наследуют
                        // правилом) — доменное правило по пустому хосту здесь
                        // не пишется никогда.
                        crate::config::upsert_file_rule(
                            &mut self.config,
                            &file.folder,
                            &browser.exe,
                            stored,
                        );
                    } else {
                        let host = crate::rules::host_of(&self.url);
                        crate::config::upsert_rule(&mut self.config, &host, &browser.exe, stored);
                        // Запомненное правило воспроизводит только что сделанный
                        // запуск: окно приложения по предвыбору — тем же флагом
                        // (upsert всегда вставляет новое правило первым).
                        if launched_app && let Some(remembered) = self.config.rules.first_mut() {
                            remembered.app_window = true;
                        }
                    }
                    match self.persist_config() {
                        Ok(()) => {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        Err(err) => {
                            eprintln!("switcheroo: could not save remembered rule: {err}");
                            self.save_error = Some(err);
                            let search_visible = self.search_visible();
                            self.apply_height(ctx, search_visible);
                        }
                    }
                } else {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Err(e) => {
                if !privacy && !launched_app {
                    self.journal_user_record(&browser.exe, crate::journal::RESULT_FAILED);
                }
                let message = e.to_string();
                // Окно растёт под блок ошибки, а не сжимает список.

                self.error = Some((browser.name.clone(), message));
                self.error_retry_privacy = false;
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
                Scene::List
                | Scene::Cleaned
                | Scene::UrlEdit
                | Scene::Wrapped
                | Scene::Tie
                | Scene::LocalFile
                | Scene::LongLink
                | Scene::Help
                | Scene::HelpSmall
                | Scene::HelpMin => {
                    self.browsers = demo_browsers();
                    self.error = None;
                    self.error_retry_privacy = false;
                }
                Scene::Collapsed => {
                    self.browsers = demo_browsers();
                    self.error = None;
                    self.error_retry_privacy = false;
                    self.expanded_browsers.clear();
                    self.expanded_profiles.clear();
                }
                Scene::Empty => {
                    self.browsers = Vec::new();
                    self.error = None;
                    self.error_retry_privacy = false;
                    self.empty_reason = Some(PickerEmptyReason::NoInstalled);
                    self.empty_settings_focused = false;
                    self.empty_needed_h = 0.0;
                    self.empty_height_pending = false;
                }
                Scene::EmptyHidden => {
                    self.browsers = Vec::new();
                    self.error = None;
                    self.error_retry_privacy = false;
                    self.empty_reason = Some(PickerEmptyReason::AllHiddenOrRemoved);
                    self.empty_settings_focused = false;
                    self.empty_needed_h = 0.0;
                    self.empty_height_pending = false;
                }
                Scene::Error => {
                    self.browsers = demo_browsers();
                    self.error_retry_privacy = false;
                    self.error = Some((
                        "Example Browser".to_string(),
                        "The system cannot find the file specified. (os error 2)".to_string(),
                    ));
                }
                // Сцена настроек сюда не попадает: её обслуживает модуль настроек.
                Scene::Settings => {
                    self.browsers = demo_browsers();
                    self.error = None;
                    self.error_retry_privacy = false;
                }
                Scene::Search | Scene::SearchEmpty => {
                    self.browsers = demo_browsers();
                    self.error = None;
                    self.error_retry_privacy = false;
                }
                Scene::SaveError | Scene::RememberWarning => {
                    self.browsers = demo_browsers();
                    self.error = None;
                    self.error_retry_privacy = false;
                }
            }
            if !matches!(item.scene, Scene::Empty | Scene::EmptyHidden) {
                self.empty_reason = None;
            }
            self.discovered = demo_discovered();
            self.config = demo_picker_config();
            self.config.picker_density = shots.density;
            if item.scene == Scene::Cleaned {
                self.config.clean_tracking = true;
            }
            self.remember = shots.remember;
            self.use_original = false;
            self.launched = false;
            self.editing_url = false;
            self.url_edit_error = None;
            self.url_edit_focus_pending = false;
            self.url_edit_text = self.url.clone();
            self.save_error = None;
            self.warning_on = false;
            if item.scene == Scene::Wrapped {
                // Одновременно: источник входа, длинный внутренний адрес с
                // меткой, обёртка Safe Links. Единый prepare распутывает и
                // чистит внутренний; запуск по умолчанию — обёртка побайтно,
                // поэтому строка очистки не обещается (скрыта), режим виден
                // подписью у шапки. Поля — напрямую: здесь `shots` держит
                // `&mut self.shots`, и метод с `&mut self` не встанет рядом.
                self.config.clean_tracking = true;
                self.source_exe = crate::source_app::clean_source_exe(r"C:\Tools\MailApp.exe");
                let prepared = PreparedUrl::prepare(
                    DEMO_WRAPPED_LONG_URL,
                    &self.config,
                    self.source_exe.clone(),
                    false,
                );
                self.url = prepared.cleaned.url.clone();
                self.original_url = prepared
                    .cleaned
                    .changed()
                    .then(|| prepared.cleaned.original.clone());
                self.removed_params = prepared.cleaned.removed.clone();
                self.wrapper_url = prepared
                    .wrapped
                    .is_some()
                    .then_some(prepared.wrapper_raw.clone());
                self.wrapped_outlook = prepared.wrapped_outlook();
                self.open_wrapper = prepared.open_wrapper;
                self.url_edit_text = self.url.clone();
            } else {
                self.wrapper_url = None;
                self.wrapped_outlook = false;
                self.open_wrapper = false;
            }
            if item.scene == Scene::LocalFile {
                // Демо локального файла: поля показа — напрямую (как Wrapped выше);
                // файл на диске снимку не нужен, разбор только синтаксический.
                self.config.local_files = true;
                let link = crate::file_link::parse_file_input(
                    "file:///C:/Example%20Docs/reports/page.html",
                    None,
                )
                .expect("demo local file parses");
                self.url = link.launch_url.clone();
                self.file_link = Some(link);
                self.original_url = None;
                self.removed_params.clear();
                self.url_edit_text = self.url.clone();
            }
            if item.scene == Scene::LongLink {
                // Демо очень длинного адреса (как в `shots` при создании):
                // поля показа напрямую, файл/очистка тут ни при чём.
                self.url = "https://very-long-subdomain-for-picker.example.com/some/really/long/path/that/keeps/going/and/going?query=1&other=2#section".to_string();
                self.file_link = None;
                self.original_url = None;
                self.removed_params.clear();
                self.url_edit_text = self.url.clone();
            }
            if item.scene == Scene::SaveError {
                // Выдуманный показ: браузер открыт, запоминание отмечено,
                // запись правила отказала — блок ошибки сохранения.
                self.launched = true;
                self.remember = true;
                self.save_error = Some(SHOT_SAVE_ERROR.to_string());
            }
            if item.scene == Scene::RememberWarning {
                // Выдуманное конкурирующее точное правило на Demo Browser:
                // запоминание в Example реально не применится.
                self.remember = true;
                self.config.rules.push(crate::rules::Rule {
                    pattern: "=example.com".to_string(),
                    target: crate::browsers::normalize_exe(&demo_browsers()[1].exe),
                    enabled: true,
                    profile: None,
                    action: crate::rules::RuleAction::Open,
                    source_exe: None,
                    app_window: false,
                    rewrite: None,
                    protocol: None,
                });
            }
            if item.scene == Scene::Tie {
                // Демо-ничья: варианты из `tie_demo_keys`, первая группа
                // развёрнута (профиль варианта виден без клика по шеврону).
                self.tie_targets = tie_demo_keys();
                self.tie_show_all = false;
                self.expanded_browsers = [crate::browsers::normalize_exe(
                    &crate::picker::demo_browsers()[0].exe,
                )]
                .into_iter()
                .collect();
                self.expanded_profiles.clear();
            } else {
                self.tie_targets.clear();
                self.tie_show_all = false;
            }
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
            self.help_open = matches!(item.scene, Scene::Help | Scene::HelpSmall | Scene::HelpMin);
            self.help_focus = if matches!(item.scene, Scene::HelpSmall | Scene::HelpMin) {
                Self::help_items().len()
            } else {
                0
            };
            self.help_scroll_focus = matches!(item.scene, Scene::HelpSmall | Scene::HelpMin);
            self.help_button_id = None;
            if self.help_open {
                let focus = if matches!(item.scene, Scene::HelpSmall | Scene::HelpMin) {
                    Self::help_item_id(Self::help_items().len().saturating_sub(1))
                } else {
                    Self::help_close_id()
                };
                ctx.memory_mut(|m| m.request_focus(focus));
            }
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
            if item.scene == Scene::SearchEmpty {
                // Демо-браузеры есть, запрос ничего не находит — третье,
                // отдельное пустое состояние («Ничего не найдено»).
                self.search_query = "zzz-no-match".to_string();
                self.search_active = true;
                ctx.memory_mut(|m| m.request_focus(search_id()));
            }
            if item.scene == Scene::UrlEdit {
                // Выдуманная правка: черновик — другой адрес, последнее
                // подтверждение отказало («Неверный адрес»), поле в фокусе.
                self.editing_url = true;
                // Черновик без схемы — невалидный по строгой проверке:
                // ошибка под полем описывает именно этот текст.
                self.url_edit_text = "edited.example/some/long/path?query=1".to_string();
                self.url_edit_error = Some(UrlEditError::Invalid);
                self.url_edit_focus_pending = false;
                ctx.memory_mut(|m| m.request_focus(url_edit_id()));
            }
            self.lang = item.lang;
            // Тема снимка тем же путём, что живое окно: HC — палитра из
            // системных цветов (`apply_theme`), остальные — выбор темы кита
            // с явным снятием override (очередь может смешивать темы).
            crate::accent::apply_theme(ctx, item.theme.theme_cfg());
            anvil_ui::lang::set_language(ctx, item.lang);
        }
        shots.frame += 1;
        // Пустые сцены: кадр ждёт, пока окно дорастёт до замеренной высоты
        // контента (ресайз в пути — `empty_height_pending` из прошлого кадра
        // отрисовки); потолок кадров — страховка от вечного ожидания.
        let awaiting_empty_growth = matches!(item.scene, Scene::Empty | Scene::EmptyHidden)
            && self.empty_height_pending
            && shots.frame < 60;
        if shots.frame >= 4 && !shots.asked && !awaiting_empty_growth {
            shots.asked = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        ctx.request_repaint();
        true
    }

    fn close_help(&mut self, ctx: &egui::Context) {
        self.help_open = false;
        self.help_focus = 0;
        self.help_scroll_focus = false;
        if let Some(id) = self.help_button_id {
            ctx.memory_mut(|m| m.request_focus(id));
        }
    }

    fn handle_keys(&mut self, ctx: &egui::Context) {
        // Панель «Все клавиши»: Esc закрывает её и возвращает фокус кнопке,
        // picker не отменяет. Tab/стрелки ходят по крестику и пунктам списка,
        // Enter/Space на крестике закрывают; строки ничего не запускают.
        if self.help_open {
            let (escape, tab_back, tab_fwd, down, up, home, end, page_dn, page_up, activate) = ctx
                .input_mut(|i| {
                    (
                        i.consume_key(egui::Modifiers::NONE, Key::Escape),
                        // Shift+Tab — раньше голого Tab: `consume_key(NONE)`
                        // по `matches_logically` съедает и событие с Shift,
                        // иначе обратный ход фокуса никогда не срабатывал.
                        i.consume_key(egui::Modifiers::SHIFT, Key::Tab),
                        i.consume_key(egui::Modifiers::NONE, Key::Tab),
                        i.consume_key(egui::Modifiers::NONE, Key::ArrowDown),
                        i.consume_key(egui::Modifiers::NONE, Key::ArrowUp),
                        i.consume_key(egui::Modifiers::NONE, Key::Home),
                        i.consume_key(egui::Modifiers::NONE, Key::End),
                        i.consume_key(egui::Modifiers::NONE, Key::PageDown),
                        i.consume_key(egui::Modifiers::NONE, Key::PageUp),
                        i.consume_key(egui::Modifiers::NONE, Key::Enter)
                            || i.consume_key(egui::Modifiers::NONE, Key::Space),
                    )
                });
            if escape {
                self.close_help(ctx);
                return;
            }
            let len = Self::help_items().len();
            let mut focus = self.help_focus.min(len);
            if tab_fwd || down {
                focus = (focus + 1) % (len + 1);
            }
            if tab_back || up {
                focus = if focus == 0 { len } else { focus - 1 };
            }
            if page_dn {
                focus = (focus + 3).min(len);
            }
            if page_up {
                focus = focus.saturating_sub(3);
            }
            if home {
                focus = 0;
            }
            if end {
                focus = len;
            }
            if focus != self.help_focus {
                self.help_focus = focus;
                self.help_scroll_focus = focus > 0;
                let id = Self::help_focus_id(focus);
                ctx.memory_mut(|m| m.request_focus(id));
            }
            if activate && self.help_focus == 0 {
                self.close_help(ctx);
            }
            return;
        }
        // Правка полного адреса старше всех прочих клавиш окна: пока поле
        // открыто, его текст не запускает браузер, не фильтрует поиск и не
        // двигает выбор. Enter только подтверждает правку (годную — адрес
        // заменён, браузер НЕ открывается; негодную — ошибка под полем,
        // правка остаётся), Esc отменяет только правку. Цифры, стрелки,
        // Ctrl+F/K, Ctrl+C и F1 поле не перехватывает: печатные клавиши и
        // Ctrl+C уходят в само поле обычными событиями egui.
        if self.editing_url {
            let (escape, enter) = ctx.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::NONE, Key::Escape),
                    i.consume_key(egui::Modifiers::NONE, Key::Enter),
                )
            });
            if escape {
                self.cancel_url_edit(ctx);
            } else if enter {
                let _ = self.commit_url_edit(ctx);
            }
            // F2 в правке ничего не делает (поле уже открыто).
            let _ = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::F2));
            return;
        }
        let search_focused = ctx.memory(|m| m.has_focus(search_id()));
        let focused = ctx.memory(|m| m.focused());
        let other_focus = focused.is_some_and(|id| id != search_id());
        // Enter/Space на кнопке «Все клавиши» открывают помощь, а не строку.
        if focused.is_some() && focused == self.help_button_id {
            let (open_enter, open_space) = ctx.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::NONE, Key::Enter),
                    i.consume_key(egui::Modifiers::NONE, Key::Space),
                )
            });
            if open_enter || open_space {
                self.help_open = true;
                self.help_focus = 0;
                self.help_scroll_focus = false;
                ctx.memory_mut(|m| m.request_focus(Self::help_close_id()));
                return;
            }
        }
        // Alt+цифры съедаем раньше голых цифр, чтобы Alt-вариант не ушёл обычным.
        let (
            escape,
            down,
            up,
            enter,
            f1,
            f2,
            copy,
            toggle_original,
            search_shortcut,
            digit,
            alt_digit,
        ) = ctx.input_mut(|i| {
            let escape = i.consume_key(egui::Modifiers::NONE, Key::Escape);
            // Tab — фокус по кнопкам (маска, шеврон, «Все клавиши»);
            // стрелки — по списку.
            let down = i.consume_key(egui::Modifiers::NONE, Key::ArrowDown);
            let up = i.consume_key(egui::Modifiers::NONE, Key::ArrowUp);
            // На сфокусированной кнопке Enter — её активация, а не запуск.
            let enter = !other_focus && i.consume_key(egui::Modifiers::NONE, Key::Enter);
            // F1 потребляем: иначе egui покажет свою справку.
            let f1 = i.consume_key(egui::Modifiers::NONE, Key::F1);
            // F2 — правка полного адреса; съедаем и после запуска
            // (там правка не начинается, см. `start_url_edit`).
            let f2 = i.consume_key(egui::Modifiers::NONE, Key::F2);
            let copy = !search_focused
                && (i.consume_key(egui::Modifiers::CTRL, Key::C)
                    || i.consume_key(egui::Modifiers::COMMAND, Key::C));
            let toggle_original = !search_focused
                && (i.consume_key(egui::Modifiers::CTRL, Key::O)
                    || i.consume_key(egui::Modifiers::COMMAND, Key::O));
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
                f2,
                copy,
                toggle_original,
                search_shortcut,
                digit,
                alt_digit,
            )
        });
        if f2 {
            // Правка адреса фокус уведёт полю; поиск при этом не трогаем —
            // поле поиска может остаться видимым под уже открытым полем
            // адреса, Esc потом отменяет сначала правку, затем поиск.
            self.start_url_edit(ctx);
            return;
        }
        if search_shortcut && !self.browsers.is_empty() {
            self.search_active = true;
            ctx.memory_mut(|m| m.request_focus(search_id()));
            self.apply_height(ctx, true);
            return;
        }
        if escape {
            match escape_action(self.editing_url, false, self.search_visible()) {
                // Правка адреса обрабатывается выше своим приоритетом.
                EscapeAction::CancelUrlEdit => {
                    self.cancel_url_edit(ctx);
                }
                EscapeAction::ClearSearch => {
                    // Первый Esc по активному поиску очищает его и уводит фокус;
                    // отменяет окно только второй Esc без поиска.
                    let was_selected = self.selected;
                    self.search_query.clear();
                    self.search_active = false;
                    self.selected = was_selected.min(self.choices.len().saturating_sub(1));
                    ctx.memory_mut(|m| m.surrender_focus(search_id()));
                    self.apply_height(ctx, false);
                }
                // Помощь обрабатывается выше; сюда CloseHelp не доходит.
                EscapeAction::CloseHelp | EscapeAction::CloseWindow => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            return;
        }
        if f1 {
            // Закрепление только на сессию показа; старт окна — не закреплено.
            self.pinned = !self.pinned;
            self.apply_window_level(ctx);
            return;
        }
        if copy {
            // Молча, без визуального подтверждения (как mortenn CopyUrl):
            // копируется показанный настоящий адрес (очищенный или
            // до-очистный по «Оригиналу»); запуск при этом может идти через
            // исходную обёртку — она видна подписью режима и подсказкой.
            ctx.copy_text(self.effective_url().to_owned());
            return;
        }
        if toggle_original {
            // Явное переключение адреса запуска этого показа (настоящий /
            // исходная обёртка); без обёртки клавиша ничего не делает.
            // Высота следует за видимостью строки очистки.
            self.toggle_open_wrapper();
            let search_visible = self.search_visible();
            self.apply_height(ctx, search_visible);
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

    /// Поле правки полного адреса вместо шапки: слот favicon 16 у подтверждённого
    /// адреса (origin черновика не дёргаем вопросами на каждую клавишу — новый
    /// favicon подтянется после подтверждения шапкой), моноширинное поле на всю
    /// ширину, в фокусе — акцент. Фокус по `url_edit_focus_pending` просит
    /// первый же кадр поля. Возвращает ответ поля.
    fn url_edit_row(
        ui: &mut egui::Ui,
        p: &Palette,
        value: &mut String,
        favicon_url: &str,
        focus_pending: &mut bool,
    ) -> egui::Response {
        let id = url_edit_id();
        if *focus_pending {
            *focus_pending = false;
            ui.ctx().memory_mut(|m| m.request_focus(id));
        }
        let focused = ui.memory(|m| m.has_focus(id));
        let border = if focused { p.accent } else { p.border };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let (slot, _) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
            if let Some(tex) = crate::favicon::favicon_texture(ui.ctx(), favicon_url) {
                ui.painter().image(
                    tex.id(),
                    slot,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            }
            ui.add_space(6.0);
            let frame = egui::Frame::new()
                .fill(p.field)
                .stroke(egui::Stroke::new(1.0, border))
                .corner_radius(anvil_ui::theme::radius::CONTROL)
                .inner_margin(Margin::symmetric(8, 4));
            ui.add(
                egui::TextEdit::singleline(value)
                    .id(id)
                    .font(egui::FontId::monospace(13.0))
                    .frame(frame)
                    .desired_width((ui.available_width() - 22.0).max(80.0)),
            )
        })
        .inner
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

    /// Полный список действий читается в панели «Все клавиши»; только реально
    /// поддержанные сочетания, без выдуманных.
    fn help_items() -> &'static [(&'static [&'static str], &'static str)] {
        &[
            // Shift — момент открытия ссылки снаружи picker, не клавиша внутри
            // окна: внутри Shift+Tab и печать работают как раньше.
            (&["Shift"], "Показать выбор при открытии"),
            (&["↑", "↓"], "Выбор"),
            (&["Enter"], "Открыть"),
            (&["1–9"], "Открыть по номеру"),
            (&["Alt+1–9"], "Открыть приватно"),
            (&["Ctrl+F", "Ctrl+K"], "Поиск"),
            (&["Ctrl+C"], "Копировать ссылку"),
            (&["Ctrl+O"], "Оригинал / напрямую"),
            (&["F2"], "Изменить адрес"),
            (&["F1"], "Закрепить / открепить"),
            (&["Tab"], "Перейти к кнопкам"),
            (&["Esc"], "Закрыть"),
        ]
    }

    fn help_close_id() -> egui::Id {
        egui::Id::new("switcheroo-help-close")
    }

    fn help_item_id(index: usize) -> egui::Id {
        egui::Id::new(("switcheroo-help-item", index))
    }

    fn help_focus_id(index: usize) -> egui::Id {
        if index == 0 {
            Self::help_close_id()
        } else {
            Self::help_item_id(index - 1)
        }
    }

    fn help_backdrop_id() -> egui::Id {
        egui::Id::new("switcheroo-help-backdrop")
    }

    const HELP_PAD: f32 = 12.0;
    const HELP_HEADER_H: f32 = 24.0;
    const HELP_GAP: f32 = 8.0;
    const HELP_ROW_H: f32 = 22.0;
    const HELP_ROW_GAP: f32 = 2.0;
    const HELP_NOTE_GAP: f32 = 4.0;
    const HELP_NOTE_H: f32 = 16.0;

    /// Высота панели и оставшаяся высота прокручиваемого списка при окне
    /// `window_h`: панель не выше места над футером, шапка и примечание
    /// фиксированы, прокручивается только список.
    fn help_layout(window_h: f32, rows: usize) -> (f32, f32) {
        let rows_h =
            rows as f32 * Self::HELP_ROW_H + rows.saturating_sub(1) as f32 * Self::HELP_ROW_GAP;
        let needed = Self::HELP_PAD * 2.0
            + Self::HELP_HEADER_H
            + Self::HELP_GAP
            + rows_h
            + Self::HELP_NOTE_GAP
            + Self::HELP_NOTE_H;
        // Пол 96: даже на минимальном окне 180 панель укладывается между верхом
        // содержимого и футером, шапка остаётся видимой, список прокручивается.
        let max_h = (window_h - HINT_ZONE_H - 12.0 - 8.0).max(96.0);
        let panel_h = needed.min(max_h);
        let list_h = (panel_h
            - Self::HELP_PAD * 2.0
            - Self::HELP_HEADER_H
            - Self::HELP_GAP
            - Self::HELP_NOTE_GAP
            - Self::HELP_NOTE_H)
            .max(0.0);
        (panel_h, list_h)
    }

    /// Панель «Все клавиши»: подложка блокирует список, панель — спокойная
    /// поверхность `popup` с тенью. Шапка с крестиком и примечание фиксированы,
    /// прокручивается только список; высота панели ограничена местом над
    /// футером. Esc/крестик/клик мимо закрывают. Возвращает `true`, если
    /// панель закрыли в этом кадре.
    fn help_panel(
        ui: &mut egui::Ui,
        p: &Palette,
        lang: Lang,
        content: Rect,
        focus: usize,
        scroll_focus: bool,
    ) -> bool {
        let items = Self::help_items();
        let window_h = ui.ctx().input(|i| i.viewport_rect().height());
        let (panel_h, list_h) = Self::help_layout(window_h, items.len());
        let panel_w = 300.0_f32.min((content.width() - 28.0).max(220.0));
        let dim = if p.dark {
            egui::Color32::from_black_alpha(120)
        } else {
            egui::Color32::from_black_alpha(50)
        };
        ui.painter().rect_filled(content, CornerRadius::ZERO, dim);
        let backdrop = ui.interact(content, Self::help_backdrop_id(), Sense::CLICK);
        let mut closed = backdrop.clicked();
        let mut close_clicked = false;
        // Панель — отдельный слой у правого нижнего края над футером: обычный
        // scope внутри футера начинался бы от курсора и уезжал за низ окна.
        egui::Area::new(egui::Id::new("switcheroo-help-area"))
            .order(egui::Order::Foreground)
            .anchor(
                egui::Align2::RIGHT_BOTTOM,
                egui::vec2(-14.0, -(HINT_ZONE_H + 12.0)),
            )
            .show(ui.ctx(), |ui| {
                // Хитбокс — фактическая панель (та же panel_h), а не запас
                // выше/ниже: клик по фону не должен уходить в подложку.
                let block = Rect::from_min_size(ui.cursor().min, Vec2::new(panel_w, panel_h));
                let _ = ui.interact(block, egui::Id::new("switcheroo-help-block"), Sense::CLICK);
                egui::Frame::new()
                    .fill(p.popup)
                    .stroke(egui::Stroke::new(1.0, p.border_strong))
                    .corner_radius(anvil_ui::theme::radius::CARD)
                    .shadow(p.popup_shadow())
                    .inner_margin(Margin::same(Self::HELP_PAD as i8))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.set_width(panel_w - Self::HELP_PAD * 2.0);
                        ui.set_height((panel_h - Self::HELP_PAD * 2.0).max(0.0));
                        // Фиксированная шапка с закрытием.
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(text(lang, "Клавиши"))
                                    .font(anvil_ui::semibold(14.0))
                                    .color(p.text),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let (close_rect, _) =
                                    ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
                                let resp =
                                    ui.interact(close_rect, Self::help_close_id(), Sense::click());
                                let active = resp.hovered() || resp.has_focus();
                                let color = if active { p.text } else { p.weak };
                                if active {
                                    ui.painter().rect_filled(
                                        close_rect,
                                        CornerRadius::same(anvil_ui::theme::radius::CONTROL),
                                        p.hover,
                                    );
                                }
                                anvil_ui::icons::paint(
                                    ui.painter(),
                                    Rect::from_center_size(close_rect.center(), Vec2::splat(14.0)),
                                    Icon::Close,
                                    color,
                                );
                                widgets::focus_ring(
                                    ui,
                                    close_rect,
                                    &resp,
                                    anvil_ui::theme::radius::CONTROL,
                                );
                                let resp = resp
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(text(lang, "Закрыть помощь"));
                                close_clicked = resp.clicked()
                                    || crate::switcheroo_ui::keyboard_activated(ui, &resp);
                                resp.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::WidgetType::Button,
                                        true,
                                        text(lang, "Закрыть помощь"),
                                    )
                                });
                            });
                        });
                        ui.add_space(Self::HELP_GAP);
                        // Общая колонка текста под самый широкий набор
                        // (Ctrl+F Ctrl+K): описания начинаются на одном x.
                        let keys_width = items
                            .iter()
                            .map(|(keys, _)| {
                                let mut width = 0.0;
                                for (i, key) in keys.iter().enumerate() {
                                    if i > 0 {
                                        width += 4.0;
                                    }
                                    width += ui
                                        .painter()
                                        .layout_no_wrap(
                                            (*key).to_string(),
                                            FontId::monospace(11.5),
                                            p.weak,
                                        )
                                        .size()
                                        .x
                                        + 10.0;
                                }
                                width
                            })
                            .fold(0.0, f32::max);
                        let rows_h = items.len() as f32 * Self::HELP_ROW_H
                            + items.len().saturating_sub(1) as f32 * Self::HELP_ROW_GAP;
                        let focus_offset = if scroll_focus && focus > 0 && list_h > 0.0 {
                            let top = (focus - 1) as f32 * (Self::HELP_ROW_H + Self::HELP_ROW_GAP);
                            (top - (list_h - Self::HELP_ROW_H) / 2.0)
                                .clamp(0.0, (rows_h - list_h).max(0.0))
                        } else {
                            0.0
                        };
                        let mut scroll = egui::ScrollArea::vertical()
                            .id_salt("switcheroo-help-list")
                            .max_height(list_h)
                            .min_scrolled_height(0.0)
                            .auto_shrink([false, false]);
                        if scroll_focus && focus > 0 {
                            scroll = scroll.vertical_scroll_offset(focus_offset);
                        }
                        scroll.show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.set_width(ui.available_width());
                            for (i, (keys, label)) in items.iter().enumerate() {
                                let (row_rect, _) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), Self::HELP_ROW_H),
                                    Sense::hover(),
                                );
                                let resp = ui.interact(
                                    row_rect,
                                    Self::help_item_id(i),
                                    Sense::focusable_noninteractive(),
                                );
                                let row_focused = resp.has_focus() || focus == i + 1;
                                if row_focused {
                                    ui.painter().rect_filled(
                                        row_rect,
                                        CornerRadius::same(anvil_ui::theme::radius::CONTROL),
                                        p.hover,
                                    );
                                    if resp.has_focus() {
                                        resp.scroll_to_me(Some(Align::Center));
                                    }
                                }
                                if row_focused {
                                    widgets::focus_ring(
                                        ui,
                                        row_rect,
                                        &resp,
                                        anvil_ui::theme::radius::CONTROL,
                                    );
                                }
                                let key_rect = Rect::from_min_size(
                                    row_rect.min,
                                    Vec2::new(keys_width, Self::HELP_ROW_H),
                                );
                                let mut key_ui = ui.new_child(
                                    egui::UiBuilder::new()
                                        .max_rect(key_rect)
                                        .layout(Layout::left_to_right(Align::Center)),
                                );
                                key_ui.spacing_mut().item_spacing.x = 4.0;
                                for key in *keys {
                                    let _ = widgets::kbd(&mut key_ui, key);
                                }
                                let label_x = row_rect.left() + keys_width + 8.0;
                                let label_max = (row_rect.right() - label_x - 4.0).max(20.0);
                                let fitted = crate::settings::fit_to_width(
                                    ui,
                                    text(lang, label),
                                    egui::FontId::proportional(13.0),
                                    label_max,
                                );
                                ui.painter().text(
                                    egui::pos2(label_x, row_rect.center().y),
                                    Align2::LEFT_CENTER,
                                    fitted,
                                    egui::FontId::proportional(13.0),
                                    p.weak,
                                );
                                let accessible =
                                    format!("{}: {}", keys.join(" "), text(lang, label));
                                resp.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::WidgetType::Label,
                                        true,
                                        accessible.clone(),
                                    )
                                });
                                if i + 1 < items.len() {
                                    ui.add_space(Self::HELP_ROW_GAP);
                                }
                            }
                        });
                        ui.add_space(Self::HELP_NOTE_GAP);
                        ui.label(
                            RichText::new(text(lang, "Esc — закрыть помощь"))
                                .font(egui::FontId::proportional(11.5))
                                .color(p.faint),
                        );
                    });
            });
        if close_clicked {
            closed = true;
        }
        closed
    }

    fn statuses(browser: &Browser, lang: Lang) -> Vec<(&str, Tone)> {
        let mut items = Vec::new();
        if browser.is_default {
            items.push((text(lang, "По умолчанию"), Tone::Accent));
        }
        if !browser.exists {
            items.push((text(lang, "Путь не найден"), Tone::Warning));
        }
        items
    }

    #[cfg(test)]
    fn preview_line(lang: Lang, host: &str, browser: &str) -> String {
        text(lang, "Создастся правило: {} → {}")
            .replacen("{}", host, 1)
            .replacen("{}", browser, 1)
    }

    // Адаптер строки браузера: все параметры — состояние одного показа,
    // собирать отдельную структуру ради сигнатуры не стали.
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
        profile_count: Option<(usize, crate::switcheroo_ui::CountKind)>,
        mask: crate::switcheroo_ui::MaskKind,
        mask_tip: &str,
        density: RowDensity,
    ) {
        let browser = row.browser;
        let icon = row.icon;
        let statuses = Self::statuses(browser, lang);
        let (rect, act) = crate::switcheroo_ui::browser_card(
            ui,
            p,
            lang,
            &crate::switcheroo_ui::BrowserCardData {
                index: idx,
                name: &browser.name,
                icon,
                digit,
                count: profile_count,
                statuses: &statuses,
                running,
                selected,
                has_expand,
                expanded,
                mask,
                mask_tip,
                density,
                grouped: true,
            },
        );
        if selected && scroll_into_view {
            ui.scroll_to_rect(rect, Some(Align::Center));
        }
        match act {
            Some(crate::switcheroo_ui::UiAction::Activate { index }) if action.is_none() => {
                *action = Some(UiAction::Confirm(index));
            }
            Some(crate::switcheroo_ui::UiAction::Private { index }) if action.is_none() => {
                *action = Some(UiAction::ConfirmPrivate(index));
            }
            Some(crate::switcheroo_ui::UiAction::ToggleExpand { .. }) if action.is_none() => {
                *action = Some(UiAction::ToggleExpand(expand_key.to_string()));
            }
            Some(crate::switcheroo_ui::UiAction::Folder { .. }) => {
                crate::browsers::open_browser_folder(&browser.exe, browser.exists);
            }
            _ => {}
        }
    }

    /// Предсобранные данные строки-подстроки (профиль или контейнер) для
    /// панельного и плоского путей рендера — подготовка данных общая,
    /// отрисовка одна (paint_sub).
    fn sub_paint_data(
        &mut self,
        ctx: &egui::Context,
        idx: usize,
        digit: Option<usize>,
        density: RowDensity,
    ) -> SubPaint {
        let choice = self.choices[idx].clone();
        let browser = self.browsers[choice.browser].clone();
        let norm = crate::browsers::normalize_exe(&browser.exe);
        let disc = self.discovered.get(&norm);
        let prefs = self.config.profiles_for(&norm).cloned();
        let prefs_ref = prefs.as_ref();
        match choice.kind {
            crate::profiles::ChoiceKind::Profile => {
                let pid = choice.profile.as_deref().unwrap_or("").to_string();
                let profile = disc.and_then(|d| d.profile_by_id(&pid));
                let (name, mono) = match profile {
                    Some(prof) => (prof.name.clone(), prof.id.clone()),
                    None => (pid.clone(), String::new()),
                };
                let eff_id = prefs_ref
                    .and_then(|pr| pr.default.clone())
                    .filter(|id| disc.is_some_and(|d| d.profile_by_id(id).is_some()))
                    .or_else(|| {
                        disc.and_then(|d| {
                            d.profiles
                                .iter()
                                .find(|x| x.native_default)
                                .map(|x| x.id.clone())
                        })
                    })
                    .or_else(|| disc.and_then(|d| d.profiles.first().map(|x| x.id.clone())));
                let cont_count = disc.map_or(0, |d| {
                    d.containers_of(&pid)
                        .iter()
                        .filter(|c| {
                            !prefs_ref.is_some_and(|pr| {
                                pr.hidden_containers
                                    .iter()
                                    .any(|(prof, cont)| prof == &pid && cont == &c.id)
                            })
                        })
                        .count()
                });
                let avatar = profile
                    .and_then(|prof| self.avatars.texture_for_profile(ctx, &browser.exe, prof));
                let (mask, mask_tip) = self.privacy_mask(&choice);
                SubPaint {
                    idx,
                    indent: PROFILE_SHIFT,
                    name,
                    mono,
                    default_badge: eff_id.as_deref() == Some(pid.as_str()),
                    has_expand: cont_count > 0,
                    expanded: self.expanded_profiles.contains(&format!("{norm}|{pid}")),
                    expand_key: format!("{norm}|{pid}"),
                    avatar,
                    dot: None,
                    digit,
                    container_count: (cont_count > 0).then_some(cont_count),
                    selected: idx == self.selected,
                    is_profile: true,
                    is_container: false,
                    profile_id: pid,
                    // Маска по гейту приватного запуска этого выбора: рабочая
                    // тем же путём, что Alt+цифра; приглушённая с причиной —
                    // контейнер по умолчанию и браузер без флага.
                    mask,
                    mask_tip,
                }
            }
            crate::profiles::ChoiceKind::Container => {
                let pid = choice.profile.as_deref().unwrap_or("").to_string();
                let cid = choice.container.as_deref().unwrap_or("").to_string();
                let cname = disc
                    .and_then(|d| d.container_by_id(&pid, &cid))
                    .map(|c| c.name.clone())
                    .unwrap_or_else(|| cid.clone());
                let dot = disc
                    .and_then(|d| d.container_by_id(&pid, &cid))
                    .and_then(|c| c.color.as_deref())
                    .and_then(crate::profiles::container_color_hex)
                    .map(|(r, g, b)| egui::Color32::from_rgb(r, g, b));
                let (mask, mask_tip) = self.privacy_mask(&choice);
                SubPaint {
                    idx,
                    indent: PROFILE_SHIFT + density.icon_slot + 8.0,
                    name: cname,
                    mono: String::new(),
                    default_badge: false,
                    has_expand: false,
                    expanded: false,
                    expand_key: String::new(),
                    avatar: None,
                    dot,
                    digit,
                    container_count: None,
                    selected: idx == self.selected,
                    is_profile: false,
                    is_container: true,
                    profile_id: pid,
                    mask,
                    mask_tip,
                }
            }
            crate::profiles::ChoiceKind::Browser => SubPaint {
                idx,
                indent: 0.0,
                name: String::new(),
                mono: String::new(),
                default_badge: false,
                has_expand: false,
                expanded: false,
                expand_key: String::new(),
                avatar: None,
                dot: None,
                digit,
                container_count: None,
                selected: idx == self.selected,
                is_profile: false,
                is_container: false,
                profile_id: String::new(),
                mask: crate::switcheroo_ui::MaskKind::Hidden,
                mask_tip: String::new(),
            },
        }
    }

    /// Отрисовка одной подстроки по предсобранным данным (панель и плоский путь).
    #[allow(clippy::too_many_arguments)]
    fn paint_sub(
        ui: &mut egui::Ui,
        p: &Palette,
        lang: Lang,
        sub: &SubPaint,
        scroll_into_view: bool,
        action: &mut Option<UiAction>,
        density: RowDensity,
    ) {
        Self::sub_row(
            ui,
            p,
            sub.idx,
            sub.selected,
            lang,
            scroll_into_view,
            action,
            sub.indent,
            &sub.name,
            &sub.mono,
            sub.default_badge,
            sub.has_expand,
            sub.expanded,
            &sub.expand_key,
            sub.avatar.as_ref(),
            sub.dot,
            sub.digit,
            sub.container_count,
            sub.mask,
            &sub.mask_tip,
            sub.is_container,
            density,
        );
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
        mask_kind: crate::switcheroo_ui::MaskKind,
        mask_tip: &str,
        is_container: bool,
        density: RowDensity,
    ) {
        let response = widgets::list_row(
            ui,
            ui.make_persistent_id(("switcheroo-profile-row", idx)),
            selected,
            density.subrow_h,
            name,
        );
        if selected && scroll_into_view {
            response.scroll_to_me(Some(Align::Center));
        }
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        // Child UI без advance_cursor: строка уже выделена list_row, а
        // scope_builder сдвинул бы родителя на высоту содержимого (16 px) и
        // ряды наезжали бы друг на друга.
        let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(response.rect));
        child_ui.horizontal(|ui| {
            // Слот-бокс по плотности у каждой подстроки (колонка браузера + indent:
            // профиль +PROFILE_SHIFT, контейнер ещё слот+8): бокс raised/card —
            // аватар внутри со скруглением, инициал имени без фото, точка
            // контейнера по центру бокса; имя всегда с одной x.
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
            // Сетка та же, что у браузеров: цифра, маска 32 в уже выделенной
            // зоне, шеврон 28. Клик по маске — приватный запуск этого же
            // выбора тем же путём, что Alt+цифра (для контейнера — гейт
            // confirm_with с сообщением об ограничении, без запуска).
            let rail = crate::switcheroo_ui::row_rail(
                ui,
                p,
                lang,
                response.rect,
                digit,
                mask_kind,
                mask_tip,
                p.card,
                has_expand.then_some(expanded),
                text(lang, "Контейнеры"),
                name,
                idx,
            );
            if rail.private_clicked && action.is_none() {
                *action = Some(UiAction::ConfirmPrivate(idx));
            }
            if rail.chevron_clicked && action.is_none() {
                *action = Some(UiAction::ToggleExpand(expand_key.to_string()));
            }
            let name_x = response.rect.left() + 12.0 + indent + density.icon_slot + 8.0;
            let text_area = Rect::from_min_max(
                egui::pos2(name_x, response.rect.top() + 2.0),
                egui::pos2(rail.text_right, response.rect.bottom() - 2.0),
            );
            let mut items: Vec<(String, egui::Color32)> = Vec::new();
            if is_container {
                // Видимая причина у самой строки; точная подсказка — по имени ниже.
                items.push((text(lang, "Нужно расширение").to_string(), Tone::Warning.color(p)));
            }
            if default_badge {
                items.push((text(lang, "Основной").to_string(), p.accent_text));
            }
            if let Some(n) = container_count {
                items.push((
                    crate::switcheroo_ui::count_label(
                        lang,
                        crate::switcheroo_ui::CountKind::Containers,
                        n,
                    ),
                    p.weak,
                ));
            }
            let name_font = if selected {
                anvil_ui::semibold(density.profile_name_size)
            } else {
                egui::FontId::proportional(density.profile_name_size)
            };
            let mono = (!mono_right.is_empty()).then_some(mono_right);
            let name_rect = crate::switcheroo_ui::two_line_text(
                ui, p, text_area, name, name_font, p.text, &items, mono,
            );
            let name_tip = if is_container {
                format!(
                    "{name}\n{}",
                    text(
                        lang,
                        "Для открытия ссылки в контейнере нужно расширение «Open external links in a container» — оно обрабатывает ext+container:; без него Firefox такой адрес не откроет."
                    )
                )
            } else {
                name.to_string()
            };
            ui.interact(
                name_rect,
                ui.make_persistent_id(("picker-sub-name", idx)),
                Sense::hover(),
            )
            .on_hover_text(name_tip);
        });
        if action.is_none() && response.clicked() {
            *action = Some(UiAction::Confirm(idx));
        }
    }
}

impl PickerApp {
    /// Обнаружение профилей цели маршрута: кэш показа для видимых браузеров,
    /// для скрытой явной цели полного набора — обнаружение по exe на месте
    /// (свои записи профилей не имеют — как у первичного запуска).
    fn route_discovered(&self, browser: &Browser) -> crate::profiles::Discovered {
        let norm = crate::browsers::normalize_exe(&browser.exe);
        if let Some(disc) = self.discovered.get(&norm) {
            return disc.clone();
        }
        if self
            .config
            .custom
            .iter()
            .any(|c| crate::config::custom_norm(&c.command) == norm)
        {
            crate::profiles::Discovered::default()
        } else {
            crate::profiles::discover(browser)
        }
    }

    /// Принятый по IPC адрес: сброс запоминания и поиска, единое ядро решает
    /// как в run_url — прямой запуск по правилу или запасной настройке при
    /// доступной цели → запуск и закрытие (`true`), «Не открывать» →
    /// закрытие без запуска, иначе новый URL с предвыбором цели решения
    /// и пересчётом высоты.
    fn apply_incoming_message(
        &mut self,
        ctx: &egui::Context,
        message: crate::ipc::Incoming,
    ) -> bool {
        // Локальный файл получателя гейтится по настройкам именно этого
        // показа: выключенное распознавание и несуществующий/негодный путь
        // принятое сообщение отклоняют целиком — текущий адрес, черновик
        // правки и всё остальное остаются как были.
        {
            let cwd = std::env::current_dir().ok();
            match crate::file_link::gate(&message.url, self.config.local_files, cwd.as_deref()) {
                crate::file_link::FileGate::Disabled => {
                    eprintln!("switcheroo: ignoring local-file message (disabled in settings)");
                    return false;
                }
                crate::file_link::FileGate::Rejected => {
                    eprintln!(
                        "switcheroo: ignoring local-file message (missing or not allowed): {}",
                        message.url
                    );
                    return false;
                }
                crate::file_link::FileGate::NotFile | crate::file_link::FileGate::Ready(_) => {}
            }
        }
        // Принятый адрес побеждает и незавершённую правку (last wins,
        // как между самими адресами): черновик выбрасывается, поле
        // закрыто, фокус из него убран до замены адреса ниже.
        self.editing_url = false;
        self.url_edit_error = None;
        self.url_edit_focus_pending = false;
        ctx.memory_mut(|m| m.surrender_focus(url_edit_id()));
        // Единая подготовка входа: распаковка обёртки, затем очистка
        // внутреннего адреса тем же путём, что у CLI; источник и Shift —
        // из сообщения. Контекст, очищенное состояние и обёртка этого
        // адреса заменяют прежние целиком: прежний источник, оригинал и
        // режимы переключателей в новый показ не протекают.
        let raw_url = message.url.clone();
        let prepared = PreparedUrl::from_message(&message, &self.config);
        self.original_url = prepared
            .cleaned
            .changed()
            .then(|| prepared.cleaned.original.clone());
        self.removed_params = prepared.cleaned.removed.clone();
        self.use_original = false;
        self.wrapper_url = prepared
            .wrapped
            .is_some()
            .then_some(prepared.wrapper_raw.clone());
        self.wrapped_outlook = prepared.wrapped_outlook();
        self.open_wrapper = prepared.open_wrapper;
        self.source_exe = prepared.source_exe.clone();
        self.force_picker = prepared.force_picker;
        // Принятый по IPC адрес — источник `ipc` для журнала целиком.
        self.journal_origin = crate::journal::Source::Ipc;
        self.file_link = prepared.file.clone();
        let url = prepared.cleaned.url.clone();
        self.url = url.clone();
        self.url_edit_text = url.clone();
        self.remember = false;
        self.remember_visible_flag = remember_visible(&self.url, self.browsers.len());
        self.error = None;
        self.error_retry_privacy = false;
        self.app_preselect = None;
        self.staged_launch = None;
        self.app_privacy_declined = None;
        // Новый адрес — новый показ по смыслу: прежний успешный запуск и его
        // ошибка сохранения к нему не относятся.
        self.launched = false;
        self.save_error = None;
        self.warning_on = false;
        self.search_query.clear();
        self.search_active = false;
        self.help_open = false;
        self.help_focus = 0;
        self.help_scroll_focus = false;
        ctx.memory_mut(|m| m.surrender_focus(search_id()));
        // Каждое плечо решения присваивает предвыбор или завершает показ (`Suppress`/успешный запуск).
        let preselect_browser: Option<usize>;
        let mut app_exact_idx: Option<usize> = None;
        // Локальный файл маршрутизируется только правилами папок: доменные
        // правила, ничьи и запасная настройка к нему не применяются.
        if self.file_link.is_some() {
            return self.apply_file_message(ctx);
        }
        // Единое ядро маршрута — то же, что у CLI-входа (`main::route_once`
        // и `no_match::decide_resolution`): полный адрес + источник принятого
        // сообщения; спрашивающая ничья — окно только с её вариантами
        // (фильтр ниже пересчитает `sync_tie_for_url`), без прямого запуска
        // и без запасной настройки, Shift и буфер — тот же показ.
        // Кандидаты — полный набор показа (`all_browsers`, включая скрытые
        // явные цели), видимость — по списку окна, запущенность — свежий
        // снимок процессов на этот запрос, а не снимок показа: набор
        // запущенных мог измениться, пока окно было открыто. Правило старше
        // запасной настройки, Shift старше обоих; «Не открывать» гасит
        // запуск и здесь. Окно приложения несёт только совпавшее правило
        // (`app_window` решения) и только его точный предвыбор: `app_preselect`
        // сброшен выше на новый адрес целиком, запасной запуск намерения
        // не ставит.
        let resolution = crate::rules::resolution_for_url_source(
            &url,
            &self.config.rules,
            self.source_exe.as_deref(),
        );
        // Этап после выбора правила — тот же, что у CLI-входа: ровно одно
        // применение к принятому подготовленному адресу, результат заново
        // не маршрутизируется. Спрашивающая ничья этап пропускает;
        // протокольный прямой запуск без Shift закрывает показ успехом
        // (как прямой браузерный ниже), http-этап несёт `staged_launch`
        // в запуск окна, негодный этап — только строка в журнал без адреса.
        let staged = if crate::url_rewrite::stage_applies(
            self.config.ask_on_rule_tie,
            resolution.is_tie(),
        ) {
            resolution
                .winner_rule()
                .map(|rule| (rule, crate::rules::stage_for_rule(&url, rule)))
        } else {
            None
        };
        if let Some((rule, outcome)) = &staged
            && rule.action == crate::rules::RuleAction::Open
            && !self.force_picker
        {
            match outcome {
                crate::url_rewrite::StageOutcome::Protocol { .. } => {
                    let proto_url = outcome.direct_url().unwrap_or_default().to_string();
                    let prefix = rule.protocol.as_deref().unwrap_or_default();
                    // Журнал этапа по IPC (#13×#14): исход открытия адреса
                    // приложения; адрес санитизируется ядром журнала.
                    let journal_protocol = |result: &str| {
                        if self.config.journal_enabled {
                            crate::journal::record(&crate::journal::JournalEntry::now(
                                crate::journal::Source::Ipc,
                                &url,
                                &proto_url,
                                crate::journal::DECISION_RULE,
                                Some(&rule.pattern),
                                None,
                                result,
                            ));
                        }
                    };
                    match crate::url_rewrite::open_protocol_url(&proto_url, prefix) {
                        Ok(()) => {
                            journal_protocol(crate::journal::RESULT_LAUNCHED);
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            return true;
                        }
                        Err(err) => {
                            eprintln!("switcheroo: protocol launch failed: {err}");
                            journal_protocol(crate::journal::RESULT_FAILED);
                        }
                    }
                }
                crate::url_rewrite::StageOutcome::Invalid { reason } => {
                    eprintln!("switcheroo: rule stage failed: {reason:?}");
                }
                crate::url_rewrite::StageOutcome::Http { .. }
                | crate::url_rewrite::StageOutcome::NoStage => {}
            }
        }
        if let Some((_, outcome)) = &staged {
            self.staged_launch = outcome.picker_http_url();
        }
        let running_names = crate::running::snapshot_running_names();
        self.running = crate::running::running_flags(
            &self
                .browsers
                .iter()
                .map(|b| b.exe.clone())
                .collect::<Vec<_>>(),
            &running_names,
        );
        let visible_norms: std::collections::HashSet<String> = self
            .browsers
            .iter()
            .map(|b| crate::browsers::normalize_exe(&b.exe))
            .collect();
        let candidates =
            crate::no_match::candidates_from(&self.all_browsers, &visible_norms, &running_names);
        let decision = crate::no_match::decide_resolution(
            &resolution,
            self.config.ask_on_rule_tie,
            self.force_picker,
            self.config.no_match,
            self.config.no_match_fallback.as_ref(),
            &candidates,
            |target: &str, profile: Option<&crate::rules::ProfileRef>| {
                let Some(browser) = self
                    .all_browsers
                    .iter()
                    .find(|b| crate::browsers::normalize_exe(&b.exe) == target)
                else {
                    return false;
                };
                let disc = self.route_discovered(browser);
                let prefs = self.config.profiles_for(target).cloned();
                let synthetic = crate::rules::Rule {
                    pattern: String::new(),
                    target: target.to_string(),
                    enabled: true,
                    profile: profile.cloned(),
                    action: crate::rules::RuleAction::Open,
                    source_exe: None,
                    app_window: false,
                    rewrite: None,
                    protocol: None,
                };
                crate::profiles::resolve_rule(&synthetic, &disc, prefs.as_ref()).0
                    == crate::profiles::RuleResolve::Launch
            },
        );
        match decision {
            crate::no_match::RouteDecision::Suppress => {
                let winner = resolution.winner_rule();
                self.journal_record(
                    &raw_url,
                    crate::journal::DECISION_RULE,
                    winner.map(|rule| rule.pattern.as_str()),
                    winner.map(|rule| rule.target.as_str()),
                    crate::journal::RESULT_SUPPRESSED,
                );
                // «Не открывать» без Shift: запуск завершён без открытия —
                // окно закрывается, как завершает маршрут CLI-входа.
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return true;
            }
            crate::no_match::RouteDecision::Direct {
                target,
                profile,
                cause,
                app_window,
            } => {
                // Цель ищется в полном наборе: скрытая явная цель (правило
                // или запасной браузер) запускается и отсюда, как с
                // первичного входа; предвыбор в окне — только видимой.
                preselect_browser = self
                    .browsers
                    .iter()
                    .position(|b| crate::browsers::normalize_exe(&b.exe) == target);
                if let Some(browser) = self
                    .all_browsers
                    .iter()
                    .find(|b| crate::browsers::normalize_exe(&b.exe) == target)
                    .cloned()
                {
                    let disc = self.route_discovered(&browser);
                    let prefs = self.config.profiles_for(&target).cloned();
                    let synthetic = crate::rules::Rule {
                        pattern: String::new(),
                        target: target.clone(),
                        enabled: true,
                        profile: profile.clone(),
                        action: crate::rules::RuleAction::Open,
                        source_exe: None,
                        app_window: false,
                        rewrite: None,
                        protocol: None,
                    };
                    let (status, resolved) =
                        crate::profiles::resolve_rule(&synthetic, &disc, prefs.as_ref());
                    if status == crate::profiles::RuleResolve::Launch {
                        let is_custom = self.choice_is_custom(&target);
                        let gate = if app_window {
                            crate::profiles::app_gate_resolved(
                                &resolved,
                                &disc,
                                &browser.exe,
                                is_custom,
                                true,
                            )
                        } else {
                            crate::profiles::AppGate::Allowed
                        };
                        match gate {
                            crate::profiles::AppGate::Allowed => {
                                // Намерение окна приложения уцелевает показом
                                // только после отказа спауна поддерживаемого
                                // запуска; заблокированный гейт его не ставит.
                                if app_window && let Some(bi) = preselect_browser {
                                    self.app_preselect = Some(AppPreselect {
                                        browser: bi,
                                        profile: profile.clone(),
                                    });
                                }
                                let launch_url = self.launch_url().to_string();
                                let transformed = resolved
                                    .container_name
                                    .as_ref()
                                    .map(|name| crate::profiles::container_url(&launch_url, name));
                                let launch_result = if app_window {
                                    crate::browsers::launch_app_choice(
                                        &browser,
                                        &launch_url,
                                        &resolved.args,
                                        &current_env(),
                                    )
                                } else {
                                    crate::browsers::launch_choice(
                                        &browser,
                                        &launch_url,
                                        &resolved.args,
                                        transformed.as_deref(),
                                        &current_env(),
                                    )
                                };
                                match launch_result {
                                    Ok(_child) => {
                                        if !app_window {
                                            self.journal_record(
                                                &raw_url,
                                                crate::journal::direct_decision_label(cause),
                                                (cause == crate::no_match::DirectCause::Rule)
                                                    .then(|| resolution.winner_rule())
                                                    .flatten()
                                                    .map(|rule| rule.pattern.as_str()),
                                                Some(target.as_str()),
                                                crate::journal::RESULT_LAUNCHED,
                                            );
                                        }
                                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                        return true;
                                    }
                                    Err(err) => {
                                        let what = match cause {
                                            crate::no_match::DirectCause::Rule => "rule",
                                            crate::no_match::DirectCause::OnlyRunningBrowser => {
                                                "only-running fallback"
                                            }
                                            crate::no_match::DirectCause::FallbackBrowser => {
                                                "fallback browser"
                                            }
                                        };
                                        eprintln!("switcheroo: {what} launch failed: {err}");
                                        if !app_window {
                                            self.journal_record(
                                                &raw_url,
                                                crate::journal::direct_decision_label(cause),
                                                (cause == crate::no_match::DirectCause::Rule)
                                                    .then(|| resolution.winner_rule())
                                                    .flatten()
                                                    .map(|rule| rule.pattern.as_str()),
                                                Some(target.as_str()),
                                                crate::journal::RESULT_FAILED,
                                            );
                                        }
                                    }
                                }
                            }
                            crate::profiles::AppGate::BlockedByContainer => {
                                eprintln!(
                                    "switcheroo: app window in a container is unavailable \
                                     for this rule; falling back to the picker"
                                );
                            }
                            crate::profiles::AppGate::BlockedUnknownBrowser => {
                                eprintln!(
                                    "switcheroo: app window is not supported for this \
                                     browser; falling back to the picker"
                                );
                            }
                        }
                    }
                }
            }
            crate::no_match::RouteDecision::Picker {
                preselect,
                app_window,
                reason,
            } => {
                let label = crate::journal::picker_decision_label(
                    reason,
                    resolution.winner_rule().is_some(),
                    self.config.no_match,
                );
                let rule_pattern = if label == crate::journal::DECISION_RULE_TIE {
                    resolution
                        .tied_rules()
                        .first()
                        .map(|hit| hit.rule.pattern.as_str())
                } else if label == crate::journal::DECISION_RULE {
                    resolution.winner_rule().map(|rule| rule.pattern.as_str())
                } else {
                    None
                };
                self.journal_record(
                    &raw_url,
                    label,
                    rule_pattern,
                    preselect.as_ref().map(|pre| pre.target.as_str()),
                    crate::journal::RESULT_PICKER,
                );
                preselect_browser = preselect.as_ref().and_then(|pre| {
                    self.browsers
                        .iter()
                        .position(|b| crate::browsers::normalize_exe(&b.exe) == pre.target)
                });
                // Точный выбор цели окна приложения (#9): намерение ставится
                // только поддерживаемой комбинации совпавшего правила, а
                // выбор разворачивается на точный профиль/контейнер цели —
                // строка браузера его не заменяет. Без `app_window` решения
                // (запасной режим, «Не открывать» под Shift) намерения нет.
                if app_window
                    && let Some(pre) = &preselect
                    && let Some(bi) = preselect_browser
                {
                    let browser = self.browsers[bi].clone();
                    let disc = self.route_discovered(&browser);
                    let prefs = self.config.profiles_for(&pre.target).cloned();
                    let synthetic = crate::rules::Rule {
                        pattern: String::new(),
                        target: pre.target.clone(),
                        enabled: true,
                        profile: pre.profile.clone(),
                        action: crate::rules::RuleAction::Open,
                        source_exe: None,
                        app_window: false,
                        rewrite: None,
                        protocol: None,
                    };
                    let (status, resolved) =
                        crate::profiles::resolve_rule(&synthetic, &disc, prefs.as_ref());
                    let is_custom = self.choice_is_custom(&pre.target);
                    let gate = crate::profiles::app_gate_resolved(
                        &resolved,
                        &disc,
                        &browser.exe,
                        is_custom,
                        true,
                    );
                    if status == crate::profiles::RuleResolve::Launch
                        && gate == crate::profiles::AppGate::Allowed
                    {
                        self.app_preselect = Some(AppPreselect {
                            browser: bi,
                            profile: pre.profile.clone(),
                        });
                        if let Some(target_choice) = crate::profiles::rule_target_choice(
                            bi,
                            &synthetic,
                            &disc,
                            prefs.as_ref(),
                        ) {
                            let (extra_browsers, extra_profiles) =
                                preselect_expansions(&self.browsers, Some(&target_choice));
                            self.expanded_browsers.extend(extra_browsers);
                            self.expanded_profiles.extend(extra_profiles);
                            self.rebuild_choices();
                            app_exact_idx = self.choices.iter().position(|c| {
                                c.browser == target_choice.browser
                                    && c.kind == target_choice.kind
                                    && c.profile == target_choice.profile
                                    && c.container == target_choice.container
                            });
                        }
                    }
                }
            }
        }
        self.selected = app_exact_idx
            .or_else(|| {
                preselect_browser.and_then(|bi| {
                    self.choices.iter().position(|c| {
                        c.browser == bi && c.kind == crate::profiles::ChoiceKind::Browser
                    })
                })
            })
            .unwrap_or(0);
        // Ничья принятого адреса заменяет прежний фильтр целиком (новый
        // показ): варианты разворачиваются, выбор клампится в фильтр —
        // предвыбор браузера победителя (строка-родитель) при этом жив.
        self.sync_tie_for_url(false);
        let tie_now = !self.tie_targets.is_empty();
        // MRU нового адреса — как при открытии: правило сильнее, без него
        // недавний выбор этого хоста разворачивается, уходит первым и
        // выбирается сам.
        if preselect_browser.is_some() || tie_now {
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

    /// Принятый адрес — локальный файл: маршрут только по правилам папок
    /// (единое ядро `no_match` к файлам не применяется — ни доменные правила,
    /// ни запасная настройка): совпавшее правило папки без Shift запускает
    /// цель напрямую, недоступная цель и Shift — показ с предвыбором цели
    /// правила, без правила — показ без предвыбора. Возврат — как у
    /// `apply_incoming_message`: `true` — окно закрыто успешным запуском.
    /// Окна приложения у папок нет: предвыбор цели её не несёт никогда.
    fn apply_file_message(&mut self, ctx: &egui::Context) -> bool {
        let Some(file) = self.file_link.clone() else {
            return false;
        };
        // Снимок запущенности освежается на принятый адрес, как у http-ветки.
        let running_names = crate::running::snapshot_running_names();
        self.running = crate::running::running_flags(
            &self
                .browsers
                .iter()
                .map(|b| b.exe.clone())
                .collect::<Vec<_>>(),
            &running_names,
        );
        let rule = crate::file_link::file_rule_match(&self.config.file_rules, &file.path).cloned();
        let mut preselect_browser: Option<usize> = None;
        let mut exact_idx: Option<usize> = None;
        if let Some(rule) = &rule {
            preselect_browser = self
                .browsers
                .iter()
                .position(|b| crate::browsers::normalize_exe(&b.exe) == rule.target);
            let synthetic = crate::rules::Rule {
                pattern: String::new(),
                target: rule.target.clone(),
                enabled: true,
                profile: rule.profile.clone(),
                action: crate::rules::RuleAction::Open,
                source_exe: None,
                app_window: false,
                rewrite: None,
                protocol: None,
            };
            if !self.force_picker
                && let Some(browser) = self
                    .all_browsers
                    .iter()
                    .find(|b| crate::browsers::normalize_exe(&b.exe) == rule.target)
                    .cloned()
            {
                let disc = self.route_discovered(&browser);
                let prefs = self.config.profiles_for(&rule.target).cloned();
                let (status, resolved) =
                    crate::profiles::resolve_rule(&synthetic, &disc, prefs.as_ref());
                if status == crate::profiles::RuleResolve::Launch {
                    let launch_url = self.launch_url().to_string();
                    let transformed = resolved
                        .container_name
                        .as_ref()
                        .map(|name| crate::profiles::container_url(&launch_url, name));
                    match crate::browsers::launch_choice(
                        &browser,
                        &launch_url,
                        &resolved.args,
                        transformed.as_deref(),
                        &current_env(),
                    ) {
                        Ok(_child) => {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            return true;
                        }
                        Err(err) => {
                            eprintln!("switcheroo: folder rule launch failed: {err}");
                        }
                    }
                }
            }
            // Точный выбор цели (профиль/контейнер) разворачивается в показ,
            // как предвыбор правила http-ветки.
            if let Some(bi) = preselect_browser {
                let browser = self.browsers[bi].clone();
                let disc = self.route_discovered(&browser);
                let prefs = self.config.profiles_for(&rule.target).cloned();
                if let Some(target_choice) =
                    crate::profiles::rule_target_choice(bi, &synthetic, &disc, prefs.as_ref())
                {
                    let (extra_browsers, extra_profiles) =
                        preselect_expansions(&self.browsers, Some(&target_choice));
                    self.expanded_browsers.extend(extra_browsers);
                    self.expanded_profiles.extend(extra_profiles);
                    self.rebuild_choices();
                    exact_idx = self.choices.iter().position(|c| {
                        c.browser == target_choice.browser
                            && c.kind == target_choice.kind
                            && c.profile == target_choice.profile
                            && c.container == target_choice.container
                    });
                }
            }
        }
        self.selected = exact_idx
            .or_else(|| {
                preselect_browser.and_then(|bi| {
                    self.choices.iter().position(|c| {
                        c.browser == bi && c.kind == crate::profiles::ChoiceKind::Browser
                    })
                })
            })
            .unwrap_or(0);
        self.sync_tie_for_url(false);
        self.apply_height(ctx, false);
        false
    }
}

impl PickerApp {
    /// Общий logic кадра для обеих платформ: снимки — шаг снимков, иначе
    /// позиция окна, принятые по IPC адреса и клавиши. eframe зовёт его из
    /// `App::logic`, оболочка anvil-d3d — из своего `Content::ui` до отрисовки
    /// (у `Content` отдельного logic нет), порядок кадра тот же.
    fn run_logic(&mut self, ctx: &egui::Context) {
        if self.shots.is_some() {
            let _ = self.shoot_step(ctx);
        } else {
            self.capture_outer_position(ctx);
            // Принятые по каналу адреса обрабатываются по очереди; последний
            // определяет финальное состояние, прямой запуск закрывает окно.
            // Положение открытого окна здесь не трогаем: адрес меняет только
            // содержимое и высоту, позицию задаёт лишь старт показа.
            for message in crate::ipc::drain_incoming() {
                if self.apply_incoming_message(ctx, message) {
                    break;
                }
            }
            if crate::ipc::server_alive() {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
            self.handle_keys(ctx);
        }
    }

    /// Общий ui кадра для обеих платформ (тело прежнего `App::ui` без
    /// параметра frame, который тело не использовало).
    fn run_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.capture_outer_position(&ctx);
        let p = Palette::of_ctx(&ctx);
        ui.painter()
            .rect_filled(ui.max_rect(), CornerRadius::ZERO, p.bg);
        let lang = self.lang;
        if self.browsers.is_empty() || self.error.is_some() {
            self.help_open = false;
            self.help_focus = 0;
            self.help_scroll_focus = false;
        }
        let mut action: Option<UiAction> = None;
        let mut pencil_clicked = false;
        let mut url_edit_height_dirty = false;
        let mut search_dirty = false;
        let mut remember_changed = false;
        let mut cleaned_toggled = false;
        let mut empty_height_dirty = false;
        let mut warning_now = false;
        let mut link_toggle_clicked = false;
        let mut tie_toggled = false;
        egui::Frame::new()
            .fill(p.bg)
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                // item_spacing вертикальной вёрстки обнуляется: все зазоры — только
                // явные add_space констант зон, иначе футер уезжает ниже формулы
                // высоты и нижнее поле сжимается (замер: было 4.8px вместо 14).
                ui.spacing_mut().item_spacing.y = 0.0;
                let content_rect = ui.max_rect();
                // Титул: хост полужирным, путь моноширинным следом; полную ссылку
                // в подсказку вешаем hover-прямоугольником поверх строки заголовка.
                // В правке адреса титул заменяет поле полного URL (карандаш у
                // адреса и F2 сюда ведут; черновик — эффективный адрес сейчас,
                // очищенный или исходный по переключателю «Оригинал»): под полем —
                // ошибка последнего подтверждения, окно под неё выросло
                // (`URL_EDIT_ERROR_H`). Индикатор очистки на время правки прячется:
                // переключение оригинала под черновиком адрес не меняет.
                if self.editing_url {
                    let shown_url = self.effective_url().to_owned();
                    let edit_resp = Self::url_edit_row(
                        ui,
                        &p,
                        &mut self.url_edit_text,
                        &shown_url,
                        &mut self.url_edit_focus_pending,
                    );
                    // Правка черновика снимает устаревшую ошибку подтверждения:
                    // она описывала прежний текст, а не текущий.
                    if self.clear_url_edit_error_if_changed(edit_resp.changed()) {
                        url_edit_height_dirty = true;
                    }
                    if let Some(err) = self.url_edit_error {
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(err.message(lang))
                                .font(egui::FontId::proportional(12.5))
                                .color(p.danger),
                        );
                    }
                } else {
                    let line_top = ui.cursor().top();
                    let shown_url = self.effective_url().to_owned();
                    let header_actions = crate::switcheroo_ui::header(
                        ui,
                        &p,
                        lang,
                        &shown_url,
                        // Карандаш приглушён и у локального файла: правка
                        // адреса к файлам не применяется (см. `start_url_edit`).
                        !self.launched && self.file_link.is_none(),
                        // Шестерёнка активна и при пустом списке, ошибке и
                        // локальном файле; приглушена только после
                        // успешного запуска (повторный маршрут после
                        // настроек открыл бы ссылку второй раз).
                        !self.launched,
                    );
                    pencil_clicked = header_actions.pencil;
                    if header_actions.settings {
                        action = Some(UiAction::OpenSettings);
                    }
                    let line = Rect::from_min_max(
                        egui::pos2(ui.cursor().min.x, line_top),
                        egui::pos2(ui.cursor().max.x, ui.cursor().min.y),
                    );
                    // Подсказка шапки: показанный адрес; при очистке следом —
                    // исходный внутренний, у обёртки — исходная целиком и
                    // текущий режим запуска.
                    let mut header_tip = shown_url.clone();
                    if !self.use_original
                        && let Some(original_inner) = &self.original_url
                    {
                        header_tip = format!(
                            "{}\n{}",
                            header_tip,
                            text(lang, "Исходная ссылка: {}").replacen("{}", original_inner, 1)
                        );
                    }
                    if let Some(staged) = &self.staged_launch {
                        header_tip = format!(
                            "{}\n{}",
                            header_tip,
                            text(lang, "После правила: {}").replacen("{}", staged, 1)
                        );
                    }
                    if let Some(wrapper) = &self.wrapper_url {
                        header_tip = format!(
                            "{}\n{}\n{}",
                            header_tip,
                            text(lang, "Оригинал: {}").replacen("{}", wrapper, 1),
                            self.open_mode_label(lang)
                        );
                    }
                    ui.interact(line, ui.id().with("picker-url"), Sense::hover())
                        .on_hover_text(header_tip);
                    // Индикатор очистки: что удалено и действие переключения на
                    // до-очистный внутренний адрес (и обратно). Высота зоны —
                    // CLEANED_ZONE_H; строка видна в обоих режимах внутренней
                    // очистки, окно от переключения не прыгает. В режиме запуска
                    // через исходную обёртку строка скрыта: очистка к фактически
                    // уходящему адресу не применяется и не обещается.
                    if let Some(original) = self.original_url.clone().filter(|_| !self.open_wrapper)
                    {
                        ui.add_space(4.0);
                        let (action_label, action_accessible) = if self.use_original {
                            (
                                text(lang, "Очищенная").to_string(),
                                text(lang, "Показать очищенную ссылку").to_string(),
                            )
                        } else {
                            (
                                text(lang, "Оригинал").to_string(),
                                text(lang, "Показать исходную ссылку").to_string(),
                            )
                        };
                        let other_url = if self.use_original {
                            self.url.clone()
                        } else {
                            original.clone()
                        };
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let action_font = anvil_ui::semibold(12.5);
                            let action_galley = ui.painter().layout_no_wrap(
                                action_label.clone(),
                                action_font.clone(),
                                p.accent_text,
                            );
                            let action_w = action_galley.size().x.max(20.0);
                            let text_w = (ui.available_width() - action_w - 10.0).max(40.0);
                            let label_text = cleaned_indicator_text(
                                lang,
                                &self.removed_params,
                                self.use_original,
                            );
                            let fitted = crate::settings::fit_to_width(
                                ui,
                                &label_text,
                                FontId::proportional(12.5),
                                text_w,
                            );
                            let label_resp = ui.label(
                                RichText::new(fitted)
                                    .font(FontId::proportional(12.5))
                                    .color(p.weak),
                            );
                            label_resp.on_hover_text(other_url.clone());
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let (rect, response) = ui
                                    .allocate_exact_size(Vec2::new(action_w, 20.0), Sense::click());
                                ui.painter().galley(
                                    egui::pos2(
                                        rect.left(),
                                        rect.center().y - action_galley.size().y / 2.0,
                                    ),
                                    action_galley,
                                    p.accent_text,
                                );
                                let response = response
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(other_url.clone());
                                response.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::WidgetType::Button,
                                        true,
                                        action_accessible.clone(),
                                    )
                                });
                                if response.clicked()
                                    || crate::switcheroo_ui::keyboard_activated(ui, &response)
                                {
                                    cleaned_toggled = true;
                                }
                            });
                        });
                    }
                }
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
                } else if self.editing_url {
                    // Подпись слота в правке — как подтвердить и отменить;
                    // Enter здесь только подтверждает, браузер не открывает.
                    ui.label(
                        RichText::new(text(lang, "Enter — подтвердить, Esc — отмена"))
                            .font(egui::FontId::proportional(12.0))
                            .color(p.weak),
                    );
                } else {
                    // Заголовок группы — мелкий полужирный вторичный, как
                    // подписи разделов настроек («Порядок в окне выбора»).
                    // Слот подписи: слева подпись группы (с источником входа),
                    // справа у известной обёртки — режим запуска текстом кнопки:
                    // клик переключает настоящий адрес ↔ исходная обёртка (тот же
                    // Ctrl+O); высота слота не растёт. Длинная подпись с источником
                    // режется многоточием раньше режима — строка не переполняется.
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let mode_label =
                            if self.wrapper_url.is_some() || self.staged_launch.is_some() {
                                Some(self.open_mode_label(lang))
                            } else {
                                None
                            };
                        let mode_w = mode_label.as_ref().map_or(0.0, |m| {
                            ui.painter()
                                .layout_no_wrap(
                                    m.clone(),
                                    FontId::proportional(12.0),
                                    p.accent_text,
                                )
                                .size()
                                .x
                        });
                        let caption = picker_caption(lang, self.source_exe.as_deref());
                        let caption_avail = (ui.available_width() - mode_w - 14.0).max(60.0);
                        let caption_font = anvil_ui::semibold(12.0);
                        let fitted = crate::settings::fit_to_width(
                            ui,
                            &caption,
                            caption_font.clone(),
                            caption_avail,
                        );
                        let caption_resp =
                            ui.label(RichText::new(fitted).font(caption_font).color(p.weak));
                        if let Some(tip) = self.source_exe.clone().filter(|s| !s.is_empty()) {
                            caption_resp.on_hover_text(tip);
                        }
                        if let Some(mode) = mode_label {
                            let action_tip = self.toggle_action_label(lang);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let resp = ui.label(
                                    RichText::new(mode)
                                        .font(anvil_ui::semibold(12.0))
                                        .color(p.accent_text),
                                );
                                let hit = ui.interact(
                                    resp.rect,
                                    ui.make_persistent_id("picker-link-mode"),
                                    Sense::click(),
                                );
                                let hit = hit
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(action_tip.clone());
                                hit.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::WidgetType::Button,
                                        true,
                                        action_tip.clone(),
                                    )
                                });
                                if hit.clicked() {
                                    link_toggle_clicked = true;
                                }
                            });
                        }
                    });
                }
                // Строка ничьи под подписью группы (и под полем поиска,
                // когда оно занимает слот): короткое объяснение целиком,
                // «·», действие акцентом следом в ту же строку (суд
                // 96707e1: длинное объяснение с прижатым к кромке
                // действием резалось посреди слова). Полная причина —
                // в подсказке по строке. Не влезает (длинная локаль):
                // объяснение переносится целиком, действие — отдельной
                // строкой справа с полем 8 от кромки; высота зоны —
                // `tie_banner_height` в формуле окна. В правке скрыта.
                if self.tie_banner_visible() {
                    ui.add_space(4.0);
                    let (explain, action_label, tip) = tie_banner_texts(lang, self.tie_show_all);
                    let explain_w = ui
                        .painter()
                        .layout_no_wrap(explain.to_string(), FontId::proportional(12.5), p.weak)
                        .size()
                        .x;
                    let action_w = ui
                        .painter()
                        .layout_no_wrap(
                            action_label.to_string(),
                            anvil_ui::semibold(12.5),
                            p.accent_text,
                        )
                        .size()
                        .x;
                    let sep_w = ui
                        .painter()
                        .layout_no_wrap("·".to_string(), FontId::proportional(12.5), p.weak)
                        .size()
                        .x;
                    // Зазоры 8 по бокам «·» и запас 8 справа от кромки контента.
                    let one_line =
                        explain_w + 8.0 + sep_w + 8.0 + action_w <= ui.available_width() - 8.0;
                    if one_line {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            ui.label(
                                RichText::new(explain)
                                    .font(FontId::proportional(12.5))
                                    .color(p.weak),
                            )
                            .on_hover_text(tip);
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("·")
                                    .font(FontId::proportional(12.5))
                                    .color(p.weak),
                            );
                            ui.add_space(8.0);
                            if Self::tie_action(ui, &p, action_label) {
                                tie_toggled = true;
                            }
                        });
                    } else {
                        ui.label(
                            RichText::new(explain)
                                .font(FontId::proportional(12.5))
                                .color(p.weak),
                        )
                        .on_hover_text(tip);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(8.0);
                            if Self::tie_action(ui, &p, action_label) {
                                tie_toggled = true;
                            }
                        });
                    }
                }
                ui.add_space(12.0);

                let warning_text = self.remember_warning_text();
                warning_now = warning_text.is_some();
                if self.browsers.is_empty() {
                    // Пустое состояние без доступных браузеров — такая же
                    // спокойная групповая поверхность, как список (эталон
                    // настроек), а не голый центр окна; тексты — по причине
                    // (нет установленных / все скрыты или удалены), под ними
                    // единственное действие — открыть настройки. Окно под
                    // кнопку выросло на `EMPTY_SETTINGS_ZONE_H` плюс замер
                    // реального низа контента (см. `empty_needed_height` ниже).
                    let (rect, _) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), ui.available_height()),
                        Sense::hover(),
                    );
                    crate::switcheroo_ui::group_surface(ui, &p, rect);
                    let (heading, note) = empty_state_texts(lang, self.empty_reason);
                    let focus_needed = !self.empty_settings_focused && self.shots.is_none();
                    let mut settings_clicked = false;
                    let mut measured_needed = 0.0;
                    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                        widgets::empty_state(ui, Icon::Window, heading, note);
                        ui.add_space(12.0);
                        ui.vertical_centered(|ui| {
                            let resp = widgets::button(
                                ui,
                                widgets::Kind::Primary,
                                None,
                                text(lang, "Открыть настройки"),
                            );
                            if focus_needed {
                                ctx.memory_mut(|m| m.request_focus(resp.id));
                            }
                            settings_clicked = resp.clicked()
                                || crate::switcheroo_ui::keyboard_activated(ui, &resp);
                        });
                        // Реальный низ контента — курсор после кнопки: от него
                        // (а не от констант формулы) считается нужная высота
                        // окна с полем `EMPTY_BOTTOM_PAD` внутри поверхности.
                        measured_needed = empty_needed_height(ui.cursor().min.y);
                    });
                    if measured_needed > self.empty_needed_h + 0.5 {
                        self.empty_needed_h = measured_needed;
                    }
                    // Окно ещё ниже нужной высоты (ресайз в пути или ручное
                    // сжатие пустого окна) — высота применяется каждый кадр,
                    // пока не дойдёт: замер абсолютный, колебаний нет.
                    self.empty_height_pending = self.empty_needed_h > 0.5
                        && ctx
                            .input(|i| i.viewport().inner_rect.map(|r| r.height()))
                            .is_some_and(|h| self.empty_needed_h > h + 0.5);
                    if self.empty_height_pending {
                        empty_height_dirty = true;
                    }
                    if focus_needed {
                        self.empty_settings_focused = true;
                    }
                    if settings_clicked {
                        action = Some(UiAction::OpenSettings);
                    }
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
                        + (if self.editing_url && self.url_edit_error.is_some() {
                            URL_EDIT_ERROR_H
                        } else {
                            0.0
                        })
                        + (if warning_now { WARNING_ZONE_H } else { 0.0 })
                        + match (&self.error, &self.save_error) {
                            (Some((name, message)), _) => error_block_height(name, message) + 16.0,
                            (None, Some(message)) => save_error_block_height(message) + 16.0,
                            (None, None) => HINT_ZONE_H,
                        };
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
                            let surface_start = ui.cursor().min;
                            let surface_w = ui.available_width();
                            // Фон группы рисуется до строк, а размер узнаётся
                            // после: резервируем форму и заполняем её в конце.
                            let list_surface =
                                (!filtered.is_empty()).then(|| ui.painter().add(egui::Shape::Noop));
                            if filtered.is_empty() {
                                let (rect, _) = ui.allocate_exact_size(
                                    Vec2::new(surface_w, EMPTY_STATE_H),
                                    Sense::hover(),
                                );
                                crate::switcheroo_ui::group_surface(ui, &p, rect);
                                ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                                    widgets::empty_state(
                                        ui,
                                        Icon::Search,
                                        text(lang, "Ничего не найдено"),
                                        text(lang, "Попробуйте другой запрос."),
                                    );
                                });
                            }
                            // Разделители внутри групповой поверхности — по
                            // 14 px от её краёв, как в эталоне настроек.
                            let group_left = surface_start.x + 14.0;
                            let group_right = surface_start.x + surface_w - 14.0;
                            let divider_at = |ui: &egui::Ui, y: f32| {
                                crate::switcheroo_ui::inset_divider(
                                    ui,
                                    &p,
                                    group_left,
                                    group_right,
                                    y,
                                );
                            };
                            // Высоты строк для рельс с панельными отступами
                            // (та же арифметика, что list_zone_height): панель есть,
                            // когда браузер развёрнут и за ним в фильтре идут его
                            // подстроки; рельсы рисуются внутри панели ниже.
                            let tops: Vec<f32> = {
                                use crate::profiles::ChoiceKind as CK;
                                let mut y = ui.cursor().top();
                                let mut tops: Vec<f32> = Vec::with_capacity(filtered.len());
                                let mut prev: Option<CK> = None;
                                let mut prev_expanded = false;
                                for (pos_i, &fi) in filtered.iter().enumerate() {
                                    let c = &self.choices[fi];
                                    if pos_i > 0 {
                                        y += match (prev, c.kind) {
                                            (Some(CK::Browser), k) if k != CK::Browser => {
                                                if prev_expanded {
                                                    LIST_GAP_GROUP + PANEL_PAD
                                                } else {
                                                    LIST_GAP_INNER
                                                }
                                            }
                                            (Some(k), CK::Browser)
                                                if k != CK::Browser && prev_expanded =>
                                            {
                                                PANEL_PAD + LIST_GAP_GROUP
                                            }
                                            (_, CK::Browser) => LIST_GAP_GROUP,
                                            _ => LIST_GAP_INNER,
                                        };
                                    }
                                    tops.push(y);
                                    y += if c.kind == CK::Browser {
                                        density.browser_h
                                    } else {
                                        density.subrow_h
                                    };
                                    if c.kind == CK::Browser {
                                        let n = crate::browsers::normalize_exe(
                                            &self.browsers[c.browser].exe,
                                        );
                                        prev_expanded = self.expanded_browsers.contains(&n);
                                    }
                                    prev = Some(c.kind);
                                }
                                tops
                            };

                            let mut pos = 0;
                            while pos < filtered.len() {
                                let idx = filtered[pos];
                                let choice = &self.choices[idx];
                                if pos > 0 && choice.kind == crate::profiles::ChoiceKind::Browser {
                                    divider_at(ui, ui.cursor().min.y + LIST_GAP_GROUP / 2.0);
                                    ui.add_space(LIST_GAP_GROUP);
                                } else if pos > 0 {
                                    // Плоская подстрока без панели (поиск отфильтровал
                                    // родителя): обычный внутренний зазор.
                                    ui.add_space(LIST_GAP_INNER);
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
                                            if disc.is_some_and(|d| d.profiles.len() > 1) {
                                                Some((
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
                                                    .unwrap_or(0),
                                                    crate::switcheroo_ui::CountKind::Profiles,
                                                ))
                                            } else {
                                                Some((
                                                    visible_containers_single,
                                                    crate::switcheroo_ui::CountKind::Containers,
                                                ))
                                            }
                                        } else {
                                            None
                                        };
                                        let (mask, mask_tip) = self.privacy_mask(choice);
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
                                            mask,
                                            &mask_tip,
                                            density,
                                        );

                                        // Панель группы: следующие подстроки этого браузера —
                                        // внутрь рамки модуля; рельсы — внутри панели до строк.
                                        {
                                            let start = pos + 1;
                                            let mut end = start;
                                            while end < filtered.len() {
                                                let cc = &self.choices[filtered[end]];
                                                if cc.kind == crate::profiles::ChoiceKind::Browser
                                                    || cc.browser != choice.browser
                                                {
                                                    break;
                                                }
                                                end += 1;
                                            }
                                            if self.expanded_browsers.contains(&norm) && end > start
                                            {
                                                divider_at(
                                                    ui,
                                                    ui.cursor().min.y + LIST_GAP_GROUP / 2.0,
                                                );
                                                ui.add_space(LIST_GAP_GROUP);
                                                let mut subs: Vec<SubPaint> = Vec::new();
                                                for (off, &choice_idx) in
                                                    filtered[start..end].iter().enumerate()
                                                {
                                                    subs.push(self.sub_paint_data(
                                                        &ctx,
                                                        choice_idx,
                                                        visible_digit(start + off),
                                                        density,
                                                    ));
                                                }
                                                crate::switcheroo_ui::expanded_panel(ui, |ui| {
                                                    let panel_left = ui.cursor().min.x;
                                                    let rail_x = panel_left
                                                        + 12.0
                                                        + PROFILE_SHIFT
                                                        + density.icon_slot / 2.0;
                                                    let rail_x_cont =
                                                        rail_x + density.icon_slot + 8.0;
                                                    if let Some(last_off) =
                                                        subs.iter().rposition(|s| s.is_profile)
                                                    {
                                                        ui.painter().vline(
                                                            rail_x,
                                                            egui::Rangef::new(
                                                                tops[pos] + density.browser_h,
                                                                tops[start + last_off]
                                                                    + density.subrow_h / 2.0,
                                                            ),
                                                            egui::Stroke::new(1.0, p.border_strong),
                                                        );
                                                    }
                                                    for (off, s) in subs.iter().enumerate() {
                                                        let cont_last = if s.is_profile
                                                            && s.has_expand
                                                        {
                                                            subs[off + 1..].iter().rposition(|x| {
                                                                x.is_container
                                                                    && x.profile_id == s.profile_id
                                                            })
                                                        } else {
                                                            None
                                                        };
                                                        if let Some(last) = cont_last {
                                                            ui.painter().vline(
                                                                rail_x_cont,
                                                                egui::Rangef::new(
                                                                    tops[start + off]
                                                                        + density.subrow_h,
                                                                    tops[start + off + 1 + last]
                                                                        + density.subrow_h / 2.0,
                                                                ),
                                                                egui::Stroke::new(
                                                                    1.0,
                                                                    p.border_strong,
                                                                ),
                                                            );
                                                        }
                                                    }
                                                    for (off, s) in subs.iter().enumerate() {
                                                        if off > 0 {
                                                            ui.add_space(LIST_GAP_INNER);
                                                        }
                                                        Self::paint_sub(
                                                            ui,
                                                            &p,
                                                            lang,
                                                            s,
                                                            self.pending_scroll,
                                                            &mut action,
                                                            density,
                                                        );
                                                    }
                                                });
                                                pos = end;
                                                continue;
                                            }
                                        }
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
                                        let (mask, mask_tip) = self.privacy_mask(choice);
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
                                            mask,
                                            &mask_tip,
                                            false,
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
                                        let (mask, mask_tip) = self.privacy_mask(choice);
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
                                            mask,
                                            &mask_tip,
                                            true,
                                            density,
                                        );
                                    }
                                }
                                pos += 1;
                            }
                            if let Some(shape) = list_surface {
                                let rect = Rect::from_min_size(
                                    surface_start,
                                    Vec2::new(surface_w, ui.cursor().min.y - surface_start.y),
                                );
                                ui.painter().set(
                                    shape,
                                    egui::Shape::Rect(egui::epaint::RectShape::new(
                                        rect,
                                        CornerRadius::same(anvil_ui::theme::radius::CARD),
                                        p.card,
                                        egui::Stroke::new(
                                            1.0,
                                            crate::switcheroo_ui::surface_border(&p),
                                        ),
                                        egui::StrokeKind::Inside,
                                    )),
                                );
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
                    // Субъект превью: папка файла у локального файла (длинная — серединой,
                    // карточка уже окна), хост у ссылки.
                    let preview_subject = match &self.file_link {
                        Some(file) => elide_preview_folder(&file.folder),
                        None => crate::rules::host_of(&self.url),
                    };
                    let preview = if self.remember {
                        self.choices.get(self.selected).and_then(|c| {
                            self.browsers
                                .get(c.browser)
                                .map(|b| (preview_subject.clone(), b.name.clone()))
                        })
                    } else {
                        None
                    };
                    if crate::switcheroo_ui::remember_card(
                        ui,
                        &p,
                        lang,
                        &mut self.remember,
                        preview.as_ref().map(|(h, b)| (h.as_str(), b.as_str())),
                        warning_text.as_deref(),
                        self.file_link.is_some(),
                    ) {
                        remember_changed = true;
                    }
                }

                if let Some((name, message)) = &self.error.clone() {
                    ui.add_space(6.0);
                    egui::Frame::new()
                        .fill(p.soft(p.danger))
                        .stroke(egui::Stroke::new(1.0, p.danger.gamma_multiply(0.35)))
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
                } else if let Some(message) = &self.save_error.clone() {
                    // Браузер уже открыт успешно, но запись запомненного
                    // правила отказала: запуск от сохранения отделён, окно
                    // не закрыто. Повтор — только запись на диск, закрытие —
                    // без неё; строку/Enter здесь больше не запускают.
                    ui.add_space(6.0);
                    egui::Frame::new()
                        .fill(p.soft(p.danger))
                        .stroke(egui::Stroke::new(1.0, p.danger.gamma_multiply(0.35)))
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
                                    RichText::new(text(
                                        lang,
                                        "Браузер открыт, но правило не сохранено",
                                    ))
                                    .font(anvil_ui::semibold(14.0))
                                    .color(p.text),
                                );
                            });
                            ui.add_space(4.0);
                            widgets::mono(ui, message, None);
                            ui.add_space(8.0);
                            // Кнопки по киту: главная справа, отмена левее.
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if widgets::button(
                                    ui,
                                    widgets::Kind::Primary,
                                    None,
                                    text(lang, "Повторить сохранение"),
                                )
                                .clicked()
                                {
                                    action = Some(UiAction::RetrySave);
                                }
                                ui.add_space(8.0);
                                if widgets::button(
                                    ui,
                                    widgets::Kind::Secondary,
                                    None,
                                    text(lang, "Закрыть"),
                                )
                                .clicked()
                                {
                                    action = Some(UiAction::CloseLaunched);
                                }
                            });
                        });
                } else if !self.browsers.is_empty() {
                    // Одна строка футера; «Все клавиши» открывает панель
                    // действий, не выбирая и не запуская браузер.
                    let (footer, activated) =
                        crate::switcheroo_ui::footer_row(ui, &p, lang, self.editing_url);
                    self.help_button_id = Some(footer.id);
                    if activated && !self.help_open {
                        self.help_open = true;
                        self.help_focus = 0;
                        self.help_scroll_focus = false;
                        ctx.memory_mut(|m| m.request_focus(Self::help_close_id()));
                    }
                    if self.help_open {
                        let closed = Self::help_panel(
                            ui,
                            &p,
                            lang,
                            content_rect,
                            self.help_focus,
                            self.help_scroll_focus,
                        );
                        self.help_scroll_focus = false;
                        if closed {
                            self.close_help(&ctx);
                            ctx.memory_mut(|m| m.request_focus(footer.id));
                        }
                    }
                }
            });

        self.pending_scroll = false;
        if pencil_clicked && !self.help_open {
            // Карандаш у адреса — тот же вход в правку, что F2; после
            // успешного запуска кнопка приглушена и сюда не доходит.
            self.start_url_edit(&ctx);
        }
        if tie_toggled && !self.editing_url {
            // Переключение фильтра ничьи на этот показ — тем же обработчиком,
            // что гоняет тест клика (`on_tie_toggle_clicked`).
            self.on_tie_toggle_clicked(&ctx);
        }
        if cleaned_toggled && !self.editing_url && !self.open_wrapper {
            // Переключение очищенный/до-очистный внутренний адрес: высота окна
            // та же (строка индикатора видна в обоих режимах), только
            // запускаемый адрес. В правке и в режиме обёртки индикатор скрыт
            // и переключение не применяется. Явное «Оригинал» снимает и
            // этап правила: пользователь выбрал до-очистный адрес целиком.
            self.staged_launch = None;
            self.use_original = !self.use_original;
        }
        if link_toggle_clicked && !self.editing_url {
            // Режим запуска обёртки (подпись у шапки / Ctrl+O): высота следует
            // за видимостью строки очистки, адрес — только следующий запуск.
            self.toggle_open_wrapper();
            let search_visible = self.search_visible();
            self.apply_height(&ctx, search_visible);
        }
        if url_edit_height_dirty && self.shots.is_none() {
            // Ошибка правки снята правкой черновика: окно возвращается к
            // обычной высоте без строки ошибки.
            let search_visible = self.search_visible();
            self.apply_height(&ctx, search_visible);
        }
        if remember_changed && self.shots.is_none() {
            // Галочка меняет высоту (предпросмотр правила): окно следует за ней.
            let search_visible = self.search_visible();
            self.apply_height(&ctx, search_visible);
        }
        if search_dirty && self.shots.is_none() {
            let search_visible = self.search_visible();
            self.apply_height(&ctx, search_visible);
        }
        if empty_height_dirty {
            // Окно ниже замеренной нужной высоты пустого состояния —
            // применить её (повторяется каждый кадр, пока `inner_rect`
            // не дойдёт: замер абсолютный, колебаний нет). В снимках —
            // тоже: кадр пустых сцен ждёт конца роста (см. `shoot_step`).
            let search_visible = self.search_visible();
            self.apply_height(&ctx, search_visible);
        }
        if warning_now != self.warning_on {
            // Предупреждение в карточке появилось/ушло сменой выбранного
            // браузера: высота окна следует за строкой предупреждения.
            self.warning_on = warning_now;
            if self.shots.is_none() {
                let search_visible = self.search_visible();
                self.apply_height(&ctx, search_visible);
            }
        }
        match action {
            Some(UiAction::Confirm(idx)) => self.confirm(&ctx, idx),
            Some(UiAction::ConfirmPrivate(idx)) => self.confirm_with(&ctx, idx, true),
            Some(UiAction::Retry) => {
                self.confirm_with(&ctx, self.selected, self.error_retry_privacy)
            }
            Some(UiAction::RetrySave) => self.retry_pending_save(&ctx),
            Some(UiAction::CloseLaunched) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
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
                self.error_retry_privacy = false;
                self.app_privacy_declined = None;
                let search_visible = self.search_visible();
                self.apply_height(&ctx, search_visible);
            }
            Some(UiAction::OpenSettings) => {
                // Исход — сообщение для повторного выбора целиком (адрес,
                // источник, `force_picker`): main после закрытия окна откроет
                // настройки в этом же процессе (singleton уже наш) и вернёт
                // его тому же маршруту. Здесь ничего не запускаем и настроек
                // не перезаписываем — переход только закрывает это окно.
                // Идёт правка — сперва подтвердить черновик: исходом уходит
                // новый адрес; негодный остаётся в поле с ошибкой, настройки
                // не открываются, старый адрес молча не подменяется.
                if self.editing_url && !self.commit_url_edit(&ctx) {
                    // Правка остаётся открытой с ошибкой; действие снято.
                } else {
                    if self.shots.is_none()
                        && let Ok(mut slot) = self.outcome.lock()
                    {
                        *slot = Some(self.settings_handoff());
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            None => {}
        }
    }

    /// Общий выход для обеих платформ (тело прежнего `App::on_exit`):
    /// eframe (не-Windows) зовёт его из `on_exit`, на Windows anvil-d3d
    /// такого хука не даёт — тот же код один раз выполняет `Drop` ниже.
    fn run_exit(&mut self) {
        // Режим «Последнее положение»: единственный момент записи — закрытие
        // окна (успешный запуск, Esc, крестик — все идут сюда; прямой запуск
        // по принятому адресу — тоже). Файл перечитывается внутри записи,
        // прочие изменения с диска не затираются; снимки не пишут вовсе.
        if self.shots.is_some()
            || self.config.picker_position != crate::config::PickerPosition::Last
        {
            return;
        }
        if let Some(position) = self.last_outer_physical
            && let Err(err) = crate::config::Settings::record_picker_last_position(position)
        {
            eprintln!("switcheroo: could not save picker position: {err}");
        }
    }
}

#[cfg(not(windows))]
impl eframe::App for PickerApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.run_logic(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.run_ui(ui);
    }

    fn on_exit(&mut self) {
        self.run_exit();
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        anvil_ui::chrome::clear_color(visuals, crate::accent::MAGENTA)
    }
}

/// Windows: тот же `PickerApp` как содержимое окна anvil-d3d. Отдельного
/// logic у `Content` нет — общий `run_logic` идёт первым в кадре, как
/// `App::logic` перед `App::ui` у eframe; выход — через `Drop` ниже.
#[cfg(windows)]
impl anvil_d3d::Content for PickerApp {
    fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.run_logic(&ctx);
        self.run_ui(ui);
    }

    fn clear(&self, ctx: &egui::Context) -> egui::Color32 {
        Palette::of_ctx(ctx).bg
    }
}

/// Windows: сохранение позиции при выходе — ровно один раз, когда оболочка
/// anvil-d3d дропает содержимое после цикла (записи в `run_exit` сами
/// сторожит: снимки и режим не-«Последнее положение» не пишут).
#[cfg(windows)]
impl Drop for PickerApp {
    fn drop(&mut self) {
        self.run_exit();
    }
}

/// Обычный запуск окна выбора по сообщению (адрес + контекст входа: источник,
/// `force_picker`). Тема, язык и запоминание — из настроек
/// (по умолчанию системные из `Settings::default`), `selected` — preselect
/// строки правила при fallback после ошибки прямого запуска.
/// Возвращает код выхода и, при переходе в настройки (кнопка пустого
/// состояния или шестерёнка шапки), сообщение для повторного выбора после
/// настроек целиком — main ведёт его после окна настроек тому же маршруту
/// в этом же процессе.
pub fn run_picker(
    prepared: PreparedUrl,
    browsers: Vec<Browser>,
    all_browsers: Vec<Browser>,
    config: crate::config::Settings,
    selected: usize,
    empty_reason: Option<PickerEmptyReason>,
    journal_origin: crate::journal::Source,
) -> (ExitCode, Option<crate::ipc::Incoming>) {
    run_picker_with_preselect(
        prepared,
        browsers,
        all_browsers,
        config,
        selected,
        None,
        None,
        empty_reason,
        journal_origin,
    )
}

/// То же с предвыбором точного выбора правила («Показать выбор»): профиль/
/// контейнер разворачивается на показ, недоступный выбор откатывается к
/// строке браузера (`selected` — индекс браузера в `browsers`).
/// `app_preselect` — цель правила с окном приложения в этом показе: маршрут
/// задаёт её только для поддерживаемой комбинации.
#[allow(clippy::too_many_arguments)]
pub fn run_picker_with_preselect(
    prepared: PreparedUrl,
    browsers: Vec<Browser>,
    all_browsers: Vec<Browser>,
    config: crate::config::Settings,
    selected: usize,
    preselect: Option<crate::profiles::Choice>,
    app_preselect: Option<AppPreselect>,
    empty_reason: Option<PickerEmptyReason>,
    journal_origin: crate::journal::Source,
) -> (ExitCode, Option<crate::ipc::Incoming>) {
    crate::ipc::start_server_once();
    // Высота и MRU — по настоящему (очищенному внутреннему) адресу, как показ
    // внутри окна: карточка запоминания для `localhost`-цели не нужна, а
    // недавний выбор ищется по хосту настоящего адреса.
    let remember_row = remember_visible(&prepared.cleaned.url, browsers.len());
    let custom_norms: std::collections::HashSet<String> = config
        .custom
        .iter()
        .map(|c| crate::config::custom_norm(&c.command))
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
            .entry_for_host(&crate::rules::host_of(&prepared.cleaned.url))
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
    let mut initial_height = choices_height(
        &initial_choices,
        remember_row,
        false,
        false,
        density_of(config.picker_density),
    );
    if prepared.cleaned.changed() && !prepared.open_wrapper {
        initial_height += CLEANED_ZONE_H;
    }
    let zoom = crate::accent::zoom_factor(config.font_scale_pct());
    // Положение окна выбора из настроек (решение владельца 12.12.2026):
    // у курсора — прежнее поведение (11.12.2026), по центру экрана — центр
    // рабочей области монитора курсора, последнее положение — сохранённая
    // внешняя точка (нет её или монитор отключён — центр). Позиция считается
    // по выросшему размеру (база по плотности × zoom, как `builder_size`
    // ниже): окно создаётся при факторе 1.0 и вырастает на зум, а зум окно
    // не двигает — кламп по базе при 125/150% у края уводил окно за рабочую
    // область (J1). Недоступна — прежний центр экрана (`centered` ниже).
    let position = match config.picker_position {
        crate::config::PickerPosition::AtCursor => {
            crate::cursor_placement::picker_position(width, initial_height, zoom)
        }
        crate::config::PickerPosition::Centered => {
            crate::cursor_placement::centered_picker_position(width, initial_height, zoom)
        }
        crate::config::PickerPosition::Last => crate::cursor_placement::last_picker_position(
            config.picker_last_position,
            width,
            initial_height,
            zoom,
        ),
    };
    // Стартовый размер и границы — базовые точки × зум из настроек: окно
    // создаётся при факторе 1.0, зум ставится в конструкторе приложения
    // (см. `accent::builder_size`); после зума в окне те же точки, что при
    // 100%, только пиксели крупнее (дефект D-A аудита HC/масштаба). База —
    // ширина по плотности (440/560) × высота плотности.
    let outcome: std::sync::Arc<std::sync::Mutex<Option<crate::ipc::Incoming>>> =
        std::sync::Arc::new(std::sync::Mutex::new(None));
    let outcome_for_app = outcome.clone();
    #[cfg(windows)]
    let result = {
        // Те же значения, что у прежнего ViewportBuilder ниже: размер и
        // границы — база × zoom (`accent::builder_size`), позиция логическая
        // из `cursor_placement`, центр средствами бэкенда — только без неё.
        let size = crate::accent::builder_size([width, initial_height], zoom);
        let min_size = crate::accent::builder_size([width, 180.0], zoom);
        let max_size = crate::accent::builder_size([width, 720.0], zoom);
        let options = crate::d3d::Options {
            title: "Switcheroo".to_string(),
            size: egui::vec2(size[0], size[1]),
            min: Some(egui::vec2(min_size[0], min_size[1])),
            max: Some(egui::vec2(max_size[0], max_size[1])),
            position: position.map(|[x, y]| egui::pos2(x, y)),
            centered: position.is_none(),
            resizable: true,
            screenshot: false,
            icon: window_icon_data(),
        };
        match crate::d3d::run(options, move |ctx, window| {
            let mut app = PickerApp::new(
                ctx,
                prepared,
                browsers,
                all_browsers,
                config,
                selected,
                discovered,
                preselect,
                app_preselect,
                mru_state,
                empty_reason,
                outcome_for_app,
                journal_origin,
            );
            app.window = Some(window);
            Box::new(app) as Box<dyn anvil_d3d::Content>
        }) {
            Ok(()) => (ExitCode::SUCCESS, outcome.lock().unwrap().take()),
            Err(err) => {
                eprintln!("switcheroo: {err}");
                (ExitCode::from(1), None)
            }
        }
    };
    #[cfg(not(windows))]
    let result = {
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
                    &cc.egui_ctx,
                    prepared,
                    browsers,
                    all_browsers,
                    config,
                    selected,
                    discovered,
                    preselect,
                    app_preselect,
                    mru_state,
                    empty_reason,
                    outcome_for_app,
                    journal_origin,
                )))
            }),
        ) {
            Ok(()) => (ExitCode::SUCCESS, outcome.lock().unwrap().take()),
            Err(err) => {
                eprintln!("switcheroo: {err}");
                (ExitCode::from(1), None)
            }
        }
    };
    result
}

/// Запуск окна для снимков `--screenshot` (выдуманные браузеры).
/// Сцена настроек уходит в модуль настроек с той же очередью.
pub fn run_screenshots(shots: Shots) -> ExitCode {
    if shots.scene() == Scene::Settings {
        return crate::settings::run_screenshots(shots);
    }
    #[cfg(windows)]
    let result = {
        // Те же значения, что у прежнего ViewportBuilder ниже: окно за
        // экраном ([-4000, -4000] логических), без панели задач и без
        // изменения размера; `screenshot` — пометка оболочки D3D для снимков.
        let failed = shots.failed.clone();
        let size = shots.size;
        let options = crate::d3d::Options {
            title: "Switcheroo screenshots".to_string(),
            size: egui::vec2(size[0], size[1]),
            min: None,
            max: None,
            position: Some(egui::pos2(-4000.0, -4000.0)),
            centered: false,
            resizable: false,
            screenshot: true,
            icon: window_icon_data(),
        };
        match crate::d3d::run(options, move |ctx, window| {
            let mut app = PickerApp::shots(ctx, shots);
            app.window = Some(window);
            Box::new(app) as Box<dyn anvil_d3d::Content>
        }) {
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
    };
    #[cfg(not(windows))]
    let result = {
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
            Box::new(move |cc| Ok(Box::new(PickerApp::shots(&cc.egui_ctx, shots)))),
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
    };
    result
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
        let head = source.split("\nmod tests {").next().unwrap_or(source);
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
        // Зоны интеграции: шапка 81 (домен 25px; с поиском 94 — поле в слоте
        // подписи) + список + запоминание 102 (+предпросмотр 20) + футер 40 + поле 14.
        assert_eq!(HINT_ZONE_H, 40.0);
        assert_eq!(REMEMBER_ZONE_H, 102.0);
        assert_eq!(PREVIEW_ZONE_H, 20.0);
        assert_eq!(HEADER_H_SEARCH - HEADER_H, 13.0);
        // 3 браузера, список 65*3 + 2*8 = 211: без запоминания 81+211+40+14 = 346.
        assert_eq!(
            choices_height(&browsers_only(3), false, false, false, DENSITY_COMPACT),
            346.0
        );
        assert_eq!(
            choices_height(&browsers_only(3), true, false, false, DENSITY_COMPACT),
            448.0
        );
        assert_eq!(
            choices_height(&browsers_only(3), true, true, false, DENSITY_COMPACT),
            468.0
        );
        // 4 браузера свёрнуты: список 65*4 + 3*8 = 284.
        assert_eq!(
            choices_height(&browsers_only(4), true, false, false, DENSITY_COMPACT),
            521.0
        );
        assert_eq!(
            choices_height(&browsers_only(4), true, true, false, DENSITY_COMPACT),
            541.0
        );
        // 6 свёрнутых браузеров: список 65*6 + 5*8 = 430.
        assert_eq!(
            choices_height(&browsers_only(6), true, false, false, DENSITY_COMPACT),
            667.0
        );
        assert_eq!(
            choices_height(&browsers_only(6), true, true, false, DENSITY_COMPACT),
            687.0
        );
        assert_eq!(
            choices_height(&browsers_only(6), false, false, false, DENSITY_COMPACT),
            565.0
        );
        // Сетка строки: цифра 20, маска 32, шеврон 28, зазоры 4/8, скроллбар 14.
        assert_eq!(DIGIT_ZONE_W, 20.0);
        assert_eq!(MASK_ZONE_W, 32.0);
        assert_eq!(CHEV_ZONE_W, 28.0);
        assert_eq!(RIGHT_ZONES_W, 110.0);
        assert_eq!(BROWSER_RIGHT_ZONES_W, 110.0);
        // Пустой показ без поиска: шапка + empty-state + кнопка настроек (42) + поле.
        assert_eq!(
            choices_height(&[], true, false, false, DENSITY_COMPACT),
            272.0
        );
        // Поиск: шапка 94 вместо 81 (+13 к базе; поле в слоте подписи).
        assert_eq!(
            choices_height(&browsers_only(3), true, false, true, DENSITY_COMPACT),
            461.0
        );
        assert_eq!(
            choices_height(&browsers_only(3), true, true, true, DENSITY_COMPACT),
            481.0
        );
        assert_eq!(
            choices_height(&browsers_only(3), false, false, true, DENSITY_COMPACT),
            359.0
        );
        // Пустой отфильтрованный список: шапка поиска + empty-state + зоны футера.
        assert_eq!(
            choices_height(&[], true, false, true, DENSITY_COMPACT),
            385.0
        );
        assert_eq!(
            choices_height(&[], true, true, true, DENSITY_COMPACT),
            405.0
        );
        assert_eq!(
            choices_height(&[], false, false, true, DENSITY_COMPACT),
            283.0
        );
        // Ошибка запуска поверх поиска: блок ошибки добавляется к той же базе.
        assert_eq!(
            choices_height(&browsers_only(3), true, false, true, DENSITY_COMPACT)
                + error_block_height("Example Browser", "The system cannot find x"),
            461.0 + 152.0
        );
    }

    fn test_picker_app() -> PickerApp {
        let browsers = demo_browsers();
        let discovered = demo_discovered();
        let config = demo_picker_config();
        let expanded_browsers = demo_expanded_browsers();
        let expanded_profiles = demo_expanded_profiles();
        let choices = crate::profiles::build_choices(
            &browsers,
            &discovered,
            &config,
            &expanded_browsers,
            &expanded_profiles,
        );
        PickerApp {
            url: "https://example.com/".to_string(),
            original_url: None,
            removed_params: Vec::new(),
            use_original: false,
            wrapper_url: None,
            wrapped_outlook: false,
            open_wrapper: false,
            staged_launch: None,
            source_exe: None,
            force_picker: false,
            journal_origin: crate::journal::Source::Cli,
            app_preselect: None,
            app_privacy_declined: None,
            running: vec![false; browsers.len()],
            all_browsers: browsers.clone(),
            browsers,
            choices,
            discovered,
            selected: 0,
            lang: Lang::Ru,
            error: None,
            error_retry_privacy: false,
            pending_scroll: false,
            shots: None,
            icons: crate::exe_icons::IconCache::default(),
            avatars: crate::profile_icons::AvatarCache::default(),
            config,
            file_link: None,
            remember: false,
            remember_visible_flag: true,
            expanded_browsers,
            expanded_profiles,
            pinned: false,
            #[cfg(windows)]
            window: None,
            search_query: String::new(),
            search_active: false,
            editing_url: false,
            url_edit_text: "https://example.com/".to_string(),
            url_edit_error: None,
            url_edit_focus_pending: false,
            help_open: false,
            help_focus: 0,
            help_scroll_focus: false,
            help_button_id: None,
            mru: crate::mru::MruState::default(),
            mru_active: false,
            last_outer_physical: None,
            empty_reason: None,
            outcome: std::sync::Arc::new(std::sync::Mutex::new(None)),
            empty_settings_focused: false,
            empty_needed_h: 0.0,
            empty_height_pending: false,
            launched: false,
            save_error: None,
            warning_on: false,
            persist_path: None,
            tie_targets: Vec::new(),
            tie_show_all: false,
        }
    }

    fn key_event(key: Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn run_keys(
        ctx: &egui::Context,
        app: &mut PickerApp,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(440.0, 600.0),
            )),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.handle_keys(ui.ctx()));
        out.textures_delta.clear();
        out
    }

    fn has_close(out: &egui::FullOutput) -> bool {
        out.viewport_output.values().any(|viewport| {
            viewport
                .commands
                .iter()
                .any(|cmd| matches!(cmd, egui::ViewportCommand::Close))
        })
    }

    #[test]
    fn staged_launch_beats_wrapper_and_toggles_and_f2_clear_it() {
        // Этап правила старше политики обёртки: запуск по заменённому
        // адресу, подпись режима сообщает про этап. Явное переключение
        // режима и подтверждение F2 этап снимают (явный выбор побеждает).
        let ctx = egui::Context::default();
        let mut app = test_picker_app();
        app.wrapper_url = Some("https://wrap.example/original".to_string());
        app.open_wrapper = true;
        app.staged_launch = Some("https://example.com/new".to_string());
        assert_eq!(app.launch_url(), "https://example.com/new");
        assert_eq!(app.open_mode_label(Lang::Ru), "Адрес изменится по правилу");
        assert_eq!(app.toggle_action_label(Lang::Ru), "Открыть исходный адрес");
        app.toggle_open_wrapper();
        assert!(
            app.staged_launch.is_none(),
            "первое переключение снимает этап"
        );
        assert!(app.open_wrapper, "обёртку первое переключение не трогает");
        assert_eq!(app.launch_url(), "https://wrap.example/original");
        app.staged_launch = Some("https://example.com/new".to_string());
        app.editing_url = true;
        app.url_edit_text = "https://example.com/other".to_string();
        assert!(app.commit_url_edit(&ctx));
        assert!(app.staged_launch.is_none(), "F2-подтверждение снимает этап");
        assert_eq!(app.launch_url(), "https://example.com/other");
    }

    #[test]
    fn prepared_staged_launch_beats_safelinks_wrapper() {
        // Подготовленный адрес с этапом: корпоративная обёртка побайтно
        // больше не запускается — этап посчитан по настоящему адресу.
        let config = crate::config::Settings::default();
        let mut prepared = PreparedUrl::prepare(DEMO_WRAPPED_URL, &config, None, false);
        assert!(prepared.wrapped.is_some());
        assert_eq!(prepared.launch_url(), DEMO_WRAPPED_URL);
        prepared.staged_launch = Some("https://example.org/rewritten".to_string());
        assert_eq!(prepared.launch_url(), "https://example.org/rewritten");
    }

    #[test]
    fn launched_choice_is_never_launched_twice() {
        // После успешного запуска (в т.ч. с отказом сохранения правила)
        // повторный выбор/Enter/цифра не запускают браузер снова: если бы
        // запуск случился, выдуманный exe дал бы блок ошибки запуска.
        let ctx = egui::Context::default();
        let mut app = test_picker_app();
        app.launched = true;
        app.confirm(&ctx, app.selected);
        assert!(app.error.is_none(), "повторного запуска быть не должно");
        assert!(app.save_error.is_none());
    }

    #[test]
    fn retry_pending_save_only_rewrites_settings_file() {
        // Фактический сбой временным файлом: целевой путь — каталог,
        // временный файл рядом с ним каталогом и является. Повтор только
        // сохранения (без запуска) после снятия препятствия записывает файл
        // и закрывает окно; при препятствии окно остаётся с ошибкой.
        let ctx = egui::Context::default();
        let dir =
            std::env::temp_dir().join(format!("switcheroo-picker-savefail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let bad_dir = dir.join("blocked");
        std::fs::create_dir_all(bad_dir.join("settings.json.tmp")).unwrap();
        let mut app = test_picker_app();
        app.launched = true;
        app.save_error = Some("simulated failure".to_string());
        app.persist_path = Some(bad_dir.join("settings.json"));
        app.retry_pending_save(&ctx);
        assert!(
            app.save_error.is_some(),
            "отказ записи остаётся блоком ошибки, окно не закрыто"
        );
        let good = dir.join("good").join("settings.json");
        app.persist_path = Some(good.clone());
        app.retry_pending_save(&ctx);
        assert!(app.save_error.is_none(), "повторная запись сняла ошибку");
        assert!(good.exists(), "повтор записал временный файл настроек");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn key_event_mod(key: Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn url_edit_validation_is_strict_http() {
        assert_eq!(
            validate_url_edit(" https://Example.COM/Path?q=1 "),
            Ok("https://Example.COM/Path?q=1".to_string())
        );
        assert_eq!(
            validate_url_edit("http://localhost:8080/x"),
            Ok("http://localhost:8080/x".to_string())
        );
        assert_eq!(validate_url_edit("  "), Err(UrlEditError::Empty));
        assert_eq!(validate_url_edit(""), Err(UrlEditError::Empty));
        for bad in [
            "ftp://example.com/",
            "example.com/path",
            "https://",
            "https:///path",
            "https://exam ple.com/",
            "https://example.com/a b",
            "//example.com/",
        ] {
            assert_eq!(validate_url_edit(bad), Err(UrlEditError::Invalid), "{bad}");
        }
    }

    #[test]
    fn escape_priority_edit_beats_help_and_search() {
        assert_eq!(escape_action(true, true, true), EscapeAction::CancelUrlEdit);
        assert_eq!(escape_action(false, true, true), EscapeAction::CloseHelp);
        assert_eq!(escape_action(false, false, true), EscapeAction::ClearSearch);
        assert_eq!(
            escape_action(false, false, false),
            EscapeAction::CloseWindow
        );
    }

    #[test]
    fn f2_opens_edit_enter_commits_without_launch_ctrlc_copies_new() {
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        let out = run_keys(&ctx, &mut app, vec![key_event(Key::F2)]);
        assert!(app.editing_url, "F2 открывает правку адреса");
        assert_eq!(app.url_edit_text, app.url);
        assert!(!has_close(&out));
        app.url_edit_text = "https://other.example/new?x=1".to_string();
        let out = run_keys(&ctx, &mut app, vec![key_event(Key::Enter)]);
        assert!(
            !app.editing_url,
            "Enter подтверждает правку и закрывает поле"
        );
        assert_eq!(app.url, "https://other.example/new?x=1");
        assert!(!app.launched, "подтверждение правки браузер не запускает");
        assert!(
            app.error.is_none(),
            "ошибки запуска от Enter быть не должно"
        );
        assert!(!has_close(&out), "окно после подтверждения остаётся");
        // Ctrl+C после подтверждения копирует новый адрес, не старый.
        let out = run_keys(
            &ctx,
            &mut app,
            vec![key_event_mod(Key::C, egui::Modifiers::CTRL)],
        );
        let copied = out
            .platform_output
            .commands
            .iter()
            .find_map(|cmd| match cmd {
                egui::OutputCommand::CopyText(text) => Some(text.clone()),
                _ => None,
            });
        assert_eq!(copied.as_deref(), Some("https://other.example/new?x=1"));
    }

    #[test]
    fn enter_in_edit_with_invalid_keeps_edit_url_and_window() {
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        app.start_url_edit(&ctx);
        let h_plain = app.window_height(false);
        app.url_edit_text = "ftp://example.com/".to_string();
        let out = run_keys(&ctx, &mut app, vec![key_event(Key::Enter)]);
        assert!(app.editing_url, "негодный адрес: правка остаётся открытой");
        assert_eq!(app.url_edit_error, Some(UrlEditError::Invalid));
        assert_eq!(
            app.url, "https://example.com/",
            "подтверждённый URL не тронут"
        );
        assert!(!app.launched && app.error.is_none(), "запуска не было");
        assert!(!has_close(&out), "окно не закрывается");
        assert_eq!(
            app.window_height(false),
            h_plain + URL_EDIT_ERROR_H,
            "окно выросло ровно на строку ошибки правки"
        );
        // Цифра в правке — текст поля, а не запуск выбора.
        let out = run_keys(&ctx, &mut app, vec![key_event(Key::Num1)]);
        assert!(app.editing_url && !app.launched && app.error.is_none());
        assert!(!has_close(&out));
    }

    #[test]
    fn esc_in_edit_cancels_only_the_edit() {
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        app.search_active = true;
        app.search_query = "exa".to_string();
        app.start_url_edit(&ctx);
        app.url_edit_text = "https://changed.example/".to_string();
        let out = run_keys(&ctx, &mut app, vec![key_event(Key::Escape)]);
        assert!(!app.editing_url, "Esc отменил правку");
        assert_eq!(app.url, "https://example.com/", "адрес прежний");
        assert_eq!(app.url_edit_text, app.url, "черновик сброшен к адресу");
        assert!(!has_close(&out), "окно Esc в правке не закрывает");
        assert_eq!(app.search_query, "exa", "поиск Esc в правке не трогает");
        assert!(app.search_active);
    }

    #[test]
    fn click_confirm_commits_draft_and_never_launches_old_url() {
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        // Годный черновик: клик по строке подтверждает его и запускает уже
        // новый адрес (подставной exe даёт ошибку запуска — не валидации).
        let mut app = test_picker_app();
        app.start_url_edit(&ctx);
        app.url_edit_text = "https://clicked.example/page".to_string();
        app.confirm(&ctx, app.selected);
        assert!(!app.editing_url, "клик подтвердил правку");
        assert_eq!(app.url, "https://clicked.example/page");
        assert!(app.error.is_some(), "запуск нового адреса был (ошибка exe)");
        assert!(app.url_edit_error.is_none());
        // Негодный черновик: запуска нет вовсе, старый адрес не уходит.
        let mut app = test_picker_app();
        app.start_url_edit(&ctx);
        app.url_edit_text = "not-a-url".to_string();
        app.confirm(&ctx, app.selected);
        assert!(app.editing_url, "правка осталась открытой");
        assert_eq!(app.url, "https://example.com/");
        assert!(app.error.is_none(), "браузер не запускался");
        assert_eq!(app.url_edit_error, Some(UrlEditError::Invalid));
    }

    #[test]
    fn commit_syncs_remember_preview_and_mru_for_new_host() {
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        // MRU для нового хоста: недавний выбор — Demo Browser (индекс 1).
        let demo_exe = app.browsers[1].exe.clone();
        app.mru.entries.push(crate::mru::MruEntry {
            host: "other.example".to_string(),
            target: crate::browsers::normalize_exe(&demo_exe),
            kind: crate::mru::MruKind::Browser,
            profile: None,
            container: None,
        });
        app.remember = true;
        app.start_url_edit(&ctx);
        app.url_edit_text = "https://other.example/page".to_string();
        assert!(app.commit_url_edit(&ctx));
        assert!(app.mru_active, "MRU нового хоста активна");
        assert_eq!(app.choices[0].browser, 1, "группа MRU-браузера первая");
        assert_eq!(app.selected, 0, "выбран недавний выбор нового хоста");
        assert!(
            !app.remember,
            "запоминание сброшено на новый адрес (как IPC)"
        );
        // Предпросмотр/карточка — по новому хосту: localhost карточку прячет.
        app.start_url_edit(&ctx);
        app.url_edit_text = "http://localhost/page".to_string();
        assert!(app.commit_url_edit(&ctx));
        assert!(!app.remember_visible_flag, "для localhost карточки нет");
        assert!(
            !app.mru_active,
            "MRU старого хоста откачена отсутствием записи"
        );
    }

    #[test]
    fn f2_after_launch_does_not_start_edit() {
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        app.launched = true;
        let _ = run_keys(&ctx, &mut app, vec![key_event(Key::F2)]);
        assert!(!app.editing_url, "после запуска правка не начинается");
    }

    #[test]
    fn incoming_url_cancels_url_edit_last_wins() {
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        app.start_url_edit(&ctx);
        app.url_edit_text = "https://draft.example/junk".to_string();
        app.url_edit_error = Some(UrlEditError::Invalid);
        let launched = app.apply_incoming_message(
            &ctx,
            crate::ipc::Incoming::new("https://incoming.example/a"),
        );
        assert!(!launched);
        assert!(!app.editing_url, "IPC отменяет незавершённую правку");
        assert!(app.url_edit_error.is_none());
        assert_eq!(app.url, "https://incoming.example/a");
        assert_eq!(app.url_edit_text, "https://incoming.example/a");
    }

    #[test]
    fn edit_starts_from_effective_original_cancel_keeps_toggle_commit_clears_cleaned() {
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        app.url = "https://example.com/p?id=1".to_string();
        app.original_url = Some("https://example.com/p?utm_source=x&id=1".to_string());
        app.removed_params = vec!["utm_source".to_string()];
        app.use_original = true;
        // Черновик — эффективный (исходный) адрес, какой сейчас на экране.
        app.start_url_edit(&ctx);
        assert_eq!(app.url_edit_text, "https://example.com/p?utm_source=x&id=1");
        // Отмена не меняет ничего: ни адрес, ни режим переключателя.
        app.url_edit_text = "https://changed.example/".to_string();
        app.cancel_url_edit(&ctx);
        assert_eq!(app.url, "https://example.com/p?id=1");
        assert_eq!(
            app.original_url.as_deref(),
            Some("https://example.com/p?utm_source=x&id=1")
        );
        assert!(
            app.use_original,
            "режим «Оригинал» отменой правки не тронут"
        );
        assert_eq!(
            app.effective_url(),
            "https://example.com/p?utm_source=x&id=1"
        );
        // Подтверждение — явный новый адрес: очищенное состояние сброшено,
        // переключатель адрес до правки больше не возвращает.
        app.start_url_edit(&ctx);
        app.url_edit_text = "https://fresh.example/new".to_string();
        assert!(app.commit_url_edit(&ctx));
        assert_eq!(app.url, "https://fresh.example/new");
        assert!(app.original_url.is_none(), "оригинал до правки исчез");
        assert!(app.removed_params.is_empty());
        assert!(!app.use_original);
        assert_eq!(app.effective_url(), "https://fresh.example/new");
        assert!(!app.launched, "подтверждение само по себе не запускает");
    }

    #[test]
    fn editing_the_original_text_does_not_restore_pre_edit_url_on_toggle() {
        // Правка исходного текста и подтверждение: переключателя больше нет,
        // дёргать его нечем — эффективный адрес остаётся подтверждённым.
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        app.url = "https://example.com/p?id=1".to_string();
        app.original_url = Some("https://example.com/p?utm_source=x&id=1".to_string());
        app.use_original = true;
        app.start_url_edit(&ctx);
        app.url_edit_text = "https://example.com/p?utm_source=y&id=2".to_string();
        assert!(app.commit_url_edit(&ctx));
        assert!(!app.cleaned_indicator_visible());
        assert_eq!(
            app.effective_url(),
            "https://example.com/p?utm_source=y&id=2"
        );
    }

    #[test]
    fn stale_edit_error_clears_when_draft_changes() {
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        app.start_url_edit(&ctx);
        app.url_edit_error = Some(UrlEditError::Invalid);
        assert!(
            !app.clear_url_edit_error_if_changed(false),
            "без правки ошибка на месте"
        );
        assert_eq!(app.url_edit_error, Some(UrlEditError::Invalid));
        assert!(
            app.clear_url_edit_error_if_changed(true),
            "правка снимает устаревшую ошибку"
        );
        assert!(app.url_edit_error.is_none());
        assert!(
            !app.clear_url_edit_error_if_changed(true),
            "уже снята — повторно не считается"
        );
    }

    #[test]
    fn click_confirm_under_mru_reorder_keeps_clicked_profile() {
        // Клик по профилю во время правки: подтверждение переставляет группы
        // по MRU нового хоста (Demo уходит первым), но запускается именно
        // кликнутый профиль Example — подмена на MRU-выбор запрещена.
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        let demo_exe = app.browsers[1].exe.clone();
        app.mru.entries.push(crate::mru::MruEntry {
            host: "other.example".to_string(),
            target: crate::browsers::normalize_exe(&demo_exe),
            kind: crate::mru::MruKind::Browser,
            profile: None,
            container: None,
        });
        let clicked_idx = app
            .choices
            .iter()
            .position(|c| {
                c.kind == crate::profiles::ChoiceKind::Profile
                    && c.profile.as_deref() == Some("Profile 2")
            })
            .expect("демо-выборы содержат профиль Personal");
        let clicked = app.choices[clicked_idx].clone();
        app.start_url_edit(&ctx);
        app.url_edit_text = "https://other.example/page".to_string();
        app.confirm(&ctx, clicked_idx);
        assert_eq!(
            app.url, "https://other.example/page",
            "черновик подтверждён кликом"
        );
        assert!(
            app.error.is_some(),
            "запуск кликнутого выбора был (ошибка exe)"
        );
        let launched_choice = &app.choices[app.selected];
        assert_eq!(launched_choice.browser, clicked.browser);
        assert_eq!(launched_choice.kind, clicked.kind);
        assert_eq!(
            launched_choice.profile, clicked.profile,
            "профиль клика не подменён MRU"
        );
        assert_eq!(launched_choice.container, clicked.container);
        assert_eq!(
            app.choices[0].browser, 1,
            "группа MRU-браузера при этом первая"
        );
    }

    #[test]
    fn incoming_url_resets_edit_and_cleaned_state_together() {
        // IPC адрес во время правки исходного текста: правка отменена,
        // прежнее очищенное состояние (оригинал/режим) заменено новым целиком.
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        app.config.clean_tracking = true;
        app.url = "https://example.com/p?id=1".to_string();
        app.original_url = Some("https://example.com/p?utm_source=x&id=1".to_string());
        app.use_original = true;
        app.start_url_edit(&ctx);
        app.url_edit_text = "https://draft.example/junk".to_string();
        let launched = app.apply_incoming_message(
            &ctx,
            crate::ipc::Incoming::new("https://incoming.example/a?id=9&fbclid=z"),
        );
        assert!(!launched);
        assert!(!app.editing_url);
        assert_eq!(app.url, "https://incoming.example/a?id=9");
        assert_eq!(
            app.original_url.as_deref(),
            Some("https://incoming.example/a?id=9&fbclid=z")
        );
        assert!(!app.use_original, "режим прежнего оригинала не унаследован");
        assert_eq!(app.effective_url(), "https://incoming.example/a?id=9");
    }

    fn joint_rule(pattern: &str, target_exe: &str, source: Option<&str>) -> crate::rules::Rule {
        crate::rules::Rule {
            pattern: pattern.to_string(),
            target: crate::browsers::normalize_exe(target_exe),
            enabled: true,
            profile: None,
            action: crate::rules::RuleAction::Open,
            source_exe: source.map(str::to_string),
            app_window: false,
            rewrite: None,
            protocol: None,
        }
    }

    #[test]
    fn ipc_during_edit_resolves_source_port_path_after_cleaning_with_shift() {
        // Пересечение всех путей входа: во время F2-правки приходит IPC с
        // источником и Shift; адрес несёт трекинг-метку, порт и путь.
        // Единая подготовка чистит его, резолвер адреса+источника выбирает
        // конкретное правило (порт+путь+источник) вместо общего, Shift
        // запрещает прямой запуск (только предвыбор), правка отменена.
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        app.config.clean_tracking = true;
        let sample_exe = app.browsers[2].exe.clone();
        let demo_exe = app.browsers[1].exe.clone();
        app.config
            .rules
            .push(joint_rule("other.example", &sample_exe, None));
        app.config.rules.push(joint_rule(
            "other.example:8443/secure",
            &demo_exe,
            Some(r"C:\Tools\mail.exe"),
        ));
        app.start_url_edit(&ctx);
        app.url_edit_text = "https://draft.example/junk".to_string();
        let message = crate::ipc::Incoming {
            url: "https://other.example:8443/secure?utm_source=x&id=1".to_string(),
            source_exe: Some(r"C:\Tools\mail.exe".to_string()),
            force_picker: true,
        };
        let closed = app.apply_incoming_message(&ctx, message);
        assert!(!closed, "Shift: прямого запуска и закрытия нет");
        assert!(!app.editing_url, "IPC отменил незавершённую правку");
        assert!(!app.launched && app.error.is_none(), "автозапуска не было");
        assert_eq!(app.url, "https://other.example:8443/secure?id=1");
        assert_eq!(
            app.original_url.as_deref(),
            Some("https://other.example:8443/secure?utm_source=x&id=1")
        );
        assert_eq!(app.removed_params, ["utm_source"]);
        assert!(app.force_picker);
        let chosen = &app.choices[app.selected];
        assert_eq!(
            chosen.browser, 1,
            "победа правила порт+путь+источник (Demo), а не общего (Sample)"
        );
        assert_eq!(
            chosen.kind,
            crate::profiles::ChoiceKind::Browser,
            "предвыбор — строка браузера правила"
        );
    }

    #[test]
    fn f2_commit_no_autolaunch_no_stale_rule_preview_uses_new_url_and_source() {
        // После F2: подтверждение не запускает браузер даже когда новый адрес
        // точно попадает под правило прямого открытия, а превью/предупреждение
        // запоминания считается по новому адресу с тем же источником —
        // правило старого адреса в нём не участвует.
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        let example_exe = app.browsers[0].exe.clone();
        let demo_exe = app.browsers[1].exe.clone();
        app.config
            .rules
            .push(joint_rule("=old.example", &example_exe, None));
        app.config.rules.push(joint_rule(
            "new.example:8443/secure",
            &demo_exe,
            Some(r"C:\Tools\mail.exe"),
        ));
        app.url = "https://old.example/page".to_string();
        app.source_exe = crate::source_app::clean_source_exe(r"C:\Tools\mail.exe");
        app.force_picker = true;
        app.selected = 0; // строка Example — предвыбор старого адреса
        app.start_url_edit(&ctx);
        assert_eq!(app.url_edit_text, "https://old.example/page");
        app.url_edit_text = "https://new.example:8443/secure?id=7".to_string();
        assert!(app.commit_url_edit(&ctx));
        assert!(!app.editing_url);
        assert!(!app.launched, "подтверждение правки не запускает");
        assert!(
            app.error.is_none(),
            "прямого запуска по новому правилу не было"
        );
        assert_eq!(app.url, "https://new.example:8443/secure?id=7");
        assert_eq!(app.effective_url(), "https://new.example:8443/secure?id=7");
        // Выбор остался тем же по составу (Example), а предупреждение
        // запоминания — уже по новому адресу+источнику: побеждает правило
        // Demo с портом/путём, не прежнее точное old.example.
        let chosen = &app.choices[app.selected];
        assert_eq!(chosen.browser, 0, "выбранный браузер прежний (Example)");
        app.remember = true;
        let warning = app
            .remember_warning_text()
            .expect("предупреждение по новому адресу показано");
        assert!(
            warning.contains("Demo Browser") && warning.contains("new.example:8443/secure"),
            "предупреждение по новому правилу: {warning}"
        );
        assert!(
            !warning.contains("old.example"),
            "старого правила в предупреждении нет: {warning}"
        );
    }

    #[test]
    fn wrapped_link_shows_real_url_and_launches_via_safelinks_until_toggled() {
        // Корпоративная обёртка: показ/хост — настоящие, запуск по
        // умолчанию — исходный Safe Links; переключение (Ctrl+O/подпись)
        // ведёт напрямую только для этого показа.
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        let launched =
            app.apply_incoming_message(&ctx, crate::ipc::Incoming::new(DEMO_WRAPPED_URL));
        assert!(!launched);
        assert_eq!(app.url, "https://example.com/some/long/path?query=1");
        assert_eq!(
            crate::rules::host_of(&app.url),
            "example.com",
            "правила и MRU — по настоящему хосту"
        );
        assert_eq!(app.wrapper_url.as_deref(), Some(DEMO_WRAPPED_URL));
        assert!(app.wrapped_outlook);
        assert_eq!(app.launch_url(), DEMO_WRAPPED_URL);
        assert_eq!(app.open_mode_label(Lang::Ru), "Откроется через Safe Links");
        app.toggle_open_wrapper();
        assert_eq!(
            app.launch_url(),
            "https://example.com/some/long/path?query=1"
        );
        assert_eq!(app.open_mode_label(Lang::En), "Opens directly");
        // Ctrl+O — тот же явный переключатель, обратно к Safe Links.
        let ctrl_o = egui::Event::Key {
            key: Key::O,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::CTRL,
        };
        let _ = run_keys(&ctx, &mut app, vec![ctrl_o]);
        assert_eq!(
            app.launch_url(),
            DEMO_WRAPPED_URL,
            "Ctrl+O вернул запуск через Safe Links"
        );
    }

    #[test]
    fn facebook_link_opens_directly_by_default() {
        let mut app = test_picker_app();
        app.apply_link("https://l.facebook.com/l.php?u=https%3A%2F%2Fexample.org%2Fpost&h=AT1");
        assert_eq!(app.url, "https://example.org/post");
        assert!(!app.wrapped_outlook);
        assert_eq!(app.launch_url(), "https://example.org/post");
        assert_eq!(app.open_mode_label(Lang::Ru), "Откроется напрямую");
        app.toggle_open_wrapper();
        assert!(
            app.launch_url()
                .starts_with("https://l.facebook.com/l.php?"),
            "явное переключение открывает исходную обёртку: {}",
            app.launch_url()
        );
    }

    #[test]
    fn unwrap_disabled_setting_keeps_original_everywhere() {
        let mut app = test_picker_app();
        app.config.unwrap_known_links = false;
        app.apply_link(DEMO_WRAPPED_URL);
        assert_eq!(app.url, DEMO_WRAPPED_URL);
        assert!(app.original_url.is_none());
        assert_eq!(app.launch_url(), DEMO_WRAPPED_URL);
    }

    fn pct_encode_for_test(s: &str) -> String {
        let mut out = String::new();
        for b in s.bytes() {
            if b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'~') {
                out.push(b as char);
            } else {
                out.push_str(&format!("%{b:02X}"));
            }
        }
        out
    }

    #[test]
    fn wrapped_cleaning_default_launches_wrapper_byte_for_byte_until_explicit_direct() {
        // Обёртка + включённая очистка: по умолчанию запускается исходная
        // обёртка побайтно, строка очистки при этом не обещается (скрыта);
        // прямой очищенный адрес — только явным переключением/Ctrl+O.
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        app.config.clean_tracking = true;
        let raw = format!(
            "https://nam04.safelinks.protection.outlook.com/?url={}&data=demo",
            pct_encode_for_test("https://example.com:8443/secure/page?utm_source=x&id=1")
        );
        app.apply_link(&raw);
        assert_eq!(
            app.url, "https://example.com:8443/secure/page?id=1",
            "внутренний очищен"
        );
        assert_eq!(
            app.original_url.as_deref(),
            Some("https://example.com:8443/secure/page?utm_source=x&id=1")
        );
        assert_eq!(app.wrapper_url.as_deref(), Some(raw.as_str()));
        assert!(
            app.open_wrapper,
            "корпоративная цепочка по умолчанию — через обёртку"
        );
        assert_eq!(app.launch_url(), raw.as_str(), "запуск — обёртка побайтно");
        assert!(
            !app.cleaned_indicator_visible(),
            "очистка не обещается при запуске обёртки"
        );
        assert_eq!(app.open_mode_label(Lang::Ru), "Откроется через Safe Links");
        // Явное переключение: прямой очищенный, строка очистки появляется.
        app.toggle_open_wrapper();
        assert_eq!(
            app.launch_url(),
            "https://example.com:8443/secure/page?id=1"
        );
        assert!(app.cleaned_indicator_visible());
        // Переключатель «Оригинал» внутри прямого режима — до-очистный адрес.
        app.use_original = true;
        assert_eq!(
            app.launch_url(),
            "https://example.com:8443/secure/page?utm_source=x&id=1"
        );
        // Обратно через обёртку.
        app.use_original = false;
        app.toggle_open_wrapper();
        assert_eq!(app.launch_url(), raw.as_str());
        // Настройка прямого перехода: по умолчанию сразу внутренний.
        app.config.open_safelinks_directly = true;
        app.apply_link(&raw);
        assert!(!app.open_wrapper);
        assert_eq!(
            app.launch_url(),
            "https://example.com:8443/secure/page?id=1"
        );
    }

    #[test]
    fn nested_wrapper_launches_outermost_raw_by_default() {
        // Вложенность Outlook поверх Facebook: по умолчанию уходит внешняя
        // обёртка целиком побайтно; прямой режим — очищенный настоящий.
        let mut app = test_picker_app();
        app.config.clean_tracking = true;
        let real = "https://example.com/deep?utm_source=x&id=9";
        let fb = format!(
            "https://l.facebook.com/l.php?u={}&h=AT1",
            pct_encode_for_test(real)
        );
        let raw = format!(
            "https://nam04.safelinks.protection.outlook.com/?url={}&data=demo",
            pct_encode_for_test(&fb)
        );
        app.apply_link(&raw);
        assert_eq!(app.url, "https://example.com/deep?id=9");
        assert!(app.wrapped_outlook);
        assert_eq!(app.launch_url(), raw.as_str(), "внешняя обёртка побайтно");
        app.toggle_open_wrapper();
        assert_eq!(
            app.launch_url(),
            "https://example.com/deep?id=9",
            "прямо — очищенный настоящий"
        );
    }

    #[test]
    fn ipc_wrapped_during_edit_source_port_path_cleaning_shift() {
        // IPC во время F2-правки: обёртка с источником и Shift, внутри —
        // порт+путь+метка. Единый путь: распаковка, очистка внутреннего,
        // резолвер по цели с источником; Shift — только предвыбор цели,
        // запуск по умолчанию остался бы исходной обёрткой побайтно.
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        app.config.clean_tracking = true;
        let sample_exe = app.browsers[2].exe.clone();
        let demo_exe = app.browsers[1].exe.clone();
        app.config
            .rules
            .push(joint_rule("other.example", &sample_exe, None));
        app.config.rules.push(joint_rule(
            "other.example:8443/secure",
            &demo_exe,
            Some(r"C:\Tools\mail.exe"),
        ));
        let raw = format!(
            "https://nam04.safelinks.protection.outlook.com/?url={}&data=demo",
            pct_encode_for_test("https://other.example:8443/secure?utm_source=x&id=1")
        );
        app.start_url_edit(&ctx);
        app.url_edit_text = "https://draft.example/junk".to_string();
        let closed = app.apply_incoming_message(
            &ctx,
            crate::ipc::Incoming {
                url: raw.clone(),
                source_exe: Some(r"C:\Tools\mail.exe".to_string()),
                force_picker: true,
            },
        );
        assert!(!closed, "Shift: прямого запуска нет");
        assert!(!app.editing_url, "IPC отменил правку");
        assert!(!app.launched && app.error.is_none());
        assert_eq!(app.url, "https://other.example:8443/secure?id=1");
        assert_eq!(app.wrapper_url.as_deref(), Some(raw.as_str()));
        assert_eq!(
            app.launch_url(),
            raw.as_str(),
            "по умолчанию — обёртка побайтно"
        );
        assert_eq!(
            app.choices[app.selected].browser, 1,
            "предвыбран победитель резолвера по очищенной цели с источником"
        );
    }

    #[test]
    fn f2_from_wrapped_shows_inner_and_commit_clears_wrapper() {
        // F2 при обёртке: черновик — показанный внутренний адрес; подтверждение
        // не запускает и сбрасывает обёртку/очистку (адрес до правки не вернуть).
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        app.config.clean_tracking = true;
        let raw = format!(
            "https://nam04.safelinks.protection.outlook.com/?url={}&data=demo",
            pct_encode_for_test("https://example.com/p?utm_source=x&id=1")
        );
        app.apply_link(&raw);
        app.start_url_edit(&ctx);
        assert_eq!(
            app.url_edit_text, "https://example.com/p?id=1",
            "черновик — внутренний очищенный"
        );
        app.url_edit_text = "https://fresh.example/new".to_string();
        assert!(app.commit_url_edit(&ctx));
        assert!(
            !app.launched && app.error.is_none(),
            "подтверждение не запускает"
        );
        assert!(
            app.wrapper_url.is_none() && !app.open_wrapper,
            "обёртка сброшена коммитом"
        );
        assert_eq!(app.launch_url(), "https://fresh.example/new");
    }

    #[test]
    fn incoming_url_closes_help_and_search() {
        let ctx = egui::Context::default();
        let mut app = test_picker_app();
        app.help_open = true;
        app.search_active = true;
        app.search_query = "exa".to_string();
        let launched = app.apply_incoming_message(
            &ctx,
            crate::ipc::Incoming {
                url: "https://other.example/path".to_string(),
                source_exe: Some(r"c:\tools\mail.exe".to_string()),
                force_picker: true,
            },
        );
        assert!(!launched);
        assert!(!app.help_open, "новый адрес закрывает помощь");
        assert!(!app.search_active, "новый адрес сбрасывает поиск");
        assert_eq!(app.url, "https://other.example/path");
        // Контекст заменённого адреса целиком новый: источник и force_picker
        // пришли с сообщением, прежние не протекли.
        assert_eq!(app.source_exe.as_deref(), Some(r"c:\tools\mail.exe"));
        assert!(app.force_picker);
    }

    #[test]
    fn picker_caption_names_source_file_or_stays_plain() {
        assert_eq!(picker_caption(Lang::Ru, None), "Выберите браузер");
        assert_eq!(picker_caption(Lang::En, None), "Choose a browser");
        assert_eq!(
            picker_caption(Lang::Ru, Some(r"c:\tools\mail.exe")),
            "Выберите браузер — из приложения mail.exe"
        );
        assert_eq!(
            picker_caption(Lang::En, Some(r"c:\tools\mail.exe")),
            "Choose a browser — from mail.exe"
        );
        assert_eq!(picker_caption(Lang::Ru, Some("")), "Выберите браузер");
    }

    #[test]
    fn incoming_url_is_cleaned_before_routing_when_enabled() {
        // Вход по IPC в открытый picker чистится тем же модулем, что обычный:
        // адрес запуска очищен, оригинал и имена удалённых сохранены, режим —
        // очищенный; при выключенной настройке адрес проходит как есть.
        let ctx = egui::Context::default();
        let mut app = test_picker_app();
        app.config.clean_tracking = true;
        let launched = app.apply_incoming_message(
            &ctx,
            crate::ipc::Incoming::new("https://other.example/p?utm_source=x&id=1&fbclid=y"),
        );
        assert!(!launched);
        assert_eq!(app.url, "https://other.example/p?id=1");
        assert_eq!(
            app.original_url.as_deref(),
            Some("https://other.example/p?utm_source=x&id=1&fbclid=y")
        );
        assert_eq!(app.removed_params, ["utm_source", "fbclid"]);
        assert!(!app.use_original);
        assert!(app.cleaned_indicator_visible());

        let mut off = test_picker_app();
        let _ = off.apply_incoming_message(
            &ctx,
            crate::ipc::Incoming::new("https://other.example/p?utm_source=x&id=1"),
        );
        assert_eq!(off.url, "https://other.example/p?utm_source=x&id=1");
        assert!(off.original_url.is_none());
        assert!(!off.cleaned_indicator_visible());
    }

    #[test]
    fn effective_url_toggles_between_cleaned_and_original() {
        let mut app = test_picker_app();
        app.url = "https://example.com/p?id=1".to_string();
        app.original_url = Some("https://example.com/p?utm_source=x&id=1".to_string());
        app.removed_params = vec!["utm_source".to_string()];
        assert_eq!(app.effective_url(), "https://example.com/p?id=1");
        app.use_original = true;
        assert_eq!(
            app.effective_url(),
            "https://example.com/p?utm_source=x&id=1"
        );
        // Без оригинала переключение эффективного адреса не меняет.
        app.original_url = None;
        assert_eq!(app.effective_url(), "https://example.com/p?id=1");
    }

    #[test]
    fn cleaned_indicator_text_in_both_languages_and_modes() {
        let removed = vec!["utm_source".to_string(), "fbclid".to_string()];
        assert_eq!(
            cleaned_indicator_text(Lang::Ru, &removed, false),
            "Очищены параметры: utm_source, fbclid"
        );
        assert_eq!(
            cleaned_indicator_text(Lang::En, &removed, false),
            "Removed parameters: utm_source, fbclid"
        );
        assert_eq!(
            cleaned_indicator_text(Lang::Ru, &removed, true),
            "Показана исходная ссылка"
        );
        assert_eq!(
            cleaned_indicator_text(Lang::En, &removed, true),
            "Showing the original link"
        );
    }

    #[test]
    fn settings_handoff_preserves_request_context() {
        // Штатный переход picker → настройки → повторный маршрут: адрес
        // уходит исходным целиком (обёртка старше до-очистного, тот старше
        // текущего), источник и force_picker входа не теряются.
        let mut app = test_picker_app();
        app.source_exe = Some(r"C:\Tools\MailApp.exe".to_string());
        app.force_picker = true;
        assert_eq!(
            app.settings_handoff(),
            crate::ipc::Incoming {
                url: "https://example.com/".to_string(),
                source_exe: Some(r"C:\Tools\MailApp.exe".to_string()),
                force_picker: true,
            }
        );
        app.original_url = Some("https://example.com/?utm_source=demo".to_string());
        assert_eq!(
            app.settings_handoff().url,
            "https://example.com/?utm_source=demo"
        );
        app.wrapper_url = Some("https://wrap.example/original".to_string());
        let handed = app.settings_handoff();
        assert_eq!(handed.url, "https://wrap.example/original");
        assert_eq!(handed.source_exe.as_deref(), Some(r"C:\Tools\MailApp.exe"));
        assert!(handed.force_picker);
    }

    #[test]
    fn header_gear_and_pencil_clicks_are_independent() {
        // Изолированное демо без окна и рабочего стола: клик по шестерёнке
        // в шапке возвращает settings (тот же штатный переход, что у кнопки
        // пустого состояния), клик по карандашу следом слева — pencil;
        // выключенная шестерёнка (уже запущенный показ) не срабатывает.
        use crate::switcheroo_ui::{HeaderActions, header};
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        fn click_frames(x: f32, y: f32) -> Vec<Vec<egui::Event>> {
            let pos = egui::pos2(x, y);
            vec![
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            ]
        }
        let run = |events: Vec<egui::Event>, settings_enabled: bool| -> HeaderActions {
            let mut captured = HeaderActions::default();
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(440.0, 200.0),
                )),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let p = Palette::of_ctx(ui.ctx());
                captured = header(
                    ui,
                    &p,
                    Lang::Ru,
                    "https://example.com/some/path",
                    true,
                    settings_enabled,
                );
            });
            out.textures_delta.clear();
            captured
        };
        let click_at = |x: f32, y: f32, settings_enabled: bool| -> HeaderActions {
            let mut last = HeaderActions::default();
            for events in click_frames(x, y) {
                last = run(events, settings_enabled);
            }
            last
        };
        // Первый кадр раскладывает шапку; затем клики по центрам зон:
        // шестерёнка у правого края (440−14), карандаш следом слева
        // (440−28−4−14), строка заголовка центрирована на y≈15.
        let _ = run(vec![], true);
        let gear = click_at(426.0, 15.0, true);
        assert!(gear.settings, "клик по шестерёнке открывает настройки");
        assert!(!gear.pencil, "шестерёнка не трогает карандаш");
        let pencil = click_at(394.0, 15.0, true);
        assert!(pencil.pencil, "клик по карандашу открывает правку");
        assert!(!pencil.settings, "карандаш не открывает настройки");
        let dimmed = click_at(426.0, 15.0, false);
        assert!(!dimmed.settings, "приглушённая шестерёнка не срабатывает");
        assert!(!dimmed.pencil, "приглушённая шестерёнка — не карандаш");
    }

    #[test]
    fn mask_and_chevron_clicks_are_independent() {
        use crate::switcheroo_ui::{BrowserCardData, UiAction, browser_card};
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let data = BrowserCardData {
            index: 0,
            name: "Example Browser",
            icon: None,
            digit: Some(1),
            count: None,
            statuses: &[],
            running: false,
            selected: false,
            has_expand: true,
            expanded: false,
            mask: crate::switcheroo_ui::MaskKind::Active,
            mask_tip: "",
            density: DENSITY_COMPACT,
            grouped: false,
        };
        let data2 = BrowserCardData {
            index: 1,
            name: "Second Browser",
            icon: None,
            digit: Some(2),
            count: None,
            statuses: &[("По умолчанию", Tone::Accent)],
            running: false,
            selected: false,
            has_expand: true,
            expanded: false,
            mask: crate::switcheroo_ui::MaskKind::Active,
            mask_tip: "",
            density: DENSITY_COMPACT,
            grouped: false,
        };
        let status_data = data2;
        let click_at = |x: f32, y: f32| {
            let pos = egui::pos2(x, y);
            [
                vec![egui::Event::PointerMoved(pos)],
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                }],
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            ]
        };
        let click = |x: f32| click_at(x, 32.5);
        let run = |events: Vec<egui::Event>| -> Option<UiAction> {
            let mut action = None;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(440.0, 200.0),
                )),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let p = Palette::of_ctx(ui.ctx());
                let (_, act) = browser_card(ui, &p, Lang::Ru, &data);
                if act.is_some() {
                    action = act;
                }
                let (_, act) = browser_card(ui, &p, Lang::Ru, &status_data);
                if act.is_some() {
                    action = act;
                }
            });
            out.textures_delta.clear();
            action
        };
        // Первый кадр раскладывает строки; затем клики по маске без статуса
        // (row 0), по маске со статусом (row 1) и по шеврону row 1.
        let _ = run(vec![]);
        let mut mask_action = None;
        for events in click(378.0) {
            if let Some(action) = run(events) {
                mask_action = Some(action);
            }
        }
        assert_eq!(mask_action, Some(UiAction::Private { index: 0 }));
        let mut mask_status_action = None;
        for events in click_at(378.0, 97.5) {
            if let Some(action) = run(events) {
                mask_status_action = Some(action);
            }
        }
        assert_eq!(mask_status_action, Some(UiAction::Private { index: 1 }));
        let mut chev_action = None;
        for events in click_at(412.0, 97.5) {
            if let Some(action) = run(events) {
                chev_action = Some(action);
            }
        }
        assert_eq!(chev_action, Some(UiAction::ToggleExpand { index: 1 }));
    }

    #[test]
    fn private_container_choice_reports_limitation_without_launch() {
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        let container_idx = app
            .choices
            .iter()
            .position(|c| c.kind == crate::profiles::ChoiceKind::Container)
            .expect("демо-выборы содержат контейнер");
        app.confirm_with(&ctx, container_idx, true);
        let (_, message) = app
            .error
            .clone()
            .expect("ограничение показано вместо запуска");
        assert!(
            message.contains("Приватный контейнер недоступен"),
            "{message}"
        );
        // Тот же выбор без приватности гейтом не блокируется: ошибка
        // подставного exe — не текст ограничения.
        app.error = None;
        app.confirm_with(&ctx, container_idx, false);
        let (_, plain) = app.error.clone().expect("подставной exe не запустится");
        assert!(!plain.contains("Приватный контейнер недоступен"), "{plain}");
        // Профиль демо-браузеров без контейнера: у выдуманных exe флага нет,
        // поэтому приватная попытка блокируется гейтом не флага, а сообщение
        // — не контейнерное и запуск даже не пытается (не ошибка ОС).
        let profile_idx = app
            .choices
            .iter()
            .position(|c| c.kind == crate::profiles::ChoiceKind::Profile && c.container.is_none())
            .expect("демо-выборы содержат профиль без контейнера");
        app.error = None;
        app.confirm_with(&ctx, profile_idx, true);
        let (_, profile_message) = app
            .error
            .clone()
            .expect("отказ приватного гейта показан вместо запуска");
        assert!(
            profile_message.contains("Приватный запуск недоступен"),
            "{profile_message}"
        );
        assert!(!app.launched, "гейт ничего не запустил");
    }

    #[test]
    fn private_unknown_flag_blocks_launch_mru_and_rule_then_plain_works() {
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        app.remember = true;
        let rules_before = app.config.rules.len();
        let mru_before = app.mru.entries.len();
        let browser_idx = app
            .choices
            .iter()
            .position(|c| c.kind == crate::profiles::ChoiceKind::Browser)
            .expect("демо-выборы содержат строку браузера");
        // Приватная попытка (маска и Alt+цифра сходятся сюда): ни запуска,
        // ни MRU, ни правила — только понятный отказ поименованного браузера.
        app.confirm_with(&ctx, browser_idx, true);
        let (name, message) = app.error.clone().expect("отказ показан вместо запуска");
        assert_eq!(name, "Example Browser");
        assert!(
            message.contains("Приватный запуск недоступен")
                && message.contains("ссылка не открыта"),
            "{message}"
        );
        assert!(!app.launched, "URL не открыта");
        assert_eq!(app.config.rules.len(), rules_before, "правило не записано");
        assert_eq!(app.mru.entries.len(), mru_before, "MRU не записан");
        assert!(
            app.error_retry_privacy,
            "«Повторить» — снова приватная попытка"
        );
        // Повтор после отказа не превращается в обычный запуск молча.
        let selected = app.selected;
        app.confirm_with(&ctx, selected, app.error_retry_privacy);
        assert!(!app.launched, "повтор приватной попытки URL не открыл");
        assert_eq!(app.config.rules.len(), rules_before);
        assert_eq!(app.mru.entries.len(), mru_before);
        // Дальнейший явный обычный выбор работает: доходит до запуска
        // (подставной exe отвечает ошибкой ОС, а не текстом гейта).
        app.error = None;
        app.error_retry_privacy = false;
        app.confirm_with(&ctx, browser_idx, false);
        let (_, plain) = app
            .error
            .clone()
            .expect("обычный запуск попытался открыться");
        assert!(
            !plain.contains("Приватный запуск недоступен"),
            "обычный выбор пропущен гейтом: {plain}"
        );
        // Тот же отказ на английском.
        app.lang = Lang::En;
        app.error = None;
        app.confirm_with(&ctx, browser_idx, true);
        let (_, english) = app.error.clone().expect("отказ показан вместо запуска");
        assert!(
            english.contains("Private launch unavailable") && english.contains("was not opened"),
            "{english}"
        );
        assert!(!app.launched);
    }

    #[test]
    fn alt_digit_private_unknown_flag_blocks_and_plain_digit_reaches_launch() {
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        let alt_num1 = egui::Event::Key {
            key: Key::Num1,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::ALT,
        };
        // Alt+1 по первому видимому выбору (неизвестный демо-браузер):
        // гейт останавливает до запуска.
        let _ = run_keys(&ctx, &mut app, vec![alt_num1]);
        let (_, message) = app.error.clone().expect("Alt+цифра показала отказ гейта");
        assert!(message.contains("Приватный запуск недоступен"), "{message}");
        assert!(!app.launched);
        // Цифра без Alt — явный обычный выбор: запуск attempted (ошибка
        // подставного exe — не текст гейта).
        app.error = None;
        app.error_retry_privacy = false;
        let _ = run_keys(&ctx, &mut app, vec![key_event(Key::Num1)]);
        let (_, plain) = app
            .error
            .clone()
            .expect("обычная цифра попыталась открыться");
        assert!(
            !plain.contains("Приватный запуск недоступен"),
            "цифра без Alt пропущена гейтом: {plain}"
        );
    }

    #[test]
    fn private_supported_browsers_reach_launch_attempt() {
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        let browser_idx = app
            .choices
            .iter()
            .position(|c| c.kind == crate::profiles::ChoiceKind::Browser)
            .expect("демо-выборы содержат строку браузера");
        // Поддерживаемые stem: гейт пропускает, подставной путь отвечает
        // ошибкой ОС — не текстом отказа гейта.
        for exe in [
            r"C:\X\chrome.exe",
            r"C:\X\chromium.exe",
            r"C:\X\brave.exe",
            r"C:\X\vivaldi.exe",
            r"C:\X\msedge.exe",
            r"C:\X\firefox.exe",
            r"C:\X\zen.exe",
            r"C:\X\opera.exe",
        ] {
            app.browsers[browser_idx].exe = exe.to_string();
            // Индекс браузера выбора совпадает с позицией строки только у
            // первого демо-браузера — проверяем именно его строку.
            assert_eq!(app.choices[browser_idx].browser, 0);
            app.error = None;
            app.error_retry_privacy = false;
            app.confirm_with(&ctx, browser_idx, true);
            let (_, message) = app.error.clone().expect("подставной exe не запустится");
            assert!(
                !message.contains("Приватный запуск недоступен")
                    && !message.contains("Приватный контейнер недоступен"),
                "{exe}: гейт не должен блокировать поддерживаемый браузер: {message}"
            );
            assert!(!app.launched);
        }
        // Своя запись с известным stem флага не даёт: гейт блокирует.
        app.browsers[browser_idx].exe = r"C:\X\chrome.exe".to_string();
        app.config.custom = vec![crate::config::CustomEntry {
            name: "Mine".to_string(),
            command: r"C:\X\chrome.exe".to_string(),
            args: vec![],
        }];
        app.error = None;
        app.confirm_with(&ctx, browser_idx, true);
        let (_, custom_message) = app.error.clone().expect("отказ гейта показан");
        assert!(
            custom_message.contains("Приватный запуск недоступен"),
            "{custom_message}"
        );
        assert!(!app.launched);
    }

    #[test]
    fn privacy_mask_matches_gate_for_each_row_kind() {
        use crate::switcheroo_ui::MaskKind;
        let mut app = test_picker_app();
        let pick = |app: &PickerApp, find: &dyn Fn(&crate::profiles::Choice) -> bool| {
            let choice = app
                .choices
                .iter()
                .find(|c| find(c))
                .expect("демо-выборы содержат нужную строку")
                .clone();
            app.privacy_mask(&choice)
        };
        // Строка неизвестного браузера и его профиль: приглушены с причиной.
        let (kind, tip) = pick(&app, &|c| c.kind == crate::profiles::ChoiceKind::Browser);
        assert_eq!(kind, MaskKind::Blocked);
        assert!(tip.contains("нет известного флага"), "{tip}");
        let (kind, tip) = pick(&app, &|c| {
            c.kind == crate::profiles::ChoiceKind::Profile && c.container.is_none()
        });
        assert_eq!(kind, MaskKind::Blocked);
        assert!(tip.contains("нет известного флага"), "{tip}");
        // Контейнер: приглушён с контейнерной причиной.
        let (kind, tip) = pick(&app, &|c| c.kind == crate::profiles::ChoiceKind::Container);
        assert_eq!(kind, MaskKind::Blocked);
        assert!(tip.contains("контейнер"), "{tip}");
        // Поддерживаемый браузер: маска рабочая без запасной подсказки.
        app.browsers[0].exe = r"C:\X\chrome.exe".to_string();
        let (kind, tip) = pick(&app, &|c| {
            c.kind == crate::profiles::ChoiceKind::Browser && c.browser == 0
        });
        assert_eq!(kind, MaskKind::Active);
        assert!(tip.is_empty(), "{tip}");
    }

    #[test]
    fn subrow_mask_click_asks_private_for_this_row() {
        use crate::switcheroo_ui::MaskKind;
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let click_at = |x: f32, y: f32| {
            let pos = egui::pos2(x, y);
            [
                vec![egui::Event::PointerMoved(pos)],
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                }],
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            ]
        };
        let run = |events: Vec<egui::Event>, mask_kind: MaskKind, is_container: bool| {
            let mut action = None;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(440.0, 120.0),
                )),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let p = Palette::of_ctx(ui.ctx());
                PickerApp::sub_row(
                    ui,
                    &p,
                    7,
                    false,
                    Lang::Ru,
                    false,
                    &mut action,
                    PROFILE_SHIFT,
                    "Profile 1",
                    "Profile 1",
                    false,
                    false,
                    false,
                    "key",
                    None,
                    None,
                    Some(3),
                    None,
                    mask_kind,
                    "",
                    is_container,
                    DENSITY_COMPACT,
                );
            });
            out.textures_delta.clear();
            action
        };
        // Кадр раскладки, затем клик по центру зоны маски (x=378, как у строки
        // браузера) и клик по телу строки.
        let _ = run(vec![], MaskKind::Active, false);
        let mut mask_action = None;
        for events in click_at(378.0, 22.0) {
            if let Some(action) = run(events, MaskKind::Active, false) {
                mask_action = Some(action);
            }
        }
        assert!(
            matches!(mask_action, Some(UiAction::ConfirmPrivate(7))),
            "маска профиля — приватный запуск этой строки, не выбор карточки"
        );
        let _ = run(vec![], MaskKind::Active, false);
        let mut body_action = None;
        for events in click_at(150.0, 22.0) {
            if let Some(action) = run(events, MaskKind::Active, false) {
                body_action = Some(action);
            }
        }
        assert!(
            matches!(body_action, Some(UiAction::Confirm(7))),
            "клик по телу строки профиля запускает обычно"
        );
        // Приглушённая маска контейнера уходит тем же путём в гейт picker:
        // действие то же, решение «не запускать» — в confirm_with.
        let _ = run(vec![], MaskKind::Blocked, true);
        let mut blocked_action = None;
        for events in click_at(378.0, 22.0) {
            if let Some(action) = run(events, MaskKind::Blocked, true) {
                blocked_action = Some(action);
            }
        }
        assert!(matches!(blocked_action, Some(UiAction::ConfirmPrivate(7))));
    }

    #[test]
    fn help_keys_never_launch_or_close_the_picker() {
        let ctx = egui::Context::default();
        let mut app = test_picker_app();
        app.help_open = true;
        let out = run_keys(
            &ctx,
            &mut app,
            vec![
                key_event(Key::Enter),
                key_event(Key::Num1),
                key_event(Key::ArrowDown),
            ],
        );
        assert!(app.help_open, "клавиши панели не закрывают помощь");
        assert!(!has_close(&out), "панель не закрывает picker");
        assert_eq!(app.selected, 0, "клавиши панели не выбирают строку");

        // Esc при открытой помощи закрывает только её и не закрывает окно.
        let out = run_keys(&ctx, &mut app, vec![key_event(Key::Escape)]);
        assert!(!app.help_open, "Esc закрывает помощь");
        assert!(!has_close(&out), "Esc помощи не отменяет picker");

        // Enter на сфокусированной кнопке «Все клавиши» открывает помощь,
        // а не запускает выбранную строку.
        let id = egui::Id::new("test-help-button");
        app.help_button_id = Some(id);
        ctx.memory_mut(|m| m.request_focus(id));
        let out = run_keys(&ctx, &mut app, vec![key_event(Key::Enter)]);
        assert!(app.help_open, "Enter на кнопке открывает помощь");
        assert!(!has_close(&out), "активация помощи не закрывает picker");
    }

    #[test]
    fn escape_closes_help_before_search_and_window() {
        assert_eq!(escape_action(false, true, true), EscapeAction::CloseHelp);
        assert_eq!(escape_action(false, true, false), EscapeAction::CloseHelp);
        assert_eq!(escape_action(false, false, true), EscapeAction::ClearSearch);
        assert_eq!(
            escape_action(false, false, false),
            EscapeAction::CloseWindow
        );
    }

    #[test]
    fn mask_column_follows_only_row_width() {
        // Статусы живут в текстовом блоке, поэтому x маски зависит только от
        // правого края строки: у всех строк одной ширины он одинаков.
        let mask_left =
            |right: f32| right - SCROLLBAR_RESERVE - CHEV_ZONE_W - RAIL_GAP - MASK_ZONE_W;
        assert_eq!(mask_left(440.0), 440.0 - 14.0 - 28.0 - 4.0 - 32.0);
        assert_eq!(mask_left(560.0) - mask_left(440.0), 120.0);
        assert_eq!(BROWSER_RIGHT_ZONES_W, RIGHT_ZONES_W);
    }

    #[test]
    fn help_panel_caps_to_window_and_scrolls_list() {
        let rows = PickerApp::help_items().len();
        let (panel, list) = PickerApp::help_layout(240.0, rows);
        assert!(panel <= 180.0, "панель не выше места над футером");
        assert!(
            list < rows as f32 * PickerApp::HELP_ROW_H,
            "список должен прокручиваться"
        );
        let (panel, list) = PickerApp::help_layout(800.0, rows);
        assert!(panel < 800.0);
        assert_eq!(
            list,
            rows as f32 * PickerApp::HELP_ROW_H + (rows - 1) as f32 * PickerApp::HELP_ROW_GAP
        );
        let (panel, list) = PickerApp::help_layout(180.0, rows);
        assert!(panel <= 120.0);
        assert!(
            panel + HINT_ZONE_H + 12.0 <= 180.0 - 8.0,
            "на минимальном окне шапка панели остаётся в окне"
        );
        assert!(
            list < 2.0 * PickerApp::HELP_ROW_H + PickerApp::HELP_ROW_GAP,
            "на минимальном окне список прокручивается"
        );
    }

    #[test]
    fn help_keyboard_reaches_last_item_and_esc_closes() {
        let ctx = egui::Context::default();
        let mut app = test_picker_app();
        app.help_open = true;
        app.help_focus = 0;
        let len = PickerApp::help_items().len();
        for _ in 0..len {
            let out = run_keys(&ctx, &mut app, vec![key_event(Key::Tab)]);
            assert!(!has_close(&out));
        }
        assert_eq!(app.help_focus, len, "Tab дошёл до последнего пункта");
        let out = run_keys(&ctx, &mut app, vec![key_event(Key::Escape)]);
        assert!(!app.help_open);
        assert_eq!(app.help_focus, 0);
        assert!(!has_close(&out), "Esc помощи не отменяет picker");
    }

    #[test]
    fn empty_scenes_are_parsed_and_named() {
        assert_eq!(Scene::parse("empty-hidden"), Scene::EmptyHidden);
        assert_eq!(Scene::EmptyHidden.name(), "empty-hidden");
        assert_eq!(Scene::parse("search-empty"), Scene::SearchEmpty);
        assert_eq!(Scene::SearchEmpty.name(), "search-empty");
    }

    #[test]
    fn empty_needed_height_derives_window_from_real_content_bottom() {
        // Нужная высота: реальный низ контента + поле до кромки + нижнее
        // поле кадра — абсолютная величина, от текущей высоты не зависит.
        assert_eq!(
            empty_needed_height(310.0),
            310.0 + EMPTY_BOTTOM_PAD + BOTTOM_MARGIN_H
        );
        // Замер — пол высоты пустого окна: с нулём высота — формула, с
        // замером выше формулы — замер, ниже формулы — снова формула.
        let mut app = test_picker_app();
        app.browsers = Vec::new();
        app.choices = Vec::new();
        app.remember_visible_flag = false;
        let base = choices_height(&[], false, false, false, DENSITY_COMPACT);
        assert_eq!(app.window_height(false), base);
        app.empty_needed_h = base + 16.0;
        assert_eq!(app.window_height(false), base + 16.0);
        app.empty_needed_h = base - 16.0;
        assert_eq!(app.window_height(false), base);
    }

    #[test]
    fn empty_picker_enter_and_digits_launch_nothing() {
        // Переход в настройки не должен ничего открыть: выборов нет, Enter
        // и цифры — no-op (ранний выход до confirm), исход пуст, окно живо.
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        app.browsers = Vec::new();
        app.choices = Vec::new();
        for key in [Key::Enter, Key::Num1, Key::Num2] {
            let out = run_keys(&ctx, &mut app, vec![key_event(key)]);
            assert!(!has_close(&out), "пустой picker клавишами не закрывается");
            assert!(
                app.outcome.lock().unwrap().is_none(),
                "клавиши в пустом состоянии исход в настройки не ставят"
            );
        }
    }

    #[test]
    fn empty_state_texts_separate_no_installed_from_all_hidden() {
        // Нет установленных (и отсутствие причины) — прежний совет установить.
        for reason in [None, Some(PickerEmptyReason::NoInstalled)] {
            assert_eq!(
                empty_state_texts(Lang::Ru, reason),
                (
                    "Браузеры не найдены",
                    "Установите браузер и запустите Switcheroo снова."
                )
            );
            assert_eq!(
                empty_state_texts(Lang::En, reason),
                (
                    "No browsers found",
                    "Install a browser and run Switcheroo again."
                )
            );
        }
        // Все скрыты/удалены — другой заголовок и совет про настройки.
        assert_eq!(
            empty_state_texts(Lang::Ru, Some(PickerEmptyReason::AllHiddenOrRemoved)),
            (
                "Все браузеры скрыты или удалены",
                "Покажите скрытый браузер в настройках или обновите список."
            )
        );
        assert_eq!(
            empty_state_texts(Lang::En, Some(PickerEmptyReason::AllHiddenOrRemoved)),
            (
                "All browsers are hidden or removed",
                "Show a hidden browser in Settings or refresh the list."
            )
        );
        // Поиск без результатов — отдельная пара набора, не путать с этими.
        assert_eq!(text(Lang::Ru, "Ничего не найдено"), "Ничего не найдено");
        assert_eq!(text(Lang::En, "Ничего не найдено"), "Nothing found");
    }

    #[test]
    fn help_scene_is_parsed_and_named() {
        assert_eq!(Scene::parse("help"), Scene::Help);
        assert_eq!(Scene::Help.name(), "help");
        assert_eq!(Scene::parse("help-small"), Scene::HelpSmall);
        assert_eq!(Scene::HelpSmall.name(), "help-small");
        assert_eq!(Scene::parse("help-min"), Scene::HelpMin);
        assert_eq!(Scene::HelpMin.name(), "help-min");
    }

    #[test]
    fn count_labels_use_plural_forms() {
        use crate::switcheroo_ui::{CountKind, count_label};
        assert_eq!(count_label(Lang::Ru, CountKind::Profiles, 1), "1 профиль");
        assert_eq!(count_label(Lang::Ru, CountKind::Profiles, 3), "3 профиля");
        assert_eq!(count_label(Lang::Ru, CountKind::Profiles, 5), "5 профилей");
        assert_eq!(
            count_label(Lang::Ru, CountKind::Profiles, 11),
            "11 профилей"
        );
        assert_eq!(
            count_label(Lang::Ru, CountKind::Containers, 2),
            "2 контейнера"
        );
        assert_eq!(count_label(Lang::En, CountKind::Profiles, 1), "1 profile");
        assert_eq!(count_label(Lang::En, CountKind::Profiles, 2), "2 profiles");
        assert_eq!(
            count_label(Lang::En, CountKind::Containers, 1),
            "1 container"
        );
    }

    #[test]
    fn shift_tab_inside_picker_still_moves_focus_back() {
        // Граница функции: Shift читается только при открытии ссылки, внутри
        // уже открытого picker он не перехватывается — Shift+Tab в панели
        // помощи по-прежнему уводит фокус назад, окно не закрывается и
        // ничего не запускается.
        let ctx = egui::Context::default();
        let mut app = test_picker_app();
        app.help_open = true;
        let len = PickerApp::help_items().len();
        app.help_focus = len;
        let shift_tab = egui::Event::Key {
            key: Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::SHIFT,
        };
        let out = run_keys(&ctx, &mut app, vec![shift_tab]);
        assert_eq!(app.help_focus, len - 1, "Shift+Tab — фокус назад по панели");
        assert!(app.help_open, "Shift+Tab панель не закрывает");
        assert!(!has_close(&out), "Shift+Tab picker не отменяет");
        assert!(app.error.is_none(), "Shift+Tab ничего не запускает");
    }

    #[test]
    fn app_preselect_matches_only_rule_target_choice() {
        use crate::profiles::{Choice, ChoiceKind};
        let choice = |browser: usize, kind: ChoiceKind, profile: Option<&str>| Choice {
            browser,
            kind,
            profile: profile.map(str::to_string),
            container: None,
            explicit: true,
        };
        // Правило без профиля: окну приложения — только строка браузера.
        let bare = AppPreselect {
            browser: 1,
            profile: None,
        };
        assert!(bare.matches(&choice(1, ChoiceKind::Browser, None)));
        assert!(!bare.matches(&choice(1, ChoiceKind::Profile, Some("Profile 1"))));
        assert!(!bare.matches(&choice(0, ChoiceKind::Browser, None)));
        // Правило с профилем: тот же профиль (любой вид строки с ним) или
        // браузер с эффективным профилем правила; другой профиль — обычный путь.
        let with_profile = AppPreselect {
            browser: 1,
            profile: Some(crate::rules::ProfileRef {
                profile: "Profile 1".to_string(),
                container: None,
            }),
        };
        assert!(with_profile.matches(&choice(1, ChoiceKind::Profile, Some("Profile 1"))));
        assert!(with_profile.matches(&choice(1, ChoiceKind::Browser, Some("Profile 1"))));
        assert!(!with_profile.matches(&choice(1, ChoiceKind::Profile, Some("Profile 2"))));
        assert!(!with_profile.matches(&choice(1, ChoiceKind::Browser, None)));
        // Контейнер правила — тоже часть цели.
        let with_container = AppPreselect {
            browser: 1,
            profile: Some(crate::rules::ProfileRef {
                profile: "Profile 1".to_string(),
                container: Some("2".to_string()),
            }),
        };
        let mut container_choice = choice(1, ChoiceKind::Container, Some("Profile 1"));
        assert!(!with_container.matches(&container_choice));
        container_choice.container = Some("2".to_string());
        assert!(with_container.matches(&container_choice));
    }

    /// Тестовый picker с поддерживаемым Chrome вместо демо-браузера 0:
    /// обнаружение (Chromium, Profile 2) переехало под chrome.exe ключ.
    fn chrome_picker_app() -> PickerApp {
        let mut app = test_picker_app();
        let old_norm = crate::browsers::normalize_exe(&app.browsers[0].exe);
        app.browsers[0].exe = r"C:\X\chrome.exe".to_string();
        // Полный набор показа (#10) — тот же браузер под новым exe.
        if let Some(entry) = app.all_browsers.first_mut() {
            entry.exe = r"C:\X\chrome.exe".to_string();
        }
        if let Some(disc) = app.discovered.remove(&old_norm) {
            app.discovered
                .insert(crate::browsers::normalize_exe(&app.browsers[0].exe), disc);
        }
        app
    }

    fn app_target() -> AppPreselect {
        AppPreselect {
            browser: 0,
            profile: Some(crate::rules::ProfileRef {
                profile: "Profile 2".to_string(),
                container: None,
            }),
        }
    }

    #[test]
    fn app_privacy_combo_refused_then_explicit_repeat_opens_privately_without_app() {
        // Сочетание --app + приватный флаг не подтверждено: первая приватная
        // попытка по app-цели отказана без запуска (ни правило, ни MRU), явный
        // повтор того же действия («Повторить» путём гейта) уходит приватным
        // обычным путём.
        let ctx = egui::Context::default();
        let mut app = chrome_picker_app();
        app.app_preselect = Some(app_target());
        app.remember = true;
        let idx = app
            .choices
            .iter()
            .position(|c| {
                c.browser == 0
                    && c.kind == crate::profiles::ChoiceKind::Profile
                    && c.profile.as_deref() == Some("Profile 2")
            })
            .expect("подстрока Profile 2 видна в демо-выборах");
        app.confirm_with(&ctx, idx, true);
        let (_, message) = app.error.clone().expect("отказ сочетания показан");
        assert!(message.contains("не подтверждён"), "{message}");
        assert!(app.error_retry_privacy, "повтор — та же приватная попытка");
        assert!(!app.launched, "отказ ничего не запускает");
        assert!(app.config.rules.is_empty(), "при отказе правило не пишется");
        assert!(
            app.mru.entry_for_host("example.com").is_none(),
            "при отказе MRU не пишется"
        );
        // Явный повтор приватного действия по тому же выбору.
        app.confirm_with(&ctx, app.selected, app.error_retry_privacy);
        let (_, retry_message) = app.error.clone().expect("ошибка спауна показана");
        assert!(
            !retry_message.contains("не подтверждён"),
            "повтор не блокируется гейтом сочетания: {retry_message}"
        );
        assert!(
            !app.error_retry_privacy,
            "дальше — прежняя ошибка запуска, не отказ гейта"
        );
        assert!(!app.launched, "chrome.exe на диске нет — спаун отказал");
        assert!(
            app.app_privacy_declined.is_none(),
            "явный повтор отказ снял"
        );
    }

    #[test]
    fn app_preselect_enter_keeps_mode_and_f2_url_change_drops_it() {
        // Подтверждение того же адреса через F2 режим предвыбора сохраняет
        // (дальнейший Enter по цели — обычный app-путь confirm_with);
        // смена адреса сбрасывает намерение целиком.
        let ctx = egui::Context::default();
        let mut app = chrome_picker_app();
        app.app_preselect = Some(app_target());
        app.editing_url = true;
        app.url_edit_text = app.url.clone();
        assert!(app.commit_url_edit(&ctx), "тот же адрес подтверждается");
        assert!(
            app.app_preselect.is_some(),
            "без смены URL режим не перенесён и не сброшен"
        );

        app.editing_url = true;
        app.url_edit_text = "https://example.org/other".to_string();
        assert!(app.commit_url_edit(&ctx), "новый адрес подтверждается");
        assert_eq!(app.url, "https://example.org/other");
        assert!(
            app.app_preselect.is_none(),
            "устаревший режим прежнего адреса не переносится на новый"
        );
        assert!(app.app_privacy_declined.is_none());
    }

    #[test]
    fn ipc_app_rule_preselects_exact_non_default_profile() {
        // Принятый по IPC адрес с app-правилом на профиль не по умолчанию:
        // предвыбор — точная подстрока профиля (не строка браузера), иначе
        // подтверждение потеряло бы профиль приложения.
        let ctx = egui::Context::default();
        let mut app = chrome_picker_app();
        let target_norm = crate::browsers::normalize_exe(&app.browsers[0].exe);
        app.config.rules = vec![crate::rules::Rule {
            pattern: "example.com".to_string(),
            target: target_norm,
            enabled: true,
            profile: Some(crate::rules::ProfileRef {
                profile: "Profile 2".to_string(),
                container: None,
            }),
            action: crate::rules::RuleAction::ShowPicker,
            source_exe: None,
            app_window: true,
            rewrite: None,
            protocol: None,
        }];
        let closed = app.apply_incoming_message(
            &ctx,
            crate::ipc::Incoming {
                url: "https://example.com/page".to_string(),
                source_exe: None,
                force_picker: true,
            },
        );
        assert!(!closed, "Shift у отправителя прямого запуска не делает");
        let selected = &app.choices[app.selected];
        assert_eq!(
            selected.kind,
            crate::profiles::ChoiceKind::Profile,
            "выбран точный профиль правила, а не строка браузера: {selected:?}"
        );
        assert_eq!(selected.profile.as_deref(), Some("Profile 2"));
        let target = app
            .app_preselect
            .clone()
            .expect("намерение окна приложения задано");
        assert!(
            target.matches(selected),
            "выбор совпадает с целью окна приложения"
        );
    }

    #[test]
    fn incoming_new_address_drops_stale_app_intent_without_leaking_to_fallback() {
        // Пересечение #9×#10 на IPC: намерение окна приложения прошлого
        // показа целиком заменяется решением нового адреса. Без совпавшего
        // правила (запасной обычный показ) и с обычным правилом без
        // app-флага устаревшее намерение не переносится и не ставится.
        let ctx = egui::Context::default();
        let mut app = chrome_picker_app();
        app.app_preselect = Some(app_target());
        app.config.rules = Vec::new();
        app.config.no_match = crate::config::NoMatchAction::Picker;
        let closed = app.apply_incoming_message(
            &ctx,
            crate::ipc::Incoming {
                url: "https://no-rule.example/".to_string(),
                source_exe: None,
                force_picker: false,
            },
        );
        assert!(!closed, "picker-режим без правила окно не закрывает");
        assert!(
            app.app_preselect.is_none(),
            "устаревшее намерение прежнего адреса сброшено новым IPC"
        );
        assert!(app.app_privacy_declined.is_none());

        let mut app = chrome_picker_app();
        app.app_preselect = Some(app_target());
        let plain_target = crate::browsers::normalize_exe(&app.browsers[2].exe);
        app.config.rules = vec![crate::rules::Rule {
            pattern: "example.com".to_string(),
            target: plain_target,
            enabled: true,
            profile: None,
            action: crate::rules::RuleAction::Open,
            source_exe: None,
            app_window: false,
            rewrite: None,
            protocol: None,
        }];
        let closed = app.apply_incoming_message(
            &ctx,
            crate::ipc::Incoming {
                url: "https://example.com/plain".to_string(),
                source_exe: None,
                force_picker: false,
            },
        );
        // Выдуманный exe отсутствует: прямой запуск отклоняется, окно живо
        // с предвыбором цели обычного правила — и без app-намерения.
        assert!(!closed);
        assert!(
            app.app_preselect.is_none(),
            "обычное правило без app-флага намерение не наследует"
        );
    }

    #[test]
    fn forced_incoming_with_source_preselects_specific_rule_without_launch() {
        // Совместный кейс источника и Shift в уже открытом picker: при своём
        // источнике побеждает источниковое правило «Не открывать» (цель —
        // второй демо-браузер), force не даёт прямому запуску закрыть окно;
        // при чужом источнике то же сообщение предвыбирает общее правило.
        let ctx = egui::Context::default();
        let demos = demo_browsers();
        let generic_target = crate::browsers::normalize_exe(&demos[2].exe);
        let specific_target = crate::browsers::normalize_exe(&demos[1].exe);
        let base_rule = |target: String, action, source: Option<&str>| crate::rules::Rule {
            pattern: "example.com".to_string(),
            target,
            enabled: true,
            profile: None,
            action,
            source_exe: source.map(str::to_string),
            app_window: false,
            rewrite: None,
            protocol: None,
        };
        let setup = |app: &mut PickerApp| {
            app.config.rules = vec![
                base_rule(generic_target.clone(), crate::rules::RuleAction::Open, None),
                base_rule(
                    specific_target.clone(),
                    crate::rules::RuleAction::DoNothing,
                    Some(r"c:\tools\mail.exe"),
                ),
            ];
        };
        let row_of = |app: &PickerApp, browser: usize| {
            app.choices
                .iter()
                .position(|c| {
                    c.browser == browser && c.kind == crate::profiles::ChoiceKind::Browser
                })
                .expect("строка демо-браузера в списке")
        };
        // Свой источник: источниковое правило, цель предвыбрана, окно живо.
        let mut app = test_picker_app();
        setup(&mut app);
        let want = row_of(&app, 1);
        let closed = app.apply_incoming_message(
            &ctx,
            crate::ipc::Incoming {
                url: "https://example.com/forced".to_string(),
                source_exe: Some(r"c:\tools\mail.exe".to_string()),
                force_picker: true,
            },
        );
        assert!(!closed, "forced incoming не закрывает picker");
        assert_eq!(
            app.selected, want,
            "предвыбран браузер источникового правила"
        );
        assert!(app.force_picker);
        assert_eq!(app.source_exe.as_deref(), Some(r"c:\tools\mail.exe"));
        assert!(app.error.is_none(), "прямого запуска не было — ошибки нет");
        // Чужой источник: общее правило, его браузер предвыбран, окно живо.
        let mut app = test_picker_app();
        setup(&mut app);
        let want = row_of(&app, 2);
        let closed = app.apply_incoming_message(
            &ctx,
            crate::ipc::Incoming {
                url: "https://example.com/forced".to_string(),
                source_exe: Some(r"c:\tools\chat.exe".to_string()),
                force_picker: true,
            },
        );
        assert!(!closed);
        assert_eq!(app.selected, want, "предвыбран браузер общего правила");
    }

    fn tie_rule(pattern: &str, target_exe: &str) -> crate::rules::Rule {
        crate::rules::Rule {
            pattern: pattern.to_string(),
            target: crate::browsers::normalize_exe(target_exe),
            enabled: true,
            profile: None,
            action: crate::rules::RuleAction::Open,
            source_exe: None,
            app_window: false,
            rewrite: None,
            protocol: None,
        }
    }

    #[test]
    fn tie_keys_carry_app_window_of_variant_except_do_nothing_and_container() {
        // Пересечение ничьи с окном приложения (#12×#9): app-вариант несёт
        // флаг своего правила; «Не открывать» и контейнерный профиль —
        // нет (как предвыбор окна приложения у единственного правила).
        let demos = demo_browsers();
        let mut config = crate::config::Settings::default();
        let mut nothing = tie_rule("*.example.com", &demos[0].exe);
        nothing.action = crate::rules::RuleAction::DoNothing;
        nothing.app_window = true;
        let mut app_second = tie_rule("example.com", &demos[2].exe);
        app_second.app_window = true;
        config.rules = vec![nothing, app_second];
        let keys = tie_target_keys(&demos, &config, "https://example.com/", None);
        assert_eq!(keys.len(), 2, "{keys:?}");
        assert!(
            !keys[0].app_window,
            "«Не открывать» окна приложения не несёт"
        );
        assert!(keys[1].app_window);
        let mut container_app = tie_rule("example.com", &demos[0].exe);
        container_app.app_window = true;
        container_app.profile = Some(crate::rules::ProfileRef {
            profile: "Default".to_string(),
            container: Some("1".to_string()),
        });
        config.rules = vec![tie_rule("*.example.com", &demos[2].exe), container_app];
        let keys = tie_target_keys(&demos, &config, "https://example.com/", None);
        assert_eq!(keys.len(), 2, "{keys:?}");
        assert!(keys.iter().all(|key| !key.app_window), "{keys:?}");
    }

    #[test]
    fn tie_app_intent_matches_only_exact_variant_choice() {
        // Подтверждение строки браузера и чужого профиля намерения окна
        // приложения варианта ничьи не получают — только его точный выбор.
        let mut app = test_picker_app();
        app.tie_targets = vec![TieTarget {
            browser: 0,
            profile: Some("Default".to_string()),
            container: None,
            app_window: true,
        }];
        let choice = |kind, profile, container| crate::profiles::Choice {
            browser: 0,
            kind,
            profile,
            container,
            explicit: false,
        };
        use crate::profiles::ChoiceKind;
        assert!(app.app_intent_for(&choice(
            ChoiceKind::Profile,
            Some("Default".to_string()),
            None,
        )));
        assert!(!app.app_intent_for(&choice(ChoiceKind::Browser, None, None)));
        assert!(!app.app_intent_for(&choice(
            ChoiceKind::Profile,
            Some("Profile 2".to_string()),
            None,
        )));
    }

    #[test]
    fn tie_filters_to_competing_browsers_and_show_all_restores() {
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        let demos = demo_browsers();
        app.config.rules = vec![
            tie_rule("example.com", &demos[0].exe),
            tie_rule("*.example.com", &demos[2].exe),
        ];
        app.sync_tie_for_url(true);
        assert_eq!(app.tie_targets.len(), 2);
        assert!(app.tie_banner_visible());
        let shown: Vec<usize> = app
            .filtered()
            .iter()
            .map(|&idx| app.choices[idx].browser)
            .collect();
        assert!(
            shown.iter().all(|browser| *browser == 0 || *browser == 2),
            "только соперничающие браузеры: {shown:?}"
        );
        assert!(
            app.filtered().iter().any(|&idx| {
                app.choices[idx].browser == 0
                    && app.choices[idx].kind == crate::profiles::ChoiceKind::Browser
            }),
            "первый вариант виден и выбран"
        );
        assert_eq!(app.choices[app.selected].browser, 0);
        // Поиск пересекается с фильтром, а не отменяет его.
        app.search_query = "demo".to_string();
        assert!(
            app.filtered().is_empty(),
            "несоперничающий совпал поиском — скрыт ничьей"
        );
        app.search_query = "sample".to_string();
        assert_eq!(app.filtered().len(), 1, "соперничающий поиском найден");
        app.search_query.clear();
        // «Показать все» возвращает полный список на этот показ.
        app.tie_show_all = true;
        assert_eq!(app.filtered().len(), app.choices.len());
        assert!(
            app.tie_banner_visible(),
            "строка ничьи видна и в развёрнутом виде"
        );
    }

    #[test]
    fn tie_same_profile_target_is_not_duplicated_in_filter() {
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        let demos = demo_browsers();
        let with_profile = |pattern: &str, exe: &str, profile: &str| {
            let mut rule = tie_rule(pattern, exe);
            rule.profile = Some(crate::rules::ProfileRef {
                profile: profile.to_string(),
                container: None,
            });
            rule
        };
        app.config.rules = vec![
            with_profile("example.com", &demos[0].exe, "Default"),
            with_profile("*.example.com", &demos[0].exe, "Default"),
            tie_rule("example.com", &demos[2].exe),
        ];
        app.sync_tie_for_url(true);
        assert_eq!(app.tie_targets.len(), 2, "дубль профиля снят в вариантах");
        let shown: Vec<&crate::profiles::Choice> = app
            .filtered()
            .iter()
            .map(|&idx| &app.choices[idx])
            .collect();
        // Первый браузер: только строка браузера и профиль Default, не остальные.
        assert!(
            shown.iter().all(|choice| {
                choice.browser == 2
                    || choice.kind == crate::profiles::ChoiceKind::Browser
                    || choice.profile.as_deref() == Some("Default")
            }),
            "чужие профили скрыты: {shown:?}"
        );
        assert!(
            shown.iter().any(|choice| {
                choice.browser == 0 && choice.profile.as_deref() == Some("Default")
            }),
            "вариант-профиль показан один раз"
        );
    }

    #[test]
    fn tie_recomputed_on_f2_commit_and_cleared_without_tie() {
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        let demos = demo_browsers();
        app.config.rules = vec![
            tie_rule("example.com", &demos[0].exe),
            tie_rule("*.example.com", &demos[2].exe),
            tie_rule("other.example", &demos[3].exe),
            tie_rule("*.other.example", &demos[4].exe),
        ];
        app.sync_tie_for_url(true);
        assert!(
            app.tie_targets
                .iter()
                .all(|key| key.browser == 0 || key.browser == 2)
        );
        app.start_url_edit(&ctx);
        assert!(
            !app.tie_banner_visible(),
            "на время правки строка ничьи скрыта"
        );
        app.url_edit_text = "https://other.example/page".to_string();
        assert!(app.commit_url_edit(&ctx));
        assert!(
            app.tie_targets
                .iter()
                .all(|key| key.browser == 3 || key.browser == 4),
            "фильтр нового адреса: {:?}",
            app.tie_targets
        );
        assert_eq!(
            app.choices[app.selected].browser, 3,
            "первый вариант нового адреса"
        );
        // Адрес без ничьи: фильтр снят, список полный.
        app.start_url_edit(&ctx);
        app.url_edit_text = "https://quiet.example/".to_string();
        assert!(app.commit_url_edit(&ctx));
        assert!(app.tie_targets.is_empty());
        assert_eq!(app.filtered().len(), app.choices.len());
    }

    #[test]
    fn tie_incoming_never_launches_directly_and_old_first_keeps_order() {
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let demos = demo_browsers();
        // Ничья «Открыть сразу»: принятый адрес не запускает ни цель
        // (выдуманный exe дал бы ошибку), а показывает варианты.
        let mut app = test_picker_app();
        app.config.rules = vec![
            tie_rule("example.com", &demos[0].exe),
            tie_rule("*.example.com", &demos[2].exe),
        ];
        let closed =
            app.apply_incoming_message(&ctx, crate::ipc::Incoming::new("https://example.com/tie"));
        assert!(!closed);
        assert!(!app.tie_targets.is_empty());
        assert!(app.error.is_none(), "прямого запуска при ничьей не было");
        assert_eq!(
            app.choices[app.selected].browser, 0,
            "предвыбор первого варианта"
        );
        // Старый порядок: фильтр выключен настройкой, ничьи в окне нет.
        let mut app = test_picker_app();
        app.config.rules = vec![
            tie_rule("example.com", &demos[0].exe),
            tie_rule("*.example.com", &demos[2].exe),
        ];
        app.config.ask_on_rule_tie = false;
        app.sync_tie_for_url(true);
        assert!(app.tie_targets.is_empty());
        assert_eq!(app.filtered().len(), app.choices.len());
    }

    #[test]
    fn incoming_do_nothing_tie_merge_closes_without_launch() {
        // Пересечение #12×#10: «Не открывать» по IPC в открытом окне единое
        // решение гасит показом без запуска (семантика принята в #10 поверх
        // прежнего предвыбора на базе #12) — окно закрывается, ошибки нет.
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        let demos = demo_browsers();
        let mut rule = tie_rule("example.com", &demos[0].exe);
        rule.action = crate::rules::RuleAction::DoNothing;
        app.config.rules = vec![rule];
        let closed = app.apply_incoming_message(
            &ctx,
            crate::ipc::Incoming::new("https://example.com/blocked"),
        );
        assert!(closed, "«Не открывать» по IPC гасит показ без запуска");
        assert!(app.error.is_none(), "«Не открывать» ничего не запустило");
    }

    #[test]
    fn tie_banner_short_texts_fit_one_line_in_both_languages() {
        // Суд 96707e1: видимая строка — короткое объяснение целиком с действием
        // через «·» в одну строку в RU и EN, в обоих режимах; полная причина
        // длинной формулировки живёт в подсказке, а не режется на экране.
        for lang in [Lang::Ru, Lang::En] {
            for show_all in [false, true] {
                let (explain, action, tip) = tie_banner_texts(lang, show_all);
                assert_eq!(
                    tie_zone_height(explain, action),
                    TIE_ZONE_H,
                    "не влезает в одну строку: {lang:?} show_all={show_all}: {explain} · {action}"
                );
                assert!(
                    !explain.contains('…'),
                    "многоточие в видимом тексте: {explain}"
                );
                assert!(
                    tip.contains("одинаково точно") || tip.contains("equally precisely"),
                    "полная причина в подсказке потеряна: {tip}"
                );
            }
        }
        // Длинная локаль: высота растёт переносом целиком, а не обрезкой —
        // 120 символов объяснения = 3 строки по TIE_WRAP_CHARS/строке.
        let long = "a".repeat(120);
        assert_eq!(tie_zone_height(&long, "Показать все"), 24.0 + 3.0 * 16.0);
        assert_eq!(tie_zone_height("коротко", "Показать все"), TIE_ZONE_H);
    }

    #[test]
    fn tie_toggle_action_flips_filter_and_clamps_selection() {
        // Путь клика «Показать все»/«Только совпавшие»: тот же обработчик, что
        // вызывает кадр по клику (`on_tie_toggle_clicked`).
        let ctx = egui::Context::default();
        crate::accent::install(&ctx, ThemeChoice::Dark);
        let mut app = test_picker_app();
        let demos = demo_browsers();
        app.config.rules = vec![
            tie_rule("example.com", &demos[0].exe),
            tie_rule("*.example.com", &demos[2].exe),
        ];
        app.sync_tie_for_url(true);
        assert!(!app.tie_show_all);
        assert!(app.filtered().len() < app.choices.len());
        // Клик «Показать все»: полный список, прежний выбор не тронут.
        let demo_row = app
            .choices
            .iter()
            .position(|choice| {
                choice.browser == 1 && choice.kind == crate::profiles::ChoiceKind::Browser
            })
            .unwrap();
        app.selected = demo_row;
        app.on_tie_toggle_clicked(&ctx);
        assert!(app.tie_show_all);
        assert_eq!(app.filtered().len(), app.choices.len());
        assert_eq!(app.selected, demo_row);
        // Клик «Только совпавшие»: фильтр вернулся, выбор клампится в вариант.
        app.on_tie_toggle_clicked(&ctx);
        assert!(!app.tie_show_all);
        assert!(app.filtered().len() < app.choices.len());
        assert!(
            app.filtered().contains(&app.selected),
            "выбор обязан быть видимым вариантом после обратного клика"
        );
        assert_eq!(app.choices[app.selected].browser, 0);
    }

    #[test]
    fn incoming_do_nothing_closes_without_launch() {
        // Единое ядро и в открытом окне: «Не открывать» без Shift по IPC не
        // запускает браузер (раньше этот путь правило игнорировал) и
        // завершает показ.
        let ctx = egui::Context::default();
        let demos = demo_browsers();
        let target0 = crate::browsers::normalize_exe(&demos[0].exe);
        let mut app = test_picker_app();
        app.config.rules = vec![crate::rules::Rule {
            pattern: "example.com".to_string(),
            target: target0.clone(),
            enabled: true,
            profile: None,
            action: crate::rules::RuleAction::DoNothing,
            source_exe: None,
            app_window: false,
            rewrite: None,
            protocol: None,
        }];
        let closed = app.apply_incoming_message(
            &ctx,
            crate::ipc::Incoming {
                url: "https://example.com/suppressed".to_string(),
                source_exe: None,
                force_picker: false,
            },
        );
        assert!(closed, "«Не открывать» по IPC завершает показ без запуска");
        assert!(app.error.is_none());
    }

    #[test]
    fn incoming_uses_fresh_running_snapshot_not_showing_one() {
        // Регрессия суда: набор запущенных изменился между показом и IPC.
        // Устаревший снимок окна считает запущенным Sample (его прямой
        // запуск выдуманного exe отклонится — предвыбор был бы его);
        // свежий снимок на запрос видит только процесс самого теста —
        // имя его exe подставлено первому браузеру в несуществующий
        // каталог (запуск по-прежнему отклоняется, но предвыбор честный),
        // а Sample свежим снимком не запущен. Решение обязано взять
        // свежий набор, как первичный запуск и тестер.
        let ctx = egui::Context::default();
        let mut app = test_picker_app();
        app.config.rules = Vec::new();
        app.config.no_match = crate::config::NoMatchAction::OnlyRunningBrowser;
        app.running = vec![false; app.browsers.len()];
        app.running[2] = true; // устаревший снимок показа
        let self_exe_name = std::env::current_exe()
            .expect("путь тест-бинаря")
            .file_name()
            .expect("имя тест-бинаря")
            .to_string_lossy()
            .into_owned();
        let fresh_exe = format!(r"C:\w2-10-no-such-dir\{self_exe_name}");
        app.browsers[0].exe = fresh_exe.clone();
        app.all_browsers[0].exe = fresh_exe;
        let row_of = |app: &PickerApp, browser: usize| {
            app.choices
                .iter()
                .position(|c| {
                    c.browser == browser && c.kind == crate::profiles::ChoiceKind::Browser
                })
                .expect("строка демо-браузера в списке")
        };
        let want_fresh = row_of(&app, 0);
        let closed = app.apply_incoming_message(
            &ctx,
            crate::ipc::Incoming {
                url: "https://fresh-running.example/".to_string(),
                source_exe: None,
                force_picker: false,
            },
        );
        assert!(!closed, "ошибка прямого запуска не закрывает окно");
        assert_eq!(
            app.selected, want_fresh,
            "предвыбран свежий единственный запущенный, не устаревший снимок показа"
        );
        assert!(
            app.running[0],
            "статусы запущенности освежены тем же снимком"
        );
        assert!(!app.running[2], "Sample свежим снимком не запущен");
    }

    #[test]
    fn incoming_hidden_explicit_fallback_target_launches_from_full_list() {
        // Регрессия суда: явно заданная цель скрыта из окна выбора.
        // Кандидаты IPC раньше ограничивались видимым списком — запасной
        // браузер отсутствовал в них и решение уходило в picker. Теперь
        // цель полного набора запускается напрямую и закрывает показ,
        // как с первичного входа. Стаб — сам тест-бинарь (успешный спавн
        // с адресом-фильтром завершается без тестов); на старом коде
        // тест падал бы в picker и окно осталось бы открыто.
        let ctx = egui::Context::default();
        let mut app = test_picker_app();
        app.config.rules = Vec::new();
        let stub_exe = std::env::current_exe()
            .expect("путь тест-бинаря")
            .to_string_lossy()
            .into_owned();
        let hidden_norm = crate::browsers::normalize_exe(&stub_exe);
        app.all_browsers.push(Browser {
            name: "Hidden Stub".to_string(),
            exe: stub_exe,
            arg_template: vec!["%1".to_string()],
            is_default: false,
            exists: true,
        });
        app.config.no_match = crate::config::NoMatchAction::FallbackBrowser;
        app.config.no_match_fallback = Some(crate::config::FallbackTarget {
            browser: hidden_norm,
            profile: None,
        });
        // Устаревшее намерение прежнего показа: запасной запуск его не наследует.
        app.app_preselect = Some(AppPreselect {
            browser: 0,
            profile: None,
        });
        let closed = app.apply_incoming_message(
            &ctx,
            crate::ipc::Incoming {
                url: "https://hidden-fallback.example/".to_string(),
                source_exe: None,
                force_picker: false,
            },
        );
        assert!(
            closed,
            "скрытая явная запасная цель запускается из полного набора"
        );
        assert!(
            app.app_preselect.is_none(),
            "запасной запуск окно приложения не наследует"
        );
    }

    #[test]
    fn help_lists_shift_at_open_before_picker_keys() {
        // Пункт помощи про Shift — про момент открытия, первым в списке,
        // с переводом (тест словаря ловит отсутствующий EN отдельно).
        let (keys, desc) = PickerApp::help_items()[0];
        assert_eq!(keys, &["Shift"]);
        assert_eq!(text(Lang::En, desc), "Show picker on open");
        assert_eq!(text(Lang::Ru, desc), "Показать выбор при открытии");
    }

    #[test]
    fn help_lists_only_declared_actions() {
        let items = PickerApp::help_items();
        // 12 пунктов: 9 прежних действий окна + F2 (правка адреса) + Shift при
        // открытии ссылки + Ctrl+O (оригинал/напрямую).
        assert_eq!(items.len(), 12);
        for (keys, label) in items {
            assert!(!keys.is_empty());
            assert_ne!(text(Lang::En, label), *label, "нет перевода: {label}");
        }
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
        // Список: 65+36+36+65+65 с панелью 8+6 / 6+8 = 321; окно 81+321+40+14 (+102)(+20)(поиск +13).
        assert_eq!(
            choices_height(&expanded, false, false, false, DENSITY_COMPACT),
            456.0
        );
        assert_eq!(
            choices_height(&expanded, true, false, false, DENSITY_COMPACT),
            558.0
        );
        assert_eq!(
            choices_height(&expanded, true, true, false, DENSITY_COMPACT),
            578.0
        );
        assert_eq!(
            choices_height(&expanded, false, false, true, DENSITY_COMPACT),
            469.0
        );
        assert_eq!(
            choices_height(&expanded, true, false, true, DENSITY_COMPACT),
            571.0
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
        // (560 − поля 28) − сетка 110 − слот с отступами (12+44+8) = 358px.
        assert_eq!(picker_width(crate::config::PickerDensity::Compact), 440.0);
        assert_eq!(picker_width(crate::config::PickerDensity::Large), 560.0);
        let large_name_budget = (picker_width(crate::config::PickerDensity::Large) - 28.0)
            - BROWSER_RIGHT_ZONES_W
            - (12.0 + DENSITY_LARGE.icon_slot + 8.0);
        assert_eq!(large_name_budget, 358.0);
        let compact_name_budget = (picker_width(crate::config::PickerDensity::Compact) - 28.0)
            - BROWSER_RIGHT_ZONES_W
            - (12.0 + DENSITY_COMPACT.icon_slot + 8.0);
        assert_eq!(compact_name_budget, 254.0);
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
        // 3 браузера крупно: список 80*3 + 2*8 = 256; окно 81+256+40+14 = 391,
        // с запоминанием +102 = 493, с предпросмотром +20 = 513.
        assert_eq!(
            choices_height(&browsers_only(3), false, false, false, DENSITY_LARGE),
            391.0
        );
        assert_eq!(
            choices_height(&browsers_only(3), true, false, false, DENSITY_LARGE),
            493.0
        );
        assert_eq!(
            choices_height(&browsers_only(3), true, true, false, DENSITY_LARGE),
            513.0
        );
        // Поиск (+13) и ошибка запуска (+216 и высота блока по длине) — те же прибавки.
        assert_eq!(
            choices_height(&browsers_only(3), true, false, true, DENSITY_LARGE),
            506.0
        );
        assert_eq!(
            choices_height(&browsers_only(3), true, false, true, DENSITY_LARGE)
                + error_block_height("Example Browser", "The system cannot find x"),
            506.0 + 152.0
        );
        // Развёрнуто крупно: 80+56+56+80+80 + панель 8+6 / 6+8 = 390; окно 81+390+40+14 = 525.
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
            525.0
        );
        assert_eq!(
            choices_height(&expanded, false, false, true, DENSITY_LARGE),
            538.0
        );
        // Пустой показ от плотности не зависит (кнопка настроек — та же).
        assert_eq!(
            choices_height(&[], true, false, false, DENSITY_LARGE),
            272.0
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
    fn file_shaped_display_uses_folder_remember_and_no_url_edit() {
        // Локальный файл: карточка запоминания видна по папке при браузерах,
        // валидатор правки адреса остаётся строгим http(s) (файл в F2 негоден),
        // а сама правка из показа файла не начинается никогда.
        assert!(remember_visible("file:///C:/docs/a.html", 2));
        assert!(remember_visible("file:///C:/a.htm", 1));
        assert!(!remember_visible("file:///C:/docs/a.html", 0));
        assert_eq!(
            validate_url_edit("file:///C:/docs/a.html"),
            Err(UrlEditError::Invalid)
        );
        let ctx = egui::Context::default();
        let mut app = test_picker_app();
        app.file_link = crate::file_link::parse_file_input("file:///C:/docs/a.html", None);
        assert!(app.file_link.is_some());
        app.start_url_edit(&ctx);
        assert!(!app.editing_url, "F2 у файла правку не начинает");
        // Предупреждения о побеждающем доменном правиле у файла нет никогда.
        app.remember = true;
        app.remember_visible_flag = true;
        assert!(app.remember_warning_text().is_none());
        let (host, path) = crate::switcheroo_ui::split_host_path("file:///C:/docs/a.html");
        assert_eq!(host, "a.html");
        assert_eq!(path, r"C:\docs");
    }

    #[test]
    fn preview_subject_elides_to_budget_by_measure() {
        // Замер — условные 10px на символ: строка целиком шире бюджета —
        // середина заменена многоточием под бюджет; влезающая не тронута.
        let measure = |s: &str| s.chars().count() as f32 * 10.0;
        assert_eq!(
            crate::switcheroo_ui::elide_middle_to_budget("short", 100.0, measure),
            "short"
        );
        let shown = crate::switcheroo_ui::elide_middle_to_budget(
            "C:\\Example Docs\\reports",
            150.0,
            measure,
        );
        assert!(shown.contains('…'), "{shown}");
        assert!(measure(&shown) <= 150.0, "{shown}");
        assert!(shown.starts_with("C:"), "{shown}");
        assert!(shown.ends_with("reports"), "{shown}");
    }

    #[test]
    fn preview_folder_elides_middle_of_long_paths() {
        assert_eq!(elide_preview_folder(r"C:\docs"), r"C:\docs");
        let long = r"C:\Example Docs\reports\page.html";
        let shown = elide_preview_folder(long);
        assert!(shown.contains('…'), "{shown}");
        assert!(shown.chars().count() <= 30, "{shown}");
        assert!(shown.starts_with(r"C:\Example Docs"), "{shown}");
        assert!(shown.ends_with("page.html"), "{shown}");
    }

    #[cfg(windows)]
    #[test]
    fn file_with_http_text_inside_prepares_as_file_not_link() {
        // Судья W3-15 п.4: содержимое файла программой не читается — файл,
        // внутри которого лежит http-адрес, готовится как файл (file://),
        // а не как ссылка; обёртка и очистка к нему не применены.
        let dir = std::env::temp_dir().join(format!(
            "switcheroo-picker-filecontent-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("inside.html");
        std::fs::write(&file, "https://example.com/not-a-link?utm_source=x").unwrap();
        let mut config = demo_picker_config();
        config.local_files = true;
        config.unwrap_known_links = true;
        config.clean_tracking = true;
        let raw = file.to_string_lossy().replace('\\', "/");
        let prepared = PreparedUrl::prepare(&raw, &config, None, false);
        let link = prepared.file.expect("файл признан файлом, не ссылкой");
        assert!(
            link.launch_url.starts_with("file:///"),
            "{}",
            link.launch_url
        );
        assert_eq!(prepared.cleaned.url, link.launch_url);
        assert!(prepared.wrapped.is_none(), "обёртки у файла нет");
        assert!(
            prepared.cleaned.removed.is_empty(),
            "очистка к файлу не применялась"
        );
        assert!(!prepared.cleaned.url.contains("utm_source"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn http_incoming_replaces_file_display_wholly() {
        // Судья W3-15 п.4: http-адрес (даже с `.html` в конце пути) — ссылка,
        // а не файл: принятый по IPC он целиком заменяет файловый показ.
        let ctx = egui::Context::default();
        let mut app = test_picker_app();
        app.file_link = crate::file_link::parse_file_input("file:///C:/docs/a.html", None);
        app.url = "file:///C:/docs/a.html".to_string();
        let _ = app.apply_incoming_message(
            &ctx,
            crate::ipc::Incoming::new("https://example.com/page.html"),
        );
        assert!(app.file_link.is_none(), "http-вход файловый показ снял");
        assert_eq!(app.url, "https://example.com/page.html");
    }

    #[test]
    fn file_confirm_failure_writes_no_domain_or_folder_rule() {
        // Демо-exe на диске нет: запуск отказывает, и запоминание (ни доменное,
        // ни папки) при отказе не пишется — файловая ветка confirm ведёт себя
        // как доменная до точки записи.
        let ctx = egui::Context::default();
        let mut app = test_picker_app();
        app.file_link = crate::file_link::parse_file_input("file:///C:/docs/a.html", None);
        app.url = "file:///C:/docs/a.html".to_string();
        app.remember = true;
        app.remember_visible_flag = true;
        app.confirm_with(&ctx, 0, false);
        assert!(app.error.is_some(), "спawn выдуманного exe обязан отказать");
        assert!(app.config.rules.is_empty(), "доменное правило не пишется");
        assert!(app.config.file_rules.is_empty(), "правило папки не пишется");
    }

    #[test]
    fn long_error_message_grows_the_block() {
        let short = error_block_height(
            "Example Browser",
            "The system cannot find the file specified. (os error 2)",
        );
        assert_eq!(short, 152.0);
        let long = error_block_height("Example Browser", &"ошибка ".repeat(30));
        assert!(long > short, "длинная ошибка: {long} > {short}");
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

    #[test]
    fn screenshots_scroll_frac_and_min_height_parse() {
        let base: Vec<String> = [
            "switcheroo",
            "--screenshot",
            "out.png",
            "--scene",
            "settings",
            "--tab",
            "program",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let shots = Shots::from_args(&base).unwrap();
        assert_eq!(shots.queue.front().unwrap().scroll_frac, 0.0);
        assert_eq!(shots.size[1], crate::config::WINDOW_MAX_HEIGHT);

        let with_frac: Vec<String> = base
            .iter()
            .cloned()
            .chain(["--scroll-frac".to_string(), "0.45".to_string()])
            .collect();
        let shots = Shots::from_args(&with_frac).unwrap();
        assert_eq!(shots.queue.front().unwrap().scroll_frac, 0.45);

        // `--scroll-bottom` — прежний синоним доли 1; мусор и вне диапазона — 0.
        let bottom: Vec<String> = base
            .iter()
            .cloned()
            .chain(["--scroll-bottom".to_string()])
            .collect();
        assert_eq!(
            Shots::from_args(&bottom)
                .unwrap()
                .queue
                .front()
                .unwrap()
                .scroll_frac,
            1.0
        );
        for bad in ["1.5", "-0.2", "мусор"] {
            let args: Vec<String> = base
                .iter()
                .cloned()
                .chain(["--scroll-frac".to_string(), bad.to_string()])
                .collect();
            assert_eq!(
                Shots::from_args(&args)
                    .unwrap()
                    .queue
                    .front()
                    .unwrap()
                    .scroll_frac,
                0.0,
                "{bad}"
            );
        }

        // Минимальная высота — только программная вкладка сцены настроек.
        let min_h: Vec<String> = base
            .iter()
            .cloned()
            .chain(["--min-height".to_string()])
            .collect();
        assert_eq!(
            Shots::from_args(&min_h).unwrap().size[1],
            crate::config::WINDOW_MIN_HEIGHT
        );
    }
}
