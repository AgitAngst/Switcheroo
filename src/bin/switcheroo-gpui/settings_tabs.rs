//! Вкладки экрана настроек: Браузеры, Правила, Программа.

#![allow(dead_code)]

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use anvil_gpui::fields::HotkeyField;
use anvil_gpui::gpui::prelude::*;
use anvil_gpui::gpui::{
    AccessibleAction, ClickEvent, Context, Div, ElementId, Hsla, KeyDownEvent, MouseButton,
    MouseDownEvent, Role, Stateful, Window, div, img, px,
};
use anvil_gpui::icons::Icon;
use anvil_gpui::palette::Palette;
use anvil_gpui::rows_ext::RasterIcon;
use anvil_gpui::select::SelectOption;
use anvil_gpui::surfaces::surface_border;
use anvil_gpui::text::Note;
use anvil_gpui::typography::Role as TextRole;
use anvil_gpui::{Button, EmptyState, Switch, Tone};

use crate::browsers::{self, normalize_exe};
use crate::config::{LangCfg, NoMatchAction, PickerDensity, PickerPosition, ThemeCfg};
use crate::settings_data::DataConfirm;
use crate::settings_data::{
    HELP_CLIPBOARD, HELP_CONFLICT, HELP_DIRECT, HELP_FALLBACK, HELP_FILES, HELP_JOURNAL,
    HELP_PRERELEASE, HELP_REDIRECT, HELP_SHORTCUT, HELP_TIE, HELP_TRACKING, HELP_UPDATES,
    HELP_WRAPPER, RowAction, TestDetailLine, fill1, fill2, normalize_test_url, text,
};
use crate::settings_model::{
    RAIL_BROWSER_W, RAIL_GAP, RAIL_PROFILE_W, ROW_H, SettingsState, shown_target_text,
};
use crate::settings_view::{MenuTarget, SettingsView};

fn color_of(color: anvil_gpui::gpui::Rgba) -> Hsla {
    color.into()
}

fn zp(zoom: f32, value: f32) -> anvil_gpui::gpui::Pixels {
    px(value * zoom)
}

/// Какая вкладка владеет левым вертикальным списком разделов.
#[derive(Clone, Copy)]
enum SectionList {
    Program,
    Rules,
}

fn static_str(s: &str) -> &'static str {
    static CACHE: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut map) = cache.lock() {
        if let Some(v) = map.get(s) {
            return v;
        }
        let leaked: &'static str = Box::leak(s.to_string().into_boxed_str());
        map.insert(s.to_string(), leaked);
        leaked
    } else {
        "—"
    }
}

impl SettingsView {
    #[allow(clippy::too_many_arguments)]
    fn radio_dot(
        &mut self,
        palette: Palette,
        key: &str,
        checked: bool,
        name: String,
        enabled: bool,
        cx: &mut Context<Self>,
        on_click: impl FnMut(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        use anvil_gpui::gpui::{Role, Stateful};
        let zoom = self.zoom;
        let focus = self.focus_for(key, cx);
        let mut dot = div()
            .w(zp(zoom, 12.0))
            .h(zp(zoom, 12.0))
            .rounded_full()
            .border_1()
            .border_color(color_of(palette.border_strong))
            .bg(color_of(palette.card));
        if checked {
            dot = dot.child(
                div().w_full().h_full().p(zp(zoom, 2.0)).child(
                    div()
                        .w_full()
                        .h_full()
                        .rounded_full()
                        .bg(color_of(palette.accent)),
                ),
            );
        }
        let el: Stateful<Div> = div()
            .id(ElementId::from(format!("radio-{key}")))
            .role(Role::Button)
            .aria_label(name)
            .aria_selected(checked)
            .w(zp(zoom, 28.0))
            .h(zp(zoom, ROW_H))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .focusable()
            .track_focus(&focus)
            .child(dot);
        if !enabled {
            return el;
        }
        let el = anvil_gpui::focus_ring(el, &palette);
        let handler = std::rc::Rc::new(std::cell::RefCell::new(on_click));
        let weak = cx.entity().downgrade();
        el.on_click(move |_e, window, app| {
            let handler = handler.clone();
            let _ = weak.update(app, |this, cx| {
                handler.borrow_mut()(this, window, cx);
            });
        })
    }

    fn browser_icon(&mut self, idx: usize, exe: &str, palette: Palette) -> Div {
        self.preload_icon(idx, exe);
        let key = normalize_exe(exe);
        let icon = self.icons.get(&key).cloned().flatten();
        self.icon_tile(icon.as_ref(), palette, self.zoom)
    }

    pub(crate) fn render_browsers_tab(
        &mut self,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> anvil_gpui::gpui::AnyElement {
        let zoom = self.zoom;
        let lang = self.state.lang;
        let mut col = div()
            .w_full()
            .flex()
            .flex_col()
            .child(self.group_label(palette, text(lang, "Порядок в окне выбора")));
        col = col.child(div().h(zp(zoom, 6.0)).flex_none());
        let mut card = self.card(palette);
        if self.state.rows.is_empty() {
            card = card.child(
                EmptyState::new(
                    palette,
                    "settings-browsers-empty",
                    "settings-browsers-empty",
                    Icon::Window,
                    text(lang, "Браузеры не найдены"),
                )
                .text(text(
                    lang,
                    "Установите браузер и запустите Switcheroo снова.",
                )),
            );
        } else {
            for idx in 0..self.state.rows.len() {
                if idx > 0 {
                    card = card.child(self.divider(palette));
                }
                card = card.child(div().h(zp(zoom, 9.0)).flex_none());
                card = card.child(self.browser_row(palette, idx, cx));
                // Профили/контейнеры выбранного браузера.
                let norm = normalize_exe(&self.state.rows[idx].browser.exe.clone());
                let disc = self.state.discovered.get(&norm).cloned();
                if let Some(disc) = disc {
                    // Видимость строк профилей — только флагом раскрытия:
                    // все группы стартуют свёрнутыми (живые настройки),
                    // разворачивают шеврон и щелчок по значку строки.
                    let visible = self.state.expanded_browsers.contains(&norm);
                    if visible {
                        card = card.child(self.profile_rows(palette, idx, &norm, &disc, cx));
                    }
                }
            }
            card = card.child(div().h(zp(zoom, 8.0)).flex_none());
        }
        col = col.child(card);
        col = col.child(div().h(zp(zoom, 10.0)).flex_none());
        // Нижние действия.
        let add = self.text_btn(
            palette,
            "add-browser",
            ElementId::from("settings-add-browser"),
            text(lang, "Добавить браузер…").to_string(),
            false,
            false,
            cx,
            |this, window, cx| this.apply_row_action(RowAction::AddBrowser, window, cx),
        );
        let refresh = self.text_btn(
            palette,
            "refresh-browsers",
            ElementId::from("settings-refresh-browsers"),
            text(lang, "Обновить список").to_string(),
            false,
            false,
            cx,
            |this, window, cx| this.apply_row_action(RowAction::Refresh, window, cx),
        );
        col = col.child(
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(add)
                .child(refresh),
        );
        col = col.child(div().h(zp(zoom, 14.0)).flex_none());
        col = col.child(self.group_label(palette, text(lang, "Системные настройки")));
        col = col.child(div().h(zp(zoom, 6.0)).flex_none());
        let def_btn = self.text_btn(
            palette,
            "default-browser",
            ElementId::from("settings-default-browser"),
            text(lang, "Браузер по умолчанию…").to_string(),
            false,
            self.state.demo,
            cx,
            |this, window, cx| this.apply_row_action(RowAction::DefaultBrowser, window, cx),
        );
        let reg_btn = self.text_btn(
            palette,
            "register",
            ElementId::from("settings-register"),
            text(lang, "Зарегистрировать…").to_string(),
            false,
            self.state.demo,
            cx,
            |this, window, cx| this.apply_row_action(RowAction::Register, window, cx),
        );
        col = col.child(
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(def_btn)
                .child(reg_btn),
        );
        col = col.child(div().h(zp(zoom, 6.0)).flex_none());
        // Диагностика регистрации.
        let (reg_label, reg_color) = match &self.state.system_diag.registration {
            crate::doctor::RegistrationStatus::CurrentExe => {
                (text(lang, "текущий exe"), palette.success)
            }
            crate::doctor::RegistrationStatus::OtherExe(_) => {
                (text(lang, "другой exe"), palette.warning)
            }
            crate::doctor::RegistrationStatus::NotRegistered => {
                (text(lang, "не зарегистрирован"), palette.weak)
            }
            crate::doctor::RegistrationStatus::Unknown => (text(lang, "неизвестно"), palette.faint),
        };
        col = col.child(
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .gap(zp(zoom, 8.0))
                .child(self.txt(
                    palette,
                    TextRole::new(13.0),
                    13.0,
                    palette.weak,
                    text(lang, "Регистрация"),
                ))
                .child(self.txt(palette, TextRole::new(13.0), 13.0, reg_color, reg_label)),
        );
        if let crate::doctor::RegistrationStatus::OtherExe(path) =
            &self.state.system_diag.registration
        {
            col = col.child(div().h(zp(zoom, 2.0)).flex_none()).child(
                self.txt(
                    palette,
                    TextRole::mono(12.5),
                    12.5,
                    palette.weak,
                    path.clone(),
                )
                .truncate(),
            );
        }
        for (scheme, choice) in [
            ("http", &self.state.system_diag.http),
            ("https", &self.state.system_diag.https),
        ] {
            let mut row = div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .gap(zp(zoom, 8.0))
                .child(div().w(zp(zoom, 48.0)).flex_none().child(self.txt(
                    palette,
                    TextRole::new(13.0),
                    13.0,
                    palette.weak,
                    format!("{scheme}:"),
                )));
            match choice {
                crate::doctor::DefaultChoiceStatus::Switcheroo => {
                    row = row.child(self.txt(
                        palette,
                        TextRole::new(13.0),
                        13.0,
                        palette.success,
                        "Switcheroo",
                    ));
                }
                crate::doctor::DefaultChoiceStatus::Other(progid) => {
                    row = row
                        .child(self.txt(
                            palette,
                            TextRole::new(13.0),
                            13.0,
                            palette.weak,
                            text(lang, "другой обработчик"),
                        ))
                        .child(
                            self.txt(
                                palette,
                                TextRole::mono(12.5),
                                12.5,
                                palette.weak,
                                progid.clone(),
                            )
                            .flex_1()
                            .min_w(zp(zoom, 0.0))
                            .truncate(),
                        );
                }
                crate::doctor::DefaultChoiceStatus::NotAssigned => {
                    row = row.child(self.txt(
                        palette,
                        TextRole::new(13.0),
                        13.0,
                        palette.weak,
                        text(lang, "не назначен"),
                    ));
                }
                crate::doctor::DefaultChoiceStatus::Unknown => {
                    row = row.child(self.txt(
                        palette,
                        TextRole::new(13.0),
                        13.0,
                        palette.faint,
                        text(lang, "неизвестно"),
                    ));
                }
            }
            col = col.child(row).child(div().h(zp(zoom, 2.0)).flex_none());
        }
        let other_handler = matches!(
            self.state.system_diag.http,
            crate::doctor::DefaultChoiceStatus::Other(_)
        ) || matches!(
            self.state.system_diag.https,
            crate::doctor::DefaultChoiceStatus::Other(_)
        );
        if other_handler {
            col = col.child(
                self.txt(
                    palette,
                    TextRole::new(12.5),
                    12.5,
                    palette.weak,
                    text(
                        lang,
                        "Windows выбирает другой обработчик — смените его в «Параметры → Приложения по умолчанию».",
                    )
                    .to_string(),
                )
                .w_full(),
            );
            col = col.child(div().h(zp(zoom, 4.0)).flex_none());
        }
        match &self.state.register_result.clone() {
            Some(Ok(())) => {
                col = col.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(zp(zoom, 5.0))
                        .child(Icon::Check.element(zp(zoom, 14.0), color_of(palette.success)))
                        .child(self.txt(
                            palette,
                            TextRole::new(13.0),
                            13.0,
                            palette.success,
                            text(lang, "Обработчик ссылок зарегистрирован"),
                        )),
                );
            }
            Some(Err(err)) => {
                col = col.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(zp(zoom, 5.0))
                        .child(Icon::Warning.element(zp(zoom, 14.0), color_of(palette.danger)))
                        .child(
                            self.txt(
                                palette,
                                TextRole::mono(12.5),
                                12.5,
                                palette.danger,
                                err.clone(),
                            )
                            .truncate(),
                        ),
                );
            }
            None => {}
        }
        col.into_any_element()
    }

