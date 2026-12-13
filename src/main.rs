//! Switcheroo — выбор браузера для Windows.
//!
//! По ссылке первым позиционным аргументом показывает окно выбора браузера
//! (или сразу открывает браузер по правилу из настроек). Без ссылки и по
//! флагу `--settings` открывает окно настроек. `--version`/`-V` печатают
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
mod config;
mod cursor_placement;
mod doctor;
mod exe_icons;
mod favicon;
mod ipc;
mod link_unwrap;
mod mru;
mod picker;
mod profile_icons;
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
        Ok(Some(message)) => run_url(message),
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

/// Маршрут совпавшего правила по его действию: `Open` — прямой запуск
/// (при неудаче вызывающий всё равно уходит в окно выбора), `ShowPicker` —
/// окно выбора с предвыбором цели, `DoNothing` — ничего не открывать.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UrlRoute {
    Direct,
    PickerWithPreselect,
    Suppress,
}

fn route_for_action(action: rules::RuleAction) -> UrlRoute {
    match action {
        rules::RuleAction::Open => UrlRoute::Direct,
        rules::RuleAction::ShowPicker => UrlRoute::PickerWithPreselect,
        rules::RuleAction::DoNothing => UrlRoute::Suppress,
    }
}

/// Маршрут с одноразовым `force_picker` (Shift при открытии ссылки): любое
/// действие совпавшего правила на это открытие повышается до окна выбора с
/// предвыбором цели правила — в том числе «Открыть сразу» и «Не открывать».
/// Сохранённое правило при этом не меняется; без Shift — прежний маршрут.
/// Совпадение правила до этого уже разрешено с источником
/// (`best_rule_for_source`): Shift не воскрешает правило чужого источника.
fn effective_route(action: rules::RuleAction, force_picker: bool) -> UrlRoute {
    if force_picker {
        UrlRoute::PickerWithPreselect
    } else {
        route_for_action(action)
    }
}

/// Ссылка целиком: singleton захватывается один раз на входе (второй
/// GUI-запуск уходит в IPC уже существующему экземпляру, как раньше), дальше
/// — цикл `drive_routes`: один проход маршрута (`route_once`), а из пустого
/// picker без доступных браузеров — настройки в ЭТОМ ЖЕ процессе (guard уже
/// наш, IPC переход не блокирует и ссылку ошибочно никуда не запускает:
/// выборов в пустом picker нет) и повторный проход со свежим списком
/// браузеров. Цикл итеративный — стек от числа переходов не растёт.
fn run_url(message: ipc::Incoming) -> ExitCode {
    if let Err(code) = acquire_or_exit_for(Some(&message)) {
        return code;
    }
    drive_routes(message, route_once, || {
        settings::run_settings(config::Settings::load())
    })
}

