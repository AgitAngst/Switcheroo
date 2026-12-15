//! Switcheroo GPUI — отдельный бинарник окна выбора на `anvil-gpui`
//! (этап 1 переноса с egui/anvil-ui). Старый egui-бинарник `switcheroo`
//! остаётся рабочим и собирается рядом.
//!
//! Изоляция этапа 1: без регистрации обработчика (`--register`/`--unregister`
//! отклоняются), без single-instance мьютекса и IPC, без записи настроек/MRU/
//! позиции даже в живом прогоне. Демо/снимки `--demo`/`--screenshot` — только
//! на выдуманных данных; живой прогон читает настройки и запускает браузер.
//! Экран настроек (этап 2): три вкладки и диалоги; переход из пикера и
//! обратно — в одном окне (RootView). Живой прогон настроек пишет конфиг
//! как egui-версия; demo/screenshot — без записи (`persist = false`).
//!
//! ```text
//! switcheroo-gpui <url> [--source-exe <path>] [--force-picker]
//! switcheroo-gpui --settings
//! switcheroo-gpui --demo --settings-scene browsers|rules|program|browser-editor|rule-editor|delete-browser|delete-rule|import-confirm|reset-confirm|clear-journal-confirm|about|save-error|journal-empty [--theme light|dark|hc] [--lang ru|en] [--scale 1.0|1.25|1.5]
//! switcheroo-gpui --demo [--scene list|collapsed|empty|empty-hidden|search-empty|error|search|help|help-small|help-min|save-error|remember-warning|url-edit|cleaned|wrapped|tie|local-file|long-link] [--theme light|dark|hc] [--lang ru|en] [--density compact|large] [--scale 1.0|1.25|1.5] [--remember] [--favicon]
//! switcheroo-gpui --screenshot <path> [same scene flags]
//! switcheroo-gpui --version | --list-browsers
//! ```

#![recursion_limit = "512"]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(dead_code)]

#[path = "../../browsers.rs"]
mod browsers;
#[path = "../../config.rs"]
mod config;
#[path = "../../cursor_placement.rs"]
mod cursor_placement;
mod data;
#[path = "../../doctor.rs"]
mod doctor;
#[path = "../../exe_icons.rs"]
mod exe_icons;
#[path = "../../favicon.rs"]
mod favicon;
#[path = "../../file_link.rs"]
mod file_link;
#[path = "../../hotkey_shortcut.rs"]
mod hotkey_shortcut;
#[path = "../../journal.rs"]
mod journal;
#[path = "../../link_unwrap.rs"]
mod link_unwrap;
mod model;
#[path = "../../mru.rs"]
mod mru;
#[path = "../../no_match.rs"]
mod no_match;
#[path = "../../profile_icons.rs"]
mod profile_icons;
#[path = "../../profiles.rs"]
mod profiles;
#[path = "../../registry.rs"]
mod registry;
mod root;
#[path = "../../rules.rs"]
mod rules;
#[path = "../../running.rs"]
mod running;
mod settings_data;
mod settings_dialogs;
mod settings_model;
mod settings_render;
mod settings_tabs;
mod settings_view;
#[path = "../../shift_key.rs"]
mod shift_key;
#[path = "../../source_app.rs"]
mod source_app;
#[path = "../../url_clean.rs"]
mod url_clean;
#[path = "../../url_rewrite.rs"]
mod url_rewrite;
mod view;

use std::collections::HashSet;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

use anvil_gpui::bootstrap::{KitSettings, WindowConfig};
use anvil_gpui::gpui::prelude::*;
use anvil_gpui::gpui::{Bounds, Rgba, point, px, size};
use anvil_gpui::palette::{AccentChoice, CustomAccent};
use anvil_gpui::window::Zoom;
use anvil_gpui::{ContrastChoice, Lang, ThemeChoice};

