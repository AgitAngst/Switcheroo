//! Состояние окна настроек GPUI-версии: конфиг, строки браузеров,
//! редакторы, проверка ссылки, журнал и горячая клавиша.

#![allow(dead_code)]

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use anvil_gpui::Tone;

use crate::browsers::{Browser, exe_stem, normalize_exe, split_custom_command, tokenize};
use crate::config::{CustomEntry, LangCfg, Settings, effective_browsers};
use crate::data::demo_browsers;
use crate::model::Prepared;
use crate::rules::{Rule, normalize_pattern_text};
use crate::settings_data::{
    BrowserEditor, DataConfirm, DeleteKind, MISSING_CHOICE, RowAction, RuleEditor,
    TestDetailInputs, TestExplanation, TestUrlError, build_test_details, demo_config,
    editor_rule_action, editor_rule_stage, fill1, fill2, join_args, normalize_test_url,
    rule_editor_app_window, rule_editor_profile_ref, stored_clipboard_hotkey,
    target_kind_for_protocol, test_summary, text,
};

pub(crate) const WIDTH: f32 = 440.0;
pub(crate) const HEIGHT: f32 = 420.0;
pub(crate) const DIALOG_CONTENT_W: f32 = 350.0;
pub(crate) const ROW_H: f32 = 40.0;
/// Шеврон профилей, выключатель и меню, включая промежутки.
pub(crate) const RAIL_BROWSER_W: f32 = 30.0 + 46.0 + 30.0 + 2.0 * RAIL_GAP;
pub(crate) const RAIL_PROFILE_W: f32 = 66.0;
pub(crate) const RAIL_GAP: f32 = 8.0;

fn demo_text(lang: LangCfg) -> String {
    match lang {
        LangCfg::Ru => "Демо-режим: регистрация недоступна".to_string(),
        LangCfg::En => "Demo mode: registration is unavailable".to_string(),
    }
}

#[derive(Debug, Clone)]
pub(crate) struct SettingsRowData {
    pub browser: Browser,
    pub custom: bool,
}

/// Тема диалога пояснения по ⓘ: подпись параметра (русский ключ перевода)
/// и тексты пояснений (каждый — отдельный абзац), показанные диалогом.
#[derive(Debug, Clone)]
pub(crate) struct HelpTopic {
    pub label_key: &'static str,
    pub notes: Vec<&'static str>,
}

pub(crate) struct SettingsState {
    pub config: Settings,
    pub lang: LangCfg,
    pub rows: Vec<SettingsRowData>,
    pub tab: usize,
    /// Выбранный раздел третьей вкладки («Настройки») в левом списке:
    /// 0 — «Оформление», 1 — «Поведение», 2 — «Данные», 3 — «Обновления».
    pub program_section: usize,
    /// Выбранный раздел вкладки «Правила» в левом списке: 0 — «Сайты»,
    /// 1 — «Папки», 2 — «Проверка» (как `program_section` у «Настроек»).
    pub rules_section: usize,
    pub test_url: String,
    pub test_source_exe: String,
    pub test_running_names: HashSet<String>,
    pub test_details_open: bool,
    pub browser_editor: Option<BrowserEditor>,
    pub rule_editor: Option<RuleEditor>,
    pub delete_confirm: Option<DeleteKind>,
    pub data_confirm: Option<DataConfirm>,
    pub about_open: bool,
    pub persist: bool,
    pub demo: bool,
    pub register_result: Option<Result<(), String>>,
    pub backup_files: Vec<PathBuf>,
    pub backup_choice: usize,
    pub data_result: Option<Result<String, String>>,
    pub save_error: Option<String>,
    pub exported_path: Option<PathBuf>,
    pub last_height: f32,
    pub discovered: HashMap<String, crate::profiles::Discovered>,
    pub expanded_browsers: HashSet<String>,
    pub system_diag: crate::doctor::SystemDiagnostics,
    pub clipboard_hotkey: Option<crate::hotkey_shortcut::Hotkey>,
    pub clipboard_capture: bool,
    pub clipboard_status: crate::hotkey_shortcut::ShortcutStatus,
    pub clipboard_result: Option<Result<String, String>>,
    pub journal_entries: Vec<crate::journal::JournalEntry>,
    pub journal_query: String,
    pub journal_loaded: bool,
    pub journal_bytes: u64,
    pub journal_result: Option<Result<String, String>>,
    /// Исход «Открыть» в проверке ссылки: (url, source_exe, force_picker).
    pub test_open: Option<(String, Option<String>, bool)>,
    pub(crate) zoom_override: Option<f32>,
    pub help_topic: Option<HelpTopic>,
}

impl SettingsState {
    pub(crate) fn new_live(config: Settings) -> SettingsState {
        let lang = config.language;
        let last_height = config.settings_window_height();
        let backup_files = match crate::config::settings_path() {
            Some(path) => crate::config::list_backups_in(&crate::config::backups_dir_with(
                &path,
                config.backups_folder.as_deref(),
            )),
            None => Vec::new(),
        };
        let rows = Self::build_rows(crate::registry::discover(), &config);
        let discovered = Self::discover_rows(&rows, false);
        // Все группы профилей стартуют свёрнутыми (включая однопрофильные):
        // строки профилей видны только по флагу expanded_browsers, который
        // здесь пуст; разворачивают шеврон и щелчок по значку строки.
        let expanded_browsers: HashSet<String> = HashSet::new();
        SettingsState {
            config,
            lang,
            rows,
            tab: 0,
            program_section: 0,
            rules_section: 0,
            test_url: "https://ru.youtube.com/watch".to_string(),
            test_source_exe: String::new(),
            test_running_names: crate::running::snapshot_running_names(),
            test_details_open: false,
            browser_editor: None,
            rule_editor: None,
            delete_confirm: None,
            data_confirm: None,
            about_open: false,
            persist: true,
            demo: false,
            register_result: None,
            backup_files,
            backup_choice: 0,
            data_result: None,
            save_error: None,
            exported_path: None,
            last_height,
            discovered,
            expanded_browsers,
            system_diag: crate::doctor::collect_system_diagnostics(),
            clipboard_hotkey: Some(stored_clipboard_hotkey(&Settings::default())),
            clipboard_capture: false,
            clipboard_status: crate::hotkey_shortcut::status_current(),
            clipboard_result: None,
            journal_entries: Vec::new(),
            journal_query: String::new(),
            journal_loaded: false,
            journal_bytes: 0,
            journal_result: None,
            test_open: None,
            zoom_override: None,
            help_topic: None,
        }
    }

