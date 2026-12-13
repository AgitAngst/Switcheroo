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
mod switcheroo_ui;
mod updates;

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
fn acquire_or_exit_for(msg: Option<&ipc::IncomingUrl>) -> Result<(), ExitCode> {
    match single_instance::acquire_global() {
        Ok(()) => Ok(()),
        Err(single_instance::AlreadyRunning) => {
            // Сообщение (URL + force_picker) пересылается работающему экземпляру
            // по именованному каналу; флаг снят в этом процессе при открытии
            // ссылки — повторный снимок клавиши у получателя уже не нужен.
            // Успех отправки — завершение с кодом 0 без второго окна.
            if let Some(m) = msg
                && ipc::send_incoming(m)
            {
                return Err(ExitCode::SUCCESS);
            }
            single_instance::foreground_existing_window();
            eprintln!("switcheroo: already running");
            Err(ExitCode::from(1))
        }
    }
}

fn open_settings(forward_url: Option<ipc::IncomingUrl>) -> ExitCode {
    if let Err(code) = acquire_or_exit_for(forward_url.as_ref()) {
        return code;
    }
    match settings::run_settings(config::Settings::load()) {
        Ok(Some(msg)) => run_url(msg),
        Ok(None) => ExitCode::SUCCESS,
        Err(code) => code,
    }
}

/// Ссылка после настроек, открытых из пустого picker: адрес из тест-кнопки
/// настроек (или присланный по IPC в окно настроек) побеждает, иначе —
/// сохранённая ссылка пустого picker для повторного выбора.
fn settings_retry_url(
    settings_outcome: Option<ipc::IncomingUrl>,
    preserved: ipc::IncomingUrl,
) -> ipc::IncomingUrl {
    settings_outcome.unwrap_or(preserved)
}

/// Шаг одного маршрута ссылки: готово (код выхода) или пустой picker
/// попросил настройки с сохранённой ссылкой для повторного выбора.
#[derive(Debug, Clone, PartialEq)]
enum RouteStep {
    Done(ExitCode),
    OpenSettings(ipc::IncomingUrl),
}

/// Исход picker в шаг маршрута: без исхода — обычный выход (Esc ничего не
/// запускает); с исходом — настройки и повторная маршрутизация.
fn picker_step(code: ExitCode, retry_url: Option<ipc::IncomingUrl>) -> RouteStep {
    match retry_url {
        Some(preserved) => RouteStep::OpenSettings(preserved),
        None => RouteStep::Done(code),
    }
}

