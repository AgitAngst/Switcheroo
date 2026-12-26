//! Экран настроек Switcheroo на компонентах anvil-gpui: три вкладки
//! (Браузеры, Правила, Программа), редактор браузера/правила, подтверждения
//! удаления и данных, «О программе», тосты.

#![allow(dead_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use anvil_gpui::a11y::tab_stop_handle;
use anvil_gpui::bootstrap::{KitSettings, current_palette};
use anvil_gpui::gpui::prelude::*;
use anvil_gpui::gpui::{
    App, Context, ElementId, Entity, FocusHandle, Hsla, KeyDownEvent, Pixels, ScrollHandle,
    Subscription, WeakEntity, Window, div, px,
};
use anvil_gpui::menu::{MenuKey, MenuState, menu_key};
use anvil_gpui::motion::{LEAVE, Motion, duration as motion_duration};
use anvil_gpui::palette::Palette;
use anvil_gpui::rows_ext::RasterIcon;
use anvil_gpui::select::{Select, SelectOption, focus_open_item};
use anvil_gpui::toast::Toasts;
use anvil_gpui::typography::Role as TextRole;
use anvil_gpui::window::Zoom;
use anvil_gpui::{DialogState, Lang, TextInput, Tone, install_key_guard};

use crate::browsers::normalize_exe;
use crate::config::{LangCfg, ThemeCfg};
use crate::rules::RuleAction;
use crate::settings_data::{
    BrowserEditor, CaptureDecision, DataConfirm, DeleteKind, HELP_JOURNAL, RuleEditor,
    capture_decision_gpui, text,
};
use crate::settings_model::{HelpTopic, SettingsState};

fn vcol(color: anvil_gpui::gpui::Rgba) -> Hsla {
    color.into()
}

fn zp(zoom: f32, value: f32) -> Pixels {
    px(value * zoom)
}

pub(crate) type RootSlot = Rc<RefCell<Option<WeakEntity<crate::root::RootView>>>>;
pub(crate) type SelfSlot = Rc<RefCell<Option<WeakEntity<SettingsView>>>>;

fn lang_kit(lang: LangCfg) -> Lang {
    match lang {
        LangCfg::Ru => Lang::Ru,
        LangCfg::En => Lang::En,
    }
}

/// Управление одним `Select`: состояние списка, ручки поля/панели/пунктов.
pub(crate) struct SelectCtl {
    pub(crate) state: MenuState,
    pub(crate) focus: FocusHandle,
    pub(crate) panel: FocusHandle,
    pub(crate) items: Vec<FocusHandle>,
    enabled: Vec<usize>,
    pub(crate) menu_id: &'static str,
}

impl SelectCtl {
    fn new(cx: &mut Context<SettingsView>, id: &'static str) -> SelectCtl {
        let focus = tab_stop_handle(cx);
        let mut state = MenuState::new();
        state.bind_trigger_focus(focus.clone());
        SelectCtl {
            state,
            focus,
            panel: cx.focus_handle(),
            items: Vec::new(),
            enabled: Vec::new(),
            menu_id: Box::leak(format!("{id}-list").into_boxed_str()),
        }
    }
}

fn menu_target(enabled: &[usize], current: Option<usize>, key: MenuKey) -> Option<usize> {
    let pos = current.and_then(|i| enabled.iter().position(|&item| item == i));
    match key {
        MenuKey::First => enabled.first(),
        MenuKey::Last => enabled.last(),
        MenuKey::Next => pos
            .and_then(|i| enabled.get(i + 1))
            .or_else(|| enabled.first()),
        MenuKey::Prev => pos
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| enabled.get(i))
            .or_else(|| enabled.last()),
        MenuKey::Close | MenuKey::CloseTab => None,
    }
    .copied()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MenuTarget {
    Browser(usize),
    Rule(usize),
}

pub(crate) struct BrowserInputs {
    pub(crate) name: Entity<TextInput>,
    pub(crate) command: Entity<TextInput>,
    pub(crate) args: Entity<TextInput>,
}

pub(crate) struct RuleInputs {
    pub(crate) key_guard: Option<Subscription>,
    pub(crate) scroll: ScrollHandle,
    pub(crate) last_focus: Option<FocusHandle>,
    pub(crate) pattern: Entity<TextInput>,
    pub(crate) source: Entity<TextInput>,
    pub(crate) protocol: Entity<TextInput>,
    pub(crate) rewrite_find: Entity<TextInput>,
    pub(crate) rewrite_replace: Entity<TextInput>,
    pub(crate) rewrite_test: Entity<TextInput>,
}

