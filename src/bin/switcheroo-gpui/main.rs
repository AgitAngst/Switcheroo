//! Switcheroo GPUI — отдельный бинарник окна выбора на `anvil-gpui`
//! (этап 1 переноса с egui/anvil-ui). Старый egui-бинарник `switcheroo`
//! остаётся рабочим и собирается рядом.
//!
//! Этап 3: GPUI — основной путь (single-instance/IPC, регистрация, журнал,
//! MRU/правила/позиция пишутся в живом режиме). Демо/снимки `--demo`/
//! `--screenshot`/`--settings-scene` — только на выдуманных данных и без
//! записи (`persist = false`); живой прогон читает/пишет конфиг как egui.
//! Экран настроек (этап 2): три вкладки и диалоги; переход из пикера и
//! обратно — в одном окне (RootView). Живой прогон настроек пишет конфиг
//! как egui-версия; demo/screenshot — без записи (`persist = false`).
//!
//! ```text
//! switcheroo-gpui <url> [--source-exe <path>] [--force-picker]
//! switcheroo-gpui --settings
//! switcheroo --demo --settings-scene browsers|rules|rules-folders|rules-check|program|browser-editor|rule-editor|delete-browser|delete-rule|import-confirm|reset-confirm|clear-journal-confirm|about|help|save-error|journal-empty [--theme light|dark|hc] [--lang ru|en] [--scale 1.0|1.25|1.5]
//! switcheroo --demo [--scene list|collapsed|empty|empty-hidden|search-empty|error|search|help|help-small|help-min|save-error|remember-warning|url-edit|cleaned|wrapped|tie|local-file|long-link] [--theme light|dark|hc] [--lang ru|en] [--density compact|large] [--scale 1.0|1.25|1.5] [--remember] [--favicon]
//! switcheroo-gpui --screenshot <path> [same scene flags]
//! switcheroo-gpui --version | --list-browsers
//! ```

#![recursion_limit = "512"]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(dead_code)]

#[path = "../../browsers.rs"]
mod browsers;
#[path = "../../clipboard.rs"]
mod clipboard;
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
#[path = "../../ipc.rs"]
mod ipc;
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
#[path = "../../single_instance.rs"]
mod single_instance;
#[path = "../../source_app.rs"]
mod source_app;
#[path = "../../updater/mod.rs"]
mod updater;
#[path = "../../updates_core.rs"]
mod updates_gpui;
#[path = "../../url_clean.rs"]
mod url_clean;
#[path = "../../url_rewrite.rs"]
mod url_rewrite;
mod view;
#[path = "../../winhttp.rs"]
mod winhttp;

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

