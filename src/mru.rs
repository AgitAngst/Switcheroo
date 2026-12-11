//! Недавний выбор по хосту (MRU): последний успешно запущенный из окна
//! выбора вариант для каждого хоста. При показе picker для этого хоста
//! группа браузеров недавнего выбора уходит первой, а сам выбор —
//! предварительно выбранным; остальные сохраняют порядок обнаружения.
//!
//! Хранилище — отдельный внутренний файл `mru.json` рядом с `settings.json`
//! (тот же каталог: портативный рядом с exe или `%LOCALAPPDATA%\Switcheroo\`):
//! это история посещённых хостов, а не настройка пользователя, поэтому она
//! не входит в экспорт/импорт/сброс настроек (§12 гайдлайна) и битый файл
//! не уносит настройки с собой — загрузка молча даёт пустое состояние.
//! Потолок — [`MAX_HOSTS`] хостов, вытеснение по давности запуска (LRU).

use crate::browsers::{Browser, normalize_exe};
use crate::profiles::{Choice, ChoiceKind};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Потолок хранимых хостов; старейший вытесняется при отметке нового.
pub const MAX_HOSTS: usize = 128;

/// Род выбора из плоского списка picker — та же модель, что у `ChoiceKind`,
/// но сериализуемая (индекс браузера в списке нестабилен между запусками,
/// вместо него хранится нормализованный exe).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MruKind {
    #[default]
    Browser,
    Profile,
    Container,
}

impl MruKind {
    fn from_choice(kind: ChoiceKind) -> Self {
        match kind {
            ChoiceKind::Browser => MruKind::Browser,
            ChoiceKind::Profile => MruKind::Profile,
            ChoiceKind::Container => MruKind::Container,
        }
    }

    pub fn to_choice(self) -> ChoiceKind {
        match self {
            MruKind::Browser => ChoiceKind::Browser,
            MruKind::Profile => ChoiceKind::Profile,
            MruKind::Container => ChoiceKind::Container,
        }
    }
}

/// Один запомненный выбор: хост (уже нормализованный `host_of`), браузер по
/// нормализованному exe и ключ профиля/контейнера как у выбранного `Choice`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MruEntry {
    pub host: String,
    pub target: String,
    #[serde(default)]
    pub kind: MruKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
}

impl MruEntry {
    /// Запись из фактически запущенного выбора; `target` — нормализованный exe.
    pub fn from_choice(host: &str, target: &str, choice: &Choice) -> Self {
        MruEntry {
            host: crate::rules::host_of(host),
            target: normalize_exe(target),
            kind: MruKind::from_choice(choice.kind),
            profile: choice.profile.clone(),
            container: choice.container.clone(),
        }
    }
}

/// Все записи MRU; порядок — самый недавний запуск первым (голова списка).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MruState {
    #[serde(default)]
    pub entries: Vec<MruEntry>,
}

impl MruState {
    /// Запись для адреса/хоста: разбор тот же `host_of`, что у остальной
    /// программы, — правило, приведшее в picker, роли не играет, ключ
    /// всегда фактический хост ссылки.
    pub fn entry_for_host(&self, host_or_url: &str) -> Option<&MruEntry> {
        let host = crate::rules::host_of(host_or_url);
        if host.is_empty() {
            return None;
        }
        self.entries.iter().find(|e| e.host == host)
    }

    /// Отметить запуск выбора для хоста: запись двигается в голову,
    /// повторная отметка хоста запись не дублирует, сверх [`MAX_HOSTS`]
    /// старейшие вытесняются. Приватный запуск отмечает тот же базовый
    /// выбор — флаг приватности сюда не входит.
    pub fn mark(&mut self, host_or_url: &str, target: &str, choice: &Choice) {
        let entry = MruEntry::from_choice(host_or_url, target, choice);
        if entry.host.is_empty() || entry.target.is_empty() {
            return;
        }
        self.entries.retain(|e| e.host != entry.host);
        self.entries.insert(0, entry);
        self.entries.truncate(MAX_HOSTS);
    }

