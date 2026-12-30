//! Корень приложения GPUI-бинарника: переключатель пикер ↔ настройки в одном окне.

#![allow(dead_code)]

use std::cell::RefCell;
use std::rc::Rc;

use anvil_gpui::bootstrap::KitSettings;
use anvil_gpui::gpui::prelude::*;
use anvil_gpui::gpui::{Context, Entity, Render, Window, div, px, size};

use crate::config::Settings;
use crate::model::PickerState;
use crate::settings_model::SettingsState;
use crate::settings_view::{DialogKind, SettingsView};
use crate::view::PickerView;
use crate::{RouteOutcome, route_outcome};

pub(crate) type PickerRootSlot = Rc<RefCell<Option<anvil_gpui::gpui::WeakEntity<RootView>>>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Picker,
    Settings,
}

pub(crate) struct RootView {
    mode: Mode,
    picker: Option<Entity<PickerView>>,
    settings: Option<Entity<SettingsView>>,
    demo_settings_at_entry: Option<Settings>,
    picker_slot: PickerRootSlot,
    settings_slot: PickerRootSlot,
    settings_self_slot: Rc<RefCell<Option<anvil_gpui::gpui::WeakEntity<SettingsView>>>>,
    rebuild: Option<(String, Option<String>, bool)>,
    demo: bool,
    demo_settings: bool,
    /// Снимок презентации пикера (язык, тема, зум) на момент его создания:
    /// демо-открытие настроек берёт его отсюда, а не читает сущность пикера
    /// во время её обновления (re-entrant read — паника GPUI).
    demo_presenter: (crate::config::LangCfg, crate::model::ShotTheme, f32),
    window_handle: Option<anvil_gpui::gpui::WindowHandle<RootView>>,
    initial_dialog: DialogKind,
}

impl RootView {
    pub(crate) fn new(
        picker_state: Option<PickerState>,
        settings_state: Option<SettingsState>,
        from_picker: bool,
        initial_dialog: DialogKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let picker_slot: PickerRootSlot = Rc::new(RefCell::new(None));
        let settings_slot: PickerRootSlot = Rc::new(RefCell::new(None));
        let settings_self_slot = Rc::new(RefCell::new(None));
        let demo = picker_state.as_ref().is_some_and(|s| s.demo)
            || settings_state.as_ref().is_some_and(|s| s.demo);
        let demo_presenter = picker_state.as_ref().map(presenter_of).unwrap_or((
            crate::config::LangCfg::Ru,
            crate::model::ShotTheme::Dark,
            1.0,
        ));
        let rebuild = picker_state
            .as_ref()
            .map(|s| (s.rebuild_url(), s.source_exe.clone(), s.force_picker));
        let picker = picker_state
            .map(|state| cx.new(|cx| PickerView::new(state, picker_slot.clone(), window, cx)));
        let demo_settings = settings_state.as_ref().is_some_and(|s| s.demo);
        let settings = settings_state.map(|state| {
            let entity = cx.new(|cx| {
                SettingsView::new(
                    state,
                    settings_slot.clone(),
                    settings_self_slot.clone(),
                    from_picker,
                    initial_dialog,
                    window,
                    cx,
                )
            });
            *settings_self_slot.borrow_mut() = Some(entity.downgrade());
            entity
        });
        let mode = if picker.is_some() {
            Mode::Picker
        } else {
            Mode::Settings
        };
        let window_handle = window.window_handle().downcast::<RootView>();
        RootView {
            window_handle,
            mode,
            picker,
            settings,
            demo_settings_at_entry: None,
            picker_slot,
            settings_slot,
            settings_self_slot,
            rebuild,
            demo,
            demo_settings,
            demo_presenter,
            initial_dialog,
        }
    }

