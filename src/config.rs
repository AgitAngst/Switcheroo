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

/// Настройки профилей одного браузера (по нормализованному exe).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BrowserProfiles {
    pub browser: String,
    /// Профиль по умолчанию из настроек; `None` — нативный default браузера.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    #[serde(default)]
    pub hidden: Vec<String>,
    /// Контейнер по умолчанию на профиль: (профиль, контейнер).
    #[serde(default)]
    pub default_containers: Vec<(String, String)>,
    #[serde(default)]
    pub hidden_containers: Vec<(String, String)>,
}

pub const WINDOW_MIN_HEIGHT: f32 = 300.0;
pub const WINDOW_MAX_HEIGHT: f32 = 720.0;
pub const WINDOW_DEFAULT_HEIGHT: f32 = 420.0;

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
    /// Удалённые найденные браузеры (надгробия) по нормализованному exe:
    /// не показываются ни в настройках, ни в окне выбора до обновления списка.
    #[serde(default)]
    pub removed: Vec<String>,
    /// Последняя высота окна настроек; `None` — ещё не менялась (420).
    #[serde(default)]
    pub window_height: Option<f32>,
    #[serde(default)]
    pub custom: Vec<CustomEntry>,
    #[serde(default)]
    pub rules: Vec<Rule>,
    /// Настройки профилей по браузеру; отсутствует — профиль по умолчанию браузера.
    #[serde(default)]
    pub profiles: Vec<BrowserProfiles>,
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
            removed: Vec::new(),
            window_height: None,
            custom: Vec::new(),
            rules: Vec::new(),
            profiles: Vec::new(),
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

    /// Высота окна настроек для показа: сохранённая в границах 300..720, иначе 420.
    pub fn settings_window_height(&self) -> f32 {
        self.window_height
            .map(|h| h.clamp(WINDOW_MIN_HEIGHT, WINDOW_MAX_HEIGHT))
            .unwrap_or(WINDOW_DEFAULT_HEIGHT)
    }

    pub fn set_window_height(&mut self, height: f32) {
        self.window_height = Some(height.clamp(WINDOW_MIN_HEIGHT, WINDOW_MAX_HEIGHT));
    }

    pub fn is_removed(&self, normalized_exe: &str) -> bool {
        self.removed.iter().any(|r| r == normalized_exe)
    }

    pub fn profiles_for(&self, normalized_exe: &str) -> Option<&BrowserProfiles> {
        self.profiles.iter().find(|p| p.browser == normalized_exe)
    }

    pub fn profiles_for_mut(&mut self, normalized_exe: &str) -> &mut BrowserProfiles {
        if let Some(pos) = self
            .profiles
            .iter()
            .position(|p| p.browser == normalized_exe)
        {
            return &mut self.profiles[pos];
        }
        self.profiles.push(BrowserProfiles {
            browser: normalized_exe.to_string(),
            ..BrowserProfiles::default()
        });
        self.profiles.last_mut().expect("just pushed")
    }

    /// Текущий порядок по нормализованным exe видимых строк окна настроек и picker.
    pub fn record_order(&mut self, browsers: &[Browser]) {
        self.browser_order = browsers.iter().map(|b| normalize_exe(&b.exe)).collect();
    }
}

/// Запомнить выбор для сайта: правило с тем же нормализованным шаблоном
/// заменяется (цель и включённость) и двигается в начало списка — ничья при
/// равном шаблоне выигрывает более раннее правило. Новое правило тоже в начало.
pub fn upsert_rule(
    settings: &mut Settings,
    pattern: &str,
    target_exe: &str,
    profile: Option<crate::rules::ProfileRef>,
) {
    let pat = crate::rules::normalize_pattern_text(pattern);
    let target = normalize_exe(target_exe);
    settings.rules.retain(|r| {
        !(crate::rules::normalize_pattern_text(&r.pattern) == pat && r.profile == profile)
    });
    settings.rules.insert(
        0,
        Rule {
            pattern: pat,
            target,
            enabled: true,
            profile,
        },
    );
}

/// Вычистить из настроек профилей ссылки на исчезнувшие профили/контейнеры:
/// записи браузеров, которых нет в обнаружении, убираются целиком.
pub fn prune_profile_prefs(
    settings: &mut Settings,
    discovered: &std::collections::HashMap<String, crate::profiles::Discovered>,
) {
    let mut kept: Vec<BrowserProfiles> = Vec::new();
    for mut prefs in std::mem::take(&mut settings.profiles) {
        let Some(disc) = discovered.get(&prefs.browser) else {
            continue;
        };
        let profile_ids: std::collections::HashSet<&str> = disc
            .profiles
            .iter()
            .map(|p| p.id.as_str())
            .chain(disc.single_profile.iter().map(|s| s.as_str()))
            .collect();
        if prefs
            .default
            .as_deref()
            .is_some_and(|id| !profile_ids.contains(id))
        {
            prefs.default = None;
        }
        prefs.hidden.retain(|id| profile_ids.contains(id.as_str()));
        let container_exists = |(profile_id, container_id): &(String, String)| {
            disc.containers_of(profile_id)
                .iter()
                .any(|c| &c.id == container_id)
        };
        prefs.default_containers.retain(container_exists);
        prefs.hidden_containers.retain(container_exists);
        kept.push(prefs);
    }
    settings.profiles = kept;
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
    merged.retain(|b| !settings.is_removed(&normalize_exe(&b.exe)));
    if !include_hidden {
        merged.retain(|b| !settings.is_hidden(&normalize_exe(&b.exe)));
    }
    merged
}

