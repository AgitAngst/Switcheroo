//! Рендер экрана настроек: вкладки, диалоги, меню строк, тосты.

#![allow(dead_code)]

use anvil_gpui::gpui::prelude::*;
use anvil_gpui::gpui::{Context, Div, ElementId, FocusHandle, Hsla, Pixels, Window, div, img, px};
use anvil_gpui::icons::Icon;
use anvil_gpui::menu::{MenuEntry, MenuItem, focus_edge_item_scrolled};
use anvil_gpui::palette::Palette;
use anvil_gpui::rows_ext::RasterIcon;
use anvil_gpui::surfaces::{StatusSecondLine, surface_border};
use anvil_gpui::typography::Role as TextRole;
use anvil_gpui::{Button, IconButton, Switch, Tone};

use crate::browsers::normalize_exe;
use crate::config::LangCfg;
use crate::settings_data::{self, BrowserEditor, RowAction, text};
use crate::settings_view::{MenuTarget, SettingsView};

fn scol(color: anvil_gpui::gpui::Rgba) -> Hsla {
    color.into()
}

fn zp(zoom: f32, value: f32) -> Pixels {
    px(value * zoom)
}

fn lang_kit(lang: LangCfg) -> anvil_gpui::Lang {
    match lang {
        LangCfg::Ru => anvil_gpui::Lang::Ru,
        LangCfg::En => anvil_gpui::Lang::En,
    }
}

impl SettingsView {
    pub(crate) fn txt(
        &self,
        _palette: Palette,
        role: TextRole,
        size: f32,
        color: anvil_gpui::gpui::Rgba,
        s: impl Into<String>,
    ) -> Div {
        let zoom = self.zoom;
        div()
            .font(role.font())
            .text_size(zp(zoom, size))
            .text_color(scol(color))
            .child(s.into())
    }

    pub(crate) fn group_label(&self, palette: Palette, s: &str) -> Div {
        self.txt(
            palette,
            TextRole::semibold(12.0),
            12.0,
            palette.weak,
            s.to_string(),
        )
    }

    pub(crate) fn card(&self, palette: Palette) -> Div {
        let zoom = self.zoom;
        div()
            .w_full()
            .flex()
            .flex_col()
            .rounded(zp(zoom, 10.0))
            .border_1()
            .border_color(scol(surface_border(&palette)))
            .bg(scol(palette.card))
            .px(zp(zoom, 14.0))
            .py(zp(zoom, 8.0))
    }

