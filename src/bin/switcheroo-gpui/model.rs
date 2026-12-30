//! Состояние показа окна выбора GPUI-версии и перенесённая логика без
//! egui-типов: подготовка адреса, поиск/ничья/запоминание, высота окна,
//! демо-сцены и живой маршрут.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use crate::browsers::{Browser, current_env, normalize_exe};
use crate::config::{LangCfg, PickerDensity, PickerEmptyReason, Settings};
use crate::cursor_placement;
use crate::data::{
    self, DEMO_WRAPPED_LONG_URL, SHOT_SAVE_ERROR, UrlEditError, count_label, demo_browsers,
    demo_choices, demo_choices_collapsed, demo_discovered, demo_expanded_browsers,
    demo_expanded_profiles, demo_picker_config, empty_state_texts, filtered_indices,
    remember_visible, text, tie_demo_keys, tie_zone_height, visible_digit,
};
use crate::profiles::{self, Choice, ChoiceKind, Discovered};
use crate::rules;
use crate::running;
use crate::url_clean::CleanedUrl;

pub(crate) const WIDTH: f32 = 440.0;
pub(crate) const WIDTH_LARGE: f32 = 560.0;
pub(crate) const MAX_WINDOW_H: f32 = 720.0;
/// Высота клиентской шапки окон (базовые точки при 100 %): своя полоса
/// кита над содержимым (`WindowConfig.client_chrome`), единая константа
/// источника кита — здесь только имя. Все высоты в этой программе
/// считаются по СОДЕРЖИМОМУ (формула пикера, сохранённая высота
/// настроек 300..720); к запрашиваемому размеру окна шапка прибавляется
/// на границах создания/ресайза окна ([`window_h_with_titlebar`]).
pub(crate) const TITLEBAR_H: f32 = anvil_gpui::bootstrap::CLIENT_TITLEBAR_H;

/// Полная высота окна (базовые точки) по высоте содержимого: содержимое
/// плюс клиентская шапка. Единственная точка прибавления шапки к высоте.
pub(crate) fn window_h_with_titlebar(content_h: f32) -> f32 {
    content_h + TITLEBAR_H
}
pub(crate) const HEADER_H: f32 = 81.0;
pub(crate) const HEADER_H_SEARCH: f32 = 94.0;
pub(crate) const LIST_GAP_INNER: f32 = 2.0;
pub(crate) const LIST_GAP_GROUP: f32 = 1.0;
pub(crate) const PANEL_PAD: f32 = 6.0;
pub(crate) const REMEMBER_ZONE_H: f32 = 56.0;
pub(crate) const PREVIEW_ZONE_H: f32 = 24.0;
pub(crate) const REMEMBER_INFO_H: f32 = 44.0;
pub(crate) const WARNING_ZONE_H: f32 = 34.0;
pub(crate) const URL_EDIT_ERROR_H: f32 = 18.0;
pub(crate) const CLEANED_ZONE_H: f32 = 24.0;
pub(crate) const HINT_ZONE_H: f32 = 40.0;
pub(crate) const BOTTOM_MARGIN_H: f32 = 14.0;
pub(crate) const EMPTY_STATE_H: f32 = 135.0;
pub(crate) const EMPTY_BLOCK_H: f32 = 202.0;
pub(crate) const EMPTY_SEARCH_BLOCK_H: f32 = 146.0;

/// Сегмент списка: одиночная строка или строка браузера с раскрытой панелью
/// подстрок (профили/контейнеры) внутри неё.
#[derive(Debug, Clone)]
pub(crate) enum Segment {
    Single {
        idx: usize,
        digit: Option<usize>,
    },
    Panel {
        idx: usize,
        digit: Option<usize>,
        subs: Vec<(usize, Option<usize>)>,
    },
}
pub(crate) const VISIBLE_ROWS: usize = 6;
pub(crate) const TIE_ZONE_H: f32 = 24.0;
pub(crate) const TIE_LINE_MAX_CHARS: usize = 56;
pub(crate) const TIE_WRAP_CHARS: f32 = 48.0;
pub(crate) const TIE_WRAP_LINE_H: f32 = 16.0;
/// Внутри header (после верхнего поля 14): титул 38 + зазор 4 + слот.
pub(crate) const HEADER_INNER_H: f32 = HEADER_H - 14.0;
pub(crate) const HEADER_INNER_SEARCH_H: f32 = HEADER_H_SEARCH - 14.0;
pub(crate) const HEADER_EDIT_H: f32 = 38.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RowDensity {
    pub browser_h: f32,
    pub subrow_h: f32,
    pub icon_slot: f32,
    pub icon_box: f32,
    pub browser_name_size: f32,
    pub profile_name_size: f32,
}

pub(crate) const DENSITY_COMPACT: RowDensity = RowDensity {
    browser_h: 52.0,
    subrow_h: 44.0,
    icon_slot: 28.0,
    icon_box: 24.0,
    browser_name_size: 14.0,
    profile_name_size: 14.0,
};

pub(crate) const DENSITY_LARGE: RowDensity = RowDensity {
    browser_h: 80.0,
    subrow_h: 56.0,
    icon_slot: 44.0,
    icon_box: 38.0,
    browser_name_size: 18.0,
    profile_name_size: 16.0,
};

pub(crate) fn density_of(density: PickerDensity) -> RowDensity {
    match density {
        PickerDensity::Compact => DENSITY_COMPACT,
        PickerDensity::Large => DENSITY_LARGE,
    }
}

pub(crate) fn picker_width(density: PickerDensity) -> f32 {
    match density {
        PickerDensity::Compact => WIDTH,
        PickerDensity::Large => WIDTH_LARGE,
    }
}

/// Тема снимка/демо: светлая, тёмная или высокий контраст.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShotTheme {
    Light,
    Dark,
    Hc,
}

impl ShotTheme {
    pub(crate) fn parse(value: Option<&str>) -> ShotTheme {
        match value {
            Some("light") => ShotTheme::Light,
            Some("hc") => ShotTheme::Hc,
            _ => ShotTheme::Dark,
        }
    }