    fn start_ipc_poll(&self, cx: &mut Context<Self>) {
        if self.demo {
            return;
        }
        let handle = match &self.window_handle {
            Some(h) => *h,
            None => return,
        };
        cx.spawn(async move |_this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(250))
                    .await;
                let messages = crate::ipc::drain_incoming();
                let Some(message) = messages.last().cloned() else {
                    continue;
                };
                let updated = handle.update(cx, |root, window, cx| {
                    root.handle_ipc_message(message, window, cx);
                });
                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Пока запускался Firefox, сообщение могло попасть в очередь между
    /// тиками IPC. Обработать его до закрытия окна с прежним запросом.
    pub(crate) fn can_finish_launch(
        &mut self,
        owner: &anvil_gpui::gpui::WeakEntity<PickerView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.mode != Mode::Picker || self.picker.as_ref().is_none_or(|p| p != owner) {
            return false;
        }
        if let Some(message) = crate::ipc::drain_incoming().pop() {
            self.handle_ipc_message(message, window, cx);
            return false;
        }
        true
    }

    pub(crate) fn handle_ipc_message(
        &mut self,
        message: crate::ipc::Incoming,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match route_outcome(
            &message.url.clone(),
            message.source_exe.clone(),
            message.force_picker,
            crate::journal::Source::Ipc,
        ) {
            RouteOutcome::Done(code) => {
                crate::EXIT_CODE.store(i32::from(code), std::sync::atomic::Ordering::Relaxed);
                window.remove_window();
            }
            RouteOutcome::Picker(state) => {
                self.demo_presenter = presenter_of(&state);
                self.rebuild = Some((
                    message.url.clone(),
                    message.source_exe.clone(),
                    message.force_picker,
                ));
                self.picker = Some(
                    cx.new(|cx| PickerView::new(*state, self.picker_slot.clone(), window, cx)),
                );
                self.mode = Mode::Picker;
                cx.notify();
            }
        }
    }

    pub(crate) fn link_slots(&self, root: Entity<RootView>, cx: &mut Context<Self>) {
        *self.picker_slot.borrow_mut() = Some(root.downgrade());
        *self.settings_slot.borrow_mut() = Some(root.downgrade());
        self.start_ipc_poll(cx);
    }

    pub(crate) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode == Mode::Settings {
            return;
        }
        if self.settings.is_none() {
            let state = if self.demo {
                // Пикер здесь НЕ читаем: открытие настроек идёт из update
                // пикера (клавиша/клик на шестерёнке) — чтение сущности во
                // время её обновления паникует в GPUI. Презентация взята
                // из снимка на момент создания пикера (presenter_of).
                let (lang, theme, zoom) = self.demo_presenter;
                let mut st = SettingsState::demo(0, lang, theme.theme_cfg(), None, false);
                st.zoom_override = Some(zoom);
                st
            } else {
                SettingsState::new_live(Settings::load())
            };
            let entity = cx.new(|cx| {
                SettingsView::new(
                    state,
                    self.settings_slot.clone(),
                    self.settings_self_slot.clone(),
                    true,
                    DialogKind::None,
                    window,
                    cx,
                )
            });
            *self.settings_self_slot.borrow_mut() = Some(entity.downgrade());
            self.settings = Some(entity);
        } else if let Some(settings) = &self.settings {
            // При повторном входе SettingsView::new уже не вызывается.
            settings.update(cx, |view, cx| {
                view.from_picker = true;
                if let Some(tab) = view.tab_handles.get(view.state.tab) {
                    tab.focus(window, cx);
                }
                cx.notify();
            });
        }
        self.mode = Mode::Settings;
        let zoom = KitSettings::of(cx).zoom.factor();
        // Сцены настроек и выбора имеют разные демонстрационные данные.
        if self.demo {
            self.demo_settings_at_entry = self
                .settings
                .as_ref()
                .map(|s| s.read(cx).state.config.clone());
        }
        let h = self
            .settings
            .as_ref()
            .map(|s| {
                let view = s.read(cx);
                view.fit_applied_h
                    .unwrap_or_else(|| view.state.config.settings_window_height())
            })
            .unwrap_or(420.0);
        // Сохранённая высота — по содержимому; окно = содержимое + шапка.
        let h = crate::model::window_h_with_titlebar(h);
        anvil_gpui::window::resize_window(window, size(px(440.0 * zoom), px(h * zoom)));
        cx.notify();
    }

