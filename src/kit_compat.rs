//! Конверсия настроек Switcheroo в типы `anvil-ui` для egui-бинарника.
//! Подключается только egui-бинарником (`main.rs`): общие модули ядра
//! (в т.ч. `config.rs`) от UI-набора не зависят.

use crate::config::{LangCfg, ThemeCfg};

impl ThemeCfg {
    pub fn to_kit(self) -> anvil_ui::ThemeChoice {
        match self {
            // Для HC базой служит системная тема; цвета целиком даёт override.
            ThemeCfg::System | ThemeCfg::HighContrastSystem => anvil_ui::ThemeChoice::System,
            ThemeCfg::Light => anvil_ui::ThemeChoice::Light,
            ThemeCfg::Dark => anvil_ui::ThemeChoice::Dark,
        }
    }
    /// Обратно из выбора кита. HC сюда не отображается (у ThemeChoice его
    /// нет): вызывающие с HC-выбором обязаны сохранять свой вариант сами
    /// (см. settings program_tab).
    pub fn from_kit(choice: anvil_ui::ThemeChoice) -> Self {
        match choice {
            anvil_ui::ThemeChoice::System => ThemeCfg::System,
            anvil_ui::ThemeChoice::Light => ThemeCfg::Light,
            anvil_ui::ThemeChoice::Dark => ThemeCfg::Dark,
        }
    }
}

impl LangCfg {
    pub fn to_kit(self) -> anvil_ui::Lang {
        match self {
            LangCfg::Ru => anvil_ui::Lang::Ru,
            LangCfg::En => anvil_ui::Lang::En,
        }
    }

    pub fn from_kit(lang: anvil_ui::Lang) -> Self {
        match lang {
            anvil_ui::Lang::Ru => LangCfg::Ru,
            anvil_ui::Lang::En => LangCfg::En,
        }
    }
}
