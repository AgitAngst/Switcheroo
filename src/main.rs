//! Switcheroo — выбор браузера для Windows.
//!
//! По ссылке первым позиционным аргументом показывает окно выбора браузера
//! (или сразу открывает браузер по правилу из настроек). Локальный файл
//! `.html`/`.htm` или адрес `file://` первым аргументом — отдельный вход
//! только при включённой настройке «Локальные файлы» (по умолчанию
//! выключена, см. `file_link`): выбор браузера, правило по папке с
//! подпапками, показ пути; обработчиком файлов программа себя не
//! регистрирует никогда. Без ссылки и по
//! флагу `--settings` открывает окно настроек. Флаг `--clipboard` берёт
//! одну валидную http/https ссылку из буфера обмена и показывает окно
//! выбора без автозапуска по правилам (см. `clipboard`).
//! `--version`/`-V` печатают
//! версию. Регистрация обработчиком http/https — `--register` /
//! `--unregister` (только HKCU), список найденных браузеров без окна —
//! `--list-browsers`, диагностика без окна — `--doctor`, снимки окон для
//! проверки вида — `--screenshot`.

// В релизе не поднимаем окно консоли: программу зовёт Windows как обработчик
// ссылок, и окно консоли при этом лишнее. Отладочная сборка консоль держит —
// ей нужны `--version` и `--list-browsers` из терминала.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Под Linux собираются только ядро, окно и заглушки реестра; обнаружения
// браузеров и регистрации там нет — мёртвое там помечено точечно у констант
// регистрации в registry.rs, blanket-allow на весь крейт не держим.

mod accent;
mod browsers;
mod clipboard;
mod config;
mod cursor_placement;
#[cfg(windows)]
mod d3d;
mod doctor;
mod exe_icons;
mod exe_icons_egui;
mod favicon;
mod favicon_egui;
mod file_link;
mod hotkey_shortcut;
mod ipc;
mod journal;
mod kit_compat;
mod link_unwrap;
mod mru;
mod no_match;
mod picker;
mod profile_icons;
mod profile_icons_egui;
mod profiles;
mod registry;
mod rules;
mod running;
mod settings;
mod shift_key;
mod single_instance;
mod source_app;
mod switcheroo_ui;
mod updates;
mod url_clean;
mod url_rewrite;
// Тот же файл модуля, что в библиотеке и GPUI-бинарнике: элементы `winhttp`
// внутрикрейтовые (`pub(crate)`), поэтому переиспользование через библиотеку
// бинарнику недоступно — модуль подключается напрямую, как остальные общие.
// `allow(dead_code)`: часть элементов (`Head`/`get_stream`) в egui-пути не
// используется — там нет локального апдейтера; в библиотеке тот же файл живёт
// под blanket-allow крейта.
#[allow(dead_code)]
mod winhttp;

use std::env;
use std::process::ExitCode;

/// Первый позиционный аргумент после имени программы; аргументы-флаги
/// (начинающиеся с `-`) пропускаются.
fn pick_url(args: &[String]) -> Option<String> {
    args.iter().skip(1).find(|a| !a.starts_with('-')).cloned()
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().skip(1).any(|a| a == flag)
}

fn list_browsers() -> ExitCode {
    for browser in registry::discover() {
        let mut markers: Vec<&str> = Vec::new();
        if browser.is_default {
            markers.push("default");
        }
        if browser.exists {
            markers.push("available");
        } else {
            markers.push("missing");
        }
        println!(
            "{}\t{}\t{}\t{}",
            browser.name,
            browser.exe,
            browser.arg_template.join(" "),
            markers.join(",")
        );
    }
    ExitCode::SUCCESS
}

/// Окно настроек; адрес из тест-кнопки «Открыть» маршрутизируется тем же путём,
/// что и ссылка из аргументов.
/// GUI-режимы — один экземпляр на процесс: второй запуск поднимает существующее
/// окно и завершается с кодом 1, не открывая второго окна. CLI/снимки сюда не доходят.
fn acquire_or_exit_for(message: Option<&ipc::Incoming>) -> Result<(), ExitCode> {
    match single_instance::acquire_global() {
        Ok(()) => Ok(()),
        Err(single_instance::AlreadyRunning) => {
            // Сообщение с контекстом пересылается работающему экземпляру по
            // именованному каналу; успех отправки — завершение с кодом 0 без
            // второго окна.
            if let Some(m) = message
                && ipc::send_message(m)
            {
                return Err(ExitCode::SUCCESS);
            }
            single_instance::foreground_existing_window();
            eprintln!("switcheroo: already running");
            Err(ExitCode::from(1))
        }
    }
}

fn open_settings(forward: Option<ipc::Incoming>) -> ExitCode {
    if let Err(code) = acquire_or_exit_for(forward.as_ref()) {
        return code;
    }
    match settings::run_settings(config::Settings::load()) {
        // Тест-кнопка «Открыть» в том же процессе — источник `settings`
        // для журнала; адрес, принятый окном настроек по IPC, сюда приходит
        // уже без провода источника и получает ту же метку (см. `journal`).
        Ok(Some(message)) => run_url(message, journal::Source::Settings),
        Ok(None) => ExitCode::SUCCESS,
        Err(code) => code,
    }
}

/// Сообщение после настроек, открытых из пустого picker: адрес из тест-кнопки
/// настроек (или присланный по IPC в окно настроек) побеждает целиком, иначе —
/// сохранённое сообщение пустого picker для повторного выбора. Контекст
/// (источник, `force_picker`) не теряется ни на одной замене адреса.
fn settings_retry_message(
    settings_outcome: Option<ipc::Incoming>,
    preserved: ipc::Incoming,
) -> ipc::Incoming {
    settings_outcome.unwrap_or(preserved)
}

/// Шаг одного маршрута ссылки: готово (код выхода) или пустой picker
/// попросил настройки с сохранённым сообщением для повторного выбора.
#[derive(Debug, Clone, PartialEq)]
enum RouteStep {
    Done(ExitCode),
    OpenSettings(ipc::Incoming),
}

/// Исход picker в шаг маршрута: без исхода — обычный выход (Esc ничего не
/// запускает); с исходом — настройки и повторная маршрутизация.
fn picker_step(code: ExitCode, retry: Option<ipc::Incoming>) -> RouteStep {
    match retry {
        Some(preserved) => RouteStep::OpenSettings(preserved),
        None => RouteStep::Done(code),
    }
}

/// Цикл маршрутизации: маршрут → (пустой picker → настройки → маршрут)…
/// Итерация, а не рекурсия: глубина стека постоянна при любом числе
/// неизменённых пустых показов подряд (каждый переход — клик пользователя).
/// Сообщение из настроек побеждает сохранённое (`settings_retry_message`,
/// last-wins); ошибка окна настроек — код выхода без повтора; `Done` — выход
/// как раньше.
fn drive_routes<FRoute, FSettings>(
    initial: ipc::Incoming,
    mut route: FRoute,
    mut open_settings: FSettings,
) -> ExitCode
where
    FRoute: FnMut(ipc::Incoming) -> RouteStep,
    FSettings: FnMut() -> Result<Option<ipc::Incoming>, ExitCode>,
{
    let mut message = initial;
    loop {
        match route(message) {
            RouteStep::Done(code) => return code,
            RouteStep::OpenSettings(preserved) => match open_settings() {
                Ok(outcome) => message = settings_retry_message(outcome, preserved),
                Err(code) => return code,
            },
        }
    }
}