pub(crate) struct SettingsView {
    pub(crate) state: SettingsState,
    pub(crate) root_slot: RootSlot,
    pub(crate) scroll: ScrollHandle,
    pub(crate) journal_scroll: ScrollHandle,
    /// Естественная высота контента активной вкладки/раздела (prepaint, px с
    /// зумом): по ней окно подгоняется под содержимое, без пустого низа.
    pub(crate) measured_content_h: std::rc::Rc<std::cell::Cell<f32>>,
    /// Высота постоянной верхней части окна (заголовок, вкладки, баннер,
    /// ошибка сохранения) в px с зумом — второй замер для подгонки окна.
    pub(crate) measured_top_h: std::rc::Rc<std::cell::Cell<f32>>,
    /// Последняя применённая высота содержимого без шапки (логические px).
    pub(crate) fit_applied_h: Option<f32>,
    /// Было ли открыто окно-диалог в прошлом кадре (граница высоты окна
    /// 420 при диалоге и 300 без него — чтобы диалоги влезали целиком).
    pub(crate) fit_dialog_open: Option<bool>,
    pub(crate) focus_cache: HashMap<String, FocusHandle>,
    pub(crate) tab_handles: Vec<FocusHandle>,
    /// Ручки фокуса пунктов левого списка разделов третьей вкладки
    /// («Настройки»), по аналогии с верхними `tab_handles`.
    pub(crate) section_handles: Vec<FocusHandle>,
    /// Ручки фокуса пунктов левого списка разделов вкладки «Правила»
    /// («Сайты», «Папки», «Проверка»).
    pub(crate) rules_section_handles: Vec<FocusHandle>,
    pub(crate) focus_back: FocusHandle,
    pub(crate) focus_retry_save: FocusHandle,
    pub(crate) test_url_input: Entity<TextInput>,
    pub(crate) test_source_input: Entity<TextInput>,
    pub(crate) journal_input: Entity<TextInput>,
    pub(crate) selects: HashMap<&'static str, SelectCtl>,
    pub(crate) browser_inputs: Option<BrowserInputs>,
    pub(crate) rule_inputs: Option<RuleInputs>,
    pub(crate) browser_dialog_state: DialogState,
    pub(crate) rule_dialog_state: DialogState,
    pub(crate) delete_dialog_state: DialogState,
    pub(crate) data_dialog_state: DialogState,
    pub(crate) about_dialog_state: DialogState,
    pub(crate) help_dialog_state: DialogState,
    pub(crate) _dialog_guards: Vec<Subscription>,
    pub(crate) show_browser_dialog: bool,
    pub(crate) show_rule_dialog: bool,
    pub(crate) show_about: bool,
    pub(crate) show_help_dialog: bool,
    pub(crate) row_menu_state: MenuState,
    pub(crate) row_menu_target: Option<MenuTarget>,
    pub(crate) row_menu_items: Vec<FocusHandle>,
    pub(crate) row_menu_container: FocusHandle,
    pub(crate) row_trigger_focus: Option<FocusHandle>,
    pub(crate) icons: HashMap<String, Option<RasterIcon>>,
    pub(crate) avatars: HashMap<String, Option<RasterIcon>>,
    pub(crate) toasts: Toasts,
    pub(crate) zoom: f32,
    pub(crate) updater: Option<crate::updater::Updater>,
    pub(crate) from_picker: bool,
    pub(crate) applied_lang: LangCfg,
}

