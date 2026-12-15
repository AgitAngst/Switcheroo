//! Проверка обновлений для GPUI-пути: тот же `anvil-update`, что у egui,
//! но без `anvil_ui::CommonSettings` (авто кита завязан на egui-типы) —
//! проверки запускаем напрямую через `Updater::check`, пропуск/пред-выпуски
//! берём из нашего конфига. Чистые функции покрыты тестами библиотеки.

/// Наша версия в тегах GitHub: `vX.Y.Z` (парсер кита ждёт ровно три части).
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn updater_config() -> anvil_update::Config {
    anvil_update::Config::new("switcheroo", CURRENT_VERSION, "AgitAngst/Switcheroo")
}

/// Тихая строка состояния для «О программе» и вкладки: только «проверяю» и
/// ошибка проверки; доступное обновление показывает баннер. Чистый перевод.
pub fn check_status_line(state: &anvil_update::State, ru: bool) -> Option<String> {
    match state {
        anvil_update::State::Idle | anvil_update::State::UpToDate => None,
        anvil_update::State::Checking => Some(if ru {
            "Проверяю обновления…".into()
        } else {
            "Checking for updates…".into()
        }),
        anvil_update::State::Failed {
            update: None,
            error,
        } => {
            let error = anvil_update::errors::describe(error, ru);
            Some(if ru {
                format!("Проверка не удалась: {error}")
            } else {
                format!("Update check failed: {error}")
            })
        }
        anvil_update::State::Available(_) => None,
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_names_the_conventional_release_asset() {
        let config = updater_config();
        assert_eq!(config.repo, "AgitAngst/Switcheroo");
        assert_eq!(config.app, "switcheroo");
        let version = anvil_update::Version::parse(CURRENT_VERSION).expect("version X.Y.Z");
        assert_eq!(
            anvil_update::asset_name(&config.app, &version),
            format!("switcheroo-{CURRENT_VERSION}-windows-x64.zip")
        );
    }

    #[test]
    fn quiet_line_only_for_checking_and_check_errors() {
        assert_eq!(check_status_line(&anvil_update::State::Idle, true), None);
        assert_eq!(
            check_status_line(&anvil_update::State::UpToDate, false),
            None
        );
        assert_eq!(
            check_status_line(&anvil_update::State::Checking, true).as_deref(),
            Some("Проверяю обновления\u{2026}")
        );
        let failed = anvil_update::State::Failed {
            update: None,
            error: "GitHub: HTTP 404".into(),
        };
        let line = check_status_line(&failed, false).expect("check error line");
        assert!(line.starts_with("Update check failed:"), "{line}");
    }
}
