//! UI-модуль окна выбора, адаптированный из присланного владельцем
//! `switcheroo_ui.rs` (оригинал под egui 0.31: карточки 65px, карточка
//! запоминания, шапка с доменом). Приведён к egui 0.36 проекта: цвета —
//! токены Palette + акцент chromium MAGENTA (синий из файла не используется),
//! иконки — настоящие текстуры exe (монограмма — только fallback без
//! текстуры), окно — нативные декорации ОС (фейковые «× □ —» и глобус
//! из оригинала выброшены).
//!
//! Модуль только рисует и возвращает действия мышиных событий; состояние,
//! клавиатура (стрелки/цифры/Esc/Ctrl+C/F1), поиск, MRU, плотность и зум
//! остаются у picker.rs единственным источником правды — второго
//! обработчика клавиш здесь нет by design.

use anvil_ui::theme::radius;
use anvil_ui::{Icon, Lang, Palette, Tone, widgets};
use eframe::egui::{
    self, Align, Align2, CornerRadius, CursorIcon, FontId, Layout, Margin, Rect, RichText, Sense,
    Stroke, StrokeKind, Vec2,
};

use crate::picker::text;

/// Действие мыши, возвращаемое модулем вызывающему picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UiAction {
    /// Клик по карточке — запустить выбор (picker: Confirm).
    Activate { index: usize },
    /// Клик по кнопке приватного запуска (picker: ConfirmPrivate).
    Private { index: usize },
    /// Клик по шеврону — раскрыть/свернуть группу (picker: ToggleExpand).
    ToggleExpand { index: usize },
    /// Правый клик по значку — папка браузера (picker: open_browser_folder).
    Folder { index: usize },
}

/// Кромка «спокойной поверхности»: середина между `border` и `border_strong` —
/// тот же тон, что у групп эталона настроек (#343439 в тёмной теме) — и потому
/// спокойнее отдельной рамки карточки, но заметнее простого разделителя.
pub(crate) fn surface_border(p: &Palette) -> egui::Color32 {
    p.border.lerp_to_gamma(p.border_strong, 0.5)
}

/// Плитка значка (слот браузера): тон группы без своей рамки. В HC палитре
/// `border == text`, сплошная плитка съела бы инициал — там остаётся `raised`.
pub(crate) fn tile_fill(p: &Palette) -> egui::Color32 {
    if p.border == p.text {
        p.raised
    } else {
        surface_border(p)
    }
}

/// Заливка и кромка групповой поверхности списка (эталон настроек: radius 10).
pub(crate) fn group_surface(ui: &egui::Ui, p: &Palette, rect: Rect) {
    ui.painter().rect(
        rect,
        CornerRadius::same(radius::CARD),
        p.card,
        Stroke::new(1.0, surface_border(p)),
        StrokeKind::Inside,
    );
}

/// Разделитель внутри группы: на всю ширину минус 14 с каждого края, 1 px.
pub(crate) fn inset_divider(ui: &egui::Ui, p: &Palette, x0: f32, x1: f32, y: f32) {
    ui.painter()
        .hline(x0..=x1, y, Stroke::new(1.0, surface_border(p)));
}

/// Разбить ссылку на хост и остаток пути (порт остаётся в хвосте, как раньше).
pub(crate) fn split_host_path(url: &str) -> (String, String) {
    let host = crate::rules::host_of(url);
    if host.is_empty() {
        return (url.to_string(), String::new());
    }
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    if rest.len() >= host.len() && rest[..host.len()].eq_ignore_ascii_case(&host) {
        let path = rest[host.len()..].to_string();
        // Одинокий слэш в конце домена не показываем: висячий разделитель.
        let path = if path == "/" { String::new() } else { path };
        (host, path)
    } else {
        (host, String::new())
    }
}

