//! Экран окна выбора на компонентах anvil-gpui: шапка, правка адреса,
//! индикатор очистки/обёртки, ничья, поиск, список ListRow+rows_ext,
//! карточка «Запоминать», ошибки, футер и панель «Все клавиши».

use std::collections::HashMap;
use std::process::Child;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anvil_gpui::a11y::tab_stop_handle;
use anvil_gpui::bootstrap::current_palette;
use anvil_gpui::fields::{KeyHints, key_hints_name};
use anvil_gpui::focus_ring;
use anvil_gpui::gpui::prelude::*;
use anvil_gpui::gpui::{
    AccessibleAction, AnyView, ClickEvent, ClipboardItem, Context, Div, ElementId, Entity,
    FocusHandle, Hsla, KeyDownEvent, ObjectFit, Pixels, Render, RenderImage, Role, ScrollHandle,
    SharedString, Stateful, Toggled, WeakEntity, Window, div, img, px,
};
use anvil_gpui::help::{HelpItem, HelpPanel};
use anvil_gpui::icons::Icon;
use anvil_gpui::palette::Palette;
use anvil_gpui::rows::ListRow;
use anvil_gpui::rows_ext::{MaskKind, MaskSpec, RasterIcon, RowVariant, row_accessible_name};
use anvil_gpui::surfaces::surface_border;
use anvil_gpui::typography::{BODY, Role as TextRole};
use anvil_gpui::{Button, EmptyState, IconButton, Lang, TextInput, Tone};

use crate::browsers::{self, normalize_exe};
use crate::config::{LangCfg, PickerDensity};
use crate::data::{self, TIE_LINE_MAX_CHARS};
use crate::favicon::{self, FaviconLookup};
use crate::model::{
    self, CLEANED_ZONE_H, EMPTY_BLOCK_H, EMPTY_SEARCH_BLOCK_H, HEADER_EDIT_H, HEADER_INNER_H,
    HEADER_INNER_SEARCH_H, HINT_ZONE_H, LIST_GAP_GROUP, LIST_GAP_INNER, LaunchError, PANEL_PAD,
    PREVIEW_ZONE_H, PickerState, Segment, URL_EDIT_ERROR_H, WARNING_ZONE_H,
};
use crate::profiles::{self, Choice, ChoiceKind};
use crate::settings_data::{fill1, text};
use data::tr_key;

fn col(color: anvil_gpui::gpui::Rgba) -> Hsla {
    color.into()
}

fn zp(zoom: f32, value: f32) -> Pixels {
    px(value * zoom)
}

fn sub_indent(kind: ChoiceKind, icon_slot: f32) -> f32 {
    match kind {
        ChoiceKind::Profile => 8.0,
        ChoiceKind::Container => 16.0 + icon_slot,
        ChoiceKind::Browser => 0.0,
    }
}

fn selection_palette(mut palette: Palette, selected: bool) -> Palette {
    if selected && palette.border_strong != palette.text {
        // Anvil закрашивает вырезы глаз поверх маски фоном строки. Он должен быть непрозрачным.
        palette.raised = palette.badge_fill(palette.accent);
    }
    palette
}

/// Действие клика/активации — одно ядро для мыши, a11y и клавиатуры.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ClickAction {
    Pencil,
    Pin,
    Search,
    Gear,
    Cleaned,
    LinkMode,
    TieToggle,
    Remember,
    RememberInfo,
    HelpOpen,
    EmptySettings,
    ErrorRetry,
    ErrorChooseOther,
    SaveRetry,
    SaveClose,
    RowConfirm(usize),
    RowMask(usize),
    RowExpand(usize),
    RowFolder(usize),
    UpdateInstall,
    UpdateSkip(String),
    UpdateLater,
    UpdateRestart,
    UpdateHide,
    UpdateRetry,
}

/// Успешная передача в открытое окно может завершиться кодом 0.
/// Если процесс продолжает работать, ждём только до общего срока проверки.
#[derive(Debug, PartialEq, Eq)]
enum FirefoxStartup {
    Wait(Duration),
    Accepted,
    Failed(i32),
}

impl FirefoxStartup {
    const TIMEOUT: Duration = Duration::from_millis(300);

    fn observe(code: Option<i32>, remaining: Duration) -> Self {
        match code {
            Some(0) => Self::Accepted,
            Some(code) => Self::Failed(code),
            None if remaining.is_zero() => Self::Accepted,
            None => Self::Wait(remaining.min(Duration::from_millis(15))),
        }
    }
}

/// Состояние баннера обновления в окне выбора (строка — дословно как в
/// настройках; версия нужна только кнопке пропуска).
#[derive(PartialEq)]
enum UpdateBannerKind {
    Available(String),
    Downloading,
    Ready,
    FailedRetry,
}

struct UpdateBannerInfo {
    line: String,
    kind: UpdateBannerKind,
}

#[derive(Clone)]
struct RowModel {
    idx: usize,
    digit: Option<usize>,
    name: String,
    details: Vec<(String, Tone)>,
    has_expand: bool,
    expanded: bool,
    expand_label: String,
    mask: MaskSpec,
    tooltip: String,
    accessible: String,
    is_browser: bool,
    browser_idx: usize,
    icon: Option<RasterIcon>,
    icon_slot: bool,
    base_h: f32,
    name_size: f32,
    secondary_name: Option<String>,
}

struct TooltipView {
    text: SharedString,
    palette: Palette,
}

impl Render for TooltipView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .bg(col(self.palette.popup))
            .shadow(vec![self.palette.popup_shadow()])
            .border_1()
            .border_color(col(self.palette.border_strong))
            .rounded(px(anvil_gpui::sizes::RADIUS_CARD))
            .px(px(anvil_gpui::sizes::GAP_X))
            .py(px(anvil_gpui::sizes::GAP_Y))
            .font(BODY.font())
            .text_size(BODY.size_px())
            .text_color(col(self.palette.text))
            .child(self.text.clone())
    }
}

pub(crate) fn attach_tooltip(el: Stateful<Div>, hint: String, palette: Palette) -> Stateful<Div> {
    el.tooltip(move |_window, cx| {
        let text = hint.clone();
        AnyView::from(cx.new(|_| TooltipView {
            text: text.into(),
            palette,
        }))
    })
}

fn rgba_render_image(rgba: &[u8], w: u32, h: u32) -> Option<Arc<RenderImage>> {
    if w == 0 || h == 0 || rgba.len() != (w as usize) * (h as usize) * 4 {
        return None;
    }
    let mut bgra = rgba.to_vec();
    for px in bgra.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    let buffer = image::RgbaImage::from_raw(w, h, bgra)?;
    let frame = image::Frame::new(buffer);
    Some(Arc::new(RenderImage::new(vec![frame])))
}

fn synthetic_favicon_rgba() -> Vec<u8> {
    let mut rgba = vec![0u8; 32 * 32 * 4];
    for i in 0..32 * 32 {
        let (x, y) = (i % 32, i / 32);
        let c = if (10..22).contains(&x) && (10..22).contains(&y) {
            [255, 255, 255, 255]
        } else {
            [209, 26, 142, 255]
        };
        rgba[i * 4..i * 4 + 4].copy_from_slice(&c);
    }
    rgba
}

fn synthetic_avatar_rgba(base: [u8; 4]) -> Vec<u8> {
    let dark = [base[0] / 2, base[1] / 2, base[2] / 2, 255];
    let mut out = vec![0u8; 32 * 32 * 4];
    for i in 0..32 * 32 {
        let (x, y) = (i % 32, i / 32);
        let c = if x < 2 || y < 2 || x >= 30 || y >= 30 {
            dark
        } else {
            base
        };
        out[i * 4..i * 4 + 4].copy_from_slice(&c);
    }
    out
}

