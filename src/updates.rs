//! Обновления программы через `anvil-update`: конфигурация проверяльщика и
//! перевод наших настроек в `CommonSettings` кита и обратно.
//!
//! Проверка идёт только из окна настроек (авто при открытии — если включено
//! в настройках, и вручную кнопкой в «О программе»); окно выбора обновлений
//! не проверяет никогда. Сеть — в фоновых потоках кита, тесты сюда не ходят.

use crate::config::{Settings, ThemeCfg};

/// Наша версия в тегах GitHub: `vX.Y.Z` (парсер кита ждёт ровно три части).
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Репозиторий выпусков и начало имени архива по соглашению семьи:
/// `<app>-<версия>-windows-x64.zip` плюс `SHA256SUMS` в GitHub Release.
pub fn updater_config() -> anvil_update::Config {
    anvil_update::Config::new("switcheroo", CURRENT_VERSION, "AgitAngst/Switcheroo")
}

/// Наши настройки — в `CommonSettings` кита (для `chrome::common_settings`,
/// `Updater::auto` и баннера кита).
pub fn common_settings(settings: &Settings) -> anvil_ui::CommonSettings {
    anvil_ui::CommonSettings {
        theme: settings.theme.to_kit(),
        language: settings.language.to_kit(),
        check_updates: settings.check_updates,
        prerelease: settings.prerelease,
        skip_version: settings.skip_version.clone(),
    }
}

/// Применить `CommonSettings` кита обратно к нашим настройкам. Тема и язык
/// уже применены китом к окну (`CommonSettings::apply` внутри
/// `common_settings`); здесь только синхронизации хранимых значений.
pub fn apply_common_settings(settings: &mut Settings, common: &anvil_ui::CommonSettings) {
    settings.theme = ThemeCfg::from_kit(common.theme);
    settings.language = crate::config::LangCfg::from_kit(common.language);
    settings.check_updates = common.check_updates;
    settings.prerelease = common.prerelease;
    settings.skip_version = common.skip_version.clone();
}

/// Состояние проверки для тихой строки в настройках: баннер кита сам показывает
/// доступное обновление и неудачную установку; здесь — только исход проверки
/// без обновления (ошибка сети/API или «проверяю»). Чистый перевод состояния.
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
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::LangCfg;

    #[test]
    fn mapping_preserves_all_fields_both_ways() {
        let settings = Settings {
            theme: ThemeCfg::Dark,
            language: LangCfg::En,
            check_updates: false,
            prerelease: true,
            skip_version: Some("0.4.0-beta.1".to_string()),
            ..Settings::default()
        };
        let common = common_settings(&settings);
        assert_eq!(common.theme, anvil_ui::ThemeChoice::Dark);
        assert_eq!(common.language, anvil_ui::Lang::En);
        assert!(!common.check_updates && common.prerelease);
        assert_eq!(common.skip_version.as_deref(), Some("0.4.0-beta.1"));

        let mut back = Settings::default();
        apply_common_settings(&mut back, &common);
        assert_eq!(back.theme, ThemeCfg::Dark);
        assert_eq!(back.language, LangCfg::En);
        assert!(!back.check_updates && back.prerelease);
        assert_eq!(back.skip_version.as_deref(), Some("0.4.0-beta.1"));
    }

    #[test]
    fn config_names_the_conventional_release_asset() {
        let config = updater_config();
        assert_eq!(config.repo, "AgitAngst/Switcheroo");
        assert_eq!(config.app, "switcheroo");
        let version =
            anvil_update::Version::parse(CURRENT_VERSION).expect("текущая версия — X.Y.Z");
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
            Some("Проверяю обновления…")
        );
        assert_eq!(
            check_status_line(&anvil_update::State::Checking, false).as_deref(),
            Some("Checking for updates…")
        );
        let failed = anvil_update::State::Failed {
            update: None,
            error: "GitHub: HTTP 404".into(),
        };
        let line = check_status_line(&failed, false).expect("ошибка проверки — строка");
        assert!(line.starts_with("Update check failed:"), "{line}");
        // Неудачная установка — дело баннера кита, тихой строки нет.
        let update = anvil_update::Update {
            version: anvil_update::Version::parse("9.9.9").unwrap(),
            tag: "v9.9.9".into(),
            notes: String::new(),
            page: "https://example.invalid/release".into(),
            asset: None,
            sums: None,
        };
        let install_failed = anvil_update::State::Failed {
            update: Some(update),
            error: "boom".into(),
        };
        assert_eq!(check_status_line(&install_failed, true), None);
    }
}