/// Шапка: слот favicon 16 (зарезервирован всегда — хост не прыгает при поздней
/// загрузке), вертикальный разделитель, домен semibold 25, путь моно faint 12,5
/// на той же строке. Глобус из оригинала не рисуется (функции не несёт).
pub(crate) fn header(ui: &mut egui::Ui, p: &Palette, url: &str) {
    let (host, path) = split_host_path(url);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let avail = ui.available_width() - 33.0;
        let (slot, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
        if let Some(tex) = crate::favicon::favicon_texture(ui.ctx(), url) {
            ui.painter().image(
                tex.id(),
                slot,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
        ui.add_space(6.0);
        let host_font = anvil_ui::semibold(25.0);
        let host_fit = crate::settings::fit_to_width(ui, &host, host_font.clone(), avail);
        let host_galley = ui
            .painter()
            .layout_no_wrap(host_fit.clone(), host_font.clone(), p.text);
        let host_w = host_galley.size().x;
        // Вертикальный разделитель между favicon и доменом (из оригинала).
        let line_x = ui.cursor().min.x + 0.5;
        let line_y0 = ui.cursor().top() + 2.0;
        let line_y1 = line_y0 + (host_galley.size().y - 4.0).max(12.0);
        ui.painter()
            .vline(line_x, line_y0..=line_y1, Stroke::new(1.0, p.border));
        ui.allocate_exact_size(Vec2::new(1.0, host_galley.size().y), Sense::hover());
        ui.add_space(10.0);
        ui.label(RichText::new(host_fit).font(host_font).color(p.text));
        if !path.is_empty() {
            let path_max = (avail - host_w - 6.0).max(0.0);
            if path_max >= 20.0 {
                ui.add_space(6.0);
                let fitted =
                    crate::settings::fit_to_width(ui, &path, FontId::monospace(12.5), path_max);
                ui.label(
                    RichText::new(fitted)
                        .font(FontId::monospace(12.5))
                        .color(p.weak),
                );
            }
        }
    });
}

/// Глаз с диагональю («приватно») по центру прямоугольника (набора eye-off нет).
fn paint_eye_off(ui: &egui::Ui, centre: egui::Pos2, size: f32, color: egui::Color32) {
    let (hw, hh) = (size / 2.0, size * 0.31);
    let mut pts: Vec<egui::Pos2> = Vec::with_capacity(25);
    for i in 0..=24 {
        let a = i as f32 / 24.0 * std::f32::consts::TAU;
        pts.push(egui::pos2(centre.x + a.cos() * hw, centre.y + a.sin() * hh));
    }
    let stroke = Stroke::new(1.5, color);
    ui.painter().add(egui::Shape::line_segment(
        [
            egui::pos2(centre.x - hw * 1.15, centre.y - hh * 1.45),
            egui::pos2(centre.x + hw * 1.15, centre.y + hh * 1.45),
        ],
        Stroke::new(1.6, color),
    ));
    pts.push(pts[0]);
    ui.painter().add(egui::Shape::line(pts, stroke));
    ui.painter().circle_filled(centre, size * 0.13, color);
}

/// Значок exe по центру слота в боксе с сохранением пропорций.
fn paint_icon_centred(ui: &egui::Ui, slot: Rect, tex: &egui::TextureHandle, max_box: f32) {
    let ts = tex.size();
    let ts = Vec2::new(ts[0] as f32, ts[1] as f32);
    let scale = (max_box / ts.x.max(1.0)).min(max_box / ts.y.max(1.0));
    let rect = Rect::from_center_size(slot.center(), ts * scale);
    ui.painter().image(
        tex.id(),
        rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE,
    );
}

/// Правый кластер строки аналитическими зонами от правого края: шеврон 30,
/// счётчик, бейдж, приватная кнопка (только браузер), подпись клавиши.
/// Возвращает правый край моно-колонки, левый край ближайшего видимого
/// элемента кластера (по нему обрезается имя — пустые зоны место больше не
/// занимают), клик шеврона и клик приватной кнопки.
#[allow(clippy::too_many_arguments)]
pub(crate) fn right_cluster(
    ui: &mut egui::Ui,
    p: &Palette,
    lang: Lang,
    row_rect: Rect,
    digit: Option<usize>,
    count: Option<usize>,
    badge: Option<(&str, Tone)>,
    chevron: Option<bool>,
    show_private: bool,
    row_idx: usize,
) -> (f32, f32, bool, bool) {
    use crate::picker::{
        BADGE_ZONE_W, CHEV_ZONE_W, COUNT_ZONE_W, KEY_LABEL_ZONE_W, PRIVATE_ZONE_W,
        SCROLLBAR_RESERVE,
    };
    let right = row_rect.right() - SCROLLBAR_RESERVE;
    // Подпись клавиши и колонки бейджа/счётчика/шеврона закреплены от правого
    // края (эталон: ровные колонки, спокойная строка). Приватная кнопка, когда
    // справа от неё нет ни бейджа, ни счётчика, ни шеврона, сама встаёт к
    // правому краю — строка без статуса не оставляет пустую плиту посередине;
    // с бейджем она остаётся в своей колонке перед ним.
    let after_key = CHEV_ZONE_W
        + 2.0
        + COUNT_ZONE_W
        + 6.0
        + BADGE_ZONE_W
        + 8.0
        + if show_private {
            PRIVATE_ZONE_W + 8.0
        } else {
            0.0
        };
    let digit_left = right - after_key - KEY_LABEL_ZONE_W;
    let digit_rect = Rect::from_min_size(
        egui::pos2(digit_left, row_rect.top()),
        Vec2::new(KEY_LABEL_ZONE_W, row_rect.height()),
    );
    let chev_rect = Rect::from_min_size(
        egui::pos2(right - CHEV_ZONE_W, row_rect.top()),
        Vec2::new(CHEV_ZONE_W, row_rect.height()),
    );
    let count_rect = Rect::from_min_size(
        egui::pos2(chev_rect.left() - 2.0 - COUNT_ZONE_W, row_rect.top()),
        Vec2::new(COUNT_ZONE_W, row_rect.height()),
    );
    let badge_rect = Rect::from_min_size(
        egui::pos2(count_rect.left() - 6.0 - BADGE_ZONE_W, row_rect.top()),
        Vec2::new(BADGE_ZONE_W, row_rect.height()),
    );
    let private_rect = show_private.then(|| {
        let x = if badge.is_none() && count.is_none() && chevron.is_none() {
            right - PRIVATE_ZONE_W
        } else {
            badge_rect.left() - 8.0 - PRIVATE_ZONE_W
        };
        Rect::from_min_size(
            egui::pos2(x, row_rect.top()),
            Vec2::new(PRIVATE_ZONE_W, row_rect.height()),
        )
    });
    // Замер видимых элементов кластера: имя заканчивается у ближайшего из них,
    // а не у начала всей зарезервированной зоны (иначе «Profile 2» резался в
    // «Pr…» при пустой зоне бейджа — замечание владельца 11.12.2026).
    let count_w = count
        .map(|n| {
            ui.painter()
                .layout_no_wrap(n.to_string(), FontId::monospace(12.0), p.faint)
                .size()
                .x
        })
        .unwrap_or(0.0);
    let badge_w = badge
        .map(|(label, tone)| {
            ui.painter()
                .layout_no_wrap(label.to_string(), anvil_ui::semibold(12.0), tone.color(p))
                .size()
                .x
                + 14.0
        })
        .unwrap_or(0.0);
    let digit_w = digit
        .map(|d| {
            let digit = ui
                .painter()
                .layout_no_wrap(d.to_string(), FontId::monospace(11.0), p.faint)
                .size()
                .x;
            let word = ui
                .painter()
                .layout_no_wrap(
                    text(lang, "клавиша").to_string(),
                    FontId::proportional(12.5),
                    p.faint,
                )
                .size()
                .x;
            digit + 4.0 + word
        })
        .unwrap_or(0.0);
    let mut content_left = f32::INFINITY;
    if chevron.is_some() {
        content_left = content_left.min(chev_rect.left());
    }
    if count_w > 0.0 {
        content_left = content_left.min(count_rect.right() - count_w);
    }
    if badge_w > 0.0 {
        content_left = content_left.min(badge_rect.right() - badge_w);
    }
    if let Some(rect) = &private_rect {
        content_left = content_left.min(rect.left());
    }
    if digit_w > 0.0 {
        content_left = content_left.min(digit_rect.right() - digit_w);
    }
    let name_right = if content_left.is_finite() {
        content_left
    } else if show_private {
        row_rect.right() - crate::picker::BROWSER_RIGHT_ZONES_W
    } else {
        row_rect.right() - crate::picker::RIGHT_ZONES_W
    };
    let zone = |ui: &mut egui::Ui, rect: Rect, f: &dyn Fn(&mut egui::Ui)| {
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::right_to_left(Align::Center)),
            f,
        );
    };
    let chevron_clicked = if let Some(is_expanded) = chevron {
        let icon = if is_expanded {
            Icon::ChevronUp
        } else {
            Icon::ArrowDown
        };
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(chev_rect)
                .layout(Layout::right_to_left(Align::Center)),
            |ui| widgets::icon_button(ui, icon, "").clicked(),
        )
        .inner
    } else {
        false
    };
    zone(ui, count_rect, &|ui| {
        if let Some(count) = count {
            ui.label(
                RichText::new(count.to_string())
                    .font(FontId::monospace(12.0))
                    .color(p.faint),
            );
        }
    });
    zone(ui, badge_rect, &|ui| {
        if let Some((label, tone)) = badge {
            widgets::badge(ui, label, tone);
        }
    });
    let private_clicked = if let Some(rect) = private_rect {
        let hit = Rect::from_center_size(rect.center(), Vec2::splat(PRIVATE_ZONE_W));
        let resp = ui.interact(
            hit,
            ui.make_persistent_id(("switcheroo-private-btn", row_idx)),
            Sense::click(),
        );
        let color = if resp.hovered() { p.text } else { p.weak };
        paint_eye_off(ui, hit.center(), 18.0, color);
        resp.on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(text(lang, "Приватный режим"))
            .clicked()
    } else {
        false
    };
    zone(ui, digit_rect, &|ui| {
        if let Some(d) = digit {
            ui.label(
                RichText::new(d.to_string())
                    .font(FontId::monospace(11.0))
                    .color(p.faint),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(text(lang, "клавиша"))
                    .font(FontId::proportional(12.5))
                    .color(p.weak),
            );
        }
    });
    (
        digit_rect.left() - 16.0,
        name_right,
        chevron_clicked,
        private_clicked,
    )
}