    /// Загрузить с пути; нет файла или битый JSON — пустое состояние молча.
    pub fn load_from(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        let mut state: MruState = serde_json::from_str(&text).unwrap_or_default();
        state.entries.truncate(MAX_HOSTS);
        state
    }

    /// Сохранить на путь атомарно (тот же приём, что у настроек).
    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::config::atomic_write_bytes(path, text.as_bytes())
    }

    /// Загрузить с обычного места рядом с `settings.json`.
    pub fn load() -> Self {
        match state_path() {
            Some(path) => Self::load_from(&path),
            None => Self::default(),
        }
    }

    /// Сохранить в обычное место рядом с `settings.json`.
    pub fn save(&self) -> Result<(), String> {
        match state_path() {
            Some(path) => self.save_to(&path),
            None => Err("recent-choice path is unavailable".to_string()),
        }
    }
}

/// Каталог активного `settings.json` + `mru.json` в нём же: портативный
/// режим и LOCALAPPDATA не расходятся между настройками и историей.
pub fn state_path() -> Option<PathBuf> {
    crate::config::settings_path().and_then(|p| p.parent().map(|dir| dir.join("mru.json")))
}

/// Синтетический `Choice` записи для развёрнутости на показ (как предвыбор
/// правила «Показать выбор»): браузер строки ищется по нормализованному exe,
/// нет такого браузера — `None`, разворачивать нечего.
pub fn synthetic_choice(entry: &MruEntry, browsers: &[Browser]) -> Option<Choice> {
    let target = normalize_exe(&entry.target);
    let browser = browsers
        .iter()
        .position(|b| normalize_exe(&b.exe) == target)?;
    Some(Choice {
        browser,
        kind: entry.kind.to_choice(),
        profile: entry.profile.clone(),
        container: entry.container.clone(),
        explicit: entry.kind != MruKind::Browser,
    })
}