    pub(crate) fn divider(&self, palette: Palette) -> Div {
        let zoom = self.zoom;
        div()
            .w_full()
            .h(zp(zoom, 1.0))
            .flex_none()
            .bg(scol(surface_border(&palette)))
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn icon_btn(
        &mut self,
        palette: Palette,
        key: &str,
        id: &str,
        icon: Icon,
        name: String,
        disabled: bool,
        cx: &mut Context<Self>,
        on_click: impl FnMut(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> IconButton {
        let focus = self.focus_for(key, cx);
        IconButton::at(palette, ElementId::from(format!("{id}-{key}")), icon, name)
            .focus(focus)
            .disabled(disabled)
            .on_click(cx, on_click)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn text_btn(
        &mut self,
        palette: Palette,
        key: &str,
        id: ElementId,
        label: String,
        primary: bool,
        disabled: bool,
        cx: &mut Context<Self>,
        on_click: impl FnMut(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Button {
        let focus = self.focus_for(key, cx);
        let mut b = if primary {
            Button::primary_at(palette, id.clone(), label.clone())
        } else {
            Button::secondary_at(palette, id.clone(), label.clone())
        };
        b = b
            .label(label)
            .focus(focus)
            .disabled(disabled)
            .on_click(cx, on_click);
        b
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn switch_only(
        &mut self,
        palette: Palette,
        key: &str,
        name: String,
        value: bool,
        enabled: bool,
        cx: &mut Context<Self>,
        on_click: impl FnMut(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Switch {
        let focus = self.focus_for(key, cx);
        Switch::at(palette, ElementId::from(format!("sw-{key}")), name, value)
            .label("")
            .focus(focus)
            .disabled(!enabled)
            .on_click(cx, on_click)
    }

    pub(crate) fn help_toggle(
        &mut self,
        palette: Palette,
        label_key: &'static str,
        notes: &[&'static str],
        cx: &mut Context<Self>,
    ) -> IconButton {
        let lang = self.state.lang;
        // Имя кнопки — она же подсказка при наведении: подпись обязана быть
        // на текущем языке, а не сырым русским ключом label_key.
        let name = format!("{}: {}", text(lang, "Подробнее"), text(lang, label_key));
        let focus = self.focus_for(&format!("help-{label_key}"), cx);
        let notes: Vec<&'static str> = notes.to_vec();
        IconButton::at(
            palette,
            ElementId::from(format!("help-btn-{}", label_key)),
            Icon::Info,
            name,
        )
        .focus(focus)
        .on_click(cx, move |this, window, cx| {
            this.open_help_dialog(
                crate::settings_model::HelpTopic {
                    label_key,
                    notes: notes.clone(),
                },
                window,
                cx,
            );
        })
    }

    pub(crate) fn setting_row(
        &self,
        palette: Palette,
        label: String,
        control: impl IntoElement,
    ) -> Div {
        let zoom = self.zoom;
        div()
            .w_full()
            .h(zp(zoom, 36.0))
            .flex()
            .flex_row()
            .items_center()
            .child(
                self.txt(palette, TextRole::semibold(14.0), 14.0, palette.text, label)
                    .flex_1()
                    .min_w(zp(zoom, 0.0)),
            )
            .child(control)
    }

    /// Вертикальный вариант строки настройки для узкой правой колонки
    /// третьей вкладки: подпись сверху, контрол ниже во всю ширину.
    pub(crate) fn setting_row_vertical(
        &self,
        palette: Palette,
        label: String,
        control: impl IntoElement,
    ) -> Div {
        let zoom = self.zoom;
        div()
            .w_full()
            .py(zp(zoom, 6.0))
            .flex()
            .flex_col()
            .child(
                self.txt(palette, TextRole::semibold(14.0), 14.0, palette.text, label)
                    .flex_1()
                    .min_w(zp(zoom, 0.0)),
            )
            .child(div().h(zp(zoom, 6.0)).flex_none())
            .child(control)
    }

    pub(crate) fn status_dot_text(
        &self,
        palette: Palette,
        status: Option<(&str, Tone)>,
        _zoom: f32,
    ) -> StatusSecondLine {
        match status {
            Some((label, tone)) => {
                StatusSecondLine::new(palette, tone, label.to_string()).separator(false)
            }
            None => StatusSecondLine::new(palette, Tone::Neutral, String::new()),
        }
    }

    pub(crate) fn preload_icon(&mut self, idx: usize, exe: &str) {
        let key = normalize_exe(exe);
        if self.icons.contains_key(&key) {
            return;
        }
        let raster = crate::exe_icons::extract_icon_rgba(exe)
            .and_then(|rgba| RasterIcon::from_rgba(32, 32, &rgba));
        let _ = idx;
        self.icons.insert(key, raster);
    }

    pub(crate) fn icon_tile(&self, icon: Option<&RasterIcon>, palette: Palette, zoom: f32) -> Div {
        let mut tile = div()
            .w(zp(zoom, 28.0))
            .h(zp(zoom, 28.0))
            .flex_none()
            .rounded(zp(zoom, 6.0))
            .bg(scol(anvil_gpui::rows_ext::tile_fill(&palette)))
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden();
        if let Some(icon) = icon {
            let el = match icon.clone() {
                RasterIcon::Render(image) => img(image),
                RasterIcon::Encoded(image) => img(image),
            };
            tile = tile.child(
                el.w(zp(zoom, 24.0))
                    .h(zp(zoom, 24.0))
                    .object_fit(anvil_gpui::gpui::ObjectFit::Contain),
            );
        } else {
            tile = tile.child(Icon::Window.element(zp(zoom, 16.0), scol(palette.weak)));
        }
        tile
    }

    pub(crate) fn row_menu_entries(
        &self,
        target: &MenuTarget,
    ) -> (Vec<MenuEntry>, Vec<Option<RowAction>>) {
        let (len, custom) = match *target {
            MenuTarget::Browser(i) => (
                self.state.rows.len(),
                self.state.rows.get(i).is_some_and(|r| r.custom),
            ),
            MenuTarget::Rule(_) => (self.state.config.rules.len(), false),
        };
        row_menu(self.state.lang, target, len, custom)
    }

    pub(crate) fn toggle_row_menu(
        &mut self,
        target: MenuTarget,
        trigger: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let same = self.row_menu_target.as_ref() == Some(&target);
        if self.row_menu_state.is_open() && same {
            self.row_menu_state.begin_close();
            self.schedule_row_menu_finish(cx);
            cx.notify();
            return;
        }
        self.row_menu_state.begin_close();
        let (entries, _) = self.row_menu_entries(&target);
        self.row_menu_target = Some(target);
        self.row_trigger_focus = Some(trigger);
        self.row_menu_state.set_open(true);
        focus_edge_item_scrolled(
            &entries,
            &self.row_menu_items,
            Some(&self.row_menu_state.scroll_handle()),
            true,
            window,
            cx,
        );
        self.schedule_row_menu_finish(cx);
        cx.notify();
    }

    pub(crate) fn schedule_row_menu_finish(&mut self, cx: &mut Context<Self>) {
        if anvil_gpui::motion::Motion::reduced(cx) {
            self.row_menu_state.finish_close();
            return;
        }
        let generation = self.row_menu_state.generation();
        let delay = anvil_gpui::motion::duration(anvil_gpui::motion::LEAVE);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |this, cx| {
                if this.row_menu_state.generation() == generation {
                    this.row_menu_state.finish_close();
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn close_row_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.row_menu_state.begin_close();
        if let Some(h) = self.row_trigger_focus.clone() {
            h.focus(window, cx);
        }
        self.schedule_row_menu_finish(cx);
        cx.notify();
    }

    pub(crate) fn apply_row_action(
        &mut self,
        action: RowAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            RowAction::AddBrowser => {
                let ed = BrowserEditor {
                    name: String::new(),
                    command: String::new(),
                    args: String::new(),
                    editing: None,
                };
                return self.open_browser_editor(ed, _window, cx);
            }
            RowAction::EditCustom(i) => {
                if let Some(row) = self.state.rows.get(i).cloned() {
                    let norm = normalize_exe(&row.browser.exe);
                    if let Some(entry) = self
                        .state
                        .config
                        .custom
                        .iter()
                        .find(|c| crate::config::custom_norm(&c.command) == norm)
                        .cloned()
                    {
                        let ed = BrowserEditor {
                            name: entry.name.clone(),
                            command: entry.command.clone(),
                            args: settings_data::join_args(&entry.args),
                            editing: Some(norm),
                        };
                        return self.open_browser_editor(ed, _window, cx);
                    }
                }
            }
            RowAction::AddRule => {
                let ed = crate::settings_view::new_rule_editor();
                return self.open_rule_editor(ed, _window, cx);
            }
            RowAction::EditRule(i) => {
                if let Some(ed) = self.state.rule_editor_for(i) {
                    return self.open_rule_editor(ed, _window, cx);
                }
            }
            other => {
                self.state.apply_action(other);
                if self.state.delete_confirm.is_some() && !self.delete_dialog_state.is_open() {
                    self.delete_dialog_state.open(_window, cx);
                }
                if let Some(err) = self.state.save_error.clone() {
                    self.toast(err, Tone::Danger, cx);
                }
            }
        }
        cx.notify();
    }
}

/// Индекс Anvil включает разделители. Подпись и действие добавляем парой,
/// чтобы удаление не смещалось при добавлении команд или разделителя.
fn row_menu(
    lang: LangCfg,
    target: &MenuTarget,
    len: usize,
    custom: bool,
) -> (Vec<MenuEntry>, Vec<Option<RowAction>>) {
    let (idx, edit, up, down, delete) = match *target {
        MenuTarget::Browser(i) => (
            i,
            custom.then_some(RowAction::EditCustom(i)),
            RowAction::MoveUp(i),
            RowAction::MoveDown(i),
            RowAction::DeleteBrowser(i),
        ),
        MenuTarget::Rule(i) => (
            i,
            Some(RowAction::EditRule(i)),
            RowAction::MoveRuleUp(i),
            RowAction::MoveRuleDown(i),
            RowAction::DeleteRule(i),
        ),
    };
    let mut items = Vec::new();
    let item = |label, icon| MenuItem::new(text(lang, label).to_string()).icon(icon);
    if let Some(action) = edit {
        items.push((
            MenuEntry::item(item("Изменить…", Icon::Pencil)),
            Some(action),
        ));
    }
    for (label, icon, action, enabled) in [
        ("Выше", Icon::ArrowUp, up, idx > 0 && idx < len),
        ("Ниже", Icon::ArrowDown, down, idx + 1 < len),
    ] {
        items.push((
            MenuEntry::item(item(label, icon).disabled(!enabled)),
            enabled.then_some(action),
        ));
    }
    items.push((MenuEntry::separator(), None));
    items.push((
        MenuEntry::item(item("Удалить", Icon::Trash).danger(true)),
        Some(delete),
    ));
    items.into_iter().unzip()
}

fn static_str(s: &str) -> &'static str {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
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

#[cfg(test)]
mod menu_tests {
    use super::*;

    #[test]
    fn menu_actions_match_entries_including_separators_and_disabled_items() {
        let (entries, actions) = row_menu(LangCfg::Ru, &MenuTarget::Rule(0), 2, false);
        assert!(matches!(
            actions.as_slice(),
            [
                Some(RowAction::EditRule(0)),
                None,
                Some(RowAction::MoveRuleDown(0)),
                None,
                Some(RowAction::DeleteRule(0))
            ]
        ));
        assert!(
            entries
                .iter()
                .zip(&actions)
                .all(|(e, a)| e.is_enabled() == a.is_some())
        );
        let (_, actions) = row_menu(LangCfg::En, &MenuTarget::Browser(1), 2, false);
        assert!(matches!(
            actions.as_slice(),
            [
                Some(RowAction::MoveUp(1)),
                None,
                None,
                Some(RowAction::DeleteBrowser(1))
            ]
        ));
        let (_, actions) = row_menu(LangCfg::Ru, &MenuTarget::Browser(0), 1, true);
        assert!(matches!(
            actions.as_slice(),
            [
                Some(RowAction::EditCustom(0)),
                None,
                None,
                None,
                Some(RowAction::DeleteBrowser(0))
            ]
        ));
    }
}