/// Данные карточки браузера (picker собирает из живого состояния).
pub(crate) struct BrowserCardData<'a> {
    pub index: usize,
    pub name: &'a str,
    pub icon: Option<&'a egui::TextureHandle>,
    pub digit: Option<usize>,
    pub count: Option<usize>,
    pub badge: Option<(&'a str, Tone)>,
    pub running: bool,
    pub selected: bool,
    pub has_expand: bool,
    pub expanded: bool,
    pub density: crate::picker::RowDensity,
    /// Строка лежит на общей групповой поверхности списка: своей заливки и
    /// рамки нет, только подсветка под курсором и выбранная — как строки
    /// списка в эталоне настроек.
    pub grouped: bool,
}

/// Карточка браузера по геометрии присланного файла (65px Compact по
/// плотности, радиус 15, полоса выбора слева), но с иконкой exe и
/// аналитическими правыми зонами picker. Возвращает rect и действие мыши.
pub(crate) fn browser_card(
    ui: &mut egui::Ui,
    p: &Palette,
    lang: Lang,
    data: &BrowserCardData<'_>,
) -> (Rect, Option<UiAction>) {
    let density = data.density;
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), density.browser_h),
        Sense::click(),
    );
    // Подсветка строки внутри групповой поверхности — с отступом 1 px от
    // кромки группы, чтобы её рамка оставалась видна.
    let highlight = rect.shrink2(Vec2::new(1.0, 1.0));
    let fill = if data.selected {
        p.raised
    } else if response.hovered() {
        p.hover
    } else {
        egui::Color32::TRANSPARENT
    };
    if data.grouped {
        if fill != egui::Color32::TRANSPARENT {
            ui.painter()
                .rect_filled(highlight, CornerRadius::same(radius::CONTROL), fill);
        }
    } else {
        let base = if data.selected {
            p.raised
        } else if response.hovered() {
            p.hover
        } else {
            p.card
        };
        ui.painter()
            .rect_filled(rect, CornerRadius::same(radius::CARD), base);
        ui.painter().rect_stroke(
            rect.shrink(0.5),
            CornerRadius::same(radius::CARD),
            Stroke::new(
                1.0,
                if data.selected {
                    p.border_strong
                } else {
                    surface_border(p)
                },
            ),
            StrokeKind::Inside,
        );
    }
    if data.selected {
        // Полоса выбора по геометрии файла: 3×28 по центру строки, как у
        // строки списка набора.
        let stripe = Rect::from_center_size(
            egui::pos2(highlight.left() + 3.0, rect.center().y),
            Vec2::new(3.0, 28.0),
        );
        ui.painter()
            .rect_filled(stripe, CornerRadius::same(2), p.accent);
    }
    let cy = rect.center().y;
    let slot = Rect::from_center_size(
        egui::pos2(rect.left() + 12.0 + density.icon_slot / 2.0, cy),
        Vec2::splat(density.icon_slot),
    );
    // Плитка значка как в эталоне настроек: квадрат тона группы, без рамки;
    // настоящий значок exe или инициал лежит на ней.
    ui.painter()
        .rect_filled(slot, CornerRadius::same(radius::CONTROL), tile_fill(p));
    match data.icon {
        Some(tex) => paint_icon_centred(ui, slot, tex, density.icon_box),
        None => {
            if let Some(initial) = data.name.chars().next() {
                ui.painter().text(
                    slot.center(),
                    Align2::CENTER_CENTER,
                    initial.to_uppercase().to_string(),
                    anvil_ui::semibold(density.icon_box * 0.5),
                    p.weak,
                );
            }
        }
    }
    let icon_resp = ui.interact(
        slot,
        ui.make_persistent_id(("picker-browser-icon", data.index)),
        Sense::click(),
    );
    let folder_clicked = icon_resp.secondary_clicked();
    // Точка запущенного браузера после слота, на центре строки.
    if data.running {
        ui.painter().circle_filled(
            egui::pos2(rect.left() + 12.0 + density.icon_slot + 11.5, cy),
            3.5,
            p.success,
        );
    }
    let (_, name_right, chev_clicked, private_clicked) = right_cluster(
        ui,
        p,
        lang,
        rect,
        data.digit,
        data.count,
        data.badge,
        data.has_expand.then_some(data.expanded),
        true,
        data.index,
    );
    // Имя браузера — полужирным, как строки браузеров в настройках; кончается
    // у ближайшего видимого элемента правого кластера (см. right_cluster).
    let name_font = anvil_ui::semibold(density.browser_name_size);
    let name_x =
        rect.left() + 12.0 + density.icon_slot + 8.0 + if data.running { 14.0 } else { 0.0 };
    let name_max = (name_right - 12.0 - name_x).max(40.0);
    let fitted_name = crate::settings::fit_to_width(ui, data.name, name_font.clone(), name_max);
    let galley = ui
        .painter()
        .layout_no_wrap(fitted_name, name_font.clone(), p.text);
    let gy = cy - galley.size().y / 2.0;
    ui.painter()
        .galley(egui::pos2(name_x, gy), galley.clone(), p.text);
    let name_rect = Rect::from_min_size(egui::pos2(name_x, gy), galley.size());
    ui.interact(
        name_rect,
        ui.make_persistent_id(("picker-browser-name", data.index)),
        Sense::hover(),
    )
    .on_hover_text(data.name.to_string());
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            true,
            data.selected,
            data.name,
        )
    });
    let card_clicked = response.clicked();
    response.on_hover_cursor(CursorIcon::PointingHand);
    if folder_clicked {
        return (rect, Some(UiAction::Folder { index: data.index }));
    }
    if private_clicked {
        return (rect, Some(UiAction::Private { index: data.index }));
    }
    if chev_clicked {
        return (rect, Some(UiAction::ToggleExpand { index: data.index }));
    }
    if card_clicked {
        return (rect, Some(UiAction::Activate { index: data.index }));
    }
    (rect, None)
}

