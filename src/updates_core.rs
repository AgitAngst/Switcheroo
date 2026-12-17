//! Проверка обновлений для GPUI-пути: тот же `anvil-update`, что у egui,
//! но без `anvil_ui::CommonSettings` (авто кита завязан на egui-типы) —
//! проверки запускаем напрямую через `Updater::check`, пропуск/пред-выпуски
//! берём из нашего конфига. Чистые функции покрыты тестами библиотеки.

/// Наша версия в тегах GitHub: `vX.Y.Z` (парсер кита ждёт ровно три части).
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn updater_config() -> crate::updater::Config {
    crate::updater::Config::new("switcheroo", CURRENT_VERSION, "AgitAngst/Switcheroo")
}

/// Тихая строка состояния для «О программе» и вкладки: только «проверяю» и
/// ошибка проверки; доступное обновление показывает баннер. Чистый перевод.
pub fn check_status_line(state: &crate::updater::State, ru: bool) -> Option<String> {
    match state {
        crate::updater::State::Idle | crate::updater::State::UpToDate => None,
        crate::updater::State::Checking => Some(if ru {
            "Проверяю обновления…".into()
        } else {
            "Checking for updates…".into()
        }),
        crate::updater::State::Failed {
            update: None,
            error,
        } => {
            let error = crate::updater::errors::describe(error, ru);
            Some(if ru {
                format!("Проверка не удалась: {error}")
            } else {
                format!("Update check failed: {error}")
            })
        }
        crate::updater::State::Available(_) => None,
        _ => None,
    }
}

/// Запустить новую версию exe с прежними аргументами после установки
/// обновления. Метка `SWITCHEROO_AFTER_UPDATE` говорит новому процессу, что
/// старый ещё может закрываться и держать single-instance мьютекс — его надо
/// подождать, а не выходить «already running».
pub fn restart_into(exe: &std::path::Path) -> std::io::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let dir = std::env::current_dir()
        .unwrap_or_else(|_| exe.parent().map(|p| p.to_path_buf()).unwrap_or_default());
    std::process::Command::new(exe)
        .args(args)
        .current_dir(dir)
        .env("SWITCHEROO_AFTER_UPDATE", "1")
        .spawn()
        .map(|_| ())
}

/// Высота зоны баннера обновления в окне выбора (базовые точки 100%):
/// карточка — поля 8+8, строки текста по 20 и, если есть кнопки, зазор 6 и
/// кнопки 30, плюс зазор 8 под карточкой. Число строк — консервативная
/// оценка по длине строки (компактно 46 символов, крупно 64): GPUI-окно
/// выбора высотой не прокручивается, поэтому запас важнее точности.
/// Строки Checking/UpToDate сюда не попадают — баннер в окне выбора
/// показывает только доступное обновление, загрузку, готовность и ошибку
/// установки (см. `PickerView::update_banner_info`).
pub fn picker_banner_zone_height(line_chars: usize, has_buttons: bool, large: bool) -> f32 {
    let per_line = if large { 64.0 } else { 46.0 };
    let lines = ((line_chars as f32 / per_line).ceil() as usize).max(1);
    let mut h = 8.0 + 8.0 + lines as f32 * 20.0 + 8.0;
    if has_buttons {
        h += 6.0 + 30.0;
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_names_the_conventional_release_asset() {
        let config = updater_config();
        assert_eq!(config.repo, "AgitAngst/Switcheroo");
        assert_eq!(config.app, "switcheroo");
        let version = crate::updater::Version::parse(CURRENT_VERSION).expect("version X.Y.Z");
        assert_eq!(
            crate::updater::asset_name(&config.app, &version),
            format!("switcheroo-{CURRENT_VERSION}-windows-x64.zip")
        );
    }

    #[test]
    fn quiet_line_only_for_checking_and_check_errors() {
        assert_eq!(check_status_line(&crate::updater::State::Idle, true), None);
        assert_eq!(
            check_status_line(&crate::updater::State::UpToDate, false),
            None
        );
        assert_eq!(
            check_status_line(&crate::updater::State::Checking, true).as_deref(),
            Some("Проверяю обновления\u{2026}")
        );
        let failed = crate::updater::State::Failed {
            update: None,
            error: "GitHub: HTTP 404".into(),
        };
        let line = check_status_line(&failed, false).expect("check error line");
        assert!(line.starts_with("Update check failed:"), "{line}");
    }

    #[test]
    fn picker_banner_zone_height_grows_with_lines_and_buttons() {
        // Одна строка без кнопок (загрузка): поля 16 + строка 20 + зазор 8.
        assert_eq!(picker_banner_zone_height(31, false, false), 44.0);
        // Одна строка с кнопками (доступно обновление): ещё зазор 6 и кнопки 30.
        assert_eq!(picker_banner_zone_height(36, true, false), 80.0);
        // Длинная строка «готовности» в компактной ширине — две строки.
        assert_eq!(picker_banner_zone_height(75, true, false), 100.0);
        // Крупная плотность: та же строка влезает шире, ошибки длиннее — ещё строки.
        assert_eq!(picker_banner_zone_height(75, true, true), 100.0);
        assert_eq!(picker_banner_zone_height(200, true, true), 140.0);
        assert_eq!(picker_banner_zone_height(0, false, false), 44.0);
    }
}