/// Временный носитель профиля для переиспользования чистой логики правил
/// (`resolve_rule`/`rule_target_choice`) запасной целью настройки «если нет
/// совпадений»: шаблон и действие у цели нет.
fn synthetic_rule(target: &str, profile: Option<rules::ProfileRef>) -> rules::Rule {
    rules::Rule {
        pattern: String::new(),
        target: target.to_string(),
        enabled: true,
        profile,
        action: rules::RuleAction::Open,
        source_exe: None,
        app_window: false,
        rewrite: None,
        protocol: None,
    }
}

/// Обнаружение профилей браузера для маршрута: свои записи профилей не
/// имеют (P5), у найденных — обнаружение по exe, как у правил.
fn route_discovered(
    config: &config::Settings,
    browser: &browsers::Browser,
) -> profiles::Discovered {
    let norm = browsers::normalize_exe(&browser.exe);
    if config
        .custom
        .iter()
        .any(|c| config::custom_norm(&c.command) == norm)
    {
        profiles::Discovered::default()
    } else {
        profiles::discover(browser)
    }
}

/// Прямой запуск решения `no_match::decide`: браузер полного списка
/// (скрытый правилу/запасной цели не помеха — как раньше у правил),
/// профиль разрешён тем же `resolve_rule`; ошибка — вызывающему в окно
/// выбора парой «текст, намерение окна приложения уцелело». Намерение
/// уцелевает только когда поддерживаемый гейт окна приложения прошёл,
/// а спавн отказал (повтор в picker покажет ту же ошибку); заблокированный
/// гейт намерения не несёт — выбор там запускается обычно. Окно приложения
/// ставит ядром только совпавшее правило (`cause == Rule`), запасной
/// запуск сюда приходит с `app_window == false` и идёт обычным путём.
fn try_direct_launch(
    config: &config::Settings,
    full: &[browsers::Browser],
    target_norm: &str,
    profile: &Option<rules::ProfileRef>,
    app_window: bool,
    launch_url: &str,
) -> Result<(), (String, bool)> {
    let browser = full
        .iter()
        .find(|b| browsers::normalize_exe(&b.exe) == target_norm)
        .ok_or_else(|| ("browser not found".to_string(), false))?;
    if !browser.exists {
        return Err(("browser unavailable".to_string(), false));
    }
    let disc = route_discovered(config, browser);
    let prefs = config.profiles_for(target_norm).cloned();
    let synthetic = synthetic_rule(target_norm, profile.clone());
    let (status, resolved) = profiles::resolve_rule(&synthetic, &disc, prefs.as_ref());
    if status != profiles::RuleResolve::Launch {
        return Err(("profile not found".to_string(), false));
    }
    if app_window {
        let is_custom = config
            .custom
            .iter()
            .any(|c| config::custom_norm(&c.command) == target_norm);
        return match profiles::app_gate_resolved(&resolved, &disc, &browser.exe, is_custom, true) {
            profiles::AppGate::Allowed => browsers::launch_app_choice(
                browser,
                launch_url,
                &resolved.args,
                &browsers::current_env(),
            )
            .map(|_child| ())
            .map_err(|err| (err.to_string(), true)),
            profiles::AppGate::BlockedByContainer => Err((
                "app window in a container is unavailable for this rule".to_string(),
                false,
            )),
            profiles::AppGate::BlockedUnknownBrowser => Err((
                "app window is not supported for this browser".to_string(),
                false,
            )),
        };
    }
    let transformed = resolved
        .container_name
        .as_ref()
        .map(|name| profiles::container_url(launch_url, name));
    browsers::launch_choice(
        browser,
        launch_url,
        &resolved.args,
        transformed.as_deref(),
        &browsers::current_env(),
    )
    .map(|_child| ())
    .map_err(|err| (err.to_string(), false))
}

/// Намерение окна приложения для picker из предвыбора решения: только
/// цель совпавшего правила, видимая в picker, поддерживаемого браузера
/// и без контейнера в профиле цели (#9). Запасной предвыбор сюда не
/// попадает — вызывающий передаёт его только с `app_window` решения.
fn app_preselect_for(
    config: &config::Settings,
    picked: &[browsers::Browser],
    preselect: &no_match::PreselectTarget,
) -> Option<picker::AppPreselect> {
    if preselect
        .profile
        .as_ref()
        .is_some_and(|pr| pr.container.is_some())
    {
        return None;
    }
    let idx = picked
        .iter()
        .position(|b| browsers::normalize_exe(&b.exe) == preselect.target)?;
    let browser = &picked[idx];
    let is_custom = config
        .custom
        .iter()
        .any(|c| config::custom_norm(&c.command) == preselect.target);
    profiles::app_window_supported(&browser.exe, is_custom).then_some(picker::AppPreselect {
        browser: idx,
        profile: preselect.profile.clone(),
    })
}

/// Точный выбор предвыбора для открытого окна: профиль/контейнер цели,
/// только если он виден в picker целиком (иначе строка браузера —
/// `selected` вызывающего), как у правила «Показать выбор».
fn preselect_target_choice(
    config: &config::Settings,
    picked: &[browsers::Browser],
    preselect: &no_match::PreselectTarget,
) -> Option<profiles::Choice> {
    let idx = picked
        .iter()
        .position(|b| browsers::normalize_exe(&b.exe) == preselect.target)?;
    preselect.profile.as_ref()?;
    let browser = &picked[idx];
    let disc = route_discovered(config, browser);
    let prefs = config.profiles_for(&preselect.target).cloned();
    let synthetic = synthetic_rule(&preselect.target, preselect.profile.clone());
    profiles::rule_target_choice(idx, &synthetic, &disc, prefs.as_ref())
}

/// Шаг маршрута в окно выбора с необязательным предвыбором цели решения:
/// `selected` — строка браузера цели в видимом списке (нет её — 0), точный
/// профиль/контейнер — `preselect_target_choice`.
#[allow(clippy::too_many_arguments)]
fn open_picker_step(
    prepared: picker::PreparedUrl,
    picked: Vec<browsers::Browser>,
    all_browsers: Vec<browsers::Browser>,
    config: config::Settings,
    preselect: Option<no_match::PreselectTarget>,
    app_preselect_target: Option<no_match::PreselectTarget>,
    empty_reason: Option<config::PickerEmptyReason>,
    origin: journal::Source,
) -> RouteStep {
    let selected = preselect
        .as_ref()
        .and_then(|pre| {
            picked
                .iter()
                .position(|b| browsers::normalize_exe(&b.exe) == pre.target)
        })
        .unwrap_or(0);
    let choice = preselect
        .as_ref()
        .and_then(|pre| preselect_target_choice(&config, &picked, pre));
    let app_preselect = app_preselect_target
        .as_ref()
        .and_then(|pre| app_preselect_for(&config, &picked, pre));
    let (code, retry) = picker::run_picker_with_preselect(
        prepared,
        picked,
        all_browsers,
        config,
        selected,
        choice,
        app_preselect,
        empty_reason,
        origin,
    );
    picker_step(code, retry)
}

/// Вид отказа локального файла для сообщения пользователю: распознавание
/// выключено, вход — существующая папка (не файл `.html`) либо файл
/// отсутствует/не поддерживается (несуществующий, сетевой путь, битый адрес).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileRejectKind {
    Disabled,
    Folder,
    Missing,
}