/// Панель раскрытой группы профилей: внутри общей групповой поверхности
/// списка своей заливки и рамки нет — только отступы 10/6, строки читаются
/// как продолжение группы браузера (эталон настроек: одна спокойная
/// поверхность и разделители, а не вложенная карточка).
pub(crate) fn expanded_panel<R>(
    ui: &mut egui::Ui,
    f: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    egui::Frame::new()
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, f)
}

/// Закладка-плитка карточки запоминания: контур ленты своим painter-кодом.
fn bookmark_glyph(ui: &egui::Ui, centre: egui::Pos2, size: f32, color: egui::Color32) {
    let w = size * 0.62;
    let h = size;
    let x0 = centre.x - w / 2.0;
    let y0 = centre.y - h / 2.0;
    let pts = vec![
        egui::pos2(x0, y0),
        egui::pos2(x0 + w, y0),
        egui::pos2(x0 + w, y0 + h),
        egui::pos2(centre.x, y0 + h * 0.72),
        egui::pos2(x0, y0 + h),
    ];
    ui.painter()
        .add(egui::Shape::closed_line(pts, Stroke::new(2.0, color)));
}

/// Карточка запоминания (плитка + заголовок + подпись + превью + тумблер).
/// Клик по всей карточке переключает; возвращает `true`, если переключила.
pub(crate) fn remember_card(
    ui: &mut egui::Ui,
    p: &Palette,
    lang: Lang,
    remember: &mut bool,
    preview: Option<(&str, &str)>,
) -> bool {
    let frame_resp = egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, surface_border(p)))
        .corner_radius(CornerRadius::same(radius::CARD))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                // Плитка закладки 44px: мягкий акцентный фон, контур ленты
                // акцентом — тот же тон, что у акцентных пилюль настроек.
                let (tile, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                ui.painter()
                    .rect_filled(tile, CornerRadius::same(radius::CARD), p.soft(p.accent));
                bookmark_glyph(ui, tile.center(), 22.0, p.accent_text);
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    // Текстовый столбец ограничен: подпись переносится, а не
                    // уезжает под тумблер (иначе длинная RU-подпись режется краем).
                    let text_budget = (ui.available_width() - 58.0).max(80.0);
                    ui.set_width(text_budget);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(
                        RichText::new(text(lang, "Запоминать для этого сайта"))
                            .font(anvil_ui::semibold(15.0))
                            .color(p.text),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(text(lang, "Ваш выбор будет запомнен для следующих визитов"))
                            .font(FontId::proportional(12.0))
                            .color(p.weak),
                    );
                    if let Some((host, browser_name)) = preview {
                        ui.add_space(4.0);
                        let tmpl = text(lang, "Создастся правило: {} → {}");
                        let mut parts = tmpl.split("{}");
                        let prefix = parts.next().unwrap_or("").to_string();
                        let mid = parts.next().unwrap_or(" → ").to_string();
                        let (rect, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 16.0),
                            Sense::hover(),
                        );
                        let mut x = rect.min.x;
                        let segs = [
                            (prefix.as_str(), FontId::proportional(12.5), p.weak),
                            (host, FontId::monospace(12.5), p.accent_text),
                            (mid.as_str(), FontId::proportional(12.5), p.weak),
                            (browser_name, anvil_ui::semibold(12.5), p.accent_text),
                        ];
                        for (txt, font, color) in segs {
                            let galley = ui.painter().layout_no_wrap(txt.to_string(), font, color);
                            ui.painter().galley(
                                egui::pos2(x, rect.min.y + (16.0 - galley.size().y) / 2.0),
                                galley.clone(),
                                color,
                            );
                            x += galley.size().x;
                        }
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // Тумблер 38×20 как в эталоне настроек; клик несёт карточка
                    // целиком, но сам тумблер тоже даёт свою хит-зону.
                    let (track, _) = ui.allocate_exact_size(Vec2::new(38.0, 20.0), Sense::hover());
                    let on = *remember;
                    ui.painter().rect_filled(
                        track,
                        CornerRadius::same(10),
                        if on { p.accent } else { p.border_strong },
                    );
                    let knob_x = if on {
                        track.right() - 7.0
                    } else {
                        track.left() + 7.0
                    };
                    // В HC палитре трек и ручка совпадают (border_strong == text) —
                    // ручка берёт фон, иначе выключенный тумблер читается сплошной пилюлей.
                    let knob_off = if p.border_strong == p.text {
                        p.bg
                    } else {
                        p.card
                    };
                    ui.painter().circle_filled(
                        egui::pos2(knob_x, track.center().y),
                        7.0,
                        if on { p.on_accent } else { knob_off },
                    );
                });
            });
        });
    let resp = ui.interact(
        frame_resp.response.rect,
        ui.make_persistent_id("picker-remember-card"),
        Sense::click(),
    );
    let clicked = resp.clicked();
    resp.on_hover_cursor(CursorIcon::PointingHand);
    if clicked {
        *remember = !*remember;
        true
    } else {
        false
    }
}