/// Выдуманный значок демо-браузера (сцены): цветная плитка с полосой.
fn synthetic_icon_rgba(index: usize) -> Vec<u8> {
    const COLORS: [[u8; 3]; 6] = [
        [74, 111, 200],
        [46, 168, 138],
        [200, 120, 64],
        [150, 90, 190],
        [190, 74, 110],
        [70, 150, 200],
    ];
    let c = COLORS[index % COLORS.len()];
    let mut out = vec![0u8; 32 * 32 * 4];
    for y in 0..32i32 {
        for x in 0..32i32 {
            let i = ((y * 32 + x) * 4) as usize;
            let band = (10..22).contains(&x) && (8..24).contains(&y);
            let inner = (x - 16).pow(2) + (y - 16).pow(2) <= 72;
            let rgb = if inner {
                [255, 255, 255]
            } else if band {
                [
                    (c[0] as u16 + 40).min(255) as u8,
                    (c[1] as u16 + 40).min(255) as u8,
                    (c[2] as u16 + 40).min(255) as u8,
                ]
            } else {
                c
            };
            out[i..i + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
    }
    out
}

/// Точка цвета контейнера (цвет из containers.json) на прозрачном фоне.
fn container_dot_rgba(rgb: (u8, u8, u8)) -> Vec<u8> {
    let mut out = vec![0u8; 32 * 32 * 4];
    for y in 0..32 {
        for x in 0..32 {
            let dx = x - 16;
            let dy = y - 16;
            if dx * dx + dy * dy <= 13 * 13 {
                let i = ((y * 32 + x) * 4) as usize;
                out[i..i + 4].copy_from_slice(&[rgb.0, rgb.1, rgb.2, 255]);
            }
        }
    }
    out
}

pub(crate) struct PickerView {
    pub(crate) state: PickerState,
    checking_launch: bool,
    root_slot: crate::settings_view::RootSlot,
    root_focus: FocusHandle,
    focus_pencil: FocusHandle,
    focus_pin: FocusHandle,
    focus_search_btn: FocusHandle,
    focus_gear: FocusHandle,
    focus_cleaned: FocusHandle,
    focus_link_mode: FocusHandle,
    focus_tie: FocusHandle,
    focus_search: FocusHandle,
    focus_url: FocusHandle,
    focus_remember: FocusHandle,
    focus_remember_info: FocusHandle,
    focus_help_btn: FocusHandle,
    focus_empty_settings: FocusHandle,
    focus_error_retry: FocusHandle,
    focus_error_choose: FocusHandle,
    focus_save_retry: FocusHandle,
    focus_save_close: FocusHandle,
    focus_update_install: FocusHandle,
    focus_update_skip: FocusHandle,
    focus_update_later: FocusHandle,
    focus_update_restart: FocusHandle,
    focus_update_hide: FocusHandle,
    focus_update_retry: FocusHandle,
    row_focus: HashMap<String, FocusHandle>,
    help_handles: Vec<FocusHandle>,
    search_input: Entity<TextInput>,
    url_input: Entity<TextInput>,
    list_scroll: ScrollHandle,
    help_scroll: ScrollHandle,
    icons: HashMap<String, Option<RasterIcon>>,
    avatars: HashMap<String, Option<RasterIcon>>,
    favicon_key: String,
    favicon_rgba: Option<Vec<u8>>,
    favicon_gen: u64,
    /// Для сохранения позиции при закрытии крестиком, когда Window уже недоступно.
    #[cfg(windows)]
    hwnd: Option<isize>,
    updater: Option<crate::updater::Updater>,
    update_restart_error: Option<String>,
}

#[cfg(windows)]
impl Drop for PickerView {
    fn drop(&mut self) {
        // Любое закрытие окна (X/Alt+F4/IPC-смена адреса) — как run_exit у egui:
        // позиция Last сохраняется и без явного close_window.
        self.record_last_position(self.hwnd);
    }
}

impl PickerView {
    pub(crate) fn new(
        state: PickerState,
        root_slot: crate::settings_view::RootSlot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let palette = current_palette(cx, window);
        let lang = state.lang;
        let root_focus = cx.focus_handle();
        let focus_pencil = tab_stop_handle(cx);
        let focus_pin = tab_stop_handle(cx);
        let focus_search_btn = tab_stop_handle(cx);
        let focus_gear = tab_stop_handle(cx);
        let focus_cleaned = tab_stop_handle(cx);
        let focus_link_mode = tab_stop_handle(cx);
        let focus_tie = tab_stop_handle(cx);
        let focus_search = tab_stop_handle(cx);
        let focus_url = tab_stop_handle(cx);
        let focus_remember = tab_stop_handle(cx);
        let focus_remember_info = tab_stop_handle(cx);
        let focus_help_btn = tab_stop_handle(cx);
        let focus_empty_settings = tab_stop_handle(cx);
        let focus_error_retry = tab_stop_handle(cx);
        let focus_error_choose = tab_stop_handle(cx);
        let focus_save_retry = tab_stop_handle(cx);
        let focus_save_close = tab_stop_handle(cx);
        let focus_update_install = tab_stop_handle(cx);
        let focus_update_skip = tab_stop_handle(cx);
        let focus_update_later = tab_stop_handle(cx);
        let focus_update_restart = tab_stop_handle(cx);
        let focus_update_hide = tab_stop_handle(cx);
        let focus_update_retry = tab_stop_handle(cx);
        let help_count = crate::help_items().len();
        let help_handles: Vec<FocusHandle> =
            (0..=help_count).map(|_| tab_stop_handle(cx)).collect();

        let weak_search = cx.entity().downgrade();
        let weak_search_submit = cx.entity().downgrade();
        let search_input = cx.new(|_cx| {
            TextInput::search(
                palette,
                tr_key(lang, "Поиск"),
                tr_key(lang, "Поиск"),
                tr_key(lang, "Очистить"),
                focus_search.clone(),
            )
            .element_id(ElementId::from("picker-search"))
            .shortcut(&["Ctrl", "F"])
            .value(&state.search_query)
            .on_change(move |value, _window, cx| {
                let value = value.to_owned();
                let _ = weak_search.update(cx, |view, cx| view.on_search_change(value, cx));
            })
            .on_submit(move |_value, window, cx| {
                let _ = weak_search_submit.update(cx, |view, cx| {
                    if view.state.search_visible() && view.state.selection_visible() {
                        let sel = view.state.selected;
                        view.confirm(sel, false, true, window, cx);
                    }
                });
            })
        });
        let weak_url = cx.entity().downgrade();
        let weak_url_submit = cx.entity().downgrade();
        let url_input = cx.new(|_cx| {
            TextInput::new(palette, tr_key(lang, "Изменить адрес"), focus_url.clone())
                .element_id(ElementId::from("picker-url-edit"))
                .placeholder(tr_key(lang, "Введите адрес"))
                .mono(true)
                .value(&state.url_edit_text)
                .on_change(move |value, _window, cx| {
                    let value = value.to_owned();
                    let _ = weak_url.update(cx, |view, cx| view.on_url_edit_change(value, cx));
                })
                .on_submit(move |_value, window, cx| {
                    let _ = weak_url_submit.update(cx, |view, cx| {
                        view.commit_url_edit(window, cx);
                    });
                })
        });

        let mut view = PickerView {
            state,
            checking_launch: false,
            #[cfg(windows)]
            hwnd: anvil_gpui::taskbar::window_handle(window),
            root_slot,
            root_focus,
            focus_pencil,
            focus_pin,
            focus_search_btn,
            focus_gear,
            focus_cleaned,
            focus_link_mode,
            focus_tie,
            focus_search,
            focus_url,
            focus_remember,
            focus_remember_info,
            focus_help_btn,
            focus_empty_settings,
            focus_error_retry,
            focus_error_choose,
            focus_save_retry,
            focus_save_close,
            focus_update_install,
            focus_update_skip,
            focus_update_later,
            focus_update_restart,
            focus_update_hide,
            focus_update_retry,
            row_focus: HashMap::new(),
            help_handles,
            search_input,
            url_input,
            list_scroll: ScrollHandle::new(),
            help_scroll: ScrollHandle::new(),
            icons: HashMap::new(),
            avatars: HashMap::new(),
            favicon_key: String::new(),
            favicon_rgba: None,
            favicon_gen: 0,
            updater: None,
            update_restart_error: None,
        };
        if !view.state.demo {
            // Проверка обновлений при открытии окна выбора — фоном, как в
            // SettingsView::new; окно показа не ждёт. Уборка следов прошлого
            // обновления уже идёт один раз в run_app при старте процесса,
            // повторно на каждое создание вида (IPC-пересоздание) её не зовём:
            // она снесла бы папку загрузки идущей установки.
            let updater =
                crate::updater::Updater::with_repaint(crate::updates_gpui::updater_config(), || {});
            if view.state.config.check_updates {
                updater.check(
                    view.state.config.prerelease,
                    view.state.config.skip_version.as_deref(),
                    false,
                );
            }
            view.updater = Some(updater.clone());
            cx.spawn(async move |this, cx| {
                let mut last = updater.state();
                loop {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(1))
                        .await;
                    let state = updater.state();
                    if state != last {
                        last = state;
                        if this
                            .update(cx, |view, cx| {
                                view.updater = Some(updater.clone());
                                view.refresh_update_banner();
                                cx.notify();
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                }
            })
            .detach();
        }
        view.ensure_row_focus(window, cx);
        if view.state.favicon_seed {
            let rgba = synthetic_favicon_rgba();
            favicon::seed_favicon(&view.state.url, rgba.clone());
            view.favicon_rgba = Some(rgba);
            view.favicon_key = "demo".to_string();
        } else if !view.state.demo {
            view.sync_favicon(cx);
        }
        view.initial_focus(window, cx);
        view
    }

    /// Вернуть фокус начальному элементу пикера (вызов из RootView после
    /// возврата из настроек стрелкой: без этого Esc пикера недостижим,
    /// фокус остаётся на снятых элементах настроек).
    pub(crate) fn restore_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_row_focus(window, cx);
        if let Some(pos) = self
            .state
            .filtered()
            .iter()
            .position(|&i| i == self.state.selected)
        {
            self.list_scroll.scroll_to_item(pos);
        }
        self.initial_focus(window, cx);
        cx.notify();
    }

    fn initial_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.help_open {
            let idx = if matches!(
                self.state.demo_fixed_h,
                Some(h) if h <= 240.0
            ) {
                self.help_handles.len().saturating_sub(1)
            } else {
                0
            };
            if let Some(handle) = self.help_handles.get(idx) {
                handle.focus(window, cx);
            }
        } else if self.state.editing_url {
            self.focus_url.focus(window, cx);
        } else if self.state.search_visible() {
            self.focus_search.focus(window, cx);
        } else if self.state.browsers.is_empty() {
            self.focus_empty_settings.focus(window, cx);
        } else {
            self.root_focus.focus(window, cx);
        }
    }

    /// Баннер обновления для окна выбора: те же строки и состояния, что у
    /// `update_banner` в настройках, но без проверки/ошибки проверки —
    /// в окне выбора они не показываются никогда. `None` — баннера нет
    /// (ещё не проверяли, актуально, проверка идёт/упала, пользователь
    /// нажал «Позже»/«Скрыть»).
    fn update_banner_info(&self) -> Option<UpdateBannerInfo> {
        let updater = self.updater.as_ref()?;
        let lang = self.state.lang;
        let ru = lang == LangCfg::Ru;
        let info = match updater.state() {
            crate::updater::State::Available(update) if !updater.dismissed() => {
                let version = update.version.to_string();
                UpdateBannerInfo {
                    line: format!(
                        "{} v{} ({})",
                        text(lang, "Доступно обновление"),
                        version,
                        env!("CARGO_PKG_VERSION")
                    ),
                    kind: UpdateBannerKind::Available(version),
                }
            }
            crate::updater::State::Downloading {
                update,
                done,
                total,
            } => {
                let pct = if total > 0 {
                    ((done as f64 / total as f64) * 100.0).clamp(0.0, 100.0)
                } else {
                    0.0
                };
                UpdateBannerInfo {
                    line: format!(
                        "{} {pct:.0}%",
                        fill1(
                            text(lang, "Загрузка обновления v{}…"),
                            &update.version.to_string()
                        )
                    ),
                    kind: UpdateBannerKind::Downloading,
                }
            }
            crate::updater::State::Ready { update, .. } if !updater.dismissed() => {
                // Ошибка перезапуска в пикере тоста нет — та же строка
                // «Не удалось перезапуститься: …» становится текстом баннера.
                let line = match &self.update_restart_error {
                    Some(err) => err.clone(),
                    None => format!(
                        "{} — {}",
                        text(lang, "Обновление установлено"),
                        fill1(
                            text(lang, "Перезапустите программу, чтобы перейти на v{}"),
                            &update.version.to_string()
                        )
                    ),
                };
                UpdateBannerInfo {
                    line,
                    kind: UpdateBannerKind::Ready,
                }
            }
            crate::updater::State::Failed {
                update: Some(update),
                error,
            } if !updater.dismissed() => UpdateBannerInfo {
                line: format!(
                    "{} v{}: {}",
                    text(lang, "Обновление не удалось"),
                    update.version,
                    crate::updater::errors::describe(&error, ru)
                ),
                kind: UpdateBannerKind::FailedRetry,
            },
            _ => return None,
        };
        Some(info)
    }

    /// Пересчитать зону баннера в состоянии: от неё `desired_height` и
    /// живой resize в рендере растят/ужимают окно. Зовётся опросом updater,
    /// обработчиками кнопок и в начале рендера (синхронность текста и высоты).
    fn refresh_update_banner(&mut self) {
        let Some(info) = self.update_banner_info() else {
            self.state.update_banner_zone_h = 0.0;
            return;
        };
        let has_buttons = info.kind != UpdateBannerKind::Downloading;
        self.state.update_banner_zone_h = crate::updates_gpui::picker_banner_zone_height(
            info.line.chars().count(),
            has_buttons,
            self.state.config.picker_density == PickerDensity::Large,
        );
    }

    fn ensure_row_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for choice in &self.state.choices {
            let key = PickerState::row_key(choice);
            self.row_focus.entry(key).or_insert_with(|| {
                let focus = tab_stop_handle(cx);
                // Tab меняет цель Enter так же, как стрелки. После раскрытия
                // индексы сдвигаются, поэтому ищем строку в текущем списке.
                cx.on_focus(&focus, window, |this, window, cx| {
                    if !this.checking_launch
                        && let Some(idx) = this.focused_row_index(window)
                        && let Some(pos) = this.state.filtered().iter().position(|&i| i == idx)
                    {
                        this.state.selected = idx;
                        this.list_scroll.scroll_to_item(pos);
                        cx.notify();
                    }
                })
                .detach();
                focus
            });
        }
    }

    fn sync_favicon(&mut self, cx: &mut Context<Self>) {
        let url = self.state.effective_url().to_string();
        self.favicon_rgba = None;
        self.favicon_gen += 1;
        let gen_id = self.favicon_gen;
        match favicon::favicon_lookup(&url) {
            FaviconLookup::Unsupported => {
                self.favicon_key.clear();
            }
            FaviconLookup::Loading => {
                // Другой поток уже грузит; его результат подхватится при следующем
                // показе/активации. Ставим пустой слот.
            }
            FaviconLookup::Ready(rgba) => {
                if let Some(origin) = favicon::favicon_origin(&url) {
                    self.favicon_key = origin.key;
                }
                self.favicon_rgba = rgba;
            }
            FaviconLookup::Start { key, candidates } => {
                self.favicon_key = key.clone();
                cx.spawn(
                    move |this: WeakEntity<Self>, cx: &mut anvil_gpui::gpui::AsyncApp| {
                        let mut cx = cx.clone();
                        async move {
                            let rgba = cx
                                .background_executor()
                                .spawn(async move { favicon::fetch_favicon(&candidates) })
                                .await;
                            favicon::store_favicon(&key, rgba.clone());
                            let _ = this.update(&mut cx, |view, cx| {
                                if view.favicon_gen == gen_id {
                                    view.favicon_rgba = rgba;
                                    cx.notify();
                                }
                            });
                        }
                    },
                )
                .detach();
            }
        }
    }

    fn preload_icon(&mut self, browser_idx: usize, exe: &str) {
        let key = normalize_exe(exe);
        if self.icons.contains_key(&key) {
            return;
        }
        let raster = crate::exe_icons::extract_icon_rgba(exe)
            .and_then(|rgba| RasterIcon::from_rgba(32, 32, &rgba))
            .or_else(|| {
                if self.state.demo {
                    RasterIcon::from_rgba(32, 32, &synthetic_icon_rgba(browser_idx))
                } else {
                    None
                }
            });
        self.icons.insert(key, raster);
    }

    fn preload_assets(&mut self) {
        let browsers: Vec<(usize, String)> = self
            .state
            .browsers
            .iter()
            .enumerate()
            .map(|(i, b)| (i, b.exe.clone()))
            .collect();
        for (i, exe) in &browsers {
            self.preload_icon(*i, exe);
        }
        // Аватары профилей и точки контейнеров по обнаружению.
        let discovered: Vec<(String, profiles::Discovered)> = browsers
            .iter()
            .filter_map(|(_, exe)| {
                let norm = normalize_exe(exe);
                self.state.discovered.get(&norm).cloned().map(|d| (norm, d))
            })
            .collect();
        for (norm, disc) in &discovered {
            for profile in &disc.profiles {
                let key = format!("{norm}|{}", profile.id);
                if self.avatars.contains_key(&key) {
                    continue;
                }
                let raster = if self.state.demo
                    && norm == &normalize_exe(&self.state.browsers[0].exe)
                    && profile.id == "Default"
                {
                    RasterIcon::from_rgba(32, 32, &synthetic_avatar_rgba([64, 140, 220, 255]))
                } else if self.state.demo {
                    None
                } else {
                    let exe = self
                        .state
                        .browsers
                        .iter()
                        .find(|b| &normalize_exe(&b.exe) == norm)
                        .map(|b| b.exe.clone())
                        .unwrap_or_default();
                    profiles::avatar_path_for(&exe, &profile.id)
                        .and_then(|path| crate::profile_icons::decode_avatar_file(&path))
                        .and_then(|rgba| RasterIcon::from_rgba(32, 32, &rgba))
                };
                self.avatars.insert(key, raster);
            }
            for (pid, conts) in &disc.containers {
                for cont in conts {
                    let key = format!("dot|{norm}|{pid}|{}", cont.id);
                    if self.avatars.contains_key(&key) {
                        continue;
                    }
                    let raster = cont
                        .color
                        .as_deref()
                        .and_then(profiles::container_color_hex)
                        .and_then(|rgb| RasterIcon::from_rgba(32, 32, &container_dot_rgba(rgb)));
                    self.avatars.insert(key, raster);
                }
            }
        }
    }

    fn on_search_change(&mut self, value: String, cx: &mut Context<Self>) {
        self.state.search_query = value;
        self.state.clamp_selected_to_filter();
        cx.notify();
    }

    fn on_url_edit_change(&mut self, value: String, cx: &mut Context<Self>) {
        self.state.url_edit_text = value;
        if self.state.url_edit_error.is_some() {
            self.state.url_edit_error = None;
            self.url_input
                .update(cx, |input, cx| input.set_error(false, cx));
        }
        cx.notify();
    }

    /// Задать текст поля адреса отложенно: `on_change` поля зовёт update этого
    /// вида, а вложенный update вида GPUI запрещает (паника «already being
    /// updated») — при отмене правки и очистке поиска текст как раз меняется.
    fn set_url_input_deferred(&self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.url_input.clone();
        window.defer(cx, move |window, cx| {
            input.update(cx, |input, cx| input.set_value(&text, window, cx));
        });
    }

    fn commit_url_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.commit_url_edit() {
            let text = self.state.url_edit_text.clone();
            self.set_url_input_deferred(text, window, cx);
            self.sync_favicon(cx);
            self.root_focus.focus(window, cx);
        } else {
            self.url_input
                .update(cx, |input, cx| input.set_error(true, cx));
        }
        cx.notify();
    }

    fn close_window(&mut self, window: &mut Window) {
        #[cfg(windows)]
        self.record_last_position(anvil_gpui::taskbar::window_handle(window));
        window.remove_window();
    }

    #[cfg(windows)]
    fn record_last_position(&self, hwnd: Option<isize>) {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;
        if self.state.demo
            || self.state.config.picker_position != crate::config::PickerPosition::Last
        {
            return;
        }
        if let Some(hwnd) = hwnd {
            let mut rect = RECT::default();
            if unsafe { GetWindowRect(hwnd as _, &mut rect) } != 0
                && let Err(err) =
                    crate::config::Settings::record_picker_last_position([rect.left, rect.top])
            {
                eprintln!("switcheroo-gpui: could not save picker position: {err}");
            }
        }
    }

    fn close_help(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.help_open = false;
        self.focus_help_btn.focus(window, cx);
        cx.notify();
    }

    fn handle_action(&mut self, action: ClickAction, window: &mut Window, cx: &mut Context<Self>) {
        if self.checking_launch {
            return;
        }
        match action {
            ClickAction::Pencil => {
                self.start_url_edit(window, cx);
            }
            ClickAction::Gear => self.open_settings_action(window, cx),
            ClickAction::Search => {
                if !self.state.browsers.is_empty() {
                    self.state.search_active = true;
                    self.focus_search.focus(window, cx);
                    cx.notify();
                }
            }
            ClickAction::Pin => {
                let on = toggled_topmost(window_is_topmost(window), self.state.pinned);
                match anvil_gpui::window::set_always_on_top(window, on) {
                    Ok(()) => self.state.pinned = on,
                    Err(err) => eprintln!("switcheroo-gpui: always on top not applied: {err}"),
                }
                cx.notify();
            }
            ClickAction::Cleaned => {
                if !self.state.editing_url && !self.state.open_wrapper {
                    self.state.staged_launch = None;
                    self.state.use_original = !self.state.use_original;
                }
                cx.notify();
            }
            ClickAction::LinkMode => {
                if !self.state.editing_url {
                    self.state.toggle_open_wrapper();
                }
                cx.notify();
            }
            ClickAction::TieToggle => {
                if !self.state.editing_url {
                    self.state.on_tie_toggle_clicked();
                }
                cx.notify();
            }
            ClickAction::Remember => {
                self.state.remember = !self.state.remember;
                cx.notify();
            }
            ClickAction::RememberInfo => {
                self.state.remember_info = !self.state.remember_info;
                cx.notify();
            }
            ClickAction::HelpOpen => {
                if !self.state.browsers.is_empty()
                    && self.state.error.is_none()
                    && self.state.save_error.is_none()
                {
                    self.state.help_open = true;
                    if let Some(handle) = self.help_handles.first() {
                        handle.focus(window, cx);
                    }
                }
                cx.notify();
            }
            ClickAction::EmptySettings => self.open_settings_action(window, cx),
            ClickAction::ErrorRetry => {
                let sel = self.state.selected;
                let privacy = self.state.error_retry_privacy;
                self.confirm(sel, privacy, true, window, cx);
            }
            ClickAction::ErrorChooseOther => {
                self.state.error = None;
                self.state.error_retry_privacy = false;
                cx.notify();
            }
            ClickAction::SaveRetry => {
                if self.state.demo {
                    self.state.save_error = None;
                    self.close_window(window);
                } else {
                    match self.state.config.save() {
                        Ok(()) => {
                            self.state.save_error = None;
                            self.close_window(window);
                        }
                        Err(err) => {
                            eprintln!("switcheroo-gpui: could not save remembered rule: {err}");
                            self.state.save_error = Some(err);
                            cx.notify();
                        }
                    }
                }
            }
            ClickAction::SaveClose => self.close_window(window),
            ClickAction::RowConfirm(idx) => self.confirm(idx, false, true, window, cx),
            ClickAction::RowMask(idx) => self.confirm(idx, true, false, window, cx),
            ClickAction::RowExpand(idx) => {
                if let Some(choice) = self.state.choices.get(idx).cloned() {
                    let norm = normalize_exe(&self.state.browsers[choice.browser].exe);
                    match choice.kind {
                        ChoiceKind::Browser => {
                            if !self.state.expanded_browsers.remove(&norm) {
                                self.state.expanded_browsers.insert(norm);
                            }
                        }
                        ChoiceKind::Profile => {
                            let pid = choice.profile.clone().unwrap_or_default();
                            let key = format!("{norm}|{pid}");
                            if !self.state.expanded_profiles.remove(&key) {
                                self.state.expanded_profiles.insert(key);
                            }
                        }
                        ChoiceKind::Container => {}
                    }
                }
                self.state.rebuild_choices();
                self.ensure_row_focus(window, cx);
                cx.notify();
            }
            ClickAction::RowFolder(idx) => {
                if let Some(choice) = self.state.choices.get(idx)
                    && let Some(browser) = self.state.browsers.get(choice.browser)
                {
                    browsers::open_browser_folder(&browser.exe, browser.exists);
                }
            }
            ClickAction::UpdateInstall | ClickAction::UpdateRetry => {
                if let Some(u) = &self.updater {
                    u.install();
                }
                self.refresh_update_banner();
                cx.notify();
            }
            ClickAction::UpdateSkip(version) => {
                self.state.config.skip_version = Some(version);
                // Тот же путь записи, что у запомненного правила в пикере;
                // отказ записи окна выбора не блокирует (как отказ MRU).
                if let Err(err) = self.state.config.save() {
                    eprintln!("switcheroo-gpui: could not save skipped update version: {err}");
                }
                if let Some(u) = &self.updater {
                    u.dismiss();
                }
                self.refresh_update_banner();
                cx.notify();
            }
            ClickAction::UpdateLater | ClickAction::UpdateHide => {
                if let Some(u) = &self.updater {
                    u.dismiss();
                }
                self.refresh_update_banner();
                cx.notify();
            }
            ClickAction::UpdateRestart => {
                let lang = self.state.lang;
                let result = match self.updater.as_ref().map(|u| u.state()) {
                    Some(crate::updater::State::Ready { exe, .. }) => {
                        Some(crate::updates_gpui::restart_into(&exe))
                    }
                    _ => None,
                };
                match result {
                    Some(Ok(())) => {
                        // Новая версия запущена; окно закрываем тем же путём,
                        // что picker закрывает себя, приложение выходит.
                        self.close_window(window);
                        return;
                    }
                    Some(Err(err)) => {
                        self.update_restart_error = Some(format!(
                            "{}: {err}",
                            text(lang, "Не удалось перезапуститься")
                        ));
                    }
                    None => {}
                }
                self.refresh_update_banner();
                cx.notify();
            }
        }
    }

    fn start_url_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.editing_url || self.state.launched || self.state.file_link.is_some() {
            return;
        }
        self.state.start_url_edit();
        let text = self.state.url_edit_text.clone();
        self.set_url_input_deferred(text, window, cx);
        self.url_input
            .update(cx, |input, cx| input.set_error(false, cx));
        self.focus_url.focus(window, cx);
        cx.notify();
    }

    fn cancel_url_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.cancel_url_edit();
        let text = self.state.url_edit_text.clone();
        self.set_url_input_deferred(text, window, cx);
        self.url_input
            .update(cx, |input, cx| input.set_error(false, cx));
        self.root_focus.focus(window, cx);
        cx.notify();
    }

    fn open_settings_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.editing_url && !self.state.commit_url_edit() {
            cx.notify();
            return;
        }
        if let Some(slot) = self.root_slot.borrow().clone() {
            let _ = slot.update(cx, |root, cx| root.open_settings(window, cx));
            cx.notify();
            return;
        }
        crate::EXIT_CODE.store(2, std::sync::atomic::Ordering::Relaxed);
        eprintln!(
            "switcheroo-gpui: settings screen unavailable in this window; run switcheroo-gpui --settings"
        );
        self.close_window(window);
        cx.notify();
    }

    fn confirm(
        &mut self,
        idx: usize,
        privacy: bool,
        select_row: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.state.launched || self.checking_launch {
            return;
        }
        let mut idx = idx;
        if self.state.editing_url {
            let clicked = self.state.choices.get(idx).cloned();
            if !self.state.commit_url_edit() {
                self.url_input
                    .update(cx, |input, cx| input.set_error(true, cx));
                cx.notify();
                return;
            }
            let text = self.state.url_edit_text.clone();
            self.set_url_input_deferred(text, window, cx);
            self.sync_favicon(cx);
            if let Some(clicked) = clicked
                && let Some(pos) = self.state.choices.iter().position(|c| {
                    c.browser == clicked.browser
                        && c.kind == clicked.kind
                        && c.profile == clicked.profile
                        && c.container == clicked.container
                })
            {
                idx = pos;
            }
        }
        let (Some(choice), Some(browser)) = (
            self.state.choices.get(idx).cloned(),
            self.state
                .choices
                .get(idx)
                .and_then(|c| self.state.browsers.get(c.browser).cloned()),
        ) else {
            return;
        };
        if select_row {
            self.state.selected = idx;
        }
        let norm = normalize_exe(&browser.exe);
        let disc = self
            .state
            .discovered
            .get(&norm)
            .cloned()
            .unwrap_or_default();
        let is_custom = self.state.choice_is_custom(&norm);
        match profiles::privacy_gate(&choice, &disc, &browser.exe, is_custom, privacy) {
            profiles::PrivacyGate::BlockedByContainer => {
                self.state.error = Some((
                    browser.name.clone(),
                    LaunchError::Message(
                        "Приватный контейнер недоступен: приватное окно не поддерживает контейнеры; ссылка не открыта.",
                    ),
                ));
                self.state.error_retry_privacy = true;
                cx.notify();
                return;
            }
            profiles::PrivacyGate::BlockedUnknownFlag => {
                self.state.error = Some((
                    browser.name.clone(),
                    LaunchError::Message(
                        "Приватный запуск недоступен: нет известного флага приватного запуска для этого браузера; ссылка не открыта. Откройте ссылку обычным выбором строки.",
                    ),
                ));
                self.state.error_retry_privacy = true;
                cx.notify();
                return;
            }
            profiles::PrivacyGate::Allowed => {}
        }
        if self.state.demo {
            // Демо/снимки ничего не запускают и не пишут.
            self.state.launched = true;
            self.close_window(window);
            return;
        }
        // Окно приложения: намерение предвыбора правила/ничьи. Приватность
        // при намерении окна приложения один раз отказывает с объяснением;
        // повтор (кнопка «Повторить» блока) открывает приватно обычным окном.
        let app_intent = self.state.app_intent_for(&choice);
        if privacy && app_intent && self.state.app_privacy_declined.as_ref() != Some(&choice) {
            self.state.app_privacy_declined = Some(choice.clone());
            self.state.error = Some((
                browser.name.clone(),
                LaunchError::Message(
                    "Приватно в отдельном окне приложения не открывается: совместный запуск окна приложения с приватным флагом не подтверждён; ссылка не открыта. Чтобы открыть приватно без окна приложения, повторите это действие (Alt+цифра или маску) — браузер откроется приватно обычным окном.",
                ),
            ));
            self.state.error_retry_privacy = true;
            cx.notify();
            return;
        }
        let launch_url = self.state.launch_url().to_string();
        if app_intent && !privacy {
            match profiles::app_gate(&choice, &disc, &browser.exe, is_custom, true) {
                profiles::AppGate::BlockedByContainer => {
                    self.state.error = Some((
                        browser.name.clone(),
                        LaunchError::Message(
                            "Окно приложения в контейнере недоступно: окно приложения не поддерживает контейнеры; ссылка не открыта.",
                        ),
                    ));
                    self.state.error_retry_privacy = false;
                    cx.notify();
                    return;
                }
                profiles::AppGate::BlockedUnknownBrowser => {
                    self.state.error = Some((
                        browser.name.clone(),
                        LaunchError::Message(
                            "Окно приложения недоступно: этот браузер не поддерживает запуск отдельным окном приложения; ссылка не открыта. Откройте ссылку обычным выбором строки.",
                        ),
                    ));
                    self.state.error_retry_privacy = false;
                    cx.notify();
                    return;
                }
                profiles::AppGate::Allowed => {}
            }
            let resolved =
                profiles::resolve_choice_privacy(&choice, &disc, &browser.exe, is_custom, false);
            match browsers::launch_app_choice(
                &browser,
                &launch_url,
                &resolved.args,
                &browsers::current_env(),
            ) {
                Ok(_child) => {
                    self.launch_succeeded(&norm, &choice, false, true, window, cx);
                }
                Err(err) => {
                    self.launch_failed(&browser, LaunchError::System(err.to_string()), false, cx);
                }
            }
            return;
        }
        let resolved =
            profiles::resolve_choice_privacy(&choice, &disc, &browser.exe, is_custom, privacy);
        let transformed = resolved
            .container_name
            .as_ref()
            .map(|name| profiles::container_url(&launch_url, name));
        let launch = browsers::prepare_choice(
            &browser,
            &launch_url,
            &resolved.args,
            transformed.as_deref(),
            is_custom,
            &browsers::current_env(),
        );
        match launch.spawn_for_picker() {
            Ok((child, true)) => {
                self.check_firefox_launch(child, choice, window, cx);
            }
            Ok((_, false)) => {
                self.launch_succeeded(&norm, &choice, !privacy, false, window, cx);
            }
            Err(err) => {
                self.launch_failed(&browser, LaunchError::System(err.to_string()), !privacy, cx);
            }
        }
    }

    fn launch_failed(
        &mut self,
        browser: &browsers::Browser,
        error: LaunchError,
        journal_it: bool,
        cx: &mut Context<Self>,
    ) {
        self.state.error = Some((browser.name.clone(), error));
        self.state.error_retry_privacy = false;
        if journal_it {
            self.journal_user_record(&browser.exe, crate::journal::RESULT_FAILED);
        }
        cx.notify();
    }

    /// Проверяем только свой процесс. При недоступном статусе не повторяем запуск.
    fn check_firefox_launch(
        &mut self,
        mut child: Child,
        choice: Choice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let deadline = Instant::now() + FirefoxStartup::TIMEOUT;
        let root = self.root_slot.borrow().clone();
        self.checking_launch = true;
        self.root_focus.focus(window, cx);
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let failure = loop {
                let code = match child.try_wait() {
                    Ok(status) => status.and_then(|s| s.code()),
                    Err(err) => {
                        eprintln!("switcheroo-gpui: could not check Firefox startup: {err}");
                        break None;
                    }
                };
                let left = deadline.saturating_duration_since(Instant::now());
                match FirefoxStartup::observe(code, left) {
                    FirefoxStartup::Wait(delay) => cx.background_executor().timer(delay).await,
                    FirefoxStartup::Accepted => break None,
                    FirefoxStartup::Failed(code) => break Some(code),
                }
            };
            let _ = cx.update(|window, cx| {
                if let Some(root) = root
                    && !root
                        .update(cx, |root, cx| root.can_finish_launch(&this, window, cx))
                        .unwrap_or(false)
                {
                    return;
                }
                let _ = this.update(cx, |view, cx| {
                    let browser = view.state.browsers[choice.browser].clone();
                    if let Some(code) = failure {
                        view.launch_failed(&browser, LaunchError::EarlyExit(code), true, cx);
                    } else {
                        let norm = normalize_exe(&browser.exe);
                        view.launch_succeeded(&norm, &choice, true, false, window, cx);
                    }
                    view.checking_launch = false;
                });
            });
        })
        .detach();
    }

    fn journal_user_record(&self, target_exe: &str, result: &str) {
        if !self.state.config.journal_enabled || self.state.url.is_empty() {
            return;
        }
        let before = self
            .state
            .wrapper_url
            .clone()
            .or_else(|| self.state.original_url.clone())
            .unwrap_or_else(|| self.state.url.clone());
        crate::journal::record(&crate::journal::JournalEntry::now(
            self.state.journal_origin,
            &before,
            &self.state.url,
            crate::journal::DECISION_USER,
            None,
            Some(target_exe),
            result,
        ));
    }

    /// Успешный запуск в живом режиме: журнал выбора (не приватно/не окно
    /// приложения), MRU, запомненное правило. Отказ записи правила
    /// оставляет окно с блоком ошибки (браузер уже открыт).
    fn launch_succeeded(
        &mut self,
        norm: &str,
        choice: &Choice,
        journal_it: bool,
        app_launched: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.launched = true;
        self.state.error = None;
        let browser_exe_now = self
            .state
            .browsers
            .get(choice.browser)
            .map(|b| b.exe.clone())
            .unwrap_or_default();
        if journal_it {
            self.journal_user_record(&browser_exe_now, crate::journal::RESULT_LAUNCHED);
        }
        if !self.state.url.is_empty() {
            self.state.mru.mark(&self.state.url, norm, choice);
            if let Err(err) = self.state.mru.save() {
                eprintln!("switcheroo-gpui: could not save recent choice: {err}");
            }
        }
        if self.state.remember && self.state.remember_visible_flag {
            let stored = self.state.remembered_profile(choice, norm);
            let browser_exe = self
                .state
                .browsers
                .get(choice.browser)
                .map(|b| b.exe.clone())
                .unwrap_or_default();
            if let Some(file) = &self.state.file_link {
                crate::config::upsert_file_rule(
                    &mut self.state.config,
                    &file.folder.clone(),
                    &browser_exe,
                    stored,
                );
            } else {
                let host = crate::rules::host_of(&self.state.url);
                crate::config::upsert_rule(&mut self.state.config, &host, &browser_exe, stored);
                // Запомненное правило воспроизводит только что сделанный запуск:
                // окно приложения по предвыбору — тем же флагом (как egui).
                if app_launched && let Some(remembered) = self.state.config.rules.first_mut() {
                    remembered.app_window = true;
                }
            }
            if let Err(err) = self.state.config.save() {
                eprintln!("switcheroo-gpui: could not save remembered rule: {err}");
                self.state.save_error = Some(err);
                cx.notify();
                return;
            }
        }
        if self.checking_launch
            && let Some(root) = self.root_slot.borrow().clone()
        {
            // Пока писались журнал, MRU, правило и позиция, канал мог принять
            // ещё одну ссылку. Сменить пикер можно после выхода из его update.
            #[cfg(windows)]
            self.record_last_position(anvil_gpui::taskbar::window_handle(window));
            let owner = cx.entity().downgrade();
            window.defer(cx, move |window, cx| {
                let _ = root.update(cx, |root, cx| {
                    if root.can_finish_launch(&owner, window, cx) {
                        window.remove_window();
                    }
                });
            });
        } else {
            self.close_window(window);
        }
    }

    fn focused_row_index(&self, window: &Window) -> Option<usize> {
        self.state
            .choices
            .iter()
            .enumerate()
            .find(|(_, c)| {
                self.row_focus
                    .get(&PickerState::row_key(c))
                    .is_some_and(|h| h.is_focused(window))
            })
            .map(|(i, _)| i)
    }

    fn any_button_focused(&self, window: &Window) -> bool {
        [
            &self.focus_pencil,
            &self.focus_pin,
            &self.focus_search_btn,
            &self.focus_gear,
            &self.focus_cleaned,
            &self.focus_link_mode,
            &self.focus_tie,
            &self.focus_remember,
            &self.focus_remember_info,
            &self.focus_help_btn,
            &self.focus_empty_settings,
            &self.focus_error_retry,
            &self.focus_error_choose,
            &self.focus_save_retry,
            &self.focus_save_close,
            &self.focus_update_install,
            &self.focus_update_skip,
            &self.focus_update_later,
            &self.focus_update_restart,
            &self.focus_update_hide,
            &self.focus_update_retry,
        ]
        .iter()
        .any(|h| h.is_focused(window))
    }

    fn move_selection(&mut self, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        let filtered = self.state.filtered();
        if filtered.is_empty() {
            return;
        }
        let Some(pos) = filtered.iter().position(|i| *i == self.state.selected) else {
            self.state.selected = filtered[0];
            return;
        };
        let next = if down {
            (pos + 1).min(filtered.len() - 1)
        } else {
            pos.saturating_sub(1)
        };
        let target = filtered[next];
        self.state.selected = target;
        if let Some(choice) = self.state.choices.get(target) {
            let key = PickerState::row_key(choice);
            if let Some(handle) = self.row_focus.get(&key) {
                handle.focus(window, cx);
            }
            self.list_scroll.scroll_to_item(next);
        }
        cx.notify();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let key = ks.key.as_str();
        let ctrl = ks.modifiers.control || ks.modifiers.platform;
        let alt = ks.modifiers.alt;

        if self.checking_launch {
            if key == "escape" {
                self.close_window(window);
            }
            cx.stop_propagation();
            return;
        }
        if self.state.help_open {
            return;
        }
        if self.state.editing_url {
            if key == "escape" {
                self.cancel_url_edit(window, cx);
                cx.stop_propagation();
            }
            return;
        }
        let search_focused = self.focus_search.is_focused(window);
        if key == "escape" {
            if self.state.search_visible() {
                self.state.search_active = false;
                self.state.search_query.clear();
                // Отложенно: on_change поля снова зовёт update этого вида,
                // а вложенный update вида GPUI запрещает (паника).
                let search_input = self.search_input.clone();
                window.defer(cx, move |window, cx| {
                    search_input.update(cx, |input, cx| input.set_value("", window, cx));
                });
                self.state.clamp_selected_to_filter();
                self.root_focus.focus(window, cx);
                cx.notify();
            } else {
                self.close_window(window);
            }
            cx.stop_propagation();
            return;
        }
        if key == "f2" {
            self.start_url_edit(window, cx);
            cx.stop_propagation();
            return;
        }
        if ctrl && !alt && matches!(key, "f" | "k") {
            self.handle_action(ClickAction::Search, window, cx);
            cx.stop_propagation();
            return;
        }
        if key == "f1" {
            self.handle_action(ClickAction::Pin, window, cx);
            cx.stop_propagation();
            return;
        }
        if ctrl && !alt && key == "c" && !search_focused {
            let url = self.state.effective_url().to_owned();
            cx.write_to_clipboard(ClipboardItem::new_string(url));
            cx.stop_propagation();
            return;
        }
        if ctrl && !alt && key == "o" && !search_focused {
            self.state.toggle_open_wrapper();
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if key == "tab" {
            return;
        }
        if search_focused {
            if matches!(key, "enter") {
                // Обработчик on_submit поля поиска уже подтвердил выбор.
                return;
            }
            if matches!(key, "up" | "down") {
                self.move_selection(key == "down", window, cx);
                cx.stop_propagation();
            }
            return;
        }
        if matches!(key, "enter" | "space") {
            if self.state.launched {
                return;
            }
            if self.any_button_focused(window) {
                return;
            }
            if self.state.save_error.is_some() {
                return;
            }
            let idx = self
                .focused_row_index(window)
                .unwrap_or(self.state.selected);
            if self.state.error.is_some() || !self.state.filtered().contains(&idx) {
                return;
            }
            self.confirm(idx, false, true, window, cx);
            cx.stop_propagation();
            return;
        }
        if matches!(key, "up" | "down") {
            self.move_selection(key == "down", window, cx);
            cx.stop_propagation();
            return;
        }
        if let Some(ch) = key.chars().next()
            && key.len() == 1
            && ch.is_ascii_digit()
            && !ctrl
        {
            let digit = ch.to_digit(10).unwrap_or(0) as usize;
            if let Some(pos) = data::digit_choice_index(digit, self.state.filtered().len()) {
                let filtered = self.state.filtered();
                let target = filtered[pos];
                self.confirm(target, alt, true, window, cx);
            }
            cx.stop_propagation();
        }
    }
}