    pub(crate) fn theme_cfg(self) -> crate::config::ThemeCfg {
        match self {
            ShotTheme::Light => crate::config::ThemeCfg::Light,
            ShotTheme::Dark => crate::config::ThemeCfg::Dark,
            ShotTheme::Hc => crate::config::ThemeCfg::HighContrastSystem,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scene {
    List,
    Collapsed,
    Empty,
    EmptyHidden,
    SearchEmpty,
    Error,
    Search,
    Help,
    HelpSmall,
    HelpMin,
    SaveError,
    RememberWarning,
    UrlEdit,
    Cleaned,
    Wrapped,
    Tie,
    LocalFile,
    LongLink,
}

impl Scene {
    pub(crate) fn parse(s: &str) -> Scene {
        match s {
            "empty" => Scene::Empty,
            "empty-hidden" => Scene::EmptyHidden,
            "search-empty" => Scene::SearchEmpty,
            "error" => Scene::Error,
            "search" => Scene::Search,
            "collapsed" => Scene::Collapsed,
            "help" => Scene::Help,
            "help-small" => Scene::HelpSmall,
            "help-min" => Scene::HelpMin,
            "save-error" => Scene::SaveError,
            "remember-warning" => Scene::RememberWarning,
            "url-edit" => Scene::UrlEdit,
            "cleaned" => Scene::Cleaned,
            "wrapped" => Scene::Wrapped,
            "tie" => Scene::Tie,
            "local-file" => Scene::LocalFile,
            "long-link" => Scene::LongLink,
            _ => Scene::List,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Scene::List => "list",
            Scene::Collapsed => "collapsed",
            Scene::Empty => "empty",
            Scene::EmptyHidden => "empty-hidden",
            Scene::SearchEmpty => "search-empty",
            Scene::Error => "error",
            Scene::Search => "search",
            Scene::Help => "help",
            Scene::HelpSmall => "help-small",
            Scene::HelpMin => "help-min",
            Scene::SaveError => "save-error",
            Scene::RememberWarning => "remember-warning",
            Scene::UrlEdit => "url-edit",
            Scene::Cleaned => "cleaned",
            Scene::Wrapped => "wrapped",
            Scene::Tie => "tie",
            Scene::LocalFile => "local-file",
            Scene::LongLink => "long-link",
        }
    }
}

/// Подготовленный сырой адрес входа (обёртка → очистка) — перенос
/// `picker::PreparedUrl::prepare` без egui.
#[derive(Debug, Clone)]
pub(crate) struct Prepared {
    pub cleaned: CleanedUrl,
    pub wrapped: Option<crate::link_unwrap::Unwrapped>,
    pub wrapper_raw: String,
    pub open_wrapper: bool,
    pub source_exe: Option<String>,
    pub force_picker: bool,
    pub staged_launch: Option<String>,
    pub file: Option<crate::file_link::FileLink>,
}

impl Prepared {
    pub(crate) fn prepare(
        raw: &str,
        config: &Settings,
        source_exe: Option<String>,
        force_picker: bool,
    ) -> Self {
        let file = if config.local_files {
            let cwd = std::env::current_dir().ok();
            match crate::file_link::gate(raw, true, cwd.as_deref()) {
                crate::file_link::FileGate::Ready(link) => Some(link),
                _ => None,
            }
        } else {
            None
        };
        if let Some(link) = &file {
            let launch = link.launch_url.clone();
            return Prepared {
                cleaned: CleanedUrl {
                    url: launch.clone(),
                    original: launch.clone(),
                    removed: Vec::new(),
                    signed: false,
                },
                wrapped: None,
                wrapper_raw: launch,
                open_wrapper: false,
                source_exe: source_exe
                    .as_deref()
                    .and_then(crate::source_app::clean_source_exe),
                force_picker,
                staged_launch: None,
                file: Some(link.clone()),
            };
        }
        let resolved = crate::link_unwrap::ResolvedLink::resolve(
            raw,
            config.unwrap_known_links,
            config.open_safelinks_directly,
        );
        let cleaned =
            crate::url_clean::clean_if_enabled(&resolved.effective, config.clean_tracking);
        Prepared {
            cleaned,
            wrapped: resolved.wrapped,
            wrapper_raw: raw.to_string(),
            open_wrapper: resolved.open_original,
            source_exe: source_exe
                .as_deref()
                .and_then(crate::source_app::clean_source_exe),
            force_picker,
            staged_launch: None,
            file: None,
        }
    }

    pub(crate) fn wrapped_outlook(&self) -> bool {
        self.wrapped.as_ref().is_some_and(|w| w.contains_outlook())
    }

    /// Адрес запуска по политике показа (обёртка или очищенный настоящий).
    pub(crate) fn launch_url(&self) -> &str {
        if let Some(staged) = &self.staged_launch {
            staged
        } else if self.open_wrapper && self.wrapped.is_some() {
            &self.wrapper_raw
        } else {
            &self.cleaned.url
        }
    }
}

/// Цель правила с включённым окном приложения, предвыбранная в этом показе.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AppPreselectData {
    pub browser: usize,
    pub profile: Option<crate::rules::ProfileRef>,
}

impl AppPreselectData {
    pub(crate) fn matches(&self, choice: &Choice) -> bool {
        if choice.browser != self.browser {
            return false;
        }
        match &self.profile {
            None => choice.kind == ChoiceKind::Browser,
            Some(pr) => {
                choice.profile.as_deref() == Some(pr.profile.as_str())
                    && choice.container == pr.container
            }
        }
    }
}

/// Код выхода и ключ пояснения храним без перевода: язык может поменяться
/// в настройках, пока в окне остаётся прежняя ошибка.
#[derive(Debug, Clone)]
pub(crate) enum LaunchError {
    Message(&'static str),
    System(String),
    EarlyExit(i32),
}

impl LaunchError {
    pub(crate) fn message(&self, lang: LangCfg) -> String {
        match self {
            Self::Message(key) => data::tr_key(lang, key).to_string(),
            Self::System(message) => message.clone(),
            Self::EarlyExit(code) => {
                data::tr_key(lang, "Завершился с кодом ошибки {}.").replace("{}", &code.to_string())
            }
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct PickerState {
    pub demo: bool,
    pub screenshot: Option<PathBuf>,
    pub demo_fixed_h: Option<f32>,
    pub zoom: f32,
    pub theme_override: Option<ShotTheme>,
    pub config: Settings,
    pub lang: LangCfg,
    pub url: String,
    pub original_url: Option<String>,
    pub removed_params: Vec<String>,
    pub use_original: bool,
    pub wrapper_url: Option<String>,
    pub wrapped_outlook: bool,
    pub open_wrapper: bool,
    pub staged_launch: Option<String>,
    pub source_exe: Option<String>,
    pub force_picker: bool,
    pub file_link: Option<crate::file_link::FileLink>,
    pub browsers: Vec<Browser>,
    pub choices: Vec<Choice>,
    pub discovered: HashMap<String, Discovered>,
    pub selected: usize,
    pub running: Vec<bool>,
    pub remember: bool,
    pub remember_info: bool,
    pub remember_visible_flag: bool,
    pub expanded_browsers: HashSet<String>,
    pub expanded_profiles: HashSet<String>,
    pub error: Option<(String, LaunchError)>,
    pub error_retry_privacy: bool,
    pub save_error: Option<String>,
    pub launched: bool,
    pub editing_url: bool,
    pub url_edit_text: String,
    pub url_edit_error: Option<UrlEditError>,
    pub search_query: String,
    pub search_active: bool,
    pub help_open: bool,
    pub mru: crate::mru::MruState,
    pub mru_active: bool,
    pub empty_reason: Option<PickerEmptyReason>,
    pub tie_targets: Vec<data::TieTarget>,
    pub tie_show_all: bool,
    pub pinned: bool,
    pub favicon_seed: bool,
    pub app_preselect: Option<AppPreselectData>,
    pub app_privacy_declined: Option<Choice>,
    /// Источник входа этого показа (журнал выбора в пикере: cli/ipc/settings/clipboard).
    pub journal_origin: crate::journal::Source,
    /// Зона баннера обновления вверху окна выбора (базовые точки): 0 — баннера
    /// нет; считает PickerView по состоянию `anvil-update`
    /// (`updates_gpui::picker_banner_zone_height`), desired_height прибавляет
    /// её к высоте окна, и живой `resize_to_fit_height` в рендере применяет.
    pub update_banner_zone_h: f32,
}

impl PickerState {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn live(
        prepared: Prepared,
        browsers: Vec<Browser>,
        config: Settings,
        selected_browser: usize,
        preselect: Option<Choice>,
        empty_reason: Option<PickerEmptyReason>,
        app_preselect: Option<AppPreselectData>,
        journal_origin: crate::journal::Source,
    ) -> PickerState {
        let lang = config.language;
        let Prepared {
            cleaned,
            wrapped,
            wrapper_raw,
            open_wrapper,
            source_exe,
            force_picker,
            staged_launch,
            file,
        } = prepared;
        let url = cleaned.url.clone();
        let original_url = cleaned.changed().then(|| cleaned.original.clone());
        let removed_params = cleaned.removed.clone();
        let wrapped_outlook = wrapped.as_ref().is_some_and(|w| w.contains_outlook());
        let wrapper_url = wrapped.is_some().then_some(wrapper_raw);
        let remember_visible_flag = remember_visible(&url, browsers.len());
        let custom_norms: HashSet<String> = config
            .custom
            .iter()
            .map(|c| crate::config::custom_norm(&c.command))
            .collect();
        let discovered: HashMap<String, Discovered> = browsers
            .iter()
            .map(|b| {
                let norm = normalize_exe(&b.exe);
                let disc = if custom_norms.contains(&norm) {
                    Discovered::default()
                } else {
                    profiles::discover(b)
                };
                (norm, disc)
            })
            .collect();
        let tie_targets = data::tie_target_keys(&browsers, &config, &url, source_exe.as_deref());
        let mru = crate::mru::MruState::load();
        let mru_entry = if preselect.is_none() && tie_targets.is_empty() {
            mru.entry_for_host(&rules::host_of(&url)).cloned()
        } else {
            None
        };
        let mru_active = mru_entry.is_some();
        let (mut expanded_browsers, mut expanded_profiles) =
            data::preselect_expansions(&browsers, preselect.as_ref());
        for key in &tie_targets {
            if let (Some(pid), Some(browser)) = (&key.profile, browsers.get(key.browser)) {
                let norm = normalize_exe(&browser.exe);
                expanded_browsers.insert(norm.clone());
                if key.container.is_some() {
                    expanded_profiles.insert(format!("{norm}|{pid}"));
                }
            }
        }
        if let Some(synth) = mru_entry
            .as_ref()
            .and_then(|entry| crate::mru::synthetic_choice(entry, &browsers))
        {
            let (extra_browsers, extra_profiles) =
                data::preselect_expansions(&browsers, Some(&synth));
            expanded_browsers.extend(extra_browsers);
            expanded_profiles.extend(extra_profiles);
        }
        let built = profiles::build_choices(
            &browsers,
            &discovered,
            &config,
            &expanded_browsers,
            &expanded_profiles,
        );
        let (choices, mru_selected) = match &mru_entry {
            Some(entry) => crate::mru::reorder_for_mru(&built, &browsers, entry),
            None => (built, None),
        };
        let selected = preselect
            .as_ref()
            .and_then(|want| {
                choices.iter().position(|c| {
                    c.browser == want.browser
                        && c.kind == want.kind
                        && c.profile == want.profile
                        && c.container == want.container
                })
            })
            .or(mru_selected)
            .unwrap_or_else(|| {
                choices
                    .iter()
                    .position(|c| c.browser == selected_browser && c.kind == ChoiceKind::Browser)
                    .unwrap_or(0)
            });
        let selected = if tie_targets.is_empty()
            || choices
                .get(selected)
                .is_some_and(|c| tie_targets.iter().any(|key| key.matches(c)))
        {
            selected
        } else {
            choices
                .iter()
                .position(|c| tie_targets.iter().any(|key| key.matches(c)))
                .unwrap_or(selected)
        };
        let running_names = running::snapshot_running_names();
        let running = running::running_flags(
            &browsers.iter().map(|b| b.exe.clone()).collect::<Vec<_>>(),
            &running_names,
        );
        PickerState {
            demo: false,
            screenshot: None,
            demo_fixed_h: None,
            zoom: f32::from(config.font_scale_pct()) / 100.0,
            theme_override: None,
            config,
            lang,
            url_edit_text: url.clone(),
            url,
            original_url,
            removed_params,
            use_original: false,
            wrapper_url,
            wrapped_outlook,
            open_wrapper,
            staged_launch,
            source_exe,
            force_picker,
            file_link: file,
            browsers,
            choices,
            discovered,
            selected,
            running,
            remember: false,
            remember_info: false,
            remember_visible_flag,
            expanded_browsers,
            expanded_profiles,
            error: None,
            error_retry_privacy: false,
            save_error: None,
            launched: false,
            editing_url: false,
            url_edit_error: None,
            search_query: String::new(),
            search_active: false,
            help_open: false,
            mru,
            mru_active,
            empty_reason,
            tie_targets,
            tie_show_all: false,
            // Окно создаётся поверх всех (always_on_top в main.rs) — флаг
            // стартует синхронизированным, первое F1 сразу снимает topmost.
            pinned: true,
            favicon_seed: false,
            app_preselect,
            app_privacy_declined: None,
            journal_origin,
            update_banner_zone_h: 0.0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn demo(
        scene: Scene,
        theme: ShotTheme,
        lang: LangCfg,
        density_cfg: PickerDensity,
        scale: f32,
        remember_flag: bool,
        favicon_flag: bool,
    ) -> PickerState {
        let demo_url = "https://example.com/some/long/path?query=1";
        let mut config = demo_picker_config();
        config.theme = theme.theme_cfg();
        config.language = lang;
        config.picker_density = density_cfg;
        if matches!(scene, Scene::Cleaned | Scene::Wrapped) {
            config.clean_tracking = true;
        }
        let mut browsers = demo_browsers();
        if matches!(scene, Scene::Empty | Scene::EmptyHidden) {
            browsers = Vec::new();
        }
        let discovered = demo_discovered();
        let (expanded_browsers, expanded_profiles) = if scene == Scene::Collapsed {
            (HashSet::new(), HashSet::new())
        } else {
            (demo_expanded_browsers(), demo_expanded_profiles())
        };
        let choices = profiles::build_choices(
            &browsers,
            &discovered,
            &config,
            &expanded_browsers,
            &expanded_profiles,
        );
        let remember_visible_flag = remember_visible(demo_url, browsers.len());
        let remember = remember_flag || matches!(scene, Scene::SaveError | Scene::RememberWarning);
        let mut url = demo_url.to_string();
        let mut original_url: Option<String> = None;
        let mut removed_params: Vec<String> = Vec::new();
        let mut wrapper_url: Option<String> = None;
        let mut wrapped_outlook = false;
        let mut open_wrapper = false;
        let staged_launch: Option<String> = None;
        let mut source_exe: Option<String> = None;
        let mut file_link = None;
        if scene == Scene::Cleaned {
            url = "https://example.com/some/long/path?id=42#section".to_string();
            original_url = Some(
                "https://example.com/some/long/path?utm_source=demo&fbclid=demo123&id=42#section"
                    .to_string(),
            );
            removed_params = vec!["utm_source".to_string(), "fbclid".to_string()];
        }
        if scene == Scene::Wrapped {
            source_exe = crate::source_app::clean_source_exe(r"C:\Tools\MailApp.exe");
            let prepared =
                Prepared::prepare(DEMO_WRAPPED_LONG_URL, &config, source_exe.clone(), false);
            url = prepared.cleaned.url.clone();
            original_url = prepared
                .cleaned
                .changed()
                .then(|| prepared.cleaned.original.clone());
            removed_params = prepared.cleaned.removed.clone();
            wrapper_url = prepared
                .wrapped
                .is_some()
                .then(|| prepared.wrapper_raw.clone());
            wrapped_outlook = prepared.wrapped_outlook();
            open_wrapper = prepared.open_wrapper;
        }
        if scene == Scene::LocalFile {
            let link = crate::file_link::parse_file_input(
                "file:///C:/Example%20Docs/reports/page.html",
                None,
            )
            .expect("demo local file parses");
            url = link.launch_url.clone();
            config.local_files = true;
            file_link = Some(link);
        }
        if scene == Scene::LongLink {
            url = "https://very-long-subdomain-for-picker.example.com/some/really/long/path/that/keeps/going/and/going?query=1&other=2#section".to_string();
        }
        if scene == Scene::RememberWarning {
            config.rules.push(rules::Rule {
                pattern: "=example.com".to_string(),
                target: normalize_exe(&demo_browsers()[1].exe),
                enabled: true,
                profile: None,
                action: rules::RuleAction::Open,
                source_exe: None,
                app_window: false,
                rewrite: None,
                protocol: None,
            });
        }
        let mut tie_targets = Vec::new();
        if scene == Scene::Tie {
            tie_targets = tie_demo_keys();
        }
        let error = if scene == Scene::Error {
            Some((
                "Example Browser".to_string(),
                LaunchError::System(
                    "The system cannot find the file specified. (os error 2)".into(),
                ),
            ))
        } else {
            None
        };
        let launched = scene == Scene::SaveError;
        let save_error = if scene == Scene::SaveError {
            Some(SHOT_SAVE_ERROR.to_string())
        } else {
            None
        };
        let empty_reason = match scene {
            Scene::Empty => Some(PickerEmptyReason::NoInstalled),
            Scene::EmptyHidden => Some(PickerEmptyReason::AllHiddenOrRemoved),
            _ => None,
        };
        let help_open = matches!(scene, Scene::Help | Scene::HelpSmall | Scene::HelpMin);
        let mut search_query = String::new();
        let mut search_active = false;
        let mut selected = 0usize;
        if scene == Scene::Search {
            search_query = "exa".to_string();
            search_active = true;
            let filtered = filtered_indices(&choices, &browsers, &discovered, "exa");
            if let Some(first) = filtered.first() {
                selected = *first;
            }
        }
        if scene == Scene::SearchEmpty {
            search_query = "zzz-no-match".to_string();
            search_active = true;
        }
        let mut editing_url = false;
        let mut url_edit_text = url.clone();
        let mut url_edit_error = None;
        if scene == Scene::UrlEdit {
            editing_url = true;
            url_edit_text = "edited.example/some/long/path?query=1".to_string();
            url_edit_error = Some(UrlEditError::Invalid);
        }
        if scene == Scene::Tie {
            let filtered = {
                let mut f = filtered_indices(&choices, &browsers, &discovered, "");
                f.retain(|&idx| tie_targets.iter().any(|key| key.matches(&choices[idx])));
                f
            };
            if let Some(first) = filtered.first() {
                selected = *first;
            }
        }
        let demo_fixed_h = match scene {
            Scene::HelpSmall => Some(240.0),
            Scene::HelpMin => Some(180.0),
            _ => None,
        };
        PickerState {
            demo: true,
            screenshot: None,
            demo_fixed_h,
            zoom: scale,
            theme_override: Some(theme),
            config,
            lang,
            url_edit_text,
            url,
            original_url,
            removed_params,
            use_original: false,
            wrapper_url,
            wrapped_outlook,
            open_wrapper,
            staged_launch,
            source_exe,
            force_picker: false,
            file_link,
            browsers,
            choices,
            discovered,
            selected,
            running: Vec::new(),
            remember,
            remember_info: false,
            remember_visible_flag,
            expanded_browsers,
            expanded_profiles,
            error,
            error_retry_privacy: false,
            save_error,
            launched,
            editing_url,
            url_edit_error,
            search_query,
            search_active,
            help_open,
            mru: crate::mru::MruState::default(),
            mru_active: false,
            empty_reason,
            tie_targets,
            tie_show_all: false,
            pinned: true,
            favicon_seed: favicon_flag,
            app_preselect: None,
            app_privacy_declined: None,
            journal_origin: crate::journal::Source::Cli,
            update_banner_zone_h: 0.0,
        }
    }

    pub(crate) fn rebuild_url(&self) -> String {
        self.wrapper_url
            .clone()
            .or_else(|| self.original_url.clone())
            .unwrap_or_else(|| self.url.clone())
    }

    pub(crate) fn app_intent_for(&self, choice: &Choice) -> bool {
        if self
            .app_preselect
            .as_ref()
            .is_some_and(|target| target.matches(choice))
        {
            return true;
        }
        self.tie_targets.iter().any(|target| {
            target.app_window
                && AppPreselectData {
                    browser: target.browser,
                    profile: target
                        .profile
                        .as_ref()
                        .map(|profile| crate::rules::ProfileRef {
                            profile: profile.clone(),
                            container: target.container.clone(),
                        }),
                }
                .matches(choice)
        })
    }

    pub(crate) fn effective_url(&self) -> &str {
        if self.use_original {
            self.original_url.as_deref().unwrap_or(&self.url)
        } else {
            &self.url
        }
    }

    pub(crate) fn launch_url(&self) -> &str {
        if let Some(staged) = &self.staged_launch {
            staged
        } else if self.open_wrapper {
            self.wrapper_url
                .as_deref()
                .unwrap_or_else(|| self.effective_url())
        } else {
            self.effective_url()
        }
    }

    pub(crate) fn toggle_open_wrapper(&mut self) {
        if self.staged_launch.is_some() {
            self.staged_launch = None;
            return;
        }
        if self.wrapper_url.is_some() {
            self.open_wrapper = !self.open_wrapper;
        }
    }

    pub(crate) fn open_mode_label(&self, lang: LangCfg) -> String {
        if self.staged_launch.is_some() {
            text(lang, "Адрес изменится по правилу").to_string()
        } else if !self.open_wrapper {
            text(lang, "Откроется напрямую").to_string()
        } else if self.wrapped_outlook {
            text(lang, "Откроется через Safe Links").to_string()
        } else {
            text(lang, "Откроется через оригинал").to_string()
        }
    }

    pub(crate) fn toggle_action_label(&self, lang: LangCfg) -> String {
        if self.staged_launch.is_some() {
            text(lang, "Открыть исходный адрес").to_string()
        } else if self.open_wrapper {
            text(lang, "Открыть напрямую").to_string()
        } else if self.wrapped_outlook {
            text(lang, "Открыть через Safe Links").to_string()
        } else {
            text(lang, "Открыть оригинал").to_string()
        }
    }

    /// Настройки уже применены. Обновляем список в исходном запросе без
    /// повторного автоматического запуска. Прежние индексы могли сдвинуться.
    pub(crate) fn refresh_destinations(&mut self, settings: &crate::settings_model::SettingsState) {
        let browsers: Vec<_> = settings
            .rows
            .iter()
            .filter(|r| !settings.config.is_hidden(&normalize_exe(&r.browser.exe)))
            .map(|r| r.browser.clone())
            .collect();
        if self.config == settings.config
            && self.browsers == browsers
            && self.discovered == settings.discovered
        {
            return;
        }
        let remap = |idx: usize| {
            let exe = normalize_exe(&self.browsers.get(idx)?.exe);
            browsers.iter().position(|b| normalize_exe(&b.exe) == exe)
        };
        let previous = self
            .choices
            .get(self.selected)
            .cloned()
            .and_then(|mut choice| {
                choice.browser = remap(choice.browser)?;
                Some(choice)
            });
        self.app_preselect = self.app_preselect.take().and_then(|mut target| {
            target.browser = remap(target.browser)?;
            Some(target)
        });
        self.app_privacy_declined = None;
        self.config = settings.config.clone();
        self.lang = settings.lang;
        self.zoom = settings.zoom();
        self.browsers = browsers;
        self.discovered = settings.discovered.clone();
        self.running = running::running_flags(
            &self
                .browsers
                .iter()
                .map(|b| b.exe.clone())
                .collect::<Vec<_>>(),
            &settings.test_running_names,
        );
        self.empty_reason = self.browsers.is_empty().then_some(
            if settings.rows.is_empty() && self.config.removed.is_empty() {
                PickerEmptyReason::NoInstalled
            } else {
                PickerEmptyReason::AllHiddenOrRemoved
            },
        );
        self.remember_visible_flag = remember_visible(&self.url, self.browsers.len());
        self.rebuild_choices();
        self.sync_tie_for_url(false);
        let retained = previous.and_then(|old| {
            self.choices.iter().position(|c| {
                c.browser == old.browser
                    && c.kind == old.kind
                    && (old.kind == ChoiceKind::Browser
                        || (c.profile == old.profile && c.container == old.container))
            })
        });
        self.selected = retained.unwrap_or(0);
        if retained.is_none() {
            self.error = None;
            self.error_retry_privacy = false;
            self.remember = false;
        }
        self.clamp_selected_to_filter();
    }

    pub(crate) fn rebuild_choices(&mut self) {
        self.choices = profiles::build_choices(
            &self.browsers,
            &self.discovered,
            &self.config,
            &self.expanded_browsers,
            &self.expanded_profiles,
        );
        if self.mru_active
            && let Some(entry) = self.mru.entry_for_host(&rules::host_of(&self.url)).cloned()
        {
            let (reordered, _) = crate::mru::reorder_for_mru(&self.choices, &self.browsers, &entry);
            self.choices = reordered;
        }
        if self.selected >= self.choices.len() {
            self.selected = self.choices.len().saturating_sub(1);
        }
        self.clamp_selected_to_filter();
    }

    pub(crate) fn start_url_edit(&mut self) {
        if self.editing_url || self.launched || self.file_link.is_some() {
            return;
        }
        self.editing_url = true;
        self.url_edit_text = self.effective_url().to_owned();
        self.url_edit_error = None;
        self.help_open = false;
        self.remember_info = false;
    }

    pub(crate) fn cancel_url_edit(&mut self) {
        self.editing_url = false;
        self.url_edit_error = None;
        self.url_edit_text = self.effective_url().to_owned();
    }

    pub(crate) fn commit_url_edit(&mut self) -> bool {
        if !self.editing_url {
            return true;
        }
        match data::validate_url_edit(&self.url_edit_text) {
            Err(err) => {
                self.url_edit_error = Some(err);
                false
            }
            Ok(new_url) => {
                self.url = new_url;
                self.original_url = None;
                self.removed_params.clear();
                self.use_original = false;
                self.staged_launch = None;
                self.wrapper_url = None;
                self.wrapped_outlook = false;
                self.open_wrapper = false;
                self.editing_url = false;
                self.url_edit_error = None;
                self.url_edit_text = self.url.clone();
                self.error = None;
                self.error_retry_privacy = false;
                self.remember = false;
                self.remember_visible_flag = remember_visible(&self.url, self.browsers.len());
                self.sync_mru_for_url();
                self.sync_tie_for_url(true);
                true
            }
        }
    }

    pub(crate) fn sync_mru_for_url(&mut self) {
        let before = self.choices.get(self.selected).cloned();
        let entry = self.mru.entry_for_host(&rules::host_of(&self.url)).cloned();
        self.mru_active = entry.is_some();
        if let Some(entry) = entry {
            if let Some(synth) = crate::mru::synthetic_choice(&entry, &self.browsers) {
                let (extra_browsers, extra_profiles) =
                    data::preselect_expansions(&self.browsers, Some(&synth));
                self.expanded_browsers.extend(extra_browsers);
                self.expanded_profiles.extend(extra_profiles);
            }
            self.rebuild_choices();
            let (_, selected) = crate::mru::reorder_for_mru(&self.choices, &self.browsers, &entry);
            if let Some(selected) = selected {
                self.selected = selected;
            }
            self.clamp_selected_to_filter();
        } else {
            self.rebuild_choices();
            if let Some(was) = before
                && let Some(pos) = self.choices.iter().position(|c| {
                    c.browser == was.browser
                        && c.kind == was.kind
                        && c.profile == was.profile
                        && c.container == was.container
                })
            {
                self.selected = pos;
            }
            self.clamp_selected_to_filter();
        }
    }

    pub(crate) fn sync_tie_for_url(&mut self, preselect_first: bool) {
        self.tie_targets = data::tie_target_keys(
            &self.browsers,
            &self.config,
            &self.url,
            self.source_exe.as_deref(),
        );
        self.tie_show_all = false;
        if self.tie_targets.is_empty() {
            self.clamp_selected_to_filter();
            return;
        }
        for key in self.tie_targets.clone() {
            if let (Some(pid), Some(browser)) =
                (key.profile.as_ref(), self.browsers.get(key.browser))
            {
                let norm = normalize_exe(&browser.exe);
                self.expanded_browsers.insert(norm.clone());
                if key.container.is_some() {
                    self.expanded_profiles.insert(format!("{norm}|{pid}"));
                }
            }
        }
        self.rebuild_choices();
        if preselect_first {
            if let Some(first) = self.filtered().first() {
                self.selected = *first;
            }
        } else {
            self.clamp_selected_to_filter();
        }
    }

    pub(crate) fn cleaned_indicator_visible(&self) -> bool {
        self.original_url.is_some() && !self.open_wrapper
    }

    pub(crate) fn search_visible(&self) -> bool {
        !self.browsers.is_empty() && (self.search_active || !self.search_query.is_empty())
    }

    pub(crate) fn filtered(&self) -> Vec<usize> {
        let found = filtered_indices(
            &self.choices,
            &self.browsers,
            &self.discovered,
            &self.search_query,
        );
        if self.tie_targets.is_empty() || self.tie_show_all {
            found
        } else {
            found
                .into_iter()
                .filter(|&idx| {
                    self.tie_targets
                        .iter()
                        .any(|key| key.matches(&self.choices[idx]))
                })
                .collect()
        }
    }

    pub(crate) fn tie_banner_visible(&self) -> bool {
        !self.tie_targets.is_empty() && !self.browsers.is_empty() && !self.editing_url
    }

    pub(crate) fn tie_banner_height(&self) -> f32 {
        let (explain, action, _tip) = data::tie_banner_texts(self.lang, self.tie_show_all);
        tie_zone_height(explain, action)
    }

    pub(crate) fn on_tie_toggle_clicked(&mut self) {
        self.tie_show_all = !self.tie_show_all;
        self.clamp_selected_to_filter();
    }

    pub(crate) fn clamp_selected_to_filter(&mut self) {
        let filtered = self.filtered();
        if !filtered.is_empty() && !filtered.contains(&self.selected) {
            self.selected = filtered[0];
        }
    }

    pub(crate) fn selection_visible(&self) -> bool {
        self.filtered().contains(&self.selected)
    }

    fn preview_visible(&self) -> bool {
        self.remember && self.remember_visible_flag && self.selection_visible()
    }

    pub(crate) fn remember_warning_text(&self) -> Option<String> {
        if !self.preview_visible() {
            return None;
        }
        if self.file_link.is_some() {
            return None;
        }
        let choice = self.choices.get(self.selected)?;
        let browser = self.browsers.get(choice.browser)?;
        let norm = normalize_exe(&browser.exe);
        let stored = self.remembered_profile(choice, &norm);
        let winner = crate::config::remember_competitor_for_url_source(
            &self.config,
            &self.url,
            &browser.exe,
            stored,
            self.source_exe.as_deref(),
        )?;
        let target_name = if winner.action == rules::RuleAction::DoNothing {
            crate::settings_data::text(self.lang, "Не открывать").to_string()
        } else if let Some(protocol) = &winner.protocol {
            protocol.clone()
        } else {
            let name = self
                .browsers
                .iter()
                .find(|b| normalize_exe(&b.exe) == winner.target)
                .map_or_else(
                    || crate::browsers::exe_stem(&winner.target),
                    |b| b.name.clone(),
                );
            data::destination_label(
                self.lang,
                &name,
                self.discovered.get(&winner.target),
                winner.profile.as_ref(),
                self.config.profiles_for(&winner.target),
            )
        };
        Some(
            text(self.lang, "Не применится — правило {} → {}")
                .replacen("{}", &winner.pattern, 1)
                .replacen("{}", &target_name, 1),
        )
    }

    pub(crate) fn choice_is_custom(&self, norm: &str) -> bool {
        self.config.is_custom(norm)
    }

    /// Вид маски по гейту приватного запуска: `(MaskKind, причина)`.
    pub(crate) fn privacy_mask(&self, choice: &Choice) -> (anvil_gpui::rows_ext::MaskKind, String) {
        use anvil_gpui::rows_ext::MaskKind;
        let Some(browser) = self.browsers.get(choice.browser) else {
            return (MaskKind::Dimmed, String::new());
        };
        let norm = normalize_exe(&browser.exe);
        let disc = self.discovered.get(&norm).cloned().unwrap_or_default();
        let is_custom = self.choice_is_custom(&norm);
        match profiles::privacy_gate(choice, &disc, &browser.exe, is_custom, true) {
            profiles::PrivacyGate::Allowed => (MaskKind::Active, String::new()),
            profiles::PrivacyGate::BlockedByContainer => (
                MaskKind::Dimmed,
                text(
                    self.lang,
                    "Приватно в контейнере не открывается: приватное окно не поддерживает контейнеры",
                )
                .to_string(),
            ),
            profiles::PrivacyGate::BlockedUnknownFlag => (
                MaskKind::Dimmed,
                text(
                    self.lang,
                    "Приватно не открывается: нет известного флага приватного запуска",
                )
                .to_string(),
            ),
        }
    }

    /// Сегменты списка по отфильтрованным индексам: браузер с раскрытой
    /// панелью подстрок становится одним сегментом, цифры идут по плоскому
    /// видимому порядку (1–9).
    pub(crate) fn build_segments(&self, filtered: &[usize]) -> Vec<Segment> {
        let mut out = Vec::new();
        let mut pos = 0usize;
        while pos < filtered.len() {
            let idx = filtered[pos];
            let c = &self.choices[idx];
            let digit = data::visible_digit(pos);
            if c.kind == ChoiceKind::Browser {
                let norm = normalize_exe(&self.browsers[c.browser].exe);
                let expanded = self.expanded_browsers.contains(&norm);
                let mut end = pos + 1;
                while end < filtered.len() {
                    let next = &self.choices[filtered[end]];
                    if next.kind == ChoiceKind::Browser || next.browser != c.browser {
                        break;
                    }
                    end += 1;
                }
                if expanded && end > pos + 1 {
                    let subs = (pos + 1..end)
                        .map(|p| (filtered[p], data::visible_digit(p)))
                        .collect();
                    out.push(Segment::Panel { idx, digit, subs });
                    pos = end;
                    continue;
                }
            }
            out.push(Segment::Single { idx, digit });
            pos += 1;
        }
        out
    }

    /// Высота зоны списка по первым 6 видимым строкам — та же арифметика,
    /// что у раскладки сегментов.
    pub(crate) fn list_zone_height(&self, filtered: &[usize]) -> f32 {
        if filtered.is_empty() {
            return EMPTY_STATE_H;
        }
        let density = density_of(self.config.picker_density);
        let segments = self.build_segments(filtered);
        let mut h = 0.0f32;
        let mut rows = 0usize;
        let mut first = true;
        for seg in &segments {
            match seg {
                Segment::Single { idx, .. } => {
                    if rows >= VISIBLE_ROWS {
                        break;
                    }
                    let is_browser = self.choices[*idx].kind == ChoiceKind::Browser;
                    if !first {
                        h += if is_browser {
                            LIST_GAP_GROUP
                        } else {
                            LIST_GAP_INNER
                        };
                    }
                    h += if is_browser {
                        density.browser_h
                    } else {
                        density.subrow_h
                    };
                    rows += 1;
                    first = false;
                }
                Segment::Panel { subs, .. } => {
                    if rows >= VISIBLE_ROWS {
                        break;
                    }
                    if !first {
                        h += LIST_GAP_GROUP;
                    }
                    // Строка браузера над панелью подстрок.
                    h += density.browser_h;
                    rows += 1;
                    if rows < VISIBLE_ROWS {
                        h += LIST_GAP_GROUP + PANEL_PAD;
                        let mut included = 0usize;
                        for (i, _) in subs.iter().enumerate() {
                            if rows >= VISIBLE_ROWS {
                                break;
                            }
                            if i > 0 {
                                h += LIST_GAP_INNER;
                            }
                            h += density.subrow_h;
                            rows += 1;
                            included += 1;
                        }
                        if included == subs.len() {
                            h += PANEL_PAD;
                        }
                    }
                    first = false;
                }
            }
        }
        h
    }

    pub(crate) fn error_block_height_now(&self) -> f32 {
        if let Some((name, error)) = &self.error {
            data::error_block_height(name, &error.message(self.lang))
        } else if let Some(message) = &self.save_error {
            data::save_error_block_height(message)
        } else {
            0.0
        }
    }

    /// Высота окна (базовые точки 100%) по содержимому — как формула picker.rs,
    /// плюс наши фактические высоты header/edit/remember.
    pub(crate) fn desired_height(&self) -> f32 {
        let mut h = if self.editing_url {
            14.0 + HEADER_EDIT_H
                + 4.0
                + 16.0
                + if self.url_edit_error.is_some() {
                    URL_EDIT_ERROR_H
                } else {
                    0.0
                }
        } else if self.search_visible() {
            HEADER_H_SEARCH
        } else {
            HEADER_H
        };
        // Баннер обновления — первым в содержимом, над шапкой: высота окна
        // растёт на его зону (потолок монитора применит window_plan/resize).
        h += self.update_banner_zone_h;
        if self.cleaned_indicator_visible() && !self.editing_url {
            h += CLEANED_ZONE_H;
        }
        if self.tie_banner_visible() {
            h += self.tie_banner_height();
        }
        if self.browsers.is_empty() {
            h += EMPTY_BLOCK_H;
        } else {
            let filtered = self.filtered();
            if filtered.is_empty() {
                h += EMPTY_SEARCH_BLOCK_H;
            } else {
                h += self.list_zone_height(&filtered);
            }
        }
        if self.remember_visible_flag && !self.browsers.is_empty() {
            h += REMEMBER_ZONE_H;
            if self.remember_info {
                h += REMEMBER_INFO_H;
            }
            if self.preview_visible() {
                h += PREVIEW_ZONE_H;
                if self.remember_warning_text().is_some() {
                    h += WARNING_ZONE_H;
                }
            }
        }
        if self.error.is_some() || self.save_error.is_some() {
            h += self.error_block_height_now();
        } else if !self.browsers.is_empty() {
            h += HINT_ZONE_H;
        }
        h += BOTTOM_MARGIN_H;
        h.clamp(200.0, MAX_WINDOW_H)
    }

    pub(crate) fn default_height(&self) -> f32 {
        if let Some(fixed) = self.demo_fixed_h {
            fixed.min(MAX_WINDOW_H)
        } else {
            self.desired_height()
        }
    }

    pub(crate) fn density(&self) -> RowDensity {
        density_of(self.config.picker_density)
    }

    pub(crate) fn width_base(&self) -> f32 {
        picker_width(self.config.picker_density)
    }

    pub(crate) fn row_key(choice: &Choice) -> String {
        format!(
            "{}|{:?}|{}|{}",
            choice.browser,
            choice.kind,
            choice.profile.as_deref().unwrap_or(""),
            choice.container.as_deref().unwrap_or("")
        )
    }

    pub(crate) fn remembered_profile(
        &self,
        choice: &Choice,
        norm: &str,
    ) -> Option<rules::ProfileRef> {
        profiles::stored_profile_ref(
            choice,
            self.discovered.get(norm).unwrap_or(&Discovered::default()),
            self.config.profiles_for(norm),
        )
    }

    /// Нативный профиль может участвовать в поиске и выборе контейнера даже
    /// без аргумента запуска. Указываем его только при фактической передаче.
    pub(crate) fn launch_label(&self, choice: &Choice) -> String {
        let mut name = self.choice_label(choice);
        if choice.kind == ChoiceKind::Container {
            return name;
        }
        let norm = normalize_exe(&self.browsers[choice.browser].exe);
        if let Some(disc) = self.discovered.get(&norm) {
            let launch = profiles::resolve_choice(choice, disc);
            if choice.kind == ChoiceKind::Browser
                && !launch.args.is_empty()
                && let Some(profile) = choice
                    .profile
                    .as_ref()
                    .and_then(|id| disc.profile_by_id(id))
            {
                name.push_str(&format!(" · {}", profile.name));
            }
            if let Some(container) = launch.container_name {
                name.push_str(&format!(" · {container}"));
            }
        }
        name
    }

    pub(crate) fn remember_preview(&self) -> Option<(String, String)> {
        if !self.preview_visible() {
            return None;
        }
        let choice = self.choices.get(self.selected)?;
        let browser = self.browsers.get(choice.browser)?;
        let subject = match &self.file_link {
            Some(file) => data::elide_preview_folder(&file.folder),
            None => rules::host_of(&self.url),
        };
        let norm = normalize_exe(&browser.exe);
        let profile = self.remembered_profile(choice, &norm);
        let target = data::destination_label(
            self.lang,
            &browser.name,
            self.discovered.get(&norm),
            profile.as_ref(),
            None,
        );
        Some((subject, target))
    }

    /// Пересчёт позиции/потолка окна: `(ширина, высота содержимого,
    /// потолок содержимого, позиция)`. Значения — по содержимому (без
    /// клиентской шапки); в расчёт места/потолка монитора уходит ПОЛНАЯ
    /// высота окна (с шапкой), иначе окно у нижнего края/work area
    /// уезжало бы шапкой за край, а потолок монитора пропускал бы
    /// содержимое выше, чем помещается целиком с шапкой.
    pub(crate) fn window_plan(&self) -> (f32, f32, f32, Option<[f32; 2]>) {
        let width = self.width_base();
        let height = self.default_height();
        let zoom = self.zoom;
        if self.demo {
            return (width, height, MAX_WINDOW_H, None);
        }
        let place = match self.config.picker_position {
            crate::config::PickerPosition::AtCursor => cursor_placement::StartPlace::Cursor,
            crate::config::PickerPosition::Centered => cursor_placement::StartPlace::Centered,
            crate::config::PickerPosition::Last => {
                cursor_placement::StartPlace::Last(self.config.picker_last_position)
            }
        };
        let start = cursor_placement::picker_start(
            width,
            window_h_with_titlebar(height),
            zoom,
            window_h_with_titlebar(MAX_WINDOW_H),
            place,
        );
        (
            width,
            start.height - TITLEBAR_H,
            start.cap - TITLEBAR_H,
            start.position,
        )
    }

    pub(crate) fn preview_line(&self, host: &str, browser: &str) -> String {
        text(self.lang, "Создастся правило: {} → {}")
            .replacen("{}", host, 1)
            .replacen("{}", browser, 1)
    }

    pub(crate) fn empty_texts(&self) -> (&'static str, &'static str) {
        empty_state_texts(self.lang, self.empty_reason)
    }

    pub(crate) fn visible_digit(position: usize) -> Option<usize> {
        visible_digit(position)
    }

    pub(crate) fn count(lang: LangCfg, kind: data::CountKind, n: usize) -> String {
        count_label(lang, kind, n)
    }

    pub(crate) fn choice_label(&self, choice: &Choice) -> String {
        match choice.kind {
            ChoiceKind::Browser => self.browsers[choice.browser].name.clone(),
            ChoiceKind::Profile => {
                let norm = normalize_exe(&self.browsers[choice.browser].exe);
                let pid = choice.profile.as_deref().unwrap_or("");
                self.discovered
                    .get(&norm)
                    .and_then(|d| d.profile_by_id(pid))
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| text(self.lang, "Профиль не найден").into())
            }
            ChoiceKind::Container => {
                let norm = normalize_exe(&self.browsers[choice.browser].exe);
                let pid = choice.profile.as_deref().unwrap_or("");
                let cid = choice.container.as_deref().unwrap_or("");
                self.discovered
                    .get(&norm)
                    .and_then(|d| d.container_by_id(pid, cid))
                    .map(|c| c.name.clone())
                    .unwrap_or_else(|| text(self.lang, "Контейнер не найден").into())
            }
        }
    }

    /// Демо-выборы для подписи/сцены (не используется живым путём).
    pub(crate) fn _demo_choices() -> (Vec<Choice>, Vec<Choice>) {
        (demo_choices(), demo_choices_collapsed())
    }

    pub(crate) fn _env() -> std::collections::BTreeMap<String, String> {
        current_env()
    }

    pub(crate) fn _demo_expanded() -> (HashSet<String>, HashSet<String>) {
        (demo_expanded_browsers(), demo_expanded_profiles())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preview_state() -> PickerState {
        PickerState::demo(
            Scene::List,
            ShotTheme::Dark,
            LangCfg::En,
            PickerDensity::Compact,
            1.0,
            true,
            false,
        )
    }

    #[test]
    fn firefox_exit_message_uses_current_language_and_only_the_code() {
        let mut s = preview_state();
        let error = LaunchError::EarlyExit(127);
        assert_eq!(error.message(LangCfg::Ru), "Завершился с кодом ошибки 127.");
        assert_eq!(error.message(LangCfg::En), "Exited with error code 127.");
        let normal_height = s.desired_height();
        s.error = Some(("Firefox".into(), error));
        for lang in [LangCfg::Ru, LangCfg::En] {
            s.lang = lang;
            assert!(s.desired_height() > normal_height);
        }
    }

    #[test]
    fn explicit_destination_follows_the_selected_row() {
        let mut s = preview_state();
        s.selected = 0;
        assert_eq!(s.launch_label(&s.choices[0]), "Example Browser · Work");
        assert_eq!(
            s.remember_preview().unwrap().1,
            s.launch_label(&s.choices[0])
        );
        s.selected = 2;
        assert_eq!(
            s.remember_preview().unwrap().1,
            "Example Browser · Personal"
        );
        s.selected = s
            .choices
            .iter()
            .position(|c| c.kind == ChoiceKind::Container)
            .unwrap();
        assert_eq!(
            s.remember_preview().unwrap().1,
            "Demo Browser · Main · Finance"
        );
        s.remember = false;
        assert!(s.remember_preview().is_none());
    }

    #[test]
    fn native_profile_does_not_promise_an_explicit_launch() {
        let mut s = preview_state();
        s.selected = s
            .choices
            .iter()
            .position(|c| c.browser == 1 && c.kind == ChoiceKind::Browser)
            .unwrap();
        assert!(s.choices[s.selected].profile.is_some());
        assert_eq!(s.launch_label(&s.choices[s.selected]), "Demo Browser");
        assert_eq!(s.remember_preview().unwrap().1, "Demo Browser");
    }

    #[test]
    fn missing_profile_never_displays_an_internal_path_as_a_name() {
        let mut s = preview_state();
        s.selected = 1;
        s.discovered.clear();
        assert_eq!(s.launch_label(&s.choices[0]), "Example Browser");
        assert_eq!(s.launch_label(&s.choices[1]), "Profile not found");
        assert_eq!(
            s.remember_preview().unwrap().1,
            "Example Browser · Profile not found"
        );
    }

    #[test]
    fn empty_search_has_no_launch_target_preview_or_warning_space() {
        let mut s = PickerState::demo(
            Scene::RememberWarning,
            ShotTheme::Dark,
            LangCfg::En,
            PickerDensity::Compact,
            1.0,
            true,
            false,
        );
        s.config.rules[0].profile = Some(rules::ProfileRef {
            profile: s
                .choices
                .iter()
                .find(|c| c.kind == ChoiceKind::Container)
                .unwrap()
                .profile
                .clone()
                .unwrap(),
            container: None,
        });
        assert!(
            s.remember_warning_text()
                .unwrap()
                .contains("Demo Browser · Main")
        );
        s.search_query = "no-such-browser".into();
        assert!(!s.selection_visible());
        assert!(s.remember_warning_text().is_none());
        assert!(s.remember_preview().is_none());
        let height = s.desired_height();
        s.remember = false;
        assert_eq!(s.desired_height(), height);
    }

    #[test]
    fn return_from_settings_keeps_request_and_uses_updated_profiles_and_order() {
        let mut s = preview_state();
        let url = s.url.clone();
        let mut settings = crate::settings_model::SettingsState::demo(
            0,
            LangCfg::En,
            crate::config::ThemeCfg::Dark,
            None,
            false,
        );
        let norm = normalize_exe(&s.browsers[0].exe);
        settings.config.profiles_for_mut(&norm).default = Some("Profile 2".into());
        settings.apply_action(crate::settings_data::RowAction::MoveDown(0));
        s.refresh_destinations(&settings);
        assert_eq!(s.url, url);
        assert_eq!(s.choices[s.selected].browser, 1);
        assert_eq!(
            s.remember_preview().unwrap().1,
            "Example Browser · Personal"
        );
        assert_eq!(s.config, settings.config);
    }

    #[test]
    fn refresh_picks_up_new_profile_names_even_when_settings_are_unchanged() {
        let mut s = preview_state();
        let mut settings = crate::settings_model::SettingsState::demo(
            0,
            LangCfg::En,
            crate::config::ThemeCfg::Dark,
            None,
            false,
        );
        let norm = normalize_exe(&s.browsers[0].exe);
        s.refresh_destinations(&settings);
        settings.discovered.get_mut(&norm).unwrap().profiles[0].name = "Studio".into();
        s.refresh_destinations(&settings);
        assert_eq!(s.launch_label(&s.choices[0]), "Example Browser · Studio");
        settings.config.set_hidden(&norm, true);
        s.refresh_destinations(&settings);
        assert!(s.browsers.iter().all(|b| normalize_exe(&b.exe) != norm));
        assert!(!s.remember);
    }

    /// Окно пикера создаётся поверх всех — флаг закрепления стартует
    /// синхронизированным, иначе первое F1 было фактическим no-op.
    #[test]
    fn demo_picker_starts_pinned_like_its_window() {
        let s = PickerState::demo(
            Scene::List,
            ShotTheme::Dark,
            LangCfg::Ru,
            PickerDensity::Compact,
            1.0,
            false,
            false,
        );
        assert!(s.pinned);
    }
}