/// Цикл маршрутизации: маршрут → (пустой picker → настройки → маршрут)…
/// Итерация, а не рекурсия: глубина стека постоянна при любом числе
/// неизменённых пустых показов подряд (каждый переход — клик пользователя).
/// Адрес из настроек побеждает сохранённый (`settings_retry_url`, last-wins);
/// ошибка окна настроек — код выхода без повтора; `Done` — выход как раньше.
fn drive_routes<FRoute, FSettings>(
    initial_url: ipc::IncomingUrl,
    mut route: FRoute,
    mut open_settings: FSettings,
) -> ExitCode
where
    FRoute: FnMut(ipc::IncomingUrl) -> RouteStep,
    FSettings: FnMut() -> Result<Option<ipc::IncomingUrl>, ExitCode>,
{
    let mut url = initial_url;
    loop {
        match route(url) {
            RouteStep::Done(code) => return code,
            RouteStep::OpenSettings(preserved) => match open_settings() {
                Ok(outcome) => url = settings_retry_url(outcome, preserved),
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
fn route_with_force(action: rules::RuleAction, force_picker: bool) -> UrlRoute {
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
fn run_url(msg: ipc::IncomingUrl) -> ExitCode {
    if let Err(code) = acquire_or_exit_for(Some(&msg)) {
        return code;
    }
    drive_routes(msg, route_once, || {
        settings::run_settings(config::Settings::load())
    })
}

/// Один проход маршрута ссылки: правила решают до окна выбора. Совпало и exe
/// существует — прямой запуск без окна; ошибка запуска — окно выбора с
/// предвыбором браузера правила (если он виден в списке), недоступный браузер
/// или отсутствие совпадения — окно выбора как раньше. Действие правила
/// «Не открывать» завершает запуск без окна и без открытия; «Показать выбор»
/// сразу ведёт в окно с предвыбором точного выбора правила (недоступный
/// профиль/контейнер — строка браузера). `force_picker` (Shift при открытии)
/// одноразово повышает любое действие правила до «Показать выбор» — правило
/// не переписывается; без совпадения правила обычный picker и так показан.
/// Пустой picker может вернуть шаг `OpenSettings` — цикл в `run_url` откроет
/// настройки и повторит проход (флаг запроса при этом сохраняется — это то
/// же самое открытие ссылки).
fn route_once(msg: ipc::IncomingUrl) -> RouteStep {
    let force_picker = msg.force_picker;
    let url = msg.url;
    let config = config::Settings::load();
    let found = registry::discover();
    // Причина возможного пустого picker — до отсева скрытых/удалённых.
    let empty_reason = config::picker_empty_reason(&found, &config);
    let full = config::effective_browsers(found.clone(), &config, true);
    let picked = config::effective_browsers(found, &config, false);
    let lower = url.to_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        let host = rules::host_of(&url);
        if let Some(hit) = rules::best_rule(&host, &config.rules) {
            match route_with_force(hit.rule.action, force_picker) {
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
                    let (code, retry) = picker::run_picker_with_preselect(
                        url,
                        picked,
                        config,
                        picked_idx.unwrap_or(0),
                        preselect,
                        empty_reason,
                        force_picker,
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
                if browser.exists {
                    // Свои записи профилей не имеют (P5): правило на свою запись
                    // с профилем уходит в picker (профиль не найден).
                    let disc = if config
                        .custom
                        .iter()
                        .any(|c| config::custom_norm(&c.command) == target_norm)
                    {
                        profiles::Discovered::default()
                    } else {
                        profiles::discover(browser)
                    };
                    let prefs = config.profiles_for(target_norm).cloned();
                    let (status, resolved) =
                        profiles::resolve_rule(hit.rule, &disc, prefs.as_ref());
                    if status == profiles::RuleResolve::Launch {
                        let transformed = resolved
                            .container_name
                            .as_ref()
                            .map(|name| profiles::container_url(&url, name));
                        match browsers::launch_choice(
                            browser,
                            &url,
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
                let selected = picked
                    .iter()
                    .position(|b| browsers::normalize_exe(&b.exe) == target_norm)
                    .unwrap_or(0);
                let (code, retry) =
                    picker::run_picker(url, picked, config, selected, empty_reason, force_picker);
                return picker_step(code, retry);
            }
        }
    }
    let (code, retry) = picker::run_picker(url, picked, config, 0, empty_reason, force_picker);
    picker_step(code, retry)
}

fn main() -> ExitCode {
    // Снимок Shift — первой операцией процесса: это момент открытия ссылки
    // (щелчок в исходном приложении уже случился), дальше гонка только растёт.
    // CLI-ветки ниже флаг не используют; второй экземпляр уносит его в IPC.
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
        return open_settings(pick_url(&args).map(|url| ipc::IncomingUrl { url, force_picker }));
    }

    match pick_url(&args) {
        Some(url) => run_url(ipc::IncomingUrl { url, force_picker }),
        None => open_settings(None),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        RouteStep, UrlRoute, drive_routes, pick_url, picker_step, route_for_action,
        route_with_force, settings_retry_url,
    };
    use crate::ipc::IncomingUrl;
    use crate::rules;
    use std::cell::{Cell, RefCell};
    use std::process::ExitCode;

    fn msg(url: &str, force_picker: bool) -> IncomingUrl {
        IncomingUrl {
            url: url.to_string(),
            force_picker,
        }
    }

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
                route_with_force(action, false),
                route_for_action(action),
                "без Shift маршрут прежний: {action:?}"
            );
            assert_eq!(
                route_with_force(action, true),
                UrlRoute::PickerWithPreselect,
                "с Shift picker поверх: {action:?}"
            );
        }
    }

    #[test]
    fn settings_retry_preserves_picker_link_unless_settings_named_another() {
        // Настройки закрыты без адреса — повторный выбор по сохранённому запросу
        // целиком: ссылка и её force_picker (то же открытие, не новое).
        assert_eq!(
            settings_retry_url(None, msg("https://example.com/a", true)),
            msg("https://example.com/a", true)
        );
        // Тест-кнопка/IPC настроек назвали адрес — он и уходит маршруту со
        // своим флагом (last-wins на весь запрос, не только URL).
        assert_eq!(
            settings_retry_url(
                Some(msg("https://example.com/b", false)),
                msg("https://example.com/a", true),
            ),
            msg("https://example.com/b", false)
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
        // Кнопка пустого состояния — шаг в настройки с сохранённым запросом.
        assert_eq!(
            picker_step(ExitCode::SUCCESS, Some(msg("https://example.com/", true))),
            RouteStep::OpenSettings(msg("https://example.com/", true))
        );
    }

    #[test]
    fn drive_routes_repeats_in_a_loop_and_preserves_link_on_esc() {
        // Подмена UI: маршрут дважды возвращает «открыть настройки» (пустой
        // список неизменён), настройки закрыты без адреса, третий проход —
        // Done (пользователь отменил picker). Ссылка одна и та же насквозь.
        let seen: RefCell<Vec<IncomingUrl>> = RefCell::new(Vec::new());
        let settings_calls = Cell::new(0);
        let code = drive_routes(
            // Force Picker на первом проходе: пустой picker → настройки не
            // должны его терять — это то же открытие ссылки.
            msg("https://example.com/a", true),
            |url| {
                seen.borrow_mut().push(url.clone());
                if seen.borrow().len() <= 2 {
                    RouteStep::OpenSettings(url)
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
                msg("https://example.com/a", true),
                msg("https://example.com/a", true),
                msg("https://example.com/a", true),
            ]
        );
    }

    #[test]
    fn drive_routes_settings_address_wins_and_errors_stop() {
        // Адрес из настроек (тест-кнопка/IPC, last-wins) идёт в повторный проход.
        let seen: RefCell<Vec<IncomingUrl>> = RefCell::new(Vec::new());
        let code = drive_routes(
            msg("https://example.com/a", false),
            |url| {
                let first = seen.borrow().is_empty();
                seen.borrow_mut().push(url.clone());
                if first {
                    RouteStep::OpenSettings(url)
                } else {
                    RouteStep::Done(ExitCode::from(3))
                }
            },
            || Ok(Some(msg("https://example.com/b", true))),
        );
        assert_eq!(code, ExitCode::from(3));
        // Побеждает весь запрос из настроек, включая его force_picker.
        assert_eq!(
            *seen.borrow(),
            [
                msg("https://example.com/a", false),
                msg("https://example.com/b", true),
            ]
        );
        // Ошибка окна настроек — код выхода сразу, повторного прохода нет.
        let routes = Cell::new(0);
        let code = drive_routes(
            msg("https://example.com/a", false),
            |url| {
                routes.set(routes.get() + 1);
                RouteStep::OpenSettings(url)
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
            msg("https://example.com/a", false),
            |url| {
                routes.set(routes.get() + 1);
                if routes.get() <= 50 {
                    RouteStep::OpenSettings(url)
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