/// Понятный текст отказа локального файла на языке настроек (RU/EN): релизная
/// сборка консоли не имеет, поэтому строка журнала пользователю не видна —
/// этот же текст уходит в диалог (см. `notify_file_rejected`).
fn file_reject_text(kind: FileRejectKind, lang: config::LangCfg, path: &str) -> String {
    let shown = elide_path_for_message(path);
    match (kind, lang) {
        (
            FileRejectKind::Disabled,
            config::LangCfg::Ru,
        ) => "Локальные файлы отключены.\n\nВключите «Открывать HTML-файлы» в разделе «Ссылки», чтобы открывать локальные файлы .html/.htm и адреса file:// в окне выбора."
            .to_string(),
        (FileRejectKind::Disabled, config::LangCfg::En) => {
            "Local files are disabled.\n\nTurn on “Open HTML files” under Links to open local .html/.htm files and file:// addresses in the picker."
                .to_string()
        }
        (FileRejectKind::Folder, config::LangCfg::Ru) => format!(
            "Это папка, а не файл .html.\n\nНужен существующий локальный файл с расширением .html или .htm:\n{shown}"
        ),
        (FileRejectKind::Folder, config::LangCfg::En) => format!(
            "This is a folder, not an .html file.\n\nAn existing local file with the .html or .htm extension is required:\n{shown}"
        ),
        (FileRejectKind::Missing, config::LangCfg::Ru) => format!(
            "Файл не найден или не поддерживается.\n\nНужен существующий локальный файл .html или .htm (сетевые UNC-пути не принимаются):\n{shown}"
        ),
        (FileRejectKind::Missing, config::LangCfg::En) => format!(
            "The file was not found or is not supported.\n\nAn existing local .html or .htm file is required (network UNC paths are rejected):\n{shown}"
        ),
    }
}

/// Длинный путь в тексте отказа режется серединой (края и так видны в
/// журнале целиком): диалог не распухает от одного аргумента входа.
fn elide_path_for_message(path: &str) -> String {
    let chars: Vec<char> = path.chars().collect();
    if chars.len() <= 160 {
        path.to_string()
    } else {
        format!(
            "{}…{}",
            chars[..78].iter().collect::<String>(),
            chars[chars.len() - 78..].iter().collect::<String>()
        )
    }
}

/// Отказ локального файла: строка в журнал (по-английски, как вся консоль)
/// и диалог с тем же смыслом на языке настроек — в релизной сборке без
/// консоли молчанием это не является. Живые окна выбора сюда не доходят:
/// принятое по IPC сообщение отклоняется только журналом (см. picker).
fn notify_file_rejected(kind: FileRejectKind, lang: config::LangCfg, path: &str) {
    match kind {
        FileRejectKind::Disabled => {
            eprintln!("switcheroo: local-file links are disabled in settings")
        }
        FileRejectKind::Folder => {
            eprintln!("switcheroo: a folder is not a local .html file: {path}")
        }
        FileRejectKind::Missing => {
            eprintln!("switcheroo: local file is missing or not allowed: {path}")
        }
    }
    show_message_box(&file_reject_text(kind, lang, path));
}

/// Нативный диалог отклонения (Windows): текст уже локализован вызывающим.
/// Вне Windows/dialog недоступен — та же строка уходит в журнал.
fn show_message_box(text: &str) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MessageBoxW,
        };
        let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
        let body = wide(text);
        let title = wide("Switcheroo");
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                body.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONWARNING | MB_SETFOREGROUND,
            );
        }
    }
    #[cfg(not(windows))]
    {
        eprintln!("switcheroo: {text}");
    }
}

/// Ссылка целиком: singleton захватывается один раз на входе (второй
/// GUI-запуск уходит в IPC уже существующему экземпляру, как раньше), дальше
/// — цикл `drive_routes`: один проход маршрута (`route_once`), а из пустого
/// picker без доступных браузеров — настройки в ЭТОМ ЖЕ процессе (guard уже
/// наш, IPC переход не блокирует и ссылку ошибочно никуда не запускает:
/// выборов в пустом picker нет) и повторный проход со свежим списком
/// браузеров. Цикл итеративный — стек от числа переходов не растёт.
fn run_url(mut message: ipc::Incoming, origin: journal::Source) -> ExitCode {
    // Локальный файл у отправителя: при выключенном распознавании файлов
    // второй экземпляр занят не беспокоим — журнал и выход 1 без пересылки
    // (получатель гейт повторяет по своим настройкам, см. picker). Относительный
    // голый путь здесь разрешается от текущего каталога отправителя.
    let gate_config = config::Settings::load();
    let cwd = std::env::current_dir().ok();
    match crate::file_link::gate(&message.url, gate_config.local_files, cwd.as_deref()) {
        crate::file_link::FileGate::Disabled => {
            notify_file_rejected(FileRejectKind::Disabled, gate_config.language, &message.url);
            return ExitCode::from(1);
        }
        crate::file_link::FileGate::Rejected => {
            let kind = if crate::file_link::existing_directory_input(&message.url, cwd.as_deref()) {
                FileRejectKind::Folder
            } else {
                FileRejectKind::Missing
            };
            notify_file_rejected(kind, gate_config.language, &message.url);
            return ExitCode::from(1);
        }
        crate::file_link::FileGate::NotFile => {}
        crate::file_link::FileGate::Ready(_) => {
            // Кадр несёт только абсолютные формы: относительный путь
            // отправителя здесь становится его `file://`-адресом до пересылки.
            if let Some(absolute) =
                crate::file_link::absolute_launch_url(&message.url, cwd.as_deref())
            {
                message.url = absolute;
            }
        }
    }
    if let Err(code) = acquire_or_exit_for(Some(&message)) {
        return code;
    }
    drive_routes(
        message,
        |message| route_once(message, origin),
        || settings::run_settings(config::Settings::load()),
    )
}

/// Режим `--clipboard`: прочитать буфер один раз, взять ровно одну
/// валидную http/https ссылку и пройти общим маршрутом с
/// `force_picker` (без источника): правила ничего не запускают и не
/// запрещают сами — совпавшее общее правило лишь предвыбирает цель в
/// окне выбора. Уже открытому экземпляру адрес уходит по IPC тем же
/// путём, что ссылка аргументом (`run_url`), и окно там адрес заменяет.
/// Негодный буфер — код 1 и строка в журнал, окно не открывается;
/// позиционный адрес рядом с флагом игнорируется (флаг главнее).
fn run_clipboard() -> ExitCode {
    let text = match clipboard::read_clipboard_text() {
        Ok(text) => text,
        Err(err) => {
            eprintln!("switcheroo: clipboard: {err}");
            return ExitCode::from(1);
        }
    };
    match clipboard::parse_clipboard_url(&text) {
        Ok(url) => run_url(clipboard::message_for(url), journal::Source::Clipboard),
        Err(err) => {
            eprintln!("switcheroo: clipboard: {err}");
            ExitCode::from(1)
        }
    }
}

/// Запись журнала решений маршрута, если владелец включил журнал: адреса
/// санитизируются в `journal` (`scheme://host` до/после подготовки),
/// вызывающий сюда приватные/оконные запуски не передаёт вовсе.
#[allow(clippy::too_many_arguments)]
fn journal_route_record(
    config: &config::Settings,
    origin: journal::Source,
    raw_url: &str,
    prepared: &picker::PreparedUrl,
    decision: &str,
    rule_pattern: Option<&str>,
    target_exe: Option<&str>,
    result: &str,
) {
    if !config.journal_enabled {
        return;
    }
    journal::record(&journal::JournalEntry::now(
        origin,
        raw_url,
        &prepared.cleaned.url,
        decision,
        rule_pattern,
        target_exe,
        result,
    ));
}

