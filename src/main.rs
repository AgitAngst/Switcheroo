//! Switcheroo — выбор браузера для Windows.
//!
//! По ссылке первым позиционным аргументом показывает окно выбора браузера;
//! `--version`/`-V` печатают версию, без ссылки — `Usage` и код 2 (как в
//! заглушке 0.1.0). Регистрация обработчиком http/https — `--register` /
//! `--unregister` (только HKCU), список найденных браузеров без окна —
//! `--list-browsers`, снимки окна для проверки вида — `--screenshot`.

// В релизе не поднимаем окно консоли: программу зовёт Windows как обработчик
// ссылок, и окно консоли при этом лишнее. Отладочная сборка консоль держит —
// ей нужны `--version` и `--list-browsers` из терминала.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Под Linux собираются только ядро, окно и заглушки реестра; обнаружения
// браузеров и регистрации там нет — мёртвое там помечено точечно у констант
// регистрации в registry.rs, blanket-allow на весь крейт не держим.

mod browsers;
mod picker;
mod registry;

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

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();

    if args.iter().skip(1).any(|a| a == "--version" || a == "-V") {
        println!("switcheroo {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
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

    match pick_url(&args) {
        Some(url) => picker::run_picker(url, registry::discover()),
        None => {
            eprintln!("Usage: switcheroo <url>");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::pick_url;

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
    fn launcher_flags_alone_are_not_a_url() {
        assert_eq!(
            pick_url(&["switcheroo".to_string(), "--register".to_string()]),
            None
        );
        assert_eq!(
            pick_url(&["switcheroo".to_string(), "--list-browsers".to_string()]),
            None
        );
    }
}