    fn browser_row(&mut self, palette: Palette, idx: usize, cx: &mut Context<Self>) -> Div {
        let zoom = self.zoom;
        let lang = self.state.lang;
        let row = self.state.rows[idx].clone();
        let browser = row.browser.clone();
        let norm = normalize_exe(&browser.exe);
        let hidden = self.state.config.is_hidden(&norm);
        let profiles_toggle = self
            .state
            .discovered
            .get(&norm)
            .is_some_and(|d| !d.profiles.is_empty() || d.single_profile.is_some());
        let status: Option<(&'static str, Tone)> = if hidden {
            None
        } else if row.custom {
            Some((text(lang, "Свой"), Tone::Neutral))
        } else {
            let (label, tone) = SettingsState::status(&browser, lang);
            if label == text(lang, "Доступен") {
                None
            } else {
                Some((label, tone))
            }
        };
        // Третья строка пути при нехватке ширины (приближение по символам).
        let status_chars = status.map(|(l, _)| l.chars().count()).unwrap_or(0);
        let third = status.is_some() && status_chars > 12;
        let text_col = {
            let mut c = div().flex_1().min_w(zp(zoom, 0.0)).flex().flex_col();
            c = c.child(
                self.txt(
                    palette,
                    if hidden {
                        TextRole::new(14.0)
                    } else {
                        TextRole::semibold(14.0)
                    },
                    14.0,
                    if hidden { palette.faint } else { palette.text },
                    browser.name.clone(),
                )
                .truncate(),
            );
            if third {
                if let Some((label, tone)) = status {
                    c = c.child(
                        self.status_dot_text(palette, Some((label, tone)), zoom)
                            .into_any_element(),
                    );
                }
                c = c.child(
                    self.txt(
                        palette,
                        TextRole::mono(12.5),
                        12.5,
                        if hidden { palette.faint } else { palette.weak },
                        browser.exe.clone(),
                    )
                    .truncate(),
                );
            } else {
                let mut line2 = div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(zp(zoom, 6.0));
                if let Some((label, tone)) = status {
                    line2 = line2.child(self.status_dot_text(palette, Some((label, tone)), zoom));
                }
                line2 = line2.child(
                    self.txt(
                        palette,
                        TextRole::mono(12.5),
                        12.5,
                        if hidden { palette.faint } else { palette.weak },
                        browser.exe.clone(),
                    )
                    .flex_1()
                    .min_w(zp(zoom, 0.0))
                    .truncate(),
                );
                c = c.child(line2);
            }
            c
        };
        let up_btn = self.icon_btn(
            palette,
            &format!("browser-{idx}-up"),
            "browser-up",
            Icon::ChevronUp,
            text(lang, "Выше").to_string(),
            idx == 0,
            cx,
            move |this, window, cx| {
                this.apply_row_action(RowAction::MoveUp(idx), window, cx);
            },
        );
        let down_btn = self.icon_btn(
            palette,
            &format!("browser-{idx}-down"),
            "browser-down",
            Icon::ArrowDown,
            text(lang, "Ниже").to_string(),
            idx + 1 >= self.state.rows.len(),
            cx,
            move |this, window, cx| {
                this.apply_row_action(RowAction::MoveDown(idx), window, cx);
            },
        );
        let sw = self.switch_only(
            palette,
            &format!("browser-{idx}-show"),
            text(lang, "Показать в окне выбора").to_string(),
            !hidden,
            true,
            cx,
            move |this, window, cx| {
                this.apply_row_action(RowAction::ToggleHidden(idx), window, cx);
            },
        );
        let more_focus = self.focus_for(&format!("browser-{idx}-more"), cx);
        let more = anvil_gpui::IconButton::at(
            palette,
            ElementId::from(format!("browser-{idx}-more")),
            Icon::More,
            text(lang, "Ещё").to_string(),
        )
        .focus(more_focus.clone())
        .on_click(cx, move |this, window, cx| {
            this.toggle_row_menu(MenuTarget::Browser(idx), more_focus.clone(), window, cx);
        });
        // Границы этой кнопки — привязка меню: без них панель меню не
        // рисуется вовсе (anchor_bounds у Menu пуст). Захват — только у той
        // строки, чьё меню открыто, чтобы соседние не перебивали привязку.
        let more = if matches!(self.row_menu_target, Some(MenuTarget::Browser(i)) if i == idx) {
            div()
                .relative()
                .on_children_prepainted(self.row_menu_state.capture())
                .child(more)
        } else {
            div().relative().child(more)
        };
        // Шеврон раскрытия профилей (как в окне выбора): виден у любого
        // браузера со строками профилей (включая однопрофильный), слот
        // зарезервирован всегда — колонки соседних строк не сдвигаются.
        let expanded = self.state.expanded_browsers.contains(&norm);
        let profile_chevron = if profiles_toggle {
            let chevron_focus = self.focus_for(&format!("browser-{idx}-profiles"), cx);
            let chevron_norm = norm.clone();
            anvil_gpui::IconButton::at(
                palette,
                ElementId::from(format!("browser-{idx}-profiles")),
                anvil_gpui::rows_ext::chevron_icon(expanded),
                format!("{}: {}", text(lang, "Профили"), browser.name),
            )
            .focus(chevron_focus)
            .on_click(cx, move |this, window, cx| {
                this.apply_row_action(
                    RowAction::ToggleBrowserProfiles(chevron_norm.clone()),
                    window,
                    cx,
                );
            })
            .into_any_element()
        } else {
            div()
                .w(zp(zoom, 30.0))
                .h(zp(zoom, 30.0))
                .flex_none()
                .into_any_element()
        };
        let icon_tile = self.browser_icon(idx, &browser.exe, palette);
        let folder_exe = browser.exe.clone();
        let folder_exists = browser.exists;
        let icon_wrap = div()
            .id(ElementId::from(format!("browser-icon-{idx}")))
            .on_click(cx.listener(move |this, _e: &ClickEvent, window, cx| {
                if profiles_toggle {
                    this.apply_row_action(
                        RowAction::ToggleBrowserProfiles(norm.clone()),
                        window,
                        cx,
                    );
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                move |event: &MouseDownEvent, _window, _cx| {
                    if event.button == MouseButton::Right {
                        browsers::open_browser_folder(&folder_exe, folder_exists);
                    }
                },
            )
            .child(icon_tile);
        div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(zp(zoom, 8.0))
            .child(div().flex_none().child(icon_wrap))
            .child(text_col)
            .child(
                div()
                    .w(zp(zoom, RAIL_BROWSER_W))
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .gap(zp(zoom, RAIL_GAP))
                    .child(profile_chevron)
                    .child(up_btn)
                    .child(down_btn)
                    .child(sw)
                    .child(more),
            )
    }

    fn profile_rows(
        &mut self,
        palette: Palette,
        browser_idx: usize,
        norm: &str,
        disc: &crate::profiles::Discovered,
        cx: &mut Context<Self>,
    ) -> Div {
        let zoom = self.zoom;
        let lang = self.state.lang;
        let browser = self.state.rows[browser_idx].browser.clone();
        let prefs = self.state.config.profiles_for(norm).cloned();
        let mut col = div().w_full().flex().flex_col();
        let eff_default =
            crate::profiles::effective_default_profile(disc, prefs.as_ref()).map(|p| p.id.clone());
        let prefs_c = prefs.clone();
        let browser_c = browser.clone();
        let norm_c = norm.to_string();
        let add_profile_row = move |this: &mut Self,
                                    cx: &mut Context<Self>,
                                    col: Div,
                                    prof_id: String,
                                    prof_name: String,
                                    is_default: bool,
                                    with_radio: bool|
              -> Div {
            let prof_hidden = prefs_c
                .as_ref()
                .is_some_and(|pr| pr.hidden.contains(&prof_id));
            let status = if is_default {
                Some((text(lang, "Основной"), Tone::Accent))
            } else if prof_hidden {
                Some((text(lang, "Выключен"), Tone::Neutral))
            } else {
                None
            };
            let avatar_key = format!("{}|{}", normalize_exe(&browser_c.exe), prof_id);
            let avatar = if this.avatars.contains_key(&avatar_key) {
                this.avatars.get(&avatar_key).cloned().flatten()
            } else {
                let raster = if this.state.demo {
                    None
                } else {
                    crate::profiles::avatar_path_for(&browser_c.exe, &prof_id)
                        .and_then(|path| crate::profile_icons::decode_avatar_file(&path))
                        .and_then(|rgba| RasterIcon::from_rgba(32, 32, &rgba))
                };
                this.avatars.insert(avatar_key.clone(), raster.clone());
                raster
            };
            let mut text_c = div().flex_1().min_w(zp(zoom, 0.0)).flex().flex_col();
            text_c = text_c.child(
                this.txt(
                    palette,
                    TextRole::new(14.0),
                    14.0,
                    if prof_hidden {
                        palette.faint
                    } else {
                        palette.text
                    },
                    prof_name.clone(),
                )
                .truncate(),
            );
            let mut line2 = div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .gap(zp(zoom, 6.0));
            if let Some((label, tone)) = status {
                line2 = line2.child(this.status_dot_text(palette, Some((label, tone)), zoom));
            }
            line2 = line2.child(
                this.txt(
                    palette,
                    TextRole::mono(12.5),
                    12.5,
                    if prof_hidden {
                        palette.faint
                    } else {
                        palette.weak
                    },
                    prof_id.clone(),
                )
                .flex_1()
                .min_w(zp(zoom, 0.0))
                .truncate(),
            );
            text_c = text_c.child(line2);
            let norm2 = norm_c.clone();
            let pid2 = prof_id.clone();
            let sw = this.switch_only(
                palette,
                &format!("profile-{norm_c}-{prof_id}"),
                text(lang, "Показать в окне выбора").to_string(),
                !prof_hidden,
                true,
                cx,
                move |this, window, cx| {
                    this.apply_row_action(
                        RowAction::ToggleProfileHidden(norm2.clone(), pid2.clone()),
                        window,
                        cx,
                    );
                },
            );
            let radio = if with_radio {
                let n3 = norm_c.to_string();
                let p3 = prof_id.clone();
                this.radio_dot(
                    palette,
                    &format!("profile-radio-{norm_c}-{prof_id}"),
                    is_default,
                    text(lang, "Сделать основным").to_string(),
                    true,
                    cx,
                    move |this, window, cx| {
                        this.apply_row_action(
                            RowAction::SetDefaultProfile(n3.clone(), p3.clone()),
                            window,
                            cx,
                        );
                    },
                )
            } else {
                div()
                    .id(ElementId::from(format!(
                        "profile-radio-empty-{norm_c}-{prof_id}"
                    )))
                    .w(zp(zoom, 28.0))
                    .flex_none()
            };
            let row = div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .gap(zp(zoom, 8.0))
                .pl(zp(zoom, 34.0))
                .child(
                    div()
                        .w(zp(zoom, 24.0))
                        .h(zp(zoom, 24.0))
                        .flex_none()
                        .rounded(zp(zoom, 6.0))
                        .overflow_hidden()
                        .child(match &avatar {
                            Some(icon) => match icon.clone() {
                                RasterIcon::Render(im) => img(im)
                                    .w(zp(zoom, 24.0))
                                    .h(zp(zoom, 24.0))
                                    .object_fit(anvil_gpui::gpui::ObjectFit::Contain)
                                    .into_any_element(),
                                RasterIcon::Encoded(im) => img(im)
                                    .w(zp(zoom, 24.0))
                                    .h(zp(zoom, 24.0))
                                    .object_fit(anvil_gpui::gpui::ObjectFit::Contain)
                                    .into_any_element(),
                            },
                            None => div().w_full().h_full().into_any_element(),
                        }),
                )
                .child(text_c)
                .child(
                    div()
                        .w(zp(zoom, RAIL_PROFILE_W))
                        .flex_none()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_end()
                        .gap(zp(zoom, RAIL_GAP))
                        .child(radio)
                        .child(sw),
                );
            col.child(div().h(zp(zoom, 2.0)).flex_none()).child(row)
        };
        for prof in disc.profiles.clone() {
            let is_default = eff_default.as_deref() == Some(prof.id.as_str());
            col = add_profile_row(
                self,
                cx,
                col,
                prof.id.clone(),
                prof.name.clone(),
                is_default,
                true,
            );
            col = self.container_rows(palette, col, norm, disc, &prof.id, prefs.as_ref(), cx);
        }
        if disc.profiles.len() <= 1
            && let Some(single) = &disc.single_profile.clone()
        {
            let single_name = disc
                .profiles
                .first()
                .map(|p| p.name.clone())
                .unwrap_or_else(|| single.clone());
            col = add_profile_row(self, cx, col, single.clone(), single_name, true, false);
            col = self.container_rows(palette, col, norm, disc, single, prefs.as_ref(), cx);
        }
        // Кнопка менеджера профилей браузера: открывает его страницу
        // управления профилями (Chromium — chrome://settings/manageProfile,
        // Firefox — about:profiles); у неизвестного exe не показывается.
        if crate::profiles::profile_manager_url(&browser.exe).is_some() {
            let demo = self.state.demo;
            let profile_norm = norm.to_string();
            let manager_btn = self.text_btn(
                palette,
                &format!("browser-profiles-manager-{browser_idx}"),
                ElementId::from(format!("browser-profiles-manager-{browser_idx}")),
                text(lang, "Профили в браузере…").to_string(),
                false,
                demo,
                cx,
                move |this, window, cx| {
                    this.apply_row_action(
                        RowAction::OpenBrowserProfiles(profile_norm.clone()),
                        window,
                        cx,
                    );
                },
            );
            col = col.child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .pt(zp(zoom, 4.0))
                    .child(manager_btn),
            );
        }
        col.into_any_element_hint()
    }

    #[allow(clippy::too_many_arguments)]
    fn container_rows(
        &mut self,
        palette: Palette,
        mut col: Div,
        norm: &str,
        disc: &crate::profiles::Discovered,
        profile_id: &str,
        prefs: Option<&crate::config::BrowserProfiles>,
        cx: &mut Context<Self>,
    ) -> Div {
        let zoom = self.zoom;
        let lang = self.state.lang;
        let eff_container = crate::profiles::effective_default_container(disc, prefs, profile_id)
            .map(|c| c.id.clone());
        for cont in disc.containers_of(profile_id).to_vec() {
            let hidden = prefs.is_some_and(|pr| {
                pr.hidden_containers
                    .iter()
                    .any(|(prof, cid)| prof == profile_id && cid == &cont.id)
            });
            let is_default = eff_container.as_deref() == Some(cont.id.as_str());
            let status = if is_default {
                Some((text(lang, "Основной"), Tone::Accent))
            } else if hidden {
                Some((text(lang, "Выключен"), Tone::Neutral))
            } else {
                None
            };
            let dot = cont
                .color
                .as_deref()
                .and_then(crate::profiles::container_color_hex);
            let mut text_c = div().flex_1().min_w(zp(zoom, 0.0)).flex().flex_col();
            text_c = text_c.child(
                self.txt(
                    palette,
                    TextRole::new(14.0),
                    14.0,
                    if hidden { palette.faint } else { palette.text },
                    cont.name.clone(),
                )
                .truncate(),
            );
            let mut line2 = div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .gap(zp(zoom, 6.0));
            if let Some((label, tone)) = status {
                line2 = line2.child(self.status_dot_text(palette, Some((label, tone)), zoom));
            }
            line2 = line2.child(
                self.txt(
                    palette,
                    TextRole::mono(12.5),
                    12.5,
                    if hidden { palette.faint } else { palette.weak },
                    cont.id.clone(),
                )
                .flex_1()
                .min_w(zp(zoom, 0.0))
                .truncate(),
            );
            text_c = text_c.child(line2);
            let n2 = norm.to_string();
            let p2 = profile_id.to_string();
            let c2 = cont.id.clone();
            let sw = self.switch_only(
                palette,
                &format!("container-{norm}-{profile_id}-{}", cont.id),
                text(lang, "Показать в окне выбора").to_string(),
                !hidden,
                true,
                cx,
                move |this, window, cx| {
                    this.apply_row_action(
                        RowAction::ToggleContainerHidden(n2.clone(), p2.clone(), c2.clone()),
                        window,
                        cx,
                    );
                },
            );
            let n3 = norm.to_string();
            let p3 = profile_id.to_string();
            let c3 = cont.id.clone();
            let radio = self.radio_dot(
                palette,
                &format!("container-radio-{norm}-{profile_id}-{}", cont.id),
                is_default,
                text(lang, "Сделать основным").to_string(),
                true,
                cx,
                move |this, window, cx| {
                    this.apply_row_action(
                        RowAction::SetDefaultContainer(n3.clone(), p3.clone(), c3.clone()),
                        window,
                        cx,
                    );
                },
            );
            let dot_el = match dot {
                Some((r, g, b)) => {
                    div()
                        .w(zp(zoom, 11.0))
                        .h(zp(zoom, 11.0))
                        .rounded_full()
                        .bg(color_of(anvil_gpui::gpui::Rgba {
                            r: r as f32 / 255.0,
                            g: g as f32 / 255.0,
                            b: b as f32 / 255.0,
                            a: 1.0,
                        }))
                }
                None => div().w(zp(zoom, 11.0)).h(zp(zoom, 11.0)),
            };
            let row = div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .gap(zp(zoom, 8.0))
                .pl(zp(zoom, 70.0))
                .child(
                    div()
                        .w(zp(zoom, 24.0))
                        .h(zp(zoom, 24.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(dot_el),
                )
                .child(text_c)
                .child(
                    div()
                        .w(zp(zoom, RAIL_PROFILE_W))
                        .flex_none()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_end()
                        .gap(zp(zoom, RAIL_GAP))
                        .child(radio)
                        .child(sw),
                );
            col = col.child(div().h(zp(zoom, 4.0)).flex_none()).child(row);
        }
        col
    }

    /// Тело вкладки «Правила»: только выбранный в левом списке раздел —
    /// «Сайты», «Папки» или «Проверка» (как разделы вкладки «Настройки»).
    pub(crate) fn render_rules_tab(
        &mut self,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> anvil_gpui::gpui::AnyElement {
        let zoom = self.zoom;
        let lang = self.state.lang;
        let mut col = div().w_full().flex().flex_col();
        match self.state.rules_section {
            1 => {
                col = col.child(self.group_label(palette, text(lang, "Правила для папок")));
                col = col.child(div().h(zp(zoom, 6.0)).flex_none());
                let mut fcard = self.card(palette);
                if self.state.config.file_rules.is_empty() {
                    fcard = fcard.child(
                        EmptyState::new(
                            palette,
                            "settings-folder-rules-empty",
                            "settings-folder-rules-empty",
                            Icon::Window,
                            text(lang, "Правил для папок пока нет"),
                        )
                        .text(text(
                            lang,
                            "Правило для папки создаётся из окна выбора: при открытии файла отметьте «Запоминать для этой папки».",
                        )),
                    );
                } else {
                    for idx in 0..self.state.config.file_rules.len() {
                        if idx > 0 {
                            fcard = fcard.child(self.divider(palette));
                        }
                        fcard = fcard.child(div().h(zp(zoom, 9.0)).flex_none());
                        fcard = fcard.child(self.file_rule_row(palette, idx, cx));
                    }
                    fcard = fcard.child(div().h(zp(zoom, 8.0)).flex_none());
                }
                col = col.child(fcard);
            }
            2 => {
                col = col.child(self.group_label(palette, text(lang, "Проверка ссылки")));
                col = col.child(div().h(zp(zoom, 6.0)).flex_none());
                col = col.child(self.test_section(palette, cx));
            }
            _ => {
                col = col.child(self.group_label(palette, text(lang, "Правила для сайтов")));
                col = col.child(div().h(zp(zoom, 6.0)).flex_none());
                let mut card = self.card(palette);
                if self.state.config.rules.is_empty() {
                    card = card.child(
                        EmptyState::new(
                            palette,
                            "settings-rules-empty",
                            "settings-rules-empty",
                            Icon::Window,
                            text(lang, "Правил пока нет"),
                        )
                        .text(text(
                            lang,
                            "Добавьте правило, чтобы сайт открывался сразу в нужном браузере.",
                        )),
                    );
                } else {
                    for idx in 0..self.state.config.rules.len() {
                        if idx > 0 {
                            card = card.child(self.divider(palette));
                        }
                        card = card.child(div().h(zp(zoom, 9.0)).flex_none());
                        card = card.child(self.rule_row(palette, idx, cx));
                    }
                    card = card.child(div().h(zp(zoom, 8.0)).flex_none());
                }
                col = col.child(card);
                col = col.child(div().h(zp(zoom, 10.0)).flex_none());
                let add = self.text_btn(
                    palette,
                    "add-rule",
                    ElementId::from("settings-add-rule"),
                    text(lang, "Добавить правило…").to_string(),
                    false,
                    false,
                    cx,
                    |this, window, cx| this.apply_row_action(RowAction::AddRule, window, cx),
                );
                col = col.child(div().w_full().flex().child(add));
            }
        }
        col.into_any_element()
    }

    fn rule_row(&mut self, palette: Palette, idx: usize, cx: &mut Context<Self>) -> Div {
        let zoom = self.zoom;
        let lang = self.state.lang;
        let rule = self.state.config.rules[idx].clone();
        let target_row = self.state.find_row(&rule.target).cloned();
        let (badge_label, badge_tone): (&'static str, Tone) = match &target_row {
            Some(browser) => SettingsState::status(browser, lang),
            None => (text(lang, "Путь не найден"), Tone::Warning),
        };
        let browser_name = self.state.rule_target_label(&rule);
        let browser_plain = browser_name.clone();
        let (hover, shown_full) = match crate::rules::rule_source(&rule) {
            Some(source) => {
                let file = source.rsplit('\\').next().unwrap_or(source.as_str());
                (
                    format!("{browser_name}\n{source}"),
                    format!(
                        "{} · {}",
                        browser_name,
                        fill1(text(lang, "из приложения {}"), file)
                    ),
                )
            }
            None => (browser_name.clone(), browser_name.clone()),
        };
        let mut hover = hover;
        let mut shown_full = shown_full;
        if rule.app_window {
            let suffix = format!(" · {}", text(lang, "окно приложения"));
            hover.push_str(&suffix);
            shown_full.push_str(&suffix);
        }
        let shown = shown_target_text(
            &shown_full,
            &browser_plain,
            shown_full.chars().count() as f32 * 7.0,
            170.0,
        );
        let dim = !rule.enabled;
        // Узкая правая колонка (как у разделов «Настроек»): шаблон и кнопки
        // порядка/меню в первой строке, статус с целью и переключатель — во
        // второй, чтобы текст не сжимался рельсом из четырёх кнопок.
        let pattern_text = self
            .txt(
                palette,
                TextRole::semibold(14.0),
                14.0,
                if dim { palette.faint } else { palette.text },
                rule.pattern.clone(),
            )
            .flex_1()
            .min_w(zp(zoom, 0.0))
            .truncate();
        let mut line2 = div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(zp(zoom, RAIL_GAP));
        if badge_label != text(lang, "Доступен") {
            line2 =
                line2.child(self.status_dot_text(palette, Some((badge_label, badge_tone)), zoom));
        }
        line2 = line2.child(
            self.txt(
                palette,
                TextRole::new(13.0),
                13.0,
                if dim { palette.faint } else { palette.weak },
                shown,
            )
            .flex_1()
            .min_w(zp(zoom, 0.0))
            .truncate(),
        );
        let up_btn = self.icon_btn(
            palette,
            &format!("rule-{idx}-up"),
            "rule-up",
            Icon::ChevronUp,
            text(lang, "Выше").to_string(),
            idx == 0,
            cx,
            move |this, window, cx| {
                this.apply_row_action(RowAction::MoveRuleUp(idx), window, cx);
            },
        );
        let down_btn = self.icon_btn(
            palette,
            &format!("rule-{idx}-down"),
            "rule-down",
            Icon::ArrowDown,
            text(lang, "Ниже").to_string(),
            idx + 1 >= self.state.config.rules.len(),
            cx,
            move |this, window, cx| {
                this.apply_row_action(RowAction::MoveRuleDown(idx), window, cx);
            },
        );
        let sw = self.switch_only(
            palette,
            &format!("rule-{idx}-toggle"),
            text(lang, "Включено").to_string(),
            rule.enabled,
            true,
            cx,
            move |this, window, cx| {
                this.apply_row_action(RowAction::ToggleRule(idx), window, cx);
            },
        );
        // Дорожка кита занимает слот 46 px (см. `help_switch_row`): без слота
        // `Switch` с `w_full` съедает всю строку и текст цели пропадает.
        let line2 = line2.child(div().w(zp(zoom, 46.0)).flex_none().child(sw));
        let more_focus = self.focus_for(&format!("rule-{idx}-more"), cx);
        let more = anvil_gpui::IconButton::at(
            palette,
            ElementId::from(format!("rule-{idx}-more")),
            Icon::More,
            text(lang, "Ещё").to_string(),
        )
        .focus(more_focus.clone())
        .on_click(cx, move |this, window, cx| {
            this.toggle_row_menu(MenuTarget::Rule(idx), more_focus.clone(), window, cx);
        });
        // Та же привязка меню, что у строки браузера (см. выше).
        let more = if matches!(self.row_menu_target, Some(MenuTarget::Rule(i)) if i == idx) {
            div()
                .relative()
                .on_children_prepainted(self.row_menu_state.capture())
                .child(more)
        } else {
            div().relative().child(more)
        };
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(zp(zoom, 4.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(zp(zoom, RAIL_GAP))
                    .child(pattern_text)
                    .child(up_btn)
                    .child(down_btn)
                    .child(more),
            )
            .child(line2)
    }

    fn file_rule_row(&mut self, palette: Palette, idx: usize, cx: &mut Context<Self>) -> Div {
        let zoom = self.zoom;
        let lang = self.state.lang;
        let rule = self.state.config.file_rules[idx].clone();
        let target_name = self
            .state
            .find_row(&rule.target)
            .map(|b| b.name.clone())
            .unwrap_or_else(|| crate::browsers::exe_stem(&rule.target));
        let mut second = format!("{} · {}", text(lang, "и подпапки"), target_name);
        if let Some(pr) = &rule.profile {
            second.push_str(&format!(" · {}", pr.profile));
            if let Some(container) = &pr.container {
                second.push_str(&format!(" / {container}"));
            }
        }
        let dim = !rule.enabled;
        let mut text_c = div().flex_1().min_w(zp(zoom, 0.0)).flex().flex_col();
        text_c = text_c.child(
            self.txt(
                palette,
                TextRole::semibold(14.0),
                14.0,
                if dim { palette.faint } else { palette.text },
                rule.folder.clone(),
            )
            .truncate(),
        );
        text_c = text_c.child(
            self.txt(
                palette,
                TextRole::new(13.0),
                13.0,
                if dim { palette.faint } else { palette.weak },
                second,
            )
            .truncate(),
        );
        let sw = self.switch_only(
            palette,
            &format!("file-rule-{idx}-toggle"),
            text(lang, "Включено").to_string(),
            rule.enabled,
            true,
            cx,
            move |this, window, cx| {
                this.apply_row_action(RowAction::ToggleFileRule(idx), window, cx);
            },
        );
        let trash = self.icon_btn(
            palette,
            &format!("file-rule-{idx}-delete"),
            "file-rule-delete",
            Icon::Trash,
            text(lang, "Удалить").to_string(),
            false,
            cx,
            move |this, window, cx| {
                this.apply_row_action(RowAction::DeleteFileRule(idx), window, cx);
            },
        );
        div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(zp(zoom, 8.0))
            .child(text_c)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(zp(zoom, RAIL_GAP))
                    .child(sw)
                    .child(trash),
            )
    }

    fn test_section(&mut self, palette: Palette, cx: &mut Context<Self>) -> Div {
        let zoom = self.zoom;
        let lang = self.state.lang;
        let expl = self.state.test_explanation();
        let open_ok = normalize_test_url(&self.state.test_url).is_ok();
        let open_btn = self.text_btn(
            palette,
            "test-open",
            ElementId::from("settings-test-open"),
            text(lang, "Открыть").to_string(),
            false,
            !open_ok || self.state.demo,
            cx,
            |this, _window, cx| {
                if this.state.demo {
                    cx.notify();
                    return;
                }
                if let Ok(url) = normalize_test_url(&this.state.test_url.clone()) {
                    this.state.test_open = Some((
                        url,
                        crate::source_app::clean_source_exe(&this.state.test_source_exe.clone()),
                        crate::shift_key::shift_held(),
                    ));
                    if let Some(slot) = this.root_slot.borrow().clone() {
                        let _ =
                            slot.update(cx, |root, cx| root.handle_settings_outcome(_window, cx));
                    }
                }
            },
        );
        // Узкая правая колонка (как у разделов «Настроек»): поле адреса во
        // всю ширину, кнопка «Открыть» отдельной строкой под ним — иначе
        // длинный адрес в моно-поле обрезался бы началом.
        let mut col = div().w_full().flex().flex_col();
        col = col.child(
            div()
                .w_full()
                .h(zp(zoom, 42.0))
                .rounded(zp(zoom, 6.0))
                .border_1()
                .border_color(color_of(palette.border))
                .bg(color_of(palette.field))
                .px(zp(zoom, 14.0))
                .flex()
                .flex_row()
                .items_center()
                .child(
                    div()
                        .w_full()
                        .min_w(zp(zoom, 0.0))
                        .h(zp(zoom, 30.0))
                        .child(self.test_url_input.clone()),
                ),
        );
        col = col.child(div().h(zp(zoom, 8.0)).flex_none());
        col = col.child(
            div()
                .w_full()
                .flex()
                .flex_row()
                .justify_end()
                .child(open_btn),
        );
        col = col.child(div().h(zp(zoom, 10.0)).flex_none());
        let browse_btn = self.text_btn(
            palette,
            "test-source-browse",
            ElementId::from("settings-test-source-browse"),
            text(lang, "Обзор…").to_string(),
            false,
            self.state.demo,
            cx,
            |this, _window, cx| {
                let cur = this.state.test_source_exe.clone();
                if let Some(picked) =
                    crate::browsers::pick_executable(text(this.state.lang, "Обзор…"), &cur)
                {
                    this.state.test_source_exe = picked;
                    cx.notify();
                }
            },
        );
        col = col.child(
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(self.txt(
                    palette,
                    TextRole::new(14.0),
                    14.0,
                    palette.text,
                    text(lang, "Приложение-источник"),
                ))
                .child(browse_btn),
        );
        col = col.child(div().h(zp(zoom, 4.0)).flex_none());
        col = col.child(
            div()
                .w_full()
                .h(zp(zoom, 30.0))
                .child(self.test_source_input.clone()),
        );
        let source_note = match crate::source_app::clean_source_exe(&self.state.test_source_exe) {
            None => text(lang, "Источник: любой (неизвестный)").to_string(),
            Some(source) => {
                let file = source.rsplit('\\').next().unwrap_or(source.as_str());
                fill1(text(lang, "Источник: {}"), file)
            }
        };
        col = col.child(
            div()
                .mt(zp(zoom, 4.0))
                .child(Note::decorative(palette, source_note)),
        );
        col = col.child(div().h(zp(zoom, 6.0)).flex_none());
        col = col.child(self.txt(
            palette,
            TextRole::new(13.0),
            13.0,
            palette.weak,
            expl.summary.clone(),
        ));
        if !expl.details.is_empty() {
            let toggle_label = if self.state.test_details_open {
                "Скрыть подробности"
            } else {
                "Подробнее"
            };
            let tbtn = self.text_btn(
                palette,
                "test-details-toggle",
                ElementId::from("settings-test-details"),
                text(lang, toggle_label).to_string(),
                false,
                false,
                cx,
                |this, _w, cx| {
                    this.state.test_details_open = !this.state.test_details_open;
                    cx.notify();
                },
            );
            col = col.child(div().mt(zp(zoom, 4.0)).child(tbtn));
            if self.state.test_details_open {
                for line in &expl.details {
                    match line {
                        TestDetailLine::Header(h) => {
                            col = col.child(
                                div()
                                    .mt(zp(zoom, 6.0))
                                    .child(self.group_label(palette, h.as_str())),
                            );
                        }
                        TestDetailLine::Line(_) => {
                            col = col.child(div().mt(zp(zoom, 2.0)).child(self.txt(
                                palette,
                                TextRole::new(12.5),
                                12.5,
                                palette.weak,
                                line.as_str().to_string(),
                            )));
                        }
                    }
                }
            }
        }
        col
    }

    /// Выбор раздела из левого списка: меняет только поле выбора своей
    /// вкладки и сбрасывает прокрутку правой панели к началу. Действие
    /// идемпотентно (установка того же раздела), поэтому клик, Enter/Space
    /// и a11y-Click могут идти разными каналами без двойного эффекта.
    fn select_section(&mut self, list: SectionList, idx: usize, cx: &mut Context<Self>) {
        match list {
            SectionList::Program => self.state.program_section = idx,
            SectionList::Rules => self.state.rules_section = idx,
        }
        self.scroll.scroll_to_top_of_item(0);
        cx.notify();
    }

    /// Левый короткий вертикальный список разделов (общий вид для вкладок
    /// «Настройки» и «Правила»): не прокручивается — прокрутка только у
    /// правой панели контента.
    fn render_section_list(
        &mut self,
        palette: Palette,
        list: SectionList,
        labels: &[&'static str],
        id_prefix: &'static str,
        cx: &mut Context<Self>,
    ) -> Div {
        let zoom = self.zoom;
        let mut col = div()
            .w(zp(zoom, 112.0))
            .flex_none()
            .flex()
            .flex_col()
            .gap(zp(zoom, 2.0));
        for (idx, label_key) in labels.iter().enumerate() {
            col = col.child(self.section_item(palette, list, idx, label_key, id_prefix, cx));
        }
        col
    }

    /// Список разделов третьей вкладки («Настройки»): «Оформление»,
    /// «Поведение», «Данные», «Обновления».
    pub(crate) fn render_program_sections(
        &mut self,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        self.render_section_list(
            palette,
            SectionList::Program,
            &["Оформление", "Поведение", "Данные", "Обновления"],
            "settings",
            cx,
        )
    }

    /// Список разделов вкладки «Правила»: «Сайты», «Папки», «Проверка».
    pub(crate) fn render_rules_sections(
        &mut self,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        self.render_section_list(
            palette,
            SectionList::Rules,
            &["Сайты", "Папки", "Проверка"],
            "settings-rules",
            cx,
        )
    }

    fn section_item(
        &mut self,
        palette: Palette,
        list: SectionList,
        idx: usize,
        label_key: &'static str,
        id_prefix: &'static str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let zoom = self.zoom;
        let lang = self.state.lang;
        let label = text(lang, label_key);
        let selected = match list {
            SectionList::Program => self.state.program_section == idx,
            SectionList::Rules => self.state.rules_section == idx,
        };
        let focus = match list {
            SectionList::Program => self.section_handles[idx].clone(),
            SectionList::Rules => self.rules_section_handles[idx].clone(),
        };
        let (text_color, dot_color, role) = if selected {
            (palette.text, palette.accent, TextRole::semibold(12.5))
        } else {
            (palette.weak, palette.faint, TextRole::new(12.5))
        };
        let hover_bg = if selected {
            palette.raised
        } else {
            palette.hover
        };
        let mut el = div()
            .id(ElementId::from(format!("{id_prefix}-section-{idx}")))
            .role(Role::Button)
            .aria_label(label.to_string())
            .aria_selected(selected)
            .w_full()
            .h(zp(zoom, 32.0))
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(zp(zoom, 5.0))
            .px(zp(zoom, 6.0))
            .rounded(zp(zoom, 7.0))
            .cursor_pointer()
            .focusable()
            .track_focus(&focus)
            .child(
                div()
                    .w(zp(zoom, 3.0))
                    .h(zp(zoom, 16.0))
                    .flex_none()
                    .rounded(zp(zoom, 1.0))
                    .bg(color_of(if selected {
                        palette.accent
                    } else {
                        anvil_gpui::gpui::Rgba {
                            r: 0.0,
                            g: 0.0,
                            b: 0.0,
                            a: 0.0,
                        }
                    })),
            )
            .child(
                div()
                    .w(zp(zoom, 6.0))
                    .h(zp(zoom, 6.0))
                    .flex_none()
                    .rounded_full()
                    .bg(color_of(dot_color)),
            )
            .child(
                self.txt(palette, role, 12.5, text_color, label.to_string())
                    .flex_1()
                    .min_w(zp(zoom, 0.0))
                    .truncate(),
            );
        if selected {
            el = el.bg(color_of(palette.raised));
        }
        el = el.hover(move |s| s.bg(color_of(hover_bg)));
        let el = anvil_gpui::focus_ring(el, &palette);
        let el = el.on_click(cx.listener(move |this, _e: &ClickEvent, _w, cx| {
            this.select_section(list, idx, cx);
        }));
        let el = el.on_key_down(cx.listener(move |this, event: &KeyDownEvent, _w, cx| {
            if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                this.select_section(list, idx, cx);
                cx.stop_propagation();
            }
        }));
        let weak = cx.entity().downgrade();
        el.on_a11y_action(AccessibleAction::Click, move |_data, window, cx| {
            let _ = weak.update(cx, |this, cx| {
                this.select_section(list, idx, cx);
                let _ = window;
            });
        })
    }

    /// Тело третьей вкладки: только выбранная под-вкладкой секция; группы
    /// внутри секций — прежние карточки без изменений содержимого.
    pub(crate) fn render_program_tab(
        &mut self,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anvil_gpui::gpui::AnyElement {
        let zoom = self.zoom;
        let mut col = div().w_full().flex().flex_col();
        match self.state.program_section {
            1 => {
                col = col.child(self.links_group(palette, cx));
                col = col.child(div().h(zp(zoom, 14.0)).flex_none());
                col = col.child(self.group_label(palette, text(self.state.lang, "Поведение")));
                col = col.child(div().h(zp(zoom, 6.0)).flex_none());
                col = col.child(self.behavior_group(palette, cx));
                col = col.child(div().h(zp(zoom, 14.0)).flex_none());
                col =
                    col.child(self.group_label(palette, text(self.state.lang, "Горячая клавиша")));
                col = col.child(div().h(zp(zoom, 6.0)).flex_none());
                col = col.child(self.hotkey_group(palette, cx));
            }
            2 => {
                col = col.child(self.group_label(palette, text(self.state.lang, "Данные")));
                col = col.child(div().h(zp(zoom, 6.0)).flex_none());
                col = col.child(self.data_group(palette, window, cx));
                col = col.child(div().h(zp(zoom, 14.0)).flex_none());
                col = col.child(self.journal_group(palette, cx));
            }
            3 => {
                col = col.child(self.updates_group(palette, cx));
                col = col.child(div().h(zp(zoom, 14.0)).flex_none());
                col = col.child(self.about_row(palette, cx));
            }
            _ => {
                col = col.child(self.appearance_group(palette, window, cx));
            }
        }
        col.into_any_element()
    }

    fn appearance_group(
        &mut self,
        palette: Palette,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let zoom = self.zoom;
        let lang = self.state.lang;
        let mut col = div().w_full().flex().flex_col();
        // Оформление.
        col = col.child(self.group_label(palette, text(lang, "Оформление")));
        col = col.child(div().h(zp(zoom, 6.0)).flex_none());
        let mut card = self.card(palette);
        let theme_sel = self.render_select(
            "theme",
            palette,
            tr_local(self.state.lang, "Тема", "Theme").to_string(),
            vec![
                SelectOption::new(ThemeCfg::System, tr_local(lang, "Система", "System")),
                SelectOption::new(ThemeCfg::Light, tr_local(lang, "Светлая", "Light")),
                SelectOption::new(ThemeCfg::Dark, tr_local(lang, "Тёмная", "Dark")),
                SelectOption::new(ThemeCfg::HighContrastSystem, text(lang, "Высокий контраст")),
            ],
            self.state.config.theme,
            258.0,
            cx,
            |this, v, window, cx| {
                this.state.config.theme = v;
                this.state.save();
                this.apply_appearance(window, cx);
            },
        );
        card = card.child(self.setting_row_vertical(
            palette,
            tr_local(lang, "Тема", "Theme").to_string(),
            theme_sel,
        ));
        card = card.child(self.divider(palette));
        let lang_sel = self.render_select(
            "language",
            palette,
            tr_local(lang, "Язык", "Language").to_string(),
            vec![
                SelectOption::new(LangCfg::Ru, "Русский"),
                SelectOption::new(LangCfg::En, "English"),
            ],
            self.state.lang,
            258.0,
            cx,
            |this, v, window, cx| {
                this.state.config.language = v;
                this.state.lang = v;
                this.state.save();
                this.apply_appearance(window, cx);
            },
        );
        card = card.child(self.setting_row_vertical(
            palette,
            tr_local(lang, "Язык", "Language").to_string(),
            lang_sel,
        ));
        card = card.child(self.divider(palette));
        let scale_sel = self.render_select(
            "scale",
            palette,
            text(lang, "Размер текста").to_string(),
            vec![
                SelectOption::new(100u8, "100%"),
                SelectOption::new(125u8, "125%"),
                SelectOption::new(150u8, "150%"),
            ],
            self.state.config.font_scale_pct(),
            258.0,
            cx,
            |this, v, window, cx| {
                this.state.config.font_scale = v;
                this.state.save();
                this.apply_appearance(window, cx);
            },
        );
        card = card.child(self.setting_row_vertical(
            palette,
            text(lang, "Размер текста").to_string(),
            scale_sel,
        ));
        card = card.child(self.divider(palette));
        let density_sel = self.render_select(
            "density",
            palette,
            text(lang, "Плотность строк").to_string(),
            vec![
                SelectOption::new(PickerDensity::Compact, text(lang, "Компактно")),
                SelectOption::new(PickerDensity::Large, text(lang, "Крупно")),
            ],
            self.state.config.picker_density,
            258.0,
            cx,
            |this, v, _w, cx| {
                this.state.config.picker_density = v;
                this.state.save();
                cx.notify();
            },
        );
        card = card.child(self.setting_row_vertical(
            palette,
            text(lang, "Плотность строк").to_string(),
            density_sel,
        ));
        card = card.child(self.divider(palette));
        let pos_sel = self.render_select(
            "position",
            palette,
            text(lang, "Положение окна").to_string(),
            vec![
                SelectOption::new(PickerPosition::AtCursor, text(lang, "У курсора")),
                SelectOption::new(PickerPosition::Centered, text(lang, "По центру экрана")),
                SelectOption::new(PickerPosition::Last, text(lang, "Последнее положение")),
            ],
            self.state.config.picker_position,
            258.0,
            cx,
            |this, v, _w, cx| {
                this.state.config.picker_position = v;
                this.state.save();
                cx.notify();
            },
        );
        card = card.child(self.setting_row_vertical(
            palette,
            text(lang, "Положение окна").to_string(),
            pos_sel,
        ));
        col = col.child(card);
        col
    }

    fn links_group(&mut self, palette: Palette, cx: &mut Context<Self>) -> Div {
        let zoom = self.zoom;
        let lang = self.state.lang;
        let mut col = div().w_full().flex().flex_col();
        // Ссылки.
        col = col.child(self.group_label(palette, text(lang, "Ссылки")));
        col = col.child(div().h(zp(zoom, 6.0)).flex_none());
        let mut card = self.card(palette);
        card = card.child(self.help_switch_row(
            palette,
            "Удалять рекламные метки",
            &[HELP_TRACKING, HELP_WRAPPER],
            self.state.config.clean_tracking,
            true,
            cx,
            |this, _w, cx| {
                this.state.config.clean_tracking = !this.state.config.clean_tracking;
                this.state.save();
                cx.notify();
            },
        ));
        card = card.child(self.divider(palette));
        card = card.child(self.help_switch_row(
            palette,
            "Раскрывать перенаправления",
            &[HELP_REDIRECT],
            self.state.config.unwrap_known_links,
            true,
            cx,
            |this, _w, cx| {
                this.state.config.unwrap_known_links = !this.state.config.unwrap_known_links;
                this.state.save();
                cx.notify();
            },
        ));
        card = card.child(self.divider(palette));
        let unwrap_on = self.state.config.unwrap_known_links;
        card = card.child(self.help_switch_row(
            palette,
            "Safe Links напрямую",
            &[HELP_DIRECT],
            self.state.config.open_safelinks_directly,
            unwrap_on,
            cx,
            |this, _w, cx| {
                this.state.config.open_safelinks_directly =
                    !this.state.config.open_safelinks_directly;
                this.state.save();
                cx.notify();
            },
        ));
        card = card.child(self.divider(palette));
        card = card.child(self.help_switch_row(
            palette,
            "Спрашивать при ничьей правил",
            &[HELP_TIE],
            self.state.config.ask_on_rule_tie,
            true,
            cx,
            |this, _w, cx| {
                this.state.config.ask_on_rule_tie = !this.state.config.ask_on_rule_tie;
                this.state.save();
                cx.notify();
            },
        ));
        card = card.child(self.divider(palette));
        card = card.child(self.help_switch_row(
            palette,
            "Открывать HTML-файлы",
            &[HELP_FILES],
            self.state.config.local_files,
            true,
            cx,
            |this, _w, cx| {
                this.state.config.local_files = !this.state.config.local_files;
                this.state.save();
                cx.notify();
            },
        ));
        col = col.child(card);
        col
    }

    fn updates_group(&mut self, palette: Palette, cx: &mut Context<Self>) -> Div {
        let zoom = self.zoom;
        let lang = self.state.lang;
        let mut col = div().w_full().flex().flex_col();
        // Обновления.
        col = col.child(self.group_label(palette, text(lang, "Обновления")));
        col = col.child(div().h(zp(zoom, 6.0)).flex_none());
        let mut card = self.card(palette);
        card = card.child(self.help_switch_row(
            palette,
            "Проверять при запуске",
            &[HELP_UPDATES],
            self.state.config.check_updates,
            true,
            cx,
            |this, _w, cx| {
                this.state.config.check_updates = !this.state.config.check_updates;
                this.state.save();
                if this.state.config.check_updates
                    && let Some(updater) = &this.updater
                {
                    updater.check(
                        this.state.config.prerelease,
                        this.state.config.skip_version.as_deref(),
                        false,
                    );
                }
                cx.notify();
            },
        ));
        card = card.child(self.divider(palette));
        let check_on = self.state.config.check_updates;
        card = card.child(self.help_switch_row(
            palette,
            "Предлагать пред-выпуски",
            &[HELP_PRERELEASE],
            self.state.config.prerelease,
            check_on,
            cx,
            |this, _w, cx| {
                this.state.config.prerelease = !this.state.config.prerelease;
                this.state.save();
                cx.notify();
            },
        ));
        col = col.child(card);
        col
    }

    fn about_row(&mut self, palette: Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let zoom = self.zoom;
        let lang = self.state.lang;
        div()
            .id(ElementId::from("settings-about-row"))
            .w_full()
            .h(zp(zoom, 44.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(zp(zoom, 10.0))
            .px(zp(zoom, 14.0))
            .rounded(zp(zoom, 10.0))
            .border_1()
            .border_color(color_of(surface_border(&palette)))
            .bg(color_of(palette.card))
            .cursor_pointer()
            .hover(move |s| s.bg(color_of(palette.hover)))
            .child(Icon::Info.element(zp(zoom, 16.0), color_of(palette.weak)))
            .child(
                self.txt(
                    palette,
                    TextRole::new(14.0),
                    14.0,
                    palette.text,
                    text(lang, "О программе"),
                )
                .flex_1(),
            )
            .child(self.txt(
                palette,
                TextRole::mono(12.5),
                12.5,
                palette.weak,
                env!("CARGO_PKG_VERSION"),
            ))
            .child(self.txt(palette, TextRole::new(14.0), 14.0, palette.weak, "›"))
            .on_click(cx.listener(|this, _e: &ClickEvent, window, cx| {
                this.state.about_open = true;
                this.about_dialog_state.open(window, cx);
                cx.notify();
            }))
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update_banner(
        &mut self,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let zoom = self.zoom;
        let lang = self.state.lang;
        let updater = self.updater.as_ref()?;
        let ru = lang == LangCfg::Ru;
        enum BannerKind {
            Available(String),
            Downloading,
            Ready,
            FailedRetry,
            Plain,
        }
        let (line, kind) = match updater.state() {
            crate::updater::State::Available(update) if !updater.dismissed() => {
                let version = update.version.to_string();
                (
                    format!(
                        "{} v{} ({})",
                        text(lang, "Доступно обновление"),
                        version,
                        env!("CARGO_PKG_VERSION")
                    ),
                    BannerKind::Available(version),
                )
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
                (
                    format!(
                        "{} {pct:.0}%",
                        fill1(
                            text(lang, "Загрузка обновления v{}…"),
                            &update.version.to_string()
                        )
                    ),
                    BannerKind::Downloading,
                )
            }
            crate::updater::State::Ready { update, .. } if !updater.dismissed() => (
                format!(
                    "{} — {}",
                    text(lang, "Обновление установлено"),
                    fill1(
                        text(lang, "Перезапустите программу, чтобы перейти на v{}"),
                        &update.version.to_string()
                    )
                ),
                BannerKind::Ready,
            ),
            crate::updater::State::Failed {
                update: Some(update),
                error,
            } if !updater.dismissed() => (
                format!(
                    "{} v{}: {}",
                    text(lang, "Обновление не удалось"),
                    update.version,
                    crate::updater::errors::describe(&error, ru)
                ),
                BannerKind::FailedRetry,
            ),
            state => (
                crate::updates_gpui::check_status_line(&state, ru)?,
                BannerKind::Plain,
            ),
        };
        let text_color = match kind {
            BannerKind::Ready => palette.success,
            BannerKind::FailedRetry => palette.danger,
            _ => palette.text,
        };
        let mut row = div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(zp(zoom, 8.0))
            .px(zp(zoom, 12.0))
            .py(zp(zoom, 8.0))
            .rounded(zp(zoom, 10.0))
            .border_1()
            .border_color(color_of(surface_border(&palette)))
            .bg(color_of(palette.card))
            .child(
                self.txt(palette, TextRole::new(13.5), 13.5, text_color, line)
                    .flex_1()
                    .min_w(zp(zoom, 0.0)),
            );
        match kind {
            BannerKind::Available(version) => {
                row = row.child(self.text_btn(
                    palette,
                    "update-install",
                    ElementId::from("settings-update-install"),
                    text(lang, "Установить").to_string(),
                    true,
                    false,
                    cx,
                    |this, _w, cx| {
                        if let Some(u) = &this.updater {
                            u.install();
                        }
                        cx.notify();
                    },
                ));
                row = row.child(self.text_btn(
                    palette,
                    "update-skip",
                    ElementId::from("settings-update-skip"),
                    text(lang, "Пропустить эту версию").to_string(),
                    false,
                    false,
                    cx,
                    move |this, _w, cx| {
                        this.state.config.skip_version = Some(version.clone());
                        this.state.save();
                        if let Some(u) = &this.updater {
                            u.dismiss();
                        }
                        cx.notify();
                    },
                ));
                row = row.child(self.text_btn(
                    palette,
                    "update-later",
                    ElementId::from("settings-update-later"),
                    text(lang, "Позже").to_string(),
                    false,
                    false,
                    cx,
                    |this, _w, cx| {
                        if let Some(u) = &this.updater {
                            u.dismiss();
                        }
                        cx.notify();
                    },
                ));
            }
            BannerKind::Ready => {
                row = row.child(self.text_btn(
                    palette,
                    "update-later",
                    ElementId::from("settings-update-later"),
                    text(lang, "Позже").to_string(),
                    false,
                    false,
                    cx,
                    |this, _w, cx| {
                        if let Some(u) = &this.updater {
                            u.dismiss();
                        }
                        cx.notify();
                    },
                ));
                row = row.child(self.text_btn(
                    palette,
                    "update-restart",
                    ElementId::from("settings-update-restart"),
                    text(lang, "Перезапустить").to_string(),
                    true,
                    false,
                    cx,
                    move |this, window, cx| {
                        let result = match this.updater.as_ref().map(|u| u.state()) {
                            Some(crate::updater::State::Ready { exe, .. }) => {
                                Some(crate::updates_gpui::restart_into(&exe))
                            }
                            _ => None,
                        };
                        match result {
                            Some(Ok(())) => {
                                // Новая версия запущена; окно закрываем, приложение
                                // выходит по on_window_closed (последнее окно).
                                window.remove_window();
                            }
                            Some(Err(err)) => {
                                this.toast(
                                    format!("{}: {err}", text(lang, "Не удалось перезапуститься")),
                                    Tone::Danger,
                                    cx,
                                );
                            }
                            None => {}
                        }
                        cx.notify();
                    },
                ));
            }
            BannerKind::FailedRetry => {
                row = row.child(self.text_btn(
                    palette,
                    "update-hide",
                    ElementId::from("settings-update-hide"),
                    text(lang, "Скрыть").to_string(),
                    false,
                    false,
                    cx,
                    |this, _w, cx| {
                        if let Some(u) = &this.updater {
                            u.dismiss();
                        }
                        cx.notify();
                    },
                ));
                row = row.child(self.text_btn(
                    palette,
                    "update-retry",
                    ElementId::from("settings-update-retry"),
                    text(lang, "Повторить").to_string(),
                    true,
                    false,
                    cx,
                    |this, _w, cx| {
                        if let Some(u) = &this.updater {
                            u.install();
                        }
                        cx.notify();
                    },
                ));
            }
            BannerKind::Downloading | BannerKind::Plain => {}
        }
        Some(row)
    }

    #[allow(clippy::too_many_arguments)]
    fn help_switch_row(
        &mut self,
        palette: Palette,
        label_key: &'static str,
        notes: &[&'static str],
        value: bool,
        enabled: bool,
        cx: &mut Context<Self>,
        on_click: impl FnMut(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Div {
        let zoom = self.zoom;
        let lang = self.state.lang;
        let focus = self.focus_for(&format!("switch-{label_key}"), cx);
        // В узкой колонке подпись переключателя рисуем своей: подпись кита
        // длинную подпись режет многоточием, а здесь она обязана влезать
        // целиком (перенос на две строки). Видимая подпись у `Switch` пуста,
        // доступное имя — та же подпись из конструктора; дорожка кита
        // (34×20 + рамка фокуса 2×2 и внутренний зазор 8 = 46) — в слоте
        // ровно её ширины справа.
        let sw = Switch::at(
            palette,
            ElementId::from(format!("switch-{label_key}")),
            text(lang, label_key).to_string(),
            value,
        )
        .label("")
        .focus(focus)
        .disabled(!enabled)
        .on_click(cx, on_click);
        let help = self.help_toggle(palette, label_key, notes, cx);
        let label_color = if enabled { palette.text } else { palette.weak };
        div().w_full().flex().flex_col().child(
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .gap(zp(zoom, 8.0))
                .child(
                    self.txt(
                        palette,
                        TextRole::new(14.0),
                        14.0,
                        label_color,
                        text(lang, label_key).to_string(),
                    )
                    .flex_1()
                    .min_w(zp(zoom, 0.0)),
                )
                .child(help)
                .child(div().w(zp(zoom, 46.0)).flex_none().child(sw)),
        )
    }

    fn behavior_group(&mut self, palette: Palette, cx: &mut Context<Self>) -> Div {
        let zoom = self.zoom;
        let lang = self.state.lang;
        let mut card = self.card(palette);
        let sel = self.render_select(
            "no-match",
            palette,
            text(lang, "Если нет правила").to_string(),
            vec![
                SelectOption::new(NoMatchAction::Picker, text(lang, "Окно выбора")),
                SelectOption::new(
                    NoMatchAction::OnlyRunningBrowser,
                    text(lang, "Единственный запущенный"),
                ),
                SelectOption::new(
                    NoMatchAction::FallbackBrowser,
                    text(lang, "Выбранный браузер"),
                ),
            ],
            self.state.config.no_match,
            258.0,
            cx,
            |this, v, _w, cx| {
                this.state.config.no_match = v;
                this.state.save();
                cx.notify();
            },
        );
        let help = self.help_toggle(palette, "Если нет правила", &[HELP_FALLBACK], cx);
        card = card.child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(zp(zoom, 8.0))
                        .child(
                            self.txt(
                                palette,
                                TextRole::semibold(14.0),
                                14.0,
                                palette.text,
                                text(lang, "Если нет правила"),
                            )
                            .flex_1()
                            .min_w(zp(zoom, 0.0)),
                        )
                        .child(help),
                )
                .child(div().h(zp(zoom, 6.0)).flex_none())
                .child(sel),
        );
        if self.state.config.no_match == NoMatchAction::FallbackBrowser {
            card = card.child(self.divider(palette));
            card = card.child(self.fallback_selects(palette, cx));
        }
        card
    }

    fn fallback_selects(&mut self, palette: Palette, cx: &mut Context<Self>) -> Div {
        let zoom = self.zoom;
        let lang = self.state.lang;
        let mut col = div().w_full().flex().flex_col();
        let fb_choice: usize = self
            .state
            .config
            .no_match_fallback
            .as_ref()
            .and_then(|fb| {
                self.state
                    .rows
                    .iter()
                    .position(|r| normalize_exe(&r.browser.exe) == fb.browser)
            })
            .map_or(0, |i| i + 1);
        let mut opts = vec![SelectOption::new(
            0usize,
            text(lang, "Не выбран").to_string(),
        )];
        for (i, row) in self.state.rows.iter().enumerate() {
            opts.push(SelectOption::new(i + 1, row.browser.name.clone()));
        }
        let sel = self.render_select(
            "fallback-browser",
            palette,
            text(lang, "Запасной браузер").to_string(),
            opts,
            fb_choice,
            258.0,
            cx,
            |this, v, _w, cx| {
                let norm = if v > 0 {
                    this.state
                        .rows
                        .get(v - 1)
                        .map(|r| normalize_exe(&r.browser.exe))
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                let stored = this
                    .state
                    .config
                    .no_match_fallback
                    .as_ref()
                    .map(|fb| fb.browser.as_str())
                    .unwrap_or("");
                if norm != stored {
                    this.state.config.no_match_fallback = if norm.is_empty() {
                        None
                    } else {
                        Some(crate::config::FallbackTarget {
                            browser: norm,
                            profile: None,
                        })
                    };
                } else if v == 0 {
                    this.state.config.no_match_fallback = None;
                }
                this.state.save();
                cx.notify();
            },
        );
        col = col.child(self.setting_row_vertical(
            palette,
            text(lang, "Запасной браузер").to_string(),
            sel,
        ));
        let fb_norm = if fb_choice > 0 {
            self.state
                .rows
                .get(fb_choice - 1)
                .map(|r| normalize_exe(&r.browser.exe))
                .unwrap_or_default()
        } else {
            String::new()
        };
        let disc = self.state.discovered.get(&fb_norm).cloned();
        let (prof_choice, cont_choice) = match &self.state.config.no_match_fallback {
            Some(fb) if let Some(pr) = &fb.profile => {
                let p = disc
                    .as_ref()
                    .and_then(|d| d.profiles.iter().position(|x| x.id == pr.profile))
                    .map_or(0, |i| i + 1);
                let c = match (&pr.container, &disc) {
                    (Some(cid), Some(d)) => d
                        .containers_of(&pr.profile)
                        .iter()
                        .position(|x| &x.id == cid)
                        .map_or(0, |i| i + 1),
                    _ => 0,
                };
                (p, c)
            }
            _ => (0, 0),
        };
        let mut popts = vec![SelectOption::new(
            0usize,
            text(lang, "По умолчанию").to_string(),
        )];
        if let Some(d) = &disc {
            for (i, p) in d.profiles.iter().enumerate() {
                popts.push(SelectOption::new(i + 1, p.name.clone()));
            }
        }
        if popts.len() > 1 {
            let sel = self.render_select(
                "fallback-profile",
                palette,
                text(lang, "Профиль").to_string(),
                popts,
                prof_choice,
                258.0,
                cx,
                |this, v, _w, cx| {
                    this.set_fallback_profile_choice(v, 0);
                    this.state.save();
                    cx.notify();
                },
            );
            col = col.child(div().h(zp(zoom, 8.0)).flex_none());
            col = col.child(self.setting_row_vertical(
                palette,
                text(lang, "Профиль").to_string(),
                sel,
            ));
        }
        let container_pid: Option<String> = if prof_choice > 0 {
            disc.as_ref()
                .and_then(|d| d.profiles.get(prof_choice - 1))
                .map(|p| p.id.clone())
        } else {
            disc.as_ref().and_then(|d| d.single_profile.clone())
        };
        let mut copts = vec![SelectOption::new(
            0usize,
            text(lang, "По умолчанию").to_string(),
        )];
        if let (Some(d), Some(pid)) = (&disc, &container_pid) {
            for (i, c) in d.containers_of(pid).iter().enumerate() {
                copts.push(SelectOption::new(i + 1, c.name.clone()));
            }
        }
        if copts.len() > 1 {
            let sel = self.render_select(
                "fallback-container",
                palette,
                text(lang, "Контейнер").to_string(),
                copts,
                cont_choice,
                258.0,
                cx,
                move |this, v, _w, cx| {
                    this.set_fallback_container_choice(v);
                    this.state.save();
                    cx.notify();
                },
            );
            col = col.child(div().h(zp(zoom, 8.0)).flex_none());
            col = col.child(self.setting_row_vertical(
                palette,
                text(lang, "Контейнер").to_string(),
                sel,
            ));
        }
        col
    }

    fn set_fallback_profile_choice(&mut self, choice: usize, _unused: usize) {
        let lang = self.state.lang;
        let _ = lang;
        let Some(fb) = self.state.config.no_match_fallback.clone() else {
            return;
        };
        let disc = self.state.discovered.get(&fb.browser).cloned();
        let profile = if choice > 0 {
            disc.as_ref()
                .and_then(|d| d.profiles.get(choice - 1))
                .map(|p| crate::rules::ProfileRef {
                    profile: p.id.clone(),
                    container: None,
                })
        } else {
            None
        };
        self.state.config.no_match_fallback = Some(crate::config::FallbackTarget {
            browser: fb.browser,
            profile,
        });
    }

    fn set_fallback_container_choice(&mut self, choice: usize) {
        let Some(fb) = self.state.config.no_match_fallback.clone() else {
            return;
        };
        let Some(pr) = fb.profile.clone() else { return };
        let disc = self.state.discovered.get(&fb.browser).cloned();
        let container = if choice > 0 {
            disc.as_ref()
                .and_then(|d| d.containers_of(&pr.profile).get(choice - 1))
                .map(|c| c.id.clone())
        } else {
            None
        };
        self.state.config.no_match_fallback = Some(crate::config::FallbackTarget {
            browser: fb.browser,
            profile: Some(crate::rules::ProfileRef {
                profile: pr.profile,
                container,
            }),
        });
    }

    fn hotkey_group(&mut self, palette: Palette, cx: &mut Context<Self>) -> Div {
        let zoom = self.zoom;
        let lang = self.state.lang;
        let mut card = self.card(palette);
        let display = self
            .state
            .clipboard_hotkey
            .map(|h| h.display())
            .unwrap_or_else(|| "—".to_string());
        let parts: Vec<&'static str> = display.split('+').map(|s| static_str(s)).collect();
        let help_btn = self.help_toggle(
            palette,
            "Ссылка из буфера обмена",
            &[HELP_CLIPBOARD, HELP_CONFLICT, HELP_SHORTCUT],
            cx,
        );
        card = card.child(
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .gap(zp(zoom, 8.0))
                .child(
                    self.txt(
                        palette,
                        TextRole::semibold(14.0),
                        14.0,
                        palette.text,
                        text(lang, "Ссылка из буфера обмена"),
                    )
                    .flex_1()
                    .min_w(zp(zoom, 0.0)),
                )
                .child(help_btn),
        );
        let field = HotkeyField::at(
            palette,
            ElementId::from("settings-hotkey"),
            format!(
                "{}: {}",
                text(lang, "Ссылка из буфера обмена"),
                display.clone()
            ),
            &parts,
        )
        .change(text(
            lang,
            if self.state.clipboard_capture {
                "Esc — отмена"
            } else {
                "Записать"
            },
        ))
        .focus(self.focus_for("hotkey-record", cx))
        .status(
            !matches!(
                self.state.clipboard_status,
                crate::hotkey_shortcut::ShortcutStatus::Foreign
                    | crate::hotkey_shortcut::ShortcutStatus::Unreadable(_)
            ),
            match &self.state.clipboard_status {
                crate::hotkey_shortcut::ShortcutStatus::Missing => text(lang, "Ярлык не создан"),
                crate::hotkey_shortcut::ShortcutStatus::Ours { hotkey: Some(hk) } => {
                    fill1(text(lang, "Ярлык создан: {}"), &hk.display()).leak_static()
                }
                crate::hotkey_shortcut::ShortcutStatus::Ours { hotkey: None } => {
                    text(lang, "Ярлык создан, горячая клавиша не задана")
                }
                crate::hotkey_shortcut::ShortcutStatus::Foreign => text(
                    lang,
                    "Файл по этому пути уже есть, но это не наш ярлык — он не будет изменён.",
                ),
                crate::hotkey_shortcut::ShortcutStatus::Unreadable(d) => {
                    fill1(text(lang, "Состояние ярлыка неизвестно: {}"), d).leak_static()
                }
            },
        )
        .on_click(cx, |this, _w, cx| {
            this.state.clipboard_capture = !this.state.clipboard_capture;
            this.state.clipboard_result = None;
            cx.notify();
        });
        // В узкой колонке длинная подсказка записи не влезает в кнопку поля
        // рядом с пилюлями сочетания: она стоит своей строкой выше поля
        // (переносится по ширине), а в кнопке на время записи — «Esc — отмена».
        if self.state.clipboard_capture {
            card = card.child(div().mt(zp(zoom, 6.0)).child(self.txt(
                palette,
                TextRole::new(13.0),
                13.0,
                palette.weak,
                text(lang, "Нажмите сочетание клавиш… Esc — отмена"),
            )));
        }
        card = card.child(field);
        let shortcut_exists = matches!(
            self.state.clipboard_status,
            crate::hotkey_shortcut::ShortcutStatus::Ours { .. }
        );
        let can_change = !matches!(
            self.state.clipboard_status,
            crate::hotkey_shortcut::ShortcutStatus::Foreign
                | crate::hotkey_shortcut::ShortcutStatus::Unreadable(_)
        ) && !self.state.demo;
        let create_label = if shortcut_exists {
            text(lang, "Обновить ярлык")
        } else {
            text(lang, "Создать ярлык")
        };
        let create_btn = self.text_btn(
            palette,
            "hotkey-create",
            ElementId::from("settings-hotkey-create"),
            create_label.to_string(),
            true,
            !can_change || self.state.clipboard_capture,
            cx,
            |this, _w, cx| {
                this.state.create_clipboard_shortcut();
                this.toast_result(cx);
                cx.notify();
            },
        );
        let remove_btn = self.text_btn(
            palette,
            "hotkey-remove",
            ElementId::from("settings-hotkey-remove"),
            text(lang, "Удалить ярлык").to_string(),
            false,
            !can_change || !shortcut_exists,
            cx,
            |this, _w, cx| {
                this.state.remove_clipboard_shortcut();
                this.toast_result(cx);
                cx.notify();
            },
        );
        card = card.child(
            div()
                .mt(zp(zoom, 8.0))
                .w_full()
                .flex()
                .flex_col()
                .gap(zp(zoom, 8.0))
                .child(create_btn)
                .child(remove_btn),
        );
        match &self.state.clipboard_result.clone() {
            Some(Ok(msg)) => {
                card = card.child(div().mt(zp(zoom, 4.0)).child(self.txt(
                    palette,
                    TextRole::new(13.0),
                    13.0,
                    palette.success,
                    msg.clone(),
                )));
            }
            Some(Err(msg)) => {
                card = card.child(div().mt(zp(zoom, 4.0)).child(
                    anvil_gpui::controls::ErrorLine::new(
                        palette,
                        "hotkey-result-error",
                        msg.clone(),
                    ),
                ));
            }
            None => {}
        }
        card.into_any_element_hint()
    }

    fn toast_result(&mut self, cx: &mut Context<Self>) {
        match &self.state.clipboard_result {
            Some(Ok(msg)) => self.toast(msg.clone(), Tone::Success, cx),
            Some(Err(msg)) => self.toast(msg.clone(), Tone::Danger, cx),
            None => {}
        }
    }

    fn data_group(
        &mut self,
        palette: Palette,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let zoom = self.zoom;
        let lang = self.state.lang;
        let mut card = self.card(palette);
        let export_btn = self.text_btn(
            palette,
            "data-export",
            ElementId::from("settings-data-export"),
            text(lang, "Экспорт настроек").to_string(),
            false,
            self.state.demo,
            cx,
            |this, _w, cx| {
                this.state.export_settings();
                this.toast_data_result(cx);
                cx.notify();
            },
        );
        card = card.child(export_btn);
        card = card.child(div().h(zp(zoom, 8.0)).flex_none());
        let has_backups = !self.state.backup_files.is_empty();
        let opts: Vec<SelectOption<usize>> = if has_backups {
            self.state
                .backup_files
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    SelectOption::new(
                        i,
                        p.file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                    )
                })
                .collect()
        } else {
            vec![SelectOption::new(
                0usize,
                text(lang, "Резервных копий нет").to_string(),
            )]
        };
        let sel = self.render_select(
            "backup",
            palette,
            text(lang, "Резервная копия").to_string(),
            opts,
            self.state.backup_choice,
            258.0,
            cx,
            |this, v, _w, cx| {
                this.state.backup_choice = v;
                cx.notify();
            },
        );
        let import_btn = self.text_btn(
            palette,
            "data-import",
            ElementId::from("settings-data-import"),
            text(lang, "Импорт").to_string(),
            false,
            !has_backups || self.state.demo,
            cx,
            |this, window, cx| {
                this.state.request_import();
                if this.state.data_confirm.is_some() {
                    this.data_dialog_state.open(window, cx);
                }
                cx.notify();
            },
        );
        // В узкой колонке селект копии — во всю ширину, «Импорт» — своей
        // строкой под ним: в один ряд с селектом кнопка не помещается.
        card = card.child(sel);
        card = card.child(div().h(zp(zoom, 6.0)).flex_none());
        card = card.child(import_btn);
        card = card.child(div().h(zp(zoom, 8.0)).flex_none());
        // Папка резервных копий: по умолчанию `backups` рядом с exe, можно
        // выбрать свою (сохраняется в settings.json).
        let folder_display = self.state.backups_folder_display();
        let custom_folder = self
            .state
            .config
            .backups_folder
            .as_deref()
            .map(str::trim)
            .is_some_and(|s| !s.is_empty());
        let current_folder = self
            .state
            .backups_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let choose_folder = self.text_btn(
            palette,
            "data-choose-folder",
            ElementId::from("settings-data-choose-folder"),
            text(lang, "Выбрать папку…").to_string(),
            false,
            self.state.demo,
            cx,
            move |this, _w, cx| {
                let title = text(this.state.lang, "Выберите папку для резервных копий");
                if let Some(picked) = crate::browsers::pick_folder(title, &current_folder) {
                    this.state.set_backups_folder(Some(picked));
                    cx.notify();
                }
            },
        );
        card = card.child(self.txt(
            palette,
            TextRole::new(12.5),
            12.5,
            palette.weak,
            text(lang, "Папка резервных копий").to_string(),
        ));
        card = card.child(div().h(zp(zoom, 2.0)).flex_none());
        card = card.child(
            div().w_full().flex().child(
                self.txt(
                    palette,
                    TextRole::mono(12.5),
                    12.5,
                    palette.weak,
                    folder_display,
                )
                .w_full()
                .truncate(),
            ),
        );
        card = card.child(div().h(zp(zoom, 6.0)).flex_none());
        card = card.child(div().w_full().flex().child(choose_folder));
        if custom_folder {
            let reset_folder = self.text_btn(
                palette,
                "data-default-folder",
                ElementId::from("settings-data-default-folder"),
                text(lang, "По умолчанию").to_string(),
                false,
                self.state.demo,
                cx,
                |this, _w, cx| {
                    this.state.set_backups_folder(None);
                    cx.notify();
                },
            );
            card = card.child(div().h(zp(zoom, 4.0)).flex_none());
            card = card.child(div().w_full().flex().child(reset_folder));
        }
        card = card.child(div().h(zp(zoom, 6.0)).flex_none());
        match &self.state.data_result.clone() {
            Some(Err(err)) => {
                card = card.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(zp(zoom, 5.0))
                        .child(Icon::Warning.element(zp(zoom, 14.0), color_of(palette.danger)))
                        .child(
                            self.txt(
                                palette,
                                TextRole::mono(12.5),
                                12.5,
                                palette.danger,
                                err.clone(),
                            )
                            .flex_1()
                            .min_w(zp(zoom, 0.0))
                            .truncate(),
                        ),
                );
            }
            _ if self.state.exported_path.is_some() => {
                let full = self
                    .state
                    .exported_path
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                card = card.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(zp(zoom, 5.0))
                        .child(Icon::Check.element(zp(zoom, 14.0), color_of(palette.success)))
                        .child(self.txt(
                            palette,
                            TextRole::new(13.0),
                            13.0,
                            palette.success,
                            text(lang, "Сохранено:"),
                        ))
                        .child(
                            self.txt(palette, TextRole::mono(12.5), 12.5, palette.success, full)
                                .flex_1()
                                .min_w(zp(zoom, 0.0))
                                .truncate(),
                        ),
                );
            }
            Some(Ok(msg)) => {
                card = card.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(zp(zoom, 5.0))
                        .child(Icon::Check.element(zp(zoom, 14.0), color_of(palette.success)))
                        .child(
                            self.txt(
                                palette,
                                TextRole::new(13.0),
                                13.0,
                                palette.success,
                                msg.clone(),
                            )
                            .truncate(),
                        ),
                );
            }
            None => {}
        }
        let folder_btn = self.text_btn(
            palette,
            "data-open-folder",
            ElementId::from("settings-data-folder"),
            text(lang, "Открыть папку").to_string(),
            false,
            self.state.demo,
            cx,
            |this, _w, cx| {
                this.state.open_backups_folder();
                cx.notify();
            },
        );
        card = card.child(div().mt(zp(zoom, 4.0)).child(folder_btn));
        card = card.child(div().h(zp(zoom, 2.0)).flex_none());
        card = card.child(self.divider(palette));
        card = card.child(div().h(zp(zoom, 8.0)).flex_none());
        let reset_btn = Button::at(
            anvil_gpui::Kind::Danger,
            palette,
            ElementId::from("settings-data-reset"),
            text(lang, "Сбросить настройки").to_string(),
        )
        .label(text(lang, "Сбросить настройки"))
        .focus(self.focus_for("data-reset", cx))
        .disabled(self.state.demo)
        .on_click(cx, |this, window, cx| {
            this.state.data_result = None;
            this.state.data_confirm = Some(DataConfirm::Reset);
            this.data_dialog_state.open(window, cx);
            cx.notify();
        });
        card = card.child(reset_btn);
        card
    }

    pub(crate) fn toast_data_result(&mut self, cx: &mut Context<Self>) {
        match &self.state.data_result {
            Some(Ok(msg)) => self.toast(msg.clone(), Tone::Success, cx),
            Some(Err(msg)) => self.toast(msg.clone(), Tone::Danger, cx),
            None => {
                if self.state.exported_path.is_some() {
                    let p = self
                        .state
                        .exported_path
                        .as_ref()
                        .map(|x| x.display().to_string())
                        .unwrap_or_default();
                    self.toast(
                        format!("{}: {}", text(self.state.lang, "Сохранено"), p),
                        Tone::Success,
                        cx,
                    );
                }
            }
        }
    }

    fn journal_group(&mut self, palette: Palette, cx: &mut Context<Self>) -> Div {
        let zoom = self.zoom;
        let lang = self.state.lang;
        self.state.ensure_journal_loaded();
        let source_label = |code: &str| match code {
            "cli" => text(lang, "Из командной строки"),
            "ipc" => text(lang, "Из другого экземпляра"),
            "clipboard" => text(lang, "Из буфера обмена"),
            _ => text(lang, "Из проверки в настройках"),
        };
        let decision_label = |code: &str| match code {
            "rule" => text(lang, "Правило"),
            "rule-tie" => text(lang, "Ничья правил"),
            "fallback" => text(lang, "Запасной браузер"),
            "only-running" => text(lang, "Единственный запущенный"),
            "user" => text(lang, "Выбор пользователя"),
            _ => text(lang, "Окно выбора"),
        };
        let result_label = |code: &str| match code {
            "launched" => text(lang, "Запущено"),
            "failed" => text(lang, "Не удалось"),
            "suppressed" => text(lang, "Подавлено"),
            _ => text(lang, "Окно выбора"),
        };
        let mut col = div().w_full().flex().flex_col();
        col = col.child(self.group_label(palette, text(lang, "Журнал открытий")));
        col = col.child(div().h(zp(zoom, 6.0)).flex_none());
        let mut card = self.card(palette);
        card = card.child(self.help_switch_row(
            palette,
            "Вести журнал решений",
            &[HELP_JOURNAL],
            self.state.config.journal_enabled,
            true,
            cx,
            |this, _w, cx| {
                this.state.config.journal_enabled = !this.state.config.journal_enabled;
                this.state.journal_result = None;
                this.state.save();
                cx.notify();
            },
        ));
        let enabled = self.state.config.journal_enabled;
        if !enabled
            && self.state.journal_entries.is_empty()
            && self.state.journal_bytes == 0
            && self.state.journal_result.is_none()
        {
            col = col.child(card);
            return col;
        }
        card = card.child(self.divider(palette));
        let display_path = if self.state.demo {
            std::path::PathBuf::from(r"C:\Tools\Switcheroo\Logs\journal.jsonl")
        } else {
            crate::journal::journal_path().unwrap_or_default()
        };
        let full = display_path.display().to_string();
        if !full.is_empty() {
            card = card.child(
                self.txt(palette, TextRole::mono(12.5), 12.5, palette.weak, full)
                    .truncate(),
            );
            card = card.child(div().h(zp(zoom, 4.0)).flex_none());
        }
        card = card.child(self.txt(
            palette,
            TextRole::new(13.0),
            13.0,
            palette.text,
            fill2(
                text(lang, "{} записей, {} байт"),
                &self.state.journal_entries.len().to_string(),
                &self.state.journal_bytes.to_string(),
            ),
        ));
        card = card.child(div().h(zp(zoom, 8.0)).flex_none());
        card = card.child(
            div()
                .w_full()
                .h(zp(zoom, 30.0))
                .child(self.journal_input.clone()),
        );
        card = card.child(div().h(zp(zoom, 8.0)).flex_none());
        let can_clear = !self.state.journal_entries.is_empty() && !self.state.demo;
        let clear_btn = Button::at(
            anvil_gpui::Kind::Danger,
            palette,
            ElementId::from("settings-journal-clear"),
            text(lang, "Очистить журнал").to_string(),
        )
        .label(text(lang, "Очистить журнал"))
        .focus(self.focus_for("journal-clear", cx))
        .disabled(!can_clear)
        .on_click(cx, |this, window, cx| {
            this.state.journal_result = None;
            this.state.data_confirm = Some(DataConfirm::ClearJournal);
            this.data_dialog_state.open(window, cx);
            cx.notify();
        });
        card = card.child(clear_btn);
        match &self.state.journal_result.clone() {
            Some(Ok(msg)) => {
                card = card.child(div().mt(zp(zoom, 6.0)).child(self.txt(
                    palette,
                    TextRole::new(13.0),
                    13.0,
                    palette.success,
                    msg.clone(),
                )));
            }
            Some(Err(msg)) => {
                card = card.child(div().mt(zp(zoom, 6.0)).child(self.txt(
                    palette,
                    TextRole::new(13.0),
                    13.0,
                    palette.danger,
                    msg.clone(),
                )));
            }
            None => {}
        }
        card = card.child(self.divider(palette));
        let filtered =
            crate::journal::filter_entries(&self.state.journal_entries, &self.state.journal_query);
        if self.state.journal_entries.is_empty() {
            let note = if enabled {
                text(lang, "Журнал пуст")
            } else {
                text(
                    lang,
                    "Журнал выключен: включите переключатель выше, и решения начнут записываться.",
                )
            };
            card = card.child(
                div()
                    .mt(zp(zoom, 4.0))
                    .child(Note::decorative(palette, note.to_string())),
            );
        } else if filtered.is_empty() {
            card = card.child(div().mt(zp(zoom, 4.0)).child(Note::decorative(
                palette,
                text(lang, "Ничего не найдено").to_string(),
            )));
        } else {
            let mut list = div()
                .id(ElementId::from("settings-journal-list"))
                .w_full()
                .h(zp(zoom, 200.0))
                .flex()
                .flex_col()
                .overflow_y_scroll()
                .track_scroll(&self.journal_scroll);
            if filtered.len() > 200 {
                list = list.child(Note::decorative(
                    palette,
                    fill2(
                        text(lang, "Показано {} из {} записей"),
                        "200",
                        &filtered.len().to_string(),
                    ),
                ));
            }
            for (i, entry) in filtered.iter().rev().take(200).enumerate() {
                if i > 0 {
                    list = list.child(self.divider(palette));
                }
                let line1 = format!(
                    "{} · {} · {} · {} · {}",
                    crate::journal::short_time(&entry.ts),
                    source_label(&entry.source),
                    decision_label(&entry.decision),
                    entry.target.as_deref().unwrap_or("—"),
                    result_label(&entry.result),
                );
                list = list.child(
                    div().w_full().min_w(zp(zoom, 0.0)).child(
                        self.txt(
                            palette,
                            TextRole::semibold(13.0),
                            13.0,
                            palette.text,
                            line1.clone(),
                        )
                        .truncate(),
                    ),
                );
                let mut detail = if entry.url_before == entry.url_after {
                    entry.url_after.clone()
                } else {
                    format!("{} → {}", entry.url_before, entry.url_after)
                };
                if let Some(rule) = &entry.rule {
                    detail.push_str(&format!(" · {rule}"));
                }
                list = list.child(
                    div().mb(zp(zoom, 4.0)).child(
                        self.txt(palette, TextRole::mono(12.5), 12.5, palette.weak, detail)
                            .truncate(),
                    ),
                );
            }
            card = card.child(list);
        }
        col = col.child(card);
        col
    }
}

trait IntoAnyHint {
    fn into_any_element_hint(self) -> Div;
}
impl IntoAnyHint for Div {
    fn into_any_element_hint(self) -> Div {
        self
    }
}

trait LeakStatic {
    fn leak_static(self) -> &'static str;
}
impl LeakStatic for String {
    fn leak_static(self) -> &'static str {
        Box::leak(self.into_boxed_str())
    }
}

fn tr_local(lang: LangCfg, ru: &'static str, en: &'static str) -> &'static str {
    match lang {
        LangCfg::Ru => ru,
        LangCfg::En => en,
    }
}
