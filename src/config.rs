//! Настройки программы: один JSON-файл в `%LOCALAPPDATA%\Switcheroo\settings.json`.
//!
//! Загрузка терпимая: нет файла или битый JSON — значения по умолчанию
//! (системные тема и язык, без порядка, скрытых, своих записей и правил).
//! Запись атомарная: временный файл рядом, затем rename поверх.

use crate::browsers::{Browser, exe_stem, normalize_exe};
use crate::rules::Rule;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Тема окна из настроек (выбор пользователя; по умолчанию — системная).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeCfg {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeCfg {
    pub fn to_kit(self) -> anvil_ui::ThemeChoice {
        match self {
            ThemeCfg::System => anvil_ui::ThemeChoice::System,
            ThemeCfg::Light => anvil_ui::ThemeChoice::Light,
            ThemeCfg::Dark => anvil_ui::ThemeChoice::Dark,
        }
    }

    pub fn from_kit(choice: anvil_ui::ThemeChoice) -> Self {
        match choice {
            anvil_ui::ThemeChoice::System => ThemeCfg::System,
            anvil_ui::ThemeChoice::Light => ThemeCfg::Light,
            anvil_ui::ThemeChoice::Dark => ThemeCfg::Dark,
        }
    }
}

/// Язык интерфейса из настроек (по умолчанию — системный при первой загрузке).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LangCfg {
    Ru,
    En,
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

    fn system() -> Self {
        Self::from_kit(anvil_ui::lang::system_language())
    }
}

/// Своя запись браузера: имя, команда (путь к exe), шаблон аргументов с `%1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomEntry {
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
}

impl CustomEntry {
    /// Имя для показа: введённое или имя файла команды.
    pub fn display_name(&self) -> String {
        let trimmed = self.name.trim();
        if trimmed.is_empty() {
            exe_stem(&self.command)
        } else {
            trimmed.to_owned()
        }
    }
}

/// Все сохраняемые настройки в одном файле.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub theme: ThemeCfg,
    #[serde(default = "default_language")]
    pub language: LangCfg,
    /// Порядок браузеров по нормализованному exe; пустой — порядок обнаружения.
    #[serde(default)]
    pub browser_order: Vec<String>,
    /// Скрытые из окна выбора браузеры по нормализованному exe.
    #[serde(default)]
    pub hidden: Vec<String>,
    #[serde(default)]
    pub custom: Vec<CustomEntry>,
    #[serde(default)]
    pub rules: Vec<Rule>,
}

fn default_language() -> LangCfg {
    LangCfg::system()
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: ThemeCfg::System,
            language: default_language(),
            browser_order: Vec::new(),
            hidden: Vec::new(),
            custom: Vec::new(),
            rules: Vec::new(),
        }
    }
}

/// Куда сохранять: `%LOCALAPPDATA%\Switcheroo\settings.json`; без переменной
/// окружения — рядом с exe (запасной путь для нестандартных запусков).
pub fn settings_path() -> Option<PathBuf> {
    if let Ok(local) = std::env::var("LOCALAPPDATA")
        && !local.trim().is_empty()
    {
        return Some(
            PathBuf::from(local)
                .join("Switcheroo")
                .join("settings.json"),
        );
    }
    std::env::current_exe()
        .ok()
        .map(|exe| exe.with_file_name("settings.json"))
}

impl Settings {
    /// Загрузить с обычного пути; любая проблема — настройки по умолчанию.
    pub fn load() -> Self {
        match settings_path() {
            Some(path) => Self::load_from(&path),
            None => Self::default(),
        }
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&text).unwrap_or_default()
    }

    /// Сохранить на обычный путь; ошибка молча не теряется вызывающим (лог в main).
    pub fn save(&self) -> Result<(), String> {
        match settings_path() {
            Some(path) => self.save_to(&path),
            None => Err("settings path is unavailable".to_string()),
        }
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let mut tmp = path.to_path_buf();
        tmp.set_extension("json.tmp");
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        match std::fs::rename(&tmp, path) {
            Ok(()) => Ok(()),
            Err(first) => {
                // Windows rename поверх существующего файла может отказать — убираем старый и повторяем.
                let _ = std::fs::remove_file(path);
                std::fs::rename(&tmp, path).map_err(|e| format!("{first}; retry: {e}"))
            }
        }
    }

    pub fn is_hidden(&self, normalized_exe: &str) -> bool {
        self.hidden.iter().any(|h| h == normalized_exe)
    }

    pub fn set_hidden(&mut self, normalized_exe: &str, hidden: bool) {
        if hidden {
            if !self.is_hidden(normalized_exe) {
                self.hidden.push(normalized_exe.to_string());
            }
        } else {
            self.hidden.retain(|h| h != normalized_exe);
        }
    }

    /// Текущий порядок по нормализованным exe видимых строк окна настроек и picker.
    pub fn record_order(&mut self, browsers: &[Browser]) {
        self.browser_order = browsers.iter().map(|b| normalize_exe(&b.exe)).collect();
    }
}