/// Один проход маршрута ссылки: правила решают до окна выбора. Совпало и exe
/// существует — прямой запуск без окна (правило с окном приложения — только
/// поддерживаемому браузеру и только через `--app=URL`, см. гейт в
/// `profiles::app_gate_resolved`); ошибка запуска — окно выбора с
/// предвыбором браузера правила (если он виден в списке), недоступный браузер
/// или отсутствие совпадения — окно выбора как раньше. Действие правила
/// «Не открывать» завершает запуск без окна и без открытия; «Показать выбор»
/// сразу ведёт в окно с предвыбором точного выбора правила (недоступный
/// профиль/контейнер — строка браузера). Пустой picker может вернуть шаг
/// `OpenSettings` — цикл в `run_url` откроет настройки и повторит проход.
fn route_once(message: ipc::Incoming) -> RouteStep {
    let url = message.url.clone();
    let config = config::Settings::load();
    // Единая подготовка URL до маршрутизации: известная обёртка сначала
    // распутывается локально, затем трекинг-параметры чистятся уже из
    // настоящего (внутреннего) адреса; резолвер решает по очищенному
    // внутреннему адресу с источником входа, а запускается по умолчанию
    // исходная обёртка побайтно (см. `PreparedUrl` в picker).
    let prepared = picker::PreparedUrl::prepare(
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
    let lower = url.to_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        // Единый резолвер полного адреса и источника (CLI-вход; IPC-путь в
        // picker идёт тем же вызовом по принятому сообщению).
        if let Some(hit) =
            rules::best_rule_for_url_source(&url, &config.rules, prepared.source_exe.as_deref())
        {
            match effective_route(hit.rule.action, prepared.force_picker) {
                UrlRoute::Suppress => return RouteStep::Done(ExitCode::SUCCESS),
                UrlRoute::PickerWithPreselect => {
                    let target_norm = hit.rule.target.as_str();
                    let picked_idx = picked
                        .iter()
                        .position(|b| browsers::normalize_exe(&b.exe) == target_norm);
                    let preselect = picked_idx.and_then(|idx| {
                        let browser = &picked[idx];
                        let disc = if hit.rule.profile.is_none()
                            || config
                                .custom
                                .iter()
                                .any(|c| config::custom_norm(&c.command) == target_norm)
                        {
                            profiles::Discovered::default()
                        } else {
                            profiles::discover(browser)
                        };
                        let prefs = config.profiles_for(target_norm).cloned();
                        profiles::rule_target_choice(idx, hit.rule, &disc, prefs.as_ref())
                    });
                    // Окно приложения из предвыбора: намерение несёт только
                    // поддерживаемая комбинация (известный браузер, не своя
                    // запись, без контейнера в профиле правила). Действие
                    // «Не открывать» окна приложения не несёт — оно сюда
                    // попадает только вынужденным picker по Shift, и выбор
                    // там запускается обычным путём.
                    let app_preselect = if hit.rule.app_window
                        && hit.rule.action != rules::RuleAction::DoNothing
                        && hit
                            .rule
                            .profile
                            .as_ref()
                            .is_none_or(|pr| pr.container.is_none())
                    {
                        picked_idx.and_then(|idx| {
                            let browser = &picked[idx];
                            let is_custom = config
                                .custom
                                .iter()
                                .any(|c| config::custom_norm(&c.command) == target_norm);
                            profiles::app_window_supported(&browser.exe, is_custom).then_some(
                                picker::AppPreselect {
                                    browser: idx,
                                    profile: hit.rule.profile.clone(),
                                },
                            )
                        })
                    } else {
                        None
                    };
                    let (code, retry) = picker::run_picker_with_preselect(
                        prepared,
                        picked,
                        config,
                        picked_idx.unwrap_or(0),
                        preselect,
                        app_preselect,
                        empty_reason,
                    );
                    return picker_step(code, retry);
                }
                UrlRoute::Direct => {}
            }
            let target_norm = hit.rule.target.as_str();
            if let Some(browser) = full
                .iter()
                .find(|b| browsers::normalize_exe(&b.exe) == target_norm)
            {
                // Намерение окна приложения уходит в fallback-picker только
                // после отказа спауна поддерживаемого запуска (повтор из
                // picker покажет ту же ошибку); неподдерживаемая комбинация
                // намерение в picker не несёт — там выбор запускается обычно.
                let mut app_fallback: Option<picker::AppPreselect> = None;
                let mut app_fallback_preselect: Option<profiles::Choice> = None;
                if browser.exists {
                    // Свои записи профилей не имеют (P5): правило на свою запись
                    // с профилем уходит в picker (профиль не найден).
                    let is_custom = config
                        .custom
                        .iter()
                        .any(|c| config::custom_norm(&c.command) == target_norm);
                    let disc = if is_custom {
                        profiles::Discovered::default()
                    } else {
                        profiles::discover(browser)
                    };
                    let prefs = config.profiles_for(target_norm).cloned();
                    let (status, resolved) =
                        profiles::resolve_rule(hit.rule, &disc, prefs.as_ref());
                    if status == profiles::RuleResolve::Launch {
                        let launch_url = prepared.launch_url().to_string();
                        if hit.rule.app_window {
                            // Окно приложения: только поддерживаемая комбинация
                            // и только гейтом — неподдерживаемое правило прямого
                            // запуска не делает (ни окном, ни обычным путём).
                            match profiles::app_gate_resolved(
                                &resolved,
                                &disc,
                                &browser.exe,
                                is_custom,
                                true,
                            ) {
                                profiles::AppGate::Allowed => {
                                    match browsers::launch_app_choice(
                                        browser,
                                        &launch_url,
                                        &resolved.args,
                                        &browsers::current_env(),
                                    ) {
                                        Ok(_child) => return RouteStep::Done(ExitCode::SUCCESS),
                                        Err(err) => {
                                            eprintln!("switcheroo: rule app launch failed: {err}");
                                            if let Some(idx) = picked.iter().position(|b| {
                                                browsers::normalize_exe(&b.exe) == target_norm
                                            }) {
                                                app_fallback = Some(picker::AppPreselect {
                                                    browser: idx,
                                                    profile: hit.rule.profile.clone(),
                                                });
                                                app_fallback_preselect =
                                                    profiles::rule_target_choice(
                                                        idx,
                                                        hit.rule,
                                                        &disc,
                                                        prefs.as_ref(),
                                                    );
                                            }
                                        }
                                    }
                                }
                                profiles::AppGate::BlockedByContainer => {
                                    eprintln!(
                                        "switcheroo: app window in a container is unavailable \
                                         for this rule; falling back to the picker"
                                    );
                                }
                                profiles::AppGate::BlockedUnknownBrowser => {
                                    eprintln!(
                                        "switcheroo: app window is not supported for this \
                                         rule's browser; falling back to the picker"
                                    );
                                }
                            }
                        } else {
                            let transformed = resolved
                                .container_name
                                .as_ref()
                                .map(|name| profiles::container_url(&launch_url, name));
                            match browsers::launch_choice(
                                browser,
                                &launch_url,
                                &resolved.args,
                                transformed.as_deref(),
                                &browsers::current_env(),
                            ) {
                                Ok(_child) => return RouteStep::Done(ExitCode::SUCCESS),
                                Err(err) => {
                                    eprintln!("switcheroo: rule launch failed: {err}");
                                }
                            }
                        }
                    }
                }
                let selected = picked
                    .iter()
                    .position(|b| browsers::normalize_exe(&b.exe) == target_norm)
                    .unwrap_or(0);
                let (code, retry) = if app_fallback.is_some() {
                    picker::run_picker_with_preselect(
                        prepared,
                        picked,
                        config,
                        selected,
                        app_fallback_preselect,
                        app_fallback,
                        empty_reason,
                    )
                } else {
                    picker::run_picker(prepared, picked, config, selected, empty_reason)
                };
                return picker_step(code, retry);
            }
        }
    }
    let (code, retry) = picker::run_picker(prepared, picked, config, 0, empty_reason);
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
            run_url(message)
        }
        None => open_settings(None),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        RouteStep, UrlRoute, drive_routes, effective_route, pick_url, picker_step,
        route_for_action, settings_retry_message,
    };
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

    #[test]
    fn rule_action_routes_to_direct_picker_or_suppress() {
        assert_eq!(route_for_action(rules::RuleAction::Open), UrlRoute::Direct);
        assert_eq!(
            route_for_action(rules::RuleAction::ShowPicker),
            UrlRoute::PickerWithPreselect
        );
        assert_eq!(
            route_for_action(rules::RuleAction::DoNothing),
            UrlRoute::Suppress
        );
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
    fn force_picker_overrides_every_rule_action_once() {
        // Без Shift — прежняя матрица; с Shift — picker поверх любого действия,
        // включая «Не открывать» (Suppress) и «Открыть сразу» (Direct).
        for action in [
            rules::RuleAction::Open,
            rules::RuleAction::ShowPicker,
            rules::RuleAction::DoNothing,
        ] {
            assert_eq!(
                effective_route(action, false),
                route_for_action(action),
                "без Shift маршрут прежний: {action:?}"
            );
            assert_eq!(
                effective_route(action, true),
                UrlRoute::PickerWithPreselect,
                "с Shift picker поверх: {action:?}"
            );
        }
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
        };
        let mut specific = generic.clone();
        specific.pattern = "example.com:8443/docs/*".to_string();
        specific.target = "specific".to_string();
        specific.action = rules::RuleAction::DoNothing;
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
        assert_eq!(
            effective_route(hit.rule.action, true),
            UrlRoute::PickerWithPreselect
        );
        // Чужой источник на том же адресе — общее правило, Shift предвыбирает его же.
        let hit = crate::rules::best_rule_for_url_source(
            "https://example.com:8443/docs/a",
            &rules,
            Some(r"c:\tools\chat.exe"),
        )
        .unwrap();
        assert_eq!(hit.rule.target, "generic");
        assert_eq!(
            effective_route(hit.rule.action, true),
            UrlRoute::PickerWithPreselect
        );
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
    }
}