use browsers::{Browser, normalize_exe};
use config::{LangCfg, PickerDensity, Settings, ThemeCfg};
use model::{PickerState, Prepared, Scene, ShotTheme};
use profiles::Choice;
use root::RootView;
use settings_model::SettingsState;
use settings_view::DialogKind;
use view::PickerView;

pub(crate) static EXIT_CODE: AtomicI32 = AtomicI32::new(0);
static SCREENSHOT_FAILED: AtomicBool = AtomicBool::new(false);

/// Полный список действий для панели «Все клавиши».
pub(crate) fn help_items() -> &'static [(&'static [&'static str], &'static str)] {
    &[
        (&["Shift"], "Показать выбор при открытии"),
        (&["↑", "↓"], "Выбор"),
        (&["Enter"], "Открыть"),
        (&["1–9"], "Открыть по номеру"),
        (&["Alt+1–9"], "Открыть приватно"),
        (&["Ctrl+F", "Ctrl+K"], "Поиск"),
        (&["Ctrl+C"], "Копировать ссылку"),
        (&["Ctrl+O"], "Оригинал / напрямую"),
        (&["F2"], "Изменить адрес"),
        (&["F1"], "Закрепить / открепить"),
        (&["Tab"], "Перейти к кнопкам"),
        (&["Esc"], "Закрыть"),
    ]
}

fn kit_settings(state: &PickerState) -> KitSettings {
    let (theme, contrast) = match state.config.theme {
        ThemeCfg::System => (ThemeChoice::System, ContrastChoice::System),
        ThemeCfg::Light => (ThemeChoice::Light, ContrastChoice::System),
        ThemeCfg::Dark => (ThemeChoice::Dark, ContrastChoice::System),
        ThemeCfg::HighContrastSystem => (ThemeChoice::System, ContrastChoice::HighContrast),
    };
    let language = match state.lang {
        LangCfg::Ru => Lang::Ru,
        LangCfg::En => Lang::En,
    };
    let zoom = if (state.zoom - 1.25).abs() < 0.01 {
        Zoom::P125
    } else if (state.zoom - 1.5).abs() < 0.01 {
        Zoom::P150
    } else {
        Zoom::P100
    };
    // Свой MAGENTA Switcheroo (заливки #F55CBD тёмная / #D11A8E светлая);
    // производный акцент набора досчитывает on_fill/text под контраст.
    let custom_accent = Some(CustomAccent::new(
        Rgba {
            r: 0xF5 as f32 / 255.0,
            g: 0x5C as f32 / 255.0,
            b: 0xBD as f32 / 255.0,
            a: 1.0,
        },
        Rgba {
            r: 0xD1 as f32 / 255.0,
            g: 0x1A as f32 / 255.0,
            b: 0x8E as f32 / 255.0,
            a: 1.0,
        },
    ));
    KitSettings {
        theme,
        language,
        accent: AccentChoice::Blue,
        contrast,
        custom_accent,
        reduced_motion: None,
        zoom,
    }
}

fn kit_settings_for(theme_cfg: ThemeCfg, lang: LangCfg, zoom_factor: f32) -> KitSettings {
    let (theme, contrast) = match theme_cfg {
        ThemeCfg::System => (ThemeChoice::System, ContrastChoice::System),
        ThemeCfg::Light => (ThemeChoice::Light, ContrastChoice::System),
        ThemeCfg::Dark => (ThemeChoice::Dark, ContrastChoice::System),
        ThemeCfg::HighContrastSystem => (ThemeChoice::System, ContrastChoice::HighContrast),
    };
    let zoom = if (zoom_factor - 1.25).abs() < 0.01 {
        Zoom::P125
    } else if (zoom_factor - 1.5).abs() < 0.01 {
        Zoom::P150
    } else {
        Zoom::P100
    };
    let custom_accent = Some(CustomAccent::new(
        Rgba {
            r: 0xF5 as f32 / 255.0,
            g: 0x5C as f32 / 255.0,
            b: 0xBD as f32 / 255.0,
            a: 1.0,
        },
        Rgba {
            r: 0xD1 as f32 / 255.0,
            g: 0x1A as f32 / 255.0,
            b: 0x8E as f32 / 255.0,
            a: 1.0,
        },
    ));
    KitSettings {
        theme,
        language: match lang {
            LangCfg::Ru => Lang::Ru,
            LangCfg::En => Lang::En,
        },
        accent: AccentChoice::Blue,
        contrast,
        custom_accent,
        reduced_motion: None,
        zoom,
    }
}

