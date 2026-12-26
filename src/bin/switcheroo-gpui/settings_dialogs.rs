//! Диалоги настроек (редакторы, подтверждения, «О программе») и корневой
//! рендер экрана настроек.

#![allow(dead_code)]

use std::sync::OnceLock;

use anvil_gpui::bootstrap::current_palette;
use anvil_gpui::controls::{ErrorLine, EvenTabOption, EvenTabs, WarningLine};
use anvil_gpui::gpui::prelude::*;
use anvil_gpui::gpui::{Context, Div, ElementId, Hsla, Pixels, Window, div, img, px};
use anvil_gpui::icons::Icon;
use anvil_gpui::menu::{Menu, MenuAlign, MenuScrim, menu_width};
use anvil_gpui::palette::Palette;
use anvil_gpui::select::SelectOption;
use anvil_gpui::text::Note;
use anvil_gpui::toast::ToastLayer;
use anvil_gpui::typography::Role as TextRole;
use anvil_gpui::{Button, ConfirmDialog, Dialog};

use crate::browsers::normalize_exe;
use crate::config::LangCfg;
use crate::rules::{self, RuleAction, classify};
use crate::settings_data::{
    BrowserEditorError, DataConfirm, DeleteKind, MISSING_CHOICE, StagePreview,
    editor_stage_preview, fill1, stage_error_label, text,
};
use crate::settings_view::SettingsView;