/// Следующее значение topmost после F1: инверсия фактического стиля окна,
/// если он известен, иначе флага пикера.
fn toggled_topmost(actual: Option<bool>, pinned: bool) -> bool {
    !actual.unwrap_or(pinned)
}

/// Фактический WS_EX_TOPMOST окна (Windows); вне Windows — неизвестно.
#[cfg(windows)]
fn window_is_topmost(window: &Window) -> Option<bool> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, WS_EX_TOPMOST,
    };
    let hwnd = anvil_gpui::taskbar::window_handle(window)?;
    let style = unsafe { GetWindowLongPtrW(hwnd as _, GWL_EXSTYLE) };
    Some((style as u32 & WS_EX_TOPMOST) != 0)
}

#[cfg(not(windows))]
fn window_is_topmost(_window: &Window) -> Option<bool> {
    None
}

fn kv_font(el: Div, role: TextRole, size: f32, zoom: f32, color: anvil_gpui::gpui::Rgba) -> Div {
    el.font(role.font())
        .text_size(zp(zoom, size))
        .text_color(col(color))
}

#[allow(clippy::too_many_arguments)]
fn action_link(
    id: ElementId,
    label: String,
    name: String,
    tip: Option<String>,
    focus: &FocusHandle,
    palette: Palette,
    zoom: f32,
    size: f32,
    semibold: bool,
    color: anvil_gpui::gpui::Rgba,
    action: ClickAction,
    cx: &mut Context<PickerView>,
) -> Stateful<Div> {
    let role = if semibold {
        TextRole::semibold(size)
    } else {
        TextRole::new(size)
    };
    let mut el = div()
        .id(id)
        .role(Role::Button)
        .aria_label(name)
        .flex()
        .flex_none()
        .items_center()
        .h(zp(zoom, 20.0))
        .px(zp(zoom, 2.0))
        .rounded(zp(zoom, 4.0))
        .cursor_pointer()
        .font(role.font())
        .text_size(zp(zoom, size))
        .text_color(col(color))
        .hover(move |style| style.bg(col(palette.hover)))
        .focusable()
        .track_focus(focus)
        .child(label);
    el = focus_ring(el, &palette);
    if let Some(tip) = tip {
        el = attach_tooltip(el, tip, palette);
    }
    let a = action.clone();
    el = el.on_click(cx.listener(move |this, _e: &ClickEvent, w, cx| {
        this.handle_action(a.clone(), w, cx);
    }));
    let weak = cx.entity().downgrade();
    let a2 = action;
    el.on_a11y_action(AccessibleAction::Click, move |_data, w, cx| {
        let a2 = a2.clone();
        let _ = weak.update(cx, |this, cx| this.handle_action(a2, w, cx));
    })
}