pub(crate) enum RouteOutcome {
    Done(u8),
    Picker(Box<PickerState>),
}

pub(crate) fn make_picker_entity(
    raw_url: String,
    source: Option<String>,
    force: bool,
    slot: crate::settings_view::RootSlot,
    window: &mut anvil_gpui::gpui::Window,
    cx: &mut anvil_gpui::gpui::Context<RootView>,
) -> anvil_gpui::gpui::Entity<PickerView> {
    match route_outcome(&raw_url, source, force) {
        RouteOutcome::Picker(state) => cx.new(|cx| PickerView::new(*state, slot, window, cx)),
        RouteOutcome::Done(code) => {
            EXIT_CODE.store(i32::from(code), std::sync::atomic::Ordering::Relaxed);
            window.remove_window();
            cx.new(|cx| {
                PickerView::new(
                    PickerState::demo(
                        Scene::List,
                        ShotTheme::Dark,
                        LangCfg::Ru,
                        config::PickerDensity::Compact,
                        1.0,
                        false,
                        false,
                    ),
                    slot,
                    window,
                    cx,
                )
            })
        }
    }
}

fn run_app(
    picker: Option<PickerState>,
    settings_state: Option<SettingsState>,
    from_picker: bool,
    initial_dialog: DialogKind,
    screenshot: Option<PathBuf>,
) -> ExitCode {
    let (config, kit) = if let Some(p) = &picker {
        let plan = p.window_plan();
        let zoom_enum = if (p.zoom - 1.25).abs() < 0.01 {
            Zoom::P125
        } else if (p.zoom - 1.5).abs() < 0.01 {
            Zoom::P150
        } else {
            Zoom::P100
        };
        let bounds = plan.3.map(|[x, y]| {
            Bounds::new(
                point(px(x), px(y)),
                size(px(plan.0 * p.zoom), px(plan.1 * p.zoom)),
            )
        });
        (
            WindowConfig {
                title: if p.demo {
                    "Switcheroo screenshots".into()
                } else {
                    "Switcheroo".into()
                },
                width: plan.0,
                height: plan.1,
                min_width: plan.0,
                min_height: 180.0,
                max_width: Some(plan.0),
                max_height: Some(plan.2),
                bounds,
                always_on_top: true,
                skip_taskbar: true,
                icon_path: Some(
                    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/icon/app.ico"),
                ),
                resizable: false,
                background: None,
                zoom: zoom_enum,
            },
            kit_settings(p),
        )
    } else {
        let st = settings_state
            .as_ref()
            .expect("run_app without picker needs settings");
        let zoom_enum = match st.config.font_scale_pct() {
            125 => Zoom::P125,
            150 => Zoom::P150,
            _ => Zoom::P100,
        };
        (
            WindowConfig {
                title: if st.demo {
                    "Switcheroo screenshots".into()
                } else {
                    "Switcheroo".into()
                },
                width: 440.0,
                height: st.config.settings_window_height(),
                min_width: 440.0,
                min_height: 300.0,
                max_width: Some(440.0),
                max_height: Some(720.0),
                bounds: None,
                always_on_top: false,
                skip_taskbar: false,
                icon_path: Some(
                    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/icon/app.ico"),
                ),
                resizable: true,
                background: None,
                zoom: zoom_enum,
            },
            kit_settings_for(st.config.theme, st.lang, st.zoom()),
        )
    };
    let screenshot =
        screenshot.or_else(|| std::env::var_os("SWITCHEROO_GPUI_SHOT").map(PathBuf::from));
    anvil_gpui::bootstrap::run_with(config, kit, move |_settings, window, cx| {
        cx.on_window_closed(|cx, _id| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let root = cx.new(|cx| {
            RootView::new(
                picker,
                settings_state,
                from_picker,
                initial_dialog,
                window,
                cx,
            )
        });
        root.update(cx, |view, _cx| view.link_slots(root.clone()));
        if let Some(path) = screenshot {
            if let Some(hwnd) = anvil_gpui::taskbar::window_handle(window) {
                spawn_screenshot_capture(hwnd, path);
            } else {
                eprintln!("switcheroo-gpui: screenshot failed: window handle unavailable");
                SCREENSHOT_FAILED.store(true, Ordering::Relaxed);
                window.remove_window();
            }
        }
        root
    });
    if SCREENSHOT_FAILED.load(Ordering::Relaxed) {
        return ExitCode::from(1);
    }
    ExitCode::from(EXIT_CODE.load(Ordering::Relaxed).clamp(0, 255) as u8)
}

fn run_picker(state: PickerState) -> ExitCode {
    let screenshot = state.screenshot.clone();
    run_app(Some(state), None, false, DialogKind::None, screenshot)
}

/// Снимок клиентской области окна в PNG через Win32 (PrintWindow, при
/// чёрном кадре — BitBlt) в отдельном потоке; после записи окно закрывается.
fn spawn_screenshot_capture(hwnd: isize, path: PathBuf) {
    std::thread::spawn(move || {
        let delay = std::env::var("SWITCHEROO_GPUI_SHOT_DELAY_MS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(1300);
        std::thread::sleep(std::time::Duration::from_millis(delay));
        match capture_client(hwnd, &path) {
            Ok(()) => eprintln!("switcheroo-gpui: screenshot saved: {}", path.display()),
            Err(err) => {
                eprintln!("switcheroo-gpui: screenshot failed: {err}");
                SCREENSHOT_FAILED.store(true, Ordering::Relaxed);
            }
        }
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
            PostMessageW(hwnd as _, WM_CLOSE, 0, 0);
        }
    });
}

#[cfg(windows)]
fn capture_client(hwnd: isize, path: &std::path::Path) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn PrintWindow(hwnd: HWND, hdc: *mut core::ffi::c_void, flags: u32) -> i32;
    }
    const PW_CLIENTONLY_FLAG: u32 = 1;
    const PW_RENDERFULLCONTENT_FLAG: u32 = 2;
    unsafe {
        let hwnd = hwnd as HWND;
        let mut rect = RECT::default();
        if GetClientRect(hwnd, &mut rect) == 0 {
            return Err("GetClientRect failed".into());
        }
        let w = (rect.right - rect.left).max(1);
        let h = (rect.bottom - rect.top).max(1);
        let hdc = GetDC(hwnd);
        if hdc.is_null() {
            return Err("GetDC failed".into());
        }
        let mem = CreateCompatibleDC(hdc);
        let bmp = CreateCompatibleBitmap(hdc, w, h);
        if mem.is_null() || bmp.is_null() {
            ReleaseDC(hwnd, hdc);
            return Err("GDI surface creation failed".into());
        }
        let old = SelectObject(mem, bmp);
        let printed = PrintWindow(hwnd, mem, PW_CLIENTONLY_FLAG | PW_RENDERFULLCONTENT_FLAG);
        let read_rgba = || -> Result<Vec<u8>, String> {
            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = w;
            bmi.bmiHeader.biHeight = -h;
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB;
            let mut bgra = vec![0u8; (w * h * 4) as usize];
            let lines = GetDIBits(
                mem,
                bmp,
                0,
                h as u32,
                bgra.as_mut_ptr() as *mut _,
                &mut bmi,
                DIB_RGB_COLORS,
            );
            if lines == 0 {
                return Err("GetDIBits failed".into());
            }
            for px in bgra.as_chunks_mut::<4>().0 {
                px.swap(0, 2);
                px[3] = 255;
            }
            Ok(bgra)
        };
        let is_black = |rgba: &[u8]| {
            rgba.as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[0] < 4 && p[1] < 4 && p[2] < 4)
        };
        let mut rgba = if printed != 0 {
            read_rgba().unwrap_or_default()
        } else {
            Vec::new()
        };
        if rgba.is_empty() || is_black(&rgba) {
            // Фолбэк: копия с DC окна (может не сработать для D3D-поверхности —
            // тогда честно вернём ошибку чёрного кадра).
            let blitted = BitBlt(mem, 0, 0, w, h, hdc, 0, 0, SRCCOPY);
            if blitted != 0
                && let Ok(fallback) = read_rgba()
                && !is_black(&fallback)
            {
                rgba = fallback;
            }
        }
        SelectObject(mem, old);
        DeleteObject(bmp);
        DeleteDC(mem);
        ReleaseDC(hwnd, hdc);
        if rgba.is_empty() {
            return Err("no pixels captured".into());
        }
        if is_black(&rgba) {
            return Err("captured frame is black (D3D surface not readable via GDI)".into());
        }
        let img = image::RgbaImage::from_raw(w as u32, h as u32, rgba)
            .ok_or_else(|| "image buffer size mismatch".to_string())?;
        img.save(path)
            .map_err(|e| format!("save PNG failed: {e}"))?;
        Ok(())
    }
}