/// Захватить single-instance (идемпотентно в процессе): второй экземпляр
/// пересылает сообщение работающему по IPC и завершается с кодом 0 при
/// успешной записи, иначе поднимает существующее окно и завершается с 1.
///
/// После «Перезапустить» в обновлении новый процесс стартует, когда старый ещё
/// не успел закрыться, поэтому мьютекс ждём до ~3 с, а не выходим сразу. Если
/// же мьютекс держит зависший фоновый экземпляр без окна (окно не открылось
/// или закрылось, а процесс остался), такой экземпляр завершается, чтобы
/// программа снова запускалась и ссылки не терялись.
fn acquire_or_exit_for(message: Option<&ipc::Incoming>) -> Result<(), ExitCode> {
    let sleep = || std::thread::sleep(std::time::Duration::from_millis(100));
    if single_instance::acquire_global().is_ok() {
        ipc::start_server_once();
        return Ok(());
    }
    let after_update = std::env::var_os("SWITCHEROO_AFTER_UPDATE").is_some();
    if after_update {
        // После «Перезапустить» старый экземпляр ещё закрывается и держит
        // мьютекс — ждём его выхода до ~5 с, а не выходим «already running».
        for _ in 0..50 {
            if single_instance::acquire_global().is_ok() {
                ipc::start_server_once();
                return Ok(());
            }
            sleep();
        }
    } else if !single_instance::existing_window_present() {
        // Окна у существующего экземпляра нет: он может ещё стартовать или
        // закрываться — дадим до ~2 с на появление окна или освобождение
        // мьютекса, прежде чем считать его зависшим фоном.
        for _ in 0..20 {
            if single_instance::acquire_global().is_ok() {
                ipc::start_server_once();
                return Ok(());
            }
            if single_instance::existing_window_present() {
                break;
            }
            sleep();
        }
    }
    // Живой экземпляр с окном — передаём ему адрес или поднимаем окно.
    if single_instance::existing_window_present() {
        if let Some(m) = message
            && ipc::send_message(m)
        {
            return Err(ExitCode::SUCCESS);
        }
        single_instance::foreground_existing_window();
        eprintln!("switcheroo-gpui: already running");
        return Err(ExitCode::from(1));
    }
    // Окна нет: это зависший фоновый экземпляр (держит мьютекс).
    eprintln!("switcheroo-gpui: stale background instance without a window; terminating it");
    single_instance::stop_stale_background_instances();
    for _ in 0..30 {
        if single_instance::acquire_global().is_ok() {
            ipc::start_server_once();
            return Ok(());
        }
        sleep();
    }
    // Всё равно не отпустил — работаем без мьютекса, лишь бы окно открылось.
    eprintln!("switcheroo-gpui: single-instance mutex is still held; starting anyway");
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn journal_record_after(
    config: &Settings,
    origin: journal::Source,
    raw_url: &str,
    after_url: &str,
    decision: &str,
    rule_pattern: Option<&str>,
    target_exe: Option<&str>,
    result: &str,
) {
    if !config.journal_enabled {
        return;
    }
    journal::record(&journal::JournalEntry::now(
        origin,
        raw_url,
        after_url,
        decision,
        rule_pattern,
        target_exe,
        result,
    ));
}

#[allow(clippy::too_many_arguments)]
fn journal_record(
    config: &Settings,
    origin: journal::Source,
    raw_url: &str,
    prepared: &Prepared,
    decision: &str,
    rule_pattern: Option<&str>,
    target_exe: Option<&str>,
    result: &str,
) {
    if !config.journal_enabled {
        return;
    }
    journal_record_after(
        config,
        origin,
        raw_url,
        &prepared.cleaned.url,
        decision,
        rule_pattern,
        target_exe,
        result,
    );
}

/// Путь снимка: значение `--screenshot` — файл `.png` или каталог (тогда
/// файл сцены внутри него, как у egui-снимков).
fn screenshot_path(value: &str, scene_name: &str) -> PathBuf {
    let path = PathBuf::from(value);
    let is_dir = path.is_dir() || !value.to_lowercase().ends_with(".png");
    if is_dir {
        path.join(format!("{scene_name}.png"))
    } else {
        path
    }
}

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
    match route_outcome(&raw_url, source, force, journal::Source::Cli) {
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
    // Следы самообновления (`*.old-<время>`, папка загрузки) убираются при любом
    // обычном запуске — не только при открытии настроек: после перезапуска
    // обновлённый exe стартует без настроек (окном выбора) и старый exe должен
    // исчезнуть. Демо/снимки файлы рядом с exe не трогают.
    let demo_run =
        picker.as_ref().is_some_and(|p| p.demo) || settings_state.as_ref().is_some_and(|s| s.demo);
    if !demo_run {
        crate::updater::cleanup();
    }
    let (config, kit) = if let Some(p) = &picker {
        let plan = p.window_plan();
        let zoom_enum = if (p.zoom - 1.25).abs() < 0.01 {
            Zoom::P125
        } else if (p.zoom - 1.5).abs() < 0.01 {
            Zoom::P150
        } else {
            Zoom::P100
        };
        // План — по содержимому; окну нужно содержимое плюс клиентская
        // шапка кита (высота окна = plan + TITLEBAR_H, см. model).
        let bounds = plan.3.map(|[x, y]| {
            Bounds::new(
                point(px(x), px(y)),
                size(
                    px(plan.0 * p.zoom),
                    px(model::window_h_with_titlebar(plan.1) * p.zoom),
                ),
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
                height: model::window_h_with_titlebar(plan.1),
                min_width: plan.0,
                min_height: model::window_h_with_titlebar(180.0),
                max_width: Some(plan.0),
                max_height: Some(model::window_h_with_titlebar(plan.2)),
                bounds,
                always_on_top: true,
                skip_taskbar: true,
                icon_path: embedded_icon_path(),
                resizable: false,
                client_chrome: true,
                background: None,
                zoom: zoom_enum,
            },
            kit_settings(p),
        )
    } else {
        let st = settings_state
            .as_ref()
            .expect("run_app without picker needs settings");
        let zoom_enum = if (st.zoom() - 1.25).abs() < 0.01 {
            Zoom::P125
        } else if (st.zoom() - 1.5).abs() < 0.01 {
            Zoom::P150
        } else {
            Zoom::P100
        };
        (
            WindowConfig {
                title: if st.demo {
                    "Switcheroo screenshots".into()
                } else {
                    "Switcheroo".into()
                },
                width: 440.0,
                height: model::window_h_with_titlebar(st.config.settings_window_height()),
                min_width: 440.0,
                min_height: model::window_h_with_titlebar(300.0),
                max_width: Some(440.0),
                max_height: Some(model::window_h_with_titlebar(720.0)),
                bounds: None,
                always_on_top: false,
                skip_taskbar: false,
                icon_path: embedded_icon_path(),
                resizable: true,
                client_chrome: true,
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
        root.update(cx, |view, cx| view.link_slots(root.clone(), cx));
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

fn direct_launch_app(
    config: &Settings,
    full: &[Browser],
    target: &str,
    profile: Option<&rules::ProfileRef>,
    launch_url: &str,
) -> Result<(), (String, bool)> {
    let browser = full
        .iter()
        .find(|b| normalize_exe(&b.exe) == target)
        .ok_or_else(|| (format!("browser not found: {target}"), false))?;
    if !browser.exists {
        return Err((
            format!("browser executable missing: {}", browser.exe),
            false,
        ));
    }
    let disc = discovered_for(config, browser);
    let prefs = config.profiles_for(target).cloned();
    let rule = synthetic_rule(target, profile.cloned());
    let (status, resolved) = profiles::resolve_rule(&rule, &disc, prefs.as_ref());
    if status != profiles::RuleResolve::Launch {
        return Err(("profile not found".into(), false));
    }
    let is_custom = config
        .custom
        .iter()
        .any(|c| config::custom_norm(&c.command) == target);
    match profiles::app_gate_resolved(&resolved, &disc, &browser.exe, is_custom, true) {
        profiles::AppGate::Allowed => {}
        profiles::AppGate::BlockedByContainer => {
            return Err(("app window in a container is unavailable".into(), false));
        }
        profiles::AppGate::BlockedUnknownBrowser => {
            return Err(("app window is unavailable for this browser".into(), false));
        }
    }
    browsers::launch_app_choice(
        browser,
        launch_url,
        &resolved.args,
        &browsers::current_env(),
    )
    .map(|_| ())
    .map_err(|e| (e.to_string(), true))
}

/// Окно выбора без адреса (запуск exe без ссылки): список браузеров, клик
/// открывает браузер со стартовой страницей. Правила, MRU и «Запоминать»
/// для пустого адреса не действуют; журнал не пишется (`prepared` пуст).
fn empty_picker_state(origin: journal::Source) -> PickerState {
    let config = Settings::load();
    let prepared = Prepared::prepare("", &config, None, true);
    let found = registry::discover();
    let empty_reason = config::picker_empty_reason(&found, &config);
    let picked = config::effective_browsers(found, &config, false);
    PickerState::live(
        prepared,
        picked,
        config,
        0,
        None,
        empty_reason,
        None,
        origin,
    )
}

fn route_outcome(
    raw_url: &str,
    source_exe: Option<String>,
    force_picker: bool,
    origin: journal::Source,
) -> RouteOutcome {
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
    let mut prepared = Prepared::prepare(raw_url, &config, source_exe, force_picker);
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
        let journal_file = |decision: &str, target: Option<&str>, result: &str| {
            if config.journal_enabled {
                journal::record(&journal::JournalEntry::now(
                    origin,
                    "",
                    &prepared.cleaned.url,
                    decision,
                    None,
                    target,
                    result,
                ));
            }
        };
        if !prepared.force_picker
            && let Some(rule) = &rule
        {
            match direct_launch(
                &config,
                &full,
                &rule.target,
                rule.profile.as_ref(),
                &launch_url,
            ) {
                Ok(()) => {
                    journal_file(
                        journal::DECISION_RULE,
                        Some(&rule.target),
                        journal::RESULT_LAUNCHED,
                    );
                    return RouteOutcome::Done(0);
                }
                Err(err) => {
                    eprintln!("switcheroo-gpui: folder rule launch failed: {err}");
                    journal_file(
                        journal::DECISION_RULE,
                        Some(&rule.target),
                        journal::RESULT_FAILED,
                    );
                }
            }
        }
        journal_file(
            if rule.is_some() {
                journal::DECISION_RULE
            } else {
                journal::DECISION_PICKER
            },
            rule.as_ref().map(|r| r.target.as_str()),
            journal::RESULT_PICKER,
        );
        let preselect = rule
            .as_ref()
            .and_then(|r| preselect_choice(&picked, &config, &r.target, r.profile.as_ref()));
        let (selected, choice) = match preselect {
            Some((i, c)) => (i, Some(c)),
            None => (0, None),
        };
        let app_preselect: Option<model::AppPreselectData> = None;
        let state = PickerState::live(
            prepared,
            picked,
            config,
            selected,
            choice,
            empty_reason,
            app_preselect,
            origin,
        );
        return RouteOutcome::Picker(Box::new(state));
    }
    let lower = url.to_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        let resolution =
            rules::resolution_for_url_source(&url, &config.rules, prepared.source_exe.as_deref());
        // Этап после правила (замена/протокол): тот же расчёт, что запуск egui.
        let staged_hit = if url_rewrite::stage_applies(config.ask_on_rule_tie, resolution.is_tie())
        {
            resolution
                .winner_rule()
                .map(|rule| (rule, rules::stage_for_rule(&url, rule)))
        } else {
            None
        };
        if let Some((rule, outcome)) = &staged_hit
            && rule.action == rules::RuleAction::Open
            && !prepared.force_picker
        {
            match outcome {
                url_rewrite::StageOutcome::Protocol { .. } => {
                    let proto_url = outcome.direct_url().unwrap_or_default().to_string();
                    let prefix = rule.protocol.as_deref().unwrap_or_default();
                    match url_rewrite::open_protocol_url(&proto_url, prefix) {
                        Ok(()) => {
                            journal_record_after(
                                &config,
                                origin,
                                raw_url,
                                &proto_url,
                                journal::DECISION_RULE,
                                Some(&rule.pattern),
                                None,
                                journal::RESULT_LAUNCHED,
                            );
                            return RouteOutcome::Done(0);
                        }
                        Err(err) => {
                            eprintln!("switcheroo-gpui: protocol launch failed: {err}");
                            journal_record_after(
                                &config,
                                origin,
                                raw_url,
                                &proto_url,
                                journal::DECISION_RULE,
                                Some(&rule.pattern),
                                None,
                                journal::RESULT_FAILED,
                            );
                            journal_record(
                                &config,
                                origin,
                                raw_url,
                                &prepared,
                                journal::DECISION_RULE,
                                Some(&rule.pattern),
                                Some(&rule.target),
                                journal::RESULT_PICKER,
                            );
                            let (selected, choice) = (0, None);
                            let app_preselect = None;
                            let state = PickerState::live(
                                prepared,
                                picked,
                                config,
                                selected,
                                choice,
                                empty_reason,
                                app_preselect,
                                origin,
                            );
                            return RouteOutcome::Picker(Box::new(state));
                        }
                    }
                }
                url_rewrite::StageOutcome::Invalid { reason } => {
                    eprintln!("switcheroo-gpui: rule stage failed: {reason:?}");
                    journal_record(
                        &config,
                        origin,
                        raw_url,
                        &prepared,
                        journal::DECISION_RULE,
                        Some(&rule.pattern),
                        Some(&rule.target),
                        journal::RESULT_FAILED,
                    );
                    journal_record(
                        &config,
                        origin,
                        raw_url,
                        &prepared,
                        journal::DECISION_RULE,
                        Some(&rule.pattern),
                        Some(&rule.target),
                        journal::RESULT_PICKER,
                    );
                    let preselect =
                        preselect_choice(&picked, &config, &rule.target, rule.profile.as_ref());
                    let (selected, choice) = match preselect {
                        Some((i, c)) => (i, Some(c)),
                        None => (0, None),
                    };
                    let app_preselect = None;
                    let state = PickerState::live(
                        prepared,
                        picked,
                        config,
                        selected,
                        choice,
                        empty_reason,
                        app_preselect,
                        origin,
                    );
                    return RouteOutcome::Picker(Box::new(state));
                }
                url_rewrite::StageOutcome::Http { .. } | url_rewrite::StageOutcome::NoStage => {}
            }
        }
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
            no_match::RouteDecision::Suppress => {
                let winner = resolution.winner_rule();
                journal_record(
                    &config,
                    origin,
                    raw_url,
                    &prepared,
                    journal::DECISION_RULE,
                    winner.map(|r| r.pattern.as_str()),
                    winner.map(|r| r.target.as_str()),
                    journal::RESULT_SUPPRESSED,
                );
                return RouteOutcome::Done(0);
            }
            no_match::RouteDecision::Direct {
                target,
                profile,
                cause,
                app_window,
            } => {
                let launch_url_direct = match (&staged_hit, cause) {
                    (
                        Some((
                            _,
                            url_rewrite::StageOutcome::Http {
                                url: staged_url, ..
                            },
                        )),
                        no_match::DirectCause::Rule,
                    ) => staged_url.clone(),
                    _ => launch_url.clone(),
                };
                let direct_result = if app_window {
                    direct_launch_app(
                        &config,
                        &full,
                        &target,
                        profile.as_ref(),
                        &launch_url_direct,
                    )
                } else {
                    direct_launch(
                        &config,
                        &full,
                        &target,
                        profile.as_ref(),
                        &launch_url_direct,
                    )
                    .map_err(|e| (e, false))
                };
                match direct_result {
                    Ok(()) => {
                        if !app_window {
                            journal_record(
                                &config,
                                origin,
                                raw_url,
                                &prepared,
                                journal::direct_decision_label(cause),
                                (cause == no_match::DirectCause::Rule)
                                    .then(|| resolution.winner_rule())
                                    .flatten()
                                    .map(|r| r.pattern.as_str()),
                                Some(target.as_str()),
                                journal::RESULT_LAUNCHED,
                            );
                        }
                        return RouteOutcome::Done(0);
                    }
                    Err((err, spawned)) => {
                        eprintln!("switcheroo-gpui: direct launch failed: {err}");
                        if !app_window {
                            journal_record(
                                &config,
                                origin,
                                raw_url,
                                &prepared,
                                journal::direct_decision_label(cause),
                                (cause == no_match::DirectCause::Rule)
                                    .then(|| resolution.winner_rule())
                                    .flatten()
                                    .map(|r| r.pattern.as_str()),
                                Some(target.as_str()),
                                journal::RESULT_FAILED,
                            );
                        }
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
                        if cause == no_match::DirectCause::Rule
                            && let Some((_, outcome)) = &staged_hit
                        {
                            prepared.staged_launch = outcome.picker_http_url();
                        }
                        let app_preselect = if app_window
                            && spawned
                            && !failed.1.as_ref().is_some_and(|pr| pr.container.is_some())
                        {
                            picked
                                .iter()
                                .position(|b| normalize_exe(&b.exe) == failed.0)
                                .map(|i| model::AppPreselectData {
                                    browser: i,
                                    profile: failed.1.clone(),
                                })
                        } else {
                            None
                        };
                        let state = PickerState::live(
                            prepared,
                            picked,
                            config,
                            selected,
                            choice,
                            empty_reason,
                            app_preselect,
                            origin,
                        );
                        return RouteOutcome::Picker(Box::new(state));
                    }
                }
            }
            no_match::RouteDecision::Picker {
                preselect,
                app_window,
                reason,
            } => {
                let label = journal::picker_decision_label(
                    reason,
                    resolution.winner_rule().is_some(),
                    config.no_match,
                );
                let rule_pattern = if label == journal::DECISION_RULE_TIE {
                    resolution
                        .tied_rules()
                        .first()
                        .map(|hit| hit.rule.pattern.as_str())
                } else if label == journal::DECISION_RULE {
                    resolution.winner_rule().map(|r| r.pattern.as_str())
                } else {
                    None
                };
                journal_record(
                    &config,
                    origin,
                    raw_url,
                    &prepared,
                    label,
                    rule_pattern,
                    preselect.as_ref().map(|pre| pre.target.as_str()),
                    journal::RESULT_PICKER,
                );
                if let Some((_, outcome)) = &staged_hit {
                    prepared.staged_launch = outcome.picker_http_url();
                }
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
                let app_preselect = if app_window {
                    preselect.as_ref().and_then(|pre| {
                        if pre
                            .profile
                            .as_ref()
                            .is_some_and(|pr| pr.container.is_some())
                        {
                            return None;
                        }
                        let idx = picked
                            .iter()
                            .position(|b| normalize_exe(&b.exe) == pre.target)?;
                        let is_custom = config
                            .custom
                            .iter()
                            .any(|c| config::custom_norm(&c.command) == pre.target);
                        profiles::app_window_supported(&picked[idx].exe, is_custom).then_some(
                            model::AppPreselectData {
                                browser: idx,
                                profile: pre.profile.clone(),
                            },
                        )
                    })
                } else {
                    None
                };
                let state = PickerState::live(
                    prepared,
                    picked,
                    config,
                    selected,
                    choice,
                    empty_reason,
                    app_preselect,
                    origin,
                );
                return RouteOutcome::Picker(Box::new(state));
            }
        }
    }
    journal_record(
        &config,
        origin,
        raw_url,
        &prepared,
        journal::DECISION_PICKER,
        None,
        None,
        journal::RESULT_PICKER,
    );
    let state = PickerState::live(
        prepared,
        picked,
        config,
        0,
        None,
        empty_reason,
        None,
        origin,
    );
    RouteOutcome::Picker(Box::new(state))
}

fn route_live(
    raw_url: &str,
    source_exe: Option<String>,
    force_picker: bool,
    origin: journal::Source,
) -> ExitCode {
    match route_outcome(raw_url, source_exe, force_picker, origin) {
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

const USAGE: &str = "switcheroo — GPUI browser picker\n\
 usage:\n\
  switcheroo <url> [--source-exe <path>] [--force-picker]\n\
  switcheroo --settings\n\
  switcheroo --demo --settings-scene browsers|rules|rules-folders|rules-check|program|browser-editor|rule-editor|delete-browser|delete-rule|import-confirm|reset-confirm|clear-journal-confirm|about|help|save-error|journal-empty [--theme light|dark|hc] [--lang ru|en] [--scale 1.0|1.25|1.5]\n\
  switcheroo --demo [--scene list|collapsed|empty|empty-hidden|search-empty|error|search|help|help-small|help-min|save-error|remember-warning|url-edit|cleaned|wrapped|tie|local-file|long-link] [--theme light|dark|hc] [--lang ru|en] [--density compact|large] [--scale 1.0|1.25|1.5] [--remember] [--favicon]\n\
  switcheroo --screenshot <path.png|dir> [same scene flags]\n\
  switcheroo --version | --list-browsers | --doctor | --register | --unregister | --clipboard";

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
        println!("switcheroo {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if has("--doctor") {
        return doctor::run();
    }
    if has("--register") {
        return match std::env::current_exe() {
            Ok(exe) => match registry::register(&exe) {
                Ok(()) => {
                    println!(
                        "Registered Switcheroo as the http/https handler for this user (HKCU)."
                    );
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("switcheroo: registration failed: {err}");
                    ExitCode::from(1)
                }
            },
            Err(err) => {
                eprintln!("switcheroo: registration failed: {err}");
                ExitCode::from(1)
            }
        };
    }
    if has("--unregister") {
        return match registry::unregister() {
            Ok(()) => {
                println!("Removed the Switcheroo http/https handler registration (HKCU).");
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("switcheroo: unregister failed: {err}");
                ExitCode::from(1)
            }
        };
    }
    if has("--list-browsers") {
        return list_browsers();
    }
    let demo_requested_early = has("--demo")
        || has("--screenshot")
        || value("--scene").is_some()
        || value("--settings-scene").is_some();
    if has("--settings") && !demo_requested_early {
        // Источник для пересылки — до захвата singleton и любого окна.
        let forward = pick_url_arg(&args).map(|u| {
            let mut message = ipc::Incoming::with_source(u, source_app::detect_source_exe());
            message.force_picker = force_shift;
            message
        });
        if let Err(code) = acquire_or_exit_for(forward.as_ref()) {
            return code;
        }
        let st = SettingsState::new_live(Settings::load());
        return run_app(None, Some(st), false, DialogKind::None, None);
    }
    if has("--clipboard") && !demo_requested_early {
        return run_clipboard();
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
                "rules" | "rules-folders" | "rules-check" | "rule-editor" | "delete-rule" => 1,
                "program"
                | "import-confirm"
                | "reset-confirm"
                | "clear-journal-confirm"
                | "about"
                | "save-error"
                | "journal-empty"
                | "help" => 2,
                _ => 0,
            };
            let save_err = if scene_name == "save-error" {
                Some(crate::data::SHOT_SAVE_ERROR.to_string())
            } else {
                None
            };
            let mut st = SettingsState::demo(
                tab,
                lang,
                theme.theme_cfg(),
                save_err,
                scene_name == "journal-empty",
            );
            st.rules_section = match scene_name.as_str() {
                "rules-folders" => 1,
                "rules-check" => 2,
                _ => 0,
            };
            st.zoom_override = Some(match value("--scale").as_deref() {
                Some("1.25") => 1.25,
                Some("1.5") => 1.5,
                _ => 1.0,
            });
            let shot = value("--screenshot");
            if has("--screenshot") && shot.is_none() {
                eprintln!("switcheroo-gpui: --screenshot requires an output PNG path or directory");
                return ExitCode::from(1);
            }
            return run_app(
                None,
                Some(st),
                false,
                dialog,
                shot.map(|s| screenshot_path(&s, scene_name.as_str())),
            );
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
            state.screenshot = Some(screenshot_path(&path, scene.name()));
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
    match url {
        Some(url) => {
            let mut message = ipc::Incoming::with_source(
                url.clone(),
                value("--source-exe")
                    .or_else(|| value("--source"))
                    .or_else(source_app::detect_source_exe),
            );
            message.force_picker = force_shift || has("--force-picker");
            if let Err(code) = preflight_file_url(&mut message) {
                return code;
            }
            if let Err(code) = acquire_or_exit_for(Some(&message)) {
                return code;
            }
            route_live(
                &message.url.clone(),
                message.source_exe.clone(),
                message.force_picker,
                journal::Source::Cli,
            )
        }
        None => {
            // Запуск без адреса (решение владельца 15.12.2026): всегда окно
            // выбора без адреса (клик открывает браузер со стартовой
            // страницей). Буфер обмена здесь не читается — ссылку из него
            // окно показывало без спроса; для неё есть отдельный режим
            // `--clipboard`.
            if let Err(code) = acquire_or_exit_for(None) {
                return code;
            }
            run_picker(empty_picker_state(journal::Source::Cli))
        }
    }
}

/// Вид отказа локального файла для сообщения пользователю (как egui).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileRejectKind {
    Disabled,
    Folder,
    Missing,
}

fn file_reject_text(kind: FileRejectKind, lang: config::LangCfg, path: &str) -> String {
    let shown = elide_path_for_message(path);
    match (kind, lang) {
        (FileRejectKind::Disabled, config::LangCfg::Ru) => "Локальные файлы отключены.\n\nВключите «Открывать HTML-файлы» в разделе «Ссылки», чтобы открывать локальные файлы .html/.htm и адреса file:// в окне выбора.".to_string(),
        (FileRejectKind::Disabled, config::LangCfg::En) => {
            "Local files are disabled.\n\nTurn on “Open HTML files” under Links to open local .html/.htm files and file:// addresses in the picker.".to_string()
        }
        (FileRejectKind::Folder, config::LangCfg::Ru) => format!(
            "Это папка, а не файл .html.\n\nНужен существующий локальный файл с расширением .html или .htm:\n{shown}"
        ),
        (FileRejectKind::Folder, config::LangCfg::En) => format!(
            "This is a folder, not an .html file.\n\nAn existing local file with the .html or .htm extension is required:\n{shown}"
        ),
        (FileRejectKind::Missing, config::LangCfg::Ru) => format!(
            "Файл не найден или не поддерживается.\n\nНужен существующий локальный файл .html или .htm (сетевые UNC-пути не принимаются):\n{shown}"
        ),
        (FileRejectKind::Missing, config::LangCfg::En) => format!(
            "The file was not found or is not supported.\n\nAn existing local .html or .htm file is required (network UNC paths are rejected):\n{shown}"
        ),
    }
}

fn elide_path_for_message(path: &str) -> String {
    let chars: Vec<char> = path.chars().collect();
    if chars.len() <= 160 {
        path.to_string()
    } else {
        format!(
            "{}…{}",
            chars[..78].iter().collect::<String>(),
            chars[chars.len() - 78..].iter().collect::<String>()
        )
    }
}

/// Отказ локального файла на входе CLI: строка в журнал и диалог (релиз без консоли).
fn notify_file_rejected(kind: FileRejectKind, lang: config::LangCfg, path: &str) {
    match kind {
        FileRejectKind::Disabled => {
            eprintln!("switcheroo-gpui: local-file links are disabled in settings")
        }
        FileRejectKind::Folder => {
            eprintln!("switcheroo-gpui: a folder is not a local .html file: {path}")
        }
        FileRejectKind::Missing => {
            eprintln!("switcheroo-gpui: local file is missing or not allowed: {path}")
        }
    }
    show_message_box(&file_reject_text(kind, lang, path));
}

fn show_message_box(text: &str) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MessageBoxW,
        };
        let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
        let body = wide(text);
        let title = wide("Switcheroo");
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                body.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONWARNING | MB_SETFOREGROUND,
            );
        }
    }
    #[cfg(not(windows))]
    {
        eprintln!("switcheroo-gpui: {text}");
    }
}

