//! Общие данные и чистые помощники экрана выбора для GPUI-бинарника:
//! строки RU/EN, формулы высоты, фильтр поиска, ничья правил, демо-данные.
//! Перенесено из `picker.rs` / `switcheroo_ui.rs` без egui-типов.
#![allow(dead_code)]

use crate::browsers::Browser;
use crate::config::{LangCfg, PickerEmptyReason, Settings};

pub(crate) const TIE_ZONE_H: f32 = 24.0;
pub(crate) const TIE_WRAP_CHARS: f32 = 48.0;
pub(crate) const TIE_WRAP_LINE_H: f32 = 16.0;
pub(crate) const TIE_LINE_MAX_CHARS: usize = 56;

pub(crate) const SHOT_SAVE_ERROR: &str = "The system cannot find the path specified. (os error 3)";

const REMEMBER_SITE_HELP: &str =
    "После открытия Switcheroo сохранит правило для этого сайта. Изменить его можно в настройках.";
const REMEMBER_FOLDER_HELP: &str = "После открытия файла правило охватит эту папку и все подпапки. Управление: «Правила» → «Папки».";

pub(crate) fn remember_help(lang: LangCfg, folder: bool) -> &'static str {
    let key = if folder {
        REMEMBER_FOLDER_HELP
    } else {
        REMEMBER_SITE_HELP
    };
    tr_key(lang, key)
}

pub(crate) fn text(lang: LangCfg, key: &str) -> &str {
    match lang {
        LangCfg::Ru => key,
        LangCfg::En => STRINGS
            .iter()
            .find(|(ru, _)| *ru == key)
            .map_or(key, |(_, en)| *en),
    }
}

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
    ("Профиль не найден", "Profile not found"),
    ("Контейнер не найден", "Container not found"),
    ("По умолчанию", "Default"),
    ("Не удалось открыть ссылку", "Could not open the link"),
    (
        "Не удалось запустить браузер",
        "Could not start the browser",
    ),
    (
        "Завершился с кодом ошибки {}.",
        "Exited with error code {}.",
    ),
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
    ("Закрепить поверх всех", "Keep on top"),
    ("Открепить окно", "Unpin window"),
    ("Подробнее: запоминание", "Details: remember my choice"),
    ("Скрыть пояснение", "Hide details"),
    (
        REMEMBER_SITE_HELP,
        "After opening the link, Switcheroo saves a rule for this site. You can edit it in Settings.",
    ),
    (
        REMEMBER_FOLDER_HELP,
        "Once the file opens, the rule covers this folder and its subfolders. Manage it under Rules → Folders.",
    ),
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

// Дополнительные строки GPUI-версии (папка значка строки).
const EXTRA_STRINGS: &[(&str, &str)] = &[("Папка программы", "Program folder")];

/// Перевод строки по таблице (ключ — русская строка).
pub(crate) fn tr_key(lang: LangCfg, key: &'static str) -> &'static str {
    match lang {
        LangCfg::Ru => key,
        LangCfg::En => STRINGS
            .iter()
            .chain(EXTRA_STRINGS.iter())
            .find(|(ru, _)| *ru == key)
            .map_or(key, |(_, en)| *en),
    }
}

/// Подпись слота под титулом picker.
pub(crate) fn picker_caption(lang: LangCfg, source_exe: Option<&str>) -> String {
    match source_exe {
        Some(source) if !source.is_empty() => {
            let file = source.rsplit('\\').next().unwrap_or(source);
            text(lang, "Выберите браузер — из приложения {}").replacen("{}", file, 1)
        }
        _ => text(lang, "Выберите браузер").to_string(),
    }
}

/// Строка «Запоминать» видна, когда есть браузеры и у ссылки хост из 2+ меток
/// (либо локальный файл).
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

/// Папка в превью правила: длинные пути режутся серединой.
pub(crate) fn elide_preview_folder(folder: &str) -> String {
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

pub(crate) fn cleaned_indicator_text(
    lang: LangCfg,
    removed: &[String],
    use_original: bool,
) -> String {
    if use_original {
        text(lang, "Показана исходная ссылка").to_string()
    } else {
        text(lang, "Очищены параметры: {}").replacen("{}", &removed.join(", "), 1)
    }
}

pub(crate) fn empty_state_texts(
    lang: LangCfg,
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

/// Разбить ссылку на хост и остаток пути; локальный файл — имя и папка.
pub(crate) fn split_host_path(url: &str) -> (String, String) {
    if let Some(file) = crate::file_link::parse_file_input(url, None) {
        return (file.file_name, file.folder);
    }
    let host = crate::rules::host_of(url);
    if host.is_empty() {
        return (url.to_string(), String::new());
    }
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    if rest.len() >= host.len() && rest[..host.len()].eq_ignore_ascii_case(&host) {
        let path = rest[host.len()..].to_string();
        let path = if path == "/" { String::new() } else { path };
        (host, path)
    } else {
        (host, String::new())
    }
}

/// Ошибка подтверждения правки адреса.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UrlEditError {
    Empty,
    Invalid,
}

impl UrlEditError {
    pub(crate) fn message(self, lang: LangCfg) -> String {
        match self {
            UrlEditError::Empty => text(lang, "Введите адрес").to_string(),
            UrlEditError::Invalid => text(lang, "Неверный адрес").to_string(),
        }
    }
}

/// Проверка правки адреса. Пустой ввод — очистить адрес: окно остаётся без
/// ссылки, и запуск браузера откроет его пустым (решение владельца 15.12.2026;
/// раньше это была ошибка «Введите адрес», и из правки нельзя было выйти
/// запуском). Непустой ввод обязан быть годным http/https-адресом.
pub(crate) fn validate_url_edit(raw: &str) -> Result<String, UrlEditError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if crate::rules::valid_http_url(trimmed) {
        Ok(trimmed.to_string())
    } else {
        Err(UrlEditError::Invalid)
    }
}

/// Вид счётчика подстрок: профили или контейнеры.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CountKind {
    Profiles,
    Containers,
}