impl SettingsView {
    pub(crate) fn new(
        state: SettingsState,
        root_slot: RootSlot,
        self_slot: SelfSlot,
        from_picker: bool,
        initial_dialog: DialogKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let palette = current_palette(cx, window);
        let lang = state.lang;
        let zoom = state.zoom();
        let weak = {
            let slot = self_slot.clone();
            move |_cx: &mut App| slot.borrow().clone()
        };
        let _ = weak;
        let focus_back = tab_stop_handle(cx);
        let focus_retry_save = tab_stop_handle(cx);
        let tab_handles: Vec<FocusHandle> = (0..3).map(|_| tab_stop_handle(cx)).collect();
        let section_handles: Vec<FocusHandle> = (0..4).map(|_| tab_stop_handle(cx)).collect();
        let rules_section_handles: Vec<FocusHandle> = (0..3).map(|_| tab_stop_handle(cx)).collect();
        let test_url_input = {
            let slot = self_slot.clone();
            cx.new(|_cx| {
                let weak_slot = slot.clone();
                TextInput::new(palette, text(lang, "Проверка ссылки"), tab_stop_handle(_cx))
                    .element_id(ElementId::from("settings-test-url"))
                    .mono(true)
                    .value(&state.test_url)
                    .on_change(move |value, _window, cx| {
                        let value = value.to_owned();
                        if let Some(w) = weak_slot.borrow().clone() {
                            let _ = w.update(cx, |view, cx| view.on_test_url_change(value, cx));
                        }
                    })
            })
        };
        let test_source_input = {
            let slot = self_slot.clone();
            cx.new(|_cx| {
                let weak_slot = slot.clone();
                TextInput::new(
                    palette,
                    text(lang, "Приложение-источник"),
                    tab_stop_handle(_cx),
                )
                .element_id(ElementId::from("settings-test-source"))
                .mono(true)
                .placeholder(r"C:\Tools\app.exe")
                .value(&state.test_source_exe)
                .on_change(move |value, _window, cx| {
                    let value = value.to_owned();
                    if let Some(w) = weak_slot.borrow().clone() {
                        let _ = w.update(cx, |view, cx| view.on_test_source_change(value, cx));
                    }
                })
            })
        };
        let journal_input = {
            let slot = self_slot.clone();
            cx.new(|_cx| {
                let weak_slot = slot.clone();
                TextInput::new(palette, text(lang, "Журнал открытий"), tab_stop_handle(_cx))
                    .element_id(ElementId::from("settings-journal-search"))
                    .placeholder(text(lang, "Поиск по журналу"))
                    .value(&state.journal_query)
                    .on_change(move |value, _window, cx| {
                        let value = value.to_owned();
                        if let Some(w) = weak_slot.borrow().clone() {
                            let _ = w.update(cx, |view, cx| {
                                view.state.journal_query = value;
                                cx.notify();
                            });
                        }
                    })
            })
        };
        let mut selects: HashMap<&'static str, SelectCtl> = HashMap::new();
        for id in [
            "theme",
            "language",
            "scale",
            "density",
            "position",
            "no-match",
            "fallback-browser",
            "fallback-profile",
            "fallback-container",
            "backup",
            "rule-target",
            "rule-browser",
            "rule-profile",
            "rule-container",
            "rule-action",
        ] {
            selects.insert(id, SelectCtl::new(cx, id));
        }
        let browser_dialog_state = DialogState::new();
        let rule_dialog_state = DialogState::new();
        let delete_dialog_state = DialogState::new();
        let data_dialog_state = DialogState::new();
        let about_dialog_state = DialogState::new();
        let help_dialog_state = DialogState::new();
        let guards = vec![
            install_key_guard(browser_dialog_state.clone(), cx),
            install_key_guard(delete_dialog_state.clone(), cx),
            install_key_guard(data_dialog_state.clone(), cx),
            install_key_guard(about_dialog_state.clone(), cx),
            install_key_guard(help_dialog_state.clone(), cx),
        ];
        let mut view = SettingsView {
            state,
            root_slot,
            scroll: ScrollHandle::new(),
            journal_scroll: ScrollHandle::new(),
            measured_content_h: std::rc::Rc::new(std::cell::Cell::new(0.0)),
            measured_top_h: std::rc::Rc::new(std::cell::Cell::new(0.0)),
            fit_applied_h: None,
            fit_dialog_open: None,
            focus_cache: HashMap::new(),
            tab_handles,
            section_handles,
            rules_section_handles,
            focus_back,
            focus_retry_save,
            test_url_input,
            test_source_input,
            journal_input,
            selects,
            browser_inputs: None,
            rule_inputs: None,
            browser_dialog_state,
            rule_dialog_state,
            delete_dialog_state,
            data_dialog_state,
            about_dialog_state,
            help_dialog_state,
            _dialog_guards: guards,
            show_browser_dialog: false,
            show_rule_dialog: false,
            show_about: false,
            show_help_dialog: false,
            row_menu_state: MenuState::new(),
            row_menu_target: None,
            row_menu_items: (0..5).map(|_| cx.focus_handle()).collect(),
            row_menu_container: cx.focus_handle(),
            row_trigger_focus: None,
            icons: HashMap::new(),
            avatars: HashMap::new(),
            toasts: Toasts::new(),
            zoom,
            updater: None,
            from_picker,
            applied_lang: lang,
        };
        view.state.last_height = view.state.config.settings_window_height();
        if !view.state.demo {
            // Следы прошлого самообновления (.old-<метка>) — как у egui при открытии настроек.
            crate::updater::cleanup();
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
        // Возврат фокуса из «Параметров» Windows после смены браузера по
        // умолчанию или из проводника — перечитываем диагностику обработчика
        // (иначе «другой обработчик» висел устаревшим), список копий и
        // запущенные браузеры для проверки ссылки.
        cx.observe_window_activation(window, |this, _window, cx| {
            if !this.state.demo {
                this.state.refresh_system_diag();
                this.state.refresh_test_running();
                this.state.refresh_backups();
                cx.notify();
            }
        })
        .detach();
        if let Some(handle) = view.tab_handles.get(view.state.tab) {
            handle.focus(window, cx);
        }
        if initial_dialog != DialogKind::None {
            view.open_initial_dialog(initial_dialog, window, cx);
        }
        view
    }

    pub(crate) fn focus_for(&mut self, key: &str, cx: &mut Context<Self>) -> FocusHandle {
        self.focus_cache
            .entry(key.to_string())
            .or_insert_with(|| tab_stop_handle(cx))
            .clone()
    }

    pub(crate) fn on_test_url_change(&mut self, value: String, cx: &mut Context<Self>) {
        let changed = self.state.test_url != value;
        self.state.test_url = value;
        if changed {
            self.state.refresh_test_running();
        }
        cx.notify();
    }

    pub(crate) fn on_test_source_change(&mut self, value: String, cx: &mut Context<Self>) {
        self.state.test_source_exe = value;
        cx.notify();
    }

    pub(crate) fn toast(&mut self, text: String, tone: Tone, cx: &mut Context<Self>) {
        self.toasts.push(text, tone);
        self.arm_toasts(cx);
    }

    pub(crate) fn arm_toasts(&mut self, cx: &mut Context<Self>) {
        if let Some(delay) = self.toasts.next_transition_in(Instant::now()) {
            let view = cx.entity().downgrade();
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(delay).await;
                let _ = this.update(cx, |this, cx| {
                    this.toasts.tick(Instant::now());
                    cx.notify();
                });
                let _ = view;
            })
            .detach();
        }
    }

    pub(crate) fn schedule_select_finish(&mut self, ctl_id: &'static str, cx: &mut Context<Self>) {
        if Motion::reduced(cx) {
            if let Some(ctl) = self.selects.get_mut(ctl_id) {
                ctl.state.finish_close();
            }
            return;
        }
        let generation = self
            .selects
            .get(ctl_id)
            .map(|c| c.state.generation())
            .unwrap_or(0);
        let delay = motion_duration(LEAVE);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(ctl) = this.selects.get_mut(ctl_id)
                    && ctl.state.generation() == generation
                {
                    ctl.state.finish_close();
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn toggle_select<T: PartialEq + Copy + 'static>(
        &mut self,
        ctl_id: &'static str,
        options: Vec<SelectOption<T>>,
        selected: T,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_open = self.selects.get(ctl_id).is_some_and(|c| c.state.is_open());
        if is_open {
            if let Some(ctl) = self.selects.get_mut(ctl_id) {
                ctl.state.begin_close();
            }
            self.schedule_select_finish(ctl_id, cx);
        } else {
            for (id, ctl) in self.selects.iter_mut() {
                if *id != ctl_id && ctl.state.is_open() {
                    ctl.state.begin_close();
                }
            }
            self.row_menu_state.begin_close();
            if let Some(ctl) = self.selects.get_mut(ctl_id) {
                ctl.state.set_open(true);
                ctl.enabled = options
                    .iter()
                    .enumerate()
                    .filter_map(|(i, option)| option.is_enabled().then_some(i))
                    .collect();
                let items = ctl.items.clone();
                let scroll = ctl.state.scroll_handle();
                focus_open_item(&options, &selected, &items, Some(&scroll), window, cx);
            }
            self.schedule_all_selects_finish(cx);
        }
        cx.notify();
    }

    pub(crate) fn schedule_all_selects_finish(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<&'static str> = self.selects.keys().copied().collect();
        for id in ids {
            self.schedule_select_finish(id, cx);
        }
    }

    pub(crate) fn close_select(
        &mut self,
        ctl_id: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(ctl) = self.selects.get_mut(ctl_id) {
            ctl.state.begin_close();
            ctl.state.return_focus(window, cx);
        }
        self.schedule_select_finish(ctl_id, cx);
        cx.notify();
    }

    pub(crate) fn dismiss_select(
        &mut self,
        ctl_id: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_select(ctl_id, window, cx);
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_select<T: PartialEq + Copy + 'static>(
        &mut self,
        ctl_id: &'static str,
        palette: Palette,
        name: String,
        options: Vec<SelectOption<T>>,
        selected: T,
        width: f32,
        cx: &mut Context<Self>,
        on_change: impl FnMut(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) -> anvil_gpui::gpui::AnyElement {
        let ctl = self
            .selects
            .entry(ctl_id)
            .or_insert_with(|| SelectCtl::new(cx, ctl_id));
        ctl.items.resize_with(options.len(), || cx.focus_handle());
        let focus = ctl.focus.clone();
        let items = ctl.items.clone();
        let panel = ctl.panel.clone();
        let menu_id = ctl.menu_id;
        let state_open = ctl.state.is_open();
        let state_closing = ctl.state.is_closing();
        let generation_val = ctl.state.generation();
        let scroll = ctl.state.scroll_handle();
        let anchor = ctl.state.anchor();
        let capture = ctl.state.capture();
        let toggle_options = options.clone();
        let toggle_selected = selected;
        let on_change = std::rc::Rc::new(std::cell::RefCell::new(on_change));
        let change_options = options.clone();
        let select = Select::new(
            palette,
            ctl_id,
            menu_id,
            name,
            options,
            selected,
            width * self.zoom,
        )
        .focus(focus)
        .item_focus_handles(items)
        .container_focus(panel)
        .open(state_open)
        .closing(state_closing)
        .generation(generation_val)
        .scroll_handle(scroll)
        .anchor_bounds(anchor)
        .on_toggle(cx, move |this, window, cx| {
            this.toggle_select(ctl_id, toggle_options.clone(), toggle_selected, window, cx);
        })
        .on_change(cx, move |this, value, window, cx| {
            this.close_select(ctl_id, window, cx);
            let _ = change_options;
            on_change.borrow_mut()(this, value, window, cx);
        })
        .on_close(cx, move |this, _window, cx| {
            this.close_select(ctl_id, _window, cx);
        });
        // Без overflow_hidden: панель списка — deferred-слой поверх поля;
        // клип на обёртке резал её область попадания, клик уходил вниз.
        div()
            .relative()
            .w(px(width * self.zoom))
            .flex_none()
            .on_children_prepainted(capture)
            .child(select)
            .into_any_element()
    }

    pub(crate) fn open_browser_editor(
        &mut self,
        editor: BrowserEditor,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let palette = current_palette(cx, window);
        let lang = self.state.lang;
        let weak = cx.entity().downgrade();
        let name_input = {
            let w = weak.clone();
            cx.new(|_cx| {
                TextInput::new(palette, text(lang, "Имя"), tab_stop_handle(_cx))
                    .element_id(ElementId::from("browser-editor-name"))
                    .value(&editor.name)
                    .on_change(move |value, _window, cx| {
                        let value = value.to_owned();
                        let _ = w.update(cx, |view, cx| {
                            if let Some(e) = &mut view.state.browser_editor {
                                e.name = value;
                            }
                            cx.notify();
                        });
                    })
            })
        };
        let command_input = {
            let w = weak.clone();
            cx.new(|_cx| {
                TextInput::new(palette, text(lang, "Команда"), tab_stop_handle(_cx))
                    .element_id(ElementId::from("browser-editor-command"))
                    .mono(true)
                    .placeholder(r"C:\Tools\browser.exe")
                    .value(&editor.command)
                    .on_change(move |value, _window, cx| {
                        let value = value.to_owned();
                        let _ = w.update(cx, |view, cx| {
                            if let Some(e) = &mut view.state.browser_editor {
                                e.command = value;
                            }
                            cx.notify();
                        });
                    })
            })
        };
        let args_input = {
            let w = weak;
            cx.new(|_cx| {
                TextInput::new(palette, text(lang, "Аргументы"), tab_stop_handle(_cx))
                    .element_id(ElementId::from("browser-editor-args"))
                    .mono(true)
                    .placeholder("--single-argument %1")
                    .value(&editor.args)
                    .on_change(move |value, _window, cx| {
                        let value = value.to_owned();
                        let _ = w.update(cx, |view, cx| {
                            if let Some(e) = &mut view.state.browser_editor {
                                e.args = value;
                            }
                            cx.notify();
                        });
                    })
            })
        };
        self.browser_inputs = Some(BrowserInputs {
            name: name_input,
            command: command_input,
            args: args_input,
        });
        self.state.browser_editor = Some(editor);
        self.browser_dialog_state.open(window, cx);
        self.show_browser_dialog = true;
        cx.notify();
    }

    pub(crate) fn open_rule_editor(
        &mut self,
        editor: RuleEditor,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let palette = current_palette(cx, window);
        let lang = self.state.lang;
        let weak = cx.entity().downgrade();
        let mk = |cx: &mut Context<Self>,
                  id: &'static str,
                  name: &'static str,
                  placeholder: &'static str,
                  value: &str,
                  field: fn(&mut RuleEditor, String)| {
            let w = weak.clone();
            cx.new(|_cx| {
                TextInput::new(palette, name, tab_stop_handle(_cx))
                    .element_id(ElementId::from(id))
                    .mono(true)
                    .placeholder(placeholder)
                    .value(value)
                    .on_change(move |v, _window, cx| {
                        let v = v.to_owned();
                        let _ = w.update(cx, |view, cx| {
                            if let Some(e) = &mut view.state.rule_editor {
                                field(e, v);
                            }
                            cx.notify();
                        });
                    })
            })
        };
        let pattern_input = mk(
            cx,
            "rule-editor-pattern",
            text(lang, "Шаблон"),
            "example.com",
            &editor.pattern,
            |e, v| e.pattern = v,
        );
        let source_input = mk(
            cx,
            "rule-editor-source",
            text(lang, "Приложение-источник"),
            r"C:\Tools\app.exe",
            &editor.source_exe,
            |e, v| e.source_exe = v,
        );
        let protocol_input = mk(
            cx,
            "rule-editor-protocol",
            text(lang, "Цель"),
            "spotify:",
            &editor.protocol_custom,
            |e, v| e.protocol_custom = v,
        );
        let rewrite_find_input = mk(
            cx,
            "rule-editor-find",
            text(lang, "Найти"),
            "https://example.com/old",
            &editor.rewrite_find,
            |e, v| e.rewrite_find = v,
        );
        let rewrite_replace_input = mk(
            cx,
            "rule-editor-replace",
            text(lang, "На что заменить"),
            "https://example.com/new",
            &editor.rewrite_replace,
            |e, v| e.rewrite_replace = v,
        );
        let rewrite_test_input = mk(
            cx,
            "rule-editor-test",
            text(lang, "Пример адреса"),
            "https://example.com/old",
            &editor.rewrite_test,
            |e, v| e.rewrite_test = v,
        );
        self.rule_inputs = Some(RuleInputs {
            key_guard: None,
            scroll: ScrollHandle::new(),
            last_focus: None,
            pattern: pattern_input,
            source: source_input,
            protocol: protocol_input,
            rewrite_find: rewrite_find_input,
            rewrite_replace: rewrite_replace_input,
            rewrite_test: rewrite_test_input,
        });
        self.state.rule_editor = Some(editor);
        self.rule_dialog_state.open(window, cx);
        self.show_rule_dialog = true;
        cx.notify();
    }

    pub(crate) fn open_initial_dialog(
        &mut self,
        dialog: DialogKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match dialog {
            DialogKind::None => {}
            DialogKind::BrowserEditor => {
                let ed = BrowserEditor {
                    name: String::new(),
                    command: String::new(),
                    args: String::new(),
                    editing: None,
                };
                self.open_browser_editor(ed, window, cx);
            }
            DialogKind::RuleEditor => {
                let ed = self
                    .state
                    .rule_editor_for(0)
                    .unwrap_or_else(new_rule_editor);
                self.open_rule_editor(ed, window, cx);
            }
            DialogKind::DeleteBrowser => {
                if let Some(row) = self.state.rows.first() {
                    self.state.delete_confirm = Some(DeleteKind::Browser {
                        norm: normalize_exe(&row.browser.exe),
                        name: row.browser.name.clone(),
                        exe: row.browser.exe.clone(),
                        custom: row.custom,
                    });
                    self.delete_dialog_state.open(window, cx);
                }
            }
            DialogKind::DeleteRule => {
                if let Some(rule) = self.state.config.rules.first() {
                    self.state.delete_confirm = Some(DeleteKind::Rule {
                        index: 0,
                        pattern: rule.pattern.clone(),
                    });
                    self.delete_dialog_state.open(window, cx);
                }
            }
            DialogKind::ImportConfirm => {
                if let Some(path) = self.state.backup_files.first().cloned() {
                    self.state.data_confirm = Some(DataConfirm::Import { path });
                    self.data_dialog_state.open(window, cx);
                }
            }
            DialogKind::ResetConfirm => {
                self.state.data_confirm = Some(DataConfirm::Reset);
                self.data_dialog_state.open(window, cx);
            }
            DialogKind::ClearJournalConfirm => {
                self.state.data_confirm = Some(DataConfirm::ClearJournal);
                self.data_dialog_state.open(window, cx);
            }
            DialogKind::About => {
                self.state.about_open = true;
                self.about_dialog_state.open(window, cx);
            }
            DialogKind::Help => {
                // Демо-сцена диалога пояснения: длинный HELP_JOURNAL целиком.
                self.open_help_dialog(
                    HelpTopic {
                        label_key: "Вести журнал решений",
                        notes: vec![HELP_JOURNAL],
                    },
                    window,
                    cx,
                );
            }
        }
    }

    pub(crate) fn close_browser_dialog(&mut self) {
        self.show_browser_dialog = false;
        self.state.browser_editor = None;
        self.browser_inputs = None;
    }

    pub(crate) fn close_rule_dialog(&mut self) {
        for (_, ctl) in self
            .selects
            .iter_mut()
            .filter(|(id, _)| id.starts_with("rule-"))
        {
            ctl.state.begin_close();
            ctl.state.finish_close();
        }
        self.show_rule_dialog = false;
        self.state.rule_editor = None;
        self.rule_inputs = None;
    }

    pub(crate) fn open_help_dialog(
        &mut self,
        topic: HelpTopic,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.help_topic = Some(topic);
        self.help_dialog_state.open(window, cx);
        self.show_help_dialog = true;
        cx.notify();
    }

    pub(crate) fn close_help_dialog(&mut self) {
        self.show_help_dialog = false;
        self.state.help_topic = None;
    }

    pub(crate) fn apply_appearance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let theme_cfg = self.state.config.theme;
        let (theme, contrast) = match theme_cfg {
            ThemeCfg::System => (
                anvil_gpui::ThemeChoice::System,
                anvil_gpui::ContrastChoice::System,
            ),
            ThemeCfg::Light => (
                anvil_gpui::ThemeChoice::Light,
                anvil_gpui::ContrastChoice::System,
            ),
            ThemeCfg::Dark => (
                anvil_gpui::ThemeChoice::Dark,
                anvil_gpui::ContrastChoice::System,
            ),
            ThemeCfg::HighContrastSystem => (
                anvil_gpui::ThemeChoice::System,
                anvil_gpui::ContrastChoice::HighContrast,
            ),
        };
        let zoom = match self.state.config.font_scale_pct() {
            125 => Zoom::P125,
            150 => Zoom::P150,
            _ => Zoom::P100,
        };
        let new_zoom = zoom.factor();
        let zoom_changed = (new_zoom - self.zoom).abs() > 0.001;
        KitSettings::update(cx, |s| {
            s.theme = theme;
            s.contrast = contrast;
            s.language = lang_kit(self.state.lang);
            s.zoom = zoom;
        });
        self.zoom = new_zoom;
        self.applied_lang = self.state.lang;
        if zoom_changed {
            // last_height и границы 300..720 — по содержимому; окну нужна
            // полная высота с клиентской шапкой (база/минимум/максимум +36).
            let with_bar = crate::model::window_h_with_titlebar;
            anvil_gpui::window::apply_zoom(
                window,
                zoom,
                anvil_gpui::gpui::size(
                    crate::settings_model::WIDTH,
                    with_bar(self.state.last_height),
                ),
                anvil_gpui::gpui::size(crate::settings_model::WIDTH, with_bar(300.0)),
                Some(anvil_gpui::gpui::size(
                    crate::settings_model::WIDTH,
                    with_bar(720.0),
                )),
            );
        }
        cx.notify();
    }

    pub(crate) fn return_to_picker(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(slot) = self.root_slot.borrow().clone() {
            let _ = slot.update(cx, |root, cx| root.back_to_picker(&self.state, window, cx));
        }
    }

    /// В этой версии Anvil стрелку обрабатывают и пункт, и его панель:
    /// второй обработчик снова выбирает край. Один переход до всплытия.
    pub(crate) fn capture_menu_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(key) = menu_key(&event.keystroke.key) else {
            return;
        };
        let (items, scroll, enabled) =
            if let Some((&id, ctl)) = self.selects.iter().find(|(_, ctl)| ctl.state.is_open()) {
                if key == MenuKey::Close {
                    self.close_select(id, window, cx);
                    cx.stop_propagation();
                    return;
                }
                (&ctl.items, ctl.state.scroll_handle(), ctl.enabled.clone())
            } else if self.row_menu_state.is_open()
                && let Some(target) = &self.row_menu_target
            {
                if key == MenuKey::Close {
                    self.close_row_menu(window, cx);
                    cx.stop_propagation();
                    return;
                }
                let (entries, _) = self.row_menu_entries(target);
                let enabled = entries
                    .iter()
                    .enumerate()
                    .filter_map(|(i, e)| e.is_enabled().then_some(i))
                    .collect();
                (
                    &self.row_menu_items,
                    self.row_menu_state.scroll_handle(),
                    enabled,
                )
            } else {
                return;
            };
        let current = items.iter().position(|h| h.is_focused(window));
        if let Some(index) = menu_target(&enabled, current, key)
            && let Some(handle) = items.get(index)
        {
            // В колонке Anvil перед каждым следующим пунктом есть зазор.
            scroll.scroll_to_item(index * 2);
            handle.focus(window, cx);
        }
        cx.stop_propagation();
    }

    pub(crate) fn on_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.any_dialog_open()
            || self.row_menu_state.is_visible()
            || self.selects.values().any(|ctl| ctl.state.is_open())
        {
            return;
        }
        if !self.state.clipboard_capture {
            if self.from_picker && event.keystroke.key == "escape" {
                self.return_to_picker(window, cx);
                cx.stop_propagation();
            }
            return;
        }
        let ks = &event.keystroke;
        let decision = capture_decision_gpui(
            &ks.key,
            ks.modifiers.control,
            ks.modifiers.alt,
            ks.modifiers.shift,
        );
        match decision {
            CaptureDecision::Recorded(hotkey) => {
                self.state.clipboard_hotkey = Some(hotkey);
                self.state.clipboard_capture = false;
                self.state.clipboard_result = None;
                self.state.config.clipboard_hotkey = Some(hotkey.display());
                self.state.save();
                cx.notify();
            }
            CaptureDecision::Invalid => {
                self.state.clipboard_result = Some(Err(text(
                    self.state.lang,
                    "Нужно сочетание с Ctrl, Alt или Shift и буквой, цифрой или F1–F12",
                )
                .to_string()));
                cx.notify();
            }
            CaptureDecision::Cancelled => {
                self.state.clipboard_capture = false;
                cx.notify();
            }
        }
        cx.stop_propagation();
    }

    fn font_role(size: f32) -> TextRole {
        TextRole::new(size)
    }
}