/// Предварительный гейт локального файла на CLI-входе (как egui run_url):
/// отказ — диалог до захвата singleton; готовый относительный путь
/// абсолютизируется от cwd отправителя до пересылки по IPC.
fn preflight_file_url(message: &mut ipc::Incoming) -> Result<(), ExitCode> {
    let gate_config = Settings::load();
    let cwd = std::env::current_dir().ok();
    match crate::file_link::gate(&message.url, gate_config.local_files, cwd.as_deref()) {
        crate::file_link::FileGate::Disabled => {
            notify_file_rejected(
                FileRejectKind::Disabled,
                gate_config.language,
                &message.url.clone(),
            );
            Err(ExitCode::from(1))
        }
        crate::file_link::FileGate::Rejected => {
            let kind = if crate::file_link::existing_directory_input(&message.url, cwd.as_deref()) {
                FileRejectKind::Folder
            } else {
                FileRejectKind::Missing
            };
            let url = message.url.clone();
            notify_file_rejected(kind, gate_config.language, &url);
            Err(ExitCode::from(1))
        }
        crate::file_link::FileGate::NotFile => Ok(()),
        crate::file_link::FileGate::Ready(_) => {
            if let Some(absolute) =
                crate::file_link::absolute_launch_url(&message.url, cwd.as_deref())
            {
                message.url = absolute;
            }
            Ok(())
        }
    }
}