    pub(crate) fn demo(
        tab: usize,
        lang: LangCfg,
        theme: crate::config::ThemeCfg,
        save_error_seed: Option<String>,
        journal_empty: bool,
    ) -> SettingsState {
        let mut config = demo_config();
        config.theme = theme;
        config.language = lang;
        config.journal_enabled = true;
        config.check_updates = false;
        let rows = Self::build_rows(demo_browsers(), &config);
        let mut st = SettingsState {
            config,
            lang,
            rows,
            tab,
            program_section: 0,
            rules_section: 0,
            test_url: "https://work.example.com/report".to_string(),
            test_source_exe: String::new(),
            test_running_names: HashSet::new(),
            test_details_open: false,
            browser_editor: None,
            rule_editor: None,
            delete_confirm: None,
            data_confirm: None,
            about_open: false,
            persist: false,
            demo: true,
            register_result: None,
            backup_files: vec![PathBuf::from(
                r"C:\Users\Example\Switcheroo\backups\settings-20260101-120000.json",
            )],
            backup_choice: 0,
            data_result: None,
            save_error: save_error_seed,
            exported_path: None,
            last_height: HEIGHT,
            discovered: crate::data::demo_discovered(),
            expanded_browsers: [normalize_exe(&demo_browsers()[0].exe)]
                .into_iter()
                .collect(),
            system_diag: crate::doctor::SystemDiagnostics {
                registration: crate::doctor::RegistrationStatus::OtherExe(
                    r"C:\Program Files\Example\Other\switcheroo.exe".to_string(),
                ),
                http: crate::doctor::DefaultChoiceStatus::Switcheroo,
                https: crate::doctor::DefaultChoiceStatus::Other("ExampleHTML".to_string()),
            },
            clipboard_hotkey: Some(crate::hotkey_shortcut::Hotkey::suggested()),
            clipboard_capture: false,
            clipboard_status: crate::hotkey_shortcut::ShortcutStatus::Ours {
                hotkey: Some(crate::hotkey_shortcut::Hotkey::suggested()),
            },
            clipboard_result: None,
            journal_entries: if journal_empty {
                Vec::new()
            } else {
                crate::journal::demo_entries()
            },
            journal_query: String::new(),
            journal_loaded: true,
            journal_bytes: if journal_empty { 0 } else { 1280 },
            journal_result: None,
            test_open: None,
            zoom_override: None,
            help_topic: None,
        };
        st.clipboard_hotkey = Some(stored_clipboard_hotkey(&st.config.clone()));
        st
    }

    fn discover_rows(
        rows: &[SettingsRowData],
        demo: bool,
    ) -> HashMap<String, crate::profiles::Discovered> {
        if demo {
            return crate::data::demo_discovered();
        }
        rows.iter()
            .map(|r| {
                (
                    normalize_exe(&r.browser.exe),
                    if r.custom {
                        crate::profiles::Discovered::default()
                    } else {
                        crate::profiles::discover(&r.browser)
                    },
                )
            })
            .collect()
    }

    fn build_rows(found: Vec<Browser>, config: &Settings) -> Vec<SettingsRowData> {
        Self::rows_from_effective(effective_browsers(found, config, true), config)
    }

    fn rows_from_effective(browsers: Vec<Browser>, config: &Settings) -> Vec<SettingsRowData> {
        let custom_norms: Vec<String> = config
            .custom
            .iter()
            .map(|c| crate::config::custom_norm(&c.command))
            .collect();
        browsers
            .into_iter()
            .map(|browser| {
                let norm = normalize_exe(&browser.exe);
                SettingsRowData {
                    custom: custom_norms.contains(&norm),
                    browser,
                }
            })
            .collect()
    }

    pub(crate) fn save(&mut self) -> bool {
        if !self.persist {
            return true;
        }
        self.config.set_window_height(self.last_height);
        match self.config.save() {
            Ok(()) => {
                self.save_error = None;
                true
            }
            Err(err) => {
                eprintln!("switcheroo-gpui: could not save settings: {err}");
                self.save_error = Some(err);
                false
            }
        }
    }

    fn rebuild_rows(&mut self) {
        self.rows = Self::build_rows(self.found_now(), &self.config.clone());
    }

    fn found_now(&self) -> Vec<Browser> {
        if self.demo {
            demo_browsers()
        } else {
            crate::registry::discover()
        }
    }

    pub(crate) fn refresh_system_diag(&mut self) {
        if !self.demo {
            self.system_diag = crate::doctor::collect_system_diagnostics();
        }
    }

    pub(crate) fn refresh_test_running(&mut self) {
        if !self.demo {
            self.test_running_names = crate::running::snapshot_running_names();
        }
    }

    fn record_and_save_order(&mut self) {
        let browsers: Vec<Browser> = self.rows.iter().map(|r| r.browser.clone()).collect();
        self.config.record_order(&browsers);
        self.save();
    }

    /// Папка резервных копий: выбранная пользователем или `backups` рядом с exe.
    pub(crate) fn backups_dir(&self) -> Option<std::path::PathBuf> {
        let active = crate::config::settings_path()?;
        Some(crate::config::backups_dir_with(
            &active,
            self.config.backups_folder.as_deref(),
        ))
    }

    /// Показанный пользователю путь папки копий; в демо — выдуманный.
    pub(crate) fn backups_folder_display(&self) -> String {
        if self.demo {
            return r"C:\Users\Example\Switcheroo\backups".to_string();
        }
        let active = crate::config::settings_path()
            .unwrap_or_else(|| std::path::PathBuf::from("settings.json"));
        crate::config::backups_dir_display(&active, self.config.backups_folder.as_deref())
    }

    pub(crate) fn refresh_backups(&mut self) {
        self.backup_files = self
            .backups_dir()
            .map(|dir| crate::config::list_backups_in(&dir))
            .unwrap_or_default();
        if self.backup_choice >= self.backup_files.len() {
            self.backup_choice = 0;
        }
    }

    /// Сменить папку резервных копий (`None` — вернуть `backups` рядом с exe).
    pub(crate) fn set_backups_folder(&mut self, folder: Option<String>) {
        self.config.backups_folder = folder
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        self.exported_path = None;
        self.data_result = None;
        if !self.save()
            && let Some(err) = self.save_error.clone()
        {
            self.data_result = Some(Err(self.data_error(&err)));
        }
        self.backup_choice = 0;
        self.refresh_backups();
    }