/// Подпись счётчика второй строки: «3 профиля», «2 profiles».
pub(crate) fn count_label(lang: LangCfg, kind: CountKind, n: usize) -> String {
    let form = match lang {
        LangCfg::Ru => {
            let (one, few, many) = match kind {
                CountKind::Profiles => ("профиль", "профиля", "профилей"),
                CountKind::Containers => ("контейнер", "контейнера", "контейнеров"),
            };
            if (11..=14).contains(&(n % 100)) {
                many
            } else {
                match n % 10 {
                    1 => one,
                    2..=4 => few,
                    _ => many,
                }
            }
        }
        LangCfg::En => match kind {
            CountKind::Profiles => {
                if n == 1 {
                    "profile"
                } else {
                    "profiles"
                }
            }
            CountKind::Containers => {
                if n == 1 {
                    "container"
                } else {
                    "containers"
                }
            }
        },
    };
    format!("{n} {}", text(lang, form))
}

/// Явная цель правила или текущая цель запуска при выборе «По умолчанию».
/// В предпросмотр запоминания передаём только сохраняемые поля, без настроек.
pub(crate) fn destination_label(
    lang: LangCfg,
    browser: &str,
    disc: Option<&crate::profiles::Discovered>,
    profile: Option<&crate::rules::ProfileRef>,
    prefs: Option<&crate::config::BrowserProfiles>,
) -> String {
    use crate::profiles::{effective_default_profile, resolve_rule};
    let mut parts = vec![browser];
    if let Some(pr) = profile {
        if let Some(found) = disc.and_then(|d| d.profile_by_id(&pr.profile)) {
            parts.push(&found.name);
        } else if !disc.is_some_and(|d| d.single_profile.as_ref() == Some(&pr.profile)) {
            // У одиночного профиля Firefox есть путь, но нет имени в списке.
            parts.push(text(lang, "Профиль не найден"));
        }
        if let Some(cid) = &pr.container {
            parts.push(
                disc.and_then(|d| d.container_by_id(&pr.profile, cid))
                    .map_or_else(|| text(lang, "Контейнер не найден"), |c| c.name.as_str()),
            );
        }
    } else if let (Some(disc), Some(prefs)) = (disc, prefs) {
        let (_, launch) = resolve_rule(&crate::synthetic_rule("", None), disc, Some(prefs));
        if !launch.args.is_empty()
            && let Some(found) = effective_default_profile(disc, Some(prefs))
        {
            parts.push(&found.name);
        }
        if let Some(container) = launch.container_name.as_deref() {
            parts.push(container);
        }
        return parts.join(" · ");
    }
    parts.join(" · ")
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
pub(crate) fn move_filtered_selection(selected: usize, filtered: &[usize], down: bool) -> usize {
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
pub(crate) fn preselect_expansions(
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
    pub(crate) fn matches(&self, choice: &crate::profiles::Choice) -> bool {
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
    lang: LangCfg,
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
    if total <= 56 {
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

pub(crate) fn demo_picker_config() -> Settings {
    let mut config = crate::config::Settings {
        language: LangCfg::Ru,
        ..crate::config::Settings::default()
    };
    config
        .profiles_for_mut(&crate::browsers::normalize_exe(&demo_browsers()[0].exe))
        .default = Some("Default".into());
    config
}

pub(crate) fn normalize_path_for_demo(path: &str) -> String {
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

/// Высота зоны строки ничьи по текстам (копия формулы picker.rs).
pub(crate) fn error_block_height(name: &str, message: &str) -> f32 {
    let chars = name.chars().count() + 2 + message.chars().count();
    let lines = ((chars as f32 / 48.0).ceil() as usize).max(1);
    // 6 (зазор) + 24 (поля) + 18 (заголовок) + 4 + 10 + 30 (кнопки) +
    // строки моно-текста по 18.5 + 4 запаса.
    6.0 + 86.0 + lines as f32 * 18.5 + 4.0
}

pub(crate) fn save_error_block_height(message: &str) -> f32 {
    error_block_height("", message)
}

pub(crate) const DEMO_WRAPPED_LONG_URL: &str = "https://nam04.safelinks.protection.outlook.com/?url=https%3A%2F%2Fexample.com%2Fsome%2Flong%2Fpath%2Fwith%2Fmore%2Fsegments%3Fquery%3D1%26utm_source%3Ddemo%26id%3D42&data=demo";

pub(crate) fn visible_digit(position: usize) -> Option<usize> {
    (1..=9).contains(&(position + 1)).then_some(position + 1)
}

pub(crate) fn digit_choice_index(digit: usize, choices_len: usize) -> Option<usize> {
    if !(1..=9).contains(&digit) {
        return None;
    }
    let idx = digit - 1;
    (idx < choices_len).then_some(idx)
}