/// Один проход маршрута ссылки. Решение — единое ядро `no_match::decide`
/// (то же для IPC в открытое окно и проверки ссылки): совпавшее правило
/// старше всего («Не открывать» гасит запуск, «Открыть сразу» запускает
/// при доступной цели и разрешённом профиле, «Показать выбор» — окно с
/// предвыбором), Shift старше правила и запасной настройки (окно с
/// предвыбором цели), без совпавшего правила — настройка «если нет
/// совпадений». Правило с окном приложения запускает только
/// поддерживаемую комбинацию и только через `--app=URL` (гейт в
/// `profiles::app_gate_resolved`); намерение окна приложения несёт только
/// совпавшее правило и только его точный предвыбор — запасной запуск и
/// обычный выбор его не наследуют. Ошибка прямого запуска — окно выбора
/// с предвыбором неудавшейся цели. Пустой picker может вернуть шаг
/// `OpenSettings` — цикл в `run_url` откроет настройки и повторит проход.
fn route_once(message: ipc::Incoming, origin: journal::Source) -> RouteStep {
    let url = message.url.clone();
    // Сырой вход до подготовки — для журнала (`url_before`); дальше `url`
    // перекрывается очищенным настоящим адресом.
    let raw_url = url.clone();
    let config = config::Settings::load();
    // Локальные файлы — отдельный вход со своим гейтом (`file_link`):
    // форма файла при выключенной настройке либо несуществующий/негодный
    // путь (сетевой путь, битый адрес) маршрутом не становится — журнал и
    // выход 1, окно не открывается; обычный показ ниже такой вход не
    // «подхватывает» случайно. Готовый файл идёт веткой папок правил ниже:
    // доменные правила, запасная настройка «если нет совпадений», очистка
    // и распаковка к нему не применяются.
    let cwd = std::env::current_dir().ok();
    match crate::file_link::gate(&url, config.local_files, cwd.as_deref()) {
        crate::file_link::FileGate::Disabled => {
            notify_file_rejected(FileRejectKind::Disabled, config.language, &url);
            return RouteStep::Done(ExitCode::from(1));
        }
        crate::file_link::FileGate::Rejected => {
            let kind = if crate::file_link::existing_directory_input(&url, cwd.as_deref()) {
                FileRejectKind::Folder
            } else {
                FileRejectKind::Missing
            };
            notify_file_rejected(kind, config.language, &url);
            return RouteStep::Done(ExitCode::from(1));
        }
        crate::file_link::FileGate::NotFile | crate::file_link::FileGate::Ready(_) => {}
    }
    // Единая подготовка URL до маршрутизации: известная обёртка сначала
    // распутывается локально, затем трекинг-параметры чистятся уже из
    // настоящего (внутреннего) адреса; резолвер решает по очищенному
    // внутреннему адресу с источником входа, а запускается по умолчанию
    // исходная обёртка побайтно (см. `PreparedUrl` в picker).
    let mut prepared = picker::PreparedUrl::prepare(
        &url,
        &config,
        message.source_exe.clone(),
        message.force_picker,
    );
    let url = prepared.cleaned.url.clone();
    let found = registry::discover();
    // Причина возможного пустого picker — до отсева скрытых/удалённых.
    let empty_reason = config::picker_empty_reason(&found, &config);
    let full = config::effective_browsers(found.clone(), &config, true);
    let picked = config::effective_browsers(found, &config, false);
    if let Some(file) = prepared.file.clone() {
        // Ветка локального файла: совпавшее правило папки (самое глубокое,
        // подпапки наследуют) без удержанного Shift запускает цель напрямую
        // тем же `try_direct_launch`, что доменные правила; недоступная цель
        // или ошибка запуска — окно выбора с предвыбором неудавшейся цели,
        // Shift — окно с предвыбором цели правила. Без правила — окно выбора
        // без предвыбора: запасная настройка к файлам не применяется, а
        // запомненная папка пишется из окна выбора (см. picker).
        let rule = crate::file_link::file_rule_match(&config.file_rules, &file.path).cloned();
        // Журнал файла (#15×#14): адреса в запись не уходят вовсе (путь —
        // локальная информация; санитизация `file://` дала бы пусто, а голый
        // относительный путь мог бы протечь фрагментом), шаблон папки —
        // тоже нет; остаются источник, решение, имя exe цели и итог.
        let journal_file = |decision: &str, target: Option<&str>, result: &str| {
            journal_route_record(
                &config, origin, "", &prepared, decision, None, target, result,
            );
        };
        if !prepared.force_picker
            && let Some(rule) = &rule
        {
            let launch_url = prepared.launch_url().to_string();
            match try_direct_launch(
                &config,
                &full,
                &rule.target,
                &rule.profile,
                false,
                &launch_url,
            ) {
                Ok(()) => {
                    journal_file(
                        journal::DECISION_RULE,
                        Some(&rule.target),
                        journal::RESULT_LAUNCHED,
                    );
                    return RouteStep::Done(ExitCode::SUCCESS);
                }
                Err((err, _)) => {
                    eprintln!("switcheroo: folder rule launch failed: {err}");
                    journal_file(
                        journal::DECISION_RULE,
                        Some(&rule.target),
                        journal::RESULT_FAILED,
                    );
                }
            }
        }
        let preselect = rule.clone().map(|r| no_match::PreselectTarget {
            target: r.target.clone(),
            profile: r.profile.clone(),
        });
        journal_file(
            if rule.is_some() {
                journal::DECISION_RULE
            } else {
                journal::DECISION_PICKER
            },
            rule.as_ref().map(|r| r.target.as_str()),
            journal::RESULT_PICKER,
        );
        return open_picker_step(
            prepared,
            picked,
            full,
            config,
            preselect,
            None,
            empty_reason,
            origin,
        );
    }
    let lower = url.to_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        // Единый резолвер полного адреса и источника (CLI-вход; IPC-путь в
        // picker идёт тем же вызовом по принятому сообщению). Ничья разных
        // целей при спрашивающей настройке решается ядром в окно выбора
        // (`RuleTie`, без прямого запуска, подавления и запасной настройки:
        // совпавшее правило старше «если нет совпадений»), picker внутри
        // сам отфильтрует соперничающие варианты.
        let resolution =
            rules::resolution_for_url_source(&url, &config.rules, prepared.source_exe.as_deref());
        // Этап после выбора правила: правило уже выбрано по очищенному
        // адресу выше; замена/протокол применяются ровно один раз к нему
        // же и результат заново не маршрутизируется (новый хост другое
        // правило не выбирает). Спрашивающая ничья этап пропускает —
        // сначала выбор варианта в окне; «Не открывать» этап не несёт.
        let staged = if url_rewrite::stage_applies(config.ask_on_rule_tie, resolution.is_tie()) {
            resolution
                .winner_rule()
                .map(|rule| (rule, rules::stage_for_rule(&url, rule)))
        } else {
            None
        };
        // Прямой протокол — раньше ядра выбора: у приложения по протоколу
        // нет строки браузера, и ядро по пустому `target` увело бы в окно
        // «браузер недоступен». Только «Открыть сразу» без Shift; отказ
        // открытия или негодный этап — окно выбора с подготовленным
        // адресом, исходный адрес молча не запускается. В журнал — только
        // причина, сам адрес наружу не уходит.
        if let Some((rule, outcome)) = &staged
            && rule.action == rules::RuleAction::Open
            && !prepared.force_picker
        {
            match outcome {
                url_rewrite::StageOutcome::Protocol { .. } => {
                    let proto_url = outcome.direct_url().unwrap_or_default().to_string();
                    let prefix = rule.protocol.as_deref().unwrap_or_default();
                    // Журнал этапа (#13×#14): решение правила и исход открытия
                    // адреса приложения; адрес после — санитизируется ядром
                    // журнала (`scheme://host`, путь/запрос наружу не уходят).
                    let journal_protocol = |result: &str| {
                        if config.journal_enabled {
                            journal::record(&journal::JournalEntry::now(
                                origin,
                                &url,
                                &proto_url,
                                journal::DECISION_RULE,
                                Some(&rule.pattern),
                                None,
                                result,
                            ));
                        }
                    };
                    return match url_rewrite::open_protocol_url(&proto_url, prefix) {
                        Ok(()) => {
                            journal_protocol(journal::RESULT_LAUNCHED);
                            RouteStep::Done(ExitCode::SUCCESS)
                        }
                        Err(err) => {
                            eprintln!("switcheroo: protocol launch failed: {err}");
                            journal_protocol(journal::RESULT_FAILED);
                            journal_route_record(
                                &config,
                                origin,
                                &url,
                                &prepared,
                                journal::DECISION_RULE,
                                Some(&rule.pattern),
                                Some(&rule.target),
                                journal::RESULT_PICKER,
                            );
                            open_picker_step(
                                prepared,
                                picked,
                                full,
                                config,
                                None,
                                None,
                                empty_reason,
                                origin,
                            )
                        }
                    };
                }
                url_rewrite::StageOutcome::Invalid { reason } => {
                    eprintln!("switcheroo: rule stage failed: {reason:?}");
                    journal_route_record(
                        &config,
                        origin,
                        &url,
                        &prepared,
                        journal::DECISION_RULE,
                        Some(&rule.pattern),
                        Some(&rule.target),
                        journal::RESULT_FAILED,
                    );
                    journal_route_record(
                        &config,
                        origin,
                        &url,
                        &prepared,
                        journal::DECISION_RULE,
                        Some(&rule.pattern),
                        Some(&rule.target),
                        journal::RESULT_PICKER,
                    );
                    let preselect = no_match::PreselectTarget {
                        target: rule.target.clone(),
                        profile: rule.profile.clone(),
                    };
                    return open_picker_step(
                        prepared,
                        picked,
                        full,
                        config,
                        Some(preselect),
                        None,
                        empty_reason,
                        origin,
                    );
                }
                url_rewrite::StageOutcome::Http { .. } | url_rewrite::StageOutcome::NoStage => {}
            }
        }
        // Кандидаты ядра: полный список для прямого запуска (как раньше у
        // правил), видимость — по picker-списку, запущенность — один
        // свежий снимок процессов на этот вход.
        let running_names = running::snapshot_running_names();
        let picked_norms: std::collections::HashSet<String> = picked
            .iter()
            .map(|b| browsers::normalize_exe(&b.exe))
            .collect();
        let candidates = no_match::candidates_from(&full, &picked_norms, &running_names);
        let decision = {
            let full_ref = &full;
            let config_ref = &config;
            no_match::decide_resolution(
                &resolution,
                config.ask_on_rule_tie,
                prepared.force_picker,
                config.no_match,
                config.no_match_fallback.as_ref(),
                &candidates,
                |target: &str, profile: Option<&rules::ProfileRef>| {
                    let Some(browser) = full_ref
                        .iter()
                        .find(|b| browsers::normalize_exe(&b.exe) == target)
                    else {
                        return false;
                    };
                    let disc = route_discovered(config_ref, browser);
                    let prefs = config_ref.profiles_for(target).cloned();
                    let synthetic = synthetic_rule(target, profile.cloned());
                    profiles::resolve_rule(&synthetic, &disc, prefs.as_ref()).0
                        == profiles::RuleResolve::Launch
                },
            )
        };
        match decision {
            no_match::RouteDecision::Suppress => {
                let winner = resolution.winner_rule();
                journal_route_record(
                    &config,
                    origin,
                    &raw_url,
                    &prepared,
                    journal::DECISION_RULE,
                    winner.map(|rule| rule.pattern.as_str()),
                    winner.map(|rule| rule.target.as_str()),
                    journal::RESULT_SUPPRESSED,
                );
                return RouteStep::Done(ExitCode::SUCCESS);
            }
            no_match::RouteDecision::Direct {
                target,
                profile,
                cause,
                app_window,
            } => {
                // Этап правила старше политики обёртки: при годной замене
                // запускается заменённый адрес, а не исходная обёртка
                // (обёртка замену бы отменила). Протокол сюда не доходит:
                // перехвачен выше прямым открытием.
                let launch_url = match (&staged, cause) {
                    (
                        Some((
                            _,
                            url_rewrite::StageOutcome::Http {
                                url: staged_url, ..
                            },
                        )),
                        no_match::DirectCause::Rule,
                    ) => staged_url.clone(),
                    _ => prepared.launch_url().to_string(),
                };
                match try_direct_launch(&config, &full, &target, &profile, app_window, &launch_url)
                {
                    Ok(()) => {
                        // Оконный запуск в журнал не пишем (приватность, #14).
                        if !app_window {
                            journal_route_record(
                                &config,
                                origin,
                                &raw_url,
                                &prepared,
                                journal::direct_decision_label(cause),
                                (cause == no_match::DirectCause::Rule)
                                    .then(|| resolution.winner_rule())
                                    .flatten()
                                    .map(|rule| rule.pattern.as_str()),
                                Some(target.as_str()),
                                journal::RESULT_LAUNCHED,
                            );
                        }
                        return RouteStep::Done(ExitCode::SUCCESS);
                    }
                    Err((err, app_intent_survives)) => {
                        // Не угадывать повторно: неудача прямого запуска —
                        // окно выбора с предвыбором этой цели. Намерение окна
                        // приложения уцелевает только после отказа спауна
                        // поддерживаемого запуска (гейт выше); у запасных
                        // причин `app_window` ядра всегда `false`.
                        let what = match cause {
                            no_match::DirectCause::Rule => "rule",
                            no_match::DirectCause::OnlyRunningBrowser => "only-running fallback",
                            no_match::DirectCause::FallbackBrowser => "fallback browser",
                        };
                        eprintln!("switcheroo: {what} launch failed: {err}");
                        if !app_window {
                            journal_route_record(
                                &config,
                                origin,
                                &raw_url,
                                &prepared,
                                journal::direct_decision_label(cause),
                                (cause == no_match::DirectCause::Rule)
                                    .then(|| resolution.winner_rule())
                                    .flatten()
                                    .map(|rule| rule.pattern.as_str()),
                                Some(target.as_str()),
                                journal::RESULT_FAILED,
                            );
                        }
                        let failed = no_match::PreselectTarget {
                            target: target.clone(),
                            profile: profile.clone(),
                        };
                        // Повтор из окна выбора идёт тем же заменённым
                        // адресом, что и неудавшийся прямой запуск.
                        if cause == no_match::DirectCause::Rule
                            && let Some((_, outcome)) = &staged
                        {
                            prepared.staged_launch = outcome.picker_http_url();
                        }
                        return open_picker_step(
                            prepared,
                            picked,
                            full,
                            config,
                            Some(failed.clone()),
                            app_intent_survives.then_some(failed),
                            empty_reason,
                            origin,
                        );
                    }
                }
            }
            no_match::RouteDecision::Picker {
                preselect,
                app_window,
                reason,
            } => {
                // Решение «показать окно» — запись без запуска: фактический
                // выбор пользователя позже напишет picker (`user`), а сам
                // оконный/приватный запуск туда не попадает.
                let label = journal::picker_decision_label(
                    reason,
                    resolution.winner_rule().is_some(),
                    config.no_match,
                );
                let rule_pattern = if label == journal::DECISION_RULE_TIE {
                    resolution
                        .tied_rules()
                        .first()
                        .map(|hit| hit.rule.pattern.as_str())
                } else if label == journal::DECISION_RULE {
                    resolution.winner_rule().map(|rule| rule.pattern.as_str())
                } else {
                    None
                };
                journal_route_record(
                    &config,
                    origin,
                    &raw_url,
                    &prepared,
                    label,
                    rule_pattern,
                    preselect.as_ref().map(|pre| pre.target.as_str()),
                    journal::RESULT_PICKER,
                );
                let app_target = if app_window { preselect.clone() } else { None };
                // Http-этап совпавшего правила окно выбора запускает
                // заменённым адресом при любом подтверждённом выборе;
                // протокольный этап в показ не уходит (браузер такой
                // адрес не откроет) — показ идёт подготовленным путём.
                if let Some((_, outcome)) = &staged {
                    prepared.staged_launch = outcome.picker_http_url();
                }
                return open_picker_step(
                    prepared,
                    picked,
                    full,
                    config,
                    preselect,
                    app_target,
                    empty_reason,
                    origin,
                );
            }
        }
    }
    // Не-http(s) вход: окно выбора открывается как раньше, решение одно —
    // обычный picker без правила и цели.
    journal_route_record(
        &config,
        origin,
        &raw_url,
        &prepared,
        journal::DECISION_PICKER,
        None,
        None,
        journal::RESULT_PICKER,
    );
    let (code, retry) = picker::run_picker(prepared, picked, full, config, 0, empty_reason, origin);
    picker_step(code, retry)
}