fn color_of(color: anvil_gpui::gpui::Rgba) -> Hsla {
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

fn program_icon() -> Option<anvil_gpui::rows_ext::RasterIcon> {
    static ICON: OnceLock<Option<anvil_gpui::rows_ext::RasterIcon>> = OnceLock::new();
    ICON.get_or_init(|| {
        let img =
            image::load_from_memory(include_bytes!("../../../assets/icon/icon-512.png")).ok()?;
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        let raw = rgba.into_raw();
        anvil_gpui::rows_ext::RasterIcon::from_rgba(w, h, &raw)
    })
    .clone()
}

impl SettingsView {
    fn field_label(&self, palette: Palette, s: &str) -> Div {
        let zoom = self.zoom;
        div()
            .font(TextRole::semibold(12.0).font())
            .text_size(zp(zoom, 12.0))
            .text_color(color_of(palette.weak))
            .child(s.to_string())
    }

    fn note(&self, palette: Palette, s: String) -> Div {
        div().child(Note::decorative(palette, s))
    }

    pub(crate) fn render_browser_dialog(
        &mut self,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Dialog> {
        if !(self.show_browser_dialog || self.browser_dialog_state.is_open()) {
            return None;
        }
        let lang = self.state.lang;
        let zoom = self.zoom;
        let editor = self.state.browser_editor.clone()?;
        let error = self.state.validate_browser_editor(&editor);
        let path_missing = error.is_none() && !crate::config::command_path_exists(&editor.command);
        let (name_input, command_input, args_input) = {
            let i = self.browser_inputs.as_ref()?;
            (i.name.clone(), i.command.clone(), i.args.clone())
        };
        // Синхронизация рамки ошибки поля команды.
        command_input.update(cx, |input, cx| input.set_error(error.is_some(), cx));
        let title = if editor.editing.is_some() {
            text(lang, "Изменить браузер").to_string()
        } else {
            text(lang, "Добавить браузер…").to_string()
        };
        let primary_label = text(
            lang,
            if editor.editing.is_some() {
                "Сохранить"
            } else {
                "Добавить"
            },
        )
        .to_string();
        let name_focus = name_input.read(cx).focus_handle();
        let command_focus = command_input.read(cx).focus_handle();
        let args_focus = args_input.read(cx).focus_handle();
        let panel_focus = self.focus_for("browser-dialog-panel", cx);
        let close_focus = self.focus_for("browser-dialog-close", cx);
        let cancel_focus = self.focus_for("browser-dialog-cancel", cx);
        let save_focus = self.focus_for("browser-dialog-save", cx);
        let browse_btn = self.text_btn(
            palette,
            "browser-editor-browse",
            ElementId::from("browser-editor-browse"),
            text(lang, "Обзор…").to_string(),
            false,
            self.state.demo,
            cx,
            |this, window, cx| {
                let cur = this
                    .state
                    .browser_editor
                    .as_ref()
                    .map(|e| e.command.clone())
                    .unwrap_or_default();
                if let Some(picked) =
                    crate::browsers::pick_executable(text(this.state.lang, "Обзор…"), &cur)
                    && let Some(inputs) = &this.browser_inputs
                {
                    let command = inputs.command.clone();
                    window.defer(cx, move |window, cx| {
                        command.update(cx, |input, cx| input.set_value(&picked, window, cx));
                    });
                }
                cx.notify();
            },
        );
        let body = div()
            .w(zp(zoom, 350.0))
            .flex()
            .flex_col()
            .child(self.field_label(palette, text(lang, "Имя")))
            .child(
                div()
                    .mt(zp(zoom, 4.0))
                    .h(zp(zoom, 30.0))
                    .child(name_input.clone()),
            )
            .child(div().h(zp(zoom, 8.0)).flex_none())
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(self.field_label(palette, text(lang, "Команда")))
                    .child(browse_btn),
            )
            .child(
                div()
                    .mt(zp(zoom, 4.0))
                    .h(zp(zoom, 30.0))
                    .child(command_input.clone()),
            );
        let body = match error {
            Some(BrowserEditorError::EmptyCommand) => body.child(div().mt(zp(zoom, 4.0)).child(
                ErrorLine::new(palette, "err-1", text(lang, "Укажите команду")),
            )),
            Some(BrowserEditorError::Duplicate) => body.child(div().mt(zp(zoom, 4.0)).child(
                ErrorLine::new(palette, "err-2", text(lang, "Такая запись уже есть")),
            )),
            None if path_missing => body.child(div().mt(zp(zoom, 4.0)).child(WarningLine::new(
                palette,
                "err-3",
                text(lang, "Путь не найден"),
            ))),
            None => body.child(div().h(zp(zoom, 18.0)).flex_none()),
        };
        let cancel_btn = Button::secondary_at(
            palette,
            ElementId::from("browser-editor-cancel"),
            text(lang, "Отмена").to_string(),
        )
        .label(text(lang, "Отмена"))
        .focus(cancel_focus.clone())
        .on_click(cx, |this, window, cx| {
            this.browser_dialog_state.complete(window, cx);
            this.close_browser_dialog();
            cx.notify();
        });
        let save_btn = Button::primary_at(
            palette,
            ElementId::from("browser-editor-save"),
            primary_label.clone(),
        )
        .label(primary_label)
        .focus(save_focus.clone())
        .disabled(error.is_some())
        .on_click(cx, |this, window, cx| {
            if let Some(ed) = this.state.browser_editor.clone() {
                this.state.save_browser_editor(&ed);
            }
            this.browser_dialog_state.complete(window, cx);
            this.close_browser_dialog();
            cx.notify();
        });
        let fields = body
            .child(div().h(zp(zoom, 8.0)).flex_none())
            .child(self.field_label(palette, text(lang, "Аргументы")))
            .child(
                div()
                    .mt(zp(zoom, 4.0))
                    .h(zp(zoom, 30.0))
                    .child(args_input.clone()),
            )
            .child(
                div().mt(zp(zoom, 4.0)).child(
                    self.note(
                        palette,
                        text(
                            lang,
                            "%1 подставит ссылку; без него ссылка добавится последним аргументом.",
                        )
                        .to_string(),
                    ),
                ),
            );
        // Диалог живёт в содержимом под клиентской шапкой: высота окна
        // для прокрутки — без неё, иначе диалог выше контента на шапку.
        let vh = f32::from(window.viewport_size().height) - crate::model::TITLEBAR_H * zoom;
        let scroll_h = (vh - 157.0 * zoom).clamp(140.0 * zoom, 264.0 * zoom);
        let body = div()
            .w(zp(zoom, 350.0))
            .flex()
            .flex_col()
            .child(
                div()
                    .id(ElementId::from("browser-editor-scroll"))
                    .w_full()
                    .h(px(scroll_h))
                    .flex_none()
                    .overflow_y_scroll()
                    .child(fields),
            )
            .child(div().h(zp(zoom, 12.0)).flex_none())
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap(zp(zoom, 8.0))
                    .child(cancel_btn)
                    .child(save_btn),
            );
        let mut cycle = vec![name_focus.clone()];
        if !self.state.demo {
            cycle.push(self.focus_for("browser-editor-browse", cx));
        }
        cycle.extend([command_focus, args_focus, cancel_focus]);
        if error.is_none() {
            cycle.push(save_focus);
        }
        Some(
            Dialog::at(
                palette,
                lang_kit(lang),
                ElementId::from("settings-browser-editor"),
                title.clone(),
                crate::settings_model::DIALOG_CONTENT_W * zoom + 42.0,
            )
            .state(self.browser_dialog_state.clone())
            .title(title)
            .focus(panel_focus)
            .focus_close(close_focus)
            .focus_cycle(cycle)
            .initial_focus(name_focus)
            .child(body)
            .on_close(cx, |this, _w, cx| {
                this.close_browser_dialog();
                cx.notify();
            }),
        )
    }

    pub(crate) fn render_rule_dialog(
        &mut self,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Dialog> {
        if !(self.show_rule_dialog || self.rule_dialog_state.is_open()) {
            return None;
        }
        let lang = self.state.lang;
        let zoom = self.zoom;
        let editor = self.state.rule_editor.clone()?;
        let (
            pattern_input,
            source_input,
            protocol_input,
            rewrite_find_input,
            rewrite_replace_input,
            rewrite_test_input,
        ) = {
            let i = self.rule_inputs.as_ref()?;
            (
                i.pattern.clone(),
                i.source.clone(),
                i.protocol.clone(),
                i.rewrite_find.clone(),
                i.rewrite_replace.clone(),
                i.rewrite_test.clone(),
            )
        };
        let parsed = classify(&editor.pattern);
        let protocol_mode = editor.target_kind > 0;
        let protocol_valid = !protocol_mode
            || crate::url_rewrite::validate_protocol_prefix(&editor.protocol_custom).is_ok();
        let stage_active = editor.action != RuleAction::DoNothing
            && (protocol_mode
                || !editor.rewrite_find.is_empty()
                || !editor.rewrite_replace.is_empty());
        let rewrite_problem = stage_active
            && ((!editor.rewrite_find.is_empty()
                && crate::url_rewrite::validate_rewrite(&crate::url_rewrite::Rewrite {
                    find: editor.rewrite_find.clone(),
                    replace: editor.rewrite_replace.clone(),
                })
                .is_err())
                || (editor.rewrite_find.is_empty() && !editor.rewrite_replace.is_empty()));
        let save_problem: Option<&'static str> = if (editor.target_kind == 0
            || editor.action == RuleAction::DoNothing)
            && editor.choice == 0
        {
            Some("Укажите браузер")
        } else if protocol_mode && !protocol_valid {
            Some("Некорректный протокол")
        } else if rewrite_problem {
            Some("Некорректная замена")
        } else {
            None
        };
        let selected_norm = if editor.choice > 0 {
            self.state
                .rows
                .get(editor.choice - 1)
                .map(|r| normalize_exe(&r.browser.exe))
                .unwrap_or_default()
        } else {
            String::new()
        };
        let disc = self.state.discovered.get(&selected_norm).cloned();
        let app_supported = editor.choice > 0
            && self.state.rows.get(editor.choice - 1).is_some_and(|row| {
                crate::profiles::app_window_supported(&row.browser.exe, row.custom)
            });
        let container_profile_id: Option<String> = if editor.profile_choice > 0 {
            disc.as_ref()
                .and_then(|d| d.profiles.get(editor.profile_choice - 1))
                .map(|pr| pr.id.clone())
        } else {
            disc.as_ref().and_then(|d| d.single_profile.clone())
        };
        let draft = self.state.draft_rule(&editor);
        let candidate_source = crate::source_app::clean_source_exe(&editor.source_exe);
        let duplicate = parsed.as_ref().ok().is_some_and(|pattern| {
            crate::rules::find_duplicate_rule(
                &self.state.config.rules,
                editor.editing,
                pattern,
                draft.as_ref().and_then(|rule| rule.profile.as_ref()),
                candidate_source.as_deref(),
            )
            .is_some()
        });
        pattern_input.update(cx, |input, cx| {
            input.set_error(parsed.is_err() || duplicate, cx)
        });
        protocol_input.update(cx, |input, cx| {
            input.set_error(protocol_mode && !protocol_valid, cx)
        });
        let title = if editor.editing.is_some() {
            text(lang, "Изменить правило").to_string()
        } else {
            text(lang, "Добавить правило…").to_string()
        };
        let primary_label = text(
            lang,
            if editor.editing.is_some() {
                "Сохранить"
            } else {
                "Добавить"
            },
        )
        .to_string();

        let pattern_focus = pattern_input.read(cx).focus_handle();
        let mut main_focus = vec![pattern_focus.clone()];
        let section = || {
            div()
                .w(zp(zoom, crate::settings_model::DIALOG_CONTENT_W))
                .flex_none()
                .flex()
                .flex_col()
        };
        let mut body = section();
        body = body.child(self.field_label(palette, text(lang, "Шаблон")));
        body = body.child(
            div()
                .mt(zp(zoom, 4.0))
                .h(zp(zoom, 30.0))
                .child(pattern_input.clone()),
        );
        body = body.child(div().mt(zp(zoom, 4.0)));
        match &parsed {
            Err(rules::PatternError::Empty) => {
                body = body.child(ErrorLine::new(
                    palette,
                    "err-4",
                    text(lang, "Укажите шаблон"),
                ));
            }
            Err(rules::PatternError::Invalid) => {
                body = body.child(ErrorLine::new(
                    palette,
                    "err-5",
                    text(lang, "Некорректный шаблон"),
                ));
            }
            Ok(_) if duplicate => {
                body = body.child(ErrorLine::new(
                    palette,
                    "err-6",
                    text(lang, "Такая запись уже есть"),
                ));
            }
            Ok(pattern) => {
                let mut label = match rules::hint(pattern) {
                    rules::Hint::ExactHost => text(lang, "Только этот хост").to_string(),
                    rules::Hint::DomainAllSubdomains => {
                        text(lang, "Домен и все поддомены").to_string()
                    }
                    rules::Hint::Zone(suffix) => {
                        fill1(text(lang, "Любой хост в зоне .{}"), &suffix)
                    }
                    rules::Hint::MaskHost => text(lang, "Маска хоста").to_string(),
                };
                if let Some(port) = pattern.port() {
                    label.push_str(&format!(" · {}", fill1(text(lang, "порт {}"), port)));
                }
                if let Some(path) = pattern.path() {
                    label.push_str(&format!(" · {}", fill1(text(lang, "путь {}"), path)));
                }
                body = body.child(self.note(palette, label));
            }
        }
        body = body.child(div().h(zp(zoom, 8.0)).flex_none());
        let browse_source = self.text_btn(
            palette,
            "rule-editor-browse-source",
            ElementId::from("rule-editor-browse-source"),
            text(lang, "Обзор…").to_string(),
            false,
            self.state.demo,
            cx,
            |this, _w, cx| {
                let cur = this
                    .state
                    .rule_editor
                    .as_ref()
                    .map(|e| e.source_exe.clone())
                    .unwrap_or_default();
                if let Some(picked) =
                    crate::browsers::pick_executable(text(this.state.lang, "Обзор…"), &cur)
                {
                    if let Some(e) = &mut this.state.rule_editor {
                        e.source_exe = picked.clone();
                    }
                    if let Some(inputs) = &this.rule_inputs {
                        // Отложенно — см. комментарий у цели правила: on_change
                        // поля снова зовёт update этого вида, вложенный запрещён.
                        let source_input = inputs.source.clone();
                        _w.defer(cx, move |window, cx| {
                            source_input
                                .update(cx, |input, cx| input.set_value(&picked, window, cx));
                        });
                    }
                }
                cx.notify();
            },
        );
        let source_fields = section().pt(zp(zoom, 8.0)).child(
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(self.field_label(palette, text(lang, "Приложение-источник")))
                .child(browse_source),
        );
        let source_fields = source_fields.child(
            div()
                .mt(zp(zoom, 4.0))
                .h(zp(zoom, 30.0))
                .child(source_input.clone()),
        );
        let source_note = match crate::source_app::clean_source_exe(&editor.source_exe) {
            None => text(lang, "Любое приложение").to_string(),
            Some(source) => {
                let file = source.rsplit('\\').next().unwrap_or(source.as_str());
                fill1(text(lang, "Только из приложения {}"), file)
            }
        };
        let source_fields = source_fields.child(
            div()
                .mt(zp(zoom, 4.0))
                .child(self.note(palette, source_note)),
        );

        // Цель.
        let target_options: Vec<SelectOption<usize>> = {
            let mut v = vec![SelectOption::new(0usize, text(lang, "Браузер").to_string())];
            for (i, preset) in crate::url_rewrite::PROTOCOL_PRESETS.iter().enumerate() {
                v.push(SelectOption::new(i + 1, preset.name.to_string()));
            }
            v.push(SelectOption::new(
                crate::url_rewrite::PROTOCOL_PRESETS.len() + 1,
                text(lang, "Свой протокол…").to_string(),
            ));
            v
        };
        let (proto_in, find_in, repl_in, test_in) = (
            protocol_input.clone(),
            rewrite_find_input.clone(),
            rewrite_replace_input.clone(),
            rewrite_test_input.clone(),
        );
        let target_sel = self.render_select(
            "rule-target",
            palette,
            text(lang, "Цель").to_string(),
            target_options,
            editor.target_kind,
            210.0,
            cx,
            move |this, v, window, cx| {
                let mut fill: Option<(String, String, String, String)> = None;
                if let Some(e) = &mut this.state.rule_editor {
                    e.target_kind = v;
                    if v != e.last_target_kind
                        && let Some(preset) = crate::url_rewrite::PROTOCOL_PRESETS
                            .get(v.wrapping_sub(1))
                            .filter(|_| v > 0)
                    {
                        e.protocol_custom = preset.prefix.to_string();
                        e.rewrite_find = preset.find.to_string();
                        e.rewrite_replace = preset.replace.to_string();
                        e.rewrite_test = preset.example.to_string();
                        fill = Some((
                            e.protocol_custom.clone(),
                            e.rewrite_find.clone(),
                            e.rewrite_replace.clone(),
                            e.rewrite_test.clone(),
                        ));
                    }
                    e.last_target_kind = v;
                }
                if let Some((proto, find, repl, test)) = fill {
                    // Поля обновляются отложенно: их on_change снова зовёт
                    // update этого же вида, а вложенный update вида GPUI
                    // запрещает (паника «already being updated»).
                    let (proto_in, find_in) = (proto_in.clone(), find_in.clone());
                    let (repl_in, test_in) = (repl_in.clone(), test_in.clone());
                    window.defer(cx, move |window, cx| {
                        proto_in.update(cx, |input, cx| input.set_value(&proto, window, cx));
                        find_in.update(cx, |input, cx| input.set_value(&find, window, cx));
                        repl_in.update(cx, |input, cx| input.set_value(&repl, window, cx));
                        test_in.update(cx, |input, cx| input.set_value(&test, window, cx));
                    });
                }
                cx.notify();
            },
        );
        body = body.child(self.setting_row(palette, text(lang, "Цель").to_string(), target_sel));
        main_focus.push(self.selects["rule-target"].focus.clone());
        if protocol_mode {
            main_focus.push(protocol_input.read(cx).focus_handle());
            body = body.child(
                div()
                    .mt(zp(zoom, 4.0))
                    .h(zp(zoom, 30.0))
                    .child(protocol_input.clone()),
            );
            body = body.child(div().mt(zp(zoom, 4.0)));
            if protocol_valid {
                body = body.child(self.note(
                    palette,
                    fill1(
                        text(lang, "Приложение по протоколу: {}"),
                        &editor.protocol_custom,
                    ),
                ));
            } else {
                body = body.child(ErrorLine::new(
                    palette,
                    "err-7",
                    text(lang, "Некорректный протокол"),
                ));
            }
        } else {
            let mut bopts = vec![SelectOption::new(
                0usize,
                text(lang, "Выберите браузер").to_string(),
            )];
            for (i, row) in self.state.rows.iter().enumerate() {
                bopts.push(SelectOption::new(i + 1, row.browser.name.clone()));
            }
            let bsel = self.render_select(
                "rule-browser",
                palette,
                text(lang, "Браузер").to_string(),
                bopts,
                editor.choice,
                210.0,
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
                    if let Some(e) = &mut this.state.rule_editor {
                        e.choice = v;
                        if e.last_browser != norm {
                            e.profile_choice = 0;
                            e.container_choice = 0;
                            e.last_browser = norm;
                        }
                    }
                    cx.notify();
                },
            );
            body = body.child(self.setting_row(palette, text(lang, "Браузер").to_string(), bsel));
            main_focus.push(self.selects["rule-browser"].focus.clone());
            let mut popts = vec![SelectOption::new(
                0usize,
                text(lang, "По умолчанию").to_string(),
            )];
            if let Some(d) = &disc {
                for (i, p) in d.profiles.iter().enumerate() {
                    popts.push(SelectOption::new(i + 1, p.name.clone()));
                }
            }
            if editor.profile_choice == MISSING_CHOICE {
                popts.push(SelectOption::new(
                    MISSING_CHOICE,
                    crate::data::text(lang, "Профиль не найден"),
                ));
            }
            if popts.len() > 1 {
                let psel = self.render_select(
                    "rule-profile",
                    palette,
                    text(lang, "Профиль").to_string(),
                    popts,
                    editor.profile_choice,
                    210.0,
                    cx,
                    |this, v, _w, cx| {
                        if let Some(e) = &mut this.state.rule_editor
                            && e.profile_choice != v
                        {
                            e.profile_choice = v;
                            e.container_choice = 0;
                        }
                        cx.notify();
                    },
                );
                body =
                    body.child(self.setting_row(palette, text(lang, "Профиль").to_string(), psel));
                main_focus.push(self.selects["rule-profile"].focus.clone());
            }
            let mut copts = vec![SelectOption::new(
                0usize,
                text(lang, "По умолчанию").to_string(),
            )];
            if let (Some(d), Some(pid)) = (&disc, &container_profile_id) {
                for (i, c) in d.containers_of(pid).iter().enumerate() {
                    copts.push(SelectOption::new(i + 1, c.name.clone()));
                }
            }
            if editor.container_choice == MISSING_CHOICE && editor.profile_choice != MISSING_CHOICE
            {
                copts.push(SelectOption::new(
                    MISSING_CHOICE,
                    crate::data::text(lang, "Контейнер не найден"),
                ));
            }
            if copts.len() > 1 {
                let csel = self.render_select(
                    "rule-container",
                    palette,
                    text(lang, "Контейнер").to_string(),
                    copts,
                    editor.container_choice,
                    210.0,
                    cx,
                    |this, v, _w, cx| {
                        if let Some(e) = &mut this.state.rule_editor {
                            e.container_choice = v;
                        }
                        cx.notify();
                    },
                );
                body = body.child(self.setting_row(
                    palette,
                    text(lang, "Контейнер").to_string(),
                    csel,
                ));
                main_focus.push(self.selects["rule-container"].focus.clone());
            }
        }
        let asel = self.render_select(
            "rule-action",
            palette,
            text(lang, "Действие").to_string(),
            vec![
                SelectOption::new(RuleAction::Open, text(lang, "Открыть сразу")),
                SelectOption::new(RuleAction::ShowPicker, text(lang, "Показать выбор")),
                SelectOption::new(RuleAction::DoNothing, text(lang, "Не открывать")),
            ],
            editor.action,
            210.0,
            cx,
            |this, v, _w, cx| {
                if let Some(e) = &mut this.state.rule_editor {
                    e.action = v;
                    if v == RuleAction::DoNothing {
                        e.app_window = false;
                    }
                }
                cx.notify();
            },
        );
        main_focus.push(self.selects["rule-action"].focus.clone());
        let targets =
            body.child(self.setting_row(palette, text(lang, "Действие").to_string(), asel));
        let mut body = section();
        let app_ok = app_supported && !protocol_mode && editor.action != RuleAction::DoNothing;
        let app_sw = self.switch_only(
            palette,
            "rule-editor-app-window",
            text(lang, "Открывать отдельным окном приложения").to_string(),
            editor.app_window && app_ok,
            app_ok,
            cx,
            |this, _w, cx| {
                if let Some(e) = &mut this.state.rule_editor {
                    e.app_window = !e.app_window;
                }
                cx.notify();
            },
        );
        // Ширина строки — как у полей диалога (350): `w_full` в flex-колонке
        // ширины от себя не даёт, и подпись переносилась по одной букве.
        body = body.child(
            div()
                .mt(zp(zoom, 8.0))
                .w(zp(zoom, 350.0))
                .flex()
                .flex_row()
                .items_center()
                .gap(zp(zoom, 8.0))
                .child(
                    self.txt(
                        palette,
                        TextRole::new(14.0),
                        14.0,
                        palette.text,
                        text(lang, "Открывать отдельным окном приложения"),
                    )
                    .w(zp(zoom, 300.0))
                    .min_w(zp(zoom, 0.0)),
                )
                .child(div().w(zp(zoom, 46.0)).flex_none().child(app_sw)),
        );
        body = body.child(div().mt(zp(zoom, 4.0)).child(self.note(palette, text(lang, "Без панелей браузера (--app=ссылка); профиль сохраняется. Только для Chrome, Chromium, Brave, Vivaldi и Edge.").to_string())));
        let app_fields = body;
        let mut body = section();
        // Этап.
        let stage_ok = editor.action != RuleAction::DoNothing;
        body = body.child(div().h(zp(zoom, 8.0)).flex_none());
        body = body.child(self.txt(
            palette,
            TextRole::new(14.0),
            14.0,
            if stage_ok {
                palette.text
            } else {
                palette.faint
            },
            text(lang, "Замена адреса после правила"),
        ));
        body = body.child(div().mt(zp(zoom, 4.0)).child(self.txt(
            palette,
            TextRole::new(14.0),
            14.0,
            palette.text,
            text(lang, "Найти"),
        )));
        body = body.child(
            div()
                .mt(zp(zoom, 4.0))
                .h(zp(zoom, 30.0))
                .child(rewrite_find_input.clone()),
        );
        body = body.child(div().mt(zp(zoom, 4.0)).child(self.txt(
            palette,
            TextRole::new(14.0),
            14.0,
            palette.text,
            text(lang, "На что заменить"),
        )));
        body = body.child(
            div()
                .mt(zp(zoom, 4.0))
                .h(zp(zoom, 30.0))
                .child(rewrite_replace_input.clone()),
        );
        body = body.child(div().mt(zp(zoom, 4.0)).child(self.note(palette, text(lang, "Заменяются все вхождения текста в адресе. Регулярные выражения не поддерживаются.").to_string())));
        let rewrite_fields = body;
        let mut body = section().child(div().mt(zp(zoom, 8.0)).child(self.txt(
            palette,
            TextRole::new(14.0),
            14.0,
            palette.text,
            text(lang, "Проверка замены"),
        )));
        body = body.child(
            div()
                .mt(zp(zoom, 4.0))
                .h(zp(zoom, 30.0))
                .child(rewrite_test_input.clone()),
        );
        let preview = editor_stage_preview(
            &editor.rewrite_test,
            editor.action,
            protocol_mode.then_some(editor.protocol_custom.as_str()),
            &editor.rewrite_find,
            &editor.rewrite_replace,
        );
        body = body.child(div().mt(zp(zoom, 4.0)));
        match preview {
            StagePreview::Off => {
                body = body.child(div().h(zp(zoom, 17.0)).flex_none());
            }
            StagePreview::Ready(url) => {
                body = body.child(self.note(palette, fill1(text(lang, "Результат: {}"), &url)));
            }
            StagePreview::NotFound => {
                body = body.child(ErrorLine::new(
                    palette,
                    "err-8",
                    fill1(text(lang, "«{}» не найдено в адресе"), &editor.rewrite_find),
                ));
            }
            StagePreview::Invalid(reason) => {
                body = body.child(ErrorLine::new(
                    palette,
                    "err-9",
                    fill1(
                        text(lang, "Замена не сработала: {}"),
                        &stage_error_label(lang, reason),
                    ),
                ));
            }
        }
        let enabled = parsed.is_ok() && save_problem.is_none() && !duplicate && draft.is_some();
        let cancel_focus = self.focus_for("rule-editor-cancel", cx);
        let save_focus = self.focus_for("rule-editor-save", cx);
        let panel_focus = self.focus_for("rule-editor-panel", cx);
        let close_focus = self.focus_for("rule-editor-close", cx);
        let cancel_btn = Button::secondary_at(
            palette,
            ElementId::from("rule-editor-cancel"),
            text(lang, "Отмена").to_string(),
        )
        .label(text(lang, "Отмена"))
        .focus(cancel_focus.clone())
        .on_click(cx, |this, window, cx| {
            this.rule_dialog_state.complete(window, cx);
            this.close_rule_dialog();
            cx.notify();
        });
        let save_btn = Button::primary_at(
            palette,
            ElementId::from("rule-editor-save"),
            primary_label.clone(),
        )
        .label(primary_label)
        .focus(save_focus.clone())
        .disabled(!enabled)
        .on_click(cx, |this, window, cx| {
            if let Some(ed) = this.state.rule_editor.clone() {
                this.state.save_rule_editor(&ed);
            }
            this.rule_dialog_state.complete(window, cx);
            this.close_rule_dialog();
            cx.notify();
        });
        let vh = f32::from(window.viewport_size().height) - crate::model::TITLEBAR_H * zoom;
        let scroll_h = (vh - 214.0 * zoom).max(150.0 * zoom);
        let mut footer = div().w_full().flex().flex_col();
        footer = footer.child(div().h(zp(zoom, 4.0)).flex_none());
        if let Some(problem) = save_problem {
            footer = footer.child(ErrorLine::new(palette, "err-10", text(lang, problem)));
        } else if let Some(rule) = &draft {
            let (action, target) = self.state.rule_summary(rule);
            let caption = match target {
                Some(label) => format!("{action} → {label}"),
                None => action.to_string(),
            };
            let summary = self
                .txt(
                    palette,
                    TextRole::semibold(13.0),
                    13.0,
                    palette.accent_text,
                    caption.clone(),
                )
                .id(ElementId::from("rule-draft"))
                .role(anvil_gpui::gpui::Role::Label)
                .aria_label(caption.clone())
                .w_full()
                .line_height(zp(zoom, 18.0))
                .truncate();
            footer = footer.child(crate::view::attach_tooltip(summary, caption, palette));
        } else {
            footer = footer.child(div().h(zp(zoom, 18.0)).flex_none());
        }
        footer = footer.child(div().h(zp(zoom, 12.0)).flex_none());
        footer = footer.child(
            div()
                .w_full()
                .flex()
                .flex_row()
                .justify_end()
                .gap(zp(zoom, 8.0))
                .child(cancel_btn)
                .child(save_btn),
        );
        // Ловушка Tab диалога пропускает клавиши только к перечисленным
        // контролам. Секции формы и остановки фокуса идут в одном порядке.
        let mut source_focus = Vec::new();
        if !self.state.demo {
            source_focus.push(self.focus_for("rule-editor-browse-source", cx));
        }
        source_focus.push(source_input.read(cx).focus_handle());
        let app_focus = app_ok
            .then(|| self.focus_for("rule-editor-app-window", cx))
            .into_iter()
            .collect();
        let sections = [
            (targets, main_focus),
            (source_fields, source_focus),
            (app_fields, app_focus),
            (
                rewrite_fields,
                vec![
                    rewrite_find_input.read(cx).focus_handle(),
                    rewrite_replace_input.read(cx).focus_handle(),
                ],
            ),
            (body, vec![rewrite_test_input.read(cx).focus_handle()]),
        ];
        let inputs = self.rule_inputs.as_mut()?;
        let focused = window.focused(cx);
        let mut cycle = Vec::new();
        let mut fields = div()
            .id("rule-editor-scroll")
            .w_full()
            .h(px(scroll_h))
            .flex_none()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .track_scroll(&inputs.scroll);
        for (idx, (fields_group, handles)) in sections.into_iter().enumerate() {
            if inputs.last_focus != focused && focused.as_ref().is_some_and(|f| handles.contains(f))
            {
                inputs.scroll.scroll_to_item(idx);
            }
            cycle.extend(handles);
            fields = fields.child(fields_group);
        }
        inputs.last_focus = focused;
        // Открытый список сам удерживает фокус. Пока он открыт, Esc и Tab
        // должны закрывать только список, сохраняя черновик редактора.
        if self.selects.values().any(|ctl| ctl.state.is_open()) {
            inputs.key_guard = None;
        } else if inputs.key_guard.is_none() {
            inputs.key_guard = Some(anvil_gpui::install_key_guard(
                self.rule_dialog_state.clone(),
                cx,
            ));
        }
        cycle.push(cancel_focus);
        if enabled {
            cycle.push(save_focus);
        }
        let body = section().child(fields).child(footer);
        Some(
            Dialog::at(
                palette,
                lang_kit(lang),
                ElementId::from("settings-rule-editor"),
                title.clone(),
                crate::settings_model::DIALOG_CONTENT_W * zoom + 42.0,
            )
            .state(self.rule_dialog_state.clone())
            .title(title)
            .focus(panel_focus)
            .focus_close(close_focus)
            .focus_cycle(cycle)
            .initial_focus(pattern_focus)
            .child(body)
            .on_close(cx, |this, _w, cx| {
                this.close_rule_dialog();
                cx.notify();
            }),
        )
    }

    pub(crate) fn render_delete_dialog_confirm(
        &mut self,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<ConfirmDialog> {
        let kind = self.state.delete_confirm.clone()?;
        let lang = self.state.lang;
        let zoom = self.zoom;
        let (heading, lines): (String, Vec<String>) = match &kind {
            DeleteKind::Browser {
                name, exe, custom, ..
            } => {
                let note = if *custom {
                    text(
                        lang,
                        "Запись будет удалена из списка. Найденные браузеры не затрагиваются.",
                    )
                    .to_string()
                } else {
                    text(lang, "Браузер будет скрыт из списка до обновления списка.").to_string()
                };
                (
                    fill1(text(lang, "Удалить браузер «{}»?"), name),
                    vec![exe.clone(), note],
                )
            }
            DeleteKind::Rule { pattern, .. } => (
                fill1(text(lang, "Удалить правило «{}»?"), pattern),
                vec![
                    text(
                        lang,
                        "При следующем открытии ссылки это правило не будет учитываться.",
                    )
                    .to_string(),
                ],
            ),
            DeleteKind::FileRule { folder, .. } => (
                fill1(text(lang, "Удалить правило «{}»?"), folder),
                vec![
                    text(
                        lang,
                        "Правило перестанет открывать файлы из этой папки сразу в браузере.",
                    )
                    .to_string(),
                ],
            ),
        };
        let _ = window;
        Some(
            ConfirmDialog::at(
                palette,
                lang_kit(lang),
                ElementId::from("settings-delete-confirm"),
                heading.clone(),
                text(lang, "Удалить").to_string(),
                true,
            )
            .state(self.delete_dialog_state.clone())
            .title(heading)
            .width(380.0 * zoom)
            .lines(lines)
            .focus_close(self.focus_for("delete-close", cx))
            .focus_cancel(self.focus_for("delete-cancel", cx))
            .focus_confirm(self.focus_for("delete-confirm-btn", cx))
            .on_confirm(cx, |this, _w, cx| {
                if let Some(k) = this.state.delete_confirm.take() {
                    this.state.confirm_delete(k);
                }
                cx.notify();
            })
            .on_cancel(cx, |this, _w, cx| {
                this.state.delete_confirm = None;
                cx.notify();
            })
            .on_close(cx, |this, _w, cx| {
                this.state.delete_confirm = None;
                cx.notify();
            }),
        )
    }

    pub(crate) fn render_data_dialog_confirm(
        &mut self,
        palette: Palette,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<ConfirmDialog> {
        let kind = self.state.data_confirm.clone()?;
        let lang = self.state.lang;
        let zoom = self.zoom;
        let (heading, primary, line) = match &kind {
            DataConfirm::Import { path } => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                (
                    text(lang, "Импорт настроек?").to_string(),
                    text(lang, "Импорт").to_string(),
                    fill1(
                        text(lang, "Текущие настройки будут заменены резервной копией {}"),
                        &name,
                    ),
                )
            }
            DataConfirm::Reset => (
                text(lang, "Сбросить настройки?").to_string(),
                text(lang, "Сбросить настройки").to_string(),
                text(
                    lang,
                    "Все настройки будут заменены значениями по умолчанию.",
                )
                .to_string(),
            ),
            DataConfirm::ClearJournal => (
                text(lang, "Очистить журнал?").to_string(),
                text(lang, "Очистить журнал").to_string(),
                text(
                    lang,
                    "Записи будут удалены из файла журнала; сами браузеры и запуски это не меняет.",
                )
                .to_string(),
            ),
        };
        Some(
            ConfirmDialog::at(
                palette,
                lang_kit(lang),
                ElementId::from("settings-data-confirm"),
                heading.clone(),
                primary,
                true,
            )
            .state(self.data_dialog_state.clone())
            .title(heading)
            .width(380.0 * zoom)
            .line(line)
            .focus_close(self.focus_for("data-close", cx))
            .focus_cancel(self.focus_for("data-cancel", cx))
            .focus_confirm(self.focus_for("data-confirm-btn", cx))
            .on_confirm(cx, |this, window, cx| {
                if let Some(k) = this.state.data_confirm.take() {
                    let zoom_changed = this.state.confirm_data(k);
                    if zoom_changed {
                        this.apply_appearance(window, cx);
                    }
                    this.toast_data_result(cx);
                }
                cx.notify();
            })
            .on_cancel(cx, |this, _w, cx| {
                this.state.data_confirm = None;
                cx.notify();
            })
            .on_close(cx, |this, _w, cx| {
                this.state.data_confirm = None;
                cx.notify();
            }),
        )
    }

    pub(crate) fn render_about_dialog(
        &mut self,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Option<Dialog> {
        if !(self.state.about_open || self.about_dialog_state.is_open()) {
            return None;
        }
        let lang = self.state.lang;
        let zoom = self.zoom;
        let tagline = text(
            lang,
            "Выбор браузера для Windows: какой браузер откроет ссылку",
        );
        let status = self
            .updater
            .as_ref()
            .and_then(|u| match u.state() {
                crate::updater::State::Available(update) => Some(format!(
                    "{} v{}",
                    text(lang, "Доступно обновление"),
                    update.version
                )),
                state => crate::updates_gpui::check_status_line(&state, lang == LangCfg::Ru),
            })
            .unwrap_or_else(|| match lang {
                LangCfg::Ru => "У вас актуальная версия.".to_string(),
                LangCfg::En => "You are up to date.".to_string(),
            });
        let status = status.as_str();
        let icon_el = match program_icon() {
            Some(icon) => match icon {
                anvil_gpui::rows_ext::RasterIcon::Render(im) => img(im)
                    .w(zp(zoom, 64.0))
                    .h(zp(zoom, 64.0))
                    .object_fit(anvil_gpui::gpui::ObjectFit::Contain)
                    .into_any_element(),
                anvil_gpui::rows_ext::RasterIcon::Encoded(im) => img(im)
                    .w(zp(zoom, 64.0))
                    .h(zp(zoom, 64.0))
                    .object_fit(anvil_gpui::gpui::ObjectFit::Contain)
                    .into_any_element(),
            },
            None => Icon::Window
                .element(zp(zoom, 48.0), color_of(palette.weak))
                .into_any_element(),
        };
        let close_focus = self.focus_for("about-close", cx);
        let body = div()
            .w(zp(zoom, 350.0))
            .flex()
            .flex_col()
            .items_center()
            .child(icon_el)
            .child(div().mt(zp(zoom, 12.0)).child(self.txt(
                palette,
                TextRole::semibold(18.0),
                18.0,
                palette.text,
                "Switcheroo",
            )))
            .child(div().mt(zp(zoom, 4.0)).child(self.txt(
                palette,
                TextRole::mono(12.5),
                12.5,
                palette.weak,
                env!("CARGO_PKG_VERSION"),
            )))
            .child(
                div()
                    .mt(zp(zoom, 8.0))
                    .child(self.note(palette, tagline.to_string())),
            )
            .child(
                div()
                    .mt(zp(zoom, 4.0))
                    .child(self.note(palette, status.to_string())),
            )
            .child(
                div().mt(zp(zoom, 16.0)).child(
                    Button::secondary_at(
                        palette,
                        ElementId::from("about-close-btn"),
                        text(lang, "Закрыть").to_string(),
                    )
                    .label(text(lang, "Закрыть"))
                    .focus(close_focus.clone())
                    .on_click(cx, |this, window, cx| {
                        this.about_dialog_state.complete(window, cx);
                        this.state.about_open = false;
                        cx.notify();
                    }),
                ),
            );
        Some(
            Dialog::at(
                palette,
                lang_kit(lang),
                ElementId::from("settings-about"),
                "Switcheroo",
                380.0 * zoom,
            )
            .state(self.about_dialog_state.clone())
            .title("Switcheroo")
            .hide_close(true)
            .focus(self.focus_for("about-panel", cx))
            .focus_cycle([close_focus.clone()])
            .initial_focus(close_focus)
            .child(body)
            .on_close(cx, |this, _w, cx| {
                this.state.about_open = false;
                cx.notify();
            }),
        )
    }

    pub(crate) fn render_help_dialog(
        &mut self,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Option<Dialog> {
        if !(self.show_help_dialog || self.help_dialog_state.is_open()) {
            return None;
        }
        let topic = self.state.help_topic.clone()?;
        let lang = self.state.lang;
        let zoom = self.zoom;
        let title = text(lang, topic.label_key).to_string();
        let close_focus = self.focus_for("help-dialog-close-btn", cx);
        let mut body = div().w(zp(zoom, 350.0)).flex().flex_col();
        for (i, note) in topic.notes.iter().enumerate() {
            body = body.child(
                div().mt(zp(zoom, if i == 0 { 0.0 } else { 8.0 })).child(
                    self.txt(
                        palette,
                        TextRole::new(14.0),
                        14.0,
                        palette.text,
                        text(lang, note).to_string(),
                    )
                    .w_full(),
                ),
            );
        }
        body = body.child(div().h(zp(zoom, 12.0)).flex_none()).child(
            div().w_full().flex().flex_row().justify_end().child(
                Button::secondary_at(
                    palette,
                    ElementId::from("help-dialog-close-btn"),
                    text(lang, "Закрыть").to_string(),
                )
                .label(text(lang, "Закрыть"))
                .focus(close_focus.clone())
                .on_click(cx, |this, window, cx| {
                    this.help_dialog_state.complete(window, cx);
                    this.close_help_dialog();
                    cx.notify();
                }),
            ),
        );
        Some(
            Dialog::at(
                palette,
                lang_kit(lang),
                ElementId::from("settings-help"),
                title.clone(),
                380.0 * zoom,
            )
            .state(self.help_dialog_state.clone())
            .title(title)
            .focus(self.focus_for("help-dialog-panel", cx))
            .focus_close(self.focus_for("help-dialog-close", cx))
            .focus_cycle([close_focus.clone()])
            .initial_focus(close_focus)
            .child(body)
            .on_close(cx, |this, _w, cx| {
                this.close_help_dialog();
                cx.notify();
            }),
        )
    }

    /// Обёртка ради замера: `on_children_prepainted` отдаёт границы
    /// единственного ребёнка после layout — его естественную высоту. Высота
    /// изменилась — перерисовываем, чтобы окно подогналось под содержимое.
    fn measured_wrap_for(
        &self,
        cell: std::rc::Rc<std::cell::Cell<f32>>,
        cx: &mut Context<Self>,
        child: impl IntoElement,
    ) -> Div {
        let weak = cx.entity().downgrade();
        div()
            .w_full()
            .on_children_prepainted(move |bounds, window, _app| {
                if let Some(first) = bounds.first() {
                    let h = f32::from(first.size.height);
                    if (h - cell.get()).abs() > 0.5 {
                        cell.set(h);
                        // Замер случился в конце кадра; подогнать окно под
                        // новую высоту — отдельным кадром (иначе resize внутри
                        // prepaint/без wake платформа его откладывала).
                        let weak = weak.clone();
                        window.on_next_frame(move |window, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                this.fit_window_height(window);
                                cx.notify();
                            });
                        });
                    }
                }
            })
            .child(child)
    }

    fn measured_wrap(&self, cx: &mut Context<Self>, child: impl IntoElement) -> Div {
        let cell = self.measured_content_h.clone();
        self.measured_wrap_for(cell, cx, child)
    }

    /// Открыт ли хоть один модальный диалог настроек (редакторы, подтверждения,
    /// «О программе», пояснение по ⓘ): при нём нижняя граница высоты окна 420,
    /// иначе короткие разделы обрезали бы диалог.
    pub(crate) fn any_dialog_open(&self) -> bool {
        self.show_browser_dialog
            || self.browser_dialog_state.is_open()
            || self.show_rule_dialog
            || self.rule_dialog_state.is_open()
            || self.state.delete_confirm.is_some()
            || self.state.data_confirm.is_some()
            || self.state.about_open
            || self.about_dialog_state.is_open()
            || self.show_help_dialog
            || self.help_dialog_state.is_open()
    }

    /// Подогнать высоту окна под текущее содержимое (верхняя часть окна +
    /// контент под прокруткой, поля 14+14) в пределах 300..720 без шапки;
    /// при открытом диалоге нижняя граница 420. Ручной ресайз не сбрасывается,
    /// пока эти высоты не изменились.
    fn fit_window_height(&mut self, window: &mut Window) {
        let zoom = self.zoom;
        let top_h = self.measured_top_h.get();
        let measured_h = self.measured_content_h.get();
        if top_h <= 1.0 || measured_h <= 1.0 {
            return;
        }
        let min_h = if self.any_dialog_open() {
            420.0
        } else {
            crate::config::WINDOW_MIN_HEIGHT
        };
        let content_base =
            ((top_h + measured_h) / zoom + 28.0).clamp(min_h, crate::config::WINDOW_MAX_HEIGHT);
        let changed = self
            .fit_applied_h
            .is_none_or(|prev| (prev - content_base).abs() > 0.5);
        if changed {
            self.fit_applied_h = Some(content_base);
            let full = crate::model::window_h_with_titlebar(content_base) * zoom;
            anvil_gpui::window::resize_window(
                window,
                anvil_gpui::gpui::size(px(crate::settings_model::WIDTH * zoom), px(full)),
            );
        }
    }
}

