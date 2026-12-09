//! Switcheroo — заготовка 0.1.0.
//!
//! Сейчас это только заглушка первого работающего кода: программа принимает
//! ссылку первым позиционным аргументом и честно печатает, что выбора
//! браузера ещё нет. Обнаружение браузеров, окно выбора и регистрация
//! обработчика ссылок в Windows — следующие этапы (см. SPEC.md).

use std::env;
use std::process::ExitCode;

/// Первый позиционный аргумент после имени программы; аргументы-флаги
/// (начинающиеся с `-`) пропускаются.
fn pick_url(args: &[String]) -> Option<String> {
    args.iter().skip(1).find(|a| !a.starts_with('-')).cloned()
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();

    if args.iter().skip(1).any(|a| a == "--version" || a == "-V") {
        println!("switcheroo {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }

    match pick_url(&args) {
        Some(url) => {
            println!(
                "Switcheroo {}: {url} (the browser picker is not implemented yet)",
                env!("CARGO_PKG_VERSION")
            );
            ExitCode::SUCCESS
        }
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
}