    /// Применить импортированные/сброшенные настройки к окну; возвращает
    /// «масштаб сменился» для парного ресайза вида.
    pub(crate) fn apply_reloaded_config(&mut self, config: Settings) -> bool {
        let zoom_before = self.config.font_scale_pct();
        self.config = config;
        self.lang = self.config.language;
        let zoom_after = self.config.font_scale_pct();
        self.browser_editor = None;
        self.rule_editor = None;
        self.delete_confirm = None;
        self.expanded_browsers.clear();
        self.clipboard_hotkey = Some(stored_clipboard_hotkey(&self.config.clone()));
        self.clipboard_capture = false;
        self.clipboard_result = None;
        if self.demo {
            self.clipboard_status = crate::hotkey_shortcut::ShortcutStatus::Ours {
                hotkey: Some(crate::hotkey_shortcut::Hotkey::suggested()),
            };
        } else {
            self.clipboard_status = crate::hotkey_shortcut::status_current();
        }
        self.rebuild_rows();
        self.discovered = Self::discover_rows(&self.rows.clone(), self.demo);
        zoom_before != zoom_after
    }

    fn data_error(&self, detail: &str) -> String {
        format!("{}: {detail}", text(self.lang, "Ошибка"))
    }

    pub(crate) fn export_settings(&mut self) {
        self.data_result = None;
        self.exported_path = None;
        if !self.persist {
            return;
        }
        if !self.save() {
            if let Some(err) = self.save_error.clone() {
                self.data_result = Some(Err(err));
            }
            return;
        }
        let Some(active) = crate::config::settings_path() else {
            self.data_result = Some(Err(
                self.data_error(text(self.lang, "Путь настроек недоступен"))
            ));
            return;
        };
        let dir = crate::config::backups_dir_with(&active, self.config.backups_folder.as_deref());
        match crate::config::export_settings_copy_in(
            &active,
            &dir,
            &crate::config::backup_stamp_now(),
        ) {
            Ok(path) => {
                self.refresh_backups();
                if let Some(pos) = self.backup_files.iter().position(|p| p == &path) {
                    self.backup_choice = pos;
                }
                self.exported_path = Some(path);
            }
            Err(err) => self.data_result = Some(Err(self.data_error(&err))),
        }
    }

    pub(crate) fn open_backups_folder(&mut self) {
        if !self.persist {
            return;
        }
        let Some(active) = crate::config::settings_path() else {
            self.data_result = Some(Err(
                self.data_error(text(self.lang, "Путь настроек недоступен"))
            ));
            return;
        };
        let dir = crate::config::backups_dir_with(&active, self.config.backups_folder.as_deref());
        let opened = std::fs::create_dir_all(&dir)
            .map_err(|e| e.to_string())
            .and_then(|()| crate::browsers::open_folder(&dir));
        if let Err(err) = opened {
            self.data_result = Some(Err(format!(
                "{}: {err}",
                text(self.lang, "Не удалось открыть папку")
            )));
        }
    }

    pub(crate) fn request_import(&mut self) {
        self.data_result = None;
        self.exported_path = None;
        if !self.persist {
            return;
        }
        let Some(chosen) = self.backup_files.get(self.backup_choice).cloned() else {
            return;
        };
        match crate::config::validate_settings_file(&chosen) {
            Ok(_) => self.data_confirm = Some(DataConfirm::Import { path: chosen }),
            Err(err) => self.data_result = Some(Err(self.data_error(&err))),
        }
    }

    pub(crate) fn zoom(&self) -> f32 {
        self.zoom_override
            .unwrap_or_else(|| f32::from(self.config.font_scale_pct()) / 100.0)
    }

    pub(crate) fn find_row(&self, norm_exe: &str) -> Option<&Browser> {
        self.rows
            .iter()
            .map(|r| &r.browser)
            .find(|b| normalize_exe(&b.exe) == norm_exe)
    }

    pub(crate) fn status(browser: &Browser, lang: LangCfg) -> (&'static str, Tone) {
        if browser.is_default {
            let tone = if browser.exists {
                Tone::Accent
            } else {
                Tone::Warning
            };
            (text(lang, "По умолчанию"), tone)
        } else if !browser.exists {
            (text(lang, "Путь не найден"), Tone::Warning)
        } else {
            (text(lang, "Доступен"), Tone::Success)
        }
    }

    pub(crate) fn ensure_journal_loaded(&mut self) {
        if !self.journal_loaded && !self.demo {
            if let Some(dir) = crate::journal::journal_dir() {
                self.journal_entries = crate::journal::load_all(&dir);
                self.journal_bytes = crate::journal::stats_in(&dir).1;
            }
            self.journal_loaded = true;
        }
    }

    pub(crate) fn create_clipboard_shortcut(&mut self) {
        self.clipboard_result = None;
        if !self.persist {
            return;
        }
        let Some(hotkey) = self.clipboard_hotkey else {
            self.clipboard_result = Some(Err(text(
                self.lang,
                "Нужно сочетание с Ctrl, Alt или Shift и буквой, цифрой или F1–F12",
            )
            .to_string()));
            return;
        };
        match crate::hotkey_shortcut::create_or_update_current(hotkey) {
            Ok(status) => {
                self.clipboard_status = status;
                self.config.clipboard_hotkey = Some(hotkey.display());
                self.save();
                self.clipboard_result = Some(Ok(fill1(
                    text(self.lang, "Ярлык создан: {}"),
                    &hotkey.display(),
                )));
            }
            Err(err) => {
                self.clipboard_status = crate::hotkey_shortcut::status_current();
                self.clipboard_result = Some(Err(format!("{}: {err}", text(self.lang, "Ошибка"))));
            }
        }
    }

    pub(crate) fn remove_clipboard_shortcut(&mut self) {
        self.clipboard_result = None;
        if !self.persist {
            return;
        }
        match crate::hotkey_shortcut::remove_current() {
            Ok(()) => {
                self.clipboard_status = crate::hotkey_shortcut::ShortcutStatus::Missing;
                self.clipboard_result = Some(Ok(text(self.lang, "Ярлык удалён").to_string()));
            }
            Err(err) => {
                self.clipboard_status = crate::hotkey_shortcut::status_current();
                self.clipboard_result = Some(Err(format!("{}: {err}", text(self.lang, "Ошибка"))));
            }
        }
    }

    pub(crate) fn confirm_delete(&mut self, kind: DeleteKind) {
        match kind {
            DeleteKind::Browser { norm, custom, .. } => {
                if custom {
                    self.config
                        .custom
                        .retain(|c| crate::config::custom_norm(&c.command) != norm);
                } else if !self.config.is_removed(&norm) {
                    self.config.removed.push(norm.clone());
                }
                self.config.set_hidden(&norm, false);
                self.config.profiles.retain(|pr| pr.browser != norm);
                self.rebuild_rows();
                self.record_and_save_order();
            }
            DeleteKind::Rule { index, .. } => {
                if index < self.config.rules.len() {
                    self.config.rules.remove(index);
                    self.save();
                }
            }
            DeleteKind::FileRule { index, .. } => {
                if index < self.config.file_rules.len() {
                    self.config.file_rules.remove(index);
                    self.save();
                }
            }
        }
    }