/// Иконка окна из встроенных байтов `app.ico`: пишется во временный файл
/// один раз (кит принимает только путь; compile-time путь на машине
/// пользователя не существует).
fn embedded_icon_path() -> Option<PathBuf> {
    const ICON: &[u8] = include_bytes!("../../../assets/icon/app.ico");
    let dir = std::env::temp_dir().join("switcheroo-gpui");
    let path = dir.join("app.ico");
    if !path.exists() {
        if std::fs::create_dir_all(&dir).is_err() {
            return None;
        }
        if std::fs::write(&path, ICON).is_err() {
            return None;
        }
    }
    Some(path)
}

fn pick_url_arg(args: &[String]) -> Option<String> {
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
        return Some(a.clone());
    }
    None
}

fn run_clipboard() -> ExitCode {
    let text = match clipboard::read_clipboard_text() {
        Ok(text) => text,
        Err(err) => {
            eprintln!("switcheroo: clipboard: {err}");
            return ExitCode::from(1);
        }
    };
    match clipboard::parse_clipboard_url(&text) {
        Ok(url) => {
            let message = clipboard::message_for(url);
            if let Err(code) = acquire_or_exit_for(Some(&message)) {
                return code;
            }
            route_live(
                &message.url.clone(),
                message.source_exe.clone(),
                message.force_picker,
                journal::Source::Clipboard,
            )
        }
        Err(err) => {
            eprintln!("switcheroo: clipboard: {err}");
            ExitCode::from(1)
        }
    }
}