#[cfg(not(windows))]
fn capture_client(_hwnd: isize, _path: &std::path::Path) -> Result<(), String> {
    Err("screenshot capture is Windows-only".into())
}

// ─── Живой маршрут (упрощённый route_once без IPC/журнала) ─────────────────

fn synthetic_rule(target: &str, profile: Option<rules::ProfileRef>) -> rules::Rule {
    rules::Rule {
        pattern: "=".to_string(),
        target: target.to_string(),
        enabled: true,
        profile,
        action: rules::RuleAction::Open,
        source_exe: None,
        app_window: false,
        rewrite: None,
        protocol: None,
    }
}

fn discovered_for(config: &Settings, browser: &Browser) -> profiles::Discovered {
    let norm = normalize_exe(&browser.exe);
    if config
        .custom
        .iter()
        .any(|c| config::custom_norm(&c.command) == norm)
    {
        profiles::Discovered::default()
    } else {
        profiles::discover(browser)
    }
}

fn preselect_choice(
    picked: &[Browser],
    config: &Settings,
    target: &str,
    profile: Option<&rules::ProfileRef>,
) -> Option<(usize, Choice)> {
    let idx = picked
        .iter()
        .position(|b| normalize_exe(&b.exe) == target)?;
    let browser = &picked[idx];
    let disc = discovered_for(config, browser);
    let prefs = config.profiles_for(target).cloned();
    let rule = synthetic_rule(target, profile.cloned());
    let choice = profiles::rule_target_choice(idx, &rule, &disc, prefs.as_ref())?;
    Some((idx, choice))
}