pub(crate) fn new_rule_editor() -> RuleEditor {
    RuleEditor {
        pattern: String::new(),
        source_exe: String::new(),
        choice: 0,
        profile_choice: 0,
        container_choice: 0,
        action: RuleAction::Open,
        app_window: false,
        target_kind: 0,
        protocol_custom: String::new(),
        rewrite_find: String::new(),
        rewrite_replace: String::new(),
        rewrite_test: "https://example.com/old".to_string(),
        last_target_kind: 0,
        last_browser: String::new(),
        editing: None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DialogKind {
    None,
    BrowserEditor,
    RuleEditor,
    DeleteBrowser,
    DeleteRule,
    ImportConfirm,
    ResetConfirm,
    ClearJournalConfirm,
    About,
    Help,
}

impl DialogKind {
    pub(crate) fn parse(value: Option<&str>) -> DialogKind {
        match value {
            Some("browser-editor") => DialogKind::BrowserEditor,
            Some("rule-editor") => DialogKind::RuleEditor,
            Some("delete-browser") => DialogKind::DeleteBrowser,
            Some("delete-rule") => DialogKind::DeleteRule,
            Some("import-confirm") => DialogKind::ImportConfirm,
            Some("reset-confirm") => DialogKind::ResetConfirm,
            Some("clear-journal-confirm") => DialogKind::ClearJournalConfirm,
            Some("about") => DialogKind::About,
            Some("help") => DialogKind::Help,
            _ => DialogKind::None,
        }
    }
}

#[cfg(test)]
mod menu_tests {
    use super::*;

    #[test]
    fn menu_step_skips_disabled_and_separator_and_wraps() {
        let enabled = [0, 2, 4];
        assert_eq!(menu_target(&enabled, Some(0), MenuKey::Next), Some(2));
        assert_eq!(menu_target(&enabled, Some(0), MenuKey::Prev), Some(4));
        assert_eq!(menu_target(&enabled, Some(4), MenuKey::Next), Some(0));
        assert_eq!(menu_target(&enabled, None, MenuKey::Last), Some(4));
        assert_eq!(menu_target(&[], None, MenuKey::Next), None);
    }
}