    /// Подтверждение импорта/сброса/очистки журнала; возвращает «масштаб сменился».
    pub(crate) fn confirm_data(&mut self, kind: DataConfirm) -> bool {
        match kind {
            DataConfirm::ClearJournal => {
                if !self.demo && crate::journal::clear() {
                    self.journal_entries.clear();
                    self.journal_bytes = 0;
                    self.journal_loaded = true;
                    self.journal_result = Some(Ok(text(self.lang, "Журнал очищен").to_string()));
                } else {
                    self.journal_result = Some(Err(
                        text(self.lang, "Не удалось очистить журнал").to_string()
                    ));
                }
                false
            }
            DataConfirm::Import { path } => {
                if !self.persist {
                    return false;
                }
                let outcome = match crate::config::settings_path() {
                    Some(active) => crate::config::import_settings_file(&active, &path),
                    None => Err(text(self.lang, "Путь настроек недоступен").to_string()),
                };
                match outcome {
                    Ok(config) => {
                        let zoom_changed = self.apply_reloaded_config(config);
                        self.exported_path = None;
                        self.data_result =
                            Some(Ok(text(self.lang, "Настройки импортированы").to_string()));
                        zoom_changed
                    }
                    Err(err) => {
                        self.data_result = Some(Err(self.data_error(&err)));
                        false
                    }
                }
            }
            DataConfirm::Reset => {
                if !self.persist {
                    return false;
                }
                let outcome = match crate::config::settings_path() {
                    Some(active) => crate::config::reset_settings_file(&active),
                    None => Err(text(self.lang, "Путь настроек недоступен").to_string()),
                };
                match outcome {
                    Ok(config) => {
                        let zoom_changed = self.apply_reloaded_config(config);
                        self.exported_path = None;
                        self.data_result =
                            Some(Ok(text(self.lang, "Настройки сброшены").to_string()));
                        zoom_changed
                    }
                    Err(err) => {
                        self.data_result = Some(Err(self.data_error(&err)));
                        false
                    }
                }
            }
        }
    }

    pub(crate) fn save_browser_editor(&mut self, editor: &BrowserEditor) {
        let (exe_part, mut args) = split_custom_command(&editor.command);
        args.extend(tokenize(editor.args.trim()));
        let entry = CustomEntry {
            name: editor.name.trim().to_string(),
            command: exe_part.trim().to_string(),
            args,
        };
        match &editor.editing {
            Some(norm) => {
                if let Some(slot) = self
                    .config
                    .custom
                    .iter_mut()
                    .find(|c| crate::config::custom_norm(&c.command) == *norm)
                {
                    *slot = entry;
                }
            }
            None => self.config.custom.push(entry),
        }
        self.rebuild_rows();
        self.record_and_save_order();
    }

    pub(crate) fn validate_browser_editor(
        &self,
        editor: &BrowserEditor,
    ) -> Option<crate::settings_data::BrowserEditorError> {
        use crate::settings_data::BrowserEditorError;
        let command = editor.command.trim();
        if split_custom_command(command).0.trim().is_empty() {
            return Some(BrowserEditorError::EmptyCommand);
        }
        let norm = crate::config::custom_norm(command);
        let self_norm = editor.editing.as_deref();
        let dup = self
            .rows
            .iter()
            .any(|r| normalize_exe(&r.browser.exe) == norm && Some(norm.as_str()) != self_norm);
        if dup {
            return Some(BrowserEditorError::Duplicate);
        }
        None
    }

    pub(crate) fn rule_target_label(&self, rule: &Rule) -> String {
        if let Some(protocol) = &rule.protocol {
            return match crate::url_rewrite::preset_for_prefix(protocol) {
                Some(preset) => format!("{} ({})", preset.name, protocol),
                None => protocol.clone(),
            };
        }
        self.target_label(&rule.target, rule.profile.as_ref())
    }

    /// Одно описание для строки и предварительного результата в редакторе.
    /// У запрета в файле остаётся браузер, но он не запускается.
    pub(crate) fn rule_summary(&self, rule: &Rule) -> (&'static str, Option<String>) {
        use crate::rules::RuleAction;
        let action = match rule.action {
            RuleAction::Open => text(self.lang, "Открыть сразу"),
            RuleAction::ShowPicker => text(self.lang, "Показать выбор"),
            RuleAction::DoNothing => return (text(self.lang, "Не открывать"), None),
        };
        let mut label = self.rule_target_label(rule);
        if rule.app_window && rule.protocol.is_none() {
            label.push_str(&format!(" · {}", text(self.lang, "окно приложения")));
        }
        (action, Some(label))
    }

    pub(crate) fn target_label(
        &self,
        target: &str,
        profile: Option<&crate::rules::ProfileRef>,
    ) -> String {
        let browser_name = self
            .find_row(target)
            .map(|b| b.name.clone())
            .unwrap_or_else(|| exe_stem(target));
        crate::data::destination_label(
            self.lang,
            &browser_name,
            self.discovered.get(target),
            profile,
            self.config.profiles_for(target),
        )
    }

    pub(crate) fn rule_editor_for(&self, i: usize) -> Option<RuleEditor> {
        let rule = self.config.rules.get(i)?;
        let choice = self
            .rows
            .iter()
            .position(|r| normalize_exe(&r.browser.exe) == rule.target)
            .map_or(0, |pos| pos + 1);
        let (mut profile_choice, mut container_choice) = (0usize, 0usize);
        if let Some(pr) = &rule.profile {
            let disc = self.discovered.get(&rule.target);
            // У Firefox единственный профиль тоже есть в списке редактора.
            // Явный выбор остаётся явным, даже если сейчас он единственный.
            profile_choice = disc
                .and_then(|d| d.profiles.iter().position(|p| p.id == pr.profile))
                .map_or(MISSING_CHOICE, |pos| pos + 1);
            if let Some(cid) = &pr.container {
                container_choice = disc
                    .and_then(|d| {
                        d.containers_of(&pr.profile)
                            .iter()
                            .position(|c| &c.id == cid)
                    })
                    .map_or(MISSING_CHOICE, |pos| pos + 1);
            }
        }
        let target_kind = target_kind_for_protocol(rule.protocol.as_deref());
        Some(RuleEditor {
            pattern: rule.pattern.clone(),
            source_exe: rule.source_exe.clone().unwrap_or_default(),
            choice,
            profile_choice,
            container_choice,
            action: rule.action,
            app_window: rule.app_window,
            target_kind,
            protocol_custom: rule.protocol.clone().unwrap_or_default(),
            rewrite_find: rule
                .rewrite
                .as_ref()
                .map_or_else(String::new, |rw| rw.find.clone()),
            rewrite_replace: rule
                .rewrite
                .as_ref()
                .map_or_else(String::new, |rw| rw.replace.clone()),
            rewrite_test: crate::url_rewrite::PROTOCOL_PRESETS
                .get(target_kind.wrapping_sub(1))
                .filter(|_| target_kind > 0)
                .map_or("https://example.com/old".to_string(), |preset| {
                    preset.example.to_string()
                }),
            last_target_kind: target_kind,
            last_browser: rule.target.clone(),
            editing: Some(i),
        })
    }

