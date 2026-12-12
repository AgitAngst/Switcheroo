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
fn acquire_or_exit_for(url: Option<&str>) -> Result<(), ExitCode> {
    match single_instance::acquire_global() {
        Ok(()) => Ok(()),
        Err(single_instance::AlreadyRunning) => {
            // URL пересылается работающему экземпляру по именованному каналу;
            // успех отправки — завершение с кодом 0 без второго окна.
            if let Some(u) = url
                && ipc::send_url(u)
            {
                return Err(ExitCode::SUCCESS);
            }
            single_instance::foreground_existing_window();
            eprintln!("switcheroo: already running");
            Err(ExitCode::from(1))
        }
    }
}

fn open_settings(forward_url: Option<&str>) -> ExitCode {
    if let Err(code) = acquire_or_exit_for(forward_url) {
        return code;
    }
    match settings::run_settings(config::Settings::load()) {
        Ok(Some(url)) => run_url(url),
        Ok(None) => ExitCode::SUCCESS,
        Err(code) => code,
    }
}

/// Ссылка после настроек, открытых из пустого picker: адрес из тест-кнопки
/// настроек (или присланный по IPC в окно настроек) побеждает, иначе —
/// сохранённая ссылка пустого picker для повторного выбора.
fn settings_retry_url(settings_outcome: Option<String>, preserved: String) -> String {
    settings_outcome.unwrap_or(preserved)
}

/// После пустого picker с «Открыть настройки»: код picker без исхода —
/// обычный выход (отмена ничего не запускает). С исходом — настройки в
/// ЭТОМ ЖЕ процессе: singleton уже захвачен (OnceLock отдаёт тот же guard,
/// IPC второму окну ничего не пересылает и переход не блокирует), а после
/// настроек ссылка уходит тому же маршруту заново — уже со свежим списком
/// браузеров (пользователь мог показать скрытый или добавить свой).
/// Запустить ссылку отсюда ошибочно нельзя: выборов в пустом picker нет.
fn after_picker(code: ExitCode, retry_url: Option<String>) -> ExitCode {
    let Some(preserved) = retry_url else {
        return code;
    };
    if let Err(code) = acquire_or_exit_for(None) {
        return code;
    }
    match settings::run_settings(config::Settings::load()) {
        Ok(outcome) => run_url(settings_retry_url(outcome, preserved)),
        Err(code) => code,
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

/// Ссылка: правила решают до окна выбора. Совпало и exe существует — прямой
/// запуск без окна; ошибка запуска — окно выбора с предвыбором браузера правила
/// (если он виден в списке), недоступный браузер или отсутствие совпадения —
/// окно выбора как раньше. Действие правила «Не открывать» завершает запуск
/// без окна и без открытия; «Показать выбор» сразу ведёт в окно с предвыбором
/// точного выбора правила (недоступный профиль/контейнер — строка браузера).
fn run_url(url: String) -> ExitCode {
    if let Err(code) = acquire_or_exit_for(Some(&url)) {
        return code;
    }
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
            match route_for_action(hit.rule.action) {
                UrlRoute::Suppress => return ExitCode::SUCCESS,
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
                                .any(|c| browsers::normalize_exe(&c.command) == target_norm)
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
                    );
                    return after_picker(code, retry);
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
                        .any(|c| browsers::normalize_exe(&c.command) == target_norm)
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
                            Ok(_child) => return ExitCode::SUCCESS,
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
                let (code, retry) = picker::run_picker(url, picked, config, selected, empty_reason);
                return after_picker(code, retry);
            }
        }
    }
    let (code, retry) = picker::run_picker(url, picked, config, 0, empty_reason);
    after_picker(code, retry)
}

fn main() -> ExitCode {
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
        return open_settings(pick_url(&args).as_deref());
    }

    match pick_url(&args) {
        Some(url) => run_url(url),
        None => open_settings(None),
    }
}

#[cfg(test)]
mod tests {
    use super::{UrlRoute, pick_url, route_for_action, settings_retry_url};
    use crate::rules;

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
    fn settings_retry_preserves_picker_link_unless_settings_named_another() {
        // Настройки закрыты без адреса — повторный выбор по сохранённой ссылке.
        assert_eq!(
            settings_retry_url(None, "https://example.com/a".to_string()),
            "https://example.com/a"
        );
        // Тест-кнопка настроек назвала адрес — он и уходит маршруту.
        assert_eq!(
            settings_retry_url(
                Some("https://example.com/b".to_string()),
                "https://example.com/a".to_string(),
            ),
            "https://example.com/b"
        );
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