impl PickerView {
    fn row_model(&self, idx: usize, digit: Option<usize>, lang: LangCfg) -> RowModel {
        let density = self.state.density();
        let choice = &self.state.choices[idx];
        let browser = &self.state.browsers[choice.browser];
        let norm = normalize_exe(&browser.exe);
        let disc = self.state.discovered.get(&norm);
        let prefs = self.state.config.profiles_for(&norm);
        let mut details: Vec<(String, Tone)> = Vec::new();
        let mut has_expand = false;
        let mut expanded = false;
        let mut expand_label = tr_key(lang, "Профили").to_string();
        let icon;
        let mut icon_slot = false;
        let mut base_h = density.browser_h;
        let mut name_size = density.browser_name_size;
        let name;
        let tooltip;
        let mut secondary_name = None;
        let is_browser = choice.kind == ChoiceKind::Browser;
        match choice.kind {
            ChoiceKind::Browser => {
                name = self.state.launch_label(choice);
                tooltip = name.clone();
                if self
                    .state
                    .running
                    .get(choice.browser)
                    .copied()
                    .unwrap_or(false)
                {
                    details.push((tr_key(lang, "Запущен").to_string(), Tone::Success));
                }
                if browser.is_default {
                    details.push((tr_key(lang, "По умолчанию").to_string(), Tone::Accent));
                }
                if !browser.exists {
                    details.push((tr_key(lang, "Путь не найден").to_string(), Tone::Warning));
                }
                let visible_containers_single = disc
                    .and_then(|d| {
                        d.single_profile.as_deref().map(|single| {
                            d.containers_of(single)
                                .iter()
                                .filter(|c| {
                                    !prefs.is_some_and(|pr| {
                                        pr.hidden_containers
                                            .iter()
                                            .any(|(prof, cont)| prof == single && cont == &c.id)
                                    })
                                })
                                .count()
                        })
                    })
                    .unwrap_or(0);
                has_expand =
                    disc.is_some_and(|d| d.profiles.len() > 1 || visible_containers_single > 0);
                expanded = self.state.expanded_browsers.contains(&norm);
                if has_expand {
                    if disc.is_some_and(|d| d.profiles.len() > 1) {
                        let n = disc
                            .map(|d| {
                                d.profiles
                                    .iter()
                                    .filter(|pr| !prefs.is_some_and(|p| p.hidden.contains(&pr.id)))
                                    .count()
                            })
                            .unwrap_or(0);
                        details.push((
                            data::count_label(lang, data::CountKind::Profiles, n),
                            Tone::Neutral,
                        ));
                    } else {
                        details.push((
                            data::count_label(
                                lang,
                                data::CountKind::Containers,
                                visible_containers_single,
                            ),
                            Tone::Neutral,
                        ));
                    }
                }
                icon = self.icons.get(&norm).cloned().flatten();
                if icon.is_none() {
                    // Слот значка зарезервирован всегда: rows_ext рисует плитку с инициалом.
                    icon_slot = true;
                }
                secondary_name = Some(format!("{}: {}", tr_key(lang, "Папка программы"), name));
            }
            ChoiceKind::Profile => {
                let pid = choice.profile.as_deref().unwrap_or("").to_string();
                name = self.state.launch_label(choice);
                // Путь нужен для различения тёзок, он доступен в подсказке.
                tooltip = disc
                    .and_then(|d| d.profile_by_id(&pid))
                    .map_or_else(|| name.clone(), |profile| format!("{name}\n{}", profile.id));
                base_h = density.subrow_h;
                name_size = density.profile_name_size;
                let eff_id = prefs.and_then(|p| p.default.as_deref());
                let cont_count = disc.map_or(0, |d| {
                    d.containers_of(&pid)
                        .iter()
                        .filter(|c| {
                            !prefs.is_some_and(|pr| {
                                pr.hidden_containers
                                    .iter()
                                    .any(|(prof, cont)| prof == &pid && cont == &c.id)
                            })
                        })
                        .count()
                });
                if eff_id == Some(pid.as_str()) {
                    details.push((tr_key(lang, "Основной").to_string(), Tone::Accent));
                }
                if cont_count > 0 {
                    details.push((
                        data::count_label(lang, data::CountKind::Containers, cont_count),
                        Tone::Neutral,
                    ));
                }
                has_expand = cont_count > 0;
                let expand_key = format!("{norm}|{pid}");
                expanded = self.state.expanded_profiles.contains(&expand_key);
                expand_label = tr_key(lang, "Контейнеры").to_string();
                let key = format!("{norm}|{pid}");
                icon = self.avatars.get(&key).cloned().flatten();
                if icon.is_none() {
                    icon_slot = true;
                }
            }
            ChoiceKind::Container => {
                let pid = choice.profile.as_deref().unwrap_or("").to_string();
                let cid = choice.container.as_deref().unwrap_or("").to_string();
                name = self.state.launch_label(choice);
                tooltip = format!(
                    "{}\n{}",
                    name,
                    tr_key(
                        lang,
                        "Для открытия ссылки в контейнере нужно расширение «Open external links in a container» — оно обрабатывает ext+container:; без него Firefox такой адрес не откроет."
                    )
                );
                details.push((tr_key(lang, "Нужно расширение").to_string(), Tone::Warning));
                base_h = density.subrow_h;
                name_size = density.profile_name_size;
                expand_label = tr_key(lang, "Контейнеры").to_string();
                let key = format!("dot|{norm}|{pid}|{cid}");
                icon = self.avatars.get(&key).cloned().flatten();
                if icon.is_none() {
                    icon_slot = true;
                }
            }
        }
        let (mask_kind, mask_reason) = self.state.privacy_mask(choice);
        let mask_base = tr_key(lang, "Открыть приватно в {}").replacen("{}", &name, 1);
        let mask_tip = if mask_kind == MaskKind::Active {
            match digit {
                Some(n) => format!("{mask_base} · Alt+{n}"),
                None => mask_base.clone(),
            }
        } else {
            mask_reason
        };
        let mask = MaskSpec::new(mask_kind, mask_base).tooltip(mask_tip);
        let states: Vec<&str> = details.iter().map(|(t, _)| t.as_str()).collect();
        let accessible = row_accessible_name(&name, digit, &states);
        let tooltip = if let Some(n) = digit {
            tr_key(lang, "Клавиша {} — {}")
                .replacen("{}", &n.to_string(), 1)
                .replacen("{}", &tooltip, 1)
        } else {
            tooltip
        };
        RowModel {
            idx,
            digit,
            name,
            details,
            has_expand,
            expanded,
            expand_label,
            mask,
            tooltip,
            accessible,
            is_browser,
            browser_idx: choice.browser,
            icon,
            icon_slot,
            base_h,
            name_size,
            secondary_name,
        }
    }