    pub(crate) fn draft_rule(&self, editor: &RuleEditor) -> Option<Rule> {
        let browser_target =
            editor.target_kind == 0 || editor.action == crate::rules::RuleAction::DoNothing;
        let row = if browser_target && editor.choice > 0 {
            self.rows.get(editor.choice - 1)
        } else {
            None
        };
        if browser_target && row.is_none() {
            return None;
        }
        let disc = row.and_then(|r| self.discovered.get(&normalize_exe(&r.browser.exe)));
        let container_profile_id = if editor.profile_choice > 0 {
            disc.and_then(|d| d.profiles.get(editor.profile_choice - 1))
                .map(|pr| pr.id.as_str())
        } else {
            disc.and_then(|d| d.single_profile.as_deref())
        };
        let (protocol, rewrite) = editor_rule_stage(
            editor.action,
            (editor.target_kind > 0).then_some(editor.protocol_custom.as_str()),
            &editor.rewrite_find,
            &editor.rewrite_replace,
        );
        let action = editor_rule_action(editor.action, protocol.is_some());
        let (target, profile_ref, app_window) = match row {
            Some(row) => (
                normalize_exe(&row.browser.exe),
                if editor.profile_choice == MISSING_CHOICE
                    || editor.container_choice == MISSING_CHOICE
                {
                    // Правка шаблона не должна незаметно перенаправлять
                    // правило из отсутствующего профиля в обычное окно.
                    editor
                        .editing
                        .and_then(|i| self.config.rules.get(i))
                        .filter(|r| r.target == normalize_exe(&row.browser.exe))
                        .and_then(|r| r.profile.clone())
                } else {
                    rule_editor_profile_ref(
                        disc,
                        container_profile_id,
                        editor.profile_choice,
                        editor.container_choice,
                    )
                },
                rule_editor_app_window(
                    editor.app_window,
                    editor.action,
                    crate::profiles::app_window_supported(&row.browser.exe, row.custom),
                ),
            ),
            None => (String::new(), None, false),
        };
        Some(Rule {
            pattern: normalize_pattern_text(&editor.pattern),
            target,
            enabled: match editor.editing {
                Some(i) => self.config.rules.get(i).is_none_or(|r| r.enabled),
                None => true,
            },
            profile: profile_ref,
            action,
            source_exe: crate::source_app::clean_source_exe(&editor.source_exe),
            app_window,
            rewrite,
            protocol,
        })
    }

    pub(crate) fn save_rule_editor(&mut self, editor: &RuleEditor) {
        let Some(rule) = self.draft_rule(editor) else {
            return;
        };
        match editor.editing {
            Some(i) => {
                if let Some(slot) = self.config.rules.get_mut(i) {
                    *slot = rule;
                }
            }
            None => self.config.rules.push(rule),
        }
        self.save();
    }
}