/// Чип сочетания клавиш в стиле файла: рамка с текстом клавиши.
fn shortcut_chip(ui: &mut egui::Ui, p: &Palette, key: &str, rare: bool) {
    let fill = if rare { p.bg } else { p.raised };
    let text_color = if rare { p.faint } else { p.text };
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(
            1.0,
            if rare { p.border_strong } else { p.border },
        ))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(5, 3))
        .show(ui, |ui| {
            ui.label(
                RichText::new(key)
                    .font(FontId::proportional(11.0))
                    .color(text_color),
            );
        });
}

/// Две строки подсказок клавиш (состав прежний, две строки детерминированно):
/// первая обычным весом, вторая редкая faint. Ширина замеряется заранее:
/// не влезает — межгрупповые зазоры сжимаются 6→2.
pub(crate) fn hint_rows(ui: &mut egui::Ui, p: &Palette, lang: Lang) {
    let row1: &[(&[&str], &str)] = &[
        (&["↑", "↓"], "выбор"),
        (&["Enter"], "открыть"),
        (&["1–9"], "открыть"),
    ];
    let row2: &[(&[&str], &str)] = &[
        (&["Alt+1–9"], "приватно"),
        (&["Ctrl+C"], "копировать"),
        (&["F1"], "закрепить"),
        (&["Esc"], "отмена"),
    ];
    let measure = |ui: &egui::Ui, groups: &[(&[&str], &str)], rare: bool, group_gap: f32| -> f32 {
        let chip_font = FontId::proportional(11.0);
        let label_font = FontId::proportional(if rare { 11.5 } else { 12.0 });
        let color = if rare { p.faint } else { p.weak };
        groups
            .iter()
            .map(|(keys, label)| {
                let keys_w: f32 = keys
                    .iter()
                    .map(|k| {
                        ui.painter()
                            .layout_no_wrap(k.to_string(), chip_font.clone(), p.text)
                            .size()
                            .x
                            + 12.0
                    })
                    .sum::<f32>()
                    + 3.0 * (keys.len().saturating_sub(1) as f32);
                let label_w = ui
                    .painter()
                    .layout_no_wrap(text(lang, label).to_string(), label_font.clone(), color)
                    .size()
                    .x;
                keys_w + 3.0 + label_w
            })
            .sum::<f32>()
            + group_gap * (groups.len().saturating_sub(1) as f32)
    };
    for (row_i, (groups, rare)) in [(row1, false), (row2, true)].iter().enumerate() {
        if row_i == 0 {
            ui.add_space(8.0);
        } else {
            ui.add_space(4.0);
        }
        let avail = ui.available_width() - 2.0;
        let group_gap = if measure(ui, groups, *rare, 6.0) <= avail {
            6.0
        } else {
            2.0
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (gi, (keys, label)) in groups.iter().enumerate() {
                if gi > 0 {
                    ui.add_space(group_gap);
                }
                for (ki, key) in keys.iter().enumerate() {
                    if ki > 0 {
                        ui.add_space(3.0);
                    }
                    shortcut_chip(ui, p, key, *rare);
                }
                ui.add_space(3.0);
                ui.label(
                    RichText::new(text(lang, label))
                        .font(FontId::proportional(if *rare { 11.5 } else { 12.0 }))
                        .color(if *rare { p.faint } else { p.weak }),
                );
            }
        });
    }
}