/// Пересканирование реестра: восстанавливает удалённые найденные записи,
/// ложно присутствующие в новом обнаружении, и возвращает полный список
/// для окна настроек. Восстановленные теряют надгробие, скрытость и место
/// в сохранённом порядке (встают в конец в порядке обнаружения); слияние
/// строго по нормализованному exe — повторов против своих записей не возникает.
/// Повторный вызов без изменений даёт тот же список и то же состояние.
pub fn rescan(found: Vec<Browser>, settings: &mut Settings) -> Vec<Browser> {
    let found_norms: HashSet<String> = found.iter().map(|b| normalize_exe(&b.exe)).collect();
    let restored: Vec<String> = settings
        .removed
        .iter()
        .filter(|r| found_norms.contains(*r))
        .cloned()
        .collect();
    if !restored.is_empty() {
        settings.removed.retain(|r| !restored.contains(r));
        settings.hidden.retain(|h| !restored.contains(h));
        settings.browser_order.retain(|o| !restored.contains(o));
    }
    let rows = effective_browsers(found, settings, true);
    settings.record_order(&rows);
    rows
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
                profile: Some(crate::rules::ProfileRef {
                    profile: "Profile 1".to_string(),
                    container: Some("2".to_string()),
                }),
            }],
            profiles: vec![BrowserProfiles {
                browser: normalize_exe(r"C:\Tools\mine.exe"),
                default: Some("Profile 1".to_string()),
                hidden: vec!["Profile 9".to_string()],

                default_containers: vec![("Profile 1".to_string(), "2".to_string())],
                hidden_containers: vec![("Profile 1".to_string(), "3".to_string())],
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

    fn two_found() -> Vec<Browser> {
        vec![
            browser("Alpha", r"C:\X\alpha.exe", false),
            browser("Bravo", r"C:\X\bravo.exe", false),
        ]
    }

    #[test]
    fn removed_excluded_everywhere_hidden_only_from_picker() {
        let mut settings = Settings {
            removed: vec![normalize_exe(r"C:\X\alpha.exe")],
            ..Settings::default()
        };
        settings.set_hidden(&normalize_exe(r"C:\X\bravo.exe"), true);
        let full: Vec<String> = effective_browsers(two_found(), &settings, true)
            .into_iter()
            .map(|b| b.name)
            .collect();
        assert_eq!(full, ["Bravo"]); // удалённый не виден даже в настройках
        let picked: Vec<String> = effective_browsers(two_found(), &settings, false)
            .into_iter()
            .map(|b| b.name)
            .collect();
        assert!(picked.is_empty()); // скрытый не попадает в picker
    }

    #[test]
    fn rescan_restores_deleted_visible_at_end() {
        let mut settings = Settings {
            browser_order: vec![
                normalize_exe(r"C:\X\alpha.exe"),
                normalize_exe(r"C:\X\bravo.exe"),
            ],
            removed: vec![normalize_exe(r"C:\X\alpha.exe")],
            ..Settings::default()
        };
        settings.set_hidden(&normalize_exe(r"C:\X\alpha.exe"), true);
        let rows = rescan(two_found(), &mut settings);
        let names: Vec<&str> = rows.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["Bravo", "Alpha"]); // восстановленный — в конец
        assert!(settings.removed.is_empty());
        assert!(settings.hidden.is_empty()); // восстановленный снова виден
        assert_eq!(
            settings.browser_order,
            vec![
                normalize_exe(r"C:\X\bravo.exe"),
                normalize_exe(r"C:\X\alpha.exe")
            ]
        );
    }

    #[test]
    fn rescan_dedupes_against_custom_with_same_exe() {
        let mut settings = Settings {
            custom: vec![CustomEntry {
                name: "Mine".to_string(),
                command: r"C:\X\alpha.exe".to_string(),
                args: vec![],
            }],
            ..Settings::default()
        };
        let rows = rescan(two_found(), &mut settings);
        let alphas = rows
            .iter()
            .filter(|b| normalize_exe(&b.exe) == normalize_exe(r"C:\X\alpha.exe"))
            .count();
        assert_eq!(alphas, 1);
    }

    #[test]
    fn double_rescan_is_idempotent() {
        let mut settings = Settings {
            removed: vec![normalize_exe(r"C:\X\alpha.exe")],
            ..Settings::default()
        };
        let first_rows = rescan(two_found(), &mut settings);
        let first_settings = settings.clone();
        let second_rows = rescan(two_found(), &mut settings);
        let names = |rows: &[Browser]| rows.iter().map(|b| b.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&first_rows), names(&second_rows));
        assert_eq!(settings, first_settings);
    }

    #[test]
    fn rescan_preserves_order_of_untouched_entries() {
        let mut settings = Settings {
            browser_order: vec![
                normalize_exe(r"C:\X\bravo.exe"),
                normalize_exe(r"C:\X\alpha.exe"),
            ],
            ..Settings::default()
        };
        let rows = rescan(two_found(), &mut settings);
        let names: Vec<&str> = rows.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["Bravo", "Alpha"]);
        assert_eq!(settings.browser_order.len(), 2);
    }

    fn rule(pattern: &str, target: &str, enabled: bool) -> Rule {
        Rule {
            pattern: pattern.to_string(),
            target: normalize_exe(target),
            enabled,
            profile: None,
        }
    }

    #[test]
    fn upsert_new_rule_goes_to_front() {
        let mut settings = Settings {
            rules: vec![rule("example.com", r"C:\X\a.exe", true)],
            ..Settings::default()
        };
        upsert_rule(&mut settings, "ru.youtube.com", r"C:\X\b.exe", None);
        assert_eq!(settings.rules.len(), 2);
        assert_eq!(settings.rules[0].pattern, "ru.youtube.com");
        assert_eq!(settings.rules[0].target, normalize_exe(r"C:\X\b.exe"));
        assert!(settings.rules[0].enabled);
        assert_eq!(settings.rules[1].pattern, "example.com");
    }

    #[test]
    fn upsert_same_pattern_replaces_target_enables_and_moves_front() {
        let mut settings = Settings {
            rules: vec![
                rule("other.com", r"C:\X\a.exe", true),
                rule("RU.YouTube.com.", r"C:\X\old.exe", false),
            ],
            ..Settings::default()
        };
        upsert_rule(&mut settings, "ru.youtube.com", r"C:\X\new.exe", None);
        assert_eq!(settings.rules.len(), 2);
        assert_eq!(settings.rules[0].pattern, "ru.youtube.com");
        assert_eq!(settings.rules[0].target, normalize_exe(r"C:\X\new.exe"));
        assert!(settings.rules[0].enabled);
        assert_eq!(settings.rules[1].pattern, "other.com");
    }

    #[test]
    fn upsert_with_profile_is_distinct_from_browser_only() {
        let mut settings = Settings {
            rules: vec![rule("ru.youtube.com", r"C:\X\a.exe", true)],
            ..Settings::default()
        };
        upsert_rule(
            &mut settings,
            "ru.youtube.com",
            r"C:\X\b.exe",
            Some(crate::rules::ProfileRef {
                profile: "Profile 1".to_string(),
                container: None,
            }),
        );
        assert_eq!(settings.rules.len(), 2);
        assert_eq!(
            settings.rules[0].profile.as_ref().unwrap().profile,
            "Profile 1"
        );
        assert_eq!(settings.rules[1].profile, None);
    }

    #[test]
    fn pre_profiles_json_loads_unchanged() {
        let text = r#"{"theme":"dark","language":"en","browser_order":[],"hidden":[],"removed":[],"custom":[],"rules":[{"pattern":"example.com","target":"c:\\x\\a.exe","enabled":true}]}"#;
        let loaded: Settings = serde_json::from_str(text).unwrap();
        assert_eq!(loaded.rules[0].profile, None);
        assert!(loaded.profiles.is_empty());
    }

    #[test]
    fn legacy_expanded_keys_load_and_are_ignored() {
        let text = r#"{"theme":"system","language":"ru","profiles":[{"browser":"c:\\x\\chrome.exe","default":"Profile 1","hidden":[],"expanded":true,"expanded_profiles":["Profile 1"],"default_containers":[],"hidden_containers":[]}]}"#;
        let loaded: Settings = serde_json::from_str(text).unwrap();
        assert_eq!(loaded.profiles.len(), 1);
        assert_eq!(loaded.profiles[0].default.as_deref(), Some("Profile 1"));
    }

    #[test]
    fn window_height_clamped_and_defaulted() {
        assert_eq!(
            Settings::default().settings_window_height(),
            WINDOW_DEFAULT_HEIGHT
        );
        let mut settings = Settings::default();
        settings.set_window_height(9000.0);
        assert_eq!(settings.settings_window_height(), WINDOW_MAX_HEIGHT);
        settings.set_window_height(10.0);
        assert_eq!(settings.settings_window_height(), WINDOW_MIN_HEIGHT);
    }
}