impl SettingsState {
    pub(crate) fn apply_action(&mut self, action: RowAction) {
        match action {
            RowAction::MoveUp(i) => {
                if i > 0 && i < self.rows.len() {
                    self.rows.swap(i - 1, i);
                    self.record_and_save_order();
                }
            }
            RowAction::MoveDown(i) => {
                if i + 1 < self.rows.len() {
                    self.rows.swap(i, i + 1);
                    self.record_and_save_order();
                }
            }
            RowAction::ToggleHidden(i) => {
                if let Some(row) = self.rows.get(i) {
                    let norm = normalize_exe(&row.browser.exe);
                    let now = self.config.is_hidden(&norm);
                    self.config.set_hidden(&norm, !now);
                    self.save();
                }
            }
            RowAction::EditCustom(i) => {
                if let Some(row) = self.rows.get(i) {
                    let norm = normalize_exe(&row.browser.exe);
                    if let Some(entry) = self
                        .config
                        .custom
                        .iter()
                        .find(|c| crate::config::custom_norm(&c.command) == norm)
                    {
                        self.browser_editor = Some(BrowserEditor {
                            name: entry.name.clone(),
                            command: entry.command.clone(),
                            args: join_args(&entry.args),
                            editing: Some(norm),
                        });
                    }
                }
            }
            RowAction::DeleteBrowser(i) => {
                if let Some(row) = self.rows.get(i) {
                    let norm = normalize_exe(&row.browser.exe);
                    self.delete_confirm = Some(DeleteKind::Browser {
                        name: row.browser.name.clone(),
                        exe: row.browser.exe.clone(),
                        custom: row.custom,
                        norm,
                    });
                }
            }
            RowAction::OpenBrowserProfiles(norm) => {
                if self.demo {
                    return;
                }
                let Some(row) = self
                    .rows
                    .iter()
                    .find(|r| normalize_exe(&r.browser.exe) == norm)
                else {
                    return;
                };
                let Some(url) = crate::profiles::profile_manager_url(&row.browser.exe) else {
                    return;
                };
                if let Err(err) = crate::browsers::prepare_choice(
                    &row.browser,
                    url,
                    &[],
                    None,
                    row.custom,
                    &crate::browsers::current_env(),
                )
                .spawn()
                {
                    eprintln!("switcheroo-gpui: open profiles page failed: {err}");
                }
            }
            RowAction::AddBrowser => {
                self.browser_editor = Some(BrowserEditor {
                    name: String::new(),
                    command: String::new(),
                    args: String::new(),
                    editing: None,
                });
            }
            RowAction::Refresh => {
                let browsers = crate::config::rescan(self.found_now(), &mut self.config);
                self.discovered = if self.demo {
                    crate::data::demo_discovered()
                } else {
                    let custom_norms: std::collections::HashSet<String> = self
                        .config
                        .custom
                        .iter()
                        .map(|c| crate::config::custom_norm(&c.command))
                        .collect();
                    browsers
                        .iter()
                        .map(|b| {
                            let norm = normalize_exe(&b.exe);
                            let disc = if custom_norms.contains(&norm) {
                                crate::profiles::Discovered::default()
                            } else {
                                crate::profiles::discover(b)
                            };
                            (norm, disc)
                        })
                        .collect()
                };
                crate::config::prune_profile_prefs(&mut self.config, &self.discovered);
                self.rows = Self::rows_from_effective(browsers, &self.config);
                self.save();
            }
            RowAction::ToggleBrowserProfiles(norm) => {
                if !self.expanded_browsers.remove(&norm) {
                    self.expanded_browsers.insert(norm);
                }
            }
            RowAction::SetDefaultProfile(norm, id) => {
                self.config.profiles_for_mut(&norm).default = Some(id);
                self.save();
            }
            RowAction::ToggleProfileHidden(norm, id) => {
                let prefs = self.config.profiles_for_mut(&norm);
                if prefs.hidden.contains(&id) {
                    prefs.hidden.retain(|x| *x != id);
                } else {
                    prefs.hidden.push(id);
                }
                self.save();
            }
            RowAction::SetDefaultContainer(norm, profile, container) => {
                let prefs = self.config.profiles_for_mut(&norm);
                prefs.default_containers.retain(|(p, _)| p != &profile);
                prefs.default_containers.push((profile, container));
                self.save();
            }
            RowAction::ToggleContainerHidden(norm, profile, container) => {
                let prefs = self.config.profiles_for_mut(&norm);
                let key = (profile, container);
                if prefs.hidden_containers.contains(&key) {
                    prefs.hidden_containers.retain(|x| *x != key);
                } else {
                    prefs.hidden_containers.push(key);
                }
                self.save();
            }
            RowAction::Register => {
                if self.demo {
                    self.register_result = Some(Err(demo_text(self.lang)));
                } else {
                    self.register_result = Some(match std::env::current_exe() {
                        Ok(exe) => crate::registry::register(&exe).map_err(|e| e.to_string()),
                        Err(err) => Err(err.to_string()),
                    });
                    self.refresh_system_diag();
                }
            }
            RowAction::DefaultBrowser => {
                #[cfg(windows)]
                {
                    let _ = std::process::Command::new("explorer.exe")
                        .arg("ms-settings:defaultapps")
                        .spawn();
                }
                // Вернётся фокус из Параметров — `logic` перечитает выбор.
                self.refresh_system_diag();
            }
            RowAction::AddRule => {
                self.rule_editor = Some(RuleEditor {
                    pattern: String::new(),
                    source_exe: String::new(),
                    choice: 0,
                    profile_choice: 0,
                    container_choice: 0,
                    action: crate::rules::RuleAction::Open,
                    app_window: false,
                    target_kind: 0,
                    protocol_custom: String::new(),
                    rewrite_find: String::new(),
                    rewrite_replace: String::new(),
                    rewrite_test: "https://example.com/old".to_string(),
                    last_target_kind: 0,
                    last_browser: String::new(),
                    editing: None,
                });
            }
            RowAction::EditRule(i) => {
                self.rule_editor = self.rule_editor_for(i);
            }
            RowAction::DeleteRule(i) => {
                if let Some(rule) = self.config.rules.get(i) {
                    self.delete_confirm = Some(DeleteKind::Rule {
                        index: i,
                        pattern: rule.pattern.clone(),
                    });
                }
            }
            RowAction::ToggleRule(i) => {
                if let Some(rule) = self.config.rules.get_mut(i) {
                    rule.enabled = !rule.enabled;
                    self.save();
                }
            }
            RowAction::MoveRuleUp(i) => {
                if crate::config::move_rule_up(&mut self.config.rules, i) {
                    self.save();
                }
            }
            RowAction::MoveRuleDown(i) => {
                if crate::config::move_rule_down(&mut self.config.rules, i) {
                    self.save();
                }
            }
            RowAction::ToggleFileRule(i) => {
                if let Some(rule) = self.config.file_rules.get_mut(i) {
                    rule.enabled = !rule.enabled;
                    self.save();
                }
            }
            RowAction::DeleteFileRule(i) => {
                if let Some(rule) = self.config.file_rules.get(i) {
                    self.delete_confirm = Some(DeleteKind::FileRule {
                        index: i,
                        folder: rule.folder.clone(),
                    });
                }
            }
        }
    }
}