/// Порядок picker для записи MRU: вся группа недавнего браузера (строка
/// браузера и его подстроки, как построены) уходит первой с сохранением
/// внутреннего порядка, остальные группы — в прежнем порядке. Возвращает
/// новый список и позицию предвыбора: точный выбор записи; нет его в
/// видимом списке (группа свёрнута, профиль скрыт или исчез) — строка
/// браузера. Браузера записи в списке вовсе нет — список без изменений
/// и `None`.
pub fn reorder_for_mru(
    choices: &[Choice],
    browsers: &[Browser],
    entry: &MruEntry,
) -> (Vec<Choice>, Option<usize>) {
    let target = normalize_exe(&entry.target);
    let target_of = |c: &Choice| {
        browsers
            .get(c.browser)
            .map(|b| normalize_exe(&b.exe))
            .unwrap_or_default()
    };
    let mut front: Vec<Choice> = Vec::new();
    let mut rest: Vec<Choice> = Vec::new();
    for choice in choices {
        if target_of(choice) == target {
            front.push(choice.clone());
        } else {
            rest.push(choice.clone());
        }
    }
    if front.is_empty() {
        return (choices.to_vec(), None);
    }
    let mut reordered = front;
    reordered.extend(rest);
    let is_target = |c: &Choice| target_of(c) == target;
    let selected = reordered
        .iter()
        .position(|c| {
            is_target(c)
                && c.kind == entry.kind.to_choice()
                && c.profile == entry.profile
                && c.container == entry.container
        })
        .or_else(|| {
            reordered
                .iter()
                .position(|c| is_target(c) && c.kind == ChoiceKind::Browser)
        })
        .or(Some(0));
    (reordered, selected)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn browser(exe: &str) -> Browser {
        Browser {
            name: exe.to_string(),
            exe: exe.to_string(),
            arg_template: vec!["%1".to_string()],
            is_default: false,
            exists: true,
        }
    }

    fn browsers() -> Vec<Browser> {
        vec![
            browser(r"C:\X\alpha.exe"),
            browser(r"C:\X\bravo.exe"),
            browser(r"C:\X\charlie.exe"),
        ]
    }

    fn choice(browser: usize, kind: ChoiceKind, profile: Option<&str>) -> Choice {
        Choice {
            browser,
            kind,
            profile: profile.map(str::to_string),
            container: None,
            explicit: kind != ChoiceKind::Browser,
        }
    }

    fn entry(target_exe: &str, kind: MruKind, profile: Option<&str>, host: &str) -> MruEntry {
        MruEntry {
            host: host_of(host),
            target: normalize_exe(target_exe),
            kind,
            profile: profile.map(str::to_string),
            container: None,
        }
    }

    fn host_of(s: &str) -> String {
        crate::rules::host_of(s)
    }

    #[test]
    fn no_entry_anywhere_lookup_and_reorder_are_noops() {
        let state = MruState::default();
        assert!(state.entry_for_host("https://example.com/page").is_none());
        let list = browsers();
        let choices = vec![
            choice(0, ChoiceKind::Browser, None),
            choice(1, ChoiceKind::Browser, None),
            choice(2, ChoiceKind::Browser, None),
        ];
        // Запись другого хоста reorder не зовёт; здесь — запись чужого
        // браузера: группы нет, список и выбор прежние.
        let foreign = entry(r"C:\X\gone.exe", MruKind::Browser, None, "example.com");
        let (out, selected) = reorder_for_mru(&choices, &list, &foreign);
        assert_eq!(out, choices);
        assert_eq!(selected, None);
    }

    #[test]
    fn recent_browser_group_first_and_selected_rest_keeps_order() {
        let list = browsers();
        let choices = vec![
            choice(0, ChoiceKind::Browser, None),
            choice(1, ChoiceKind::Browser, None),
            choice(2, ChoiceKind::Browser, None),
        ];
        let recent = entry(r"c:\x\CHARLIE.exe", MruKind::Browser, None, "example.com");
        let (out, selected) = reorder_for_mru(&choices, &list, &recent);
        let order: Vec<usize> = out.iter().map(|c| c.browser).collect();
        assert_eq!(order, [2, 0, 1]);
        assert_eq!(selected, Some(0));
    }

    #[test]
    fn recent_profile_selected_inside_reordered_group() {
        let list = browsers();
        // Bravo (1) развёрнут: строка + два профиля; Charlie следом.
        let choices = vec![
            choice(0, ChoiceKind::Browser, None),
            choice(1, ChoiceKind::Browser, Some("Default")),
            choice(1, ChoiceKind::Profile, Some("Default")),
            choice(1, ChoiceKind::Profile, Some("Profile 2")),
            choice(2, ChoiceKind::Browser, None),
        ];
        let recent = entry(
            r"C:\X\bravo.exe",
            MruKind::Profile,
            Some("Profile 2"),
            "ex.com",
        );
        let (out, selected) = reorder_for_mru(&choices, &list, &recent);
        assert_eq!(out[0].browser, 1);
        assert_eq!(out[0].kind, ChoiceKind::Browser); // группа цела, порядок внутри прежний
        assert_eq!(selected, Some(2));
        assert_eq!(out[2].profile.as_deref(), Some("Profile 2"));
        // Остальные после группы — в прежнем порядке.
        assert_eq!(out[3].browser, 0);
        assert_eq!(out[4].browser, 2);
    }

    #[test]
    fn entry_not_in_visible_list_falls_back_to_browser_row() {
        let list = browsers();
        // Группа свёрнута: подстроки профиля в списке нет.
        let choices = vec![
            choice(0, ChoiceKind::Browser, None),
            choice(1, ChoiceKind::Browser, Some("Default")),
            choice(2, ChoiceKind::Browser, None),
        ];
        let recent = entry(
            r"C:\X\bravo.exe",
            MruKind::Profile,
            Some("Profile 2"),
            "ex.com",
        );
        let (out, selected) = reorder_for_mru(&choices, &list, &recent);
        assert_eq!(out[0].browser, 1);
        assert_eq!(selected, Some(0)); // строка браузера Bravo первой и выбрана
        assert_eq!(out[0].kind, ChoiceKind::Browser);
    }

    #[test]
    fn rule_resolved_host_is_irrelevant_key_is_url_host() {
        // Ключ — фактический хост ссылки (`host_of`), правило тут не участвует:
        // адрес с регистром, портом и путём находит ту же запись.
        let mut state = MruState::default();
        let picked = choice(1, ChoiceKind::Browser, None);
        state.mark("https://www.example.com/watch", r"C:\X\bravo.exe", &picked);
        for probe in [
            "https://WWW.Example.COM:8443/watch?v=1",
            "www.example.com",
            "WWW.EXAMPLE.COM.",
        ] {
            let hit = state.entry_for_host(probe).expect("запись найдена");
            assert_eq!(hit.host, "www.example.com");
            assert_eq!(hit.target, normalize_exe(r"C:\X\bravo.exe"));
        }
        // Поддомен — другой хост, записи нет.
        assert!(state.entry_for_host("https://example.com/").is_none());
    }

    #[test]
    fn mark_records_profile_key_and_moves_host_to_front() {
        let mut prof = choice(0, ChoiceKind::Container, Some("main.default"));
        prof.container = Some("2".to_string());
        let mut state = MruState::default();
        state.mark("https://a.example.com/", r"C:\X\alpha.exe", &prof);
        let other = choice(2, ChoiceKind::Browser, None);
        state.mark("https://b.example.com/", r"C:\X\charlie.exe", &other);
        // Повторная отметка того же хоста: без дубля, запись в голове.
        state.mark("https://a.example.com/other", r"C:\X\alpha.exe", &prof);
        assert_eq!(state.entries.len(), 2);
        let head = &state.entries[0];
        assert_eq!(head.host, "a.example.com");
        assert_eq!(head.kind, MruKind::Container);
        assert_eq!(head.profile.as_deref(), Some("main.default"));
        assert_eq!(head.container.as_deref(), Some("2"));
    }

    #[test]
    fn lru_cap_evicts_oldest_hosts() {
        let mut state = MruState::default();
        let picked = choice(0, ChoiceKind::Browser, None);
        for i in 0..(MAX_HOSTS + 5) {
            state.mark(
                &format!("https://host{i}.example.com/"),
                r"C:\X\alpha.exe",
                &picked,
            );
        }
        assert_eq!(state.entries.len(), MAX_HOSTS);
        assert_eq!(
            state.entries[0].host,
            format!("host{}.example.com", MAX_HOSTS + 4)
        );
        assert!(state.entry_for_host("https://host0.example.com/").is_none());
        assert!(
            state
                .entry_for_host(&format!("https://host{MAX_HOSTS}.example.com/"))
                .is_some()
        );
    }

    #[test]
    fn synthetic_choice_maps_entry_to_browser_index() {
        let list = browsers();
        let recent = entry(
            r"C:\X\bravo.exe",
            MruKind::Profile,
            Some("Profile 2"),
            "ex.com",
        );
        let synth = synthetic_choice(&recent, &list).expect("браузер есть");
        assert_eq!(synth.browser, 1);
        assert_eq!(synth.kind, ChoiceKind::Profile);
        assert_eq!(synth.profile.as_deref(), Some("Profile 2"));
        let gone = entry(r"C:\X\gone.exe", MruKind::Browser, None, "ex.com");
        assert!(synthetic_choice(&gone, &list).is_none());
    }

    fn mru_test_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("switcheroo-mru-test-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn roundtrip_through_file() {
        let dir = mru_test_dir("roundtrip");
        let path = dir.join("mru.json");
        let mut state = MruState::default();
        let picked = choice(1, ChoiceKind::Profile, Some("Profile 2"));
        state.mark("https://example.com/", r"C:\X\bravo.exe", &picked);
        state.save_to(&path).unwrap();
        let loaded = MruState::load_from(&path);
        assert_eq!(loaded, state);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_and_missing_files_yield_empty_silently() {
        assert_eq!(
            MruState::load_from(Path::new("Z:\\no-such-dir\\mru.json")),
            MruState::default()
        );
        let dir = mru_test_dir("corrupt");
        let path = dir.join("mru.json");
        std::fs::write(&path, "{not json").unwrap();
        assert_eq!(MruState::load_from(&path), MruState::default());
        // Правдоподобный, но чужой JSON с неверным типом поля — тоже пусто.
        std::fs::write(&path, r#"{"entries":[{"host":42}]}"#).unwrap();
        assert_eq!(MruState::load_from(&path), MruState::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