    fn build_list_row(
        &self,
        model: &RowModel,
        palette: Palette,
        zoom: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        use anvil_gpui::rows_ext::RowDensity as KitDensity;
        use anvil_gpui::rows_ext::{RAIL_DIGIT_W, rail_offsets};
        let density = self.state.density();
        let kit_density = KitDensity {
            browser_h: model.base_h * zoom,
            subrow_h: model.base_h * zoom,
            icon_slot: density.icon_slot * zoom,
            icon_box: density.icon_box * zoom,
            browser_name_size: model.name_size * zoom,
            profile_name_size: model.name_size * zoom,
        };
        let key = PickerState::row_key(&self.state.choices[model.idx]);
        let idx = model.idx;
        let focus = self
            .row_focus
            .get(&key)
            .cloned()
            .unwrap_or_else(|| cx.focus_handle());
        let selected = self.state.selected == model.idx;
        let mut row = ListRow::at(
            selection_palette(palette, selected),
            ElementId::from(format!("picker-row-{}", model.idx)),
            model.accessible.clone(),
        )
        .label(model.name.clone())
        .selected(selected)
        .focus(focus)
        .density(kit_density)
        .height(model.base_h * zoom)
        .variant(RowVariant::Grouped)
        .tooltip(model.tooltip.clone())
        .mask(model.mask.clone())
        .on_click(cx, move |this, window, cx| {
            this.handle_action(ClickAction::RowConfirm(idx), window, cx);
        })
        .on_mask_click(cx, move |this, window, cx| {
            this.handle_action(ClickAction::RowMask(idx), window, cx);
        });
        if let Some(icon) = &model.icon {
            row = row.icon(icon.clone());
        } else if model.icon_slot {
            row = row.icon_slot(density.icon_slot * zoom, density.icon_box * zoom);
        }
        for (text, tone) in &model.details {
            row = row.detail(text.clone(), *tone);
        }
        if model.has_expand {
            row = row
                .expand(
                    model.expanded,
                    format!("{}: {}", model.expand_label, model.name),
                )
                .on_expand_click(cx, move |this, window, cx| {
                    this.handle_action(ClickAction::RowExpand(idx), window, cx);
                });
        }
        if model.is_browser {
            let name = model
                .secondary_name
                .clone()
                .unwrap_or_else(|| model.name.clone());
            row = row.icon_secondary_name(name).on_icon_secondary_click(
                cx,
                move |this, window, cx| {
                    this.handle_action(ClickAction::RowFolder(idx), window, cx);
                },
            );
        }
        // Набор резервирует место цифры при наличии маски. Рисуем клавишу
        // в этом слоте без отдельного фокуса и обработчика: клик ведёт строка.
        let mut wrap = div().relative().w_full().flex_none().child(row);
        if let Some(digit) = model.digit {
            let (fill, ink, edge) = if selected {
                (palette.accent, palette.on_accent, palette.accent)
            } else {
                (palette.raised, palette.text, palette.border_strong)
            };
            let side = (RAIL_DIGIT_W * zoom).min(26.0);
            let right = -rail_offsets(0.0).digit_x - (RAIL_DIGIT_W + side) / 2.0;
            wrap = wrap.child(
                div()
                    .absolute()
                    .right(px(right))
                    .top(px((model.base_h * zoom - side) / 2.0))
                    .size(px(side))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(5.0))
                    .border_1()
                    .border_color(col(edge))
                    .bg(col(fill))
                    .text_color(col(ink))
                    .font(TextRole::mono(13.0).font())
                    .text_size(px(13.0 * side / RAIL_DIGIT_W))
                    .child(digit.to_string()),
            );
        }
        wrap
    }

    fn render_header_favicon(&self, zoom: f32, palette: Palette) -> impl IntoElement + use<> {
        let slot = div()
            .w(zp(zoom, 16.0))
            .h(zp(zoom, 16.0))
            .flex_none()
            .rounded(zp(zoom, 4.0))
            .overflow_hidden();
        if let Some(rgba) = &self.favicon_rgba
            && let Some(image) = rgba_render_image(rgba, 32, 32)
        {
            slot.child(
                img(image)
                    .w(zp(zoom, 16.0))
                    .h(zp(zoom, 16.0))
                    .object_fit(ObjectFit::Contain),
            )
        } else {
            let icon = if self.state.file_link.is_some() {
                Icon::File
            } else {
                Icon::External
            };
            slot.child(icon.element(zp(zoom, 16.0), col(palette.weak)))
        }
    }

    /// Карточка баннера обновления (та же поверхность, что в настройках,
    /// но в узком окне выбора текст — строкой сверху, кнопки — строкой под
    /// ним: в одну строку с тремя кнопками текст не помещается). Высота
    /// карточки — из зоны состояния минус зазор 8 под ней.
    fn render_update_banner(
        &self,
        palette: Palette,
        zoom: f32,
        cx: &mut Context<Self>,
    ) -> Option<anvil_gpui::gpui::AnyElement> {
        let info = self.update_banner_info()?;
        let lang = self.state.lang;
        let zone_h = self.state.update_banner_zone_h;
        if zone_h <= 0.0 {
            return None;
        }
        let text_color = match &info.kind {
            UpdateBannerKind::Ready if self.update_restart_error.is_none() => palette.success,
            UpdateBannerKind::Ready | UpdateBannerKind::FailedRetry => palette.danger,
            _ => palette.text,
        };
        let mut card = div()
            .h(zp(zoom, (zone_h - 8.0).max(0.0)))
            .w_full()
            .flex()
            .flex_col()
            .px(zp(zoom, 12.0))
            .py(zp(zoom, 8.0))
            .rounded(zp(zoom, 10.0))
            .border_1()
            .border_color(col(surface_border(&palette)))
            .bg(col(palette.card))
            .child(
                kv_font(div().w_full(), TextRole::new(13.5), 13.5, zoom, text_color)
                    .child(info.line.clone()),
            );
        let buttons: Option<anvil_gpui::gpui::AnyElement> = match &info.kind {
            UpdateBannerKind::Available(version_ref) => {
                let version = version_ref.clone();
                Some(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(zp(zoom, 8.0))
                        .child(
                            Button::primary(
                                palette,
                                "picker-update-install",
                                text(lang, "Установить"),
                            )
                            .focus(self.focus_update_install.clone())
                            .on_click(cx, |this, window, cx| {
                                this.handle_action(ClickAction::UpdateInstall, window, cx)
                            }),
                        )
                        .child(
                            Button::secondary(
                                palette,
                                "picker-update-skip",
                                text(lang, "Пропустить эту версию"),
                            )
                            .focus(self.focus_update_skip.clone())
                            .on_click(cx, move |this, window, cx| {
                                this.handle_action(
                                    ClickAction::UpdateSkip(version.clone()),
                                    window,
                                    cx,
                                )
                            }),
                        )
                        .child(
                            Button::secondary(palette, "picker-update-later", text(lang, "Позже"))
                                .focus(self.focus_update_later.clone())
                                .on_click(cx, |this, window, cx| {
                                    this.handle_action(ClickAction::UpdateLater, window, cx)
                                }),
                        )
                        .into_any_element(),
                )
            }
            UpdateBannerKind::Ready => Some(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(zp(zoom, 8.0))
                    .child(
                        Button::secondary(palette, "picker-update-later", text(lang, "Позже"))
                            .focus(self.focus_update_later.clone())
                            .on_click(cx, |this, window, cx| {
                                this.handle_action(ClickAction::UpdateLater, window, cx)
                            }),
                    )
                    .child(
                        Button::primary(
                            palette,
                            "picker-update-restart",
                            text(lang, "Перезапустить"),
                        )
                        .focus(self.focus_update_restart.clone())
                        .on_click(cx, |this, window, cx| {
                            this.handle_action(ClickAction::UpdateRestart, window, cx)
                        }),
                    )
                    .into_any_element(),
            ),
            UpdateBannerKind::FailedRetry => Some(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(zp(zoom, 8.0))
                    .child(
                        Button::secondary(palette, "picker-update-hide", text(lang, "Скрыть"))
                            .focus(self.focus_update_hide.clone())
                            .on_click(cx, |this, window, cx| {
                                this.handle_action(ClickAction::UpdateHide, window, cx)
                            }),
                    )
                    .child(
                        Button::primary(palette, "picker-update-retry", text(lang, "Повторить"))
                            .focus(self.focus_update_retry.clone())
                            .on_click(cx, |this, window, cx| {
                                this.handle_action(ClickAction::UpdateRetry, window, cx)
                            }),
                    )
                    .into_any_element(),
            ),
            UpdateBannerKind::Downloading => None,
        };
        if let Some(buttons) = buttons {
            card = card
                .child(div().h(zp(zoom, 6.0)).flex_none())
                .child(buttons);
        }
        Some(
            div()
                .h(zp(zoom, zone_h))
                .w_full()
                .flex()
                .flex_col()
                .child(card)
                .into_any_element(),
        )
    }

    fn render_help_panel(
        &self,
        palette: Palette,
        window: &Window,
        zoom: f32,
        cx: &mut Context<Self>,
    ) -> HelpPanel {
        let lang = self.state.lang;
        let items: Vec<HelpItem> = crate::help_items()
            .iter()
            .map(|&(keys, label)| {
                let label_tr = tr_key(lang, label);
                let name = format!("{}: {}", keys.join(" "), label_tr);
                HelpItem::with_keys(name, label_tr, keys)
            })
            .collect();
        let width = f32::from(window.viewport_size().width);
        // Панель живёт в содержимом под клиентской шапкой: высота окна
        // для её расчёта — без шапки, иначе панель выше контента на шапку.
        let height =
            f32::from(window.viewport_size().height) - f32::from(zp(zoom, model::TITLEBAR_H));
        let reserved = HINT_ZONE_H * zoom;
        HelpPanel::new(
            palette,
            "switcheroo-help",
            tr_key(lang, "Клавиши"),
            tr_key(lang, "Закрыть помощь"),
            tr_key(lang, "Esc — закрыть помощь"),
            items,
        )
        .content_width(width)
        .window_height(height)
        .reserved_bottom_h(reserved)
        .focus_handles(self.help_handles.clone())
        .scroll_handle(self.help_scroll.clone())
        .on_close(cx, |this, window, cx| {
            this.close_help(window, cx);
        })
    }
}