fn main() -> ExitCode {
    // Снимок Shift — первой операцией процесса: это момент открытия ссылки
    // (щелчок в исходном приложении уже случился), дальше гонка только растёт.
    // CLI-ветки ниже флаг не используют; второй экземпляр уносит его в IPC
    // вместе с источником входа (одно сообщение, флаги получателя не нужны).
    let force_picker = shift_key::shift_held();
    let args: Vec<String> = env::args().collect();

    if args.iter().skip(1).any(|a| a == "--version" || a == "-V") {
        println!("switcheroo {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }

    // Диагностика раньше регистрации и снимков: `--doctor` — консольная
    // проверка без окна; у снимков свой `--screenshot <путь>`.
    if has_flag(&args, "--doctor") {
        return doctor::run();
    }

    // Регистрация и диагностика раньше снимков: `--register --screenshot` не
    // молчит снимком вместо регистрации; у снимков свой `--screenshot <путь>`.
    if has_flag(&args, "--register") {
        return match env::current_exe() {
            Ok(exe) => match registry::register(&exe) {
                Ok(()) => {
                    println!(
                        "Registered Switcheroo as the http/https handler for this user (HKCU)."
                    );
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("switcheroo: registration failed: {err}");
                    ExitCode::from(1)
                }
            },
            Err(err) => {
                eprintln!("switcheroo: registration failed: {err}");
                ExitCode::from(1)
            }
        };
    }

    if has_flag(&args, "--unregister") {
        return match registry::unregister() {
            Ok(()) => {
                println!("Removed the Switcheroo http/https handler registration (HKCU).");
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("switcheroo: unregister failed: {err}");
                ExitCode::from(1)
            }
        };
    }

    if has_flag(&args, "--list-browsers") {
        return list_browsers();
    }

    if let Some(shots) = picker::Shots::from_args(&args) {
        return picker::run_screenshots(shots);
    }

    // Буферный режим — до настроек и позиционного адреса: ярлык горячей
    // клавиши зовёт именно `--clipboard`, а снимок Shift при входе здесь
    // не нужен (окно выбора принудительно в самом сообщении).
    if has_flag(&args, "--clipboard") {
        return run_clipboard();
    }

    if has_flag(&args, "--settings") {
        // Источник определяется при входе, до фокуса окна настроек: переднее
        // окно сейчас принадлежит вызывающему приложению, не нам.
        let forward = pick_url(&args).map(|u| {
            let mut message = ipc::Incoming::with_source(u, source_app::detect_source_exe());
            message.force_picker = force_picker;
            message
        });
        return open_settings(forward);
    }

    match pick_url(&args) {
        Some(url) => {
            // Оценка источника — до захвата singleton и любого окна: переднее
            // окно в этот момент ещё не наше. Неизвестный источник (`None`)
            // не совпадает с правилами с условием по источнику.
            let mut message = ipc::Incoming::with_source(url, source_app::detect_source_exe());
            message.force_picker = force_picker;
            run_url(message, journal::Source::Cli)
        }
        None => open_settings(None),
    }
}

#[cfg(test)]
mod tests {
    use super::{RouteStep, drive_routes, pick_url, picker_step, settings_retry_message};
    use crate::rules;
    use std::cell::{Cell, RefCell};
    use std::process::ExitCode;

    #[test]
    fn no_url_when_no_arguments() {
        assert_eq!(pick_url(&["switcheroo".to_string()]), None);
    }

    #[test]
    fn first_positional_argument_is_the_url() {
        let args = ["switcheroo".to_string(), "https://example.com/".to_string()];
        assert_eq!(pick_url(&args).as_deref(), Some("https://example.com/"));
    }

    #[test]
    fn flags_before_the_url_are_skipped() {
        let args = [
            "switcheroo".to_string(),
            "--flag".to_string(),
            "https://example.com/".to_string(),
        ];
        assert_eq!(pick_url(&args).as_deref(), Some("https://example.com/"));
    }

    fn ctx_message(url: &str) -> crate::ipc::Incoming {
        crate::ipc::Incoming {
            url: url.to_string(),
            source_exe: Some(r"c:\tools\mail.exe".to_string()),
            force_picker: true,
        }
    }

    #[test]
    fn settings_retry_preserves_picker_link_unless_settings_named_another() {
        // Настройки закрыты без адреса — повторный выбор по сохранённому
        // сообщению целиком: источник и force_picker не теряются.
        let preserved = ctx_message("https://example.com/a");
        assert_eq!(settings_retry_message(None, preserved.clone()), preserved);
        // Тест-кнопка настроек назвала адрес — он и уходит маршруту целиком.
        let named = ctx_message("https://example.com/b");
        assert_eq!(
            settings_retry_message(Some(named.clone()), preserved),
            named
        );
    }

    #[test]
    fn forced_picker_keeps_source_specific_winner() {
        // Совместный кейс источника и Shift: резолв сначала по источнику
        // (источниковое «Не открывать» побеждает общее «Открыть сразу» при
        // своём источнике), затем force повышает именно его действие до
        // picker с предвыбором его цели. Чужой источник — правило источника
        // не воскресает даже с Shift: побеждает общее.
        let generic = crate::rules::Rule {
            pattern: "example.com".to_string(),
            target: "generic".to_string(),
            enabled: true,
            profile: None,
            action: rules::RuleAction::Open,
            source_exe: None,
            app_window: false,
            rewrite: None,
            protocol: None,
        };
        let mut specific = generic.clone();
        specific.pattern = "example.com:8443/docs/*".to_string();
        specific.target = "specific".to_string();
        specific.action = rules::RuleAction::DoNothing;
        // Импортированный app-флаг у «Не открывать»: ядро под Shift его не несёт.
        specific.app_window = true;
        specific.source_exe = Some(r"c:\tools\mail.exe".to_string());
        let rules = [generic, specific];
        // Полный адрес и источник: свой порт/путь + свой источник — специфическое.
        let hit = crate::rules::best_rule_for_url_source(
            "https://example.com:8443/docs/a",
            &rules,
            Some(r"c:\tools\mail.exe"),
        )
        .unwrap();
        assert_eq!(hit.rule.target, "specific");
        // Единое ядро с force: окно с предвыбором именно этого победителя.
        let candidates = [
            crate::no_match::Candidate {
                norm: "specific".to_string(),
                exists: true,
                picker_visible: true,
                running: false,
            },
            crate::no_match::Candidate {
                norm: "generic".to_string(),
                exists: true,
                picker_visible: true,
                running: false,
            },
        ];
        assert_eq!(
            crate::no_match::decide(
                Some(hit.rule),
                true,
                crate::config::NoMatchAction::Picker,
                None,
                &candidates,
                |_, _| true
            ),
            crate::no_match::RouteDecision::Picker {
                preselect: Some(crate::no_match::PreselectTarget {
                    target: "specific".to_string(),
                    profile: None,
                }),
                reason: crate::no_match::PickerReason::Plain,
                app_window: false,
            }
        );
        // Чужой источник на том же адресе — общее правило, Shift предвыбирает его же.
        let hit = crate::rules::best_rule_for_url_source(
            "https://example.com:8443/docs/a",
            &rules,
            Some(r"c:\tools\chat.exe"),
        )
        .unwrap();
        assert_eq!(hit.rule.target, "generic");
        // Свой источник, но чужой порт — тоже общее: URL-специфичность старше.
        let hit = crate::rules::best_rule_for_url_source(
            "https://example.com:9999/docs/a",
            &rules,
            Some(r"c:\tools\mail.exe"),
        )
        .unwrap();
        assert_eq!(hit.rule.target, "generic");
    }

    #[test]
    fn clipboard_message_goes_through_common_decision_without_app_leak() {
        // Пересечение #8×#9×#10 у входа: ссылка из буфера — то же сообщение
        // с force_picker, решает общее ядро. Совпавшее правило ничего не
        // запускает и не гасит показ; app-намерение — только от matched
        // app-правила; без правила запасной предвыбор app не наследует.
        let url = crate::clipboard::parse_clipboard_url("  https://example.com/a  ").unwrap();
        let message = crate::clipboard::message_for(url);
        assert!(message.force_picker);
        assert_eq!(message.source_exe, None);
        let candidates = [
            crate::no_match::Candidate {
                norm: "rule".to_string(),
                exists: true,
                picker_visible: true,
                running: false,
            },
            crate::no_match::Candidate {
                norm: "fb".to_string(),
                exists: true,
                picker_visible: true,
                running: false,
            },
        ];
        let fb = crate::config::FallbackTarget {
            browser: "fb".to_string(),
            profile: None,
        };
        let decide = |hit: Option<&crate::rules::Rule>| {
            crate::no_match::decide(
                hit,
                message.force_picker,
                crate::config::NoMatchAction::FallbackBrowser,
                Some(&fb),
                &candidates,
                |_, _| true,
            )
        };
        let mut nothing_app = crate::rules::Rule {
            pattern: "example.com".to_string(),
            target: "rule".to_string(),
            enabled: true,
            profile: None,
            action: rules::RuleAction::DoNothing,
            source_exe: None,
            app_window: true,
            rewrite: None,
            protocol: None,
        };
        assert_eq!(
            decide(Some(&nothing_app)),
            crate::no_match::RouteDecision::Picker {
                preselect: Some(crate::no_match::PreselectTarget {
                    target: "rule".to_string(),
                    profile: None,
                }),
                reason: crate::no_match::PickerReason::Plain,
                app_window: false,
            },
            "«Не открывать» из буфера: показ с предвыбором, без app и без запуска"
        );
        nothing_app.action = rules::RuleAction::Open;
        assert!(matches!(
            decide(Some(&nothing_app)),
            crate::no_match::RouteDecision::Picker {
                app_window: true,
                ..
            }
        ));
        assert_eq!(
            decide(None),
            crate::no_match::RouteDecision::Picker {
                preselect: Some(crate::no_match::PreselectTarget {
                    target: "fb".to_string(),
                    profile: None,
                }),
                reason: crate::no_match::PickerReason::Plain,
                app_window: false,
            },
            "без правила буфер предвыбирает запасной браузер без app"
        );
    }

    #[test]
    fn tie_route_asks_instead_of_launch_or_suppress_and_old_first_keeps_order() {
        // Слияние #12 поверх единого ядра #10 (main): ничья разных целей при
        // спрашивающем режиме — всегда окно (`RuleTie`, предвыбор первого),
        // и без Shift, и с ним (Shift/буфер из `--clipboard` — тот же отказ
        // от прямого запуска); выключено — прежний порядок первого правила.
        let mk = |target: &str, action: rules::RuleAction| rules::Rule {
            pattern: "example.com".to_string(),
            target: target.to_string(),
            enabled: true,
            profile: None,
            action,
            source_exe: None,
            app_window: false,
            rewrite: None,
            protocol: None,
        };
        let decide = |rules: &[rules::Rule], ask: bool, force: bool| {
            let resolution = rules::resolution_for_url_source("https://example.com/", rules, None);
            let candidates: Vec<crate::no_match::Candidate> = rules
                .iter()
                .map(|rule| crate::no_match::Candidate {
                    norm: rule.target.clone(),
                    exists: true,
                    picker_visible: true,
                    running: false,
                })
                .collect();
            crate::no_match::decide_resolution(
                &resolution,
                ask,
                force,
                crate::config::NoMatchAction::Picker,
                None,
                &candidates,
                |_, _| true,
            )
        };
        let rules = [
            mk("first", rules::RuleAction::Open),
            mk("second", rules::RuleAction::Open),
        ];
        assert_eq!(
            decide(&rules, true, false),
            crate::no_match::RouteDecision::Picker {
                preselect: Some(crate::no_match::PreselectTarget {
                    target: "first".to_string(),
                    profile: None,
                }),
                reason: crate::no_match::PickerReason::RuleTie,
                app_window: false,
            }
        );
        assert!(matches!(
            decide(&rules, true, true),
            crate::no_match::RouteDecision::Picker {
                reason: crate::no_match::PickerReason::RuleTie,
                ..
            }
        ));
        assert!(matches!(
            decide(&rules, false, false),
            crate::no_match::RouteDecision::Direct {
                target,
                cause: crate::no_match::DirectCause::Rule,
                ..
            } if target == "first"
        ));
        // Ничья с «Не открывать» первым: спрашивающий режим не подавляет
        // молча и не запускает чужую цель; старый порядок — подавление.
        let rules = [
            mk("first", rules::RuleAction::DoNothing),
            mk("second", rules::RuleAction::Open),
        ];
        assert!(matches!(
            decide(&rules, true, false),
            crate::no_match::RouteDecision::Picker {
                reason: crate::no_match::PickerReason::RuleTie,
                ..
            }
        ));
        assert_eq!(
            decide(&rules, false, false),
            crate::no_match::RouteDecision::Suppress
        );
        // Без ничьей прежняя матрица действий и Shift на месте.
        let single = [mk("only", rules::RuleAction::DoNothing)];
        assert_eq!(
            decide(&single, true, false),
            crate::no_match::RouteDecision::Suppress
        );
        assert!(matches!(
            decide(&single, true, true),
            crate::no_match::RouteDecision::Picker {
                reason: crate::no_match::PickerReason::Plain,
                preselect: Some(_),
                ..
            }
        ));
        // Совпадений нет вовсе: plain-окно прежнего порядка (режим Picker).
        let resolution = rules::resolution_for_url_source("https://other.example/", &single, None);
        assert_eq!(
            crate::no_match::decide_resolution(
                &resolution,
                true,
                false,
                crate::config::NoMatchAction::Picker,
                None,
                &[],
                |_, _| true,
            ),
            crate::no_match::RouteDecision::Picker {
                preselect: None,
                reason: crate::no_match::PickerReason::Plain,
                app_window: false,
            }
        );
    }

    #[test]
    fn picker_outcome_maps_to_done_or_open_settings() {
        // Esc/отмена в picker — обычный выход, настроек за ним нет.
        assert_eq!(
            picker_step(ExitCode::SUCCESS, None),
            RouteStep::Done(ExitCode::SUCCESS)
        );
        assert_eq!(
            picker_step(ExitCode::from(1), None),
            RouteStep::Done(ExitCode::from(1))
        );
        // Кнопка пустого состояния — шаг в настройки с сохранённым сообщением.
        assert_eq!(
            picker_step(ExitCode::SUCCESS, Some(ctx_message("https://example.com/"))),
            RouteStep::OpenSettings(ctx_message("https://example.com/"))
        );
    }

    #[test]
    fn drive_routes_repeats_in_a_loop_and_preserves_link_on_esc() {
        // Подмена UI: маршрут дважды возвращает «открыть настройки» (пустой
        // список неизменён), настройки закрыты без адреса, третий проход —
        // Done (пользователь отменил picker). Ссылка одна и та же насквозь.
        let seen: RefCell<Vec<crate::ipc::Incoming>> = RefCell::new(Vec::new());
        let settings_calls = Cell::new(0);
        let code = drive_routes(
            ctx_message("https://example.com/a"),
            |message| {
                seen.borrow_mut().push(message.clone());
                if seen.borrow().len() <= 2 {
                    RouteStep::OpenSettings(message)
                } else {
                    RouteStep::Done(ExitCode::SUCCESS)
                }
            },
            || {
                settings_calls.set(settings_calls.get() + 1);
                Ok(None)
            },
        );
        assert_eq!(code, ExitCode::SUCCESS);
        assert_eq!(settings_calls.get(), 2);
        assert_eq!(
            *seen.borrow(),
            [
                ctx_message("https://example.com/a"),
                ctx_message("https://example.com/a"),
                ctx_message("https://example.com/a"),
            ]
        );
    }

    #[test]
    fn drive_routes_settings_address_wins_and_errors_stop() {
        // Адрес из настроек (тест-кнопка/IPC, last-wins) идёт в повторный проход.
        let seen: RefCell<Vec<crate::ipc::Incoming>> = RefCell::new(Vec::new());
        let code = drive_routes(
            ctx_message("https://example.com/a"),
            |message| {
                let first = seen.borrow().is_empty();
                seen.borrow_mut().push(message);
                if first {
                    RouteStep::OpenSettings(ctx_message("https://example.com/a"))
                } else {
                    RouteStep::Done(ExitCode::from(3))
                }
            },
            || Ok(Some(ctx_message("https://example.com/b"))),
        );
        assert_eq!(code, ExitCode::from(3));
        assert_eq!(
            *seen.borrow(),
            [
                ctx_message("https://example.com/a"),
                ctx_message("https://example.com/b"),
            ]
        );
        // Ошибка окна настроек — код выхода сразу, повторного прохода нет.
        let routes = Cell::new(0);
        let code = drive_routes(
            ctx_message("https://example.com/a"),
            |message| {
                routes.set(routes.get() + 1);
                RouteStep::OpenSettings(message)
            },
            || Err(ExitCode::from(1)),
        );
        assert_eq!(code, ExitCode::from(1));
        assert_eq!(routes.get(), 1);
    }

    #[test]
    fn drive_routes_many_empty_cycles_stay_iterative() {
        // Пятьдесят неизменённых пустых переходов подряд: цикл (не рекурсия)
        // доходит до Done с постоянным стеком; счётчики — доказательство.
        let routes = Cell::new(0);
        let settings_calls = Cell::new(0);
        let code = drive_routes(
            ctx_message("https://example.com/a"),
            |message| {
                routes.set(routes.get() + 1);
                if routes.get() <= 50 {
                    RouteStep::OpenSettings(message)
                } else {
                    RouteStep::Done(ExitCode::SUCCESS)
                }
            },
            || {
                settings_calls.set(settings_calls.get() + 1);
                Ok(None)
            },
        );
        assert_eq!(code, ExitCode::SUCCESS);
        assert_eq!(routes.get(), 51);
        assert_eq!(settings_calls.get(), 50);
    }

    #[test]
    fn file_reject_texts_are_localized_and_say_what_to_do() {
        use super::{FileRejectKind, elide_path_for_message, file_reject_text};
        use crate::config::LangCfg;
        // Выключенная настройка: оба языка называют настройку по имени.
        let ru = file_reject_text(FileRejectKind::Disabled, LangCfg::Ru, "file:///C:/a.html");
        assert!(ru.contains("Локальные файлы отключены"), "{ru}");
        assert!(ru.contains("«Открывать HTML-файлы»"), "{ru}");
        let en = file_reject_text(FileRejectKind::Disabled, LangCfg::En, "file:///C:/a.html");
        assert!(en.contains("Local files are disabled"), "{en}");
        assert!(en.contains("“Open HTML files”"), "{en}");
        // Папка без .html: прямо сказано «папка» и какой путь нужен.
        let ru = file_reject_text(FileRejectKind::Folder, LangCfg::Ru, r"C:\docs");
        assert!(ru.contains("Это папка, а не файл .html"), "{ru}");
        assert!(ru.contains(r"C:\docs"), "{ru}");
        let en = file_reject_text(FileRejectKind::Folder, LangCfg::En, r"C:\docs");
        assert!(en.contains("This is a folder, not an .html file"), "{en}");
        // Несуществующий/сетевой путь: назван UNC-контекст, не молчание.
        let ru = file_reject_text(FileRejectKind::Missing, LangCfg::Ru, "file://srv/a.html");
        assert!(ru.contains("Файл не найден"), "{ru}");
        assert!(ru.contains("UNC"), "{ru}");
        let en = file_reject_text(FileRejectKind::Missing, LangCfg::En, "file://srv/a.html");
        assert!(en.contains("not found"), "{en}");
        assert!(en.contains("UNC"), "{en}");
        // Длинный путь в диалоге не распухает: середина заменена многоточием.
        let long = format!("C:\\{}\\a.html", "segment".repeat(40));
        let shown = elide_path_for_message(&long);
        assert!(shown.chars().count() < long.chars().count(), "{shown}");
        assert!(shown.contains('…'), "{shown}");
    }

    #[test]
    fn launcher_flags_alone_are_not_a_url() {
        assert_eq!(
            pick_url(&["switcheroo".to_string(), "--register".to_string()]),
            None
        );
        assert_eq!(
            pick_url(&["switcheroo".to_string(), "--list-browsers".to_string()]),
            None
        );
        assert_eq!(
            pick_url(&["switcheroo".to_string(), "--doctor".to_string()]),
            None
        );
        assert_eq!(
            pick_url(&["switcheroo".to_string(), "--clipboard".to_string()]),
            None
        );
    }
}