    pub(crate) fn back_to_picker(
        &mut self,
        settings: &SettingsState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.picker.is_none() {
            let Some((raw, source, force)) = self.rebuild.clone() else {
                return;
            };
            self.picker = Some(crate::make_picker_entity(
                raw,
                source,
                force,
                self.picker_slot.clone(),
                window,
                cx,
            ));
        }
        self.mode = Mode::Picker;
        // Фокус остался на снятых элементах настроек — вернуть начальному
        // фокусу пикера, иначе Esc/стрелки после возврата мертвы.
        if let Some(picker) = &self.picker {
            let changed = self
                .demo_settings_at_entry
                .take()
                .is_none_or(|before| before != settings.config);
            picker.update(cx, |view, cx| {
                if settings.save_error.is_none() && changed {
                    view.state.refresh_destinations(settings);
                }
                let (width, height, _, _) = view.state.window_plan();
                let zoom = view.state.zoom;
                anvil_gpui::window::resize_window(
                    window,
                    size(
                        px(width * zoom),
                        px(crate::model::window_h_with_titlebar(height) * zoom),
                    ),
                );
                view.restore_focus(window, cx);
            });
        }
        cx.notify();
    }

    pub(crate) fn handle_settings_outcome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let outcome = self
            .settings
            .as_ref()
            .and_then(|s| s.read(cx).state.test_open.clone());
        let Some((url, source, force)) = outcome else {
            return;
        };
        if let Some(s) = &self.settings {
            s.update(cx, |view, _cx| view.state.test_open = None);
        }
        match route_outcome(
            &url,
            source.clone(),
            force,
            crate::journal::Source::Settings,
        ) {
            RouteOutcome::Done(code) => {
                crate::EXIT_CODE.store(i32::from(code), std::sync::atomic::Ordering::Relaxed);
                window.remove_window();
            }
            RouteOutcome::Picker(state) => {
                self.demo_presenter = presenter_of(&state);
                self.rebuild = Some((url, source, force));
                self.picker = Some(
                    cx.new(|cx| PickerView::new(*state, self.picker_slot.clone(), window, cx)),
                );
                self.mode = Mode::Picker;
                cx.notify();
            }
        }
    }
}

/// Презентация пикера для снимка в RootView: язык, тема и зум показа —
/// то, что демо-открытие настроек раньше читало из сущности пикера.
fn presenter_of(state: &PickerState) -> (crate::config::LangCfg, crate::model::ShotTheme, f32) {
    let theme = match state.config.theme {
        crate::config::ThemeCfg::System => crate::model::ShotTheme::Dark,
        crate::config::ThemeCfg::Light => crate::model::ShotTheme::Light,
        crate::config::ThemeCfg::Dark => crate::model::ShotTheme::Dark,
        crate::config::ThemeCfg::HighContrastSystem => crate::model::ShotTheme::Hc,
    };
    (state.lang, theme, state.zoom)
}

impl Render for RootView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let child: anvil_gpui::gpui::AnyElement = match self.mode {
            Mode::Picker => match &self.picker {
                Some(p) => p.clone().into_any_element(),
                None => div().into_any_element(),
            },
            Mode::Settings => match &self.settings {
                Some(s) => s.clone().into_any_element(),
                None => div().into_any_element(),
            },
        };
        div().relative().size_full().child(child)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::PickerDensity;
    use crate::model::{PickerState, Scene, ShotTheme};

    /// Снимок презентации снимается из состояния показа в момент создания
    /// пикера — демо-открытие настроек сущность пикера не читает (иначе
    /// re-entrant read при активации шестерёнки с клавиатуры).
    #[test]
    fn presenter_snapshot_matches_demo_picker_state() {
        let s = PickerState::demo(
            Scene::List,
            ShotTheme::Light,
            crate::config::LangCfg::En,
            PickerDensity::Compact,
            1.25,
            false,
            false,
        );
        let (lang, theme, zoom) = presenter_of(&s);
        assert_eq!(lang, crate::config::LangCfg::En);
        assert_eq!(theme, ShotTheme::Light);
        assert_eq!(zoom, 1.25);
    }
}