impl Render for PickerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.preload_assets();
        let palette = current_palette(cx, window);
        let lang = self.state.lang;
        let zoom = self.state.zoom;
        let lang_kit = match lang {
            LangCfg::Ru => Lang::Ru,
            LangCfg::En => Lang::En,
        };

        // Зону баннера пересчитываем до плана высоты: текст и высота окна
        // всегда синхронны, даже если рендер пришёл не от опроса updater.
        self.refresh_update_banner();

        // Высота окна следует за содержимым (в живом окне — с потолком монитора).
        // target/min/потолок здесь — по содержимому; окно = содержимое
        // плюс клиентская шапка кита сверху (window_h_with_titlebar).
        let plan = self.state.window_plan();
        let desired = self.state.desired_height();
        let target_base = match self.state.demo_fixed_h {
            Some(fixed) => fixed,
            None => desired.min(plan.2),
        };
        let min_h = zp(
            zoom,
            crate::model::window_h_with_titlebar(if self.state.demo_fixed_h.is_some() {
                180.0
            } else {
                200.0
            }),
        );
        anvil_gpui::window::resize_to_fit_height(
            window,
            zp(zoom, model::window_h_with_titlebar(target_base)),
            min_h,
            Some(zp(zoom, model::window_h_with_titlebar(plan.2))),
        );

        if self.state.browsers.is_empty()
            || self.state.error.is_some()
            || self.state.save_error.is_some()
        {
            // Панель «Все клавиши» не живёт поверх пустого/ошибочного экрана.
            if self.state.help_open {
                self.state.help_open = false;
            }
        }

        let mut parts: Vec<anvil_gpui::gpui::AnyElement> = Vec::new();

        // ── Баннер обновления (первым, над шапкой адреса) ─────────────────
        // Виден на обычном экране и в состояниях окна выбора (пустой список,
        // ошибка запуска, правка адреса); высоту даёт зона в состоянии.
        if let Some(banner) = self.render_update_banner(palette, zoom, cx) {
            parts.push(banner);
        }

        // ── Шапка / правка адреса ──────────────────────────────────────────
        if self.state.editing_url {
            // Esc прямо на контейнере правки: закрыть правку можно всегда,
            // даже если клавиша дошла сначала до поля ввода.
            let mut head = div()
                .w_full()
                .flex()
                .flex_col()
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        this.cancel_url_edit(window, cx);
                        cx.stop_propagation();
                    }
                }))
                // Во время правки favicon не показываем и слот под него не
                // резервируем: поле занимает всю ширину строки — с теми же
                // боковыми границами, что остальное содержимое шапки (поле 14
                // корня окна), без сдвига на слот фавиконки.
                .child(
                    div()
                        .h(zp(zoom, HEADER_EDIT_H))
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .child(
                            div()
                                .flex_1()
                                .min_w(zp(zoom, 0.0))
                                .h(zp(zoom, 30.0))
                                .child(self.url_input.clone()),
                        ),
                );
            if let Some(err) = self.state.url_edit_error {
                head = head.child(
                    div()
                        .h(zp(zoom, URL_EDIT_ERROR_H))
                        .w_full()
                        .flex()
                        .items_center()
                        .child(
                            kv_font(div(), TextRole::new(12.5), 12.5, zoom, palette.danger)
                                .child(err.message(lang)),
                        ),
                );
            }
            // Видимое действие выхода из правки рядом с подсказкой: Esc тоже
            // отменяет, но щелчок по «Отмена» — явный путь.
            let cancel_label = tr_key(lang, "Отмена");
            let cancel = div()
                .id(ElementId::from("picker-url-edit-cancel"))
                .role(Role::Button)
                .aria_label(cancel_label)
                .flex()
                .flex_none()
                .items_center()
                .h(zp(zoom, 20.0))
                .px(zp(zoom, 2.0))
                .rounded(zp(zoom, 4.0))
                .cursor_pointer()
                .font(TextRole::semibold(12.0).font())
                .text_size(zp(zoom, 12.0))
                .text_color(col(palette.accent_text))
                .hover(move |style| style.bg(col(palette.hover)))
                .child(cancel_label)
                .on_click(cx.listener(|this, _e: &ClickEvent, window, cx| {
                    this.cancel_url_edit(window, cx);
                }));
            head = head.child(div().h(zp(zoom, 4.0)).flex_none()).child(
                div()
                    .h(zp(zoom, 20.0))
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        kv_font(div(), TextRole::new(12.0), 12.0, zoom, palette.weak)
                            .child(tr_key(lang, "Enter — подтвердить, Esc — отмена")),
                    )
                    .child(cancel),
            );
            parts.push(head.into_any_element());
        } else {
            let search_visible = self.state.search_visible();
            let header_h = if search_visible {
                HEADER_INNER_SEARCH_H
            } else {
                HEADER_INNER_H
            };
            let shown_url = self.state.effective_url().to_owned();
            let mut header_tip = shown_url.clone();
            if !self.state.use_original
                && let Some(original_inner) = &self.state.original_url
            {
                header_tip = format!(
                    "{}\n{}",
                    header_tip,
                    tr_key(lang, "Исходная ссылка: {}").replacen("{}", original_inner, 1)
                );
            }
            if let Some(staged) = &self.state.staged_launch {
                header_tip = format!(
                    "{}\n{}",
                    header_tip,
                    tr_key(lang, "После правила: {}").replacen("{}", staged, 1)
                );
            }
            if let Some(wrapper) = &self.state.wrapper_url {
                header_tip = format!(
                    "{}\n{}\n{}",
                    header_tip,
                    tr_key(lang, "Оригинал: {}").replacen("{}", wrapper, 1),
                    self.state.open_mode_label(lang)
                );
            }
            let (host, path) = data::split_host_path(&shown_url);
            // Запуск без адреса: в шапке подпись, а не пустое место.
            let host = if host.is_empty() {
                match lang {
                    LangCfg::Ru => "Ссылка не выбрана".to_string(),
                    LangCfg::En => "No link selected".to_string(),
                }
            } else {
                host
            };
            let text_col = div()
                .id(ElementId::from("picker-header-text"))
                .role(Role::Label)
                .aria_label(shown_url.clone())
                .flex_1()
                .min_w(zp(zoom, 0.0))
                .flex()
                .flex_col()
                .justify_center()
                .child(
                    div()
                        .w_full()
                        .min_w(zp(zoom, 0.0))
                        .truncate()
                        .whitespace_nowrap()
                        .font(TextRole::semibold(18.0).font())
                        .line_height(zp(zoom, 22.0))
                        .text_size(zp(zoom, 18.0))
                        .text_color(col(palette.text))
                        .child(host),
                );
            let mut text_col = text_col;
            if !path.is_empty() {
                text_col = text_col.child(
                    div()
                        .w_full()
                        .min_w(zp(zoom, 0.0))
                        .truncate()
                        .whitespace_nowrap()
                        .font(TextRole::mono(12.5).font())
                        .line_height(zp(zoom, 16.0))
                        .text_size(zp(zoom, 12.5))
                        .text_color(col(palette.weak))
                        .child(path),
                );
            }
            let text_col = attach_tooltip(text_col, header_tip, palette);
            let pencil_name = tr_key(lang, "Изменить адрес");
            let pencil_tip = format!("{pencil_name} · F2");
            let gear_name = tr_key(lang, "Настройки");
            let pencil = IconButton::new(palette, "picker-pencil", Icon::Pencil, pencil_name)
                .tooltip(pencil_tip)
                .disabled(self.state.launched || self.state.file_link.is_some())
                .focus(self.focus_pencil.clone())
                .on_click(cx, |this, window, cx| {
                    this.handle_action(ClickAction::Pencil, window, cx)
                });
            let pinned = self.state.pinned;
            let pin_name = tr_key(
                lang,
                if pinned {
                    "Открепить окно"
                } else {
                    "Закрепить поверх всех"
                },
            );
            let mut pin_palette = palette;
            let mut pin = div().flex_none().rounded(zp(zoom, 6.0));
            if pinned {
                pin_palette.weak = palette.accent_text;
                pin = pin.bg(col(palette.soft(palette.accent)));
            }
            let pin = pin.child(
                IconButton::new(pin_palette, "picker-pin", Icon::Pin, pin_name)
                    .tooltip(format!("{pin_name} · F1"))
                    .focus(self.focus_pin.clone())
                    .on_click(cx, |this, window, cx| {
                        this.handle_action(ClickAction::Pin, window, cx)
                    }),
            );
            let gear = IconButton::new(palette, "picker-gear", Icon::Gear, gear_name)
                .disabled(self.state.launched)
                .focus(self.focus_gear.clone())
                .on_click(cx, |this, window, cx| {
                    this.handle_action(ClickAction::Gear, window, cx)
                });
            let title_row = div()
                .h(zp(zoom, 38.0))
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .child(self.render_header_favicon(zoom, palette))
                .child(div().w(zp(zoom, 10.0)).flex_none())
                .child(text_col)
                .child(div().w(zp(zoom, 6.0)).flex_none())
                .child(pencil)
                .child(div().w(zp(zoom, 4.0)).flex_none())
                .child(pin)
                .child(div().w(zp(zoom, 4.0)).flex_none())
                .child(gear);
            let slot = if search_visible {
                div()
                    .h(zp(zoom, 30.0))
                    .w_full()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w(zp(zoom, 0.0))
                            .h(zp(zoom, 30.0))
                            .child(self.search_input.clone()),
                    )
                    .into_any_element()
            } else {
                let caption = data::picker_caption(lang, self.state.source_exe.as_deref());
                let caption_el = {
                    let mut c = div()
                        .id(ElementId::from("picker-caption"))
                        .flex_1()
                        .min_w(zp(zoom, 0.0))
                        .truncate()
                        .whitespace_nowrap()
                        .font(TextRole::semibold(12.0).font())
                        .text_size(zp(zoom, 12.0))
                        .text_color(col(palette.weak))
                        .child(caption);
                    if let Some(tip) = self.state.source_exe.clone().filter(|s| !s.is_empty()) {
                        c = attach_tooltip(c, tip, palette);
                    }
                    c
                };
                let mode_link =
                    if self.state.wrapper_url.is_some() || self.state.staged_launch.is_some() {
                        let label = self.state.open_mode_label(lang);
                        let tip = self.state.toggle_action_label(lang);
                        Some(action_link(
                            ElementId::from("picker-link-mode"),
                            label,
                            tip.clone(),
                            Some(tip),
                            &self.focus_link_mode,
                            palette,
                            zoom,
                            12.0,
                            true,
                            palette.accent_text,
                            ClickAction::LinkMode,
                            cx,
                        ))
                    } else {
                        None
                    };
                let mut row = div()
                    .h(zp(zoom, 16.0))
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .child(caption_el);
                if let Some(link) = mode_link {
                    row = row.child(link);
                }
                if !self.state.browsers.is_empty() {
                    let label = tr_key(lang, "Поиск");
                    let tip = format!("{label} · Ctrl+F");
                    let search = action_link(
                        ElementId::from("picker-search-btn"),
                        label.into(),
                        tip.clone(),
                        Some(tip),
                        &self.focus_search_btn,
                        palette,
                        zoom,
                        12.0,
                        true,
                        palette.weak,
                        ClickAction::Search,
                        cx,
                    )
                    .gap(zp(zoom, 5.0))
                    .ml(zp(zoom, 8.0))
                    .child(Icon::Search.element(zp(zoom, 14.0), col(palette.weak)));
                    row = row.child(search);
                }
                row.into_any_element()
            };
            let header = div()
                .h(zp(zoom, header_h))
                .w_full()
                .flex()
                .flex_col()
                .child(title_row)
                .child(div().h(zp(zoom, 8.0)).flex_none())
                .child(slot);
            parts.push(header.into_any_element());

            // ── Индикатор очистки ──────────────────────────────────────────
            if self.state.cleaned_indicator_visible() {
                let use_original = self.state.use_original;
                let (label, accessible) = if use_original {
                    (
                        tr_key(lang, "Очищенная").to_string(),
                        tr_key(lang, "Показать очищенную ссылку").to_string(),
                    )
                } else {
                    (
                        tr_key(lang, "Оригинал").to_string(),
                        tr_key(lang, "Показать исходную ссылку").to_string(),
                    )
                };
                let other_url = if use_original {
                    self.state.url.clone()
                } else {
                    self.state.original_url.clone().unwrap_or_default()
                };
                let text =
                    data::cleaned_indicator_text(lang, &self.state.removed_params, use_original);
                let left = attach_tooltip(
                    div()
                        .id(ElementId::from("picker-cleaned-label"))
                        .flex_1()
                        .min_w(zp(zoom, 0.0))
                        .truncate()
                        .whitespace_nowrap()
                        .font(TextRole::new(12.5).font())
                        .text_size(zp(zoom, 12.5))
                        .text_color(col(palette.weak))
                        .child(text),
                    other_url.clone(),
                    palette,
                );
                let action = action_link(
                    ElementId::from("picker-cleaned-toggle"),
                    label,
                    accessible,
                    Some(other_url),
                    &self.focus_cleaned,
                    palette,
                    zoom,
                    12.5,
                    true,
                    palette.accent_text,
                    ClickAction::Cleaned,
                    cx,
                );
                parts.push(
                    div()
                        .h(zp(zoom, CLEANED_ZONE_H))
                        .w_full()
                        .pt(zp(zoom, 4.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .child(left)
                        .child(div().w(zp(zoom, 10.0)).flex_none())
                        .child(action)
                        .into_any_element(),
                );
            }
            // ── Строка ничьей ──────────────────────────────────────────────
            if self.state.tie_banner_visible() {
                let (explain, action_label, tip) =
                    data::tie_banner_texts(lang, self.state.tie_show_all);
                let h = self.state.tie_banner_height();
                let total = explain.chars().count() + 3 + action_label.chars().count();
                let one_line = total <= TIE_LINE_MAX_CHARS;
                let explain_el = attach_tooltip(
                    div()
                        .id(ElementId::from("picker-tie-explain"))
                        .min_w(zp(zoom, 0.0))
                        .flex_none()
                        .truncate()
                        .whitespace_nowrap()
                        .font(TextRole::new(12.5).font())
                        .text_size(zp(zoom, 12.5))
                        .text_color(col(palette.weak))
                        .child(explain),
                    tip.to_string(),
                    palette,
                );
                let action = action_link(
                    ElementId::from("picker-tie-action"),
                    action_label.to_string(),
                    action_label.to_string(),
                    None,
                    &self.focus_tie,
                    palette,
                    zoom,
                    12.5,
                    true,
                    palette.accent_text,
                    ClickAction::TieToggle,
                    cx,
                );
                let body = if one_line {
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .child(explain_el)
                        .child(div().w(zp(zoom, 8.0)).flex_none())
                        .child(
                            kv_font(div(), TextRole::new(12.5), 12.5, zoom, palette.weak)
                                .child("·"),
                        )
                        .child(div().w(zp(zoom, 8.0)).flex_none())
                        .child(action)
                } else {
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .w_full()
                                .min_w(zp(zoom, 0.0))
                                .font(TextRole::new(12.5).font())
                                .text_size(zp(zoom, 12.5))
                                .text_color(col(palette.weak))
                                .child(explain),
                        )
                        .child(div().w_full().flex().flex_row().justify_end().child(action))
                };
                parts.push(
                    div()
                        .h(zp(zoom, h))
                        .w_full()
                        .pt(zp(zoom, 4.0))
                        .flex()
                        .flex_col()
                        .child(body)
                        .into_any_element(),
                );
            }
        }

        // ── Список / пустые состояния ──────────────────────────────────────
        let filtered = self.state.filtered();
        if self.state.browsers.is_empty() {
            let (heading, note) = self.state.empty_texts();
            let name = tr_key(lang, "Открыть настройки");
            let empty = div()
                .h(zp(zoom, EMPTY_BLOCK_H))
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .rounded(zp(zoom, 10.0))
                .border_1()
                .border_color(col(surface_border(&palette)))
                .bg(col(palette.card))
                .child(
                    EmptyState::new(
                        palette,
                        "picker-empty",
                        "picker-empty",
                        Icon::Window,
                        heading,
                    )
                    .text(note),
                )
                .child(div().h(zp(zoom, 12.0)).flex_none())
                .child(
                    Button::primary(palette, "picker-empty-settings", name)
                        .focus(self.focus_empty_settings.clone())
                        .on_click(cx, |this, window, cx| {
                            this.handle_action(ClickAction::EmptySettings, window, cx)
                        }),
                );
            parts.push(empty.into_any_element());
        } else if filtered.is_empty() {
            let empty = div()
                .h(zp(zoom, EMPTY_SEARCH_BLOCK_H))
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .rounded(zp(zoom, 10.0))
                .border_1()
                .border_color(col(surface_border(&palette)))
                .bg(col(palette.card))
                .child(
                    EmptyState::new(
                        palette,
                        "picker-search-empty",
                        "picker-search-empty",
                        Icon::Search,
                        tr_key(lang, "Ничего не найдено"),
                    )
                    .text(tr_key(lang, "Попробуйте другой запрос.")),
                );
            parts.push(empty.into_any_element());
        } else {
            let list_h = (self.state.list_zone_height(&filtered)
                - (desired - target_base).max(0.0))
            .max(self.state.density().subrow_h);
            let segments = self.state.build_segments(&filtered);
            let mut list_children: Vec<anvil_gpui::gpui::AnyElement> = Vec::new();
            // Один прямой ребёнок на строку. Тогда индекс scroll_to_item
            // совпадает с позицией в результатах и при раскрытых группах.
            for seg in &segments {
                let divider = || {
                    div()
                        .w_full()
                        .h(zp(zoom, LIST_GAP_GROUP))
                        .flex_none()
                        .flex()
                        .items_center()
                        .px(zp(zoom, 14.0))
                        .child(div().flex_1().h(zp(zoom, 1.0)).bg(col(palette.border)))
                };
                let (idx, digit) = match seg {
                    Segment::Single { idx, digit } | Segment::Panel { idx, digit, .. } => {
                        (*idx, *digit)
                    }
                };
                let model = self.row_model(idx, digit, lang);
                let mut wrap = div().w_full().flex_none().flex().flex_col();
                if !list_children.is_empty() {
                    if model.is_browser {
                        wrap = wrap.child(divider());
                    } else {
                        wrap = wrap.pt(zp(zoom, LIST_GAP_INNER));
                    }
                }
                list_children.push(
                    wrap.child(self.build_list_row(&model, palette, zoom, cx))
                        .into_any_element(),
                );
                if let Segment::Panel { subs, .. } = seg {
                    for (i, &(sub_idx, sub_digit)) in subs.iter().enumerate() {
                        let sub = self.row_model(sub_idx, sub_digit, lang);
                        let indent = 10.0
                            + sub_indent(
                                self.state.choices[sub_idx].kind,
                                self.state.density().icon_slot,
                            );
                        let last = i + 1 == subs.len();
                        let gap = if i == 0 { PANEL_PAD } else { LIST_GAP_INNER };
                        let mut child = div().w_full().flex_none().flex().flex_col();
                        if i == 0 {
                            child = child.child(divider());
                        }
                        let midpoint = gap + sub.base_h / 2.0;
                        let branch = div()
                            .relative()
                            .pt(zp(zoom, gap))
                            .pl(zp(zoom, indent))
                            .child(
                                div()
                                    .absolute()
                                    .left(zp(zoom, 12.0))
                                    .top(px(0.0))
                                    .w(px(1.0))
                                    .h(zp(zoom, if last { midpoint } else { gap + sub.base_h }))
                                    .bg(col(palette.border_strong)),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .left(zp(zoom, 12.0))
                                    .top(zp(zoom, midpoint))
                                    .w(zp(zoom, indent - 10.0))
                                    .h(px(1.0))
                                    .bg(col(palette.border_strong)),
                            )
                            .child(self.build_list_row(&sub, palette, zoom, cx));
                        if last {
                            child = child.pb(zp(zoom, PANEL_PAD));
                        }
                        list_children.push(child.child(branch).into_any_element());
                    }
                }
            }
            let surface = div()
                .w_full()
                .flex()
                .flex_col()
                .rounded(zp(zoom, 10.0))
                .border_1()
                .border_color(col(surface_border(&palette)))
                .bg(col(palette.card))
                .overflow_hidden()
                .child(
                    div()
                        .id(ElementId::from("picker-list"))
                        .w_full()
                        .h(zp(zoom, list_h))
                        .flex()
                        .flex_col()
                        .overflow_y_scroll()
                        .track_scroll(&self.list_scroll)
                        .children(list_children),
                );
            parts.push(surface.into_any_element());
        }

        // ── Карточка «Запоминать» ──────────────────────────────────────────
        if self.state.remember_visible_flag && !self.state.browsers.is_empty() {
            let on = self.state.remember;
            let folder_mode = self.state.file_link.is_some();
            let title = tr_key(
                lang,
                if folder_mode {
                    "Запоминать для этой папки"
                } else {
                    "Запоминать для этого сайта"
                },
            );
            let subtitle = tr_key(
                lang,
                if folder_mode {
                    "Ваш выбор будет запомнен для файлов из этой папки и подпапок"
                } else {
                    "Ваш выбор будет запомнен для следующих визитов"
                },
            );
            let preview = self.state.remember_preview();
            let warning = if preview.is_some() {
                self.state.remember_warning_text()
            } else {
                None
            };
            let info_open = self.state.remember_info;
            let card_h =
                48.0 + if info_open {
                    model::REMEMBER_INFO_H
                } else {
                    0.0
                } + if preview.is_some() {
                    PREVIEW_ZONE_H
                } else {
                    0.0
                } + if warning.is_some() {
                    WARNING_ZONE_H
                } else {
                    0.0
                };
            let zone_h = 8.0 + card_h;

            let knob_fg = if on {
                palette.on_accent
            } else if palette.border_strong == palette.text {
                palette.bg
            } else {
                palette.card
            };
            let switch_track = div()
                .relative()
                .w(zp(zoom, 38.0))
                .h(zp(zoom, 20.0))
                .flex_none()
                .rounded(zp(zoom, 10.0))
                .bg(col(if on {
                    palette.accent
                } else {
                    palette.border_strong
                }))
                .child(
                    div()
                        .absolute()
                        .left(zp(zoom, if on { 21.0 } else { 3.0 }))
                        .top(zp(zoom, 3.0))
                        .w(zp(zoom, 14.0))
                        .h(zp(zoom, 14.0))
                        .rounded(zp(zoom, 7.0))
                        .bg(col(knob_fg)),
                );
            let title_row = div()
                .h(zp(zoom, 48.0))
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .px(zp(zoom, 12.0))
                .child(
                    kv_font(
                        div().flex_1().min_w(zp(zoom, 0.0)).truncate(),
                        TextRole::semibold(14.0),
                        14.0,
                        zoom,
                        palette.text,
                    )
                    .child(title),
                )
                .child(div().w(zp(zoom, 48.0)).flex_none())
                .child(switch_track);
            let mut card_col = div().w_full().flex().flex_col().child(title_row);
            let mut hint = subtitle.to_string();
            if let Some((host, browser_name)) = &preview {
                let full_subject = self
                    .state
                    .file_link
                    .as_ref()
                    .map_or(host.as_str(), |f| f.folder.as_str());
                hint = self.state.preview_line(full_subject, browser_name);
                let row = div()
                    .h(zp(zoom, PREVIEW_ZONE_H))
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_start()
                    .px(zp(zoom, 12.0))
                    .child(
                        kv_font(
                            div()
                                .flex_1()
                                .min_w(zp(zoom, 0.0))
                                .truncate()
                                .whitespace_nowrap(),
                            TextRole::mono(12.5),
                            12.5,
                            zoom,
                            palette.weak,
                        )
                        .child(host.clone()),
                    )
                    .child(
                        kv_font(
                            div().flex_none().whitespace_nowrap(),
                            TextRole::new(12.5),
                            12.5,
                            zoom,
                            palette.weak,
                        )
                        .child(" → "),
                    )
                    .child(
                        kv_font(
                            div()
                                .flex_none()
                                .max_w(zp(zoom, self.state.width_base() - 168.0))
                                .truncate()
                                .whitespace_nowrap(),
                            TextRole::semibold(12.5),
                            12.5,
                            zoom,
                            palette.accent_text,
                        )
                        .child(browser_name.clone()),
                    );
                card_col = card_col.child(row);
            }
            if info_open {
                let details = data::remember_help(lang, folder_mode);
                card_col = card_col.child(
                    kv_font(
                        div()
                            .w_full()
                            .h(zp(zoom, model::REMEMBER_INFO_H))
                            .px(zp(zoom, 12.0))
                            .line_height(zp(zoom, 17.0)),
                        TextRole::new(12.5),
                        12.5,
                        zoom,
                        palette.weak,
                    )
                    .child(details),
                );
            }
            if let Some(warning_text) = &warning {
                hint.push('\n');
                hint.push_str(warning_text);
                let row = div()
                    .h(zp(zoom, WARNING_ZONE_H))
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_start()
                    .px(zp(zoom, 12.0))
                    .pt(zp(zoom, 2.0))
                    .child(Icon::Warning.element(zp(zoom, 14.0), col(palette.danger)))
                    .child(div().w(zp(zoom, 5.0)).flex_none())
                    .child(
                        kv_font(
                            div().flex_1().min_w(zp(zoom, 0.0)).truncate(),
                            TextRole::new(12.5),
                            12.5,
                            zoom,
                            palette.danger,
                        )
                        .child(warning_text.clone()),
                    );
                card_col = card_col.child(row);
            }
            let mut card = div()
                .id(ElementId::from("picker-remember-card"))
                .role(Role::Switch)
                .aria_label(format!("{title}. {hint}"))
                .aria_toggled(if on { Toggled::True } else { Toggled::False })
                .w_full()
                .h(zp(zoom, card_h))
                .flex()
                .flex_col()
                .rounded(zp(zoom, 10.0))
                .border_1()
                .border_color(col(surface_border(&palette)))
                .bg(col(palette.card))
                .cursor_pointer()
                .hover(move |style| style.bg(col(palette.raised)))
                .focusable()
                .track_focus(&self.focus_remember)
                .child(card_col);
            card = focus_ring(card, &palette);
            card = attach_tooltip(card, hint, palette);
            card = card.on_click(cx.listener(|this, _e: &ClickEvent, window, cx| {
                this.handle_action(ClickAction::Remember, window, cx);
            }));
            let weak = cx.entity().downgrade();
            card = card.on_a11y_action(AccessibleAction::Click, move |_data, window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.handle_action(ClickAction::Remember, window, cx);
                });
            });
            // Сосед переключателя: щелчок и клавиши пояснения не всплывают
            // в обработчик карточки, даже если кнопка лежит над ней.
            let info_name = tr_key(
                lang,
                if info_open {
                    "Скрыть пояснение"
                } else {
                    "Подробнее: запоминание"
                },
            );
            let info = IconButton::new(palette, "picker-remember-info", Icon::Info, info_name)
                .focus(self.focus_remember_info.clone())
                .on_click(cx, |this, window, cx| {
                    this.handle_action(ClickAction::RememberInfo, window, cx);
                });
            parts.push(
                div()
                    .relative()
                    .h(zp(zoom, zone_h))
                    .w_full()
                    .pt(zp(zoom, 8.0))
                    .flex()
                    .flex_col()
                    .child(card)
                    .child(
                        div()
                            .absolute()
                            .block_mouse_except_scroll()
                            .right(zp(zoom, 60.0))
                            .top(zp(zoom, 32.0) - px(14.0))
                            .child(info),
                    )
                    .into_any_element(),
            );
        }

        // ── Ошибки или футер ───────────────────────────────────────────────
        if let Some((name, error)) = &self.state.error {
            let message = error.message(lang);
            let lines = error_lines(name, &message);
            let title = if self.state.launch_url().is_empty() {
                tr_key(lang, "Не удалось запустить браузер")
            } else {
                tr_key(lang, "Не удалось открыть ссылку")
            };
            let retry = tr_key(lang, "Повторить");
            let other = tr_key(lang, "Выбрать другой");
            let block = error_block(
                palette,
                zoom,
                lang,
                title,
                &format!("{name}: {message}"),
                lines,
                Button::primary(palette, "picker-error-retry", retry)
                    .focus(self.focus_error_retry.clone())
                    .on_click(cx, |this, window, cx| {
                        this.handle_action(ClickAction::ErrorRetry, window, cx)
                    }),
                Button::secondary(palette, "picker-error-other", other)
                    .focus(self.focus_error_choose.clone())
                    .on_click(cx, |this, window, cx| {
                        this.handle_action(ClickAction::ErrorChooseOther, window, cx)
                    }),
            );
            parts.push(block);
        } else if let Some(message) = self.state.save_error.clone() {
            let lines = error_lines("", &message);
            let title = tr_key(lang, "Браузер открыт, но правило не сохранено");
            let retry = tr_key(lang, "Повторить сохранение");
            let close = tr_key(lang, "Закрыть");
            let block = error_block(
                palette,
                zoom,
                lang,
                title,
                &message,
                lines,
                Button::primary(palette, "picker-save-retry", retry)
                    .focus(self.focus_save_retry.clone())
                    .on_click(cx, |this, window, cx| {
                        this.handle_action(ClickAction::SaveRetry, window, cx)
                    }),
                Button::secondary(palette, "picker-save-close", close)
                    .focus(self.focus_save_close.clone())
                    .on_click(cx, |this, window, cx| {
                        this.handle_action(ClickAction::SaveClose, window, cx)
                    }),
            );
            parts.push(block);
        } else if !self.state.browsers.is_empty() {
            let (l1, l2) = if self.state.editing_url {
                (tr_key(lang, "Подтвердить"), tr_key(lang, "Отмена"))
            } else {
                (tr_key(lang, "Открыть"), tr_key(lang, "Закрыть"))
            };
            let groups: [(&[&str], &str); 2] = [(&["Enter"], l1), (&["Esc"], l2)];
            let hints_name = key_hints_name(lang_kit, &groups);
            let all_keys = tr_key(lang, "Все клавиши");
            let footer = div()
                .h(zp(zoom, HINT_ZONE_H))
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(KeyHints::at(
                    palette,
                    ElementId::from("picker-key-hints"),
                    hints_name,
                    &groups,
                ))
                .child(
                    Button::ghost(palette, "picker-all-keys", all_keys)
                        .focus(self.focus_help_btn.clone())
                        .on_click(cx, |this, window, cx| {
                            this.handle_action(ClickAction::HelpOpen, window, cx)
                        }),
                );
            parts.push(footer.into_any_element());
        }

        let root = div()
            .id(ElementId::from("picker-root"))
            .role(Role::Group)
            .aria_label("Switcheroo")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(col(palette.bg))
            .font(TextRole::new(14.0).font())
            .text_size(zp(zoom, 14.0))
            .text_color(col(palette.text))
            .focusable()
            .track_focus(&self.root_focus)
            .on_key_down(cx.listener(Self::on_key_down))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .px(zp(zoom, 14.0))
                    .pt(zp(zoom, 14.0))
                    .pb(zp(zoom, model::BOTTOM_MARGIN_H))
                    .children(parts),
            );
        let mut root = root;
        if self.state.help_open {
            let panel = self.render_help_panel(palette, window, zoom, cx);
            root = root.child(panel);
        }
        root
    }
}