/// Эффективный список браузеров: найденные + свои, с применённым порядком.
/// `include_hidden` — для окна настроек и правил (полный список); picker зовёт с `false`.
/// Пустой сохранённый порядок сохраняет входной порядок как есть.
pub fn effective_browsers(
    found: Vec<Browser>,
    settings: &Settings,
    include_hidden: bool,
) -> Vec<Browser> {
    let found_norms: HashSet<String> = found.iter().map(|b| normalize_exe(&b.exe)).collect();
    let mut merged = found;
    for custom in &settings.custom {
        let norm = normalize_exe(&custom.command);
        if norm.is_empty() || found_norms.contains(&norm) {
            continue;
        }
        if merged.iter().any(|b| normalize_exe(&b.exe) == norm) {
            continue;
        }
        merged.push(Browser {
            name: custom.display_name(),
            exe: custom.command.clone(),
            arg_template: custom.args.clone(),
            is_default: false,
            exists: Path::new(&custom.command).is_file(),
        });
    }
    if !settings.browser_order.is_empty() {
        let rank: std::collections::HashMap<&str, usize> = settings
            .browser_order
            .iter()
            .enumerate()
            .map(|(i, exe)| (exe.as_str(), i))
            .collect();
        let mut indexed: Vec<(usize, Browser)> = merged.into_iter().enumerate().collect();
        indexed.sort_by_key(|(_, b)| {
            let norm = normalize_exe(&b.exe);
            rank.get(norm.as_str()).copied().unwrap_or(usize::MAX)
        });
        // sort_by_key стабилен: неизвестные (MAX) сохраняют входной относительный порядок.
        merged = indexed.into_iter().map(|(_, b)| b).collect();
    }
    if !include_hidden {
        merged.retain(|b| !settings.is_hidden(&normalize_exe(&b.exe)));
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    fn browser(name: &str, exe: &str, default: bool) -> Browser {
        Browser {
            name: name.to_string(),
            exe: exe.to_string(),
            arg_template: vec!["%1".to_string()],
            is_default: default,
            exists: true,
        }
    }

    #[test]
    fn roundtrip_through_file() {
        let dir =
            std::env::temp_dir().join(format!("switcheroo-config-test-{}", std::process::id()));
        let path = dir.join("settings.json");
        let mut settings = Settings {
            theme: ThemeCfg::Dark,
            language: LangCfg::En,
            custom: vec![CustomEntry {
                name: "Mine".to_string(),
                command: r"C:\Tools\mine.exe".to_string(),
                args: vec!["--flag".to_string(), "%1".to_string()],
            }],
            rules: vec![Rule {
                pattern: "ru.youtube.com".to_string(),
                target: normalize_exe(r"C:\Tools\mine.exe"),
                enabled: true,
            }],
            ..Settings::default()
        };
        settings.browser_order = vec![normalize_exe(r"C:\Tools\mine.exe")];
        settings.set_hidden(&normalize_exe(r"C:\X\b.exe"), true);
        settings.save_to(&path).unwrap();
        let loaded = Settings::load_from(&path);
        assert_eq!(loaded, settings);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_and_missing_files_yield_defaults() {
        assert_eq!(
            Settings::load_from(Path::new("Z:\\no-such-dir\\settings.json")),
            Settings::default()
        );
        let dir =
            std::env::temp_dir().join(format!("switcheroo-config-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, "{not json").unwrap();
        let loaded = Settings::load_from(&path);
        assert_eq!(loaded.theme, ThemeCfg::System);
        assert!(loaded.rules.is_empty() && loaded.custom.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fresh_config_preserves_found_order() {
        let found = vec![
            browser("Bravo", r"C:\X\bravo.exe", true),
            browser("Alpha", r"C:\X\alpha.exe", false),
        ];
        let out = effective_browsers(found, &Settings::default(), false);
        let names: Vec<&str> = out.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["Bravo", "Alpha"]);
    }

    #[test]
    fn saved_order_applied_unknowns_appended() {
        let found = vec![
            browser("Bravo", r"C:\X\bravo.exe", true),
            browser("Alpha", r"C:\X\alpha.exe", false),
            browser("Charlie", r"C:\X\charlie.exe", false),
        ];
        let settings = Settings {
            browser_order: vec![normalize_exe(r"C:\X\alpha.exe")],
            ..Settings::default()
        };
        let out = effective_browsers(found, &settings, true);
        let names: Vec<&str> = out.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "Bravo", "Charlie"]);
    }

    #[test]
    fn hidden_filtered_only_for_picker() {
        let found = vec![
            browser("Alpha", r"C:\X\alpha.exe", false),
            browser("Bravo", r"C:\X\bravo.exe", false),
        ];
        let mut settings = Settings::default();
        settings.set_hidden(&normalize_exe(r"C:\X\alpha.exe"), true);
        let picked: Vec<String> = effective_browsers(found.clone(), &settings, false)
            .into_iter()
            .map(|b| b.name)
            .collect();
        assert_eq!(picked, ["Bravo"]);
        let full: Vec<String> = effective_browsers(found, &settings, true)
            .into_iter()
            .map(|b| b.name)
            .collect();
        assert_eq!(full, ["Alpha", "Bravo"]);
    }

    #[test]
    fn custom_merged_and_deduped_against_found() {
        let found = vec![browser("Alpha", r"C:\X\alpha.exe", false)];
        let settings = Settings {
            custom: vec![
                CustomEntry {
                    name: "Mine".to_string(),
                    command: r"C:\Tools\mine.exe".to_string(),
                    args: vec!["%1".to_string()],
                },
                CustomEntry {
                    name: "Duplicate".to_string(),
                    command: r"c:\x\ALPHA.exe".to_string(),
                    args: vec![],
                },
                CustomEntry {
                    name: String::new(),
                    command: r"C:\Tools\unnamed.exe".to_string(),
                    args: vec![],
                },
            ],
            ..Settings::default()
        };
        let out = effective_browsers(found, &settings, true);
        let names: Vec<&str> = out.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "Mine", "unnamed"]);
        assert!(!out[1].exists); // выдуманный путь на тестовой машине не существует
        assert!(!out[1].is_default);
    }
}