fn direct_launch(
    config: &Settings,
    full: &[Browser],
    target: &str,
    profile: Option<&rules::ProfileRef>,
    launch_url: &str,
) -> Result<(), String> {
    let browser = full
        .iter()
        .find(|b| normalize_exe(&b.exe) == target)
        .ok_or_else(|| format!("browser not found: {target}"))?;
    if !browser.exists {
        return Err(format!("browser executable missing: {}", browser.exe));
    }
    let disc = discovered_for(config, browser);
    let prefs = config.profiles_for(target).cloned();
    let rule = synthetic_rule(target, profile.cloned());
    let (status, resolved) = profiles::resolve_rule(&rule, &disc, prefs.as_ref());
    if status != profiles::RuleResolve::Launch {
        return Err("rule target does not resolve to a launch".into());
    }
    let transformed = resolved
        .container_name
        .as_ref()
        .map(|name| profiles::container_url(launch_url, name));
    browsers::launch_choice(
        browser,
        launch_url,
        &resolved.args,
        transformed.as_deref(),
        &browsers::current_env(),
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

fn route_outcome(raw_url: &str, source_exe: Option<String>, force_picker: bool) -> RouteOutcome {
    let config = Settings::load();
    let cwd = std::env::current_dir().ok();
    match crate::file_link::gate(raw_url, config.local_files, cwd.as_deref()) {
        crate::file_link::FileGate::Disabled => {
            eprintln!("switcheroo-gpui: local file links are disabled in settings");
            return RouteOutcome::Done(1);
        }
        crate::file_link::FileGate::Rejected => {
            eprintln!("switcheroo-gpui: local file not found or not allowed");
            return RouteOutcome::Done(1);
        }
        crate::file_link::FileGate::NotFile | crate::file_link::FileGate::Ready(_) => {}
    }
    let prepared = Prepared::prepare(raw_url, &config, source_exe, force_picker);
    let url = prepared.cleaned.url.clone();
    let found = registry::discover();
    let empty_reason = config::picker_empty_reason(&found, &config);
    let full = config::effective_browsers(found.clone(), &config, true);
    let picked = config::effective_browsers(found, &config, false);
    let launch_url = if let Some(staged) = &prepared.staged_launch {
        staged.clone()
    } else if prepared.open_wrapper && prepared.wrapped.is_some() {
        prepared.wrapper_raw.clone()
    } else {
        prepared.cleaned.url.clone()
    };
    if let Some(file) = prepared.file.clone() {
        let rule = crate::file_link::file_rule_match(&config.file_rules, &file.path).cloned();
        if !prepared.force_picker
            && let Some(rule) = &rule
            && let Ok(()) = direct_launch(
                &config,
                &full,
                &rule.target,
                rule.profile.as_ref(),
                &launch_url,
            )
        {
            return RouteOutcome::Done(0);
        }
        let preselect = rule
            .as_ref()
            .and_then(|r| preselect_choice(&picked, &config, &r.target, r.profile.as_ref()));
        let (selected, choice) = match preselect {
            Some((i, c)) => (i, Some(c)),
            None => (0, None),
        };
        let state = PickerState::live(prepared, picked, config, selected, choice, empty_reason);
        return RouteOutcome::Picker(Box::new(state));
    }
    let lower = url.to_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        let resolution =
            rules::resolution_for_url_source(&url, &config.rules, prepared.source_exe.as_deref());
        let running_names = running::snapshot_running_names();
        let picked_norms: HashSet<String> = picked.iter().map(|b| normalize_exe(&b.exe)).collect();
        let candidates = no_match::candidates_from(&full, &picked_norms, &running_names);
        let full_ref = &full;
        let config_ref = &config;
        let decision = no_match::decide_resolution(
            &resolution,
            config.ask_on_rule_tie,
            prepared.force_picker,
            config.no_match,
            config.no_match_fallback.as_ref(),
            &candidates,
            |target: &str, profile: Option<&rules::ProfileRef>| {
                let Some(browser) = full_ref.iter().find(|b| normalize_exe(&b.exe) == target)
                else {
                    return false;
                };
                let disc = discovered_for(config_ref, browser);
                let prefs = config_ref.profiles_for(target).cloned();
                let synthetic = synthetic_rule(target, profile.cloned());
                profiles::resolve_rule(&synthetic, &disc, prefs.as_ref()).0
                    == profiles::RuleResolve::Launch
            },
        );
        match decision {
            no_match::RouteDecision::Suppress => return RouteOutcome::Done(0),
            no_match::RouteDecision::Direct {
                target, profile, ..
            } => match direct_launch(&config, &full, &target, profile.as_ref(), &launch_url) {
                Ok(()) => return RouteOutcome::Done(0),
                Err(err) => {
                    eprintln!("switcheroo-gpui: direct launch failed: {err}");
                    let failed = (target.clone(), profile.clone());
                    let preselect =
                        preselect_choice(&picked, &config, &failed.0, failed.1.as_ref());
                    let (selected, choice) = match preselect {
                        Some((i, c)) => (i, Some(c)),
                        None => (
                            picked
                                .iter()
                                .position(|b| normalize_exe(&b.exe) == failed.0)
                                .unwrap_or(0),
                            None,
                        ),
                    };
                    let state =
                        PickerState::live(prepared, picked, config, selected, choice, empty_reason);
                    return RouteOutcome::Picker(Box::new(state));
                }
            },
            no_match::RouteDecision::Picker { preselect, .. } => {
                let (selected, choice) = match preselect.as_ref().and_then(|pre| {
                    preselect_choice(&picked, &config, &pre.target, pre.profile.as_ref())
                }) {
                    Some((i, c)) => (i, Some(c)),
                    None => {
                        let sel = preselect
                            .as_ref()
                            .and_then(|pre| {
                                picked
                                    .iter()
                                    .position(|b| normalize_exe(&b.exe) == pre.target)
                            })
                            .unwrap_or(0);
                        (sel, None)
                    }
                };
                let state =
                    PickerState::live(prepared, picked, config, selected, choice, empty_reason);
                return RouteOutcome::Picker(Box::new(state));
            }
        }
    }
    let state = PickerState::live(prepared, picked, config, 0, None, empty_reason);
    RouteOutcome::Picker(Box::new(state))
}

fn route_live(raw_url: &str, source_exe: Option<String>, force_picker: bool) -> ExitCode {
    match route_outcome(raw_url, source_exe, force_picker) {
        RouteOutcome::Done(code) => ExitCode::from(code),
        RouteOutcome::Picker(state) => run_picker(*state),
    }
}

fn list_browsers() -> ExitCode {
    for browser in registry::discover() {
        let mut markers: Vec<&str> = Vec::new();
        if browser.is_default {
            markers.push("default");
        }
        if browser.exists {
            markers.push("available");
        } else {
            markers.push("missing");
        }
        println!(
            "{}\t{}\t{}\t{}",
            browser.name,
            browser.exe,
            browser.arg_template.join(" "),
            markers.join(",")
        );
    }
    ExitCode::SUCCESS
}

const USAGE: &str = "switcheroo-gpui — GPUI browser picker (separate exe, no registration, no IPC, no settings writes)\n\
 usage:\n\
  switcheroo-gpui <url> [--source-exe <path>] [--force-picker]\n\
  switcheroo-gpui --settings\n\
  switcheroo-gpui --demo --settings-scene browsers|rules|program|browser-editor|rule-editor|delete-browser|delete-rule|import-confirm|reset-confirm|clear-journal-confirm|about|save-error|journal-empty [--theme light|dark|hc] [--lang ru|en] [--scale 1.0|1.25|1.5]\n\
  switcheroo-gpui --demo [--scene list|collapsed|empty|empty-hidden|search-empty|error|search|help|help-small|help-min|save-error|remember-warning|url-edit|cleaned|wrapped|tie|local-file|long-link] [--theme light|dark|hc] [--lang ru|en] [--density compact|large] [--scale 1.0|1.25|1.5] [--remember] [--favicon]\n\
  switcheroo-gpui --screenshot <path.png> [same scene flags]\n\
  switcheroo-gpui --version | --list-browsers";

fn main() -> ExitCode {
    let force_shift = shift_key::shift_held();
    let args: Vec<String> = std::env::args().collect();
    let has = |flag: &str| args.iter().skip(1).any(|a| a == flag);
    let value = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .filter(|v| !v.starts_with("--"))
            .cloned()
    };
    if has("--version") || has("-V") {
        println!("switcheroo-gpui {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if has("--register") || has("--unregister") {
        eprintln!(
            "switcheroo-gpui: registration is disabled in the GPUI port (isolation: the original switcheroo.exe owns the http/https handler)"
        );
        return ExitCode::from(1);
    }
    if has("--list-browsers") {
        return list_browsers();
    }
    let demo_requested_early = has("--demo")
        || has("--screenshot")
        || value("--scene").is_some()
        || value("--settings-scene").is_some();
    if has("--settings") && !demo_requested_early {
        let st = SettingsState::new_live(Settings::load());
        return run_app(None, Some(st), false, DialogKind::None, None);
    }
    let scene = Scene::parse(value("--scene").as_deref().unwrap_or("list"));
    let demo_requested = has("--demo")
        || has("--screenshot")
        || value("--scene").is_some()
        || value("--settings-scene").is_some();
    if demo_requested {
        if let Some(scene_name) = value("--settings-scene") {
            let theme = ShotTheme::parse(value("--theme").as_deref());
            let lang = match value("--lang").as_deref() {
                Some("en") => LangCfg::En,
                _ => LangCfg::Ru,
            };
            let dialog = DialogKind::parse(
                value("--settings-dialog")
                    .as_deref()
                    .or(Some(scene_name.as_str())),
            );
            let tab = match scene_name.as_str() {
                "rules" | "rule-editor" | "delete-rule" => 1,
                "program"
                | "import-confirm"
                | "reset-confirm"
                | "clear-journal-confirm"
                | "about"
                | "save-error"
                | "journal-empty" => 2,
                _ => 0,
            };
            let save_err = if scene_name == "save-error" {
                Some(crate::data::SHOT_SAVE_ERROR.to_string())
            } else {
                None
            };
            let st = SettingsState::demo(
                tab,
                lang,
                theme.theme_cfg(),
                save_err,
                scene_name == "journal-empty",
            );
            let shot = value("--screenshot");
            if has("--screenshot") && shot.is_none() {
                eprintln!("switcheroo-gpui: --screenshot requires an output PNG path");
                return ExitCode::from(1);
            }
            return run_app(None, Some(st), false, dialog, shot.map(PathBuf::from));
        }
        let theme = ShotTheme::parse(value("--theme").as_deref());
        let lang = match value("--lang").as_deref() {
            Some("en") => LangCfg::En,
            _ => LangCfg::Ru,
        };
        let density = match value("--density").as_deref() {
            Some("large") => PickerDensity::Large,
            _ => PickerDensity::Compact,
        };
        let scale = match value("--scale").as_deref() {
            Some("1.25") => 1.25,
            Some("1.5") => 1.5,
            _ => 1.0,
        };
        let mut state = PickerState::demo(
            scene,
            theme,
            lang,
            density,
            scale,
            has("--remember"),
            has("--favicon"),
        );
        if let Some(path) = value("--screenshot") {
            state.screenshot = Some(PathBuf::from(path));
        } else if has("--screenshot") {
            eprintln!("switcheroo-gpui: --screenshot requires an output PNG path");
            return ExitCode::from(1);
        }
        return run_picker(state);
    }
    const VALUE_FLAGS: [&str; 8] = [
        "--source-exe",
        "--source",
        "--scene",
        "--theme",
        "--lang",
        "--density",
        "--scale",
        "--screenshot",
    ];
    let mut url: Option<String> = None;
    let mut i = 1usize;
    while i < args.len() {
        let a = &args[i];
        if VALUE_FLAGS.contains(&a.as_str()) {
            i += 2;
            continue;
        }
        if a.starts_with('-') {
            i += 1;
            continue;
        }
        if url.is_none() {
            url = Some(a.clone());
        }
        i += 1;
    }
    let Some(url) = url else {
        eprintln!("{USAGE}");
        return ExitCode::from(1);
    };
    let source = value("--source-exe")
        .or_else(|| value("--source"))
        .or_else(source_app::detect_source_exe);
    let force_picker = force_shift || has("--force-picker");
    route_live(&url, source, force_picker)
}