fn error_lines(name: &str, message: &str) -> usize {
    let chars = name.chars().count() + 2 + message.chars().count();
    ((chars as f32 / 48.0).ceil() as usize).max(1)
}

#[allow(clippy::too_many_arguments)]
fn error_block(
    palette: Palette,
    zoom: f32,
    _lang: LangCfg,
    title: &'static str,
    mono_text: &str,
    lines: usize,
    retry: Button,
    other: Button,
) -> anvil_gpui::gpui::AnyElement {
    div()
        .w_full()
        .flex()
        .flex_col()
        .mt(zp(zoom, 6.0))
        .rounded(zp(zoom, 10.0))
        .border_1()
        .border_color(col(palette.danger))
        .bg(col(palette.soft(palette.danger)))
        .p(zp(zoom, 12.0))
        .child(
            div()
                .h(zp(zoom, 18.0))
                .flex()
                .flex_row()
                .items_center()
                .gap(zp(zoom, 6.0))
                .child(Icon::Warning.element(zp(zoom, 14.0), col(palette.danger)))
                .child(
                    kv_font(
                        div().truncate(),
                        TextRole::semibold(13.5),
                        13.5,
                        zoom,
                        palette.text,
                    )
                    .child(title),
                ),
        )
        .child(div().h(zp(zoom, 4.0)).flex_none())
        .child(
            div()
                .h(zp(zoom, lines as f32 * 18.5 + 4.0))
                .w_full()
                .overflow_hidden()
                .font(TextRole::mono(12.5).font())
                .text_size(zp(zoom, 12.5))
                .text_color(col(palette.text))
                .child(mono_text.to_string()),
        )
        .child(div().h(zp(zoom, 10.0)).flex_none())
        .child(
            div()
                .h(zp(zoom, 30.0))
                .flex()
                .flex_row()
                .items_center()
                .child(retry)
                .child(div().w(zp(zoom, 8.0)).flex_none())
                .child(other),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    #[test]
    fn firefox_startup_distinguishes_exit_from_a_running_process() {
        use super::{Duration, FirefoxStartup as Start};

        let remaining = Start::TIMEOUT;
        assert_eq!(remaining, Duration::from_millis(300));
        assert_eq!(Start::observe(Some(127), remaining), Start::Failed(127));
        assert_eq!(Start::observe(Some(0), remaining), Start::Accepted);
        assert_eq!(
            Start::observe(None, remaining),
            Start::Wait(Duration::from_millis(15))
        );
        let last = Duration::from_millis(2);
        assert_eq!(Start::observe(None, last), Start::Wait(last));
        assert_eq!(Start::observe(Some(1), Duration::ZERO), Start::Failed(1));
        assert_eq!(Start::observe(None, Duration::ZERO), Start::Accepted);
    }

    #[test]
    fn selected_mask_cutouts_use_an_opaque_row_background() {
        for dark in [false, true] {
            let palette = super::Palette::new(dark, Default::default());
            let selected = super::selection_palette(palette, true);
            assert_eq!(selected.raised.a, 1.0);
            assert_eq!(selected.raised, palette.badge_fill(palette.accent));
            let normal = super::selection_palette(palette, false);
            assert_eq!(normal.raised, palette.raised);
        }
    }

    #[test]
    fn remember_help_matches_the_scope_in_both_languages() {
        use super::{LangCfg, data::remember_help};
        assert!(remember_help(LangCfg::En, true).contains("subfolders"));
        assert!(remember_help(LangCfg::Ru, true).contains("подпапки"));
        assert!(remember_help(LangCfg::En, false).contains("site"));
        assert!(remember_help(LangCfg::Ru, false).contains("сайта"));
    }

    #[test]
    fn group_indent_preserves_the_order_of_nested_levels() {
        use super::{ChoiceKind, sub_indent};
        for slot in [28.0, 44.0] {
            assert_eq!(sub_indent(ChoiceKind::Browser, slot), 0.0);
            assert!(
                sub_indent(ChoiceKind::Profile, slot) < sub_indent(ChoiceKind::Container, slot)
            );
        }
    }

    use super::toggled_topmost;

    /// F1 ведётся от фактического стиля окна: рассинхрон флага не даёт
    /// первому нажатию быть no-op.
    #[test]
    fn f1_toggles_from_actual_topmost() {
        assert!(!toggled_topmost(Some(true), false));
        assert!(toggled_topmost(Some(false), true));
        assert!(!toggled_topmost(None, true));
        assert!(toggled_topmost(None, false));
    }
}