impl SettingsState {
    pub(crate) fn test_explanation(&self) -> TestExplanation {
        let lang = self.lang;
        let url = match normalize_test_url(&self.test_url) {
            Err(TestUrlError::Empty) => {
                return TestExplanation {
                    summary: text(lang, "Введите адрес").to_string(),
                    details: Vec::new(),
                };
            }
            Err(TestUrlError::Invalid) => {
                return TestExplanation {
                    summary: text(lang, "Неверный адрес").to_string(),
                    details: Vec::new(),
                };
            }
            Ok(url) => url,
        };
        let prepared = Prepared::prepare(
            &url,
            &self.config,
            Some(self.test_source_exe.clone()),
            false,
        );
        // Общий расчёт с ничьей (`rules::check_url_source` поверх
        // `resolution_for_url_source`/`ranked_rules_*` — та же точка входа,
        // что у окна выбора): строка итога — единое решение ядра
        // (`no_match::decide_resolution` поверх того же `check.resolution`:
        // спрашивающая ничья прежней строкой #12, выключенная — прежний
        // победитель по порядку, без правила — запасная настройка #10);
        // подробности ниже — вердикты того же расчёта.
        let check = crate::rules::check_url_source(
            &prepared.cleaned.url,
            &self.config.rules,
            prepared.source_exe.as_deref(),
        );
        // Проверка решает тем же ядром, что живой вход и IPC: кандидаты —
        // строки настроек (полный список без удалённых), видимость — по
        // скрытости в picker, запущенность — снимок в поле выше.
        let full: Vec<Browser> = self.rows.iter().map(|r| r.browser.clone()).collect();
        let visible_norms: std::collections::HashSet<String> = self
            .rows
            .iter()
            .map(|r| normalize_exe(&r.browser.exe))
            .filter(|norm| !self.config.is_hidden(norm))
            .collect();
        let candidates =
            crate::no_match::candidates_from(&full, &visible_norms, &self.test_running_names);
        let decision = crate::no_match::decide_resolution(
            &check.resolution,
            self.config.ask_on_rule_tie,
            false,
            self.config.no_match,
            self.config.no_match_fallback.as_ref(),
            &candidates,
            |target: &str, profile: Option<&crate::rules::ProfileRef>| {
                let disc = self.discovered.get(target).cloned().unwrap_or_default();
                let prefs = self.config.profiles_for(target).cloned();
                let synthetic = crate::rules::Rule {
                    pattern: String::new(),
                    target: target.to_string(),
                    enabled: true,
                    profile: profile.cloned(),
                    action: crate::rules::RuleAction::Open,
                    source_exe: None,
                    app_window: false,
                    rewrite: None,
                    protocol: None,
                };
                crate::profiles::resolve_rule(&synthetic, &disc, prefs.as_ref()).0
                    == crate::profiles::RuleResolve::Launch
            },
        );
        let hit = check.resolution.winner_rule();
        // Этап тестера — тот же единственный расчёт, что запуск (по
        // очищенному адресу, спрашивающая ничья пропускает): строка итога
        // обещает протокол/замену только по его неделимому итогу.
        let staged_hit = if crate::url_rewrite::stage_applies(
            self.config.ask_on_rule_tie,
            check.resolution.is_tie(),
        ) {
            hit.map(|rule| crate::rules::stage_for_rule(&prepared.cleaned.url, rule))
        } else {
            None
        };
        // Протокол без зарегистрированного обработчика живой маршрут в
        // окно выбора уводит (открытие отказывает до запуска) — строка
        // итога обещает то же, молча браузером адрес не запускается.
        let staged_protocol_unavailable = matches!(
            staged_hit,
            Some(crate::url_rewrite::StageOutcome::Protocol { .. })
        ) && hit.is_some_and(|rule| {
            rule.protocol
                .as_deref()
                .is_some_and(|prefix| !crate::url_rewrite::protocol_handler_registered(prefix))
        });
        let summary = match decision {
            crate::no_match::RouteDecision::Suppress => {
                // Совпадение есть всегда в этой ветке («Не открывать»).
                let pattern = hit.map_or("", |r| r.pattern.as_str());
                fill1(text(lang, "Не откроется — правило {}"), pattern)
            }
            crate::no_match::RouteDecision::Direct {
                target,
                profile,
                cause,
                app_window,
            } => {
                let label = self.target_label(&target, profile.as_ref());
                match cause {
                    crate::no_match::DirectCause::Rule => {
                        let pattern = hit.map_or("", |r| r.pattern.as_str());
                        // Этап решает итог раньше окна приложения: протокол
                        // открывается приложением, негодный этап уходит в
                        // окно выбора — как живой маршрут.
                        if staged_protocol_unavailable {
                            fill1(
                                text(
                                    lang,
                                    "Откроется: окно выбора — правило {}, приложение по протоколу недоступно",
                                ),
                                pattern,
                            )
                        } else if let Some(crate::url_rewrite::StageOutcome::Protocol { .. }) =
                            &staged_hit
                        {
                            let app_label = hit
                                .map_or_else(|| label.clone(), |rule| self.rule_target_label(rule));
                            fill2(
                                text(lang, "Откроется: приложение {} — правило {}"),
                                &app_label,
                                pattern,
                            )
                        } else if let Some(crate::url_rewrite::StageOutcome::Invalid { .. }) =
                            &staged_hit
                        {
                            fill1(
                                text(
                                    lang,
                                    "Откроется: окно выбора — правило {}, замена адреса не сработала",
                                ),
                                pattern,
                            )
                        } else {
                            // Окно приложения обещаем только поддерживаемой
                            // комбинации — как маршрутизация: известный браузер,
                            // не своя запись, без контейнера в профиле цели.
                            // Запасные причины сюда не попадают (`app_window`
                            // ядра у них всегда `false`).
                            let app_ok = app_window
                                && self.find_row(&target).is_some_and(|b| {
                                    crate::profiles::app_window_supported(
                                        &b.exe,
                                        self.config.custom.iter().any(|c| {
                                            crate::config::custom_norm(&c.command) == target
                                        }),
                                    )
                                })
                                && profile.as_ref().is_none_or(|pr| pr.container.is_none());
                            if app_ok {
                                fill2(
                                    text(
                                        lang,
                                        "Откроется: {} — правило {}, отдельным окном приложения",
                                    ),
                                    &label,
                                    pattern,
                                )
                            } else {
                                fill2(text(lang, "Откроется: {} — правило {}"), &label, pattern)
                            }
                        }
                    }
                    crate::no_match::DirectCause::OnlyRunningBrowser => fill1(
                        text(lang, "Откроется: {} — единственный запущенный браузер"),
                        &label,
                    ),
                    crate::no_match::DirectCause::FallbackBrowser => {
                        fill1(text(lang, "Откроется: {} — запасной браузер"), &label)
                    }
                }
            }
            crate::no_match::RouteDecision::Picker {
                preselect,
                reason,
                app_window,
            } => {
                use crate::no_match::PickerReason;
                match reason {
                    PickerReason::RuleBrowserUnavailable | PickerReason::RuleProfileUnavailable => {
                        let pattern = hit.map_or("", |r| r.pattern.as_str());
                        if staged_protocol_unavailable {
                            fill1(
                                text(
                                    lang,
                                    "Откроется: окно выбора — правило {}, приложение по протоколу недоступно",
                                ),
                                pattern,
                            )
                        } else if let Some(crate::url_rewrite::StageOutcome::Protocol { .. }) =
                            &staged_hit
                        {
                            // Протокол живому ядру браузерной цели не даёт;
                            // живой маршрут открывает его раньше ядра.
                            let app_label =
                                hit.map_or_else(String::new, |rule| self.rule_target_label(rule));
                            fill2(
                                text(lang, "Откроется: приложение {} — правило {}"),
                                &app_label,
                                pattern,
                            )
                        } else {
                            fill1(
                                text(
                                    lang,
                                    "Откроется: окно выбора — правило {}, браузер недоступен",
                                ),
                                pattern,
                            )
                        }
                    }
                    PickerReason::FallbackUnavailable
                    | PickerReason::FallbackProfileUnavailable => {
                        text(lang, "Откроется: окно выбора — запасной браузер недоступен")
                            .to_string()
                    }
                    PickerReason::FallbackNotSelected => {
                        text(lang, "Откроется: окно выбора — запасной браузер не выбран")
                            .to_string()
                    }
                    PickerReason::MultipleRunningBrowsers => text(
                        lang,
                        "Откроется: окно выбора — запущено несколько браузеров",
                    )
                    .to_string(),
                    PickerReason::NoRunningBrowser => {
                        text(lang, "Откроется: окно выбора — ни один браузер не запущен")
                            .to_string()
                    }
                    PickerReason::RuleTie => test_summary(
                        lang,
                        &check.resolution,
                        self.config.ask_on_rule_tie,
                        true,
                        "",
                    ),
                    PickerReason::Plain => {
                        // «Показать выбор» совпавшего правила — прежний текст
                        // с предвыбором; недоступный браузер правила — прежний
                        // отказ. Прочего Plain с совпадением не бывает.
                        match hit {
                            Some(rule) if rule.action == crate::rules::RuleAction::ShowPicker => {
                                match self.find_row(&rule.target) {
                                    Some(browser) if browser.exists => {
                                        let app_ok = app_window
                                            && crate::profiles::app_window_supported(
                                                &browser.exe,
                                                self.config.custom.iter().any(|c| {
                                                    crate::config::custom_norm(&c.command)
                                                        == rule.target
                                                }),
                                            )
                                            && rule
                                                .profile
                                                .as_ref()
                                                .is_none_or(|pr| pr.container.is_none());
                                        if app_ok {
                                            fill2(
                                                text(
                                                    lang,
                                                    "Откроется: окно выбора — правило {}, предвыбран {}, затем отдельным окном приложения",
                                                ),
                                                &rule.pattern,
                                                &self.rule_target_label(rule),
                                            )
                                        } else {
                                            fill2(
                                                text(
                                                    lang,
                                                    "Откроется: окно выбора — правило {}, предвыбран {}",
                                                ),
                                                &rule.pattern,
                                                &self.rule_target_label(rule),
                                            )
                                        }
                                    }
                                    _ if rule.protocol.is_some() => fill2(
                                        text(
                                            lang,
                                            "Откроется: окно выбора — правило {}, предвыбран {}",
                                        ),
                                        &rule.pattern,
                                        &self.rule_target_label(rule),
                                    ),
                                    _ => fill1(
                                        text(
                                            lang,
                                            "Откроется: окно выбора — правило {}, браузер недоступен",
                                        ),
                                        &rule.pattern,
                                    ),
                                }
                            }
                            _ => {
                                let _ = preselect;
                                text(lang, "Откроется: окно выбора").to_string()
                            }
                        }
                    }
                }
            }
        };
        let browser_available_for = |rule: &Rule| {
            // Протокольной цели браузер не нужен: недоступность браузера
            // у неё не ошибка, этап объясняет итог своими строками.
            rule.protocol.is_some()
                || self
                    .find_row(&rule.target)
                    .is_some_and(|browser| browser.exists)
        };
        let details = build_test_details(
            lang,
            &self.config,
            TestDetailInputs {
                raw_entered: self.test_url.trim(),
                prepared: &prepared,
                check: &check,
                test_source_given: prepared.source_exe.is_some(),
            },
            &|rule: &Rule| self.rule_target_label(rule),
            &browser_available_for,
        );
        TestExplanation { summary, details }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> SettingsState {
        SettingsState::demo(1, LangCfg::En, crate::config::ThemeCfg::Dark, None, false)
    }

    #[test]
    fn preview_uses_the_saved_target_without_mutating_the_rule() {
        let mut s = settings();
        let mut editor = s.rule_editor_for(0).unwrap();
        editor.profile_choice = 2;
        let draft = s.draft_rule(&editor).unwrap();
        assert_eq!(
            s.rule_summary(&draft).1.as_deref(),
            Some("Example Browser · Personal")
        );
        assert_eq!(
            s.rule_target_label(&s.config.rules[0]),
            "Example Browser · Work"
        );
        s.save_rule_editor(&editor);
        assert_eq!(s.rule_summary(&draft), s.rule_summary(&s.config.rules[0]));
    }

    #[test]
    fn default_target_tracks_the_configured_profile_and_container_without_pinning_them() {
        let mut s = settings();
        let mut editor = s.rule_editor_for(0).unwrap();
        editor.profile_choice = 0;
        let rule = s.draft_rule(&editor).unwrap();
        assert!(rule.profile.is_none());
        assert_eq!(s.rule_target_label(&rule), "Example Browser · Work");
        s.config.profiles_for_mut(&rule.target).default = None;
        assert_eq!(s.rule_target_label(&rule), "Example Browser");
        let norm = normalize_exe(&s.rows[1].browser.exe);
        let id = s.discovered[&norm].profiles[0].id.clone();
        let prefs = s.config.profiles_for_mut(&norm);
        prefs.default_containers.push((id.clone(), "1".into()));
        assert_eq!(s.target_label(&norm, None), "Demo Browser · Finance");
        s.config.profiles_for_mut(&norm).default = Some(id);
        assert_eq!(s.target_label(&norm, None), "Demo Browser · Main · Finance");
    }

    #[test]
    fn blocked_and_protocol_rules_do_not_advertise_a_browser_launch() {
        let s = settings();
        assert_eq!(s.rule_summary(&s.config.rules[1]), ("Do not open", None));
        let mut editor = s.rule_editor_for(0).unwrap();
        editor.target_kind = 1;
        editor.protocol_custom = "example:".into();
        let draft = s.draft_rule(&editor).unwrap();
        assert_eq!(
            s.rule_summary(&draft),
            ("Open directly", Some("example:".into()))
        );
        assert!(draft.profile.is_none());
    }

    #[test]
    fn move_actions_affect_the_requested_list_only() {
        let mut s = settings();
        let name = s.rows[0].browser.name.clone();
        let pattern = s.config.rules[0].pattern.clone();
        s.apply_action(RowAction::MoveDown(0));
        assert_eq!(s.rows[1].browser.name, name);
        assert_eq!(s.config.rules[0].pattern, pattern);
        s.apply_action(RowAction::MoveRuleDown(0));
        assert_eq!(s.config.rules[1].pattern, pattern);
        assert_eq!(s.rows[1].browser.name, name);
    }

    #[test]
    fn editing_a_rule_keeps_an_explicit_single_firefox_profile() {
        let mut s = settings();
        let target = normalize_exe(&s.rows[1].browser.exe);
        let disc = s.discovered.get_mut(&target).unwrap();
        disc.profiles.truncate(1);
        let id = disc.profiles[0].id.clone();
        disc.single_profile = Some(id.clone());
        s.config.rules[0].target = target;
        for container in [None, Some("1".to_string())] {
            let original = crate::rules::ProfileRef {
                profile: id.clone(),
                container,
            };
            s.config.rules[0].profile = Some(original.clone());
            let mut editor = s.rule_editor_for(0).unwrap();
            assert_eq!(editor.profile_choice, 1);
            editor.pattern = "new.example.com".into();
            let draft = s.draft_rule(&editor).unwrap();
            assert_eq!(draft.profile.as_ref(), Some(&original));
            s.save_rule_editor(&editor);
            assert_eq!(s.config.rules[0].profile, Some(original));
        }
    }

    #[test]
    fn editing_pattern_keeps_a_missing_destination_until_explicitly_reset() {
        for (profile, container, message) in [
            ("missing", None, "Profile not found"),
            ("Default", Some("missing"), "Container not found"),
        ] {
            let mut s = settings();
            let original = crate::rules::ProfileRef {
                profile: profile.into(),
                container: container.map(str::to_string),
            };
            s.config.rules[0].profile = Some(original.clone());
            let mut e = s.rule_editor_for(0).unwrap();
            e.pattern = "new.example.com".into();
            assert!(
                s.rule_summary(&s.draft_rule(&e).unwrap())
                    .1
                    .unwrap()
                    .contains(message)
            );
            s.save_rule_editor(&e);
            assert_eq!(s.config.rules[0].profile, Some(original));
            e.profile_choice = 0;
            e.container_choice = 0;
            assert_eq!(s.draft_rule(&e).unwrap().profile, None);
        }
    }
}