impl anvil_gpui::gpui::Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = current_palette(cx, window);
        let lang = self.state.lang;
        self.zoom = anvil_gpui::bootstrap::KitSettings::of(cx).zoom.factor();
        let zoom = self.zoom;
        // Открытие/закрытие диалога меняет нижнюю границу высоты окна
        // (420 с диалогом против 300 без): подгоняем следующим кадром.
        let dialog_open = self.any_dialog_open();
        if self.fit_dialog_open != Some(dialog_open) {
            self.fit_dialog_open = Some(dialog_open);
            cx.on_next_frame(window, |this, window, cx| {
                this.fit_window_height(window);
                cx.notify();
            });
        }
        let vh = f32::from(window.viewport_size().height);
        if vh > 0.0 {
            // Сохраняемая высота — по содержимому (как раньше с нативной
            // шапкой): без клиентской шапки, иначе каждый запуск
            // добавлял бы её заново и высота уезжала к потолку 720.
            self.state.last_height = vh / zoom - crate::model::TITLEBAR_H;
        }
        let lang_kit_v = lang_kit(lang);
        let header = {
            let mut row = div()
                .w_full()
                .h(zp(zoom, 30.0))
                .flex()
                .flex_row()
                .items_center()
                .gap(zp(zoom, 8.0));
            row = row
                .child(self.txt(
                    palette,
                    TextRole::semibold(18.0),
                    18.0,
                    palette.text,
                    "Switcheroo",
                ))
                .child(self.txt(
                    palette,
                    TextRole::mono(12.5),
                    12.5,
                    palette.weak,
                    concat!("v", env!("CARGO_PKG_VERSION")),
                ));
            if self.from_picker {
                row = row.child(div().flex_1()).child(
                    Button::ghost(palette, "settings-back", text(lang, "К выбору браузера"))
                        .focus(self.focus_back.clone())
                        .on_click(cx, |this, window, cx| this.return_to_picker(window, cx)),
                );
            }
            row
        };
        let tabs = EvenTabs::new(
            palette,
            "switcheroo-settings-tab",
            text(lang, "Настройки"),
            vec![
                EvenTabOption::new(text(lang, "Браузеры")),
                EvenTabOption::new(text(lang, "Правила")),
                EvenTabOption::new(text(lang, "Настройки")),
            ],
            self.state.tab,
        )
        .available_width(412.0 * zoom)
        .focus_handles(self.tab_handles.clone())
        .on_select(cx, |this, idx, _w, cx| {
            this.state.tab = idx;
            cx.notify();
        });
        let mut top = div()
            .w_full()
            .flex()
            .flex_col()
            .child(header)
            .child(div().h(zp(zoom, 6.0)).flex_none())
            .child(tabs)
            .child(div().h(zp(zoom, 12.0)).flex_none());
        // Баннер обновления — наверху окна, под вкладками, на всех вкладках:
        // доступное обновление видно сразу, а не в конце вкладки «Настройки».
        if let Some(banner) = self.update_banner(palette, cx) {
            top = top.child(banner).child(div().h(zp(zoom, 10.0)).flex_none());
        }
        if let Some(err) = self.state.save_error.clone() {
            top = top
                .child(ErrorLine::new(
                    palette,
                    "err-11",
                    text(lang, "Не удалось сохранить настройки"),
                ))
                .child(div().ml(zp(zoom, 19.0)).child(self.txt(
                    palette,
                    TextRole::mono(12.5),
                    12.5,
                    palette.danger,
                    err.clone(),
                )))
                .child(
                    Button::ghost_at(
                        palette,
                        ElementId::from("settings-retry-save"),
                        text(lang, "Повторить сохранение").to_string(),
                    )
                    .label(text(lang, "Повторить сохранение"))
                    .focus(self.focus_retry_save.clone())
                    .on_click(cx, |this, _w, cx| {
                        this.state.save();
                        cx.notify();
                    }),
                )
                .child(div().h(zp(zoom, 8.0)).flex_none());
        }
        let top_cell = self.measured_top_h.clone();
        let mut inner = div()
            .w_full()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .px(zp(zoom, 14.0))
            .pt(zp(zoom, 14.0))
            .pb(zp(zoom, 14.0))
            .child(self.measured_wrap_for(top_cell, cx, top));
        let split_content = match self.state.tab {
            1 => {
                let sections = self.render_rules_sections(palette, cx);
                let content = self.render_rules_tab(palette, cx);
                Some((sections, content))
            }
            2 => {
                let sections = self.render_program_sections(palette, cx);
                let content = self.render_program_tab(palette, window, cx);
                Some((sections, content))
            }
            _ => None,
        };
        if let Some((sections, tab_content)) = split_content {
            // Вкладки «Правила» и «Настройки»: короткий вертикальный список
            // разделов слева (не прокручивается), контент выбранного раздела
            // справа — у него своя прокрутка, чтобы список разделов оставался
            // на месте. Баннер обновления выше остаётся как есть.
            inner = inner.child(
                div()
                    .w_full()
                    .flex_1()
                    .min_h(px(0.0))
                    .flex()
                    .flex_row()
                    .gap(zp(zoom, 10.0))
                    .child(sections)
                    .child(
                        div()
                            .id(ElementId::from("settings-scroll"))
                            .flex_1()
                            .min_w(px(0.0))
                            .min_h(px(0.0))
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .child(self.measured_wrap(cx, tab_content)),
                    ),
            );
        } else {
            let tab_content = self.render_browsers_tab(palette, cx);
            inner = inner.child(
                div()
                    .id(ElementId::from("settings-scroll"))
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(self.measured_wrap(cx, tab_content)),
            );
        }
        let mut root = div()
            .id(ElementId::from("settings-root"))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(color_of(palette.bg))
            .capture_key_down(cx.listener(Self::capture_menu_key))
            .on_key_down(cx.listener(Self::on_key_down))
            .child(inner);
        // Scrim открытого Select (первый открытый). Панель списка в
        // интерактивной фазе перекрывает мышь (occlude в ките), поэтому
        // клик по пункту подложку не достигает; клик мимо — достигает.
        let open_select = self
            .selects
            .iter()
            .find(|(_, c)| c.state.is_open())
            .map(|(id, _)| *id);
        // Меню строки.
        if self.row_menu_state.is_open() {
            root = root.child(div().absolute().inset_0().occlude().child(
                MenuScrim::new("settings-row-menu-scrim").on_dismiss(cx, |this, window, cx| {
                    this.close_row_menu(window, cx);
                }),
            ));
        }
        if self.row_menu_state.is_visible()
            && let Some(target) = &self.row_menu_target
        {
            let lang2 = lang;
            let (entries, actions) = self.row_menu_entries(target);
            let trigger = self.row_trigger_focus.clone();
            let mut menu = Menu::new(
                palette,
                "settings-row-menu",
                text(lang2, "Ещё").to_string(),
                entries.clone(),
            )
            .open(self.row_menu_state.is_open())
            .closing(self.row_menu_state.is_closing())
            .generation(self.row_menu_state.generation())
            .anchor_bounds(self.row_menu_state.anchor())
            .align(MenuAlign::End)
            .width(menu_width(window, 170.0, &entries))
            .scroll_handle(self.row_menu_state.scroll_handle())
            .focus_handles(self.row_menu_items.clone())
            .container_focus(self.row_menu_container.clone());
            if let Some(trigger) = trigger {
                menu = menu.trigger_focus(trigger);
            }
            menu = menu
                .on_activate(cx, move |this, index, window, cx| {
                    let action = actions.get(index).cloned().flatten();
                    this.close_row_menu(window, cx);
                    if let Some(action) = action {
                        this.apply_row_action(action, window, cx);
                    }
                })
                .on_close(cx, |this, window, cx| {
                    this.close_row_menu(window, cx);
                });
            root = root.child(menu);
        }
        if let Some(d) = self.render_browser_dialog(palette, window, cx) {
            root = root.child(d);
        }
        if let Some(d) = self.render_rule_dialog(palette, window, cx) {
            root = root.child(d);
        }
        if let Some(d) = self.render_delete_dialog_confirm(palette, window, cx) {
            root = root.child(d);
        }
        if let Some(d) = self.render_data_dialog_confirm(palette, window, cx) {
            root = root.child(d);
        }
        if let Some(d) = self.render_about_dialog(palette, cx) {
            root = root.child(d);
        }
        if let Some(d) = self.render_help_dialog(palette, cx) {
            root = root.child(d);
        }
        if let Some(ctl_id) = open_select {
            root = root.child(div().absolute().inset_0().occlude().child(
                MenuScrim::new("settings-select-scrim").on_dismiss(cx, move |this, window, cx| {
                    this.dismiss_select(ctl_id, window, cx);
                }),
            ));
        }
        root = root.child(ToastLayer::new(palette, lang_kit_v, &self.toasts));
        root
    }
}
